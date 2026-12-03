//! **A importação, de ponta a ponta** (protocolo 16, ADR 0077): o servidor de
//! verdade, o enlace de verdade, e o app do proprietário mandando os verbos que
//! o MOD importador manda.
//!
//! O que se mede aqui é o contrato do servidor:
//!
//! - só o proprietário importa — nem o Administrador —, e a recusa não toca o
//!   banco;
//! - a importação é idempotente pela origem (o lote repetido volta como
//!   `ja_estavam`, o cargo e o canal como `novo: false`);
//! - **o histórico não é notícia**: nenhuma outra sessão recebe a mensagem
//!   importada, e nada passa pelo barramento — que é de onde os MODs leem o
//!   `aoAcontecer`;
//! - a pessoa importada fica fora de `Membros` e não entra;
//! - cargos e canais importados são avisados como os feitos à mão;
//! - o anexo acima do teto é recusado antes do primeiro byte, e a data fora do
//!   intervalo, pelo nome.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::cargos::Permissao;
use seele_proto::control::{ClientMessage, Permission, ServerMessage};
use seele_proto::ids::{ChannelId, PersonId};
use seele_proto::importacao::{
    CabecalhoDeAnexoHistorico, MensagemHistorica, RecusaDeImportacao, RespostaDaImportacao,
    TipoDeCanalImportado, DATA_MINIMA,
};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};
use tokio::sync::mpsc;

mod comum;

const DONA: u8 = 21;
const ADMIN: u8 = 22;
const OUTRA: u8 = 23;

/// Quanto se espera por algo que tem de chegar.
const PRAZO: Duration = Duration::from_secs(10);

fn publica(semente: u8) -> [u8; 32] {
    SigningKey::from_bytes(&[semente; 32])
        .verifying_key()
        .to_bytes()
}

/// Um servidor de verdade, com o banco num arquivo (para o teste o ler por
/// fora, por uma segunda conexão) e os anexos ao lado dele.
struct Casa {
    endereco: SocketAddr,
    daemon: Arc<Daemon>,
    banco: std::path::PathBuf,
    _pasta: tempfile::TempDir,
}

async fn servidor() -> Result<Casa> {
    let pasta = tempfile::tempdir()?;
    let banco = pasta.path().join("seele.db");
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::File(banco.clone()),
        proprietario: Some(seele_proto::transport::key_fingerprint(&publica(DONA))),
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = daemon.local_addr()?;
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok(Casa {
        endereco,
        daemon,
        banco,
        _pasta: pasta,
    })
}

