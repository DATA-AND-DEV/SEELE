//! **A credencial do SFU** de quem hospeda: o App ID e o segredo de um app do
//! Cloudflare Realtime SFU, e o aceite.
//!
//! Mora no mesmo arquivo da chave do relay (`relay-cloudflare`) e com o mesmo
//! cuidado ([`crate::relay_cloudflare`]): só do dono (`0o600`), nunca no
//! registro (o `Debug` a esconde), nunca no retrato nem na tela (o
//! [`EstadoDaNuvem`] só traz os quatro últimos caracteres do App ID). Ela só sai
//! daqui para a API do SFU, no cabeçalho `Authorization` ([`crate::nuvem::api`]).
//!
//! # As duas formas de configurar
//!
//! 1. **Um token da API com permissão de Realtime**, e o ID da conta: o app
//!    cria um app de SFU na conta pela API das contas e guarda o App ID e o
//!    segredo que voltam ([`RelayCloudflare::criar_sfu`]). **O token não é
//!    guardado**: serve uma vez.
//! 2. **O App ID e o segredo colados** do painel da Cloudflare
//!    ([`RelayCloudflare::configurar_sfu`]).
//!
//! A criação foi conferida em 02/12/2026 na referência da API
//! (<https://developers.cloudflare.com/api/resources/calls/subresources/sfu/methods/create/>):
//! `POST /accounts/{account_id}/calls/apps`, corpo `{"name"}`, permissão
//! `Realtime Admin`, `Realtime` ou `Calls Write`, resposta no envelope de
//! sempre com `result.uid` (32 caracteres) e `result.secret` (64). A
//! referência não documenta como achar o ID da conta só pelo token
//! (`/user/tokens/verify` não o traz), e por isso a tela pede os dois.

use serde::{Deserialize, Serialize};

use crate::nuvem::api::{ClienteDoSfu, Url};
use crate::relay_cloudflare::{agora_em_segundos, mes_de, texto_do_erro, RelayCloudflare};

/// A versão do texto do aceite da nuvem (`frases.js`,
/// `FRASES_DA_NUVEM_NA_REDE.aceite`). Muda quando o texto muda de sentido, e o
/// aceite antigo deixa de valer. É outro aceite que o do relay: o que a
/// Cloudflare vê muda (a voz e a tela de todos do servidor passam por ela).
pub const VERSAO_DO_ACEITE_DA_NUVEM: u32 = 1;

/// O nome do app que a criação pelo token põe na conta (só quem hospeda o vê,
/// no painel da Cloudflare).
const NOME_DO_APP: &str = "SEELE";

/// O maior App ID aceito. O da Cloudflare tem 32 caracteres.
const TETO_DO_APP: usize = 128;

/// O maior segredo (ou token) aceito. O segredo da Cloudflare tem 64.
const TETO_DO_SEGREDO: usize = 1024;

/// O maior ID de conta aceito (a referência: até 32).
const TETO_DA_CONTA: usize = 32;

/// O maior corpo de resposta da criação que se lê.
const TETO_DA_RESPOSTA: usize = 64 * 1024;

/// O App ID e o segredo do SFU, como ficam no disco.
///
/// **O `Debug` não mostra nada**: um `tracing::info!(?estado)` escrito amanhã
/// grava «oculta» no log.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct CredencialDoSfu {
    pub(crate) app_id: String,
    pub(crate) segredo: String,
}

impl std::fmt::Debug for CredencialDoSfu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CredencialDoSfu(oculta)")
    }
}

