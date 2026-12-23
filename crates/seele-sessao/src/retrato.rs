//! O retrato da sala: a parte do `Snapshot` que sai do `Room` (Tarefa 2.2 da
//! F4, fase 2).
//!
//! Os tipos de vista e a projeção moravam no `seele-ffi`, ao lado do
//! `Snapshot`. O navegador monta o mesmo retrato a partir das mesmas mensagens
//! (ADR 0057), e uma segunda projeção escrita lá seria a segunda implementação
//! que o ADR proíbe. Por isso os dois produtores, o `seele-ffi` e o
//! `seele-web`, chamam [`foto_da_sala`], e os tipos saem daqui. O `seele-ffi`
//! os reexporta pelo `seele-core`, e o caminho deles na casca não mudou.
//!
//! **Só o que sai do `Room`.** O que cada ponta mede (o enlace, o caminho, o
//! áudio, o sinal) fica com quem mede, e o `Snapshot` junta as duas partes.
//!
//! Os tipos, as conversões e as seis funções da projeção foram movidos byte a
//! byte, trocando só os caminhos (`seele_core::X` pelo `seele_proto` ou pelo
//! `crate` de onde o `seele-core` os reexporta). A [`FotoDaSala`] é o `Foto`
//! que o `Connection::snapshot` montava dentro dele.

use seele_proto::control::{Permission, TemaDoServidor};
use seele_proto::ids::{PersonId, ScreenId, VoiceRoomId};

use crate::state::Room;

/// Which band a Sync Ratio falls into.
///
/// Carried as an enum beside the number so a shell never has to know the
/// thresholds. Two shells with two copies of "85 is nominal" is two shells that
/// disagree the day one of them is updated.
///
/// Three bands, from `comp v2`. The fourth — `Acceptable`
/// — is gone, and it is gone from the JSON the webview reads too: a shell that
/// still branches on `"Acceptable"` now falls through to whatever it does with
/// an unknown band, and never to a colour it drew last week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub enum SignalBand {
    /// 85 and above.
    Nominal,
    /// 60 to 84.
    Degraded,
    /// Below 60.
    ///
    /// The default, because an unmeasured ratio is zero and zero is critical by
    /// the thresholds the comp sets. Defaulting to nominal would be a
    /// reassurance nobody measured — worse than an alarm, because an alarm gets
    /// checked.
    #[default]
    Critical,
}

impl From<seele_proto::signal::SignalBand> for SignalBand {
    fn from(band: seele_proto::signal::SignalBand) -> Self {
        match band {
            seele_proto::signal::SignalBand::Nominal => Self::Nominal,
            seele_proto::signal::SignalBand::Degraded => Self::Degraded,
            seele_proto::signal::SignalBand::Critical => Self::Critical,
        }
    }
}

/// How loud a notice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Severity {
    /// Worth knowing.
    Info,
    /// Something is degrading.
    Warning,
    /// Something is wrong.
    Critical,
}

impl From<seele_proto::control::AlertSeverity> for Severity {
    fn from(severity: seele_proto::control::AlertSeverity) -> Self {
        match severity {
            seele_proto::control::AlertSeverity::Info => Self::Info,
            seele_proto::control::AlertSeverity::Warning => Self::Warning,
            seele_proto::control::AlertSeverity::Critical => Self::Critical,
        }
    }
}

/// What a notice is about. Enumerated so each shell writes its own sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum NoticeReason {
    /// The person was named in a message.
    Mentioned,
    /// A subsystem changed health.
    SubsystemChanged,
    /// The connection is struggling.
    SyncDegraded,
    /// Entry to a voice room was refused.
    VoiceRoomEntryRefused,
    /// The action needed a permission the person lacks.
    PermissionDenied,
    /// The voice room is at its limit.
    VoiceRoomFull,
    /// The operator is saying something.
    OperatorNotice,
    /// The client is sending control frames faster than its budget.
    RateLimited,
    /// An operator moved this person's connection into another voice room.
    MovedByOperator,
    /// The voice room this person's connection was in no longer exists.
    VoiceRoomDeleted,
    /// A Channel this person had open no longer exists.
    ChannelDeleted,
    /// The voice room asked about is the only one the server has, so it stays.
    LastVoiceRoom,
    /// Somebody else is already sharing their screen in this room.
    ///
    /// One share per voice room (§6.3 da spec do compartilhamento de tela), and
    /// this is what whoever lost the race is told. Not a permission problem —
    /// the person may share the moment the other one stops — and that is why it
    /// is its own reason instead of `PermissionDenied`, which would say the
    /// wrong thing and send somebody looking for a role they already have.
    ScreenShareTaken,
    /// O servidor parou a transmissão desta pessoa: a sala cresceu além da subida
    /// de quem hospeda.
    ///
    /// §5.1 pôs o caminho de quem hospeda dentro do teto — `caminho × 60% ÷ N` —
    /// porque é o servidor que sobe as N cópias. Passado certo N nem o piso do §2
    /// cabe, e o §3.2 diz o que acontece então: *quem para é o vídeo*.
    ///
    /// Razão própria, e não [`Self::SyncDegraded`], que toda casca escreve como
    /// «sinal em queda» — uma frase sobre a conexão de quem lê, na frente de
    /// alguém cuja conexão está boa e cuja plateia cresceu. E não um
    /// `ScreenShareStopped` mudo: quem apertou parar sabe que apertou, e quem
    /// foi parado pelo servidor não ficaria sabendo de nada.
    ScreenShareOverHostUplink,

    /// A sala cresceu além do que a subida medida desta máquina comporta.
    ///
    /// Os dois números viajam porque «a sala está grande» não é acionável e
    /// «precisa de 6,5 Mbps, e a medida é 4 Mbps» é. A casca escreve a frase;
    /// aqui só chegam os valores. Ver o ADR 0038.
    VoiceRoomOverHostUplink {
        /// Quanto a sala pede no pior caso, todos falando ao mesmo tempo.
        precisa_bps: u64,
        /// A subida que esta máquina mediu para si. Nunca zero.
        medido_bps: u32,
    },

    /// A retenção deste servidor apagou histórico. R15.
    ///
    /// A casca escreve a frase e, se tiver a última página na tela, volta a
    /// buscá-la: as mensagens que ela está mostrando podem já não existir.
    RetencaoApagouHistorico {
        /// Quantas linhas saíram.
        apagadas: u64,
    },

    /// O servidor não conseguiu fazer um pedido que a pessoa podia fazer.
    ///
    /// No fio, o pedido vem pelo ordinal em `ClientMessage`; aqui ele chega
    /// pelo **nome** da variante (`"SetNickname"`, `"RenameVoiceRoom"`), porque
    /// é por nome que a casca escreve a frase e acha o pedido a desfazer. Com
    /// dois do mesmo tipo em voo, a recusa é do mais antigo (ver
    /// `AlertReason::PedidoRecusado`).
    PedidoRecusado {
        /// O nome do pedido em `ClientMessage`, ou `"?"` para um ordinal que
        /// esta build não conhece.
        pedido: &'static str,
        /// Por que não deu.
        causa: CausaDaRecusa,
    },
}

/// Por que o servidor não conseguiu fazer um pedido. O espelho de
/// `seele_proto::control::CausaDaRecusa`, para a casca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CausaDaRecusa {
    /// O alvo do pedido não existe mais.
    NaoExiste,
    /// O nome pedido é de outro.
    NomeTomado,
    /// O servidor falhou ao fazer o que podia ser feito.
    FalhaDoServidor,
}

impl From<seele_proto::control::CausaDaRecusa> for CausaDaRecusa {
    fn from(causa: seele_proto::control::CausaDaRecusa) -> Self {
        match causa {
            seele_proto::control::CausaDaRecusa::NaoExiste => Self::NaoExiste,
            seele_proto::control::CausaDaRecusa::NomeTomado => Self::NomeTomado,
            seele_proto::control::CausaDaRecusa::FalhaDoServidor => Self::FalhaDoServidor,
        }
    }
}

impl From<seele_proto::control::AlertReason> for NoticeReason {
    fn from(reason: seele_proto::control::AlertReason) -> Self {
        match reason {
            seele_proto::control::AlertReason::Mentioned => Self::Mentioned,
            seele_proto::control::AlertReason::SubsystemChanged => Self::SubsystemChanged,
            seele_proto::control::AlertReason::SyncDegraded => Self::SyncDegraded,
            seele_proto::control::AlertReason::VoiceRoomEntryRefused => Self::VoiceRoomEntryRefused,
            seele_proto::control::AlertReason::PermissionDenied => Self::PermissionDenied,
            seele_proto::control::AlertReason::VoiceRoomFull => Self::VoiceRoomFull,
            seele_proto::control::AlertReason::OperatorNotice => Self::OperatorNotice,
            seele_proto::control::AlertReason::VoiceRoomOverHostUplink {
                precisa_bps,
                medido_bps,
            } => Self::VoiceRoomOverHostUplink {
                precisa_bps,
                medido_bps,
            },
            seele_proto::control::AlertReason::RetencaoApagouHistorico { apagadas } => {
                Self::RetencaoApagouHistorico { apagadas }
            }
            seele_proto::control::AlertReason::PedidoRecusado { pedido, causa } => {
                Self::PedidoRecusado {
                    pedido: seele_proto::control::nome_do_pedido(pedido).unwrap_or("?"),
                    causa: causa.into(),
                }
            }
            seele_proto::control::AlertReason::RateLimited => Self::RateLimited,
            seele_proto::control::AlertReason::MovedByOperator => Self::MovedByOperator,
            seele_proto::control::AlertReason::VoiceRoomDeleted => Self::VoiceRoomDeleted,
            seele_proto::control::AlertReason::ChannelDeleted => Self::ChannelDeleted,
            seele_proto::control::AlertReason::LastVoiceRoom => Self::LastVoiceRoom,
            seele_proto::control::AlertReason::ScreenShareTaken => Self::ScreenShareTaken,
            seele_proto::control::AlertReason::ScreenShareOverHostUplink => {
                Self::ScreenShareOverHostUplink
            }
        }
    }
}

