//! **A moderação troca de sala quem já está numa, e não põe numa sala quem está
//! fora de todas** (22/12/2026): entrar abre o microfone, e isso é escolha da
//! pessoa.
//!
//! O servidor de hoje recusa o pedido. Um de antes da 2.0.9, ou um malicioso,
//! senta a pessoa mesmo assim; o aplicativo sai da sala e pergunta. A segunda
//! metade é contra um `seeled` antigo de verdade:
//! `SEELE_SEELED_ANTIGO=<caminho>` com
//! `cargo test -p seele-conformance --test ninguem_e_posto_numa_sala -- --ignored --nocapture`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use seele_ffi::{ConnectConfig, Connection, NoticeReason};
use seele_server::permissions::{Permissions, COMMANDER_ROLE};
use seele_server::persistence::{Location, Persistence};
use seele_server::{Daemon, ServerConfig};

mod vaga;

const PRAZO: Duration = Duration::from_secs(15);
const MODERADORA: u8 = 1;
const VISITA: u8 = 2;

fn impressao(semente: u8) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

async fn entrar(servidor: &str, casa: &Path, nome: &str, semente: u8) -> Arc<Connection> {
    let pasta = casa.join(nome);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("identity.key"), [semente; 32]).unwrap();
    let config = ConnectConfig {
        server: servidor.to_owned(),
        alternate_servers: Vec::new(),
        nickname: nome.into(),
        home: pasta.to_string_lossy().into_owned(),
        join_secret: None,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    };
    tokio::task::spawn_blocking(move || Connection::connect(config))
        .await
        .expect("a thread que conecta caiu")
        .unwrap_or_else(|falha| panic!("{nome} não entrou: {falha:?}"))
        .0
}

async fn ate(mut pronto: impl FnMut() -> bool) -> bool {
    let fim = Instant::now() + PRAZO;
    while Instant::now() < fim {
        if pronto() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    pronto()
}

fn primeira_sala(quem: &Connection) -> u32 {
    let salas = quem.snapshot().voice_rooms;
    salas.first().expect("o servidor não tem sala").id
}

/// A sala em que a própria tela põe esta pessoa.
fn onde_esta(quem: &Connection) -> Option<u32> {
    let salas = quem.snapshot().voice_rooms;
    salas
        .iter()
        .find(|sala| sala.occupied_by_us)
        .map(|sala| sala.id)
}

/// Quantas pessoas `quem` vê na sala.
fn sentados(quem: &Connection, sala: u32) -> usize {
    let salas = quem.snapshot().voice_rooms;
    salas
        .iter()
        .find(|uma| uma.id == sala)
        .map_or(0, |uma| uma.people.len())
}

fn aviso(quem: &Connection) -> Option<NoticeReason> {
    quem.snapshot().notice.map(|aviso| aviso.reason)
}

/// O servidor de hoje: quem pediu lê que a pessoa não está em sala nenhuma, e
/// a pessoa não fica sabendo de nada, porque nada houve com ela.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_servidor_nao_poe_numa_sala_quem_esta_fora() {
    let _vaga = vaga::minha();
    let casa = tempfile::tempdir().unwrap();
    let banco = casa.path().join("seele.db");
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::File(banco.clone()),
            ..ServerConfig::default()
        })
        .await
        .expect("subir"),
    );
    let endereco = daemon.local_addr().unwrap().to_string();
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });

    // O papel entra pelo banco e vale na conexão seguinte.
    let primeira = entrar(&endereco, casa.path(), "moderadora", MODERADORA).await;
    let ela = seele_proto::ids::PersonId(primeira.snapshot().me.expect("identidade"));
    let guardado = Persistence::open(&Location::File(banco)).unwrap();
    Permissions::new(&guardado)
        .grant_role(ela, COMMANDER_ROLE)
        .unwrap();
    drop(guardado);
    drop(primeira);
    let moderadora = entrar(&endereco, casa.path(), "moderadora", MODERADORA).await;
    let visita = entrar(&endereco, casa.path(), "visita", VISITA).await;
    let quem = visita.snapshot().me.expect("identidade");
    let sala = primeira_sala(&visita);

    moderadora.move_person(quem, sala).unwrap();
    assert!(
        ate(|| aviso(&moderadora).is_some()).await,
        "quem tentou mover não soube que não deu"
    );
    let recusa = aviso(&moderadora);
    assert!(
        matches!(&recusa, Some(NoticeReason::PedidoRecusado { pedido, .. }) if pedido.contains("MovePerson")),
        "{recusa:?}"
    );
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(onde_esta(&visita), None, "o microfone da visita abriria");
    assert_eq!(sentados(&moderadora, sala), 0);
    assert_eq!(aviso(&visita), None);
    assert!(visita.snapshot().fora_da_chamada.is_none());
    daemon.shutdown();
}

/// O `seeled` de fora, só nesta máquina.
struct Antigo(std::process::Child);

impl Drop for Antigo {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// **Contra o `seeled` da frota**, que senta quem está fora: o aplicativo sai da
/// sala, pergunta uma vez, e só entra quando a pessoa entra.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "pede SEELE_SEELED_ANTIGO"]
async fn com_um_servidor_antigo_o_aplicativo_sai_da_sala_e_pergunta() {
    let _vaga = vaga::minha();
    let binario = std::env::var("SEELE_SEELED_ANTIGO").expect("SEELE_SEELED_ANTIGO");
    let casa = tempfile::tempdir().unwrap();
    let porta = std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let endereco = format!("127.0.0.1:{porta}");
    let registro = std::fs::File::create(casa.path().join("seeled.log")).unwrap();
    let _servidor = Antigo(
        std::process::Command::new(binario)
            .args(["--proprietario", &impressao(MODERADORA), &endereco])
            .env("SEELE_DB", casa.path().join("seele.db"))
            .stdout(registro.try_clone().unwrap())
            .stderr(registro)
            .spawn()
            .expect("subir o seeled antigo"),
    );
    tokio::time::sleep(Duration::from_secs(2)).await;

    let moderadora = entrar(&endereco, casa.path(), "moderadora", MODERADORA).await;
    let visita = entrar(&endereco, casa.path(), "visita", VISITA).await;
    let quem = visita.snapshot().me.expect("identidade");
    let sala = primeira_sala(&visita);
    for vez in 1..=3 {
        moderadora.move_person(quem, sala).unwrap();
        assert!(
            ate(|| visita.snapshot().fora_da_chamada.is_some()).await,
            "a visita não soube que a moderação a quer na sala"
        );
        assert_eq!(onde_esta(&visita), None, "o microfone abriria, vez {vez}");
        assert!(
            ate(|| sentados(&moderadora, sala) == 0).await,
            "a visita continua na sala para os outros, vez {vez}"
        );
        assert_eq!(
            aviso(&visita),
            None,
            "a visita leu que foi movida, e não foi"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    visita.enter_voice_room(sala, None).unwrap();
    assert!(ate(|| sentados(&moderadora, sala) == 1).await);
    assert_eq!(onde_esta(&visita), Some(sala));
    assert!(visita.snapshot().fora_da_chamada.is_none());
}
