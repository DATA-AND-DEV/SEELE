//! **A aparência real** de cada servidor na VPS (2.0.5): o nome e as imagens
//! que o `seeled` diz, levados pela frota, para o painel mostrar o que o
//! servidor tem de fato, e não só a ordem que o dono mandou.
//!
//! - `PUT /interno/v1/imagens-de-servidor/{sha256}` (só a frota): os bytes
//!   crus de uma imagem, até [`TETO_DA_IMAGEM_DO_SERVIDOR`]. O hash tem de
//!   bater e os bytes têm de ser PNG, JPEG, GIF ou WebP. → 204, idempotente.
//! - `PUT /interno/v1/servidores-na-vps/{id}/aparencia-atual` (só a frota):
//!   `{nome, icone, icone_animado, banner, ultima_ordem}`, cada imagem
//!   `{sha256, tipo, bytes}` ou `null`. → 204; 404 se o servidor não existe;
//!   409 `{"erro":"imagens_ausentes","faltam":[…]}` se falta aqui alguma
//!   imagem de até o teto (a frota as manda e repete). As maiores ficam
//!   guardadas com `grande_demais: true`, sem bytes. Quando
//!   `ultima_ordem.assinatura_sha256` é o SHA-256 do texto da `assinatura` da
//!   `aparencia_pendente`, a pendente sai: o servidor já a tratou (aplicou ou
//!   recusou, e o painel lê o desfecho em `ultima_ordem`).
//! - `GET /v1/servidores-na-vps/{id}/imagem/{sha256}` (só o titular, com a
//!   sessão): os bytes de uma imagem citada pela aparência real de um
//!   servidor dele que não foi apagado, com o tipo guardado e
//!   [`CACHE_PRIVADO_IMUTAVEL`]. Todo o resto é 404 `nao_encontrado`.
//!
//! As imagens que nenhuma aparência real cita saem depois de uma hora
//! ([`ORFA_APOS`]), na limpeza periódica do serviço e na próxima gravação.

use std::collections::BTreeSet;

use rusqlite::{params, Connection, OptionalExtension as _};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::cripto;
use crate::http::{Pedido, Resposta, TETO_DA_IMAGEM_DO_SERVIDOR};
use crate::rotas::{interno, invalido, ler, sessao, Saida};
use crate::servico::Servico;

#[cfg(doc)]
use crate::http::CACHE_PRIVADO_IMUTAVEL;

/// Depois de quanto tempo uma imagem que ninguém cita sai, em segundos.
pub(crate) const ORFA_APOS: u64 = 3600;

/// O teto do nome, em caracteres (o do `seeled` é menor).
const TETO_DO_NOME: usize = 128;

