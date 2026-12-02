//! **A API HTTPS do Cloudflare Realtime SFU**, falada por quem hospeda em nome
//! de cada membro (desenho «a voz e a tela pela nuvem», «Quem fala com quem»).
//!
//! Só o subconjunto que o produto usa: abrir a sessão de um membro com a oferta
//! dele, publicar as faixas locais, assinar as faixas de outras sessões, levar
//! a resposta de uma renegociação e fechar faixas (a moderação). O fio 15 leva
//! as descrições de sessão entre o membro e quem hospeda; daqui elas vão à
//! Cloudflare e voltam.
//!
//! Os caminhos e os corpos são os da documentação, **conferida em 02/12/2026**
//! em <https://developers.cloudflare.com/realtime/sfu/https-api/> e no esquema
//! `realtime-api-2024-05-21.yaml` que ela liga:
//!
//! A base é a raiz **com o `/v1`** ([`API_DO_SFU`]; o `SfuDeTeste` do
//! `seele-enlace` dá a dele igual), e os caminhos vêm depois dela:
//!
//! - `POST {base}/apps/{app}/sessions/new` — `{"sessionDescription": {"type":
//!   "offer", "sdp"}}` → 201 `{"sessionId", "sessionDescription"}`; sem corpo,
//!   só o `sessionId` (a sessão de quem ainda não tem o que oferecer, e o
//!   [`ClienteDoSfu::testar`]);
//! - `POST {base}/apps/{app}/sessions/{s}/tracks/new` — `tracks[]` todas
//!   `local` (`mid`, `trackName`; com a oferta quando há mídia nova, sem ela
//!   quando as faixas já foram negociadas na abertura) ou todas `remote`
//!   (`sessionId`, `trackName`) → `requiresImmediateRenegotiation`, `tracks[]`
//!   (com `mid`) e a descrição (a resposta, ao publicar com oferta; uma oferta,
//!   ao assinar);
//! - `PUT {base}/apps/{app}/sessions/{s}/renegotiate` — a resposta do membro;
//! - `PUT {base}/apps/{app}/sessions/{s}/tracks/close` — `{"tracks": [{"mid"}],
//!   "force": true}` (sem troca de SDP).
//!
//! # A descrição vazia
//!
//! O fio 15 leva as descrições como texto, e o `str0m` não faz uma oferta sem
//! mudança. Por isso, em [`ClienteDoSfu::abrir_sessao`] e
//! [`ClienteDoSfu::publicar`], **uma oferta vazia é «sem oferta»** (o pedido
//! vai sem `sessionDescription`), e a resposta volta vazia quando a Cloudflare
//! não mandou nenhuma.
//!
//! Um HTTP 200 pode trazer erro: `errorCode` no topo ou em cada faixa. Os dois
//! viram um [`ErroDoSfu`]: os que a prova viu têm nome próprio, o resto é
//! [`ErroDoSfu::Recusado`].
//!
//! # A Cloudflare como ela é (achados da prova, 02/12/2026; N8)
//!
//! A prova contra a Cloudflare real (`docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`,
//! «Achados da Cloudflare») mostrou o que a documentação não diz, e o cliente
//! trata cada um:
//!
//! - **Só se assina uma faixa que já manda.** Com quem publica ainda ligando,
//!   a faixa volta com `not_found_track_error` ([`ErroDoSfu::FaixaAindaNaoExiste`]);
//!   ligado e sem pacotes, `empty_track_error` ([`ErroDoSfu::FaixaSemPacotes`]),
//!   os dois com HTTP 200.
//! - **A sessão de uma assinatura recusada fica presa** (406
//!   `invalid_session_description`, [`ErroDoSfu::SessaoPresa`]): tentar de
//!   novo pede sessão nova. [`ClienteDoSfu::assinar_quando_houver`] faz isso.
//! - **A assinatura pode passar de 5 s**: [`ClienteDoSfu::assinar`] espera
//!   [`PRAZO_DA_ASSINATURA`] (15 s), e não o [`PRAZO_DA_CHAMADA`].
//! - **`tracks/close` responde 425** antes de a conexão da sessão ligar
//!   ([`ErroDoSfu::SessaoNaoLigada`]): [`ClienteDoSfu::fechar`] repete até o
//!   prazo de uma chamada.
//!
//! # O segredo
//!
//! Vai só no cabeçalho `Authorization` e só por HTTPS (HTTP só para a própria
//! máquina, que é o SFU de teste). O `Debug` do cliente não o mostra, nem o App
//! ID; os erros não levam a URL (que leva o App ID).
//!
//! # Os nomes
//!
//! A Cloudflare não sabe quem é quem: os nomes das faixas são aleatórios
//! ([`nome_de_faixa`], 16 bytes em hex) e um nome que não tem essa cara é
//! recusado antes de sair daqui, para o nome de ninguém escapar por descuido.

use std::time::Duration;

pub use reqwest::Url;
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde_json::json;

/// Onde a API do SFU atende, no produto, com o `/v1`. Nos testes, a
/// `SfuDeTeste::url()` do `seele-enlace`, que termina igual.
pub const API_DO_SFU: &str = "https://rtc.live.cloudflare.com/v1";

/// O prazo de cada chamada, da conexão ao último byte da resposta.
///
/// Quem espera é um membro entrando na voz ou começando a assistir; passado
/// isso, a sala segue pelo caminho de hoje.
pub const PRAZO_DA_CHAMADA: Duration = Duration::from_secs(5);

/// O prazo de uma assinatura (`tracks/new` de faixas `remote`): na Cloudflare
/// ela passou de 5 s com quem publica ainda ligando (achado 5 da prova).
pub const PRAZO_DA_ASSINATURA: Duration = Duration::from_secs(15);

/// Um prazo total razoável para [`ClienteDoSfu::assinar_quando_houver`]: o
/// tempo de quem publica ligar e mandar, com folga (a prova esperou 20 s).
pub const PRAZO_PARA_A_FAIXA_HAVER: Duration = Duration::from_secs(20);

/// A espera entre duas tentativas: de assinar uma faixa que ainda não manda,
/// e de fechar numa sessão que ainda não ligou.
const ESPERA_ENTRE_TENTATIVAS: Duration = Duration::from_millis(200);

/// O maior corpo de resposta que se lê. Uma descrição de sessão com 32 faixas
/// fica bem abaixo disto.
const TETO_DA_RESPOSTA: usize = 256 * 1024;

/// O maior `mid` aceito (o mesmo teto do fio 15).
const TETO_DO_MID: usize = 16;

/// O maior número de faixas por chamada (o mesmo teto do fio 15).
const TETO_DE_FAIXAS: usize = 32;

/// O maior ID (de sessão ou de app) aceito no caminho da URL. Os da Cloudflare
/// têm 32 caracteres.
const TETO_DO_ID: usize = 128;

/// O identificador de uma sessão no SFU: uma conexão WebRTC de um membro.
///
/// Só letras, algarismos, `-` e `_`: vai no caminho da URL sem escapar nada.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdDeSessao(String);

