//! A credencial Premium: o que o serviço de contas assina para dizer que uma
//! conta tem direito, e o que a frota, o repasse e o app conferem.
//!
//! O desenho de hospedagem, nomes e Premium (`docs/superpowers/specs/
//! 2026-12-03-hospedagem-nomes-e-premium-design.md`, pedaço B) põe a forma e a
//! conferência **num lugar só**, este módulo, para quatro leitores: o serviço
//! de contas, que emite; a frota (pedaço C), que cria servidores só para quem
//! a apresenta; o repasse em modo de serviço (pedaço D), que só abre uma
//! ligação para quem tem `chamadas_pela_vps`; e o app (pedaço F), que decide
//! se mostra o degrau Premium.
//!
//! # A forma, congelada na versão 1
//!
//! - **Os campos:** [`CredencialPremium`], na ordem da declaração.
//! - **A codificação:** postcard. Os `u64` vão em varint, a chave da conta em
//!   32 bytes crus, o `bool` num byte (0 ou 1).
//! - **A assinatura:** Ed25519 da chave **do serviço** (não da pessoa) sobre
//!   [`ROTULO`] seguido dos bytes. A chave do serviço mora num arquivo da VPS
//!   e nunca vai ao repositório; a pública é publicada no `planos.toml`, e
//!   quem confere a recebe por configuração ([`chave_publica_do_texto`]).
//! - **O transporte:** `base64url(bytes) "." base64url(assinatura)`, sem `=`
//!   (o motor `URL_SAFE_NO_PAD`, que recusa bits sobrando no fim: cada
//!   credencial tem uma escrita só).
//! - **A validade:** curta, [`VALIDADE`] (uma hora). Quem confere aceita uma
//!   emissão até [`FOLGA_DO_RELOGIO`] no futuro, pelo relógio torto de um
//!   aparelho, e recusa uma credencial que diga valer mais que [`VALIDADE`].
//!
//! # Por que a chave do serviço, e não um rótulo em `assinatura.rs`
//!
//! Os rótulos de [`crate::assinatura`] separam o que a **mesma chave da
//! pessoa** assina. Aqui quem assina é outra chave, que só assina duas coisas:
//! esta credencial e o apontamento de um nome
//! ([`crate::nome_do_servidor::mensagem_assinada`]). Os dois rótulos
//! (`seele/credencial-premium/v1` e `seele/nome/v1`) divergem no sétimo byte,
//! então nenhum é prefixo do outro; preso em
//! `os_dois_rotulos_do_servico_nao_se_encontram`.
//!
//! Os vetores dos testes abaixo foram calculados fora do Rust (o postcard
//! montado à mão e a assinatura pela biblioteca `cryptography` do Python).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

/// O rótulo que vem antes dos bytes da credencial na mensagem assinada.
pub const ROTULO: &[u8] = b"seele/credencial-premium/v1";

/// A única versão que este módulo emite e aceita.
pub const VERSAO: u8 = 1;

/// Quanto vale uma credencial a partir da emissão, em segundos: uma hora.
pub const VALIDADE: u64 = 60 * 60;

/// Quanto uma emissão pode estar no futuro do relógio de quem confere, em
/// segundos: o relógio de um aparelho anda torto.
pub const FOLGA_DO_RELOGIO: u64 = 2 * 60;

/// O maior transporte que se tenta ler, em bytes, antes de alocar
/// (`specs/08-seguranca.md`). A maior credencial possível tem 56 bytes
/// (75 em base64url), mais o ponto e os 86 da assinatura: 162.
pub const MAX_TRANSPORTE: usize = 256;

/// O que a assinatura dá a quem a tem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Direitos {
    /// Quantos servidores a pessoa pode ter na VPS do SEELE.
    pub servidores_na_vps: u8,
    /// Se as chamadas pessoais podem passar pelo retransmissor do SEELE.
    pub chamadas_pela_vps: bool,
    /// Quantos nomes personalizados estão incluídos.
    pub nomes: u8,
}

impl Direitos {
    /// Se há algum direito. Uma conta sem nenhum não recebe credencial.
    #[must_use]
    pub fn algum(&self) -> bool {
        self.servidores_na_vps > 0 || self.chamadas_pela_vps || self.nomes > 0
    }
}

/// A credencial, como ela é codificada e assinada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredencialPremium {
    /// Sempre [`VERSAO`].
    pub versao: u8,
    /// A chave pública Ed25519 da identidade da conta.
    pub conta: [u8; 32],
    /// O que a conta pode.
    pub direitos: Direitos,
    /// Quando foi emitida, em segundos Unix.
    pub emitida_em: u64,
    /// Até quando vale, em segundos Unix, exclusive.
    pub vale_ate: u64,
}

