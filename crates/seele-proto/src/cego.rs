//! **O servidor cego** (ADR 0076): a chave do grupo por época, o envelope
//! selado para cada membro, o texto, os anexos e o convite cifrados.
//!
//! Puro, sem E/S e sem relógio, e **sem acaso**: quem chama passa os bytes
//! sorteados (a efêmera do envelope, o nonce do texto, o sal do anexo), como o
//! `encontro::aceite` faz. É o que deixa o mesmo código rodar no app, no
//! `.wasm` da página e nos vetores fixos dos testes. Fora do wasm,
//! [`acaso`] sorteia do sistema.
//!
//! O desenho, os formatos e o modelo de ameaça estão no ADR; aqui, cada
//! formato tem a sua função e o seu vetor.

use aes_gcm::aead::AeadInPlace as _;
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce, Tag};
use base64::Engine as _;
use curve25519_dalek::montgomery::MontgomeryPoint;
use sha2::{Digest as _, Sha256};

use crate::cifra_de_midia::ChaveDaEpoca;
use crate::encontro::aceite::{escalar_da_semente, montgomery_da_chave};
use crate::ids::{ChannelId, PersonId};

/// O começo de todo corpo de mensagem cega.
pub const PREFIXO_DO_CORPO: &str = "cego1:";

/// O nome com que um anexo cego sobe: o de verdade vai cifrado no corpo.
pub const NOME_NEUTRO: &str = "cifrado";

/// O tipo com que um anexo cego sobe.
pub const TIPO_NEUTRO: &str = "application/octet-stream";

/// O maior texto de uma mensagem cega, em bytes UTF-8: o que cabe em
/// [`crate::control::MAX_BODY_LEN`] com o base64, o cabeçalho e o enchimento,
/// deixando lugar para o nome e o tipo de um anexo.
pub const MAX_TEXTO: usize = 2_600;

/// O tamanho do envelope selado de uma chave.
pub const BYTES_DO_SELADO: usize = 32 + 32 + 16;

/// O tamanho do material de chave publicado no `Hello` (`material_e2ee`).
pub const BYTES_DO_MATERIAL: usize = 1 + 32 + 64;

/// O tamanho do id do grupo.
pub const BYTES_DO_GRUPO: usize = 16;

/// Quantas épocas cabem num envelope de convite.
pub const MAX_EPOCAS_NO_CONVITE: usize = 64;

/// O maior envelope de convite: nonce, as épocas e a etiqueta.
pub const MAX_ENVELOPE_DO_CONVITE: usize = 12 + MAX_EPOCAS_NO_CONVITE * 36 + 16;

/// Quantos envelopes vão numa mensagem do fio, no máximo.
pub const MAX_ENVELOPES_POR_MENSAGEM: usize = 512;

/// Quantos membros vão numa mensagem do fio, no máximo.
pub const MAX_MEMBROS_POR_MENSAGEM: usize = 256;

/// Quantas épocas um `CegoFaltaChave` pede, no máximo.
pub const MAX_EPOCAS_POR_PEDIDO: usize = 1024;

/// O tamanho dos blocos de claro de um anexo cego.
pub const BLOCO_DO_ANEXO: usize = 64 * 1024;

/// O tamanho do cabeçalho de um anexo cego: a magia, a época e o sal.
pub const CABECALHO_DO_ANEXO: usize = 4 + 4 + 32;

/// O tamanho da etiqueta do AES-GCM.
const ETIQUETA: usize = 16;

const VERSAO: u8 = 1;
const MAGIA_DO_ANEXO: &[u8; 4] = b"SCA1";
const ROTULO_DA_CHAVE: &[u8] = b"SEELE-CEGO-v1 chave\0";
const ROTULO_DO_ENVELOPE: &[u8] = b"SEELE-CEGO-v1 envelope\0";
const ROTULO_DO_TEXTO: &[u8] = b"SEELE-CEGO-v1 texto\0";
const ROTULO_DO_ANEXO: &[u8] = b"SEELE-CEGO-v1 anexo\0";
const ROTULO_DA_MIDIA: &[u8] = b"SEELE-CEGO-v1 midia\0";
const ROTULO_DO_CONVITE: &[u8] = b"SEELE-CEGO-v1 convite\0";

/// Por que algo cego não selou, não cifrou ou não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroCego {
    /// Uma chave pública que não serve (não descomprime, ordem pequena, ou a
    /// troca deu o ponto neutro).
    #[error("a chave não serve")]
    Chave,
    /// O material de chave não tem a forma, ou a assinatura não confere com a
    /// identidade.
    #[error("o material de chave não confere")]
    Material,
    /// Não abriu: chave errada, outro grupo, outra época, outra pessoa, outro
    /// canal ou outro autor, ou um byte mudado.
    #[error("não abriu")]
    NaoAbriu,
    /// Não tem a forma de um corpo, anexo ou envelope cego.
    #[error("fora da forma")]
    Forma,
    /// O texto passa de [`MAX_TEXTO`], ou o nome ou o tipo do anexo são
    /// longos demais.
    #[error("longo demais")]
    Longo,
    /// Ainda não há a chave desta época neste app.
    #[error("ainda sem a chave da época {0}")]
    SemChave(u32),
    /// O sistema não entregou acaso.
    #[error("sem acaso do sistema")]
    SemAcaso,
}

/// Bytes sorteados do sistema. Só fora do wasm: a página sorteia com o
/// `crypto.getRandomValues` e passa.
///
/// # Errors
///
/// [`ErroCego::SemAcaso`].
#[cfg(not(target_arch = "wasm32"))]
pub fn acaso<const N: usize>() -> Result<[u8; N], ErroCego> {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).map_err(|_| ErroCego::SemAcaso)?;
    Ok(bytes)
}

/// O id do grupo: sorteado pelo servidor quando nasce cego, e preso a todo
/// envelope e a toda mensagem, para nada passar de um servidor a outro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Grupo(pub [u8; BYTES_DO_GRUPO]);

/// A chave do grupo numa época. O `Debug` esconde a chave.
#[derive(Clone, PartialEq, Eq)]
pub struct ChaveDoGrupo {
    /// A época: 1 na primeira, sobe a cada giro.
    pub epoca: u32,
    /// Os 32 bytes.
    pub chave: [u8; 32],
}

impl core::fmt::Debug for ChaveDoGrupo {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ChaveDoGrupo")
            .field("epoca", &self.epoca)
            .finish_non_exhaustive()
    }
}

