//! **A marca de quem fala acende e apaga com a voz** (relato de 22/12/2026:
//! «tem delay pra mostrar a bolinha verde, às vezes tô falando e não mostra, e
//! quando eu paro de falar ele fica verde»).
//!
//! O servidor só diz quem fala no tique de 1 s dele, com o que houve nos
//! últimos 250 ms: a marca acendia com até 1 s de atraso, uma fala curta entre
//! dois tiques nem aparecia, e quem parava logo antes de um tique ficava aceso
//! até o seguinte. Agora, na sala em que a pessoa está, quem decide é a voz
//! desta máquina: a que sai do microfone, para a própria pessoa, e a que chega,
//! para os outros. O servidor continua o mesmo, e é por isso que o conserto vale
//! contra um 2.0.7.
//!
//! # O que se mede
//!
//! Pessoas de verdade pela FFI do aplicativo, com o microfone de mentira do
//! `seele-audio` ouvindo o que o teste manda, num servidor de verdade. A janela
//! ([`Janela`]) pede o retrato como `tela-sessao.js` pede: no quadro seguinte a
//! um evento, e a cada 500 ms. Uma terceira pessoa, muda, anota quando cada
//! datagrama de voz passa ([`Fio`]) e quando o servidor dá o tique dele.
//!
//! `cargo test -p seele-conformance --test quem_fala_na_hora -- --nocapture`
//! imprime as medidas. `SEELE_VEZES_DA_MEDIDA=5` repete cada fala cinco vezes,
//! e `SEELE_SERVIDOR_DA_MEDIDA=127.0.0.1:8383` mede contra um `seeled` já de pé
//! (um 2.0.7, por exemplo) em vez do servidor em processo.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    reason = "num teste, o pânico é o relatório, e as contas são de amostras de som"
)]

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use seele_audio::device::mentira;
use seele_core::enlace::{Aviso, Destino, Enlace};
use seele_core::{MemoryPinStore, PinStore};
use seele_ffi::types::Event;
use seele_ffi::{AberturaDoAudio, ConnectConfig, Connection, VoiceMode};
use seele_proto::control::ServerMessage;
use seele_server::persistence::channels::Channels;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

/// Amostras por milissegundo, a 48 kHz.
const POR_MS: usize = 48;

/// A meta, com folga para uma máquina de CI carregada: 150 ms para acender e
/// 400 ms para apagar são o que se mede numa máquina normal, e o tique de 1 s do
/// servidor não cabe em nenhuma das duas.
const ACENDER_ATE: Duration = Duration::from_millis(400);
const APAGAR_ATE: Duration = Duration::from_millis(750);

// ------------------------------------------------------------------- os sons

/// Um som parecido com fala: 24 harmônicos com dois formantes e quatro sílabas
/// por segundo. Um tom parado não serve: não tem vale entre sílabas, que é por
/// onde o portão mede o ruído da sala.
fn fala(ms: usize) -> Vec<f32> {
    let mut fase = 0.0_f32;
    (0..ms * POR_MS)
        .map(|indice| {
            let tempo = indice as f32 / 48_000.0;
            let fundamental = 140.0 + 30.0 * (tempo * 2.1 * std::f32::consts::TAU).sin();
            fase += fundamental / 48_000.0;
            let valor: f32 = (1..=24_u8)
                .map(|harmonico| {
                    let f = fundamental * f32::from(harmonico);
                    let formante = (-((f - 700.0) / 250.0).powi(2)).exp()
                        + 0.6 * (-((f - 1200.0) / 300.0).powi(2)).exp()
                        + 0.05;
                    formante * (fase * f32::from(harmonico) * std::f32::consts::TAU).sin()
                        / f32::from(harmonico).sqrt()
                })
                .sum();
            valor * (0.55 + 0.45 * (tempo * 4.0 * std::f32::consts::TAU).sin()) * 0.12
        })
        .collect()
}

