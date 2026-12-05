//! **O controlador falando com um agente**: o registro (aprender o alfinete
//! com a prova da ficha) e, depois, só com o alfinete fixado.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

use crate::ordens::{Carga, Ordem, Registro, RespostaDoAgente, ServidorNoHost};
use crate::tls::{self, Alfinete, Alvo, Identidade};

/// O prazo de uma chamada comum.
const PRAZO: Duration = Duration::from_secs(15);
/// O prazo de uma ordem (criar roda o `seeled convite` e liga a unidade).
const PRAZO_DA_ORDEM: Duration = Duration::from_secs(90);

/// Por que a conversa com o agente não deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoAgente {
    /// Não conectou, o TLS não fechou (alfinete errado inclusive) ou passou
    /// do prazo.
    SemConexao,
    /// O agente recusou: o status e o código do `{"erro"}`.
    Recusou {
        /// O status HTTP.
        status: u16,
        /// O código.
        erro: String,
    },
    /// A resposta não tem a forma esperada.
    RespostaTorta,
    /// No registro: a prova não bate com o alfinete visto. Alguém no meio,
    /// ou um host que não é o nosso.
    ProvaErrada,
}

impl std::fmt::Display for ErroDoAgente {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SemConexao => f.write_str("não deu para falar com o agente"),
            Self::Recusou { status, erro } => write!(f, "o agente recusou ({status} {erro})"),
            Self::RespostaTorta => f.write_str("a resposta do agente veio torta"),
            Self::ProvaErrada => f.write_str("a prova de registro do agente não bate"),
        }
    }
}

impl std::error::Error for ErroDoAgente {}

#[derive(Deserialize)]
struct Recusa {
    #[serde(default)]
    erro: String,
}

/// O cliente de um agente.
#[derive(Debug, Clone)]
pub struct ClienteDoAgente {
    base: String,
    http: reqwest::Client,
}

fn cliente_http(identidade: &Identidade, alvo: Alvo) -> Result<reqwest::Client, ErroDoAgente> {
    let tls = tls::config_do_controlador(identidade, alvo).map_err(|_| ErroDoAgente::SemConexao)?;
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(PRAZO)
        .no_proxy()
        .build()
        .map_err(|_| ErroDoAgente::SemConexao)
}

impl ClienteDoAgente {
    /// O cliente de um agente já registrado, que só aceita o `alfinete`.
    ///
    /// # Errors
    ///
    /// O TLS não montou.
    pub fn fixado(
        identidade: &Identidade,
        endereco: SocketAddr,
        alfinete: Alfinete,
    ) -> Result<Self, ErroDoAgente> {
        Ok(Self {
            base: format!("https://{endereco}"),
            http: cliente_http(identidade, Alvo::Fixado(alfinete))?,
        })
    }

    /// O registro: conecta aceitando qualquer certificado, anota o alfinete
    /// visto e confere a prova da `ficha` sobre ele. Devolve o alfinete, que
    /// passa a ser o único aceito.
    ///
    /// # Errors
    ///
    /// [`ErroDoAgente::ProvaErrada`] se a prova não bate; os outros da
    /// conversa.
    pub async fn registrar(
        identidade: &Identidade,
        endereco: SocketAddr,
        ficha: &[u8; 32],
    ) -> Result<Alfinete, ErroDoAgente> {
        let visto = Arc::new(Mutex::new(None));
        let cliente = Self {
            base: format!("https://{endereco}"),
            http: cliente_http(identidade, Alvo::Observar(Arc::clone(&visto)))?,
        };
        let registro: Registro = cliente
            .pedir(reqwest::Method::GET, "/v1/registro", None, PRAZO)
            .await?;
        let visto = visto
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ok_or(ErroDoAgente::SemConexao)?;
        let esperada = tls::prova_de_registro(ficha, &visto);
        let recebida = tls::de_hex::<32>(&registro.prova).ok_or(ErroDoAgente::ProvaErrada)?;
        let dito = Alfinete::do_hex(&registro.alfinete).ok_or(ErroDoAgente::ProvaErrada)?;
        if tls::iguais(&esperada, &recebida) && dito == visto {
            Ok(visto)
        } else {
            Err(ErroDoAgente::ProvaErrada)
        }
    }

