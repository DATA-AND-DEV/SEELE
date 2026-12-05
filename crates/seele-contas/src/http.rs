//! O HTTP/1.1: aceita, lê o pedido com teto de tamanho e entrega às rotas, que
//! rodam fora do executor (o Argon2id e o SQLite bloqueiam).

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    HeaderValue, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_MAX_AGE, AUTHORIZATION, CACHE_CONTROL,
    CONTENT_TYPE, ORIGIN, VARY,
};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;

use crate::rotas;
use crate::Servico;

/// O teto do corpo de um pedido comum.
const CORPO_COMUM: usize = 64 * 1024;
/// O teto do corpo de `POST /v1/listas`.
pub(crate) const CORPO_DAS_LISTAS: usize = 4 * 1024 * 1024;
/// O teto de cada imagem da aparência de um servidor na VPS (2.0.5): a da
/// ordem do painel (decodificada da data URL) e a que a frota guarda aqui
/// (`PUT /interno/v1/imagens-de-servidor/{sha256}`). Os GIFs do dono têm de 1
/// a 3 MB.
pub(crate) const TETO_DA_IMAGEM_DO_SERVIDOR: usize = 4 * 1024 * 1024;

/// O teto do corpo de `POST /v1/servidores-na-vps/{id}/aparencia`: a ordem
/// assinada leva a imagem e o banner do servidor, cada um em data URL
/// (base64) de até [`TETO_DA_IMAGEM_DO_SERVIDOR`], e 64 KiB para o resto. Uma
/// imagem maior que o teto, mesmo dentro deste corpo, é recusada pela rota.
pub(crate) const CORPO_DA_APARENCIA: usize =
    2 * (4 * TETO_DA_IMAGEM_DO_SERVIDOR.div_ceil(3)) + 64 * 1024;

/// O teto do corpo de `PUT /v1/imagens/{id}`: a imagem de até 10 MiB e o
/// envelope do selo (`seele_conta::imagens::TETO_DA_IMAGEM_CIFRADA`, conferido
/// em `tests/imagens.rs`).
pub(crate) const CORPO_DA_IMAGEM: usize = 10 * 1024 * 1024 + 94;

/// Um pedido já lido.
#[derive(Debug)]
pub(crate) struct Pedido {
    pub(crate) metodo: String,
    pub(crate) caminho: String,
    pub(crate) consulta: Option<String>,
    pub(crate) sessao: Option<String>,
    pub(crate) ip: IpAddr,
    pub(crate) corpo: Vec<u8>,
    /// Os cabeçalhos `Seele-Frota-Carimbo` e `Seele-Frota-Assinatura`, só
    /// lidos pelas rotas `/interno/`.
    pub(crate) frota: Option<(String, String)>,
    /// Todos os cabeçalhos, só em `POST /v1/aviso-de-cobranca`: o provedor
    /// confere a assinatura dele num cabeçalho que só ele conhece.
    pub(crate) cabecalhos: Vec<(String, String)>,
}

/// Uma resposta.
#[derive(Debug)]
pub(crate) struct Resposta {
    pub(crate) status: u16,
    pub(crate) tipo: &'static str,
    pub(crate) corpo: Vec<u8>,
    /// O `Cache-Control`. Tudo é `no-store`, menos a imagem do e-mail.
    pub(crate) cache: &'static str,
}

/// O `Cache-Control` de quase tudo: nada de resposta da API em cache.
const SEM_CACHE: &str = "no-store";

/// O da resolução de um nome (`GET /v1/resolver/{nome}`): um minuto, igual
/// para todo mundo. A resposta é pública e assinada; trocar o apontamento
/// leva no máximo isso para valer.
pub(crate) const CACHE_CURTO: &str = "public, max-age=60";

/// O da Chama do e-mail: um ano, igual para todo mundo (o proxy de imagens do
/// Gmail e afins guarda e não volta a pedir). Uma Chama nova pede um nome novo.
const CACHE_LONGO: &str = "public, max-age=31536000, immutable";

/// O das imagens da aparência de um servidor (2.0.5): um ano, só no
/// navegador de quem pediu (a resposta depende da sessão). O endereço é o
/// hash dos bytes: uma imagem nova tem outro.
pub(crate) const CACHE_PRIVADO_IMUTAVEL: &str = "private, max-age=31536000, immutable";

impl Resposta {
    pub(crate) fn json(status: u16, valor: &serde_json::Value) -> Self {
        Resposta {
            status,
            tipo: "application/json; charset=utf-8",
            corpo: serde_json::to_vec(valor).unwrap_or_default(),
            cache: SEM_CACHE,
        }
    }

    pub(crate) fn erro(status: u16, codigo: &str) -> Self {
        Self::json(status, &serde_json::json!({ "erro": codigo }))
    }

