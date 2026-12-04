//! O selo do perfil: o que o serviço de contas assina para dizer que uma
//! pessoa é **Premium**, **Premium · Beta tester** ou **Beta tester** (desde a
//! 2.0.3), e o que o app de quem vê confere antes de desenhar o selo ao lado
//! do nome.
//!
//! O pedido do dono é um selo visível no perfil «que ninguém consegue
//! fingir». Fingir seria escrever o selo no próprio perfil, ou copiar o de
//! outra pessoa; os dois morrem aqui:
//!
//! - **escrever** pede a chave do serviço, que mora na VPS e nunca sai dela;
//! - **copiar** esbarra no resumo da identidade: o selo diz de quem é, o
//!   servidor só o aceita de quem tem aquela chave, e o app de quem vê, quando
//!   conhece a chave da pessoa, confere de novo.
//!
//! # A forma, congelada na versão 1
//!
//! - **Os campos:** [`SeloDoPerfil`], na ordem da declaração.
//! - **A codificação:** postcard, como a [`crate::credencial_premium`]. Os
//!   `u64` em varint, o resumo em 32 bytes crus, o tipo num byte (o ordinal).
//! - **A assinatura:** Ed25519 da **mesma chave do serviço** que assina a
//!   credencial Premium e o apontamento dos nomes, sobre [`ROTULO`] seguido
//!   dos bytes. Os três rótulos divergem no sétimo byte (preso em
//!   `os_tres_rotulos_do_servico_nao_se_encontram`).
//! - **O transporte:** `base64url(bytes) "." base64url(assinatura)`, sem `=`.
//! - **A validade:** [`VALIDADE`] (sete dias), com a mesma
//!   [`FOLGA_DO_RELOGIO`] da credencial. O app renova antes de vencer; quem
//!   vê um selo vencido não desenha nada.
//!
//! # O resumo da identidade, e não a chave
//!
//! O selo viaja no perfil que todos os membros de um servidor recebem. Se
//! levasse a chave pública crua, publicar o selo entregaria a cada membro o
//! **código** da pessoa (`crate::codigo`, que sai da chave e é por onde se
//! liga para ela) — coisa que um servidor em claro nunca mostrou a ninguém.
//! Por isso o campo [`SeloDoPerfil::identidade`] é
//! [`resumo_da_identidade`]: SHA-256 de [`ROTULO_DA_IDENTIDADE`] seguido da
//! chave. Quem tem a chave confere; quem só tem o selo não volta à chave.
//!
//! Os vetores dos testes abaixo foram calculados fora do Rust (o postcard
//! montado à mão, o SHA-256 do `hashlib` e a assinatura pela biblioteca
//! `cryptography` do Python).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// O rótulo que vem antes dos bytes do selo na mensagem assinada.
pub const ROTULO: &[u8] = b"seele/selo-do-perfil/v1";

/// O rótulo que vem antes da chave pública no [`resumo_da_identidade`].
pub const ROTULO_DA_IDENTIDADE: &[u8] = b"seele/selo-do-perfil/identidade/v1";

/// A única versão que este módulo emite e aceita.
pub const VERSAO: u8 = 1;

/// Quanto vale um selo a partir da emissão, em segundos: sete dias.
pub const VALIDADE: u64 = 7 * 24 * 60 * 60;

/// Quanto uma emissão pode estar no futuro do relógio de quem confere: a
/// mesma folga da credencial Premium.
pub const FOLGA_DO_RELOGIO: u64 = crate::credencial_premium::FOLGA_DO_RELOGIO;

/// O maior transporte que se tenta ler, em bytes, antes de alocar
/// (`specs/08-seguranca.md`). O maior selo possível tem 44 bytes (59 em
/// base64url), mais o ponto e os 86 da assinatura: 146.
pub const MAX_TRANSPORTE: usize = 256;

/// Qual selo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TipoDoSelo {
    /// «Premium»: o titular de uma assinatura Premium ou Família que vale.
    Premium,
    /// «Premium · Beta tester»: o mesmo, e da turma beta (por convite ou pelo
    /// administrador). A isenção do uso justo **não** entra no selo: é uma
    /// marca interna do serviço (desenho da turma beta, decisão 1 do dono).
    PremiumBeta,
    /// «Beta tester» (desde a 2.0.3, ordinal 2): da turma, **sem** Premium.
    ///
    /// Acrescentado no fim: um app que só conhece os dois primeiros falha a
    /// leitura (o postcard recusa o ordinal), e um selo que não lê é um
    /// perfil sem selo, calado. Então o app antigo só não desenha o novo.
    Beta,
}

