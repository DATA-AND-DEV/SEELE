//! O selo do servidor: o que o serviço de contas assina para dizer que um
//! **servidor** é de uma conta Premium, e o que o app confere antes de pôr o
//! brilho no cartão dele na tela inicial (escolha do dono de 04/12, efeito B
//! da proposta do t17p).
//!
//! # Por que um selo do servidor, e não o selo do perfil do dono
//!
//! O [`crate::selo_do_perfil`] diz que uma **pessoa** é Premium. Quem é o
//! dono de um servidor, porém, quem diz é o próprio servidor: um servidor
//! mal-intencionado apontaria como dono um membro Premium dele. Não forja
//! Premium, mas atribui errado — e, na tela inicial, sem sessão, nem haveria
//! a quem perguntar.
//!
//! Este selo amarra o tipo ao **código do servidor**
//! ([`crate::codigo_do_servidor`]), que sai da impressão do certificado que o
//! app confere ao conectar. O servidor não entra na conta: quem assina é o
//! serviço, e quem diz de que código se trata é o certificado.
//!
//! # A forma, congelada na versão 1
//!
//! - **Os campos:** [`SeloDoServidor`], na ordem da declaração.
//! - **A codificação:** postcard, como o selo do perfil. O código vai nos 20
//!   símbolos da forma de exibição sem hífens, em ASCII maiúsculo (20 bytes
//!   crus); o tipo num byte (o ordinal de [`TipoDoSelo`]); os `u64` em varint.
//! - **A assinatura:** Ed25519 da **mesma chave do serviço** que assina a
//!   credencial Premium, o apontamento dos nomes e o selo do perfil, sobre
//!   [`ROTULO`] seguido dos bytes. Os quatro rótulos não são prefixo um do
//!   outro (preso em `os_quatro_rotulos_do_servico_nao_se_encontram`).
//! - **O transporte:** `base64url(bytes) "." base64url(assinatura)`, sem `=`.
//! - **A validade:** [`VALIDADE`] (um dia: curta, para o brilho sumir logo de
//!   quem deixou de ser Premium), com a mesma [`FOLGA_DO_RELOGIO`] da
//!   credencial. Vencido, nada de brilho.
//!
//! Os vetores dos testes abaixo foram calculados fora do Rust (o postcard
//! montado à mão e a assinatura pela biblioteca `cryptography` do Python).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::codigo_do_servidor::{CodigoDoServidor, SIMBOLOS};
pub use crate::selo_do_perfil::{SeloInvalido, TipoDoSelo};

/// O rótulo que vem antes dos bytes do selo na mensagem assinada.
pub const ROTULO: &[u8] = b"seele/selo-do-servidor/v1";

/// A única versão que este módulo emite e aceita.
pub const VERSAO: u8 = 1;

/// Quanto vale um selo a partir da emissão, em segundos: um dia.
pub const VALIDADE: u64 = 24 * 60 * 60;

/// Quanto uma emissão pode estar no futuro do relógio de quem confere: a
/// mesma folga da credencial Premium.
pub const FOLGA_DO_RELOGIO: u64 = crate::credencial_premium::FOLGA_DO_RELOGIO;

/// O maior transporte que se tenta ler, em bytes, antes de alocar
/// (`specs/08-seguranca.md`). O maior selo possível tem 42 bytes (56 em
/// base64url), mais o ponto e os 86 da assinatura: 143.
pub const MAX_TRANSPORTE: usize = 256;

/// O selo, como ele é codificado e assinado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeloDoServidor {
    /// Sempre [`VERSAO`].
    pub versao: u8,
    /// O código do servidor: os 20 símbolos da forma de exibição, sem
    /// hífens, em ASCII maiúsculo.
    pub codigo: [u8; SIMBOLOS],
    /// Qual selo.
    pub tipo: TipoDoSelo,
    /// Quando foi emitido, em segundos Unix.
    pub emitido_em: u64,
    /// Até quando vale, em segundos Unix, exclusive.
    pub valido_ate: u64,
}