/// Um ruído de fundo baixo e contínuo, de ventilador, com o RMS em `dbfs`. É
/// grave, e por isso oscila de um quadro para o outro: é o que segurava o portão
/// da ativação por voz aberto depois da frase.
fn ventilador(ms: usize, dbfs: f32) -> Vec<f32> {
    let mut dado = 0x1234_5678_9ABC_DEF1_u64;
    let mut som = 0.0_f32;
    let cru: Vec<f32> = (0..ms * POR_MS)
        .map(|_| {
            dado ^= dado << 13;
            dado ^= dado >> 7;
            dado ^= dado << 17;
            let branco = (dado >> 40) as f32 / (1_u32 << 23) as f32 - 1.0;
            som += 0.02 * (branco - som);
            som
        })
        .collect();
    let rms = (cru.iter().map(|a| a * a).sum::<f32>() / cru.len() as f32).sqrt();
    let ganho = 10_f32.powf(dbfs / 20.0) / rms;
    cru.iter().map(|amostra| amostra * ganho).collect()
}

fn somados(um: &[f32], outro: &[f32]) -> Vec<f32> {
    um.iter().zip(outro).map(|(a, b)| a + b).collect()
}

// ---------------------------------------------------------------- o servidor

/// O servidor da medida: um em processo, com uma segunda sala, ou o de fora que
/// `SEELE_SERVIDOR_DA_MEDIDA` disser.
async fn servidor() -> Result<(SocketAddr, Option<Arc<Daemon>>)> {
    if let Ok(de_fora) = std::env::var("SEELE_SERVIDOR_DA_MEDIDA") {
        return Ok((de_fora.parse()?, None));
    }
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            ..ServerConfig::default()
        })
        .await?,
    );
    let banco = daemon.server().persistence.lock().await;
    Channels::new(&banco).create_voice_room("Outra", 8, None)?;
    drop(banco);
    let endereco = daemon.local_addr()?;
    let servindo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = servindo.run().await;
    });
    Ok((endereco, Some(daemon)))
}

/// O que passa no fio da sala: cada datagrama de voz com a hora e o tamanho, e
/// cada tique em que o servidor falou de quem é `alvo`.
#[derive(Default)]
struct Fio {
    datagramas: Mutex<Vec<(Instant, usize)>>,
    tiques: Mutex<Vec<Instant>>,
}

impl Fio {
    /// O primeiro e o último datagrama com voz entre `de` e agora.
    ///
    /// Com voz: o quadro de até 2 bytes é a pausa do codec, e não voz.
    fn da_fala(&self, de: Instant) -> Option<(Instant, Instant)> {
        let datagramas = self.datagramas.lock().expect("os datagramas");
        let mut da_fala = datagramas
            .iter()
            .filter(|(quando, tamanho)| *quando >= de && *tamanho > 2)
            .map(|(quando, _)| *quando);
        let primeiro = da_fala.next()?;
        Some((primeiro, da_fala.next_back().unwrap_or(primeiro)))
    }

    /// Espera o próximo tique do servidor passar.
    async fn um_tique(&self) -> Instant {
        let ultimo = || self.tiques.lock().expect("os tiques").last().copied();
        let antes = ultimo();
        for _ in 0..3000 {
            tokio::time::sleep(Duration::from_millis(1)).await;
            if let Some(tique) = ultimo().filter(|tique| Some(*tique) != antes) {
                return tique;
            }
        }
        panic!("o servidor não deu tique nenhum em 3 s");
    }
}

/// A pessoa muda da sala, que anota o que passa no fio. `alvo` é quem fala.
async fn ouvir_o_fio(endereco: SocketAddr, alvo: u64) -> Result<Arc<Fio>> {
    let mut enlace = Enlace::conectar(
        Destino {
            servidor: endereco,
            nome_tls: "localhost".into(),
            chave_do_pin: endereco.to_string(),
            apelido: "fio".into(),
            segredo: None,
            esperada: None,
            o_pino_prova_o_servidor: true,
            aceito: None,
        },
        ed25519_dalek::SigningKey::from_bytes(&rand::random::<[u8; 32]>()),
        Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
    )
    .await?;
    let sala = enlace.sessao().voice_rooms[0].id;
    enlace.entrar_na_voice_room(sala, None).await?;
    let fio = Arc::new(Fio::default());
    let canal = enlace.media();
    let anota = Arc::clone(&fio);
    tokio::spawn(async move {
        while let Ok(datagrama) = canal.next().await {
            let agora = Instant::now();
            let Ok((_, opus)) = seele_proto::media::MediaHeader::decode(&datagrama) else {
                continue;
            };
            anota
                .datagramas
                .lock()
                .expect("os datagramas")
                .push((agora, opus.len()));
        }
    });
    let anota = Arc::clone(&fio);
    tokio::spawn(async move {
        loop {
            match enlace.proximo().await {
                Aviso::Mensagem(mensagem) => {
                    if let ServerMessage::PersonState(estado) = *mensagem {
                        if estado.person.0 == alvo {
                            anota.tiques.lock().expect("os tiques").push(Instant::now());
                        }
                    }
                }
                Aviso::Encerrado(_) => break,
                _ => {}
            }
        }
    });
    Ok(fio)
}