/// Por que um texto não é uma credencial que vale agora.
///
/// Uma casca decide a frase de cada caso (ADR 0012). Só [`Self::Vencida`] e
/// [`Self::AindaNaoVale`] pedem uma credencial nova; as outras dizem que o
/// texto não veio do serviço que quem confere conhece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CredencialInvalida {
    /// Grande demais, sem o ponto, ou com base64url que não lê.
    #[error("o texto não tem a forma de uma credencial")]
    Forma,
    /// A assinatura não é do serviço que quem confere conhece.
    #[error("a assinatura da credencial não confere")]
    Assinatura,
    /// Os bytes assinados não são uma credencial (ou sobram bytes no fim).
    #[error("os bytes da credencial não leem")]
    Codificacao,
    /// Uma versão que este módulo não conhece.
    #[error("a versão {versao} da credencial não é conhecida")]
    Versao {
        /// A versão que veio.
        versao: u8,
    },
    /// Diz valer mais que [`VALIDADE`], ou acabar antes de começar.
    #[error("a validade da credencial está fora do contrato")]
    Validade,
    /// Emitida no futuro, além de [`FOLGA_DO_RELOGIO`].
    #[error("a credencial ainda não vale")]
    AindaNaoVale,
    /// Passou de `vale_ate`.
    #[error("a credencial venceu")]
    Vencida,
}

/// A chave pública escrita num texto que não é uma chave Ed25519.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("o texto não é uma chave pública Ed25519 em base64url")]
pub struct ChavePublicaInvalida;

impl CredencialPremium {
    /// Uma credencial da `conta`, com os `direitos`, emitida `agora` e valendo
    /// [`VALIDADE`].
    #[must_use]
    pub fn nova(conta: [u8; 32], direitos: Direitos, agora: u64) -> Self {
        Self {
            versao: VERSAO,
            conta,
            direitos,
            emitida_em: agora,
            vale_ate: agora.saturating_add(VALIDADE),
        }
    }

    /// Os bytes postcard da credencial: o que se assina, depois de [`ROTULO`].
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

    /// Lê e confere um transporte contra a chave pública do serviço, no
    /// instante `agora` (segundos Unix).
    ///
    /// # Errors
    ///
    /// [`CredencialInvalida`], que diz qual dos casos é.
    pub fn conferir(
        transporte: &str,
        chave_do_servico: &[u8; 32],
        agora: u64,
    ) -> Result<Self, CredencialInvalida> {
        let credencial = Self::conferir_assinatura(transporte, chave_do_servico)?;
        if credencial.emitida_em > agora.saturating_add(FOLGA_DO_RELOGIO) {
            return Err(CredencialInvalida::AindaNaoVale);
        }
        if agora >= credencial.vale_ate {
            return Err(CredencialInvalida::Vencida);
        }
        Ok(credencial)
    }

    /// Lê e confere a assinatura e a forma, sem olhar o relógio: para quem
    /// quer mostrar uma credencial vencida, e para os testes.
    ///
    /// # Errors
    ///
    /// [`CredencialInvalida`], menos [`CredencialInvalida::AindaNaoVale`] e
    /// [`CredencialInvalida::Vencida`].
    pub fn conferir_assinatura(
        transporte: &str,
        chave_do_servico: &[u8; 32],
    ) -> Result<Self, CredencialInvalida> {
        if transporte.len() > MAX_TRANSPORTE {
            return Err(CredencialInvalida::Forma);
        }
        let (bytes, assinatura) = transporte
            .split_once('.')
            .ok_or(CredencialInvalida::Forma)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(bytes)
            .map_err(|_| CredencialInvalida::Forma)?;
        let assinatura: [u8; 64] = URL_SAFE_NO_PAD
            .decode(assinatura)
            .map_err(|_| CredencialInvalida::Forma)?
            .try_into()
            .map_err(|_| CredencialInvalida::Forma)?;
        let chave = VerifyingKey::from_bytes(chave_do_servico)
            .map_err(|_| CredencialInvalida::Assinatura)?;
        chave
            .verify_strict(&mensagem(&bytes), &Signature::from_bytes(&assinatura))
            .map_err(|_| CredencialInvalida::Assinatura)?;
        let (credencial, resto) = postcard::take_from_bytes::<Self>(&bytes)
            .map_err(|_| CredencialInvalida::Codificacao)?;
        if !resto.is_empty() {
            return Err(CredencialInvalida::Codificacao);
        }
        if credencial.versao != VERSAO {
            return Err(CredencialInvalida::Versao {
                versao: credencial.versao,
            });
        }
        if credencial.vale_ate <= credencial.emitida_em
            || credencial.vale_ate - credencial.emitida_em > VALIDADE
        {
            return Err(CredencialInvalida::Validade);
        }
        Ok(credencial)
    }
}

