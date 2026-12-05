//! **A rota interna do serviço de contas**: a frota grava cada servidor em
//! `servidores_na_vps` e lê quem continua bancado.
//!
//! O contrato (combinado com a frente da plataforma em 03/12):
//!
//! - `PUT /interno/v1/servidores-na-vps/{id}` com [`Gravacao`] → 204. Cria ou
//!   atualiza; repetir é o mesmo fim.
//! - `GET /interno/v1/servidores-na-vps` → 200 `{"servidores": [`[`NaConta`]`]}`.
//!   `bancado` é a assinatura do titular ativa ou alguma contribuição ativa;
//!   `sem_bancar_desde`, desde quando deixou de estar. Pode trazer
//!   `aparencia_pendente` (a ordem que o dono assinou no painel).
//! - `PUT /interno/v1/servidores-na-vps/{id}/aparencia-atual` com o
//!   [`crate::ordens::ResumoDaAparencia`] que o agente leu do `seeled` → 204
//!   (2.0.5). Se falta nas contas alguma imagem de até
//!   [`crate::ordens::TETO_DA_IMAGEM_NO_PAINEL`]: 409 `{"erro":
//!   "imagens_ausentes", "faltam": ["<sha256>", …]}`, e a frota manda cada
//!   uma por `PUT /interno/v1/imagens-de-servidor/{sha256}` (os bytes crus,
//!   `application/octet-stream`) → 204, e repete. As maiores ficam de fora
//!   (`grande_demais` nas contas).
//! - A lista pode trazer `mods_pendente` (2.0.6): a ordem de MODs que o dono
//!   assinou no painel ([`crate::mods_do_dono`]).
//! - `PUT /interno/v1/servidores-na-vps/{id}/mods-atuais` com o
//!   [`crate::ordens::ResumoDosMods`] que o agente leu do `seeled` → 204
//!   (2.0.6); 404 de umas contas de antes, e a frota tenta de novo no passo
//!   seguinte.
//! - Autenticação de todas, só a frota: os cabeçalhos `Seele-Frota-Carimbo`
//!   (segundos UNIX em decimal, aceitos ±300 s) e `Seele-Frota-Assinatura`
//!   (base64url sem `=`) com a Ed25519 da [`ChaveDaFrota`] sobre
//!   [`mensagem_assinada`]. As contas conhecem a chave pública por
//!   configuração (`--chave-da-frota <64 hex>`); sem ela, `/interno` é 404.
//! - Recusas: 401 `frota_nao_autorizada`, 400 `pedido_invalido`.
//! - As contas avisam o titular por e-mail quando recebem `estado: dormindo`
//!   (com a data em que vira `apagado`).

use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

pub use reqwest::Url;

use crate::ordens::IdDoServidor;

/// O que vai antes de tudo na mensagem assinada.
pub const ROTULO_INTERNO: &[u8] = b"seele/frota/interno/v1\n";

/// O prazo de cada chamada.
const PRAZO: Duration = Duration::from_secs(10);

/// A chave Ed25519 da frota, que assina os pedidos à rota interna. Mora num
/// arquivo `0600` na VPS (32 bytes) e nunca vai ao repositório.
#[derive(Clone)]
pub struct ChaveDaFrota(SigningKey);

impl std::fmt::Debug for ChaveDaFrota {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ChaveDaFrota(pública {})", self.publica_em_hex())
    }
}

