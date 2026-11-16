//! **Quem atendeu é a sala deste código?** A conta, uma só, do desktop e do
//! navegador (ADR 0068).
//!
//! Quem liga pelo código só sabe o código; a sala é a chave Ed25519 da pessoa.
//! O DTLS do WebRTC não negocia Ed25519, então a sala fecha o DTLS com um
//! certificado efêmero e, como primeira mensagem do `ctl` (a `0x03` do enlace,
//! a «apresentação»), manda a chave dela e uma assinatura sobre a impressão
//! desse DTLS (`seele_proto::assinatura::apresentacao_da_sala`). A conferência,
//! nesta ordem:
//!
//! 1. os 96 bytes ([`APRESENTACAO_DA_SALA_LEN`]) e a assinatura da chave sobre
//!    a impressão que **o DTLS desta conexão** mostrou — nunca sobre uma que a
//!    sala diga: é isso que prova que quem tem a chave é quem está do outro
//!    lado deste DTLS, e que uma apresentação copiada de outra conexão não vale
//!    aqui;
//! 2. o código contra a chave;
//! 3. quando já houve uma ligação completa, o pino da chave inteira: 256 bits,
//!    e não os 75 do código (ADR 0060, «Força»).
//!
//! # Por que a assinatura é passada de fora
//!
//! Este crate só depende do protocolo (a linha dele em
//! `xtask/src/check_deps.rs`), e o `seele-proto` não verifica Ed25519. Os dois
//! que chamam já têm o `ed25519-dalek` (`seele_core::confere_codigo` e
//! `seele_web::ligacao`), e passam o `verify_strict` dele em
//! [`confere_apresentacao`]. O resto da conta — o tamanho, a mensagem que se
//! assina, o código, o pino e qual recusa é qual — mora só aqui.

use seele_proto::codigo::Codigo;

/// Os bytes da apresentação de uma sala: a chave Ed25519 e a assinatura.
pub const APRESENTACAO_DA_SALA_LEN: usize = 32 + 64;

/// Por que quem atendeu não é a sala deste código.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaDoCodigo {
    /// A apresentação não traz uma chave Ed25519 que assine este DTLS: não é
    /// uma sala pessoal, ou é uma que não prova estar desta conexão.
    #[error("quem atendeu não apresentou a chave de uma pessoa; esperado {esperado}")]
    NaoEhChaveDePessoa {
        /// O código que quem liga digitou.
        esperado: Codigo,
    },
    /// A chave de quem atendeu tem outro código.
    #[error("quem atendeu não é o dono deste código: esperado {esperado}, veio {veio}")]
    CodigoNaoBate {
        /// O código que quem liga digitou.
        esperado: Codigo,
        /// O código da chave que quem atendeu apresentou.
        veio: Codigo,
    },
    /// O código bate, e a chave não é a que ficou pinada na primeira ligação.
    /// São 75 bits contra 256: é alguém que achou uma chave com o mesmo código.
    #[error("alguém tentou se passar pelo dono do código {codigo}")]
    SePassouPor {
        /// O código de quem se passou.
        codigo: Codigo,
    },
}

/// Confere a apresentação da sala de `esperado` contra a impressão DTLS
/// **desta** conexão. Devolve a chave de quem atendeu, que é o que quem disca
/// pina depois de uma ligação completa.
///
/// - `pino`: a impressão da chave pinada
///   (`seele_proto::transport::key_fingerprint`), quando já houve uma ligação
///   completa.
/// - `assinatura_confere(chave, mensagem, assinatura)`: o `verify_strict` do
///   Ed25519 de quem chama. `false` também para uma chave que não é ponto
///   válido.
///
/// # Errors
///
/// [`FalhaDoCodigo`], dizendo qual dos três casos foi. Uma apresentação de
/// tamanho errado, uma chave que não é ponto válido ou uma assinatura que não
/// confere são todas [`FalhaDoCodigo::NaoEhChaveDePessoa`]: em nenhuma delas há
/// uma pessoa provada do outro lado.
pub fn confere_apresentacao(
    esperado: Codigo,
    pino: Option<&str>,
    apresentacao: &[u8],
    impressao_dtls: &[u8; 32],
    assinatura_confere: impl FnOnce(&[u8; 32], &[u8], &[u8; 64]) -> bool,
) -> Result<[u8; 32], FalhaDoCodigo> {
    let nao_e = FalhaDoCodigo::NaoEhChaveDePessoa { esperado };
    if apresentacao.len() != APRESENTACAO_DA_SALA_LEN {
        return Err(nao_e);
    }
    let (chave, assinatura) = apresentacao.split_at(32);
    let chave: [u8; 32] = chave.try_into().map_err(|_| nao_e.clone())?;
    let assinatura: [u8; 64] = assinatura.try_into().map_err(|_| nao_e.clone())?;
    let mensagem = seele_proto::assinatura::apresentacao_da_sala(impressao_dtls);
    if !assinatura_confere(&chave, &mensagem, &assinatura) {
        return Err(nao_e);
    }
    let veio = Codigo::da_chave(&chave);
    if veio != esperado {
        return Err(FalhaDoCodigo::CodigoNaoBate { esperado, veio });
    }
    // Depois da primeira ligação completa, a conferência é a chave inteira, e
    // não os 75 bits do código.
    if pino.is_some_and(|pino| pino != seele_proto::transport::key_fingerprint(&chave)) {
        return Err(FalhaDoCodigo::SePassouPor { codigo: veio });
    }
    Ok(chave)
}

