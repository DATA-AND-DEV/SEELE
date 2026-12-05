//! **O servidor cego** (ADR 0076), pelo aperto de mão e pelo fio de verdade.
//!
//! O que prende a promessa: o banco e a pasta de anexos nunca têm o texto em
//! claro (e a mesma busca acha a marca num servidor em claro, o que prova que
//! ela procura); o claro é recusado e nada é gravado; a primeira época nasce
//! no app do dono; quem entra com o dono desligado recebe a chave de outro
//! membro; banir gira a chave e o banido fica de fora; dois giros na mesma
//! hora, só um vale; o convite com a chave; o par 15 fica de fora; os
//! remetentes de mídia não se repetem depois de um reinício; a voz cifrada
//! passa íntegra; a expulsão vale depois de um reinício, até a pessoa voltar
//! por convite; e o convite do dono e a recusa do `--cego` num banco em
//! claro, pelo `seeled` de verdade.
//!
//! Os pares são crus, como em `convite_vip.rs`, e cifram do lado do teste com
//! `seele_proto::cego`: o servidor não tem chave nenhuma.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::attachment::AttachmentHeader;
use seele_proto::cego::{
    self, AnexoCego, ChaveDeEnvelope, ChaveDeMembro, ChaveDoGrupo, Conteudo, EnvelopeDaChave,
    Grupo, RecusaCega,
};
use seele_proto::control::{
    AttachmentRefusal, ClientMessage, DisconnectReason, MessageRefusal, ServerMessage,
};
use seele_proto::ids::{ChannelId, ClientMessageId, PersonId, Ssrc, VoiceRoomId};
use seele_proto::quem_tem_a_chave::{self, EntradaDaLista, RegistroDaChave};
use seele_proto::stream::StreamType;
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};

mod comum;

const DONO: u8 = 1;
const CANAL: ChannelId = ChannelId(1);
const PRAZO: Duration = Duration::from_secs(10);

fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

fn assinante(semente: u8) -> SigningKey {
    SigningKey::from_bytes(&[semente; 32])
}

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(&assinante(semente).verifying_key().to_bytes())
}

/// O material de chave que o app nativo publica: a X25519 derivada da
/// semente, assinada pela identidade.
fn material(semente: u8) -> Vec<u8> {
    let publica = ChaveDeEnvelope::da_semente(&[semente; 32]).publica();
    let assinatura = assinante(semente).sign(&cego::o_que_se_assina(&publica));
    cego::material(&publica, &assinatura.to_bytes())
}

// ---------------------------------------------------------------------------
// O servidor
// ---------------------------------------------------------------------------

struct Casa {
    endereco: SocketAddr,
    daemon: Arc<Daemon>,
    pasta: tempfile::TempDir,
}

impl Casa {
    fn banco(&self) -> PathBuf {
        self.pasta.path().join("seele.db")
    }

    fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.banco()).expect("abrir o banco")
    }

    fn contar(&self, consulta: &str) -> i64 {
        self.sql()
            .query_row(consulta, [], |linha| linha.get(0))
            .expect("contar")
    }
}

fn config(pasta: &Path, cego: bool) -> ServerConfig {
    ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(impressao(DONO)),
        cego,
        ..ServerConfig::default()
    }
}

async fn subir_em(pasta: tempfile::TempDir, cego: bool) -> Casa {
    sem_degrau_4();
    let daemon = Arc::new(
        Daemon::bind(config(pasta.path(), cego))
            .await
            .expect("subir"),
    );
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Casa {
        endereco,
        daemon,
        pasta,
    }
}

async fn subir(cego: bool) -> Casa {
    subir_em(tempfile::tempdir().unwrap(), cego).await
}

// ---------------------------------------------------------------------------
// O par
// ---------------------------------------------------------------------------

struct Par {
    _ponta: seele_enlace::Ponta,
    conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    recebe: seele_enlace::Recebe,
    semente: u8,
    pessoa: PersonId,
    ssrc: Ssrc,
    sala: VoiceRoomId,
    caixa: VecDeque<ServerMessage>,
    grupo: Option<Grupo>,
    chaves: BTreeMap<u32, ChaveDoGrupo>,
    /// A lista de quem tem a chave, como chegou (o 17).
    lista: BTreeMap<(u32, PersonId), EntradaDaLista>,
    /// Quantas `CegoLista` chegaram.
    listas: usize,
    /// O resumo de cada envelope que chegou para mim, por época.
    meus_resumos: BTreeMap<u32, [u8; 32]>,
    /// Este par criou a primeira época (respondeu ao `CegoGire` da época 1),
    /// como o `criei_a_primeira` da `seele-sessao`.
    criei_a_primeira: bool,
}