/// Why a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum EndReason {
    /// Protocol version outside the compatibility window.
    Incompatible,
    /// Authentication failed. Says nothing about whether the account exists —
    /// `specs/08-seguranca.md` requires login failures to be uniform.
    CredentialRejected,
    /// The handshake did not finish in time.
    HandshakeTimeout,
    /// An operator disconnected this person.
    Kicked,
    /// An operator barred this person.
    Banned,
    /// The server is full.
    ServerFull,
    /// Planned downtime.
    ScheduledMaintenance,
    /// The server is stopping.
    ServerShuttingDown,
    /// Keepalive lapsed.
    Timeout,
    /// The client sent something it should not have.
    ProtocolViolation,
    /// The client exceeded its frame budget.
    RateLimited,
    /// This connection fell behind the server's events and lost some.
    ///
    /// Reconnecting is the repair, not a refusal: the session's view of the
    /// conversation has a hole in it that only a full resync fills.
    FellBehind,
    /// The host has not decided about this key yet. ADR 0030.
    ///
    /// Not a refusal: the request is written down on the hosting machine and
    /// stays there. Trying again after the host has looked is what gets in, and
    /// nothing was lost by the attempt.
    AdmissionPending,
    /// The host decided this key does not come in. ADR 0030.
    ///
    /// Milder than [`Self::Banned`]: the host can approve the same key later,
    /// and this never ended a session that was already running.
    AdmissionDenied,
    /// O apelido pedido é de outra chave. ADR 0017.
    ///
    /// Separada de [`Self::CredentialRejected`] porque é a única deste conjunto
    /// que a pessoa conserta sozinha, e porque não passa com o tempo: tentar de
    /// novo, ser aprovado de novo e reinstalar o app dão todos o mesmo
    /// resultado. Enquanto ela vestia a frase da credencial, o conselho que a
    /// tela dava — «confira o convite» — mandava a pessoa mexer na única coisa
    /// que não era o problema.
    NicknameTaken,
    /// Esta máquina não aceitou os MODs que o servidor exige. ADR 0045.
    ///
    /// Chega como fim de sessão só quando o servidor recusa a entrada; o caso
    /// normal é a tela de aceite, que vem por
    /// `seele_ffi::ConnectionError::ModsNaoAceitos` e não por aqui.
    ModsRecusados,
    /// Os MODs do servidor mudaram enquanto a sessão corria. ADR 0045.
    ///
    /// A sessão acaba e a pessoa lê o conjunto novo ao entrar de novo — é a
    /// forma de «um servidor que troca de MOD pergunta de novo».
    ModsMudaram,
    /// O servidor exige MODs que ele mesmo não consegue descrever. ADR 0045.
    ///
    /// Não é sobre a credencial de quem tentou entrar: é configuração do
    /// servidor, e quem hospeda tem o motivo no log dele.
    ModsIndisponiveis,
    /// Quem atendeu na volta da bateria não é o servidor desta sessão.
    ///
    /// A volta foi recusada dentro do TLS, antes do `Hello`, por um de dois
    /// motivos, e os dois caem aqui: a impressão esperada nomeava outra chave
    /// (`InviteMismatch`), ou quem atendeu mostrou o certificado do servidor sem
    /// provar ter a chave dele (`ChaveNaoProvada`). Era
    /// [`Self::CredentialRejected`], e a frase mandava conferir convite e senha.
    /// Eles não chegaram a quem atendeu: do aperto de mão saiu só o
    /// `ClientHello` do TLS, que vai antes de haver o que conferir.
    ///
    /// Sem as impressões de propósito: este enum é `Copy` e chega ao retrato
    /// (`ended`). Elas ficam no `seele.log`, na linha da volta recusada. Sem a
    /// origem da impressão também (o link colado ou a lista de servidores), e
    /// por isso a frase da casca só diz o que vale para as duas origens e os
    /// dois motivos.
    ServidorTrocouNaVolta,
    /// A chave fixada do servidor mudou entre a queda e a volta. ADR 0003.
    ///
    /// O alarme de chave trocada, no meio de uma sessão: a volta da bateria foi
    /// recusada dentro do TLS (`PinChanged`). Era
    /// [`Self::CredentialRejected`]. As duas impressões ficam no `seele.log`,
    /// pelo mesmo motivo de [`Self::ServidorTrocouNaVolta`].
    ChaveMudouNaVolta,
    /// Quem recebia encerrou a ligação da sala pessoal. Spec de 23/09/2026.
    ChamadaEncerrada,
    /// O toque da sala pessoal venceu sem ninguém atender.
    NinguemAtendeu,
    /// Quem recebia recusou a ligação.
    ChamadaRecusada,
    /// O servidor exige MODs de uma API que este app não roda (D-fio-7).
    ///
    /// As APIs exigidas chegam no fio como máscara, e não atravessam aqui: este
    /// enum é unitário porque a casca o lê como texto. A frase diz «atualize o
    /// app», que é o que a pessoa faz com qualquer API que falte; quem precisa
    /// dos números é o launcher, na sessão do Plano 3.
    ModsDeOutraApi,
    /// Quem hospeda não aceita entradas pela ponte de amigos (protocolo 14,
    /// ADR 0074): a entrada veio pela ponte de um amigo e a opção do servidor
    /// está desligada.
    PonteRecusada,
    /// A thread que bombeia a sessão nesta máquina entrou em pânico.
    ///
    /// Local, como [`Self::ServidorTrocouNaVolta`]: nenhum servidor disse isto e
    /// nada disto atravessa o fio. É defeito do app, e não da rede nem de quem
    /// hospeda. Era silêncio: a thread morria, e a tela seguia mostrando uma
    /// sessão de pé que não recebia nem mandava nada. O que o pânico disse fica
    /// no `seele.log`; este enum é `Copy` e chega à tela só pelo nome.
    MotorCaiu,
    /// The link died without the server saying why.
    LinkLost,
}

impl From<seele_proto::control::DisconnectReason> for EndReason {
    fn from(reason: seele_proto::control::DisconnectReason) -> Self {
        match reason {
            seele_proto::control::DisconnectReason::Incompatible => Self::Incompatible,
            seele_proto::control::DisconnectReason::CredentialRejected => Self::CredentialRejected,
            seele_proto::control::DisconnectReason::HandshakeTimeout => Self::HandshakeTimeout,
            seele_proto::control::DisconnectReason::Kicked => Self::Kicked,
            seele_proto::control::DisconnectReason::Banned => Self::Banned,
            seele_proto::control::DisconnectReason::ServerFull => Self::ServerFull,
            seele_proto::control::DisconnectReason::ScheduledMaintenance => {
                Self::ScheduledMaintenance
            }
            seele_proto::control::DisconnectReason::ServerShuttingDown => Self::ServerShuttingDown,
            seele_proto::control::DisconnectReason::Timeout => Self::Timeout,
            seele_proto::control::DisconnectReason::ProtocolViolation => Self::ProtocolViolation,
            seele_proto::control::DisconnectReason::RateLimited => Self::RateLimited,
            seele_proto::control::DisconnectReason::FellBehind => Self::FellBehind,
            seele_proto::control::DisconnectReason::AdmissionPending => Self::AdmissionPending,
            seele_proto::control::DisconnectReason::AdmissionDenied => Self::AdmissionDenied,
            seele_proto::control::DisconnectReason::NicknameTaken => Self::NicknameTaken,
            seele_proto::control::DisconnectReason::ModsRecusados => Self::ModsRecusados,
            seele_proto::control::DisconnectReason::ModsMudaram => Self::ModsMudaram,
            seele_proto::control::DisconnectReason::ModsIndisponiveis => Self::ModsIndisponiveis,
            seele_proto::control::DisconnectReason::ChamadaEncerrada => Self::ChamadaEncerrada,
            seele_proto::control::DisconnectReason::NinguemAtendeu => Self::NinguemAtendeu,
            seele_proto::control::DisconnectReason::ChamadaRecusada => Self::ChamadaRecusada,
            seele_proto::control::DisconnectReason::ModsDeOutraApi { .. } => Self::ModsDeOutraApi,
            seele_proto::control::DisconnectReason::PonteRecusada => Self::PonteRecusada,
        }
    }
}

/// One person in a voice room.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Person {
    /// Stable identifier for this person on this server.
    pub id: u64,
    /// Display name.
    pub nickname: String,
    /// Transmitting right now.
    pub speaking: bool,
    /// Microphone muted — mudo.
    pub muted: bool,
    /// Speakers muted — Isolamento total.
    pub total_isolation: bool,
    /// Sync Ratio, 0 to 100.
    pub signal: u8,
    /// Which band that falls into, decided once, in the core.
    pub sync_band: SignalBand,
    /// Whether this is the person holding the handle.
    pub is_self: bool,
    /// **Por qual ponte esta pessoa entrou** (protocolo 14, ADR 0074): o nome
    /// do amigo, como ela o disse ao entrar. `None` é qualquer outro caminho.
    pub pela_ponte: Option<String>,
}

/// The average Sync Ratio of a voice room, already banded — **MÉDIA DO VOICE_ROOM**.
///
/// The comp computes this in the shell and colours it there. It is computed in
/// the core instead, for the reason at the top of this module: a shell that
/// knows the thresholds is a shell that will disagree with the other one. What
/// arrives here is the number, the band and the size of the sample, and drawing
/// is all that is left to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct VoiceRoomSync {
    /// The average, 0 to 100, rounded to a whole point.
    ///
    /// The comp prints `82.4`; the datum is a `u8` at every point it exists, so
    /// this is `82`. A decimal here would be precision invented at the last
    /// step, not carried from the measurement.
    pub ratio: u8,
    /// Which band the average falls into.
    pub band: SignalBand,
    /// How many people it averages — the comp's `5 PLUGS`.
    pub people: u32,
}