impl IdDeSessao {
    /// Confere e embrulha. `None` para vazio, longo demais ou com outro
    /// caractere.
    #[must_use]
    pub fn novo(texto: impl Into<String>) -> Option<Self> {
        let texto = texto.into();
        cabe_no_caminho(&texto).then_some(Self(texto))
    }

    /// O identificador como a Cloudflare o deu.
    #[must_use]
    pub fn como_texto(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for IdDeSessao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// O que volta de [`ClienteDoSfu::assinar`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assinatura {
    /// A oferta que o membro precisa responder (`requiresImmediateRenegotiation`),
    /// ou `None` quando a Cloudflare não pediu renegociação.
    pub oferta: Option<String>,
    /// Os `mid` das faixas assinadas, na ordem pedida.
    pub mids: Vec<String>,
}

/// Por que uma chamada ao SFU não deu certo. Nunca leva o segredo nem a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoSfu {
    /// A Cloudflare recusou o segredo (401 ou 403): apagado, trocado ou de
    /// outro app.
    SegredoRecusado,
    /// A Cloudflare respondeu 5xx (o status vai junto).
    ForaDoAr(u16),
    /// O prazo da chamada ([`PRAZO_DA_CHAMADA`]) estourou.
    Prazo,
    /// A conexão não abriu ou caiu. O texto é para o registro, sem URL.
    SemConexao(String),
    /// A Cloudflare respondeu com um `errorCode` (no topo, numa faixa, ou num
    /// 4xx que não é de segredo: então `http_<status>`).
    Recusado {
        /// O `errorCode` da Cloudflare.
        codigo: String,
    },
    /// A resposta não tem o que a documentação diz que tem.
    RespostaEstranha,
    /// O pedido não sai daqui: um nome de faixa que não é aleatório, um `mid`
    /// vazio ou longo, faixas de menos ou de mais, um App ID que não cabe na
    /// URL.
    PedidoInvalido,
    /// A base é HTTP e não é esta máquina: o segredo não sai em claro.
    EnderecoInseguro,
    /// A faixa a assinar ainda não existe para a Cloudflare: quem publica não
    /// ligou (`not_found_track_error`, com HTTP 200). A sessão que tentou
    /// ficou presa; tente de novo em outra.
    FaixaAindaNaoExiste,
    /// A faixa a assinar existe, mas ainda não mandou pacotes
    /// (`empty_track_error`, com HTTP 200). A sessão que tentou ficou presa.
    FaixaSemPacotes,
    /// A sessão não aceita mais nada (406 `invalid_session_description`):
    /// uma assinatura recusada a deixou esperando uma resposta que não vem.
    SessaoPresa,
    /// A conexão da sessão ainda não ligou (425).
    SessaoNaoLigada,
}

impl ErroDoSfu {
    /// O nome estável do erro, para o registro e para a tela escolher a frase.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::SegredoRecusado => "segredo_recusado",
            Self::ForaDoAr(_) => "fora_do_ar",
            Self::Prazo => "prazo",
            Self::SemConexao(_) => "sem_conexao",
            Self::Recusado { .. } => "recusado",
            Self::RespostaEstranha => "resposta_estranha",
            Self::PedidoInvalido => "pedido_invalido",
            Self::EnderecoInseguro => "endereco_inseguro",
            Self::FaixaAindaNaoExiste => "faixa_ainda_nao_existe",
            Self::FaixaSemPacotes => "faixa_sem_pacotes",
            Self::SessaoPresa => "sessao_presa",
            Self::SessaoNaoLigada => "sessao_nao_ligada",
        }
    }

    /// Se é a recusa de «a faixa ainda não manda», que passa esperando.
    fn e_de_esperar(&self) -> bool {
        matches!(self, Self::FaixaAindaNaoExiste | Self::FaixaSemPacotes)
    }

    /// O erro de um `errorCode` da Cloudflare.
    fn do_codigo(codigo: String) -> Self {
        match codigo.as_str() {
            "not_found_track_error" => Self::FaixaAindaNaoExiste,
            "empty_track_error" => Self::FaixaSemPacotes,
            _ => Self::Recusado { codigo },
        }
    }
}

/// Um nome de faixa novo: 16 bytes aleatórios em hex minúsculo. Nunca o nome
/// de ninguém: a Cloudflare vê os nomes das faixas.
#[must_use]
pub fn nome_de_faixa() -> String {
    use std::fmt::Write as _;
    rand::random::<[u8; 16]>()
        .iter()
        .fold(String::with_capacity(32), |mut texto, byte| {
            let _ = write!(texto, "{byte:02x}");
            texto
        })
}

/// Se o nome tem a cara de [`nome_de_faixa`].
fn e_nome_de_faixa(nome: &str) -> bool {
    nome.len() == 32
        && nome
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn cabe_no_caminho(texto: &str) -> bool {
    !texto.is_empty()
        && texto.len() <= TETO_DO_ID
        && texto
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn mid_valido(mid: &str) -> bool {
    !mid.is_empty() && mid.len() <= TETO_DO_MID
}

/// O cliente do SFU de um app da Cloudflare: a base, o App ID e o segredo.
///
/// Barato de clonar (o `reqwest::Client` é um `Arc` por dentro).
#[derive(Clone)]
pub struct ClienteDoSfu {
    /// A base (com o `/v1`), sem `/` no fim.
    base: String,
    app_id: String,
    segredo: String,
    prazo: Duration,
    prazo_da_assinatura: Duration,
    /// `false` quando a base é HTTP fora desta máquina.
    seguro: bool,
    /// `None` se o cliente HTTP não se construiu (o TLS não subiu): toda
    /// chamada vira [`ErroDoSfu::SemConexao`].
    http: Option<reqwest::Client>,
}

impl std::fmt::Debug for ClienteDoSfu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClienteDoSfu")
            .field("base", &self.base)
            .field("app_id", &"(oculto)")
            .field("segredo", &"(oculto)")
            .finish_non_exhaustive()
    }
}

impl ClienteDoSfu {
    /// O cliente de um app do SFU. `base` é a raiz da API **com o `/v1`**
    /// ([`API_DO_SFU`] no produto; a `SfuDeTeste::url()` nos testes).
    #[must_use]
    pub fn novo(base: Url, app_id: String, segredo: String) -> Self {
        let seguro = base.scheme() == "https"
            || (base.scheme() == "http"
                && base.host_str().is_some_and(|host| {
                    host.eq_ignore_ascii_case("localhost")
                        || host
                            .trim_start_matches('[')
                            .trim_end_matches(']')
                            .parse::<std::net::IpAddr>()
                            .is_ok_and(|ip| ip.is_loopback())
                }));
        let base = base.as_str().trim_end_matches('/').to_owned();
        Self {
            base,
            app_id,
            segredo,
            prazo: PRAZO_DA_CHAMADA,
            prazo_da_assinatura: PRAZO_DA_ASSINATURA,
            seguro,
            http: None,
        }
        .com_prazo(PRAZO_DA_CHAMADA)
    }

