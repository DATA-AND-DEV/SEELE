//! **O cliente da API da Vultr v2**: criar um host com cloud-init, listar os
//! hosts da frota e apagar um host.
//!
//! Só o pedaço que a frota usa, conferido na documentação pública
//! (<https://www.vultr.com/api/>, «Instances»):
//!
//! - `POST {base}/instances` — `{region, plan, os_id, label, hostname, tags,
//!   user_data, enable_ipv6, backups}` → 202 `{"instance": {...}}`. O
//!   `user_data` vai em base64 (o cloud-init de [`crate::cloud_init`]);
//! - `GET {base}/instances?tag=…&per_page=100&cursor=…` → 200 `{"instances":
//!   [...], "meta": {"links": {"next": "<cursor ou vazio>"}}}`;
//! - `GET {base}/instances/{id}` → 200 `{"instance": {...}}` (o IP só aparece
//!   depois de a máquina nascer: `main_ip` começa `0.0.0.0`);
//! - `DELETE {base}/instances/{id}` → 204.
//!
//! A base é a raiz **com o `/v2`** ([`API_DA_VULTR`]); nos testes, a da API de
//! mentira ([`crate::teste::VultrDeMentira`]). **Nada aqui é chamado contra a
//! Vultr de verdade nos testes nem no CI.**
//!
//! # O token
//!
//! Vem num [`Segredo`] e vai só no cabeçalho `Authorization: Bearer`, só por
//! HTTPS (HTTP só para a própria máquina, que é a API de mentira). O `Debug`
//! do cliente não o mostra, e os erros não levam nem a URL nem o corpo do
//! pedido. A resposta de criar traz a senha de root da máquina nova
//! (`default_password`): ela não é lida (o [`Instancia`] não tem o campo), e o
//! host é administrado só pelo agente.

use std::time::Duration;

use base64::Engine as _;
pub use reqwest::Url;
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde_json::json;

use crate::segredo::Segredo;

/// A raiz da API, com o `/v2`.
pub const API_DA_VULTR: &str = "https://api.vultr.com/v2";

/// O prazo de cada chamada.
pub const PRAZO_DA_CHAMADA: Duration = Duration::from_secs(20);

/// O maior corpo de resposta que se lê (uma página de 100 instâncias cabe com
/// folga).
const TETO_DA_RESPOSTA: usize = 1024 * 1024;

/// Quantas páginas de listagem, no máximo: 50 × 100 hosts. Uma resposta que
/// não acaba não prende o controlador.
const TETO_DE_PAGINAS: usize = 50;

/// O que se pede para um host novo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoDeInstancia {
    /// A região, por exemplo `sao` (São Paulo).
    pub regiao: String,
    /// O plano, por exemplo `vc2-1c-2gb`.
    pub plano: String,
    /// O sistema (`GET /v2/os`): 2136 é o Debian 12 x64.
    pub os_id: u32,
    /// O rótulo que aparece no painel da Vultr, e o `hostname`.
    pub rotulo: String,
    /// As etiquetas: a frota marca os hosts dela com [`ETIQUETA_DA_FROTA`].
    pub etiquetas: Vec<String>,
    /// O cloud-init, em texto (vai em base64).
    pub cloud_init: String,
}

/// A etiqueta dos hosts da frota na Vultr: listar só o que é nosso.
pub const ETIQUETA_DA_FROTA: &str = "seele-frota";