impl ChaveDaFrota {
    /// De uma semente de 32 bytes.
    #[must_use]
    pub fn da_semente(semente: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&semente))
    }

    /// Lê a semente de `caminho`, ou sorteia uma e grava lá (`0600`).
    ///
    /// # Errors
    ///
    /// O arquivo não abre, tem outro tamanho, ou a pasta não aceita escrita.
    pub fn carregar_ou_criar(caminho: &Path) -> std::io::Result<Self> {
        if caminho.exists() {
            let bytes = std::fs::read(caminho)?;
            let semente: [u8; 32] = bytes.try_into().map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "a chave da frota não tem 32 bytes",
                )
            })?;
            return Ok(Self::da_semente(semente));
        }
        if let Some(pasta) = caminho.parent() {
            std::fs::create_dir_all(pasta)?;
        }
        let mut semente = [0u8; 32];
        getrandom::fill(&mut semente).map_err(std::io::Error::other)?;
        crate::arquivo::gravar_privado(caminho, &semente)?;
        Ok(Self::da_semente(semente))
    }

    /// A chave pública, em 64 hex: o que vai no `--chave-da-frota` das contas.
    #[must_use]
    pub fn publica_em_hex(&self) -> String {
        crate::tls::hex(self.0.verifying_key().as_bytes())
    }

    /// A chave pública.
    #[must_use]
    pub fn publica(&self) -> [u8; 32] {
        self.0.verifying_key().to_bytes()
    }

    /// A assinatura de um pedido, em base64url sem `=`.
    #[must_use]
    pub fn assinar(&self, metodo: &str, caminho: &str, carimbo: u64, corpo: &[u8]) -> String {
        let mensagem = mensagem_assinada(metodo, caminho, carimbo, corpo);
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(self.0.sign(&mensagem).to_bytes())
    }
}

/// `ROTULO_INTERNO || MÉTODO || "\n" || caminho || "\n" || carimbo || "\n" ||
/// sha256(corpo)`, com o método em maiúsculas, o caminho sem a consulta, o
/// carimbo em decimal e o resumo em 32 bytes crus (o do corpo vazio no GET).
#[must_use]
pub fn mensagem_assinada(metodo: &str, caminho: &str, carimbo: u64, corpo: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(ROTULO_INTERNO.len() + caminho.len() + 64);
    m.extend_from_slice(ROTULO_INTERNO);
    m.extend_from_slice(metodo.to_ascii_uppercase().as_bytes());
    m.push(b'\n');
    m.extend_from_slice(caminho.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(carimbo.to_string().as_bytes());
    m.push(b'\n');
    m.extend_from_slice(&Sha256::digest(corpo));
    m
}

/// Em que pé está um servidor da frota, para as contas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoNaConta {
    /// Pedido, ainda sem host.
    Criando,
    /// No ar.
    NoAr,
    /// Dormindo pela carência.
    Dormindo,
    /// Apagado.
    Apagado,
}

impl EstadoNaConta {
    /// O texto do fio, que é também o do banco do controlador.
    #[must_use]
    pub fn como_texto(self) -> &'static str {
        match self {
            Self::Criando => "criando",
            Self::NoAr => "no_ar",
            Self::Dormindo => "dormindo",
            Self::Apagado => "apagado",
        }
    }

    /// Do texto.
    #[must_use]
    pub fn do_texto(texto: &str) -> Option<Self> {
        match texto {
            "criando" => Some(Self::Criando),
            "no_ar" => Some(Self::NoAr),
            "dormindo" => Some(Self::Dormindo),
            "apagado" => Some(Self::Apagado),
            _ => None,
        }
    }
}

/// Quem banca um servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BancadoPor {
    /// A assinatura desta conta (64 hex).
    Assinatura {
        /// A conta.
        assinatura_de: String,
    },
    /// As contribuições do grupo.
    Contribuicoes {
        /// Sempre `true`.
        contribuicoes: bool,
    },
}

/// O corpo do `PUT`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gravacao {
    /// A chave pública da identidade do titular, 64 hex minúsculos.
    pub conta_titular: String,
    /// O código do servidor (ADR 0069), quando já se sabe.
    pub codigo_do_servidor: Option<String>,
    /// O host da frota (o ID da Vultr), quando já há um.
    pub host_da_frota: Option<String>,
    /// O estado.
    pub estado: EstadoNaConta,
    /// Quem banca.
    pub bancado_por: BancadoPor,
}