/// Os 20 símbolos de `codigo` em ASCII, sem hífens.
fn simbolos(codigo: &CodigoDoServidor) -> [u8; SIMBOLOS] {
    let mut saida = [0_u8; SIMBOLOS];
    for (destino, simbolo) in saida
        .iter_mut()
        .zip(codigo.to_string().bytes().filter(|b| *b != b'-'))
    {
        *destino = simbolo;
    }
    saida
}

impl SeloDoServidor {
    /// Um selo do servidor de código `codigo`, do `tipo`, emitido `agora` e
    /// valendo [`VALIDADE`].
    #[must_use]
    pub fn novo(codigo: &CodigoDoServidor, tipo: TipoDoSelo, agora: u64) -> Self {
        Self {
            versao: VERSAO,
            codigo: simbolos(codigo),
            tipo,
            emitido_em: agora,
            valido_ate: agora.saturating_add(VALIDADE),
        }
    }

    /// O código do servidor que o selo leva. Sempre `Some` num selo que saiu
    /// de [`Self::novo`] ou de uma conferência.
    #[must_use]
    pub fn codigo_do_servidor(&self) -> Option<CodigoDoServidor> {
        let texto = std::str::from_utf8(&self.codigo).ok()?;
        let codigo = CodigoDoServidor::ler(texto).ok()?;
        // Só a forma canônica: a leitura aceita minúsculas e O por 0, e os
        // bytes assinados têm de ser um só para cada código.
        (simbolos(&codigo) == self.codigo).then_some(codigo)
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

    /// Se o selo é do servidor de código `codigo`.
    #[must_use]
    pub fn e_de(&self, codigo: &CodigoDoServidor) -> bool {
        self.codigo == simbolos(codigo)
    }

    /// Lê e confere um transporte contra a chave pública do serviço, no
    /// instante `agora` (segundos Unix): assinatura, forma e relógio. **Não**
    /// diz de que servidor é: para isso, [`Self::conferir_de`].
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

    /// [`Self::conferir`], e mais: que o selo é do servidor de código
    /// `codigo` — o que o app tirou da impressão que ele mesmo conferiu.
    /// [`SeloInvalido::OutraIdentidade`] é o selo de outro servidor.
    ///
    /// # Errors
    ///
    /// [`SeloInvalido`].
    pub fn conferir_de(
        transporte: &str,
        chave_do_servico: &[u8; 32],
        codigo: &CodigoDoServidor,
        agora: u64,
    ) -> Result<Self, SeloInvalido> {
        let selo = Self::conferir(transporte, chave_do_servico, agora)?;
        if !selo.e_de(codigo) {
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

    fn ler_bytes(bytes: &[u8]) -> Result<Self, SeloInvalido> {
        let (selo, resto) =
            postcard::take_from_bytes::<Self>(bytes).map_err(|_| SeloInvalido::Codificacao)?;
        if !resto.is_empty() || selo.codigo_do_servidor().is_none() {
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

    /// A semente de teste do serviço: 32 bytes `0x07`, a mesma da credencial
    /// e do selo do perfil.
    const SEMENTE: [u8; 32] = [7; 32];

    /// A pública da [`SEMENTE`], calculada pelo `cryptography` do Python.
    const PUBLICA: &str = "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw";

    /// O código de teste (o mesmo dos testes dos nomes).
    const CODIGO: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";

    /// O selo Premium de [`CODIGO`], emitido em 1 796 342 400 (03/12/2026,
    /// 00:00 UTC) e valendo um dia.
    const VETOR: &str = "ATdKWUZQMEdKVjlTUloyRTFBVkZZAICFyNgGgKjN2AY.\
                         Y7dxM1KAjHrQ0CtVkgZ45TL8okgSkiAmzuYCXj_teSzNrcGOgTAqTBfh6EjYp4RHhJ2wHaFIzX_7dIyAjbdIBw";

    /// O mesmo, do tipo Premium · Beta tester.
    const VETOR_BETA: &str = "ATdKWUZQMEdKVjlTUloyRTFBVkZZAYCFyNgGgKjN2AY.\
                              l86CAXaYlHtWrd_FScykf4hy7w58GC-pK2oQ-NX9zji-DZebp7D3iTtzkyq7ytglwdTbCRlUYBKhGKtntzduBw";

    const EMITIDO: u64 = 1_796_342_400;

    fn chave() -> SigningKey {
        SigningKey::from_bytes(&SEMENTE)
    }

    fn publica() -> [u8; 32] {
        chave_publica_do_texto(PUBLICA).unwrap()
    }

    fn codigo() -> CodigoDoServidor {
        CodigoDoServidor::ler(CODIGO).unwrap()
    }

    #[test]
    fn emitir_da_os_vetores_calculados_fora_do_rust() {
        let premium = SeloDoServidor::novo(&codigo(), TipoDoSelo::Premium, EMITIDO);
        assert_eq!(premium.emitir(&chave()), VETOR);
        let beta = SeloDoServidor::novo(&codigo(), TipoDoSelo::PremiumBeta, EMITIDO);
        assert_eq!(beta.emitir(&chave()), VETOR_BETA);
    }

    #[test]
    fn o_postcard_e_o_montado_a_mao() {
        let mut esperado = vec![1_u8];
        esperado.extend_from_slice(b"7JYFP0GJV9SRZ2E1AVFY");
        esperado.push(0);
        // 1 796 342 400 e 1 796 428 800 em varint.
        esperado.extend_from_slice(&[0x80, 0x85, 0xC8, 0xD8, 0x06]);
        esperado.extend_from_slice(&[0x80, 0xA8, 0xCD, 0xD8, 0x06]);
        assert_eq!(
            SeloDoServidor::novo(&codigo(), TipoDoSelo::Premium, EMITIDO).bytes(),
            esperado
        );
    }

    #[test]
    fn assina_e_confere_os_dois_tipos() {
        let premium = SeloDoServidor::conferir_de(VETOR, &publica(), &codigo(), EMITIDO).unwrap();
        assert_eq!(premium.tipo, TipoDoSelo::Premium);
        assert_eq!(premium.valido_ate, EMITIDO + VALIDADE);
        assert_eq!(premium.codigo_do_servidor(), Some(codigo()));
        let beta =
            SeloDoServidor::conferir_de(VETOR_BETA, &publica(), &codigo(), EMITIDO + 10).unwrap();
        assert_eq!(beta.tipo, TipoDoSelo::PremiumBeta);
    }

    #[test]
    fn o_selo_de_outro_servidor_nao_confere() {
        let outro = CodigoDoServidor::da_impressao(&[1; 32]);
        assert_eq!(
            SeloDoServidor::conferir_de(VETOR, &publica(), &outro, EMITIDO),
            Err(SeloInvalido::OutraIdentidade)
        );
        // O código lido de outra escrita é o mesmo código.
        let minusculo = CodigoDoServidor::ler(&CODIGO.replace('-', "").to_lowercase()).unwrap();
        assert!(SeloDoServidor::conferir_de(VETOR, &publica(), &minusculo, EMITIDO).is_ok());
    }

    #[test]
    fn vencido_nao_confere() {
        assert_eq!(
            SeloDoServidor::conferir(VETOR, &publica(), EMITIDO + VALIDADE),
            Err(SeloInvalido::Vencido)
        );
        assert!(SeloDoServidor::conferir(VETOR, &publica(), EMITIDO + VALIDADE - 1).is_ok());
        assert!(SeloDoServidor::conferir(VETOR, &publica(), EMITIDO - FOLGA_DO_RELOGIO).is_ok());
        assert_eq!(
            SeloDoServidor::conferir(VETOR, &publica(), EMITIDO - FOLGA_DO_RELOGIO - 1),
            Err(SeloInvalido::AindaNaoVale)
        );
    }

    #[test]
    fn chave_errada_ou_outro_documento_do_servico_nao_confere() {
        let outra = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
        assert_eq!(
            SeloDoServidor::conferir(VETOR, &outra, EMITIDO),
            Err(SeloInvalido::Assinatura)
        );
        // Um selo do perfil é da mesma chave e não é um selo de servidor.
        let pessoa = SigningKey::from_bytes(&[5; 32]).verifying_key().to_bytes();
        let do_perfil =
            crate::selo_do_perfil::SeloDoPerfil::novo(&pessoa, TipoDoSelo::Premium, EMITIDO)
                .emitir(&chave());
        assert!(SeloDoServidor::conferir(&do_perfil, &publica(), EMITIDO).is_err());
    }

    #[test]
    fn rotulo_errado_nao_confere() {
        // Os mesmos bytes, assinados sob os rótulos dos outros documentos.
        let bytes = SeloDoServidor::novo(&codigo(), TipoDoSelo::Premium, EMITIDO).bytes();
        for rotulo in [
            crate::credencial_premium::ROTULO,
            crate::nome_do_servidor::ROTULO_DA_RESOLUCAO,
            crate::selo_do_perfil::ROTULO,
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
                SeloDoServidor::conferir(&transporte, &publica(), EMITIDO),
                Err(SeloInvalido::Assinatura)
            );
        }
    }

    #[test]
    fn um_byte_trocado_nao_confere() {
        let (bytes, assinatura) = VETOR.split_once('.').unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(bytes).unwrap();
        // Premium vira Beta tester.
        *bytes.get_mut(21).unwrap() = 1;
        let adulterado = format!("{}.{assinatura}", URL_SAFE_NO_PAD.encode(&bytes));
        assert_eq!(
            SeloDoServidor::conferir(&adulterado, &publica(), EMITIDO),
            Err(SeloInvalido::Assinatura)
        );
    }

    /// Assina `bytes` crus sob o rótulo certo: o que só o serviço faria.
    fn assinado(bytes: &[u8]) -> String {
        let assinatura = chave().sign(&mensagem(bytes));
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(bytes),
            URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
        )
    }

    #[test]
    fn recusa_versao_validade_longa_bytes_sobrando_e_codigo_torto() {
        let base = SeloDoServidor::novo(&codigo(), TipoDoSelo::Premium, EMITIDO);
        let mut outra = base;
        outra.versao = 2;
        assert_eq!(
            SeloDoServidor::conferir(&outra.emitir(&chave()), &publica(), EMITIDO),
            Err(SeloInvalido::Versao { versao: 2 })
        );
        let mut longa = base;
        longa.valido_ate = EMITIDO + VALIDADE + 1;
        assert_eq!(
            SeloDoServidor::conferir(&longa.emitir(&chave()), &publica(), EMITIDO),
            Err(SeloInvalido::Validade)
        );
        let mut bytes = base.bytes();
        bytes.push(0);
        assert_eq!(
            SeloDoServidor::conferir(&assinado(&bytes), &publica(), EMITIDO),
            Err(SeloInvalido::Codificacao)
        );
        // Um código fora da forma canônica (minúsculo), ou com o verificador
        // errado, não é código de selo, mesmo assinado.
        for torto in [b"7jyfp0gjv9srz2e1avfy", b"7JYFP0GJV9SRZ2E1AVFZ"] {
            let mut selo = base;
            selo.codigo = *torto;
            assert_eq!(
                SeloDoServidor::conferir(&selo.emitir(&chave()), &publica(), EMITIDO),
                Err(SeloInvalido::Codificacao)
            );
        }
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
                SeloDoServidor::conferir(texto, &publica(), EMITIDO),
                Err(SeloInvalido::Forma),
                "{texto}"
            );
        }
    }

    #[test]
    fn o_maior_selo_cabe_no_teto_do_transporte() {
        let mut maior = SeloDoServidor::novo(&codigo(), TipoDoSelo::PremiumBeta, u64::MAX - 1);
        maior.valido_ate = u64::MAX;
        assert!(maior.emitir(&chave()).len() <= MAX_TRANSPORTE);
    }

    #[test]
    fn os_quatro_rotulos_do_servico_nao_se_encontram() {
        let outros = [
            crate::credencial_premium::ROTULO,
            crate::nome_do_servidor::ROTULO_DA_RESOLUCAO,
            crate::selo_do_perfil::ROTULO,
        ];
        for outro in outros {
            assert!(!ROTULO.starts_with(outro) && !outro.starts_with(ROTULO));
        }
    }
}
