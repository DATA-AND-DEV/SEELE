//! What is true about the session right now.
//!
//! A fold over [`ServerMessage`]: which people are in which voice room, what they are
//! called, what state they announced, what has been said. Nothing here draws
//! anything or decides what a human should read.
//!
//! # Why this is in the core and not in the shells
//!
//! `specs/01-arquitetura.md` is blunt about the consequence of getting this
//! wrong: "Se uma funcionalidade precisa ser implementada duas vezes em duas
//! interfaces diferentes, ela está no lugar errado."
//!
//! The M4 terminal client kept this bookkeeping itself, and it worked. Then
//! `specs/06-clientes-gui.md` asked `seele-ffi` for `estado_atual() -> Snapshot`
//! — the same map from person to nickname, the same seats, the same "who is
//! speaking". Building that separately would have been the second
//! implementation, with the third waiting in M6.
//!
//! So it moved here. What is left in a shell is the part that genuinely differs
//! between a terminal and a window: how to flatten this into rows, how to
//! format a timestamp, how wide a name may be.
//!
//! # What a shell still owns
//!
//! Ordering for display, truncation, colour, and anything involving a clock or
//! a locale. This module has no opinion about what time it is.

// **`BTreeMap`, e não `HashMap`, em todo mapa por id do servidor.** No
// navegador (`wasm32-unknown-unknown`) o `RandomState` não tem de onde tirar
// aleatoriedade, e as chaves do hash são fixas: medido em 09/10/2026, o mesmo
// valor dá o mesmo hash em duas instâncias do módulo e no Chromium e no Safari
// (`spikes/snapshot-no-wasm/`). Estes mapas são indexados por ids que **o
// servidor escolhe**, e com chaves fixas um servidor hostil poderia mandar ids
// que colidem e deixar a aba quadrática. A árvore não tem hash para colidir, é
// a mesma nos dois alvos (um `Room` só), e a ordem dela não muda o retrato: a
// projeção ordena o que mostra.
use std::collections::BTreeMap;

use seele_proto::control::{ChannelInfo, Permission, PersonState, VoiceRoomInfo};
use seele_proto::ids::{
    ChannelId, ClientMessageId, MessageId, PersonId, ScreenId, SessionId, Ssrc, VoiceRoomId,
};
use seele_proto::signal::SignalBand;
use seele_proto::ServerMessage;

use crate::SessionInfo;

/// One person, as far as this client knows.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    /// Account identifier.
    pub id: PersonId,
    /// Display name.
    pub nickname: String,
    /// Their media source, for per-talker volume.
    pub ssrc: Option<Ssrc>,
    /// Microphone muted — mudo.
    pub muted: bool,
    /// Speakers muted — Isolamento total.
    pub total_isolation: bool,
    /// Transmitting right now.
    pub speaking: bool,
    /// Sync Ratio, 0 to 100.
    pub signal: u8,
}

impl Person {
    fn new(id: PersonId, nickname: String, ssrc: Option<Ssrc>) -> Self {
        Self {
            id,
            nickname,
            ssrc,
            muted: false,
            total_isolation: false,
            speaking: false,
            // Zero rather than a hopeful hundred: an unmeasured Sync Ratio that
            // reads as perfect is worse than one that reads as unknown, because
            // it looks like an answer.
            signal: 0,
        }
    }
}

/// One thing somebody said.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// Server-assigned identifier, ordered.
    pub id: MessageId,
    /// Which Channel it was said in.
    pub channel: ChannelId,
    /// Who said it.
    pub author: PersonId,
    /// Their name at the time it arrived.
    pub author_nickname: String,
    /// When the server accepted it, in **seconds** since the Unix epoch.
    ///
    /// The server's clock. Turning it into something a person reads — a local
    /// time, a locale, a relative "há 3 min" — is a shell's job, and this
    /// module has no opinion about what time it is.
    pub at_seconds: i64,
    /// The body.
    pub body: String,
    /// What it replies to.
    pub replies_to: Option<MessageId>,
    /// Whether this client sent it.
    pub own: bool,
    /// **O eco da chave com que esta máquina a mandou**, quando é própria: o
    /// `client_message_id` que o servidor devolve no `MessageReceived`, «so a
    /// client can match its own pending send».
    ///
    /// É o que deixa a tela trocar a pendente pela confirmada **no mesmo nó**.
    /// Sem ele, a gravada chegava como uma mensagem nova, e quem usa leitor de
    /// tela e lia a mensagem que acabou de mandar perdia a posição, a seleção e
    /// o REMOVER, em toda mensagem (o achado da revisão do R63 da F5).
    ///
    /// `None` na de outra pessoa, mesmo que o fio a traga: a chave de outra
    /// máquina não identifica nada aqui. O histórico relido do servidor traz a
    /// chave gravada (`FetchHistory` responde com o `client_message_id` de
    /// cada linha), então a própria antiga chega com ela também.
    pub client_message_id: Option<ClientMessageId>,
    /// Whether it has been edited since.
    pub edited: bool,
    /// Se o corpo chama **quem está logado** pelo apelido (`@apelido`), pela
    /// regra de [`crate::mencao::menciona`].
    ///
    /// Sempre `false` na própria mensagem: escrever o próprio nome não é ser
    /// chamado. Conferido quando a mensagem chega e de novo quando ela é
    /// editada, contra o apelido que esta sessão tinha **nessa hora** — trocar
    /// de apelido depois não reescreve o que já foi marcado.
    pub mentions_me: bool,
    /// The file hanging off it, if any. ADR 0027.
    ///
    /// **Still `Some` after the bytes are gone**, carrying
    /// `AttachmentState::Expired` with the name and the size the file had. That
    /// is the whole reason the server keeps the row after deleting the blob: a
    /// message that had a picture and now draws as an empty channel would leave
    /// nobody able to tell that there had ever been one.
    pub attachment: Option<seele_proto::control::AttachmentInfo>,
    /// **Num servidor cego** (ADR 0076): o corpo cifrado como chegou e se ele
    /// já abriu. Trancada, o `body` fica vazio («ainda sem a chave»); aberta,
    /// o `body` é o texto e o `attachment` leva o nome, o tipo e o tamanho de
    /// verdade. `None` numa mensagem comum. Ver [`crate::sala_cega`].
    pub cego: Option<crate::sala_cega::MensagemCega>,
}

/// Uma mensagem que **esta** máquina compôs e o servidor ainda não confirmou.
///
/// # Por que ela existe
///
/// Porque «enfileirado» não é «gravado», e a interface tratava os dois como a
/// mesma coisa. O compositor limpava o campo antes do `invoke`, a FFI confirmava
/// apenas o enfileiramento local, e a única notícia de que uma mensagem existia
/// era ela aparecer na lista. Uma queda entre o clique e o commit fazia o texto
/// desaparecer sem rastro — R05 da revisão da v15.
///
/// Guardada **fora** da lista de [`Message`] de propósito. Uma pendente não tem
/// id de servidor, e é o id de servidor que ordena a conversa; enfiá-la na mesma
/// lista obrigaria `Message::id` a virar `Option`, e aí toda comparação por id
/// no repositório passaria a ter um caso a mais que quase ninguém trataria.
/// Pendente é sempre a mais nova, então ela desenha depois — ver
/// [`Room::pendentes_do_canal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pendente {
    /// Em qual canal ela foi escrita.
    pub channel: ChannelId,
    /// A chave que esta máquina escolheu, e por onde a confirmação a encontra.
    pub client_message_id: ClientMessageId,
    /// O texto, preservado aqui e não no campo da janela.
    pub body: String,
    /// A mensagem a que ela responde, se responde a alguma.
    ///
    /// Guardada aqui pelo mesmo motivo do corpo: tentar de novo depois de uma
    /// queda tem de mandar **a mesma** mensagem, e uma resposta repetida sem
    /// isto chegaria solta, fora da conversa a que pertencia.
    pub replies_to: Option<MessageId>,
    /// Quando **esta** máquina a compôs, em segundos desde a época.
    ///
    /// O relógio local, e não o do servidor: o do servidor só existe depois de
    /// a mensagem ser aceita, que é justamente o que ainda não aconteceu.
    pub at_seconds: i64,
    /// Em que pé ela está.
    pub estado: EstadoDoEnvio,
}

/// Em que pé está uma mensagem que esta máquina escreveu.
///
/// Três estados e não dois: «enviando» e «falhou» são diferentes para quem
/// espera, e «falhou por falta de permissão» é diferente de «falhou porque o
/// disco não respondeu» — a primeira nunca passa se tentada de novo, e a segunda
/// provavelmente passa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoDoEnvio {
    /// Entregue ao enlace e ainda sem resposta.
    Enviando,
    /// O servidor recusou, e disse por quê.
    Falhou(seele_proto::control::MessageRefusal),
    /// O enlace caiu antes de qualquer resposta.
    ///
    /// Distinta de [`Self::Falhou`] porque o servidor não disse nada: pode ter
    /// gravado e a confirmação ter se perdido. Tentar de novo é seguro — a chave
    /// de idempotência é a mesma — e é por isso que ela é uma variante e não um
    /// `Falhou(StorageFailed)` inventado.
    SemResposta,
}

/// Something the interface should surface, already carrying its severity.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    /// How loud.
    pub severity: seele_proto::control::AlertSeverity,
    /// What about. Enumerated, so each shell writes its own sentence.
    pub reason: seele_proto::control::AlertReason,
    /// The operator's own words, when they have any.
    pub operator_text: Option<String>,
}

/// What became of a file this client was moving.
///
/// Its own kind rather than a [`Notice`]: an `AlertReason` is about the session
/// and a shell draws it in the alert band, while these two are about **one
/// message** and belong beside that message. ADR 0027 also wants the sentence
/// for a fallen transfer to say that retrying starts from zero, which is a
/// thing no alert has ever had to say.
// **Deixou de ser `Copy`** quando o volume entrou: o token é um `String`, e um
// token de tamanho fixo seria o servidor decidindo o formato de um nome que
// nasce dentro do MOD. O que se perde é uma cópia implícita; o que se ganha é
// não ter mais um teto arbitrário no meio do caminho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferNotice {
    /// A file this client was sending was not taken, and nothing was published.
    Refused {
        /// Which of this client's messages it was.
        client_message_id: seele_proto::ids::ClientMessageId,
        /// Why. Enumerated, so the shell writes a different sentence for a file
        /// that will never fit and one that would fit in a minute.
        reason: seele_proto::control::AttachmentRefusal,
    },
    /// A file this client asked for is not coming.
    Unavailable {
        /// Which attachment.
        attachment: seele_proto::ids::AttachmentId,
        /// Why. The expected reason is `Expired`.
        reason: seele_proto::control::AttachmentRefusal,
    },
    /// Bytes this client was sending into a MOD's volume were not taken.
    ///
    /// ADR 0048. Here and not in a list of its own for the reason the variants
    /// above share: what a screen does with all three is the same — it stops a
    /// progress bar and writes a sentence. A second list would be a second
    /// place to forget to drain.
    VolumeRecusado {
        /// The authorisation the refused stream tried to use. A window may have
        /// more than one in the air, and a refusal without a name is a refusal
        /// the screen cannot place.
        token: String,
        /// Why, from a closed list.
        motivo: seele_proto::volume::VolumeRefusal,
    },
}

/// The average Sync Ratio of a voice room, already banded.
///
/// The comp (`comp v2`) draws this as **MÉDIA DO VOICE_ROOM**, a
/// number in the band's colour with the sample size beside it, and computes
/// both in the shell. Here it is computed once, in the core, for the same
/// reason `seele_ffi::types` gives for carrying a band beside every person's
/// number: a threshold known by two shells is a threshold two shells disagree
/// about the day one of them is updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceRoomSync {
    /// The mean of the seated people' ratios, 0 to 100.
    ///
    /// Rounded to the nearest point, ties up. The comp prints `82.4`, but the
    /// datum is a `u8` at every point it exists — on the wire, in
    /// [`Person::signal`], in the smoothing — so a decimal here would be
    /// precision invented at the last step. `82` is what is known.
    pub ratio: u8,
    /// Which band that mean falls into.
    pub band: SignalBand,
    /// How many people it is the mean of — the comp's `5 PLUGS`.
    ///
    /// Carried so a shell can say what the number is an average *of* without
    /// counting the roster a second time and getting a different answer.
    pub people: usize,
}

/// Why the session ended, if it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    /// Enumerated reason.
    pub reason: seele_proto::control::DisconnectReason,
}

/// Uma recusa de perfil, como o servidor a mandou (`PerfilRecusado`): o motivo
/// e, quando é `Campos`, qual campo e por quê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecusaDoPerfil {
    /// O motivo.
    pub motivo: seele_proto::perfil::RecusaDePerfil,
    /// Um erro por campo; vazio nos outros motivos.
    pub campos: Vec<seele_proto::perfil::ErroDeCampo>,
}

/// **O desfecho de um pedido de conjunto de MODs** (protocolo 19): o que o
/// servidor respondeu ao `DefinirConjuntoDeMods` do dono. Vai à casca como
/// evento, na ordem em que chegou, **antes** da queda `ModsMudaram` que segue
/// um sucesso: é por ele que o app grava o sim do dono antes de voltar.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum DesfechoDoConjunto {
    /// O conjunto passou a valer, com esta identidade.
    Definido {
        /// A identidade do conjunto de agora.
        identidade: String,
    },
    /// Nada mudou, e por quê.
    Recusado {
        /// O motivo.
        motivo: seele_proto::conjunto_de_mods::RecusaDoConjunto,
        /// O MOD da recusa, ou vazio.
        mod_id: String,
        /// A identidade de agora (na recusa `ConjuntoMudou`), ou vazia.
        atual: String,
    },
}

/// O teto que o servidor pôs na tela (`ServerMessage::TetoDaTela`): até que
/// altura e quantos quadros, e até quando. Vai à casca no retrato
/// (`teto_da_tela`), que diz a frase do uso justo e limita a escolha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct TetoDaTela {
    /// A altura máxima, em pixels (720 no uso justo).
    pub altura: u16,
    /// Os quadros por segundo no máximo (30 no uso justo).
    pub quadros: u8,
    /// Quando o teto sai, em segundos UNIX: o 1º dia do mês seguinte.
    pub ate: u64,
}

/// **A chamada desta conta está noutro aparelho** (protocolo 20, um lugar na
/// chamada): em que sala, e como o servidor chama aquele aparelho. Vai à
/// casca no retrato (`chamada_noutro_aparelho`), que pergunta antes de entrar
/// por este: «Você está na chamada em outro aparelho (app no Mac). Entrar
/// aqui tira o outro da chamada.»
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChamadaNoutroAparelho {
    /// A sala em que a conta está pelo outro aparelho.
    pub voice_room: VoiceRoomId,
    /// «app no Mac», «navegador»… Vazio quando o servidor não sabe.
    pub aparelho: String,
}

/// **A pessoa está fora de uma sala por algo que não fez**: qual sala, e por
/// quê. Vai à casca no retrato (`fora_da_chamada`), que diz o que houve e
/// oferece a entrada; o microfone só abre se ela aceitar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct ForaDaChamada {
    /// A sala da oferta.
    pub voice_room: VoiceRoomId,
    /// O que houve.
    pub motivo: MotivoDeFora,
    /// Um número por vez que aconteceu: é o que separa um pedido novo da
    /// moderação do que a pessoa já dispensou, mesmo sendo para a mesma sala.
    pub vez: u32,
}

/// O motivo de uma [`ForaDaChamada`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum MotivoDeFora {
    /// A moderação quis levar a pessoa para a sala, e ela não estava em
    /// nenhuma.
    Moderacao,
    /// O computador dormiu com ela na sala.
    Dormiu,
}

/// Everything this client knows about the server it is attached to.
#[derive(Debug, Default, Clone)]
pub struct Room {
    /// Apresentação completa indexada pela identidade, distinta do alias de mídia.
    pub identidades_apresentadas: BTreeMap<u64, (String, String)>,
    /// **Qual servidor é este**, e não por onde se chegou a ele.
    ///
    /// Plano de isolamento de 18/09, P1. Endereço e impressão digital, juntos,
    /// não distinguem dois servidores lógicos: o endereço muda a cada rota, e
    /// `uma_chave_por_maquina` faz bancos diferentes herdarem a mesma chave
    /// TLS do legado.
    ///
    /// Vazia quando o outro lado não a mandou — um servidor de antes desta
    /// versão, ou um cujo banco não respondeu no aperto de mão. Vazia quer
    /// dizer «não sei», e quem a lê tem de tratar assim em vez de comparar
    /// duas ausências e concluir que são o mesmo servidor.
    pub instancia: String,
    /// Which person this connection is.
    pub me: Option<PersonId>,
    /// The media source the server assigned — gap G1.
    pub ssrc: Option<Ssrc>,
    /// O número da sessão desta conexão.
    ///
    /// Com o `ssrc`, é o que diz se a volta foi um resgate de assento ou um
    /// servidor que subiu de novo: ver [`crate::assento::assento_resgatado`].
    sessao: Option<SessionId>,
    /// What the server is called.
    pub server: String,
    /// The picture the server chose for itself, if it chose one.
    ///
    /// PNG bytes, already bounded by `seele_proto::control` on the way in —
    /// a real PNG, at most `MAX_SERVER_ICON_SIDE` a side, at most
    /// `MAX_SERVER_ICON_LEN` bytes. Nothing here decodes them: a shell draws
    /// them, and the terminal one has nowhere to draw them at all, which is
    /// why this is bytes and not a decoded image.
    ///
    /// `None` is the ordinary state and is what every server that exists today
    /// is in. It is also what a handshake resets this to — see
    /// [`Room::adopt`].
    pub icon: Option<Vec<u8>>,
    /// **O banner do servidor** (protocolo 18, SEELE 2.0.2): a referência da
    /// imagem em `perfis/` do servidor (hash, tipo, tamanho), nunca os bytes.
    /// A casca pede os bytes pelo hash, pelo fluxo de imagem, e os guarda.
    /// `None` num servidor sem banner e em todo servidor que fala só até o 17;
    /// zerado a cada aperto de mão, como o ícone.
    pub banner: Option<seele_proto::perfil::ImagemDoPerfil>,
    /// **O ícone animado do servidor** (protocolo 18, SEELE 2.0.2): a
    /// referência da versão inteira do ícone (um GIF que se mexe), ao lado do
    /// [`Self::icon`] PNG, que continua sendo o ícone. A casca pede os bytes
    /// pelo hash, como os do banner. `None` sem versão animada e em todo
    /// servidor 17; zerado a cada aperto de mão, como o ícone.
    pub icone_animado: Option<seele_proto::perfil::ImagemDoPerfil>,
    /// **Se a aparência deste servidor é pública** (protocolo 20, ADR 0080):
    /// se ele mostra o nome e as imagens a quem ainda não entrou. Só quem
    /// administra recebe; `None` para os outros, e em todo servidor 19 ou
    /// anterior. Zerado a cada aperto de mão, como o banner.
    pub aparencia_publica: Option<bool>,

    /// A imagem de perfil de cada pessoa que tem uma.
    ///
    /// Um mapa por conta, e não um campo de [`Person`], porque `Person` é
    /// reconstruído a cada `PersonJoined`: quem sai de uma sala e entra noutra
    /// vira uma linha nova, e a imagem sobreviveria por acidente ou se perderia,
    /// conforme a ordem dos quadros.
    ///
    /// Quem não tem imagem não aparece aqui — ausência é a resposta, e não um
    /// `None` guardado.
    pub person_icons: BTreeMap<PersonId, Vec<u8>>,
    /// Voice channels visible to this person.
    pub voice_rooms: Vec<VoiceRoomInfo>,
    /// Text channels visible to this person.
    pub channels: Vec<ChannelInfo>,
    /// What this person may do, as PERMISSIONS resolved it.
    ///
    /// Here so a shell can ask "should this control exist at all" without
    /// re-deriving `specs/04-servidor-seele.md`'s "negadas vencem concedidas"
    /// for itself. **Convenience, never enforcement**: the server checks again.
    pub permissions: Vec<Permission>,
    /// The voice room this person's connection is in.
    ///
    /// **Especulativo**: o assento muda no instante em que a entrada é pedida,
    /// antes de o servidor decidir. O que o servidor já confirmou é
    /// [`Self::sala_confirmada`].
    pub current_voice_room: Option<VoiceRoomId>,
    /// As entradas pedidas que o servidor ainda não decidiu. Ver
    /// [`crate::assento`]: é por elas que uma recusa desfaz só o pedido no ar,
    /// e não tira da sala quem o servidor manteve sentado.
    entradas: crate::assento::EntradasPendentes,
    /// The Channel being read.
    pub current_channel: Option<ChannelId>,
    /// Everybody this client has heard of, by id.
    pub people: BTreeMap<PersonId, Person>,
    /// Who is seated in which voice room, in arrival order.
    pub seats: BTreeMap<VoiceRoomId, Vec<PersonId>>,
    /// Quem está conectado neste servidor, esteja ou não numa sala.
    ///
    /// # Por que não dá para deduzir de [`Self::seats`]
    ///
    /// Porque sentar-se numa sala é uma coisa e estar aqui é outra, e por muito
    /// tempo só a primeira tinha mensagem. `PersonJoined` carrega uma sala de voz, então
    /// quem entrava no servidor e ficava fora das salas era invisível para todo
    /// mundo — a lista de pessoas mostrava quem estava sentado e se chamava
    /// «pessoas». Agora `PersonPresent` e `PersonGone` dizem a outra metade.
    ///
    /// Em ordem de chegada, como os assentos, e sem repetição: a mesma pessoa
    /// anunciada duas vezes é uma linha, porque a varredura de abertura e a
    /// difusão podem se sobrepor por um instante.
    pub presentes: Vec<PersonId>,
    /// **Por qual ponte cada presente entrou** (protocolo 14, ADR 0074): o
    /// nome do amigo, de quem entrou pela ponte de um. Chega na
    /// `ServerMessage::PelaPonte`, sai com ela em `None` e na `PersonGone`.
    pub pontes: BTreeMap<PersonId, String>,
    /// Os membros deste servidor, inteiros: a última lista de `Membros` que
    /// chegou até o `fim`, com os `MembroNovo` e sem os `MembroBanido` de
    /// depois. O FORA DO AR é ela menos quem está em [`Self::presentes`] (ver
    /// [`Self::fora_do_ar`]).
    ///
    /// **Fora do `Snapshot`, de propósito** (P6, decisão da orquestradora): o
    /// `Snapshot` inteiro ainda vai a todo MOD da API 5 para baixo, e a lista de
    /// membros do servidor não é dele. A ponte a entrega por um acessor
    /// próprio, como entrega as mensagens.
    pub membros: BTreeMap<PersonId, String>,
    /// As partes de um `Membros` que ainda não chegou ao `fim`.
    membros_chegando: Option<BTreeMap<PersonId, String>>,
    /// What has been said, **por canal**, oldest first within each.
    ///
    /// # Por que um mapa, e não uma lista
    ///
    /// Porque era uma lista, e a lista misturava conversas. O core limpava-a ao
    /// trocar de canal e acrescentava **qualquer** `MessageReceived` a ela; o
    /// servidor acumula as assinaturas, então uma mensagem nova do canal que
    /// ficou para trás entrava na lista que a janela desenha sob o título do
    /// canal aberto. Reproduzido: visitante abre o canal 1, abre o canal 2,
    /// recebe texto do canal 1 e o lê como se fosse do 2. R02 da revisão da v15.
    ///
    /// «Uma assinatura ativa só, fechando a anterior» também resolveria o
    /// sintoma, e foi recusado: não lidas por canal e notificações precisam do
    /// que chega nos canais que não estão abertos, e aquela escolha jogaria isso
    /// fora para sempre.
    ///
    /// Ausência é lista vazia, e é o certo: um canal de que nunca se pediu
    /// histórico não é um canal sem mensagens, é um canal sobre o qual não se
    /// sabe nada — e as duas coisas desenham igual, nada.
    pub mensagens: BTreeMap<ChannelId, Vec<Message>>,
    /// Até qual mensagem cada canal foi lido.
    ///
    /// Só desta sessão, e de propósito: uma marca persistida é um arquivo a mais
    /// com um ciclo de vida próprio, e a jornada de não lidas ainda não foi
    /// desenhada. O que existe aqui é o suficiente para a projeção por canal
    /// responder «quantas chegaram enquanto eu estava noutro canal», que é a
    /// pergunta que o R02 deixa possível pela primeira vez.
    pub lidas_ate: BTreeMap<ChannelId, MessageId>,
    /// Os canais cuja página mais nova do histórico foi pedida e cuja cerca
    /// ainda não voltou. Ver [`Self::esperar_historico`].
    historico_no_ar: std::collections::BTreeSet<ChannelId>,
    /// **Os banimentos que valem**, como o servidor os listou da última vez
    /// que esta sessão pediu (`ListBans` ou `UnbanPerson`, protocolo 13).
    ///
    /// Vazia até alguém pedir, e para quem não pode banir: o servidor só
    /// manda a lista a quem pediu. **Não se atualiza sozinha** quando outra
    /// pessoa bane; quem abre a tela de banidos pede de novo. Sai daqui quem
    /// volta a ser membro (`MembroNovo`).
    pub banidos: Vec<seele_proto::control::Banido>,
    /// As partes de uma lista de banidos que ainda não fechou.
    banidos_chegando: Option<Vec<seele_proto::control::Banido>>,
    /// O que **esta** máquina escreveu e o servidor ainda não confirmou.
    ///
    /// Uma lista só, e não um mapa por canal: são poucas — o que cabe entre um
    /// clique e uma resposta —, e quem desenha filtra por canal. Ver
    /// [`Pendente`] e [`Room::pendentes_do_canal`].
    pub pendentes: Vec<Pendente>,
    /// Connection quality as the server reports it.
    pub telemetry: Option<seele_proto::control::Telemetry>,
    /// Quanto da **nossa** voz não está chegando ao servidor, se ele já disse.
    ///
    /// `None` até a primeira medida, e num servidor v1 para sempre — a variante
    /// que carrega isto nasceu na v2 do protocolo (ADR 0036). Distinto de
    /// `Some(0.0)`, que é o servidor afirmando que nada se perdeu.
    ///
    /// **Não é o `loss_fraction` do [`Room::telemetry`]**, e a diferença é a
    /// razão de haver dois campos: aquele mede a direção servidor→cliente e é
    /// cumulativo desde o início da conexão; este mede a subida desta conexão
    /// numa janela que desliza. Confundi-los faria a interface acusar a rede
    /// errada.
    pub perda_de_subida: Option<f32>,
    /// The last thing worth surfacing.
    pub notice: Option<Notice>,
    /// What became of the files this client has been moving, oldest first.
    ///
    /// A queue rather than one slot, unlike [`Self::notice`]: two transfers can
    /// be in the air at once, and the second one failing must not erase the
    /// reason the first one did. A shell drains it.
    pub transfers: Vec<TransferNotice>,
    /// As transmissões em curso, pela [`ScreenId`] de cada uma.
    ///
    /// **Pela tela e não pela sala**, desde que uma sala passou a caber mais de
    /// uma: a chave que todo evento carrega é a da transmissão, e indexar pela
    /// sala obrigaria a procurar qual das dela é a do evento.
    ///
    /// Um mapa e não um campo em [`VoiceRoomInfo`] porque o servidor **não** pôs
    /// a transmissão lá — ele reenvia `ScreenShareStarted` a quem entra numa
    /// sala que já tem uma —, e um campo que só o reenvio preenche seria um
    /// campo mentindo no aperto de mão.
    pub telas: BTreeMap<ScreenId, Tela>,
    /// A subida que o servidor mediu da própria máquina, em bits por segundo.
    ///
    /// A primeira linha do teto do §5.1 — `caminho de quem HOSPEDA × 60% ÷ N` —
    /// e a única perna que quem compartilha **não** consegue ver: os bytes saem
    /// da máquina de quem hospeda e não da dele.
    ///
    /// `None` é «não medi», e o `HostUplink` diz isso com um zero. Traduzir o
    /// zero para `None` aqui, na entrada, é a única maneira de o resto do
    /// produto não ter de lembrar do sentinela: um zero que escapasse daqui
    /// viraria um teto de zero bits por segundo, que é o
    /// `seele_core::tela::MotivoDeParada::AbaixoDoPiso` — o compartilhamento
    /// parando **porque o servidor não mediu**, que é o oposto do que a
    /// ausência quer dizer.
    pub caminho_de_quem_hospeda_bps: Option<u32>,
    /// **O teto da tela deste servidor** (`ServerMessage::TetoDaTela`,
    /// protocolo 18): o uso justo de tráfego de um servidor na VPS do SEELE.
    /// `None` é livre, e é o que um servidor 17 nunca muda.
    pub teto_da_tela: Option<TetoDaTela>,
    /// **A chamada desta conta, quando está noutro aparelho** (protocolo 20):
    /// a mesma chave conectada por outro aparelho e sentada numa sala. `None`
    /// quando ela não está em chamada nenhuma, quando a chamada é por este
    /// aparelho, ou diante de um servidor 19, que não conta.
    pub chamada_noutro_aparelho: Option<ChamadaNoutroAparelho>,
    /// **Este aparelho foi tirado da chamada** porque a mesma conta entrou
    /// nela por outro (protocolo 20): a sala de onde ele saiu, para a casca
    /// dizer «Você entrou na chamada em outro aparelho.» com «Voltar para
    /// cá». Sai quando este aparelho entra numa sala, quando a casca dispensa
    /// o aviso ([`Self::dispensar_a_chamada_tirada`]) e na reconexão.
    pub chamada_tirada: Option<VoiceRoomId>,
    /// **Fora de uma sala por algo que a pessoa não fez**, para a casca dizer
    /// e oferecer a entrada. Sai quando este aparelho entra numa sala, e quando
    /// a sala some.
    pub fora_da_chamada: Option<ForaDaChamada>,
    /// Quantas vezes [`Self::fora_da_chamada`] foi escrito.
    vezes_de_fora: u32,
    /// O último pedido de quadro-chave recebido, para quem está compartilhando.
    ///
    /// Uma vaga só, e não uma fila: §3.3 conta o que um quadro-chave custa —
    /// 65 KiB em 1080p, 446 ms do orçamento inteiro —, e três pessoas pedindo
    /// no mesmo segundo querem **um** quadro-chave, não três. Quem lê, limpa.
    pub chave_pedida: Option<ChavePedida>,
    /// Set once the session is over.
    pub ended: Option<Ended>,
    /// **O tema do servidor**, o que o último `TemaMudou` disse (a API 6 de
    /// MODs, rascunho §9; tarefa 17d da F3): o MOD que o declarou e o JSON dos
    /// valores, opaco aqui — quem os confere e aplica é a casca, antes de
    /// desenhar a sessão. `None` é sem tema.
    pub tema: Option<seele_proto::control::TemaDoServidor>,
    /// **Os cargos deste servidor, como esta sessão os conhece** (ADR 0064):
    /// o último `QuadroDeCargos`, o último `SuasPermissoes` e a última recusa.
    /// Por `Room`, e o `Room` é de uma sessão só — o isolamento é este.
    pub cargos: crate::cargos::CargosDaSessao,

