//! As imagens do perfil completo (desde a 2.0.2): a foto e a capa, cifradas no
//! aparelho e guardadas no **cofre de imagens** do serviço de contas
//! (`PUT /v1/imagens/{id}`), porque passam do teto de 64 KiB de um item.
//!
//! - **A chave sai da identidade**, como a das listas: é uma subchave dela
//!   (`HKDF-SHA-256(ikm = chave das listas, info = "seele-listas-v1/imagens")`,
//!   [`ChaveDasImagens`]). Só o aparelho e a página a têm; o serviço guarda
//!   bytes que não lê.
//! - **O selo** é o mesmo das listas e do cofre (AES-256-GCM, nonce de 12 bytes
//!   do acaso, um byte de versão na frente), com contexto próprio
//!   (`seele-imagens-v1`): um item das listas não abre como imagem, nem o
//!   contrário. Dentro vai o tipo de mídia e os bytes:
//!   `len(tipo) (1) ‖ tipo ‖ bytes`.
//! - **O id não sai do conteúdo** ([`novo_id`]: 32 bytes do acaso): o serviço
//!   não reconhece a mesma foto em duas contas, nem a mesma foto que volta.
//!   Quem amarra a imagem ao perfil é o `sha256` dos bytes em claro, que vai
//!   no item `perfil_completo` (cifrado e autenticado): quem baixa confere que
//!   abriu a imagem que o perfil diz. Por isso o id não precisa entrar no
//!   contexto da cifra.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::cifra;
use crate::listas::ChaveDasListas;
use crate::Aleatorio;

/// O maior tamanho de uma imagem em claro: 10 MiB, o mesmo teto da imagem de
/// perfil no servidor (`seele_proto::perfil::TETO_DA_IMAGEM`).
pub const TETO_DA_IMAGEM: usize = 10 * 1024 * 1024;

/// O maior tipo de mídia, em bytes.
pub const TETO_DO_TIPO: usize = 64;

/// O que o selo acrescenta, no máximo: a versão, o nonce, a etiqueta, o byte
/// do tamanho do tipo e o tipo.
pub const ENVELOPE: usize = 1 + 12 + 16 + 1 + TETO_DO_TIPO;

/// O teto de uma imagem cifrada no contrato (o corpo de `PUT /v1/imagens/{id}`).
pub const TETO_DA_IMAGEM_CIFRADA: usize = TETO_DA_IMAGEM + ENVELOPE;

/// Os bytes de um id do cofre.
pub const BYTES_DO_ID: usize = 32;

const CONTEXTO: &[u8] = b"seele-imagens-v1";

/// A subchave da cifra das imagens. Some da memória ao sair de cena.
#[derive(Clone)]
pub struct ChaveDasImagens([u8; 32]);

impl ChaveDasImagens {
    /// A chave das imagens da chave das listas (e, por ela, da identidade).
    pub fn das_listas(listas: &ChaveDasListas) -> Self {
        Self(listas.subchave_das_imagens())
    }

    /// A chave das imagens da identidade.
    pub fn da_identidade(identidade: &[u8; 32]) -> Self {
        Self::das_listas(&ChaveDasListas::da_identidade(identidade))
    }
}

impl Drop for ChaveDasImagens {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for ChaveDasImagens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChaveDasImagens(…)")
    }
}

/// Por que uma imagem não selou ou não abriu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDaImagem {
    /// Nenhum byte.
    Vazia,
    /// Mais que [`TETO_DA_IMAGEM`] em claro (ou [`TETO_DA_IMAGEM_CIFRADA`]
    /// cifrada).
    Grande {
        /// O tamanho que veio.
        tamanho: usize,
    },
    /// O tipo de mídia está vazio, passa de [`TETO_DO_TIPO`] ou não é ASCII
    /// visível.
    Tipo,
    /// Não abre: outra conta, outro contexto, ou bytes mexidos.
    NaoAbre,
    /// Abriu, mas o miolo não tem a forma de uma imagem selada.
    Formato,
}

/// Uma imagem selada para o cofre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagemSelada {
    /// O corpo de `PUT /v1/imagens/{id}`.
    pub cifrado: Vec<u8>,
    /// O SHA-256 dos bytes em claro, em hexadecimal minúsculo.
    pub sha256: String,
}

