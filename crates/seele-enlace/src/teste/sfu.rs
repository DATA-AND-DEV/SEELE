//! **Um SFU de teste que imita o Cloudflare Realtime**, para provar a voz e a
//! tela pela nuvem de ponta a ponta sem a Cloudflare real (N2 do plano
//! `docs/superpowers/plans/2026-12-02-voz-e-tela-pela-nuvem.md`). Só com a
//! feature `sfu-de-teste`, que nunca entra no produto.
//!
//! # O que ele é
//!
//! Um `Rtc` do str0m por sessão, todas num socket UDP só em 127.0.0.1 (como a
//! Cloudflare, que atende todo mundo pelo mesmo endereço), e o subconjunto da
//! API HTTPS do Realtime que o produto usa, servido por `hyper` em HTTP/1.1
//! na mesma máquina:
//!
//! | Método e caminho (sob [`SfuDeTeste::url`])     | Código | O que faz                                          |
//! |------------------------------------------------|--------|----------------------------------------------------|
//! | `POST /apps/{app}/sessions/new`                | 201    | abre a sessão; com `sessionDescription`, responde  |
//! | `POST /apps/{app}/sessions/{s}/tracks/new`     | 200    | `local`: dá nome a faixas; `remote`: assina        |
//! | `PUT  /apps/{app}/sessions/{s}/renegotiate`    | 200    | a resposta de quem assinou (ou uma oferta nova)    |
//! | `PUT  /apps/{app}/sessions/{s}/tracks/close`   | 200    | fecha faixas (à força, ou renegociando)            |
//! | `GET  /apps/{app}/sessions/{s}`                | 200    | as faixas da sessão                                |
//!
//! Os nomes dos campos dos corpos são os da documentação da Cloudflare,
//! **conferidos em 02/12/2026** na página
//! <https://developers.cloudflare.com/realtime/sfu/https-api/> (modificada em
//! 22/09/2026) e no esquema dela (`realtime-api-2024-05-21.yaml`, versão
//! `1.0`): `sessionId`, `sessionDescription` (`type` e `sdp`), `tracks`
//! (`location`, `mid`, `trackName`, `sessionId`), `requiresImmediateRenegotiation`,
//! `force`, `status`, e `errorCode`/`errorDescription` no pedido e em cada
//! faixa. O `sessions/new` responde **201**, como lá. O que a documentação não
//! diz, e por isso aqui é escolha nossa (a conferir com a Cloudflare real na
//! prova, N1): um segredo errado é **401**, um app ou uma sessão que não
//! existem são **404**, um corpo que não se lê é **400**, todos com
//! `errorCode` e `errorDescription`.
//!
//! A autenticação é `Authorization: Bearer <segredo>`, como lá.
//!
//! # O repasse é de pacotes RTP, como numa SFU
//!
//! As sessões rodam no **modo RTP** do str0m: o que chega de quem publica é
//! repassado pacote a pacote a quem assina, **sem desempacotar** o quadro —
//! que é o que a Cloudflare faz, e o que a cifra de ponta a ponta precisa (um
//! quadro cifrado não sobreviveria a um SFU que o remontasse). O tipo de carga
//! é traduzido pelo codec de cada lado; a sequência, o tempo e a marca seguem
//! os de quem publica; das extensões de cabeçalho seguem só as da mídia (o
//! nível do áudio, a orientação e o tipo de conteúdo do vídeo, o instante de
//! captura). Os pedidos de quadro-chave (PLI, FIR) de quem assina vão a quem
//! publica. O vídeo responde aos NACKs de quem assina pelo cache do str0m.
//!
//! # O que fica de fora (e o produto não usa)
//!
//! Simulcast, `autoDiscover`, faixas bidirecionais, canais de dados pela
//! Cloudflare, `tracks/update`, e assinar com uma oferta de quem assina (aqui
//! quem oferece é sempre o SFU, que é o fluxo do desenho): esses pedidos
//! recebem 400 com `errorCode`.
//!
//! # Para os testes
//!
//! [`SfuDeTeste::bytes_entregues`] soma **todo** byte UDP que o SFU mandou
//! (RTP, RTCP, STUN e DTLS), porque é a saída da Cloudflare que ela cobra;
//! [`SfuDeTeste::cargas_vistas`] guarda as cargas RTP que passaram, já
//! decifradas do SRTP (que é de salto a salto), para o teste «a Cloudflare
//! nunca vê nada decifrável»; [`SfuDeTeste::derrubar`] faz a API responder 503
//! e o socket de mídia parar de vez, que é a Cloudflare sumindo no meio.