/// Um servidor como as contas o veem.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NaConta {
    /// O identificador.
    pub id: IdDoServidor,
    /// O titular.
    #[serde(default)]
    pub conta_titular: String,
    /// O estado que a frota gravou por último.
    #[serde(default)]
    pub estado: Option<EstadoNaConta>,
    /// Alguém banca.
    pub bancado: bool,
    /// Desde quando ninguém banca.
    #[serde(default)]
    pub sem_bancar_desde: Option<u64>,
    /// A ordem de aparência que o dono assinou no painel, se há uma.
    #[serde(default)]
    pub aparencia_pendente: Option<serde_json::Value>,
    /// A ordem de MODs que o dono assinou no painel, se há uma (2.0.6).
    #[serde(default)]
    pub mods_pendente: Option<serde_json::Value>,
    /// O titular é beta tester (a marca do administrador nas contas): o
    /// servidor não tem o uso justo de tráfego. Falso de umas contas de antes
    /// do campo.
    #[serde(default)]
    pub titular_beta: bool,
}

#[derive(Deserialize)]
struct Lista {
    servidores: Vec<NaConta>,
}

/// Por que a conversa com as contas não deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDasContas {
    /// Não conectou ou passou do prazo.
    SemConexao,
    /// As contas recusaram: o status.
    Recusou(u16),
    /// A resposta veio torta.
    RespostaTorta,
    /// As contas ainda não têm estas imagens (409 `imagens_ausentes`).
    FaltamImagens(Vec<String>),
}

impl std::fmt::Display for ErroDasContas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SemConexao => f.write_str("não deu para falar com as contas"),
            Self::Recusou(s) => write!(f, "as contas recusaram ({s})"),
            Self::RespostaTorta => f.write_str("a resposta das contas veio torta"),
            Self::FaltamImagens(faltam) => {
                write!(f, "faltam {} imagens nas contas", faltam.len())
            }
        }
    }
}

impl std::error::Error for ErroDasContas {}

/// O cliente da rota interna.
#[derive(Debug, Clone)]
pub struct ClienteDasContas {
    base: String,
    chave: ChaveDaFrota,
    http: reqwest::Client,
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

impl ClienteDasContas {
    /// Contra `base` (a raiz do serviço de contas, sem o `/interno`).
    ///
    /// # Errors
    ///
    /// O cliente HTTP não montou.
    pub fn novo(base: &Url, chave: ChaveDaFrota) -> Result<Self, ErroDasContas> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(PRAZO)
            .build()
            .map_err(|_| ErroDasContas::SemConexao)?;
        Ok(Self {
            base: base.as_str().trim_end_matches('/').to_owned(),
            chave,
            http,
        })
    }

    fn pedido(
        &self,
        metodo: reqwest::Method,
        caminho: &str,
        corpo: Vec<u8>,
    ) -> reqwest::RequestBuilder {
        let carimbo = agora();
        let assinatura = self
            .chave
            .assinar(metodo.as_str(), caminho, carimbo, &corpo);
        let mut p = self
            .http
            .request(metodo, format!("{}{caminho}", self.base))
            .header("Seele-Frota-Carimbo", carimbo.to_string())
            .header("Seele-Frota-Assinatura", assinatura);
        if !corpo.is_empty() {
            p = p.header("Content-Type", "application/json").body(corpo);
        }
        p
    }