impl ChaveDoGrupo {
    /// Uma chave sorteada do sistema para a época.
    ///
    /// # Errors
    ///
    /// [`ErroCego::SemAcaso`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn sortear(epoca: u32) -> Result<Self, ErroCego> {
        Ok(Self {
            epoca,
            chave: acaso()?,
        })
    }

    fn derivada(&self, rotulo: &[u8]) -> [u8; 32] {
        let mut resumo = Sha256::new();
        resumo.update(rotulo);
        resumo.update(self.chave);
        resumo.finalize().into()
    }

    /// A chave do [`crate::cifra_de_midia::Cifrador`] desta época: use
    /// [`crate::cifra_de_midia::Cifrador::novo_cego`] e
    /// [`crate::cifra_de_midia::Decifrador::decifrar_cego`].
    #[must_use]
    pub fn chave_de_midia(&self) -> ChaveDaEpoca {
        ChaveDaEpoca::de_bytes(self.epoca, self.derivada(ROTULO_DA_MIDIA))
    }
}

// ---------------------------------------------------------------------------
// O que viaja no fio (protocolo 16)
// ---------------------------------------------------------------------------

/// A chave de uma época selada para uma pessoa: o que o servidor guarda e
/// entrega, sem poder abrir.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnvelopeDaChave {
    /// Para quem.
    pub para: PersonId,
    /// De que época.
    pub epoca: u32,
    /// O envelope ([`BYTES_DO_SELADO`] bytes, de [`selar`]).
    pub selado: Vec<u8>,
}

/// Um membro para quem selar: a identidade Ed25519 que o servidor conhece e
/// o material que a pessoa publicou no `Hello` (quem sela confere com
/// [`conferir_material`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChaveDeMembro {
    /// A pessoa.
    pub pessoa: PersonId,
    /// A identidade Ed25519 (32 bytes).
    pub identidade: Vec<u8>,
    /// O `material_e2ee` ([`BYTES_DO_MATERIAL`] bytes).
    pub material: Vec<u8>,
}

/// Por que o servidor cego recusou um pedido cego.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RecusaCega {
    /// A época não é a seguinte à atual (outro membro girou primeiro), ou o
    /// envelope é de uma época que não existe.
    EpocaFora,
    /// Quem pediu não pode: não foi chamado a girar, não tem a época que
    /// entrega, ou não administra o servidor (convite).
    SemPermissao,
    /// Um envelope fora da forma, para alguém que não é membro, ou repetido.
    EnvelopeInvalido,
    /// O servidor não conseguiu gravar.
    FalhaDoServidor,
    /// Este servidor não é cego.
    NaoECego,
}

/// O teto de forma de uma lista de envelopes.
pub(crate) fn conferir_envelopes(
    envelopes: &[EnvelopeDaChave],
) -> Result<(), crate::control::ControlError> {
    use crate::control::ControlError;
    if envelopes.len() > MAX_ENVELOPES_POR_MENSAGEM {
        return Err(ControlError::FieldTooLong {
            field: "envelopes",
            len: envelopes.len(),
            limit: MAX_ENVELOPES_POR_MENSAGEM,
        });
    }
    if envelopes.iter().any(|e| e.selado.len() != BYTES_DO_SELADO) {
        return Err(ControlError::FieldOutOfRange { field: "selado" });
    }
    Ok(())
}

/// O teto de forma de uma lista de membros.
pub(crate) fn conferir_membros(
    membros: &[ChaveDeMembro],
) -> Result<(), crate::control::ControlError> {
    use crate::control::ControlError;
    if membros.len() > MAX_MEMBROS_POR_MENSAGEM {
        return Err(ControlError::FieldTooLong {
            field: "membros",
            len: membros.len(),
            limit: MAX_MEMBROS_POR_MENSAGEM,
        });
    }
    membros.iter().try_for_each(conferir_membro)
}

/// O teto de forma de um membro.
pub(crate) fn conferir_membro(
    membro: &ChaveDeMembro,
) -> Result<(), crate::control::ControlError> {
    use crate::control::ControlError;
    if membro.identidade.len() != 32 {
        return Err(ControlError::FieldOutOfRange {
            field: "identidade",
        });
    }
    if membro.material.len() != BYTES_DO_MATERIAL {
        return Err(ControlError::FieldOutOfRange { field: "material" });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// A chave de envelope de cada pessoa
// ---------------------------------------------------------------------------

/// A chave X25519 privada de envelope de uma pessoa. O `Debug` a esconde.
#[derive(Clone, PartialEq, Eq)]
pub struct ChaveDeEnvelope([u8; 32]);

impl core::fmt::Debug for ChaveDeEnvelope {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ChaveDeEnvelope(..)")
    }
}

impl ChaveDeEnvelope {
    /// **No app nativo**: derivada da semente Ed25519 da identidade
    /// (`identity.key`), como o `encontro::aceite`. A pública é a
    /// `to_montgomery` da pública Ed25519.
    #[must_use]
    pub fn da_semente(semente: &[u8; 32]) -> Self {
        Self(escalar_da_semente(semente))
    }

    /// **Na página**: 32 bytes sorteados e guardados por servidor.
    #[must_use]
    pub const fn de_bytes(escalar: [u8; 32]) -> Self {
        Self(escalar)
    }

    /// Os 32 bytes, para a página guardar (cifrados pelo WebCrypto).
    #[must_use]
    pub const fn bytes(&self) -> [u8; 32] {
        self.0
    }

    /// A pública X25519.
    #[must_use]
    pub fn publica(&self) -> [u8; 32] {
        MontgomeryPoint::mul_base_clamped(self.0).to_bytes()
    }
}

/// O que a identidade assina para publicar a pública X25519.
#[must_use]
pub fn o_que_se_assina(publica: &[u8; 32]) -> Vec<u8> {
    let mut texto = Vec::with_capacity(ROTULO_DA_CHAVE.len() + 32);
    texto.extend_from_slice(ROTULO_DA_CHAVE);
    texto.extend_from_slice(publica);
    texto
}

/// O `material_e2ee` do `Hello`: a versão, a pública X25519 e a assinatura
/// Ed25519 de [`o_que_se_assina`].
#[must_use]
pub fn material(publica: &[u8; 32], assinatura: &[u8; 64]) -> Vec<u8> {
    let mut material = Vec::with_capacity(BYTES_DO_MATERIAL);
    material.push(VERSAO);
    material.extend_from_slice(publica);
    material.extend_from_slice(assinatura);
    material
}

/// Confere o material contra a identidade Ed25519 (32 bytes) que o servidor
/// diz ser da pessoa, e devolve a pública X25519.
///
/// # Errors
///
/// [`ErroCego::Material`].
pub fn conferir_material(identidade: &[u8], material: &[u8]) -> Result<[u8; 32], ErroCego> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let (versao, resto) = material.split_first().ok_or(ErroCego::Material)?;
    if *versao != VERSAO || resto.len() != 96 {
        return Err(ErroCego::Material);
    }
    let (publica, assinatura) = resto.split_at(32);
    let publica: [u8; 32] = publica.try_into().map_err(|_| ErroCego::Material)?;
    let assinatura: [u8; 64] = assinatura.try_into().map_err(|_| ErroCego::Material)?;
    let identidade: [u8; 32] = identidade.try_into().map_err(|_| ErroCego::Material)?;
    let chave = VerifyingKey::from_bytes(&identidade).map_err(|_| ErroCego::Material)?;
    chave
        .verify_strict(
            &o_que_se_assina(&publica),
            &Signature::from_bytes(&assinatura),
        )
        .map_err(|_| ErroCego::Material)?;
    Ok(publica)
}

