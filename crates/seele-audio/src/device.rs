//! The `cpal` seam: turns real devices into the ring buffers in [`crate::rt`].
//!
//! **This module is deliberately thin.** CI has no sound card, so almost
//! nothing here can be covered by a test. Nearly every channel in this file is a
//! channel no test protects, so the logic lives in [`crate::rt`] — which is fully
//! tested — and this file does nothing but wire it up.
//!
//! When reviewing a change here, the question is not "is this correct?" but
//! "could this have gone in `rt` instead?".
//!
//! The exception is device *identity*, added with the capture picker: an id that
//! does not name a device has to come back as [`DeviceError::CaptureDeviceGone`]
//! on a machine with no sound card as surely as on one with six, so that much is
//! testable everywhere. Everything below it that needs a microphone says so and
//! skips. [`DeviceError::side`] is the second such piece: which half of the pair
//! a failure blames is a total function over the enum, and a caller deciding
//! which preference to give up depends on it being right.

use std::num::NonZeroU16;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer};
use thiserror::Error;

use crate::rt::{
    capacity_for_ms, capture_path, playback_path, CaptureSink, PlaybackSource, RawSample,
    StreamCounters,
};
use crate::supervisor::FalhaDeAparelho;
use crate::SAMPLE_RATE_HZ;

#[cfg(feature = "aparelho-de-mentira")]
pub mod mentira;

/// O retorno de erro que os dois lados entregam ao `cpal`.
///
/// **É o seam da troca de aparelho, e existe como função por causa do teste.**
/// Era aqui que o erro do `cpal` era descartado, e é por isso que trocar de
/// microfone ou de fone no sistema operacional só valia depois de reiniciar o
/// app. Construir o fluxo em si precisa de placa de som e nenhum teste alcança;
/// o *retorno* não precisa de nada — com ela nomeada, um teste monta o erro que
/// o sistema operacional manda, chama o mesmo fechamento que o `cpal` chamaria e
/// confere que o tipo da falha chegou ao contador. Sem isso, voltar ao descarte
/// original não reprovaria teste nenhum: ver
/// `retorno_de_erro_do_cpal` em `mod tests`.
///
/// Pública porque o teste de conformidade da troca de aparelho tem de entrar
/// por aqui: entrando por [`classificar`] ele saltaria justamente o ponto onde
/// o erro era descartado, e ficaria verde com o defeito de volta.
pub fn retorno_de_erro(errors: Arc<StreamCounters>) -> impl FnMut(cpal::Error) + Send + 'static {
    move |error: cpal::Error| errors.record_stream_error(classificar(&error))
}

/// Quantos fluxos de entrada este processo já construiu, microfone ou
/// loopback.
///
/// É o que prova que o toque da sala abre só a saída
/// (`tests/toque_so_de_saida.rs`), e é o número que o diagnóstico mostra
/// (tarefa 7h da sala).
static FLUXOS_DE_ENTRADA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Quantos fluxos de entrada este processo já construiu. Ver
/// [`FLUXOS_DE_ENTRADA`].
#[must_use]
pub fn fluxos_de_entrada_construidos() -> u64 {
    FLUXOS_DE_ENTRADA.load(std::sync::atomic::Ordering::Relaxed)
}

/// Builds an input stream for one concrete device sample format.
///
/// Generic so that every format shares the single tested implementation in
/// [`crate::rt`]; the only thing that varies is which `T` `cpal` hands over.
fn input_stream<T: RawSample + cpal::SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut sink: CaptureSink,
    errors: Arc<StreamCounters>,
) -> Result<cpal::Stream, cpal::Error> {
    FLUXOS_DE_ENTRADA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    device.build_input_stream(
        config,
        move |data: &[T], _info: &cpal::InputCallbackInfo| sink.on_capture(data),
        retorno_de_erro(errors),
        None,
    )
}

/// Builds an output stream for one concrete device sample format.
fn output_stream<T: RawSample + cpal::SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut source: PlaybackSource,
    errors: Arc<StreamCounters>,
) -> Result<cpal::Stream, cpal::Error> {
    device.build_output_stream(
        config,
        move |data: &mut [T], _info: &cpal::OutputCallbackInfo| source.on_playback(data),
        retorno_de_erro(errors),
        None,
    )
}

/// Which half of the device pair a failure came from.
/// Acha um dispositivo pelo id, ou o padrão do sistema.
///
/// Pública dentro do crate para `laco.rs`, que precisa achar uma **saída** para
/// abri-la como entrada — é assim que o loopback do WASAPI se liga.
pub(crate) fn resolver(
    host: &cpal::Host,
    wanted: Option<&str>,
    side: Side,
) -> Result<cpal::Device, DeviceError> {
    resolve(host, wanted, side)
}

/// Abre um fluxo de entrada sobre um dispositivo e uma configuração já
/// negociados.
///
/// O mesmo caminho que a voz usa, num ponto em que `laco.rs` pode entrar: ele
/// tem uma configuração vinda de `default_input_config` numa saída, e não passa
/// por `negociar`.
pub(crate) fn abrir_entrada(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    sink: CaptureSink,
    counters: Arc<StreamCounters>,
) -> Result<cpal::Stream, DeviceError> {
    let formato = config.sample_format();
    let stream_config = config.config();
    let feito = match formato {
        cpal::SampleFormat::F32 => input_stream::<f32>(device, stream_config, sink, counters),
        cpal::SampleFormat::I16 => input_stream::<i16>(device, stream_config, sink, counters),
        cpal::SampleFormat::U16 => input_stream::<u16>(device, stream_config, sink, counters),
        outro => {
            return Err(DeviceError::UnsupportedSampleFormat {
                side: Side::Input,
                format: outro,
            })
        }
    };
    feito.map_err(|source| DeviceError::Device {
        side: Side::Input,
        stage: Stage::Build,
        source,
    })
}

/// O que o `cpal` disse, traduzido para o que o produto faz a respeito.
///
/// Definida para todo erro que chegar, inclusive os que ainda não existem: o
/// último braço do `match` é um `_` de propósito, e não a lista fechada das
/// variantes de hoje. Uma variante nova do `cpal` tem de cair em algum lugar, e
/// o lugar seguro é «tropeço» — reabrir o aparelho por um erro que ninguém
/// entendeu custaria um segundo de silêncio sem motivo. As duas famílias que **pedem** reabertura são as que o cabeçalho
/// de [`crate::supervisor::FalhaDeAparelho`] explica.
///
/// Mesmo assim as variantes de hoje estão **escritas uma a uma** abaixo, e não
/// escondidas atrás do `_`. A revisão apontou o risco real: com só o coringa, o
/// dia em que o `cpal` ganhar uma variante que signifique «aparelho ausente»,
/// ela entra calada como tropeço e o defeito de origem volta sem ninguém ver.
/// `ErrorKind` é `#[non_exhaustive]`, então nenhum tipo obriga a lista a
/// crescer — o que dá para fazer é deixar a superfície de hoje à vista de quem
/// sobe a dependência, para que a variante nova apareça como a única que não
/// está aqui. O `_` fica atrás dela, como rede e não como decisão.
///
/// Mora neste módulo porque é a tradução da fronteira do `cpal`, e é uma das
/// poucas coisas aqui que um teste alcança sem placa de som: `cpal::Error::new`
/// é público — e é por isso que ela é pública também. O teste de conformidade
/// da troca de aparelho entra por aqui: ele monta o erro que o sistema
/// operacional manda e segue o caminho inteiro até o aparelho novo abrir, em
/// vez de conferir se alguém escreveu certas palavras no arquivo.
pub fn classificar(error: &cpal::Error) -> FalhaDeAparelho {
    match error.kind() {
        // A rota mudou. No Windows o fluxo segue no aparelho **antigo**.
        cpal::ErrorKind::DeviceChanged => FalhaDeAparelho::Trocado,
        // O aparelho foi embora, a configuração não vale mais, ou o host
        // inteiro sumiu. Nos três, o fluxo que existe não volta a tocar.
        cpal::ErrorKind::DeviceNotAvailable
        | cpal::ErrorKind::StreamInvalidated
        | cpal::ErrorKind::HostUnavailable => FalhaDeAparelho::Sumiu,
        // Estalo, disputa, limite, recusa de prioridade, erro não classificado:
        // contados, e nada mais. É a superfície do `cpal` 0.18 inteira, escrita
        // para ficar à vista de quem subir a dependência.
        cpal::ErrorKind::Xrun
        | cpal::ErrorKind::DeviceBusy
        | cpal::ErrorKind::RealtimeDenied
        | cpal::ErrorKind::BackendError
        | cpal::ErrorKind::InvalidInput
        | cpal::ErrorKind::PermissionDenied
        | cpal::ErrorKind::ResourceExhausted
        | cpal::ErrorKind::UnsupportedConfig
        | cpal::ErrorKind::UnsupportedOperation
        | cpal::ErrorKind::Other => FalhaDeAparelho::Transitoria,
        // A rede para a variante que ainda não existe. Quem a vir aparecer aqui
        // decide onde ela cai; até lá, o silêncio de um segundo não é cobrado
        // de ninguém por um erro que ninguém entendeu.
        _ => FalhaDeAparelho::Transitoria,
    }
}

