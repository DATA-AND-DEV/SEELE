//! **A volta pelo relay de ponta a ponta** (desenho de alcance, decisão 9):
//! quem liga pelo ponto, o anfitrião atrás de um NAT que não deixa entrar quem
//! liga, e um servidor TURN de teste. O caminho do produto inteiro — a
//! corrida, o `CHAMA`, o ponto, a discagem, o aperto — com uma rede de mentira.

use std::sync::atomic::{AtomicU32, Ordering};

use seele_enlace::teste::turn::{NatDeTeste, TurnDeTeste};

use super::tests::destino_na_chave;
use super::*;

/// Um anfitrião de mentira (o aperto do protocolo até o `Session`), que conta
/// os `Hello`, e a ponta dele, para o ponto de mentira lhe entregar o
/// `CHAMADO`.
pub(super) async fn anfitriao_que_conta_os_hellos(
) -> (crate::transporte::Ponta, String, Arc<AtomicU32>) {
    let certificado = crate::transporte::CertificadoDtls::efemero().expect("certificado");
    let impressao = crate::client::hex(&certificado.impressao());
    let escuta = crate::transporte::Ponta::abrir(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        Some(crate::transporte::ConfigDoAnfitriao::novo(certificado)),
    )
    .await
    .expect("anfitrião");
    let hellos = Arc::new(AtomicU32::new(0));
    let contando = Arc::clone(&hellos);
    let aceitando = escuta.clone();
    tokio::spawn(async move {
        let mut de_pe = Vec::new();
        while let Some(conexao) = aceitando.aceitar().await {
            let Some((mut envio, mut recebe)) = conexao.controle() else {
                continue;
            };
            if crate::frame::read::<seele_proto::control::ClientMessage>(&mut recebe)
                .await
                .is_err()
            {
                continue;
            }
            contando.fetch_add(1, Ordering::SeqCst);
            if crate::frame::write(
                &mut envio,
                &seele_proto::control::ServerMessage::Challenge { nonce: vec![0; 32] },
            )
            .await
            .is_err()
            {
                continue;
            }
            if crate::frame::read::<seele_proto::control::ClientMessage>(&mut recebe)
                .await
                .is_err()
            {
                continue;
            }
            let _ = crate::frame::write(
                &mut envio,
                &seele_proto::control::ServerMessage::Session {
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
    (escuta, impressao, hellos)
}

/// Um ponto de encontro de mentira: todo `CHAMA` volta `AQUI` com
/// `publico`. Os candidatos que o `CHAMA` traz (o endereço no relay) chegam ao
/// anfitrião como chegariam pelo ponto, no `CHAMADO`: pela face do NAT que
/// fala com cada um. Devolve o bilhete e quantos `CHAMA` chegaram.
pub(super) fn ponto_que_repassa_ao_anfitriao(
    anfitriao: crate::transporte::Ponta,
    nat: Option<NatDeTeste>,
    publico: SocketAddr,
) -> (seele_proto::uri::Bilhete, Arc<AtomicU32>) {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("ponto");
    socket.set_nonblocking(true).expect("não bloqueante");
    let onde = socket.local_addr().expect("endereço");
    let chamados = Arc::new(AtomicU32::new(0));
    let contando = Arc::clone(&chamados);
    tokio::spawn(async move {
        let socket = tokio::net::UdpSocket::from_std(socket).expect("tokio");
        let mut balde = [0_u8; seele_proto::encontro::TAMANHO3 + 1];
        while let Ok((lidos, de)) = socket.recv_from(&mut balde).await {
            let Some(seele_proto::encontro::Pedido3::Chama(chama)) =
                seele_proto::encontro::analisar3(balde.get(..lidos).unwrap_or_default())
            else {
                continue;
            };
            contando.fetch_add(1, Ordering::SeqCst);
            if let Some(nat) = &nat {
                let mut faces = Vec::new();
                for candidato in &chama.candidatos {
                    faces.push(nat.abrir_para(*candidato).await);
                }
                if !faces.is_empty() {
                    anfitriao.chamado(chama.credencial.texto(), &faces);
                }
            }
            let resposta =
                seele_proto::encontro::resposta3(&seele_proto::encontro::Resposta3::Aqui {
                    marca: chama.servidor,
                    endereco: publico,
                    dicas: Vec::new(),
                });
            let _ = socket.send_to(&resposta, de).await;
        }
    });
    let bilhete =
        seele_proto::uri::Bilhete::novo(onde.to_string(), "198.51.100.4:41000").expect("bilhete");
    (bilhete, chamados)
}

/// Uma fonte de relays que conta quantas vezes foi chamada.
fn fonte_que_conta(relays: Vec<seele_enlace::Relay>) -> (FonteDeRelays, Arc<AtomicU32>) {
    let pedidos = Arc::new(AtomicU32::new(0));
    let contando = Arc::clone(&pedidos);
    let fonte = FonteDeRelays::nova(move || {
        contando.fetch_add(1, Ordering::SeqCst);
        std::future::ready(relays.clone())
    });
    (fonte, pedidos)
}

pub(super) async fn entrar(
    destino: Destino,
    bilhete: seele_proto::uri::Bilhete,
    fonte: FonteDeRelays,
) -> Result<Enlace, ConnectError> {
    let (olhos, _andamentos) = mpsc::unbounded_channel();
    tokio::time::timeout(
        Duration::from_secs(40),
        Enlace::conectar_entre_com_o_quarto(
            vec![destino],
            Some(bilhete),
            SigningKey::from_bytes(&[9; 32]),
            Arc::new(crate::tofu::MemoryPinStore::new()),
            olhos,
            None,
            Some(fonte),
        ),
    )
    .await
    .expect("a chegada não terminou")
}

#[tokio::test(flavor = "multi_thread")]
async fn o_anfitriao_atende_e_o_nat_nao_deixa_e_a_volta_pelo_relay_entra() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, impressao, hellos) = anfitriao_que_conta_os_hellos().await;
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let (bilhete, chamados) =
        ponto_que_repassa_ao_anfitriao(host.clone(), Some(nat.clone()), nat.fora());
    // Sem IPv6 global para dizer: a segunda chamada pelo IPv6 não sai.
    let ponto: SocketAddr = bilhete.ponto.parse().expect("ponto");
    let _sem_ipv6 = crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto, Vec::new());
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        "chave-pelo-relay",
        Some(&impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    let (fonte, pedidos) = fonte_que_conta(vec![turn.relay(OrigemDoRelay::SuaCloudflare)]);

    let enlace = entrar(destino, bilhete, fonte)
        .await
        .expect("a volta pelo relay não entrou");

    assert_eq!(
        pedidos.load(Ordering::SeqCst),
        1,
        "a fonte é chamada uma vez, no fim"
    );
    assert!(
        chamados.load(Ordering::SeqCst) >= 2,
        "a chamada de sempre e a com o relay"
    );
    assert_eq!(hellos.load(Ordering::SeqCst), 1);
    assert!(
        nat.largados() > 0,
        "o caminho direto foi tentado e o NAT o largou"
    );
    let par = enlace.par_escolhido().expect("par");
    assert_eq!(par.relay, Some(TipoDeRelay::SuaCloudflare));
    assert_eq!(par.endereco, nat.fora());
    assert_eq!(
        enlace.relay_do_caminho(),
        Some(OrigemDoRelay::SuaCloudflare)
    );
    assert_eq!(
        enlace.relay_no_caminho(),
        Some(RelayNoCaminho::SuaCloudflare),
        "a tela diz «pelo seu relay»"
    );
    let usos = enlace.uso_dos_relays();
    assert_eq!(usos.len(), 1);
    assert_eq!(usos[0].origem(), &OrigemDoRelay::SuaCloudflare);
    assert!(usos[0].bytes_enviados() > 0 && usos[0].bytes_recebidos() > 0);
    assert!(turn.contas.repassados.load(Ordering::Relaxed) > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ligacao_que_abre_direto_nao_pede_relay_nem_aloca() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, impressao, hellos) = anfitriao_que_conta_os_hellos().await;
    let (bilhete, _) = ponto_que_repassa_ao_anfitriao(host.clone(), None, host.local_addr());
    let mut destino = destino_na_chave(host.local_addr(), "chave-direta", Some(&impressao));
    destino.o_pino_prova_o_servidor = false;
    let (fonte, pedidos) = fonte_que_conta(vec![turn.relay(OrigemDoRelay::SuaCloudflare)]);

    let enlace = entrar(destino, bilhete, fonte)
        .await
        .expect("o direto não entrou");

    assert_eq!(hellos.load(Ordering::SeqCst), 1);
    assert_eq!(pedidos.load(Ordering::SeqCst), 0, "ninguém pediu relay");
    assert_eq!(turn.contas.allocates.load(Ordering::Relaxed), 0);
    assert!(enlace.uso_dos_relays().is_empty());
    assert_eq!(enlace.par_escolhido().expect("par").relay, None);
    assert_eq!(enlace.relay_do_caminho(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn sem_relay_agora_e_o_nat_que_nao_abriu_de_antes() {
    let (host, impressao, _) = anfitriao_que_conta_os_hellos().await;
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let (bilhete, _) = ponto_que_repassa_ao_anfitriao(host.clone(), Some(nat.clone()), nat.fora());
    let ponto: SocketAddr = bilhete.ponto.parse().expect("ponto");
    let _sem_ipv6 = crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto, Vec::new());
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        "chave-sem-relay",
        Some(&impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    // A fonte não tem relay agora (sem configuração, ou no teto).
    let (fonte, pedidos) = fonte_que_conta(Vec::new());

    let resultado = entrar(destino, bilhete, fonte).await;

    assert_eq!(resultado.err(), Some(ConnectError::NatNaoAbriu));
    assert_eq!(pedidos.load(Ordering::SeqCst), 1);
}
