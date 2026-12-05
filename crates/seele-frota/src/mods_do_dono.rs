//! **A ordem de MODs que o dono assina no painel** (SEELE 2.0.6), conferida
//! pelo controlador antes de ir ao host.
//!
//! O painel (`pedirMods` em `src/conta/painel.ts` do SEELE-SITE) manda às
//! contas, que guardam só conferindo a forma, em `mods_pendente`:
//!
//! ```text
//! {ligados: [{id, versao, hash}], base, chave_publica, desafio, assinatura}
//! ```
//!
//! - `ligados` é o **conjunto inteiro** que o dono quer ligado: o mesmo
//!   `ModDoConjunto` do `DefinirConjuntoDeMods` do fio (protocolo 19);
//! - `base` é a identidade do conjunto que o painel viu, ou vazia;
//! - a assinatura é a Ed25519 da **chave da identidade** sobre a mensagem da
//!   conta, com a ação `mods-do-servidor` e o corpo sendo os campos `[id,
//!   base, quantos, id₁, versão₁, hash₁, …]`, cada um seguido de `\n` (ver
//!   `seele_server::frota::mods`, que confere de novo no host).
//!
//! Como na aparência ([`crate::aparencia`]), a assinatura é a prova de dono:
//! o controlador só manda [`crate::ordens::Ordem::InstalarMod`] ao host se a
//! `chave_publica` é a do titular e a assinatura bate. **O catálogo não é
//! conferido aqui**: quem baixa é o `seeled`, e ele confere o catálogo
//! assinado contra a chave embutida e o hash pedido contra o publicado. Uma
//! segunda conferência na frota pediria a chave do catálogo e a rede de
//! saída ao controlador, para dizer o mesmo que o `seeled` diz com o motivo.

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::aparencia::OrdemRecusada;
use crate::ordens::IdDoServidor;
use crate::tls::hex;

/// A ação da mensagem da conta.
pub const ACAO: &str = "mods-do-servidor";

fn texto<'v>(ordem: &'v Value, campo: &str) -> Result<&'v str, OrdemRecusada> {
    ordem
        .get(campo)
        .and_then(Value::as_str)
        .ok_or(OrdemRecusada::Forma)
}

/// O conjunto da ordem, na forma do protocolo.
///
/// # Errors
///
/// [`OrdemRecusada::Forma`] se falta campo ou o conjunto não tem a forma.
pub fn ligados(
    ordem: &Value,
) -> Result<Vec<seele_proto::conjunto_de_mods::ModDoConjunto>, OrdemRecusada> {
    let ligados: Vec<seele_proto::conjunto_de_mods::ModDoConjunto> = ordem
        .get("ligados")
        .cloned()
        .map(serde_json::from_value)
        .ok_or(OrdemRecusada::Forma)?
        .map_err(|_| OrdemRecusada::Forma)?;
    seele_proto::conjunto_de_mods::conferir_pedido(&ligados, texto(ordem, "base")?)
        .map_err(|_| OrdemRecusada::Forma)?;
    Ok(ligados)
}

/// A mensagem que o dono assinou, refeita dos campos da ordem.
///
/// # Errors
///
/// [`OrdemRecusada::Forma`] se falta campo.
pub fn mensagem(ordem: &Value, id: &IdDoServidor) -> Result<Vec<u8>, OrdemRecusada> {
    let ligados = ligados(ordem)?;
    let mut campos = vec![
        id.como_texto().to_owned(),
        texto(ordem, "base")?.to_owned(),
        ligados.len().to_string(),
    ];
    for ligado in ligados {
        campos.extend([ligado.id, ligado.versao, ligado.hash]);
    }
    let corpo: String = campos.iter().map(|c| format!("{c}\n")).collect();
    let desafio = texto(ordem, "desafio")?;
    Ok(format!(
        "{}\n{ACAO}\n{desafio}\n{}",
        crate::aparencia::ROTULO_DA_CONTA,
        hex(&Sha256::digest(corpo.as_bytes()))
    )
    .into_bytes())
}

/// Confere a ordem contra o dono do servidor (`dono`: a chave pública da
/// identidade do titular, 32 bytes).
///
/// # Errors
///
/// A [`OrdemRecusada`].
pub fn conferir(ordem: &Value, id: &IdDoServidor, dono: &[u8; 32]) -> Result<(), OrdemRecusada> {
    crate::aparencia::conferir_assinatura(ordem, dono, &mensagem(ordem, id)?)
}

#[cfg(test)]
mod testes {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use ed25519_dalek::{Signer as _, SigningKey};
    use serde_json::json;

    /// A ordem como o painel a monta, a mensagem refeita à mão.
    fn ordem_do_painel(chave: &SigningKey, id: &str, base: &str) -> Value {
        let hash = "a".repeat(64);
        let resumo = |s: &str| hex(&Sha256::digest(s.as_bytes()));
        let corpo = format!("{id}\n{base}\n1\nseele/estilo\n5.0.1\n{hash}\n");
        let desafio = "ZGVzYWZpbw";
        let mensagem = format!(
            "SEELE-CONTA-v1\nmods-do-servidor\n{desafio}\n{}",
            resumo(&corpo)
        );
        json!({
            "ligados": [{"id": "seele/estilo", "versao": "5.0.1", "hash": hash}],
            "base": base,
            "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
            "desafio": desafio,
            "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
        })
    }

    #[test]
    fn a_do_dono_passa_e_as_outras_nao() {
        let dono = SigningKey::from_bytes(&[4; 32]);
        let outro = SigningKey::from_bytes(&[5; 32]);
        let id = IdDoServidor::novo(&"a".repeat(32)).unwrap();
        let publica = dono.verifying_key().to_bytes();
        let boa = ordem_do_painel(&dono, id.como_texto(), &"b".repeat(64));
        assert_eq!(conferir(&boa, &id, &publica), Ok(()));
        assert_eq!(
            conferir(&ordem_do_painel(&outro, id.como_texto(), ""), &id, &publica),
            Err(OrdemRecusada::NaoEODono)
        );
        assert_eq!(
            conferir(&ordem_do_painel(&dono, &"c".repeat(32), ""), &id, &publica),
            Err(OrdemRecusada::Assinatura)
        );
        let mut mexida = boa.clone();
        mexida["ligados"][0]["versao"] = json!("6.0.0");
        assert_eq!(
            conferir(&mexida, &id, &publica),
            Err(OrdemRecusada::Assinatura)
        );
        let mut torta = boa;
        torta["ligados"][0]["hash"] = json!("nao-e-hash");
        assert_eq!(conferir(&torta, &id, &publica), Err(OrdemRecusada::Forma));
        assert_eq!(
            conferir(&json!({"ligados": "x"}), &id, &publica),
            Err(OrdemRecusada::Forma)
        );
    }
}
