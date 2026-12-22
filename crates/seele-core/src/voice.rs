//! The voice path, as one thing a shell can hold.
//!
//! `specs/01-arquitetura.md` puts all session, protocol and audio logic in this
//! crate, and ADR 0002 keeps the shells from depending on `seele-audio` at all.
//! Those two together mean the capture → encode → send → receive → jitter →
//! decode → mix → play loop cannot live in the interface, however convenient
//! that would be. The M2 spike put it in the client binary because a spike is
//! allowed to; this is the version that survives.
//!
//! What a shell gets is a handle with verbs from the product's own vocabulary —
//! mudo, Isolamento total, push-to-talk — and a telemetry snapshot. What
//! it does not get is a sample, a sequence number, or an opinion about Opus.
//!
//! # Why its own thread
//!
//! `cpal`'s streams are not `Send` on every backend, so the pipeline cannot be
//! a `tokio::spawn`ed task on the interface's runtime. It gets a dedicated
//! thread with a current-thread runtime instead. That is not a workaround: the
//! real-time path should not be sharing a scheduler with a terminal redraw.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Result;
use seele_audio::codec::{tem_lbrr, VoiceDecoder, VoiceEncoder, DEFAULT_BITRATE_BPS};
use seele_audio::device::{self, AudioIo};
use seele_audio::drift::DriftTracker;
use seele_audio::fala::Fala;
use seele_audio::fontes::TabelaDeFontes;
use seele_audio::gate::{GateConfig, GateMode, VoiceGate};
use seele_audio::jitter::{Decision, JitterBuffer, JitterConfig};
use seele_audio::mixer::Mixer;
use seele_audio::pacing::RingPacer;
use seele_audio::playout::PlayoutClock;
use seele_audio::relogio::{carimbo_do_quadro, RelogioDeMidia};
use seele_audio::resample::RateConverter;
use seele_audio::sobressaltos::Sobressaltos;
use seele_audio::supervisor::{AvisoDeAparelho, CicloDoAparelho, DeviceState, Reabertura};
use seele_audio::telemetry::{
    AudioTelemetry, CabecalhosRecusados, FalhaLocal, LocalTelemetry, SourceTelemetry,
};
use seele_audio::{FRAME_MS, FRAME_SAMPLES, SAMPLE_RATE_HZ};
use seele_proto::ids::{ScreenId, Ssrc};
use seele_proto::MediaHeader;

use crate::client::MediaChannel;

/// Ring size between the device callbacks and the pipeline.
///
/// Absorbs scheduling jitter only. Not the jitter buffer.
const RING_MS: u32 = 100;

/// How often the telemetry snapshot is refreshed.
///
/// The interface redraws far more often than this, and reassembling metrics on
/// every frame would burn the real-time thread on something nobody can read at
/// that rate.
const TELEMETRY_EVERY: Duration = Duration::from_millis(250);

/// Sem quadro do microfone por este tempo, esta pessoa não está falando: o
/// aparelho saiu no meio da frase, e o portão ficou como estava.
const SEM_MICROFONE: Duration = Duration::from_millis(250);

/// How the microphone decides to open. `specs/03-audio.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceMode {
    /// A key is held. Never false-triggers.
    ///
    /// It was the default for everybody up to 1.1.0, and it still is three
    /// things: what an installation that already existed keeps
    /// ([`VoiceMode::DE_QUEM_JA_USAVA`]), what an unknown byte reads as, and
    /// what a voice is born with before anybody dresses it. All three for the
    /// same reason — it is the one mode that cannot put a microphone on the
    /// air by itself.
    PushToTalk,
    /// The level decides, with hysteresis and hangover.
    VoiceActivated,
    /// Always open.
    ///
    /// What a person who arrives gets ([`VoiceMode::DE_QUEM_CHEGA`]): no key
    /// to learn and no threshold to cross before being heard. It was «a
    /// recording setup, never a default» up to 1.1.0; the owner made it the
    /// newcomer's default on 13/11/2026, knowing it puts the whole room on
    /// the air.
    Open,
}

impl VoiceMode {
    /// O modo de quem chega: instalação nova, e a pessoa ainda não escolheu.
    ///
    /// Decisão do dono em 13/11/2026: «o padrão agora para novos usuários,
    /// quando eles forem usar pela primeira vez, é o microfone aberto, não
    /// usando o botão». A primeira leitura foi a ativação por voz, porque o
    /// sempre aberto transmite o ambiente inteiro o tempo todo; perguntado, o
    /// dono respondeu no mesmo dia: «sempre aberto». A redução de ruído
    /// continua ligada por padrão, e a tela diz a quem chega que o microfone
    /// está aberto e onde se troca.
    ///
    /// **Só vale onde está escrito que a instalação é nova** — ver
    /// `Preferences::assentar_o_padrao_do_microfone`. Um microfone que passa a
    /// abrir sozinho na máquina de quem sempre segurou a tecla é o defeito que
    /// esta separação existe para não ter.
    pub const DE_QUEM_CHEGA: Self = Self::Open;

    /// O modo de quem já usava o SEELE quando o padrão mudou e nunca escolheu:
    /// o de antes. É também o de uma instalação que ninguém assentou.
    pub const DE_QUEM_JA_USAVA: Self = Self::PushToTalk;

    fn to_gate(self) -> GateMode {
        match self {
            Self::PushToTalk => GateMode::PushToTalk,
            Self::VoiceActivated => GateMode::VoiceActivated,
            Self::Open => GateMode::Open,
        }
    }

    fn from_byte(byte: u8) -> Self {
        match byte {
            1 => Self::VoiceActivated,
            2 => Self::Open,
            _ => Self::PushToTalk,
        }
    }

    fn as_byte(self) -> u8 {
        match self {
            Self::PushToTalk => 0,
            Self::VoiceActivated => 1,
            Self::Open => 2,
        }
    }

    /// How this mode is written down in `preferences`.
    ///
    /// Words rather than the byte [`VoiceMode::as_byte`] uses, because that
    /// file is meant to be read and edited by hand — the module says so — and
    /// `voice_mode <TAB> 1` tells nobody anything. The two spellings coexist
    /// for two different readers: a machine word for the audio thread, a word
    /// for the person.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PushToTalk => "push_to_talk",
            Self::VoiceActivated => "voice_activated",
            Self::Open => "open",
        }
    }

    /// The mode a written-down name refers to, or `None` if it names none.
    ///
    /// `from_name` e não `from_str`: o segundo é o nome do método do traço
    /// `FromStr` da biblioteca padrão, e um método inerente com o mesmo nome é
    /// resolvido por regra de escopo — quem importar o traço passa a chamar
    /// outra coisa sem mudar uma linha. O `clippy` recusa, e está certo.
    ///
    /// `None` and not a default: a value this build does not know is a value a
    /// newer build wrote, and quietly turning it into push-to-talk would be
    /// this build overwriting a choice it merely failed to understand.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "push_to_talk" => Some(Self::PushToTalk),
            "voice_activated" => Some(Self::VoiceActivated),
            "open" => Some(Self::Open),
            _ => None,
        }
    }
}

/// What the person has set, read by the audio thread every frame.
///
/// Atomics rather than a lock: this is read from the thread that must not
/// block, and every field is one machine word.
#[derive(Debug)]
struct Controls {
    muted: AtomicBool,
    total_isolation: AtomicBool,
    key_held: AtomicBool,
    mode: AtomicU8,
    bitrate: AtomicU32,
    speaking: AtomicBool,
    /// De cada pessoa cuja voz chega aqui, pelo `ssrc`, se há fala nela agora.
    /// Ver [`Voice::quem_fala`].
    quem_fala: Mutex<BTreeMap<u32, bool>>,
    stop: AtomicBool,
    /// Onde o relógio de mídia desta pessoa está.
    ///
    /// # Por que ele mora fora do laço
    ///
    /// Porque trocar de microfone abre um caminho de voz **novo** sobre o
    /// **mesmo** `ssrc` — o servidor recusa qualquer outro (G2) —, e um laço
    /// novo começava a contar do zero. Do outro lado, o buffer de jitter daquele
    /// `ssrc` já tocou até um carimbo alto e descarta como atrasado tudo o que
    /// venha antes dele. O efeito é exato e é cruel: a pessoa troca de microfone
    /// e a sala inteira para de ouvi-la, sem erro nenhum em lugar nenhum —
    /// ela está falando, o medidor dela mexe, os quadros saem, e são jogados
    /// fora na chegada.
    ///
    /// Guardado aqui, `Voice::carry_over` o leva para o caminho novo junto com
    /// o mudo e os ganhos, e o relógio segue de onde parou.
    ///
    /// `AtomicU32` para os dois porque não há `AtomicU16` garantido em todo
    /// alvo; o de sequência é lido de volta como `u16`.
    relogio_seq: AtomicU32,
    /// O carimbo de tempo, em amostras. Ver [`Self::relogio_seq`].
    relogio_carimbo: AtomicU32,
    /// Os pacotes de som da tela que se está assistindo, esperando a mistura.
    ///
    /// **Uma fila e não um canal**, porque quem escreve é uma tarefa `async` e
    /// quem lê é a thread de áudio: os dois já dividem este `Arc`, e um canal
    /// seria uma segunda ponte para o mesmo par.
    ///
    /// Com teto e jogando fora o **mais velho**, pela razão do módulo `laco`:
    /// quem está atrasado meio segundo já perdeu a sincronia com a imagem, e
    /// insistir nele afasta o som cada vez mais.
    som_da_tela: Mutex<std::collections::VecDeque<Vec<u8>>>,
    /// De qual transmissão são os pacotes que estão na fila acima.
    ///
    /// # Por que a fila precisa saber de quem ela é
    ///
    /// Porque ela não sabia, e qualquer `TelaFechou` a limpava — inclusive o de
    /// uma transmissão que esta pessoa **não** estava ouvindo. Com duas pessoas
    /// compartilhando, alguém parando de transmitir calava o som da outra. R17 da
    /// revisão da v15.
    ///
    /// E porque a troca de tela precisa ser limpa: os pacotes da anterior que
    /// ainda estão na fila são som de uma imagem que já saiu da frente, e tocá-los
    /// faria a troca soar como sobreposição.
    ///
    /// Zero quer dizer «nenhuma»: `ScreenId` é atribuído pelo servidor e começa
    /// em 1 — ver `voice_room::proxima_tela`.
    tela_do_som: AtomicU32,
    /// O volume do som da transmissão, separado do das pessoas.
    ///
    /// # Por que ele existe
    ///
    /// Porque não havia como silenciar o conteúdo compartilhado preservando a
    /// conversa: o isolamento total cala a mistura inteira, e ganho por
    /// interlocutor não alcança uma tela — uma tela não é um falante. Quem
    /// assistia a um vídeo e queria ouvir as pessoas não tinha o que fazer. R17.
    ///
    /// Guardado em milésimos num átomo, e não em `f32`, pela razão de
    /// [`Self::relogio_seq`]: não há átomo de `f32`, e um cadeado por volta do laço
    /// de áudio seria contenção por nada. `1000` é o volume de origem.
    volume_da_tela: AtomicU32,
    /// Se o som da transmissão está calado, sem mexer no volume dele.
    ///
    /// Separado do volume de propósito, como o mudo do microfone é separado do
    /// ganho: calar e voltar tem de devolver o volume que a pessoa escolheu, e não
    /// zero — um mudo que zerasse o volume seria um mudo que apaga a escolha.
    tela_calada: AtomicBool,
    /// Quanto da supressão de ruído do microfone é aplicado. F02.
    ///
    /// Milésimos num átomo, pela razão de [`Self::relogio_seq`]. Zero desliga, e
    /// desligado o sinal não passa pela FFT — ver `seele_audio::supressao`.
    ///
    /// O padrão é [`SUPRESSAO_PADRAO`]: ligada. É o que faz a sensibilidade de F01
    /// caber, e é o pedido de F02 — quem não quiser desliga, e a escolha fica
    /// gravada.
    supressao: AtomicU32,
    /// A sensibilidade de abertura da ativação por voz, em milésimos de dBFS. F01.
    ///
    /// **Negativa**, então `i32` e não `u32`: dBFS é relativa ao máximo, e tudo
    /// abaixo do máximo é negativo. Milésimos porque a interface oferece meio
    /// decibel de passo.
    ///
    /// Zero quer dizer «o padrão», que depende de a supressão estar ligada — ver
    /// [`configuracao_do_portao`]. Não é «0 dBFS», que seria um portão que nunca
    /// abre: zero é o valor de um átomo que ninguém escreveu, e tratá-lo como
    /// escolha faria toda sessão nova começar surda.
    abertura_dbfs_milesimos: std::sync::atomic::AtomicI32,
    /// Quadros que a Voice produziu e o transporte recusou.
    ///
    /// Terceira categoria, e ela faltava. `Telemetry` já distingue perda de
    /// rede (`loss_fraction`, que vem do servidor) de falha da máquina
    /// (`local_fault`, captura ou reprodução engasgando) porque «as duas soam
    /// idênticas ao ouvinte e têm consertos opostos». Isto é a que restava: o
    /// quadro foi codificado, estava pronto, e **nunca saiu desta máquina**.
    ///
    /// Era descartado com `let _ =`. Soava exatamente como perda de rede e não
    /// deixava rastro nenhum — nem log, nem contador —, então a pergunta «é a
    /// rede ou é daqui?» não tinha como ser respondida por ninguém.
    ///
    /// # O que este contador **não** é
    ///
    /// Ele nasceu apostando que a causa do picote era o datagrama não caber no
    /// caminho — o texto viaja em fluxo e se adapta sozinho, a voz viaja em
    /// datagrama e um que não cabe é recusado inteiro. A aposta estava errada, e
    /// `seele_audio::codec` a mata com número em vez de argumento: um quadro no
    /// teto do bitrate são 272 bytes, e a RFC 9000 §14.1 exige que todo caminho
    /// entregue 1200 — um que não entregasse nunca teria deixado o QUIC apertar
    /// a mão, e não haveria texto atravessando para comparar.
    ///
    /// O contador fica porque a pergunta que ele responde continua valendo e não
    /// tinha resposta: *este áudio sumiu antes de sair daqui?* Só a hipótese que
    /// motivou o contador morreu, e não o contador.
    recusados: std::sync::atomic::AtomicU64,
    /// Amostras que a mistura produziu e o anel do dispositivo não aceitou.
    ///
    /// A gêmea de [`Controls::recusados`], do outro lado do laço: aquela conta
    /// o que não saiu da máquina, esta conta o que não chegou ao alto-falante.
    /// Também estava sendo descartada com `let _ =`, e também soa exatamente
    /// como perda de rede para quem está ouvindo.
    ///
    /// Conta **amostras**, não quadros: o anel é de amostras e é aí que a
    /// recusa acontece. Dividir por 48 dá milissegundos de áudio perdidos.
    anel_cheio: std::sync::atomic::AtomicU64,
    /// Per-talker volume. Read once per 20 ms frame, so a lock is affordable
    /// here in a way it would not be inside a device callback.
    gains: Mutex<HashMap<u32, f32>>,
}

/// One microphone the machine is offering.
///
/// Its own type rather than a re-export of `seele_audio::device::CaptureDevice`
/// for the same reason [`DeviceRates`] is its own type: ADR 0002 keeps
/// `seele-ffi` from naming `seele-audio` at all, and a
/// re-export would make them name it through this crate's front door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureDevice {
    /// The stable handle a preference is written down as. Never shown to a
    /// person — see `seele_audio::device::CaptureDevice` for why it is not the
    /// name.
    pub id: String,
    /// What the machine calls it, for a person to read.
    pub name: String,
    /// Whether this is the one a session with no preference would take.
    pub default: bool,
}

/// Every microphone the machine will describe, right now.
///
/// Answerable with no session: picking a microphone is a thing a person does
/// before connecting as often as during, and making the list depend on a live
/// [`Voice`] would put the control behind the door it is meant to open.
///
/// An empty list means the host would not enumerate, **not** that there is no
/// microphone — the default device still opens when enumeration fails. An
/// interface must not read this as "no audio"; [`crate::Voice::start`] failing
/// is what means that.
#[must_use]
pub fn capture_devices() -> Vec<CaptureDevice> {
    device::capture_devices()
        .into_iter()
        .map(into_core)
        .collect()
}

/// One place the machine will play sound.
///
/// The twin of [`CaptureDevice`], and its own type for the same reason that one
/// is: an input id and an output id are both strings, and only the type stops
/// one being handed to the wrong half of [`Voice::start_on`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackDevice {
    /// The stable handle a preference is written down as. Never shown.
    pub id: String,
    /// What the machine calls it, for a person to read.
    pub name: String,
    /// Whether this is the one a session with no preference would take.
    pub default: bool,
}

/// Every output the machine will describe, right now.
///
/// The twin of [`capture_devices`], answerable with no session for the same
/// reason, and with the same reading of an empty list: the machine would not
/// enumerate, **not** that there is nowhere to play.
#[must_use]
pub fn playback_devices() -> Vec<PlaybackDevice> {
    device::playback_devices()
        .into_iter()
        .map(playback_into_core)
        .collect()
}

/// The audio layer's device, as this crate's own.
fn into_core(found: device::CaptureDevice) -> CaptureDevice {
    CaptureDevice {
        id: found.id,
        name: found.name,
        default: found.default,
    }
}

/// The same, for the other side of the pair.
fn playback_into_core(found: device::PlaybackDevice) -> PlaybackDevice {
    PlaybackDevice {
        id: found.id,
        name: found.name,
        default: found.default,
    }
}

/// Em que pé está o aparelho de áudio desta sessão.
///
/// Tipo próprio e não um reexport de `seele_audio::supervisor::DeviceState`
/// pela mesma razão que [`CaptureDevice`] é próprio: o ADR 0002 impede a casca
/// de nomear `seele-audio`.
///
/// # Por que a interface precisa disto
///
/// Porque até aqui ela não era avisada. Quando o aparelho sumia, o único sinal
/// era o contador de erros crescendo, que a telemetria transformava num
/// `local_fault` — um aviso que diz «a máquina, não a rede» e **apaga sozinho**
/// quando o contador para de crescer. Quem tirou o fone lia «falha local» por
/// alguns segundos e depois tinha silêncio limpo, sem nada na tela. Isto é a
/// frase que faltava: o aparelho mudou, está mudando, ou foi-se.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstadoDoAparelho {
    /// Há som entrando e saindo pelo aparelho que a sessão diz usar.
    #[default]
    Funcionando,
    /// O aparelho caiu ou o sistema o trocou, e a reabertura está em curso.
    Trocando,
    /// Todas as tentativas falharam: não há áudio agora. A sessão continua
    /// olhando devagar, e um aparelho que reapareça volta a tocar sozinho — a
    /// pessoa também pode escolher um na tela e não esperar.
    Perdido,
}

impl From<DeviceState> for EstadoDoAparelho {
    fn from(estado: DeviceState) -> Self {
        match estado {
            DeviceState::Running => Self::Funcionando,
            DeviceState::Recovering { .. } => Self::Trocando,
            DeviceState::Lost => Self::Perdido,
        }
    }
}

/// Os aparelhos que esta sessão está usando **agora**.
///
/// Lido pela casca a cada quadro de telemetria. Escrito pelo laço de áudio,
/// que é o único lugar onde um aparelho pode ser aberto — ver o cabeçalho de
/// [`Voice::start_on`] sobre `cpal` e `Send`.
///
/// [`Self::reaberturas`] é o que permite à interface dizer «o aparelho mudou»
/// em vez de só desenhar um nome diferente sem explicação: ele cresce uma vez
/// por reabertura conseguida.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EstadoDoAudio {
    /// O microfone que está aberto de verdade.
    pub capture: Option<CaptureDevice>,
    /// Onde o som está saindo de verdade.
    pub playback: Option<PlaybackDevice>,
    /// Em que pé está o aparelho.
    pub estado: EstadoDoAparelho,
    /// Quantas vezes o laço reabriu num aparelho, desde que esta voz começou.
    pub reaberturas: u64,
    /// A que taxas o aparelho **de agora** roda.
    ///
    /// Aqui e não num campo parado dentro de [`Voice`] porque elas mudam junto
    /// com o aparelho: um fone de 44,1 kHz que entra no lugar de uma placa de
    /// 48 kHz muda as duas, e quem guardasse as da primeira abertura passaria a
    /// responder um número que já não é de ninguém.
    pub taxas: DeviceRates,
}

impl EstadoDoAudio {
    /// Anota o que uma reabertura entregou.
    ///
    /// Uma função e não três atribuições espalhadas porque é ela que o teste de
    /// conformidade da troca exercita: o que o laço escreve no painel e o que o
    /// teste confere têm de ser o mesmo código, ou o teste prova o teste.
    pub fn reaberto(&mut self, aberto: &impl AparelhosAbertos, ciclo: &CicloDoAparelho) {
        self.capture = aberto.microfone();
        self.playback = aberto.saida();
        self.taxas = aberto.taxas();
        self.estado = ciclo.estado().into();
        self.reaberturas = ciclo.reaberturas();
    }

    /// Anota o andamento quando ainda não há aparelho novo.
    ///
    /// Separada de [`Self::reaberto`] porque aqui os nomes **não** mudam: o que
    /// muda é o estado. Escrever o aparelho velho como se fosse novo seria a
    /// interface afirmando que há som saindo dele.
    pub fn andamento(&mut self, ciclo: &CicloDoAparelho) {
        self.estado = ciclo.estado().into();
    }

    /// O aparelho abriu e mesmo assim não há laço possível com ele.
    ///
    /// Acontece quando o reamostrador recusa as taxas do que abriu. É raro, e
    /// era o único caminho em que o laço encerrava **depois** de o painel já
    /// ter sido escrito como «funcionando» com o nome do aparelho novo: a
    /// pessoa ficava sem som nenhum lendo normalidade na tela. Aqui o nome fica
    /// (foi ele mesmo que abriu), e o estado diz a verdade.
    pub fn sem_laco_possivel(&mut self) {
        self.estado = EstadoDoAparelho::Perdido;
    }
}

/// O que um aparelho recém-aberto sabe dizer sobre si.
///
/// Traço e não campo porque é o que permite ao teste de conformidade abrir um
/// aparelho de mentira e passar pela **mesma** orquestração que roda em
/// produção. `cpal` não abre nada numa máquina sem placa de som, e essa é a
/// única parte que um teste não alcança; tudo o que decide *quando* reabrir,
/// *o que* anotar e *o que a interface vê* fica deste lado do traço.
pub trait AparelhosAbertos {
    /// O microfone que abriu, quando o sistema o descreve.
    fn microfone(&self) -> Option<CaptureDevice>;
    /// A saída que abriu, quando o sistema a descreve.
    fn saida(&self) -> Option<PlaybackDevice>;
    /// A que taxas ele abriu, que é o que dimensiona o laço inteiro.
    fn taxas(&self) -> DeviceRates;

    /// Quantos quadros cabem no anel de saída que ele abriu.
    ///
    /// Aqui e não como número solto porque é dele que sai a reserva que o
    /// compasso segura: um aparelho com anel menor pede outra reserva, e
    /// reaproveitar a do anterior é o anel encostando no fundo para sempre.
    fn capacidade_de_saida(&self) -> usize;
}

impl AparelhosAbertos for AudioIo {
    fn microfone(&self) -> Option<CaptureDevice> {
        self.capture.clone().map(into_core)
    }

    fn saida(&self) -> Option<PlaybackDevice> {
        self.playback.clone().map(playback_into_core)
    }

    fn taxas(&self) -> DeviceRates {
        DeviceRates {
            capture_hz: self.capture_rate_hz,
            playback_hz: self.playback_rate_hz,
        }
    }

    fn capacidade_de_saida(&self) -> usize {
        self.to_device.buffer().capacity()
    }
}

/// O ciclo do aparelho mais o painel que a interface lê.
///
/// # Por que isto não mora dentro do laço
///
/// Porque o laço não é testável: ele tem `cpal` de um lado e um socket QUIC do
/// outro. Esta peça é a decisão inteira — ler o aviso, mandar reabrir, anotar o
/// que abriu, contar a troca para a interface — e ela roda igual com um
/// aparelho de verdade e com um de mentira. É o que faz a troca de aparelho ter
/// finalmente um teste de **comportamento**, e não um teste que lê o próprio
/// código-fonte à procura de uma palavra.
#[derive(Debug)]
pub struct Acompanhamento {
    ciclo: CicloDoAparelho,
    /// O último estado que o painel já viu, para não travar o cadeado à toa.
    anotado: DeviceState,
}

impl Default for Acompanhamento {
    fn default() -> Self {
        Self::novo()
    }
}

/// O painel, mesmo que o cadeado esteja envenenado.
///
/// Um pânico noutra thread envenena o cadeado para sempre. Com `if let Ok`, o
/// preço disso seria a interface congelar no último estado que ela viu — sem
/// dizer nada — enquanto o aparelho troca ou some. É exatamente «o produto sabe
/// e não conta», e aqui não há dado a proteger: o painel é um punhado de campos
/// que cada escrita substitui inteiros, não uma estrutura pela metade.
fn painel_mesmo_envenenado(painel: &Mutex<EstadoDoAudio>) -> MutexGuard<'_, EstadoDoAudio> {
    painel.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Acompanhamento {
    /// Um acompanhamento para uma sessão cujo aparelho está funcionando.
    #[must_use]
    pub fn novo() -> Self {
        Self {
            ciclo: CicloDoAparelho::novo(),
            anotado: DeviceState::Running,
        }
    }

    /// Em que pé está o aparelho.
    #[must_use]
    pub fn estado(&self) -> EstadoDoAparelho {
        self.ciclo.estado().into()
    }

    /// Uma volta do laço: decide, reabre quando for a hora, e conta à interface.
    ///
    /// Devolve o aparelho novo **só** quando um abriu; o chamador troca o que
    /// tem pelo que voltar aqui. `None` é o caso comum e não é falha.
    pub fn passo<R>(
        &mut self,
        aviso: AvisoDeAparelho,
        agora_ms: f64,
        abridor: &mut R,
        painel: &Mutex<EstadoDoAudio>,
    ) -> Option<R::Aberto>
    where
        R: Reabertura,
        R::Aberto: AparelhosAbertos,
    {
        if let Some(aberto) = self.ciclo.passo(aviso, agora_ms, abridor) {
            painel_mesmo_envenenado(painel).reaberto(&aberto, &self.ciclo);
            self.anotado = self.ciclo.estado();
            return Some(aberto);
        }

        if self.ciclo.estado() != self.anotado {
            // A interface é avisada **enquanto** a troca acontece, e não só
            // quando ela termina: `specs/03-audio.md` pede «tell the
            // interface», e o que ela via até aqui era um aviso de falha local
            // que apagava sozinho quando o contador parava de crescer.
            self.anotado = self.ciclo.estado();
            painel_mesmo_envenenado(painel).andamento(&self.ciclo);
        }
        None
    }
}

