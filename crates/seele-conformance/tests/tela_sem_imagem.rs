//! **Quem espera uma imagem que não aparece lê o motivo** (campo, 22/12/2026,
//! num servidor cego da frota: o palco dizia «a imagem ainda não chegou», para
//! sempre, e o `seele.log` não tinha uma linha sobre isso).
//!
//! Quem assiste é o aplicativo, pela FFI, num `seeled` de verdade. Quem
//! compartilha é um par cru, que escreve no fluxo da tela o que o teste mandar:
//! nada, ou quadros que ninguém cifrou, que é o que uma versão antiga parece a
//! quem confere a cifra.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use ed25519_dalek::SigningKey;
use seele_ffi::{ConnectConfig, Connection, Event, EventListener};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::screen::{ScreenCodec, ScreenHeader, ScreenSource, SCREEN_HEADER_LEN};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};

mod par_cru;
mod vaga;

const PRAZO: Duration = Duration::from_secs(20);
/// O motivo tem de estar dito quando a casca escreve a frase, aos cinco segundos.
const DITO_ATE: Duration = Duration::from_secs(5);
const DONO: u8 = 1;
const MEMBRO: u8 = 2;
const CRU: u8 = 3;

#[derive(Default)]
struct Olhos(Mutex<Vec<(Instant, Event)>>);

impl EventListener for Olhos {
    fn on_event(&self, event: Event) {
        if matches!(
            event,
            Event::ScreenOpened { .. }
                | Event::ScreenFrame { .. }
                | Event::ScreenWithoutPicture { .. }
        ) {
            self.0.lock().unwrap().push((Instant::now(), event));
        }
    }
}

impl Olhos {
    fn quando(&self, que: impl Fn(&Event) -> bool) -> Option<Instant> {
        let eventos = self.0.lock().unwrap();
        eventos
            .iter()
            .find(|(_, evento)| que(evento))
            .map(|(quando, _)| *quando)
    }

    fn abriu(&self) -> Option<Instant> {
        self.quando(|evento| matches!(evento, Event::ScreenOpened { .. }))
    }

    fn quadros(&self) -> usize {
        let eventos = self.0.lock().unwrap();
        eventos
            .iter()
            .filter(|(_, evento)| matches!(evento, Event::ScreenFrame { .. }))
            .count()
    }

    fn motivos(&self) -> Vec<&'static str> {
        let eventos = self.0.lock().unwrap();
        eventos
            .iter()
            .filter_map(|(_, evento)| match evento {
                Event::ScreenWithoutPicture { reason, .. } => Some(*reason),
                _ => None,
            })
            .collect()
    }
}

async fn pela_ffi(
    endereco: SocketAddr,
    casa: &Path,
    nome: &str,
    semente: u8,
) -> (Arc<Connection>, Arc<Olhos>) {
    let pasta = casa.join(nome);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("identity.key"), [semente; 32]).unwrap();
    let config = ConnectConfig {
        server: endereco.to_string(),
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
    (conexao, olhos)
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

fn com_a_chave(conexao: &Arc<Connection>) -> bool {
    conexao.snapshot().cego.is_some_and(|cego| cego.tem_a_chave)
}

/// O par cru entra na sala, abre a tela e, com `quadros`, manda 15 por segundo
/// sem cifra nenhuma. Devolvido para a conexão durar a cena.
async fn compartilhar_cru(endereco: SocketAddr, quadros: bool) -> Result<par_cru::Par> {
    let mut par = par_cru::ate_a_prova(endereco, &SigningKey::from_bytes(&[CRU; 32]), "cru").await;
    let ServerMessage::Session { voice_rooms, .. } = par.proximo().await? else {
        anyhow::bail!("o servidor não mandou Session");
    };
    let sala = voice_rooms.first().expect("uma sala").id;
    for pedido in [
        ClientMessage::EnterVoiceRoom {
            voice_room: sala,
            password: None,
        },
        ClientMessage::StartScreenShare,
    ] {
        frame::write(&mut par.envio, &pedido).await?;
    }
    let screen = loop {
        if let ServerMessage::ScreenShareStarted { screen, .. } = par.proximo().await? {
            break screen;
        }
    };
    let mut fluxo = par.conexao.open_uni().await?;
    fluxo
        .write_all(&[seele_proto::stream::StreamType::Screen.byte()])
        .await?;
    let mut abertura = [0_u8; SCREEN_HEADER_LEN];
    ScreenHeader {
        version: seele_proto::PROTOCOL_VERSION,
        screen,
        source: ScreenSource::Monitor,
        codec: ScreenCodec::H264Baseline,
        width: 640,
        height: 360,
    }
    .encode(&mut abertura)?;
    fluxo.write_all(&abertura).await?;
    tokio::spawn(async move {
        for n in 0_u32.. {
            let chave = n.is_multiple_of(5);
            let tipo = if chave {
                seele_core::tela::TipoDeQuadro::Chave
            } else {
                seele_core::tela::TipoDeQuadro::Comum
            };
            let mut corpo = vec![0, 0, 0, 1, if chave { 0x65 } else { 0x41 }];
            corpo.extend_from_slice(format!("{n:064}").as_bytes());
            let mut quadro = vec![tipo.byte()];
            quadro.extend_from_slice(&u32::try_from(corpo.len()).unwrap().to_be_bytes());
            quadro.extend_from_slice(&corpo);
            if quadros && fluxo.write_all(&quadro).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(66)).await;
        }
    });
    Ok(par)
}

