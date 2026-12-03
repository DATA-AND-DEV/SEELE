//! **O registro local de cada chamada** (desenho de 01/12/2026, «Voz que
//! aguenta Wi-Fi», objetivo 3).
//!
//! O dono ligou para um amigo, a voz picotou, e a chamada não deixou rastro: o
//! app media perda, jitter e quadros ocultados, e não gravava nada. Agora cada
//! sessão de voz — a sala pessoal e o servidor, de quem liga e de quem atende —
//! grava um arquivo na pasta de dados do app, e um botão COPIAR DIAGNÓSTICO põe
//! o da última chamada na área de transferência, para a pessoa mandar a quem
//! desenvolve.
//!
//! # Onde
//!
//! `<config>/chamadas/chamada-<início em ms>-<sessão>.jsonl`, com `<config>` a
//! mesma pasta em que o app guarda identidade, servidores e agenda
//! (`config_dir` em `main.rs`). Só as últimas [`GUARDADAS`]: a mais velha sai
//! quando uma nova abre.
//!
//! # O formato: JSON Lines, uma linha por coisa
//!
//! Toda linha é um objeto com `tipo`:
//!
//! - `cabecalho`, a primeira: versão do app e do protocolo, sistema, papel
//!   (`quem_liga`, `anfitriao` ou `servidor`), aparelhos de áudio e o caminho
//!   (como conectou, família, tipo do candidato e o endereço do outro lado);
//! - `amostra`, uma por segundo: ida-e-volta, perda de subida, bitrate da voz e,
//!   por pessoa ouvida, a perda e os ocultados **do último segundo**, o jitter,
//!   a profundidade e o alvo do buffer, as lacunas ≥ 60 ms e as travadas do
//!   segundo, e os quadros recuperados pelo FEC quando o receptor os contar;
//! - `evento`: `travada`, `troca_de_caminho`, `troca_de_aparelho`, `queda`,
//!   `reconexao` e `fim` (com o motivo). Um arquivo sem `fim` é de uma chamada
//!   que o app fechou no meio, ou que ainda está de pé.
//!
//! # O que nunca entra
//!
//! Áudio, texto de mensagem, nome de arquivo de anexo, nome de pessoa. Só
//! números, o nome dos aparelhos de áudio desta máquina e endereços IP. Os IPs
//! entram porque o arquivo é local e é o que diz por onde a voz passou; **nada
//! sai do PC sozinho**: quem leva o texto a alguém é a pessoa, pelo botão. O
//! teste `o_registro_nao_leva_conteudo` prende a lista do que entra.
//!
//! # O que este lado não vê
//!
//! Quem atende na sala pessoal entra na própria sala por `127.0.0.1`: o
//! caminho do registro dele diz `rede_local`, e o caminho de verdade, o da
//! internet, está no registro de quem ligou. Medir o caminho do lado do
//! servidor embutido é a entrega de alcance, não esta.

use std::collections::HashMap;
use std::io::Write as _;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use seele_ffi::amostra_da_voz::{AmostraDaVoz, FonteDaVoz};

/// Quantas chamadas ficam na pasta.
pub(crate) const GUARDADAS: usize = 20;

/// A subpasta de `<config>` onde os registros moram.
pub(crate) const PASTA: &str = "chamadas";

/// A versão do formato do arquivo. Sobe quando um campo muda de sentido.
const FORMATO: u32 = 1;

/// De quanto em quanto tempo o vigia olha as sessões.
const VOLTA: Duration = Duration::from_secs(1);

/// O papel desta máquina na chamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Papel {
    /// Ligou para o código de alguém (`@CÓDIGO`).
    QuemLiga,
    /// Atendeu na própria sala pessoal.
    Anfitriao,
    /// Entrou num servidor (inclusive um que esta máquina hospeda).
    Servidor,
}

