//! **A volta da bateria pelo relay, de ponta a ponta** (parte R da onda 3 do
//! plano de alcance): uma ligação que abriu pelo relay e cai no meio volta
//! sozinha — primeiro pelo caminho direto, como sempre; depois, com credencial
//! nova pedida à mesma fonte, pelo relay. Uma que entrou direto volta direto,
//! sem pedir relay a ninguém, e sem fonte nada muda.
//!
//! A rede é de mentira (o NAT, o TURN e o ponto de teste), o resto é o caminho
//! do produto: a corrida, o `CHAMA`, a discagem, o motor, a bateria e a volta.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use seele_enlace::teste::turn::{NatDeTeste, TurnDeTeste};

use super::a_volta_pelo_relay::{entrar, ponto_que_repassa_ao_anfitriao};
use super::tests::destino_na_chave;
use super::*;

/// Quanto a volta pode levar: a queda percebida (três `Ping` sem resposta), e
/// a volta inteira — o direto, o `CHAMA`, a discagem, a alocação, a chamada
/// com o relay e a discagem por ele.
const PRAZO_DA_VOLTA: Duration = Duration::from_secs(60);

/// Um anfitrião de mentira que **fica de pé**: aperta a mão (o `Hello`, o
/// desafio, a sessão) e responde a todo `Ping` com o `Pong`, para a bateria
/// só correr quando a rede cair de verdade. Conta as sessões abertas.
pub(super) async fn anfitriao_que_responde() -> (crate::transporte::Ponta, String, Arc<AtomicU32>) {
    let certificado = crate::transporte::CertificadoDtls::efemero().expect("certificado");
    let impressao = crate::client::hex(&certificado.impressao());
    let escuta = crate::transporte::Ponta::abrir(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        Some(crate::transporte::ConfigDoAnfitriao::novo(certificado)),
    )
    .await
    .expect("anfitrião");
    let sessoes = Arc::new(AtomicU32::new(0));
    let contando = Arc::clone(&sessoes);
    let aceitando = escuta.clone();
    tokio::spawn(async move {
        while let Some(conexao) = aceitando.aceitar().await {
            let contando = Arc::clone(&contando);
            tokio::spawn(async move {
                let Some((mut envio, mut recebe)) = conexao.controle() else {
                    return;
                };
                if crate::frame::read::<ClientMessage>(&mut recebe)
                    .await
                    .is_err()
                {
                    return;
                }
                if crate::frame::write(&mut envio, &ServerMessage::Challenge { nonce: vec![0; 32] })
                    .await
                    .is_err()
                {
                    return;
                }
                if crate::frame::read::<ClientMessage>(&mut recebe)
                    .await
                    .is_err()
                {
                    return;
                }
                let numero = contando.fetch_add(1, Ordering::SeqCst) + 1;
                if crate::frame::write(
                    &mut envio,
                    &ServerMessage::Session {
                        id: seele_proto::ids::SessionId(u64::from(numero)),
                        person: PersonId(1),
                        ssrc: seele_proto::ids::Ssrc(numero),
                        server: "servidor de teste".into(),
                        voice_rooms: vec![],
                        channels: vec![],
                        roles: vec![],
                        permissions: vec![],
                    },
                )
                .await
                .is_err()
                {
                    return;
                }
                // A conversa: cada `Ping` ganha o `Pong` dele, até a conexão cair.
                while let Ok(mensagem) = crate::frame::read::<ClientMessage>(&mut recebe).await {
                    if let ClientMessage::Ping { timestamp } = mensagem {
                        if crate::frame::write(&mut envio, &ServerMessage::Pong { timestamp })
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                }
                drop(conexao);
            });
        }
    });
    (escuta, impressao, sessoes)
}

/// Uma fonte que dá, a cada pedido, o próximo relay da lista (e nada quando
/// ela acaba), e conta os pedidos: a credencial é curta e pedida na hora, e a
/// volta tem de pedir uma nova.
fn fonte_em_fila(relays: Vec<seele_enlace::Relay>) -> (FonteDeRelays, Arc<AtomicU32>) {
    let pedidos = Arc::new(AtomicU32::new(0));
    let contando = Arc::clone(&pedidos);
    let fila = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from(
        relays,
    )));
    let fonte = FonteDeRelays::nova(move || {
        contando.fetch_add(1, Ordering::SeqCst);
        let proximo = fila.lock().expect("fila").pop_front();
        std::future::ready(proximo.into_iter().collect())
    });
    (fonte, pedidos)
}