    /// **O perfil público de cada pessoa que tem um** (SEELE 0.19, protocolo
    /// 12): o último `PerfilMudou`, ou a lista de `Perfis` fechada na `ultima`.
    ///
    /// Fora do `Snapshot`, como [`Self::membros`]: são até 1,8 KB por pessoa, e
    /// a casca os lê por [`crate::state::Room::perfis_em_ordem`] quando a
    /// [`Self::perfis_marca`] anda — nunca a cada tique. Quem não tem perfil não
    /// aparece (ausência é a resposta). Um servidor 0.18 nunca manda nada, e o
    /// mapa fica vazio para sempre: a casca cai para o apelido e o ícone.
    pub perfis: BTreeMap<PersonId, seele_proto::perfil::PerfilPublico>,
    /// As partes de um `Perfis` que ainda não chegaram à `ultima`. Só então o
    /// mapa de cima é trocado, como `Membros`: uma lista pela metade não apaga
    /// o perfil de quem ainda não chegou.
    perfis_chegando: Option<BTreeMap<PersonId, seele_proto::perfil::PerfilPublico>>,
    /// **O selo do perfil de cada membro que publicou um** (protocolo 18,
    /// `ServerMessage::SeloDoMembro`): o transporte como veio, **sem
    /// conferir**. Quem confere é quem desenha
    /// ([`crate::perfil::selos_na_tela`]), com a chave do serviço e o relógio
    /// de agora: um selo que venceu enquanto a sala estava aberta some no
    /// próximo desenho, sem precisar de mensagem. Muda a
    /// [`Self::perfis_marca`], como um perfil.
    pub selos: BTreeMap<PersonId, String>,
    /// **A marca dos perfis**: sobe a cada `Perfis` fechado, `PerfilMudou` e
    /// reabertura que apagou algum. O mesmo acordo do `cargos_revision`: a
    /// casca guarda a última que desenhou e relê os perfis quando ela anda. Da
    /// sala e não contada por quem dobra, para o desktop e o navegador a
    /// calcularem pela mesma conta.
    pub perfis_marca: u64,
    /// As imagens do **próprio** perfil que a migração não conseguiu trazer
    /// (`PendenciaDoPerfil`). Vazia é o normal. Sai sozinha quando o servidor
    /// confirma uma imagem nova desse lado (`PerfilMudou` desta pessoa).
    pub pendencia_do_perfil: Vec<seele_proto::perfil::LadoDoPerfil>,
    /// As recusas de perfil que o servidor mandou e a casca ainda não ouviu,
    /// da mais antiga à mais nova. Uma fila e não um campo, pelo motivo de
    /// [`Self::transfers`]: duas recusas no ar não se apagam.
    pub recusas_de_perfil: Vec<RecusaDoPerfil>,
    /// Os desfechos de pedido de conjunto de MODs (protocolo 19) que a casca
    /// ainda não ouviu, do mais antigo ao mais novo.
    pub desfechos_do_conjunto: Vec<DesfechoDoConjunto>,
    /// **O servidor cego** (ADR 0076): se ele é cego, o espelho do chaveiro e,
    /// com a feature `cego`, o próprio chaveiro. Ver [`crate::sala_cega`].
    pub cego: crate::sala_cega::SalaCega,
}

/// Uma transmissão de tela acontecendo numa sala de voz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tela {
    /// Quantas pessoas estão recebendo esta transmissão, quem compartilha
    /// excluído.
    ///
    /// **É o N do §5.1, e é o que o servidor sobe.** O servidor encaminha os
    /// quadros, então o que a máquina dele levanta é `N × teto` — e a correção
    /// que aquela seção torna obrigatória divide a subida de quem hospeda por
    /// este número. Sem ele quem compartilha aplica um `min(...)` com uma perna
    /// que inventou, que é o defeito mais caro do §5.1.
    ///
    /// Zero até o `ScreenViewers` chegar, e não um: o um de
    /// `seele_core::tela::TetoDeVideo` é o piso da **divisão**, escolhido lá para
    /// que a entrada da primeira pessoa não dê um salto no teto. Repeti-lo aqui
    /// faria a interface escrever «1 pessoa assistindo» antes de haver uma.
    pub espectadores: u32,
    /// Em que sala ela está acontecendo.
    ///
    /// Guardada dentro e não como chave do mapa: a interface pergunta «o que
    /// está sendo transmitido na minha sala», e a resposta é um filtro sobre
    /// este campo.
    pub voice_room: VoiceRoomId,
    /// Quem está compartilhando.
    pub person: PersonId,
    /// Como a transmissão se chama.
    ///
    /// Atribuído pelo servidor, como o `ssrc`, e **diferente** dele: a tabela de
    /// `ssrc` → pessoa é sobre quem fala, e uma tela não é um falante.
    pub screen: ScreenId,
}

/// Alguém que está assistindo não tem de que predizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChavePedida {
    /// Qual transmissão.
    pub screen: ScreenId,
    /// Quem pediu.
    ///
    /// Carregado porque quem compartilha pode segurar um fluxo por espectador,
    /// e porque é a única maneira de distinguir uma pessoa pedindo duas vezes
    /// por segundo de a sala inteira perdendo quadros.
    pub person: PersonId,
}

/// What changed, so a shell can redraw only what it must.
///
/// Returned rather than inferred: a shell that has to diff two snapshots to
/// find out a message arrived is a shell doing the core's work again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changed {
    /// Somebody joined, left, or changed state.
    pub roster: bool,
    /// O FORA DO AR pode ter mudado: a lista de membros, um apelido de membro,
    /// ou quem está conectado. **Separado do `roster`**, que sobe a cada
    /// `PersonState` (um por pessoa por segundo, pendência 63): é por este que a
    /// janela sabe quando reler [`Room::fora_do_ar`], e não a cada tique.
    pub membros: bool,
    /// A message arrived, changed, or went away.
    pub messages: bool,
    /// voice_rooms or Channels changed.
    pub channels: bool,
    /// The server renamed itself, or changed its picture.
    ///
    /// Its own flag and not folded into [`Self::channels`]: what moves is the
    /// header and the badge, not the room lists, and a shell that redrew every
    /// channel because the server was renamed would be redrawing the one part
    /// of the screen that did not change.
    pub server: bool,
    /// New measurements.
    pub telemetry: bool,
    /// A notice was raised.
    pub notice: bool,
    /// A transfer was refused, or a file asked for is not coming.
    pub transfers: bool,
    /// Uma transmissão de tela começou, acabou, ou pediram quadro-chave.
    ///
    /// Bandeira própria e não dobrada em [`Self::roster`]: o que se mexe é o
    /// painel da tela, e uma casca que redesenhasse a lista de pessoas inteira
    /// a cada pedido de quadro-chave estaria redesenhando justamente a parte
    /// que não mudou.
    pub telas: bool,
    /// Os cargos desta sessão mudaram: um `QuadroDeCargos`, um `SuasPermissoes`
    /// ou um `CargoRecusado` (ADR 0064). Bandeira própria, e não o `server`: o
    /// que se redesenha é a camada de cargos, e não o cabeçalho.
    pub cargos: bool,
    /// Os perfis mudaram: um `Perfis` fechado, um `PerfilMudou` ou uma
    /// `PendenciaDoPerfil` (protocolo 12). Bandeira própria: o que se redesenha
    /// são as superfícies de perfil, e não a lista de pessoas.
    pub perfis: bool,
    /// Chegou uma `PerfilRecusado`; a recusa espera em
    /// [`Room::recusas_de_perfil`].
    pub recusa_de_perfil: bool,
    /// Chegou um desfecho de pedido de conjunto de MODs (protocolo 19); ele
    /// espera em [`Room::desfechos_do_conjunto`].
    pub conjunto_de_mods: bool,
    /// A lista de banidos chegou inteira ([`Room::banidos`], protocolo 13), ou
    /// alguém saiu dela porque voltou a ser membro.
    pub banidos: bool,
    /// The session ended.
    pub ended: bool,
}

impl Changed {
    /// Whether anything at all changed.
    #[must_use]
    pub fn any(self) -> bool {
        self.roster
            || self.messages
            || self.channels
            || self.server
            || self.telemetry
            || self.notice
            || self.transfers
            || self.telas
            || self.cargos
            || self.perfis
            || self.recusa_de_perfil
            || self.conjunto_de_mods
            || self.banidos
            || self.ended
    }
}

impl Room {
    /// A room that has not heard anything yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// O FORA DO AR: os membros deste servidor que não estão conectados agora,
    /// por apelido. Nem quem abriu esta sessão, nem quem está em
    /// [`Self::presentes`]. Só id e apelido: sem papel e sem horário (P6).
    #[must_use]
    pub fn fora_do_ar(&self) -> Vec<(PersonId, String)> {
        let mut fora: Vec<(PersonId, String)> = self
            .membros
            .iter()
            .filter(|(id, _)| Some(**id) != self.me && !self.presentes.contains(id))
            .map(|(id, apelido)| (*id, apelido.clone()))
            .collect();
        fora.sort_by(|(um_id, um), (outro_id, outro)| {
            um.to_lowercase()
                .cmp(&outro.to_lowercase())
                .then(um_id.cmp(outro_id))
        });
        fora
    }

    /// Os perfis que esta sessão conhece, por pessoa, em ordem de id. Cópia: é
    /// o que a casca lê quando a [`Self::perfis_marca`] anda.
    #[must_use]
    pub fn perfis_em_ordem(&self) -> Vec<seele_proto::perfil::PerfilPublico> {
        self.perfis.values().cloned().collect()
    }

    /// Seeds from what the handshake already established.
    ///
    /// The handshake consumes the `Session` message while establishing PADRÃO:
    /// AZUL, so no shell ever sees it go by. Without this a client that
    /// connected perfectly shows an empty server — which looks exactly like a
    /// server with no voice_rooms.
    ///
    /// `nickname` is what this client asked to be called. It has to be passed
    /// in because the server announces arrivals to everybody *else*: nothing on
    /// the wire ever tells this client who it is.
    pub fn adopt(&mut self, info: &SessionInfo, nickname: &str) {
        self.reabrir(
            info.person,
            (info.ssrc, info.id),
            info.server.clone(),
            info.voice_rooms.clone(),
            info.channels.clone(),
            info.permissions.clone(),
        );
        self.people.insert(
            info.person,
            Person::new(info.person, nickname.to_owned(), Some(info.ssrc)),
        );
    }

    /// O que `adopt` e o braço `ServerMessage::Session` de [`Self::apply`] têm
    /// em comum, numa implementação só.
    ///
    /// As duas eram cópias que já haviam divergido: `adopt` limpava
    /// `person_icons`, `telas`, `caminho_de_quem_hospeda_bps` e
    /// `perda_de_subida`; o braço de `apply` não limpava nenhum dos quatro.
    /// Como a casca roda `adopt` e a conformidade roda `apply`, um teste verde
    /// em `apply(Session)` não dizia nada sobre o que a casca faz na
    /// reconexão — exatamente o padrão que o CLAUDE.md chama de duas cópias da
    /// mesma contabilidade divergindo.
    ///
    /// **`seats`, `presentes` e `current_voice_room` também são limpos aqui —
    /// e não eram, nas duas cópias.** A fotografia de reabertura que o
    /// servidor manda logo depois (`PersonPresent` e `PersonJoined`, uma vez
    /// para cada sala) é puramente aditiva: ela diz quem está sentado agora,
    /// mas não remove ninguém. Sem esta limpeza, quem saiu da sala — ou do
    /// servidor — enquanto esta conexão estava fora do ar continua sentado
    /// para sempre: um participante fantasma, visível e mudo, que o áudio do
    /// servidor já trata como `not_a_member` mas que a tela nunca tira do
    /// roster.
    ///
    /// **Menos o da própria pessoa, quando o servidor o devolveu.** O mesmo
    /// `ssrc` numa sessão de número maior prova que o servidor resgatou o
    /// assento de quem caiu ([`crate::assento::assento_resgatado`]); ele a senta de novo sem
    /// avisar a ela, e a fotografia que segue pula a própria pessoa. Esquecido
    /// aqui, o assento se perdia na própria tela — e com ele o áudio, que o
    /// segue —, e a entrada que o motor refaz numa sala com senha, sem a senha,
    /// era recusada e não tinha para onde voltar.
    fn reabrir(
        &mut self,
        person: PersonId,
        conexao: crate::assento::Conexao,
        server: String,
        voice_rooms: Vec<VoiceRoomInfo>,
        channels: Vec<ChannelInfo>,
        permissions: Vec<Permission>,
    ) {
        // Antes de o `ssrc` e a sessão mudarem: é a comparação que diz.
        let (ssrc, sessao) = conexao;
        let resgatada = crate::assento::assento_resgatado(
            self.ssrc.zip(self.sessao),
            conexao,
            self.entradas.confirmada(self.current_voice_room),
        );
        self.me = Some(person);
        self.ssrc = Some(ssrc);
        self.sessao = Some(sessao);
        self.server = server;
        // **Esquecida aqui, e reposta pelo quadro que vem logo atrás.** Sem
        // isto, entrar num servidor de antes desta versão — que não manda o
        // quadro — deixaria de pé a identidade do servidor anterior, e o
        // produto acharia que os dois são o mesmo. Uma identidade herdada é
        // pior que nenhuma: nenhuma diz «não sei», herdada afirma errado.
        #[cfg(feature = "cego")]
        self.reabrir_contatos();
        self.instancia = String::new();
        self.identidades_apresentadas.clear();
        // Cleared, and not left alone, because this runs again on every
        // reconnection. The handshake describes the server from scratch and the
        // picture arrives just behind it when there is one; keeping the old one
        // here would leave a client that was away while the icon was taken down
        // drawing it for the rest of the session.
        self.icon = None;
        // O banner, pela mesma razão: o servidor o reapresenta logo depois do
        // aperto de mão a quem negociou o 18.
        self.banner = None;
        self.icone_animado = None;
        self.aparencia_publica = None;
        // As imagens de perfil, pela mesma razão que o ícone do servidor logo
        // acima: quem estava fora enquanto alguém tirou a sua continuaria
        // desenhando a antiga, e o servidor reapresenta as que existem logo
        // depois do aperto de mão. Guardá-las seria confiar num quadro que
        // pode não vir.
        self.person_icons.clear();
        // Os perfis, pela mesma razão: o servidor reapresenta os que existem
        // (`Perfis`) logo depois do aperto de mão, e quem estava fora enquanto
        // alguém trocou a foto continuaria desenhando a antiga. A marca sobe
        // só quando havia o que apagar, para a casca reler e ver o vazio.
        if !self.perfis.is_empty() || !self.pendencia_do_perfil.is_empty() {
            self.perfis_marca = self.perfis_marca.wrapping_add(1);
        }
        self.perfis.clear();
        self.perfis_chegando = None;
        // Os selos, pela mesma razão: o servidor reapresenta os que guarda.
        if !self.selos.is_empty() {
            self.perfis_marca = self.perfis_marca.wrapping_add(1);
        }
        self.selos.clear();
        self.pendencia_do_perfil.clear();
        self.recusas_de_perfil.clear();
        self.desfechos_do_conjunto.clear();
        // A lista de banidos é de uma conexão: a seguinte pede de novo. E uma
        // cerca de histórico da conexão que caiu não volta mais.
        self.banidos.clear();
        self.banidos_chegando = None;
        self.historico_no_ar.clear();
        self.voice_rooms = voice_rooms;
        self.channels = channels;
        self.permissions = permissions;
        // Limpas pelo mesmo motivo do ícone, e o estrago aqui é maior: uma
        // conexão nova não tem fluxo de tela nenhum — o `Client` que os
        // carregava morreu com ela —, então uma transmissão herdada seria a
        // interface prometendo uma tela que não tem por onde chegar. O servidor
        // reenvia `ScreenShareStarted` a quem entra numa sala de voz que está
        // transmitindo, então o que é verdade volta sozinho.
        self.telas.clear();
        self.chave_pedida = None;
        // Pelo mesmo motivo, e com o mesmo estrago: a medida é da máquina que
        // hospeda **esta** conexão, e uma conexão nova pode ser com outro
        // servidor. Carregar a subida do anterior seria dimensionar o teto pela
        // casa errada, que é o defeito que o §5.1 mandou corrigir.
        self.caminho_de_quem_hospeda_bps = None;
        // O teto da tela é do servidor desta conexão; um servidor novo diz o
        // dele (ou nada, e aí é livre).
        self.teto_da_tela = None;
        // A chamada noutro aparelho também: o servidor a repete logo depois do
        // aperto de mão, se ainda for verdade, e o aviso de quem foi tirado
        // é da conexão que acabou.
        self.chamada_noutro_aparelho = None;
        self.chamada_tirada = None;
        // O convite da moderação também é da conexão que acabou. A saída porque
        // o computador dormiu é anterior a esta conexão, e é nela que é dita.
        self.fora_da_chamada = self
            .fora_da_chamada
            .filter(|fora| fora.motivo == MotivoDeFora::Dormiu);
        // E pelo mesmo motivo outra vez: a perda de subida é o que **este**
        // enlace estava perdendo, e o enlace acabou. Herdá-la faria a interface
        // acusar a rede nova pelo que a velha fez, e — pior — o servidor novo
        // pode ser v1 e nunca mandar nada, deixando o número velho na tela para
        // sempre, sem nada que o contradiga.
        self.perda_de_subida = None;
        // O assento e a presença de **todo mundo**, self incluído — não só de
        // quem esta conexão vier a descobrir de novo. A fotografia que segue
        // não anuncia partidas, só chegadas; um assento ou uma presença que
        // sobrevivesse aqui só desapareceria se a pessoa saísse e voltasse a
        // entrar depois desta reconexão, o que é exatamente o fantasma
        // relatado.
        self.seats.clear();
        self.presentes.clear();
        self.pontes.clear();
        // Os pedidos da conexão que caiu não terão resposta nesta.
        self.entradas.esquecer();
        self.current_voice_room = resgatada;
        if let Some(sala) = resgatada {
            self.seats.entry(sala).or_default().push(person);
        }
    }

    /// Records that this person's connection is now in a voice room, and seats them in it.
    ///
    /// Called on the way *out*, when the client asks — not on the way in. The
    /// server confirms a voice room entry by silence, and a roster that waits for a
    /// message that never comes shows an empty room to the person sitting in it.
    ///
    /// O pedido fica no ar até o servidor decidir: uma recusa devolve o assento
    /// de antes dele, e o `Pong` do `Ping` que segue o pedido o confirma. Ver
    /// [`crate::assento`].
    pub fn enter_voice_room(&mut self, voice_room: VoiceRoomId) {
        // Entrar por este aparelho **toma** a chamada da conta (o servidor tira
        // o outro): a pergunta já foi feita, e o aviso de ter sido tirado
        // deixa de valer. A chamada do outro aparelho fica até o servidor
        // dizer que acabou: uma entrada recusada (a senha errada, a sala
        // cheia) não a tira de lá, e o próximo ENTRAR pergunta de novo.
        self.chamada_tirada = None;
        self.fora_da_chamada = None;
        let antes = self.current_voice_room;
        self.entradas
            .pedir(&mut self.current_voice_room, voice_room);
        self.reassentar_me(antes);
    }

    /// A sala que o servidor já confirmou para esta pessoa.
    ///
    /// A mesma de [`Self::current_voice_room`] quando nenhum pedido de entrada
    /// está no ar; com um no ar, a de antes dele. É por esta que o áudio da
    /// pendência 52 abre: o microfone não abre numa sala que ainda pode recusar.
    #[must_use]
    pub fn sala_confirmada(&self) -> Option<VoiceRoomId> {
        self.entradas.confirmada(self.current_voice_room)
    }

    /// Move esta pessoa, no mapa de assentos, da sala `antes` para a de agora.
    fn reassentar_me(&mut self, antes: Option<VoiceRoomId>) {
        let Some(me) = self.me else {
            return;
        };
        if let Some(previous) = antes {
            if let Some(seats) = self.seats.get_mut(&previous) {
                seats.retain(|seated| *seated != me);
            }
        }
        if let Some(agora) = self.current_voice_room {
            let seats = self.seats.entry(agora).or_default();
            if !seats.contains(&me) {
                seats.push(me);
            }
        }
    }