impl Papel {
    /// O papel de uma sessão, pelo endereço por onde ela entrou.
    pub(crate) fn de(endereco: &str, e_a_sala_daqui: bool) -> Self {
        if e_a_sala_daqui {
            Self::Anfitriao
        } else if endereco.trim_start().starts_with('@') {
            Self::QuemLiga
        } else {
            Self::Servidor
        }
    }
}

/// O caminho da voz, como o cabeçalho e a troca de caminho o gravam.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct CaminhoGravado {
    /// Como conectou: `rede_local`, `ipv6`, `endereco_publico` (uma porta
    /// aberta no roteador, ou um servidor com IP público), `furo_pelo_ponto`
    /// (o ponto de encontro avisou o outro lado, que furou o NAT),
    /// `relay_cloudflare` (pelo relay da Cloudflare de quem liga), `ponte`
    /// (pelo PC de um amigo, ver `ponte`) ou `nuvem` (a voz pela nuvem de quem
    /// hospeda, ADR 0075: sem par nem endereço, que são do caminho até quem
    /// hospeda e não da voz). `None` quando a chegada não soube dizer.
    pub(crate) como: Option<&'static str>,
    /// `ipv4` ou `ipv6`, pelo endereço que o ICE escolheu.
    pub(crate) familia: Option<&'static str>,
    /// O tipo do candidato do outro lado, em termos de ICE: `host` (endereço
    /// da própria máquina: rede local ou IPv6), `srflx` (o endereço IPv4
    /// público como o mundo o vê), `prflx` (o outro lado respondeu de um
    /// endereço que ninguém discou) ou `relay` (o endereço de um relay). Ver `seele_core::enlace::ParEscolhido`.
    pub(crate) candidato: Option<&'static str>,
    /// O endereço do outro lado, como o ICE o usa.
    pub(crate) endereco: Option<String>,
    /// O nome do amigo cujo PC repassou a voz, quando `como` é `ponte`
    /// (desenho de alcance, §3). Fora do arquivo quando não há.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ponte: Option<String>,
}

impl CaminhoGravado {
    /// O caminho de uma amostra.
    pub(crate) fn da(amostra: &AmostraDaVoz) -> Self {
        if amostra.pela_nuvem {
            return Self {
                como: Some("nuvem"),
                familia: None,
                candidato: None,
                endereco: None,
                ponte: None,
            };
        }
        let como = amostra.caminho.map(como_conectou);
        let Some(par) = amostra.par else {
            return Self {
                como,
                familia: None,
                candidato: None,
                endereco: None,
                ponte: None,
            };
        };
        let ip = par.endereco.ip().to_canonical();
        let familia = if ip.is_ipv4() { "ipv4" } else { "ipv6" };
        // **Por um relay** (desenho de alcance): o candidato é `relay`, e o
        // `como` diz de quem — o relay da Cloudflare de quem liga ou a ponte
        // de um amigo, com o nome dele.
        if let Some(relay) = par.relay {
            return Self {
                como: Some(relay),
                familia: Some(familia),
                candidato: Some("relay"),
                endereco: Some(par.endereco.to_string()),
                ponte: amostra.ponte.clone().filter(|_| relay == "ponte"),
            };
        }
        let candidato = if par.fora_dos_discados {
            "prflx"
        } else if ip.is_ipv6() || !e_publico(ip) {
            "host"
        } else {
            "srflx"
        };
        Self {
            como,
            familia: Some(familia),
            candidato: Some(candidato),
            endereco: Some(par.endereco.to_string()),
            ponte: None,
        }
    }
}