impl TipoDoSelo {
    /// O nome que a casca recebe e lê em voz alta.
    #[must_use]
    pub const fn nome_acessivel(self) -> &'static str {
        match self {
            Self::Premium => "Premium",
            Self::PremiumBeta => "Premium · Beta tester",
            Self::Beta => "Beta tester",
        }
    }

    /// O nome curto que a casca recebe (`data-selo`) e o serviço devolve em
    /// `POST /v1/selo` (`tipo`).
    #[must_use]
    pub const fn texto(self) -> &'static str {
        match self {
            Self::Premium => "premium",
            Self::PremiumBeta => "premium_beta",
            Self::Beta => "beta",
        }
    }

    /// Se o selo é da turma beta (o que dá a moldura Prisma, o canal beta e
    /// o carimbo da bancada).
    #[must_use]
    pub const fn e_da_turma(self) -> bool {
        matches!(self, Self::PremiumBeta | Self::Beta)
    }
}

/// O selo, como ele é codificado e assinado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeloDoPerfil {
    /// Sempre [`VERSAO`].
    pub versao: u8,
    /// O [`resumo_da_identidade`] da chave pública Ed25519 da pessoa.
    pub identidade: [u8; 32],
    /// Qual selo.
    pub tipo: TipoDoSelo,
    /// Quando foi emitido, em segundos Unix.
    pub emitido_em: u64,
    /// Até quando vale, em segundos Unix, exclusive.
    pub valido_ate: u64,
}

/// Por que um texto não é um selo que vale agora.
///
/// Quem vê não diz nada em nenhum dos casos: um selo que não confere é um
/// perfil sem selo. Os nomes servem aos testes, ao registro e a quem emite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SeloInvalido {
    /// Grande demais, sem o ponto, ou com base64url que não lê.
    #[error("o texto não tem a forma de um selo")]
    Forma,
    /// A assinatura não é do serviço que quem confere conhece.
    #[error("a assinatura do selo não confere")]
    Assinatura,
    /// Os bytes assinados não são um selo (ou sobram bytes no fim).
    #[error("os bytes do selo não leem")]
    Codificacao,
    /// Uma versão que este módulo não conhece.
    #[error("a versão {versao} do selo não é conhecida")]
    Versao {
        /// A versão que veio.
        versao: u8,
    },
    /// Diz valer mais que [`VALIDADE`], ou acabar antes de começar.
    #[error("a validade do selo está fora do contrato")]
    Validade,
    /// Emitido no futuro, além de [`FOLGA_DO_RELOGIO`].
    #[error("o selo ainda não vale")]
    AindaNaoVale,
    /// Passou de `valido_ate`.
    #[error("o selo venceu")]
    Vencido,
    /// O selo é de outra pessoa.
    #[error("o selo é de outra identidade")]
    OutraIdentidade,
}

/// O resumo da chave pública que o selo leva: SHA-256 de
/// [`ROTULO_DA_IDENTIDADE`] seguido dos 32 bytes da chave.
#[must_use]
pub fn resumo_da_identidade(chave_publica: &[u8; 32]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(ROTULO_DA_IDENTIDADE);
    hash.update(chave_publica);
    hash.finalize().into()
}

impl SeloDoPerfil {
    /// Um selo da pessoa dona de `chave_publica`, do `tipo`, emitido `agora` e
    /// valendo [`VALIDADE`].
    #[must_use]
    pub fn novo(chave_publica: &[u8; 32], tipo: TipoDoSelo, agora: u64) -> Self {
        Self {
            versao: VERSAO,
            identidade: resumo_da_identidade(chave_publica),
            tipo,
            emitido_em: agora,
            valido_ate: agora.saturating_add(VALIDADE),
        }
    }