/// Which half of the device pair a failure came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Capture.
    Input,
    /// Playback.
    Output,
}

impl std::fmt::Display for Side {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Input => "input",
            Self::Output => "output",
        })
    }
}

/// Which operation on the device failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Reading the device's own default configuration.
    Config,
    /// Creating the stream.
    Build,
    /// Starting a stream that was created successfully.
    Start,
}

impl std::fmt::Display for Stage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Config => "read the configuration of",
            Self::Build => "build",
            Self::Start => "start",
        })
    }
}

/// Why audio could not be opened.
///
/// `specs/02-protocolo.md` requires enumerated reasons, never free-form strings
/// reaching an interface. The `Display` text here is for `tracing`; a shell must
/// match on the variant — see ADR 0012.
#[derive(Debug, Error)]
pub enum DeviceError {
    /// The host reports no default input. On macOS this is usually the
    /// microphone permission rather than a missing device.
    #[error("no default input device")]
    NoInputDevice,

    /// A capture device was asked for by id and the host does not offer it.
    ///
    /// Its own variant rather than [`DeviceError::NoInputDevice`] because the
    /// two are different sentences for a person: "there is no microphone" and
    /// "the microphone you picked was unplugged" ask for different next steps.
    /// `specs/02-protocolo.md` wants enumerated reasons for exactly this.
    #[error("no capture device with id {id}")]
    CaptureDeviceGone {
        /// What was asked for, as [`CaptureDevice::id`] spells it.
        id: String,
    },

    /// The host reports no default output.
    #[error("no default output device")]
    NoOutputDevice,

    /// A playback device was asked for by id and the host does not offer it.
    ///
    /// The twin of [`DeviceError::CaptureDeviceGone`], and separate from
    /// [`DeviceError::NoOutputDevice`] for the same reason: "this machine has no
    /// speakers" and "the headset you picked was unplugged" are two different
    /// sentences with two different next steps.
    #[error("no playback device with id {id}")]
    PlaybackDeviceGone {
        /// What was asked for, as [`PlaybackDevice::id`] spells it.
        id: String,
    },

    /// The device speaks a sample format this build does not convert yet.
    ///
    /// Only `f32` is handled today. Integer formats arrive with task M1.4, which
    /// is where sample-format and sample-rate conversion belongs — see gap G7 in
    /// `docs/plano-m0-m1.md`. Failing loudly beats silently playing noise.
    #[error("{side} device uses sample format {format:?}, only f32 is supported so far")]
    UnsupportedSampleFormat {
        /// Which side failed.
        side: Side,
        /// The format the device asked for.
        format: cpal::SampleFormat,
    },

    /// The backend refused an operation on one of the streams.
    #[error("could not {stage} the {side} stream: {source}")]
    Device {
        /// Which side failed.
        side: Side,
        /// What was being attempted.
        stage: Stage,
        /// Underlying `cpal` error.
        #[source]
        source: cpal::Error,
    },

    /// The resampler could not be built for the rate the device reported.
    ///
    /// Its own variant rather than folding into [`DeviceError::NoOutputDevice`]
    /// or [`DeviceError::NoInputDevice`]: the device is there and answered fine,
    /// it is the conversion from its native rate to [`crate::SAMPLE_RATE_HZ`]
    /// that failed. Blaming "no device" here sends whoever investigates to the
    /// wrong place — see `crates/seele-audio/src/laco.rs`.
    #[error("could not convert the {side} device's {from} Hz to {to} Hz: {source}")]
    Resample {
        /// Which side failed.
        side: Side,
        /// The device's native rate.
        from: u32,
        /// The rate the pipeline needs.
        to: u32,
        /// Underlying resampler error.
        #[source]
        source: crate::resample::ConversionError,
    },

    /// The ring of the personal room could not get a thread of its own, or
    /// that thread ended without saying whether the output opened.
    ///
    /// Its own variant rather than [`DeviceError::NoOutputDevice`]: the device
    /// may be fine, and «no speakers» sends whoever investigates to the wrong
    /// place.
    #[error("the ring tone thread failed: {0}")]
    LinhaDoToque(String),
}

impl DeviceError {
    /// Which half of the pair this failure is about.
    ///
    /// Total over the enum on purpose. A caller holding one preference per side
    /// has to know which one a failure blames before it can give that one up:
    /// dropping the other would keep the device that would not open and throw
    /// away a choice that was fine. There is nothing here a shell should print —
    /// this is for deciding what to try next.
    #[must_use]
    pub fn side(&self) -> Side {
        match self {
            Self::NoInputDevice | Self::CaptureDeviceGone { .. } => Side::Input,
            Self::NoOutputDevice | Self::PlaybackDeviceGone { .. } | Self::LinhaDoToque(_) => {
                Side::Output
            }
            Self::UnsupportedSampleFormat { side, .. }
            | Self::Device { side, .. }
            | Self::Resample { side, .. } => *side,
        }
    }
}

/// Everything the processing thread needs to talk to the devices.
///
/// Dropping this stops both streams. `cpal::Stream` is not `Send` on every
/// backend, so this must be built and dropped on the same thread.
pub struct AudioIo {
    /// Held to keep the streams alive. Dropping them stops audio.
    _vivos: Vivos,

    /// Segue a troca do aparelho padrão, nos lados em que foi ele o pedido.
    _vigia: Option<VigiaDoPadrao>,

    /// Captured mono samples, at [`AudioIo::capture_rate_hz`].
    pub captured: Consumer<f32>,
    /// Mono samples to play, at [`AudioIo::playback_rate_hz`].
    pub to_device: Producer<f32>,
    /// Counters shared by both callbacks.
    pub counters: Arc<StreamCounters>,

    /// Native capture rate. **Not necessarily 48 kHz** — resampling is task M1.4
    /// and gap G7. Reported rather than assumed, precisely so the gap cannot be
    /// papered over.
    pub capture_rate_hz: u32,
    /// Native playback rate. Same caveat as [`AudioIo::capture_rate_hz`].
    pub playback_rate_hz: u32,

    /// The capture device that actually opened.
    ///
    /// The device that opened, not the one that was asked for — those differ
    /// whenever `None` was asked for, which is most of the time. An interface
    /// that draws the request instead of this is an interface that tells a
    /// person their microphone is "default".
    ///
    /// `None` when the backend opened a device and then would not describe it.
    /// Not a failure and not a placeholder: it is a device with nothing to show,
    /// and an interface must draw that as unmeasured rather than invent a name.
    pub capture: Option<CaptureDevice>,

    /// The playback device that actually opened.
    ///
    /// Same rule as [`AudioIo::capture`], and it matters more here: the fallback
    /// to the default output is the one a person cannot hear happening. What
    /// they can do is read this channel and see the name is not the one they
    /// picked.
    pub playback: Option<PlaybackDevice>,
}

/// O que segura os dois lados de pé.
///
/// Os dois fluxos do `cpal`, sempre no produto. Num teste com o recurso
/// `aparelho-de-mentira`, a linha que faz as vezes dos dois — ver `mentira`.
enum Vivos {
    Cpal {
        _input: cpal::Stream,
        _output: cpal::Stream,
    },
    #[cfg(feature = "aparelho-de-mentira")]
    Mentira { _linha: mentira::Linha },
}

/// One capture device the host is offering right now.
///
/// Two strings and not one, because they answer two different questions.
/// [`CaptureDevice::id`] is what a preference is written down as: `cpal` 0.18
/// documents [`cpal::DeviceId`] as stable "across program runs, device
/// disconnections, and system reboots where possible", and it round-trips
/// through `Display`/`FromStr`, which is exactly what surviving in a settings
/// file requires. [`CaptureDevice::name`] is what a person reads, and two
/// microphones of the same model report the same one.
///
/// [`CaptureDevice::default`] is carried rather than derived — "the default" is
/// a moving target, and a shell that wants to say *which* row is the current one
/// cannot recompute it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureDevice {
    /// The stable handle, as [`cpal::DeviceId`] writes itself. Never shown.
    pub id: String,
    /// What the host calls it, for a person to read.
    pub name: String,
    /// Whether this is the one [`open_default`] would take.
    pub default: bool,
}

