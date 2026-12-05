//! O cliente HTTP do serviço de contas: o contrato de
//! `docs/implantar-contas.md` («O contrato da API»), rota por rota, com os
//! tipos do `seele_conta::api`.
//!
//! Só transporte: quem assina, deriva e abre o cofre é [`super::Conta`]. Cada
//! falha vira um [`ErroDaConta`] com nome, que a tela transforma em frase.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;

use seele_conta::api::{
    self, ErroDaApi, PedidoApagarConta, PedidoConfirmar, PedidoCriarConta, PedidoEntrar,
    PedidoGravarListas, PedidoSal, PedidoTrocarSenha, RespostaAparelhos, RespostaDesafio,
    RespostaEntrar, RespostaGravarListas, RespostaListas, RespostaSal,
};

use super::ErroDaConta;

/// O prazo para abrir a conexão com o serviço.
const PRAZO_DE_CONEXAO: Duration = Duration::from_secs(8);
/// O prazo de um pedido inteiro. Generoso: o serviço roda o Argon2id dele ao
/// entrar.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(30);
/// O prazo da espera longa (`GET /v1/eventos`): os 25 s do serviço, e folga
/// para a rede.
const PRAZO_DA_ESPERA: Duration = Duration::from_secs(40);
/// O teto do que se lê de uma resposta: a maior é a das listas (até 500 itens
/// de 64 KiB cifrados num pedido, e a leitura devolve a conta inteira).
const TETO_DA_RESPOSTA: usize = 64 * 1024 * 1024;

/// O cliente de um serviço de contas, num endereço.
#[derive(Debug, Clone)]
pub(crate) struct Cliente {
    base: String,
    http: reqwest::Client,
}

/// Um endereço do serviço que serve: `https://`, ou `http://` só no próprio
/// aparelho (os testes e quem sobe o serviço ao lado). Devolve sem a barra do
/// fim.
pub(crate) fn url_valida(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(url).ok()?;
    let maquina = parsed.host_str()?;
    let local = maquina == "localhost"
        || maquina
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    let serve = match parsed.scheme() {
        "https" => true,
        "http" => local,
        _ => false,
    };
    (serve && parsed.query().is_none() && parsed.username().is_empty()).then(|| url.to_owned())
}

impl Cliente {
    /// O cliente do serviço em `url` ([`url_valida`]).
    pub(crate) fn novo(url: &str) -> Result<Self, ErroDaConta> {
        let base = url_valida(url).ok_or(ErroDaConta::Url)?;
        // O provedor de criptografia, pelo idioma do workspace: idempotente, e
        // sem ele o `rustls-no-provider` entra em pânico ao construir.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(PRAZO_DE_CONEXAO)
            .timeout(PRAZO_DO_PEDIDO)
            .build()
            .map_err(|_| ErroDaConta::Url)?;
        Ok(Self { base, http })
    }

    async fn pedir<T: DeserializeOwned>(
        &self,
        metodo: reqwest::Method,
        caminho: &str,
        corpo: Option<Vec<u8>>,
        sessao: Option<&str>,
    ) -> Result<T, ErroDaConta> {
        let corpo = corpo.map(|corpo| (corpo, "application/json"));
        let bytes = self.pedir_bytes(metodo, caminho, corpo, sessao).await?;
        let bytes = if bytes.is_empty() {
            b"null".to_vec()
        } else {
            bytes
        };
        serde_json::from_slice(&bytes).map_err(|_| ErroDaConta::Servico("formato".to_owned()))
    }