    /// Os bytes postcard do selo: o que se assina, depois de [`ROTULO`].
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        // Uma struct de tamanho fixo, sem mapa nem sequência: o postcard só
        // falharia sem memória.
        postcard::to_allocvec(self).unwrap_or_default()
    }

    /// Assina com a chave do serviço e devolve o transporte.
    #[must_use]
    pub fn emitir(&self, chave_do_servico: &SigningKey) -> String {
        let bytes = self.bytes();
        let assinatura = chave_do_servico.sign(&mensagem(&bytes));
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&bytes),
            URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
        )
    }

    /// Se o selo é da pessoa dona de `chave_publica`.
    #[must_use]
    pub fn e_de(&self, chave_publica: &[u8; 32]) -> bool {
        self.identidade == resumo_da_identidade(chave_publica)
    }

    /// Lê e confere um transporte contra a chave pública do serviço, no
    /// instante `agora` (segundos Unix): assinatura, forma e relógio. **Não**
    /// diz de quem é: para isso, [`Self::conferir_de`].
    ///
    /// # Errors
    ///
    /// [`SeloInvalido`], menos [`SeloInvalido::OutraIdentidade`].
    pub fn conferir(
        transporte: &str,
        chave_do_servico: &[u8; 32],
        agora: u64,
    ) -> Result<Self, SeloInvalido> {
        let selo = Self::conferir_assinatura(transporte, chave_do_servico)?;
        if selo.emitido_em > agora.saturating_add(FOLGA_DO_RELOGIO) {
            return Err(SeloInvalido::AindaNaoVale);
        }
        if agora >= selo.valido_ate {
            return Err(SeloInvalido::Vencido);
        }
        Ok(selo)
    }

    /// [`Self::conferir`], e mais: que o selo é da pessoa dona de
    /// `chave_publica`.
    ///
    /// # Errors
    ///
    /// [`SeloInvalido`].
    pub fn conferir_de(
        transporte: &str,
        chave_do_servico: &[u8; 32],
        chave_publica: &[u8; 32],
        agora: u64,
    ) -> Result<Self, SeloInvalido> {
        let selo = Self::conferir(transporte, chave_do_servico, agora)?;
        if !selo.e_de(chave_publica) {
            return Err(SeloInvalido::OutraIdentidade);
        }
        Ok(selo)
    }

    /// Lê e confere a assinatura e a forma, sem olhar o relógio.
    ///
    /// # Errors
    ///
    /// [`SeloInvalido`], menos [`SeloInvalido::AindaNaoVale`],
    /// [`SeloInvalido::Vencido`] e [`SeloInvalido::OutraIdentidade`].
    pub fn conferir_assinatura(
        transporte: &str,
        chave_do_servico: &[u8; 32],
    ) -> Result<Self, SeloInvalido> {
        let (bytes, assinatura) = partes(transporte)?;
        let chave =
            VerifyingKey::from_bytes(chave_do_servico).map_err(|_| SeloInvalido::Assinatura)?;
        chave
            .verify_strict(&mensagem(&bytes), &Signature::from_bytes(&assinatura))
            .map_err(|_| SeloInvalido::Assinatura)?;
        Self::ler_bytes(&bytes)
    }

    /// **Só a forma, sem a assinatura**: o que o servidor confere antes de
    /// guardar o selo de uma pessoa. O servidor não conhece a chave do
    /// serviço (nem precisa: quem vê confere a assinatura); ele só recusa o
    /// selo que diz ser de outra identidade que não a da sessão que o
    /// publica — [`Self::e_de`] sobre o que esta função devolve.
    ///
    /// # Errors
    ///
    /// [`SeloInvalido::Forma`], [`SeloInvalido::Codificacao`],
    /// [`SeloInvalido::Versao`] ou [`SeloInvalido::Validade`].
    pub fn ler_sem_conferir(transporte: &str) -> Result<Self, SeloInvalido> {
        let (bytes, _) = partes(transporte)?;
        Self::ler_bytes(&bytes)
    }

    fn ler_bytes(bytes: &[u8]) -> Result<Self, SeloInvalido> {
        let (selo, resto) =
            postcard::take_from_bytes::<Self>(bytes).map_err(|_| SeloInvalido::Codificacao)?;
        if !resto.is_empty() {
            return Err(SeloInvalido::Codificacao);
        }
        if selo.versao != VERSAO {
            return Err(SeloInvalido::Versao {
                versao: selo.versao,
            });
        }
        if selo.valido_ate <= selo.emitido_em || selo.valido_ate - selo.emitido_em > VALIDADE {
            return Err(SeloInvalido::Validade);
        }
        Ok(selo)
    }
}

