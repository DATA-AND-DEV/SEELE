//! **A voz e a tela pela nuvem na Cloudflare de verdade, com o produto** (a
//! medida da onda 3 do plano `2026-12-02-voz-e-tela-pela-nuvem`; relatório em
//! `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`, seção «Onda 3 — com o
//! produto»). É bancada, fora do CI: precisa da credencial do dono.
//!
//! ```text
//! # a credencial só no comando, e a saída filtrada; o arquivo da nuvem num
//! # disco de RAM (SEELE_PASTA_DA_CREDENCIAL), apagado ao sair
//! cargo run -p seele-conformance --example nuvem_real -- medir \
//!     [--caminhos hoje,nuvem] [--perdas aleatoria,rajadas] [--rodadas 5] \
//!     [--segundos 20] [--perda 0.03] [--rajada-ms 20] [--semente 20261203]
//! cargo run -p seele-conformance --example nuvem_real -- assinatura
//! cargo run -p seele-conformance --example nuvem_real -- transmitir \
//!     <ip:porta do servidor> <impressão> [--codificador openh264|sistema] [--segundos 60]
//! ```
//!
//! # `medir`: a rodada 2 com o produto
//!
//! O que é de verdade: o servidor (`seele_server::Daemon`, o mesmo do `seeled
//! --nuvem`), com o arquivo da nuvem e a credencial do dono; as duas pessoas
//! pelo `seele_core::enlace::Enlace`, com o ator da nuvem do produto
//! (`seele_core::nuvem::membro`) e a conexão da nuvem do produto
//! (`seele_enlace::nuvem`: os candidatos normalizados, só IPv4, o ritmo do
//! `str0m` com a estimativa de banda e o teto de 9 Mbit/s); o pedido de chave
//! pelo controle; a câmera de fora (`seele_core::de_fora`) com o cadenciador,
//! o balde e a chave em fatias; a voz pelo `MediaChannel`, cifrada pela nuvem.
//!
//! O que é de mentira: o codificador (obedece ao `SinalParaFora::Banda` a 85%
//! como a casca, chave de 6 × o delta — 120 KiB com o delta de 20 KiB da
//! rodada 2 — no começo, a cada pedido e depois de um quadro recusado, e pula
//! 3 quadros depois de cada chave, como `camera.js`); o decodificador (um delta
//! só é exibível se a cadeia desde a última chave chegou inteira); e a rede:
//!
//! - **a perda** fica no enlace de casa de cada pessoa, nos dois sentidos, em
//!   todo datagrama (o canal de controle com quem hospeda também), e só liga
//!   depois do aquecimento. No caminho de hoje, cada pessoa disca um repasse
//!   UDP que perde, na frente de quem hospeda. Na nuvem, também, e **a
//!   conexão com a Cloudflare passa por outro repasse**: a API da Cloudflare é
//!   servida por um intermediário local (`http://127.0.0.1:<porta>/v1`), que
//!   leva cada chamada a `rtc.live.cloudflare.com` e troca, nas descrições de
//!   sessão que voltam, cada candidato da Cloudflare pelo de um repasse local
//!   que perde e leva os datagramas ao candidato verdadeiro. O produto não
//!   muda em nada: só a base da API aponta para o intermediário;
//! - `aleatoria`: cada datagrama se perde com a probabilidade `--perda`;
//! - `rajadas`: Gilbert em tempo (dois estados, com durações exponenciais): no
//!   estado ruim tudo se perde; a duração média dele é `--rajada-ms`, e a do
//!   bom é a que dá a média `--perda`. Uma cadeia por sentido de cada enlace.
//!
//! As métricas são as da rodada 2: travadas (mais de 200 ms sem quadro
//! exibível, as bordas da janela contam) e o tempo parado; o atraso do quadro
//! (da entrega à câmera de fora até o `Aviso::TelaQuadro` de quem assiste) e
//! o da voz (do `MediaChannel::send` ao `next` de quem ouve), na mediana; a
//! banda do enlace de quem transmite (antes da perda) e do de quem assiste
//! (depois dela).
//!
//! # `assinatura`: o `not_found_track_error` prende a sessão?
//!
//! Pela API crua (`reqwest`) e pela conexão da nuvem do produto. Uma sessão
//! que publica a voz e manda; outra que assina uma faixa que não existe, e
//! depois, **na mesma sessão**, a que existe. Imprime cada resposta (sem SDP e
//! sem credencial). Também: a mesma conta com `empty_track_error`, e a
//! colisão no `str0m` (oferta própria pendente, assinatura da nuvem por cima,
//! `responder_desfazendo`, e a publicação de novo).
//!
//! # `transmitir`: o app transmite para uma página
//!
//! Uma pessoa pelo `Enlace`, num servidor de pé (o `servidor_da_bancada
//! --nuvem-da-cloudflare` da bancada `app-para-a-pagina-pela-nuvem.cjs`), que
//! transmite um padrão em H.264 **do codificador do produto** (o OpenH264 com
//! CABAC, ou o do sistema) pela câmera de fora. Diz na saída o `profile_idc`
//! do SPS de cada chave.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::map_entry,
    missing_docs,
    reason = "um exemplo de bancada: o pânico e a linha impressa são o relatório"
)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _, Result};
use ed25519_dalek::SigningKey;
use seele_core::de_fora::{EntradaDeFora, RecusaDeFora, SinalParaFora};
use seele_core::enlace::{Aviso, Destino, Enlace, Esperada};
use seele_core::nuvem::api::Url;
use seele_core::{LimitesDeTela, MemoryPinStore, PedidoDeTela, PinStore};
use seele_proto::control::ServerMessage;
use seele_proto::ids::ScreenId;
use seele_proto::MediaHeader;
use seele_server::nuvem::ConfigDaNuvem;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;

const CLOUDFLARE: &str = "https://rtc.live.cloudflare.com";
const PRAZO: Duration = Duration::from_secs(30);
const QUADROS_POR_SEGUNDO: u64 = 30;
const DELTA_MAXIMO: usize = 20 * 1024;
const FATOR_DA_CHAVE: usize = 6;
const FRACAO_DO_TETO: f64 = 0.85;
const QUADROS_APOS_A_CHAVE: u32 = 3;
const TRAVADA_ACIMA_DE: u64 = 200_000_000;
const DONO: u8 = 71;
const QUEM_ASSISTE: u8 = 72;

static EPOCA: OnceLock<Instant> = OnceLock::new();