/// Which devices to open, as ids.
///
/// One value rather than two arguments, because the two are the same type: a
/// call that swapped them would compile and then ask the speakers to record.
/// `Default` is the machine's own choice on both sides, which is what every
/// session took before there was a screen to choose on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceChoice {
    /// Which microphone, as a [`CaptureDevice::id`].
    pub capture: Option<String>,
    /// Where the sound comes out, as a [`PlaybackDevice::id`].
    pub playback: Option<String>,
}

impl DeviceChoice {
    /// The same choice, as the audio layer asks for it.
    pub(crate) fn wanted(&self) -> device::Wanted<'_> {
        device::Wanted {
            capture: self.capture.as_deref(),
            playback: self.playback.as_deref(),
        }
    }

    /// The same choice with one side given up, or `None` when there is nothing
    /// left to give up on that side.
    ///
    /// `None` is what ends the ladder in [`open_preferring`]: a side already on
    /// the machine's default that still will not open is not a stale
    /// preference, it is no audio, and retrying the same thing forever is the
    /// one behaviour worse than saying so.
    fn without(&self, side: device::Side) -> Option<Self> {
        let mut fallen_back = self.clone();
        let given_up = match side {
            device::Side::Input => fallen_back.capture.take(),
            device::Side::Output => fallen_back.playback.take(),
        };
        given_up.map(|_| fallen_back)
    }
}

/// What the devices turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceRates {
    /// Native capture rate. Not necessarily 48 kHz — gap G7.
    pub capture_hz: u32,
    /// Native playback rate.
    pub playback_hz: u32,
}

/// Opens `chosen`, giving up the preference each failure blames, one at a time.
///
/// The rule this encodes, and the reason it is one function rather than a
/// link_state each shell repeats: **a preference written down yesterday never
/// stops somebody entering today**. A device moves, gets unplugged, or belongs
/// to a machine the settings file was copied from, and none of those may cost a
/// person the session.
///
/// It gives up the blamed side only. Giving up both would mean a headset left in
/// another room silently discarding a microphone choice that was working, and
/// the person would have two things to fix instead of none.
///
/// Terminates because each round either returns or empties one of the two
/// preferences, and a side with nothing left to give up returns the failure.
fn open_preferring(chosen: &DeviceChoice) -> Result<AudioIo, device::DeviceError> {
    let mut asking = chosen.clone();
    loop {
        let failure = match device::open(asking.wanted(), RING_MS) {
            Ok(io) => return Ok(io),
            Err(failure) => failure,
        };
        let Some(less) = asking.without(failure.side()) else {
            // Already on the machine's own device for the side that failed.
            // Nothing here is stale, and there is nothing left to try.
            return Err(failure);
        };
        tracing::warn!(
            %failure,
            "the chosen device is not available; falling back to the machine's own"
        );
        asking = less;
    }
}

/// Uma escolha nova é estrita só do lado que a pessoa está trocando.
/// A preferência antiga do outro lado pode ter sumido desde a abertura: ela
/// recua ao padrão, como na reconexão, sem impedir a escolha nova.
fn abrir_para_troca<T>(
    chosen: &DeviceChoice,
    trocando: device::Side,
    mut abrir: impl FnMut(&DeviceChoice) -> Result<T, device::DeviceError>,
) -> Result<T, device::DeviceError> {
    match abrir(chosen) {
        Ok(io) => Ok(io),
        Err(falha) => {
            if falha.side() == trocando {
                return Err(falha);
            }
            let Some(alternativa) = chosen.without(falha.side()) else {
                return Err(falha);
            };
            tracing::warn!(%falha, "o aparelho do outro lado sumiu; a troca usa o padrão daquele lado");
            abrir(&alternativa)
        }
    }
}

/// A running voice path.
///
/// Dropping it stops the audio.
/// O `ssrc` que o som da tela usa na mistura.
///
/// Reservado, e alto de propósito: o `Ssrc` de uma pessoa é dado pelo servidor,
/// que nunca entrega este. Um número fixo é o que permite dar ao som da tela um
/// ganho próprio no dia em que alguém quiser um, sem inventar um segundo
/// caminho de mistura.
pub const SSRC_DA_TELA: u32 = u32::MAX;

/// O volume de origem do som da transmissão, em milésimos.
///
/// Mil e não zero: quem começa a assistir ouve o que está sendo compartilhado. Um
/// padrão calado faria o produto entregar vídeo mudo e esperar que a pessoa
/// descobrisse sozinha onde o som estava.
const VOLUME_DE_ORIGEM: u32 = 1_000;

/// Quanto da supressão de ruído é aplicado por padrão, em milésimos.
///
/// Mil: ligada, inteira. F02 pede o controle com opção de desligar, e não pede o
/// padrão desligado — um filtro que só funciona depois de alguém achar o
/// interruptor é um filtro que quase ninguém tem.
///
/// E ligada é o que faz a sensibilidade de F01 caber: o padrão de −60 dBFS só é
/// defensável com o piso da sala removido. Ver
/// `seele_audio::gate::ABERTURA_COM_SUPRESSAO_DBFS`.
const SUPRESSAO_PADRAO: u32 = 1_000;

/// A configuração do portão que os controles de agora descrevem. F01.
///
/// A régua mora em [`GateConfig::dos_controles`], no `seele-voz`, e não aqui: o
/// teste do microfone e a voz do navegador usam a mesma. O doc dela diz por que
/// o padrão depende da supressão e por que uma escolha fica fixa.
fn configuracao_do_portao(controls: &Controls) -> GateConfig {
    GateConfig::dos_controles(
        controls.abertura_dbfs_milesimos.load(Ordering::Relaxed),
        controls.supressao.load(Ordering::Relaxed) > 0,
    )
}

/// Põe um pacote de som de tela na fila, trocando de tela se for outra. R17.
///
/// **Função livre sobre os controles**, e não um corpo de método, para ser
/// exercitável sem placa de som: abrir uma `Voice` pede um dispositivo de áudio, e
/// o que este código decide — de quem é a fila — não tem nada a ver com hardware.
/// Ver `o_som_de_uma_tela_nao_e_limpo_por_outra`.
fn enfileirar_som_da_tela(controls: &Controls, tela: ScreenId, pacote: Vec<u8>) {
    /// Meio segundo a 20 ms por pacote.
    const TETO: usize = 25;

    let mut fila = controls
        .som_da_tela
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner());
    // **Trocou de transmissão: a fila da anterior vai fora.** Os pacotes que
    // sobraram são som de uma imagem que já não está na frente de ninguém, e
    // tocá-los faria a troca soar como sobreposição.
    let anterior = controls.tela_do_som.swap(tela.0, Ordering::Relaxed);
    if anterior != tela.0 {
        fila.clear();
    }
    while fila.len() >= TETO {
        fila.pop_front();
    }
    fila.push_back(pacote);
}

/// Esquece o som **daquela** transmissão, se é dela que a fila é. R17.
///
/// Devolve se havia o que esquecer. Função livre pela razão de
/// [`enfileirar_som_da_tela`].
fn esquecer_o_som_de(controls: &Controls, tela: ScreenId) -> bool {
    if controls.tela_do_som.load(Ordering::Relaxed) != tela.0 {
        return false;
    }
    controls.tela_do_som.store(0, Ordering::Relaxed);
    controls
        .som_da_tela
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner())
        .clear();
    true
}

/// Quanto da supressão os controles de agora pedem, de zero a um. F02.
fn forca_da_supressao(controls: &Controls) -> f32 {
    #[allow(
        clippy::cast_precision_loss,
        reason = "mil milésimos cabem exatos num f32"
    )]
    let forca = controls.supressao.load(Ordering::Relaxed) as f32 / 1000.0;
    forca
}

/// A running voice path.
///
/// Dropping it stops the audio.
#[derive(Debug)]
pub struct Voice {
    controls: Arc<Controls>,
    telemetry: Arc<Mutex<AudioTelemetry>>,
    /// Os aparelhos abertos de verdade, e em que pé eles estão.
    ///
    /// Read off the device rather than remembered from the request, so that a
    /// path started with no preference can still say which microphone it got.
    ///
    /// **Compartilhado com a thread do laço**, e era um par de campos fixos.
    /// Fixos, eles só podiam dizer a verdade até a primeira vez que o sistema
    /// trocasse o aparelho por baixo da sessão — e como o laço é o único lugar
    /// onde `cpal` pode abrir um fluxo, era ele quem sabia e não tinha onde
    /// escrever. Ver [`EstadoDoAudio`].
    aparelhos: Arc<Mutex<EstadoDoAudio>>,
    /// What was *asked* for, which is not what opened.
    ///
    /// Kept so that changing one side does not quietly reset the other:
    /// [`Voice::switch_playback`] has to reopen the microphone that is running,
    /// and the only faithful way to do that is to ask for it again exactly as
    /// this path did. The ask and not the result, because a preference that fell
    /// back to the default is still the preference — plugging the interface back
    /// in has to restore it, not require it to be made again.
    chosen: DeviceChoice,
    /// Se a máquina está derrubando áudio **agora**.
    ///
    /// Mora aqui porque é uma derivada: precisa lembrar o que viu da última
    /// vez. Ver [`FalhaLocal`] — e por que isto não é mais uma comparação com
    /// zero.
    falha_local: Mutex<FalhaLocal>,
    /// Escolhe a faixa de bitrate a partir da perda de subida que o servidor
    /// relata. Ver o ADR 0036.
    ///
    /// `Mutex` e não atômico porque o controlador tem estado — o índice da faixa
    /// e desde quando a rede está boa — e porque ele é tocado uma vez por
    /// segundo, no fio que dobra quadros de controle. O que o laço de áudio lê
    /// continua sendo `Controls::bitrate`, que é atômico e não espera por
    /// ninguém: nada deste cadeado alcança a thread que não pode bloquear.
    faixa: Mutex<seele_audio::bitrate::Controlador>,
}

impl Controls {
    /// Controles zerados, como uma voz que acabou de abrir.
    ///
    /// Uma função e não um literal no meio de `around` porque
    /// `carregar_controles` precisa de dois deles para ser exercitada sem placa
    /// de som — ver `os_controles_atravessam_a_reabertura`.
    fn novos() -> Self {
        Self {
            muted: AtomicBool::new(false),
            total_isolation: AtomicBool::new(false),
            key_held: AtomicBool::new(false),
            // A voice is born closed, whatever the product default is: a
            // client that transmits a room by accident is worse than one that
            // misses a word. The mode the person gets — chosen, or the default
            // of the installation — is put on by whoever opened it
            // (`Preferences::modo_do_microfone`, through the shell).
            mode: AtomicU8::new(VoiceMode::PushToTalk.as_byte()),
            bitrate: AtomicU32::new(DEFAULT_BITRATE_BPS),
            speaking: AtomicBool::new(false),
            quem_fala: Mutex::default(),
            stop: AtomicBool::new(false),
            relogio_seq: AtomicU32::new(0),
            relogio_carimbo: AtomicU32::new(0),
            recusados: std::sync::atomic::AtomicU64::new(0),
            anel_cheio: std::sync::atomic::AtomicU64::new(0),
            gains: Mutex::new(HashMap::new()),
            som_da_tela: Mutex::new(std::collections::VecDeque::new()),
            tela_do_som: AtomicU32::new(0),
            volume_da_tela: AtomicU32::new(VOLUME_DE_ORIGEM),
            tela_calada: AtomicBool::new(false),
            supressao: AtomicU32::new(SUPRESSAO_PADRAO),
            abertura_dbfs_milesimos: std::sync::atomic::AtomicI32::new(0),
        }
    }
}

/// Leva para `para` tudo o que uma reabertura não pode perder.
///
/// **A lista mora aqui, uma vez.** Trocar de microfone, trocar de saída e
/// reabrir numa reconexão passam todos por ela, e um item acrescentado vale
/// para os três no mesmo dia. O item que machuca é o mudo: uma reabertura que
/// desliga o mudo sozinha põe uma sala no ar.
///
/// Função sobre dois [`Controls`] e não um método de [`Voice`] para que ela
/// tenha teste: dois `Voice` exigem duas placas de som, dois `Controls` não
/// exigem nada. O guarda que existia para isto lia o texto-fonte da casca
/// atrás da palavra `reopen` — o que prova que alguém a escreveu, e nada sobre
/// o que sobrevive de verdade.
fn carregar_controles(de: &Controls, para: &Controls) {
    para.muted
        .store(de.muted.load(Ordering::Relaxed), Ordering::Relaxed);
    para.total_isolation.store(
        de.total_isolation.load(Ordering::Relaxed),
        Ordering::Relaxed,
    );
    para.mode
        .store(de.mode.load(Ordering::Relaxed), Ordering::Relaxed);
    para.key_held
        .store(de.key_held.load(Ordering::Relaxed), Ordering::Relaxed);
    // A supressão e a sensibilidade de F01 e F02 ficavam de fora, e a reabertura
    // as devolvia ao padrão calada: ver
    // `a_supressao_e_a_sensibilidade_atravessam_a_reabertura`.
    para.supressao
        .store(de.supressao.load(Ordering::Relaxed), Ordering::Relaxed);
    para.abertura_dbfs_milesimos.store(
        de.abertura_dbfs_milesimos.load(Ordering::Relaxed),
        Ordering::Relaxed,
    );
    // O som da tela também ficava de fora: ver
    // `o_som_da_tela_atravessa_a_reabertura` (M-2 do lote V).
    para.volume_da_tela
        .store(de.volume_da_tela.load(Ordering::Relaxed), Ordering::Relaxed);
    para.tela_calada
        .store(de.tela_calada.load(Ordering::Relaxed), Ordering::Relaxed);
    // O relógio de mídia **não** vai daqui: ele é entregue ao caminho novo na
    // criação (`Voice::around`), antes de a thread nascer. Gravado aqui, depois
    // do `spawn`, ele chegava tarde quando a thread ganhava a corrida.
    if let (Ok(antigos), Ok(mut novos)) = (de.gains.lock(), para.gains.lock()) {
        for (talker, gain) in antigos.iter() {
            novos.insert(*talker, *gain);
        }
    }
}

impl Voice {
    /// Opens the devices and starts the pipeline.
    ///
    /// # Errors
    ///
    /// Fails if no input or output device can be opened, or if the encoder
    /// refuses the configuration.
    pub fn start(media: MediaChannel, ssrc: Ssrc) -> Result<Self> {
        Self::start_on(&DeviceChoice::default(), media, ssrc)
    }

    /// Opens the chosen devices and starts the pipeline.
    ///
    /// Each half of `chosen` is an id from [`capture_devices`] or
    /// [`playback_devices`], never a name. Both `None` is the machine's own
    /// choice, which is what [`Voice::start`] takes.
    ///
    /// **Strict**: a device that is not there is an error, not a fallback. That
    /// is what a person clicking a row needs — the pick either took or it did
    /// not, and a screen that reports "done" after quietly opening something
    /// else is a screen that lies about the one thing it exists to do. A
    /// preference read off disk wants the opposite, and that is
    /// [`Voice::start_preferring`].
    ///
    /// Switching device is this function plus dropping the old handle: the
    /// pipeline owns its `AudioIo` for the life of its thread, and `cpal`'s
    /// streams are not `Send` on every backend, so a running path cannot have a
    /// device swapped underneath it. Stopping and restarting is not a shortcut
    /// around that — it is the only shape the audio layer allows.
    ///
    /// # Errors
    ///
    /// Fails if either named device is gone, if no device can be opened at all,
    /// or if the encoder refuses the configuration.
    pub fn start_on(chosen: &DeviceChoice, media: MediaChannel, ssrc: Ssrc) -> Result<Self> {
        // Opened here rather than on the audio thread so that "there is no
        // microphone" is a return value the interface can show, instead of a
        // thread that quietly dies.
        let io = device::open(chosen.wanted(), RING_MS)?;
        Self::around(io, chosen.clone(), media, ssrc, partida_desta_maquina())
    }

    /// Opens the chosen devices, giving up one preference at a time.
    ///
    /// For a choice read off disk, where [`Voice::start_on`] is for a row
    /// somebody just clicked. A preference written down last week names a device
    /// that may be in another room by now, and turning that into a session
    /// nobody can join would make the picker the most dangerous control in the
    /// product. So each side that will not open falls back to the machine's own,
    /// and [`Voice::capture`] and [`Voice::playback`] report what actually
    /// opened — the fallback is visible, and it is visible as a name rather than
    /// as the word "default".
    ///
    /// One side at a time, and the side the failure blames: giving up both
    /// because the speakers moved would throw away a microphone choice that was
    /// fine. The ask is remembered whole either way, so the next reopening tries
    /// the real preference again.
    ///
    /// # Errors
    ///
    /// Fails when a side is already on the machine's own device and still will
    /// not open. That is not a stale preference; it is no audio, and this is
    /// where saying so belongs.
    pub fn start_preferring(
        chosen: &DeviceChoice,
        media: MediaChannel,
        ssrc: Ssrc,
    ) -> Result<Self> {
        let io = open_preferring(chosen)?;
        Self::around(io, chosen.clone(), media, ssrc, partida_desta_maquina())
    }

