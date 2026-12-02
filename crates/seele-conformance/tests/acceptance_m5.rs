//! The `seele-ffi` surface, exercised against a real server.
//!
//! `specs/06-clientes-gui.md` specifies this surface and the rules it must
//! keep. The unit tests in `seele-ffi` pin the shapes; what is here is the part
//! they cannot check — that a graphical shell holding one of these handles can
//! actually connect, see the room, say something, and be heard.
//!
//! The desktop client is a thin adapter over exactly these calls. If a test
//! here needs something the surface does not offer, the surface is incomplete
//! and the app would have reached around it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use seele_ffi::{
    ConnectConfig, Connection, ConnectionError, Event, EventListener, LinkTrust, Trust,
};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod apelido;
mod vaga;

const VOICE_ROOM: u32 = 1;
const CHANNEL: u32 = 1;
const WAIT: Duration = Duration::from_secs(5);

async fn start() -> Result<(SocketAddr, Arc<Daemon>)> {
    start_com_dono(None).await
}

/// O mesmo, com o proprietário declarado pela impressão da chave dele (ADR
/// 0064). Desde a 0.17, a primeira conta **não** vira mais Comandante: quem
/// pode tudo é o proprietário que a máquina que hospeda declarou.
async fn start_com_dono(proprietario: Option<String>) -> Result<(SocketAddr, Arc<Daemon>)> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::Memory,
        proprietario,
        ..ServerConfig::default()
    };
    let server = Arc::new(Daemon::bind(config).await?);
    let address = server.local_addr()?;
    let accepting = Arc::clone(&server);
    tokio::spawn(async move {
        let _ = accepting.run().await;
    });
    Ok((address, server))
}

/// A scratch directory, so each connection is a different person.
///
/// ADR 0017 binds a nickname to the identity that claimed it, which is exactly
/// what makes two tests sharing a home directory fight over a name.
///
/// # Uma pasta nova por chamada, e não a mesma apagada
///
/// Ela apagava: `remove_dir_all` no mesmo caminho, a cada chamada. Três apelidos
/// deste arquivo — `rafael`, `carla` e `rei` — são usados por **testes
/// diferentes**, então o segundo teste apagava a pasta do primeiro.
///
/// No Unix isso passa: apagar um arquivo aberto é legal, e o descritor de quem
/// ainda o tem continua valendo. **No Windows não.** Um diretório com arquivo
/// aberto não é removido; ele fica *pendente de remoção*, e o `create_dir_all`
/// que vem logo em seguida bate em `ERROR_ACCESS_DENIED`. O que chega em cima é
/// `IdentityUnavailable`, que não fala de pasta nenhuma:
///
/// ```text
/// Error: IdentityUnavailable
/// Error: IdentityUnavailable
/// test result: FAILED. 13 passed; 2 failed
/// ```
///
/// A conexão anterior ainda estava sendo recolhida — `Connection` fecha o
/// endpoint QUIC numa tarefa de fundo —, e é por isso que falhavam **duas** e
/// não todas: só as que perderam a corrida.
///
/// Um contador em vez do apagar resolve os dois lados de uma vez. Nada é
/// removido, então não há corrida; e cada conexão nasce numa pasta que ninguém
/// tocou, que é o que faz o `Trust::FirstContact` logo abaixo ser uma afirmação
/// e não uma esperança.
///
/// Nenhum teste deste arquivo reconecta com o mesmo apelido no mesmo servidor,
/// que é o único caso em que uma identidade nova mudaria a resposta.
fn home(name: &str) -> String {
    static QUANTAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = QUANTAS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    let mut path = std::env::temp_dir();
    path.push(format!("seele-ffi-test-{name}-{}-{n}", std::process::id()));
    path.to_string_lossy().into_owned()
}

fn connect(address: SocketAddr, nickname: &str) -> Result<Arc<Connection>, ConnectionError> {
    connect_em(address, nickname, home(nickname))
}

/// Uma pasta nova e a impressão da chave que ela vai usar — para declarar o
/// proprietário **antes** de o servidor nascer, como a máquina que hospeda faz.
fn home_do_dono(nickname: &str) -> (String, String) {
    let pasta = home(nickname);
    let impressao = seele_ffi::impressao_desta_maquina(&pasta).expect("a identidade desta pasta");
    (pasta, impressao)
}