    /// Records that this person's connection came **out**, and empties their seat.
    ///
    /// The other half of [`Self::enter_voice_room`], and it was missing for as long
    /// as that one existed. The server does not echo `PersonLeft` back to the
    /// person who caused it — "they already know" — so leaving, exactly like
    /// entering, is bookkeeping this side has to do for itself. Without it the
    /// server empties the seat, every other client empties the seat, and the
    /// one screen that goes on drawing the person in the voice room is the screen of
    /// the person who just left it.
    ///
    /// Idempotent: leaving a voice room nobody is in is not an error, it is a client
    /// asking twice.
    pub fn leave_voice_room(&mut self) {
        let antes = self.current_voice_room;
        self.entradas.sair(&mut self.current_voice_room);
        self.reassentar_me(antes);
    }

    /// O computador dormiu com a pessoa na chamada: ela sai da sala, e a casca
    /// diz por quê. Voltar sozinha seria abrir o microfone de quem fechou a
    /// tampa ontem.
    pub fn dormiu(&mut self) {
        if let Some(voice_room) = self.current_voice_room {
            self.leave_voice_room();
            self.ficar_de_fora(voice_room, MotivoDeFora::Dormiu);
        }
    }

    /// A pessoa está fora desta sala sem ter pedido, e a casca vai dizer.
    fn ficar_de_fora(&mut self, voice_room: VoiceRoomId, motivo: MotivoDeFora) {
        self.vezes_de_fora = self.vezes_de_fora.wrapping_add(1);
        self.fora_da_chamada = Some(ForaDaChamada {
            voice_room,
            motivo,
            vez: self.vezes_de_fora,
        });
    }

    /// Esquece o aviso «Você entrou na chamada em outro aparelho.», porque a
    /// pessoa o fechou sem voltar. Devolve `true` quando havia o que
    /// dispensar.
    pub fn dispensar_a_chamada_tirada(&mut self) -> bool {
        self.chamada_tirada.take().is_some()
    }

    /// Esquece o aviso que está na tela, porque alguém o leu e o fechou.
    ///
    /// # Por que o estado tem de mudar
    ///
    /// [`Self::notice`] é uma vaga que guarda a última coisa a dizer, e ela
    /// ficava cheia para sempre. Uma casca que desenhasse a partir dela e
    /// fechasse a caixa só do lado dela veria a caixa voltar no redesenho
    /// seguinte, e o redesenho seguinte vem duas vezes por segundo: o efeito é
    /// um alerta que não fecha nunca, e foi assim que apagar uma sala com
    /// alguém dentro deixou a janela inutilizável.
    ///
    /// Fechar é uma decisão de quem leu, e uma decisão que não muda estado
    /// nenhum não é uma decisão.
    ///
    /// Devolve `true` quando havia o que dispensar. Idempotente.
    pub fn dispensar_aviso(&mut self) -> bool {
        self.notice.take().is_some()
    }

    /// Records that the client is now reading the channel.
    ///
    /// **Não limpa mais nada.** Limpava, e a limpeza era o meio-conserto de um
    /// defeito cuja outra metade ficou de pé: a lista era única, então trocar de
    /// canal tinha de esvaziá-la — e o que chegasse depois, de qualquer canal,
    /// voltava a se misturar. Com as mensagens guardadas por canal, trocar de
    /// canal é trocar de projeção, e a conversa que ficou para trás continua
    /// onde estava, para as não lidas e para quando se voltar a ela.
    ///
    /// **E marca como lido**, os dois: o canal que se deixa — tudo o que
    /// chegou nele enquanto esteve aberto foi visto — e o que se abre. Sem a
    /// primeira metade, sair de um canal fazia a conversa que a pessoa acabou
    /// de ler voltar inteira como não lida.
    pub fn open_channel(&mut self, channel: ChannelId) {
        if let Some(antes) = self.current_channel {
            self.marcar_lido(antes);
        }
        self.current_channel = Some(channel);
        self.marcar_lido(channel);
    }

    /// Anota que a página **mais nova** do histórico de `channel` foi pedida,
    /// e devolve o carimbo do `Ping` que tem de sair logo atrás do
    /// `FetchHistory` ([`crate::volta::carimbo_do_historico`]).
    ///
    /// # Por que a sessão precisa saber
    ///
    /// O fio não distingue uma mensagem do histórico de uma que acabou de ser
    /// dita: as duas são `MessageReceived`. Para quem abre um canal, a
    /// diferença importa duas vezes — uma menção antiga não é alguém chamando
    /// agora, e uma conversa que já estava lá não é novidade. Entre este
    /// pedido e o `Pong` da cerca, o que chega neste canal é tratado como
    /// histórico: marca [`Message::mentions_me`], mas não levanta o aviso, e
    /// conta como lido.
    ///
    /// **Quem pede o histórico sem chamar isto** recebe a página como se fosse
    /// conversa ao vivo: cada menção antiga levanta o aviso. O defeito aparece,
    /// em vez de calar. **E uma cerca que o limitador do servidor descartar**
    /// deixa o canal em histórico até a próxima abertura dele; a busca do
    /// buraco (`crate::volta`) tem prazo para isso, e esta não.
    pub fn esperar_historico(&mut self, channel: ChannelId) -> u64 {
        self.historico_no_ar.insert(channel);
        crate::volta::carimbo_do_historico(channel)
    }

    /// As mensagens de um canal, mais antigas primeiro.
    ///
    /// Fatia vazia para um canal de que nunca se ouviu falar — ver
    /// [`Self::mensagens`].
    #[must_use]
    pub fn mensagens_do_canal(&self, channel: ChannelId) -> &[Message] {
        self.mensagens
            .get(&channel)
            .map_or(&[] as &[Message], Vec::as_slice)
    }

    /// As mensagens do canal aberto.
    ///
    /// **A projeção explícita que o R02 pede.** Quem desenha pede esta, e não a
    /// coleção inteira: era a ausência desta fronteira que deixava a janela
    /// receber uma lista com mensagens de dois canais e nenhuma maneira de saber.
    #[must_use]
    pub fn mensagens_ativas(&self) -> &[Message] {
        self.current_channel.map_or(&[] as &[Message], |channel| {
            self.mensagens_do_canal(channel)
        })
    }

    /// As pendentes de um canal, na ordem em que foram escritas.
    pub fn pendentes_do_canal(&self, channel: ChannelId) -> impl Iterator<Item = &Pendente> {
        self.pendentes
            .iter()
            .filter(move |pendente| pendente.channel == channel)
    }

    /// Quantas mensagens deste canal chegaram sem ele estar aberto.
    ///
    /// Aqui porque é o mapa por canal que torna a pergunta respondível — antes
    /// dele, o que chegava num canal fechado era misturado ou jogado fora. A
    /// contagem é de mensagens de outras pessoas: as próprias não são novidade
    /// para quem as escreveu.
    #[must_use]
    pub fn nao_lidas(&self, channel: ChannelId) -> usize {
        if self.current_channel == Some(channel) {
            return 0;
        }
        let desde = self
            .lidas_ate
            .get(&channel)
            .copied()
            .unwrap_or(MessageId(0));
        self.mensagens_do_canal(channel)
            .iter()
            .filter(|mensagem| !mensagem.own && mensagem.id > desde)
            .count()
    }

    /// Quantas das [`Self::nao_lidas`] deste canal chamam quem está logado
    /// ([`Message::mentions_me`]). Zero no canal aberto, como a outra.
    #[must_use]
    pub fn mencoes_nao_lidas(&self, channel: ChannelId) -> usize {
        if self.current_channel == Some(channel) {
            return 0;
        }
        let desde = self
            .lidas_ate
            .get(&channel)
            .copied()
            .unwrap_or(MessageId(0));
        self.mensagens_do_canal(channel)
            .iter()
            .filter(|mensagem| mensagem.mentions_me && mensagem.id > desde)
            .count()
    }

    /// O apelido pelo qual esta sessão é chamada, e a marca dela: os dois
    /// argumentos de [`crate::mencao::menciona`].
    ///
    /// A base é a da identidade apresentada, que é o nome que a tela mostra.
    /// Sem ela — um servidor de antes do 11 —, é o apelido do roster, partido
    /// em base e marca quando tem a forma `base#XXXX`. `None` antes do
    /// `Session`, ou enquanto o próprio apelido não chegou.
    #[must_use]
    pub fn apelido_mencionavel(&self) -> Option<(String, Option<String>)> {
        let eu = self.me?;
        let marca_valida = |tag: &str| {
            tag.len() == 4
                && tag
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        };
        if let Some((base, tag)) = self.identidades_apresentadas.get(&eu.0) {
            if marca_valida(tag) {
                return Some((base.clone(), Some(tag.clone())));
            }
        }
        let interno = &self.people.get(&eu)?.nickname;
        Some(match interno.rsplit_once('#') {
            Some((base, tag)) if marca_valida(tag) && !base.is_empty() => {
                (base.to_owned(), Some(tag.to_owned()))
            }
            _ => (interno.clone(), None),
        })
    }

    /// Se `corpo` chama quem está logado. `false` enquanto esta sessão não
    /// sabe o próprio apelido.
    #[must_use]
    pub fn me_menciona(&self, corpo: &str) -> bool {
        self.apelido_mencionavel()
            .is_some_and(|(base, tag)| crate::mencao::menciona(corpo, &base, tag.as_deref()))
    }

    /// Anota que esta máquina entregou uma mensagem ao enlace.
    ///
    /// Chamada **antes** de o texto sair, e é o que torna o campo da janela
    /// dispensável: a mensagem existe em algum lugar a partir daqui, com uma
    /// chave própria, e some só quando o servidor a confirma ou quem escreveu
    /// desiste dela. Ver [`Pendente`].
    pub fn anotar_envio(
        &mut self,
        channel: ChannelId,
        client_message_id: ClientMessageId,
        body: String,
        at_seconds: i64,
    ) {
        self.anotar_resposta(channel, client_message_id, body, None, at_seconds);
    }

    /// [`Self::anotar_envio`], para uma mensagem que responde a outra.
    ///
    /// Com `replies_to` em `None` numa chave que já está na fila — a
    /// repetição da volta, o «tentar de novo» —, a resposta anotada da
    /// primeira vez **fica**: repetir não desfaz a quem a mensagem responde.
    pub fn anotar_resposta(
        &mut self,
        channel: ChannelId,
        client_message_id: ClientMessageId,
        body: String,
        replies_to: Option<MessageId>,
        at_seconds: i64,
    ) {
        // Reenvio da mesma chave: o estado volta a «enviando» em vez de entrar
        // uma segunda linha. Duas linhas para uma mensagem seria a interface
        // dizendo que tentar de novo duplicou o texto.
        if let Some(existente) = self
            .pendentes
            .iter_mut()
            .find(|pendente| pendente.client_message_id == client_message_id)
        {
            existente.estado = EstadoDoEnvio::Enviando;
            existente.channel = channel;
            existente.body = body;
            if replies_to.is_some() {
                existente.replies_to = replies_to;
            }
            return;
        }
        self.pendentes.push(Pendente {
            channel,
            client_message_id,
            body,
            replies_to,
            at_seconds,
            estado: EstadoDoEnvio::Enviando,
        });
    }

    /// Marca uma pendente como recusada pelo servidor.
    ///
    /// Devolve `true` quando havia uma pendente com essa chave. `false` é o caso
    /// honesto de uma recusa que chega depois de quem escreveu desistir dela.
    pub fn recusar_envio(
        &mut self,
        client_message_id: ClientMessageId,
        motivo: seele_proto::control::MessageRefusal,
    ) -> bool {
        let Some(pendente) = self
            .pendentes
            .iter_mut()
            .find(|pendente| pendente.client_message_id == client_message_id)
        else {
            return false;
        };
        pendente.estado = EstadoDoEnvio::Falhou(motivo);
        true
    }

    /// Larga uma pendente porque quem a escreveu desistiu dela.
    ///
    /// Devolve o corpo, para quem quiser devolvê-lo ao compositor. Desistir é
    /// uma decisão de quem escreveu, e o produto não a toma sozinho — uma
    /// pendente que se apagasse por conta própria seria o texto desaparecendo de
    /// novo, por outra porta.
    pub fn descartar_envio(&mut self, client_message_id: ClientMessageId) -> Option<String> {
        let posicao = self
            .pendentes
            .iter()
            .position(|pendente| pendente.client_message_id == client_message_id)?;
        Some(self.pendentes.remove(posicao).body)
    }

    /// Marca toda pendente que ainda esperava como sem resposta.
    ///
    /// Chamada quando o enlace cai. O servidor pode ter gravado antes de o
    /// caminho fechar, e é por isso que o estado não é «falhou»: repetir com a
    /// mesma chave é seguro, e afirmar que falhou seria afirmar o que ninguém
    /// sabe. Ver [`EstadoDoEnvio::SemResposta`].
    pub fn envios_sem_resposta(&mut self) -> bool {
        let mut mexeu = false;
        for pendente in &mut self.pendentes {
            if pendente.estado == EstadoDoEnvio::Enviando {
                pendente.estado = EstadoDoEnvio::SemResposta;
                mexeu = true;
            }
        }
        mexeu
    }

    /// Anota até onde este canal foi lido.
    pub fn marcar_lido(&mut self, channel: ChannelId) {
        if let Some(ultima) = self.mensagens_do_canal(channel).last().map(|m| m.id) {
            self.lidas_ate.insert(channel, ultima);
        }
    }

    /// The people seated in a voice room, in arrival order.
    pub fn roster(&self, voice_room: VoiceRoomId) -> impl Iterator<Item = &Person> {
        self.seats
            .get(&voice_room)
            .into_iter()
            .flatten()
            .filter_map(|id| self.people.get(id))
    }

    /// The people in whichever voice room this client is in.
    pub fn current_roster(&self) -> impl Iterator<Item = &Person> {
        self.current_voice_room
            .into_iter()
            .flat_map(|voice_room| self.roster(voice_room))
    }

    /// The average Sync Ratio of a voice room, banded, or `None` if nobody is in it.
    ///
    /// # An empty voice room has no average
    ///
    /// Not zero. Zero is a measurement, and by the bands it is a critical one:
    /// a server with four idle voice_rooms would show four red rooms nobody is in,
    /// and the one voice room that is genuinely in trouble would stop standing out.
    /// `None` says "nothing to average", which is the truth, and leaves the
    /// shell to draw the absence — the comp draws `——` for a connection with no
    /// number, and this is the same case one level up.
    ///
    /// # An ejected person does not count
    ///
    /// Ejecting a connection leaves the voice room: the person comes out of `seats` — via
    /// [`Self::enter_voice_room`] for this client, or `PersonLeft` for anybody else —
    /// while staying in `people`, because their name is still needed for what
    /// they already said. This averages the *seats*, so somebody who left stops
    /// counting the moment they leave and cannot drag the room's number down
    /// from outside it. There is no third state: this client has no notion of a
    /// person who is in the voice room but ejected.
    #[must_use]
    pub fn voice_room_sync(&self, voice_room: VoiceRoomId) -> Option<VoiceRoomSync> {
        let mut total: u32 = 0;
        let mut people: usize = 0;
        for person in self.roster(voice_room) {
            total += u32::from(person.signal);
            people += 1;
        }

        let count = u32::try_from(people).ok()?;
        if count == 0 {
            return None;
        }

        // Integer arithmetic, ties up: `(2a + n) / 2n` is the mean rounded to
        // the nearest point without a float ever holding the value. A float
        // would round the same way here and invite a `.1` onto the screen
        // later, which is precision the datum does not carry.
        let mean = (2 * total + count) / (2 * count);
        let ratio = u8::try_from(mean).unwrap_or(u8::MAX);

        Some(VoiceRoomSync {
            ratio,
            band: SignalBand::of(ratio),
            people,
        })
    }

    /// The average for whichever voice room this client is in.
    #[must_use]
    pub fn current_voice_room_sync(&self) -> Option<VoiceRoomSync> {
        self.current_voice_room
            .and_then(|voice_room| self.voice_room_sync(voice_room))
    }

    /// A person's media source, addressed by nickname.
    #[must_use]
    pub fn ssrc_of(&self, nickname: &str) -> Option<Ssrc> {
        self.people
            .values()
            .find(|person| person.nickname.eq_ignore_ascii_case(nickname))
            .and_then(|person| person.ssrc)
    }

    /// The voice room matching a name or a number.
    #[must_use]
    pub fn find_voice_room(&self, which: &str) -> Option<VoiceRoomId> {
        if let Ok(number) = which.parse::<u32>() {
            if let Some(voice_room) = self
                .voice_rooms
                .iter()
                .find(|voice_room| voice_room.id.0 == number)
            {
                return Some(voice_room.id);
            }
        }
        let wanted = which.to_lowercase();
        self.voice_rooms
            .iter()
            .find(|voice_room| voice_room.name.to_lowercase().contains(&wanted))
            .map(|voice_room| voice_room.id)
    }

    /// The Channel matching a name or a number, with or without its `#`.
    #[must_use]
    pub fn find_channel(&self, which: &str) -> Option<ChannelId> {
        let wanted = which.trim_start_matches('#').to_lowercase();
        if let Ok(number) = wanted.parse::<u32>() {
            if let Some(channel) = self.channels.iter().find(|channel| channel.id.0 == number) {
                return Some(channel.id);
            }
        }
        self.channels
            .iter()
            .find(|channel| channel.name.to_lowercase().contains(&wanted))
            .map(|channel| channel.id)
    }

    /// The name to show for a person, even one never introduced.
    ///
    /// Joining o canal mid-conversation means the first thing said can come from
    /// somebody whose arrival was never seen. Showing an id beats dropping it.
    #[must_use]
    pub fn name_of(&self, person: PersonId) -> String {
        self.people
            .get(&person)
            .map_or_else(|| format!("pessoa {}", person.0), |p| p.nickname.clone())
    }

