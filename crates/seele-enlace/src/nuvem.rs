//! **A conexão com o SFU da nuvem** (o Cloudflare Realtime de quem hospeda):
//! um `Rtc` do `str0m` com a API de SDP, num socket UDP próprio, para a voz, a
//! tela e a câmera que saem e chegam pela nuvem (desenho
//! `docs/superpowers/specs/2026-12-02-tela-pela-nuvem-design.md`, parte N6 do
//! plano `2026-12-02-voz-e-tela-pela-nuvem`).
//!
//! Mora no enlace, e não no `seele-core`, porque **os dois lados a usam**: o
//! membro (o app), que publica e assina as faixas dele, e quem hospeda (o
//! `seele-server`), que assina as faixas da nuvem para repassar aos membros
//! antigos pelo caminho de hoje.
//!
//! # O que ela não faz
//!
//! Não fala HTTP nem conhece o segredo da Cloudflare: as descrições de sessão
//! entram e saem como texto, e quem as leva à API é quem hospeda (pelo fio 15,
//! ou direto, no caso dele mesmo). Não cifra: o quadro que entra em
//! [`RemetenteDaNuvem::mandar`] já vem cifrado com a chave do grupo
//! (`seele_proto::cifra_de_midia`), e o que sai em [`EventoDaNuvem::Quadro`]
//! ainda está cifrado.
//!
//! # O que a prova achou, e esta conexão trata
//!
//! A medida `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md` («Achados da
//! Cloudflare» e «Para a N6»):
//!
//! 1. **O `str0m` 0.24.1 não lê os candidatos da Cloudflare** (`… typ host
//!    ufrag <u> generation 0`: ele exige a ordem dele). Todo SDP que chega passa
//!    por [`candidatos_para_o_str0m`] antes de ir a ele.
//! 2. **Os candidatos da Cloudflare são só IPv4.** O socket é IPv4, e o
//!    candidato local é o endereço desta máquina na rota até o primeiro
//!    candidato IPv4 que a nuvem mandou ([`candidatos_ipv4`]).
//! 3. **O vídeo sai com ritmo, e com teto no ritmo.** Sem ritmo, uma chave de
//!    ~120 KiB sai numa rajada de ~100 pacotes, maior que a janela de NACK de
//!    quem recebe (100 números de sequência no `str0m`), e um pacote perdido no
//!    começo nunca é pedido de novo. O `str0m` ritma a 1,1 × a estimativa de
//!    banda; num enlace rápido a estimativa sobe e a chave volta a sair em
//!    rajada. Por isso todo datagrama grande espera a vez num balde a
//!    [`TETO_DO_RITMO_DO_VIDEO_BPS`] (a prova mediu 9 Mbit/s passando, e a
//!    conta dá menos de 13). Os pequenos (voz, RTCP, STUN) furam a fila.
//!
//! O pedido de quadro-chave **não** depende só do PLI pela nuvem (a
//! Cloudflare repassa só uma fração, 24% na prova): quem usa esta conexão pede
//! também pelo canal de controle, via quem hospeda, como no caminho de hoje.
//! O PLI continua saindo ([`RemetenteDaNuvem::pedir_chave`]) porque, quando
//! chega, chega antes, e porque **um Chromium só gera chave por PLI**: o
//! `RTCRtpScriptTransformer` dele não tem `generateKeyFrame`, e o pedido pelo
//! controle não acha com que pedir ao codificador (N9, 02/12/2026). Por isso
//! o PLI insiste: sai de novo a cada [`PLI_DE_NOVO_A_CADA`] até a chave chegar
//! ou [`INSISTIR_NO_PLI_POR`] passar.
//!
//! # Uma sessão por conexão
//!
//! A Cloudflare não deixa reaproveitar uma sessão em certos erros, e uma
//! reconexão do enlace abre sessão nova. Largar a [`ConexaoDaNuvem`] (ou
//! chamar [`RemetenteDaNuvem::fechar`]) desliga o `Rtc` e o socket na hora:
//! a sessão velha nunca fica publicando.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use str0m::bwe::{Bitrate, BweKind};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::format::{Codec, CodecExtra};
use str0m::media::{Direction, Frequency, KeyframeRequestKind, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use crate::midia::{annex_b_valido, Trilha, ESPERA_PELA_RETRANSMISSAO, ESTIMATIVA_INICIAL_BPS};
use crate::{CertificadoDtls, Recusa, FILA_DE_MIDIA, FILA_DE_RECEPCAO, MAX_QUADRO};

/// O perfil H.264 que a conexão da nuvem negocia: Constrained Baseline, nível
/// 3.1 (`profile-level-id=42e01f`), o que o WebKit monta.
pub const PERFIL_DO_VIDEO: u32 = 0x42_e0_1f;

/// O tipo de carga RTP do vídeo, e o da retransmissão dele (os mesmos que o
/// `str0m` e o Chrome dão ao 42e01f).
const PT_DO_VIDEO: u8 = 108;
const PT_DA_RETRANSMISSAO_DO_VIDEO: u8 = 109;

/// O teto do ritmo de saída dos datagramas grandes (o vídeo), em bit/s.
///
/// A conta da medida: ~100 pacotes de ~1.200 bytes precisam levar mais que um
/// intervalo de NACK (33 ms) mais a ida e volta até a borda (~40 ms), o que dá
/// menos de ~13 Mbit/s durante a chave. 9 Mbit/s foi o que a prova mediu
/// passando. As taxas de vídeo do produto ficam bem abaixo disso.
pub const TETO_DO_RITMO_DO_VIDEO_BPS: u64 = 9_000_000;

/// A rajada que o balde do ritmo deixa sair de uma vez.
pub const FOLGA_DO_RITMO: Duration = Duration::from_millis(5);

/// Até este tamanho, um datagrama não espera o ritmo: a voz, o RTCP e o STUN.
/// O pacote de vídeo do `str0m` tem perto de 1.200 bytes.
pub const PEQUENO_PARA_O_RITMO: usize = 400;

/// O rótulo do canal de dados da oferta de abertura ([`RemetenteDaNuvem::abrir`]).
pub const ROTULO_DA_ABERTURA: &str = "seele-nuvem";

/// Quanto o SDP que chega pode ter: o teto do fio 15.
pub const MAX_SDP: usize = seele_proto::nuvem::MAX_SDP_LEN;

/// De quanto em quanto tempo o PLI de um pedido de chave sai de novo,
/// enquanto a chave não chega (decisão do coordenador, 02/12/2026): com 24%
/// dos PLI passando pela Cloudflare, um passa a cada ~600 ms.
pub const PLI_DE_NOVO_A_CADA: Duration = Duration::from_millis(150);

/// Por quanto tempo um pedido de chave insiste no PLI. Depois disso, o
/// próximo pedido de quem usa a conexão começa outra insistência.
pub const INSISTIR_NO_PLI_POR: Duration = Duration::from_secs(3);

/// Reescreve as extensões das linhas `a=candidate` na ordem que o parser do
/// `str0m` 0.24.1 aceita (`raddr`/`rport`, `tcptype`, `generation`,
/// `network-id`, `ufrag`, `network-cost`), e tira as que ele não conhece.
///
/// A Cloudflare escreve `… typ host ufrag <u> generation 0`. O RFC 8839 deixa
/// as extensões em qualquer ordem, mas o `str0m` exige a dele e o fim da linha
/// logo depois: na ordem da Cloudflare a linha inteira deixa de ser
/// candidato, o `str0m` fica sem par nenhum e o ICE nunca sai de `Checking`
/// (achado da prova, 02/12/2026). As outras linhas passam como estão.
#[must_use]
pub fn candidatos_para_o_str0m(sdp: &str) -> String {
    const ORDEM: [&str; 7] = [
        "raddr",
        "rport",
        "tcptype",
        "generation",
        "network-id",
        "ufrag",
        "network-cost",
    ];
    let mut saida = String::with_capacity(sdp.len());
    for linha in sdp.split_inclusive('\n') {
        let corpo = linha.trim_end_matches(['\r', '\n']);
        let fim = linha.get(corpo.len()..).unwrap_or_default();
        let partes: Vec<&str> = corpo.split(' ').collect();
        let typ = partes.iter().position(|p| *p == "typ");
        let reescrita = typ
            .filter(|_| corpo.starts_with("a=candidate:"))
            .and_then(|t| {
                let mut nova: Vec<&str> = partes.get(..=t + 1)?.to_vec();
                let extras: Vec<(&str, &str)> = partes
                    .get(t + 2..)?
                    .chunks(2)
                    .filter_map(|par| Some((*par.first()?, *par.get(1)?)))
                    .collect();
                for chave in ORDEM {
                    if let Some((k, v)) = extras.iter().find(|(k, _)| *k == chave) {
                        nova.push(k);
                        nova.push(v);
                    }
                }
                Some(nova.join(" "))
            });
        match reescrita {
            Some(nova) => {
                saida.push_str(&nova);
                saida.push_str(fim);
            }
            None => saida.push_str(linha),
        }
    }
    saida
}

/// Os candidatos UDP IPv4 de um SDP, na ordem em que aparecem.
///
/// `a=candidate:<fundação> <componente> <transporte> <prioridade> <endereço>
/// <porta> typ <tipo> …`. Os IPv6, os TCP e os nomes (mDNS) ficam de fora: a
/// Cloudflare só manda IPv4 UDP, e é contra eles que o candidato local é
/// escolhido.
#[must_use]
pub fn candidatos_ipv4(sdp: &str) -> Vec<SocketAddr> {
    sdp.lines()
        .filter_map(|linha| {
            let resto = linha.trim_end().strip_prefix("a=candidate:")?;
            let campos: Vec<&str> = resto.split_whitespace().collect();
            if !campos.get(2)?.eq_ignore_ascii_case("udp") {
                return None;
            }
            let ip: Ipv4Addr = campos.get(4)?.parse().ok()?;
            let porta: u16 = campos.get(5)?.parse().ok()?;
            Some(SocketAddr::from((ip, porta)))
        })
        .collect()
}

/// O endereço desta máquina na rota até `destino` (o `connect` de um socket
/// UDP: nada sai, e o sistema escolhe a interface). `None` se não há rota.
fn ip_na_rota_ate(destino: SocketAddr) -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(destino).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// Um balde de fichas na saída do socket, para os datagramas grandes: o que
/// o `str0m` manda espera a vez para sair a `bps`, com uma folga de
/// [`FOLGA_DO_RITMO`]. É a correção que a prova mediu (`Ritmo` no exemplo
/// `prova_da_nuvem`).
#[derive(Debug)]
pub(crate) struct Ritmo {
    bps: f64,
    fichas: f64,
    quando: Instant,
    fila: VecDeque<(SocketAddr, Vec<u8>)>,
}

impl Ritmo {
    pub(crate) fn novo(bps: u64, agora: Instant) -> Self {
        Self {
            bps: bps as f64,
            fichas: 0.0,
            quando: agora,
            fila: VecDeque::new(),
        }
    }

    fn folga(&self) -> f64 {
        self.bps / 8.0 * FOLGA_DO_RITMO.as_secs_f64()
    }

    pub(crate) fn guardar(&mut self, destino: SocketAddr, dados: Vec<u8>) {
        self.fila.push_back((destino, dados));
    }

    pub(crate) fn vazio(&self) -> bool {
        self.fila.is_empty()
    }

    /// Tira da fila o que já pode sair em `agora`.
    pub(crate) fn liberar(&mut self, agora: Instant) -> Vec<(SocketAddr, Vec<u8>)> {
        let passou = agora.saturating_duration_since(self.quando).as_secs_f64();
        self.quando = agora;
        self.fichas = (self.fichas + passou * self.bps / 8.0).min(self.folga());
        let mut saem = Vec::new();
        while let Some((_, dados)) = self.fila.front() {
            let custo = dados.len() as f64;
            // Um datagrama maior que a folga sai com o balde cheio, e deixa
            // o balde negativo: senão nunca sairia.
            if self.fichas < custo && self.fichas < self.folga() {
                break;
            }
            self.fichas -= custo;
            saem.extend(self.fila.pop_front());
        }
        saem
    }

    /// Quando o primeiro da fila pode sair.
    pub(crate) fn proximo(&self, agora: Instant) -> Option<Instant> {
        let (_, dados) = self.fila.front()?;
        let falta = (dados.len() as f64).min(self.folga()) - self.fichas;
        Some(agora + Duration::from_secs_f64(falta.max(0.0) * 8.0 / self.bps))
    }
}

/// O que chega da conexão com a nuvem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventoDaNuvem {
    /// O ICE e o DTLS com a nuvem ligaram: a mídia pode passar.
    Ligou,
    /// Um quadro inteiro de uma faixa assinada, ainda cifrado.
    Quadro {
        /// O `mid` da faixa nesta conexão (o que a nuvem deu na assinatura).
        mid: String,
        /// Vídeo ou som.
        trilha: Trilha,
        /// O instante do quadro, no relógio da mídia (90 kHz o vídeo, 48 kHz o som).
        tempo: u64,
        /// O número de sequência RTP do último pacote do quadro, estendido (não
        /// volta a zero). Na voz, um pacote por quadro: um salto é perda, e o
        /// silêncio (DTX) não salta.
        sequencia: u64,
        /// **Nada se perdeu entre o quadro anterior desta faixa e este.**
        contiguo: bool,
        /// Os bytes do quadro.
        bytes: Arc<[u8]>,
    },
    /// Alguém pediu um quadro-chave do vídeo que esta conexão publica, pelo
    /// PLI ou pelo FIR que a nuvem repassou.
    PediramChave {
        /// O `mid` da faixa de vídeo publicada.
        mid: String,
    },
    /// A conexão com a nuvem caiu (o ICE desligou, ou o `str0m` parou). Nada
    /// mais passa por ela: quem usa volta ao caminho de hoje.
    Caiu,
}