    /// O mesmo cliente com outro prazo para a assinatura (os testes do prazo).
    #[must_use]
    pub fn com_prazo_da_assinatura(mut self, prazo: Duration) -> Self {
        self.prazo_da_assinatura = prazo;
        self
    }

    /// O mesmo cliente com outro prazo por chamada (os testes do prazo). Não
    /// muda o da assinatura ([`Self::com_prazo_da_assinatura`]).
    #[must_use]
    pub fn com_prazo(mut self, prazo: Duration) -> Self {
        // O provedor de criptografia, pelo idioma do workspace (ver
        // `relay_cloudflare`): idempotente, e sem ele o `rustls-no-provider`
        // entra em pânico ao construir o cliente.
        let _ = rustls::crypto::ring::default_provider().install_default();
        self.prazo = prazo;
        self.http = reqwest::Client::builder()
            .https_only(false)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(prazo)
            .build()
            .ok();
        self
    }

    /// Abre a sessão de um membro com a oferta dele, e devolve o ID da sessão e
    /// a resposta da Cloudflare. Com a oferta vazia, abre a sessão sem conexão
    /// (quem só vai assinar) e a resposta volta vazia.
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado.
    pub async fn abrir_sessao(&self, oferta: &str) -> Result<(IdDeSessao, String), ErroDoSfu> {
        let corpo = (!oferta.is_empty())
            .then(|| json!({ "sessionDescription": descricao("offer", oferta) }));
        let com_oferta = corpo.is_some();
        let resposta = self.chamar(Method::POST, "sessions/new", corpo).await?;
        let id = resposta
            .session_id
            .and_then(IdDeSessao::novo)
            .ok_or(ErroDoSfu::RespostaEstranha)?;
        if !com_oferta {
            return Ok((id, String::new()));
        }
        let sdp = resposta
            .session_description
            .filter(|d| d.tipo == "answer")
            .ok_or(ErroDoSfu::RespostaEstranha)?;
        Ok((id, sdp.sdp))
    }

    /// Abre uma sessão vazia, sem conexão: prova que o App ID e o segredo valem
    /// sem gastar nada (uma sessão nunca conectada expira sozinha).
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado.
    pub async fn testar(&self) -> Result<(), ErroDoSfu> {
        self.abrir_sessao("").await.map(|_| ())
    }

    /// Publica as faixas locais de uma sessão: `faixas` são `(mid, nome)`, com
    /// o nome de [`nome_de_faixa`]. Devolve a resposta à oferta; com a oferta
    /// vazia (as faixas já negociadas na abertura), só dá nome a elas e a
    /// resposta volta vazia.
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado; [`ErroDoSfu::PedidoInvalido`] sem ir à rede.
    pub async fn publicar(
        &self,
        sessao: &IdDeSessao,
        oferta: &str,
        faixas: &[(String, String)],
    ) -> Result<String, ErroDoSfu> {
        if faixas.is_empty()
            || faixas.len() > TETO_DE_FAIXAS
            || !faixas
                .iter()
                .all(|(mid, nome)| mid_valido(mid) && e_nome_de_faixa(nome))
        {
            return Err(ErroDoSfu::PedidoInvalido);
        }
        let tracks: Vec<_> = faixas
            .iter()
            .map(|(mid, nome)| json!({ "location": "local", "mid": mid, "trackName": nome }))
            .collect();
        let corpo = if oferta.is_empty() {
            json!({ "tracks": tracks })
        } else {
            json!({
                "sessionDescription": descricao("offer", oferta),
                "tracks": tracks,
            })
        };
        let resposta = self
            .chamar(
                Method::POST,
                &format!("sessions/{sessao}/tracks/new"),
                Some(corpo),
            )
            .await?;
        if oferta.is_empty() {
            return Ok(String::new());
        }
        resposta
            .session_description
            .filter(|d| d.tipo == "answer")
            .map(|d| d.sdp)
            .ok_or(ErroDoSfu::RespostaEstranha)
    }

    /// Assina, na sessão de um membro, as faixas de outras sessões: `de` são
    /// `(sessão de quem publicou, nome da faixa)`.
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado; [`ErroDoSfu::PedidoInvalido`] sem ir à rede.
    ///
    /// A Cloudflare só deixa assinar uma faixa que já manda pacotes: antes,
    /// volta [`ErroDoSfu::FaixaAindaNaoExiste`] ou [`ErroDoSfu::FaixaSemPacotes`]
    /// e a sessão fica presa. Para esperar, [`Self::assinar_quando_houver`].
    /// O prazo é o [`PRAZO_DA_ASSINATURA`].
    pub async fn assinar(
        &self,
        sessao: &IdDeSessao,
        de: &[(IdDeSessao, String)],
    ) -> Result<Assinatura, ErroDoSfu> {
        conferir_assinatura(de)?;
        self.assinar_em(sessao, de, self.prazo_da_assinatura).await
    }

    /// Assina as faixas `de` assim que elas mandarem: abre uma sessão vazia e
    /// assina nela; recusada porque a faixa ainda não manda, espera um pouco e
    /// tenta de novo **numa sessão nova** (a recusada fica presa, e expira
    /// sozinha por nunca ter ligado), até `prazo` no total. Devolve a sessão
    /// que assinou e a assinatura.
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado: no fim do prazo, a última recusa
    /// ([`ErroDoSfu::FaixaAindaNaoExiste`] ou [`ErroDoSfu::FaixaSemPacotes`]);
    /// qualquer outro erro, na hora. [`ErroDoSfu::PedidoInvalido`] sem ir à
    /// rede.
    pub async fn assinar_quando_houver(
        &self,
        de: &[(IdDeSessao, String)],
        prazo: Duration,
    ) -> Result<(IdDeSessao, Assinatura), ErroDoSfu> {
        conferir_assinatura(de)?;
        let fim = tokio::time::Instant::now() + prazo;
        loop {
            let (sessao, _) = self.abrir_sessao("").await?;
            let resta = fim.saturating_duration_since(tokio::time::Instant::now());
            let erro = match self
                .assinar_em(&sessao, de, resta.min(self.prazo_da_assinatura))
                .await
            {
                Ok(assinatura) => return Ok((sessao, assinatura)),
                Err(erro) if erro.e_de_esperar() => erro,
                Err(erro) => return Err(erro),
            };
            if tokio::time::Instant::now() + ESPERA_ENTRE_TENTATIVAS >= fim {
                return Err(erro);
            }
            tokio::time::sleep(ESPERA_ENTRE_TENTATIVAS).await;
        }
    }