impl Casa {
    /// Uma consulta de um número, pelo banco lido por fora (só leitura).
    fn contar(&self, sql: &str) -> i64 {
        let conexao = rusqlite::Connection::open_with_flags(
            &self.banco,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("abrir o banco por fora");
        conexao.query_row(sql, [], |linha| linha.get(0)).expect(sql)
    }

    /// A chave e o apelido da linha de uma pessoa.
    fn linha_de(&self, pessoa: PersonId) -> (Vec<u8>, String) {
        let conexao = rusqlite::Connection::open_with_flags(
            &self.banco,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("abrir o banco por fora");
        conexao
            .query_row(
                "SELECT public_key, nickname FROM people WHERE id = ?1",
                [pessoa.get() as i64],
                |linha| Ok((linha.get(0)?, linha.get(1)?)),
            )
            .expect("a linha da pessoa")
    }
}

/// Uma sessão aberta: o `ctl` para escrever, e o que chega por ele numa fila.
struct Par {
    _ponta: seele_enlace::Ponta,
    conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    pessoa: PersonId,
    canal: ChannelId,
    chega: mpsc::UnboundedReceiver<ServerMessage>,
    pedido: u32,
}

async fn entrar(endereco: SocketAddr, semente: u8) -> Result<Par> {
    entrar_com(endereco, semente, None).await
}

/// O material de chave que o app nativo publica num servidor cego: a X25519
/// derivada da semente, assinada pela identidade (como em `tests/cego.rs`).
fn material(semente: u8) -> Vec<u8> {
    use seele_proto::cego;
    let publica = cego::ChaveDeEnvelope::da_semente(&[semente; 32]).publica();
    let assinatura = SigningKey::from_bytes(&[semente; 32]).sign(&cego::o_que_se_assina(&publica));
    cego::material(&publica, &assinatura.to_bytes())
}

async fn entrar_com(
    endereco: SocketAddr,
    semente: u8,
    material_e2ee: Option<Vec<u8>>,
) -> Result<Par> {
    let mut ligado = comum::ligar(endereco).await?;
    let chave = SigningKey::from_bytes(&[semente; 32]);
    frame::write(
        &mut ligado.envio,
        &ClientMessage::Hello {
            faixa: seele_proto::FAIXA,
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: publica(semente).to_vec(),
            join_secret: None,
            material_e2ee,
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    let ServerMessage::Challenge { nonce } =
        frame::read::<ServerMessage>(&mut ligado.recebe).await?
    else {
        anyhow::bail!("sem Challenge");
    };
    frame::write(
        &mut ligado.envio,
        &ClientMessage::Response {
            proof: chave
                .sign(&comum::prova_amarrada(&ligado.conexao, &nonce))
                .to_bytes()
                .to_vec(),
        },
    )
    .await?;
    let (pessoa, canal) = loop {
        if let ServerMessage::Session {
            person, channels, ..
        } = frame::read::<ServerMessage>(&mut ligado.recebe).await?
        {
            break (person, channels.first().map(|c| c.id).expect("um canal"));
        }
    };
    // O `ctl` passa a ser lido por uma tarefa; o teste lê a fila.
    let (manda, chega) = mpsc::unbounded_channel();
    let comum::Ligado {
        ponta,
        conexao,
        envio,
        mut recebe,
    } = ligado;
    tokio::spawn(async move {
        while let Ok(mensagem) = frame::read::<ServerMessage>(&mut recebe).await {
            if manda.send(mensagem).is_err() {
                break;
            }
        }
    });
    Ok(Par {
        _ponta: ponta,
        conexao,
        envio,
        pessoa,
        canal,
        chega,
        pedido: 0,
    })
}

impl Par {
    /// Espera a primeira mensagem que `serve` aceita, descartando as outras.
    async fn esperar<T>(&mut self, mut serve: impl FnMut(&ServerMessage) -> Option<T>) -> T {
        tokio::time::timeout(PRAZO, async {
            loop {
                let mensagem = self.chega.recv().await.expect("o ctl fechou");
                if let Some(achado) = serve(&mensagem) {
                    return achado;
                }
            }
        })
        .await
        .expect("o que se esperava não chegou")
    }

    /// Tudo o que chegou até o `Pong` deste `Ping`: o que o servidor já tinha
    /// para esta sessão quando o `Ping` foi lido.
    async fn ate_o_pong(&mut self, marca: u64) -> Vec<ServerMessage> {
        frame::write(&mut self.envio, &ClientMessage::Ping { timestamp: marca })
            .await
            .expect("o ping");
        let mut vistas = Vec::new();
        self.esperar(|m| {
            if matches!(m, ServerMessage::Pong { timestamp } if *timestamp == marca) {
                Some(())
            } else {
                vistas.push(m.clone());
                None
            }
        })
        .await;
        vistas
    }

    /// Manda um verbo de importação (o `pedido` é posto aqui) e espera a
    /// resposta dele.
    async fn importar(&mut self, verbo: impl FnOnce(u32) -> ClientMessage) -> RespostaDaImportacao {
        self.pedido += 1;
        let pedido = self.pedido;
        frame::write(&mut self.envio, &verbo(pedido))
            .await
            .expect("o verbo");
        self.esperar(|m| match m {
            ServerMessage::ImportacaoRespondida {
                pedido: p,
                resposta,
            } if *p == pedido => Some(resposta.clone()),
            _ => None,
        })
        .await
    }
}

fn cargo(origem: &str, nome: &str) -> impl FnOnce(u32) -> ClientMessage {
    let (origem, nome) = (origem.to_owned(), nome.to_owned());
    move |pedido| ClientMessage::ImportarCargo {
        pedido,
        origem,
        nome,
        concede: vec![Permissao::Produto(Permission::ReadChannel)],
        restringe: Vec::new(),
        posicao: 1,
    }
}

fn canal_de_texto(origem: &str, nome: &str) -> impl FnOnce(u32) -> ClientMessage {
    let (origem, nome) = (origem.to_owned(), nome.to_owned());
    move |pedido| ClientMessage::ImportarCanal {
        pedido,
        origem,
        nome,
        tipo: TipoDeCanalImportado::Texto,
        leitura_exige: None,
        escrita_exige: None,
    }
}

fn pessoa(origem: &str, nome: &str) -> impl FnOnce(u32) -> ClientMessage {
    let (origem, nome) = (origem.to_owned(), nome.to_owned());
    move |pedido| ClientMessage::ImportarPessoa {
        pedido,
        origem,
        nome,
        icone: None,
    }
}

fn mensagem(origem: &str, autor: PersonId, em: i64, corpo: &str) -> MensagemHistorica {
    MensagemHistorica {
        origem: origem.into(),
        autor,
        em_segundos: em,
        corpo: corpo.into(),
        cita: None,
    }
}

fn historico(
    channel: ChannelId,
    lote: Vec<MensagemHistorica>,
) -> impl FnOnce(u32) -> ClientMessage {
    move |pedido| ClientMessage::ImportarHistorico {
        pedido,
        channel,
        lote,
    }
}

/// Nem o Administrador importa: a recusa é `SoODono`, e o banco não muda.
/// A proprietária importa, e o cargo novo é avisado a quem está dentro.
#[tokio::test(flavor = "multi_thread")]
async fn so_a_proprietaria_importa_nem_o_administrador() -> Result<()> {
    let casa = servidor().await?;
    let daemon = &casa.daemon;
    let mut dona = entrar(casa.endereco, DONA).await?;
    let mut admin = entrar(casa.endereco, ADMIN).await?;
    {
        let guard = daemon.server().persistence.lock().await;
        seele_server::permissions::Permissions::new(&guard)
            .grant_role(admin.pessoa, seele_server::permissions::COMMANDER_ROLE)?;
        assert!(
            seele_server::cargos::pode(&guard, admin.pessoa, Permission::Administrator),
            "o teste precisa de um Administrador de verdade"
        );
    }

    for verbo in [
        Box::new(cargo("discord:1", "Moderação")) as Box<dyn FnOnce(u32) -> ClientMessage>,
        Box::new(canal_de_texto("discord:2", "geral")),
        Box::new(pessoa("discord:3", "Ana")),
        Box::new(historico(
            admin.canal,
            vec![mensagem("discord:4", admin.pessoa, DATA_MINIMA + 10, "oi")],
        )),
    ] {
        assert_eq!(
            admin.importar(verbo).await,
            RespostaDaImportacao::Recusada(RecusaDeImportacao::SoODono)
        );
    }
    {
        for tabela in [
            "SELECT COUNT(*) FROM roles WHERE origem IS NOT NULL",
            "SELECT COUNT(*) FROM channels WHERE origem IS NOT NULL",
            "SELECT COUNT(*) FROM voice_rooms WHERE origem IS NOT NULL",
            "SELECT COUNT(*) FROM people WHERE importada_de IS NOT NULL",
            "SELECT COUNT(*) FROM messages WHERE origem IS NOT NULL",
        ] {
            assert_eq!(casa.contar(tabela), 0, "a recusa tocou o banco: {tabela}");
        }
    }

    let RespostaDaImportacao::Cargo { cargo: id, novo } =
        dona.importar(cargo("discord:1", "Moderação")).await
    else {
        panic!("a proprietária não importou o cargo");
    };
    assert!(novo);
    // Avisado a quem está dentro, como o `CriarCargo`.
    admin
        .esperar(|m| match m {
            ServerMessage::QuadroDeCargos(q) if q.cargos.iter().any(|c| c.id == id) => Some(()),
            _ => None,
        })
        .await;
    // E a segunda vez devolve o mesmo, sem criar outro.
    assert_eq!(
        dona.importar(cargo("discord:1", "Outro nome")).await,
        RespostaDaImportacao::Cargo {
            cargo: id,
            novo: false
        }
    );
    assert_eq!(
        casa.contar("SELECT COUNT(*) FROM roles WHERE origem IS NOT NULL"),
        1
    );
    Ok(())
}

/// O canal de texto e a sala importados são avisados a todo mundo; repetidos,
/// voltam os mesmos. O cargo exigido que não existe é recusado pelo nome.
#[tokio::test(flavor = "multi_thread")]
async fn canal_e_sala_importados_sao_avisados_e_idempotentes() -> Result<()> {
    let casa = servidor().await?;
    let mut dona = entrar(casa.endereco, DONA).await?;
    let mut outra = entrar(casa.endereco, OUTRA).await?;

    let RespostaDaImportacao::Canal { canal, novo: true } = dona
        .importar(canal_de_texto("discord:10", "anúncios"))
        .await
    else {
        panic!("o canal não nasceu");
    };
    outra
        .esperar(|m| match m {
            ServerMessage::ChannelCreated { channel } if channel.id == canal => {
                Some(channel.name.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(
        dona.importar(canal_de_texto("discord:10", "anúncios"))
            .await,
        RespostaDaImportacao::Canal { canal, novo: false }
    );

    let RespostaDaImportacao::Sala { sala, novo: true } = dona
        .importar(|pedido| ClientMessage::ImportarCanal {
            pedido,
            origem: "discord:11".into(),
            nome: "Papo".into(),
            tipo: TipoDeCanalImportado::Voz { limite: 0 },
            leitura_exige: None,
            escrita_exige: None,
        })
        .await
    else {
        panic!("a sala não nasceu");
    };
    let limite = outra
        .esperar(|m| match m {
            ServerMessage::VoiceRoomCreated { voice_room } if voice_room.id == sala => {
                Some(voice_room.limit)
            }
            _ => None,
        })
        .await;
    assert_eq!(
        limite,
        seele_proto::control::MAX_VOICE_ROOM_LIMIT,
        "o «sem limite» de lá vira o teto daqui"
    );

    assert_eq!(
        dona.importar(|pedido| ClientMessage::ImportarCanal {
            pedido,
            origem: "discord:12".into(),
            nome: "fechado".into(),
            tipo: TipoDeCanalImportado::Texto,
            leitura_exige: Some(seele_proto::ids::RoleId(999)),
            escrita_exige: None,
        })
        .await,
        RespostaDaImportacao::Recusada(RecusaDeImportacao::CargoNaoExiste)
    );
    Ok(())
}

/// **O histórico não é notícia**: a outra sessão não recebe a mensagem
/// importada, e o barramento — de onde as sessões e os MODs (`aoAcontecer`)
/// leem — não vê `MessagePosted`. Quem lê o histórico a encontra, na ordem das
/// datas e com a data de lá; o lote repetido volta como `ja_estavam`.
#[tokio::test(flavor = "multi_thread")]
async fn o_historico_nao_e_noticia_e_aparece_ao_ler() -> Result<()> {
    let casa = servidor().await?;
    let mut dona = entrar(casa.endereco, DONA).await?;
    let mut outra = entrar(casa.endereco, OUTRA).await?;
    let mut barramento = casa.daemon.server().events.subscribe();

    let RespostaDaImportacao::Pessoa {
        pessoa: ana,
        novo: true,
    } = dona.importar(pessoa("discord:100", "Ana")).await
    else {
        panic!("a pessoa não nasceu");
    };
    let canal = dona.canal;
    let base = DATA_MINIMA + 1_000;
    // Fora de ordem de propósito: o servidor grava pela data.
    let lote = vec![
        mensagem("discord:202", ana, base + 20, "terceira"),
        mensagem("discord:200", ana, base, "primeira"),
        MensagemHistorica {
            cita: Some("discord:200".into()),
            ..mensagem("discord:201", ana, base + 10, "segunda")
        },
    ];
    assert_eq!(
        dona.importar(historico(canal, lote.clone())).await,
        RespostaDaImportacao::Historico {
            gravadas: 3,
            ja_estavam: 0
        }
    );

    // A outra sessão: nada até o Pong.
    let vistas = outra.ate_o_pong(7).await;
    assert!(
        !vistas
            .iter()
            .any(|m| matches!(m, ServerMessage::MessageReceived { .. })),
        "uma mensagem importada chegou como notícia a outra sessão: {vistas:?}"
    );
    // O barramento: nenhum `MessagePosted` (nem outro aviso de mensagem).
    while let Ok(evento) = barramento.try_recv() {
        assert!(
            !matches!(evento, seele_server::server::Event::MessagePosted(_)),
            "o lote de histórico passou pelo barramento, e um MOD o leria em aoAcontecer"
        );
    }

    // Repetido: nada novo.
    assert_eq!(
        dona.importar(historico(canal, lote)).await,
        RespostaDaImportacao::Historico {
            gravadas: 0,
            ja_estavam: 3
        }
    );

    // Lido: as três, da mais velha à mais nova, com a data e o autor de lá.
    frame::write(
        &mut outra.envio,
        &ClientMessage::FetchHistory {
            channel: canal,
            cursor: None,
            limit: 50,
        },
    )
    .await?;
    let mut lidas = Vec::new();
    while lidas.len() < 3 {
        let lida = outra
            .esperar(|m| match m {
                ServerMessage::MessageReceived {
                    id,
                    author,
                    at_seconds,
                    author_nickname,
                    body,
                    replies_to,
                    ..
                } if *author == ana => Some((
                    *id,
                    *at_seconds,
                    author_nickname.clone(),
                    body.clone(),
                    *replies_to,
                )),
                _ => None,
            })
            .await;
        lidas.push(lida);
    }
    let corpos: Vec<&str> = lidas.iter().map(|l| l.3.as_str()).collect();
    assert_eq!(corpos, ["primeira", "segunda", "terceira"]);
    assert_eq!(
        lidas.iter().map(|l| l.1).collect::<Vec<_>>(),
        [base, base + 10, base + 20]
    );
    assert_eq!(lidas[0].2, "Ana · Discord");
    assert_eq!(
        lidas[1].4,
        Some(lidas[0].0),
        "a resposta não foi ligada pela cita"
    );
    Ok(())
}

/// Data fora do intervalo e autor que não é pessoa importada: recusados pelo
/// nome, e nada do lote entra.
#[tokio::test(flavor = "multi_thread")]
async fn data_invalida_e_autor_de_verdade_sao_recusados() -> Result<()> {
    let casa = servidor().await?;
    let mut dona = entrar(casa.endereco, DONA).await?;
    let RespostaDaImportacao::Pessoa { pessoa: ana, .. } =
        dona.importar(pessoa("discord:300", "Ana")).await
    else {
        panic!("a pessoa não nasceu");
    };
    let canal = dona.canal;
    let agora = seele_server::persistence::now_seconds();

    for em in [0, DATA_MINIMA - 1, agora + 2 * 86_400] {
        assert_eq!(
            dona.importar(historico(
                canal,
                vec![
                    mensagem("discord:301", ana, DATA_MINIMA + 5, "boa"),
                    mensagem("discord:302", ana, em, "ruim"),
                ],
            ))
            .await,
            RespostaDaImportacao::Recusada(RecusaDeImportacao::DataInvalida),
            "a data {em} passou"
        );
    }
    let dona_mesma = dona.pessoa;
    assert_eq!(
        dona.importar(historico(
            canal,
            vec![mensagem("discord:303", dona_mesma, DATA_MINIMA + 5, "eu")],
        ))
        .await,
        RespostaDaImportacao::Recusada(RecusaDeImportacao::AutorNaoImportado)
    );
    assert_eq!(
        dona.importar(historico(
            ChannelId(9_999),
            vec![mensagem("discord:304", ana, DATA_MINIMA + 5, "onde")],
        ))
        .await,
        RespostaDaImportacao::Recusada(RecusaDeImportacao::CanalNaoExiste)
    );
    assert_eq!(
        casa.contar("SELECT COUNT(*) FROM messages WHERE origem IS NOT NULL"),
        0,
        "um lote recusado gravou alguma coisa"
    );
    Ok(())
}

/// A pessoa importada não é membro: fora de `Membros` de quem entra depois, e
/// a chave da linha dela não abre conta (a defesa que não depende de ninguém
/// ter a privada).
#[tokio::test(flavor = "multi_thread")]
async fn a_pessoa_importada_fica_fora_dos_membros_e_nao_entra() -> Result<()> {
    let casa = servidor().await?;
    let mut dona = entrar(casa.endereco, DONA).await?;
    let RespostaDaImportacao::Pessoa { pessoa: ana, .. } =
        dona.importar(pessoa("discord:400", "Ana")).await
    else {
        panic!("a pessoa não nasceu");
    };
    // A mesma origem com outro nome: a mesma pessoa, com o nome novo.
    assert_eq!(
        dona.importar(pessoa("discord:400", "Ana Paula")).await,
        RespostaDaImportacao::Pessoa {
            pessoa: ana,
            novo: false
        }
    );

    let mut outra = entrar(casa.endereco, OUTRA).await?;
    let mut membros = Vec::new();
    outra
        .esperar(|m| match m {
            ServerMessage::Membros {
                membros: parte,
                fim,
            } => {
                membros.extend(parte.iter().map(|membro| membro.id));
                fim.then_some(())
            }
            _ => None,
        })
        .await;
    assert!(
        membros.contains(&dona.pessoa),
        "a lista não é a dos membros"
    );
    assert!(
        !membros.contains(&ana),
        "a pessoa importada apareceu em Membros"
    );

    let (chave, apelido) = casa.linha_de(ana);
    assert_eq!(apelido, "Ana Paula · Discord");
    let guard = casa.daemon.server().persistence.lock().await;
    let entrou =
        seele_server::permissions::Permissions::new(&guard).registrar_ou_achar(&chave, "Ana");
    assert!(
        entrou.is_err(),
        "a chave de uma pessoa importada abriu conta"
    );
    assert_eq!(
        seele_server::cargos::quadro(&guard)?
            .atribuicoes
            .iter()
            .filter(|a| a.pessoa == ana)
            .count(),
        0
    );
    Ok(())
}

/// A resposta ao pedido `pedido`, que chega pelo controle.
async fn resposta_de(par: &mut Par, pedido: u32) -> RespostaDaImportacao {
    par.esperar(move |m| match m {
        ServerMessage::ImportacaoRespondida {
            pedido: p,
            resposta,
        } if *p == pedido => Some(resposta.clone()),
        _ => None,
    })
    .await
}

/// O quadro de um cabeçalho de anexo histórico: o tipo do fluxo, quatro bytes
/// de tamanho e o corpo.
fn fluxo_de_anexo(cabecalho: &CabecalhoDeAnexoHistorico) -> Vec<u8> {
    let quadro = seele_proto::control::encode(cabecalho).expect("codificar o cabeçalho");
    let mut bytes = vec![seele_proto::stream::StreamType::AnexoHistorico.byte()];
    bytes.extend(u32::try_from(quadro.len()).expect("cabe").to_be_bytes());
    bytes.extend(quadro);
    bytes
}

/// O anexo histórico acima do teto é recusado antes do primeiro byte; o
/// pequeno entra com a mensagem, sem aviso, e repetido volta o mesmo.
#[tokio::test(flavor = "multi_thread")]
async fn o_anexo_historico_respeita_o_teto_e_a_origem() -> Result<()> {
    let casa = servidor().await?;
    let mut dona = entrar(casa.endereco, DONA).await?;
    let mut outra = entrar(casa.endereco, OUTRA).await?;
    let RespostaDaImportacao::Pessoa { pessoa: ana, .. } =
        dona.importar(pessoa("discord:500", "Ana")).await
    else {
        panic!("a pessoa não nasceu");
    };
    let canal = dona.canal;

    let bytes = b"\x89PNG pequeno".to_vec();
    let cabecalho = |pedido: u32, origem: &str, tamanho: u64| CabecalhoDeAnexoHistorico {
        pedido,
        channel: canal,
        mensagem: mensagem(origem, ana, DATA_MINIMA + 50, "olha"),
        file_name: "foto.png".into(),
        declared_type: "image/png".into(),
        declared_len: tamanho,
        content_hash: seele_proto::attachment::hash(&bytes),
    };

    // Acima do teto: nenhum byte depois do cabeçalho, e a recusa chega.
    let mut fluxo = dona.conexao.open_uni().await?;
    fluxo
        .write_all(&fluxo_de_anexo(&cabecalho(900, "discord:501", 1 << 50)))
        .await?;
    assert_eq!(
        resposta_de(&mut dona, 900).await,
        RespostaDaImportacao::Recusada(RecusaDeImportacao::AnexoGrande)
    );

    // O pequeno: a mensagem nasce com o arquivo.
    let mut fluxo = dona.conexao.open_uni().await?;
    fluxo
        .write_all(&fluxo_de_anexo(&cabecalho(
            901,
            "discord:502",
            bytes.len() as u64,
        )))
        .await?;
    fluxo.write_all(&bytes).await?;
    fluxo.finish()?;
    let RespostaDaImportacao::Anexo {
        mensagem: id,
        novo: true,
    } = resposta_de(&mut dona, 901).await
    else {
        panic!("o anexo pequeno não entrou");
    };
    // Sem aviso a ninguém.
    let vistas = outra.ate_o_pong(9).await;
    assert!(
        !vistas
            .iter()
            .any(|m| matches!(m, ServerMessage::MessageReceived { .. })),
        "o anexo histórico chegou como notícia: {vistas:?}"
    );
    {
        let guard = casa.daemon.server().persistence.lock().await;
        let anexo = seele_server::persistence::attachments::Attachments::new(&guard)
            .of_message(id)?
            .expect("o anexo ficou pendurado na mensagem");
        assert_eq!(anexo.byte_size, bytes.len() as u64);
    }

    // Repetido: o mesmo, sem ler os bytes.
    let mut fluxo = dona.conexao.open_uni().await?;
    fluxo
        .write_all(&fluxo_de_anexo(&cabecalho(
            902,
            "discord:502",
            bytes.len() as u64,
        )))
        .await?;
    assert_eq!(
        resposta_de(&mut dona, 902).await,
        RespostaDaImportacao::Anexo {
            mensagem: id,
            novo: false
        }
    );

    // De quem não é dona: recusado, mesmo pequeno.
    let mut fluxo = outra.conexao.open_uni().await?;
    fluxo
        .write_all(&fluxo_de_anexo(&cabecalho(
            903,
            "discord:503",
            bytes.len() as u64,
        )))
        .await?;
    assert_eq!(
        resposta_de(&mut outra, 903).await,
        RespostaDaImportacao::Recusada(RecusaDeImportacao::SoODono)
    );
    Ok(())
}

/// **No servidor cego, o corpo é guardado como veio** (ADR 0076 e 0077): um
/// `seeled --cego` de verdade aceita o lote cujo corpo é o blob de
/// `cego::cifrar_corpo`, e o texto em claro não está no arquivo do banco nem no
/// WAL. E **o lote em claro é recusado** com `ServidorCego`, inteiro: nem a
/// mensagem cifrada que vinha junto entra.
#[tokio::test(flavor = "multi_thread")]
async fn no_servidor_cego_o_corpo_cifrado_e_guardado_como_veio() -> Result<()> {
    std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao");
    let pasta = tempfile::tempdir()?;
    let banco = pasta.path().join("seele.db");
    let config = ServerConfig {
        name: "Cega".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(banco.clone()),
        proprietario: Some(seele_proto::transport::key_fingerprint(&publica(DONA))),
        cego: true,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    assert!(daemon.e_cego(), "o servidor do teste não subiu cego");
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr()?.port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    let mut dona = entrar_com(endereco, DONA, Some(material(DONA))).await?;
    let RespostaDaImportacao::Pessoa { pessoa: ana, .. } =
        dona.importar(pessoa("discord:600", "Ana")).await
    else {
        panic!("a pessoa não nasceu");
    };
    let canal = dona.canal;
    const SEGREDO: &str = "texto em claro que o servidor cego nunca vê";
    const CLARO: &str = "outro texto que chegou sem cifra";
    // O blob como o app o faz: `seele_proto::cego::cifrar_corpo` com a
    // chave da época, a AD presa ao canal e à pessoa importada.
    let corpo = cifrado_de_teste(SEGREDO, canal, ana);

    // Um lote com um corpo em claro: recusado inteiro, nada gravado.
    assert_eq!(
        dona.importar(historico(
            canal,
            vec![
                mensagem("discord:601", ana, DATA_MINIMA + 5, &corpo),
                mensagem("discord:602", ana, DATA_MINIMA + 6, CLARO),
            ],
        ))
        .await,
        RespostaDaImportacao::Recusada(RecusaDeImportacao::ServidorCego)
    );

    // O lote só com o blob entra.
    assert_eq!(
        dona.importar(historico(
            canal,
            vec![mensagem("discord:601", ana, DATA_MINIMA + 5, &corpo)],
        ))
        .await,
        RespostaDaImportacao::Historico {
            gravadas: 1,
            ja_estavam: 0
        }
    );
    daemon.shutdown();
    let conexao =
        rusqlite::Connection::open_with_flags(&banco, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let guardado: String = conexao.query_row(
        "SELECT body FROM messages WHERE origem = 'discord:601'",
        [],
        |linha| linha.get(0),
    )?;
    assert_eq!(guardado, corpo, "o servidor cego mexeu no blob");
    let do_claro: i64 = conexao.query_row(
        "SELECT COUNT(*) FROM messages WHERE origem = 'discord:602'",
        [],
        |linha| linha.get(0),
    )?;
    assert_eq!(do_claro, 0, "a mensagem em claro entrou");
    drop(conexao);
    let arquivo = std::fs::read(&banco)?;
    let wal = std::fs::read(pasta.path().join("seele.db-wal")).unwrap_or_default();
    for segredo in [SEGREDO, CLARO] {
        for bytes in [&arquivo, &wal] {
            assert!(
                !bytes
                    .windows(segredo.len())
                    .any(|janela| janela == segredo.as_bytes()),
                "o texto em claro está no arquivo do banco: {segredo}"
            );
        }
    }
    Ok(())
}

/// O blob como o app o manda a um servidor cego (ADR 0076 e 0077): o corpo de
/// `cego::cifrar_corpo`, com a chave de uma época, a AD presa ao canal e ao
/// autor — aqui, a pessoa importada. Confere, antes de devolver, que quem tem a
/// chave abre o blob e lê o segredo.
fn cifrado_de_teste(segredo: &str, canal: ChannelId, autor: PersonId) -> String {
    use seele_proto::cego::{abrir_corpo, cifrar_corpo, ChaveDoGrupo, Conteudo, Grupo};
    let chave = ChaveDoGrupo::sortear(1).expect("a chave sorteada");
    let grupo = Grupo([7; seele_proto::cego::BYTES_DO_GRUPO]);
    let blob = cifrar_corpo(
        &chave,
        &grupo,
        canal,
        autor,
        [3; 12],
        &Conteudo::texto(segredo),
    )
    .expect("a cifra do corpo");
    assert!(!blob.contains(segredo), "o blob tem o texto em claro");
    let aberto = abrir_corpo(
        |epoca| (epoca == chave.epoca).then_some(&chave),
        &grupo,
        canal,
        autor,
        &blob,
    )
    .expect("o blob abre");
    assert_eq!(aberto.texto, segredo);
    blob
}
