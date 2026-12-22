//! The server's shared state: storage, the write batch, and the event bus.
//!
//! `specs/04-servidor-seele.md` puts voice room state in a task per voice room with no global
//! lock. Text is different: it is one durable log per Channel, and the thing worth
//! avoiding is not contention but `fsync` per message. So storage sits behind a
//! single mutex — SQLite in WAL mode has one writer anyway — and the batching
//! happens in [`spawn_writer`].
//!
//! # Confirmation order
//!
//! A message is broadcast **after** its batch commits, never before. The
//! acceptance criterion in `specs/04-servidor-seele.md` is "reinício não perde
//! mensagem confirmada ao cliente", and announcing before the commit is exactly
//! how that promise gets broken by a power cut nobody planned for.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use seele_proto::control::{ChannelInfo, PersonProfile, PersonState, ServerMessage, VoiceRoomInfo};
use seele_proto::ids::{ChannelId, MessageId, PersonId, ScreenId, SessionId, Ssrc, VoiceRoomId};
use tokio::sync::{broadcast, mpsc, Mutex};

use crate::persistence::messages::{Gravacao, Messages, PendingMessage, StoredMessage};
use crate::persistence::Persistence;

/// How long the writer waits before committing what it has.
///
/// `specs/04-servidor-seele.md`: "flush por tempo (~200 ms)". Long enough that a
/// busy Channel commits once instead of fifty times; short enough that a message
/// still feels sent immediately.
pub const FLUSH_INTERVAL: Duration = Duration::from_millis(200);

/// Quantos eventos o barramento guarda para a sessão mais atrasada.
///
/// Passado o anel, o `broadcast` descarta o mais antigo e a sessão que não o
/// leu recebe `Lagged` — e se despede com `FellBehind` (ver o braço em
/// `session.rs`). É o desenho certo para quem **parou de ler**, e só para ele.
pub const ANEL_DO_BARRAMENTO: usize = 1024;

/// O maior lote que o escritor grava e anuncia de uma vez.
///
/// **A pendência 61.** O lote não tinha teto: o escritor juntava tudo o que
/// chegasse em [`FLUSH_INTERVAL`] e anunciava num laço sem `await`. Medido com
/// o cliente de verdade (`seele-conformance/tests/medida_do_barramento.rs`): 17
/// pessoas × 58 mensagens (986) não passavam ninguém para trás, e 18 × 58
/// (1 044) passavam **todas** as sessões vivas de uma vez, inclusive quem lia
/// depressa e quem nem estava no canal. Num servidor aberto, 18 conexões de um
/// script derrubavam todo mundo. O guarda pela porta de fora é
/// `rajada_de_muitos.rs`, e o deste teto sozinho é
/// `o_lote_cheio_e_gravado_sem_esperar_o_relogio`, abaixo.
///
/// Um quarto do anel: um anúncio sozinho nunca o enche, e sobra lugar para o
/// lote seguinte e para o resto do barramento (um `PersonState` por pessoa por
/// segundo) antes de quem lê depressa voltar a ler.
pub const TETO_DO_LOTE: usize = ANEL_DO_BARRAMENTO / 4;

// O teto do lote é uma fração do anel, e a conta tem de continuar fechando se um
// dos dois mudar.
const _: () = assert!(
    TETO_DO_LOTE * 4 <= ANEL_DO_BARRAMENTO,
    "um lote do escritor pode encher mais de um quarto do anel do barramento"
);

/// Events every connection may care about.
///
/// Broadcast to all, filtered per connection. `specs/04-servidor-seele.md` sizes
/// a server at ~50 people, so filtering at the edge costs nothing and keeps the
/// bus from needing to know who is subscribed to what.
#[derive(Debug, Clone)]
pub enum Event {
    /// A subida medida do servidor andou, e quem está conectado precisa saber.
    ///
    /// **O `HostUplink` deixou de ser dito uma vez só.** Ele saía na entrada da
    /// sessão com o comentário «é uma declaração de configuração e não uma
    /// medida: enquanto ninguém medir, ela não muda de faixa e não há segundo
    /// quadro a mandar». Agora alguém mede, e o segundo quadro existe.
    HostUplink {
        /// A subida estimada, em bits por segundo.
        bps: u32,
    },
    /// A message was committed and is now durable.
    MessagePosted(StoredMessage),
    /// A message was edited.
    MessageEdited {
        /// Which Channel.
        channel: ChannelId,
        /// Which message.
        id: MessageId,
        /// New body.
        body: String,
    },
    /// **Esta** mensagem não foi gravada, e por quê.
    ///
    /// Vai para o barramento como as outras, e a sessão de quem escreveu é a
    /// única que a repassa — quem recebe a recusa é o autor. Ver
    /// `session::translate`.
    ///
    /// Existe porque o escritor é assíncrono: quem enfileira já respondeu ao
    /// cliente «enfileirado», e a gravação acontece até 200 ms depois, longe
    /// daquela conexão. Sem um evento, uma gravação que falha não tem caminho de
    /// volta até a pessoa que escreveu — e era o que acontecia (R04, R05).
    MessageRejected {
        /// O canal a que ela se destinava.
        channel: seele_proto::ids::ChannelId,
        /// Quem escreveu, e o filtro da difusão.
        author: seele_proto::ids::PersonId,
        /// A chave que quem escreveu escolheu.
        client_message_id: Option<seele_proto::ids::ClientMessageId>,
        /// Por quê, de uma lista fechada.
        reason: seele_proto::control::MessageRefusal,
    },
    /// A retenção apagou histórico. R15.
    ///
    /// Vai para todo mundo sem filtro de canal: a limpeza é por idade e
    /// atravessa os canais, e uma casca que tem a última página na tela está
    /// mostrando mensagens que já não existem. Sem este aviso, a próxima busca de
    /// histórico as perderia sem explicação — que é o defeito desta casa, o
    /// produto sabendo e não contando.
    HistoricoApagado {
        /// Quantas linhas saíram.
        apagadas: usize,
    },
    /// Os cargos mudaram (ADR 0064): o `QuadroDeCargos` novo
    /// vai a toda sessão, e as `afetadas` recebem as permissões delas de novo e
    /// recalculam o que guardavam (o `may_speak` da voz), **na hora**.
    CargosMudaram {
        /// O `ServerMessage::QuadroDeCargos` novo.
        quadro: ServerMessage,
        /// Quem teve as permissões efetivas mudadas.
        afetadas: Vec<PersonId>,
    },
    /// A message was removed.
    MessageRemoved {
        /// Which Channel.
        channel: ChannelId,
        /// Which message.
        id: MessageId,
    },
    /// A person entered a voice room.
    PersonJoined {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// Who.
        profile: PersonProfile,
        /// Their media source.
        ssrc: Ssrc,
    },
    /// A person left a voice room.
    PersonLeft {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// Who.
        person: PersonId,
    },
    /// A person connected to the server, whatever room they are in.
    PersonPresent {
        /// Who, and what they are called.
        quem: Occupant,
    },
    /// A person's connection ended.
    PersonGone {
        /// Who.
        person: PersonId,
    },
    /// **A marca da ponte de um presente mudou** (protocolo 14, ADR 0074):
    /// entrou pela ponte de um amigo, ou voltou por outro caminho (`None`).
    PelaPonte {
        /// Who.
        person: PersonId,
        /// O nome do amigo, ou `None` para tirar a marca.
        ponte: Option<String>,
    },
    /// A person's state changed, including their Sync Ratio.
    PersonState(PersonState),
    /// A voice room was created.
    ///
    /// Announced to **everybody**, the person who asked included, and this is the
    /// difference between a feature and a demonstration: a room that only shows
    /// up on the next handshake is a room whose maker has to tell their friends
    /// to reconnect before they can use it.
    VoiceRoomCreated {
        /// The voice room, as it now exists.
        voice_room: VoiceRoomInfo,
    },
    /// A Channel was created.
    ChannelCreated {
        /// The Channel, as it now exists.
        channel: ChannelInfo,
    },
    /// A voice room was renamed.
    VoiceRoomRenamed {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// Its new name.
        name: String,
    },
    /// A Channel was renamed.
    ChannelRenamed {
        /// Which Channel.
        channel: ChannelId,
        /// Its new name.
        name: String,
    },

    // ---- what the server calls itself ----
    //
    // The same shape as `VoiceRoomRenamed`, one level up: committed first, announced
    // after, forwarded to every connection including the one that asked.
    //
    // Announced to **everybody** for the reason `VoiceRoomCreated` gives, and here it
    // is sharper than for a room: a name is drawn in the header of every open
    // window, so a rename that only reached the next handshake would put the new
    // name on the screen of whoever typed it and the old one on everybody
    // else's — which is the exact failure ADR 0032 says not to ship.
    /// The server was renamed.
    ServerRenamed {
        /// What it is called now.
        name: String,
    },
    /// The server's icon changed, or was taken down.
    ///
    /// The bytes travel on the bus rather than a "go and read it again": the bus
    /// is what every connection is already draining, and telling fifty sessions
    /// to each take the PERSISTENCE lock and read the same 8 KiB row would be fifty
    /// reads of a value one reader already has in its hand.
    ServerIconChanged {
        /// The picture, or `None` when it was taken down.
        icon: Option<Vec<u8>>,
    },
    /// O banner do servidor mudou, ou foi tirado (protocolo 18): só a
    /// referência do arquivo em `perfis/`, como no anúncio. O portão do 18 é o
    /// de sempre, na escrita (`entende_a_mensagem`).
    ServerBannerChanged {
        /// A imagem, ou `None` quando foi tirada.
        banner: Option<seele_proto::perfil::ImagemDoPerfil>,
    },
    /// O ícone animado que vale mudou (protocolo 18): chegou, foi trocado, ou
    /// deixou de valer porque o ícone PNG mudou ou saiu. Só a referência.
    ServerIconImageChanged {
        /// A imagem, ou `None` quando não há versão animada que valha.
        icone: Option<seele_proto::perfil::ImagemDoPerfil>,
    },
    /// O teto da tela deste servidor mudou (o uso justo de tráfego,
    /// protocolo 18): a frota gravou outro, tirou o dele, ou ele venceu. Ver
    /// [`crate::persistence::tela_teto`]. O portão do 18 é o de sempre, na
    /// escrita (`entende_a_mensagem`).
    TetoDaTela {
        /// O teto, ou `None` quando a tela ficou livre.
        teto: Option<crate::persistence::tela_teto::TetoDaTela>,
    },

    /// O tema do servidor mudou: um MOD com a porta declarou outro, ou tirou o
    /// dele (rascunho da API 6, §9).
    ///
    /// O tema vai no barramento, e não um «vá ler de novo», pela razão do
    /// ícone logo acima: cada sessão já drena o barramento, e cinquenta leituras
    /// do mesmo valor no banco seriam cinquenta tomadas do mutex por um dado
    /// que quem gravou já tem na mão.
    ///
    /// **Só a troca em vigor.** Ligar e desligar o MOD não passam por aqui: eles
    /// mudam o conjunto exigido, a sessão acaba (`ModsMudaram`), e o tema chega
    /// na reconexão, logo depois do `Session`.
    TemaMudou {
        /// O tema de agora, ou nenhum.
        tema: Option<seele_proto::control::TemaDoServidor>,
    },

    /// A metade de servidor de um MOD avisou as janelas dele (rascunho da API
    /// 6, §7.3): já passou pela taxa do `Avisador`, e cada sessão o manda se a
    /// pessoa pode ler o canal.
    ModAviso {
        /// O MOD que avisa, e cujas janelas recebem.
        mod_id: String,
        /// O canal do aviso; `None` é o servidor inteiro.
        canal: Option<ChannelId>,
        /// A carga, em JSON.
        carga: String,
    },

    /// A imagem de alguém mudou.
    ///
    /// Difundida a todos, como a do servidor — mas com o dono junto, porque a
    /// figura é de uma pessoa e não do lugar. Quem recebe troca a imagem
    /// daquela linha do roster e de mais nenhuma.
    /// Alguém trocou de apelido.
    ///
    /// Difundido a todos. O histórico não é tocado: cada mensagem guarda o
    /// apelido de quando foi escrita, e é decisão de produto que continue
    /// mostrando aquele.
    PersonRenamed {
        /// Quem.
        person: PersonId,
        /// O nome novo.
        nickname: String,
    },
    /// A imagem de alguém mudou.
    ///
    /// Difundida a todos, como a do servidor — mas com o dono junto, porque a
    /// figura é de uma pessoa e não do lugar. Quem recebe troca a imagem
    /// daquela linha do roster e de mais nenhuma.
    PersonIconChanged {
        /// De quem.
        person: PersonId,
        /// A figura, ou `None` quando foi tirada.
        icon: Option<Vec<u8>>,
    },
    /// O perfil de alguém mudou (texto, cor, efeito, foto ou capa), **depois do
    /// commit** (PERFIS, 0.19).
    ///
    /// Difundido a todos, como o nome. Quem fala o protocolo 11 não o recebe:
    /// `entende_a_mensagem` o cala, e esse par segue vendo apelido e ícone.
    PerfilMudou(seele_proto::perfil::PerfilPublico),
    /// **O selo do perfil de alguém mudou** (protocolo 18): o transporte que a
    /// pessoa publicou, ou `None` quando ela o tirou. Difundido a todos, como
    /// o perfil; quem negociou menos que o 18 não o recebe.
    SeloDoMembro {
        /// De quem.
        pessoa: PersonId,
        /// O transporte, como veio, ou `None`.
        selo: Option<String>,
    },
    /// Um envio de imagem de perfil foi recusado: **só para quem enviou**.
    ///
    /// O envio corre num fluxo próprio, que responde com texto; este evento é
    /// como a mesma recusa chega ao fluxo de controle como `PerfilRecusado`,
    /// onde o editor a espera.
    PerfilRecusado {
        /// Quem enviou.
        pessoa: PersonId,
        /// Por quê.
        motivo: seele_proto::perfil::RecusaDePerfil,
    },
    /// Alguém passou a ser membro deste servidor: uma conta criada agora.
    ///
    /// Difundido a todos, pela mesma razão do [`Self::MembroBanido`]. Só na
    /// criação, e não na volta de quem já tinha conta (ver
    /// `Permissions::registrar_ou_achar`).
    MembroNovo {
        /// Quem.
        membro: seele_proto::control::Membro,
    },
    /// Alguém deixou de ser membro deste servidor, por banimento.
    ///
    /// Difundido a todos: o grupo FORA DO AR (D-fio-4) é do servidor inteiro,
    /// e quem foi banido sai dele para quem já estava na sala, e não só para
    /// quem entra depois. A sessão do banido é encerrada pelo
    /// [`Self::SessionEnded`], à parte.
    MembroBanido {
        /// Quem.
        person: PersonId,
    },

    // ---- moderation ----
    //
    // These two are the odd ones on this bus: every other event is something a
    // connection **forwards** to its client, and these are something a
    // connection **does to itself**. They are here anyway because a server has no
    // other way for one session to reach another — there is no map of live
    // sessions, deliberately, since `specs/04-servidor-seele.md` puts voice room state
    // in a task per voice room with no global lock. The bus already reaches every
    // connection; adding a registry of sessions beside it would be a second way
    // to find somebody, and the two would disagree the first time one of them
    // leaked.
    //
    // Addressed to one person, delivered to all, acted on by the one. At fifty
    // sessions that is forty-nine cheap comparisons, once, when an operator
    // presses a button.
    /// An operator ended a person's session.
    SessionEnded {
        /// Whose.
        person: PersonId,
        /// Which of the enumerated reasons to send them.
        reason: seele_proto::control::DisconnectReason,
    },
    /// **A chamada desta conta mudou de aparelho, de sala, ou acabou** (um
    /// lugar na chamada). Endereçado à pessoa e entregue a todos, como o
    /// [`Self::SessionEnded`]; cada conexão da pessoa o atende no laço da
    /// sessão, porque só ela sabe se é a conexão da chamada, a que acabou de
    /// ser tirada dela, ou outra.
    ChamadaDaConta {
        /// De quem.
        person: PersonId,
        /// A conexão que está na chamada agora, ou `None` se a conta saiu da
        /// chamada de vez.
        sessao: Option<SessionId>,
        /// A sala em que ela está, ou `None`.
        voice_room: Option<VoiceRoomId>,
        /// O nome do aparelho da conexão da chamada (vazio sem chamada).
        aparelho: String,
        /// A conexão que estava na chamada e foi tirada dela por esta entrada.
        tirada: Option<SessionId>,
    },
    /// An operator moved a person into a voice room.
    PersonMoved {
        /// Who.
        person: PersonId,
        /// Where to.
        voice_room: VoiceRoomId,
    },
    /// O servidor vai cair, e **toda** sessão se despede com este motivo.
    ///
    /// O par de [`Self::SessionEnded`] para todo mundo de uma vez: cada sessão
    /// o atende no mesmo braço da expulsão — escreve `Disconnecting { reason }`,
    /// espera a entrega e fecha a conexão. Quem o difunde é
    /// [`crate::Daemon::encerrar_avisando`], que só fecha o endpoint depois.
    ///
    /// **Interno, e fora do fio.** Nenhum quadro novo nasce dele: o que viaja é
    /// o `Disconnecting` que já existia.
    ///
    /// **Com a razão**, e não fixo em `ServerShuttingDown`: é o que quem
    /// hospeda manda ao fechar hoje (lote G-servidor da F5), e é por esta mesma
    /// via que a sala pessoal vai mandar `ChamadaEncerrada` ao desligar
    /// (Plano 2), sem um segundo caminho de despedida.
    ServidorEncerrando {
        /// O que cada sessão vai ler.
        reason: seele_proto::control::DisconnectReason,
    },

    /// A ligação da sala pessoal começou ou acabou ([`crate::campainha::Virada`]).
    ///
    /// Cada sessão de convidado confere se ainda tem lugar na ligação em que
    /// entrou, e a que não tem sai com `ChamadaEncerrada`. É a defesa de fundo
    /// da saída por conexão: nenhuma sessão viva atravessa de
    /// uma ligação para a seguinte, mesmo que a conta das conexões erre.
    ///
    /// **Interno, e fora do fio**, como [`Self::ServidorEncerrando`].
    LigacaoVirou,

    // ---- unmaking a room ----
    //
    // Both halves of the bus at once, and they are the first events that are.
    // Everything above is either something every connection **forwards** to its
    // client (a room was made) or something one connection **does to itself**
    // (you were kicked). These are both: every client has to stop drawing the
    // room, and the ones who were standing in it have to be turned out and told.
    //
    // Which is why the sessions concerned act on them in the loop and then
    // `continue`, rather than letting `translate` write the same frame twice.
    /// A voice room was destroyed.
    VoiceRoomDeleted {
        /// Which voice room.
        voice_room: VoiceRoomId,
    },
    /// A Channel was destroyed, and everything written in it with it.
    ChannelDeleted {
        /// Which Channel.
        channel: ChannelId,
    },

