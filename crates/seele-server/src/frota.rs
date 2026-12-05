//! **O `seeled` e a frota do SEELE**: a aparência que o dono manda pelo painel
//! (a caixa `ordens-do-dono/`) e a que o agente do host lê para o painel
//! mostrar (`seeled aparencia`). SEELE 2.0.5.
//!
//! # A caixa `ordens-do-dono/`
//!
//! O dono assina no painel (`get.seele.sh/painel`) uma ordem de aparência:
//!
//! ```text
//! {nome, descricao, imagem, banner, chave_publica, desafio, assinatura}
//! ```
//!
//! As contas a guardam, o controlador da frota confere que é do titular
//! (`seele_frota::aparencia`) e o agente a deixa em
//! `<pasta do servidor>/ordens-do-dono/<carimbo>-aparencia.ordem`. A pasta do
//! servidor é a do banco, e o nome dela é o identificador do servidor na
//! frota (32 hex): é ele que entra na mensagem assinada.
//!
//! [`vigiar_a_caixa`] relê a caixa a cada [`INTERVALO_DA_CAIXA`], **com o
//! servidor no ar**, e aplica a ordem **como se o dono tivesse mudado pelo
//! app**: grava, e difunde `ServerRenamed`, `ServerIconChanged`,
//! `ServerIconImageChanged` e `ServerBannerChanged`, então quem está
//! conectado vê na hora. As imagens passam pela mesma redução do app
//! (`seele_sessao::reducao`): o ícone PNG de até 8 KiB, a versão animada em
//! GIF quando a imagem anima, e o banner no teto da capa, com o GIF animado
//! preservado.
//!
//! **A conferência é refeita aqui**, e não confiada à frota: a chave da ordem
//! tem de ser a do `--proprietario` (a impressão dela) e a assinatura tem de
//! bater com este servidor. O controlador já confere o mesmo; a segunda
//! conferência é o que impede uma ordem de outro servidor, ou mexida no
//! caminho, de virar a aparência deste.
//!
//! # Uma ordem por vez, uma vez só
//!
//! - Só os arquivos `*-aparencia.ordem` são deste módulo; o resto da caixa
//!   fica como está.
//! - De várias na caixa, vale a mais nova (pelo carimbo do agente); as mais
//!   velhas saem sem ser aplicadas.
//! - A assinatura de cada ordem aplicada ou recusada fica guardada (as últimas
//!   [`ORDENS_LEMBRADAS`]): a mesma ordem de novo sai sem tocar em nada. É a
//!   idempotência, e também a recusa da mais velha que volta.
//! - Ordem inválida (torta, de outra chave, assinatura que não bate, imagem
//!   que não abre ou passa do teto) é **descartada com registro** (no journal
//!   e na [`UltimaOrdem`], que o painel lê) e nunca derruba o servidor.
//! - Campo ausente, `null` ou vazio **não mexe** naquele campo: o painel não
//!   tem como reenviar os bytes do ícone atual (só os resumos), e uma ordem
//!   que só troca o nome não pode apagar o ícone. Tirar o ícone ou o banner
//!   continua sendo pelo app **(escolha desta frente; ver o relatório)**.
//! - A `descricao` não tem campo no servidor: é lida, assinada e ignorada.
//!
//! # `seeled aparencia`
//!
//! O agente roda `seeled aparencia --json` com o servidor no ar (como o
//! `seeled tela-teto`) e recebe [`resumo_em_json`]: o nome, os hashes, tipos e
//! tamanhos do ícone, do ícone animado e do banner, e a [`UltimaOrdem`]. Com
//! `--imagem <sha256>`, os bytes de uma delas em base64 ([`imagem_em_json`]),
//! só se o hash é o de uma imagem **atual**: o subcomando não lê arquivo
//! qualquer da pasta.
//!
//! # Os MODs (2.0.6)
//!
//! A mesma caixa leva as ordens de MODs (`*-mod.ordem`): o conjunto que o
//! dono quer ligado, aplicado pelo mesmo código do `DefinirConjuntoDeMods`.
//! Ver [`mods`]; a vigia abaixo trata as duas a cada volta.

