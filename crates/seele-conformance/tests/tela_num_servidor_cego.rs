//! **A tela num servidor cego, pela mídia RTP** (ADR 0067 e ADR 0076), de
//! ponta a ponta: duas `seele_ffi::Connection` de verdade contra um
//! `seeled --cego` local, como no servidor da frota.
//!
//! Quem compartilha empurra quadros com forma de H.264 pela porta da tela de
//! fora (a mesma bomba e o mesmo escoadouro da captura do sistema); quem está
//! na sala tem de recebê-los. A mesma cena num servidor comum é o controle.
//!
//! Nenhuma suíte cobria a tela num servidor cego: `servidor_cego.rs` cobre o
//! texto e o anexo, `sinal_num_servidor_cego.rs` a voz, e as provas da tela
//! (`camera.rs`, `tela_*.rs`) rodam em servidor comum.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seele_ffi::{ConnectConfig, Connection, ConnectionError, Event, EventListener, LimitesDeTela};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const PRAZO: Duration = Duration::from_secs(20);
const DONO: u8 = 1;
const MEMBRO: u8 = 2;

fn impressao(semente: u8) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

async fn servidor(casa: &Path, cego: bool) -> (SocketAddr, Arc<Daemon>) {
    sem_degrau_4();
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(casa.join("seele.db")),
        proprietario: Some(impressao(DONO)),
        cego,
        caminho_bps: Some(50_000_000),
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("subir"));
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    (endereco, daemon)
}

/// O que a janela de uma pessoa recebe da tela.
#[derive(Default)]
struct Olhos {
    eventos: Mutex<Vec<Event>>,
}

impl EventListener for Olhos {
    fn on_event(&self, event: Event) {
        if matches!(
            event,
            Event::ScreenOpened { .. }
                | Event::ScreenFrame { .. }
                | Event::CameraKeyFrameRequested { .. }
        ) {
            self.eventos.lock().unwrap().push(event);
        }
    }
}

impl Olhos {
    fn aberta(&self) -> Option<u32> {
        self.eventos
            .lock()
            .unwrap()
            .iter()
            .find_map(|evento| match evento {
                Event::ScreenOpened { screen, .. } => Some(*screen),
                _ => None,
            })
    }

    fn quadros(&self, tela: u32) -> usize {
        self.eventos
            .lock()
            .unwrap()
            .iter()
            .filter(|evento| matches!(evento, Event::ScreenFrame { screen, .. } if *screen == tela))
            .count()
    }

    fn pedidos_de_chave(&self) -> usize {
        self.eventos
            .lock()
            .unwrap()
            .iter()
            .filter(|evento| matches!(evento, Event::CameraKeyFrameRequested { .. }))
            .count()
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

async fn sentar(conexao: &Arc<Connection>) {
    let sala = conexao.snapshot().voice_rooms[0].id;
    conexao.enter_voice_room(sala, None).expect("sentar");
    assert!(
        ate(PRAZO, || conexao
            .snapshot()
            .voice_rooms
            .iter()
            .any(|sala| sala.occupied_by_us))
        .await,
        "a pessoa não sentou na sala"
    );
}

/// Um quadro com cara de H.264 em Annex B: SPS, PPS e fatia IDR na chave; uma
/// fatia comum fora dela.
fn quadro(chave: bool, n: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    if chave {
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0x8c, 0x8d]);
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x65]);
        bytes.extend((0..4_000_u32).map(|i| (i.wrapping_mul(31) ^ n) as u8 | 1));
    } else {
        bytes.extend_from_slice(&[0, 0, 0, 1, 0x41]);
        bytes.extend((0..600_u32).map(|i| (i.wrapping_mul(17) ^ n) as u8 | 1));
    }
    bytes
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Servidor {
    Comum,
    /// Cego, com o dono na sala: os dois têm a chave do grupo.
    CegoComChave,
    /// Cego, e o dono saiu depois de criar a chave: os dois que entram depois
    /// ficam sem ela (ninguém com a chave está conectado para entregá-la).
    CegoSemChave,
    /// O mesmo, com o delimitador (NAL 9) que a NVIDIA põe na frente de cada
    /// chave: `[9, 7, 8, 5]`, como saiu da RTX 4070 Ti. O quadro comum vai sem.
    CegoComMarcador,
    /// O mesmo, com enchimento (NAL 12) logo antes da fatia, em todo quadro.
    CegoComEnchimento,
    /// O mesmo, com o PPS a mais: repetido na chave (`[7, 8, 8, 5]`) e sozinho
    /// em todo quadro comum (`[8, 1]`).
    CegoComPpsRepetido,
}

