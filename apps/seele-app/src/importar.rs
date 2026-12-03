//! **O importador, do lado do app** (ADR 0077): a guarda do token, o aceite, o
//! estado por chave e o `buscar` preso às `origens` do manifesto.
//!
//! Os comandos Tauri (`importar_*`) moram em `main.rs`, porque é lá que o guarda
//! do frontend lê os parâmetros; o corpo de cada um está aqui, sem `AppHandle`
//! nem `State`, para ter teste.
//!
//! # O token nunca sai daqui
//!
//! A chave do robô entra por `importar_chave_guardar` (a janela do produto, e
//! nunca o MOD), vai a um arquivo 0600 em `<config>/importar/<mod>/<nome>.chave`,
//! e só sai dele como o cabeçalho `Authorization` de um pedido a uma das
//! `origens`. O tipo [`Chave`] não tem `Display`, e o `Debug` dele não mostra o
//! valor: um `tracing` descuidado, um `{:?}` num erro, não o vaza. O MOD recebe
//! o corpo e os cabeçalhos de taxa da resposta, e mais nada.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// O prazo de uma busca, do primeiro byte ao último.
pub(crate) const PRAZO_DA_BUSCA: Duration = Duration::from_secs(30);

/// **O corpo que chega ao MOD**, em bytes: 192 KiB. A fila de entrada do
/// executor tem 256 KiB, e a resposta inteira (com o JSON em volta) tem de
/// caber nela; acima disto é `grande-demais`, e o MOD pede a página menor.
pub(crate) const TETO_DO_CORPO_AO_MOD: usize = 192 * 1024;

/// O teto de uma figura baixada antes da regra do ícone (que é de 8 KiB).
pub(crate) const TETO_DA_FIGURA_BAIXADA: usize = 256 * 1024;

/// **O teto de um anexo que o app baixa**, quando não sabe o do servidor:
/// 100 MiB, o maior teto de anexo que um servidor SEELE aceita configurar. O do
/// servidor, se menor, recusa no fluxo (`anexo-grande`), antes do primeiro byte.
pub(crate) const TETO_DO_ANEXO_BAIXADO: u64 = 100 * 1024 * 1024;

/// O teto do texto de uma chave do estado.
pub(crate) const TETO_DO_ESTADO: usize = 8 * 1024;

/// Quantas chaves de estado um MOD tem por servidor.
pub(crate) const MAX_CHAVES_DE_ESTADO: usize = 4096;

/// O teto do valor de uma chave de robô. Um token do Discord tem ~72 bytes;
/// isto é folga, e não um convite.
pub(crate) const TETO_DO_VALOR_DA_CHAVE: usize = 512;

/// Os esquemas de `Authorization` aceitos.
pub(crate) const ESQUEMAS: [&str; 2] = ["Bot", "Bearer"];

/// **A chave do robô**, com o `Debug` escondido e sem `Display`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Chave(String);

impl std::fmt::Debug for Chave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Chave(«escondida»)")
    }
}

impl Chave {
    /// Uma chave aceita: não vazia, até [`TETO_DO_VALOR_DA_CHAVE`], só
    /// caracteres visíveis de ASCII (um token não tem espaço nem quebra, e uma
    /// quebra no cabeçalho seria injeção).
    pub(crate) fn nova(valor: String) -> Result<Self, &'static str> {
        let valida = !valor.is_empty()
            && valor.len() <= TETO_DO_VALOR_DA_CHAVE
            && valor.bytes().all(|b| b.is_ascii_graphic());
        if valida {
            Ok(Self(valor))
        } else {
            Err("valor-invalido")
        }
    }

    fn cabecalho(&self, esquema: &str) -> String {
        format!("{esquema} {}", self.0)
    }
}