/// A pública X25519 derivada de uma pública Ed25519: a que o app nativo
/// publica. Serve para conferir que o material de um app é o derivado.
///
/// # Errors
///
/// [`ErroCego::Chave`].
pub fn publica_derivada(identidade: &[u8; 32]) -> Result<[u8; 32], ErroCego> {
    montgomery_da_chave(identidade)
        .map(|ponto| ponto.to_bytes())
        .map_err(|_| ErroCego::Chave)
}

// ---------------------------------------------------------------------------
// O envelope selado
// ---------------------------------------------------------------------------

fn ad_do_envelope(grupo: &Grupo, epoca: u32, para: PersonId) -> Vec<u8> {
    let mut ad = Vec::with_capacity(ROTULO_DO_ENVELOPE.len() + 28);
    ad.extend_from_slice(ROTULO_DO_ENVELOPE);
    ad.extend_from_slice(&grupo.0);
    ad.extend_from_slice(&epoca.to_be_bytes());
    ad.extend_from_slice(&para.0.to_be_bytes());
    ad
}

fn segredo_do_envelope(
    comum: &MontgomeryPoint,
    efemera: &MontgomeryPoint,
    destino: &MontgomeryPoint,
) -> Result<[u8; 32], ErroCego> {
    if comum.as_bytes().iter().all(|byte| *byte == 0) {
        return Err(ErroCego::Chave);
    }
    let mut resumo = Sha256::new();
    resumo.update(ROTULO_DO_ENVELOPE);
    resumo.update(comum.as_bytes());
    resumo.update(efemera.as_bytes());
    resumo.update(destino.as_bytes());
    Ok(resumo.finalize().into())
}

/// Sela a chave de uma época para a pública X25519 de `para`. `efemera` são
/// 32 bytes sorteados, **um por envelope**.
///
/// # Errors
///
/// [`ErroCego::Chave`] para uma pública que não serve.
pub fn selar(
    publica_de_quem_recebe: &[u8; 32],
    efemera: [u8; 32],
    grupo: &Grupo,
    para: PersonId,
    chave: &ChaveDoGrupo,
) -> Result<[u8; BYTES_DO_SELADO], ErroCego> {
    let destino = MontgomeryPoint(*publica_de_quem_recebe);
    let publica = MontgomeryPoint::mul_base_clamped(efemera);
    let comum = destino.mul_clamped(efemera);
    let segredo = segredo_do_envelope(&comum, &publica, &destino)?;
    let mut corpo = chave.chave;
    let etiqueta = Aes256Gcm::new(&segredo.into())
        .encrypt_in_place_detached(
            &[0_u8; 12].into(),
            &ad_do_envelope(grupo, chave.epoca, para),
            &mut corpo,
        )
        .map_err(|_| ErroCego::Forma)?;
    let mut selado = [0_u8; BYTES_DO_SELADO];
    let (cabeca, resto) = selado.split_at_mut(32);
    let (meio, fim) = resto.split_at_mut(32);
    cabeca.copy_from_slice(publica.as_bytes());
    meio.copy_from_slice(&corpo);
    fim.copy_from_slice(&etiqueta);
    Ok(selado)
}

/// Abre um envelope com a chave de envelope de quem o recebeu.
///
/// # Errors
///
/// [`ErroCego::Forma`] para um tamanho errado; [`ErroCego::NaoAbriu`] para
/// outra chave, outro grupo, outra época ou outra pessoa; [`ErroCego::Chave`]
/// para uma efêmera de ordem pequena.
pub fn abrir(
    minha: &ChaveDeEnvelope,
    grupo: &Grupo,
    epoca: u32,
    para: PersonId,
    selado: &[u8],
) -> Result<ChaveDoGrupo, ErroCego> {
    if selado.len() != BYTES_DO_SELADO {
        return Err(ErroCego::Forma);
    }
    let (cabeca, resto) = selado.split_at(32);
    let (meio, fim) = resto.split_at(32);
    let efemera = MontgomeryPoint(cabeca.try_into().map_err(|_| ErroCego::Forma)?);
    let destino = MontgomeryPoint::mul_base_clamped(minha.0);
    let comum = efemera.mul_clamped(minha.0);
    let segredo = segredo_do_envelope(&comum, &efemera, &destino)?;
    let mut chave: [u8; 32] = meio.try_into().map_err(|_| ErroCego::Forma)?;
    Aes256Gcm::new(&segredo.into())
        .decrypt_in_place_detached(
            &[0_u8; 12].into(),
            &ad_do_envelope(grupo, epoca, para),
            &mut chave,
            Tag::from_slice(fim),
        )
        .map_err(|_| ErroCego::NaoAbriu)?;
    Ok(ChaveDoGrupo { epoca, chave })
}

// ---------------------------------------------------------------------------
// O texto
// ---------------------------------------------------------------------------

/// O arquivo de uma mensagem cega, como quem enviou o descreveu: vai cifrado
/// no corpo, e o servidor só vê [`NOME_NEUTRO`] e [`TIPO_NEUTRO`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnexoCego {
    /// O nome de verdade.
    pub nome: String,
    /// O tipo declarado de verdade.
    pub tipo: String,
    /// O tamanho do arquivo em claro.
    pub tamanho: u64,
}

/// O que vai cifrado num corpo cego.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Conteudo {
    /// O texto.
    pub texto: String,
    /// O arquivo, se houver.
    pub anexo: Option<AnexoCego>,
}

impl Conteudo {
    /// Só texto.
    #[must_use]
    pub fn texto(texto: impl Into<String>) -> Self {
        Self {
            texto: texto.into(),
            anexo: None,
        }
    }