impl From<crate::state::VoiceRoomSync> for VoiceRoomSync {
    fn from(sync: crate::state::VoiceRoomSync) -> Self {
        Self {
            ratio: sync.ratio,
            band: sync.band.into(),
            // A voice room holds at most `limit` people and `limit` is a `u16`. The
            // saturation is unreachable and is here so the conversion cannot
            // panic on a server that says otherwise.
            people: u32::try_from(sync.people).unwrap_or(u32::MAX),
        }
    }
}

/// A voice channel.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct VoiceRoom {
    /// Identifier.
    pub id: u32,
    /// Display name.
    pub name: String,
    /// How many people fit.
    pub limit: u16,
    /// Whether entry needs a password.
    pub password_required: bool,
    /// Whether this person's connection is in it.
    pub occupied_by_us: bool,
    /// The Channel bound to it, if any. `specs/04-servidor-seele.md` makes the
    /// association optional.
    ///
    /// Carried so a shell can say what destroying that Channel would do to this
    /// room. The voice room survives it and comes out with no canal attached, which is
    /// a change nobody asked for — and a product whose confirmations name their
    /// consequences has to be able to name that one.
    pub channel: Option<u32>,
    /// Who is inside, in arrival order.
    pub people: Vec<Person>,
    /// The average Sync Ratio of everybody inside, or `None` if nobody is.
    ///
    /// `None` rather than zero: an empty voice room has nothing to average, and zero
    /// would draw every idle room in the critical colour.
    pub sync: Option<VoiceRoomSync>,
}

/// A text channel.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Channel {
    /// Identifier.
    pub id: u32,
    /// Display name.
    pub name: String,
    /// Whether this is the Channel being read.
    pub open: bool,
    /// Quantas mensagens de outras pessoas chegaram neste canal sem ele estar
    /// aberto ([`Room::nao_lidas`]). Zero no canal aberto.
    ///
    /// **Só desta sessão, e só do que chegou.** A conta não é gravada em
    /// lugar nenhum — nem no servidor, nem nesta máquina —, então fechar o
    /// app a zera, e o que foi dito enquanto se estava fora não entra nela.
    ///
    /// **De que canais chega depende do servidor.** Desde o protocolo 13 ele
    /// manda a conversa de todo canal que a pessoa pode ler, aberto ou não, e
    /// de novo depois de uma reconexão, sem o cliente pedir
    /// (`ASSINA_O_QUE_LE_DESDE`, em `seele-server/src/session.rs`): a conta
    /// vale para o canal que nunca foi aberto. Um servidor de antes do 13 só
    /// manda a de quem abriu o canal nesta conexão (`JoinChannel`), e ali um
    /// canal ainda não aberto fica em zero, haja o que houver nele.
    pub nao_lidas: u32,
    /// Quantas dessas chamam quem está logado (`@apelido`,
    /// [`Room::mencoes_nao_lidas`]). Com os mesmos dois limites.
    pub mencoes: u32,
}

/// Something worth surfacing.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Notice {
    /// How loud.
    pub severity: Severity,
    /// What about.
    pub reason: NoticeReason,
    /// The operator's own words, when they have any.
    ///
    /// Not a hole in the enumerated-reasons rule: an operator writing about
    /// their own server is data, not an error reason.
    pub operator_text: Option<String>,
}

/// O que a pessoa escolheu, e **todos são teto** (§5 da spec de tela).
///
/// Teto e nunca piso: o sistema continua livre para ficar abaixo de cada um
/// destes números, e a §3.2 depende disso — *a voz nunca cede à tela*. Uma
/// escolha tratada como piso devolve os 225 ms de atraso na voz que o
/// `spikes/tela-no-transporte` mediu.
///
/// Nada aqui é conferido nesta travessia. Os valores da lista fechada do §5 são
/// 1080/720/540 e 30/15/8, e quem os converte em degrau de codificador é quem
/// abre o codificador — uma ponte que recusasse um número seria uma segunda
/// autoridade sobre a mesma lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LimitesDeTela {
    /// Teto de banda em bits por segundo. `None` = sem limite próprio; vale só
    /// o que o caminho permitir.
    pub banda_bps: Option<u32>,
    /// Altura máxima em pixels: 1080, 720 ou 540.
    pub altura_maxima: u32,
    /// Quadros por segundo, no máximo: 30, 15 ou 8.
    pub quadros_maximos: u32,
    /// O que cede primeiro quando o orçamento aperta.
    ///
    /// **Não é teto como os três acima**, e por isso não é um número: os outros
    /// dizem «no máximo isto», este diz o que sacrificar quando o máximo não
    /// couber.
    ///
    /// Ausente no JSON é [`Prioridade::Nitidez`], que é o padrão do §2 — uma
    /// casca antiga que não conheça este campo continua pedindo o que sempre
    /// pediu.
    #[serde(default)]
    pub prioridade: Prioridade,
    /// Se o som da fonte vai junto com a imagem.
    ///
    /// R21 e ADR 0054: é o controle **de quem envia**, e é a saída que o produto
    /// oferece a quem está num sistema onde a captura leva o áudio do SEELE junto
    /// — em vez de afirmar que o eco foi resolvido.
    ///
    /// Ausente no JSON é `true`, que é o que se espera de um vídeo compartilhado.
    /// Uma casca antiga que não conheça este campo continua pedindo o que sempre
    /// pediu.
    #[serde(default = "com_som_por_padrao")]
    pub com_som: bool,
}

/// O padrão de [`LimitesDeTela::com_som`].
///
/// Uma função porque `serde` não aceita `default = "true"` num `bool`, e o padrão
/// de `bool` é `false` — que aqui seria entregar vídeo mudo a quem não escolheu
/// nada.
const fn com_som_por_padrao() -> bool {
    true
}

/// O que cede primeiro quando o orçamento aperta.
///
/// `nitidez` é a regra do §2 — a resolução segura, o quadro cede —, e é certa
/// para texto: ele continua legível a 8 quadros e vira borrão se a resolução
/// baixar. `movimento` é o contrário, e é o que jogo pede: a 8 quadros um jogo
/// não é pior, é inutilizável.
///
/// Atravessa como texto minúsculo — `"nitidez"`, `"movimento"` — porque a casca
/// gráfica escreve este JSON à mão, e um número seria uma tabela a manter dos
/// dois lados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Prioridade {
    /// A resolução segura, o quadro cede. O padrão.
    #[default]
    Nitidez,
    /// O quadro segura, a resolução cede.
    Movimento,
}

/// A transmissão de tela desta sala de voz, quando há uma.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TelaEmCurso {
    // ---- o que saiu daqui, e por quê ----
    //
    // `altura`, `quadros`, `kbps` e `medida` eram quatro campos que **nada nesta
    // ponte media**: os três primeiros saíam zerados e o quarto saía `false`,
    // sempre. A tela reservava três caixas para eles e escrevia «ainda não há
    // medida desta transmissão» em todas as três, para sempre.
    //
    // O review da v15 (R20) mediu o custo disso na tela e a decisão é a dele:
    // retirar o espaço vazio enquanto não há medição. Quando houver medida de
    // verdade — ligada ao codificador de quem transmite, e por `ScreenId` — ela
    // volta como campos que dizem o que mediram e para qual tela. Um campo que
    // promete um número e entrega zero é pior que um campo ausente: ele faz a
    // interface reservar lugar para uma resposta que não existe.
    /// **Qual** transmissão é esta, como o servidor a batizou.
    ///
    /// # Por que ela passou a estar aqui
    ///
    /// Porque nada dizia de qual tela o painel falava. `tela_de` pegava a
    /// **primeira** transmissão encontrada no mapa da sala, sem relacioná-la com
    /// a que o espectador escolheu nem com a própria — então numa sala com duas
    /// pessoas transmitindo, autoria, controles e metadados podiam estar falando
    /// de uma tela enquanto a imagem era de outra. R18 da revisão da v15 e ADR
    /// 0054: no compartilhamento, tudo é por identidade.
    pub tela: u32,
    /// Quem está compartilhando.
    pub de: u64,
    /// Se é esta pessoa.
    pub e_minha: bool,
    /// Quantas pessoas estão **recebendo** esta transmissão.
    ///
    /// # O número passou a ser o do servidor
    ///
    /// Era contado no roster desta máquina — «quem está na sala menos quem
    /// compartilha» —, e isso incluía quem escolheu não assistir. O servidor
    /// conta assinaturas de verdade e as manda no `ScreenViewers`; é o mesmo N
    /// pelo qual ele divide o teto no §5.1, e usar outro aqui era ter duas
    /// contagens para a mesma pergunta, discordando.
    ///
    /// Zero até o primeiro `ScreenViewers` chegar. Zero é a resposta honesta: uma
    /// transmissão que começou agora não tem ninguém assistindo ainda.
    pub espectadores: u32,
    /// `Some` quando a transmissão está parada, com o nome estável do motivo.
    ///
    /// Um nome e não uma frase, como `seele_ffi::Snapshot::caminho`: a lista
    /// `seele_ffi::motivos_de_parada_da_tela` é derivada deste mesmo mapeamento,
    /// para a casca poder cobrar cobertura de frase sem repetir os nomes. Uma
    /// frase pronta em português atravessando aqui seria a única sentença que a
    /// casca não escreve — e a que o guarda de vocabulário da interface não vê.
    pub parada: Option<String>,
    /// O que foi **pedido** para esta transmissão, quando ela é desta pessoa.
    ///
    /// O outro lado do §5: *a tela não promete a escolha*, e mostra o que está
    /// saindo **ao lado** do que foi pedido. Os campos acima são a primeira
    /// metade; sem esta, a segunda não atravessa e a comparação que a regra
    /// obriga não tem com o que ser feita.
    ///
    /// **Estava faltando no contrato de 22/08, e a falta tinha dono.** A casca
    /// gráfica cobriu o buraco guardando os limites que ela mesma mandou numa
    /// variável de JavaScript — e uma janela recarregada, ou uma segunda janela
    /// sobre a mesma sessão, perdia a memória de uma transmissão que continuava
    /// saindo. Aqui o pedido mora do lado que sobrevive à janela, que é o mesmo
    /// lado que o mandou ao codificador.
    ///
    /// `None` em dois casos, e os dois são a mesma resposta honesta — «não sei»:
    ///
    /// - **quem só assiste**, sempre. O teto é escolha de quem compartilha e não
    ///   atravessa o fio em lugar nenhum (`ScreenHeader` carrega resolução e
    ///   codec, nunca o que a pessoa pediu). Inventá-lo a partir do que chega
    ///   seria devolver a medida como se fosse a escolha, que é exatamente a
    ///   promessa que o §5 proíbe;
    /// - **uma transmissão própria que este processo não começou** — a sessão
    ///   caiu e voltou, ou o servidor reanunciou uma tela de antes.
    pub pedido: Option<LimitesDeTela>,
    /// **Qual codificador de vídeo está produzindo esta transmissão**, quando
    /// ela é desta pessoa e esta máquina a codifica: o nome que o motor dá
    /// («VideoToolbox», o do Media Foundation com o fabricante, «OpenH264
    /// (software)»).
    ///
    /// O motor sabia e a tela não contava: a escolha entre o codificador do
    /// sistema e a queda para software só ia ao `seele.log`, e é ela que
    /// explica a CPU de quem transmite.
    ///
    /// Dado desta máquina, como [`Self::pedido`]: não atravessa o fio, e é
    /// `None` para quem só assiste, na câmera (que a janela codifica), antes
    /// de o primeiro fluxo abrir, e no produtor de retrato do navegador, que
    /// não tem codificador deste lado.
    pub codificador: Option<String>,
}