/// O que a chave do serviço assina: [`ROTULO`] seguido dos bytes.
fn mensagem(bytes: &[u8]) -> Vec<u8> {
    let mut mensagem = Vec::with_capacity(ROTULO.len() + bytes.len());
    mensagem.extend_from_slice(ROTULO);
    mensagem.extend_from_slice(bytes);
    mensagem
}

/// A chave pública do serviço como o `planos.toml` a publica: os 32 bytes em
/// base64url, sem `=` (43 caracteres).
#[must_use]
pub fn chave_publica_em_texto(chave: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(chave)
}

/// Lê a chave pública do serviço escrita por [`chave_publica_em_texto`], e
/// confere que ela é um ponto Ed25519.
///
/// # Errors
///
/// [`ChavePublicaInvalida`].
pub fn chave_publica_do_texto(texto: &str) -> Result<[u8; 32], ChavePublicaInvalida> {
    let bytes: [u8; 32] = URL_SAFE_NO_PAD
        .decode(texto.trim())
        .map_err(|_| ChavePublicaInvalida)?
        .try_into()
        .map_err(|_| ChavePublicaInvalida)?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| ChavePublicaInvalida)?;
    Ok(bytes)
}

/// **A chave pública do serviço de contas oficial**, em base64url sem `=`
/// (como o `planos.toml` a publica). A variável de
/// `seele_core::conta::premium::VARIAVEL_DA_CHAVE` passa à frente dela (o
/// teste contra outro serviço).
///
/// É a de `https://contas.seele.sh`, gerada na própria VPS em 04/12/2026
/// (`/var/lib/seele-contas/servico.chave`), com o backup cifrado fora dela
/// (`docs/implantar-contas.md`, «O backup»): perder a privada muda esta
/// pública, e todo app publicado deixa de aceitar credencial, nome e selo.
///
/// Mora aqui, e não no núcleo, porque a página do navegador (`seele-web`)
/// também confere os selos do perfil, e ela não lê variável de ambiente.
pub const CHAVE_DO_SERVICO_OFICIAL: Option<&str> =
    Some("9HFhHCyXaS5h-siKS-QJtd4Sxlh9m9Rmwr7GWHfhcb8");

