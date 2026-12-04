//! **A turma beta, do lado do app** (2.0.3; desenho
//! `docs/superpowers/specs/2026-12-04-beta-testers-design.md`): CONFIGURAÇÕES ›
//! CONTA › Programa beta lê a turma da conta, aceita um convite colado, liga
//! ou desliga os agradecimentos e sai. As rotas são as do serviço de contas
//! (`seele_contas::beta`), com a sessão deste aparelho.
//!
//! O que a turma **dá** no app (o selo, a moldura Prisma, o canal beta) não
//! sai daqui: sai do selo assinado ([`super::premium`]), que é a única fonte
//! que o app confere. Por isso aceitar ou sair esquece o selo guardado, e a
//! próxima leitura já pergunta de novo.

use serde::{Deserialize, Serialize};

use super::{Conta, ErroDaConta};

/// A turma desta conta, como `GET /v1/beta` a dá.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurmaBeta {
    /// Se está na turma.
    pub turma: bool,
    /// O «beta tester nº N».
    pub numero: Option<i64>,
    /// Desde quando, em segundos Unix.
    pub desde: Option<u64>,
    /// `convite` ou `administrador`.
    pub origem: Option<String>,
    /// O apelido dos agradecimentos, ou `None` (desligado).
    pub agradecimentos: Option<String>,
}

#[derive(Deserialize)]
struct RespostaDoAceite {
    numero: i64,
}

#[derive(Deserialize)]
struct RespostaDosAgradecimentos {
    agradecimentos: Option<String>,
}

impl Conta {
    /// `GET /v1/beta`.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta`]: sem conta aberta, sem rede, sessão vencida.
    pub async fn turma_beta(&self) -> Result<TurmaBeta, ErroDaConta> {
        let sessao = self.sessao()?;
        self.cliente()?.turma_beta(&sessao).await
    }

    /// `POST /v1/beta/aceitar {codigo}`: devolve o número na turma. O selo
    /// guardado é esquecido (o próximo pedido já vem «Beta tester»).
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Servico`] com `convite_invalido`, `ja_e_beta` ou
    /// `turma_cheia`; [`ErroDaConta::Limite`] com erros demais na hora.
    pub async fn aceitar_convite_beta(&self, codigo: &str) -> Result<i64, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta: RespostaDoAceite = self
            .cliente()?
            .aceitar_convite_beta(&sessao, codigo)
            .await?;
        self.esquecer_premium();
        Ok(resposta.numero)
    }

    /// `PUT /v1/beta/agradecimentos {apelido | null}`.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Servico`] com `nao_e_beta` ou `pedido_invalido`.
    pub async fn agradecimentos_beta(
        &self,
        apelido: Option<&str>,
    ) -> Result<Option<String>, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta: RespostaDosAgradecimentos = self
            .cliente()?
            .agradecimentos_beta(&sessao, apelido)
            .await?;
        Ok(resposta.agradecimentos)
    }

    /// `DELETE /v1/beta`: sai da turma, e o selo guardado é esquecido.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Servico`] com `isento_so_pela_linha`.
    pub async fn sair_da_turma_beta(&self) -> Result<(), ErroDaConta> {
        let sessao = self.sessao()?;
        self.cliente()?.sair_da_turma_beta(&sessao).await?;
        self.esquecer_premium();
        Ok(())
    }
}

impl super::cliente::Cliente {
    pub(crate) async fn turma_beta(&self, sessao: &str) -> Result<TurmaBeta, ErroDaConta> {
        self.pedir_json(reqwest::Method::GET, "/v1/beta", None, sessao)
            .await
    }

    async fn aceitar_convite_beta(
        &self,
        sessao: &str,
        codigo: &str,
    ) -> Result<RespostaDoAceite, ErroDaConta> {
        self.pedir_json(
            reqwest::Method::POST,
            "/v1/beta/aceitar",
            Some(serde_json::json!({ "codigo": codigo })),
            sessao,
        )
        .await
    }

    async fn agradecimentos_beta(
        &self,
        sessao: &str,
        apelido: Option<&str>,
    ) -> Result<RespostaDosAgradecimentos, ErroDaConta> {
        self.pedir_json(
            reqwest::Method::PUT,
            "/v1/beta/agradecimentos",
            Some(serde_json::json!({ "apelido": apelido })),
            sessao,
        )
        .await
    }

    async fn sair_da_turma_beta(&self, sessao: &str) -> Result<(), ErroDaConta> {
        let _: serde_json::Value = self
            .pedir_json(reqwest::Method::DELETE, "/v1/beta", None, sessao)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// **As rotas da turma pelo HTTP**, contra o serviço de contas de mentira.
    mod pelo_servico {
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
        async fn aceitar_leva_o_codigo_com_a_sessao_e_a_turma_volta_lida() {
            let servico = ServidorFalso::subir().await;
            let (conta, _pasta) = conta(&servico.url);
            servico.responder(
                "/v1/beta/aceitar",
                200,
                r#"{"numero":14,"desde":1800000000}"#,
            );
            assert_eq!(conta.aceitar_convite_beta("BETA-0123A").await.unwrap(), 14);
            let pedido = servico
                .pedidos()
                .into_iter()
                .find(|p| p.caminho == "/v1/beta/aceitar")
                .unwrap();
            assert_eq!(pedido.metodo, "POST");
            assert!(pedido.com_sessao);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&pedido.corpo).unwrap(),
                serde_json::json!({ "codigo": "BETA-0123A" })
            );

            servico.responder(
                "/v1/beta",
                200,
                r#"{"turma":true,"numero":14,"desde":1800000000,"origem":"convite","agradecimentos":null}"#,
            );
            assert_eq!(
                conta.turma_beta().await.unwrap(),
                TurmaBeta {
                    turma: true,
                    numero: Some(14),
                    desde: Some(1_800_000_000),
                    origem: Some("convite".to_owned()),
                    agradecimentos: None,
                }
            );
        }

        #[tokio::test]
        async fn o_convite_ruim_chega_como_o_codigo_do_servico() {
            let servico = ServidorFalso::subir().await;
            let (conta, _pasta) = conta(&servico.url);
            servico.responder("/v1/beta/aceitar", 400, r#"{"erro":"convite_invalido"}"#);
            let erro = conta.aceitar_convite_beta("BETA-ruim").await.unwrap_err();
            assert_eq!(erro.codigo(), "convite_invalido");
            servico.responder("/v1/beta/aceitar", 429, r#"{"erro":"limite"}"#);
            let erro = conta.aceitar_convite_beta("BETA-ruim").await.unwrap_err();
            assert_eq!(erro, ErroDaConta::Limite);
        }
    }
}
