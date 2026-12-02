//! A cripto do servidor: sorteio, base64url, a assinatura do contrato, o
//! Argon2id da chave de autenticação e o sal falso.

use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest as _, Sha256};

use crate::ParametrosArgon;

/// O rótulo de toda mensagem assinada para o serviço de contas (decisão J do
/// desenho, ADR 0061): nenhuma assinatura feita para outro fim — o desafio de
/// 32 bytes de um servidor 0.15, o `MORO2` do ponto de encontro — começa assim.
pub(crate) const ROTULO: &str = "SEELE-CONTA-v1";

/// `N` bytes do sorteador do sistema.
pub(crate) fn aleatorio<const N: usize>() -> Result<[u8; N], getrandom::Error> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodifica base64url sem padding e exige exatamente `tamanho` bytes.
pub(crate) fn de_b64_exato(texto: &str, tamanho: usize) -> Option<Vec<u8>> {
    let bytes = URL_SAFE_NO_PAD.decode(texto).ok()?;
    (bytes.len() == tamanho).then_some(bytes)
}

/// Decodifica base64url sem padding com no máximo `maximo` bytes.
pub(crate) fn de_b64_ate(texto: &str, maximo: usize) -> Option<Vec<u8>> {
    // O texto já diz o tamanho: não decodifica um corpo enorme para recusar.
    if texto.len() > maximo.div_ceil(3) * 4 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(texto).ok()?;
    (bytes.len() <= maximo).then_some(bytes)
}

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A mensagem que a chave assina:
/// `"SEELE-CONTA-v1\n" + acao + "\n" + desafio + "\n" + hex(sha256(corpo))`,
/// em que o corpo é o texto de cada campo da ação, como foi mandado no JSON,
/// seguido de `\n`.
pub(crate) fn mensagem_assinada(acao: &str, desafio: &str, campos: &[&str]) -> Vec<u8> {
    let mut corpo = String::new();
    for campo in campos {
        corpo.push_str(campo);
        corpo.push('\n');
    }
    format!(
        "{ROTULO}\n{acao}\n{desafio}\n{}",
        hex(&sha256(corpo.as_bytes()))
    )
    .into_bytes()
}

/// A assinatura confere? `verify_strict`, como no `MORO2` (ADR 0062): recusa
/// chave de ordem pequena e assinatura maleável.
pub(crate) fn assinatura_confere(
    chave_publica: &[u8; 32],
    mensagem: &[u8],
    assinatura: &[u8; 64],
) -> bool {
    let Ok(chave) = ed25519_dalek::VerifyingKey::from_bytes(chave_publica) else {
        return false;
    };
    let assinatura = ed25519_dalek::Signature::from_bytes(assinatura);
    chave.verify_strict(mensagem, &assinatura).is_ok()
}

fn argon(parametros: ParametrosArgon) -> Result<Argon2<'static>, argon2::Error> {
    let params = Params::new(
        parametros.memoria_kib,
        parametros.passadas,
        parametros.paralelismo,
        Some(32),
    )?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// O hash (formato PHC, com o sal e os parâmetros dentro) da chave de
/// autenticação.
pub(crate) fn hash_auth(parametros: ParametrosArgon, auth: &[u8]) -> Result<String, String> {
    let sal = aleatorio::<16>().map_err(|e| e.to_string())?;
    let sal = SaltString::encode_b64(&sal).map_err(|e| e.to_string())?;
    let argon = argon(parametros).map_err(|e| e.to_string())?;
    argon
        .hash_password(auth, &sal)
        .map(|hash| hash.to_string())
        .map_err(|e| e.to_string())
}

/// A chave de autenticação bate com o hash guardado?
pub(crate) fn auth_confere(hash: &str, auth: &[u8]) -> bool {
    let Ok(hash) = PasswordHash::new(hash) else {
        return false;
    };
    // Os parâmetros vêm do próprio hash; os daqui são só o ponto de partida.
    Argon2::default().verify_password(auth, &hash).is_ok()
}

/// O sal falso e estável de um e-mail que não tem conta: o `/v1/sal` responde
/// igual para os dois, e quem pergunta não descobre quais e-mails existem.
pub(crate) fn sal_falso(segredo: &[u8], email_norm: &str) -> [u8; 16] {
    let mut sal = [0u8; 16];
    if let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(segredo) {
        mac.update(b"sal-falso\n");
        mac.update(email_norm.as_bytes());
        let resumo = mac.finalize().into_bytes();
        for (destino, origem) in sal.iter_mut().zip(resumo.iter()) {
            *destino = *origem;
        }
    }
    sal
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn o_hash_confere_so_com_a_mesma_chave() {
        let hash = hash_auth(ParametrosArgon::para_teste(), &[1; 32]).unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(auth_confere(&hash, &[1; 32]));
        assert!(!auth_confere(&hash, &[2; 32]));
        assert!(!auth_confere("lixo", &[1; 32]));
    }

    #[test]
    fn de_b64_ate_recusa_o_que_passa_do_maximo() {
        assert_eq!(de_b64_ate(&b64(&[0; 10]), 10).unwrap().len(), 10);
        assert!(de_b64_ate(&b64(&[0; 11]), 10).is_none());
        assert!(de_b64_ate("@@", 10).is_none());
    }

    #[test]
    fn a_mensagem_assinada_tem_o_rotulo_e_passa_de_32_bytes() {
        let mensagem = mensagem_assinada("apagar-conta", "abc", &["x"]);
        assert!(mensagem.starts_with(b"SEELE-CONTA-v1\napagar-conta\nabc\n"));
        assert!(mensagem.len() > 32);
    }
}