/// Uma instância, como a Vultr a descreve. Só os campos que a frota usa (a
/// senha de root que vem ao criar fica de fora de propósito).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Instancia {
    /// O ID da Vultr (um UUID).
    pub id: String,
    /// O IPv4 principal; `0.0.0.0` enquanto a máquina nasce.
    #[serde(default)]
    pub main_ip: String,
    /// O IPv6 principal, se houver.
    #[serde(default)]
    pub v6_main_ip: String,
    /// `pending`, `active`, `suspended`, `resizing`.
    #[serde(default)]
    pub status: String,
    /// `running`, `stopped`.
    #[serde(default)]
    pub power_status: String,
    /// A região.
    #[serde(default)]
    pub region: String,
    /// O plano.
    #[serde(default)]
    pub plan: String,
    /// O rótulo.
    #[serde(default)]
    pub label: String,
    /// As etiquetas.
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Instancia {
    /// O IPv4, quando a máquina já tem um.
    #[must_use]
    pub fn ip(&self) -> Option<std::net::IpAddr> {
        self.main_ip
            .parse::<std::net::IpAddr>()
            .ok()
            .filter(|ip| !ip.is_unspecified())
    }

    /// No ar: ativa e ligada.
    #[must_use]
    pub fn no_ar(&self) -> bool {
        self.status == "active" && self.power_status == "running"
    }
}

/// Por que uma chamada à Vultr não deu. Nunca leva o token, a URL nem o
/// cloud-init.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDaVultr {
    /// Base HTTP fora desta máquina: o token não sai por texto claro.
    Inseguro,
    /// Não conectou, ou o TLS não subiu.
    SemConexao,
    /// Passou do [`PRAZO_DA_CHAMADA`].
    Prazo,
    /// 401 ou 403: o token não vale, ou não tem a permissão.
    NaoAutorizado,
    /// 404: a instância não existe (apagar duas vezes cai aqui).
    NaoAchou,
    /// 429: a Vultr pediu calma.
    Devagar,
    /// Outro status, com a frase curta da Vultr (`error`), aparada.
    Recusado {
        /// O status HTTP.
        status: u16,
        /// A frase da Vultr, no máximo 200 caracteres.
        frase: String,
    },
    /// A resposta não tem a forma esperada.
    RespostaTorta,
}

impl std::fmt::Display for ErroDaVultr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Inseguro => f.write_str("a base da Vultr é HTTP fora desta máquina"),
            Self::SemConexao => f.write_str("não deu para falar com a Vultr"),
            Self::Prazo => f.write_str("a Vultr não respondeu a tempo"),
            Self::NaoAutorizado => f.write_str("a Vultr não aceitou o token"),
            Self::NaoAchou => f.write_str("a Vultr não achou a instância"),
            Self::Devagar => f.write_str("a Vultr pediu calma (429)"),
            Self::Recusado { status, frase } => write!(f, "a Vultr recusou ({status}): {frase}"),
            Self::RespostaTorta => f.write_str("a resposta da Vultr veio torta"),
        }
    }
}

impl std::error::Error for ErroDaVultr {}

/// O cliente. Ver o módulo.
pub struct ClienteDaVultr {
    base: String,
    token: Segredo,
    seguro: bool,
    http: Option<reqwest::Client>,
}

impl std::fmt::Debug for ClienteDaVultr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClienteDaVultr")
            .field("base", &self.base)
            .field("token", &self.token)
            .finish_non_exhaustive()
    }
}

/// `true` para HTTPS, e para HTTP só na própria máquina.
pub(crate) fn base_segura(base: &Url) -> bool {
    base.scheme() == "https"
        || (base.scheme() == "http"
            && base.host_str().is_some_and(|host| {
                host.eq_ignore_ascii_case("localhost")
                    || host
                        .trim_start_matches('[')
                        .trim_end_matches(']')
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
            }))
}

#[derive(Deserialize)]
struct UmaInstancia {
    instance: Instancia,
}

#[derive(Deserialize)]
struct Pagina {
    #[serde(default)]
    instances: Vec<Instancia>,
    #[serde(default)]
    meta: Option<Meta>,
}

#[derive(Deserialize)]
struct Meta {
    #[serde(default)]
    links: Option<Links>,
}

#[derive(Deserialize)]
struct Links {
    #[serde(default)]
    next: String,
}

#[derive(Deserialize)]
struct ErroNoCorpo {
    #[serde(default)]
    error: String,
}

