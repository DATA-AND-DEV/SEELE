//! **Os MODs que o dono pede pelo painel** (SEELE 2.0.6): a ordem
//! `*-mod.ordem` da caixa `ordens-do-dono/` e o `seeled mods --json` que o
//! agente da frota lê para o painel mostrar.
//!
//! # A ordem
//!
//! O dono escolhe no painel (`get.seele.sh/painel`, Servidores no SEELE)
//! instalar ou remover um MOD do catálogo. O painel manda o **conjunto
//! inteiro** que quer ver ligado, assinado pela chave da identidade (a de
//! dono do servidor):
//!
//! ```text
//! {ligados: [{id, versao, hash}], base, chave_publica, desafio, assinatura}
//! ```
//!
//! - `ligados`: o mesmo [`ModDoConjunto`] do `DefinirConjuntoDeMods` do fio
//!   (protocolo 19): qual MOD, de que versão do catálogo e quais bytes. Uma
//!   versão vazia é «o servidor já tem estes bytes».
//! - `base`: a identidade do conjunto que o painel viu (`seeled mods`), ou
//!   vazia. Se o conjunto mudou desde então (pelo app, por exemplo), a ordem é
//!   recusada com `conjunto_mudou`, e o painel relê.
//! - a assinatura é a Ed25519 sobre a mensagem da conta
//!   `"SEELE-CONTA-v1\nmods-do-servidor\n" + desafio + "\n" + hex(sha256(corpo))`,
//!   com o corpo sendo os campos `[id do servidor, base, quantos, id₁,
//!   versão₁, hash₁, id₂, …]`, cada um seguido de `\n`. Nenhum campo tem
//!   quebra de linha (o protocolo recusa caractere de controle no id e na
//!   versão, e o hash é hex), e a contagem na frente fecha a lista.
//!
//! As contas a guardam (`mods_pendente`), o controlador confere que é do
//! titular (`seele_frota::mods_do_dono`) e a entrega como `Ordem::InstalarMod`;
//! o agente a deixa em `<pasta do servidor>/ordens-do-dono/<carimbo>-mod.ordem`.
//!
//! # Aplicar é o mesmo caminho do app
//!
//! Conferida a assinatura **aqui de novo** (a chave tem de ser a do
//! `--proprietario`, com o id **deste** servidor), a ordem vai por
//! [`crate::mods::a_distancia::definir_pelo_painel`]: o mesmo código do
//! `DefinirConjuntoDeMods`. O catálogo assinado de `mods.seele.sh`, conferido
//! contra a chave embutida; o hash pedido contra o publicado; os bytes contra
//! o hash; e só então o disco e o banco, numa transação. **Nada pela
//! metade**, e cada recusa com o motivo.
//!
//! # Uma ordem por vez, uma vez só
//!
//! As regras da aparência ([`super`]): só os `*-mod.ordem` são deste módulo; de
//! várias na caixa vale a mais nova; a assinatura de cada uma tratada fica
//! lembrada (as últimas [`super::ORDENS_LEMBRADAS`]), e a mesma de novo sai
//! sem tocar em nada. Torta, de outra chave ou com a assinatura que não bate,
//! é descartada com registro. A [`UltimaOrdemDeMods`] diz ao painel o
//! desfecho: `aplicada`, ou `recusada` com o motivo (e o MOD, quando é de um).
//!
//! Só uma recusa **não** encerra a ordem: `em_andamento`, outro pedido de
//! conjunto (pelo app) no meio. Essa fica na caixa e é tentada na próxima
//! volta.

use std::path::{Path, PathBuf};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use rusqlite::{params, OptionalExtension as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use seele_proto::conjunto_de_mods::{ModDoConjunto, RecusaDoConjunto};

use crate::persistence::Persistence;
use crate::server::Server;

/// O fim do nome dos arquivos deste módulo (o `tipo` `mod` do agente).
pub const SUFIXO_DOS_MODS: &str = "-mod.ordem";

/// A ação da mensagem da conta (a mesma de `seele_frota::mods_do_dono` e do
/// `pedirMods` do painel).
pub const ACAO: &str = "mods-do-servidor";

/// O maior arquivo de ordem de MODs lido. Doze MODs com id, versão e hash não
/// passam de uns poucos KiB.
pub const TETO_DO_ARQUIVO: u64 = 64 * 1024;

/// Onde mora a [`UltimaOrdemDeMods`], na tabela `configuracao`.
pub const CHAVE_DA_ULTIMA: &str = "ordem_de_mods_ultima";

/// Onde moram as assinaturas lembradas das ordens de MODs.
pub const CHAVE_DAS_VISTAS: &str = "ordens_de_mods_vistas";

/// Por que uma ordem de MODs foi descartada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    /// Não é JSON, falta campo, ou o conjunto não tem a forma do protocolo.
    Forma,
    /// A chave não é a do `--proprietario`.
    NaoEODono,
    /// A assinatura não bate com este servidor.
    Assinatura,
    /// O arquivo passa de [`TETO_DO_ARQUIVO`].
    GrandeDemais,
    /// Já foi tratada antes.
    Repetida,
    /// Uma mais nova chegou junto.
    Vencida,
    /// O caminho do conjunto recusou (o mesmo motivo que o app leria), e qual
    /// MOD, quando é de um.
    Conjunto(RecusaDoConjunto, String),
}