// ----------------------------------------------------------------- as pessoas

/// Uma pessoa com o aplicativo aberto: a sessão pela FFI, sentada numa sala, e
/// a janela dela. Sem `aparelho`, ela está sem som.
struct Pessoa {
    conexao: Arc<Connection>,
    id: u64,
    janela: Janela,
    aparelho: Option<&'static str>,
    _casa: tempfile::TempDir,
}

impl Pessoa {
    async fn entrar(
        endereco: SocketAddr,
        apelido: &str,
        aparelho: Option<&'static str>,
        sala: usize,
    ) -> Result<Self> {
        // O microfone nasce ouvindo silêncio, e não o tom de sempre.
        if let Some(nome) = aparelho {
            mentira::ouvir(nome, Some(&[]));
        }
        let casa = tempfile::tempdir()?;
        let config = ConnectConfig {
            server: endereco.to_string(),
            alternate_servers: Vec::new(),
            nickname: apelido.into(),
            home: casa.path().display().to_string(),
            join_secret: None,
            expected_fingerprint: None,
            codigo_esperado: None,
            bilhete: None,
            audio: aparelho.is_some(),
            capture_device: aparelho.map(mentira::id),
            playback_device: aparelho.map(mentira::id),
            relays: None,
        };
        let (conexao, _) = tokio::task::spawn_blocking(move || Connection::connect(config))
            .await?
            .map_err(|falha| anyhow::anyhow!("{apelido} não entrou: {falha:?}"))?;
        let janela = Janela::abrir(&conexao);
        let sala = conexao.snapshot().voice_rooms[sala].id;
        conexao
            .enter_voice_room(sala, None)
            .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
        let prazo = Instant::now() + Duration::from_secs(15);
        loop {
            let foto = conexao.snapshot();
            let sentada = foto
                .voice_rooms
                .iter()
                .any(|na_tela| na_tela.id == sala && na_tela.occupied_by_us);
            let com_som = aparelho.is_none() || foto.abertura_do_audio == AberturaDoAudio::Aberto;
            if let (true, true, Some(id)) = (sentada, com_som, foto.me) {
                return Ok(Self {
                    conexao,
                    id,
                    janela,
                    aparelho,
                    _casa: casa,
                });
            }
            anyhow::ensure!(Instant::now() < prazo, "{apelido} não sentou na sala");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn ouvir(&self, som: &[f32]) {
        mentira::ouvir(self.aparelho.expect("quem fala tem microfone"), Some(som));
    }

    /// O microfone para de entregar, como o que foi tirado da máquina.
    fn perder_o_microfone(&self) {
        mentira::ouvir(self.aparelho.expect("quem fala tem microfone"), None);
    }
}

/// Quem estava com a marca acesa, e desde quando.
type Vistos = Vec<(Instant, BTreeSet<u64>)>;

/// **A janela de quem olha**, no compasso de `tela-sessao.js`: um retrato no
/// quadro seguinte a um evento, por mais eventos que cheguem nele, e um a cada
/// 500 ms. Guarda quem estava aceso a cada retrato em que isso mudou.
struct Janela {
    vistos: Arc<Mutex<Vistos>>,
    /// Quantos retratos os eventos pediram.
    por_evento: Arc<AtomicUsize>,
}

struct ParaAJanela(mpsc::Sender<()>);

impl seele_ffi::EventListener for ParaAJanela {
    fn on_event(&self, _: Event) {
        let _ = self.0.send(());
    }
}

impl Janela {
    fn abrir(conexao: &Arc<Connection>) -> Self {
        const QUADRO: Duration = Duration::from_millis(16);
        const RELOGIO: Duration = Duration::from_millis(500);
        let vistos: Arc<Mutex<Vistos>> = Arc::default();
        let por_evento = Arc::new(AtomicUsize::new(0));
        let (avisa, avisos) = mpsc::channel();
        conexao.subscribe(Arc::new(ParaAJanela(avisa)));
        let da_janela = Arc::downgrade(conexao);
        let (guarda, conta) = (Arc::clone(&vistos), Arc::clone(&por_evento));
        std::thread::spawn(move || {
            let mut relogio = Instant::now() + RELOGIO;
            loop {
                match avisos.recv_timeout(relogio.saturating_duration_since(Instant::now())) {
                    Ok(()) => {
                        std::thread::sleep(QUADRO);
                        while avisos.try_recv().is_ok() {}
                        conta.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => relogio += RELOGIO,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                let Some(conexao) = da_janela.upgrade() else {
                    break;
                };
                let acesos: BTreeSet<u64> = conexao
                    .snapshot()
                    .voice_rooms
                    .iter()
                    .flat_map(|sala| &sala.people)
                    .filter(|pessoa| pessoa.speaking)
                    .map(|pessoa| pessoa.id)
                    .collect();
                let mut vistos = guarda.lock().expect("os retratos");
                if vistos.last().is_none_or(|(_, antes)| *antes != acesos) {
                    vistos.push((Instant::now(), acesos));
                }
            }
        });
        Self { vistos, por_evento }
    }

    /// Quando a marca de `quem` passou a `acesa`, de `de` em diante. Se já
    /// estava assim em `de`, é `de`.
    fn quando(&self, quem: u64, acesa: bool, de: Instant) -> Option<Instant> {
        let vistos = self.vistos.lock().expect("os retratos");
        let antes = vistos
            .iter()
            .rev()
            .find(|(quando, _)| *quando < de)
            .is_some_and(|(_, acesos)| acesos.contains(&quem));
        if antes == acesa {
            return Some(de);
        }
        vistos
            .iter()
            .find(|(quando, acesos)| *quando >= de && acesos.contains(&quem) == acesa)
            .map(|(quando, _)| *quando)
    }

    /// Quanto tempo a marca de `quem` ficou acesa entre `de` e `ate`.
    fn acesa_por(&self, quem: u64, de: Instant, ate: Instant) -> Duration {
        let vistos = self.vistos.lock().expect("os retratos");
        let mut total = Duration::ZERO;
        for (indice, (quando, acesos)) in vistos.iter().enumerate() {
            let fim = vistos.get(indice + 1).map_or(ate, |(quando, _)| *quando);
            if acesos.contains(&quem) {
                total += fim.min(ate).saturating_duration_since((*quando).max(de));
            }
        }
        total
    }
}

// ------------------------------------------------------------------ a medida

/// O que uma marca levou para acender, da voz que começou, e para apagar, do
/// último quadro com voz.
#[derive(Clone, Copy)]
struct Medida {
    acendeu: Option<Duration>,
    apagou: Option<Duration>,
}

fn medir(janela: &Janela, quem: u64, comecou: Instant, acabou: Instant) -> Medida {
    let acesa = janela
        .quando(quem, true, comecou)
        .filter(|quando| *quando < acabou + Duration::from_secs(2));
    Medida {
        acendeu: acesa.map(|quando| quando.duration_since(comecou)),
        // Quem nem acendeu não tem o que apagar.
        apagou: acesa
            .and_then(|quando| janela.quando(quem, false, quando.max(acabou)))
            .map(|quando| quando.duration_since(acabou)),
    }
}

/// O relatório: uma linha por cena, e o que não cumpriu a meta.
#[derive(Default)]
struct Relatorio {
    falhas: Vec<String>,
}

impl Relatorio {
    fn cena(&mut self, nome: &str, medidas: &[Medida]) {
        let faixa = |valores: Vec<Option<Duration>>| {
            let mut vistos: Vec<u128> = valores.iter().flatten().map(Duration::as_millis).collect();
            vistos.sort_unstable();
            let nunca = valores.len() - vistos.len();
            let texto = match (vistos.first(), vistos.get(vistos.len() / 2), vistos.last()) {
                (Some(menor), Some(meio), Some(maior)) => {
                    format!("{menor}/{meio}/{maior} ms")
                }
                _ => "—".to_owned(),
            };
            if nunca == 0 {
                texto
            } else {
                format!("{texto} (nunca: {nunca} de {})", valores.len())
            }
        };
        println!(
            "MEDIDA {nome:<66} acende {:<34} apaga {}",
            faixa(medidas.iter().map(|m| m.acendeu).collect()),
            faixa(medidas.iter().map(|m| m.apagou).collect()),
        );
        for medida in medidas {
            if medida.acendeu.is_none_or(|levou| levou > ACENDER_ATE) {
                self.falhas
                    .push(format!("{nome}: acendeu em {:?}", medida.acendeu));
            }
            if medida.apagou.is_none_or(|levou| levou > APAGAR_ATE) {
                self.falhas
                    .push(format!("{nome}: apagou em {:?}", medida.apagou));
            }
        }
    }

    fn apagada(&mut self, nome: &str, acesa: Duration) {
        println!("MEDIDA {nome:<66} acesa por {} ms", acesa.as_millis());
        if acesa > Duration::ZERO {
            self.falhas.push(format!("{nome}: acesa por {acesa:?}"));
        }
    }

    fn conferir(self) {
        assert!(
            self.falhas.is_empty(),
            "a marca de quem fala não acompanhou a voz:\n{}",
            self.falhas.join("\n")
        );
    }
}

fn vezes() -> usize {
    std::env::var("SEELE_VEZES_DA_MEDIDA")
        .ok()
        .and_then(|vezes| vezes.parse().ok())
        .unwrap_or(1)
}

const PAUSA: Duration = Duration::from_millis(2300);

/// Ana fala `som` por `por`, e a marca dela é medida na janela dela e na de Bia.
/// A pausa no fim deixa até o servidor de antes apagar a marca.
async fn falar(
    ana: &Pessoa,
    bia: &Pessoa,
    fio: &Fio,
    som: &[f32],
    por: Duration,
) -> (Medida, Medida) {
    let comecou = Instant::now();
    ana.ouvir(som);
    tokio::time::sleep(por).await;
    ana.ouvir(&[]);
    tokio::time::sleep(PAUSA).await;
    let (primeiro, ultimo) = fio.da_fala(comecou).expect("a voz de Ana não saiu");
    (
        medir(&ana.janela, ana.id, primeiro, ultimo),
        medir(&bia.janela, ana.id, primeiro, ultimo),
    )
}

/// **A fala longa, a curta e a que para logo antes do tique**, com a ativação
/// por voz: a marca de quem fala, para ela mesma e para quem a ouve.
#[tokio::test(flavor = "multi_thread")]
async fn a_marca_acende_e_apaga_com_a_voz() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, daemon) = servidor().await?;
    let ana = Pessoa::entrar(endereco, "ana", Some("hora-ana"), 0).await?;
    let bia = Pessoa::entrar(endereco, "bia", Some("hora-bia"), 0).await?;
    let fio = ouvir_o_fio(endereco, ana.id).await?;
    ana.conexao.set_voice_mode(VoiceMode::VoiceActivated);
    bia.conexao.set_voice_mode(VoiceMode::VoiceActivated);
    tokio::time::sleep(Duration::from_secs(1)).await;

    let mut relatorio = Relatorio::default();
    let som = fala(3000);
    // De onde cada fala parte no compasso do servidor: espalhadas pelo segundo
    // para a longa, logo depois do tique para a curta (é onde ela sumia), e
    // com o último quadro uns 50 ms antes do tique para a terceira (300 ms são a
    // sustentação do portão).
    let cenas = [
        ("fala de 1,6 s", 1600_u64, [100_u64, 600, 350, 850]),
        ("fala curta de 300 ms, logo depois do tique", 300, [5; 4]),
        (
            "fala que para logo antes do tique",
            900,
            [1000 + 650 - 900; 4],
        ),
    ];
    for (nome, dura, partidas) in cenas {
        let (mut para_ela, mut para_bia) = (Vec::new(), Vec::new());
        for vez in 0..vezes().max(2) {
            let tique = fio.um_tique().await;
            let partida = tique + Duration::from_millis(partidas[vez % partidas.len()]);
            tokio::time::sleep_until(partida.into()).await;
            let (ela, ouvinte) = falar(&ana, &bia, &fio, &som, Duration::from_millis(dura)).await;
            para_ela.push(ela);
            para_bia.push(ouvinte);
        }
        relatorio.cena(&format!("{nome}, para quem fala"), &para_ela);
        relatorio.cena(&format!("{nome}, para quem ouve"), &para_bia);
    }

    // **O isolamento total cala a saída, e não a voz que chega**: a marca de
    // quem fala continua sendo a do som.
    bia.conexao
        .set_total_isolation(true)
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
    let (_, ouvinte) = falar(&ana, &bia, &fio, &som, Duration::from_millis(900)).await;
    relatorio.cena("com isolamento total, para quem ouviria", &[ouvinte]);
    bia.conexao
        .set_total_isolation(false)
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;

    // **Um microfone que some no meio da frase** não deixa a marca acesa: sem
    // quadro novo, o portão fica como estava.
    let comecou = Instant::now();
    ana.ouvir(&som);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let sumiu = Instant::now();
    ana.perder_o_microfone();
    tokio::time::sleep(PAUSA).await;
    for (quem, pessoa) in [("para quem fala", &ana), ("para quem ouve", &bia)] {
        relatorio.cena(
            &format!("o microfone some no meio da frase, {quem}"),
            &[medir(&pessoa.janela, ana.id, comecou, sumiu)],
        );
    }

    // Uma fala inteira pede a cada janela um retrato para acender e outro para
    // apagar, e não um por quadro de áudio: 3 s de fala são 150 quadros.
    let antes = bia.janela.por_evento.load(Ordering::Relaxed);
    let _ = falar(&ana, &bia, &fio, &som, Duration::from_secs(3)).await;
    let retratos = bia.janela.por_evento.load(Ordering::Relaxed) - antes;
    println!("MEDIDA retratos pedidos por eventos em 5,3 s com 3 s de fala: {retratos}");

    ana.conexao.disconnect();
    bia.conexao.disconnect();
    if let Some(daemon) = daemon {
        daemon.shutdown();
    }
    assert!(
        retratos < 60,
        "a janela pediu {retratos} retratos por evento: a voz avisa a cada quadro"
    );
    relatorio.conferir();
    Ok(())
}

/// **O silêncio e o ruído de fundo não acendem a marca**: nem com o microfone
/// sempre aberto, em que tudo sai, nem na ativação por voz, em que um ventilador
/// segura o portão aberto depois da frase. E o mudo e o segurar para falar
/// mandam na marca na hora.
#[tokio::test(flavor = "multi_thread")]
async fn o_silencio_e_o_ruido_de_fundo_nao_acendem_a_marca() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, daemon) = servidor().await?;
    let ana = Pessoa::entrar(endereco, "ana", Some("fundo-ana"), 0).await?;
    let bia = Pessoa::entrar(endereco, "bia", Some("fundo-bia"), 0).await?;
    bia.conexao.set_voice_mode(VoiceMode::VoiceActivated);
    let mut relatorio = Relatorio::default();
    let som = fala(3000);
    let silencio = vec![0.0; 3000 * POR_MS];
    let ventilador = ventilador(3000, -45.0);

