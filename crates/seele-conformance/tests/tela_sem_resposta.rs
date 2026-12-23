//! **O pedido de tela que o servidor não responde** (campo, 22/12/2026: num
//! servidor da frota, seis pedidos de compartilhar, e nem uma frase para quem
//! apertou, nem uma linha no `seele.log`).
//!
//! Num `seeled` de antes da 2.0.7, só a conexão mais nova de uma conta abre a
//! tela: a mesma conta entrou por outro lugar, saiu três segundos depois, e o
//! pedido da primeira passou a ser ignorado, calado, para sempre. O servidor de
//! hoje corrige isso, e ainda ignora calado a conexão que não é a da chamada;
//! é por aí que a cena daqui o faz calar.
//!
//! O que se cobra é do aplicativo, contra qualquer servidor: quem apertou lê o
//! que houve em poucos segundos, a voz continua, e apertar de novo funciona.
//!
//! # Contra o servidor antigo de verdade
//!
//! `SEELE_SEELED_ANTIGO=<caminho do seeled>` com
//! `cargo test -p seele-conformance --test tela_sem_resposta -- --ignored --nocapture`
//! sobe aquele binário, cego como na frota, e faz a cena do campo inteira.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seele_ffi::types::{NoticeReason, ScreenKind};
use seele_ffi::{ConnectConfig, Connection, Event, EventListener, LimitesDeTela};
use seele_proto::ids::{SessionId, VoiceRoomId};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const PRAZO: Duration = Duration::from_secs(20);
/// Em quanto tempo quem apertou tem de saber que nada saiu.
const DITO_ATE: Duration = Duration::from_secs(8);
const DONO: u8 = 1;
const AMIGO: u8 = 2;

fn impressao(semente: u8) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

/// O que a janela de uma pessoa ouve sobre a tela.
#[derive(Default)]
struct Olhos(Mutex<Vec<(Instant, Event)>>);

impl EventListener for Olhos {
    fn on_event(&self, event: Event) {
        if matches!(
            event,
            Event::ScreenOpened { .. }
                | Event::ScreenFrame { .. }
                | Event::ScreenShareFell { .. }
                | Event::NoticeRaised { .. }
        ) {
            self.0.lock().unwrap().push((Instant::now(), event));
        }
    }
}

impl Olhos {
    fn conta(&self, desde: Instant, que: impl Fn(&Event) -> bool) -> usize {
        let eventos = self.0.lock().unwrap();
        eventos
            .iter()
            .filter(|(quando, evento)| *quando >= desde && que(evento))
            .count()
    }

    /// O motivo e a hora da primeira queda dita desde `desde`.
    fn queda(&self, desde: Instant) -> Option<(Duration, &'static str, ScreenKind)> {
        self.0.lock().unwrap().iter().find_map(|(quando, evento)| {
            let Event::ScreenShareFell { source, reason, .. } = evento else {
                return None;
            };
            (*quando >= desde).then(|| (quando.duration_since(desde), *reason, *source))
        })
    }

    fn abriu(&self, desde: Instant) -> bool {
        self.conta(desde, |evento| matches!(evento, Event::ScreenOpened { .. })) > 0
    }
}

struct Pessoa {
    conexao: Arc<Connection>,
    olhos: Arc<Olhos>,
}

async fn entrar(servidor: &str, casa: &Path, nome: &str, semente: u8) -> Pessoa {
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
    let (conexao, _) = tokio::task::spawn_blocking(move || Connection::connect(config))
        .await
        .expect("a thread que conecta caiu")
        .unwrap_or_else(|falha| panic!("{nome} não entrou: {falha:?}"));
    let olhos = Arc::new(Olhos::default());
    conexao.subscribe(Arc::clone(&olhos) as Arc<dyn EventListener>);
    Pessoa { conexao, olhos }
}