fn agora_ns() -> u64 {
    EPOCA.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

// ---------------------------------------------------------------------------
// A perda
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Modelo {
    Nenhuma,
    Aleatoria(f64),
    /// Gilbert em tempo: a média de perda e a duração média do estado ruim.
    Rajadas {
        media: f64,
        ruim_ms: f64,
    },
}

impl Modelo {
    fn nome(self) -> String {
        match self {
            Self::Nenhuma => "0%".into(),
            Self::Aleatoria(p) => format!("{:.1}% aleatória", p * 100.0),
            Self::Rajadas { media, ruim_ms } => {
                format!("{:.1}% em rajadas de {ruim_ms:.0} ms", media * 100.0)
            }
        }
    }
}

/// SplitMix64: o mesmo sorteio em toda máquina, sem dependência.
struct Sorteio(u64);

impl Sorteio {
    fn proximo(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn fracao(&mut self) -> f64 {
        (self.proximo() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Uma duração exponencial de média `media_ms`.
    fn exponencial(&mut self, media_ms: f64) -> Duration {
        let u = self.fracao().max(1e-12);
        Duration::from_secs_f64(-u.ln() * media_ms / 1000.0)
    }
}

/// A cadeia de um sentido de um enlace.
struct Cadeia {
    sorteio: Sorteio,
    ruim: bool,
    ate: Option<Instant>,
}

impl Cadeia {
    fn nova(semente: u64) -> Self {
        Self {
            sorteio: Sorteio(semente),
            ruim: false,
            ate: None,
        }
    }

    fn perde(&mut self, modelo: Modelo, agora: Instant) -> bool {
        match modelo {
            Modelo::Nenhuma => false,
            Modelo::Aleatoria(p) => self.sorteio.fracao() < p,
            Modelo::Rajadas { media, ruim_ms } => {
                let bom_ms = ruim_ms * (1.0 - media) / media;
                let ate = *self.ate.get_or_insert_with(|| {
                    agora + Duration::from_secs_f64(self.sorteio.fracao() * bom_ms / 1000.0)
                });
                if agora >= ate {
                    // Avança a cadeia até agora (sem datagramas, ela anda igual).
                    let mut fim = ate;
                    while fim <= agora {
                        self.ruim = !self.ruim;
                        let media = if self.ruim { ruim_ms } else { bom_ms };
                        fim += self.sorteio.exponencial(media);
                    }
                    self.ate = Some(fim);
                }
                self.ruim
            }
        }
    }
}

/// A perda de uma rodada, que todos os repasses leem.
#[derive(Clone)]
struct Perda {
    modelo: Modelo,
    ligada: Arc<AtomicBool>,
    semente: u64,
}

/// O que um fluxo de um repasse contou.
#[derive(Default)]
struct Contas {
    /// Bytes que a pessoa mandou, antes da perda.
    subiu: AtomicU64,
    /// Bytes que chegaram à pessoa, depois da perda.
    desceu: AtomicU64,
    perdidos_na_subida: AtomicU64,
    perdidos_na_descida: AtomicU64,
    datagramas_na_subida: AtomicU64,
    datagramas_na_descida: AtomicU64,
}

impl Contas {
    fn ler(&self) -> [u64; 6] {
        [
            self.subiu.load(Ordering::Relaxed),
            self.desceu.load(Ordering::Relaxed),
            self.perdidos_na_subida.load(Ordering::Relaxed),
            self.perdidos_na_descida.load(Ordering::Relaxed),
            self.datagramas_na_subida.load(Ordering::Relaxed),
            self.datagramas_na_descida.load(Ordering::Relaxed),
        ]
    }
}

/// Os fluxos de todos os repasses de uma rodada, pela origem (a porta local de
/// quem manda): é como a conta acha qual fluxo é de quem.
type Fluxos = Arc<Mutex<HashMap<SocketAddr, Arc<Contas>>>>;

/// Um repasse UDP: quem disca `local` fala com `destino`, por um socket próprio
/// por origem, com a perda da rodada nos dois sentidos.
async fn repasse(destino: SocketAddr, perda: Perda, fluxos: Fluxos) -> Result<SocketAddr> {
    let escuta = Arc::new(UdpSocket::bind("127.0.0.1:0").await?);
    let local = escuta.local_addr()?;
    tokio::spawn(async move {
        let mut saidas: HashMap<SocketAddr, (Arc<UdpSocket>, Arc<Contas>, Cadeia)> = HashMap::new();
        let mut buf = vec![0_u8; 65_536];
        let mut ordem = 0_u64;
        loop {
            let Ok((n, origem)) = escuta.recv_from(&mut buf).await else {
                break;
            };
            if !saidas.contains_key(&origem) {
                let Ok(saida) = UdpSocket::bind("0.0.0.0:0").await else {
                    continue;
                };
                if saida.connect(destino).await.is_err() {
                    continue;
                }
                let saida = Arc::new(saida);
                let contas = Arc::clone(fluxos.lock().unwrap().entry(origem).or_default());
                ordem += 1;
                let semente = perda.semente ^ (u64::from(origem.port()) << 20) ^ ordem;
                // A volta: do destino para quem discou.
                let (volta, escuta_volta, contas_volta, perda_volta) = (
                    Arc::clone(&saida),
                    Arc::clone(&escuta),
                    Arc::clone(&contas),
                    perda.clone(),
                );
                tokio::spawn(async move {
                    let mut cadeia = Cadeia::nova(semente ^ 0xD0D0);
                    let mut buf = vec![0_u8; 65_536];
                    while let Ok(n) = volta.recv(&mut buf).await {
                        let perdeu = perda_volta.ligada.load(Ordering::Relaxed)
                            && cadeia.perde(perda_volta.modelo, Instant::now());
                        contas_volta
                            .datagramas_na_descida
                            .fetch_add(1, Ordering::Relaxed);
                        if perdeu {
                            contas_volta
                                .perdidos_na_descida
                                .fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        contas_volta.desceu.fetch_add(n as u64, Ordering::Relaxed);
                        let _ = escuta_volta.send_to(&buf[..n], origem).await;
                    }
                });
                saidas.insert(origem, (saida, contas, Cadeia::nova(semente)));
            }
            let (saida, contas, cadeia) = saidas.get_mut(&origem).unwrap();
            contas.subiu.fetch_add(n as u64, Ordering::Relaxed);
            contas.datagramas_na_subida.fetch_add(1, Ordering::Relaxed);
            if perda.ligada.load(Ordering::Relaxed) && cadeia.perde(perda.modelo, Instant::now()) {
                contas.perdidos_na_subida.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let _ = saida.send(&buf[..n]).await;
        }
    });
    Ok(local)
}

// ---------------------------------------------------------------------------
// O intermediário da API
// ---------------------------------------------------------------------------

/// Os repasses da Cloudflare: o candidato verdadeiro → o local.
#[derive(Clone)]
struct Intermediario {
    http: reqwest::Client,
    repasses: Arc<tokio::sync::Mutex<HashMap<SocketAddr, SocketAddr>>>,
    perda: Arc<Mutex<Option<Perda>>>,
    fluxos: Arc<Mutex<Option<Fluxos>>>,
    chamadas: Arc<Mutex<Vec<String>>>,
}

impl Intermediario {
    fn novo() -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(25))
                .build()
                .expect("o cliente HTTP"),
            repasses: Arc::default(),
            perda: Arc::default(),
            fluxos: Arc::default(),
            chamadas: Arc::default(),
        }
    }

    /// Uma rodada nova: a perda e os fluxos dela, e repasses novos.
    async fn rodada(&self, perda: Perda, fluxos: Fluxos) {
        *self.perda.lock().unwrap() = Some(perda);
        *self.fluxos.lock().unwrap() = Some(fluxos);
        self.repasses.lock().await.clear();
    }

    async fn servir(self) -> Result<Url> {
        let escuta = TcpListener::bind("127.0.0.1:0").await?;
        let base = Url::parse(&format!("http://{}/v1", escuta.local_addr()?))?;
        tokio::spawn(async move {
            while let Ok((conexao, _)) = escuta.accept().await {
                let este = self.clone();
                tokio::spawn(async move {
                    let _ = este.atender(conexao).await;
                });
            }
        });
        Ok(base)
    }

    async fn atender(&self, mut conexao: tokio::net::TcpStream) -> Result<()> {
        loop {
            let mut cabeca = Vec::new();
            let mut byte = [0_u8; 1];
            while !cabeca.ends_with(b"\r\n\r\n") {
                if conexao.read(&mut byte).await? == 0 {
                    return Ok(());
                }
                cabeca.push(byte[0]);
            }
            let texto = String::from_utf8_lossy(&cabeca).to_string();
            let mut linhas = texto.split("\r\n");
            let primeira = linhas.next().unwrap_or_default();
            let mut partes = primeira.split(' ');
            let metodo = partes.next().unwrap_or_default().to_owned();
            let caminho = partes.next().unwrap_or_default().to_owned();
            let mut tamanho = 0_usize;
            let mut autorizacao = None;
            let mut fechar = false;
            for linha in linhas {
                let Some((nome, valor)) = linha.split_once(':') else {
                    continue;
                };
                let valor = valor.trim();
                match nome.to_ascii_lowercase().as_str() {
                    "content-length" => tamanho = valor.parse().unwrap_or(0),
                    "authorization" => autorizacao = Some(valor.to_owned()),
                    "connection" => fechar = valor.eq_ignore_ascii_case("close"),
                    _ => {}
                }
            }
            let mut corpo = vec![0_u8; tamanho];
            conexao.read_exact(&mut corpo).await?;
            let faixas = faixas_do_pedido(&corpo);
            let mut pedido = self.http.request(
                reqwest::Method::from_bytes(metodo.as_bytes())?,
                format!("{CLOUDFLARE}{caminho}"),
            );
            if let Some(autorizacao) = autorizacao {
                pedido = pedido.header("authorization", autorizacao);
            }
            if !corpo.is_empty() {
                pedido = pedido
                    .header("content-type", "application/json")
                    .body(corpo);
            }
            let comeco = Instant::now();
            let (status, resposta) = match pedido.send().await {
                Ok(resposta) => {
                    let status = resposta.status().as_u16();
                    (
                        status,
                        resposta
                            .bytes()
                            .await
                            .map(|b| b.to_vec())
                            .unwrap_or_default(),
                    )
                }
                Err(erro) => (502, format!("{{\"erro\":\"{erro}\"}}").into_bytes()),
            };
            let resposta = self.reescrever(&resposta).await.unwrap_or(resposta);
            let erros = erros_da_resposta(&resposta);
            self.chamadas.lock().unwrap().push(format!(
                "t={} ms {metodo} {} [{faixas}] → {status}{erros} em {} ms",
                agora_ns() / 1_000_000 - comeco.elapsed().as_millis() as u64,
                caminho_sem_ids(&caminho),
                comeco.elapsed().as_millis()
            ));
            let cabecalho = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n{}\r\n",
                resposta.len(),
                if fechar { "connection: close\r\n" } else { "" }
            );
            conexao.write_all(cabecalho.as_bytes()).await?;
            conexao.write_all(&resposta).await?;
            if fechar {
                return Ok(());
            }
        }
    }

    /// Troca os candidatos de toda descrição de sessão da resposta pelos dos
    /// repasses (criando os que faltam).
    async fn reescrever(&self, corpo: &[u8]) -> Option<Vec<u8>> {
        let mut json: serde_json::Value = serde_json::from_slice(corpo).ok()?;
        let mut sdps = Vec::new();
        juntar_sdps(&mut json, &mut sdps);
        if sdps.is_empty() {
            return None;
        }
        for sdp in sdps {
            let mut novo = String::new();
            for linha in sdp.as_str().unwrap_or_default().split_inclusive('\n') {
                novo.push_str(
                    &self
                        .candidato(linha)
                        .await
                        .unwrap_or_else(|| linha.to_owned()),
                );
            }
            *sdp = serde_json::Value::String(novo);
        }
        serde_json::to_vec(&json).ok()
    }

    async fn candidato(&self, linha: &str) -> Option<String> {
        if !linha.starts_with("a=candidate:") {
            return None;
        }
        let mut campos: Vec<String> = linha.split(' ').map(str::to_owned).collect();
        if !campos.get(2)?.eq_ignore_ascii_case("udp") {
            return None;
        }
        let ip: std::net::Ipv4Addr = campos.get(4)?.parse().ok()?;
        let porta: u16 = campos.get(5)?.parse().ok()?;
        let verdadeiro = SocketAddr::from((ip, porta));
        let mut repasses = self.repasses.lock().await;
        let local = match repasses.get(&verdadeiro) {
            Some(local) => *local,
            None => {
                let perda = self.perda.lock().unwrap().clone()?;
                let fluxos = self.fluxos.lock().unwrap().clone()?;
                let local = repasse(verdadeiro, perda, fluxos).await.ok()?;
                repasses.insert(verdadeiro, local);
                local
            }
        };
        campos[4] = local.ip().to_string();
        campos[5] = local.port().to_string();
        Some(campos.join(" "))
    }
}

fn juntar_sdps<'a>(valor: &'a mut serde_json::Value, saida: &mut Vec<&'a mut serde_json::Value>) {
    match valor {
        serde_json::Value::Object(mapa) => {
            for (chave, filho) in mapa.iter_mut() {
                if chave == "sdp" && filho.is_string() {
                    saida.push(filho);
                } else {
                    juntar_sdps(filho, saida);
                }
            }
        }
        serde_json::Value::Array(lista) => {
            for filho in lista {
                juntar_sdps(filho, saida);
            }
        }
        _ => {}
    }
}

/// O caminho da API sem o App ID nem os ids de sessão (para o registro).
fn caminho_sem_ids(caminho: &str) -> String {
    caminho
        .split('/')
        .enumerate()
        .map(|(i, parte)| if i == 3 || i == 5 { "…" } else { parte })
        .collect::<Vec<_>>()
        .join("/")
}

// ---------------------------------------------------------------------------
// O servidor e as pessoas
// ---------------------------------------------------------------------------

fn pasta_da_credencial() -> Result<std::path::PathBuf> {
    let pasta = std::env::var_os("SEELE_PASTA_DA_CREDENCIAL").context(
        "falta SEELE_PASTA_DA_CREDENCIAL (a pasta, num disco de RAM, do arquivo da nuvem)",
    )?;
    Ok(pasta.into())
}

fn credencial() -> Result<(String, String)> {
    Ok((
        std::env::var("SEELE_CF_SFU_APP_ID").context("falta SEELE_CF_SFU_APP_ID")?,
        std::env::var("SEELE_CF_SFU_SEGREDO").context("falta SEELE_CF_SFU_SEGREDO")?,
    ))
}

/// O arquivo da nuvem, como o app o grava, na pasta da credencial.
fn arquivo_da_nuvem() -> Result<std::path::PathBuf> {
    let arquivo = pasta_da_credencial()?.join(format!("nuvem-medida-{}.json", std::process::id()));
    if !arquivo.exists() {
        let (app, segredo) = credencial()?;
        let relay = seele_core::relay_cloudflare::RelayCloudflare::abrir(arquivo.clone())?;
        relay
            .configurar_sfu(&app, &segredo)
            .map_err(|recusa| anyhow::anyhow!("a credencial: {}", recusa.codigo()))?;
        relay.aceitar_nuvem(true)?;
    }
    Ok(arquivo)
}

async fn servidor(nuvem: Option<Url>) -> Result<(SocketAddr, Arc<Daemon>)> {
    let nuvem = match nuvem {
        Some(base) => Some(ConfigDaNuvem::nova(arquivo_da_nuvem()?, base)),
        None => None,
    };
    let dono = SigningKey::from_bytes(&[DONO; 32]);
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Medida".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            caminho_bps: Some(50_000_000),
            proprietario: Some(seele_core::key_fingerprint(dono.verifying_key().as_bytes())),
            nuvem,
            ..ServerConfig::default()
        })
        .await?,
    );
    let endereco = daemon.local_addr()?;
    let servindo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = servindo.run().await;
    });
    Ok((endereco, daemon))
}