/// O nome estável de `seele_core::chegada::Caminho` no registro.
fn como_conectou(caminho: &'static str) -> &'static str {
    match caminho {
        "RedeLocal" => "rede_local",
        "Ipv6Direto" => "ipv6",
        "EnderecoPublico" => "endereco_publico",
        "FuroDeNat" => "furo_pelo_ponto",
        // Um nome novo do núcleo passa como veio: melhor um nome cru no
        // arquivo que um caminho inventado.
        outro => outro,
    }
}

/// Se um IP atravessa a internet. A mesma pergunta de
/// `seele_core::enlace::e_publico`, refeita aqui porque a casca só vê a FFI;
/// para o registro, o que importa é separar a casa do resto.
fn e_publico(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                // 100.64.0.0/10, o NAT da operadora.
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xC0) == 64))
        }
        IpAddr::V6(v6) => {
            let primeiro = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (primeiro & 0xFE00) == 0xFC00
                || (primeiro & 0xFFC0) == 0xFE80)
        }
    }
}

/// A primeira linha.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Cabecalho {
    /// A versão do formato do arquivo.
    pub(crate) formato: u32,
    /// A versão do app.
    pub(crate) app: &'static str,
    /// A versão do protocolo que este app fala.
    pub(crate) protocolo: u8,
    /// O sistema e a arquitetura.
    pub(crate) so: &'static str,
    /// A arquitetura da máquina.
    pub(crate) arquitetura: &'static str,
    /// Quando a chamada começou, em ms desde 1970 (UTC).
    pub(crate) inicio_unix_ms: u64,
    /// O papel desta máquina.
    pub(crate) papel: Papel,
    /// O microfone aberto.
    pub(crate) entrada: Option<String>,
    /// A saída aberta.
    pub(crate) saida: Option<String>,
    /// Por onde a voz passa.
    pub(crate) caminho: CaminhoGravado,
}

/// Uma pessoa ouvida, no último segundo.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct FonteNaAmostra {
    /// O número da fonte no servidor.
    pub(crate) ssrc: u32,
    /// A fração dos lugares do último segundo que ficaram sem quadro. `None`
    /// num segundo sem lugar nenhum (ela calou).
    pub(crate) perda: Option<f64>,
    /// Lugares ocultados pelo PLC no último segundo.
    pub(crate) ocultados: u64,
    /// Jitter de chegada suavizado, em ms.
    pub(crate) jitter_ms: f64,
    /// Profundidade do buffer agora, em ms.
    pub(crate) profundidade_ms: f64,
    /// Alvo do buffer agora, em ms.
    pub(crate) alvo_ms: f64,
    /// Lacunas ≥ 60 ms no último segundo.
    pub(crate) lacunas: u64,
    /// Travadas (> 100 ms sem nada) no último segundo.
    pub(crate) travadas: u64,
    /// Quadros recuperados pelo FEC no último segundo, quando contados.
    pub(crate) recuperados_por_fec: Option<u64>,
}

/// Uma amostra por segundo.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct Amostra {
    /// Milissegundos desde o começo da chamada.
    pub(crate) t_ms: u64,
    /// Ida-e-volta ao servidor, em ms.
    pub(crate) rtt_ms: Option<f64>,
    /// Perda de subida que o servidor mediu (o que os outros não ouviram).
    pub(crate) perda_na_subida: Option<f32>,
    /// Bitrate da voz desta máquina.
    pub(crate) bitrate_bps: u32,
    /// A pior perda do segundo entre as fontes, para quem lê de olho.
    pub(crate) pior_perda: Option<f64>,
    /// Uma por pessoa ouvida.
    pub(crate) fontes: Vec<FonteNaAmostra>,
}

/// O que aconteceu.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "evento", rename_all = "snake_case")]
pub(crate) enum Evento {
    /// Nada chegou de uma pessoa por mais de 100 ms, com ela falando.
    Travada {
        /// A fonte.
        ssrc: u32,
        /// Quantas no último segundo.
        quantas: u64,
        /// A mais longa da chamada até aqui, em ms.
        maior_ms: f64,
    },
    /// O ICE passou a usar outro par.
    TrocaDeCaminho {
        /// O caminho de antes.
        de: CaminhoGravado,
        /// O de agora.
        para: CaminhoGravado,
    },
    /// O microfone ou a saída mudou.
    TrocaDeAparelho {
        /// O microfone agora.
        entrada: Option<String>,
        /// A saída agora.
        saida: Option<String>,
    },
    /// O enlace caiu e está tentando voltar.
    Queda,
    /// O enlace voltou de uma queda.
    Reconexao,
    /// A chamada acabou.
    Fim {
        /// Por quê: `saiu_da_sala_de_voz`, `sessao_fechada` ou o motivo do fim
        /// da sessão (`seele_ffi::EndReason`).
        motivo: String,
    },
}