/// O código curto de uma recusa do conjunto, para o painel.
#[must_use]
pub fn codigo_do_conjunto(motivo: RecusaDoConjunto) -> &'static str {
    match motivo {
        RecusaDoConjunto::NaoEODono => "nao_e_o_dono",
        RecusaDoConjunto::SemMods => "sem_mods",
        RecusaDoConjunto::EmAndamento => "em_andamento",
        RecusaDoConjunto::ConjuntoMudou => "conjunto_mudou",
        RecusaDoConjunto::CatalogoForaDoAr => "catalogo_fora_do_ar",
        RecusaDoConjunto::CatalogoRecusado => "catalogo_recusado",
        RecusaDoConjunto::NaoEstaNoCatalogo => "nao_esta_no_catalogo",
        RecusaDoConjunto::Revogada => "revogada",
        RecusaDoConjunto::ConteudoDivergente => "conteudo_divergente",
        RecusaDoConjunto::NaoServe => "nao_serve",
        RecusaDoConjunto::NaoRodaNesteServidor => "nao_roda_neste_servidor",
        RecusaDoConjunto::NaoInstalou => "nao_instalou",
        RecusaDoConjunto::BancoNaoRespondeu => "banco_nao_respondeu",
    }
}

impl Recusa {
    /// O código curto, para o registro e para o painel.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::Forma => "forma",
            Self::NaoEODono => "nao_e_o_dono",
            Self::Assinatura => "assinatura",
            Self::GrandeDemais => "grande_demais",
            Self::Repetida => "repetida",
            Self::Vencida => "vencida",
            Self::Conjunto(motivo, _) => codigo_do_conjunto(*motivo),
        }
    }
}

impl std::fmt::Display for Recusa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forma => f.write_str("a ordem de MODs veio torta"),
            Self::NaoEODono => f.write_str("a ordem de MODs não é do dono deste servidor"),
            Self::Assinatura => {
                f.write_str("a assinatura da ordem de MODs não bate com este servidor")
            }
            Self::GrandeDemais => f.write_str("o arquivo da ordem de MODs passa do teto"),
            Self::Repetida => f.write_str("esta ordem de MODs já foi tratada"),
            Self::Vencida => f.write_str("uma ordem de MODs mais nova chegou junto"),
            Self::Conjunto(motivo, mod_id) if mod_id.is_empty() => {
                write!(
                    f,
                    "o conjunto foi recusado ({})",
                    codigo_do_conjunto(*motivo)
                )
            }
            Self::Conjunto(motivo, mod_id) => write!(
                f,
                "o conjunto foi recusado em {mod_id} ({})",
                codigo_do_conjunto(*motivo)
            ),
        }
    }
}

/// Uma ordem de MODs conferida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrdemDeMods {
    /// O conjunto pedido, na ordem em que veio.
    pub ligados: Vec<ModDoConjunto>,
    /// A identidade que o painel viu, ou vazia.
    pub base: String,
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

/// O conjunto da ordem, lido e conferido pela forma do protocolo
/// ([`seele_proto::conjunto_de_mods::conferir_pedido`]).
fn ligados_da_ordem(ordem: &Value) -> Result<Vec<ModDoConjunto>, Recusa> {
    let ligados: Vec<ModDoConjunto> = ordem
        .get("ligados")
        .cloned()
        .map(serde_json::from_value)
        .ok_or(Recusa::Forma)?
        .map_err(|_| Recusa::Forma)?;
    seele_proto::conjunto_de_mods::conferir_pedido(&ligados, texto(ordem, "base")?)
        .map_err(|_| Recusa::Forma)?;
    Ok(ligados)
}