/// O tema do servidor, como a casca o recebe: quem o declarou e o JSON dos
/// valores, opaco até a casca, que o confere com as mesmas tabelas do
/// `mundo.tema` (tarefa 17j) e mede os pares (17e).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TemaDaSessao {
    /// O MOD que declarou o tema.
    pub mod_id: String,
    /// O JSON do tema.
    pub valores: String,
}

/// Uma transmissão em curso, do ponto de vista de quem pode assisti-la.
///
/// O mínimo para desenhar uma linha de lista e para pedir a imagem: o nome da
/// transmissão e de quem ela é. O que ela está entregando — resolução, quadros,
/// kbps — está em [`TelaEmCurso`], e só para a que está no palco: medir as
/// outras seria medir o que ninguém está recebendo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TransmissaoNaSala {
    /// Como o servidor batizou a transmissão. É o que se passa a `assistir`.
    pub tela: u32,
    /// Quem está mandando.
    pub de: u64,
    /// Se é esta pessoa — quem transmite não assiste a si mesmo pelo servidor.
    pub e_minha: bool,
    /// Se **esta** é a transmissão que esta sessão escolheu assistir.
    ///
    /// ADR 0054. Vem do lado que sobrevive à janela, e não de uma variável de
    /// JavaScript: uma recarga no meio de uma sessão perdia a escolha, e aí a
    /// fileira de botões não sabia mais qual estava marcado.
    pub assistida: bool,
    /// Quantas pessoas estão recebendo esta transmissão, como o servidor conta.
    ///
    /// Zero até o primeiro `ScreenViewers`. Ver [`TelaEmCurso::espectadores`].
    pub espectadores: u32,
}

/// Todo mundo que está conectado, em ordem de chegada.
///
/// Inclui quem está numa sala, e é de propósito: a casca precisa das duas
/// listas para desenhar «no servidor, fora das salas» sem fazer conta de menos
/// — subtrair uma da outra é trabalho de quem desenha, e ele é uma linha.
///
/// A própria pessoa entra aqui: o servidor não anuncia a chegada de volta para
/// quem chegou, então quem monta esta lista soma o `me` que a sessão já tem.
/// Sem isso, cada um seria o único ausente da própria lista de presentes.
pub fn presentes_de(room: &Room) -> Vec<Person> {
    room.presentes
        .iter()
        .chain(room.me.iter().filter(|eu| !room.presentes.contains(eu)))
        .filter_map(|id| room.people.get(id))
        .map(|person| Person {
            id: person.id.0,
            nickname: person.nickname.clone(),
            speaking: person.speaking,
            muted: person.muted,
            total_isolation: person.total_isolation,
            signal: person.signal,
            sync_band: seele_proto::signal::SignalBand::of(person.signal).into(),
            is_self: room.me == Some(person.id),
            pela_ponte: room.pontes.get(&person.id).cloned(),
        })
        .collect()
}

/// As salas de voz, com quem está em cada uma e a sincronia de cada uma.
pub fn voice_rooms_of(room: &Room) -> Vec<VoiceRoom> {
    room.voice_rooms
        .iter()
        .map(|voice_room| VoiceRoom {
            id: voice_room.id.0,
            name: voice_room.name.clone(),
            limit: voice_room.limit,
            password_required: voice_room.password_required,
            occupied_by_us: room.current_voice_room == Some(voice_room.id),
            channel: voice_room.channel.map(|channel| channel.0),
            people: room
                .roster(voice_room.id)
                .map(|person| Person {
                    id: person.id.0,
                    nickname: person.nickname.clone(),
                    speaking: person.speaking,
                    muted: person.muted,
                    total_isolation: person.total_isolation,
                    signal: person.signal,
                    sync_band: seele_proto::signal::SignalBand::of(person.signal).into(),
                    is_self: room.me == Some(person.id),
                    pela_ponte: room.pontes.get(&person.id).cloned(),
                })
                .collect(),
            // Off the core, not folded here: the terminal draws the same number
            // from the same method, and a mean computed in two shells is a mean
            // two shells will one day round differently.
            sync: room.voice_room_sync(voice_room.id).map(Into::into),
        })
        .collect()
}

/// Um banimento que vale agora, como a tela de banidos o lê (protocolo 13).
///
/// `nickname` é o apelido **como o servidor o guarda** — o alias, com a marca
/// (`ana#K7Q2`) —, como o de um membro do FORA DO AR. A base que a tela
/// mostra sai de `identidades_apresentadas`, no
/// retrato, pela conta `person`: o servidor manda a identidade apresentada de
/// cada banido atrás da lista.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Banido {
    /// A conta banida.
    pub person: u64,
    /// O apelido dela, como o servidor o guarda.
    pub nickname: String,
    /// O que quem baniu escreveu, se escreveu.
    pub reason: Option<String>,
    /// Quando o banimento acaba, em **segundos** desde a época. `None` é
    /// permanente.
    pub expires_at: Option<i64>,
    /// Quem baniu.
    pub issued_by: Option<u64>,
}

/// A lista de banidos desta sessão, como chegou da última vez que foi pedida
/// ([`Room::banidos`]): vazia até alguém pedir.
#[must_use]
pub fn banidos_de(room: &Room) -> Vec<Banido> {
    room.banidos
        .iter()
        .map(|banido| Banido {
            person: banido.person.0,
            nickname: banido.nickname.clone(),
            reason: banido.reason.clone(),
            expires_at: banido.expires_at,
            issued_by: banido.issued_by.map(|quem| quem.0),
        })
        .collect()
}

/// As linhas de texto, com a que está aberta marcada.
pub fn lines_of(room: &Room) -> Vec<Channel> {
    room.channels
        .iter()
        .map(|channel| Channel {
            id: channel.id.0,
            name: channel.name.clone(),
            open: room.current_channel == Some(channel.id),
            nao_lidas: u32::try_from(room.nao_lidas(channel.id)).unwrap_or(u32::MAX),
            mencoes: u32::try_from(room.mencoes_nao_lidas(channel.id)).unwrap_or(u32::MAX),
        })
        .collect()
}

/// A transmissão de tela da sala onde esta pessoa está, como a casca a vê.
///
/// Lê o `Room` e o que esta sessão pediu, e nada mais. Os três números do que
/// está saindo — altura, quadros, kbps — ficam zerados com `medida: false`,
/// porque **nada nesta ponte os mede**: quem compartilha não tem codificador
/// daqui, e quem assiste não tem recepção aberta. Preenchê-los com o que foi
/// pedido, ou com o degrau que o teto compraria, seria a ponte prometendo a
/// escolha — o oposto exato da regra do §5.
///
/// `pedido` é a outra metade dessa mesma regra, e entra por parâmetro em vez de
/// sair do `Room`: o `Room` é o que o servidor contou, e o que esta pessoa
/// escolheu nunca passou por ele. Ele só sai daqui quando a transmissão é
/// desta pessoa — ver [`TelaEmCurso::pedido`].
/// Tudo o que está sendo transmitido na sala em que esta pessoa está.
///
/// **Só a sala dela.** O servidor só anuncia uma transmissão a quem está lá
/// dentro, e listar outra aqui seria a casca contando algo que a sessão não viu.
///
/// Ordenada pelo nome da transmissão, que é crescente: sem ordem, um mapa
/// devolveria as linhas em ordem diferente a cada desenho, e a lista piscaria
/// de lugar duas vezes por segundo.
pub fn transmissoes_de(room: &Room, assistida: Option<ScreenId>) -> Vec<TransmissaoNaSala> {
    let Some(voice_room) = room.current_voice_room else {
        return Vec::new();
    };
    let mut lista: Vec<TransmissaoNaSala> = room
        .telas
        .values()
        .filter(|tela| tela.voice_room == voice_room)
        .map(|tela| TransmissaoNaSala {
            tela: tela.screen.0,
            de: tela.person.0,
            e_minha: room.me == Some(tela.person),
            assistida: assistida == Some(tela.screen),
            espectadores: tela.espectadores,
        })
        .collect();
    lista.sort_by_key(|transmissao| transmissao.tela);
    lista
}

