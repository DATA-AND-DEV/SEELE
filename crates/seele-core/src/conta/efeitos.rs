//! **Os efeitos Premium que o dono mostra, do lado do app** (2.0.6, pedido do
//! dono de 05/12): o selo no perfil, o brilho e o carimbo nos cartões dos
//! servidores dele. A escolha mora no serviço de contas (`GET`/`PUT
//! /v1/efeitos`, `seele_contas::efeitos`), para valer em todos os aparelhos,
//! no painel e para quem vê:
//!
//! - o **brilho** e o **carimbo** o serviço cumpre sozinho, rebaixando o selo
//!   do servidor que assina ([`super::nomes`] só recebe o que ele mandar);
//! - o **selo no perfil** quem cumpre é o app, que não publica o selo nos
//!   servidores quando ele está escondido (`publicar_selo` da casca).
//!
//! E a **marca dos efeitos**: um número global que anda a cada escolha de
//! qualquer dono (`GET /v1/efeitos/marca`, público). Quando ela muda, os selos
//! dos servidores à vista são perguntados de novo.

use serde::{Deserialize, Serialize};

use super::{Conta, ErroDaConta};

/// O que o dono mostra, como o serviço dá.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeusEfeitos {
    /// O selo no perfil.
    pub selo: bool,
    /// O brilho no cartão dos servidores dele.
    pub brilho: bool,
    /// O carimbo «bancada beta» nos servidores dele.
    pub carimbo: bool,
    /// Se a conta já escolheu alguma vez (sem escolha, tudo ligado).
    #[serde(default)]
    pub escolhido: bool,
    /// A marca global, no instante da resposta.
    #[serde(default)]
    pub marca: i64,
}

/// Uma escolha: só o que muda.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscolhaDeEfeitos {
    /// O selo no perfil.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selo: Option<bool>,
    /// O brilho nos servidores.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brilho: Option<bool>,
    /// O carimbo nos servidores.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carimbo: Option<bool>,
}

impl EscolhaDeEfeitos {
    /// Se não muda nada.
    #[must_use]
    pub fn vazia(&self) -> bool {
        self.selo.is_none() && self.brilho.is_none() && self.carimbo.is_none()
    }
}

/// A resposta da marca pública.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct MarcaDosEfeitos {
    /// O número global.
    pub marca: i64,
}

impl Conta {
    /// `GET /v1/efeitos`.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta`]: sem conta aberta, sem rede, sessão vencida, ou o
    /// serviço de antes da 2.0.6 (`nao_encontrado`).
    pub async fn meus_efeitos(&self) -> Result<MeusEfeitos, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta = self
            .cliente()?
            .pedir_json(reqwest::Method::GET, "/v1/efeitos", None, &sessao)
            .await;
        self.vencida(resposta)
    }

    /// `PUT /v1/efeitos {selo?, brilho?, carimbo?}`: devolve o que vale
    /// depois. Uma escolha vazia não vai ao serviço.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Servico`] com `pedido_invalido` (escolha vazia, aqui
    /// mesmo), e os de [`Self::meus_efeitos`].
    pub async fn escolher_meus_efeitos(
        &self,
        escolha: EscolhaDeEfeitos,
    ) -> Result<MeusEfeitos, ErroDaConta> {
        if escolha.vazia() {
            return Err(ErroDaConta::Servico("pedido_invalido".to_owned()));
        }
        let sessao = self.sessao()?;
        let corpo = serde_json::to_value(escolha).map_err(|_| ErroDaConta::Disco)?;
        let resposta = self
            .cliente()?
            .pedir_json(reqwest::Method::PUT, "/v1/efeitos", Some(corpo), &sessao)
            .await;
        self.vencida(resposta)
    }

    /// `GET /v1/efeitos/marca`, sem sessão.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::SemRede`], ou o serviço de antes da 2.0.6.
    pub async fn marca_dos_efeitos(&self) -> Result<i64, ErroDaConta> {
        Ok(self.cliente()?.marca_dos_efeitos().await?.marca)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conta::servidor_falso::ServidorFalso;
    use crate::conta::{ConfigDaConta, PARAMETROS};

    fn conta(url: &str) -> (Conta, tempfile::TempDir) {
        let pasta = tempfile::tempdir().unwrap();
        let estado = serde_json::json!({ "url": url, "sessao": "s1" });
        std::fs::write(pasta.path().join(crate::conta::ARQUIVO), estado.to_string()).unwrap();
        let conta = Conta::abrir(ConfigDaConta {
            home: pasta.path().to_owned(),
            pasta_da_identidade: pasta.path().to_owned(),
            url: url.to_owned(),
            aparelho: "teste".to_owned(),
            parametros: PARAMETROS,
        })
        .unwrap();
        (conta, pasta)
    }

    #[tokio::test]
    async fn ler_e_escolher_vao_com_a_sessao_e_so_o_que_muda() {
        let servico = ServidorFalso::subir().await;
        let (conta, _pasta) = conta(&servico.url);
        servico.responder(
            "/v1/efeitos",
            200,
            r#"{"selo":true,"brilho":false,"carimbo":true,"escolhido":true,"marca":7}"#,
        );
        let lido = conta.meus_efeitos().await.unwrap();
        assert_eq!(
            lido,
            MeusEfeitos {
                selo: true,
                brilho: false,
                carimbo: true,
                escolhido: true,
                marca: 7
            }
        );
        conta
            .escolher_meus_efeitos(EscolhaDeEfeitos {
                brilho: Some(false),
                ..EscolhaDeEfeitos::default()
            })
            .await
            .unwrap();
        let pedidos: Vec<_> = servico
            .pedidos()
            .into_iter()
            .filter(|p| p.caminho == "/v1/efeitos")
            .collect();
        assert_eq!(pedidos.len(), 2);
        assert_eq!(pedidos[0].metodo, "GET");
        assert_eq!(pedidos[1].metodo, "PUT");
        assert!(pedidos.iter().all(|p| p.com_sessao));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&pedidos[1].corpo).unwrap(),
            serde_json::json!({ "brilho": false })
        );
    }

    #[tokio::test]
    async fn a_escolha_vazia_nao_sai_e_a_marca_vem_sem_sessao() {
        let servico = ServidorFalso::subir().await;
        let (conta, _pasta) = conta(&servico.url);
        let erro = conta
            .escolher_meus_efeitos(EscolhaDeEfeitos::default())
            .await
            .unwrap_err();
        assert_eq!(erro.codigo(), "pedido_invalido");
        assert!(servico.pedidos().is_empty());
        servico.responder("/v1/efeitos/marca", 200, r#"{"marca":42}"#);
        assert_eq!(conta.marca_dos_efeitos().await.unwrap(), 42);
        let pedido = servico.pedidos().pop().unwrap();
        assert!(!pedido.com_sessao);
    }

    #[tokio::test]
    async fn o_servico_de_antes_responde_404() {
        let servico = ServidorFalso::subir().await;
        let (conta, _pasta) = conta(&servico.url);
        servico.responder("/v1/efeitos", 404, r#"{"erro":"nao_encontrado"}"#);
        assert_eq!(
            conta.meus_efeitos().await.unwrap_err().codigo(),
            "nao_encontrado"
        );
    }
}