    fn codificar(&self) -> Result<Vec<u8>, ErroCego> {
        if self.texto.len() > MAX_TEXTO {
            return Err(ErroCego::Longo);
        }
        let mut claro = Vec::with_capacity(self.texto.len() + 64);
        claro.push(VERSAO);
        claro.extend_from_slice(
            &u32::try_from(self.texto.len())
                .map_err(|_| ErroCego::Longo)?
                .to_be_bytes(),
        );
        claro.extend_from_slice(self.texto.as_bytes());
        match &self.anexo {
            None => claro.push(0),
            Some(anexo) => {
                if anexo.nome.len() > crate::control::MAX_FILE_NAME_LEN
                    || anexo.tipo.len() > crate::control::MAX_DECLARED_TYPE_LEN
                {
                    return Err(ErroCego::Longo);
                }
                claro.push(1);
                for campo in [&anexo.nome, &anexo.tipo] {
                    claro.extend_from_slice(
                        &u16::try_from(campo.len())
                            .map_err(|_| ErroCego::Longo)?
                            .to_be_bytes(),
                    );
                    claro.extend_from_slice(campo.as_bytes());
                }
                claro.extend_from_slice(&anexo.tamanho.to_be_bytes());
            }
        }
        // O enchimento: o tamanho exato não sai, só a ordem de grandeza.
        let cheio = claro.len().div_ceil(32) * 32;
        claro.resize(cheio, 0);
        Ok(claro)
    }

    fn decodificar(claro: &[u8]) -> Result<Self, ErroCego> {
        let mut leitor = Leitor(claro);
        if leitor.byte()? != VERSAO {
            return Err(ErroCego::Forma);
        }
        let tamanho = usize::try_from(leitor.u32()?).map_err(|_| ErroCego::Forma)?;
        let texto = leitor.texto(tamanho)?;
        let anexo = match leitor.byte()? {
            0 => None,
            1 => {
                let nome = leitor.u16()?;
                let nome = leitor.texto(usize::from(nome))?;
                let tipo = leitor.u16()?;
                let tipo = leitor.texto(usize::from(tipo))?;
                let tamanho = leitor.u64()?;
                Some(AnexoCego {
                    nome,
                    tipo,
                    tamanho,
                })
            }
            _ => return Err(ErroCego::Forma),
        };
        if leitor.0.iter().any(|byte| *byte != 0) {
            return Err(ErroCego::Forma);
        }
        Ok(Self { texto, anexo })
    }
}

struct Leitor<'a>(&'a [u8]);

impl Leitor<'_> {
    fn pedaco(&mut self, n: usize) -> Result<&[u8], ErroCego> {
        if self.0.len() < n {
            return Err(ErroCego::Forma);
        }
        let (pedaco, resto) = self.0.split_at(n);
        self.0 = resto;
        Ok(pedaco)
    }
    fn byte(&mut self) -> Result<u8, ErroCego> {
        self.pedaco(1)?.first().copied().ok_or(ErroCego::Forma)
    }
    fn u16(&mut self) -> Result<u16, ErroCego> {
        Ok(u16::from_be_bytes(
            self.pedaco(2)?.try_into().map_err(|_| ErroCego::Forma)?,
        ))
    }
    fn u32(&mut self) -> Result<u32, ErroCego> {
        Ok(u32::from_be_bytes(
            self.pedaco(4)?.try_into().map_err(|_| ErroCego::Forma)?,
        ))
    }
    fn u64(&mut self) -> Result<u64, ErroCego> {
        Ok(u64::from_be_bytes(
            self.pedaco(8)?.try_into().map_err(|_| ErroCego::Forma)?,
        ))
    }
    fn texto(&mut self, n: usize) -> Result<String, ErroCego> {
        String::from_utf8(self.pedaco(n)?.to_vec()).map_err(|_| ErroCego::Forma)
    }
}

const BASE64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// O menor bruto: versão, época, nonce, um bloco de claro e a etiqueta.
const MENOR_BRUTO: usize = 1 + 4 + 12 + 32 + ETIQUETA;

fn ad_do_texto(grupo: &Grupo, canal: ChannelId, autor: PersonId, epoca: u32) -> Vec<u8> {
    let mut ad = Vec::with_capacity(ROTULO_DO_TEXTO.len() + 37);
    ad.extend_from_slice(ROTULO_DO_TEXTO);
    ad.extend_from_slice(&grupo.0);
    ad.extend_from_slice(&canal.0.to_be_bytes());
    ad.extend_from_slice(&autor.0.to_be_bytes());
    ad.push(VERSAO);
    ad.extend_from_slice(&epoca.to_be_bytes());
    ad
}

/// Cifra o conteúdo de uma mensagem para o canal, em nome do autor (quem
/// escreve é a própria conexão: o `person` da `Session`). `nonce` são 12
/// bytes sorteados, **um por mensagem** (e por edição).
///
/// # Errors
///
/// [`ErroCego::Longo`] para um texto acima de [`MAX_TEXTO`].
pub fn cifrar_corpo(
    chave: &ChaveDoGrupo,
    grupo: &Grupo,
    canal: ChannelId,
    autor: PersonId,
    nonce: [u8; 12],
    conteudo: &Conteudo,
) -> Result<String, ErroCego> {
    let mut claro = conteudo.codificar()?;
    let etiqueta = Aes256Gcm::new(&chave.derivada(ROTULO_DO_TEXTO).into())
        .encrypt_in_place_detached(
            &nonce.into(),
            &ad_do_texto(grupo, canal, autor, chave.epoca),
            &mut claro,
        )
        .map_err(|_| ErroCego::Longo)?;
    let mut bruto = Vec::with_capacity(1 + 4 + 12 + claro.len() + ETIQUETA);
    bruto.push(VERSAO);
    bruto.extend_from_slice(&chave.epoca.to_be_bytes());
    bruto.extend_from_slice(&nonce);
    bruto.extend_from_slice(&claro);
    bruto.extend_from_slice(&etiqueta);
    let mut corpo = String::with_capacity(PREFIXO_DO_CORPO.len() + bruto.len() * 4 / 3 + 4);
    corpo.push_str(PREFIXO_DO_CORPO);
    BASE64.encode_string(&bruto, &mut corpo);
    Ok(corpo)
}

fn bruto_do_corpo(corpo: &str) -> Result<Vec<u8>, ErroCego> {
    let resto = corpo
        .strip_prefix(PREFIXO_DO_CORPO)
        .ok_or(ErroCego::Forma)?;
    let bruto = BASE64.decode(resto).map_err(|_| ErroCego::Forma)?;
    let cifrado = bruto.len().checked_sub(1 + 4 + 12 + ETIQUETA);
    if bruto.first() != Some(&VERSAO)
        || bruto.len() < MENOR_BRUTO
        || cifrado.is_none_or(|n| n % 32 != 0)
    {
        return Err(ErroCego::Forma);
    }
    Ok(bruto)
}

/// Se o corpo tem a forma de um corpo cego: o que o **servidor** confere
/// antes de guardar. Não abre nada (ele não tem chave).
#[must_use]
pub fn e_corpo_cego(corpo: &str) -> bool {
    bruto_do_corpo(corpo).is_ok()
}