/// Um aperto de mão inteiro. `Err(motivo)` quando o servidor recusou.
async fn tentar(
    endereco: SocketAddr,
    semente: u8,
    segredo: Option<&str>,
    faixa: seele_proto::Faixa,
) -> Result<std::result::Result<Par, DisconnectReason>> {
    let comum::Ligado {
        ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await?;
    let chave = assinante(semente);
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa,
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: segredo.map(str::to_owned),
            material_e2ee: Some(material(semente)),
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    loop {
        match frame::read::<ServerMessage>(&mut recebe).await? {
            ServerMessage::Challenge { nonce } => {
                frame::write(
                    &mut envio,
                    &ClientMessage::Response {
                        proof: chave
                            .sign(&comum::prova_amarrada(&conexao, &nonce))
                            .to_bytes()
                            .to_vec(),
                    },
                )
                .await?;
            }
            ServerMessage::Session {
                person,
                ssrc,
                voice_rooms,
                ..
            } => {
                return Ok(Ok(Par {
                    _ponta: ponta,
                    conexao,
                    envio,
                    recebe,
                    semente,
                    pessoa: person,
                    ssrc,
                    sala: voice_rooms.first().map_or(VoiceRoomId(1), |sala| sala.id),
                    caixa: VecDeque::new(),
                    grupo: None,
                    chaves: BTreeMap::new(),
                    lista: BTreeMap::new(),
                    listas: 0,
                    meus_resumos: BTreeMap::new(),
                    criei_a_primeira: false,
                }))
            }
            ServerMessage::Disconnecting { reason } => return Ok(Err(reason)),
            _ => {}
        }
    }
}

async fn entrar(endereco: SocketAddr, semente: u8, segredo: Option<&str>) -> Par {
    tokio::time::timeout(
        PRAZO,
        tentar(endereco, semente, segredo, seele_proto::FAIXA),
    )
    .await
    .expect("o aperto de mão teve resposta")
    .expect("o aperto de mão terminou")
    .expect("o servidor deixou entrar")
}

impl Par {
    fn minha_chave(&self) -> ChaveDeEnvelope {
        ChaveDeEnvelope::da_semente(&[self.semente; 32])
    }

    fn eu(&self) -> ChaveDeMembro {
        ChaveDeMembro {
            pessoa: self.pessoa,
            identidade: assinante(self.semente).verifying_key().to_bytes().to_vec(),
            material: material(self.semente),
        }
    }

    /// O que o app faz com o que chega: o grupo e as chaves.
    fn processar(&mut self, quadro: &ServerMessage) {
        match quadro {
            ServerMessage::CegoEstado { grupo, .. } => self.grupo = Some(*grupo),
            ServerMessage::CegoChaves { envelopes } => {
                let grupo = self.grupo.expect("o CegoEstado vem antes das chaves");
                for envelope in envelopes {
                    assert_eq!(
                        envelope.para, self.pessoa,
                        "chegou envelope de outra pessoa"
                    );
                    let chave = cego::abrir(
                        &self.minha_chave(),
                        &grupo,
                        envelope.epoca,
                        self.pessoa,
                        &envelope.selado,
                    )
                    .expect("o envelope abre com a minha chave");
                    self.meus_resumos.insert(
                        envelope.epoca,
                        quem_tem_a_chave::resumo_do_selado(&envelope.selado),
                    );
                    self.chaves.insert(chave.epoca, chave);
                }
            }
            ServerMessage::CegoLista {
                entradas, de_novo, ..
            } => {
                if *de_novo {
                    self.lista.clear();
                }
                for entrada in entradas {
                    quem_tem_a_chave::juntar(&mut self.lista, entrada.clone());
                }
                self.listas += 1;
            }
            _ => {}
        }
    }

    async fn mandar(&mut self, mensagem: &ClientMessage) {
        frame::write(&mut self.envio, mensagem)
            .await
            .expect("mandar");
    }

    /// O primeiro quadro (guardado ou novo) que `serve` aceita, em até
    /// `prazo`; os outros ficam na caixa.
    async fn esperar_por<T>(
        &mut self,
        prazo: Duration,
        mut serve: impl FnMut(&ServerMessage) -> Option<T>,
    ) -> Option<T> {
        if let Some(posicao) = self.caixa.iter().position(|quadro| serve(quadro).is_some()) {
            let quadro = self.caixa.remove(posicao)?;
            return serve(&quadro);
        }
        let fim = tokio::time::Instant::now() + prazo;
        loop {
            let quadro =
                tokio::time::timeout_at(fim, frame::read::<ServerMessage>(&mut self.recebe))
                    .await
                    .ok()?
                    .ok()?;
            self.processar(&quadro);
            if let Some(achado) = serve(&quadro) {
                return Some(achado);
            }
            self.caixa.push_back(quadro);
        }
    }

    async fn esperar<T>(&mut self, serve: impl FnMut(&ServerMessage) -> Option<T>) -> T {
        self.esperar_por(PRAZO, serve)
            .await
            .expect("o quadro esperado não chegou")
    }

    /// Lê até ter a chave da época, ou o prazo acabar.
    async fn ter_chave(&mut self, epoca: u32, prazo: Duration) -> bool {
        let fim = tokio::time::Instant::now() + prazo;
        while !self.chaves.contains_key(&epoca) {
            let Ok(Ok(quadro)) =
                tokio::time::timeout_at(fim, frame::read::<ServerMessage>(&mut self.recebe)).await
            else {
                return false;
            };
            self.processar(&quadro);
            self.caixa.push_back(quadro);
        }
        true
    }

    fn selar(&self, membro: &ChaveDeMembro, chave: &ChaveDoGrupo) -> EnvelopeDaChave {
        let publica = cego::conferir_material(&membro.identidade, &membro.material)
            .expect("o material do membro confere");
        let selado = cego::selar(
            &publica,
            cego::acaso().unwrap(),
            &self.grupo.expect("o grupo"),
            membro.pessoa,
            chave,
        )
        .expect("selar");
        EnvelopeDaChave {
            para: membro.pessoa,
            epoca: chave.epoca,
            selado: selado.to_vec(),
        }
    }

    /// Responde a um `CegoGire`: sorteia a chave, sela para cada membro (e
    /// para si) e manda `CegoNovaEpoca`.
    async fn girar(&mut self, epoca: u32, membros: &[ChaveDeMembro]) {
        let chave = ChaveDoGrupo::sortear(epoca).unwrap();
        let mut envelopes: Vec<EnvelopeDaChave> = membros
            .iter()
            .map(|membro| self.selar(membro, &chave))
            .collect();
        if !membros.iter().any(|m| m.pessoa == self.pessoa) {
            envelopes.push(self.selar(&self.eu(), &chave));
        }
        self.mandar(&ClientMessage::CegoNovaEpoca { epoca, envelopes })
            .await;
    }

    fn atual(&self) -> &ChaveDoGrupo {
        self.chaves.values().next_back().expect("alguma chave")
    }

    fn corpo(&self, canal: ChannelId, conteudo: &Conteudo) -> String {
        cego::cifrar_corpo(
            self.atual(),
            &self.grupo.unwrap(),
            canal,
            self.pessoa,
            cego::acaso().unwrap(),
            conteudo,
        )
        .expect("cifrar")
    }

    fn abrir(&self, canal: ChannelId, autor: PersonId, corpo: &str) -> Conteudo {
        cego::abrir_corpo(
            |epoca| self.chaves.get(&epoca),
            &self.grupo.unwrap(),
            canal,
            autor,
            corpo,
        )
        .expect("o corpo abre")
    }

    async fn escrever(&mut self, corpo: String, chave: u64) {
        self.mandar(&ClientMessage::SendMessage {
            channel: CANAL,
            body: corpo,
            replies_to: None,
            client_message_id: ClientMessageId(chave),
        })
        .await;
    }

    /// Sobe um anexo e devolve a recusa, se houve uma em até 5 s.
    async fn anexar(
        &mut self,
        header: AttachmentHeader,
        bytes: &[u8],
    ) -> Option<AttachmentRefusal> {
        let chave = header.client_message_id;
        let quadro = seele_proto::control::encode(&header).expect("codificar");
        let mut fluxo = self.conexao.open_uni().await.expect("abrir o fluxo");
        fluxo
            .write_all(&[StreamType::Attachment.byte()])
            .await
            .ok()?;
        fluxo
            .write_all(&u32::try_from(quadro.len()).unwrap().to_be_bytes())
            .await
            .ok()?;
        fluxo.write_all(&quadro).await.ok()?;
        fluxo.write_all(bytes).await.ok()?;
        fluxo.finish().ok()?;
        self.esperar_por(Duration::from_secs(5), |quadro| match quadro {
            ServerMessage::AttachmentRefused {
                client_message_id,
                reason,
            } if *client_message_id == chave => Some(Some(*reason)),
            ServerMessage::MessageReceived {
                attachment: Some(_),
                ..
            } => Some(None),
            _ => None,
        })
        .await
        .flatten()
    }

    /// A primeira época, pelo dono: espera o `CegoGire { 1 }` e responde.
    async fn criar_a_primeira(&mut self) {
        let membros = self
            .esperar(|quadro| match quadro {
                ServerMessage::CegoGire { epoca: 1, membros } => Some(membros.clone()),
                _ => None,
            })
            .await;
        self.girar(1, &membros).await;
        assert!(
            self.ter_chave(1, PRAZO).await,
            "a chave da época 1 não voltou ao dono"
        );
    }
}

fn recusa_cega(quadro: &ServerMessage) -> Option<RecusaCega> {
    match quadro {
        ServerMessage::CegoRecusado { motivo } => Some(*motivo),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// (a) o banco nunca guarda o claro
// ---------------------------------------------------------------------------

const MARCAS: [&str; 4] = [
    "MARCA-TEXTO-7f3a",
    "MARCA-LEGENDA-55e1",
    "MARCA-NOME-0d9c",
    "MARCA-ANEXO-91c2",
];

/// As marcas que aparecem em algum byte de algum arquivo debaixo de `pasta`.
fn marcas_no_disco(pasta: &Path) -> Vec<&'static str> {
    fn arquivos(pasta: &Path, saida: &mut Vec<PathBuf>) {
        for entrada in std::fs::read_dir(pasta).unwrap().flatten() {
            let caminho = entrada.path();
            if caminho.is_dir() {
                arquivos(&caminho, saida);
            } else {
                saida.push(caminho);
            }
        }
    }
    let mut todos = Vec::new();
    arquivos(pasta, &mut todos);
    assert!(
        todos.iter().any(|c| c.ends_with("seele.db")),
        "a busca não achou nem o banco: {todos:?}"
    );
    let bytes: Vec<Vec<u8>> = todos.iter().filter_map(|c| std::fs::read(c).ok()).collect();
    MARCAS
        .into_iter()
        .filter(|marca| {
            bytes.iter().any(|b| {
                b.windows(marca.len())
                    .any(|janela| janela == marca.as_bytes())
            })
        })
        .collect()
}

/// O texto, a legenda, o nome e os bytes de um anexo, mandados por um par;
/// cifrados num servidor cego, em claro no outro. Espera os dois gravados.
async fn mandar_as_marcas(casa: &Casa, cego: bool) {
    let mut dono = entrar(casa.endereco, DONO, None).await;
    if cego {
        dono.criar_a_primeira().await;
    }
    dono.mandar(&ClientMessage::JoinChannel { channel: CANAL })
        .await;

    let texto = format!("oi, {}", MARCAS[0]);
    let corpo = if cego {
        dono.corpo(CANAL, &Conteudo::texto(texto))
    } else {
        texto
    };
    dono.escrever(corpo, 1).await;
    let eu = dono.pessoa;
    dono.esperar(|quadro| match quadro {
        ServerMessage::MessageReceived {
            author,
            attachment: None,
            ..
        } if *author == eu => Some(()),
        _ => None,
    })
    .await;

    let claro = format!("o conteúdo do arquivo: {}", MARCAS[3])
        .repeat(50)
        .into_bytes();
    let (corpo, nome, tipo, bytes) = if cego {
        let conteudo = Conteudo {
            texto: format!("legenda {}", MARCAS[1]),
            anexo: Some(AnexoCego {
                nome: format!("{}.txt", MARCAS[2]),
                tipo: "text/plain".into(),
                tamanho: claro.len() as u64,
            }),
        };
        let cifrado = cego::cifrar_anexo(dono.atual(), cego::acaso().unwrap(), &claro).unwrap();
        (
            dono.corpo(CANAL, &conteudo),
            cego::NOME_NEUTRO.to_owned(),
            cego::TIPO_NEUTRO.to_owned(),
            cifrado,
        )
    } else {
        (
            format!("legenda {}", MARCAS[1]),
            format!("{}.txt", MARCAS[2]),
            "text/plain".to_owned(),
            claro,
        )
    };
    let header = AttachmentHeader {
        channel: CANAL,
        client_message_id: ClientMessageId(2),
        body: corpo,
        replies_to: None,
        file_name: nome,
        declared_type: tipo,
        declared_len: bytes.len() as u64,
        content_hash: seele_proto::attachment::hash(&bytes),
    };
    assert_eq!(
        dono.anexar(header, &bytes).await,
        None,
        "o anexo foi recusado"
    );
    assert_eq!(casa.contar("SELECT COUNT(*) FROM messages"), 2);
    assert_eq!(casa.contar("SELECT COUNT(*) FROM attachments"), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_banco_cego_nao_guarda_o_claro_e_o_em_claro_guarda() {
    let cega = subir(true).await;
    mandar_as_marcas(&cega, true).await;
    assert_eq!(
        marcas_no_disco(cega.pasta.path()),
        Vec::<&str>::new(),
        "o servidor cego guardou texto em claro"
    );

    // A prova de que a busca procura: o mesmo envio num servidor em claro
    // deixa as quatro marcas no disco.
    let clara = subir(false).await;
    mandar_as_marcas(&clara, false).await;
    assert_eq!(marcas_no_disco(clara.pasta.path()), MARCAS.to_vec());
    drop((cega.daemon, clara.daemon));
}

// ---------------------------------------------------------------------------
// (b) o claro é recusado, e nada é gravado
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_claro_e_recusado_e_nada_e_gravado() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira().await;

    dono.escrever("oi em claro".into(), 7).await;
    let recusa = dono
        .esperar(|quadro| match quadro {
            ServerMessage::MessageRejected {
                client_message_id: ClientMessageId(7),
                reason,
                ..
            } => Some(*reason),
            _ => None,
        })
        .await;
    assert_eq!(recusa, MessageRefusal::ServidorCego);

    // O anexo com nome de verdade, e o de nome neutro com bytes em claro.
    let bytes = vec![b'x'; 200];
    let com_nome = AttachmentHeader {
        channel: CANAL,
        client_message_id: ClientMessageId(8),
        body: dono.corpo(CANAL, &Conteudo::texto("legenda")),
        replies_to: None,
        file_name: "foto.png".into(),
        declared_type: "image/png".into(),
        declared_len: bytes.len() as u64,
        content_hash: seele_proto::attachment::hash(&bytes),
    };
    assert_eq!(
        dono.anexar(com_nome, &bytes).await,
        Some(AttachmentRefusal::Malformed)
    );
    let neutro_em_claro = AttachmentHeader {
        channel: CANAL,
        client_message_id: ClientMessageId(9),
        body: dono.corpo(CANAL, &Conteudo::texto("legenda")),
        replies_to: None,
        file_name: cego::NOME_NEUTRO.into(),
        declared_type: cego::TIPO_NEUTRO.into(),
        declared_len: bytes.len() as u64,
        content_hash: seele_proto::attachment::hash(&bytes),
    };
    assert_eq!(
        dono.anexar(neutro_em_claro, &bytes).await,
        Some(AttachmentRefusal::Malformed)
    );

    assert_eq!(casa.contar("SELECT COUNT(*) FROM messages"), 0);
    assert_eq!(casa.contar("SELECT COUNT(*) FROM attachments"), 0);
    let anexos = casa.pasta.path().join("anexos");
    let sobrou = std::fs::read_dir(&anexos)
        .map(|pasta| pasta.flatten().filter(|e| e.path().is_file()).count())
        .unwrap_or(0);
    assert_eq!(
        sobrou,
        0,
        "um anexo recusado deixou arquivo em {}",
        anexos.display()
    );
}

// ---------------------------------------------------------------------------
// (c) quem entra com o dono desligado recebe a chave de outro membro
// ---------------------------------------------------------------------------

/// Entrega a `quem` o que um `CegoFaltaChave` pede, das épocas que `par` tem.
async fn entregar_o_que_falta(par: &mut Par, quem: PersonId) {
    let (membro, epocas) = par
        .esperar(|quadro| match quadro {
            ServerMessage::CegoFaltaChave { membro, epocas } if membro.pessoa == quem => {
                Some((membro.clone(), epocas.clone()))
            }
            _ => None,
        })
        .await;
    let envelopes = epocas
        .iter()
        .filter_map(|epoca| par.chaves.get(epoca))
        .map(|chave| par.selar(&membro, chave))
        .collect();
    par.mandar(&ClientMessage::CegoEntregar { envelopes }).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_entra_com_o_dono_desligado_le_quando_um_membro_com_a_chave_conecta() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira().await;

    // Uma membro entra com o dono conectado: o dono é chamado a entregar.
    let mut kika = entrar(casa.endereco, 2, None).await;
    let estado = kika
        .esperar(|quadro| match quadro {
            ServerMessage::CegoEstado { epoca, .. } => Some(*epoca),
            _ => None,
        })
        .await;
    assert_eq!(estado, 1);
    entregar_o_que_falta(&mut dono, kika.pessoa).await;
    assert!(
        kika.ter_chave(1, PRAZO).await,
        "a Kika não recebeu a chave do dono"
    );

    // O dono escreve, e os dois saem.
    let corpo = dono.corpo(CANAL, &Conteudo::texto("bem-vinda ao grupo"));
    dono.escrever(corpo, 1).await;
    let do_dono = dono.pessoa;
    for _ in 0..50 {
        if casa.contar("SELECT COUNT(*) FROM messages") == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    drop(dono);
    drop(kika);
    tokio::time::sleep(Duration::from_millis(300)).await;

    // O Miro entra sem ninguém com a chave conectado: estado, e nenhuma chave.
    let mut miro = entrar(casa.endereco, 3, None).await;
    miro.esperar(|quadro| {
        matches!(quadro, ServerMessage::CegoEstado { epoca: 1, .. }).then_some(())
    })
    .await;
    assert!(!miro.ter_chave(1, Duration::from_millis(800)).await);

    // A Kika volta: o pedido pendente chega a ela na entrada, e ela entrega.
    let mut kika = entrar(casa.endereco, 2, None).await;
    assert!(
        kika.ter_chave(1, PRAZO).await,
        "a Kika voltou sem a própria chave"
    );
    entregar_o_que_falta(&mut kika, miro.pessoa).await;
    assert!(
        miro.ter_chave(1, PRAZO).await,
        "o Miro não recebeu a chave da Kika"
    );

    // E o Miro lê o que o dono escreveu antes de ele entrar.
    miro.mandar(&ClientMessage::FetchHistory {
        channel: CANAL,
        cursor: None,
        limit: 10,
    })
    .await;
    let corpo = miro
        .esperar(|quadro| match quadro {
            ServerMessage::MessageReceived { author, body, .. } if *author == do_dono => {
                Some(body.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(
        miro.abrir(CANAL, do_dono, &corpo).texto,
        "bem-vinda ao grupo"
    );
}

// ---------------------------------------------------------------------------
// (d) banir gira a chave, sem o banido; dois giros, só um vale
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn banir_gira_sem_o_banido_e_so_o_primeiro_giro_vale() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira().await;
    let mut kika = entrar(casa.endereco, 2, None).await;
    entregar_o_que_falta(&mut dono, kika.pessoa).await;
    assert!(kika.ter_chave(1, PRAZO).await);
    let mut xis = entrar(casa.endereco, 4, None).await;
    entregar_o_que_falta(&mut dono, xis.pessoa).await;
    assert!(xis.ter_chave(1, PRAZO).await);
    let banido = xis.pessoa;

    dono.mandar(&ClientMessage::BanPerson {
        person: banido,
        reason: None,
        expires_at: None,
    })
    .await;

    let gire = |quadro: &ServerMessage| match quadro {
        ServerMessage::CegoGire { epoca: 2, membros } => Some(membros.clone()),
        _ => None,
    };
    let para_o_dono = dono.esperar(gire).await;
    let para_a_kika = kika.esperar(gire).await;
    for membros in [&para_o_dono, &para_a_kika] {
        assert!(
            membros.iter().all(|m| m.pessoa != banido),
            "o giro pediu para selar ao banido"
        );
        assert!(membros.iter().any(|m| m.pessoa == kika.pessoa));
    }
    // O banido não foi chamado a girar.
    assert!(xis
        .esperar_por(Duration::from_millis(500), gire)
        .await
        .is_none());

    // Os dois giram na mesma hora: um vale, o outro ouve `EpocaFora`.
    let (_, _) = tokio::join!(dono.girar(2, &para_o_dono), kika.girar(2, &para_a_kika));
    let recusas = [
        dono.esperar_por(Duration::from_secs(2), recusa_cega).await,
        kika.esperar_por(Duration::from_secs(2), recusa_cega).await,
    ];
    assert_eq!(
        recusas
            .iter()
            .filter(|r| **r == Some(RecusaCega::EpocaFora))
            .count(),
        1,
        "dois giros simultâneos: exatamente um devia valer ({recusas:?})"
    );
    assert!(dono.ter_chave(2, PRAZO).await);
    assert!(kika.ter_chave(2, PRAZO).await);
    assert_eq!(
        dono.chaves[&2], kika.chaves[&2],
        "os dois ficaram com chaves diferentes da época 2"
    );
    assert_eq!(
        casa.contar(&format!(
            "SELECT COUNT(*) FROM cego_envelopes WHERE epoca = 2 AND pessoa = {}",
            banido.get()
        )),
        0,
        "o banido recebeu envelope da época nova"
    );
    assert_eq!(
        casa.contar("SELECT COUNT(*) FROM cego_envelopes WHERE epoca = 2"),
        2
    );
}

// ---------------------------------------------------------------------------
// (d2) a expulsão fica gravada: vale depois de reiniciar, até voltar por convite
// ---------------------------------------------------------------------------

/// Desliga o `seeled` da casa e sobe outro processo no mesmo banco (sem
/// `--cego`: um banco cego sobe cego).
async fn reiniciar(casa: Casa) -> Casa {
    casa.daemon
        .encerrar_avisando(DisconnectReason::ServerShuttingDown, Duration::from_secs(1))
        .await;
    let Casa { daemon, pasta, .. } = casa;
    drop(daemon);
    let casa = subir_em(pasta, false).await;
    assert!(casa.daemon.e_cego(), "um banco cego subiu em claro");
    casa
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_expulsao_vale_depois_de_reiniciar_ate_voltar_por_convite() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira().await;
    let mut kika = entrar(casa.endereco, 2, None).await;
    entregar_o_que_falta(&mut dono, kika.pessoa).await;
    assert!(kika.ter_chave(1, PRAZO).await);
    let mut xis = entrar(casa.endereco, 4, None).await;
    entregar_o_que_falta(&mut dono, xis.pessoa).await;
    assert!(xis.ter_chave(1, PRAZO).await);
    let expulso = xis.pessoa;
    let material_do_expulso = xis.eu();

    // O dono expulsa o Xis. O giro é pedido, e ninguém gira antes do reinício.
    dono.mandar(&ClientMessage::KickPerson { person: expulso })
        .await;
    let gire = |quadro: &ServerMessage| match quadro {
        ServerMessage::CegoGire { epoca: 2, membros } => Some(membros.clone()),
        _ => None,
    };
    let antes = dono.esperar(gire).await;
    assert!(antes.iter().all(|m| m.pessoa != expulso));
    assert_eq!(
        casa.contar(&format!(
            "SELECT COUNT(*) FROM cego_expulsos WHERE pessoa = {}",
            expulso.get()
        )),
        1,
        "a expulsão não foi gravada no banco"
    );
    drop(dono);
    drop(kika);
    drop(xis);
    tokio::time::sleep(Duration::from_millis(300)).await;

    // **Reinicia o seeled.** Era aqui que a expulsão, só da memória, se perdia.
    let casa = reiniciar(casa).await;

    // O dono volta: o giro pendente chega a ele, ainda sem o expulso.
    let mut dono = entrar(casa.endereco, DONO, None).await;
    let membros = dono.esperar(gire).await;
    assert!(
        membros.iter().all(|m| m.pessoa != expulso),
        "depois do reinício, o giro pediu para selar ao expulso"
    );
    assert!(
        dono.ter_chave(1, PRAZO).await,
        "o dono voltou sem a chave 1"
    );
    // Mesmo que quem gira o liste, o servidor deixa o expulso de fora.
    let mut com_o_expulso = membros.clone();
    com_o_expulso.push(material_do_expulso);
    dono.girar(2, &com_o_expulso).await;
    assert!(
        dono.ter_chave(2, PRAZO).await,
        "a época 2 não voltou ao dono"
    );
    assert_eq!(
        casa.contar(&format!(
            "SELECT COUNT(*) FROM cego_envelopes WHERE epoca = 2 AND pessoa = {}",
            expulso.get()
        )),
        0,
        "o expulso recebeu envelope da época nova depois do reinício"
    );

    // O expulso volta sem convite: entra (expulsar não é banir), mas não
    // recebe a época nova, ninguém é chamado a entregá-la, e ele não gira.
    let mut xis = entrar(casa.endereco, 4, None).await;
    xis.esperar(|quadro| {
        matches!(quadro, ServerMessage::CegoEstado { epoca: 2, .. }).then_some(())
    })
    .await;
    assert!(
        !xis.ter_chave(2, Duration::from_millis(800)).await,
        "o expulso recebeu a época 2 sem convite"
    );
    let falta_para_o_xis = |quadro: &ServerMessage| match quadro {
        ServerMessage::CegoFaltaChave { membro, .. } if membro.pessoa == expulso => Some(()),
        _ => None,
    };
    assert!(dono
        .esperar_por(Duration::from_millis(500), falta_para_o_xis)
        .await
        .is_none());
    drop(xis);
    tokio::time::sleep(Duration::from_millis(300)).await;

    // **Volta por convite**: o dono cria um convite com a chave atual.
    let segredo: [u8; 32] = cego::acaso().unwrap();
    let envelope = cego::selar_convite(
        &segredo,
        cego::acaso().unwrap(),
        &dono.grupo.unwrap(),
        &[dono.atual().clone()],
    )
    .unwrap();
    dono.mandar(&ClientMessage::CegoCriarConvite {
        observacao: "o Xis de volta".into(),
        entra_direto: true,
        envelope,
    })
    .await;
    let token = dono
        .esperar(|quadro| match quadro {
            ServerMessage::CegoConviteCriado { token } => Some(token.clone()),
            _ => None,
        })
        .await;
    let mut xis = entrar(casa.endereco, 4, Some(&token)).await;
    assert_eq!(
        casa.contar("SELECT COUNT(*) FROM cego_expulsos"),
        0,
        "voltar por convite não desfez a expulsão"
    );
    // O envelope do convite chega a ele, e quem tem a chave é chamado a
    // entregar o que lhe falta: ele recebe a época 2.
    xis.esperar(|quadro| match quadro {
        ServerMessage::CegoEnvelopeDoConvite { .. } => Some(()),
        _ => None,
    })
    .await;
    entregar_o_que_falta(&mut dono, expulso).await;
    assert!(
        xis.ter_chave(2, PRAZO).await,
        "quem voltou por convite não recebeu a época 2"
    );
}

// ---------------------------------------------------------------------------
// (e) o convite com a chave
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_entra_pelo_convite_com_a_chave_le_na_hora() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira().await;
    let corpo = dono.corpo(CANAL, &Conteudo::texto("antes do convite"));
    dono.escrever(corpo, 1).await;
    let do_dono = dono.pessoa;

    let segredo: [u8; 32] = cego::acaso().unwrap();
    let grupo = dono.grupo.unwrap();
    let envelope = cego::selar_convite(
        &segredo,
        cego::acaso().unwrap(),
        &grupo,
        &[dono.atual().clone()],
    )
    .unwrap();
    dono.mandar(&ClientMessage::CegoCriarConvite {
        observacao: "para a Nina".into(),
        entra_direto: true,
        envelope,
    })
    .await;
    let token = dono
        .esperar(|quadro| match quadro {
            ServerMessage::CegoConviteCriado { token } => Some(token.clone()),
            _ => None,
        })
        .await;
    // O dono sai: a Nina não conta com ninguém para entregar.
    drop(dono);
    tokio::time::sleep(Duration::from_millis(300)).await;

    let mut nina = entrar(casa.endereco, 5, Some(&token)).await;
    let do_convite = nina
        .esperar(|quadro| match quadro {
            ServerMessage::CegoEnvelopeDoConvite { envelope } => Some(envelope.clone()),
            _ => None,
        })
        .await;
    let chaves = cego::abrir_convite(&segredo, &nina.grupo.unwrap(), &do_convite).unwrap();
    let eu = nina.eu();
    let envelopes = chaves.iter().map(|chave| nina.selar(&eu, chave)).collect();
    nina.mandar(&ClientMessage::CegoEntregar { envelopes })
        .await;
    assert!(
        nina.ter_chave(1, PRAZO).await,
        "a Nina não guardou a chave do convite"
    );

    nina.mandar(&ClientMessage::FetchHistory {
        channel: CANAL,
        cursor: None,
        limit: 10,
    })
    .await;
    let corpo = nina
        .esperar(|quadro| match quadro {
            ServerMessage::MessageReceived { author, body, .. } if *author == do_dono => {
                Some(body.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(nina.abrir(CANAL, do_dono, &corpo).texto, "antes do convite");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn os_pedidos_cegos_num_servidor_em_claro_sao_recusados() {
    let casa = subir(false).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.mandar(&ClientMessage::CegoPedirRemetente).await;
    assert_eq!(dono.esperar(recusa_cega).await, RecusaCega::NaoECego);
    // E nenhum `CegoEstado` chegou.
    assert!(dono
        .esperar_por(Duration::from_millis(300), |q| matches!(
            q,
            ServerMessage::CegoEstado { .. }
        )
        .then_some(()))
        .await
        .is_none());
}

// ---------------------------------------------------------------------------
// (f) o par 15 fica de fora
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_par_15_nao_entra_num_servidor_cego_e_entra_num_em_claro() {
    let quinze = seele_proto::Faixa {
        minima: seele_proto::FAIXA.minima,
        maxima: 15,
    };
    let cega = subir(true).await;
    let desfecho = tentar(cega.endereco, 6, None, quinze).await.unwrap();
    assert_eq!(desfecho.err(), Some(DisconnectReason::Incompatible));

    let clara = subir(false).await;
    let desfecho = tentar(clara.endereco, 6, None, quinze).await.unwrap();
    assert!(
        desfecho.is_ok(),
        "o par 15 não entrou num servidor em claro"
    );
}

// ---------------------------------------------------------------------------
// (g) os remetentes de mídia não se repetem depois de um reinício
// ---------------------------------------------------------------------------

async fn remetente(par: &mut Par) -> u32 {
    par.mandar(&ClientMessage::CegoPedirRemetente).await;
    par.esperar(|quadro| match quadro {
        ServerMessage::CegoRemetente { remetente } => Some(*remetente),
        _ => None,
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn os_remetentes_nao_se_repetem_depois_de_um_reinicio() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    let primeiro = remetente(&mut dono).await;
    let segundo = remetente(&mut dono).await;
    assert_ne!(primeiro, segundo);
    drop(dono);
    casa.daemon
        .encerrar_avisando(DisconnectReason::ServerShuttingDown, Duration::from_secs(1))
        .await;
    let Casa { daemon, pasta, .. } = casa;
    drop(daemon);

    // O mesmo banco, outro processo: sobe cego sem pedir, e continua contando.
    sem_degrau_4();
    let mut config = config(pasta.path(), false);
    config.cego = false;
    let daemon = Arc::new(Daemon::bind(config).await.expect("subir de novo"));
    assert!(daemon.e_cego(), "um banco cego subiu em claro");
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    let mut dono = entrar(endereco, DONO, None).await;
    let depois = remetente(&mut dono).await;
    assert!(
        depois > segundo,
        "depois do reinício o remetente {depois} não passou dos de antes ({primeiro}, {segundo})"
    );
}

// ---------------------------------------------------------------------------
// (h) a voz cifrada passa íntegra, e quem recebe decifra
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_voz_cifrada_passa_integra_pelo_servidor_cego() {
    use seele_proto::cifra_de_midia::{Carga, Cifrador, Decifrador};
    use seele_proto::MediaHeader;

    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira().await;
    let mut kika = entrar(casa.endereco, 2, None).await;
    entregar_o_que_falta(&mut dono, kika.pessoa).await;
    assert!(kika.ter_chave(1, PRAZO).await);

    let sala = dono.sala;
    for par in [&mut dono, &mut kika] {
        par.mandar(&ClientMessage::EnterVoiceRoom {
            voice_room: sala,
            password: None,
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;

    let remetente = remetente(&mut kika).await;
    let mut cifrador = Cifrador::novo_cego(&kika.atual().chave_de_midia(), remetente);
    let opus: Vec<u8> = (0..80_u8).collect();
    let mut decifrador = Decifrador::com_chaves(&[dono.atual().chave_de_midia()]);
    let ouvinte = dono.conexao.clone();
    let mut chegaram = 0;
    for seq in 0..20_u16 {
        let carga = cifrador.cifrar(Carga::Voz, &opus).unwrap();
        let mut datagrama = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
        let tamanho = MediaHeader {
            ssrc: kika.ssrc.get(),
            seq,
            timestamp: u32::from(seq) * 960,
        }
        .encode_datagram(&carga, &mut datagrama)
        .unwrap();
        datagrama.truncate(tamanho);
        let _ = kika.conexao.send_datagram(datagrama);
        if let Ok(Ok(bytes)) =
            tokio::time::timeout(Duration::from_millis(300), ouvinte.read_datagram()).await
        {
            let (_, recebida) = MediaHeader::decode(&bytes).unwrap();
            assert_eq!(
                recebida,
                carga.as_slice(),
                "o servidor mexeu na carga cifrada"
            );
            let (de_quem, claro) = decifrador.decifrar_cego(Carga::Voz, recebida).unwrap();
            assert_eq!(de_quem, remetente);
            assert_eq!(claro, opus);
            chegaram += 1;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        chegaram >= 10,
        "só {chegaram} de 20 quadros de voz chegaram"
    );
}

// ---------------------------------------------------------------------------
// (i) o convite do dono, pelo `seeled` de verdade
// ---------------------------------------------------------------------------

fn seeled(pasta: &Path, argumentos: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_seeled"))
        .args(argumentos)
        .env("SEELE_DB", pasta.join("seele.db"))
        .env(seele_server::alcance::encontro::VARIAVEL, "nao")
        .output()
        .expect("rodar o seeled")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_convite_do_dono_faz_dono_quem_o_usa_primeiro() {
    let pasta = tempfile::tempdir().unwrap();
    let saida = seeled(
        pasta.path(),
        &["convite", "--dono", "dono", "--endereco", "vps.exemplo.org"],
    );
    let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
    assert!(
        saida.status.success(),
        "seeled convite --dono falhou: {texto}"
    );
    let link = texto
        .lines()
        .find_map(|linha| linha.strip_prefix("  seele://"))
        .expect("a linha `  seele://...` que o install.sh lê");
    assert!(
        link.starts_with("vps.exemplo.org:8383"),
        "o --endereco não foi para o link: {link}"
    );
    assert!(
        !texto.contains("para --dono"),
        "o install.sh leria isto como um seeled antigo"
    );
    let convite = seele_proto::uri::analisar(&format!("seele://{link}")).expect("o link analisa");
    let token = convite.token.clone().expect("o link leva o token");

    // Sem `--proprietario`: o dono vem do convite.
    sem_degrau_4();
    let mut sem_dono = config(pasta.path(), true);
    sem_dono.proprietario = None;
    let daemon = Arc::new(Daemon::bind(sem_dono).await.expect("subir"));
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    let mut quem = entrar(endereco, 7, Some(&token)).await;
    // Dono num servidor cego sem época: é chamado a criar a primeira.
    quem.criar_a_primeira().await;
    let dono_gravado: String = rusqlite::Connection::open(pasta.path().join("seele.db"))
        .unwrap()
        .query_row(
            "SELECT value FROM config WHERE key = 'proprietario'",
            [],
            |linha| linha.get(0),
        )
        .unwrap();
    assert_eq!(dono_gravado, impressao(7));

    // Com dono, `--dono` recusa com a frase.
    let saida = seeled(pasta.path(), &["convite", "--dono"]);
    assert!(!saida.status.success());
    assert!(
        String::from_utf8_lossy(&saida.stderr).contains("já tem dono"),
        "a recusa não disse por quê: {}",
        String::from_utf8_lossy(&saida.stderr)
    );
}

// ---------------------------------------------------------------------------
// (j) `--cego` num banco com mensagens em claro
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cego_num_banco_com_claro_e_recusado() {
    let clara = subir(false).await;
    let mut dono = entrar(clara.endereco, DONO, None).await;
    dono.escrever("uma mensagem em claro".into(), 1).await;
    let eu = dono.pessoa;
    dono.mandar(&ClientMessage::JoinChannel { channel: CANAL })
        .await;
    for _ in 0..50 {
        if clara.contar("SELECT COUNT(*) FROM messages") == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let _ = eu;
    drop(dono);
    clara
        .daemon
        .encerrar_avisando(DisconnectReason::ServerShuttingDown, Duration::from_secs(1))
        .await;
    let Casa { daemon, pasta, .. } = clara;
    drop(daemon);

    let erro = Daemon::bind(config(pasta.path(), true))
        .await
        .err()
        .expect("--cego subiu num banco com mensagens em claro");
    assert!(
        format!("{erro:#}").contains("em claro"),
        "a recusa não disse por quê: {erro:#}"
    );
}

// ---------------------------------------------------------------------------
// (l) a lista de quem tem a chave (o 17)
// ---------------------------------------------------------------------------

impl Par {
    fn identidade(&self) -> Vec<u8> {
        assinante(self.semente).verifying_key().to_bytes().to_vec()
    }

    /// O registro assinado do envelope que este par selou para `membro`.
    fn registro(&self, membro: &ChaveDeMembro, envelope: &EnvelopeDaChave) -> RegistroDaChave {
        let mut registro = RegistroDaChave {
            epoca: envelope.epoca,
            para: membro.pessoa,
            identidade_para: membro.identidade.clone(),
            material_para: membro.material.clone(),
            nome_para: format!("pessoa{:03}", membro.pessoa.0),
            por: self.pessoa,
            identidade_por: self.identidade(),
            quando: 1_796_300_000,
            resumo: quem_tem_a_chave::resumo_do_selado(&envelope.selado).to_vec(),
            assinatura: Vec::new(),
        };
        registro.assinatura = assinante(self.semente)
            .sign(&quem_tem_a_chave::o_que_o_registro_assina(
                &self.grupo.unwrap(),
                &registro,
            ))
            .to_bytes()
            .to_vec();
        registro
    }

    /// Manda os registros e espera a resposta do servidor.
    async fn registrar(&mut self, registros: Vec<RegistroDaChave>) -> Vec<EntradaDaLista> {
        self.mandar(&ClientMessage::CegoRegistrar { registros })
            .await;
        self.esperar(|quadro| match quadro {
            ServerMessage::CegoLista {
                entradas,
                resposta: true,
                ..
            } => Some(entradas.clone()),
            _ => None,
        })
        .await
    }

    /// Lê até a lista ter `n` linhas com registro, ou o prazo acabar.
    async fn ate_a_lista_ter(&mut self, n: usize) -> bool {
        let fim = tokio::time::Instant::now() + PRAZO;
        loop {
            if self.lista.values().filter(|e| e.registro.is_some()).count() >= n {
                return true;
            }
            let Ok(Ok(quadro)) =
                tokio::time::timeout_at(fim, frame::read::<ServerMessage>(&mut self.recebe)).await
            else {
                return false;
            };
            self.processar(&quadro);
            self.caixa.push_back(quadro);
        }
    }

    fn conferir(&self, epoca_atual: u32) -> quem_tem_a_chave::ListaConferida {
        let entradas: Vec<EntradaDaLista> = self.lista.values().cloned().collect();
        let identidade = self.identidade();
        quem_tem_a_chave::conferir_lista(
            &quem_tem_a_chave::Contexto {
                grupo: self.grupo.unwrap(),
                epoca_atual,
                eu: Some((self.pessoa, &identidade)),
                meus_envelopes: &self.meus_resumos,
                minhas_entregas: &[],
                criei_a_primeira: self.criei_a_primeira,
                // Nenhum par desta bateria abre um convite com a chave.
                primeira_do_convite: false,
            },
            &entradas,
        )
    }

    /// Cria a primeira época e registra o envelope que selou para si.
    async fn criar_a_primeira_e_registrar(&mut self) {
        let membros = self
            .esperar(|quadro| match quadro {
                ServerMessage::CegoGire { epoca: 1, membros } => Some(membros.clone()),
                _ => None,
            })
            .await;
        self.criei_a_primeira = true;
        let chave = ChaveDoGrupo::sortear(1).unwrap();
        let mut todos = membros;
        if !todos.iter().any(|m| m.pessoa == self.pessoa) {
            todos.push(self.eu());
        }
        let envelopes: Vec<EnvelopeDaChave> = todos.iter().map(|m| self.selar(m, &chave)).collect();
        let registros = todos
            .iter()
            .zip(&envelopes)
            .map(|(m, e)| self.registro(m, e))
            .collect();
        self.mandar(&ClientMessage::CegoNovaEpoca {
            epoca: 1,
            envelopes,
        })
        .await;
        assert!(self.ter_chave(1, PRAZO).await);
        self.registrar(registros).await;
    }

    /// Entrega o que falta a `quem`, e registra.
    async fn entregar_e_registrar(&mut self, quem: PersonId) -> Vec<EntradaDaLista> {
        let (membro, epocas) = self
            .esperar(|quadro| match quadro {
                ServerMessage::CegoFaltaChave { membro, epocas } if membro.pessoa == quem => {
                    Some((membro.clone(), epocas.clone()))
                }
                _ => None,
            })
            .await;
        let envelopes: Vec<EnvelopeDaChave> = epocas
            .iter()
            .filter_map(|epoca| self.chaves.get(epoca))
            .map(|chave| self.selar(&membro, chave))
            .collect();
        let registros = envelopes
            .iter()
            .map(|e| self.registro(&membro, e))
            .collect();
        self.mandar(&ClientMessage::CegoEntregar { envelopes })
            .await;
        self.registrar(registros).await
    }
}

/// **Três membros veem a mesma lista**, tudo confere; o servidor não guarda
/// registro forjado nem de envelope trocado; e um registro mudado no banco (o
/// servidor adulterado) não confere em quem lê.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lista_e_a_mesma_para_os_tres_e_o_registro_mudado_nao_confere() {
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    // A lista inteira (vazia) vem logo depois do estado, antes do giro.
    dono.esperar(|quadro| {
        matches!(quadro, ServerMessage::CegoLista { de_novo: true, .. }).then_some(())
    })
    .await;
    dono.criar_a_primeira_e_registrar().await;

    let mut kika = entrar(casa.endereco, 2, None).await;
    let resposta = dono.entregar_e_registrar(kika.pessoa).await;
    assert!(
        resposta.iter().all(|e| e.registro.is_some()),
        "o registro do dono para a Kika não foi guardado: {resposta:?}"
    );
    assert!(kika.ter_chave(1, PRAZO).await);

    let mut miro = entrar(casa.endereco, 3, None).await;
    let resposta = kika.entregar_e_registrar(miro.pessoa).await;
    assert!(resposta.iter().all(|e| e.registro.is_some()));
    assert!(miro.ter_chave(1, PRAZO).await);

    // Os três chegam à mesma lista, e tudo confere para cada um.
    for par in [&mut dono, &mut kika, &mut miro] {
        assert!(
            par.ate_a_lista_ter(3).await,
            "a lista de {} não chegou: {:?}",
            par.pessoa,
            par.lista
                .values()
                .map(|e| (e.epoca, e.para.0, e.registro.as_ref().map(|r| r.por.0)))
                .collect::<Vec<_>>()
        );
    }
    let listas: Vec<_> = [&dono, &kika, &miro]
        .iter()
        .map(|p| p.conferir(1))
        .collect();
    assert_eq!(listas[0].codigo, listas[1].codigo);
    assert_eq!(listas[1].codigo, listas[2].codigo);
    for lista in &listas {
        assert_eq!(lista.alarmes, 0, "{lista:#?}");
        assert_eq!(lista.para_conferir, 0, "{lista:#?}");
        assert_eq!(lista.pessoas.len(), 3);
    }
    let do_miro = listas[0]
        .pessoas
        .iter()
        .find(|p| p.pessoa == miro.pessoa)
        .unwrap();
    assert_eq!(do_miro.adicionada_por, Some(kika.pessoa));
    assert_eq!(casa.contar("SELECT COUNT(*) FROM cego_registros"), 3);

    // O servidor não guarda um registro em nome de outra pessoa (a Kika
    // assinando como se fosse o dono), nem um de envelope que não é o dele.
    let membro_miro = miro.eu();
    let envelope_falso = kika.selar(&membro_miro, kika.chaves.get(&1).unwrap());
    let mut forjado = kika.registro(&membro_miro, &envelope_falso);
    forjado.por = dono.pessoa;
    let resposta = kika.registrar(vec![forjado]).await;
    let guardado = resposta[0].registro.as_ref().unwrap();
    assert_eq!(
        guardado.por, kika.pessoa,
        "o primeiro registro continua o que vale"
    );
    assert_eq!(casa.contar("SELECT COUNT(*) FROM cego_registros"), 3);

    // O servidor adulterado: muda o nome no registro do Miro. Quem entra de
    // novo recebe a lista inteira, e ela não confere.
    casa.sql()
        .execute(
            "UPDATE cego_registros SET nome_para = 'Alguém de confiança' WHERE pessoa = ?1",
            [miro.pessoa.0 as i64],
        )
        .unwrap();
    drop(kika);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut kika = entrar(casa.endereco, 2, None).await;
    assert!(kika.ter_chave(1, PRAZO).await);
    assert!(kika.ate_a_lista_ter(3).await);
    let lista = kika.conferir(1);
    let adulterado = lista
        .pessoas
        .iter()
        .find(|p| p.pessoa == miro.pessoa)
        .unwrap();
    assert_eq!(
        adulterado.situacao,
        quem_tem_a_chave::Situacao::NaoConfere(quem_tem_a_chave::NaoConfere::Assinatura)
    );
    assert_eq!(lista.alarmes, 1);
    assert_ne!(
        lista.codigo, listas[0].codigo,
        "o código da lista mudou junto"
    );
}

/// **Um app 2.0.0 (que fala até o 16) continua entrando e conversando** num
/// servidor cego 17: recebe o estado e as chaves, entrega a quem chega, e
/// nunca recebe a lista (a variante 87 que ele não conhece). E o que ele
/// sela aparece na lista dos outros, sem registro.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_app_16_entra_conversa_e_nao_recebe_a_lista() {
    let dezesseis = seele_proto::Faixa {
        minima: seele_proto::FAIXA.minima,
        maxima: 16,
    };
    let casa = subir(true).await;
    let mut dono = entrar(casa.endereco, DONO, None).await;
    dono.criar_a_primeira_e_registrar().await;

    let mut velha = tokio::time::timeout(PRAZO, tentar(casa.endereco, 2, None, dezesseis))
        .await
        .unwrap()
        .unwrap()
        .expect("o app 16 entrou num servidor cego 17");
    velha
        .esperar(|quadro| matches!(quadro, ServerMessage::CegoEstado { .. }).then_some(()))
        .await;
    dono.entregar_e_registrar(velha.pessoa).await;
    assert!(
        velha.ter_chave(1, PRAZO).await,
        "o app 16 não recebeu a chave"
    );

    // Ela entrega ao Miro como a 2.0.0 entrega: sem registrar.
    let mut miro = entrar(casa.endereco, 3, None).await;
    entregar_o_que_falta(&mut velha, miro.pessoa).await;
    assert!(miro.ter_chave(1, PRAZO).await);

    // E escreve, e o Miro lê.
    let corpo = velha.corpo(CANAL, &Conteudo::texto("ainda na 2.0.0"));
    velha.escrever(corpo, 9).await;
    let de_quem = velha.pessoa;
    let corpo = miro
        .esperar(|quadro| match quadro {
            ServerMessage::MessageReceived { author, body, .. } if *author == de_quem => {
                Some(body.clone())
            }
            _ => None,
        })
        .await;
    assert_eq!(miro.abrir(CANAL, de_quem, &corpo).texto, "ainda na 2.0.0");

    // Nenhuma lista chegou a ela; o que ela selou aparece para o Miro sem
    // registro, e ela mesma com o registro do dono.
    tokio::time::sleep(Duration::from_millis(300)).await;
    while let Ok(Ok(quadro)) = tokio::time::timeout(
        Duration::from_millis(200),
        frame::read::<ServerMessage>(&mut velha.recebe),
    )
    .await
    {
        velha.processar(&quadro);
    }
    assert_eq!(velha.listas, 0, "a lista chegou a quem fala o 16");
    assert!(miro.ate_a_lista_ter(2).await);
    let fim = tokio::time::Instant::now() + PRAZO;
    while miro.lista.len() < 3 && tokio::time::Instant::now() < fim {
        if let Ok(Ok(quadro)) = tokio::time::timeout(
            Duration::from_millis(200),
            frame::read::<ServerMessage>(&mut miro.recebe),
        )
        .await
        {
            miro.processar(&quadro);
        }
    }
    let lista = miro.conferir(1);
    let do_miro = lista
        .pessoas
        .iter()
        .find(|p| p.pessoa == miro.pessoa)
        .unwrap();
    assert_eq!(do_miro.situacao, quem_tem_a_chave::Situacao::SemRegistro);
    let dela = lista.pessoas.iter().find(|p| p.pessoa == de_quem).unwrap();
    assert_eq!(dela.situacao, quem_tem_a_chave::Situacao::Conferida);
    assert_eq!(lista.alarmes, 0);
}