/// Uma linha do arquivo.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub(crate) enum Linha {
    /// A primeira.
    Cabecalho(Cabecalho),
    /// Uma por segundo.
    Amostra(Amostra),
    /// Um acontecimento, com o instante.
    Evento {
        /// Milissegundos desde o começo da chamada.
        t_ms: u64,
        /// O quê.
        #[serde(flatten)]
        evento: Evento,
    },
}

impl Linha {
    /// A linha como vai ao arquivo, sem a quebra.
    pub(crate) fn texto(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// O estado de uma chamada em curso: o que a amostra anterior contou, para a
/// janela do segundo, e o que muda vira evento.
#[derive(Debug)]
pub(crate) struct Chamada {
    anterior: HashMap<u32, FonteDaVoz>,
    caminho: CaminhoGravado,
    aparelhos: (Option<String>, Option<String>),
    reconectando: bool,
}

impl Chamada {
    /// Começa uma chamada: o estado e o cabeçalho.
    pub(crate) fn comecar(
        amostra: &AmostraDaVoz,
        papel: Papel,
        inicio_unix_ms: u64,
    ) -> (Self, Linha) {
        let caminho = CaminhoGravado::da(amostra);
        let cabecalho = Cabecalho {
            formato: FORMATO,
            app: env!("CARGO_PKG_VERSION"),
            protocolo: seele_ffi::PROTOCOL_VERSION,
            so: std::env::consts::OS,
            arquitetura: std::env::consts::ARCH,
            inicio_unix_ms,
            papel,
            entrada: amostra.entrada.clone(),
            saida: amostra.saida.clone(),
            caminho: caminho.clone(),
        };
        let chamada = Self {
            anterior: HashMap::new(),
            caminho,
            aparelhos: (amostra.entrada.clone(), amostra.saida.clone()),
            reconectando: amostra.reconectando,
        };
        (chamada, Linha::Cabecalho(cabecalho))
    }

    /// Um segundo: os eventos do que mudou, e a amostra.
    pub(crate) fn segundo(&mut self, t_ms: u64, amostra: &AmostraDaVoz) -> Vec<Linha> {
        let mut linhas = Vec::new();
        let evento = |evento| Linha::Evento { t_ms, evento };

        if amostra.reconectando != self.reconectando {
            self.reconectando = amostra.reconectando;
            linhas.push(evento(if amostra.reconectando {
                Evento::Queda
            } else {
                Evento::Reconexao
            }));
        }
        let caminho = CaminhoGravado::da(amostra);
        // Só o par conta como troca: o `como` é da chegada e não muda. Um par
        // que só agora ficou conhecido não é troca, é o mesmo caminho dito
        // tarde; ele passa a valer calado.
        // Entrar na nuvem e sair dela também é troca: a voz passou a andar
        // por outro lugar.
        let nuvem = |c: &CaminhoGravado| c.como == Some("nuvem");
        let trocou_a_nuvem = nuvem(&caminho) != nuvem(&self.caminho);
        if trocou_a_nuvem
            || (caminho.endereco.is_some() && caminho.endereco != self.caminho.endereco)
        {
            let de = std::mem::replace(&mut self.caminho, caminho.clone());
            if de.endereco.is_some() || nuvem(&de) || (trocou_a_nuvem && de.como.is_some()) {
                linhas.push(evento(Evento::TrocaDeCaminho { de, para: caminho }));
            }
        }
        let aparelhos = (amostra.entrada.clone(), amostra.saida.clone());
        if aparelhos != self.aparelhos {
            self.aparelhos = aparelhos.clone();
            linhas.push(evento(Evento::TrocaDeAparelho {
                entrada: aparelhos.0,
                saida: aparelhos.1,
            }));
        }

        let mut fontes = Vec::with_capacity(amostra.fontes.len());
        for fonte in &amostra.fontes {
            let antes = self.anterior.get(&fonte.ssrc).copied();
            let janela = janela_da_fonte(antes.as_ref(), fonte);
            if janela.travadas > 0 {
                linhas.push(evento(Evento::Travada {
                    ssrc: fonte.ssrc,
                    quantas: janela.travadas,
                    maior_ms: fonte.maior_travada_ms,
                }));
            }
            fontes.push(janela);
            self.anterior.insert(fonte.ssrc, *fonte);
        }
        // Quem saiu da lista volta do zero se reaparecer.
        self.anterior
            .retain(|ssrc, _| amostra.fontes.iter().any(|fonte| fonte.ssrc == *ssrc));
        let pior_perda = fontes
            .iter()
            .filter_map(|fonte| fonte.perda)
            .reduce(f64::max);
        linhas.push(Linha::Amostra(Amostra {
            t_ms,
            rtt_ms: amostra.rtt_ms,
            perda_na_subida: amostra.perda_na_subida,
            bitrate_bps: amostra.bitrate_bps,
            pior_perda,
            fontes,
        }));
        linhas
    }

    /// A linha do fim.
    pub(crate) fn fim(t_ms: u64, motivo: impl Into<String>) -> Linha {
        Linha::Evento {
            t_ms,
            evento: Evento::Fim {
                motivo: motivo.into(),
            },
        }
    }
}

/// O que uma fonte andou desde a amostra anterior.
///
/// Um contador que **encolheu** é um buffer novo (a fonte foi esquecida e
/// voltou, ou a voz reabriu): a janela conta do zero, em vez de dar negativo.
fn janela_da_fonte(antes: Option<&FonteDaVoz>, agora: &FonteDaVoz) -> FonteNaAmostra {
    let diferenca = |agora: u64, antes: Option<u64>| match antes {
        Some(antes) if antes <= agora => agora - antes,
        _ => agora,
    };
    let reiniciou = antes.is_some_and(|antes| antes.lugares > agora.lugares);
    let antes = if reiniciou { None } else { antes };
    let lugares = diferenca(agora.lugares, antes.map(|a| a.lugares));
    let faltaram = diferenca(agora.faltaram, antes.map(|a| a.faltaram));
    #[allow(
        clippy::cast_precision_loss,
        reason = "lugares de um segundo: cinquenta, não 2^53"
    )]
    let perda = (lugares > 0).then(|| faltaram as f64 / lugares as f64);
    FonteNaAmostra {
        ssrc: agora.ssrc,
        perda,
        ocultados: diferenca(agora.ocultados, antes.map(|a| a.ocultados)),
        jitter_ms: agora.jitter_ms,
        profundidade_ms: agora.profundidade_ms,
        alvo_ms: agora.alvo_ms,
        lacunas: diferenca(agora.lacunas, antes.map(|a| a.lacunas)),
        travadas: diferenca(agora.travadas, antes.map(|a| a.travadas)),
        recuperados_por_fec: agora
            .recuperados_por_fec
            .map(|fec| diferenca(fec, antes.and_then(|a| a.recuperados_por_fec))),
    }
}

