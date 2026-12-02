//! Os tipos do fio 15 que viajam dentro das mensagens da nuvem: a voz e a
//! tela pelo SFU da Cloudflare de quem hospeda (desenho «tela pela nuvem»,
//! 02/12/2026; plano, parte N3).
//!
//! As mensagens moram em [`crate::control`], no fim das listas; aqui ficam as
//! faixas, o motivo da nuvem ter saído e os tetos. A ordem das variantes de
//! cada enum é a do fio: acrescentar só no fim, e com o portão de quem manda.
//!
//! # Os tetos
//!
//! Um quadro de controle tem no máximo [`crate::control::MAX_FRAME_LEN`]
//! (16 KiB), e ele não sobe aqui: é o que toda build da linha 2 aloca antes de
//! ler. O SDP fica com [`MAX_SDP_LEN`], o que sobra dele depois de
//! [`MAX_FAIXAS_POR_MENSAGEM`] faixas com o `mid` no teto e a maior pessoa
//! (`o_pior_caso_cabe_num_quadro`, em `control.rs`). Uma oferta maior que isso
//! (muitas faixas numa renegociação só) se divide em mais de uma assinatura.

use serde::{Deserialize, Serialize};

use crate::control::{check_bounds, ControlError};
use crate::ids::PersonId;

/// O maior SDP (oferta ou resposta) de uma mensagem da nuvem, em bytes: 15 KiB,
/// o que cabe em [`crate::control::MAX_FRAME_LEN`] junto com as faixas.
pub const MAX_SDP_LEN: usize = 15 * 1024;

/// Quantas faixas (ou `mid`s) uma mensagem da nuvem leva, no máximo.
pub const MAX_FAIXAS_POR_MENSAGEM: usize = 32;

/// O maior `mid` de uma faixa, em bytes. O `str0m` e o navegador numeram os
/// `mid`s (`"0"`, `"1"`, …); 16 bytes é folga.
pub const MAX_MID_LEN: usize = 16;

/// O que uma faixa da nuvem leva. Diz a quem recebe o que fazer com ela (a
/// cadeia da voz, o palco da tela, o da câmera) e qual [`crate::cifra_de_midia::Carga`]
/// decifrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TipoDeFaixa {
    /// A voz de uma pessoa, em Opus.
    Voz,
    /// A tela compartilhada, em H.264.
    Tela,
    /// A câmera, em H.264. Uma pessoa transmite tela **ou** câmera (ADR 0067).
    Camera,
    /// O som da tela compartilhada, em Opus.
    SomDaTela,
}

impl TipoDeFaixa {
    /// A carga desta faixa, para a cifra do grupo.
    #[must_use]
    pub const fn carga(self) -> crate::cifra_de_midia::Carga {
        match self {
            Self::Voz | Self::SomDaTela => crate::cifra_de_midia::Carga::Voz,
            Self::Tela | Self::Camera => crate::cifra_de_midia::Carga::Video,
        }
    }
}

/// Uma faixa que um membro pede para publicar
/// ([`crate::control::ClientMessage::NuvemPublicar`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaixaPublicada {
    /// O `mid` da faixa na oferta de quem publica.
    pub mid: String,
    /// O que ela leva.
    pub tipo: TipoDeFaixa,
}

/// Uma faixa de outra pessoa que quem hospeda assinou para este membro
/// ([`crate::control::ServerMessage::NuvemAssinar`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaixaAssinada {
    /// O `mid` da faixa na sessão de quem recebe.
    pub mid: String,
    /// De quem ela é: a Cloudflare não sabe, quem hospeda diz.
    pub pessoa: PersonId,
    /// O que ela leva.
    pub tipo: TipoDeFaixa,
    /// O remetente com que quem publica cifra esta faixa: o que quem recebe
    /// passa a [`crate::cifra_de_midia::Decifrador::decifrar`]. É o mesmo
    /// que quem hospeda deu a quem publica em [`RemetenteDaFaixa`].
    pub remetente: u32,
}

/// O remetente que quem hospeda deu a uma faixa publicada
/// ([`crate::control::ServerMessage::NuvemPublicada`]): quem publica cifra a
/// faixa com [`crate::cifra_de_midia::Cifrador::novo`] e ele.
///
/// **Um remetente nunca se repete sob a mesma chave.** O nonce da cifra é o
/// remetente seguido do contador, e o contador de um cifrador novo começa do
/// zero: reaproveitar um remetente (uma reconexão, uma tela reaberta) repetiria
/// o nonce. Quem atribui é o
/// [`crate::cifra_de_midia::AtribuidorDeRemetentes`] de quem hospeda, que só
/// recomeça numa época nova.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemetenteDaFaixa {
    /// O `mid` da faixa na oferta de quem publica.
    pub mid: String,
    /// O remetente dela.
    pub remetente: u32,
}

/// Por que a nuvem saiu ([`crate::control::ServerMessage::NuvemDesligada`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MotivoDaNuvem {
    /// O uso do mês chegou a 90% do teto que quem hospeda escolheu.
    Cota,
    /// A Cloudflare respondeu erro ou sumiu.
    Falha,
    /// Quem hospeda desligou a nuvem, ou esqueceu a credencial.
    Desligada,
}

/// Um SDP: até [`MAX_SDP_LEN`] bytes, e não vazio.
pub(crate) fn check_sdp(sdp: &str) -> Result<(), ControlError> {
    check_bounds("sdp", sdp.len(), MAX_SDP_LEN)?;
    if sdp.is_empty() {
        return Err(ControlError::FieldOutOfRange { field: "sdp" });
    }
    Ok(())
}