/// A transmissão de um `ScreenId`, se ela está acontecendo na sala desta pessoa.
///
/// **Por identidade, sempre.** A versão anterior pegava a primeira transmissão
/// que encontrasse no mapa da sala — ver o doc de `seele_ffi::Snapshot::tela` para o que
/// isso custava. ADR 0054.
pub fn tela_por_id(
    room: &Room,
    tela: ScreenId,
    pedido: Option<LimitesDeTela>,
) -> Option<TelaEmCurso> {
    let voice_room = room.current_voice_room?;
    let encontrada = room
        .telas
        .values()
        .find(|candidata| candidata.screen == tela && candidata.voice_room == voice_room)?;
    let e_minha = room.me == Some(encontrada.person);
    Some(TelaEmCurso {
        tela: encontrada.screen.0,
        de: encontrada.person.0,
        e_minha,
        // **O número do servidor**, que conta assinaturas de verdade. O de antes
        // era o roster desta máquina menos quem compartilha, e incluía quem
        // escolheu não assistir — duas contagens para a mesma pergunta.
        espectadores: encontrada.espectadores,
        parada: None,
        // Só para quem compartilha, e a conferência é o campo inteiro: o teto é
        // escolha de quem transmite e não viaja no fio, então o que esta
        // máquina guardou só descreve a **própria** transmissão. Mostrá-lo ao
        // lado da tela de outra pessoa seria a coluna «pedido» exibindo o que
        // um terceiro pediu na vez passada.
        pedido: if e_minha { pedido } else { None },
        // Quem sabe é a ponte de cada casca, e não o `Room`: ver
        // `seele_ffi::Shared::vestir_o_codificador`.
        codificador: None,
    })
}

/// A transmissão que **esta** pessoa está mandando, se há uma.
pub fn minha_tela_de(room: &Room, pedido: Option<LimitesDeTela>) -> Option<TelaEmCurso> {
    let voice_room = room.current_voice_room?;
    let eu = room.me?;
    let minha = room
        .telas
        .values()
        .find(|tela| tela.person == eu && tela.voice_room == voice_room)?;
    tela_por_id(room, minha.screen, pedido)
}

/// O que o `Room` diz para o retrato, lido de uma vez, sob o cadeado de quem o
/// guarda.
///
/// Era o `Foto` de dentro do `Connection::snapshot`: os campos são lidos e o
/// cadeado é soltado antes de qualquer outra coisa (o R12 da revisão da v15),
/// e é por isso que a foto é uma cópia, e não um empréstimo do `Room`.
#[derive(Debug, Clone, PartialEq)]
pub struct FotoDaSala {
    /// Base integral e tag por identidade; alias permanece nos campos antigos.
    pub identidades_apresentadas: std::collections::BTreeMap<u64, (String, String)>,
    /// Quem esta sessão é, quando o servidor já a apresentou.
    pub instancia_me: Option<PersonId>,
    /// O apelido desta pessoa no roster, quando o roster a conhece.
    pub nickname: Option<String>,
    /// O nome do servidor.
    pub server: String,
    /// As salas de voz, com quem está em cada uma.
    pub voice_rooms: Vec<VoiceRoom>,
    /// Todo mundo conectado. Ver [`presentes_de`].
    pub presentes: Vec<Person>,
    /// As linhas de texto.
    pub channels: Vec<Channel>,
    /// A perda que o servidor contou, de zero a um. **`None` quando ele não
    /// mediu** (desde a 0.17, o anfitrião ICE-lite nem sempre conta a perda):
    /// não medido não é zero, e nenhum zero sintético entra no lugar.
    pub loss_fraction: Option<f32>,
    /// O aviso em curso.
    pub notice: Option<Notice>,
    /// O que esta pessoa pode fazer.
    pub permissions: Vec<Permission>,
    /// A transmissão escolhida, se ela está acontecendo na sala desta pessoa.
    pub tela: Option<TelaEmCurso>,
    /// A transmissão desta pessoa, se há uma.
    pub minha_transmissao: Option<TelaEmCurso>,
    /// Tudo o que se transmite na sala desta pessoa.
    pub transmissoes: Vec<TransmissaoNaSala>,
    /// Por que a sessão acabou, se acabou.
    pub ended: Option<EndReason>,
    /// O tema do servidor, se ele declarou um.
    pub tema: Option<TemaDaSessao>,
    /// A marca dos cargos desta sessão (`Room::cargos`, ADR 0064).
    pub cargos_revision: u64,
    /// A marca dos perfis (`Room::perfis_marca`, protocolo 12).
    pub perfis_revision: u64,
    /// As imagens do próprio perfil que a migração deixou para trás.
    pub pendencia_do_perfil: Vec<seele_proto::perfil::LadoDoPerfil>,
    /// O servidor cego (ADR 0076), `None` num servidor comum.
    pub cego: Option<crate::sala_cega::RetratoCego>,
    /// O banner do servidor (protocolo 18), `None` sem banner.
    pub banner_do_servidor: Option<BannerDoServidor>,
    /// O ícone animado do servidor (protocolo 18), `None` sem ele.
    pub icone_animado_do_servidor: Option<BannerDoServidor>,
    /// Se a aparência do servidor é pública (protocolo 20), só a quem
    /// administra.
    pub aparencia_publica: Option<bool>,
    /// O teto da tela do uso justo (protocolo 18), `None` livre.
    pub teto_da_tela: Option<crate::state::TetoDaTela>,
    /// A chamada desta conta noutro aparelho (protocolo 20), `None` sem ela.
    pub chamada_noutro_aparelho: Option<crate::state::ChamadaNoutroAparelho>,
    /// A sala de onde este aparelho foi tirado por outro (protocolo 20).
    pub chamada_tirada: Option<VoiceRoomId>,
    /// A sala de que a pessoa está fora sem ter pedido, e por quê.
    pub fora_da_chamada: Option<crate::state::ForaDaChamada>,
}

/// **O banner do servidor como a casca o vê** (protocolo 18, SEELE 2.0.2): a
/// referência, com o hash em hexadecimal. A casca guarda o último hash que
/// desenhou e pede os bytes pelo hash (`banner_do_servidor` da conexão) quando
/// ele muda; o servidor guarda o arquivo pelo mesmo hash, para sempre.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BannerDoServidor {
    /// O SHA-256 dos bytes, em hexadecimal minúsculo.
    pub hash: String,
    /// O tipo, conferido pelo servidor nos bytes: `Png`, `Jpeg`, `Gif` ou
    /// `Webp`.
    pub tipo: seele_proto::perfil::TipoDaImagem,
    /// O tamanho em bytes.
    pub bytes: u32,
}

impl From<seele_proto::perfil::ImagemDoPerfil> for BannerDoServidor {
    fn from(imagem: seele_proto::perfil::ImagemDoPerfil) -> Self {
        Self {
            hash: seele_proto::attachment::hex(&imagem.hash),
            tipo: imagem.tipo,
            bytes: imagem.bytes,
        }
    }
}