/// A cena: um compartilha, o outro está na sala. Devolve quantos quadros
/// chegaram a quem assiste.
async fn cena(modo: Servidor) -> usize {
    let cego = modo != Servidor::Comum;
    let casa = tempfile::tempdir().unwrap();
    let (endereco, daemon) = servidor(casa.path(), cego).await;
    let (dono, olhos_do_dono) = pela_ffi(endereco, casa.path(), "dono", DONO).await;
    if cego {
        assert!(
            ate(PRAZO, || dono
                .snapshot()
                .cego
                .is_some_and(|c| c.tem_a_chave))
            .await,
            "a primeira chave do grupo não nasceu no app do dono"
        );
    }
    let (dono, olhos_do_dono) = if modo == Servidor::CegoSemChave {
        dono.disconnect();
        tokio::time::sleep(Duration::from_millis(500)).await;
        pela_ffi(endereco, casa.path(), "ana", 3).await
    } else {
        (dono, olhos_do_dono)
    };
    let (membro, olhos_do_membro) = pela_ffi(endereco, casa.path(), "membro", MEMBRO).await;
    match modo {
        Servidor::Comum => {}
        Servidor::CegoSemChave => {
            tokio::time::sleep(Duration::from_secs(2)).await;
            assert!(
                !dono.snapshot().cego.is_some_and(|c| c.tem_a_chave),
                "a cena não montou o caso: quem compartilha recebeu a chave"
            );
        }
        Servidor::CegoComChave
        | Servidor::CegoComMarcador
        | Servidor::CegoComEnchimento
        | Servidor::CegoComPpsRepetido => {
            assert!(
                ate(PRAZO, || membro
                    .snapshot()
                    .cego
                    .is_some_and(|c| c.tem_a_chave))
                .await,
                "o membro não recebeu a chave do grupo: {:?}",
                membro.snapshot().cego
            );
        }
    }
    sentar(&membro).await;
    sentar(&dono).await;

    let pedido = dono.compartilhar_tela_de_fora(
        1280,
        720,
        LimitesDeTela {
            banda_bps: Some(2_500_000),
            altura_maxima: 720,
            quadros_maximos: 30,
            prioridade: seele_core::retrato::Prioridade::Movimento,
            com_som: false,
        },
    );
    if modo == Servidor::CegoSemChave {
        // Sem a chave nada sai, e quem compartilha fica sabendo pelo nome, antes
        // do fio, como no texto. Até a 2.0.8 o pedido saía `Ok` e a cifra
        // largava todo quadro calada.
        assert_eq!(
            pedido,
            Err(ConnectionError::AindaSemAChave),
            "sem a chave do grupo, a tela começou como se fosse sair"
        );
        dono.disconnect();
        membro.disconnect();
        daemon.shutdown();
        return 0;
    }
    pedido.expect("o pedido da tela não saiu");
    assert!(
        ate(PRAZO, || olhos_do_dono.aberta().is_some()).await,
        "o fluxo da tela não abriu do lado de quem compartilha"
    );
    let tela = olhos_do_dono.aberta().unwrap();

    // Um codificador de mentira a 15 quadros por segundo: chave no começo, a
    // cada segundo e a cada pedido, como o de verdade.
    let comeco = Instant::now();
    let mut n = 0_u32;
    let mut pedidos_vistos = 0;
    while comeco.elapsed() < Duration::from_secs(8) && olhos_do_membro.quadros(tela) < 30 {
        let pedidos = olhos_do_dono.pedidos_de_chave();
        let chave = n.is_multiple_of(15) || pedidos > pedidos_vistos;
        pedidos_vistos = pedidos;
        let mut bytes = quadro(chave, n);
        if modo == Servidor::CegoComMarcador && chave {
            bytes.splice(..0, [0, 0, 0, 1, 9, 0x10]);
        }
        let antes_da_fatia: &[u8] = match modo {
            Servidor::CegoComEnchimento => &[0, 0, 0, 1, 12, 0xff, 0xff, 0x80],
            Servidor::CegoComPpsRepetido => &[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80],
            _ => &[],
        };
        // A fatia da chave vem depois do SPS (10 bytes) e do PPS (8).
        let fatia = if chave { 18 } else { 0 };
        bytes.splice(fatia..fatia, antes_da_fatia.iter().copied());
        let _ = dono.quadro_da_camera(chave, bytes);
        n += 1;
        tokio::time::sleep(Duration::from_millis(66)).await;
    }
    let chegaram = olhos_do_membro.quadros(tela);
    println!("servidor {modo:?}: {n} quadros empurrados, {chegaram} chegaram");

    let _ = dono.parar_de_compartilhar();
    dono.disconnect();
    membro.disconnect();
    daemon.shutdown();
    if matches!(
        modo,
        Servidor::CegoComMarcador | Servidor::CegoComEnchimento | Servidor::CegoComPpsRepetido
    ) {
        let eventos = olhos_do_membro.eventos.lock().unwrap();
        for chave in [true, false] {
            assert!(
                eventos.iter().any(|evento| matches!(
                    evento,
                    Event::ScreenFrame { screen, key, .. } if *screen == tela && *key == chave
                )),
                "{modo:?}: nenhum quadro com chave={chave} abriu em quem assiste"
            );
        }
    }
    chegaram
}