    for (modo, reducao, fundo, cena) in [
        (VoiceMode::Open, 1.0, &silencio, "aberto, silêncio"),
        (VoiceMode::Open, 1.0, &ventilador, "aberto, ventilador"),
        (
            VoiceMode::Open,
            0.0,
            &ventilador,
            "aberto, ventilador sem redução de ruído",
        ),
        (
            VoiceMode::VoiceActivated,
            0.0,
            &ventilador,
            "por voz, ventilador sem redução de ruído",
        ),
    ] {
        ana.conexao.set_voice_mode(modo);
        ana.conexao.set_supressao_de_ruido(reducao);
        ana.ouvir(fundo);
        // O tempo de a sala assentar: o codec e o portão medem o fundo.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let calada = Instant::now();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let comecou = Instant::now();
        ana.ouvir(&somados(&som, fundo));
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let acabou = Instant::now();
        ana.ouvir(fundo);
        tokio::time::sleep(Duration::from_secs(3)).await;
        let fim = Instant::now();
        for (quem, pessoa) in [("para quem fala", &ana), ("para quem ouve", &bia)] {
            let janela = &pessoa.janela;
            relatorio.apagada(
                &format!("{cena}, antes da fala, {quem}"),
                janela.acesa_por(ana.id, calada, comecou),
            );
            relatorio.cena(
                &format!("{cena}, na fala, {quem}"),
                &[medir(janela, ana.id, comecou, acabou)],
            );
            relatorio.apagada(
                &format!("{cena}, depois da fala, {quem}"),
                janela.acesa_por(ana.id, acabou + APAGAR_ATE, fim),
            );
        }
    }