pub mod mods;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, Context as _, Result};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use rusqlite::{params, OptionalExtension as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use seele_proto::perfil::{ImagemDoPerfil, TipoDaImagem, TETO_DA_IMAGEM};

use crate::persistence::Persistence;
use crate::server::{Event, Server};

/// O nome da caixa, dentro da pasta do servidor.
pub const PASTA_DA_CAIXA: &str = "ordens-do-dono";

/// O fim do nome dos arquivos deste módulo.
pub const SUFIXO_DA_APARENCIA: &str = "-aparencia.ordem";

/// De quanto em quanto tempo a caixa é relida.
pub const INTERVALO_DA_CAIXA: Duration = Duration::from_secs(5);

/// O maior arquivo de ordem lido: duas imagens de 4 MiB em data URL (o teto
/// das contas, `CORPO_DA_APARENCIA`) e folga. Maior que isso é descartado sem
/// ser lido inteiro.
pub const TETO_DO_ARQUIVO: u64 = 12 * 1024 * 1024;

/// Quantas assinaturas de ordens já tratadas ficam lembradas.
pub const ORDENS_LEMBRADAS: usize = 64;

/// A ação da mensagem da conta (a mesma de `seele_frota::aparencia`).
pub const ACAO: &str = "aparencia-do-servidor";

/// O rótulo da mensagem da conta.
pub const ROTULO_DA_CONTA: &str = "SEELE-CONTA-v1";

/// Onde mora a [`UltimaOrdem`], na tabela `configuracao`.
pub const CHAVE_DA_ULTIMA: &str = "ordem_do_dono_ultima";

/// Onde moram as assinaturas lembradas (JSON, lista de hex).
pub const CHAVE_DAS_VISTAS: &str = "ordens_do_dono_vistas";

/// Por que uma ordem foi descartada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    /// Não é JSON, falta campo, ou um campo tem outro tipo.
    Forma,
    /// A chave não é a do `--proprietario`.
    NaoEODono,
    /// A assinatura não bate com este servidor.
    Assinatura,
    /// Uma imagem não é data URL, não abre, é de outro tipo ou passa do teto.
    Imagem(&'static str),
    /// O arquivo passa de [`TETO_DO_ARQUIVO`].
    GrandeDemais,
    /// Já foi tratada (aplicada ou recusada) antes.
    Repetida,
    /// Uma mais nova chegou junto.
    Vencida,
    /// Conferida e reduzida, mas a gravação falhou no meio (o banco, o
    /// disco): descartada também, para não tentar para sempre; o que já
    /// tinha sido gravado fica.
    Falhou,
}

impl Recusa {
    /// O código curto, para o registro e para o painel.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::Forma => "forma",
            Self::NaoEODono => "nao_e_o_dono",
            Self::Assinatura => "assinatura",
            Self::Imagem(campo) => match *campo {
                "banner" => "banner_invalido",
                _ => "imagem_invalida",
            },
            Self::GrandeDemais => "grande_demais",
            Self::Repetida => "repetida",
            Self::Vencida => "vencida",
            Self::Falhou => "falhou",
        }
    }
}

impl std::fmt::Display for Recusa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forma => f.write_str("a ordem de aparência veio torta"),
            Self::NaoEODono => f.write_str("a ordem não é do dono deste servidor"),
            Self::Assinatura => f.write_str("a assinatura da ordem não bate com este servidor"),
            Self::Imagem(campo) => write!(f, "o campo «{campo}» não é uma imagem que sirva"),
            Self::GrandeDemais => f.write_str("o arquivo da ordem passa do teto"),
            Self::Repetida => f.write_str("esta ordem já foi tratada"),
            Self::Vencida => f.write_str("uma ordem mais nova chegou junto"),
            Self::Falhou => f.write_str("a gravação da aparência falhou no meio"),
        }
    }
}

/// Uma ordem conferida: o que ela pede, com as imagens já decodificadas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrdemConferida {
    /// O nome novo, se veio um que não é branco.
    pub nome: Option<String>,
    /// Os bytes da imagem (o ícone), se veio.
    pub imagem: Option<Vec<u8>>,
    /// Os bytes do banner, se veio.
    pub banner: Option<Vec<u8>>,
    /// O SHA-256 (hex) do texto da assinatura: o que identifica a ordem.
    pub assinatura_sha256: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn texto<'v>(ordem: &'v Value, campo: &str) -> Result<&'v str, Recusa> {
    ordem
        .get(campo)
        .and_then(Value::as_str)
        .ok_or(Recusa::Forma)
}

/// O texto de um campo de imagem: `None` para ausente, `null` ou vazio.
fn campo_de_imagem<'v>(ordem: &'v Value, campo: &str) -> Result<Option<&'v str>, Recusa> {
    match ordem.get(campo) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(Recusa::Forma),
    }
}