fn connect_em(
    address: SocketAddr,
    nickname: &str,
    home: String,
) -> Result<Arc<Connection>, ConnectionError> {
    // `seele-ffi`'s unit tests cover the two ends of this — what goes into
    // `Destino`, and how a `Verdict` maps to a `Trust` — and neither of them
    // touches the one channel that puts the second inside the value `connect`
    // hands back. Replacing that channel with a constant `Trust::Known` left the
    // whole workspace green: the shell would announce nothing on first contact
    // and nothing on a disagreeing link, pinning every key in silence, which is
    // the defect this branch exists to remove.
    //
    // `home()` hands back a directory nobody has touched, so every connection
    // here is a genuine first contact with a server that was just born. Saying
    // so out loud is what makes the constant impossible.
    Connection::connect(ConnectConfig {
        server: address.to_string(),
        alternate_servers: Vec::new(),
        nickname: nickname.to_owned(),
        home,
        join_secret: None,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        // No sound card on a CI box, and the text half needs none.
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    })
    .map(|(connection, trust)| {
        assert!(
            matches!(trust, Trust::FirstContact { .. }),
            "a fresh home against a fresh Server is first contact, and the shell \
             was told {trust:?}"
        );
        connection
    })
}

/// Records what the shell would have been woken for.
#[derive(Default)]
struct Recorder(Mutex<Vec<Event>>);

impl EventListener for Recorder {
    fn on_event(&self, event: Event) {
        if let Ok(mut seen) = self.0.lock() {
            seen.push(event);
        }
    }
}

impl Recorder {
    fn saw<F: Fn(&Event) -> bool>(&self, matches: F) -> bool {
        self.0
            .lock()
            .map(|seen| seen.iter().any(matches))
            .unwrap_or(false)
    }
}