    /// Wraps devices that are already open in a running pipeline.
    ///
    /// `relogio` é a sequência e o carimbo de onde o caminho começa: o relógio
    /// da máquina num caminho novo ([`partida_desta_maquina`]), e a
    /// continuação do anterior numa troca de aparelho (ver
    /// [`Voice::relogio_seguinte`]). Gravado **antes** de a thread nascer: ela o
    /// lê na primeira volta, e gravá-lo depois, como era, era uma corrida que
    /// a thread podia ganhar e começar do zero.
    fn around(
        io: AudioIo,
        chosen: DeviceChoice,
        media: MediaChannel,
        ssrc: Ssrc,
        relogio: (u16, u32),
    ) -> Result<Self> {
        let aparelhos = Arc::new(Mutex::new(EstadoDoAudio {
            capture: io.microfone(),
            playback: io.saida(),
            estado: EstadoDoAparelho::Funcionando,
            reaberturas: 0,
            taxas: io.taxas(),
        }));

        let controls = Arc::new(Controls::novos());
        controls
            .relogio_seq
            .store(u32::from(relogio.0), Ordering::Relaxed);
        controls.relogio_carimbo.store(relogio.1, Ordering::Relaxed);
        let telemetry = Arc::new(Mutex::new(AudioTelemetry::default()));

        let thread_controls = Arc::clone(&controls);
        let thread_telemetry = Arc::clone(&telemetry);
        let thread_aparelhos = Arc::clone(&aparelhos);
        // A escolha vai junto para a thread: reabrir num aparelho novo é
        // repetir **o pedido**, não o resultado. Quem pediu o padrão do sistema
        // quer o padrão de agora; quem pediu um aparelho por id quer aquele de
        // volta assim que ele aparecer.
        let thread_escolha = chosen.clone();
        // **Conta como viva desde já** (E3 da 0.17): o aparelho já está aberto
        // dentro de `io`, e só fecha quando ele cair. O guarda solta o `io`
        // **antes** de descontar, em todo caminho: o runtime que não sobe, a
        // thread que não nasce, e o fim normal. Ver [`esperar_nenhuma_voz_viva`].
        let mut aparelho = AparelhoContado::novo(io);
        std::thread::Builder::new()
            .name("seele-voice".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    // `aparelho` cai aqui com o `io` dentro: o guarda o solta e
                    // só então desconta.
                    Err(_) => return,
                };
                let Some(io) = aparelho.tirar() else {
                    return;
                };
                let (controles, mudou) = (Arc::clone(&thread_controls), media.quem_fala_mudou());
                runtime.block_on(pipeline(
                    io,
                    media,
                    ssrc,
                    thread_controls,
                    thread_telemetry,
                    thread_aparelhos,
                    thread_escolha,
                ));
                // Sem laço, nada sai daqui e esta ponta não ouve mais ninguém.
                controles.speaking.store(false, Ordering::Relaxed);
                if let Ok(mut quem_fala) = controles.quem_fala.lock() {
                    quem_fala.clear();
                }
                mudou.notify_one();
                // O `io` caiu com o `pipeline`, dentro do `block_on`; o guarda
                // vazio cai depois, no fim desta closure, e desconta.
                drop(aparelho);
            })?;

        Ok(Self {
            controls,
            telemetry,
            aparelhos,
            chosen,
            falha_local: Mutex::new(FalhaLocal::new()),
            faixa: Mutex::new(seele_audio::bitrate::Controlador::novo()),
        })
    }

    /// What the devices actually run at.
    ///
    /// Lido do painel e não de um campo guardado na abertura, porque o aparelho
    /// pode ter sido trocado por baixo da sessão desde então — ver
    /// [`EstadoDoAudio::taxas`].
    #[must_use]
    pub fn rates(&self) -> DeviceRates {
        self.estado_do_audio().taxas
    }

    /// Dobra a perda de subida que o servidor relatou, e move a faixa se ela
    /// mudou.
    ///
    /// Devolve o bitrate novo quando houve troca, para quem quiser registrá-la.
    /// `None` é o caso comum e **não** é falha: a maior parte das medidas não
    /// muda nada, e é exatamente isso que mantém rara a reconstrução do encoder
    /// que uma troca custa. Ver `seele_audio::bitrate` e o ADR 0036.
    ///
    /// O relógio é parâmetro pela mesma razão que no controlador: a permanência
    /// é a metade da malha que mais erra, e ela tem de ser testável sem esperar
    /// dez segundos de verdade.
    pub fn observar_perda(&self, perda: f32, agora: Instant) -> Option<u32> {
        let Ok(mut faixa) = self.faixa.lock() else {
            return None;
        };
        let novo = faixa.observar(perda, agora)?;
        // O laço de voz lê isto a cada volta e chama `VoiceEncoder::set_bitrate`,
        // que só reconstrói quando o valor mudou de verdade.
        self.controls.bitrate.store(novo, Ordering::Relaxed);
        Some(novo)
    }

    /// A faixa de bitrate em vigor, em bits por segundo.
    ///
    /// Lida do `Controls`, e não do controlador: é o valor que o laço de áudio
    /// vai usar, que é o que a pergunta quer saber.
    #[must_use]
    pub fn bitrate_bps(&self) -> u32 {
        self.controls.bitrate.load(Ordering::Relaxed)
    }

    /// The microphone this path is actually capturing from.
    ///
    /// `None` when the backend would not describe the device it opened. Audio is
    /// still running in that case — an interface must draw an unnamed device,
    /// not a missing one.
    ///
    /// Devolve cópia e não empréstimo porque o valor **muda enquanto a sessão
    /// vive**: o laço o reescreve quando o sistema troca o aparelho. Um
    /// empréstimo para dentro do `Voice` prometeria um valor parado.
    #[must_use]
    pub fn capture(&self) -> Option<CaptureDevice> {
        self.estado_do_audio().capture
    }

    /// Os aparelhos em uso e em que pé eles estão, de uma vez.
    ///
    /// É o que a casca desenha. Uma leitura só, porque as três respostas têm de
    /// ser do mesmo instante: nome novo com estado velho é a interface dizendo
    /// que já trocou quando ainda está trocando.
    #[must_use]
    pub fn estado_do_audio(&self) -> EstadoDoAudio {
        painel_mesmo_envenenado(&self.aparelhos).clone()
    }

    /// Where this path is actually playing.
    ///
    /// `None` under the same two conditions as [`Voice::capture`], and read for
    /// the same reason: what opened, never what was asked for. It is the only
    /// evidence a person gets that a chosen output was not there — nothing about
    /// falling back to the machine's speakers announces itself.
    ///
    /// Cópia e não empréstimo, pela razão escrita em [`Voice::capture`].
    #[must_use]
    pub fn playback(&self) -> Option<PlaybackDevice> {
        self.estado_do_audio().playback
    }

    /// Which devices this path asked for, which is not what it got.
    ///
    /// The ask survives a fallback on purpose — see [`Voice::chosen`] — so this
    /// is what to hand back to [`Voice::reopen`], and never what to draw.
    #[must_use]
    pub fn chosen(&self) -> &DeviceChoice {
        &self.chosen
    }

    /// Starts a second path on another microphone, carrying this one's settings.
    ///
    /// The output stays where it is, asked for exactly as this path asked for
    /// it. Reopening on the machine's default instead would make changing
    /// microphone silently undo a choice made on the other half of the same
    /// screen.
    ///
    /// The returned [`Voice`] is the live one; dropping `self` is what stops the
    /// old device. Deliberately in that order: the new path is opened **before**
    /// the old one is given up, so a microphone that turns out to be gone leaves
    /// the session where it was instead of silent. The cost is a moment with two
    /// playback streams open, which every backend this ships on allows.
    ///
    /// The newly picked microphone is strict. If the old output preference
    /// disappeared, only that side falls back to the default output.
    ///
    /// # What has to survive, and why it is decided here
    ///
    /// mudo, Isolamento total, the mode, the held key, every per-talker volume,
    /// the noise suppression and gate sensitivity of F01 and F02, and the volume
    /// and mute of a shared screen's sound. Left to a shell, this list would be written once per shell and
    /// each copy would forget a different item — and the item that hurts is
    /// mudo: a switch that quietly unmutes a microphone is a switch that
    /// puts a room on the air.
    ///
    /// # Errors
    ///
    /// The same as [`Voice::start_on`]. On failure nothing has changed and
    /// `self` is still running.
    pub fn switch_capture(
        &self,
        capture: Option<&str>,
        media: MediaChannel,
        ssrc: Ssrc,
    ) -> Result<Self> {
        self.switch_to(
            &DeviceChoice {
                capture: capture.map(str::to_owned),
                playback: self.chosen.playback.clone(),
            },
            media,
            ssrc,
            device::Side::Input,
        )
    }

    /// Starts a second path on another output, carrying this one's settings.
    ///
    /// The twin of [`Voice::switch_capture`], and it exists rather than being
    /// left to each shell for the reason written there: the list of what has to
    /// survive a reopening lives here, once, so that no shell forgets an item.
    /// The item that hurts on this side is Isolamento total — somebody who
    /// changed output because they could not hear anything is, often enough,
    /// somebody whose speakers are muted, and a switch that quietly unmutes them
    /// puts a server into a room that had been silent.
    ///
    /// The microphone keeps its preference; if it disappeared, only that old
    /// preference falls back to the default. The newly picked output is strict.
    ///
    /// # Errors
    ///
    /// The same as [`Voice::start_on`]. On failure nothing has changed and
    /// `self` is still running — which on this side means the sound is still
    /// coming out of the old device rather than out of nowhere.
    pub fn switch_playback(
        &self,
        playback: Option<&str>,
        media: MediaChannel,
        ssrc: Ssrc,
    ) -> Result<Self> {
        self.switch_to(
            &DeviceChoice {
                capture: self.chosen.capture.clone(),
                playback: playback.map(str::to_owned),
            },
            media,
            ssrc,
            device::Side::Output,
        )
    }

    /// Opens the same devices again on a new connection, carrying the settings.
    ///
    /// For a reconnection, where the ssrc and the media channel are both new and
    /// the voice path therefore has to be rebuilt. The **ask** is repeated, not
    /// the result: a preference that had fallen back gets another chance, which
    /// is what a person who plugged the interface back in expects.
    ///
    /// Falls back per side like [`Voice::start_preferring`], because a
    /// reconnection is not a moment to charge somebody the rest of their voice
    /// for a device that moved while they were off the air.
    ///
    /// # Errors
    ///
    /// The same as [`Voice::start_preferring`]. On failure nothing has changed
    /// and `self` is still running, though on a connection that is now dead.
    pub fn reopen(&self, media: MediaChannel, ssrc: Ssrc) -> Result<Self> {
        let io = open_preferring(&self.chosen)?;
        let fresh = Self::around(
            io,
            self.chosen.clone(),
            media,
            ssrc,
            self.relogio_seguinte(),
        )?;
        self.carry_over(&fresh);
        Ok(fresh)
    }

    /// Reopens on `chosen` and carries every control across.
    ///
    /// The one place that list is written. Both switches and the reopening go
    /// through here, so an item added to it is added for all three at once.
    fn switch_to(
        &self,
        chosen: &DeviceChoice,
        media: MediaChannel,
        ssrc: Ssrc,
        trocando: device::Side,
    ) -> Result<Self> {
        // O aparelho primeiro, porque é a parte que falha e a que demora: se ele
        // não abre, a pessoa continua falando pelo antigo; enquanto ele abre, o
        // antigo continua mandando voz. Só depois o relógio é lido — do ponto em
        // que o antigo de fato está.
        let io = abrir_para_troca(chosen, trocando, |escolha| {
            device::open(escolha.wanted(), RING_MS)
        })?;
        let fresh = Self::around(io, chosen.clone(), media, ssrc, self.relogio_seguinte())?;
        self.carry_over(&fresh);
        Ok(fresh)
    }

    /// De onde o caminho que substitui este começa a contar.
    fn relogio_seguinte(&self) -> (u16, u32) {
        Self::salto_do_relogio(
            self.controls.relogio_seq.load(Ordering::Relaxed) as u16,
            self.controls.relogio_carimbo.load(Ordering::Relaxed),
        )
    }

    /// Puts this path's controls onto a freshly opened one.
    fn carry_over(&self, fresh: &Self) {
        carregar_controles(&self.controls, &fresh.controls);
    }

    /// Onde o relógio de mídia recomeça depois de trocar de dispositivo: dois
    /// quadros à frente, a sequência junto. Ver
    /// [`seele_audio::relogio::RelogioDeMidia::salto`], que é onde a conta mora.
    fn salto_do_relogio(seq: u16, carimbo: u32) -> (u16, u32) {
        let salto = RelogioDeMidia::de(seq, carimbo).salto();
        (salto.seq(), salto.carimbo())
    }

    /// Mutes the microphone — mudo.
    pub fn set_muted(&self, on: bool) {
        self.controls.muted.store(on, Ordering::Relaxed);
    }

    /// Whether the microphone is muted.
    #[must_use]
    pub fn muted(&self) -> bool {
        self.controls.muted.load(Ordering::Relaxed)
    }

    /// Mutes the speakers — Isolamento total.
    pub fn set_total_isolation(&self, on: bool) {
        self.controls.total_isolation.store(on, Ordering::Relaxed);
    }

    /// Põe na fila um pacote de som da tela que se está assistindo.
    ///
    /// Chamado por quem lê o fluxo da tela, que é uma tarefa `async` noutro
    /// lugar. A decodificação acontece na thread de áudio, junto com a da voz:
    /// é lá que o codec já mora, e é lá que o isolamento total decide se alguma
    /// coisa toca.
    pub fn som_da_tela(&self, tela: ScreenId, pacote: Vec<u8>) {
        enfileirar_som_da_tela(&self.controls, tela, pacote);
    }

    /// Esquece o som da tela. Chamado quando a transmissão acaba.
    pub fn esquecer_o_som_da_tela(&self, tela: ScreenId) -> bool {
        esquecer_o_som_de(&self.controls, tela)
    }

    /// O volume do som da transmissão. `1.0` é o de origem, `0.0` é calado.
    ///
    /// Independente do volume das pessoas e do isolamento total: silenciar o
    /// conteúdo compartilhado tem de preservar a conversa, que é o pedido do R17.
    /// O teto é o mesmo de [`Self::set_gain`] — quatro vezes —, porque é a mesma
    /// mistura.
    pub fn set_volume_da_tela(&self, volume: f32) {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "o valor é fixado entre 0 e 4 antes da conversão"
        )]
        let milesimos = (volume.clamp(0.0, 4.0) * 1000.0) as u32;
        self.controls
            .volume_da_tela
            .store(milesimos, Ordering::Relaxed);
    }

    /// O volume do som da transmissão, como a casca o mostra.
    #[must_use]
    pub fn volume_da_tela(&self) -> f32 {
        #[allow(
            clippy::cast_precision_loss,
            reason = "quatro mil milésimos cabem exatos num f32"
        )]
        let volume = self.controls.volume_da_tela.load(Ordering::Relaxed) as f32 / 1000.0;
        volume
    }

    /// Cala ou devolve o som da transmissão, **sem mexer no volume**.
    ///
    /// Separado do volume como o mudo do microfone é separado do ganho: voltar tem
    /// de devolver o volume que a pessoa escolheu, e um mudo que zerasse o volume
    /// apagaria a escolha.
    pub fn set_tela_calada(&self, calada: bool) {
        self.controls.tela_calada.store(calada, Ordering::Relaxed);
    }

    /// Se o som da transmissão está calado.
    #[must_use]
    pub fn tela_calada(&self) -> bool {
        self.controls.tela_calada.load(Ordering::Relaxed)
    }

    /// Liga, desliga ou dosa a supressão de ruído do microfone. F02.
    ///
    /// `1.0` é ela inteira, `0.0` a desliga. Valores no meio existem porque um
    /// filtro agressivo demais é um filtro que alguém desliga: quem achar a voz
    /// «de rádio» abaixa em vez de abrir mão do resto.
    ///
    /// **Não perde o piso aprendido.** Desligar e religar no meio de uma conversa
    /// custaria 100 ms de aprendizado de novo, e a primeira frase depois de religar
    /// sairia cortada — F02, critério 4.
    pub fn set_supressao(&self, forca: f32) {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "o valor é fixado entre 0 e 1 antes da conversão"
        )]
        let milesimos = (forca.clamp(0.0, 1.0) * 1000.0) as u32;
        self.controls.supressao.store(milesimos, Ordering::Relaxed);
    }

    /// Quanto da supressão de ruído está sendo aplicado.
    #[must_use]
    pub fn supressao(&self) -> f32 {
        forca_da_supressao(&self.controls)
    }

    /// A sensibilidade de abertura da ativação por voz, em dBFS. F01.
    ///
    /// `None` volta ao padrão, que depende de a supressão estar ligada — ver
    /// [`configuracao_do_portao`]. É a decisão de F01 por inteiro: o alvo de
    /// −60 dBFS é do caminho **com** supressão, e sem ela o limiar antigo continua
    /// sendo a única defesa contra o ventilador.
    ///
    /// **Não fecha o microfone.** Arrastar o controle durante uma frase não pode
    /// interromper a frase, ou a calibração só acontece entre frases — que é
    /// quando não há o que ouvir.
    pub fn set_abertura_dbfs(&self, dbfs: Option<f32>) {
        let milesimos = match dbfs {
            None => 0,
            Some(valor) => {
                let fixado = valor.clamp(
                    *seele_audio::gate::FAIXA_DE_ABERTURA_DBFS.start(),
                    *seele_audio::gate::FAIXA_DE_ABERTURA_DBFS.end(),
                );
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "a faixa é de −72 a −24 dBFS; em milésimos cabe folgado num i32"
                )]
                let convertido = (fixado * 1000.0) as i32;
                convertido
            }
        };
        self.controls
            .abertura_dbfs_milesimos
            .store(milesimos, Ordering::Relaxed);
    }

    /// A sensibilidade que está valendo, em dBFS, e se ela foi escolhida.
    ///
    /// O segundo campo existe para a interface poder dizer «padrão» em vez de um
    /// número que a pessoa não escolheu — e para o controle poder voltar ao padrão
    /// em vez de ficar preso no valor que o padrão tinha quando ela o tocou.
    #[must_use]
    pub fn abertura_dbfs(&self) -> (f32, bool) {
        let escolhido = self
            .controls
            .abertura_dbfs_milesimos
            .load(Ordering::Relaxed);
        (
            configuracao_do_portao(&self.controls).abertura_dbfs(),
            escolhido != 0,
        )
    }

    /// Whether the speakers are muted.
    #[must_use]
    pub fn total_isolation(&self) -> bool {
        self.controls.total_isolation.load(Ordering::Relaxed)
    }

    /// Reports the push-to-talk key going down or coming up.
    pub fn set_key_held(&self, held: bool) {
        self.controls.key_held.store(held, Ordering::Relaxed);
    }

    /// Chooses how the microphone opens.
    pub fn set_mode(&self, mode: VoiceMode) {
        self.controls.mode.store(mode.as_byte(), Ordering::Relaxed);
    }

    /// How the microphone currently opens.
    #[must_use]
    pub fn mode(&self) -> VoiceMode {
        VoiceMode::from_byte(self.controls.mode.load(Ordering::Relaxed))
    }

    /// Sets one talker's volume. `1.0` is unchanged, `0.0` is muted.
    ///
    /// `specs/03-audio.md` asks for per-user volume, and this is where it lives:
    /// it is a property of the mix, not of the interface showing the mix.
    pub fn set_gain(&self, ssrc: u32, gain: f32) {
        if let Ok(mut gains) = self.controls.gains.lock() {
            gains.insert(ssrc, gain.clamp(0.0, 4.0));
        }
    }

    /// Quantos quadros de voz o transporte recusou desde que esta voz abriu.
    ///
    /// Zero é o normal. Qualquer coisa acima disso significa que o áudio está
    /// sendo perdido **antes de sair desta máquina**, e a diferença importa:
    /// perda de rede e recusa de envio soam idênticas e têm consertos opostos.
    /// A causa mais provável é o datagrama não caber no caminho — o QUIC não o
    /// fragmenta, ao contrário do fluxo por onde o texto viaja, e é por isso
    /// que um enlace pode entregar todo o texto e picotar a voz num sentido só.
    #[must_use]
    pub fn quadros_recusados(&self) -> u64 {
        self.controls.recusados.load(Ordering::Relaxed)
    }

    /// Quantas amostras a reprodução produziu e o anel do dispositivo recusou.
    ///
    /// A gêmea de [`Voice::quadros_recusados`], na outra ponta do laço. Zero é
    /// o normal. Acima disso o áudio está se perdendo **depois** de decodificado
    /// e antes do alto-falante, e a causa é sempre a mesma: a mistura entregou
    /// mais depressa do que o dispositivo consumiu. Dividir por 48 dá
    /// milissegundos.
    #[must_use]
    pub fn amostras_recusadas_pelo_anel(&self) -> u64 {
        self.controls.anel_cheio.load(Ordering::Relaxed)
    }

    /// Se esta pessoa está falando agora: a tecla apertada ou, nos outros modos,
    /// voz no som que sai ([`seele_audio::fala`]).
    #[must_use]
    pub fn speaking(&self) -> bool {
        self.controls.speaking.load(Ordering::Relaxed)
    }

    /// De cada pessoa cuja voz chega aqui, pelo `ssrc`, se há fala nela agora
    /// ([`seele_audio::fala`]).
    ///
    /// Acende e apaga junto com o som, enquanto o `speaking` do servidor é uma
    /// amostra por segundo que conta o silêncio transmitido como fala. Quem não
    /// está no mapa não mandou voz para cá, e dela só o servidor sabe.
    /// [`MediaChannel::quem_fala_mudou`] avisa quando isto muda.
    #[must_use]
    pub fn quem_fala(&self) -> BTreeMap<u32, bool> {
        self.controls
            .quem_fala
            .lock()
            .map(|quem_fala| quem_fala.clone())
            .unwrap_or_default()
    }

    /// The latest measurements.
    #[must_use]
    pub fn telemetry(&self) -> AudioTelemetry {
        self.telemetry
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }

    /// Se esta máquina está derrubando áudio agora.
    ///
    /// Consultar **move** o detector: cada chamada é uma olhada, e é a
    /// diferença entre duas olhadas que define a falha. As cascas perguntam
    /// isto uma vez por quadro de telemetria.
    #[must_use]
    pub fn falha_local(&self) -> bool {
        let telemetria = self.telemetry();
        self.falha_local
            .lock()
            .map(|mut detector| detector.observar(&telemetria.local))
            .unwrap_or(false)
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.controls.stop.store(true, Ordering::Relaxed);
    }
}

/// **Quantas vozes desta máquina estão com o aparelho aberto agora** (E3 da
/// 0.17), e o sinal de quando a conta muda.
///
/// # Por que existe
///
/// Largar uma [`Voice`] só marca o `stop`: a thread `seele-voice` vê a marca na
/// volta seguinte do laço, sai, e só então o aparelho fecha. São dezenas de
/// milissegundos em que o microfone de uma sessão que já perdeu a voz continua
/// aberto. Com várias sessões, a troca do foco de voz (`seele_ffi::foco`) espera
/// esta conta chegar a zero antes de deixar a sessão nova abrir o dela.
/// Medido: sem esta espera, a vigia da conformidade
/// (`multi_sessao_foco_de_voz.rs`) viu dois aparelhos abertos durante a troca.
///
/// **A promessa não é «nunca dois aparelhos».** Reabrir o aparelho na mesma
/// sessão, de propósito (a troca de microfone, a volta de uma queda), pode ter
/// duas capturas por um instante, e esta conta não impede isso. A promessa do
/// foco é a que se mede no fio: **o microfone nunca é transmitido a dois
/// servidores** — contada pelos datagramas que cada servidor recebe.
///
/// **É uma conta do processo, e não estado de conexão**: o aparelho é da
/// máquina. Ela não guarda nada de nenhuma sessão.
static VOZES_VIVAS: (Mutex<usize>, std::sync::Condvar) = (Mutex::new(0), std::sync::Condvar::new());

/// **O aparelho de uma voz, e a conta dela, na ordem certa de cair.**
///
/// O aparelho (o `io`) cai **antes** da conta, em todo caminho: quem o tira
/// para o laço o solta lá, e o guarda vazio desconta depois; quem não chega a
/// tirá-lo (o runtime que não sobe, a thread que não nasce) cai com ele dentro,
/// e o `Drop` explícito solta o aparelho e só então desconta. Sem isto, um
/// `_viva` local caía antes do `io` capturado pela closure, e a conta dizia
/// «nenhuma voz» com a captura ainda aberta (revisão do coordenador).
struct AparelhoContado<T> {
    io: Option<T>,
    /// Declarada depois do `io`, e ainda assim solta à mão no `Drop`: a ordem
    /// não depende de quem ler a declaração.
    conta: Option<VozContada>,
}

impl<T> AparelhoContado<T> {
    fn novo(io: T) -> Self {
        Self {
            io: Some(io),
            conta: Some(VozContada::contar()),
        }
    }

    /// O aparelho, para quem vai usá-lo. A conta fica até este guarda cair.
    fn tirar(&mut self) -> Option<T> {
        self.io.take()
    }
}

impl<T> Drop for AparelhoContado<T> {
    fn drop(&mut self) {
        drop(self.io.take());
        drop(self.conta.take());
    }
}

/// Uma voz com aparelho aberto, contada enquanto este valor existir.
struct VozContada;

impl VozContada {
    fn contar() -> Self {
        *VOZES_VIVAS
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        VOZES_VIVAS.1.notify_all();
        Self
    }
}

impl Drop for VozContada {
    fn drop(&mut self) {
        let mut vivas = VOZES_VIVAS
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *vivas = vivas.saturating_sub(1);
        drop(vivas);
        VOZES_VIVAS.1.notify_all();
    }
}

/// Quantas vozes desta máquina estão com o aparelho aberto agora.
#[must_use]
pub fn vozes_vivas() -> usize {
    *VOZES_VIVAS
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Espera, até `teto`, que nenhuma voz desta máquina tenha o aparelho aberto.
/// Devolve se chegou a zero. **Bloqueia**: não é para a thread de um driver.
#[must_use]
pub fn esperar_nenhuma_voz_viva(teto: std::time::Duration) -> bool {
    let vivas = VOZES_VIVAS
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (vivas, _) = VOZES_VIVAS
        .1
        .wait_timeout_while(vivas, teto, |vivas| *vivas > 0)
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *vivas == 0
}

/// Um datagrama de voz que chegou: o cabeçalho e o Opus, ou `None` com a recusa
/// contada em `recusados`.
///
/// **A recusa não é calada.** O laço jogava fora, sem contar nem dizer, todo
/// datagrama cujo cabeçalho o `decode` recusava. Na M3 da API 6 (10/10/2026),
/// um falante que gravava o número do protocolo no lugar do número do
/// cabeçalho teve toda a voz jogada fora por quem ouvia, e a única pista era
/// o jitter de chegada parado em zero, porque nenhuma fonte chegava a nascer.
/// A primeira recusa de cada laço vai ao log, com o motivo (no de versão, a
/// achada e a esperada); as seguintes, que chegam cinquenta por segundo, só
/// são contadas, na telemetria (`cabecalhos_recusados`).
fn ler_o_datagrama<'a>(
    bytes: &'a [u8],
    recusados: &mut CabecalhosRecusados,
) -> Option<(MediaHeader, &'a [u8])> {
    match MediaHeader::decode(bytes) {
        Ok(lido) => Some(lido),
        Err(erro) => {
            if recusados.contar(&erro) {
                tracing::warn!(
                    ?erro,
                    "um datagrama de voz foi recusado pelo cabeçalho; os seguintes \
                     só são contados, na telemetria (`cabecalhos_recusados`)"
                );
            }
            None
        }
    }
}

/// One talker being decoded. Quem é (o SSRC) e quando chegou o último quadro
/// dele moram na [`TabelaDeFontes`], que é quem o cria e o esquece.
struct Source {
    buffer: JitterBuffer<Vec<u8>>,
    drift: DriftTracker,
    decoder: VoiceDecoder,
    /// Lugares que faltaram e saíram refeitos pelo FEC: ver
    /// [`Source::tocar_um_lugar`] e `SourceTelemetry::recuperados_por_fec`.
    recuperados_por_fec: u64,
    /// As lacunas e as travadas desta fonte, para o registro da chamada
    /// (`seele_audio::sobressaltos`): vê cada chegada e cada lugar tocado.
    sobressaltos: Sobressaltos,
    /// A marca de quem fala: ouve cada lugar tocado. Ver [`Voice::quem_fala`].
    fala: Fala,
}

impl Source {
    /// O que um lugar de 20 ms desta fonte toca: um tique do buffer,
    /// decodificado. `None` é nada a tocar (pausa, fome, silêncio).
    ///
    /// **Um lugar que faltou é refeito pelo FEC quando dá** (ADR 0070): se o
    /// pacote seguinte a ele já está na fila e leva a cópia (LBRR), o quadro sai
    /// dela, e não do PLC. Vale para o lugar que o buffer manda ocultar e
    /// também para o que ele manda calar: numa rajada, o último lugar dela é o
    /// que tem o pacote seguinte, e ali a cópia é áudio de verdade, e não o PLC
    /// esticado que `specs/03-audio.md` proíbe. Sem o pacote, ou sem a cópia,
    /// fica o de sempre: PLC uma vez, silêncio depois.
    ///
    /// **Não espera o pacote seguinte.** O FEC usa o que já chegou, e o buffer
    /// não segura um quadro a mais por causa dele: na LAN limpa nada muda, que
    /// era o custo que fez o ADR 0010 desligá-lo.
    ///
    /// Cada lugar também passa pelos sobressaltos do registro da chamada: é
    /// voz o quadro que chegou e decodificou **e** o que o FEC refez, porque
    /// quem ouve não ouviu falta ali.
    fn tocar_um_lugar(&mut self) -> Option<Vec<f32>> {
        let decisao = self.buffer.tick();
        let (amostras, voz) = match &decisao {
            Decision::Play(payload) => {
                let amostras = self.decoder.decode(payload).ok();
                let voz = amostras.is_some();
                (amostras, voz)
            }
            Decision::Conceal => match self.refazer_pelo_fec() {
                Some(refeito) => (Some(refeito), true),
                None => (self.decoder.conceal().ok(), false),
            },
            Decision::Silence => match self.refazer_pelo_fec() {
                Some(refeito) => (Some(refeito), true),
                None => (None, false),
            },
            Decision::Comfort | Decision::Starved => (None, false),
        };
        self.sobressaltos.tocou(&decisao, voz);
        self.fala.passou(amostras.as_deref());
        amostras
    }

    /// O lugar que acabou de faltar, refeito da cópia que o pacote da vez leva,
    /// se ele já chegou e a leva. Conta em [`Self::recuperados_por_fec`].
    fn refazer_pelo_fec(&mut self) -> Option<Vec<f32>> {
        let seguinte = self
            .buffer
            .quadro_da_vez()
            .filter(|pacote| tem_lbrr(pacote))?;
        let refeito = self.decoder.recover(seguinte).ok()?;
        self.recuperados_por_fec = self.recuperados_por_fec.saturating_add(1);
        Some(refeito)
    }
}

/// Quem reabre os aparelhos por conta do laço.
///
/// Repete **o pedido** e não o resultado, e cai para o aparelho da máquina um
/// lado de cada vez — é `open_preferring`, o mesmo caminho de uma reconexão.
/// Reabrir com o id do aparelho que acabou de sumir prenderia a sessão a um
/// aparelho que não existe; reabrir sempre no padrão jogaria fora a escolha de
/// quem escolheu.
///
/// Reenumera a cada tentativa: `device::open` pergunta ao host de novo, e é aí
/// que o padrão de agora — o que a pessoa acabou de escolher na bandeja do
/// sistema — entra.
struct ReabrirAparelhos<'a> {
    escolha: &'a DeviceChoice,
}

impl Reabertura for ReabrirAparelhos<'_> {
    type Aberto = AudioIo;
    type Erro = device::DeviceError;

    fn reabrir(&mut self) -> Result<AudioIo, device::DeviceError> {
        open_preferring(self.escolha).inspect_err(|falha| {
            tracing::warn!(%falha, "a reabertura do aparelho não conseguiu abrir nada");
        })
    }

    /// Os contadores do aparelho que acabou de abrir, que nascem zerados em
    /// `device::open` — e é deles que a volta seguinte do laço lê, porque ela
    /// troca o `AudioIo` inteiro.
    fn aviso_de(&self, aberto: &AudioIo) -> AvisoDeAparelho {
        aberto.counters.aviso_de_aparelho()
    }
}

/// Tudo o que as taxas do aparelho dimensionam, numa peça só.
///
/// Numa peça só e construídas num lugar só porque as quatro têm de ser refeitas
/// **juntas** quando o aparelho muda: um reamostrador da taxa antiga com um anel
/// da taxa nova toca rápido ou devagar para sempre — o defeito que chega como «a
/// voz ficou estranha depois que troquei o fone». Separadas, a reabertura podia
/// refazer três e esquecer a quarta, e nada no código diria isso.
///
/// Fora do laço pelo mesmo motivo que [`Acompanhamento`]: o laço tem `cpal` de um
/// lado e um socket do outro, e não é testável. Isto é.
struct Dimensoes {
    /// Do aparelho de captura para os 48 kHz do encanamento.
    para_o_laco: RateConverter,
    /// Dos 48 kHz para a saída, ajustável — ver o comentário em `pipeline`.
    para_o_aparelho: RateConverter,
    /// Capacidade do anel de saída, em amostras.
    anel: usize,
    /// A malha que segura o anel longe das duas pontas.
    ritmo: RingPacer,
}