use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::format::PayloadParams;
use str0m::media::{Direction, KeyframeRequestKind, MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{ExtensionValues, RtpPacket, RtpWrite};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use super::config_de_rtc_cru;

/// Quantas cargas RTP o SFU guarda para [`SfuDeTeste::cargas_vistas`]: as mais
/// recentes. Uma tela a 6 Mbps em pacotes de 1200 bytes são ~600 por segundo;
/// isto cobre os últimos segundos de qualquer teste.
pub const CARGAS_GUARDADAS: usize = 8192;

/// O maior corpo de pedido que o SFU lê. Um SDP do produto tem no máximo
/// 16 KiB (o teto do fio 15); sobra.
const CORPO_MAXIMO: usize = 64 * 1024;

/// O SFU de teste. Sobe com [`SfuDeTeste::subir`] e cai com o valor.
pub struct SfuDeTeste {
    url: String,
    app_id: String,
    segredo: String,
    comum: Arc<Comum>,
    tarefas: Vec<JoinHandle<()>>,
}

impl std::fmt::Debug for SfuDeTeste {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // O segredo fica de fora, como ficaria o de verdade.
        f.debug_struct("SfuDeTeste")
            .field("url", &self.url)
            .field("app_id", &self.app_id)
            .field("midia", &self.comum.midia)
            .field("derrubado", &self.comum.derrubado.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Drop for SfuDeTeste {
    fn drop(&mut self) {
        for tarefa in &self.tarefas {
            tarefa.abort();
        }
    }
}

/// O que as tarefas do SFU dividem.
struct Comum {
    app_id: String,
    segredo: String,
    /// O endereço do socket de mídia: o candidato de toda sessão.
    midia: SocketAddr,
    estado: Mutex<Estado>,
    derrubado: AtomicBool,
    bytes_entregues: AtomicU64,
    cargas: Mutex<VecDeque<Vec<u8>>>,
    /// Acorda a tarefa de mídia depois de uma mudança pela API (uma oferta
    /// aceita quer mandar STUN já) ou de [`SfuDeTeste::derrubar`].
    acordar: Notify,
}

impl Comum {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        // Um pânico com a trava na mão é um teste que já falhou; o estado
        // continua servindo para o resto dele cair com a mensagem certa.
        self.estado
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn guardar_carga(&self, carga: &[u8]) {
        let mut cargas = self
            .cargas
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cargas.len() >= CARGAS_GUARDADAS {
            cargas.pop_front();
        }
        cargas.push_back(carga.to_vec());
    }
}

impl SfuDeTeste {
    /// Sobe o SFU em 127.0.0.1: o socket de mídia e o HTTP, cada um numa porta
    /// escolhida pelo sistema, com um App ID e um segredo sorteados.
    ///
    /// # Panics
    ///
    /// Se um dos dois sockets não abrir: é ajudante de teste.
    #[allow(clippy::expect_used)]
    pub async fn subir() -> Self {
        let loopback = SocketAddr::from(([127, 0, 0, 1], 0));
        let midia = UdpSocket::bind(loopback)
            .await
            .expect("o socket de mídia do SFU de teste");
        let http = TcpListener::bind(loopback)
            .await
            .expect("o socket HTTP do SFU de teste");
        let endereco_http = http.local_addr().expect("o endereço do HTTP");
        let endereco_midia = midia.local_addr().expect("o endereço da mídia");

        let app_id = hex_sorteado(16);
        let segredo = hex_sorteado(32);
        let comum = Arc::new(Comum {
            app_id: app_id.clone(),
            segredo: segredo.clone(),
            midia: endereco_midia,
            estado: Mutex::new(Estado::default()),
            derrubado: AtomicBool::new(false),
            bytes_entregues: AtomicU64::new(0),
            cargas: Mutex::new(VecDeque::new()),
            acordar: Notify::new(),
        });
        let tarefas = vec![
            tokio::spawn(atender(http, Arc::clone(&comum))),
            tokio::spawn(repassar(midia, Arc::clone(&comum))),
        ];
        Self {
            url: format!("http://{endereco_http}/v1"),
            app_id,
            segredo,
            comum,
            tarefas,
        }
    }

    /// A base da API, o equivalente a `https://rtc.live.cloudflare.com/v1`:
    /// `http://127.0.0.1:<porta>/v1`. Os caminhos seguem dela
    /// (`{url}/apps/{app_id}/sessions/new`).
    #[must_use]
    pub fn url(&self) -> String {
        self.url.clone()
    }

    /// O App ID deste SFU (32 dígitos hexadecimais, como os da Cloudflare).
    #[must_use]
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// O segredo do app (o `Bearer` dos pedidos).
    #[must_use]
    pub fn segredo(&self) -> &str {
        &self.segredo
    }

    /// Todo byte UDP que o SFU mandou até agora: a saída que a Cloudflare
    /// cobra (a entrada é grátis lá). Conta o que foi aos assinantes e também
    /// o RTCP, o STUN e o DTLS de todas as sessões.
    #[must_use]
    pub fn bytes_entregues(&self) -> u64 {
        self.comum.bytes_entregues.load(Ordering::Relaxed)
    }

    /// As últimas [`CARGAS_GUARDADAS`] cargas RTP que chegaram ao SFU, na
    /// ordem de chegada, já sem o SRTP (que é de salto a salto): é o que a
    /// Cloudflare poderia ler. Pacotes vazios (o enchimento da estimativa de
    /// banda) não entram.
    #[must_use]
    pub fn cargas_vistas(&self) -> Vec<Vec<u8>> {
        self.comum
            .cargas
            .lock()
            .map(|c| c.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// A Cloudflare some: a API passa a responder 503 a tudo e o socket de
    /// mídia para de vez (não repassa, não responde STUN, não manda nada).
    /// Não tem volta.
    pub fn derrubar(&self) {
        self.comum.derrubado.store(true, Ordering::Release);
        self.comum.acordar.notify_one();
    }
}

/// `bytes` bytes sorteados, em hexadecimal minúsculo.
fn hex_sorteado(bytes: usize) -> String {
    let mut texto = String::with_capacity(bytes * 2);
    for _ in 0..bytes {
        let _ = write!(texto, "{:02x}", rand::random::<u8>());
    }
    texto
}

// --------------------------------------------------------------------------
// o estado: as sessões e as faixas
// --------------------------------------------------------------------------

#[derive(Default)]
struct Estado {
    sessoes: HashMap<String, Sessao>,
}

/// Uma faixa que esta sessão publica (recebe de quem está do outro lado).
struct FaixaLocal {
    nome: String,
    mid: Mid,
}

/// Uma faixa que esta sessão assina (manda a quem está do outro lado).
struct FaixaRemota {
    mid: Mid,
    /// A sessão que publica.
    sessao: String,
    /// O nome da faixa lá.
    nome: String,
    /// A negociação desta faixa acabou: só então o SFU repassa.
    negociada: bool,
}

struct Sessao {
    rtc: Rtc,
    /// A oferta que o SFU fez e espera a resposta (pelo `renegotiate`).
    pendente: Option<SdpPendingOffer>,
    locais: Vec<FaixaLocal>,
    remotas: Vec<FaixaRemota>,
}

impl Sessao {
    fn nova(midia: SocketAddr) -> Result<Self, Falha> {
        let mut rtc = config_de_rtc_cru().set_rtp_mode(true).build(Instant::now());
        let candidato = Candidate::host(midia, "udp")
            .map_err(|e| Falha::interna(format!("candidato do SFU: {e}")))?;
        rtc.add_local_candidate(candidato);
        Ok(Self {
            rtc,
            pendente: None,
            locais: Vec::new(),
            remotas: Vec::new(),
        })
    }

    fn aceitar_oferta(&mut self, descricao: &Descricao) -> Result<Descricao, Falha> {
        if self.pendente.is_some() {
            return Err(Falha::pedido(
                "negotiation_pending",
                "o SFU fez uma oferta e ainda espera a resposta pelo renegotiate",
            ));
        }
        let oferta = SdpOffer::from_sdp_string(&descricao.sdp)
            .map_err(|e| Falha::pedido("invalid_sdp", format!("a oferta não se lê: {e}")))?;
        let resposta = self
            .rtc
            .sdp_api()
            .accept_offer(oferta)
            .map_err(|e| Falha::pedido("invalid_sdp", format!("a oferta foi recusada: {e}")))?;
        Ok(Descricao::resposta(resposta.to_sdp_string()))
    }
}

// --------------------------------------------------------------------------
// os corpos, com os nomes da documentação da Cloudflare
// --------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Descricao {
    #[serde(rename = "type")]
    tipo: String,
    sdp: String,
}

impl Descricao {
    fn oferta(sdp: String) -> Self {
        Self {
            tipo: "offer".to_owned(),
            sdp,
        }
    }

    fn resposta(sdp: String) -> Self {
        Self {
            tipo: "answer".to_owned(),
            sdp,
        }
    }

    fn exigir(&self, tipo: &str) -> Result<(), Falha> {
        if self.tipo == tipo {
            Ok(())
        } else {
            Err(Falha::pedido(
                "invalid_sdp_type",
                format!(
                    "esperava uma descrição do tipo «{tipo}», veio «{}»",
                    self.tipo
                ),
            ))
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PedidoDeSessao {
    session_description: Option<Descricao>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RespostaDeSessao {
    session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_description: Option<Descricao>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Lugar {
    Local,
    Remote,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FaixaPedida {
    location: Lugar,
    mid: Option<String>,
    track_name: Option<String>,
    session_id: Option<String>,
    simulcast: Option<serde_json::Value>,
    bidirectional_media_stream: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PedidoDeFaixas {
    session_description: Option<Descricao>,
    tracks: Vec<FaixaPedida>,
    #[serde(default)]
    auto_discover: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct FaixaRespondida {
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<Lugar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    track_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_description: Option<String>,
}

impl FaixaRespondida {
    fn erro(mid: Option<String>, codigo: &'static str, descricao: impl Into<String>) -> Self {
        Self {
            mid,
            error_code: Some(codigo),
            error_description: Some(descricao.into()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RespostaDeFaixas {
    requires_immediate_renegotiation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_description: Option<Descricao>,
    tracks: Vec<FaixaRespondida>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PedidoDeRenegociacao {
    session_description: Descricao,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct RespostaDeRenegociacao {
    #[serde(skip_serializing_if = "Option::is_none")]
    session_description: Option<Descricao>,
}

#[derive(Debug, Deserialize)]
struct FaixaAFechar {
    mid: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PedidoDeFechar {
    tracks: Vec<FaixaAFechar>,
    #[serde(default)]
    force: bool,
    session_description: Option<Descricao>,
}

#[derive(Debug, Serialize)]
struct RetratoDaSessao {
    tracks: Vec<FaixaRespondida>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CorpoDeErro {
    error_code: &'static str,
    error_description: String,
}

/// Um pedido que não deu certo: o código HTTP e o corpo de erro.
#[derive(Debug)]
struct Falha {
    codigo: StatusCode,
    erro: &'static str,
    descricao: String,
}

impl Falha {
    fn pedido(erro: &'static str, descricao: impl Into<String>) -> Self {
        Self {
            codigo: StatusCode::BAD_REQUEST,
            erro,
            descricao: descricao.into(),
        }
    }

    fn sem_sessao(id: &str) -> Self {
        Self {
            codigo: StatusCode::NOT_FOUND,
            erro: "session_not_found",
            descricao: format!("a sessão «{id}» não existe"),
        }
    }

    fn interna(descricao: impl Into<String>) -> Self {
        Self {
            codigo: StatusCode::INTERNAL_SERVER_ERROR,
            erro: "internal_error",
            descricao: descricao.into(),
        }
    }
}

// --------------------------------------------------------------------------
// o HTTP
// --------------------------------------------------------------------------

async fn atender(ouvinte: TcpListener, comum: Arc<Comum>) {
    loop {
        let Ok((conexao, _)) = ouvinte.accept().await else {
            continue;
        };
        let comum = Arc::clone(&comum);
        tokio::spawn(async move {
            let atendimento = service_fn(move |pedido| {
                let comum = Arc::clone(&comum);
                async move { Ok::<_, Infallible>(responder(&comum, pedido).await) }
            });
            if let Err(erro) = http1::Builder::new()
                .serve_connection(TokioIo::new(conexao), atendimento)
                .await
            {
                tracing::debug!(%erro, "conexão HTTP do SFU de teste caiu");
            }
        });
    }
}

fn em_json<T: Serialize>(codigo: StatusCode, corpo: &T) -> Response<Full<Bytes>> {
    let bytes = serde_json::to_vec(corpo).unwrap_or_default();
    let mut resposta = Response::new(Full::new(Bytes::from(bytes)));
    *resposta.status_mut() = codigo;
    resposta
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    resposta
}

fn de_falha(falha: &Falha) -> Response<Full<Bytes>> {
    tracing::debug!(?falha, "o SFU de teste recusou um pedido");
    em_json(
        falha.codigo,
        &CorpoDeErro {
            error_code: falha.erro,
            error_description: falha.descricao.clone(),
        },
    )
}

async fn responder(comum: &Comum, pedido: Request<Incoming>) -> Response<Full<Bytes>> {
    match tratar(comum, pedido).await {
        Ok(resposta) => resposta,
        Err(falha) => de_falha(&falha),
    }
}

/// A rota de um pedido, já sem o `/v1/apps/{app}/sessions`.
enum Rota<'a> {
    Nova,
    Faixas(&'a str),
    Renegociar(&'a str),
    Fechar(&'a str),
    Retrato(&'a str),
}

async fn tratar(comum: &Comum, pedido: Request<Incoming>) -> Result<Response<Full<Bytes>>, Falha> {
    if comum.derrubado.load(Ordering::Acquire) {
        return Err(Falha {
            codigo: StatusCode::SERVICE_UNAVAILABLE,
            erro: "service_unavailable",
            descricao: "o SFU de teste foi derrubado".to_owned(),
        });
    }

    let autorizado = pedido
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|dado| dado == comum.segredo);
    if !autorizado {
        return Err(Falha {
            codigo: StatusCode::UNAUTHORIZED,
            erro: "unauthorized",
            descricao: "falta o segredo do app, ou ele está errado".to_owned(),
        });
    }

    let metodo = pedido.method().clone();
    let caminho = pedido.uri().path().to_owned();
    let nao_ha = || Falha {
        codigo: StatusCode::NOT_FOUND,
        erro: "not_found",
        descricao: format!("{metodo} {caminho} não existe"),
    };
    let resto = caminho
        .strip_prefix("/v1/apps/")
        .and_then(|r| r.strip_prefix(comum.app_id.as_str()))
        .and_then(|r| r.strip_prefix("/sessions/"))
        .ok_or_else(nao_ha)?;
    let partes: Vec<&str> = resto.split('/').collect();
    let rota = match (&metodo, partes.as_slice()) {
        (&Method::POST, ["new"]) => Rota::Nova,
        (&Method::POST, [s, "tracks", "new"]) => Rota::Faixas(s),
        (&Method::PUT, [s, "renegotiate"]) => Rota::Renegociar(s),
        (&Method::PUT, [s, "tracks", "close"]) => Rota::Fechar(s),
        (&Method::GET, [s]) => Rota::Retrato(s),
        _ => return Err(nao_ha()),
    };

    let corpo = Limited::new(pedido.into_body(), CORPO_MAXIMO)
        .collect()
        .await
        .map_err(|e| Falha::pedido("invalid_request", format!("o corpo não se leu: {e}")))?
        .to_bytes();

    let resposta = match rota {
        Rota::Nova => {
            let pedido: PedidoDeSessao = ler_ou_vazio(&corpo)?;
            em_json(StatusCode::CREATED, &nova_sessao(comum, pedido)?)
        }
        Rota::Faixas(sessao) => em_json(StatusCode::OK, &faixas(comum, sessao, ler(&corpo)?)?),
        Rota::Renegociar(sessao) => {
            em_json(StatusCode::OK, &renegociar(comum, sessao, ler(&corpo)?)?)
        }
        Rota::Fechar(sessao) => em_json(StatusCode::OK, &fechar(comum, sessao, ler(&corpo)?)?),
        Rota::Retrato(sessao) => em_json(StatusCode::OK, &retrato(comum, sessao)?),
    };
    // Uma oferta aceita ou uma faixa nova quer mandar algo já.
    comum.acordar.notify_one();
    Ok(resposta)
}

fn ler<T: serde::de::DeserializeOwned>(corpo: &[u8]) -> Result<T, Falha> {
    serde_json::from_slice(corpo)
        .map_err(|e| Falha::pedido("invalid_request", format!("o corpo não é o esperado: {e}")))
}

fn ler_ou_vazio<T: serde::de::DeserializeOwned + Default>(corpo: &[u8]) -> Result<T, Falha> {
    if corpo.iter().all(u8::is_ascii_whitespace) {
        Ok(T::default())
    } else {
        ler(corpo)
    }
}

// --------------------------------------------------------------------------
// as rotas
// --------------------------------------------------------------------------

fn nova_sessao(comum: &Comum, pedido: PedidoDeSessao) -> Result<RespostaDeSessao, Falha> {
    let mut sessao = Sessao::nova(comum.midia)?;
    let resposta = match &pedido.session_description {
        Some(descricao) => {
            descricao.exigir("offer")?;
            Some(sessao.aceitar_oferta(descricao)?)
        }
        None => None,
    };
    let id = hex_sorteado(16);
    comum.estado().sessoes.insert(id.clone(), sessao);
    Ok(RespostaDeSessao {
        session_id: id,
        session_description: resposta,
    })
}

fn faixas(comum: &Comum, id: &str, pedido: PedidoDeFaixas) -> Result<RespostaDeFaixas, Falha> {
    if pedido.tracks.is_empty() {
        return Err(Falha::pedido("invalid_request", "nenhuma faixa no pedido"));
    }
    if pedido.auto_discover {
        return Err(Falha::pedido(
            "not_supported",
            "o SFU de teste não faz autoDiscover",
        ));
    }
    if pedido
        .tracks
        .iter()
        .any(|f| f.simulcast.is_some() || f.bidirectional_media_stream == Some(true))
    {
        return Err(Falha::pedido(
            "not_supported",
            "o SFU de teste não faz simulcast nem faixa bidirecional",
        ));
    }
    let locais = pedido.tracks.iter().all(|f| f.location == Lugar::Local);
    let remotas = pedido.tracks.iter().all(|f| f.location == Lugar::Remote);
    let mut estado = comum.estado();
    if !estado.sessoes.contains_key(id) {
        return Err(Falha::sem_sessao(id));
    }
    if locais {
        publicar(&mut estado, id, pedido)
    } else if remotas {
        assinar(&mut estado, id, &pedido)
    } else {
        Err(Falha::pedido(
            "not_supported",
            "o SFU de teste não mistura faixas locais e remotas no mesmo pedido",
        ))
    }
}

/// Faixas `local`: quem está do outro lado manda mídia por estes mids, e elas
/// ganham nome. Com uma oferta, ela é aceita antes; sem, os mids já têm de
/// ter sido negociados.
fn publicar(
    estado: &mut Estado,
    id: &str,
    pedido: PedidoDeFaixas,
) -> Result<RespostaDeFaixas, Falha> {
    let sessao = estado
        .sessoes
        .get_mut(id)
        .ok_or_else(|| Falha::sem_sessao(id))?;
    let resposta = match &pedido.session_description {
        Some(descricao) => {
            descricao.exigir("offer")?;
            Some(sessao.aceitar_oferta(descricao)?)
        }
        None => None,
    };
    let mut respondidas = Vec::with_capacity(pedido.tracks.len());
    for faixa in pedido.tracks {
        let (Some(mid), Some(nome)) = (faixa.mid, faixa.track_name) else {
            respondidas.push(FaixaRespondida::erro(
                None,
                "invalid_track",
                "uma faixa local precisa de mid e trackName",
            ));
            continue;
        };
        let negociada = sessao
            .rtc
            .media(Mid::from(mid.as_str()))
            .is_some_and(|m| m.direction().is_receiving());
        if !negociada {
            respondidas.push(FaixaRespondida::erro(
                Some(mid),
                "invalid_mid",
                "nenhuma mídia de envio com este mid foi negociada",
            ));
            continue;
        }
        if sessao.locais.iter().any(|f| f.nome == nome) {
            respondidas.push(FaixaRespondida::erro(
                Some(mid),
                "duplicate_track_name",
                format!("a faixa «{nome}» já existe nesta sessão"),
            ));
            continue;
        }
        sessao.locais.push(FaixaLocal {
            nome: nome.clone(),
            mid: Mid::from(mid.as_str()),
        });
        respondidas.push(FaixaRespondida {
            location: Some(Lugar::Local),
            mid: Some(mid),
            track_name: Some(nome),
            session_id: Some(id.to_owned()),
            ..FaixaRespondida::default()
        });
    }
    Ok(RespostaDeFaixas {
        requires_immediate_renegotiation: false,
        session_description: resposta,
        tracks: respondidas,
    })
}

/// Faixas `remote`: esta sessão passa a receber faixas publicadas em outras.
/// O SFU acrescenta uma mídia de envio por faixa e oferece; a resposta vem
/// pelo `renegotiate`.
fn assinar(
    estado: &mut Estado,
    id: &str,
    pedido: &PedidoDeFaixas,
) -> Result<RespostaDeFaixas, Falha> {
    if pedido.session_description.is_some() {
        return Err(Falha::pedido(
            "not_supported",
            "no SFU de teste quem oferece as faixas remotas é o SFU",
        ));
    }
    // Primeiro o que se assina (de outras sessões, que não se mexem), depois a
    // mudança nesta.
    let mut achadas = Vec::with_capacity(pedido.tracks.len());
    for faixa in &pedido.tracks {
        let (Some(origem), Some(nome)) = (&faixa.session_id, &faixa.track_name) else {
            achadas.push(Err(FaixaRespondida::erro(
                None,
                "invalid_track",
                "uma faixa remota precisa de sessionId e trackName",
            )));
            continue;
        };
        let tipo = estado.sessoes.get(origem).and_then(|s| {
            let local = s.locais.iter().find(|f| &f.nome == nome)?;
            s.rtc.media(local.mid).map(str0m::media::Media::kind)
        });
        achadas.push(match tipo {
            Some(tipo) => Ok((origem.clone(), nome.clone(), tipo)),
            None => Err(FaixaRespondida {
                session_id: Some(origem.clone()),
                track_name: Some(nome.clone()),
                ..FaixaRespondida::erro(
                    None,
                    "track_not_found",
                    format!("a sessão «{origem}» não publica uma faixa «{nome}»"),
                )
            }),
        });
    }

    let sessao = estado
        .sessoes
        .get_mut(id)
        .ok_or_else(|| Falha::sem_sessao(id))?;
    if sessao.pendente.is_some() && achadas.iter().any(Result::is_ok) {
        return Err(Falha::pedido(
            "negotiation_pending",
            "a oferta anterior do SFU ainda espera a resposta pelo renegotiate",
        ));
    }
    let mut mudanca = sessao.rtc.sdp_api();
    let mut respondidas = Vec::with_capacity(achadas.len());
    let mut novas = Vec::new();
    for achada in achadas {
        match achada {
            Ok((origem, nome, tipo)) => {
                let mid = mudanca.add_media(
                    tipo,
                    Direction::SendOnly,
                    Some(origem.clone()),
                    Some(nome.clone()),
                    None,
                );
                respondidas.push(FaixaRespondida {
                    location: Some(Lugar::Remote),
                    mid: Some(mid.to_string()),
                    track_name: Some(nome.clone()),
                    session_id: Some(origem.clone()),
                    ..FaixaRespondida::default()
                });
                novas.push(FaixaRemota {
                    mid,
                    sessao: origem,
                    nome,
                    negociada: false,
                });
            }
            Err(respondida) => respondidas.push(respondida),
        }
    }
    let oferta = mudanca.apply();
    let session_description = match oferta {
        Some((oferta, pendente)) => {
            sessao.pendente = Some(pendente);
            sessao.remotas.extend(novas);
            Some(Descricao::oferta(oferta.to_sdp_string()))
        }
        None => None,
    };
    Ok(RespostaDeFaixas {
        requires_immediate_renegotiation: session_description.is_some(),
        session_description,
        tracks: respondidas,
    })
}

fn renegociar(
    comum: &Comum,
    id: &str,
    pedido: PedidoDeRenegociacao,
) -> Result<RespostaDeRenegociacao, Falha> {
    let mut estado = comum.estado();
    let sessao = estado
        .sessoes
        .get_mut(id)
        .ok_or_else(|| Falha::sem_sessao(id))?;
    let descricao = pedido.session_description;
    if descricao.tipo == "offer" {
        return Ok(RespostaDeRenegociacao {
            session_description: Some(sessao.aceitar_oferta(&descricao)?),
        });
    }
    descricao.exigir("answer")?;
    let pendente = sessao.pendente.take().ok_or_else(|| {
        Falha::pedido(
            "no_pending_offer",
            "o SFU não fez oferta nenhuma a esta sessão",
        )
    })?;
    let resposta = SdpAnswer::from_sdp_string(&descricao.sdp)
        .map_err(|e| Falha::pedido("invalid_sdp", format!("a resposta não se lê: {e}")))?;
    sessao
        .rtc
        .sdp_api()
        .accept_answer(pendente, resposta)
        .map_err(|e| Falha::pedido("invalid_sdp", format!("a resposta foi recusada: {e}")))?;
    for remota in &mut sessao.remotas {
        remota.negociada = true;
    }
    Ok(RespostaDeRenegociacao::default())
}

fn fechar(comum: &Comum, id: &str, pedido: PedidoDeFechar) -> Result<RespostaDeFaixas, Falha> {
    if pedido.tracks.is_empty() {
        return Err(Falha::pedido("invalid_request", "nenhuma faixa a fechar"));
    }
    let mut estado = comum.estado();
    let sessao = estado
        .sessoes
        .get_mut(id)
        .ok_or_else(|| Falha::sem_sessao(id))?;
    if let Some(descricao) = &pedido.session_description {
        descricao.exigir("offer")?;
    }
    let renegociar_pelo_sfu = !pedido.force && pedido.session_description.is_none();
    if renegociar_pelo_sfu && sessao.pendente.is_some() {
        return Err(Falha::pedido(
            "negotiation_pending",
            "a oferta anterior do SFU ainda espera a resposta pelo renegotiate",
        ));
    }

    // Tirar das contas para o repasse parar já, com ou sem renegociação.
    let mut respondidas = Vec::with_capacity(pedido.tracks.len());
    let mut fechados = Vec::new();
    for faixa in pedido.tracks {
        let mid = Mid::from(faixa.mid.as_str());
        let antes = sessao.locais.len() + sessao.remotas.len();
        sessao.locais.retain(|f| f.mid != mid);
        sessao.remotas.retain(|f| f.mid != mid);
        if sessao.locais.len() + sessao.remotas.len() == antes {
            respondidas.push(FaixaRespondida::erro(
                Some(faixa.mid),
                "close_track_error",
                "a faixa não existe ou já foi fechada",
            ));
        } else {
            fechados.push(mid);
            respondidas.push(FaixaRespondida {
                mid: Some(faixa.mid),
                ..FaixaRespondida::default()
            });
        }
    }

    let session_description = if pedido.force {
        None
    } else if let Some(descricao) = &pedido.session_description {
        Some(sessao.aceitar_oferta(descricao)?)
    } else if fechados.is_empty() {
        None
    } else {
        let mut mudanca = sessao.rtc.sdp_api();
        for mid in &fechados {
            mudanca.stop_media(*mid);
        }
        mudanca.apply().map(|(oferta, pendente)| {
            sessao.pendente = Some(pendente);
            Descricao::oferta(oferta.to_sdp_string())
        })
    };
    let requires_immediate_renegotiation = session_description
        .as_ref()
        .is_some_and(|d| d.tipo == "offer");
    Ok(RespostaDeFaixas {
        requires_immediate_renegotiation,
        session_description,
        tracks: respondidas,
    })
}

fn retrato(comum: &Comum, id: &str) -> Result<RetratoDaSessao, Falha> {
    let estado = comum.estado();
    let sessao = estado
        .sessoes
        .get(id)
        .ok_or_else(|| Falha::sem_sessao(id))?;
    let mut faixas: Vec<FaixaRespondida> = sessao
        .locais
        .iter()
        .map(|f| FaixaRespondida {
            location: Some(Lugar::Local),
            mid: Some(f.mid.to_string()),
            track_name: Some(f.nome.clone()),
            status: Some("active"),
            ..FaixaRespondida::default()
        })
        .collect();
    faixas.extend(sessao.remotas.iter().map(|f| {
        let viva = estado
            .sessoes
            .get(&f.sessao)
            .is_some_and(|s| s.locais.iter().any(|l| l.nome == f.nome));
        FaixaRespondida {
            location: Some(Lugar::Remote),
            mid: Some(f.mid.to_string()),
            track_name: Some(f.nome.clone()),
            session_id: Some(f.sessao.clone()),
            status: Some(if viva && f.negociada {
                "active"
            } else {
                "inactive"
            }),
            ..FaixaRespondida::default()
        }
    }));
    Ok(RetratoDaSessao { tracks: faixas })
}

// --------------------------------------------------------------------------
// a mídia: o socket, as sessões e o repasse
// --------------------------------------------------------------------------

/// Um pacote que chegou numa faixa publicada e vai a quem a assina.
struct Repasse {
    sessao: String,
    nome: String,
    tipo: MediaKind,
    parametros: PayloadParams,
    pacote: RtpPacket,
}

/// Um pedido de quadro-chave de quem assina, para quem publica.
struct PedidoDeQuadro {
    sessao: String,
    nome: String,
    tipo: KeyframeRequestKind,
}

async fn repassar(socket: UdpSocket, comum: Arc<Comum>) {
    let local = comum.midia;
    let mut buffer = vec![0_u8; 2048];
    loop {
        if comum.derrubado.load(Ordering::Acquire) {
            return;
        }
        let (envios, proximo) = comum.estado().girar(&comum, Instant::now());
        for (destino, dados) in envios {
            if socket.send_to(&dados, destino).await.is_ok() {
                comum
                    .bytes_entregues
                    .fetch_add(dados.len() as u64, Ordering::Relaxed);
            }
        }
        let espera = proximo
            .map_or(Duration::from_millis(50), |p| {
                p.saturating_duration_since(Instant::now())
            })
            .min(Duration::from_millis(50));

        tokio::select! {
            recebido = socket.recv_from(&mut buffer) => {
                let Ok((tamanho, de)) = recebido else { continue };
                if comum.derrubado.load(Ordering::Acquire) {
                    return;
                }
                let Some(bytes) = buffer.get(..tamanho) else { continue };
                let Ok(conteudo) = Receive::new(Protocol::Udp, de, local, bytes) else {
                    continue;
                };
                let entrada = Input::Receive(Instant::now(), conteudo);
                let mut estado = comum.estado();
                if let Some(sessao) = estado.sessoes.values_mut().find(|s| s.rtc.accepts(&entrada)) {
                    if let Err(erro) = sessao.rtc.handle_input(entrada) {
                        tracing::debug!(%erro, "uma sessão do SFU de teste recusou um datagrama");
                    }
                }
            }
            () = tokio::time::sleep(espera) => {}
            () = comum.acordar.notified() => {}
        }
    }
}

impl Estado {
    /// Faz o tempo andar em todas as sessões, junta o que elas querem mandar
    /// e repassa a mídia, até ninguém ter mais nada a fazer agora. Devolve os
    /// datagramas a mandar e quando voltar.
    fn girar(
        &mut self,
        comum: &Comum,
        agora: Instant,
    ) -> (Vec<(SocketAddr, Vec<u8>)>, Option<Instant>) {
        let mut envios = Vec::new();
        let mut proximo: Option<Instant> = None;
        for sessao in self.sessoes.values_mut() {
            if sessao.rtc.is_alive() {
                let _ = sessao.rtc.handle_input(Input::Timeout(agora));
            }
        }
        // Um repasse escrito numa sessão só sai no próximo `poll_output`
        // dela: daí a volta, até nada mais ser escrito. O teto é só contra
        // um laço que não termina.
        for _ in 0..16 {
            let mut repasses = Vec::new();
            let mut pedidos = Vec::new();
            for (id, sessao) in &mut self.sessoes {
                if let Some(quando) =
                    sessao.drenar(id, comum, &mut envios, &mut repasses, &mut pedidos)
                {
                    proximo = Some(proximo.map_or(quando, |p| p.min(quando)));
                }
            }
            if repasses.is_empty() && pedidos.is_empty() {
                break;
            }
            for repasse in &repasses {
                self.entregar(repasse);
            }
            for pedido in &pedidos {
                self.pedir_quadro(pedido);
            }
        }
        (envios, proximo)
    }

    fn entregar(&mut self, repasse: &Repasse) {
        for (id, sessao) in &mut self.sessoes {
            if *id == repasse.sessao {
                continue;
            }
            let mids: Vec<Mid> = sessao
                .remotas
                .iter()
                .filter(|f| f.negociada && f.sessao == repasse.sessao && f.nome == repasse.nome)
                .map(|f| f.mid)
                .collect();
            for mid in mids {
                sessao.escrever(mid, repasse);
            }
        }
    }

    fn pedir_quadro(&mut self, pedido: &PedidoDeQuadro) {
        let Some(sessao) = self.sessoes.get_mut(&pedido.sessao) else {
            return;
        };
        let Some(mid) = sessao
            .locais
            .iter()
            .find(|f| f.nome == pedido.nome)
            .map(|f| f.mid)
        else {
            return;
        };
        if let Some(fluxo) = sessao.rtc.direct_api().stream_rx_by_mid(mid, None) {
            fluxo.request_keyframe(pedido.tipo);
        }
    }
}

impl Sessao {
    /// Tira tudo o que o `Rtc` tem agora: os datagramas, os pacotes das
    /// faixas publicadas e os pedidos de quadro das assinadas. Devolve o
    /// próximo prazo.
    fn drenar(
        &mut self,
        id: &str,
        comum: &Comum,
        envios: &mut Vec<(SocketAddr, Vec<u8>)>,
        repasses: &mut Vec<Repasse>,
        pedidos: &mut Vec<PedidoDeQuadro>,
    ) -> Option<Instant> {
        loop {
            if !self.rtc.is_alive() {
                return None;
            }
            match self.rtc.poll_output() {
                Ok(Output::Timeout(quando)) => return Some(quando),
                Ok(Output::Transmit(envio)) => {
                    envios.push((envio.destination, envio.contents.to_vec()));
                }
                Ok(Output::Event(Event::RtpPacket(pacote))) => {
                    if !pacote.payload.is_empty() {
                        comum.guardar_carga(&pacote.payload);
                    }
                    if let Some(repasse) = self.repasse(id, pacote) {
                        repasses.push(repasse);
                    }
                }
                Ok(Output::Event(Event::KeyframeRequest(pedido))) => {
                    if let Some(faixa) = self.remotas.iter().find(|f| f.mid == pedido.mid) {
                        pedidos.push(PedidoDeQuadro {
                            sessao: faixa.sessao.clone(),
                            nome: faixa.nome.clone(),
                            tipo: pedido.kind,
                        });
                    }
                }
                Ok(Output::Event(_)) => {}
                Err(erro) => {
                    tracing::debug!(%erro, sessao = id, "uma sessão do SFU de teste caiu");
                    self.rtc.disconnect();
                    return None;
                }
            }
        }
    }

    /// O pacote que chegou, se é de uma faixa publicada com nome.
    fn repasse(&mut self, id: &str, pacote: RtpPacket) -> Option<Repasse> {
        if pacote.payload.is_empty() {
            return None;
        }
        let mid = self
            .rtc
            .direct_api()
            .stream_rx(&pacote.header.ssrc)
            .map(|fluxo| fluxo.mid())?;
        let nome = self.locais.iter().find(|f| f.mid == mid)?.nome.clone();
        let tipo = self.rtc.media(mid)?.kind();
        let parametros = *self
            .rtc
            .codec_config()
            .params()
            .iter()
            .find(|p| p.pt() == pacote.header.payload_type)?;
        Some(Repasse {
            sessao: id.to_owned(),
            nome,
            tipo,
            parametros,
            pacote,
        })
    }

    /// Escreve um pacote repassado na mídia `mid` desta sessão.
    fn escrever(&mut self, mid: Mid, repasse: &Repasse) {
        let Some(pt) = self
            .rtc
            .codec_config()
            .match_params(repasse.parametros)
            .map(PayloadParams::pt)
        else {
            tracing::debug!(%mid, "o codec do pacote não foi negociado com quem assina");
            return;
        };
        let pacote = &repasse.pacote;
        let cabecalho = &pacote.header;
        // Só as extensões da mídia: as de transporte (TWCC, tempo de envio)
        // são deste salto, e o mid e o rid o str0m põe pelos desta sessão.
        let extensoes = ExtensionValues {
            audio_level: cabecalho.ext_vals.audio_level,
            voice_activity: cabecalho.ext_vals.voice_activity,
            video_orientation: cabecalho.ext_vals.video_orientation,
            video_content_type: cabecalho.ext_vals.video_content_type,
            abs_capture_time: cabecalho.ext_vals.abs_capture_time,
            ..ExtensionValues::default()
        };
        let mut direto = self.rtc.direct_api();
        let Some(fluxo) = direto.stream_tx_by_mid(mid, None) else {
            return;
        };
        fluxo.write_rtp(
            RtpWrite::new(
                pt,
                pacote.seq_no,
                cabecalho.timestamp,
                pacote.timestamp,
                Arc::clone(&pacote.payload),
            )
            .marker(cabecalho.marker)
            .ext_vals(extensoes)
            .nackable(repasse.tipo == MediaKind::Video),
        );
    }
}
