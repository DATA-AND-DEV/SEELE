//! **O cliente da frota do SEELE** (desenho de hospedagem, nomes e Premium,
//! pedaços C e F): o «Na VPS do SEELE» do HOSPEDAR.
//!
//! Quem tem a credencial Premium com cota (`servidores_na_vps`) e a chave
//! geral ligada pede um servidor cego à frota; o dono dele é a identidade de
//! quem pediu, e a resposta traz o **convite de dono** de sempre, que só quem
//! pediu recebe, uma vez. O app entra por ele como dono.
//!
//! # O contrato (servido pelo controlador da frota, `crates/seele-frota`)
//!
//! - `POST {frota}/v1/servidores`, com `Authorization: SEELE-Premium
//!   <credencial>` e o corpo [`PedidoDeServidor`], `{nome, linha?, porta}`
//!   (a linha de servidor, e quem pode entrar: `{"modo": "portao"}` ou
//!   `{"modo": "senha", "senha_phc": "$argon2id$…"}`; **a senha em texto
//!   claro não sai do app**, só o hash que o servidor grava):
//!   - `201 {id, convite_de_dono}`: o servidor está no ar;
//!   - `202 {id, convite_de_dono: null, estado: "criando"}`: nenhum host tinha
//!     folga, e a frota pediu um novo, o que leva minutos. O app pergunta
//!     `GET {frota}/v1/servidores/{id}`, com o mesmo cabeçalho, até
//!     `200 {id, estado: "no_ar", convite_de_dono}`.
//! - `GET {frota}/v1/linhas`, sem credencial: `200 {linhas: ["2"]}`, as
//!   linhas de servidor que a frota hospeda ([`ClienteDaFrota::linhas`]).
//! - As recusas são `{erro}`: `403 frota_desligada | sem_cota | sem_direito`,
//!   `401 credencial_invalida`, `422 linha_indisponivel | porta_invalida`,
//!   `429 devagar` ([`ErroDaFrota`]).
//!
//! **O endereço é configurável** ([`VARIAVEL_DA_FROTA`]) e não há padrão: até
//! a frota existir, nada aqui vai à rede.

use std::time::Duration;

use serde::Deserialize;

/// A variável com o endereço do controlador da frota (`https://`, ou
/// `http://` só neste aparelho).
pub const VARIAVEL_DA_FROTA: &str = "SEELE_FROTA";

/// O endereço da frota oficial: o controlador atrás do Caddy de
/// `contas.seele.sh` (`handle_path /frota/*`, desde 04/12/2026). A variável
/// [`VARIAVEL_DA_FROTA`] passa à frente dele.
pub const URL_DA_FROTA_PADRAO: Option<&str> = Some("https://contas.seele.sh/frota");

/// O cabeçalho com que a credencial Premium vai à frota e ao retransmissor.
pub const ESQUEMA_DA_AUTORIZACAO: &str = "SEELE-Premium";

/// O prazo de um pedido à frota.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(20);

/// O teto do que se lê de uma resposta da frota.
const TETO_DA_RESPOSTA: usize = 64 * 1024;

/// O prazo da pergunta pelas linhas: a tela de HOSPEDAR espera por ela.
const PRAZO_DAS_LINHAS: Duration = Duration::from_secs(4);

/// **Quem pode entrar** no servidor pedido: os dois modos do HOSPEDAR.
#[derive(Clone, PartialEq, Eq)]
pub enum PortaDoPedido {
    /// «Com a sua aprovação»: a portaria ligada.
    Portao,
    /// «Com senha»: o hash Argon2id (PHC) da senha, calculado neste aparelho
    /// com a mesma função com que o servidor grava a dele. O `Debug` não o
    /// mostra.
    Senha {
        /// O PHC, `$argon2id$v=19$…`.
        senha_phc: String,
    },
}

impl std::fmt::Debug for PortaDoPedido {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Portao => f.write_str("Portao"),
            Self::Senha { .. } => f.debug_struct("Senha").finish_non_exhaustive(),
        }
    }
}