    /// O apelido de uma pessoa que o roster conhece, ou `None`.
    ///
    /// Diferente de [`Self::name_of`], que inventa um nome para quem nunca foi
    /// apresentado: quem diz «ligação direta com <apelido>» prefere calar o
    /// nome a escrever «pessoa 7» como se fosse um.
    ///
    /// **O nome que a tela mostra**, e não o interno: com a identidade
    /// apresentada (a base e a tag de quatro caracteres), é a base — o roster
    /// guarda `maquina#ZUN7`, e a faixa dizer isso a quem joga seria mostrar o
    /// alias que `identidades_apresentadas` existe para esconder. A mesma regra
    /// que a janela aplica ao retrato (`apelidoNoRetrato`).
    #[must_use]
    pub fn apelido_de(&self, person: PersonId) -> Option<String> {
        let interno = &self.people.get(&person)?.nickname;
        Some(match self.identidades_apresentadas.get(&person.0) {
            Some((base, tag))
                if tag.len() == 4
                    && tag
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()) =>
            {
                base.clone()
            }
            _ => interno.clone(),
        })
    }

    /// A transmissão que **este** pessoa está compartilhando, se houver uma.
    ///
    /// Uma por sala de voz (§6 item 3), então achar a minha é achar aquela cujo dono
    /// sou eu — e não a da sala de voz em que estou, que pode ser a de outra pessoa.
    #[must_use]
    pub fn minha_tela(&self) -> Option<Tela> {
        let me = self.me?;
        self.telas.values().copied().find(|tela| tela.person == me)
    }

    /// Folds one message from the server into this room.
    #[allow(
        clippy::too_many_lines,
        reason = "one match over the protocol; splitting it hides which messages are handled"
    )]
    pub fn apply(&mut self, message: &ServerMessage) -> Changed {
        let mut changed = Changed::default();

        // **O assento desta pessoa, pela porta única de [`crate::assento`]**, e
        // antes dos braços abaixo: o operador que move, a sala apagada, a
        // recusa de entrada e a confirmação dela. É a mesma regra que o motor do
        // enlace segue para a sala que a reconexão refaz.
        let antes = self.current_voice_room;
        if let Some(voice_room) = crate::assento::levada_de_fora(antes, message) {
            self.ficar_de_fora(voice_room, MotivoDeFora::Moderacao);
        }
        if self.entradas.ouvir(&mut self.current_voice_room, message) {
            self.reassentar_me(antes);
            changed.roster = true;
        }

        match message {
            // **Os cargos (E6 da 0.17)**, dobrados por `crate::cargos` (de F),
            // por sessão. O `cargos` sobe, e o ffi o leva à casca como
            // `Event::CargosChanged` com a marca nova.
            ServerMessage::QuadroDeCargos(_)
            | ServerMessage::SuasPermissoes(_)
            | ServerMessage::CargoRecusado { .. } => {
                let _ = self.cargos.aplicar(message);
                changed.cargos = true;
            }
            // **Qual servidor é este**, num quadro próprio — ver
            // `control::ServerMessage::Instancia`. Chega logo depois do
            // `Session`, e um servidor de antes desta versão não o manda: aí a
            // identidade fica vazia, que quer dizer «não sei».
            ServerMessage::Instancia { identidade } => {
                #[cfg(feature = "cego")]
                if self.instancia != *identidade {
                    self.reabrir_contatos();
                }
                self.instancia = identidade.clone();
            }
            ServerMessage::Session {
                id,
                person,
                ssrc,
                server,
                voice_rooms,
                channels,
                permissions,
                ..
            } => {
                // A mesma reabertura que [`Self::adopt`] roda — é o que a casca
                // chama na reconexão. Antes, este braço era uma segunda cópia
                // que não limpava `person_icons`, `telas`,
                // `caminho_de_quem_hospeda_bps` nem `perda_de_subida`, e o
                // caminho que a conformidade media não era o que a casca
                // rodava.
                self.reabrir(
                    *person,
                    (*ssrc, *id),
                    server.clone(),
                    voice_rooms.clone(),
                    channels.clone(),
                    permissions.clone(),
                );
                self.people
                    .entry(*person)
                    .or_insert_with(|| Person::new(*person, format!("pessoa {}", person.0), None))
                    .ssrc = Some(*ssrc);
                changed.channels = true;
                changed.roster = true;
            }

            ServerMessage::PersonJoined {
                voice_room,
                profile,
                ssrc,
            } => {
                let person = self
                    .people
                    .entry(profile.id)
                    .or_insert_with(|| Person::new(profile.id, profile.nickname.clone(), None));
                person.nickname.clone_from(&profile.nickname);
                person.ssrc = Some(*ssrc);

                let seats = self.seats.entry(*voice_room).or_default();
                if !seats.contains(&profile.id) {
                    seats.push(profile.id);
                }
                changed.roster = true;
            }

            ServerMessage::PersonLeft { voice_room, person } => {
                if let Some(seats) = self.seats.get_mut(voice_room) {
                    seats.retain(|seated| seated != person);
                }
                // The person stays in `people`: their name is still needed to
                // attribute everything they said before leaving.
                if let Some(known) = self.people.get_mut(person) {
                    known.speaking = false;
                }
                changed.roster = true;
            }

            ServerMessage::PersonPresent { profile, ssrc } => {
                let person = self
                    .people
                    .entry(profile.id)
                    .or_insert_with(|| Person::new(profile.id, profile.nickname.clone(), None));
                person.nickname.clone_from(&profile.nickname);
                person.ssrc = Some(*ssrc);
                if !self.presentes.contains(&profile.id) {
                    self.presentes.push(profile.id);
                    changed.membros = true;
                }
                changed.roster = true;
            }

            ServerMessage::PersonGone { person } => {
                self.presentes.retain(|presente| presente != person);
                self.pontes.remove(person);
                changed.membros = true;
                // Os assentos **não** são limpos aqui: o servidor manda um
                // `PersonLeft` por sala que a pessoa ocupava, e limpar nos dois
                // lugares poria duas autoridades sobre a mesma linha. O que se
                // limpa é o que só esta mensagem sabe.
                //
                // E ela continua em `people`, como em `PersonLeft`: o nome ainda
                // é preciso para atribuir tudo o que ela disse antes de sair.
                if let Some(known) = self.people.get_mut(person) {
                    known.speaking = false;
                }
                changed.roster = true;
            }

            ServerMessage::PersonState(state) => {
                self.absorb_state(state);
                changed.roster = true;
            }

            ServerMessage::MessageReceived {
                channel,
                id,
                author,
                at_seconds,
                author_nickname,
                body,
                replies_to,
                attachment,
                client_message_id,
                ..
            } => {
                // **A mensagem vai para a lista do canal dela**, e não para uma
                // lista só. Ver [`Self::mensagens`]: era daqui que a mistura
                // saía — este braço acrescentava qualquer `MessageReceived` à
                // lista que a janela desenhava sob o título do canal aberto.
                // Idempotent by server id: a history fetch that overlaps what is
                // already on screen must not double every channel in the overlap.
                if self
                    .mensagens
                    .get(channel)
                    .is_some_and(|lista| lista.iter().any(|known| known.id == *id))
                {
                    return changed;
                }
                let propria = Some(*author) == self.me;
                // **Confirmada**: se esta máquina estava esperando por ela, a
                // pendente sai daqui. É a única confirmação que existe — o
                // servidor não manda um «gravei», ele manda a mensagem.
                if propria {
                    if let Some(chave) = client_message_id {
                        self.pendentes
                            .retain(|pendente| pendente.client_message_id != *chave);
                    }
                }
                // **A menção** é conferida aqui, no cliente, e nada dela viaja
                // no fio: o corpo é comparado com o apelido de quem está
                // logado. Na própria mensagem, nunca.
                // Histórico ou conversa: ver [`Self::esperar_historico`].
                let do_historico = self.historico_no_ar.contains(channel);
                // **Num servidor cego** o corpo chega trancado (ADR 0076): o
                // que se mostra é vazio até abrir, e a menção é conferida
                // quando abrir (`Room::abrir_mensagem`).
                let (mostrado, cego) = Self::corpo_que_chega(body, !propria && !do_historico);
                let me_chama = !propria && self.me_menciona(&mostrado);
                if do_historico {
                    // O que a página trouxe já estava na conversa quando a
                    // pessoa abriu o canal: não é novidade, mesmo que ela
                    // troque de canal antes de a página acabar de chegar.
                    let lida = self.lidas_ate.entry(*channel).or_insert(*id);
                    *lida = (*lida).max(*id);
                } else if me_chama {
                    // **Uma vez por mensagem**: a que chega repetida já saiu
                    // lá em cima, pelo id.
                    self.notice = Some(Notice {
                        severity: seele_proto::control::AlertSeverity::Info,
                        reason: seele_proto::control::AlertReason::Mentioned,
                        operator_text: None,
                    });
                    changed.notice = true;
                }
                // **A contagem de não lidas de um canal fechado andou**, e
                // ela mora na lista de canais: sem isto a casca redesenhava a
                // conversa aberta, que não mudou, e deixava parado o número
                // que mudou.
                if !propria && !do_historico && self.current_channel != Some(*channel) {
                    changed.channels = true;
                }
                let lista = self.mensagens.entry(*channel).or_default();
                lista.push(Message {
                    id: *id,
                    channel: *channel,
                    author: *author,
                    // **O nome que veio com a mensagem, sempre.**
                    //
                    // Aqui o roster vencia: «somebody we watched arrive is
                    // somebody whose name we already learned». Aquilo era
                    // verdade enquanto o apelido de uma conta não mudava — e
                    // desde o `SetNickname` da 0.9.0 ele muda.
                    //
                    // Com o roster vencendo, trocar de nome reescreveria o
                    // passado: toda mensagem antiga passaria a mostrar o nome
                    // de hoje, e uma conversa em que alguém foi chamado pelo
                    // nome antigo ficaria citando alguém que não aparece nela.
                    // Quem desenha decidiu o contrário, e é o que preserva o
                    // registro.
                    //
                    // O servidor grava o apelido no instante em que a mensagem
                    // é publicada — `apelido_de_agora`, em `session.rs` —, então
                    // este campo é o nome de então, e é o que se mostra.
                    author_nickname: author_nickname.clone(),
                    at_seconds: *at_seconds,
                    body: mostrado,
                    replies_to: *replies_to,
                    own: propria,
                    client_message_id: if propria { *client_message_id } else { None },
                    edited: false,
                    mentions_me: me_chama,
                    attachment: attachment.clone(),
                    cego,
                });
                // History arrives oldest-first per page, but a page fetched
                // after live messages have landed would otherwise sit at the
                // bottom. Sorting by the server's own ordering is the only
                // ordering every client agrees on.
                lista.sort_by_key(|message| message.id);
                changed.messages = true;
                let aberta = self.tentar_abrir(*channel, *id);
                changed.notice |= aberta.notice;
            }

            // **No canal que o quadro nomeia.** Antes o id bastava, porque
            // havia uma lista só; com a projeção por canal, procurar em todas
            // seria voltar a tratar a coleção como se fosse uma — e o canal vem
            // no fio justamente para não ser preciso adivinhar.
            ServerMessage::MessageEdited { channel, id, body } => {
                // A edição pode pôr ou tirar a menção. Não levanta aviso: o
                // aviso é de quando alguém chama, e uma edição é a mesma
                // mensagem de antes.
                let (mostrado, cego) = Self::corpo_que_chega(body, false);
                let me_chama = self.me_menciona(&mostrado);
                let e_cego = cego.is_some();
                if let Some(message) = self
                    .mensagens
                    .get_mut(channel)
                    .and_then(|lista| lista.iter_mut().find(|known| known.id == *id))
                {
                    message.body = mostrado;
                    message.cego = cego;
                    message.edited = true;
                    message.mentions_me = !message.own && me_chama;
                    changed.messages = true;
                    if e_cego {
                        self.tentar_abrir(*channel, *id);
                    }
                }
            }

            ServerMessage::MessageRemoved { channel, id } => {
                if let Some(lista) = self.mensagens.get_mut(channel) {
                    let before = lista.len();
                    lista.retain(|message| message.id != *id);
                    changed.messages = lista.len() != before;
                    // A apagada pode ser uma não lida de um canal fechado.
                    changed.channels = changed.messages && self.current_channel != Some(*channel);
                }
            }

            // **Esta** mensagem não foi gravada, e quem a escreveu fica sabendo.
            //
            // O quadro só chega a quem escreveu — o servidor o filtra por autor
            // —, então não há o que conferir aqui. A pendente troca de estado e
            // continua na tela: quem escreveu decide entre tentar de novo e
            // desistir, e o texto não desaparece em nenhum dos dois caminhos.
            ServerMessage::MessageRejected {
                client_message_id,
                reason,
                ..
            } => {
                changed.messages = self.recusar_envio(*client_message_id, *reason);
            }

            ServerMessage::Telemetry(telemetry) => {
                self.telemetry = Some(telemetry.clone());
                changed.telemetry = true;
            }

            // «A moderação moveu você» não é verdade de quem continua fora de
            // toda sala: o que houve está em `fora_da_chamada`.
            ServerMessage::Alert {
                reason: seele_proto::control::AlertReason::MovedByOperator,
                ..
            } if self.current_voice_room.is_none() => {}

            ServerMessage::Alert {
                severity,
                reason,
                operator_text,
            } => {
                self.notice = Some(Notice {
                    severity: *severity,
                    reason: *reason,
                    operator_text: operator_text.clone(),
                });
                changed.notice = true;

                // A recusa de entrada (`VoiceRoomEntryRefused`, e
                // `VoiceRoomFull`, que é a mesma recusa com o motivo do teto)
                // desfaz o assento que o cliente tomou sozinho ao pedir — e
                // **só esse**: ela já passou pela porta de `crate::assento`, no
                // começo de `apply`. O servidor manda o mesmo alerta mantendo
                // a pessoa onde ela estava (a troca de sala recusada, a volta
                // numa sala com senha, o apelido tomado), e tirá-la de toda sala
                // aqui a deixava fora da própria tela, e surda e muda pela
                // pendência 52, numa sala em que todos a veem.
            }

            // ---- attachments ----
            //
            // Neither of these carries bytes; the bytes have their own stream.
            // What arrives here is the reason, which is the half a screen needs.
            ServerMessage::AttachmentRefused {
                client_message_id,
                reason,
            } => {
                self.transfers.push(TransferNotice::Refused {
                    client_message_id: *client_message_id,
                    reason: *reason,
                });
                changed.transfers = true;
            }

            // O mesmo para o volume de um MOD — ADR 0048. Os bytes têm fluxo
            // próprio e nada deles chega aqui: o que chega é o motivo, que é a
            // metade de que a tela precisa.
            ServerMessage::VolumeRecusado { token, motivo } => {
                self.transfers.push(TransferNotice::VolumeRecusado {
                    token: token.clone(),
                    motivo: *motivo,
                });
                changed.transfers = true;
            }

            ServerMessage::AttachmentUnavailable { attachment, reason } => {
                // Fold the answer back into the message, so the screen stops
                // offering a file that is gone without anybody having to fetch
                // the page again. The row on the server already says this; the
                // page this client is holding was drawn before it did.
                if *reason == seele_proto::control::AttachmentRefusal::Expired {
                    for message in self.mensagens.values_mut().flatten() {
                        if let Some(carried) = &mut message.attachment {
                            if carried.id == *attachment {
                                carried.state = seele_proto::control::AttachmentState::Expired;
                                changed.messages = true;
                            }
                        }
                    }
                }
                self.transfers.push(TransferNotice::Unavailable {
                    attachment: *attachment,
                    reason: *reason,
                });
                changed.transfers = true;
            }

            // **Só a regra acaba a sessão**, e é a mesma do motor do enlace:
            // `crate::despedida`. Aqui era toda `Disconnecting`, e o motor
            // reconectava por baixo de uma tela de fim (pendência 61).
            //
            // A despedida recuperável é uma queda com nome: o motor a repassa
            // e começa a bateria, e a faixa de reconexão chega pelo estado do
            // enlace, como numa queda de rede. O que cabe aqui é o mesmo que
            // aquela queda faz com o que esta máquina esperava.
            ServerMessage::Disconnecting { reason } => {
                if crate::despedida::a_sessao_acabou_aqui(*reason) {
                    self.ended = Some(Ended { reason: *reason });
                    changed.ended = true;
                } else if self.envios_sem_resposta() {
                    changed.messages = true;
                }
            }

            // A room somebody made while this client was already connected.
            //
            // Appended rather than re-sorted: the server sends these in the
            // order it made them and lists them in that same order at the next
            // handshake, so appending is what keeps the list this client is
            // looking at and the list it would get on reconnecting identical.
            //
            // Idempotent by identifier, like `MessageReceived` above. Nothing
            // sends one twice today; a client that reconnects and folds an old
            // event in would otherwise show the same room in the list twice, and
            // a duplicated room is one nobody can tell their friends to join.
            ServerMessage::VoiceRoomCreated { voice_room } => {
                if !self
                    .voice_rooms
                    .iter()
                    .any(|known| known.id == voice_room.id)
                {
                    self.voice_rooms.push(voice_room.clone());
                    changed.channels = true;
                }
            }

            ServerMessage::ChannelCreated { channel } => {
                if !self.channels.iter().any(|known| known.id == channel.id) {
                    self.channels.push(channel.clone());
                    changed.channels = true;
                }
            }

            ServerMessage::VoiceRoomRenamed { voice_room, name } => {
                if let Some(known) = self
                    .voice_rooms
                    .iter_mut()
                    .find(|known| known.id == *voice_room)
                {
                    known.name.clone_from(name);
                    changed.channels = true;
                }
            }

            ServerMessage::ChannelRenamed { channel, name } => {
                if let Some(known) = self.channels.iter_mut().find(|known| known.id == *channel) {
                    known.name.clone_from(name);
                    changed.channels = true;
                }
            }

            // What the server calls itself, changed while everybody is inside.
            //
            // Folded unconditionally, including when the value is the one
            // already held: the server only sends these when it committed a
            // change, and comparing here would mean this module deciding that a
            // rename to the same string is not news — which is a judgement
            // about a screen, and this module has none.
            ServerMessage::ServerRenamed { name } => {
                self.server.clone_from(name);
                changed.server = true;
            }

            ServerMessage::ServerIconChanged { icon } => {
                self.icon.clone_from(icon);
                changed.server = true;
            }

            // O banner (protocolo 18): só a referência.
            ServerMessage::ServerBannerChanged { banner } => {
                self.banner = *banner;
                changed.server = true;
            }

            // O ícone animado (protocolo 18): só a referência.
            ServerMessage::ServerIconImageChanged { icone } => {
                self.icone_animado = *icone;
                changed.server = true;
            }

            // A escolha do dono sobre a aparência pública (protocolo 20).
            ServerMessage::AparenciaPublicaDefinida { publica } => {
                self.aparencia_publica = Some(*publica);
                changed.server = true;
            }
            // A resposta ao pedido de aparência é da conversa de antes da
            // sessão (ADR 0080): uma sessão nunca a recebe.
            ServerMessage::AparenciaPublica { .. } => {}

            // A imagem de alguém.
            //
            // Guardada num mapa por pessoa, e **não num campo de `Person`**,
            // porque `Person` é reconstruído a cada `PersonJoined` — quem sai
            // de uma sala e entra noutra vira uma linha nova, e a imagem
            // sobreviveria por acidente ou não sobreviveria de jeito nenhum,
            // conforme a ordem dos quadros. O mapa é por conta e dura o que a
            // sessão durar.
            //
            // `None` **apaga a entrada** em vez de guardar um `None`: quem
            // tirou a imagem não tem imagem, e um mapa que cresce com ausências
            // é um mapa que só cresce.
            // Alguém trocou de nome.
            //
            // **Só o roster muda.** O histórico guarda o apelido de quando cada
            // mensagem foi escrita, e é decisão de produto que continue
            // mostrando aquele: um histórico reescrito é um em que uma conversa
            // passa a citar um nome que ninguém usava quando ela aconteceu.
            ServerMessage::PersonRenamed { person, nickname } => {
                // Os assentos guardam identificadores; quem guarda o nome é o
                // mapa de pessoas. Um lugar só para trocar, que é o que impede
                // um roster com dois nomes para a mesma conta.
                if let Some(pessoa) = self.people.get_mut(person) {
                    pessoa.nickname.clone_from(nickname);
                }
                // E no FORA DO AR, que é onde quem renomeou fora do ar aparece.
                if let Some(apelido) = self.membros.get_mut(person) {
                    apelido.clone_from(nickname);
                    changed.membros = true;
                }
                if let Some(apelido) = self
                    .membros_chegando
                    .as_mut()
                    .and_then(|chegando| chegando.get_mut(person))
                {
                    apelido.clone_from(nickname);
                }
                changed.roster = true;
            }

            ServerMessage::PersonIconChanged { person, icon } => {
                match icon {
                    Some(bytes) => {
                        self.person_icons.insert(*person, bytes.clone());
                    }
                    None => {
                        self.person_icons.remove(person);
                    }
                }
                changed.roster = true;
            }

            // Somebody with the permission moved this connection.
            //
            // The same bookkeeping [`Self::enter_voice_room`] does when *this* client
            // asks, and it has to be here as well as there: entering a voice room is
            // recorded on the way out, when the client sends the request, and a
            // move is a voice room this client never asked for. Without this the
            // person is drawn in the room they left, sending voice into it,
            // reading its roster.
            //
            // The sentence that says it happened arrives separately, as an
            // `Alert` carrying `MovedByOperator`. Two frames rather than one
            // because they are two different things: this is where the connection is,
            // that is what the person should be told, and only the shell knows
            // how to say the second.
            // O assento já andou, pela porta de `crate::assento` no começo de
            // `apply`: a mudança é do servidor, e não um pedido no ar.
            ServerMessage::MovedToVoiceRoom { .. } => {
                changed.roster = true;
            }

            // **Um lugar na chamada** (protocolo 20). O assento, quando este
            // aparelho foi tirado, já saiu pela porta de `crate::assento` no
            // começo de `apply` — e é por lá que o motor do enlace também
            // esquece a sala, para não a refazer numa reconexão e tomar a
            // chamada de volta sem ninguém pedir.
            ServerMessage::ChamadaNoutroAparelho {
                voice_room,
                aparelho,
                tirou_esta,
            } => {
                self.chamada_noutro_aparelho = voice_room.map(|voice_room| ChamadaNoutroAparelho {
                    voice_room,
                    aparelho: aparelho.clone(),
                });
                if *tirou_esta {
                    self.chamada_tirada = *voice_room;
                }
                changed.roster = true;
            }

            // A room somebody destroyed. Dropped rather than marked, because
            // there is nothing left for a mark to be about: the confirmation in
            // front of the verb promised destruction, and a client that kept
            // the row greyed out would be the one screen in the product still
            // claiming the room is there.
            //
            // The seats go with it. Whoever was inside was turned out by the
            // server, which announces each of them as a `PersonLeft` — but the
            // announcement is per person and this map is per voice room, so a voice room
            // whose last `PersonLeft` was lost to a reconnection would leave
            // people seated in a room nobody can see. Clearing it here needs no
            // announcement to be complete.
            ServerMessage::VoiceRoomDeleted { voice_room } => {
                let before = self.voice_rooms.len();
                self.voice_rooms.retain(|known| known.id != *voice_room);
                self.seats.remove(voice_room);
                self.fora_da_chamada = self
                    .fora_da_chamada
                    .filter(|fora| fora.voice_room != *voice_room);
                // Quem estava nela não é movido para lugar nenhum, e já saiu
                // dela pela porta de `crate::assento`, no começo de `apply`:
                // escolher outra sala para alguém seria pô-lo numa conversa que
                // ele nunca pediu.
                changed.channels = self.voice_rooms.len() != before;
                changed.roster = true;
            }

            // The same, and the messages go too. A Channel that is gone leaves no
            // conversation behind: keeping what was drawn would leave the last
            // page of a destroyed Channel readable under the heading of whatever
            // the shell shows next.
            ServerMessage::ChannelDeleted { channel } => {
                let before = self.channels.len();
                self.channels.retain(|known| known.id != *channel);
                changed.channels = self.channels.len() != before;
                // A conversa do canal apagado sai **sempre**, e não só quando
                // ele era o canal aberto: com as mensagens guardadas por canal,
                // deixá-las ali seria guardar para sempre a última página de um
                // canal que já não existe — e ela voltaria a aparecer se alguém
                // criasse outro canal com o mesmo número.
                changed.messages = self.mensagens.remove(channel).is_some();
                self.lidas_ate.remove(channel);
                self.pendentes
                    .retain(|pendente| pendente.channel != *channel);
                if self.current_channel == Some(*channel) {
                    self.current_channel = None;
                    changed.messages = true;
                }
            }

            // An answer to a question, and nothing about the room. It is read
            // where it was asked for — the shell holds it only as long as the
            // box it fills is open — so folding it into the room would be
            // storing a number whose whole value is being fresh.
            ServerMessage::ChannelWeighed { .. } => {}

            // ---- compartilhamento de tela ----
            //
            // O servidor manda `ScreenShareStarted` a **todo** mundo da sala de voz, quem
            // compartilha incluído: quem compartilha precisa do `ScreenId` para
            // poder abrir o fluxo, e todo o resto precisa saber que um fluxo
            // vem aí em vez de descobrir sendo entregue um.
            //
            // E manda de novo a quem **entra** numa sala de voz que já tem transmissão.
            // É por isso que aqui não há caso especial nenhum: chegar depois e
            // estar lá desde o começo são a mesma mensagem, e um cliente que
            // tratasse os dois de maneiras diferentes teria duas maneiras de
            // errar.
            ServerMessage::ScreenShareStarted {
                voice_room,
                person,
                screen,
            } => {
                // A contagem sobrevive ao reenvio, e é por isso que ela é lida
                // antes de inserir: o servidor manda `ScreenShareStarted` de novo
                // a **cada** pessoa que entra numa sala de voz que já transmite, e
                // zerar ali faria a interface piscar «0 assistindo» e o teto
                // subir por um instante — justamente no instante em que a sala
                // acabou de crescer. O `ScreenViewers` que vem atrás corrige o
                // número; o que ele não corrige é o teto que já saiu.
                let espectadores = self.telas.get(screen).map_or(0, |tela| tela.espectadores);
                self.telas.insert(
                    *screen,
                    Tela {
                        espectadores,
                        voice_room: *voice_room,
                        person: *person,
                        screen: *screen,
                    },
                );
                changed.telas = true;
            }
            // Quantas pessoas estão recebendo, que é o N do §5.1.
            //
            // Endereçado pela `ScreenId`, que agora é também a chave do mapa: um
            // `ScreenViewers` atrasado de uma transmissão que já acabou não acha
            // ninguém e não reescreve nada.
            ServerMessage::ScreenViewers { tela, quantos } => {
                if let Some(viva) = self.telas.get_mut(tela) {
                    if viva.espectadores != *quantos {
                        viva.espectadores = *quantos;
                        changed.telas = true;
                    }
                }
            }
            // A subida de quem hospeda. **Zero é ausência, nunca zero bits.**
            //
            // A tradução acontece aqui, na entrada, e em nenhum outro lugar: é
            // o que faz o resto do produto poder ler
            // `caminho_de_quem_hospeda_bps` sem lembrar do sentinela. A
            // bandeira é `telas` e não `telemetry` porque o que se mexe com
            // isto é o painel da tela — o teto, e a frase que explica por que
            // ele apertou (§5.1) —, e não os números de RTT e perda que a
            // telemetria desenha.
            // O uso justo (protocolo 18): altura zero é livre.
            ServerMessage::TetoDaTela {
                altura,
                quadros,
                ate,
            } => {
                let teto = (*altura != 0).then_some(TetoDaTela {
                    altura: *altura,
                    quadros: *quadros,
                    ate: *ate,
                });
                if self.teto_da_tela != teto {
                    self.teto_da_tela = teto;
                    changed.telas = true;
                }
            }
            ServerMessage::HostUplink { bps } => {
                let medido = (*bps != 0).then_some(*bps);
                if self.caminho_de_quem_hospeda_bps != medido {
                    self.caminho_de_quem_hospeda_bps = medido;
                    changed.telas = true;
                }
            }
            // Sem motivo, e o §3.6 explica por quê: as duas maneiras de acabar
            // — alguém apertou parar, ou quem mandava sumiu — já se distinguem
            // por tudo o mais que acontece. Quem foi embora produz um
            // `PersonLeft`; quem continua na sala parou de propósito.
            ServerMessage::ScreenShareStopped { voice_room, screen } => {
                // Conferido antes de tirar: um `ScreenShareStopped` atrasado de
                // uma transmissão anterior não pode apagar a que começou
                // depois. As mensagens chegam em ordem no fluxo de controle,
                // mas o `ScreenId` é o que torna essa garantia verificável em
                // vez de assumida.
                if self
                    .telas
                    .get(screen)
                    .is_some_and(|tela| tela.voice_room == *voice_room)
                {
                    self.telas.remove(screen);
                    changed.telas = true;
                }
            }
            // Só chega a quem está compartilhando.
            ServerMessage::KeyFrameRequested { screen, person } => {
                self.chave_pedida = Some(ChavePedida {
                    screen: *screen,
                    person: *person,
                });
                changed.telas = true;
            }

            // Quanto da nossa voz não chega. Só o servidor pode medi-la, e
            // ele a manda só para quem a produziu. Ver o ADR 0036.
            ServerMessage::UplinkLoss { fraction } => {
                self.perda_de_subida = Some(*fraction);
                changed.telemetry = true;
            }

            // Consumed by the handshake and by the round-trip measurement, both
            // of which are over before any shell is watching.
            //
            // O `Tocando` também é do aperto de mão, o da sala pessoal: chega
            // antes do `Session`, e quem o lê é quem liga, na fase de chamar
            // (a F7 da 0.16). Uma sessão não tem o que fazer com ele.
            ServerMessage::Challenge { .. } | ServerMessage::Tocando { .. } => {}

            // A cerca do histórico: o `Pong` do `Ping` que saiu logo atrás do
            // `FetchHistory` chega depois da página inteira, e daqui em diante
            // o que chega neste canal é conversa. Qualquer outro `Pong` não é
            // desta camada.
            ServerMessage::Pong { timestamp } => {
                if let Some(canal) = crate::volta::canal_do_carimbo_do_historico(*timestamp) {
                    self.historico_no_ar.remove(&canal);
                }
            }

            // **A lista de banidos** (protocolo 13), só para quem pediu e pode
            // banir. Em partes, no padrão de `Membros`: só vale inteira na
            // `ultima`, e uma parte sem ela não troca a lista anterior.
            ServerMessage::Banidos { banidos, ultima } => {
                self.banidos_chegando
                    .get_or_insert_with(Vec::new)
                    .extend(banidos.iter().cloned());
                if *ultima {
                    self.banidos = self.banidos_chegando.take().unwrap_or_default();
                    changed.banidos = true;
                }
            }

            // O FORA DO AR (D-fio-4, P6). A lista chega em partes de até 256,
            // e só vale inteira no `fim`: uma parte sem ele não troca a lista
            // anterior, que é o que a volta de uma queda reenvia sem o grupo
            // piscar vazio.
            // A marca «entrou pela ponte de Maria» (protocolo 14, ADR 0074).
            ServerMessage::PelaPonte { pessoa, ponte } => {
                match ponte {
                    Some(nome) => {
                        self.pontes.insert(*pessoa, nome.clone());
                    }
                    None => {
                        self.pontes.remove(pessoa);
                    }
                }
                changed.roster = true;
            }
            ServerMessage::IdentidadeApresentada { pessoa, base, tag } => {
                self.identidades_apresentadas
                    .insert(pessoa.get(), (base.clone(), tag.clone()));
                changed.roster = true;
                changed.membros = true;
            }
            ServerMessage::Membros { membros, fim } => {
                let chegando = self.membros_chegando.get_or_insert_with(BTreeMap::new);
                for membro in membros {
                    chegando.insert(membro.id, membro.nickname.clone());
                }
                if *fim {
                    self.membros = self.membros_chegando.take().unwrap_or_default();
                    changed.roster = true;
                    changed.membros = true;
                }
            }
            ServerMessage::MembroNovo { membro } => {
                self.membros.insert(membro.id, membro.nickname.clone());
                changed.roster = true;
                changed.membros = true;
                // Quem voltou a ser membro saiu da lista de banidos: é assim
                // que a lista de quem **não** pediu o desbanimento se corrige
                // (quem pediu recebe a lista inteira de novo).
                let antes = self.banidos.len();
                self.banidos.retain(|banido| banido.person != membro.id);
                changed.banidos = self.banidos.len() != antes;
            }
            ServerMessage::MembroBanido { person } => {
                self.membros.remove(person);
                if let Some(chegando) = self.membros_chegando.as_mut() {
                    chegando.remove(person);
                }
                changed.roster = true;
                changed.membros = true;
            }

            // Os certificados curtos do celular (ADR 0057). O desktop não abre
            // `h3`; quem guarda estes hashes é quem monta link para o celular,
            // e isso é da F4.
            ServerMessage::HashesDoNavegador { .. } => {}

            // A API 6 de MODs (rascunho da F3, §14): o aviso da metade de
            // servidor às janelas é entregue pela ponte (`seele-ffi`), e não
            // mora aqui.
            ServerMessage::ModAviso { .. } => {}

            // **O perfil público nativo** (0.19, protocolo 12). `Perfis` chega em
            // partes depois do `Session`, no padrão de `Membros`: o mapa só é
            // trocado na `ultima`. `PerfilMudou` troca um perfil e, se é o
            // desta pessoa, tira da pendência o lado que ganhou imagem.
            ServerMessage::Perfis { parte, ultima } => {
                let chegando = self.perfis_chegando.get_or_insert_with(BTreeMap::new);
                for perfil in parte {
                    chegando.insert(perfil.pessoa, perfil.clone());
                }
                if *ultima {
                    self.perfis = self.perfis_chegando.take().unwrap_or_default();
                    self.perfis_marca = self.perfis_marca.wrapping_add(1);
                    changed.perfis = true;
                }
            }
            ServerMessage::PerfilMudou(perfil) => {
                if Some(perfil.pessoa) == self.me {
                    self.pendencia_do_perfil.retain(|lado| match lado {
                        seele_proto::perfil::LadoDoPerfil::Foto => perfil.foto.is_none(),
                        seele_proto::perfil::LadoDoPerfil::Capa => perfil.capa.is_none(),
                    });
                }
                self.perfis.insert(perfil.pessoa, perfil.clone());
                self.perfis_marca = self.perfis_marca.wrapping_add(1);
                changed.perfis = true;
            }
            // O selo do perfil (protocolo 18): guardado como veio; `None` o
            // tira. Conferido só por quem desenha.
            ServerMessage::SeloDoMembro { pessoa, selo } => {
                let antes = self.selos.get(pessoa).cloned();
                match selo {
                    Some(selo) => {
                        self.selos.insert(*pessoa, selo.clone());
                    }
                    None => {
                        self.selos.remove(pessoa);
                    }
                }
                if antes.as_ref() != selo.as_ref() {
                    self.perfis_marca = self.perfis_marca.wrapping_add(1);
                    changed.perfis = true;
                }
            }
            ServerMessage::PerfilRecusado { motivo, campos } => {
                self.recusas_de_perfil.push(RecusaDoPerfil {
                    motivo: *motivo,
                    campos: campos.clone(),
                });
                changed.recusa_de_perfil = true;
            }
            // O dono muda os MODs à distância (protocolo 19): o desfecho espera
            // na fila até a casca ouvi-lo.
            ServerMessage::ConjuntoDeModsDefinido { identidade } => {
                self.desfechos_do_conjunto
                    .push(DesfechoDoConjunto::Definido {
                        identidade: identidade.clone(),
                    });
                changed.conjunto_de_mods = true;
            }
            ServerMessage::ConjuntoDeModsRecusado {
                motivo,
                mod_id,
                atual,
            } => {
                self.desfechos_do_conjunto
                    .push(DesfechoDoConjunto::Recusado {
                        motivo: *motivo,
                        mod_id: mod_id.clone(),
                        atual: atual.clone(),
                    });
                changed.conjunto_de_mods = true;
            }
            ServerMessage::PendenciaDoPerfil { faltou } => {
                self.pendencia_do_perfil.clone_from(faltou);
                changed.perfis = true;
            }

            // **O tema do servidor** (rascunho da API 6, §9; tarefa 17d da F3):
            // guardado como veio, inclusive o `None`, que o tira. A casca o
            // aplica antes de desenhar a sessão — o `server` é a flag dela: o
            // tema é a cara do servidor, como o nome e o ícone.
            ServerMessage::TemaMudou { tema } => {
                self.tema.clone_from(tema);
                changed.server = true;
            }

            // Decisão da Task 8, e não mais andaime: nada, de propósito.
            //
            // Quem age nestas duas mensagens é o `enlace::Motor` —
            // `Motor::assistir_por_par` disca para o par que `AssistaTelaPor`
            // aponta (e cai para o servidor sem drama se ele não vier);
            // `Motor::servir_par` passa a atender e disca de volta quando
            // chega `SirvaTelaPara`. O `Motor` vê a mesma mensagem **antes**
            // dela chegar aqui: `Motor::rodar` chama `a_tela_ouviu` e só depois
            // manda o `Aviso::Mensagem` que a casca funde neste `Room` (ver
            // `crates/seele-ffi/src/lib.rs::fold`).
            //
            // E o `Room` não tem o que fazer com elas mesmo tendo a vez: ele é
            // o que se sabe do **servidor** para a interface desenhar — a
            // sala, quem está nela, quem compartilha o quê —, e de qual par
            // serve qual tela não há nada aí que a interface precise mostrar.
            // A transmissão continua sendo a mesma `ScreenId` de antes; de
            // onde os bytes vêm — servidor ou par — é detalhe de transporte
            // que `ComoChegou` e `ParLigado` guardam do lado do `enlace`, e
            // nunca precisou de campo no roster. Por isso nenhum braço muda
            // `changed`: não é a mesma omissão do andaime — aquele calava uma
            // mensagem que ninguém tratava; esta é dita e decidida.
            ServerMessage::SirvaTelaPara { .. } | ServerMessage::AssistaTelaPor { .. } => {}

            // O mesmo para a faixa de RTP de uma transmissão (ADR 0067): é do
            // transporte, e quem a lê é o motor do núcleo, que liga a faixa ao
            // palco. O estado da sala não muda.
            ServerMessage::TelaPorMidia { .. } | ServerMessage::FimDaTelaPorMidia { .. } => {}

            // E para a nuvem (protocolo 15, desenho «tela pela nuvem»): a
            // negociação da segunda conexão, a chave do grupo e o estado da
            // nuvem são do transporte, e quem os lê é a conexão da nuvem do
            // núcleo (onda 2). Se a interface vier a mostrar «pela nuvem», é
            // ela quem decide onde guardar; até lá, o estado da sala não muda.
            ServerMessage::NuvemAberta { .. }
            | ServerMessage::NuvemPublicada { .. }
            | ServerMessage::NuvemAssinar { .. }
            | ServerMessage::NuvemFechou { .. }
            | ServerMessage::ChaveDoGrupo { .. }
            | ServerMessage::NuvemLigada
            | ServerMessage::NuvemDesligada { .. }
            | ServerMessage::NuvemSuaVez => {}
            // O servidor cego (ADR 0076): o estado, a recusa, o convite e o
            // remetente vão à sala; o chaveiro, só num `Room` armado (a
            // feature `cego`). Ver `crate::sala_cega`.
            ServerMessage::CegoEstado { .. }
            | ServerMessage::CegoChaves { .. }
            | ServerMessage::CegoGire { .. }
            | ServerMessage::CegoFaltaChave { .. }
            | ServerMessage::CegoEnvelopeDoConvite { .. }
            | ServerMessage::CegoConviteCriado { .. }
            | ServerMessage::CegoRemetente { .. }
            | ServerMessage::CegoRecusado { .. }
            | ServerMessage::CegoLista { .. } => {
                let cego = self.dobrar_cego(message);
                changed.server |= cego.server;
                changed.messages |= cego.messages;
                changed.notice |= cego.notice;
            }
            // As reservas do importador (ADR 0077) nunca chegam: o `decode`
            // as recusa.
            ServerMessage::ReservadoAoImportador86 => {}

            // O anúncio de MODs não chega aqui, e é por construção: ele
            // acontece **dentro do aperto de mão**, antes de existir sessão —
            // ver `client::handshake`. Um `Room` só existe depois do `Session`,
            // e quem recebesse este quadro já teria entrado, que é o oposto do
            // que o ADR 0045 pede.
            //
            // Dito e decidido, e não calado: se um servidor o mandar depois da
            // entrada, não há o que absorver, e o roster não muda.
            ServerMessage::ModsExigidos { .. } => {}
            ServerMessage::ModReply { .. } => {}

            // As plataformas dos MODs (protocolo 12) vêm **imediatamente antes**
            // do anúncio, no aperto de mão, e valem para o aceite — quem as lê é
            // `client::concluir`. Pela mesma razão do anúncio, não chegam a um
            // `Room`; dito e decidido: se um servidor as mandar depois da
            // entrada, a casca já decidiu o que baixar e não há o que absorver.
            ServerMessage::PlataformasDosMods { .. } => {}

            // O túnel de jogo (protocolo 12). Quem o trata é o motor do enlace
            // (`seele-core::tunel`), que lê estas mensagens antes de a sala as
            // ver; o `Room` não tem estado de túnel para dobrar. Calado de
            // propósito, e não por esquecimento.
            ServerMessage::TunelConcedido { .. }
            | ServerMessage::TunelRecusado { .. }
            | ServerMessage::SirvaTunelPara { .. }
            | ServerMessage::AlcanceTunelPor { .. }
            | ServerMessage::TunelEncerrado { .. }
            | ServerMessage::TunelRetirado { .. } => {}

            // A máquina de jogo (API 8 parte 3). Quem a trata é o motor do
            // enlace (`seele-core::enlace`, `a_maquina_ouviu`), que **consome**
            // as três antes de a sala as ver: o pedido vira aviso próprio da
            // casca (ou recusa, sem tela), e o aviso e a dispensa também. No
            // navegador, `seele-web::ligacao` recusa o pedido com `SoNoApp` e
            // nem o dobra.
            //
            // Dito e decidido, e não calado: o `Room` é o que a interface
            // desenha da sala, e se uma máquina roda neste computador não é
            // estado da sala de ninguém. Se uma delas chegar aqui, não há o
            // que absorver, e o roster não muda.
            ServerMessage::PedidoDeMaquina { .. }
            | ServerMessage::AvisoParaMaquina { .. }
            | ServerMessage::MaquinaDispensada { .. } => {}
        }

        changed
    }

    fn absorb_state(&mut self, state: &PersonState) {
        let person = self.people.entry(state.person).or_insert_with(|| {
            Person::new(state.person, format!("pessoa {}", state.person.0), None)
        });
        person.muted = state.muted;
        person.total_isolation = state.total_isolation;
        person.speaking = state.speaking;
        person.signal = state.signal;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seele_proto::control::{
        AlertReason, AlertSeverity, DisconnectReason, PersonProfile, Presence, Telemetry,
    };
    use seele_proto::ids::{ScreenId, SessionId};

    const VOICE_ROOM: VoiceRoomId = VoiceRoomId(1);
    const CHANNEL: ChannelId = ChannelId(1);

    fn session() -> ServerMessage {
        ServerMessage::Session {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: vec![VoiceRoomInfo {
                id: VOICE_ROOM,
                name: "SALA-01 CENTRAL".into(),
                limit: 20,
                password_required: false,
                channel: Some(CHANNEL),
            }],
            channels: vec![ChannelInfo {
                id: CHANNEL,
                name: "geral".into(),
            }],
            roles: Vec::new(),
            permissions: Vec::new(),
        }
    }

    /// **Um lugar na chamada** (protocolo 20): o `Room` guarda a chamada da
    /// conta noutro aparelho para a casca perguntar, e a sala de onde este foi
    /// tirado para ela dizer «Voltar para cá».
    #[test]
    fn a_chamada_noutro_aparelho_chega_ao_retrato_e_sai_quando_acaba() {
        let mut room = Room::new();
        room.apply(&session());
        let informada = ServerMessage::ChamadaNoutroAparelho {
            voice_room: Some(VOICE_ROOM),
            aparelho: "app no Mac".into(),
            tirou_esta: false,
        };
        assert!(room.apply(&informada).roster);
        assert_eq!(
            room.chamada_noutro_aparelho,
            Some(ChamadaNoutroAparelho {
                voice_room: VOICE_ROOM,
                aparelho: "app no Mac".into()
            })
        );
        assert_eq!(room.chamada_tirada, None);
        // Pedir a entrada não apaga a do outro: o servidor ainda pode recusar.
        room.enter_voice_room(VOICE_ROOM);
        assert!(room.chamada_noutro_aparelho.is_some());
        // O servidor diz que a conta não está mais noutro aparelho.
        room.apply(&ServerMessage::ChamadaNoutroAparelho {
            voice_room: None,
            aparelho: String::new(),
            tirou_esta: false,
        });
        assert_eq!(room.chamada_noutro_aparelho, None);
    }

    #[test]
    fn tirado_da_chamada_o_room_sai_da_sala_e_lembra_de_onde() {
        let mut room = Room::new();
        room.apply(&session());
        room.enter_voice_room(VOICE_ROOM);
        room.apply(&ServerMessage::ChamadaNoutroAparelho {
            voice_room: Some(VOICE_ROOM),
            aparelho: "navegador".into(),
            tirou_esta: true,
        });
        assert_eq!(
            room.current_voice_room, None,
            "o aparelho tirado ficou na sala"
        );
        assert_eq!(room.chamada_tirada, Some(VOICE_ROOM));
        assert!(room.dispensar_a_chamada_tirada());
        assert_eq!(room.chamada_tirada, None);
        assert!(!room.dispensar_a_chamada_tirada());
        // «Voltar para cá» entra de novo, e o aviso some.
        room.apply(&ServerMessage::ChamadaNoutroAparelho {
            voice_room: Some(VOICE_ROOM),
            aparelho: "navegador".into(),
            tirou_esta: true,
        });
        room.enter_voice_room(VOICE_ROOM);
        assert_eq!(room.chamada_tirada, None);
        assert_eq!(room.current_voice_room, Some(VOICE_ROOM));
    }

    fn joined(id: u64, nickname: &str) -> ServerMessage {
        ServerMessage::PersonJoined {
            voice_room: VOICE_ROOM,
            profile: PersonProfile {
                id: PersonId(id),
                nickname: nickname.into(),
                roles: Vec::new(),
                material_e2ee: None,
            },
            ssrc: Ssrc(u32::try_from(id * 10).expect("ssrc")),
        }
    }

    /// Uma mensagem, com o apelido de quem a escreveu **no instante em que a
    /// escreveu** — que é o que o servidor grava e manda.
    ///
    /// O nome vinha como `pessoa {author}` e o `Room` o trocava pelo do roster.
    /// Aquilo escondia o que este campo é: desde o `SetNickname` da 0.9.0 o
    /// apelido de uma conta muda, e a mensagem guarda o de então. Uma fixture
    /// que manda um nome que ninguém usa testa o caminho errado.
    fn dito_por(id: u64, author: u64, apelido: &str, body: &str) -> ServerMessage {
        ServerMessage::MessageReceived {
            channel: CHANNEL,
            id: MessageId(id),
            author: PersonId(author),
            author_nickname: apelido.into(),
            // Deliberately unrelated to the id: the server's clock can tie or
            // go backwards across a restart, and ordering must not depend on it.
            at_seconds: 1_700_000_000 - i64::try_from(id).expect("at"),
            body: body.into(),
            replies_to: None,
            client_message_id: None,
            attachment: None,
        }
    }

    /// O mesmo, quando o nome de quem falou não é o assunto do teste.
    fn said(id: u64, author: u64, body: &str) -> ServerMessage {
        dito_por(id, author, &format!("pessoa {author}"), body)
    }

    fn room() -> Room {
        let mut room = Room::new();
        room.apply(&session());
        room.enter_voice_room(VOICE_ROOM);
        room.open_channel(CHANNEL);
        room
    }

    /// Alguém conectado a este servidor agora.
    fn presente(id: u64, nickname: &str) -> ServerMessage {
        ServerMessage::PersonPresent {
            profile: PersonProfile {
                id: PersonId(id),
                nickname: nickname.into(),
                roles: Vec::new(),
                material_e2ee: None,
            },
            ssrc: Ssrc(u32::try_from(id * 10).expect("ssrc")),
        }
    }

    fn membro(id: u64, nickname: &str) -> seele_proto::control::Membro {
        seele_proto::control::Membro {
            id: PersonId(id),
            nickname: nickname.into(),
        }
    }

    fn fora(lista: &[(u64, &str)]) -> Vec<(PersonId, String)> {
        lista
            .iter()
            .map(|(id, apelido)| (PersonId(*id), (*apelido).to_owned()))
            .collect()
    }

    /// **O FORA DO AR** (P6 do plano F1b; D-fio-4): quem é membro do servidor e
    /// não está conectado agora. Quem está conectado não aparece nele, nem quem
    /// abriu esta sessão.
    #[test]
    fn fora_do_ar_e_quem_e_membro_e_nao_esta_conectado() {
        let mut room = room();
        room.apply(&presente(3, "ana"));
        let mudou = room.apply(&ServerMessage::Membros {
            membros: vec![membro(3, "ana"), membro(4, "bruno"), membro(7, "eu")],
            fim: true,
        });
        assert!(
            mudou.roster,
            "a lista de membros chegou e ninguém foi avisado"
        );
        assert_eq!(
            room.fora_do_ar(),
            fora(&[(4, "bruno")]),
            "o FORA DO AR mostra quem está conectado, ou quem abriu esta sessão"
        );
    }

    /// A lista chega em partes, e só vale inteira no `fim`. Uma parte sem `fim`
    /// não esvazia a anterior: a volta de uma queda reenvia a lista, e o grupo
    /// não pode piscar vazio enquanto ela chega.
    #[test]
    fn uma_parte_sem_fim_nao_troca_a_lista_e_as_partes_somam() {
        let mut room = room();
        room.apply(&ServerMessage::Membros {
            membros: vec![membro(4, "bruno")],
            fim: true,
        });
        room.apply(&ServerMessage::Membros {
            membros: vec![membro(5, "carla")],
            fim: false,
        });
        assert_eq!(
            room.fora_do_ar(),
            fora(&[(4, "bruno")]),
            "uma parte sem `fim` trocou a lista que estava inteira"
        );
        room.apply(&ServerMessage::Membros {
            membros: vec![membro(6, "davi")],
            fim: true,
        });
        assert_eq!(
            room.fora_do_ar(),
            fora(&[(5, "carla"), (6, "davi")]),
            "as partes não somaram, ou a lista velha sobreviveu ao `fim` da nova"
        );
    }

    #[test]
    fn membro_novo_entra_banido_sai_e_o_nome_novo_vale_fora_do_ar() {
        let mut room = room();
        room.apply(&ServerMessage::Membros {
            membros: vec![membro(4, "bruno")],
            fim: true,
        });
        room.apply(&ServerMessage::MembroNovo {
            membro: membro(5, "carla"),
        });
        room.apply(&ServerMessage::PersonRenamed {
            person: PersonId(4),
            nickname: "bruno lima".into(),
        });
        assert_eq!(
            room.fora_do_ar(),
            fora(&[(4, "bruno lima"), (5, "carla")]),
            "o membro novo não entrou, ou o nome novo não chegou ao FORA DO AR"
        );
        room.apply(&ServerMessage::MembroBanido {
            person: PersonId(4),
        });
        assert_eq!(
            room.fora_do_ar(),
            fora(&[(5, "carla")]),
            "quem foi banido continua no FORA DO AR"
        );
    }

    #[test]
    fn the_session_message_fills_in_the_server_and_the_channels() {
        let mut room = Room::new();
        let changed = room.apply(&session());

        assert!(changed.channels);
        assert_eq!(room.server, "Casa");
        assert_eq!(room.voice_rooms.len(), 1);
        assert_eq!(room.channels.len(), 1);
        assert_eq!(room.me, Some(PersonId(7)));
    }

    #[test]
    fn the_person_is_seated_in_their_own_roster() {
        // The server announces arrivals to everybody else, so nothing on the
        // wire ever names this client to itself. The one person missing from
        // the roster would be the person reading it.
        let mut room = Room::new();
        let info = SessionInfo {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: Vec::new(),
            permissions: Vec::new(),
        };
        room.adopt(&info, "marcela");
        room.enter_voice_room(VOICE_ROOM);

        let names: Vec<&str> = room
            .current_roster()
            .map(|person| person.nickname.as_str())
            .collect();
        assert_eq!(names, ["marcela"]);
    }

    #[test]
    fn moving_between_voice_rooms_does_not_leave_a_copy_behind() {
        let mut room = room();
        room.enter_voice_room(VoiceRoomId(2));

        assert_eq!(room.roster(VOICE_ROOM).count(), 0);
        assert_eq!(room.roster(VoiceRoomId(2)).count(), 1);
    }

    #[test]
    fn a_person_who_leaves_keeps_their_name_for_what_they_already_said() {
        // Dropping the name with the person would turn every channel they wrote
        // into "pessoa 3" the moment they close their client.
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        // Com o apelido de verdade, que é o que o servidor grava e manda. O
        // `said` genérico só serve onde o nome de quem falou não é o assunto.
        room.apply(&dito_por(1, 3, "marcela", "verificando harmônicos"));
        room.apply(&ServerMessage::PersonLeft {
            voice_room: VOICE_ROOM,
            person: PersonId(3),
        });

        assert_eq!(room.current_roster().count(), 1, "only us should be left");
        assert_eq!(room.name_of(PersonId(3)), "marcela");
        assert_eq!(room.mensagens_ativas()[0].author_nickname, "marcela");
    }

    #[test]
    fn trocar_de_nome_nao_reescreve_o_que_ja_foi_dito() {
        // **A decisão de quem desenha o produto, em 2026-09-01:** o histórico
        // mantém o nome antigo.
        //
        // O contrário — o roster vencendo — reescreveria o passado: toda
        // mensagem antiga passaria a mostrar o nome de hoje, e uma conversa em
        // que alguém foi chamado pelo nome antigo ficaria citando alguém que
        // não aparece nela.
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        room.apply(&dito_por(1, 3, "marcela", "olá"));

        let mudou = room.apply(&ServerMessage::PersonRenamed {
            person: PersonId(3),
            nickname: "marcela lima".into(),
        });

        assert!(mudou.roster, "o roster mudou e ninguém foi avisado");
        assert_eq!(
            room.name_of(PersonId(3)),
            "marcela lima",
            "o roster tem o nome novo"
        );
        assert_eq!(
            room.mensagens_ativas()[0].author_nickname,
            "marcela",
            "o que já foi dito passou a citar um nome que não existia quando foi dito"
        );

        // E o que ela disser **depois** sai com o nome novo, porque é o
        // servidor que carimba cada mensagem ao publicá-la.
        room.apply(&dito_por(2, 3, "marcela lima", "de novo"));
        assert_eq!(room.mensagens_ativas()[1].author_nickname, "marcela lima");
    }

    #[test]
    fn the_same_message_arriving_twice_is_stored_once() {
        // A history fetch that overlaps what is already on screen must not
        // double every channel in the overlap.
        let mut room = room();
        room.apply(&joined(3, "marcela"));

        let first = room.apply(&said(1, 3, "olá"));
        let second = room.apply(&said(1, 3, "olá"));

        assert!(first.messages);
        assert!(!second.messages, "a duplicate was reported as a change");
        assert_eq!(room.mensagens_ativas().len(), 1);
    }

    #[test]
    fn messages_end_up_in_the_servers_order_however_they_arrive() {
        // A page of history fetched after live messages landed would otherwise
        // sit underneath them, which reads as the past happening last.
        let mut room = room();
        room.apply(&said(10, 7, "recente"));
        room.apply(&said(2, 7, "antigo"));
        room.apply(&said(5, 7, "meio"));

        let bodies: Vec<&str> = room
            .mensagens_ativas()
            .iter()
            .map(|m| m.body.as_str())
            .collect();
        assert_eq!(bodies, ["antigo", "meio", "recente"]);
    }

    #[test]
    fn an_edit_rewrites_in_place_instead_of_appending() {
        let mut room = room();
        room.apply(&said(1, 7, "sync caiu"));
        let changed = room.apply(&ServerMessage::MessageEdited {
            channel: CHANNEL,
            id: MessageId(1),
            body: "sync voltou".into(),
        });

        assert!(changed.messages);
        assert_eq!(
            room.mensagens_ativas().len(),
            1,
            "the edit appended a second channel"
        );
        assert_eq!(room.mensagens_ativas()[0].body, "sync voltou");
        assert!(room.mensagens_ativas()[0].edited);
    }

    #[test]
    fn editing_something_not_on_screen_changes_nothing() {
        let mut room = room();
        let changed = room.apply(&ServerMessage::MessageEdited {
            channel: CHANNEL,
            id: MessageId(99),
            body: "fantasma".into(),
        });

        assert!(!changed.messages);
        assert!(room.mensagens_ativas().is_empty());
    }

    #[test]
    fn a_removal_takes_the_message_off_the_screen() {
        let mut room = room();
        room.apply(&said(1, 7, "apagar isto"));
        let changed = room.apply(&ServerMessage::MessageRemoved {
            channel: CHANNEL,
            id: MessageId(1),
        });

        assert!(changed.messages);
        assert!(room.mensagens_ativas().is_empty());
    }

    #[test]
    fn our_own_messages_are_marked_as_ours() {
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        room.apply(&said(1, 3, "deles"));
        room.apply(&said(2, 7, "nosso"));

        assert!(!room.mensagens_ativas()[0].own);
        assert!(room.mensagens_ativas()[1].own);
    }

    #[test]
    fn a_message_carries_the_servers_clock_and_not_the_arrival_time() {
        // A page of history whose channels all claim to have been written the
        // moment the app opened has lost what makes it history.
        let mut room = room();
        room.apply(&said(1, 7, "olá"));
        assert_eq!(room.mensagens_ativas()[0].at_seconds, 1_700_000_000 - 1);
    }

    #[test]
    fn ordering_follows_the_id_and_not_the_clock() {
        // The server's wall clock can tie, and can go backwards across a
        // restart or an NTP step. Ids are monotonic; that is why they exist.
        let mut room = room();
        room.apply(&said(3, 7, "terceiro"));
        room.apply(&said(1, 7, "primeiro"));
        room.apply(&said(2, 7, "segundo"));

        let bodies: Vec<&str> = room
            .mensagens_ativas()
            .iter()
            .map(|m| m.body.as_str())
            .collect();
        assert_eq!(bodies, ["primeiro", "segundo", "terceiro"]);
    }

    #[test]
    fn a_message_from_somebody_never_introduced_is_still_kept() {
        let mut room = room();
        room.apply(&said(1, 99, "olá"));

        assert_eq!(room.mensagens_ativas().len(), 1);
        assert_eq!(room.mensagens_ativas()[0].author_nickname, "pessoa 99");
    }

    #[test]
    fn state_updates_reach_the_person_they_are_about() {
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        room.apply(&ServerMessage::PersonState(PersonState {
            person: PersonId(3),
            muted: true,
            total_isolation: false,
            speaking: true,
            presence: Presence::Available,
            signal: 42,
        }));

        let person = room.people.get(&PersonId(3)).expect("person");
        assert!(person.muted);
        assert!(person.speaking);
        assert_eq!(person.signal, 42);
    }

    #[test]
    fn an_unmeasured_sync_ratio_reads_as_zero_and_not_as_perfect() {
        // A hundred that nobody measured looks like an answer. A zero looks
        // like a question, which is what it is.
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        assert_eq!(room.people[&PersonId(3)].signal, 0);
    }

    #[test]
    fn trocar_de_canal_nao_mostra_a_conversa_do_outro() {
        // **O que este teste provava, e o que ele prova agora.**
        //
        // Provava que trocar de canal esvaziava a lista — o meio-conserto de um
        // defeito cuja outra metade ficava de pé: a lista era única, então o que
        // chegasse depois, de qualquer canal, voltava a se misturar.
        //
        // Agora prova as duas metades: o canal novo não mostra nada do antigo, e
        // o antigo **continua lá**. A segunda linha é a que o R02 comprou, e é
        // dela que as não lidas por canal vivem.
        let mut room = room();
        room.apply(&said(1, 7, "na linha 1"));
        room.open_channel(ChannelId(2));

        assert!(room.mensagens_ativas().is_empty());
        assert_eq!(room.current_channel, Some(ChannelId(2)));
        assert_eq!(
            room.mensagens_do_canal(CHANNEL).len(),
            1,
            "a conversa do canal anterior foi jogada fora ao trocar de canal"
        );
    }

    #[test]
    fn uma_mensagem_de_outro_canal_nao_entra_na_conversa_aberta() {
        // **R02, reproduzido no review e com o oráculo invertido.** A sonda
        // abria o canal 1, abria o canal 2, recebia texto do canal 1 e via essa
        // mensagem na lista que a janela desenha sob o título do canal 2.
        //
        // Reverter o mapa por canal — voltar a uma lista só — faz este teste
        // reprovar na primeira asserção.
        let mut room = room();
        room.open_channel(ChannelId(2));
        // Autor 3, e não 7: a pessoa desta sessão é a 7 — ver `session()` — e a
        // própria mensagem não é novidade para quem a escreveu.
        let changed = room.apply(&dito_no_canal(9, 3, CHANNEL, "isto é do canal 1"));

        assert!(
            room.mensagens_ativas().is_empty(),
            "uma mensagem do canal 1 apareceu sob o título do canal 2"
        );
        assert_eq!(room.current_channel, Some(ChannelId(2)));
        assert_eq!(
            room.mensagens_do_canal(CHANNEL)
                .iter()
                .map(|m| m.body.as_str())
                .collect::<Vec<_>>(),
            vec!["isto é do canal 1"],
            "a mensagem não foi guardada no canal dela"
        );
        assert!(
            changed.messages,
            "a casca não foi avisada: uma não lida existiria sem ninguém saber"
        );
        assert_eq!(
            room.nao_lidas(CHANNEL),
            1,
            "a contagem de não lidas não viu a mensagem do canal fechado"
        );
        assert_eq!(
            room.nao_lidas(ChannelId(2)),
            0,
            "o canal aberto tem não lidas"
        );
    }

    #[test]
    fn a_propria_mensagem_nao_conta_como_nao_lida() {
        // Uma não lida é notícia de outra pessoa. A própria já estava na tela de
        // quem a escreveu no instante em que ela foi escrita — contá-la faria o
        // canal aparecer com novidade por causa de alguém que acabou de sair
        // dele.
        let mut room = room();
        room.open_channel(ChannelId(2));
        // A pessoa desta sessão é a 7 — ver `session()`.
        room.apply(&dito_no_canal(9, 7, CHANNEL, "escrevi eu"));
        assert_eq!(
            room.nao_lidas(CHANNEL),
            0,
            "a mensagem que esta máquina escreveu contou como não lida"
        );
        room.apply(&dito_no_canal(10, 3, CHANNEL, "escreveu outra pessoa"));
        assert_eq!(room.nao_lidas(CHANNEL), 1);
    }

    #[test]
    fn marcar_lido_zera_a_contagem_e_a_seguinte_volta_a_contar() {
        let mut room = room();
        room.open_channel(ChannelId(2));
        room.apply(&dito_no_canal(9, 3, CHANNEL, "uma"));
        room.apply(&dito_no_canal(10, 3, CHANNEL, "duas"));
        assert_eq!(room.nao_lidas(CHANNEL), 2);

        room.marcar_lido(CHANNEL);
        assert_eq!(room.nao_lidas(CHANNEL), 0);

        room.apply(&dito_no_canal(11, 3, CHANNEL, "três"));
        assert_eq!(room.nao_lidas(CHANNEL), 1);
    }

    #[test]
    fn o_canal_aberto_nunca_tem_nao_lidas() {
        let mut room = room();
        room.apply(&dito_no_canal(9, 3, CHANNEL, "chegou"));
        assert_eq!(room.nao_lidas(CHANNEL), 0);
    }

    /// Uma mensagem dita num canal escolhido.
    fn dito_no_canal(id: u64, author: u64, channel: ChannelId, body: &str) -> ServerMessage {
        let ServerMessage::MessageReceived {
            id: message_id,
            author: pessoa,
            at_seconds,
            author_nickname,
            replies_to,
            client_message_id,
            attachment,
            ..
        } = dito_por(id, author, &format!("pessoa {author}"), body)
        else {
            unreachable!("dito_por devolve MessageReceived")
        };
        ServerMessage::MessageReceived {
            channel,
            id: message_id,
            author: pessoa,
            at_seconds,
            author_nickname,
            body: body.to_owned(),
            replies_to,
            client_message_id,
            attachment,
        }
    }

    #[test]
    fn opening_the_line_already_open_keeps_the_conversation() {
        // Re-entering the same Channel — a reconnection, a redraw — must not throw
        // the conversation away.
        let mut room = room();
        room.apply(&said(1, 7, "ainda aqui"));
        room.open_channel(CHANNEL);

        assert_eq!(room.mensagens_ativas().len(), 1);
    }

    #[test]
    fn telemetry_and_notices_are_reported_as_separate_changes() {
        // A shell that redraws the roster because the round trip moved is a
        // shell redrawing thirty times a second for nothing.
        let mut room = room();

        let changed = room.apply(&ServerMessage::Telemetry(Telemetry {
            rtt_ms: Some(38.0),
            jitter_ms: Some(12.0),
            loss_fraction: Some(0.002),
            subsystems: Vec::new(),
        }));
        assert!(changed.telemetry);
        assert!(!changed.roster);
        assert!(!changed.messages);

        let changed = room.apply(&ServerMessage::Alert {
            severity: AlertSeverity::Critical,
            reason: AlertReason::PermissionDenied,
            operator_text: None,
        });
        assert!(changed.notice);
        assert!(!changed.telemetry);
    }

    #[test]
    fn a_recusa_de_entrada_desfaz_o_assento_que_o_cliente_tinha_tomado_sozinho() {
        // O cliente se senta a si mesmo ao mandar `EnterVoiceRoom`, sem
        // esperar confirmação (ver `room()` acima). Quando o servidor
        // recusa — sala com senha errada, lotada, etc. — ele nunca chegou a
        // sentar ninguém e nunca vai anunciar `PersonLeft` de uma entrada que
        // não aconteceu. Sem desfazer aqui, a pessoa se vê sentada para
        // sempre numa sala que, do outro lado, não a tem.
        let mut room = room();
        assert_eq!(room.current_voice_room, Some(VOICE_ROOM));
        assert!(room
            .seats
            .get(&VOICE_ROOM)
            .is_some_and(|seats| seats.contains(&PersonId(7))));

        let changed = room.apply(&ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::VoiceRoomEntryRefused,
            operator_text: None,
        });

        assert!(changed.roster);
        assert_eq!(room.current_voice_room, None);
        assert!(!room
            .seats
            .get(&VOICE_ROOM)
            .is_some_and(|seats| seats.contains(&PersonId(7))));
    }

    /// A sessão da volta dentro da carência: o mesmo `ssrc` de [`session`],
    /// numa sessão de número maior — é como o servidor devolve um assento.
    fn sessao_resgatada() -> ServerMessage {
        let ServerMessage::Session {
            ssrc,
            person,
            server,
            voice_rooms,
            channels,
            roles,
            permissions,
            ..
        } = session()
        else {
            unreachable!("`session` é uma `Session`")
        };
        ServerMessage::Session {
            id: SessionId(2),
            person,
            ssrc,
            server,
            voice_rooms,
            channels,
            roles,
            permissions,
        }
    }

    /// O `Pong` do `Ping` que o motor manda atrás de cada pedido de entrada.
    fn entrada_decidida() -> ServerMessage {
        ServerMessage::Pong {
            // O `Pong` de um pedido mais novo que todos os destes testes: fecha
            // o que está no ar, como o `Pong` do pedido que acabou de sair.
            timestamp: crate::assento::carimbo_da_entrada(u64::from(u32::MAX)),
        }
    }

    fn recusa() -> ServerMessage {
        ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::VoiceRoomEntryRefused,
            operator_text: None,
        }
    }

    fn sentada_em(room: &Room, sala: VoiceRoomId) -> bool {
        room.current_voice_room == Some(sala)
            && room
                .seats
                .get(&sala)
                .is_some_and(|seats| seats.contains(&PersonId(7)))
    }

    /// M5 da rodada 1 do lote I-a: uma recusa sem pedido no ar — o apelido
    /// tomado chega com `VoiceRoomEntryRefused` — não tira ninguém da sala.
    #[test]
    fn uma_recusa_sem_pedido_de_entrada_no_ar_nao_tira_da_sala() {
        let mut room = room();
        room.apply(&entrada_decidida());
        assert_eq!(room.sala_confirmada(), Some(VOICE_ROOM));

        room.apply(&recusa());

        assert!(
            sentada_em(&room, VOICE_ROOM),
            "uma recusa que não era de entrada nenhuma tirou da sala quem o servidor \
             manteve sentado: {:?}",
            room.current_voice_room
        );
        assert_eq!(room.sala_confirmada(), Some(VOICE_ROOM));
    }

    /// M1: em A, pede B e é recusado. Volta para A, e não para fora.
    #[test]
    fn a_troca_de_sala_recusada_devolve_a_sala_de_antes() {
        let outra = VoiceRoomId(2);
        let mut room = room();
        room.apply(&entrada_decidida());

        room.enter_voice_room(outra);
        assert!(sentada_em(&room, outra));
        assert_eq!(
            room.sala_confirmada(),
            Some(VOICE_ROOM),
            "com a troca no ar, o servidor ainda só confirmou a sala de antes"
        );
        let changed = room.apply(&recusa());
        room.apply(&entrada_decidida());

        assert!(changed.roster);
        assert!(
            sentada_em(&room, VOICE_ROOM),
            "a troca recusada tirou de toda sala quem o servidor manteve na de antes: {:?}",
            room.current_voice_room
        );
        assert!(!room
            .seats
            .get(&outra)
            .is_some_and(|seats| seats.contains(&PersonId(7))));
    }

    /// M3: a volta com o mesmo `ssrc` é o servidor devolvendo o assento, e a
    /// entrada refeita que ele recusa não tira a pessoa dele.
    #[test]
    fn a_volta_com_o_assento_resgatado_continua_na_sala_mesmo_com_a_reentrada_recusada() {
        let mut room = room();
        room.apply(&entrada_decidida());

        // A volta dentro da carência: o mesmo `ssrc`, numa sessão nova.
        room.apply(&sessao_resgatada());
        assert!(
            sentada_em(&room, VOICE_ROOM),
            "a volta com o `ssrc` resgatado esqueceu o assento que o servidor devolveu: {:?}",
            room.current_voice_room
        );
        // A entrada que o motor refaz sem a senha, e a recusa dela.
        room.enter_voice_room(VOICE_ROOM);
        assert_eq!(room.sala_confirmada(), Some(VOICE_ROOM));
        room.apply(&recusa());
        room.apply(&entrada_decidida());

        assert!(
            sentada_em(&room, VOICE_ROOM),
            "a recusa da entrada refeita tirou da sala quem o servidor resgatou: {:?}",
            room.current_voice_room
        );
    }

    /// N1 da rodada 2 do lote I-a: depois de um reinício do servidor, um `ssrc`
    /// repetido não é resgate.
    ///
    /// O servidor recomeça a contar `ssrc` e sessões em 1 a cada subida, e quem
    /// volta pode receber o mesmo `ssrc` de antes — com uma sessão de número
    /// igual ou menor. Tomado por resgate, ele deixava a pessoa sentada na
    /// própria tela e fora de toda sala no servidor, com o microfone aberto para
    /// lugar nenhum.
    #[test]
    fn um_ssrc_repetido_depois_de_um_reinicio_do_servidor_nao_e_resgate() {
        let mut room = room();
        room.apply(&entrada_decidida());

        // O servidor subiu de novo: a mesma sessão 1 e o mesmo `ssrc` 700.
        room.apply(&session());

        assert_eq!(
            room.current_voice_room, None,
            "um `ssrc` repetido depois de um reinício do servidor foi tomado por assento \
             resgatado: a pessoa se vê na sala e o servidor não a tem em sala nenhuma"
        );
        assert!(!room
            .seats
            .get(&VOICE_ROOM)
            .is_some_and(|seats| seats.contains(&PersonId(7))));
    }

    /// E a volta com `ssrc` novo é sessão nova: o servidor não devolveu assento.
    #[test]
    fn a_volta_com_ssrc_novo_comeca_fora_de_sala() {
        let mut room = room();
        room.apply(&entrada_decidida());

        room.adopt(
            &SessionInfo {
                id: SessionId(2),
                person: PersonId(7),
                ssrc: Ssrc(701),
                server: "Casa".into(),
                voice_rooms: Vec::new(),
                channels: Vec::new(),
                permissions: Vec::new(),
            },
            "marcela",
        );

        assert_eq!(room.current_voice_room, None);
        assert!(room.seats.is_empty());
    }

    #[test]
    fn the_end_of_a_session_is_recorded_with_its_reason() {
        let mut room = room();
        let changed = room.apply(&ServerMessage::Disconnecting {
            reason: DisconnectReason::Banned,
        });

        assert!(changed.ended);
        assert_eq!(
            room.ended.map(|end| end.reason),
            Some(DisconnectReason::Banned)
        );
    }

    /// Toda despedida do protocolo, uma vez cada.
    const TODAS_AS_DESPEDIDAS: [DisconnectReason; 23] = [
        DisconnectReason::Incompatible,
        DisconnectReason::CredentialRejected,
        DisconnectReason::HandshakeTimeout,
        DisconnectReason::Kicked,
        DisconnectReason::Banned,
        DisconnectReason::ServerFull,
        DisconnectReason::ScheduledMaintenance,
        DisconnectReason::ServerShuttingDown,
        DisconnectReason::Timeout,
        DisconnectReason::ProtocolViolation,
        DisconnectReason::RateLimited,
        DisconnectReason::FellBehind,
        DisconnectReason::AdmissionPending,
        DisconnectReason::AdmissionDenied,
        DisconnectReason::NicknameTaken,
        DisconnectReason::ModsRecusados,
        DisconnectReason::ModsMudaram,
        DisconnectReason::ModsIndisponiveis,
        DisconnectReason::ChamadaEncerrada,
        DisconnectReason::NinguemAtendeu,
        DisconnectReason::ChamadaRecusada,
        DisconnectReason::ModsDeOutraApi { apis: 1 << 7 },
        DisconnectReason::PonteRecusada,
    ];

    /// **Só as despedidas que acabam a sessão marcam o fim** (lote P61,
    /// pendência 61).
    ///
    /// O `Room` marcava fim para toda `Disconnecting`, e o motor do enlace
    /// tratava `FellBehind` como queda: a janela mostrava a tela de fim, a FFI
    /// emitia `Ended`, e a pessoa seguia sentada na sala por baixo, com o que
    /// escrevia no instante em `SemResposta` debaixo da tela.
    ///
    /// A tabela é escrita aqui, à parte da regra (`crate::despedida`), uma
    /// razão por vez: um teste que conferisse a regra contra ela mesma passaria
    /// com qualquer regra. A recuperável faz o que a bateria faz numa queda de
    /// rede: o que esta máquina esperava vira `SemResposta`, e repetir com a
    /// mesma chave é seguro.
    #[test]
    fn so_as_despedidas_que_acabam_a_sessao_marcam_o_fim() {
        for motivo in TODAS_AS_DESPEDIDAS {
            let acaba = matches!(
                motivo,
                DisconnectReason::Kicked
                    | DisconnectReason::Banned
                    | DisconnectReason::ModsMudaram
                    | DisconnectReason::ChamadaEncerrada
                    | DisconnectReason::NinguemAtendeu
                    | DisconnectReason::ChamadaRecusada
                    | DisconnectReason::ServerShuttingDown
            );
            let mut room = room();
            room.anotar_envio(CHANNEL, ClientMessageId(41), "no ar".into(), 0);
            let changed = room.apply(&ServerMessage::Disconnecting { reason: motivo });

            assert_eq!(
                changed.ended, acaba,
                "{motivo:?}: o aviso de fim não é o que a regra diz"
            );
            assert_eq!(
                room.ended.map(|fim| fim.reason),
                acaba.then_some(motivo),
                "{motivo:?}: o fim guardado não é o que a regra diz"
            );
            if !acaba {
                assert_eq!(
                    room.pendentes.first().map(|pendente| pendente.estado),
                    Some(EstadoDoEnvio::SemResposta),
                    "{motivo:?} é queda: o que estava no ar fica sem resposta, como numa \
                     queda de rede"
                );
                assert!(
                    changed.messages,
                    "{motivo:?}: a pendente mudou de estado e ninguém foi avisado"
                );
            }
        }
    }

    /// **A lista do `Room` é a do motor do enlace.** Pela mesma função,
    /// [`crate::despedida::a_sessao_acabou_aqui`], que o `seele_core::enlace`
    /// chama para decidir entre acabar e reconectar. O par deste teste no
    /// `enlace.rs` confere o lado do motor contra este `Room`.
    #[test]
    fn toda_despedida_acaba_onde_o_motor_acaba() {
        for motivo in TODAS_AS_DESPEDIDAS {
            let mut room = room();
            let changed = room.apply(&ServerMessage::Disconnecting { reason: motivo });
            assert_eq!(
                (changed.ended, room.ended.is_some()),
                (
                    crate::despedida::a_sessao_acabou_aqui(motivo),
                    crate::despedida::a_sessao_acabou_aqui(motivo)
                ),
                "{motivo:?}: o `Room` e o motor do enlace discordam sobre o fim"
            );
        }
    }

    #[test]
    fn a_handshake_message_changes_nothing_a_shell_would_redraw() {
        let mut room = room();
        assert!(!room.apply(&ServerMessage::Pong { timestamp: 1 }).any());
        assert!(!room
            .apply(&ServerMessage::Challenge { nonce: vec![1, 2] })
            .any());
    }

    #[test]
    fn a_voice_room_is_found_by_number_or_by_part_of_its_name() {
        let room = room();
        assert_eq!(room.find_voice_room("1"), Some(VOICE_ROOM));
        assert_eq!(room.find_voice_room("central"), Some(VOICE_ROOM));
        assert_eq!(room.find_voice_room("CENTRAL"), Some(VOICE_ROOM));
        assert_eq!(room.find_voice_room("geofront"), None);
    }

    #[test]
    fn a_line_is_found_with_or_without_its_hash() {
        let room = room();
        assert_eq!(room.find_channel("#geral"), Some(CHANNEL));
        assert_eq!(room.find_channel("geral"), Some(CHANNEL));
        assert_eq!(room.find_channel("1"), Some(CHANNEL));
    }

    #[test]
    fn a_media_source_is_addressable_by_nickname() {
        // What `:volume marcela 40` needs, in the one place that knows both.
        let mut room = room();
        room.apply(&joined(3, "marcela"));

        assert_eq!(room.ssrc_of("marcela"), Some(Ssrc(30)));
        assert_eq!(room.ssrc_of("MARCELA"), Some(Ssrc(30)));
        assert_eq!(room.ssrc_of("ninguém"), None);
    }

    /// Seats a person in `VOICE_ROOM` and gives them a Sync Ratio.
    fn seated_with(room: &mut Room, id: u64, nickname: &str, sync: u8) {
        room.apply(&joined(id, nickname));
        room.apply(&ServerMessage::PersonState(PersonState {
            person: PersonId(id),
            muted: false,
            total_isolation: false,
            speaking: false,
            presence: Presence::Available,
            signal: sync,
        }));
    }

    /// The voice room seen by somebody whose own connection is elsewhere, so the fixture's
    /// own zero does not have to be reasoned about in every average.
    fn watching() -> Room {
        let mut room = Room::new();
        room.apply(&session());
        room
    }

    #[test]
    fn an_empty_voice_room_has_no_average_rather_than_a_zero() {
        // Zero is a measurement, and by the bands a critical one. Four idle
        // voice_rooms drawn in red is four alarms nobody set, and the voice room that is
        // genuinely in trouble stops standing out among them.
        let room = room();
        assert_eq!(
            room.voice_room_sync(VoiceRoomId(9)),
            None,
            "a voice room nobody is in"
        );
        assert_eq!(
            watching().voice_room_sync(VOICE_ROOM),
            None,
            "a voice room nobody has sat in"
        );

        // And the person's own voice room, before anybody is in it, has no average
        // either — including no average of nobody.
        let mut alone = watching();
        assert_eq!(
            alone.current_voice_room_sync(),
            None,
            "na sala de voz entered yet"
        );
        alone.enter_voice_room(VOICE_ROOM);
        assert_eq!(
            alone.current_voice_room_sync().map(|sync| sync.people),
            Some(1),
            "the person sitting in it is one person"
        );
    }

    #[test]
    fn the_average_is_the_seated_persons_rounded_to_a_whole_point() {
        // 90 + 81 + 78 = 249, over three, is 83 exactly. The band is read off
        // the average and not off the members: two of these three are nominal
        // on their own, and together the room is degraded.
        let mut room = watching();
        seated_with(&mut room, 3, "marcela", 90);
        seated_with(&mut room, 4, "carla", 81);
        seated_with(&mut room, 5, "rafael", 78);

        let average = room
            .voice_room_sync(VOICE_ROOM)
            .expect("three people are seated");
        assert_eq!(average.ratio, 83);
        assert_eq!(average.band, SignalBand::Degraded);
        assert_eq!(average.people, 3);
    }

    #[test]
    fn a_half_point_rounds_up_and_never_lands_between_two_numbers() {
        // 84 and 85 average to 84.5. The comp would print 84.5; the datum is a
        // u8 everywhere it exists, so the answer is 85 — and 85 is the nominal
        // floor, which is exactly the tie where guessing changes the colour of
        // the room.
        let mut room = watching();
        seated_with(&mut room, 3, "marcela", 84);
        seated_with(&mut room, 4, "carla", 85);

        let average = room
            .voice_room_sync(VOICE_ROOM)
            .expect("two people are seated");
        assert_eq!(average.ratio, 85);
        assert_eq!(average.band, SignalBand::Nominal);
        assert_eq!(average.people, 2);
        assert_eq!(
            room.current_voice_room_sync(),
            None,
            "our connection is elsewhere"
        );
    }

    #[test]
    fn a_person_who_ejected_stops_counting_towards_the_room() {
        // Ejecting leaves the seats and keeps the name. Somebody who walked out
        // with a dying connection must not go on dragging the room's number
        // down from outside it — and this client has no third state where a
        // person is in the voice room but ejected.
        let mut room = watching();
        seated_with(&mut room, 3, "marcela", 90);
        seated_with(&mut room, 4, "carla", 20);

        assert_eq!(
            room.voice_room_sync(VOICE_ROOM).map(|sync| sync.ratio),
            Some(55)
        );

        room.apply(&ServerMessage::PersonLeft {
            voice_room: VOICE_ROOM,
            person: PersonId(4),
        });

        let average = room
            .voice_room_sync(VOICE_ROOM)
            .expect("marcela is still seated");
        assert_eq!(average.ratio, 90, "somebody who left is still counted");
        assert_eq!(average.people, 1);
        assert_eq!(
            room.name_of(PersonId(4)),
            "carla",
            "the name left with the seat"
        );
    }

    // ---- rooms made while this client was already connected ----

    #[test]
    fn a_voice_room_made_now_joins_the_list_without_a_reconnection() {
        // The whole point of announcing it. Folding this into the next
        // handshake only would mean the person who made the room has to tell
        // everybody to reconnect before they can walk into it.
        let mut room = Room::new();
        room.apply(&session());
        assert_eq!(room.voice_rooms.len(), 1);

        let changed = room.apply(&ServerMessage::VoiceRoomCreated {
            voice_room: VoiceRoomInfo {
                id: VoiceRoomId(2),
                name: "SALA-02 SALA DOS FUNDOS".into(),
                limit: 8,
                password_required: false,
                channel: None,
            },
        });

        assert!(
            changed.channels,
            "nothing told the shell to redraw the list"
        );
        assert_eq!(room.voice_rooms.len(), 2);
        assert_eq!(room.voice_rooms[1].id, VoiceRoomId(2));
        assert_eq!(room.voice_rooms[1].name, "SALA-02 SALA DOS FUNDOS");
    }

    #[test]
    fn a_line_made_now_joins_the_list_without_a_reconnection() {
        let mut room = Room::new();
        room.apply(&session());

        let changed = room.apply(&ServerMessage::ChannelCreated {
            channel: ChannelInfo {
                id: ChannelId(2),
                name: "planejamento".into(),
            },
        });

        assert!(changed.channels);
        assert_eq!(room.channels.len(), 2);
        assert_eq!(room.channels[1].name, "planejamento");
    }

    #[test]
    fn the_same_room_announced_twice_appears_once() {
        // Idempotent by identifier, like `MessageReceived`. A room listed twice
        // is a room nobody can tell a friend to join by name.
        let mut room = Room::new();
        room.apply(&session());
        let made = ServerMessage::VoiceRoomCreated {
            voice_room: VoiceRoomInfo {
                id: VoiceRoomId(2),
                name: "SALA-02".into(),
                limit: 8,
                password_required: false,
                channel: None,
            },
        };

        room.apply(&made);
        let again = room.apply(&made);

        assert_eq!(room.voice_rooms.len(), 2);
        assert!(
            !again.channels,
            "a repeat told the shell to redraw a list that did not change"
        );
    }

    /// **O tema do servidor chega, e `None` o tira** (tarefa 17d da F3): o
    /// `TemaMudou` era ignorado, e a casca nunca sabia do tema que a metade de
    /// servidor declarou. Os dois lados, como o do ícone: um `Option` guardado
    /// só quando é `Some` é o tema que nunca sai.
    #[test]
    fn o_tema_do_servidor_chega_e_none_o_tira() {
        let mut room = Room::new();
        room.apply(&session());
        assert_eq!(room.tema, None, "uma sessão nasce sem tema");

        let tema = seele_proto::control::TemaDoServidor {
            mod_id: "seele/estilo".into(),
            valores: r##"{"acento":"#c9a227"}"##.into(),
        };
        let changed = room.apply(&ServerMessage::TemaMudou {
            tema: Some(tema.clone()),
        });
        assert_eq!(room.tema, Some(tema), "o tema do servidor não foi guardado");
        assert!(changed.server, "a casca não foi avisada do tema novo");

        let changed = room.apply(&ServerMessage::TemaMudou { tema: None });
        assert_eq!(room.tema, None, "o `None` do servidor não tirou o tema");
        assert!(changed.server, "a casca não foi avisada de que o tema saiu");
    }

    #[test]
    fn renaming_the_server_reaches_a_client_that_never_asked() {
        // ADR 0032 names the failure this prevents: the screen of whoever
        // renamed the server showing the new name and everybody else's showing
        // the old one until they reconnect.
        let mut room = Room::new();
        room.apply(&session());
        assert_eq!(room.server, "Casa");

        let changed = room.apply(&ServerMessage::ServerRenamed {
            name: "Quartel-General".into(),
        });

        assert_eq!(room.server, "Quartel-General");
        assert!(changed.server, "the header was not told to redraw");
        assert!(
            !changed.channels,
            "renaming the server told the shell to redraw both channel lists,              which are the part of the screen that did not change"
        );
    }

    #[test]
    fn the_server_icon_arrives_and_can_be_taken_down_again() {
        // Both halves. An `Option` folded in only when it is `Some` is the
        // classic version of this bug: the picture goes up and never comes
        // down, so it stays on the screen after it has left the database.
        let mut room = Room::new();
        room.apply(&session());
        assert_eq!(room.icon, None, "a fresh room invented a picture");

        let bytes = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
        let changed = room.apply(&ServerMessage::ServerIconChanged {
            icon: Some(bytes.clone()),
        });
        assert_eq!(room.icon, Some(bytes));
        assert!(changed.server);

        let changed = room.apply(&ServerMessage::ServerIconChanged { icon: None });
        assert_eq!(
            room.icon, None,
            "taking the picture down did not reach here"
        );
        assert!(changed.server);
    }

    #[test]
    fn a_handshake_forgets_the_picture_the_last_one_left() {
        // What makes "the server sends the icon only when it has one" honest.
        // A reconnection re-describes the server from scratch, and a client that
        // was away while the picture was taken down would otherwise draw it for
        // the rest of the session — the server says nothing, because there is
        // nothing to say.
        let mut room = Room::new();
        room.apply(&session());
        room.apply(&ServerMessage::ServerIconChanged {
            icon: Some(vec![0x89, b'P', b'N', b'G']),
        });

        room.apply(&session());

        assert_eq!(room.icon, None, "the old picture survived the handshake");
    }

    #[test]
    fn o_icone_animado_chega_sai_e_o_aperto_de_mao_o_esquece() {
        let imagem = seele_proto::perfil::ImagemDoPerfil {
            hash: [0x1C; 32],
            tipo: seele_proto::perfil::TipoDaImagem::Gif,
            bytes: 220_000,
        };
        let mut room = Room::new();
        room.apply(&session());
        assert_eq!(room.icone_animado, None);
        let changed = room.apply(&ServerMessage::ServerIconImageChanged {
            icone: Some(imagem),
        });
        assert_eq!(room.icone_animado, Some(imagem));
        assert!(changed.server);
        let retrato = crate::retrato::foto_da_sala(&room, None, None).retrato(String::new);
        assert_eq!(
            retrato.icone_animado_do_servidor.map(|b| b.hash),
            Some("1c".repeat(32))
        );
        let changed = room.apply(&ServerMessage::ServerIconImageChanged { icone: None });
        assert_eq!(room.icone_animado, None);
        assert!(changed.server);
        room.apply(&ServerMessage::ServerIconImageChanged {
            icone: Some(imagem),
        });
        room.apply(&session());
        assert_eq!(room.icone_animado, None, "sobreviveu ao aperto de mão");
    }

    #[test]
    fn o_banner_chega_sai_e_o_aperto_de_mao_o_esquece() {
        // Protocolo 18: só a referência; as duas metades, como no ícone, e o
        // aperto de mão que zera.
        let imagem = seele_proto::perfil::ImagemDoPerfil {
            hash: [7; 32],
            tipo: seele_proto::perfil::TipoDaImagem::Jpeg,
            bytes: 90_000,
        };
        let mut room = Room::new();
        room.apply(&session());
        assert_eq!(room.banner, None);
        let changed = room.apply(&ServerMessage::ServerBannerChanged {
            banner: Some(imagem),
        });
        assert_eq!(room.banner, Some(imagem));
        assert!(changed.server);
        let retrato = crate::retrato::foto_da_sala(&room, None, None).retrato(String::new);
        assert_eq!(
            retrato.banner_do_servidor.map(|b| b.hash),
            Some("07".repeat(32))
        );

        let changed = room.apply(&ServerMessage::ServerBannerChanged { banner: None });
        assert_eq!(room.banner, None);
        assert!(changed.server);

        room.apply(&ServerMessage::ServerBannerChanged {
            banner: Some(imagem),
        });
        room.apply(&session());
        assert_eq!(
            room.banner, None,
            "o banner antigo sobreviveu ao aperto de mão"
        );
    }

    #[test]
    fn a_rename_keeps_the_room_in_its_place() {
        // The alternative — remove and re-append — reads, to everybody
        // watching, as the room being destroyed and a new one made, and moves
        // it under the cursor of whoever was about to click it.
        let mut room = Room::new();
        room.apply(&session());
        room.apply(&ServerMessage::VoiceRoomCreated {
            voice_room: VoiceRoomInfo {
                id: VoiceRoomId(2),
                name: "SALA-02".into(),
                limit: 8,
                password_required: false,
                channel: None,
            },
        });

        let changed = room.apply(&ServerMessage::VoiceRoomRenamed {
            voice_room: VOICE_ROOM,
            name: "SALA-01 PONTE".into(),
        });

        assert!(changed.channels);
        assert_eq!(room.voice_rooms.len(), 2, "the rename made a second room");
        assert_eq!(room.voice_rooms[0].id, VOICE_ROOM);
        assert_eq!(room.voice_rooms[0].name, "SALA-01 PONTE");
        assert_eq!(
            room.voice_rooms[0].limit, 20,
            "the rename rewrote the rest of it"
        );
    }

    #[test]
    fn renaming_a_room_this_client_never_heard_of_changes_nothing() {
        let mut room = Room::new();
        room.apply(&session());

        let changed = room.apply(&ServerMessage::ChannelRenamed {
            channel: ChannelId(404),
            name: "fantasma".into(),
        });

        assert!(!changed.channels);
        assert_eq!(room.channels.len(), 1);
        assert_eq!(room.channels[0].name, "geral");
    }

    // ---- rooms destroyed while this client was looking at them ----

    #[test]
    fn a_destroyed_voice_room_leaves_the_list_and_takes_its_seats_with_it() {
        // Dropped rather than greyed out. The confirmation in front of the verb
        // promised destruction; a client still drawing the row would be the one
        // screen in the product claiming the room is there.
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        assert_eq!(
            room.roster(VOICE_ROOM).count(),
            2,
            "this client and marcela"
        );

        let changed = room.apply(&ServerMessage::VoiceRoomDeleted {
            voice_room: VOICE_ROOM,
        });

        assert!(
            changed.channels,
            "nothing told the shell to redraw the list"
        );
        assert!(
            room.voice_rooms.is_empty(),
            "the destroyed voice room is still listed"
        );
        assert_eq!(
            room.roster(VOICE_ROOM).count(),
            0,
            "people are still seated in a room nobody can see"
        );
    }

    #[test]
    fn this_client_leaves_a_voice_room_that_no_longer_exists() {
        // And lands nowhere. Choosing another room for somebody would put them
        // in a conversation they never asked to be in — with a live microphone.
        let mut room = room();
        assert_eq!(room.current_voice_room, Some(VOICE_ROOM));

        room.apply(&ServerMessage::VoiceRoomDeleted {
            voice_room: VOICE_ROOM,
        });

        assert_eq!(room.current_voice_room, None);
        assert_eq!(room.current_roster().count(), 0);
    }

    #[test]
    fn destroying_some_other_voice_room_leaves_this_client_where_it_is() {
        // The half that a `retain` over the wrong field would break silently:
        // most of these announcements are about a room this client is not in.
        let mut room = room();
        room.apply(&ServerMessage::VoiceRoomCreated {
            voice_room: VoiceRoomInfo {
                id: VoiceRoomId(2),
                name: "SALA-02".into(),
                limit: 8,
                password_required: false,
                channel: None,
            },
        });

        let changed = room.apply(&ServerMessage::VoiceRoomDeleted {
            voice_room: VoiceRoomId(2),
        });

        assert!(changed.channels);
        assert_eq!(room.voice_rooms.len(), 1);
        assert_eq!(
            room.current_voice_room,
            Some(VOICE_ROOM),
            "the wrong connection came out"
        );
    }

    #[test]
    fn a_destroyed_line_takes_the_conversation_off_the_screen() {
        // Keeping what was drawn would leave the last page of a destroyed Channel
        // readable under the heading of whatever the shell shows next — which
        // is the one thing a verb that promises destruction may not do.
        let mut room = room();
        room.apply(&said(1, 3, "isto some junto"));
        assert_eq!(room.mensagens_ativas().len(), 1);

        let changed = room.apply(&ServerMessage::ChannelDeleted { channel: CHANNEL });

        assert!(changed.channels);
        assert!(changed.messages, "the shell was not told to clear the list");
        assert!(room.channels.is_empty());
        assert_eq!(room.current_channel, None);
        assert!(
            room.mensagens_ativas().is_empty(),
            "a destroyed Channel left its conversation on screen"
        );
    }

    #[test]
    fn destroying_a_room_this_client_never_heard_of_changes_nothing() {
        let mut room = room();
        let voice_room = room.apply(&ServerMessage::VoiceRoomDeleted {
            voice_room: VoiceRoomId(404),
        });
        let channel = room.apply(&ServerMessage::ChannelDeleted {
            channel: ChannelId(404),
        });

        assert!(!voice_room.channels);
        assert!(!channel.channels);
        assert_eq!(room.voice_rooms.len(), 1);
        assert_eq!(room.channels.len(), 1);
        assert_eq!(room.current_voice_room, Some(VOICE_ROOM));
        assert_eq!(room.current_channel, Some(CHANNEL));
    }

    #[test]
    fn the_weight_of_a_line_is_read_where_it_was_asked_for_and_not_stored() {
        // Its whole value is being fresh: it is the number in a sentence about
        // what is about to be destroyed, counted at the instant of asking. Kept
        // in the room, it would be a count somebody reads a minute later.
        let mut room = room();
        let before = room.clone();

        let changed = room.apply(&ServerMessage::ChannelWeighed {
            channel: CHANNEL,
            messages: 1_847,
            authors: 6,
            oldest_at_seconds: Some(1_678_600_000),
        });

        assert!(!changed.any(), "weighing o canal changed the room");
        assert_eq!(room.channels, before.channels);
        assert_eq!(
            room.mensagens_ativas().len(),
            before.mensagens_ativas().len()
        );
    }

    // ---- moved by somebody else's hand ----

    /// **Mover não põe numa sala quem não está em nenhuma**, e a casca fica com
    /// o que perguntar. Cada pedido tem o seu número, para ela saber de um novo;
    /// e o aviso de que a pessoa foi movida, que não foi, não sai.
    #[test]
    fn mover_quem_esta_fora_de_sala_vira_uma_pergunta() {
        let mut room = room();
        room.leave_voice_room();
        let mover = |sala| ServerMessage::MovedToVoiceRoom {
            voice_room: VoiceRoomId(sala),
        };
        let pergunta = |sala, vez| {
            Some(ForaDaChamada {
                voice_room: VoiceRoomId(sala),
                motivo: MotivoDeFora::Moderacao,
                vez,
            })
        };
        for vez in 1..=3 {
            let changed = room.apply(&mover(2));
            assert!(changed.roster, "nothing told the shell to redraw");
            assert_eq!(room.current_voice_room, None, "o microfone abriria sozinho");
            assert_eq!(room.fora_da_chamada, pergunta(2, vez));
            let changed = room.apply(&ServerMessage::Alert {
                severity: AlertSeverity::Info,
                reason: AlertReason::MovedByOperator,
                operator_text: None,
            });
            assert!(!changed.notice && room.notice.is_none());
        }
        room.apply(&mover(3));
        assert_eq!(room.fora_da_chamada, pergunta(3, 4));
        room.enter_voice_room(VoiceRoomId(3));
        assert_eq!(
            room.fora_da_chamada, None,
            "a pergunta ficou depois da resposta"
        );
        room.leave_voice_room();
        room.apply(&mover(3));
        assert_eq!(room.fora_da_chamada, pergunta(3, 5));
    }

    /// Quem o computador tirou da chamada ao dormir lê por quê depois da volta,
    /// que é uma conexão nova; a pergunta da moderação é da conexão velha.
    #[test]
    fn quem_dormiu_na_chamada_sai_dela_e_a_volta_diz() {
        let mut room = room();
        room.dormiu();
        assert_eq!(room.current_voice_room, None);
        let fora = room.fora_da_chamada;
        assert_eq!(fora.map(|fora| fora.motivo), Some(MotivoDeFora::Dormiu));
        room.adopt(&sessao_da_volta(), "ana");
        assert_eq!(room.fora_da_chamada, fora);
        room.apply(&ServerMessage::VoiceRoomDeleted {
            voice_room: VOICE_ROOM,
        });
        assert_eq!(room.fora_da_chamada, None, "a oferta é de uma sala apagada");

        room.apply(&ServerMessage::MovedToVoiceRoom {
            voice_room: VoiceRoomId(2),
        });
        room.adopt(&sessao_da_volta(), "ana");
        assert_eq!(room.fora_da_chamada, None);
    }

    /// Uma conexão nova da mesma pessoa.
    fn sessao_da_volta() -> SessionInfo {
        SessionInfo {
            id: SessionId(2),
            person: PersonId(7),
            ssrc: Ssrc(701),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: Vec::new(),
            permissions: Vec::new(),
        }
    }

    #[test]
    fn being_moved_takes_this_client_with_it() {
        // `enter_voice_room` is called on the way out, when this client asks. A move
        // is a voice room nobody here asked for, so without an arm of its own the
        // person stays drawn in the room they left — sending voice into it and
        // reading its roster — while everybody else sees them somewhere new.
        let mut room = room();
        room.apply(&joined(3, "marcela"));
        assert_eq!(room.current_voice_room, Some(VOICE_ROOM));

        let changed = room.apply(&ServerMessage::MovedToVoiceRoom {
            voice_room: VoiceRoomId(2),
        });

        assert!(changed.roster, "nothing told the shell to redraw");
        assert_eq!(room.current_voice_room, Some(VoiceRoomId(2)));
        assert_eq!(
            room.current_roster().count(),
            1,
            "the moved person is not in the room they were moved to"
        );
        assert_eq!(
            room.roster(VOICE_ROOM)
                .map(|p| p.nickname.as_str())
                .collect::<Vec<_>>(),
            ["marcela"],
            "a copy was left behind in the old voice room"
        );
    }

    #[test]
    fn the_session_carries_what_this_person_may_do() {
        // A shell asking "should this control exist" must not have to intersect
        // the role catalogue itself: "negadas vencem concedidas" is one rule and
        // it lives on the server.
        let mut room = Room::new();
        room.apply(&ServerMessage::Session {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: Vec::new(),
            roles: Vec::new(),
            permissions: vec![Permission::ManageVoiceRooms, Permission::Speak],
        });

        assert!(room.permissions.contains(&Permission::ManageVoiceRooms));
        assert!(!room.permissions.contains(&Permission::Ban));
    }
    // ---- compartilhamento de tela ----

    #[test]
    fn uma_transmissao_anunciada_fica_no_voice_room_e_some_quando_para() {
        let mut room = room();

        let changed = room.apply(&ServerMessage::ScreenShareStarted {
            voice_room: VOICE_ROOM,
            person: PersonId(9),
            screen: ScreenId(1),
        });
        assert!(changed.telas, "a bandeira da tela não subiu");
        // E só ela: uma casca que redesenhasse o roster inteiro por causa de
        // uma tela estaria redesenhando justamente o que não mudou.
        assert!(!changed.roster);
        assert_eq!(
            room.telas.get(&ScreenId(1)),
            Some(&Tela {
                // Zero até o `ScreenViewers` chegar: quem começou a
                // compartilhar ainda não sabe se alguém está olhando.
                espectadores: 0,
                voice_room: VOICE_ROOM,
                person: PersonId(9),
                screen: ScreenId(1)
            })
        );

        let changed = room.apply(&ServerMessage::ScreenShareStopped {
            voice_room: VOICE_ROOM,
            screen: ScreenId(1),
        });
        assert!(changed.telas);
        assert!(room.telas.is_empty());
    }

    #[test]
    fn um_fim_atrasado_nao_apaga_a_transmissao_que_comecou_depois() {
        // O `ScreenId` existe para isto. Sem a conferência, alguém que parou e
        // recomeçou depressa perderia a segunda transmissão para o aviso de fim
        // da primeira — e o sintoma seria uma tela que some sozinha logo depois
        // de aparecer, que é o defeito mais difícil de acreditar que existe.
        let mut room = room();
        room.apply(&ServerMessage::ScreenShareStarted {
            voice_room: VOICE_ROOM,
            person: PersonId(9),
            screen: ScreenId(2),
        });

        let changed = room.apply(&ServerMessage::ScreenShareStopped {
            voice_room: VOICE_ROOM,
            screen: ScreenId(1),
        });
        assert!(!changed.telas, "um fim de outra transmissão mexeu na sala");
        assert_eq!(
            room.telas.get(&ScreenId(2)).map(|tela| tela.screen),
            Some(ScreenId(2))
        );
    }

    #[test]
    fn um_pedido_de_quadro_chave_fica_numa_vaga_so() {
        // Uma vaga e não uma fila: §3.3 conta que um quadro-chave de 1080p custa
        // 65 KiB, 446 ms do orçamento inteiro. Três pessoas pedindo no mesmo
        // segundo querem **um** quadro-chave, não três.
        let mut room = room();
        room.apply(&ServerMessage::KeyFrameRequested {
            screen: ScreenId(1),
            person: PersonId(9),
        });
        let changed = room.apply(&ServerMessage::KeyFrameRequested {
            screen: ScreenId(1),
            person: PersonId(11),
        });
        assert!(changed.telas);
        assert_eq!(
            room.chave_pedida,
            Some(ChavePedida {
                screen: ScreenId(1),
                person: PersonId(11)
            })
        );
    }

    #[test]
    fn reconectar_nao_herda_transmissao_nenhuma() {
        // A conexão é nova e os fluxos morreram com a antiga, então uma
        // transmissão herdada seria a interface prometendo uma tela que não tem
        // por onde chegar. O servidor reenvia o que é verdade logo em seguida.
        let mut room = room();
        room.apply(&ServerMessage::ScreenShareStarted {
            voice_room: VOICE_ROOM,
            person: PersonId(9),
            screen: ScreenId(1),
        });
        room.apply(&ServerMessage::KeyFrameRequested {
            screen: ScreenId(1),
            person: PersonId(11),
        });

        room.adopt(
            &SessionInfo {
                id: SessionId(2),
                person: PersonId(7),
                ssrc: Ssrc(700),
                server: "Casa".into(),
                voice_rooms: Vec::new(),
                channels: Vec::new(),
                permissions: Vec::new(),
            },
            "marcela",
        );
        assert!(room.telas.is_empty());
        assert_eq!(room.chave_pedida, None);
    }
}

