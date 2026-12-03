//! **A ligação pela ponte de um amigo, de ponta a ponta** (desenho de alcance,
//! §3): quem liga não alcança o anfitrião (o NAT de teste larga o direto), não
//! tem Cloudflare, e o app de um amigo lembrado como ponte repassa — com o
//! aceite de quem recebe, pelo ponto, cifrado. O repasse é o `seele-repasse` de
//! verdade, atrás do [`crate::repasse_de_amigo::AtendenteDoRepasse`]; o ponto é
//! de mentira, mas fala o fio do ponto novo (`QUEM3` com `CHAVE`, `CONSULTA` e
//! `DECIDIU`).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex as Trava;

use seele_enlace::teste::turn::NatDeTeste;
use seele_proto::codigo::Codigo;
use seele_proto::encontro::{self as fio, aceite, linhas, Pedido3, Resposta3};

use super::a_volta_pelo_relay::{anfitriao_que_conta_os_hellos, entrar};
use super::tests::destino_na_chave;
use super::*;
use crate::repasse_de_amigo::{
    AmigoQueRepassa, AtendenteDoRepasse, DesfechoDaPonte, PoliticaDoRepasse, PonteDaLigacao,
};

const QUEM_LIGA: [u8; 32] = [9; 32];
const QUEM_RECEBE: [u8; 32] = [0x21; 32];
const MARIA: [u8; 32] = [0x51; 32];

fn publica(semente: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(semente).verifying_key().to_bytes()
}

fn codigo(semente: &[u8; 32]) -> Codigo {
    Codigo::da_chave(&publica(semente))
}

/// O que o ponto de mentira viu.
#[derive(Default)]
struct Visto {
    chamas: AtomicU32,
    consultas: AtomicU32,
    quem3: Trava<Vec<fio::Marca>>,
}

/// Como o ponto de mentira se comporta.
#[derive(Clone, Copy)]
struct Ponto {
    /// Se é o ponto novo (diz a `CHAVE` no `AQUI` do `QUEM3`, e conhece o
    /// `CONSULTA`).
    novo: bool,
    /// O que quem recebe decide, se perguntado.
    decide: aceite::Decisao,
}

/// O ponto: `CHAMA` volta `AQUI` com o lado de fora do NAT (e entrega os
/// candidatos ao anfitrião pela face do NAT, como no teste da volta pelo
/// relay); `QUEM3` da sala de Maria volta a sala dela, e o de quem recebe, o
/// lado de fora; `CONSULTA` é aberta com a semente de quem recebe (é a sala
/// dela que decidiria) e volta `DECIDIU`.
fn ponto(
    como: Ponto,
    anfitriao: crate::transporte::Ponta,
    nat: NatDeTeste,
    sala_da_maria: SocketAddr,
) -> (seele_proto::uri::Bilhete, Arc<Visto>) {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("ponto");
    socket.set_nonblocking(true).expect("não bloqueante");
    let onde = socket.local_addr().expect("endereço");
    let visto = Arc::new(Visto::default());
    let anotar = Arc::clone(&visto);
    let marcas_da_maria = fio::Marcas::da_sala(&codigo(&MARIA));
    let marcas_de_quem_recebe = fio::Marcas::da_sala(&codigo(&QUEM_RECEBE));
    tokio::spawn(async move {
        let socket = tokio::net::UdpSocket::from_std(socket).expect("tokio");
        let mut balde = [0_u8; fio::TAMANHO3 + 1];
        while let Ok((lidos, de)) = socket.recv_from(&mut balde).await {
            let datagrama = balde.get(..lidos).unwrap_or_default().to_vec();
            if let Some(aceite::PedidoDoAceite::Consulta(consulta)) = aceite::analisar(&datagrama) {
                if !como.novo {
                    continue;
                }
                anotar.consultas.fetch_add(1, Ordering::SeqCst);
                let Ok((_, volta)) = aceite::abrir_pedido(&QUEM_RECEBE, &consulta.envelope) else {
                    continue;
                };
                let resposta = aceite::decidiu(&aceite::Decidiu {
                    escuta: consulta.escuta,
                    decisao: aceite::selar_decisao(&volta, como.decide),
                });
                let _ = socket.send_to(&resposta, de).await;
                continue;
            }
            match fio::analisar3(&datagrama) {
                Some(Pedido3::Chama(chama)) => {
                    anotar.chamas.fetch_add(1, Ordering::SeqCst);
                    let mut faces = Vec::new();
                    for candidato in &chama.candidatos {
                        faces.push(nat.abrir_para(*candidato).await);
                    }
                    if !faces.is_empty() {
                        anfitriao.chamado(chama.credencial.texto(), &faces);
                    }
                    let resposta = fio::resposta3(&Resposta3::Aqui {
                        marca: chama.servidor,
                        endereco: nat.fora(),
                        dicas: Vec::new(),
                    });
                    let _ = socket.send_to(&resposta, de).await;
                }
                Some(Pedido3::Quem3 { marca }) => {
                    anotar.quem3.lock().expect("trava").push(marca.clone());
                    let (endereco, chave) = if marca == *marcas_da_maria.servidor()
                        || marca == *marcas_da_maria.escuta()
                    {
                        (sala_da_maria, publica(&MARIA))
                    } else if marca == *marcas_de_quem_recebe.servidor()
                        || marca == *marcas_de_quem_recebe.escuta()
                    {
                        (nat.fora(), publica(&QUEM_RECEBE))
                    } else {
                        let _ = socket
                            .send_to(&fio::resposta3(&Resposta3::Ninguem { marca }), de)
                            .await;
                        continue;
                    };
                    let aqui = fio::resposta3(&Resposta3::Aqui {
                        marca,
                        endereco,
                        dicas: Vec::new(),
                    });
                    let aqui = if como.novo {
                        linhas::com_chave(&aqui, &chave).expect("cabe")
                    } else {
                        aqui
                    };
                    let _ = socket.send_to(&aqui, de).await;
                }
                _ => {}
            }
        }
    });
    let bilhete =
        seele_proto::uri::Bilhete::novo(onde.to_string(), "198.51.100.4:41000").expect("bilhete");
    (bilhete, visto)
}