/// A mensagem que o dono assinou, refeita dos campos da ordem: a mesma conta
/// de `seele_frota::aparencia::mensagem` (e do `mensagemAssinada` do painel).
///
/// # Errors
///
/// [`Recusa::Forma`] se falta campo.
pub fn mensagem(ordem: &Value, id: &str) -> Result<Vec<u8>, Recusa> {
    let resumo = |campo: &str| -> Result<String, Recusa> {
        Ok(campo_de_imagem(ordem, campo)?
            .map(|s| hex(&Sha256::digest(s.as_bytes())))
            .unwrap_or_default())
    };
    let campos = [
        id.to_owned(),
        texto(ordem, "nome")?.to_owned(),
        texto(ordem, "descricao")?.to_owned(),
        resumo("imagem")?,
        resumo("banner")?,
    ];
    let corpo: String = campos.iter().map(|c| format!("{c}\n")).collect();
    let desafio = texto(ordem, "desafio")?;
    Ok(format!(
        "{ROTULO_DA_CONTA}\n{ACAO}\n{desafio}\n{}",
        hex(&Sha256::digest(corpo.as_bytes()))
    )
    .into_bytes())
}

/// Os bytes de uma data URL `data:image/…;base64,…`, até o teto da imagem.
fn bytes_da_data_url(texto: &str, campo: &'static str) -> Result<Vec<u8>, Recusa> {
    let ruim = || Recusa::Imagem(campo);
    let resto = texto.strip_prefix("data:").ok_or_else(ruim)?;
    let (cabeca, dados) = resto.split_once(',').ok_or_else(ruim)?;
    if !cabeca.starts_with("image/") || !cabeca.ends_with(";base64") {
        return Err(ruim());
    }
    // O base64 cresce 4/3: um texto maior que isso já passa do teto.
    if dados.len() > TETO_DA_IMAGEM / 3 * 4 + 4 {
        return Err(ruim());
    }
    let bytes = STANDARD.decode(dados.trim()).map_err(|_| ruim())?;
    if bytes.is_empty()
        || bytes.len() > TETO_DA_IMAGEM
        || seele_proto::imagem::sniff(&bytes).is_none()
    {
        return Err(ruim());
    }
    Ok(bytes)
}

/// **Confere a ordem** contra este servidor (`id`, o da frota) e o dono
/// (`proprietario`, a impressão da chave dele, 64 hex), e decodifica as
/// imagens.
///
/// # Errors
///
/// A [`Recusa`].
pub fn conferir(
    texto_da_ordem: &[u8],
    id: &str,
    proprietario: &str,
) -> Result<OrdemConferida, Recusa> {
    let ordem: Value = serde_json::from_slice(texto_da_ordem).map_err(|_| Recusa::Forma)?;
    if !ordem.is_object() {
        return Err(Recusa::Forma);
    }
    let chave: [u8; 32] = URL_SAFE_NO_PAD
        .decode(texto(&ordem, "chave_publica")?.trim_end_matches('='))
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Recusa::Forma)?;
    let assinatura_texto = texto(&ordem, "assinatura")?;
    let assinatura: [u8; 64] = URL_SAFE_NO_PAD
        .decode(assinatura_texto.trim_end_matches('='))
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Recusa::Forma)?;
    let mensagem = mensagem(&ordem, id)?;
    if !seele_proto::transport::key_fingerprint(&chave).eq_ignore_ascii_case(proprietario.trim()) {
        return Err(Recusa::NaoEODono);
    }
    ed25519_dalek::VerifyingKey::from_bytes(&chave)
        .map_err(|_| Recusa::Assinatura)?
        .verify_strict(
            &mensagem,
            &ed25519_dalek::Signature::from_bytes(&assinatura),
        )
        .map_err(|_| Recusa::Assinatura)?;
    let nome = texto(&ordem, "nome")?.trim();
    Ok(OrdemConferida {
        nome: (!nome.is_empty()).then(|| nome.to_owned()),
        imagem: campo_de_imagem(&ordem, "imagem")?
            .map(|s| bytes_da_data_url(s, "imagem"))
            .transpose()?,
        banner: campo_de_imagem(&ordem, "banner")?
            .map(|s| bytes_da_data_url(s, "banner"))
            .transpose()?,
        assinatura_sha256: hex(&Sha256::digest(assinatura_texto.as_bytes())),
    })
}