/// Polls the snapshot until it says what the test is waiting for.
fn until<F: Fn(&Connection) -> bool>(connection: &Connection, done: F) -> bool {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if done(connection) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done(connection)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shell_connects_and_the_snapshot_describes_the_server() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;

    // `connect` blocks, and a shell must call it off the thread that draws.
    // Here that is `spawn_blocking`, which is what the Tauri command does too.
    let connection = tokio::task::spawn_blocking(move || connect(address, "marcela")).await??;

    // O apelido volta com a marca da chave desde a 0.18 (`marcela#XXXX`), e
    // ela vem com a lista de presentes, um instante **depois** de `connect`
    // devolver: até lá o retrato traz o apelido pedido. Ler o retrato na
    // hora reprovava a maioria das rodadas (4 de 6 no Mac, 2 de 3 no Windows,
    // medido em 11/11/2026) por uma corrida que a tela não tem — ela é
    // redesenhada quando a lista chega.
    assert!(
        until(&connection, |c| apelido::marca(&c.snapshot().nickname)
            .is_some()),
        "a marca da chave não chegou ao apelido: {:?}",
        connection.snapshot().nickname
    );
    let snapshot = connection.snapshot();
    assert_eq!(snapshot.link_state, LinkTrust::Verified);
    assert_eq!(snapshot.server, "Casa");
    assert_eq!(apelido::base(&snapshot.nickname), "marcela");
    assert!(
        apelido::marca(&snapshot.nickname).is_some(),
        "o apelido não trouxe a marca da chave: {:?}",
        snapshot.nickname
    );
    assert!(snapshot.me.is_some());
    assert!(
        !snapshot.voice_rooms.is_empty(),
        "no voice_rooms in the snapshot"
    );
    assert!(!snapshot.audio_available, "audio was off for this session");
    assert!(snapshot.ended.is_none());

    server.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn entering_a_voice_room_puts_us_on_our_own_roster() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;
    let connection = tokio::task::spawn_blocking(move || connect(address, "rei")).await??;

    connection.enter_voice_room(VOICE_ROOM, None)?;

    assert!(
        until(&connection, |connection| {
            let snapshot = connection.snapshot();
            snapshot.voice_rooms.iter().any(|voice_room| {
                voice_room.occupied_by_us && voice_room.people.iter().any(|p| p.is_self)
            })
        }),
        "we entered a voice room and are not on its roster"
    );

    server.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_a_voice_room_takes_us_off_our_own_roster() -> Result<()> {
    let _vaga = vaga::minha();
    // The mirror of the test above, and it was missing.
    //
    // The server does not echo `PersonLeft` to the person who caused it — "they
    // already know" — so this side of the roster is the shell's own
    // bookkeeping. `enter_voice_room` did it and `leave_voice_room` did not, and the
    // asymmetry is invisible from inside `Room`, which both halves are correct
    // about: the seat that never got cleared was cleared on the *server* and on
    // every *other* client.
    //
    // Reported from a real session twice over, as two complaints that turn out
    // to be one: "não dá pra sair de uma jaula e deixá-la vazia" — the sala de voz
    // never empties on the screen of the person who left it — and "o usuário
    // está numa jaula com outro, mas o segundo não consegue ver esse usuário" —
    // which is the same picture from the other chair, where the server is right
    // and the leaver's own screen is the one lying.
    let (address, server) = start().await?;
    let connection = tokio::task::spawn_blocking(move || connect(address, "rei")).await??;

    connection.enter_voice_room(VOICE_ROOM, None)?;
    assert!(
        until(&connection, |connection| {
            connection.snapshot().voice_rooms.iter().any(|voice_room| {
                voice_room.occupied_by_us && voice_room.people.iter().any(|p| p.is_self)
            })
        }),
        "we entered a voice room and are not on its roster"
    );

    connection.leave_voice_room()?;

    assert!(
        until(&connection, |connection| {
            let snapshot = connection.snapshot();
            !snapshot.voice_rooms.iter().any(|voice_room| {
                voice_room.occupied_by_us || voice_room.people.iter().any(|p| p.is_self)
            })
        }),
        "we left the voice room and our own screen still draws us in it: {:?}",
        connection
            .snapshot()
            .voice_rooms
            .iter()
            .map(|voice_room| (
                voice_room.occupied_by_us,
                voice_room.people.iter().filter(|p| p.is_self).count()
            ))
            .collect::<Vec<_>>()
    );

    // And the way back in still works, which is the part of this that was a
    // trap rather than a wrong picture. The screen draws `SAIR DA JAULA` when
    // `occupied_by_us` is true and sends `leave_voice_room` when it is pressed. With
    // the seat never clearing, that button stayed on `SAIR DA JAULA` for the
    // rest of the session and every press ejected again: the voice room could not be
    // left on screen **and could not be re-entered**.
    connection.enter_voice_room(VOICE_ROOM, None)?;
    assert!(
        until(&connection, |connection| {
            connection.snapshot().voice_rooms.iter().any(|voice_room| {
                voice_room.occupied_by_us && voice_room.people.iter().any(|p| p.is_self)
            })
        }),
        "we could not walk back into the voice room we had just left"
    );

    server.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn two_shells_hold_a_conversation() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;

    let speaker = tokio::task::spawn_blocking(move || connect(address, "rafael")).await??;
    let listener = tokio::task::spawn_blocking(move || connect(address, "carla")).await??;

    let heard = Arc::new(Recorder::default());
    listener.subscribe(Arc::clone(&heard) as Arc<dyn EventListener>);

    for connection in [&speaker, &listener] {
        connection.enter_voice_room(VOICE_ROOM, None)?;
        connection.open_channel(CHANNEL)?;
    }

    speaker.send_message(CHANNEL, "sync caiu aqui".into())?;

    assert!(
        until(&listener, |connection| {
            connection
                .messages()
                .iter()
                .any(|m| m.body == "sync caiu aqui")
        }),
        "the message never reached the other shell"
    );
    assert!(
        heard.saw(|event| matches!(event, Event::MessagesChanged)),
        "the shell was never woken to redraw"
    );

    // Attribution, and the server's own clock rather than the arrival time.
    let mensagens = listener.messages();
    let message = mensagens
        .iter()
        .find(|m| m.body == "sync caiu aqui")
        .expect("message");
    // Quem falou, com a marca da chave dele: o mesmo apelido que a sessão
    // dele conhece.
    assert_eq!(message.author_nickname, speaker.snapshot().nickname);
    assert_eq!(apelido::base(&message.author_nickname), "rafael");
    assert!(!message.own);
    assert!(message.at_seconds > 0, "no timestamp: {message:?}");

    server.shutdown();
    Ok(())
}

/// Muting is announced, not just applied.
///
/// `specs/07-estetica.md` gives the mudo a marker in the roster,
/// which only means something if the other side ever sees it. Before this the
/// server ignored the message outright and the marker could never light up.
#[tokio::test(flavor = "multi_thread")]
async fn a_muted_mic_is_visible_to_everybody_else() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;

    let muted = tokio::task::spawn_blocking(move || connect(address, "helena")).await??;
    let watcher = tokio::task::spawn_blocking(move || connect(address, "daniel")).await??;

    muted.enter_voice_room(VOICE_ROOM, None)?;
    watcher.enter_voice_room(VOICE_ROOM, None)?;
    assert!(
        until(&watcher, |connection| {
            let snapshot = connection.snapshot();
            snapshot.voice_rooms.iter().any(|voice_room| {
                voice_room
                    .people
                    .iter()
                    .any(|person| apelido::base(&person.nickname) == "helena")
            })
        }),
        "the other person never appeared"
    );

    muted.set_muted(true)?;

    assert!(
        until(&watcher, |connection| {
            let snapshot = connection.snapshot();
            snapshot.voice_rooms.iter().any(|voice_room| {
                voice_room
                    .people
                    .iter()
                    .any(|person| apelido::base(&person.nickname) == "helena" && person.muted)
            })
        }),
        "a mute was applied locally and never announced"
    );

    server.shutdown();
    Ok(())
}