impl ClienteDaVultr {
    /// O cliente, contra `base` (com o `/v2`).
    #[must_use]
    pub fn novo(base: Url, token: Segredo) -> Self {
        // O provedor de criptografia, pelo idioma do workspace: idempotente, e
        // sem ele o `rustls-no-provider` entra em pânico ao construir.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let seguro = base_segura(&base);
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(PRAZO_DA_CHAMADA)
            .timeout(PRAZO_DA_CHAMADA)
            .build()
            .ok();
        Self {
            base: base.as_str().trim_end_matches('/').to_owned(),
            token,
            seguro,
            http,
        }
    }

    /// Pede um host novo. A máquina nasce depois: o IP vem num
    /// [`ClienteDaVultr::instancia`] mais tarde.
    ///
    /// # Errors
    ///
    /// O [`ErroDaVultr`] da chamada.
    pub async fn criar_instancia(
        &self,
        pedido: &PedidoDeInstancia,
    ) -> Result<Instancia, ErroDaVultr> {
        let user_data = base64::engine::general_purpose::STANDARD.encode(&pedido.cloud_init);
        let corpo = json!({
            "region": pedido.regiao,
            "plan": pedido.plano,
            "os_id": pedido.os_id,
            "label": pedido.rotulo,
            "hostname": pedido.rotulo,
            "tags": pedido.etiquetas,
            "user_data": user_data,
            "enable_ipv6": true,
            "backups": "disabled",
        });
        let bytes = self
            .chamar(
                Method::POST,
                "instances",
                Some(corpo),
                &[StatusCode::ACCEPTED, StatusCode::CREATED, StatusCode::OK],
            )
            .await?;
        serde_json::from_slice::<UmaInstancia>(&bytes)
            .map(|u| u.instance)
            .map_err(|_| ErroDaVultr::RespostaTorta)
    }

    /// Uma instância.
    ///
    /// # Errors
    ///
    /// O [`ErroDaVultr`] da chamada; [`ErroDaVultr::NaoAchou`] se não existe.
    pub async fn instancia(&self, id: &str) -> Result<Instancia, ErroDaVultr> {
        let caminho = format!("instances/{}", id_no_caminho(id)?);
        let bytes = self
            .chamar(Method::GET, &caminho, None, &[StatusCode::OK])
            .await?;
        serde_json::from_slice::<UmaInstancia>(&bytes)
            .map(|u| u.instance)
            .map_err(|_| ErroDaVultr::RespostaTorta)
    }

    /// As instâncias com a etiqueta `etiqueta`, todas as páginas.
    ///
    /// # Errors
    ///
    /// O [`ErroDaVultr`] da primeira chamada que falhar.
    pub async fn listar_instancias(&self, etiqueta: &str) -> Result<Vec<Instancia>, ErroDaVultr> {
        if !cabe_no_caminho(etiqueta) {
            return Err(ErroDaVultr::RespostaTorta);
        }
        let mut todas = Vec::new();
        let mut cursor = String::new();
        for _ in 0..TETO_DE_PAGINAS {
            let mut caminho = format!("instances?tag={etiqueta}&per_page=100");
            if !cursor.is_empty() {
                if !cursor
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_=".contains(&b))
                {
                    return Err(ErroDaVultr::RespostaTorta);
                }
                caminho.push_str("&cursor=");
                caminho.push_str(&cursor);
            }
            let bytes = self
                .chamar(Method::GET, &caminho, None, &[StatusCode::OK])
                .await?;
            let pagina: Pagina =
                serde_json::from_slice(&bytes).map_err(|_| ErroDaVultr::RespostaTorta)?;
            todas.extend(pagina.instances);
            cursor = pagina
                .meta
                .and_then(|m| m.links)
                .map(|l| l.next)
                .unwrap_or_default();
            if cursor.is_empty() {
                return Ok(todas);
            }
        }
        Ok(todas)
    }