impl Drop for Chave {
    fn drop(&mut self) {
        // Apaga os bytes antes de devolver a memória: não é garantia contra
        // quem lê a memória do processo, mas tira a chave das sobras óbvias.
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

/// Um nome de chave (`[a-z0-9-]`, de 1 a `teto`).
fn nome_valido(nome: &str, teto: usize) -> bool {
    (1..=teto).contains(&nome.len())
        && nome
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A pasta do importador de um MOD: `<config>/importar/<autor_nome>`. O id já
/// foi conferido pelo manifesto (`autor/nome`); a barra vira `_`, e qualquer
/// outra coisa que não seja `[a-z0-9._-]` é recusada.
pub(crate) fn pasta_do_mod(config: &Path, mod_id: &str) -> Result<PathBuf, &'static str> {
    let limpo = mod_id.replace('/', "_");
    let bom = !limpo.is_empty()
        && !limpo.starts_with('.')
        && limpo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !bom {
        return Err("valor-invalido");
    }
    Ok(config.join("importar").join(limpo))
}

/// O nome curto e estável de um servidor no disco: os 16 primeiros
/// hexadecimais do SHA-256 da impressão do certificado dele.
pub(crate) fn nome_do_servidor(impressao: &str) -> String {
    seele_ffi::importacao::nome_do_servidor(impressao)
}

/// Cria a pasta (0700 no Unix).
fn criar_pasta(pasta: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(pasta, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Grava de uma vez (num parcial ao lado, renomeado), 0600 no Unix.
fn gravar_privado(destino: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut parcial = destino.as_os_str().to_owned();
    parcial.push(".parcial");
    let parcial = PathBuf::from(parcial);
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opcoes.mode(0o600);
    }
    let gravado = opcoes
        .open(&parcial)
        .and_then(|mut arquivo| {
            arquivo.write_all(bytes)?;
            arquivo.sync_all()
        })
        .and_then(|()| std::fs::rename(&parcial, destino));
    if gravado.is_err() {
        let _ = std::fs::remove_file(&parcial);
    }
    gravado
}

// ---- a chave do robô ----

fn arquivo_da_chave(pasta: &Path, nome: &str) -> Result<PathBuf, &'static str> {
    if !nome_valido(nome, 32) {
        return Err("valor-invalido");
    }
    Ok(pasta.join(format!("{nome}.chave")))
}

/// Guarda a chave `nome` do MOD, 0600.
pub(crate) fn guardar_chave(pasta: &Path, nome: &str, chave: &Chave) -> Result<(), &'static str> {
    let arquivo = arquivo_da_chave(pasta, nome)?;
    criar_pasta(pasta).map_err(|_| "falhou")?;
    gravar_privado(&arquivo, chave.0.as_bytes()).map_err(|_| "falhou")
}

/// Se a chave `nome` está guardada.
pub(crate) fn tem_chave(pasta: &Path, nome: &str) -> Result<bool, &'static str> {
    Ok(arquivo_da_chave(pasta, nome)?.is_file())
}

/// Esquece a chave `nome` (não estar lá não é erro).
pub(crate) fn esquecer_chave(pasta: &Path, nome: &str) -> Result<(), &'static str> {
    match std::fs::remove_file(arquivo_da_chave(pasta, nome)?) {
        Ok(()) => Ok(()),
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("falhou"),
    }
}

/// Lê a chave `nome`: `sem-chave` quando não está guardada.
pub(crate) fn ler_chave(pasta: &Path, nome: &str) -> Result<Chave, &'static str> {
    let bytes = std::fs::read(arquivo_da_chave(pasta, nome)?).map_err(|_| "sem-chave")?;
    let texto = String::from_utf8(bytes).map_err(|_| "sem-chave")?;
    Chave::nova(texto).map_err(|_| "sem-chave")
}

// ---- o aceite ----

fn arquivo_do_aceite(pasta: &Path, servidor: &str, hash: &str) -> Result<PathBuf, &'static str> {
    let hash_bom = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
    if !hash_bom || !nome_valido(servidor, 64) {
        return Err("valor-invalido");
    }
    Ok(pasta
        .join("aceites")
        .join(format!("{servidor}-{}", hash.get(..16).unwrap_or(hash))))
}