    /// A carga do host.
    ///
    /// # Errors
    ///
    /// O [`ErroDoAgente`] da conversa.
    pub async fn carga(&self) -> Result<Carga, ErroDoAgente> {
        self.pedir(reqwest::Method::GET, "/v1/carga", None, PRAZO)
            .await
    }

    /// Os servidores do host.
    ///
    /// # Errors
    ///
    /// O [`ErroDoAgente`] da conversa.
    pub async fn servidores(&self) -> Result<Vec<ServidorNoHost>, ErroDoAgente> {
        self.pedir(reqwest::Method::GET, "/v1/servidores", None, PRAZO)
            .await
    }

    /// Os bytes de uma imagem atual da aparência de `id`, conferidos contra
    /// o hash.
    ///
    /// # Errors
    ///
    /// O [`ErroDoAgente`] da conversa; [`ErroDoAgente::RespostaTorta`] se o
    /// hash não bate ou o tipo não é de imagem.
    pub async fn imagem(
        &self,
        id: &crate::ordens::IdDoServidor,
        sha256: &str,
    ) -> Result<(String, Vec<u8>), ErroDoAgente> {
        use base64::Engine as _;
        use sha2::{Digest as _, Sha256};
        if !crate::ordens::e_sha256(sha256) {
            return Err(ErroDoAgente::RespostaTorta);
        }
        let imagem: crate::ordens::BytesDaImagem = self
            .pedir(
                reqwest::Method::GET,
                &format!("/v1/servidores/{id}/imagem/{sha256}"),
                None,
                PRAZO,
            )
            .await?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&imagem.base64)
            .map_err(|_| ErroDoAgente::RespostaTorta)?;
        if tls::hex(&Sha256::digest(&bytes)) != sha256
            || !crate::ordens::TIPOS_DA_IMAGEM.contains(&imagem.tipo.as_str())
        {
            return Err(ErroDoAgente::RespostaTorta);
        }
        Ok((imagem.tipo, bytes))
    }

    /// Manda uma ordem.
    ///
    /// # Errors
    ///
    /// O [`ErroDoAgente`] da conversa.
    pub async fn ordem(&self, ordem: &Ordem) -> Result<RespostaDoAgente, ErroDoAgente> {
        let corpo = serde_json::to_value(ordem).map_err(|_| ErroDoAgente::RespostaTorta)?;
        self.pedir(
            reqwest::Method::POST,
            "/v1/ordem",
            Some(corpo),
            PRAZO_DA_ORDEM,
        )
        .await
    }

    async fn pedir<T: serde::de::DeserializeOwned>(
        &self,
        metodo: reqwest::Method,
        caminho: &str,
        corpo: Option<serde_json::Value>,
        prazo: Duration,
    ) -> Result<T, ErroDoAgente> {
        let mut pedido = self
            .http
            .request(metodo, format!("{}{caminho}", self.base))
            .timeout(prazo);
        if let Some(corpo) = corpo {
            pedido = pedido.json(&corpo);
        }
        let resposta = pedido.send().await.map_err(|_| ErroDoAgente::SemConexao)?;
        let status = resposta.status();
        let bytes = resposta
            .bytes()
            .await
            .map_err(|_| ErroDoAgente::SemConexao)?;
        if !status.is_success() {
            return Err(ErroDoAgente::Recusou {
                status: status.as_u16(),
                erro: serde_json::from_slice::<Recusa>(&bytes)
                    .map(|r| r.erro)
                    .unwrap_or_default(),
            });
        }
        serde_json::from_slice(&bytes).map_err(|_| ErroDoAgente::RespostaTorta)
    }
}