/// A shell arriving late reads what was already said.
///
/// The M5 acceptance criterion in `specs/06-clientes-gui.md`: "mesma sessão
/// pode ser retomada em outro cliente sem perda de histórico."
#[tokio::test(flavor = "multi_thread")]
async fn a_second_client_resumes_the_conversation_with_its_history() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;

    let first = tokio::task::spawn_blocking(move || connect(address, "maya")).await??;
    first.enter_voice_room(VOICE_ROOM, None)?;
    first.open_channel(CHANNEL)?;
    first.send_message(CHANNEL, "primeira coisa dita".into())?;
    // **A confirmada, e não a pendente** — o mesmo defeito que `moderacao.rs`
    // consertou. `messages()` traz a pendente desde o envio (`send_message`
    // a anota antes do comando), e esperar «não vazio» voltava na primeira
    // volta, sem esperar gravação nenhuma: a primeira sessão podia acabar
    // antes de o servidor gravar, e a segunda via a sala vazia. Reprovou assim
    // uma vez na conformidade inteira, sob carga, e passou 40 de 40 sozinho.
    // Uma confirmada tem o id do servidor; a pendente tem zero.
    assert!(
        until(&first, |connection| connection
            .messages()
            .iter()
            .any(|mensagem| mensagem.id != 0)),
        "the message was never committed"
    );
    // Ending the first session is what makes this a resumption rather than two
    // clients watching at once.
    first.disconnect();
    drop(first);

    let second = tokio::task::spawn_blocking(move || connect(address, "makoto")).await??;
    second.open_channel(CHANNEL)?;

    assert!(
        until(&second, |connection| {
            connection
                .messages()
                .iter()
                .any(|m| m.body == "primeira coisa dita")
        }),
        "a client that arrived late saw an empty room"
    );

    let mensagens = second.messages();
    let message = mensagens
        .iter()
        .find(|m| m.body == "primeira coisa dita")
        .expect("message");
    assert_eq!(apelido::base(&message.author_nickname), "maya");
    assert!(
        message.at_seconds > 1_600_000_000,
        "history with no time on it — or with the wrong unit, which reads as \
         1970 and is the same loss with extra confusion: {message:?}"
    );

    server.shutdown();
    Ok(())
}