async fn ate(prazo: Duration, mut pronto: impl FnMut() -> bool) -> bool {
    let comeco = Instant::now();
    while comeco.elapsed() < prazo {
        if pronto() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    pronto()
}

impl Pessoa {
    fn na_sala(&self) -> bool {
        self.conexao
            .snapshot()
            .voice_rooms
            .iter()
            .any(|sala| sala.occupied_by_us)
    }

    async fn sentar(&self) {
        let sala = self
            .conexao
            .snapshot()
            .voice_rooms
            .first()
            .expect("o servidor tem uma sala")
            .id;
        self.conexao.enter_voice_room(sala, None).expect("sentar");
        assert!(ate(PRAZO, || self.na_sala()).await, "não sentou na sala");
    }

    async fn com_a_chave(&self) {
        assert!(
            ate(PRAZO, || self
                .conexao
                .snapshot()
                .cego
                .is_some_and(|cego| cego.tem_a_chave))
            .await,
            "a chave do grupo não chegou"
        );
    }

    /// Aperta COMPARTILHAR, e devolve a hora.
    fn compartilhar(&self) -> Instant {
        let quando = Instant::now();
        self.conexao
            .compartilhar_tela_de_fora(
                1280,
                720,
                LimitesDeTela {
                    banda_bps: Some(2_500_000),
                    altura_maxima: 720,
                    quadros_maximos: 30,
                    prioridade: seele_core::retrato::Prioridade::Movimento,
                    com_som: false,
                },
            )
            .expect("o pedido não saiu");
        quando
    }

    /// O que quem apertou soube, e em quanto tempo.
    async fn desfecho(&self, desde: Instant) -> String {
        ate(DITO_ATE, || {
            self.olhos.abriu(desde) || self.olhos.queda(desde).is_some()
        })
        .await;
        match (self.olhos.abriu(desde), self.olhos.queda(desde)) {
            (true, _) => "a tela começou".to_owned(),
            (_, Some((quando, motivo, _))) => {
                format!("dito em {:.1} s: {motivo}", quando.as_secs_f32())
            }
            _ => format!("NADA em {} s", DITO_ATE.as_secs()),
        }
    }
}

async fn subir_o_servidor() -> Arc<Daemon> {
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            modo_local: true,
            database: Location::Memory,
            caminho_bps: Some(50_000_000),
            ..ServerConfig::default()
        })
        .await
        .expect("subir"),
    );
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    daemon
}

/// **A recusa por permissão é a resposta, e a única.** Quem apertou não lê, cinco
/// segundos depois, que o servidor não respondeu; e o pedido recusado não fica
/// guardado: a tela que a mesma conta abre por outro aparelho não põe a captura
/// deste no ar.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_pedido_recusado_por_permissao_acaba_na_recusa() {
    let _vaga = vaga::minha();
    let casa = tempfile::tempdir().unwrap();
    let endereco = subir_o_servidor().await.local_addr().unwrap().to_string();
    // Fora de uma sala, o servidor recusa o pedido como falta de permissão.
    let pc = entrar(&endereco, casa.path(), "ana", DONO).await;
    let apertou = pc.compartilhar();
    let recusado = |evento: &Event| matches!(evento, Event::NoticeRaised { notice } if notice.reason == NoticeReason::PermissionDenied);
    assert!(
        ate(PRAZO, || pc.olhos.conta(apertou, recusado) == 1).await,
        "o servidor não recusou o pedido de fora da sala"
    );
    pc.sentar().await;

    let celular = entrar(&endereco, casa.path(), "ana-no-celular", DONO).await;
    celular.sentar().await;
    let nele = celular.compartilhar();
    assert_eq!(celular.desfecho(nele).await, "a tela começou");
    // Até o prazo de antes ter vencido com folga.
    tokio::time::sleep(Duration::from_secs(7).saturating_sub(apertou.elapsed())).await;
    assert!(
        !pc.olhos.abriu(apertou),
        "a tela do celular pôs no ar a captura que o servidor tinha recusado ao computador"
    );
    assert!(
        pc.olhos.queda(apertou).is_none(),
        "depois da recusa, quem apertou leu {:?}",
        pc.olhos.queda(apertou)
    );
}

/// **Quem aperta sabe, e a voz continua.** O servidor ignora calado o pedido;
/// quando ele volta a responder, apertar de novo põe a tela no ar.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_pedido_de_tela_sem_resposta_e_dito_a_quem_apertou() {
    let _vaga = vaga::minha();
    let casa = tempfile::tempdir().unwrap();
    let daemon = subir_o_servidor().await;
    let endereco = daemon.local_addr().unwrap().to_string();
    let ana = entrar(&endereco, casa.path(), "ana", DONO).await;
    ana.sentar().await;

    // A chamada passa a ser «de outra conexão» da mesma conta: o servidor
    // ignora o pedido desta, sem responder.
    let em_outra = |sessao: Option<SessionId>| {
        let daemon = Arc::clone(&daemon);
        async move {
            let mut ocupacao = daemon.server().occupancy.lock().await;
            let (sala, mut quem): (VoiceRoomId, _) = ocupacao
                .everywhere()
                .into_iter()
                .next()
                .expect("a Ana está sentada");
            let antes = quem.sessao;
            quem.sessao = sessao.unwrap_or(SessionId(u64::MAX));
            ocupacao.seat(sala, quem);
            antes
        }
    };
    let dela = em_outra(None).await;

    let apertou = ana.compartilhar();
    let dito = ate(DITO_ATE, || ana.olhos.queda(apertou).is_some()).await;
    assert!(
        dito,
        "o servidor não respondeu ao pedido de tela, e em {DITO_ATE:?} ninguém disse nada a quem \
         apertou"
    );
    let (_, motivo, fonte) = ana.olhos.queda(apertou).unwrap();
    assert_eq!((motivo, fonte), ("SemResposta", ScreenKind::Monitor));
    assert!(ana.na_sala(), "o aviso tirou a pessoa da sala");
    assert!(
        ana.conexao.snapshot().minha_transmissao.is_none(),
        "o retrato diz que há uma transmissão que não existe"
    );

    // O servidor volta a responder: o mesmo aperto funciona, sem reentrar.
    let _ = em_outra(Some(dela)).await;
    let de_novo = ana.compartilhar();
    assert!(
        ate(PRAZO, || ana.olhos.abriu(de_novo)).await,
        "depois do aviso, apertar de novo não pôs a tela no ar"
    );
    // E um pedido respondido não vira aviso depois.
    tokio::time::sleep(DITO_ATE).await;
    assert_eq!(
        ana.olhos.queda(de_novo),
        None,
        "a tela no ar foi dita como sem resposta"
    );

    let _ = ana.conexao.parar_de_compartilhar();
    ana.conexao.disconnect();
    daemon.shutdown();
}

