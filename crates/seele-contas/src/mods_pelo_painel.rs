//! **Os MODs de cada servidor na VPS pelo painel** (2.0.6): o dono pede o
//! conjunto de MODs que quer ligado, e o painel mostra o que o servidor tem
//! de fato.
//!
//! - `POST /v1/servidores-na-vps/{id}/mods` (só o titular, com a sessão):
//!   `{ligados: [{id, versao, hash}], base, chave_publica, desafio,
//!   assinatura}`. O conjunto **inteiro** (instalar e remover são o mesmo
//!   pedido), na forma do protocolo: até [`TETO_DO_CONJUNTO`] MODs, o id até
//!   [`TETO_DO_ID`] sem controle, a versão até [`TETO_DA_VERSAO`] (vazia: «o
//!   servidor já tem estes bytes»), o hash em 64 hex, sem repetir; a `base`
//!   vazia ou 64 hex. A assinatura é a da **chave da sessão** (a identidade
//!   do titular, que é a de dono do servidor) sobre a ação
//!   [`ACAO`] e os campos `[id, base, quantos, id₁, versão₁, hash₁, …]`,
//!   com um desafio deste serviço, que é gasto (a mesma ordem não passa duas
//!   vezes). → 200 `{}`; 404 `nao_encontrado` (não é titular, apagado);
//!   403 `nao_e_o_dono` (a chave da ordem não é a da sessão),
//!   `desafio_invalido`, `assinatura_invalida`; 400 fora da forma. Fica em
//!   `mods_pendente`, e a frota a leva ao servidor.
//! - `PUT /interno/v1/servidores-na-vps/{id}/mods-atuais` (só a frota): o
//!   que o `seeled mods --json` diz, `{identidade, ligados, ultima_ordem}`.
//!   → 204; 404 se o servidor não existe ou foi apagado; 400 fora da forma.
//!   Quando `ultima_ordem.assinatura_sha256` é o SHA-256 do texto da
//!   `assinatura` da `mods_pendente`, a pendente sai: o servidor já a tratou.
//! - `GET /v1/servidores-na-vps` traz `mods_pendente` e `mods_atuais` (com
//!   `visto_em`) quando há.
//!
//! **O catálogo não é conferido aqui** (escolha desta frente): quem baixa é o
//! `seeled`, e ele confere o catálogo assinado de `mods.seele.sh` contra a
//! chave embutida, o hash pedido contra o publicado, e recusa com o motivo
//! (`conteudo_divergente`, `revogada`, `catalogo_fora_do_ar`…), que volta ao
//! painel em `mods_atuais.ultima_ordem`. Uma segunda conferência aqui pediria
//! a chave do catálogo e a busca dele ao serviço de contas, para dizer o mesmo
//! um passo antes, e com o risco de as duas discordarem.