/// Uma imagem aberta do cofre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagemAberta {
    /// Os bytes em claro.
    pub bytes: Vec<u8>,
    /// O tipo de mídia que foi selado junto.
    pub tipo: String,
    /// O SHA-256 dos bytes, em hexadecimal minúsculo: quem abriu compara com
    /// o do item `perfil_completo`.
    pub sha256: String,
}

/// O SHA-256 de `bytes` em hexadecimal minúsculo.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Um id novo para o cofre: [`BYTES_DO_ID`] bytes do acaso, em base64url sem
/// padding.
pub fn novo_id(acaso: &mut impl Aleatorio) -> String {
    let mut id = [0u8; BYTES_DO_ID];
    acaso.preencher(&mut id);
    URL_SAFE_NO_PAD.encode(id)
}

/// `id` tem a forma de um id do cofre ([`novo_id`])?
pub fn id_valido(id: &str) -> bool {
    id.len() == BYTES_DO_ID.div_ceil(3) * 4 - 1
        && URL_SAFE_NO_PAD
            .decode(id)
            .is_ok_and(|bytes| bytes.len() == BYTES_DO_ID)
}

fn tipo_valido(tipo: &str) -> bool {
    (1..=TETO_DO_TIPO).contains(&tipo.len()) && tipo.bytes().all(|b| b.is_ascii_graphic())
}

/// Sela uma imagem para o cofre.
///
/// # Errors
///
/// [`ErroDaImagem::Vazia`], [`ErroDaImagem::Grande`] ou [`ErroDaImagem::Tipo`].
pub fn selar(
    chave: &ChaveDasImagens,
    tipo: &str,
    bytes: &[u8],
    acaso: &mut impl Aleatorio,
) -> Result<ImagemSelada, ErroDaImagem> {
    if bytes.is_empty() {
        return Err(ErroDaImagem::Vazia);
    }
    if bytes.len() > TETO_DA_IMAGEM {
        return Err(ErroDaImagem::Grande {
            tamanho: bytes.len(),
        });
    }
    if !tipo_valido(tipo) {
        return Err(ErroDaImagem::Tipo);
    }
    let mut texto = Vec::with_capacity(1 + tipo.len() + bytes.len());
    // `tipo_valido` limita o tipo a 64 bytes: cabe num byte.
    texto.push(u8::try_from(tipo.len()).map_err(|_| ErroDaImagem::Tipo)?);
    texto.extend_from_slice(tipo.as_bytes());
    texto.extend_from_slice(bytes);
    let cifrado = cifra::selar(&chave.0, CONTEXTO, &texto, acaso);
    texto.zeroize();
    Ok(ImagemSelada {
        cifrado,
        sha256: sha256_hex(bytes),
    })
}

/// Abre uma imagem do cofre.
///
/// # Errors
///
/// [`ErroDaImagem::Grande`] (acima do teto, antes de tentar),
/// [`ErroDaImagem::NaoAbre`] ou [`ErroDaImagem::Formato`].
pub fn abrir(chave: &ChaveDasImagens, cifrado: &[u8]) -> Result<ImagemAberta, ErroDaImagem> {
    if cifrado.len() > TETO_DA_IMAGEM_CIFRADA {
        return Err(ErroDaImagem::Grande {
            tamanho: cifrado.len(),
        });
    }
    let texto = cifra::abrir(&chave.0, CONTEXTO, cifrado).map_err(|_| ErroDaImagem::NaoAbre)?;
    let (tamanho, resto) = texto.split_first().ok_or(ErroDaImagem::Formato)?;
    let tamanho = usize::from(*tamanho);
    let (Some(tipo), Some(bytes)) = (resto.get(..tamanho), resto.get(tamanho..)) else {
        return Err(ErroDaImagem::Formato);
    };
    let tipo = std::str::from_utf8(tipo)
        .ok()
        .filter(|tipo| tipo_valido(tipo))
        .ok_or(ErroDaImagem::Formato)?
        .to_owned();
    if bytes.is_empty() || bytes.len() > TETO_DA_IMAGEM {
        return Err(ErroDaImagem::Formato);
    }
    Ok(ImagemAberta {
        sha256: sha256_hex(bytes),
        bytes: bytes.to_vec(),
        tipo,
    })
}