/// Os bytes e a assinatura de um transporte, sem conferir nada além da forma.
fn partes(transporte: &str) -> Result<(Vec<u8>, [u8; 64]), SeloInvalido> {
    if transporte.len() > MAX_TRANSPORTE {
        return Err(SeloInvalido::Forma);
    }
    let (bytes, assinatura) = transporte.split_once('.').ok_or(SeloInvalido::Forma)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(bytes)
        .map_err(|_| SeloInvalido::Forma)?;
    let assinatura: [u8; 64] = URL_SAFE_NO_PAD
        .decode(assinatura)
        .map_err(|_| SeloInvalido::Forma)?
        .try_into()
        .map_err(|_| SeloInvalido::Forma)?;
    Ok((bytes, assinatura))
}

/// O que a chave do serviço assina: [`ROTULO`] seguido dos bytes.
fn mensagem(bytes: &[u8]) -> Vec<u8> {
    let mut mensagem = Vec::with_capacity(ROTULO.len() + bytes.len());
    mensagem.extend_from_slice(ROTULO);
    mensagem.extend_from_slice(bytes);
    mensagem
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::credencial_premium::chave_publica_do_texto;

    /// A semente de teste do serviço: 32 bytes `0x07`, a mesma da credencial.
    const SEMENTE: [u8; 32] = [7; 32];

    /// A pública da [`SEMENTE`], calculada pelo `cryptography` do Python.
    const PUBLICA: &str = "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw";

    /// A pública da pessoa de teste (semente de 32 bytes `0x05`).
    const DA_PESSOA: &str = "bnoc3Smwt4_ROvTFWY_v9O8qlxZuPKby5Pv8zYBQW_E";

    /// O [`resumo_da_identidade`] de [`DA_PESSOA`], pelo `hashlib`.
    const RESUMO: &str = "22af4c0c1f1d43bbec089bb4d2c551b92b31bda12151402137a7510e36d7c4a9";

    /// O selo Premium de [`DA_PESSOA`], emitido em 1 796 342 400 (03/12/2026,
    /// 00:00 UTC) e valendo sete dias.
    const VETOR: &str = "ASKvTAwfHUO77AibtNLFUbkrMb2hIVFAITenUQ4218SpAICFyNgGgPrs2AY.\
                         ow4zGiys3vnLWvyZUPfA2vfngYHs8vvuHpYjnABkvB65Fuiq-i74m-VeO1yTYpM4zTwBYKSeo4R1mL30f_l4CA";

    /// O mesmo, do tipo Premium · Beta tester (ordinal 1).
    const VETOR_BETA: &str = "ASKvTAwfHUO77AibtNLFUbkrMb2hIVFAITenUQ4218SpAYCFyNgGgPrs2AY.\
                              TQzyG_1wf3XNTQJFBqNvUE6jl8NUIObhuQ75qVitWw4ctVMFfNjF7w7lbePHiTdNF01to9rtZu_An1zFXo4QCA";

    /// O mesmo, do tipo Beta tester (ordinal 2, desde a 2.0.3), pelo mesmo
    /// `cryptography` do Python.
    const VETOR_SO_BETA: &str = "ASKvTAwfHUO77AibtNLFUbkrMb2hIVFAITenUQ4218SpAoCFyNgGgPrs2AY.\
                                 Fuf2G2z18dc7r6KZihecSkZWLeTq0YsM_lmwY1-ks8X-dAvzoalIlbVM8wZ5j9HV_WhtrrHBwQP0W8Fs8SE7DA";

    const EMITIDO: u64 = 1_796_342_400;

    fn chave() -> SigningKey {
        SigningKey::from_bytes(&SEMENTE)
    }

    fn publica() -> [u8; 32] {
        chave_publica_do_texto(PUBLICA).unwrap()
    }

    fn da_pessoa() -> [u8; 32] {
        chave_publica_do_texto(DA_PESSOA).unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn o_resumo_e_o_do_hashlib() {
        assert_eq!(hex(&resumo_da_identidade(&da_pessoa())), RESUMO);
        assert_eq!(
            chave_publica_do_texto(DA_PESSOA).unwrap(),
            SigningKey::from_bytes(&[5; 32]).verifying_key().to_bytes()
        );
    }

    #[test]
    fn emitir_da_os_vetores_calculados_fora_do_rust() {
        let premium = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Premium, EMITIDO);
        assert_eq!(premium.emitir(&chave()), VETOR);
        let beta = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::PremiumBeta, EMITIDO);
        assert_eq!(beta.emitir(&chave()), VETOR_BETA);
        let so_beta = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Beta, EMITIDO);
        assert_eq!(so_beta.emitir(&chave()), VETOR_SO_BETA);
    }

    #[test]
    fn o_beta_e_o_ordinal_2_e_confere() {
        assert_eq!(
            SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Beta, EMITIDO)
                .bytes()
                .get(33),
            Some(&2)
        );
        let selo =
            SeloDoPerfil::conferir_de(VETOR_SO_BETA, &publica(), &da_pessoa(), EMITIDO).unwrap();
        assert_eq!(selo.tipo, TipoDoSelo::Beta);
        assert_eq!(TipoDoSelo::Beta.nome_acessivel(), "Beta tester");
        assert_eq!(
            [
                TipoDoSelo::Premium,
                TipoDoSelo::PremiumBeta,
                TipoDoSelo::Beta
            ]
            .map(TipoDoSelo::texto),
            ["premium", "premium_beta", "beta"]
        );
        assert!(!TipoDoSelo::Premium.e_da_turma());
        assert!(TipoDoSelo::PremiumBeta.e_da_turma() && TipoDoSelo::Beta.e_da_turma());
    }

    #[test]
    fn um_ordinal_depois_do_beta_nao_le() {
        // O que um app da 2.0.3 faz com um tipo que só chega numa versão
        // futura: não lê, e o perfil fica sem selo.
        let mut bytes = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Beta, EMITIDO).bytes();
        *bytes.get_mut(33).unwrap() = 3;
        let assinatura = chave().sign(&mensagem(&bytes));
        let futuro = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&bytes),
            URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
        );
        assert_eq!(
            SeloDoPerfil::conferir(&futuro, &publica(), EMITIDO),
            Err(SeloInvalido::Codificacao)
        );
    }

    #[test]
    fn o_postcard_e_o_montado_a_mao() {
        let mut esperado = vec![1_u8];
        esperado.extend_from_slice(&resumo_da_identidade(&da_pessoa()));
        esperado.push(0);
        // 1 796 342 400 e 1 796 947 200 em varint.
        esperado.extend_from_slice(&[0x80, 0x85, 0xC8, 0xD8, 0x06]);
        esperado.extend_from_slice(&[0x80, 0xFA, 0xEC, 0xD8, 0x06]);
        assert_eq!(
            SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Premium, EMITIDO).bytes(),
            esperado
        );
    }

    #[test]
    fn assina_e_confere_os_dois_tipos() {
        let premium = SeloDoPerfil::conferir_de(VETOR, &publica(), &da_pessoa(), EMITIDO).unwrap();
        assert_eq!(premium.tipo, TipoDoSelo::Premium);
        assert_eq!(premium.valido_ate, EMITIDO + VALIDADE);
        let beta =
            SeloDoPerfil::conferir_de(VETOR_BETA, &publica(), &da_pessoa(), EMITIDO + 10).unwrap();
        assert_eq!(beta.tipo, TipoDoSelo::PremiumBeta);
        assert_eq!(
            TipoDoSelo::PremiumBeta.nome_acessivel(),
            "Premium · Beta tester"
        );
    }

    #[test]
    fn outra_identidade_nao_confere() {
        let outra = SigningKey::from_bytes(&[6; 32]).verifying_key().to_bytes();
        assert_eq!(
            SeloDoPerfil::conferir_de(VETOR, &publica(), &outra, EMITIDO),
            Err(SeloInvalido::OutraIdentidade)
        );
        // Sem perguntar de quem é, a assinatura e o relógio ainda conferem.
        assert!(SeloDoPerfil::conferir(VETOR, &publica(), EMITIDO).is_ok());
    }

    #[test]
    fn vencido_nao_confere() {
        assert_eq!(
            SeloDoPerfil::conferir(VETOR, &publica(), EMITIDO + VALIDADE),
            Err(SeloInvalido::Vencido)
        );
        assert!(SeloDoPerfil::conferir(VETOR, &publica(), EMITIDO + VALIDADE - 1).is_ok());
        assert!(SeloDoPerfil::conferir(VETOR, &publica(), EMITIDO - FOLGA_DO_RELOGIO).is_ok());
        assert_eq!(
            SeloDoPerfil::conferir(VETOR, &publica(), EMITIDO - FOLGA_DO_RELOGIO - 1),
            Err(SeloInvalido::AindaNaoVale)
        );
    }

    #[test]
    fn chave_errada_nao_confere() {
        let outra = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
        assert_eq!(
            SeloDoPerfil::conferir(VETOR, &outra, EMITIDO),
            Err(SeloInvalido::Assinatura)
        );
        // A credencial Premium é da mesma chave e não é um selo.
        let credencial = crate::credencial_premium::CredencialPremium::nova(
            da_pessoa(),
            crate::credencial_premium::Direitos {
                servidores_na_vps: 2,
                chamadas_pela_vps: true,
                nomes: 2,
            },
            EMITIDO,
        )
        .emitir(&chave());
        assert!(SeloDoPerfil::conferir(&credencial, &publica(), EMITIDO).is_err());
    }

    #[test]
    fn rotulo_errado_nao_confere() {
        // Os mesmos bytes, assinados sob o rótulo da credencial Premium.
        let bytes = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Premium, EMITIDO).bytes();
        for rotulo in [
            crate::credencial_premium::ROTULO,
            crate::nome_do_servidor::ROTULO_DA_RESOLUCAO,
            b"".as_slice(),
        ] {
            let mut assinado = rotulo.to_vec();
            assinado.extend_from_slice(&bytes);
            let assinatura = chave().sign(&assinado);
            let transporte = format!(
                "{}.{}",
                URL_SAFE_NO_PAD.encode(&bytes),
                URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
            );
            assert_eq!(
                SeloDoPerfil::conferir(&transporte, &publica(), EMITIDO),
                Err(SeloInvalido::Assinatura)
            );
        }
    }

    #[test]
    fn um_byte_trocado_nao_confere() {
        let (bytes, assinatura) = VETOR.split_once('.').unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(bytes).unwrap();
        // Premium vira Beta tester.
        *bytes.get_mut(33).unwrap() = 1;
        let adulterado = format!("{}.{assinatura}", URL_SAFE_NO_PAD.encode(&bytes));
        assert_eq!(
            SeloDoPerfil::conferir(&adulterado, &publica(), EMITIDO),
            Err(SeloInvalido::Assinatura)
        );
        // O servidor, que não confere a assinatura, ainda o lê; quem vê, não.
        assert!(SeloDoPerfil::ler_sem_conferir(&adulterado).is_ok());
    }

    #[test]
    fn recusa_versao_desconhecida_validade_longa_e_bytes_sobrando() {
        let base = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::Premium, EMITIDO);
        let mut outra = base;
        outra.versao = 2;
        assert_eq!(
            SeloDoPerfil::conferir(&outra.emitir(&chave()), &publica(), EMITIDO),
            Err(SeloInvalido::Versao { versao: 2 })
        );
        let mut longa = base;
        longa.valido_ate = EMITIDO + VALIDADE + 1;
        assert_eq!(
            SeloDoPerfil::conferir(&longa.emitir(&chave()), &publica(), EMITIDO),
            Err(SeloInvalido::Validade)
        );
        let mut bytes = base.bytes();
        bytes.push(0);
        let assinatura = chave().sign(&mensagem(&bytes));
        let sobrando = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&bytes),
            URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
        );
        assert_eq!(
            SeloDoPerfil::conferir(&sobrando, &publica(), EMITIDO),
            Err(SeloInvalido::Codificacao)
        );
    }

    #[test]
    fn recusa_textos_sem_a_forma() {
        for texto in [
            "",
            "sem-ponto",
            "a.b",
            "AQ==.AQ",
            &"A".repeat(MAX_TRANSPORTE + 1),
            &format!("{VETOR}="),
        ] {
            assert_eq!(
                SeloDoPerfil::conferir(texto, &publica(), EMITIDO),
                Err(SeloInvalido::Forma),
                "{texto}"
            );
            assert_eq!(
                SeloDoPerfil::ler_sem_conferir(texto),
                Err(SeloInvalido::Forma),
                "{texto}"
            );
        }
    }

    #[test]
    fn o_maior_selo_cabe_no_teto_do_transporte() {
        let mut maior = SeloDoPerfil::novo(&da_pessoa(), TipoDoSelo::PremiumBeta, u64::MAX - 1);
        maior.valido_ate = u64::MAX;
        assert!(maior.emitir(&chave()).len() <= MAX_TRANSPORTE);
    }

    #[test]
    fn os_tres_rotulos_do_servico_nao_se_encontram() {
        let outros = [
            crate::credencial_premium::ROTULO,
            crate::nome_do_servidor::ROTULO_DA_RESOLUCAO,
        ];
        for outro in outros {
            assert!(!ROTULO.starts_with(outro) && !outro.starts_with(ROTULO));
        }
    }
}