/// One playback device the host is offering right now.
///
/// The twin of [`CaptureDevice`], and its own type rather than a shared one with
/// a direction field: an input id and an output id are both strings that parse
/// as a [`cpal::DeviceId`], so nothing but the type stops one being passed where
/// the other belongs. `cpal` would then hand back a device that cannot open the
/// stream being asked of it, and the failure would arrive as a build error about
/// a configuration rather than as "that is a microphone".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackDevice {
    /// The stable handle, as [`cpal::DeviceId`] writes itself. Never shown.
    pub id: String,
    /// What the host calls it, for a person to read.
    pub name: String,
    /// Whether this is the one [`open_default`] would take.
    pub default: bool,
}

/// Which devices [`open`] should ask the host for.
///
/// A struct with two named fields rather than two `Option<&str>` arguments, and
/// that is the whole reason it exists: the two are the same type, so a call site
/// that swapped them would compile, run, and fail by asking the speakers to
/// record. `Default` is both sides on the machine's own choice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wanted<'a> {
    /// Which microphone, as a [`CaptureDevice::id`]. `None` is the default.
    pub capture: Option<&'a str>,
    /// Where the sound comes out, as a [`PlaybackDevice::id`]. `None` is the
    /// default.
    pub playback: Option<&'a str>,
}

/// Describes one device, or gives up on it.
///
/// A device without both halves is dropped by every caller here, and that is
/// deliberate: a row with no id cannot be re-opened on the next run, and a row
/// with no name cannot be labelled — either way it is a control that does
/// nothing.
fn describe(device: &cpal::Device) -> Option<(String, String)> {
    let id = device.id().ok()?.to_string();
    let name = device.description().ok()?.name().to_owned();
    Some((id, name))
}

/// Every capture device the host will describe.
///
/// Returns an empty list rather than an error when the host will not enumerate.
/// A shell has one honest thing to draw either way — no devices — and turning
/// "the backend is unhappy" into a second empty state buys nothing. What a
/// caller must not do is read an empty list as "there is no microphone": the
/// default device can still open when enumeration fails, which is why
/// [`open_default`] does not consult this function.
#[must_use]
pub fn capture_devices() -> Vec<CaptureDevice> {
    let host = cpal::default_host();
    let default = host
        .default_input_device()
        .and_then(|device| device.id().ok());

    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    described(devices, default.as_ref())
        .into_iter()
        .map(|(id, name, default)| CaptureDevice { id, name, default })
        .collect()
}

/// Every playback device the host will describe.
///
/// The twin of [`capture_devices`], with the same reading of an empty list: the
/// host would not enumerate, **not** that there is nowhere to play. The default
/// output still opens when enumeration fails, which is why [`open`] with no
/// `playback` asked for never consults this.
#[must_use]
pub fn playback_devices() -> Vec<PlaybackDevice> {
    let host = cpal::default_host();
    let default = host
        .default_output_device()
        .and_then(|device| device.id().ok());

    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    described(devices, default.as_ref())
        .into_iter()
        .map(|(id, name, default)| PlaybackDevice { id, name, default })
        .collect()
}

/// Every device in `devices` this host will describe, and which one is default.
///
/// Shared by both sides rather than written twice: the two lists answer the same
/// three questions, and the one thing that must not drift between them is which
/// rows get dropped. A side that kept the rows without an id would be a side
/// whose picks do not survive a restart.
fn described(
    devices: impl Iterator<Item = cpal::Device>,
    default: Option<&cpal::DeviceId>,
) -> Vec<(String, String, bool)> {
    devices
        .filter_map(|device| {
            let is_default = device.id().ok().as_ref() == default;
            let (id, name) = describe(&device)?;
            Some((id, name, is_default))
        })
        .collect()
}

/// Finds the device an id names, or takes the host's default for that side.
///
/// The id is refused rather than quietly ignored. Falling back here would put
/// the decision in the wrong place: this function cannot tell a preference
/// written down last week from a row a person clicked ten seconds ago, and only
/// one of those may be silently replaced.
fn resolve(
    host: &cpal::Host,
    wanted: Option<&str>,
    side: Side,
) -> Result<cpal::Device, DeviceError> {
    let Some(wanted) = wanted else {
        let padrao = padrao_de(host, side).ok_or(match side {
            Side::Input => DeviceError::NoInputDevice,
            Side::Output => DeviceError::NoOutputDevice,
        })?;
        return Ok(if cfg!(windows) {
            pelo_identificador(host, padrao)
        } else {
            padrao
        });
    };
    wanted
        .parse::<cpal::DeviceId>()
        .ok()
        .and_then(|id| host.device_by_id(&id))
        .ok_or_else(|| match side {
            Side::Input => DeviceError::CaptureDeviceGone {
                id: wanted.to_owned(),
            },
            Side::Output => DeviceError::PlaybackDeviceGone {
                id: wanted.to_owned(),
            },
        })
}

/// O aparelho padrão de um lado, agora.
fn padrao_de(host: &cpal::Host, side: Side) -> Option<cpal::Device> {
    match side {
        Side::Input => host.default_input_device(),
        Side::Output => host.default_output_device(),
    }
}

/// **O padrão do Windows, aberto pelo identificador dele**, como se a pessoa o
/// tivesse escolhido na lista.
///
/// Aberto como «o padrão», o `cpal` 0.18 passa por uma linha de trabalho do
/// próprio Windows, que ele mesmo estraga quando um aparelho some ou muda: dali em
/// diante o Windows recusa toda abertura do padrão («Não é possível alterar o modo
/// de thread depois de o mesmo estar definido», −2147417850), e a voz fica sem
/// microfone até o aplicativo reiniciar. Relato de 22/12/2026, 10 s de recusas em
/// série; é o `cpal` 1402. Pelo identificador, a abertura não passa por lá.
///
/// Em troca, o Windows deixa de levar o som sozinho para o padrão novo. Quem abre
/// põe uma [`VigiaDoPadrao`].
fn pelo_identificador(host: &cpal::Host, padrao: cpal::Device) -> cpal::Device {
    padrao
        .id()
        .ok()
        .and_then(|id| host.device_by_id(&id))
        .unwrap_or(padrao)
}

/// De quanto em quanto tempo a [`VigiaDoPadrao`] olha.
const ENTRE_OLHADAS_NO_PADRAO: Duration = Duration::from_millis(500);

/// **Avisa quando o aparelho padrão do Windows muda**, para quem pediu «o padrão»
/// e o tem aberto pelo identificador ([`pelo_identificador`]).
///
/// O aviso é o mesmo que o `cpal` daria ([`FalhaDeAparelho::Trocado`]), nos
/// contadores do fluxo, e quem reabre é o ciclo de sempre. Um aviso só: quem
/// reabre ganha outra vigia. Larga a linha dela ao cair.
pub(crate) struct VigiaDoPadrao {
    _parar: Sender<()>,
}

impl VigiaDoPadrao {
    /// Vigia os lados pedidos sem aparelho escolhido. `None` fora do Windows, onde
    /// o padrão é aberto como padrão, e quando não há lado a vigiar.
    pub(crate) fn de(
        lados: impl IntoIterator<Item = (Side, String)>,
        contadores: &Arc<StreamCounters>,
    ) -> Option<Self> {
        let abertos: Vec<_> = lados.into_iter().collect();
        if !cfg!(windows) || abertos.is_empty() {
            return None;
        }
        let (parar, quando_parar) = std::sync::mpsc::channel();
        let contadores = Arc::clone(contadores);
        let subiu = std::thread::Builder::new()
            .name("seele-padrao".into())
            .spawn(move || {
                let host = cpal::default_host();
                let agora = |lado| Some(padrao_de(&host, lado)?.id().ok()?.to_string());
                if trocou(&abertos, agora, &quando_parar, ENTRE_OLHADAS_NO_PADRAO) {
                    contadores.record_stream_error(FalhaDeAparelho::Trocado);
                }
            });
        match subiu {
            Ok(_) => Some(Self { _parar: parar }),
            Err(erro) => {
                tracing::warn!(%erro, "a troca do aparelho padrão não será seguida sozinha");
                None
            }
        }
    }
}

/// Olha o padrão de cada lado até um deles não ser mais o que abriu, e diz que
/// sim; ou até quem o abriu largar, e diz que não.
///
/// Sem padrão nenhum não é troca: o aparelho que sumiu já derruba o fluxo dele.
fn trocou(
    abertos: &[(Side, String)],
    agora: impl Fn(Side) -> Option<String>,
    parar: &Receiver<()>,
    entre: Duration,
) -> bool {
    while parar.recv_timeout(entre) == Err(RecvTimeoutError::Timeout) {
        if abertos
            .iter()
            .any(|(lado, aberto)| agora(*lado).is_some_and(|agora| agora != *aberto))
        {
            return true;
        }
    }
    false
}

