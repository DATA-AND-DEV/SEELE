//! O selo comum do cofre e dos itens: AES-256-GCM com nonce de 12 bytes do
//! acaso e um byte de versão na frente.
//!
//! Formato: `versão (1) ‖ nonce (12) ‖ texto cifrado ‖ etiqueta (16)`. A
//! versão e o contexto (`aad`) entram na autenticação: um bloco não se abre
//! fora do lugar dele.
//!
//! Um nonce aleatório de 96 bits por selo aguenta bem mais selos por chave do
//! que uma pessoa faz (cada mudança de item é um selo; o limite prático de
//! 2³² por chave fica a ordens de grandeza).

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};

use crate::Aleatorio;

/// A versão do formato dos blocos selados.
pub(crate) const VERSAO: u8 = 1;
const NONCE: usize = 12;
const ETIQUETA: usize = 16;

/// Por que um bloco não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErroDoSelo {
    /// Curto demais para ter versão, nonce e etiqueta.
    Formato,
    /// Uma versão que este código não conhece.
    Versao(u8),
    /// Chave errada, contexto errado ou bytes mexidos.
    NaoAbre,
}

fn contexto(versao: u8, aad: &[u8]) -> Vec<u8> {
    let mut tudo = Vec::with_capacity(aad.len() + 1);
    tudo.push(versao);
    tudo.extend_from_slice(aad);
    tudo
}

pub(crate) fn selar(
    chave: &[u8; 32],
    aad: &[u8],
    texto: &[u8],
    acaso: &mut impl Aleatorio,
) -> Vec<u8> {
    let mut nonce = [0u8; NONCE];
    acaso.preencher(&mut nonce);
    let cifra = Aes256Gcm::new(chave.into());
    let aad = contexto(VERSAO, aad);
    // O AES-GCM só recusa textos acima de 64 GiB; os daqui têm teto de 64 KiB
    // pelo contrato. Um vazio nunca abriria, então não engana ninguém.
    let cifrado = cifra
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: texto,
                aad: &aad,
            },
        )
        .unwrap_or_default();
    let mut saida = Vec::with_capacity(1 + NONCE + cifrado.len());
    saida.push(VERSAO);
    saida.extend_from_slice(&nonce);
    saida.extend_from_slice(&cifrado);
    saida
}

pub(crate) fn abrir(chave: &[u8; 32], aad: &[u8], bloco: &[u8]) -> Result<Vec<u8>, ErroDoSelo> {
    let (versao, resto) = bloco.split_first().ok_or(ErroDoSelo::Formato)?;
    if *versao != VERSAO {
        return Err(ErroDoSelo::Versao(*versao));
    }
    if resto.len() < NONCE + ETIQUETA {
        return Err(ErroDoSelo::Formato);
    }
    let (nonce, cifrado) = resto.split_at(NONCE);
    let cifra = Aes256Gcm::new(chave.into());
    let aad = contexto(*versao, aad);
    cifra
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: cifrado,
                aad: &aad,
            },
        )
        .map_err(|_| ErroDoSelo::NaoAbre)
}