    // **O mudo**: a voz para de sair, e a marca apaga nos dois lados.
    ana.conexao.set_supressao_de_ruido(1.0);
    ana.ouvir(&som);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let mudou = Instant::now();
    ana.conexao
        .set_muted(true)
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
    tokio::time::sleep(PAUSA).await;
    for (quem, pessoa) in [("para quem fala", &ana), ("para quem ouve", &bia)] {
        let apagou = pessoa.janela.quando(ana.id, false, mudou);
        relatorio.cena(
            &format!("mudo no meio da fala, {quem}"),
            &[Medida {
                acendeu: Some(Duration::ZERO),
                apagou: apagou.map(|quando| quando.duration_since(mudou)),
            }],
        );
    }

    // **Segurar para falar**: a tecla abre e fecha. Falando o tempo todo, para
    // a marca ser da tecla.
    ana.conexao.set_voice_mode(VoiceMode::PushToTalk);
    ana.conexao
        .set_muted(false)
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
    tokio::time::sleep(PAUSA).await;
    let apertou = Instant::now();
    ana.conexao.set_talking(true);
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let soltou = Instant::now();
    ana.conexao.set_talking(false);
    tokio::time::sleep(PAUSA).await;
    for (quem, pessoa) in [("para quem fala", &ana), ("para quem ouve", &bia)] {
        relatorio.cena(
            &format!("segurar para falar por 1 s, {quem}"),
            &[medir(&pessoa.janela, ana.id, apertou, soltou)],
        );
    }

