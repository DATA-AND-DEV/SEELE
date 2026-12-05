//! **A ordem de aparência que o dono assina no painel**, conferida pelo
//! controlador antes de ir ao host.
//!
//! O painel (`get.seele.sh/painel`, `gravarAparencia` em
//! `src/conta/painel.ts` do SEELE-SITE) manda às contas, que guardam sem ler
//! em `aparencia_pendente`:
//!
//! ```text
//! {nome, descricao, imagem, banner, chave_publica, desafio, assinatura}
//! ```
//!
//! - `imagem` e `banner` são data URLs, ou `null`;
//! - `chave_publica` e `assinatura` em base64url sem `=` (o fio da conta,
//!   `crates/seele-conta/src/api.rs`);
//! - a assinatura é a Ed25519 da **chave da identidade** sobre a mensagem da
//!   conta, `"SEELE-CONTA-v1\n" + ação + "\n" + desafio + "\n" +
//!   hex(sha256(corpo))`, com a ação `aparencia-do-servidor` e o corpo sendo
//!   os campos `[id, nome, descricao, hex(sha256(imagem)), hex(sha256(banner))]`
//!   (o resumo de uma imagem ausente é o texto vazio), cada um seguido de
//!   `\n`. O resumo é do **texto** da data URL, em UTF-8.
//!
//! A identidade da conta é a mesma que pediu o servidor à frota (o titular,
//! `--proprietario` do `seeled`), então a assinatura é a prova de dono: o
//! controlador só manda a ordem ao host se a `chave_publica` é a do titular e
//! a assinatura bate.
//!
//! **O desafio não é conferido aqui**: as contas guardam sem ler, e repetir
//! uma ordem antiga do mesmo dono só volta a uma aparência que ele mesmo
//! assinou. Quem aplica de fato (o `seeled`, quando ler a caixa
//! `ordens-do-dono/`) deve guardar a última aplicada e recusar a mais velha.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::ordens::IdDoServidor;
use crate::tls::hex;

/// A ação da mensagem da conta.
pub const ACAO: &str = "aparencia-do-servidor";

/// O rótulo da mensagem da conta.
pub const ROTULO_DA_CONTA: &str = "SEELE-CONTA-v1";

/// Por que a ordem foi recusada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrdemRecusada {
    /// Falta um campo, ou tem outro tipo.
    Forma,
    /// A chave não é a do dono do servidor.
    NaoEODono,
    /// A assinatura não bate.
    Assinatura,
}

impl std::fmt::Display for OrdemRecusada {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Forma => "a ordem do dono veio torta",
            Self::NaoEODono => "a ordem não é do dono do servidor",
            Self::Assinatura => "a assinatura da ordem não bate",
        })
    }
}

fn texto<'v>(ordem: &'v Value, campo: &str) -> Result<&'v str, OrdemRecusada> {
    ordem
        .get(campo)
        .and_then(Value::as_str)
        .ok_or(OrdemRecusada::Forma)
}

fn resumo_da_imagem(ordem: &Value, campo: &str) -> Result<String, OrdemRecusada> {
    match ordem.get(campo) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) if s.is_empty() => Ok(String::new()),
        Some(Value::String(s)) => Ok(hex(&Sha256::digest(s.as_bytes()))),
        Some(_) => Err(OrdemRecusada::Forma),
    }
}

