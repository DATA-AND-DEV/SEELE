//! Opus, configured the way `specs/03-audio.md` asks, and nothing else.
//!
//! Task M1.5. The configuration is small but every field in it is a decision
//! somebody argued about, and leaving it inline at the call site meant those
//! decisions were invisible and would be re-made — differently — by the second
//! caller.
//!
//! # The settings, and why each one
//!
//! | | | |
//! |---|---|---|
//! | 48 kHz, mono | `specs/03-audio.md` | the pipeline's rate; anything else resamples twice |
//! | `Application::Voip` | `specs/03-audio.md` | optimises for speech, not music |
//! | 20 ms frames | `specs/03-audio.md` | the latency budget in ADR 0009 is built on it |
//! | DTX on | `specs/03-audio.md` | silence costs nothing on the wire |
//! | in-band FEC **on** for speech, expected loss 10% | ADR 0070 (emends 0010) | measured on 01/12/2026: same bytes per packet, and a lost frame comes back from the next packet instead of from PLC |
//!
//! # Why it lives here and not in the caller
//!
//! It did live in the caller — `seele-core::voice` — until M5, which meant
//! `seele-core` depended on `shiguredo_opus` directly while `seele-audio`, whose
//! whole job is audio, did not own the codec. Nothing broke, because there was
//! one caller. The second one is the mobile shell in M6.

use shiguredo_opus::{
    Application, Decoder, DecoderConfig, Encoder, EncoderConfig, FrameDuration, InbandFec,
};

use crate::{FRAME_SAMPLES, SAMPLE_RATE_HZ};

/// Default encoder bitrate — the top band.
///
/// The top and not the middle: the controller in [`crate::bitrate`] starts here
/// and comes down on evidence, which is what "adaptativo" means in
/// `specs/03-audio.md`. Starting in the middle out of caution and never rising
/// is the behaviour this replaced — see ADR 0036.
pub const DEFAULT_BITRATE_BPS: u32 = 48_000;

/// Bottom of the range `specs/03-audio.md` declares.
pub const MIN_BITRATE_BPS: u32 = 16_000;

/// Top of the range `specs/03-audio.md` declares.
///
/// **This was 64 000, and the spec always said 48.** The old value carried a doc
/// line crediting ADR 0010 with having "narrowed" the range; ADR 0010 is about
/// in-band FEC and says nothing about bitrate. The number and the sentence were
/// both wrong, and both are gone. See ADR 0036.
///
/// **Re-exported, and declared in `seele_proto::transport`.** The server counts
/// what a room costs and needs the worst case a client can send, but it never
/// decodes Opus (spec 04) and does not depend on this crate (ADR 0002). Two
/// copies of the number would be two ceilings drifting apart; the one that
/// survives is the one both sides can see. See ADR 0038.
pub use seele_proto::transport::MAX_BITRATE_BPS;

/// O bitrate do som de uma transmissão de tela.
///
/// Fora da faixa de voz de `specs/03-audio.md` de propósito: aquilo é fala, e
/// isto é o que a máquina toca, música e jogo. A 96 kbps o Opus em modo
/// `Audio` é transparente para quase todo material mono; são 240 bytes por
/// pacote de 20 ms, e 8% do teto de vídeo.
pub const BITRATE_DO_SOM_DE_TELA_BPS: u32 = 96_000;

/// A perda que o codificador de voz é avisado de esperar, em porcento.
///
/// **É o que liga o LBRR de verdade**: com o FEC ligado e a perda esperada em
/// zero, o libopus não põe cópia nenhuma no pacote. Fixa, e não medida, porque
/// o `shiguredo_opus` só aceita o valor na construção do codificador, e
/// reconstruí-lo a cada mudança de perda é uma emenda a cada mudança (ver
/// [`VoiceEncoder::set_bitrate`]).
///
/// **10, e não 3 ou 5**: medido em 01/12/2026 com o libopus real e fala
/// sintetizada (`docs/medidas/2026-12-01-voz-sob-wifi.md`), o pacote com voz
/// fica do mesmo tamanho nos três valores (115 bytes a 48 kbps, contra 117 sem
/// FEC), e o quadro refeito pelo FEC sai melhor a 10 (17,8 contra 17,1 dB de
/// SNR segmentado; o PLC dá 4). Ver ADR 0070.
pub const PERDA_ESPERADA_DA_VOZ_PCT: u8 = 10;

/// Para que o codificador vai ser usado, que é o que decide como o Opus trata
/// o sinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Perfil {
    /// Fala: modelo de voz, DTX, que cala o fio quando ninguém fala, e FEC
    /// in-band, que põe em cada pacote uma cópia barata do quadro anterior
    /// (ADR 0070).
    Voz,
    /// O som que a máquina toca numa transmissão de tela.
    ///
    /// **Em modo `Audio` e sem DTX.** O modo `Voip` realça a faixa da fala e
    /// é o certo para um microfone; aqui o sinal é música e jogo. O DTX é
    /// desligado porque quem decide o que é silêncio nele é um detector de
    /// voz. (Medido em 10/11/2026: a 48 kbps ele não chegou a calar ruído
    /// baixo, então o ganho que se ouve vem do modo e do bitrate.)
    ///
    /// **Sem FEC.** O LBRR é da camada de fala do Opus (SILK), que o modo
    /// `Audio` a 96 kbps quase não usa; ligá-lo aqui só tiraria orçamento da
    /// música. E quem recebe o som da tela não o recupera (ver o laço de voz).
    SomDeTela,
}