/// Opens the default input and output devices and starts both streams.
///
/// `ring_ms` sizes each ring. It only has to absorb scheduling jitter between
/// the device callback and the processing thread, so a few device buffers is
/// plenty — M1.1 measured this machine's native buffer at 512 frames, about
/// 10.7 ms. This is **not** the jitter buffer, which is adaptive, per source,
/// and a different component entirely.
///
/// # Errors
///
/// Returns [`DeviceError`] if a device is missing, will not describe itself,
/// speaks a format this build does not convert, or refuses to open or start.
pub fn open_default(ring_ms: u32) -> Result<AudioIo, DeviceError> {
    open(Wanted::default(), ring_ms)
}

/// A configuração de um lado, pedindo [`SAMPLE_RATE_HZ`] quando o aparelho a
/// oferece.
///
/// # Por que perguntar, em vez de aceitar o padrão
///
/// Porque o padrão do sistema não é escolhido pensando em voz. Um microfone que
/// **suporta** 48 kHz frequentemente tem 44,1 kHz como padrão — é a taxa do CD,
/// e é o que o sistema oferece a quem toca música. Aceitá-la punha um
/// reamostrador no caminho de captura e outro no de reprodução, para uma
/// conversão que o aparelho faria de graça se alguém pedisse.
///
/// O custo não é só de CPU. `specs/03-audio.md` fixa 48 kHz como a taxa do
/// projeto inteiro, e cada conversão a mais é filtro a mais entre a voz de quem
/// fala e o ouvido de quem escuta.
///
/// # O que isto **não** conserta, e é honesto dizer
///
/// Um fone Bluetooth em HFP — o modo que o sistema liga quando o microfone dele
/// é usado — não *oferece* 48 kHz: ele oferece 8 ou 16 kHz e mais nada. Aqui
/// não há o que pedir, e o resultado continua sendo o som abafado que esse modo
/// produz. O que esta função faz nesse caso é o que dá para fazer: devolve a
/// configuração de verdade, e a taxa aparece em [`AudioIo::capture_rate_hz`]
/// para quem quiser dizer à pessoa por que o microfone dela soa assim.
/// Qual das faixas oferecidas serve, se alguma serve.
///
/// Separada de [`negociar`] porque é a única parte dela que **não** precisa de
/// uma placa de som: é uma escolha sobre uma lista, e o cabeçalho deste módulo
/// pede exatamente isto — a lógica sai daqui para onde um teste alcança, e o
/// que fica é fiação.
///
/// Mesmo formato e mesma contagem de canais que o padrão, de propósito: o que
/// se está trocando é a **taxa**, e só ela. Trocar formato ou canal junto seria
/// escolher por quem não pediu, e a mistura de dois canais para um já acontece
/// em [`crate::rt`] de um jeito que esta função não deve adivinhar.
fn escolher_taxa(
    padrao: &cpal::SupportedStreamConfig,
    faixas: Vec<cpal::SupportedStreamConfigRange>,
) -> Option<cpal::SupportedStreamConfig> {
    faixas
        .into_iter()
        .filter(|faixa| {
            faixa.sample_format() == padrao.sample_format() && faixa.channels() == padrao.channels()
        })
        .find_map(|faixa| faixa.try_with_sample_rate(SAMPLE_RATE_HZ))
}

fn negociar(device: &cpal::Device, side: Side) -> Result<cpal::SupportedStreamConfig, DeviceError> {
    let padrao = match side {
        Side::Input => device.default_input_config(),
        Side::Output => device.default_output_config(),
    }
    .map_err(|source| DeviceError::Device {
        side,
        stage: Stage::Config,
        source,
    })?;

    if padrao.sample_rate() == SAMPLE_RATE_HZ {
        return Ok(padrao);
    }

    // Uma falha ao listar não é uma falha ao abrir: o padrão já está na mão e
    // funciona. Este caminho existe para melhorar o que há, nunca para impedir
    // alguém de entrar.
    let faixas = match side {
        Side::Input => device.supported_input_configs().map(Iterator::collect),
        Side::Output => device.supported_output_configs().map(Iterator::collect),
    };
    let Ok(faixas): Result<Vec<_>, _> = faixas else {
        return Ok(padrao);
    };

    match escolher_taxa(&padrao, faixas) {
        Some(config) => {
            tracing::info!(
                ?side,
                padrao_hz = padrao.sample_rate(),
                pedido_hz = SAMPLE_RATE_HZ,
                "o aparelho oferece a taxa do projeto; pedida em vez do padrão do sistema"
            );
            Ok(config)
        }
        None => {
            tracing::info!(
                ?side,
                taxa_hz = padrao.sample_rate(),
                projeto_hz = SAMPLE_RATE_HZ,
                "o aparelho não oferece a taxa do projeto; reamostragem no caminho"
            );
            Ok(padrao)
        }
    }
}

/// Opens the chosen devices, taking the host's default for each side left unset.
///
/// Each half of `wanted` is an id — a [`CaptureDevice::id`] or a
/// [`PlaybackDevice::id`] — never a name. An id and not an index because the
/// list a person picked from is minutes old by the time the pick lands, and an
/// index into a list that changed underneath points at a *different* device
/// rather than at nothing; an id and not a name because two interfaces of the
/// same model share a name, and the second one would be unpickable.
///
/// # Errors
///
/// [`DeviceError::CaptureDeviceGone`] or [`DeviceError::PlaybackDeviceGone`]
/// when an id names a device the host is not offering — an unplugged interface,
/// a preference written down by an older run, or an id from another host.
/// Otherwise the same failures as [`open_default`].
pub fn open(wanted: Wanted<'_>, ring_ms: u32) -> Result<AudioIo, DeviceError> {
    // **Antes do `cpal`, e antes de qualquer outra coisa**: um id de mentira
    // nunca chega ao host, nem para ser enumerado. Ver `mentira`.
    #[cfg(feature = "aparelho-de-mentira")]
    if let Some(nome) = mentira::pedido(wanted) {
        return Ok(mentira::abrir(nome, ring_ms));
    }
    let host = cpal::default_host();

    let input_device = resolve(&host, wanted.capture, Side::Input)?;
    let output_device = resolve(&host, wanted.playback, Side::Output)?;

    let in_config = negociar(&input_device, Side::Input)?;
    let out_config = negociar(&output_device, Side::Output)?;

    // Read off the device that opened, not off the request: with `None` asked
    // for — which is most of the time — the request has no name in it at all.
    let capture = describe(&input_device).map(|(id, name)| CaptureDevice {
        default: host
            .default_input_device()
            .and_then(|device| device.id().ok())
            .is_some_and(|default| default.to_string() == id),
        id,
        name,
    });
    let playback = describe(&output_device).map(|(id, name)| PlaybackDevice {
        default: host
            .default_output_device()
            .and_then(|device| device.id().ok())
            .is_some_and(|default| default.to_string() == id),
        id,
        name,
    });
    let capture_rate_hz = in_config.sample_rate();
    let playback_rate_hz = out_config.sample_rate();

    // A device `cpal` agreed to describe always reports at least one channel;
    // `NonZeroU16::MIN` is a defensive floor, not an expected path.
    let in_channels = NonZeroU16::new(in_config.channels()).unwrap_or(NonZeroU16::MIN);
    let out_channels = NonZeroU16::new(out_config.channels()).unwrap_or(NonZeroU16::MIN);

    let counters = StreamCounters::shared();

    // Every allocation on the audio path happens here, at setup. Nothing below
    // this channel may allocate — enforced by tests/realtime_safety.rs.
    let (sink, captured) = capture_path(
        capacity_for_ms(ring_ms, capture_rate_hz),
        in_channels,
        Arc::clone(&counters),
    );
    let (to_device, source) = playback_path(
        capacity_for_ms(ring_ms, playback_rate_hz),
        out_channels,
        Arc::clone(&counters),
    );

    // specs/03-audio.md wants 48 kHz mono f32 internally, but devices deliver
    // whatever they like: CoreAudio tends to f32, ALSA often i16. Format
    // conversion happens per sample inside the callback (see `rt::RawSample`);
    // rate conversion is `resample`'s job on the processing thread.
    let input = match in_config.sample_format() {
        cpal::SampleFormat::F32 => {
            input_stream::<f32>(&input_device, in_config.into(), sink, Arc::clone(&counters))
        }
        cpal::SampleFormat::I16 => {
            input_stream::<i16>(&input_device, in_config.into(), sink, Arc::clone(&counters))
        }
        cpal::SampleFormat::U16 => {
            input_stream::<u16>(&input_device, in_config.into(), sink, Arc::clone(&counters))
        }
        cpal::SampleFormat::I32 => {
            input_stream::<i32>(&input_device, in_config.into(), sink, Arc::clone(&counters))
        }
        format => {
            return Err(DeviceError::UnsupportedSampleFormat {
                side: Side::Input,
                format,
            });
        }
    }
    .map_err(|source| DeviceError::Device {
        side: Side::Input,
        stage: Stage::Build,
        source,
    })?;

    let output = match out_config.sample_format() {
        cpal::SampleFormat::F32 => output_stream::<f32>(
            &output_device,
            out_config.into(),
            source,
            Arc::clone(&counters),
        ),
        cpal::SampleFormat::I16 => output_stream::<i16>(
            &output_device,
            out_config.into(),
            source,
            Arc::clone(&counters),
        ),
        cpal::SampleFormat::U16 => output_stream::<u16>(
            &output_device,
            out_config.into(),
            source,
            Arc::clone(&counters),
        ),
        cpal::SampleFormat::I32 => output_stream::<i32>(
            &output_device,
            out_config.into(),
            source,
            Arc::clone(&counters),
        ),
        format => {
            return Err(DeviceError::UnsupportedSampleFormat {
                side: Side::Output,
                format,
            });
        }
    }
    .map_err(|source| DeviceError::Device {
        side: Side::Output,
        stage: Stage::Build,
        source,
    })?;

    input.play().map_err(|source| DeviceError::Device {
        side: Side::Input,
        stage: Stage::Start,
        source,
    })?;
    output.play().map_err(|source| DeviceError::Device {
        side: Side::Output,
        stage: Stage::Start,
        source,
    })?;

    let do_padrao = [
        (Side::Input, wanted.capture, capture.as_ref().map(|a| &a.id)),
        (
            Side::Output,
            wanted.playback,
            playback.as_ref().map(|a| &a.id),
        ),
    ];
    let vigia = VigiaDoPadrao::de(
        do_padrao
            .into_iter()
            .filter(|(_, pedido, _)| pedido.is_none())
            .filter_map(|(lado, _, aberto)| Some((lado, aberto?.clone()))),
        &counters,
    );

    Ok(AudioIo {
        _vivos: Vivos::Cpal {
            _input: input,
            _output: output,
        },
        _vigia: vigia,
        captured,
        to_device,
        counters,
        capture_rate_hz,
        playback_rate_hz,
        capture,
        playback,
    })
}