/// Por que a credencial não foi guardada. Nunca leva o texto recusado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecusaDaNuvem {
    /// O App ID veio vazio.
    AppVazio,
    /// O App ID tem algo além de letras, algarismos, `-` e `_`, ou é longo.
    AppInvalido,
    /// O segredo veio vazio.
    SegredoVazio,
    /// O segredo tem espaço, acento ou controle no meio, ou é longo.
    SegredoInvalido,
    /// O ID da conta veio vazio.
    ContaVazia,
    /// O ID da conta tem algo além de letras e algarismos, ou é longo.
    ContaInvalida,
    /// O token veio vazio.
    TokenVazio,
    /// O token tem espaço, acento ou controle no meio, ou é longo.
    TokenInvalido,
    /// A Cloudflare recusou o token (401/403): sem a permissão de Realtime, de
    /// outra conta, ou apagado.
    TokenRecusado,
    /// A API não respondeu, ou respondeu com erro. O texto é para o registro,
    /// sem URL nem segredo.
    SemResposta(String),
    /// A API respondeu sem um App ID e um segredo que sirvam.
    RespostaEstranha,
    /// A credencial estava boa, e o disco não a guardou.
    Disco(String),
}

impl RecusaDaNuvem {
    /// O nome estável da recusa, para a tela escolher a frase em `frases.js`.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::AppVazio => "app_vazio",
            Self::AppInvalido => "app_invalido",
            Self::SegredoVazio => "segredo_vazio",
            Self::SegredoInvalido => "segredo_invalido",
            Self::ContaVazia => "conta_vazia",
            Self::ContaInvalida => "conta_invalida",
            Self::TokenVazio => "token_vazio",
            Self::TokenInvalido => "token_invalido",
            Self::TokenRecusado => "token_recusado",
            Self::SemResposta(_) => "sem_resposta",
            Self::RespostaEstranha => "resposta_estranha",
            Self::Disco(_) => "disco",
        }
    }
}

/// Por que a voz e a tela deste servidor não saem pela nuvem agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemNuvem {
    /// Ninguém configurou o SFU.
    SemCredencial,
    /// Há credencial, mas o aceite (desta versão do texto) não foi dado.
    SemAceite,
    /// O uso do mês (o relay e a nuvem juntos) chegou a 90% do teto
    /// ([`crate::nuvem::uso`]).
    NaCota {
        /// O que conta no teto neste mês, em bytes.
        usados: u64,
        /// O teto, em bytes.
        teto: u64,
    },
}

impl SemNuvem {
    /// O nome estável do motivo, para a tela escolher a frase em `frases.js`.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::SemCredencial => "sem_credencial",
            Self::SemAceite => "sem_aceite",
            Self::NaCota { .. } => "na_cota",
        }
    }
}

/// O que a tela mostra da nuvem. **Nunca** o segredo, nem o App ID inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoDaNuvem {
    /// Se há um App ID e um segredo guardados.
    pub configurado: bool,
    /// Os quatro últimos caracteres do App ID, para reconhecer qual app é.
    pub final_do_app: Option<String>,
    /// Se o aceite desta versão do texto foi dado.
    pub aceito: bool,
    /// Se a voz e a tela saem pela nuvem agora (credencial, aceite e cota).
    pub permitida: bool,
    /// O código de [`SemNuvem`] quando não é permitida.
    pub motivo: Option<&'static str>,
    /// O teto do mês, em GB, **o mesmo do relay**.
    pub teto_gb: u32,
    /// O que passou pelos relays deste app neste mês, em bytes.
    pub usados_pelo_relay: u64,
    /// O que a nuvem de voz e tela entregou neste mês, em bytes.
    pub usados_pela_nuvem: u64,
    /// Os dois juntos: o que conta no teto.
    pub usados_no_mes: u64,
    /// O mês da conta, `AAAA-MM`, em UTC.
    pub mes: String,
}

/// O App ID e o segredo, aparados e conferidos.
fn conferir(app_id: &str, segredo: &str) -> Result<CredencialDoSfu, RecusaDaNuvem> {
    let app_id = app_id.trim();
    let segredo = segredo.trim();
    if app_id.is_empty() {
        return Err(RecusaDaNuvem::AppVazio);
    }
    if app_id.len() > TETO_DO_APP
        || !app_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(RecusaDaNuvem::AppInvalido);
    }
    if segredo.is_empty() {
        return Err(RecusaDaNuvem::SegredoVazio);
    }
    if !texto_de_segredo(segredo) {
        return Err(RecusaDaNuvem::SegredoInvalido);
    }
    Ok(CredencialDoSfu {
        app_id: app_id.to_owned(),
        segredo: segredo.to_owned(),
    })
}