/// A sala de Maria: um socket do laço que entrega o que chega ao atendente
/// dela, como a sala pessoal faz (`seele-server`, `AtencoesDaSala`).
async fn sala_da_maria(
    amigos_dela: Vec<Codigo>,
    ligada: bool,
) -> (SocketAddr, Arc<AtendenteDoRepasse>) {
    let atendente = Arc::new(AtendenteDoRepasse::novo(
        MARIA,
        move |quem| amigos_dela.contains(quem),
        move || PoliticaDoRepasse {
            ligada,
            teto_bytes: 1_000_000_000,
            usado_no_mes: 0,
            rede_medida: Some(false),
            ip_publico: Some(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)),
        },
    ));
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("sala");
    let onde = socket.local_addr().expect("endereço");
    let atendendo = Arc::clone(&atendente);
    tokio::spawn(async move {
        let mut balde = [0_u8; 2048];
        while let Ok((lidos, de)) = socket.recv_from(&mut balde).await {
            if let Some(resposta) = atendendo.atender(de, balde.get(..lidos).unwrap_or_default()) {
                let _ = socket.send_to(&resposta, de).await;
            }
        }
    });
    (onde, atendente)
}

struct Cenario {
    resultado: Result<Enlace, ConnectError>,
    desfechos: Vec<DesfechoDaPonte>,
    visto: Arc<Visto>,
    maria: Arc<AtendenteDoRepasse>,
    hellos: Arc<AtomicU32>,
}

async fn ligar(
    como: Ponto,
    amigos_da_maria: Vec<Codigo>,
    ligada: bool,
    lembrados: Vec<AmigoQueRepassa>,
) -> Cenario {
    let (host, impressao, hellos) = anfitriao_que_conta_os_hellos().await;
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let (sala, maria) = sala_da_maria(amigos_da_maria, ligada).await;
    let (bilhete, visto) = ponto(como, host.clone(), nat.clone(), sala);
    let ponto_resolvido: SocketAddr = bilhete.ponto.parse().expect("ponto");
    let _sem_ipv6 =
        crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto_resolvido, Vec::new());
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        "chave-pela-ponte",
        Some(&impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    let desfechos = Arc::new(Trava::new(Vec::new()));
    let anotar = Arc::clone(&desfechos);
    let fonte = PonteDaLigacao {
        ponto: bilhete.ponto.clone(),
        amigos: lembrados,
        minha: SigningKey::from_bytes(&QUEM_LIGA),
        meu_nome: "Alexandre".to_owned(),
        aceite_de: Some(codigo(&QUEM_RECEBE)),
        ao_desfecho: Some(Arc::new(move |d| anotar.lock().expect("trava").push(d))),
    }
    .fonte();
    let resultado = entrar(destino, bilhete, fonte).await;
    let desfechos = desfechos.lock().expect("trava").clone();
    Cenario {
        resultado,
        desfechos,
        visto,
        maria,
        hellos,
    }
}