#[cfg(test)]
mod apelido_para_a_faixa_testes {
    use super::*;

    fn chega(room: &mut Room, id: u64, apelido: &str) {
        room.apply(&ServerMessage::PersonPresent {
            profile: seele_proto::control::PersonProfile {
                id: PersonId(id),
                nickname: apelido.into(),
                roles: vec![],
                material_e2ee: None,
            },
            ssrc: Ssrc(id as u32),
        });
    }

    /// **A faixa dos túneis diz o nome que a tela mostra**: com a identidade
    /// apresentada, a base — e não o `maquina#ZUN7` interno. Sem ela, o que o
    /// roster guarda; e quem o roster não conhece, nada (a faixa cala o nome em
    /// vez de escrever «pessoa 7» como se fosse um).
    #[test]
    fn o_apelido_da_faixa_e_a_base_da_identidade_apresentada() {
        let mut room = Room::new();
        chega(&mut room, 1, "maquina#ZUN7");
        chega(&mut room, 2, "sem-tag");
        assert_eq!(
            room.apelido_de(PersonId(1)).as_deref(),
            Some("maquina#ZUN7"),
            "sem identidade apresentada ainda, é o que o roster guarda"
        );
        room.apply(&ServerMessage::IdentidadeApresentada {
            pessoa: PersonId(1),
            base: "maquina".into(),
            tag: "ZUN7".into(),
        });
        assert_eq!(room.apelido_de(PersonId(1)).as_deref(), Some("maquina"));
        assert_eq!(room.apelido_de(PersonId(2)).as_deref(), Some("sem-tag"));
        assert_eq!(
            room.apelido_de(PersonId(99)),
            None,
            "quem o roster não conhece"
        );
    }
}