use rusqlite::{params, OptionalExtension as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cripto;
use crate::http::{Pedido, Resposta};
use crate::rotas::{conferir_assinatura, interno, invalido, ler, ok, sessao, Saida};
use crate::servico::Servico;

/// A ação assinada (a mesma de `seele_frota::mods_do_dono` e do `seeled`).
pub(crate) const ACAO: &str = "mods-do-servidor";

/// Quantos MODs um conjunto leva (`MAX_MODS_NO_ANUNCIO` do protocolo).
pub(crate) const TETO_DO_CONJUNTO: usize = 12;

/// O maior id de MOD (`MAX_MOD_ID_LEN` do protocolo), em bytes.
pub(crate) const TETO_DO_ID: usize = 96;

/// A maior versão (`MAX_MOD_VERSION_LEN` do protocolo), em bytes.
pub(crate) const TETO_DA_VERSAO: usize = 32;

/// **A volta da 2.0.6**, para rodar à mão com o serviço parado, se for preciso
/// voltar o banco ao esquema da 2.0.5 e não só o binário (o binário da 2.0.5
/// ignora as colunas). Testada em `os_mods_pelo_painel_sobem_e_descem`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const VOLTA_DOS_MODS_PELO_PAINEL: &str =
    "ALTER TABLE servidores_na_vps DROP COLUMN mods_pendente;
ALTER TABLE servidores_na_vps DROP COLUMN mods_atuais;";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModDoConjunto {
    id: String,
    versao: String,
    hash: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrdemDeMods {
    ligados: Vec<ModDoConjunto>,
    base: String,
    chave_publica: String,
    desafio: String,
    assinatura: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UltimaOrdemDeMods {
    assinatura_sha256: String,
    resultado: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    motivo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mod_id: Option<String>,
    quando: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModsAtuais {
    identidade: String,
    #[serde(default)]
    ligados: Vec<ModDoConjunto>,
    #[serde(default)]
    ultima_ordem: Option<UltimaOrdemDeMods>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sem_controle(texto: &str) -> bool {
    !texto.chars().any(char::is_control)
}

/// O conjunto e a base têm a forma do protocolo
/// (`seele_proto::conjunto_de_mods::conferir_pedido`).
fn conjunto_valido(ligados: &[ModDoConjunto], base: &str) -> bool {
    let cada_um = ligados.iter().enumerate().all(|(posicao, m)| {
        !m.id.is_empty()
            && m.id.len() <= TETO_DO_ID
            && sem_controle(&m.id)
            && m.versao.len() <= TETO_DA_VERSAO
            && sem_controle(&m.versao)
            && crate::aparencia_real::e_sha256(&m.hash)
            && !ligados.iter().take(posicao).any(|antes| antes.id == m.id)
    });
    ligados.len() <= TETO_DO_CONJUNTO
        && cada_um
        && (base.is_empty() || crate::aparencia_real::e_sha256(base))
}

/// Os campos assinados: `[id, base, quantos, id₁, versão₁, hash₁, …]`.
fn campos<'a>(id: &'a str, ordem: &'a OrdemDeMods, quantos: &'a str) -> Vec<&'a str> {
    let mut campos = vec![id, ordem.base.as_str(), quantos];
    for m in &ordem.ligados {
        campos.extend([m.id.as_str(), m.versao.as_str(), m.hash.as_str()]);
    }
    campos
}

/// `POST /v1/servidores-na-vps/{id}/mods` → 200 `{}`.
pub(crate) fn pedir(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let ordem: OrdemDeMods = ler(pedido)?;
    if !conjunto_valido(&ordem.ligados, &ordem.base) {
        return Err(invalido());
    }
    // O titular antes da assinatura: de outra conta, 404, e o desafio fica.
    let existe = servico
        .banco()
        .query_row(
            "SELECT 1 FROM servidores_na_vps
             WHERE id = ?1 AND conta_titular = ?2 AND estado != 'apagado'",
            params![id, s.chave_publica],
            |_| Ok(()),
        )
        .optional()
        .map_err(interno)?;
    if existe.is_none() {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    let chave: [u8; 32] = cripto::de_b64_exato(&s.chave_publica, 32)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| Resposta::erro(403, "nao_e_o_dono"))?;
    let chave_da_ordem = cripto::de_b64_exato(&ordem.chave_publica, 32);
    if chave_da_ordem.as_deref() != Some(chave.as_slice()) {
        return Err(Resposta::erro(403, "nao_e_o_dono"));
    }
    let quantos = ordem.ligados.len().to_string();
    conferir_assinatura(
        servico,
        ACAO,
        &chave,
        &ordem.desafio,
        &ordem.assinatura,
        &campos(id, &ordem, &quantos),
    )?;
    let texto = serde_json::to_string(&ordem).map_err(interno)?;
    let mudou = servico
        .banco()
        .execute(
            "UPDATE servidores_na_vps SET mods_pendente = ?3, atualizado_em = ?4
             WHERE id = ?1 AND conta_titular = ?2 AND estado != 'apagado'",
            params![id, s.chave_publica, texto, servico.relogio.agora()],
        )
        .map_err(interno)?;
    if mudou == 0 {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    ok(json!({}))
}

fn codigo_valido(texto: &str) -> bool {
    (1..=32).contains(&texto.len())
        && texto
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// `PUT /interno/v1/servidores-na-vps/{id}/mods-atuais` → 204 ou 404.
pub(crate) fn gravar_mods_atuais(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    let m: ModsAtuais = ler(pedido)?;
    if !crate::aparencia_real::e_sha256(&m.identidade) || !conjunto_valido(&m.ligados, "") {
        return Err(invalido());
    }
    if let Some(u) = &m.ultima_ordem {
        let mod_ok = u
            .mod_id
            .as_deref()
            .is_none_or(|i| i.len() <= TETO_DO_ID && sem_controle(i));
        if !crate::aparencia_real::e_sha256(&u.assinatura_sha256)
            || !matches!(u.resultado.as_str(), "aplicada" | "recusada")
            || !u.motivo.as_deref().is_none_or(codigo_valido)
            || !mod_ok
        {
            return Err(invalido());
        }
    }
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let pendente: Option<Option<String>> = tx
        .query_row(
            "SELECT mods_pendente FROM servidores_na_vps WHERE id = ?1 AND estado != 'apagado'",
            params![id],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let Some(pendente) = pendente else {
        return Err(Resposta::erro(404, "nao_encontrado"));
    };
    // A pendente que o servidor já tratou sai.
    let tratada = m.ultima_ordem.as_ref().is_some_and(|u| {
        pendente
            .as_deref()
            .and_then(|texto| serde_json::from_str::<Value>(texto).ok())
            .and_then(|ordem| ordem.get("assinatura")?.as_str().map(str::to_owned))
            .is_some_and(|assinatura| {
                hex(&cripto::sha256(assinatura.as_bytes())) == u.assinatura_sha256
            })
    });
    let guardado = json!({
        "identidade": m.identidade,
        "ligados": m.ligados,
        "ultima_ordem": m.ultima_ordem,
        "visto_em": agora,
    });
    tx.execute(
        "UPDATE servidores_na_vps SET mods_atuais = ?2,
             mods_pendente = CASE WHEN ?3 THEN NULL ELSE mods_pendente END
         WHERE id = ?1",
        params![id, guardado.to_string(), tratada],
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    Ok(Resposta::vazia())
}

/// O JSON guardado (`mods_pendente`, `mods_atuais`), lido de volta.
pub(crate) fn em_json(texto: Option<String>) -> Option<Value> {
    texto.and_then(|texto| serde_json::from_str(&texto).ok())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn um(id: &str) -> ModDoConjunto {
        ModDoConjunto {
            id: id.into(),
            versao: "1.0.0".into(),
            hash: "a".repeat(64),
        }
    }

    #[test]
    fn a_forma_do_conjunto_e_a_do_protocolo() {
        assert!(conjunto_valido(&[], ""));
        assert!(conjunto_valido(&[um("seele/estilo")], &"b".repeat(64)));
        let mut sem_versao = um("a/b");
        sem_versao.versao.clear();
        assert!(conjunto_valido(&[sem_versao], ""));
        // Treze, repetido, id vazio ou com quebra, versão longa, hash torto, base torta.
        let treze: Vec<_> = (0..13).map(|n| um(&format!("a/{n}"))).collect();
        assert!(!conjunto_valido(&treze, ""));
        assert!(conjunto_valido(treze.get(..12).unwrap_or_default(), ""));
        assert!(!conjunto_valido(&[um("a/b"), um("a/b")], ""));
        assert!(!conjunto_valido(&[um("")], ""));
        assert!(!conjunto_valido(&[um("a/\nb")], ""));
        assert!(!conjunto_valido(&[um(&"x".repeat(TETO_DO_ID + 1))], ""));
        assert!(conjunto_valido(&[um(&"x".repeat(TETO_DO_ID))], ""));
        let mut longa = um("a/b");
        longa.versao = "1".repeat(TETO_DA_VERSAO + 1);
        assert!(!conjunto_valido(&[longa], ""));
        let mut torto = um("a/b");
        torto.hash = "A".repeat(64);
        assert!(!conjunto_valido(&[torto], ""));
        assert!(!conjunto_valido(&[], "x"));
    }

    #[test]
    fn os_campos_assinados_tem_a_contagem_na_frente() {
        let ordem = OrdemDeMods {
            ligados: vec![um("a/b"), um("c/d")],
            base: "e".repeat(64),
            chave_publica: String::new(),
            desafio: String::new(),
            assinatura: String::new(),
        };
        let base = "e".repeat(64);
        let hash = "a".repeat(64);
        assert_eq!(
            campos("srv", &ordem, "2"),
            vec![
                "srv",
                base.as_str(),
                "2",
                "a/b",
                "1.0.0",
                hash.as_str(),
                "c/d",
                "1.0.0",
                hash.as_str()
            ]
        );
    }
}