/// A parte do `Snapshot` que sai do `Room`, **com os nomes de campo dele**.
///
/// O navegador manda à casca exatamente este JSON no lugar dessa parte, e o
/// `seele-ffi` monta o `Snapshot` a partir dele: o apelido com o recurso do
/// digitado e as sete permissões saem daqui, e não de duas contas. A
/// conformidade dos dois produtores (`dois_produtores_de_snapshot.rs`) confere,
/// campo a campo, que o JSON deste e o do `Snapshot` do desktop são o mesmo
/// depois das mesmas mensagens. O doc de cada campo é o do `Snapshot`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RetratoDaSala {
    /// Base integral e tag por identidade.
    pub identidades_apresentadas: std::collections::BTreeMap<u64, (String, String)>,
    /// O nome do servidor.
    pub server: String,
    /// Quem esta sessão é.
    pub me: Option<u64>,
    /// O apelido desta pessoa: o do roster, ou o digitado ao conectar.
    pub nickname: String,
    /// As salas de voz.
    pub voice_rooms: Vec<VoiceRoom>,
    /// Todo mundo conectado.
    pub presentes: Vec<Person>,
    /// As linhas de texto.
    pub channels: Vec<Channel>,
    /// O aviso em curso.
    pub notice: Option<Notice>,
    /// Pode criar, renomear e apagar salas de voz.
    pub may_manage_voice_rooms: bool,
    /// Pode expulsar.
    pub may_kick: bool,
    /// Pode banir.
    pub may_ban: bool,
    /// Pode remover mensagens.
    pub may_remove_message: bool,
    /// Pode mover pessoas entre salas.
    pub may_move_person: bool,
    /// Pode mudar o nome e o ícone do servidor.
    pub may_customise_server: bool,
    /// Pode apagar salas.
    pub may_delete_rooms: bool,
    /// A transmissão escolhida.
    pub tela: Option<TelaEmCurso>,
    /// A transmissão desta pessoa.
    pub minha_transmissao: Option<TelaEmCurso>,
    /// Tudo o que se transmite na sala desta pessoa.
    pub transmissoes: Vec<TransmissaoNaSala>,
    /// Por que a sessão acabou.
    pub ended: Option<EndReason>,
    /// O tema do servidor.
    pub tema_do_servidor: Option<TemaDaSessao>,
    /// **A marca dos cargos desta sessão** (ADR 0064): sobe a cada
    /// `QuadroDeCargos`, `SuasPermissoes` ou `CargoRecusado` dobrado no `Room`.
    /// Da SALA, e não contada por quem dobra: mora em `Room::cargos`, que é o
    /// mesmo nos dois produtores (desktop e navegador), e por isso sai igual
    /// dos dois pela mesma conta. A casca relê os cargos quando ela anda.
    pub cargos_revision: u64,
    /// **A marca dos perfis públicos** (0.19, protocolo 12): sobe a cada
    /// `Perfis` fechado, `PerfilMudou` e reabertura que apagou perfis. O mesmo
    /// acordo do `person_icons_revision`: a casca guarda a última que desenhou e
    /// relê [`crate::state::Room::perfis_em_ordem`] (pelo `perfis()` da
    /// conexão) quando ela anda — **a lista nunca entra no retrato**, como o
    /// FORA DO AR. Da SALA, e não contada por quem dobra: os dois produtores a
    /// leem do mesmo `Room`.
    pub perfis_revision: u64,
    /// **Os lados do próprio perfil cuja imagem a migração não trouxe**
    /// (`PendenciaDoPerfil`): vazia é o normal. O editor diz «Sua capa do
    /// PERFIS não pôde ser trazida. Escolha de novo.» e a pendência sai quando
    /// o servidor confirma a imagem nova.
    pub pendencia_do_perfil: Vec<seele_proto::perfil::LadoDoPerfil>,
    /// **O servidor cego** (ADR 0076): se este app tem a chave, as épocas, o
    /// aviso ao dono e a última recusa. Fora do JSON num servidor comum, para
    /// o retrato de sempre continuar byte a byte o mesmo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cego: Option<crate::sala_cega::RetratoCego>,
    /// **O banner do servidor** (protocolo 18, SEELE 2.0.2): a referência, ou
    /// `None` quando o servidor não tem um (ou fala só até o 17). A casca pede
    /// os bytes pelo hash quando ele muda.
    pub banner_do_servidor: Option<BannerDoServidor>,
    /// **O ícone animado do servidor** (protocolo 18, SEELE 2.0.2): a
    /// referência da versão animada do ícone, na forma da do banner, ou
    /// `None`. A casca pede os bytes pelo hash quando ele muda e, sem ela,
    /// desenha o ícone PNG de sempre. Fora do JSON quando `None`, para o
    /// retrato de sempre continuar o mesmo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icone_animado_do_servidor: Option<BannerDoServidor>,
    /// **Se a aparência deste servidor é pública** (protocolo 20, ADR 0080):
    /// se ele mostra o nome e as imagens a quem ainda não entrou. Só quem
    /// administra a recebe, e a casca desenha a escolha só então. Fora do
    /// JSON quando `None`, para o retrato de sempre continuar o mesmo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aparencia_publica: Option<bool>,
    /// **O teto da tela do uso justo** (protocolo 18, SEELE 2.0.2): o servidor
    /// na VPS do SEELE passou da franquia de tráfego do mês, e a transmissão
    /// vai em no máximo esta altura e estes quadros até `ate`. Fora do JSON
    /// quando livre, para o retrato de sempre continuar byte a byte o mesmo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teto_da_tela: Option<crate::state::TetoDaTela>,
    /// **A chamada desta conta noutro aparelho** (protocolo 20, um lugar na
    /// chamada): a sala e o nome do aparelho, quando a mesma conta está
    /// sentada por outra conexão. A casca pergunta antes de entrar por esta:
    /// «Você está na chamada em outro aparelho (app no Mac). Entrar aqui tira
    /// o outro da chamada.» Fora do JSON quando `None`, para o retrato de
    /// sempre continuar o mesmo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chamada_noutro_aparelho: Option<crate::state::ChamadaNoutroAparelho>,
    /// **A sala de onde este aparelho foi tirado** porque a mesma conta entrou
    /// na chamada por outro (protocolo 20): a casca diz «Você entrou na
    /// chamada em outro aparelho.» com «Voltar para cá». Fora do JSON quando
    /// `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chamada_tirada: Option<VoiceRoomId>,
    /// **A sala de que a pessoa está fora sem ter pedido**: a moderação quis
    /// levá-la, ou o computador dormiu com ela na chamada. A casca diz o que
    /// houve e oferece a entrada. Fora do JSON quando `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fora_da_chamada: Option<crate::state::ForaDaChamada>,
}

impl FotoDaSala {
    /// A marca de quem fala, como esta ponta mediu ([`falas_da_minha_sala`]).
    ///
    /// **Manda nos dois sentidos, acende e apaga.** O servidor a amostra uma vez
    /// por segundo: chegava com até um segundo de atraso, perdia a fala curta, e
    /// ficava acesa depois de a pessoa calar.
    pub fn vestir_a_fala(&mut self, falas: &[(u64, bool)]) {
        let vestir = |pessoa: &mut Person| {
            if let Some((_, falando)) = falas.iter().find(|(quem, _)| *quem == pessoa.id) {
                pessoa.speaking = *falando;
            }
        };
        for sala in &mut self.voice_rooms {
            sala.people.iter_mut().for_each(vestir);
        }
        self.presentes.iter_mut().for_each(vestir);
    }

    /// O retrato desta foto. `digitado` é o apelido de quem conectou, lido só
    /// quando o roster ainda não conhece esta pessoa.
    ///
    /// **O nome vem do roster quando o roster nos conhece.** O apelido digitado
    /// é o que se escreveu ao conectar, e só isso. Trocar de apelido manda um
    /// comando, o servidor confirma com `PersonRenamed`, o roster muda — e um
    /// retrato que lesse o digitado mostraria o nome antigo para sempre. Foi
    /// relatado assim: «nome do usuário não altera em tempo real».
    ///
    /// O digitado continua sendo a resposta antes de o servidor apresentar esta
    /// conexão a si mesma: entre o `connect` e o `Welcome` não há roster, e um
    /// nome vazio ali seria a janela dizendo que ninguém está usando ela.
    #[must_use]
    pub fn retrato(self, digitado: impl FnOnce() -> String) -> RetratoDaSala {
        let pode = |permissao: Permission| self.permissions.contains(&permissao);
        RetratoDaSala {
            identidades_apresentadas: self.identidades_apresentadas,
            may_manage_voice_rooms: pode(Permission::ManageVoiceRooms),
            may_kick: pode(Permission::Kick),
            may_ban: pode(Permission::Ban),
            may_remove_message: pode(Permission::RemoveMessage),
            may_move_person: pode(Permission::MovePerson),
            may_customise_server: pode(Permission::AdministerServer),
            may_delete_rooms: pode(Permission::AdministerServer),
            nickname: self.nickname.unwrap_or_else(digitado),
            server: self.server,
            me: self.instancia_me.map(|person| person.0),
            voice_rooms: self.voice_rooms,
            presentes: self.presentes,
            channels: self.channels,
            notice: self.notice,
            tela: self.tela,
            minha_transmissao: self.minha_transmissao,
            transmissoes: self.transmissoes,
            ended: self.ended,
            tema_do_servidor: self.tema,
            cargos_revision: self.cargos_revision,
            perfis_revision: self.perfis_revision,
            pendencia_do_perfil: self.pendencia_do_perfil,
            cego: self.cego,
            banner_do_servidor: self.banner_do_servidor,
            icone_animado_do_servidor: self.icone_animado_do_servidor,
            aparencia_publica: self.aparencia_publica,
            teto_da_tela: self.teto_da_tela,
            chamada_noutro_aparelho: self.chamada_noutro_aparelho,
            chamada_tirada: self.chamada_tirada,
            fora_da_chamada: self.fora_da_chamada,
        }
    }
}

/// Quem está falando na sala em que estou, medido nesta ponta, pelo número de
/// cada pessoa.
///
/// `eu` é a marca desta pessoa, e `outros` diz, por `ssrc`, se há fala na voz
/// que chega de cada um. Quem fica de fora continua com o que o servidor disser: as
/// outras salas, e alguém de quem esta ponta não recebe voz.
#[must_use]
pub fn falas_da_minha_sala(
    room: &Room,
    eu: Option<bool>,
    outros: impl Fn(u32) -> Option<bool>,
) -> Vec<(u64, bool)> {
    let mut falas = Vec::new();
    if let Some(sala) = room.current_voice_room {
        for pessoa in room.roster(sala) {
            let fala = if room.me == Some(pessoa.id) {
                eu
            } else {
                pessoa.ssrc.and_then(|ssrc| outros(ssrc.get()))
            };
            falas.extend(fala.map(|falando| (pessoa.id.0, falando)));
        }
    }
    falas
}

/// O aviso do `Room` na forma da casca.
#[must_use]
pub fn aviso_de(notice: &crate::state::Notice) -> Notice {
    Notice {
        severity: notice.severity.into(),
        reason: notice.reason.into(),
        operator_text: notice.operator_text.clone(),
    }
}

/// O tema do servidor na forma da casca.
#[must_use]
pub fn tema_de(tema: &TemaDoServidor) -> TemaDaSessao {
    TemaDaSessao {
        mod_id: tema.mod_id.clone(),
        valores: tema.valores.clone(),
    }
}