#[cfg(test)]
mod tags_testes {
    use super::*;
    /// O selo do perfil (protocolo 18): guardado como veio, tirado pelo
    /// `None`, a marca dos perfis anda só quando muda, e uma sessão nova o
    /// esquece.
    #[test]
    fn o_selo_do_membro_e_guardado_tirado_e_esquecido_na_sessao_nova() {
        let mut room = Room::new();
        let marca = room.perfis_marca;
        let veio = room.apply(&ServerMessage::SeloDoMembro {
            pessoa: PersonId(4),
            selo: Some("um.selo".into()),
        });
        assert!(veio.perfis);
        assert_eq!(
            room.selos.get(&PersonId(4)).map(String::as_str),
            Some("um.selo")
        );
        assert_ne!(room.perfis_marca, marca);
        let marca = room.perfis_marca;
        let de_novo = room.apply(&ServerMessage::SeloDoMembro {
            pessoa: PersonId(4),
            selo: Some("um.selo".into()),
        });
        assert!(!de_novo.perfis);
        assert_eq!(room.perfis_marca, marca);
        room.apply(&ServerMessage::SeloDoMembro {
            pessoa: PersonId(4),
            selo: None,
        });
        assert!(room.selos.is_empty());
        room.apply(&ServerMessage::SeloDoMembro {
            pessoa: PersonId(5),
            selo: Some("outro.selo".into()),
        });
        let marca = room.perfis_marca;
        room.adopt(
            &SessionInfo {
                id: SessionId(2),
                person: PersonId(7),
                ssrc: Ssrc(700),
                server: "Casa".into(),
                voice_rooms: Vec::new(),
                channels: Vec::new(),
                permissions: Vec::new(),
            },
            "marcela",
        );
        assert!(room.selos.is_empty());
        assert_ne!(room.perfis_marca, marca);
    }