/// O toque da sala pessoal tocando, numa linha de execução própria.
///
/// Uma linha própria porque `cpal::Stream` não é `Send` em toda plataforma
/// (ver [`AudioIo`]): ele nasce e morre na mesma linha, e o que sai daqui é só
/// o pedido de parar. **Abre só a saída.** Largar o `Tocador` para o som.
#[derive(Debug)]
pub struct Tocador {
    parar: Option<std::sync::mpsc::Sender<()>>,
    linha: Option<std::thread::JoinHandle<()>>,
    saida: Option<PlaybackDevice>,
}

impl Tocador {
    /// Começa a tocar o toque em laço, na saída de id `saida`, ou na padrão.
    ///
    /// # Errors
    ///
    /// As mesmas falhas de abrir a saída em [`open`]: o aparelho sumiu, não
    /// se descreve, não abre ou não começa. A entrada nunca é tocada.
    pub fn tocar(saida: Option<String>, volume: f32) -> Result<Self, DeviceError> {
        let (parar, quando_parar) = std::sync::mpsc::channel::<()>();
        let (pronto, quando_pronto) =
            std::sync::mpsc::channel::<Result<Option<PlaybackDevice>, DeviceError>>();
        let linha = std::thread::Builder::new()
            .name("seele-toque".into())
            .spawn(move || {
                let aberto = abrir_saida_do_toque(saida.as_deref(), volume);
                match aberto {
                    Ok((fluxo, descrito)) => {
                        let _ = pronto.send(Ok(descrito));
                        // Até alguém mandar parar, ou o `Tocador` cair.
                        let _ = quando_parar.recv();
                        drop(fluxo);
                    }
                    Err(erro) => {
                        let _ = pronto.send(Err(erro));
                    }
                }
            })
            .map_err(|erro| DeviceError::LinhaDoToque(erro.to_string()))?;
        match quando_pronto.recv() {
            Ok(Ok(descrito)) => Ok(Self {
                parar: Some(parar),
                linha: Some(linha),
                saida: descrito,
            }),
            Ok(Err(erro)) => {
                let _ = linha.join();
                Err(erro)
            }
            // A linha caiu sem responder: um pânico dentro do `cpal`.
            Err(_) => {
                let _ = linha.join();
                Err(DeviceError::LinhaDoToque(
                    "a linha do toque terminou sem dizer se abriu".to_owned(),
                ))
            }
        }
    }

    /// A saída que de fato abriu.
    #[must_use]
    pub fn saida(&self) -> Option<&PlaybackDevice> {
        self.saida.as_ref()
    }
}

impl Drop for Tocador {
    fn drop(&mut self) {
        if let Some(parar) = self.parar.take() {
            let _ = parar.send(());
        }
        if let Some(linha) = self.linha.take() {
            let _ = linha.join();
        }
    }
}

/// Abre só a saída, com o toque tocando nela. **Nunca** a entrada.
fn abrir_saida_do_toque(
    saida: Option<&str>,
    volume: f32,
) -> Result<(cpal::Stream, Option<PlaybackDevice>), DeviceError> {
    let host = cpal::default_host();
    let aparelho = resolve(&host, saida, Side::Output)?;
    let config = negociar(&aparelho, Side::Output)?;
    let descrito = describe(&aparelho).map(|(id, name)| PlaybackDevice {
        default: host
            .default_output_device()
            .and_then(|device| device.id().ok())
            .is_some_and(|default| default.to_string() == id),
        id,
        name,
    });
    let toque = crate::toque::Toque::novo(config.sample_rate()).com_volume(volume);
    let canais = usize::from(config.channels());
    let erros = StreamCounters::shared();
    let fluxo = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            fluxo_do_toque::<f32>(&aparelho, config.into(), toque, canais, erros)
        }
        cpal::SampleFormat::I16 => {
            fluxo_do_toque::<i16>(&aparelho, config.into(), toque, canais, erros)
        }
        cpal::SampleFormat::U16 => {
            fluxo_do_toque::<u16>(&aparelho, config.into(), toque, canais, erros)
        }
        cpal::SampleFormat::I32 => {
            fluxo_do_toque::<i32>(&aparelho, config.into(), toque, canais, erros)
        }
        format => {
            return Err(DeviceError::UnsupportedSampleFormat {
                side: Side::Output,
                format,
            })
        }
    }
    .map_err(|source| DeviceError::Device {
        side: Side::Output,
        stage: Stage::Build,
        source,
    })?;
    fluxo.play().map_err(|source| DeviceError::Device {
        side: Side::Output,
        stage: Stage::Start,
        source,
    })?;
    Ok((fluxo, descrito))
}