/// A foto da sala para o retrato.
///
/// `escolhida` é a transmissão que esta pessoa escolheu assistir, e `pedido` o
/// teto que ela escolheu para a própria: as duas são escolhas desta ponta, e
/// nunca passaram pelo `Room` (ver [`tela_por_id`]).
#[must_use]
pub fn foto_da_sala(
    room: &Room,
    escolhida: Option<ScreenId>,
    pedido: Option<LimitesDeTela>,
) -> FotoDaSala {
    FotoDaSala {
        identidades_apresentadas: room.identidades_apresentadas.clone(),
        instancia_me: room.me,
        nickname: room
            .me
            .and_then(|me| room.people.get(&me))
            .map(|person| person.nickname.clone()),
        server: room.server.clone(),
        voice_rooms: voice_rooms_of(room),
        presentes: presentes_de(room),
        channels: lines_of(room),
        loss_fraction: room.telemetry.as_ref().and_then(|t| t.loss_fraction),
        notice: room.notice.as_ref().map(aviso_de),
        permissions: room.permissions.clone(),
        tela: escolhida.and_then(|tela| tela_por_id(room, tela, pedido)),
        minha_transmissao: minha_tela_de(room, pedido),
        transmissoes: transmissoes_de(room, escolhida),
        ended: room.ended.map(|end| end.reason.into()),
        tema: room.tema.as_ref().map(tema_de),
        cargos_revision: room.cargos.marca(),
        perfis_revision: room.perfis_marca,
        pendencia_do_perfil: room.pendencia_do_perfil.clone(),
        cego: crate::sala_cega::retrato_cego(room),
        banner_do_servidor: room.banner.map(BannerDoServidor::from),
        icone_animado_do_servidor: room.icone_animado.map(BannerDoServidor::from),
        aparencia_publica: room.aparencia_publica,
        teto_da_tela: room.teto_da_tela,
        chamada_noutro_aparelho: room.chamada_noutro_aparelho.clone(),
        chamada_tirada: room.chamada_tirada,
        fora_da_chamada: room.fora_da_chamada,
    }
}

/// A transmissão alheia que o **servidor** ligou sozinho, à parte da escolha.
///
/// O servidor liga todo mundo na primeira transmissão da sala. A imagem chega
/// (a leitura do fluxo vira `ScreenOpened`), mas a escolha da pessoa continua
/// sendo nenhuma — e o retrato, que lia só a escolha, dizia «ninguém está
/// compartilhando» por cima da imagem, com `assistida` falso. Os dois
/// produtores (o `seele-ffi` e o `seele-web`) guardam esta ao lado da escolha e
/// leem a assistida por [`assistida_no_retrato`].
///
/// # Por que ela não é uma escolha
///
/// Gravá-la como «escolheu esta» mudaria o sentido da recusa: recusar a que se
/// escolheu e recusar a que o servidor empurrou são decisões diferentes, e o
/// fim da escolhida devolveria uma escolha que ninguém fez.
///
/// # A identidade é a da leitura, e não a da tela
///
/// Cada abertura traz o número da leitura (`Aviso::TelaAbriu::leitura` no
/// desktop, a alça do fluxo no navegador), e o fim traz o mesmo. A abertura
/// nova **substitui** a guardada, sem somar; o fim só apaga a leitura que ele
/// de fato fecha. Contar por `ScreenId` deixava um fantasma: a troca de par
/// aborta a leitura da mesma tela, e a reabertura somava à que não ia fechar.
///
/// A geração é a volta do enlace em que a abertura chegou, e o fim da geração
/// ([`Self::nova_geracao`]) esquece a guardada.
///
/// # O fim vigente
///
/// [`Self::fechou`] também responde se o fim é o da leitura vigente daquela
/// tela — de qualquer tela, a própria inclusive. O de uma leitura já
/// substituída não deve apagar o palco nem a fila de som da que a substituiu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TelaLigada {
    ligada: Option<Ligada>,
    /// A leitura vigente de cada tela aberta, a própria inclusive.
    vigentes: std::collections::BTreeMap<ScreenId, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ligada {
    tela: ScreenId,
    geracao: u64,
    leitura: u64,
}

impl TelaLigada {
    /// A leitura `leitura` da tela `tela` abriu, na volta `geracao` do enlace.
    ///
    /// Ela passa a ser a vigente da tela. A própria transmissão não vira tela
    /// ligada: o espelho de quem compartilha também chega como abertura, e ele
    /// não é nada que o servidor tenha ligado.
    pub fn abriu(&mut self, room: &Room, tela: ScreenId, geracao: u64, leitura: u64) {
        self.vigentes.insert(tela, leitura);
        let e_minha = room
            .telas
            .get(&tela)
            .is_some_and(|anunciada| room.me == Some(anunciada.person));
        if e_minha {
            return;
        }
        self.ligada = Some(Ligada {
            tela,
            geracao,
            leitura,
        });
    }

    /// A leitura `leitura` da tela `tela` acabou. Devolve se ela era a vigente
    /// daquela tela; a de uma leitura substituída não apaga nada.
    pub fn fechou(&mut self, tela: ScreenId, leitura: u64) -> bool {
        if self
            .ligada
            .is_some_and(|guardada| guardada.tela == tela && guardada.leitura == leitura)
        {
            self.ligada = None;
        }
        if self.vigentes.get(&tela) == Some(&leitura) {
            self.vigentes.remove(&tela);
            true
        } else {
            false
        }
    }

    /// Se `leitura` é a leitura vigente de `tela`: só os quadros dela vão ao
    /// decodificador da casca, que conhece a tela e não a leitura.
    #[must_use]
    pub fn e_vigente(&self, tela: ScreenId, leitura: u64) -> bool {
        self.vigentes.get(&tela) == Some(&leitura)
    }

    /// Uma volta nova do enlace: a tela ligada da anterior é esquecida. As
    /// vigentes ficam, para que o fim atrasado de uma leitura de antes da queda
    /// ainda apague o palco dela — e só o dela.
    pub fn nova_geracao(&mut self) {
        self.ligada = None;
    }

    /// Esquece a tela, se for a guardada: quem a devolveu (`assistir` com
    /// `quero: false`) deixou de recebê-la.
    pub fn esquecer(&mut self, tela: ScreenId) {
        if self.ligada.is_some_and(|guardada| guardada.tela == tela) {
            self.ligada = None;
        }
    }

    /// Esquece a guardada se ela saiu da sala.
    pub fn esquecer_se_saiu(&mut self, room: &Room) {
        if let Some(guardada) = self.ligada {
            if !room.telas.contains_key(&guardada.tela) {
                self.ligada = None;
            }
        }
    }

    /// A tela ligada, se ela é da volta `geracao` do enlace.
    #[must_use]
    pub fn agora(&self, geracao: u64) -> Option<ScreenId> {
        self.ligada
            .filter(|ligada| ligada.geracao == geracao)
            .map(|ligada| ligada.tela)
    }
}

/// A transmissão que esta sessão está assistindo, para o retrato.
///
/// `escolhida` é a escolha explícita: `Some(Some(tela))` escolheu esta,
/// `Some(None)` escolheu **não** ver, e `None` é ninguém ter escolhido. A
/// escolha explícita vence — a recusa vale contra o religar do servidor, e o
/// retrato não pode dizer que assiste quem recusou. Só sem escolha vale a que o
/// servidor ligou.
#[must_use]
pub fn assistida_no_retrato(
    escolhida: Option<Option<ScreenId>>,
    ligada: Option<ScreenId>,
) -> Option<ScreenId> {
    match escolhida {
        Some(escolha) => escolha,
        None => ligada,
    }
}

/// **A pausa da transmissão desta pessoa**: qual tela, e o nome do motivo.
///
/// # Por que não mora no `Room`
///
/// Pelo mesmo motivo de [`TelaEmCurso::pedido`]: o `Room` é o que o servidor
/// contou, e o servidor não sabe desta pausa. Quem decide parar o vídeo é o
/// teto **desta máquina** (o §3.2: quando o sinal aperta, quem cede é a
/// imagem, e a voz fica), e só o motor desta ponta sabe que parou e por quê.
///
/// # O defeito que isto fecha
///
/// [`TelaEmCurso::parada`] existia, a casca já tinha a frase e o lugar dela
/// (`#palco-parada`), e o campo era **sempre** `None`: nada do que o motor
/// decidia chegava ao retrato. Quem transmitia via o próprio espelho
/// congelado e o botão em PARAR DE COMPARTILHAR, como se a sala estivesse
/// vendo.
///
/// # Presa à tela, e não solta
///
/// O nome do motivo anda junto do [`ScreenId`] de propósito: uma pausa
/// guardada sem dono vazaria para a próxima transmissão desta pessoa, que
/// nasceria «pausada» sem nunca ter parado.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParadaDaMinhaTela(Option<(ScreenId, &'static str)>);

impl ParadaDaMinhaTela {
    /// O teto parou o vídeo desta transmissão. `motivo` é o nome estável.
    ///
    /// Devolve se algo mudou, para quem avisa a casca não avisar à toa.
    pub fn parou(&mut self, tela: ScreenId, motivo: &'static str) -> bool {
        let nova = Some((tela, motivo));
        let mudou = self.0 != nova;
        self.0 = nova;
        mudou
    }

    /// O fluxo desta transmissão abriu de novo: a pausa acabou.
    ///
    /// Só apaga a pausa **desta** tela — a abertura da tela de outra pessoa
    /// não diz nada sobre a desta. Devolve se algo mudou.
    pub fn voltou(&mut self, tela: ScreenId) -> bool {
        let era_dela = self.0.is_some_and(|(pausada, _)| pausada == tela);
        if era_dela {
            self.0 = None;
        }
        era_dela
    }

    /// A transmissão acabou — a pessoa parou, ela caiu, a sessão acabou.
    pub fn esquecer(&mut self) {
        self.0 = None;
    }

    /// O nome do motivo, se **esta** tela está pausada.
    #[must_use]
    pub fn de(&self, tela: ScreenId) -> Option<&'static str> {
        self.0
            .and_then(|(pausada, motivo)| (pausada == tela).then_some(motivo))
    }
}

impl FotoDaSala {
    /// A mesma foto, dizendo que a transmissão **desta pessoa** está pausada.
    ///
    /// Escreve [`TelaEmCurso::parada`] em [`Self::minha_transmissao`] e, quando
    /// a tela assistida é a própria, em [`Self::tela`] também — é a mesma
    /// transmissão vista por dois campos, e as duas frases da casca
    /// (`#tela-estado` e `#palco-parada`) leem um de cada.
    ///
    /// **Nunca na tela de outra pessoa**: a pausa é decisão do teto desta
    /// máquina sobre o que ela manda, e não diz nada sobre o que ela recebe.
    #[must_use]
    pub fn com_a_parada_da_minha_tela(mut self, parada: ParadaDaMinhaTela) -> Self {
        for tela in [self.minha_transmissao.as_mut(), self.tela.as_mut()]
            .into_iter()
            .flatten()
        {
            if tela.e_minha {
                tela.parada = parada.de(ScreenId(tela.tela)).map(str::to_owned);
            }
        }
        self
    }
}

