//! Control-channel messages.
//!
//! `specs/02-protocolo.md` carries these on "bidirectional stream #0, long
//! lived": handshake, state, presence, commands. Text goes on its own ephemeral
//! streams so that fetching five thousand messages of history cannot delay a
//! presence event, and voice goes on datagrams.
//!
//! # Three gaps in `specs/02-protocolo.md` closed here
//!
//! Found while implementing M1 and M2; see `docs/plano-m0-m1.md`.
//!
//! - **G1.** The spec says the client resolves `ssrc → person` "from the table
//!   received on the control channel", but no control message carried an `ssrc`,
//!   and a client had no way to learn its own. [`ServerMessage::Session`] and
//!   [`ServerMessage::PersonJoined`] now carry it.
//! - **G8.** "Isolamento total" (deafen) is defined in
//!   `specs/07-estetica.md` and bound to a key in `specs/06-clientes-gui.md`,
//!   but had no protocol representation, so a roster could not show who was not
//!   listening. [`PersonState`] carries it beside the mudo.
//! - **G9.** `EnviarMensagem` is documented as "idempotent by `client_msg_id`"
//!   while the field was missing from its payload. It is explicit here.
//!
//! # Every reason is an enum
//!
//! `specs/02-protocolo.md`: "All error reasons are enumerated. No free-form
//! string reaches the interface — the shell decides how to present each
//! variant." That is why [`DisconnectReason`] and [`AlertReason`] are enums and
//! why a failed handshake reports [`DisconnectReason::CredentialRejected`]
//! rather than a sentence.
//!
//! The one place text does cross is the `operator_text` field of
//! [`ServerMessage::Alert`], and it is not an exception to the rule: an
//! operator's own words about their own server are data, not an error reason. It
//! is `Option` so the interface can render the enumerated reason with or without
//! it.

use serde::{Deserialize, Serialize};

use crate::ids::{
    AttachmentId, ChannelId, ClientMessageId, MessageId, PersonId, RoleId, ScreenId, SessionId,
    Ssrc, VoiceRoomId,
};
use crate::version::PROTOCOL_VERSION;

/// Largest control frame this build will accept, including the version byte.
///
/// `specs/08-seguranca.md`: every network input is size-limited before
/// allocating. Control frames are small by design — history and other bulk
/// transfers use their own streams — so this is generous rather than tight.
pub const MAX_FRAME_LEN: usize = 16 * 1024;

/// Longest text message body, in bytes.
///
/// `specs/02-protocolo.md` leaves the limit open; 4 KiB is far more than a chat
/// channel and far less than anything that would strain a frame.
pub const MAX_BODY_LEN: usize = 4 * 1024;

/// Longest nickname, in bytes.
pub const MAX_NICKNAME_LEN: usize = 32;

/// Longest client name, in bytes.
pub const MAX_CLIENT_NAME_LEN: usize = 64;

/// Longest voice room or Channel name, in bytes.
///
/// A name is a label in a list, not a description. Long enough for
/// `SALA-01 CENTRAL` several times over, short enough that no shell has to
/// decide where to cut one off.
pub const MAX_CHANNEL_NAME_LEN: usize = 48;

/// Largest number of people a voice room may be created with.
///
/// `specs/04-servidor-seele.md` sizes the target at "50 sessões e 5 voice_rooms
/// ativos em 1 vCPU / 512 MB", so this is five times the whole server: generous
/// rather than tight, and there to stop a `u16` of 65 535 being written into a
/// room nobody could fill.
pub const MAX_VOICE_ROOM_LIMIT: u16 = 250;

/// Longest operator-supplied alert text, in bytes.
pub const MAX_ALERT_TEXT_LEN: usize = 512;

/// Largest server icon, in bytes.
///
/// An icon is the one thing in this enum a stranger's machine both **stores**
/// and **re-broadcasts**, so the number is a security limit and not a taste.
/// Three things fix it:
///
/// - **It travels in a frame of its own, never inside
///   [`ServerMessage::Session`]**, so the only thing it shares
///   [`MAX_FRAME_LEN`] with is the postcard header. At 8 KiB the message sits
///   at half the frame cap, which keeps the two refusals distinguishable: an
///   oversized icon is refused *as an icon* rather than as a frame nobody can
///   explain. ADR 0032 refused the icon inside the handshake for the same
///   reason it is not there now — a decoration must never cost the connection.
/// - **8 KiB accepts the picture and refuses the photograph.** A 256×256 PNG
///   of flat shapes with alpha — a badge, which is all this is ever drawn as —
///   lands between 2 and 6 KiB. Anything that needs more than 8 KiB at that
///   size is a photograph, and a photograph shrunk to a badge is unreadable
///   anyway.
/// - **Whoever hosts pays for it fifty times.** Changing the icon writes one
///   row and then sends it to every connected session; `specs/04-servidor-seele.md`
///   sizes a server at ~50 people, so one change costs 50 × 8 KiB ≈ 400 KiB of a
///   home upstream. That is a hiccup. With no ceiling at all the same act is an
///   upload channel with a fifty-fold amplifier pointed at a machine somebody
///   runs in their living room, which is the whole reason there is a number
///   here rather than a shrug.
///
/// ADR 0032 wrote 16 KiB into its "when it is wanted" section, before there was
/// a frame to put it in; halving it is what buys the property above — the icon
/// can never be the reason a control frame is refused.
pub const MAX_SERVER_ICON_LEN: usize = 8 * 1024;

/// Largest side of a server icon, in pixels.
///
/// Not redundant with [`MAX_SERVER_ICON_LEN`], and this is the half that is easy
/// to leave out: PNG compresses uniform colour to almost nothing, so 8 KiB is
/// enough to declare a 20 000 × 20 000 image that costs 1.6 GB the moment
/// anything decodes it. The bytes are small; the picture is not. Refusing the
/// **declared** size here is what stops a decoration from being an
/// out-of-memory kill on every machine that draws it.
///
/// 256 because the badge it is drawn in is 56 px in the v3 comp, and 256 covers
/// that at four times the density with nothing left over.
pub const MAX_SERVER_ICON_SIDE: u32 = 256;

/// Longest sender-chosen file name, in bytes.
///
/// No servidor o nome nunca chega ao sistema de arquivos — ADR 0027 guarda o
/// blob sob o SHA-256 do próprio conteúdo —, e ali isto limita o que uma casca
/// tem de desenhar. Do lado de quem recebe, o nome vira nome de arquivo ao
/// salvar, e este é também o teto de lá: 255 bytes cabem no limite de nome dos
/// sistemas de arquivos dos três sistemas, e `seele_core::anexo_no_disco` corta
/// o radical para que «foto (2).png» ainda caiba. Long enough for anything a
/// camera or a phone produces, short enough that no shell has to decide where
/// to cut one off.
pub const MAX_FILE_NAME_LEN: usize = 255;

/// Longest declared content type, in bytes.
///
/// A claim, not a fact. `image/png` is ten bytes; the slack is for parameters
/// nobody here reads.
pub const MAX_DECLARED_TYPE_LEN: usize = 128;

/// Whether an attachment's bytes are still there.
///
/// Enumerated, and not a sentence: ADR 0027 makes expiry a state the shell
/// presents however it presents every other enumerated reason. The row survives
/// the bytes precisely so this can be said at all — a message whose attachment
/// row had been deleted would draw as a message with nothing in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachmentState {
    /// The bytes are on the server and may be fetched.
    Available,
    /// The bytes were evicted to keep the server under its ceiling.
    ///
    /// The name and the size are still here, which is the point.
    Expired,
}

/// A file hanging off a message, as a client sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentInfo {
    /// What to ask for when downloading.
    pub id: AttachmentId,
    /// The name the sender gave it.
    pub file_name: String,
    /// The type the sender claimed.
    ///
    /// **A claim.** ADR 0027: only a short list of image types is ever drawn
    /// inline, and only when the bytes agree with the claim. Everything else is
    /// a file with a name and a size. This is not about trusting the file; it
    /// is about which decoder the bytes go to.
    pub declared_type: String,
    /// How many bytes it was.
    pub byte_size: u64,
    /// Whether the bytes are still there.
    pub state: AttachmentState,
}

/// Why a server would not take, or would not hand back, a file.
///
/// Every one of these is a refusal somebody is waiting on, so each says
/// something a shell can turn into a different sentence. A single
/// "attachment failed" would leave a person retrying a file that will never fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachmentRefusal {
    /// The person lacks [`Permission::AttachFile`].
    NotAllowed,
    /// Larger than this server's per-file limit.
    ///
    /// Carries the limit, because "too big" without a number sends somebody to
    /// try again with a file that is also too big.
    TooLarge {
        /// The largest file this server accepts, in bytes.
        limit: u64,
    },
    /// Every byte of the ceiling is held by transfers already under way.
    ///
    /// Distinct from [`Self::TooLarge`]: this one passes if it is tried again
    /// in a moment, and the other never will.
    NoRoom,
    /// The stream ended before the declared number of bytes arrived, or carried
    /// more.
    SizeMismatch,
    /// The bytes did not hash to what the header declared.
    ///
    /// The one question ADR 0027 says a server can answer about a file: did it
    /// arrive whole. It says nothing about whether the file is good.
    HashDidNotMatch,
    /// The person is sending bytes faster than their budget.
    RateLimited,
    /// This server is not storing attachments at all.
    Unavailable,
    /// No such attachment, or it belongs to a channel this person may not read.
    NotFound,
    /// The bytes were evicted to keep the server under its ceiling.
    Expired,
    /// The header was not a header, or a field was outside its bounds.
    Malformed,
}

/// Por que uma mensagem de texto não foi gravada.
///
/// # Por que ela precisa existir
///
/// Porque sem ela «não foi gravada» não tinha como chegar a quem escreveu. O
/// `Alert`/`PermissionDenied` da recusa global não diz **qual** mensagem, e a
/// confirmação de que uma mensagem existe é o `MessageReceived` que volta com o
/// `client_message_id` dela — então a ausência de confirmação era a única
/// notícia do fracasso, e ausência não é notícia: o texto tinha sumido do campo
/// antes de qualquer resposta (R05 da revisão da v15).
///
/// Uma variante por motivo, como em [`AttachmentRefusal`], e pela mesma razão:
/// `PermissionDenied` volta ao pedir de novo daqui a um instante e
/// [`Self::NoSuchChannel`] nunca volta. Uma frase única deixaria a casca
/// tentando de novo para sempre o que jamais vai passar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageRefusal {
    /// Sem [`Permission::WriteChannel`], ou sem o papel mínimo deste canal.
    ///
    /// Lida no instante do envio e não no aperto de mão: uma sessão viva cuja
    /// escrita foi revogada escreve até reconectar, e isso era o R08.
    PermissionDenied,
    /// O canal não está no banco deste servidor.
    ///
    /// Apagado enquanto a mensagem viajava, ou nunca existente. Conferido
    /// **antes** de enfileirar: é o destino inválido de uma pessoa que fazia o
    /// lote inteiro de outras falhar na chave estrangeira (R04).
    NoSuchChannel,
    /// O corpo passa de [`MAX_BODY_LEN`] **bytes**.
    ///
    /// Carrega o teto porque «longo demais» sem número manda alguém cortar no
    /// escuro — e o descompasso que isto conserta era exatamente de unidade: a
    /// janela contava caracteres e o contrato conta bytes, então 3.000 letras
    /// `á` caíam de um teto que a tela dizia caber.
    TooLong {
        /// O maior corpo que este servidor aceita, em bytes.
        limit: u32,
    },
    /// O armazenamento não aceitou a gravação.
    ///
    /// Transitória por natureza — disco cheio, banco travado. Distinta das de
    /// cima porque esta é a única em que tentar de novo é a coisa certa a fazer.
    StorageFailed,
    /// A chave repetida é a de uma mensagem que a moderação **apagou**.
    ///
    /// Quem escreveu caiu, a moderação apagou a mensagem, e o cliente a repetiu
    /// com a mesma chave ao voltar. Ela não é gravada de novo e não é anunciada
    /// a ninguém; só quem repetiu recebe esta recusa, e a pendente dele fecha.
    /// Tentar de novo nunca passa. Até aqui a repetição devolvia a linha
    /// apagada como gravação, e o escritor a anunciava a todo o canal, em
    /// branco.
    ///
    /// Nasceu no rascunho da linha 1: um servidor só a escreve para quem a
    /// conhece ([`crate::vocabulario::desde_a_recusa`]).
    Apagada,
    /// **O servidor é cego** (protocolo 16, ADR 0076) e o corpo não é um
    /// envelope cego: nada foi guardado. Só a quem negociou o 16.
    ServidorCego,
}

/// Length of an Ed25519 public key, in bytes. ADR 0004.
pub const PUBLIC_KEY_LEN: usize = 32;

/// Length of an Ed25519 signature, in bytes.
pub const SIGNATURE_LEN: usize = 64;

/// Longest authentication proof, in bytes.
///
/// An Ed25519 signature is 64 bytes (ADR 0004); the slack is for whatever a
/// password fallback needs.
pub const MAX_PROOF_LEN: usize = 256;

/// O tamanho **exato** do nonce de um `Challenge`.
///
/// Até a 0.15 o nonce podia ter até [`MAX_PROOF_LEN`] bytes, e o cliente
/// assinava o que viesse. O S2 fixa o tamanho e amarra a prova à impressão do
/// servidor ([`crate::assinatura::prova_de_cliente`]): um tamanho exato é o que
/// deixa o cliente recusar, antes de assinar, qualquer outra coisa.
pub const NONCE_LEN: usize = 32;

/// O teto do assento do E2EE, nos dois sentidos.
///
/// **O assento vai sempre `None` no Servidor 1.0.** Ele existe porque um campo
/// novo numa mensagem que já existe não pode chegar numa 1.x — o postcard lê
/// campo por posição (ADR 0058) —, e o E2EE de mídia por sala
/// (`specs/08-seguranca.md`) vai precisar que cada pessoa publique, uma vez
/// por sessão, um material de acordo de chave assinado pela identidade. 256
/// bytes cabem uma chave X25519, a assinatura dela e folga; é o mesmo teto da
/// prova. Adendo de 08/10/2026, §10.
pub const MAX_MATERIAL_E2EE_LEN: usize = 256;

/// O teto do identificador de um MOD nos pedidos, nos avisos e no tema.
///
/// 128, como o `ModRequest` sempre conferiu e o volume do ADR 0048 também
/// (`volume::MAX_MOD_ID_LEN`). O anúncio usa um teto menor
/// ([`MAX_MOD_ID_LEN`], 96), porque ele soma doze MODs num quadro.
pub const MAX_ID_DO_MOD_NOS_PEDIDOS: usize = 128;

/// O teto, no fio, de uma carga de MOD: o pedido, o aviso da metade de
/// servidor e os valores do tema.
///
/// **Largo de propósito, e o mesmo para os três** (rascunho da API 6, §14,
/// decidido em 08/10/2026). Um teto de fio não sobe numa 1.x: uma build 1.0
/// recusaria com `FieldTooLong` o quadro maior de uma 1.1, e a sessão cairia. O
/// limite que a API dá a um MOD (por exemplo, 1 KiB e 4 por segundo para o
/// aviso) é do runtime, e pode mudar sem tocar no fio.
pub const MAX_CARGA_DE_MOD: usize = 12 * 1024;

/// O tema que um servidor aplica, como dado do servidor (rascunho da API 6,
/// §9 e §14).
///
/// **Os valores viajam como o JSON do tema, opaco no fio.** A forma do tema
/// ainda cresce (os tokens por região, o modo, a densidade, e o `decorar` da
/// API 7), e uma estrutura no postcard congelaria hoje campos que nem estão
/// decididos. Quem confere os valores é o produto, que mede o contraste: o MOD
/// declara, o produto mede (ADR 0029).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemaDoServidor {
    /// O MOD que declarou o tema: o que o manifesto autoriza (`"tema": true`)
    /// e quem administra escolheu, um por servidor (rascunho da API 6, §9).
    pub mod_id: String,
    /// O JSON do tema, como o `v6.json` o define. Até [`MAX_CARGA_DE_MOD`].
    pub valores: String,
}

/// Quantas APIs de MOD um `Hello` pode dizer que roda.
///
/// Uma build roda poucas: a 0.15 roda três (3, 4 e 5), e a 0.16 roda uma. Oito
/// é folga para uma linha inteira, e um teto pequeno é o que cabe a um campo
/// que chega antes de qualquer autenticação.
pub const MAX_APIS_DE_MOD: usize = 8;

/// Tamanho de uma impressão digital em hex.
///
/// Um SHA-256 em hexadecimal são exatamente 64 caracteres — nem mais, nem
/// menos, o mesmo tamanho que [`crate::uri`] já confere para o `fp=` do
/// `seele://`. É um tamanho **exato**, e não um teto: ver
/// [`check_impressao`]. Se a impressão bate com um certificado de verdade é o
/// que o aperto de mão descobre, e é para isso que
/// [`MotivoDeFalhaDePar::ImpressaoNaoBate`] existe.
pub const IMPRESSAO_LEN: usize = 64;

// ------------------------------------------------- os tetos do anúncio de MODs
//
// ADR 0045. O anúncio é a primeira coisa que quem entra lê de um servidor com
// MOD, e ele viaja num quadro de controle como qualquer outro — portanto dentro
// dos 16 KiB de [`MAX_FRAME_LEN`]. Os números abaixo existem para que um
// servidor não consiga montar um anúncio que não cabe, e o teste
// `um_anuncio_cheio_ainda_cabe_num_quadro` prova que eles somam menos que o
// quadro.

/// Quantos MODs um servidor pode exigir de uma vez.
///
/// **É teto de quadro, e não de gosto.** Um servidor que precise de mais que
/// isto encontra a recusa em vez de um anúncio cortado pela metade — que seria
/// a instalação parcial silenciosa que o ADR 0029 nomeia e o 0045 herda. Quem
/// hospeda lê no log qual é o número e quantos ele ligou.
pub const MAX_MODS_NO_ANUNCIO: usize = 12;

/// Teto de `autor/nome`.
pub const MAX_MOD_ID_LEN: usize = 96;

/// Teto da versão que o autor declara. Nunca lida por nós, então só o tamanho.
pub const MAX_MOD_VERSION_LEN: usize = 32;

/// Teto do endereço do repositório público.
pub const MAX_MOD_REPO_LEN: usize = 256;

/// Quantos alcances um MOD pode declarar.
pub const MAX_REACH_ITENS: usize = 16;

/// Teto de cada nome de alcance, em **bytes** UTF-8 — na linha 2.
///
/// Era 32, e o MESA 4.0.0 publicado declara itens de 43 e 34 bytes: a 0.17 o
/// instalava e recusava o anúncio do servidor que o ligasse. Subiu para 48 só
/// na linha 2 — esta build não fala outra (`version::VERSAO_MINIMA`) —, e não
/// para 64: medido, o anúncio cheio (12 MODs, 16 itens) passa do quadro de
/// [`MAX_FRAME_LEN`] acima de 55 bytes por item (18020 bytes com 64); com 48
/// ele dá 14948. O `read_manifest` confere o mesmo teto na instalação
/// (`mods::Refused::AlcanceGrandeDemais`), para nenhum pacote instalado ficar
/// sem poder ser anunciado.
pub const MAX_REACH_LEN: usize = 48;

/// Quantos endereços de rede local uma declaração de par leva
/// ([`ClientMessage::EmprestarSubida`]).
///
/// Um a menos que [`crate::tunel::MAX_ENDERECOS_DE_TUNEL`], e a conta é a
/// razão: o servidor acrescenta o endereço público de quem declarou e manda a
/// soma a **outra pessoa** numa apresentação. Uma entrada que aceitasse mais
/// do que a saída comporta faria a mensagem dessa outra pessoa não codificar.
pub const MAX_LOCAIS_DE_PAR: usize = crate::tunel::MAX_ENDERECOS_DE_TUNEL - 1;

/// Why a control frame could not be handled.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ControlError {
    /// An empty frame carries not even a version.
    #[error("control frame is empty")]
    Empty,

    /// Longer than [`MAX_FRAME_LEN`].
    #[error("control frame is {len} bytes, over the {MAX_FRAME_LEN}-byte limit")]
    TooLong {
        /// Length received.
        len: usize,
    },

    /// A version outside this build's [`crate::version::FAIXA`].
    ///
    /// `found` é o número de quem mandou, e é por ele que se sabe a linha do
    /// outro lado: ver [`crate::version::linha_de`].
    #[error("frame announces protocol {found}, this build implements {expected}")]
    UnsupportedVersion {
        /// Version in the frame.
        found: u8,
        /// Version this build implements.
        expected: u8,
    },

    /// The bytes after the version byte are not a message.
    #[error("frame body is malformed")]
    Malformed,
    /// Um ordinal guardado para uma variante que ainda não existe (o
    /// importador, ADR 0077): nunca é mensagem válida.
    #[error("frame carries a reserved message ordinal")]
    Reservado,

    /// A field exceeded its documented limit.
    #[error("field `{field}` is {len} bytes, over its {limit}-byte limit")]
    FieldTooLong {
        /// Which field.
        field: &'static str,
        /// Length received.
        len: usize,
        /// Limit for that field.
        limit: usize,
    },

    /// A numeric field held a value that is not a number, or is out of range.
    ///
    /// Found by fuzzing on the first run. `specs/02-protocolo.md` derives the
    /// Sync Ratio from RTT, jitter and loss, so a `NaN` in any of them poisons
    /// the product's signature metric — and silently, because every comparison
    /// against `NaN` is false and the band logic in
    /// `specs/07-estetica.md` would fall through to the wrong branch
    /// rather than error.
    #[error("field `{field}` holds a value outside its allowed range")]
    FieldOutOfRange {
        /// Which field.
        field: &'static str,
    },
}

/// Presence, as announced by the person.
///
/// Deliberately short. `specs/00-visao-geral.md` names "published presence" as
/// one of the things that made the tools it is reacting against unpleasant, so
/// this stays a hint the person sets rather than anything inferred from activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presence {
    /// Present and available.
    Available,
    /// Connected but not paying attention.
    Away,
    /// Present and asking not to be interrupted.
    DoNotDisturb,
}

/// One permission. `specs/04-servidor-seele.md`, enumerated with no expression
/// system: "the complexity does not pay for itself at the target scale".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Permission {
    /// See that a voice room exists.
    ViewVoiceRoom,
    /// Enter a voice room.
    EnterVoiceRoom,
    /// Transmit voice.
    Speak,
    /// Read o canal.
    ReadChannel,
    /// Post to o canal.
    WriteChannel,
    /// Delete somebody else's message.
    RemoveMessage,
    /// Move a person between voice_rooms.
    MovePerson,
    /// Disconnect a person.
    Kick,
    /// Bar a person from returning.
    Ban,
    /// Create and configure voice_rooms.
    ManageVoiceRooms,
    /// Create and assign roles.
    ManageRoles,
    /// Everything else about the server.
    AdministerServer,

    /// Put a file on the server's disk. ADR 0027.
    ///
    /// **Not folded into [`Self::WriteChannel`].** "May write" and "may put a
    /// gigabyte on my laptop" are different questions, and the point of hosting
    /// for your own friends is being able to answer the second one separately.
    /// The permission is what the ceiling cannot do: the ceiling bounds the
    /// disk, and nothing bounds *whose* history gets pushed out of it — so the
    /// only real lever over that is deciding who may push.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives: a build
    /// one protocol version older refuses the frame rather than reading this as
    /// a permission it already understands.
    ///
    /// Migration 3 seeds it on Commander, Operator and Person, and **denies it
    /// explicitly on Observer** rather than merely leaving it out — the schema
    /// already writes why on the Observer's channel: denying on purpose makes
    /// granting Observer to somebody who is also a pessoa *silence* them,
    /// instead of quietly doing nothing.
    AttachFile,

    // ---- cargos e permissões, SEELE 0.17 (ADR 0064) ----
    //
    // No fim, pela regra do ADR 0058: os ordinais de cima não se mexem.
    /// Transmitir a tela na sala de voz em que se está.
    ///
    /// Até a 0.16 a tela pegava carona no [`Self::Speak`]. A migração 18
    /// espelha: quem concedia ou negava `Speak` concede ou restringe esta, e
    /// transmitir continua exatamente igual a falar até alguém separar.
    ///
    /// **A câmera é desta permissão também** (protocolo 13): ela vai pelo
    /// caminho da tela e no lugar dela, com o mesmo `StartScreenShare`, e não
    /// ganhou um bit próprio.
    ShareScreen,
    /// O equivalente do ADMINISTRATOR do Discord: implica todas as permissões,
    /// inclusive as de MOD.
    ///
    /// Limites (ADR 0064): não passa por cima da restrição de cargo, nem da
    /// hierarquia, nem das ações locais da máquina que hospeda.
    Administrator,
}

/// A role and the permissions it carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    /// Identifier.
    pub id: RoleId,
    /// Display name. One of Commander, Operator, Person, Observer for the four
    /// defaults in `specs/04-servidor-seele.md`, but operators may add more.
    pub name: String,
    /// What the role allows.
    ///
    /// `specs/04-servidor-seele.md`: denied beats granted, and there is no tree
    /// inheritance. A permission absent from every one of a person's roles is
    /// denied.
    pub permissions: Vec<Permission>,
}

/// A person as other people see them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonProfile {
    /// Account identifier.
    pub id: PersonId,
    /// Display name.
    pub nickname: String,
    /// Roles held.
    pub roles: Vec<RoleId>,
    /// O assento do E2EE: o material que esta pessoa publicou no `Hello`.
    ///
    /// **Sempre `None` no Servidor 1.0**, que não guarda nem repassa. É no
    /// perfil porque é ele que apresenta uma pessoa aos outros — em
    /// `PersonJoined` e em `PersonPresent` —, inclusive a quem é movido de sala
    /// sem pedir. Ver [`MAX_MATERIAL_E2EE_LEN`].
    pub material_e2ee: Option<Vec<u8>>,
}

/// Uma pessoa que é membro deste servidor, esteja ou não conectada.
///
/// É o grupo **FORA DO AR** da lista de pessoas (decisão D-fio-4 de
/// 08/10/2026): quem tem conta aqui e não está na sala aparece apagado. **Sem
/// papéis e sem horário**, de propósito: o grupo diz quem pertence ao
/// servidor, e não quando cada um esteve nele — isso seria presença
/// publicada, que `specs/00-visao-geral.md` nomeia como o que não se quer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membro {
    /// A conta.
    pub id: PersonId,
    /// O apelido.
    pub nickname: String,
}

/// O teto de membros numa parte de [`ServerMessage::Membros`].
///
/// **É teto de quadro, e não de gosto:** com o maior identificador e o maior
/// apelido, 256 membros ainda cabem em [`MAX_FRAME_LEN`] — preso em
/// `uma_parte_cheia_cabe_num_quadro`. Um servidor com mais membros manda mais
/// partes.
pub const MAX_MEMBROS_POR_PARTE: usize = 256;

/// O teto, em bytes, do nome da ponte em [`ClientMessage::EntroPelaPonte`] e
/// em [`ServerMessage::PelaPonte`]: o mesmo do nome no aceite da ligação
/// pessoal ([`crate::encontro::aceite::LIMITE_DO_NOME`]).
pub const MAX_NOME_DA_PONTE_LEN: usize = 64;

/// Um banimento que vale agora, como a lista de banidos o mostra a quem pode
/// banir (protocolo 13, a mesa mínima de texto da 1.0).
///
/// O banimento é **por conta** (a chave), e não por endereço. O motivo é o que
/// quem baniu escreveu para o próprio registro: o mesmo texto do
/// [`ClientMessage::BanPerson`], com o mesmo teto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Banido {
    /// A conta banida.
    pub person: PersonId,
    /// O apelido dela.
    pub nickname: String,
    /// O que quem baniu escreveu, se escreveu.
    pub reason: Option<String>,
    /// Quando o banimento acaba, em segundos desde a época. `None` é
    /// permanente.
    pub expires_at: Option<i64>,
    /// Quem baniu. `None` quando a conta de quem baniu já não existe.
    pub issued_by: Option<PersonId>,
}

/// O teto de banidos numa parte de [`ServerMessage::Banidos`].
///
/// **É teto de quadro, e não de gosto**, como [`MAX_MEMBROS_POR_PARTE`]: com o
/// maior identificador, o maior apelido e o maior motivo
/// ([`MAX_ALERT_TEXT_LEN`]), 24 banidos ainda cabem em [`MAX_FRAME_LEN`] —
/// preso em `uma_parte_cheia_de_banidos_cabe_num_quadro`. Um servidor com mais
/// banidos manda mais partes.
pub const MAX_BANIDOS_POR_PARTE: usize = 24;

/// Uma janela de certificado curto do `h3`: o hash dele e quando ele vale.
///
/// O navegador só aceita, em `serverCertificateHashes`, um certificado válido
/// **agora** e de no máximo 14 dias; por isso o servidor pré-gera uma janela a
/// cada [`crate::transport::PASSO_DA_JANELA`] e anuncia os hashes à frente
/// (ADR 0057; pedido da F4, item 17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JanelaDoNavegador {
    /// O SHA-256 do DER do certificado curto.
    pub hash: [u8; 32],
    /// Desde quando ele vale, em segundos Unix UTC.
    pub nao_antes: u64,
    /// Até quando ele vale, em segundos Unix UTC.
    pub nao_depois: u64,
}

/// O teto de janelas em [`ServerMessage::HashesDoNavegador`]: as
/// [`crate::transport::JANELAS_ANUNCIADAS`] e folga.
pub const MAX_JANELAS_DO_NAVEGADOR: usize = 64;

/// A validade máxima de uma janela que um navegador aceita: 14 dias.
const VALIDADE_MAXIMA_NO_NAVEGADOR: u64 = 14 * 24 * 60 * 60;

/// A voice channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRoomInfo {
    /// Identifier.
    pub id: VoiceRoomId,
    /// Display name.
    pub name: String,
    /// How many people may be inside at once.
    pub limit: u16,
    /// Whether entry needs a password.
    pub password_required: bool,
    /// A Channel bound to this voice room, if any. `specs/04-servidor-seele.md` makes the
    /// association optional.
    pub channel: Option<ChannelId>,
}

/// A text channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    /// Identifier.
    pub id: ChannelId,
    /// Display name.
    pub name: String,
}

/// One of the three subsystems in `specs/04-servidor-seele.md`.
///
/// Not decoration: they are real module boundaries, and the client shows the
/// state of each. "The three agree" is the nominal state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Subsystem {
    /// Identity, authentication, sessions, roles, permissions.
    Permissions,
    /// Media routing: voice room subscriptions, datagram forwarding, bandwidth.
    Media,
    /// Persistent state: voice_rooms, Channels, history, configuration, migrations.
    Persistence,
}

/// How a subsystem is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubsystemHealth {
    /// Working.
    Nominal,
    /// Working, but not well.
    Degraded,
    /// Not working.
    Failed,
}

/// What a person's client is currently doing.
///
/// Carries both mute controls. `specs/07-estetica.md` names them
/// "mudo" (microphone) and "Isolamento total" (speakers); the second had
/// no protocol representation before — gap G8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonState {
    /// Whose state this is.
    pub person: PersonId,
    /// Microphone muted — "mudo" active.
    pub muted: bool,
    /// Speakers muted — "Isolamento total".
    ///
    /// Local in effect, but announced so the roster can show who is not
    /// listening. Talking to somebody who cannot hear you is worth knowing.
    pub total_isolation: bool,
    /// Whether they are transmitting right now.
    pub speaking: bool,
    /// Presence hint.
    pub presence: Presence,
    /// Sync Ratio, 0 to 100. `specs/02-protocolo.md`.
    pub signal: u8,
}

/// Connection quality, as the server sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Telemetry {
    /// Round trip, milliseconds. **`None` é «não medido»**, e nunca zero.
    ///
    /// # Por que `Option` desde a linha 2 (correção no rascunho do 10)
    ///
    /// Na linha 1 os três eram `f32`, e quem não tinha medida mandava `0.0` —
    /// que o cliente lia como «zero de atraso, zero de perda», a melhor
    /// conexão possível. Na 0.17 o anfitrião é ICE-lite e o enlace não expõe
    /// RTT nem perda do SCTP (E, em pedidos.md): o servidor passaria a mentir
    /// a cada segundo. O 10 ainda não saiu para ninguém (`fio_2_0` em
    /// rascunho), e a regra de só acrescentar vale para o que foi publicado;
    /// por decisão do coordenador, o formato foi corrigido aqui. O ouro do 9
    /// (`fio_1_0.txt`) não muda.
    pub rtt_ms: Option<f32>,
    /// Arrival jitter, milliseconds. `None` é «não medido».
    pub jitter_ms: Option<f32>,
    /// Packet loss, 0.0 to 1.0. `None` é «não medido».
    pub loss_fraction: Option<f32>,
    /// State of each subsystem.
    pub subsystems: Vec<(Subsystem, SubsystemHealth)>,
}

/// Why a session is ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisconnectReason {
    /// Protocol version outside the compatibility window.
    Incompatible,
    /// Authentication failed.
    ///
    /// `specs/08-seguranca.md` requires login failures to be uniform, so this
    /// says nothing about whether the account exists.
    CredentialRejected,
    /// Handshake did not finish inside the 10 s budget.
    HandshakeTimeout,
    /// An operator disconnected this person.
    Kicked,
    /// An operator barred this person.
    Banned,
    /// The server is full.
    ServerFull,
    /// Planned downtime. `specs/04-servidor-seele.md` gives clients 3 s.
    ScheduledMaintenance,
    /// The server is stopping for another reason.
    ServerShuttingDown,
    /// Keepalive lapsed.
    Timeout,
    /// The client sent something it should not have.
    ProtocolViolation,
    /// The client exceeded its frame budget. `specs/04-servidor-seele.md`.
    RateLimited,

    /// This connection fell so far behind the server's events that some were lost.
    ///
    /// The bus a server broadcasts on is a fixed ring. A connection that stops
    /// draining it — because the peer stopped reading and the writes back to it
    /// blocked — eventually falls off the back, and the events that scrolled
    /// past **no longer exist** for that session. Committed messages are among
    /// them.
    ///
    /// Ending the session is the cure rather than the punishment. The hole
    /// cannot be patched in place: events are not addressable, so the server
    /// cannot say which ones were missed, and the client cannot ask for them.
    /// What it *can* do is reconnect and fetch history, which is a path that
    /// already exists and is already exercised — and which is exactly what the
    /// internal battery does on its own. `docs/pendencias.md` #1 is what
    /// happened while this was silent instead: the person stayed connected with
    /// a gap in the conversation that neither end could name.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    FellBehind,

    /// The knock reached the host and has not been decided yet. ADR 0030.
    ///
    /// The third admission layer is TOFU applied to people: a key nobody has
    /// approved yet does not get in, and does not get turned away either — the
    /// request is written down and the connection ends immediately.
    ///
    /// Nothing waits, and that is the design rather than a shortcut. Holding
    /// the connection open would force a deadline, and a deadline manufactures
    /// a third answer — "nobody was there" — that whoever knocked cannot act
    /// on. A standing request the host can grant hours later is a stronger
    /// promise than a bar that does not move, and it costs the server nothing to
    /// keep, which is the same argument [`Self::CredentialRejected`] makes for
    /// refusing before the signature is checked.
    ///
    /// **This one is deliberately distinguishable**, unlike the refusals
    /// `specs/08-seguranca.md` requires to be uniform. Those are uniform
    /// because a caller guessing a secret would learn which guess landed
    /// closer. Here nothing was guessed: the peer proved a key it holds, and
    /// the answer is about that peer alone. That a server has a doorkeeper is
    /// not a secret worth keeping — somebody who is not told to wait leaves
    /// believing the address was wrong.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    AdmissionPending,

    /// The host looked at the knock and said no. ADR 0030.
    ///
    /// Distinct from [`Self::AdmissionPending`] for the reason that variant
    /// gives, and distinct from [`Self::Banned`] because it is milder: a
    /// refusal here is undone by the host approving the same key later, and it
    /// never ended a session that was already running.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    AdmissionDenied,

    /// The nickname asked for belongs to a different key. ADR 0017.
    ///
    /// # Why this is not [`Self::CredentialRejected`]
    ///
    /// It used to be, and it cost somebody an evening. The report: "I host a
    /// server, somebody knocks, I approve them — and they still get credential
    /// rejected, even after closing the app." Four unrelated failures wore that
    /// one sentence, and this is the one that does not go away by trying again,
    /// by being approved, or by reinstalling: the name is simply somebody
    /// else's, and nothing but choosing another will move it.
    ///
    /// `specs/08-seguranca.md` requires login failures to be uniform so that
    /// somebody guessing a secret learns nothing from which guess landed
    /// closer. That rule does not reach here, and the position in the handshake
    /// is the argument: this refusal happens **after** the signature is checked
    /// and **after** the doorkeeper admitted the peer. Nothing was guessed. And
    /// on a server with no doorkeeper — the only case where an anonymous peer
    /// reaches this channel — the nicknames it could enumerate are the ones the
    /// roster hands to anybody who walks in.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    NicknameTaken,

    /// Leu o que o servidor exige e disse que não. ADR 0045.
    ///
    /// Também é a resposta a um aceite que chega com **outro** conjunto: quem
    /// diz sim para uma lista que não é a deste servidor não disse sim para
    /// esta, e as duas coisas terminam a conexão do mesmo jeito. A diferença
    /// entre elas não muda o que a pessoa faz em seguida — ler a lista de agora
    /// e decidir —, e um motivo a mais seria uma distinção sem consequência.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    ModsRecusados,

    /// Os MODs deste servidor mudaram enquanto a sessão corria. ADR 0045.
    ///
    /// # Por que a sessão acaba em vez de perguntar ali mesmo
    ///
    /// O aceite vale para **o conjunto que foi lido**, e quem está dentro leu o
    /// de antes. Perguntar no meio da sessão criaria um terceiro estado —
    /// dentro, sem ter aceito o que vale agora — e alguém teria de decidir o
    /// que esse estado enxerga enquanto não responde. Não há resposta boa: se
    /// enxerga tudo, o aceite não vale nada; se não enxerga nada, é uma sessão
    /// encerrada com outro nome.
    ///
    /// Reconectar já é um caminho que existe e que a bateria interna percorre
    /// sozinha, e ele passa pelo anúncio — então a pessoa lê a lista nova e
    /// decide, que é o que o ADR 0045 pede quando um servidor troca de MOD.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    ModsMudaram,

    /// O servidor exige MODs que ele mesmo não consegue descrever. ADR 0045.
    ///
    /// Uma linha habilitada cujo hash não é um hash, ou cujo manifesto não abre,
    /// ou MODs demais para um quadro. Ninguém entra, e isso é decisão: admitir
    /// sem anunciar seria exigir na tabela e não exigir no fio, que é a
    /// instalação parcial silenciosa do ADR 0029 vestida de conveniência.
    ///
    /// Quem hospeda lê no log **qual** MOD e **por quê**; quem tenta entrar lê
    /// que o servidor está mal configurado, e não que a credencial dele é ruim.
    ///
    /// Appended last, for the reason [`AlertReason::RateLimited`] gives.
    ModsIndisponiveis,

    // ---- a linha 1, do ordinal 18 em diante, numa lista só ----
    //
    // Decidido em 08/10/2026 (`7abfb500`): as três da sala pessoal e a da API
    // de MOD. A razão «servidor de outra linha» **não** está aqui: entre
    // linhas o par não lê o corpo, e a linha viaja só pelo byte 0 (ADR 0058).
    /// Quem recebia encerrou a ligação. Spec de 23/09/2026, «Protocolo».
    ///
    /// **Terminal no cliente:** reconectar abriria a sala de alguém que acabou
    /// de desligar.
    ChamadaEncerrada,

    /// O toque venceu o prazo sem ninguém atender. Spec de 23/09/2026.
    ///
    /// Terminal, e diferente de [`Self::ChamadaRecusada`]: quem liga lê «NÃO
    /// ATENDEU», e não «RECUSOU» (decisão do dono de 23/09).
    NinguemAtendeu,

    /// Quem recebia recusou a ligação, inclusive por ter bloqueado quem liga.
    /// Spec de 23/09/2026.
    ChamadaRecusada,

    /// O servidor exige MODs de uma API que este cliente não roda (D-fio-7).
    ///
    /// Sai antes do convite ser gasto, pela lista de [`ClientMessage::Hello`]
    /// `apis_de_mod`, e diz «atualize o app» em vez de anunciar MODs que nunca
    /// vão carregar.
    ///
    /// As APIs vão como máscara de bits, e não como lista, para esta razão
    /// continuar `Copy` como as outras: ver [`mascara_de_apis`].
    ModsDeOutraApi {
        /// As APIs que o servidor exige e o cliente não roda: o bit `k` ligado
        /// é a API `k`.
        apis: u64,
    },

    /// **Quem hospeda não aceita entradas pela ponte de amigos** (protocolo
    /// 14, ADR 0074): a entrada declarou vir pela ponte
    /// ([`ClientMessage::EntroPelaPonte`]) e a opção do servidor está
    /// desligada.
    ///
    /// Terminal: tentar de novo pela mesma ponte dá o mesmo. Só sai para quem
    /// declarou, e só quem negociou o 14 declara.
    PonteRecusada,
}

/// As APIs de MOD como máscara de bits: o bit `k` ligado é a API `k`.
///
/// APIs acima de 63 não cabem e ficam de fora: são 57 versões de servidor além
/// da 1.0, e a razão que usa esta máscara diz «atualize o app» com qualquer
/// bit ligado.
#[must_use]
pub fn mascara_de_apis(apis: &[u32]) -> u64 {
    apis.iter()
        .filter_map(|api| 1_u64.checked_shl(*api))
        .fold(0, |mascara, bit| mascara | bit)
}

/// As APIs de uma máscara de [`mascara_de_apis`], da menor para a maior.
#[must_use]
pub fn apis_da_mascara(mascara: u64) -> Vec<u32> {
    (0..64_u32)
        .filter(|api| mascara & (1_u64 << api) != 0)
        .collect()
}

/// How loud an alert is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertSeverity {
    /// Worth knowing.
    Info,
    /// Something is degrading.
    Warning,
    /// Something is wrong. `specs/07-estetica.md` reserves red for this.
    Critical,
}

/// What an alert is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertReason {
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
    ///
    /// Sent **before** [`DisconnectReason::RateLimited`], not instead of it: a
    /// client that is merely badly written gets told, and only one that keeps
    /// going after being told is disconnected. Dropping somebody with no
    /// explanation is how a product comes to look broken.
    ///
    /// Appended last on purpose. A build one protocol version older does not
    /// know this variant and fails to decode the frame — which costs a
    /// connection that was already exceeding its budget, and nothing else.
    RateLimited,

    /// An operator moved this person's connection into another voice room.
    ///
    /// Its own reason rather than [`Self::OperatorNotice`], because the shell
    /// has a specific sentence to write and `OperatorNotice` would have it
    /// write "the operator is saying something" beside a room that changed on
    /// its own. Being moved without being told is the case this exists to stop.
    ///
    /// Appended after `RateLimited`, for the reason that variant gives.
    MovedByOperator,

    /// The voice room this person's connection was in no longer exists.
    ///
    /// Its own reason rather than [`Self::OperatorNotice`], for the reason
    /// [`Self::MovedByOperator`] gives: the shell has a specific sentence to
    /// write, and being turned out of a room in the middle of speaking is the
    /// case this exists to explain. Sent only to the people who were inside —
    /// everybody else learns the room is gone from
    /// [`ServerMessage::VoiceRoomDeleted`] and has nothing to be told about it.
    ///
    /// Appended after `MovedByOperator`, for the reason that variant gives.
    VoiceRoomDeleted,

    /// A Channel this person had open no longer exists, and neither does anything
    /// written in it.
    ///
    /// Separate from [`Self::VoiceRoomDeleted`] because the two sentences are not
    /// the same sentence: one says the room you were speaking in is gone, the
    /// other says the conversation you were reading was destroyed. A shell
    /// given one reason for both would have to write the vaguer of the two.
    ChannelDeleted,

    /// The voice room asked about is the only one the server has, so it stays.
    ///
    /// A refusal with a sentence of its own, and that is the whole reason it
    /// exists: the nearest existing reason is [`Self::VoiceRoomEntryRefused`], which
    /// every shell writes as "entry refused" — a sentence about walking into a
    /// room, in front of somebody who was trying to destroy one. What this has
    /// to say is "make another room first", and no other variant says it.
    ///
    /// The app disables the control on the last voice room and says as much in a
    /// `title`, which is where the reader meets this first. This is the half
    /// that survives an older shell, and `specs/08-seguranca.md` puts the rule
    /// on the server for exactly that reason.
    LastVoiceRoom,

    /// Somebody is already sharing a screen in this voice room.
    ///
    /// §6 item 3 of the screen-sharing design puts one transmission per voice
    /// room in v1 — "two double the download of everybody watching and triple
    /// the interface" — so two people pressing the button within the same
    /// second is an ordinary race, not misuse, and the loser has to be told
    /// something true. The nearest existing reason is [`Self::PermissionDenied`],
    /// which every shell writes as "you may not do that": a sentence about the
    /// person, in front of somebody who may do it and simply has to wait.
    ///
    /// §2 asks that "o botão de compartilhar não pode falhar. Ou ele não está
    /// lá, ou ele explica o que falta"; this is the half of that promise the
    /// server owes, since only the server knows the room is taken.
    ///
    /// Appended after `LastVoiceRoom`, for the reason [`Self::RateLimited`] gives.
    ScreenShareTaken,

    /// The server stopped this person's transmission: the room outgrew its uplink.
    ///
    /// §5.1 made the host's upward path a term of the ceiling —
    /// `caminho de quem HOSPEDA × 60% ÷ N espectadores` — because the servidor is
    /// what lifts `N` copies. Past some `N` not even the floor of §2 fits, and
    /// §3.2 says what happens then: *"quando o sinal cai de faixa, quem baixa é
    /// o vídeo; se continuar caindo, quem para é o vídeo."* The alternative is
    /// the whole room stuttering because of a screen, which is the one thing
    /// that section calls the product broken.
    ///
    /// Its own reason, and sent only to the person who was sharing.
    /// [`ServerMessage::ScreenShareStopped`] goes to the whole voice room and carries
    /// no reason on purpose — the two ordinary endings tell themselves apart —
    /// and this is the third: somebody who pressed stop knows they pressed it,
    /// and somebody stopped by the server would otherwise learn nothing at all.
    /// The nearest existing reason is [`Self::SyncDegraded`], which every shell
    /// writes as "signal falling" — a sentence about this person's connection,
    /// in front of somebody whose connection is fine and whose audience grew.
    ///
    /// Appended after `ScreenShareTaken`, for the reason [`Self::RateLimited`]
    /// gives.
    ScreenShareOverHostUplink,

    /// A sala cresceu além do que a subida medida de quem hospeda comporta.
    ///
    /// O gêmeo de [`Self::ScreenShareOverHostUplink`] na voz, com uma diferença
    /// que importa: aquele **para** a transmissão, e este não para nada. Ninguém
    /// é impedido de entrar — a subida é uma estimativa, e recusar entrada por
    /// estimativa tranca a pessoa fora do servidor dela por causa de um número
    /// que o servidor deduziu. Ver o ADR 0038.
    ///
    /// Vai só para quem tem [`Permission::AdministerServer`]: quem entrou numa
    /// sala não decide nada sobre o cano da casa, e um alerta sobre banda na
    /// tela de quem não pode agir é ruído com aparência de informação.
    ///
    /// # Por que os dois números viajam
    ///
    /// Porque «a sala está grande» não é acionável e «esta sala precisa de
    /// 6,5 Mbps no pior caso, e a medida daqui é 4 Mbps» é. Os valores vêm em
    /// campos, e não formatados: a regra dos motivos enumerados é que a casca
    /// escreve a frase, para poder traduzi-la (ADR 0012).
    ///
    /// Acrescentado após `ScreenShareOverHostUplink`, pela razão que
    /// [`Self::RateLimited`] dá.
    VoiceRoomOverHostUplink {
        /// Quanto a sala pede no pior caso — todos falando ao mesmo tempo.
        ///
        /// De `seele_proto::transport::subida_da_sala_bps`, que documenta a
        /// conta e o que ela supõe.
        precisa_bps: u64,
        /// A subida que o servidor mediu para si, em bits por segundo.
        ///
        /// Nunca zero: sem medida não há aviso, porque «não sei» não vira
        /// número inventado.
        medido_bps: u32,
    },

    /// A retenção deste servidor apagou histórico. R15, protocolo 8.
    ///
    /// # Por que ela precisa chegar a quem está com a tela aberta
    ///
    /// Porque a limpeza apaga por idade, do servidor, sem ninguém pedir. Uma
    /// casca com a última página na tela continua mostrando mensagens que já não
    /// existem, e a próxima busca de histórico as perde sem uma palavra — que é o
    /// defeito desta casa, o produto sabendo e não contando.
    ///
    /// Vai para todo mundo e sem filtro de canal: a janela é por idade e
    /// atravessa os canais.
    ///
    /// Acrescentada depois de `VoiceRoomOverHostUplink`, pela razão que
    /// [`Self::RateLimited`] dá — um ordinal novo no fim não desloca os que já
    /// existem. E calada para um par v7 pelo portão de
    /// `session::entende_a_mensagem`: ele não conhece este ordinal, e o postcard
    /// não ignora o que não conhece.
    RetencaoApagouHistorico {
        /// Quantas linhas saíram.
        ///
        /// Um número e não uma frase, como todo motivo desta lista: a casca
        /// escreve a sentença, para poder traduzi-la (ADR 0012).
        apagadas: u64,
    },
    /// O servidor não conseguiu fazer um pedido que a pessoa podia fazer.
    ///
    /// Até a 0.15 estes casos saíam como [`Self::VoiceRoomEntryRefused`] — renomear
    /// uma sala, trocar de apelido, apagar uma mensagem que já sumiu —, e quem
    /// recebia lia «entrada na sala recusada», sobre um pedido que nada tinha a
    /// ver com sala (revisão do lote I-a da F5, 08/10/2026). A falta de
    /// permissão continua sendo [`Self::PermissionDenied`], e a última sala,
    /// [`Self::LastVoiceRoom`].
    ///
    /// # Qual pedido
    ///
    /// `pedido` é o **ordinal**, em [`ClientMessage`], do pedido recusado, e não
    /// um enum de verbos: os ordinais da lista de cima são congelados na linha 1
    /// (`tests/fio_1_0.rs`), e quem recebe sabe o que mandou. Um verbo novo de
    /// uma 1.x não precisa de portão aqui, porque o cliente só recebe recusa do
    /// que ele mesmo pediu.
    ///
    /// **Com dois pedidos do mesmo tipo em voo, a recusa é do mais antigo.** O
    /// servidor atende o fluxo de controle de uma conexão em ordem, um quadro
    /// por vez, e responde na mesma ordem: quem recebe desfaz o mais antigo dos
    /// pedidos daquele ordinal que ainda não teve resposta.
    PedidoRecusado {
        /// O ordinal do pedido em [`ClientMessage`].
        pedido: u32,
        /// Por que não deu.
        causa: CausaDaRecusa,
    },
}

/// Por que o servidor não conseguiu fazer um pedido. Ver
/// [`AlertReason::PedidoRecusado`].
///
/// Três causas, e são as que a pessoa consegue resolver: escolher outro nome,
/// atualizar o que está vendo, ou tentar mais tarde. O detalhe fica no registro
/// do servidor. **Congelado** com a linha 1: uma causa nova é ordinal novo no
/// fim, e só vai a quem a entende (`vocabulario::desde_o_alerta`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CausaDaRecusa {
    /// O alvo do pedido não existe mais: a sala, o canal ou a mensagem.
    NaoExiste,
    /// O nome pedido é de outro: um apelido de outra chave.
    NomeTomado,
    /// O servidor falhou ao fazer o que podia ser feito: o banco, quase sempre.
    FalhaDoServidor,
}

/// O que uma pessoa consentiu no caminho entre pares — as duas metades do §5,
/// separadas porque são independentes.
///
/// # Por que duas, e não uma
///
/// O §5 da spec de 05/09 dá **duas razões independentes** para o opt-in, e a
/// primeira redação do protocolo só implementou a segunda:
///
/// 1. **privacidade** — numa malha, quem assiste e quem repassa passam a
///    conhecer o endereço um do outro. Um servidor não é necessariamente entre
///    amigos: o ADR 0021 deixa a admissão poder ser aberta.
/// 2. **custo real** — a máquina de quem empresta passa a subir cópias para
///    outras pessoas, e ninguém deve gastar a internet de alguém sem perguntar.
///
/// A razão 2 é só de quem empresta. A razão 1 é **dos dois lados**: quem
/// assiste por um par tem o próprio endereço entregue àquele par, em
/// `ServerMessage::SirvaTelaPara`. Enquanto houve um campo só, o endereço de
/// quem só assistia era publicado por uma decisão que ele nunca tomou — o
/// consentimento de outra pessoa, a de emprestar, é que destrancava a
/// exposição do dele.
///
/// # Compartilhar a própria tela não mora aqui
///
/// São três escolhas distintas, e a casca precisa distingui-las:
/// **compartilhar a tela própria** (`ClientMessage::StartScreenShare`),
/// **emprestar a conexão** ([`Self::pares_que_atende`]) e **assistir por par**
/// ([`Self::assiste_por_par`]). A primeira é de quem transmite e não tem nada
/// a ver com a malha; as duas outras são deste tipo. Juntá-las num interruptor
/// só faria a pessoa pagar por uma para ter a outra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentimentoDePar {
    /// Quantos pares esta pessoa aceita atender **ao mesmo tempo**. `0` é «não
    /// empresto a conexão».
    ///
    /// **Número, e não interruptor, e não é o subprojeto B antecipado.** O que
    /// o B decide é *quem* serve *quem* — subida medida, topologia, leque. O
    /// que este campo carrega é a outra pergunta, que é de quem paga a conta:
    /// *quanto* da minha internet eu aceito gastar. Um interruptor responderia
    /// essa pergunta por quem empresta, fixando o teto em um; e um teto que só
    /// o código conhece não pode ser baixado por quem está pagando por ele.
    ///
    /// **O `0` não é um estado a mais.** Ele *é* «não empresto», e é por isso
    /// que não há um booleano ao lado: dois campos deixariam existir
    /// `empresta = true` com teto `0`, que é uma contradição que alguém teria
    /// de resolver em algum lugar — e o lugar seria diferente em cada lado.
    /// Ver [`Self::empresta_conexao`].
    ///
    /// Nesta versão o servidor nunca aponta mais de um par por transmissão por
    /// espectador: a **escolha** continua sendo a do §2, deliberadamente burra.
    /// O teto é o limite de quem empresta, não a política de quem escolhe.
    pub pares_que_atende: u8,
    /// Se aceita que o **próprio endereço** seja entregue a quem for servi-la.
    ///
    /// Sem isto, `ServerMessage::SirvaTelaPara` não tem para onde mandar quem
    /// empresta discar, e a tela vem do servidor — que é o caminho de sempre,
    /// e o que «a malha é alívio, nunca dependência» quer dizer para quem
    /// recusa.
    pub assiste_por_par: bool,
}

impl ConsentimentoDePar {
    /// Quem não consentiu em nada: nem empresta, nem assiste por par.
    ///
    /// É o padrão, e é deliberado que ele seja: um opt-in que começasse ligado
    /// não seria um opt-in.
    #[must_use]
    pub const fn de_ninguem() -> Self {
        Self {
            pares_que_atende: 0,
            assiste_por_par: false,
        }
    }

    /// Se empresta a conexão a alguém — isto é, se o teto dela não é zero.
    ///
    /// Uma função e não um campo, para que «emprestar» e «até quantos» não
    /// possam discordar. Ver [`Self::pares_que_atende`].
    #[must_use]
    pub const fn empresta_conexao(&self) -> bool {
        self.pares_que_atende > 0
    }

    /// Se esta declaração tem algum destinatário possível para um endereço.
    ///
    /// É o que decide se `locais` pode vir preenchido: quem não empresta e não
    /// assiste por par não aparece em nenhuma das duas mensagens que o servidor
    /// manda, então um endereço declarado por ele seria um endereço publicado
    /// sem ninguém a quem publicar. Ver a validação de
    /// [`ClientMessage::EmprestarSubida`].
    #[must_use]
    pub const fn alcancavel_por_alguem(&self) -> bool {
        self.empresta_conexao() || self.assiste_por_par
    }
}

/// Por que um par deixou de servir uma transmissão.
///
/// Cada variante distingue um conserto diferente, e é por isso que são cinco e
/// não uma. `ImpressaoNaoBate` **não** é `NaoAlcancou`: a diferença entre «não
/// consegui falar com ele» e «alguém respondeu no lugar dele» é a informação
/// inteira, e é a mesma distinção que o ADR 0003 existe para nomear.
/// `NaoFuiAceito`, acrescentada no fix round 2 da Task 8, **não** é
/// `ImpressaoNaoBate` pelo mesmo motivo, na outra direção — ver o doc dela.
///
/// **Sempre acrescente no fim.** O `postcard` indexa variante por posição; uma
/// inserção no meio desloca todo ordinal depois dela, e ainda não há guarda
/// automático para este `enum` como há para `ClientMessage`/`ServerMessage`
/// em `o_vocabulario_e_a_versao`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotivoDeFalhaDePar {
    /// Nenhum dos endereços fechou aperto de mão.
    NaoAlcancou,
    /// Alguém respondeu, e não era quem o servidor apresentou.
    ImpressaoNaoBate,
    /// Estava servindo, e a conexão morreu.
    CaiuNoMeio,
    /// Conexão viva, e quadro nenhum dentro do prazo.
    ParouDeMandar,
    /// Fechou a ligação porque quem atendia não aceitou **a minha**
    /// identidade.
    ///
    /// **Não é [`Self::ImpressaoNaoBate`] — é o inverso.** Lá, quem respondeu
    /// não era quem o servidor tinha apresentado: o par apontado é que está
    /// sob suspeita. Aqui, quem respondeu **era** quem o servidor apresentou,
    /// e foi ele que recusou a contrapartida que eu ofereci — a suspeita cai
    /// sobre a **minha própria** declaração, não sobre a dele.
    ///
    /// Quase nunca é impostura: o caso comum é a declaração de quem relata
    /// (`ClientMessage::EmprestarSubida`) estar desatualizada, e o conserto
    /// certo é pedir a quem relata que declare de novo — nunca desacreditar o
    /// par apontado, que é o que `ImpressaoNaoBate` faz. Antes desta
    /// variante, os dois casos viajavam como `Self::NaoAlcancou`, que diz
    /// «ninguém respondeu» — falso quando o TLS chegou a fechar dos dois
    /// lados.
    NaoFuiAceito,
}

/// Client to server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Opens the handshake. `specs/02-protocolo.md`.
    Hello {
        /// Convite de uso único ou senha do servidor, quando ele exige um.
        ///
        /// Viaja no `Hello`, portanto **antes** do desafio-resposta. Isso é
        /// deliberado: o segredo diz se esta conexão tem direito de existir, e
        /// gastar um desafio criptográfico com quem nem devia estar batendo à
        /// porta é trabalho de graça para quem varre a internet. O canal já é
        /// TLS 1.3 desde o primeiro byte, então o segredo nunca vai em claro.
        ///
        /// `None` num servidor aberto é o caso normal.
        join_secret: Option<String>,
        /// A faixa de números que este cliente fala (ADR 0058).
        ///
        /// Até a 0.15 era `version: u8`, um número só, e o servidor recusava
        /// tudo que não fosse ele ou o anterior. Agora o servidor escolhe o
        /// menor dos máximos ([`crate::version::negociar`]), e o quadro deste
        /// `Hello` sai carimbado com a mínima, para que todo servidor da mesma
        /// linha o leia.
        faixa: crate::version::Faixa,
        /// Client software name, for logs.
        client: String,
        /// Nickname the client would like.
        nickname: String,
        /// Ed25519 public key claiming an identity (ADR 0004).
        ///
        /// Not in the payload column of `specs/02-protocolo.md`, and it has to
        /// be: the server answers with a nonce and then verifies a signature,
        /// which needs a key to verify against. In M3, PERMISSIONS looks this key
        /// up against known accounts; in M2 there is no persistence, so proving
        /// possession of the key is all the handshake can establish.
        public_key: Vec<u8>,
        /// As APIs de MOD que este cliente roda (D-fio-7).
        ///
        /// É o que deixa um servidor com um MOD de API que este cliente não
        /// roda recusá-lo **antes** do convite ser gasto, dizendo «atualize o
        /// app», em vez de anunciar um MOD que nunca vai carregar. Até
        /// [`MAX_APIS_DE_MOD`].
        apis_de_mod: Vec<u32>,
        /// O assento do E2EE: um material de acordo de chave que esta pessoa
        /// publica uma vez por sessão.
        ///
        /// **Sempre `None` no Servidor 1.0.** Último campo de propósito: é o
        /// lugar que uma 1.x vai ocupar sem quebrar o fio. Ver
        /// [`MAX_MATERIAL_E2EE_LEN`].
        material_e2ee: Option<Vec<u8>>,
    },
    /// Answers the server's challenge.
    Response {
        /// Proof of identity. ADR 0004 makes this an Ed25519 signature.
        proof: Vec<u8>,
    },
    /// Enters a voice room. `InserirPlug` in `specs/02-protocolo.md`.
    EnterVoiceRoom {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// Password, if the voice room needs one.
        password: Option<String>,
    },
    /// Leaves the current voice room. "Ejetar".
    LeaveVoiceRoom,
    /// Subscribes to a text channel.
    JoinChannel {
        /// Which Channel.
        channel: ChannelId,
    },
    /// Posts a message.
    SendMessage {
        /// Which Channel.
        channel: ChannelId,
        /// Body.
        body: String,
        /// Message being replied to.
        replies_to: Option<MessageId>,
        /// Client-chosen identifier, making the send idempotent — gap G9.
        client_message_id: ClientMessageId,
    },
    /// Fetches history. Cursor-paged, never by offset.
    FetchHistory {
        /// Which Channel.
        channel: ChannelId,
        /// Where to continue from. `None` starts at the newest.
        cursor: Option<MessageId>,
        /// How many messages.
        limit: u16,
    },
    /// Mutes or unmutes the microphone.
    SetMuted(bool),
    /// Mutes or unmutes the speakers — gap G8.
    SetTotalIsolation(bool),
    /// Announces presence.
    SetPresence(Presence),
    /// Keepalive. `specs/02-protocolo.md` sends one every 5 s.
    Ping {
        /// Client timestamp, echoed back.
        timestamp: u64,
    },

    // ---- rooms, made by whoever hosts ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives: a build
    // one protocol version older does not know these variants and refuses the
    // frame rather than misreading it as something it does understand.
    //
    // All four need [`Permission::ManageVoiceRooms`]. `specs/04-servidor-seele.md`
    // enumerates one permission for channels and not two — there is no
    // `gerenciar_linhas` — so the one it names covers both kinds, and the
    // server checks it on every one of these.
    /// Creates a voice room.
    CreateVoiceRoom {
        /// What to call it.
        name: String,
        /// How many people may be inside at once.
        limit: u16,
        /// A Channel to bind to it, if any. `specs/04-servidor-seele.md` makes the
        /// association optional.
        channel: Option<ChannelId>,
    },
    /// Creates o canal.
    CreateChannel {
        /// What to call it.
        name: String,
    },
    /// Renames a voice room.
    RenameVoiceRoom {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// The new name.
        name: String,
    },
    /// Renames o canal.
    RenameChannel {
        /// Which Channel.
        channel: ChannelId,
        /// The new name.
        name: String,
    },

    // ---- moderation ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // `specs/04-servidor-seele.md` enumerates `expulsar`, `banir`,
    // `remover_mensagem` and `mover_pessoa`, migration 1 seeds all four on the
    // Comandante and the Operador, and until now **no message carried any of
    // them**. The permissions existed and there was nothing to ask for: the
    // app's `EJETAR PLUG DO OPERADOR` has been drawn and disabled since v2 for
    // exactly that reason.
    //
    // One permission each, checked by PERMISSIONS at the instant the verb is used
    // — not from anything the handshake cached. `specs/08-seguranca.md`: "Toda
    // ação é verificada no servidor, sempre, mesmo que o cliente já esconda o
    // botão."
    /// Ends a person's session. `expulsar` — [`Permission::Kick`].
    ///
    /// This session, and nothing beyond it: the person may reconnect at once.
    /// Barring a return is [`Self::BanPerson`], and the two are separate verbs
    /// because they are separate decisions — "leave the room" is not "never
    /// come back", and an operator who wanted the first and got the second has
    /// no way to take it back except by finding the row.
    KickPerson {
        /// Who.
        person: PersonId,
    },
    /// Bars a person from returning. `banir` — [`Permission::Ban`].
    ///
    /// Ends their session too: a ban that let the offender stay until they
    /// chose to leave would be a ban that does nothing to the thing that
    /// prompted it.
    BanPerson {
        /// Who.
        person: PersonId,
        /// The operator's own words, for the operator's own record.
        ///
        /// Not a hole in the enumerated-reasons rule, and the same exception
        /// [`ServerMessage::Alert::operator_text`] documents: an operator
        /// writing about their own server is data, not an error reason. It is
        /// **not** sent to the person banned — `specs/08-seguranca.md` wants
        /// uniform failures, and the refusal they meet on the way back in is
        /// the same [`DisconnectReason::Banned`] whatever this says.
        reason: Option<String>,
        /// When the ban lifts, in seconds since the Unix epoch. `None` is
        /// permanent.
        expires_at: Option<i64>,
    },
    /// Takes a message off the Channel. `remover_mensagem` —
    /// [`Permission::RemoveMessage`].
    ///
    /// The permission is worded "delete somebody **else's** message", so an
    /// author removing their own does not need it. That is not a courtesy: a
    /// server where taking back your own typo requires an operator is a server
    /// where people ask an operator about typos.
    ///
    /// Carries no canal. The identifier is the server's own and globally
    /// unique, so the Channel to announce the removal on is read out of the stored
    /// row rather than taken from the asker — a field the client fills in is a
    /// field the client can fill in wrong, and this one would aim somebody
    /// else's announcement.
    RemoveMessage {
        /// Which message.
        message: MessageId,
    },
    /// Moves a person into a voice room. `mover_pessoa` — [`Permission::MovePerson`].
    ///
    /// The person is told, and told *what happened*: they get
    /// [`ServerMessage::MovedToVoiceRoom`] so their client follows, and an
    /// [`ServerMessage::Alert`] carrying [`AlertReason::MovedByOperator`] so
    /// they read a sentence rather than finding themselves somewhere else with
    /// no explanation. Being moved silently is indistinguishable from a client
    /// that lost track of which room it was in.
    MovePerson {
        /// Who.
        person: PersonId,
        /// Where to.
        voice_room: VoiceRoomId,
    },

    // ---- unmaking a room ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // # Why these are not [`Permission::ManageVoiceRooms`]
    //
    // The four verbs above them are: creating a room and renaming one are both
    // things a mistake survives — the wrong name is renamed again, the room
    // nobody wanted is destroyed. Destroying is the one room verb that ends
    // somebody **else's** writing, and no screen of this product brings it
    // back.
    //
    // `specs/04-servidor-seele.md` enumerates `gerenciar_voice_rooms` as "criar e
    // configurar salas de voz" and `administrar_server` as "todo o resto sobre o
    // server". Destroying every message six people wrote is not configuration.
    // So it sits on [`Permission::AdministerServer`], which migration 1 seeds on
    // the Comandante alone — and the separation is real rather than notional
    // the moment an operator makes a role that may build rooms without being
    // able to unmake them. It is deliberately **not** the moderation
    // permissions either: `specs/04` gives the Operador `expulsar` and `banir`,
    // and somebody trusted to remove a person for the evening is not thereby
    // trusted to destroy the server's history.
    /// Destroys a voice room. `apagar_voice_room` — [`Permission::AdministerServer`].
    ///
    /// Everybody inside is turned out of it: a voice room does not vanish from under
    /// the feet of the people speaking in it. They are told, with
    /// [`AlertReason::VoiceRoomDeleted`], for the reason
    /// [`AlertReason::MovedByOperator`] gives.
    ///
    /// A Channel bound to the voice room is **not** destroyed with it.
    /// `specs/04-servidor-seele.md` makes voice_rooms and Channels independent, and the
    /// association optional; destroying a voice room is no statement about the
    /// writing that happened to hang off it.
    ///
    /// The server refuses the last one. A server with na sala de voz has nowhere to
    /// speak, which is the product's first sentence — and the refusal is a
    /// refusal rather than a silence, so a shell can say why.
    DeleteVoiceRoom {
        /// Which voice room.
        voice_room: VoiceRoomId,
    },
    /// Destroys o canal and everything written in it. `apagar_linha` —
    /// [`Permission::AdministerServer`].
    ///
    /// Not a soft delete, unlike [`Self::RemoveMessage`]. That one keeps a row
    /// so replies do not dangle and an operator can answer "what was removed";
    /// this destroys the Channel those rows hang from, so there is nothing left
    /// for either to be about.
    ///
    /// Any voice room bound to this Channel keeps existing and loses the binding.
    DeleteChannel {
        /// Which Channel.
        channel: ChannelId,
    },
    /// Asks what destroying o canal would cost, without destroying anything.
    ///
    /// A read, and the only verb in this enum that exists for a **sentence**: a
    /// confirmation that says "this destroys 1.847 messages by 6 people,
    /// written since 12/03" needs those three numbers counted in the database
    /// at the instant of asking. A client cannot count them for itself — it
    /// holds one page of history and would guess low by whatever the Channel's
    /// whole past is — and a number that is nearly right in a box promising
    /// destruction is worse than no number at all.
    ///
    /// Needs no permission. Answering it tells a person how much is in o canal
    /// they may already read, and refusing it would only mean the confirmation
    /// they see is the vaguer one.
    WeighChannel {
        /// Which Channel.
        channel: ChannelId,
    },

    // ---- attachments ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Only one verb, and that is the shape of ADR 0027: **sending** a file does
    // not cross the control stream at all. It opens its own unidirectional
    // stream, because twenty megabytes on the ordered control stream stop every
    // presence event and every channel of text behind them. What comes back here
    // is the answer.
    /// Asks for an attachment's bytes.
    ///
    /// The server opens a unidirectional stream back and writes an
    /// `attachment::AttachmentDelivery` followed by the file. When it will not,
    /// it answers [`ServerMessage::AttachmentUnavailable`] here, with an
    /// enumerated reason — which is how «this file expired» reaches a screen at
    /// all.
    ///
    /// Needs [`Permission::ReadChannel`] and nothing more: a file hanging off a
    /// message somebody may read is part of that message.
    FetchAttachment {
        /// Which attachment.
        attachment: AttachmentId,
    },

    // ---- what the server calls itself ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Both need [`Permission::AdministerServer`], and **not** the
    // [`Permission::ManageVoiceRooms`] the four room verbs use. The channel
    // `specs/04-servidor-seele.md` draws is between "criar e configurar voice_rooms"
    // and "todo o resto sobre o servidor"; the name and the picture of the server
    // itself are not a room, and whoever may build rooms is not thereby the
    // person whose server it is. Migration 1 seeds `AdministerServer` on the
    // Comandante alone, and `Permissions::seat_the_arrival` gives the Comandante to
    // whoever connects to their own server first — so this reaches exactly the
    // person who pressed the button, plus anybody they deliberately promoted.
    //
    // ADR 0032 wanted the name written through an accessor on `Hospedagem`,
    // straight into the PERSISTENCE on the machine, with no protocol verb at all —
    // the argument being that naming a server is a decision for whoever holds
    // the file. That argument is sound and it answers a different question:
    // it covers the app that is hosting **in this process**, and leaves a server
    // run by `seeled` on a VPS with no way to be named by the person who
    // administers it. Both paths write the same row, and the permission above
    // is what makes the wire path no wider than the local one.
    /// Renames the server. [`Permission::AdministerServer`].
    ///
    /// Bounded by [`MAX_CLIENT_NAME_LEN`], which is what
    /// [`ServerMessage::Session`] already carries the name under, and refused
    /// blank for the reason `check_name` gives about a voice room: a header with
    /// nothing in it is a thing nobody can refer to out loud.
    RenameServer {
        /// The new name.
        name: String,
    },
    /// Sets or clears the server's icon. [`Permission::AdministerServer`].
    ///
    /// `None` takes the icon off, and that is a verb rather than a gap: an
    /// operator who wants no picture must be able to say so after having said
    /// otherwise, and the alternative — writing a blank one — leaves every
    /// client drawing an empty square.
    ///
    /// **PNG, and only PNG**, checked against the file's own first bytes by
    /// [`Validate`]. The type is fixed by the message rather than declared
    /// beside the bytes, so there is no claim for the content to disagree with
    /// — which is the failure ADR 0027 names when it says nothing decides what
    /// to decode from a sender's word alone. PNG because a badge on a dark
    /// surface needs alpha and must not lose it to a re-encode, because every
    /// platform this product draws on decodes it without a codec being chosen,
    /// and because fixing one format is what lets the two formats that would
    /// hurt be refused by construction: a GIF, which `specs/07-estetica.md`
    /// would have animating in a badge, and an SVG, which is a document with
    /// script and network fetches in it rather than a picture.
    SetServerIcon {
        /// The picture, or `None` to have none.
        icon: Option<Vec<u8>>,
    },

    // ---- screen sharing ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Three verbs, and §3.6 of
    // `docs/superpowers/specs/2026-08-22-compartilhamento-de-tela-design.md`
    // asks for exactly three: the beginning, the end, and the key frame. The
    // pictures themselves never come near this stream — they go on a
    // unidirectional stream of their own, opened by whoever is sharing, headed
    // by a `screen::ScreenHeader`. That split is the same one ADR 0027 made for
    // attachments, and here it is measured: `spikes/tela-no-transporte` shows
    // what sharing a queue with the voice costs.
    /// Starts sharing a screen in the voice room this connection's connection is in.
    ///
    /// Carries nothing, like [`Self::LeaveVoiceRoom`]: the voice room is the one the
    /// server already has this connection in, and a voice room taken from the asker
    /// is a voice room the asker can aim somewhere else. What comes back is
    /// [`ServerMessage::ScreenShareStarted`], and the [`ScreenId`] in it is
    /// what the sender then writes at the head of the stream it opens — a
    /// sender cannot open the stream first, because until the server answers
    /// there is nothing to call the transmission.
    ///
    /// It carries no resolution and no codec either. Those describe what is
    /// coming out of the encoder, which is not decided when the button is
    /// pressed and moves afterwards (§5: "a tela não promete a escolha"), so
    /// they are declared where they are true — at the head of the stream.
    StartScreenShare,
    /// Stops the transmission this connection is sending.
    ///
    /// Also carries nothing, for the same reason. Closing the stream says the
    /// same thing and is what happens when a machine goes away, but a verb that
    /// only exists as an absence gives the room no way to tell "she stopped
    /// sharing" from "her link fell" — and those are different sentences.
    StopScreenShare,
    /// Asks whoever is sharing for a key frame.
    ///
    /// §3.3, and it is a measurement rather than a preference: a key frame is
    /// four times the bytes of an ordinary picture — 65 KiB in 1080p, 446 ms of
    /// the whole budget — so sending them on a timer spends the link on
    /// pictures nobody needed. Between two peers there is nobody joining
    /// mid-transmission, so the only party who knows a key frame is needed is
    /// the receiver that has nothing to predict from.
    RequestKeyFrame {
        /// Which transmission.
        screen: ScreenId,
    },

    // ---- a imagem de perfil, da comp da 0.9.0 ----
    //
    // No fim do enum, pela razão que as variantes acima já escrevem.
    /// Põe ou tira a **sua** imagem de perfil.
    ///
    /// # Sem permissão, e é a diferença para o ícone do servidor
    ///
    /// `SetServerIcon` exige `AdministerServer` porque muda o que todo mundo vê
    /// do servidor. Esta muda o que todo mundo vê **de quem a mandou**, e não há
    /// terceiro envolvido: o servidor grava na linha de quem pediu e em nenhuma
    /// outra. Uma permissão aqui seria um operador podendo escolher a cara dos
    /// outros, que é uma funcionalidade diferente e que ninguém pediu.
    ///
    /// Os limites são os mesmos de [`check_server_icon`] — só PNG, 8 KiB,
    /// 256 px de lado —, e a razão de serem os mesmos é que o desenho é o
    /// mesmo: uma figura pequena num quadrado pequeno, que atravessa a rede
    /// inteira toda vez que alguém entra.
    ///
    /// `None` tira a imagem, e é verbo e não lacuna: quem pôs uma precisa poder
    /// dizer que não quer mais nenhuma.
    SetPersonIcon {
        /// A figura, ou `None` para não ter.
        icon: Option<Vec<u8>>,
    },
    /// Troca **o seu** apelido.
    ///
    /// # O que muda, e o que deliberadamente não muda
    ///
    /// Muda como a pessoa aparece no roster, de agora em diante. **Não muda o
    /// que já foi dito:** cada mensagem guarda o apelido de quem a escreveu no
    /// instante em que foi escrita, e é esse que continua sendo mostrado.
    ///
    /// A decisão é de quem desenha o produto, e é a que preserva o registro: um
    /// histórico reescrito é um histórico em que uma conversa passa a citar um
    /// nome que ninguém usava quando ela aconteceu. Quem leu «rafa disse» há um
    /// mês continua lendo isso.
    ///
    /// Sem permissão, pela razão que [`Self::SetPersonIcon`] escreve: a linha
    /// escrita é a de quem pediu.
    ///
    /// O apelido é **único** no servidor — a coluna é `UNIQUE` desde a migração
    /// 1 —, então um nome já tomado é recusado com
    /// [`AlertReason::NicknameTaken`], que é o mesmo motivo que a entrada já
    /// usa. Um verbo novo não inventa uma recusa nova para a mesma coisa.
    SetNickname {
        /// O nome novo.
        name: String,
    },
    /// Pede para receber a imagem desta transmissão.
    ///
    /// # Por que assistir é um pedido, e não o que acontece sozinho
    ///
    /// Até aqui uma transmissão era empurrada para toda a sala: quem abria,
    /// abria para todo mundo. Com uma transmissão por sala isso é o
    /// comportamento certo — ninguém quer clicar para ver a única coisa que está
    /// acontecendo.
    ///
    /// Com várias, empurrar todas para todos custa o que ninguém pediu: cada
    /// pessoa **baixa** uma cópia de cada transmissão e **decodifica** uma por
    /// uma. Numa sala de seis com todos transmitindo, cada máquina receberia
    /// cinco fluxos e abriria cinco decodificadores — e nem a descida nem a CPU
    /// de quem assiste aparecem na conta do §5.1, que só mede a subida de quem
    /// hospeda.
    ///
    /// Sendo pedido, uma transmissão custa o que alguém está de fato olhando: o
    /// servidor não abre cano para quem não pediu, e o teto divide pelas cópias
    /// que existem.
    WatchScreen {
        /// Qual transmissão. Tem de ser uma das da sala em que esta conexão está.
        screen: ScreenId,
    },
    /// Para de receber a imagem desta transmissão.
    ///
    /// Fechar o fluxo diria quase o mesmo, e não serve pelo mesmo motivo que
    /// [`Self::StopScreenShare`] existe: um verbo que só existe como ausência
    /// não distingue «fechei a janela» de «minha conexão caiu», e o servidor
    /// precisa saber a diferença para devolver o teto a quem ficou.
    UnwatchScreen {
        /// Qual transmissão.
        screen: ScreenId,
    },
    /// «Eu empresto a minha subida», ou «deixei de emprestar».
    ///
    /// **Opt-in, e por duas razões independentes.** A primeira é privacidade:
    /// numa malha, quem assiste passa a conhecer o endereço de quem lhe
    /// repassa, e hoje ninguém conhece endereço de ninguém — um servidor não é
    /// necessariamente entre amigos, e o ADR 0021 deixa a admissão poder ser
    /// aberta. A segunda é custo: a máquina de quem empresta passa a subir
    /// cópias para outras pessoas, e ninguém deve gastar a internet de alguém
    /// sem perguntar.
    EmprestarSubida {
        /// O que esta pessoa consente agora no caminho entre pares.
        ///
        /// **Substituiu um booleano `emprestando`.** Ele misturava as duas
        /// razões independentes do §5 num interruptor só — ver
        /// [`ConsentimentoDePar`].
        consentimento: ConsentimentoDePar,
        /// SHA-256 do certificado desta sessão, em hex minúsculo. O mesmo
        /// formato do `fp=` do `seele://` e do pino do ADR 0003 — um formato só
        /// para a mesma coisa.
        impressao: String,
        /// Endereços de **rede local** por onde este par atende.
        ///
        /// O público não vem daqui: ele é a origem da conexão que já está
        /// aberta, e o servidor o tem sem perguntar. Um endereço público que o
        /// cliente afirma seria um endereço que ele pode mentir.
        locais: Vec<std::net::SocketAddr>,
    },
    /// O par que estava servindo esta transmissão não serve mais.
    ///
    /// **Mandada por quem recebe, e nunca por quem empresta:** quem sabe que a
    /// imagem parou é quem estava esperando por ela, e quem empresta pode ter
    /// caído sem chegar a saber de nada.
    ParFalhou {
        /// Qual transmissão.
        screen: ScreenId,
        /// O que aconteceu.
        motivo: MotivoDeFalhaDePar,
    },

    // ---- os MODs deste servidor, ADR 0045 ----
    //
    // No fim da lista, pela razão que as variantes acima já escrevem. Os dois
    // verbos são a resposta ao [`ServerMessage::ModsExigidos`], e não existe um
    // terceiro: ou se aceita o conjunto que foi lido, ou não se entra.
    /// «Li o que este servidor exige, e aceito **este** conjunto.»
    ///
    /// # Por que o conjunto viaja de volta
    ///
    /// Um aceite sem o número que ele aceita é um aceite sobre nada. Ele volta
    /// por duas razões, e as duas são casos reais:
    ///
    /// - **o cliente guardou o aceite de ontem.** Um servidor que trocou de MOD
    ///   recebe um conjunto que não é mais o dele e recusa, que é exatamente o
    ///   «pergunta de novo» do ADR 0045. Sem o número de volta, o servidor
    ///   aceitaria um sim dado a outra coisa;
    /// - **o anúncio e a resposta se cruzaram.** O conjunto pode ter mudado
    ///   entre o quadro que saiu e o que voltou, e o servidor tem de poder
    ///   perceber isso em vez de admitir alguém que leu a lista anterior.
    AceitarMods {
        /// A identidade do conjunto aceito, em hexadecimal minúsculo.
        conjunto: String,
    },
    /// «Não aceito», e a conexão acaba.
    ///
    /// Verbo próprio em vez de simplesmente sumir, pela mesma razão que
    /// [`Self::StopScreenShare`] existe: uma recusa que só existe como ausência
    /// não distingue «li e não quero» de «minha conexão caiu», e quem hospeda
    /// precisa da diferença — a primeira é uma decisão sobre os MODs dele, a
    /// segunda é rede.
    RecusarMods,
    /// Authenticated request to an enabled MOD (wire v6). Identity is server supplied.
    ModRequest {
        /// Correlation identifier, scoped to this connection.
        request: u32,
        /// Installed author/name, or empty to list enabled MODs.
        id: String,
        /// Channel context.
        channel: ChannelId,
        /// Bounded JSON owned by the MOD.
        payload: String,
    },

    // ---- cargos e permissões, SEELE 0.17 (ADR 0064) ----
    //
    // No fim da lista (ADR 0058/0063), na linha 2 em rascunho. Todos exigem
    // `ManageRoles` e passam pela regra de `crate::cargos::Estado::decidir`,
    // no servidor e no instante do pedido. A resposta a uma recusa é
    // `ServerMessage::CargoRecusado`; a um sim, o `QuadroDeCargos` novo, que
    // vai a todos.
    /// Cria um cargo, na posição 1 (logo acima do `@everyone`).
    CriarCargo {
        /// A revisão do `QuadroDeCargos` que a tela viu. Uma velha é
        /// recusada com `RecusaDeCargo::RevisaoVelha`.
        revisao: u64,
        /// O nome.
        nome: String,
        /// O que concede.
        concede: Vec<crate::cargos::Permissao>,
        /// O que restringe.
        restringe: Vec<crate::cargos::Permissao>,
    },
    /// Troca o nome e as listas de um cargo. As listas vão inteiras.
    EditarCargo {
        /// A revisão do `QuadroDeCargos` que a tela viu. Uma velha é
        /// recusada com `RecusaDeCargo::RevisaoVelha`.
        revisao: u64,
        /// Qual.
        cargo: RoleId,
        /// O nome novo; ignorado no `@everyone`.
        nome: String,
        /// O que passa a conceder.
        concede: Vec<crate::cargos::Permissao>,
        /// O que passa a restringir.
        restringe: Vec<crate::cargos::Permissao>,
    },
    /// Põe um cargo noutra posição (de 1 em diante).
    MoverCargo {
        /// A revisão do `QuadroDeCargos` que a tela viu. Uma velha é
        /// recusada com `RecusaDeCargo::RevisaoVelha`.
        revisao: u64,
        /// Qual.
        cargo: RoleId,
        /// A posição nova.
        posicao: u32,
    },
    /// Apaga um cargo, e as atribuições dele.
    ApagarCargo {
        /// A revisão do `QuadroDeCargos` que a tela viu. Uma velha é
        /// recusada com `RecusaDeCargo::RevisaoVelha`.
        revisao: u64,
        /// Qual.
        cargo: RoleId,
    },
    /// Dá um cargo a uma pessoa.
    AtribuirCargo {
        /// A revisão do `QuadroDeCargos` que a tela viu. Uma velha é
        /// recusada com `RecusaDeCargo::RevisaoVelha`.
        revisao: u64,
        /// Quem.
        pessoa: PersonId,
        /// Qual.
        cargo: RoleId,
    },
    /// Tira um cargo de uma pessoa.
    RevogarCargo {
        /// A revisão do `QuadroDeCargos` que a tela viu. Uma velha é
        /// recusada com `RecusaDeCargo::RevisaoVelha`.
        revisao: u64,
        /// Quem.
        pessoa: PersonId,
        /// Qual.
        cargo: RoleId,
    },
    /// Pede o `QuadroDeCargos`. Sem permissão: os cargos de um servidor são
    /// visíveis a quem está nele.
    PedirCargos,
    /// Um pedido a um MOD **que nomeia a ação declarada** que ele executa.
    ///
    /// O servidor confere, antes de despachar, que um MOD ligado declarou
    /// `acao` e que esta pessoa a tem agora
    /// (`crate::cargos::Estado::autorizar_acao_de_mod`). Só então a metade de
    /// servidor recebe o pedido, com `contexto.acao` igual a esta ação. Uma
    /// recusa volta no mesmo `ModReply`, com `{"ok":false,"recusa":…}`.
    ///
    /// O `ModRequest` de antes continua igual e com a regra de antes (ler o
    /// canal; `admin` e `write` no contexto), e lá `contexto.acao` é `null`.
    AcaoDeMod {
        /// A correlação, como no `ModRequest`.
        request: u32,
        /// `autor/nome`.
        id: String,
        /// O canal; zero é o escopo de servidor, como no `ModRequest`.
        channel: ChannelId,
        /// A ação declarada no `mod.json`.
        acao: String,
        /// O JSON do MOD.
        payload: String,
    },

    /// A máquina de um MOD passa a servir um túnel de jogo (protocolo 12).
    ///
    /// Só vale de um MOD ligado que declara o poder `porta`; o servidor confere
    /// e responde com [`ServerMessage::TunelConcedido`] ou
    /// [`ServerMessage::TunelRecusado`]. `porta` é a porta do jogo **na máquina
    /// de quem serve**: o produto só a discará em `127.0.0.1`.
    ServirTunel {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel, [`crate::tunel::nome_valido`].
        nome: String,
        /// O que o túnel carrega.
        protocolo: crate::tunel::ProtocoloDeTunel,
        /// A porta do jogo na máquina.
        porta: u16,
    },
    /// A máquina para de servir o túnel.
    PararTunel {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
    },
    /// Quem joga pede para alcançar o túnel de uma máquina.
    ///
    /// O servidor confere, a cada entrada, que a pessoa tem a ação
    /// [`crate::tunel::ACAO_ENTRAR_NO_JOGO`] do MOD (ADR 0064).
    EntrarNoTunel {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
    },
    /// Quem joga deixa o túnel.
    SairDoTunel {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
    },
    /// O caminho direto de um túnel falhou, e por quê.
    ///
    /// O mesmo motivo de [`Self::ParFalhou`], para o servidor desfazer a
    /// apresentação e o túnel seguir pela estrela.
    TunelFalhou {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// O que aconteceu.
        motivo: MotivoDeFalhaDePar,
    },
    /// A pessoa que opera a máquina aceitou o que o servidor lhe mostrou
    /// (protocolo 12, API 8 parte 3).
    ///
    /// `resumo` é o de [`crate::maquina::resumo_da_oferta`] em hex: o aceite
    /// vale para aquela oferta, aquele pacote e aquele servidor, e só para eles.
    AceiteDeMaquina {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O resumo do que foi mostrado, 64 caracteres em hex minúsculo.
        resumo: String,
    },
    /// A pessoa não vai rodar a máquina, e por quê.
    RecusaDeMaquina {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O motivo, enumerado.
        motivo: crate::maquina::MotivoDaRecusaDeMaquina,
    },
    /// A máquina parou, e por quê.
    MaquinaParada {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O motivo, enumerado.
        motivo: crate::maquina::MotivoDaParadaDeMaquina,
    },
    /// Um pedido da metade de servidor do MOD à máquina, que se responde com o
    /// [`ServerMessage::ModReply`] de sempre. Mesmo teto de `payload` que o
    /// [`Self::ModRequest`].
    PedidoDaMaquina {
        /// A correlação, como no `ModRequest`.
        request: u32,
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O JSON do MOD.
        payload: String,
    },

    /// Grava o perfil **de quem pede** (SEELE 0.19, protocolo 12).
    ///
    /// Sem campo de pessoa, de propósito: o servidor grava a linha da sessão,
    /// e ninguém edita o perfil de outro. `revisao` é a que o editor viu; se
    /// ela não for a atual, volta `PerfilRecusado { RevisaoVelha }`. A cor
    /// viaja em três bytes; a regra dos textos é `crate::perfil::validar`.
    GravarPerfil {
        /// A revisão esperada.
        revisao: u32,
        /// Até 40 code points.
        nome_exibido: String,
        /// Até 30 code points.
        pronomes: String,
        /// Até 60 code points.
        status: String,
        /// Até 280 code points, com quebras de linha.
        bio: String,
        /// `#rrggbb`.
        cor: [u8; 3],
        /// A moldura.
        efeito: crate::perfil::Efeito,
    },
    /// Tira a foto ou a capa de quem pede. Trocar a imagem é pelo fluxo de
    /// imagem (`PedidoDeImagem::EnviarAoPerfil`); tirar não tem bytes.
    TirarImagemDoPerfil {
        /// Qual das duas.
        lado: crate::perfil::LadoDoPerfil,
    },

    // ---- a mesa mínima de texto da 1.0 (protocolo 13) ----
    /// Reescreve o corpo de uma mensagem **de quem pede**.
    ///
    /// Só o autor edita: editar não é moderar, e nem quem administra o
    /// servidor põe palavras na boca de outra pessoa (a moderação é o
    /// [`Self::RemoveMessage`], que aparece como remoção). O corpo tem as
    /// mesmas regras do [`Self::SendMessage`].
    ///
    /// Sem canal, pelo motivo do `RemoveMessage`: o canal do anúncio sai da
    /// linha gravada, e não de quem pede. A resposta é o
    /// [`ServerMessage::MessageEdited`] difundido a quem lê o canal; a recusa
    /// é um [`AlertReason::PedidoRecusado`] (a mensagem não existe) ou
    /// [`AlertReason::PermissionDenied`] (a mensagem é de outra pessoa).
    EditMessage {
        /// Qual mensagem.
        id: MessageId,
        /// O corpo novo.
        body: String,
    },
    /// Tira todo banimento de uma conta. A mesma permissão e a mesma
    /// hierarquia do [`Self::BanPerson`].
    ///
    /// A resposta a quem pediu é a lista atualizada
    /// ([`ServerMessage::Banidos`]); os outros recebem o
    /// [`ServerMessage::MembroNovo`] de quem voltou a ser membro.
    UnbanPerson {
        /// Quem.
        person: PersonId,
    },
    /// Pede a lista de banidos. Só para quem pode banir; a resposta é
    /// [`ServerMessage::Banidos`], em partes.
    ListBans,
    /// **Esta conexão ligou a mídia RTP** (protocolo 13, ADR 0067): daqui em
    /// diante as transmissões a que esta sessão assiste descem por ela
    /// ([`ServerMessage::TelaPorMidia`]) em vez de pelo canal `u`, e a dela
    /// pode subir por ela ([`Self::TelaPorMidia`]).
    ///
    /// Dito, e não deduzido do número do protocolo: a página do navegador
    /// fala o mesmo número e não tem mídia. Quem recebe isto liga a mídia do
    /// lado dele. Não há volta: a mídia fica ligada até a conexão acabar.
    MidiaLigada,
    /// **A transmissão desta pessoa sobe por RTP** (protocolo 13, ADR 0067),
    /// na faixa 0 da mídia da conexão, e esta é a abertura dela: os mesmos
    /// onze bytes que abrem o canal `u` ([`crate::screen::ScreenHeader`]).
    ///
    /// Só depois de [`Self::MidiaLigada`]. Vem depois do
    /// [`ServerMessage::ScreenShareStarted`] e antes do primeiro quadro. Vem
    /// de novo a cada geração (uma troca de medidas): a geração
    /// nova começa num quadro-chave. Quem manda isto não abre o canal `u`.
    TelaPorMidia {
        /// A abertura, como iria no canal.
        abertura: [u8; crate::screen::SCREEN_HEADER_LEN],
    },
    /// **O que este cliente mede da própria recepção** (protocolo 13): a perda
    /// e o jitter da voz que chega a ele, que só existem no receptor.
    ///
    /// Sai cerca de uma vez por segundo
    /// ([`crate::signal::INTERVALO_DO_RELATO_MS`]) enquanto há o que medir, e
    /// vale por [`crate::signal::VALIDADE_DO_RELATO_MS`]. O servidor o põe na
    /// conta do sinal **de quem relatou** e de mais ninguém: é o que fecha o
    /// buraco de quem está calado e sem vídeo, de quem o servidor não mede
    /// perda nenhuma.
    ///
    /// Sem resposta. A forma dos números é conferida por
    /// [`crate::signal::Recepcao::confere`], **e não pelo [`Validate`]**, de
    /// propósito: o `Validate` roda no `decode`, e um quadro que ele recusa
    /// encerra a leitura do controle. Um número torto num relato de telemetria
    /// não vale a sessão — o servidor o ignora e segue.
    RelatoDeRecepcao(crate::signal::Recepcao),
    /// **Esta entrada chega pela ponte de um amigo** (protocolo 14, ADR 0074):
    /// o caminho do enlace anda pelo repasse do PC de `ponte`.
    ///
    /// Sai **entre o desafio e a prova**, e só quando o servidor carimbou o
    /// `Challenge` com 14 ou mais: é antes da sessão existir, então quem
    /// hospeda decide antes de qualquer um ver a pessoa chegar. Desligada a
    /// opção «aceitar entradas por ponte de amigos», a resposta é
    /// `Disconnecting { PonteRecusada }`; ligada, a pessoa entra e a lista de
    /// pessoas a marca ([`ServerMessage::PelaPonte`]).
    ///
    /// O nome é o que quem entra diz do amigo, informativo como o do aceite da
    /// ligação pessoal: a segurança da conversa não depende dele. Até
    /// [`MAX_NOME_DA_PONTE_LEN`] bytes, não vazio e sem controle.
    EntroPelaPonte {
        /// O nome do amigo que repassa.
        ponte: String,
    },

    /// **Este membro pode receber e mandar a voz e a tela pela nuvem**
    /// (protocolo 15, desenho «tela pela nuvem»): ele sabe abrir a segunda
    /// conexão, com o SFU da Cloudflare, e cifrar cada quadro com a chave do
    /// grupo.
    ///
    /// Sai uma vez, depois da entrada. A página sem `RTCRtpScriptTransform`
    /// **não** manda, e quem hospeda segue com ela pelo caminho de hoje. Só
    /// quem mandou recebe [`ServerMessage::NuvemLigada`].
    NuvemPossivel,
    /// **Abra a minha sessão na nuvem**: a oferta da segunda conexão. Quem
    /// hospeda a leva à API da Cloudflare (`sessions/new`) e devolve a
    /// resposta em [`ServerMessage::NuvemAberta`].
    NuvemAbrir {
        /// A oferta SDP, até [`crate::nuvem::MAX_SDP_LEN`] bytes.
        oferta: String,
    },
    /// **Publique estas faixas** da minha sessão (a voz, a tela, a câmera, o
    /// som da tela). Quem hospeda as publica (`tracks/new`, `location:
    /// "local"`) com nomes aleatórios e devolve a resposta em
    /// [`ServerMessage::NuvemPublicada`].
    NuvemPublicar {
        /// A oferta SDP com as faixas novas.
        oferta: String,
        /// O que cada `mid` da oferta leva, até
        /// [`crate::nuvem::MAX_FAIXAS_POR_MENSAGEM`].
        faixas: Vec<crate::nuvem::FaixaPublicada>,
    },
    /// A resposta a um [`ServerMessage::NuvemAssinar`]: quem hospeda a leva à
    /// API (`renegotiate`).
    NuvemResposta {
        /// A resposta SDP.
        resposta: String,
    },
    /// **Quanto recebi da nuvem**, em bytes, desde o último relato (a cada
    /// 30 s): a metade do teto que quem hospeda não vê. Ele soma o maior entre
    /// o que estima e o que os membros relatam.
    NuvemRecebido {
        /// Os bytes recebidos do SFU desde o último relato.
        bytes: u64,
    },
    /// **A nuvem caiu para mim** (ADR 0075): nenhuma faixa assinada trouxe
    /// pacote por 800 ms (com a voz calada a cada 400 ms, toda voz assinada
    /// manda algo), ou o ICE com a nuvem caiu. Quem manda já voltou ao caminho
    /// de hoje; quem hospeda passa a assinar por ele (a ponte dos membros
    /// antigos) sem derrubar a nuvem dos outros, e a desliga para todos se
    /// metade da sala cair em 5 s.
    NuvemCaiu,
    /// **Quero publicar** (N11, ADR 0075): tenho faixa nova para a nuvem e
    /// peço a vez de oferecer. Vai sem SDP: a oferta só é criada quando quem
    /// hospeda responde [`ServerMessage::NuvemSuaVez`], e quem hospeda não
    /// manda [`ServerMessage::NuvemAssinar`] a este membro enquanto a vez
    /// está com ele. Assim nunca há duas ofertas cruzadas, e ninguém desfaz
    /// a sua (a Cloudflare reusa o `mid` desfeito com outro mapa de
    /// extensões, e o navegador recusa).
    NuvemQueroPublicar,

    // ---- o servidor cego (protocolo 16, ADR 0076) ----
    //
    // As variantes do servidor cego vêm primeiro no fim das listas do 16; as
    // do importador vêm depois delas (decisão do coordenador, 03/12/2026).
    /// **Crie esta época** (a resposta a [`ServerMessage::CegoGire`]): a chave
    /// nova, sorteada neste app, selada para cada membro que o servidor
    /// listou. Vale a primeira que chegar com a época seguinte à atual.
    CegoNovaEpoca {
        /// A época nova (a atual + 1).
        epoca: u32,
        /// Um envelope por membro, até
        /// [`crate::cego::MAX_ENVELOPES_POR_MENSAGEM`].
        envelopes: Vec<crate::cego::EnvelopeDaChave>,
    },
    /// **Entregue estas chaves** a quem não as tem (a resposta a
    /// [`ServerMessage::CegoFaltaChave`], ou as próprias, depois de abrir o
    /// convite). Só de épocas que quem entrega tem.
    CegoEntregar {
        /// Os envelopes, até [`crate::cego::MAX_ENVELOPES_POR_MENSAGEM`].
        envelopes: Vec<crate::cego::EnvelopeDaChave>,
    },
    /// **Crie um convite com a chave** (exige
    /// [`Permission::AdministerServer`]): o servidor guarda o envelope junto
    /// ao token e responde [`ServerMessage::CegoConviteCriado`]. O segredo que
    /// abre o envelope fica só no link.
    CegoCriarConvite {
        /// Para quem, como no `seeled convite` (até [`MAX_CLIENT_NAME_LEN`]).
        observacao: String,
        /// Entra direto, sem passar pelo porteiro (ADR 0071).
        entra_direto: bool,
        /// O envelope do convite (`cego::selar_convite`), até
        /// [`crate::cego::MAX_ENVELOPE_DO_CONVITE`] bytes.
        envelope: Vec<u8>,
    },
    /// **Quero um remetente de mídia** para um cifrador novo (a voz, a tela,
    /// a câmera): o servidor responde [`ServerMessage::CegoRemetente`].
    CegoPedirRemetente,
    // ---- 74–77: reservado: importador do Discord, adiado — ADR 0077 ----
    //
    // `ImportarCargo`, `ImportarCanal`, `ImportarPessoa` e `ImportarHistorico`
    // saíram da 2.0 antes de publicar (decisão do dono de 03/12/2026; o código
    // está no ramo `feat/importar-do-discord`). Desde o 17 estas quatro
    // variantes guardam os ordinais (o `serde` conta pela posição, e o
    // `CegoRegistrar` precisava do 78), e **nenhuma é mensagem válida**: o
    // `validate` as recusa (`ControlError::Reservado`), então elas não saem
    // por `encode` nem entram por `decode`, e `decode_da_lista` as lê como
    // desconhecidas ([`ListaDeCima::RESERVADAS`]). Quando o importador voltar,
    // as dele tomam estes lugares, com os campos dele.
    /// Reservado ao importador (ordinal 74). Nunca vai ao fio.
    #[doc(hidden)]
    ReservadoAoImportador74,
    /// Reservado ao importador (ordinal 75). Nunca vai ao fio.
    #[doc(hidden)]
    ReservadoAoImportador75,
    /// Reservado ao importador (ordinal 76). Nunca vai ao fio.
    #[doc(hidden)]
    ReservadoAoImportador76,
    /// Reservado ao importador (ordinal 77). Nunca vai ao fio.
    #[doc(hidden)]
    ReservadoAoImportador77,

    // ---- a lista de quem tem a chave (protocolo 17, ADR 0076) ----
    /// **Os registros das chaves que eu selei** (ordinal 78): um por envelope
    /// de um [`Self::CegoNovaEpoca`] ou [`Self::CegoEntregar`] que este app
    /// acabou de mandar, assinado pela identidade dele. O servidor guarda o
    /// que confere (a assinatura, quem assina é quem manda, e o resumo bate
    /// com o envelope guardado) e responde [`ServerMessage::CegoLista`] com
    /// `resposta`. Só a um servidor que mandou a lista (17 ou acima).
    CegoRegistrar {
        /// Até [`crate::quem_tem_a_chave::MAX_REGISTROS_POR_MENSAGEM`].
        registros: Vec<crate::quem_tem_a_chave::RegistroDaChave>,
    },

    // ---- o banner do servidor (protocolo 18, SEELE 2.0.2) ----
    //
    // O banner viaja pelo caminho da capa do perfil: os bytes vão e voltam
    // pelo fluxo de imagem (`volume::PedidoDeImagem::EnviarAoBanner` e
    // `LerDoBanner`), em `perfis/<sha256>`, até `perfil::TETO_DA_IMAGEM`, e o
    // controle só leva a referência ([`ServerMessage::ServerBannerChanged`]).
    // Pôr um banner é, portanto, um envio pelo fluxo; tirar é este verbo.
    /// **Tira o banner do servidor** (ordinal 79).
    /// [`Permission::AdministerServer`], como [`Self::SetServerIcon`]: muda o
    /// que todo mundo vê do servidor. Sem banner, não há escrita nem difusão.
    ///
    /// Só a um servidor que negociou 18 ou acima: um app novo diante de um
    /// servidor 17 não oferece trocar o banner.
    RemoveServerBanner,

    // ---- o selo do perfil (protocolo 18, SEELE 2.0.2) ----
    /// **Publica (ou tira) o selo do perfil de quem pede** (ordinal 80): o
    /// transporte de um [`crate::selo_do_perfil::SeloDoPerfil`], como o
    /// serviço de contas o emitiu, ou `None` para tirar.
    ///
    /// Sem campo de pessoa, como [`Self::GravarPerfil`]: o selo é sempre o de
    /// quem está na sessão. O servidor **não confere a assinatura** (ele não
    /// conhece a chave do serviço, e nem precisa: quem vê confere); ele só
    /// recusa, calado, o selo que diz ser de outra identidade que não a da
    /// sessão ([`crate::selo_do_perfil::SeloDoPerfil::ler_sem_conferir`]), e o
    /// guarda na memória, sem disco, até a pessoa publicar outro. Até
    /// [`crate::selo_do_perfil::MAX_TRANSPORTE`] bytes.
    ///
    /// Só a um servidor que negociou 18 ou acima.
    PublicarSelo {
        /// O transporte do selo, ou `None` para tirar.
        selo: Option<String>,
    },

    // ---- o dono muda os MODs à distância (protocolo 19, SEELE 2.0.5) ----
    /// **Define o conjunto de MODs deste servidor** (ordinal 81): exatamente
    /// estes ligados, e todo o resto desligado, num ato, como o SALVAR da tela
    /// de quem hospeda. Ver [`crate::conjunto_de_mods`].
    ///
    /// Só do **dono declarado** do servidor; de qualquer outro, a recusa
    /// [`crate::conjunto_de_mods::RecusaDoConjunto::NaoEODono`]. O servidor
    /// busca no catálogo assinado o que ainda não tem, confere, e só então
    /// grava. A resposta é [`ServerMessage::ConjuntoDeModsDefinido`] ou
    /// [`ServerMessage::ConjuntoDeModsRecusado`], só a quem pediu.
    ///
    /// `base` é a identidade do conjunto que a tela leu (vazia dispensa a
    /// conferência): se o servidor já estiver em outro, a recusa
    /// `ConjuntoMudou` devolve o de agora, e nada é gravado por cima da
    /// decisão de outra pessoa.
    ///
    /// Só a um servidor que negociou 19 ou acima.
    DefinirConjuntoDeMods {
        /// Os MODs que passam a ser exigidos.
        ligados: Vec<crate::conjunto_de_mods::ModDoConjunto>,
        /// A identidade do conjunto que a tela leu, ou vazia.
        base: String,
    },

    // ---- a aparência pública (protocolo 20, ADR 0080) ----
    /// **Pede a aparência pública do servidor, no lugar do `Hello`** (ordinal
    /// 82). É o primeiro e único quadro de quem quer só desenhar o cartão de
    /// um servidor em que ainda não entrou: sai carimbado com a mínima da
    /// faixa, como o `Hello`, e o servidor responde
    /// [`ServerMessage::AparenciaPublica`]. Não abre sessão.
    ///
    /// Um servidor 19 ou anterior não conhece o ordinal e recusa com
    /// `Disconnecting { ProtocolViolation }` no mesmo carimbo: é assim que
    /// quem pediu sabe que ele é antigo. Ver [`crate::aparencia_publica`].
    PedirAparencia {
        /// A faixa de números que quem pede fala, como no `Hello`.
        faixa: crate::version::Faixa,
        /// Os SHA-256 das imagens que quem pede já guarda, até
        /// [`crate::aparencia_publica::MAX_JA_TEM`]: o ícone PNG cujo hash
        /// está aqui vem sem os bytes.
        ja_tem: Vec<[u8; 32]>,
    },
    /// **Mostra ou esconde a aparência pública** (ordinal 83), de quem tem
    /// `AdministerServer`. O servidor guarda a escolha e difunde
    /// [`ServerMessage::AparenciaPublicaDefinida`] a quem administra.
    ///
    /// Só a um servidor que negociou 20 ou acima.
    DefinirAparenciaPublica {
        /// `true`: o servidor responde a aparência a quem ainda não entrou.
        publica: bool,
    },
}

/// Server to client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    /// Asks the client to prove who it is.
    ///
    /// Present in the handshake diagram of `specs/02-protocolo.md` but missing
    /// from its message table.
    Challenge {
        /// Random nonce to sign.
        nonce: Vec<u8>,
    },
    /// Authentication succeeded. The session is now PATTERN: BLUE.
    Session {
        /// Session identifier.
        id: SessionId,
        /// Which person this connection is.
        person: PersonId,
        /// The media source assigned to this connection — gap G1.
        ///
        /// `specs/08-seguranca.md`: the server assigns it and never accepts one
        /// from the client. A client needs to know its own in order to read its
        /// own telemetry back.
        ssrc: Ssrc,
        /// Name of the server.
        server: String,
        /// Voice channels visible to this person.
        voice_rooms: Vec<VoiceRoomInfo>,
        /// Text channels visible to this person.
        channels: Vec<ChannelInfo>,
        /// Roles defined on this server.
        roles: Vec<Role>,
        /// What **this** person may do, as PERMISSIONS resolved it.
        ///
        /// `roles` above is the server's catalogue of roles; nothing on the wire
        /// ever told a client which of them it holds, so no shell could tell
        /// whether to offer a control at all. Resolved server-side rather than
        /// sent as role identifiers for the shell to intersect, because
        /// "negadas vencem concedidas" (`specs/04-servidor-seele.md`) is a rule
        /// that would then be re-implemented in every shell, and wrongly in at
        /// least one of them.
        ///
        /// This is **convenience, never enforcement**. `specs/08-seguranca.md`:
        /// "A interface esconder é conveniência; o servidor negar é a
        /// segurança." Every action is checked again when it is asked for.
        permissions: Vec<Permission>,
    },
    /// A person entered a voice room.
    PersonJoined {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// Who.
        profile: PersonProfile,
        /// Their media source — gap G1. This is the mapping
        /// `specs/02-protocolo.md` says the client resolves from the control
        /// channel, and which nothing previously carried.
        ssrc: Ssrc,
    },
    /// A person left a voice room.
    PersonLeft {
        /// Which voice room.
        voice_room: VoiceRoomId,
        /// Who.
        person: PersonId,
    },
    /// A person's state changed.
    PersonState(PersonState),
    /// A message was posted.
    MessageReceived {
        /// Which Channel.
        channel: ChannelId,
        /// Server-assigned identifier.
        id: MessageId,
        /// Who wrote it.
        author: PersonId,
        /// When the server accepted it, in **seconds** since the Unix epoch.
        ///
        /// The unit is in the name because it was wrong once: PERSISTENCE stores
        /// seconds, this field was declared in milliseconds, and every real
        /// message would have been drawn as 1970 while the tests — which used
        /// synthetic milliseconds — passed.
        ///
        /// The server's clock, not the client's, and not the arrival time.
        /// Without it a page of history has no time on it at all: the receiving
        /// client only knows when the *page* arrived, which is now.
        /// `specs/06-clientes-gui.md` requires a session to be resumable in
        /// another client "sem perda de histórico", and history whose channels all
        /// claim to have been written the moment the app opened has lost
        /// something.
        at_seconds: i64,
        /// What the author is called.
        ///
        /// Carried with the message rather than looked up, because a client
        /// reading history has never seen most of these people arrive and has
        /// no other way to learn their names. Without it a resumed session
        /// attributes everything written before you got there to "pessoa 1".
        author_nickname: String,
        /// Body.
        body: String,
        /// What it replies to.
        replies_to: Option<MessageId>,
        /// Echo of the sender's identifier, so a client can match its own
        /// pending send instead of showing it twice.
        client_message_id: Option<ClientMessageId>,
        /// The file hanging off it, if any. ADR 0027.
        ///
        /// Carried with the message rather than fetched per message, for the
        /// reason `author_nickname` is: a client reading history would
        /// otherwise need one round trip per channel to find out whether there is
        /// a file at all.
        ///
        /// **The text survives the file.** When the bytes have been evicted
        /// this is still `Some`, with the name, the size, and
        /// [`AttachmentState::Expired`] — which is the entire reason the row
        /// outlives the blob. A `None` here would draw as a message with
        /// nothing in it and nobody would learn a file had been there.
        attachment: Option<AttachmentInfo>,
    },
    /// A message was edited.
    MessageEdited {
        /// Which Channel.
        channel: ChannelId,
        /// Which message.
        id: MessageId,
        /// New body.
        body: String,
    },
    /// A message was removed.
    MessageRemoved {
        /// Which Channel.
        channel: ChannelId,
        /// Which message.
        id: MessageId,
    },
    /// Connection quality and subsystem health.
    Telemetry(Telemetry),
    /// Something the interface should surface.
    Alert {
        /// How loud.
        severity: AlertSeverity,
        /// What about. Enumerated, so the shell can localise it.
        reason: AlertReason,
        /// The operator's own words, when they have any.
        ///
        /// Not a hole in the enumerated-reasons rule: an operator writing about
        /// their own server is data, not an error reason.
        operator_text: Option<String>,
    },
    /// Echo of a [`ClientMessage::Ping`].
    Pong {
        /// The client's timestamp, unchanged.
        timestamp: u64,
    },
    /// The session is ending, and why.
    Disconnecting {
        /// Enumerated reason. Never generic — `specs/02-protocolo.md`.
        reason: DisconnectReason,
    },

    // ---- rooms, made by whoever hosts ----
    //
    // Appended last, for the same reason as their client-side counterparts.
    //
    // Sent to **everybody connected**, the person who asked included. Without
    // that, a voice room made at nine o'clock is a voice room nobody sees until they
    // reconnect — and "reconnect to see the room I just told you about" is the
    // kind of instruction that makes a product feel broken rather than new.
    /// A voice room was created.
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

    // ---- moderation ----
    //
    // Three of the four verbs need no announcement of their own: a kick and a
    // ban both end with [`Self::Disconnecting`], which already enumerates
    // `Kicked` and `Banned`; a removal is [`Self::MessageRemoved`], which every
    // shell already folds in. Only being moved had nothing that could say it.
    /// This person's connection is now in a different voice room, by somebody else's hand.
    ///
    /// Sent only to the person who was moved. Everybody else learns it the
    /// ordinary way, as a [`Self::PersonLeft`] from the old voice room and a
    /// [`Self::PersonJoined`] in the new one — there is nothing special about a
    /// move from outside, and inventing a second way to say "somebody is in
    /// that room now" would mean every shell learning both.
    ///
    /// What makes this its own message is that the moved client has to change
    /// **its own** idea of where it is, and that is a fact no `PersonJoined` has
    /// ever carried: a client sets its current voice room on the way *out*, when it
    /// asks. Without this it would keep sending voice into the room it thought
    /// it was in and drawing that room's roster around itself.
    MovedToVoiceRoom {
        /// Where the connection is now.
        voice_room: VoiceRoomId,
    },

    // ---- unmaking a room ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Sent to **everybody connected**, the person who asked included, exactly
    // like the four announcements above: a room that goes on being drawn until
    // the next handshake is a room people keep trying to walk into.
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
    /// What destroying o canal would cost, counted now.
    ///
    /// The answer to [`ClientMessage::WeighChannel`], and the numbers a
    /// confirmation is built out of. Counted at the moment of asking rather
    /// than carried on [`ChannelInfo`], because a count on the room list would be
    /// stale by every message sent since it was drawn — and stale is the one
    /// thing a number in this particular sentence may not be.
    ChannelWeighed {
        /// Which Channel.
        channel: ChannelId,
        /// How many messages are in it that anybody can read.
        ///
        /// Messages already taken off the Channel by [`ClientMessage::RemoveMessage`]
        /// are not counted. They are gone from every screen already, so
        /// counting them would inflate what the reader is told they are about
        /// to lose by a number only the database can see.
        messages: u32,
        /// How many distinct people wrote them.
        authors: u32,
        /// When the oldest one was written, in seconds since the Unix epoch.
        ///
        /// `None` when the Channel is empty, which is the one case where the
        /// sentence has no date to give and must say something else instead.
        oldest_at_seconds: Option<i64>,
    },

    // ---- attachments ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Neither of these carries bytes. A file goes on its own unidirectional
    // stream in both directions; what crosses control is the **reason**, which
    // is where `specs/02-protocolo.md` says every reason already lives.
    /// A transfer was not taken, and why.
    ///
    /// Sent only to the person who was sending, and nothing is published: no
    /// half message, and no message pointing at a file that does not exist.
    /// Keyed by `client_message_id` rather than by anything the server assigned,
    /// because at the moment of refusal the server has assigned nothing — the
    /// sender's own key is the only name the two ends share.
    AttachmentRefused {
        /// Which of the sender's messages this was.
        client_message_id: ClientMessageId,
        /// Why. Enumerated, so the shell writes a different sentence for a file
        /// that will never fit and one that would fit in a minute.
        reason: AttachmentRefusal,
    },
    /// A file that was asked for is not coming.
    ///
    /// The expected case is [`AttachmentRefusal::Expired`]: the bytes were
    /// evicted to keep the server under its ceiling, the row survived, and this
    /// is what turns that row into a sentence on somebody's screen.
    AttachmentUnavailable {
        /// Which attachment.
        attachment: AttachmentId,
        /// Why.
        reason: AttachmentRefusal,
    },

    // ---- what the server calls itself ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Sent to **everybody connected**, the person who asked included, exactly
    // like the four room announcements: a server that goes on being drawn under
    // its old name until the next handshake is the failure ADR 0032 names —
    // the screen of whoever renamed it showing one thing and everybody else's
    // showing another.
    /// The server has a new name.
    ServerRenamed {
        /// What it is called now.
        name: String,
    },
    /// The server has a new icon, or none.
    ///
    /// Also sent **once per session, straight after
    /// [`ServerMessage::Session`], when the server has one**. Silence there
    /// means there is none: `Session` describes the server from scratch — the
    /// name and both channel lists come out of it — so a client that reconnects
    /// into a server whose picture was taken down while it was away stops
    /// drawing the old one by having been introduced to the server again, not by
    /// being handed a `None`. A server with no icon, which is every server that
    /// exists today, therefore exchanges exactly the frames it did before this
    /// message was added.
    ///
    /// `None` **in a session** is the other thing: an operator taking the
    /// picture down while people are connected, which has to reach them.
    ///
    /// Its own frame rather than a field on `Session`, for the third reason ADR
    /// 0032 gives against the icon: `Session` already carries the voice_rooms, the
    /// Channels, the roles and the permissions inside [`MAX_FRAME_LEN`], and a
    /// picture sharing that budget would make a big server fail to admit anybody
    /// because of a decoration.
    ///
    /// What this costs, said plainly: the bytes cross once per session instead
    /// of once per machine. Addressing the picture by the hash of its content
    /// and letting a client say it already has that one is the cheaper design
    /// and needs a stream of its own to fetch it on; at
    /// [`MAX_SERVER_ICON_LEN`] the saving is 8 KiB per reconnection, which does
    /// not yet pay for a second transfer path.
    ServerIconChanged {
        /// The picture, or `None` when the server has none.
        icon: Option<Vec<u8>>,
    },

    // ---- screen sharing ----
    //
    // Appended last, for the reason [`AlertReason::RateLimited`] gives.
    //
    // Sent to everybody in the voice room, the sharer included — the sharer needs the
    // [`ScreenId`] before it can open a stream, and everybody else needs to
    // know a stream is about to arrive rather than discovering it by being
    // handed one.
    /// Somebody started sharing a screen.
    ///
    /// Also sent to a person who **enters** a voice room where a transmission is
    /// already running, straight after their [`Self::PersonJoined`]. That is a
    /// rule for the server rather than a message of its own, and it is the
    /// reason [`VoiceRoomInfo`] gained no field: a client learns about a
    /// transmission the same way whether it was there when it began or not,
    /// and there is only one frame to understand instead of two.
    ScreenShareStarted {
        /// Which voice room it is happening in.
        voice_room: VoiceRoomId,
        /// Who is sharing.
        person: PersonId,
        /// What to call the transmission from now on.
        ///
        /// Assigned here, by the server, and never taken from the sender — the
        /// rule `specs/08-seguranca.md` applies to [`Ssrc`], and a **different**
        /// identifier from it for the reason §3.6 gives: a screen is not a
        /// talker, and the table of `ssrc` → person must not have to grow a
        /// second kind of row.
        screen: ScreenId,
    },
    /// A transmission ended.
    ///
    /// Carries no reason. The two ways it ends — somebody pressed stop, or the
    /// sender went away — are already told apart by everything else that
    /// happens: a person who left produces [`Self::PersonLeft`], and one who is
    /// still in the room stopped on purpose.
    ScreenShareStopped {
        /// Which voice room it was happening in.
        voice_room: VoiceRoomId,
        /// Which transmission ended.
        screen: ScreenId,
    },
    /// Somebody watching has nothing to predict from and needs a key frame.
    ///
    /// Sent only to the person who is sharing, and it carries who asked because
    /// the sender may hold one stream per watcher: without a name it would have
    /// to spend a key frame on everybody to answer one person, and §3.3 counts
    /// what a key frame costs. It is also the only way a sender can tell one
    /// watcher asking twice a second from the room genuinely losing pictures.
    KeyFrameRequested {
        /// Which transmission.
        screen: ScreenId,
        /// Who asked.
        person: PersonId,
    },
    /// How many people are receiving a transmission.
    ///
    /// The `N` of §5.1, and it travels because the ceiling cannot be computed
    /// without it: the server forwards the pictures, so what it has to lift is
    /// `N × ceiling`, and the correction §5.1 makes mandatory divides the
    /// host's measured path by this number. Without it a sharer applies a
    /// `min(...)` with a leg it invented, which is the "measure one leg and
    /// burst the other" that section names as the most expensive defect in it.
    ///
    /// On control rather than in the stream, because it is not about a picture:
    /// it changes when somebody enters or leaves the voice room, not when a frame is
    /// encoded, and a number carried by the pictures would stop arriving
    /// exactly when the transmission stalls.
    ///
    /// Sent to the whole voice room whenever the count moves, and once straight after
    /// [`Self::ScreenShareStarted`] — a transmission that never learns its own
    /// audience would sit on the ceiling for a single watcher while four are
    /// listening.
    ///
    /// It is also the sentence the interface owes the person: §5.1 puts
    /// "720p · 6 pessoas assistindo" on the screen, because "more than four
    /// people" is something one can plan around and a number of kbps is not.
    /// The trigger is still the ceiling, and this is the reason shown beside
    /// it.
    ScreenViewers {
        /// Which transmission.
        tela: ScreenId,
        /// How many are receiving it, the sharer excluded.
        quantos: u32,
    },
    /// What the server measured its own upward path to be, in bits per second.
    ///
    /// The first channel of the ceiling in §5.1 — `caminho de quem HOSPEDA × 60% ÷
    /// N espectadores` — and it is the leg the sharer cannot see: the bytes
    /// leave the host's machine, not the sharer's, and until now the number
    /// standing in for it was the 2000 kbps pipe of `spikes/tela-no-transporte`.
    /// A constant borrowed from a laboratory is exactly the "second measurer
    /// disagreeing with the first" that §3.2 rule 2 refuses.
    ///
    /// Sent on entering the session, and again when the measurement changes
    /// band. Band rather than value, for the reason [`Signal`] already
    /// exists: a number that moves every second would have the encoder chasing
    /// it, and a transmission that renegotiates its ceiling fifty times a
    /// minute is worse than one that is slightly wrong.
    ///
    /// **Zero means "not measured", and never zero bits per second.** Whoever
    /// receives it treats zero as absence — the same contract as the `——` the
    /// rest of the product shows where there is no measurement. An `Option`
    /// would say it better in Rust and would cost a byte on every send of a
    /// field that is present nearly always; the sentinel is written down here
    /// instead, and it is the one thing about this message a reader must not
    /// guess.
    HostUplink {
        /// Bits per second, or zero for "not measured".
        bps: u32,
    },
    /// Somebody is connected to this server, whether or not they are in a voice room.
    ///
    /// # Why this exists at all
    ///
    /// [`Self::PersonJoined`] carries a voice room, because it announces sitting down
    /// in one. There was nothing that announced being *here* — so a person who
    /// connected and stayed out of every room was invisible to everybody else,
    /// and a client's own comment said so: "there is no message on the wire
    /// that says who entered the server and stayed out of the rooms". The
    /// people list showed whoever was seated and called itself the roster.
    ///
    /// Sent once per connected person when a session opens — the whole picture,
    /// like the occupancy sweep beside it — and again to everybody whenever
    /// somebody new arrives.
    ///
    /// Idempotent by construction: a person who is announced twice is one entry,
    /// because whoever receives it keys on [`PersonProfile::id`].
    ///
    /// **At the end of the enum, and this is not stylistic.** Postcard writes a
    /// variant's index and nothing else; a variant inserted in the middle
    /// renumbers every one after it, and two builds of this product would then
    /// disagree about what every later message means.
    PersonPresent {
        /// Who.
        profile: PersonProfile,
        /// Their media source, for the ssrc-to-person table every client keeps.
        ssrc: Ssrc,
    },
    /// Somebody's connection to this server ended.
    ///
    /// The twin of [`Self::PersonPresent`], and the half that hurts to leave
    /// out: without it every client accumulates the names of everyone who has
    /// ever connected and draws them as present. [`Self::PersonLeft`] does not
    /// cover it — that one says a voice room was vacated, and somebody who never sat
    /// down never produces one.
    PersonGone {
        /// Who.
        person: PersonId,
    },

    // ---- o bitrate adaptativo do ADR 0036 ----
    //
    // No fim do enum, e pela razão que [`Self::PersonPresent`] já escreve: o
    // postcard grava o índice da variante e nada mais.
    /// Quanto da voz **desta** conexão não está chegando ao servidor.
    ///
    /// Escrito para uma sessão só, e nunca difundido: a perda de subida de
    /// alguém não é assunto de mais ninguém, e espalhá-la contaria a toda a sala
    /// a qualidade da rede de cada um. O filtro está em `session::translate`,
    /// porque a sala que mede não conhece sessão nenhuma.
    ///
    /// # Por que não o `loss_fraction` de [`Telemetry`]
    ///
    /// Porque aquele não serve para isto, por duas razões que não se corrigem
    /// uma à outra. Ele vem de `stats.path` do quinn, então mede a direção
    /// **servidor→cliente** — encolher o microfone de alguém porque o download
    /// dele está ruim é o oposto do que `specs/03-audio.md` pede. E é
    /// **cumulativo desde o início da conexão**: uma razão monótona que só decai
    /// assintoticamente, o que torna o «sobe de volta gradualmente» da spec
    /// aritmeticamente impossível.
    ///
    /// Este é medido por quem recebe, contando lacunas de `seq` numa janela que
    /// desliza. Lacuna de `seq` é perda e nunca silêncio, porque o DTX não
    /// incrementa a sequência — ver `seele_server::perda_de_subida`.
    ///
    /// **A variante que fez a versão do protocolo subir para 2.** Um cliente v1
    /// não a conhece e não a recebe.
    UplinkLoss {
        /// A fração perdida na janela mais recente, de zero a um.
        fraction: f32,
    },

    // ---- a imagem de perfil, da comp da 0.9.0 ----
    //
    // No fim do enum, pela razão que as variantes acima já escrevem: o postcard
    // grava o índice e nada mais.
    /// A imagem de alguém mudou, ou é apresentada a quem acabou de chegar.
    ///
    /// # Quadro próprio, e por quê
    ///
    /// Pelo terceiro motivo que o [`Self::ServerIconChanged`] escreve, e ele
    /// vale mais aqui: `Session` já leva as salas, os canais, os papéis e as
    /// permissões dentro de [`MAX_FRAME_LEN`], e uma figura dividindo aquele
    /// orçamento faria um servidor grande falhar em admitir alguém por causa de
    /// uma decoração.
    ///
    /// **E a conta é pior do que a do ícone do servidor.** Aquele é um, e
    /// atravessa uma vez por sessão; este é um **por pessoa**. Num quadro só,
    /// vinte pessoas com imagem estourariam o limite sozinhas. Um quadro por
    /// pessoa cabe sempre — 8 KiB contra os 16 KiB de [`MAX_FRAME_LEN`] — e o
    /// custo vira largura de banda em vez de uma sessão que não abre.
    ///
    /// O que isso custa, dito por extenso: quem entra numa sala de vinte
    /// pessoas com imagem recebe 160 KiB antes de ver o roster completo. Como
    /// no ícone do servidor, endereçar a figura pelo hash do conteúdo e deixar
    /// o cliente dizer que já tem aquela é o desenho mais barato — e continua
    /// não pagando um segundo caminho de transferência enquanto o teto for este.
    ///
    /// `None` é «esta pessoa não tem imagem», e é o estado de toda conta que
    /// existe hoje.
    PersonIconChanged {
        /// De quem.
        person: PersonId,
        /// A figura, ou `None` quando não há.
        icon: Option<Vec<u8>>,
    },
    /// Alguém trocou de apelido.
    ///
    /// Difundido a todos. Quem recebe troca o nome **no roster** e em mais lugar
    /// nenhum: o histórico guarda o apelido de quando cada mensagem foi escrita,
    /// e é esse que continua valendo. Ver [`ClientMessage::SetNickname`].
    PersonRenamed {
        /// Quem.
        person: PersonId,
        /// O nome novo.
        nickname: String,
    },
    /// Sirva esta transmissão a este par.
    ///
    /// Quem recebe isto disca para os endereços **e** passa a atender: as duas
    /// tentativas simultâneas são o que abre o NAT dos dois lados, e a primeira
    /// que fecha o aperto de mão vence.
    SirvaTelaPara {
        /// Qual transmissão.
        screen: ScreenId,
        /// Onde o outro par pode ser alcançado.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que o outro par vai apresentar.
        impressao: String,
    },
    /// Assista a esta transmissão por este par, em vez de esperar por mim.
    ///
    /// Simétrica de [`Self::SirvaTelaPara`] de propósito: os dois lados fazem a
    /// mesma coisa com ela — discar e conferir a impressão digital —, e a
    /// assimetria fica só em quem já tem os bytes.
    AssistaTelaPor {
        /// Qual transmissão.
        screen: ScreenId,
        /// Onde o par pode ser alcançado.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que ele vai apresentar.
        impressao: String,
    },

    // ---- os MODs deste servidor, ADR 0045 ----
    //
    // No fim da lista, pela razão que as variantes acima já escrevem.
    /// O que este servidor exige de quem entra, antes de deixar entrar.
    ///
    /// # Onde ela cai no aperto de mão, e por quê
    ///
    /// **Depois da assinatura conferida e antes da [`Self::Session`].** As duas
    /// pontas dessa frase são decisões:
    ///
    /// - **depois da assinatura**, porque a lista de MODs é configuração de
    ///   quem hospeda, e quem varre a internet não tem por que recebê-la só por
    ///   abrir uma conexão;
    /// - **antes da `Session`**, porque a `Session` é o fluxo protegido — é
    ///   dela que saem as salas, os canais, os papéis e as permissões. ADR 0045:
    ///   «quem não aceita, não entra», e não entrar tem de querer dizer não
    ///   receber nada.
    ///
    /// Um servidor sem MOD habilitado **não manda este quadro**, e por isso
    /// troca exatamente os quadros que trocava antes de esta variante existir.
    ModsExigidos {
        /// Os MODs habilitados, por identidade, versão e hash — mais o que a
        /// tela de aceite precisa dizer antes de baixar qualquer byte.
        mods: Vec<crate::mods::ModAnunciado>,
        /// A identidade do conjunto inteiro, em hexadecimal minúsculo.
        ///
        /// É contra este número que um aceite guardado é conferido, e é ele que
        /// muda quando o servidor troca de MOD. Ver
        /// [`crate::mods::identidade_do_conjunto`].
        conjunto: String,
    },
    /// One bounded part of a private MOD response, sent only to the requester.
    ModReply {
        /// Request correlation.
        request: u32,
        /// Zero-based part number.
        part: u32,
        /// Total parts (at most 128).
        total: u32,
        /// UTF-8 JSON fragment.
        payload: String,
    },
    /// **Qual servidor é este**, e não por onde se chegou a ele.
    ///
    /// Plano de isolamento de 18/09, P1. Endereço e impressão digital, juntos,
    /// não distinguem dois servidores lógicos: o endereço muda a cada rota — a
    /// mesma casa responde por um IP de LAN e por um par NAT cuja porta troca a
    /// cada sessão — e `uma_chave_por_maquina` faz bancos diferentes herdarem a
    /// mesma chave TLS do legado, de propósito, para que quem já hospedava não
    /// veja o alarme de chave trocada.
    ///
    /// # Por que uma variante, e não um campo da [`Self::Session`]
    ///
    /// Foi escrita como campo primeiro, e estava errado. O postcard não é
    /// autodescritivo: um campo novo numa variante existente faz um par da
    /// versão anterior ler o campo como o começo do próximo e desalinhar o
    /// quadro inteiro. A janela de compatibilidade continuaria dizendo que
    /// aceita N−1 e estaria mentindo — ela teria de cair para zero, e toda
    /// máquina do mundo precisaria atualizar no mesmo dia.
    ///
    /// Variante nova é o caminho que este vocabulário já usa para crescer sem
    /// quebrar: quem não a conhece não a recebe, e quem decide não mandá-la é a
    /// sessão do servidor.
    ///
    /// # O que ela não é
    ///
    /// **Não é segredo e não prova nada sozinha.** Quem quiser repeti-la pode;
    /// o que prova continua sendo a chave TLS, conferida pelo pin do ADR 0017.
    /// Esta responde a outra pergunta — «é o mesmo de antes?» — para quem já
    /// sabe que a chave confere.
    Instancia {
        /// Trinta e dois hexadecimais, nascidos no primeiro arranque daquele
        /// servidor e gravados no banco dele.
        identidade: String,
    },

    /// Um fluxo de volume de MOD não foi aceito, e por quê — ADR 0048.
    ///
    /// # Por que ela volta pelo controle
    ///
    /// Pela mesma razão que a recusa de anexo: o fluxo é unidirecional, e
    /// quem envia não tem por onde ouvir dentro dele. Cortar o fluxo diria
    /// «não», e não diria **qual** não — e as quatro razões pedem quatro
    /// próximos passos diferentes de quem está esperando a imagem subir.
    ///
    /// O token vai junto porque uma janela pode ter mais de um fluxo no ar, e
    /// uma recusa sem nome é uma recusa que a tela não sabe em qual barra de
    /// progresso pôr.
    VolumeRecusado {
        /// A autorização que este fluxo tentou usar.
        token: String,
        /// Por quê, de uma lista fechada.
        motivo: crate::volume::VolumeRefusal,
    },
    /// **Esta** mensagem não foi gravada, e por quê.
    ///
    /// A v8, e ela é a metade que faltava do envio de texto. A confirmação já
    /// existia — o `MessageReceived` volta com o `client_message_id` de quem
    /// escreveu — e a recusa não tinha como voltar identificada: um
    /// `Alert`/`PermissionDenied` não diz de qual mensagem fala, e uma falha de
    /// gravação não dizia nada a ninguém.
    ///
    /// Vai só para quem mandou. É por isso que ela não carrega autor: quem a
    /// recebe é o autor.
    MessageRejected {
        /// O canal a que a mensagem se destinava.
        channel: ChannelId,
        /// A chave que quem escreveu escolheu, e por onde a casca a encontra.
        client_message_id: ClientMessageId,
        /// Por quê, de uma lista fechada.
        reason: MessageRefusal,
    },

    // ---- a sala pessoal, desde o Servidor 1.0 ----
    //
    // No fim, como toda variante nova (ADR 0058). O 9 ainda não saiu para
    // ninguém, então elas entram no mesmo número, sem portão.
    /// A ligação está tocando do outro lado, e a conexão fica segurada até
    /// quem recebe decidir ou o prazo vencer.
    ///
    /// Spec de 23/09/2026, «O aperto de mão em três fases»: depois do
    /// `Challenge` e do `Response`, o servidor da sala manda isto e espera a
    /// decisão da campainha sem segurar a trava do banco. Quem liga espera
    /// `prazo_s` mais uma folga antes de desistir, e mostra CHAMANDO.
    Tocando {
        /// Quantos segundos o toque dura. 45 na 1.0.
        prazo_s: u16,
    },

    // ---- o FORA DO AR, desde o Servidor 1.0 (D-fio-4) ----
    /// Uma parte da lista de membros deste servidor, no começo da sessão.
    ///
    /// A lista vai em partes de até [`MAX_MEMBROS_POR_PARTE`], e `fim` diz que
    /// esta é a última: só então quem recebe sabe que a lista está inteira, e
    /// que um membro que não veio não é membro. Todo mundo recebe; a sala
    /// pessoal não manda (ela não tem membros, só quem ligou).
    Membros {
        /// Os membros desta parte.
        membros: Vec<Membro>,
        /// Se esta é a última parte.
        fim: bool,
    },
    /// Alguém passou a ser membro: a primeira vez que uma conta nova entrou.
    MembroNovo {
        /// Quem.
        membro: Membro,
    },
    /// Alguém deixou de ser membro, por banimento.
    ///
    /// O renomear não tem mensagem própria: é o [`ServerMessage::PersonRenamed`]
    /// de sempre, e quem recebe o aplica também à lista de membros.
    MembroBanido {
        /// Quem.
        person: PersonId,
    },

    // ---- o celular, desde o Servidor 1.0 (ADR 0057) ----
    /// Os certificados curtos do `h3`, para o navegador guardar por `fp`.
    ///
    /// Uma vez, logo depois do `Session`, **nos dois transportes**: um membro
    /// do desktop que monta links para o celular também precisa dos hashes, e
    /// o nativo que não os usa os ignora. Em ordem crescente de `nao_antes`.
    /// Os DERs não viajam aqui: o navegador só precisa dos da janela vigente,
    /// e eles chegam por outra mensagem (pedido da F4, item 17).
    HashesDoNavegador {
        /// As janelas, da mais antiga para a mais nova.
        janelas: Vec<JanelaDoNavegador>,
    },

    // ---- a API 6 de MODs, desde o Servidor 1.0 (rascunho da F3, §14) ----
    /// Um aviso da metade de servidor de um MOD às janelas do mesmo MOD
    /// (`mundo.avisar`), no lugar de as janelas consultarem em laço.
    ///
    /// Sai só para quem pode ler `canal`, ou para todo mundo com `None`. Quem
    /// filtra, e quem aplica o limite da API (1 KiB e 4 por segundo, a medir na
    /// M3), é o servidor; o teto do fio é [`MAX_CARGA_DE_MOD`].
    ModAviso {
        /// O MOD que avisa, e cujas janelas recebem.
        mod_id: String,
        /// O canal do aviso; `None` é o servidor inteiro.
        canal: Option<ChannelId>,
        /// O que o MOD mandou, como texto.
        carga: String,
    },
    /// O tema do servidor mudou, ou é este desde o começo.
    ///
    /// **Sai sempre, logo depois do `Session`**, inclusive com `None` quando
    /// não há tema, e de novo a cada troca. Assim quem recebe sabe quando o
    /// estado do tema é conhecido, e a casca o aplica antes de desenhar a
    /// sessão. `None` tira o tema.
    TemaMudou {
        /// O tema de agora, ou nenhum.
        tema: Option<TemaDoServidor>,
    },

    // ---- cargos e permissões, SEELE 0.17 (ADR 0064) ----
    /// Os cargos deste servidor, as atribuições, o proprietário e as
    /// permissões de MOD declaradas.
    ///
    /// Vai logo depois do `Session`, em resposta ao `PedirCargos` e a todos a
    /// cada mudança de cargo.
    QuadroDeCargos(crate::cargos::QuadroDeCargos),
    /// O que **esta** pessoa pode agora.
    ///
    /// Vai logo depois do `Session` e de novo a cada mudança que a afete — é o
    /// que faz uma revogação aparecer na tela sem reconectar. Conveniência: o
    /// servidor confere de novo em toda ação.
    SuasPermissoes(crate::cargos::SuasPermissoes),
    /// Um verbo de cargo foi recusado, e por quê.
    CargoRecusado {
        /// O motivo.
        motivo: crate::cargos::RecusaDeCargo,
    },
    /// Base completa e tag atribuída pelo servidor; somente protocolo 11.
    IdentidadeApresentada {
        /// Identidade estável, nunca o apelido.
        pessoa: PersonId,
        /// Até 32 bytes, sem abreviação.
        base: String,
        /// Quatro caracteres ASCII base36 maiúsculos.
        tag: String,
    },

    // ---- as plataformas antes da entrada e o túnel de jogo, protocolo 12 ----
    /// As plataformas efetivas de **todos** os MODs do anúncio, pela ordem dele.
    ///
    /// Mensagem à parte porque campo novo em [`crate::mods::ModAnunciado`] é
    /// proibido (ADR 0058); a parte 1 da API 8 parou nesse limite (commit
    /// `cf9ac7b6`). Cada item leva a lista efetiva, nunca vazia.
    PlataformasDosMods {
        /// Um item por MOD do anúncio.
        mods: Vec<crate::mods::PlataformasDoMod>,
    },
    /// O servidor aceitou o túnel que a máquina quis servir.
    TunelConcedido {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// O que o túnel carrega.
        protocolo: crate::tunel::ProtocoloDeTunel,
        /// A porta do jogo, na máquina.
        porta: u16,
    },
    /// O pedido de túnel foi recusado, e por quê.
    TunelRecusado {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// O motivo, enumerado.
        motivo: crate::tunel::RecusaDeTunel,
    },
    /// Sirva este túnel a esta pessoa, por ligação direta.
    ///
    /// A irmã de [`Self::SirvaTelaPara`] para o túnel: quem recebe disca e
    /// atende ao mesmo tempo, e confere a impressão digital.
    SirvaTunelPara {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// Quem vai jogar.
        quem: PersonId,
        /// Onde quem joga pode ser alcançado.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que quem joga vai apresentar.
        impressao: String,
    },
    /// Alcance este túnel por esta máquina, sem passar pelo anfitrião.
    ///
    /// A irmã de [`Self::AssistaTelaPor`].
    AlcanceTunelPor {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// Quem serve: a pessoa da máquina, para a casca dizer «ligação direta
        /// com <apelido>». A mensagem nasceu no protocolo 12 desta branch e
        /// nunca foi publicada, então o campo cabe (ADR 0058 não a alcança).
        quem: PersonId,
        /// Onde a máquina pode ser alcançada.
        enderecos: Vec<std::net::SocketAddr>,
        /// A impressão digital que ela vai apresentar.
        impressao: String,
    },
    /// O túnel acabou, e por quê. Sai para quem servia e para quem jogava.
    TunelEncerrado {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// O motivo, enumerado.
        motivo: crate::tunel::MotivoDoFimDoTunel,
    },
    /// Esta pessoa deixou de poder alcançar o túnel: tire-a da lista de quem
    /// pode e corte o que ela tem aberto.
    ///
    /// Sai só para a **máquina** que serve. `TunelEncerrado` conta a quem
    /// jogava; sem esta, a máquina só sabia do túnel inteiro acabar, e quem
    /// perdeu a ação `entrar-no-jogo` (ou saiu) seguia com a ligação direta
    /// aberta e com o direito de abrir canais novos nela, porque o servidor,
    /// que confere cada canal da estrela, não vê o que passa pelo direto.
    /// Nasceu no 12 desta branch, que nunca foi publicado.
    TunelRetirado {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O nome do túnel.
        nome: String,
        /// Quem perdeu o direito.
        quem: PersonId,
    },
    /// O servidor pede a quem opera uma máquina que a rode, mostrando a oferta
    /// inteira (protocolo 12, API 8 parte 3).
    ///
    /// `hash` é o do pacote ligado do MOD: o aceite fica amarrado a ele pelo
    /// resumo, e um pacote trocado depois pede um aceite novo.
    PedidoDeMaquina {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O hash do pacote ligado, em hex.
        hash: String,
        /// O servidor de jogo.
        servidor: String,
        /// Quem pediu.
        pedido_por: PersonId,
        /// Tudo o que a pessoa vê antes de aceitar.
        // Na caixa porque a oferta tem centenas de bytes e esta mensagem é
        // rara: por valor, ela inflaria toda `ServerMessage` (e todo evento
        // que carrega uma). O postcard codifica `Box<T>` igual a `T`, então o
        // fio não muda.
        oferta: Box<crate::maquina::OfertaDeMaquina>,
        /// Em que papel a pessoa é chamada: a principal ou a reserva (API 8
        /// parte 7). A tela diz, e o resumo amarra. Nasceu no 12 desta branch,
        /// que nunca foi publicado, e entra no fim, como o `quem` do
        /// `AlcanceTunelPor` (ADR 0058 não a alcança).
        papel: crate::maquina::PapelDaMaquina,
    },
    /// Um aviso da metade de servidor do MOD à máquina. O mesmo teto do
    /// [`Self::ModAviso`].
    AvisoParaMaquina {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O que o MOD mandou, como texto.
        carga: String,
    },
    /// O servidor dispensa a máquina, e por quê.
    MaquinaDispensada {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// O motivo, enumerado.
        motivo: crate::maquina::MotivoDaDispensa,
    },

    /// Os perfis do servidor, em partes, logo depois do `Session`
    /// (protocolo 12). No padrão de `Membros`: `ultima` fecha a lista, e uma
    /// parte tem no máximo `perfil::MAX_PERFIS_POR_PARTE` perfis.
    Perfis {
        /// Uma parte da lista.
        parte: Vec<crate::perfil::PerfilPublico>,
        /// Esta é a última parte.
        ultima: bool,
    },
    /// Um perfil mudou; difundido a todos depois do commit (protocolo 12).
    PerfilMudou(crate::perfil::PerfilPublico),
    /// Um pedido de perfil foi recusado; só para quem pediu (protocolo 12).
    PerfilRecusado {
        /// O motivo.
        motivo: crate::perfil::RecusaDePerfil,
        /// Os campos, quando o motivo é `Campos`; vazio nos outros.
        campos: Vec<crate::perfil::ErroDeCampo>,
    },
    /// Só para a própria pessoa: a migração do perfil dela deixou imagens para
    /// trás, e ela precisa escolher de novo (protocolo 12).
    PendenciaDoPerfil {
        /// As imagens que não puderam ser trazidas.
        faltou: Vec<crate::perfil::LadoDoPerfil>,
    },

    /// Os banimentos que valem agora, só para quem pediu
    /// ([`ClientMessage::ListBans`] ou [`ClientMessage::UnbanPerson`]) e pode
    /// banir (protocolo 13). No padrão de `Membros` e `Perfis`: partes de até
    /// [`MAX_BANIDOS_POR_PARTE`], e `ultima` fecha a lista. Um banimento que
    /// já expirou não aparece.
    Banidos {
        /// Uma parte da lista.
        banidos: Vec<Banido>,
        /// Esta é a última parte.
        ultima: bool,
    },

    /// **Uma transmissão a que esta sessão assiste desce por RTP** (protocolo
    /// 13, ADR 0067), na faixa dita, e esta é a abertura dela: os mesmos onze
    /// bytes que abrem o canal `u`.
    ///
    /// Vem antes do primeiro quadro da faixa, que é sempre um quadro-chave, e
    /// de novo a cada geração de quem transmite. A faixa é desta transmissão
    /// até ela acabar ([`Self::ScreenShareStopped`]), até esta sessão deixar
    /// de assistir, ou até outro `TelaPorMidia` dar a faixa a outra.
    TelaPorMidia {
        /// A faixa da mídia da conexão.
        faixa: u8,
        /// A abertura, como iria no canal.
        abertura: [u8; crate::screen::SCREEN_HEADER_LEN],
    },

    /// **A cópia que descia por uma faixa acabou** (protocolo 13, ADR 0067).
    ///
    /// No canal `u` isto é o fim do fluxo, e quem assiste lê a diferença
    /// entre o fim limpo (`finish`) e a cópia que se perdeu (`reset`). A mídia
    /// não tem fluxo para fechar, então o fim vem dito. `limpo` é essa mesma
    /// diferença: `true` quando a transmissão acabou, `false` quando esta
    /// sessão deixou de recebê-la (parou de assistir, saiu da sala, ou o
    /// servidor cortou a cópia).
    FimDaTelaPorMidia {
        /// A faixa que ficou livre.
        faixa: u8,
        /// A transmissão acabou, e não só a cópia desta sessão.
        limpo: bool,
    },

    /// **Por qual ponte uma pessoa presente entrou** (protocolo 14, ADR 0074):
    /// a marca «entrou pela ponte de Maria» da lista de pessoas.
    ///
    /// Vai logo atrás do [`Self::PersonPresent`] de quem entrou pela ponte, na
    /// fotografia do começo da sessão e na chegada, e de novo com `None`
    /// quando a mesma pessoa volta por outro caminho. Quem recebe esquece a
    /// marca no [`Self::PersonGone`]. Uma pessoa sem marca entrou por um
    /// caminho que não é ponte de amigo, e a mensagem não sai.
    PelaPonte {
        /// Quem.
        pessoa: PersonId,
        /// O nome do amigo que repassa, como quem entrou o disse; `None` tira
        /// a marca.
        ponte: Option<String>,
    },

    /// A resposta da Cloudflare ao [`ClientMessage::NuvemAbrir`] (protocolo
    /// 15): a sessão deste membro na nuvem está aberta.
    NuvemAberta {
        /// A resposta SDP.
        resposta: String,
    },
    /// A resposta da Cloudflare ao [`ClientMessage::NuvemPublicar`]: as faixas
    /// estão publicadas.
    NuvemPublicada {
        /// A resposta SDP.
        resposta: String,
        /// O remetente de cada faixa publicada, novo a cada publicação (ver
        /// [`crate::nuvem::RemetenteDaFaixa`]), até
        /// [`crate::nuvem::MAX_FAIXAS_POR_MENSAGEM`].
        remetentes: Vec<crate::nuvem::RemetenteDaFaixa>,
    },
    /// **Assine estas faixas**: quem hospeda pediu à Cloudflare as faixas de
    /// outras pessoas para a sessão deste membro (`tracks/new`, `location:
    /// "remote"`), e esta é a oferta da renegociação. A resposta volta em
    /// [`ClientMessage::NuvemResposta`].
    NuvemAssinar {
        /// A oferta SDP da renegociação.
        oferta: String,
        /// De quem é e o que leva cada `mid` novo, até
        /// [`crate::nuvem::MAX_FAIXAS_POR_MENSAGEM`]: é o que diz a quem
        /// recebe que remetente decifrar e para onde mandar.
        faixas: Vec<crate::nuvem::FaixaAssinada>,
    },
    /// Estas faixas da sessão deste membro foram fechadas na nuvem: a pessoa
    /// parou de transmitir, saiu do canal, foi silenciada por cargo ou
    /// expulsa.
    NuvemFechou {
        /// Os `mid`s fechados, até [`crate::nuvem::MAX_FAIXAS_POR_MENSAGEM`].
        mids: Vec<String>,
    },
    /// **A chave do grupo de uma época** (protocolo 15). Vai pelo canal de
    /// controle, que é DTLS com quem hospeda, ao entrar e a cada troca: quando
    /// alguém sai ou é expulso, e a cada hora. Quem entra recebe a atual e
    /// nunca as antigas. Ver [`crate::cifra_de_midia`].
    ChaveDoGrupo {
        /// A época.
        epoca: u32,
        /// A chave AES-256. O `Debug` a esconde.
        chave: crate::cifra_de_midia::BytesDaChave,
    },
    /// **A voz e a tela deste servidor saem pela nuvem**: abra a segunda
    /// conexão ([`ClientMessage::NuvemAbrir`]). Só para quem mandou
    /// [`ClientMessage::NuvemPossivel`].
    NuvemLigada,
    /// **A nuvem saiu**: a voz e a tela voltam ao caminho de hoje, por quem
    /// hospeda. Feche a segunda conexão.
    NuvemDesligada {
        /// Por quê.
        motivo: crate::nuvem::MotivoDaNuvem,
    },
    /// **A vez é sua** (N11): a resposta a [`ClientMessage::NuvemQueroPublicar`].
    /// Só agora o membro cria a oferta e manda [`ClientMessage::NuvemPublicar`];
    /// até a [`Self::NuvemPublicada`] (ou o prazo da vez), quem hospeda não
    /// lhe manda [`Self::NuvemAssinar`]. Um `NuvemPublicar` sem vez é
    /// recusado.
    NuvemSuaVez,

    // ---- o servidor cego (protocolo 16, ADR 0076) ----
    /// **Este servidor é cego**: logo depois da `Session`, só num servidor
    /// cego. O app não manda texto nem anexo em claro a ele.
    CegoEstado {
        /// O id do grupo, preso a todo envelope e a toda mensagem.
        grupo: crate::cego::Grupo,
        /// A época atual; 0 enquanto o dono não criou a primeira.
        epoca: u32,
    },
    /// **As suas chaves**, seladas para você: na entrada (em partes, se
    /// forem muitas) e quando chegam novas.
    CegoChaves {
        /// Até [`crate::cego::MAX_ENVELOPES_POR_MENSAGEM`].
        envelopes: Vec<crate::cego::EnvelopeDaChave>,
    },
    /// **Crie a época `epoca`** para estes membros
    /// ([`ClientMessage::CegoNovaEpoca`]): a primeira, ao dono, ou um giro
    /// (alguém saiu), a todo membro conectado com a época atual.
    CegoGire {
        /// A época a criar.
        epoca: u32,
        /// Para quem selar, até [`crate::cego::MAX_MEMBROS_POR_MENSAGEM`]; os
        /// que não couberem chegam depois em [`Self::CegoFaltaChave`].
        membros: Vec<crate::cego::ChaveDeMembro>,
    },
    /// **Este membro não tem estas épocas**: entregue as que você tiver
    /// ([`ClientMessage::CegoEntregar`]).
    CegoFaltaChave {
        /// Quem.
        membro: crate::cego::ChaveDeMembro,
        /// Que épocas, até [`crate::cego::MAX_EPOCAS_POR_PEDIDO`].
        epocas: Vec<u32>,
    },
    /// **A chave que veio no seu convite**: abra com o segredo do link.
    CegoEnvelopeDoConvite {
        /// O envelope (`cego::abrir_convite`).
        envelope: Vec<u8>,
    },
    /// O convite com a chave foi criado: este é o token (o `convite=`).
    CegoConviteCriado {
        /// O token de uso único.
        token: String,
    },
    /// Um remetente de mídia, que nunca se repete neste servidor.
    CegoRemetente {
        /// O remetente.
        remetente: u32,
    },
    /// Um pedido cego recusado.
    CegoRecusado {
        /// Por quê.
        motivo: crate::cego::RecusaCega,
    },
    // ---- 86: reservado: importador do Discord, adiado — ADR 0077 ----
    //
    // `ImportacaoRespondida` saiu da 2.0 com os quatro verbos do cliente
    // (74–77). Desde o 17 esta variante guarda o ordinal para a `CegoLista`
    // entrar em 87, e não é mensagem válida (recusada pelo `validate`, como
    // as quatro do cliente).
    /// Reservado ao importador (ordinal 86). Nunca vai ao fio.
    #[doc(hidden)]
    ReservadoAoImportador86,

    // ---- a lista de quem tem a chave (protocolo 17, ADR 0076) ----
    /// **Quem tem a chave** (ordinal 87): as linhas da lista, um envelope
    /// guardado e o registro assinado de quem o selou. Inteira logo depois do
    /// [`Self::CegoEstado`] (em partes, a primeira com `de_novo`), e linha a
    /// linha quando um envelope ou um registro chega. Só a quem negociou 17
    /// ou acima; quem a recebe sabe que este servidor guarda a lista.
    CegoLista {
        /// Até [`crate::quem_tem_a_chave::MAX_REGISTROS_POR_MENSAGEM`].
        entradas: Vec<crate::quem_tem_a_chave::EntradaDaLista>,
        /// Esqueça a lista que você tem: esta é a primeira parte da inteira.
        de_novo: bool,
        /// A resposta ao seu [`ClientMessage::CegoRegistrar`]: as linhas dos
        /// registros que você mandou, como ficaram guardadas.
        resposta: bool,
    },

    // ---- o banner do servidor (protocolo 18, SEELE 2.0.2) ----
    /// **O banner do servidor** (ordinal 88): a **referência** da imagem — o
    /// SHA-256, o tipo e o tamanho, como a foto e a capa de um
    /// [`crate::perfil::PerfilPublico`] —, e nunca os bytes. Quem quer a imagem
    /// a pede pelo fluxo de imagem (`volume::PedidoDeImagem::LerDoBanner`) e a
    /// guarda pelo hash, para sempre.
    ///
    /// Logo depois do aperto de mão quando o servidor tem um (como o
    /// [`Self::ServerIconChanged`]), e a todos quando ele muda ou é tirado
    /// (`None`). Só a quem negociou 18 ou acima.
    ///
    /// Por que a referência e não os bytes, como o ícone: uma faixa larga e
    /// caprichada (até 10 MiB, animada se for GIF) não cabe num quadro de
    /// controle de 16 KiB, e o caminho da capa já resolve o resto — o teto, o
    /// tipo pelos bytes, o balde de bytes por pessoa e o cache pelo hash.
    ServerBannerChanged {
        /// A imagem, ou `None` quando o servidor não tem nenhuma.
        banner: Option<crate::perfil::ImagemDoPerfil>,
    },

    // ---- o uso justo de tráfego (protocolo 18, SEELE 2.0.2) ----
    /// **O teto da tela deste servidor** (ordinal 89): até onde uma
    /// transmissão de tela pode ir, e até quando.
    ///
    /// Existe para o uso justo dos servidores na VPS do SEELE (desenho de
    /// hospedagem, nomes e Premium): um servidor que passou da franquia de
    /// tráfego do mês transmite a tela em 720p a 30 quadros
    /// ([`crate::degraus::TETO_DO_USO_JUSTO`]) até o mês virar. Nada é
    /// cortado: voz e texto seguem iguais, e a tela continua, mais baixa.
    ///
    /// **`altura == 0` quer dizer livre**, e aí `quadros` e `ate` também são
    /// zero: é o que o servidor manda quando o teto sai. Com teto, `ate` é o
    /// instante (segundos UNIX) em que ele sai, o 1º dia do mês seguinte à
    /// 00:00 UTC, que a casca escreve como «até dia 1».
    ///
    /// Quem transmite respeita o teto na escolha (§5 do desenho da tela) e
    /// lê a frase ao lado do botão; o servidor só vê a altura no cabeçalho da
    /// abertura (`screen::ScreenHeader`) e corta a que passa dela, com
    /// [`AlertReason::ScreenShareOverHostUplink`] (o que um par 17, que não
    /// recebe esta mensagem, também entende). A cadência ele não vê: o quadro
    /// é cego.
    ///
    /// Logo depois do aperto de mão quando há teto, e a todos quando ele
    /// muda. Só a quem negociou 18 ou acima. Os números vêm em campos, e não
    /// numa frase: a casca escreve a sentença (ADR 0012).
    TetoDaTela {
        /// A altura máxima, em pixels, ou 0 para livre.
        altura: u16,
        /// Os quadros por segundo no máximo, ou 0 para livre.
        quadros: u8,
        /// Quando o teto sai, em segundos UNIX, ou 0 para livre.
        ate: u64,
    },

    // ---- o selo do perfil (protocolo 18, SEELE 2.0.2) ----
    /// **O selo do perfil de um membro** (ordinal 90): o que ele publicou com
    /// [`ClientMessage::PublicarSelo`], como veio, ou `None` quando ele o
    /// tirou.
    ///
    /// Logo depois do aperto de mão, um por membro que tem selo guardado, e a
    /// todos quando um muda. Quem recebe confere **no próprio app** a
    /// assinatura do serviço oficial e a validade
    /// ([`crate::selo_do_perfil::SeloDoPerfil::conferir`]) e, quando conhece a
    /// chave da pessoa, que o selo é dela; qualquer falha é um perfil sem
    /// selo, em silêncio. Só a quem negociou 18 ou acima.
    SeloDoMembro {
        /// De quem é.
        pessoa: PersonId,
        /// O transporte do selo, ou `None`.
        selo: Option<String>,
    },

    // ---- o ícone animado do servidor (protocolo 18, SEELE 2.0.2) ----
    /// **A imagem inteira do ícone do servidor** (ordinal 91): a referência —
    /// o SHA-256, o tipo e o tamanho —, como o [`Self::ServerBannerChanged`], e
    /// nunca os bytes. É o ícone **animado** (um GIF que se mexe), que não
    /// cabe no [`Self::ServerIconChanged`]: aquele é PNG de até
    /// [`MAX_SERVER_ICON_LEN`] (pedido do dono de 04/12, «GIF se mexe em todo
    /// lugar»).
    ///
    /// **O PNG continua sendo o ícone.** Esta imagem é a versão animada
    /// *daquele* PNG: o envio (`volume::PedidoDeImagem::EnviarAoIcone`) diz o
    /// SHA-256 do PNG que ela acompanha, e o servidor só a anuncia enquanto o
    /// PNG guardado for esse. Um `SetServerIcon` com outro PNG (de um app 17,
    /// que não conhece esta mensagem) ou sem PNG a cala sozinho, com um `None`
    /// aqui; e a ordem entre o controle e o fluxo de imagem não importa,
    /// porque o servidor anuncia quando as duas metades se encontram.
    ///
    /// Logo depois do aperto de mão quando há uma, e a todos quando ela muda
    /// ou sai (`None`). Só a quem negociou 18 ou acima. Quem recebe a pede
    /// pelo fluxo (`volume::PedidoDeImagem::LerDoIcone`) e a guarda pelo hash.
    ServerIconImageChanged {
        /// A imagem, ou `None` quando o ícone não tem versão animada.
        icone: Option<crate::perfil::ImagemDoPerfil>,
    },

    // ---- o dono muda os MODs à distância (protocolo 19, SEELE 2.0.5) ----
    /// **O conjunto pedido pelo dono passou a valer** (ordinal 92), só a quem
    /// pediu, com a identidade dele. Logo depois a sessão cai com
    /// [`DisconnectReason::ModsMudaram`], como a de todo mundo, e o app do dono
    /// volta sozinho com o sim gravado para esta identidade.
    ///
    /// Só a quem negociou 19 ou acima.
    ConjuntoDeModsDefinido {
        /// A identidade do conjunto que vale agora.
        identidade: String,
    },
    /// **O conjunto pedido não mudou nada** (ordinal 93), só a quem pediu, e
    /// por quê. `mod_id` diz qual MOD, quando a recusa é de um; `atual` é a
    /// identidade do conjunto de agora, na recusa
    /// [`crate::conjunto_de_mods::RecusaDoConjunto::ConjuntoMudou`].
    ///
    /// Só a quem negociou 19 ou acima.
    ConjuntoDeModsRecusado {
        /// Por quê.
        motivo: crate::conjunto_de_mods::RecusaDoConjunto,
        /// O MOD da recusa, ou vazio.
        mod_id: String,
        /// A identidade de agora, ou vazia.
        atual: String,
    },

    // ---- um lugar na chamada (protocolo 20, SEELE 2.0.6) ----
    /// **A chamada desta conta está noutro aparelho** (ordinal 94), só às
    /// conexões da mesma chave que **não** estão nela.
    ///
    /// A conta pode estar no servidor por vários aparelhos ao mesmo tempo, e
    /// para os outros ela é uma pessoa só; na voz, na câmera e na tela ela
    /// está num aparelho só, como no Discord. Este quadro diz a cada um dos
    /// outros onde a chamada da conta está agora, para que entrar por ele
    /// pergunte antes («Entrar aqui tira o outro da chamada.»):
    ///
    /// - no começo da sessão, quando a conta já está numa sala por outra
    ///   conexão;
    /// - quando a chamada muda de aparelho ou de sala;
    /// - com `voice_room: None` quando a conta saiu da chamada de vez.
    ///
    /// `tirou_esta` é `true` só para a conexão que estava na chamada e acabou
    /// de ser tirada dela porque a mesma conta entrou por outro aparelho: o
    /// servidor já a tirou da sala (ela continua no servidor), e o cliente
    /// deixa a sala sem refazê-la numa reconexão e diz «Você entrou na
    /// chamada em outro aparelho.».
    ///
    /// Só a quem negociou 20 ou acima. Um par 19 tirado da chamada recebe um
    /// `Alert` `OperatorNotice` com a frase, e nada quando é só informado.
    ChamadaNoutroAparelho {
        /// A sala em que a conta está pela outra conexão, ou `None` se ela já
        /// não está em sala nenhuma.
        voice_room: Option<VoiceRoomId>,
        /// Como chamar o outro aparelho («app no Mac», «navegador»), como o
        /// servidor o deduz do que ele disse no `Hello`. Vazio quando não se
        /// sabe. Até [`MAX_NOME_DO_APARELHO_LEN`] bytes.
        aparelho: String,
        /// Esta conexão estava na chamada e foi tirada dela agora.
        tirou_esta: bool,
    },

    // ---- a aparência pública (protocolo 20, ADR 0080) ----
    /// **A aparência pública do servidor** (ordinal 95), resposta ao
    /// [`ClientMessage::PedirAparencia`], antes de qualquer sessão. `None`
    /// quando o dono a escondeu. Ver [`crate::aparencia_publica`].
    AparenciaPublica {
        /// O que o servidor mostra de si, ou `None`.
        aparencia: Option<crate::aparencia_publica::AparenciaPublica>,
    },
    /// **Se a aparência deste servidor é pública** (ordinal 96), a quem
    /// administra: logo depois do `Session` e a cada mudança.
    ///
    /// Só a quem negociou 20 ou acima.
    AparenciaPublicaDefinida {
        /// `true`: o servidor responde a aparência a quem ainda não entrou.
        publica: bool,
    },
}

/// O teto do nome do aparelho em [`ServerMessage::ChamadaNoutroAparelho`].
pub const MAX_NOME_DO_APARELHO_LEN: usize = 64;

/// Serialises a message into a frame, version byte first.
///
/// `specs/02-protocolo.md`: "The first byte of every control frame is the
/// protocol version."
///
/// # Errors
///
/// Returns [`ControlError::FieldTooLong`] if a field exceeds its limit, or
/// [`ControlError::TooLong`] if the whole frame does.
pub fn encode<T: Serialize + Validate>(message: &T) -> Result<Vec<u8>, ControlError> {
    encode_em(PROTOCOL_VERSION, message)
}

/// Como [`encode`], com o carimbo escolhido por quem manda.
///
/// Depois do `Hello`, os dois lados carimbam com o número negociado (adendo de
/// 08/10/2026, §4): é isso que deixa uma 1.x mais nova legível para uma 1.0,
/// que só lê o 9. Na 1.0, a faixa é `[9, 9]` e esta função dá o mesmo quadro
/// que [`encode`].
///
/// # Errors
///
/// Os mesmos de [`encode`].
pub fn encode_em<T: Serialize + Validate>(
    versao: u8,
    message: &T,
) -> Result<Vec<u8>, ControlError> {
    message.validate()?;
    let rebaixada = message.para_a_versao(versao);
    let message = rebaixada.as_ref().unwrap_or(message);
    let mut frame = Vec::with_capacity(64);
    frame.push(versao);
    frame = postcard::to_extend(message, frame).map_err(|_| ControlError::Malformed)?;
    if frame.len() > MAX_FRAME_LEN {
        return Err(ControlError::TooLong { len: frame.len() });
    }
    Ok(frame)
}

/// O ordinal de [`ServerMessage::Disconnecting`]. **Congelado** pelo ADR 0058:
/// é por ele que toda build, desde a 0.11, lê uma recusa.
pub const ORDINAL_DISCONNECTING: u8 = 11;

/// O ordinal de [`DisconnectReason::Incompatible`]. **Congelado** pelo ADR 0058.
pub const ORDINAL_INCOMPATIBLE: u8 = 0;

/// O quadro que recusa um par por versão: `Disconnecting { Incompatible }`,
/// carimbado para que ele o leia.
///
/// - **Um par de antes da 1.0** (carimbo abaixo de 9) só lê o próprio número e
///   o anterior, então recebe o carimbo dele. A 0.15.1 lê `[8, 11, 0]` como
///   «versão incompatível», e não como «não foi possível alcançar».
/// - **Um par da linha 1 em diante** recebe o número de quem recusa. A linha
///   de quem recusa viaja no byte 0: o par a lê em
///   [`ControlError::UnsupportedVersion`] e em [`crate::version::linha_de`].
///
/// O carimbo do par é o byte 0 do primeiro quadro dele, lido antes do
/// `decode` — que o recusaria justamente por estar fora da faixa.
#[must_use]
pub const fn recusa_por_versao(carimbo_do_par: u8) -> [u8; 3] {
    [
        carimbo_da_recusa(carimbo_do_par),
        ORDINAL_DISCONNECTING,
        ORDINAL_INCOMPATIBLE,
    ]
}

/// O carimbo com que [`recusa_por_versao`] sai: o do par, se ele é de antes da
/// 1.0; o desta build, da linha 1 em diante.
///
/// Separado para quem escreve a recusa pelo `encode` de sempre — o servidor,
/// que manda todo `Disconnecting` pelo mesmo caminho — usar a mesma regra, e
/// não uma cópia dela.
#[must_use]
pub const fn carimbo_da_recusa(carimbo_do_par: u8) -> u8 {
    if carimbo_do_par < crate::version::PRIMEIRO_DA_LINHA_UM {
        carimbo_do_par
    } else if carimbo_do_par < crate::version::VERSAO_MINIMA {
        crate::version::VERSAO_MINIMA
    } else if carimbo_do_par < PROTOCOL_VERSION {
        carimbo_do_par
    } else {
        PROTOCOL_VERSION
    }
}

/// Parses a frame back into a message.
///
/// Rejects before allocating, per `specs/08-seguranca.md`, and never panics
/// whatever the bytes are — this is the surface named for fuzzing.
///
/// # Errors
///
/// Returns [`ControlError`] for every malformed or oversized case.
pub fn decode<T: for<'de> Deserialize<'de> + Validate>(frame: &[u8]) -> Result<T, ControlError> {
    if frame.len() > MAX_FRAME_LEN {
        return Err(ControlError::TooLong { len: frame.len() });
    }
    let Some((version, body)) = frame.split_first() else {
        return Err(ControlError::Empty);
    };
    // Version before anything else, so a future layout is refused rather than
    // misparsed into something plausible.
    crate::version::confere_o_carimbo(*version).map_err(|_| ControlError::UnsupportedVersion {
        found: *version,
        expected: PROTOCOL_VERSION,
    })?;

    let message: T = postcard::from_bytes(body).map_err(|_| ControlError::Malformed)?;
    message.validate()?;
    Ok(message)
}

/// Uma das duas listas de cima: as mensagens do fluxo de controle.
///
/// É nelas — e só nelas — que uma variante desconhecida é pulada em vez de
/// encerrar a leitura (adendo de 08/10/2026, §6). Nos enums que viajam dentro
/// de uma mensagem a regra continua a de sempre: quem manda não manda o que o
/// par não entende, porque ignorar, por exemplo, um `Disconnecting` com razão
/// desconhecida calaria o fim da sessão.
pub trait ListaDeCima: for<'de> Deserialize<'de> + Validate {
    /// Quantas variantes esta build conhece. Um ordinal igual ou acima disto
    /// é de um vocabulário mais novo.
    ///
    /// Escrito como número, e não perguntado ao `serde` a cada quadro, e preso
    /// ao que o `serde` conta em `as_conhecidas_sao_as_que_o_serde_conta`.
    const CONHECIDAS: u32;

    /// Os ordinais guardados para variantes que ainda não existem (o
    /// importador, ADR 0077): abaixo de [`Self::CONHECIDAS`], mas lidos como
    /// desconhecidos, e recusados pelo `validate` de quem os decodifica.
    const RESERVADAS: &'static [u32] = &[];
}

impl ListaDeCima for ClientMessage {
    // 74–77: reservado: importador do Discord, adiado — ADR 0077. 78: o
    // `CegoRegistrar` (17). 79: o `RemoveServerBanner` (18). 80: o
    // `PublicarSelo` (18). 81: o `DefinirConjuntoDeMods` (19). 82 e 83: o
    // `PedirAparencia` e o `DefinirAparenciaPublica` (20, ADR 0080).
    const CONHECIDAS: u32 = 84;
    const RESERVADAS: &'static [u32] = &[74, 75, 76, 77];
}

impl ListaDeCima for ServerMessage {
    // 86: reservado: importador do Discord, adiado — ADR 0077. 87: a
    // `CegoLista` (17). 88: o `ServerBannerChanged` (18). 89: o
    // `TetoDaTela` (18). 90: o `SeloDoMembro` (18). 91: o
    // `ServerIconImageChanged` (18). 92 e 93: o `ConjuntoDeModsDefinido` e o
    // `ConjuntoDeModsRecusado` (19). 94: o `ChamadaNoutroAparelho` (20, um
    // lugar na chamada). 95 e 96: a `AparenciaPublica` e a
    // `AparenciaPublicaDefinida` (20, ADR 0080).
    const CONHECIDAS: u32 = 97;
    const RESERVADAS: &'static [u32] = &[86];
}

/// O que um quadro da lista de cima trouxe.
#[derive(Debug, Clone, PartialEq)]
pub enum Lido<T> {
    /// Uma mensagem que esta build conhece.
    Mensagem(T),
    /// Uma variante de um vocabulário mais novo.
    ///
    /// Quem lê pula, conta ([`Desconhecidas`]) e segue: o quadro tem
    /// comprimento próprio ([`crate::quadro`]), então pular não desalinha a
    /// leitura do próximo.
    Desconhecida {
        /// O ordinal que veio.
        ordinal: u32,
    },
}

/// Como [`decode`], mas uma variante que esta build não conhece vira
/// [`Lido::Desconhecida`] em vez de [`ControlError::Malformed`].
///
/// É rede de segurança, e não licença: a regra continua sendo quem manda não
/// mandar o que o par não entende (ADR 0058). Ela existe para que um portão
/// esquecido custe uma linha no registro, e não a sessão — que foi o que a
/// subida de 7 para 8 custou.
///
/// # Errors
///
/// Os mesmos de [`decode`] para tudo que não é um ordinal desconhecido: o
/// carimbo e o teto são conferidos antes, e um ordinal conhecido com corpo
/// errado continua [`ControlError::Malformed`].
pub fn decode_da_lista<T: ListaDeCima>(frame: &[u8]) -> Result<Lido<T>, ControlError> {
    if frame.len() > MAX_FRAME_LEN {
        return Err(ControlError::TooLong { len: frame.len() });
    }
    let Some((version, body)) = frame.split_first() else {
        return Err(ControlError::Empty);
    };
    crate::version::confere_o_carimbo(*version).map_err(|_| ControlError::UnsupportedVersion {
        found: *version,
        expected: PROTOCOL_VERSION,
    })?;
    let ordinal = ler_ordinal(body).ok_or(ControlError::Malformed)?;
    if ordinal >= T::CONHECIDAS || T::RESERVADAS.contains(&ordinal) {
        return Ok(Lido::Desconhecida { ordinal });
    }
    decode::<T>(frame).map(Lido::Mensagem)
}

/// O ordinal de variante que o postcard escreve: um varint sem sinal, sete
/// bits por byte, o menos significativo primeiro, no máximo cinco bytes.
///
/// `None` para um varint que não termina dentro do corpo. Um ordinal enorme
/// não é erro aqui: ele é só uma variante que esta build não conhece.
fn ler_ordinal(corpo: &[u8]) -> Option<u32> {
    let mut valor: u32 = 0;
    for (posicao, byte) in corpo.iter().take(5).enumerate() {
        let deslocamento = u32::try_from(posicao).ok()?.checked_mul(7)?;
        valor |= u32::from(byte & 0x7f).checked_shl(deslocamento)?;
        if byte & 0x80 == 0 {
            return Some(valor);
        }
    }
    None
}

/// O ordinal da variante de um quadro de controle, sem decodificá-lo.
///
/// É o que o servidor guarda de cada pedido para dizer **qual** foi recusado
/// ([`AlertReason::PedidoRecusado`]). `None` para um quadro vazio ou com um
/// varint que não termina.
#[must_use]
pub fn ordinal_do_quadro(quadro: &[u8]) -> Option<u32> {
    quadro
        .split_first()
        .and_then(|(_, corpo)| ler_ordinal(corpo))
}

/// O nome, em [`ClientMessage`], do pedido de ordinal `pedido`.
///
/// É por nome que a casca escreve a frase de um [`AlertReason::PedidoRecusado`]
/// e acha o pedido a desfazer. `None` para um ordinal que esta build não
/// conhece.
#[must_use]
pub fn nome_do_pedido(pedido: u32) -> Option<&'static str> {
    crate::vocabulario::variantes::<ClientMessage>()
        .and_then(|nomes| nomes.get(usize::try_from(pedido).ok()?).copied())
}

/// Quantas mensagens desconhecidas um fluxo pulou.
///
/// **Existe para ser lida.** Quem a guarda registra a primeira — e só a
/// primeira, para um par defeituoso não encher o registro — e põe o total no
/// diagnóstico. Uma contagem que ninguém lê é o «existir não é funcionar» do
/// `CLAUDE.md`. A ligação nos laços de leitura é da sessão do Plano 3.
#[derive(Debug, Default)]
pub struct Desconhecidas {
    total: u64,
}

impl Desconhecidas {
    /// Conta uma. `true` só na primeira, que é a que vai para o registro.
    pub fn contar(&mut self) -> bool {
        self.total = self.total.saturating_add(1);
        self.total == 1
    }

    /// Quantas até agora.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.total
    }
}

/// Bounds checking that serialisation cannot express.
///
/// `postcard` will happily carry a four-thousand-character nickname; the limits
/// in `specs/08-seguranca.md` are a separate concern from the wire format, and
/// they are enforced on the way in as well as the way out so a peer cannot skip
/// them by hand-rolling a frame.
pub trait Validate {
    /// Checks every bounded field.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError::FieldTooLong`] for the first field over its limit.
    fn validate(&self) -> Result<(), ControlError>;

    /// A mensagem como um par que fala `versao` a lê, quando ela leva um
    /// valor que nasceu depois desse número e tem um equivalente de antes
    /// (hoje só a [`crate::perfil::Efeito::Prisma`], que vira Aurora abaixo
    /// do 18). `None`: serve como está. [`encode_em`] chama isto antes de
    /// escrever, então nenhum dos lados precisa lembrar.
    fn para_a_versao(&self, _versao: u8) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }
}

fn check(field: &'static str, len: usize, limit: usize) -> Result<(), ControlError> {
    check_bounds(field, len, limit)
}

/// O nome de uma ponte (protocolo 14): até [`MAX_NOME_DA_PONTE_LEN`] bytes,
/// não vazio e sem caractere de controle. Ele é desenhado na lista de pessoas
/// de todo mundo que está dentro.
fn check_nome_da_ponte(nome: &str) -> Result<(), ControlError> {
    check("ponte", nome.len(), MAX_NOME_DA_PONTE_LEN)?;
    if nome.is_empty() || nome.chars().any(char::is_control) {
        return Err(ControlError::FieldOutOfRange { field: "ponte" });
    }
    Ok(())
}

/// O identificador de um MOD num aviso ou num tema: não vazio, e até
/// [`MAX_ID_DO_MOD_NOS_PEDIDOS`]. Um aviso de ninguém não tem janela para
/// receber.
fn check_id_do_mod(mod_id: &str) -> Result<(), ControlError> {
    if mod_id.is_empty() {
        return Err(ControlError::FieldOutOfRange { field: "mod_id" });
    }
    check("mod_id", mod_id.len(), MAX_ID_DO_MOD_NOS_PEDIDOS)
}

/// Recusa uma impressão digital que não é um SHA-256 em hexadecimal.
///
/// **Tamanho exato, e não teto.** Um `<= 64` aceita `""`, aceita um caractere,
/// e aceita sessenta e quatro caracteres que não são hexadecimais — e um
/// cliente que declare lixo é escolhido por `Pares::escolher`, ocupa vaga em
/// `ja_servindo`, e custa segundos de tela parada a cada `WatchScreen`: a
/// discagem contra uma impressão que nenhum certificado produz só falha quando
/// o prazo vence. Falhar aqui custa um quadro de controle.
///
/// A mesma regra que [`crate::uri`] aplica ao `fp=` do `seele://` — um formato
/// só para a mesma coisa —, maiúsculas incluídas.
///
/// # Errors
///
/// [`ControlError::FieldOutOfRange`] quando não são exatamente
/// [`IMPRESSAO_LEN`] dígitos hexadecimais.
fn check_impressao(impressao: &str) -> Result<(), ControlError> {
    if impressao.len() == IMPRESSAO_LEN && impressao.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(());
    }
    Err(ControlError::FieldOutOfRange { field: "impressao" })
}

/// Recusa um conjunto de MODs que este quadro não deveria poder carregar.
///
/// # O que ele confere, e por que a última linha é a que importa
///
/// Tetos primeiro — quantos MODs, e o tamanho de cada campo —, porque um
/// anúncio que não cabe no quadro não chega inteiro do outro lado.
///
/// Depois, e é o guarda de verdade: **a identidade declarada tem de ser a
/// identidade da lista declarada**. Sem esta linha, `conjunto` seria um número
/// que quem manda escolhe — e o aceite de quem entra é guardado contra ele.
/// Um servidor que anunciasse um conjunto e declarasse a identidade de outro
/// faria todo aceite guardado valer para uma lista que a pessoa nunca leu.
///
/// Conferido em `validate`, portanto nas **duas** pontas e nos dois sentidos
/// (`encode` e `decode` o chamam): nem se monta um quadro assim, nem se aceita
/// um montado à mão.
///
/// # Errors
///
/// [`ControlError::FieldTooLong`] para um campo acima do teto, ou
/// [`ControlError::FieldOutOfRange`] para um hash que não é hash, uma
/// identidade que não bate com a lista, ou dois MODs com o mesmo identificador.
fn check_anuncio(mods: &[crate::mods::ModAnunciado], conjunto: &str) -> Result<(), ControlError> {
    check_bounds("mods", mods.len(), MAX_MODS_NO_ANUNCIO)?;
    if !crate::mods::e_hash_de_conteudo(conjunto) {
        return Err(ControlError::FieldOutOfRange { field: "conjunto" });
    }

    for anunciado in mods {
        check("mod_id", anunciado.id.len(), MAX_MOD_ID_LEN)?;
        check("mod_version", anunciado.version.len(), MAX_MOD_VERSION_LEN)?;
        check("mod_repo", anunciado.repo.len(), MAX_MOD_REPO_LEN)?;
        check_bounds("reach", anunciado.reach.len(), MAX_REACH_ITENS)?;
        for alcance in &anunciado.reach {
            check("reach", alcance.len(), MAX_REACH_LEN)?;
        }
        if !crate::mods::e_hash_de_conteudo(&anunciado.hash) {
            return Err(ControlError::FieldOutOfRange { field: "mod_hash" });
        }
    }

    // Dois MODs com o mesmo identificador tornariam a identidade ambígua — e a
    // tabela não produz isso (`id` é chave primária), então quem produz é um
    // quadro montado à mão.
    let mut identificadores: Vec<&str> = mods.iter().map(|um| um.id.as_str()).collect();
    identificadores.sort_unstable();
    let quantos = identificadores.len();
    identificadores.dedup();
    if identificadores.len() != quantos {
        return Err(ControlError::FieldOutOfRange { field: "mod_id" });
    }

    let mut copia = mods.to_vec();
    if crate::mods::hex(&crate::mods::identidade_do_conjunto(&mut copia)) != conjunto {
        return Err(ControlError::FieldOutOfRange { field: "conjunto" });
    }
    Ok(())
}

/// Refuses a field longer than its documented limit.
///
/// Public because [`crate::attachment`] validates the header of a transfer with
/// the same rules, on a different stream. One implementation rather than two
/// that drift.
///
/// # Errors
///
/// Returns [`ControlError::FieldTooLong`] when `len` exceeds `limit`.
pub fn check_bounds(field: &'static str, len: usize, limit: usize) -> Result<(), ControlError> {
    if len > limit {
        return Err(ControlError::FieldTooLong { field, len, limit });
    }
    Ok(())
}

/// Bounds a voice room or Channel name at both ends.
///
/// The upper bound is [`MAX_CHANNEL_NAME_LEN`], like every other text field.
/// The lower one is the half that is easy to leave out: a name that is empty,
/// or only spaces, produces a row in the channel list with nothing in it — a
/// thing the shell draws, the person clicks, and nobody can refer to out loud.
/// Refused here rather than trimmed here, because trimming on the way *in*
/// would mean the sender and the receiver disagree about what was sent.
fn check_name(field: &'static str, name: &str) -> Result<(), ControlError> {
    if name.trim().is_empty() {
        return Err(ControlError::FieldOutOfRange { field });
    }
    check(field, name.len(), MAX_CHANNEL_NAME_LEN)
}

/// Bounds the server's own name at both ends.
///
/// The upper bound is [`MAX_CLIENT_NAME_LEN`], because that is what
/// [`ServerMessage::Session`] has always carried this string under and a rename
/// that accepted more would produce a server whose own handshake refuses to
/// describe it. The lower one is [`check_name`]'s, word for word: a header with
/// nothing in it is a thing nobody can refer to out loud.
fn check_server_name(name: &str) -> Result<(), ControlError> {
    conferir_nome_do_servidor(name)
}

/// As regras do nome de um servidor ([`check_server_name`]), para a aparência
/// pública (ADR 0080) conferir com a mesma função.
pub(crate) fn conferir_nome_do_servidor(name: &str) -> Result<(), ControlError> {
    if name.trim().is_empty() {
        return Err(ControlError::FieldOutOfRange { field: "name" });
    }
    check("name", name.len(), MAX_CLIENT_NAME_LEN)
}

/// Refuses anything that is not a small PNG.
///
/// Three questions, and all three are asked here rather than in the server,
/// because both ends have to agree about what an icon is: the server refuses
/// what it is sent, and refuses again on the way out, so a picture that arrived
/// from an older build or straight from somebody's `sqlite3` prompt cannot
/// travel further than one a client could have asked for. It is the rule
/// [`ServerMessage::Session`] already applies to a voice room's name.
///
/// **Public**, and that is what keeps it the only copy. A shell has to be able
/// to tell somebody their picture will not do *before* the frame is built:
/// `encode` refusing at the last moment is indistinguishable, from where the
/// client sits, from the link having fallen — the send fails, and everything
/// above it treats a failed send as a dead connection. So the client asks this
/// first, with the same function, rather than keeping a second list of rules
/// that would be the one to fall behind.
///
/// # Errors
///
/// [`ControlError::FieldTooLong`] over [`MAX_SERVER_ICON_LEN`];
/// [`ControlError::FieldOutOfRange`] for anything that is not a PNG within
/// [`MAX_SERVER_ICON_SIDE`].
pub fn check_server_icon(icon: Option<&[u8]>) -> Result<(), ControlError> {
    let Some(bytes) = icon else {
        return Ok(());
    };
    check("icon", bytes.len(), MAX_SERVER_ICON_LEN)?;
    let Some((width, height)) = png_header(bytes) else {
        return Err(ControlError::FieldOutOfRange { field: "icon" });
    };
    // Zero is refused with the same breath as too large: a PNG declaring a side
    // of nothing is not a picture, and it is far more often a truncated file
    // than a deliberate one.
    if width == 0 || height == 0 || width > MAX_SERVER_ICON_SIDE || height > MAX_SERVER_ICON_SIDE {
        return Err(ControlError::FieldOutOfRange { field: "icon" });
    }
    Ok(())
}

/// The same question, asked of the field as the messages carry it.
fn check_icon(icon: Option<&Vec<u8>>) -> Result<(), ControlError> {
    check_server_icon(icon.map(Vec::as_slice))
}

/// The size a PNG declares about itself, if it is a PNG at all.
///
/// Reads the eight-byte signature and then the `IHDR` chunk, which the format
/// requires to come first. `None` for anything else, which is the whole of
/// "only PNG" — no list of magic numbers to keep in step with a list of names,
/// because there is exactly one accepted format.
///
/// Every read is [`slice::get`]: this parses bytes from the network, and
/// `specs/08-seguranca.md` names that as the surface where a panicking
/// indexation turns a malformed frame into a dead server.
fn png_header(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.get(..8)? != SIGNATURE {
        return None;
    }
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((width, height))
}

/// Bounds how many people a voice room may hold.
///
/// Zero is refused: a voice room nobody may enter is not a voice room, and a limit of zero
/// is far more often a field left at its default than a deliberate choice.
fn check_voice_room_limit(limit: u16) -> Result<(), ControlError> {
    if limit == 0 || limit > MAX_VOICE_ROOM_LIMIT {
        return Err(ControlError::FieldOutOfRange { field: "limit" });
    }
    Ok(())
}

/// Rejects `NaN`, infinities and values outside a sane range.
fn check_range(field: &'static str, value: f32, min: f32, max: f32) -> Result<(), ControlError> {
    if !value.is_finite() || value < min || value > max {
        return Err(ControlError::FieldOutOfRange { field });
    }
    Ok(())
}

/// Plausible upper bound for a latency or jitter reading, in milliseconds.
///
/// Ten seconds is far past the five-minute grace period of
/// `specs/02-protocolo.md` being useful; anything larger is a broken sender
/// rather than a slow one.
const MAX_TIMING_MS: f32 = 10_000.0;

impl Validate for Telemetry {
    fn validate(&self) -> Result<(), ControlError> {
        // A ausência é a ausência; o que vem medido continua conferido como
        // antes — um `NaN` dentro de um `Some` é recusado igual.
        if let Some(rtt) = self.rtt_ms {
            check_range("rtt_ms", rtt, 0.0, MAX_TIMING_MS)?;
        }
        if let Some(jitter) = self.jitter_ms {
            check_range("jitter_ms", jitter, 0.0, MAX_TIMING_MS)?;
        }
        match self.loss_fraction {
            Some(loss) => check_range("loss_fraction", loss, 0.0, 1.0),
            None => Ok(()),
        }
    }
}

impl Validate for PersonState {
    fn validate(&self) -> Result<(), ControlError> {
        // specs/02-protocolo.md puts the Sync Ratio on a 0-100 scale. A u8 can
        // hold 200, and a shell matching the bands of specs/07 would find no
        // band for it.
        if self.signal > 100 {
            return Err(ControlError::FieldOutOfRange { field: "signal" });
        }
        Ok(())
    }
}

impl Validate for ClientMessage {
    fn para_a_versao(&self, versao: u8) -> Option<Self> {
        match self {
            Self::GravarPerfil {
                revisao,
                nome_exibido,
                pronomes,
                status,
                bio,
                cor,
                efeito,
            } if efeito.para_a_versao(versao) != *efeito => Some(Self::GravarPerfil {
                revisao: *revisao,
                nome_exibido: nome_exibido.clone(),
                pronomes: pronomes.clone(),
                status: status.clone(),
                bio: bio.clone(),
                cor: *cor,
                efeito: efeito.para_a_versao(versao),
            }),
            _ => None,
        }
    }

    fn validate(&self) -> Result<(), ControlError> {
        match self {
            Self::Hello {
                faixa,
                client,
                nickname,
                public_key,
                apis_de_mod,
                material_e2ee,
                ..
            } => {
                check("client", client.len(), MAX_CLIENT_NAME_LEN)?;
                check("nickname", nickname.len(), MAX_NICKNAME_LEN)?;
                check("apis_de_mod", apis_de_mod.len(), MAX_APIS_DE_MOD)?;
                check(
                    "material_e2ee",
                    material_e2ee.as_ref().map_or(0, Vec::len),
                    MAX_MATERIAL_E2EE_LEN,
                )?;
                // An Ed25519 public key is exactly 32 bytes. Anything else is
                // not a key, and length is the cheapest place to say so.
                if public_key.len() != PUBLIC_KEY_LEN {
                    return Err(ControlError::FieldOutOfRange {
                        field: "public_key",
                    });
                }
                // Uma faixa ao contrário, ou que começa no 0, não tem número
                // nenhum que alguém fale: não é um `Hello` de SEELE.
                if !faixa.valida() {
                    return Err(ControlError::FieldOutOfRange { field: "faixa" });
                }
                Ok(())
            }
            Self::Response { proof } => check("proof", proof.len(), MAX_PROOF_LEN),
            Self::EnterVoiceRoom { password, .. } => check(
                "password",
                password.as_ref().map_or(0, String::len),
                MAX_NICKNAME_LEN,
            ),
            Self::SendMessage { body, .. } => check("body", body.len(), MAX_BODY_LEN),
            Self::CreateVoiceRoom { name, limit, .. } => {
                check_name("name", name)?;
                check_voice_room_limit(*limit)
            }
            Self::CreateChannel { name }
            | Self::RenameVoiceRoom { name, .. }
            | Self::RenameChannel { name, .. } => check_name("name", name),
            // The operator's own words about their own server, bounded like the
            // other place they cross the wire.
            Self::BanPerson { reason, .. } => check(
                "reason",
                reason.as_ref().map_or(0, String::len),
                MAX_ALERT_TEXT_LEN,
            ),
            Self::RenameServer { name } => check_server_name(name),
            Self::SetServerIcon { icon } => check_icon(icon.as_ref()),
            Self::SetPersonIcon { icon } => check_icon(icon.as_ref()),
            Self::SetNickname { name } => {
                // Em branco recusado pela mesma razão que um nome de sala: um
                // apelido vazio é alguém que ninguém consegue mencionar.
                if name.trim().is_empty() {
                    return Err(ControlError::FieldOutOfRange { field: "nickname" });
                }
                check("nickname", name.len(), MAX_NICKNAME_LEN)
            }
            Self::LeaveVoiceRoom
            | Self::JoinChannel { .. }
            | Self::FetchHistory { .. }
            | Self::SetMuted(_)
            | Self::SetTotalIsolation(_)
            | Self::SetPresence(_)
            | Self::Ping { .. }
            | Self::KickPerson { .. }
            | Self::RemoveMessage { .. }
            | Self::MovePerson { .. }
            | Self::DeleteVoiceRoom { .. }
            | Self::DeleteChannel { .. }
            | Self::WeighChannel { .. }
            | Self::FetchAttachment { .. }
            | Self::StartScreenShare
            | Self::StopScreenShare
            | Self::RequestKeyFrame { .. }
            // A `ScreenId` não se valida aqui: um número qualquer é uma tela que
            // não existe, e quem sabe disso é o servidor, que tem o registro. O
            // que ele faz com um id inventado está em `session.rs`, junto da
            // mesma conferência que o pedido de quadro-chave já faz.
            | Self::WatchScreen { .. }
            | Self::UnwatchScreen { .. } => Ok(()),
            Self::EmprestarSubida {
                consentimento,
                impressao,
                locais,
            } => {
                check_impressao(impressao)?;
                check("locais", locais.len(), MAX_LOCAIS_DE_PAR)?;
                // **A regra do opt-in, no fio.** `locais` é a topologia de
                // rede interna da máquina de quem declara, e só quem empresta
                // a conexão tem razão para publicá-la: quem assiste é
                // alcançado pelo endereço público, que o servidor já vê como
                // origem da conexão e não precisa que ninguém afirme.
                // Recusá-la custa um quadro de controle — enquanto guardá-la
                // custaria a privacidade que o §5 nomeia como a primeira das
                // duas razões do opt-in.
                //
                // O guarda do cliente (`enlace::locais_a_publicar`) continua de
                // pé e é o que evita mandar; este é o que evita guardar. Uma
                // regra que só vive no cliente é uma regra que o servidor
                // confia a quem ela restringe.
                if !consentimento.empresta_conexao() && !locais.is_empty() {
                    return Err(ControlError::FieldOutOfRange { field: "locais" });
                }
                Ok(())
            }
            // O mesmo formato exato do anúncio que ele responde: um aceite cujo
            // número não é um número de conjunto não pode bater com conjunto
            // nenhum, e recusar aqui custa um quadro em vez de uma consulta.
            Self::AceitarMods { conjunto } => {
                if crate::mods::e_hash_de_conteudo(conjunto) {
                    Ok(())
                } else {
                    Err(ControlError::FieldOutOfRange { field: "conjunto" })
                }
            }
            Self::RecusarMods => Ok(()),
            Self::ModRequest { id, payload, .. } => {
                check("mod_id", id.len(), MAX_ID_DO_MOD_NOS_PEDIDOS)?;
                check("mod_payload", payload.len(), MAX_CARGA_DE_MOD)
            }
            // O motivo é um enumerado de tamanho fixo, e a `ScreenId` segue a
            // mesma regra do braço acima: quem sabe se ela existe é o servidor.
            Self::ParFalhou { .. } => Ok(()),
            // Os tetos de forma. A regra (quem pode, o que concede) é do
            // servidor, em `cargos::Estado::decidir`.
            Self::CriarCargo {
                nome,
                concede,
                restringe,
                ..
            }
            | Self::EditarCargo {
                nome,
                concede,
                restringe,
                ..
            } => crate::cargos::validar_pedido(Some(nome), concede, restringe),
            Self::MoverCargo { .. }
            | Self::ApagarCargo { .. }
            | Self::AtribuirCargo { .. }
            | Self::RevogarCargo { .. }
            | Self::PedirCargos => Ok(()),
            Self::AcaoDeMod {
                id, acao, payload, ..
            } => {
                check("mod_id", id.len(), MAX_ID_DO_MOD_NOS_PEDIDOS)?;
                if !crate::cargos::acao_valida(acao) {
                    return Err(ControlError::FieldOutOfRange { field: "acao" });
                }
                check("mod_payload", payload.len(), MAX_CARGA_DE_MOD)
            }
            // O protocolo 12. `porta` é um `u16` e zero não serve a ninguém;
            // o resto é a mesma régua de `AberturaDeTunel`.
            Self::ServirTunel { mod_id, nome, porta, .. } => {
                crate::tunel::check_tunel(mod_id, nome)?;
                if *porta == 0 {
                    return Err(ControlError::FieldOutOfRange { field: "porta" });
                }
                Ok(())
            }
            Self::PararTunel { mod_id, nome }
            | Self::EntrarNoTunel { mod_id, nome }
            | Self::SairDoTunel { mod_id, nome }
            | Self::TunelFalhou { mod_id, nome, .. } => crate::tunel::check_tunel(mod_id, nome),
            Self::AceiteDeMaquina {
                mod_id,
                servidor,
                resumo,
            } => {
                crate::maquina::check_maquina(mod_id, servidor)?;
                if !crate::mods::e_hash_de_conteudo(resumo) {
                    return Err(ControlError::FieldOutOfRange { field: "resumo" });
                }
                Ok(())
            }
            Self::RecusaDeMaquina {
                mod_id, servidor, ..
            }
            | Self::MaquinaParada {
                mod_id, servidor, ..
            } => crate::maquina::check_maquina(mod_id, servidor),
            Self::PedidoDaMaquina {
                mod_id,
                servidor,
                payload,
                ..
            } => {
                crate::maquina::check_maquina(mod_id, servidor)?;
                check("mod_payload", payload.len(), MAX_CARGA_DE_MOD)
            }
            // Só o teto de forma. Se o texto é aceito (controles, cor) é do
            // `perfil::validar`, que o servidor aplica e responde por campo.
            Self::GravarPerfil {
                nome_exibido,
                pronomes,
                status,
                bio,
                ..
            } => crate::perfil::conferir_tamanhos(nome_exibido, pronomes, status, bio),
            Self::TirarImagemDoPerfil { .. } => Ok(()),
            // O mesmo teto do `SendMessage`: uma edição não é uma porta para
            // um corpo maior do que o que se pode enviar.
            Self::EditMessage { body, .. } => check("body", body.len(), MAX_BODY_LEN),
            Self::UnbanPerson { .. }
            | Self::ListBans
            | Self::MidiaLigada
            | Self::TelaPorMidia { .. }
            // A faixa dos números é do `Recepcao::confere`, que o servidor
            // aplica sem derrubar a sessão. Ver a variante.
            | Self::RelatoDeRecepcao(_) => Ok(()),
            Self::EntroPelaPonte { ponte } => check_nome_da_ponte(ponte),
            Self::NuvemPossivel
            | Self::NuvemRecebido { .. }
            | Self::NuvemCaiu
            | Self::NuvemQueroPublicar => Ok(()),
            Self::NuvemAbrir { oferta } => crate::nuvem::check_sdp(oferta),
            Self::NuvemResposta { resposta } => crate::nuvem::check_sdp(resposta),
            Self::CegoNovaEpoca { envelopes, .. } | Self::CegoEntregar { envelopes } => {
                crate::cego::conferir_envelopes(envelopes)
            }
            Self::CegoCriarConvite {
                observacao,
                envelope,
                ..
            } => {
                check("observacao", observacao.len(), MAX_CLIENT_NAME_LEN)?;
                if crate::cego::e_envelope_de_convite(envelope) {
                    Ok(())
                } else {
                    Err(ControlError::FieldOutOfRange { field: "envelope" })
                }
            }
            Self::CegoPedirRemetente => Ok(()),
            Self::CegoRegistrar { registros } => {
                crate::quem_tem_a_chave::conferir_registros(registros)
            }
            Self::ReservadoAoImportador74
            | Self::ReservadoAoImportador75
            | Self::ReservadoAoImportador76
            | Self::ReservadoAoImportador77 => Err(ControlError::Reservado),
            Self::RemoveServerBanner => Ok(()),
            Self::PublicarSelo { selo } => check_selo(selo.as_deref()),
            Self::DefinirConjuntoDeMods { ligados, base } => {
                crate::conjunto_de_mods::conferir_pedido(ligados, base)
            }
            Self::PedirAparencia { faixa, ja_tem } => {
                if !faixa.valida() {
                    return Err(ControlError::FieldOutOfRange { field: "faixa" });
                }
                crate::aparencia_publica::conferir_pedido(ja_tem)
            }
            Self::DefinirAparenciaPublica { .. } => Ok(()),
            Self::NuvemPublicar { oferta, faixas } => {
                crate::nuvem::check_sdp(oferta)?;
                crate::nuvem::check_faixas(faixas.iter().map(|f| f.mid.as_str()), faixas.len())
            }
        }
    }
}

impl Validate for ServerMessage {
    fn para_a_versao(&self, versao: u8) -> Option<Self> {
        match self {
            Self::PerfilMudou(perfil) => perfil.para_a_versao(versao).map(Self::PerfilMudou),
            Self::Perfis { parte, ultima }
                if parte.iter().any(|p| p.para_a_versao(versao).is_some()) =>
            {
                Some(Self::Perfis {
                    parte: parte
                        .iter()
                        .map(|p| p.para_a_versao(versao).unwrap_or_else(|| p.clone()))
                        .collect(),
                    ultima: *ultima,
                })
            }
            _ => None,
        }
    }

    fn validate(&self) -> Result<(), ControlError> {
        match self {
            Self::IdentidadeApresentada { base, tag, .. } => {
                check("nickname_base", base.len(), MAX_NICKNAME_LEN)?;
                if tag.len() != 4
                    || !tag
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                {
                    return Err(ControlError::FieldOutOfRange {
                        field: "nickname_tag",
                    });
                }
                Ok(())
            }

            // Exato, e não teto: o S2 (adendo de 08/10/2026, §9).
            Self::Challenge { nonce } => {
                if nonce.len() == NONCE_LEN {
                    Ok(())
                } else {
                    Err(ControlError::FieldOutOfRange { field: "nonce" })
                }
            }
            Self::Session {
                server,
                voice_rooms,
                channels,
                ..
            } => {
                check("server", server.len(), MAX_CLIENT_NAME_LEN)?;
                // The same bound the creating verb enforces, applied to the
                // tree on the way out. A voice room whose name came from an older
                // build, or straight from somebody's `sqlite3` prompt, must not
                // travel further than one a client could have asked for.
                for voice_room in voice_rooms {
                    check_name("name", &voice_room.name)?;
                }
                for channel in channels {
                    check_name("name", &channel.name)?;
                }
                Ok(())
            }
            Self::VoiceRoomCreated { voice_room } => check_name("name", &voice_room.name),
            Self::ChannelCreated { channel } => check_name("name", &channel.name),
            Self::VoiceRoomRenamed { name, .. } | Self::ChannelRenamed { name, .. } => {
                check_name("name", name)
            }
            Self::PersonJoined { profile, .. } | Self::PersonPresent { profile, .. } => {
                check("nickname", profile.nickname.len(), MAX_NICKNAME_LEN)?;
                check(
                    "material_e2ee",
                    profile.material_e2ee.as_ref().map_or(0, Vec::len),
                    MAX_MATERIAL_E2EE_LEN,
                )
            }
            Self::MessageReceived {
                body, attachment, ..
            } => {
                check("body", body.len(), MAX_BODY_LEN)?;
                // The same bounds the transfer header enforces, applied on the
                // way out. A name that came from an older build, or straight
                // from somebody's `sqlite3` prompt, must not travel further
                // than one a sender could have declared.
                match attachment {
                    Some(attachment) => {
                        check("file_name", attachment.file_name.len(), MAX_FILE_NAME_LEN)?;
                        check(
                            "declared_type",
                            attachment.declared_type.len(),
                            MAX_DECLARED_TYPE_LEN,
                        )
                    }
                    None => Ok(()),
                }
            }
            Self::MessageEdited { body, .. } => check("body", body.len(), MAX_BODY_LEN),
            Self::Alert { operator_text, .. } => check(
                "operator_text",
                operator_text.as_ref().map_or(0, String::len),
                MAX_ALERT_TEXT_LEN,
            ),
            Self::Telemetry(telemetry) => telemetry.validate(),
            Self::PersonState(state) => state.validate(),
            // Conferido como a perda do `Telemetry`, e não posto no braço de
            // `Ok(())` junto com os quadros sem campo a validar: este número
            // atravessa o fio e vai direto para uma malha que escolhe o bitrate.
            // Um `NaN` — que `check_range` recusa, porque toda comparação com
            // ele é falsa — atravessaria os dois limiares e prenderia a faixa
            // onde estivesse, calada.
            Self::UplinkLoss { fraction } => check_range("fraction", *fraction, 0.0, 1.0),
            Self::ServerRenamed { name } => check_server_name(name),
            Self::ServerIconChanged { icon } => check_icon(icon.as_ref()),
            // Conferido na saída também, e não só na entrada: o byte pode ter
            // vindo do banco, gravado por uma versão anterior ou por um
            // `sqlite3` de alguém. É a mesma política que o nome de sala segue
            // acima — o limite vale na árvore que sai, não só no verbo que
            // entra.
            Self::PersonIconChanged { icon, .. } => check_icon(icon.as_ref()),
            Self::PersonRenamed { nickname, .. } => {
                check("nickname", nickname.len(), MAX_NICKNAME_LEN)
            }
            Self::PersonLeft { .. }
            | Self::PersonGone { .. }
            | Self::MessageRemoved { .. }
            | Self::Pong { .. }
            | Self::Disconnecting { .. }
            | Self::MovedToVoiceRoom { .. }
            | Self::VoiceRoomDeleted { .. }
            | Self::ChannelDeleted { .. }
            | Self::ChannelWeighed { .. }
            | Self::AttachmentRefused { .. }
            | Self::AttachmentUnavailable { .. }
            | Self::ScreenShareStarted { .. }
            | Self::ScreenShareStopped { .. }
            | Self::KeyFrameRequested { .. }
            | Self::ScreenViewers { .. }
            | Self::HostUplink { .. } => Ok(()),
            // A mesma regra da entrada, e não uma mais frouxa: a impressão que
            // sai daqui veio de uma declaração que já passou por
            // `check_impressao`, e uma saída que aceitasse o que a entrada
            // recusa seria uma segunda regra esperando para discordar.
            Self::SirvaTelaPara { impressao, .. } | Self::AssistaTelaPor { impressao, .. } => {
                check_impressao(impressao)
            }
            Self::ModsExigidos { mods, conjunto } => check_anuncio(mods, conjunto),
            Self::ModReply {
                part,
                total,
                payload,
                ..
            } => {
                if *total == 0 || *total > 128 || part >= total {
                    return Err(ControlError::FieldOutOfRange { field: "mod_part" });
                }
                check("mod_payload", payload.len(), 12 * 1024)
            }
            // Trinta e dois hexadecimais, e o tamanho é conferido como todo o
            // resto: `specs/08-seguranca.md` manda limitar toda entrada de rede
            // antes de alocar, e «é curta por natureza» não é uma conferência.
            //
            // Vazia passa, e é um valor com significado: «este servidor não
            // sabe dizer». Um banco que não respondeu no aperto de mão manda
            // vazio em vez de fechar a porta de quem está entrando.
            Self::Instancia { identidade } => {
                if identidade.is_empty() {
                    return Ok(());
                }
                if identidade.len() != 32 || !identidade.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(ControlError::FieldOutOfRange { field: "instancia" });
                }
                Ok(())
            }
            // O motivo é um enumerado de tamanho fixo; o que precisa de teto é
            // o token, que o servidor está devolvendo como o recebeu.
            Self::VolumeRecusado { token, .. } => {
                check("volume_token", token.len(), crate::volume::MAX_TOKEN_LEN)
            }
            // Três campos e nenhum de tamanho variável: dois identificadores e
            // um enumerado. Não há o que conferir, e escrever isto em vez de
            // cair num `_ =>` é o que faz o compilador cobrar a próxima
            // variante.
            Self::MessageRejected { .. } => Ok(()),
            // Um `u16` só. Um prazo de zero é um toque que já acabou, e quem
            // liga desiste na folga; não é byte que derrube nada.
            Self::Tocando { .. } => Ok(()),
            Self::Membros { membros, .. } => {
                check("membros", membros.len(), MAX_MEMBROS_POR_PARTE)?;
                for membro in membros {
                    check("nickname", membro.nickname.len(), MAX_NICKNAME_LEN)?;
                }
                Ok(())
            }
            Self::MembroNovo { membro } => {
                check("nickname", membro.nickname.len(), MAX_NICKNAME_LEN)
            }
            Self::MembroBanido { .. } => Ok(()),
            Self::HashesDoNavegador { janelas } => {
                check("janelas", janelas.len(), MAX_JANELAS_DO_NAVEGADOR)?;
                let cada_uma_vale = janelas.iter().all(|janela| {
                    janela.nao_depois > janela.nao_antes
                        && janela.nao_depois - janela.nao_antes <= VALIDADE_MAXIMA_NO_NAVEGADOR
                });
                let em_ordem = janelas.windows(2).all(
                    |par| matches!(par, [antes, depois] if antes.nao_antes < depois.nao_antes),
                );
                if cada_uma_vale && em_ordem {
                    Ok(())
                } else {
                    Err(ControlError::FieldOutOfRange { field: "janelas" })
                }
            }
            Self::ModAviso { mod_id, carga, .. } => {
                check_id_do_mod(mod_id)?;
                check("mod_carga", carga.len(), MAX_CARGA_DE_MOD)
            }
            Self::TemaMudou { tema } => match tema {
                None => Ok(()),
                Some(tema) => {
                    check_id_do_mod(&tema.mod_id)?;
                    check("tema_valores", tema.valores.len(), MAX_CARGA_DE_MOD)
                }
            },
            Self::QuadroDeCargos(quadro) => quadro.validar(),
            Self::SuasPermissoes(suas) => suas.validar(),
            Self::CargoRecusado { motivo } => match motivo {
                crate::cargos::RecusaDeCargo::NaoPodeConceder { permissao }
                | crate::cargos::RecusaDeCargo::PermissaoDesconhecida { permissao }
                | crate::cargos::RecusaDeCargo::GanhoAlemDaSuaAutoridade { permissao, .. } => {
                    crate::cargos::validar_pedido(None, std::slice::from_ref(permissao), &[])
                }
                _ => Ok(()),
            },
            Self::PlataformasDosMods { mods } => {
                // Nunca mais itens que o anúncio aceita: o quadro responde a
                // um `ModsExigidos`, e este é o mesmo teto.
                check_bounds("mods", mods.len(), MAX_MODS_NO_ANUNCIO)?;
                for item in mods {
                    if !crate::mods::e_hash_de_conteudo(&item.hash) {
                        return Err(ControlError::FieldOutOfRange { field: "mod_hash" });
                    }
                    if item.plataformas.is_empty() {
                        return Err(ControlError::FieldOutOfRange {
                            field: "plataformas",
                        });
                    }
                    // Só há duas plataformas; uma lista maior repete alguma.
                    check_bounds("plataformas", item.plataformas.len(), 2)?;
                }
                Ok(())
            }
            Self::TunelConcedido {
                mod_id,
                nome,
                porta,
                ..
            } => {
                crate::tunel::check_tunel(mod_id, nome)?;
                if *porta == 0 {
                    return Err(ControlError::FieldOutOfRange { field: "porta" });
                }
                Ok(())
            }
            Self::TunelRecusado {
                mod_id,
                nome,
                motivo,
            } => {
                crate::tunel::check_tunel(mod_id, nome)?;
                // Só o servidor escreve este quadro, e ele nunca manda uma
                // recusa que nasce na ponta: um servidor hostil que mandasse
                // `ServidorAntigo` faria a casca acusar a própria versão.
                if motivo.so_na_ponta() {
                    return Err(ControlError::FieldOutOfRange { field: "motivo" });
                }
                Ok(())
            }
            Self::TunelEncerrado { mod_id, nome, .. }
            | Self::TunelRetirado { mod_id, nome, .. } => crate::tunel::check_tunel(mod_id, nome),
            Self::PedidoDeMaquina {
                mod_id,
                hash,
                servidor,
                oferta,
                ..
            } => {
                crate::maquina::check_maquina(mod_id, servidor)?;
                if !crate::mods::e_hash_de_conteudo(hash) {
                    return Err(ControlError::FieldOutOfRange { field: "hash" });
                }
                oferta.validate()
            }
            Self::AvisoParaMaquina {
                mod_id,
                servidor,
                carga,
            } => {
                crate::maquina::check_maquina(mod_id, servidor)?;
                check("mod_carga", carga.len(), MAX_CARGA_DE_MOD)
            }
            Self::MaquinaDispensada {
                mod_id, servidor, ..
            } => crate::maquina::check_maquina(mod_id, servidor),
            Self::SirvaTunelPara {
                mod_id,
                nome,
                enderecos,
                impressao,
                ..
            }
            | Self::AlcanceTunelPor {
                mod_id,
                nome,
                enderecos,
                impressao,
                ..
            } => {
                crate::tunel::check_tunel(mod_id, nome)?;
                crate::tunel::check_enderecos(enderecos.len())?;
                check_impressao(impressao)
            }
            Self::Perfis { parte, .. } => {
                check("perfis", parte.len(), crate::perfil::MAX_PERFIS_POR_PARTE)?;
                parte.iter().try_for_each(validar_perfil_publico)
            }
            Self::PerfilMudou(perfil) => validar_perfil_publico(perfil),
            Self::PerfilRecusado { campos, .. } => {
                // Um erro por campo, e há cinco campos.
                check("campos_do_perfil", campos.len(), 5)
            }
            Self::PendenciaDoPerfil { faltou } => check("faltou", faltou.len(), 2),
            Self::Banidos { banidos, .. } => {
                check("banidos", banidos.len(), MAX_BANIDOS_POR_PARTE)?;
                for banido in banidos {
                    check("nickname", banido.nickname.len(), MAX_NICKNAME_LEN)?;
                    check(
                        "reason",
                        banido.reason.as_ref().map_or(0, String::len),
                        MAX_ALERT_TEXT_LEN,
                    )?;
                }
                Ok(())
            }
            Self::TelaPorMidia { .. } | Self::FimDaTelaPorMidia { .. } => Ok(()),
            Self::PelaPonte { ponte, .. } => ponte.as_deref().map_or(Ok(()), check_nome_da_ponte),
            Self::NuvemAberta { resposta } => crate::nuvem::check_sdp(resposta),
            Self::NuvemPublicada {
                resposta,
                remetentes,
            } => {
                crate::nuvem::check_sdp(resposta)?;
                crate::nuvem::check_faixas(
                    remetentes.iter().map(|r| r.mid.as_str()),
                    remetentes.len(),
                )
            }
            Self::NuvemAssinar { oferta, faixas } => {
                crate::nuvem::check_sdp(oferta)?;
                crate::nuvem::check_faixas(faixas.iter().map(|f| f.mid.as_str()), faixas.len())
            }
            Self::NuvemFechou { mids } => {
                crate::nuvem::check_faixas(mids.iter().map(String::as_str), mids.len()).map_err(
                    |e| match e {
                        ControlError::FieldTooLong {
                            field: "faixas",
                            len,
                            limit,
                        } => ControlError::FieldTooLong {
                            field: "mids",
                            len,
                            limit,
                        },
                        outro => outro,
                    },
                )
            }
            Self::ChaveDoGrupo { .. }
            | Self::NuvemLigada
            | Self::NuvemDesligada { .. }
            | Self::NuvemSuaVez => Ok(()),
            Self::CegoChaves { envelopes } => crate::cego::conferir_envelopes(envelopes),
            Self::CegoGire { membros, .. } => crate::cego::conferir_membros(membros),
            Self::CegoFaltaChave { membro, epocas } => {
                crate::cego::conferir_membro(membro)?;
                check("epocas", epocas.len(), crate::cego::MAX_EPOCAS_POR_PEDIDO)
            }
            Self::CegoEnvelopeDoConvite { envelope } => {
                if crate::cego::e_envelope_de_convite(envelope) {
                    Ok(())
                } else {
                    Err(ControlError::FieldOutOfRange { field: "envelope" })
                }
            }
            Self::CegoConviteCriado { token } => check("token", token.len(), MAX_CLIENT_NAME_LEN),
            Self::CegoEstado { .. } | Self::CegoRemetente { .. } | Self::CegoRecusado { .. } => {
                Ok(())
            }
            Self::CegoLista { entradas, .. } => {
                crate::quem_tem_a_chave::conferir_entradas(entradas)
            }
            Self::ReservadoAoImportador86 => Err(ControlError::Reservado),
            Self::AparenciaPublica { aparencia } => aparencia
                .as_ref()
                .map_or(Ok(()), crate::aparencia_publica::conferir),
            Self::AparenciaPublicaDefinida { .. } => Ok(()),
            Self::ServerBannerChanged { banner } => check_imagem_do_banner(banner.as_ref()),
            Self::TetoDaTela {
                altura,
                quadros,
                ate,
            } => check_teto_da_tela(*altura, *quadros, *ate),
            Self::SeloDoMembro { selo, .. } => check_selo(selo.as_deref()),
            Self::ServerIconImageChanged { icone } => check_imagem_do_banner(icone.as_ref())
                .map_err(|_| ControlError::FieldOutOfRange {
                    field: "icone_animado",
                }),
            Self::ConjuntoDeModsDefinido { identidade } => {
                crate::conjunto_de_mods::conferir_identidade(identidade)
            }
            Self::ConjuntoDeModsRecusado { mod_id, atual, .. } => {
                crate::conjunto_de_mods::conferir_recusa(mod_id, atual)
            }
            Self::ChamadaNoutroAparelho { aparelho, .. } => {
                check("aparelho", aparelho.len(), MAX_NOME_DO_APARELHO_LEN)
            }
        }
    }
}

/// O teto de forma de um perfil que chega: os mesmos quatro textos, mais o
/// tamanho de cada imagem. O servidor já validou; isto protege quem lê de um
/// servidor que não o fez.
fn validar_perfil_publico(perfil: &crate::perfil::PerfilPublico) -> Result<(), ControlError> {
    crate::perfil::conferir_tamanhos(
        &perfil.nome_exibido,
        &perfil.pronomes,
        &perfil.status,
        &perfil.bio,
    )?;
    for imagem in [perfil.foto, perfil.capa].into_iter().flatten() {
        if imagem.bytes == 0 || imagem.bytes as usize > crate::perfil::TETO_DA_IMAGEM {
            return Err(ControlError::FieldOutOfRange {
                field: "perfil_imagem",
            });
        }
    }
    Ok(())
}

/// O selo do perfil (protocolo 18): só o teto de forma, antes de alocar. Não
/// confere a assinatura nem a forma de dentro: quem decide se o selo vale é o
/// app de quem vê (`selo_do_perfil::SeloDoPerfil::conferir`).
fn check_selo(selo: Option<&str>) -> Result<(), ControlError> {
    match selo {
        None => Ok(()),
        Some("") => Err(ControlError::FieldOutOfRange { field: "selo" }),
        Some(selo) => check_bounds("selo", selo.len(), crate::selo_do_perfil::MAX_TRANSPORTE),
    }
}

/// O teto da tela (protocolo 18): livre é tudo zero; com teto, uma altura que
/// um cabeçalho de tela aceitaria, entre 1 e 60 quadros e um fim.
fn check_teto_da_tela(altura: u16, quadros: u8, ate: u64) -> Result<(), ControlError> {
    let fora = Err(ControlError::FieldOutOfRange {
        field: "teto_da_tela",
    });
    match altura {
        0 if quadros == 0 && ate == 0 => Ok(()),
        0 => fora,
        _ if altura > crate::screen::MAX_SCREEN_SIDE
            || !(1..=60).contains(&quadros)
            || ate == 0 =>
        {
            fora
        }
        _ => Ok(()),
    }
}

/// A referência do banner (protocolo 18): a regra da foto e da capa, porque o
/// caminho é o delas — não vazia e até [`crate::perfil::TETO_DA_IMAGEM`].
fn check_imagem_do_banner(
    banner: Option<&crate::perfil::ImagemDoPerfil>,
) -> Result<(), ControlError> {
    match banner {
        Some(imagem)
            if imagem.bytes == 0 || imagem.bytes as usize > crate::perfil::TETO_DA_IMAGEM =>
        {
            Err(ControlError::FieldOutOfRange { field: "banner" })
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn hello() -> ClientMessage {
        ClientMessage::Hello {
            join_secret: None,
            faixa: crate::version::FAIXA,
            client: "connection/0.0.0".into(),
            nickname: "marcela".into(),
            public_key: vec![7; PUBLIC_KEY_LEN],
            material_e2ee: None,
            apis_de_mod: Vec::new(),
        }
    }

    fn session() -> ServerMessage {
        ServerMessage::Session {
            id: SessionId(7),
            person: PersonId(42),
            ssrc: Ssrc(0xABCD),
            server: "Casa".into(),
            voice_rooms: vec![VoiceRoomInfo {
                id: VoiceRoomId(1),
                name: "SALA-01 CENTRAL".into(),
                limit: 15,
                password_required: false,
                channel: Some(ChannelId(1)),
            }],
            channels: vec![ChannelInfo {
                id: ChannelId(1),
                name: "geral".into(),
            }],
            roles: vec![Role {
                id: RoleId(1),
                name: "Person".into(),
                permissions: vec![Permission::EnterVoiceRoom, Permission::Speak],
            }],
            permissions: vec![Permission::EnterVoiceRoom, Permission::Speak],
        }
    }

    #[test]
    fn a_client_message_round_trips() {
        let frame = encode(&hello()).unwrap();
        assert_eq!(decode::<ClientMessage>(&frame).unwrap(), hello());
    }

    #[test]
    fn a_server_message_round_trips() {
        let frame = encode(&session()).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), session());
    }

    #[test]
    fn quem_nao_consentiu_nada_nao_pode_publicar_endereco_nenhum() {
        // **O consentimento é regra de fio, e não disciplina de cliente.** O §5
        // da spec de 05/09 nomeia privacidade como a primeira das duas razões
        // do opt-in, e `locais` é exatamente o que ele guarda: a topologia de
        // rede interna da máquina de quem declara. Enquanto a regra vivesse só
        // no cliente (`enlace::locais_a_publicar`), um cliente remendado —  ou
        // uma versão antiga com o guarda de outro jeito — publicaria a
        // topologia de quem nunca consentiu, e o servidor a guardaria sem uma
        // pergunta.
        //
        // Quem não empresta a conexão não é procurado por ninguém na rede
        // local: quem assiste é alcançado pelo endereço **público**, que o
        // servidor já vê como origem da conexão. Um `locais` não vazio aqui é
        // topologia de rede interna publicada sem destinatário — e a recusa
        // custa um quadro de controle.
        //
        // **Consentir em assistir por par não destranca isto**, e a segunda
        // metade do teste é o que prende a diferença: as duas metades do §5
        // protegem coisas diferentes, e a menor não pode pagar pela maior.
        for calado in [
            ConsentimentoDePar::de_ninguem(),
            ConsentimentoDePar {
                pares_que_atende: 0,
                assiste_por_par: true,
            },
        ] {
            let mensagem = ClientMessage::EmprestarSubida {
                consentimento: calado,
                impressao: "a".repeat(64),
                locais: vec!["192.168.1.7:41234".parse().unwrap()],
            };
            assert_eq!(
                mensagem.validate(),
                Err(ControlError::FieldOutOfRange { field: "locais" }),
                "{calado:?} publicou a topologia de rede interna da máquina"
            );
        }

        // A outra metade: um guarda que recusasse todo mundo desligaria o
        // atalho de rede local sem um erro em lugar nenhum.
        let empresta = ClientMessage::EmprestarSubida {
            consentimento: ConsentimentoDePar {
                pares_que_atende: 1,
                assiste_por_par: false,
            },
            impressao: "a".repeat(64),
            locais: vec!["192.168.1.7:41234".parse().unwrap()],
        };
        assert_eq!(empresta.validate(), Ok(()));
    }

    #[test]
    fn consentir_em_assistir_por_par_nao_e_consentir_em_emprestar_a_conexao() {
        // As duas metades do §5 são independentes, e é por isso que elas são
        // dois campos e não um: «o meu endereço pode ser dado a quem me serve»
        // não diz nada sobre «eu subo cópias para outras pessoas», e a
        // aritmética do §0 só cobra a segunda.
        let so_assiste = ConsentimentoDePar {
            pares_que_atende: 0,
            assiste_por_par: true,
        };
        assert!(so_assiste.assiste_por_par);
        assert!(!so_assiste.empresta_conexao());

        let so_empresta = ConsentimentoDePar {
            pares_que_atende: 1,
            assiste_por_par: false,
        };
        assert!(so_empresta.empresta_conexao());
        assert!(!so_empresta.assiste_por_par);
    }

    #[test]
    fn as_mensagens_do_caminho_entre_pares_atravessam_o_fio() {
        // Ida e volta pelo `postcard`, como as outras. O que este teste prende de
        // verdade é a **posição** das variantes: o `postcard` indexa variante por
        // posição, então acrescentar no meio troca o significado de todas as
        // seguintes para quem já está no ar.
        let emprestar = ClientMessage::EmprestarSubida {
            consentimento: ConsentimentoDePar {
                pares_que_atende: 1,
                assiste_por_par: true,
            },
            impressao: "a".repeat(64),
            locais: vec!["192.168.1.7:41234".parse().unwrap()],
        };
        assert_eq!(
            postcard::from_bytes::<ClientMessage>(&postcard::to_allocvec(&emprestar).unwrap())
                .unwrap(),
            emprestar
        );

        let falhou = ClientMessage::ParFalhou {
            screen: ScreenId(7),
            motivo: MotivoDeFalhaDePar::ImpressaoNaoBate,
        };
        assert_eq!(
            postcard::from_bytes::<ClientMessage>(&postcard::to_allocvec(&falhou).unwrap())
                .unwrap(),
            falhou
        );

        let sirva = ServerMessage::SirvaTelaPara {
            screen: ScreenId(7),
            enderecos: vec!["203.0.113.9:8383".parse().unwrap()],
            impressao: "b".repeat(64),
        };
        assert_eq!(
            postcard::from_bytes::<ServerMessage>(&postcard::to_allocvec(&sirva).unwrap()).unwrap(),
            sirva
        );

        let assista = ServerMessage::AssistaTelaPor {
            screen: ScreenId(7),
            enderecos: vec!["203.0.113.9:8383".parse().unwrap()],
            impressao: "b".repeat(64),
        };
        assert_eq!(
            postcard::from_bytes::<ServerMessage>(&postcard::to_allocvec(&assista).unwrap())
                .unwrap(),
            assista
        );
    }

    #[test]
    fn the_version_byte_comes_first() {
        // specs/02-protocolo.md: "the first byte of every control frame is the
        // protocol version". Asserted at the byte level, because a round-trip
        // test alone would pass with the version anywhere.
        let frame = encode(&hello()).unwrap();
        assert_eq!(frame.first(), Some(&PROTOCOL_VERSION));
    }

    /// A última release publicada, como ela lê o byte 0: a tag, o número que
    /// ela fala e quantos números abaixo dele ela ainda lê.
    ///
    /// **v0.16.0**, publicada em 24/10/2026 do commit `8faa3379b`, conferida
    /// pela API de releases como manda o `CLAUDE.md`. No `version.rs` daquele
    /// commit, `PROTOCOL_VERSION = 9` e `VERSAO_MINIMA = 9` (`:144`, `:198`): a
    /// faixa dela é `[9, 9]`, então ela lê só o 9 no byte 0 e recusa o resto
    /// antes de olhar o corpo (`confere_o_carimbo`, `:313-327`). O terceiro
    /// número é 0 por isso.
    ///
    /// **Esta linha ficou em `v0.15.1` depois de a v0.16.0 sair**, e o guarda
    /// mediu contra a 0.15 até 24/10/2026. Antes disso já tinha ficado em 3 —
    /// o da `v0.10.5-1` — até 08/10/2026, e com ele passava sem medir nada.
    /// Quem publicar uma versão de servidor nova atualiza esta linha (ADR 0058).
    const PUBLICADA: (&str, u8, u8) = ("v0.16.0", 9, 0);

    /// Se a publicada lê um quadro carimbado com `carimbo`.
    fn a_publicada_le(carimbo: u8) -> bool {
        let (_, protocolo, janela) = PUBLICADA;
        (protocolo.saturating_sub(janela)..=protocolo).contains(&carimbo)
    }

    /// **A publicada ou é da mesma linha desta build e a lê, ou é de outra
    /// linha e lê a recusa dela.**
    ///
    /// Os dois lados que o carimbo decide, medidos contra a release de verdade:
    ///
    /// - **mesma linha** (quando a publicada for uma 1.x): o `Hello` desta build
    ///   sai carimbado com a mínima, e a publicada tem de lê-lo — é o «1.x nunca
    ///   quebra o fio» do ADR 0058 do lado de quem já está em campo;
    /// - **outra linha, de antes da 1.0** (até 24/10/2026, com a v0.15.1): a
    ///   publicada **não** lê o `Hello` desta build, e **lê** a recusa que esta
    ///   build manda a ela, `[8, 11, 0]`, como `Disconnecting { Incompatible }`;
    /// - **outra linha, da 1 em diante** (hoje, com a v0.16.0 e a linha 2): a
    ///   publicada não lê o `Hello`, e a recusa sai com o número **desta**
    ///   build, acima da faixa dela. Uma 0.16 lê esse byte 0 antes do corpo e
    ///   o diz como `ConnectError::OutraLinha`, com `mais_nova` (o `linha_de`
    ///   dela dá `Posterior` para todo número acima de 9) — e não como «não foi
    ///   possível alcançar».
    ///
    /// **O que este guarda não mede, dito por inteiro** (ADR 0063): a linha 2
    /// fala WebRTC e a 0.16 só QUIC, e não há recusador `seele/1`. Nenhuma 0.16
    /// chega a receber estes três bytes; quem avisa as duas pontas é o `v=` do
    /// link, a magia do ENC/3 e o launcher. O guarda prende os bytes da recusa
    /// para o dia em que duas linhas dividirem um transporte de novo.
    ///
    /// Os testes de ida e volta não medem nada disso: neles as duas pontas são
    /// o mesmo codec. Esta conta é sobre o codec da publicada, escrito como os
    /// três números dele.
    #[test]
    fn a_publicada_ou_e_da_mesma_linha_ou_le_a_recusa_desta_build() {
        use crate::version::{linha_de, PRIMEIRO_DA_LINHA_UM, VERSAO_MINIMA};

        let (tag, protocolo, _) = PUBLICADA;
        let carimbo_do_hello = encode_em(VERSAO_MINIMA, &hello()).unwrap()[0];
        assert_eq!(
            carimbo_do_hello, VERSAO_MINIMA,
            "o Hello sai com a mínima desta build"
        );

        if linha_de(protocolo) == linha_de(PROTOCOL_VERSION) {
            assert!(
                a_publicada_le(carimbo_do_hello),
                "{tag} é da mesma linha e não lê o Hello desta build: o fio quebrou"
            );
        } else {
            assert!(
                !a_publicada_le(carimbo_do_hello),
                "{tag} é de outra linha e leria o Hello desta build: a quebra \
                 decidida não aconteceu, ou a linha de {protocolo} está errada"
            );
            let recusa = recusa_por_versao(protocolo);
            if protocolo < PRIMEIRO_DA_LINHA_UM {
                assert!(
                    a_publicada_le(recusa[0]),
                    "{tag} não lê o carimbo da recusa que esta build manda a ela"
                );
            } else {
                assert!(
                    recusa[0] > protocolo && !a_publicada_le(recusa[0]),
                    "{tag} é da linha 1 em diante e precisa ver, no byte 0 da \
                     recusa, um número acima do dela: é ele que vira «mais nova»"
                );
            }
            // Em `54f542f`, `Disconnecting` é o ordinal 11 de `ServerMessage` e
            // `Incompatible` é o 0 de `DisconnectReason`: os dois existem
            // desde a 0.11, e o ADR 0058 os congela.
            assert_eq!(
                recusa[1..],
                [11, 0],
                "{tag} leria outra coisa no lugar de Disconnecting{{Incompatible}}"
            );
        }
    }

    #[test]
    fn a_foreign_version_is_refused_before_the_body_is_read() {
        let mut frame = encode(&hello()).unwrap();
        frame[0] = PROTOCOL_VERSION.wrapping_add(9);
        assert!(matches!(
            decode::<ClientMessage>(&frame),
            Err(ControlError::UnsupportedVersion { .. })
        ));
    }

    #[test]
    fn an_empty_frame_is_rejected() {
        assert_eq!(decode::<ClientMessage>(&[]), Err(ControlError::Empty));
    }

    #[test]
    fn an_oversized_frame_is_rejected_before_allocating() {
        // specs/08-seguranca.md: size-limited before allocating.
        let frame = vec![PROTOCOL_VERSION; MAX_FRAME_LEN + 1];
        assert!(matches!(
            decode::<ClientMessage>(&frame),
            Err(ControlError::TooLong { .. })
        ));
    }

    #[test]
    fn an_oversized_body_is_refused_in_both_directions() {
        // Enforced on the way out so we cannot send one, and on the way in so a
        // peer cannot skip the check by hand-rolling a frame.
        let long = ClientMessage::SendMessage {
            channel: ChannelId(1),
            body: "x".repeat(MAX_BODY_LEN + 1),
            replies_to: None,
            client_message_id: ClientMessageId(1),
        };
        assert!(matches!(
            encode(&long),
            Err(ControlError::FieldTooLong { field: "body", .. })
        ));

        // Now build the frame anyway, the way a hostile peer would.
        let mut frame = vec![PROTOCOL_VERSION];
        frame = postcard::to_extend(&long, frame).unwrap();
        assert!(matches!(
            decode::<ClientMessage>(&frame),
            Err(ControlError::FieldTooLong { field: "body", .. })
        ));
    }

    #[test]
    fn an_oversized_nickname_is_refused() {
        let long = ClientMessage::Hello {
            join_secret: None,
            faixa: crate::version::FAIXA,
            client: "connection".into(),
            nickname: "n".repeat(MAX_NICKNAME_LEN + 1),
            public_key: vec![7; PUBLIC_KEY_LEN],
            material_e2ee: None,
            apis_de_mod: Vec::new(),
        };
        assert!(matches!(
            encode(&long),
            Err(ControlError::FieldTooLong {
                field: "nickname",
                ..
            })
        ));
    }

    #[test]
    fn the_session_carries_the_ssrc() {
        // Gap G1. Without this a client cannot learn its own media source, and
        // specs/02-protocolo.md's "resolve ssrc to person from the control
        // channel" has nothing to resolve from.
        let frame = encode(&session()).unwrap();
        let ServerMessage::Session { ssrc, .. } = decode::<ServerMessage>(&frame).unwrap() else {
            panic!("not a session");
        };
        assert_eq!(ssrc, Ssrc(0xABCD));
    }

    #[test]
    fn a_joining_person_carries_their_ssrc() {
        // The other half of gap G1: the mapping for everybody else.
        let joined = ServerMessage::PersonJoined {
            voice_room: VoiceRoomId(1),
            profile: PersonProfile {
                id: PersonId(2),
                nickname: "rafael".into(),
                roles: vec![RoleId(1)],
                material_e2ee: None,
            },
            ssrc: Ssrc(99),
        };
        let frame = encode(&joined).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), joined);
    }

    #[test]
    fn person_state_carries_both_mute_controls() {
        // Gap G8. specs/07-estetica.md defines "Isolamento total" and
        // specs/06-clientes-gui.md binds it to a key, but nothing carried it, so
        // a roster could not show who was not listening.
        let state = ServerMessage::PersonState(PersonState {
            person: PersonId(1),
            muted: true,
            total_isolation: true,
            speaking: false,
            presence: Presence::Available,
            signal: 94,
        });
        let frame = encode(&state).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), state);
    }

    #[test]
    fn sending_a_message_carries_its_idempotency_key() {
        // Gap G9. specs/02-protocolo.md calls the send idempotent by
        // client_msg_id while leaving the field out of the payload. A retry
        // after a lost acknowledgement posts twice without it.
        let send = ClientMessage::SendMessage {
            channel: ChannelId(1),
            body: "verificando harmônicos".into(),
            replies_to: None,
            client_message_id: ClientMessageId(0xFEED),
        };
        let frame = encode(&send).unwrap();
        assert_eq!(decode::<ClientMessage>(&frame).unwrap(), send);
    }

    #[test]
    fn a_control_frame_stays_small() {
        // The control stream shares a connection with voice datagrams. A
        // handshake that needed several kilobytes would be a design smell.
        //
        // O teto era 64 e o `Hello` deste teste tinha 62 bytes. O Servidor 1.0
        // somou dois: a faixa ocupa um byte a mais que o `version` de antes, e
        // o assento do E2EE vazio é um `None`, outro byte. Medido em 64, e o
        // teto foi para 128 — a pergunta deste teste é «quilobytes?», e não
        // «um byte a mais?».
        assert!(encode(&hello()).unwrap().len() < 128);
        assert!(encode(&session()).unwrap().len() < 256);
    }

    #[test]
    fn the_session_says_what_this_person_may_do() {
        // `roles` is the server's catalogue; nothing ever said which of them this
        // connection holds. Without this field a shell has no honest way to
        // decide whether to offer a control at all, and the only alternative is
        // to offer everything and let the server refuse — which teaches people
        // that half the buttons do nothing.
        let frame = encode(&session()).unwrap();
        let ServerMessage::Session { permissions, .. } = decode::<ServerMessage>(&frame).unwrap()
        else {
            panic!("not a session");
        };
        assert_eq!(
            permissions,
            vec![Permission::EnterVoiceRoom, Permission::Speak]
        );
    }

    #[test]
    fn the_room_making_verbs_round_trip() {
        for message in [
            ClientMessage::CreateVoiceRoom {
                name: "SALA-02 SALA DOS FUNDOS".into(),
                limit: 8,
                channel: Some(ChannelId(1)),
            },
            ClientMessage::CreateChannel {
                name: "planejamento".into(),
            },
            ClientMessage::RenameVoiceRoom {
                voice_room: VoiceRoomId(2),
                name: "SALA-02 CENTRAL".into(),
            },
            ClientMessage::RenameChannel {
                channel: ChannelId(3),
                name: "avisos".into(),
            },
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ClientMessage>(&frame).unwrap(), message);
        }
    }

    #[test]
    fn the_room_making_announcements_round_trip() {
        for message in [
            ServerMessage::VoiceRoomCreated {
                voice_room: VoiceRoomInfo {
                    id: VoiceRoomId(2),
                    name: "SALA-02 SALA DOS FUNDOS".into(),
                    limit: 8,
                    password_required: false,
                    channel: Some(ChannelId(1)),
                },
            },
            ServerMessage::ChannelCreated {
                channel: ChannelInfo {
                    id: ChannelId(3),
                    name: "planejamento".into(),
                },
            },
            ServerMessage::VoiceRoomRenamed {
                voice_room: VoiceRoomId(2),
                name: "SALA-02 CENTRAL".into(),
            },
            ServerMessage::ChannelRenamed {
                channel: ChannelId(3),
                name: "avisos".into(),
            },
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), message);
        }
    }

    #[test]
    fn a_room_with_no_name_is_refused_in_both_directions() {
        // A blank name draws a row in the channel list with nothing in it: a
        // thing the shell paints, the person clicks, and nobody can name out
        // loud. Whitespace counts as blank — " " is not a name, it is a name
        // somebody forgot to type.
        for blank in ["", " ", "\t\n  "] {
            let ask = ClientMessage::CreateVoiceRoom {
                name: blank.into(),
                limit: 8,
                channel: None,
            };
            assert!(
                matches!(
                    encode(&ask),
                    Err(ControlError::FieldOutOfRange { field: "name" })
                ),
                "accepted a voice room named {blank:?}"
            );

            // And now the way a hostile peer would build it, skipping the
            // encoder entirely.
            let mut frame = vec![PROTOCOL_VERSION];
            frame = postcard::to_extend(&ask, frame).unwrap();
            assert!(
                matches!(
                    decode::<ClientMessage>(&frame),
                    Err(ControlError::FieldOutOfRange { field: "name" })
                ),
                "accepted a hand-rolled voice room named {blank:?}"
            );
        }
    }

    #[test]
    fn an_oversized_room_name_is_refused() {
        let long = ClientMessage::CreateChannel {
            name: "n".repeat(MAX_CHANNEL_NAME_LEN + 1),
        };
        assert!(matches!(
            encode(&long),
            Err(ControlError::FieldTooLong { field: "name", .. })
        ));
        // Exactly at the limit is a name, not an overflow.
        assert!(encode(&ClientMessage::CreateChannel {
            name: "n".repeat(MAX_CHANNEL_NAME_LEN),
        })
        .is_ok());
    }

    #[test]
    fn a_voice_room_that_holds_nobody_or_everybody_is_refused() {
        // Zero is far more often a field left at its default than a decision,
        // and a room nobody may enter is not a room. The ceiling stops a u16 of
        // 65 535 being written into a server sized for fifty.
        for limit in [0, MAX_VOICE_ROOM_LIMIT + 1, u16::MAX] {
            let ask = ClientMessage::CreateVoiceRoom {
                name: "SALA-02".into(),
                limit,
                channel: None,
            };
            assert!(
                matches!(
                    encode(&ask),
                    Err(ControlError::FieldOutOfRange { field: "limit" })
                ),
                "accepted a voice room for {limit} people"
            );

            let mut frame = vec![PROTOCOL_VERSION];
            frame = postcard::to_extend(&ask, frame).unwrap();
            assert!(
                matches!(
                    decode::<ClientMessage>(&frame),
                    Err(ControlError::FieldOutOfRange { field: "limit" })
                ),
                "accepted a hand-rolled voice room for {limit} people"
            );
        }

        for limit in [1, MAX_VOICE_ROOM_LIMIT] {
            assert!(
                encode(&ClientMessage::CreateVoiceRoom {
                    name: "SALA-02".into(),
                    limit,
                    channel: None,
                })
                .is_ok(),
                "refused a voice room for {limit} people"
            );
        }
    }

    #[test]
    fn a_blank_name_never_leaves_the_server_inside_a_session() {
        // The tree on the way out gets the same bound the verb enforces on the
        // way in. A row written straight into the database by hand must not
        // reach a shell that has no sentence for it.
        let ServerMessage::Session {
            id,
            person,
            ssrc,
            server,
            channels,
            roles,
            permissions,
            ..
        } = session()
        else {
            panic!("not a session");
        };
        let blank = ServerMessage::Session {
            id,
            person,
            ssrc,
            server,
            voice_rooms: vec![VoiceRoomInfo {
                id: VoiceRoomId(9),
                name: "   ".into(),
                limit: 4,
                password_required: false,
                channel: None,
            }],
            channels,
            roles,
            permissions,
        };
        assert!(matches!(
            encode(&blank),
            Err(ControlError::FieldOutOfRange { field: "name" })
        ));
    }

    // ---- moderation ----

    #[test]
    fn the_moderation_verbs_round_trip() {
        for message in [
            ClientMessage::KickPerson {
                person: PersonId(42),
            },
            ClientMessage::BanPerson {
                person: PersonId(42),
                reason: Some("inundou a Linha".into()),
                expires_at: Some(1_700_000_000),
            },
            ClientMessage::BanPerson {
                person: PersonId(42),
                reason: None,
                expires_at: None,
            },
            ClientMessage::RemoveMessage {
                message: MessageId(9),
            },
            ClientMessage::MovePerson {
                person: PersonId(42),
                voice_room: VoiceRoomId(2),
            },
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ClientMessage>(&frame).unwrap(), message);
        }
    }

    #[test]
    fn the_doorkeeper_reasons_round_trip_and_do_not_read_as_an_older_one() {
        // ADR 0030. The round trip is the cheap half; the ordinals below are the
        // half that matters.
        //
        // `postcard` writes an enum variant as its position, so a build one
        // protocol version older reads byte 12 as whatever *it* has at 12. The
        // two new reasons are appended, so an older build has nothing there and
        // refuses the frame — which is the contract. What would break it is
        // somebody inserting a variant above them to keep the list tidy: the
        // reason a peer was told is «you fell behind» would silently become
        // «the host said no», and neither end would report anything.
        //
        // Asserting the numbers rather than only the round trip is what makes
        // that visible, because a round trip is self-referential: encode and
        // decode move together, and a shifted list round-trips perfectly.
        for (reason, ordinal) in [
            (DisconnectReason::AdmissionPending, 12_u8),
            (DisconnectReason::AdmissionDenied, 13_u8),
        ] {
            let message = ServerMessage::Disconnecting { reason };
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), message);

            let bare: Vec<u8> = postcard::to_extend(&reason, Vec::new()).unwrap();
            assert_eq!(
                bare.as_slice(),
                &[ordinal],
                "{reason:?} no longer sits where it was appended, so every peer \
                 one version older now reads it as a different reason"
            );
        }

        // And the neighbour that was last before them has not moved either.
        assert_eq!(
            postcard::to_extend(&DisconnectReason::FellBehind, Vec::new()).unwrap(),
            vec![11_u8]
        );
    }

    #[test]
    fn being_moved_round_trips() {
        // The one moderation verb that needed an announcement of its own. A
        // kick and a ban end in `Disconnecting`, a removal is
        // `MessageRemoved`; only "you are somewhere else now" had nothing that
        // could say it, because a client sets its own voice room on the way out.
        let moved = ServerMessage::MovedToVoiceRoom {
            voice_room: VoiceRoomId(3),
        };
        let frame = encode(&moved).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), moved);
    }

    #[test]
    fn an_oversized_ban_reason_is_refused_in_both_directions() {
        // The operator's own words are still a bounded field. Enforced on the
        // way out so we cannot send one, and on the way in so a peer cannot
        // skip the check by hand-rolling a frame — the same pair every other
        // text field gets.
        let long = ClientMessage::BanPerson {
            person: PersonId(1),
            reason: Some("x".repeat(MAX_ALERT_TEXT_LEN + 1)),
            expires_at: None,
        };
        assert!(matches!(
            encode(&long),
            Err(ControlError::FieldTooLong {
                field: "reason",
                ..
            })
        ));

        let mut frame = vec![PROTOCOL_VERSION];
        frame = postcard::to_extend(&long, frame).unwrap();
        assert!(matches!(
            decode::<ClientMessage>(&frame),
            Err(ControlError::FieldTooLong {
                field: "reason",
                ..
            })
        ));
    }

    #[test]
    fn moderation_asks_for_a_person_and_never_for_a_sentence() {
        // specs/02-protocolo.md: no free-form string reaches the interface. A
        // kick that carried "why" as text would be a second error language
        // growing beside the enumerated one, written by whoever is angriest.
        // The one string here is the ban's operator note, which never leaves
        // the server — the person barred meets `DisconnectReason::Banned` and
        // nothing else.
        let frame = encode(&ClientMessage::KickPerson {
            person: PersonId(42),
        })
        .unwrap();
        assert!(
            frame.len() < 32,
            "a kick got big enough to be carrying prose: {} bytes",
            frame.len()
        );
    }

    // ---- unmaking a room ----

    #[test]
    fn the_deleting_verbs_round_trip() {
        for message in [
            ClientMessage::DeleteVoiceRoom {
                voice_room: VoiceRoomId(2),
            },
            ClientMessage::DeleteChannel {
                channel: ChannelId(7),
            },
            ClientMessage::WeighChannel {
                channel: ChannelId(7),
            },
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ClientMessage>(&frame).unwrap(), message);
        }
    }

    #[test]
    fn the_weight_of_a_line_survives_the_wire_exactly() {
        // Exactly, and that is the whole test: these three numbers are the
        // sentence a person reads before destroying something that no screen of
        // this product brings back. A count that arrives one off, or a date that
        // arrives as a default because `None` was flattened somewhere, produces
        // a confirmation that lies with total confidence.
        for weighed in [
            ServerMessage::ChannelWeighed {
                channel: ChannelId(7),
                messages: 1_847,
                authors: 6,
                oldest_at_seconds: Some(1_678_600_000),
            },
            // The empty Channel, which is the case with no date to give.
            ServerMessage::ChannelWeighed {
                channel: ChannelId(7),
                messages: 0,
                authors: 0,
                oldest_at_seconds: None,
            },
        ] {
            let frame = encode(&weighed).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), weighed);
        }
    }

    #[test]
    fn a_destroyed_room_is_announced_by_identifier_and_nothing_else() {
        // Unlike `VoiceRoomCreated`, which carries the whole row: there is no row
        // any more, and everything a client needs to stop drawing the room it
        // already has. A frame carrying the name of a room that no longer
        // exists would be inviting some shell to keep it.
        for gone in [
            ServerMessage::VoiceRoomDeleted {
                voice_room: VoiceRoomId(2),
            },
            ServerMessage::ChannelDeleted {
                channel: ChannelId(7),
            },
        ] {
            let frame = encode(&gone).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), gone);
            assert!(
                frame.len() < 16,
                "a deletion announcement got big enough to be carrying a room: {} bytes",
                frame.len()
            );
        }
    }

    #[test]
    fn being_turned_out_of_a_room_has_its_own_reason_for_each_kind() {
        // Two reasons and not one, because they are two sentences: the room you
        // were speaking in is gone, and the conversation you were reading was
        // destroyed. A shell handed one reason for both writes the vaguer of the
        // two, which is the shape `OperatorNotice` already has and the reason
        // neither of these is it.
        let voice_room = ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::VoiceRoomDeleted,
            operator_text: None,
        };
        let channel = ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::ChannelDeleted,
            operator_text: None,
        };
        // And the refusal of the last voice room is a third sentence, not either of
        // these two: "make another room first" is not "the room is gone".
        let ultimo = ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::LastVoiceRoom,
            operator_text: None,
        };
        assert_ne!(voice_room, channel);
        assert_ne!(voice_room, ultimo);
        assert_ne!(channel, ultimo);
        for alert in [voice_room, channel, ultimo] {
            let frame = encode(&alert).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), alert);
        }
    }

    proptest! {
        /// The parser is the untrusted-input surface. Totality first.
        #[test]
        fn decoding_arbitrary_bytes_never_panics(bytes: Vec<u8>) {
            let _ = decode::<ClientMessage>(&bytes);
            let _ = decode::<ServerMessage>(&bytes);
        }

        /// A frame with the right version but random body must be rejected
        /// cleanly rather than producing a plausible message.
        #[test]
        fn a_correct_version_does_not_excuse_a_bad_body(body: Vec<u8>) {
            let mut frame = vec![PROTOCOL_VERSION];
            frame.extend_from_slice(&body);
            if let Ok(message) = decode::<ClientMessage>(&frame) {
                // Anything accepted must survive a re-encode unchanged.
                prop_assert_eq!(decode::<ClientMessage>(&encode(&message).unwrap()).unwrap(), message);
            }
        }

        /// Round-trip over the whole shape of a message that carries text.
        #[test]
        fn text_messages_round_trip(
            body in ".{0,200}",
            channel: u32,
            id: u64,
        ) {
            let send = ClientMessage::SendMessage {
                channel: ChannelId(channel),
                body,
                replies_to: None,
                client_message_id: ClientMessageId(id),
            };
            let frame = encode(&send).unwrap();
            prop_assert_eq!(decode::<ClientMessage>(&frame).unwrap(), send);
        }
    }
}

#[cfg(test)]
mod numeric_tests {
    use super::*;

    fn telemetry(rtt: f32, jitter: f32, loss: f32) -> ServerMessage {
        ServerMessage::Telemetry(Telemetry {
            rtt_ms: Some(rtt),
            jitter_ms: Some(jitter),
            loss_fraction: Some(loss),
            subsystems: vec![(Subsystem::Permissions, SubsystemHealth::Nominal)],
        })
    }

    /// **Não medido viaja como não medido** (linha 2): nem zero, nem `NaN`.
    #[test]
    fn o_que_nao_foi_medido_vai_como_none_e_volta_como_none() {
        let sem_medida = ServerMessage::Telemetry(Telemetry {
            rtt_ms: None,
            jitter_ms: None,
            loss_fraction: None,
            subsystems: Vec::new(),
        });
        let frame = encode(&sem_medida).unwrap();
        let ServerMessage::Telemetry(lida) = decode::<ServerMessage>(&frame).unwrap() else {
            panic!("outra mensagem");
        };
        assert_eq!(
            (lida.rtt_ms, lida.jitter_ms, lida.loss_fraction),
            (None, None, None)
        );
    }

    #[test]
    fn sane_telemetry_round_trips() {
        let good = telemetry(38.0, 12.0, 0.002);
        let frame = encode(&good).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), good);
    }

    #[test]
    fn a_nan_never_reaches_the_sync_ratio() {
        // Found by fuzzing on the first run. specs/02-protocolo.md derives the
        // Sync Ratio from these three numbers, and every comparison against NaN
        // is false — so the bands in specs/07-estetica.md would not error,
        // they would quietly pick the wrong colour.
        for message in [
            telemetry(f32::NAN, 12.0, 0.0),
            telemetry(38.0, f32::NAN, 0.0),
            telemetry(38.0, 12.0, f32::NAN),
        ] {
            assert!(matches!(
                encode(&message),
                Err(ControlError::FieldOutOfRange { .. })
            ));
        }
    }

    #[test]
    fn infinities_are_refused_too() {
        for value in [f32::INFINITY, f32::NEG_INFINITY] {
            assert!(matches!(
                encode(&telemetry(value, 0.0, 0.0)),
                Err(ControlError::FieldOutOfRange { .. })
            ));
        }
    }

    #[test]
    fn negative_and_impossible_readings_are_refused() {
        assert!(encode(&telemetry(-1.0, 0.0, 0.0)).is_err(), "negative rtt");
        assert!(
            encode(&telemetry(0.0, -1.0, 0.0)).is_err(),
            "negative jitter"
        );
        assert!(
            encode(&telemetry(0.0, 0.0, 1.5)).is_err(),
            "loss above 100%"
        );
        assert!(encode(&telemetry(0.0, 0.0, -0.1)).is_err(), "negative loss");
    }

    #[test]
    fn a_hostile_peer_cannot_smuggle_a_nan_past_the_encoder() {
        // The check has to be on the way in as well, or a hand-rolled frame
        // walks straight through.
        let hostile = Telemetry {
            rtt_ms: Some(f32::NAN),
            jitter_ms: Some(0.0),
            loss_fraction: Some(0.0),
            subsystems: Vec::new(),
        };
        let mut frame = vec![PROTOCOL_VERSION];
        frame = postcard::to_extend(&ServerMessage::Telemetry(hostile), frame).unwrap();
        assert!(matches!(
            decode::<ServerMessage>(&frame),
            Err(ControlError::FieldOutOfRange { .. })
        ));
    }

    #[test]
    fn a_sync_ratio_above_one_hundred_is_refused() {
        // specs/02-protocolo.md puts it on a 0-100 scale; a u8 holds more, and
        // no band in specs/07 covers 200.
        let state = ServerMessage::PersonState(PersonState {
            person: PersonId(1),
            muted: false,
            total_isolation: false,
            speaking: true,
            presence: Presence::Available,
            signal: 200,
        });
        assert!(matches!(
            encode(&state),
            Err(ControlError::FieldOutOfRange { field: "signal" })
        ));
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn a_hello_without_a_real_key_is_refused() {
        // The handshake answers Hello with a nonce and then verifies a signature.
        // A key of the wrong length cannot verify anything, and finding that out
        // at signature-check time means the server has already done work for a
        // peer that was never going to succeed.
        for len in [0, 16, 31, 33, 64] {
            let hello = ClientMessage::Hello {
                join_secret: None,
                faixa: crate::version::FAIXA,
                client: "connection".into(),
                nickname: "marcela".into(),
                public_key: vec![0; len],
                material_e2ee: None,
                apis_de_mod: Vec::new(),
            };
            assert!(
                matches!(
                    encode(&hello),
                    Err(ControlError::FieldOutOfRange {
                        field: "public_key"
                    })
                ),
                "accepted a {len}-byte public key"
            );
        }
    }

    #[test]
    fn a_thirty_two_byte_key_is_accepted() {
        let hello = ClientMessage::Hello {
            join_secret: None,
            faixa: crate::version::FAIXA,
            client: "connection".into(),
            nickname: "marcela".into(),
            public_key: vec![9; PUBLIC_KEY_LEN],
            material_e2ee: None,
            apis_de_mod: Vec::new(),
        };
        let frame = encode(&hello).unwrap();
        assert_eq!(decode::<ClientMessage>(&frame).unwrap(), hello);
    }
}

/// What an icon has to be to cross this protocol.
///
/// Its own module because these are the bounds that decide whether a stranger
/// may put bytes on a machine somebody runs at home, and a bound with no test
/// is a comment.
#[cfg(test)]
mod icon_tests {
    use super::*;

    /// A PNG of `side` × `side`, with `filler` bytes of body after the header.
    ///
    /// Hand-built rather than encoded by a library: what is under test is the
    /// **header check**, and a real encoder would refuse to produce the two
    /// cases that matter most — the twenty-thousand-pixel side and the file
    /// that stops in the middle of `IHDR`.
    fn png(side: u32, filler: usize) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(&13_u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&side.to_be_bytes());
        bytes.extend_from_slice(&side.to_be_bytes());
        bytes.extend(std::iter::repeat_n(0_u8, filler));
        bytes
    }

    #[test]
    fn an_icon_round_trips_in_both_directions() {
        let set = ClientMessage::SetServerIcon {
            icon: Some(png(128, 64)),
        };
        let frame = encode(&set).unwrap();
        assert_eq!(decode::<ClientMessage>(&frame).unwrap(), set);

        let announced = ServerMessage::ServerIconChanged {
            icon: Some(png(128, 64)),
        };
        let frame = encode(&announced).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), announced);
    }

    #[test]
    fn having_no_icon_is_a_value_and_not_a_refusal() {
        // `None` is how an operator takes the picture down, and it is also what
        // every session is told when the server has none. If this were refused,
        // a client reconnecting into a server whose icon was removed while it was
        // away would go on drawing the old one until it restarted.
        let none = ServerMessage::ServerIconChanged { icon: None };
        let frame = encode(&none).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), none);
    }

    #[test]
    fn an_icon_over_the_ceiling_is_refused_in_both_directions() {
        // On the way out so we cannot send one, and on the way in so a peer
        // cannot skip the check by hand-rolling a frame — the rule
        // `an_oversized_body_is_refused_in_both_directions` already states.
        let fat = ClientMessage::SetServerIcon {
            icon: Some(png(128, MAX_SERVER_ICON_LEN)),
        };
        assert!(matches!(
            encode(&fat),
            Err(ControlError::FieldTooLong { field: "icon", .. })
        ));

        let mut frame = vec![PROTOCOL_VERSION];
        frame = postcard::to_extend(&fat, frame).unwrap();
        assert!(matches!(
            decode::<ClientMessage>(&frame),
            Err(ControlError::FieldTooLong { field: "icon", .. })
        ));
    }

    #[test]
    fn an_icon_at_the_ceiling_still_leaves_the_frame_with_room_to_spare() {
        // The reason the ceiling is 8 KiB and not the 16 KiB of ADR 0032: at
        // the cap the two refusals would be the same event, and an icon would
        // be able to be the thing that makes a control frame unsendable. A
        // kibibyte is far more than the handful of bytes postcard adds — it is
        // there so that raising the ceiling towards the cap trips this test
        // rather than a stranger's connection.
        let biggest = ClientMessage::SetServerIcon {
            icon: Some(png(256, MAX_SERVER_ICON_LEN - 24)),
        };
        let frame = encode(&biggest).unwrap();
        assert!(
            frame.len() + 1024 <= MAX_FRAME_LEN,
            "an icon at the ceiling fills {} of the {MAX_FRAME_LEN}-byte frame; \
             the headroom that keeps «icon too big» and «frame too big» apart is gone",
            frame.len()
        );
    }

    #[test]
    fn a_picture_that_is_not_a_png_is_refused() {
        // The two that would hurt, by their own first bytes: a GIF, which
        // `specs/07-estetica.md` would have animating in a badge, and an
        // SVG, which is a document with script in it rather than a picture.
        // Plus an empty one, which is neither and arrives as a truncated file.
        for pretender in [
            b"GIF89a".to_vec(),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
            b"\xff\xd8\xff\xe0JFIF".to_vec(),
            Vec::new(),
        ] {
            let set = ClientMessage::SetServerIcon {
                icon: Some(pretender.clone()),
            };
            assert!(
                matches!(
                    encode(&set),
                    Err(ControlError::FieldOutOfRange { field: "icon" })
                ),
                "accepted {} bytes that are not a PNG",
                pretender.len()
            );
        }
    }

    #[test]
    fn a_small_file_declaring_an_enormous_picture_is_refused() {
        // The check the byte ceiling cannot make. PNG compresses uniform colour
        // to almost nothing, so a few hundred bytes can declare 20 000 × 20 000
        // — 1.6 GB the moment anything decodes it. The bytes are small; the
        // picture is not, and it is the picture that kills the machine drawing
        // it.
        let bomb = ClientMessage::SetServerIcon {
            icon: Some(png(20_000, 128)),
        };
        assert!(matches!(
            encode(&bomb),
            Err(ControlError::FieldOutOfRange { field: "icon" })
        ));
    }

    #[test]
    fn a_side_of_zero_is_refused() {
        let flat = ClientMessage::SetServerIcon {
            icon: Some(png(0, 128)),
        };
        assert!(matches!(
            encode(&flat),
            Err(ControlError::FieldOutOfRange { field: "icon" })
        ));
    }

    #[test]
    fn a_png_that_stops_inside_its_own_header_is_refused_and_does_not_panic() {
        // `specs/08-seguranca.md` names this surface for fuzzing: a malformed
        // frame must be a refusal, never a panicking indexation, or a truncated
        // upload is a way to stop a server.
        let whole = png(64, 0);
        for cut in 0..whole.len() {
            let set = ClientMessage::SetServerIcon {
                icon: Some(whole.get(..cut).unwrap_or_default().to_vec()),
            };
            assert!(
                matches!(
                    encode(&set),
                    Err(ControlError::FieldOutOfRange { field: "icon" })
                ),
                "a PNG cut at {cut} bytes was accepted"
            );
        }
    }

    #[test]
    fn a_server_name_is_bounded_at_both_ends() {
        // The upper bound is what `Session` already carries the name under; the
        // lower one is `check_name`'s, and it is the half that is easy to leave
        // out — a header with nothing in it is a thing nobody can refer to out
        // loud.
        for blank in ["", "   ", "\t\n"] {
            assert!(
                matches!(
                    encode(&ClientMessage::RenameServer { name: blank.into() }),
                    Err(ControlError::FieldOutOfRange { field: "name" })
                ),
                "a blank name was accepted: {blank:?}"
            );
        }

        assert!(matches!(
            encode(&ClientMessage::RenameServer {
                name: "n".repeat(MAX_CLIENT_NAME_LEN + 1),
            }),
            Err(ControlError::FieldTooLong { field: "name", .. })
        ));

        let ok = ClientMessage::RenameServer {
            name: "Casa".into(),
        };
        let frame = encode(&ok).unwrap();
        assert_eq!(decode::<ClientMessage>(&frame).unwrap(), ok);
    }

    #[test]
    fn a_blank_name_never_leaves_the_server_either() {
        // The same bound applied on the way out. A name that came from an older
        // build, or straight from somebody's `sqlite3` prompt, must not travel
        // further than one a client could have asked for.
        assert!(matches!(
            encode(&ServerMessage::ServerRenamed { name: "  ".into() }),
            Err(ControlError::FieldOutOfRange { field: "name" })
        ));
    }
}

/// O teto da tela do uso justo (protocolo 18): vai e volta, livre é tudo zero,
/// e nasce no 18.
#[cfg(test)]
mod teto_da_tela_tests {
    use super::*;

    #[test]
    fn o_teto_e_o_livre_vao_e_voltam() {
        for teto in [
            ServerMessage::TetoDaTela {
                altura: 720,
                quadros: 30,
                ate: 1_798_761_600,
            },
            ServerMessage::TetoDaTela {
                altura: 0,
                quadros: 0,
                ate: 0,
            },
        ] {
            let quadro = encode(&teto).unwrap();
            assert_eq!(decode::<ServerMessage>(&quadro).unwrap(), teto);
        }
    }

    #[test]
    fn o_que_nao_e_teto_nem_livre_e_recusado_nas_duas_direcoes() {
        for (altura, quadros, ate) in [
            (0, 30, 0),
            (0, 0, 5),
            (720, 0, 5),
            (720, 61, 5),
            (720, 30, 0),
            (1921, 30, 5),
        ] {
            let teto = ServerMessage::TetoDaTela {
                altura,
                quadros,
                ate,
            };
            let erro = ControlError::FieldOutOfRange {
                field: "teto_da_tela",
            };
            assert_eq!(encode(&teto), Err(erro.clone()), "{teto:?}");
            let mut quadro = vec![PROTOCOL_VERSION];
            quadro = postcard::to_extend(&teto, quadro).unwrap();
            assert_eq!(decode::<ServerMessage>(&quadro), Err(erro), "{teto:?}");
        }
    }

    #[test]
    fn o_teto_da_tela_nasce_no_18() {
        assert_eq!(
            crate::vocabulario::desde(&ServerMessage::TetoDaTela {
                altura: 0,
                quadros: 0,
                ate: 0,
            }),
            18
        );
    }
}

/// O selo do perfil (protocolo 18): vai e volta como veio, tem teto nos dois
/// sentidos, e nasce no 18.
#[cfg(test)]
mod selo_do_perfil_tests {
    use super::*;

    fn um_selo() -> String {
        crate::selo_do_perfil::SeloDoPerfil::novo(
            &[5; 32],
            crate::selo_do_perfil::TipoDoSelo::PremiumBeta,
            1_796_342_400,
        )
        .emitir(&ed25519_dalek::SigningKey::from_bytes(&[7; 32]))
    }

    #[test]
    fn o_selo_vai_e_volta_nos_dois_sentidos() {
        for selo in [Some(um_selo()), None] {
            let publicar = ClientMessage::PublicarSelo { selo: selo.clone() };
            assert_eq!(
                decode::<ClientMessage>(&encode(&publicar).unwrap()).unwrap(),
                publicar
            );
            let do_membro = ServerMessage::SeloDoMembro {
                pessoa: PersonId(9),
                selo,
            };
            assert_eq!(
                decode::<ServerMessage>(&encode(&do_membro).unwrap()).unwrap(),
                do_membro
            );
        }
    }

    #[test]
    fn um_selo_grande_demais_ou_vazio_e_recusado_nas_duas_direcoes() {
        let grande = "A".repeat(crate::selo_do_perfil::MAX_TRANSPORTE + 1);
        let publicar = ClientMessage::PublicarSelo {
            selo: Some(grande.clone()),
        };
        assert!(matches!(
            encode(&publicar),
            Err(ControlError::FieldTooLong { field: "selo", .. })
        ));
        let mut quadro = vec![PROTOCOL_VERSION];
        quadro = postcard::to_extend(&publicar, quadro).unwrap();
        assert!(matches!(
            decode::<ClientMessage>(&quadro),
            Err(ControlError::FieldTooLong { field: "selo", .. })
        ));
        let vazio = ServerMessage::SeloDoMembro {
            pessoa: PersonId(1),
            selo: Some(String::new()),
        };
        assert_eq!(
            encode(&vazio),
            Err(ControlError::FieldOutOfRange { field: "selo" })
        );
        // O teto é de forma: um texto que não é selo atravessa, e quem vê o
        // descarta ao conferir.
        let qualquer = ServerMessage::SeloDoMembro {
            pessoa: PersonId(1),
            selo: Some("nao-e-selo".into()),
        };
        assert!(encode(&qualquer).is_ok());
    }

    #[test]
    fn o_selo_nasce_no_18() {
        assert_eq!(
            crate::vocabulario::desde(&ServerMessage::SeloDoMembro {
                pessoa: PersonId(1),
                selo: None,
            }),
            18
        );
        assert_eq!(
            crate::vocabulario::desde_do_cliente(&ClientMessage::PublicarSelo { selo: None }),
            18
        );
    }
}

/// O ícone animado do servidor (protocolo 18): a referência vai e volta, o
/// teto é o da capa, e nasce no 18.
#[cfg(test)]
mod icone_animado_tests {
    use super::*;
    use crate::perfil::{ImagemDoPerfil, TipoDaImagem, TETO_DA_IMAGEM};

    fn imagem(bytes: u32) -> ImagemDoPerfil {
        ImagemDoPerfil {
            hash: [0x1C; 32],
            tipo: TipoDaImagem::Gif,
            bytes,
        }
    }

    #[test]
    fn a_referencia_vai_e_volta_e_none_e_valor() {
        for icone in [Some(imagem(220_000)), None] {
            let anuncio = ServerMessage::ServerIconImageChanged { icone };
            let quadro = encode(&anuncio).unwrap();
            assert_eq!(decode::<ServerMessage>(&quadro).unwrap(), anuncio);
            assert!(quadro.len() < 64, "o anúncio tem {} bytes", quadro.len());
        }
    }

    #[test]
    fn fora_do_teto_e_recusada_nas_duas_direcoes() {
        let teto = u32::try_from(TETO_DA_IMAGEM).unwrap();
        assert!(encode(&ServerMessage::ServerIconImageChanged {
            icone: Some(imagem(teto)),
        })
        .is_ok());
        for fora in [0, teto + 1] {
            let anuncio = ServerMessage::ServerIconImageChanged {
                icone: Some(imagem(fora)),
            };
            let recusa = ControlError::FieldOutOfRange {
                field: "icone_animado",
            };
            assert_eq!(encode(&anuncio).unwrap_err(), recusa);
            let mut quadro = vec![PROTOCOL_VERSION];
            quadro = postcard::to_extend(&anuncio, quadro).unwrap();
            assert_eq!(decode::<ServerMessage>(&quadro).unwrap_err(), recusa);
        }
    }

    #[test]
    fn o_pedido_do_fluxo_confere_o_teto_e_nasce_no_18() {
        use crate::volume::PedidoDeImagem;
        let teto = TETO_DA_IMAGEM as u64;
        let pedido = |bytes| PedidoDeImagem::EnviarAoIcone {
            png: [0x2D; 32],
            bytes,
        };
        assert!(pedido(teto).validate().is_ok());
        for fora in [0, teto + 1] {
            assert_eq!(
                pedido(fora).validate(),
                Err(ControlError::FieldOutOfRange {
                    field: "perfil_bytes"
                })
            );
        }
        assert_eq!(crate::vocabulario::desde_o_pedido_de_imagem(&pedido(1)), 18);
        assert_eq!(
            crate::vocabulario::desde_o_pedido_de_imagem(&PedidoDeImagem::LerDoIcone {
                hash: [0; 32]
            }),
            18
        );
        assert_eq!(
            crate::vocabulario::desde(&ServerMessage::ServerIconImageChanged { icone: None }),
            18
        );
    }
}

/// O banner do servidor (protocolo 18): a referência vai e volta, o teto é o
/// da capa, e o verbo de tirar não leva nada.
#[cfg(test)]
mod banner_tests {
    use super::*;
    use crate::perfil::{ImagemDoPerfil, TipoDaImagem, TETO_DA_IMAGEM};

    fn imagem(bytes: u32) -> ImagemDoPerfil {
        ImagemDoPerfil {
            hash: [0x5B; 32],
            tipo: TipoDaImagem::Gif,
            bytes,
        }
    }

    #[test]
    fn a_referencia_vai_e_volta_e_none_e_valor() {
        for banner in [Some(imagem(480_000)), None] {
            let anuncio = ServerMessage::ServerBannerChanged { banner };
            let quadro = encode(&anuncio).unwrap();
            assert_eq!(decode::<ServerMessage>(&quadro).unwrap(), anuncio);
        }
        let tirar = ClientMessage::RemoveServerBanner;
        assert_eq!(
            decode::<ClientMessage>(&encode(&tirar).unwrap()).unwrap(),
            tirar
        );
    }

    #[test]
    fn a_referencia_fora_do_teto_da_capa_e_recusada_nas_duas_direcoes() {
        let teto = u32::try_from(TETO_DA_IMAGEM).unwrap();
        assert!(encode(&ServerMessage::ServerBannerChanged {
            banner: Some(imagem(teto)),
        })
        .is_ok());
        for fora in [0, teto + 1] {
            let anuncio = ServerMessage::ServerBannerChanged {
                banner: Some(imagem(fora)),
            };
            assert_eq!(
                encode(&anuncio),
                Err(ControlError::FieldOutOfRange { field: "banner" })
            );
            let mut quadro = vec![PROTOCOL_VERSION];
            quadro = postcard::to_extend(&anuncio, quadro).unwrap();
            assert_eq!(
                decode::<ServerMessage>(&quadro),
                Err(ControlError::FieldOutOfRange { field: "banner" })
            );
        }
    }

    #[test]
    fn o_anuncio_e_pequeno_porque_so_leva_a_referencia() {
        let quadro = encode(&ServerMessage::ServerBannerChanged {
            banner: Some(imagem(u32::try_from(TETO_DA_IMAGEM).unwrap())),
        })
        .unwrap();
        assert!(quadro.len() < 64, "o anúncio tem {} bytes", quadro.len());
    }

    #[test]
    fn o_banner_nasce_no_18() {
        assert_eq!(
            crate::vocabulario::desde(&ServerMessage::ServerBannerChanged { banner: None }),
            18
        );
        assert_eq!(
            crate::vocabulario::desde_do_cliente(&ClientMessage::RemoveServerBanner),
            18
        );
    }
}

/// What a screen transmission says on the control stream.
///
/// Its own module for the reason `icon_tests` has one: these three verbs are
/// the whole of §3.6 of
/// `docs/superpowers/specs/2026-08-22-compartilhamento-de-tela-design.md`, and
/// what they must never do — move, or borrow the audio identifier — is easier
/// to see when it is all in one place.
#[cfg(test)]
mod screen_tests {
    use super::*;

    #[test]
    fn the_screen_verbs_round_trip_and_sit_where_they_were_appended() {
        // §3.6 of the screen-sharing design asks for three things on control:
        // the beginning, the end and the key frame. The round trip is the cheap
        // half; the ordinals are the half that matters.
        //
        // `postcard` writes a variant as its position, so a build one protocol
        // version older reads byte 25 as whatever *it* has at 25 — which is
        // nothing, so it refuses the frame, which is the contract. What would
        // break it is somebody inserting a variant above these to keep the list
        // tidy: `SetServerIcon` would arrive as `StartScreenShare` and a picture
        // would become a room full of people watching nothing.
        //
        // Byte 0 is the protocol version, byte 1 the variant, so `frame[1]` is
        // where a shifted list shows up.
        for (message, ordinal) in [
            (ClientMessage::StartScreenShare, 25_u8),
            (ClientMessage::StopScreenShare, 26),
            (
                ClientMessage::RequestKeyFrame {
                    screen: ScreenId(0x00C0_FFEE),
                },
                27,
            ),
            // Os dois verbos de assistir, acrescentados no fim como os outros
            // três. Eles não existiam quando uma transmissão era empurrada para
            // a sala inteira; um par mais velho que os receba não os reconhece e
            // recusa o quadro, que é o contrato.
            (
                ClientMessage::WatchScreen {
                    screen: ScreenId(0x00C0_FFEE),
                },
                30,
            ),
            (
                ClientMessage::UnwatchScreen {
                    screen: ScreenId(0x00C0_FFEE),
                },
                31,
            ),
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ClientMessage>(&frame).unwrap(), message);
            assert_eq!(frame.first(), Some(&PROTOCOL_VERSION));
            assert_eq!(
                frame.get(1),
                Some(&ordinal),
                "{message:?} no longer sits where it was appended, so every peer \
                 one version older now reads it as a different verb"
            );
        }

        for (message, ordinal) in [
            (
                ServerMessage::ScreenShareStarted {
                    voice_room: VoiceRoomId(2),
                    person: PersonId(42),
                    screen: ScreenId(0x00C0_FFEE),
                },
                24_u8,
            ),
            (
                ServerMessage::ScreenShareStopped {
                    voice_room: VoiceRoomId(2),
                    screen: ScreenId(0x00C0_FFEE),
                },
                25,
            ),
            (
                ServerMessage::KeyFrameRequested {
                    screen: ScreenId(0x00C0_FFEE),
                    person: PersonId(43),
                },
                26,
            ),
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), message);
            assert_eq!(
                frame.get(1),
                Some(&ordinal),
                "{message:?} no longer sits where it was appended"
            );
        }

        // And the neighbours that were last before them have not moved either.
        assert_eq!(
            postcard::to_extend(&ClientMessage::SetServerIcon { icon: None }, Vec::new()).unwrap(),
            vec![24_u8, 0]
        );
        assert_eq!(
            postcard::to_extend(&ServerMessage::ServerIconChanged { icon: None }, Vec::new())
                .unwrap(),
            vec![23_u8, 0]
        );
    }

    #[test]
    fn a_transmission_is_named_by_a_screen_id_and_never_by_an_ssrc() {
        // §3.6 puts this in bold, and it is the one decision in that section
        // that is about somebody else's code: `ssrc` is the audio source
        // assigned on voice room entry, and every client keeps a table of
        // `ssrc` → person built out of it. Reusing it for a screen would mean
        // one person holding two rows in that table, and every shell that reads
        // it learning the difference.
        //
        // The compiler is what enforces this — `ScreenId` and `Ssrc` do not
        // interchange — so the test records the shape instead: the
        // announcement carries a `ScreenId`, and `Session` still carries the
        // `ssrc` it always did, untouched by any of this.
        let started = ServerMessage::ScreenShareStarted {
            voice_room: VoiceRoomId(2),
            person: PersonId(42),
            screen: ScreenId(7),
        };
        let frame = encode(&started).unwrap();
        let ServerMessage::ScreenShareStarted { screen, .. } =
            decode::<ServerMessage>(&frame).unwrap()
        else {
            panic!("not a transmission");
        };
        assert_eq!(screen, ScreenId(7));
    }

    #[test]
    fn a_room_that_is_already_being_shared_says_so_in_its_own_words() {
        // §6 item 3 allows one transmission per voice room in v1, so two people
        // pressing the button in the same second is an ordinary race and the
        // loser has to be told something true. `PermissionDenied` would have
        // every shell write "you may not do that" in front of somebody who may,
        // and who only has to wait.
        //
        // The ordinal is asserted for the reason
        // `the_doorkeeper_reasons_round_trip_and_do_not_read_as_an_older_one`
        // gives: a round trip is self-referential and a shifted list passes it
        // perfectly.
        let alert = ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::ScreenShareTaken,
            operator_text: None,
        };
        let frame = encode(&alert).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), alert);

        assert_eq!(
            postcard::to_extend(&AlertReason::ScreenShareTaken, Vec::new()).unwrap(),
            vec![12_u8],
            "the reason moved, so every peer one version older now reads it as another one"
        );
        assert_eq!(
            postcard::to_extend(&AlertReason::LastVoiceRoom, Vec::new()).unwrap(),
            vec![11_u8]
        );
    }
    #[test]
    fn the_two_frames_the_ceiling_needs_sit_after_the_verbs_and_shift_nothing() {
        // The wave-3 additions of `fio-onda3.md`: the audience count and the
        // host's measured path, both appended, both on control.
        //
        // The round trip is the cheap half. The ordinals are the half that
        // matters, for the reason the test above gives: `postcard` writes a
        // variant as its position, so a variant inserted among the screen verbs
        // to keep the list tidy would have a peer one version older read
        // `ScreenViewers` as `KeyFrameRequested` — and answer an audience count
        // with a key frame, which is 65 KiB spent on nothing.
        for (message, ordinal) in [
            (
                ServerMessage::ScreenViewers {
                    tela: ScreenId(0x00C0_FFEE),
                    quantos: 6,
                },
                27_u8,
            ),
            (ServerMessage::HostUplink { bps: 12_000_000 }, 28),
        ] {
            let frame = encode(&message).unwrap();
            assert_eq!(decode::<ServerMessage>(&frame).unwrap(), message);
            assert_eq!(frame.first(), Some(&PROTOCOL_VERSION));
            assert_eq!(
                frame.get(1),
                Some(&ordinal),
                "{message:?} no longer sits where it was appended, so every peer \
                 one version older now reads it as a different frame"
            );
        }

        // And the verb that was last before them has not moved.
        assert_eq!(
            postcard::to_extend(
                &ServerMessage::KeyFrameRequested {
                    screen: ScreenId(1),
                    person: PersonId(1),
                },
                Vec::new()
            )
            .unwrap()
            .first(),
            Some(&26_u8)
        );
    }

    #[test]
    fn an_unmeasured_uplink_travels_as_zero_rather_than_being_refused() {
        // The contract written on `HostUplink`: zero is **absence**, the same
        // `——` the rest of the product shows where nothing was measured, and
        // not a link of no bits. A server that has not measured yet still has to
        // say so on entry — refusing zero here would leave it silent, and a
        // sharer with no first channel for the ceiling of §5.1 falls back to
        // guessing, which is what this frame exists to end.
        let quieto = ServerMessage::HostUplink { bps: 0 };
        let frame = encode(&quieto).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), quieto);

        // And a room that emptied says zero too, for the same reason: the
        // count is news whether it went up or down.
        let ninguem = ServerMessage::ScreenViewers {
            tela: ScreenId(7),
            quantos: 0,
        };
        let frame = encode(&ninguem).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), ninguem);
    }
}

#[cfg(test)]
mod o_vocabulario_e_a_versao {
    use super::*;

    /// O ordinal que o postcard escreve para esta mensagem.
    ///
    /// Byte 0 é a versão do protocolo, byte 1 é a variante — a mesma leitura que
    /// `the_screen_verbs_round_trip_and_sit_where_they_were_appended` usa.
    fn ordinal<T: serde::Serialize + Validate>(mensagem: &T) -> u8 {
        let bytes = encode(mensagem).expect("uma mensagem desta casa serializa");
        *bytes.get(1).expect("todo quadro tem versão e variante")
    }

    /// Qual é o ordinal da **última** variante de uma lista, perguntado ao
    /// próprio `serde`.
    ///
    /// # Por que contar em vez de nomear um verbo
    ///
    /// A versão anterior deste guarda prendia o ordinal de um verbo pelo nome —
    /// `ParFalhou` em 33 — e escrevia que «ele só muda quando alguém acrescenta
    /// ou remove». **Não muda:** acrescentar *depois* dele deixa o 33 onde
    /// estava, e o guarda passa calado. Foi o que aconteceu quando as duas
    /// variantes dos MODs entraram, e é a razão de ele ter sido reescrito.
    ///
    /// # Por que não decodificando uma carga de zeros
    ///
    /// A primeira reescrita perguntava ao decodificador «esta posição existe?»,
    /// tentando decodificar um quadro de zeros em cada ordinal até um falhar. O
    /// truque funcionava, e tinha um buraco exatamente onde este guarda mais
    /// precisa acertar: **uma variante nova acrescentada no fim**, com um campo
    /// que não aceita zeros — um `char`, um `NonZeroU32` —, não decodifica; a
    /// contagem para antes dela e devolve o mesmo número de ontem. O teste passa
    /// verde para a adição que ele existe para cobrar, que é a falha cara: a
    /// versão não sobe, e dois builds com listas diferentes voltam a se
    /// cumprimentar como iguais.
    ///
    /// A pergunta certa não passa pela carga. `serde` entrega a lista de nomes
    /// das variantes ao `Deserializer` em `deserialize_enum`, antes de qualquer
    /// campo: [`quantas_variantes`] implementa um `Deserializer` que só sabe
    /// atender a essa chamada, anota `variants.len()` e desiste. Nenhum campo é
    /// lido, então nenhum tipo de campo muda a resposta.
    fn ultima_variante<T>() -> u8
    where
        T: for<'a> serde::Deserialize<'a>,
    {
        let quantas = quantas_variantes::<T>();
        assert!(
            quantas >= 1 && quantas <= usize::from(u8::MAX) + 1,
            "uma lista de {quantas} variantes não cabe no ordinal de um byte que \
             o postcard escreve"
        );
        u8::try_from(quantas - 1).expect("a asserção acima já garantiu o teto")
    }

    /// Quantas variantes tem o enum `T`, contadas pela lista que o `derive` do
    /// `serde` entrega ao `Deserializer`. O `Deserializer` mora em
    /// [`crate::vocabulario`] desde 08/10/2026, porque a leitura de uma mensagem
    /// desconhecida passou a precisar dele fora dos testes.
    fn quantas_variantes<T>() -> usize
    where
        T: for<'a> serde::Deserialize<'a>,
    {
        crate::vocabulario::variantes::<T>()
            .map(<[_]>::len)
            .expect("esta lista é um enum, e `deserialize_enum` é por onde ela entra")
    }

    /// **A prova de que a troca do contador valeu a pena.**
    ///
    /// Esta lista imita o caso que o contador antigo deixava passar: uma
    /// variante acrescentada no fim cujo corpo **não** decodifica de zeros —
    /// `NonZeroU32` recusa o zero. Contando pela carga, o fim da lista seria 1;
    /// contando pela lista de nomes, é 2, que é a verdade.
    ///
    /// Reverter [`quantas_variantes`] para o laço de cargas de zeros faz esta
    /// asserção falhar, e é essa falha que diz que o guarda de cima voltou a ser
    /// cego para uma adição no fim.
    #[test]
    fn uma_variante_que_nao_aceita_zeros_ainda_e_contada() {
        #[derive(serde::Deserialize)]
        #[allow(dead_code)]
        enum ListaDeMentira {
            Primeira,
            Segunda(u32),
            NaoAceitaZero(std::num::NonZeroU32),
        }

        // Pela carga: o ordinal 2 existe, mas um quadro de zeros nele não
        // decodifica, então o laço antigo pararia em 1.
        let quadro_de_zeros = {
            let mut quadro = vec![2_u8];
            quadro.extend(std::iter::repeat_n(0_u8, 64));
            quadro
        };
        assert!(
            postcard::take_from_bytes::<ListaDeMentira>(&quadro_de_zeros).is_err(),
            "se um quadro de zeros passasse a decodificar aqui, esta prova \
             deixaria de provar o que promete"
        );

        // Pela lista de nomes: três variantes, fim em 2.
        assert_eq!(ultima_variante::<ListaDeMentira>(), 2);
    }

    /// **Acrescentar uma variante é decidir sobre a versão do protocolo.**
    ///
    /// # O que este guarda existe para impedir
    ///
    /// O postcard indexa variante por posição e não é autodescritivo. Um par que
    /// não conhece a variante **não a ignora**: ele recusa o quadro, e o fluxo
    /// de controle dele acaba ali. `version.rs` já escrevia isso, e o teste dos
    /// verbos de tela também — «a build one protocol version older reads byte 25
    /// as whatever *it* has at 25 — which is nothing, so it refuses the frame,
    /// which is the contract».
    ///
    /// O que faltava era a outra metade: **a versão não subiu junto.**
    /// `WatchScreen` e `UnwatchScreen` entraram e `PROTOCOL_VERSION` continuou 2.
    /// Dois builds diferentes passaram a dizer «2» e a falar vocabulários
    /// diferentes — e a negociação, que existe justamente para pegar isso, deixou
    /// os dois entrarem. O relato: «se usuários de diferentes versões estão
    /// compartilhando a tela, a stream cai».
    ///
    /// **Quando este teste reprovar**, a pergunta não é «como faço passar». É:
    /// um par da versão anterior recebe esta variante nova? Se recebe, ou
    /// `PROTOCOL_VERSION` sobe e a linha de baixo acompanha, ou quem manda passa
    /// a perguntar a versão do par antes — como `session.rs` já faz para o
    /// `UplinkLoss`.
    ///
    /// # As três vezes em que ele cobrou a decisão
    ///
    /// 1. **`WatchScreen`/`UnwatchScreen`**, a versão foi para 3 em 04/09/2026.
    /// 2. **O caminho entre pares** — `EmprestarSubida`, `ParFalhou`,
    ///    `SirvaTelaPara`, `AssistaTelaPor` —, e a versão foi para 4.
    /// 3. **O anúncio e o aceite de MODs** — `AceitarMods`, `RecusarMods`,
    ///    `ModsExigidos` —, e naquele momento a decisão foi **a outra**: a
    ///    versão global ficou em 4 e quem manda passou a perguntar antes, contra
    ///    [`crate::mods::VERSAO_DO_ANUNCIO`].
    ///
    /// O motivo de a terceira ser diferente está escrito naquela constante e
    /// vale repetir em uma linha: aquela entrega e a da malha acrescentavam
    /// variantes ao mesmo tempo, e duas subidas independentes para «5» dariam
    /// dois vocabulários com o mesmo número — que é o defeito que este guarda
    /// existe para pegar, cometido por quem o estava obedecendo.
    ///
    /// 4. **A integração conjunta das duas**, em 14/09/2026, e é o que a lista
    ///    abaixo prende hoje. As duas listas passaram a conviver numa ordem
    ///    única — os ordinais da v4 parados onde estavam, os três verbos de MOD
    ///    depois deles — e `PROTOCOL_VERSION` subiu para 5 **uma vez só**, para
    ///    as duas. `VERSAO_DO_ANUNCIO` continuou em 5 e passou a ser alcançada,
    ///    então o portão do anúncio ligou sem uma linha a mais. O contrato que a
    ///    terceira vez deixou escrito está cumprido.
    #[test]
    fn o_ultimo_verbo_de_cada_lista_esta_onde_esta_versao_o_deixou() {
        assert_eq!(
            ordinal(&ClientMessage::ParFalhou {
                screen: ScreenId(1),
                motivo: MotivoDeFalhaDePar::NaoAlcancou,
            }),
            33,
            "os verbos da v4 saíram do lugar; um cliente v4 passaria a ler outra \
             coisa no lugar deles"
        );
        assert_eq!(
            ordinal(&ServerMessage::AssistaTelaPor {
                screen: ScreenId(1),
                enderecos: vec![],
                // Uma impressão de verdade, e não `String::new()`: `encode`
                // valida antes de serializar, e `check_impressao` exige um
                // SHA-256 em hex. A pergunta deste teste é sobre o ordinal, e
                // um campo inválido a trocaria por outra.
                impressao: "3c".repeat(32),
            }),
            35,
            "as mensagens da v4 saíram do lugar"
        );

        // E o fim de cada lista, contado pelo fio: é esta metade que dispara
        // quando alguém acrescenta, e é a que faltava.
        assert_eq!(
            // 68: o `NuvemCaiu`, no fim do 15 ainda não publicado (decisão do
            // coordenador de 02/12/2026; ADR 0075). 69: o `NuvemQueroPublicar`
            // (N11, a vez de oferecer), no mesmo 15. 70–73: o servidor cego,
            // no 16 (a 2.0, ADR 0076). 74–77: reservado: importador do
            // Discord, adiado — ADR 0077. 78: o `CegoRegistrar`, no 17 (a lista
            // de quem tem a chave). 79: o `SetServerBanner`, no 18. 80: o
            // `PublicarSelo`, também no 18 (o selo do perfil). 81: o
            // `DefinirConjuntoDeMods`, no 19 (o dono muda os MODs à distância).
            // 82 e 83: o `PedirAparencia` e o `DefinirAparenciaPublica`, no 20
            // (a aparência pública, ADR 0080).
            ultima_variante::<ClientMessage>(),
            83,
            "a lista do cliente mudou de tamanho. Leia o doc deste teste antes \
             de mexer no número: a pergunta é sobre `PROTOCOL_VERSION`, e não \
             sobre esta linha"
        );
        assert_eq!(
            // 77: o `NuvemSuaVez` (N11), no fim do 15 ainda não publicado.
            // 78–85: o servidor cego, no 16 (a 2.0, ADR 0076). 86: reservado:
            // importador do Discord, adiado — ADR 0077. 87: a `CegoLista`, no
            // 17 (a lista de quem tem a chave). 88: o `ServerBannerChanged`,
            // no 18. 89: o `TetoDaTela`, também no 18 (o uso justo). 90: o
            // `SeloDoMembro`, também no 18 (o selo do perfil). 91: o
            // `ServerIconImageChanged`, também no 18 (o ícone animado). 92 e
            // 93: o `ConjuntoDeModsDefinido` e o `ConjuntoDeModsRecusado`, no 19.
            // 94: o `ChamadaNoutroAparelho`, no 20 (um lugar na chamada). 95
            // e 96: a `AparenciaPublica` e a `AparenciaPublicaDefinida`, no 20
            // (ADR 0080).
            ultima_variante::<ServerMessage>(),
            96,
            "a lista do servidor mudou de tamanho. Leia o doc deste teste antes \
             de mexer no número"
        );
        // **E o que cada lado diz conhecer acompanha a lista.** `CONHECIDAS`
        // é o que o laço de controle usa para pular um ordinal de um
        // vocabulário mais novo: uma variante acrescentada sem subir este
        // número é lida como desconhecida e **ignorada calada** pela própria
        // build que a define (medido em 10/11/2026: o `MidiaLigada` chegava ao
        // servidor e não fazia nada).
        assert_eq!(
            <ClientMessage as ListaDeCima>::CONHECIDAS,
            u32::from(ultima_variante::<ClientMessage>()) + 1,
            "`CONHECIDAS` do cliente não acompanha a lista"
        );
        assert_eq!(
            <ServerMessage as ListaDeCima>::CONHECIDAS,
            u32::from(ultima_variante::<ServerMessage>()) + 1,
            "`CONHECIDAS` do servidor não acompanha a lista"
        );

        // E o número da versão, preso ao lado delas. Ele é o que diz a um par se
        // vale a pena tentar — e enquanto ele não subir, dois builds com listas
        // diferentes continuam se cumprimentando como iguais. Subiu para 5 na
        // integração conjunta, uma vez para os dois conjuntos de variantes, e é
        // por isso que o anúncio de MODs passou a sair.
        // **7 desde 18/09/2026**, pela variante `Instancia`. A lista do
        // servidor foi de 37 para 38, e a do cliente não mudou. A janela
        // continua em N−1 e continua honesta: um par v6 não conhece a variante
        // nova e não a recebe — foi por isso que ela é variante, e não um campo
        // da `Session`, que teria desalinhado o quadro dele.
        //
        // **39 pela `VolumeRecusado`**, do ADR 0048, no mesmo dia e dentro da
        // mesma versão 7: ela ainda não saiu para ninguém, então acrescentar
        // uma variante a ela não deixa par nenhum para trás. Quem fala 6
        // continua sem recebê-la, pela mesma porta de sempre —
        // `entende_a_mensagem`.
        //
        // **40 pela `MessageRejected`**, em 21/09/2026, e com ela a versão subiu
        // para 8: um par v7 **existe** — é a v0.14.x publicada —, então ela não
        // pôde pegar carona numa versão que ninguém tem. Variante e não campo,
        // pela mesma razão da `Instancia`: um campo novo numa variante existente
        // desalinharia o quadro de um par v7 para sempre, e a janela N−1
        // deixaria de ser honesta. A lista do cliente não mudou — a recusa é
        // resposta, e quem responde é o servidor.
        //
        // **46 e 47 pelo `ModAviso` e pelo `TemaMudou`**, da API 6 de MODs
        // (rascunho da F3, §14), no mesmo 9.
        //
        // **45 pela `HashesDoNavegador`**, os certificados curtos do celular
        // (ADR 0057), no mesmo 9.
        //
        // **42 a 44 pelo FORA DO AR** — `Membros`, `MembroNovo` e
        // `MembroBanido` (D-fio-4) —, no mesmo 9 e pelo mesmo motivo.
        //
        // **41 pela `Tocando`**, da sala pessoal, dentro do mesmo 9: o 9 ainda
        // não saiu para ninguém, e é nele que entra o vocabulário inteiro da
        // linha 1 (o lote do vocabulário, liberado em 08/10/2026). Daqui em
        // diante, o fim desta lista também é o que `ListaDeCima::CONHECIDAS`
        // diz, e `as_conhecidas_sao_as_que_o_serde_conta` prende os dois juntos.
        //
        // **9 em 08/10/2026, o Servidor 1.0, e as listas não mudaram.** A
        // subida é pelo `Hello`, que trocou o número único pela faixa — um
        // campo, e não uma variante, e por isso nenhum ordinal acima se mexeu.
        // A 0.15 fica de fora por decisão, e daqui em diante a regra é a do
        // ADR 0058: variante nova no fim, com o portão de quem manda, e nunca
        // campo novo numa mensagem que já existe.
        //
        // **10 em 24/10/2026, o Servidor 2.0, e as listas ainda não mudaram.**
        // A subida é a troca do transporte (ADR 0063): o QUIC sai e o WebRTC
        // entra, e a linha 1 fica de fora. Enquanto `tests/fio_2_0.txt` estiver
        // em rascunho, a linha 2 pode mexer nas listas — e quem mexer conta
        // aqui o que mexeu, como as entradas acima.
        //
        // **Cargos e permissões (ADR 0064), no mesmo 10, em 24/10/2026.** O
        // cliente foi de 36 para 44: `CriarCargo`, `EditarCargo`,
        // `MoverCargo`, `ApagarCargo`, `AtribuirCargo`, `RevogarCargo`,
        // `PedirCargos` e `AcaoDeMod`. O servidor, de 47 para 50:
        // `QuadroDeCargos`, `SuasPermissoes` e `CargoRecusado`. E o enum
        // `Permission` ganhou `ShareScreen` e `Administrator` no fim. O 10
        // ainda não saiu para ninguém, então não há par para trás.
        //
        // **O perfil público nativo (0.19), no 12.** O cliente foi de 44 para
        // 46: `GravarPerfil` e `TirarImagemDoPerfil`. O servidor, de 51 para
        // 55: `Perfis`, `PerfilMudou`, `PerfilRecusado` e `PendenciaDoPerfil`.
        // O 12 sobe por elas, e o portão é `vocabulario::desde` e
        // `desde_do_cliente`: um par 11 não as recebe.
        //
        // **`Telemetry` corrigida no rascunho do 10, em 24/10/2026** (decisão
        // do coordenador, pedido do E): `rtt_ms`, `jitter_ms` e
        // `loss_fraction` viraram `Option<f32>`, porque o anfitrião ICE-lite
        // não tem RTT nem perda e mandaria `0.0` — «conexão perfeita» — como
        // se fosse medida. É uma mudança de CAMPO, que a regra do ADR 0058
        // proíbe no publicado; o 10 não foi publicado, e o ouro do 9 não muda.
        // As listas não mudaram de tamanho por isso.
        // **12 em 29/10/2026: as plataformas antes da entrada e o túnel de
        // jogo, numa subida só** (API 8, partes 1 e 2). O cliente foi de 44
        // para 49: `ServirTunel`, `PararTunel`, `EntrarNoTunel`, `SairDoTunel`
        // e `TunelFalhou`. O servidor, de 51 para 57: `PlataformasDosMods`,
        // `TunelConcedido`, `TunelRecusado`, `SirvaTunelPara`, `AlcanceTunelPor`
        // e `TunelEncerrado`. O 11 está publicado (v0.18.1), então nada pôde
        // pegar carona nele; um par 11 continua entrando e não recebe nada
        // disto (`vocabulario::desde` e `desde_do_cliente`).
        // O servidor foi de 57 para 58 na revisão final da branch, ainda no 12:
        // `TunelRetirado`, que diz à máquina que uma pessoa perdeu o túnel.
        // **E a máquina: o pedido, o aceite e a parada (30/10)**, ainda no 12.
        // O cliente foi de 49 para 53 (`AceiteDeMaquina`, `RecusaDeMaquina`,
        // `MaquinaParada`, `PedidoDaMaquina`) e o servidor de 58 para 61
        // (`PedidoDeMaquina`, `AvisoParaMaquina`, `MaquinaDispensada`).
        //
        // **13 em 10/11/2026: a mesa mínima de texto da 1.0.** O 12 **está
        // publicado** (v0.19.6, commit `f7ea590e9`, conferido no release em
        // 10/11), então nada pôde pegar carona nele. O cliente foi de 56 para
        // 59 variantes (o último ordinal, de 55 para 58): `EditMessage`,
        // `UnbanPerson` e `ListBans`. O servidor, de 66 para 67 (o último
        // ordinal, de 65 para 66): `Banidos`. Um par 12 continua entrando e
        // não recebe o `Banidos` (`vocabulario::desde`), e um cliente 13 não
        // escreve os três verbos a um servidor 12 (`desde_do_cliente`). Editar
        // e responder não precisaram de mensagem nova do servidor: o
        // `MessageEdited` e o `replies_to` são do 9.
        //
        // **E o vídeo por RTP (10/11/2026), ainda no 13**, que **não está
        // publicado** (o último release é a v0.19.6, do 12, conferido em
        // 10/11): `MidiaLigada` e `TelaPorMidia` no fim da lista do cliente,
        // que foi de 59 para 61, e `TelaPorMidia` e `FimDaTelaPorMidia` no fim
        // da do servidor, que foi de 67 para 69. ADR 0067.
        //
        // **E o relato de recepção (11/11/2026), ainda no 13**, que continua
        // sem publicar (o último release é a v0.19.6, commit `f7ea590e9`, do
        // 12, conferido em 11/11): `RelatoDeRecepcao` no fim da lista do
        // cliente, que foi de 61 para 62. A do servidor não mudou: o relato
        // não tem resposta. Um servidor 12 não o recebe (`desde_do_cliente`).
        //
        // **14 em 02/12/2026: a entrada num servidor pela ponte de um amigo**
        // (onda 4 do alcance, ADR 0074). O 13 **está publicado** (v1.2.0),
        // então nada pôde pegar carona nele. `EntroPelaPonte` no fim da lista
        // do cliente, que foi de 62 para 63, e `PelaPonte` no fim da do
        // servidor, que foi de 69 para 70. Um par 13 não recebe a marca nem a
        // recusa nova (`vocabulario::desde`), e um cliente 14 só declara a um
        // servidor que carimbou o desafio com 14 (`desde_do_cliente`).
        //
        // **15 em 02/12/2026: a voz e a tela pela nuvem de quem hospeda**
        // (desenho «tela pela nuvem», plano N3). Cinco no fim da lista do
        // cliente, que foi de 63 para 68, e sete no fim da do servidor, que
        // foi de 70 para 77. Nenhuma sai para um par 14 (`vocabulario::desde`),
        // e um cliente 15 não manda nenhuma a um servidor 14
        // (`desde_do_cliente`).
        //
        // **16 em 03/12/2026: a 2.0** (o 15 nunca saiu). Primeiro o servidor
        // cego (ADR 0076): quatro no fim do cliente (70 a 73) e oito no fim
        // do servidor (78 a 85); o importador vem depois deles.
        //
        // **17 em 03/12/2026: a lista de quem tem a chave** (o 16 está
        // publicado, v2.0.0). As reservas do importador viram variantes que
        // não são mensagem (74 a 77 no cliente, 86 no servidor, recusadas pelo
        // `validate`), e entram o `CegoRegistrar` (78) e a `CegoLista` (87).
        //
        // **18 em 03/12/2026: o banner do servidor** (o 17 está publicado,
        // v2.0.1): o `RemoveServerBanner` (79) e o `ServerBannerChanged` (88);
        // os bytes vão pelo fluxo de imagem (`EnviarAoBanner`, `LerDoBanner`).
        // E, de carona no mesmo 18 ainda não publicado, o `TetoDaTela` (89),
        // o uso justo de tráfego, e o selo do perfil: `PublicarSelo` (80) e
        // `SeloDoMembro` (90), e o ícone animado do servidor:
        // `ServerIconImageChanged` (91), com os bytes pelo fluxo de imagem
        // (`EnviarAoIcone`, `LerDoIcone`).
        //
        // **19 em 04/12/2026: o dono muda os MODs à distância** (o 18 está
        // publicado, v2.0.3 e v2.0.4): o `DefinirConjuntoDeMods` (81) e as
        // duas respostas, `ConjuntoDeModsDefinido` (92) e
        // `ConjuntoDeModsRecusado` (93).
        //
        // **20 em 05/12/2026: a aparência pública e um lugar na chamada** (o
        // 19 está publicado, v2.0.5 e v2.0.6): o `PedirAparencia` (82) e o
        // `DefinirAparenciaPublica` (83); o `ChamadaNoutroAparelho` (94), só
        // às outras conexões da mesma chave; a `AparenciaPublica` (95) e a
        // `AparenciaPublicaDefinida` (96).
        assert_eq!(
            crate::version::PROTOCOL_VERSION,
            20,
            "a versão do protocolo mudou; confira se os ordinais acima, a faixa \
             de `version::FAIXA` e `mods::VERSAO_DO_ANUNCIO` continuam contando \
             a mesma história"
        );
        assert_eq!(
            crate::mods::VERSAO_DO_ANUNCIO,
            5,
            "os três verbos de MOD acima só saem no fio para um par que negocie \
             `VERSAO_DO_ANUNCIO`, e nenhum par negocia acima da versão global: \
             se as duas divergirem, ou o anúncio voltou a ser dormente, ou ele \
             passou a sair para quem não sabe lê-lo"
        );
    }

    /// O que o `Validate` do protocolo 12 recusa: as plataformas sem lista,
    /// com hash que não é hash ou em número que o anúncio não aceita, e os
    /// verbos de túnel com nome ou MOD fora da forma.
    #[test]
    fn o_vocabulario_do_doze_recusa_o_que_nao_tem_forma() {
        use crate::mods::{Plataforma, PlataformasDoMod};
        use crate::tunel::{MotivoDoFimDoTunel, ProtocoloDeTunel};

        let item = |hash: &str, plataformas: Vec<Plataforma>| PlataformasDoMod {
            hash: hash.into(),
            plataformas,
        };
        let boa = || item(&"ab".repeat(32), vec![Plataforma::App]);
        assert!(ServerMessage::PlataformasDosMods { mods: vec![boa()] }
            .validate()
            .is_ok());
        assert!(ServerMessage::PlataformasDosMods { mods: vec![] }
            .validate()
            .is_ok());
        for ruim in [
            item("AB", vec![Plataforma::App]),
            item(&"AB".repeat(32), vec![Plataforma::App]),
            item(&"ab".repeat(32), vec![]),
        ] {
            assert!(ServerMessage::PlataformasDosMods { mods: vec![ruim] }
                .validate()
                .is_err());
        }
        let demais = vec![boa(); MAX_MODS_NO_ANUNCIO + 1];
        assert!(ServerMessage::PlataformasDosMods { mods: demais }
            .validate()
            .is_err());

        let servir = |mod_id: &str, nome: &str, porta: u16| ClientMessage::ServirTunel {
            mod_id: mod_id.into(),
            nome: nome.into(),
            protocolo: ProtocoloDeTunel::Tcp,
            porta,
        };
        assert!(servir("a/b", "mc-1", 25565).validate().is_ok());
        assert!(servir("ab", "mc-1", 25565).validate().is_err());
        assert!(servir("a/b", "MC", 25565).validate().is_err());
        assert!(servir("a/b", "mc-1", 0).validate().is_err());

        let encerrado = ServerMessage::TunelEncerrado {
            mod_id: "a/b".into(),
            nome: "-x".into(),
            motivo: MotivoDoFimDoTunel::PessoaSaiu,
        };
        assert!(encerrado.validate().is_err());

        let sirva = |impressao: &str, quantos: usize| ServerMessage::SirvaTunelPara {
            mod_id: "a/b".into(),
            nome: "mc-1".into(),
            quem: PersonId(2),
            enderecos: vec!["203.0.113.5:4000".parse().unwrap(); quantos],
            impressao: impressao.into(),
        };
        assert!(sirva(&"3c".repeat(32), 2).validate().is_ok());
        assert!(sirva("3c", 2).validate().is_err());
        assert!(
            sirva(&"3c".repeat(32), crate::tunel::MAX_ENDERECOS_DE_TUNEL + 1)
                .validate()
                .is_err()
        );
    }

    /// **Só o servidor escreve `TunelRecusado`, e as três recusas que nascem
    /// na ponta nunca viajam.** Um servidor hostil que mandasse
    /// `ServidorAntigo` faria a casca acusar a versão de quem a recebe; a
    /// validação recusa ao decodificar. Em cada recusa que viaja, passa.
    #[test]
    fn uma_recusa_que_nasce_na_ponta_nao_atravessa_o_fio() {
        use crate::tunel::RecusaDeTunel::{
            AcaoNaoDeclarada, CanaisEsgotados, ForaDoAceite, MaquinaSaiu, ModSemPorta, NaoExiste,
            NomeTomado, PortaLocalOcupada, SemPermissao, SemResposta, ServidorAntigo, TuneisDemais,
        };
        let com = |motivo| ServerMessage::TunelRecusado {
            mod_id: "a/b".into(),
            nome: "mc-1".into(),
            motivo,
        };
        for viaja in [
            NaoExiste,
            SemPermissao,
            AcaoNaoDeclarada,
            ModSemPorta,
            NomeTomado,
            MaquinaSaiu,
            TuneisDemais,
            CanaisEsgotados,
            ForaDoAceite,
        ] {
            assert!(com(viaja).validate().is_ok(), "{viaja:?}");
        }
        for so_na_ponta in [ServidorAntigo, PortaLocalOcupada, SemResposta] {
            assert!(com(so_na_ponta).validate().is_err(), "{so_na_ponta:?}");
            // E o decodificador, que é onde um servidor hostil chega: o quadro
            // é montado à mão, porque `encode` já recusaria.
            let mut quadro = vec![PROTOCOL_VERSION];
            quadro = postcard::to_extend(&com(so_na_ponta), quadro).unwrap();
            assert!(
                decode::<ServerMessage>(&quadro).is_err(),
                "{so_na_ponta:?} passou pelo decodificador"
            );
        }
    }

    /// Os verbos da máquina: servidor, MOD e resumo na forma, e o teto da
    /// carga igual ao do `ModRequest`.
    #[test]
    fn os_verbos_da_maquina_recusam_o_que_esta_fora_da_forma() {
        use crate::maquina::{MotivoDaDispensa, MotivoDaParadaDeMaquina, MotivoDaRecusaDeMaquina};
        let aceite = |servidor: &str, resumo: String| ClientMessage::AceiteDeMaquina {
            mod_id: "a/b".into(),
            servidor: servidor.into(),
            resumo,
        };
        assert!(aceite("mc-1", "0".repeat(64)).validate().is_ok());
        assert!(aceite("MC_1", "0".repeat(64)).validate().is_err());
        assert!(aceite("mc-1", "0".repeat(63)).validate().is_err());
        assert!(aceite("mc-1", "A".repeat(64)).validate().is_err());
        assert!(ClientMessage::RecusaDeMaquina {
            mod_id: "sem-barra".into(),
            servidor: "mc-1".into(),
            motivo: MotivoDaRecusaDeMaquina::SemTela,
        }
        .validate()
        .is_err());
        assert!(ClientMessage::MaquinaParada {
            mod_id: "a/b".into(),
            servidor: "mc-1".into(),
            motivo: MotivoDaParadaDeMaquina::AppFechou,
        }
        .validate()
        .is_ok());
        let pedido = |payload: String| ClientMessage::PedidoDaMaquina {
            request: 1,
            mod_id: "a/b".into(),
            servidor: "mc-1".into(),
            payload,
        };
        assert!(pedido("x".repeat(MAX_CARGA_DE_MOD)).validate().is_ok());
        assert!(pedido("x".repeat(MAX_CARGA_DE_MOD + 1)).validate().is_err());
        let aviso = |carga: String| ServerMessage::AvisoParaMaquina {
            mod_id: "a/b".into(),
            servidor: "mc-1".into(),
            carga,
        };
        assert!(aviso("x".repeat(MAX_CARGA_DE_MOD)).validate().is_ok());
        assert!(aviso("x".repeat(MAX_CARGA_DE_MOD + 1)).validate().is_err());
        assert!(ServerMessage::MaquinaDispensada {
            mod_id: "a/b".into(),
            servidor: "".into(),
            motivo: MotivoDaDispensa::ModDesligado,
        }
        .validate()
        .is_err());
    }

    /// O `PedidoDeMaquina` confere o hash do pacote e delega a oferta inteira
    /// ao `Validate` dela, no `validate` e no decodificador (onde um servidor
    /// hostil chega).
    #[test]
    fn o_pedido_de_maquina_recusa_hash_ruim_e_oferta_invalida() {
        let oferta = || crate::maquina::OfertaDeMaquina {
            titulo: "t".into(),
            receita: "r".into(),
            versao_da_receita: "1".into(),
            versao_do_jogo: "1".into(),
            tuneis: vec![],
            artefatos: vec![crate::maquina::ArtefatoOferecido {
                nome: "a.jar".into(),
                url: "https://exemplo.com/a.jar".into(),
                tamanho: 1,
                hash: crate::maquina::HashDeArtefato {
                    algoritmo: crate::maquina::AlgoritmoDeHash::Sha1,
                    hex: "ab".repeat(20),
                },
                plataformas: vec![],
            }],
            pack: None,
            origens: vec![],
            dominios_do_jogo: vec![],
            rodar: None,
            disco_maximo: 0,
            termos: vec![],
            instalar: None,
            por_sistema: vec![],
        };
        let pedido = |hash: String, oferta: crate::maquina::OfertaDeMaquina| {
            ServerMessage::PedidoDeMaquina {
                mod_id: "a/b".into(),
                hash,
                servidor: "mc-1".into(),
                pedido_por: PersonId(1),
                oferta: Box::new(oferta),
                papel: crate::maquina::PapelDaMaquina::Principal,
            }
        };
        let crua = |m: &ServerMessage| {
            let mut quadro = vec![PROTOCOL_VERSION];
            postcard::to_extend(m, quadro.split_off(0)).map(|mut b| {
                quadro.append(&mut b);
                quadro
            })
        };
        assert!(pedido("0".repeat(64), oferta()).validate().is_ok());

        let hash_ruim = pedido("0".repeat(63), oferta());
        assert!(hash_ruim.validate().is_err(), "hash curto passou");
        assert!(pedido("A".repeat(64), oferta()).validate().is_err());

        let mut invalida = oferta();
        invalida.artefatos[0].url = "http://exemplo.com/a.jar".into();
        let invalida = pedido("0".repeat(64), invalida);
        assert!(invalida.validate().is_err(), "oferta inválida passou");

        for m in [&hash_ruim, &invalida] {
            let quadro = crua(m).unwrap();
            assert!(decode::<ServerMessage>(&quadro).is_err());
        }
        let boa = crua(&pedido("0".repeat(64), oferta())).unwrap();
        assert!(decode::<ServerMessage>(&boa).is_ok());
    }

    #[test]
    fn uma_impressao_que_nao_e_um_sha256_em_hex_e_recusada_no_fio() {
        // **O teto não bastava.** `check(.., MAX_IMPRESSAO_LEN)` aceitava
        // `""`, aceitava um caractere, e aceitava sessenta e quatro caracteres
        // que não são hexadecimais. O desenho diz «exatamente 64 caracteres», e
        // a diferença não é cosmética: um cliente que declare lixo é escolhido
        // por `Pares::escolher`, ocupa vaga em `ja_servindo`, e custa segundos
        // de tela parada a cada `WatchScreen` — porque a discagem contra uma
        // impressão que nenhum certificado produz só falha quando o prazo
        // vence.
        for ruim in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "z".repeat(64),
            format!("{}g", "a".repeat(63)),
        ] {
            let quantos = ruim.len();
            let mensagem = ClientMessage::EmprestarSubida {
                consentimento: ConsentimentoDePar {
                    pares_que_atende: 1,
                    assiste_por_par: true,
                },
                impressao: ruim,
                locais: Vec::new(),
            };
            assert!(
                mensagem.validate().is_err(),
                "uma impressão de {quantos} caracteres que não é um SHA-256 em hex passou pela \
                 validação"
            );
        }
    }

    /// **O teto de entrada casa com o de saída.** O servidor acrescenta o
    /// endereço público aos `locais` e manda a soma em `SirvaTunelPara`, que
    /// tem teto de [`crate::tunel::MAX_ENDERECOS_DE_TUNEL`]. Sem teto aqui,
    /// quem declarava dezesseis locais fazia a mensagem de **outra pessoa**
    /// não codificar — e a sessão dela caía.
    #[test]
    fn locais_tem_teto_e_a_soma_com_o_publico_cabe_na_apresentacao() {
        let local = |n: usize| -> std::net::SocketAddr {
            format!("10.0.{}.{}:4000", n / 250, n % 250 + 1)
                .parse()
                .unwrap()
        };
        let declarar = |quantos: usize| ClientMessage::EmprestarSubida {
            consentimento: ConsentimentoDePar {
                pares_que_atende: 1,
                assiste_por_par: true,
            },
            impressao: "3c".repeat(32),
            locais: (0..quantos).map(local).collect(),
        };
        assert!(declarar(MAX_LOCAIS_DE_PAR).validate().is_ok());
        assert!(matches!(
            declarar(MAX_LOCAIS_DE_PAR + 1).validate(),
            Err(ControlError::FieldTooLong {
                field: "locais",
                ..
            })
        ));
        // O que o servidor monta com uma declaração no teto: locais + público.
        let apresentacao = ServerMessage::SirvaTunelPara {
            mod_id: "seele/eco".into(),
            nome: "eco".into(),
            quem: PersonId(1),
            enderecos: (0..=MAX_LOCAIS_DE_PAR).map(local).collect(),
            impressao: "3c".repeat(32),
        };
        assert!(encode(&apresentacao).is_ok());
    }

    #[test]
    fn uma_impressao_de_verdade_continua_passando() {
        // A outra metade: um guarda que recusasse tudo passaria no teste acima
        // e desligaria a malha inteira. Maiúsculas incluídas, como
        // `crate::uri` já aceita para o `fp=` do `seele://` — um formato só
        // para a mesma coisa.
        for boa in ["3c".repeat(32), "3C".repeat(32)] {
            let mensagem = ClientMessage::EmprestarSubida {
                consentimento: ConsentimentoDePar {
                    pares_que_atende: 1,
                    assiste_por_par: true,
                },
                impressao: boa.clone(),
                locais: Vec::new(),
            };
            assert!(
                mensagem.validate().is_ok(),
                "uma impressão legítima ({boa}) foi recusada"
            );
        }
    }

    #[test]
    fn as_duas_mensagens_do_servidor_conferem_a_impressao_com_a_mesma_regra() {
        // A impressão que o servidor apresenta veio de uma declaração que já
        // passou pela regra acima; conferi-la de novo com uma regra **mais
        // frouxa** seria deixar a saída aceitar o que a entrada recusa.
        let sirva = ServerMessage::SirvaTelaPara {
            screen: ScreenId(7),
            enderecos: Vec::new(),
            impressao: String::new(),
        };
        assert!(sirva.validate().is_err());
        let assista = ServerMessage::AssistaTelaPor {
            screen: ScreenId(7),
            enderecos: Vec::new(),
            impressao: "z".repeat(64),
        };
        assert!(assista.validate().is_err());
    }
}

/// O anúncio de MODs no fio. ADR 0045.
#[cfg(test)]
mod os_mods_no_fio {
    use super::*;
    use crate::mods::{hex, identidade_do_conjunto, ModAnunciado};

    fn um_mod(id: &str, hash_de: u8) -> ModAnunciado {
        ModAnunciado {
            id: id.to_owned(),
            version: "1.0.0".to_owned(),
            hash: format!("{hash_de:02x}").repeat(32),
            repo: "https://github.com/seele/exemplo".to_owned(),
            reach: vec!["dom".to_owned()],
            no_servidor: false,
            api: 0,
            tema: false,
        }
    }

    /// Monta o anúncio como o servidor o monta: a identidade sai da lista.
    fn anuncio(mut mods: Vec<ModAnunciado>) -> ServerMessage {
        let conjunto = hex(&identidade_do_conjunto(&mut mods));
        ServerMessage::ModsExigidos { mods, conjunto }
    }

    #[test]
    fn o_anuncio_vai_e_volta_inteiro() {
        let original = anuncio(vec![um_mod("seele/cor", 0xa1), um_mod("seele/bot", 0xb2)]);
        let quadro = encode(&original).expect("o anúncio serializa");
        let voltou: ServerMessage = decode(&quadro).expect("o anúncio volta");
        assert_eq!(voltou, original);
    }

    #[test]
    fn o_aceite_e_a_recusa_vao_e_voltam() {
        let conjunto = "7f".repeat(32);
        for original in [
            ClientMessage::AceitarMods {
                conjunto: conjunto.clone(),
            },
            ClientMessage::RecusarMods,
        ] {
            let quadro = encode(&original).expect("serializa");
            let voltou: ClientMessage = decode(&quadro).expect("volta");
            assert_eq!(voltou, original);
        }
    }

    /// **O guarda de verdade do anúncio.** Sem ele, `conjunto` seria um número
    /// que quem manda escolhe — e é contra ele que o aceite de quem entra é
    /// guardado. Um servidor que anunciasse uma lista e declarasse a identidade
    /// de outra faria todo aceite guardado valer para algo que ninguém leu.
    #[test]
    fn uma_identidade_que_nao_e_a_da_lista_e_recusada() {
        let ServerMessage::ModsExigidos { mods, .. } = anuncio(vec![um_mod("seele/cor", 0xa1)])
        else {
            unreachable!("acabou de ser montado")
        };
        let mentiroso = ServerMessage::ModsExigidos {
            mods,
            conjunto: "0e".repeat(32),
        };
        assert_eq!(
            mentiroso.validate(),
            Err(ControlError::FieldOutOfRange { field: "conjunto" })
        );
    }

    /// Trocar um MOD sem recalcular a identidade é a mesma mentira pelo outro
    /// lado, e é o caso que um servidor descuidado produziria sozinho.
    #[test]
    fn mexer_na_lista_sem_refazer_a_identidade_e_recusado() {
        let ServerMessage::ModsExigidos { mut mods, conjunto } =
            anuncio(vec![um_mod("seele/cor", 0xa1)])
        else {
            unreachable!("acabou de ser montado")
        };
        mods.push(um_mod("seele/bot", 0xb2));
        assert!(ServerMessage::ModsExigidos { mods, conjunto }
            .validate()
            .is_err());
    }

    #[test]
    fn dois_mods_com_o_mesmo_identificador_sao_recusados() {
        let anunciado = anuncio(vec![um_mod("seele/cor", 0xa1), um_mod("seele/cor", 0xa1)]);
        assert_eq!(
            anunciado.validate(),
            Err(ControlError::FieldOutOfRange { field: "mod_id" })
        );
    }

    #[test]
    fn um_hash_que_nao_e_hash_nao_atravessa_o_fio() {
        let mut torto = um_mod("seele/cor", 0xa1);
        torto.hash = String::new();
        assert_eq!(
            anuncio(vec![torto]).validate(),
            Err(ControlError::FieldOutOfRange { field: "mod_hash" })
        );
    }

    #[test]
    fn um_aceite_que_nao_carrega_uma_identidade_e_recusado() {
        assert_eq!(
            ClientMessage::AceitarMods {
                conjunto: "não é hash".to_owned()
            }
            .validate(),
            Err(ControlError::FieldOutOfRange { field: "conjunto" })
        );
    }

    #[test]
    fn mais_mods_do_que_cabem_num_quadro_sao_recusados() {
        let demais: Vec<ModAnunciado> = (0..=MAX_MODS_NO_ANUNCIO)
            .map(|n| um_mod(&format!("seele/m{n}"), 0x11))
            .collect();
        assert!(matches!(
            anuncio(demais).validate(),
            Err(ControlError::FieldTooLong { field: "mods", .. })
        ));
    }

    /// **Os tetos somam menos que o quadro, e isto é medido e não suposto.**
    ///
    /// Um anúncio com todos os campos no teto tem de caber nos
    /// [`MAX_FRAME_LEN`] bytes, ou um servidor legítimo montaria um quadro que
    /// não sai — e a pessoa leria «este servidor não consegue se descrever»
    /// por causa de uma conta que ninguém fez.
    #[test]
    fn um_anuncio_cheio_ainda_cabe_num_quadro() {
        let cheio: Vec<ModAnunciado> = (0..MAX_MODS_NO_ANUNCIO)
            .map(|n| ModAnunciado {
                // Um identificador no teto, e único: `seele/` mais enchimento.
                id: format!("{:0>width$}/{n:03}", "a", width = MAX_MOD_ID_LEN - 5),
                version: "9".repeat(MAX_MOD_VERSION_LEN),
                hash: format!("{n:02x}").repeat(32),
                repo: "r".repeat(MAX_MOD_REPO_LEN),
                reach: vec!["a".repeat(MAX_REACH_LEN); MAX_REACH_ITENS],
                no_servidor: true,
                api: 0,
                tema: false,
            })
            .collect();
        let quadro = encode(&anuncio(cheio)).expect("um anúncio no teto serializa");
        assert!(
            quadro.len() <= MAX_FRAME_LEN,
            "um anúncio cheio ocupa {} dos {MAX_FRAME_LEN} bytes do quadro",
            quadro.len()
        );
    }

    /// Um servidor sem MOD nenhum não é um caso de erro: é todo servidor que
    /// existe hoje. Ele não manda este quadro — e se mandasse, o quadro vazio
    /// ainda seria válido, com a identidade do conjunto vazio.
    #[test]
    fn o_conjunto_vazio_tem_identidade_e_atravessa() {
        let quadro = encode(&anuncio(vec![])).expect("o conjunto vazio serializa");
        let _: ServerMessage = decode(&quadro).expect("volta");
    }
}

#[cfg(test)]
mod o_desafio {
    use super::*;

    /// O nonce do `Challenge` tem exatamente 32 bytes (S2, adendo de
    /// 08/10/2026, §9). Até a 0.15 ele podia ter até 256, e o cliente assinava
    /// o que viesse: um oráculo de assinatura.
    #[test]
    fn um_desafio_tem_exatamente_trinta_e_dois_bytes() {
        for tamanho in [0, 1, 31, 33, 64, 256] {
            assert_eq!(
                encode(&ServerMessage::Challenge {
                    nonce: vec![0; tamanho]
                }),
                Err(ControlError::FieldOutOfRange { field: "nonce" }),
                "um desafio de {tamanho} bytes saiu"
            );
        }
        assert!(encode(&ServerMessage::Challenge {
            nonce: vec![0; NONCE_LEN]
        })
        .is_ok());
        assert_eq!(NONCE_LEN, 32);
    }
}

#[cfg(test)]
mod o_toque {
    use super::*;

    /// O toque da sala pessoal (spec de 23/09, «O aperto de mão em três
    /// fases»): o servidor segura a conexão e diz quanto tempo ela fica
    /// tocando. Nasce no fim da lista do servidor.
    #[test]
    fn tocando_vai_e_volta_e_mora_no_fim_da_lista() {
        let tocando = ServerMessage::Tocando { prazo_s: 45 };
        let quadro = encode(&tocando).unwrap();
        assert_eq!(quadro, vec![PROTOCOL_VERSION, 41, 45]);
        assert_eq!(decode::<ServerMessage>(&quadro).unwrap(), tocando);
    }
}

#[cfg(test)]
mod mesa_de_texto {
    //! O vocabulário do protocolo 13: editar a própria mensagem, desbanir e
    //! a lista de banidos.
    use super::*;

    fn banido(id: u64) -> Banido {
        Banido {
            person: PersonId(id),
            nickname: "kaworu".into(),
            reason: Some("spam".into()),
            expires_at: Some(1_800_000_000),
            issued_by: Some(PersonId(1)),
        }
    }

    #[test]
    fn as_quatro_mensagens_vao_e_voltam() {
        for mensagem in [
            ClientMessage::EditMessage {
                id: MessageId(3),
                body: "olá, linha".into(),
            },
            ClientMessage::UnbanPerson {
                person: PersonId(7),
            },
            ClientMessage::ListBans,
        ] {
            assert_eq!(
                decode::<ClientMessage>(&encode(&mensagem).unwrap()).unwrap(),
                mensagem
            );
        }
        for mensagem in [
            ServerMessage::Banidos {
                banidos: vec![
                    banido(7),
                    Banido {
                        person: PersonId(8),
                        nickname: "gendo".into(),
                        reason: None,
                        expires_at: None,
                        issued_by: None,
                    },
                ],
                ultima: false,
            },
            ServerMessage::Banidos {
                banidos: vec![],
                ultima: true,
            },
        ] {
            assert_eq!(
                decode::<ServerMessage>(&encode(&mensagem).unwrap()).unwrap(),
                mensagem
            );
        }
    }

    /// Os três verbos ficam no fim da lista do cliente, e o `Banidos` no fim
    /// da do servidor: um par 12 lê tudo o que já existia igual.
    #[test]
    fn as_variantes_novas_estao_no_fim_das_listas() {
        let do_cliente = crate::vocabulario::variantes::<ClientMessage>().unwrap();
        assert_eq!(
            do_cliente.get(56..),
            Some(
                &[
                    "EditMessage",
                    "UnbanPerson",
                    "ListBans",
                    "MidiaLigada",
                    "TelaPorMidia",
                    "RelatoDeRecepcao",
                    // O 14 (a ponte no servidor, ADR 0074), depois.
                    "EntroPelaPonte",
                    // O 15 (a voz e a tela pela nuvem), depois.
                    "NuvemPossivel",
                    "NuvemAbrir",
                    "NuvemPublicar",
                    "NuvemResposta",
                    "NuvemRecebido",
                    "NuvemCaiu",
                    "NuvemQueroPublicar",
                    // O 16 (a 2.0): primeiro o servidor cego (ADR 0076).
                    "CegoNovaEpoca",
                    "CegoEntregar",
                    "CegoCriarConvite",
                    "CegoPedirRemetente",
                    // 74–77: reservado ao importador (ADR 0077).
                    "ReservadoAoImportador74",
                    "ReservadoAoImportador75",
                    "ReservadoAoImportador76",
                    "ReservadoAoImportador77",
                    // O 17: a lista de quem tem a chave.
                    "CegoRegistrar",
                    // O 18: o banner do servidor.
                    "RemoveServerBanner",
                    // O 18: o selo do perfil.
                    "PublicarSelo",
                    // O 19: o dono muda os MODs à distância.
                    "DefinirConjuntoDeMods",
                    // O 20: a aparência pública (ADR 0080).
                    "PedirAparencia",
                    "DefinirAparenciaPublica"
                ][..]
            )
        );
        let do_servidor = crate::vocabulario::variantes::<ServerMessage>().unwrap();
        assert_eq!(
            do_servidor.get(66..),
            Some(
                &[
                    "Banidos",
                    "TelaPorMidia",
                    "FimDaTelaPorMidia",
                    "PelaPonte",
                    "NuvemAberta",
                    "NuvemPublicada",
                    "NuvemAssinar",
                    "NuvemFechou",
                    "ChaveDoGrupo",
                    "NuvemLigada",
                    "NuvemDesligada",
                    "NuvemSuaVez",
                    // O 16 (a 2.0): primeiro o servidor cego (ADR 0076).
                    "CegoEstado",
                    "CegoChaves",
                    "CegoGire",
                    "CegoFaltaChave",
                    "CegoEnvelopeDoConvite",
                    "CegoConviteCriado",
                    "CegoRemetente",
                    "CegoRecusado",
                    // 86: reservado ao importador (ADR 0077).
                    "ReservadoAoImportador86",
                    // O 17: a lista de quem tem a chave.
                    "CegoLista",
                    // O 18: o banner do servidor.
                    "ServerBannerChanged",
                    // O 18: o uso justo de tráfego.
                    "TetoDaTela",
                    // O 18: o selo do perfil.
                    "SeloDoMembro",
                    // O 18: o ícone animado do servidor.
                    "ServerIconImageChanged",
                    // O 19: o dono muda os MODs à distância.
                    "ConjuntoDeModsDefinido",
                    "ConjuntoDeModsRecusado",
                    // O 20: um lugar na chamada e a aparência pública (ADR 0080).
                    "ChamadaNoutroAparelho",
                    "AparenciaPublica",
                    "AparenciaPublicaDefinida"
                ][..]
            )
        );
    }

    /// A edição tem o teto do envio: editar não é porta para um corpo maior.
    #[test]
    fn a_edicao_tem_o_teto_do_envio() {
        let no_teto = ClientMessage::EditMessage {
            id: MessageId(1),
            body: "x".repeat(MAX_BODY_LEN),
        };
        assert!(encode(&no_teto).is_ok());
        let acima = ClientMessage::EditMessage {
            id: MessageId(1),
            body: "x".repeat(MAX_BODY_LEN + 1),
        };
        assert!(matches!(
            encode(&acima),
            Err(ControlError::FieldTooLong { field: "body", .. })
        ));
    }

    /// Uma parte cheia, com o maior de cada campo, cabe num quadro: o teto de
    /// banidos por parte é de quadro, e não de gosto.
    #[test]
    fn uma_parte_cheia_de_banidos_cabe_num_quadro() {
        let cheia = ServerMessage::Banidos {
            banidos: (0..MAX_BANIDOS_POR_PARTE)
                .map(|_| Banido {
                    person: PersonId(u64::MAX),
                    nickname: "n".repeat(MAX_NICKNAME_LEN),
                    reason: Some("r".repeat(MAX_ALERT_TEXT_LEN)),
                    expires_at: Some(i64::MIN),
                    issued_by: Some(PersonId(u64::MAX)),
                })
                .collect(),
            ultima: false,
        };
        let quadro = encode(&cheia).unwrap();
        assert!(quadro.len() <= MAX_FRAME_LEN, "{} bytes", quadro.len());
    }

    #[test]
    fn os_tetos_dos_banidos_valem_nos_dois_sentidos() {
        let demais = ServerMessage::Banidos {
            banidos: (0..=MAX_BANIDOS_POR_PARTE)
                .map(|i| banido(u64::try_from(i).unwrap()))
                .collect(),
            ultima: true,
        };
        assert!(matches!(
            encode(&demais),
            Err(ControlError::FieldTooLong {
                field: "banidos",
                ..
            })
        ));
        let mut longo = banido(1);
        longo.nickname = "n".repeat(MAX_NICKNAME_LEN + 1);
        assert!(matches!(
            encode(&ServerMessage::Banidos {
                banidos: vec![longo],
                ultima: true,
            }),
            Err(ControlError::FieldTooLong {
                field: "nickname",
                ..
            })
        ));
        let mut falador = banido(1);
        falador.reason = Some("r".repeat(MAX_ALERT_TEXT_LEN + 1));
        let quadro = {
            // Como um servidor que não validou o escreveria: o teto tem de
            // valer também para quem lê.
            let mut bytes = vec![PROTOCOL_VERSION];
            bytes.extend(
                postcard::to_allocvec(&ServerMessage::Banidos {
                    banidos: vec![falador],
                    ultima: true,
                })
                .unwrap(),
            );
            bytes
        };
        assert!(matches!(
            decode::<ServerMessage>(&quadro),
            Err(ControlError::FieldTooLong {
                field: "reason",
                ..
            })
        ));
    }
}

#[cfg(test)]
mod fora_do_ar {
    //! Os membros do servidor, conectados ou não: o grupo FORA DO AR da lista
    //! de pessoas (decisão D-fio-4 de 08/10/2026). Sem papéis e sem horário.
    use super::*;

    fn membro(id: u64, nickname: &str) -> Membro {
        Membro {
            id: PersonId(id),
            nickname: nickname.into(),
        }
    }

    #[test]
    fn as_tres_mensagens_vao_e_voltam() {
        for mensagem in [
            ServerMessage::Membros {
                membros: vec![membro(1, "maya"), membro(2, "shinji")],
                fim: false,
            },
            ServerMessage::Membros {
                membros: vec![],
                fim: true,
            },
            ServerMessage::MembroNovo {
                membro: membro(3, "asuka"),
            },
            ServerMessage::MembroBanido {
                person: PersonId(3),
            },
        ] {
            assert_eq!(
                decode::<ServerMessage>(&encode(&mensagem).unwrap()).unwrap(),
                mensagem
            );
        }
    }

    /// Uma parte cheia, com o maior identificador e o maior apelido, cabe num
    /// quadro: o teto de membros por parte é de quadro, e não de gosto.
    #[test]
    fn uma_parte_cheia_cabe_num_quadro() {
        let cheia = ServerMessage::Membros {
            membros: (0..MAX_MEMBROS_POR_PARTE)
                .map(|_| Membro {
                    id: PersonId(u64::MAX),
                    nickname: "n".repeat(MAX_NICKNAME_LEN),
                })
                .collect(),
            fim: false,
        };
        let quadro = encode(&cheia).unwrap();
        assert!(quadro.len() <= MAX_FRAME_LEN, "{} bytes", quadro.len());
    }

    #[test]
    fn os_tetos_valem_nos_dois_sentidos() {
        let demais = ServerMessage::Membros {
            membros: (0..=MAX_MEMBROS_POR_PARTE)
                .map(|i| membro(u64::try_from(i).unwrap(), "m"))
                .collect(),
            fim: true,
        };
        assert!(matches!(
            encode(&demais),
            Err(ControlError::FieldTooLong {
                field: "membros",
                ..
            })
        ));
        let longo = "n".repeat(MAX_NICKNAME_LEN + 1);
        assert!(matches!(
            encode(&ServerMessage::Membros {
                membros: vec![membro(1, &longo)],
                fim: true,
            }),
            Err(ControlError::FieldTooLong {
                field: "nickname",
                ..
            })
        ));
        assert!(matches!(
            encode(&ServerMessage::MembroNovo {
                membro: membro(1, &longo),
            }),
            Err(ControlError::FieldTooLong {
                field: "nickname",
                ..
            })
        ));
    }
}

#[cfg(test)]
mod a_api_de_mod_no_fio {
    //! D-fio-7: o anúncio diz a API de cada MOD, e o `Hello` diz as APIs que o
    //! cliente roda. É o que deixa um servidor recusar, antes do convite, quem
    //! não roda um MOD dele — e dizer «atualize o app».
    use super::*;

    fn hello(apis: Vec<u32>) -> ClientMessage {
        ClientMessage::Hello {
            join_secret: None,
            faixa: crate::version::FAIXA,
            client: "seele".into(),
            nickname: "maya".into(),
            public_key: vec![7; PUBLIC_KEY_LEN],
            apis_de_mod: apis,
            material_e2ee: None,
        }
    }

    #[test]
    fn o_hello_leva_as_apis_que_o_cliente_roda_e_tem_teto() {
        let com = hello(vec![6, 5]);
        assert_eq!(
            decode::<ClientMessage>(&encode(&com).unwrap()).unwrap(),
            com
        );
        assert!(encode(&hello(vec![6; MAX_APIS_DE_MOD])).is_ok());
        assert!(matches!(
            encode(&hello(vec![6; MAX_APIS_DE_MOD + 1])),
            Err(ControlError::FieldTooLong {
                field: "apis_de_mod",
                ..
            })
        ));
    }

    #[test]
    fn o_anuncio_diz_a_api_de_cada_mod() {
        let mut mods = vec![crate::mods::ModAnunciado {
            id: "autor/nome".into(),
            version: "1.0.0".into(),
            hash: "ab".repeat(32),
            repo: "https://github.com/autor/nome".into(),
            reach: vec![],
            no_servidor: false,
            api: 6,
            tema: false,
        }];
        let conjunto = crate::mods::hex(&crate::mods::identidade_do_conjunto(&mut mods));
        let anuncio = ServerMessage::ModsExigidos { mods, conjunto };
        let de_volta = decode::<ServerMessage>(&encode(&anuncio).unwrap()).unwrap();
        let ServerMessage::ModsExigidos { mods, .. } = de_volta else {
            panic!("o anúncio voltou como outra coisa");
        };
        assert_eq!(mods[0].api, 6);
    }
}

#[cfg(test)]
mod as_razoes_da_linha_1 {
    //! As razões de fim que a linha 1 acrescentou, do ordinal 18 em diante,
    //! numa lista só: as três da sala pessoal e a da API de MOD (decisão de
    //! 08/10/2026, `7abfb500`).
    use super::*;

    fn ordinal(razao: DisconnectReason) -> u8 {
        let quadro = encode(&ServerMessage::Disconnecting { reason: razao }).unwrap();
        quadro[2]
    }

    #[test]
    fn as_razoes_novas_moram_do_18_em_diante_nesta_ordem() {
        assert_eq!(ordinal(DisconnectReason::ChamadaEncerrada), 18);
        assert_eq!(ordinal(DisconnectReason::NinguemAtendeu), 19);
        assert_eq!(ordinal(DisconnectReason::ChamadaRecusada), 20);
        assert_eq!(ordinal(DisconnectReason::ModsDeOutraApi { apis: 0 }), 21);
    }

    #[test]
    fn a_razao_da_api_leva_as_apis_que_o_servidor_exige() {
        let razao = DisconnectReason::ModsDeOutraApi {
            apis: mascara_de_apis(&[7, 8]),
        };
        let quadro = encode(&ServerMessage::Disconnecting { reason: razao }).unwrap();
        let ServerMessage::Disconnecting {
            reason: DisconnectReason::ModsDeOutraApi { apis },
        } = decode::<ServerMessage>(&quadro).unwrap()
        else {
            panic!("a razão voltou como outra");
        };
        assert_eq!(apis_da_mascara(apis), vec![7, 8]);
    }

    #[test]
    fn a_mascara_vai_e_volta_e_ignora_o_que_nao_cabe() {
        assert_eq!(mascara_de_apis(&[]), 0);
        assert_eq!(mascara_de_apis(&[0]), 1);
        assert_eq!(mascara_de_apis(&[6]), 1 << 6);
        assert_eq!(mascara_de_apis(&[6, 6]), 1 << 6, "repetir não soma");
        assert_eq!(mascara_de_apis(&[63]), 1 << 63);
        assert_eq!(mascara_de_apis(&[64, 1_000]), 0, "acima de 63 não cabe");
        assert_eq!(
            apis_da_mascara(mascara_de_apis(&[3, 4, 5, 6])),
            vec![3, 4, 5, 6]
        );
        assert_eq!(apis_da_mascara(u64::MAX).len(), 64);
    }
}

#[cfg(test)]
mod os_hashes_do_navegador {
    //! Os certificados curtos do `h3`, anunciados depois do `Session` para o
    //! navegador guardar por `fp` (pedido da F4, item 17; ADR 0057).
    use super::*;
    use crate::transport::{
        ANTES_DA_JANELA, JANELAS_ANUNCIADAS, PASSO_DA_JANELA, VALIDADE_DO_CURTO,
    };

    const DIA: u64 = 24 * 60 * 60;

    /// As janelas como o `seeled` as gera: uma a cada passo, cada uma valendo
    /// a validade do curto a partir de um dia antes.
    fn janelas(quantas: usize) -> Vec<JanelaDoNavegador> {
        let inicio = 1_790_000_000_u64;
        (0..quantas)
            .map(|indice| {
                let nao_antes = inicio + u64::try_from(indice).unwrap() * PASSO_DA_JANELA.as_secs()
                    - ANTES_DA_JANELA.as_secs();
                JanelaDoNavegador {
                    hash: [u8::try_from(indice % 256).unwrap(); 32],
                    nao_antes,
                    nao_depois: nao_antes + VALIDADE_DO_CURTO.as_secs(),
                }
            })
            .collect()
    }

    #[test]
    fn as_janelas_anunciadas_vao_e_voltam_e_cabem_folgadas() {
        let mensagem = ServerMessage::HashesDoNavegador {
            janelas: janelas(JANELAS_ANUNCIADAS),
        };
        let quadro = encode(&mensagem).unwrap();
        assert!(
            quadro.len() < 4 * 1024,
            "{} bytes para 60 janelas",
            quadro.len()
        );
        assert_eq!(decode::<ServerMessage>(&quadro).unwrap(), mensagem);
    }

    #[test]
    fn as_janelas_tortas_sao_recusadas_nos_dois_sentidos() {
        let recusa =
            |janelas: Vec<JanelaDoNavegador>| encode(&ServerMessage::HashesDoNavegador { janelas });
        assert!(matches!(
            recusa(janelas(MAX_JANELAS_DO_NAVEGADOR + 1)),
            Err(ControlError::FieldTooLong {
                field: "janelas",
                ..
            })
        ));
        let mut ao_contrario = janelas(1);
        ao_contrario[0].nao_depois = ao_contrario[0].nao_antes;
        assert_eq!(
            recusa(ao_contrario),
            Err(ControlError::FieldOutOfRange { field: "janelas" })
        );
        let mut longa = janelas(1);
        longa[0].nao_depois = longa[0].nao_antes + 14 * DIA + 1;
        assert_eq!(
            recusa(longa),
            Err(ControlError::FieldOutOfRange { field: "janelas" })
        );
        let mut fora_de_ordem = janelas(2);
        fora_de_ordem.swap(0, 1);
        assert_eq!(
            recusa(fora_de_ordem),
            Err(ControlError::FieldOutOfRange { field: "janelas" })
        );
        assert!(
            recusa(vec![]).is_ok(),
            "sem janela nenhuma é um servidor sem h3"
        );
    }

    /// As contas das janelas: duas valem ao mesmo tempo, com sobreposição, e
    /// nenhuma passa do que os navegadores aceitam.
    #[test]
    fn as_contas_das_janelas_fecham() {
        assert!(
            VALIDADE_DO_CURTO.as_secs() <= 14 * DIA,
            "os navegadores recusam acima de 14 dias"
        );
        assert!(
            VALIDADE_DO_CURTO > PASSO_DA_JANELA,
            "sem sobreposição, há um instante sem janela"
        );
        assert_eq!(
            VALIDADE_DO_CURTO.as_secs() - PASSO_DA_JANELA.as_secs(),
            7 * DIA
        );
        const { assert!(JANELAS_ANUNCIADAS <= MAX_JANELAS_DO_NAVEGADOR) };
        assert_eq!(crate::transport::ALPN_DO_NAVEGADOR, b"h3");
    }
}

#[cfg(test)]
mod o_mod_e_o_tema_no_fio {
    //! O rascunho da API 6, §14 (decidido em 08/10/2026): o aviso da metade de
    //! servidor às janelas, e o tema como dado do servidor. Os tetos do fio são
    //! largos de propósito: um teto de fio não sobe numa 1.x, e o limite da API
    //! (1 KiB, 4 por segundo) fica no runtime.
    use super::*;

    fn aviso(mod_id: &str, carga: &str) -> ServerMessage {
        ServerMessage::ModAviso {
            mod_id: mod_id.into(),
            canal: Some(ChannelId(3)),
            carga: carga.into(),
        }
    }

    fn tema(mod_id: &str, valores: &str) -> ServerMessage {
        ServerMessage::TemaMudou {
            tema: Some(TemaDoServidor {
                mod_id: mod_id.into(),
                valores: valores.into(),
            }),
        }
    }

    #[test]
    fn as_duas_vao_e_voltam() {
        for mensagem in [
            aviso("seele/mesa", r#"{"rodada":2}"#),
            ServerMessage::ModAviso {
                mod_id: "seele/mesa".into(),
                canal: None,
                carga: "{}".into(),
            },
            tema("seele/estilo", r##"{"acento":"#c86b1f"}"##),
            ServerMessage::TemaMudou { tema: None },
        ] {
            assert_eq!(
                decode::<ServerMessage>(&encode(&mensagem).unwrap()).unwrap(),
                mensagem
            );
        }
    }

    /// No teto, as duas ainda cabem num quadro: o teto é largo, e não maior
    /// que o quadro.
    #[test]
    fn no_teto_as_duas_cabem_num_quadro() {
        let id = "a".repeat(MAX_ID_DO_MOD_NOS_PEDIDOS);
        let cheia = "x".repeat(MAX_CARGA_DE_MOD);
        assert!(encode(&aviso(&id, &cheia)).unwrap().len() <= MAX_FRAME_LEN);
        assert!(encode(&tema(&id, &cheia)).unwrap().len() <= MAX_FRAME_LEN);
    }

    #[test]
    fn acima_do_teto_e_sem_mod_sao_recusadas_nos_dois_sentidos() {
        let demais = "x".repeat(MAX_CARGA_DE_MOD + 1);
        assert!(matches!(
            encode(&aviso("seele/mesa", &demais)),
            Err(ControlError::FieldTooLong {
                field: "mod_carga",
                ..
            })
        ));
        assert!(matches!(
            encode(&tema("seele/estilo", &demais)),
            Err(ControlError::FieldTooLong {
                field: "tema_valores",
                ..
            })
        ));
        let id_longo = "a".repeat(MAX_ID_DO_MOD_NOS_PEDIDOS + 1);
        assert!(matches!(
            encode(&aviso(&id_longo, "{}")),
            Err(ControlError::FieldTooLong {
                field: "mod_id",
                ..
            })
        ));
        assert_eq!(
            encode(&aviso("", "{}")),
            Err(ControlError::FieldOutOfRange { field: "mod_id" })
        );
        assert_eq!(
            encode(&tema("", "{}")),
            Err(ControlError::FieldOutOfRange { field: "mod_id" })
        );
    }
}

#[cfg(test)]
mod a_recusa_legivel {
    //! A recusa por versão que toda build lê: `Disconnecting { Incompatible }`,
    //! com os bytes-ouro `[carimbo, 11, 0]`. Adendo de 08/10/2026, §5, e
    //! ADR 0058.
    use super::*;

    /// O 11 e o 0 são congelados, e o carimbo é o que quem recusa escolher:
    /// para todo byte, a recusa é estes três bytes e mais nada.
    #[test]
    fn os_bytes_ouro_da_recusa_sao_o_carimbo_onze_e_zero() {
        let incompativel = ServerMessage::Disconnecting {
            reason: DisconnectReason::Incompatible,
        };
        for carimbo in 0..=u8::MAX {
            assert_eq!(
                encode_em(carimbo, &incompativel).unwrap(),
                vec![carimbo, 11, 0],
                "a recusa carimbada com {carimbo} saiu diferente"
            );
        }
        assert_eq!(ORDINAL_DISCONNECTING, 11);
        assert_eq!(ORDINAL_INCOMPATIBLE, 0);
    }

    /// A 0.15.1 (protocolo 8, janela 1) só lê 7 e 8 no byte 0. Recebendo o
    /// próprio carimbo, ela lê `Incompatible` e diz «VERSÃO INCOMPATÍVEL», em
    /// vez de «não foi possível alcançar».
    #[test]
    fn um_par_de_antes_da_1_0_recebe_o_proprio_carimbo() {
        assert_eq!(recusa_por_versao(8), [8, 11, 0]);
        assert_eq!(recusa_por_versao(3), [3, 11, 0]);
    }

    /// Da linha 1 em diante, quem é recusado lê no byte 0 o número de quem
    /// recusou — e com ele a linha, por `version::linha_de`.
    #[test]
    fn um_par_da_linha_1_em_diante_le_o_numero_de_quem_recusa() {
        assert_eq!(recusa_por_versao(30), [PROTOCOL_VERSION, 11, 0]);
        assert_eq!(recusa_por_versao(9), [10, 11, 0]);
        assert_eq!(recusa_por_versao(10), [10, 11, 0]);
        assert_eq!(recusa_por_versao(11), [11, 11, 0]);
        assert_eq!(recusa_por_versao(u8::MAX), [PROTOCOL_VERSION, 11, 0]);
    }

    /// O servidor escreve a recusa pelo `encode` de todo `Disconnecting`, com
    /// [`carimbo_da_recusa`]. Para todo carimbo que um par mande, isso dá os
    /// mesmos bytes de [`recusa_por_versao`].
    #[test]
    fn a_recusa_pelo_encode_com_o_carimbo_da_recusa_e_a_mesma() {
        let incompativel = ServerMessage::Disconnecting {
            reason: DisconnectReason::Incompatible,
        };
        for do_par in 0..=u8::MAX {
            assert_eq!(
                encode_em(carimbo_da_recusa(do_par), &incompativel).unwrap(),
                recusa_por_versao(do_par).to_vec(),
                "a recusa ao carimbo {do_par} sai diferente pelos dois caminhos"
            );
        }
    }

    #[test]
    fn a_recusa_e_um_quadro_que_esta_build_decodifica_pelo_mesmo_caminho() {
        let quadro = recusa_por_versao(PROTOCOL_VERSION);
        assert_eq!(
            decode::<ServerMessage>(&quadro).unwrap(),
            ServerMessage::Disconnecting {
                reason: DisconnectReason::Incompatible
            }
        );
    }

    /// E quem recebe uma recusa carimbada fora da própria faixa sabe quem
    /// recusou pelo número que o `decode` devolve.
    #[test]
    fn quem_recebe_a_recusa_de_outra_linha_le_o_numero_dela() {
        let de_uma_linha_posterior = [PROTOCOL_VERSION + 20, 11, 0];
        assert_eq!(
            decode::<ServerMessage>(&de_uma_linha_posterior),
            Err(ControlError::UnsupportedVersion {
                found: PROTOCOL_VERSION + 20,
                expected: PROTOCOL_VERSION,
            })
        );
        assert_eq!(
            crate::version::linha_de(PROTOCOL_VERSION + 20),
            Some(crate::version::Linha::Posterior {
                numero: PROTOCOL_VERSION + 20
            })
        );
    }

    /// `encode` é `encode_em` com o número desta build: na 1.0, os dois são o
    /// mesmo quadro.
    #[test]
    fn encode_e_o_carimbo_desta_build() {
        let pong = ServerMessage::Pong { timestamp: 7 };
        assert_eq!(
            encode(&pong).unwrap(),
            encode_em(PROTOCOL_VERSION, &pong).unwrap()
        );
    }
}

#[cfg(test)]
mod a_mensagem_desconhecida {
    //! Uma variante de um vocabulário mais novo, na lista de cima, é pulada e
    //! contada, e não derruba o fluxo. Adendo de 08/10/2026, §6.
    use super::*;

    #[test]
    fn um_ordinal_alem_da_lista_e_pulado_e_nao_e_malformado() {
        // O primeiro ordinal que esta build não conhece, lido da própria
        // constante: um número escrito aqui viraria conhecido na próxima
        // variante, e o teste passaria a perguntar outra coisa.
        let alem = u8::try_from(ServerMessage::CONHECIDAS).unwrap();
        let quadro = [PROTOCOL_VERSION, alem, 0xAA, 0xBB];
        assert_eq!(
            decode_da_lista::<ServerMessage>(&quadro).unwrap(),
            Lido::Desconhecida {
                ordinal: ServerMessage::CONHECIDAS
            }
        );
        // O `decode` de sempre continua chamando isto de malformado: quem
        // pula é só quem pede.
        assert_eq!(
            decode::<ServerMessage>(&quadro),
            Err(ControlError::Malformed)
        );
        // E um ordinal conhecido com corpo errado continua malformado.
        assert_eq!(
            decode_da_lista::<ServerMessage>(&[PROTOCOL_VERSION, 1]),
            Err(ControlError::Malformed)
        );
    }

    #[test]
    fn uma_mensagem_conhecida_sai_inteira() {
        let pong = ServerMessage::Pong { timestamp: 7 };
        assert_eq!(
            decode_da_lista::<ServerMessage>(&encode(&pong).unwrap()).unwrap(),
            Lido::Mensagem(pong)
        );
        let ping = ClientMessage::Ping { timestamp: 7 };
        assert_eq!(
            decode_da_lista::<ClientMessage>(&encode(&ping).unwrap()).unwrap(),
            Lido::Mensagem(ping)
        );
    }

    #[test]
    fn um_ordinal_de_dois_bytes_tambem_e_desconhecido() {
        // 200 em varint são dois bytes: 0xC8 com o bit de continuação, e 0x01.
        let quadro = [PROTOCOL_VERSION, 0xC8, 0x01];
        assert_eq!(
            decode_da_lista::<ClientMessage>(&quadro).unwrap(),
            Lido::Desconhecida { ordinal: 200 }
        );
    }

    #[test]
    fn um_varint_que_nao_termina_e_malformado() {
        assert_eq!(
            decode_da_lista::<ClientMessage>(&[PROTOCOL_VERSION, 0x80, 0x80]),
            Err(ControlError::Malformed)
        );
        assert_eq!(
            decode_da_lista::<ClientMessage>(&[PROTOCOL_VERSION]),
            Err(ControlError::Malformed)
        );
    }

    #[test]
    fn o_carimbo_e_o_teto_continuam_sendo_conferidos_antes() {
        assert!(matches!(
            decode_da_lista::<ServerMessage>(&[8, 41]),
            Err(ControlError::UnsupportedVersion { found: 8, .. })
        ));
        assert_eq!(
            decode_da_lista::<ServerMessage>(&[]),
            Err(ControlError::Empty)
        );
        assert!(matches!(
            decode_da_lista::<ServerMessage>(&vec![PROTOCOL_VERSION; MAX_FRAME_LEN + 1]),
            Err(ControlError::TooLong { .. })
        ));
    }

    #[test]
    fn so_a_primeira_desconhecida_vai_para_o_registro() {
        let mut contagem = Desconhecidas::default();
        assert_eq!(contagem.total(), 0);
        assert!(contagem.contar(), "a primeira é a que se registra");
        assert!(!contagem.contar(), "a segunda só conta");
        assert_eq!(contagem.total(), 2);
    }

    /// As conhecidas de cada lista são as que o `serde` conta. Uma variante
    /// nova sem a constante acompanhar faria a build pular a própria mensagem.
    #[test]
    fn as_conhecidas_sao_as_que_o_serde_conta() {
        assert_eq!(
            crate::vocabulario::variantes::<ClientMessage>().map(<[_]>::len),
            Some(usize::try_from(ClientMessage::CONHECIDAS).unwrap())
        );
        assert_eq!(
            crate::vocabulario::variantes::<ServerMessage>().map(<[_]>::len),
            Some(usize::try_from(ServerMessage::CONHECIDAS).unwrap())
        );
    }

    proptest::proptest! {
        /// A superfície de bytes não confiáveis: nada aqui entra em pânico.
        #[test]
        fn nunca_entra_em_panico(bytes: Vec<u8>) {
            let _ = decode_da_lista::<ClientMessage>(&bytes);
            let _ = decode_da_lista::<ServerMessage>(&bytes);
        }
    }
}

#[cfg(test)]
mod o_assento_do_e2ee {
    //! Um campo novo numa mensagem que já existe não pode chegar numa 1.x,
    //! porque o postcard lê por posição. O assento do E2EE entra no 9, e vai
    //! sempre `None` no Servidor 1.0. Adendo de 08/10/2026, §10.
    use super::*;

    fn perfil(material: Option<Vec<u8>>) -> ServerMessage {
        ServerMessage::PersonJoined {
            voice_room: VoiceRoomId(1),
            profile: PersonProfile {
                id: PersonId(1),
                nickname: "maya".into(),
                roles: vec![],
                material_e2ee: material,
            },
            ssrc: Ssrc(1),
        }
    }

    fn hello(material: Option<Vec<u8>>) -> ClientMessage {
        ClientMessage::Hello {
            join_secret: None,
            faixa: crate::version::FAIXA,
            client: "seele".into(),
            nickname: "maya".into(),
            public_key: vec![7; PUBLIC_KEY_LEN],
            material_e2ee: material,
            apis_de_mod: Vec::new(),
        }
    }

    #[test]
    fn o_material_vai_e_volta_e_tem_teto_nos_dois_sentidos() {
        let cabe = perfil(Some(vec![7; MAX_MATERIAL_E2EE_LEN]));
        assert_eq!(
            decode::<ServerMessage>(&encode(&cabe).unwrap()).unwrap(),
            cabe
        );
        assert!(matches!(
            encode(&perfil(Some(vec![7; MAX_MATERIAL_E2EE_LEN + 1]))),
            Err(ControlError::FieldTooLong {
                field: "material_e2ee",
                ..
            })
        ));

        let cabe = hello(Some(vec![7; MAX_MATERIAL_E2EE_LEN]));
        assert_eq!(
            decode::<ClientMessage>(&encode(&cabe).unwrap()).unwrap(),
            cabe
        );
        assert!(matches!(
            encode(&hello(Some(vec![7; MAX_MATERIAL_E2EE_LEN + 1]))),
            Err(ControlError::FieldTooLong {
                field: "material_e2ee",
                ..
            })
        ));
    }

    /// Quem monta um quadro à mão também não passa do teto: a conferência vale
    /// na entrada, e não só na saída.
    #[test]
    fn um_material_grande_demais_feito_a_mao_e_recusado_na_entrada() {
        let mut quadro = encode(&hello(None)).unwrap();
        // O `None` do último campo é o último byte; troca-se por um `Some` de
        // 257 bytes escrito à mão: 1, depois o varint de 257 (0x81 0x02).
        assert_eq!(quadro.pop(), Some(0));
        quadro.extend([1, 0x81, 0x02]);
        quadro.extend(std::iter::repeat_n(7_u8, MAX_MATERIAL_E2EE_LEN + 1));
        assert!(matches!(
            decode::<ClientMessage>(&quadro),
            Err(ControlError::FieldTooLong {
                field: "material_e2ee",
                ..
            })
        ));
    }

    #[test]
    fn o_material_e_o_ultimo_campo_do_hello_e_none_e_um_byte() {
        assert_eq!(
            encode(&hello(None)).unwrap().last(),
            Some(&0),
            "None é o último byte do Hello"
        );
        assert_eq!(
            decode::<ServerMessage>(&encode(&perfil(None)).unwrap()).unwrap(),
            perfil(None)
        );
    }
}

#[cfg(test)]
mod o_ordinal_do_quadro {
    //! O ordinal que o servidor guarda de cada pedido, para dizer qual foi
    //! recusado (`AlertReason::PedidoRecusado`).
    use super::*;

    #[test]
    fn e_o_ordinal_que_o_serde_conta() {
        let quadro = encode(&ClientMessage::SetNickname {
            name: "maya".into(),
        })
        .unwrap();
        let nomes = crate::vocabulario::variantes::<ClientMessage>().unwrap();
        let posicao = nomes
            .iter()
            .position(|nome| *nome == "SetNickname")
            .unwrap();
        assert_eq!(ordinal_do_quadro(&quadro), u32::try_from(posicao).ok());
        assert_eq!(ordinal_do_quadro(&quadro), Some(29));
        assert_eq!(nome_do_pedido(29), Some("SetNickname"));
        assert_eq!(nome_do_pedido(ClientMessage::CONHECIDAS), None);
    }

    #[test]
    fn um_quadro_vazio_ou_cortado_nao_tem_ordinal() {
        assert_eq!(ordinal_do_quadro(&[]), None);
        assert_eq!(ordinal_do_quadro(&[PROTOCOL_VERSION]), None);
        assert_eq!(ordinal_do_quadro(&[PROTOCOL_VERSION, 0x80]), None);
    }
}

#[cfg(test)]
mod tags_testes {
    use super::*;
    #[test]
    fn tags_variante_nova_sem_mudar_quadros_dez() {
        let mensagem = ServerMessage::IdentidadeApresentada {
            pessoa: PersonId(1),
            base: "é".repeat(16),
            tag: "A001".into(),
        };
        assert_eq!(crate::vocabulario::desde(&mensagem), 11);
        let frame = encode_em(11, &mensagem).unwrap();
        assert_eq!(decode::<ServerMessage>(&frame).unwrap(), mensagem);
        let antigo = ServerMessage::PersonRenamed {
            person: PersonId(1),
            nickname: "teste#A001".into(),
        };
        let dez = encode_em(10, &antigo).unwrap();
        let onze = encode_em(11, &antigo).unwrap();
        assert_eq!(&dez[1..], &onze[1..]);
        assert_eq!(crate::version::VERSAO_MINIMA, 10);
        assert_eq!(crate::version::linha_de(11), crate::version::linha_de(10));
    }
}

#[cfg(test)]
mod a_ponte_no_servidor {
    //! **O protocolo 14: a entrada num servidor pela ponte de um amigo** (onda 4
    //! do alcance, parte A; ADR 0074).
    //!
    //! Três variantes novas, todas no fim das listas: a declaração de quem
    //! entra ([`ClientMessage::EntroPelaPonte`]), a marca na lista de pessoas
    //! ([`ServerMessage::PelaPonte`]) e a recusa de quem não aceita entradas
    //! pela ponte ([`DisconnectReason::PonteRecusada`]). Um par 13 não lê
    //! nenhuma delas, e nenhuma chega a ele.
    use super::*;
    use crate::vocabulario::{desde, desde_a_razao, desde_do_cliente};

    #[test]
    fn as_tres_sao_do_14() {
        assert_eq!(
            desde_do_cliente(&ClientMessage::EntroPelaPonte {
                ponte: "Maria".into()
            }),
            14
        );
        assert_eq!(
            desde(&ServerMessage::PelaPonte {
                pessoa: PersonId(1),
                ponte: Some("Maria".into()),
            }),
            14
        );
        assert_eq!(desde_a_razao(&DisconnectReason::PonteRecusada), 14);
        assert_eq!(
            desde(&ServerMessage::Disconnecting {
                reason: DisconnectReason::PonteRecusada
            }),
            14,
            "um par 13 não lê a despedida com a razão nova"
        );
    }

    #[test]
    fn a_declaracao_e_a_marca_vao_e_voltam() {
        let declaracao = ClientMessage::EntroPelaPonte {
            ponte: "Maria Ã".into(),
        };
        assert_eq!(
            decode::<ClientMessage>(&encode(&declaracao).unwrap()).unwrap(),
            declaracao
        );
        for ponte in [Some("Maria".to_owned()), None] {
            let marca = ServerMessage::PelaPonte {
                pessoa: PersonId(7),
                ponte,
            };
            assert_eq!(
                decode::<ServerMessage>(&encode(&marca).unwrap()).unwrap(),
                marca
            );
        }
        let recusa = ServerMessage::Disconnecting {
            reason: DisconnectReason::PonteRecusada,
        };
        assert_eq!(
            decode::<ServerMessage>(&encode(&recusa).unwrap()).unwrap(),
            recusa
        );
    }

    #[test]
    fn o_nome_da_ponte_tem_teto_e_nao_e_vazio() {
        let cabe = "é".repeat(MAX_NOME_DA_PONTE_LEN / 2);
        assert!(encode(&ClientMessage::EntroPelaPonte {
            ponte: cabe.clone()
        })
        .is_ok());
        let grande = format!("{cabe}x");
        assert!(matches!(
            encode(&ClientMessage::EntroPelaPonte {
                ponte: grande.clone()
            }),
            Err(ControlError::FieldTooLong { field: "ponte", .. })
        ));
        assert!(matches!(
            encode(&ServerMessage::PelaPonte {
                pessoa: PersonId(1),
                ponte: Some(grande),
            }),
            Err(ControlError::FieldTooLong { field: "ponte", .. })
        ));
        assert!(
            encode(&ClientMessage::EntroPelaPonte {
                ponte: String::new()
            })
            .is_err(),
            "uma declaração sem nome não diz de quem é a ponte"
        );
        assert!(
            encode(&ClientMessage::EntroPelaPonte {
                ponte: "Ma\nria".into()
            })
            .is_err(),
            "o nome vai para a lista de pessoas: nada de controle"
        );
    }

    /// Nasceram no fim das listas, nos ordinais 62 e 69, e ficam lá: o 15
    /// acrescentou depois deles.
    #[test]
    fn estao_no_fim_das_listas() {
        assert_eq!(
            ordinal_do_quadro(
                &encode(&ClientMessage::EntroPelaPonte {
                    ponte: "Maria".into()
                })
                .unwrap()
            ),
            Some(62)
        );
        assert_eq!(
            ordinal_do_quadro(
                &encode(&ServerMessage::PelaPonte {
                    pessoa: PersonId(1),
                    ponte: None,
                })
                .unwrap()
            ),
            Some(69)
        );
    }
}

#[cfg(test)]
mod a_nuvem {
    //! **O protocolo 15: a voz e a tela pela nuvem de quem hospeda** (desenho
    //! de 02/12/2026, plano N3).
    //!
    //! Doze variantes novas, todas no fim das listas, e nenhuma sai para um par
    //! 14: só os tipos, o vocabulário e os exemplares. Quem as usa é a onda 2.
    use super::*;
    use crate::nuvem::{
        FaixaAssinada, FaixaPublicada, MotivoDaNuvem, RemetenteDaFaixa, TipoDeFaixa,
        MAX_FAIXAS_POR_MENSAGEM, MAX_MID_LEN, MAX_SDP_LEN,
    };
    use crate::vocabulario::{desde, desde_do_cliente};

    fn sdp(len: usize) -> String {
        "v".repeat(len)
    }

    fn mid(n: usize) -> String {
        format!("{n:0>width$}", width = MAX_MID_LEN)
    }

    fn do_cliente() -> Vec<ClientMessage> {
        vec![
            ClientMessage::NuvemPossivel,
            ClientMessage::NuvemAbrir {
                oferta: "v=0 oferta".into(),
            },
            ClientMessage::NuvemPublicar {
                oferta: "v=0 publica".into(),
                faixas: vec![
                    FaixaPublicada {
                        mid: "0".into(),
                        tipo: TipoDeFaixa::Voz,
                    },
                    FaixaPublicada {
                        mid: "1".into(),
                        tipo: TipoDeFaixa::Tela,
                    },
                    FaixaPublicada {
                        mid: "2".into(),
                        tipo: TipoDeFaixa::SomDaTela,
                    },
                ],
            },
            ClientMessage::NuvemResposta {
                resposta: "v=0 resposta".into(),
            },
            ClientMessage::NuvemRecebido { bytes: 123_456_789 },
            ClientMessage::NuvemCaiu,
            ClientMessage::NuvemQueroPublicar,
        ]
    }

    fn do_servidor() -> Vec<ServerMessage> {
        vec![
            ServerMessage::NuvemAberta {
                resposta: "v=0 aberta".into(),
            },
            ServerMessage::NuvemPublicada {
                resposta: "v=0 publicada".into(),
                remetentes: vec![
                    RemetenteDaFaixa {
                        mid: "0".into(),
                        remetente: 17,
                    },
                    RemetenteDaFaixa {
                        mid: "1".into(),
                        remetente: 18,
                    },
                ],
            },
            ServerMessage::NuvemAssinar {
                oferta: "v=0 assine".into(),
                faixas: vec![
                    FaixaAssinada {
                        mid: "3".into(),
                        pessoa: PersonId(7),
                        tipo: TipoDeFaixa::Voz,
                        remetente: 9,
                    },
                    FaixaAssinada {
                        mid: "4".into(),
                        pessoa: PersonId(8),
                        tipo: TipoDeFaixa::Camera,
                        remetente: 9,
                    },
                ],
            },
            ServerMessage::NuvemFechou {
                mids: vec!["3".into(), "4".into()],
            },
            ServerMessage::ChaveDoGrupo {
                epoca: 3,
                chave: crate::cifra_de_midia::BytesDaChave([0x42; 32]),
            },
            ServerMessage::NuvemLigada,
            ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Cota,
            },
            ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Falha,
            },
            ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Desligada,
            },
            ServerMessage::NuvemSuaVez,
        ]
    }

    #[test]
    fn todas_sao_do_15_e_o_15_e_o_desta_build() {
        // O 15 nunca saiu: a 2.0 fala o 16, que o contém (ADR 0076), e a
        // lista de quem tem a chave, o 17, o banner do servidor, o 18, e o
        // dono mudando os MODs à distância, o 19, e a aparência pública e um
        // lugar na chamada, o 20.
        assert_eq!(PROTOCOL_VERSION, 20);
        for m in do_cliente() {
            assert_eq!(desde_do_cliente(&m), 15, "{m:?}");
        }
        for m in do_servidor() {
            assert_eq!(desde(&m), 15, "{m:?}");
        }
    }

    #[test]
    fn cada_uma_vai_e_volta() {
        for m in do_cliente() {
            assert_eq!(decode::<ClientMessage>(&encode(&m).unwrap()).unwrap(), m);
        }
        for m in do_servidor() {
            assert_eq!(decode::<ServerMessage>(&encode(&m).unwrap()).unwrap(), m);
        }
    }

    /// Um par 14 não lê nenhuma: o carimbo 14 de cada uma é recusado por quem
    /// manda (o portão é `desde`), e o ordinal fica além do que o 14 conhece.
    #[test]
    fn um_par_14_nunca_recebe_nenhuma() {
        for m in do_servidor() {
            assert!(desde(&m) > 14, "{m:?} sairia para um par 14");
            let ordinal = *encode(&m).unwrap().get(1).unwrap();
            assert!(u32::from(ordinal) >= 70, "{m:?} pegou um ordinal do 14");
        }
        for m in do_cliente() {
            assert!(
                desde_do_cliente(&m) > 14,
                "{m:?} sairia para um servidor 14"
            );
            let ordinal = *encode(&m).unwrap().get(1).unwrap();
            assert!(u32::from(ordinal) >= 63, "{m:?} pegou um ordinal do 14");
        }
    }

    #[test]
    fn o_sdp_tem_teto_e_nao_e_vazio() {
        assert!(encode(&ClientMessage::NuvemAbrir {
            oferta: sdp(MAX_SDP_LEN)
        })
        .is_ok());
        assert!(matches!(
            encode(&ClientMessage::NuvemAbrir {
                oferta: sdp(MAX_SDP_LEN + 1)
            }),
            Err(ControlError::FieldTooLong { field: "sdp", .. })
        ));
        assert!(matches!(
            encode(&ServerMessage::NuvemAberta {
                resposta: String::new()
            }),
            Err(ControlError::FieldOutOfRange { field: "sdp" })
        ));
        for m in [
            ServerMessage::NuvemPublicada {
                resposta: sdp(MAX_SDP_LEN + 1),
                remetentes: Vec::new(),
            },
            ServerMessage::NuvemAssinar {
                oferta: sdp(MAX_SDP_LEN + 1),
                faixas: Vec::new(),
            },
        ] {
            assert!(matches!(
                encode(&m),
                Err(ControlError::FieldTooLong { field: "sdp", .. })
            ));
        }
        assert!(matches!(
            encode(&ClientMessage::NuvemResposta {
                resposta: sdp(MAX_SDP_LEN + 1)
            }),
            Err(ControlError::FieldTooLong { field: "sdp", .. })
        ));
    }

    #[test]
    fn as_faixas_e_os_mids_tem_teto() {
        let publicada = |n: usize, mid_len: usize| ClientMessage::NuvemPublicar {
            oferta: sdp(10),
            faixas: (0..n)
                .map(|_| FaixaPublicada {
                    mid: "m".repeat(mid_len),
                    tipo: TipoDeFaixa::Voz,
                })
                .collect(),
        };
        assert!(encode(&publicada(MAX_FAIXAS_POR_MENSAGEM, MAX_MID_LEN)).is_ok());
        assert!(matches!(
            encode(&publicada(MAX_FAIXAS_POR_MENSAGEM + 1, 1)),
            Err(ControlError::FieldTooLong {
                field: "faixas",
                ..
            })
        ));
        assert!(matches!(
            encode(&publicada(1, MAX_MID_LEN + 1)),
            Err(ControlError::FieldTooLong { field: "mid", .. })
        ));
        assert!(matches!(
            encode(&publicada(1, 0)),
            Err(ControlError::FieldOutOfRange { field: "mid" })
        ));
        let assinar = |n: usize| ServerMessage::NuvemAssinar {
            oferta: sdp(10),
            faixas: (0..n)
                .map(|i| FaixaAssinada {
                    mid: mid(i),
                    pessoa: PersonId(u64::MAX),
                    tipo: TipoDeFaixa::Tela,
                    remetente: 9,
                })
                .collect(),
        };
        assert!(encode(&assinar(MAX_FAIXAS_POR_MENSAGEM)).is_ok());
        assert!(matches!(
            encode(&assinar(MAX_FAIXAS_POR_MENSAGEM + 1)),
            Err(ControlError::FieldTooLong {
                field: "faixas",
                ..
            })
        ));
        let publicada = |n: usize| ServerMessage::NuvemPublicada {
            resposta: sdp(10),
            remetentes: (0..n)
                .map(|i| RemetenteDaFaixa {
                    mid: mid(i),
                    remetente: u32::MAX,
                })
                .collect(),
        };
        assert!(encode(&publicada(MAX_FAIXAS_POR_MENSAGEM)).is_ok());
        assert!(matches!(
            encode(&publicada(MAX_FAIXAS_POR_MENSAGEM + 1)),
            Err(ControlError::FieldTooLong {
                field: "faixas",
                ..
            })
        ));
        let fechou = |mids: Vec<String>| ServerMessage::NuvemFechou { mids };
        assert!(encode(&fechou((0..MAX_FAIXAS_POR_MENSAGEM).map(mid).collect())).is_ok());
        assert!(matches!(
            encode(&fechou((0..=MAX_FAIXAS_POR_MENSAGEM).map(mid).collect())),
            Err(ControlError::FieldTooLong { field: "mids", .. })
        ));
        assert!(matches!(
            encode(&fechou(vec!["m".repeat(MAX_MID_LEN + 1)])),
            Err(ControlError::FieldTooLong { field: "mid", .. })
        ));
    }

    /// O pior caso de cada mensagem com SDP — o SDP no teto e as 32 faixas
    /// com o `mid` no teto e a maior pessoa — cabe num quadro: o teto do SDP
    /// é o que sobra de [`MAX_FRAME_LEN`].
    #[test]
    fn o_pior_caso_cabe_num_quadro() {
        let faixas_publicadas: Vec<FaixaPublicada> = (0..MAX_FAIXAS_POR_MENSAGEM)
            .map(|i| FaixaPublicada {
                mid: mid(i),
                tipo: TipoDeFaixa::SomDaTela,
            })
            .collect();
        let faixas_assinadas: Vec<FaixaAssinada> = (0..MAX_FAIXAS_POR_MENSAGEM)
            .map(|i| FaixaAssinada {
                mid: mid(i),
                pessoa: PersonId(u64::MAX),
                tipo: TipoDeFaixa::SomDaTela,
                remetente: 9,
            })
            .collect();
        let quadros = [
            encode(&ClientMessage::NuvemPublicar {
                oferta: sdp(MAX_SDP_LEN),
                faixas: faixas_publicadas,
            }),
            encode(&ServerMessage::NuvemAssinar {
                oferta: sdp(MAX_SDP_LEN),
                faixas: faixas_assinadas,
            }),
            encode(&ServerMessage::NuvemPublicada {
                resposta: sdp(MAX_SDP_LEN),
                remetentes: (0..MAX_FAIXAS_POR_MENSAGEM)
                    .map(|i| RemetenteDaFaixa {
                        mid: mid(i),
                        remetente: u32::MAX,
                    })
                    .collect(),
            }),
        ];
        for q in quadros {
            assert!(q.unwrap().len() <= MAX_FRAME_LEN);
        }
    }

    /// A chave do grupo vai no fio e **não** no log: o `Debug` da mensagem a
    /// esconde.
    #[test]
    fn a_chave_do_grupo_nao_aparece_no_debug() {
        let m = ServerMessage::ChaveDoGrupo {
            epoca: 9,
            chave: crate::cifra_de_midia::BytesDaChave([0xab; 32]),
        };
        let texto = format!("{m:?}");
        assert!(texto.contains('9'));
        assert!(!texto.contains("171"), "{texto}");
    }

    /// Os dois enums novos que viajam dentro das mensagens, na ordem do fio.
    #[test]
    fn os_enums_novos_tem_a_ordem_do_desenho() {
        assert_eq!(
            crate::vocabulario::variantes::<TipoDeFaixa>(),
            Some(&["Voz", "Tela", "Camera", "SomDaTela"][..])
        );
        assert_eq!(
            crate::vocabulario::variantes::<MotivoDaNuvem>(),
            Some(&["Cota", "Falha", "Desligada"][..])
        );
    }
}