fn fluxo_do_toque<T: RawSample + cpal::SizedSample>(
    aparelho: &cpal::Device,
    config: cpal::StreamConfig,
    mut toque: crate::toque::Toque,
    canais: usize,
    erros: Arc<StreamCounters>,
) -> Result<cpal::Stream, cpal::Error> {
    aparelho.build_output_stream(
        config,
        move |dados: &mut [T], _info: &cpal::OutputCallbackInfo| toque.preencher(dados, canais),
        retorno_de_erro(erros),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A troca do padrão é seguida com o aparelho aberto pelo identificador**
    /// (cpal 1402). Um instante sem padrão nenhum não é troca.
    #[test]
    fn a_vigia_avisa_quando_o_padrao_deixa_de_ser_o_que_abriu() {
        let abertos = [
            (Side::Input, "microfone".to_owned()),
            (Side::Output, "fone".to_owned()),
        ];
        let olhadas = std::cell::Cell::new(0);
        let agora = |lado| match lado {
            Side::Input => Some("microfone".to_owned()),
            Side::Output => {
                olhadas.set(olhadas.get() + 1);
                match olhadas.get() {
                    1 | 3 => Some("fone".to_owned()),
                    2 => None,
                    _ => Some("caixa de som".to_owned()),
                }
            }
        };
        let (_parar, quando_parar) = std::sync::mpsc::channel();
        let instante = Duration::from_millis(1);
        assert!(trocou(&abertos, agora, &quando_parar, instante));
        assert_eq!(olhadas.get(), 4, "avisou antes de o padrão mudar");
    }

    /// Largar o aparelho acaba com a vigia na hora, sem esperar a próxima olhada.
    #[test]
    fn a_vigia_acaba_com_quem_a_abriu() {
        let (parar, quando_parar) = std::sync::mpsc::channel();
        drop(parar);
        let abertos = [(Side::Input, "microfone".to_owned())];
        let outro = |_| Some("outro".to_owned());
        let muito = Duration::from_secs(600);
        assert!(!trocou(&abertos, outro, &quando_parar, muito));
    }

    /// O que o cpal manda pelo retorno de erro, e o que o produto faz com isso.
    ///
    /// Testável em qualquer máquina — inclusive na CI, que não tem placa de som
    /// — porque `cpal::Error::new` é público e a classificação é uma função
    /// total sobre o enum. Era exatamente esta informação que o produto jogava
    /// fora em `input_stream` e `output_stream`: o erro chegava, era contado, e
    /// o tipo dele — a única parte que diz se o aparelho **mudou** ou só
    /// tropeçou — morria ali.
    mod classificacao_do_erro_do_cpal {
        use super::*;
        use crate::supervisor::FalhaDeAparelho;
        use cpal::ErrorKind;

        #[test]
        fn a_troca_de_aparelho_do_sistema_pede_reabertura() {
            // Windows/WASAPI manda isto quando o padrão do sistema muda ou o
            // aparelho é desconectado, e **continua tocando no endpoint
            // antigo**. Sem reabrir, quem trocou de fone pela bandeja fica preso
            // ao anterior até reiniciar o app — que é o defeito relatado.
            assert_eq!(
                classificar(&cpal::Error::new(ErrorKind::DeviceChanged)),
                FalhaDeAparelho::Trocado
            );
        }

        #[test]
        fn o_aparelho_que_sumiu_pede_reabertura() {
            // macOS: a entrada, e qualquer aparelho aberto por id, vão para o
            // `DisconnectManager`, que pausa o fluxo e devolve isto sem nunca
            // despausar.
            for sumiu in [
                ErrorKind::DeviceNotAvailable,
                ErrorKind::StreamInvalidated,
                ErrorKind::HostUnavailable,
            ] {
                assert_eq!(
                    classificar(&cpal::Error::new(sumiu)),
                    FalhaDeAparelho::Sumiu,
                    "{sumiu:?}"
                );
            }
        }

        #[test]
        fn um_tropeco_nao_derruba_um_aparelho_que_esta_funcionando() {
            // A outra metade, e a que protege contra o conserto exagerado: um
            // `Xrun` é um estalo, não um aparelho que foi embora. Reabrir por
            // causa dele trocaria um clique por um segundo de silêncio, várias
            // vezes ao dia, em toda máquina carregada.
            //
            // A lista é **todas** as variantes que o `cpal` 0.18 tem hoje e que
            // não são das duas famílias acima. `ErrorKind` é `non_exhaustive`,
            // então nenhuma anotação de tipo obriga esta lista a crescer junto
            // com o `cpal`; o que dá para fazer é prender por comportamento a
            // superfície de hoje inteira, e é isto. O dia em que subir o `cpal`
            // e uma variante nova aparecer, ela é a única que estará fora — e
            // decidir onde ela cai é revisão de quem sobe a dependência, não
            // uma omissão que passa calada.
            for tropeco in [
                ErrorKind::Xrun,
                ErrorKind::DeviceBusy,
                ErrorKind::RealtimeDenied,
                ErrorKind::BackendError,
                ErrorKind::InvalidInput,
                ErrorKind::PermissionDenied,
                ErrorKind::ResourceExhausted,
                ErrorKind::UnsupportedConfig,
                ErrorKind::UnsupportedOperation,
                ErrorKind::Other,
            ] {
                assert_eq!(
                    classificar(&cpal::Error::new(tropeco)),
                    FalhaDeAparelho::Transitoria,
                    "{tropeco:?}"
                );
            }
        }
    }

    /// O fechamento que o `cpal` chama quando o aparelho reclama.
    ///
    /// Estes testes existem porque a revisão achou o buraco: `classificar`
    /// estava coberta, o laço estava coberto, e **a ligação entre as duas** —
    /// o retorno de erro que o `cpal` recebe — não estava. Trocar o corpo do
    /// retorno por «conta e esquece» reproduzia o defeito original sem reprovar
    /// nada. Abrir o fluxo precisa de placa de som; chamar o retorno não, e é
    /// exatamente o retorno que carrega o conserto.
    mod retorno_de_erro_do_cpal {
        use super::*;
        use crate::supervisor::AvisoDeAparelho;
        use cpal::ErrorKind;

        /// Chama o retorno com os erros dados e devolve o que o laço leria.
        fn o_que_o_laco_le(erros: &[ErrorKind]) -> AvisoDeAparelho {
            let contadores = Arc::new(StreamCounters::default());
            let mut retorno = retorno_de_erro(Arc::clone(&contadores));
            for kind in erros {
                retorno(cpal::Error::new(*kind));
            }
            contadores.aviso_de_aparelho()
        }

        #[test]
        fn a_troca_feita_no_sistema_chega_ao_laco_como_troca() {
            assert_eq!(
                o_que_o_laco_le(&[ErrorKind::DeviceChanged]),
                AvisoDeAparelho {
                    trocas: 1,
                    sumicos: 0
                }
            );
        }

        #[test]
        fn o_aparelho_arrancado_chega_ao_laco_como_sumico() {
            assert_eq!(
                o_que_o_laco_le(&[ErrorKind::DeviceNotAvailable, ErrorKind::StreamInvalidated]),
                AvisoDeAparelho {
                    trocas: 0,
                    sumicos: 2
                }
            );
        }

        #[test]
        fn um_estalo_nao_vira_aviso_de_aparelho_nenhum() {
            // A outra metade do guarda: se o retorno passasse a mandar tudo
            // como «sumiu», o laço reabriria a cada estalo. Este teste é o que
            // impede o conserto exagerado.
            assert_eq!(
                o_que_o_laco_le(&[ErrorKind::Xrun, ErrorKind::DeviceBusy, ErrorKind::Other]),
                AvisoDeAparelho::default()
            );
        }
    }

    /// The devices this machine is offering, or `None` when it offers none.
    ///
    /// A skip and not an empty pass: a test that silently succeeds on a machine
    /// with no microphone is a test that succeeds on every machine, which is the
    /// same as not having written it. CI has no sound card, so the tests below
    /// that need one say so out loud instead.
    fn microphones_or_skip(what: &str) -> Option<Vec<CaptureDevice>> {
        let found = capture_devices();
        if found.is_empty() {
            eprintln!("skipped {what}: this machine lists no capture device");
            return None;
        }
        Some(found)
    }

    /// The same, for the other side of the pair.
    fn speakers_or_skip(what: &str) -> Option<Vec<PlaybackDevice>> {
        let found = playback_devices();
        if found.is_empty() {
            eprintln!("skipped {what}: this machine lists no playback device");
            return None;
        }
        Some(found)
    }

    /// Asks for a playback device by id, with the machine's own microphone.
    fn open_playback(id: &str) -> Result<AudioIo, DeviceError> {
        open(
            Wanted {
                capture: None,
                playback: Some(id),
            },
            100,
        )
    }

    /// Asks `resolve` for one side, which is where an id becomes a variant.
    ///
    /// **Through `resolve` and not through `open`, and that is the whole point.**
    /// `open` resolves the input side first, always — so a test that asked for a
    /// bad *playback* id while leaving capture as `None` was really asking for
    /// this machine's microphone, and came back `NoInputDevice` on a machine
    /// without one. It did that on the Windows box, and the claim written above
    /// these tests — «needs no sound card» — was false the whole time.
    ///
    /// An unparseable id never reaches the host: it dies in `parse`, which is why
    /// this needs no device at all, now truthfully.
    fn refuse(id: &str, side: Side) -> Option<DeviceError> {
        resolve(&cpal::default_host(), Some(id), side).err()
    }

    #[test]
    fn an_id_that_names_no_device_is_an_enum_and_not_a_panic() {
        // Nothing that is not `host:device` can name a device on any host, so
        // this is refused before the audio subsystem is asked anything at all.
        //
        // The case is not hypothetical. A preference written down by an older
        // build, a settings file copied between two machines, or an interface
        // that was unplugged — all three arrive here as a string that has to
        // come back as a variant somebody can write a sentence for, rather than
        // as a client that will not start.
        // `.err()` because the success side is a live `AudioIo`, which has no
        // `Debug` and nothing worth printing: `None` here already says the only
        // thing that matters about it — it opened, when it had to refuse.
        let refused = refuse("isto nao e um dispositivo", Side::Input);
        assert!(
            matches!(refused, Some(DeviceError::CaptureDeviceGone { .. })),
            "an unparseable id came back as something other than a missing device: \
             {refused:?}"
        );
    }

    #[test]
    fn a_playback_id_that_names_no_device_is_an_enum_and_not_a_panic() {
        // It matters more on this side: the fallback that follows a refusal is
        // silent by construction — nobody hears the speakers they did not pick —
        // so the refusal itself is the only thing there is to act on.
        let refused = refuse("isto tambem nao e um dispositivo", Side::Output);
        assert!(
            matches!(refused, Some(DeviceError::PlaybackDeviceGone { .. })),
            "an unparseable playback id came back as something other than a missing \
             device: {refused:?}"
        );
    }

    #[test]
    fn a_refusal_carries_the_id_that_was_asked_for() {
        // Without it the log channel says a device is gone and never says which,
        // which is exactly the report nobody can act on.
        let Some(DeviceError::CaptureDeviceGone { id }) = refuse("alsa:hw:99,99", Side::Input)
        else {
            panic!("this machine claims to have alsa:hw:99,99");
        };
        assert_eq!(id, "alsa:hw:99,99");
    }

    #[test]
    fn a_playback_refusal_carries_the_id_that_was_asked_for() {
        // **O pulo daqui era mentira, e mentira que escondia isto.** Ele dizia
        // «esta máquina alega ter alsa:hw:98,98» e voltava verde; a verdade é que
        // ele passava por `open`, que pede o microfone padrão antes de olhar para
        // a saída, e no Windows sem microfone a recusa que chegava era outra. Um
        // pulo com o motivo errado é pior que vermelho: ele fecha o assunto.
        let Some(DeviceError::PlaybackDeviceGone { id }) = refuse("alsa:hw:98,98", Side::Output)
        else {
            panic!("this machine claims to have alsa:hw:98,98");
        };
        assert_eq!(id, "alsa:hw:98,98");
    }

    #[test]
    fn every_failure_blames_exactly_one_side() {
        // The whole point of `side`: a caller holding one preference per side
        // gives up the one that failed. Blame the wrong half and it keeps the
        // device that would not open while discarding a choice that was fine —
        // and on the audio side that is a session that comes up silent for a
        // reason nothing in it explains.
        //
        // Written out one variant at a time rather than looped, because the
        // value of the test is the pairing, and a loop would have to carry the
        // answer next to the question anyway.
        let both_sides = [
            (DeviceError::NoInputDevice, Side::Input),
            (
                DeviceError::CaptureDeviceGone { id: "x".into() },
                Side::Input,
            ),
            (DeviceError::NoOutputDevice, Side::Output),
            (
                DeviceError::PlaybackDeviceGone { id: "x".into() },
                Side::Output,
            ),
            (
                DeviceError::UnsupportedSampleFormat {
                    side: Side::Input,
                    format: cpal::SampleFormat::F64,
                },
                Side::Input,
            ),
            (
                DeviceError::UnsupportedSampleFormat {
                    side: Side::Output,
                    format: cpal::SampleFormat::F64,
                },
                Side::Output,
            ),
        ];
        for (error, side) in both_sides {
            assert_eq!(
                error.side(),
                side,
                "`{error}` blames the wrong half of the pair"
            );
        }
    }

    #[test]
    fn every_listed_device_is_labelled_and_at_most_one_is_the_default() {
        let Some(found) = microphones_or_skip("the labelling check") else {
            return;
        };

        for device in &found {
            assert!(
                !device.id.is_empty(),
                "a device with no id cannot be chosen"
            );
            assert!(
                !device.name.is_empty(),
                "a device with no name cannot be labelled, so it is a row that does nothing"
            );
        }
        if found.len() < 2 {
            // Said out loud, because the channel below cannot fail with one row
            // and a check that cannot fail reads like a check that passed.
            eprintln!(
                "the capture default check proves nothing here: this machine lists one microphone"
            );
        }
        assert!(
            found.iter().filter(|device| device.default).count() <= 1,
            "two devices both claim to be the machine's default, so a screen \
             marking the current row would mark two"
        );
    }

    #[test]
    fn every_listed_id_finds_its_device_again() {
        // The whole contract of an id: it is what gets written to disk, and the
        // next run has to be able to turn it back into the same microphone. A
        // list whose ids do not round-trip is a picker whose picks never take.
        let Some(found) = microphones_or_skip("the round-trip check") else {
            return;
        };
        let host = cpal::default_host();

        for device in &found {
            let Ok(id) = device.id.parse::<cpal::DeviceId>() else {
                panic!("the id {:?} does not parse back", device.id);
            };
            let Some(again) = host.device_by_id(&id) else {
                panic!(
                    "the id {:?} finds no device on the host that listed it",
                    device.id
                );
            };
            assert_eq!(
                describe(&again).map(|(_, name)| name),
                Some(device.name.clone()),
                "the id {:?} came back as a different device",
                device.id
            );
        }
    }

    #[test]
    fn every_listed_output_is_labelled_and_at_most_one_is_the_default() {
        let Some(found) = speakers_or_skip("the playback labelling check") else {
            return;
        };

        for device in &found {
            assert!(
                !device.id.is_empty(),
                "a device with no id cannot be chosen"
            );
            assert!(
                !device.name.is_empty(),
                "a device with no name cannot be labelled, so it is a row that does nothing"
            );
        }
        if found.len() < 2 {
            eprintln!(
                "the playback default check proves nothing here: this machine lists one output"
            );
        }
        assert!(
            found.iter().filter(|device| device.default).count() <= 1,
            "two outputs both claim to be the machine's default, so a screen \
             marking the current row would mark two"
        );
    }

    #[test]
    fn every_listed_output_id_finds_its_device_again() {
        // The same contract the capture list has to keep, and the same reason:
        // the id is what gets written to disk, and the next run has to turn it
        // back into the same speakers.
        let Some(found) = speakers_or_skip("the playback round-trip check") else {
            return;
        };
        let host = cpal::default_host();

        for device in &found {
            let Ok(id) = device.id.parse::<cpal::DeviceId>() else {
                panic!("the id {:?} does not parse back", device.id);
            };
            let Some(again) = host.device_by_id(&id) else {
                panic!(
                    "the id {:?} finds no device on the host that listed it",
                    device.id
                );
            };
            assert_eq!(
                describe(&again).map(|(_, name)| name),
                Some(device.name.clone()),
                "the id {:?} came back as a different device",
                device.id
            );
        }
    }

    #[test]
    fn a_listed_output_opens_and_reports_itself() {
        // The two halves this feature is made of, together: an id off the list
        // opens, and what comes back names the device that opened rather than
        // the request. A picker built on either half alone is a picker that
        // shows a row it did not open, or opens a device it cannot name.
        let (Some(speakers), Some(_)) = (
            speakers_or_skip("the playback open check"),
            microphones_or_skip("the playback open check"),
        ) else {
            return;
        };
        // Deliberately not the machine's default. Asking for the default proves
        // nothing: an `open` that dropped the request on the floor and took the
        // default anyway would pass, and dropping the request on the floor is
        // the entire failure this guards against.
        let Some(wanted) = speakers.iter().find(|device| !device.default) else {
            eprintln!(
                "skipped the playback open check: this machine offers only its default output, \
                 so asking for one proves nothing"
            );
            return;
        };

        let opened = match open_playback(&wanted.id) {
            Ok(opened) => opened,
            // A device that is listed and will not open is a real machine
            // state — exclusive-mode outputs and virtual devices both do it —
            // and this test has no way to tell that from a defect.
            Err(error) => {
                eprintln!(
                    "skipped: this machine would not open {:?}: {error}",
                    wanted.name
                );
                return;
            }
        };
        assert_eq!(
            opened.playback.as_ref().map(|device| device.id.as_str()),
            Some(wanted.id.as_str()),
            "the stream opened on a device other than the one asked for"
        );
    }
}

// ---------------------------------------------------------------------------
// O consentimento do microfone, no Windows
// ---------------------------------------------------------------------------

/// O que o sistema deixa este processo fazer com o microfone.
///
/// # Por que isto existe, e por que só no Windows
///
/// Porque no Windows **não há a quem pedir**. Um app empacotado (Store/MSIX)
/// tem prompt e API de consentimento; um app de área de trabalho — que é o que
/// este é, e o que o Discord também é — não tem nem um nem outro. O que existe
/// é um interruptor nos Ajustes, ligado de fábrica, e nada acontece quando ele
/// está desligado: a captura simplesmente entrega silêncio.
///
/// Foi assim que uma pessoa passou uma conversa inteira falando sozinha, e a
/// única coisa que a tela dela dizia era `SEM ÁUDIO`. O bloqueio estava em
/// `HKLM`, que é política de máquina e passa por cima de tudo — e nada em
/// lugar nenhum apontava para lá.
///
/// Ler o registro não pede permissão nenhuma e não muda nada. É só parar de
/// deixar a pessoa adivinhando.
///
/// No macOS o caminho é outro e já existe: o TCC pergunta, uma vez, e o
/// `Info.plist` diz por quê. No Linux não há a quem perguntar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentimentoDoMicrofone {
    /// O sistema deixa. Se ainda assim não há som, o problema é outro.
    Permitido,
    /// Desligado para **toda** esta máquina, por política.
    ///
    /// `HKLM` vence o ajuste de quem está usando: quem tentar ligar na própria
    /// conta vai ver o interruptor voltar. Quem conserta é quem administra a
    /// máquina.
    NegadoNaMaquina,
    /// A pessoa desligou o microfone para todos os aplicativos.
    NegadoParaTudo,
    /// O microfone está ligado, e **aplicativos de área de trabalho** não.
    ///
    /// É o interruptor separado, e é o que mais pega: ele fica no fim de uma
    /// página longa, depois da lista de aplicativos da Store, e desligá-lo não
    /// muda nada visível até alguém tentar falar.
    NegadoParaAreaDeTrabalho,
    /// Não deu para ler, ou este sistema não tem esse controle.
    ///
    /// **Não é «permitido»**, e a diferença importa: dizer que está tudo certo
    /// sem ter olhado é a mentira confiante que este enum existe para não
    /// contar.
    NaoSeSabe,
}