    #[test]
    fn tags_apresentacao_nao_muda_alias_ssrc_nem_snapshot() {
        let mut room = Room::new();
        for (id, tag) in [(1, "AAAA"), (2, "BBBB")] {
            room.apply(&ServerMessage::PersonPresent {
                profile: seele_proto::control::PersonProfile {
                    id: PersonId(id),
                    nickname: format!("teste#{tag}"),
                    roles: vec![],
                    material_e2ee: None,
                },
                ssrc: Ssrc(id as u32),
            });
            let changed = room.apply(&ServerMessage::IdentidadeApresentada {
                pessoa: PersonId(id),
                base: "teste".into(),
                tag: tag.into(),
            });
            assert!(changed.roster && changed.membros);
        }
        assert_eq!(room.ssrc_of("teste#AAAA"), Some(Ssrc(1)));
        assert_eq!(room.ssrc_of("teste#BBBB"), Some(Ssrc(2)));
        assert_eq!(room.ssrc_of("teste"), None);
        let retrato = crate::retrato::foto_da_sala(&room, None, None).retrato(String::new);
        assert_eq!(
            retrato.identidades_apresentadas[&1],
            ("teste".into(), "AAAA".into())
        );
        assert!(retrato.presentes.iter().any(|p| p.nickname == "teste#AAAA"));
    }
}

#[cfg(test)]
mod perfis_testes {
    //! O fold do perfil público (0.19, protocolo 12): `Perfis` em partes,
    //! `PerfilMudou`, a pendência e a fila de recusas.
    use super::*;
    use seele_proto::control::VoiceRoomInfo;
    use seele_proto::perfil::{
        CampoDoPerfil, Efeito, ErroDeCampo, ImagemDoPerfil, LadoDoPerfil, MotivoDoCampo,
        PerfilPublico, RecusaDePerfil, TipoDaImagem,
    };