/// O pedido de um servidor à frota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoDeServidor {
    /// O nome que a pessoa deu.
    pub nome: String,
    /// A linha de servidor (como `LinhaParaHospedar.linha`); `None` é a
    /// padrão da frota.
    pub linha: Option<String>,
    /// Quem pode entrar.
    pub porta: PortaDoPedido,
}

impl PedidoDeServidor {
    /// O corpo do `POST`.
    fn corpo(&self) -> serde_json::Value {
        let porta = match &self.porta {
            PortaDoPedido::Portao => serde_json::json!({ "modo": "portao" }),
            PortaDoPedido::Senha { senha_phc } => {
                serde_json::json!({ "modo": "senha", "senha_phc": senha_phc })
            }
        };
        let mut corpo = serde_json::Map::new();
        corpo.insert("nome".into(), self.nome.trim().into());
        if let Some(linha) = &self.linha {
            corpo.insert("linha".into(), linha.clone().into());
        }
        corpo.insert("porta".into(), porta);
        serde_json::Value::Object(corpo)
    }
}

/// O endereço da frota que este aparelho usa, se há um que serve.
#[must_use]
pub fn url_da_frota() -> Option<String> {
    std::env::var(VARIAVEL_DA_FROTA)
        .ok()
        .filter(|url| !url.trim().is_empty())
        .or_else(|| URL_DA_FROTA_PADRAO.map(str::to_owned))
        .and_then(|url| crate::conta::url_que_serve(&url))
}

/// Por que a frota não deu o servidor. A frase é da casca, pelo
/// [`ErroDaFrota::codigo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDaFrota {
    /// Este aparelho não conhece frota nenhuma.
    SemFrota,
    /// A chave da frota está desligada (`403 frota_desligada`).
    FrotaDesligada,
    /// A cota de servidores acabou (`403 sem_cota`).
    SemCota,
    /// A credencial não dá servidores (`403 sem_direito`).
    SemDireito,
    /// A credencial venceu ou não é do serviço (`401 credencial_invalida`).
    CredencialInvalida,
    /// Pedidos demais (`429 devagar`).
    Devagar,
    /// A frota não hospeda a linha pedida (`422 linha_indisponivel`).
    LinhaIndisponivel,
    /// O modo de entrar não serve (`422 porta_invalida`).
    PortaInvalida,
    /// A frota não respondeu.
    SemRede,
    /// A frota respondeu outra coisa.
    Resposta,
    /// O servidor não ficou pronto no prazo.
    Demorou,
}

impl ErroDaFrota {
    /// O nome estável, para a tela.
    #[must_use]
    pub fn codigo(self) -> &'static str {
        match self {
            Self::SemFrota => "frota_sem_endereco",
            Self::FrotaDesligada => "frota_desligada",
            Self::SemCota => "sem_cota",
            Self::SemDireito => "sem_direito",
            Self::CredencialInvalida => "credencial_invalida",
            Self::Devagar => "devagar",
            Self::LinhaIndisponivel => "linha_indisponivel",
            Self::PortaInvalida => "porta_invalida",
            Self::SemRede => "frota_sem_rede",
            Self::Resposta => "frota_resposta",
            Self::Demorou => "frota_demorou",
        }
    }

    /// O erro de uma recusa da frota.
    fn da_recusa(status: u16, codigo: &str) -> Self {
        match (status, codigo) {
            (_, "frota_desligada") => Self::FrotaDesligada,
            (_, "sem_cota") => Self::SemCota,
            (_, "sem_direito") => Self::SemDireito,
            (_, "linha_indisponivel") => Self::LinhaIndisponivel,
            (_, "porta_invalida") => Self::PortaInvalida,
            (401, _) | (_, "credencial_invalida") => Self::CredencialInvalida,
            (429, _) | (_, "devagar") => Self::Devagar,
            _ => Self::Resposta,
        }
    }
}

impl std::fmt::Display for ErroDaFrota {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.codigo())
    }
}

impl std::error::Error for ErroDaFrota {}