#[cfg(test)]
mod quem_fala {
    use super::*;
    use seele_proto::control::{
        PersonProfile, PersonState, Presence, ServerMessage, VoiceRoomInfo,
    };
    use seele_proto::ids::{SessionId, Ssrc};

    /// Somos a 7, na sala 1 com a 3 e a 4; a 5 está na sala 2. O `ssrc` de cada
    /// um é o número vezes dez, e o servidor diz de todos o mesmo.
    fn sala(o_servidor_diz: bool) -> Room {
        let mut room = Room::new();
        room.apply(&ServerMessage::Session {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(70),
            server: "Casa".into(),
            voice_rooms: [1, 2]
                .map(|id| VoiceRoomInfo {
                    id: VoiceRoomId(id),
                    name: format!("SALA-{id}"),
                    limit: 20,
                    password_required: false,
                    channel: None,
                })
                .into(),
            channels: Vec::new(),
            roles: Vec::new(),
            permissions: Vec::new(),
        });
        for (id, sala) in [(7, 1), (3, 1), (4, 1), (5, 2)] {
            let profile = PersonProfile {
                id: PersonId(id),
                nickname: format!("pessoa {id}"),
                roles: Vec::new(),
                material_e2ee: None,
            };
            let ssrc = Ssrc(u32::try_from(id * 10).expect("cabe"));
            room.apply(&ServerMessage::PersonPresent {
                profile: profile.clone(),
                ssrc,
            });
            room.apply(&ServerMessage::PersonJoined {
                voice_room: VoiceRoomId(sala),
                profile,
                ssrc,
            });
            room.apply(&ServerMessage::PersonState(PersonState {
                person: PersonId(id),
                muted: false,
                total_isolation: false,
                speaking: o_servidor_diz,
                presence: Presence::Available,
                signal: 90,
            }));
        }
        room.enter_voice_room(VoiceRoomId(1));
        room
    }

    /// Quem está com a marca acesa, nas salas e entre os presentes.
    fn acesas(room: &Room, eu: Option<bool>, outros: &[(u32, bool)]) -> Vec<u64> {
        let falas = falas_da_minha_sala(room, eu, |ssrc| {
            outros
                .iter()
                .find(|(quem, _)| *quem == ssrc)
                .map(|(_, fala)| *fala)
        });
        let mut foto = foto_da_sala(room, None, None);
        foto.vestir_a_fala(&falas);
        let marcadas = |pessoas: &mut dyn Iterator<Item = &Person>| {
            let mut ids: Vec<u64> = pessoas.filter(|p| p.speaking).map(|p| p.id).collect();
            ids.sort_unstable();
            ids
        };
        let nas_salas = marcadas(&mut foto.voice_rooms.iter().flat_map(|sala| &sala.people));
        assert_eq!(
            nas_salas,
            marcadas(&mut foto.presentes.iter()),
            "a sala e os presentes discordam de quem fala"
        );
        nas_salas
    }

    /// **O que esta ponta mede manda na minha sala, e acende e apaga**: o
    /// servidor atrasado não segura a marca de quem calou nem esconde a de quem
    /// começou. A 4, de quem não chega voz, e a 5, que está noutra sala,
    /// continuam com o que ele disser, mesmo que esta ponta diga outra coisa.
    #[test]
    fn a_medida_daqui_manda_na_minha_sala_e_so_nela() {
        let outra_sala = 50;
        assert_eq!(
            acesas(&sala(false), Some(true), &[(30, true), (outra_sala, true)]),
            [3, 7]
        );
        assert_eq!(
            acesas(
                &sala(true),
                Some(false),
                &[(30, false), (outra_sala, false)]
            ),
            [4, 5]
        );
    }

    /// Sem áudio nesta ponta, tudo é do servidor.
    #[test]
    fn sem_medida_vale_o_servidor() {
        assert_eq!(acesas(&sala(true), None, &[]), [3, 4, 5, 7]);
        assert_eq!(acesas(&sala(false), None, &[]), Vec::<u64>::new());
    }
}

#[cfg(test)]
mod a_parada_da_minha_tela {
    use super::*;
    use seele_proto::control::{ServerMessage, VoiceRoomInfo};
    use seele_proto::ids::{SessionId, Ssrc, VoiceRoomId};

    /// Somos a pessoa 7, na sala 1, onde a 7 transmite a tela 9 e a 3 a 11.
    fn sala() -> Room {
        let mut room = Room::new();
        room.apply(&ServerMessage::Session {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: vec![VoiceRoomInfo {
                id: VoiceRoomId(1),
                name: "SALA-01".into(),
                limit: 20,
                password_required: false,
                channel: None,
            }],
            channels: Vec::new(),
            roles: Vec::new(),
            permissions: Vec::new(),
        });
        room.enter_voice_room(VoiceRoomId(1));
        for (pessoa, tela) in [(7, 9), (3, 11)] {
            room.apply(&ServerMessage::ScreenShareStarted {
                voice_room: VoiceRoomId(1),
                person: PersonId(pessoa),
                screen: ScreenId(tela),
            });
        }
        room
    }

    /// **O retrato carrega a pausa da transmissão desta pessoa — e só dela.**
    #[test]
    fn o_retrato_carrega_a_parada_da_propria_transmissao_e_so_dela() {
        let room = sala();
        let mut parada = ParadaDaMinhaTela::default();

        // Sem pausa, nada: é o estado de sempre.
        let foto = foto_da_sala(&room, Some(ScreenId(9)), None).com_a_parada_da_minha_tela(parada);
        assert_eq!(foto.minha_transmissao.and_then(|tela| tela.parada), None);

        assert!(parada.parou(ScreenId(9), "SinalCritico"));
        // Assistindo a própria: os dois campos são a mesma transmissão.
        let foto = foto_da_sala(&room, Some(ScreenId(9)), None).com_a_parada_da_minha_tela(parada);
        assert_eq!(
            foto.minha_transmissao
                .and_then(|tela| tela.parada)
                .as_deref(),
            Some("SinalCritico"),
            "o motor pausou a transmissão desta pessoa e o retrato não diz: ela ficaria \
             olhando o espelho congelado, com o botão em PARAR DE COMPARTILHAR, como se a sala \
             estivesse vendo"
        );
        assert_eq!(
            foto.tela.and_then(|tela| tela.parada).as_deref(),
            Some("SinalCritico"),
            "a tela assistida é a própria e o palco não diz que ela parou"
        );

        // Assistindo a de outra pessoa: a dela não está pausada, a nossa está.
        let foto = foto_da_sala(&room, Some(ScreenId(11)), None).com_a_parada_da_minha_tela(parada);
        assert_eq!(
            foto.tela.and_then(|tela| tela.parada),
            None,
            "a pausa do que esta máquina manda foi escrita na tela de outra pessoa"
        );
        assert_eq!(
            foto.minha_transmissao
                .and_then(|tela| tela.parada)
                .as_deref(),
            Some("SinalCritico")
        );
    }

    #[test]
    fn a_volta_apaga_a_parada_e_so_a_da_propria_tela() {
        let mut parada = ParadaDaMinhaTela::default();
        assert!(parada.parou(ScreenId(9), "AbaixoDoPiso"));
        assert!(
            !parada.parou(ScreenId(9), "AbaixoDoPiso"),
            "a mesma pausa dita duas vezes contou como mudança"
        );

        // A abertura da tela de outra pessoa não é a volta da nossa.
        assert!(!parada.voltou(ScreenId(11)));
        assert_eq!(parada.de(ScreenId(9)), Some("AbaixoDoPiso"));

        assert!(parada.voltou(ScreenId(9)));
        assert_eq!(parada.de(ScreenId(9)), None);

        // E a pausa não vaza para a transmissão seguinte, de outro nome.
        assert!(parada.parou(ScreenId(9), "SinalCritico"));
        assert_eq!(parada.de(ScreenId(10)), None);
        parada.esquecer();
        assert_eq!(parada.de(ScreenId(9)), None);
    }

    /// **O mesmo anúncio duas vezes é uma tela só.** O servidor repete o
    /// `ScreenShareStarted` de propósito: a sessão que acaba de abrir assina o
    /// barramento antes de varrer as telas no ar, e uma transmissão que comece
    /// entre as duas chega pelos dois caminhos (`seele-server`, `session.rs`;
    /// visto na bateria da 2.0.7). O retrato que as duas cascas desenham tem de
    /// listar uma transmissão, com a contagem de quem assiste preservada.
    #[test]
    fn o_anuncio_repetido_e_uma_transmissao_so_no_retrato() {
        let mut room = sala();
        room.apply(&ServerMessage::ScreenViewers {
            tela: ScreenId(11),
            quantos: 2,
        });
        room.apply(&ServerMessage::ScreenShareStarted {
            voice_room: VoiceRoomId(1),
            person: PersonId(3),
            screen: ScreenId(11),
        });
        let foto = foto_da_sala(&room, Some(ScreenId(11)), None);
        let listadas: Vec<(u32, u64, u32)> = foto
            .transmissoes
            .iter()
            .map(|t| (t.tela, t.de, t.espectadores))
            .collect();
        assert_eq!(
            listadas,
            vec![(9, 7, 0), (11, 3, 2)],
            "o anúncio repetido virou outra transmissão, ou zerou quem assistia"
        );
        assert_eq!(foto.tela.map(|t| (t.tela, t.espectadores)), Some((11, 2)));
    }
}