/// A mensagem que o dono assinou, refeita dos campos da ordem.
///
/// # Errors
///
/// [`OrdemRecusada::Forma`] se falta campo.
pub fn mensagem(ordem: &Value, id: &IdDoServidor) -> Result<Vec<u8>, OrdemRecusada> {
    let campos = [
        id.como_texto().to_owned(),
        texto(ordem, "nome")?.to_owned(),
        texto(ordem, "descricao")?.to_owned(),
        resumo_da_imagem(ordem, "imagem")?,
        resumo_da_imagem(ordem, "banner")?,
    ];
    let corpo: String = campos.iter().map(|c| format!("{c}\n")).collect();
    let desafio = texto(ordem, "desafio")?;
    Ok(format!(
        "{ROTULO_DA_CONTA}\n{ACAO}\n{desafio}\n{}",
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
    conferir_assinatura(ordem, dono, &mensagem(ordem, id)?)
}

/// A prova de dono de uma ordem do painel: a `chave_publica` é a do `dono` e
/// a `assinatura` (base64url) bate com a `mensagem` já refeita. Serve à
/// aparência e aos MODs ([`crate::mods_do_dono`]).
///
/// # Errors
///
/// A [`OrdemRecusada`].
pub fn conferir_assinatura(
    ordem: &Value,
    dono: &[u8; 32],
    mensagem: &[u8],
) -> Result<(), OrdemRecusada> {
    let chave: [u8; 32] = URL_SAFE_NO_PAD
        .decode(texto(ordem, "chave_publica")?.trim_end_matches('='))
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(OrdemRecusada::Forma)?;
    if !crate::tls::iguais(&chave, dono) {
        return Err(OrdemRecusada::NaoEODono);
    }
    let assinatura: [u8; 64] = URL_SAFE_NO_PAD
        .decode(texto(ordem, "assinatura")?.trim_end_matches('='))
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(OrdemRecusada::Forma)?;
    let chave = VerifyingKey::from_bytes(&chave).map_err(|_| OrdemRecusada::Assinatura)?;
    chave
        .verify_strict(mensagem, &Signature::from_bytes(&assinatura))
        .map_err(|_| OrdemRecusada::Assinatura)
}

#[cfg(test)]
mod testes {
    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};
    use serde_json::json;

    /// A ordem como o painel a monta: a mensagem refeita aqui à mão, na
    /// ordem do `mensagemAssinada` do `painel.ts`, sem a função de cima.
    fn ordem_do_painel(chave: &SigningKey, id: &str, banner: Option<&str>) -> Value {
        let imagem = "data:image/png;base64,iVBORw0KGgo=";
        let resumo = |s: &str| hex(&Sha256::digest(s.as_bytes()));
        let corpo = format!(
            "{id}\nCasa da Ana\nOs amigos de sempre\n{}\n{}\n",
            resumo(imagem),
            banner.map(resumo).unwrap_or_default()
        );
        let desafio = "ZGVzYWZpby1kZS10ZXN0ZQ";
        let mensagem = format!(
            "SEELE-CONTA-v1\naparencia-do-servidor\n{desafio}\n{}",
            resumo(&corpo)
        );
        json!({
            "nome": "Casa da Ana",
            "descricao": "Os amigos de sempre",
            "imagem": imagem,
            "banner": banner,
            "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
            "desafio": desafio,
            "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
        })
    }

    #[test]
    fn a_ordem_do_dono_passa() {
        let dono = SigningKey::from_bytes(&[4; 32]);
        let id = IdDoServidor::novo(&"a".repeat(32)).unwrap();
        let publica = dono.verifying_key().to_bytes();
        let sem_banner = ordem_do_painel(&dono, id.como_texto(), None);
        assert_eq!(conferir(&sem_banner, &id, &publica), Ok(()));
        let com_banner =
            ordem_do_painel(&dono, id.como_texto(), Some("data:image/webp;base64,UklGR"));
        assert_eq!(conferir(&com_banner, &id, &publica), Ok(()));
    }

    #[test]
    fn de_outro_dono_de_outro_servidor_ou_mexida_nao_passa() {
        let dono = SigningKey::from_bytes(&[4; 32]);
        let outro = SigningKey::from_bytes(&[5; 32]);
        let id = IdDoServidor::novo(&"a".repeat(32)).unwrap();
        let publica = dono.verifying_key().to_bytes();
        // Assinada por outra pessoa, que se diz ela mesma: não é o dono.
        let alheia = ordem_do_painel(&outro, id.como_texto(), None);
        assert_eq!(
            conferir(&alheia, &id, &publica),
            Err(OrdemRecusada::NaoEODono)
        );
        // Do dono, mas para outro servidor: a assinatura não bate aqui.
        let de_outro_servidor = ordem_do_painel(&dono, &"b".repeat(32), None);
        assert_eq!(
            conferir(&de_outro_servidor, &id, &publica),
            Err(OrdemRecusada::Assinatura)
        );
        // Mexida no caminho (o nome, ou a imagem trocada).
        let mut mexida = ordem_do_painel(&dono, id.como_texto(), None);
        mexida["nome"] = json!("Outra coisa");
        assert_eq!(
            conferir(&mexida, &id, &publica),
            Err(OrdemRecusada::Assinatura)
        );
        let mut trocada = ordem_do_painel(&dono, id.como_texto(), None);
        trocada["imagem"] = json!("data:image/png;base64,AAAA");
        assert_eq!(
            conferir(&trocada, &id, &publica),
            Err(OrdemRecusada::Assinatura)
        );
        // Sem campo.
        let mut torta = ordem_do_painel(&dono, id.como_texto(), None);
        torta.as_object_mut().unwrap().remove("desafio");
        assert_eq!(conferir(&torta, &id, &publica), Err(OrdemRecusada::Forma));
    }
}