    /// Uma assinatura já conferida, com o prazo dado.
    async fn assinar_em(
        &self,
        sessao: &IdDeSessao,
        de: &[(IdDeSessao, String)],
        prazo: Duration,
    ) -> Result<Assinatura, ErroDoSfu> {
        let tracks: Vec<_> = de
            .iter()
            .map(|(origem, nome)| {
                json!({ "location": "remote", "sessionId": origem.como_texto(), "trackName": nome })
            })
            .collect();
        let resposta = self
            .chamar_com_prazo(
                Method::POST,
                &format!("sessions/{sessao}/tracks/new"),
                Some(json!({ "tracks": tracks })),
                prazo,
            )
            .await?;
        let mids: Vec<String> = resposta
            .tracks
            .into_iter()
            .map(|faixa| faixa.mid.filter(|m| mid_valido(m)))
            .collect::<Option<_>>()
            .ok_or(ErroDoSfu::RespostaEstranha)?;
        if mids.len() != de.len() {
            return Err(ErroDoSfu::RespostaEstranha);
        }
        let oferta = if resposta.requires_immediate_renegotiation {
            let oferta = resposta
                .session_description
                .filter(|d| d.tipo == "offer")
                .ok_or(ErroDoSfu::RespostaEstranha)?;
            Some(oferta.sdp)
        } else {
            None
        };
        Ok(Assinatura { oferta, mids })
    }

    /// Leva à Cloudflare a resposta do membro a uma oferta dela (de
    /// [`Self::assinar`]).
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado.
    pub async fn renegociar(&self, sessao: &IdDeSessao, resposta: &str) -> Result<(), ErroDoSfu> {
        let corpo = json!({ "sessionDescription": descricao("answer", resposta) });
        self.chamar(
            Method::PUT,
            &format!("sessions/{sessao}/renegotiate"),
            Some(corpo),
        )
        .await
        .map(|_| ())
    }

    /// Fecha faixas de uma sessão, à força (sem troca de SDP): a moderação, ou
    /// quem parou de transmitir. Sem `mids`, não faz nada.
    ///
    /// Antes de a conexão da sessão ligar, a Cloudflare responde 425: o
    /// pedido se repete até o prazo de uma chamada ([`PRAZO_DA_CHAMADA`]), e
    /// então volta [`ErroDoSfu::SessaoNaoLigada`]. (Uma sessão que nunca liga
    /// não manda nada a ninguém, e expira sozinha.)
    ///
    /// # Errors
    ///
    /// O [`ErroDoSfu`] nomeado; [`ErroDoSfu::PedidoInvalido`] sem ir à rede.
    pub async fn fechar(&self, sessao: &IdDeSessao, mids: &[String]) -> Result<(), ErroDoSfu> {
        if mids.is_empty() {
            return Ok(());
        }
        if mids.len() > TETO_DE_FAIXAS || !mids.iter().all(|m| mid_valido(m)) {
            return Err(ErroDoSfu::PedidoInvalido);
        }
        let tracks: Vec<_> = mids.iter().map(|mid| json!({ "mid": mid })).collect();
        let corpo = json!({ "tracks": tracks, "force": true });
        let fim = tokio::time::Instant::now() + self.prazo;
        loop {
            match self
                .chamar(
                    Method::PUT,
                    &format!("sessions/{sessao}/tracks/close"),
                    Some(corpo.clone()),
                )
                .await
            {
                Err(ErroDoSfu::SessaoNaoLigada)
                    if tokio::time::Instant::now() + ESPERA_ENTRE_TENTATIVAS < fim =>
                {
                    tokio::time::sleep(ESPERA_ENTRE_TENTATIVAS).await;
                }
                resultado => return resultado.map(|_| ()),
            }
        }
    }

    /// Uma chamada: o caminho depois de `{base}/apps/{app}/`, o corpo JSON,
    /// com o [`PRAZO_DA_CHAMADA`].
    async fn chamar(
        &self,
        metodo: Method,
        caminho: &str,
        corpo: Option<serde_json::Value>,
    ) -> Result<RespostaDoSfu, ErroDoSfu> {
        self.chamar_com_prazo(metodo, caminho, corpo, self.prazo)
            .await
    }

    /// Uma chamada com o prazo dado, da conexão ao último byte.
    async fn chamar_com_prazo(
        &self,
        metodo: Method,
        caminho: &str,
        corpo: Option<serde_json::Value>,
        prazo: Duration,
    ) -> Result<RespostaDoSfu, ErroDoSfu> {
        if !self.seguro {
            return Err(ErroDoSfu::EnderecoInseguro);
        }
        if !cabe_no_caminho(&self.app_id) {
            return Err(ErroDoSfu::PedidoInvalido);
        }
        let http = self
            .http
            .as_ref()
            .ok_or_else(|| ErroDoSfu::SemConexao("o cliente HTTP não se construiu".to_owned()))?;
        let url = format!("{}/apps/{}/{caminho}", self.base, self.app_id);
        let mut pedido = http.request(metodo, url).timeout(prazo).header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", self.segredo),
        );
        if let Some(corpo) = corpo {
            pedido = pedido
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(corpo.to_string());
        }
        let ler = async {
            let mut resposta = pedido.send().await.map_err(erro_de_rede)?;
            let status = resposta.status();
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(ErroDoSfu::SegredoRecusado);
            }
            if status.is_server_error() {
                return Err(ErroDoSfu::ForaDoAr(status.as_u16()));
            }
            if status == StatusCode::NOT_ACCEPTABLE {
                return Err(ErroDoSfu::SessaoPresa);
            }
            if status.as_u16() == 425 {
                return Err(ErroDoSfu::SessaoNaoLigada);
            }
            let mut lido = Vec::new();
            while let Some(pedaco) = resposta.chunk().await.map_err(erro_de_rede)? {
                if lido.len().saturating_add(pedaco.len()) > TETO_DA_RESPOSTA {
                    return Err(ErroDoSfu::RespostaEstranha);
                }
                lido.extend_from_slice(&pedaco);
            }
            Ok((status, lido))
        };
        let (status, lido) = tokio::time::timeout(prazo, ler)
            .await
            .map_err(|_| ErroDoSfu::Prazo)??;
        let resposta: Option<RespostaDoSfu> = if lido.iter().all(u8::is_ascii_whitespace) {
            Some(RespostaDoSfu::default())
        } else {
            serde_json::from_slice(&lido).ok()
        };
        if let Some(codigo) = resposta.as_ref().and_then(RespostaDoSfu::primeiro_erro) {
            return Err(ErroDoSfu::do_codigo(codigo));
        }
        if !status.is_success() {
            return Err(ErroDoSfu::Recusado {
                codigo: format!("http_{}", status.as_u16()),
            });
        }
        resposta.ok_or(ErroDoSfu::RespostaEstranha)
    }
}

/// O que se confere numa assinatura antes de ir à rede.
fn conferir_assinatura(de: &[(IdDeSessao, String)]) -> Result<(), ErroDoSfu> {
    if de.is_empty()
        || de.len() > TETO_DE_FAIXAS
        || !de.iter().all(|(_, nome)| e_nome_de_faixa(nome))
    {
        return Err(ErroDoSfu::PedidoInvalido);
    }
    Ok(())
}

fn descricao(tipo: &str, sdp: &str) -> serde_json::Value {
    json!({ "type": tipo, "sdp": sdp })
}