/// Why the codec refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// libopus would not create or configure the encoder or decoder.
    ///
    /// The library's own message goes to `tracing`: it names a C function and a
    /// numeric code, which helps a developer and tells a person nothing.
    Unavailable,
    /// The frame handed in was not one 20 ms frame of mono audio.
    ///
    /// A wrong length is a caller bug rather than a runtime condition, so it is
    /// worth telling apart from everything else.
    WrongFrameSize {
        /// What arrived.
        got: usize,
        /// What a frame is.
        expected: usize,
    },
    /// The payload was not decodable.
    Corrupt,
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for CodecError {}

/// One outgoing voice stream.
#[derive(Debug)]
pub struct VoiceEncoder {
    inner: Encoder,
    bitrate_bps: u32,
    perfil: Perfil,
}

impl VoiceEncoder {
    /// Builds an encoder at the given bitrate.
    ///
    /// # Errors
    ///
    /// [`CodecError::Unavailable`] if libopus refuses the configuration.
    pub fn new(bitrate_bps: u32) -> Result<Self, CodecError> {
        let bitrate_bps = bitrate_bps.clamp(MIN_BITRATE_BPS, MAX_BITRATE_BPS);
        Ok(Self {
            inner: build(bitrate_bps, Perfil::Voz)?,
            bitrate_bps,
            perfil: Perfil::Voz,
        })
    }

    /// An encoder at the default bitrate.
    ///
    /// # Errors
    ///
    /// [`CodecError::Unavailable`] if libopus refuses the configuration.
    pub fn with_defaults() -> Result<Self, CodecError> {
        Self::new(DEFAULT_BITRATE_BPS)
    }

    /// O codificador do som de uma transmissão de tela: modo `Audio`, sem DTX,
    /// a [`BITRATE_DO_SOM_DE_TELA_BPS`]. Ver [`Perfil::SomDeTela`].
    ///
    /// O que sai continua sendo Opus mono a 48 kHz em quadros de 20 ms, que o
    /// [`VoiceDecoder`] de qualquer versão decodifica: nada muda no fio.
    ///
    /// # Errors
    ///
    /// [`CodecError::Unavailable`] if libopus refuses the configuration.
    pub fn para_som_de_tela() -> Result<Self, CodecError> {
        Ok(Self {
            inner: build(BITRATE_DO_SOM_DE_TELA_BPS, Perfil::SomDeTela)?,
            bitrate_bps: BITRATE_DO_SOM_DE_TELA_BPS,
            perfil: Perfil::SomDeTela,
        })
    }

    /// The bitrate in use.
    #[must_use]
    pub fn bitrate_bps(&self) -> u32 {
        self.bitrate_bps
    }

    /// Changes the bitrate.
    ///
    /// **This rebuilds the encoder**, because `shiguredo_opus` exposes
    /// `get_bitrate` and no setter — `OPUS_SET_BITRATE` is applied at
    /// construction and not reachable afterwards. A rebuild resets the
    /// encoder's internal state, so the first frame after a change is encoded
    /// without the prediction history of the ones before it. At 20 ms that is
    /// one frame of slightly worse quality, which is why this is acceptable for
    /// a person changing a setting and **would not be** for an automatic
    /// congestion response adjusting bitrate every few seconds. If that is ever
    /// wanted, this is the channel that has to change first.
    ///
    /// Returns whether anything happened: asking for the current bitrate is not
    /// a reason to reset the encoder.
    ///
    /// **O FEC sobrevive à troca**: a reconstrução passa pelo mesmo `build`, com
    /// o mesmo perfil, e as faixas do ADR 0036 (48, 32 e 16 kbps) saem todas
    /// com o LBRR ligado. A 16 kbps a cópia pesa mais no orçamento, e é ali que
    /// a perda que derrubou a faixa mais pede por ela.
    ///
    /// # Errors
    ///
    /// [`CodecError::Unavailable`] if the rebuild fails. The old encoder is
    /// kept in that case, so a refused change leaves a working stream.
    pub fn set_bitrate(&mut self, bitrate_bps: u32) -> Result<bool, CodecError> {
        // O som de tela tem um bitrate só: o teto de voz não é o dele, e
        // prendê-lo aqui o rebaixaria calado para a metade.
        if self.perfil == Perfil::SomDeTela {
            return Ok(false);
        }
        let wanted = bitrate_bps.clamp(MIN_BITRATE_BPS, MAX_BITRATE_BPS);
        if wanted == self.bitrate_bps {
            return Ok(false);
        }
        self.inner = build(wanted, self.perfil)?;
        self.bitrate_bps = wanted;
        Ok(true)
    }