    /// Sem corpo (204).
    pub(crate) fn vazia() -> Self {
        Resposta {
            status: 204,
            tipo: "text/plain; charset=utf-8",
            corpo: Vec::new(),
            cache: SEM_CACHE,
        }
    }

    /// A mesma resposta, com outro `Cache-Control`.
    pub(crate) fn com_cache(mut self, cache: &'static str) -> Self {
        self.cache = cache;
        self
    }

    pub(crate) fn html(status: u16, html: String) -> Self {
        Resposta {
            status,
            tipo: "text/html; charset=utf-8",
            corpo: html.into_bytes(),
            cache: SEM_CACHE,
        }
    }

    /// Uma imagem da aparência de um servidor, com o tipo guardado.
    pub(crate) fn imagem(tipo: &'static str, corpo: Vec<u8>) -> Self {
        Resposta {
            status: 200,
            tipo,
            corpo,
            cache: CACHE_PRIVADO_IMUTAVEL,
        }
    }

    /// Bytes opacos (a imagem cifrada do cofre), sem cache.
    pub(crate) fn binario(corpo: Vec<u8>) -> Self {
        Resposta {
            status: 200,
            tipo: "application/octet-stream",
            corpo,
            cache: SEM_CACHE,
        }
    }

    /// Uma imagem fixa, com cache longo.
    pub(crate) fn png(bytes: &'static [u8]) -> Self {
        Resposta {
            status: 200,
            tipo: "image/png",
            corpo: bytes.to_vec(),
            cache: CACHE_LONGO,
        }
    }
}