/// A época de um corpo cego, para quem quer saber que chave falta.
#[must_use]
pub fn epoca_do_corpo(corpo: &str) -> Option<u32> {
    let bruto = bruto_do_corpo(corpo).ok()?;
    Some(u32::from_be_bytes(bruto.get(1..5)?.try_into().ok()?))
}

/// Abre um corpo cego. `chave_da_epoca` devolve a chave daquela época, se este
/// app a tem.
///
/// # Errors
///
/// [`ErroCego::Forma`], [`ErroCego::SemChave`] (a época que falta) ou
/// [`ErroCego::NaoAbriu`].
pub fn abrir_corpo<'a>(
    chave_da_epoca: impl Fn(u32) -> Option<&'a ChaveDoGrupo>,
    grupo: &Grupo,
    canal: ChannelId,
    autor: PersonId,
    corpo: &str,
) -> Result<Conteudo, ErroCego> {
    let bruto = bruto_do_corpo(corpo)?;
    let (cabeca, resto) = bruto.split_at(1 + 4 + 12);
    let epoca = u32::from_be_bytes(
        cabeca
            .get(1..5)
            .and_then(|e| e.try_into().ok())
            .ok_or(ErroCego::Forma)?,
    );
    let nonce: [u8; 12] = cabeca
        .get(5..)
        .and_then(|n| n.try_into().ok())
        .ok_or(ErroCego::Forma)?;
    let chave = chave_da_epoca(epoca).ok_or(ErroCego::SemChave(epoca))?;
    let (cifrado, etiqueta) = resto.split_at(resto.len() - ETIQUETA);
    let mut claro = cifrado.to_vec();
    Aes256Gcm::new(&chave.derivada(ROTULO_DO_TEXTO).into())
        .decrypt_in_place_detached(
            &nonce.into(),
            &ad_do_texto(grupo, canal, autor, epoca),
            &mut claro,
            Tag::from_slice(etiqueta),
        )
        .map_err(|_| ErroCego::NaoAbriu)?;
    Conteudo::decodificar(&claro)
}

// ---------------------------------------------------------------------------
// Os anexos
// ---------------------------------------------------------------------------

/// O tamanho do arquivo cifrado de um arquivo de `claro` bytes.
#[must_use]
pub const fn tamanho_do_anexo_cifrado(claro: u64) -> u64 {
    let bloco = BLOCO_DO_ANEXO as u64;
    let blocos = if claro == 0 { 1 } else { claro.div_ceil(bloco) };
    CABECALHO_DO_ANEXO as u64 + claro + blocos * ETIQUETA as u64
}

fn chave_do_arquivo(chave: &ChaveDoGrupo, sal: &[u8; 32]) -> Aes256Gcm {
    let mut resumo = Sha256::new();
    resumo.update(chave.derivada(ROTULO_DO_ANEXO));
    resumo.update(sal);
    let derivada: [u8; 32] = resumo.finalize().into();
    Aes256Gcm::new(&derivada.into())
}

fn nonce_do_bloco(indice: u64, ultimo: bool) -> Nonce<aes_gcm::aes::cipher::consts::U12> {
    let mut nonce = [0_u8; 12];
    nonce[3..11].copy_from_slice(&indice.to_be_bytes());
    nonce[11] = u8::from(ultimo);
    Nonce::from(nonce)
}

/// Cifra um arquivo **bloco a bloco**, para quem sobe sem guardar o arquivo
/// inteiro na memória: [`CifradorDeAnexo::cabecalho`] primeiro, depois cada
/// bloco de exatamente [`BLOCO_DO_ANEXO`] bytes de claro, e o último (de 0 a
/// [`BLOCO_DO_ANEXO`] bytes) com `ultimo = true`.
pub struct CifradorDeAnexo {
    cifra: Aes256Gcm,
    cabecalho: [u8; CABECALHO_DO_ANEXO],
    indice: u64,
    acabou: bool,
}

impl core::fmt::Debug for CifradorDeAnexo {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CifradorDeAnexo")
            .field("indice", &self.indice)
            .finish_non_exhaustive()
    }
}

impl CifradorDeAnexo {
    /// Com a chave da época e 32 bytes sorteados (o sal, **um por arquivo**).
    #[must_use]
    pub fn novo(chave: &ChaveDoGrupo, sal: [u8; 32]) -> Self {
        let mut cabecalho = [0_u8; CABECALHO_DO_ANEXO];
        cabecalho[..4].copy_from_slice(MAGIA_DO_ANEXO);
        cabecalho[4..8].copy_from_slice(&chave.epoca.to_be_bytes());
        cabecalho[8..].copy_from_slice(&sal);
        Self {
            cifra: chave_do_arquivo(chave, &sal),
            cabecalho,
            indice: 0,
            acabou: false,
        }
    }

    /// Os 40 bytes que abrem o arquivo cifrado.
    #[must_use]
    pub const fn cabecalho(&self) -> [u8; CABECALHO_DO_ANEXO] {
        self.cabecalho
    }

    /// Cifra um bloco.
    ///
    /// # Errors
    ///
    /// [`ErroCego::Forma`] para um bloco do meio que não tem
    /// [`BLOCO_DO_ANEXO`] bytes, um maior que ele, ou um bloco depois do
    /// último.
    pub fn bloco(&mut self, claro: &[u8], ultimo: bool) -> Result<Vec<u8>, ErroCego> {
        if self.acabou || claro.len() > BLOCO_DO_ANEXO || (!ultimo && claro.len() != BLOCO_DO_ANEXO)
        {
            return Err(ErroCego::Forma);
        }
        let mut saida = claro.to_vec();
        let etiqueta = self
            .cifra
            .encrypt_in_place_detached(
                &nonce_do_bloco(self.indice, ultimo),
                &self.cabecalho,
                &mut saida,
            )
            .map_err(|_| ErroCego::Forma)?;
        saida.extend_from_slice(&etiqueta);
        self.indice += 1;
        self.acabou = ultimo;
        Ok(saida)
    }
}