/// O que se aplica, já reduzido pela escada do app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preparada {
    /// O nome novo.
    pub nome: Option<String>,
    /// O ícone PNG (até 8 KiB) e, se a imagem anima, a versão animada (GIF).
    pub icone: Option<(Vec<u8>, Option<Vec<u8>>)>,
    /// O banner.
    pub banner: Option<Vec<u8>>,
}

/// O recorte que é a imagem inteira (a `reducao` o apara às medidas).
const INTEIRA: seele_sessao::reducao::Recorte = seele_sessao::reducao::Recorte {
    x: 0,
    y: 0,
    largura: u32::MAX,
    altura: u32::MAX,
};

/// **Reduz as imagens da ordem como o app as reduz** (`seele_sessao::reducao`):
/// o ícone pela escada do PNG de 8 KiB (`icone_do_perfil`, o primeiro quadro
/// de uma animação), a versão animada pelo `icone_animado_recortado`, e o
/// banner pelo `banner_do_servidor_recortado`. Gasta CPU: chame fora do
/// executor assíncrono.
///
/// # Errors
///
/// [`Recusa::Imagem`] quando uma imagem não abre ou não cabe em degrau
/// nenhum.
pub fn preparar(ordem: &OrdemConferida) -> Result<Preparada, Recusa> {
    use seele_sessao::reducao;
    let icone = match &ordem.imagem {
        Some(bytes) => {
            let png = reducao::icone_do_perfil(bytes).ok_or(Recusa::Imagem("imagem"))?;
            seele_proto::control::check_server_icon(Some(&png))
                .map_err(|_| Recusa::Imagem("imagem"))?;
            let animado = reducao::icone_animado_recortado(bytes, INTEIRA)
                .map_err(|_| Recusa::Imagem("imagem"))?;
            Some((png, animado))
        }
        None => None,
    };
    let banner = match &ordem.banner {
        Some(bytes) => Some(
            reducao::banner_do_servidor_recortado(bytes, INTEIRA)
                .map_err(|_| Recusa::Imagem("banner"))?,
        ),
        None => None,
    };
    Ok(Preparada {
        nome: ordem.nome.clone(),
        icone,
        banner,
    })
}

/// **Aplica** como o app aplicaria: grava e difunde. Cada parte é
/// independente; a primeira que falha devolve o erro (as anteriores ficam).
///
/// # Errors
///
/// O banco, o disco ou a pasta de perfis.
pub async fn aplicar(server: &Server, preparada: Preparada) -> Result<()> {
    if let Some(nome) = preparada.nome {
        let feito = {
            let db = server.persistence.lock().await;
            let antes = crate::persistence::aparencia::nome(&db, "")?;
            crate::persistence::aparencia::definir_nome(&db, &nome).map(|n| (antes, n))
        };
        let (antes, nome) = feito?;
        if antes != nome {
            tracing::info!(%nome, "the server was renamed (owner's panel)");
            let _ = server.events.send(Event::ServerRenamed { name: nome });
        }
    }
    if let Some((png, animado)) = preparada.icone {
        crate::perfis::imagens::icone_do_painel(server, png, animado.as_deref()).await?;
    }
    if let Some(banner) = preparada.banner {
        crate::perfis::imagens::banner_do_painel(server, &banner).await?;
    }
    Ok(())
}

/// **A última ordem tratada**, como o painel a lê pelo agente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimaOrdem {
    /// O SHA-256 (hex) do texto da assinatura.
    pub assinatura_sha256: String,
    /// `aplicada` ou `recusada`.
    pub resultado: String,
    /// O código da recusa ([`Recusa::codigo`]); `None` quando aplicada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// Quando, em segundos UNIX.
    pub quando: u64,
}

fn ler_configuracao(persistence: &Persistence, chave: &str) -> Result<Option<String>> {
    Ok(persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![chave],
            |linha| linha.get(0),
        )
        .optional()?)
}

fn gravar_configuracao(persistence: &Persistence, chave: &str, valor: &str) -> Result<()> {
    persistence.connection().execute(
        "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![chave, valor],
    )?;
    Ok(())
}

/// A última ordem tratada, se houve. Uma linha ilegível é ausência.
///
/// # Errors
///
/// O banco.
pub fn ultima_ordem(persistence: &Persistence) -> Result<Option<UltimaOrdem>> {
    Ok(ler_configuracao(persistence, CHAVE_DA_ULTIMA)?
        .and_then(|texto| serde_json::from_str(&texto).ok()))
}