async fn conectar(endereco: SocketAddr, semente: u8, esperada: Option<Esperada>) -> Result<Enlace> {
    let enlace = tokio::time::timeout(
        PRAZO,
        Enlace::conectar(
            Destino {
                servidor: endereco,
                nome_tls: "localhost".into(),
                chave_do_pin: endereco.to_string(),
                apelido: format!("p{semente}"),
                segredo: None,
                o_pino_prova_o_servidor: esperada.is_none(),
                esperada,
                aceito: None,
            },
            SigningKey::from_bytes(&[semente; 32]),
            Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
        ),
    )
    .await
    .context("o aperto de mão não terminou")??;
    let sala = enlace.sessao().voice_rooms[0].id;
    enlace.entrar_na_voice_room(sala, None).await?;
    Ok(enlace)
}

/// O que as tarefas de cada pessoa anotam.
#[derive(Default)]
struct Olhos {
    pela_nuvem: AtomicBool,
    quedas_da_nuvem: AtomicU64,
    // quem transmite
    orcamento_bps: AtomicU32,
    quer_chave: AtomicBool,
    parada: AtomicBool,
    pedidos_de_chave: AtomicU64,
    // quem assiste
    tela: Mutex<Option<ScreenId>>,
    quadros: Mutex<Vec<(u64, u64, u64, bool)>>,
}

enum Ordem {
    Compartilhar(seele_core::de_fora::QuadrosDeFora),
    Assistir(ScreenId),
    Sair(tokio::sync::oneshot::Sender<()>),
}

/// A tarefa que lê os avisos de uma pessoa e executa as ordens.
fn pilotar(mut enlace: Enlace, olhos: Arc<Olhos>) -> mpsc::UnboundedSender<Ordem> {
    let (ordens, mut chegam) = mpsc::unbounded_channel::<Ordem>();
    tokio::spawn(async move {
        enum Vez {
            Aviso(Aviso),
            Ordem(Option<Ordem>),
        }
        loop {
            let vez = tokio::select! {
                aviso = enlace.proximo() => Vez::Aviso(aviso),
                ordem = chegam.recv() => Vez::Ordem(ordem),
            };
            match vez {
                Vez::Aviso(aviso) => anotar(&olhos, &aviso),
                Vez::Ordem(Some(Ordem::Compartilhar(quadros))) => {
                    let _ = enlace
                        .compartilhar_tela(PedidoDeTela::DeFora(quadros), LimitesDeTela::default())
                        .await;
                }
                Vez::Ordem(Some(Ordem::Assistir(tela))) => {
                    let _ = enlace.assistir(tela, true).await;
                }
                Vez::Ordem(Some(Ordem::Sair(pronto))) => {
                    let _ = tokio::time::timeout(Duration::from_secs(5), enlace.sair()).await;
                    let _ = pronto.send(());
                    return;
                }
                Vez::Ordem(None) => return,
            }
        }
    });
    ordens
}

fn anotar(olhos: &Olhos, aviso: &Aviso) {
    match aviso {
        Aviso::PelaNuvem(ligada) => {
            let antes = olhos.pela_nuvem.swap(*ligada, Ordering::SeqCst);
            if antes && !*ligada {
                olhos.quedas_da_nuvem.fetch_add(1, Ordering::SeqCst);
            }
        }
        Aviso::Camera { sinal, .. } => match sinal {
            SinalParaFora::Chave => {
                olhos.quer_chave.store(true, Ordering::SeqCst);
                olhos.pedidos_de_chave.fetch_add(1, Ordering::SeqCst);
            }
            SinalParaFora::Banda { bps } => {
                olhos.orcamento_bps.store(*bps, Ordering::SeqCst);
                olhos.parada.store(false, Ordering::SeqCst);
            }
            SinalParaFora::Parou(_) => olhos.parada.store(true, Ordering::SeqCst),
        },
        Aviso::Mensagem(m) => {
            if let ServerMessage::ScreenShareStarted { screen, .. } = m.as_ref() {
                *olhos.tela.lock().unwrap() = Some(*screen);
            }
        }
        Aviso::TelaQuadro { chave, bytes, .. } => {
            let chegou = agora_ns();
            if let Some((numero, capturado)) = ler_quadro(bytes) {
                olhos
                    .quadros
                    .lock()
                    .unwrap()
                    .push((chegou, numero, capturado, *chave));
            }
        }
        _ => {}
    }
}

/// Cabeçalho do quadro de mentira: o início, o tipo da NAL, o número e o
/// instante em hexadecimal (sem zeros: nada vira começo de NAL).
const CABECALHO: usize = 5 + 32;

fn quadro_de_mentira(chave: bool, numero: u64, capturado: u64, tamanho: usize) -> Vec<u8> {
    let tamanho = tamanho.max(CABECALHO);
    let mut bytes = Vec::with_capacity(tamanho);
    bytes.extend_from_slice(&[0, 0, 0, 1, if chave { 0x65 } else { 0x41 }]);
    bytes.extend_from_slice(format!("{numero:016x}{capturado:016x}").as_bytes());
    bytes.extend((CABECALHO..tamanho).map(|i| (i % 251) as u8 | 0x80));
    bytes
}

fn ler_quadro(bytes: &[u8]) -> Option<(u64, u64)> {
    let inicio = bytes.windows(3).position(|j| j == [0, 0, 1])?;
    let hex = |de: usize| {
        bytes
            .get(inicio + 4 + de..inicio + 20 + de)
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|t| u64::from_str_radix(t, 16).ok())
    };
    Some((hex(0)?, hex(16)?))
}

/// O codificador de mentira, obediente ao teto (ver o topo).
fn codificar(entrada: EntradaDeFora, olhos: Arc<Olhos>, contados: Arc<Contagem>) {
    tokio::spawn(async move {
        let mut tique =
            tokio::time::interval(Duration::from_nanos(1_000_000_000 / QUADROS_POR_SEGUNDO));
        let mut numero = 0_u64;
        let mut pular = 0_u32;
        let mut primeiro = true;
        loop {
            tique.tick().await;
            if olhos.parada.load(Ordering::SeqCst) {
                continue;
            }
            if pular > 0 {
                pular -= 1;
                continue;
            }
            let orcamento = match olhos.orcamento_bps.load(Ordering::SeqCst) {
                0 => 2_000_000.0,
                bps => f64::from(bps),
            };
            let delta = ((FRACAO_DO_TETO * orcamento / 8.0 / QUADROS_POR_SEGUNDO as f64) as usize)
                .clamp(1_000, DELTA_MAXIMO);
            let chave = olhos.quer_chave.swap(false, Ordering::SeqCst) || primeiro;
            let tamanho = if chave { delta * FATOR_DA_CHAVE } else { delta };
            let bytes = quadro_de_mentira(chave, numero, agora_ns(), tamanho);
            match entrada.quadro(chave, bytes) {
                Ok(_) => {
                    primeiro = false;
                    numero += 1;
                    contados.quadros.fetch_add(1, Ordering::Relaxed);
                    contados.bytes.fetch_add(tamanho as u64, Ordering::Relaxed);
                    if chave {
                        contados.chaves.fetch_add(1, Ordering::Relaxed);
                        pular = QUADROS_APOS_A_CHAVE;
                    }
                }
                Err(RecusaDeFora::Fechada) => return,
                Err(_) => {
                    contados.recusados.fetch_add(1, Ordering::Relaxed);
                    olhos.quer_chave.store(true, Ordering::SeqCst);
                }
            }
        }
    });
}

#[derive(Default)]
struct Contagem {
    quadros: AtomicU64,
    chaves: AtomicU64,
    recusados: AtomicU64,
    bytes: AtomicU64,
}

/// A voz de quem fala: um quadro a cada 20 ms, com o número e o instante.
fn falar(canal: seele_core::MediaChannel, ssrc: u32) {
    tokio::spawn(async move {
        let mut tique = tokio::time::interval(Duration::from_millis(20));
        for n in 0_u32.. {
            tique.tick().await;
            let mut opus = vec![0xFC];
            opus.extend_from_slice(&n.to_be_bytes());
            opus.extend_from_slice(&agora_ns().to_be_bytes());
            opus.extend_from_slice(&[0x55; 40]);
            let cabecalho = MediaHeader {
                ssrc,
                seq: n as u16,
                timestamp: n.wrapping_mul(960),
            };
            let mut saida = vec![0_u8; seele_proto::media::HEADER_LEN + opus.len()];
            let Ok(tamanho) = cabecalho.encode_datagram(&opus, &mut saida) else {
                continue;
            };
            saida.truncate(tamanho);
            if canal.send(saida).is_err() {
                return;
            }
        }
    });
}