/// Uma lista de faixas: até [`MAX_FAIXAS_POR_MENSAGEM`], cada `mid` com até
/// [`MAX_MID_LEN`] bytes, não vazio e sem caractere de controle.
pub(crate) fn check_faixas<'a>(
    mids: impl Iterator<Item = &'a str>,
    quantas: usize,
) -> Result<(), ControlError> {
    check_bounds("faixas", quantas, MAX_FAIXAS_POR_MENSAGEM)?;
    for mid in mids {
        check_bounds("mid", mid.len(), MAX_MID_LEN)?;
        if mid.is_empty() || mid.chars().any(char::is_control) {
            return Err(ControlError::FieldOutOfRange { field: "mid" });
        }
    }
    Ok(())
}

/// **A voz calada que mantém a faixa viva na nuvem** (N7; decisão do
/// coordenador, 02/12/2026, vale para a página e para o app).
///
/// A Cloudflare só assina uma faixa que já tem pacotes (`empty_track_error`),
/// e a voz do produto passa por um portão: com aperte-para-falar, quem não
/// fala não manda nada, e ninguém conseguiria assiná-lo. Com o portão fechado,
/// quem publica a voz manda este quadro (cifrado como qualquer outro) a cada
/// [`INTERVALO_DA_VOZ_CALADA_MS`], como o DTX do Opus faz.
///
/// É um pacote Opus só com o byte de configuração (TOC: CELT, banda cheia,
/// 20 ms, mono, um quadro), sem quadro nenhum: a RFC 6716 (§3.2.1) diz que um
/// quadro de tamanho zero é DTX ou perda, e o decodificador oculta.
pub const QUADRO_DA_VOZ_CALADA: [u8; 1] = [0xF8];

/// De quanto em quanto tempo sai a [`QUADRO_DA_VOZ_CALADA`] com o portão
/// fechado. Metade do intervalo do DTX do Opus (400 ms), porque quem ouve
/// toma 800 ms sem pacote em nenhuma voz assinada por queda da nuvem: a 200
/// ms, uma queda falsa pede quatro pacotes perdidos seguidos (~1 em um milhão
/// a 3% de perda), e a 400 ms bastava um (decisão do coordenador,
/// 02/12/2026). O custo: ~0,1 GB/h numa sala de 10 calados.
pub const INTERVALO_DA_VOZ_CALADA_MS: u32 = 200;

/// **Quanto silêncio da nuvem é queda**, em ms, com **duas ou mais** vozes
/// assinadas (decisão do coordenador, 02/12/2026): com a voz calada a cada
/// [`INTERVALO_DA_VOZ_CALADA_MS`], toda faixa de voz assinada manda alguma
/// coisa; nenhum pacote em nenhuma faixa assinada por este tempo é a nuvem que
/// sumiu, e o membro manda `NuvemCaiu` e volta ao caminho de hoje. Com uma voz
/// só, o limiar é [`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`]. Aqui para a página
/// (`seele-web-cifra`) e o app lerem os mesmos números.
pub const SILENCIO_QUE_E_QUEDA_MS: u32 = 800;

/// **Quanto silêncio da nuvem é queda com UMA voz assinada só**, em ms
/// (decisão do coordenador, 02/12/2026). Uma pessoa só pode calar por
/// conta própria: o WebKit para a própria voz por ~1,0–1,1 s ao aplicar a
/// renegociação que assina uma tela (medido na bancada `nuvem-na-pagina.cjs`;
/// a conferir no Safari real, ADR 0075), e quem a assina sozinho veria a nuvem
/// cair. Com duas ou mais, todas caladas juntas é a nuvem, e vale
/// [`SILENCIO_QUE_E_QUEDA_MS`].
pub const SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS: u32 = 1500;

/// Se um quadro de voz decifrado é a voz calada (ou um DTX de até dois
/// bytes): quem recebe não o toca nem acende «quem está falando» por ele.
#[must_use]
pub const fn e_voz_calada(opus: &[u8]) -> bool {
    opus.len() <= 2
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cifra_de_midia::Carga;

    #[test]
    fn a_voz_e_o_som_da_tela_sao_voz_e_a_tela_e_a_camera_sao_video() {
        assert_eq!(TipoDeFaixa::Voz.carga(), Carga::Voz);
        assert_eq!(TipoDeFaixa::SomDaTela.carga(), Carga::Voz);
        assert_eq!(TipoDeFaixa::Tela.carga(), Carga::Video);
        assert_eq!(TipoDeFaixa::Camera.carga(), Carga::Video);
    }

    #[test]
    fn a_voz_calada_e_um_pacote_opus_sem_quadro_e_a_fala_nao_e_calada() {
        assert!(e_voz_calada(&QUADRO_DA_VOZ_CALADA));
        assert!(e_voz_calada(&[]));
        // O TOC diz um quadro só (código 0): sem bytes depois dele, o quadro
        // tem tamanho zero.
        assert_eq!(QUADRO_DA_VOZ_CALADA[0] & 0b11, 0);
        // Um Opus de fala tem dezenas de bytes.
        assert!(!e_voz_calada(&[0x78, 1, 2, 3, 4, 5, 6, 7]));
    }

    #[test]
    fn um_mid_com_controle_e_recusado() {
        assert!(matches!(
            check_faixas(["a\n"].into_iter(), 1),
            Err(ControlError::FieldOutOfRange { field: "mid" })
        ));
    }
}