/// O que a frota respondeu sobre um servidor.
#[derive(Clone, PartialEq, Eq)]
pub enum ServidorDaFrota {
    /// No ar, com o convite de dono (`seele://…`), que só vem uma vez.
    NoAr {
        /// O id do servidor na frota.
        id: String,
        /// O convite de dono, como o servidor cego o imprime.
        convite_de_dono: String,
    },
    /// Ainda nascendo: perguntar de novo.
    Criando {
        /// O id do servidor na frota.
        id: String,
    },
}

impl std::fmt::Debug for ServidorDaFrota {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // O convite de dono é uma credencial: não vai a registro nenhum.
        match self {
            Self::NoAr { id, .. } => f
                .debug_struct("NoAr")
                .field("id", id)
                .finish_non_exhaustive(),
            Self::Criando { id } => f.debug_struct("Criando").field("id", id).finish(),
        }
    }
}

#[derive(Deserialize)]
struct Resposta {
    id: String,
    #[serde(default)]
    convite_de_dono: Option<String>,
}

#[derive(Deserialize)]
struct Recusa {
    erro: String,
}

/// Um id que cabe num caminho sem escapar nada.
fn id_que_serve(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// O cliente da frota, num endereço.
#[derive(Debug, Clone)]
pub struct ClienteDaFrota {
    base: String,
    http: reqwest::Client,
}

impl ClienteDaFrota {
    /// O cliente da frota em `url`.
    ///
    /// # Errors
    ///
    /// [`ErroDaFrota::SemFrota`] com um endereço que não serve.
    pub fn novo(url: &str) -> Result<Self, ErroDaFrota> {
        let base = crate::conta::url_que_serve(url).ok_or(ErroDaFrota::SemFrota)?;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(PRAZO_DO_PEDIDO)
            .build()
            .map_err(|_| ErroDaFrota::SemFrota)?;
        Ok(Self { base, http })
    }

    /// `POST /v1/servidores`: pede um servidor.
    ///
    /// # Errors
    ///
    /// [`ErroDaFrota`].
    pub async fn pedir(
        &self,
        credencial: &str,
        pedido: &PedidoDeServidor,
    ) -> Result<ServidorDaFrota, ErroDaFrota> {
        let pedido = self
            .http
            .post(format!("{}/v1/servidores", self.base))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(pedido.corpo().to_string());
        self.mandar(pedido, credencial).await
    }

    /// `GET /v1/linhas`: as linhas de servidor que a frota hospeda agora,
    /// sem credencial e com prazo curto.
    ///
    /// # Errors
    ///
    /// [`ErroDaFrota::SemRede`], ou [`ErroDaFrota::Resposta`] para o que não
    /// é uma lista de linhas.
    pub async fn linhas(&self) -> Result<Vec<String>, ErroDaFrota> {
        #[derive(Deserialize)]
        struct Linhas {
            linhas: Vec<String>,
        }
        let mut resposta = self
            .http
            .get(format!("{}/v1/linhas", self.base))
            .header(reqwest::header::ACCEPT, "application/json")
            .timeout(PRAZO_DAS_LINHAS)
            .send()
            .await
            .map_err(|_| ErroDaFrota::SemRede)?;
        if resposta.status().as_u16() != 200 {
            return Err(ErroDaFrota::Resposta);
        }
        let mut bytes = Vec::new();
        while let Some(pedaco) = resposta.chunk().await.map_err(|_| ErroDaFrota::SemRede)? {
            if bytes.len().saturating_add(pedaco.len()) > TETO_DA_RESPOSTA {
                return Err(ErroDaFrota::Resposta);
            }
            bytes.extend_from_slice(&pedaco);
        }
        let lidas: Linhas = serde_json::from_slice(&bytes).map_err(|_| ErroDaFrota::Resposta)?;
        // Só o que tem forma de linha (`2`, `0.15`): o resto vai à tela.
        Ok(lidas
            .linhas
            .into_iter()
            .filter(|l| {
                !l.is_empty() && l.len() <= 16 && l.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            })
            .take(32)
            .collect())
    }

    /// `GET /v1/servidores/{id}`: como está o servidor pedido.
    ///
    /// # Errors
    ///
    /// [`ErroDaFrota`]; [`ErroDaFrota::Resposta`] com um id que não serve.
    pub async fn estado(&self, credencial: &str, id: &str) -> Result<ServidorDaFrota, ErroDaFrota> {
        if !id_que_serve(id) {
            return Err(ErroDaFrota::Resposta);
        }
        let pedido = self.http.get(format!("{}/v1/servidores/{id}", self.base));
        self.mandar(pedido, credencial).await
    }

    async fn mandar(
        &self,
        pedido: reqwest::RequestBuilder,
        credencial: &str,
    ) -> Result<ServidorDaFrota, ErroDaFrota> {
        let mut resposta = pedido
            .header(
                reqwest::header::AUTHORIZATION,
                format!("{ESQUEMA_DA_AUTORIZACAO} {credencial}"),
            )
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| ErroDaFrota::SemRede)?;
        let status = resposta.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(pedaco) = resposta.chunk().await.map_err(|_| ErroDaFrota::SemRede)? {
            if bytes.len().saturating_add(pedaco.len()) > TETO_DA_RESPOSTA {
                return Err(ErroDaFrota::Resposta);
            }
            bytes.extend_from_slice(&pedaco);
        }
        if !(200..300).contains(&status) {
            let codigo = serde_json::from_slice::<Recusa>(&bytes)
                .map(|recusa| recusa.erro)
                .unwrap_or_default();
            return Err(ErroDaFrota::da_recusa(status, &codigo));
        }
        let lida: Resposta = serde_json::from_slice(&bytes).map_err(|_| ErroDaFrota::Resposta)?;
        if !id_que_serve(&lida.id) {
            return Err(ErroDaFrota::Resposta);
        }
        match lida
            .convite_de_dono
            .filter(|convite| !convite.trim().is_empty())
        {
            Some(convite_de_dono) if status != 202 => Ok(ServidorDaFrota::NoAr {
                id: lida.id,
                convite_de_dono,
            }),
            _ => Ok(ServidorDaFrota::Criando { id: lida.id }),
        }
    }
}

