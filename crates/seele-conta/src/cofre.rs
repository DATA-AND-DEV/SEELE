//! O cofre: a chave da identidade selada com a chave do cofre, que sai da
//! senha (desenho da conta, decisão 3). O servidor de contas guarda o bloco e
//! não consegue abri-lo.
//!
//! Formato (61 bytes): `versão 1 ‖ nonce (12) ‖ AES-256-GCM(identidade) (48)`,
//! com o contexto `"seele-cofre-v1"` autenticado junto. A chave das listas não
//! vai no cofre: ela sai da identidade (decisão N).

use zeroize::Zeroize;

use crate::api::ChavePublica;
use crate::cifra::{self, ErroDoSelo};
use crate::senha::ChaveDoCofre;
use crate::Aleatorio;

const CONTEXTO: &[u8] = b"seele-cofre-v1";

/// Por que o cofre não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDoCofre {
    /// O bloco não tem o tamanho de um cofre.
    Formato,
    /// Um cofre de uma versão que este código não conhece.
    Versao(u8),
    /// Senha errada, ou o bloco foi mexido.
    NaoAbre,
    /// Abriu, mas a chave dentro não é a da conta.
    OutraPessoa,
}

impl From<ErroDoSelo> for ErroDoCofre {
    fn from(erro: ErroDoSelo) -> Self {
        match erro {
            ErroDoSelo::Formato => ErroDoCofre::Formato,
            ErroDoSelo::Versao(v) => ErroDoCofre::Versao(v),
            ErroDoSelo::NaoAbre => ErroDoCofre::NaoAbre,
        }
    }
}

/// Sela a chave da identidade com a chave do cofre.
pub fn selar(chave: &ChaveDoCofre, identidade: &[u8; 32], acaso: &mut impl Aleatorio) -> Vec<u8> {
    cifra::selar(chave.bytes(), CONTEXTO, identidade, acaso)
}

/// Abre o cofre e devolve a chave da identidade.
pub fn abrir(chave: &ChaveDoCofre, cofre: &[u8]) -> Result<[u8; 32], ErroDoCofre> {
    let mut aberto = cifra::abrir(chave.bytes(), CONTEXTO, cofre)?;
    let mut identidade = [0u8; 32];
    let certo = aberto.len() == identidade.len();
    if certo {
        identidade.copy_from_slice(&aberto);
    }
    aberto.zeroize();
    if certo {
        Ok(identidade)
    } else {
        Err(ErroDoCofre::Formato)
    }
}

/// Abre o cofre e confere que a chave dentro é a da conta (a `chave_publica`
/// que o serviço devolveu ao entrar).
pub fn abrir_e_conferir(
    chave: &ChaveDoCofre,
    cofre: &[u8],
    conta: &ChavePublica,
) -> Result<[u8; 32], ErroDoCofre> {
    let mut identidade = abrir(chave, cofre)?;
    if crate::chave_publica(&identidade) == *conta {
        Ok(identidade)
    } else {
        identidade.zeroize();
        Err(ErroDoCofre::OutraPessoa)
    }
}