/// A cena: quem assiste está na sala quando o par cru compartilha. Devolve o
/// motivo dito, se algum.
async fn cena(cego: bool, com_chave: bool, quadros: bool) -> Option<&'static str> {
    let casa = tempfile::tempdir().unwrap();
    static SEM_DEGRAU_4: std::sync::Once = std::sync::Once::new();
    SEM_DEGRAU_4.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
    let dono = SigningKey::from_bytes(&[DONO; 32]).verifying_key();
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            modo_local: true,
            database: Location::File(casa.path().join("seele.db")),
            proprietario: Some(seele_proto::transport::key_fingerprint(&dono.to_bytes())),
            cego,
            caminho_bps: Some(50_000_000),
            ..ServerConfig::default()
        })
        .await
        .expect("subir"),
    );
    let endereco = daemon.local_addr().unwrap();
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });

    let (mut assiste, mut olhos) = pela_ffi(endereco, casa.path(), "dono", DONO).await;
    if cego {
        assert!(
            ate(PRAZO, || com_a_chave(&assiste)).await,
            "a chave do grupo não nasceu"
        );
    }
    if !com_chave {
        // O dono sai, e quem entra depois não tem de quem receber a chave.
        assiste.disconnect();
        tokio::time::sleep(Duration::from_millis(500)).await;
        (assiste, olhos) = pela_ffi(endereco, casa.path(), "membro", MEMBRO).await;
    }
    let sala = assiste.snapshot().voice_rooms.first().unwrap().id;
    assiste.enter_voice_room(sala, None).expect("sentar");
    let sentada = || {
        let foto = assiste.snapshot();
        foto.voice_rooms.iter().any(|sala| sala.occupied_by_us)
    };
    assert!(ate(PRAZO, sentada).await, "não sentou na sala");

    let par = compartilhar_cru(endereco, quadros)
        .await
        .expect("compartilhar");
    assert!(
        ate(PRAZO, || olhos.abriu().is_some()).await,
        "a tela não abriu em quem assiste"
    );
    // Mais que o prazo, para um segundo aviso aparecer se houver.
    tokio::time::sleep(DITO_ATE + Duration::from_secs(5)).await;
    assert_eq!(
        com_a_chave(&assiste),
        cego && com_chave,
        "a cena não montou o caso"
    );
    let motivos = olhos.motivos();
    assert!(
        motivos.len() <= 1,
        "o mesmo motivo foi dito mais de uma vez: {motivos:?}"
    );
    if let Some(dito) = olhos.quando(|evento| matches!(evento, Event::ScreenWithoutPicture { .. }))
    {
        let levou = dito.duration_since(olhos.abriu().unwrap());
        assert!(levou < DITO_ATE, "o motivo só veio em {levou:?}");
        assert_eq!(olhos.quadros(), 0, "havia imagem, e o motivo foi dito");
    }
    assiste.disconnect();
    drop(par);
    daemon.shutdown();
    motivos.first().copied()
}

/// **Cada tela sem imagem diz por quê**, uma vez e antes de a frase aparecer; e
/// a que tem imagem não diz nada.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_espera_a_imagem_le_o_motivo() {
    let _vaga = vaga::minha();
    assert_eq!(cena(true, true, true).await, Some("NaoAbre"));
    assert_eq!(cena(true, false, true).await, Some("SemChave"));
    assert_eq!(cena(true, true, false).await, Some("NadaChegou"));
    assert_eq!(
        cena(false, true, true).await,
        None,
        "o controle, num servidor comum"
    );
}