impl Dimensoes {
    /// As dimensões de um aparelho que acabou de abrir.
    ///
    /// `None` quando o reamostrador recusa as taxas dele, que é o único caso em
    /// que não há laço possível com este aparelho.
    fn do_aparelho(captura_hz: u32, saida_hz: u32, anel: usize) -> Option<Self> {
        let (Ok(para_o_laco), Ok(para_o_aparelho)) = (
            RateConverter::new(captura_hz, SAMPLE_RATE_HZ),
            RateConverter::new_adjustable(SAMPLE_RATE_HZ, saida_hz),
        ) else {
            return None;
        };
        Some(Self {
            para_o_laco,
            para_o_aparelho,
            anel,
            ritmo: RingPacer::new(saida_hz, anel),
        })
    }
}

/// As dimensões do aparelho, **e** a tela dizendo a verdade quando não há.
///
/// Uma função só porque as duas coisas não podem se separar: recusar as taxas
/// encerra o laço, e um laço que encerra deixando o painel em «funcionando» é a
/// pessoa sem som nenhum lendo normalidade na tela. Junto aqui, o teste
/// consegue provar a ligação entre as duas — separadas, ela só existia na
/// ordem em que o laço, que nenhum teste alcança, chamava uma e depois a outra.
fn dimensoes_ou_dizer_que_nao_ha(
    painel: &Mutex<EstadoDoAudio>,
    captura_hz: u32,
    saida_hz: u32,
    anel: usize,
) -> Option<Dimensoes> {
    let dimensoes = Dimensoes::do_aparelho(captura_hz, saida_hz, anel);
    if dimensoes.is_none() {
        tracing::error!(
            captura_hz,
            saida_hz,
            "o aparelho abriu e o reamostrador recusou as taxas dele; não há laço possível"
        );
        painel_mesmo_envenenado(painel).sem_laco_possivel();
    }
    dimensoes
}

/// Esvazia o que ficou a caminho, porque era do aparelho anterior.
///
/// Amostras na taxa de antes, tocadas no aparelho de agora, saem como um estalo
/// ou um trecho acelerado no instante da troca — o primeiro som que a pessoa
/// ouve do aparelho novo, e o pior possível.
fn esvaziar_o_que_era_do_antigo(restos: [&mut Vec<f32>; 4]) {
    for resto in restos {
        resto.clear();
    }
}

/// Tudo o que precisa acontecer na volta em que o aparelho mudou.
///
/// Uma função só, e pelo mesmo motivo de [`dimensoes_ou_dizer_que_nao_ha`]: os
/// três passos não se separam, e nenhum teste alcança o laço onde eles moravam.
/// Separados, cada um tinha o seu teste de unidade e a **ordem** entre eles —
/// que é o que a pessoa ouve — não tinha nenhum.
///
/// O que cada passo impede, se faltar:
///
/// - **Redimensionar.** O aparelho novo pode ter outra taxa e outro anel, e
///   reaproveitar os de antes é tocar mais rápido ou mais devagar para sempre —
///   o defeito que soa como «a voz ficou estranha depois que troquei o fone».
/// - **Esvaziar.** Amostras na taxa de antes, tocadas no aparelho de agora,
///   saem como um estalo no primeiro instante do aparelho novo.
/// - **Reacertar o relógio.** Abrir um endpoint custa centenas de
///   milissegundos, e essa pausa é desta volta do laço. Sem reacertar, ela
///   entraria no relógio de reprodução como reacerto e como atraso máximo — e o
///   instrumento que responde *é a rede ou é esta máquina?* passaria a acusar a
///   máquina de quem apenas trocou de fone. Ver [`PlayoutClock::reacertar`].
///
/// `None` quando o reamostrador recusa as taxas do aparelho novo: aí não há
/// laço possível, o painel já foi avisado e não há o que esvaziar nem
/// reacertar, porque o laço acaba nesta volta.
fn recomecar_no_aparelho_novo(
    painel: &Mutex<EstadoDoAudio>,
    captura_hz: u32,
    saida_hz: u32,
    anel: usize,
    restos: [&mut Vec<f32>; 4],
    playout: &mut PlayoutClock,
    agora: Instant,
) -> Option<Dimensoes> {
    let dimensoes = dimensoes_ou_dizer_que_nao_ha(painel, captura_hz, saida_hz, anel)?;
    esvaziar_o_que_era_do_antigo(restos);
    playout.reacertar(agora);
    Some(dimensoes)
}

/// O que uma troca conseguida entrega ao laço.
///
/// O aparelho aberto e as dimensões dele **juntos**, porque quem recebe um sem
/// o outro é quem toca no aparelho novo com o reamostrador do velho.
pub struct TrocaFeita<A> {
    /// O aparelho que abriu. O laço larga o que tinha e passa a ler deste.
    pub aberto: A,
    dimensoes: Dimensoes,
}

/// O que a volta do laço descobriu sobre o aparelho.
pub enum PassoDoAparelho<A> {
    /// Nada aconteceu com o aparelho. O caso comum, e não é falha.
    Segue,
    /// Um aparelho novo abriu e já está dimensionado.
    ///
    /// Numa caixa porque o caso comum é [`Self::Segue`], devolvido a cada volta
    /// do laço: sem a caixa, toda volta carregaria de volta o tamanho de dois
    /// reamostradores para dizer «nada aconteceu». A alocação cai na volta em
    /// que o aparelho mudou, que é a volta em que um endpoint acabou de ser
    /// aberto — ela não se compara ao que já custou ali.
    Reaberto(Box<TrocaFeita<A>>),
    /// O aparelho abriu e o reamostrador recusou as taxas dele.
    ///
    /// Não há laço possível: o painel já foi avisado e quem chama encerra.
    SemLacoPossivel,
}

/// A volta do laço no que diz respeito ao aparelho, inteira.
///
/// # Por que ela existe em vez de morar dentro de `pipeline`
///
/// Porque morando lá dentro ela não tinha teste de comportamento nenhum. O
/// ciclo tinha o seu, o redimensionamento tinha o seu, e a **composição** dos
/// dois — ler o aviso, reabrir, redimensionar junto, largar o que era do
/// aparelho antigo e reacertar o relógio, nessa ordem — só existia na ordem em
/// que o laço as chamava, e nenhum teste alcança o laço: ele tem `cpal` de um
/// lado e um socket QUIC do outro. O teste de conformidade da troca refazia
/// essa composição à mão, e um teste que refaz o que ele deveria provar prova o
/// teste. Agora é esta função que ele conduz, e ela é a mesma que roda em
/// produção; o que sobra do outro lado do traço é só a atribuição das peças
/// devolvidas — e um `cpal` que nenhuma máquina de CI tem como exercer.
#[allow(
    clippy::too_many_arguments,
    reason = "são os locais do próprio laço; uma estrutura para agrupá-los \
              existiria só para o lint e teria de ser desmontada dos dois lados"
)]
pub fn seguir_o_aparelho<R>(
    acompanhamento: &mut Acompanhamento,
    aviso: AvisoDeAparelho,
    relogio_ms: f64,
    abridor: &mut R,
    painel: &Mutex<EstadoDoAudio>,
    restos: [&mut Vec<f32>; 4],
    playout: &mut PlayoutClock,
    agora: Instant,
) -> PassoDoAparelho<R::Aberto>
where
    R: Reabertura,
    R::Aberto: AparelhosAbertos,
{
    let Some(aberto) = acompanhamento.passo(aviso, relogio_ms, abridor, painel) else {
        return PassoDoAparelho::Segue;
    };
    let taxas = aberto.taxas();
    let Some(dimensoes) = recomecar_no_aparelho_novo(
        painel,
        taxas.capture_hz,
        taxas.playback_hz,
        aberto.capacidade_de_saida(),
        restos,
        playout,
        agora,
    ) else {
        return PassoDoAparelho::SemLacoPossivel;
    };
    PassoDoAparelho::Reaberto(Box::new(TrocaFeita { aberto, dimensoes }))
}

/// Quantos quadros de zero exato fazem o microfone ser dado como mudo pelo
/// sistema: três segundos de quadros de 20 ms. F1-microfone-macos.
const QUADROS_ATE_O_SILENCIO_DIGITAL: u32 = 3000 / FRAME_MS;

/// Conta os quadros de **silêncio digital** do microfone. F1-microfone-macos.
///
/// # Por que existe
///
/// No macOS, um microfone que o sistema bloqueia — o SEELE desligado em Ajustes
/// → Privacidade e Segurança → Microfone — abre sem erro nenhum e entrega
/// zeros. O aparelho abriu, o laço roda, o portão mede silêncio, e a pessoa
/// fala para ninguém sem que nada na tela diga por quê: o produto sabe e não
/// conta. No Windows o consentimento é lido antes (`consentimento_do_microfone`),
/// e é por isso que a frase da tela só existe no macOS.
///
/// # Zero exato, e não «baixo»
///
/// O piso de um microfone de verdade numa sala quieta fica em torno de −90 dBFS
/// e nunca é zero: o conversor sempre tem ruído próprio. Zero exato em toda
/// amostra é outra coisa — é ninguém entregando sinal. Por isso a conta lê o
/// quadro **cru** (`bruto`), antes da supressão, que zera de propósito o que
/// julga ruído, e antes do ganho. Uma interface USB com o ganho no mínimo
/// também pode entregar zero exato, e é por isso que a tela diz «pode estar».
///
/// # Só com o microfone aberto e sem mudo
///
/// Sem aparelho de captura não há quadro, e nada conta. Com o mudo, a conta
/// recomeça e a marca apaga: quem se mutou não está tentando ser ouvido, e a
/// faixa sobre o sistema seria barulho.
#[derive(Debug, Default)]
struct SilencioDigital {
    /// Quantos quadros seguidos chegaram com todas as amostras em zero exato.
    seguidos: u32,
}

impl SilencioDigital {
    /// Olha um quadro cru e diz se o microfone já entrega zero exato há três
    /// segundos.
    ///
    /// **A subida vai ao `seele.log`**, uma vez (M-1 do lote V). A telemetria
    /// só chega à tela, e a frase da tela só existe no macOS: no Windows e no
    /// Linux, quem fala para ninguém não deixava rastro no log que a pessoa
    /// manda pelo COPIAR DIAGNÓSTICO.
    fn observar(&mut self, bruto: &[f32], mudo: bool) -> bool {
        let antes = self.marcado();
        // `== 0.0` vale para +0 e −0, que são os dois zeros exatos. Nenhum
        // limiar: um limiar transformaria isto num medidor de «baixo», e baixo
        // não é bloqueio.
        let zero_exato = !bruto.is_empty() && bruto.iter().all(|amostra| *amostra == 0.0);
        self.seguidos = if mudo || !zero_exato {
            0
        } else {
            self.seguidos.saturating_add(1)
        };
        let agora = self.marcado();
        if agora && !antes {
            tracing::warn!(
                "o microfone entrega silêncio digital há 3 s, aberto e sem mudo: zero exato \
                 em toda amostra, e a sala não ouve nada. O sistema pode estar bloqueando o \
                 microfone (no macOS, Ajustes → Privacidade e Segurança → Microfone), ou o \
                 ganho da interface está no mínimo"
            );
        }
        agora
    }

    /// O que a última olhada concluiu.
    const fn marcado(&self) -> bool {
        self.seguidos >= QUADROS_ATE_O_SILENCIO_DIGITAL
    }
}

/// **De onde a voz de uma conexão nova começa a contar**: o relógio desta
/// máquina, e não o zero. Ver [`seele_audio::relogio::partida`], onde estão o
/// porquê (o CUA de 25/10: quem saiu sentado e voltou ficava muda para os
/// outros pela vida inteira da voz velha) e os limites.
///
/// **Ancorado uma vez por processo** ([`ANCORA_DO_RELOGIO`]): o relógio de
/// parede é lido só na primeira voz, e daí em diante a hora é a da âncora mais
/// o `Instant` que passou. Um NTP que recue o relógio de parede entre duas
/// vozes deste processo não faz a segunda partir atrás da primeira, e ficar
/// muda para os outros pelo tamanho do recuo.
///
/// O que a âncora **não** cobre, e continua nos limites de `partida`: um recuo
/// entre **processos** diferentes (o app reaberto) ou entre máquinas diferentes
/// com a mesma identidade, e o cristal do aparelho (`vida·ppm − tempo fora`).
fn partida_desta_maquina() -> (u16, u32) {
    partida_ancorada(&ANCORA_DO_RELOGIO, relogio_de_parede, Instant::now())
}

/// A âncora do relógio de mídia deste processo. Ver [`partida_desta_maquina`].
static ANCORA_DO_RELOGIO: std::sync::OnceLock<AncoraDoRelogio> = std::sync::OnceLock::new();

/// O relógio de parede e o `Instant` lidos juntos, uma vez.
#[derive(Debug, Clone, Copy)]
struct AncoraDoRelogio {
    parede: Duration,
    instante: Instant,
}

/// O relógio de parede desde 1970. Antes de 1970 dá zero, e não um pânico.
fn relogio_de_parede() -> Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

/// A partida pela âncora: `parede` só é lido se a âncora ainda não existe, e
/// `agora` é o `Instant` desta voz. Separado do relógio de verdade para o teste
/// injetar um relógio de parede que recua.
fn partida_ancorada(
    ancora: &std::sync::OnceLock<AncoraDoRelogio>,
    parede: impl FnOnce() -> Duration,
    agora: Instant,
) -> (u16, u32) {
    let ancora = ancora.get_or_init(|| AncoraDoRelogio {
        parede: parede(),
        instante: agora,
    });
    seele_audio::relogio::partida(ancora.parede + agora.saturating_duration_since(ancora.instante))
}

/// Teto do que [`descartar_a_voz_de_antes`] joga fora: a fila de voz do enlace
/// inteira (`seele_enlace::FILA_DE_VOZ`, 256) com folga. Só existe para o laço
/// de descarte terminar mesmo que a voz chegasse mais rápido do que ele lê.
const TETO_DA_VOZ_DE_ANTES: usize = 1024;

/// **A voz que chegou antes de esta voz existir é velha, e sai antes do laço.**
/// O P1 do CUA nativo de 25/10, às 20:42.
///
/// O servidor senta a conexão nova assim que ela entra, quando ela tem o
/// assento da graça, e começa a encaminhar a voz da sala no mesmo instante. A
/// voz deste lado só abre quando o foco volta para a conexão, o que no CUA levou
/// 12 s. Nesse intervalo ninguém lê o canal de voz, e a fila do enlace (256
/// datagramas, que guarda os mais velhos) enche com 5,12 s de voz que já passou.
/// O laço lia tudo isso de uma vez, antes do primeiro tique. O buffer de jitter
/// da fonte nova começava cheio no teto (256 quadros), e o buraco de `seq`
/// entre a voz velha e a viva virava perda que se replicava a cada volta da
/// fila: ~50% de perda por dois minutos e 5 s de atraso por três
/// (`seele-conformance/tests/voz_de_quem_volta_e_senta_depois.rs`).
///
/// O mesmo vale para o foco que sai de uma conexão e volta a ela: a conexão sem
/// a voz continua sentada e recebendo.
///
/// Sem esperar nada: o que está na fila agora é de antes desta voz, e o que
/// chegar depois é do presente. `unconstrained` porque o orçamento cooperativo
/// do `tokio` faria o `recv` responder «pendente» no meio de uma fila cheia, e
/// metade da voz velha ficaria para o laço.
async fn descartar_a_voz_de_antes(media: &MediaChannel) -> usize {
    tokio::task::unconstrained(async {
        let mut descartados = 0;
        while descartados < TETO_DA_VOZ_DE_ANTES {
            match tokio::time::timeout(Duration::ZERO, media.next()).await {
                Ok(Ok(_)) => descartados += 1,
                Ok(Err(_)) | Err(_) => break,
            }
        }
        descartados
    })
    .await
}