/// O critério de aceite de M5, entre as duas cascas de verdade.
///
/// `specs/06-clientes-gui.md`: "mesma sessão pode ser retomada em outro cliente
/// sem perda de histórico." Os outros testes deste arquivo usam dois handles da
/// FFI, o que prova a retomada mas não a travessia — este usa o caminho do
/// `connection` de um lado e o do app do outro, que é o que a frase quer dizer.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_started_in_the_terminal_resumes_in_the_desktop() -> Result<()> {
    let _vaga = vaga::minha();
    use seele_core::{Client, MemoryPinStore, Room};
    use seele_proto::ids::{ChannelId, ClientMessageId, VoiceRoomId};

    let (address, server) = start().await?;

    // ---- o lado do `connection`: seele-core cru, com o mesmo Room que a TUI projeta.
    let mut terminal = Client::connect(
        address,
        "localhost",
        &address.to_string(),
        "marcela",
        &ed25519_dalek::SigningKey::from_bytes(&[42; 32]),
        Arc::new(MemoryPinStore::new()),
        None,
        None,
    )
    .await?;

    let mut room = Room::new();
    room.adopt(terminal.session(), "marcela");
    terminal
        .enter_voice_room(VoiceRoomId(VOICE_ROOM), None)
        .await?;
    room.enter_voice_room(VoiceRoomId(VOICE_ROOM));
    terminal.join_channel(ChannelId(CHANNEL)).await?;
    room.open_channel(ChannelId(CHANNEL));
    terminal
        .send_message(
            ChannelId(CHANNEL),
            "dito no terminal",
            None,
            ClientMessageId(1),
        )
        .await?;

    // Espera a mensagem voltar, que é quando ela está durável.
    //
    // O prazo já foi de vinte segundos, quando eu achava que o problema era
    // lentidão do runner. Não era: o `select!` da sessão cancelava a leitura no
    // meio do quadro e o `SendMessage` sumia — nenhum prazo resolve uma
    // mensagem que o servidor nunca recebeu. Com a tarefa leitora dedicada, o
    // caminho todo (lote, transação, difusão) leva centenas de milissegundos.
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && room.mensagens_ativas().is_empty() {
        match tokio::time::timeout(Duration::from_millis(500), terminal.next_event()).await {
            Ok(Ok(message)) => {
                room.apply(&message);
            }
            // O enlace caiu: é informação, e engoli-la — que era o que este
            // `if let Ok(Ok(_))` fazia — troca a causa real por um prazo
            // esgotado dizendo outra coisa. `docs/pendencias.md` #1 aponta este
            // padrão como um dos motivos de ela ter ficado sem diagnóstico.
            Ok(Err(erro)) => panic!("o enlace caiu antes da confirmação: {erro}"),
            Err(_) => {}
        }
    }
    assert_eq!(
        room.mensagens_ativas().len(),
        1,
        "a mensagem não foi confirmada"
    );
    terminal.disconnect();
    drop(terminal);

    // ---- o lado do app: a mesma superfície que o Tauri chama.
    let desktop = tokio::task::spawn_blocking(move || connect(address, "rafael")).await??;
    desktop.open_channel(CHANNEL)?;

    assert!(
        until(&desktop, |connection| {
            connection
                .messages()
                .iter()
                .any(|m| m.body == "dito no terminal")
        }),
        "o app abriu a Linha e não viu o que o terminal disse"
    );

    let mensagens = desktop.messages();
    let mensagem = mensagens
        .iter()
        .find(|m| m.body == "dito no terminal")
        .expect("mensagem");

    // Sem perda: quem escreveu, e quando — não só o corpo.
    assert_eq!(apelido::base(&mensagem.author_nickname), "marcela");
    assert!(!mensagem.own, "atribuída à pessoa errada");
    assert!(
        mensagem.at_seconds > 1_600_000_000,
        "sem horário do servidor: {mensagem:?}"
    );

    server.shutdown();
    Ok(())
}

/// Every failure is an enum a shell can write its own sentence for.
#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_server_is_an_enum_and_not_a_message() -> Result<()> {
    let _vaga = vaga::minha();
    // Port 1 on the loopback: nothing listens, and nothing will.
    let nowhere = SocketAddr::from(([127, 0, 0, 1], 1));
    let failure = tokio::task::spawn_blocking(move || connect(nowhere, "ninguem"))
        .await?
        .expect_err("connecting to nothing succeeded");

    // **`SemResposta` entrou aqui em 05/09/2026, e este teste é a prova de que
    // o nome antigo estava errado.**
    //
    // Nada escuta na porta 1. Os pacotes saem e nada volta — e é exatamente
    // isso que acontece. O `quinn` devolve `ConnectionError::TimedOut`, que era
    // traduzido como `HandshakeTimeout`, cuja frase é «tempo esgotado na
    // sincronização inicial»: um aperto de mão que nunca começou, descrito como
    // um que demorou.
    //
    // O custo apareceu em campo, como pergunta: «o Mac só dá tempo esgotado na
    // sincronização. Como isso, se os PCs estão na mesma LAN e na mesma
    // versão?». As duas coisas que a frase mandou conferir estavam certas, e a
    // que importava — o caminho até a máquina — ela não mencionava.
    //
    // `HandshakeTimeout` continua na lista porque ele é a resposta certa do
    // outro caso: o servidor recebeu e desistiu de esperar.
    assert!(
        matches!(
            failure,
            ConnectionError::Unreachable
                | ConnectionError::SemResposta
                | ConnectionError::HandshakeTimeout
        ),
        "unexpected failure: {failure:?}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_does_not_resolve_says_so_specifically() -> Result<()> {
    let _vaga = vaga::minha();
    let failure = tokio::task::spawn_blocking(|| {
        Connection::connect(ConnectConfig {
            server: "nao-existe.invalid:8383".into(),
            alternate_servers: Vec::new(),
            nickname: "ninguem".into(),
            home: home("unresolvable"),
            join_secret: None,
            expected_fingerprint: None,
            codigo_esperado: None,
            bilhete: None,
            audio: false,
            capture_device: None,
            playback_device: None,
            relays: None,
        })
    })
    .await?
    .expect_err("an impossible host resolved");

    assert_eq!(failure, ConnectionError::UnresolvableHost);
    Ok(())
}