type Ouvido = Arc<Mutex<Vec<(u64, u32, u64)>>>;

fn ouvir(canal: seele_core::MediaChannel, ssrc: u32) -> Ouvido {
    let ouvido: Ouvido = Arc::default();
    let anota = Arc::clone(&ouvido);
    tokio::spawn(async move {
        while let Ok(bytes) = canal.next().await {
            let chegou = agora_ns();
            let Ok((cabecalho, opus)) = MediaHeader::decode(&bytes) else {
                continue;
            };
            if cabecalho.ssrc != ssrc || opus.len() < 13 || opus[0] != 0xFC {
                continue;
            }
            let n = u32::from_be_bytes(opus[1..5].try_into().unwrap());
            let t = u64::from_be_bytes(opus[5..13].try_into().unwrap());
            anota.lock().unwrap().push((chegou, n, t));
        }
    });
    ouvido
}

// ---------------------------------------------------------------------------
// Uma rodada
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caminho {
    Hoje,
    Nuvem,
}

impl Caminho {
    const fn nome(self) -> &'static str {
        match self {
            Self::Hoje => "hoje (anfitrião)",
            Self::Nuvem => "nuvem (Cloudflare)",
        }
    }
}

#[derive(Debug, Default, Clone)]
struct Medida {
    gerados: u64,
    exibidos: u64,
    atrasos_ms: Vec<f64>,
    travadas: u64,
    parado_ms: f64,
    voz_mandada: u64,
    voz_chegada: u64,
    atrasos_da_voz_ms: Vec<f64>,
    chaves: u64,
    pedidos: u64,
    recusados: u64,
    kbps_de_quem_transmite: f64,
    kbps_de_quem_assiste: f64,
    orcamento_kbps: Vec<f64>,
    /// Do começo da transmissão à primeira chave em quem assiste (o tempo de
    /// abrir), e do pedido para assistir até ela.
    aberturas_ms: Vec<f64>,
    abertura_desde_o_pedido_ms: Vec<f64>,
    quedas: u64,
    perdidos: u64,
    datagramas: u64,
    rodadas: u64,
    falhas: Vec<String>,
}

struct Opcoes {
    caminhos: Vec<Caminho>,
    perdas: Vec<Modelo>,
    rodadas: u64,
    segundos: u64,
    aquecimento: u64,
    semente: u64,
    /// A espera entre quem assiste ver a transmissão começar e pedir para
    /// assistir (1500 ms na onda 3; 0 para o tempo de abrir da N13).
    folga_ms: u64,
}