    /// Grava a aparência real de um servidor (o que o agente leu do
    /// `seeled`).
    ///
    /// # Errors
    ///
    /// [`ErroDasContas::FaltamImagens`] com os hashes que as contas pedem
    /// (mande-os com [`Self::gravar_imagem`] e repita); os outros da conversa.
    pub async fn gravar_aparencia_atual(
        &self,
        id: &IdDoServidor,
        resumo: &crate::ordens::ResumoDaAparencia,
    ) -> Result<(), ErroDasContas> {
        #[derive(Deserialize)]
        struct Recusa {
            #[serde(default)]
            erro: String,
            #[serde(default)]
            faltam: Vec<String>,
        }
        let caminho = format!("/interno/v1/servidores-na-vps/{id}/aparencia-atual");
        let corpo = serde_json::to_vec(resumo).map_err(|_| ErroDasContas::RespostaTorta)?;
        let resposta = self
            .pedido(reqwest::Method::PUT, &caminho, corpo)
            .send()
            .await
            .map_err(|_| ErroDasContas::SemConexao)?;
        let status = resposta.status();
        if status.is_success() {
            return Ok(());
        }
        if status.as_u16() == 409 {
            let bytes = resposta
                .bytes()
                .await
                .map_err(|_| ErroDasContas::SemConexao)?;
            if let Ok(recusa) = serde_json::from_slice::<Recusa>(&bytes) {
                if recusa.erro == "imagens_ausentes"
                    && recusa.faltam.iter().all(|h| crate::ordens::e_sha256(h))
                {
                    return Err(ErroDasContas::FaltamImagens(recusa.faltam));
                }
            }
        }
        Err(ErroDasContas::Recusou(status.as_u16()))
    }

    /// Grava o conjunto de MODs real de um servidor (o que o agente leu do
    /// `seeled mods`).
    ///
    /// # Errors
    ///
    /// O [`ErroDasContas`] da conversa (404 de umas contas de antes da 2.0.6).
    pub async fn gravar_mods_atuais(
        &self,
        id: &IdDoServidor,
        resumo: &crate::ordens::ResumoDosMods,
    ) -> Result<(), ErroDasContas> {
        let caminho = format!("/interno/v1/servidores-na-vps/{id}/mods-atuais");
        let corpo = serde_json::to_vec(resumo).map_err(|_| ErroDasContas::RespostaTorta)?;
        let resposta = self
            .pedido(reqwest::Method::PUT, &caminho, corpo)
            .send()
            .await
            .map_err(|_| ErroDasContas::SemConexao)?;
        if resposta.status().is_success() {
            Ok(())
        } else {
            Err(ErroDasContas::Recusou(resposta.status().as_u16()))
        }
    }

    /// Manda os bytes de uma imagem da aparência, endereçada pelo hash.
    ///
    /// # Errors
    ///
    /// O [`ErroDasContas`] da conversa.
    pub async fn gravar_imagem(&self, sha256: &str, bytes: Vec<u8>) -> Result<(), ErroDasContas> {
        if !crate::ordens::e_sha256(sha256) {
            return Err(ErroDasContas::RespostaTorta);
        }
        let caminho = format!("/interno/v1/imagens-de-servidor/{sha256}");
        let carimbo = agora();
        let assinatura = self.chave.assinar("PUT", &caminho, carimbo, &bytes);
        let resposta = self
            .http
            .put(format!("{}{caminho}", self.base))
            .header("Seele-Frota-Carimbo", carimbo.to_string())
            .header("Seele-Frota-Assinatura", assinatura)
            .header("Content-Type", "application/octet-stream")
            .body(bytes)
            .send()
            .await
            .map_err(|_| ErroDasContas::SemConexao)?;
        if resposta.status().is_success() {
            Ok(())
        } else {
            Err(ErroDasContas::Recusou(resposta.status().as_u16()))
        }
    }

    /// Grava um servidor.
    ///
    /// # Errors
    ///
    /// O [`ErroDasContas`] da conversa.
    pub async fn gravar(
        &self,
        id: &IdDoServidor,
        gravacao: &Gravacao,
    ) -> Result<(), ErroDasContas> {
        let caminho = format!("/interno/v1/servidores-na-vps/{id}");
        let corpo = serde_json::to_vec(gravacao).map_err(|_| ErroDasContas::RespostaTorta)?;
        let resposta = self
            .pedido(reqwest::Method::PUT, &caminho, corpo)
            .send()
            .await
            .map_err(|_| ErroDasContas::SemConexao)?;
        if resposta.status().is_success() {
            Ok(())
        } else {
            Err(ErroDasContas::Recusou(resposta.status().as_u16()))
        }
    }