/// Adjusting the volume of somebody who is not here is a named failure.
#[tokio::test(flavor = "multi_thread")]
async fn the_volume_of_a_stranger_is_refused_by_name() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;
    let connection = tokio::task::spawn_blocking(move || connect(address, "hyuga")).await??;

    assert_eq!(
        connection.set_volume("ninguem".into(), 50),
        Err(ConnectionError::UnknownPerson)
    );

    server.shutdown();
    Ok(())
}

/// Dropping the handle ends the session.
#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_handle_disconnects() -> Result<()> {
    let _vaga = vaga::minha();
    let (address, server) = start().await?;
    let connection = tokio::task::spawn_blocking(move || connect(address, "aoba")).await??;
    connection.enter_voice_room(VOICE_ROOM, None)?;
    assert!(until(&connection, |connection| connection
        .snapshot()
        .link_state
        == LinkTrust::Verified));

    drop(connection);
    // Nothing to assert beyond not hanging: a handle whose driver thread
    // outlives it would keep a QUIC connection and an audio thread alive for
    // the life of the process.
    tokio::time::sleep(Duration::from_millis(200)).await;

    server.shutdown();
    Ok(())
}

/// A shell asks for a room and the server makes one.
///
/// The bridge's own unit tests stop at the command queue: they prove the right
/// `Command` is enqueued and that a blank name is swallowed, and they cannot
/// see the arm on the driver thread that turns it into a frame. Gutting that
/// arm — keeping the `match` branch and dropping the `await` inside it — left
/// `seele-ffi` and `seele-conformance` entirely green until this test existed.
/// The button would have done nothing at all, silently, in the shipped app.
#[tokio::test(flavor = "multi_thread")]
async fn a_shell_asks_for_a_room_and_the_server_makes_it() -> Result<()> {
    let _vaga = vaga::minha();
    let (pasta, impressao) = home_do_dono("anfitria");
    let (address, server) = start_com_dono(Some(impressao)).await?;
    let connection =
        tokio::task::spawn_blocking(move || connect_em(address, "anfitria", pasta)).await??;

    // The declared proprietário (ADR 0064) is what makes this shell the one
    // that may ask — since 0.17 the first account is no longer Comandante by
    // arriving first. The field exists so a screen can decide whether to draw
    // the control at all.
    assert!(
        connection.snapshot().may_manage_voice_rooms,
        "the shell that hosted this server was not told it may make rooms"
    );

    let recorder = Arc::new(Recorder::default());
    connection.subscribe(Arc::clone(&recorder) as Arc<dyn EventListener>);

    connection.create_channel("planejamento".into())?;
    connection.create_voice_room("SALA-02 SALA DOS FUNDOS".into(), 8, None)?;

    assert!(
        until(&connection, |connection| {
            connection
                .snapshot()
                .voice_rooms
                .iter()
                .any(|voice_room| voice_room.name == "SALA-02 SALA DOS FUNDOS")
        }),
        "the room never reached the snapshot the screen reads"
    );
    assert!(
        until(&connection, |connection| connection
            .snapshot()
            .channels
            .iter()
            .any(|channel| channel.name == "planejamento")),
        "the Channel never reached the snapshot"
    );
    assert!(
        recorder.saw(|event| matches!(event, Event::ChannelsChanged)),
        "nothing woke the shell to redraw the channel list"
    );

    // And the room is a room: somebody can walk into it. A voice room that exists in
    // a list and cannot be entered is a row, not a channel.
    connection.enter_voice_room(2, None)?;
    assert!(until(&connection, |connection| connection
        .snapshot()
        .voice_rooms
        .iter()
        .any(
            |voice_room| voice_room.id == 2 && voice_room.occupied_by_us
        )));

    drop(connection);
    server.shutdown();
    Ok(())
}