/// O que deu errado numa negociação.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroDaNuvem {
    /// O SDP não se lê, ou o `str0m` não o aceitou.
    #[error("o SDP da nuvem foi recusado: {0}")]
    Sdp(String),
    /// O SDP passa do teto do fio 15.
    #[error("o SDP da nuvem passa do teto")]
    SdpGrande,
    /// Já há uma oferta desta conexão esperando resposta: uma negociação por vez.
    #[error("já há uma oferta esperando resposta")]
    OfertaPendente,
    /// Uma resposta chegou sem oferta nenhuma esperando.
    #[error("nenhuma oferta esperando resposta")]
    SemOferta,
    /// Nada a oferecer (nenhuma faixa pedida).
    #[error("nenhuma faixa para oferecer")]
    NadaAOferecer,
    /// A conexão acabou.
    #[error("a conexão com a nuvem acabou")]
    Fechada,
}

/// Uma oferta para publicar faixas, que vai à nuvem (pelo `NuvemPublicar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfertaDaNuvem {
    /// O SDP da oferta.
    pub sdp: String,
    /// O `mid` de cada faixa oferecida, na ordem pedida.
    pub mids: Vec<String>,
}

enum Pedido {
    Abrir {
        resposta: oneshot::Sender<Result<String, ErroDaNuvem>>,
    },
    Oferecer {
        trilhas: Vec<Trilha>,
        resposta: oneshot::Sender<Result<OfertaDaNuvem, ErroDaNuvem>>,
    },
    AceitarResposta {
        sdp: String,
        resposta: oneshot::Sender<Result<(), ErroDaNuvem>>,
    },
    Responder {
        sdp: String,
        desfazer: bool,
        resposta: oneshot::Sender<Result<(String, Vec<Trilha>), ErroDaNuvem>>,
    },
    Mandar {
        mid: Mid,
        tempo: u64,
        bytes: Arc<[u8]>,
    },
    PedirChave {
        mid: Mid,
    },
    TaxaDesejada(u64),
    SemearEstimativa(u64),
    Fechar,
}