    ana.conexao.disconnect();
    bia.conexao.disconnect();
    if let Some(daemon) = daemon {
        daemon.shutdown();
    }
    relatorio.conferir();
    Ok(())
}

/// **Onde esta máquina não ouve, vale o servidor**: quem está noutra sala, e
/// tudo o que vê quem está sem som. A marca acende com o atraso do servidor, e
/// a voz daqui não a apaga.
#[tokio::test(flavor = "multi_thread")]
async fn noutra_sala_ou_sem_som_a_marca_continua_a_do_servidor() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, daemon) = servidor().await?;
    let ana = Pessoa::entrar(endereco, "ana", Some("sala-ana"), 0).await?;
    let sem_som = Pessoa::entrar(endereco, "caio", None, 0).await?;
    let noutra = Pessoa::entrar(endereco, "duda", Some("sala-duda"), 1).await?;
    for pessoa in [&ana, &noutra] {
        pessoa.conexao.set_voice_mode(VoiceMode::VoiceActivated);
    }
    tokio::time::sleep(Duration::from_secs(1)).await;

    let mut falhas = Vec::new();
    for (nome, quem_fala, quem_ve) in [
        ("quem está sem som vê a fala da sala dele", &ana, &sem_som),
        ("quem está noutra sala vê a fala desta", &ana, &noutra),
        ("quem está nesta vê a fala da outra", &noutra, &ana),
    ] {
        let comecou = Instant::now();
        quem_fala.ouvir(&fala(3000));
        tokio::time::sleep(Duration::from_secs(3)).await;
        let acabou = Instant::now();
        quem_fala.ouvir(&[]);
        tokio::time::sleep(PAUSA).await;
        let medida = medir(&quem_ve.janela, quem_fala.id, comecou, acabou);
        println!(
            "MEDIDA {nome:<66} acende {:?} apaga {:?}",
            medida.acendeu, medida.apagou
        );
        // O tique do servidor é de 1 s, e a cauda dele, de 250 ms.
        let na_vez = |levou: Option<Duration>| levou.is_some_and(|levou| levou.as_secs() < 2);
        if !na_vez(medida.acendeu) || !na_vez(medida.apagou) {
            falhas.push(format!(
                "{nome}: acendeu em {:?}, apagou em {:?}",
                medida.acendeu, medida.apagou
            ));
        }
    }

    for pessoa in [&ana, &sem_som, &noutra] {
        pessoa.conexao.disconnect();
    }
    if let Some(daemon) = daemon {
        daemon.shutdown();
    }
    assert!(falhas.is_empty(), "{}", falhas.join("\n"));
    Ok(())
}