/// A mensagem que o dono assinou, refeita dos campos da ordem: a mesma conta
/// de `seele_frota::mods_do_dono::mensagem` e do `pedirMods` do painel.
///
/// # Errors
///
/// [`Recusa::Forma`] se falta campo ou o conjunto não tem a forma.
pub fn mensagem(ordem: &Value, id: &str) -> Result<Vec<u8>, Recusa> {
    let ligados = ligados_da_ordem(ordem)?;
    let mut campos = vec![
        id.to_owned(),
        texto(ordem, "base")?.to_owned(),
        ligados.len().to_string(),
    ];
    for ligado in &ligados {
        campos.extend([
            ligado.id.clone(),
            ligado.versao.clone(),
            ligado.hash.clone(),
        ]);
    }
    let corpo: String = campos.iter().map(|c| format!("{c}\n")).collect();
    let desafio = texto(ordem, "desafio")?;
    Ok(format!(
        "{}\n{ACAO}\n{desafio}\n{}",
        super::ROTULO_DA_CONTA,
        hex(&Sha256::digest(corpo.as_bytes()))
    )
    .into_bytes())
}

/// **Confere a ordem** contra este servidor (`id`, o da frota) e o dono
/// (`proprietario`, a impressão da chave dele, 64 hex).
///
/// # Errors
///
/// A [`Recusa`].
pub fn conferir(
    texto_da_ordem: &[u8],
    id: &str,
    proprietario: &str,
) -> Result<OrdemDeMods, Recusa> {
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
    Ok(OrdemDeMods {
        ligados: ligados_da_ordem(&ordem)?,
        base: texto(&ordem, "base")?.to_owned(),
        assinatura_sha256: hex(&Sha256::digest(assinatura_texto.as_bytes())),
    })
}

/// **A última ordem de MODs tratada**, como o painel a lê pelo agente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimaOrdemDeMods {
    /// O SHA-256 (hex) do texto da assinatura.
    pub assinatura_sha256: String,
    /// `aplicada` ou `recusada`.
    pub resultado: String,
    /// O código da recusa ([`Recusa::codigo`]); `None` quando aplicada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// O MOD da recusa, quando ela é de um.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_id: Option<String>,
    /// Quando, em segundos UNIX.
    pub quando: u64,
}

fn ler_configuracao(persistence: &Persistence, chave: &str) -> anyhow::Result<Option<String>> {
    Ok(persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![chave],
            |linha| linha.get(0),
        )
        .optional()?)
}

fn gravar_configuracao(persistence: &Persistence, chave: &str, valor: &str) -> anyhow::Result<()> {
    persistence.connection().execute(
        "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![chave, valor],
    )?;
    Ok(())
}

/// A última ordem de MODs tratada, se houve. Uma linha ilegível é ausência.
///
/// # Errors
///
/// O banco.
pub fn ultima_ordem(persistence: &Persistence) -> anyhow::Result<Option<UltimaOrdemDeMods>> {
    Ok(ler_configuracao(persistence, CHAVE_DA_ULTIMA)?
        .and_then(|texto| serde_json::from_str(&texto).ok()))
}

fn vistas(persistence: &Persistence) -> anyhow::Result<Vec<String>> {
    Ok(ler_configuracao(persistence, CHAVE_DAS_VISTAS)?
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default())
}

/// Se a ordem de MODs desta assinatura já foi tratada.
///
/// # Errors
///
/// O banco.
pub fn ja_vista(persistence: &Persistence, assinatura_sha256: &str) -> anyhow::Result<bool> {
    Ok(vistas(persistence)?.iter().any(|v| v == assinatura_sha256))
}

/// Anota a ordem tratada: a [`UltimaOrdemDeMods`] e a assinatura entre as
/// lembradas.
///
/// # Errors
///
/// O banco.
pub fn anotar(persistence: &Persistence, ultima: &UltimaOrdemDeMods) -> anyhow::Result<()> {
    let mut lembradas = vistas(persistence)?;
    lembradas.retain(|v| v != &ultima.assinatura_sha256);
    lembradas.push(ultima.assinatura_sha256.clone());
    let excesso = lembradas.len().saturating_sub(super::ORDENS_LEMBRADAS);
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

/// O carimbo do nome `<carimbo>-mod.ordem`, se é um arquivo deste módulo.
fn carimbo_do_nome(nome: &str) -> Option<u128> {
    nome.strip_suffix(SUFIXO_DOS_MODS)?.parse().ok()
}

/// O que aconteceu com um arquivo de MODs da caixa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Desfecho {
    /// Aplicada: a identidade do conjunto que passou a valer.
    Aplicada(String),
    /// Descartada, com o motivo.
    Descartada(Recusa),
    /// Fica para a próxima volta (a leitura do arquivo falhou, ou outro
    /// pedido de conjunto estava em andamento).
    Adiada(String),
}