/// Espera o motor dizer que voltou, e devolve a sessão nova.
pub(super) async fn ate_reconectar(enlace: &mut Enlace) -> SessionInfo {
    tokio::time::timeout(PRAZO_DA_VOLTA, async {
        loop {
            match enlace.proximo().await {
                Aviso::Reconectado { sessao, .. } => return *sessao,
                Aviso::Encerrado(motivo) => panic!("a sessão acabou em vez de voltar: {motivo:?}"),
                _ => {}
            }
        }
    })
    .await
    .expect("a sessão não voltou sozinha")
}

/// Espera o motor dizer que está na bateria (a queda foi percebida).
async fn ate_cair(enlace: &mut Enlace) {
    tokio::time::timeout(PRAZO_DA_VOLTA, async {
        loop {
            match enlace.proximo().await {
                Aviso::Estado {
                    estado: Link::InternalBattery { .. },
                    ..
                } => return,
                Aviso::Encerrado(motivo) => panic!("a sessão acabou em vez de cair: {motivo:?}"),
                _ => {}
            }
        }
    })
    .await
    .expect("a queda não foi percebida");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ligacao_que_abriu_pelo_relay_cai_e_volta_pelo_relay_sozinha() {
    let primeiro = TurnDeTeste::subir("ana", "segredo").await;
    let segundo = TurnDeTeste::subir("ana", "outra-senha").await;
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let (bilhete, chamados) =
        ponto_que_repassa_ao_anfitriao(host.clone(), Some(nat.clone()), nat.fora());
    let ponto: SocketAddr = bilhete.ponto.parse().expect("ponto");
    let _sem_ipv6 = crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto, Vec::new());
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        "chave-da-volta-pelo-relay",
        Some(&impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    let (fonte, pedidos) = fonte_em_fila(vec![
        primeiro.relay(OrigemDoRelay::SuaCloudflare),
        segundo.relay(OrigemDoRelay::SuaCloudflare),
    ]);

    let mut enlace = entrar(destino, bilhete, fonte)
        .await
        .expect("a primeira entrada pelo relay não abriu");
    assert_eq!(pedidos.load(Ordering::SeqCst), 1);
    assert_eq!(
        enlace.par_escolhido().expect("par").relay,
        Some(TipoDeRelay::SuaCloudflare)
    );
    let chamados_na_entrada = chamados.load(Ordering::SeqCst);

    // **A rede cai no meio**: o relay por onde a ligação andava some.
    drop(primeiro);
    let sessao = ate_reconectar(&mut enlace).await;

    assert_eq!(sessao.id, seele_proto::ids::SessionId(2), "uma sessão nova");
    assert_eq!(sessoes.load(Ordering::SeqCst), 2);
    assert_eq!(
        pedidos.load(Ordering::SeqCst),
        2,
        "a volta pediu credencial nova à fonte, uma vez"
    );
    assert!(
        chamados.load(Ordering::SeqCst) >= chamados_na_entrada + 2,
        "a volta chamou pelo ponto: a chamada de sempre e a com o relay"
    );
    assert!(segundo.contas.allocates.load(Ordering::Relaxed) > 0);
    assert_eq!(
        enlace.relay_do_caminho(),
        Some(OrigemDoRelay::SuaCloudflare)
    );
    // A conversa segue pelo relay novo.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(enlace.estado(), Link::Online);
    assert!(segundo.contas.repassados.load(Ordering::Relaxed) > 0);
    // O uso da volta soma no teto: os dois relays, cada um com o seu.
    let usos = enlace.uso_dos_relays();
    assert_eq!(usos.len(), 2, "o relay da entrada e o da volta: {usos:?}");
    assert!(usos[1].bytes_enviados() > 0 && usos[1].bytes_recebidos() > 0);
}

/// Um cabo entre quem liga e o anfitrião, que dá para cortar e emendar: cada
/// endereço de quem liga ganha um socket próprio do lado do anfitrião, como
/// um NAT que deixa tudo passar.
#[derive(Clone)]
struct Cabo {
    onde: SocketAddr,
    cortado: Arc<AtomicBool>,
}

impl Cabo {
    async fn ligar(anfitriao: SocketAddr) -> Self {
        let externa = Arc::new(
            tokio::net::UdpSocket::bind("127.0.0.1:0")
                .await
                .expect("cabo"),
        );
        let onde = externa.local_addr().expect("endereço");
        let cortado = Arc::new(AtomicBool::new(false));
        let lendo = Arc::clone(&cortado);
        tokio::spawn(async move {
            let mut lados: std::collections::HashMap<SocketAddr, Arc<tokio::net::UdpSocket>> =
                std::collections::HashMap::new();
            let mut balde = vec![0_u8; 4096];
            while let Ok((lidos, de)) = externa.recv_from(&mut balde).await {
                if lendo.load(Ordering::SeqCst) {
                    continue;
                }
                let lado = match lados.get(&de) {
                    Some(lado) => Arc::clone(lado),
                    None => {
                        let lado = Arc::new(
                            tokio::net::UdpSocket::bind("127.0.0.1:0")
                                .await
                                .expect("lado"),
                        );
                        let volta = Arc::clone(&lado);
                        let externa = Arc::clone(&externa);
                        let cortado = Arc::clone(&lendo);
                        tokio::spawn(async move {
                            let mut balde = vec![0_u8; 4096];
                            while let Ok((lidos, _)) = volta.recv_from(&mut balde).await {
                                if !cortado.load(Ordering::SeqCst) {
                                    let _ = externa.send_to(&balde[..lidos], de).await;
                                }
                            }
                        });
                        lados.insert(de, Arc::clone(&lado));
                        lado
                    }
                };
                let _ = lado.send_to(&balde[..lidos], anfitriao).await;
            }
        });
        Self { onde, cortado }
    }

    fn cortar(&self) {
        self.cortado.store(true, Ordering::SeqCst);
    }

    fn emendar(&self) {
        self.cortado.store(false, Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ligacao_que_entrou_direto_cai_e_volta_direto_sem_pedir_relay() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let cabo = Cabo::ligar(host.local_addr()).await;
    let (bilhete, _) = ponto_que_repassa_ao_anfitriao(host.clone(), None, cabo.onde);
    let mut destino = destino_na_chave(cabo.onde, "chave-da-volta-direta", Some(&impressao));
    destino.o_pino_prova_o_servidor = false;
    let (fonte, pedidos) = fonte_em_fila(vec![turn.relay(OrigemDoRelay::SuaCloudflare)]);

    let mut enlace = entrar(destino, bilhete, fonte)
        .await
        .expect("o direto não entrou");
    assert_eq!(enlace.par_escolhido().expect("par").relay, None);

    cabo.cortar();
    ate_cair(&mut enlace).await;
    cabo.emendar();
    ate_reconectar(&mut enlace).await;

    assert_eq!(sessoes.load(Ordering::SeqCst), 2);
    assert_eq!(pedidos.load(Ordering::SeqCst), 0, "ninguém pediu relay");
    assert_eq!(turn.contas.allocates.load(Ordering::Relaxed), 0);
    assert!(enlace.uso_dos_relays().is_empty());
    assert_eq!(enlace.relay_do_caminho(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn sem_fonte_a_ligacao_que_cai_volta_como_hoje() {
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let cabo = Cabo::ligar(host.local_addr()).await;
    let mut destino = destino_na_chave(cabo.onde, "chave-sem-fonte", Some(&impressao));
    destino.o_pino_prova_o_servidor = false;
    let mut enlace = Enlace::conectar(
        destino,
        SigningKey::from_bytes(&[9; 32]),
        Arc::new(crate::tofu::MemoryPinStore::new()),
    )
    .await
    .expect("o direto não entrou");

    cabo.cortar();
    ate_cair(&mut enlace).await;
    cabo.emendar();
    ate_reconectar(&mut enlace).await;

    assert_eq!(sessoes.load(Ordering::SeqCst), 2);
    assert!(enlace.uso_dos_relays().is_empty());
}