fn texto_de_segredo(texto: &str) -> bool {
    texto.len() <= TETO_DO_SEGREDO && texto.bytes().all(|b| b.is_ascii_graphic())
}

/// A resposta da criação do app, no envelope da API das contas.
#[derive(Deserialize)]
struct RespostaDeCriar {
    #[serde(default)]
    success: bool,
    result: Option<AppCriado>,
}

#[derive(Deserialize)]
struct AppCriado {
    uid: String,
    secret: String,
}

impl RelayCloudflare {
    /// Guarda o App ID e o segredo colados do painel da Cloudflare.
    ///
    /// Espaço nas pontas sai (é o que a cópia traz junto); no meio, recusa.
    ///
    /// # Errors
    ///
    /// A recusa diz o campo e o porquê, nunca o texto recusado.
    pub fn configurar_sfu(&self, app_id: &str, segredo: &str) -> Result<(), RecusaDaNuvem> {
        let credencial = conferir(app_id, segredo)?;
        self.guardar_sfu(credencial)
    }

    fn guardar_sfu(&self, credencial: CredencialDoSfu) -> Result<(), RecusaDaNuvem> {
        self.mudar(|e| e.sfu = Some(credencial))
            .map_err(|erro| RecusaDaNuvem::Disco(format!("{erro:#}")))
    }