    // ---- compartilhamento de tela ----
    //
    // Só o controle passa por aqui. **Os quadros não**, e é a decisão medida do
    // §3 de `docs/superpowers/specs/2026-08-22-compartilhamento-de-tela-design.md`:
    // eles vão num fluxo unidirecional QUIC, e este barramento é um
    // `broadcast::Sender<Event>` que toda conexão drena — pôr 150 kB/s de vídeo
    // num anel que cinquenta sessões copiam seria o oposto exato do desenho.
    /// Alguém começou a compartilhar tela.
    ScreenShareStarted {
        /// Em qual voice room.
        voice_room: VoiceRoomId,
        /// Quem.
        person: PersonId,
        /// Como a transmissão se chama daqui em diante.
        screen: ScreenId,
    },
    /// Uma transmissão acabou.
    ScreenShareStopped {
        /// Em qual voice room.
        voice_room: VoiceRoomId,
        /// Qual transmissão.
        screen: ScreenId,
    },
    /// Quantas pessoas estão recebendo uma transmissão, agora.
    ///
    /// **N**, e ele é um termo do teto do §5.1 —
    /// `caminho de quem hospeda × 60% ÷ N` — que até aqui só existia dentro do
    /// servidor. Sem ele no fio, quem compartilha aplica um `min` com uma perna
    /// que inventa; com ele, a mesma conta é feita nas duas pontas a partir do
    /// mesmo número.
    ///
    /// Mandado pelo [`crate::voice_room::VoiceRoom`], que é o único lugar deste servidor que
    /// sabe quem está na sala sem perguntar a ninguém, e no mesmo instante em
    /// que ele refaz o teto. Dois donos de N seriam duas contas discordando no
    /// primeiro dia ruim.
    ScreenViewers {
        /// Em qual voice room.
        voice_room: VoiceRoomId,
        /// Qual transmissão.
        screen: ScreenId,
        /// Quantos assistem. Não conta quem compartilha.
        quantos: u32,
    },
    /// Alguém que assiste não tem de que predizer e pediu um quadro-chave.
    ///
    /// Endereçado a uma pessoa e entregue a todos, como o [`Self::SessionEnded`]
    /// — um servidor não tem outra maneira de uma sessão alcançar outra, e o
    /// barramento já é o que toda conexão drena.
    KeyFrameRequested {
        /// Qual transmissão.
        screen: ScreenId,
        /// Quem pediu.
        person: PersonId,
        /// A quem entregar: quem está compartilhando.
        sharer: PersonId,
    },

    // ---- o caminho entre pares ----
    //
    // Os dois são endereçados a **uma** pessoa e entregues a todas, como o
    // [`Self::KeyFrameRequested`] logo acima e pela mesma razão: um servidor
    // não tem outra maneira de uma sessão alcançar outra, e o barramento já é
    // o que toda conexão drena. Quem estreita a audiência é `session::translate`.
    //
    // São dois eventos e não um porque as duas pontas recebem coisas
    // diferentes: quem empresta recebe o endereço de quem vai assistir, e quem
    // assiste recebe o de quem empresta. Um evento só carregaria os dois pares
    // de endereços para as duas pontas, e cada uma leria o endereço da outra
    // sem precisar dele.
    /// O servidor apontou esta pessoa para servir uma transmissão a outra.
    SirvaTelaPara {
        /// Qual transmissão.
        screen: ScreenId,
        /// A quem entregar: quem empresta a subida.
        quem_empresta: PersonId,
        /// Onde alcançar quem vai assistir.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que quem vai assistir apresenta.
        impressao: String,
    },
    /// O servidor mandou esta pessoa buscar a imagem num par, e não nele.
    AssistaTelaPor {
        /// Qual transmissão.
        screen: ScreenId,
        /// A quem entregar: quem pediu para assistir.
        quem_assiste: PersonId,
        /// Onde alcançar quem empresta a subida.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que quem empresta apresenta.
        impressao: String,
    },
    // A apresentação **geral**, que o túnel de jogo usa: o motivo vai dentro e
    // `session::translate` o devolve ao fio de cada um. A tela continua nos dois
    // eventos de cima, de propósito: eles são o que o barramento publica para
    // quem observa a exposição de endereços (`seele-conformance`,
    // `tela_por_um_par`), e trocá-los é mudar um contrato que a prova da tela
    // lê. Quando a tela migrar, é só `apontar_um_par` emitir esta variante com
    // `MotivoDaApresentacao::Tela` — `translate` já devolve os mesmos bytes.
    /// O servidor apresentou esta pessoa à outra ponta de um par.
    Apresentacao {
        /// Por quê: a tela ou o túnel.
        motivo: crate::pares::MotivoDaApresentacao,
        /// A quem entregar.
        para: PersonId,
        /// Quem é a outra ponta. A tela não o diz no fio; o
        /// `SirvaTunelPara` diz quem vai jogar.
        com: PersonId,
        /// O papel de `para` nesta ligação.
        papel: crate::pares::Papel,
        /// Onde alcançar a outra ponta.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que a outra ponta apresenta.
        impressao: String,
    },

    // ---- o túnel de jogo (protocolo 12) ----
    /// O repasse cortou um canal que esta pessoa abriu (o túnel segue), e ela
    /// precisa saber por quê.
    ///
    /// Endereçado a uma pessoa e entregue a todas, como o [`Self::SirvaTelaPara`]:
    /// um servidor não tem outra maneira de uma sessão alcançar outra. Quem
    /// estreita a audiência é `session::translate`.
    TunelRecusado {
        /// A quem entregar: quem abriu o canal que o repasse cortou.
        para: PersonId,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// Por quê, enumerado.
        motivo: seele_proto::tunel::RecusaDeTunel,
    },
    /// Um túnel acabou, e esta pessoa precisa saber.
    ///
    /// Endereçado como o [`Self::TunelRecusado`] acima.
    TunelEncerrado {
        /// A quem entregar.
        para: PersonId,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// Por quê.
        motivo: seele_proto::tunel::MotivoDoFimDoTunel,
    },

    /// A máquina que serve um túnel precisa saber que `quem` deixou de poder
    /// alcançá-lo (perdeu a ação, saiu ou deixou o túnel).
    ///
    /// Endereçado como o [`Self::TunelRecusado`] acima. Vai só à máquina: quem
    /// perdeu o túnel já recebe o próprio [`Self::TunelEncerrado`].
    TunelRetirado {
        /// A máquina que serve.
        para: PersonId,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// Quem perdeu o direito.
        quem: PersonId,
    },

    // ---- a máquina de jogo (protocolo 12, API 8 parte 3) ----
    //
    // Os três primeiros são endereçados a **uma** pessoa e entregues a todas,
    // como o [`Self::TunelRetirado`] acima: quem estreita a audiência é
    // `session::translate`, e o corte por versão é de `entende_a_mensagem`.
    /// O servidor pede a `para` que rode a máquina de um servidor de jogo.
    PedidoDeMaquina {
        /// A quem mostrar a oferta.
        para: PersonId,
        /// Só esta conexão de `para`, quando o pedido é reenviado a uma sessão
        /// que chegou depois dele; `None` é toda sessão dela.
        conexao: Option<u64>,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O hash do pacote ligado.
        hash: String,
        /// O servidor de jogo.
        servidor: String,
        /// Quem pediu.
        pedido_por: PersonId,
        /// O que a pessoa vê antes de aceitar. Numa caixa: a oferta é o maior
        /// valor do barramento, e sem a caixa todo evento pagaria o tamanho
        /// dela.
        oferta: Box<seele_proto::maquina::OfertaDeMaquina>,
        /// Em que papel: a tela diz que é a reserva.
        papel: seele_proto::maquina::PapelDaMaquina,
    },
    /// Um aviso da metade de servidor à máquina.
    AvisoParaMaquina {
        /// A máquina.
        para: PersonId,
        /// A conexão que aceitou: só ela recebe. Outra sessão da mesma pessoa
        /// (o navegador, digamos) não é a máquina.
        conexao: u64,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O que o MOD mandou.
        carga: String,
    },
    /// O servidor dispensou a máquina de `para`.
    MaquinaDispensada {
        /// Quem operava.
        para: PersonId,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// Por quê.
        motivo: seele_proto::maquina::MotivoDaDispensa,
    },
    /// O livro das máquinas mudou. Não vai a cliente nenhum: é o que a metade
    /// de servidor (Task 5) escuta para os momentos dela.
    Maquina(crate::maquinas::MudancaDeMaquina),

    // ---- o bitrate adaptativo do ADR 0036 ----
    /// Quanto da voz de alguém não está chegando.
    ///
    /// Endereçado a uma pessoa e entregue a todas, como o
    /// [`Self::KeyFrameRequested`] acima e pelo mesmo motivo: um servidor não
    /// tem outra maneira de uma sessão alcançar outra, e a sala que mede não
    /// conhece sessão nenhuma. Quem estreita a audiência é `session::translate`.
    ///
    /// **A audiência é uma pessoa só**, e isso é promessa e não detalhe:
    /// difundir a perda de subida contaria a toda a sala a qualidade da rede de
    /// cada um.
    UplinkLoss {
        /// De quem é a subida medida.
        person: PersonId,
        /// Em que sala ela fala. **Não vai a cliente nenhum**: é o que deixa a
        /// sessão de quem a **ouve** descontar esta subida da perda que o
        /// cliente dela relata (`crate::sinal`), sem perguntar à sala quem
        /// está nela.
        voice_room: VoiceRoomId,
        /// A fração perdida, de zero a um.
        fraction: f32,
    },

    // ---- o teto contado do ADR 0038 ----
    /// Uma sala cresceu além do que a subida medida desta máquina comporta.
    ///
    /// Difundido, e entregue **só a quem tem `AdministerServer`** — o filtro
    /// mora no laço da sessão, e não em `translate`, porque conferir permissão é
    /// uma pergunta ao banco e `translate` é síncrona.
    ///
    /// Ninguém é impedido de nada por causa disto. É aviso, e o `limit` que quem
    /// hospeda escreveu continua sendo o único que barra alguém.
    VoiceRoomOverHostUplink {
        /// Qual sala cresceu.
        voice_room: VoiceRoomId,
        /// Quanto ela pede no pior caso, todos falando ao mesmo tempo.
        precisa_bps: u64,
        /// A subida medida desta máquina. Nunca zero: sem medida não há aviso.
        medido_bps: u32,
    },

    // ---- o servidor cego (ADR 0076) ----
    /// Um aviso cego, com o destino dito nele (`crate::cego::Destino`): a
    /// sessão de cada conexão decide se é dela.
    Cego(Arc<crate::cego::Aviso>),

    // ---- a aparência pública (protocolo 20, ADR 0080) ----
    /// O dono mostrou ou escondeu a aparência pública. Entregue **só a quem
    /// tem `AdministerServer`** e negociou o 20; o filtro mora no laço da
    /// sessão, como o de `VoiceRoomOverHostUplink`.
    AparenciaPublicaDefinida {
        /// A escolha que vale agora.
        publica: bool,
    },
}

/// Quem está compartilhando tela em cada sala de voz.
///
/// **Uma transmissão por sala de voz**, que é o §6 item 3 da spec de compartilhamento
/// de tela: *«uma transmissão por sala de voz na v1. Duas dobram a subida de
/// quem recebe e triplicam a interface»*. Quem chega depois perde a corrida e
/// **é avisado com nome** — `AlertReason::ScreenShareTaken` —, porque
/// `PermissionDenied` diria «você não pode» a quem pode.
///
/// Ao lado da [`Occupancy`] e não dentro dela: quem está sentado e quem está
/// transmitindo mudam por motivos diferentes e em momentos diferentes, e a
/// única coisa que os liga é a limpeza — sair da sala de voz encerra a transmissão,
/// que é o que [`Telas::encerrar_de`] existe para fazer numa chamada só.
#[derive(Debug, Default)]
pub struct Telas {
    /// Por sala: quem transmite, **de qual conexão**, e qual transmissão é.
    ///
    /// A sessão está aqui pelo mesmo motivo que está no [`Occupant`]: quem
    /// encerra precisa saber de qual conexão a transmissão é, ou a conexão velha
    /// de alguém, ao morrer, apaga a tela que a conexão nova dele acabou de
    /// abrir.
    por_voice_room: HashMap<VoiceRoomId, Vec<(PersonId, SessionId, ScreenId)>>,
}

// **Não há constante de quantas transmissões cabem numa sala, e isso é a
// decisão.**
//
// Ela já foi `1` e já foi `2`. Os dois números estavam errados pela mesma razão:
// o que uma transmissão a mais consome depende da subida da casa de quem hospeda
// e de quantas pessoas estão assistindo, e nenhuma constante sabe disso.
//
// Quem recusa é `VoiceRoom::tela_abriu`, quando o teto por cópia não cabe mais
// acima de `crate::tela::PISO_DE_BANDA_BPS` — e recusa com
// `AlemDoQueOHospedeiroCarrega`, que é uma frase que explica em vez de um número
// que ninguém entende. Numa casa com subida boa cabem várias; numa apertada, a
// segunda não cabe.

impl Telas {
    /// Registra uma transmissão.
    ///
    /// **Não recusa nada**, e é aí que a decisão mora: quem sabe se uma
    /// transmissão a mais cabe é o encaminhador, que mede a subida e conta as
    /// cópias — ver a nota acima e `VoiceRoom::tela_abriu`.
    ///
    /// Quem já transmite pedindo de novo **troca a própria tela** e não ocupa
    /// vaga nova: é um cliente que reabriu o botão, ou um `StartScreenShare`
    /// depois de reconectar. Mandar duas telas dobraria a subida de quem manda
    /// sem que ninguém tivesse pedido a segunda.
    ///
    /// # Por que devolve a tela trocada
    ///
    /// Porque a troca é o único ponto do desmonte em que a identidade da sessão é
    /// **sobrescrita** em vez de conferida — e sobrescrever calado deixa o
    /// `ScreenId` anterior desenhado para sempre em quem assiste: o cliente funde
    /// aditivamente, e só um `ScreenShareStopped` apaga um cabeçalho de
    /// transmissão. Devolvendo, quem chama anuncia o fim da antiga antes do começo
    /// da nova, e a substituição deixa de ser silenciosa. Achado por revisão
    /// independente; é a mesma família de «o produto sabe e não conta».
    #[must_use]
    pub fn comecar(
        &mut self,
        voice_room: VoiceRoomId,
        person: PersonId,
        sessao: SessionId,
        screen: ScreenId,
    ) -> Option<ScreenId> {
        let vagas = self.por_voice_room.entry(voice_room).or_default();

        if let Some(minha) = vagas.iter_mut().find(|(dono, _, _)| *dono == person) {
            let substituida = minha.2;
            minha.1 = sessao;
            minha.2 = screen;
            return Some(substituida);
        }
        vagas.push((person, sessao, screen));
        None
    }

    /// Encerra a transmissão desta pessoa nesta sala, se houver.
    ///
    /// Conferido, e não apagado às cegas: um `StopScreenShare` de quem não está
    /// transmitindo derrubaria a tela de quem está.
    ///
    /// Conferida também a **sessão**, pela mesma razão de [`Self::encerrar_de`]:
    /// numa queda silenciosa a conexão velha da pessoa segue viva por alguns
    /// segundos, e um `StopScreenShare` atrasado dela derrubaria a transmissão
    /// que a conexão nova acabou de abrir.
    pub fn parar(
        &mut self,
        voice_room: VoiceRoomId,
        person: PersonId,
        sessao: SessionId,
    ) -> Option<ScreenId> {
        let vagas = self.por_voice_room.get_mut(&voice_room)?;
        let onde = vagas
            .iter()
            .position(|(dono, de_quem, _)| *dono == person && *de_quem == sessao)?;
        let (_, _, screen) = vagas.remove(onde);
        if vagas.is_empty() {
            self.por_voice_room.remove(&voice_room);
        }
        Some(screen)
    }

    /// Encerra o que esta pessoa estivesse transmitindo, onde quer que fosse.
    ///
    /// Devolve as salas e as transmissões, porque alguém tem de anunciar o fim e
    /// quem chama nem sempre sabe a sala — uma sessão acaba em qualquer `?` do
    /// meio do laço dela. É o mesmo raciocínio de
    /// [`Occupancy::vacate_everywhere_da_sessao`].
    ///
    /// `sessao` é `Some` quando quem encerra é uma conexão, e aí só encerra o que
    /// **aquela** conexão abriu: sem isso, a conexão velha de alguém apagaria, ao
    /// morrer, a transmissão que a conexão nova dele acabou de abrir.
    pub fn encerrar_de(
        &mut self,
        person: PersonId,
        sessao: Option<SessionId>,
    ) -> Vec<(VoiceRoomId, ScreenId)> {
        let mut encerradas = Vec::new();
        for (voice_room, vagas) in &mut self.por_voice_room {
            if let Some(onde) = vagas.iter().position(|(dono, de_quem, _)| {
                *dono == person && sessao.is_none_or(|qual| *de_quem == qual)
            }) {
                let (_, _, screen) = vagas.remove(onde);
                encerradas.push((*voice_room, screen));
            }
        }
        self.por_voice_room.retain(|_, vagas| !vagas.is_empty());
        encerradas
    }

