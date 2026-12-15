//! **A sonda da prova do casco do celular** (`apps/seele-app/celular`).
//!
//! Não é um teste da bateria: fica `#[ignore]` e quem roda é o roteiro da prova
//! (`apps/seele-app/celular/prova/provar-android.sh`), com o celular de verdade
//! do outro lado. Ela sobe um servidor do SEELE escutando em todas as
//! interfaces (o emulador do Android chega ao Mac por `10.0.2.2`), entra na
//! primeira sala de voz com um aparelho de mentira cujo microfone é um tom de
//! **440 Hz**, e escreve no STDOUT, uma linha JSON por segundo, o que ouviu:
//! a energia do que tocou em **1000 Hz** (o tom que o roteiro põe no microfone
//! do emulador) e em 440 Hz, e quantos blocos de saída tinham som.
//!
//! As frequências não são harmônicas uma da outra de propósito: 1000 Hz no que
//! a sonda ouve só pode ter vindo do microfone do celular.
//!
//! **A tela do celular.** Quando alguém compartilha a tela, a sonda assiste:
//! conta os quadros e os quadros-chave que chegam, e o som da tela toca no
//! mesmo aparelho de mentira. Ali, **1700 Hz** é o «jogo» que o roteiro toca
//! no celular, e **440 Hz** seria a voz da própria sonda voltando pelo som da
//! tela — o eco que a captura do Android tem de deixar de fora.
//!
//! ```text
//! SONDA_PORTA=7801 SONDA_SEGUNDOS=180 cargo test -p seele-conformance \
//!   --test sonda_do_celular -- --ignored --nocapture
//! ```

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::cast_precision_loss,
    reason = "num roteiro de medida, o pânico é o relatório e o STDOUT é a saída"
)]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seele_audio::device::mentira;
use seele_ffi::foco::FocoDeVoz;
use seele_ffi::{ConnectConfig, Connection, Event, EventListener, VoiceMode};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

/// O nome do aparelho de mentira da sonda.
const APARELHO: &str = "sonda-do-celular";

/// A energia de um tom num trecho (Goertzel), normalizada pelo comprimento:
/// um seno de amplitude `a` dá perto de `a²/4`.
fn energia(amostras: &[f32], hz: f32) -> f32 {
    if amostras.is_empty() {
        return 0.0;
    }
    let taxa = 48_000.0_f32;
    let coeficiente = 2.0 * (2.0 * std::f32::consts::PI * hz / taxa).cos();
    let (mut s1, mut s2) = (0.0_f32, 0.0_f32);
    for amostra in amostras {
        let s0 = amostra + coeficiente * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let potencia = s1 * s1 + s2 * s2 - coeficiente * s1 * s2;
    let n = amostras.len() as f32;
    potencia / (n * n)
}

#[test]
fn a_energia_acha_o_tom_certo() {
    let tom: Vec<f32> = (0..9_600)
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin())
        .collect();
    assert!(energia(&tom, 1000.0) > 0.02);
    assert!(energia(&tom, 440.0) < 0.000_1);
}

/// O que a sonda vê da tela alheia: a abertura e a contagem dos quadros.
#[derive(Default)]
struct Olhos {
    quadros: AtomicU64,
    chaves: AtomicU64,
    abertura: Mutex<Option<String>>,
}