/// Atende conexões em `ouvinte` até o fim do processo.
pub async fn servir(ouvinte: TcpListener, servico: Arc<Servico>) {
    loop {
        let (conexao, par) = match ouvinte.accept().await {
            Ok(aceita) => aceita,
            Err(erro) => {
                // Falta de descritores e afins: espera um pouco em vez de girar.
                eprintln!("aceitar: {erro}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let servico = servico.clone();
        tokio::spawn(async move {
            let atendimento = service_fn(move |pedido| {
                let servico = servico.clone();
                async move { Ok::<_, Infallible>(tratar(servico, par, pedido).await) }
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .serve_connection(TokioIo::new(conexao), atendimento)
                .await;
        });
    }
}

async fn tratar(
    servico: Arc<Servico>,
    par: SocketAddr,
    pedido: hyper::Request<Incoming>,
) -> hyper::Response<Full<Bytes>> {
    // A página do navegador (C4) chama a API de outra origem: só as
    // configuradas ganham os cabeçalhos de CORS.
    let origem = pedido
        .headers()
        .get(ORIGIN)
        .filter(|valor| {
            valor
                .to_str()
                .is_ok_and(|texto| servico.config.origens.iter().any(|o| o == texto))
        })
        .cloned();
    let preflight = pedido.method() == hyper::Method::OPTIONS;
    let resposta = if preflight {
        Resposta::vazia()
    } else {
        ler_e_atender(servico, par, pedido).await
    };
    let mut saida = hyper::Response::new(Full::new(Bytes::from(resposta.corpo)));
    *saida.status_mut() =
        hyper::StatusCode::from_u16(resposta.status).unwrap_or(hyper::StatusCode::OK);
    let cabecalhos = saida.headers_mut();
    cabecalhos.insert(CONTENT_TYPE, HeaderValue::from_static(resposta.tipo));
    cabecalhos.insert(CACHE_CONTROL, HeaderValue::from_static(resposta.cache));
    cabecalhos.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    cabecalhos.insert(VARY, HeaderValue::from_static("Origin"));
    if let Some(origem) = origem {
        cabecalhos.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origem);
        if preflight {
            cabecalhos.insert(
                ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
            );
            cabecalhos.insert(
                ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("authorization, content-type"),
            );
            cabecalhos.insert(ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
        }
    }
    saida
}

async fn ler_e_atender(
    servico: Arc<Servico>,
    par: SocketAddr,
    pedido: hyper::Request<Incoming>,
) -> Resposta {
    let ip = ip_de_quem_pede(&servico, par, &pedido);
    let (partes, corpo) = pedido.into_parts();
    let caminho = partes.uri.path().to_owned();
    let teto = if caminho == "/v1/listas" {
        CORPO_DAS_LISTAS
    } else if caminho.starts_with("/v1/servidores-na-vps/") && caminho.ends_with("/aparencia") {
        CORPO_DA_APARENCIA
    } else if caminho.starts_with("/v1/imagens/") {
        CORPO_DA_IMAGEM
    } else if caminho.starts_with("/interno/v1/imagens-de-servidor/") {
        TETO_DA_IMAGEM_DO_SERVIDOR
    } else {
        CORPO_COMUM
    };
    let corpo = match Limited::new(corpo, teto).collect().await {
        Ok(corpo) => corpo.to_bytes().to_vec(),
        Err(_) => return Resposta::erro(413, "grande_demais"),
    };
    let sessao = partes
        .headers
        .get(AUTHORIZATION)
        .and_then(|valor| valor.to_str().ok())
        .and_then(|valor| valor.strip_prefix("Bearer "))
        .map(|valor| valor.trim().to_owned());
    let cabecalho = |nome: &str| {
        partes
            .headers
            .get(nome)
            .and_then(|valor| valor.to_str().ok())
            .map(|valor| valor.trim().to_owned())
    };
    let frota = cabecalho("seele-frota-carimbo").zip(cabecalho("seele-frota-assinatura"));
    let cabecalhos = if caminho == "/v1/aviso-de-cobranca" {
        partes
            .headers
            .iter()
            .filter_map(|(nome, valor)| {
                Some((nome.as_str().to_owned(), valor.to_str().ok()?.to_owned()))
            })
            .collect()
    } else {
        Vec::new()
    };
    let pedido = Pedido {
        metodo: partes.method.as_str().to_owned(),
        caminho,
        consulta: partes.uri.query().map(str::to_owned),
        sessao,
        ip,
        corpo,
        frota,
        cabecalhos,
    };
    // A espera longa não segura vaga enquanto espera: ela pega uma só para
    // ler a sessão e as marcas (`crate::eventos`).
    if pedido.metodo == "GET" && pedido.caminho == "/v1/eventos" {
        return crate::eventos::esperar(servico, pedido).await;
    }
    let Ok(_vaga) = servico.vagas.acquire().await else {
        return Resposta::erro(503, "interno");
    };
    let servico_da_rota = servico.clone();
    match tokio::task::spawn_blocking(move || rotas::atender(&servico_da_rota, &pedido)).await {
        Ok(resposta) => resposta,
        Err(erro) => {
            eprintln!("rota: {erro}");
            Resposta::erro(500, "interno")
        }
    }
}

/// O IP de quem pede: o do par, ou, atrás do proxy local em que confiamos, o
/// último endereço do `X-Forwarded-For` (o que o proxy viu; os anteriores quem
/// pede pode inventar).
fn ip_de_quem_pede(
    servico: &Servico,
    par: SocketAddr,
    pedido: &hyper::Request<Incoming>,
) -> IpAddr {
    ip_de(par, servico.config.confiar_proxy, pedido.headers())
}

fn ip_de(par: SocketAddr, confiar_proxy: bool, cabecalhos: &hyper::HeaderMap) -> IpAddr {
    let ip = par.ip();
    if !(confiar_proxy && ip.is_loopback()) {
        return ip;
    }
    cabecalhos
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|valor| valor.to_str().ok())
        .flat_map(|valor| valor.split(','))
        // O último item, e só ele: se ele não for um IP, não se recua para um
        // anterior, que quem pede escreveu.
        .next_back()
        .and_then(|parte| parte.trim().parse::<IpAddr>().ok())
        .unwrap_or(ip)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;
    use hyper::header::HeaderMap;

    fn com_xff(valores: &[&str]) -> HeaderMap {
        let mut mapa = HeaderMap::new();
        for valor in valores {
            mapa.append("x-forwarded-for", HeaderValue::from_str(valor).unwrap());
        }
        mapa
    }

    const LOCAL: &str = "127.0.0.1:5000";
    const FORA: &str = "203.0.113.7:5000";

    #[test]
    fn atras_do_proxy_local_vale_o_ultimo_do_x_forwarded_for() {
        let cabecalhos = com_xff(&["1.1.1.1, 198.51.100.9"]);
        assert_eq!(
            ip_de(LOCAL.parse().unwrap(), true, &cabecalhos),
            "198.51.100.9".parse::<IpAddr>().unwrap()
        );
        let dois = com_xff(&["1.1.1.1", "198.51.100.9"]);
        assert_eq!(
            ip_de(LOCAL.parse().unwrap(), true, &dois),
            "198.51.100.9".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn sem_confiar_ou_de_fora_vale_o_par() {
        let cabecalhos = com_xff(&["198.51.100.9"]);
        assert_eq!(
            ip_de(LOCAL.parse().unwrap(), false, &cabecalhos),
            "127.0.0.1".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            ip_de(FORA.parse().unwrap(), true, &cabecalhos),
            "203.0.113.7".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn um_ultimo_item_ruim_nao_deixa_valer_um_anterior_forjado() {
        let cabecalhos = com_xff(&["198.51.100.9, lixo"]);
        assert_eq!(
            ip_de(LOCAL.parse().unwrap(), true, &cabecalhos),
            "127.0.0.1".parse::<IpAddr>().unwrap()
        );
    }
}