/// A [`CHAVE_DO_SERVICO_OFICIAL`] lida, ou `None` sem ela (ou com um texto
/// que não é chave).
#[must_use]
pub fn chave_oficial() -> Option<[u8; 32]> {
    CHAVE_DO_SERVICO_OFICIAL.and_then(|texto| chave_publica_do_texto(texto).ok())
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A semente de teste do serviço: 32 bytes `0x07`.
    const SEMENTE: [u8; 32] = [7; 32];

    /// A pública da [`SEMENTE`], calculada pelo `cryptography` do Python.
    const PUBLICA: &str = "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw";

    /// A credencial de `[9; 32]`, 2 servidores, chamadas e 2 nomes, emitida em
    /// 1 796 342 400 (03/12/2026, 00:00 UTC) e valendo uma hora.
    const VETOR: &str = "AQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJAgECgIXI2AaQocjYBg.\
                         OvVY4Q3w9KlBhNjucaABHKjoYrjHGZShM6afvCr9RiYEhbDoqRIL3CQHq50s6k3-C1jXtLYpRDlINYSQujwkDg";

    const EMITIDA: u64 = 1_796_342_400;

    fn chave() -> SigningKey {
        SigningKey::from_bytes(&SEMENTE)
    }

    fn publica() -> [u8; 32] {
        chave_publica_do_texto(PUBLICA).unwrap()
    }

    fn a_do_vetor() -> CredencialPremium {
        CredencialPremium::nova(
            [9; 32],
            Direitos {
                servidores_na_vps: 2,
                chamadas_pela_vps: true,
                nomes: 2,
            },
            EMITIDA,
        )
    }

    #[test]
    fn a_publica_da_semente_e_a_do_vetor() {
        assert_eq!(
            chave_publica_em_texto(&chave().verifying_key().to_bytes()),
            PUBLICA
        );
    }

    #[test]
    fn emitir_da_o_vetor_calculado_fora_do_rust() {
        assert_eq!(a_do_vetor().emitir(&chave()), VETOR);
    }

    #[test]
    fn o_postcard_e_o_montado_a_mao() {
        let mut esperado = vec![1_u8];
        esperado.extend_from_slice(&[9; 32]);
        esperado.extend_from_slice(&[2, 1, 2]);
        // 1 796 342 400 e 1 796 346 000 em varint.
        esperado.extend_from_slice(&[0x80, 0x85, 0xC8, 0xD8, 0x06]);
        esperado.extend_from_slice(&[0x90, 0xA1, 0xC8, 0xD8, 0x06]);
        assert_eq!(a_do_vetor().bytes(), esperado);
    }

    #[test]
    fn o_vetor_confere_dentro_da_validade() {
        let lida = CredencialPremium::conferir(VETOR, &publica(), EMITIDA + 10).unwrap();
        assert_eq!(lida, a_do_vetor());
        assert_eq!(lida.vale_ate, EMITIDA + VALIDADE);
    }

    #[test]
    fn vence_no_fim_da_validade() {
        assert_eq!(
            CredencialPremium::conferir(VETOR, &publica(), EMITIDA + VALIDADE),
            Err(CredencialInvalida::Vencida)
        );
        assert!(CredencialPremium::conferir(VETOR, &publica(), EMITIDA + VALIDADE - 1).is_ok());
    }

    #[test]
    fn aceita_o_relogio_torto_dentro_da_folga() {
        assert!(CredencialPremium::conferir(VETOR, &publica(), EMITIDA - FOLGA_DO_RELOGIO).is_ok());
        assert_eq!(
            CredencialPremium::conferir(VETOR, &publica(), EMITIDA - FOLGA_DO_RELOGIO - 1),
            Err(CredencialInvalida::AindaNaoVale)
        );
    }

    #[test]
    fn outra_chave_nao_confere() {
        let outra = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
        assert_eq!(
            CredencialPremium::conferir(VETOR, &outra, EMITIDA),
            Err(CredencialInvalida::Assinatura)
        );
    }

    #[test]
    fn um_byte_trocado_nao_confere() {
        let (bytes, assinatura) = VETOR.split_once('.').unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(bytes).unwrap();
        // Três nomes em vez de dois.
        *bytes.get_mut(35).unwrap() = 3;
        let adulterada = format!("{}.{assinatura}", URL_SAFE_NO_PAD.encode(&bytes));
        assert_eq!(
            CredencialPremium::conferir(&adulterada, &publica(), EMITIDA),
            Err(CredencialInvalida::Assinatura)
        );
    }

    #[test]
    fn recusa_versao_desconhecida_e_validade_longa_mesmo_assinadas() {
        let mut outra = a_do_vetor();
        outra.versao = 2;
        assert_eq!(
            CredencialPremium::conferir(&outra.emitir(&chave()), &publica(), EMITIDA),
            Err(CredencialInvalida::Versao { versao: 2 })
        );
        let mut longa = a_do_vetor();
        longa.vale_ate = EMITIDA + VALIDADE + 1;
        assert_eq!(
            CredencialPremium::conferir(&longa.emitir(&chave()), &publica(), EMITIDA),
            Err(CredencialInvalida::Validade)
        );
        let mut ao_contrario = a_do_vetor();
        ao_contrario.vale_ate = EMITIDA;
        assert_eq!(
            CredencialPremium::conferir(&ao_contrario.emitir(&chave()), &publica(), EMITIDA),
            Err(CredencialInvalida::Validade)
        );
    }

    #[test]
    fn recusa_bytes_sobrando_mesmo_assinados() {
        let mut bytes = a_do_vetor().bytes();
        bytes.push(0);
        let assinatura = chave().sign(&mensagem(&bytes));
        let transporte = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&bytes),
            URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
        );
        assert_eq!(
            CredencialPremium::conferir(&transporte, &publica(), EMITIDA),
            Err(CredencialInvalida::Codificacao)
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
                CredencialPremium::conferir(texto, &publica(), EMITIDA),
                Err(CredencialInvalida::Forma),
                "{texto}"
            );
        }
    }

    #[test]
    fn a_chave_publica_recusa_o_que_nao_e_chave() {
        assert_eq!(chave_publica_do_texto("curta"), Err(ChavePublicaInvalida));
        assert_eq!(
            chave_publica_do_texto(&URL_SAFE_NO_PAD.encode([0_u8; 31])),
            Err(ChavePublicaInvalida)
        );
    }

    #[test]
    fn os_dois_rotulos_do_servico_nao_se_encontram() {
        let nome = crate::nome_do_servidor::ROTULO_DA_RESOLUCAO;
        assert!(!ROTULO.starts_with(nome) && !nome.starts_with(ROTULO));
    }

    #[test]
    fn sem_direito_nenhum_nao_ha_algum() {
        assert!(!Direitos::default().algum());
        assert!(a_do_vetor().direitos.algum());
    }
}