fn maria_lembrada() -> Vec<AmigoQueRepassa> {
    vec![AmigoQueRepassa {
        codigo: codigo(&MARIA),
        nome: "Maria".to_owned(),
    }]
}

const ACEITA: Ponto = Ponto {
    novo: true,
    decide: aceite::Decisao::Aceito,
};

#[tokio::test(flavor = "multi_thread")]
async fn so_abre_pela_ponte_da_maria_e_com_o_aceite_de_quem_recebe() {
    let cenario = ligar(ACEITA, vec![codigo(&QUEM_LIGA)], true, maria_lembrada()).await;
    let enlace = cenario.resultado.expect("a ligação pela ponte não entrou");
    assert_eq!(
        cenario.desfechos,
        vec![DesfechoDaPonte::Pela {
            ponte: "Maria".to_owned()
        }]
    );
    assert_eq!(cenario.visto.consultas.load(Ordering::SeqCst), 1);
    assert_eq!(cenario.hellos.load(Ordering::SeqCst), 1);
    let par = enlace.par_escolhido().expect("par");
    assert_eq!(par.relay, Some(TipoDeRelay::Repasse));
    assert_eq!(
        enlace.relay_do_caminho(),
        Some(OrigemDoRelay::Repasse {
            nome: "Maria".to_owned()
        })
    );
    assert_eq!(
        enlace.relay_no_caminho(),
        Some(RelayNoCaminho::PonteDeAmigo {
            nome: "Maria".to_owned()
        }),
        "a tela diz «pela ponte de Maria»"
    );
    assert!(
        cenario.maria.usado_no_mes().is_some_and(|bytes| bytes > 0),
        "o repasse da Maria passou a conversa"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_recebe_recusa_e_a_ponte_nem_emite() {
    let cenario = ligar(
        Ponto {
            novo: true,
            decide: aceite::Decisao::Recusado,
        },
        vec![codigo(&QUEM_LIGA)],
        true,
        maria_lembrada(),
    )
    .await;
    assert_eq!(cenario.resultado.err(), Some(ConnectError::NatNaoAbriu));
    assert_eq!(
        cenario.desfechos,
        vec![DesfechoDaPonte::Recusado {
            ponte: "Maria".to_owned()
        }]
    );
    assert_eq!(
        cenario.maria.usado_no_mes(),
        None,
        "a ponte não vê o destino antes do aceite"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ponte_desligada_diz_agora_nao_e_ninguem_e_perguntado() {
    let cenario = ligar(ACEITA, vec![codigo(&QUEM_LIGA)], false, maria_lembrada()).await;
    assert_eq!(cenario.resultado.err(), Some(ConnectError::NatNaoAbriu));
    assert_eq!(cenario.desfechos, vec![DesfechoDaPonte::NenhumaServeAgora]);
    assert_eq!(cenario.visto.consultas.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_nao_e_amigo_da_ponte_nao_recebe_credencial() {
    let cenario = ligar(ACEITA, vec![codigo(&[1; 32])], true, maria_lembrada()).await;
    assert_eq!(cenario.resultado.err(), Some(ConnectError::NatNaoAbriu));
    assert_eq!(cenario.desfechos, vec![DesfechoDaPonte::NenhumaServeAgora]);
    assert_eq!(cenario.maria.usado_no_mes(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn so_os_amigos_lembrados_como_ponte_sao_procurados() {
    let pasta = std::env::temp_dir().join(format!("seele-ponte-lembrados-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    let mut agenda = crate::agenda::Agenda::abrir(pasta.join("agenda")).expect("agenda");
    agenda
        .adicionar_amigo(codigo(&MARIA), "Maria")
        .expect("maria");
    agenda
        .adicionar_amigo(codigo(&[0x33; 32]), "Rafa")
        .expect("rafa");
    agenda
        .lembrar_repasse(codigo(&MARIA), true, 10)
        .expect("lembrar");
    let lembrados: Vec<AmigoQueRepassa> = agenda
        .amigos_que_repassam()
        .into_iter()
        .map(|contato| AmigoQueRepassa {
            codigo: contato.codigo,
            nome: contato.nome.clone().unwrap_or_default(),
        })
        .collect();

    let cenario = ligar(ACEITA, vec![codigo(&QUEM_LIGA)], true, lembrados).await;
    assert!(cenario.resultado.is_ok());
    let rafa = fio::Marcas::da_sala(&codigo(&[0x33; 32]));
    let perguntadas = cenario.visto.quem3.lock().expect("trava").clone();
    assert!(
        perguntadas
            .iter()
            .all(|marca| marca != rafa.servidor() && marca != rafa.escuta()),
        "o ponto aprendeu um amigo que não é ponte"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

#[tokio::test(flavor = "multi_thread")]
async fn com_o_ponto_antigo_a_ponte_nao_entra_e_nada_muda() {
    let cenario = ligar(
        Ponto {
            novo: false,
            decide: aceite::Decisao::Aceito,
        },
        vec![codigo(&QUEM_LIGA)],
        true,
        maria_lembrada(),
    )
    .await;
    assert_eq!(cenario.resultado.err(), Some(ConnectError::NatNaoAbriu));
    assert_eq!(cenario.desfechos, vec![DesfechoDaPonte::PontoAntigo]);
    assert_eq!(cenario.visto.consultas.load(Ordering::SeqCst), 0);
    assert_eq!(cenario.maria.usado_no_mes(), None);
}

/// **A volta pela ponte, dentro da mesma ligação** (parte R da onda 3): a
/// ligação abriu pela ponte da Maria com o aceite de quem recebe, e o repasse
/// dela cai no meio. A volta da bateria pede a credencial de novo à Maria, e
/// **não pergunta de novo** a quem recebe: o aceite desta ponte já foi dado
/// nesta ligação.
#[tokio::test(flavor = "multi_thread")]
async fn o_repasse_da_maria_cai_e_a_volta_pede_de_novo_a_ela_sem_perguntar_de_novo() {
    use super::a_volta_da_bateria_pelo_relay::{anfitriao_que_responde, ate_reconectar};

    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let (sala, maria) = sala_da_maria(vec![codigo(&QUEM_LIGA)], true).await;
    let (bilhete, visto) = ponto(ACEITA, host.clone(), nat.clone(), sala);
    let ponto_resolvido: SocketAddr = bilhete.ponto.parse().expect("ponto");
    let _sem_ipv6 =
        crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto_resolvido, Vec::new());
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        "chave-da-volta-pela-ponte",
        Some(&impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    let desfechos = Arc::new(Trava::new(Vec::new()));
    let anotar = Arc::clone(&desfechos);
    let fonte = PonteDaLigacao {
        ponto: bilhete.ponto.clone(),
        amigos: maria_lembrada(),
        minha: SigningKey::from_bytes(&QUEM_LIGA),
        meu_nome: "Alexandre".to_owned(),
        aceite_de: Some(codigo(&QUEM_RECEBE)),
        ao_desfecho: Some(Arc::new(move |d| anotar.lock().expect("trava").push(d))),
    }
    .fonte();
    let mut enlace = entrar(destino, bilhete, fonte)
        .await
        .expect("a ligação pela ponte não entrou");
    assert_eq!(visto.consultas.load(Ordering::SeqCst), 1);

    // O repasse da Maria cai no meio da ligação.
    assert!(maria.encerrar().is_some(), "o repasse estava de pé");
    ate_reconectar(&mut enlace).await;

    let pela_maria = DesfechoDaPonte::Pela {
        ponte: "Maria".to_owned(),
    };
    assert_eq!(
        desfechos.lock().expect("trava").clone(),
        vec![pela_maria.clone(), pela_maria]
    );
    assert_eq!(
        visto.consultas.load(Ordering::SeqCst),
        1,
        "a volta perguntou de novo a quem recebe, dentro da mesma ligação"
    );
    assert_eq!(sessoes.load(Ordering::SeqCst), 2);
    assert_eq!(
        enlace.relay_do_caminho(),
        Some(OrigemDoRelay::Repasse {
            nome: "Maria".to_owned()
        })
    );
    assert_eq!(enlace.uso_dos_relays().len(), 2);
    assert!(
        maria.usado_no_mes().is_some_and(|bytes| bytes > 0),
        "o repasse novo da Maria passa a conversa"
    );
}

/// Um anfitrião 14 que guarda o que quem entra manda entre o desafio e a
/// prova, e só então abre a sessão.
async fn anfitriao_que_guarda_o_aperto() -> (
    crate::transporte::Ponta,
    String,
    Arc<Trava<Vec<seele_proto::control::ClientMessage>>>,
) {
    use seele_proto::control::{ClientMessage, ServerMessage};

    let certificado = crate::transporte::CertificadoDtls::efemero().expect("certificado");
    let impressao = crate::client::hex(&certificado.impressao());
    let escuta = crate::transporte::Ponta::abrir(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        Some(crate::transporte::ConfigDoAnfitriao::novo(certificado)),
    )
    .await
    .expect("anfitrião");
    let aperto = Arc::new(Trava::new(Vec::new()));
    let guardando = Arc::clone(&aperto);
    let aceitando = escuta.clone();
    tokio::spawn(async move {
        let mut de_pe = Vec::new();
        while let Some(conexao) = aceitando.aceitar().await {
            let Some((mut envio, mut recebe)) = conexao.controle() else {
                continue;
            };
            if crate::frame::read::<ClientMessage>(&mut recebe)
                .await
                .is_err()
            {
                continue;
            }
            let desafio = ServerMessage::Challenge { nonce: vec![0; 32] };
            if crate::frame::write(&mut envio, &desafio).await.is_err() {
                continue;
            }
            loop {
                let Ok(mensagem) = crate::frame::read::<ClientMessage>(&mut recebe).await else {
                    break;
                };
                let prova = matches!(mensagem, ClientMessage::Response { .. });
                guardando.lock().expect("trava").push(mensagem);
                if prova {
                    break;
                }
            }
            let _ = crate::frame::write(
                &mut envio,
                &ServerMessage::Session {
                    id: seele_proto::ids::SessionId(1),
                    person: PersonId(1),
                    ssrc: seele_proto::ids::Ssrc(1),
                    server: "servidor de teste".into(),
                    voice_rooms: vec![],
                    channels: vec![],
                    roles: vec![],
                    permissions: vec![],
                },
            )
            .await;
            de_pe.push((conexao, envio, recebe));
        }
    });
    (escuta, impressao, aperto)
}

/// **A entrada num servidor pela ponte de um amigo** (onda 4 do alcance, parte
/// A; ADR 0074): o direto não abre e não há Cloudflare; a ponte da Maria entra
/// **sem perguntar a ninguém** (`aceite_de: None`: quem hospeda decidiu de
/// antemão, pela opção do servidor), e o aperto de mão declara a ponte ao
/// servidor 14 antes da prova.
#[tokio::test(flavor = "multi_thread")]
async fn a_entrada_num_servidor_pela_ponte_nao_pergunta_e_declara_a_ponte() {
    use seele_proto::control::ClientMessage;

    let (host, impressao, aperto) = anfitriao_que_guarda_o_aperto().await;
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let (sala, maria) = sala_da_maria(vec![codigo(&QUEM_LIGA)], true).await;
    let (bilhete, visto) = ponto(ACEITA, host.clone(), nat.clone(), sala);
    let ponto_resolvido: SocketAddr = bilhete.ponto.parse().expect("ponto");
    let _sem_ipv6 =
        crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto_resolvido, Vec::new());
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        "chave-do-servidor-pela-ponte",
        Some(&impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    let desfechos = Arc::new(Trava::new(Vec::new()));
    let anotar = Arc::clone(&desfechos);
    let fonte = PonteDaLigacao {
        ponto: bilhete.ponto.clone(),
        amigos: maria_lembrada(),
        minha: SigningKey::from_bytes(&QUEM_LIGA),
        meu_nome: "Alexandre".to_owned(),
        aceite_de: None,
        ao_desfecho: Some(Arc::new(move |d| anotar.lock().expect("trava").push(d))),
    }
    .fonte();
    let enlace = entrar(destino, bilhete, fonte)
        .await
        .expect("a entrada pela ponte não abriu");

    assert_eq!(
        visto.consultas.load(Ordering::SeqCst),
        0,
        "a entrada num servidor não pergunta a ninguém"
    );
    assert_eq!(
        desfechos.lock().expect("trava").clone(),
        vec![DesfechoDaPonte::Pela {
            ponte: "Maria".to_owned()
        }]
    );
    assert_eq!(
        enlace.relay_do_caminho(),
        Some(OrigemDoRelay::Repasse {
            nome: "Maria".to_owned()
        })
    );
    let visto_no_aperto = aperto.lock().expect("trava").clone();
    assert_eq!(visto_no_aperto.len(), 2, "{visto_no_aperto:?}");
    assert_eq!(
        visto_no_aperto.first(),
        Some(&ClientMessage::EntroPelaPonte {
            ponte: "Maria".to_owned()
        }),
        "a declaração vem antes da prova"
    );
    assert!(matches!(
        visto_no_aperto.get(1),
        Some(ClientMessage::Response { .. })
    ));
    assert!(maria.usado_no_mes().is_some_and(|bytes| bytes > 0));
}