/// Lê o que o Windows já decidiu sobre o microfone. Não pergunta nada.
///
/// A ordem é a que o sistema usa, e ela não é óbvia: a política da máquina vem
/// primeiro, e dentro de cada colmeia o interruptor geral vem antes do de
/// aplicativos de área de trabalho. Ler fora de ordem faz um `Allow` de usuário
/// esconder um `Deny` de máquina que é quem manda.
#[must_use]
pub fn consentimento_do_microfone() -> ConsentimentoDoMicrofone {
    #[cfg(windows)]
    {
        windows_consentimento()
    }
    #[cfg(not(windows))]
    {
        // macOS tem TCC, que pergunta e tem caminho próprio; Linux não tem a
        // quem perguntar. Nos dois, esta função não sabe de nada — e diz isso.
        ConsentimentoDoMicrofone::NaoSeSabe
    }
}

#[cfg(windows)]
fn windows_consentimento() -> ConsentimentoDoMicrofone {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    const RAIZ: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

    /// `Deny` de forma exata: qualquer outro valor — inclusive lixo — não é
    /// negativa, e tratá-lo como negativa poria a tela a acusar o sistema por
    /// causa de uma chave escrita à mão.
    ///
    /// `winreg::HKEY` e **não** `winreg::enums::HKEY`: o módulo `enums` carrega
    /// as constantes — `HKEY_LOCAL_MACHINE` e as irmãs, importadas acima — e o
    /// **tipo** delas mora na raiz do crate, reexportado do `windows_sys`. A
    /// confusão compila em qualquer máquina que não seja Windows, porque este
    /// bloco inteiro é `cfg(windows)` e nunca foi visto por um compilador aqui.
    fn negado(colmeia: winreg::HKEY, caminho: &str) -> Option<bool> {
        let raiz = RegKey::predef(colmeia);
        let chave = raiz.open_subkey(caminho).ok()?;
        let valor: String = chave.get_value("Value").ok()?;
        Some(valor.eq_ignore_ascii_case("Deny"))
    }

    let area_de_trabalho = format!(r"{RAIZ}\NonPackaged");

    // A máquina primeiro: `HKLM` passa por cima do que a pessoa escolher.
    if negado(HKEY_LOCAL_MACHINE, RAIZ) == Some(true)
        || negado(HKEY_LOCAL_MACHINE, &area_de_trabalho) == Some(true)
    {
        return ConsentimentoDoMicrofone::NegadoNaMaquina;
    }
    if negado(HKEY_CURRENT_USER, RAIZ) == Some(true) {
        return ConsentimentoDoMicrofone::NegadoParaTudo;
    }
    if negado(HKEY_CURRENT_USER, &area_de_trabalho) == Some(true) {
        return ConsentimentoDoMicrofone::NegadoParaAreaDeTrabalho;
    }

    // Nenhum `Deny` encontrado. Só é `Permitido` se **alguma** chave foi lida:
    // um registro que não abriu não é uma autorização.
    let leu_alguma = negado(HKEY_CURRENT_USER, RAIZ).is_some()
        || negado(HKEY_CURRENT_USER, &area_de_trabalho).is_some()
        || negado(HKEY_LOCAL_MACHINE, RAIZ).is_some();
    if leu_alguma {
        ConsentimentoDoMicrofone::Permitido
    } else {
        ConsentimentoDoMicrofone::NaoSeSabe
    }
}