/// Um quadro com cara de H.264, como o de `tela_num_servidor_cego.rs`.
fn quadro(chave: bool, n: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    if chave {
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0x8c, 0x8d]);
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x65]);
        bytes.extend((0..4_000_u32).map(|i| (i.wrapping_mul(31) ^ n).to_le_bytes()[0] | 1));
    } else {
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x41]);
        bytes.extend((0..600_u32).map(|i| (i.wrapping_mul(17) ^ n).to_le_bytes()[0] | 1));
    }
    bytes
}

/// O `seeled` de fora, cego como na frota, só nesta máquina.
struct Antigo(std::process::Child);

impl Drop for Antigo {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// **A cena do campo, contra o `seeled` da frota.** Não roda na suíte: pede o
/// binário antigo (ver o topo do arquivo). Imprime o que cada passo deu.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "pede SEELE_SEELED_ANTIGO"]
async fn bancada_do_seeled_antigo() {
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
            .args(["--cego", "--proprietario", &impressao(DONO), &endereco])
            .env("SEELE_DB", casa.path().join("seele.db"))
            .stdout(registro.try_clone().unwrap())
            .stderr(registro)
            .spawn()
            .expect("subir o seeled antigo"),
    );
    tokio::time::sleep(Duration::from_secs(2)).await;

    let pc = entrar(&endereco, casa.path(), "pc", DONO).await;
    pc.com_a_chave().await;
    pc.sentar().await;
    let quando = pc.compartilhar();
    println!("PASSO 1, uma conexão só: {}", pc.desfecho(quando).await);
    let _ = pc.conexao.parar_de_compartilhar();
    tokio::time::sleep(Duration::from_secs(1)).await;

    let outra = entrar(&endereco, casa.path(), "outra", DONO).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    outra.conexao.disconnect();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let quando = pc.compartilhar();
    let depois_da_outra = pc.desfecho(quando).await;
    println!("PASSO 2, a mesma conta entrou e saiu por outro lugar: {depois_da_outra}");
    println!("         ainda na sala: {}", pc.na_sala());

    // O amigo compartilha, com o PC nesse estado: a imagem dele chega?
    let amigo = entrar(&endereco, casa.path(), "amigo", AMIGO).await;
    amigo.com_a_chave().await;
    amigo.sentar().await;
    let quando = amigo.compartilhar();
    println!(
        "PASSO 3, o amigo compartilha: {}",
        amigo.desfecho(quando).await
    );
    for n in 0..90_u32 {
        let _ = amigo
            .conexao
            .quadro_da_camera(n.is_multiple_of(15), quadro(n.is_multiple_of(15), n));
        tokio::time::sleep(Duration::from_millis(66)).await;
    }
    let chegaram = pc
        .olhos
        .conta(quando, |evento| matches!(evento, Event::ScreenFrame { .. }));
    println!("         quadros do amigo que o PC abriu: {chegaram} de 90");
    let _ = amigo.conexao.parar_de_compartilhar();

    pc.conexao.disconnect();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let pc = entrar(&endereco, casa.path(), "pc", DONO).await;
    pc.com_a_chave().await;
    pc.sentar().await;
    let quando = pc.compartilhar();
    let de_volta = pc.desfecho(quando).await;
    println!("PASSO 4, saiu e entrou de novo: {de_volta}");
    pc.conexao.disconnect();
    amigo.conexao.disconnect();

    assert!(depois_da_outra.contains("SemResposta"), "{depois_da_outra}");
    assert_eq!(de_volta, "a tela começou");
}