/// O que a tarefa e os punhos dividem.
#[derive(Debug, Default)]
struct Comum {
    estimativa_bps: AtomicU64,
    recebidos: AtomicU64,
    enviados: AtomicU64,
    na_fila: AtomicUsize,
    ligada: AtomicBool,
    acabou: AtomicBool,
}

/// O lado de saída da conexão com a nuvem: negocia, manda quadros, pede
/// chave e lê os contadores. Copia-se.
#[derive(Clone)]
pub struct RemetenteDaNuvem {
    pedidos: mpsc::UnboundedSender<Pedido>,
    comum: Arc<Comum>,
}

impl std::fmt::Debug for RemetenteDaNuvem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemetenteDaNuvem")
            .field("comum", &self.comum)
            .finish()
    }
}

/// A conexão com o SFU da nuvem. Vem de [`ConexaoDaNuvem::abrir`]; largada,
/// fecha (ver «Uma sessão por conexão» no módulo).
#[derive(Debug)]
pub struct ConexaoDaNuvem {
    remetente: RemetenteDaNuvem,
    eventos: mpsc::Receiver<EventoDaNuvem>,
}

impl Drop for ConexaoDaNuvem {
    fn drop(&mut self) {
        self.remetente.fechar();
    }
}

impl ConexaoDaNuvem {
    /// Abre o socket (IPv4, porta qualquer) e a tarefa da conexão. Nada sai
    /// até a primeira negociação.
    ///
    /// # Errors
    ///
    /// O socket não abriu, ou o certificado DTLS não se gerou.
    pub async fn abrir() -> std::io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
        let _ = socket2::SockRef::from(&socket).set_recv_buffer_size(crate::BUFFER_DE_RECEPCAO);
        let _ = socket2::SockRef::from(&socket).set_send_buffer_size(crate::BUFFER_DE_ENVIO);
        let porta = socket.local_addr()?.port();
        let certificado = CertificadoDtls::efemero().map_err(std::io::Error::other)?;
        let agora = Instant::now();
        let mut config = Rtc::builder()
            .set_crypto_provider(crate::cripto::provedor())
            .set_dtls_cert(certificado.para_o_str0m())
            .clear_codecs()
            .enable_opus(true, false)
            .enable_bwe(Some(Bitrate::bps(ESTIMATIVA_INICIAL_BPS)))
            .set_reordering_timeout_video(Some(ESPERA_PELA_RETRANSMISSAO))
            .set_reordering_size_audio(0);
        // **Um H.264 só: Constrained Baseline (42e01f), packetization-mode=1.**
        // O `enable_h264` do `str0m` oferece sete, com o Baseline (42001f)
        // primeiro, e é o primeiro que o escritor usa; o WebKit não monta
        // quadro de uma faixa negociada em 42001f, e quem assistisse pelo
        // Safari não veria a tela (achado da N7, 02/12/2026). O que o
        // codificador produz cabe aqui: o OpenH264 só tem as ferramentas do
        // Constrained Baseline (mais o CABAC, ver `seele-video/src/codec.rs`).
        config.codec_config().add_h264(
            PT_DO_VIDEO.into(),
            Some(PT_DA_RETRANSMISSAO_DO_VIDEO.into()),
            true,
            PERFIL_DO_VIDEO,
        );
        let rtc = config.build(agora);
        let comum = Arc::new(Comum::default());
        let (pedidos_tx, pedidos) = mpsc::unbounded_channel();
        let (eventos_tx, eventos) = mpsc::channel(FILA_DE_RECEPCAO);
        let tarefa = Tarefa {
            rtc,
            socket,
            porta,
            local: None,
            pendente: None,
            na_pendente: None,
            tipos: HashMap::new(),
            furos: HashMap::new(),
            insistencias: HashMap::new(),
            ritmo: Ritmo::novo(TETO_DO_RITMO_DO_VIDEO_BPS, agora),
            comum: Arc::clone(&comum),
            eventos: eventos_tx,
        };
        tokio::spawn(tarefa.rodar(pedidos));
        Ok(Self {
            remetente: RemetenteDaNuvem {
                pedidos: pedidos_tx,
                comum,
            },
            eventos,
        })
    }

    /// Um punho só de saída desta conexão.
    #[must_use]
    pub fn remetente(&self) -> RemetenteDaNuvem {
        self.remetente.clone()
    }

    /// O próximo evento. `None` quando a conexão acabou.
    pub async fn receber(&mut self) -> Option<EventoDaNuvem> {
        self.eventos.recv().await
    }
}