/// O arquivo de uma chamada, aberto para acrescentar.
#[derive(Debug)]
pub(crate) struct Arquivo {
    caminho: PathBuf,
    arquivo: std::fs::File,
}

impl Arquivo {
    /// Abre o arquivo de uma chamada nova em `pasta`, depois de tirar as mais
    /// velhas para que, com ele, fiquem [`GUARDADAS`].
    pub(crate) fn abrir(pasta: &Path, inicio_unix_ms: u64, sessao: u64) -> std::io::Result<Self> {
        std::fs::create_dir_all(pasta)?;
        aparar(pasta, GUARDADAS.saturating_sub(1));
        // O começo com zeros à esquerda: a ordem do nome é a ordem do tempo.
        let caminho = pasta.join(format!("chamada-{inicio_unix_ms:015}-{sessao}.jsonl"));
        let arquivo = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&caminho)?;
        Ok(Self { caminho, arquivo })
    }

    /// Acrescenta linhas. Uma falha de disco não derruba a chamada: é dita
    /// uma vez no log por quem chama, e o registro desta chamada para.
    pub(crate) fn escrever(&mut self, linhas: &[Linha]) -> std::io::Result<()> {
        let mut texto = String::new();
        for linha in linhas {
            texto.push_str(&linha.texto());
            texto.push('\n');
        }
        self.arquivo.write_all(texto.as_bytes())?;
        self.arquivo.flush()
    }

    /// Onde ele está.
    pub(crate) fn caminho(&self) -> &Path {
        &self.caminho
    }
}