    /// Cria um app de SFU na conta com um token da API (permissão de
    /// Realtime) e guarda o App ID e o segredo que voltam. **O token e o ID da
    /// conta não são guardados.**
    ///
    /// # Errors
    ///
    /// A recusa diz o campo e o porquê, nunca o texto recusado; com qualquer
    /// recusa, nada muda no disco.
    pub async fn criar_sfu(&self, conta: &str, token: &str) -> Result<(), RecusaDaNuvem> {
        let conta = conta.trim();
        let token = token.trim();
        if conta.is_empty() {
            return Err(RecusaDaNuvem::ContaVazia);
        }
        if conta.len() > TETO_DA_CONTA || !conta.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(RecusaDaNuvem::ContaInvalida);
        }
        if token.is_empty() {
            return Err(RecusaDaNuvem::TokenVazio);
        }
        if !texto_de_segredo(token) {
            return Err(RecusaDaNuvem::TokenInvalido);
        }
        // A conta só tem letras e algarismos: cabe no caminho sem escapar nada.
        let url = format!("{}/accounts/{conta}/calls/apps", self.contas);
        let mut resposta = self
            .cliente
            .post(url)
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(serde_json::json!({ "name": NOME_DO_APP }).to_string())
            .send()
            .await
            .map_err(|e| RecusaDaNuvem::SemResposta(texto_do_erro(e)))?;
        let status = resposta.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(RecusaDaNuvem::TokenRecusado);
        }
        if !status.is_success() {
            return Err(RecusaDaNuvem::SemResposta(format!(
                "HTTP {}",
                status.as_u16()
            )));
        }
        let mut lido = Vec::new();
        while let Some(pedaco) = resposta
            .chunk()
            .await
            .map_err(|e| RecusaDaNuvem::SemResposta(texto_do_erro(e)))?
        {
            if lido.len().saturating_add(pedaco.len()) > TETO_DA_RESPOSTA {
                return Err(RecusaDaNuvem::RespostaEstranha);
            }
            lido.extend_from_slice(&pedaco);
        }
        let criado = serde_json::from_slice::<RespostaDeCriar>(&lido)
            .ok()
            .filter(|r| r.success)
            .and_then(|r| r.result)
            .ok_or(RecusaDaNuvem::RespostaEstranha)?;
        let credencial = conferir(&criado.uid, &criado.secret).map_err(|recusa| match recusa {
            RecusaDaNuvem::Disco(_) => recusa,
            _ => RecusaDaNuvem::RespostaEstranha,
        })?;
        self.guardar_sfu(credencial)
    }

    /// Apaga o App ID e o segredo desta máquina. A chave do relay, os aceites,
    /// o teto e o uso ficam.
    ///
    /// # Errors
    ///
    /// O disco não gravou; a credencial continua guardada.
    pub fn esquecer_sfu(&self) -> anyhow::Result<()> {
        self.mudar(|e| e.sfu = None)
    }

    /// Dá (ou retira) o aceite do texto da nuvem desta versão.
    ///
    /// # Errors
    ///
    /// O disco não gravou; o aceite fica como estava.
    pub fn aceitar_nuvem(&self, aceito: bool) -> anyhow::Result<()> {
        self.mudar(|e| e.aceite_nuvem = aceito.then_some(VERSAO_DO_ACEITE_DA_NUVEM))
    }

    /// O que a tela mostra da nuvem, agora.
    #[must_use]
    pub fn estado_da_nuvem(&self) -> EstadoDaNuvem {
        self.estado_da_nuvem_em(agora_em_segundos())
    }

    pub(crate) fn estado_da_nuvem_em(&self, agora: i64) -> EstadoDaNuvem {
        let motivo = self.motivo_sem_nuvem_em(agora);
        let estado = self.travado();
        let mes = mes_de(agora);
        let usados_pelo_relay = estado.usados_pelo_relay_em(&mes);
        let usados_no_mes = estado.usados_em(&mes);
        EstadoDaNuvem {
            configurado: estado.sfu.is_some(),
            final_do_app: estado.sfu.as_ref().map(|c| {
                let comeco = c.app_id.len().saturating_sub(4);
                c.app_id.get(comeco..).unwrap_or_default().to_owned()
            }),
            aceito: estado.aceite_nuvem == Some(VERSAO_DO_ACEITE_DA_NUVEM),
            permitida: motivo.is_none(),
            motivo: motivo.as_ref().map(SemNuvem::codigo),
            teto_gb: estado.teto_gb(),
            usados_pelo_relay,
            usados_pela_nuvem: usados_no_mes.saturating_sub(usados_pelo_relay),
            usados_no_mes,
            mes,
        }
    }

    /// O cliente do SFU com a credencial guardada, para quem hospeda falar com
    /// a Cloudflare. Recusa sem credencial e sem aceite; **a cota não é
    /// conferida aqui**: quem conduz a sala pergunta
    /// [`RelayCloudflare::nuvem_permitida`] antes de cada decisão.
    ///
    /// # Errors
    ///
    /// [`SemNuvem::SemCredencial`] ou [`SemNuvem::SemAceite`].
    pub fn cliente_do_sfu(&self) -> Result<ClienteDoSfu, SemNuvem> {
        let estado = self.travado();
        let credencial = estado.sfu.clone().ok_or(SemNuvem::SemCredencial)?;
        if estado.aceite_nuvem != Some(VERSAO_DO_ACEITE_DA_NUVEM) {
            return Err(SemNuvem::SemAceite);
        }
        drop(estado);
        // A raiz já foi lida como URL ao abrir; uma que não se lê é um erro de
        // quem a escreveu, e vira «sem credencial» em vez de pânico.
        let base = Url::parse(&self.api).map_err(|_| SemNuvem::SemCredencial)?;
        Ok(ClienteDoSfu::novo(
            base,
            credencial.app_id,
            credencial.segredo,
        ))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nuvem::teste::ApiDeMentira;
    use crate::relay_cloudflare::RelayCloudflare;
    use std::path::{Path, PathBuf};

    const APP: &str = "2a95132c15732412d22c1476fa83f27a";
    const SEGREDO: &str = "66bcf64aa8907b9f9d90ac17746a77ce394c393b92b3916633dc02846e608ad4";
    const CONTA: &str = "023e105f4ecef8ad9ca31a8372d0c353";
    const TOKEN: &str = "token-da-api-com-realtime-0123456789abcdefghij";
    const ID_DO_RELAY: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN_DO_RELAY: &str = "segredo-do-token-do-relay-0123456789";

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "seele-nuvem-credencial-{:016x}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn relay_em(dir: &Path, api: &str, contas: &str) -> RelayCloudflare {
        RelayCloudflare::com_apis(dir.join("relay-cloudflare"), api, contas, false).unwrap()
    }

    fn so_disco(dir: &Path) -> RelayCloudflare {
        relay_em(dir, "http://127.0.0.1:9", "http://127.0.0.1:9")
    }

    fn todo_o_disco(dir: &Path) -> String {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                String::from_utf8_lossy(&std::fs::read(e.unwrap().path()).unwrap()).into_owned()
            })
            .collect()
    }

    fn resposta_de_criar() -> String {
        serde_json::json!({
            "errors": [], "messages": [], "success": true,
            "result": {
                "created": "2026-12-02T12:00:00Z", "modified": "2026-12-02T12:00:00Z",
                "name": "SEELE", "secret": SEGREDO, "uid": APP,
            }
        })
        .to_string()
    }

    #[test]
    fn colar_o_app_e_o_segredo_guarda_e_mostra_so_o_final() {
        let dir = pasta();
        let relay = so_disco(&dir);
        assert!(!relay.estado_da_nuvem().configurado);
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        let estado = relay.estado_da_nuvem();
        assert!(estado.configurado);
        assert_eq!(estado.final_do_app.as_deref(), Some("f27a"));
        let tela = serde_json::to_string(&estado).unwrap();
        assert!(!tela.contains(SEGREDO) && !tela.contains(APP), "{tela}");
        // E volta depois de reabrir.
        assert!(so_disco(&dir).estado_da_nuvem().configurado);
    }

    #[test]
    fn o_app_e_o_segredo_colados_sao_conferidos() {
        let relay = so_disco(&pasta());
        let casos = [
            (" ", SEGREDO, RecusaDaNuvem::AppVazio),
            ("a/b", SEGREDO, RecusaDaNuvem::AppInvalido),
            ("../x", SEGREDO, RecusaDaNuvem::AppInvalido),
            (APP, "", RecusaDaNuvem::SegredoVazio),
            (APP, "a b", RecusaDaNuvem::SegredoInvalido),
            (APP, "é", RecusaDaNuvem::SegredoInvalido),
        ];
        for (app, segredo, recusa) in casos {
            assert_eq!(
                relay.configurar_sfu(app, segredo),
                Err(recusa),
                "{app} {segredo}"
            );
        }
        assert!(!relay.estado_da_nuvem().configurado);
        relay
            .configurar_sfu(&format!(" {APP}\n"), &format!("\t{SEGREDO} "))
            .unwrap();
        assert_eq!(
            relay.estado_da_nuvem().final_do_app.as_deref(),
            Some("f27a")
        );
    }

    #[test]
    fn mora_no_arquivo_do_relay_sem_apagar_a_chave_dele() {
        let dir = pasta();
        let relay = so_disco(&dir);
        relay.configurar(ID_DO_RELAY, TOKEN_DO_RELAY).unwrap();
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        // O arquivo do relay (e a trava e a cópia de recuperação dele), e
        // nenhum outro.
        for entrada in std::fs::read_dir(&dir).unwrap() {
            let nome = entrada.unwrap().file_name().to_string_lossy().into_owned();
            assert!(nome.starts_with("relay-cloudflare"), "{nome}");
        }
        let relay = so_disco(&dir);
        assert!(relay.estado().configurado);
        assert!(relay.estado_da_nuvem().configurado);
        relay.esquecer_sfu().unwrap();
        assert!(relay.estado().configurado, "esquecer o SFU apagou o relay");
        assert!(!relay.estado_da_nuvem().configurado);
        assert!(!todo_o_disco(&dir).contains(SEGREDO));
        relay.esquecer_chave().unwrap();
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        assert!(so_disco(&dir).estado_da_nuvem().configurado);
    }

    #[cfg(unix)]
    #[test]
    fn o_arquivo_com_o_segredo_e_so_do_dono() {
        use std::os::unix::fs::PermissionsExt;
        let dir = pasta();
        so_disco(&dir).configurar_sfu(APP, SEGREDO).unwrap();
        let modo = std::fs::metadata(dir.join("relay-cloudflare"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(modo & 0o077, 0, "{modo:o}");
    }

    #[test]
    fn o_segredo_nao_aparece_no_debug() {
        let relay = so_disco(&pasta());
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        relay.aceitar_nuvem(true).unwrap();
        let depurado = format!("{relay:?}");
        assert!(!depurado.contains(SEGREDO), "{depurado}");
        let cliente = relay.cliente_do_sfu().unwrap();
        assert!(!format!("{cliente:?}").contains(SEGREDO));
        for recusa in [
            RecusaDaNuvem::TokenRecusado,
            RecusaDaNuvem::SemResposta("x".into()),
        ] {
            assert!(!format!("{recusa:?}").contains(SEGREDO));
        }
    }

    #[tokio::test]
    async fn criar_pelo_token_pede_o_app_a_cloudflare_e_guarda_so_o_que_volta() {
        let contas = ApiDeMentira::sempre(200, &resposta_de_criar()).await;
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9", &contas.url);
        relay
            .criar_sfu(&format!(" {CONTA} "), &format!("{TOKEN}\n"))
            .await
            .unwrap();
        let pedidos = contas.pedidos();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(
            pedidos[0].linha,
            format!("POST /accounts/{CONTA}/calls/apps HTTP/1.1")
        );
        assert_eq!(
            pedidos[0].autorizacao.as_deref(),
            Some(format!("Bearer {TOKEN}").as_str())
        );
        assert_eq!(pedidos[0].json(), serde_json::json!({ "name": "SEELE" }));
        assert_eq!(
            relay.estado_da_nuvem().final_do_app.as_deref(),
            Some("f27a")
        );
        let disco = todo_o_disco(&dir);
        assert!(disco.contains(SEGREDO), "o segredo do app não foi guardado");
        assert!(!disco.contains(TOKEN), "o token da API foi parar no disco");
        assert!(!disco.contains(CONTA), "a conta foi parar no disco");
    }

    #[tokio::test]
    async fn o_token_recusado_e_dito() {
        for status in [401, 403] {
            let contas = ApiDeMentira::sempre(status, r#"{"success":false}"#).await;
            let relay = relay_em(&pasta(), "http://127.0.0.1:9", &contas.url);
            assert_eq!(
                relay.criar_sfu(CONTA, TOKEN).await,
                Err(RecusaDaNuvem::TokenRecusado),
                "{status}"
            );
            assert!(!relay.estado_da_nuvem().configurado);
        }
    }

    #[tokio::test]
    async fn criar_com_resposta_estranha_ou_falha_nao_guarda_nada() {
        let contas = ApiDeMentira::sempre(
            200,
            r#"{"success":true,"result":{"uid":"a/b","secret":"x"}}"#,
        )
        .await;
        let relay = relay_em(&pasta(), "http://127.0.0.1:9", &contas.url);
        assert_eq!(
            relay.criar_sfu(CONTA, TOKEN).await,
            Err(RecusaDaNuvem::RespostaEstranha)
        );
        let contas = ApiDeMentira::sempre(200, r#"{"success":false,"result":null}"#).await;
        let relay = relay_em(&pasta(), "http://127.0.0.1:9", &contas.url);
        assert_eq!(
            relay.criar_sfu(CONTA, TOKEN).await,
            Err(RecusaDaNuvem::RespostaEstranha)
        );
        let contas = ApiDeMentira::sempre(500, "{}").await;
        let relay = relay_em(&pasta(), "http://127.0.0.1:9", &contas.url);
        assert!(matches!(
            relay.criar_sfu(CONTA, TOKEN).await,
            Err(RecusaDaNuvem::SemResposta(_))
        ));
        assert!(!relay.estado_da_nuvem().configurado);
    }

    #[tokio::test]
    async fn a_conta_e_o_token_sao_conferidos_antes_da_rede() {
        let contas = ApiDeMentira::sempre(200, &resposta_de_criar()).await;
        let relay = relay_em(&pasta(), "http://127.0.0.1:9", &contas.url);
        assert_eq!(
            relay.criar_sfu(" ", TOKEN).await,
            Err(RecusaDaNuvem::ContaVazia)
        );
        assert_eq!(
            relay.criar_sfu("a/b", TOKEN).await,
            Err(RecusaDaNuvem::ContaInvalida)
        );
        assert_eq!(
            relay.criar_sfu(&"a".repeat(33), TOKEN).await,
            Err(RecusaDaNuvem::ContaInvalida)
        );
        assert_eq!(
            relay.criar_sfu(CONTA, "").await,
            Err(RecusaDaNuvem::TokenVazio)
        );
        assert_eq!(
            relay.criar_sfu(CONTA, "a b").await,
            Err(RecusaDaNuvem::TokenInvalido)
        );
        assert!(contas.pedidos().is_empty());
    }

    #[test]
    fn o_aceite_da_nuvem_e_outro_que_o_do_relay() {
        let dir = pasta();
        let relay = so_disco(&dir);
        relay.aceitar(true).unwrap();
        assert!(!relay.estado_da_nuvem().aceito);
        relay.aceitar_nuvem(true).unwrap();
        assert!(relay.estado_da_nuvem().aceito);
        relay.aceitar(false).unwrap();
        assert!(so_disco(&dir).estado_da_nuvem().aceito);
        relay.aceitar_nuvem(false).unwrap();
        assert!(!relay.estado_da_nuvem().aceito);
    }

    #[test]
    fn um_aceite_da_nuvem_de_texto_antigo_nao_vale() {
        let dir = pasta();
        std::fs::write(dir.join("relay-cloudflare"), br#"{"aceite_nuvem":0}"#).unwrap();
        assert!(!so_disco(&dir).estado_da_nuvem().aceito);
        assert_eq!(VERSAO_DO_ACEITE_DA_NUVEM, 1);
    }

    #[tokio::test]
    async fn o_cliente_so_sai_com_credencial_e_aceite() {
        let sfu = ApiDeMentira::sempre(201, r#"{"sessionId":"abc"}"#).await;
        let relay = relay_em(&pasta(), &sfu.url, "http://127.0.0.1:9");
        assert_eq!(relay.cliente_do_sfu().err(), Some(SemNuvem::SemCredencial));
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        assert_eq!(relay.cliente_do_sfu().err(), Some(SemNuvem::SemAceite));
        relay.aceitar_nuvem(true).unwrap();
        relay.cliente_do_sfu().unwrap().testar().await.unwrap();
        let pedido = &sfu.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1")
        );
        assert_eq!(
            pedido.autorizacao.as_deref(),
            Some(format!("Bearer {SEGREDO}").as_str())
        );
    }

    #[test]
    fn cada_recusa_tem_um_codigo_estavel() {
        let codigos: Vec<&str> = [
            RecusaDaNuvem::AppVazio,
            RecusaDaNuvem::AppInvalido,
            RecusaDaNuvem::SegredoVazio,
            RecusaDaNuvem::SegredoInvalido,
            RecusaDaNuvem::ContaVazia,
            RecusaDaNuvem::ContaInvalida,
            RecusaDaNuvem::TokenVazio,
            RecusaDaNuvem::TokenInvalido,
            RecusaDaNuvem::TokenRecusado,
            RecusaDaNuvem::SemResposta(String::new()),
            RecusaDaNuvem::RespostaEstranha,
            RecusaDaNuvem::Disco(String::new()),
        ]
        .iter()
        .map(RecusaDaNuvem::codigo)
        .collect();
        assert_eq!(
            codigos,
            [
                "app_vazio",
                "app_invalido",
                "segredo_vazio",
                "segredo_invalido",
                "conta_vazia",
                "conta_invalida",
                "token_vazio",
                "token_invalido",
                "token_recusado",
                "sem_resposta",
                "resposta_estranha",
                "disco",
            ]
        );
        let motivos: Vec<&str> = [
            SemNuvem::SemCredencial,
            SemNuvem::SemAceite,
            SemNuvem::NaCota { usados: 0, teto: 0 },
        ]
        .iter()
        .map(SemNuvem::codigo)
        .collect();
        assert_eq!(motivos, ["sem_credencial", "sem_aceite", "na_cota"]);
    }
}