/// A shell that asks without the permission is refused by the server.
///
/// `may_manage_voice_rooms` is convenience — `specs/08-seguranca.md` puts the
/// security in the server refusing — so this shell ignores it and asks anyway,
/// which is exactly what a hostile client would do. What comes back is an
/// enumerated notice and no room.
#[tokio::test(flavor = "multi_thread")]
async fn a_shell_without_the_permission_is_refused_by_the_server() -> Result<()> {
    let _vaga = vaga::minha();
    // The host is the declared proprietário, so the refusal below is the
    // server telling a guest apart from an owner who is right there — not a
    // server where nobody may do anything.
    let (pasta, impressao) = home_do_dono("anfitria2");
    let (address, server) = start_com_dono(Some(impressao)).await?;
    let anfitria =
        tokio::task::spawn_blocking(move || connect_em(address, "anfitria2", pasta)).await??;
    assert!(
        anfitria.snapshot().may_manage_voice_rooms,
        "the proprietário was not told it may make rooms, and the guest's refusal proves nothing"
    );
    let convidado = tokio::task::spawn_blocking(move || connect(address, "convidado")).await??;

    assert!(
        !convidado.snapshot().may_manage_voice_rooms,
        "the guest was told it may make rooms, and this test measures nothing"
    );

    let recorder = Arc::new(Recorder::default());
    convidado.subscribe(Arc::clone(&recorder) as Arc<dyn EventListener>);

    convidado.create_voice_room("SALA-DO-INTRUSO".into(), 8, None)?;

    assert!(
        until(&convidado, |_| {
            recorder.saw(|event| matches!(
            event,
            Event::NoticeRaised { notice } if notice.reason == seele_ffi::NoticeReason::PermissionDenied
        ))
        }),
        "the server refused in silence, which looks exactly like a server that is broken"
    );

    // The half that proves the refusal was the server's: the host is connected
    // the whole time and never sees the room appear. A shell that had merely
    // hidden its own button would produce the same screen for the guest and no
    // difference at all here.
    let antes = anfitria.snapshot().voice_rooms.len();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        anfitria.snapshot().voice_rooms.len(),
        antes,
        "the intruder's room was announced to the host"
    );
    assert!(!convidado
        .snapshot()
        .voice_rooms
        .iter()
        .any(|voice_room| voice_room.name == "SALA-DO-INTRUSO"));

    drop(anfitria);
    drop(convidado);
    server.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revisao_das_mensagens_anda_quando_alguem_fala() -> Result<()> {
    let _vaga = vaga::minha();
    // **O que o `two_shells_hold_a_conversation` não cobre.**
    //
    // Aquele teste lê `listener.messages()` direto, e prova que a mensagem
    // chegou ao núcleo. A tela não faz isso: ela só refaz a busca quando
    // `Snapshot::messages_revision` muda — a documentação daquele campo diz
    // isso com todas as letras, «changes, and not otherwise». Entre o núcleo
    // ter a mensagem e a tela mostrá-la há esse número, e ele não estava
    // exercitado por teste nenhum.
    //
    // Relato de campo em 2026-08-31: *«o chat do meu amigo só puxou uma
    // mensagem minha quando meu amigo mandou uma mensagem»* — que é exatamente
    // o que se vê quando o núcleo recebe e a revisão não anda: a lista fica
    // parada até que outra coisa a empurre, e aí as duas aparecem juntas.
    let (address, server) = start().await?;

    let speaker = tokio::task::spawn_blocking(move || connect(address, "rafael")).await??;
    let listener = tokio::task::spawn_blocking(move || connect(address, "carla")).await??;

    for connection in [&speaker, &listener] {
        connection.open_channel(CHANNEL)?;
    }

    // **Esperar o canal abrir de verdade antes de medir.** `open_channel`
    // enfileira um comando; ler a revisão logo depois pegaria a batida daquela
    // abertura — o comando bate a revisão para a casca reprojetar a conversa do
    // canal novo — em vez da que este teste procura.
    //
    // A limpeza da lista que esta nota citava saiu no conserto do R02: as
    // mensagens ficam guardadas por canal, e trocar de canal é trocar de
    // projeção, não esvaziar nada. A batida da revisão continua, e é ela que
    // este `espere_ate` contorna.
    let abriu = espere_ate(|| {
        listener
            .snapshot()
            .channels
            .iter()
            .any(|linha| linha.id == CHANNEL && linha.open)
    });
    assert!(abriu, "a Linha nunca ficou aberta para quem escuta");
    std::thread::sleep(Duration::from_millis(200));
    let antes = listener.snapshot().messages_revision;

    speaker.send_message(CHANNEL, "isto tem de acender a tela".into())?;

    // Primeiro que a mensagem chegou ao núcleo — sem isso, o resto não tem o
    // que medir.
    let chegou = espere_ate(|| {
        listener
            .messages()
            .iter()
            .any(|mensagem| mensagem.body == "isto tem de acender a tela")
    });
    assert!(chegou, "a mensagem não chegou ao núcleo de quem escuta");

    // E então o número de que a tela depende. Este é o assunto do teste: o
    // núcleo ter a mensagem e a revisão não andar é exatamente o relato de
    // campo — a lista fica parada até que outra coisa a empurre.
    let depois = listener.snapshot().messages_revision;
    assert_ne!(
        depois, antes,
        "o núcleo recebeu a mensagem e a revisão ficou em {antes}: a tela não \
         tem como saber que precisa buscá-la"
    );

    server.shutdown();
    Ok(())
}