    /// Um pedido, com a resposta de sucesso em bytes, como veio: o JSON das
    /// rotas comuns, ou a imagem cifrada do cofre. `corpo` leva o tipo dele.
    async fn pedir_bytes(
        &self,
        metodo: reqwest::Method,
        caminho: &str,
        corpo: Option<(Vec<u8>, &'static str)>,
        sessao: Option<&str>,
    ) -> Result<Vec<u8>, ErroDaConta> {
        let mut pedido = self
            .http
            .request(metodo, format!("{}{caminho}", self.base))
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some((corpo, tipo)) = corpo {
            pedido = pedido
                .header(reqwest::header::CONTENT_TYPE, tipo)
                .body(corpo);
        }
        if let Some(sessao) = sessao {
            let (nome, valor) = api::cabecalho_da_sessao(sessao);
            pedido = pedido.header(nome, valor);
        }
        let mut resposta = pedido.send().await.map_err(|erro| {
            tracing::info!(erro = %erro, "o serviço de contas não respondeu");
            ErroDaConta::SemRede
        })?;
        let status = resposta.status();
        let mut bytes = Vec::new();
        while let Some(pedaco) = resposta.chunk().await.map_err(|_| ErroDaConta::SemRede)? {
            if bytes.len().saturating_add(pedaco.len()) > TETO_DA_RESPOSTA {
                return Err(ErroDaConta::Servico("grande_demais".to_owned()));
            }
            bytes.extend_from_slice(&pedaco);
        }
        if status.is_success() {
            return Ok(bytes);
        }
        let codigo = serde_json::from_slice::<ErroDaApi>(&bytes)
            .map(|erro| erro.erro)
            .unwrap_or_else(|_| format!("http_{}", status.as_u16()));
        Err(ErroDaConta::do_servico(
            status.as_u16(),
            &codigo,
            sessao.is_some(),
        ))
    }

    /// Um `GET` com a sessão que devolve os bytes como vieram (as imagens
    /// da aparência real, [`super::aparencia_da_vps`]).
    pub(crate) async fn pedir_bytes_com_sessao(
        &self,
        caminho: &str,
        sessao: &str,
    ) -> Result<Vec<u8>, ErroDaConta> {
        self.pedir_bytes(reqwest::Method::GET, caminho, None, Some(sessao))
            .await
    }

    /// Um pedido JSON com a sessão, para as rotas da turma beta
    /// ([`super::beta`]).
    pub(crate) async fn pedir_json<T: DeserializeOwned>(
        &self,
        metodo: reqwest::Method,
        caminho: &str,
        corpo: Option<serde_json::Value>,
        sessao: &str,
    ) -> Result<T, ErroDaConta> {
        let corpo = corpo
            .map(|corpo| serde_json::to_vec(&corpo))
            .transpose()
            .map_err(|_| ErroDaConta::Disco)?;
        self.pedir(metodo, caminho, corpo, Some(sessao)).await
    }

    async fn post<C: Serialize, T: DeserializeOwned>(
        &self,
        caminho: &str,
        corpo: &C,
        sessao: Option<&str>,
    ) -> Result<T, ErroDaConta> {
        let corpo = serde_json::to_vec(corpo).map_err(|_| ErroDaConta::Disco)?;
        self.pedir(reqwest::Method::POST, caminho, Some(corpo), sessao)
            .await
    }

    /// `GET /v1/eventos`: a espera longa. Sem marcas, responde na hora com as
    /// de agora; com elas, quando alguma anda ou depois de 25 s.
    pub(crate) async fn eventos(
        &self,
        sessao: &str,
        tem: Option<&api::MarcasDaConta>,
    ) -> Result<api::MarcasDaConta, ErroDaConta> {
        let caminho = tem.map_or_else(
            || api::rotas::EVENTOS.to_owned(),
            api::MarcasDaConta::caminho,
        );
        let (nome, valor) = api::cabecalho_da_sessao(sessao);
        let resposta = self
            .http
            .get(format!("{}{caminho}", self.base))
            .header(reqwest::header::ACCEPT, "application/json")
            .header(nome, valor)
            .timeout(PRAZO_DA_ESPERA)
            .send()
            .await
            .map_err(|_| ErroDaConta::SemRede)?;
        let status = resposta.status();
        let bytes = resposta.bytes().await.map_err(|_| ErroDaConta::SemRede)?;
        if status.is_success() {
            return serde_json::from_slice(&bytes)
                .map_err(|_| ErroDaConta::Servico("formato".to_owned()));
        }
        let codigo = serde_json::from_slice::<ErroDaApi>(&bytes)
            .map(|erro| erro.erro)
            .unwrap_or_else(|_| format!("http_{}", status.as_u16()));
        Err(ErroDaConta::do_servico(status.as_u16(), &codigo, true))
    }

    /// `POST /v1/desafio`.
    pub(crate) async fn desafio(&self) -> Result<api::Desafio, ErroDaConta> {
        let resposta: RespostaDesafio = self
            .post(api::rotas::DESAFIO, &serde_json::json!({}), None)
            .await?;
        Ok(resposta.desafio)
    }

    /// `POST /v1/contas`.
    pub(crate) async fn criar(&self, pedido: &PedidoCriarConta) -> Result<(), ErroDaConta> {
        let _: serde_json::Value = self.post(api::rotas::CONTAS, pedido, None).await?;
        Ok(())
    }

    /// `POST /v1/confirmar`.
    pub(crate) async fn confirmar(&self, token: &str) -> Result<(), ErroDaConta> {
        let pedido = PedidoConfirmar {
            token: token.to_owned(),
        };
        let _: serde_json::Value = self.post(api::rotas::CONFIRMAR, &pedido, None).await?;
        Ok(())
    }

    /// `POST /v1/sal`.
    pub(crate) async fn sal(&self, email: &str) -> Result<api::Sal, ErroDaConta> {
        let pedido = PedidoSal {
            email: email.to_owned(),
        };
        let resposta: RespostaSal = self.post(api::rotas::SAL, &pedido, None).await?;
        Ok(resposta.sal)
    }

    /// `POST /v1/entrar`.
    pub(crate) async fn entrar(
        &self,
        pedido: &PedidoEntrar,
    ) -> Result<RespostaEntrar, ErroDaConta> {
        self.post(api::rotas::ENTRAR, pedido, None).await
    }

    /// `POST /v1/sair`.
    pub(crate) async fn sair(&self, sessao: &str) -> Result<(), ErroDaConta> {
        let _: serde_json::Value = self
            .post(api::rotas::SAIR, &serde_json::json!({}), Some(sessao))
            .await?;
        Ok(())
    }

    /// `GET /v1/aparelhos`.
    pub(crate) async fn aparelhos(&self, sessao: &str) -> Result<RespostaAparelhos, ErroDaConta> {
        self.pedir(
            reqwest::Method::GET,
            api::rotas::APARELHOS,
            None,
            Some(sessao),
        )
        .await
    }

    /// `DELETE /v1/aparelhos/{id}`.
    pub(crate) async fn encerrar_aparelho(
        &self,
        sessao: &str,
        id: &str,
    ) -> Result<(), ErroDaConta> {
        let _: serde_json::Value = self
            .pedir(
                reqwest::Method::DELETE,
                &api::rotas::aparelho(id),
                None,
                Some(sessao),
            )
            .await?;
        Ok(())
    }

    /// `POST /v1/senha`.
    pub(crate) async fn trocar_senha(
        &self,
        pedido: &PedidoTrocarSenha,
        sessao: Option<&str>,
    ) -> Result<(), ErroDaConta> {
        let _: serde_json::Value = self.post(api::rotas::SENHA, pedido, sessao).await?;
        Ok(())
    }

    /// `GET /v1/listas?desde=…`.
    pub(crate) async fn listas(
        &self,
        sessao: &str,
        desde: u64,
    ) -> Result<RespostaListas, ErroDaConta> {
        self.pedir(
            reqwest::Method::GET,
            &api::rotas::listas_desde(desde),
            None,
            Some(sessao),
        )
        .await
    }

    /// `POST /v1/listas`.
    pub(crate) async fn gravar_listas(
        &self,
        sessao: &str,
        pedido: &PedidoGravarListas,
    ) -> Result<RespostaGravarListas, ErroDaConta> {
        self.post(api::rotas::LISTAS, pedido, Some(sessao)).await
    }

    /// `PUT /v1/imagens/{id}`: guarda uma imagem cifrada no cofre (o corpo é
    /// o cifrado, cru). O `id` já passou por `seele_conta::imagens::id_valido`.
    pub(crate) async fn gravar_imagem(
        &self,
        sessao: &str,
        id: &str,
        cifrado: Vec<u8>,
    ) -> Result<(), ErroDaConta> {
        self.pedir_bytes(
            reqwest::Method::PUT,
            &api::rotas::imagem(id),
            Some((cifrado, "application/octet-stream")),
            Some(sessao),
        )
        .await
        .map(drop)
    }

    /// `GET /v1/imagens/{id}`: a imagem cifrada, crua.
    pub(crate) async fn ler_imagem(&self, sessao: &str, id: &str) -> Result<Vec<u8>, ErroDaConta> {
        self.pedir_bytes(
            reqwest::Method::GET,
            &api::rotas::imagem(id),
            None,
            Some(sessao),
        )
        .await
    }

    /// `DELETE /v1/imagens/{id}`.
    pub(crate) async fn apagar_imagem(&self, sessao: &str, id: &str) -> Result<(), ErroDaConta> {
        self.pedir_bytes(
            reqwest::Method::DELETE,
            &api::rotas::imagem(id),
            None,
            Some(sessao),
        )
        .await
        .map(drop)
    }

    /// `GET /v1/exportar`, como veio.
    pub(crate) async fn exportar(&self, sessao: &str) -> Result<serde_json::Value, ErroDaConta> {
        self.pedir(
            reqwest::Method::GET,
            api::rotas::EXPORTAR,
            None,
            Some(sessao),
        )
        .await
    }

    /// `GET /v1/resolver/{nome}`, **sem sessão** (desenho de 03/12, pedaço B):
    /// o apontamento assinado de um nome. Quem confere a assinatura é
    /// [`super::nomes`].
    pub(crate) async fn resolver(
        &self,
        nome: &seele_proto::nome_do_servidor::NomeDoServidor,
    ) -> Result<super::nomes::RespostaDoResolver, ErroDaConta> {
        // O nome já passou por `NomeDoServidor::ler`: `[a-z0-9-]`, nada a
        // escapar no caminho.
        self.pedir(
            reqwest::Method::GET,
            &format!("/v1/resolver/{nome}"),
            None,
            None,
        )
        .await
    }

    /// `GET /v1/nome-do-codigo/{codigo}`, **sem sessão**: o caminho de volta
    /// do [`Self::resolver`], com a mesma resposta assinada. Quem confere é
    /// [`super::nomes`].
    pub(crate) async fn nome_do_codigo(
        &self,
        codigo: &seele_proto::codigo_do_servidor::CodigoDoServidor,
    ) -> Result<super::nomes::RespostaDoResolver, ErroDaConta> {
        // A forma de exibição: `[0-9A-Z-]`, nada a escapar no caminho.
        self.pedir(
            reqwest::Method::GET,
            &format!("/v1/nome-do-codigo/{codigo}"),
            None,
            None,
        )
        .await
    }

    /// `GET /v1/efeitos/marca`, **sem sessão**: a marca global dos efeitos
    /// Premium ([`super::efeitos`]), que anda a cada escolha de qualquer dono.
    pub(crate) async fn marca_dos_efeitos(
        &self,
    ) -> Result<super::efeitos::MarcaDosEfeitos, ErroDaConta> {
        self.pedir(reqwest::Method::GET, "/v1/efeitos/marca", None, None)
            .await
    }

    /// `GET /v1/selo-do-servidor/{codigo}`, **sem sessão**: o selo de um
    /// servidor sem nome `seele://` (o do servidor com nome vem no
    /// [`Self::nome_do_codigo`]). Quem confere é [`super::nomes`].
    pub(crate) async fn selo_do_servidor(
        &self,
        codigo: &seele_proto::codigo_do_servidor::CodigoDoServidor,
    ) -> Result<super::nomes::RespostaDoSelo, ErroDaConta> {
        self.pedir(
            reqwest::Method::GET,
            &format!("/v1/selo-do-servidor/{codigo}"),
            None,
            None,
        )
        .await
    }

    /// `POST /v1/credencial` (desenho de 03/12, pedaço B): a credencial
    /// Premium desta conta, no transporte `base64url.base64url`. Quem confere
    /// é [`super::premium`].
    pub(crate) async fn credencial(
        &self,
        sessao: &str,
    ) -> Result<super::premium::RespostaDaCredencial, ErroDaConta> {
        self.post("/v1/credencial", &serde_json::json!({}), Some(sessao))
            .await
    }

    /// `POST /v1/selo`: o selo do perfil, para o titular Premium.
    pub(crate) async fn selo(
        &self,
        sessao: &str,
    ) -> Result<super::premium::RespostaDoSelo, ErroDaConta> {
        self.post("/v1/selo", &serde_json::json!({}), Some(sessao))
            .await
    }

    /// `GET /v1/plano` (desenho de 03/12, pedaço B), só o que o app lê dele:
    /// a chave geral do Premium.
    pub(crate) async fn plano(
        &self,
        sessao: &str,
    ) -> Result<super::premium::RespostaDoPlano, ErroDaConta> {
        self.pedir(reqwest::Method::GET, "/v1/plano", None, Some(sessao))
            .await
    }

    /// `DELETE /v1/conta`.
    pub(crate) async fn apagar(
        &self,
        pedido: &PedidoApagarConta,
        sessao: Option<&str>,
    ) -> Result<(), ErroDaConta> {
        let corpo = serde_json::to_vec(pedido).map_err(|_| ErroDaConta::Disco)?;
        let _: serde_json::Value = self
            .pedir(
                reqwest::Method::DELETE,
                api::rotas::CONTA,
                Some(corpo),
                sessao,
            )
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::url_valida;

    #[test]
    fn so_https_ou_o_proprio_aparelho() {
        assert_eq!(
            url_valida("https://contas.seele.sh/").as_deref(),
            Some("https://contas.seele.sh")
        );
        assert_eq!(
            url_valida("http://127.0.0.1:8080").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert!(url_valida("http://localhost:9").is_some());
        assert!(url_valida("http://[::1]:9").is_some());
        assert_eq!(
            url_valida("http://contas.seele.sh"),
            None,
            "sem TLS fora daqui"
        );
        assert_eq!(url_valida("ftp://contas.seele.sh"), None);
        assert_eq!(url_valida("https://a@contas.seele.sh"), None);
        assert_eq!(url_valida("contas.seele.sh"), None);
    }
}