/// Se o aceite deste pacote (`hash`) neste servidor está guardado.
pub(crate) fn aceito(pasta: &Path, servidor: &str, hash: &str) -> bool {
    arquivo_do_aceite(pasta, servidor, hash)
        .ok()
        .and_then(|arquivo| std::fs::read_to_string(arquivo).ok())
        .is_some_and(|texto| texto.trim() == hash)
}

/// Grava (`true`) ou apaga (`false`) o aceite. Devolve o estado guardado.
pub(crate) fn decidir_aceite(
    pasta: &Path,
    servidor: &str,
    hash: &str,
    aceito_agora: bool,
) -> Result<bool, &'static str> {
    let arquivo = arquivo_do_aceite(pasta, servidor, hash)?;
    if aceito_agora {
        let dentro = arquivo.parent().ok_or("falhou")?;
        criar_pasta(dentro).map_err(|_| "falhou")?;
        gravar_privado(&arquivo, hash.as_bytes()).map_err(|_| "falhou")?;
    } else {
        match std::fs::remove_file(&arquivo) {
            Ok(()) => {}
            Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("falhou"),
        }
    }
    Ok(aceito(pasta, servidor, hash))
}

// ---- o estado por chave ----

fn pasta_do_estado(pasta: &Path, servidor: &str) -> Result<PathBuf, &'static str> {
    if !nome_valido(servidor, 64) {
        return Err("valor-invalido");
    }
    Ok(pasta.join("estado").join(servidor))
}

/// Lê a chave de estado (`None` se nunca foi gravada).
pub(crate) fn ler_estado(
    pasta: &Path,
    servidor: &str,
    chave: &str,
) -> Result<Option<String>, &'static str> {
    if !nome_valido(chave, 64) {
        return Err("valor-invalido");
    }
    let arquivo = pasta_do_estado(pasta, servidor)?.join(format!("{chave}.txt"));
    match std::fs::read_to_string(arquivo) {
        Ok(texto) => Ok(Some(texto)),
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("falhou"),
    }
}

/// Grava a chave de estado: até [`TETO_DO_ESTADO`] bytes, até
/// [`MAX_CHAVES_DE_ESTADO`] chaves por MOD e servidor.
pub(crate) fn gravar_estado(
    pasta: &Path,
    servidor: &str,
    chave: &str,
    texto: &str,
) -> Result<(), &'static str> {
    if !nome_valido(chave, 64) {
        return Err("valor-invalido");
    }
    if texto.len() > TETO_DO_ESTADO {
        return Err("grande-demais");
    }
    let dentro = pasta_do_estado(pasta, servidor)?;
    let arquivo = dentro.join(format!("{chave}.txt"));
    if !arquivo.is_file() {
        let quantas = std::fs::read_dir(&dentro)
            .map(|lista| {
                lista
                    .filter_map(Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
                    .count()
            })
            .unwrap_or(0);
        if quantas >= MAX_CHAVES_DE_ESTADO {
            return Err("grande-demais");
        }
    }
    criar_pasta(&dentro).map_err(|_| "falhou")?;
    gravar_privado(&arquivo, texto.as_bytes()).map_err(|_| "falhou")
}

// ---- buscar ----

/// **Por onde o importador pode buscar**: só `https`, só os hosts das origens
/// do manifesto, e o redirecionamento preso a elas.
#[derive(Debug, Clone)]
pub(crate) struct Politica {
    origens: Vec<String>,
    /// Só nos testes: `http://127.0.0.1` passa, para o falso Discord. Não há
    /// como ligar isto fora de `cfg(test)`.
    http_local: bool,
}

impl Politica {
    /// A política das origens de um manifesto.
    pub(crate) fn das_origens(origens: Vec<String>) -> Self {
        Self {
            origens,
            http_local: false,
        }
    }

    /// A de um teste contra um servidor local em `http://127.0.0.1`.
    #[cfg(test)]
    pub(crate) fn de_teste(origens: Vec<String>) -> Self {
        Self {
            origens,
            http_local: true,
        }
    }