/// Espera uma condição virar verdadeira, com prazo.
///
/// Prazo e não `sleep` fixo: a máquina que roda a suíte inteira em paralelo é
/// outra máquina, e um número que basta aqui reprova lá — é a pendência 29
/// inteira.
fn espere_ate(mut condicao: impl FnMut() -> bool) -> bool {
    // **Cinco segundos, e o número tem dono.** A suíte deste crate reprova o
    // que passa de ~20 s sob a carga dela mesma (pendência 29), e um teste que
    // espera dez segundos duas vezes gasta o orçamento inteiro só esperando.
    // Cinco é folgado para um servidor local — o que se espera aqui leva
    // milissegundos — e cabe duas vezes com sobra.
    let limite = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < limite {
        if condicao() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_nao_abriu_a_linha_nao_recebe_nada_e_isso_e_a_regra() -> Result<()> {
    let _vaga = vaga::minha();
    // **A regra que fez um defeito de corrida virar uma conversa muda.**
    //
    // O servidor entrega `MessageReceived` filtrando por `channels.contains`, e
    // aquela lista só cresce com `ClientMessage::JoinChannel`. Uma sessão que
    // nunca abriu Linha nenhuma está conectada, autenticada, com o roster certo
    // e a voz funcionando — e **não recebe uma linha de conversa**, sem nada em
    // lugar nenhum dizendo isso.
    //
    // Não é defeito: é o desenho, e é o que evita mandar toda Linha do servidor
    // para todo mundo. O que era defeito foi a casca entrar sem abrir Linha
    // alguma, por uma corrida com a chegada da lista de canais — e o custo
    // dessa corrida é este teste inteiro.
    //
    // Ele existe para que a regra pare de ser implícita. Quem mudar o filtro do
    // servidor quebra isto aqui e vê por quê; quem mexer na entrada da casca lê
    // isto e sabe o que está em jogo.
    let (address, server) = start().await?;

    let speaker = tokio::task::spawn_blocking(move || connect(address, "rafael")).await??;
    let mudo = tokio::task::spawn_blocking(move || connect(address, "carla")).await??;

    // Só quem fala abre. Quem escuta entra e fica como estava.
    speaker.open_channel(CHANNEL)?;
    let abriu = espere_ate(|| {
        speaker
            .snapshot()
            .channels
            .iter()
            .any(|linha| linha.id == CHANNEL && linha.open)
    });
    assert!(abriu, "quem fala nunca abriu a Linha");

    speaker.send_message(CHANNEL, "ninguém do outro lado vai ver isto".into())?;

    // A ida e volta de quem falou é o relógio: quando **ele** já tem a
    // mensagem, o servidor já a difundiu, e o silêncio do outro lado deixa de
    // poder ser «ainda não chegou».
    //
    // **A confirmada, e não a pendente**, pelo mesmo motivo do teste da
    // retomada: a pendente já está em `messages()` desde o envio, e com ela o
    // relógio parava antes da difusão, e o silêncio de baixo não provava nada.
    let voltou = espere_ate(|| speaker.messages().iter().any(|mensagem| mensagem.id != 0));
    assert!(voltou, "nem quem falou recebeu a própria mensagem de volta");

    assert!(
        mudo.messages().is_empty(),
        "quem não abriu Linha nenhuma recebeu conversa: {:?}",
        mudo.messages()
    );

    server.shutdown();
    Ok(())
}
