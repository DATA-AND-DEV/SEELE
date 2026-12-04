//! O pouco de HTTP que o agente e o controlador dividem: ler o pedido com
//! teto, responder JSON, e servir conexões com prazo.

use std::convert::Infallible;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{json, Value};

/// O prazo para o cabeçalho de um pedido chegar.
const PRAZO_DO_CABECALHO: Duration = Duration::from_secs(10);

/// Um pedido já lido.
#[derive(Debug, Clone)]
pub struct Pedido {
    /// `GET`, `POST`…
    pub metodo: String,
    /// O caminho, sem a consulta.
    pub caminho: String,
    /// Os cabeçalhos que interessam, em minúsculas: `authorization`,
    /// `x-forwarded-for`.
    pub autorizacao: Option<String>,
    /// O `X-Forwarded-For`, quando veio.
    pub encaminhado_por: Option<String>,
    /// Quem conectou.
    pub de: SocketAddr,
    /// O corpo.
    pub corpo: Vec<u8>,
}

/// Uma resposta JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct Resposta {
    /// O status.
    pub status: u16,
    /// O corpo.
    pub corpo: Value,
}

impl Resposta {
    /// Sucesso, ou qualquer status, com um corpo.
    #[must_use]
    pub fn json(status: u16, corpo: Value) -> Self {
        Self { status, corpo }
    }

    /// Uma recusa: `{"erro": codigo}`.
    #[must_use]
    pub fn erro(status: u16, codigo: &str) -> Self {
        Self {
            status,
            corpo: json!({ "erro": codigo }),
        }
    }
}

async fn ler(pedido: Request<Incoming>, de: SocketAddr, teto: usize) -> Result<Pedido, Resposta> {
    let metodo = pedido.method().as_str().to_owned();
    let caminho = pedido.uri().path().to_owned();
    let cabecalho = |nome: &str| {
        pedido
            .headers()
            .get(nome)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let autorizacao = cabecalho("authorization");
    let encaminhado_por = cabecalho("x-forwarded-for");
    let corpo = Limited::new(pedido.into_body(), teto)
        .collect()
        .await
        .map_err(|_| Resposta::erro(413, "corpo_grande_demais"))?
        .to_bytes()
        .to_vec();
    Ok(Pedido {
        metodo,
        caminho,
        autorizacao,
        encaminhado_por,
        de,
        corpo,
    })
}

fn montar(resposta: Resposta) -> Response<Full<Bytes>> {
    let corpo = serde_json::to_vec(&resposta.corpo).unwrap_or_default();
    Response::builder()
        .status(resposta.status)
        .header("content-type", "application/json")
        .header("cache-control", "no-store")
        .body(Full::new(Bytes::from(corpo)))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

/// Serve uma conexão já aceita (TCP ou TLS): cada pedido, lido com `teto`,
/// vai a `tratar`.
pub async fn servir_conexao<C, F, Fut>(conexao: C, de: SocketAddr, teto: usize, tratar: Arc<F>)
where
    C: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    F: Fn(Pedido) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Resposta> + Send + 'static,
{
    let servico = service_fn(move |pedido: Request<Incoming>| {
        let tratar = Arc::clone(&tratar);
        async move {
            let resposta = match ler(pedido, de, teto).await {
                Ok(pedido) => tratar(pedido).await,
                Err(recusa) => recusa,
            };
            Ok::<_, Infallible>(montar(resposta))
        }
    });
    let _ = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(PRAZO_DO_CABECALHO)
        .serve_connection(TokioIo::new(conexao), servico)
        .await;
}

/// Lê um corpo JSON, ou responde 400 `pedido_invalido`.
///
/// # Errors
///
/// O corpo não é o JSON esperado.
pub fn corpo_json<T: serde::de::DeserializeOwned>(pedido: &Pedido) -> Result<T, Resposta> {
    serde_json::from_slice(&pedido.corpo).map_err(|_| Resposta::erro(400, "pedido_invalido"))
}