/// Cifra um arquivo inteiro que já está na memória.
///
/// # Errors
///
/// Não falha na prática; o tipo é o de [`CifradorDeAnexo::bloco`].
pub fn cifrar_anexo(
    chave: &ChaveDoGrupo,
    sal: [u8; 32],
    claro: &[u8],
) -> Result<Vec<u8>, ErroCego> {
    let mut cifrador = CifradorDeAnexo::novo(chave, sal);
    let tamanho = usize::try_from(tamanho_do_anexo_cifrado(claro.len() as u64)).unwrap_or(0);
    let mut saida = Vec::with_capacity(tamanho);
    saida.extend_from_slice(&cifrador.cabecalho());
    let mut blocos = claro.chunks(BLOCO_DO_ANEXO).peekable();
    if blocos.peek().is_none() {
        saida.extend(cifrador.bloco(&[], true)?);
    }
    while let Some(bloco) = blocos.next() {
        let ultimo = blocos.peek().is_none();
        if ultimo && bloco.len() == BLOCO_DO_ANEXO {
            // Um arquivo de tamanho múltiplo do bloco termina num bloco cheio
            // marcado como último.
            saida.extend(cifrador.bloco(bloco, true)?);
        } else {
            saida.extend(cifrador.bloco(bloco, ultimo)?);
        }
    }
    Ok(saida)
}

/// A época de um arquivo cifrado, pelo cabeçalho.
#[must_use]
pub fn epoca_do_anexo(cifrado: &[u8]) -> Option<u32> {
    if cifrado.get(..4)? != MAGIA_DO_ANEXO {
        return None;
    }
    Some(u32::from_be_bytes(cifrado.get(4..8)?.try_into().ok()?))
}

/// Se os bytes começam como um anexo cego e têm um tamanho possível: o que
/// o servidor pode conferir sem a chave.
#[must_use]
pub fn e_anexo_cego(cabecalho: &[u8], tamanho: u64) -> bool {
    epoca_do_anexo(cabecalho).is_some() && tamanho >= (CABECALHO_DO_ANEXO + ETIQUETA) as u64
}

/// Decifra um arquivo inteiro.
///
/// # Errors
///
/// [`ErroCego::Forma`], [`ErroCego::SemChave`] ou [`ErroCego::NaoAbriu`]
/// (inclusive um arquivo cortado: o último bloco é marcado).
pub fn decifrar_anexo<'a>(
    chave_da_epoca: impl Fn(u32) -> Option<&'a ChaveDoGrupo>,
    cifrado: &[u8],
) -> Result<Vec<u8>, ErroCego> {
    let epoca = epoca_do_anexo(cifrado).ok_or(ErroCego::Forma)?;
    let chave = chave_da_epoca(epoca).ok_or(ErroCego::SemChave(epoca))?;
    let (cabecalho, resto) = cifrado.split_at(CABECALHO_DO_ANEXO);
    let sal: [u8; 32] = cabecalho
        .get(8..)
        .and_then(|s| s.try_into().ok())
        .ok_or(ErroCego::Forma)?;
    let cifra = chave_do_arquivo(chave, &sal);
    let mut saida = Vec::with_capacity(resto.len());
    let mut blocos = resto
        .chunks(BLOCO_DO_ANEXO + ETIQUETA)
        .enumerate()
        .peekable();
    if blocos.peek().is_none() {
        return Err(ErroCego::NaoAbriu);
    }
    while let Some((indice, bloco)) = blocos.next() {
        let ultimo = blocos.peek().is_none();
        let corte = bloco
            .len()
            .checked_sub(ETIQUETA)
            .ok_or(ErroCego::NaoAbriu)?;
        let (corpo, etiqueta) = bloco.split_at(corte);
        let mut claro = corpo.to_vec();
        cifra
            .decrypt_in_place_detached(
                &nonce_do_bloco(indice as u64, ultimo),
                cabecalho,
                &mut claro,
                Tag::from_slice(etiqueta),
            )
            .map_err(|_| ErroCego::NaoAbriu)?;
        saida.extend_from_slice(&claro);
    }
    Ok(saida)
}

// ---------------------------------------------------------------------------
// O convite com a chave
// ---------------------------------------------------------------------------

fn chave_do_convite(segredo_do_link: &[u8; 32]) -> Aes256Gcm {
    let mut resumo = Sha256::new();
    resumo.update(ROTULO_DO_CONVITE);
    resumo.update(segredo_do_link);
    let derivada: [u8; 32] = resumo.finalize().into();
    Aes256Gcm::new(&derivada.into())
}

fn ad_do_convite(grupo: &Grupo) -> Vec<u8> {
    let mut ad = ROTULO_DO_CONVITE.to_vec();
    ad.extend_from_slice(&grupo.0);
    ad
}

/// Sela as chaves que vão no convite com o segredo que vai **só no link**.
/// `nonce` são 12 bytes sorteados.
///
/// # Errors
///
/// [`ErroCego::Longo`] acima de [`MAX_EPOCAS_NO_CONVITE`] épocas;
/// [`ErroCego::Forma`] sem época nenhuma.
pub fn selar_convite(
    segredo_do_link: &[u8; 32],
    nonce: [u8; 12],
    grupo: &Grupo,
    chaves: &[ChaveDoGrupo],
) -> Result<Vec<u8>, ErroCego> {
    if chaves.is_empty() {
        return Err(ErroCego::Forma);
    }
    if chaves.len() > MAX_EPOCAS_NO_CONVITE {
        return Err(ErroCego::Longo);
    }
    let mut claro = Vec::with_capacity(chaves.len() * 36);
    for chave in chaves {
        claro.extend_from_slice(&chave.epoca.to_be_bytes());
        claro.extend_from_slice(&chave.chave);
    }
    let etiqueta = chave_do_convite(segredo_do_link)
        .encrypt_in_place_detached(&nonce.into(), &ad_do_convite(grupo), &mut claro)
        .map_err(|_| ErroCego::Forma)?;
    let mut envelope = Vec::with_capacity(12 + claro.len() + ETIQUETA);
    envelope.extend_from_slice(&nonce);
    envelope.extend_from_slice(&claro);
    envelope.extend_from_slice(&etiqueta);
    Ok(envelope)
}

/// Se o envelope do convite tem um tamanho possível: o que o servidor confere.
#[must_use]
pub fn e_envelope_de_convite(envelope: &[u8]) -> bool {
    envelope.len() <= MAX_ENVELOPE_DO_CONVITE
        && envelope
            .len()
            .checked_sub(12 + ETIQUETA)
            .is_some_and(|n| n > 0 && n % 36 == 0)
}

/// Abre o envelope do convite com o segredo do link.
///
/// # Errors
///
/// [`ErroCego::Forma`] ou [`ErroCego::NaoAbriu`].
pub fn abrir_convite(
    segredo_do_link: &[u8; 32],
    grupo: &Grupo,
    envelope: &[u8],
) -> Result<Vec<ChaveDoGrupo>, ErroCego> {
    if !e_envelope_de_convite(envelope) {
        return Err(ErroCego::Forma);
    }
    let (nonce, resto) = envelope.split_at(12);
    let (cifrado, etiqueta) = resto.split_at(resto.len() - ETIQUETA);
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| ErroCego::Forma)?;
    let mut claro = cifrado.to_vec();
    chave_do_convite(segredo_do_link)
        .decrypt_in_place_detached(
            &nonce.into(),
            &ad_do_convite(grupo),
            &mut claro,
            Tag::from_slice(etiqueta),
        )
        .map_err(|_| ErroCego::NaoAbriu)?;
    claro
        .chunks_exact(36)
        .map(|pedaco| {
            let (epoca, chave) = pedaco.split_at(4);
            Ok(ChaveDoGrupo {
                epoca: u32::from_be_bytes(epoca.try_into().map_err(|_| ErroCego::Forma)?),
                chave: chave.try_into().map_err(|_| ErroCego::Forma)?,
            })
        })
        .collect()
}