/// **O controle**: num servidor comum, a tela chega a quem está na sala.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_comum_a_tela_chega_a_quem_esta_na_sala() {
    let _vaga = vaga::minha();
    let chegaram = cena(Servidor::Comum).await;
    assert!(chegaram > 0, "num servidor comum nenhum quadro chegou");
}

/// **Sem a chave do grupo, a tela é recusada antes de sair**, pelo mesmo nome
/// do texto que não sai.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_sem_a_chave_a_tela_e_recusada_pelo_nome() {
    let _vaga = vaga::minha();
    let _ = cena(Servidor::CegoSemChave).await;
}

/// **O caso da frota**: num servidor cego, a tela tem de chegar do mesmo
/// jeito, cifrada (ADR 0076).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_a_tela_chega_a_quem_esta_na_sala() {
    let _vaga = vaga::minha();
    let chegaram = cena(Servidor::CegoComChave).await;
    assert!(
        chegaram > 0,
        "num servidor cego nenhum quadro da tela chegou a quem está na sala"
    );
}

/// **A tela preta da NVIDIA** (21/12/2026): a RTX 4070 Ti põe um delimitador na
/// frente de toda chave, e o empacotador do RTP o joga fora. A cifra tinha
/// conferido o quadro com ele, quem assiste conferia sem, e nenhuma chave
/// abria: os quadros comuns chegavam, e a imagem nunca armava.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_a_chave_com_o_delimitador_da_nvidia_abre() {
    let _vaga = vaga::minha();
    let _ = cena(Servidor::CegoComMarcador).await;
}

/// O enchimento tem o mesmo destino no RTP. Antes da fatia, ele recusava todo
/// quadro que o levasse.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_o_quadro_com_enchimento_antes_da_fatia_abre() {
    let _vaga = vaga::minha();
    let _ = cena(Servidor::CegoComEnchimento).await;
}

/// O RTP só leva o PPS junto do SPS, e um de cada. Repetido na chave, ele
/// fechava a chave; sozinho nos quadros comuns, a chave abria e a imagem ficava
/// parada.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_o_pps_repetido_nao_fecha_a_tela() {
    let _vaga = vaga::minha();
    let _ = cena(Servidor::CegoComPpsRepetido).await;
}