impl EventListener for Olhos {
    fn on_event(&self, event: Event) {
        match event {
            Event::ScreenOpened {
                width,
                height,
                source,
                ..
            } => {
                let fonte = serde_json::to_value(source).unwrap_or_default();
                *self.abertura.lock().unwrap() = Some(format!("{width}x{height} {fonte}"));
            }
            Event::ScreenFrame { key, .. } => {
                self.quadros.fetch_add(1, Ordering::Relaxed);
                if key {
                    self.chaves.fetch_add(1, Ordering::Relaxed);
                }
            }
            outro => {
                // Os outros eventos de tela, pelo nome: é o que diz por que a
                // imagem não veio.
                let nome = format!("{outro:?}");
                if nome.starts_with("Screen") || nome.starts_with("Camera") {
                    let mut abertura = self.abertura.lock().unwrap();
                    let atual = abertura.get_or_insert_with(String::new);
                    atual.push_str(" | ");
                    atual.push_str(&nome.chars().take(160).collect::<String>());
                }
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "roteiro da prova do celular: precisa do emulador do outro lado"]
async fn sonda_do_celular() {
    let porta: u16 = std::env::var("SONDA_PORTA")
        .ok()
        .and_then(|valor| valor.parse().ok())
        .unwrap_or(7801);
    let segundos: u64 = std::env::var("SONDA_SEGUNDOS")
        .ok()
        .and_then(|valor| valor.parse().ok())
        .unwrap_or(180);

    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Prova do celular".into(),
            listen: SocketAddr::from(([0, 0, 0, 0], porta)),
            database: Location::Memory,
            caminho_bps: Some(10_000_000),
            ..ServerConfig::default()
        })
        .await
        .expect("o servidor da prova não subiu"),
    );
    let servindo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = servindo.run().await;
    });
    let local = SocketAddr::from(([127, 0, 0, 1], porta));

    let casa = tempfile::tempdir().expect("pasta da sonda");
    let config = ConnectConfig {
        server: local.to_string(),
        alternate_servers: Vec::new(),
        nickname: "sonda".into(),
        home: casa.path().display().to_string(),
        join_secret: None,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        audio: true,
        capture_device: Some(mentira::id(APARELHO)),
        playback_device: Some(mentira::id(APARELHO)),
        relays: None,
    };
    let foco = FocoDeVoz::novo();
    let foco_da_conexao = Arc::clone(&foco);
    let (conexao, _): (Arc<Connection>, _) = tokio::task::spawn_blocking(move || {
        Connection::connect_com_foco(config, None, None, Some(foco_da_conexao), None)
    })
    .await
    .expect("a thread que conecta caiu")
    .unwrap_or_else(|falha| panic!("a sonda não entrou: {falha:?}"));
    let olhos = Arc::new(Olhos::default());
    conexao.subscribe(Arc::clone(&olhos) as Arc<dyn EventListener>);
    conexao.set_voice_mode(VoiceMode::Open);
    if !conexao.tem_o_foco_de_voz() {
        let alvo = conexao.id_no_foco();
        tokio::task::spawn_blocking(move || foco.focar(alvo))
            .await
            .expect("a troca caiu")
            .expect("a troca do foco foi recusada");
    }
    let sala = conexao
        .snapshot()
        .voice_rooms
        .first()
        .expect("o servidor da prova nasce com uma sala de voz")
        .id;
    conexao
        .enter_voice_room(sala, None)
        .expect("a sonda sentou");
    println!(
        "{{\"pronta\":true,\"porta\":{porta},\"sala\":{sala},\"servidor\":\"Prova do celular\"}}"
    );

    let comeco = Instant::now();
    let mut antes = mentira::contagem(APARELHO).blocos_com_som;
    while comeco.elapsed() < Duration::from_secs(segundos) {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let agora = mentira::contagem(APARELHO).blocos_com_som;
        let ouvido = mentira::ultima_saida(APARELHO);
        let retrato = conexao.snapshot();
        // A tela de outra pessoa: assistir é um pedido.
        let alheia = retrato.transmissoes.iter().find(|tela| !tela.e_minha);
        let assistir = match alheia {
            Some(tela) if !tela.assistida => format!("{:?}", conexao.assistir(tela.tela, true)),
            Some(_) => "assistida".to_owned(),
            None => String::new(),
        };
        let quadros = olhos.quadros.swap(0, Ordering::Relaxed);
        let chaves = olhos.chaves.swap(0, Ordering::Relaxed);
        let abertura = olhos.abertura.lock().unwrap().clone().unwrap_or_default();
        let na_sala = retrato
            .voice_rooms
            .iter()
            .find(|sala| sala.occupied_by_us)
            .map_or(0, |sala| sala.people.len());
        println!(
            "{{\"t\":{},\"quando\":{:.3},\"e1000\":{:.6},\"e440\":{:.6},\"e1700\":{:.6},\"blocos_com_som\":{},\"na_sala\":{},\"tela\":{},\"quadros\":{},\"chaves\":{},\"abertura\":{:?},\"assistir\":{:?}}}",
            comeco.elapsed().as_secs(),
            // O relógio de parede, para casar com as linhas de `emulador.py`.
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |agora| agora.as_secs_f64()),
            energia(&ouvido, 1000.0),
            energia(&ouvido, 440.0),
            energia(&ouvido, 1700.0),
            agora - antes,
            na_sala,
            alheia.map_or(0, |tela| tela.tela),
            quadros,
            chaves,
            abertura,
            assistir,
        );
        antes = agora;
    }
    conexao.disconnect();
}