#[cfg(test)]
mod taxa_do_aparelho {
    use super::{escolher_taxa, SAMPLE_RATE_HZ};
    use cpal::{
        SampleFormat, SupportedBufferSize, SupportedStreamConfig, SupportedStreamConfigRange,
    };

    const BLOCO: SupportedBufferSize = SupportedBufferSize::Range { min: 64, max: 4096 };

    fn padrao(canais: u16, taxa: u32, formato: SampleFormat) -> SupportedStreamConfig {
        SupportedStreamConfig::new(canais, taxa, BLOCO, formato)
    }

    fn faixa(
        canais: u16,
        minima: u32,
        maxima: u32,
        formato: SampleFormat,
    ) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(canais, minima, maxima, BLOCO, formato)
    }

    /// O caso comum, e a razão de esta função existir.
    ///
    /// Um microfone cujo padrão do sistema é 44,1 kHz — a taxa do CD, escolhida
    /// pensando em música — e que aceita 48 kHz sem reclamar. Aceitar o padrão
    /// punha um reamostrador no caminho para uma conversão que o aparelho faz
    /// de graça.
    #[test]
    fn um_aparelho_que_aceita_a_taxa_do_projeto_recebe_o_pedido() {
        let escolhida = escolher_taxa(
            &padrao(1, 44_100, SampleFormat::F32),
            vec![faixa(1, 44_100, 48_000, SampleFormat::F32)],
        );
        assert_eq!(
            escolhida.map(|config| config.sample_rate()),
            Some(SAMPLE_RATE_HZ)
        );
    }

    /// O fone Bluetooth em HFP, que é o que produz «abafado».
    ///
    /// Ele não oferece 48 kHz: oferece 16 kHz e mais nada. Não há o que pedir, e
    /// inventar um pedido fora da faixa faria `with_sample_rate` entrar em
    /// pânico. A resposta certa é «nenhuma serve», e quem chama fica com o
    /// padrão de verdade — que é o que permite dizer à pessoa por quê.
    #[test]
    fn um_aparelho_que_so_oferece_taxa_baixa_nao_e_forcado() {
        let escolhida = escolher_taxa(
            &padrao(1, 16_000, SampleFormat::F32),
            vec![faixa(1, 8_000, 16_000, SampleFormat::F32)],
        );
        assert!(
            escolhida.is_none(),
            "pediu-se ao aparelho uma taxa que ele não oferece"
        );
    }

    /// A taxa é a única coisa que se troca.
    ///
    /// Uma faixa que chega a 48 kHz com outro formato, ou com outra contagem de
    /// canais, resolveria a taxa e mudaria duas coisas que ninguém pediu. O
    /// caminho de conversão de formato e a mistura de canais vivem em
    /// `crate::rt` e são escolhidos lá.
    #[test]
    fn nem_formato_nem_canal_sao_trocados_de_carona() {
        let alvo = padrao(1, 44_100, SampleFormat::F32);
        assert!(
            escolher_taxa(&alvo, vec![faixa(1, 48_000, 48_000, SampleFormat::I16)]).is_none(),
            "trocou o formato do aparelho para conseguir a taxa"
        );
        assert!(
            escolher_taxa(&alvo, vec![faixa(2, 48_000, 48_000, SampleFormat::F32)]).is_none(),
            "trocou a contagem de canais para conseguir a taxa"
        );
    }

    /// Entre várias, serve a primeira que couber — e nenhuma tem de caber.
    #[test]
    fn a_lista_e_varrida_ate_achar_uma_que_sirva() {
        let escolhida = escolher_taxa(
            &padrao(2, 44_100, SampleFormat::F32),
            vec![
                faixa(2, 8_000, 8_000, SampleFormat::F32),
                faixa(2, 44_100, 44_100, SampleFormat::F32),
                faixa(2, 32_000, 96_000, SampleFormat::F32),
            ],
        );
        assert_eq!(
            escolhida.map(|config| config.sample_rate()),
            Some(SAMPLE_RATE_HZ),
            "a faixa que contém a taxa do projeto estava na lista e não foi achada"
        );
    }
}