#[cfg(test)]
mod testes {
    //! A ordem e as recusas, com uma «assinatura» de mentira: este crate não
    //! tem Ed25519. A assinatura de verdade é conferida nos testes de quem a
    //! passa (`seele_core::confere_codigo`, `seele_web::ligacao`).

    use super::*;

    const CHAVE: [u8; 32] = [42; 32];
    const DTLS: [u8; 32] = [5; 32];

    /// A «assinatura» de mentira: os 64 primeiros bytes da mensagem, repetidos
    /// se faltar. Só confere se foi feita sobre a mesma mensagem.
    fn assina(mensagem: &[u8]) -> [u8; 64] {
        std::array::from_fn(|i| mensagem[i % mensagem.len()])
    }

    fn confere(_chave: &[u8; 32], mensagem: &[u8], assinatura: &[u8; 64]) -> bool {
        assina(mensagem) == *assinatura
    }

    fn apresentacao(chave: [u8; 32], dtls: &[u8; 32]) -> Vec<u8> {
        let mut bytes = chave.to_vec();
        bytes.extend_from_slice(&assina(&seele_proto::assinatura::apresentacao_da_sala(
            dtls,
        )));
        bytes
    }

    #[test]
    fn a_sala_certa_sobre_este_dtls_passa() {
        assert_eq!(
            confere_apresentacao(
                Codigo::da_chave(&CHAVE),
                None,
                &apresentacao(CHAVE, &DTLS),
                &DTLS,
                confere
            ),
            Ok(CHAVE)
        );
    }

    #[test]
    fn a_assinatura_e_sobre_a_impressao_desta_conexao() {
        let esperado = Codigo::da_chave(&CHAVE);
        assert_eq!(
            confere_apresentacao(
                esperado,
                None,
                &apresentacao(CHAVE, &[6; 32]),
                &DTLS,
                confere
            ),
            Err(FalhaDoCodigo::NaoEhChaveDePessoa { esperado }),
            "uma apresentação assinada para outro DTLS passou"
        );
    }

    #[test]
    fn tamanho_errado_nao_e_uma_sala_e_nem_chega_a_assinatura() {
        let esperado = Codigo::da_chave(&CHAVE);
        let mut longa = apresentacao(CHAVE, &DTLS);
        longa.push(0);
        for bytes in [&[][..], &longa[..APRESENTACAO_DA_SALA_LEN - 1], &longa[..]] {
            assert_eq!(
                confere_apresentacao(esperado, None, bytes, &DTLS, |_, _, _| {
                    panic!("conferiu a assinatura de {} bytes", bytes.len())
                }),
                Err(FalhaDoCodigo::NaoEhChaveDePessoa { esperado })
            );
        }
    }

    #[test]
    fn o_codigo_errado_diz_os_dois() {
        let esperado = Codigo::da_chave(&[7; 32]);
        assert_eq!(
            confere_apresentacao(esperado, None, &apresentacao(CHAVE, &DTLS), &DTLS, confere),
            Err(FalhaDoCodigo::CodigoNaoBate {
                esperado,
                veio: Codigo::da_chave(&CHAVE),
            })
        );
    }

    #[test]
    fn com_o_pino_da_mesma_chave_passa_e_com_o_de_outra_se_passou_por() {
        let codigo = Codigo::da_chave(&CHAVE);
        let certo = seele_proto::transport::key_fingerprint(&CHAVE);
        assert_eq!(
            confere_apresentacao(
                codigo,
                Some(&certo),
                &apresentacao(CHAVE, &DTLS),
                &DTLS,
                confere
            ),
            Ok(CHAVE)
        );
        let de_outra = seele_proto::transport::key_fingerprint(&[9; 32]);
        assert_eq!(
            confere_apresentacao(
                codigo,
                Some(&de_outra),
                &apresentacao(CHAVE, &DTLS),
                &DTLS,
                confere
            ),
            Err(FalhaDoCodigo::SePassouPor { codigo }),
            "uma chave diferente da pinada passou só porque o código batia"
        );
    }
}