fn vistas(persistence: &Persistence) -> Result<Vec<String>> {
    Ok(ler_configuracao(persistence, CHAVE_DAS_VISTAS)?
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default())
}

/// Se a ordem desta assinatura já foi tratada.
///
/// # Errors
///
/// O banco.
pub fn ja_vista(persistence: &Persistence, assinatura_sha256: &str) -> Result<bool> {
    Ok(vistas(persistence)?.iter().any(|v| v == assinatura_sha256))
}

/// Anota a ordem tratada: a [`UltimaOrdem`] e a assinatura entre as
/// lembradas.
///
/// # Errors
///
/// O banco.
pub fn anotar(persistence: &Persistence, ultima: &UltimaOrdem) -> Result<()> {
    let mut lembradas = vistas(persistence)?;
    lembradas.retain(|v| v != &ultima.assinatura_sha256);
    lembradas.push(ultima.assinatura_sha256.clone());
    let excesso = lembradas.len().saturating_sub(ORDENS_LEMBRADAS);
    lembradas.drain(..excesso);
    gravar_configuracao(
        persistence,
        CHAVE_DAS_VISTAS,
        &serde_json::to_string(&lembradas)?,
    )?;
    gravar_configuracao(
        persistence,
        CHAVE_DA_ULTIMA,
        &serde_json::to_string(ultima)?,
    )
}

fn agora_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// O carimbo do nome `<carimbo>-aparencia.ordem`, se é um arquivo deste
/// módulo.
fn carimbo_do_nome(nome: &str) -> Option<u128> {
    nome.strip_suffix(SUFIXO_DA_APARENCIA)?.parse().ok()
}

/// O que aconteceu com um arquivo da caixa, para o registro e os testes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Desfecho {
    /// Aplicada.
    Aplicada,
    /// Descartada, com o motivo.
    Descartada(Recusa),
    /// A aplicação falhou (o banco ou o disco): o arquivo fica para a
    /// próxima volta.
    Falhou(String),
}

/// **Uma volta pela caixa**: trata os arquivos `*-aparencia.ordem` (a mais
/// nova vale, as outras saem), e devolve o desfecho de cada um, do mais velho
/// ao mais novo. Uma caixa que não existe é uma caixa vazia.
pub async fn processar_a_caixa(
    server: &Server,
    caixa: &Path,
    id: &str,
    proprietario: &str,
) -> Vec<(PathBuf, Desfecho)> {
    let mut arquivos: Vec<(u128, PathBuf)> = match std::fs::read_dir(caixa) {
        Ok(entradas) => entradas
            .filter_map(Result::ok)
            .filter_map(|e| {
                let nome = e.file_name();
                let carimbo = carimbo_do_nome(nome.to_str()?)?;
                Some((carimbo, e.path()))
            })
            .collect(),
        Err(erro) => {
            if erro.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(%erro, "a caixa ordens-do-dono não se leu");
            }
            return Vec::new();
        }
    };
    arquivos.sort();
    let mut desfechos = Vec::with_capacity(arquivos.len());
    let Some((_, mais_nova)) = arquivos.pop() else {
        return desfechos;
    };
    for (_, velha) in arquivos {
        tracing::info!(arquivo = %velha.display(), "ordem de aparência vencida por uma mais nova; descartada");
        let _ = std::fs::remove_file(&velha);
        desfechos.push((velha, Desfecho::Descartada(Recusa::Vencida)));
    }
    let desfecho = tratar_um(server, &mais_nova, id, proprietario).await;
    match &desfecho {
        Desfecho::Aplicada => {
            tracing::info!("a aparência pedida pelo dono no painel foi aplicada");
            let _ = std::fs::remove_file(&mais_nova);
        }
        Desfecho::Descartada(recusa) => {
            tracing::warn!(
                motivo = recusa.codigo(),
                "ordem de aparência descartada: {recusa}"
            );
            let _ = std::fs::remove_file(&mais_nova);
        }
        Desfecho::Falhou(erro) => {
            tracing::warn!(%erro, "a ordem de aparência não se aplicou; tento de novo na próxima volta");
        }
    }
    desfechos.push((mais_nova, desfecho));
    desfechos
}