    /// Encodes one 20 ms frame of mono audio.
    ///
    /// Takes `f32` directly. The pipeline is `f32` end to end, and the previous
    /// arrangement converted to `i16` first — a rounding step that existed only
    /// because the call site did not know `encode_f32` was there.
    ///
    /// An empty result is DTX deciding this frame is silence and needs no
    /// bytes. That is not an error, and the caller must not treat it as loss:
    /// telling the two apart is what M1.9 is about.
    ///
    /// # Errors
    ///
    /// [`CodecError::WrongFrameSize`] if the slice is not one frame,
    /// [`CodecError::Unavailable`] if libopus refuses it.
    pub fn encode(&mut self, frame: &[f32]) -> Result<Vec<u8>, CodecError> {
        if frame.len() != FRAME_SAMPLES {
            return Err(CodecError::WrongFrameSize {
                got: frame.len(),
                expected: FRAME_SAMPLES,
            });
        }
        self.inner.encode_f32(frame).map_err(|error| {
            tracing::warn!(%error, "opus encode failed");
            CodecError::Unavailable
        })
    }
}

/// One incoming voice stream. One per talker.
#[derive(Debug)]
pub struct VoiceDecoder {
    inner: Decoder,
}

impl VoiceDecoder {
    /// Builds a decoder.
    ///
    /// # Errors
    ///
    /// [`CodecError::Unavailable`] if libopus refuses the configuration.
    pub fn new() -> Result<Self, CodecError> {
        Decoder::new(DecoderConfig::new(SAMPLE_RATE_HZ, 1))
            .map(|inner| Self { inner })
            .map_err(|error| {
                tracing::warn!(%error, "could not create an opus decoder");
                CodecError::Unavailable
            })
    }

    /// Decodes one payload into 20 ms of mono audio.
    ///
    /// # Errors
    ///
    /// [`CodecError::Corrupt`] if the payload is not decodable. A corrupt
    /// payload is a normal event on a real network, so the caller should
    /// conceal rather than give up.
    pub fn decode(&mut self, payload: &[u8]) -> Result<Vec<f32>, CodecError> {
        self.inner.decode_f32(payload).map_err(|error| {
            tracing::debug!(%error, len = payload.len(), "undecodable opus payload");
            CodecError::Corrupt
        })
    }

    /// Refaz o quadro que faltou a partir do pacote **seguinte** a ele.
    ///
    /// Com o FEC ligado (ADR 0070), cada pacote de fala leva uma cópia em
    /// bitrate baixo (o LBRR) do quadro anterior. Este é o `decode_fec` do
    /// libopus: decodifica essa cópia, e não o quadro do próprio pacote, que
    /// continua devendo um [`Self::decode`] normal no lugar dele.
    ///
    /// Só serve se o pacote tem a cópia: confira com [`tem_lbrr`] antes. Sem
    /// ela, o libopus cai sozinho no PLC, e o quadro sairia inventado sendo
    /// contado como refeito.
    ///
    /// # Errors
    ///
    /// [`CodecError::Corrupt`] se o pacote não decodifica, ou se não é de um
    /// quadro de 20 ms (a cópia tem a duração do pacote que a leva). Quem chama
    /// cai no PLC, como faria sem o pacote.
    pub fn recover(&mut self, next_payload: &[u8]) -> Result<Vec<f32>, CodecError> {
        let samples = self.inner.decode_fec_f32(next_payload).map_err(|error| {
            tracing::debug!(%error, len = next_payload.len(), "opus FEC recovery failed");
            CodecError::Corrupt
        })?;
        if samples.len() != FRAME_SAMPLES {
            return Err(CodecError::Corrupt);
        }
        Ok(samples)
    }

    /// Invents 20 ms of audio to cover a frame that never arrived.
    ///
    /// `specs/03-audio.md` allows exactly one concealed frame before falling
    /// back to silence with a fade: packet loss concealment run for longer
    /// produces a robotic smear that is worse than a gap.
    ///
    /// # Errors
    ///
    /// [`CodecError::Unavailable`] if libopus refuses.
    pub fn conceal(&mut self) -> Result<Vec<f32>, CodecError> {
        self.inner.decode_plc_f32().map_err(|error| {
            tracing::debug!(%error, "packet loss concealment failed");
            CodecError::Unavailable
        })
    }
}

/// O pacote leva a cópia de FEC (LBRR) do quadro anterior?
///
/// **Lê o bit, e não adivinha pelo tamanho.** O libopus 1.5 tem
/// `opus_packet_has_lbrr`, mas o `shiguredo_opus` 2026.2.0 não a expõe (o
/// `sys` dele é privado). Isto é a mesma leitura, só para o que este codec
/// produz:
///
/// - o TOC (RFC 6716 §3.1) diz o modo: `config` 0–11 é SILK, 12–15 é híbrido
///   (os dois têm a camada SILK, que é onde o LBRR mora), 16–31 é só CELT, que
///   não tem;
/// - um quadro só por pacote (`c = 0`), que é o que os quadros de 20 ms daqui
///   são. Pacotes de vários quadros dizem `false`: o caso não existe neste fio,
///   e ler errado contaria uma recuperação que não houve;
/// - o começo da camada SILK é codificado por faixa (RFC 6716 §4.1). Num pacote
///   de um quadro SILK de 20 ms, mono, os dois primeiros símbolos são a flag de
///   voz (VAD) e a flag de LBRR, cada um com probabilidade ½ (§4.2.3). Para
///   lê-los basta o começo do decodificador de faixa, e não ele inteiro.
///
/// Um pacote de DTX (1 ou 2 bytes) não tem dados SILK, e diz `false`.
#[must_use]
pub fn tem_lbrr(packet: &[u8]) -> bool {
    let Some((&toc, dados)) = packet.split_first() else {
        return false;
    };
    let config = toc >> 3;
    let estereo = toc & 0x04 != 0;
    let quadros = toc & 0x03;
    if config >= 16 || estereo || quadros != 0 || dados.len() < 2 {
        return false;
    }
    let mut faixa = DecodificadorDeFaixa::novo(dados);
    let _voz = faixa.bit_meio();
    faixa.bit_meio()
}