/// Os registros da pasta, do mais velho ao mais novo.
fn registros_em(pasta: &Path) -> Vec<PathBuf> {
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut registros: Vec<PathBuf> = entradas
        .filter_map(Result::ok)
        .map(|entrada| entrada.path())
        .filter(|caminho| {
            caminho
                .file_name()
                .and_then(|nome| nome.to_str())
                .is_some_and(|nome| nome.starts_with("chamada-") && nome.ends_with(".jsonl"))
        })
        .collect();
    registros.sort();
    registros
}

/// Deixa no máximo `ficam` registros, tirando os mais velhos. Só arquivos com
/// o nome de registro: nada mais da pasta é apagado.
fn aparar(pasta: &Path, ficam: usize) {
    let registros = registros_em(pasta);
    let sobram = registros.len().saturating_sub(ficam);
    for velho in registros.into_iter().take(sobram) {
        if let Err(erro) = std::fs::remove_file(&velho) {
            tracing::info!(%erro, arquivo = %velho.display(), "registro de chamada velho não saiu");
        }
    }
}

/// O texto do registro mais novo da pasta: a última chamada, ou a que está de
/// pé. `None` quando não há nenhum. É o que o COPIAR DIAGNÓSTICO devolve
/// (`diagnostico_da_ultima_chamada`, em `main.rs`): o texto vai à página, que
/// já sabe copiar (com a volta pelo comando antigo onde a API moderna é
/// recusada, ver `camada-portaria.js`), e assim nenhum plugin novo entra.
pub(crate) fn ultimo_registro_em(pasta: &Path) -> Option<String> {
    let ultimo = registros_em(pasta).pop()?;
    std::fs::read_to_string(ultimo).ok()
}

/// Agora, em ms desde 1970.
fn agora_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Uma gravação em curso, do vigia.
struct Gravacao {
    chamada: Chamada,
    arquivo: Option<Arquivo>,
    desde: Instant,
}