impl RemetenteDaNuvem {
    async fn perguntar<T>(
        &self,
        pedido: impl FnOnce(oneshot::Sender<Result<T, ErroDaNuvem>>) -> Pedido,
    ) -> Result<T, ErroDaNuvem> {
        let (tx, rx) = oneshot::channel();
        self.pedidos
            .send(pedido(tx))
            .map_err(|_| ErroDaNuvem::Fechada)?;
        rx.await.map_err(|_| ErroDaNuvem::Fechada)?
    }

    /// A oferta de abertura da sessão (o `NuvemAbrir`): só um canal de dados,
    /// que nunca leva nada. Ela existe para o ICE e o DTLS com a nuvem ligarem
    /// logo na abertura, antes de qualquer faixa: o fio 15 não leva uma oferta
    /// vazia, e a Cloudflare recusa fechar faixas (425) de uma sessão ainda
    /// não ligada. Fica esperando [`Self::aceitar_resposta`] (o `NuvemAberta`).
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::OfertaPendente`] se outra oferta ainda espera resposta.
    pub async fn abrir(&self) -> Result<String, ErroDaNuvem> {
        self.perguntar(|resposta| Pedido::Abrir { resposta }).await
    }

    /// Uma oferta que acrescenta uma faixa de saída para cada trilha pedida
    /// (o `NuvemPublicar`). Fica esperando [`Self::aceitar_resposta`].
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::OfertaPendente`] se outra oferta ainda espera resposta;
    /// [`ErroDaNuvem::NadaAOferecer`] sem trilhas.
    pub async fn oferecer(&self, trilhas: &[Trilha]) -> Result<OfertaDaNuvem, ErroDaNuvem> {
        let trilhas = trilhas.to_vec();
        self.perguntar(|resposta| Pedido::Oferecer { trilhas, resposta })
            .await
    }

    /// A resposta da nuvem à última oferta (o `NuvemPublicada`).
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::SemOferta`], ou o SDP recusado.
    pub async fn aceitar_resposta(&self, sdp: &str) -> Result<(), ErroDaNuvem> {
        let sdp = sdp.to_owned();
        self.perguntar(|resposta| Pedido::AceitarResposta { sdp, resposta })
            .await
    }

    /// Responde a uma oferta da nuvem (o `NuvemAssinar`, quando ela acrescenta
    /// as faixas assinadas) e devolve a resposta (o `NuvemResposta`).
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::OfertaPendente`] se uma oferta desta conexão ainda
    /// espera resposta; o SDP recusado.
    pub async fn responder(&self, oferta: &str) -> Result<String, ErroDaNuvem> {
        let sdp = oferta.to_owned();
        self.perguntar(|resposta| Pedido::Responder {
            sdp,
            desfazer: false,
            resposta,
        })
        .await
        .map(|(resposta, _)| resposta)
    }

    /// Como [`Self::responder`], mas como o «par educado» do ADR 0075: com uma
    /// oferta de publicação desta conexão esperando resposta (a colisão de um
    /// `NuvemPublicar` com um `NuvemAssinar`), ela é **desfeita**, a da nuvem é
    /// respondida, e as trilhas que estavam na oferta desfeita voltam, para
    /// quem chama oferecê-las de novo ([`Self::oferecer`]). Sem oferta
    /// pendente, as trilhas voltam vazias.
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::OfertaPendente`] se a pendente é a de abertura (a nuvem
    /// não oferece antes de abrir a sessão); o SDP recusado.
    pub async fn responder_desfazendo(
        &self,
        oferta: &str,
    ) -> Result<(String, Vec<Trilha>), ErroDaNuvem> {
        let sdp = oferta.to_owned();
        self.perguntar(|resposta| Pedido::Responder {
            sdp,
            desfazer: true,
            resposta,
        })
        .await
    }

    /// Manda um quadro (já cifrado) pela faixa publicada `mid`. Nunca espera.
    /// `tempo` no relógio da mídia (90 kHz o vídeo, 48 kHz o som).
    ///
    /// # Errors
    ///
    /// [`Recusa`]: grande demais, fila cheia, ou a conexão acabou.
    pub fn mandar(&self, mid: &str, tempo: u64, bytes: Arc<[u8]>) -> Result<(), Recusa> {
        if bytes.len() > MAX_QUADRO {
            return Err(Recusa::Grande);
        }
        if self.comum.acabou.load(Ordering::Relaxed) {
            return Err(Recusa::Fechada);
        }
        if self.comum.na_fila.fetch_add(1, Ordering::Relaxed) >= FILA_DE_MIDIA {
            self.comum.na_fila.fetch_sub(1, Ordering::Relaxed);
            return Err(Recusa::Cheia);
        }
        self.pedidos
            .send(Pedido::Mandar {
                mid: Mid::from(mid),
                tempo,
                bytes,
            })
            .map_err(|_| Recusa::Fechada)
    }

    /// Pede à nuvem um quadro-chave de uma faixa de vídeo assinada (PLI). A
    /// nuvem repassa só uma parte: quem assiste pede também pelo controle.
    pub fn pedir_chave(&self, mid: &str) {
        let _ = self.pedidos.send(Pedido::PedirChave {
            mid: Mid::from(mid),
        });
    }

    /// Diz à estimativa de banda até onde vale a pena procurar.
    pub fn taxa_desejada(&self, bps: u64) {
        let _ = self.pedidos.send(Pedido::TaxaDesejada(bps));
    }

    /// Recomeça a estimativa de banda deste valor (o começo de uma transmissão).
    pub fn semear_estimativa(&self, bps: u64) {
        let _ = self.pedidos.send(Pedido::SemearEstimativa(bps));
    }

    /// A banda de saída até a nuvem, pela estimativa (TWCC). `None` enquanto
    /// nenhum retorno chegou.
    #[must_use]
    pub fn estimativa_bps(&self) -> Option<u64> {
        let bps = self.comum.estimativa_bps.load(Ordering::Relaxed);
        (bps > 0).then_some(bps)
    }

    /// Os bytes UDP que chegaram da nuvem até agora (o `NuvemRecebido`).
    #[must_use]
    pub fn bytes_recebidos(&self) -> u64 {
        self.comum.recebidos.load(Ordering::Relaxed)
    }

    /// Os bytes UDP que saíram para a nuvem até agora.
    #[must_use]
    pub fn bytes_enviados(&self) -> u64 {
        self.comum.enviados.load(Ordering::Relaxed)
    }

    /// O ICE e o DTLS com a nuvem estão ligados.
    #[must_use]
    pub fn ligada(&self) -> bool {
        self.comum.ligada.load(Ordering::Relaxed) && !self.acabou()
    }

    /// A conexão acabou (fechada, ou caiu).
    #[must_use]
    pub fn acabou(&self) -> bool {
        self.comum.acabou.load(Ordering::Relaxed)
    }

    /// Fecha a conexão: o `Rtc` desliga e o socket fecha. Nada mais sai.
    pub fn fechar(&self) {
        self.comum.acabou.store(true, Ordering::Relaxed);
        let _ = self.pedidos.send(Pedido::Fechar);
    }
}

/// Um pedido de quadro-chave que insiste no PLI ([`PLI_DE_NOVO_A_CADA`]).
#[derive(Debug, Clone, Copy)]
struct Insistencia {
    /// Depois disto, desiste ([`INSISTIR_NO_PLI_POR`]).
    ate: Instant,
    /// Quando o PLI sai de novo.
    proximo: Instant,
}

/// A tarefa dona do `Rtc` e do socket.
struct Tarefa {
    rtc: Rtc,
    socket: UdpSocket,
    porta: u16,
    /// O candidato local, escolhido contra o primeiro candidato IPv4 da nuvem.
    local: Option<SocketAddr>,
    pendente: Option<SdpPendingOffer>,
    /// O que a oferta pendente acrescentava: `None` na de abertura.
    na_pendente: Option<Vec<(Mid, Trilha)>>,
    tipos: HashMap<Mid, MediaKind>,
    /// Um quadro de vídeo da faixa foi largado por fila cheia: o próximo dela
    /// não é contíguo.
    furos: HashMap<Mid, bool>,
    /// As faixas assinadas que esperam um quadro-chave pedido: até quando
    /// insistir no PLI, e quando ele sai de novo.
    insistencias: HashMap<Mid, Insistencia>,
    ritmo: Ritmo,
    comum: Arc<Comum>,
    eventos: mpsc::Sender<EventoDaNuvem>,
}

impl Tarefa {
    async fn rodar(mut self, mut pedidos: mpsc::UnboundedReceiver<Pedido>) {
        let mut buffer = vec![0_u8; 2048];
        loop {
            let agora = Instant::now();
            self.insistir(agora);
            let _ = self.rtc.handle_input(Input::Timeout(agora));
            let Some(prazo) = self.drenar().await else {
                break;
            };
            let mut acordar = prazo.min(agora + Duration::from_millis(100));
            if let Some(proximo) = self.insistencias.values().map(|i| i.proximo).min() {
                acordar = acordar.min(proximo);
            }
            self.soltar_o_ritmo().await;
            if let Some(proximo) = self.ritmo.proximo(Instant::now()) {
                acordar = acordar.min(proximo);
            }
            tokio::select! {
                pronto = self.socket.readable() => {
                    if pronto.is_err() {
                        break;
                    }
                    self.ler(&mut buffer);
                }
                pedido = pedidos.recv() => {
                    let Some(pedido) = pedido else { break };
                    if !self.atender(pedido) {
                        break;
                    }
                }
                () = self.eventos.closed() => break,
                () = tokio::time::sleep_until(tokio::time::Instant::from_std(acordar)) => {}
            }
        }
        self.rtc.disconnect();
        self.comum.acabou.store(true, Ordering::Relaxed);
        self.comum.ligada.store(false, Ordering::Relaxed);
    }

    /// Lê o que chegou no socket, sem esperar.
    fn ler(&mut self, buffer: &mut [u8]) {
        for _ in 0..64 {
            let Ok((tamanho, de)) = self.socket.try_recv_from(buffer) else {
                break;
            };
            self.comum
                .recebidos
                .fetch_add(tamanho as u64, Ordering::Relaxed);
            let Some(local) = self.local else { continue };
            let Some(dados) = buffer.get(..tamanho) else {
                continue;
            };
            if let Ok(recebido) = Receive::new(Protocol::Udp, de, local, dados) {
                let _ = self
                    .rtc
                    .handle_input(Input::Receive(Instant::now(), recebido));
            }
        }
    }

    /// Tira tudo o que o `Rtc` tem a dizer. `None` se ele parou.
    async fn drenar(&mut self) -> Option<Instant> {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(quando)) => return Some(quando),
                Ok(Output::Transmit(t)) => {
                    if t.contents.len() > PEQUENO_PARA_O_RITMO {
                        self.ritmo.guardar(t.destination, t.contents.to_vec());
                    } else {
                        self.enviar(t.destination, &t.contents).await;
                    }
                }
                Ok(Output::Event(evento)) => {
                    if !self.evento(evento) {
                        return None;
                    }
                }
                Err(erro) => {
                    tracing::debug!(%erro, "a conexão com a nuvem parou");
                    let _ = self.eventos.try_send(EventoDaNuvem::Caiu);
                    return None;
                }
            }
        }
    }

    async fn soltar_o_ritmo(&mut self) {
        if self.ritmo.vazio() {
            return;
        }
        for (destino, dados) in self.ritmo.liberar(Instant::now()) {
            self.enviar(destino, &dados).await;
        }
    }

    async fn enviar(&self, destino: SocketAddr, dados: &[u8]) {
        if !destino.is_ipv4() {
            return;
        }
        self.comum
            .enviados
            .fetch_add(dados.len() as u64, Ordering::Relaxed);
        let _ = self.socket.send_to(dados, destino).await;
    }

    /// Um evento do `Rtc`. `false` se a conexão acabou.
    fn evento(&mut self, evento: Event) -> bool {
        match evento {
            Event::Connected => {
                self.comum.ligada.store(true, Ordering::Relaxed);
                let _ = self.eventos.try_send(EventoDaNuvem::Ligou);
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                tracing::debug!("o ICE com a nuvem desligou");
                let _ = self.eventos.try_send(EventoDaNuvem::Caiu);
                return false;
            }
            Event::MediaAdded(m) => {
                self.tipos.insert(m.mid, m.kind);
            }
            Event::MediaData(dados) => {
                let Some(tipo) = self.tipos.get(&dados.mid) else {
                    return true;
                };
                let video = *tipo == MediaKind::Video;
                if matches!(dados.codec_extra, CodecExtra::H264(e) if e.is_keyframe) {
                    self.insistencias.remove(&dados.mid);
                }
                let furo = self.furos.entry(dados.mid).or_insert(false);
                let evento = EventoDaNuvem::Quadro {
                    mid: dados.mid.to_string(),
                    trilha: if video { Trilha::Video } else { Trilha::Som },
                    tempo: dados.time.numer(),
                    sequencia: **dados.seq_range.end(),
                    contiguo: dados.contiguous && !(*furo && video),
                    bytes: dados.data,
                };
                let entrou = self.eventos.try_send(evento).is_ok();
                if video {
                    *furo = !entrou;
                }
            }
            Event::KeyframeRequest(pedido) => {
                let _ = self.eventos.try_send(EventoDaNuvem::PediramChave {
                    mid: pedido.mid.to_string(),
                });
            }
            Event::EgressBitrateEstimate(BweKind::Twcc { estimate, .. }) => {
                self.comum
                    .estimativa_bps
                    .store(estimate.as_u64().max(1), Ordering::Relaxed);
            }
            _ => {}
        }
        true
    }

    /// Manda um PLI na faixa assinada `mid`.
    fn pli(&mut self, mid: Mid) {
        if let Some(mut escritor) = self.rtc.writer(mid) {
            let _ = escritor.request_keyframe(None, KeyframeRequestKind::Pli);
        }
    }

    /// O PLI de novo nas faixas cuja vez chegou; as que passaram do prazo
    /// desistem.
    fn insistir(&mut self, agora: Instant) {
        self.insistencias.retain(|_, i| agora < i.ate);
        let vez: Vec<Mid> = self
            .insistencias
            .iter_mut()
            .filter(|(_, i)| i.proximo <= agora)
            .map(|(mid, i)| {
                i.proximo = agora + PLI_DE_NOVO_A_CADA;
                *mid
            })
            .collect();
        for mid in vez {
            self.pli(mid);
        }
    }

    /// Um pedido de quem usa. `false` para fechar.
    fn atender(&mut self, pedido: Pedido) -> bool {
        match pedido {
            Pedido::Abrir { resposta } => {
                let _ = resposta.send(self.abrir());
            }
            Pedido::Oferecer { trilhas, resposta } => {
                let _ = resposta.send(self.oferecer(&trilhas));
            }
            Pedido::AceitarResposta { sdp, resposta } => {
                let _ = resposta.send(self.aceitar_resposta(&sdp));
            }
            Pedido::Responder {
                sdp,
                desfazer,
                resposta,
            } => {
                let _ = resposta.send(self.responder(&sdp, desfazer));
            }
            Pedido::Mandar { mid, tempo, bytes } => {
                self.comum.na_fila.fetch_sub(1, Ordering::Relaxed);
                self.escrever(mid, tempo, bytes);
            }
            Pedido::PedirChave { mid } => {
                // Um pedido no meio de uma insistência não a estende nem
                // manda um PLI a mais: o próximo sai na vez dele.
                if !self.insistencias.contains_key(&mid) {
                    let agora = Instant::now();
                    self.pli(mid);
                    self.insistencias.insert(
                        mid,
                        Insistencia {
                            ate: agora + INSISTIR_NO_PLI_POR,
                            proximo: agora + PLI_DE_NOVO_A_CADA,
                        },
                    );
                }
            }
            Pedido::TaxaDesejada(bps) => {
                self.rtc.bwe().set_desired_bitrate(Bitrate::bps(bps));
            }
            Pedido::SemearEstimativa(bps) => {
                self.rtc.bwe().reset(Bitrate::bps(bps));
                self.comum
                    .estimativa_bps
                    .store(bps.max(1), Ordering::Relaxed);
            }
            Pedido::Fechar => return false,
        }
        true
    }

    fn abrir(&mut self) -> Result<String, ErroDaNuvem> {
        if self.pendente.is_some() {
            return Err(ErroDaNuvem::OfertaPendente);
        }
        let mut mudanca = self.rtc.sdp_api();
        mudanca.add_channel(ROTULO_DA_ABERTURA.to_owned());
        let (oferta, pendente) = mudanca.apply().ok_or(ErroDaNuvem::NadaAOferecer)?;
        self.pendente = Some(pendente);
        self.na_pendente = None;
        Ok(oferta.to_sdp_string())
    }

    fn oferecer(&mut self, trilhas: &[Trilha]) -> Result<OfertaDaNuvem, ErroDaNuvem> {
        if self.pendente.is_some() {
            return Err(ErroDaNuvem::OfertaPendente);
        }
        if trilhas.is_empty() {
            return Err(ErroDaNuvem::NadaAOferecer);
        }
        let mut mudanca = self.rtc.sdp_api();
        let mut mids = Vec::with_capacity(trilhas.len());
        for trilha in trilhas {
            let tipo = match trilha {
                Trilha::Video => MediaKind::Video,
                Trilha::Som => MediaKind::Audio,
            };
            let mid = mudanca.add_media(tipo, Direction::SendOnly, None, None, None);
            mids.push((mid, tipo));
        }
        let (oferta, pendente) = mudanca.apply().ok_or(ErroDaNuvem::NadaAOferecer)?;
        self.pendente = Some(pendente);
        self.na_pendente = Some(
            mids.iter()
                .map(|(m, _)| *m)
                .zip(trilhas.iter().copied())
                .collect(),
        );
        for (mid, tipo) in &mids {
            self.tipos.insert(*mid, *tipo);
        }
        Ok(OfertaDaNuvem {
            sdp: oferta.to_sdp_string(),
            mids: mids.iter().map(|(m, _)| m.to_string()).collect(),
        })
    }

    fn aceitar_resposta(&mut self, sdp: &str) -> Result<(), ErroDaNuvem> {
        if sdp.len() > MAX_SDP {
            return Err(ErroDaNuvem::SdpGrande);
        }
        let pendente = self.pendente.take().ok_or(ErroDaNuvem::SemOferta)?;
        self.na_pendente = None;
        let sdp = candidatos_para_o_str0m(sdp);
        let resposta =
            SdpAnswer::from_sdp_string(&sdp).map_err(|e| ErroDaNuvem::Sdp(e.to_string()))?;
        self.rtc
            .sdp_api()
            .accept_answer(pendente, resposta)
            .map_err(|e| ErroDaNuvem::Sdp(e.to_string()))?;
        self.escolher_o_candidato_local(&sdp);
        Ok(())
    }

    fn responder(
        &mut self,
        sdp: &str,
        desfazer: bool,
    ) -> Result<(String, Vec<Trilha>), ErroDaNuvem> {
        if sdp.len() > MAX_SDP {
            return Err(ErroDaNuvem::SdpGrande);
        }
        // Lida antes de desfazer qualquer coisa: uma oferta ilegível não
        // custa a pendente.
        let sdp = candidatos_para_o_str0m(sdp);
        let oferta =
            SdpOffer::from_sdp_string(&sdp).map_err(|e| ErroDaNuvem::Sdp(e.to_string()))?;
        let mut desfeitas = Vec::new();
        if self.pendente.is_some() {
            let Some(na_pendente) = self.na_pendente.clone().filter(|_| desfazer) else {
                return Err(ErroDaNuvem::OfertaPendente);
            };
            self.na_pendente = None;
            // O `accept_offer` do str0m invalida a oferta pendente; os `mid`s
            // que ela acrescentava nunca foram negociados e somem.
            for (mid, trilha) in na_pendente {
                self.tipos.remove(&mid);
                desfeitas.push(trilha);
            }
            self.pendente = None;
        }
        let resposta = self
            .rtc
            .sdp_api()
            .accept_offer(oferta)
            .map_err(|e| ErroDaNuvem::Sdp(e.to_string()))?;
        self.escolher_o_candidato_local(&sdp);
        Ok((resposta.to_sdp_string(), desfeitas))
    }

    /// O primeiro SDP da nuvem com um candidato IPv4 decide o candidato local:
    /// o endereço desta máquina na rota até ele, na porta do socket.
    fn escolher_o_candidato_local(&mut self, sdp: &str) {
        if self.local.is_some() {
            return;
        }
        let Some(ip) = candidatos_ipv4(sdp).into_iter().find_map(ip_na_rota_ate) else {
            return;
        };
        let local = SocketAddr::new(ip, self.porta);
        if let Ok(candidato) = Candidate::host(local, "udp") {
            if self.rtc.add_local_candidate(candidato).is_some() {
                self.local = Some(local);
            }
        }
    }

    fn escrever(&mut self, mid: Mid, tempo: u64, bytes: Arc<[u8]>) {
        let Some(tipo) = self.tipos.get(&mid).copied() else {
            return;
        };
        let (codec, relogio) = match tipo {
            MediaKind::Video => (Codec::H264, Frequency::NINETY_KHZ),
            MediaKind::Audio => (Codec::Opus, Frequency::FORTY_EIGHT_KHZ),
        };
        // O empacotador do `str0m` devolve erro para um quadro que não é
        // Annex B (ver `midia.rs`): lixo custa o quadro, e só ele.
        if tipo == MediaKind::Video && !annex_b_valido(&bytes) {
            return;
        }
        let Some(escritor) = self.rtc.writer(mid) else {
            return;
        };
        let Some(pt) = escritor
            .payload_params()
            .find(|p| p.spec().codec == codec)
            .map(|p| p.pt())
        else {
            return;
        };
        let _ = escritor.write(pt, Instant::now(), MediaTime::new(tempo, relogio), bytes);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_candidato_da_cloudflare_vira_um_que_o_str0m_le() {
        let da_cloudflare = "v=0\r\na=candidate:1 1 udp 2130706431 203.0.113.7 3478 typ host ufrag ab12 generation 0\r\na=mid:0\r\n";
        let normalizado = candidatos_para_o_str0m(da_cloudflare);
        assert_eq!(
            normalizado,
            "v=0\r\na=candidate:1 1 udp 2130706431 203.0.113.7 3478 typ host generation 0 ufrag ab12\r\na=mid:0\r\n"
        );
        // Uma linha que não é candidato passa como está, com ou sem `\r`.
        assert_eq!(candidatos_para_o_str0m("a=mid:0\n"), "a=mid:0\n");
        assert_eq!(candidatos_para_o_str0m("a=mid:0"), "a=mid:0");
        // Uma extensão que o str0m não conhece sai.
        assert_eq!(
            candidatos_para_o_str0m("a=candidate:1 1 udp 1 10.0.0.1 9 typ host foo bar ufrag x\n"),
            "a=candidate:1 1 udp 1 10.0.0.1 9 typ host ufrag x\n"
        );
    }

    #[test]
    fn o_candidato_normalizado_e_lido_pelo_str0m() {
        // A prova: na ordem da Cloudflare, o str0m não acha candidato nenhum.
        let corpo = |candidato: &str| {
            format!(
                "v=0\r\no=- 1 2 IN IP4 0.0.0.0\r\ns=-\r\nt=0 0\r\na=ice-lite\r\n\
                 a=group:BUNDLE 0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\nc=IN IP4 0.0.0.0\r\n\
                 a=ice-ufrag:abcd\r\na=ice-pwd:abcdefghijklmnopqrstuvwx\r\n\
                 a=fingerprint:sha-256 {}\r\na=setup:passive\r\na=mid:0\r\na=sendonly\r\n\
                 a=rtcp-mux\r\na=rtpmap:111 opus/48000/2\r\n{candidato}\r\n",
                ["AB"; 32].join(":")
            )
        };
        let cru =
            "a=candidate:1 1 udp 2130706431 203.0.113.7 3478 typ host ufrag abcd generation 0";
        // Uma linha que o str0m não leu como candidato volta como veio (um
        // atributo desconhecido); uma lida volta reescrita por ele, que não
        // escreve o `generation`.
        let tem_candidato = |sdp: &str| {
            SdpOffer::from_sdp_string(sdp)
                .map(|o| {
                    o.to_sdp_string()
                        .contains("203.0.113.7 3478 typ host ufrag abcd\r\n")
                })
                .unwrap_or(false)
        };
        assert!(
            !tem_candidato(&corpo(cru)),
            "o str0m mudou: reveja a normalização"
        );
        assert!(tem_candidato(&candidatos_para_o_str0m(&corpo(cru))));
    }

    #[test]
    fn so_os_candidatos_udp_ipv4_contam() {
        let sdp = "a=candidate:1 1 udp 1 2001:db8::1 3478 typ host\r\n\
                   a=candidate:2 1 UDP 1 198.51.100.4 3478 typ host ufrag a generation 0\r\n\
                   a=candidate:3 1 tcp 1 198.51.100.5 443 typ host tcptype passive\r\n\
                   a=candidate:4 1 udp 1 abc.local 9 typ host\r\n\
                   a=candidate:5 1 udp 1 198.51.100.6 5000 typ host\r\n\
                   a=mid:0\r\n";
        assert_eq!(
            candidatos_ipv4(sdp),
            vec![
                SocketAddr::from(([198, 51, 100, 4], 3478)),
                SocketAddr::from(([198, 51, 100, 6], 5000)),
            ]
        );
        assert!(candidatos_ipv4("a=candidate:1 1 udp\r\n").is_empty());
    }

    #[test]
    fn o_candidato_local_e_o_da_rota_e_e_ipv4() {
        let ip = ip_na_rota_ate(SocketAddr::from(([127, 0, 0, 1], 9))).unwrap();
        assert_eq!(ip, IpAddr::from([127, 0, 0, 1]));
    }

    /// Uma chave de 120 KiB em pacotes de 1.200 bytes sai espalhada no teto,
    /// e não numa rajada: a janela de NACK de quem recebe alcança o que se
    /// perdeu (a prova, rodada 2).
    #[test]
    fn o_ritmo_espalha_a_chave_no_teto() {
        let inicio = Instant::now();
        let mut ritmo = Ritmo::novo(TETO_DO_RITMO_DO_VIDEO_BPS, inicio);
        let destino = SocketAddr::from(([127, 0, 0, 1], 9));
        for _ in 0..100 {
            ritmo.guardar(destino, vec![0; 1200]);
        }
        let mut agora = inicio;
        let mut saidos = 0_usize;
        let mut bytes_nos_primeiros_33ms = 0_usize;
        while !ritmo.vazio() {
            let saem = ritmo.liberar(agora);
            if agora.duration_since(inicio) < Duration::from_millis(33) {
                bytes_nos_primeiros_33ms += saem.iter().map(|(_, d)| d.len()).sum::<usize>();
            }
            saidos += saem.len();
            agora = ritmo
                .proximo(agora)
                .unwrap_or(agora)
                .max(agora + Duration::from_micros(100));
        }
        assert_eq!(saidos, 100);
        let levou = agora.duration_since(inicio);
        // 120.000 bytes a 9 Mbit/s: ~107 ms.
        assert!(levou >= Duration::from_millis(95), "{levou:?}");
        assert!(levou <= Duration::from_millis(130), "{levou:?}");
        // No primeiro intervalo de NACK, menos de um terço da chave saiu.
        assert!(
            bytes_nos_primeiros_33ms < 40_000,
            "{bytes_nos_primeiros_33ms}"
        );
    }

    #[test]
    fn o_ritmo_nao_segura_o_que_cabe_na_folga() {
        let inicio = Instant::now();
        let mut ritmo = Ritmo::novo(TETO_DO_RITMO_DO_VIDEO_BPS, inicio);
        let destino = SocketAddr::from(([127, 0, 0, 1], 9));
        // Depois de um tempo parado, o balde está cheio: uma folga inteira sai.
        let depois = inicio + Duration::from_secs(1);
        ritmo.guardar(destino, vec![0; 1200]);
        assert_eq!(ritmo.liberar(depois).len(), 1);
        assert!(ritmo.proximo(depois).is_none());
        // Um datagrama maior que a folga sai com o balde cheio.
        let mut ritmo = Ritmo::novo(1_000_000, inicio);
        ritmo.guardar(destino, vec![0; 2000]);
        assert_eq!(ritmo.liberar(depois).len(), 1);
    }
}