/// Os tipos aceitos, como `&'static str` para a resposta.
const TIPOS: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// 64 hex minúsculos.
pub(crate) fn e_sha256(texto: &str) -> bool {
    texto.len() == 64
        && texto
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// O tipo pelos primeiros bytes (não pelo que dizem dele).
pub(crate) fn tipo_dos_bytes(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

fn tipo_estatico(tipo: &str) -> Option<&'static str> {
    TIPOS.iter().copied().find(|t| *t == tipo)
}

/// Quantos bytes uma data URL em base64 decodifica, sem decodificar. `None`:
/// não é data URL em base64.
pub(crate) fn bytes_da_data_url(texto: &str) -> Option<usize> {
    let (cabeca, dados) = texto.strip_prefix("data:")?.split_once(',')?;
    if !cabeca.ends_with(";base64") {
        return None;
    }
    let dados = dados.trim_end();
    let sobra = dados.bytes().rev().take_while(|b| *b == b'=').count();
    Some((dados.len() / 4 * 3 + (dados.len() % 4) * 3 / 4).saturating_sub(sobra))
}

// ---------------------------------------------------------------- a frota

/// `PUT /interno/v1/imagens-de-servidor/{sha256}` → 204.
pub(crate) fn gravar_imagem(servico: &Servico, pedido: &Pedido, sha256: &str) -> Saida {
    if !e_sha256(sha256)
        || pedido.corpo.is_empty()
        || pedido.corpo.len() > TETO_DA_IMAGEM_DO_SERVIDOR
        || hex(&cripto::sha256(&pedido.corpo)) != sha256
    {
        return Err(invalido());
    }
    let tipo =
        tipo_dos_bytes(&pedido.corpo).ok_or_else(|| Resposta::erro(400, "imagem_invalida"))?;
    servico
        .banco()
        .execute(
            "INSERT INTO imagens_de_servidor (sha256, tipo, bytes, criado_em)
             VALUES (?1, ?2, ?3, ?4) ON CONFLICT(sha256) DO NOTHING",
            params![sha256, tipo, pedido.corpo, servico.relogio.agora()],
        )
        .map_err(interno)?;
    Ok(Resposta::vazia())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Imagem {
    sha256: String,
    tipo: String,
    bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UltimaOrdem {
    assinatura_sha256: String,
    resultado: String,
    #[serde(default)]
    motivo: Option<String>,
    quando: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AparenciaAtual {
    nome: String,
    icone: Option<Imagem>,
    icone_animado: Option<Imagem>,
    banner: Option<Imagem>,
    #[serde(default)]
    ultima_ordem: Option<UltimaOrdem>,
}

fn codigo_valido(texto: &str) -> bool {
    (1..=32).contains(&texto.len())
        && texto
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Os hashes de imagem com bytes que uma aparência real guardada cita.
fn citadas(aparencia: &Value) -> impl Iterator<Item = &str> {
    ["icone", "icone_animado", "banner"]
        .into_iter()
        .filter_map(|campo| aparencia.get(campo))
        .filter(|imagem| imagem.get("grande_demais").and_then(Value::as_bool) != Some(true))
        .filter_map(|imagem| imagem.get("sha256").and_then(Value::as_str))
}

/// `PUT /interno/v1/servidores-na-vps/{id}/aparencia-atual` → 204, 404 ou 409.
pub(crate) fn gravar_aparencia_atual(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    let a: AparenciaAtual = ler(pedido)?;
    let nome = a.nome.trim();
    if nome.is_empty() || nome.chars().count() > TETO_DO_NOME || nome.chars().any(char::is_control)
    {
        return Err(invalido());
    }
    let imagens = [
        ("icone", &a.icone),
        ("icone_animado", &a.icone_animado),
        ("banner", &a.banner),
    ];
    for (_, imagem) in &imagens {
        if let Some(i) = imagem {
            if !e_sha256(&i.sha256) || tipo_estatico(&i.tipo).is_none() || i.bytes == 0 {
                return Err(invalido());
            }
        }
    }
    if let Some(u) = &a.ultima_ordem {
        let motivo_ok = u.motivo.as_deref().is_none_or(codigo_valido);
        if !e_sha256(&u.assinatura_sha256)
            || !matches!(u.resultado.as_str(), "aplicada" | "recusada")
            || !motivo_ok
        {
            return Err(invalido());
        }
    }
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let pendente: Option<Option<String>> = tx
        .query_row(
            "SELECT aparencia_pendente FROM servidores_na_vps WHERE id = ?1 AND estado != 'apagado'",
            params![id],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let Some(pendente) = pendente else {
        return Err(Resposta::erro(404, "nao_encontrado"));
    };
    let teto = TETO_DA_IMAGEM_DO_SERVIDOR as u64;
    let mut faltam = Vec::new();
    let mut guardada = serde_json::Map::new();
    guardada.insert("nome".into(), json!(nome));
    for (campo, imagem) in &imagens {
        let valor = match imagem {
            None => Value::Null,
            Some(i) if i.bytes > teto => json!({
                "sha256": i.sha256, "tipo": i.tipo, "bytes": i.bytes, "grande_demais": true,
            }),
            Some(i) => {
                let tipo: Option<String> = tx
                    .query_row(
                        "SELECT tipo FROM imagens_de_servidor WHERE sha256 = ?1",
                        params![i.sha256],
                        |linha| linha.get(0),
                    )
                    .optional()
                    .map_err(interno)?;
                match tipo {
                    // O tipo que vale é o dos bytes, guardado.
                    Some(tipo) => json!({ "sha256": i.sha256, "tipo": tipo, "bytes": i.bytes }),
                    None => {
                        if !faltam.contains(&i.sha256) {
                            faltam.push(i.sha256.clone());
                        }
                        Value::Null
                    }
                }
            }
        };
        guardada.insert((*campo).into(), valor);
    }
    if !faltam.is_empty() {
        return Err(Resposta::json(
            409,
            &json!({ "erro": "imagens_ausentes", "faltam": faltam }),
        ));
    }
    guardada.insert(
        "ultima_ordem".into(),
        match &a.ultima_ordem {
            None => Value::Null,
            Some(u) => json!({
                "assinatura_sha256": u.assinatura_sha256,
                "resultado": u.resultado,
                "motivo": u.motivo,
                "quando": u.quando,
            }),
        },
    );
    guardada.insert("visto_em".into(), json!(agora));
    // A pendente que o servidor já tratou sai.
    let tratada = a.ultima_ordem.as_ref().is_some_and(|u| {
        pendente
            .as_deref()
            .and_then(|texto| serde_json::from_str::<Value>(texto).ok())
            .and_then(|ordem| ordem.get("assinatura")?.as_str().map(str::to_owned))
            .is_some_and(|assinatura| {
                hex(&cripto::sha256(assinatura.as_bytes())) == u.assinatura_sha256
            })
    });
    tx.execute(
        "UPDATE servidores_na_vps SET aparencia_atual = ?2,
             aparencia_pendente = CASE WHEN ?3 THEN NULL ELSE aparencia_pendente END
         WHERE id = ?1",
        params![id, Value::Object(guardada).to_string(), tratada],
    )
    .map_err(interno)?;
    limpar_as_orfas(&tx, agora).map_err(interno)?;
    let titular: Option<String> = tx
        .query_row(
            "SELECT conta_titular FROM servidores_na_vps WHERE id = ?1",
            params![id],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    tx.commit().map_err(interno)?;
    // A aparência real mudou: a tela inicial e o painel do titular ficam
    // sabendo na hora (`crate::eventos`).
    if let Some(titular) = titular {
        servico.sinos.tocar(&titular);
    }
    Ok(Resposta::vazia())
}

/// Apaga as imagens que nenhuma aparência real cita, se chegaram há mais de
/// [`ORFA_APOS`] (a frota manda as imagens antes do resumo que as cita).
pub(crate) fn limpar_as_orfas(banco: &Connection, agora: u64) -> rusqlite::Result<()> {
    let mut vivas = BTreeSet::new();
    {
        let mut consulta = banco.prepare(
            "SELECT aparencia_atual FROM servidores_na_vps WHERE aparencia_atual IS NOT NULL",
        )?;
        let linhas = consulta.query_map([], |linha| linha.get::<_, String>(0))?;
        for texto in linhas {
            if let Ok(aparencia) = serde_json::from_str::<Value>(&texto?) {
                vivas.extend(citadas(&aparencia).map(str::to_owned));
            }
        }
    }
    let velhas: Vec<String> = banco
        .prepare("SELECT sha256 FROM imagens_de_servidor WHERE criado_em + ?1 <= ?2")?
        .query_map(params![ORFA_APOS, agora], |linha| linha.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for sha256 in velhas.iter().filter(|h| !vivas.contains(*h)) {
        banco.execute(
            "DELETE FROM imagens_de_servidor WHERE sha256 = ?1",
            params![sha256],
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------- o painel

/// A aparência real guardada, lida de volta.
pub(crate) fn aparencia_atual_em_json(texto: Option<String>) -> Option<Value> {
    texto.and_then(|texto| serde_json::from_str(&texto).ok())
}

/// `GET /v1/servidores-na-vps/{id}/imagem/{sha256}`: só o titular.
pub(crate) fn imagem_para_o_titular(servico: &Servico, pedido: &Pedido, resto: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let nao = || Resposta::erro(404, "nao_encontrado");
    let (id, sha256) = resto.split_once("/imagem/").ok_or_else(nao)?;
    if !e_sha256(sha256) {
        return Err(nao());
    }
    let banco = servico.banco();
    let aparencia: Option<Option<String>> = banco
        .query_row(
            "SELECT aparencia_atual FROM servidores_na_vps
             WHERE id = ?1 AND conta_titular = ?2 AND estado != 'apagado'",
            params![id, s.chave_publica],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let citada = aparencia
        .flatten()
        .and_then(|texto| serde_json::from_str::<Value>(&texto).ok())
        .is_some_and(|a| citadas(&a).any(|h| h == sha256));
    if !citada {
        return Err(nao());
    }
    let (tipo, bytes): (String, Vec<u8>) = banco
        .query_row(
            "SELECT tipo, bytes FROM imagens_de_servidor WHERE sha256 = ?1",
            params![sha256],
            |linha| Ok((linha.get(0)?, linha.get(1)?)),
        )
        .optional()
        .map_err(interno)?
        .ok_or_else(nao)?;
    let tipo = tipo_estatico(&tipo).ok_or_else(nao)?;
    Ok(Resposta::imagem(tipo, bytes))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn o_tipo_e_o_dos_bytes() {
        assert_eq!(tipo_dos_bytes(b"\x89PNG\r\n\x1a\nresto"), Some("image/png"));
        assert_eq!(
            tipo_dos_bytes(&[0xff, 0xd8, 0xff, 0xe0]),
            Some("image/jpeg")
        );
        assert_eq!(tipo_dos_bytes(b"GIF89a..."), Some("image/gif"));
        assert_eq!(tipo_dos_bytes(b"GIF87a..."), Some("image/gif"));
        assert_eq!(tipo_dos_bytes(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(tipo_dos_bytes(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(tipo_dos_bytes(b"<svg"), None);
        assert_eq!(tipo_dos_bytes(b""), None);
    }

    #[test]
    fn o_tamanho_da_data_url_sem_decodificar() {
        use base64::Engine as _;
        for n in [0usize, 1, 2, 3, 4, 5, 100, 4097] {
            let b64 = base64::engine::general_purpose::STANDARD.encode(vec![7u8; n]);
            assert_eq!(
                bytes_da_data_url(&format!("data:image/gif;base64,{b64}")),
                Some(n),
                "{n}"
            );
        }
        // Sem o `=` do fim (o base64 sem preenchimento).
        for n in [1usize, 2, 4, 5, 4097] {
            let b64 = base64::engine::general_purpose::STANDARD_NO_PAD.encode(vec![7u8; n]);
            assert_eq!(
                bytes_da_data_url(&format!("data:image/gif;base64,{b64}")),
                Some(n),
                "{n}"
            );
        }
        assert_eq!(bytes_da_data_url("data:image/gif,cru"), None);
        assert_eq!(bytes_da_data_url("https://x/y.gif"), None);
    }

    #[test]
    fn so_hash_de_verdade() {
        assert!(e_sha256(&"a".repeat(64)));
        assert!(!e_sha256(&"A".repeat(64)));
        assert!(!e_sha256(&"a".repeat(63)));
        assert!(!e_sha256(&format!("{}/", "a".repeat(63))));
    }
}