/// O começo do decodificador de faixa do Opus (RFC 6716 §4.1.1 e §4.1.3.1),
/// só o bastante para ler bits de probabilidade ½.
///
/// Os nomes e as contas seguem o `entdec.c` do libopus: `rng` é o tamanho do
/// intervalo, `val` é a distância do topo dele até o valor lido, e cada byte
/// novo entra deslocado de 7 bits (`EC_CODE_EXTRA`).
struct DecodificadorDeFaixa<'a> {
    bytes: &'a [u8],
    lido: usize,
    resto: u32,
    rng: u32,
    val: u32,
}

impl<'a> DecodificadorDeFaixa<'a> {
    /// `EC_CODE_BOT`: abaixo disto o intervalo pede mais um byte.
    const BASE: u32 = 1 << 23;
    /// `EC_CODE_TOP - 1`.
    const MASCARA: u32 = (1 << 31) - 1;

    fn novo(bytes: &'a [u8]) -> Self {
        let mut faixa = Self {
            bytes,
            lido: 0,
            resto: 0,
            rng: 1 << 7,
            val: 0,
        };
        faixa.resto = faixa.byte();
        faixa.val = faixa.rng - 1 - (faixa.resto >> 1);
        faixa.normalizar();
        faixa
    }

    /// O próximo byte, ou zero depois do fim (é o que o libopus faz).
    fn byte(&mut self) -> u32 {
        let byte = self.bytes.get(self.lido).copied().unwrap_or(0);
        self.lido += 1;
        u32::from(byte)
    }

    fn normalizar(&mut self) {
        while self.rng <= Self::BASE {
            self.rng <<= 8;
            let anterior = self.resto;
            self.resto = self.byte();
            let simbolo = ((anterior << 8) | self.resto) >> 1;
            self.val = ((self.val << 8) + (0xFF & !simbolo)) & Self::MASCARA;
        }
    }

    /// `ec_dec_bit_logp(dec, 1)`: um bit com probabilidade ½.
    fn bit_meio(&mut self) -> bool {
        let metade = self.rng >> 1;
        let um = self.val < metade;
        if um {
            self.rng = metade;
        } else {
            self.val -= metade;
            self.rng -= metade;
        }
        self.normalizar();
        um
    }
}