impl Gravacao {
    fn t_ms(&self) -> u64 {
        u64::try_from(self.desde.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn escrever(&mut self, linhas: &[Linha]) {
        let Some(arquivo) = self.arquivo.as_mut() else {
            return;
        };
        if let Err(erro) = arquivo.escrever(linhas) {
            tracing::warn!(
                %erro,
                arquivo = %arquivo.caminho().display(),
                "o registro desta chamada parou: o disco recusou"
            );
            self.arquivo = None;
        }
    }

    fn fechar(mut self, motivo: &str) {
        let fim = Chamada::fim(self.t_ms(), motivo);
        self.escrever(&[fim]);
    }
}

/// O motivo de um fim de sessão, como o registro o grava.
fn motivo_do_fim(motivo: seele_ffi::EndReason) -> String {
    serde_json::to_value(motivo)
        .ok()
        .and_then(|valor| valor.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{motivo:?}"))
}

/// **O vigia**: uma thread que, a cada [`VOLTA`], olha as sessões desta
/// janela, abre o registro de quem entrou em voz, grava um segundo de quem
/// está e fecha o de quem saiu.
///
/// Uma thread e não uma tarefa do runtime: escreve em disco, e não deve tomar
/// a vez de um trabalhador assíncrono para isso.
pub(crate) fn iniciar<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    let iniciou = std::thread::Builder::new()
        .name("registro-de-chamadas".into())
        .spawn(move || {
            let mut vivas: HashMap<u64, Gravacao> = HashMap::new();
            loop {
                std::thread::sleep(VOLTA);
                volta(&app, &mut vivas);
            }
        });
    if let Err(erro) = iniciou {
        tracing::warn!(%erro, "o registro das chamadas não subiu: nenhuma chamada será gravada");
    }
}

/// Uma volta do vigia.
fn volta<R: tauri::Runtime>(app: &tauri::AppHandle<R>, vivas: &mut HashMap<u64, Gravacao>) {
    use tauri::Manager as _;
    let Some(session) = app.try_state::<crate::Session>() else {
        return;
    };
    let pasta = PathBuf::from(crate::config_dir(app)).join(PASTA);
    let porta_da_sala = crate::sala::porta_da_sala(&session);
    let sessoes = session.sessoes.todas();
    for sessao in &sessoes {
        let id = sessao.id();
        let amostra = sessao.conexao.amostra_da_voz();
        let encerrada = sessao.marcas.encerrada();
        match (vivas.remove(&id), amostra) {
            (None, Some(amostra)) => {
                if encerrada.is_some() {
                    continue;
                }
                let papel = Papel::de(
                    &sessao.endereco,
                    crate::sala::e_a_sala_daqui(&sessao.endereco, porta_da_sala),
                );
                let inicio = agora_unix_ms();
                let (mut chamada, cabecalho) = Chamada::comecar(&amostra, papel, inicio);
                let arquivo = match Arquivo::abrir(&pasta, inicio, id) {
                    Ok(arquivo) => Some(arquivo),
                    Err(erro) => {
                        tracing::warn!(%erro, pasta = %pasta.display(), "o registro desta chamada não abriu");
                        None
                    }
                };
                let mut linhas = vec![cabecalho];
                linhas.extend(chamada.segundo(0, &amostra));
                let mut gravacao = Gravacao {
                    chamada,
                    arquivo,
                    desde: Instant::now(),
                };
                gravacao.escrever(&linhas);
                vivas.insert(id, gravacao);
            }
            (Some(mut gravacao), Some(amostra)) => {
                if let Some(motivo) = encerrada {
                    gravacao.fechar(&motivo_do_fim(motivo));
                    continue;
                }
                let t_ms = gravacao.t_ms();
                let linhas = gravacao.chamada.segundo(t_ms, &amostra);
                gravacao.escrever(&linhas);
                vivas.insert(id, gravacao);
            }
            (Some(gravacao), None) => {
                let motivo =
                    encerrada.map_or_else(|| "saiu_da_sala_de_voz".to_owned(), motivo_do_fim);
                gravacao.fechar(&motivo);
            }
            (None, None) => {}
        }
    }
    // Quem sumiu do registro de sessões saiu dela inteira.
    let ids: Vec<u64> = vivas.keys().copied().collect();
    for id in ids {
        if !sessoes.iter().any(|sessao| sessao.id() == id) {
            if let Some(gravacao) = vivas.remove(&id) {
                gravacao.fechar("sessao_fechada");
            }
        }
    }
}

#[cfg(test)]
#[path = "testes/o_registro_de_chamada.rs"]
mod o_registro_de_chamada;
