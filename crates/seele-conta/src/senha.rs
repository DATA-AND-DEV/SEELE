//! A senha da conta vira duas chaves, no aparelho (desenho da conta, «O que
//! entra», item 2): a de **autenticação**, que vai ao servidor (ele guarda só
//! o hash dela), e a do **cofre**, que nunca sai do aparelho.
//!
//! `Argon2id(NFC(senha), sal) → mestre (32 bytes)`, e do mestre, por
//! HKDF-SHA-256 sem sal, `info = "seele-conta-auth-v1"` dá a autenticação e
//! `info = "seele-conta-cofre-v1"` dá o cofre. Saber uma das duas não ensina
//! nada da outra.
//!
//! Os parâmetros são fixos e iguais no app e no `wasm` da página: mudar
//! qualquer um deles é mudar a senha de todo mundo, e só entra com versão nova
//! do cofre.

use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroize;

use crate::Aleatorio;

/// Os parâmetros do Argon2id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parametros {
    /// Memória, em KiB.
    pub memoria_kib: u32,
    /// Passadas sobre a memória.
    pub passadas: u32,
    /// Linhas paralelas.
    pub paralelismo: u32,
}

/// Os de produção: RFC 9106 §4, segunda escolha recomendada (64 MiB, três
/// passadas), com uma linha só, porque o `wasm` da página não tem threads e
/// tem de chegar à mesma chave que o app.
pub const PARAMETROS: Parametros = Parametros {
    memoria_kib: 64 * 1024,
    passadas: 3,
    paralelismo: 1,
};

/// O tamanho do sal da conta, igual ao do contrato da API.
pub const TAMANHO_DO_SAL: usize = 16;

const INFO_AUTH: &[u8] = b"seele-conta-auth-v1";
const INFO_COFRE: &[u8] = b"seele-conta-cofre-v1";

/// A chave que sela e abre o cofre. Nunca sai do aparelho; some da memória ao
/// sair de cena.
#[derive(Clone)]
pub struct ChaveDoCofre([u8; 32]);

impl ChaveDoCofre {
    /// Os bytes da chave.
    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for ChaveDoCofre {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for ChaveDoCofre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChaveDoCofre(…)")
    }
}

/// As duas chaves que saem da senha.
pub struct ChavesDaSenha {
    /// A chave de autenticação: é o `hash_auth_cliente` de criar a conta, o
    /// `auth` de entrar e o `novo_auth` de trocar a senha.
    pub auth: [u8; 32],
    /// A chave do cofre.
    pub cofre: ChaveDoCofre,
}

impl Drop for ChavesDaSenha {
    fn drop(&mut self) {
        self.auth.zeroize();
    }
}

impl std::fmt::Debug for ChavesDaSenha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChavesDaSenha(…)")
    }
}

/// Por que a senha não virou chave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDaSenha {
    /// Senha vazia.
    Vazia,
    /// Parâmetros que o Argon2id recusa (só acontece com [`derivar_com`]).
    Parametros,
}

/// As chaves da senha com os parâmetros de produção.
pub fn derivar(senha: &str, sal: &[u8; TAMANHO_DO_SAL]) -> Result<ChavesDaSenha, ErroDaSenha> {
    derivar_com(senha, sal, PARAMETROS)
}

/// As chaves da senha com outros parâmetros. Fora dos testes, use
/// [`derivar`].
pub fn derivar_com(
    senha: &str,
    sal: &[u8; TAMANHO_DO_SAL],
    parametros: Parametros,
) -> Result<ChavesDaSenha, ErroDaSenha> {
    if senha.is_empty() {
        return Err(ErroDaSenha::Vazia);
    }
    let params = Params::new(
        parametros.memoria_kib,
        parametros.passadas,
        parametros.paralelismo,
        Some(32),
    )
    .map_err(|_| ErroDaSenha::Parametros)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut normalizada: String = senha.nfc().collect();
    let mut mestre = [0u8; 32];
    let resultado = argon.hash_password_into(normalizada.as_bytes(), sal, &mut mestre);
    normalizada.zeroize();
    resultado.map_err(|_| ErroDaSenha::Parametros)?;

    let hkdf = Hkdf::<Sha256>::new(None, &mestre);
    mestre.zeroize();
    let mut auth = [0u8; 32];
    let mut cofre = [0u8; 32];
    // 32 bytes estão sempre dentro do limite do HKDF-SHA-256 (255 × 32).
    hkdf.expand(INFO_AUTH, &mut auth)
        .map_err(|_| ErroDaSenha::Parametros)?;
    hkdf.expand(INFO_COFRE, &mut cofre)
        .map_err(|_| ErroDaSenha::Parametros)?;
    Ok(ChavesDaSenha {
        auth,
        cofre: ChaveDoCofre(cofre),
    })
}

/// Um sal novo para a conta (ao criar e ao trocar a senha).
pub fn novo_sal(acaso: &mut impl Aleatorio) -> [u8; TAMANHO_DO_SAL] {
    let mut sal = [0u8; TAMANHO_DO_SAL];
    acaso.preencher(&mut sal);
    sal
}