/// **Uma volta pela caixa**, só os `*-mod.ordem`: a mais nova vale, as outras
/// saem como vencidas. Devolve o desfecho de cada um, do mais velho ao mais
/// novo. Uma caixa que não existe é uma caixa vazia.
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
        Err(_) => return Vec::new(),
    };
    arquivos.sort();
    let mut desfechos = Vec::with_capacity(arquivos.len());
    let Some((_, mais_nova)) = arquivos.pop() else {
        return desfechos;
    };
    for (_, velha) in arquivos {
        tracing::info!(arquivo = %velha.display(), "ordem de MODs vencida por uma mais nova; descartada");
        let _ = std::fs::remove_file(&velha);
        desfechos.push((velha, Desfecho::Descartada(Recusa::Vencida)));
    }
    let desfecho = tratar_um(server, &mais_nova, id, proprietario).await;
    match &desfecho {
        Desfecho::Aplicada(identidade) => {
            tracing::info!(%identidade, "o conjunto de MODs pedido pelo dono no painel foi aplicado");
            let _ = std::fs::remove_file(&mais_nova);
        }
        Desfecho::Descartada(recusa) => {
            tracing::warn!(
                motivo = recusa.codigo(),
                "ordem de MODs descartada: {recusa}"
            );
            let _ = std::fs::remove_file(&mais_nova);
        }
        Desfecho::Adiada(porque) => {
            tracing::info!(%porque, "a ordem de MODs fica para a próxima volta");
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
        Err(erro) => return Desfecho::Adiada(erro.to_string()),
    };
    // Sem assinatura conferida, nada fica lembrado: a recusa não é de uma
    // ordem do dono.
    let ordem = match conferir(&bytes, id, proprietario) {
        Ok(ordem) => ordem,
        Err(recusa) => return Desfecho::Descartada(recusa),
    };
    let ja = {
        let db = server.persistence.lock().await;
        ja_vista(&db, &ordem.assinatura_sha256)
    };
    match ja {
        Ok(true) => return Desfecho::Descartada(Recusa::Repetida),
        Ok(false) => {}
        Err(erro) => return Desfecho::Adiada(erro.to_string()),
    }
    tracing::info!(
        mods = ordem.ligados.len(),
        "o dono pediu outro conjunto de MODs pelo painel"
    );
    let assinatura = ordem.assinatura_sha256.clone();
    let (desfecho, recusa) = match crate::mods::a_distancia::definir_pelo_painel(
        server,
        ordem.ligados,
        ordem.base,
    )
    .await
    {
        Ok(identidade) => (Desfecho::Aplicada(identidade), None),
        // Outro pedido no meio (o app do dono, por exemplo): não é uma
        // recusa desta ordem. Fica para a próxima volta.
        Err(recusa) if recusa.motivo == RecusaDoConjunto::EmAndamento => {
            return Desfecho::Adiada("outro pedido de conjunto em andamento".to_owned());
        }
        Err(recusa) => {
            let recusa = Recusa::Conjunto(recusa.motivo, recusa.mod_id);
            (Desfecho::Descartada(recusa.clone()), Some(recusa))
        }
    };
    let ultima = UltimaOrdemDeMods {
        assinatura_sha256: assinatura,
        resultado: if recusa.is_none() {
            "aplicada"
        } else {
            "recusada"
        }
        .to_owned(),
        motivo: recusa.as_ref().map(|r| r.codigo().to_owned()),
        mod_id: match &recusa {
            Some(Recusa::Conjunto(_, mod_id)) if !mod_id.is_empty() => Some(mod_id.clone()),
            _ => None,
        },
        quando: agora_unix(),
    };
    let anotado = {
        let db = server.persistence.lock().await;
        anotar(&db, &ultima)
    };
    if let Err(erro) = anotado {
        tracing::warn!(%erro, "a ordem de MODs não ficou anotada");
    }
    desfecho
}

// ---------------------------------------------------------------------------
// `seeled mods`
// ---------------------------------------------------------------------------