    /// Se este endereço pode ser buscado.
    pub(crate) fn permite(&self, url: &reqwest::Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        let esquema_bom = url.scheme() == "https"
            || (self.http_local && url.scheme() == "http" && host == "127.0.0.1");
        // Sem usuário e senha no endereço: eles virariam um segundo cabeçalho
        // de autorização que ninguém escolheu.
        let sem_credencial = url.username().is_empty() && url.password().is_none();
        esquema_bom && sem_credencial && self.origens.iter().any(|origem| origem == host)
    }

    fn cliente(&self) -> Result<reqwest::Client, &'static str> {
        let politica = self.clone();
        reqwest::Client::builder()
            .timeout(PRAZO_DA_BUSCA)
            .redirect(reqwest::redirect::Policy::custom(move |tentativa| {
                if tentativa.previous().len() >= 5 {
                    tentativa.error("redirecionamentos-demais")
                } else if politica.permite(tentativa.url()) {
                    tentativa.follow()
                } else {
                    tentativa.error("fora-das-origens")
                }
            }))
            .build()
            .map_err(|_| "rede")
    }
}

/// O que o MOD recebe de uma busca.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RespostaDaBusca {
    /// O status HTTP.
    pub(crate) status: u16,
    /// O corpo, como texto (UTF-8, com o que não for trocado por �).
    pub(crate) corpo: String,
    /// `retry-after`, em segundos.
    pub(crate) retry_after: Option<f64>,
    /// `x-ratelimit-remaining`.
    pub(crate) restantes: Option<u32>,
    /// `x-ratelimit-reset-after`, em segundos.
    pub(crate) reinicia_em: Option<f64>,
    /// Se o limite é o global (`x-ratelimit-global` ou o escopo global).
    pub(crate) global: bool,
}

fn cabecalho_f64(resposta: &reqwest::Response, nome: &str) -> Option<f64> {
    resposta
        .headers()
        .get(nome)?
        .to_str()
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

/// Lê o corpo até `teto` bytes; `grande-demais` acima dele.
async fn ler_ate(mut resposta: reqwest::Response, teto: usize) -> Result<Vec<u8>, &'static str> {
    if resposta.content_length().is_some_and(|n| n > teto as u64) {
        return Err("grande-demais");
    }
    let mut corpo = Vec::new();
    while let Some(pedaco) = resposta.chunk().await.map_err(|_| "rede")? {
        if corpo.len() + pedaco.len() > teto {
            return Err("grande-demais");
        }
        corpo.extend_from_slice(&pedaco);
    }
    Ok(corpo)
}

fn erro_da_rede(erro: &reqwest::Error) -> &'static str {
    if erro.is_redirect() {
        "fora-das-origens"
    } else {
        "rede"
    }
}

/// **Busca** `url` (GET), com `Authorization: <esquema> <chave>` quando há
/// chave, pela política das origens.
///
/// # Errors
///
/// `fora-das-origens`, `grande-demais`, `rede`, `valor-invalido`.
pub(crate) async fn buscar(
    politica: &Politica,
    url: &str,
    chave: Option<(&Chave, &str)>,
) -> Result<RespostaDaBusca, &'static str> {
    let url = reqwest::Url::parse(url).map_err(|_| "fora-das-origens")?;
    if !politica.permite(&url) {
        return Err("fora-das-origens");
    }
    let mut pedido = politica.cliente()?.get(url);
    if let Some((chave, esquema)) = chave {
        if !ESQUEMAS.contains(&esquema) {
            return Err("valor-invalido");
        }
        let mut valor = reqwest::header::HeaderValue::from_str(&chave.cabecalho(esquema))
            .map_err(|_| "valor-invalido")?;
        valor.set_sensitive(true);
        pedido = pedido.header(reqwest::header::AUTHORIZATION, valor);
    }
    let resposta = pedido.send().await.map_err(|e| erro_da_rede(&e))?;
    let status = resposta.status().as_u16();
    let retry_after = cabecalho_f64(&resposta, "retry-after");
    let restantes = cabecalho_f64(&resposta, "x-ratelimit-remaining")
        .and_then(|n| u32::try_from(n as u64).ok());
    let reinicia_em = cabecalho_f64(&resposta, "x-ratelimit-reset-after");
    let cabecalho = |nome: &str| {
        resposta
            .headers()
            .get(nome)
            .and_then(|v| v.to_str().ok())
            .map(str::to_ascii_lowercase)
    };
    let global = cabecalho("x-ratelimit-global").as_deref() == Some("true")
        || cabecalho("x-ratelimit-scope").as_deref() == Some("global");
    let corpo = ler_ate(resposta, TETO_DO_CORPO_AO_MOD).await?;
    Ok(RespostaDaBusca {
        status,
        corpo: String::from_utf8_lossy(&corpo).into_owned(),
        retry_after,
        restantes,
        reinicia_em,
        global,
    })
}