fn build(bitrate_bps: u32, perfil: Perfil) -> Result<Encoder, CodecError> {
    let mut config = EncoderConfig::new(SAMPLE_RATE_HZ, 1);
    config.application = Some(match perfil {
        Perfil::Voz => Application::Voip,
        Perfil::SomDeTela => Application::Audio,
    });
    config.frame_duration = Some(FrameDuration::Ms20);
    config.bitrate = Some(bitrate_bps);
    // ADR 0070, que emenda o 0010: na fala, o FEC ligado e a perda esperada
    // que de fato liga o LBRR. Quem recebe só gasta profundidade com ele quando
    // já tem o pacote seguinte na fila (ver `VoiceDecoder::recover`).
    match perfil {
        Perfil::Voz => {
            config.inband_fec = Some(InbandFec::Enabled);
            config.packet_loss_perc = Some(PERDA_ESPERADA_DA_VOZ_PCT);
        }
        Perfil::SomDeTela => config.inband_fec = Some(InbandFec::Disabled),
    }
    config.dtx = Some(perfil == Perfil::Voz);

    Encoder::new(config).map_err(|error| {
        tracing::warn!(%error, bitrate_bps, "could not create an opus encoder");
        CodecError::Unavailable
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of speech-like audio. Silence would be swallowed by DTX, which
    /// is correct behaviour and useless for testing the encode path.
    fn tone(amplitude: f32) -> Vec<f32> {
        (0..FRAME_SAMPLES)
            .map(|index| {
                #[allow(clippy::cast_precision_loss, reason = "one frame; well inside f32")]
                let time = index as f32 / SAMPLE_RATE_HZ as f32;
                (time * 440.0 * std::f32::consts::TAU).sin() * amplitude
            })
            .collect()
    }

    #[test]
    fn a_frame_survives_the_round_trip_with_its_shape() {
        // Not sample-exact: Opus is lossy by construction. What has to survive
        // is that something with energy went in and something with energy came
        // out, at the right length.
        let mut encoder = VoiceEncoder::with_defaults().expect("encoder");
        let mut decoder = VoiceDecoder::new().expect("decoder");

        let input = tone(0.5);
        // The first frames prime the encoder; judging quality on frame one
        // measures the warm-up, not the codec.
        for _ in 0..5 {
            let payload = encoder.encode(&input).expect("encode");
            let _ = decoder.decode(&payload);
        }

        let payload = encoder.encode(&input).expect("encode");
        assert!(!payload.is_empty(), "a tone was encoded to nothing");

        let output = decoder.decode(&payload).expect("decode");
        assert_eq!(output.len(), FRAME_SAMPLES);

        let energy: f32 = output.iter().map(|sample| sample * sample).sum();
        assert!(energy > 0.1, "the decoded frame is silent: energy {energy}");
    }

    #[test]
    fn a_frame_of_the_wrong_length_is_refused_by_name() {
        // A caller bug, and one that would otherwise surface as a libopus error
        // code that says nothing about which side got it wrong.
        let mut encoder = VoiceEncoder::with_defaults().expect("encoder");

        assert_eq!(
            encoder.encode(&[0.0; 100]),
            Err(CodecError::WrongFrameSize {
                got: 100,
                expected: FRAME_SAMPLES
            })
        );
    }

    #[test]
    fn concealment_produces_a_full_frame() {
        let mut decoder = VoiceDecoder::new().expect("decoder");
        let mut encoder = VoiceEncoder::with_defaults().expect("encoder");

        // Concealment predicts from history, so there has to be history.
        let payload = encoder.encode(&tone(0.5)).expect("encode");
        decoder.decode(&payload).expect("decode");

        let concealed = decoder.conceal().expect("conceal");
        assert_eq!(concealed.len(), FRAME_SAMPLES);
    }

    #[test]
    fn a_corrupt_payload_is_an_error_and_not_a_panic() {
        // Corruption is a normal event on a real network. The caller conceals;
        // it must never be given the chance to unwind instead.
        let mut decoder = VoiceDecoder::new().expect("decoder");

        assert_eq!(decoder.decode(&[0xFF; 16]), Err(CodecError::Corrupt));
        assert_eq!(decoder.decode(&[]), Err(CodecError::Corrupt));
    }

    #[test]
    fn the_bitrate_is_clamped_to_the_allowed_range() {
        // specs/03-audio.md gives a range and ADR 0010 narrowed it. Somebody
        // asking for 1 bit per second should get the floor, not a codec that
        // refuses to exist.
        let encoder = VoiceEncoder::new(1).expect("encoder");
        assert_eq!(encoder.bitrate_bps(), MIN_BITRATE_BPS);

        let encoder = VoiceEncoder::new(u32::MAX).expect("encoder");
        assert_eq!(encoder.bitrate_bps(), MAX_BITRATE_BPS);
    }

    #[test]
    fn setting_the_bitrate_it_already_has_changes_nothing() {
        // Every change rebuilds the encoder and resets its prediction state.
        // A no-op that resets it anyway would put a glitch in the stream for
        // free, every time a settings screen re-applied its values.
        let mut encoder = VoiceEncoder::new(24_000).expect("encoder");

        assert_eq!(encoder.set_bitrate(24_000), Ok(false));
        assert_eq!(encoder.set_bitrate(48_000), Ok(true));
        assert_eq!(encoder.bitrate_bps(), 48_000);
    }

    #[test]
    fn a_bitrate_change_keeps_the_stream_encodable() {
        let mut encoder = VoiceEncoder::with_defaults().expect("encoder");
        let input = tone(0.5);

        encoder.encode(&input).expect("before");
        encoder.set_bitrate(16_000).expect("change");
        let after = encoder.encode(&input).expect("after");

        assert!(!after.is_empty());
        assert_eq!(encoder.bitrate_bps(), 16_000);
    }

    #[test]
    fn silence_costs_nothing_on_the_wire() {
        // DTX, from specs/03-audio.md. An empty payload here is the feature
        // working — and the receiver must read it as silence, not as loss.
        // That distinction is M1.9's whole subject.
        let mut encoder = VoiceEncoder::with_defaults().expect("encoder");

        let mut smallest = usize::MAX;
        for _ in 0..25 {
            let payload = encoder.encode(&[0.0; FRAME_SAMPLES]).expect("encode");
            smallest = smallest.min(payload.len());
        }

        assert!(
            smallest <= 3,
            "DTX is not engaging on pure silence: smallest frame {smallest} bytes"
        );
    }

    /// O menor datagrama que um caminho de QUIC vivo é obrigado a carregar.
    ///
    /// A RFC 9000 §14.1 exige que o pacote Initial seja preenchido até 1200
    /// bytes de carga UDP, e que toda ponta aceite esse tamanho. Um caminho que
    /// não entregue 1200 bytes **não completa o aperto de mão**: não há sessão,
    /// não há texto, não há nada. Subtraindo uma folga generosa de cabeçalho de
    /// pacote QUIC e de quadro DATAGRAM, sobra isto.
    const PISO_DE_DATAGRAMA_DO_QUIC: usize = 1200 - 64;

    #[test]
    fn nenhum_quadro_de_voz_chega_perto_do_piso_de_datagrama_do_quic() {
        // **Isto elimina uma hipótese, com número.**
        //
        // A explicação mais bonita para "o texto atravessa inteiro e a voz
        // pica, num sentido só" é a fragmentação: o texto vai em fluxo e se
        // adapta ao caminho sozinho, a voz vai em datagrama e um datagrama que
        // não cabe é recusado inteiro. Um adaptador virtual do lado do Windows
        // baixando o MTU efetivo fecharia a história.
        //
        // Só que a história não fecha na aritmética. Um quadro de 20 ms no teto
        // de bitrate deste build são dezenas de bytes, não mil e duzentos; e um
        // caminho que não carregue 1200 bytes não teria deixado o QUIC apertar
        // a mão, então não haveria texto para atravessar. As duas metades do
        // sintoma não podem ser explicadas pela mesma causa.
        //
        // O teste mede em vez de argumentar: codifica áudio de verdade no pior
        // caso que este build produz e compara com o piso.
        let mut encoder = VoiceEncoder::new(MAX_BITRATE_BPS).expect("encoder");
        let mut maior = 0_usize;
        for volta in 0..200 {
            // Amplitude cheia e alternando, para o codec não achar economia.
            let amplitude = if volta % 2 == 0 { 0.99 } else { 0.5 };
            let payload = encoder.encode(&tone(amplitude)).expect("encode");
            maior = maior.max(payload.len() + seele_proto::HEADER_LEN);
        }

        assert!(
            maior < PISO_DE_DATAGRAMA_DO_QUIC,
            "o maior datagrama de voz deste build tem {maior} bytes, e o piso que \
             todo caminho de QUIC vivo carrega é {PISO_DE_DATAGRAMA_DO_QUIC} — se \
             isto deixar de valer, a hipótese de fragmentação volta a estar viva"
        );

        // E com folga, que é o que torna a eliminação segura em vez de
        // apertada. Medido: 272 bytes contra um piso de 1136.
        assert!(
            maior * 3 < PISO_DE_DATAGRAMA_DO_QUIC,
            "a folga contra o piso do QUIC encolheu para menos de 3x: {maior} bytes"
        );
    }

    /// Ruído de banda larga: o pior caso para um codificador, e o material em
    /// que o bitrate pedido é o bitrate gasto. Determinístico, para o teste
    /// dizer sempre a mesma coisa.
    fn banda_larga(quadro: u32, amplitude: f32) -> Vec<f32> {
        let mut estado = 0x9e37_79b9_u32.wrapping_add(quadro.wrapping_mul(0x85eb_ca6b));
        (0..FRAME_SAMPLES)
            .map(|_| {
                estado = estado.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let unidade = f32::from((estado >> 16) as u16) / 65_535.0 - 0.5;
                unidade * amplitude
            })
            .collect()
    }

    /// O tamanho médio do pacote depois de dois segundos do mesmo material, e
    /// quantos pacotes saíram como «silêncio» (até 2 bytes).
    fn media_e_calados(mut encoder: VoiceEncoder, amplitude: f32) -> (usize, usize) {
        let tamanhos: Vec<usize> = (0..200)
            .map(|quadro| {
                encoder
                    .encode(&banda_larga(quadro, amplitude))
                    .expect("encode")
                    .len()
            })
            .skip(100)
            .collect();
        (
            tamanhos.iter().sum::<usize>() / tamanhos.len(),
            tamanhos.iter().filter(|tamanho| **tamanho <= 2).count(),
        )
    }

    /// **O som de tela gasta o bitrate dele, e não o de voz**, no alto e no
    /// baixo. Medido em 10/11/2026 com este material: o codificador de voz
    /// faz 109 bytes por pacote a volume cheio e cai para 51 numa passagem
    /// quase muda; o de tela faz 241 nos dois. É a diferença que se ouve em
    /// música e jogo.
    #[test]
    fn o_som_de_tela_gasta_o_dobro_da_voz_e_nao_encolhe_no_baixo() {
        let (voz, _) = media_e_calados(VoiceEncoder::with_defaults().expect("voz"), 0.5);
        for amplitude in [0.5, 0.000_005] {
            let (tela, calados) = media_e_calados(
                VoiceEncoder::para_som_de_tela().expect("som de tela"),
                amplitude,
            );
            assert_eq!(calados, 0, "o som de tela saiu calado a {amplitude}");
            assert!(
                tela >= voz * 2 && tela <= 250,
                "a {amplitude}, o som de tela fez {tela} bytes por pacote; a voz faz {voz}, e \
                 96 kbps em 20 ms são 240"
            );
        }
    }

    /// Fala sintética: um trem de harmônicos de uma fundamental que varia (a
    /// entonação), com duas formantes e um envelope de sílaba. É o bastante
    /// para o Opus tratar como fala (camada SILK, onde o LBRR mora), que um
    /// tom puro não garante. Determinística, quadro a quadro.
    fn fala(quadros: usize) -> Vec<Vec<f32>> {
        let taxa = SAMPLE_RATE_HZ as f32;
        let mut fase = 0.0_f32;
        let mut saida = Vec::with_capacity(quadros);
        for quadro in 0..quadros {
            let mut amostras = Vec::with_capacity(FRAME_SAMPLES);
            for indice in 0..FRAME_SAMPLES {
                #[allow(clippy::cast_precision_loss, reason = "segundos de bancada")]
                let tempo = (quadro * FRAME_SAMPLES + indice) as f32 / taxa;
                let fundamental = 140.0 + 30.0 * (tempo * 2.1 * std::f32::consts::TAU).sin();
                fase += fundamental / taxa;
                let mut valor = 0.0;
                for harmonico in 1..=24_u8 {
                    let frequencia = fundamental * f32::from(harmonico);
                    // Duas formantes, perto de 700 e de 1200 Hz.
                    let formante = (-((frequencia - 700.0) / 250.0).powi(2)).exp()
                        + 0.6 * (-((frequencia - 1200.0) / 300.0).powi(2)).exp()
                        + 0.05;
                    valor += formante * (fase * f32::from(harmonico) * std::f32::consts::TAU).sin()
                        / f32::from(harmonico).sqrt();
                }
                let silaba = 0.55 + 0.45 * (tempo * 4.0 * std::f32::consts::TAU).sin();
                amostras.push(valor * silaba * 0.12);
            }
            saida.push(amostras);
        }
        saida
    }

    /// SNR de um quadro contra a referência, em dB.
    fn snr_db(referencia: &[f32], teste: &[f32]) -> f64 {
        let sinal: f64 = referencia.iter().map(|a| f64::from(*a).powi(2)).sum();
        let ruido: f64 = referencia
            .iter()
            .zip(teste)
            .map(|(a, b)| f64::from(a - b).powi(2))
            .sum();
        10.0 * (sinal.max(1e-12) / ruido.max(1e-12)).log10()
    }

    /// Um codificador de voz como o de antes do ADR 0070: o mesmo de hoje com
    /// o FEC desligado. Só para o teste do bit de LBRR dizer «não» também.
    fn sem_fec() -> Encoder {
        let mut config = EncoderConfig::new(SAMPLE_RATE_HZ, 1);
        config.application = Some(Application::Voip);
        config.frame_duration = Some(FrameDuration::Ms20);
        config.bitrate = Some(DEFAULT_BITRATE_BPS);
        config.inband_fec = Some(InbandFec::Disabled);
        config.dtx = Some(true);
        Encoder::new(config).expect("encoder sem FEC")
    }

    /// **A voz sai com FEC, em toda faixa de bitrate, e o som de tela não.**
    #[test]
    fn a_voz_sai_com_fec_em_toda_faixa_e_o_som_de_tela_sem() {
        let mut voz = VoiceEncoder::with_defaults().expect("voz");
        assert_eq!(voz.inner.get_inband_fec().ok(), Some(InbandFec::Enabled));
        // O ADR 0036 troca de faixa reconstruindo o codificador.
        for faixa in [32_000, 16_000, 48_000] {
            assert_eq!(voz.set_bitrate(faixa), Ok(true));
            assert_eq!(
                voz.inner.get_inband_fec().ok(),
                Some(InbandFec::Enabled),
                "a {faixa} bps o FEC desligou"
            );
        }
        let tela = VoiceEncoder::para_som_de_tela().expect("som de tela");
        assert_eq!(tela.inner.get_inband_fec().ok(), Some(InbandFec::Disabled));
    }

    /// **O bit de LBRR que `tem_lbrr` lê é o que o libopus escreveu**, pacote a
    /// pacote. É o teste que segura o decodificador de faixa escrito à mão.
    ///
    /// A verdade vem do próprio libopus: sem LBRR, o `decode_fec` cai no PLC e
    /// sai idêntico a ele, amostra por amostra; com LBRR, sai outra coisa. Dois
    /// decodificadores com o mesmo passado, um de cada jeito, para cada pacote.
    ///
    /// O libopus não põe a cópia em todo pacote de fala: nos trechos baixos do
    /// envelope ele a pula (medido aqui: ~2/3 dos pacotes a levam). Por isso o
    /// teste exige concordância, e não uma proporção.
    #[test]
    #[allow(
        clippy::indexing_slicing,
        reason = "bancada: os índices andam dentro dos pacotes gerados aqui"
    )]
    fn o_bit_de_lbrr_e_o_que_o_libopus_escreveu() {
        let quadros = fala(150);
        let mut com = VoiceEncoder::with_defaults().expect("voz");
        let pacotes: Vec<Vec<u8>> = quadros
            .iter()
            .map(|quadro| com.encode(quadro).expect("com FEC"))
            .collect();
        let mut com_lbrr = 0;
        for seguinte in 1..pacotes.len() {
            let mut pelo_fec = VoiceDecoder::new().expect("decoder");
            let mut pelo_plc = VoiceDecoder::new().expect("decoder");
            for pacote in &pacotes[..seguinte - 1] {
                pelo_fec.decode(pacote).expect("decode");
                pelo_plc.decode(pacote).expect("decode");
            }
            let verdade = pelo_fec
                .inner
                .decode_fec_f32(&pacotes[seguinte])
                .expect("fec")
                != pelo_plc.conceal().expect("plc");
            assert_eq!(
                tem_lbrr(&pacotes[seguinte]),
                verdade,
                "o pacote {seguinte} (TOC {:#04x})",
                pacotes[seguinte][0]
            );
            com_lbrr += usize::from(verdade);
        }
        assert!(
            com_lbrr * 2 >= pacotes.len(),
            "só {com_lbrr} de {} pacotes de fala levaram LBRR",
            pacotes.len()
        );

        // Sem FEC, nenhum.
        let mut sem = sem_fec();
        for quadro in &quadros {
            assert!(!tem_lbrr(&sem.encode_f32(quadro).expect("sem FEC")));
        }
        // Silêncio (DTX) e lixo dizem «não», sem pânico.
        assert!(!tem_lbrr(&[]));
        assert!(!tem_lbrr(&[0x08]));
        assert!(!tem_lbrr(&[0xF8, 0xFF, 0xFE]));
    }

    /// **Um quadro perdido volta do FEC, e não do PLC**, com o libopus real.
    ///
    /// Perde um quadro no meio da fala e compara, contra a decodificação sem
    /// perda, o que o PLC inventa e o que o `recover` refaz do pacote seguinte.
    #[test]
    #[allow(
        clippy::indexing_slicing,
        reason = "bancada: os índices andam dentro dos pacotes gerados aqui"
    )]
    fn um_quadro_perdido_volta_do_fec_e_nao_do_plc() {
        let quadros = fala(60);
        let mut encoder = VoiceEncoder::with_defaults().expect("voz");
        let pacotes: Vec<Vec<u8>> = quadros
            .iter()
            .map(|quadro| encoder.encode(quadro).expect("encode"))
            .collect();

        // Três perdas isoladas, cada uma com um pacote seguinte que leva a
        // cópia (o libopus a pula nos trechos baixos; ver o teste acima).
        let perdidos: Vec<usize> = (10..pacotes.len() - 1)
            .filter(|perdido| tem_lbrr(&pacotes[perdido + 1]))
            .step_by(13)
            .take(3)
            .collect();
        assert_eq!(perdidos.len(), 3, "a fala não deu três pacotes com LBRR");
        let mut piores_fec = f64::MAX;
        let mut melhores_plc = f64::MIN;
        for perdido in perdidos {
            let mut referencia = VoiceDecoder::new().expect("referência");
            let mut com_plc = VoiceDecoder::new().expect("plc");
            let mut com_fec = VoiceDecoder::new().expect("fec");
            for pacote in &pacotes[..perdido] {
                referencia.decode(pacote).expect("referência");
                com_plc.decode(pacote).expect("plc");
                com_fec.decode(pacote).expect("fec");
            }
            let certo = referencia.decode(&pacotes[perdido]).expect("referência");
            let seguinte = &pacotes[perdido + 1];
            let inventado = com_plc.conceal().expect("plc");
            let refeito = com_fec.recover(seguinte).expect("fec");
            assert_eq!(refeito.len(), FRAME_SAMPLES);
            piores_fec = piores_fec.min(snr_db(&certo, &refeito));
            melhores_plc = melhores_plc.max(snr_db(&certo, &inventado));
            // E o quadro seguinte continua decodificando normal depois.
            assert_eq!(
                com_fec.decode(seguinte).expect("depois").len(),
                FRAME_SAMPLES
            );
        }
        assert!(
            piores_fec >= 10.0 && piores_fec >= melhores_plc + 6.0,
            "o FEC refez o quadro a {piores_fec:.1} dB, e o PLC chegou a {melhores_plc:.1} dB"
        );
    }

    /// Um pacote que não é de 20 ms, ou que não decodifica, não vira quadro
    /// refeito: quem chama cai no PLC.
    #[test]
    fn um_pacote_ruim_nao_vira_quadro_refeito() {
        let mut decoder = VoiceDecoder::new().expect("decoder");
        assert_eq!(decoder.recover(&[0xFF; 16]), Err(CodecError::Corrupt));
        assert_eq!(decoder.recover(&[]), Err(CodecError::Corrupt));
    }

    /// O teto de voz não é o do som de tela: um pedido de ajuste de bitrate
    /// não o rebaixa, e o que ele produz cabe num datagrama de mídia.
    #[test]
    fn o_som_de_tela_fica_no_bitrate_dele() {
        let mut encoder = VoiceEncoder::para_som_de_tela().expect("som de tela");
        assert_eq!(encoder.bitrate_bps(), BITRATE_DO_SOM_DE_TELA_BPS);
        assert_eq!(encoder.set_bitrate(MIN_BITRATE_BPS), Ok(false));
        assert_eq!(encoder.bitrate_bps(), BITRATE_DO_SOM_DE_TELA_BPS);
        let mut decoder = VoiceDecoder::new().expect("decoder");
        for _ in 0..10 {
            let pacote = encoder.encode(&tone(0.5)).expect("encode");
            assert!(pacote.len() <= seele_proto::media::MAX_PAYLOAD_LEN);
            assert_eq!(
                decoder.decode(&pacote).expect("decode").len(),
                FRAME_SAMPLES
            );
        }
    }
}