async fn rodada(
    caminho: Caminho,
    modelo: Modelo,
    semente: u64,
    op: &Opcoes,
    intermediario: &Intermediario,
    base: &Url,
) -> Result<Medida> {
    let perda = Perda {
        modelo,
        ligada: Arc::new(AtomicBool::new(false)),
        semente,
    };
    let fluxos_de_casa: Fluxos = Arc::default();
    let fluxos_da_nuvem: Fluxos = Arc::default();
    intermediario
        .rodada(perda.clone(), Arc::clone(&fluxos_da_nuvem))
        .await;
    let (endereco, daemon) = servidor((caminho == Caminho::Nuvem).then(|| base.clone())).await?;
    // Cada pessoa disca o seu repasse, na frente de quem hospeda.
    let casa_a = repasse(
        endereco,
        Perda {
            semente: semente ^ 0xA,
            ..perda.clone()
        },
        Arc::clone(&fluxos_de_casa),
    )
    .await?;
    let casa_b = repasse(
        endereco,
        Perda {
            semente: semente ^ 0xB,
            ..perda.clone()
        },
        Arc::clone(&fluxos_de_casa),
    )
    .await?;
    let a = conectar(casa_a, DONO, None).await?;
    let b = conectar(casa_b, QUEM_ASSISTE, None).await?;
    let ssrc = a.sessao().ssrc.get();
    let voz_de_a = a.media();
    let ouvido = ouvir(b.media(), ssrc);
    let olhos_a = Arc::new(Olhos::default());
    let olhos_b = Arc::new(Olhos::default());
    let ordens_a = pilotar(a, Arc::clone(&olhos_a));
    let ordens_b = pilotar(b, Arc::clone(&olhos_b));
    let fim = |ordens: mpsc::UnboundedSender<Ordem>| async move {
        let (pronto, espera) = tokio::sync::oneshot::channel();
        let _ = ordens.send(Ordem::Sair(pronto));
        let _ = tokio::time::timeout(Duration::from_secs(6), espera).await;
    };
    let resultado = async {
        if caminho == Caminho::Nuvem {
            let comeco = Instant::now();
            while !(olhos_a.pela_nuvem.load(Ordering::SeqCst)
                && olhos_b.pela_nuvem.load(Ordering::SeqCst))
            {
                if comeco.elapsed() > PRAZO {
                    bail!("a nuvem não ligou para os dois");
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            // A abertura que chega antes de a sessão do SFU existir se perde
            // (achado da medida): a transmissão começa um pouco depois.
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        falar(voz_de_a, ssrc);
        let (entrada, quadros) = seele_core::de_fora::canal_de_fora(1280, 720);
        let contagem = Arc::new(Contagem::default());
        let transmissao_comecou = Instant::now();
        ordens_a.send(Ordem::Compartilhar(quadros)).ok();
        codificar(entrada, Arc::clone(&olhos_a), Arc::clone(&contagem));
        let comeco = Instant::now();
        let tela = loop {
            if let Some(tela) = *olhos_b.tela.lock().unwrap() {
                break tela;
            }
            if comeco.elapsed() > PRAZO {
                bail!("quem assiste não viu a transmissão começar");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        // A folga da onda 3 (`--folga-ms`): pela nuvem, a publicação da tela
        // volta depois do aviso.
        tokio::time::sleep(Duration::from_millis(op.folga_ms)).await;
        ordens_b.send(Ordem::Assistir(tela)).ok();
        let comeco = Instant::now();
        while !olhos_b.quadros.lock().unwrap().iter().any(|q| q.3) {
            if comeco.elapsed() > PRAZO {
                bail!("a primeira chave não chegou a quem assiste");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let abertura_ms = transmissao_comecou.elapsed().as_secs_f64() * 1000.0;
        let abertura_desde_o_pedido_ms = comeco.elapsed().as_secs_f64() * 1000.0;
        tokio::time::sleep(Duration::from_secs(op.aquecimento)).await;
        if caminho == Caminho::Nuvem
            && !(olhos_a.pela_nuvem.load(Ordering::SeqCst)
                && olhos_b.pela_nuvem.load(Ordering::SeqCst))
        {
            bail!("a nuvem caiu no aquecimento");
        }
        // A janela.
        let quedas_antes = olhos_a.quedas_da_nuvem.load(Ordering::SeqCst)
            + olhos_b.quedas_da_nuvem.load(Ordering::SeqCst);
        let pedidos_antes = olhos_a.pedidos_de_chave.load(Ordering::SeqCst);
        let chaves_antes = contagem.chaves.load(Ordering::Relaxed);
        let recusados_antes = contagem.recusados.load(Ordering::Relaxed);
        let ler_fluxos = |f: &Fluxos| -> HashMap<SocketAddr, [u64; 6]> {
            f.lock()
                .unwrap()
                .iter()
                .map(|(k, c)| (*k, c.ler()))
                .collect()
        };
        perda.ligada.store(true, Ordering::SeqCst);
        let t0 = agora_ns();
        let casa0 = ler_fluxos(&fluxos_de_casa);
        let nuvem0 = ler_fluxos(&fluxos_da_nuvem);
        let mut orcamentos = Vec::new();
        let janela = Duration::from_secs(op.segundos);
        let comeco = Instant::now();
        while comeco.elapsed() < janela {
            tokio::time::sleep(Duration::from_millis(250)).await;
            orcamentos.push(f64::from(olhos_a.orcamento_bps.load(Ordering::SeqCst)) / 1000.0);
        }
        let t1 = agora_ns();
        let casa1 = ler_fluxos(&fluxos_de_casa);
        let nuvem1 = ler_fluxos(&fluxos_da_nuvem);
        perda.ligada.store(false, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_secs(2)).await;
        let segundos = (t1 - t0) as f64 / 1e9;
        let delta =
            |a: &HashMap<SocketAddr, [u64; 6]>,
             b: &HashMap<SocketAddr, [u64; 6]>,
             k: &SocketAddr,
             i: usize| { b.get(k).map_or(0, |v| v[i]) - a.get(k).map_or(0, |v| v[i]) };
        // Os fluxos de casa: um por pessoa, pelo repasse que ela discou. A
        // origem do fluxo é a porta de quem discou; acha-se de quem é pelo
        // repasse, e não pela origem: quem sobe mais é quem transmite.
        let mut subidas: Vec<(u64, u64)> = Vec::new();
        for (fluxos0, fluxos1) in [(&casa0, &casa1), (&nuvem0, &nuvem1)] {
            let mut desse: Vec<(u64, u64)> = fluxos1
                .keys()
                .map(|k| (delta(fluxos0, fluxos1, k, 0), delta(fluxos0, fluxos1, k, 1)))
                .collect();
            desse.sort_by_key(|v| std::cmp::Reverse(v.0));
            // O que mais sobe é de quem transmite; o que mais desce, de quem assiste.
            let sobe = desse.first().map_or(0, |v| v.0);
            let desce = desse.iter().map(|v| v.1).max().unwrap_or(0);
            subidas.push((sobe, desce));
        }
        let mut perdidos = 0;
        let mut datagramas = 0;
        for (f0, f1) in [(&casa0, &casa1), (&nuvem0, &nuvem1)] {
            for k in f1.keys() {
                perdidos += delta(f0, f1, k, 2) + delta(f0, f1, k, 3);
                datagramas += delta(f0, f1, k, 4) + delta(f0, f1, k, 5);
            }
        }
        let sobe: u64 = subidas.iter().map(|v| v.0).sum();
        let desce: u64 = subidas.iter().map(|v| v.1).sum();
        // O decodificador de mentira, sobre o que chegou.
        let quadros = olhos_b.quadros.lock().unwrap().clone();
        let mut exibidos: Vec<(u64, u64)> = Vec::new();
        let mut ultimo: Option<u64> = None;
        for (chegou, numero, capturado, chave) in &quadros {
            let ok = *chave || ultimo.is_some_and(|u| u + 1 == *numero);
            if ok {
                ultimo = Some(*numero);
                exibidos.push((*chegou, *capturado));
            } else if ultimo.is_some_and(|u| *numero > u + 1) {
                ultimo = None;
            }
        }
        let na_janela: Vec<(u64, u64)> = exibidos
            .iter()
            .copied()
            .filter(|(c, _)| *c >= t0 && *c <= t1)
            .collect();
        let mut bordas = vec![t0];
        bordas.extend(na_janela.iter().map(|q| q.0));
        bordas.push(t1);
        let (mut travadas, mut parado) = (0_u64, 0_u64);
        for par in bordas.windows(2) {
            let intervalo = par[1].saturating_sub(par[0]);
            if intervalo > TRAVADA_ACIMA_DE {
                travadas += 1;
                parado += intervalo;
            }
        }
        let gerados = quadros.iter().filter(|q| q.2 >= t0 && q.2 <= t1).count() as u64;
        let ouvido = ouvido.lock().unwrap().clone();
        let mut numeros: Vec<u32> = ouvido
            .iter()
            .filter(|v| v.2 >= t0 && v.2 <= t1)
            .map(|v| v.1)
            .collect();
        numeros.sort_unstable();
        numeros.dedup();
        let voz_mandada = ((t1 - t0) / 20_000_000).max(1);
        Ok(Medida {
            gerados: gerados.max(na_janela.len() as u64),
            exibidos: na_janela.len() as u64,
            atrasos_ms: na_janela
                .iter()
                .map(|(c, k)| (c - k) as f64 / 1e6)
                .collect(),
            travadas,
            parado_ms: parado as f64 / 1e6,
            voz_mandada,
            voz_chegada: (numeros.len() as u64).min(voz_mandada),
            atrasos_da_voz_ms: ouvido
                .iter()
                .filter(|v| v.0 >= t0 && v.0 <= t1)
                .map(|v| (v.0 - v.2) as f64 / 1e6)
                .collect(),
            chaves: contagem.chaves.load(Ordering::Relaxed) - chaves_antes,
            pedidos: olhos_a.pedidos_de_chave.load(Ordering::SeqCst) - pedidos_antes,
            recusados: contagem.recusados.load(Ordering::Relaxed) - recusados_antes,
            kbps_de_quem_transmite: sobe as f64 * 8.0 / 1000.0 / segundos,
            kbps_de_quem_assiste: desce as f64 * 8.0 / 1000.0 / segundos,
            orcamento_kbps: orcamentos,
            aberturas_ms: vec![abertura_ms],
            abertura_desde_o_pedido_ms: vec![abertura_desde_o_pedido_ms],
            quedas: olhos_a.quedas_da_nuvem.load(Ordering::SeqCst)
                + olhos_b.quedas_da_nuvem.load(Ordering::SeqCst)
                - quedas_antes,
            perdidos,
            datagramas,
            rodadas: 1,
            falhas: Vec::new(),
        })
    }
    .await;
    fim(ordens_a).await;
    fim(ordens_b).await;
    drop(daemon);
    tokio::time::sleep(Duration::from_millis(500)).await;
    resultado
}

fn mediana(v: &[f64]) -> f64 {
    percentil(v, 0.5)
}

fn percentil(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn somar(total: &mut Medida, m: Medida) {
    let n = total.rodadas as f64;
    total.gerados += m.gerados;
    total.exibidos += m.exibidos;
    total.atrasos_ms.extend(m.atrasos_ms);
    total.travadas += m.travadas;
    total.parado_ms += m.parado_ms;
    total.voz_mandada += m.voz_mandada;
    total.voz_chegada += m.voz_chegada;
    total.atrasos_da_voz_ms.extend(m.atrasos_da_voz_ms);
    total.chaves += m.chaves;
    total.pedidos += m.pedidos;
    total.recusados += m.recusados;
    total.kbps_de_quem_transmite =
        (total.kbps_de_quem_transmite * n + m.kbps_de_quem_transmite) / (n + 1.0);
    total.kbps_de_quem_assiste =
        (total.kbps_de_quem_assiste * n + m.kbps_de_quem_assiste) / (n + 1.0);
    total.orcamento_kbps.extend(m.orcamento_kbps);
    total.aberturas_ms.extend(m.aberturas_ms);
    total
        .abertura_desde_o_pedido_ms
        .extend(m.abertura_desde_o_pedido_ms);
    total.quedas += m.quedas;
    total.perdidos += m.perdidos;
    total.datagramas += m.datagramas;
    total.rodadas += 1;
}

fn linha(caminho: Caminho, modelo: Modelo, m: &Medida) -> String {
    format!(
        "| {} | {} | {} | {}/{} | {:.1} | {:.1} | {} | {:.0} | {:.1}% | {:.1} | {:.1} | {} | {} | {} | {:.0} | {:.0} | {:.0} | {:.2}% | {} | {:.0} | {:.0} |",
        caminho.nome(),
        modelo.nome(),
        m.rodadas,
        m.exibidos,
        m.gerados,
        mediana(&m.atrasos_ms),
        percentil(&m.atrasos_ms, 0.95),
        m.travadas,
        m.parado_ms,
        100.0 * (1.0 - m.voz_chegada as f64 / m.voz_mandada.max(1) as f64),
        mediana(&m.atrasos_da_voz_ms),
        percentil(&m.atrasos_da_voz_ms, 0.95),
        m.chaves,
        m.pedidos,
        m.recusados,
        m.kbps_de_quem_transmite,
        m.kbps_de_quem_assiste,
        mediana(&m.orcamento_kbps),
        100.0 * m.perdidos as f64 / m.datagramas.max(1) as f64,
        m.quedas,
        mediana(&m.aberturas_ms),
        mediana(&m.abertura_desde_o_pedido_ms),
    )
}

const CABECA: &str = "| caminho | perda | rodadas | exibidos/gerados | quadro mediana (ms) | quadro p95 (ms) | travadas | parado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos de chave | recusados | kbps de quem transmite | kbps de quem assiste | teto mediano (kbps) | datagramas perdidos | quedas da nuvem | abrir mediana (ms) | abrir desde o pedido (ms) |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|";

async fn medir(argumentos: &[String]) -> Result<()> {
    let mut op = Opcoes {
        caminhos: vec![Caminho::Hoje, Caminho::Nuvem],
        perdas: Vec::new(),
        rodadas: 5,
        segundos: 20,
        aquecimento: 3,
        semente: 20_261_203,
        folga_ms: 1500,
    };
    let mut perda = 0.03;
    let mut ruim_ms = 20.0;
    let mut nomes_das_perdas = vec!["aleatoria".to_owned(), "rajadas".to_owned()];
    let mut saida_json: Option<String> = None;
    let mut it = argumentos.iter();
    while let Some(nome) = it.next() {
        let mut valor = || it.next().cloned().expect("falta o valor da opção");
        match nome.as_str() {
            "--caminhos" => {
                op.caminhos = valor()
                    .split(',')
                    .map(|c| match c {
                        "hoje" => Caminho::Hoje,
                        "nuvem" => Caminho::Nuvem,
                        outro => panic!("caminho desconhecido: {outro}"),
                    })
                    .collect();
            }
            "--perdas" => nomes_das_perdas = valor().split(',').map(str::to_owned).collect(),
            "--perda" => perda = valor().parse()?,
            "--rajada-ms" => ruim_ms = valor().parse()?,
            "--rodadas" => op.rodadas = valor().parse()?,
            "--segundos" => op.segundos = valor().parse()?,
            "--aquecimento" => op.aquecimento = valor().parse()?,
            "--semente" => op.semente = valor().parse()?,
            "--folga-ms" => op.folga_ms = valor().parse()?,
            "--json" => saida_json = Some(valor()),
            outra => bail!("opção desconhecida: {outra}"),
        }
    }
    op.perdas = nomes_das_perdas
        .iter()
        .map(|n| match n.as_str() {
            "0" | "nenhuma" => Modelo::Nenhuma,
            "aleatoria" => Modelo::Aleatoria(perda),
            "rajadas" => Modelo::Rajadas {
                media: perda,
                ruim_ms,
            },
            outro => panic!("perda desconhecida: {outro}"),
        })
        .collect();
    let intermediario = Intermediario::novo();
    let base = intermediario.clone().servir().await?;
    let mut totais: Vec<((Caminho, Modelo), Medida)> = Vec::new();
    let mut json = Vec::new();
    for modelo in &op.perdas {
        for r in 0..op.rodadas {
            for caminho in &op.caminhos {
                let semente = op.semente + r * 7919;
                let comeco = Instant::now();
                let medida = rodada(*caminho, *modelo, semente, &op, &intermediario, &base).await;
                let indice = match totais.iter().position(|(k, _)| *k == (*caminho, *modelo)) {
                    Some(i) => i,
                    None => {
                        totais.push(((*caminho, *modelo), Medida::default()));
                        totais.len() - 1
                    }
                };
                match medida {
                    Ok(m) => {
                        eprintln!(
                            "rodada {} {} {}: {} travadas, {:.0} ms parados, quadro {:.1} ms, voz {:.1} ms, {:.0}/{:.0} kbps, teto {:.0} kbps, abriu em {:.0} ms ({:.0} desde o pedido), quedas {} ({} s)",
                            r + 1,
                            caminho.nome(),
                            modelo.nome(),
                            m.travadas,
                            m.parado_ms,
                            mediana(&m.atrasos_ms),
                            mediana(&m.atrasos_da_voz_ms),
                            m.kbps_de_quem_transmite,
                            m.kbps_de_quem_assiste,
                            mediana(&m.orcamento_kbps),
                            mediana(&m.aberturas_ms),
                            mediana(&m.abertura_desde_o_pedido_ms),
                            m.quedas,
                            comeco.elapsed().as_secs()
                        );
                        json.push(serde_json::json!({
                            "caminho": caminho.nome(), "perda": modelo.nome(), "rodada": r + 1,
                            "travadas": m.travadas, "parado_ms": m.parado_ms,
                            "quadro_mediana_ms": mediana(&m.atrasos_ms), "voz_mediana_ms": mediana(&m.atrasos_da_voz_ms),
                            "exibidos": m.exibidos, "gerados": m.gerados, "chaves": m.chaves, "pedidos": m.pedidos,
                            "kbps_transmite": m.kbps_de_quem_transmite, "kbps_assiste": m.kbps_de_quem_assiste,
                            "teto_mediano_kbps": mediana(&m.orcamento_kbps), "quedas": m.quedas,
                            "abrir_ms": mediana(&m.aberturas_ms), "abrir_desde_o_pedido_ms": mediana(&m.abertura_desde_o_pedido_ms),
                            "perdidos": m.perdidos, "datagramas": m.datagramas,
                        }));
                        somar(&mut totais[indice].1, m);
                    }
                    Err(erro) => {
                        eprintln!(
                            "rodada {} {} {}: FALHOU: {erro:#}",
                            r + 1,
                            caminho.nome(),
                            modelo.nome()
                        );
                        json.push(serde_json::json!({"caminho": caminho.nome(), "perda": modelo.nome(), "rodada": r + 1, "falha": format!("{erro:#}")}));
                        totais[indice].1.falhas.push(format!("{erro:#}"));
                    }
                }
                if let Some(arquivo) = &saida_json {
                    std::fs::write(arquivo, serde_json::to_vec_pretty(&json)?)?;
                }
            }
        }
    }
    println!("\n{CABECA}");
    for ((caminho, modelo), m) in &totais {
        println!("{}", linha(*caminho, *modelo, m));
    }
    for ((caminho, modelo), m) in &totais {
        if !m.falhas.is_empty() {
            println!(
                "\nfalhas de {} {}: {:?}",
                caminho.nome(),
                modelo.nome(),
                m.falhas
            );
        }
    }
    println!("\nchamadas à API (as últimas 12):");
    for chamada in intermediario.chamadas.lock().unwrap().iter().rev().take(12) {
        println!("  {chamada}");
    }
    let _ = std::fs::remove_file(arquivo_da_nuvem()?);
    Ok(())
}

// ---------------------------------------------------------------------------
// assinatura: o not_found_track_error prende a sessão?
// ---------------------------------------------------------------------------

struct Api {
    http: reqwest::Client,
    app: String,
    segredo: String,
}

impl Api {
    fn nova() -> Result<Self> {
        let (app, segredo) = credencial()?;
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(25))
                .build()?,
            app,
            segredo,
        })
    }

    async fn chamar(
        &self,
        metodo: reqwest::Method,
        caminho: &str,
        corpo: Option<serde_json::Value>,
    ) -> (u16, serde_json::Value, u128) {
        let comeco = Instant::now();
        let mut pedido = self
            .http
            .request(
                metodo,
                format!("{CLOUDFLARE}/v1/apps/{}/{caminho}", self.app),
            )
            .bearer_auth(&self.segredo);
        if let Some(corpo) = corpo {
            pedido = pedido.json(&corpo);
        }
        match pedido.send().await {
            Ok(resposta) => {
                let status = resposta.status().as_u16();
                let json = resposta.json().await.unwrap_or(serde_json::Value::Null);
                (status, json, comeco.elapsed().as_millis())
            }
            Err(erro) => (
                0,
                serde_json::json!({ "erro": erro.to_string() }),
                comeco.elapsed().as_millis(),
            ),
        }
    }
}

/// A resposta sem o SDP (só se veio, o tipo e o tamanho) nem ids.
fn resumo(json: &serde_json::Value) -> serde_json::Value {
    let mut copia = json.clone();
    fn limpar(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(mapa) => {
                for (chave, filho) in mapa.iter_mut() {
                    if chave == "sdp" {
                        let n = filho.as_str().map_or(0, str::len);
                        *filho = serde_json::Value::String(format!("<{n} bytes>"));
                    } else if chave == "sessionId" || chave == "trackName" {
                        *filho = serde_json::Value::String("<id>".into());
                    } else {
                        limpar(filho);
                    }
                }
            }
            serde_json::Value::Array(lista) => lista.iter_mut().for_each(limpar),
            _ => {}
        }
    }
    limpar(&mut copia);
    copia
}

struct Ponta {
    remetente: seele_enlace::nuvem::RemetenteDaNuvem,
    sessao: String,
    /// Os quadros que chegaram (a conexão é lida o tempo todo, numa tarefa).
    quadros: Arc<AtomicU64>,
    caiu: Arc<AtomicBool>,
}

impl Ponta {
    fn remetente(&self) -> seele_enlace::nuvem::RemetenteDaNuvem {
        self.remetente.clone()
    }
}

/// Uma sessão aberta como o produto abre: só o canal de dados, e ligada. A
/// conexão é lida o tempo todo, como o produto lê.
async fn abrir(api: &Api) -> Result<Ponta> {
    let mut conexao = seele_enlace::nuvem::ConexaoDaNuvem::abrir().await?;
    let remetente = conexao.remetente();
    let quadros = Arc::new(AtomicU64::new(0));
    let caiu = Arc::new(AtomicBool::new(false));
    let (q, c) = (Arc::clone(&quadros), Arc::clone(&caiu));
    tokio::spawn(async move {
        while let Some(evento) = conexao.receber().await {
            match evento {
                seele_enlace::nuvem::EventoDaNuvem::Quadro { .. } => {
                    q.fetch_add(1, Ordering::Relaxed);
                }
                seele_enlace::nuvem::EventoDaNuvem::Caiu => c.store(true, Ordering::Relaxed),
                _ => {}
            }
        }
        c.store(true, Ordering::Relaxed);
    });
    let oferta = remetente.abrir().await?;
    let (status, json, _) = api
        .chamar(
            reqwest::Method::POST,
            "sessions/new",
            Some(serde_json::json!({"sessionDescription": {"type": "offer", "sdp": oferta}})),
        )
        .await;
    if status != 201 && status != 200 {
        bail!("sessions/new: {status} {}", resumo(&json));
    }
    let sessao = json["sessionId"]
        .as_str()
        .context("sem sessionId")?
        .to_owned();
    remetente
        .aceitar_resposta(
            json["sessionDescription"]["sdp"]
                .as_str()
                .context("sem sdp")?,
        )
        .await?;
    let comeco = Instant::now();
    while !remetente.ligada() {
        if comeco.elapsed() > Duration::from_secs(10) {
            bail!("a sessão não ligou");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(Ponta {
        remetente,
        sessao,
        quadros,
        caiu,
    })
}

/// Publica a voz na `ponta`; devolve o nome da faixa e o mid.
async fn publicar_voz(api: &Api, ponta: &Ponta) -> Result<(String, String)> {
    let remetente = ponta.remetente();
    let oferta = remetente.oferecer(&[seele_enlace::Trilha::Som]).await?;
    let nome = seele_core::nuvem::api::nome_de_faixa();
    let mid = oferta.mids[0].clone();
    let (status, json, _) = api
        .chamar(
            reqwest::Method::POST,
            &format!("sessions/{}/tracks/new", ponta.sessao),
            Some(serde_json::json!({
                "sessionDescription": {"type": "offer", "sdp": oferta.sdp},
                "tracks": [{"location": "local", "mid": mid, "trackName": nome}],
            })),
        )
        .await;
    println!("  publicar a voz: {status} {}", resumo(&json));
    remetente
        .aceitar_resposta(
            json["sessionDescription"]["sdp"]
                .as_str()
                .context("sem sdp na publicação")?,
        )
        .await?;
    Ok((nome, mid))
}

fn mandar_voz(
    remetente: seele_enlace::nuvem::RemetenteDaNuvem,
    mid: String,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tique = tokio::time::interval(Duration::from_millis(20));
        for n in 0_u64.. {
            tique.tick().await;
            let quadro: Arc<[u8]> = Arc::from(vec![0xFC_u8, 1, 2, 3, 4, 5, 6, 7].as_slice());
            if remetente.mandar(&mid, n * 960, quadro).is_err() && remetente.acabou() {
                return;
            }
        }
    })
}

async fn assinar(api: &Api, ponta: &Ponta, de: &str, nome: &str) -> (u16, serde_json::Value, u128) {
    api.chamar(
        reqwest::Method::POST,
        &format!("sessions/{}/tracks/new", ponta.sessao),
        Some(serde_json::json!({"tracks": [{"location": "remote", "sessionId": de, "trackName": nome}]})),
    )
    .await
}

/// Responde a oferta de uma assinatura e conta os quadros que chegam por 2 s.
async fn responder_e_contar(
    api: &Api,
    ponta: &Ponta,
    json: &serde_json::Value,
    desfazendo: bool,
) -> Result<u64> {
    let oferta = json["sessionDescription"]["sdp"]
        .as_str()
        .context("a assinatura não trouxe oferta")?;
    let remetente = ponta.remetente();
    let resposta = if desfazendo {
        remetente.responder_desfazendo(oferta).await?.0
    } else {
        remetente.responder(oferta).await?
    };
    let (status, json, _) = api
        .chamar(
            reqwest::Method::PUT,
            &format!("sessions/{}/renegotiate", ponta.sessao),
            Some(serde_json::json!({"sessionDescription": {"type": "answer", "sdp": resposta}})),
        )
        .await;
    println!("    renegotiate: {status} {}", resumo(&json));
    let antes = ponta.quadros.load(Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let quadros = ponta.quadros.load(Ordering::Relaxed) - antes;
    Ok(quadros)
}

/// As faixas de um pedido à API, `onde:nome` (o registro das chamadas).
fn faixas_do_pedido(corpo: &[u8]) -> String {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(corpo) else {
        return String::new();
    };
    json["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            format!(
                "{}:{}",
                f["location"].as_str().unwrap_or("?"),
                f["trackName"].as_str().unwrap_or("?")
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Os erros de uma resposta da API, e se ela pede renegociação (o registro
/// das chamadas: é onde aparecem o `empty_track_error` e a espera dele).
fn erros_da_resposta(resposta: &[u8]) -> String {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(resposta) else {
        return String::new();
    };
    let mut erros = String::new();
    if let Some(codigo) = json["errorCode"].as_str() {
        erros.push_str(&format!(" erro={codigo}"));
    }
    for faixa in json["tracks"].as_array().into_iter().flatten() {
        if let Some(codigo) = faixa["errorCode"].as_str() {
            erros.push_str(&format!(" faixa:{codigo}"));
        }
    }
    if json["requiresImmediateRenegotiation"].as_bool() == Some(true) {
        erros.push_str(" renegociar");
    }
    erros
}

/// **O tempo de abrir** (N13): quanto a Cloudflare leva para responder uma
/// assinatura conforme o momento em que quem publica começa a mandar. `espera`
/// é de quando a mídia começa até a assinatura sair (negativa: a assinatura
/// sai antes). Com `paciencia`, o pedido desiste nesse prazo e tenta de novo
/// numa sessão nova, como uma sonda curta.
async fn uma_abertura(api: &Api, espera_ms: i64, paciencia: Option<Duration>) -> Result<String> {
    let p = abrir(api).await?;
    let (nome, mid) = publicar_voz(api, &p).await?;
    let comeco = Instant::now();
    let voz = if espera_ms <= 0 {
        let remetente = p.remetente();
        let mid = mid.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis((-espera_ms) as u64)).await;
            mandar_voz(remetente, mid).await.ok();
        })
    } else {
        let voz = mandar_voz(p.remetente(), mid.clone());
        tokio::time::sleep(Duration::from_millis(espera_ms as u64)).await;
        voz
    };
    let assinou = Instant::now();
    let mut tentativas = Vec::new();
    let resultado = loop {
        // Como a sonda do servidor: uma sessão sem conexão, só para assinar.
        let (st, js, _) = api
            .chamar(reqwest::Method::POST, "sessions/new", None)
            .await;
        let Some(sonda) = js["sessionId"].as_str().map(str::to_owned) else {
            bail!("sessions/new da sonda: {st} {}", resumo(&js));
        };
        let caminho = format!("sessions/{sonda}/tracks/new");
        let pedido = api.chamar(
            reqwest::Method::POST,
            &caminho,
            Some(serde_json::json!({"tracks": [{"location": "remote", "sessionId": p.sessao, "trackName": nome}]})),
        );
        let (status, json, ms) = match paciencia {
            Some(prazo) => match tokio::time::timeout(prazo, pedido).await {
                Ok(r) => r,
                Err(_) => (0, serde_json::json!({"desistiu": true}), prazo.as_millis()),
            },
            None => pedido.await,
        };
        let erro = json["tracks"][0]["errorCode"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        tentativas.push(format!(
            "{status}{} {ms} ms",
            if erro.is_empty() {
                String::new()
            } else {
                format!(" {erro}")
            }
        ));
        if status == 200 && erro.is_empty() || assinou.elapsed() > Duration::from_secs(20) {
            break status;
        }
    };
    voz.abort();
    p.remetente().fechar();
    Ok(format!(
        "espera {espera_ms:>5} ms, paciência {:>5}: {} em {} ms desde a assinatura ({} ms desde a publicação); tentativas: {}",
        paciencia.map_or("—".to_owned(), |p| format!("{} ms", p.as_millis())),
        if resultado == 200 { "assinou" } else { "NÃO assinou" },
        assinou.elapsed().as_millis(),
        comeco.elapsed().as_millis(),
        tentativas.join(", ")
    ))
}

async fn abertura(argumentos: &[String]) -> Result<()> {
    let api = Api::nova()?;
    let vezes: usize = argumentos.first().map_or(Ok(3), |v| v.parse())?;
    let casos: [(i64, Option<Duration>); 6] = [
        (-100, None),
        (0, None),
        (300, None),
        (1000, None),
        (-100, Some(Duration::from_millis(1000))),
        (-100, Some(Duration::from_millis(500))),
    ];
    for (espera, paciencia) in casos {
        for _ in 0..vezes {
            match uma_abertura(&api, espera, paciencia).await {
                Ok(linha) => println!("{linha}"),
                Err(erro) => println!("espera {espera} ms: FALHOU: {erro}"),
            }
        }
    }
    Ok(())
}

async fn assinatura() -> Result<()> {
    let api = Api::nova()?;
    println!("== quem publica: uma sessão que publica a voz e manda");
    let p = abrir(&api).await?;
    let (nome, mid) = publicar_voz(&api, &p).await?;
    let _voz = mandar_voz(p.remetente(), mid);
    tokio::time::sleep(Duration::from_secs(2)).await;

    for (rotulo, de, faixa) in [
        (
            "uma faixa que não existe, de uma sessão que existe",
            p.sessao.clone(),
            "naoexiste0123456789abcdef0123456".to_owned(),
        ),
        (
            "uma faixa de uma sessão que não existe",
            "0123456789abcdef0123456789abcdef".to_owned(),
            nome.clone(),
        ),
    ] {
        println!("\n== {rotulo}");
        let s = abrir(&api).await?;
        let (status, json, ms) = assinar(&api, &s, &de, &faixa).await;
        println!("  1. assinar: {status} em {ms} ms {}", resumo(&json));
        let veio_oferta = json["sessionDescription"]["sdp"].is_string();
        let (st, js, _) = api
            .chamar(
                reqwest::Method::GET,
                &format!("sessions/{}", s.sessao),
                None,
            )
            .await;
        println!(
            "     o GET logo depois: {st} {}; a conexão caiu? {}",
            resumo(&js),
            s.caiu.load(Ordering::Relaxed)
        );
        let (status2, json2, ms2) = assinar(&api, &s, &p.sessao, &nome).await;
        println!(
            "  2. na mesma sessão, a faixa que existe: {status2} em {ms2} ms {}",
            resumo(&json2)
        );
        if json2["sessionDescription"]["sdp"].is_string() {
            let quadros = responder_e_contar(&api, &s, &json2, false).await?;
            println!("     quadros da voz que chegaram em 2 s: {quadros}");
        } else if veio_oferta {
            let (st, js, _) = api
                .chamar(
                    reqwest::Method::GET,
                    &format!("sessions/{}", s.sessao),
                    None,
                )
                .await;
            println!(
                "     o GET depois do 406: {st} {}; a conexão caiu? {}",
                resumo(&js),
                s.caiu.load(Ordering::Relaxed)
            );
            println!("  3. a assinatura recusada trouxe oferta: respondê-la, e tentar de novo");
            let oferta = json["sessionDescription"]["sdp"]
                .as_str()
                .unwrap_or_default();
            let linhas: Vec<&str> = oferta
                .lines()
                .filter(|l| {
                    l.starts_with("m=")
                        || l.starts_with("a=mid")
                        || l.starts_with("a=ice-ufrag")
                        || l.starts_with("a=group")
                        || l.starts_with("a=inactive")
                        || l.starts_with("a=sendonly")
                        || l.starts_with("a=recvonly")
                })
                .collect();
            println!("     a oferta da recusa: {linhas:?}");
            let quadros = responder_e_contar(&api, &s, &json, false)
                .await
                .unwrap_or(0);
            println!(
                "     quadros depois de responder a recusada: {quadros}; a conexão caiu? {}",
                s.caiu.load(Ordering::Relaxed)
            );
            let (status3, json3, ms3) = assinar(&api, &s, &p.sessao, &nome).await;
            println!(
                "  4. de novo, a que existe: {status3} em {ms3} ms {}",
                resumo(&json3)
            );
            if json3["sessionDescription"]["sdp"].is_string() {
                let quadros = responder_e_contar(&api, &s, &json3, false).await?;
                println!("     quadros da voz que chegaram em 2 s: {quadros}");
            }
        }
        let (status, json, _) = api
            .chamar(
                reqwest::Method::GET,
                &format!("sessions/{}", s.sessao),
                None,
            )
            .await;
        println!("  o GET da sessão: {status} {}", resumo(&json));
    }

    for espera in [0_u64, 3] {
        println!("\n== not_found_track_error, e a oferta dela respondida logo (depois de {espera} s), sem outra chamada antes");
        let s = abrir(&api).await?;
        let (status, json, ms) =
            assinar(&api, &s, &p.sessao, "naoexiste0123456789abcdef0123456").await;
        println!(
            "  1. assinar: {status} em {ms} ms (erro: {})",
            json["tracks"][0]["errorCode"]
        );
        tokio::time::sleep(Duration::from_secs(espera)).await;
        if espera > 0 {
            let (st, js, _) = api
                .chamar(
                    reqwest::Method::GET,
                    &format!("sessions/{}", s.sessao),
                    None,
                )
                .await;
            println!("     o GET antes de responder: {st} {}", resumo(&js));
        }
        match responder_e_contar(&api, &s, &json, false).await {
            Ok(_) => {}
            Err(erro) => println!("     responder: FALHOU: {erro}"),
        }
        let (st, js, _) = api
            .chamar(
                reqwest::Method::GET,
                &format!("sessions/{}", s.sessao),
                None,
            )
            .await;
        println!("     o GET depois de responder: {st} {}", resumo(&js));
        let (status2, json2, ms2) = assinar(&api, &s, &p.sessao, &nome).await;
        println!(
            "  2. na mesma sessão, a faixa que existe: {status2} em {ms2} ms {}",
            resumo(&json2)
        );
        if json2["sessionDescription"]["sdp"].is_string() {
            let quadros = responder_e_contar(&api, &s, &json2, false).await?;
            println!("     quadros da voz que chegaram em 2 s: {quadros}");
        }
    }

    println!("\n== empty_track_error: quem publica e ainda não mandou");
    let q = abrir(&api).await?;
    let (nome_q, mid_q) = publicar_voz(&api, &q).await?;
    let s = abrir(&api).await?;
    let (status, json, ms) = assinar(&api, &s, &q.sessao, &nome_q).await;
    println!("  1. assinar a muda: {status} em {ms} ms {}", resumo(&json));
    let _voz_q = mandar_voz(q.remetente(), mid_q);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (status2, json2, ms2) = assinar(&api, &s, &q.sessao, &nome_q).await;
    println!(
        "  2. na mesma sessão, depois de ela mandar: {status2} em {ms2} ms {}",
        resumo(&json2)
    );
    if json2["sessionDescription"]["sdp"].is_string() {
        let quadros = responder_e_contar(&api, &s, &json2, false).await?;
        println!("     quadros da voz que chegaram em 2 s: {quadros}");
    }

    println!("\n== a colisão no str0m: oferta própria pendente, e a assinatura da nuvem por cima");
    let c = abrir(&api).await?;
    let remetente = c.remetente();
    let pendente = remetente.oferecer(&[seele_enlace::Trilha::Som]).await?;
    println!(
        "  a oferta própria (a voz) fica pendente, mid {:?}",
        pendente.mids
    );
    let (status, json, ms) = assinar(&api, &c, &p.sessao, &nome).await;
    println!(
        "  1. a nuvem assina por cima: {status} em {ms} ms {}",
        resumo(&json)
    );
    let mids_da_oferta: Vec<String> = json["sessionDescription"]["sdp"]
        .as_str()
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("a=mid:").map(str::to_owned))
        .collect();
    println!("     os mid da oferta da nuvem: {mids_da_oferta:?}");
    match responder_e_contar(&api, &c, &json, true).await {
        Ok(quadros) => println!("  2. responder desfazendo: ok; quadros da voz em 2 s: {quadros}"),
        Err(erro) => println!("  2. responder desfazendo: FALHOU: {erro}"),
    }
    match publicar_voz(&api, &c).await {
        Ok((_, mid)) => println!("  3. publicar de novo: ok (mid {mid})"),
        Err(erro) => println!("  3. publicar de novo: FALHOU: {erro:#}"),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// transmitir: o app transmite com o codificador do produto
// ---------------------------------------------------------------------------

fn padrao(n: u64) -> seele_video::codec::QuadroI420 {
    let (largura, altura) = (1280_usize, 720_usize);
    let passo = (n % 10_000) as usize;
    let mut luma = vec![0_u8; largura * altura];
    for linha in 0..altura {
        for coluna in 0..largura {
            let faixa = ((coluna + passo * 4) / 80) % 8;
            luma[linha * largura + coluna] = 40 + (faixa * 25) as u8;
        }
    }
    let topo = (passo * 6) % (altura - 120);
    let esquerda = (passo * 2) % (largura - 120);
    for linha in topo..topo + 120 {
        for coluna in esquerda..esquerda + 120 {
            luma[linha * largura + coluna] = 235;
        }
    }
    let (cl, ca) = (largura / 2, altura / 2);
    let mut u = vec![128_u8; cl * ca];
    let mut v = vec![128_u8; cl * ca];
    for linha in 0..ca {
        for coluna in 0..cl {
            let faixa = ((coluna * 2 + passo * 4) / 80) % 8;
            u[linha * cl + coluna] = 64 + (faixa * 16) as u8;
            v[linha * cl + coluna] = 192 - (faixa * 16) as u8;
        }
    }
    seele_video::codec::QuadroI420::novo(largura, altura, luma, u, v).expect("o padrão")
}

/// Os tipos das unidades NAL do quadro, em ordem (e se o início tinha 3 ou 4 bytes).
fn tipos_de_nal(bytes: &[u8]) -> Vec<String> {
    let mut tipos = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() && tipos.len() < 12 {
        if bytes[i..i + 3] == [0, 0, 1] {
            let quatro = i > 0 && bytes[i - 1] == 0;
            tipos.push(format!(
                "{}{}",
                bytes[i + 3] & 0x1F,
                if quatro { "" } else { "'" }
            ));
            i += 3;
        } else {
            i += 1;
        }
    }
    tipos
}

/// O `profile_idc` e os bytes de restrição do primeiro SPS do quadro.
fn perfil_do_sps(bytes: &[u8]) -> Option<(u8, u8, u8)> {
    let mut i = 0;
    while i + 4 < bytes.len() {
        if bytes[i..i + 3] == [0, 0, 1] && bytes[i + 3] & 0x1F == 7 {
            return Some((*bytes.get(i + 4)?, *bytes.get(i + 5)?, *bytes.get(i + 6)?));
        }
        i += 1;
    }
    None
}

async fn transmitir(argumentos: &[String]) -> Result<()> {
    let endereco: SocketAddr = argumentos
        .first()
        .context("o endereço do servidor")?
        .parse()?;
    let impressao = argumentos
        .get(1)
        .context("a impressão do servidor")?
        .clone();
    let mut qual = "openh264".to_owned();
    let mut segundos = 60_u64;
    let mut espera_ms = 0_u64;
    let mut it = argumentos.iter().skip(2);
    while let Some(nome) = it.next() {
        match nome.as_str() {
            "--codificador" => qual = it.next().cloned().context("--codificador")?,
            "--segundos" => segundos = it.next().context("--segundos")?.parse()?,
            "--espera-ms" => espera_ms = it.next().context("--espera-ms")?.parse()?,
            outra => bail!("opção desconhecida: {outra}"),
        }
    }
    let config = seele_video::codec::ConfigDoCodificador {
        medidas: None,
        resolucao: seele_video::codec::Resolucao::P720,
        cadencia: seele_video::codec::Cadencia::Q30,
        teto_bps: 2_500_000,
    };
    let mut codificador: Box<dyn seele_video::codec::CodificaVideo> = match qual.as_str() {
        "openh264" => {
            let caminho = std::path::PathBuf::from(std::env::var("HOME")?)
                .join(".config/seele/libopenh264.dylib");
            let biblioteca = seele_video::BibliotecaDeVideo::carregar(&caminho)
                .map_err(|erro| anyhow::anyhow!("carregar o OpenH264: {erro}"))?;
            Box::new(
                seele_video::codec::Codificador::novo(&biblioteca, config)
                    .map_err(|erro| anyhow::anyhow!("armar o OpenH264: {erro}"))?,
            )
        }
        #[cfg(target_os = "macos")]
        "sistema" => Box::new(
            seele_video::codec::macos::Codificador::novo(&config)
                .map_err(|erro| anyhow::anyhow!("armar o do sistema: {erro}"))?,
        ),
        outro => bail!("codificador desconhecido: {outro}"),
    };
    println!("{{\"codificador\": \"{}\"}}", codificador.nome());
    let enlace = conectar(endereco, 91, Some(Esperada::Certificado(impressao))).await?;
    let olhos = Arc::new(Olhos::default());
    let ordens = pilotar(enlace, Arc::clone(&olhos));
    let comeco = Instant::now();
    while !olhos.pela_nuvem.load(Ordering::SeqCst) {
        if comeco.elapsed() > PRAZO {
            bail!("a nuvem não ligou para o app");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // A espera entre a nuvem ligar e a transmissão começar (ver a medida:
    // uma abertura que chega antes de a sessão do SFU existir se perde).
    tokio::time::sleep(Duration::from_millis(espera_ms)).await;
    println!("{{\"pela_nuvem\": true}}");
    let (entrada, quadros) = seele_core::de_fora::canal_de_fora(1280, 720);
    ordens.send(Ordem::Compartilhar(quadros)).ok();
    let (codificados, chaves) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let contas = (Arc::clone(&codificados), Arc::clone(&chaves));
    let olhos_do_codificador = Arc::clone(&olhos);
    let laco = tokio::task::spawn_blocking(move || {
        let fim = Instant::now() + Duration::from_secs(segundos);
        let mut n = 0_u64;
        let mut teto = 2_500_000_u32;
        let mut proximo = Instant::now();
        while Instant::now() < fim {
            let orcamento = olhos_do_codificador.orcamento_bps.load(Ordering::SeqCst);
            if orcamento > 0 && orcamento != teto {
                teto = orcamento;
                let _ = codificador.ajustar_teto((f64::from(orcamento) * FRACAO_DO_TETO) as u32);
            }
            let chave = olhos_do_codificador
                .quer_chave
                .swap(false, Ordering::SeqCst)
                || n == 0;
            if let Ok(Some(saida)) = codificador.codificar(&padrao(n), chave) {
                if saida.chave {
                    contas.1.fetch_add(1, Ordering::Relaxed);
                    if let Some((perfil, restricoes, nivel)) = perfil_do_sps(&saida.bytes) {
                        println!("{{\"chave\": {}, \"profile_idc\": {perfil}, \"constraint_flags\": {restricoes}, \"level_idc\": {nivel}, \"bytes\": {}, \"nal\": {:?}}}", n, saida.bytes.len(), tipos_de_nal(&saida.bytes));
                    }
                }
                if entrada.quadro(saida.chave, saida.bytes).is_err() {
                    olhos_do_codificador
                        .quer_chave
                        .store(true, Ordering::SeqCst);
                }
                contas.0.fetch_add(1, Ordering::Relaxed);
            }
            n += 1;
            proximo += Duration::from_millis(33);
            if let Some(espera) = proximo.checked_duration_since(Instant::now()) {
                std::thread::sleep(espera);
            }
        }
    });
    laco.await?;
    println!(
        "{{\"fim\": true, \"codificados\": {}, \"chaves\": {}, \"pedidos_de_chave\": {}, \"pela_nuvem\": {}}}",
        codificados.load(Ordering::Relaxed),
        chaves.load(Ordering::Relaxed),
        olhos.pedidos_de_chave.load(Ordering::SeqCst),
        olhos.pela_nuvem.load(Ordering::SeqCst)
    );
    let (pronto, espera) = tokio::sync::oneshot::channel();
    let _ = ordens.send(Ordem::Sair(pronto));
    let _ = tokio::time::timeout(Duration::from_secs(6), espera).await;
    Ok(())
}

#[tokio::main(flavor = "multi_thread", worker_threads = 6)]
async fn main() -> Result<()> {
    if std::env::var_os("RUST_LOG").is_some() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .try_init();
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    EPOCA.get_or_init(Instant::now);
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    match argumentos.first().map(String::as_str) {
        Some("medir") => medir(&argumentos[1..]).await,
        Some("assinatura") => assinatura().await,
        Some("abertura") => abertura(&argumentos[1..]).await,
        Some("transmitir") => transmitir(&argumentos[1..]).await,
        _ => bail!("uso: nuvem_real medir|assinatura|transmitir …"),
    }
}