async fn tratar_um(server: &Server, arquivo: &Path, id: &str, proprietario: &str) -> Desfecho {
    let tamanho = std::fs::metadata(arquivo)
        .map(|m| m.len())
        .unwrap_or(u64::MAX);
    if tamanho > TETO_DO_ARQUIVO {
        return Desfecho::Descartada(Recusa::GrandeDemais);
    }
    let bytes = match std::fs::read(arquivo) {
        Ok(bytes) => bytes,
        Err(erro) => return Desfecho::Falhou(erro.to_string()),
    };
    // A conferência e a redução gastam CPU (Ed25519, decodificar um GIF):
    // fora do executor.
    let id_a = id.to_owned();
    let dono = proprietario.to_owned();
    let preparo = tokio::task::spawn_blocking(move || {
        let conferida = conferir(&bytes, &id_a, &dono)?;
        let preparada = preparar(&conferida);
        Ok::<_, Recusa>((conferida.assinatura_sha256, preparada))
    })
    .await;
    let (assinatura, preparada) = match preparo {
        Ok(Ok(par)) => par,
        // Sem assinatura conferida, nada fica lembrado: a recusa não é de uma
        // ordem do dono.
        Ok(Err(recusa)) => return Desfecho::Descartada(recusa),
        Err(erro) => return Desfecho::Falhou(erro.to_string()),
    };
    let ja = {
        let db = server.persistence.lock().await;
        ja_vista(&db, &assinatura)
    };
    match ja {
        Ok(true) => return Desfecho::Descartada(Recusa::Repetida),
        Ok(false) => {}
        Err(erro) => return Desfecho::Falhou(erro.to_string()),
    }
    let (desfecho, motivo) = match preparada {
        Ok(preparada) => match aplicar(server, preparada).await {
            Ok(()) => (Desfecho::Aplicada, None),
            Err(erro) => {
                tracing::warn!(%erro, "a ordem de aparência falhou no meio");
                (
                    Desfecho::Descartada(Recusa::Falhou),
                    Some(Recusa::Falhou.codigo().to_owned()),
                )
            }
        },
        Err(recusa) => {
            let codigo = recusa.codigo().to_owned();
            (Desfecho::Descartada(recusa), Some(codigo))
        }
    };
    let ultima = UltimaOrdem {
        assinatura_sha256: assinatura,
        resultado: if motivo.is_none() {
            "aplicada"
        } else {
            "recusada"
        }
        .to_owned(),
        motivo,
        quando: agora_unix(),
    };
    let anotado = {
        let db = server.persistence.lock().await;
        anotar(&db, &ultima)
    };
    if let Err(erro) = anotado {
        tracing::warn!(%erro, "a ordem de aparência não ficou anotada");
    }
    desfecho
}

/// **A caixa deste servidor e o identificador dele na frota**, pelo caminho do
/// banco: `<…>/<id>/seele.db` → (`<…>/<id>/ordens-do-dono`, `<id>`). `None`
/// fora da frota (o nome da pasta não é um identificador de 32 hex).
#[must_use]
pub fn caixa_do_banco(banco: &Path) -> Option<(PathBuf, String)> {
    let pasta = banco.parent()?;
    let id = pasta.file_name()?.to_str()?;
    let e_id = id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    e_id.then(|| (pasta.join(PASTA_DA_CAIXA), id.to_owned()))
}

/// **Vigia a caixa** a cada [`INTERVALO_DA_CAIXA`], enquanto o servidor
/// existir (com `Weak`: a tarefa não o segura de pé). Chamado na subida de um
/// servidor com dono declarado e banco na pasta da frota.
pub fn vigiar_a_caixa(
    server: std::sync::Weak<Server>,
    caixa: PathBuf,
    id: String,
    proprietario: String,
) {
    tracing::info!(caixa = %caixa.display(), "lendo as ordens de aparência e de MODs do dono (frota)");
    tokio::spawn(async move {
        let mut relogio = tokio::time::interval(INTERVALO_DA_CAIXA);
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            relogio.tick().await;
            let Some(server) = server.upgrade() else {
                return;
            };
            let _ = processar_a_caixa(&server, &caixa, &id, &proprietario).await;
            let _ = mods::processar_a_caixa(&server, &caixa, &id, &proprietario).await;
        }
    });
}

// ---------------------------------------------------------------------------
// `seeled aparencia`
// ---------------------------------------------------------------------------