/// **Pede e espera ficar no ar**: o `POST`, e, se a frota está criando um
/// host, o `GET` a cada `intervalo` até o convite chegar ou o `prazo` passar.
/// A credencial é pedida a `credencial` a cada vez: a espera pode levar
/// minutos, e ela vale uma hora.
///
/// # Errors
///
/// [`ErroDaFrota`]; [`ErroDaFrota::Demorou`] passado o prazo,
/// [`ErroDaFrota::SemDireito`] quando a credencial deixa de existir.
pub async fn pedir_e_esperar<F, P>(
    cliente: &ClienteDaFrota,
    credencial: F,
    pedido: &PedidoDeServidor,
    intervalo: Duration,
    prazo: Duration,
) -> Result<(String, String), ErroDaFrota>
where
    F: Fn() -> P,
    P: std::future::Future<Output = Option<String>>,
{
    let inicio = tokio::time::Instant::now();
    let transporte = credencial().await.ok_or(ErroDaFrota::SemDireito)?;
    let mut servidor = cliente.pedir(&transporte, pedido).await?;
    loop {
        match servidor {
            ServidorDaFrota::NoAr {
                id,
                convite_de_dono,
            } => return Ok((id, convite_de_dono)),
            ServidorDaFrota::Criando { id } => {
                if inicio.elapsed() + intervalo > prazo {
                    return Err(ErroDaFrota::Demorou);
                }
                tokio::time::sleep(intervalo).await;
                let transporte = credencial().await.ok_or(ErroDaFrota::SemDireito)?;
                servidor = match cliente.estado(&transporte, &id).await {
                    // Uma falha de rede no meio da espera não desiste.
                    Err(ErroDaFrota::SemRede) => ServidorDaFrota::Criando { id },
                    outro => outro?,
                };
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conta::servidor_falso::ServidorFalso;

    const CREDENCIAL: &str = "AAAA.BBBB";

    async fn com_credencial() -> Option<String> {
        Some(CREDENCIAL.to_owned())
    }

    /// O pedido de um app de antes da linha e do modo: o portão, sem linha.
    fn no_portao(nome: &str) -> PedidoDeServidor {
        PedidoDeServidor {
            nome: nome.to_owned(),
            linha: None,
            porta: PortaDoPedido::Portao,
        }
    }

    #[tokio::test]
    async fn no_ar_de_primeira_vem_o_convite_de_dono() {
        let frota = ServidorFalso::subir().await;
        frota.responder(
            "/v1/servidores",
            201,
            // A forma real da frota (t12x): com o nome, o estado e o código.
            r#"{"id":"srv-1","nome":"Clube do Vale","estado":"no_ar","codigo":"7JYFP-0GJV9-SRZ2E-1AVFY","convite_de_dono":"seele://203.0.113.9:8383?fp=ab&convite=DONO"}"#,
        );
        let cliente = ClienteDaFrota::novo(&frota.url).unwrap();
        let (id, convite) = pedir_e_esperar(
            &cliente,
            com_credencial,
            &no_portao("Clube do Vale"),
            Duration::from_millis(10),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(id, "srv-1");
        assert!(convite.starts_with("seele://"));
        let pedidos = frota.pedidos();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(pedidos[0].metodo, "POST");
        assert_eq!(
            pedidos[0].autorizacao.as_deref(),
            Some("SEELE-Premium AAAA.BBBB")
        );
        let corpo: serde_json::Value = serde_json::from_str(&pedidos[0].corpo).unwrap();
        assert_eq!(
            corpo,
            serde_json::json!({ "nome": "Clube do Vale", "porta": { "modo": "portao" } })
        );
        // O convite não vai a registro: o `Debug` só diz o id.
        let visto = format!(
            "{:?}",
            ServidorDaFrota::NoAr {
                id: id.clone(),
                convite_de_dono: convite
            }
        );
        assert!(!visto.contains("DONO"), "{visto}");
    }

    #[tokio::test]
    async fn a_senha_vai_so_como_hash_com_a_linha() {
        let frota = ServidorFalso::subir().await;
        frota.responder(
            "/v1/servidores",
            201,
            r#"{"id":"srv-9","estado":"no_ar","convite_de_dono":"seele://h:1?convite=D"}"#,
        );
        let cliente = ClienteDaFrota::novo(&frota.url).unwrap();
        let pedido = PedidoDeServidor {
            nome: "  Casa  ".into(),
            linha: Some("2".into()),
            porta: PortaDoPedido::Senha {
                senha_phc: "$argon2id$v=19$m=19456,t=2,p=1$c2Fs$aGFzaA".into(),
            },
        };
        // O `Debug` do pedido não leva o hash.
        assert!(!format!("{pedido:?}").contains("argon2"), "{pedido:?}");
        cliente.pedir(CREDENCIAL, &pedido).await.unwrap();
        let corpo: serde_json::Value = serde_json::from_str(&frota.pedidos()[0].corpo).unwrap();
        assert_eq!(
            corpo,
            serde_json::json!({
                "nome": "Casa",
                "linha": "2",
                "porta": { "modo": "senha", "senha_phc": "$argon2id$v=19$m=19456,t=2,p=1$c2Fs$aGFzaA" },
            })
        );
    }

    #[tokio::test]
    async fn as_linhas_da_frota_sem_credencial() {
        let frota = ServidorFalso::subir().await;
        frota.responder("/v1/linhas", 200, r#"{"linhas":["2","0.15","../x",""]}"#);
        let cliente = ClienteDaFrota::novo(&frota.url).unwrap();
        assert_eq!(
            cliente.linhas().await,
            Ok(vec!["2".to_owned(), "0.15".to_owned()])
        );
        let pedido = &frota.pedidos()[0];
        assert_eq!(
            (pedido.metodo.as_str(), pedido.caminho.as_str()),
            ("GET", "/v1/linhas")
        );
        assert_eq!(pedido.autorizacao, None, "as linhas não pedem credencial");
        frota.responder("/v1/linhas", 404, r#"{"erro":"rota_desconhecida"}"#);
        assert_eq!(cliente.linhas().await, Err(ErroDaFrota::Resposta));
        frota.responder("/v1/linhas", 200, r#"{"outra":1}"#);
        assert_eq!(cliente.linhas().await, Err(ErroDaFrota::Resposta));
    }

    #[tokio::test]
    async fn criando_pergunta_ate_ficar_no_ar() {
        let frota = ServidorFalso::subir().await;
        frota.responder(
            "/v1/servidores",
            202,
            r#"{"id":"srv-2","convite_de_dono":null,"estado":"criando"}"#,
        );
        frota.responder(
            "/v1/servidores/srv-2",
            200,
            r#"{"id":"srv-2","estado":"criando","convite_de_dono":null}"#,
        );
        let cliente = ClienteDaFrota::novo(&frota.url).unwrap();
        let espera = tokio::spawn({
            let cliente = cliente.clone();
            async move {
                pedir_e_esperar(
                    &cliente,
                    com_credencial,
                    &no_portao("x"),
                    Duration::from_millis(20),
                    Duration::from_secs(10),
                )
                .await
            }
        });
        tokio::time::sleep(Duration::from_millis(120)).await;
        frota.responder(
            "/v1/servidores/srv-2",
            200,
            r#"{"id":"srv-2","estado":"no_ar","convite_de_dono":"seele://h:1?convite=D"}"#,
        );
        let (id, convite) = espera.await.unwrap().unwrap();
        assert_eq!(
            (id.as_str(), convite.as_str()),
            ("srv-2", "seele://h:1?convite=D")
        );
        let perguntas = frota
            .pedidos()
            .iter()
            .filter(|p| p.metodo == "GET" && p.caminho == "/v1/servidores/srv-2")
            .count();
        assert!(perguntas >= 2, "perguntou {perguntas} vezes");
    }

    #[tokio::test]
    async fn cada_recusa_diz_qual_e_o_prazo_acaba() {
        let frota = ServidorFalso::subir().await;
        let cliente = ClienteDaFrota::novo(&frota.url).unwrap();
        for (status, corpo, esperado) in [
            (
                403,
                r#"{"erro":"frota_desligada"}"#,
                ErroDaFrota::FrotaDesligada,
            ),
            (403, r#"{"erro":"sem_cota"}"#, ErroDaFrota::SemCota),
            (403, r#"{"erro":"sem_direito"}"#, ErroDaFrota::SemDireito),
            (
                401,
                r#"{"erro":"credencial_invalida"}"#,
                ErroDaFrota::CredencialInvalida,
            ),
            (429, r#"{"erro":"devagar"}"#, ErroDaFrota::Devagar),
            (
                422,
                r#"{"erro":"linha_indisponivel"}"#,
                ErroDaFrota::LinhaIndisponivel,
            ),
            (
                422,
                r#"{"erro":"porta_invalida"}"#,
                ErroDaFrota::PortaInvalida,
            ),
            (500, "oops", ErroDaFrota::Resposta),
            (
                201,
                r#"{"id":"../../x","convite_de_dono":"seele://h"}"#,
                ErroDaFrota::Resposta,
            ),
        ] {
            frota.responder("/v1/servidores", status, corpo);
            assert_eq!(
                cliente.pedir(CREDENCIAL, &no_portao("x")).await,
                Err(esperado),
                "{corpo}"
            );
        }
        frota.responder(
            "/v1/servidores",
            202,
            r#"{"id":"srv-3","estado":"criando"}"#,
        );
        frota.responder(
            "/v1/servidores/srv-3",
            200,
            r#"{"id":"srv-3","estado":"criando"}"#,
        );
        assert_eq!(
            pedir_e_esperar(
                &cliente,
                com_credencial,
                &no_portao("x"),
                Duration::from_millis(10),
                Duration::from_millis(60),
            )
            .await,
            Err(ErroDaFrota::Demorou)
        );
        assert_eq!(
            pedir_e_esperar(
                &cliente,
                || async { None },
                &no_portao("x"),
                Duration::from_millis(10),
                Duration::from_secs(1),
            )
            .await,
            Err(ErroDaFrota::SemDireito)
        );
        assert_eq!(
            ClienteDaFrota::novo("http://frota.exemplo").map(|_| ()),
            Err(ErroDaFrota::SemFrota),
            "sem TLS fora deste aparelho"
        );
    }
}