    fn sala() -> Room {
        let mut room = Room::new();
        room.apply(&ServerMessage::Session {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: Vec::<VoiceRoomInfo>::new(),
            channels: Vec::new(),
            roles: Vec::new(),
            permissions: Vec::new(),
        });
        room
    }

    fn imagem(byte: u8) -> ImagemDoPerfil {
        ImagemDoPerfil {
            hash: [byte; 32],
            tipo: TipoDaImagem::Png,
            bytes: 10,
        }
    }

    fn perfil(pessoa: u64, revisao: u32, nome: &str) -> PerfilPublico {
        PerfilPublico {
            pessoa: PersonId(pessoa),
            revisao,
            nome_exibido: nome.into(),
            pronomes: String::new(),
            status: String::new(),
            bio: String::new(),
            cor: [0xf2, 0x52, 0x1f],
            efeito: Efeito::Nenhum,
            foto: None,
            capa: None,
        }
    }

    /// As partes só trocam o mapa na `ultima`: uma lista pela metade não apaga o
    /// perfil de quem ainda não chegou, e a marca anda **uma vez**.
    #[test]
    fn as_partes_de_perfis_so_valem_na_ultima() {
        let mut room = sala();
        let marca = room.perfis_marca;
        let meio = room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(1, 1, "ana")],
            ultima: false,
        });
        assert!(!meio.perfis, "uma parte sem `ultima` avisou a casca");
        assert!(room.perfis.is_empty());
        assert_eq!(room.perfis_marca, marca);

        let fim = room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(2, 4, "bruno")],
            ultima: true,
        });
        assert!(fim.perfis);
        assert_eq!(room.perfis_marca, marca + 1);
        assert_eq!(
            room.perfis_em_ordem()
                .iter()
                .map(|p| (p.pessoa.0, p.nome_exibido.as_str()))
                .collect::<Vec<_>>(),
            vec![(1, "ana"), (2, "bruno")]
        );

        // A volta de uma queda reenvia a lista: ela substitui, e quem saiu dela
        // sai do mapa.
        room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(2, 5, "bruno")],
            ultima: true,
        });
        assert_eq!(room.perfis.len(), 1);
        assert_eq!(room.perfis[&PersonId(2)].revisao, 5);
    }

    #[test]
    fn perfil_mudou_troca_so_aquele_perfil_e_sobe_a_marca() {
        let mut room = sala();
        room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(1, 1, "ana"), perfil(2, 1, "bruno")],
            ultima: true,
        });
        let marca = room.perfis_marca;
        let mut novo = perfil(1, 2, "Ana Maria");
        novo.foto = Some(imagem(9));
        let mudou = room.apply(&ServerMessage::PerfilMudou(novo.clone()));
        assert!(mudou.perfis);
        assert_eq!(room.perfis_marca, marca + 1);
        assert_eq!(room.perfis[&PersonId(1)], novo);
        assert_eq!(room.perfis[&PersonId(2)].nome_exibido, "bruno");
        // Pessoa que ninguém tinha: entra.
        room.apply(&ServerMessage::PerfilMudou(perfil(3, 1, "carla")));
        assert_eq!(room.perfis.len(), 3);
    }

    /// A pendência é da própria pessoa e sai quando o servidor confirma a imagem
    /// **daquele lado**; o perfil de outra pessoa não mexe nela.
    #[test]
    fn a_pendencia_sai_quando_a_imagem_do_lado_chega() {
        let mut room = sala();
        let mudou = room.apply(&ServerMessage::PendenciaDoPerfil {
            faltou: vec![LadoDoPerfil::Foto, LadoDoPerfil::Capa],
        });
        assert!(mudou.perfis);
        assert_eq!(
            room.pendencia_do_perfil,
            vec![LadoDoPerfil::Foto, LadoDoPerfil::Capa]
        );

        // Outra pessoa trocou a capa: nada muda para mim.
        let mut dela = perfil(1, 2, "ana");
        dela.capa = Some(imagem(1));
        room.apply(&ServerMessage::PerfilMudou(dela));
        assert_eq!(room.pendencia_do_perfil.len(), 2);

        // Eu escolhi a capa de novo: só ela sai.
        let mut meu = perfil(7, 2, "eu");
        meu.capa = Some(imagem(2));
        room.apply(&ServerMessage::PerfilMudou(meu.clone()));
        assert_eq!(room.pendencia_do_perfil, vec![LadoDoPerfil::Foto]);

        meu.foto = Some(imagem(3));
        room.apply(&ServerMessage::PerfilMudou(meu));
        assert!(room.pendencia_do_perfil.is_empty());
    }

    #[test]
    fn as_recusas_esperam_em_fila_ate_a_casca_ouvir() {
        let mut room = sala();
        let a = room.apply(&ServerMessage::PerfilRecusado {
            motivo: RecusaDePerfil::Campos,
            campos: vec![ErroDeCampo {
                campo: CampoDoPerfil::Bio,
                motivo: MotivoDoCampo::Longo,
            }],
        });
        room.apply(&ServerMessage::PerfilRecusado {
            motivo: RecusaDePerfil::RevisaoVelha,
            campos: Vec::new(),
        });
        assert!(a.recusa_de_perfil && a.any());
        assert_eq!(
            room.recusas_de_perfil.len(),
            2,
            "a segunda apagou a primeira"
        );
        assert_eq!(room.recusas_de_perfil[0].motivo, RecusaDePerfil::Campos);
        assert_eq!(room.recusas_de_perfil[0].campos.len(), 1);
        assert_eq!(
            room.perfis_marca, 0,
            "uma recusa não é uma mudança de perfil"
        );
    }

    /// A reconexão não herda perfil nenhum: o servidor reapresenta os que
    /// existem, e a marca anda para a casca ver o vazio.
    #[test]
    fn reconectar_nao_herda_perfis() {
        let mut room = sala();
        room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(1, 1, "ana")],
            ultima: true,
        });
        room.apply(&ServerMessage::PendenciaDoPerfil {
            faltou: vec![LadoDoPerfil::Foto],
        });
        // Meio de uma lista nova que não chegou ao fim.
        room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(9, 1, "x")],
            ultima: false,
        });
        let marca = room.perfis_marca;
        room.adopt(
            &SessionInfo {
                id: SessionId(2),
                person: PersonId(7),
                ssrc: Ssrc(700),
                server: "Casa".into(),
                voice_rooms: Vec::new(),
                channels: Vec::new(),
                permissions: Vec::new(),
            },
            "marcela",
        );
        assert!(room.perfis.is_empty());
        assert!(room.pendencia_do_perfil.is_empty());
        assert_eq!(room.perfis_marca, marca + 1);
        // A parte velha que sobrou não contamina a lista nova.
        room.apply(&ServerMessage::Perfis {
            parte: vec![perfil(2, 1, "bruno")],
            ultima: true,
        });
        assert_eq!(room.perfis.keys().map(|p| p.0).collect::<Vec<_>>(), vec![2]);
    }
}

#[cfg(test)]
mod mesa_de_texto_testes {
    //! A mesa mínima de texto da 1.0, do lado de quem recebe: a menção, as
    //! não lidas por canal, a editada e a lista de banidos.
    use seele_proto::control::{AlertReason, Banido, ChannelInfo, Membro};

    use super::*;

    const GERAL: ChannelId = ChannelId(1);
    const AVISOS: ChannelId = ChannelId(2);

    /// Uma sessão da pessoa 7, de apelido `ana` e marca `K7Q2`, com dois
    /// canais e nenhum aberto.
    fn sala() -> Room {
        let mut room = Room::new();
        room.apply(&ServerMessage::Session {
            id: SessionId(1),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: vec![
                ChannelInfo {
                    id: GERAL,
                    name: "geral".into(),
                },
                ChannelInfo {
                    id: AVISOS,
                    name: "avisos".into(),
                },
            ],
            roles: Vec::new(),
            permissions: Vec::new(),
        });
        room.apply(&ServerMessage::PersonRenamed {
            person: PersonId(7),
            nickname: "ana#K7Q2".into(),
        });
        room.apply(&ServerMessage::IdentidadeApresentada {
            pessoa: PersonId(7),
            base: "ana".into(),
            tag: "K7Q2".into(),
        });
        room
    }

    fn dita(id: u64, autor: u64, canal: ChannelId, corpo: &str) -> ServerMessage {
        ServerMessage::MessageReceived {
            channel: canal,
            id: MessageId(id),
            author: PersonId(autor),
            author_nickname: format!("pessoa {autor}"),
            at_seconds: 1_700_000_000,
            body: corpo.into(),
            replies_to: None,
            client_message_id: None,
            attachment: None,
        }
    }

    fn a_mensagem(room: &Room, canal: ChannelId, id: u64) -> &Message {
        room.mensagens_do_canal(canal)
            .iter()
            .find(|m| m.id == MessageId(id))
            .expect("a mensagem não está no canal")
    }

    /// **A menção de outra pessoa marca a mensagem e levanta o aviso, uma
    /// vez.** A mesma mensagem chegando de novo (o histórico que se sobrepõe
    /// ao que já está na tela) não levanta outro.
    #[test]
    fn ser_chamado_marca_a_mensagem_e_levanta_o_aviso_uma_vez() {
        let mut room = sala();
        room.open_channel(GERAL);

        let mudou = room.apply(&dita(1, 3, GERAL, "oi @Ana, vem cá"));
        assert!(a_mensagem(&room, GERAL, 1).mentions_me);
        assert!(mudou.notice, "ninguém foi avisado da menção");
        assert_eq!(
            room.notice.as_ref().map(|aviso| aviso.reason),
            Some(AlertReason::Mentioned)
        );

        assert!(room.dispensar_aviso());
        let de_novo = room.apply(&dita(1, 3, GERAL, "oi @Ana, vem cá"));
        assert!(!de_novo.notice, "a mesma mensagem avisou duas vezes");
        assert!(room.notice.is_none());
    }

    /// O que **não** é ser chamado: a própria mensagem, outro apelido que
    /// começa igual, um endereço de e-mail, e a marca de outra `ana`.
    #[test]
    fn o_que_nao_e_mencao_nao_marca_nem_avisa() {
        let mut room = sala();
        room.open_channel(GERAL);
        for (id, autor, corpo) in [
            (1, 7, "eu mesma: @ana"),
            (2, 3, "oi @anabela"),
            (3, 3, "escreva para x@ana.com"),
            (4, 3, "@ana#ZZZ9 é outra pessoa"),
            (5, 3, "a ana disse"),
        ] {
            let mudou = room.apply(&dita(id, autor, GERAL, corpo));
            assert!(!a_mensagem(&room, GERAL, id).mentions_me, "{corpo:?}");
            assert!(!mudou.notice, "{corpo:?} levantou o aviso");
        }
        assert!(room.notice.is_none());
        // E a marca certa chama.
        assert!(room.apply(&dita(6, 3, GERAL, "@ana#K7Q2")).notice);
    }

    /// **O histórico marca e não avisa.** Entre `esperar_historico` e o `Pong`
    /// da cerca, o que chega no canal é a conversa que já estava lá; depois
    /// do `Pong`, é alguém chamando agora. Um `Pong` de rotina, ou a cerca de
    /// outro canal, não fecha a deste.
    #[test]
    fn o_historico_marca_a_mencao_e_nao_levanta_o_aviso() {
        let mut room = sala();
        room.open_channel(GERAL);
        let carimbo = room.esperar_historico(GERAL);
        assert_eq!(
            crate::volta::canal_do_carimbo_do_historico(carimbo),
            Some(GERAL)
        );

        let mudou = room.apply(&dita(1, 3, GERAL, "ontem: @ana"));
        assert!(a_mensagem(&room, GERAL, 1).mentions_me);
        assert!(!mudou.notice, "uma menção do histórico levantou o aviso");
        assert!(room.notice.is_none());

        // Nem um `Pong` de rotina, nem o do buraco, nem o de entrada, nem a
        // cerca de outro canal fecham a página deste.
        for outro in [
            4,
            crate::volta::MARCA_DO_PING_DO_BURACO | 1,
            crate::assento::carimbo_da_entrada(1),
            crate::volta::carimbo_do_historico(AVISOS),
        ] {
            room.apply(&ServerMessage::Pong { timestamp: outro });
            assert!(
                !room.apply(&dita(100 + outro % 97, 3, GERAL, "@ana")).notice,
                "o `Pong` {outro:#x} fechou a página do histórico"
            );
        }

        room.apply(&ServerMessage::Pong { timestamp: carimbo });
        assert!(
            room.apply(&dita(900, 3, GERAL, "agora: @ana")).notice,
            "depois da cerca, a menção ao vivo não avisou"
        );
    }

    /// Os quatro carimbos de `Ping` não se confundem: o de rotina, o de
    /// entrada (bit 63), o do buraco (bit 62) e o do histórico (bit 61).
    #[test]
    fn o_carimbo_do_historico_nao_se_confunde_com_os_outros() {
        use crate::volta::{canal_do_carimbo_do_historico, carimbo_do_historico};
        for canal in [ChannelId(0), ChannelId(1), ChannelId(u32::MAX)] {
            let carimbo = carimbo_do_historico(canal);
            assert_eq!(canal_do_carimbo_do_historico(carimbo), Some(canal));
            assert_eq!(crate::assento::numero_do_carimbo(carimbo), None);
            assert_eq!(carimbo & crate::volta::MARCA_DO_PING_DO_BURACO, 0);
        }
        for outro in [
            0,
            1,
            u64::from(u32::MAX),
            crate::volta::MARCA_DO_PING_DO_BURACO | 5,
            crate::assento::carimbo_da_entrada(5),
            crate::volta::MARCA_DO_PING_DO_HISTORICO | (1 << 40),
            u64::MAX,
        ] {
            assert_eq!(canal_do_carimbo_do_historico(outro), None, "{outro:#x}");
        }
    }

    /// Editar pode pôr e tirar a menção, e não levanta aviso.
    #[test]
    fn a_edicao_refaz_a_marca_de_mencao_sem_avisar() {
        let mut room = sala();
        room.open_channel(GERAL);
        room.apply(&dita(1, 3, GERAL, "oi"));
        let mudou = room.apply(&ServerMessage::MessageEdited {
            channel: GERAL,
            id: MessageId(1),
            body: "oi @ana".into(),
        });
        let editada = a_mensagem(&room, GERAL, 1);
        assert!(editada.edited && editada.mentions_me);
        assert!(mudou.messages && !mudou.notice);
        room.apply(&ServerMessage::MessageEdited {
            channel: GERAL,
            id: MessageId(1),
            body: "oi".into(),
        });
        assert!(!a_mensagem(&room, GERAL, 1).mentions_me);
    }

    /// **As não lidas e as menções de cada canal, no retrato.** O que chega
    /// num canal fechado conta; o aberto fica em zero; e abrir zera.
    #[test]
    fn o_retrato_do_canal_leva_as_nao_lidas_e_as_mencoes() {
        let mut room = sala();
        room.open_channel(GERAL);
        room.open_channel(AVISOS);
        room.apply(&dita(1, 3, GERAL, "oi"));
        room.apply(&dita(2, 3, GERAL, "@ana, cadê você"));
        room.apply(&dita(3, 7, GERAL, "a própria não conta"));
        room.apply(&dita(4, 3, AVISOS, "@ana no canal aberto"));

        let canais = crate::retrato::lines_of(&room);
        let de = |id: ChannelId| {
            canais
                .iter()
                .find(|canal| canal.id == id.0)
                .expect("o canal sumiu do retrato")
        };
        assert_eq!((de(GERAL).nao_lidas, de(GERAL).mencoes), (2, 1));
        assert_eq!((de(AVISOS).nao_lidas, de(AVISOS).mencoes), (0, 0));
        assert!(de(AVISOS).open && !de(GERAL).open);

        room.open_channel(GERAL);
        let canais = crate::retrato::lines_of(&room);
        assert!(
            canais
                .iter()
                .all(|canal| canal.nao_lidas == 0 && canal.mencoes == 0),
            "abrir o canal não o marcou como lido: {canais:?}"
        );
    }

    /// **Sair de um canal não devolve como não lido o que foi lido nele.** O
    /// que chegou com o canal aberto foi visto; só o que chega depois conta.
    #[test]
    fn o_que_chegou_com_o_canal_aberto_nao_volta_como_nao_lido() {
        let mut room = sala();
        room.open_channel(GERAL);
        room.apply(&dita(1, 3, GERAL, "lida na hora"));
        room.apply(&dita(2, 3, GERAL, "@ana lida na hora"));
        room.open_channel(AVISOS);
        assert_eq!(
            (room.nao_lidas(GERAL), room.mencoes_nao_lidas(GERAL)),
            (0, 0),
            "trocar de canal devolveu como não lido o que estava na tela"
        );
        room.apply(&dita(3, 3, GERAL, "esta sim, @ana"));
        assert_eq!(
            (room.nao_lidas(GERAL), room.mencoes_nao_lidas(GERAL)),
            (1, 1)
        );
        // E voltar ao canal e sair de novo zera outra vez.
        room.open_channel(GERAL);
        room.open_channel(AVISOS);
        assert_eq!(room.nao_lidas(GERAL), 0);
    }

    /// A página do histórico que acaba de chegar depois de a pessoa já ter
    /// trocado de canal não vira uma pilha de não lidas.
    #[test]
    fn o_historico_que_chega_atrasado_nao_conta_como_nao_lido() {
        let mut room = sala();
        room.open_channel(GERAL);
        let carimbo = room.esperar_historico(GERAL);
        room.open_channel(AVISOS);
        room.apply(&dita(1, 3, GERAL, "antiga"));
        room.apply(&dita(2, 3, GERAL, "antiga, @ana"));
        assert_eq!(
            (room.nao_lidas(GERAL), room.mencoes_nao_lidas(GERAL)),
            (0, 0)
        );
        room.apply(&ServerMessage::Pong { timestamp: carimbo });
        room.apply(&dita(3, 3, GERAL, "nova"));
        assert_eq!(room.nao_lidas(GERAL), 1);
    }

    /// O que chega num canal fechado mexe na lista de canais (o número de não
    /// lidas mora lá); o que chega no aberto, a própria e o histórico, não.
    #[test]
    fn so_o_que_muda_a_contagem_avisa_a_lista_de_canais() {
        let mut room = sala();
        room.open_channel(GERAL);
        assert!(!room.apply(&dita(1, 3, GERAL, "no aberto")).channels);
        assert!(room.apply(&dita(2, 3, AVISOS, "no fechado")).channels);
        assert!(!room.apply(&dita(3, 7, AVISOS, "a própria")).channels);
        room.esperar_historico(AVISOS);
        assert!(!room.apply(&dita(4, 3, AVISOS, "histórico")).channels);
        let apagada = room.apply(&ServerMessage::MessageRemoved {
            channel: AVISOS,
            id: MessageId(2),
        });
        assert!(apagada.channels && apagada.messages);
    }

    /// **A resposta sobrevive ao «tentar de novo».** A pendente guarda a quem
    /// responde, e a repetição da volta — que reanota sem dizer nada — manda a
    /// mesma mensagem, e não uma solta.
    #[test]
    fn a_pendente_guarda_a_quem_responde_e_a_repeticao_a_mantem() {
        let mut room = sala();
        room.open_channel(GERAL);
        let chave = ClientMessageId(41);
        room.anotar_resposta(GERAL, chave, "concordo".into(), Some(MessageId(9)), 0);
        assert_eq!(room.pendentes[0].replies_to, Some(MessageId(9)));

        room.envios_sem_resposta();
        let repetir = crate::volta::repetir(&mut room, chave, 0);
        assert_eq!(
            repetir,
            crate::volta::Repetir::Mandar {
                canal: GERAL,
                corpo: "concordo".into(),
                responde_a: Some(MessageId(9)),
                chave,
            }
        );
        assert_eq!(
            room.pendentes[0].replies_to,
            Some(MessageId(9)),
            "repetir desfez a quem a mensagem responde"
        );
        // E a que não responde a nada continua não respondendo.
        room.anotar_envio(GERAL, ClientMessageId(42), "solta".into(), 0);
        assert_eq!(room.pendentes[1].replies_to, None);
    }

    /// O retrato da lista de banidos leva os números crus e o apelido como
    /// veio.
    #[test]
    fn o_retrato_dos_banidos_e_o_que_o_servidor_listou() {
        let mut room = sala();
        room.apply(&ServerMessage::Banidos {
            banidos: vec![banido(3, "kaworu#A001")],
            ultima: true,
        });
        let json = serde_json::to_value(crate::retrato::banidos_de(&room)).expect("json");
        assert_eq!(
            json,
            serde_json::json!([{
                "person": 3,
                "nickname": "kaworu#A001",
                "reason": "spam",
                "expires_at": null,
                "issued_by": 7,
            }])
        );
    }

    fn banido(id: u64, apelido: &str) -> Banido {
        Banido {
            person: PersonId(id),
            nickname: apelido.into(),
            reason: Some("spam".into()),
            expires_at: None,
            issued_by: Some(PersonId(7)),
        }
    }

    /// A lista de banidos chega em partes e só vale inteira na `ultima`; uma
    /// lista nova troca a anterior, e não soma com ela.
    #[test]
    fn os_banidos_chegam_em_partes_e_a_lista_nova_troca_a_velha() {
        let mut room = sala();
        let parte = room.apply(&ServerMessage::Banidos {
            banidos: vec![banido(3, "kaworu")],
            ultima: false,
        });
        assert!(!parte.banidos && room.banidos.is_empty());
        let fim = room.apply(&ServerMessage::Banidos {
            banidos: vec![banido(4, "gendo")],
            ultima: true,
        });
        assert!(fim.banidos && fim.any());
        assert_eq!(
            room.banidos.iter().map(|b| b.person.0).collect::<Vec<_>>(),
            vec![3, 4]
        );
        room.apply(&ServerMessage::Banidos {
            banidos: vec![banido(4, "gendo")],
            ultima: true,
        });
        assert_eq!(room.banidos, vec![banido(4, "gendo")]);
    }

    /// Quem volta a ser membro sai da lista de banidos de todo mundo que a
    /// tinha na mão, e entra no FORA DO AR.
    #[test]
    fn quem_volta_a_ser_membro_sai_da_lista_de_banidos() {
        let mut room = sala();
        room.apply(&ServerMessage::Banidos {
            banidos: vec![banido(3, "kaworu"), banido(4, "gendo")],
            ultima: true,
        });
        let mudou = room.apply(&ServerMessage::MembroNovo {
            membro: Membro {
                id: PersonId(3),
                nickname: "kaworu".into(),
            },
        });
        assert!(mudou.banidos && mudou.membros);
        assert_eq!(room.banidos, vec![banido(4, "gendo")]);
        assert_eq!(room.fora_do_ar(), vec![(PersonId(3), "kaworu".to_owned())]);
        // Um membro novo de verdade não mexe na lista.
        let outro = room.apply(&ServerMessage::MembroNovo {
            membro: Membro {
                id: PersonId(9),
                nickname: "novata".into(),
            },
        });
        assert!(!outro.banidos);
    }

    /// A lista de banidos é de uma conexão: a seguinte não a herda.
    #[test]
    fn reconectar_nao_herda_a_lista_de_banidos() {
        let mut room = sala();
        room.apply(&ServerMessage::Banidos {
            banidos: vec![banido(3, "kaworu")],
            ultima: true,
        });
        room.apply(&ServerMessage::Session {
            id: SessionId(2),
            person: PersonId(7),
            ssrc: Ssrc(701),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: Vec::new(),
            roles: Vec::new(),
            permissions: Vec::new(),
        });
        assert!(room.banidos.is_empty());
    }
}

#[cfg(test)]
mod pela_ponte_testes {
    //! A marca «entrou pela ponte de Maria» (protocolo 14, ADR 0074): a
    //! `PelaPonte` chega atrás do `PersonPresent`, vai à lista de presentes do
    //! retrato, sai com `None` e com a `PersonGone`.
    use super::*;

    fn chega(room: &mut Room, id: u64, apelido: &str) {
        room.apply(&ServerMessage::PersonPresent {
            profile: seele_proto::control::PersonProfile {
                id: PersonId(id),
                nickname: apelido.into(),
                roles: vec![],
                material_e2ee: None,
            },
            ssrc: Ssrc(id as u32),
        });
    }

    fn marca_de(room: &Room, id: u64) -> Option<String> {
        crate::retrato::presentes_de(room)
            .into_iter()
            .find(|p| p.id == id)
            .and_then(|p| p.pela_ponte)
    }

    #[test]
    fn a_marca_chega_a_lista_de_presentes_e_sai_com_none() {
        let mut room = Room::new();
        chega(&mut room, 1, "ana");
        chega(&mut room, 2, "bia");
        let mudou = room.apply(&ServerMessage::PelaPonte {
            pessoa: PersonId(2),
            ponte: Some("Maria".into()),
        });
        assert!(mudou.roster, "a lista de pessoas tem de redesenhar");
        assert_eq!(marca_de(&room, 2).as_deref(), Some("Maria"));
        assert_eq!(marca_de(&room, 1), None, "quem entrou direto não tem marca");

        room.apply(&ServerMessage::PelaPonte {
            pessoa: PersonId(2),
            ponte: None,
        });
        assert_eq!(marca_de(&room, 2), None, "voltou por outro caminho");
    }

    #[test]
    fn quem_sai_leva_a_marca_junto() {
        let mut room = Room::new();
        chega(&mut room, 2, "bia");
        room.apply(&ServerMessage::PelaPonte {
            pessoa: PersonId(2),
            ponte: Some("Maria".into()),
        });
        room.apply(&ServerMessage::PersonGone {
            person: PersonId(2),
        });
        chega(&mut room, 2, "bia");
        assert_eq!(
            marca_de(&room, 2),
            None,
            "a volta direta de quem tinha saído não herda a marca da entrada anterior"
        );
    }
}