/// O tipo MIME de uma imagem.
#[must_use]
pub fn mime(tipo: TipoDaImagem) -> &'static str {
    match tipo {
        TipoDaImagem::Png => "image/png",
        TipoDaImagem::Jpeg => "image/jpeg",
        TipoDaImagem::Gif => "image/gif",
        TipoDaImagem::Webp => "image/webp",
    }
}

fn descricao(imagem: &ImagemDoPerfil) -> Value {
    json!({
        "sha256": hex(&imagem.hash),
        "tipo": mime(imagem.tipo),
        "bytes": imagem.bytes,
    })
}

/// **O resumo da aparência**, sem bytes: o que `seeled aparencia --json`
/// imprime e o agente da frota lê.
///
/// ```json
/// {"nome": "Casa da Ana",
///  "icone": {"sha256": "…", "tipo": "image/png", "bytes": 4210} | null,
///  "icone_animado": {"sha256": "…", "tipo": "image/gif", "bytes": 220000} | null,
///  "banner": {"sha256": "…", "tipo": "image/gif", "bytes": 1800000} | null,
///  "ultima_ordem": {"assinatura_sha256": "…", "resultado": "aplicada",
///                   "motivo": "…"?, "quando": 1796000000} | null}
/// ```
///
/// `nome_padrao` é o do arranque (`Casa` no `seeled`). O ícone animado é o que
/// **vale** (o do PNG guardado).
///
/// # Errors
///
/// O banco.
pub fn resumo_em_json(persistence: &Persistence, nome_padrao: &str) -> Result<Value> {
    use crate::persistence::aparencia;
    let icone = aparencia::icone(persistence)?.map(|png| {
        json!({
            "sha256": hex(&aparencia::hash_do_png(&png)),
            "tipo": "image/png",
            "bytes": png.len(),
        })
    });
    Ok(json!({
        "nome": aparencia::nome(persistence, nome_padrao)?,
        "icone": icone,
        "icone_animado": aparencia::icone_animado(persistence)?.as_ref().map(descricao),
        "banner": aparencia::banner(persistence)?.as_ref().map(descricao),
        "ultima_ordem": ultima_ordem(persistence)?,
    }))
}

/// **Os bytes de uma imagem atual**, pelo hash: `{"sha256", "tipo",
/// "base64"}`. O ícone PNG vem do banco; o ícone animado e o banner, de
/// `perfis/`, conferidos contra o tamanho e o hash. `None` se o hash não é o
/// de nenhuma imagem atual.
///
/// # Errors
///
/// O hash não é hex de 64, o banco, ou o arquivo sumiu ou mudou.
pub fn imagem_em_json(
    persistence: &Persistence,
    perfis: &Path,
    sha256: &str,
) -> Result<Option<Value>> {
    use crate::persistence::aparencia;
    let pedido = sha256.trim().to_ascii_lowercase();
    anyhow::ensure!(
        pedido.len() == 64 && pedido.bytes().all(|b| b.is_ascii_hexdigit()),
        "o hash pedido não é um SHA-256 em hex"
    );
    if let Some(png) = aparencia::icone(persistence)? {
        if hex(&aparencia::hash_do_png(&png)) == pedido {
            return Ok(Some(json!({
                "sha256": pedido,
                "tipo": "image/png",
                "base64": STANDARD.encode(&png),
            })));
        }
    }
    let candidatas = [
        aparencia::icone_animado(persistence)?,
        aparencia::banner(persistence)?,
    ];
    let Some(imagem) = candidatas
        .into_iter()
        .flatten()
        .find(|imagem| hex(&imagem.hash) == pedido)
    else {
        return Ok(None);
    };
    let bytes = std::fs::read(perfis.join(&pedido))
        .with_context(|| format!("a imagem {pedido} não está em perfis/"))?;
    if bytes.len() != imagem.bytes as usize || hex(&Sha256::digest(&bytes)) != pedido {
        return Err(anyhow!(
            "o arquivo da imagem {pedido} não é o que o banco diz"
        ));
    }
    Ok(Some(json!({
        "sha256": pedido,
        "tipo": mime(imagem.tipo),
        "base64": STANDARD.encode(&bytes),
    })))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "um teste que trata o caso impossível deixa de ser uma afirmação sobre o código"
)]
mod testes {
    use super::*;
    use crate::persistence::Location;