/// The whole loop, on its own thread.
#[allow(
    clippy::too_many_lines,
    reason = "one real-time loop; splitting it would hide the ordering that matters"
)]
async fn pipeline(
    mut io: AudioIo,
    media: MediaChannel,
    ssrc: Ssrc,
    controls: Arc<Controls>,
    telemetry: Arc<Mutex<AudioTelemetry>>,
    aparelhos: Arc<Mutex<EstadoDoAudio>>,
    escolha: DeviceChoice,
) {
    let Ok(mut encoder) = VoiceEncoder::with_defaults() else {
        return;
    };
    // A saída é **ajustável** e a entrada não, e a assimetria é o M1.8. O
    // dispositivo de saída consome no ritmo do cristal dele enquanto este laço
    // produz no ritmo do `Instant`, e a diferença só cabe no anel entre os dois:
    // ela o encosta no fundo ou no topo e o deixa lá. Corrigir isso é reamostrar
    // por algumas partes por milhão, o que exige um filtro para guiar mesmo com
    // 48 kHz dos dois lados — que é o caso comum, e é onde a deriva se esconde.
    //
    // A captura não precisa: este laço a drena inteira a cada volta, então a
    // diferença de cristal de lá não se acumula em anel nenhum. Ela sai daqui
    // como quadros ligeiramente mais rápidos ou mais lentos, e quem a corrige é
    // o `DriftTracker` de quem recebe.
    let Some(Dimensoes {
        para_o_laco: mut to_pipeline,
        para_o_aparelho: mut to_device,
        anel: mut anel_de_saida,
        mut ritmo,
    }) = dimensoes_ou_dizer_que_nao_ha(
        &aparelhos,
        io.capture_rate_hz,
        io.playback_rate_hz,
        io.to_device.buffer().capacity(),
    )
    else {
        return;
    };
    let mut ritmo_avisado = false;

    // O ciclo do aparelho. Sem ele, um aparelho trocado no sistema operacional
    // só valia reiniciando o aplicativo: o `cpal` avisava pelo retorno de erro,
    // o aviso virava «mais um» num contador, e este laço seguia falando com um
    // endpoint que já não era o de ninguém.
    let mut acompanhamento = Acompanhamento::novo();
    let mut abridor = ReabrirAparelhos { escolha: &escolha };

    let mut gate = VoiceGate::new(configuracao_do_portao(&controls), GateMode::PushToTalk);
    // A supressão de ruído do microfone. F02.
    //
    // Uma por caminho de voz, como o ganho, e pelo mesmo motivo: ela guarda o piso
    // aprendido entre quadros. Ver `seele_audio::supressao`.
    // **A rede neural, e não mais a subtração espectral** (10/11/2026): a
    // espectral aprende o ruído que fica e deixa a batida de teclado passar
    // inteira; a rede a baixa a cerca de um terço. A mesma interface e o mesmo
    // atraso. `docs/medidas/2026-11-11-teclado-na-supressao.md`.
    let mut supressao =
        seele_audio::supressao_neural::SupressaoNeural::nova(forca_da_supressao(&controls));
    let mut limpo: Vec<f32> = Vec::new();
    let mut a_transmitir: Vec<Vec<f32>> = Vec::new();
    let mut supressao_avisada = false;
    let mut mixer = Mixer::new();
    let mut sources: TabelaDeFontes<Source> = TabelaDeFontes::nova(ssrc.get());
    let mut recusados = CabecalhosRecusados::default();
    // O decodificador do som da tela, à parte dos das pessoas.
    //
    // À parte porque a fonte é outra: a voz de cada um chega por datagrama, com
    // perda e reordenação, e por isso tem fila de compasso e ocultação. O som da
    // tela chega pelo fluxo QUIC da imagem, que é ordenado e confiável — não há
    // buraco a ocultar nem ordem a corrigir, e dar-lhe uma fila de compasso
    // seria acrescentar atraso para resolver um problema que ele não tem.
    let mut som_da_tela = VoiceDecoder::new().ok();
    let mut som_da_tela_avisado = false;

    let (mut captured, mut at_48k, mut pending) = (Vec::new(), Vec::new(), Vec::<f32>::new());
    // O ganho automático do microfone. Um por caminho de voz, e ele guarda
    // estado entre quadros — é isso que faz a subida ser lenta o bastante para
    // ninguém ouvir.
    let mut ganho = seele_audio::ganho::Ganho::novo();
    let (mut ganho_avisado, mut quadros_com_ganho) = (false, 0_u32);
    // O microfone que entrega zero exato. Ver `SilencioDigital`.
    let mut silencio = SilencioDigital::default();
    // Se há voz no que sai deste microfone, e quando ele entregou o último quadro.
    let (mut minha_fala, mut ultimo_quadro) = (Fala::nova(), Instant::now());
    // O que a tela já sabe de quem fala: esta pessoa, e as outras.
    let quem_fala_mudou = media.quem_fala_mudou();
    let mut anunciado = (false, BTreeMap::new());
    let mut datagram = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
    let mut mixed = vec![0.0_f32; FRAME_SAMPLES];
    let mut for_device = Vec::new();

    // De onde o caminho anterior parou, e não de zero. Ver `Controls::relogio_seq`.
    let mut relogio = RelogioDeMidia::de(
        controls.relogio_seq.load(Ordering::Relaxed) as u16,
        controls.relogio_carimbo.load(Ordering::Relaxed),
    );
    // A voz velha da fila sai aqui, logo antes do laço: ver
    // `descartar_a_voz_de_antes`. Dito numa linha, porque «a voz voltou com
    // segundos de atraso» sem ela não diria de onde vieram os segundos.
    let velhos = descartar_a_voz_de_antes(&media).await;
    if velhos > 0 {
        tracing::info!(
            datagramas = velhos,
            "a voz abriu com voz velha na fila da conexão (chegou antes de a voz existir) e \
             ela foi descartada, para quem ouve começar no presente"
        );
    }
    let started = Instant::now();
    // Não é `Instant + 20 ms` somado à mão. Este laço faz outras cinco coisas
    // entre duas conferidas do prazo, e quanto tempo isso custa é do sistema
    // operacional — ver `seele_audio::playout`, que é onde a conta está.
    let mut playout = PlayoutClock::new(Instant::now(), FRAME_MS);
    let mut atraso_avisado = false;
    let mut next_telemetry = Instant::now() + TELEMETRY_EVERY;

    while !controls.stop.load(Ordering::Relaxed) {
        // ---- o aparelho, antes de qualquer amostra ----
        //
        // Duas leituras atômicas por volta quando não há nada acontecendo, que é
        // o caso comum. Primeiro de tudo porque capturar e tocar num aparelho
        // que já foi embora é gastar uma volta inteira para produzir silêncio.
        let relogio_ms = started.elapsed().as_secs_f64() * 1000.0;
        match seguir_o_aparelho(
            &mut acompanhamento,
            io.counters.aviso_de_aparelho(),
            relogio_ms,
            &mut abridor,
            &aparelhos,
            [&mut pending, &mut captured, &mut at_48k, &mut for_device],
            &mut playout,
            Instant::now(),
        ) {
            PassoDoAparelho::Segue => {}
            // O painel já diz que não há laço possível; ver
            // `EstadoDoAudio::sem_laco_possivel`.
            PassoDoAparelho::SemLacoPossivel => return,
            PassoDoAparelho::Reaberto(troca) => {
                io = troca.aberto;
                to_pipeline = troca.dimensoes.para_o_laco;
                to_device = troca.dimensoes.para_o_aparelho;
                anel_de_saida = troca.dimensoes.anel;
                ritmo = troca.dimensoes.ritmo;
                ritmo_avisado = false;

                tracing::info!(
                    microfone = ?io.capture.as_ref().map(|aparelho| &aparelho.name),
                    saida = ?io.playback.as_ref().map(|aparelho| &aparelho.name),
                    estado = ?acompanhamento.estado(),
                    "o aparelho de áudio mudou; a voz foi reaberta no aparelho de agora"
                );
            }
        }

        // ---- receive ----
        // O prazo é do lote inteiro, não renovado a cada pacote. Com muitas
        // pessoas falando há sempre outro pacote antes de 1 ms: drenar até
        // uma pausa da rede deixava captura e reprodução sem vez por segundos.
        // O teto de quantidade também limita uma fila já pronta; `timeout` pode
        // devolver um futuro pronto mesmo depois do prazo. Nada é descartado:
        // o restante fica para a próxima volta, depois de capturar e tocar.
        let fim_da_recepcao = Instant::now() + Duration::from_millis(2);
        for _ in 0..64 {
            let restante = fim_da_recepcao.saturating_duration_since(Instant::now());
            if restante.is_zero() {
                break;
            }
            let Ok(Ok(bytes)) =
                tokio::time::timeout(restante.min(Duration::from_millis(1)), media.next()).await
            else {
                break;
            };
            let arrival_ms = started.elapsed().as_secs_f64() * 1000.0;
            // Um cabeçalho recusado é contado, e dito no log na primeira vez:
            // ver `ler_o_datagrama`.
            let Some((header, payload)) = ler_o_datagrama(&bytes, &mut recusados) else {
                continue;
            };
            // A própria voz voltando não é de ninguém para tocar, e uma fonte
            // nova só entra se o decodificador dela abrir: ver
            // `TabelaDeFontes::chegou`.
            let Some(source) = sources.chegou(header.ssrc, arrival_ms, || {
                VoiceDecoder::new().ok().map(|decoder| Source {
                    buffer: JitterBuffer::new(JitterConfig::default()),
                    drift: DriftTracker::new(),
                    decoder,
                    recuperados_por_fec: 0,
                    sobressaltos: Sobressaltos::novo(),
                    fala: Fala::nova(),
                })
            }) else {
                continue;
            };
            let sent_ms = f64::from(header.timestamp) / f64::from(SAMPLE_RATE_HZ) * 1000.0;
            source.drift.observe(arrival_ms - sent_ms, arrival_ms);
            source
                .sobressaltos
                .chegou(header.seq, header.timestamp, arrival_ms);
            source
                .buffer
                .push(header.seq, header.timestamp, arrival_ms, payload.to_vec());
        }

        // Quem calou faz meio minuto é esquecido. Ver `SILENCIO_ATE_ESQUECER_MS`.
        let agora_ms = started.elapsed().as_secs_f64() * 1000.0;
        sources.esquecer_caladas(agora_ms);

        // ---- capture, encode, send ----
        gate.set_mode(VoiceMode::from_byte(controls.mode.load(Ordering::Relaxed)).to_gate());
        gate.set_key_held(controls.key_held.load(Ordering::Relaxed));
        // **A régua e a força são relidas a cada volta**, e as duas trocam sem
        // fechar o microfone: arrastar o controle de sensibilidade durante uma frase
        // não pode interromper a frase, e ligar ou desligar o filtro não pode custar
        // o piso aprendido. F01 e F02, critério 4.
        //
        // Fora do laço de quadros de propósito: a volta é de 20 ms, e as duas
        // leituras são átomos — comparar antes de escrever seria dois ramos para
        // evitar duas escritas que custam nada.
        gate.ajustar(configuracao_do_portao(&controls));
        supressao.ajustar(forca_da_supressao(&controls));

        // Rebuilds the encoder when it actually changes, and only then — see
        // `VoiceEncoder::set_bitrate` on why a no-op must stay a no-op.
        let _ = encoder.set_bitrate(controls.bitrate.load(Ordering::Relaxed));

        captured.clear();
        while let Ok(sample) = io.captured.pop() {
            captured.push(sample);
        }
        at_48k.clear();
        if to_pipeline.push(&captured, &mut at_48k).is_ok() {
            pending.extend_from_slice(&at_48k);
        }

        let muted = controls.muted.load(Ordering::Relaxed);
        while pending.len() >= FRAME_SAMPLES {
            let bruto: Vec<f32> = pending.drain(..FRAME_SAMPLES).collect();

            // **O silêncio digital, no quadro cru.** F1-microfone-macos. Antes
            // da supressão, que zera de propósito o que julga ruído, e antes do
            // ganho: o que se conta é o que o sistema entregou.
            silencio.observar(&bruto, muted);

            // **A supressão, antes de qualquer decisão sobre o quadro.** F02, e a
            // ordem inteira é `captura → supressão → portão → ganho → codec`:
            //
            // - antes do **portão**, porque é ela que torna a sensibilidade de F01
            //   defensável — com o piso da sala removido, o mesmo limiar ouve fala
            //   baixa em vez de ouvir a sala;
            // - antes do **ganho**, porque o ganho amplifica o que recebe. Depois
            //   dela ele amplifica voz; antes, amplificaria o ventilador junto.
            //
            // Desligada, `processar` devolve o que entrou, sem FFT e sem atraso.
            // Ligada, ela retém meio quadro no começo — por isso pode devolver menos
            // do que recebeu, e o laço trata a saída como fluxo.
            supressao.processar(&bruto, &mut limpo);
            if limpo.is_empty() {
                // Ainda dentro do atraso de um salto. O relógio anda mesmo assim:
                // ele conta amostras que passaram, e elas passaram.
                let timestamp = relogio.quadro_passou();
                controls.relogio_carimbo.store(timestamp, Ordering::Relaxed);
                continue;
            }
            if !supressao_avisada && supressao.forca() > 0.0 {
                supressao_avisada = true;
                tracing::info!(
                    forca = supressao.forca(),
                    atraso_amostras =
                        seele_audio::supressao_neural::SupressaoNeural::atraso_em_amostras(),
                    "a supressão de ruído do microfone está tratando o sinal"
                );
            }
            let frame: Vec<f32> = std::mem::take(&mut limpo);

            // The gate still runs while muted, so the level meter keeps moving
            // and somebody talking into a muted microphone can see that they
            // are. Not showing that is how people give whole speeches to nobody.
            //
            // **E ele entrega mais de um quadro na abertura**, que é a retenção da
            // primeira sílaba de F01: o ataque de uma consoante surda está abaixo do
            // limiar, e quando o nível sobe o bastante para abrir ele já passou. Ver
            // `VoiceGate::quadros_a_transmitir`.
            gate.quadros_a_transmitir(&frame, &mut a_transmitir);
            let open = !a_transmitir.is_empty();
            let speaking = open && !muted;
            // **A marca desta pessoa é a tecla, e sem tecla é o som que sai**,
            // depois do ganho, logo abaixo. O portão não serve: sempre aberto ele
            // não fecha nunca, e na ativação por voz um ventilador o segura aberto
            // depois da frase. Ver `seele_audio::fala`.
            let pelo_som = speaking && gate.mode() != GateMode::PushToTalk;
            if !pelo_som {
                minha_fala.passou(None);
                controls.speaking.store(speaking, Ordering::Relaxed);
            }
            ultimo_quadro = Instant::now();

            // The timestamp counts elapsed samples whether or not anything goes
            // out; the sequence counts only what does. That difference is what
            // lets the receiver tell DTX silence from real loss — M1.9.
            let timestamp = relogio.quadro_passou();
            controls.relogio_carimbo.store(timestamp, Ordering::Relaxed);
            if !speaking {
                continue;
            }

            // Os quadros retidos e o que abriu, em ordem.
            let quantos = a_transmitir.len();
            for (indice, mut frame) in std::mem::take(&mut a_transmitir).into_iter().enumerate() {
                // **Cada quadro com o instante em que ele aconteceu.** Os retidos
                // são de antes deste; ver `carimbo_do_quadro`.
                let carimbo = carimbo_do_quadro(timestamp, quantos, indice);
                // **O ganho, aqui e não antes do portão.** Multiplicar antes faria
                // ruído de sala virar fala, e cada abertura à toa do portão é banda
                // gasta e voz de alguém sendo cortada para dar lugar a um
                // ventilador. Ver `seele_audio::ganho`.
                ganho.aplicar(&mut frame);
                if pelo_som {
                    let falando = minha_fala.passou(Some(&frame));
                    controls.speaking.store(falando, Ordering::Relaxed);
                }
                // **Uma linha, quando o ganho assenta**, e ela existe porque a
                // primeira resposta de campo a este recurso foi «não notei muita
                // diferença» — que pode significar «o microfone já estava bom» ou
                // «não funcionou», e as duas pedem trabalhos opostos.
                //
                // Meio segundo de fala é o bastante para a subida sair do zero, e
                // uma vez por sessão porque a condição, quando é verdade, é verdade
                // cinquenta vezes por segundo.
                quadros_com_ganho += 1;
                if !ganho_avisado && quadros_com_ganho >= 25 {
                    ganho_avisado = true;
                    tracing::info!(
                        vezes = ganho.atual(),
                        "o ganho automático do microfone assentou"
                    );
                }

                // Encoded from `f32` directly: the pipeline is `f32` end to end,
                // and the conversion to `i16` that used to be here was a rounding
                // step that existed only because the call site did not know
                // `encode_f32` was available.
                let Ok(payload) = encoder.encode(&frame) else {
                    continue;
                };
                // Empty is DTX deciding this frame is silence, not a failure. The
                // timestamp already advanced, which is what lets the receiver tell
                // silence from loss — M1.9. Num servidor cego, o quadro de
                // silêncio de até 2 bytes também não sai: ver `sai_no_fio`.
                if !sai_no_fio(&payload, media.midia_cega().ligada()) {
                    continue;
                }
                let seq = relogio.pacote_saiu();
                controls
                    .relogio_seq
                    .store(u32::from(seq), Ordering::Relaxed);
                let header = MediaHeader {
                    // The server refuses anything but the ssrc it assigned — G2.
                    ssrc: ssrc.get(),
                    seq,
                    // **O deste quadro**, e não o do laço: ver `carimbo_do_quadro`.
                    timestamp: carimbo,
                };
                if let Ok(len) = header.encode_datagram(&payload, &mut datagram) {
                    if let Some(bytes) = datagram.get(..len) {
                        if media.send(bytes.to_vec()).is_err() {
                            // Contado e não registrado em log: isto acontece por
                            // quadro, cinquenta vezes por segundo, e um log por
                            // quadro afogaria o arquivo no exato momento em que
                            // alguém precisa lê-lo.
                            controls.recusados.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
        }

        // ---- playout ----
        //
        // **Quantos** venceram, e não se um venceu. A diferença é o defeito que
        // `seele_audio::playout` documenta: um quadro por volta é bastante
        // enquanto a volta durar menos que um quadro, e é um vazamento
        // permanente assim que ela durar mais.
        let vencidos = playout.due(Instant::now());
        if vencidos > 0 {
            // Isolamento total silences the mix rather than stopping the
            // pipeline: the jitter buffers keep draining, so unmuting lands the
            // person in the present instead of replaying the last ten seconds.
            mixer.set_master(if controls.total_isolation.load(Ordering::Relaxed) {
                0.0
            } else {
                1.0
            });
            // Fora do laço de quadros: os ganhos não mudam dentro de 20 ms, e
            // este é o único cadeado desta volta.
            if let Ok(gains) = controls.gains.lock() {
                for (talker, gain) in gains.iter() {
                    mixer.set_gain(*talker, *gain);
                }
            }
            // **O som da transmissão tem o ganho dele**, aplicado aqui pelo mesmo
            // caminho dos falantes e não por um segundo caminho de mistura. Ver
            // `Controls::volume_da_tela`: era o que faltava para silenciar o
            // conteúdo compartilhado preservando a conversa (R17), e o comentário
            // ao lado do `SSRC_DA_TELA` já dizia que este dia ia chegar.
            //
            // O mudo vence o volume, e não o apaga: voltar do mudo devolve o volume
            // que a pessoa escolheu.
            mixer.set_gain(
                SSRC_DA_TELA,
                if controls.tela_calada.load(Ordering::Relaxed) {
                    0.0
                } else {
                    #[allow(
                        clippy::cast_precision_loss,
                        reason = "quatro mil milésimos cabem exatos num f32"
                    )]
                    let volume = controls.volume_da_tela.load(Ordering::Relaxed) as f32 / 1000.0;
                    volume
                },
            );

            // O compasso, uma vez por volta e **antes** de empurrar: o que
            // interessa é o fundo do vale, que é onde o dispositivo fica sem
            // amostra. Ver `seele_audio::pacing`, que é onde a malha está.
            let profundidade = anel_de_saida.saturating_sub(io.to_device.slots());
            let compasso = ritmo.observe(
                profundidade,
                io.counters.playback_burst_frames(),
                Instant::now(),
            );
            for _ in 0..compasso.prime_samples {
                if io.to_device.push(0.0).is_err() {
                    controls.anel_cheio.fetch_add(1, Ordering::Relaxed);
                }
            }
            if let Some(razao) = compasso.ratio {
                // Uma linha por sessão, e ela responde em vez de sugerir: se o
                // reamostrador recusa a razão, a deriva fica sem correção e o
                // anel volta a encostar numa parede — mas o áudio continua
                // saindo, então nada mais avisaria.
                if to_device.adjust_ratio(razao).is_err() && !ritmo_avisado {
                    ritmo_avisado = true;
                    tracing::warn!(
                        razao,
                        "o reamostrador recusou a razão de compasso; a deriva de relógio \
                         entre esta máquina e o dispositivo fica sem correção"
                    );
                }
            }

            for _ in 0..vencidos {
                let mut decoded: Vec<(u32, Vec<f32>)> = Vec::new();
                for (de_quem, source) in sources.iter_mut() {
                    // O FEC mora aqui: ver `Source::tocar_um_lugar`.
                    if let Some(samples) = source.tocar_um_lugar() {
                        decoded.push((de_quem, samples));
                    }
                }
                // O som da tela, como mais uma fonte da mistura.
                //
                // **Uma fonte e não um caminho próprio**, e é o que faz o
                // isolamento total continuar significando o que diz: quem se
                // isola não ouve nem a voz nem a tela, porque quem decide isso é
                // o `set_master` do misturador, uma vez, para todas as fontes.
                //
                // O `SSRC_DA_TELA` é reservado e não pode colidir com o de
                // ninguém: `Ssrc` de pessoa vem do servidor, que nunca o
                // entrega. Um número fixo aqui é o que dá ao som da tela um
                // ganho próprio no dia em que alguém quiser um.
                if let Some(decodificador) = som_da_tela.as_mut() {
                    let pacote = controls
                        .som_da_tela
                        .lock()
                        .unwrap_or_else(|envenenado| envenenado.into_inner())
                        .pop_front();
                    if let Some(pacote) = pacote {
                        if let Ok(amostras) = decodificador.decode(&pacote) {
                            // **A linha espelho da do outro lado.**
                            //
                            // Quem transmite já diz «o som da tela começou a
                            // sair para o fio», e essa linha provou que o envio
                            // funciona. Quem recebe não dizia nada, e sem ela
                            // «não sai som» é indistinguível entre três coisas:
                            // não saiu, não chegou, ou chegou e não tocou.
                            //
                            // Uma vez por sessão, como as irmãs: a condição,
                            // quando é verdade, é verdade cinquenta vezes por
                            // segundo.
                            if !som_da_tela_avisado {
                                som_da_tela_avisado = true;
                                tracing::info!(
                                    amostras = amostras.len(),
                                    "o som da tela alheia começou a ser tocado aqui"
                                );
                            }
                            decoded.push((SSRC_DA_TELA, amostras));
                        }
                    }
                }

                let borrowed: Vec<(u32, &[f32])> = decoded
                    .iter()
                    .map(|(talker, samples)| (*talker, samples.as_slice()))
                    .collect();
                mixer.mix(&borrowed, &mut mixed);

                for_device.clear();
                if to_device.push(&mixed, &mut for_device).is_ok() {
                    for sample in for_device.drain(..) {
                        if io.to_device.push(sample).is_err() {
                            // Terceiro lugar onde áudio se perdia dentro desta
                            // máquina sem deixar rastro. Contado por amostra e
                            // não registrado em log, pela mesma razão que os
                            // quadros recusados: acontece aos milhares.
                            controls.anel_cheio.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
        }

        // ---- quem fala ----
        if vencidos > 0 {
            // Um microfone que saiu no meio da frase não deixa a marca acesa.
            if ultimo_quadro.elapsed() > SEM_MICROFONE {
                controls.speaking.store(false, Ordering::Relaxed);
            }
            let agora = (
                controls.speaking.load(Ordering::Relaxed),
                sources
                    .iter()
                    .map(|(de_quem, source)| (de_quem, source.fala.acesa()))
                    .collect(),
            );
            // Um aviso por mudança, e não por quadro: quem espera redesenha.
            if agora != anunciado {
                if let Ok(mut quem_fala) = controls.quem_fala.lock() {
                    quem_fala.clone_from(&agora.1);
                }
                anunciado = agora;
                quem_fala_mudou.notify_one();
            }
        }

        // Uma linha, uma vez por sessão, e ela responde a pergunta em vez de
        // sugerir: se a volta deste laço passa de um quadro, o áudio que sai
        // desta máquina pica **por causa disto**, e nada no áudio recebido
        // explicaria o buraco. Uma vez porque a condição, quando é verdade, é
        // verdade cinquenta vezes por segundo.
        if !atraso_avisado {
            let medido = playout.metrics();
            if medido.worst_lateness_ms > f64::from(FRAME_MS) {
                atraso_avisado = true;
                tracing::warn!(
                    volta_ms = medido.worst_lateness_ms,
                    quadro_ms = FRAME_MS,
                    reposicoes = medido.catchup_frames,
                    "o laço de voz demorou mais que um quadro entre duas conferidas; \
                     a reprodução está sendo mantida em dia por reposição"
                );
            }
        }

        // ---- telemetry ----
        if Instant::now() >= next_telemetry {
            next_telemetry += TELEMETRY_EVERY;
            let snapshot = AudioTelemetry {
                local: LocalTelemetry::assemble(
                    io.counters.snapshot(),
                    gate.metrics(),
                    mixer.metrics(),
                    encoder.bitrate_bps(),
                    controls.speaking.load(Ordering::Relaxed),
                )
                .with_playout(playout.metrics())
                .with_pacing(ritmo.metrics())
                .with_silencio_digital(silencio.marcado())
                .with_cabecalhos_recusados(recusados),
                sources: sources
                    .iter()
                    .map(|(de_quem, source)| {
                        SourceTelemetry::assemble(de_quem, source.buffer.metrics())
                            .com_recuperados_por_fec(source.recuperados_por_fec)
                            .com_sobressaltos(source.sobressaltos.contagem())
                    })
                    .collect(),
            };
            if let Ok(mut slot) = telemetry.lock() {
                *slot = snapshot;
            }
        }

        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

#[cfg(test)]
mod relogio_de_midia {
    use super::Voice;
    use seele_audio::jitter::{JitterBuffer, JitterConfig};

    /// O defeito, escrito como teste antes do conserto.
    ///
    /// Trocar de microfone abria um caminho novo sobre o mesmo `ssrc`, e o
    /// caminho novo contava do zero. Este teste mostra o que acontecia do outro
    /// lado — e ele não falha por causa do buffer, que está certo: um carimbo
    /// anterior ao que já tocou **é** atrasado, e descartá-lo é o trabalho dele.
    /// O erro estava em produzir esse carimbo.
    #[test]
    fn um_relogio_que_recomeca_do_zero_e_descartado_inteiro() {
        let mut buffer = JitterBuffer::new(JitterConfig::default());
        // Uma conversa que já dura cinco minutos.
        let inicio = 48_000 * 300_u32;
        for quadro in 0..40_u32 {
            buffer.push(
                quadro as u16,
                inicio + quadro * 960,
                f64::from(quadro) * 20.0,
                vec![1_u8],
            );
        }
        // Toca o suficiente para o buffer sair do enchimento e ter um «próximo».
        for _ in 0..20 {
            let _ = buffer.tick();
        }

        // Agora a pessoa troca de microfone, e o caminho novo começa em zero.
        let antes = buffer.metrics().late_discards;
        for quadro in 0..40_u32 {
            buffer.push(quadro as u16, quadro * 960, 900.0, vec![2_u8]);
        }
        assert!(
            buffer.metrics().late_discards - antes >= 40,
            "o buffer aceitou carimbos anteriores ao que já tocou; se isto mudar,              o teste de baixo deixa de provar o que prova"
        );
    }

    #[test]
    fn o_salto_passa_na_frente_do_quadro_que_o_caminho_velho_ainda_manda() {
        // O caminho velho não morre no instante em que o novo abre — ele é
        // largado logo **depois**, de propósito, para que um microfone que sumiu
        // deixe a pessoa falando pelo antigo em vez de muda. O relógio é lido
        // depois de o aparelho novo abrir, e o velho é largado em seguida: entre
        // uma coisa e outra ele ainda pode mandar o quadro que estava em voo.
        //
        // Até a 0.15.0 isto supunha meio segundo de caminho velho no ar e pulava
        // um segundo, e o pulo virava atraso permanente para quem ouvia. O que
        // fica cobrado é a garantia que sobra: o novo nunca começa atrás.
        let inicio = 48_000 * 300;
        let (_, carimbo) = Voice::salto_do_relogio(700, inicio);
        let quadro_em_voo = inicio + 960;
        assert!(
            seele_audio::jitter::ts_delta(carimbo, quadro_em_voo) > 0,
            "o caminho novo abriu em cima do quadro em voo do velho, e quem escuta \
             descartaria um dos dois"
        );
    }

    #[test]
    fn a_sequencia_anda_com_o_carimbo_e_nao_mil() {
        // Ela conta o que sai, e quem recebe usa a distância entre ela e o
        // carimbo para separar silêncio de perda (M1.9). Andando junto com o
        // carimbo, o vão chega como um quadro perdido; um pulo grande seria lido
        // como meio segundo de pacotes perdidos que nunca existiram.
        let (seq, _) = Voice::salto_do_relogio(700, 0);
        assert_eq!(seq, 702);
        // E dá a volta sem estourar, que é o caso de uma conversa longa.
        let (volta, _) = Voice::salto_do_relogio(u16::MAX, 0);
        assert_eq!(volta, 1);
    }
}

/// Se um quadro que o codificador devolveu sai no fio — e gasta um número de
/// sequência.
///
/// O vazio nunca sai (M1.9). **Num servidor cego, o de até 2 bytes também
/// não**: é o quadro de silêncio do DTX do Opus (a libopus diz que um pacote
/// de 2 bytes ou menos não precisa ser transmitido), e quem recebe num
/// servidor cego até a 2.0.5 o largava depois de decifrar, com o número já
/// gasto — uma lacuna de sequência, que o buffer de jitter conta como perda e
/// o relato de recepção leva ao servidor como a internet ruim de quem só
/// ouvia (relato de 05/12/2026;
/// `seele-conformance/tests/sinal_num_servidor_cego.rs`). Assim a voz do app
/// faz o que a do navegador sempre fez num servidor cego (`ui/voz-web.js`), e
/// os apps de antes param de ver a lacuna. Num servidor comum nada muda: o
/// quadro sai, e quem recebe o decodifica como silêncio.
fn sai_no_fio(payload: &[u8], cego: bool) -> bool {
    !payload.is_empty() && !(cego && seele_proto::nuvem::e_voz_calada(payload))
}

#[cfg(test)]
mod quadro_calado {
    use super::sai_no_fio;

    /// O quadro de silêncio do DTX não gasta número num servidor cego; num
    /// comum ele sai como sempre saiu. A fala sai nos dois.
    #[test]
    fn num_servidor_cego_o_quadro_calado_nao_sai_nem_gasta_numero() {
        assert!(!sai_no_fio(&[], false));
        assert!(!sai_no_fio(&[], true));
        for calado in [&[0xf8][..], &[0xf8, 0xff][..]] {
            assert!(sai_no_fio(calado, false), "num servidor comum: {calado:?}");
            assert!(!sai_no_fio(calado, true), "num servidor cego: {calado:?}");
        }
        let fala = [0x78, 1, 2, 3, 4, 5, 6, 7];
        assert!(sai_no_fio(&fala, false));
        assert!(sai_no_fio(&fala, true));
    }
}

#[cfg(test)]
mod relogio_gravado {
    //! **O relógio de mídia numa sequência fixa, gravado antes de sair do laço**
    //! (Tarefa 3.3 da F4, combinado com a orquestradora em 09/10/2026).
    //!
    //! O relógio (a sequência e o carimbo de cada pacote que sai) mora dentro
    //! do `pipeline`, que só roda com um aparelho de áudio e uma conexão QUIC.
    //! Este teste grava o que ele produz numa sequência fixa de quadros, com os
    //! valores escritos à mão: quadros calados, o atraso da supressão, o portão
    //! soltando os retidos, um quadro de DTX, o mudo e uma reabertura, a partir
    //! de perto da volta da sequência.
    //!
    //! **Quem produz** é [`produzir`], que repete as instruções do relógio do
    //! laço; [`a_replica_e_o_laco_de_hoje`] confere que cada uma delas está no
    //! `pipeline`, com o mesmo texto. O teste da sequência não muda quando o
    //! relógio sair do laço: muda só quem produz.

    use super::{carimbo_do_quadro, RelogioDeMidia};

    /// Um quadro de 20 ms do laço, pelo que ele faz com o relógio.
    enum Evento {
        /// A supressão ainda no atraso dela: nada sai, e o tempo passa.
        Atrasado,
        /// O portão fechado.
        Calado,
        /// O portão aberto e o microfone mudo.
        Mudo,
        /// O portão soltou `quantos` quadros (os retidos e o de agora); os de
        /// `vazios` o codificador devolveu vazios (DTX).
        Abre {
            quantos: usize,
            vazios: &'static [usize],
        },
        /// O caminho foi trocado (outro aparelho, ou a reconexão).
        Reabre,
    }

    /// Os pacotes que saem, `(sequência, carimbo)`, e o relógio no fim.
    ///
    /// O [`RelogioDeMidia`] sozinho, chamado como o `pipeline` o chama.
    fn produzir(inicio: (u16, u32), eventos: &[Evento]) -> (Vec<(u16, u32)>, (u16, u32)) {
        let mut relogio = RelogioDeMidia::de(inicio.0, inicio.1);
        let mut pacotes = Vec::new();
        for evento in eventos {
            match evento {
                Evento::Atrasado | Evento::Calado | Evento::Mudo => {
                    relogio.quadro_passou();
                }
                Evento::Abre { quantos, vazios } => {
                    let timestamp = relogio.quadro_passou();
                    let quantos = *quantos;
                    for indice in 0..quantos {
                        let carimbo = carimbo_do_quadro(timestamp, quantos, indice);
                        if vazios.contains(&indice) {
                            continue;
                        }
                        pacotes.push((relogio.pacote_saiu(), carimbo));
                    }
                }
                Evento::Reabre => relogio = relogio.salto(),
            }
        }
        (pacotes, (relogio.seq(), relogio.carimbo()))
    }

    /// **A sequência fixa, e o que sai dela.** Cinco minutos de conversa, com a
    /// sequência a dois pacotes da volta.
    #[test]
    fn o_relogio_de_midia_numa_sequencia_fixa() {
        let (pacotes, fim) = produzir(
            (65_534, 14_400_000),
            &[
                // Um quadro calado: o carimbo anda, a sequência não.
                Evento::Calado,
                // O atraso da supressão: o carimbo anda mesmo assim.
                Evento::Atrasado,
                // O portão abre e solta os dois retidos e o de agora, cada um
                // com o instante dele; a sequência dá a volta no meio.
                Evento::Abre {
                    quantos: 3,
                    vazios: &[],
                },
                // Um quadro que o codificador devolveu vazio (DTX).
                Evento::Abre {
                    quantos: 1,
                    vazios: &[0],
                },
                Evento::Mudo,
                Evento::Abre {
                    quantos: 1,
                    vazios: &[],
                },
                // Outro aparelho: dois quadros à frente, a sequência junto.
                Evento::Reabre,
                // Dois soltos, o primeiro vazio.
                Evento::Abre {
                    quantos: 2,
                    vazios: &[0],
                },
            ],
        );
        assert_eq!(
            pacotes,
            [
                (65_535, 14_400_960),
                (0, 14_401_920),
                (1, 14_402_880),
                (2, 14_405_760),
                (5, 14_408_640),
            ],
            "os pacotes da sequência fixa mudaram"
        );
        assert_eq!(fim, (5, 14_408_640), "o relógio terminou noutro lugar");
    }

    /// **O laço usa o relógio, e não faz conta própria.** O `pipeline` anda o
    /// relógio pelo [`RelogioDeMidia`], e nenhuma conta de sequência ou de
    /// carimbo sobrou nele: uma conta que voltasse ao laço seria a segunda
    /// implementação que o ADR 0057 proíbe (o navegador usa a mesma estrutura).
    #[test]
    fn o_laco_usa_o_relogio_e_nao_faz_conta_propria() {
        let fonte = include_str!("voice.rs");
        let laco = fonte
            .split_once("\nasync fn pipeline(")
            .expect("o `pipeline`")
            .1
            .split_once("\n}\n")
            .expect("o fim do `pipeline`")
            .0;
        for exigido in [
            "let mut relogio = RelogioDeMidia::de(",
            "let timestamp = relogio.quadro_passou();",
            "let carimbo = carimbo_do_quadro(timestamp, quantos, indice);",
            "let seq = relogio.pacote_saiu();",
            "timestamp: carimbo,",
        ] {
            assert!(
                laco.contains(exigido),
                "o `pipeline` não tem mais `{exigido}`"
            );
        }
        assert_eq!(
            laco.matches("relogio.quadro_passou()").count(),
            2,
            "o relógio anda em dois lugares do laço: no atraso da supressão e a cada quadro"
        );
        for proibido in [
            "seq.wrapping_add",
            "timestamp.wrapping_add",
            "FRAME_SAMPLES).unwrap_or",
        ] {
            assert!(
                !laco.contains(proibido),
                "o `pipeline` voltou a fazer conta de relógio: `{proibido}`"
            );
        }
    }
}

#[cfg(test)]
mod fontes_gravadas {
    //! **A tabela de quem fala numa sequência fixa de chegadas, gravada antes de
    //! sair do laço** (Tarefa 3.3 da F4, combinado com a orquestradora em
    //! 09/10/2026).
    //!
    //! O `pipeline` separa o que chega por fonte: uma por SSRC, criada na
    //! primeira chegada (se o decodificador abre), o próprio SSRC jogado fora,
    //! e quem calou 30 s esquecido. Este teste grava o que ele faz numa
    //! sequência fixa, com o relógio passado por argumento: sem esperar 30 s
    //! de parede.
    //!
    //! **Quem produz** é [`produzir`], que repete as instruções da tabela do
    //! laço; [`a_replica_e_o_laco_de_hoje`] confere que cada uma está no
    //! `pipeline`, com o mesmo texto. O teste da sequência não muda quando a
    //! tabela sair do laço: muda só quem produz.

    use super::TabelaDeFontes;

    const EU: u32 = 5;
    const ANA: u32 = 7;
    const BIA: u32 = 9;
    const SEM_DECODIFICADOR: u32 = 13;

    /// O que acontece com a tabela.
    enum Evento {
        /// Um quadro de `ssrc` chegou em `ms`.
        Chega(u32, f64),
        /// O laço passa pela limpeza em `ms`.
        Limpa(f64),
    }

    /// Depois de cada evento, quem está na tabela, em ordem; e, no fim, quem
    /// foi criado, em ordem.
    ///
    /// A [`TabelaDeFontes`] sozinha, chamada como o `pipeline` a chama. O
    /// decodificador de `SEM_DECODIFICADOR` não abre.
    fn produzir(eventos: &[Evento]) -> (Vec<Vec<u32>>, Vec<u32>) {
        let mut tabela: TabelaDeFontes<()> = TabelaDeFontes::nova(EU);
        let mut criadas = Vec::new();
        let mut depois = Vec::new();
        for evento in eventos {
            match *evento {
                Evento::Chega(chegou, arrival_ms) => {
                    let _ = tabela.chegou(chegou, arrival_ms, || {
                        (chegou != SEM_DECODIFICADOR).then(|| criadas.push(chegou))
                    });
                }
                Evento::Limpa(agora_ms) => tabela.esquecer_caladas(agora_ms),
            }
            depois.push(tabela.iter().map(|(ssrc, ())| ssrc).collect());
        }
        (depois, criadas)
    }

    /// **A sequência fixa de chegadas, e a tabela depois de cada uma.**
    #[test]
    fn a_tabela_de_quem_fala_numa_sequencia_fixa() {
        let (depois, criadas) = produzir(&[
            Evento::Chega(ANA, 0.0),
            Evento::Chega(BIA, 10.0),
            // A própria voz voltando: não é de ninguém para tocar.
            Evento::Chega(EU, 20.0),
            Evento::Chega(ANA, 1_000.0),
            // A Bia calou 29 995 ms: ainda fica.
            Evento::Limpa(30_005.0),
            // Calou 30 010 ms: é esquecida. A Ana, que falou depois, fica.
            Evento::Limpa(30_020.0),
            // A Bia volta, e é criada de novo.
            Evento::Chega(BIA, 30_030.0),
            // Um decodificador que não abre não cria fonte nenhuma.
            Evento::Chega(SEM_DECODIFICADOR, 30_040.0),
            // A Ana calou 30 005 ms.
            Evento::Limpa(31_005.0),
        ]);
        assert_eq!(
            depois,
            [
                vec![ANA],
                vec![ANA, BIA],
                vec![ANA, BIA],
                vec![ANA, BIA],
                vec![ANA, BIA],
                vec![ANA],
                vec![ANA, BIA],
                vec![ANA, BIA],
                vec![BIA],
            ],
            "a tabela de quem fala mudou na sequência fixa"
        );
        assert_eq!(criadas, [ANA, BIA, BIA], "as fontes criadas mudaram");
    }

    /// **O laço usa a tabela, e não faz conta própria.** Uma conta de quem fala
    /// que voltasse ao `pipeline` seria a segunda implementação que o ADR 0057
    /// proíbe (o navegador usa a mesma tabela).
    #[test]
    fn o_laco_usa_a_tabela_e_nao_faz_conta_propria() {
        let fonte = include_str!("voice.rs");
        let laco = fonte
            .split_once("\nasync fn pipeline(")
            .expect("o `pipeline`")
            .1
            .split_once("\n}\n")
            .expect("o fim do `pipeline`")
            .0;
        for exigido in [
            "let mut sources: TabelaDeFontes<Source> = TabelaDeFontes::nova(ssrc.get());",
            "let Some(source) = sources.chegou(header.ssrc, arrival_ms, || {",
            "sources.esquecer_caladas(agora_ms);",
        ] {
            assert!(
                laco.contains(exigido),
                "o `pipeline` não tem mais `{exigido}`"
            );
        }
        for proibido in [
            "header.ssrc == ssrc.get()",
            ".position(|s| s.ssrc",
            "sources.retain(",
            "ultimo_ms",
        ] {
            assert!(
                !laco.contains(proibido),
                "o `pipeline` voltou a fazer conta de quem fala: `{proibido}`"
            );
        }
    }
}

#[cfg(test)]
mod tests {

    /// O laço de áudio conduz o acompanhamento do aparelho a cada volta.
    ///
    /// Sem esta chamada, todo o ciclo de reabertura continua existindo, continua
    /// correto e continua provado pelos testes de conformidade — e nunca corre.
    /// O defeito de origem volta inteiro: trocar de fone ou de microfone pelo
    /// sistema operacional só vale depois de reiniciar o aplicativo. Foi medido:
    /// apagando o bloco de `pipeline` que chama `passo`, a suíte inteira
    /// continua verde.
    ///
    /// Ler o fonte porque não há tipo que expresse «este laço chama aquela
    /// função». É o mesmo recurso do guarda de ordem logo acima, pela mesma
    /// razão: o teste de conformidade conduz [`seguir_o_aparelho`], que é a
    /// decisão inteira, mas nem ele nem tipo nenhum alcança a **chamada** dela
    /// aqui dentro — e sem a chamada a decisão inteira não roda para ninguém.
    ///
    /// A âncora é o **laço**, e não o nome da função que o contém: renomear
    /// `pipeline` ou mudar a forma como ela fecha não faz este guarda entrar em
    /// pânico com uma mensagem de que ninguém entende a causa. O que ele exige é
    /// que a chamada esteja depois da volta que roda enquanto a chamada dura, e
    /// antes do primeiro `#[cfg(test)]` — quer dizer, no programa e não num
    /// teste. Se um dia o laço deixar de ser escrito assim, o guarda diz isso
    /// com todas as letras, em vez de morrer num `expect` cru.
    #[test]
    fn o_laco_de_audio_conduz_o_acompanhamento_do_aparelho() {
        let fonte = include_str!("voice.rs");
        // Só o que vira programa: daqui em diante é bateria de testes, e uma
        // chamada aqui de dentro não conduziria aparelho nenhum de ninguém.
        let programa = match fonte.find("\n#[cfg(test)]") {
            Some(corte) => &fonte[..corte],
            None => fonte,
        };
        let Some(laco) = programa.find("while !controls.stop") else {
            panic!(
                "o laço de áudio deixou de ser uma volta sobre `controls.stop`, \
                 e este guarda não sabe mais onde procurar.\n\
                 Ele não está dizendo que o programa quebrou: está dizendo que \
                 precisa ser reapontado para a forma nova do laço, senão a troca \
                 de aparelho fica sem quem a verifique."
            )
        };
        let depois_do_laco = &programa[laco..];
        assert!(
            depois_do_laco.contains("seguir_o_aparelho("),
            "o laço de áudio deixou de conduzir o passo do aparelho.\n\
             O supervisor volta a ser código morto e a troca de microfone ou de \
             fone feita no sistema operacional volta a só valer depois de \
             reiniciar o aplicativo."
        );
    }

    /// A ordem do caminho do microfone: **supressão → portão → ganho → codec**.
    ///
    /// A ordem é a coisa toda, e ela some numa refatoração sem que nada quebre.
    /// Cada fronteira tem um sintoma próprio:
    ///
    /// - **ganho antes do portão** faz ruído de sala passar do limiar e virar
    ///   fala. O §3 paga caro por um portão que abre à toa — cada abertura é banda
    ///   gasta e é a voz de alguém sendo cortada para dar lugar a um ventilador —,
    ///   e o sintoma seria «o SEELE está transmitindo o meu ar-condicionado», que
    ///   ninguém liga a um ganho posto no lugar errado;
    /// - **supressão depois do portão** desfaz F01 inteiro. A sensibilidade de
    ///   −60 dBFS só é defensável com o piso da sala já removido; com a supressão
    ///   depois, o portão continua medindo a sala e o padrão novo mantém o canal
    ///   aberto o dia inteiro — pior que antes de F01.
    ///
    /// Ler o fonte porque não há tipo que expresse «esta linha vem depois
    /// daquela». É o mesmo recurso da costura do codec, pela mesma razão.
    #[test]
    fn o_caminho_do_microfone_esta_na_ordem_de_f01_e_f02() {
        let fonte = include_str!("voice.rs");
        let supressao = fonte
            .find("supressao.processar(&bruto, &mut limpo)")
            .expect("a supressão de ruído sumiu do laço de captura");
        let portao = fonte
            .find("gate.quadros_a_transmitir(&frame, &mut a_transmitir)")
            .expect("o portão de voz sumiu do laço de captura");
        let ganho = fonte
            .find("ganho.aplicar(&mut frame)")
            .expect("o ganho do microfone sumiu do laço de captura");
        let codec = fonte
            .find("encoder.encode(&frame)")
            .expect("a codificação sumiu do laço de captura");

        assert!(
            supressao < portao,
            "a supressão passou a correr depois do portão.\n\
             Nessa ordem o portão volta a medir a sala, e a sensibilidade de \
             −60 dBFS de F01 mantém o canal aberto o dia inteiro."
        );
        assert!(
            portao < ganho,
            "o ganho passou a correr antes do portão de voz.\n\
             Nessa ordem o portão mede o sinal já amplificado, ruído de sala \
             passa a abrir a transmissão, e a banda vai embora em ventilador."
        );
        assert!(
            ganho < codec,
            "o ganho passou a correr depois da codificação, onde ele não alcança \
             mais o que sai."
        );
    }

    /// O detector de silêncio digital está ligado ao laço, sobre o quadro cru,
    /// e o que ele conclui vai para a telemetria. F1-microfone-macos.
    ///
    /// Os testes de `silencio_digital` provam o detector, e nenhum deles vê o
    /// laço: um detector que ninguém chama, ou que lê o quadro depois da
    /// supressão — que zera de propósito o que julga ruído —, passaria por
    /// todos. Lido do fonte pela mesma razão do guarda da ordem acima.
    #[test]
    fn o_silencio_digital_le_o_quadro_cru_e_chega_a_telemetria() {
        let fonte = include_str!("voice.rs");
        let programa = fonte.split("\n#[cfg(test)]").next().unwrap_or(fonte);
        let laco = programa
            .split("async fn pipeline(")
            .nth(1)
            .expect("o laço de voz sumiu de voice.rs");
        let Some(observa) = laco.find("silencio.observar(&bruto, muted)") else {
            panic!(
                "o laço de voz não conta mais o silêncio digital do quadro cru: quem tem \
                 o microfone bloqueado pelo sistema volta a falar para ninguém sem que a \
                 tela diga nada"
            );
        };
        let supressao = laco
            .find("supressao.processar(&bruto, &mut limpo)")
            .expect("a supressão de ruído sumiu do laço de captura");
        assert!(
            observa < supressao,
            "o silêncio digital é contado depois da supressão, que zera o que julga \
             ruído: uma sala quieta passaria a parecer um microfone bloqueado"
        );
        assert!(
            laco.contains(".with_silencio_digital(silencio.marcado())"),
            "o laço conta o silêncio digital e não o põe na telemetria: o produto \
             sabe e não conta"
        );
    }

    /// **Os quadros retidos não chegam todos no mesmo instante.** F01, A05.
    ///
    /// Um carimbo é *quando aquele áudio aconteceu*. Os quadros que a retenção da
    /// primeira sílaba entrega aconteceram antes do quadro que abriu o portão, e
    /// carimbá-los todos igual põe três quadros no mesmo instante — o `playout` de
    /// quem recebe lê isso como salto de relógio e ressincroniza, no primeiro
    /// quadro da fala, que é onde mais se ouve.
    #[test]
    fn os_quadros_retidos_recuam_um_quadro_cada_um() {
        let agora = 96_000;
        // Uma entrega de três: dois retidos e o que abriu.
        let carimbos: Vec<u32> = (0..3).map(|i| carimbo_do_quadro(agora, 3, i)).collect();
        assert_eq!(
            carimbos,
            vec![
                agora - 2 * FRAME_SAMPLES as u32,
                agora - FRAME_SAMPLES as u32,
                agora
            ],
            "os quadros retidos não estão recuando: carimbos iguais viram \
             ressincronização no começo de cada fala"
        );
        // O caso comum — um quadro só — continua carimbado com o instante de agora.
        assert_eq!(carimbo_do_quadro(agora, 1, 0), agora);
        // E a volta do contador de 32 bits não é um erro: ela acontece a cada 24
        // horas de conversa, e no meio de uma abertura como em qualquer outro lugar.
        assert_eq!(
            carimbo_do_quadro(10, 2, 0),
            10u32.wrapping_sub(FRAME_SAMPLES as u32),
            "a volta do contador virou um carimbo saturado, que é um quadro \
             no futuro"
        );
    }

    /// **E o relógio de quem recebe aceita esses carimbos sem perturbação.**
    ///
    /// A conta certa é uma coisa; o efeito dela no outro lado é outra, e é o efeito
    /// que a auditoria mediu — «o jitter buffer real reproduziu os pacotes, porém
    /// precisou de **duas ressincronizações**». Este teste passa os três carimbos
    /// pelo buffer de verdade e exige que os três toquem, em ordem, sem
    /// ressincronizar e sem descartar nada.
    ///
    /// O segundo caso é o controle negativo, e ele é o defeito: com carimbos iguais
    /// o buffer não consegue tocar os três como quadros seguidos. Como ele reage
    /// mudou com o tempo — antes o `plan_gap` caía no ramo «total == 0» e
    /// ressincronizava; desde o descarte do passado (o ponteiro nunca recua), os
    /// quadros com o carimbo já tocado são descartados. O controle não exige uma
    /// reação em particular: exige que o defeito apareça, como menos quadros
    /// tocados e alguma perturbação medida. Sem ele, um dia em que
    /// `carimbo_do_quadro` voltasse a devolver o mesmo número para todos teria um
    /// teste verde por baixo.
    #[test]
    fn o_relogio_de_quem_recebe_aceita_os_quadros_retidos() {
        /// O que o buffer de verdade fez com os carimbos: os índices tocados, em
        /// ordem, e as perturbações medidas.
        struct Travessia {
            tocados: Vec<usize>,
            resyncs: u64,
            descartes: u64,
            buraco_pulado: u64,
        }

        fn atravessa(carimbos: &[u32]) -> Travessia {
            use seele_audio::jitter::{Decision, JitterBuffer, JitterConfig};
            let mut buffer: JitterBuffer<usize> = JitterBuffer::new(JitterConfig::default());
            for (indice, carimbo) in carimbos.iter().enumerate() {
                #[allow(clippy::cast_possible_truncation, reason = "três pacotes num teste")]
                let seq = indice as u16 + 1;
                #[allow(clippy::cast_precision_loss, reason = "três pacotes num teste")]
                let chegada = indice as f64 * 20.0;
                buffer.push(seq, *carimbo, chegada, indice);
            }
            let mut tocados = Vec::new();
            for _ in 0..(carimbos.len() * 4) {
                if let Decision::Play(indice) = buffer.tick() {
                    tocados.push(indice);
                }
            }
            let metricas = buffer.metrics();
            Travessia {
                tocados,
                resyncs: metricas.resyncs,
                descartes: metricas.descartes_por_rajada,
                buraco_pulado: metricas.buraco_pulado,
            }
        }

        let agora = 96_000;
        let quadro = FRAME_SAMPLES as u32;
        let certos = atravessa(&[
            carimbo_do_quadro(agora, 3, 0),
            carimbo_do_quadro(agora, 3, 1),
            carimbo_do_quadro(agora, 3, 2),
        ]);
        assert_eq!(
            certos.tocados,
            vec![0, 1, 2],
            "os três quadros da abertura não tocaram todos, em ordem"
        );
        assert_eq!(
            certos.resyncs, 0,
            "o relógio de quem recebe ressincronizou na abertura de uma fala, que é \
             onde ela mais se ouve"
        );
        assert_eq!(
            (certos.descartes, certos.buraco_pulado),
            (0, 0),
            "a abertura de uma fala perdeu quadros ou pulou lugares no buffer"
        );

        // O controle negativo: é o que a auditoria mediu. Carimbos iguais não
        // tocam como três quadros seguidos, e o buffer mede a perturbação (o
        // resync, na reação antiga; o descarte do passado, na de hoje).
        let iguais = atravessa(&[agora, agora, agora]);
        assert!(
            iguais.tocados.len() < 3 || iguais.resyncs > 0,
            "carimbos iguais tocaram os três quadros sem ressincronizar: então este \
             teste não está medindo o defeito que ele diz medir (tocados: {:?})",
            iguais.tocados
        );
        assert!(
            iguais.resyncs + iguais.descartes > 0,
            "carimbos iguais passaram sem nenhuma perturbação medida (resyncs: {}, \
             descartes: {})",
            iguais.resyncs,
            iguais.descartes
        );
        // E os carimbos de verdade são espaçados por um quadro de amostras.
        assert_eq!(
            carimbo_do_quadro(agora, 3, 2) - carimbo_do_quadro(agora, 3, 1),
            quadro
        );
    }

    /// **E o cabeçalho usa o carimbo do quadro, e não o do laço.**
    ///
    /// A conta certa numa função que ninguém chama é o «existir não é funcionar» do
    /// `CLAUDE.md`: o teste acima passa com `carimbo_do_quadro` guardada na gaveta.
    /// Ler o fonte é o que prende as duas pontas, e é o mesmo recurso da ordem do
    /// caminho, pela mesma razão — não há tipo que expresse «este campo vem
    /// daquela função».
    #[test]
    fn o_cabecalho_carimba_cada_quadro_com_o_instante_dele() {
        let fonte = include_str!("voice.rs");
        assert!(
            fonte.contains("let carimbo = carimbo_do_quadro(timestamp, quantos, indice);"),
            "o laço de captura deixou de calcular o carimbo por quadro"
        );
        assert!(
            fonte.contains("timestamp: carimbo,"),
            "o cabeçalho voltou a carimbar todo quadro com o instante do laço: os \
             retidos da primeira sílaba passam a chegar no mesmo tempo do quadro \
             que abriu"
        );
    }

    /// **A régua do portão sai dos controles, e o padrão depende da supressão.**
    ///
    /// F01, e é a decisão inteira dela: −60 dBFS é do caminho **com** supressão.
    /// Sem ela o limiar antigo continua valendo, porque ali o portão é a única
    /// defesa contra o ventilador — o argumento que `gate::OPEN_RMS` registra.
    #[test]
    fn o_padrao_da_sensibilidade_segue_a_supressao() {
        let controls = Controls::novos();
        // Ligada é o padrão — ver `SUPRESSAO_PADRAO`.
        let com = configuracao_do_portao(&controls).abertura_dbfs();
        assert!(
            (com - seele_audio::gate::ABERTURA_COM_SUPRESSAO_DBFS).abs() < 0.01,
            "com supressão o padrão deixou de ser o alvo de F01: {com} dBFS"
        );

        controls.supressao.store(0, Ordering::Relaxed);
        let sem = configuracao_do_portao(&controls).abertura_dbfs();
        assert!(
            (sem - seele_audio::gate::ABERTURA_SEM_SUPRESSAO_DBFS).abs() < 0.01,
            "sem supressão o padrão desceu junto, e o portão volta a ser a única \
             defesa contra o ventilador com a régua de quem tem filtro: {sem} dBFS"
        );

        // E uma escolha explícita vence os dois padrões.
        controls
            .abertura_dbfs_milesimos
            .store(-50_000, Ordering::Relaxed);
        let escolhido = configuracao_do_portao(&controls).abertura_dbfs();
        assert!(
            (escolhido - (-50.0)).abs() < 0.01,
            "a escolha manual foi ignorada: {escolhido} dBFS"
        );
    }

    /// **A fila do som da tela só é limpa pela tela dela.** R17.
    ///
    /// Qualquer `TelaFechou` a limpava, então com duas pessoas compartilhando
    /// alguém parando de transmitir calava o som da outra — e o sintoma é o pior
    /// desta casa: o som simplesmente para, sem nada dizendo por quê.
    #[test]
    fn o_som_de_uma_tela_nao_e_limpo_por_outra() {
        let controls = Controls::novos();
        let quantos = || controls.som_da_tela.lock().expect("fila").len();

        enfileirar_som_da_tela(&controls, ScreenId(7), vec![1, 2, 3]);
        assert_eq!(quantos(), 1);

        // **Outra transmissão fechou.** A fila não é dela, e não é tocada.
        assert!(
            !esquecer_o_som_de(&controls, ScreenId(8)),
            "esquecer respondeu que havia o que esquecer numa tela que não é a da fila"
        );
        assert_eq!(
            quantos(),
            1,
            "a fila foi limpa por uma transmissão que não é a dela: com duas \
             pessoas compartilhando, uma parando calaria o som da outra"
        );

        // E a dela, sim.
        assert!(esquecer_o_som_de(&controls, ScreenId(7)));
        assert_eq!(quantos(), 0);
    }

    /// **Trocar de transmissão limpa a fila da anterior.** R17.
    ///
    /// Os pacotes que sobraram são som de uma imagem que já saiu da frente, e
    /// tocá-los faria a troca soar como sobreposição.
    #[test]
    fn trocar_de_tela_larga_o_som_da_anterior() {
        let controls = Controls::novos();
        for _ in 0..5 {
            enfileirar_som_da_tela(&controls, ScreenId(7), vec![1]);
        }
        assert_eq!(controls.som_da_tela.lock().expect("fila").len(), 5);

        enfileirar_som_da_tela(&controls, ScreenId(8), vec![2]);
        assert_eq!(
            controls.som_da_tela.lock().expect("fila").len(),
            1,
            "o som da transmissão anterior continuou na fila, e vai tocar por cima \
             da nova"
        );
        assert_eq!(controls.tela_do_som.load(Ordering::Relaxed), 8);
    }

    /// **Volume e mudo são separados.** R17.
    ///
    /// Voltar do mudo devolve o volume que a pessoa escolheu. Um mudo que zerasse
    /// o volume apagaria a escolha, e a pessoa teria de reajustar a cada vez.
    #[test]
    fn o_mudo_da_tela_nao_apaga_o_volume() {
        let controls = Controls::novos();
        assert_eq!(
            controls.volume_da_tela.load(Ordering::Relaxed),
            VOLUME_DE_ORIGEM,
            "quem começa a assistir tem de ouvir: um padrão calado entrega vídeo \
             mudo e espera que a pessoa descubra onde o som estava"
        );

        controls.volume_da_tela.store(300, Ordering::Relaxed);
        controls.tela_calada.store(true, Ordering::Relaxed);
        controls.tela_calada.store(false, Ordering::Relaxed);
        assert_eq!(
            controls.volume_da_tela.load(Ordering::Relaxed),
            300,
            "calar e voltar apagou o volume escolhido"
        );
    }

    use super::*;

    #[test]
    fn a_voice_is_born_on_push_to_talk() {
        // Not the product default any more — that is `DE_QUEM_CHEGA`, and it
        // is put on from the preferences — but still what a voice nobody
        // dressed does: a client that broadcasts a room by accident is the
        // worse failure.
        assert_eq!(VoiceMode::from_byte(0), VoiceMode::PushToTalk);
        assert_eq!(
            VoiceMode::from_byte(Controls::novos().mode.load(Ordering::Relaxed)),
            VoiceMode::PushToTalk,
            "uma voz que ninguém vestiu nasceu com o microfone podendo abrir sozinho"
        );
    }

    #[test]
    fn quem_chega_fala_de_microfone_aberto_e_quem_ja_usava_fica_na_tecla() {
        // Decisão do dono (13/11/2026): quem usa pela primeira vez não precisa
        // de tecla, e o microfone fica sempre aberto (e não por voz).
        assert_eq!(VoiceMode::DE_QUEM_CHEGA, VoiceMode::Open);
        assert_eq!(VoiceMode::DE_QUEM_JA_USAVA, VoiceMode::PushToTalk);
    }

    #[test]
    fn modes_survive_the_round_trip_through_an_atomic() {
        for mode in [
            VoiceMode::PushToTalk,
            VoiceMode::VoiceActivated,
            VoiceMode::Open,
        ] {
            assert_eq!(VoiceMode::from_byte(mode.as_byte()), mode);
        }
    }

    #[test]
    fn an_unknown_byte_falls_back_to_the_safe_mode() {
        // Whatever goes wrong, it must not end with an open microphone.
        assert_eq!(VoiceMode::from_byte(200), VoiceMode::PushToTalk);
    }

    /// A choice with a preference on each side.
    fn both_chosen() -> DeviceChoice {
        DeviceChoice {
            capture: Some("o microfone".to_owned()),
            playback: Some("a caixa".to_owned()),
        }
    }

    #[test]
    fn a_saida_antiga_ausente_nao_impede_trocar_o_microfone() {
        let escolha = both_chosen();
        let mut tentativas = Vec::new();
        let aberto = abrir_para_troca(&escolha, device::Side::Input, |pedido| {
            tentativas.push(pedido.clone());
            if pedido.playback.is_some() {
                Err(device::DeviceError::PlaybackDeviceGone {
                    id: "a caixa".into(),
                })
            } else {
                Ok(pedido.capture.clone())
            }
        })
        .expect("troca do microfone");
        assert_eq!(aberto, escolha.capture);
        assert_eq!(tentativas.len(), 2);
        assert_eq!(tentativas[1].playback, None);
        assert_eq!(
            escolha.playback.as_deref(),
            Some("a caixa"),
            "preserva a preferência para reconectar"
        );
    }

    #[test]
    fn o_microfone_antigo_ausente_nao_impede_trocar_a_saida() {
        let escolha = both_chosen();
        let aberto = abrir_para_troca(&escolha, device::Side::Output, |pedido| {
            if pedido.capture.is_some() {
                Err(device::DeviceError::CaptureDeviceGone {
                    id: "o microfone".into(),
                })
            } else {
                Ok(pedido.playback.clone())
            }
        })
        .expect("troca da saída");
        assert_eq!(aberto, escolha.playback);
    }

    #[test]
    fn a_escolha_nova_que_falha_nao_e_substituida_em_silencio() {
        let escolha = both_chosen();
        let mut tentativas = 0;
        let aberto: Result<(), _> = abrir_para_troca(&escolha, device::Side::Input, |_| {
            tentativas += 1;
            Err(device::DeviceError::CaptureDeviceGone {
                id: "o microfone".into(),
            })
        });
        assert!(aberto.is_err());
        assert_eq!(tentativas, 1);
        let aberto: Result<(), _> =
            abrir_para_troca(&DeviceChoice::default(), device::Side::Input, |_| {
                Err(device::DeviceError::NoOutputDevice)
            });
        assert!(aberto.is_err());
    }

    #[test]
    fn giving_up_one_side_leaves_the_other_alone() {
        // The rule the fallback is made of. A headset left in another room must
        // not cost somebody the microphone they picked: they would arrive at a
        // server with two things wrong and nothing saying the second was a
        // consequence of the first.
        let sem_saida = both_chosen()
            .without(device::Side::Output)
            .expect("there was an output preference to give up");
        assert_eq!(sem_saida.capture.as_deref(), Some("o microfone"));
        assert_eq!(sem_saida.playback, None);

        let sem_microfone = both_chosen()
            .without(device::Side::Input)
            .expect("there was a capture preference to give up");
        assert_eq!(sem_microfone.capture, None);
        assert_eq!(sem_microfone.playback.as_deref(), Some("a caixa"));
    }

    #[test]
    fn a_side_already_on_the_default_has_nothing_left_to_give_up() {
        // What ends the ladder in `open_preferring`. Without it, a machine with
        // no sound card at all would be asked the same question forever instead
        // of being told it has no sound card — a hang where there should be a
        // sentence, and on the path that opens every session.
        assert_eq!(DeviceChoice::default().without(device::Side::Input), None);
        assert_eq!(DeviceChoice::default().without(device::Side::Output), None);
    }

    #[test]
    fn the_ask_crosses_into_the_audio_layer_on_the_side_it_was_made() {
        // Both halves are `Option<String>`, so nothing but this catches a swap
        // — and a swap is silent until somebody wonders why picking a headset
        // muted their microphone.
        let chosen = both_chosen();
        let wanted = chosen.wanted();
        assert_eq!(wanted.capture, Some("o microfone"));
        assert_eq!(wanted.playback, Some("a caixa"));
    }
}

#[cfg(test)]
mod faixa_de_bitrate {
    use seele_audio::bitrate::{Controlador, FAIXAS_BPS};
    use seele_audio::codec::{DEFAULT_BITRATE_BPS, MAX_BITRATE_BPS, MIN_BITRATE_BPS};

    /// O padrão do codec é a faixa de cima do controlador.
    ///
    /// Os dois números moram em módulos diferentes e nada no tipo os obriga a
    /// concordar. Se divergirem, a primeira medida de rede boa «subiria» para um
    /// valor que já estava em vigor, e a primeira de rede ruim desceria a partir
    /// de outro lugar — o encoder e a malha discordando sobre onde a conversa
    /// começou, sem nada na tela que contradissesse.
    #[test]
    fn o_padrao_do_codec_e_a_faixa_de_cima() {
        assert_eq!(DEFAULT_BITRATE_BPS, FAIXAS_BPS[0]);
    }

    /// Nenhuma faixa cai fora do que o codec aceita.
    ///
    /// `VoiceEncoder::new` satura no intervalo permitido, calado. Uma faixa fora
    /// dele viraria outro bitrate na hora de codificar, e a malha passaria a
    /// mandar num número enquanto o encoder roda noutro — a pior forma de errar,
    /// porque a telemetria mostraria o valor certo.
    #[test]
    fn toda_faixa_cabe_no_que_o_codec_aceita() {
        for faixa in FAIXAS_BPS {
            assert!(
                (MIN_BITRATE_BPS..=MAX_BITRATE_BPS).contains(&faixa),
                "a faixa {faixa} está fora de {MIN_BITRATE_BPS}..={MAX_BITRATE_BPS}, \
                 e o encoder a trocaria em silêncio"
            );
        }
    }

    /// As faixas descem, e o piso é o da spec.
    #[test]
    fn as_faixas_vao_do_teto_ao_piso_da_spec() {
        assert_eq!(FAIXAS_BPS[0], MAX_BITRATE_BPS);
        assert_eq!(
            FAIXAS_BPS[FAIXAS_BPS.len() - 1],
            MIN_BITRATE_BPS,
            "a última faixa não é o piso que `specs/03-audio.md` declara"
        );
        for par in FAIXAS_BPS.windows(2) {
            assert!(
                par[0] > par[1],
                "as faixas não estão em ordem decrescente: {par:?}"
            );
        }
    }

    /// Um controlador recém-criado já concorda com o `Controls` recém-criado.
    #[test]
    fn o_controlador_nasce_no_mesmo_valor_que_o_encoder() {
        assert_eq!(Controlador::novo().bitrate_bps(), DEFAULT_BITRATE_BPS);
    }
}

#[cfg(test)]
mod controles_na_reabertura {
    //! O que **não** pode se perder quando a voz reabre num aparelho novo.
    //!
    //! Reabrir acontece de três jeitos — trocar de microfone, trocar de saída,
    //! e a reabertura automática quando o sistema troca o aparelho por baixo da
    //! sessão — e os três passam por `carregar_controles`. O guarda que existia
    //! para isto lia o texto-fonte da casca à procura da palavra `reopen`: ele
    //! prova que alguém a escreveu, e **nada** sobre o que sobrevive. Um
    //! `carregar_controles` que esquecesse o mudo passaria por ele inteiro.
    //!
    //! O item que machuca é o mudo: uma reabertura que o desliga sozinha põe no
    //! ar uma sala que estava calada, sem ninguém ter pedido.

    use super::{carregar_controles, Controls, Voice, VoiceMode, FRAME_SAMPLES};
    use std::sync::atomic::Ordering;

    #[test]
    fn os_controles_atravessam_a_reabertura() {
        let velho = Controls::novos();
        velho.muted.store(true, Ordering::Relaxed);
        velho.total_isolation.store(true, Ordering::Relaxed);
        velho.key_held.store(true, Ordering::Relaxed);
        velho
            .mode
            .store(VoiceMode::VoiceActivated.as_byte(), Ordering::Relaxed);
        velho.gains.lock().expect("ganhos").insert(7, 0.25);

        let novo = Controls::novos();
        carregar_controles(&velho, &novo);

        assert!(
            novo.muted.load(Ordering::Relaxed),
            "a reabertura desligou o mudo sozinha, que é pôr uma sala no ar"
        );
        assert!(
            novo.total_isolation.load(Ordering::Relaxed),
            "quem estava em Isolamento total voltou ouvindo todo mundo"
        );
        assert!(novo.key_held.load(Ordering::Relaxed));
        assert_eq!(
            novo.mode.load(Ordering::Relaxed),
            VoiceMode::VoiceActivated.as_byte(),
            "o modo do microfone voltou ao padrão"
        );
        assert_eq!(
            novo.gains.lock().expect("ganhos").get(&7).copied(),
            Some(0.25),
            "o volume que alguém ajustou para uma pessoa voltou ao padrão"
        );
    }

    /// A supressão e a sensibilidade atravessam a reabertura como o resto.
    ///
    /// Ficavam de fora da lista, e a pendência 52 é o que as torna visíveis: com
    /// a voz abrindo a cada entrada numa sala, a reabertura da reconexão e a
    /// troca de aparelho deixam de ser raras, e cada uma devolvia a redução de
    /// ruído inteira e a sensibilidade no padrão a quem tinha escolhido outra
    /// coisa — com a tela de F01 e F02 lendo da voz nova e mostrando o padrão
    /// como se fosse a escolha.
    #[test]
    fn a_supressao_e_a_sensibilidade_atravessam_a_reabertura() {
        let velho = Controls::novos();
        velho.supressao.store(250, Ordering::Relaxed);
        velho
            .abertura_dbfs_milesimos
            .store(-42_000, Ordering::Relaxed);

        let novo = Controls::novos();
        carregar_controles(&velho, &novo);

        assert_eq!(
            novo.supressao.load(Ordering::Relaxed),
            250,
            "a reabertura devolveu a redução de ruído inteira a quem a tinha \
             baixado, e a tela de F02 passa a mostrar o padrão como escolha"
        );
        assert_eq!(
            novo.abertura_dbfs_milesimos.load(Ordering::Relaxed),
            -42_000,
            "a reabertura devolveu a sensibilidade ao padrão: quem calibrou o \
             portão de F01 volta abrindo com o ventilador"
        );
    }

    /// O volume e o mudo do som da tela atravessam a reabertura. M-2 do lote V.
    ///
    /// Ficavam de fora da lista: trocar de microfone ou de saída no meio de uma
    /// transmissão devolvia o som dela a 100 e audível a quem o tinha calado.
    #[test]
    fn o_som_da_tela_atravessa_a_reabertura() {
        let velho = Controls::novos();
        velho.volume_da_tela.store(300, Ordering::Relaxed);
        velho.tela_calada.store(true, Ordering::Relaxed);

        let novo = Controls::novos();
        carregar_controles(&velho, &novo);

        assert_eq!(
            novo.volume_da_tela.load(Ordering::Relaxed),
            300,
            "a troca de aparelho devolveu o som da transmissão a 100 a quem o tinha \
             baixado"
        );
        assert!(
            novo.tela_calada.load(Ordering::Relaxed),
            "a troca de aparelho devolveu audível o som da transmissão que a pessoa tinha \
             calado"
        );
    }

    #[test]
    fn o_relogio_de_midia_continua_dois_quadros_a_frente() {
        // O defeito que calava a pessoa do outro lado: um caminho novo sobre o
        // mesmo `ssrc` contando do zero é descartado inteiro por quem recebe. E o
        // que atrasava quem ouvia: um pulo de um segundo com a sequência andando
        // um só, lido como pausa e tocado como silêncio com a voz esperando.
        let (seq, carimbo) = Voice::salto_do_relogio(4_000, 1_000_000);
        let quadro = FRAME_SAMPLES as u32;
        assert!(
            carimbo > 1_000_000,
            "o caminho novo não pode contar de trás do velho"
        );
        assert_eq!(
            carimbo - 1_000_000,
            2 * quadro,
            "o pulo é de dois quadros: cobre o quadro em voo do caminho velho, e não \
             um segundo que quem ouve tocaria como silêncio"
        );
        assert_eq!(
            u32::from(seq - 4_000) * quadro,
            carimbo - 1_000_000,
            "a sequência anda o mesmo que o carimbo, em quadros: senão quem ouve lê \
             o vão como pausa de quem fala, e não como um quadro perdido"
        );
    }
}

/// O dimensionamento do aparelho recém-aberto, que é a outra metade da troca.
///
/// Reabrir no aparelho certo e seguir tocando com as medidas do anterior é
/// trocar um defeito por outro: o som sai, mas rápido ou devagar para sempre.
/// Estes guardas provam que as medidas seguem o aparelho de agora, e que o que
/// estava a caminho no aparelho de antes não é despejado no novo.
#[cfg(test)]
mod dimensoes_do_aparelho {
    use super::{
        dimensoes_ou_dizer_que_nao_ha, esvaziar_o_que_era_do_antigo, recomecar_no_aparelho_novo,
        Dimensoes, EstadoDoAparelho, EstadoDoAudio, Instant, Mutex, PlayoutClock,
    };
    use seele_audio::{FRAME_MS, SAMPLE_RATE_HZ};
    use std::time::Duration;

    /// Um painel de sessão que a interface leria como normalidade.
    fn painel_de_quem_estava_ouvindo() -> Mutex<EstadoDoAudio> {
        Mutex::new(EstadoDoAudio {
            estado: EstadoDoAparelho::Funcionando,
            ..EstadoDoAudio::default()
        })
    }

    #[test]
    fn as_medidas_seguem_o_aparelho_de_agora_e_nao_o_de_antes() {
        // Um fone de 48 kHz com anel de 20 ms, e depois um de 44,1 kHz com anel
        // maior — o caso comum de trocar fone de USB por saída embutida.
        let antes = Dimensoes::do_aparelho(48_000, 48_000, 960)
            .expect("48 kHz dos dois lados é o caso mais simples que existe");
        let depois = Dimensoes::do_aparelho(44_100, 44_100, 4_410)
            .expect("44,1 kHz é taxa de aparelho de verdade, não de exceção");

        assert_eq!(depois.para_o_laco.from_hz(), 44_100);
        assert_eq!(depois.para_o_laco.to_hz(), SAMPLE_RATE_HZ);
        assert_eq!(depois.para_o_aparelho.from_hz(), SAMPLE_RATE_HZ);
        assert_eq!(
            depois.para_o_aparelho.to_hz(),
            44_100,
            "o reamostrador de saída ficou na taxa do aparelho anterior; a voz \
             sai acelerada enquanto a sessão durar"
        );
        assert_eq!(depois.anel, 4_410);
        assert_ne!(
            depois.ritmo.target_samples(),
            antes.ritmo.target_samples(),
            "a malha do anel ficou com a medida do aparelho anterior; ela vai \
             mirar uma profundidade que este anel não tem"
        );
    }

    #[test]
    fn uma_taxa_que_o_reamostrador_recusa_nao_vira_laco() {
        // Zero não é aparelho: é o que sobra quando a descrição do dispositivo
        // vem vazia. Melhor não abrir laço nenhum do que dividir por ela.
        assert!(Dimensoes::do_aparelho(0, 48_000, 960).is_none());
        assert!(Dimensoes::do_aparelho(48_000, 0, 960).is_none());
    }

    #[test]
    fn o_aparelho_cuja_taxa_e_recusada_nao_fica_na_tela_como_funcionando() {
        let painel = painel_de_quem_estava_ouvindo();

        let dimensoes = dimensoes_ou_dizer_que_nao_ha(&painel, 0, 48_000, 960);

        assert!(dimensoes.is_none(), "não há laço possível com taxa zero");
        assert_eq!(
            painel.lock().expect("painel só é travado aqui").estado,
            EstadoDoAparelho::Perdido,
            "o laço vai encerrar e a tela continua dizendo que está tudo              funcionando; a pessoa fica sem som nenhum sem nada que explique"
        );
    }

    #[test]
    fn o_aparelho_que_o_laco_aceita_nao_e_anunciado_como_perdido() {
        let painel = painel_de_quem_estava_ouvindo();

        let dimensoes = dimensoes_ou_dizer_que_nao_ha(&painel, 44_100, 48_000, 960);

        assert!(dimensoes.is_some(), "44,1 kHz de entrada é aparelho comum");
        assert_eq!(
            painel.lock().expect("painel só é travado aqui").estado,
            EstadoDoAparelho::Funcionando,
            "um aparelho que abriu e serve foi anunciado como perdido"
        );
    }

    #[test]
    fn o_que_estava_a_caminho_do_aparelho_antigo_nao_toca_no_novo() {
        let (mut pendentes, mut capturadas) = (vec![0.1_f32; 480], vec![0.2_f32; 240]);
        let (mut em_48k, mut para_o_aparelho) = (vec![0.3_f32; 960], vec![0.4_f32; 120]);

        esvaziar_o_que_era_do_antigo([
            &mut pendentes,
            &mut capturadas,
            &mut em_48k,
            &mut para_o_aparelho,
        ]);

        for resto in [&pendentes, &capturadas, &em_48k, &para_o_aparelho] {
            assert!(
                resto.is_empty(),
                "restou amostra da taxa do aparelho anterior para tocar no novo; \
                 é um estalo no primeiro instante do fone que a pessoa acabou de pôr"
            );
        }
    }

    /// A volta inteira em que o aparelho mudou, e não cada peça dela.
    ///
    /// Redimensionar, esvaziar e reacertar o relógio têm guarda cada um acima.
    /// O que este prova é a **ordem entre os três** numa só troca: é ela que a
    /// pessoa ouve, e era ela que só existia dentro do laço, onde nenhum teste
    /// chegava.
    #[test]
    fn a_troca_redimensiona_esvazia_e_reacerta_o_relogio_na_mesma_volta() {
        let painel = painel_de_quem_estava_ouvindo();
        let (mut pendentes, mut capturadas) = (vec![0.1_f32; 480], vec![0.2_f32; 240]);
        let (mut em_48k, mut para_o_aparelho) = (vec![0.3_f32; 960], vec![0.4_f32; 120]);

        // O relógio vinha em compasso e a reabertura custou meio segundo, que é
        // o preço normal de abrir um endpoint.
        let partida = Instant::now();
        let mut relogio = PlayoutClock::new(partida, FRAME_MS);
        relogio.due(partida);
        let depois_da_troca = partida + Duration::from_millis(520);

        let novas = recomecar_no_aparelho_novo(
            &painel,
            44_100,
            44_100,
            4_410,
            [
                &mut pendentes,
                &mut capturadas,
                &mut em_48k,
                &mut para_o_aparelho,
            ],
            &mut relogio,
            depois_da_troca,
        )
        .expect("44,1 kHz dos dois lados é aparelho de verdade");

        assert_eq!(
            novas.para_o_aparelho.to_hz(),
            44_100,
            "as medidas ficaram nas do aparelho anterior; a voz sai acelerada \
             enquanto a sessão durar"
        );
        assert_eq!(novas.anel, 4_410);
        for resto in [&pendentes, &capturadas, &em_48k, &para_o_aparelho] {
            assert!(
                resto.is_empty(),
                "restou amostra da taxa de antes para tocar no aparelho novo"
            );
        }
        assert_eq!(
            relogio.due(depois_da_troca),
            1,
            "o compasso recomeçou num despejo de reposição em vez de um quadro"
        );
        assert_eq!(
            relogio.metrics().resyncs,
            0,
            "a pausa de reabrir o aparelho foi contada como máquina travada"
        );
        assert_eq!(
            painel.lock().expect("painel só é travado aqui").estado,
            EstadoDoAparelho::Funcionando,
            "o aparelho novo abriu e serve, e a tela o anuncia como perdido"
        );
    }

    #[test]
    fn o_aparelho_novo_que_o_reamostrador_recusa_encerra_a_volta_sem_mexer_em_nada() {
        // Taxa zero é o que sobra quando a descrição do dispositivo vem vazia.
        // Aqui o laço acaba nesta volta: não há o que esvaziar nem relógio a
        // reacertar, e o que **não** pode faltar é a tela dizer a verdade.
        let painel = painel_de_quem_estava_ouvindo();
        let (mut pendentes, mut capturadas) = (vec![0.1_f32; 480], vec![0.2_f32; 240]);
        let (mut em_48k, mut para_o_aparelho) = (vec![0.3_f32; 960], vec![0.4_f32; 120]);

        let partida = Instant::now();
        let mut relogio = PlayoutClock::new(partida, FRAME_MS);

        let novas = recomecar_no_aparelho_novo(
            &painel,
            0,
            48_000,
            960,
            [
                &mut pendentes,
                &mut capturadas,
                &mut em_48k,
                &mut para_o_aparelho,
            ],
            &mut relogio,
            partida,
        );

        assert!(novas.is_none(), "não há laço possível com taxa zero");
        assert_eq!(
            painel.lock().expect("painel só é travado aqui").estado,
            EstadoDoAparelho::Perdido,
            "o laço vai encerrar e a tela continua dizendo que está tudo \
             funcionando; a pessoa fica sem som nenhum sem nada que explique"
        );
    }
}

#[cfg(test)]
mod silencio_digital {
    //! F1-microfone-macos, parte (1): o microfone que entrega **zero exato**.
    //!
    //! Os quadros são sintéticos e do tamanho dos do laço — 20 ms a 48 kHz —, e
    //! o detector é o mesmo que o laço de captura chama sobre `bruto`.

    use super::{SilencioDigital, QUADROS_ATE_O_SILENCIO_DIGITAL};
    use seele_audio::FRAME_SAMPLES;

    /// Três segundos de quadros de 20 ms.
    const TRES_SEGUNDOS: u32 = 150;

    fn zeros() -> Vec<f32> {
        vec![0.0; FRAME_SAMPLES]
    }

    /// Um ruído de −90 dBFS: baixo demais para alguém ouvir, e diferente de
    /// zero em toda amostra. É o piso de um microfone de verdade numa sala
    /// quieta, e não o que um sistema que bloqueia o microfone entrega.
    fn ruido_a_menos_90_dbfs(quadro: u32) -> Vec<f32> {
        let amplitude = 10_f32.powf(-90.0 / 20.0);
        (0..FRAME_SAMPLES)
            .map(|i| {
                let sinal = if (i + quadro as usize).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                sinal * amplitude
            })
            .collect()
    }

    #[test]
    fn tres_segundos_por_quadro_de_vinte_milissegundos() {
        assert_eq!(
            QUADROS_ATE_O_SILENCIO_DIGITAL, TRES_SEGUNDOS,
            "o prazo do silêncio digital deixou de ser 3 s de quadros de 20 ms"
        );
    }

    #[test]
    fn tres_segundos_de_zero_exato_marcam_e_nenhum_antes() {
        let mut detector = SilencioDigital::default();
        for quadro in 1..TRES_SEGUNDOS {
            assert!(
                !detector.observar(&zeros(), false),
                "o silêncio digital foi dito com {quadro} quadros, antes dos 3 s: \
                 um microfone que só abriu calado acende a faixa à toa"
            );
        }
        assert!(
            detector.observar(&zeros(), false),
            "três segundos de zero exato com o microfone aberto e sem mudo não \
             marcaram: quem tem o microfone bloqueado pelo sistema fala para \
             ninguém, e a tela não diz nada"
        );
        assert!(detector.marcado(), "o detector marcou e não guardou");
    }

    #[test]
    fn ruido_a_menos_90_dbfs_nao_e_silencio_digital() {
        let mut detector = SilencioDigital::default();
        for quadro in 0..TRES_SEGUNDOS * 2 {
            assert!(
                !detector.observar(&ruido_a_menos_90_dbfs(quadro), false),
                "um ruído de −90 dBFS foi tomado por silêncio digital: um microfone \
                 de verdade numa sala quieta acende a faixa do macOS bloqueando"
            );
        }
    }

    #[test]
    fn uma_unica_amostra_diferente_de_zero_recomeca_a_conta() {
        let mut detector = SilencioDigital::default();
        for quadro in 0..TRES_SEGUNDOS {
            let mut bruto = zeros();
            if quadro == TRES_SEGUNDOS / 2 {
                if let Some(amostra) = bruto.get_mut(FRAME_SAMPLES / 3) {
                    *amostra = 1.0e-9;
                }
            }
            assert!(
                !detector.observar(&bruto, false),
                "uma amostra diferente de zero no meio dos 3 s não recomeçou a conta: \
                 o detector mede «quase zero», e não o zero exato do bloqueio"
            );
        }
    }

    /// M-1 do lote V: a subida do silêncio digital vai ao `seele.log`, uma vez
    /// por subida.
    ///
    /// Ela só alimentava a telemetria, e a frase da tela só existe no macOS: no
    /// Windows e no Linux, quem falava para ninguém não deixava rastro no log
    /// que manda pelo COPIAR DIAGNÓSTICO. Uma linha por quadro, por outro lado,
    /// seriam cinquenta por segundo.
    #[test]
    fn a_subida_do_silencio_digital_vai_ao_log_uma_vez_por_subida() {
        let rastro = crate::rastro_de_teste::Rastro::a_partir_de(tracing::Level::WARN);
        let _guarda = tracing::subscriber::set_default(rastro.clone());
        let avisos = || {
            rastro
                .linhas()
                .iter()
                .filter(|linha| linha.starts_with("WARN") && linha.contains("silêncio digital"))
                .count()
        };

        let mut detector = SilencioDigital::default();
        for _ in 0..TRES_SEGUNDOS * 2 {
            detector.observar(&zeros(), false);
        }
        assert_eq!(
            avisos(),
            1,
            "seis segundos de zero exato deixaram {} linhas no `seele.log`, e eram uma: \
             sem ela, quem fala para ninguém no Windows e no Linux não deixa rastro; com \
             uma por quadro, o log se enche. Rastro: {:?}",
            avisos(),
            rastro.linhas()
        );

        // O sinal volta, e o zero exato volta depois: é outra subida.
        detector.observar(&ruido_a_menos_90_dbfs(0), false);
        for _ in 0..TRES_SEGUNDOS {
            detector.observar(&zeros(), false);
        }
        assert_eq!(
            avisos(),
            2,
            "a segunda subida do silêncio digital não foi ao `seele.log`: o log diz só a \
             primeira vez que o microfone parou. Rastro: {:?}",
            rastro.linhas()
        );
    }

    #[test]
    fn com_o_microfone_mudo_nao_conta() {
        let mut detector = SilencioDigital::default();
        for _ in 0..TRES_SEGUNDOS * 2 {
            assert!(
                !detector.observar(&zeros(), true),
                "o silêncio digital foi dito com o microfone mudo: o detector só \
                 conta com o microfone aberto e não mudo"
            );
        }
    }

    #[test]
    fn o_sinal_que_volta_apaga_a_marca() {
        let mut detector = SilencioDigital::default();
        for _ in 0..TRES_SEGUNDOS {
            detector.observar(&zeros(), false);
        }
        assert!(
            detector.marcado(),
            "três segundos de zero exato não marcaram"
        );
        assert!(
            !detector.observar(&ruido_a_menos_90_dbfs(0), false),
            "o microfone voltou a entregar sinal e a marca ficou acesa: a faixa diz \
             que o macOS bloqueia um microfone que já funciona"
        );
        // E o mudo também apaga: com ele, nada é dito.
        for _ in 0..TRES_SEGUNDOS {
            detector.observar(&zeros(), false);
        }
        assert!(
            !detector.observar(&zeros(), true),
            "o mudo não apagou a marca do silêncio digital"
        );
    }
}

#[cfg(test)]
mod jitter_de_chegada {
    //! **O jitter de chegada sai do caminho de recepção** (achado da M3 da API
    //! 6, 10/10/2026: na 0.16 o `snapshot.telemetry.jitter_ms` deu zero exato
    //! em todas as amostras com voz, e na 0.15.1, com o mesmo falante, a
    //! mediana era 1 ms).
    //!
    //! O `pipeline` não roda em teste (um aparelho do `cpal` e uma conexão
    //! QUIC), e por isso este teste repete as instruções do laço que levam um
    //! datagrama até a telemetria: a tabela de quem fala, o buffer de jitter
    //! de cada fonte e a lista de fontes da telemetria. O
    //! [`a_replica_e_o_laco_de_hoje`] confere que cada instrução repetida está
    //! no `pipeline`, com o mesmo texto. Do outro lado, o `seele-ffi` prova que
    //! um jitter de chegada na telemetria chega à tela (`medir_a_volta`).
    use super::{ler_o_datagrama, CabecalhosRecusados, Fala, Sobressaltos, Source, TabelaDeFontes};
    use seele_audio::codec::VoiceDecoder;
    use seele_audio::drift::DriftTracker;
    use seele_audio::jitter::{JitterBuffer, JitterConfig};
    use seele_audio::telemetry::{AudioTelemetry, LocalTelemetry, SourceTelemetry};
    use seele_audio::SAMPLE_RATE_HZ;
    use seele_proto::{MediaHeader, HEADER_LEN};

    const EU: u32 = 5;
    const ANA: u32 = 7;

    /// Cem datagramas de 20 ms da Ana, cada um chegando com um atraso de 0 a
    /// 4,5 ms, como numa rede de verdade, com `primeiro_byte` no lugar do
    /// número do cabeçalho; e a telemetria que o laço montaria depois deles.
    fn telemetria_depois_de_uma_fala(primeiro_byte: u8) -> AudioTelemetry {
        let mut sources: TabelaDeFontes<Source> = TabelaDeFontes::nova(EU);
        let mut recusados = CabecalhosRecusados::default();
        for quadro in 0..100_u16 {
            let arrival_ms = f64::from(quadro) * 20.0 + f64::from(quadro % 4) * 1.5;
            let mut bytes = vec![0_u8; HEADER_LEN + 3];
            MediaHeader {
                ssrc: ANA,
                seq: quadro,
                timestamp: u32::from(quadro) * 960,
            }
            .encode_datagram(&[0xF8, 0xFF, 0xFE], &mut bytes)
            .expect("um datagrama");
            bytes[0] = primeiro_byte;
            // As instruções do laço, na ordem dele.
            let Some((header, payload)) = ler_o_datagrama(&bytes, &mut recusados) else {
                continue;
            };
            let Some(source) = sources.chegou(header.ssrc, arrival_ms, || {
                VoiceDecoder::new().ok().map(|decoder| Source {
                    buffer: JitterBuffer::new(JitterConfig::default()),
                    drift: DriftTracker::new(),
                    decoder,
                    recuperados_por_fec: 0,
                    sobressaltos: Sobressaltos::novo(),
                    fala: Fala::nova(),
                })
            }) else {
                continue;
            };
            let sent_ms = f64::from(header.timestamp) / f64::from(SAMPLE_RATE_HZ) * 1000.0;
            source.drift.observe(arrival_ms - sent_ms, arrival_ms);
            source
                .buffer
                .push(header.seq, header.timestamp, arrival_ms, payload.to_vec());
        }
        AudioTelemetry {
            local: LocalTelemetry::default(),
            sources: sources
                .iter()
                .map(|(de_quem, source)| {
                    SourceTelemetry::assemble(de_quem, source.buffer.metrics())
                })
                .collect(),
        }
    }

    /// **Uma fonte com chegada variada deixa um jitter de chegada na
    /// telemetria**, diferente de zero: é o número que vai para a tela.
    ///
    /// Com o primeiro byte do falante da M3 (o número do protocolo), este
    /// teste reprova do jeito que a M3 viu: a Ana não chega à lista de
    /// fontes, e o jitter fica no zero inicial.
    #[test]
    fn uma_fonte_com_chegada_variada_deixa_o_jitter_de_chegada_na_telemetria() {
        let telemetria = telemetria_depois_de_uma_fala(seele_proto::MEDIA_HEADER_VERSION);
        assert_eq!(
            telemetria.sources.len(),
            1,
            "a Ana não chegou à lista de fontes da telemetria"
        );
        let chegada = telemetria
            .worst_arrival_jitter_ms()
            .expect("uma fonte na telemetria");
        assert!(
            chegada > 0.5,
            "a chegada variou de 0 a 4,5 ms e o jitter de chegada deu {chegada} ms"
        );
    }

    /// Cada instrução repetida acima está no `pipeline`, com o mesmo texto.
    #[test]
    fn a_replica_e_o_laco_de_hoje() {
        let fonte = include_str!("voice.rs");
        let laco = fonte
            .split_once("\nasync fn pipeline(")
            .expect("o `pipeline`")
            .1
            .split_once("\n}\n")
            .expect("o fim do `pipeline`")
            .0;
        for exigido in [
            "let Some((header, payload)) = ler_o_datagrama(&bytes, &mut recusados) else {",
            "let Some(source) = sources.chegou(header.ssrc, arrival_ms, || {",
            "buffer: JitterBuffer::new(JitterConfig::default()),",
            "let sent_ms = f64::from(header.timestamp) / f64::from(SAMPLE_RATE_HZ) * 1000.0;",
            "source.drift.observe(arrival_ms - sent_ms, arrival_ms);",
            ".push(header.seq, header.timestamp, arrival_ms, payload.to_vec());",
            "SourceTelemetry::assemble(de_quem, source.buffer.metrics())",
        ] {
            assert!(
                laco.contains(exigido),
                "o `pipeline` não tem mais `{exigido}`, e este teste repete um laço que não existe"
            );
        }
    }
}

#[cfg(test)]
mod cabecalhos_recusados {
    //! **O laço conta e diz o cabeçalho que recusa** (achado da M3 da API 6,
    //! 10/10/2026). O `pipeline` não roda em teste, mas a leitura do
    //! datagrama é a função que ele chama, [`super::ler_o_datagrama`], e o
    //! [`o_laco_le_por_ela`] confere que ele não lê de outro jeito.
    use super::{ler_o_datagrama, CabecalhosRecusados};
    use seele_proto::{MediaHeader, HEADER_LEN, MEDIA_HEADER_VERSION};

    fn datagrama(versao: u8) -> Vec<u8> {
        let mut saida = vec![0_u8; HEADER_LEN + 3];
        MediaHeader {
            ssrc: 7,
            seq: 1,
            timestamp: 960,
        }
        .encode_datagram(&[0xF8, 0xFF, 0xFE], &mut saida)
        .expect("um datagrama");
        saida[0] = versao;
        saida
    }

    /// **Um datagrama de outra versão é recusado e contado**, e um certo
    /// passa sem contar nada.
    #[test]
    fn o_cabecalho_de_outra_versao_e_contado_e_o_certo_passa() {
        let mut recusados = CabecalhosRecusados::default();
        let do_protocolo = datagrama(seele_proto::PROTOCOL_VERSION);
        assert!(ler_o_datagrama(&do_protocolo, &mut recusados).is_none());
        assert!(ler_o_datagrama(&do_protocolo, &mut recusados).is_none());
        assert_eq!(
            recusados.versao, 2,
            "o laço recusou dois cabeçalhos de outra versão e contou {}",
            recusados.versao
        );
        let certo = datagrama(MEDIA_HEADER_VERSION);
        assert!(ler_o_datagrama(&certo, &mut recusados).is_some());
        assert_eq!(
            recusados.total(),
            2,
            "um cabeçalho certo foi contado como recusado"
        );
        assert!(ler_o_datagrama(&[1, 2, 3], &mut recusados).is_none());
        assert_eq!(recusados.curtos, 1);
    }

    /// O laço lê o datagrama por ela, e leva a conta à telemetria.
    #[test]
    fn o_laco_le_por_ela() {
        let fonte = include_str!("voice.rs");
        let laco = fonte
            .split_once("\nasync fn pipeline(")
            .expect("o `pipeline`")
            .1
            .split_once("\n}\n")
            .expect("o fim do `pipeline`")
            .0;
        assert!(
            laco.contains("ler_o_datagrama(&bytes, &mut recusados)")
                && laco.contains(".with_cabecalhos_recusados(recusados)"),
            "o laço deixou de ler o datagrama por `ler_o_datagrama`, ou de levar a conta à telemetria"
        );
        assert!(
            !laco.contains(concat!("MediaHeader::", "decode(")),
            "o laço voltou a ler o cabeçalho por conta própria, e a recusa volta a ser calada"
        );
    }
}

#[cfg(test)]
mod a_conta_cai_depois_do_aparelho {
    //! A conta das vozes vivas só cai **depois** de o aparelho ser solto, nos
    //! três caminhos do `around`: o laço que usa o aparelho e termina, o runtime
    //! que não sobe (o guarda cai com o aparelho dentro) e a thread que não nasce
    //! (a closure cai com o guarda dentro). O aparelho de mentira daqui anota, no
    //! instante em que cai, quantas vozes a conta ainda dizia.

    use super::{vozes_vivas, AparelhoContado};
    use std::sync::{Arc, Mutex};

    /// A conta é do processo: um teste por vez, e cada um mede contra a base
    /// que leu com a vez na mão. Em paralelo, a conta de um teste seguraria a
    /// do outro, e o guarda passaria com a ordem invertida.
    fn vez() -> std::sync::MutexGuard<'static, ()> {
        static VEZ: Mutex<()> = Mutex::new(());
        VEZ.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Um aparelho que anota a conta no instante em que é solto.
    struct Aparelho(Arc<Mutex<Option<usize>>>);

    impl Drop for Aparelho {
        fn drop(&mut self) {
            *self.0.lock().expect("a anotação") = Some(vozes_vivas());
        }
    }

    fn aparelho() -> (Aparelho, Arc<Mutex<Option<usize>>>) {
        let visto = Arc::new(Mutex::new(None));
        (Aparelho(Arc::clone(&visto)), visto)
    }

    fn conta_quando_caiu(visto: &Arc<Mutex<Option<usize>>>) -> usize {
        visto
            .lock()
            .expect("a anotação")
            .expect("o aparelho não caiu")
    }

    /// O runtime que não sobe: o guarda cai com o aparelho dentro.
    #[test]
    fn com_o_aparelho_dentro_a_conta_cai_depois_dele() {
        let _vez = vez();
        let base = vozes_vivas();
        let (io, visto) = aparelho();
        let guarda = AparelhoContado::novo(io);
        drop(guarda);
        assert_eq!(
            conta_quando_caiu(&visto),
            base + 1,
            "a conta já dizia que não havia voz quando o aparelho ainda estava aberto"
        );
        assert_eq!(vozes_vivas(), base, "o guarda caiu e a conta não desceu");
    }

    /// O fim normal: o laço tira o aparelho, solta-o, e o guarda vazio
    /// desconta depois.
    #[test]
    fn com_o_aparelho_tirado_a_conta_espera_o_guarda() {
        let _vez = vez();
        let base = vozes_vivas();
        let (io, visto) = aparelho();
        let mut guarda = AparelhoContado::novo(io);
        let tirado = guarda.tirar().expect("o aparelho");
        drop(tirado);
        assert_eq!(conta_quando_caiu(&visto), base + 1);
        drop(guarda);
        assert_eq!(vozes_vivas(), base);
    }

    /// A thread que não nasce: a closure, com o guarda dentro, cai sem rodar.
    #[test]
    fn na_closure_que_nunca_roda_a_conta_cai_depois_do_aparelho() {
        let _vez = vez();
        let base = vozes_vivas();
        let (io, visto) = aparelho();
        let guarda = AparelhoContado::novo(io);
        let closure = move || {
            let _ = &guarda;
        };
        drop(closure);
        assert_eq!(conta_quando_caiu(&visto), base + 1);
        assert_eq!(vozes_vivas(), base);
    }
}

#[cfg(test)]
mod a_ancora_do_relogio {
    use super::{partida_ancorada, AncoraDoRelogio};
    use seele_audio::jitter::ts_delta;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    /// **Um relógio de parede que recua uma hora entre duas vozes do mesmo
    /// processo não faz a segunda partir atrás da primeira**: ela parte à
    /// frente pelo `Instant` que passou, e não pela parede.
    #[test]
    fn um_relogio_de_parede_que_recua_nao_faz_a_voz_nova_partir_atras() {
        let ancora: OnceLock<AncoraDoRelogio> = OnceLock::new();
        let comeco = Instant::now();
        let parede = Duration::from_secs(1_792_910_000);
        let (_, primeira) = partida_ancorada(&ancora, || parede, comeco);
        // 80 s depois, o NTP recuou a parede uma hora.
        let (_, segunda) = partida_ancorada(
            &ancora,
            || parede + Duration::from_secs(80) - Duration::from_secs(3_600),
            comeco + Duration::from_secs(80),
        );
        assert_eq!(
            ts_delta(segunda, primeira),
            80 * 48_000,
            "a segunda voz não partiu 80 s à frente da primeira"
        );
    }
}

#[cfg(test)]
mod fec_no_receptor {
    //! **O lugar que faltou sai do FEC, e não do PLC** (ADR 0070), pelo mesmo
    //! `Source::tocar_um_lugar` que o `pipeline` chama, com o libopus real.

    use super::Source;
    use seele_audio::codec::{tem_lbrr, VoiceDecoder, VoiceEncoder};
    use seele_audio::drift::DriftTracker;
    use seele_audio::jitter::{JitterBuffer, JitterConfig};
    use seele_audio::{FRAME_SAMPLES, SAMPLE_RATE_HZ};

    /// Fala sintética: harmônicos de uma fundamental que varia, com uma
    /// formante e um envelope de sílaba. Um tom puro o Opus pode tratar como
    /// música, e aí não há LBRR.
    fn fala(quadros: usize) -> Vec<Vec<f32>> {
        let taxa = SAMPLE_RATE_HZ as f32;
        let mut fase = 0.0_f32;
        (0..quadros)
            .map(|quadro| {
                (0..FRAME_SAMPLES)
                    .map(|indice| {
                        #[allow(clippy::cast_precision_loss, reason = "segundos de bancada")]
                        let tempo = (quadro * FRAME_SAMPLES + indice) as f32 / taxa;
                        let fundamental =
                            140.0 + 30.0 * (tempo * 2.1 * std::f32::consts::TAU).sin();
                        fase += fundamental / taxa;
                        let valor: f32 = (1..=24_u8)
                            .map(|harmonico| {
                                let frequencia = fundamental * f32::from(harmonico);
                                let formante =
                                    (-((frequencia - 700.0) / 250.0).powi(2)).exp() + 0.05;
                                formante
                                    * (fase * f32::from(harmonico) * std::f32::consts::TAU).sin()
                                    / f32::from(harmonico).sqrt()
                            })
                            .sum();
                        valor * (0.55 + 0.45 * (tempo * 4.0 * std::f32::consts::TAU).sin()) * 0.12
                    })
                    .collect()
            })
            .collect()
    }

    fn snr_db(referencia: &[f32], teste: &[f32]) -> f64 {
        let sinal: f64 = referencia.iter().map(|a| f64::from(*a).powi(2)).sum();
        let ruido: f64 = referencia
            .iter()
            .zip(teste)
            .map(|(a, b)| f64::from(a - b).powi(2))
            .sum();
        10.0 * (sinal.max(1e-12) / ruido.max(1e-12)).log10()
    }

    fn fonte() -> Source {
        Source {
            buffer: JitterBuffer::new(JitterConfig::default()),
            drift: DriftTracker::new(),
            decoder: VoiceDecoder::new().expect("decoder"),
            recuperados_por_fec: 0,
            sobressaltos: seele_audio::sobressaltos::Sobressaltos::novo(),
            fala: seele_audio::fala::Fala::nova(),
        }
    }

    /// Os pacotes de uma fala, e o primeiro índice, a partir de `de`, cujos
    /// `rajada` pacotes seguintes ao buraco tenham o último seguido de um com
    /// LBRR.
    fn pacotes_e_buraco(de: usize, rajada: usize) -> (Vec<Vec<u8>>, usize) {
        let mut encoder = VoiceEncoder::with_defaults().expect("voz");
        let pacotes: Vec<Vec<u8>> = fala(80)
            .iter()
            .map(|quadro| encoder.encode(quadro).expect("encode"))
            .collect();
        let inicio = (de..pacotes.len() - rajada - 1)
            .find(|inicio| tem_lbrr(&pacotes[inicio + rajada]))
            .expect("um pacote com LBRR depois do buraco");
        (pacotes, inicio)
    }

    /// Toca a fala em tempo real, um pacote chegando por tique, sem os
    /// `perdidos`, com `adiante` pacotes chegados antes do primeiro tique (a
    /// profundidade da fila além do quadro da vez). Devolve o que cada tique
    /// tocou.
    fn tocar(
        fonte: &mut Source,
        pacotes: &[Vec<u8>],
        perdidos: &[usize],
        adiante: usize,
    ) -> Vec<Option<Vec<f32>>> {
        let chegar = |fonte: &mut Source, indice: usize| {
            if indice < pacotes.len() && !perdidos.contains(&indice) {
                let seq = u16::try_from(indice).expect("seq");
                let carimbo = u32::try_from(indice * FRAME_SAMPLES).expect("carimbo");
                #[allow(clippy::cast_precision_loss, reason = "segundos de bancada")]
                let chegada = indice as f64 * 20.0;
                fonte
                    .buffer
                    .push(seq, carimbo, chegada, pacotes[indice].clone());
            }
        };
        for indice in 0..adiante {
            chegar(fonte, indice);
        }
        (adiante..pacotes.len())
            .map(|indice| {
                chegar(fonte, indice);
                fonte.tocar_um_lugar()
            })
            .collect()
    }

    #[test]
    fn uma_perda_isolada_sai_do_fec_e_nao_do_plc() {
        let (pacotes, perdido) = pacotes_e_buraco(20, 1);

        // A referência: tudo chegou.
        let mut sem_perda = fonte();
        let certo = tocar(&mut sem_perda, &pacotes, &[], 0);
        assert_eq!(
            sem_perda.recuperados_por_fec, 0,
            "nada faltou e o FEC contou"
        );

        let mut com_perda = fonte();
        let tocado = tocar(&mut com_perda, &pacotes, &[perdido], 0);
        assert_eq!(com_perda.recuperados_por_fec, 1);
        assert_eq!(
            com_perda.buffer.metrics().frames_concealed,
            1,
            "a perda segue contada"
        );

        // O lugar do perdido, nos dois: o tique que o tocou é o mesmo.
        let lugar = certo
            .iter()
            .zip(&tocado)
            .position(|(a, b)| a.is_some() && a != b)
            .expect("o lugar que mudou");
        let certo = certo[lugar].as_ref().expect("referência");
        let refeito = tocado[lugar].as_ref().expect("refeito");

        // O que o PLC teria inventado no mesmo lugar, com o mesmo passado.
        let mut plc = VoiceDecoder::new().expect("decoder");
        for pacote in &pacotes[..perdido] {
            plc.decode(pacote).expect("decode");
        }
        let inventado = plc.conceal().expect("plc");

        let pelo_fec = snr_db(certo, refeito);
        let pelo_plc = snr_db(certo, &inventado);
        assert!(
            pelo_fec >= 10.0 && pelo_fec >= pelo_plc + 6.0,
            "o lugar perdido saiu a {pelo_fec:.1} dB; o PLC daria {pelo_plc:.1} dB"
        );
    }

    /// Numa rajada de dois achada com a fila funda, só o último lugar tem o
    /// pacote seguinte na fila: o primeiro é PLC, e o segundo, que o buffer
    /// manda **calar**, sai do FEC.
    #[test]
    fn numa_rajada_o_lugar_que_o_buffer_manda_calar_sai_do_fec() {
        let (pacotes, inicio) = pacotes_e_buraco(20, 2);
        let mut sem_perda = fonte();
        let certo = tocar(&mut sem_perda, &pacotes, &[], 2);
        let mut com_perda = fonte();
        let tocado = tocar(&mut com_perda, &pacotes, &[inicio, inicio + 1], 2);

        // Um lugar ocultado (sem o pacote seguinte: PLC) e um calado (com ele:
        // FEC). Nenhum lugar de fome.
        assert_eq!(com_perda.recuperados_por_fec, 1);
        let metricas = com_perda.buffer.metrics();
        assert_eq!(
            (metricas.frames_concealed, metricas.frames_silenced),
            (1, 1)
        );
        assert!(tocado.iter().all(Option::is_some), "um lugar saiu calado");
        let lugar = certo
            .iter()
            .zip(&tocado)
            .position(|(a, b)| a != b)
            .expect("o primeiro lugar que mudou");
        let refeito = snr_db(
            certo[lugar + 1].as_ref().expect("referência"),
            tocado[lugar + 1].as_ref().expect("refeito"),
        );
        assert!(refeito >= 6.0, "o último da rajada saiu a {refeito:.1} dB");
    }

    /// Com a fila rasa, a mesma rajada é achada tarde: os dois primeiros
    /// lugares já passaram como fome, e o que sobra para tocar é o último,
    /// que o buffer manda ocultar e sai do FEC.
    #[test]
    fn numa_rajada_achada_tarde_o_lugar_que_sobra_sai_do_fec() {
        let (pacotes, inicio) = pacotes_e_buraco(20, 3);
        let mut com_perda = fonte();
        let _ = tocar(
            &mut com_perda,
            &pacotes,
            &[inicio, inicio + 1, inicio + 2],
            0,
        );
        assert_eq!(com_perda.recuperados_por_fec, 1);
        assert_eq!(com_perda.buffer.metrics().frames_concealed, 1);
    }

    /// O `pipeline` toca por `Source::tocar_um_lugar` e entrega a contagem à
    /// telemetria; sem isso os testes acima provariam uma função que ninguém
    /// chama.
    #[test]
    fn o_pipeline_toca_pelo_fec_e_entrega_a_contagem() {
        let fonte = include_str!("voice.rs");
        let laco = fonte
            .split_once("\nasync fn pipeline(")
            .expect("o `pipeline`")
            .1
            .split_once("\n}\n")
            .expect("o fim do `pipeline`")
            .0;
        for exigido in [
            "source.tocar_um_lugar()",
            ".com_recuperados_por_fec(source.recuperados_por_fec)",
        ] {
            assert!(laco.contains(exigido), "o `pipeline` não tem `{exigido}`");
        }
    }
}