/// O erro do `reqwest` sem a URL (que leva o App ID), com as causas.
fn erro_de_rede(erro: reqwest::Error) -> ErroDoSfu {
    if erro.is_timeout() {
        return ErroDoSfu::Prazo;
    }
    let erro = erro.without_url();
    let mut texto = erro.to_string();
    let mut causa = std::error::Error::source(&erro);
    while let Some(c) = causa {
        texto.push_str(": ");
        texto.push_str(&c.to_string());
        causa = c.source();
    }
    ErroDoSfu::SemConexao(texto)
}

/// Uma descrição de sessão como a API a escreve.
#[derive(Deserialize)]
struct Descricao {
    #[serde(rename = "type")]
    tipo: String,
    sdp: String,
}

/// O que as respostas do SFU podem trazer (cada uma traz uma parte).
#[derive(Deserialize, Default)]
#[serde(default)]
struct RespostaDoSfu {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(rename = "sessionDescription")]
    session_description: Option<Descricao>,
    #[serde(rename = "requiresImmediateRenegotiation")]
    requires_immediate_renegotiation: bool,
    tracks: Vec<FaixaDaResposta>,
    #[serde(rename = "errorCode")]
    error_code: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FaixaDaResposta {
    mid: Option<String>,
    #[serde(rename = "errorCode")]
    error_code: Option<String>,
}

impl RespostaDoSfu {
    /// O `errorCode` do topo, ou o da primeira faixa que trouxe um.
    fn primeiro_erro(&self) -> Option<String> {
        self.error_code
            .clone()
            .or_else(|| self.tracks.iter().find_map(|f| f.error_code.clone()))
            .filter(|c| !c.is_empty())
    }
}

#[cfg(test)]
mod testes {
    use std::time::Duration;

    use super::*;
    use crate::teste::ApiDeMentira;

    const APP: &str = "2a95132c15732412d22c1476fa83f27a";
    const SEGREDO: &str = "66bcf64aa8907b9f9d90ac17746a77ce394c393b92b3916633dc02846e608ad4";
    const SESSAO: &str = "e017a2629c754fedc1f7d8587e06d126";
    const OUTRA: &str = "2a45361d5fd7cc14eface0587c276c94";
    const OFERTA: &str = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\ns=-\r\n";
    const RESPOSTA: &str = "v=0\r\no=- 9 9 IN IP4 127.0.0.1\r\ns=cf\r\n";

    /// A base como a do produto e a do SFU de teste: termina em `/v1`.
    fn cliente(api: &ApiDeMentira) -> ClienteDoSfu {
        ClienteDoSfu::novo(
            Url::parse(&format!("{}/v1", api.url)).unwrap(),
            APP.to_owned(),
            SEGREDO.to_owned(),
        )
    }

    fn sessao(id: &str) -> IdDeSessao {
        IdDeSessao::novo(id).unwrap()
    }

    fn sdp(tipo: &str, sdp: &str) -> serde_json::Value {
        serde_json::json!({ "type": tipo, "sdp": sdp })
    }

    #[tokio::test]
    async fn abrir_a_sessao_leva_a_oferta_e_traz_a_resposta() {
        let corpo = serde_json::json!({
            "sessionId": SESSAO,
            "sessionDescription": sdp("answer", RESPOSTA),
        });
        let api = ApiDeMentira::sempre(201, &corpo.to_string()).await;
        let (id, resposta) = cliente(&api).abrir_sessao(OFERTA).await.unwrap();
        assert_eq!(id.como_texto(), SESSAO);
        assert_eq!(resposta, RESPOSTA);
        let pedidos = api.pedidos();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(
            pedidos[0].linha,
            format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1")
        );
        assert_eq!(
            pedidos[0].autorizacao.as_deref(),
            Some(format!("Bearer {SEGREDO}").as_str())
        );
        assert_eq!(
            pedidos[0].json(),
            serde_json::json!({ "sessionDescription": sdp("offer", OFERTA) })
        );
    }