    /// Encerra tudo o que estivesse acontecendo numa sala que deixou de existir.
    pub fn encerrar_voice_room(&mut self, voice_room: VoiceRoomId) -> Vec<ScreenId> {
        self.por_voice_room
            .remove(&voice_room)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, _, screen)| screen)
            .collect()
    }

    /// Quem transmite esta tela, em qualquer sala.
    ///
    /// Para o pedido de quadro-chave que vem da mídia RTP de um espectador
    /// (`crate::midia`): ali a tela é a que este servidor pôs na faixa dele,
    /// e a sala já foi conferida no convite.
    #[must_use]
    pub fn dono(&self, screen: ScreenId) -> Option<PersonId> {
        self.por_voice_room
            .values()
            .flatten()
            .find(|(_, _, corrente)| *corrente == screen)
            .map(|(person, _, _)| *person)
    }

    /// Quem está transmitindo nesta sala.
    #[must_use]
    pub fn em(&self, voice_room: VoiceRoomId) -> Vec<(PersonId, ScreenId)> {
        self.por_voice_room
            .get(&voice_room)
            .map(|vagas| {
                vagas
                    .iter()
                    .map(|(dono, _, screen)| (*dono, *screen))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Onde esta pessoa está transmitindo, se está.
    ///
    /// A pergunta que o **encaminhamento** faz, e ela vem ao contrário de
    /// [`Self::em`] por um motivo concreto: a tarefa que aceita os fluxos
    /// unidirecionais de uma conexão vive fora do laço da sessão — é o que a
    /// impede de bloquear o controle — e por isso não enxerga em que sala o
    /// connection está. Este registro é a única fonte que sabe as duas coisas ao
    /// mesmo tempo, e é a mesma que decidiu a vaga. Perguntar a ela é o que
    /// garante que um fluxo de tela só é aceito de quem o controle já autorizou.
    ///
    /// Uma pessoa transmite **uma** tela por vez, mesmo com mais de uma vaga na
    /// sala: o que a segunda vaga permite é outra pessoa, não outra janela da
    /// mesma.
    ///
    /// A `sessao` é conferida porque quem pergunta é **uma conexão**: um fluxo
    /// aberto pela conexão velha de alguém não pode ser aceito como se fosse da
    /// transmissão que a conexão nova registrou — o cabeçalho ainda casaria, e o
    /// que chegaria à sala seriam duas fontes escrevendo o mesmo `ScreenId`.
    #[must_use]
    pub fn de(&self, person: PersonId, sessao: SessionId) -> Option<(VoiceRoomId, ScreenId)> {
        self.por_voice_room.iter().find_map(|(voice_room, vagas)| {
            vagas
                .iter()
                .find(|(dono, de_quem, _)| *dono == person && *de_quem == sessao)
                .map(|(_, _, screen)| (*voice_room, *screen))
        })
    }

    /// Tudo o que está acontecendo agora, achatado.
    ///
    /// Achatado e não devolvido como mapa porque o único chamador percorre a
    /// lista uma vez para escrever um quadro por transmissão — a mesma razão
    /// que [`Occupancy::everywhere`] dá.
    #[must_use]
    pub fn todas(&self) -> Vec<(VoiceRoomId, PersonId, ScreenId)> {
        self.por_voice_room
            .iter()
            .flat_map(|(voice_room, vagas)| {
                vagas
                    .iter()
                    .map(move |(person, _, screen)| (*voice_room, *person, *screen))
            })
            .collect()
    }
}

/// A voice room seat held open for a person who dropped.
///
/// `specs/02-protocolo.md`: "O servidor guarda o slot pelo mesmo período" — the
/// five minutes of the internal battery. Without this a person whose train enters
/// a tunnel comes back to find their voice room full.
#[derive(Debug, Clone, Copy)]
struct ReservedSlot {
    /// A conexão que guardou o assento. É o que separa «a reserva que eu mesmo
    /// acabei de escrever» de «a reserva que uma conexão anterior deixou», e sem
    /// ela o descarte depende de uma ordem que nenhum tipo confere.
    sessao: SessionId,
    voice_room: VoiceRoomId,
    ssrc: Ssrc,
    expires_at: Instant,
}

/// Seats held for people who are expected back.
#[derive(Debug, Default)]
pub struct Slots {
    reserved: HashMap<PersonId, ReservedSlot>,
    /// **De que aparelho é cada assento guardado** (um lugar na chamada): o
    /// nome que [`nome_do_aparelho`] deu à conexão que caiu. O assento volta
    /// para o mesmo aparelho, e não para outro da mesma conta: sem isto,
    /// abrir o servidor no celular nos cinco minutos seguintes a fechar o app
    /// no computador entrava na chamada sozinho. Sem nome guardado, vale como
    /// antes.
    aparelhos: HashMap<PersonId, String>,
}

impl Slots {
    /// Holds a seat for the grace period.
    pub fn reserve(
        &mut self,
        person: PersonId,
        sessao: SessionId,
        voice_room: VoiceRoomId,
        ssrc: Ssrc,
        now: Instant,
    ) {
        self.aparelhos.remove(&person);
        self.reserved.insert(
            person,
            ReservedSlot {
                sessao,
                voice_room,
                ssrc,
                expires_at: now + seele_proto::transport::SESSION_GRACE,
            },
        );
    }

    /// Reclaims a seat, if one is still being held.
    ///
    /// Returns the voice room and the `ssrc` the person had, so a reconnection lands
    /// where it left off rather than looking like somebody new.
    pub fn reclaim(&mut self, person: PersonId, now: Instant) -> Option<(VoiceRoomId, Ssrc)> {
        let slot = self.reserved.get(&person).copied()?;
        if slot.expires_at <= now {
            self.reserved.remove(&person);
            return None;
        }
        self.reserved.remove(&person);
        Some((slot.voice_room, slot.ssrc))
    }

    /// Diz de que aparelho é o assento guardado agora para esta pessoa. Ver
    /// [`Self::reclaim_do_aparelho`].
    pub fn lembrar_o_aparelho(&mut self, person: PersonId, aparelho: String) {
        if self.reserved.contains_key(&person) {
            self.aparelhos.insert(person, aparelho);
        }
    }

    /// [`Self::reclaim`], **só para o mesmo aparelho** que guardou o assento.
    ///
    /// Outro aparelho da mesma conta não o resgata, e o assento continua
    /// guardado para quem caiu: entrar na chamada por ele é decisão da
    /// pessoa, que aperta ENTRAR e vê a pergunta de sempre.
    pub fn reclaim_do_aparelho(
        &mut self,
        person: PersonId,
        aparelho: &str,
        now: Instant,
    ) -> Option<(VoiceRoomId, Ssrc)> {
        if self
            .aparelhos
            .get(&person)
            .is_some_and(|guardado| guardado != aparelho)
        {
            return None;
        }
        self.aparelhos.remove(&person);
        self.reclaim(person, now)
    }

    /// Joga fora o assento guardado para esta pessoa **por outra conexão**, e diz
    /// se havia um. A reserva escrita pela própria sessão vigente fica onde está.
    ///
    /// Existe para a janela que [`reservar_o_assento_da_carencia`] não alcança:
    /// ver [`descartar_a_reserva_de_quem_ja_voltou`], que é quem chama.
    pub fn descartar(&mut self, person: PersonId, vigente: SessionId) -> bool {
        let Some(slot) = self.reserved.get(&person) else {
            return false;
        };
        if slot.sessao == vigente {
            return false;
        }
        self.reserved.remove(&person).is_some()
    }

    /// Drops seats whose grace period has passed.
    pub fn sweep(&mut self, now: Instant) -> usize {
        let before = self.reserved.len();
        self.reserved.retain(|_, slot| slot.expires_at > now);
        before - self.reserved.len()
    }

    /// How many seats are currently held.
    #[must_use]
    pub fn held(&self) -> usize {
        self.reserved.len()
    }
}

/// Somebody sitting in a voice room right now.
#[derive(Debug, Clone)]
pub struct Occupant {
    /// Who.
    pub person: PersonId,
    /// What they are called.
    pub nickname: String,
    /// Their media source.
    pub ssrc: Ssrc,
    /// **Qual conexão** desta pessoa pôs este registro aqui.
    ///
    /// A chave continua sendo a pessoa — duas linhas para ela seriam dois nomes
    /// na lista —, mas quem **apaga** precisa saber de qual sessão o registro é.
    /// Sem isto, a sessão que morre aos 20 s de silêncio apagava a que subiu aos
    /// 15 s: o desmonte era chaveado por pessoa e nunca perguntava se aquela
    /// pessoa ainda era dele. Ver `desassentar` em `crate::session`.
    pub sessao: SessionId,
    /// **Como chamar o aparelho desta conexão** («app no Mac», «navegador»),
    /// deduzido do `client` do `Hello` por [`nome_do_aparelho`].
    ///
    /// É o que o outro aparelho da mesma conta mostra antes de tirar este da
    /// chamada: «Você está na chamada em outro aparelho (app no Mac).». Vazio
    /// quando não se sabe.
    pub aparelho: String,
}

/// **Como chamar um aparelho**, pelo que o cliente disse de si no `Hello`.
///
/// O app diz a versão e, desde a 2.0.6, o sistema entre parênteses
/// (`seele_core::client::quem_sou_eu`); o navegador diz `navegador/<versão>`.
/// Um app anterior diz só a versão, e vira «app». Nada aqui é segredo nem
/// prova nada: é um rótulo para a pessoa reconhecer o próprio aparelho.
#[must_use]
pub fn nome_do_aparelho(client: &str) -> String {
    let minusculo = client.to_lowercase();
    let nome = if minusculo.starts_with("navegador") {
        "navegador"
    } else if minusculo.contains("windows") {
        "app no Windows"
    } else if minusculo.contains("macos") {
        "app no Mac"
    } else if minusculo.contains("linux") {
        "app no Linux"
    } else {
        "app"
    };
    nome.to_owned()
}

/// **Quem fala pela pessoa** neste servidor, entre as conexões dela.
///
/// A mesma conta pode estar aqui por vários aparelhos ao mesmo tempo, e para
/// os outros ela é uma pessoa só. Na voz, na câmera e na tela ela está num
/// aparelho só (como no Discord), e é **esse** que responde por ela: o que
/// está sentado numa sala (`sessao_da_chamada`, lida da [`Occupancy`]). Fora
/// de qualquer sala, responde a conexão mais nova, a vigente de
/// [`Presentes`] — que era a regra inteira antes de haver dois aparelhos.
///
/// Uma regra só para as perguntas que dependiam de «qual conexão»: o estado
/// publicado (`PersonState`: falando, mudo, sinal), a mudança de sala feita
/// por um operador, a abertura de uma tela e o desmonte do que é da pessoa
/// inteira. Antes, todas perguntavam só pela vigente, e o aparelho que estava
/// na chamada perdia a autoridade no instante em que a mesma conta abria o
/// servidor em outro aparelho só para ler o texto.
#[must_use]
pub fn fala_pela_pessoa(
    presentes: &Presentes,
    sessao_da_chamada: Option<SessionId>,
    person: PersonId,
    sessao: SessionId,
) -> bool {
    match sessao_da_chamada {
        Some(da_chamada) => da_chamada == sessao,
        None => presentes.e_a_vigente(person, sessao),
    }
}

/// Quem está conectado neste servidor agora, sentado numa sala ou não.
///
/// # Por que não bastava a ocupação
///
/// [`Occupancy`] responde «quem está em qual sala», e por muito tempo era a
/// única tabela de presença que existia — então quem entrava no servidor e ficava
/// fora das salas não existia para mais ninguém. `PersonJoined` carrega uma sala de voz
/// porque anuncia sentar-se num; não havia mensagem para estar aqui. O cliente
/// escreveu isso num comentário e seguiu em frente: «não há mensagem na fita
/// que diga quem entrou no servidor e ficou fora das salas».
///
/// Chaveado por pessoa e não por conexão: reconectar dentro da carência é a
/// mesma pessoa, e duas linhas para ela seriam dois nomes na lista.
#[derive(Debug, Default)]
pub struct Presentes {
    por_person: HashMap<PersonId, Occupant>,
    /// **As outras conexões vivas de quem está presente**: a mesma conta em
    /// outros aparelhos, da mais velha para a mais nova. Quem fica em
    /// `por_person` é a mais nova (a vigente); quando ela sai, a mais nova
    /// destas toma o lugar, e a pessoa só sai dos presentes — e o
    /// `PersonGone` só é difundido — quando a última conexão dela acaba.
    ///
    /// Também guarda, por alguns segundos, a conexão velha de uma queda
    /// silenciosa (viva para o servidor até o `IDLE_TIMEOUT`): ela não
    /// escreve nada aqui, e sai quando o desmonte dela chega.
    outras: HashMap<PersonId, Vec<Occupant>>,
    /// **A última conexão desta pessoa a chegar**, que a promoção de
    /// [`Presentes::saiu`] não muda. É a pergunta da reserva de assento
    /// ([`reservar_o_assento_da_carencia`]): uma conexão velha promovida a
    /// vigente porque a nova saiu pode ser a de uma queda silenciosa, morta
    /// para a pessoa e viva para o servidor, e não pode gravar reserva.
    ultima_chegada: HashMap<PersonId, SessionId>,
    /// **Por qual ponte cada presente entrou** (protocolo 14, ADR 0074): o
    /// nome do amigo, de quem a conexão vigente declarou. Sai junto com a
    /// pessoa ([`Presentes::saiu`]).
    pontes: HashMap<PersonId, String>,
}

impl Presentes {
    /// Atualiza somente a apresentação; sessão, chave e mídia não mudam.
    pub fn renomear(&mut self, pessoa: PersonId, apelido: &str) {
        if let Some(quem) = self.por_person.get_mut(&pessoa) {
            quem.nickname = apelido.to_owned();
        }
    }

    /// Marca alguém como presente, e diz se ele ainda não estava.
    ///
    /// O `bool` é o que evita anunciar duas vezes: uma reconexão dentro da
    /// carência passa por aqui de novo, e um segundo `PersonPresent` faria a
    /// lista de todo mundo piscar sem nada ter mudado.
    ///
    /// **Aqui a última gravação vence, e isso se apoia em ordem, não em
    /// identidade.** Todo o resto desta família ([`Presentes::saiu`],
    /// [`Presentes::e_a_vigente`], `Occupancy::vacate_da_sessao`) compara a
    /// sessão gravada antes de mexer; esta não compara, porque quem chega é,
    /// por construção, a conexão mais nova: o `handshake` da conexão velha
    /// terminou antes de a nova sequer existir. Se algum dia o `handshake`
    /// passar a acontecer fora dessa ordem — reaproveitado, repetido ou
    /// adiado —, esta linha volta a ser o buraco que o resto fechou, e passa a
    /// precisar do mesmo cuidado: só sobrescrever quando a sessão que chega for
    /// posterior à gravada.
    ///
    /// O que sobrescrever significa para o resto está preso em
    /// `quem_reconecta_passa_a_ser_a_vigente_e_a_anterior_perde_a_autoridade`:
    /// é daqui que sai a resposta de quem é a conexão vigente de uma pessoa, e
    /// sem isso os guardas continuariam passando enquanto apontam para a
    /// conexão errada.
    pub fn chegou(&mut self, quem: Occupant) -> bool {
        let person = quem.person;
        let sessao = quem.sessao;
        self.ultima_chegada.insert(person, sessao);
        match self.por_person.insert(person, quem) {
            None => true,
            Some(anterior) => {
                // A conexão anterior **continua viva** — outro aparelho da
                // mesma conta, ou a velha de uma queda silenciosa que ainda
                // não foi desmontada. Guardada para que, se a nova sair
                // primeiro, a pessoa continue presente por ela.
                if anterior.sessao != sessao {
                    self.outras.entry(person).or_default().push(anterior);
                }
                false
            }
        }
    }

    /// Quantas conexões vivas esta pessoa tem aqui agora.
    #[must_use]
    pub fn conexoes(&self, person: PersonId) -> usize {
        usize::from(self.por_person.contains_key(&person))
            + self.outras.get(&person).map_or(0, Vec::len)
    }

    /// Tira alguém, e diz se havia o que tirar — **se a sessão for a dele**.
    ///
    /// O identificador de sessão não é decoração: numa queda silenciosa a
    /// conexão nova da mesma pessoa sobe por volta de 15 s e a velha só é
    /// desmontada aos 20 s. Chaveado só por pessoa, o desmonte da velha tirava
    /// dos presentes quem estava conectado agora, e o `PersonGone` que ele
    /// difundia apagava a pessoa da lista de todo mundo — **sem nunca avisar a
    /// própria**, porque `translate` não manda `PersonGone` para si.
    ///
    /// # O relato de 07/09/2026, e por que ele fica coberto aqui
    ///
    /// *«Ele entrava na sala, ficava alguns segundos e saía, e não aparecia pra
    /// mim — mas pra ele, ele tava dentro.»* A linha principal já havia
    /// consertado esse caso conferindo o `ssrc`: o cliente tenta vários caminhos
    /// ao mesmo tempo (ADR 0037), fica com o primeiro que abre, e os abandonados
    /// fecham uns 80 ms depois — e fechar roda a saída inteira, que apagava a
    /// ficha de quem estava vivo.
    ///
    /// **É o mesmo defeito, e a conferência de sessão o cobre inteiro.** O
    /// caminho abandonado e a conexão que morre 20 s depois de a pessoa já ter
    /// voltado são o mesmo caso visto de dois relógios: uma conexão que não é
    /// mais a vigente removendo estado de quem é. Conferir a sessão substitui a
    /// conferência de `ssrc` em vez de conviver com ela, porque [`SessionId`] é o
    /// identificador que todo o desmonte já carrega — inclusive onde não há
    /// `ssrc` à mão, como nas telas e nas reservas de assento.
    ///
    /// # E com a mesma conta em outro aparelho
    ///
    /// Sair a vigente não tira a pessoa quando ela tem outra conexão viva
    /// (outro aparelho): a mais nova das outras passa a ser a vigente, e a
    /// resposta é `false` — ninguém recebe `PersonGone` de alguém que continua
    /// aqui. Sair uma das outras só a apaga da lista. Antes disto a pessoa
    /// sumia da lista de todo mundo ao fechar o app num aparelho, com o outro
    /// ainda conectado (medido em `medida_da_mesma_conta`, na 2.0.5).
    pub fn saiu(&mut self, person: PersonId, sessao: SessionId) -> bool {
        match self.por_person.get(&person) {
            Some(quem) if quem.sessao == sessao => {
                let seguinte = self.outras.get_mut(&person).and_then(Vec::pop);
                if self.outras.get(&person).is_some_and(Vec::is_empty) {
                    self.outras.remove(&person);
                }
                if let Some(seguinte) = seguinte {
                    self.por_person.insert(person, seguinte);
                    false
                } else {
                    self.por_person.remove(&person);
                    self.pontes.remove(&person);
                    self.ultima_chegada.remove(&person);
                    true
                }
            }
            _ => {
                if let Some(outras) = self.outras.get_mut(&person) {
                    outras.retain(|outra| outra.sessao != sessao);
                    if outras.is_empty() {
                        self.outras.remove(&person);
                    }
                }
                false
            }
        }
    }

    /// **A ponte por onde a conexão que acabou de chegar entrou** (protocolo
    /// 14, ADR 0074), e se a marca mudou. Chamado por quem chega, logo depois
    /// de [`Presentes::chegou`], que é a conexão vigente por construção. Uma
    /// reconexão dentro da carência por outro caminho troca a marca (ou a
    /// tira), e quem está dentro precisa saber.
    pub fn marcar_a_ponte(&mut self, person: PersonId, ponte: Option<String>) -> bool {
        match ponte {
            Some(nome) => self.pontes.insert(person, nome.clone()).as_ref() != Some(&nome),
            None => self.pontes.remove(&person).is_some(),
        }
    }

    /// A ponte por onde esta pessoa entrou, se entrou por uma.
    #[must_use]
    pub fn ponte_de(&self, person: PersonId) -> Option<String> {
        self.pontes.get(&person).cloned()
    }

    /// Se esta sessão ainda é a conexão vigente desta pessoa.
    ///
    /// A autoridade mora aqui porque [`Presentes`] já responde «quem está
    /// conectado», e uma quarta tabela só para dizer «qual conexão» seria uma
    /// segunda cópia da mesma contabilidade — exatamente o que produziu este
    /// defeito.
    ///
    /// **Sem registro nenhum é recusa, e isso foi um conserto.** A primeira
    /// versão respondia «sim» quando não havia registro, com o argumento de que
    /// uma sessão morta antes de se anunciar presente não deve deixar assento de
    /// fantasma para trás. O argumento estava certo e a conclusão invertida: quem
    /// nunca se anunciou presente também nunca entrou em sala nenhuma, de modo
    /// que não chega a perguntar isto — e o ramo permissivo só disparava no caso
    /// oposto, o de o registro **já ter sido tirado por uma sessão posterior**.
    ///
    /// O encadeamento que ele deixava aberto: a sessão A cai calada, B reconecta,
    /// B sai da sala de propósito e se desconecta, e só então A morre. Sem
    /// registro a que se comparar, A gravava uma reserva de cinco minutos com a
    /// sala e o `ssrc` velhos, e o `handshake` seguinte re-sentava quem tinha
    /// saído por vontade própria — exatamente o sintoma que este conserto fecha.
    #[must_use]
    pub fn e_a_vigente(&self, person: PersonId, sessao: SessionId) -> bool {
        self.por_person
            .get(&person)
            .is_some_and(|quem| quem.sessao == sessao)
    }

    /// Se esta sessão é a **última conexão desta pessoa a chegar**, viva.
    ///
    /// Igual a [`Self::e_a_vigente`] enquanto ninguém sai. Difere depois que a
    /// mais nova sai e uma mais velha é promovida: a promovida passa a ser a
    /// vigente (responde pela pessoa), mas não a última a chegar — e é só a
    /// última a chegar que reserva assento ao cair. A promovida pode ser a
    /// conexão de uma queda silenciosa, e a reserva dela re-sentaria quem
    /// saiu da sala de propósito pela conexão nova.
    #[must_use]
    pub fn e_a_ultima_chegada(&self, person: PersonId, sessao: SessionId) -> bool {
        self.ultima_chegada.get(&person) == Some(&sessao) && self.e_a_vigente(person, sessao)
    }

    /// Se esta pessoa tem **alguma** conexão viva, seja ela qual for.
    ///
    /// Diferente de [`Presentes::e_a_vigente`], que pergunta por uma sessão
    /// nomeada. A distinção é o que deixa uma conexão que acabou saber por que
    /// não tinha nada seu para remover: porque a pessoa não está mais aqui, ou
    /// porque ela já voltou por outra conexão. Ver [`Desassentamentos`].
    #[must_use]
    pub fn esta_presente(&self, person: PersonId) -> bool {
        self.por_person.contains_key(&person)
    }

    /// Todo mundo que está aqui agora.
    pub fn todos(&self) -> Vec<Occupant> {
        self.por_person.values().cloned().collect()
    }
}

/// Guarda o assento da carência para uma conexão que acabou — **se ainda for a
/// desta pessoa** — e diz se guardou.
///
/// Mora aqui, e não solta no fim da sessão, porque um guarda dentro de uma função
/// de trezentas linhas que só roda com servidor, QUIC e relógio de verdade é um
/// guarda que nenhum teste alcança: era exatamente o achado da revisão. Com a
/// decisão num nome só, revertê-la faz um teste reprovar.
///
/// A reserva obsoleta é da mesma família do defeito que `session::desassentar`
/// fecha: quem saiu da sala de propósito e caiu em seguida era re-sentado na
/// conexão seguinte por uma reserva deixada por uma conexão anterior, e essa
/// reserva vale cinco minutos.
pub fn reservar_o_assento_da_carencia(
    presentes: &Presentes,
    slots: &mut Slots,
    person: PersonId,
    sessao: SessionId,
    voice_room: VoiceRoomId,
    ssrc: Ssrc,
    now: Instant,
) -> bool {
    if !presentes.e_a_ultima_chegada(person, sessao) {
        return false;
    }
    slots.reserve(person, sessao, voice_room, ssrc, now);
    true
}

/// Joga fora a reserva que uma conexão **anterior** tenha deixado depois de esta
/// já ter resgatado a sua — e diz se havia uma.
///
/// # A janela que o guarda da reserva não alcança
///
/// [`reservar_o_assento_da_carencia`] pergunta a [`Presentes`] quem é a sessão
/// vigente, e a conexão nova só entra em `Presentes` depois do `handshake`. Entre
/// uma coisa e outra há um intervalo em que a sessão velha ainda é a vigente: se
/// ela morrer exatamente aí, a pergunta responde «sim» e a reserva obsoleta é
/// gravada assim mesmo — com a sala e o `ssrc` velhos, valendo cinco minutos.
/// Achado por revisão independente, e não por defeito de campo, porque a janela é
/// de microssegundos.
///
/// O outro lado da mesma pergunta fecha-a sem cronômetro nenhum: quando uma
/// conexão se declara presente, o `handshake` dela **já resgatou** o que houvesse
/// para resgatar. Qualquer reserva que exista neste instante foi escrita depois
/// disso, quer dizer, por uma conexão que já não é a desta pessoa. Não há caso
/// legítimo a perder — e o que se perde, se este descarte não existir, é a pessoa
/// ser re-sentada numa sala de onde ela saiu de propósito.
///
/// # Por que este descarte também é chaveado por sessão
///
/// O parágrafo acima é um argumento de ordem: «o resgate já aconteceu, logo o que
/// existir agora é de outra conexão». O argumento se sustenta no fluxo de hoje,
/// mas era o único guarda desta família que não conferia sessão nenhuma — achado
/// de revisão independente —, e uma ordem que só o texto garante é uma ordem que
/// a próxima mudança pode quebrar sem nenhum teste reclamar. Com a sessão gravada
/// na reserva, a pergunta deixa de ser «quando isto aconteceu» e passa a ser
/// «quem escreveu isto»: só some a reserva de quem já não é esta conexão.
pub fn descartar_a_reserva_de_quem_ja_voltou(
    slots: &mut Slots,
    person: PersonId,
    vigente: SessionId,
) -> bool {
    slots.descartar(person, vigente)
}

/// O que aconteceu quando uma conexão pediu para transmitir a tela dela.
///
/// Existe para que a recusa tenha nome: quem chama precisa distinguir «a vaga é
/// sua» de «esta conexão já não é a desta pessoa», e um `Option` não diz qual das
/// duas foi.
#[derive(Debug, PartialEq, Eq)]
pub enum AberturaDeTela {
    /// A vaga é desta conexão. `substituida` é a tela que ela trocou, quando
    /// havia uma — quem chama anuncia o fim dela antes do começo da nova.
    Aberta {
        /// A tela que saiu do lugar, se saiu.
        substituida: Option<ScreenId>,
    },
    /// Esta conexão já não é a vigente da pessoa dela, e nada foi escrito.
    DeConexaoVelha,
}

/// Registra a transmissão desta conexão — **se ela ainda for a vigente desta
/// pessoa**.
///
/// # A última escrita por pessoa desta família
///
/// [`Telas::comecar`] é chaveada por pessoa e **sobrescreve** a sessão dona da
/// vaga, porque é assim que um `StartScreenShare` depois de reconectar toma a
/// vaga que a conexão anterior tinha: a troca é legítima e é o caso comum.
/// Sobrescrever sem conferir, no entanto, faz a mesma coisa ao contrário — um
/// `StartScreenShare` **atrasado** da conexão velha toma a vaga da nova e, de
/// lambuja, manda `ScreenShareStopped` da tela que a nova acabou de abrir, que é
/// exatamente a imagem parada que esta pendência existe para não deixar
/// acontecer. Achado por revisão independente; inalcançável pela queda silenciosa,
/// em que a conexão velha está muda, mas alcançável quando as duas conexões estão
/// vivas ao mesmo tempo — que é o que a janela de cinco segundos permite.
///
/// A conferência mora aqui, num nome só, e não dentro do laço da sessão, pela
/// mesma razão de [`reservar_o_assento_da_carencia`]: um guarda dentro de uma
/// função que só roda com servidor, QUIC e relógio de verdade é um guarda que
/// nenhum teste alcança.
///
/// **Com a mesma conta em dois aparelhos**, quem abre a tela é o aparelho que
/// está na chamada ([`fala_pela_pessoa`]), mesmo que outro aparelho tenha
/// conectado depois dele: `sessao_da_chamada` é a da [`Occupancy`].
pub fn comecar_a_tela_da_conexao_vigente(
    presentes: &Presentes,
    sessao_da_chamada: Option<SessionId>,
    telas: &mut Telas,
    voice_room: VoiceRoomId,
    person: PersonId,
    sessao: SessionId,
    screen: ScreenId,
) -> AberturaDeTela {
    if !fala_pela_pessoa(presentes, sessao_da_chamada, person, sessao) {
        return AberturaDeTela::DeConexaoVelha;
    }
    AberturaDeTela::Aberta {
        substituida: telas.comecar(voice_room, person, sessao, screen),
    }
}

/// Se a mudança de sala anunciada para esta pessoa é para **esta** conexão.
///
/// `Event::PersonMoved` é difundido para todo mundo, e toda conexão da pessoa
/// movida o recebe — inclusive a velha da queda silenciosa, que está muda no fio
/// mas com a tarefa dela viva e lendo o barramento. Sem esta pergunta, essa
/// conexão respondia ao anúncio chamando `session::assentar`, que **de propósito**
/// tira a pessoa de toda sala anterior sem conferir sessão nenhuma (andar de uma
/// sala para outra tem de tirar todo membro anterior, ou a pessoa seguiria
/// ouvindo a sala de onde saiu). O resultado era o defeito desta pendência pela
/// porta de trás: a conexão velha desmontava a mídia e a tela da nova e a
/// re-sentava com o `ssrc` e o canal dela, já mortos.
///
/// Fica de fora de `assentar` porque o resgate do assento da carência chama
/// `assentar` **antes** de a conexão se declarar presente: ali a resposta seria
/// «não é a vigente» para a única conexão que existe. A pergunta é desta porta —
/// a do anúncio que chega de fora —, e é só aqui que há duas conexões possíveis
/// para a mesma pessoa.
///
/// Com a mesma conta em dois aparelhos, quem é movido é o aparelho que está na
/// chamada ([`fala_pela_pessoa`]); fora de sala, o mais novo.
#[must_use]
pub fn a_mudanca_de_sala_e_desta_conexao(
    presentes: &Presentes,
    sessao_da_chamada: Option<SessionId>,
    person: PersonId,
    sessao: SessionId,
) -> bool {
    fala_pela_pessoa(presentes, sessao_da_chamada, person, sessao)
}

/// Who is in which voice room at this moment.
///
/// Separate from [`Slots`], which holds seats for people who are *away*. This
/// is who is actually there, and it exists to answer one question the protocol
/// could not: **who was already here before I was watching.**
///
/// `specs/02-protocolo.md` announces arrivals going forward and nothing else,
/// so a person entering an occupied voice room saw an empty room until somebody moved.
/// Gap G15, found by running two clients where the second started after the
/// first had already sat down.
///
/// # Why the whole map, and not one voice room
///
/// G15 was closed for the voice room the person walked into, and only that one. The
/// screen `comp v3` draws occupants under **every** voice room,
/// and for the other four that data had never existed on the client at all:
/// they were drawn empty, always, however many people were in them. Reported
/// from a real session as "o sistema de voice_rooms não está bem implementado,
/// mostra que as salas de voz estão vazias quando não deveriam estar".
///
/// So [`Occupancy::everywhere`] hands back the entire picture, and a connection
/// is given it once, at the start of its session. Everything after that is the
/// unfiltered `PersonJoined` / `PersonLeft` broadcast.
#[derive(Debug, Default)]
pub struct Occupancy {
    by_voice_room: HashMap<VoiceRoomId, Vec<Occupant>>,
    /// As senhas erradas de cada pessoa em cada sala. Mora aqui por ser o
    /// estado de quem entra em sala, e porque este tipo nasce por `Default`: um
    /// campo novo em `Server` quebraria cada literal dele.
    pub senhas: crate::taxa::TentativasDeSenha,
}

/// A sala já tem o tanto de gente que quem hospeda declarou.
///
/// Um tipo, e não um `bool`: quem chama precisa dizer ao excedente **por que**
/// foi recusado, e `false` não carrega motivo nenhum até a frase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lotada;

impl Occupancy {
    /// Conserva o alias atual nos próximos snapshots de salas.
    pub fn renomear(&mut self, pessoa: PersonId, apelido: &str) {
        for sala in self.by_voice_room.values_mut() {
            for quem in sala.iter_mut().filter(|quem| quem.person == pessoa) {
                quem.nickname = apelido.to_owned();
            }
        }
    }

    /// Seats a person, replacing any earlier seat they held, and says which
    /// voice rooms that emptied.
    ///
    /// Replacing rather than appending: a reconnection inside the grace period
    /// re-enters the same voice room, and a roster with the same person twice is a
    /// roster nobody trusts.
    ///
    /// As salas devolvidas são o que `assentar` precisa para contar a saída à sala
    /// anterior. Vêm daqui, e não de uma chamada separada, porque a única remoção
    /// por pessoa que este tipo ainda faz é esta — e ela é a única correta:
    /// sentar é o momento em que o assento anterior **deve** cair, de qual sessão
    /// for. Todo o resto passa pelas versões com sessão
    /// ([`Self::vacate_da_sessao`], [`Self::vacate_everywhere_da_sessao`]).
    pub fn seat(&mut self, voice_room: VoiceRoomId, occupant: Occupant) -> Vec<VoiceRoomId> {
        let vacated = self.vacate_everywhere(occupant.person);
        // Sem guarda de sessão, e de propósito: sentar alguém tem de tirar
        // **todo** assento anterior dessa pessoa, de qual sessão for, ou a
        // reconexão deixaria a mesma pessoa sentada duas vezes — um roster com o
        // mesmo nome duas vezes é um roster em que ninguém confia.
        self.by_voice_room
            .entry(voice_room)
            .or_default()
            .push(occupant);
        vacated
    }

    /// Senta alguém **se a sala declarada comportar**, e diz se sentou.
    ///
    /// # Por que aqui, e não numa conferência antes de chamar [`Self::seat`]
    ///
    /// Porque contar fora e sentar dentro são dois instantes, e entre eles cabe
    /// outra pessoa. Duas entradas simultâneas numa sala com uma vaga passariam
    /// as duas pela conferência e sentariam as duas — um teto com corrida
    /// dentro é um teto que falha exatamente quando a sala está cheia, que é o
    /// único momento em que ele existe para valer. Aqui a conta e a inserção
    /// acontecem sob o mesmo `&mut self`.
    ///
    /// # Quem já está na sala sempre cabe
    ///
    /// Reentrar não é entrar. Se esta pessoa já ocupa a sala de destino, ela
    /// não consome uma vaga nova, e recusá-la a tiraria de onde já está por
    /// causa de um assento que é dela. Conferido **antes** de qualquer remoção,
    /// pela mesma razão: [`Self::seat`] esvazia os assentos anteriores da pessoa
    /// como primeiro passo, então uma recusa depois disso a teria expulsado da
    /// sala em que estava para dizer-lhe que não cabe na nova.
    ///
    /// O ADR 0038 é quem decide que este número barra: a estimativa de subida
    /// avisa e nunca recusa, e *«o `limit` que quem hospeda escreveu continua
    /// sendo o único que barra alguém»*.
    pub fn sentar_se_couber(
        &mut self,
        voice_room: VoiceRoomId,
        occupant: Occupant,
        teto: u16,
    ) -> Result<Vec<VoiceRoomId>, Lotada> {
        let ja_esta_aqui = self
            .by_voice_room
            .get(&voice_room)
            .is_some_and(|gente| gente.iter().any(|quem| quem.person == occupant.person));
        if !ja_esta_aqui && self.quantos(voice_room) >= usize::from(teto) {
            return Err(Lotada);
        }
        Ok(self.seat(voice_room, occupant))
    }

    /// Quantas pessoas estão nesta sala.
    ///
    /// Existe para o teto contado do ADR 0038: a conta da subida cresce com o
    /// quadrado deste número, e quem a faz precisa dele **depois** de sentar a
    /// pessoa que acabou de entrar.
    #[must_use]
    pub fn quantos(&self, voice_room: VoiceRoomId) -> usize {
        self.by_voice_room
            .get(&voice_room)
            .map_or(0, std::vec::Vec::len)
    }

    /// Tira de uma sala o assento **desta sessão**, e diz se havia o que tirar.
    ///
    /// O `bool` é o que decide se o `PersonLeft` sai: anunciar uma saída que não
    /// aconteceu apaga da tela de todo mundo alguém que está na sala, e é esse o
    /// defeito que o identificador de sessão existe para fechar.
    pub fn vacate_da_sessao(
        &mut self,
        voice_room: VoiceRoomId,
        person: PersonId,
        sessao: SessionId,
    ) -> bool {
        let Some(seated) = self.by_voice_room.get_mut(&voice_room) else {
            return false;
        };
        let antes = seated.len();
        seated.retain(|occupant| occupant.person != person || occupant.sessao != sessao);
        seated.len() != antes
    }

    /// Removes a person from wherever they were, and says where that was.
    ///
    /// The voice_rooms come back because somebody has to announce the departure and
    /// the caller does not always know the room: a session can end at any `?`
    /// in the middle of its loop, and that path has no idea where the person was
    /// sitting. Returning the answer here is what lets one call at the end of a
    /// connection both clear the seat and tell everybody about it — the same
    /// reasoning `crate::voice_room::voice_rooms::leave_everywhere` gives for being
    /// broadcast rather than aimed.
    ///
    /// **Privada, e é a decisão.** Era pública, e enquanto era, cada caminho novo
    /// de desmonte podia chamá-la sem conferir sessão nenhuma — foi assim que o
    /// defeito de campo nasceu seis vezes no mesmo arquivo. O único chamador
    /// legítimo é [`Self::seat`], porque sentar tem de derrubar o assento
    /// anterior de qual sessão for; quem desmonta uma conexão chama
    /// [`Self::vacate_everywhere_da_sessao`], e agora não tem escolha.
    fn vacate_everywhere(&mut self, person: PersonId) -> Vec<VoiceRoomId> {
        let mut vacated = Vec::new();
        for (voice_room, seated) in &mut self.by_voice_room {
            let before = seated.len();
            seated.retain(|occupant| occupant.person != person);
            if seated.len() != before {
                vacated.push(*voice_room);
            }
        }
        vacated
    }

    /// O mesmo, mas só para os assentos **desta sessão**.
    ///
    /// É o que o fim de uma conexão tem de chamar. A versão por pessoa era o
    /// coração do defeito: uma queda silenciosa põe duas sessões da mesma pessoa
    /// vivas ao mesmo tempo, e a velha, ao morrer aos 20 s, desocupava o assento
    /// que a nova tinha tomado aos 15 s.
    pub fn vacate_everywhere_da_sessao(
        &mut self,
        person: PersonId,
        sessao: SessionId,
    ) -> Vec<VoiceRoomId> {
        let mut vacated = Vec::new();
        for (voice_room, seated) in &mut self.by_voice_room {
            let before = seated.len();
            seated.retain(|occupant| occupant.person != person || occupant.sessao != sessao);
            if seated.len() != before {
                vacated.push(*voice_room);
            }
        }
        vacated
    }

    /// Who is in a voice room, in the order they arrived.
    #[must_use]
    pub fn in_voice_room(&self, voice_room: VoiceRoomId) -> Vec<Occupant> {
        self.by_voice_room
            .get(&voice_room)
            .cloned()
            .unwrap_or_default()
    }

    /// Em que sala esta pessoa está sentada agora, se alguma.
    ///
    /// Quem precisa disto é a retirada de consentimento no caminho entre pares:
    /// quem deixa de emprestar encerra os repasses que fazia, e cada espectador
    /// órfão volta a ser servido **pela sala em que ele está**. A sala de quem
    /// retirou não serve: a declaração de par é global ao daemon, e pessoas
    /// trocam de sala sem redeclarar nada.
    #[must_use]
    pub fn onde_esta(&self, person: PersonId) -> Option<VoiceRoomId> {
        self.assento_de(person).map(|(voice_room, _)| voice_room)
    }

    /// Onde esta pessoa está sentada e **por qual conexão**, se está.
    #[must_use]
    pub fn assento_de(&self, person: PersonId) -> Option<(VoiceRoomId, Occupant)> {
        self.by_voice_room.iter().find_map(|(voice_room, seated)| {
            seated
                .iter()
                .find(|occupant| occupant.person == person)
                .map(|occupant| (*voice_room, occupant.clone()))
        })
    }

    /// Qual conexão desta pessoa está na chamada, se alguma.
    ///
    /// A ocupação já guarda a sessão de cada assento, e uma pessoa se senta
    /// num lugar só ([`Self::seat`] derruba o anterior): é daqui que sai a
    /// resposta de [`fala_pela_pessoa`], sem uma tabela a mais.
    #[must_use]
    pub fn sessao_da_chamada(&self, person: PersonId) -> Option<SessionId> {
        self.assento_de(person).map(|(_, occupant)| occupant.sessao)
    }

    /// Everybody seated anywhere, with the voice room they are seated in.
    ///
    /// Flattened rather than handed back as a map, because the only caller
    /// walks it once to write a frame per occupant, and a map would make that
    /// caller nest two loops to say one thing.
    #[must_use]
    pub fn everywhere(&self) -> Vec<(VoiceRoomId, Occupant)> {
        self.by_voice_room
            .iter()
            .flat_map(|(voice_room, seated)| {
                seated
                    .iter()
                    .map(|occupant| (*voice_room, occupant.clone()))
            })
            .collect()
    }
}

/// How far behind the event bus a session was allowed to fall, counted.
///
/// The bus is a fixed ring ([`broadcast`]). A session that stops draining it —
/// because it is stuck writing to a peer that stopped reading — eventually falls
/// off the back of the ring, and `recv` reports `Lagged(n)`: **n events that
/// existed and no longer do**, for that connection. Committed messages among
/// them are gone from that person's view of the conversation for as long as the
/// session lasts.
///
/// It used to be swallowed by a `let Ok(event) = event else { continue }`, which
/// is why `docs/pendencias.md` #1 could be measured from the outside and never
/// explained: nothing anywhere counted it. A number that can be read is the
/// difference between "the burst lost messages" and "the burst lost 371 events
/// on this connection at this second".
///
/// Process-wide rather than per-session on purpose: an operator reading a log
/// wants to know whether this server has ever done it at all, and a counter that
/// dies with the connection that incremented it answers that with silence.
#[derive(Debug, Default)]
pub struct Atrasos {
    eventos: std::sync::atomic::AtomicU64,
    sessoes: std::sync::atomic::AtomicU64,
}

impl Atrasos {
    /// Records one session falling `quantos` events behind.
    pub fn registrar(&self, quantos: u64) {
        self.eventos
            .fetch_add(quantos, std::sync::atomic::Ordering::Relaxed);
        self.sessoes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// How many events the bus dropped before a session could read them.
    #[must_use]
    pub fn eventos(&self) -> u64 {
        self.eventos.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// How many sessions it happened to. Zero is the only good answer.
    #[must_use]
    pub fn sessoes(&self) -> u64 {
        self.sessoes.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Quantas mensagens de controle de um vocabulário mais novo os pares
/// mandaram, e em quantas sessões.
///
/// Desde o Servidor 1.0, um ordinal acima dos que esta build conhece na lista
/// de cima é pulado, e a sessão segue (adendo de 08/10/2026, §6). Pular calado
/// seria o «o produto sabe e não conta» do `CLAUDE.md`: um par mais novo que
/// manda o que este servidor não entende é exatamente o que quem hospeda quer
/// saber antes de alguém perguntar por que um botão não fez nada. A primeira
/// de cada sessão vai ao registro, com o ordinal e a pessoa; o total fica aqui.
///
/// É rede de segurança, e não licença: a regra continua sendo quem manda não
/// mandar o que o par não entende (ADR 0058). Zero é a resposta boa.
///
/// Do processo inteiro e não por sessão, pela mesma razão que [`Atrasos`].
#[derive(Debug, Default)]
pub struct MensagensDesconhecidas {
    mensagens: std::sync::atomic::AtomicU64,
    sessoes: std::sync::atomic::AtomicU64,
}

impl MensagensDesconhecidas {
    /// Conta uma mensagem pulada. `primeira_da_sessao` conta também a sessão.
    pub fn registrar(&self, primeira_da_sessao: bool) {
        self.mensagens
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if primeira_da_sessao {
            self.sessoes
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Quantas mensagens foram puladas.
    #[must_use]
    pub fn mensagens(&self) -> u64 {
        self.mensagens.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Em quantas sessões isso aconteceu.
    #[must_use]
    pub fn sessoes(&self) -> u64 {
        self.sessoes.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Quantas conexões velhas chegaram ao fim depois de a pessoa delas já ter
/// voltado por outra.
///
/// **Existe porque o conserto, funcionando, não deixa rastro nenhum.** O guarda
/// de sessão acerta calando-se: a sessão velha morre, não encontra nada seu para
/// remover, e todo mundo continua exatamente onde estava. Do lado de fora, isso é
/// indistinguível de a sessão velha nunca ter morrido — e um teste que não
/// distingue as duas coisas passa por ausência de evento, e não por defesa.
///
/// Este número é a diferença entre as duas. Ele conta a **encenação**, e não o
/// veredito: a conexão velha morreu enquanto a pessoa estava aqui por outra. Um
/// teste o lê para saber que o momento que ele queria medir chegou a acontecer,
/// e só então as asserções de estado dele querem dizer alguma coisa. De
/// propósito ele não depende de o guarda ter funcionado — se dependesse,
/// desarmar o guarda faria o próprio contador parar, e a reprovação apontaria
/// para o relógio em vez de apontar para o estado apagado. Cada unidade aqui é
/// uma conexão que chegou ao fim depois de a mesma pessoa já ter reconectado
/// por outra: a queda silenciosa de rede que o `docs/pendencias.md` #11
/// descreve. Zero é o normal numa rede que não cai; um número que cresce
/// durante uma chamada é a rede de alguém piscando — e, antes do guarda, era
/// essa pessoa ficando muda e invisível para quem ficou, sem nenhum sinal para
/// ela própria.
///
/// Do processo inteiro e não por sessão, pela mesma razão que [`Atrasos`]: um
/// contador que morre com a conexão que o incrementou responde com silêncio a
/// «este servidor já fez isto alguma vez?».
#[derive(Debug, Default)]
pub struct Desassentamentos {
    conexoes_velhas: std::sync::atomic::AtomicU64,
    reservas_obsoletas: std::sync::atomic::AtomicU64,
}

impl Desassentamentos {
    /// Registra uma conexão que morreu já não sendo a vigente da pessoa dela.
    pub fn conexao_velha(&self) {
        self.conexoes_velhas
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Quantas foram até agora.
    #[must_use]
    pub fn conexoes_velhas(&self) -> u64 {
        self.conexoes_velhas
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Registra uma reserva de assento que **não** foi gravada porque quem a
    /// pediria já não era a conexão desta pessoa.
    ///
    /// Contado pela mesma razão que [`Self::conexao_velha`], e não junto com
    /// ela: são dois guardas diferentes, e somá-los faria um teste que mede um
    /// passar por causa do outro. A reserva obsoleta vale cinco minutos e
    /// re-senta numa sala de onde a pessoa saiu de propósito — quem investiga
    /// «voltei e caí dentro de uma sala que eu tinha deixado» precisa achar
    /// este número, e não deduzi-lo.
    pub fn reserva_obsoleta(&self) {
        self.reservas_obsoletas
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Quantas reservas obsoletas o guarda já recusou.
    #[must_use]
    pub fn reservas_obsoletas(&self) -> u64 {
        self.reservas_obsoletas
            .load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// What goes to the writer, in the order it has to happen.
pub enum WriteRequest {
    /// One message on its way to the batch.
    Mensagem(PendingMessage),
    /// Uma ligação da sala pessoal começou ou acabou: o texto sai. Ver
    /// [`virar_a_ligacao`].
    Ligacao(PedidoDaLigacao),
}

/// Uma virada de ligação a cumprir, e a quem avisar quando estiver cumprida.
#[derive(Debug)]
pub struct PedidoDaLigacao {
    /// Qual virada.
    pub virada: crate::campainha::Virada,
    /// `Some` quando alguém espera para seguir: recebe `true` com o texto de
    /// antes já fora do banco, e `false` se apagar falhou.
    pub feito: Option<tokio::sync::oneshot::Sender<bool>>,
}

/// Everything a connection needs from the server.
pub struct Server {
    /// Directory containing enabled MOD packages.
    pub mods_dir: Option<crate::RaizesDosMods>,
    /// O conjunto de MODs que o dono define à distância (protocolo 19): de
    /// onde buscar os pacotes e a trava de um pedido por vez. Ver
    /// [`crate::mods::a_distancia`].
    pub conjunto_a_distancia: crate::mods::a_distancia::ConjuntoADistancia,
    /// Persistent state. One connection, one mutex — SQLite has one writer.
    pub persistence: Arc<Mutex<Persistence>>,
    /// The event bus.
    pub events: broadcast::Sender<Event>,
    /// Where messages go to be batched.
    pub writes: mpsc::Sender<WriteRequest>,
    /// Seats held for people who are expected back.
    pub slots: Arc<Mutex<Slots>>,
    /// Who is sitting in which voice room right now — gap G15.
    pub occupancy: Arc<Mutex<Occupancy>>,
    /// Quem está conectado, sentado ou não. Ver [`Presentes`].
    pub presentes: Arc<Mutex<Presentes>>,
    /// A subida deste servidor, medida enquanto ele empurra cópias.
    ///
    /// Compartilhada porque é do **cano**, e o cano é um só: cada sessão vê a
    /// fatia dela e nunca o total. Ver [`crate::tela::Subida`].
    pub subida: Arc<Mutex<crate::tela::Subida>>,
    /// Quantos apertos de mão cada endereço ainda pode gastar.
    ///
    /// Antes de autenticar, portanto sem identidade nenhuma para contar: a
    /// chave é o endereço de origem. Ver [`crate::taxa`].
    pub portaria: Arc<Mutex<crate::taxa::Portaria>>,
    /// How often the bus outran a session. See [`Atrasos`].
    pub atrasos: Arc<Atrasos>,
    /// Quantas mensagens de um vocabulário mais novo foram puladas. Ver
    /// [`MensagensDesconhecidas`].
    pub desconhecidas: Arc<MensagensDesconhecidas>,
    /// Quantas conexões velhas o guarda de sessão já defendeu. Ver
    /// [`Desassentamentos`].
    pub desassentamentos: Arc<Desassentamentos>,
    /// Quem está compartilhando tela em cada sala de voz. Ver [`Telas`].
    pub telas: Arc<Mutex<Telas>>,
    /// Quem declarou que empresta a subida, e quem serve quem. Ver
    /// [`crate::pares::Pares`].
    pub pares: Arc<Mutex<crate::pares::Pares>>,
    /// Os túneis de jogo que as máquinas servem e quem está dentro de cada um.
    /// Ver [`crate::tuneis`].
    ///
    /// Um `std::sync::Mutex`, e nunca atravessa um `await`: o que vem de fora
    /// (o banco, a ocupação) é lido **antes** de tomá-lo, na ordem de
    /// `session::apontar_um_par`.
    pub tuneis: std::sync::Mutex<crate::tuneis::Tuneis>,
    /// As máquinas de jogo pedidas e aceitas. Ver [`crate::maquinas`].
    ///
    /// Um `std::sync::Mutex` que nunca atravessa um `await`, tomado **antes**
    /// de [`Self::tuneis`] quando os dois vão juntos, e nunca com o banco
    /// aberto.
    pub maquinas: std::sync::Mutex<crate::maquinas::Maquinas>,
    /// A cópia de [`crate::ServerConfig::malha_para_tuneis`]: se o servidor
    /// apresenta as pontas de um túnel para o caminho direto.
    pub malha_para_tuneis: bool,
    /// A cópia de [`crate::ServerConfig::prazo_da_maquina_sumida`].
    pub prazo_da_maquina_sumida: std::time::Duration,
    /// The attachment store, its ceiling, and the byte budget. ADR 0027.
    ///
    /// `None` when this server has nowhere to keep blobs, which is the in-memory
    /// case. A transfer then meets `AttachmentRefusal::Unavailable` — a
    /// sentence — rather than a directory appearing wherever the process
    /// started.
    pub anexos: Option<Arc<crate::transfer::Vault>>,
    /// A pasta das imagens dos perfis ([`crate::diretorio_de_perfis`]), ou
    /// `None` quando este servidor não tem onde guardá-las — o banco em memória
    /// sem pasta dita. O envio, então, é `SemPastaDePerfis`.
    pub perfis: Option<std::path::PathBuf>,
    /// Quanto a subida desta máquina carrega, em bits por segundo, ou `None`.
    ///
    /// A cópia de `ServerConfig::caminho_bps` que o resto do daemon alcança, e
    /// ela mora aqui pela mesma razão que [`Self::telas`]: é um fato sobre
    /// **este servidor** que duas partes distantes precisam, e a alternativa era
    /// passar a configuração inteira por assinaturas que já estão cheias.
    ///
    /// Duas leituras saem daqui e elas discordam de propósito — a admissão de
    /// [`crate::voice_room::VoiceRoom`] cai numa hipótese quando isto é `None`, e o
    /// `HostUplink` que a sessão escreve manda **zero**, que pelo protocolo é
    /// «não medi». Ver `crate::tela::caminho_no_fio`.
    pub caminho_bps: Option<u32>,
    /// **O teto da tela que vale agora** (o uso justo de tráfego), como a
    /// última releitura da chave `tela_teto` o deixou
    /// ([`crate::persistence::tela_teto`]); `None` é livre. A sessão o manda
    /// na entrada e corta uma abertura de tela mais alta que ele.
    pub teto_da_tela: Arc<std::sync::Mutex<Option<crate::persistence::tela_teto::TetoDaTela>>>,
    /// **Os selos do perfil que as pessoas publicaram** (protocolo 18,
    /// `ClientMessage::PublicarSelo`), o transporte como veio.
    ///
    /// **Na memória, e nunca no disco**, de propósito: o selo vale sete dias
    /// e o app o publica de novo a cada conexão, então um servidor que
    /// reinicia só deixa sem selo, até voltarem, quem estava fora. O servidor
    /// não confere a assinatura (não conhece a chave do serviço); ele só
    /// guarda o selo que diz ser da identidade de quem o publica, e quem vê
    /// confere o resto no próprio app.
    pub selos: Arc<std::sync::Mutex<std::collections::BTreeMap<PersonId, String>>>,
    /// A partir de que versão do protocolo o anúncio de MODs sai.
    ///
    /// A cópia de [`crate::ServerConfig::versao_do_anuncio`] que o aperto de
    /// mão e o laço de sessão alcançam, e ela mora aqui pela mesma razão que
    /// [`Self::caminho_bps`]. O que ela decide, e onde: se o portão do ADR 0045
    /// está de pé ou dormente — [`crate::mods::anuncio::o_anuncio_alcanca_alguem`] —
    /// e, quando de pé, qual par é velho demais para ser perguntado.
    ///
    /// **No padrão ele está de pé desde 14/09/2026**, quando `PROTOCOL_VERSION`
    /// alcançou [`seele_proto::mods::VERSAO_DO_ANUNCIO`]. Quem é velho demais
    /// para ser perguntado, hoje, é o par da v4 — a única versão anterior que a
    /// janela de compatibilidade ainda alcança. O par da v3 da release
    /// `v0.10.5-1` não chega até este limiar: ele é recusado antes, no aperto de
    /// mão, com `PeerTooOld`, num servidor com MOD habilitado ou sem.
    pub versao_do_anuncio: u8,
    /// As autorizações de escrita em volume de MOD que estão de pé — ADR 0048.
    ///
    /// **Aqui, e não no `Anfitriao`**, e a diferença é a que faz o caminho
    /// existir. Um `Anfitriao` é criado por pedido em
    /// [`crate::mods::pedidos`] e morre com ele: uma espera registrada dentro
    /// do `aoPedir` que a autorizou seria esquecida antes de o primeiro byte
    /// chegar, e o fluxo encontraria «não há espera com este token» para um
    /// token que o MOD acabou de emitir.
    ///
    /// É compartilhada pela mesma razão que [`Self::telas`]: as duas pontas
    /// estão longe uma da outra — quem registra é o QuickJS, quem confere é o
    /// tratador do fluxo — e este é o objeto que as duas alcançam.
    pub esperas: Arc<std::sync::Mutex<crate::mods::volume::Esperas>>,
    /// Um cadeado por MOD, que é o que serializa os pedidos **daquele** MOD.
    ///
    /// # Por que ele existe, e o que ele substitui
    ///
    /// R11 da revisão da v15: um pedido de MOD tomava o mutex do banco e o
    /// levava ao trabalhador — e o segurava enquanto relia os arquivos do
    /// pacote, recalculava o hash, criava o runtime e executava o pedido,
    /// inclusive as chamadas nativas que o MOD faz. Ler histórico e escrever
    /// texto esperavam por isso.
    ///
    /// Mas soltar aquele mutex sem mais nada perderia a garantia que ele dava
    /// **de graça**: o quintal do MOD é lido, mexido pelo JavaScript e gravado
    /// de volta, e dois pedidos do mesmo MOD sobrepostos escreveriam um sobre o
    /// outro — perda de atualização. O review é explícito em não trocar uma
    /// coisa pela outra.
    ///
    /// Este cadeado é a garantia de volta, no escopo certo: **por MOD**, e não
    /// pelo banco inteiro. Dois pedidos do mesmo MOD esperam um pelo outro; dois
    /// MODs diferentes correm juntos; e quem quer ler histórico não espera por
    /// nenhum dos dois.
    ///
    /// `tokio::sync::Mutex` porque quem o segura atravessa um `await` — o
    /// `spawn_blocking` do executor.
    pub mods_em_curso:
        Arc<std::sync::Mutex<std::collections::HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    /// Os pacotes de MOD cujo hash já foi conferido, por hash.
    ///
    /// # Por que um cache, e por que por hash
    ///
    /// R11. A conferência relê **todos** os arquivos do pacote e recalcula o
    /// hash do conteúdo, a cada pedido. É I/O e CPU no caminho de uma resposta
    /// que a janela espera, repetido para responder sempre a mesma coisa.
    ///
    /// Por hash porque o hash **é** a pergunta: «este pacote é o que o servidor
    /// exige?». Uma entrada no cache diz que o pacote daquele hash foi conferido
    /// e qual é o arquivo de entrada dele. Se o pacote mudar em disco, o hash
    /// que o servidor exige não casa com ele, e a entrada antiga não é
    /// alcançada — a chave não pode ficar velha, porque ela é o conteúdo.
    pub pacotes_conferidos:
        Arc<std::sync::Mutex<std::collections::HashMap<String, PacoteConferido>>>,
    /// A taxa dos avisos das metades de servidor, com o excedente junto por
    /// canal (rascunho da API 6, §7.3). Um só por servidor, porque os pedidos e
    /// os momentos de um MOD dividem a mesma taxa.
    pub avisador: Arc<crate::mods::aviso::Avisador>,
    /// A mesma taxa e o mesmo teto, para os avisos da metade de servidor à
    /// máquina (`mundo.maquinas.avisar`), com o excedente junto por servidor de
    /// jogo. Um orçamento à parte do das janelas: são outros destinatários, e
    /// uma máquina falante não pode atrasar o «mudou» de uma janela.
    pub avisador_de_maquinas: Arc<crate::mods::aviso::Avisador<(String, crate::maquinas::Papel)>>,
    /// A impressão do certificado **de longa duração** deste servidor — a
    /// identidade —, em bytes: o SHA-256 do DER dele, o mesmo cujo hex vai no
    /// `fp=` do link.
    ///
    /// Na 0.17 é também o certificado DTLS que o enlace apresenta (D3): o
    /// `a=fingerprint` é esta impressão, para o nativo e para o navegador.
    /// **Na sala pessoal é outra coisa**: o DTLS dela é efêmero, e isto é o
    /// SHA-256 dos 32 bytes da chave Ed25519 da sala, que é o que quem liga
    /// por código amarra na prova (D5). O valor sai da subida
    /// (`Daemon::bind`), e não da conexão, de propósito.
    ///
    /// **É contra ela que a prova de identidade é conferida** (o S2 e a D5,
    /// `seele_proto::assinatura::prova_de_cliente_2`): uma prova feita para
    /// outro servidor carrega a impressão dele, e não confere aqui.
    pub impressao: [u8; 32],
    /// A recepção da sala pessoal, quando este servidor é uma.
    ///
    /// `None` em todo servidor de sempre. Com ela, o aperto de mão segura quem
    /// liga até quem recebe decidir (ADR 0059), e o app de quem recebe a assina
    /// pela hospedagem.
    pub recepcao: Option<Arc<crate::recepcao::Recepcao>>,
    /// O ator da nuvem de quem hospeda (ADR 0075), quando configurada.
    pub nuvem: Option<crate::nuvem::Nuvem>,
    /// **O servidor cego** (ADR 0076), quando este servidor é um: o grupo e o
    /// que vive só na memória. `None` é o servidor em claro de sempre.
    pub cego: Option<Arc<crate::cego::Cego>>,
}

/// Um pacote de MOD cujo hash já foi conferido.
///
/// Guardado por [`Server::pacotes_conferidos`] — ver o doc daquele campo para
/// por que a chave é o hash.
#[derive(Debug, Clone)]
pub struct PacoteConferido {
    /// A metade de servidor, como ela está em disco.
    ///
    /// O **conteúdo** e não o caminho: é ele que o runtime carrega, e guardá-lo
    /// é o que tira a leitura do caminho de cada pedido. Cabe em memória pela
    /// mesma razão que o teto do pacote existe.
    pub fonte: String,
    /// O que o manifesto desses bytes abre (a porta do tema). Do mesmo
    /// manifesto que deu a `fonte`, e por isso cabe na mesma chave.
    pub portas: crate::mods::Portas,
}

/// Starts the batching writer.
///
/// Collects messages until [`FLUSH_INTERVAL`] elapses, writes them in one
/// transaction, and only then broadcasts them. See the module docs on why the
/// order is fixed.
pub fn spawn_writer(
    persistence: Arc<Mutex<Persistence>>,
    events: broadcast::Sender<Event>,
) -> mpsc::Sender<WriteRequest> {
    let (tx, mut rx) = mpsc::channel::<WriteRequest>(1024);

    tokio::spawn(async move {
        let mut pending: Vec<PendingMessage> = Vec::new();
        let mut ligacoes = Ligacoes::default();
        let mut ticker = tokio::time::interval(FLUSH_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                request = rx.recv() => {
                    match request {
                        // **Com teto** ([`TETO_DO_LOTE`]): cheio, grava agora,
                        // sem esperar o relógio. Sem isto um lote anunciava
                        // mais do que o anel guarda, e o barramento passava à
                        // frente de todo mundo de uma vez.
                        Some(WriteRequest::Mensagem(message)) => {
                            pending.push(message);
                            if pending.len() >= TETO_DO_LOTE {
                                flush(&persistence, &events, &mut pending).await;
                            }
                        }
                        // **O que estava na fila primeiro**: uma mensagem dita
                        // antes da virada é da ligação que acabou, e sai com
                        // ela.
                        Some(WriteRequest::Ligacao(pedido)) => {
                            flush(&persistence, &events, &mut pending).await;
                            virar_a_ligacao(&persistence, &events, &mut ligacoes, pedido).await;
                        }
                        // The server is shutting down. Flush what is left rather
                        // than dropping messages the clients believe are queued.
                        None => {
                            flush(&persistence, &events, &mut pending).await;
                            return;
                        }
                    }
                }
                _ = ticker.tick() => {
                    flush(&persistence, &events, &mut pending).await;
                }
            }
        }
    });

    tx
}

/// O que quem grava lembra das ligações da sala pessoal entre uma virada e
/// outra. **Números, e nada mais**: nem texto, nem autor, nem hora.
#[derive(Debug, Default)]
struct Ligacoes {
    /// A última geração cumprida.
    cumprida: u64,
    /// As mensagens apagadas no fim de uma ligação, que a tela de quem hospeda
    /// ainda mostra. Saem dela no começo da próxima.
    apagadas: Vec<(ChannelId, MessageId)>,
}

/// **O texto de uma ligação não passa para a seguinte.**
///
/// - **No fim**, o texto sai do banco na hora. Fica uma linha só, apagada e sem
///   texto, no número da última mensagem (ver
///   [`Messages::esquecer_a_ligacao`]), e os números do que saiu ficam aqui.
///   A tela de quem hospeda continua mostrando a conversa: quem hospeda já tem
///   aquele texto, e pode querer lê-lo ou copiá-lo depois de desligar.
/// - **No começo** da seguinte, sai tudo, inclusive a marca e o que quem
///   hospeda escreveu sozinho entre as duas, e os números recomeçam em 1: a
///   primeira mensagem de quem chega não conta quantas houve antes. Antes de
///   alguém entrar, a sessão de quem hospeda recebe um `MessageRemoved` de
///   cada mensagem que saiu, para a tela dela não juntar as duas conversas: o
///   cliente descarta uma mensagem de número que já conhece.
///
/// Uma virada de geração já cumprida não faz nada. Um começo que chega sem o
/// fim antes (a fila estava cheia) apaga tudo do mesmo jeito.
async fn virar_a_ligacao(
    persistence: &Arc<Mutex<Persistence>>,
    events: &broadcast::Sender<Event>,
    ligacoes: &mut Ligacoes,
    pedido: PedidoDaLigacao,
) {
    let PedidoDaLigacao { virada, feito } = pedido;
    let mut cumprida = true;
    if virada.geracao > ligacoes.cumprida {
        let comeco = virada.tipo == crate::campainha::TipoDeVirada::Comeco;
        let tiradas = {
            let mut guard = persistence.lock().await;
            Messages::new(&mut guard).esquecer_a_ligacao(!comeco)
        };
        match tiradas {
            Ok(tiradas) => {
                ligacoes.cumprida = virada.geracao;
                ligacoes.apagadas.extend(tiradas);
                if comeco {
                    let mut remover = std::mem::take(&mut ligacoes.apagadas);
                    remover.sort_unstable_by_key(|(canal, id)| (canal.get(), id.get()));
                    remover.dedup();
                    tracing::info!(
                        geracao = virada.geracao,
                        removidas = remover.len(),
                        "sala: a ligação começou sem o texto de antes"
                    );
                    avisar_as_remocoes(events, &remover).await;
                } else {
                    tracing::info!(
                        geracao = virada.geracao,
                        apagadas = ligacoes.apagadas.len(),
                        "sala: a ligação acabou e o texto dela saiu"
                    );
                }
            }
            Err(error) => {
                cumprida = false;
                tracing::error!(%error, geracao = virada.geracao, "sala: o texto da ligação não saiu");
            }
        }
    }
    if let Some(feito) = feito {
        let _ = feito.send(cumprida);
    }
}

/// Um `MessageRemoved` por mensagem que saiu, **em lotes do tamanho que o anel
/// aguenta**, com o intervalo de gravação entre eles: o barramento guarda
/// [`ANEL_DO_BARRAMENTO`] eventos, e uma sessão que fica para trás dele é
/// derrubada. É o mesmo teto de [`TETO_DO_LOTE`] que a gravação respeita.
async fn avisar_as_remocoes(events: &broadcast::Sender<Event>, remover: &[(ChannelId, MessageId)]) {
    let mut lotes = remover.chunks(TETO_DO_LOTE).peekable();
    while let Some(lote) = lotes.next() {
        for &(channel, id) in lote {
            let _ = events.send(Event::MessageRemoved { channel, id });
        }
        if lotes.peek().is_some() {
            tokio::time::sleep(FLUSH_INTERVAL).await;
        }
    }
}

async fn flush(
    persistence: &Arc<Mutex<Persistence>>,
    events: &broadcast::Sender<Event>,
    pending: &mut Vec<PendingMessage>,
) {
    if pending.is_empty() {
        return;
    }
    let batch = std::mem::take(pending);
    let stored = {
        let mut guard = persistence.lock().await;
        let mut messages = Messages::new(&mut guard);
        match messages.append_batch(&batch) {
            Ok(stored) => stored,
            Err(error) => {
                // **Falha do lote inteiro**, que agora quer dizer só uma coisa:
                // a transação não abriu ou não fechou. Um registro inválido
                // dentro dela já não chega aqui — ele volta como
                // `Gravacao::Falhou` e as outras mensagens seguem gravadas, que
                // é o conserto do R04.
                //
                // Perder o lote é ruim; perdê-lo em silêncio é pior, e era o
                // que acontecia: quem escreveu não via a mensagem aparecer e não
                // recebia nada dizendo por quê. Agora cada remetente é avisado.
                tracing::error!(%error, count = batch.len(), "message batch failed");
                for message in &batch {
                    let _ = events.send(Event::MessageRejected {
                        channel: message.channel,
                        author: message.author,
                        client_message_id: message.client_message_id,
                        reason: seele_proto::control::MessageRefusal::StorageFailed,
                    });
                }
                return;
            }
        }
    };

    // Committed, therefore durable, therefore safe to announce.
    for gravacao in stored {
        let _ = match gravacao {
            Gravacao::Feita(message) => events.send(Event::MessagePosted(message)),
            // A recusa vai pelo mesmo barramento das outras, e a sessão de quem
            // escreveu é a única que a repassa — ver `session::translate`.
            Gravacao::Falhou {
                channel,
                author,
                client_message_id,
                motivo,
            } => events.send(Event::MessageRejected {
                channel,
                author,
                client_message_id,
                reason: motivo,
            }),
            // **Não anunciada ao canal**: ver `Gravacao::Apagada`. Só quem
            // repetiu recebe a recusa, pelo mesmo caminho das outras — e é ela
            // que tira a chave da conta do que está no ar (`TETO_NO_AR`).
            Gravacao::Apagada {
                channel,
                author,
                client_message_id,
                id,
            } => {
                tracing::info!(
                    ?channel,
                    ?author,
                    ?id,
                    "a chave repetida é de uma mensagem apagada pela moderação: recusada, e não anunciada"
                );
                events.send(Event::MessageRejected {
                    channel,
                    author,
                    client_message_id,
                    reason: seele_proto::control::MessageRefusal::Apagada,
                })
            }
        };
    }
}

impl Server {
    /// Queues a message for the next batch.
    ///
    /// Returns once it is queued, not once it is durable. The caller must not
    /// confirm anything to the client here; the broadcast after the commit is
    /// what does that.
    ///
    /// # Errors
    ///
    /// Fails if the writer task has stopped.
    pub async fn post(&self, message: PendingMessage) -> Result<()> {
        self.writes.send(WriteRequest::Mensagem(message)).await?;
        Ok(())
    }

    /// Espera quem grava cumprir as viradas de ligação até `geracao`.
    ///
    /// É o que a sessão de quem foi atendido na sala pessoal faz antes de
    /// seguir: com a resposta `true`, o texto de uma ligação anterior já saiu
    /// do banco, e nenhum caminho o devolve a quem chega — nem a um cliente
    /// antigo, nem a um modificado. Se a virada não tinha entrado na fila, esta
    /// a cumpre como um começo. `false`: apagar falhou, ou quem grava parou, e
    /// a sessão não deve seguir.
    pub async fn garantir_a_ligacao(&self, geracao: u64) -> bool {
        let (feito, resposta) = tokio::sync::oneshot::channel();
        let pedido = PedidoDaLigacao {
            virada: crate::campainha::Virada {
                geracao,
                tipo: crate::campainha::TipoDeVirada::Comeco,
            },
            feito: Some(feito),
        };
        if self
            .writes
            .send(WriteRequest::Ligacao(pedido))
            .await
            .is_err()
        {
            return false;
        }
        resposta.await.unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instant() -> Instant {
        Instant::now()
    }

    /// `quantas` mensagens no escritor, e quanto o relógio andou até todas
    /// serem anunciadas. Gravadas ou recusadas, tanto faz: cada uma vira um
    /// evento só no barramento, e é o anúncio que se mede.
    async fn anunciar(
        writes: &mpsc::Sender<WriteRequest>,
        ouvindo: &mut broadcast::Receiver<Event>,
        quantas: usize,
    ) -> Duration {
        let comeco = tokio::time::Instant::now();
        for numero in 0..quantas {
            let message = PendingMessage {
                channel: ChannelId(1),
                author: PersonId(1),
                author_nickname: "ana".into(),
                body: format!("{numero}"),
                replies_to: None,
                client_message_id: Some(seele_proto::ids::ClientMessageId(numero as u64 + 1)),
            };
            writes
                .send(WriteRequest::Mensagem(message))
                .await
                .expect("o escritor está de pé");
        }
        for _ in 0..quantas {
            ouvindo.recv().await.expect("o escritor anuncia cada uma");
        }
        comeco.elapsed()
    }

    /// **A pendência 61: o lote cheio é gravado sem esperar o relógio.**
    ///
    /// Sem o teto, o escritor juntava tudo o que chegasse em [`FLUSH_INTERVAL`]
    /// e anunciava de uma vez, e um lote acima do anel passava à frente de toda
    /// sessão viva. Pela porta de fora (`rajada_de_muitos.rs`) este teto
    /// sozinho não aparece: a contrapressão por conexão segura antes, e passar
    /// dela pede mais conexões do que um endereço consegue abrir. Aqui ele
    /// aparece, no relógio de mentira do `tokio`: um lote a menos que o teto
    /// espera o tique, e o lote no teto sai na hora.
    #[tokio::test(start_paused = true)]
    async fn o_lote_cheio_e_gravado_sem_esperar_o_relogio() {
        let persistence = Arc::new(Mutex::new(
            Persistence::open(&crate::persistence::Location::Memory).expect("banco em memória"),
        ));
        let (events, mut ouvindo) = broadcast::channel(ANEL_DO_BARRAMENTO);
        let writes = spawn_writer(persistence, events);

        // O controle: um a menos que o teto espera o tique. Sem ele, o teste
        // não distinguiria «saiu na hora» de «o relógio não andou».
        let abaixo = anunciar(&writes, &mut ouvindo, TETO_DO_LOTE - 1).await;
        assert!(
            abaixo > Duration::ZERO,
            "um lote abaixo do teto saiu sem o tique ({abaixo:?}): o teste não mede o teto"
        );

        let no_teto = anunciar(&writes, &mut ouvindo, TETO_DO_LOTE).await;
        assert!(
            no_teto < FLUSH_INTERVAL,
            "o lote de {TETO_DO_LOTE} esperou {no_teto:?} pelo relógio: o escritor não grava ao \
             chegar ao teto, e um lote acima do anel passa à frente de todo mundo"
        );
    }

    #[test]
    fn a_seat_is_held_for_the_grace_period() {
        // specs/02-protocolo.md: the server holds the slot for the same five
        // minutes as the client's internal battery.
        let mut slots = Slots::default();
        let now = instant();
        slots.reserve(PersonId(1), SessionId(1), VoiceRoomId(1), Ssrc(7), now);

        let reclaimed = slots.reclaim(PersonId(1), now + Duration::from_secs(60));
        assert_eq!(reclaimed, Some((VoiceRoomId(1), Ssrc(7))));
    }

    #[test]
    fn a_reconnecting_person_gets_their_own_ssrc_back() {
        // Otherwise a sixty-second outage looks to everybody else like the person
        // left and a stranger arrived, and every listener's jitter buffer starts
        // from scratch.
        let mut slots = Slots::default();
        let now = instant();
        slots.reserve(PersonId(1), SessionId(1), VoiceRoomId(2), Ssrc(42), now);

        let (voice_room, ssrc) = slots.reclaim(PersonId(1), now).expect("seat held");
        assert_eq!(voice_room, VoiceRoomId(2));
        assert_eq!(ssrc, Ssrc(42));
    }

    #[test]
    fn an_expired_seat_is_not_reclaimable() {
        let mut slots = Slots::default();
        let now = instant();
        slots.reserve(PersonId(1), SessionId(1), VoiceRoomId(1), Ssrc(7), now);

        let after = now + seele_proto::transport::SESSION_GRACE + Duration::from_secs(1);
        assert_eq!(slots.reclaim(PersonId(1), after), None);
    }

    #[test]
    fn reclaiming_twice_only_works_once() {
        // The seat is taken by the reconnection. A second claim would let one
        // person occupy two.
        let mut slots = Slots::default();
        let now = instant();
        slots.reserve(PersonId(1), SessionId(1), VoiceRoomId(1), Ssrc(7), now);

        assert!(slots.reclaim(PersonId(1), now).is_some());
        assert!(slots.reclaim(PersonId(1), now).is_none());
    }

    #[test]
    fn the_sweeper_frees_expired_seats() {
        // Without this a server slowly fills with seats held for people who are
        // never coming back, and specs/04 caps a voice room at a member limit.
        let mut slots = Slots::default();
        let now = instant();
        slots.reserve(PersonId(1), SessionId(1), VoiceRoomId(1), Ssrc(1), now);
        slots.reserve(PersonId(2), SessionId(2), VoiceRoomId(1), Ssrc(2), now);
        assert_eq!(slots.held(), 2);

        let after = now + seele_proto::transport::SESSION_GRACE + Duration::from_secs(1);
        assert_eq!(slots.sweep(after), 2);
        assert_eq!(slots.held(), 0);
    }

    #[test]
    fn the_sweeper_leaves_live_seats_alone() {
        let mut slots = Slots::default();
        let now = instant();
        slots.reserve(PersonId(1), SessionId(1), VoiceRoomId(1), Ssrc(1), now);
        assert_eq!(slots.sweep(now + Duration::from_secs(30)), 0);
        assert_eq!(slots.held(), 1);
    }

    // ---- who is in which voice room ----

    fn occupant(person: u64, nickname: &str) -> Occupant {
        sentado(person, nickname, SessionId(person))
    }

    /// O mesmo, com a sessão escolhida: é o que separa duas conexões da mesma
    /// pessoa, que é o caso que o guarda existe para atender.
    fn sentado(person: u64, nickname: &str, sessao: SessionId) -> Occupant {
        Occupant {
            person: PersonId(person),
            nickname: nickname.to_owned(),
            ssrc: Ssrc(u32::try_from(person * 10).expect("ssrc")),
            sessao,
            aparelho: String::new(),
        }
    }

    #[test]
    fn the_whole_server_is_readable_at_once_and_not_one_room_at_a_time() {
        // The half of gap G15 that was missing. `in_voice_room` answered "who is in
        // the room I am walking into"; nothing answered "who is in the other
        // four", and the v3 layout draws those four with their occupants under
        // them. They were drawn empty however many people were in them.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(1), occupant(1, "marcela"));
        occupancy.seat(VoiceRoomId(1), occupant(2, "rafael"));
        occupancy.seat(VoiceRoomId(2), occupant(3, "carla"));

        let mut everywhere: Vec<(u32, u64)> = occupancy
            .everywhere()
            .into_iter()
            .map(|(voice_room, seated)| (voice_room.0, seated.person.0))
            .collect();
        everywhere.sort_unstable();

        assert_eq!(everywhere, [(1, 1), (1, 2), (2, 3)]);
    }

    #[test]
    fn onde_uma_pessoa_esta_sentada_e_perguntavel_pelo_nome_dela() {
        // Quem precisa disto é a retirada de consentimento no caminho entre
        // pares: quem deixa de emprestar encerra os repasses que fazia, e cada
        // espectador órfão tem de voltar a ser servido **pela sala em que ele
        // está** — que não é necessariamente a de quem retirou, porque pessoas
        // trocam de sala sem redeclarar nada.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(1), occupant(1, "marcela"));
        occupancy.seat(VoiceRoomId(2), occupant(3, "carla"));

        assert_eq!(occupancy.onde_esta(PersonId(1)), Some(VoiceRoomId(1)));
        assert_eq!(occupancy.onde_esta(PersonId(3)), Some(VoiceRoomId(2)));
        assert_eq!(occupancy.onde_esta(PersonId(9)), None);
    }

    #[test]
    fn leaving_says_which_rooms_were_left() {
        // The caller that needs this is the end of a connection, which does not
        // know where the person was sitting: a session can end at any `?`. If
        // this said nothing, the departure could not be announced, and the
        // person would stay on everybody's screen until they came back.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(7), occupant(1, "marcela"));

        assert_eq!(
            occupancy.vacate_everywhere(PersonId(1)),
            vec![VoiceRoomId(7)]
        );
        assert!(occupancy.everywhere().is_empty());
    }

    #[test]
    fn a_sessao_velha_nao_desocupa_o_assento_que_a_nova_tomou() {
        // **O defeito de campo, em três linhas.** Numa queda silenciosa a conexão
        // nova da mesma pessoa sobe perto dos 15 s e a velha só é desmontada aos
        // 20 s, quando o tempo ocioso do transporte estoura. Chaveado só por
        // pessoa, o desmonte da velha apagava o assento da nova — e quem foi
        // apagado não recebe `PersonLeft`, então continua se vendo na sala
        // enquanto desapareceu da de todo mundo.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(1), sentado(1, "marcela", SessionId(7)));
        // A reconexão: a mesma pessoa, outra conexão. Sentar substitui, e não
        // acumula — um roster com o mesmo nome duas vezes é um roster em que
        // ninguém confia.
        occupancy.seat(VoiceRoomId(1), sentado(1, "marcela", SessionId(8)));

        assert!(
            occupancy
                .vacate_everywhere_da_sessao(PersonId(1), SessionId(7))
                .is_empty(),
            "a conexão velha desocupou o assento da nova, e ainda anunciaria a saída"
        );
        assert_eq!(occupancy.in_voice_room(VoiceRoomId(1)).len(), 1);

        // E a conexão vigente continua podendo sair.
        assert_eq!(
            occupancy.vacate_everywhere_da_sessao(PersonId(1), SessionId(8)),
            vec![VoiceRoomId(1)]
        );
    }

    #[test]
    fn a_sessao_velha_nao_tira_da_sala_o_assento_que_a_nova_tomou() {
        // O mesmo, pelo caminho de uma sala só: é o que `SairDaVoiceRoom` e a
        // sala apagada usam, e eram duas cópias parciais desta contabilidade.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(3), sentado(1, "marcela", SessionId(7)));
        occupancy.seat(VoiceRoomId(3), sentado(1, "marcela", SessionId(8)));

        assert!(
            !occupancy.vacate_da_sessao(VoiceRoomId(3), PersonId(1), SessionId(7)),
            "a saída da conexão velha valeu, e o `PersonLeft` dela apagaria da tela \
             de todo mundo alguém que está na sala"
        );
        assert!(occupancy.vacate_da_sessao(VoiceRoomId(3), PersonId(1), SessionId(8)));
    }

    #[test]
    fn a_sessao_velha_nao_tira_dos_presentes_quem_esta_conectado() {
        // Sem isto, o `PersonGone` da conexão velha apagava a pessoa da lista de
        // todo mundo — e `translate` não manda `PersonGone` para a própria
        // pessoa, de modo que ela nunca saberia que foi apagada.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(7))));
        // A reconexão não é uma chegada nova: é a mesma pessoa, e um segundo
        // anúncio faria a lista de todo mundo piscar sem nada ter mudado.
        assert!(!presentes.chegou(sentado(1, "marcela", SessionId(8))));

        assert!(
            !presentes.saiu(PersonId(1), SessionId(7)),
            "a conexão velha tirou dos presentes quem está conectado agora"
        );
        assert_eq!(presentes.todos().len(), 1);
        assert!(presentes.saiu(PersonId(1), SessionId(8)));
    }

    #[test]
    fn quem_reconecta_passa_a_ser_a_vigente_e_a_anterior_perde_a_autoridade() {
        // A invariante de que todo o resto desta família depende, e que uma
        // revisão independente apontou não estar presa por teste nenhum:
        // `chegou` não compara sessão, então é a **chegada** que decide quem é a
        // conexão vigente de uma pessoa. Se ela deixasse de sobrescrever, os
        // guardas continuariam «funcionando» e apontariam para a conexão errada:
        // a velha seguiria vigente, poderia desocupar e desistir de reservar
        // assento pela nova, e nenhum dos testes acima reclamaria — eles só
        // olham `saiu`.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(7))));
        assert!(presentes.e_a_vigente(PersonId(1), SessionId(7)));

        assert!(!presentes.chegou(sentado(1, "marcela", SessionId(8))));
        assert!(
            presentes.e_a_vigente(PersonId(1), SessionId(8)),
            "a conexão que acabou de reconectar não é a vigente desta pessoa, e \
             tudo o que ela fizer daqui para a frente será recusado como se \
             fosse de uma sessão morta"
        );
        assert!(
            !presentes.e_a_vigente(PersonId(1), SessionId(7)),
            "a conexão velha continua vigente depois de a nova chegar, e é ela \
             quem vai poder desocupar e anunciar a saída de quem está aqui"
        );
    }

    #[test]
    fn sem_registro_de_presenca_ninguem_e_a_vigente() {
        // O ramo que a primeira versão deixava permissivo. Ele não protege quem
        // morreu antes de se anunciar presente — essa conexão nunca entrou em
        // sala e nunca chega a perguntar isto —; ele só disparava quando o
        // registro já tinha sido tirado por uma sessão posterior.
        let presentes = Presentes::default();
        assert!(!presentes.e_a_vigente(PersonId(1), SessionId(7)));
    }

    #[test]
    fn a_sessao_velha_nao_reserva_assento_depois_de_a_nova_ter_saido_de_proposito() {
        // O encadeamento que sobrou da primeira versão deste guarda, e que uma
        // revisão encontrou: a sessão 7 cai calada; a 8 reconecta e toma o
        // registro de presença; a 8 sai da sala de propósito e se desconecta,
        // levando o registro embora; só então a 7 morre, até vinte segundos
        // depois. Sem registro a que se comparar, a 7 gravava uma reserva de
        // cinco minutos com a sala e o `ssrc` velhos, e a conexão seguinte
        // re-sentava na sala quem tinha saído por vontade própria.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(7))));
        assert!(!presentes.chegou(sentado(1, "marcela", SessionId(8))));
        // A 7 ainda conta como viva para o servidor (pode ser outro aparelho
        // da mesma conta), então a pessoa continua presente e a 7 é promovida
        // a vigente. Isso não pode bastar para ela reservar assento.
        assert!(!presentes.saiu(PersonId(1), SessionId(8)));
        assert!(presentes.e_a_vigente(PersonId(1), SessionId(7)));

        let mut slots = Slots::default();
        assert!(
            !reservar_o_assento_da_carencia(
                &presentes,
                &mut slots,
                PersonId(1),
                SessionId(7),
                VoiceRoomId(3),
                Ssrc(70),
                Instant::now(),
            ),
            "a conexão velha guardou assento para quem tinha acabado de sair de propósito"
        );
        assert_eq!(slots.held(), 0);
        assert_eq!(slots.reclaim(PersonId(1), Instant::now()), None);
    }

    #[test]
    fn a_sessao_velha_nao_reserva_o_assento_de_quem_ja_voltou() {
        // A reserva é da mesma família do resto: ela vale cinco minutos e
        // re-senta a pessoa na conexão seguinte. Gravada pela conexão velha que
        // morre depois da volta, ela põe de novo na sala quem tinha acabado de
        // sair de propósito — e com o `ssrc` errado.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(8))));
        let mut slots = Slots::default();

        assert!(
            !reservar_o_assento_da_carencia(
                &presentes,
                &mut slots,
                PersonId(1),
                SessionId(7),
                VoiceRoomId(3),
                Ssrc(70),
                Instant::now(),
            ),
            "a conexão velha guardou um assento para uma pessoa que já voltou por outra"
        );
        assert_eq!(slots.held(), 0);

        // E o outro lado, que é o que impede o guarda de cobrar caro de quem
        // caiu de verdade: a conexão vigente reserva.
        assert!(reservar_o_assento_da_carencia(
            &presentes,
            &mut slots,
            PersonId(1),
            SessionId(8),
            VoiceRoomId(3),
            Ssrc(10),
            Instant::now(),
        ));
        assert_eq!(
            slots.reclaim(PersonId(1), Instant::now()),
            Some((VoiceRoomId(3), Ssrc(10)))
        );
    }

    #[test]
    fn a_reserva_escrita_depois_da_volta_e_descartada_por_quem_voltou() {
        // A janela que o guarda da reserva não alcança: a conexão nova resgata o
        // assento no `handshake` e só depois entra em `Presentes`. Uma conexão
        // velha que morra no meio disso ainda é «a vigente» e grava a reserva —
        // com a sala e o `ssrc` velhos, valendo cinco minutos. Quem volta
        // descarta, porque o resgate dela já aconteceu e nada legítimo pode ter
        // sido escrito depois.
        const VELHA: SessionId = SessionId(1);
        const NOVA: SessionId = SessionId(2);

        let mut slots = Slots::default();
        slots.reserve(PersonId(1), VELHA, VoiceRoomId(3), Ssrc(70), Instant::now());

        assert!(
            descartar_a_reserva_de_quem_ja_voltou(&mut slots, PersonId(1), NOVA),
            "a reserva obsoleta da conexão velha sobreviveu à volta da pessoa, e \
             cinco minutos depois ela é re-sentada numa sala de onde saiu"
        );
        assert_eq!(slots.held(), 0);
        assert_eq!(slots.reclaim(PersonId(1), Instant::now()), None);

        // E o outro lado, para que o teste não passe por descartar sempre: sem
        // reserva nenhuma não há o que descartar, e ninguém mente dizendo que
        // descartou. A reserva de outra pessoa fica onde está.
        assert!(!descartar_a_reserva_de_quem_ja_voltou(
            &mut slots,
            PersonId(1),
            NOVA
        ));
        slots.reserve(PersonId(2), VELHA, VoiceRoomId(3), Ssrc(20), Instant::now());
        assert!(!descartar_a_reserva_de_quem_ja_voltou(
            &mut slots,
            PersonId(1),
            NOVA
        ));
        assert_eq!(slots.held(), 1);
    }

    #[test]
    fn a_reserva_da_propria_sessao_vigente_nao_e_descartada() {
        // O descarte era o único guarda desta família que se apoiava só na ordem
        // dos acontecimentos: «o resgate já foi, logo o que existe é de outra
        // conexão». Chaveado por sessão, ele responde à pergunta certa — quem
        // escreveu — e uma reserva escrita pela conexão vigente sobrevive, mesmo
        // que uma mudança futura passe a gravá-la antes deste ponto.
        const VIGENTE: SessionId = SessionId(9);

        let mut slots = Slots::default();
        slots.reserve(
            PersonId(1),
            VIGENTE,
            VoiceRoomId(3),
            Ssrc(70),
            Instant::now(),
        );

        assert!(
            !descartar_a_reserva_de_quem_ja_voltou(&mut slots, PersonId(1), VIGENTE),
            "o descarte comeu a reserva da própria conexão vigente, que é o \
             assento que ela espera resgatar quando cair"
        );
        assert_eq!(
            slots.reclaim(PersonId(1), Instant::now()),
            Some((VoiceRoomId(3), Ssrc(70)))
        );
    }

    #[test]
    fn a_mesma_conta_em_dois_aparelhos_continua_presente_ate_o_ultimo_sair() {
        // Um lugar na chamada: a mesma chave em dois aparelhos é uma pessoa só
        // para os outros, e fechar um deles não a tira da lista. Na 2.0.5 o
        // `saiu` da conexão mais nova tirava a pessoa e o `PersonGone` a
        // apagava da lista de todo mundo com o outro aparelho ainda conectado.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(7))));
        assert!(
            !presentes.chegou(sentado(1, "marcela", SessionId(8))),
            "o segundo aparelho foi anunciado como chegada nova: a lista de \
             todo mundo ganharia a mesma pessoa duas vezes"
        );
        assert_eq!(presentes.conexoes(PersonId(1)), 2);
        assert_eq!(
            presentes.todos().len(),
            1,
            "a mesma pessoa duas vezes na lista"
        );

        assert!(
            !presentes.saiu(PersonId(1), SessionId(8)),
            "fechar o aparelho mais novo tirou a pessoa, e o outro continua conectado"
        );
        assert!(presentes.esta_presente(PersonId(1)));
        assert!(presentes.e_a_vigente(PersonId(1), SessionId(7)));
        assert_eq!(presentes.conexoes(PersonId(1)), 1);
        assert!(
            presentes.saiu(PersonId(1), SessionId(7)),
            "o último aparelho saiu e a pessoa ficou na lista"
        );
        assert!(!presentes.esta_presente(PersonId(1)));

        // E na outra ordem: o mais velho sai primeiro, e nada muda para ninguém.
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(9))));
        assert!(!presentes.chegou(sentado(1, "marcela", SessionId(10))));
        assert!(!presentes.saiu(PersonId(1), SessionId(9)));
        assert!(presentes.e_a_vigente(PersonId(1), SessionId(10)));
        assert_eq!(presentes.conexoes(PersonId(1)), 1);
        assert!(presentes.saiu(PersonId(1), SessionId(10)));
    }

    #[test]
    fn quem_fala_pela_pessoa_e_o_aparelho_da_chamada() {
        // A chamada está no aparelho mais velho (7); o mais novo (8) abriu o
        // servidor só para ler. Quem publica o estado, abre a tela e é movido
        // é o 7, e não a vigente.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(1, "marcela", SessionId(7))));
        assert!(!presentes.chegou(sentado(1, "marcela", SessionId(8))));
        assert!(fala_pela_pessoa(
            &presentes,
            Some(SessionId(7)),
            PersonId(1),
            SessionId(7)
        ));
        assert!(!fala_pela_pessoa(
            &presentes,
            Some(SessionId(7)),
            PersonId(1),
            SessionId(8)
        ));
        // Fora de sala, a vigente, como antes.
        assert!(fala_pela_pessoa(
            &presentes,
            None,
            PersonId(1),
            SessionId(8)
        ));
        assert!(!fala_pela_pessoa(
            &presentes,
            None,
            PersonId(1),
            SessionId(7)
        ));

        let mut telas = Telas::default();
        assert_eq!(
            comecar_a_tela_da_conexao_vigente(
                &presentes,
                Some(SessionId(7)),
                &mut telas,
                VoiceRoomId(1),
                PersonId(1),
                SessionId(7),
                ScreenId(2),
            ),
            AberturaDeTela::Aberta { substituida: None },
            "o aparelho que está na chamada não pôde abrir a tela porque outro \
             aparelho da mesma conta conectou depois dele"
        );
        assert_eq!(
            comecar_a_tela_da_conexao_vigente(
                &presentes,
                Some(SessionId(7)),
                &mut telas,
                VoiceRoomId(1),
                PersonId(1),
                SessionId(8),
                ScreenId(3),
            ),
            AberturaDeTela::DeConexaoVelha,
            "o aparelho fora da chamada tomou a tela do que está nela"
        );
    }

    #[test]
    fn o_occupancy_diz_qual_conexao_esta_na_chamada() {
        let mut occupancy = Occupancy::default();
        assert_eq!(occupancy.sessao_da_chamada(PersonId(1)), None);
        occupancy.seat(VoiceRoomId(2), sentado(1, "marcela", SessionId(7)));
        assert_eq!(occupancy.sessao_da_chamada(PersonId(1)), Some(SessionId(7)));
        // O outro aparelho entra: o assento muda de conexão, e de sala junto.
        let saiu_de = occupancy.seat(VoiceRoomId(3), sentado(1, "marcela", SessionId(8)));
        assert_eq!(saiu_de, vec![VoiceRoomId(2)]);
        assert_eq!(occupancy.sessao_da_chamada(PersonId(1)), Some(SessionId(8)));
        assert_eq!(occupancy.onde_esta(PersonId(1)), Some(VoiceRoomId(3)));
        assert_eq!(
            occupancy.quantos(VoiceRoomId(3)),
            1,
            "a conta sentada duas vezes"
        );
    }

    #[test]
    fn o_assento_guardado_volta_para_o_mesmo_aparelho_e_nao_para_outro() {
        let agora = Instant::now();
        let mut slots = Slots::default();
        slots.reserve(PersonId(1), SessionId(7), VoiceRoomId(3), Ssrc(70), agora);
        slots.lembrar_o_aparelho(PersonId(1), "app no Mac".into());
        assert_eq!(
            slots.reclaim_do_aparelho(PersonId(1), "navegador", agora),
            None,
            "abrir o servidor no navegador entrou sozinho na chamada que o app deixou"
        );
        assert_eq!(
            slots.held(),
            1,
            "o outro aparelho gastou o assento de quem caiu"
        );
        assert_eq!(
            slots.reclaim_do_aparelho(PersonId(1), "app no Mac", agora),
            Some((VoiceRoomId(3), Ssrc(70)))
        );
        // Sem nome guardado, como antes: qualquer conexão da pessoa resgata.
        slots.reserve(PersonId(2), SessionId(8), VoiceRoomId(3), Ssrc(80), agora);
        assert_eq!(
            slots.reclaim_do_aparelho(PersonId(2), "navegador", agora),
            Some((VoiceRoomId(3), Ssrc(80)))
        );
    }

    #[test]
    fn o_nome_do_aparelho_sai_do_que_o_cliente_disse() {
        assert_eq!(nome_do_aparelho("navegador/2.0.6"), "navegador");
        assert_eq!(nome_do_aparelho("2.0.6 (macOS)"), "app no Mac");
        assert_eq!(nome_do_aparelho("2.0.6 (Windows)"), "app no Windows");
        assert_eq!(nome_do_aparelho("2.0.6 (Linux)"), "app no Linux");
        assert_eq!(nome_do_aparelho("2.0.5"), "app");
        assert_eq!(nome_do_aparelho(""), "app");
    }

    #[test]
    fn a_mudanca_de_sala_anunciada_nao_e_respondida_pela_conexao_velha() {
        // `Event::PersonMoved` chega a **todas** as conexões da pessoa movida, e
        // a resposta a ele — `session::assentar` — tira a pessoa de toda sala
        // anterior sem conferir sessão, de propósito. Respondido pela conexão
        // velha, o anúncio vira o mesmo defeito por outra porta: a mídia e a tela
        // da conexão nova desmontadas, e a pessoa re-sentada com um `ssrc` e um
        // canal que já morreram.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(10, "marcela", SessionId(7))));
        assert!(!presentes.chegou(sentado(10, "marcela", SessionId(8))));

        assert!(
            !a_mudanca_de_sala_e_desta_conexao(&presentes, None, PersonId(10), SessionId(7)),
            "a conexão velha respondeu à mudança de sala e vai desmontar a sala \
             da conexão nova para sentar com o canal dela, que já morreu"
        );
        // E o outro lado, para que o teste não passe por recusar sempre: quem é
        // a conexão vigente responde ao anúncio, que é o caso comum — mover
        // alguém por moderação.
        assert!(a_mudanca_de_sala_e_desta_conexao(
            &presentes,
            None,
            PersonId(10),
            SessionId(8)
        ));
    }

    #[test]
    fn a_tela_pedida_pela_conexao_velha_nao_toma_a_vaga_da_nova() {
        // A última escrita por pessoa desta família. A vaga de tela é
        // sobrescrita de propósito — é assim que quem reconecta toma a vaga da
        // conexão anterior —, e sem conferir a sessão a mesma porta serve ao
        // contrário: um `StartScreenShare` atrasado da conexão velha toma a vaga
        // da nova e ainda manda `ScreenShareStopped` da tela que a nova acabou
        // de abrir, apagando da tela de quem assiste a transmissão viva.
        let mut presentes = Presentes::default();
        assert!(presentes.chegou(sentado(10, "marcela", SessionId(7))));
        assert!(!presentes.chegou(sentado(10, "marcela", SessionId(8))));

        let mut telas = Telas::default();
        assert_eq!(
            comecar_a_tela_da_conexao_vigente(
                &presentes,
                None,
                &mut telas,
                VoiceRoomId(1),
                PersonId(10),
                SessionId(8),
                ScreenId(2),
            ),
            AberturaDeTela::Aberta { substituida: None }
        );

        assert_eq!(
            comecar_a_tela_da_conexao_vigente(
                &presentes,
                None,
                &mut telas,
                VoiceRoomId(1),
                PersonId(10),
                SessionId(7),
                ScreenId(1),
            ),
            AberturaDeTela::DeConexaoVelha,
            "a conexão velha tomou a vaga de tela da nova, e quem chama vai \
             anunciar o fim da transmissão que está no ar"
        );
        // E nada foi escrito: a vaga continua sendo da conexão nova, com a tela
        // dela.
        assert_eq!(
            telas.de(PersonId(10), SessionId(8)),
            Some((VoiceRoomId(1), ScreenId(2)))
        );
        assert_eq!(telas.em(VoiceRoomId(1)), vec![(PersonId(10), ScreenId(2))]);
        assert_eq!(telas.de(PersonId(10), SessionId(7)), None);

        // E o outro lado, para que o teste não passe por recusar sempre: a
        // conexão vigente troca a própria tela e recebe de volta a que saiu.
        assert_eq!(
            comecar_a_tela_da_conexao_vigente(
                &presentes,
                None,
                &mut telas,
                VoiceRoomId(1),
                PersonId(10),
                SessionId(8),
                ScreenId(3),
            ),
            AberturaDeTela::Aberta {
                substituida: Some(ScreenId(2))
            }
        );
    }

    #[test]
    fn quem_troca_a_propria_tela_recebe_de_volta_a_que_saiu() {
        // A vaga de tela é o único estado do desmonte cuja sessão é sobrescrita
        // em vez de conferida — e sobrescrever calado deixa o `ScreenId` antigo
        // desenhado para sempre em quem assiste, porque o cliente funde
        // aditivamente. Devolvendo a tela trocada, quem chama anuncia o fim dela.
        let mut telas = Telas::default();

        assert_eq!(
            telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(7), ScreenId(1)),
            None,
            "a primeira transmissão não substituiu transmissão nenhuma e disse que sim"
        );
        assert_eq!(
            telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(8), ScreenId(2)),
            Some(ScreenId(1)),
            "a conexão nova tomou a vaga da velha em silêncio: o cabeçalho da \
             transmissão antiga fica na tela de quem assiste prometendo um fluxo \
             que já não tem de onde vir"
        );
        // E a vaga é uma só, da sessão nova.
        assert_eq!(telas.em(VoiceRoomId(1)).len(), 1);
        assert_eq!(
            telas.de(PersonId(10), SessionId(8)),
            Some((VoiceRoomId(1), ScreenId(2)))
        );
    }

    #[test]
    fn leaving_a_room_nobody_was_in_announces_nothing() {
        // The other half, and the one that keeps a departure from being sent
        // twice: `serve` calls this after every session, including the ones that
        // already left through `LeaveVoiceRoom` and said so.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(7), sentado(1, "marcela", SessionId(7)));
        assert!(
            occupancy.vacate_da_sessao(VoiceRoomId(7), PersonId(1), SessionId(7)),
            "havia o que desocupar e a saída disse que não"
        );
        assert!(
            !occupancy.vacate_da_sessao(VoiceRoomId(7), PersonId(1), SessionId(7)),
            "a segunda saída inventou uma despedida que já tinha sido dita"
        );

        assert!(
            occupancy.vacate_everywhere(PersonId(1)).is_empty(),
            "a person who had already left was announced as leaving again"
        );
    }

    #[test]
    fn walking_between_rooms_reports_the_room_that_was_left() {
        // What `EnterVoiceRoom` needs in order to tell the old room. Seating alone
        // clears the previous seat silently, and a silent clear is a person who
        // stays in the first voice room on every other client for ever.
        let mut occupancy = Occupancy::default();
        occupancy.seat(VoiceRoomId(1), occupant(1, "marcela"));

        assert_eq!(
            occupancy.vacate_everywhere(PersonId(1)),
            vec![VoiceRoomId(1)]
        );
        occupancy.seat(VoiceRoomId(2), occupant(1, "marcela"));

        assert_eq!(occupancy.in_voice_room(VoiceRoomId(1)).len(), 0);
        assert_eq!(occupancy.in_voice_room(VoiceRoomId(2)).len(), 1);
    }
    // ---- compartilhamento de tela ----

    #[test]
    fn o_registro_nao_limita_o_numero_de_transmissoes() {
        // **Quem limita é a medida, não este registro.**
        //
        // O número já foi 1 e já foi 2. Os dois estavam errados pela mesma razão:
        // a subida que uma transmissão a mais consome depende da casa de quem
        // hospeda e de quantas pessoas estão assistindo, e nenhuma constante
        // sabe disso.
        //
        // Quem recusa é `VoiceRoom::tela_abriu`, quando o teto por cópia não cabe
        // mais acima do piso — e ele recusa com `AlemDoQueOHospedeiroCarrega`,
        // que é uma frase que explica. Aqui só se guarda quem está transmitindo.
        let mut telas = Telas::default();
        for pessoa in 10_u32..20 {
            let _ = telas.comecar(
                VoiceRoomId(1),
                PersonId(u64::from(pessoa)),
                SessionId(u64::from(pessoa)),
                ScreenId(pessoa),
            );
        }
        assert_eq!(
            telas.em(VoiceRoomId(1)).len(),
            10,
            "o registro não é o lugar de dizer não"
        );

        // O que ele ainda recusa é a mesma pessoa ocupando duas vagas: uma
        // pessoa manda **uma** tela, e mandar duas dobraria a subida dela sem
        // que ninguém tivesse pedido a segunda.
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(99));
        assert_eq!(
            telas.em(VoiceRoomId(1)).len(),
            10,
            "trocar a própria não abre vaga nova"
        );
    }

    #[test]
    fn quem_ja_transmite_pedindo_de_novo_troca_a_propria_tela() {
        // Um cliente que reabriu o botão, ou um `StartScreenShare` depois de
        // reconectar. Devolver recusa para a própria pessoa seria dizer que ela
        // perdeu uma vaga para si mesma — e ocupar uma vaga nova gastaria a
        // segunda com a mesma pessoa, tirando-a de quem ainda não transmitiu.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(1));
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(2));

        assert_eq!(
            telas.em(VoiceRoomId(1)),
            vec![(PersonId(10), ScreenId(2))],
            "trocou a tela e continua ocupando uma vaga só"
        );
    }

    #[test]
    fn parar_a_tela_de_outra_pessoa_nao_para_nada() {
        // Sem esta conferência, um `StopScreenShare` de qualquer pessoa da sala
        // derruba a tela de quem está transmitindo — e o verbo não carrega sala
        // nem `ScreenId` de propósito, então não há nada além do registro para
        // separar as duas.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(1));
        let _ = telas.comecar(VoiceRoomId(2), PersonId(20), SessionId(20), ScreenId(2));

        assert_eq!(
            telas.parar(VoiceRoomId(1), PersonId(30), SessionId(30)),
            None
        );
        assert_eq!(telas.em(VoiceRoomId(1)).len(), 1, "ninguém saiu");

        assert_eq!(
            telas.parar(VoiceRoomId(1), PersonId(10), SessionId(10)),
            Some(ScreenId(1))
        );
        assert!(telas.em(VoiceRoomId(1)).is_empty());
        assert_eq!(
            telas.em(VoiceRoomId(2)),
            vec![(PersonId(20), ScreenId(2))],
            "parar uma não pode derrubar a de outra sala"
        );
    }

    #[test]
    fn a_tela_de_quem_sai_para_junto_com_ele_e_so_a_dele() {
        // O mesmo defeito que `Occupancy::vacate_everywhere_da_sessao` conserta para a
        // pessoa fantasma, com a diferença de que aqui a sala fica prometendo
        // imagem em movimento que não tem mais de onde vir: o fluxo morreu com a
        // conexão.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(1));
        let _ = telas.comecar(VoiceRoomId(2), PersonId(10), SessionId(10), ScreenId(3));
        let _ = telas.comecar(VoiceRoomId(3), PersonId(20), SessionId(20), ScreenId(2));

        let encerradas = telas.encerrar_de(PersonId(10), None);
        assert_eq!(encerradas.len(), 2, "as duas salas em que ela transmitia");
        assert!(encerradas.contains(&(VoiceRoomId(1), ScreenId(1))));
        assert!(encerradas.contains(&(VoiceRoomId(2), ScreenId(3))));

        assert!(telas.em(VoiceRoomId(1)).is_empty());
        assert!(telas.em(VoiceRoomId(2)).is_empty());
        assert_eq!(
            telas.em(VoiceRoomId(3)),
            vec![(PersonId(20), ScreenId(2))],
            "a de quem ficou não pode cair junto"
        );
        assert!(telas.encerrar_de(PersonId(10), None).is_empty());
    }

    #[test]
    fn a_sessao_velha_nao_apaga_a_tela_que_a_nova_abriu() {
        // A quarta das quatro operações do desmonte, e a que explica a metade
        // «não vejo esse amigo» do relato. Quem reconecta e volta a compartilhar
        // ocupa a mesma vaga com outra sessão; a conexão velha, ao morrer,
        // encerrava a transmissão nova e a sala ficava com a tela apagada sem
        // ninguém saber por quê.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(7), ScreenId(1));
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(8), ScreenId(2));

        assert!(
            telas
                .encerrar_de(PersonId(10), Some(SessionId(7)))
                .is_empty(),
            "a conexão velha encerrou a transmissão que a nova abriu"
        );
        assert_eq!(telas.em(VoiceRoomId(1)), vec![(PersonId(10), ScreenId(2))]);

        // E a sessão vigente continua podendo encerrar a dela.
        assert_eq!(
            telas.encerrar_de(PersonId(10), Some(SessionId(8))),
            vec![(VoiceRoomId(1), ScreenId(2))]
        );
    }

    #[test]
    fn uma_sala_destruida_leva_todas_as_transmissoes_dela() {
        // **Todas**, e o plural é o ponto: a sessão anuncia o fim de cada uma, e
        // avisar só a primeira deixaria as outras desenhadas para sempre na tela
        // de quem assiste. Hoje a sala guarda uma; a forma devolve lista para
        // que o dia em que guardar duas não passe por aqui sem ninguém notar.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(1));

        assert_eq!(telas.encerrar_voice_room(VoiceRoomId(1)), vec![ScreenId(1)]);
        assert!(telas.encerrar_voice_room(VoiceRoomId(1)).is_empty());
        assert!(telas.todas().is_empty());
    }

    #[test]
    fn o_encaminhamento_acha_a_tela_de_cada_pessoa() {
        // `de` é a pergunta que a tarefa dos fluxos faz, e ela vive fora do laço
        // da sessão: é a única fonte que sabe sala e tela ao mesmo tempo. Com
        // duas transmissões na sala, achar «a da sala» deixou de bastar.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(10), ScreenId(1));
        let _ = telas.comecar(VoiceRoomId(2), PersonId(20), SessionId(20), ScreenId(2));

        assert_eq!(
            telas.de(PersonId(10), SessionId(10)),
            Some((VoiceRoomId(1), ScreenId(1)))
        );
        assert_eq!(
            telas.de(PersonId(20), SessionId(20)),
            Some((VoiceRoomId(2), ScreenId(2)))
        );
        assert_eq!(telas.de(PersonId(30), SessionId(30)), None);
        assert_eq!(telas.todas().len(), 2);
    }

    #[test]
    fn a_sessao_velha_nao_para_nem_assina_a_tela_que_a_nova_abriu() {
        // As duas perguntas que sobraram chaveadas só por pessoa, e a mesma
        // queda silenciosa das outras: a conexão velha segue viva até o tempo
        // ocioso do transporte estourar, e nesse meio-tempo a nova já registrou
        // a transmissão.
        //
        // `parar` sem sessão: um `StopScreenShare` atrasado da conexão velha
        // derrubava a tela que a nova acabou de abrir — e quem transmite não
        // recebe aviso nenhum, então fica mandando quadros para uma sala que
        // já não os encaminha.
        //
        // `de` sem sessão: um fluxo aberto pela conexão velha era aceito como se
        // fosse o da nova, e a sala passava a receber duas fontes escrevendo o
        // mesmo `ScreenId`.
        let mut telas = Telas::default();
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(7), ScreenId(1));
        // A reconexão: mesma pessoa, outra conexão, tela nova. `comecar` troca a
        // tela da pessoa em vez de ocupar outra vaga.
        let _ = telas.comecar(VoiceRoomId(1), PersonId(10), SessionId(8), ScreenId(2));

        assert_eq!(
            telas.parar(VoiceRoomId(1), PersonId(10), SessionId(7)),
            None,
            "a conexão velha parou a transmissão da nova"
        );
        assert_eq!(
            telas.em(VoiceRoomId(1)),
            vec![(PersonId(10), ScreenId(2))],
            "a transmissão vigente saiu do registro"
        );

        assert_eq!(
            telas.de(PersonId(10), SessionId(7)),
            None,
            "um fluxo da conexão velha seria aceito como o da nova"
        );
        assert_eq!(
            telas.de(PersonId(10), SessionId(8)),
            Some((VoiceRoomId(1), ScreenId(2))),
            "a conexão vigente deixou de ser encontrada"
        );

        // E a conexão vigente continua podendo parar a própria tela.
        assert_eq!(
            telas.parar(VoiceRoomId(1), PersonId(10), SessionId(8)),
            Some(ScreenId(2))
        );
        assert!(telas.em(VoiceRoomId(1)).is_empty());
    }
}