    #[test]
    fn a_caixa_so_existe_na_pasta_da_frota() {
        let id = "0123456789abcdef0123456789abcdef";
        let banco = PathBuf::from(format!("/var/lib/seele-frota/servidores/{id}/seele.db"));
        let (caixa, lido) = caixa_do_banco(&banco).unwrap();
        assert_eq!(lido, id);
        assert_eq!(
            caixa,
            PathBuf::from(format!(
                "/var/lib/seele-frota/servidores/{id}/ordens-do-dono"
            ))
        );
        // Quem hospeda em casa (ou uma pasta com outro nome): sem caixa.
        assert_eq!(caixa_do_banco(Path::new("/home/ana/seele.db")), None);
        assert_eq!(caixa_do_banco(Path::new("seele.db")), None);
        let maiusculo = format!("/x/{}/seele.db", id.to_uppercase());
        assert_eq!(caixa_do_banco(Path::new(&maiusculo)), None);
        // Hex, mas do tamanho errado.
        for torto in [&id[..31], "abc", &format!("{id}0")] {
            assert_eq!(
                caixa_do_banco(Path::new(&format!("/x/{torto}/seele.db"))),
                None,
                "{torto}"
            );
        }
    }

    #[test]
    fn so_os_arquivos_de_aparencia_sao_deste_modulo() {
        assert_eq!(
            carimbo_do_nome("1796000000123456789-aparencia.ordem"),
            Some(1_796_000_000_123_456_789)
        );
        assert_eq!(carimbo_do_nome("1-mod.ordem"), None);
        assert_eq!(carimbo_do_nome("x-aparencia.ordem"), None);
        assert_eq!(carimbo_do_nome("-aparencia.ordem"), None);
        assert_eq!(carimbo_do_nome("1-aparencia.ordem.tmp"), None);
    }

    #[test]
    fn a_data_url_so_passa_imagem_de_verdade_dentro_do_teto() {
        // O começo de um PNG basta para o `sniff`.
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let url = format!("data:image/png;base64,{}", STANDARD.encode(png));
        assert_eq!(bytes_da_data_url(&url, "imagem").unwrap(), png.to_vec());
        for torta in [
            "image/png;base64,AAAA".to_owned(),
            "data:text/plain;base64,AAAA".to_owned(),
            "data:image/png,AAAA".to_owned(),
            "data:image/png;base64,@@@".to_owned(),
            format!(
                "data:image/png;base64,{}",
                STANDARD.encode(b"texto qualquer")
            ),
            format!(
                "data:image/png;base64,{}",
                "A".repeat(TETO_DA_IMAGEM / 3 * 4 + 8)
            ),
        ] {
            assert_eq!(
                bytes_da_data_url(&torta, "banner"),
                Err(Recusa::Imagem("banner")),
                "{torta:.60}"
            );
        }
    }

    #[test]
    fn as_ordens_lembradas_param_no_teto_e_a_ultima_fica() {
        let persistence = Persistence::open(&Location::Memory).unwrap();
        assert_eq!(ultima_ordem(&persistence).unwrap(), None);
        for n in 0..(ORDENS_LEMBRADAS + 5) {
            anotar(
                &persistence,
                &UltimaOrdem {
                    assinatura_sha256: format!("{n:064x}"),
                    resultado: "aplicada".into(),
                    motivo: None,
                    quando: n as u64,
                },
            )
            .unwrap();
        }
        assert_eq!(vistas(&persistence).unwrap().len(), ORDENS_LEMBRADAS);
        assert!(
            !ja_vista(&persistence, &format!("{:064x}", 0)).unwrap(),
            "a mais velha saiu"
        );
        assert!(ja_vista(&persistence, &format!("{:064x}", ORDENS_LEMBRADAS + 4)).unwrap());
        assert_eq!(
            ultima_ordem(&persistence).unwrap().unwrap().quando,
            (ORDENS_LEMBRADAS + 4) as u64
        );
        // Anotar de novo a mesma não duplica.
        let mesma = ultima_ordem(&persistence).unwrap().unwrap();
        anotar(&persistence, &mesma).unwrap();
        assert_eq!(vistas(&persistence).unwrap().len(), ORDENS_LEMBRADAS);
    }

    #[test]
    fn o_resumo_de_um_servidor_novo_e_so_o_nome() {
        let persistence = Persistence::open(&Location::Memory).unwrap();
        let resumo = resumo_em_json(&persistence, "Casa").unwrap();
        assert_eq!(
            resumo,
            json!({"nome": "Casa", "icone": null, "icone_animado": null, "banner": null, "ultima_ordem": null})
        );
    }
}