/// **Baixa** os bytes de `url` (sem chave: o CDN não pede), pela política das
/// origens, até `teto`. Um status que não é 2xx é `rede`.
///
/// # Errors
///
/// Como [`buscar`].
pub(crate) async fn baixar(
    politica: &Politica,
    url: &reqwest::Url,
    teto: usize,
) -> Result<Vec<u8>, &'static str> {
    if !politica.permite(url) {
        return Err("fora-das-origens");
    }
    let resposta = politica
        .cliente()?
        .get(url.clone())
        .send()
        .await
        .map_err(|e| erro_da_rede(&e))?;
    if !resposta.status().is_success() {
        return Err("rede");
    }
    ler_ate(resposta, teto).await
}

/// **A figura de uma pessoa**: baixa com `size=64` e, se não couber na regra
/// do ícone, com `size=32`. `None` quando nenhuma serve (a pessoa vai sem
/// figura, e o MOD ouve `figura: "sem"`).
pub(crate) async fn baixar_figura(politica: &Politica, url: &str) -> Option<Vec<u8>> {
    let base = reqwest::Url::parse(url).ok()?;
    for tamanho in ["64", "32"] {
        let mut url = base.clone();
        let outras: Vec<(String, String)> = base
            .query_pairs()
            .filter(|(k, _)| k != "size")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        url.query_pairs_mut()
            .clear()
            .extend_pairs(outras)
            .append_pair("size", tamanho);
        if let Ok(bytes) = baixar(politica, &url, TETO_DA_FIGURA_BAIXADA).await {
            if seele_ffi::importacao::figura_cabe(&bytes) {
                return Some(bytes);
            }
        }
    }
    None
}

/// As permissões do produto que o MOD nomeia (`"ReadChannel"`), como o fio as
/// leva. Um nome que o produto não tem é `valor-invalido`: o MOD mapeia, e o
/// produto não adivinha.
pub(crate) fn permissoes(
    nomes: &[String],
) -> Result<Vec<seele_ffi::cargos::Permissao>, &'static str> {
    nomes
        .iter()
        .map(|nome| {
            serde_json::from_value(serde_json::json!({ "Produto": nome }))
                .map_err(|_| "valor-invalido")
        })
        .collect()
}

/// Uma mensagem do passado, como o MOD a manda.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MensagemDoMod {
    pub(crate) origem: String,
    pub(crate) autor: u64,
    pub(crate) em_segundos: i64,
    pub(crate) corpo: String,
    #[serde(default)]
    pub(crate) cita: Option<String>,
}

impl MensagemDoMod {
    /// A mensagem como o fio a leva.
    pub(crate) fn no_fio(self) -> seele_ffi::importacao::MensagemHistorica {
        seele_ffi::importacao::MensagemHistorica {
            origem: self.origem,
            autor: seele_ffi::importacao::PersonId(self.autor),
            em_segundos: self.em_segundos,
            corpo: self.corpo,
            cita: self.cita,
        }
    }
}

#[cfg(test)]
#[path = "testes/importar_testes.rs"]
mod testes;