    /// Os servidores da frota, como as contas os veem.
    ///
    /// # Errors
    ///
    /// O [`ErroDasContas`] da conversa.
    pub async fn listar(&self) -> Result<Vec<NaConta>, ErroDasContas> {
        let resposta = self
            .pedido(
                reqwest::Method::GET,
                "/interno/v1/servidores-na-vps",
                Vec::new(),
            )
            .send()
            .await
            .map_err(|_| ErroDasContas::SemConexao)?;
        let status = resposta.status();
        if !status.is_success() {
            return Err(ErroDasContas::Recusou(status.as_u16()));
        }
        let bytes = resposta
            .bytes()
            .await
            .map_err(|_| ErroDasContas::SemConexao)?;
        serde_json::from_slice::<Lista>(&bytes)
            .map(|l| l.servidores)
            .map_err(|_| ErroDasContas::RespostaTorta)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_mensagem_assinada_e_a_combinada() {
        let m = mensagem_assinada(
            "put",
            "/interno/v1/servidores-na-vps/x",
            1_796_342_559,
            b"{}",
        );
        let mut esperada =
            b"seele/frota/interno/v1\nPUT\n/interno/v1/servidores-na-vps/x\n1796342559\n".to_vec();
        esperada.extend_from_slice(&Sha256::digest(b"{}"));
        assert_eq!(m, esperada);
        // O GET assina o resumo do corpo vazio.
        let g = mensagem_assinada("GET", "/a", 1, b"");
        assert!(g.ends_with(&Sha256::digest(b"")));
    }

    #[test]
    fn a_assinatura_confere_com_a_chave_publica() {
        use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
        let chave = ChaveDaFrota::da_semente([5; 32]);
        let texto = chave.assinar("GET", "/a", 7, b"");
        assert!(!texto.contains('='));
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(texto)
            .unwrap();
        let assinatura = Signature::from_slice(&bytes).unwrap();
        let publica = VerifyingKey::from_bytes(&chave.publica()).unwrap();
        assert!(publica
            .verify(&mensagem_assinada("GET", "/a", 7, b""), &assinatura)
            .is_ok());
        assert!(publica
            .verify(&mensagem_assinada("GET", "/b", 7, b""), &assinatura)
            .is_err());
    }

    #[test]
    fn a_chave_guardada_volta_igual_e_o_debug_so_mostra_a_publica() {
        let pasta = tempfile::tempdir().unwrap();
        let c = pasta.path().join("chave-da-frota");
        let a = ChaveDaFrota::carregar_ou_criar(&c).unwrap();
        let b = ChaveDaFrota::carregar_ou_criar(&c).unwrap();
        assert_eq!(a.publica(), b.publica());
        let semente = std::fs::read(&c).unwrap();
        let texto = format!("{a:?}");
        assert!(texto.contains(&a.publica_em_hex()));
        assert!(!texto.contains(&crate::tls::hex(&semente)));
    }

    #[test]
    fn a_gravacao_no_fio() {
        let g = Gravacao {
            conta_titular: "ab".repeat(32),
            codigo_do_servidor: None,
            host_da_frota: Some("h".into()),
            estado: EstadoNaConta::NoAr,
            bancado_por: BancadoPor::Assinatura {
                assinatura_de: "ab".repeat(32),
            },
        };
        let v = serde_json::to_value(&g).unwrap();
        assert_eq!(v["estado"], "no_ar");
        assert_eq!(v["bancado_por"]["assinatura_de"], "ab".repeat(32));
        assert!(v["codigo_do_servidor"].is_null());
    }
}