    #[tokio::test]
    async fn publicar_manda_as_faixas_locais_pelo_mid_e_nome() {
        let nome = nome_de_faixa();
        let corpo = serde_json::json!({
            "requiresImmediateRenegotiation": false,
            "tracks": [{ "trackName": nome, "mid": "0" }],
            "sessionDescription": sdp("answer", RESPOSTA),
        });
        let api = ApiDeMentira::sempre(200, &corpo.to_string()).await;
        let resposta = cliente(&api)
            .publicar(&sessao(SESSAO), OFERTA, &[("0".to_owned(), nome.clone())])
            .await
            .unwrap();
        assert_eq!(resposta, RESPOSTA);
        let pedido = &api.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("POST /v1/apps/{APP}/sessions/{SESSAO}/tracks/new HTTP/1.1")
        );
        assert_eq!(
            pedido.json(),
            serde_json::json!({
                "sessionDescription": sdp("offer", OFERTA),
                "tracks": [{ "location": "local", "mid": "0", "trackName": nome }],
            })
        );
    }

    #[tokio::test]
    async fn assinar_pede_as_faixas_remotas_e_traz_a_oferta_da_renegociacao() {
        let nome = nome_de_faixa();
        let corpo = serde_json::json!({
            "requiresImmediateRenegotiation": true,
            "tracks": [{ "sessionId": OUTRA, "trackName": nome, "mid": "7" }],
            "sessionDescription": sdp("offer", RESPOSTA),
        });
        let api = ApiDeMentira::sempre(200, &corpo.to_string()).await;
        let assinatura = cliente(&api)
            .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome.clone())])
            .await
            .unwrap();
        assert_eq!(
            assinatura,
            Assinatura {
                oferta: Some(RESPOSTA.to_owned()),
                mids: vec!["7".to_owned()],
            }
        );
        let pedido = &api.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("POST /v1/apps/{APP}/sessions/{SESSAO}/tracks/new HTTP/1.1")
        );
        assert_eq!(
            pedido.json(),
            serde_json::json!({
                "tracks": [{ "location": "remote", "sessionId": OUTRA, "trackName": nome }],
            })
        );
    }

    #[tokio::test]
    async fn assinar_sem_renegociacao_nao_traz_oferta() {
        let nome = nome_de_faixa();
        let corpo = serde_json::json!({
            "requiresImmediateRenegotiation": false,
            "tracks": [{ "sessionId": OUTRA, "trackName": nome, "mid": "3" }],
        });
        let api = ApiDeMentira::sempre(200, &corpo.to_string()).await;
        let assinatura = cliente(&api)
            .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome)])
            .await
            .unwrap();
        assert_eq!(assinatura.oferta, None);
        assert_eq!(assinatura.mids, vec!["3".to_owned()]);
    }

    #[tokio::test]
    async fn renegociar_leva_a_resposta_do_membro() {
        let api = ApiDeMentira::sempre(200, "{}").await;
        cliente(&api)
            .renegociar(&sessao(SESSAO), RESPOSTA)
            .await
            .unwrap();
        let pedido = &api.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("PUT /v1/apps/{APP}/sessions/{SESSAO}/renegotiate HTTP/1.1")
        );
        assert_eq!(
            pedido.json(),
            serde_json::json!({ "sessionDescription": sdp("answer", RESPOSTA) })
        );
    }

    #[tokio::test]
    async fn fechar_fecha_a_forca_pelos_mids() {
        let corpo =
            r#"{"requiresImmediateRenegotiation":false,"tracks":[{"mid":"0"},{"mid":"1"}]}"#;
        let api = ApiDeMentira::sempre(200, corpo).await;
        cliente(&api)
            .fechar(&sessao(SESSAO), &["0".to_owned(), "1".to_owned()])
            .await
            .unwrap();
        let pedido = &api.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("PUT /v1/apps/{APP}/sessions/{SESSAO}/tracks/close HTTP/1.1")
        );
        assert_eq!(
            pedido.json(),
            serde_json::json!({ "tracks": [{ "mid": "0" }, { "mid": "1" }], "force": true })
        );
    }

    #[tokio::test]
    async fn fechar_nada_nao_vai_a_rede() {
        let api = ApiDeMentira::sempre(200, "{}").await;
        cliente(&api).fechar(&sessao(SESSAO), &[]).await.unwrap();
        assert!(api.pedidos().is_empty());
    }

    #[tokio::test]
    async fn testar_abre_uma_sessao_vazia() {
        let corpo = serde_json::json!({ "sessionId": SESSAO });
        let api = ApiDeMentira::sempre(201, &corpo.to_string()).await;
        cliente(&api).testar().await.unwrap();
        let pedido = &api.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1")
        );
        assert!(pedido.corpo.is_empty(), "{}", pedido.corpo);
    }

    #[tokio::test]
    async fn segredo_recusado_e_nomeado() {
        for status in [401, 403] {
            let api = ApiDeMentira::sempre(status, r#"{"errorCode":"unauthorized"}"#).await;
            assert_eq!(
                cliente(&api).abrir_sessao(OFERTA).await,
                Err(ErroDoSfu::SegredoRecusado),
                "{status}"
            );
        }
    }

    #[tokio::test]
    async fn fora_do_ar_e_nomeado() {
        let api = ApiDeMentira::sempre(503, "").await;
        assert_eq!(
            cliente(&api).abrir_sessao(OFERTA).await,
            Err(ErroDoSfu::ForaDoAr(503))
        );
    }

    #[tokio::test]
    async fn o_prazo_estourado_e_nomeado() {
        let api = ApiDeMentira::muda().await;
        let cliente = cliente(&api).com_prazo(std::time::Duration::from_millis(200));
        let comeco = std::time::Instant::now();
        assert_eq!(cliente.abrir_sessao(OFERTA).await, Err(ErroDoSfu::Prazo));
        assert!(comeco.elapsed() < std::time::Duration::from_secs(3));
    }

    #[test]
    fn o_prazo_de_cada_chamada_e_de_cinco_segundos() {
        assert_eq!(PRAZO_DA_CHAMADA, std::time::Duration::from_secs(5));
    }

    #[tokio::test]
    async fn o_erro_que_a_cloudflare_poe_no_corpo_e_dito() {
        let api = ApiDeMentira::sempre(
            200,
            r#"{"errorCode":"internal_error","errorDescription":"algo"}"#,
        )
        .await;
        assert_eq!(
            cliente(&api).renegociar(&sessao(SESSAO), RESPOSTA).await,
            Err(ErroDoSfu::Recusado {
                codigo: "internal_error".to_owned()
            })
        );
    }

    #[tokio::test]
    async fn o_erro_de_uma_faixa_e_dito() {
        let nome = nome_de_faixa();
        let corpo = serde_json::json!({
            "requiresImmediateRenegotiation": false,
            "tracks": [{ "sessionId": OUTRA, "trackName": nome, "errorCode": "not_found" }],
        });
        let api = ApiDeMentira::sempre(200, &corpo.to_string()).await;
        assert_eq!(
            cliente(&api)
                .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome)])
                .await,
            Err(ErroDoSfu::Recusado {
                codigo: "not_found".to_owned()
            })
        );
    }

    #[tokio::test]
    async fn resposta_sem_sessao_e_estranha() {
        let api = ApiDeMentira::sempre(201, r#"{"x":1}"#).await;
        assert_eq!(
            cliente(&api).abrir_sessao(OFERTA).await,
            Err(ErroDoSfu::RespostaEstranha)
        );
        let api = ApiDeMentira::sempre(201, "não é json").await;
        assert_eq!(
            cliente(&api).abrir_sessao(OFERTA).await,
            Err(ErroDoSfu::RespostaEstranha)
        );
    }

    #[test]
    fn o_nome_de_faixa_e_aleatorio_e_nao_diz_nada() {
        let a = nome_de_faixa();
        let b = nome_de_faixa();
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
        assert!(a
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    #[tokio::test]
    async fn um_nome_de_faixa_que_nao_e_aleatorio_nao_vai_a_rede() {
        let api = ApiDeMentira::sempre(200, "{}").await;
        let cliente = cliente(&api);
        for nome in ["Maria", "voz-da-maria", &"a".repeat(31), &"G".repeat(32)] {
            assert_eq!(
                cliente
                    .publicar(
                        &sessao(SESSAO),
                        OFERTA,
                        &[("0".to_owned(), nome.to_owned())]
                    )
                    .await,
                Err(ErroDoSfu::PedidoInvalido),
                "{nome}"
            );
            assert_eq!(
                cliente
                    .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome.to_owned())])
                    .await,
                Err(ErroDoSfu::PedidoInvalido),
                "{nome}"
            );
        }
        assert!(api.pedidos().is_empty());
    }

    #[tokio::test]
    async fn mids_e_listas_fora_dos_tetos_nao_vao_a_rede() {
        let api = ApiDeMentira::sempre(200, "{}").await;
        let cliente = cliente(&api);
        let nome = nome_de_faixa();
        assert_eq!(
            cliente.publicar(&sessao(SESSAO), OFERTA, &[]).await,
            Err(ErroDoSfu::PedidoInvalido)
        );
        assert_eq!(
            cliente
                .publicar(&sessao(SESSAO), OFERTA, &[("x".repeat(17), nome.clone())])
                .await,
            Err(ErroDoSfu::PedidoInvalido)
        );
        let muitas: Vec<_> = (0..33).map(|i| (i.to_string(), nome_de_faixa())).collect();
        assert_eq!(
            cliente.publicar(&sessao(SESSAO), OFERTA, &muitas).await,
            Err(ErroDoSfu::PedidoInvalido)
        );
        assert_eq!(
            cliente.fechar(&sessao(SESSAO), &[String::new()]).await,
            Err(ErroDoSfu::PedidoInvalido)
        );
        assert!(api.pedidos().is_empty());
    }

    #[test]
    fn o_id_de_sessao_cabe_no_caminho() {
        assert!(IdDeSessao::novo(SESSAO).is_some());
        for ruim in ["", "../x", "a/b", "a b", "a?b", &"a".repeat(129)] {
            assert!(IdDeSessao::novo(ruim).is_none(), "{ruim}");
        }
    }

    #[tokio::test]
    async fn http_fora_desta_maquina_nao_leva_o_segredo() {
        let cliente = ClienteDoSfu::novo(
            Url::parse("http://rtc.live.cloudflare.com").unwrap(),
            APP.to_owned(),
            SEGREDO.to_owned(),
        );
        assert_eq!(
            cliente.abrir_sessao(OFERTA).await,
            Err(ErroDoSfu::EnderecoInseguro)
        );
    }

    #[test]
    fn a_base_do_produto_e_a_da_cloudflare_com_v1() {
        assert_eq!(API_DO_SFU, "https://rtc.live.cloudflare.com/v1");
    }

    #[tokio::test]
    async fn abrir_sem_oferta_abre_a_sessao_vazia() {
        let corpo = serde_json::json!({ "sessionId": SESSAO });
        let api = ApiDeMentira::sempre(201, &corpo.to_string()).await;
        let (id, resposta) = cliente(&api).abrir_sessao("").await.unwrap();
        assert_eq!((id.como_texto(), resposta.as_str()), (SESSAO, ""));
        let pedido = &api.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1")
        );
        assert!(pedido.corpo.is_empty(), "{}", pedido.corpo);
    }

    #[tokio::test]
    async fn publicar_sem_oferta_so_da_nome_as_faixas_ja_negociadas() {
        let nome = nome_de_faixa();
        let corpo = serde_json::json!({
            "requiresImmediateRenegotiation": false,
            "tracks": [{ "trackName": nome, "mid": "0" }],
        });
        let api = ApiDeMentira::sempre(200, &corpo.to_string()).await;
        let resposta = cliente(&api)
            .publicar(&sessao(SESSAO), "", &[("0".to_owned(), nome.clone())])
            .await
            .unwrap();
        assert_eq!(resposta, "");
        assert_eq!(
            api.pedidos()[0].json(),
            serde_json::json!({
                "tracks": [{ "location": "local", "mid": "0", "trackName": nome }],
            })
        );
    }

    #[tokio::test]
    async fn uma_barra_no_fim_da_base_nao_muda_o_caminho() {
        let corpo = serde_json::json!({ "sessionId": SESSAO });
        let api = ApiDeMentira::sempre(201, &corpo.to_string()).await;
        let cliente = ClienteDoSfu::novo(
            Url::parse(&format!("{}/v1/", api.url)).unwrap(),
            APP.to_owned(),
            SEGREDO.to_owned(),
        );
        cliente.testar().await.unwrap();
        assert_eq!(
            api.pedidos()[0].linha,
            format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1")
        );
    }

    #[tokio::test]
    async fn o_segredo_nao_aparece_no_debug_nem_nos_erros() {
        let api = ApiDeMentira::muda().await;
        let cliente = cliente(&api).com_prazo(std::time::Duration::from_millis(100));
        let depurado = format!("{cliente:?}");
        assert!(!depurado.contains(SEGREDO), "{depurado}");
        assert!(!depurado.contains(APP), "{depurado}");
        let erro = cliente.abrir_sessao(OFERTA).await.unwrap_err();
        let texto = format!("{erro:?} {}", erro.codigo());
        assert!(!texto.contains(SEGREDO) && !texto.contains(APP), "{texto}");
        // Sem conexão nenhuma: o texto do erro não leva a URL (que leva o app).
        let cliente = ClienteDoSfu::novo(
            Url::parse("http://127.0.0.1:9").unwrap(),
            APP.to_owned(),
            SEGREDO.to_owned(),
        );
        let erro = cliente.abrir_sessao(OFERTA).await.unwrap_err();
        let texto = format!("{erro:?}");
        assert!(matches!(erro, ErroDoSfu::SemConexao(_)), "{texto}");
        assert!(!texto.contains(SEGREDO) && !texto.contains(APP), "{texto}");
    }

    // ---- a Cloudflare como ela é (achados da prova, N8) ----------------------

    /// O corpo de uma assinatura recusada: 200, o erro dentro da faixa.
    fn faixa_recusada(codigo: &str) -> String {
        serde_json::json!({
            "requiresImmediateRenegotiation": false,
            "tracks": [{
                "sessionId": OUTRA,
                "trackName": "x",
                "errorCode": codigo,
                "errorDescription": "Track not found or has no packets",
            }],
        })
        .to_string()
    }

    fn sessao_nova(id: &str) -> (u16, String) {
        (201, serde_json::json!({ "sessionId": id }).to_string())
    }

    fn assinatura_aceita() -> (u16, String) {
        let corpo = serde_json::json!({
            "requiresImmediateRenegotiation": true,
            "tracks": [{ "sessionId": OUTRA, "trackName": "x", "mid": "0" }],
            "sessionDescription": sdp("offer", RESPOSTA),
        });
        (200, corpo.to_string())
    }

    #[tokio::test]
    async fn os_erros_de_faixa_da_cloudflare_sao_nomeados() {
        for (codigo, erro) in [
            ("not_found_track_error", ErroDoSfu::FaixaAindaNaoExiste),
            ("empty_track_error", ErroDoSfu::FaixaSemPacotes),
        ] {
            let api = ApiDeMentira::sempre(200, &faixa_recusada(codigo)).await;
            assert_eq!(
                cliente(&api)
                    .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome_de_faixa())])
                    .await,
                Err(erro),
                "{codigo}"
            );
        }
    }

    #[tokio::test]
    async fn a_sessao_presa_e_a_que_nao_ligou_sao_nomeadas() {
        let api = ApiDeMentira::sempre(
            406,
            r#"{"errorCode":"invalid_session_description","errorDescription":"The current signaling state is expecting a remote answer"}"#,
        )
        .await;
        assert_eq!(
            cliente(&api)
                .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome_de_faixa())])
                .await,
            Err(ErroDoSfu::SessaoPresa)
        );
        let api = ApiDeMentira::sempre(
            425,
            r#"{"errorCode":"session_error","errorDescription":"Session is not ready yet. Please ensure the PeerConnection is connected"}"#,
        )
        .await;
        assert_eq!(
            cliente(&api).renegociar(&sessao(SESSAO), RESPOSTA).await,
            Err(ErroDoSfu::SessaoNaoLigada)
        );
    }

    #[test]
    fn o_prazo_da_assinatura_e_de_quinze_segundos() {
        assert_eq!(PRAZO_DA_ASSINATURA, std::time::Duration::from_secs(15));
        assert!(PRAZO_PARA_A_FAIXA_HAVER >= PRAZO_DA_ASSINATURA);
    }

    #[tokio::test]
    async fn assinar_espera_mais_que_as_outras_chamadas() {
        // A Cloudflare demora mais na assinatura (achado 5): a chamada comum
        // estoura o prazo dela; a assinatura, com o seu, não.
        let (_, corpo) = assinatura_aceita();
        let api = ApiDeMentira::devagar(200, &corpo, Duration::from_millis(400)).await;
        let cliente = cliente(&api).com_prazo(Duration::from_millis(200));
        assert_eq!(
            cliente.renegociar(&sessao(SESSAO), RESPOSTA).await,
            Err(ErroDoSfu::Prazo)
        );
        let assinatura = cliente
            .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome_de_faixa())])
            .await
            .unwrap();
        assert_eq!(assinatura.mids, vec!["0".to_owned()]);
        // E o da assinatura também estoura, se for menor que a demora.
        let cliente = cliente.com_prazo_da_assinatura(Duration::from_millis(200));
        assert_eq!(
            cliente
                .assinar(&sessao(SESSAO), &[(sessao(OUTRA), nome_de_faixa())])
                .await,
            Err(ErroDoSfu::Prazo)
        );
    }

    #[tokio::test]
    async fn assinar_quando_houver_tenta_de_novo_em_sessao_nova() {
        const PRIMEIRA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        const SEGUNDA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        const TERCEIRA: &str = "cccccccccccccccccccccccccccccccc";
        let api = ApiDeMentira::subir(vec![
            sessao_nova(PRIMEIRA),
            (200, faixa_recusada("not_found_track_error")),
            sessao_nova(SEGUNDA),
            (200, faixa_recusada("empty_track_error")),
            sessao_nova(TERCEIRA),
            assinatura_aceita(),
        ])
        .await;
        let nome = nome_de_faixa();
        let (id, assinatura) = cliente(&api)
            .assinar_quando_houver(&[(sessao(OUTRA), nome.clone())], Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(id.como_texto(), TERCEIRA);
        assert_eq!(assinatura.oferta.as_deref(), Some(RESPOSTA));
        let linhas: Vec<String> = api.pedidos().into_iter().map(|p| p.linha).collect();
        let novo = format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1");
        let faixas = |s: &str| format!("POST /v1/apps/{APP}/sessions/{s}/tracks/new HTTP/1.1");
        assert_eq!(
            linhas,
            [
                novo.clone(),
                faixas(PRIMEIRA),
                novo.clone(),
                faixas(SEGUNDA),
                novo,
                faixas(TERCEIRA),
            ]
        );
        // Cada sessão nova é aberta vazia, e cada tentativa pede a mesma faixa.
        let pedidos = api.pedidos();
        for (i, pedido) in pedidos.iter().enumerate() {
            if i % 2 == 0 {
                assert!(pedido.corpo.is_empty(), "{}", pedido.corpo);
            } else {
                assert_eq!(pedido.json()["tracks"][0]["trackName"], nome.as_str());
            }
        }
    }

    #[tokio::test]
    async fn assinar_quando_houver_para_no_prazo_total() {
        let mut roteiro = Vec::new();
        for _ in 0..50 {
            roteiro.push(sessao_nova(SESSAO));
            roteiro.push((200, faixa_recusada("empty_track_error")));
        }
        let api = ApiDeMentira::subir(roteiro).await;
        let comeco = std::time::Instant::now();
        assert_eq!(
            cliente(&api)
                .assinar_quando_houver(
                    &[(sessao(OUTRA), nome_de_faixa())],
                    Duration::from_millis(700)
                )
                .await,
            Err(ErroDoSfu::FaixaSemPacotes)
        );
        let decorrido = comeco.elapsed();
        assert!(decorrido >= Duration::from_millis(600), "{decorrido:?}");
        assert!(decorrido < Duration::from_secs(3), "{decorrido:?}");
        assert!(api.pedidos().len() < 20, "{}", api.pedidos().len());
    }

    #[tokio::test]
    async fn assinar_quando_houver_nao_insiste_no_que_nao_e_esperar() {
        // O segredo recusado, ou um erro que não é «a faixa ainda não existe»,
        // volta na hora.
        let api = ApiDeMentira::sempre(401, r#"{"errorCode":"unauthorized"}"#).await;
        assert_eq!(
            cliente(&api)
                .assinar_quando_houver(&[(sessao(OUTRA), nome_de_faixa())], Duration::from_secs(10))
                .await,
            Err(ErroDoSfu::SegredoRecusado)
        );
        assert_eq!(api.pedidos().len(), 1);
        let api = ApiDeMentira::subir(vec![
            sessao_nova(SESSAO),
            (200, faixa_recusada("invalid_track")),
        ])
        .await;
        assert_eq!(
            cliente(&api)
                .assinar_quando_houver(&[(sessao(OUTRA), nome_de_faixa())], Duration::from_secs(10))
                .await,
            Err(ErroDoSfu::Recusado {
                codigo: "invalid_track".to_owned()
            })
        );
        assert_eq!(api.pedidos().len(), 2);
        // Um pedido que não sai daqui não abre sessão nenhuma.
        let api = ApiDeMentira::sempre(201, "{}").await;
        assert_eq!(
            cliente(&api)
                .assinar_quando_houver(
                    &[(sessao(OUTRA), "Maria".to_owned())],
                    Duration::from_secs(10)
                )
                .await,
            Err(ErroDoSfu::PedidoInvalido)
        );
        assert!(api.pedidos().is_empty());
    }

    #[tokio::test]
    async fn fechar_repete_enquanto_a_sessao_nao_ligou() {
        let antes =
            r#"{"errorCode":"session_error","errorDescription":"Session is not ready yet"}"#;
        let api = ApiDeMentira::subir(vec![
            (425, antes.to_owned()),
            (425, antes.to_owned()),
            (200, r#"{"tracks":[{"mid":"0"}]}"#.to_owned()),
        ])
        .await;
        cliente(&api)
            .fechar(&sessao(SESSAO), &["0".to_owned()])
            .await
            .unwrap();
        assert_eq!(api.pedidos().len(), 3);

        // Sem ligar nunca: desiste no prazo de uma chamada.
        let api = ApiDeMentira::sempre(425, antes).await;
        let comeco = std::time::Instant::now();
        assert_eq!(
            cliente(&api)
                .com_prazo(Duration::from_millis(600))
                .fechar(&sessao(SESSAO), &["0".to_owned()])
                .await,
            Err(ErroDoSfu::SessaoNaoLigada)
        );
        assert!(comeco.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn cada_erro_tem_um_codigo_estavel() {
        let codigos: Vec<&str> = [
            ErroDoSfu::SegredoRecusado,
            ErroDoSfu::ForaDoAr(503),
            ErroDoSfu::Prazo,
            ErroDoSfu::SemConexao(String::new()),
            ErroDoSfu::Recusado {
                codigo: "x".to_owned(),
            },
            ErroDoSfu::RespostaEstranha,
            ErroDoSfu::PedidoInvalido,
            ErroDoSfu::EnderecoInseguro,
            ErroDoSfu::FaixaAindaNaoExiste,
            ErroDoSfu::FaixaSemPacotes,
            ErroDoSfu::SessaoPresa,
            ErroDoSfu::SessaoNaoLigada,
        ]
        .iter()
        .map(ErroDoSfu::codigo)
        .collect();
        assert_eq!(
            codigos,
            [
                "segredo_recusado",
                "fora_do_ar",
                "prazo",
                "sem_conexao",
                "recusado",
                "resposta_estranha",
                "pedido_invalido",
                "endereco_inseguro",
                "faixa_ainda_nao_existe",
                "faixa_sem_pacotes",
                "sessao_presa",
                "sessao_nao_ligada",
            ]
        );
    }
}