/// O segredo do convite como vai no link (`cego=`), em base64url.
#[must_use]
pub fn segredo_para_o_link(segredo: &[u8; 32]) -> String {
    BASE64.encode(segredo)
}

/// O segredo do convite lido do link.
///
/// # Errors
///
/// [`ErroCego::Forma`].
pub fn segredo_do_link(texto: &str) -> Result<[u8; 32], ErroCego> {
    BASE64
        .decode(texto)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(ErroCego::Forma)
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};

    const GRUPO: Grupo = Grupo([7; 16]);

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn chave(epoca: u32, semente: u8) -> ChaveDoGrupo {
        ChaveDoGrupo {
            epoca,
            chave: [semente; 32],
        }
    }

    /// A X25519 derivada da semente é a `to_montgomery` da Ed25519: o app
    /// nativo não precisa guardar nada novo.
    #[test]
    fn a_chave_de_envelope_do_app_e_a_derivada_da_identidade() {
        let semente = [3_u8; 32];
        let identidade = SigningKey::from_bytes(&semente);
        let minha = ChaveDeEnvelope::da_semente(&semente);
        assert_eq!(
            minha.publica(),
            publica_derivada(identidade.verifying_key().as_bytes()).unwrap()
        );
    }

    #[test]
    fn o_material_confere_com_a_identidade_e_so_com_ela() {
        let identidade = SigningKey::from_bytes(&[5; 32]);
        let outra = SigningKey::from_bytes(&[6; 32]);
        let publica = ChaveDeEnvelope::de_bytes([9; 32]).publica();
        let assinatura = identidade.sign(&o_que_se_assina(&publica)).to_bytes();
        let material = material(&publica, &assinatura);
        assert_eq!(material.len(), BYTES_DO_MATERIAL);
        assert_eq!(
            conferir_material(identidade.verifying_key().as_bytes(), &material),
            Ok(publica)
        );
        assert_eq!(
            conferir_material(outra.verifying_key().as_bytes(), &material),
            Err(ErroCego::Material)
        );
        let mut torto = material.clone();
        torto[5] ^= 1;
        assert!(conferir_material(identidade.verifying_key().as_bytes(), &torto).is_err());
        assert!(conferir_material(identidade.verifying_key().as_bytes(), &material[..96]).is_err());
    }

    #[test]
    fn o_envelope_abre_so_para_a_pessoa_a_epoca_e_o_grupo_certos() {
        let maria = ChaveDeEnvelope::da_semente(&[1; 32]);
        let joao = ChaveDeEnvelope::da_semente(&[2; 32]);
        let k = chave(3, 0xAA);
        let selado = selar(&maria.publica(), [4; 32], &GRUPO, PersonId(10), &k).unwrap();
        assert_eq!(
            abrir(&maria, &GRUPO, 3, PersonId(10), &selado),
            Ok(k.clone())
        );
        assert_eq!(
            abrir(&joao, &GRUPO, 3, PersonId(10), &selado),
            Err(ErroCego::NaoAbriu)
        );
        assert!(abrir(&maria, &GRUPO, 4, PersonId(10), &selado).is_err());
        assert!(abrir(&maria, &GRUPO, 3, PersonId(11), &selado).is_err());
        assert!(abrir(&maria, &Grupo([8; 16]), 3, PersonId(10), &selado).is_err());
        assert_eq!(
            abrir(&maria, &GRUPO, 3, PersonId(10), &selado[..79]),
            Err(ErroCego::Forma)
        );
        assert!(
            !selado.windows(8).any(|j| j == [0xAA; 8]),
            "a chave passou em claro"
        );
    }

    #[test]
    fn o_texto_vai_e_volta_preso_ao_canal_e_ao_autor() {
        let k = chave(1, 0x11);
        let conteudo = Conteudo::texto("o segredo de Maria");
        let corpo =
            cifrar_corpo(&k, &GRUPO, ChannelId(2), PersonId(5), [1; 12], &conteudo).unwrap();
        assert!(e_corpo_cego(&corpo));
        assert!(!corpo.contains("segredo"));
        assert_eq!(epoca_do_corpo(&corpo), Some(1));
        let achar = |e: u32| (e == 1).then_some(&k);
        assert_eq!(
            abrir_corpo(achar, &GRUPO, ChannelId(2), PersonId(5), &corpo),
            Ok(conteudo)
        );
        assert_eq!(
            abrir_corpo(achar, &GRUPO, ChannelId(3), PersonId(5), &corpo),
            Err(ErroCego::NaoAbriu),
            "mudou de canal e abriu"
        );
        assert_eq!(
            abrir_corpo(achar, &GRUPO, ChannelId(2), PersonId(6), &corpo),
            Err(ErroCego::NaoAbriu),
            "mudou de autor e abriu"
        );
        assert_eq!(
            abrir_corpo(|_| None, &GRUPO, ChannelId(2), PersonId(5), &corpo),
            Err(ErroCego::SemChave(1))
        );
    }

    #[test]
    fn o_servidor_reconhece_o_corpo_cego_e_recusa_o_claro() {
        for claro in ["oi", "", "cego1:", "cego1:!!!", "cego1:AAAA"] {
            assert!(!e_corpo_cego(claro), "{claro}");
        }
    }

    #[test]
    fn o_maior_texto_com_o_maior_anexo_cabe_no_teto_do_fio() {
        let k = chave(u32::MAX, 1);
        let conteudo = Conteudo {
            texto: "ç".repeat(MAX_TEXTO / 2),
            anexo: Some(AnexoCego {
                nome: "n".repeat(crate::control::MAX_FILE_NAME_LEN),
                tipo: "t".repeat(crate::control::MAX_DECLARED_TYPE_LEN),
                tamanho: u64::MAX,
            }),
        };
        let corpo =
            cifrar_corpo(&k, &GRUPO, ChannelId(1), PersonId(1), [0; 12], &conteudo).unwrap();
        assert!(
            corpo.len() <= crate::control::MAX_BODY_LEN,
            "{} bytes",
            corpo.len()
        );
        let longo = Conteudo::texto("a".repeat(MAX_TEXTO + 1));
        assert_eq!(
            cifrar_corpo(&k, &GRUPO, ChannelId(1), PersonId(1), [0; 12], &longo),
            Err(ErroCego::Longo)
        );
    }

    #[test]
    fn o_enchimento_esconde_o_tamanho_exato() {
        let k = chave(1, 1);
        let a = cifrar_corpo(
            &k,
            &GRUPO,
            ChannelId(1),
            PersonId(1),
            [0; 12],
            &Conteudo::texto("a"),
        )
        .unwrap();
        let b = cifrar_corpo(
            &k,
            &GRUPO,
            ChannelId(1),
            PersonId(1),
            [0; 12],
            &Conteudo::texto("abcdefghij"),
        )
        .unwrap();
        assert_eq!(a.len(), b.len());
    }

    #[test]
    fn o_anexo_vai_e_volta_em_blocos_e_cortado_nao_abre() {
        let k = chave(2, 0x22);
        for tamanho in [
            0,
            1,
            BLOCO_DO_ANEXO - 1,
            BLOCO_DO_ANEXO,
            BLOCO_DO_ANEXO + 1,
            3 * BLOCO_DO_ANEXO,
        ] {
            let claro: Vec<u8> = (0..tamanho).map(|i| (i % 251) as u8).collect();
            let cifrado = cifrar_anexo(&k, [3; 32], &claro).unwrap();
            assert_eq!(
                cifrado.len() as u64,
                tamanho_do_anexo_cifrado(tamanho as u64),
                "{tamanho}"
            );
            assert!(e_anexo_cego(&cifrado, cifrado.len() as u64));
            assert_eq!(epoca_do_anexo(&cifrado), Some(2));
            let achar = |e: u32| (e == 2).then_some(&k);
            assert_eq!(decifrar_anexo(achar, &cifrado).unwrap(), claro, "{tamanho}");
            if tamanho > BLOCO_DO_ANEXO {
                let cortado = &cifrado[..CABECALHO_DO_ANEXO + BLOCO_DO_ANEXO + ETIQUETA];
                assert_eq!(decifrar_anexo(achar, cortado), Err(ErroCego::NaoAbriu));
            }
        }
        assert!(!e_anexo_cego(b"PNG\0aaaa", 100));
    }

    #[test]
    fn o_cifrador_de_anexo_em_blocos_da_o_mesmo_que_o_inteiro() {
        let k = chave(2, 0x22);
        let claro: Vec<u8> = (0..(2 * BLOCO_DO_ANEXO + 10))
            .map(|i| (i % 7) as u8)
            .collect();
        let mut cifrador = CifradorDeAnexo::novo(&k, [3; 32]);
        let mut aos_poucos = cifrador.cabecalho().to_vec();
        aos_poucos.extend(cifrador.bloco(&claro[..BLOCO_DO_ANEXO], false).unwrap());
        aos_poucos.extend(
            cifrador
                .bloco(&claro[BLOCO_DO_ANEXO..2 * BLOCO_DO_ANEXO], false)
                .unwrap(),
        );
        aos_poucos.extend(cifrador.bloco(&claro[2 * BLOCO_DO_ANEXO..], true).unwrap());
        assert_eq!(aos_poucos, cifrar_anexo(&k, [3; 32], &claro).unwrap());
        assert_eq!(cifrador.bloco(b"x", true), Err(ErroCego::Forma));
    }

    #[test]
    fn o_convite_leva_as_epocas_e_so_abre_com_o_segredo_do_link() {
        let chaves = [chave(1, 1), chave(2, 2)];
        let segredo = [9_u8; 32];
        let envelope = selar_convite(&segredo, [5; 12], &GRUPO, &chaves).unwrap();
        assert!(e_envelope_de_convite(&envelope));
        assert_eq!(abrir_convite(&segredo, &GRUPO, &envelope).unwrap(), chaves);
        assert_eq!(
            abrir_convite(&[8; 32], &GRUPO, &envelope),
            Err(ErroCego::NaoAbriu)
        );
        assert!(abrir_convite(&segredo, &Grupo([0; 16]), &envelope).is_err());
        let link = segredo_para_o_link(&segredo);
        assert_eq!(segredo_do_link(&link), Ok(segredo));
        assert!(segredo_do_link("curto").is_err());
        assert_eq!(
            selar_convite(&segredo, [0; 12], &GRUPO, &[]),
            Err(ErroCego::Forma)
        );
    }

    #[test]
    fn a_chave_de_midia_e_derivada_e_nao_e_a_do_grupo() {
        let k = chave(5, 0x55);
        let midia = k.chave_de_midia();
        assert_eq!(midia.epoca, 5);
        assert_ne!(midia.chave, k.chave);
    }

    /// **Os vetores fixos**: os mesmos bytes de entrada dão sempre os mesmos
    /// bytes de saída. Um teste que só faz ida e volta não pega uma mudança
    /// de formato (os dois lados mudam juntos); este pega, e é o que a
    /// página, o app e o servidor de outra versão precisam que não mude.
    #[test]
    fn vetores_fixos() {
        let maria = ChaveDeEnvelope::da_semente(&[1; 32]);
        let k = chave(3, 0xAA);
        let selado = selar(&maria.publica(), [4; 32], &GRUPO, PersonId(10), &k).unwrap();
        let corpo = cifrar_corpo(
            &k,
            &GRUPO,
            ChannelId(2),
            PersonId(5),
            [1; 12],
            &Conteudo::texto("olá"),
        )
        .unwrap();
        let anexo = cifrar_anexo(&k, [3; 32], b"arquivo").unwrap();
        let convite = selar_convite(&[9; 32], [5; 12], &GRUPO, std::slice::from_ref(&k)).unwrap();
        let midia = k.chave_de_midia();
        let quadro = crate::cifra_de_midia::Cifrador::novo_cego(&midia, 7)
            .cifrar(crate::cifra_de_midia::Carga::Voz, b"opus")
            .unwrap();
        let vistos = [
            ("publica", hex(&maria.publica())),
            ("selado", hex(&selado)),
            ("corpo", corpo),
            ("anexo", hex(&anexo)),
            ("convite", hex(&convite)),
            ("midia", hex(&midia.chave)),
            ("quadro", hex(&quadro)),
        ];
        let esperados = include_str!("../tests/vetores/cego.txt");
        let gerados: String = vistos.iter().map(|(n, v)| format!("{n}\t{v}\n")).collect();
        if std::env::var_os("SEELE_REGERAR_VETORES_CEGOS").is_some() {
            std::fs::write(
                concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vetores/cego.txt"),
                &gerados,
            )
            .unwrap();
            return;
        }
        assert_eq!(gerados, esperados, "o formato cego mudou");
    }
}