    /// Apaga uma instância. Apagar o que já não existe é sucesso: o fim é o
    /// mesmo.
    ///
    /// # Errors
    ///
    /// O [`ErroDaVultr`] da chamada, menos o 404.
    pub async fn apagar_instancia(&self, id: &str) -> Result<(), ErroDaVultr> {
        let caminho = format!("instances/{}", id_no_caminho(id)?);
        match self
            .chamar(
                Method::DELETE,
                &caminho,
                None,
                &[StatusCode::NO_CONTENT, StatusCode::OK],
            )
            .await
        {
            Ok(_) | Err(ErroDaVultr::NaoAchou) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn chamar(
        &self,
        metodo: Method,
        caminho: &str,
        corpo: Option<serde_json::Value>,
        esperados: &[StatusCode],
    ) -> Result<Vec<u8>, ErroDaVultr> {
        if !self.seguro {
            return Err(ErroDaVultr::Inseguro);
        }
        let http = self.http.as_ref().ok_or(ErroDaVultr::SemConexao)?;
        let url = format!("{}/{caminho}", self.base);
        let mut pedido = http
            .request(metodo, url)
            .bearer_auth(self.token.expor())
            .header("Accept", "application/json");
        if let Some(corpo) = corpo {
            pedido = pedido.json(&corpo);
        }
        let resposta = pedido.send().await.map_err(|e| {
            if e.is_timeout() {
                ErroDaVultr::Prazo
            } else {
                ErroDaVultr::SemConexao
            }
        })?;
        let status = resposta.status();
        let bytes = ler_com_teto(resposta).await?;
        if esperados.contains(&status) {
            return Ok(bytes);
        }
        Err(match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ErroDaVultr::NaoAutorizado,
            StatusCode::NOT_FOUND => ErroDaVultr::NaoAchou,
            StatusCode::TOO_MANY_REQUESTS => ErroDaVultr::Devagar,
            _ => ErroDaVultr::Recusado {
                status: status.as_u16(),
                frase: serde_json::from_slice::<ErroNoCorpo>(&bytes)
                    .map(|e| {
                        e.error
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(200)
                            .collect()
                    })
                    .unwrap_or_default(),
            },
        })
    }
}

async fn ler_com_teto(mut resposta: reqwest::Response) -> Result<Vec<u8>, ErroDaVultr> {
    let mut bytes = Vec::new();
    loop {
        match resposta.chunk().await {
            Ok(Some(pedaco)) => {
                if bytes.len() + pedaco.len() > TETO_DA_RESPOSTA {
                    return Err(ErroDaVultr::RespostaTorta);
                }
                bytes.extend_from_slice(&pedaco);
            }
            Ok(None) => return Ok(bytes),
            Err(e) if e.is_timeout() => return Err(ErroDaVultr::Prazo),
            Err(_) => return Err(ErroDaVultr::SemConexao),
        }
    }
}

/// Só letras, algarismos e `-`: vai no caminho sem escapar nada.
fn cabe_no_caminho(texto: &str) -> bool {
    !texto.is_empty()
        && texto.len() <= 128
        && texto
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn id_no_caminho(id: &str) -> Result<&str, ErroDaVultr> {
    if cabe_no_caminho(id) {
        Ok(id)
    } else {
        Err(ErroDaVultr::NaoAchou)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::teste::VultrDeMentira;

    const TOKEN: &str = "token-de-mentira-que-nao-pode-vazar";

    fn pedido() -> PedidoDeInstancia {
        PedidoDeInstancia {
            regiao: "sao".into(),
            plano: "vc2-1c-2gb".into(),
            os_id: 2136,
            rotulo: "seele-frota-1".into(),
            etiquetas: vec![ETIQUETA_DA_FROTA.into()],
            cloud_init: "#cloud-config\n".into(),
        }
    }

    #[tokio::test]
    async fn cria_lista_e_apaga() {
        let api = VultrDeMentira::subir(TOKEN).await;
        let cliente = ClienteDaVultr::novo(api.url(), Segredo::novo(TOKEN).unwrap());
        let criada = cliente.criar_instancia(&pedido()).await.unwrap();
        assert_eq!(criada.region, "sao");
        assert_eq!(criada.ip(), None, "nasce sem IP");
        // O cloud-init chegou em base64, e a senha de root nem é lida.
        let recebida = api.instancias().pop().unwrap();
        assert_eq!(recebida.cloud_init, "#cloud-config\n");
        api.nascer(&criada.id);
        let viva = cliente.instancia(&criada.id).await.unwrap();
        assert!(viva.no_ar());
        assert!(viva.ip().is_some());
        // Outra sem a etiqueta não aparece na listagem da frota.
        let mut alheia = pedido();
        alheia.etiquetas = vec!["outra-coisa".into()];
        cliente.criar_instancia(&alheia).await.unwrap();
        let lista = cliente.listar_instancias(ETIQUETA_DA_FROTA).await.unwrap();
        assert_eq!(lista.len(), 1);
        cliente.apagar_instancia(&criada.id).await.unwrap();
        assert!(cliente
            .listar_instancias(ETIQUETA_DA_FROTA)
            .await
            .unwrap()
            .is_empty());
        // Apagar duas vezes é o mesmo fim.
        cliente.apagar_instancia(&criada.id).await.unwrap();
        assert_eq!(
            cliente.instancia(&criada.id).await.unwrap_err(),
            ErroDaVultr::NaoAchou
        );
    }

    #[tokio::test]
    async fn listagem_em_varias_paginas() {
        let api = VultrDeMentira::subir(TOKEN).await;
        api.paginar_de(2);
        let cliente = ClienteDaVultr::novo(api.url(), Segredo::novo(TOKEN).unwrap());
        for _ in 0..5 {
            cliente.criar_instancia(&pedido()).await.unwrap();
        }
        assert_eq!(
            cliente
                .listar_instancias(ETIQUETA_DA_FROTA)
                .await
                .unwrap()
                .len(),
            5
        );
    }

    #[tokio::test]
    async fn token_errado_e_o_debug_sem_token() {
        let api = VultrDeMentira::subir(TOKEN).await;
        let cliente = ClienteDaVultr::novo(api.url(), Segredo::novo("outro").unwrap());
        let erro = cliente.criar_instancia(&pedido()).await.unwrap_err();
        assert_eq!(erro, ErroDaVultr::NaoAutorizado);
        let certo = ClienteDaVultr::novo(api.url(), Segredo::novo(TOKEN).unwrap());
        let texto = format!("{certo:?} {erro} {erro:?}");
        assert!(!texto.contains(TOKEN), "{texto}");
    }

    #[tokio::test]
    async fn recusa_com_a_frase_e_sem_eco_do_pedido() {
        let api = VultrDeMentira::subir(TOKEN).await;
        api.recusar_criacao(400, "Invalid plan chosen.");
        let cliente = ClienteDaVultr::novo(api.url(), Segredo::novo(TOKEN).unwrap());
        let erro = cliente.criar_instancia(&pedido()).await.unwrap_err();
        assert_eq!(
            erro,
            ErroDaVultr::Recusado {
                status: 400,
                frase: "Invalid plan chosen.".into()
            }
        );
    }

    #[tokio::test]
    async fn http_fora_da_maquina_nao_sai() {
        let cliente = ClienteDaVultr::novo(
            Url::parse("http://api.vultr.com/v2").unwrap(),
            Segredo::novo(TOKEN).unwrap(),
        );
        assert_eq!(
            cliente
                .listar_instancias(ETIQUETA_DA_FROTA)
                .await
                .unwrap_err(),
            ErroDaVultr::Inseguro
        );
    }

    #[test]
    fn id_estranho_nem_sai() {
        assert!(id_no_caminho("../../account").is_err());
        assert!(id_no_caminho("cb676a46-66fd-4dfb-b839-443f2e6c0b60").is_ok());
    }
}