/// **O conjunto de MODs deste servidor**, como `seeled mods --json` o
/// imprime e o agente da frota o lê:
///
/// ```json
/// {"identidade": "<64 hex>",
///  "ligados": [{"id": "seele/estilo", "versao": "5.0.1", "hash": "<64 hex>"}],
///  "ultima_ordem": {"assinatura_sha256": "…", "resultado": "aplicada|recusada",
///                   "motivo": "…"?, "mod_id": "…"?, "quando": 1796000000} | null}
/// ```
///
/// A `identidade` é a do conjunto exigido (a mesma do anúncio): é a `base`
/// que o painel manda na ordem seguinte.
///
/// # Errors
///
/// O banco.
pub fn resumo_em_json(persistence: &Persistence) -> anyhow::Result<Value> {
    let conjunto = crate::mods::anuncio::conjunto_exigido(persistence)
        .map_err(|erro| anyhow::anyhow!("o conjunto de MODs não se leu: {erro:?}"))?;
    let ligados: Vec<Value> = crate::persistence::mods::enabled(persistence)?
        .into_iter()
        .map(|l| json!({"id": l.id, "versao": l.version, "hash": l.hash}))
        .collect();
    Ok(json!({
        "identidade": conjunto.identidade,
        "ligados": ligados,
        "ultima_ordem": ultima_ordem(persistence)?,
    }))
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
    use ed25519_dalek::{Signer as _, SigningKey};

    const ID: &str = "0123456789abcdef0123456789abcdef";

    /// A ordem como o painel a monta: a mensagem refeita aqui à mão, na
    /// ordem do `pedirMods` do `painel.ts`, sem a função de cima.
    pub(crate) fn ordem_do_painel(
        chave: &SigningKey,
        id: &str,
        ligados: &[(&str, &str, &str)],
    ) -> Value {
        let resumo = |s: &str| hex(&Sha256::digest(s.as_bytes()));
        let mut corpo = format!("{id}\n\n{}\n", ligados.len());
        for (mod_id, versao, hash) in ligados {
            corpo.push_str(&format!("{mod_id}\n{versao}\n{hash}\n"));
        }
        let desafio = "ZGVzYWZpby1kZS10ZXN0ZQ";
        let mensagem = format!(
            "SEELE-CONTA-v1\nmods-do-servidor\n{desafio}\n{}",
            resumo(&corpo)
        );
        json!({
            "ligados": ligados.iter().map(|(id, versao, hash)| json!({"id": id, "versao": versao, "hash": hash})).collect::<Vec<_>>(),
            "base": "",
            "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
            "desafio": desafio,
            "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
        })
    }

    fn impressao(chave: &SigningKey) -> String {
        seele_proto::transport::key_fingerprint(chave.verifying_key().as_bytes())
    }

    #[test]
    fn a_ordem_do_dono_passa_e_a_mexida_nao() {
        let dono = SigningKey::from_bytes(&[4; 32]);
        let outro = SigningKey::from_bytes(&[5; 32]);
        let hash = "a".repeat(64);
        let ordem = ordem_do_painel(&dono, ID, &[("seele/estilo", "5.0.1", &hash)]);
        let lida = conferir(ordem.to_string().as_bytes(), ID, &impressao(&dono)).unwrap();
        assert_eq!(
            lida.ligados,
            vec![ModDoConjunto {
                id: "seele/estilo".into(),
                versao: "5.0.1".into(),
                hash: hash.clone()
            }]
        );
        assert_eq!(lida.base, "");
        // O conjunto vazio (remover tudo) também é uma ordem.
        let vazia = ordem_do_painel(&dono, ID, &[]);
        assert!(
            conferir(vazia.to_string().as_bytes(), ID, &impressao(&dono))
                .unwrap()
                .ligados
                .is_empty()
        );
        // De outra chave.
        let alheia = ordem_do_painel(&outro, ID, &[]);
        assert_eq!(
            conferir(alheia.to_string().as_bytes(), ID, &impressao(&dono)),
            Err(Recusa::NaoEODono)
        );
        // De outro servidor.
        let de_outro = ordem_do_painel(&dono, &"f".repeat(32), &[]);
        assert_eq!(
            conferir(de_outro.to_string().as_bytes(), ID, &impressao(&dono)),
            Err(Recusa::Assinatura)
        );
        // Mexida: a versão, o hash, um MOD a mais, a base.
        for mexer in [
            |o: &mut Value| o["ligados"][0]["versao"] = json!("9.9.9"),
            |o: &mut Value| o["ligados"][0]["hash"] = json!("b".repeat(64)),
            |o: &mut Value| {
                o["ligados"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"id": "x/y", "versao": "1.0.0", "hash": "c".repeat(64)}));
            },
            |o: &mut Value| o["base"] = json!("d".repeat(64)),
        ] {
            let mut mexida = ordem.clone();
            mexer(&mut mexida);
            assert_eq!(
                conferir(mexida.to_string().as_bytes(), ID, &impressao(&dono)),
                Err(Recusa::Assinatura),
                "{mexida}"
            );
        }
        // Torta: o hash que não é hash, o mesmo MOD duas vezes, sem desafio.
        let torta = ordem_do_painel(&dono, ID, &[("seele/estilo", "5.0.1", "x")]);
        assert_eq!(
            conferir(torta.to_string().as_bytes(), ID, &impressao(&dono)),
            Err(Recusa::Forma)
        );
        let dobrada = ordem_do_painel(
            &dono,
            ID,
            &[("a/b", "1.0.0", &hash), ("a/b", "1.0.0", &hash)],
        );
        assert_eq!(
            conferir(dobrada.to_string().as_bytes(), ID, &impressao(&dono)),
            Err(Recusa::Forma)
        );
        let mut sem_desafio = ordem.clone();
        sem_desafio.as_object_mut().unwrap().remove("desafio");
        assert_eq!(
            conferir(sem_desafio.to_string().as_bytes(), ID, &impressao(&dono)),
            Err(Recusa::Forma)
        );
        assert_eq!(conferir(b"[]", ID, &impressao(&dono)), Err(Recusa::Forma));
    }

    #[test]
    fn so_os_arquivos_de_mods_sao_deste_modulo() {
        assert_eq!(carimbo_do_nome("17-mod.ordem"), Some(17));
        assert_eq!(carimbo_do_nome("17-aparencia.ordem"), None);
        assert_eq!(carimbo_do_nome("x-mod.ordem"), None);
        assert_eq!(carimbo_do_nome("17-mod.ordem.tmp"), None);
    }

    #[test]
    fn as_ordens_lembradas_param_no_teto() {
        let persistence = Persistence::open(&Location::Memory).unwrap();
        for n in 0..(super::super::ORDENS_LEMBRADAS + 3) {
            anotar(
                &persistence,
                &UltimaOrdemDeMods {
                    assinatura_sha256: format!("{n:064x}"),
                    resultado: "recusada".into(),
                    motivo: Some("revogada".into()),
                    mod_id: Some("a/b".into()),
                    quando: n as u64,
                },
            )
            .unwrap();
        }
        assert_eq!(
            vistas(&persistence).unwrap().len(),
            super::super::ORDENS_LEMBRADAS
        );
        assert!(!ja_vista(&persistence, &format!("{:064x}", 0)).unwrap());
        assert!(ja_vista(&persistence, &format!("{:064x}", 2)).is_ok_and(|v| !v));
        let ultima = ultima_ordem(&persistence).unwrap().unwrap();
        assert_eq!(ultima.mod_id.as_deref(), Some("a/b"));
        // As da aparência são outra lista: uma não esconde a outra.
        assert!(!super::super::ja_vista(&persistence, &ultima.assinatura_sha256).unwrap());
    }

    #[test]
    fn o_resumo_de_um_servidor_sem_mods() {
        let persistence = Persistence::open(&Location::Memory).unwrap();
        let resumo = resumo_em_json(&persistence).unwrap();
        assert_eq!(resumo["ligados"], json!([]));
        assert_eq!(resumo["ultima_ordem"], Value::Null);
        assert!(seele_proto::mods::e_hash_de_conteudo(
            resumo["identidade"].as_str().unwrap()
        ));
    }

    #[test]
    fn cada_recusa_do_conjunto_tem_codigo_proprio() {
        use RecusaDoConjunto as R;
        let todas = [
            R::NaoEODono,
            R::SemMods,
            R::EmAndamento,
            R::ConjuntoMudou,
            R::CatalogoForaDoAr,
            R::CatalogoRecusado,
            R::NaoEstaNoCatalogo,
            R::Revogada,
            R::ConteudoDivergente,
            R::NaoServe,
            R::NaoRodaNesteServidor,
            R::NaoInstalou,
            R::BancoNaoRespondeu,
        ];
        let codigos: std::collections::BTreeSet<_> =
            todas.iter().map(|m| codigo_do_conjunto(*m)).collect();
        assert_eq!(codigos.len(), todas.len());
    }
}
