//! PERMISSIONS's front door — one connection's handshake and session.
//!
//! # The handshake
//!
//! `specs/02-protocolo.md` draws it and this implements it exactly:
//!
//! ```text
//! Cliente                                Servidor
//!    │── QUIC ClientHello ──────────────────▶│   (TLS 1.3)
//!    │◀───────────────── ServerHello ────────│
//!    │── Ola { versao, cliente, apelido } ──▶│
//!    │◀── Desafio { nonce } ─────────────────│
//!    │── Resposta { prova } ────────────────▶│
//!    │◀── Sessao { id, server, voice_rooms, papeis }│   → CONEXÃO SEGURA
//! ```
//!
//! Before `Sessao` the client is in **PADRÃO: LARANJA** — connected, not
//! verified. The whole budget is 10 s, and failure produces a **specific**
//! reason: `specs/02-protocolo.md` says "never generic".
//!
//! # What the key proves, and what PERMISSIONS decides
//!
//! Verifying the signature over the nonce proves the peer holds the private key.
//! Turning that into an identity is [`crate::permissions`]'s job: it looks the key
//! up, creates an account on first sight, and refuses a banned one. Roles and
//! permissions come from there too — `specs/08-seguranca.md` is emphatic that
//! the server denying is the security, and the interface hiding the button only
//! convenience.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use seele_proto::control::{
    AlertReason, AlertSeverity, AttachmentRefusal, CausaDaRecusa, ChannelInfo, ClientMessage,
    DisconnectReason, Lido, MessageRefusal, MotivoDeFalhaDePar, Permission, PersonProfile,
    PersonState, Presence, Role, ServerMessage, Subsystem, SubsystemHealth, Telemetry, Validate,
    VoiceRoomInfo,
};
use seele_proto::ids::{
    ChannelId, ClientMessageId, PersonId, RoleId, ScreenId, SessionId, Ssrc, VoiceRoomId,
};
use seele_proto::screen::SCREEN_HEADER_LEN;
use seele_proto::transport::HANDSHAKE_TIMEOUT;
use tokio::sync::mpsc;

use crate::permissions::{self, Permissions};
use crate::persistence::channels::{Channels, LastVoiceRoom};
use crate::persistence::messages::{Messages, PendingMessage, DEFAULT_PAGE};
use crate::persistence::Persistence;
use crate::server::{Event, Server};
use crate::taxa::{Veredito, Vigia};
use crate::voice_room::VoiceRoomCommand;
use crate::{frame, ServerConfig, PUBLIC_KEY_LEN};

/// Bytes of nonce the client signs.
const NONCE_LEN: usize = 32;

/// How many datagrams queue for one listener before the voice room sheds.
const OUTBOUND_DEPTH: usize = 256;

/// Quantos quadros de controle esperam a sessão antes de a leitura parar.
///
/// Limitado de propósito. Controle é raro — entrar numa sala de voz, abrir uma Linha,
/// dizer uma frase — então um cliente honesto nunca chega perto disto; e um
/// desonesto encontra contrapressão em vez de memória do servidor para gastar.
const ENTRADA_DEPTH: usize = 64;

/// Quantas mensagens desta conexão podem estar **no ar** — entregues ao
/// escritor e ainda não anunciadas no barramento, gravadas ou recusadas — antes
/// de a sessão parar de ler a entrada dela.
///
/// **A contrapressão da pendência 61.** Sem ela, quem escrevia em rajada
/// enchia o lote do escritor, e o lote passava à frente do barramento de todo
/// mundo. Com ela, o excesso espera onde é de quem o mandou: nos
/// [`ENTRADA_DEPTH`] quadros da fila, e depois no controle de fluxo do QUIC, do
/// lado do cliente. Nada se perde, e ninguém é desligado por escrever depressa.
///
/// Enquanto a sessão não lê a entrada, ela só faz o resto do laço — e o resto
/// do laço é ler o barramento. É isso que tira dela o atraso que a F5 mediu sob
/// carga: uma sessão ocupada com as próprias mensagens, no cadeado da
/// `persistence`, deixava de ler o barramento enquanto ele andava.
///
/// Oito, o dobro do que o balde deixa uma pessoa mandar por lote no teto
/// sustentado (20 por segundo, 200 ms): quem escreve no ritmo que o balde
/// aceita nunca encosta nisto. Uma rajada de 58 grava em uns oito lotes.
const TETO_NO_AR: usize = 8;

// Quem escreve no teto sustentado do balde não pode ser freado por este teto:
// a contrapressão é para a rajada, e não para o ritmo que o balde já aceita.
// Em milésimos, e não em `f64`: a conta fecha no limite exato (8 contra
// 2 × 20 × 0,2), e uma comparação de ponto flutuante no limite depende de como
// o 0,2 arredonda.
const _: () = assert!(
    TETO_NO_AR as u128 * 1000
        >= 2 * (crate::taxa::QUADROS_POR_SEGUNDO as u128)
            * crate::server::FLUSH_INTERVAL.as_millis(),
    "o teto de mensagens no ar freia quem escreve no ritmo que o balde aceita"
);

/// Quantas razões de transferência esperam para ir ao fluxo de controle.
///
/// Uma por transferência viva, e transferência viva é coisa que se conta nos
/// dedos por conexão: o balde de bytes do ADR 0027 não deixa uma pessoa ter
/// dezesseis subidas grandes acontecendo. Dezesseis é folga, não medida.
const AVISOS_DEPTH: usize = 16;

/// Aborta uma tarefa quando sai de escopo.
///
/// A tarefa leitora é dona do fluxo de recepção. Sem isto ela sobreviveria a um
/// retorno por `?` no meio da sessão, segurando o fluxo de uma conexão que já
/// acabou.
struct AbortaAoSair(tokio::task::JoinHandle<()>);

/// Tira a conexão da nuvem quando a sessão acaba, por onde for que acabe.
struct SaiDaNuvem(crate::nuvem::Nuvem, SessionId);

impl Drop for SaiDaNuvem {
    fn drop(&mut self) {
        self.0.saiu(self.1);
    }
}

impl Drop for AbortaAoSair {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// O que o plano de mídia e o de controle precisam dizer um ao outro.
///
/// # Por que atômicos, e não um mutex
///
/// Porque um mutex aqui recriaria o defeito que a separação existe para
/// remover. O plano de mídia toca isto cinquenta vezes por segundo, e o de
/// controle o toca no meio de tratadores que já esperam o mutex do SQLite: pôr
/// um segundo cadeado entre os dois faria a voz voltar a esperar o disco, por
/// um caminho mais curto e mais difícil de ver.
///
/// Nenhum destes três valores precisa de leitura consistente com outro. Cada um
/// é uma palavra de máquina, lida e escrita sozinha, e `Relaxed` basta porque
/// não há nada cuja visibilidade dependa da ordem entre eles.
#[derive(Debug, Default)]
struct Midia {
    /// A sala de voz em que esta conexão está, **mais um**. Zero é «nenhuma».
    ///
    /// O deslocamento de um, e não `0` como sentinela: o `id` vem de uma
    /// `INTEGER PRIMARY KEY` do SQLite e hoje nunca vale zero, mas escrever a
    /// sentinela em cima dessa suposição amarra este arquivo a uma escolha do
    /// esquema que ninguém prometeu manter.
    sala: AtomicU32,
    /// Quando o último datagrama chegou, em milissegundos desde o início da
    /// sessão. [`u64::MAX`] enquanto nenhum chegou.
    ///
    /// Milissegundos desde uma origem, e não um `Instant`: `Instant` não cabe
    /// num atômico, e o que se pergunta a este valor — «faz menos de 250 ms?» —
    /// se responde igual com a diferença de dois números.
    ultimo_datagrama_ms: AtomicU64,
    /// Quadros de voz que o transporte recusou nesta sessão.
    recusados: AtomicU64,
    /// A nuvem de quem hospeda (ADR 0075) e esta conexão, quando há nuvem:
    /// toda troca de sala passa por [`Self::entrou`], e é dali que a nuvem
    /// sabe quem ouve quem. A guarda `toda_troca_de_sala_avisa_o_plano_de_midia`
    /// já garante que nenhuma troca escapa.
    nuvem: Option<(crate::nuvem::Nuvem, SessionId)>,
}

impl Midia {
    fn nova(nuvem: Option<(crate::nuvem::Nuvem, SessionId)>) -> Self {
        Self {
            sala: AtomicU32::new(0),
            ultimo_datagrama_ms: AtomicU64::new(u64::MAX),
            recusados: AtomicU64::new(0),
            nuvem,
        }
    }

    /// Onde esta conexão está, do ponto de vista de quem encaminha voz.
    fn sala(&self) -> Option<VoiceRoomId> {
        match self.sala.load(Ordering::Relaxed) {
            0 => None,
            mais_um => Some(VoiceRoomId(mais_um - 1)),
        }
    }

    /// Anuncia ao plano de mídia para onde a voz vai agora.
    ///
    /// Chamado de todo lugar que move `current_voice_room`, e é por isso que
    /// aquele valor continua existindo: o plano de controle decide com ele, em
    /// código síncrono e legível, e esta linha é a única ponte.
    fn entrou(&self, sala: Option<VoiceRoomId>) {
        let escrito = sala.map_or(0, |id| id.get().saturating_add(1));
        self.sala.store(escrito, Ordering::Relaxed);
        if let Some((nuvem, sessao)) = &self.nuvem {
            nuvem.sala(*sessao, sala);
        }
    }

    /// Marca que voz acabou de chegar por esta conexão.
    fn chegou(&self, desde: Instant) {
        let ms = u64::try_from(desde.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.ultimo_datagrama_ms.store(ms, Ordering::Relaxed);
    }

    /// Se voz atravessou esta conexão nos últimos [`SPEAKING_TAIL`].
    ///
    /// A fonte honesta de «está falando» é o áudio chegando, e não o cliente
    /// dizendo que sim — um cliente que anuncia fala sem mandar nada acenderia
    /// o nome dele na lista de todo mundo por silêncio.
    fn falando(&self, desde: Instant) -> bool {
        let ms = self.ultimo_datagrama_ms.load(Ordering::Relaxed);
        if ms == u64::MAX {
            return false;
        }
        let agora = u64::try_from(desde.elapsed().as_millis()).unwrap_or(u64::MAX);
        Duration::from_millis(agora.saturating_sub(ms)) < SPEAKING_TAIL
    }
}

/// How often the server pushes telemetry.
///
/// `specs/07-estetica.md` wants the Sync Ratio alive on screen; once a
/// second looks live and costs nothing.
const TELEMETRY_INTERVAL: Duration = Duration::from_secs(1);

/// Hands out per-connection identifiers.
///
/// Person identifiers come from PERSISTENCE and survive restarts; these do not need
/// to. An `ssrc` is meaningful only for the life of a connection.
pub struct Registry {
    next_ssrc: AtomicU32,
    next_session: AtomicU64,
    /// O contador das transmissões de tela.
    ///
    /// **Separado do `ssrc` de propósito**, e o §3.6 da spec de
    /// compartilhamento de tela põe isso em negrito: o `ssrc` é o identificador
    /// de fonte de **áudio**, atribuído na entrada da sala de voz, e todo cliente
    /// mantém uma tabela de `ssrc` → pessoa construída a partir dele. Uma tela
    /// não é um falante; dar-lhe um `ssrc` obrigaria essa tabela a ganhar uma
    /// segunda espécie de linha.
    next_screen: AtomicU32,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    /// A registry that has issued nothing.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_ssrc: AtomicU32::new(1),
            next_session: AtomicU64::new(1),
            next_screen: AtomicU32::new(1),
        }
    }

    /// Batiza a próxima transmissão de tela.
    ///
    /// Atribuído aqui e **nunca tomado de quem manda**, que é a regra que
    /// `specs/08-seguranca.md` já aplica ao `ssrc`: um identificador que o
    /// cliente escolhe é um identificador com que o cliente escolhe o de outra
    /// pessoa.
    fn issue_screen(&self) -> ScreenId {
        ScreenId(self.next_screen.fetch_add(1, Ordering::Relaxed))
    }

    fn issue(&self) -> (Ssrc, SessionId) {
        (
            Ssrc(self.next_ssrc.fetch_add(1, Ordering::Relaxed)),
            SessionId(self.next_session.fetch_add(1, Ordering::Relaxed)),
        )
    }
}

/// A connection that has reached PATTERN: BLUE.
pub struct Session {
    /// Which account this connection is.
    pub person: PersonId,
    /// **Qual conexão** desta pessoa é esta.
    ///
    /// O mesmo número que foi para o cliente no `ServerMessage::Session`, e o que
    /// separa duas conexões da mesma pessoa vivas ao mesmo tempo — que é o caso
    /// comum, e não o raro: numa queda silenciosa a conexão nova sobe perto dos
    /// 15 s e a velha só é desmontada aos 20 s, quando o tempo ocioso do
    /// transporte estoura. Ver [`desassentar`].
    pub id: SessionId,
    /// The media source bound to this connection.
    pub ssrc: Ssrc,
    /// Display name.
    pub nickname: String,
    /// May transmit voice.
    pub may_speak: bool,
    /// May post text.
    pub may_write: bool,
    /// A seat reclaimed from an earlier connection, if any.
    pub reclaimed_voice_room: Option<VoiceRoomId>,
    /// A versão de protocolo que este par declarou no `Hello`.
    ///
    /// Guardada porque quadro acrescentado depois da v1 só pode ser escrito para
    /// quem sabe decodificá-lo: o postcard não é autodescritivo, e uma variante
    /// desconhecida não é ignorada — ela desloca a leitura do fluxo daquele par
    /// para sempre. Ver o ADR 0036 e `seele_proto::version`.
    pub protocol_version: u8,
    /// A identidade do conjunto de MODs que esta conexão aceitou para entrar.
    ///
    /// **Sempre preenchida, inclusive num servidor sem MOD nenhum** — ali ela é
    /// a identidade do conjunto vazio. Não é zelo: é o que faz habilitar o
    /// primeiro MOD de um servidor valer para quem já está dentro. Se o campo
    /// fosse vazio no caso comum, a sala inteira continuaria conversando sem
    /// nunca ter lido o MOD que acabou de ser ligado.
    pub conjunto_aceito: String,
    /// Onde esta sessão fica sabendo que a lista de MODs mudou.
    ///
    /// Assinado **dentro do aperto de mão**, logo depois do aceite, e não no
    /// laço da sessão: entre uma coisa e outra há esperas — o `Session`, os
    /// ícones —, e uma troca de MOD que caísse nessa fresta não acordaria
    /// ninguém.
    pub aviso_de_mods: tokio::sync::watch::Receiver<u64>,
    /// **Por qual ponte esta conexão entrou** (protocolo 14, ADR 0074): o nome
    /// do amigo que quem entrou declarou. `None` é qualquer outro caminho. A
    /// lista de pessoas de todo mundo a marca.
    pub pela_ponte: Option<String>,
    /// O token do convite que esta conexão gastou ao entrar, quando foi por
    /// um: num servidor cego, é por ele que o envelope do convite com a chave
    /// chega (`CegoEnvelopeDoConvite`, ADR 0076).
    pub convite: Option<String>,
    /// **Como chamar o aparelho desta conexão** («app no Mac», «navegador»),
    /// pelo `client` do `Hello` ([`crate::server::nome_do_aparelho`]). Vai
    /// para o outro aparelho da mesma conta quando um deles está na chamada.
    pub aparelho: String,
}

/// Runs the handshake, then the session, then cleans up.
///
/// # Errors
///
/// Returns the reason the connection ended.
pub async fn serve(
    connection: crate::transporte::Conexao,
    config: Arc<ServerConfig>,
    registry: Arc<Registry>,
    server: Arc<Server>,
    voice_rooms: Arc<crate::voice_room::VoiceRooms>,
) -> Result<()> {
    // O balde de antes de autenticar, consultado antes de qualquer trabalho.
    //
    // Aqui, e não depois do `Hello`, porque o que se protege é justamente o
    // trabalho que vem depois: ler e decodificar o quadro, e sobretudo o
    // Argon2id da admissão, que o ADR 0021 escolheu caro de propósito. Um
    // pacote que compra dezenas de milissegundos de CPU alheia é amplificação
    // boa demais para deixar de graça num servidor exposto.
    //
    // **Na 0.17 o balde é olhado duas vezes, e gasto uma.** O enlace o consulta
    // sem gastar antes de criar o `Rtc` de um Binding novo
    // (`taxa::Portaria::admite`, ligado em `Daemon::bind`): um endereço que já
    // estourou não ganha nem DTLS. A ficha é gasta só aqui, depois do DTLS,
    // quando a origem já provou que recebe o que se manda a ela: um STUN com a
    // origem forjada não esvazia o balde de quem tem aquele endereço.
    let admitido = {
        let ip = connection.remote_address().ip();
        server.portaria.lock().await.permitir(ip, Instant::now())
    };

    // O `ctl` já vem aberto: o enlace o entrega com a conexão (canal 0,
    // negociado). **Os dois lados ficam vivos até a sessão acabar**: largar o
    // `Recebe` do `ctl` é o corte `02 0`, e isso fecha a conexão.
    let (mut send, mut recv) = connection
        .controle()
        .context("o enlace não entregou o canal de controle")?;

    if !admitido {
        // Recusado com motivo, e não em silêncio: quem estoura este balde por
        // engano — um cliente com laço de reconexão defeituoso, uma casa
        // inteira saindo do mesmo NAT — precisa poder ler o que houve.
        // `worth_retrying` na casca já trata `RateLimited` como coisa que
        // não se repete na hora, então o aviso também serve para o laço parar.
        tracing::warn!(peer = %connection.remote_address(), "handshake refused: rate limited");
        // No número desta build: nenhum quadro do par foi lido ainda, e o
        // balde existe justamente para não ler.
        let _ = frame::write_em(
            &mut send,
            seele_proto::version::PROTOCOL_VERSION,
            &ServerMessage::Disconnecting {
                reason: DisconnectReason::RateLimited,
            },
        )
        .await;
        let _ = send.finish();
        despedir(&connection, &mut send, b"rate limited").await;
        bail!("handshake refused: too many attempts from this address");
    }

    // O carimbo com que uma recusa sai, que o aperto de mão vai acertando
    // conforme aprende: o do par depois do primeiro quadro, o negociado depois
    // do `Hello`, e o de `control::carimbo_da_recusa` quando o carimbo do par
    // é de um número que esta build não fala. Antes de qualquer quadro, o
    // desta build.
    let mut carimbo = seele_proto::version::PROTOCOL_VERSION;

    // **O aperto em três fases** (ADR 0059). A primeira e a terceira têm os 10 s
    // de sempre, cada uma; a do toque, só na sala pessoal, tem o prazo dela, e
    // não conta contra as outras.
    //
    // Fase 1: `Hello`, `Challenge` e `Response`, até a chave provada.
    let provado = match tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        handshake(
            &mut send,
            &mut recv,
            &server,
            &connection.impressao_dtls_do_par(),
            &mut carimbo,
        ),
    )
    .await
    {
        Ok(Ok(Primeiro::Entrar(provado))) => *provado,
        // **Só a aparência pública** (ADR 0080): responde, atende os fluxos de
        // imagem que ela citou, e fecha. Nenhuma sessão, pessoa ou assento.
        Ok(Ok(Primeiro::Aparencia { versao, ja_tem })) => {
            let atendido = crate::aparencia_publica::atender(
                &server,
                &connection,
                &mut send,
                &config.name,
                versao,
                &ja_tem,
            )
            .await;
            despedir(&connection, &mut send, b"aparencia").await;
            return atendido;
        }
        Ok(Err(failure)) => {
            return recusar_o_aperto(
                &connection,
                &mut send,
                carimbo,
                failure.reason,
                format!("handshake refused: {}", failure.detail),
            )
            .await;
        }
        Err(_elapsed) => {
            return recusar_o_aperto(
                &connection,
                &mut send,
                carimbo,
                DisconnectReason::HandshakeTimeout,
                format!("handshake exceeded {HANDSHAKE_TIMEOUT:?}"),
            )
            .await;
        }
    };

    // A chave de quem entrou. Provada na fase 1, então os 32 bytes já foram
    // conferidos.
    let chave_provada: Option<crate::campainha::Chave> =
        provado.public_key.as_slice().try_into().ok();

    // **A passagem desta conexão pela sala**, tomada logo depois do toque e
    // devolvida em todo caminho de saída ([`sair_da_sala`]). A saída vale por
    // conexão, e não por chave: a conexão velha de quem já voltou por outra
    // caindo depois não tira essa pessoa da ligação (ver «A saída vale por
    // conexão», em `campainha`). `None` fora da sala.
    let mut na_sala: Option<(crate::campainha::Chave, crate::campainha::Passagem)> = None;

    // A ligação em que quem chega entrou, conferida de novo depois de a sessão
    // assinar o barramento ([`assinar_o_barramento`]). `None` fora da sala e
    // para quem recebe.
    let mut ligacao: Option<(crate::campainha::Chave, u64)> = None;

    // Fase 2, só na sala pessoal: o toque.
    if let Some(recepcao) = &server.recepcao {
        match tocar(&connection, &mut send, recepcao, &provado).await {
            // **Quem chega só segue com o texto de antes já fora do banco.**
            // Atender alguém sem ninguém de fora dentro começa outra ligação,
            // e quem grava apaga na ordem da fila; esperar a geração daqui é o
            // que garante que nenhum caminho (histórico, edição, resposta) dá a
            // quem chega o que se disse numa ligação de que ele não fez parte.
            // Quem recebe não espera: o texto é dele.
            Toque::Segue { geracao } => {
                let passagem = chave_provada
                    .and_then(|chave| recepcao.entrou(chave, geracao).map(|p| (chave, p)));
                let Some((chave, _)) = passagem else {
                    return recusar_o_aperto(
                        &connection,
                        &mut send,
                        carimbo,
                        DisconnectReason::ChamadaEncerrada,
                        "a ligação acabou enquanto esta pessoa entrava".into(),
                    )
                    .await;
                };
                na_sala = passagem;
                if chave != recepcao.sala().dono {
                    match conferir_a_ligacao(&server, recepcao, chave, geracao).await {
                        Ingresso::Segue => ligacao = Some((chave, geracao)),
                        Ingresso::TextoFicou => {
                            sair_da_sala(&server, na_sala);
                            return recusar_o_aperto(
                                &connection,
                                &mut send,
                                carimbo,
                                DisconnectReason::ChamadaEncerrada,
                                "o texto da ligação anterior não saiu do banco".into(),
                            )
                            .await;
                        }
                        // A passagem desta conexão era da ligação que acabou:
                        // sair com ela não mexe no lugar que essa pessoa
                        // tenha na seguinte, por outra conexão.
                        Ingresso::OutraLigacao => {
                            sair_da_sala(&server, na_sala);
                            return recusar_o_aperto(
                                &connection,
                                &mut send,
                                carimbo,
                                DisconnectReason::ChamadaEncerrada,
                                "a ligação acabou enquanto esta pessoa entrava".into(),
                            )
                            .await;
                        }
                    }
                }
            }
            Toque::Recusa(reason) => {
                return recusar_o_aperto(
                    &connection,
                    &mut send,
                    carimbo,
                    reason,
                    format!("a sala não deixou entrar: {reason:?}"),
                )
                .await;
            }
            Toque::Fechou => {
                connection.close(0, b"parou de tocar");
                bail!(
                    "a conexão parou de tocar sem decisão: quem ligava desistiu, ou outra conexão da mesma pessoa tomou o lugar desta"
                );
            }
        }
    }

    // Fase 3: a portaria, a conta, os MODs e o `Session`.
    let session = match tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        admitir(provado, &mut send, &mut recv, &config, &registry, &server),
    )
    .await
    {
        Ok(Ok(session)) => session,
        Ok(Err(failure)) => {
            sair_da_sala(&server, na_sala);
            return recusar_o_aperto(
                &connection,
                &mut send,
                carimbo,
                failure.reason,
                format!("handshake refused: {}", failure.detail),
            )
            .await;
        }
        Err(_elapsed) => {
            sair_da_sala(&server, na_sala);
            return recusar_o_aperto(
                &connection,
                &mut send,
                carimbo,
                DisconnectReason::HandshakeTimeout,
                format!("handshake exceeded {HANDSHAKE_TIMEOUT:?}"),
            )
            .await;
        }
    };

    tracing::info!(
        person = %session.person,
        ssrc = %session.ssrc,
        nickname = %session.nickname,
        may_speak = session.may_speak,
        reclaimed = ?session.reclaimed_voice_room,
        "link verified"
    );

    // Guardado antes de a conexão ser movida: a limpeza lá embaixo precisa dele
    // para tirar esta conexão da soma da subida, e ali ela não existe mais.
    let id_da_conexao = connection.stable_id() as u64;

    let result = run_session(
        connection,
        send,
        recv,
        &session,
        &server,
        &voice_rooms,
        &registry,
        ligacao,
    )
    .await;

    // Out of every room, not out of the one this connection remembers. The loop
    // above can end at any `?`, and a path that returns early does not know
    // where the person was sitting.
    //
    // E numa chamada só, guardada pela sessão: ver [`desassentar`], que é a
    // saída simétrica de [`assentar`]. Aqui havia quatro operações soltas, todas
    // chaveadas por pessoa, e era a ordem normal de uma queda de rede que as
    // fazia apagar a conexão seguinte da mesma pessoa.
    reservar_ao_sair(&server, &session).await;
    desassentar(&server, &voice_rooms, &session, Saida::Conexao).await;

    // E sai de quem empresta a subida, pelo mesmo motivo de todo o resto desta
    // seção: sem isto a escolha (`Pares::escolher`) continuaria apontando para
    // alguém que já foi embora, e quem_quer discaria para um endereço que não
    // atende mais.
    //
    // `id_da_conexao` vai junto — achado do fix round 3: uma corrida de
    // candidatos pode deixar duas conexões vivas com o mesmo `session.person`,
    // e `Pares::saiu` só apaga se a conexão que está saindo ainda for a que
    // publicou a declaração. Sem isso, o encerramento de uma candidata que
    // perdeu a corrida apagaria a declaração que a vencedora acabou de fazer.
    server
        .pares
        .lock()
        .await
        .saiu(session.person, id_da_conexao);

    // E dos túneis de jogo: os que esta conexão servia acabam (`MaquinaSaiu`
    // para quem estava dentro), e as concessões dela somem. Pela conexão, e não
    // só pela pessoa, pelo mesmo motivo do `Pares::saiu` logo acima.
    //
    // As máquinas que esta conexão aceitou saem do livro **antes**: a ordem
    // `maquinas` antes de `tuneis`, e nenhum `ServirTunel` que corra agora acha
    // um aceite de uma conexão que está acabando.
    crate::maquinas::saiu(&server, session.person, id_da_conexao);
    let fim_dos_tuneis = server.tuneis().saiu(session.person, id_da_conexao);
    crate::tuneis::anunciar(&server, fim_dos_tuneis);

    // E a sala pessoal fica sabendo que esta conexão saiu: a última conexão de
    // quem recebe desliga a ligação, e a última de um convidado abre a
    // tolerância dele (ADR 0059).
    sair_da_sala(&server, na_sala);

    // E os contadores desta conexão saem da soma da subida.
    //
    // Sem isto eles ficariam para sempre: a janela seguinte veria os bytes de
    // quem saiu sumirem de uma vez, o `saturating_sub` transformaria o delta
    // negativo em zero, e uma janela que carregou o cano inteiro apareceria como
    // «não entregou nada» — a sonda recuaria por causa de alguém desligando.
    server.subida.lock().await.esquecer(id_da_conexao);

    // **O motivo, quando há um.** Esta linha dizia «session ended» e mais nada,
    // e o `result` — que carrega o erro — ia embora sem ser lido. Quem
    // investigava uma sessão que morreu sozinha achava a linha que confirma que
    // ela morreu, e nenhuma que diga por quê.
    match &result {
        Ok(()) => tracing::info!(person = %session.person, "session ended"),
        Err(erro) => tracing::warn!(
            person = %session.person,
            %erro,
            "session ended com erro"
        ),
    }
    result
}

/// Se este evento manda **esta** sessão embora.
///
/// A expulsão ([`Event::SessionEnded`]) é endereçada a uma pessoa e entregue a
/// todas, e só a dela age. O fechamento do servidor
/// ([`Event::ServidorEncerrando`]) é de todo mundo. O braço que atende os dois
/// no laço é um só, e esta é a pergunta que o separa dos outros eventos.
fn manda_esta_sessao_embora(event: &Event, person: PersonId) -> bool {
    match event {
        Event::SessionEnded { person: alvo, .. } => *alvo == person,
        Event::ServidorEncerrando { .. } => true,
        _ => false,
    }
}

/// Recusa quem não passou do aperto de mão: o motivo no carimbo que o par lê,
/// e a despedida. Devolve o erro da sessão, com `detalhe`.
async fn recusar_o_aperto(
    connection: &crate::transporte::Conexao,
    send: &mut crate::transporte::Envio,
    carimbo: u8,
    reason: DisconnectReason,
    detalhe: String,
) -> Result<()> {
    let _ = frame::write_em(send, carimbo, &ServerMessage::Disconnecting { reason }).await;
    let _ = send.finish();
    despedir(connection, send, b"handshake refused").await;
    bail!("{detalhe}")
}

/// O que a fase do toque decidiu.
enum Toque {
    /// Segue para a conta e a sessão, na ligação `geracao`: a que já estava
    /// em curso, para quem entrou sem tocar, ou a do atender.
    Segue { geracao: u64 },
    /// Manda esta razão e fecha.
    Recusa(DisconnectReason),
    /// Fecha sem mandar nada: quem ligava desistiu, ou outra conexão da mesma
    /// pessoa tomou o lugar desta.
    Fechou,
}

/// A fase do toque, só na sala pessoal (ADR 0059).
///
/// Manda `Tocando` e espera, **sem a trava do banco**, a primeira de três
/// coisas: a decisão de quem recebe, o prazo, ou a conexão fechar. Quem recebe
/// e quem já foi atendido nesta ligação seguem sem tocar.
async fn tocar(
    connection: &crate::transporte::Conexao,
    send: &mut crate::transporte::Envio,
    recepcao: &crate::recepcao::Recepcao,
    provado: &Provado,
) -> Toque {
    use crate::campainha::Desfecho;
    use crate::recepcao::Entrada;

    let Ok(chave) = <crate::campainha::Chave>::try_from(provado.public_key.as_slice()) else {
        // A fase 1 já conferiu os 32 bytes; isto não acontece.
        return Toque::Recusa(DisconnectReason::CredentialRejected);
    };
    match recepcao.chegou(chave, &provado.nickname) {
        Entrada::Entra { geracao } => Toque::Segue { geracao },
        Entrada::Recusada(reason) => Toque::Recusa(reason),
        Entrada::Toca {
            toque,
            mut decisao,
            atendida_na,
        } => {
            // A recepção grava a geração antes de mandar `Atendida`; sem ela,
            // a sessão não sabe em que ligação entra, e não entra.
            let atendida = || {
                atendida_na.ler().map_or(
                    Toque::Recusa(DisconnectReason::ChamadaEncerrada),
                    |geracao| Toque::Segue { geracao },
                )
            };
            let prazo = recepcao.sala().prazo_do_toque;
            let prazo_s = u16::try_from(prazo.as_secs()).unwrap_or(u16::MAX);
            if frame::write_em(send, provado.version, &ServerMessage::Tocando { prazo_s })
                .await
                .is_err()
            {
                recepcao.desistiu(toque);
                return Toque::Fechou;
            }
            // A decisão primeiro: um toque atendido no mesmo instante em que o
            // prazo vence foi atendido.
            tokio::select! {
                biased;
                desfecho = &mut decisao => match desfecho {
                    Ok(Desfecho::Atendida) => atendida(),
                    Ok(outro) => outro.razao().map_or(Toque::Fechou, Toque::Recusa),
                    // O canal fechou sem decisão: outra conexão da mesma pessoa
                    // tomou o lugar desta, e a mesma pessoa continua tocando.
                    Err(_) => Toque::Fechou,
                },
                () = tokio::time::sleep(prazo) => {
                    recepcao.vencer();
                    match decisao.try_recv() {
                        Ok(Desfecho::Atendida) => atendida(),
                        Ok(outro) => outro.razao().map_or(Toque::Fechou, Toque::Recusa),
                        Err(_) => Toque::Recusa(DisconnectReason::NinguemAtendeu),
                    }
                }
                _ = connection.closed() => {
                    recepcao.desistiu(toque);
                    Toque::Fechou
                }
            }
        }
    }
}

/// Como acabou a entrada de quem passou do toque.
#[derive(Debug, PartialEq, Eq)]
enum Ingresso {
    /// O texto de antes saiu, e a ligação ainda é a mesma: segue.
    Segue,
    /// Quem grava não confirmou que o texto de antes saiu.
    TextoFicou,
    /// A ligação em que esta pessoa entrou acabou enquanto o texto saía.
    OutraLigacao,
}

/// Espera o texto de antes da ligação `geracao` sair do banco e confere,
/// **depois**, que `chave` continua nela.
///
/// A ordem é o ponto. A espera cede a vez: enquanto ela corre, quem recebe pode
/// desligar e atender outra pessoa, e conferir antes de esperar deixaria quem
/// foi atendido na ligação anterior entrar na seguinte sem tocar, fora do teto,
/// e ler o que se diz nela. Esperar pela geração da sala nessa hora, e não pela
/// de quem chega, tinha o mesmo efeito.
async fn conferir_a_ligacao(
    server: &Server,
    recepcao: &crate::recepcao::Recepcao,
    chave: crate::campainha::Chave,
    geracao: u64,
) -> Ingresso {
    if !server.garantir_a_ligacao(geracao).await {
        return Ingresso::TextoFicou;
    }
    if !recepcao.continua_na_ligacao(chave, geracao) {
        return Ingresso::OutraLigacao;
    }
    Ingresso::Segue
}

/// Assina o barramento e, na sala, confere de novo que quem chega continua na
/// ligação em que entrou. `false`: não continua, e a sessão acaba aqui.
///
/// Entre [`conferir_a_ligacao`] e esta assinatura há a admissão inteira, e um
/// desligar nesse meio manda o fim da ligação (`ServidorEncerrando`) a quem
/// está assinado, não a quem ainda vai assinar. Assinar primeiro e conferir
/// depois fecha as duas ordens: um desligar antes da assinatura apaga a
/// aprovação e muda a geração, e esta conferência vê; um desligar depois chega
/// pelo barramento, como a todos os outros.
fn assinar_o_barramento(
    server: &Server,
    ligacao: Option<(crate::campainha::Chave, u64)>,
) -> (tokio::sync::broadcast::Receiver<Event>, bool) {
    let events = server.events.subscribe();
    (events, !perdeu_o_lugar_na_ligacao(server, ligacao))
}

/// Se a sessão que entrou na `ligacao` da sala já não tem lugar nela: a
/// ligação virou, ou a chave saiu dela. Fora da sala, e para quem recebe
/// (`ligacao` é `None`), nunca.
fn perdeu_o_lugar_na_ligacao(
    server: &Server,
    ligacao: Option<(crate::campainha::Chave, u64)>,
) -> bool {
    match (&server.recepcao, ligacao) {
        (Some(recepcao), Some((chave, geracao))) => !recepcao.continua_na_ligacao(chave, geracao),
        _ => false,
    }
}

/// Devolve à recepção da sala a passagem desta conexão. Só a última conexão
/// viva de uma pessoa a tira da ligação: quem recebe desliga, e um convidado
/// abre a tolerância dele. Num servidor que não é sala, nada.
fn sair_da_sala(
    server: &Server,
    na_sala: Option<(crate::campainha::Chave, crate::campainha::Passagem)>,
) {
    let (Some(recepcao), Some((chave, passagem))) = (&server.recepcao, na_sala) else {
        return;
    };
    recepcao.saiu(chave, passagem);
}

/// Espera o motivo da recusa sair do fio antes de a conexão morrer.
///
/// `specs/02-protocolo.md` exige que a razão de uma recusa seja específica,
/// "nunca genérica". Escrever o `Disconnecting` não bastava: `bail!` devolve, a
/// `Connection` é recolhida, e o QUIC derruba tudo — inclusive o quadro que
/// ainda não tinha saído. **O cliente lia erro de conexão e mostrava "não foi
/// possível alcançar o servidor"**, mandando a pessoa procurar problema de rede
/// enquanto a resposta era "esse apelido é de outra pessoa".
///
/// `stopped()` volta quando o outro lado reconheceu o fim do fluxo, que é a
/// prova de que ele leu. O prazo existe porque um cliente que sumiu no meio da
/// recusa não pode segurar a tarefa: um segundo é muito mais do que o
/// loopback precisa e pouco para quem não está mais lá.
async fn despedir(
    connection: &crate::transporte::Conexao,
    send: &mut crate::transporte::Envio,
    motivo: &[u8],
) {
    despedir_com(connection, send, 0, motivo).await;
}

/// [`despedir`] com um código de fechamento próprio. Só o FellBehind tem um
/// (`CODIGO_FICOU_PARA_TRAS`); as outras despedidas fecham com o código 0.
async fn despedir_com(
    connection: &crate::transporte::Conexao,
    send: &mut crate::transporte::Envio,
    codigo: u32,
    motivo: &[u8],
) {
    // `entregue` é o `stopped()` do QUIC no enlace: volta quando o par
    // confirmou o fim, cortou, ou a conexão caiu.
    let _ = tokio::time::timeout(Duration::from_secs(1), send.entregue()).await;
    // Fechar com motivo, em vez de deixar cair: dá ao outro lado um encerramento
    // limpo em vez de um tempo esgotado.
    connection.close(codigo, motivo);
}

/// **Guarda o assento da graça de uma sessão que acabou, por qualquer caminho.**
///
/// The connection is gone. Hold the seat for the grace window rather than
/// letting a tunnel cost somebody their place — specs/02-protocolo.md.
///
/// Roda no `serve`, logo antes do [`desassentar`], e por isso cobre **toda**
/// saída do `run_session`. Morava no fim do laço, e só rodava quando o laço saía
/// pelo `break`: uma escrita que falhava (`?`) ou a vigia do FellBehind
/// ([`escrever_vigiando`]) saíam sem reserva, e a reconexão chegava sem sala.
/// Era o oposto da queda recuperável.
///
/// A sala vem da **lotação desta sessão**, e não de uma variável do laço que
/// um `?` não devolve: o assento que esta conexão tem agora é o que ela guarda.
///
/// **Só se esta ainda for a conexão desta pessoa.** Uma sessão que morre
/// depois de a pessoa já ter voltado guardava um assento com o `ssrc` dela, e
/// essa reserva obsoleta vale cinco minutos: quem saiu da sala de propósito e
/// se desconectou em seguida era re-sentado na conexão seguinte por causa de
/// uma reserva deixada por uma conexão anterior. Mesma família do defeito que
/// `desassentar` fecha, e a mesma pergunta o resolve.
async fn reservar_ao_sair(server: &Server, session: &Session) {
    let sala = server
        .occupancy
        .lock()
        .await
        .everywhere()
        .into_iter()
        .find(|(_, quem)| quem.person == session.person && quem.sessao == session.id)
        .map(|(sala, _)| sala);
    let Some(id) = sala else {
        return;
    };
    let presentes = server.presentes.lock().await;
    let mut slots = server.slots.lock().await;
    if crate::server::reservar_o_assento_da_carencia(
        &presentes,
        &mut slots,
        session.person,
        session.id,
        id,
        session.ssrc,
        Instant::now(),
    ) {
        // O assento volta para este aparelho, e não para outro da mesma conta.
        slots.lembrar_o_aparelho(session.person, session.aparelho.clone());
    } else {
        // Contado, e não só dito: o guarda acerta **não** escrevendo, e um
        // teste de ponta a ponta não tem como distinguir «a reserva foi
        // recusada» de «esta conexão nunca chegou ao fim» olhando só para o
        // efeito. Ver [`crate::server::Desassentamentos::reserva_obsoleta`].
        server.desassentamentos.reserva_obsoleta();
        tracing::info!(
            person = %session.person,
            sessao = %session.id,
            "esta conexão já não é a desta pessoa; o assento não foi reservado por ela"
        );
    }
}

/// De quanto em quanto a escrita pendente olha o barramento (ver
/// [`escrever_vigiando`]).
const VIGIA_DO_ATRASO: Duration = Duration::from_millis(250);

/// A sessão ficou para trás enquanto uma escrita esperava crédito.
///
/// É o erro que tira a sessão do laço, como qualquer escrita que falha. A
/// conexão já foi fechada com [`seele_proto::transport::CODIGO_FICOU_PARA_TRAS`]
/// por [`escrever_vigiando`], e o atraso já foi contado.
#[derive(Debug, thiserror::Error)]
#[error("a sessão ficou {quantos} eventos para trás com a escrita parada")]
struct FicouParaTras {
    quantos: u64,
}

/// **Uma escrita para o par que não esquece o barramento.**
///
/// Com o crédito `0x04`, quem para de ler segura esta escrita, e ela fica
/// pendente pelo tempo que o par quiser. Enquanto isso a sessão não volta ao
/// `events.recv()`, e o `Lagged` que encerraria a sessão não é visto nunca. Era
/// o buraco da pendência nº 1 por outro lado: a sessão ficava presa, os eventos
/// saíam do anel e mensagens gravadas sumiam para aquela pessoa, sem palavra e
/// sem número.
///
/// A vigia olha, a cada [`VIGIA_DO_ATRASO`], quantos eventos este receptor
/// ainda não leu. Passou do anel, o `broadcast` já descartou eventos desta
/// sessão. Então a escrita é abandonada, o atraso é contado e a conexão fecha
/// com `CODIGO_FICOU_PARA_TRAS`, que não depende de crédito para chegar.
///
/// **Sem `Disconnecting` depois**: a escrita abandonada pode ter deixado meio
/// quadro no fluxo, e um quadro depois dela seria lido torto. O código é a
/// despedida inteira, e o cliente o lê como `FellBehind`.
///
/// A contrapressão sem perda (a escrita pendente com o barramento dentro do
/// anel) não fecha nada: só espera, como antes.
async fn escrever_vigiando<T>(
    send: &mut crate::transporte::Envio,
    versao: u8,
    events: &tokio::sync::broadcast::Receiver<Event>,
    connection: &crate::transporte::Conexao,
    server: &Server,
    person: PersonId,
    mensagem: &T,
) -> Result<()>
where
    T: serde::Serialize + seele_proto::control::Validate,
{
    let escrita = frame::write_em(send, versao, mensagem);
    tokio::pin!(escrita);
    let mut vigia = tokio::time::interval(VIGIA_DO_ATRASO);
    vigia.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            feita = &mut escrita => return feita,
            _ = vigia.tick() => {
                let nao_lidos = events.len();
                if nao_lidos > crate::server::ANEL_DO_BARRAMENTO {
                    let quantos = (nao_lidos - crate::server::ANEL_DO_BARRAMENTO) as u64;
                    server.atrasos.registrar(quantos);
                    tracing::warn!(
                        %person,
                        quantos,
                        "o barramento passou à frente desta sessão com a escrita parada; \
                         fechando com o código de quem ficou para trás"
                    );
                    connection.close(
                        seele_proto::transport::CODIGO_FICOU_PARA_TRAS,
                        b"fell behind",
                    );
                    return Err(FicouParaTras { quantos }.into());
                }
            }
        }
    }
}

/// Se a escrita falhou só porque a mensagem não passou pela validação ou não
/// coube no quadro, isto é, antes de qualquer byte ir ao fluxo.
///
/// `frame::write_em` codifica e enquadra antes do `write_all`, e os dois
/// passos falham com [`seele_proto::control::ControlError`]; a E/S falha com
/// outro tipo. É essa diferença que deixa descartar uma mensagem sem deslocar
/// o enquadramento de quem lê.
fn so_nao_codificou(erro: &anyhow::Error) -> bool {
    erro.downcast_ref::<seele_proto::control::ControlError>()
        .is_some()
}

/// A handshake that did not succeed, with the reason to send back.
struct Refusal {
    reason: DisconnectReason,
    detail: String,
}

/// O que a fase 1 do aperto deixa para a fase 3: quem provou a chave, e o que a
/// admissão já disse antes da prova.
struct Provado {
    version: u8,
    client: String,
    nickname: String,
    public_key: Vec<u8>,
    /// As APIs de MOD que o app declarou rodar. Ver [`admitir`].
    apis_de_mod: Vec<u32>,
    passe: Option<crate::admissao::Passe>,
    recusa_adiada: Option<String>,
    chegada: (crate::portaria::Segredo, String),
    /// O nome da ponte por onde esta entrada chegou, quando declarou
    /// (protocolo 14).
    pela_ponte: Option<String>,
    /// O material de chave do `Hello` (ADR 0076). Só um servidor cego o lê.
    material_e2ee: Option<Vec<u8>>,
}

/// O que o primeiro quadro pediu: entrar, ou só a aparência pública.
enum Primeiro {
    /// Um `Hello`, com a chave provada.
    Entrar(Box<Provado>),
    /// Um `PedirAparencia` (ADR 0080), no número negociado com a faixa dele.
    Aparencia { versao: u8, ja_tem: Vec<[u8; 32]> },
}

async fn handshake(
    send: &mut crate::transporte::Envio,
    recv: &mut crate::transporte::Recebe,
    server: &Server,
    impressao_dtls_do_cliente: &[u8; 32],
    carimbo: &mut u8,
) -> std::result::Result<Primeiro, Refusal> {
    // O primeiro quadro, **bruto**: o carimbo é conferido antes do `decode`.
    //
    // O `decode` recusaria um número fora da faixa sem dizer qual veio, e a
    // recusa saía como `ProtocolViolation` no carimbo deste servidor — que um
    // par de outra versão não lê. A 0.15.1 via «não foi possível alcançar o
    // servidor» em vez de «versão incompatível» (adendo de 08/10/2026, §5).
    let primeiro = frame::ler_bruto(recv).await.map_err(|fim| Refusal {
        reason: DisconnectReason::ProtocolViolation,
        detail: format!("could not read Hello: {fim}"),
    })?;
    let Some(&carimbo_do_par) = primeiro.first() else {
        return Err(Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: "the first frame was empty".into(),
        });
    };
    if let Err(incompativel) = seele_proto::version::confere_o_carimbo(carimbo_do_par) {
        // `Disconnecting { Incompatible }` no carimbo que o par lê: os bytes
        // de `control::recusa_por_versao`, congelados pelo ADR 0058.
        *carimbo = seele_proto::control::carimbo_da_recusa(carimbo_do_par);
        return Err(Refusal {
            reason: DisconnectReason::Incompatible,
            detail: format!("first frame stamped {carimbo_do_par}: {incompativel}"),
        });
    }
    // Um número que esta build fala: é nele que o par lê o que vier antes da
    // negociação.
    *carimbo = carimbo_do_par;
    let hello =
        seele_proto::control::decode::<ClientMessage>(&primeiro).map_err(|error| Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: format!("could not read Hello: {error}"),
        })?;

    // **A aparência pública, no lugar do `Hello`** (ADR 0080): quem só quer
    // desenhar o cartão não entra. Antes do porteiro, da senha e da prova:
    // não há o que conferir de quem não vai entrar, e nada aqui é segredo.
    // Uma sala pessoal não responde: a aparência de uma pessoa é o perfil
    // dela, e a recusa é a de um servidor que não conhece o pedido.
    if let ClientMessage::PedirAparencia { faixa, ja_tem } = &hello {
        if server.recepcao.is_some() {
            return Err(Refusal {
                reason: DisconnectReason::ProtocolViolation,
                detail: "a sala pessoal não tem aparência pública".into(),
            });
        }
        let versao = seele_proto::version::negociar(*faixa).map_err(|_| Refusal {
            reason: DisconnectReason::Incompatible,
            detail: format!("client speaks protocol {}..={}", faixa.minima, faixa.maxima),
        })?;
        *carimbo = versao;
        return Ok(Primeiro::Aparencia {
            versao,
            ja_tem: ja_tem.clone(),
        });
    }

    // O assento do E2EE: só um servidor cego o guarda (ADR 0076); o em claro
    // continua sem guardar nem repassar (adendo de 08/10/2026, §10).
    let ClientMessage::Hello {
        faixa,
        client,
        join_secret,
        nickname,
        public_key,
        apis_de_mod,
        material_e2ee,
        ..
    } = hello
    else {
        return Err(Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: "first frame was not Hello".into(),
        });
    };

    // O servidor decide: o menor dos máximos, se couber nas duas faixas
    // (ADR 0058). É este número que a sessão guarda e que os portões de
    // vocabulário consultam.
    let version = seele_proto::version::negociar(faixa).map_err(|_| Refusal {
        reason: DisconnectReason::Incompatible,
        detail: format!("client speaks protocol {}..={}", faixa.minima, faixa.maxima),
    })?;
    // Daqui em diante, toda recusa e todo quadro saem no número negociado.
    *carimbo = version;

    // **Um servidor cego não admite quem negociou antes do 16** (ADR 0076):
    // um par desses mandaria texto em claro e não leria nada. Antes do
    // porteiro e da prova: não há o que conferir de quem não vai entrar.
    if server.cego.is_some() && version < crate::cego::protocolo_minimo() {
        return Err(Refusal {
            reason: DisconnectReason::Incompatible,
            detail: format!(
                "este servidor é cego e pede o protocolo {}; o par negociou {version}",
                crate::cego::protocolo_minimo()
            ),
        });
    }

    // O porteiro, antes do desafio criptográfico. Quem não tem direito de estar
    // batendo à porta não deve custar uma verificação de assinatura, e um
    // servidor exposto na internet é varrido o dia inteiro.
    //
    // A recusa é sempre `CredentialRejected`, seja senha errada, convite gasto
    // ou convite vencido. `specs/08-seguranca.md` exige falha uniforme: um erro
    // que distingue os casos conta a quem está adivinhando qual palpite chegou
    // mais perto. O motivo real vai para o log do operador.
    // Conferido aqui e **gasto depois**, quando a portaria também tiver dito
    // que sim. Ver `admissao::Passe`: quem bate numa porta com portaria é
    // mandado tentar de novo, e queimar o convite dele nesta linha o deixaria
    // de fora para sempre — inclusive depois de aprovado.
    //
    // **O Argon2 da senha roda sem o banco na mão e fora do executor**, como o
    // da senha de sala de voz. Isto é antes de qualquer autenticação: feito
    // com o `Mutex` da persistência fechado e numa thread do Tokio, cada
    // batida com um palpite parava o banco de todo mundo pelo tempo de um
    // Argon2. Lê-se a política, solta-se o banco, a conta vai para
    // `spawn_blocking`, e só o que precisa do banco (o convite) volta a ele.
    let politica = {
        let guard = server.persistence.lock().await;
        crate::admissao::Politica::carregar(&guard).map_err(|error| Refusal {
            reason: DisconnectReason::CredentialRejected,
            detail: format!("could not read the admission policy: {error}"),
        })?
    };
    let senha_confere = if politica.tem_senha() && join_secret.is_some() {
        let (politica, segredo) = (politica.clone(), join_secret.clone());
        // Sob o teto de `ARGON2_SIMULTANEOS`: isto é antes de autenticar.
        crate::admissao::conferir_fora_do_executor(move || {
            politica.senha_confere(segredo.as_deref())
        })
        .await
    } else {
        false
    };
    let (passe, recusa_adiada, chegada) = {
        let guard = server.persistence.lock().await;
        // A recusa aqui é **adiada**, e não devolvida na hora.
        //
        // O motivo é um defeito relatado em campo: «aprovei a entrada de
        // alguém e deu como credencial recusada». A política não tem memória —
        // com o servidor fechado ela exige segredo de todo mundo, sempre — e o
        // convite que trouxe a pessoa é de uso único, gasto quando ela entrou.
        // Na volta, ela é barrada por `ConviteGasto` **nesta linha**, antes de
        // a portaria poder dizer que já a admitiu.
        //
        // Quem tem decisão de `admitido` gravada não precisa de segredo nenhum:
        // a portaria **é** a credencial durável de uma pessoa, e o segredo é a
        // porta de quem ainda é estranho.
        //
        // Mas a impressão digital ainda não está provada aqui — a assinatura só
        // é conferida adiante —, e é por isso que isto vira uma recusa guardada
        // em vez de um perdão. Ela é descartada mais abaixo, e só depois da
        // assinatura, se `portaria::ja_admitido` disser que sim.
        //
        // O custo do adiamento é uma verificação de Ed25519 para quem chega com
        // segredo errado, e o balde por endereço do ADR 0025 já limita quantas
        // vezes por minuto. É mais barato que o Argon2 que o caminho da senha
        // pagaria, e o que se compra com ele é quem foi aprovado poder voltar.
        //
        // A impressão que vai junto é a que o `Hello` **diz**, ainda sem prova:
        // serve só para um convite de vários usos reconhecer quem já entrou com
        // ele (ADR 0071). Quem afirma uma chave alheia passa daqui e cai na
        // assinatura, logo abaixo; o uso só é gravado com a chave provada.
        let declarada = seele_proto::transport::key_fingerprint(&public_key);
        let avaliado = politica.avaliar_com_a_senha_conferida(
            &guard,
            join_secret.as_deref(),
            Some(&declarada),
            senha_confere,
        );
        let (passe, recusa_adiada) = match avaliado {
            Ok(Ok(passe)) => (Some(passe), None),
            Ok(Err(recusa)) => (None, Some(format!("admissão recusada: {recusa:?}"))),
            Err(error) => {
                return Err(Refusal {
                    reason: DisconnectReason::CredentialRejected,
                    detail: format!("could not evaluate admission: {error}"),
                });
            }
        };
        // Só o nome do que acabou de acontecer, para o cartão que a portaria
        // mostra lá embaixo. Nada aqui decide: a decisão foi a linha acima.
        let chegada =
            crate::portaria::como_chegou(&guard, politica.aberto(), join_secret.as_deref());
        (passe, recusa_adiada, chegada)
    };

    let key: [u8; PUBLIC_KEY_LEN] = public_key.clone().try_into().map_err(|_| Refusal {
        reason: DisconnectReason::CredentialRejected,
        detail: "public key was not 32 bytes".into(),
    })?;
    let verifying = VerifyingKey::from_bytes(&key).map_err(|_| Refusal {
        reason: DisconnectReason::CredentialRejected,
        detail: "public key is not a valid Ed25519 point".into(),
    })?;
    // Uma chave de ordem pequena não prova posse de nada: a conferência comum
    // aceita com ela assinaturas que não pedem chave privada. Recusada aqui,
    // antes do desafio, e a prova lá embaixo é conferida com `verify_strict`.
    // Achado da F2, 08/10/2026.
    if verifying.is_weak() {
        return Err(Refusal {
            reason: DisconnectReason::CredentialRejected,
            detail: "public key has small order".into(),
        });
    }

    // A fresh nonce per handshake, or a recorded Response could be replayed.
    let nonce: [u8; NONCE_LEN] = rand::random();
    frame::write_em(
        send,
        version,
        &ServerMessage::Challenge {
            nonce: nonce.to_vec(),
        },
    )
    .await
    .map_err(|error| Refusal {
        reason: DisconnectReason::ProtocolViolation,
        detail: format!("could not send Challenge: {error}"),
    })?;

    // **A declaração da ponte, antes da prova** (protocolo 14, ADR 0074):
    // quem negociou o 14 e chega pela ponte de um amigo diz o nome dele aqui.
    // Uma vez só, e só de quem negociou o número que a conhece; a quem não
    // negociou, o segundo quadro é a prova, como sempre foi.
    let mut segundo = frame::read::<ClientMessage>(recv)
        .await
        .map_err(|error| Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: format!("could not read Response: {error}"),
        })?;
    let mut pela_ponte = None;
    if let ClientMessage::EntroPelaPonte { ponte } = &segundo {
        if version < seele_proto::vocabulario::desde_do_cliente(&segundo) {
            return Err(Refusal {
                reason: DisconnectReason::ProtocolViolation,
                detail: format!("the bridge declaration needs protocol 14, negotiated {version}"),
            });
        }
        pela_ponte = Some(ponte.clone());
        segundo = frame::read::<ClientMessage>(recv)
            .await
            .map_err(|error| Refusal {
                reason: DisconnectReason::ProtocolViolation,
                detail: format!("could not read Response: {error}"),
            })?;
    }
    let ClientMessage::Response { proof } = segundo else {
        return Err(Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: "second frame was not Response".into(),
        });
    };

    let signature: [u8; 64] = proof.as_slice().try_into().map_err(|_| Refusal {
        reason: DisconnectReason::CredentialRejected,
        detail: "proof was not a 64-byte signature".into(),
    })?;

    // specs/08-seguranca.md wants a uniform failure: nothing here says whether
    // the key is known, only whether the signature holds.
    //
    // **O S2:** a prova é sobre o rótulo, a impressão **deste** servidor e o
    // nonce (adendo de 08/10/2026, §9). Uma prova feita para outro servidor
    // carrega a impressão dele e não confere aqui, com a mesma recusa uniforme
    // de qualquer assinatura que não confere.
    //
    // **E a D5 da 0.17:** o rótulo é o `SEELE/2 prova-de-cliente\0`, e a prova
    // amarra também a impressão do certificado DTLS **que este lado viu** do
    // cliente. Ela não vem do cliente: vem do enlace. Uma prova feita numa
    // conexão (com outro DTLS) não vale nesta, nem repassada por quem está no
    // meio com um DTLS próprio. Na sala pessoal, `server.impressao` é o
    // SHA-256 da chave da sala (`Daemon::bind`), que é o que quem liga por
    // código assina.
    let assinada = seele_proto::assinatura::prova_de_cliente_2(
        &server.impressao,
        impressao_dtls_do_cliente,
        &nonce,
    );
    verifying
        .verify_strict(&assinada, &Signature::from_bytes(&signature))
        .map_err(|_| Refusal {
            reason: DisconnectReason::CredentialRejected,
            detail: "signature did not verify".into(),
        })?;

    // **A opção de quem hospeda**, depois da prova: quem não provou a chave
    // não fica sabendo se este servidor aceita pontes. Antes da portaria e da
    // conta, para uma entrada recusada não deixar pedido nem conta nova.
    if pela_ponte.is_some() {
        let aceitas = {
            let guard = server.persistence.lock().await;
            crate::entradas_pela_ponte::aceitas(&guard)
        };
        match aceitas {
            Ok(true) => {}
            Ok(false) => {
                return Err(Refusal {
                    reason: DisconnectReason::PonteRecusada,
                    detail: "this server does not accept entries through a friend's bridge".into(),
                });
            }
            // Falha fechada, como o resto da porta: o banco que não responde
            // não abre uma exceção que quem hospeda pode ter desligado.
            Err(error) => {
                return Err(Refusal {
                    reason: DisconnectReason::PonteRecusada,
                    detail: format!("could not read the bridge option: {error}"),
                });
            }
        }
    }

    Ok(Primeiro::Entrar(Box::new(Provado {
        version,
        client,
        nickname,
        public_key,
        apis_de_mod,
        passe,
        recusa_adiada,
        chegada,
        pela_ponte,
        material_e2ee,
    })))
}

/// Se esta chave **já é membro** do servidor, antes de entrar agora: admitida
/// pela portaria quando ela está ligada, ou dona de uma conta quando não está.
///
/// Com a portaria ligada, ter conta não basta — uma conta de antes da portaria
/// que nunca foi admitida espera como qualquer um, e para ela o convite VIP
/// continua valendo e gastando. Banida conta como membro aqui de propósito:
/// sem passe ela não gasta nada, e o banimento a barra adiante como sempre.
/// Um banco que não responde conta como **não** membro: o convite segue o
/// caminho de sempre, e o pior caso é gastar um uso, nunca abrir uma porta.
async fn ja_e_membro(server: &Server, impressao: &str, chave: &[u8]) -> bool {
    use rusqlite::OptionalExtension;
    let guard = server.persistence.lock().await;
    match crate::portaria::ligada(&guard) {
        Ok(true) => crate::portaria::ja_admitido(&guard, impressao).unwrap_or(false),
        Ok(false) => guard
            .connection()
            .query_row(
                "SELECT 1 FROM people WHERE public_key = ?1",
                rusqlite::params![chave],
                |_| Ok(()),
            )
            .optional()
            .map(|conta| conta.is_some())
            .unwrap_or(false),
        Err(_) => false,
    }
}

/// Se a conta desta chave está banida agora. Para o convite que entra direto
/// não gastar um uso nem gravar uma admissão em nome de quem não entra.
///
/// Uma chave sem conta não está banida — banir é sobre a conta. **Um banco
/// que não responde conta como banida**: falha fechada, como o resto da
/// porta; o convite fica intacto e a pessoa tenta de novo.
fn chave_banida(persistence: &crate::persistence::Persistence, chave: &[u8]) -> bool {
    use rusqlite::OptionalExtension;
    let pessoa: rusqlite::Result<Option<i64>> = persistence
        .connection()
        .query_row(
            "SELECT id FROM people WHERE public_key = ?1",
            rusqlite::params![chave],
            |linha| linha.get(0),
        )
        .optional();
    match pessoa {
        Ok(None) => false,
        Ok(Some(id)) => u64::try_from(id).map_or(true, |id| {
            Permissions::new(persistence)
                .is_banned(PersonId(id))
                .unwrap_or(true)
        }),
        Err(error) => {
            tracing::error!(%error, "não consegui ver se a chave está banida; recusando o convite");
            true
        }
    }
}

/// Recusa quem está banido, e **falha fechada**: um banco que não responde à
/// pergunta recusa a entrada.
///
/// Era `is_banned(..).unwrap_or(false)`, e um erro de banco deixava o banido
/// entrar. Quem foi posto para fora não volta porque o banco falhou. A recusa por erro
/// sai como `CredentialRejected`, a mesma de quando a conta não pôde ser
/// estabelecida logo acima, e não como `Banned`: o banco não disse que a
/// pessoa está banida, e quem chega não deve ler isso de um erro.
fn conferir_o_banimento(permissions: &Permissions<'_>, person: PersonId) -> Result<(), Refusal> {
    match permissions.is_banned(person) {
        Ok(false) => Ok(()),
        Ok(true) => Err(Refusal {
            reason: DisconnectReason::Banned,
            detail: format!("person {person} is banned"),
        }),
        Err(error) => {
            tracing::error!(%error, "não consegui ver se a conta está banida; recusando a entrada");
            Err(Refusal {
                reason: DisconnectReason::CredentialRejected,
                detail: format!("could not check the ban: {error}"),
            })
        }
    }
}

/// O motivo de um banimento que este servidor guarda e devolve: nenhum num
/// servidor cego.
///
/// O motivo é texto livre de quem modera, escrito sobre uma pessoa, e num
/// servidor cego ele ficava em claro na máquina cujo modelo promete não ler
/// texto (ADR 0076). Lá, o motivo não é gravado, e um
/// motivo gravado antes desta versão não é devolvido: os já gravados ficam
/// onde estão até o dono decidir, porque apagá-los é mexer em dado de quem
/// hospeda.
fn motivo_guardado<'a>(server: &Server, reason: Option<&'a str>) -> Option<&'a str> {
    if server.cego.is_some() {
        None
    } else {
        reason
    }
}

/// [`motivo_guardado`] na lista de banidos que sai a quem pode banir.
fn banidos_sem_motivo_no_cego(
    server: &Server,
    mut banidos: Vec<seele_proto::control::Banido>,
) -> Vec<seele_proto::control::Banido> {
    if server.cego.is_some() {
        for banido in &mut banidos {
            banido.reason = None;
        }
    }
    banidos
}

/// A batida pode esperar o disco (SQLite/FULL e disputa com outra conexão).
/// O mutex é adquirido sem bloquear o executor, antes de despachar a escrita:
/// só uma tarefa de banco ocupa o pool, e a voz continua durante essa espera.
async fn consultar_portaria(
    server: &Server,
    impressao: String,
    nickname: String,
    recusa_adiada: Option<String>,
    chegada: (crate::portaria::Segredo, String),
    convite_direto: Option<(crate::admissao::Passe, Vec<u8>)>,
) -> std::result::Result<(), Refusal> {
    let mut guard = Arc::clone(&server.persistence).lock_owned().await;
    tokio::task::spawn_blocking(move || {
        let (segredo, observacao) = chegada;

        // **O convite que entra direto** (ADR 0071): quem hospeda disse, ao
        // criá-lo, que quem o trouxer não espera a portaria. A decisão
        // `admitido` é gravada em nome dele — ver `portaria::entrar_pelo_convite`.
        //
        // **O banimento vem antes**, e é a terceira camada continuando a
        // valer: a conta banida seria barrada adiante, no `is_banned`, mas só
        // depois de o convite ter gasto um uso e gravado uma admissão em nome
        // de quem não entra. Uma recusa por banimento aqui não gasta nada.
        if let Some((passe, chave)) = convite_direto {
            if chave_banida(&guard, &chave) {
                return Err(Refusal {
                    reason: DisconnectReason::Banned,
                    detail: format!("portaria: {impressao} está banida; o convite não vale"),
                });
            }
            return match crate::portaria::entrar_pelo_convite(
                &mut guard, &passe, &impressao, &nickname,
            ) {
                Ok(Ok(crate::portaria::Resposta::Entra)) => {
                    tracing::info!(%impressao, %nickname, "entrou direto pelo convite");
                    Ok(())
                }
                Ok(Ok(crate::portaria::Resposta::Recusado)) => Err(Refusal {
                    reason: DisconnectReason::AdmissionDenied,
                    detail: format!("portaria: {impressao} foi recusada; o convite não desfaz"),
                }),
                Ok(Ok(crate::portaria::Resposta::Pendente)) => Err(Refusal {
                    reason: DisconnectReason::AdmissionPending,
                    detail: format!("portaria: {impressao} aguarda decisão"),
                }),
                // Perdeu a corrida pelo último uso, ou o convite foi revogado
                // no meio do aperto: a recusa uniforme de sempre.
                Ok(Err(recusa)) => Err(Refusal {
                    reason: DisconnectReason::CredentialRejected,
                    detail: format!("admissão recusada ao gastar: {recusa:?}"),
                }),
                Err(error) => {
                    tracing::error!(%error, "could not admit by the invite");
                    Err(Refusal {
                        reason: DisconnectReason::AdmissionPending,
                        detail: format!("could not admit by the invite: {error}"),
                    })
                }
            };
        }

        // Aqui a impressão digital **está provada**: a assinatura sobre o nonce
        // foi conferida acima. É o primeiro ponto do aperto de mão onde dá para
        // perguntar «esta pessoa já foi admitida?» sem que a resposta valha
        // para quem só afirmou ser ela.
        //
        // `ja_admitido` e não `bater`: aquela responde `Entra` a todo mundo com
        // a portaria desligada, e perdoar um segredo errado por causa disso
        // abriria a porta de todo servidor que não usa portaria.
        if let Some(recusa) = recusa_adiada {
            // **Quem hospeda não precisa do segredo da própria casa.** O app
            // entra no servidor que acabou de subir sem segredo nenhum, e num
            // servidor com senha e **sem** a portaria o `ja_admitido` de baixo
            // responde `false` (ele só vale com ela ligada): o dono era
            // recusado na própria porta, com `CredentialRejected`, e o app não
            // tem onde ele digitar a senha que ele mesmo escolheu. O dono é o
            // que a máquina que hospeda declarou (`cargos::declarar_proprietario`,
            // ADR 0064), e a impressão aqui já está provada. O guarda é
            // `tests/dono_num_servidor_com_senha.rs`.
            let dono = crate::cargos::e_o_proprietario(&guard, &impressao);
            let conhecida =
                dono || crate::portaria::ja_admitido(&guard, &impressao).unwrap_or(false);
            // **E quem ainda está na fila continua na fila, com o nome certo.**
            //
            // A tela de espera do cliente bate de novo a cada quinze segundos, e
            // essa batida vai **sem segredo**: o convite é de uso único e
            // `conectar` não o lembra, porque reenviá-lo seria gastar de novo o
            // que já foi gasto. Sem esta linha ela parava aqui, e quem estava
            // esperando permissão recebia «credencial recusada» — resposta sobre
            // um problema que a pessoa não tem, no meio de uma espera que estava
            // correndo normalmente.
            //
            // Relatado assim: «o portão barra e pede liberação, o host libera, e
            // no recall ele não reconhece e fica no loop. O usuário precisa sair
            // da sala de permissão e tentar conectar novamente.» Sair e voltar
            // funcionava porque a entrada manda o convite de novo, e a batida da
            // espera não.
            //
            // O perdão é estreito: `pedido_pendente` só responde `true` para uma
            // chave **provada** que já passou pela camada do segredo uma vez —
            // é o que criou a linha na fila —, e o que ela ganha é continuar
            // esperando, não entrar. Ver o cabeçalho daquela função.
            let na_fila =
                !conhecida && crate::portaria::pedido_pendente(&guard, &impressao).unwrap_or(false);
            if na_fila {
                tracing::info!(
                    %impressao,
                    "segredo ausente numa batida de quem já espera decisão; segue esperando"
                );
                return Err(Refusal {
                    reason: DisconnectReason::AdmissionPending,
                    detail: format!("portaria: {impressao} aguarda decisão"),
                });
            }
            if !conhecida {
                return Err(Refusal {
                    reason: DisconnectReason::CredentialRejected,
                    detail: recusa,
                });
            }
            if dono {
                tracing::info!(%impressao, "sem segredo, mas é quem hospeda; entra");
            } else {
                tracing::info!(
                    %impressao,
                    "segredo recusado, mas a portaria já admitiu esta chave; entra"
                );
            }
        }

        match crate::portaria::bater(&mut guard, &impressao, &nickname, segredo, &observacao) {
            Ok(crate::portaria::Resposta::Entra) => {
                // Bases iguais são admitidas. O registro atribui uma tag
                // distinta sem transferir identidade ou autoridade.
                // O convite **não** é gasto aqui: só depois dos MODs, logo
                // abaixo do `exigir_aceite_dos_mods`. Ver lá.
            }
            Ok(crate::portaria::Resposta::Pendente) => {
                tracing::info!(%impressao, %nickname, "knock waiting for the host");
                return Err(Refusal {
                    reason: DisconnectReason::AdmissionPending,
                    detail: format!("portaria: {impressao} aguarda decisão"),
                });
            }
            Ok(crate::portaria::Resposta::Recusado) => {
                return Err(Refusal {
                    reason: DisconnectReason::AdmissionDenied,
                    detail: format!("portaria: {impressao} foi recusada"),
                });
            }
            // Um banco que não responde não é prova de que a porta pode abrir,
            // e a falha aqui cai para o lado fechado como em `voice_room_liberado`.
            // Pendente e não recusado: a máquina falhou, não a pessoa.
            Err(error) => {
                tracing::error!(%error, "could not consult the doorkeeper");
                return Err(Refusal {
                    reason: DisconnectReason::AdmissionPending,
                    detail: format!("could not consult the doorkeeper: {error}"),
                });
            }
        }
        Ok(())
    })
    .await
    .map_err(|error| Refusal {
        reason: DisconnectReason::AdmissionPending,
        detail: format!("could not run the doorkeeper: {error}"),
    })?
}

/// A fase 3 do aperto: a portaria, a conta, os MODs e o `Session`.
async fn admitir(
    provado: Provado,
    send: &mut crate::transporte::Envio,
    recv: &mut crate::transporte::Recebe,
    config: &ServerConfig,
    registry: &Registry,
    server: &Server,
) -> std::result::Result<Session, Refusal> {
    let Provado {
        version,
        client,
        nickname,
        public_key,
        apis_de_mod,
        passe,
        recusa_adiada,
        chegada,
        pela_ponte,
        material_e2ee,
    } = provado;

    // **As APIs de MOD, antes da portaria e do convite** (a P7c do plano F1b).
    //
    // O `Hello` diz que APIs de MOD o app roda, e um MOD exigido de uma API
    // que ele não roda é uma porta que ele não atravessa: aceitar o anúncio
    // não o faria rodar. Recusado aqui, com a máscara do que falta, a tela diz
    // «atualize o app» — e antes da portaria e do convite, para quem não vai
    // entrar não deixar pedido na fila nem gastar um convite de uso único.
    //
    // A API 0 é «não preenchida» (uma linha de antes da migração 14), e não
    // recusa ninguém. Com o portão dos MODs dormente, nada é exigido. Um banco
    // que não responde não recusa aqui: o portão dos MODs, adiante, decide.
    if crate::mods::anuncio::o_anuncio_alcanca_alguem(server.versao_do_anuncio) {
        let ligados = {
            let guard = server.persistence.lock().await;
            crate::persistence::mods::enabled(&guard)
        };
        match ligados {
            Ok(ligados) => {
                let faltam: Vec<u32> = ligados
                    .iter()
                    .map(|ligado| ligado.api)
                    .filter(|api| *api != 0 && !apis_de_mod.contains(api))
                    .collect();
                if !faltam.is_empty() {
                    return Err(recusa_de_mod(
                        version,
                        server.versao_do_anuncio,
                        DisconnectReason::ModsDeOutraApi {
                            apis: seele_proto::control::mascara_de_apis(&faltam),
                        },
                        format!("o app roda as APIs de MOD {apis_de_mod:?}, e faltam {faltam:?}"),
                    ));
                }
            }
            Err(erro) => {
                tracing::warn!(%erro, "não deu para ler as APIs dos MODs antes da portaria");
            }
        }
    }

    // A portaria — ADR 0030. A terceira camada, e a única que decide sobre
    // gente em vez de sobre um segredo.
    //
    // **Aqui**, e não junto com `admissao` lá em cima, porque só agora a chave
    // foi provada. Fixar uma impressão digital que ninguém demonstrou não é
    // TOFU, é fixar um palpite: qualquer um encheria a fila com chaves alheias,
    // e quem hospeda aprovaria uma pessoa e admitiria outra. O que impede a fila
    // de encher com chaves próprias, que são de graça, é o balde por endereço do
    // ADR 0025, que responde antes de o `Hello` ser lido.
    //
    // **Antes de `register_or_find`**, e isto vale um parágrafo: quem não passa
    // por aqui não vira conta. Se fosse depois, alguém que nunca foi aprovado
    // ocuparia um apelido para sempre — o ADR 0017 prende o nome à chave, e uma
    // batida recusada teria reservado o nome de alguém que jamais entrou.
    //
    // Nada espera. Um pedido pendente derruba a conexão neste instante e fica
    // gravado; ver o cabeçalho de `portaria`.
    let impressao = seele_proto::transport::key_fingerprint(&public_key);
    // O token do convite válido com que esta conexão chegou, antes de o
    // membro abaixo deixar de gastá-lo: num servidor cego, é ele que devolve
    // às chaves quem tinha sido expulso (ADR 0076, migração 26).
    let convite_valido = passe
        .as_ref()
        .and_then(|passe| passe.token().map(str::to_owned));
    // **Quem já é membro não gasta uso de convite** (ADR 0071, pedido do dono
    // em 01/12/2026). Um link VIP circula no grupo, e o membro que clica nele
    // entra pela porta que já tinha — a portaria que o admitiu, ou a conta
    // num servidor sem portaria —, sem comer o uso que era para gente nova.
    // Sem passe, nada se gasta aqui nem no fim do aperto.
    let passe = if passe.is_some() && ja_e_membro(server, &impressao, &public_key).await {
        tracing::info!(%impressao, "já é membro; entra sem gastar o convite");
        None
    } else {
        passe
    };
    consultar_portaria(
        server,
        impressao.clone(),
        nickname.clone(),
        recusa_adiada,
        chegada,
        passe
            .as_ref()
            .filter(|passe| passe.entra_direto())
            .map(|passe| (passe.clone(), public_key.clone())),
    )
    .await?;

    // PERMISSIONS turns the proven key into an account.
    let mut account = {
        let guard = server.persistence.lock().await;
        let permissions = Permissions::new(&guard);

        let (person, criou) = permissions
            .registrar_ou_achar(&public_key, &nickname)
            .map_err(|error| {
                // O apelido tomado ganha razão própria, e é o conserto de um
                // defeito de campo: «aprovei a entrada e continua dando
                // credencial recusada, mesmo fechando o app». Quatro falhas
                // diferentes vestiam a mesma frase, e esta é a única que não
                // passa com o tempo — não adianta tentar de novo, ser aprovado
                // de novo, nem reinstalar. O nome é de outra chave, e só trocar
                // de nome resolve.
                //
                // Distinguir aqui não fere a uniformidade que a
                // `specs/08-seguranca.md` pede: esta linha é depois da
                // assinatura e depois da portaria, então nada foi adivinhado —
                // e num servidor sem portaria os apelidos que se poderiam
                // enumerar aqui são os que o roster entrega a quem entra.
                if matches!(
                    error.downcast_ref::<crate::permissions::Refusal>(),
                    Some(crate::permissions::Refusal::NicknameTaken)
                ) {
                    return Refusal {
                        reason: DisconnectReason::NicknameTaken,
                        detail: format!("o apelido {nickname} é de outra chave"),
                    };
                }
                Refusal {
                    reason: DisconnectReason::CredentialRejected,
                    detail: format!("could not establish an account: {error}"),
                }
            })?;

        conferir_o_banimento(&permissions, person.id)?;

        // **Uma conta nova é um membro novo** para quem já está (o FORA DO AR,
        // D-fio-4). Só na criação: quem volta já era membro. Aqui, e não no
        // `run_session`, porque só o `registrar_ou_achar` sabe que criou; e
        // vale mesmo que o portão dos MODs, adiante, não a deixe entrar —
        // a conta existe, e é membro na lista de quem entrar depois.
        if criou && manda_a_lista_de_membros(server) {
            let _ = server.events.send(Event::MembroNovo {
                membro: seele_proto::control::Membro {
                    id: person.id,
                    nickname: person.nickname.clone(),
                },
            });
        }

        // Bootstrap: somebody has to be able to set the first roles before there
        // is an operator to do it. Applied through PERMISSIONS rather than around
        // it, so authorisation still has exactly one source of truth
        // (`specs/08-seguranca.md`).
        if config.observers.iter().any(|name| name == &nickname) {
            let _ = permissions.revoke_role(person.id, permissions::PERSON_ROLE);
            let _ = permissions.grant_role(person.id, permissions::OBSERVER_ROLE);
        }

        let may = |permission| permissions.may(person.id, permission).unwrap_or(false);
        let (voice_rooms, channels, roles) = read_server(&guard).map_err(|error| Refusal {
            reason: DisconnectReason::ServerShuttingDown,
            detail: format!("could not read the server: {error}"),
        })?;
        // Resolved here rather than left for the shell to work out from `roles`:
        // "negadas vencem concedidas" is one rule and belongs in one place.
        let permissions = permissions.permissions(person.id).unwrap_or_default();

        Account {
            id: person.id,
            nickname: person.nickname,
            may_speak: may(Permission::Speak),
            may_write: may(Permission::WriteChannel),
            voice_rooms,
            channels,
            roles,
            permissions,
        }
    };

    // **O material de chave, num servidor cego** (ADR 0076): conferido contra
    // a identidade provada e guardado; ausente ou torto, a pessoa entra sem
    // material (e sem chave), e o registro diz.
    if server.cego.is_some() {
        let guard = server.persistence.lock().await;
        crate::cego::guardar_material(&guard, account.id, &public_key, material_e2ee.as_deref());
    }

    // ---------------------------------------------------------------- MODs
    //
    // ADR 0045: «quem não aceita, não entra».
    //
    // **Aqui**, e as duas pontas do lugar são decisões:
    //
    // - **depois da assinatura e da portaria**, porque a lista de MODs é
    //   configuração de quem hospeda, e quem varre a internet não tem por que
    //   recebê-la só por abrir uma conexão;
    // - **antes do `Session`**, porque o `Session` é o fluxo protegido — é dele
    //   que saem as salas, os canais, os papéis e as permissões. Não entrar tem
    //   de querer dizer não receber nada.
    //
    // Não há prazo próprio: o aperto de mão inteiro já corre dentro do
    // `HANDSHAKE_TIMEOUT`, então quem não responde encontra
    // `DisconnectReason::HandshakeTimeout` — que é o que de fato aconteceu.
    // **Assinado antes de ler a tabela**, e a ordem é o conserto de uma corrida
    // estreita: entre a leitura do conjunto e a assinatura cabe uma troca de
    // MOD, e uma sessão que assinasse depois entraria com um aceite velho sem
    // nunca ser acordada. Assinando antes, qualquer mudança a partir daqui
    // acorda esta conexão — e uma que tenha acontecido no meio acorda de graça,
    // porque o laço compara identidades em vez de confiar no aviso.
    let aviso_de_mods = server.persistence.lock().await.mods_mudaram();
    let conjunto_aceito = exigir_aceite_dos_mods(send, recv, server, version).await?;

    // **Entrou de verdade: agora o convite é gasto** — quando houve um. Sem
    // passe não há o que gastar: é quem entrou pela porta que a portaria já
    // tinha aberto, ou pela senha, e nada se consome.
    //
    // Era gasto na portaria, antes dos MODs, e quem os recusava — todo app que
    // ainda não os tinha aceitado: ele recusa, devolve a lista à tela e entra de
    // novo depois do sim — voltava com o mesmo convite e recebia
    // `CredentialRejected` (hipótese da F8, medida em 09/10/2026; o caso irmão
    // da P4, o apelido). Aqui, a recusa dos MODs deixa o convite intacto.
    //
    // Perder a corrida aqui é o mesmo caso de sempre — dois clientes com o
    // mesmo convite no mesmo instante — e a recusa dele continua uniforme.
    if let Some(passe) = passe.as_ref() {
        let mut guard = server.persistence.lock().await;
        // Por pessoa (ADR 0071): quem entrou direto já gastou o uso na
        // portaria, e quem volta com o convite com que já entrou não gasta
        // outro — as duas coisas são a mesma linha de `convite_usos`.
        match crate::admissao::gastar(&mut guard, passe, &impressao, &nickname) {
            Ok(Ok(())) => {}
            Ok(Err(recusa)) => {
                return Err(Refusal {
                    reason: DisconnectReason::CredentialRejected,
                    detail: format!("admissão recusada ao gastar: {recusa:?}"),
                });
            }
            Err(error) => {
                return Err(Refusal {
                    reason: DisconnectReason::CredentialRejected,
                    detail: format!("could not spend the invite: {error}"),
                });
            }
        }
        // **O convite do dono** (ADR 0076, `seeled convite --dono`): gasto num
        // servidor sem dono declarado, declara dono quem o gastou. Antes do
        // `Session`, para as permissões que saem nele já serem as de dono.
        if let Some(token) = passe.token() {
            match crate::admissao::cumprir_convite_do_dono(&guard, token, &impressao) {
                Ok(true) => {
                    tracing::info!(%impressao, "o convite do dono foi gasto: este é o dono");
                    // As permissões do `Session` já são as de dono.
                    let permissions = Permissions::new(&guard);
                    account.permissions = permissions.permissions(account.id).unwrap_or_default();
                    let may = |p| permissions.may(account.id, p).unwrap_or(false);
                    account.may_speak = may(Permission::Speak);
                    account.may_write = may(Permission::WriteChannel);
                }
                Ok(false) => {}
                Err(erro) => tracing::warn!(%erro, "não deu para conferir o convite do dono"),
            }
        }
    }

    // **Quem foi expulso de um servidor cego e entrou de novo por um convite
    // válido** volta às chaves: é o que expulsar quer dizer (ADR 0076). Sem
    // convite, a expulsão gravada continua valendo, também depois de um
    // reinício. Como ele já é membro, o convite não foi gasto acima (ADR
    // 0071); mas o envelope dele com a chave chega igual, pela `Session`.
    let readmitida = server.cego.is_some() && convite_valido.is_some() && {
        let guard = server.persistence.lock().await;
        crate::cego::readmitir(server, &guard, account.id)
    };

    // Lido do PERSISTENCE, e não da [`ServerConfig`] que subiu o processo: renomear
    // com o servidor no ar é o caso normal — ADR 0032 —, e um nome que voltasse ao
    // do arranque no próximo reinício não seria um nome, seria uma sessão.
    // Ausência continua querendo dizer o padrão da configuração; ver
    // `persistence::aparencia`.
    //
    // Uma segunda tomada do mutex, e não um campo a mais na `Account`: são duas
    // perguntas sobre coisas diferentes — o que esta pessoa é, e o que este
    // servidor é — e o aperto de mão já toma este mutex mais de uma vez.
    let (
        nome_do_server,
        icone_do_server,
        banner_do_server,
        icone_animado_do_server,
        icones_das_pessoas,
        identidade_da_instancia,
        tema,
    ) = {
        let guard = server.persistence.lock().await;
        // **Qual servidor é este**, e não por onde se chegou a ele. Lida no
        // mesmo mutex que o nome, pela mesma razão: são perguntas sobre o
        // servidor, e o aperto de mão já o toma.
        //
        // Um banco que não responde não pode impedir alguém de entrar: a
        // identidade sai vazia e quem a recebe trata como «não sei», que é o
        // que ela de fato é. Recusar a sessão por isso seria trocar um dado a
        // menos por uma porta fechada.
        let identidade = crate::persistence::instancia::identidade(&guard).unwrap_or_else(|erro| {
            tracing::warn!(%erro, "não deu para ler a identidade deste servidor");
            String::new()
        });
        let nome =
            crate::persistence::aparencia::nome(&guard, &config.name).unwrap_or_else(|erro| {
                // Um banco que não responde não pode deixar o servidor sem nome na
                // tela de quem entra. O padrão da configuração é a resposta honesta.
                tracing::warn!(%erro, "não deu para ler o nome do servidor");
                config.name.clone()
            });
        let icone = crate::persistence::aparencia::icone(&guard).unwrap_or_default();
        // O banner (protocolo 18), na mesma tomada e com a mesma regra: um
        // banco que não responde deixa quem entra sem banner, e não de fora.
        let banner = crate::persistence::aparencia::banner(&guard).unwrap_or_default();
        // O ícone animado (protocolo 18), com a mesma regra.
        let icone_animado =
            crate::persistence::aparencia::icone_animado(&guard).unwrap_or_default();
        // As imagens de perfil, lidas de uma vez com o resto: uma consulta por
        // pessoa transformaria uma sala de vinte em vinte idas ao banco no
        // instante mais sensível da conexão. Uma leitura que falha não impede
        // ninguém de entrar — segue sem imagem, como segue sem ícone.
        let imagens = crate::persistence::icones_das_pessoas(&guard).unwrap_or_else(|erro| {
            tracing::warn!(%erro, "não deu para ler as imagens de perfil");
            Vec::new()
        });
        // O tema em vigor (rascunho da API 6, §9), na mesma tomada: é uma
        // pergunta sobre o servidor, como o nome e o ícone. Um banco que não
        // responde deixa quem entra sem tema, e não do lado de fora — uma
        // aparência nunca custa a conexão.
        let tema = crate::persistence::tema::em_vigor(&guard).unwrap_or_else(|erro| {
            tracing::warn!(%erro, "não deu para ler o tema do servidor");
            None
        });

        (
            nome,
            icone,
            banner,
            icone_animado,
            imagens,
            identidade,
            tema,
        )
    };

    let (fresh_ssrc, session_id) = registry.issue();

    // specs/02-protocolo.md: the server holds the slot for the same five minutes
    // as the client's internal battery. A person returning inside that window
    // gets their own seat and their own `ssrc` back, so to everybody else the
    // outage looks like an outage rather than a departure and an arrival.
    let reclaimed = {
        let mut slots = server.slots.lock().await;
        slots.reclaim_do_aparelho(
            account.id,
            &crate::server::nome_do_aparelho(&client),
            Instant::now(),
        )
    };
    let (ssrc, reclaimed_voice_room) = match reclaimed {
        Some((voice_room, ssrc)) => (ssrc, Some(voice_room)),
        None => (fresh_ssrc, None),
    };

    frame::write_em(
        send,
        version,
        &ServerMessage::Session {
            id: session_id,
            person: account.id,
            ssrc,
            server: nome_do_server,
            voice_rooms: account.voice_rooms,
            channels: account.channels,
            roles: account.roles,
            permissions: account.permissions,
        },
    )
    .await
    .map_err(|error| Refusal {
        reason: DisconnectReason::ProtocolViolation,
        detail: format!("could not send Session: {error}"),
    })?;

    // **Qual servidor é este**, num quadro próprio e logo depois do `Session`.
    //
    // Variante nova e não campo do `Session`, e a razão é a janela de
    // compatibilidade: o postcard não é autodescritivo, então um campo a mais
    // numa variante existente faria um par da versão anterior desalinhar o
    // quadro inteiro — e a janela, que promete N−1, teria de cair para zero.
    // Ver `control::ServerMessage::Instancia`.
    //
    // Mandada mesmo quando vazia: vazio quer dizer «este servidor não sabe
    // dizer», que é o que um banco sem resposta de fato deixou. Calar seria a
    // mesma ausência sem a diferença entre «não sabe» e «é antigo».
    let quadro_da_instancia = ServerMessage::Instancia {
        identidade: identidade_da_instancia,
    };
    if entende_a_mensagem(&quadro_da_instancia, version) {
        if let Err(error) = frame::write_em(send, version, &quadro_da_instancia).await {
            // Não derruba quem está entrando: a identidade é para separar
            // estado entre servidores, e uma sessão sem ela funciona — só não
            // distingue.
            tracing::warn!(%error, "não deu para anunciar a identidade deste servidor");
        }
    }

    // **O tema do servidor, sempre, logo depois do `Instancia`** (rascunho da
    // API 6, §9) — inclusive `None` quando não há tema. É este quadro que diz à
    // casca que o estado do tema é conhecido, e ela o aplica antes de desenhar
    // a sessão; calar quando não há tema deixaria «sem tema» e «ainda não sei»
    // iguais, e a casca teria de esperar por um quadro que não vem.
    //
    // Depois do `Instancia`, e não antes: a escolha de quem vê («o SEELE
    // desenha» para a aparência) é por servidor, e é a identidade que diz qual.
    //
    // Uma falha ao escrever é dita e não derruba a entrada, como a do
    // `Instancia`: a sessão funciona sem tema.
    //
    // Um tema guardado que não passa na conferência do protocolo vira `None`,
    // pela regra do ícone logo abaixo: quem tem o arquivo do banco tem um
    // `sqlite3`. Mas o quadro **sai**, porque é ele que a casca espera.
    let mut quadro_do_tema = ServerMessage::TemaMudou { tema };
    if let Err(erro) = quadro_do_tema.validate() {
        tracing::warn!(%erro, "o tema guardado não é um tema que o fio leva; seguindo sem ele");
        quadro_do_tema = ServerMessage::TemaMudou { tema: None };
    }
    if entende_a_mensagem(&quadro_do_tema, version) {
        if let Err(error) = frame::write_em(send, version, &quadro_do_tema).await {
            tracing::warn!(%error, "não deu para mandar o tema do servidor a quem entra");
        }
    }

    // Os hashes dos certificados curtos do `h3` (`HashesDoNavegador`) saíam
    // aqui até a 0.16. Na 0.17 não há curto: o navegador confere o
    // `a=fingerprint` do DTLS, que é o `fp=` do convite, e o quadro não sai
    // mais (compat-validation pode tirá-lo do vocabulário da linha 2).

    // **Os cargos, logo depois do `Session` e do tema** (ADR 0064,
    // item 2): as permissões efetivas desta pessoa e o quadro do servidor.
    let (suas, quadro) = {
        let db = server.persistence.lock().await;
        (
            crate::cargos::suas(&db, account.id),
            crate::cargos::quadro(&db),
        )
    };
    let mensagens_dos_cargos = [
        suas.map(ServerMessage::SuasPermissoes),
        quadro.map(ServerMessage::QuadroDeCargos),
    ];
    for mensagem in mensagens_dos_cargos {
        match mensagem {
            Ok(mensagem) if entende_a_mensagem(&mensagem, version) => {
                if let Err(error) = frame::write_em(send, version, &mensagem).await {
                    tracing::warn!(%error, "não deu para mandar os cargos a quem entra");
                }
            }
            Ok(_) => {}
            Err(erro) => {
                tracing::warn!(%erro, "cargos: não deu para ler o que mandar a quem entra")
            }
        }
    }

    // Logo depois do `Session`, e num quadro próprio: o `Session` já carrega os
    // salas de voz, as Linhas, os papéis e as permissões dentro dos 16 KiB do
    // `MAX_FRAME_LEN`, e uma imagem disputando esse orçamento faria um servidor
    // grande deixar de admitir alguém por causa de uma decoração — a terceira
    // razão do ADR 0032, aqui respeitada em vez de contornada.
    //
    // **Só quando há ícone**, e o silêncio quer dizer «não há». O `Session`
    // descreve o servidor do zero — é dele que sai o nome, a lista de salas de voz e a de
    // Linhas —, então quem reconecta a um servidor cuja imagem foi tirada enquanto
    // ele estava fora para de desenhar a antiga por ter sido reapresentado ao
    // servidor, e não por receber um `None`. O que isso compra é que um servidor sem
    // ícone, que é todo servidor que existe hoje, troca exatamente os quadros que
    // trocava antes desta mudança.
    //
    // Um ícone que não passa pela conferência do protocolo é **descartado** em
    // vez de derrubar o aperto de mão. Os bytes vêm do banco, e quem tem o
    // arquivo tem um `sqlite3`: uma linha escrita à mão não pode ser o motivo
    // de ninguém mais conseguir entrar. Uma decoração nunca custa a conexão.
    if icone_do_server.is_some() {
        let anuncio = ServerMessage::ServerIconChanged {
            icon: icone_do_server,
        };
        match anuncio.validate() {
            Ok(()) => frame::write_em(send, version, &anuncio)
                .await
                .map_err(|error| Refusal {
                    reason: DisconnectReason::ProtocolViolation,
                    detail: format!("could not send the server icon: {error}"),
                })?,
            Err(erro) => {
                tracing::warn!(%erro, "o ícone guardado não é um ícone; seguindo sem ele");
            }
        }
    }

    // O banner (protocolo 18), logo depois do ícone e pelas mesmas regras: só
    // quando há um, e um banner que não passa na conferência é descartado em
    // vez de derrubar o aperto de mão. E **só a quem negociou o 18**: um par 17
    // (a 2.0.1) não conhece a mensagem e entra exatamente como antes.
    if let Some(banner) = banner_do_server {
        let anuncio = ServerMessage::ServerBannerChanged {
            banner: Some(banner),
        };
        // Só a referência: quem quer os bytes os pede pelo fluxo de imagem.
        if entende_a_mensagem(&anuncio, version) {
            match anuncio.validate() {
                Ok(()) => frame::write_em(send, version, &anuncio)
                    .await
                    .map_err(|error| Refusal {
                        reason: DisconnectReason::ProtocolViolation,
                        detail: format!("could not send the server banner: {error}"),
                    })?,
                Err(erro) => {
                    tracing::warn!(%erro, "o banner guardado não é um banner; seguindo sem ele");
                }
            }
        }
    }

    // O ícone animado (protocolo 18), logo depois do banner e pelas mesmas
    // regras: só quando vale, e só a quem negociou o 18.
    if let Some(icone) = icone_animado_do_server {
        let anuncio = ServerMessage::ServerIconImageChanged { icone: Some(icone) };
        if entende_a_mensagem(&anuncio, version) {
            match anuncio.validate() {
                Ok(()) => frame::write_em(send, version, &anuncio)
                    .await
                    .map_err(|error| Refusal {
                        reason: DisconnectReason::ProtocolViolation,
                        detail: format!("could not send the animated server icon: {error}"),
                    })?,
                Err(erro) => {
                    tracing::warn!(%erro, "o ícone animado guardado não passa; seguindo sem ele");
                }
            }
        }
    }

    // **A escolha do dono sobre a aparência pública** (protocolo 20, ADR
    // 0080), logo depois das imagens: só a quem administra e negociou o 20,
    // para a tela de quem pode trocá-la mostrar o estado de agora. Um banco
    // que não responde deixa a tela sem a escolha, e não quem entra de fora.
    {
        let escolha = {
            let guard = server.persistence.lock().await;
            let administra = Permissions::new(&guard)
                .may(account.id, Permission::AdministerServer)
                .unwrap_or(false);
            administra
                .then(|| crate::persistence::aparencia::aparencia_publica(&guard).ok())
                .flatten()
        };
        if let Some(publica) = escolha {
            let mensagem = ServerMessage::AparenciaPublicaDefinida { publica };
            if entende_a_mensagem(&mensagem, version) {
                if let Err(error) = frame::write_em(send, version, &mensagem).await {
                    tracing::warn!(%error, "não deu para mandar a escolha da aparência pública");
                }
            }
        }
    }

    // As imagens de perfil de quem já existe, uma por quadro.
    //
    // **Um quadro por pessoa, e não um só com todas**, pela razão que o
    // `PersonIconChanged` escreve: 8 KiB cabem nos 16 KiB de `MAX_FRAME_LEN`, e
    // vinte imagens juntas não caberiam. O custo vira largura de banda em vez
    // de uma sessão que não abre por causa de uma decoração.
    //
    // **Só quem tem.** Quem não pôs imagem não gera quadro nenhum, então um
    // servidor onde ninguém pôs troca exatamente os quadros que trocava antes.
    //
    // E uma imagem que não passa na conferência é descartada em vez de derrubar
    // o aperto de mão — a mesma regra do ícone do servidor logo acima, e pela
    // mesma razão: quem tem o arquivo do banco tem um `sqlite3`, e uma linha
    // escrita à mão não pode impedir todo mundo de entrar.
    for (pessoa, imagem) in icones_das_pessoas {
        let anuncio = ServerMessage::PersonIconChanged {
            person: pessoa,
            icon: Some(imagem),
        };
        match anuncio.validate() {
            Ok(()) => frame::write_em(send, version, &anuncio)
                .await
                .map_err(|error| Refusal {
                    reason: DisconnectReason::ProtocolViolation,
                    detail: format!("could not send a person icon: {error}"),
                })?,
            Err(erro) => {
                tracing::warn!(%erro, %pessoa, "a imagem guardada não é uma imagem; seguindo sem ela");
            }
        }
    }

    // **O que o cliente disse que é, escrito no registro.** Ele atravessava o
    // fio e morria aqui num `let _ = client`: a primeira pergunta de qualquer
    // suporte — «qual versão está rodando?» — chegava ao servidor e era jogada
    // fora. É o defeito que este repositório chama de «o produto sabe e não
    // conta», na variante em que ele é **avisado** e não escuta.
    //
    // `info!` e não `debug!`, pela mesma razão que o som da tela: a pergunta é
    // feita depois do fato, por alguém lendo o arquivo.
    tracing::info!(
        pessoa = %account.id,
        sessao = %session_id,
        protocolo = version,
        cliente = %client,
        "entrou"
    );
    Ok(Session {
        person: account.id,
        id: session_id,
        ssrc,
        nickname: account.nickname,
        may_speak: account.may_speak,
        may_write: account.may_write,
        reclaimed_voice_room,
        // O que **o par** declarou, e não `PROTOCOL_VERSION`: o que se decide
        // com isto é o que ele consegue ler.
        protocol_version: version,
        conjunto_aceito,
        aviso_de_mods,
        pela_ponte,
        convite: if readmitida {
            convite_valido
        } else {
            passe
                .as_ref()
                .and_then(|passe| passe.token().map(str::to_owned))
        },
        aparelho: crate::server::nome_do_aparelho(&client),
    })
}

/// Anuncia o que este servidor exige e espera a resposta.
///
/// Devolve a identidade do conjunto que esta conexão aceitou — a do conjunto
/// vazio quando o servidor não exige MOD nenhum, pela razão que
/// [`Session::conjunto_aceito`] escreve.
///
/// # O que ele recusa, e em que ordem
///
/// 1. **Um servidor que não consegue se descrever.** Uma linha habilitada com
///    hash que não é hash, ou MODs demais para um quadro: ninguém entra, e o
///    log nomeia a linha. Ver [`crate::mods::anuncio`].
/// 2. **Um par que não alcança a versão do anúncio.** Ele não teria como ser
///    informado nem como responder, e mandar-lhe o quadro mataria o fluxo de
///    controle dele sem uma palavra — o defeito que já apareceu como «tela
///    preta, sem mensagem nenhuma». Recusa com `Incompatible`, que é
///    exatamente o que aconteceu.
/// 3. **Quem diz não**, e **quem diz sim para outro conjunto** — um aceite
///    guardado de antes de o servidor trocar de MOD.
///
/// # E o que ele **não** recusa enquanto o anúncio não sai
///
/// Os três itens acima pressupõem que exista alguém capaz de aceitar. Enquanto
/// a versão global do protocolo não alcança a do anúncio não existe, e aí os
/// três viram uma recusa de cem por cento sem nada em troca — ver
/// [`crate::mods::anuncio::o_anuncio_alcanca_alguem`], que é onde essa decisão
/// mora e está escrita por extenso. Nesse estado esta função admite como o
/// servidor admitia antes daquela entrega e avisa quem hospeda pelo log.
///
/// **Com o limiar padrão isso deixou de ser o caso em 14/09/2026**, quando
/// `PROTOCOL_VERSION` subiu para 5 na integração conjunta com a malha e alcançou
/// [`seele_proto::mods::VERSAO_DO_ANUNCIO`]: os três itens acima passaram a
/// valer no fio. O ramo dormente continua aqui porque um servidor pode declarar
/// um limiar mais alto por [`crate::ServerConfig::versao_do_anuncio`], e porque
/// a próxima variante que nascer adiantada cai nele de novo.
///
/// # Errors
///
/// [`Refusal`] com o motivo enumerado, já traduzido para o que o par consegue
/// decodificar.
async fn exigir_aceite_dos_mods(
    send: &mut crate::transporte::Envio,
    recv: &mut crate::transporte::Recebe,
    server: &Server,
    versao: u8,
) -> std::result::Result<String, Refusal> {
    let limiar = server.versao_do_anuncio;
    let exigido = {
        let guard = server.persistence.lock().await;
        crate::mods::anuncio::conjunto_exigido(&guard)
    };

    // **O portão dormente**, e ele vem antes de tudo o que recusa.
    //
    // Nenhuma conexão pode negociar acima de `PROTOCOL_VERSION`, então com o
    // limiar acima dela não existe par capaz de ler o anúncio nem de responder.
    // Recusar aqui não protegeria ninguém: trancaria a sala inteira — inclusive
    // por uma linha de banco com hash vazio, que é o caso que o plano do núcleo
    // local mandou escrever à mão. Ver `o_anuncio_alcanca_alguem`.
    if !crate::mods::anuncio::o_anuncio_alcanca_alguem(limiar) {
        return Ok(match exigido {
            Ok(conjunto) if conjunto.vazio() => conjunto.identidade,
            Ok(conjunto) => {
                tracing::warn!(
                    quantos = conjunto.mods.len(),
                    conjunto = %conjunto.identidade,
                    limiar,
                    global = seele_proto::version::PROTOCOL_VERSION,
                    "este servidor exige MODs e ainda não tem como anunciá-los: a versão \
                     do protocolo não alcança a do anúncio, e quem entra entra sem ler a \
                     lista. A exigência passa a valer quando as versões se juntarem"
                );
                conjunto.identidade
            }
            Err(motivo) => {
                // Quem hospeda precisa consertar a linha de qualquer forma — o
                // anúncio vai sair um dia. O que não pode é isto trancar hoje
                // um servidor que funcionava.
                tracing::error!(
                    %motivo,
                    "este servidor exige MODs que ele não consegue anunciar; hoje ninguém \
                     é barrado por isso, porque o anúncio ainda não sai, e no dia em que \
                     ele sair ninguém entra enquanto a linha não for consertada"
                );
                seele_proto::mods::hex(&seele_proto::mods::identidade_do_conjunto(&mut []))
            }
        });
    }

    let exigido = match exigido {
        Ok(exigido) => exigido,
        Err(motivo) => {
            // O log de quem hospeda, porque é ele quem conserta. A pessoa do
            // outro lado lê um motivo enumerado e nada mais — nenhuma string
            // livre atravessa (`specs/02-protocolo.md`).
            tracing::error!(
                %motivo,
                "este servidor exige MODs que ele não consegue anunciar; ninguém entra \
                 enquanto isso não for consertado"
            );
            return Err(recusa_de_mod(
                versao,
                limiar,
                DisconnectReason::ModsIndisponiveis,
                format!("anúncio de MODs: {motivo}"),
            ));
        }
    };

    // O caso normal, e é o que preserva o comportamento de antes desta mudança:
    // sem MOD habilitado não sai quadro nenhum e não se espera resposta
    // nenhuma. Um servidor de hoje troca exatamente os quadros que trocava.
    if exigido.vazio() {
        return Ok(exigido.identidade);
    }

    let anuncio = exigido.anuncio();
    if versao < limiar {
        return Err(Refusal {
            reason: DisconnectReason::Incompatible,
            detail: format!(
                "o servidor exige {} MOD(s) e o par fala a v{versao}, abaixo da v{limiar} \
                 do anúncio",
                exigido.mods.len(),
            ),
        });
    }

    // **As plataformas vão antes, e só para quem as lê.** Um par 11 que recebesse
    // `PlataformasDosMods` leria uma variante que não conhece e perderia o fluxo;
    // ele recebe o anúncio de sempre, e a casca dele baixa o que o servidor exige
    // sem saber onde cada MOD roda. A versão vem do mesmo `vocabulario::desde`
    // que guarda todo envio, e não de um número escrito aqui.
    let plataformas = exigido.plataformas();
    if versao >= seele_proto::vocabulario::desde(&plataformas) {
        frame::write_em(send, versao, &plataformas)
            .await
            .map_err(|error| Refusal {
                reason: DisconnectReason::ProtocolViolation,
                detail: format!("could not send PlataformasDosMods: {error}"),
            })?;
    }
    frame::write_em(send, versao, &anuncio)
        .await
        .map_err(|error| Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: format!("could not send ModsExigidos: {error}"),
        })?;

    let resposta = frame::read::<ClientMessage>(recv)
        .await
        .map_err(|error| Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: format!("could not read the answer to ModsExigidos: {error}"),
        })?;

    match resposta {
        ClientMessage::AceitarMods { conjunto } if conjunto == exigido.identidade => {
            tracing::info!(
                conjunto = %exigido.identidade,
                quantos = exigido.mods.len(),
                "o conjunto de MODs deste servidor foi aceito"
            );
            Ok(exigido.identidade)
        }
        // **Um sim dado a outra lista não é um sim a esta.** É o caso de quem
        // guardou o aceite de ontem e o servidor trocou de MOD desde então —
        // ADR 0045, «um servidor que troca de MOD pergunta de novo».
        ClientMessage::AceitarMods { conjunto } => Err(recusa_de_mod(
            versao,
            limiar,
            DisconnectReason::ModsRecusados,
            format!(
                "aceite para o conjunto {conjunto}, e este servidor exige {}",
                exigido.identidade
            ),
        )),
        ClientMessage::RecusarMods => Err(recusa_de_mod(
            versao,
            limiar,
            DisconnectReason::ModsRecusados,
            format!("recusou o conjunto {}", exigido.identidade),
        )),
        outra => Err(Refusal {
            reason: DisconnectReason::ProtocolViolation,
            detail: format!("esperava aceite ou recusa dos MODs, veio {outra:?}"),
        }),
    }
}

/// Traduz um motivo de MOD para o que o par consegue decodificar.
///
/// **Um motivo que o par não decodifica não é um motivo: é um fluxo de controle
/// morto.** O postcard indexa variante por posição, e um par que recebesse uma
/// razão que não conhece não leria «recusado»: leria um erro de quadro, e a
/// pessoa veria a conexão morrer sem uma palavra. Em que número cada razão
/// nasceu é a tabela `seele_proto::vocabulario::desde_a_razao`.
///
/// Para quem está abaixo da versão do anúncio (`limiar`, o portão dormente dos
/// testes), ou abaixo do número da razão, o motivo verdadeiro é
/// `Incompatible`, e não é um consolo: a build dele não tem como ser informada
/// do que este servidor exige, que é literalmente incompatibilidade. O ordinal
/// dele é congelado (ADR 0058), e toda build o lê.
fn recusa_de_mod(versao: u8, limiar: u8, reason: DisconnectReason, detail: String) -> Refusal {
    let reason = if versao >= limiar && versao >= seele_proto::vocabulario::desde_a_razao(&reason) {
        reason
    } else {
        DisconnectReason::Incompatible
    };
    Refusal { reason, detail }
}

/// What the handshake learned from PERMISSIONS and PERSISTENCE.
struct Account {
    id: PersonId,
    nickname: String,
    may_speak: bool,
    may_write: bool,
    voice_rooms: Vec<VoiceRoomInfo>,
    channels: Vec<ChannelInfo>,
    roles: Vec<Role>,
    permissions: Vec<Permission>,
}

/// Reads the voice room and Channel tree, and the roles, out of PERSISTENCE.
fn read_server(
    persistence: &Persistence,
) -> Result<(Vec<VoiceRoomInfo>, Vec<ChannelInfo>, Vec<Role>)> {
    let connection = persistence.connection();

    // The same reader the creating verbs use, so the tree the handshake sends
    // and the tree a new room lands in cannot drift apart.
    let channels = Channels::new(persistence);
    let voice_rooms = channels.voice_rooms()?;
    let channels = channels.channels()?;

    let mut role_statement = connection.prepare("SELECT id, name, permissions FROM roles")?;
    let roles = role_statement
        .query_map([], |row| {
            let permissions: String = row.get(2)?;
            Ok(Role {
                id: RoleId(row.get::<_, i64>(0)? as u32),
                name: row.get(1)?,
                permissions: permissions::permissions_from_json(&permissions),
            })
        })?
        .filter_map(Result::ok)
        .collect();

    Ok((voice_rooms, channels, roles))
}

/// The session loop.
#[allow(clippy::too_many_lines, reason = "one select over every event source")]
#[allow(
    clippy::too_many_arguments,
    reason = "a ligação da sala é o oitavo: conferida de novo quando a sessão assina o barramento"
)]
async fn run_session(
    connection: crate::transporte::Conexao,
    mut send: crate::transporte::Envio,
    recv: crate::transporte::Recebe,
    session: &Session,
    server: &Arc<Server>,
    voice_rooms: &Arc<crate::voice_room::VoiceRooms>,
    registry: &Registry,
    ligacao: Option<(crate::campainha::Chave, u64)>,
) -> Result<()> {
    // Uma tarefa é dona do fluxo de leitura e entrega quadros inteiros por um
    // canal.
    //
    // Ler direto dentro do `select!` abaixo era um defeito, e um caro. `read`
    // faz dois `read_exact` — o tamanho e o corpo — e o `select!` cancela o que
    // perde a corrida. Cancelado entre eles, o que já
    // foi consumido some, e o `read` seguinte lê os bytes do **corpo** como
    // tamanho: o fluxo fica deslocado para sempre. Depois disso o cliente segue conectado,
    // manda mensagens, e o servidor não entende mais nenhuma.
    //
    // Aqui havia cinco ramos, um deles um `interval` de um segundo — uma
    // oportunidade de cancelar por segundo, em toda sessão, para sempre. Foi o
    // que derrubou `acceptance_m5` no runner do Linux, onde tamanho e corpo
    // caem em pacotes separados com mais frequência.
    // `crates/seele-core/src/frame.rs` tem o teste que prova o mecanismo.
    //
    // O canal é **limitado**: o par não é confiável, e um canal sem limite
    // deixaria um cliente que fala mais rápido do que a sessão processa crescer
    // sem teto na memória do servidor. Cheio, a tarefa leitora para de ler, e a
    // contrapressão volta pelo QUIC — que é onde ela deve aparecer.
    // O apelido que vale **agora**, e não o do aperto de mão.
    //
    // `session` é imutável aqui, e desde o `SetNickname` da 0.9.0 o nome pode
    // mudar no meio da sessão. Toda mensagem publicada guarda o apelido de quem
    // a escreveu no instante em que foi escrita — é isso que faz o histórico
    // continuar dizendo o nome antigo, que é o que quem desenha decidiu —, e
    // ler `session.nickname` aqui faria tudo que viesse depois da troca sair
    // com o nome de antes dela.
    let mut apelido_de_agora = session.nickname.clone();

    // Clonado para fora da `&Session` porque esperar por ele pede `&mut`, e a
    // sessão é emprestada. Um `watch::Receiver` clonado guarda a própria marca
    // de «já vi esta versão», e a desta cópia é a do aperto de mão — que é
    // exatamente a que interessa.
    let mut aviso_de_mods = session.aviso_de_mods.clone();

    // A mesma identidade que `handle_connection` já calcula antes de chamar
    // esta função (`id_da_conexao`, ali). Recalculada aqui porque
    // `EmprestarSubida`/`ParFalhou` são tratados dentro deste laço, e
    // `stable_id` devolve o mesmo número para o mesmo `Connection` em
    // qualquer ponto da vida dele — não é um novo identificador, é o mesmo
    // lido de novo. `crate::pares::Pares::declarou`/`saiu` precisam dele para
    // não confundir duas conexões da mesma pessoa numa corrida de candidatos
    // (fix round 3 da Task 8).
    let id_da_conexao = connection.stable_id() as u64;

    // Cada mensagem vai com o ordinal dela em `ClientMessage`: é como uma recusa
    // diz **qual** pedido não deu (`AlertReason::PedidoRecusado`).
    let (para_dentro, mut entrada) = mpsc::channel::<(u32, ClientMessage)>(ENTRADA_DEPTH);
    let pessoa = session.person;
    let contagem = Arc::clone(&server.desconhecidas);
    let leitora = tokio::spawn(async move {
        let mut recv = recv;
        // As mensagens de um vocabulário mais novo que este par mandou. A
        // primeira vai ao registro; as outras só à contagem, para um par
        // defeituoso não encher o `seele.log`.
        let mut desconhecidas = seele_proto::control::Desconhecidas::default();
        loop {
            match frame::ler_da_lista::<ClientMessage>(&mut recv).await {
                Ok((pedido, Lido::Mensagem(mensagem))) => {
                    if para_dentro.send((pedido, mensagem)).await.is_err() {
                        break;
                    }
                }
                // **Pulada, contada, e a sessão segue** (adendo de 08/10/2026,
                // §6). Até a 0.15 isto era `NaoEntendi` e a sessão morria: o
                // quadro tem comprimento próprio, e pular não desalinha o
                // próximo. Rede de segurança, e não licença — quem manda
                // continua não mandando o que o par não entende (ADR 0058).
                Ok((_, Lido::Desconhecida { ordinal })) => {
                    let primeira = desconhecidas.contar();
                    contagem.registrar(primeira);
                    if primeira {
                        tracing::warn!(
                            person = %pessoa,
                            ordinal,
                            "mensagem de controle desconhecida, pulada: o par fala um \
                             vocabulário mais novo que este servidor"
                        );
                    }
                }
                // **Fechar é rotina; não entender é notícia.** Os dois vinham
                // pelo mesmo caminho e saíam pela mesma linha de `debug!`, com
                // a frase do primeiro — então uma incompatibilidade de
                // protocolo era registrada como alguém desligando, num nível
                // que ninguém lê.
                //
                // O relato que trouxe isto: «quem assiste com uma versão mais
                // velha vê tela preta, sem mensagem nenhuma, e a sessão morre
                // em ~3 segundos sem dizer por quê».
                Err(fim) if fim.e_incompatibilidade() => {
                    tracing::warn!(
                        erro = %fim.erro(),
                        "um par mandou um quadro de controle que este servidor não entende; \
                         quase sempre é uma versão diferente dos dois lados"
                    );
                    break;
                }
                Err(fim) => {
                    tracing::debug!(erro = %fim.erro(), "o fluxo de controle do cliente terminou");
                    break;
                }
            }
        }
        // O total, quando a primeira linha não disse tudo.
        if desconhecidas.total() > 1 {
            tracing::warn!(
                person = %pessoa,
                total = desconhecidas.total(),
                "mensagens de controle desconhecidas puladas nesta sessão"
            );
        }
    });
    // Abortada ao sair por qualquer caminho, inclusive por `?`.
    let _leitora = AbortaAoSair(leitora);

    // Um vigia por conexão. Estado local da sessão, sem mapa nem tranca: nada
    // fora desta conexão precisa saber quantos quadros ela gastou.
    let mut vigia = Vigia::novo(Instant::now());

    // O controle fica acima de toda transferência, escrito e não implícito.
    // Ordena só os nossos fluxos dentro **desta** conexão: duas pessoas subindo
    // de conexões diferentes não se ordenam entre si, e o ADR 0027 põe isso na
    // lista do que fica sem saída.
    let _ = send.set_priority(crate::transfer::CONTROL_PRIORITY);

    // Por onde uma tarefa de transferência devolve a razão de uma recusa ao
    // fluxo de controle. `specs/02-protocolo.md` quer toda razão enumerada, e é
    // no controle que as razões moram; uma transferência não pode escrever
    // neste fluxo por conta própria porque ele é de quem está no `select!`.
    //
    // `recv` num canal é cancel-safe, que é a propriedade que todo ramo deste
    // `select!` precisa ter — ver o comentário da tarefa leitora acima.
    let (avisos_tx, mut avisos_rx) = mpsc::channel::<ServerMessage>(AVISOS_DEPTH);

    // Por onde esta conexão é convidada a assistir uma transmissão de tela, e a
    // tarefa que escreve essas transmissões no fluxo dela. Fora do `select!`
    // pelo mesmo motivo da tarefa acima e por um a mais: o `write_all` de um
    // espectador lento é onde a contrapressão dele tem de aparecer, e ela não
    // pode aparecer no laço que lê o controle de todo mundo.
    let (tela_tx, tela_rx) =
        mpsc::channel::<crate::tela::AberturaDeTela>(crate::tela::ABERTURAS_DEPTH);
    // **O vídeo por RTP (ADR 0067).** A mídia da conexão só é ligada quando o
    // par diz que ligou a dele (`MidiaLigada`): o número do protocolo não
    // basta, porque a página do navegador fala o mesmo número e não tem
    // mídia. Daí em diante a tela desta sessão sobe e desce por RTP em vez de
    // pelo canal `u`.
    let mut midia_rtp: Option<crate::midia::MidiaDaSessao> = None;
    // Guardada até a sessão acabar: largar o guarda abortaria a tarefa.
    let mut tarefas_da_midia: Vec<AbortaAoSair> = Vec::new();
    // A geração da transmissão desta conexão que está na sala agora (do
    // canal `u`, da mídia RTP ou da nuvem), e como mandá-la parar: a próxima
    // só abre depois de a anterior fechar (ver [`GeracaoDaTela`]).
    let geracao_da_tela = VezDaTela::default();
    // Por onde a tarefa que escreve as transmissões fica sabendo que a saída
    // passou a ser a mídia. Lido a cada transmissão que começa.
    let saida_por_midia = Arc::new(std::sync::OnceLock::new());
    let _telas = AbortaAoSair(tokio::spawn(crate::tela::bombear(
        connection.clone(),
        tela_rx,
        Arc::clone(&saida_por_midia),
    )));

    // Uma tarefa que aceita os fluxos unidirecionais que chegam. São dois
    // tipos: alguém mandando um arquivo e alguém compartilhando a tela. Ela
    // vive fora do `select!` de propósito — receber vinte megabytes ali dentro
    // seria exatamente o bloqueio de cabeça de fila que o fluxo próprio existe
    // para evitar.
    //
    // Aceita **sempre**, inclusive num servidor que não guarda arquivo nenhum.
    // Não aceitar deixaria o fluxo pendurado até o tempo ocioso do QUIC
    // recolher a conexão, com a barra do outro lado parada em zero e nada
    // sendo dito: exatamente a forma de falhar que este projeto recusa em toda
    // outra porta. Sem diretório, a resposta é `Unavailable` — uma frase.
    //
    // Guardada fora do `let` seguinte pelo motivo de sempre: o `AbortaAoSair`
    // cairia no fim de um bloco e mataria a tarefa no instante seguinte ao de
    // a criar.
    let recebedora = {
        let anexos = server.anexos.clone();
        let entrada = Arc::clone(server);
        let avisos = avisos_tx.clone();
        let conexao = connection.clone();
        let pessoa = session.person;
        let sessao = session.id;
        let apelido = session.nickname.clone();
        let salas = Arc::clone(voice_rooms);
        let vez = Arc::clone(&geracao_da_tela);
        tokio::spawn(async move {
            while let Ok(mut fluxo) = conexao.accept_uni().await {
                let anexos = anexos.clone();
                let contexto = Arc::clone(&entrada);
                let avisos = avisos.clone();
                let apelido = apelido.clone();
                let salas = Arc::clone(&salas);
                // Qual dos dois usos de fluxo unidirecional é este, dito pelo
                // fio em vez de deduzido dele. Era aritmética sobre o primeiro
                // byte do cabeçalho — zero é anexo porque um quadro de controle
                // cabe em 16 KiB, não-zero é tela porque a versão nasceu em 1 —
                // e as duas premissas eram emprestadas de outra seção (§5.2).
                // No dia em que uma delas mudasse, o sintoma seria um fluxo
                // lido como o tipo errado, que é o pior erro de protocolo que
                // existe.
                let mut marca = [0_u8; 1];
                if fluxo.read_exact(&mut marca).await.is_err() {
                    continue;
                }
                let tipo = seele_proto::stream::StreamType::decode(
                    marca.first().copied().unwrap_or_default(),
                );
                match tipo {
                    Ok(seele_proto::stream::StreamType::Screen) => {
                        // Uma tarefa por transmissão, como abaixo: quem
                        // compartilha não pode fazer fila com quem manda
                        // arquivo.
                        let vez = Arc::clone(&vez);
                        tokio::spawn(async move {
                            if let Err(erro) = receber_tela(
                                &contexto, &salas, pessoa, sessao, &avisos, &vez, &mut fluxo,
                            )
                            .await
                            {
                                tracing::debug!(%pessoa, %erro, "o fluxo de tela terminou");
                            }
                        });
                        continue;
                    }
                    // **Volume de MOD — ADR 0048.** Uma tarefa por fluxo,
                    // como a tela e como o anexo: quem manda uma imagem de
                    // 10 MiB não pode fazer fila com quem manda um arquivo.
                    Ok(seele_proto::stream::StreamType::ModVolume) => {
                        let avisos = avisos.clone();
                        tokio::spawn(async move {
                            match crate::mods::volume::receber(
                                &contexto.esperas,
                                contexto.mods_dir.as_ref(),
                                pessoa,
                                &mut fluxo,
                            )
                            .await
                            {
                                Ok(chegou) => {
                                    tracing::info!(
                                        mod_id = %chegou.mod_id,
                                        bytes = chegou.bytes,
                                        tipo = chegou.tipo,
                                        "volume de MOD recebido"
                                    );
                                }
                                Err((token, motivo)) => {
                                    tracing::info!(%pessoa, ?motivo, "volume de MOD recusado");
                                    let _ = avisos
                                        .send(ServerMessage::VolumeRecusado { token, motivo })
                                        .await;
                                }
                            }
                        });
                        continue;
                    }
                    Ok(seele_proto::stream::StreamType::Attachment) => {}
                    // Inclusive o zero, que é o valor que a leitura antiga
                    // produzia: recusá-lo faz um par velho falhar alto em vez
                    // de despejar um cabeçalho de anexo onde se espera um de
                    // tela. Parar o fluxo e não ignorá-lo, para que o outro
                    // lado descubra agora.
                    Err(_) => {
                        let _ = fluxo.stop(crate::tela::CODIGO_DE_CORTE);
                        tracing::debug!(%pessoa, "um fluxo unidirecional chegou sem tipo conhecido");
                        continue;
                    }
                }
                // Uma tarefa por transferência: duas pessoas mandando ao mesmo
                // tempo não se enfileiram uma atrás da outra.
                tokio::spawn(async move {
                    let Some(anexos) = anexos else {
                        // O cabeçalho é lido só para saber a quem responder: a
                        // chave de idempotência é o único nome que as duas
                        // pontas compartilham antes de o servidor ter atribuído
                        // coisa alguma. Os bytes não são lidos.
                        match crate::transfer::quem_perguntou(&mut fluxo).await {
                            Ok(client_message_id) => {
                                let _ = avisos
                                    .send(ServerMessage::AttachmentRefused {
                                        client_message_id,
                                        reason: AttachmentRefusal::Unavailable,
                                    })
                                    .await;
                            }
                            Err(erro) => {
                                tracing::debug!(%erro, "uma transferência chegou sem cabeçalho");
                            }
                        }
                        return;
                    };
                    match crate::transfer::receive(&anexos, &contexto, pessoa, &apelido, &mut fluxo)
                        .await
                    {
                        Ok(crate::transfer::Outcome::Published(_)) => {}
                        Ok(crate::transfer::Outcome::Refused {
                            client_message_id,
                            reason,
                        }) => {
                            let _ = avisos
                                .send(ServerMessage::AttachmentRefused {
                                    client_message_id,
                                    reason,
                                })
                                .await;
                        }
                        Err(erro) => {
                            // Sem `client_message_id` não há a quem responder:
                            // o cabeçalho é justamente o que não foi lido. Uma
                            // transferência que cai antes do cabeçalho é uma
                            // transferência que o cliente sabe que caiu.
                            tracing::debug!(%erro, "uma transferência terminou sem cabeçalho");
                        }
                    }
                });
            }
        })
    };
    let _recebedora = AbortaAoSair(recebedora);
    let _imagens = {
        let contexto = Arc::clone(server);
        let conexao = connection.clone();
        let pessoa = session.person;
        // As respostas saem no número negociado, como todo fluxo desta sessão.
        let versao = session.protocol_version;
        AbortaAoSair(tokio::spawn(async move {
            let vagas = Arc::new(tokio::sync::Semaphore::new(4));
            while let Ok((mut envio, mut entrada)) = conexao.accept_bi().await {
                // A lista de pessoas pode pedir dezenas de fotos de uma vez.
                // QUIC contém a fila; aguardamos vaga em vez de recusar a quinta.
                let Ok(vaga) = Arc::clone(&vagas).acquire_owned().await else {
                    break;
                };
                let contexto = Arc::clone(&contexto);
                tokio::spawn(async move {
                    let _vaga = vaga;
                    let _ = envio.set_priority(-10);
                    match tokio::time::timeout(
                        Duration::from_secs(60),
                        crate::mods::volume::atender_imagem(
                            &contexto,
                            pessoa,
                            versao,
                            &mut envio,
                            &mut entrada,
                        ),
                    )
                    .await
                    {
                        Ok(Ok(())) => {}
                        Ok(Err(erro)) => {
                            tracing::warn!(%pessoa, %erro, "fluxo da imagem de MOD interrompido")
                        }
                        Err(erro) => {
                            tracing::warn!(%pessoa, %erro, "prazo da imagem de MOD esgotado")
                        }
                    }
                });
            }
        }))
    };

    // **Os canais de túnel que esta pessoa abre neste servidor** (`t` e `j`),
    // para o repasse pela estrela. Uma fila própria no enlace, nunca a dos `b`
    // das imagens acima. Todo canal é entregue a `tuneis::repassar`, que o corta
    // se quem abriu não tem concessão; num par 11 nenhum canal chega, e se
    // chegar não tem concessão.
    let _tuneis = {
        let contexto = Arc::clone(server);
        let conexao = connection.clone();
        let pessoa = session.person;
        AbortaAoSair(tokio::spawn(async move {
            // Um `JoinSet` e não `spawn` solto: largado com a tarefa, cancela os
            // repasses desta conexão junto com ela.
            let mut repasses = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    canal = conexao.aceitar_tunel() => {
                        let Ok(canal) = canal else { break };
                        let contexto = Arc::clone(&contexto);
                        repasses.spawn(async move {
                            if let Err(cortado) =
                                crate::tuneis::repassar(&contexto, pessoa, canal).await
                            {
                                // O motivo enumerado chega a quem abriu o canal.
                                if let Some(aviso) = cortado.aviso(pessoa) {
                                    let _ = contexto.events.send(aviso);
                                }
                            }
                        });
                    }
                    Some(_) = repasses.join_next(), if !repasses.is_empty() => {}
                }
            }
        }))
    };

    let (outbound_tx, mut outbound_rx) = mpsc::channel::<Vec<u8>>(OUTBOUND_DEPTH);
    let (mut events, na_ligacao) = assinar_o_barramento(server, ligacao);
    if !na_ligacao {
        tracing::info!(
            person = %session.person,
            "sala: a ligação acabou durante a admissão; a sessão não entra na seguinte"
        );
        let _ = frame::write_em(
            &mut send,
            session.protocol_version,
            &ServerMessage::Disconnecting {
                reason: DisconnectReason::ChamadaEncerrada,
            },
        )
        .await;
        let _ = send.finish();
        despedir(&connection, &mut send, b"shutting down").await;
        return Ok(());
    }
    // Quem negociou o 12 pode ser chamado a rodar uma máquina: o livro sabe a
    // quem um `PedidoDeMaquina` chega, e a metade de servidor que pede a quem
    // não está aqui ouve `nao-esta-aqui` em vez de esperar. **Depois** do
    // `subscribe`: antes, um pedido que saísse no meio acharia a pessoa no livro
    // e nenhuma assinatura para levá-lo. Sai em `maquinas::saiu`, no fim da
    // sessão.
    if session.protocol_version
        >= seele_proto::vocabulario::desde(&ServerMessage::MaquinaDispensada {
            mod_id: String::new(),
            servidor: String::new(),
            motivo: seele_proto::maquina::MotivoDaDispensa::SemAceite,
        })
    {
        crate::maquinas::chegou(server, session.person, connection.stable_id() as u64);
    }
    // Toda escrita ao par daqui em diante passa pela vigia do atraso: ver
    // [`escrever_vigiando`]. As despedidas (`let _ = frame::write_em(...)`
    // com `Disconnecting`) ficam de fora, porque já são o fim.
    macro_rules! escrever {
        ($mensagem:expr $(,)?) => {
            async {
                let mensagem = $mensagem;
                escrever_vigiando(
                    &mut send,
                    session.protocol_version,
                    &events,
                    &connection,
                    server,
                    session.person,
                    mensagem,
                )
                .await?;
                if session.protocol_version >= 11 {
                    let ids = match mensagem {
                        ServerMessage::PersonPresent { profile, .. }
                        | ServerMessage::PersonJoined { profile, .. } => vec![profile.id],
                        ServerMessage::PersonRenamed { person, .. } => vec![*person],
                        ServerMessage::MessageReceived { author, .. } => vec![*author],
                        ServerMessage::MembroNovo { membro } => vec![membro.id],
                        ServerMessage::Membros { membros, .. } => {
                            membros.iter().map(|m| m.id).collect()
                        }
                        // O apelido gravado de um banido é o alias com a
                        // marca (`ana#K7Q2`), como o de um membro: a
                        // identidade apresentada vem atrás, para a lista
                        // mostrar o nome que a tela mostra em todo lugar.
                        ServerMessage::Banidos { banidos, .. } => {
                            banidos.iter().map(|b| b.person).collect()
                        }
                        _ => Vec::new(),
                    };
                    for id in ids {
                        let detalhe = {
                            let guard = server.persistence.lock().await;
                            Permissions::new(&guard).identidade_apresentada(id)?
                        };
                        escrever_vigiando(
                            &mut send,
                            session.protocol_version,
                            &events,
                            &connection,
                            server,
                            session.person,
                            &detalhe,
                        )
                        .await?;
                    }
                }
                Ok::<(), anyhow::Error>(())
            }
        };
    }
    // **O servidor cego, logo depois da `Session`** (ADR 0076): o estado, as
    // chaves desta pessoa, o envelope do convite que ela gastou, e o que lhe
    // cabe pedir. Depois do `subscribe`, pela regra das presenças abaixo: uma
    // chave entregue entre a leitura e a assinatura chega como `CegoChaves`
    // em vez de se perder. Num servidor em claro, nada.
    let mut com_a_chave_do_convite = false;
    if server.cego.is_some() {
        let entrada =
            crate::cego::na_entrada(server, session.person, session.convite.as_deref()).await;
        com_a_chave_do_convite = entrada.com_a_chave_do_convite;
        for quadro in &entrada.quadros {
            // A lista (o 17) não vai a um par 16, que continua entrando.
            if entende_a_mensagem(quadro, session.protocol_version) {
                escrever!(quadro).await?;
            }
        }
    }
    // O Hello contém a base escolhida; o próprio cliente também precisa
    // conhecer o alias canônico usado pela mídia, inclusive no protocolo 10.
    escrever!(&ServerMessage::PersonRenamed {
        person: session.person,
        nickname: session.nickname.clone(),
    })
    .await?;
    let mut channels: Vec<ChannelId> = Vec::new();
    // As chaves desta conexão que o escritor ainda não anunciou. Ver
    // [`TETO_NO_AR`].
    let mut no_ar: std::collections::HashSet<ClientMessageId> = std::collections::HashSet::new();
    let mut current_voice_room: Option<VoiceRoomId> = None;
    // **Quais telas esta pessoa pediu para assistir e ainda não desistiu.**
    //
    // Por sessão, e aqui, porque é aqui que as três mensagens que decidem
    // isso chegam: `WatchScreen` põe, `UnwatchScreen` tira, `ParFalhou`
    // pergunta. Nenhuma outra estrutura do servidor responde a essa pergunta.
    // A sala de voz guarda **quem tem cano**, e o cano de quem é servido por
    // um par é desligado no `WatchScreen` (ver aquele braço), então lá «não
    // tem cano» quer dizer as duas coisas ao mesmo tempo — «foi para o par» e
    // «parou de assistir». E `crate::pares` guarda a **nomeação**, que é
    // apagada exatamente pelos eventos que provocam o relato: o par cair
    // apaga a nomeação dele (`Pares::saiu`), e então ela não pode ser a prova
    // de que quem relata ainda queria a tela.
    //
    // Não é limpo ao trocar de sala de propósito: uma tela de outra sala não
    // existe na sala nova, e `VoiceRoom::assistir` já recusa o que não é dela.
    let mut telas_pedidas: std::collections::HashSet<ScreenId> = std::collections::HashSet::new();

    // A origem contra a qual o plano de mídia carimba o último datagrama.
    let inicio = Instant::now();
    // A nuvem de quem hospeda (ADR 0075): esta conexão se apresenta ao ator,
    // que escreve a ela pelo barramento de avisos, e sai dele quando a sessão
    // acaba, por onde for que acabe (o `Drop` da guarda).
    let _na_nuvem = server.nuvem.as_ref().map(|nuvem| {
        nuvem.entrou(
            session.id,
            session.person,
            session.protocol_version,
            session.may_speak,
            avisos_tx.clone(),
        );
        SaiDaNuvem(nuvem.clone(), session.id)
    });
    let midia = Arc::new(Midia::nova(
        server.nuvem.clone().map(|nuvem| (nuvem, session.id)),
    ));

    // O plano de mídia sai do `select!` do controle, e esta é a correção.
    //
    // # O defeito, escrito antes de ser removido
    //
    // Os dois braços de voz — `read_datagram` e `outbound_rx` — viviam no
    // mesmo `select!` que os quadros de controle, o barramento de eventos e o
    // tique de telemetria. O `select!` roda o corpo do braço vencedor **até o
    // fim** antes de voltar ao topo, e os tratadores de controle esperam duas
    // coisas demoradas: `server.persistence.lock().await`, num mutex de SQLite
    // que é um só para todas as sessões, e `frame::write(...).await`, que
    // bloqueia quando o par para de ler. Enquanto qualquer uma delas esperava,
    // esta conexão não lia nem escrevia voz.
    //
    // Medido em `tests/voz_sob_carga.rs`, que reprovava antes desta tarefa
    // existir: com o fluxo de controle do falante fechado, **zero** de cinquenta
    // quadros atravessavam. Não era voz picotada, era voz nenhuma.
    //
    // É a mesma forma que a tarefa leitora acima já removeu do fluxo de
    // controle, e a mesma da pendência nº 1. A regra que fica: **o plano de
    // mídia não espera nada que o plano de controle espera.** Ele não toca no
    // banco, não escreve no fluxo de controle e não lê o barramento.
    let _tarefa_de_midia = AbortaAoSair({
        let connection = connection.clone();
        let voice_rooms = Arc::clone(voice_rooms);
        let midia = Arc::clone(&midia);
        let ssrc = session.ssrc;
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    datagram = connection.read_datagram() => {
                        let Ok(bytes) = datagram else { break };
                        // Para a sala em que esta conexão está agora. Mandar
                        // para uma sala fixa era correto enquanto um servidor
                        // tinha uma, e virou fio trocado quando pôde ter duas.
                        let Some(id) = midia.sala() else { continue };
                        midia.chegou(inicio);
                        let _ = voice_rooms.of(id).await.send(VoiceRoomCommand::Datagram {
                            from: ssrc,
                            bytes,
                        }).await;
                    }

                    outbound = outbound_rx.recv() => {
                        let Some(bytes) = outbound else { break };
                        // Contado, e não descartado. Um datagrama do QUIC não é
                        // fragmentado: o texto viaja num fluxo e se adapta ao
                        // caminho sozinho, a voz viaja aqui e um datagrama que
                        // não cabe é recusado inteiro. É assim que um enlace
                        // entrega toda a conversa escrita e ainda pica a voz — e
                        // num sentido só, porque o caminho de ida não é o de
                        // volta.
                        //
                        // Contado por sessão e dito uma vez ao fim, e não por
                        // quadro: isto passa cinquenta vezes por segundo, e um
                        // log por quadro afogaria o arquivo no instante em que
                        // alguém precisa lê-lo.
                        if connection.send_datagram(bytes).is_err() {
                            midia.recusados.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
        })
    });

    // What this person has announced about themselves. Held here rather than
    // rebuilt each tick, because the telemetry broadcast carries it and a tick
    // that reported a hardcoded `false` would undo every mute a second later.
    let mut muted = false;
    let mut total_isolation = false;
    let mut presence = Presence::Available;
    // The last Sync Ratio this connection measured. Carried so that announcing
    // a mute does not report a ratio of zero alongside it — every client folds
    // the whole `PersonState` in, so a field left at a default is not left
    // alone, it is overwritten.
    let mut last_ratio = 0_u8;
    let mut sinal = crate::sinal::SinalDaSessao::novo();
    // Quantos relatos de recepção desta sessão não passaram na conferência. O
    // primeiro vai ao registro; o total, ao fim da sessão.
    let mut relatos_recusados = 0_u32;
    let mut telemetry = tokio::time::interval(TELEMETRY_INTERVAL);
    telemetry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    // A reclaimed seat means the person was already in a voice room when they dropped.
    //
    // **Por `assentar`, e não por uma cópia dela.** Este bloco reimplementava a
    // contabilidade de entrar numa sala — a tarefa da sala, a ocupação, a mídia
    // — e deixava de fora a única parte que os **outros** enxergam: o
    // `Event::PersonJoined`. Quem fechava o app dentro de uma sala e voltava era
    // sentado de verdade, ouvia e era ouvido, e não aparecia no roster de mais
    // ninguém. Relatado assim: «você volta para a sala no áudio, mas não aparece
    // para o host».
    //
    // Duas cópias da mesma contabilidade divergem, e esta divergiu na metade que
    // não dá erro nenhum: o áudio funcionava, então nada parecia quebrado do
    // lado de quem voltou. Agora há uma função só, e o anúncio vem junto com o
    // assento porque são a mesma coisa dita para dentro e para fora.
    if let Some(reclaimed) = session.reclaimed_voice_room {
        assentar(
            server,
            voice_rooms,
            session,
            &outbound_tx,
            &tela_tx,
            reclaimed,
            None,
        )
        .await?;
        current_voice_room = Some(reclaimed);
        midia.entrou(current_voice_room);
        tracing::info!(person = %session.person, "seat reclaimed");
    }

    // Who is already seated, in **every** voice room — the whole picture, once.
    //
    // The wider half of gap G15. The narrow half was closed inside
    // `EnterVoiceRoom`: walk into an occupied voice room and the server listed the people
    // in *that* voice room. Every other voice room stayed empty on the client for the whole
    // session, because nothing had ever carried who was in it — and the screen
    // in `comp v3` draws occupants under all of them. That
    // is the defect reported from a real session as the voice_rooms showing empty
    // when they were not.
    //
    // Sent as `PersonJoined`, which is what the client already folds in, so this
    // needs no new message and no new arm in any of the three shells. From this
    // connection's point of view every one of these people did just arrive: it
    // is the moment it learned about them.
    //
    // After `events.subscribe()` above, deliberately. Subscribing first and
    // snapshotting second can duplicate an arrival — the client is idempotent
    // about that — while the other order would drop one, and a dropped arrival
    // is a person who is in the room and not on the screen, which is the whole
    // bug again.
    // Quem está aqui, sentado ou não — a metade que faltava da fotografia.
    //
    // A ocupação abaixo diz quem está em qual sala; esta diz quem está no
    // servidor. Sem ela, alguém que conecta e fica fora das salas não existe para
    // mais ninguém, e a lista de pessoas mostra os sentados chamando-se
    // «pessoas». Mesma ordem e mesmo motivo: depois do `subscribe`, para não
    // perder uma chegada entre as duas linhas.
    {
        let mut presentes = server.presentes.lock().await;
        for quem in presentes.todos() {
            if quem.person == session.person {
                continue;
            }
            escrever!(&ServerMessage::PersonPresent {
                profile: PersonProfile {
                    id: quem.person,
                    nickname: quem.nickname.clone(),
                    roles: Vec::new(),
                    material_e2ee: None,
                },
                ssrc: quem.ssrc,
            },)
            .await?;
            // A marca de quem entrou pela ponte de um amigo, logo atrás da
            // chegada dele (protocolo 14): um par 13 não a lê, e não a recebe.
            if let Some(ponte) = presentes.ponte_de(quem.person) {
                let marca = ServerMessage::PelaPonte {
                    pessoa: quem.person,
                    ponte: Some(ponte),
                };
                if entende_a_mensagem(&marca, session.protocol_version) {
                    escrever!(&marca).await?;
                }
            }
        }
        // E esta conexão passa a existir para as próximas. Anunciada só quando
        // é chegada de verdade: uma reconexão dentro da carência é a mesma
        // pessoa, e um segundo anúncio faria a lista de todo mundo piscar.
        let chegou = presentes.chegou(crate::server::Occupant {
            person: session.person,
            nickname: session.nickname.clone(),
            ssrc: session.ssrc,
            sessao: session.id,
            aparelho: session.aparelho.clone(),
        });
        // A marca da ponte é da conexão que acabou de chegar, a vigente.
        let marca_mudou = presentes.marcar_a_ponte(session.person, session.pela_ponte.clone());
        if chegou {
            let _ = server.events.send(Event::PersonPresent {
                quem: crate::server::Occupant {
                    person: session.person,
                    nickname: session.nickname.clone(),
                    ssrc: session.ssrc,
                    sessao: session.id,
                    aparelho: session.aparelho.clone(),
                },
            });
        }
        // **Atrás da chegada**, no mesmo barramento e na mesma ordem: quem está
        // dentro desenha a pessoa e depois a marca. Também quando a mesma
        // pessoa volta por outro caminho dentro da carência, sem chegada nova.
        if marca_mudou {
            let _ = server.events.send(Event::PelaPonte {
                person: session.person,
                ponte: session.pela_ponte.clone(),
            });
        }

        // E a janela que o guarda da reserva de carência não alcança fecha aqui.
        //
        // Aquele guarda pergunta a `Presentes` quem é a sessão vigente, e esta
        // conexão só passou a ser a vigente na linha acima: uma conexão velha que
        // morresse entre o `handshake` desta e este instante gravaria a reserva
        // obsoleta com a sala e o `ssrc` dela, valendo cinco minutos. O
        // `handshake` desta conexão já resgatou o que houvesse para resgatar, de
        // modo que qualquer reserva que exista agora foi escrita depois disso —
        // e é de quem já não é esta pessoa. O descarte não se apoia só nessa
        // ordem: a reserva guarda a sessão que a escreveu, e só some a de outra
        // conexão.
        let mut slots = server.slots.lock().await;
        if crate::server::descartar_a_reserva_de_quem_ja_voltou(
            &mut slots,
            session.person,
            session.id,
        ) {
            tracing::info!(
                person = %session.person,
                sessao = %session.id,
                "uma conexão anterior guardou assento depois de esta já ter voltado; \
                 a reserva obsoleta foi descartada"
            );
        }
    }

    // **A chamada desta conta, se já está noutro aparelho** (protocolo 20):
    // a conexão que acaba de chegar fica sabendo antes de qualquer clique, e
    // entrar por ela pergunta antes de tirar o outro. Depois do `subscribe`,
    // como o resto da fotografia: uma troca entre esta leitura e o primeiro
    // evento chega pelo barramento.
    let noutro = server
        .occupancy
        .lock()
        .await
        .assento_de(session.person)
        .filter(|(_, quem)| quem.sessao != session.id);
    if let Some((voice_room, quem)) = noutro {
        let aviso = ServerMessage::ChamadaNoutroAparelho {
            voice_room: Some(voice_room),
            aparelho: quem.aparelho,
            tirou_esta: false,
        };
        if entende_a_mensagem(&aviso, session.protocol_version) {
            escrever!(&aviso).await?;
        }
    }

    for (voice_room, occupant) in server.occupancy.lock().await.everywhere() {
        if occupant.person == session.person {
            continue;
        }
        escrever!(&ServerMessage::PersonJoined {
            voice_room,
            profile: PersonProfile {
                id: occupant.person,
                nickname: occupant.nickname.clone(),
                roles: Vec::new(),
                material_e2ee: None,
            },
            ssrc: occupant.ssrc,
        },)
        .await?;
    }

    // E quais salas de voz já estão transmitindo tela, pelo mesmo motivo e no mesmo
    // lugar.
    //
    // §3.6 escreve esta regra como «reenviado a quem entra numa sala de voz que já
    // está transmitindo», e ela é atendida aqui em vez de na entrada da sala de voz
    // porque `ScreenShareStarted` sai do barramento **sem filtro de sala** —
    // do jeito que `PersonJoined` passou a sair quando o cliente começou a
    // desenhar todas as salas de voz. Com a difusão cobrindo tudo o que acontece a
    // partir de agora, o que falta é exatamente o que já estava acontecendo
    // antes de esta conexão existir, e isso é uma varredura, uma vez.
    //
    // Depois do `subscribe()` acima pelo mesmo motivo que a ocupação: a ordem
    // inversa pode perder uma transmissão que começou entre as duas linhas, e
    // uma transmissão perdida é uma tela que ninguém sabe que existe.
    for (voice_room, person, screen) in server.telas.lock().await.todas() {
        escrever!(&ServerMessage::ScreenShareStarted {
            voice_room,
            person,
            screen,
        },)
        .await?;
    }

    // **Os membros deste servidor**, para o grupo FORA DO AR da lista de
    // pessoas (D-fio-4): quem tem conta aqui, presente ou não, sem os banidos.
    //
    // Aqui, e não logo depois da `Instancia` no aperto de mão, pelo mesmo
    // motivo das presenças acima: depois do `subscribe()`, um banimento entre
    // a leitura da lista e a assinatura chega como `MembroBanido` em vez de se
    // perder. Em partes de `MAX_MEMBROS_POR_PARTE`, e só a última diz `fim`:
    // é ela que deixa quem recebe tratar a lista como inteira.
    //
    // Um banco que não responde não manda parte nenhuma, e diz no registro:
    // uma parte vazia com `fim` afirmaria que o servidor não tem membros.
    let membros = if manda_a_lista_de_membros(server) {
        let guard = server.persistence.lock().await;
        Some(Permissions::new(&guard).membros())
    } else {
        None
    };
    match membros {
        // A sala pessoal: nem lista, nem linha no registro (ver
        // [`manda_a_lista_de_membros`]).
        None => {}
        Some(Ok(membros)) => {
            for parte in partes_dos_membros(membros) {
                if entende_a_mensagem(&parte, session.protocol_version) {
                    escrever!(&parte).await?;
                }
            }
        }
        Some(Err(erro)) => {
            tracing::warn!(
                person = %session.person,
                %erro,
                "não deu para ler os membros; a lista FORA DO AR desta sessão fica sem chegar"
            );
        }
    }

    // **Os perfis deste servidor** (0.19, protocolo 12), no padrão dos membros:
    // depois do `subscribe()`, uma mudança entre a leitura e a assinatura chega
    // como `PerfilMudou` em vez de se perder. Em partes de
    // `MAX_PERFIS_POR_PARTE`, e só a última diz `ultima`. Um par que fala 11
    // não recebe nenhuma (`entende_a_mensagem`) e segue vendo apelido e ícone.
    // Um banco que não responde não manda parte nenhuma, e diz no registro:
    // uma parte vazia com `ultima` afirmaria que ninguém tem perfil.
    if session.protocol_version
        >= seele_proto::vocabulario::desde(&ServerMessage::Perfis {
            parte: Vec::new(),
            ultima: true,
        })
    {
        let perfis = {
            let guard = server.persistence.lock().await;
            crate::persistence::perfis::todos(&guard)
        };
        match perfis {
            Ok(perfis) => {
                for parte in partes_dos_perfis(perfis) {
                    if entende_a_mensagem(&parte, session.protocol_version) {
                        escrever!(&parte).await?;
                    }
                }
            }
            Err(erro) => {
                tracing::warn!(
                    person = %session.person,
                    %erro,
                    "não deu para ler os perfis; a lista de perfis desta sessão fica sem chegar"
                );
            }
        }
        // **A imagem que a migração do PERFIS não trouxe** é dita à própria
        // pessoa, a cada sessão, até ela trocar ou tirar a imagem (então
        // `marcar_avisada`, em `perfis::imagens`). Sem isto a falha ficava só no
        // livro da migração: o produto sabia e não contava.
        let pendencias = {
            let guard = server.persistence.lock().await;
            crate::persistence::perfis::pendencias(&guard, session.person)
        };
        match pendencias {
            Ok(pendencias) if !pendencias.is_empty() => {
                let aviso = ServerMessage::PendenciaDoPerfil {
                    faltou: pendencias.iter().map(|p| p.lado).collect(),
                };
                if entende_a_mensagem(&aviso, session.protocol_version) {
                    escrever!(&aviso).await?;
                }
            }
            Ok(_) => {}
            Err(erro) => {
                tracing::warn!(person = %session.person, %erro, "não deu para ler a pendência do perfil");
            }
        }
    }

    // E quanto a subida **desta máquina** carrega, que é a perna do teto do
    // §5.1 que só o servidor sabe:
    //
    // ```text
    // teto = min(
    //     caminho de quem HOSPEDA × 60% ÷ N espectadores,   ← esta
    //     caminho de quem COMPARTILHA × 60%,
    //     o que a pessoa escolheu (§5),
    // )
    // ```
    //
    // Na entrada da sessão e não no `StartScreenShare`: quem aperta o botão
    // precisa do número **antes** de escolher resolução, e a alternativa —
    // mandar junto com a resposta — deixaria o seletor sem nada a dizer até que
    // a transmissão já tivesse começado. Uma vez, porque é uma declaração de
    // configuração e não uma medida: enquanto ninguém medir, ela não muda de
    // faixa e não há segundo quadro a mandar. Ver `crate::tela::caminho_no_fio`.
    // A trava sai **antes** da escrita, e a linha existe por causa disso.
    //
    // Escrito como argumento de `frame::write`, o `MutexGuard` é um temporário
    // que vive até o fim da instrução — e a instrução contém um `.await` que
    // escreve na rede. Um par que parou de ler bloqueia essa escrita, o mutex
    // fica preso, e todo aperto de mão novo e todo tique de telemetria param
    // atrás dele: o sintoma foi `HandshakeTimeout` no `acceptance_m3`. É a mesma
    // família da pendência 1 — segurar um recurso compartilhado enquanto se
    // escreve para quem não lê.
    let subida_medida = server.subida.lock().await.medida();
    escrever!(&ServerMessage::HostUplink {
        bps: crate::tela::caminho_no_fio(server.caminho_bps, subida_medida),
    },)
    .await?;

    // E o teto da tela do uso justo, quando há um (protocolo 18), pela razão
    // do `HostUplink` logo acima: quem aperta o botão precisa saber até onde a
    // tela vai **antes** de escolher. Sem teto não há quadro (livre é o que o
    // app supõe), e um par 17 não o recebe: a abertura dele acima do teto é
    // cortada com `ScreenShareOverHostUplink` (em `encaminhar_tela`). O valor
    // é copiado antes da escrita, para a trava não atravessar o `.await`.
    let teto_da_tela = *server
        .teto_da_tela
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if teto_da_tela.is_some() {
        let quadro = crate::persistence::tela_teto::mensagem(teto_da_tela);
        if entende_a_mensagem(&quadro, session.protocol_version) {
            escrever!(&quadro).await?;
        }
    }

    // **Os selos do perfil** que este servidor guarda (protocolo 18), um
    // quadro por pessoa, a quem negociou o 18: depois do `subscribe()`, como
    // os perfis, para uma mudança no meio chegar como `SeloDoMembro`. Copiados
    // antes da escrita, para a trava não atravessar o `.await`.
    for quadro in crate::selos::os_guardados(server) {
        if entende_a_mensagem(&quadro, session.protocol_version) {
            escrever!(&quadro).await?;
        }
    }

    loop {
        tokio::select! {
            // `recv` num canal é cancel-safe: nada é consumido pelo ramo que
            // perde a corrida. É a propriedade que o `frame::read` não tem.
            // **Com o teto de mensagens no ar** ([`TETO_NO_AR`]): cheio, o ramo
            // fica de fora, e a volta do laço só lê o barramento até o escritor
            // anunciar o que é desta conexão.
            incoming = entrada.recv(), if no_ar.len() < TETO_NO_AR => {
                let Some((pedido, message)) = incoming else { break };

                // O balde de depois de autenticar. O ADR 0021 fechou a porta e
                // deixou escrito o que não resolvia: "um convidado legítimo
                // pode inundar de mensagens". É aqui.
                //
                // Julgado antes de o quadro ser executado, e não depois: o
                // ponto é não gastar o servidor com ele.
                match vigia.avaliar(Instant::now()) {
                    Veredito::Passa => {}
                    Veredito::Avisa => {
                        tracing::warn!(person = %session.person, "control frames over budget");
                        escrever!(&ServerMessage::Alert {
                            severity: AlertSeverity::Warning,
                            reason: AlertReason::RateLimited,
                            operator_text: None,
                        }).await?;
                        continue;
                    }
                    Veredito::Descarta => continue,
                    Veredito::Derruba => {
                        tracing::warn!(
                            person = %session.person,
                            descartados = vigia.descartados(),
                            "disconnecting: rate limited"
                        );
                        let _ = frame::write_em(&mut send, session.protocol_version, &ServerMessage::Disconnecting {
                            reason: DisconnectReason::RateLimited,
                        }).await;
                        let _ = send.finish();
                        despedir(&connection, &mut send, b"rate limited").await;
                        break;
                    }
                }

                match message {
                    // **Os verbos de cargo** (ADR 0064): a
                    // regra, a hierarquia e a gravação são de `crate::cargos`,
                    // numa transação imediata, sobre o estado de agora.
                    m @ (ClientMessage::CriarCargo { .. }
                    | ClientMessage::EditarCargo { .. }
                    | ClientMessage::MoverCargo { .. }
                    | ClientMessage::ApagarCargo { .. }
                    | ClientMessage::AtribuirCargo { .. }
                    | ClientMessage::RevogarCargo { .. }
                    | ClientMessage::PedirCargos) => {
                        let atendimento = {
                            let mut db = server.persistence.lock().await;
                            crate::cargos::atender(&mut db, session.person, &m)
                        };
                        if let Some(atendimento) = atendimento {
                            if let Some(resposta) = atendimento.resposta {
                                escrever!(&resposta).await?;
                            }
                            if let Some(quadro) = atendimento.quadro_atual {
                                escrever!(&quadro).await?;
                            }
                            if let Some(quadro) = atendimento.difundir {
                                // **A segurança antes do aviso**: a voz cala e a
                                // tela para no servidor agora, antes de qualquer
                                // cliente saber — um par que não lê o `ctl` não
                                // segura a revogação dele.
                                aplicar_os_cargos(server, voice_rooms, &atendimento.afetadas).await;
                                let _ = server.events.send(Event::CargosMudaram {
                                    quadro,
                                    afetadas: atendimento.afetadas,
                                });
                            }
                        }
                    }
                    // **A ação de MOD**: o portão dos cargos ANTES do despacho
                    // (`mods::pedidos::executar_acao`). Sem autorização, a metade
                    // de servidor não é chamada.
                    ClientMessage::AcaoDeMod { request, id, channel, acao, payload } => {
                        let response = crate::mods::pedidos::executar_acao(server, session.person, channel, &id, &acao, &payload).await;
                        let parts = crate::mods::pedidos::partes(&response);
                        let total = parts.len() as u32;
                        for (part, payload) in parts.into_iter().enumerate() {
                            escrever!(&ServerMessage::ModReply { request, part: part as u32, total, payload }).await?;
                        }
                    }
                    // **O perfil público** (0.19). Sem campo de pessoa no pedido:
                    // a linha escrita é a de `session.person` e nenhuma outra,
                    // a mesma regra de `SetNickname` e `SetPersonIcon`, e por
                    // isso sem permissão a conferir. A validação é a única,
                    // `seele_proto::perfil::validar`; a recusa volta só para
                    // quem pediu, e a mudança, depois do commit, para todos.
                    ClientMessage::GravarPerfil { revisao, nome_exibido, pronomes, status, bio, cor, efeito } => {
                        let cor_em_texto = seele_proto::perfil::cor_em_texto(cor);
                        let validado = seele_proto::perfil::validar(&seele_proto::perfil::EntradaDePerfil {
                            nome_exibido: &nome_exibido,
                            pronomes: &pronomes,
                            status: &status,
                            bio: &bio,
                            cor: &cor_em_texto,
                        });
                        match validado {
                            Err(campos) => {
                                escrever!(&ServerMessage::PerfilRecusado {
                                    motivo: seele_proto::perfil::RecusaDePerfil::Campos,
                                    campos,
                                }).await?;
                            }
                            Ok(perfil) => {
                                let gravado = {
                                    let guard = server.persistence.lock().await;
                                    match crate::persistence::perfis::gravar(&guard, session.person, revisao, &perfil, efeito) {
                                        // O commit já foi: lê o que ficou, para difundir.
                                        Ok(Ok(_)) => crate::persistence::perfis::ler(&guard, session.person).map(Ok),
                                        Ok(Err(velha)) => Ok(Err(velha)),
                                        Err(erro) => Err(erro),
                                    }
                                };
                                match gravado {
                                    Ok(Ok(Some(publico))) => {
                                        let _ = server.events.send(Event::PerfilMudou(publico));
                                    }
                                    Ok(Ok(None)) => {
                                        tracing::warn!(person = %session.person, "o perfil sumiu entre o commit e a leitura");
                                    }
                                    Ok(Err(_velha)) => {
                                        escrever!(&ServerMessage::PerfilRecusado {
                                            motivo: seele_proto::perfil::RecusaDePerfil::RevisaoVelha,
                                            campos: Vec::new(),
                                        }).await?;
                                    }
                                    Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                                }
                            }
                        }
                    }
                    // **O protocolo 12: os verbos do túnel de jogo.** A conferência
                    // do poder, do nome e do cargo é de `crate::tuneis`; aqui só se
                    // responde, e só a quem pediu. Um par que negociou menos de 12
                    // não conhece estes verbos: se mandar, é ignorado e dito no log,
                    // e nada que nasceu no 12 volta para ele.
                    m @ (ClientMessage::ServirTunel { .. }
                    | ClientMessage::PararTunel { .. }
                    | ClientMessage::EntrarNoTunel { .. }
                    | ClientMessage::SairDoTunel { .. }
                    | ClientMessage::AceiteDeMaquina { .. }
                    | ClientMessage::RecusaDeMaquina { .. }
                    | ClientMessage::MaquinaParada { .. }
                    | ClientMessage::PedidoDaMaquina { .. })
                        if session.protocol_version < seele_proto::vocabulario::desde_do_cliente(&m) =>
                    {
                        tracing::warn!(
                            person = %session.person,
                            versao = session.protocol_version,
                            verbo = ?std::mem::discriminant(&m),
                            "um verbo de túnel ou de máquina de um par que não negociou o 12: ignorado"
                        );
                    }
                    ClientMessage::ServirTunel { mod_id, nome, protocolo, porta } => {
                        let resposta = match crate::tuneis::atender_servir(
                            server,
                            session.person,
                            connection.stable_id() as u64,
                            &connection,
                            session.protocol_version,
                            crate::tuneis::PedidoDeTunel { mod_id: &mod_id, nome: &nome, protocolo, porta },
                        )
                        .await
                        {
                            Ok(()) => {
                                tracing::info!(mod_id = %mod_id, tunel = %nome, person = %session.person, porta, "túnel: a máquina passou a servir");
                                ServerMessage::TunelConcedido { mod_id, nome, protocolo, porta }
                            }
                            Err(motivo) => {
                                tracing::info!(mod_id = %mod_id, tunel = %nome, person = %session.person, ?motivo, "túnel: servir recusado");
                                ServerMessage::TunelRecusado { mod_id, nome, motivo }
                            }
                        };
                        if entende_a_mensagem(&resposta, session.protocol_version) {
                            escrever!(&resposta).await?;
                        }
                    }
                    ClientMessage::PararTunel { mod_id, nome } => {
                        let fim = server.tuneis().parar(session.person, &mod_id, &nome);
                        crate::tuneis::anunciar(server, fim);
                    }
                    ClientMessage::EntrarNoTunel { mod_id, nome } => {
                        let mut a_apresentar = None;
                        let resposta = match crate::tuneis::atender_entrar(
                            server,
                            session.person,
                            connection.stable_id() as u64,
                            &mod_id,
                            &nome,
                        )
                        .await
                        {
                            Ok(servido) => {
                                a_apresentar = Some((mod_id.clone(), nome.clone(), servido.maquina));
                                tracing::info!(mod_id = %mod_id, tunel = %nome, person = %session.person, "túnel: a pessoa entrou");
                                ServerMessage::TunelConcedido {
                                    mod_id,
                                    nome,
                                    protocolo: servido.protocolo,
                                    porta: servido.porta,
                                }
                            }
                            Err(motivo) => {
                                tracing::info!(mod_id = %mod_id, tunel = %nome, person = %session.person, ?motivo, "túnel: entrada recusada");
                                ServerMessage::TunelRecusado { mod_id, nome, motivo }
                            }
                        };
                        if entende_a_mensagem(&resposta, session.protocol_version) {
                            escrever!(&resposta).await?;
                        }
                        // **Depois do `TunelConcedido`, e não antes**: quem joga
                        // tem a resposta do pedido na mão quando o caminho
                        // direto começa a ser tentado. Só o par que negociou o
                        // 12 recebe as mensagens novas (o portão de
                        // `translate`, abaixo); quem serve e quem joga o são
                        // por construção, mas o portão continua valendo.
                        if let Some((mod_id, nome, maquina)) = a_apresentar {
                            crate::tuneis::apresentar(server, &mod_id, &nome, maquina, session.person).await;
                        }
                    }
                    ClientMessage::SairDoTunel { mod_id, nome } => {
                        // Quem sai sabe que saiu (`PessoaSaiu`, só no log); a
                        // máquina é avisada para cortar a ligação direta dele.
                        let fim = server.tuneis().sair(session.person, &mod_id, &nome);
                        if !fim.retiradas.is_empty() {
                            tracing::info!(mod_id = %mod_id, tunel = %nome, person = %session.person, motivo = ?seele_proto::tunel::MotivoDoFimDoTunel::PessoaSaiu, "túnel: a pessoa saiu");
                        }
                        crate::tuneis::anunciar(server, fim);
                    }
                    // O caminho direto de um túnel falhou. Só se registra: quem
                    // joga já está na estrela (o túnel nunca saiu dela), então
                    // não há nada a desfazer nem a reabrir — ao contrário da
                    // tela, que tira o espectador do cano do servidor ao
                    // apontar um par. É o relato que impede a falha de ser
                    // silenciosa, e é por isso que ele carrega o motivo.
                    ClientMessage::TunelFalhou { mod_id, nome, motivo } => {
                        tracing::info!(mod_id = %mod_id, tunel = %nome, person = %session.person, ?motivo, "túnel: o caminho direto falhou; quem joga continua pela estrela");
                    }
                    // **A máquina (protocolo 12, API 8 parte 3).** O livro é de
                    // `crate::maquinas`; aqui se confere quem fala e se avisa a
                    // metade de servidor pelo barramento (`Event::Maquina`).
                    //
                    // O aceite inválido **volta como `MaquinaDispensada {
                    // SemAceite }`** a esta conexão. Sem resposta, o app — que
                    // liga a metade de máquina no mesmo ato em que manda o
                    // aceite — mostrava «servindo» e cada `servir` voltava
                    // fora-do-aceite, sem dizer por quê. A exceção é o aceite
                    // repetido do que já vale nesta conexão: dispensá-lo
                    // derrubaria uma metade que o livro diz aceita. Fica no log,
                    // em WARN, porque um cliente honesto quase nunca o manda.
                    ClientMessage::AceiteDeMaquina { mod_id, servidor, resumo } => {
                        let aceite = server.maquinas().aceitar(
                            session.person,
                            connection.stable_id() as u64,
                            &mod_id,
                            &servidor,
                            &resumo,
                        );
                        match aceite {
                            Ok(aceita) => {
                                tracing::info!(mod_id = %mod_id, servidor = %servidor, papel = aceita.papel.nome(), quem = %session.person, "máquina: aceita");
                                let _ = server.events.send(crate::server::Event::Maquina(
                                    crate::maquinas::MudancaDeMaquina::Aceitou {
                                        mod_id: mod_id.clone(),
                                        servidor: servidor.clone(),
                                        papel: aceita.papel,
                                        quem: session.person,
                                    },
                                ));
                                crate::maquinas::parar_tuneis(server, session.person, &mod_id, &aceita.a_parar);
                            }
                            Err(motivo) => {
                                let repetido = server.maquinas().ja_aceita_igual(
                                    session.person,
                                    connection.stable_id() as u64,
                                    &mod_id,
                                    &servidor,
                                    &resumo,
                                );
                                if repetido {
                                    tracing::warn!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, ?motivo, "máquina: aceite repetido do que já vale nesta conexão; nada muda");
                                } else {
                                    tracing::warn!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, ?motivo, "máquina: aceite inválido; dispensada com sem-aceite");
                                    let resposta = ServerMessage::MaquinaDispensada {
                                        mod_id,
                                        servidor,
                                        motivo: seele_proto::maquina::MotivoDaDispensa::SemAceite,
                                    };
                                    if entende_a_mensagem(&resposta, session.protocol_version) {
                                        escrever!(&resposta).await?;
                                    }
                                }
                            }
                        }
                    }
                    ClientMessage::RecusaDeMaquina { mod_id, servidor, motivo } => {
                        let nome = seele_proto::maquina::nome_da_recusa(&motivo);
                        let recusa = server.maquinas().recusar(
                            session.person,
                            connection.stable_id() as u64,
                            &mod_id,
                            &servidor,
                            motivo,
                        );
                        match recusa {
                            crate::maquinas::Recusa::Recusado(motivo, papel) => {
                                let nome = seele_proto::maquina::nome_da_recusa(&motivo);
                                crate::maquinas::lembrar_a_recusa(server, &mod_id, &servidor, session.person, motivo);
                                tracing::info!(mod_id = %mod_id, servidor = %servidor, papel = papel.nome(), quem = %session.person, motivo = nome, "máquina: recusada por quem foi chamado");
                                let _ = server.events.send(crate::server::Event::Maquina(
                                    crate::maquinas::MudancaDeMaquina::Recusou {
                                        mod_id,
                                        servidor,
                                        papel,
                                        quem: session.person,
                                        motivo: nome,
                                    },
                                ));
                            }
                            crate::maquinas::Recusa::Esperando => {
                                tracing::info!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, motivo = nome, "máquina: uma sessão recusou sozinha; o pedido segue pendente para as outras");
                            }
                            crate::maquinas::Recusa::SemPedido => {
                                tracing::info!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, motivo = nome, "máquina: recusa sem pedido pendente desta pessoa; ignorada");
                            }
                        }
                    }
                    ClientMessage::MaquinaParada { mod_id, servidor, motivo } => {
                        let nome = seele_proto::maquina::nome_da_parada(&motivo);
                        // `maquinas()` solto antes de `parar_tuneis` tomar
                        // `tuneis()`: a ordem do doc de `Server::maquinas`.
                        if !crate::maquinas::parou(
                            server,
                            session.person,
                            connection.stable_id() as u64,
                            &mod_id,
                            &servidor,
                            nome,
                        ) {
                            tracing::info!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, motivo = nome, "máquina: parada de quem não é a máquina aceita por esta conexão; ignorada");
                        }
                    }
                    ClientMessage::PedidoDaMaquina { request, mod_id, servidor, payload } => {
                        if server.maquinas().maquina_de(
                            session.person,
                            connection.stable_id() as u64,
                            &mod_id,
                            &servidor,
                        ) {
                            // A máquina aceita fala com a metade de servidor do
                            // MOD dela, e a resposta volta como a de qualquer
                            // pedido, com `contexto.maquina = { servidor }`.
                            tracing::debug!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, request, "máquina: pedido à metade de servidor");
                            let response = crate::mods::pedidos::executar_da_maquina(
                                server,
                                session.person,
                                connection.stable_id() as u64,
                                &mod_id,
                                &servidor,
                                &payload,
                            )
                            .await;
                            let parts = crate::mods::pedidos::partes(&response);
                            let total = parts.len() as u32;
                            for (part, payload) in parts.into_iter().enumerate() {
                                escrever!(&ServerMessage::ModReply { request, part: part as u32, total, payload }).await?;
                            }
                        } else {
                            // Quem não é a máquina aceita deste servidor de jogo
                            // fica sabendo que não é, em vez de esperar uma
                            // resposta que nunca vem.
                            tracing::info!(mod_id = %mod_id, servidor = %servidor, quem = %session.person, request, motivo = "sem-aceite", "máquina: pedido de quem não é a máquina aceita");
                            let resposta = ServerMessage::MaquinaDispensada {
                                mod_id,
                                servidor,
                                motivo: seele_proto::maquina::MotivoDaDispensa::SemAceite,
                            };
                            if entende_a_mensagem(&resposta, session.protocol_version) {
                                escrever!(&resposta).await?;
                            }
                        }
                    }
                    ClientMessage::TirarImagemDoPerfil { lado } => {
                        if let Err(erro) = crate::perfis::imagens::tirar(server, session.person, lado).await {
                            nao_deu(&mut send, session.protocol_version, pedido, &erro).await?;
                        }
                    }
                    ClientMessage::ModRequest { request, id, channel, payload } => {
                        let response = crate::mods::pedidos::executar(server, session.person, channel, &id, &payload).await;
                        let parts = crate::mods::pedidos::partes(&response);
                        let total = parts.len() as u32;
                        for (part, payload) in parts.into_iter().enumerate() {
                            escrever!(&ServerMessage::ModReply { request, part: part as u32, total, payload }).await?;
                        }
                    }
                    ClientMessage::EnterVoiceRoom { voice_room: id, password } => {
                        // A senha da sala de voz era declarada no protocolo, relatada
                        // ao cliente em `password_required` e **nunca
                        // conferida**. Uma fechadura que se anuncia trancada e
                        // não está é pior que porta aberta: quem confia nela
                        // toma decisão errada sobre o que dizer ali dentro.
                        // **A permissão, conferida de novo e aqui.**
                        // `Permission::EnterVoiceRoom` é resolvida no aperto de
                        // mão e viaja em `SessionInfo::permissions`, cuja
                        // documentação promete, com todas as letras, que o
                        // servidor «recusa de novo seja qual for esta lista».
                        // Para entrar numa sala ele não recusava: conferia a
                        // existência e a senha, e sentava. Uma casca hostil —
                        // ou uma casca com um botão que devia estar escondido —
                        // entrava em qualquer sala de qualquer servidor.
                        //
                        // `specs/08-seguranca.md`: a segurança é o servidor
                        // recusando. Esconder o botão é conforto.
                        if !pode(server, session.person, Permission::EnterVoiceRoom).await {
                            escrever!(&ServerMessage::Alert {
                                severity: AlertSeverity::Warning,
                                reason: AlertReason::VoiceRoomEntryRefused,
                                operator_text: None,
                            }).await?;
                            continue;
                        }
                        // **O Argon2 roda sem o banco na mão e fora do
                        // executor.** Conferir a senha custa dezenas de
                        // milissegundos de CPU: feita com o `Mutex` da
                        // persistência fechado e numa thread do Tokio, cada
                        // senha errada parava a escrita de todo mundo e uma
                        // thread de rede junto. Lê-se o hash, solta-se o
                        // banco, e a conta vai para `spawn_blocking`.
                        //
                        // **E a senha errada tem teto**: cinco por minuto por
                        // pessoa e sala (`TentativasDeSenha`). Esgotado, a sala
                        // recusa até a senha certa, sem nem calcular — senão o
                        // limite seria um oráculo. A ficha é gasta antes da
                        // conta e volta a quem acerta. Pedir **sem** senha não
                        // gasta nada: é a pessoa vendo o cadeado, e não custa
                        // um Argon2.
                        let fechadura = {
                            let db = server.persistence.lock().await;
                            crate::admissao::fechadura_da_sala(&db, id)
                        };
                        let liberado = match (&fechadura, &password) {
                            (crate::admissao::Fechadura::ComSenha(_), Some(_)) => {
                                let pode_tentar = server
                                    .occupancy
                                    .lock()
                                    .await
                                    .senhas
                                    .tentar(session.person, id, Instant::now());
                                if pode_tentar {
                                    let (fechadura, senha) = (fechadura.clone(), password.clone());
                                    let certa = crate::admissao::conferir_fora_do_executor(
                                        move || {
                                            crate::admissao::senha_abre(
                                                &fechadura,
                                                senha.as_deref(),
                                            )
                                        },
                                    )
                                    .await;
                                    if certa {
                                        server
                                            .occupancy
                                            .lock()
                                            .await
                                            .senhas
                                            .perdoar(session.person, id, Instant::now());
                                    }
                                    certa
                                } else {
                                    tracing::warn!(
                                        person = %session.person, voice_room = %id,
                                        "senhas erradas demais: a sala recusa até a certa"
                                    );
                                    false
                                }
                            }
                            _ => crate::admissao::senha_abre(&fechadura, password.as_deref()),
                        };
                        if !liberado {
                            escrever!(&ServerMessage::Alert {
                                severity: AlertSeverity::Warning,
                                reason: AlertReason::VoiceRoomEntryRefused,
                                operator_text: None,
                            }).await?;
                            continue;
                        }
                        // O teto que quem hospeda declarou, lido agora e não
                        // guardado: `ManageVoiceRooms` pode tê-lo mudado desde
                        // que esta conexão recebeu a lista das salas, e um teto
                        // lido no aperto de mão seria o teto de antes.
                        //
                        // Uma sala que sumiu do banco entre a conferência da
                        // senha e esta linha não é recusada aqui por falta de
                        // teto: `voice_room_liberado` acima já recusa a sala
                        // inexistente, e é dela que sai a frase certa.
                        let teto = {
                            let db = server.persistence.lock().await;
                            crate::persistence::channels::Channels::new(&db)
                                .voice_rooms()
                                .ok()
                                .and_then(|salas| {
                                    salas.into_iter().find(|sala| sala.id == id).map(|sala| sala.limit)
                                })
                        };
                        let Some(teto) = teto else {
                            escrever!(&ServerMessage::Alert {
                                severity: AlertSeverity::Warning,
                                reason: AlertReason::VoiceRoomEntryRefused,
                                operator_text: None,
                            }).await?;
                            continue;
                        };
                        if !assentar(server, voice_rooms, session, &outbound_tx, &tela_tx, id, Some(teto)).await? {
                            // Recusado pelo teto. `current_voice_room` **não**
                            // se mexe: esta conexão continua onde estava, e o
                            // motivo vai por um alerta próprio para o cliente
                            // poder desfazer o assento que ele já tinha dado a
                            // si mesmo — ver `Room::apply`, braço `Alert`.
                            escrever!(&ServerMessage::Alert {
                                severity: AlertSeverity::Warning,
                                reason: AlertReason::VoiceRoomFull,
                                operator_text: None,
                            }).await?;
                            continue;
                        }
                        current_voice_room = Some(id);
                        midia.entrou(current_voice_room);
                    }
                    ClientMessage::LeaveVoiceRoom => {
                        // Pela mesma `desassentar` do fim da conexão. Era a
                        // quinta cópia desta contabilidade, e uma cópia que não
                        // confere a sessão deixa a conexão velha de alguém tirar
                        // da sala a conexão nova dele.
                        // Chamada **sempre**, e não só quando esta conexão se
                        // lembra de uma sala. Antes deste conserto a saída era
                        // incondicional e por isso corrigia qualquer dessincronia
                        // entre o que a conexão lembra e o que o servidor tem;
                        // pô-la dentro do `if` teria trocado um defeito de sessão
                        // por uma saída que só limpa quando já está tudo certo.
                        let sala = current_voice_room.take();
                        midia.entrou(current_voice_room);
                        desassentar(server, voice_rooms, session, Saida::Sala(sala)).await;
                    }
                    ClientMessage::JoinChannel { channel } => {
                        // **Assinar é ser servido, então assinar é conferido.**
                        //
                        // Este braço aceitava qualquer número. A conferência de
                        // verdade é a da difusão, que é lida a cada evento; esta
                        // aqui é o que torna a recusa *visível* — sem ela, quem
                        // não pode ler um canal o abre, não recebe nada e lê
                        // isso como o produto travado. O defeito desta casa é o
                        // produto saber e não contar.
                        if !pode_ler_canal(server, session.person, channel).await {
                            recusar(&mut send, session.protocol_version, session.person, "JoinChannel").await?;
                            continue;
                        }
                        if !channels.contains(&channel) {
                            channels.push(channel);
                        }
                    }
                    ClientMessage::SendMessage { channel, body, replies_to, client_message_id } => {
                        // specs/08-seguranca.md: verified here, always.
                        //
                        // **Agora, e por canal.** `session.may_write` era o
                        // valor do aperto de mão, calculado uma vez e
                        // consultado para sempre: revogar a escrita de quem já
                        // estava conectado não fazia nada até a pessoa
                        // reconectar (R08). Ele continua existindo, para o que
                        // a casca desenha, e deixou de ser a autoridade aqui.
                        //
                        // **E o canal é conferido antes de enfileirar** (R04).
                        // O lote do escritor é uma transação só; um destino
                        // inexistente cai na chave estrangeira e, antes do
                        // conserto do `append_batch`, levava consigo as
                        // mensagens válidas de todas as outras pessoas do
                        // mesmo lote. Conferir aqui é não deixar o caso chegar
                        // lá — e a recusa volta identificada, com a chave que
                        // esta pessoa escolheu, em vez de um alerta que não
                        // diz de qual mensagem fala.
                        //
                        // **E a mensagem respondida é deste canal** (0.19, como
                        // no anexo): um `replies_to` de outro canal pendurava a
                        // resposta numa conversa que a pessoa talvez nem leia,
                        // e um que não existe só caía na chave estrangeira
                        // dentro do lote. A recusa é a de permissão, a mesma
                        // para os dois casos: outra palavra diria quais ids
                        // existem.
                        //
                        // **E num servidor cego, só um envelope cego** (ADR
                        // 0076): um corpo em claro é recusado com
                        // `ServidorCego` e nada é gravado.
                        let recusa = if !crate::cego::corpo_aceito(server, &body) {
                            Some(MessageRefusal::ServidorCego)
                        } else {
                            let mut guarda = server.persistence.lock().await;
                            if !crate::autorizacao::canal_existe(&guarda, channel)
                                .unwrap_or(false)
                            {
                                Some(MessageRefusal::NoSuchChannel)
                            } else if !crate::autorizacao::pode_no_canal(
                                &guarda,
                                session.person,
                                channel,
                                crate::autorizacao::Acesso::Escrita,
                            )
                            .unwrap_or(false)
                                || replies_to.is_some_and(|pai| {
                                !Messages::new(&mut guarda)
                                    .one(pai)
                                    .ok()
                                    .flatten()
                                    .is_some_and(|pai| pai.channel == channel)
                            }) {
                                Some(MessageRefusal::PermissionDenied)
                            } else {
                                None
                            }
                        };
                        if let Some(reason) = recusa {
                            tracing::warn!(
                                person = %session.person, %channel, ?reason,
                                "mensagem recusada antes de entrar no lote"
                            );
                            let aviso = ServerMessage::MessageRejected {
                                channel,
                                client_message_id,
                                reason,
                            };
                            if entende_a_mensagem(&aviso, session.protocol_version) {
                                escrever!(&aviso).await?;
                            } else {
                                // Um par que não conhece a variante recebe o
                                // que ele conhece. Sem isto, calar a variante
                                // nova seria calar a recusa inteira para ele.
                                escrever!(&ServerMessage::Alert {
                                    severity: AlertSeverity::Warning,
                                    reason: AlertReason::PermissionDenied,
                                    operator_text: None,
                                }).await?;
                            }
                            continue;
                        }
                        // Queued, not confirmed. The broadcast after the commit
                        // is what tells anybody it happened.
                        // Contada antes de postar: o anúncio pode sair antes
                        // de esta linha voltar, mas a sessão só o lê na volta
                        // seguinte do laço.
                        no_ar.insert(client_message_id);
                        server.post(PendingMessage {
                            channel,
                            author: session.person,
                            author_nickname: apelido_de_agora.clone(),
                            body,
                            replies_to,
                            client_message_id: Some(client_message_id),
                        }).await?;
                    }
                    ClientMessage::FetchHistory { channel, cursor, limit } => {
                        // R01, o caminho pelo qual o defeito foi reproduzido:
                        // este braço atendia direto, sem perguntar nada a
                        // PERMISSIONS. Uma conta autenticada cujo papel havia
                        // sido tirado recebia a conversa inteira.
                        if !pode_ler_canal(server, session.person, channel).await {
                            recusar(&mut send, session.protocol_version, session.person, "FetchHistory").await?;
                            continue;
                        }
                        let page = {
                            let mut guard = server.persistence.lock().await;
                            let messages = Messages::new(&mut guard);
                            messages.history(
                                channel,
                                cursor,
                                if limit == 0 { DEFAULT_PAGE } else { limit },
                            )?
                        };
                        // **A editada volta marcada**, sem campo novo no fio. O
                        // `MessageReceived` não diz se a mensagem foi editada
                        // (campo novo em mensagem que existe é proibido,
                        // ADR 0058), então atrás da página vai um
                        // `MessageEdited` para cada uma que tem `edited_at`:
                        // a variante é do 9, todo par a lê, e quem a recebe
                        // marca «editada» como marcaria uma edição ao vivo.
                        // Sem isto a marca só existia para quem estava
                        // olhando na hora da edição.
                        let editadas: Vec<ServerMessage> = page
                            .iter()
                            .rev()
                            .filter(|stored| stored.edited_at.is_some())
                            .map(|stored| ServerMessage::MessageEdited {
                                channel: stored.channel,
                                id: stored.id,
                                body: stored.body.clone(),
                            })
                            .collect();
                        // Oldest first on the wire, so a client can append.
                        for stored in page.into_iter().rev() {
                            escrever!(&ServerMessage::MessageReceived {
                                channel: stored.channel,
                                id: stored.id,
                                author: stored.author,
                                at_seconds: stored.created_at,
                                author_nickname: stored.author_nickname,
                                body: stored.body,
                                replies_to: stored.replies_to,
                                client_message_id: stored.client_message_id,
                                attachment: stored.attachment,
                            }).await?;
                        }
                        for editada in &editadas {
                            escrever!(editada).await?;
                        }
                    }
                    ClientMessage::Ping { timestamp } => {
                        escrever!(&ServerMessage::Pong { timestamp }).await?;
                    }
                    // The roster shows all three (specs/07-estetica.md).
                    // Ignoring them, as this did, made every mute local-only:
                    // the marker existed and could never light up.
                    ClientMessage::SetMuted(on) => {
                        muted = on;
                        announce(server, session, &AnnouncedState {
                            muted,
                            total_isolation,
                            speaking: midia.falando(inicio),
                            presence,
                            signal: last_ratio,
                        }).await;
                    }
                    ClientMessage::SetTotalIsolation(on) => {
                        total_isolation = on;
                        announce(server, session, &AnnouncedState {
                            muted,
                            total_isolation,
                            speaking: midia.falando(inicio),
                            presence,
                            signal: last_ratio,
                        }).await;
                    }
                    ClientMessage::SetPresence(
                        announced @ (Presence::Available | Presence::Away
                                     | Presence::DoNotDisturb),
                    ) => {
                        presence = announced;
                        announce(server, session, &AnnouncedState {
                            muted,
                            total_isolation,
                            speaking: midia.falando(inicio),
                            presence,
                            signal: last_ratio,
                        }).await;
                    }
                    // ---- rooms, made by whoever hosts ----
                    //
                    // The permission is read **now**, from PERMISSIONS, and not
                    // from anything the handshake cached. `may_speak` and
                    // `may_write` are cached because they are consulted per
                    // audio frame and per message; these four are consulted
                    // once in a while, and a Comandante who revoked somebody's
                    // ManageVoiceRooms a minute ago should not have to wait for that
                    // person to reconnect before it means anything.
                    //
                    // Denial answers with `PermissionDenied` rather than
                    // silence. specs/08-seguranca.md makes the server the
                    // security and the hidden button the convenience — but a
                    // refusal nobody is told about is indistinguishable from a
                    // server that is broken.
                    ClientMessage::CreateVoiceRoom { name, limit, channel } => {
                        if !pode(server, session.person, Permission::ManageVoiceRooms).await {
                            recusar(&mut send, session.protocol_version, session.person, "CreateVoiceRoom").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).create_voice_room(&name, limit, channel)
                        };
                        match feito {
                            Ok(voice_room) => {
                                tracing::info!(person = %session.person, voice_room = %voice_room.id, "voice room created");
                                let _ = server.events.send(Event::VoiceRoomCreated { voice_room });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::CreateChannel { name } => {
                        if !pode(server, session.person, Permission::ManageVoiceRooms).await {
                            recusar(&mut send, session.protocol_version, session.person, "CreateChannel").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).create_channel(&name)
                        };
                        match feito {
                            Ok(channel) => {
                                tracing::info!(person = %session.person, channel = %channel.id, "channel created");
                                let _ = server.events.send(Event::ChannelCreated { channel });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::RenameVoiceRoom { voice_room: id, name } => {
                        if !pode(server, session.person, Permission::ManageVoiceRooms).await {
                            recusar(&mut send, session.protocol_version, session.person, "RenameVoiceRoom").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).rename_voice_room(id, &name)
                        };
                        match feito {
                            Ok(name) => {
                                let _ = server.events.send(Event::VoiceRoomRenamed { voice_room: id, name });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::RenameChannel { channel: id, name } => {
                        if !pode(server, session.person, Permission::ManageVoiceRooms).await {
                            recusar(&mut send, session.protocol_version, session.person, "RenameChannel").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).rename_channel(id, &name)
                        };
                        match feito {
                            Ok(name) => {
                                let _ = server.events.send(Event::ChannelRenamed { channel: id, name });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }

                    // ---- what the server calls itself ----
                    //
                    // `AdministerServer`, and not the `ManageVoiceRooms` of the four
                    // room verbs above. `specs/04-servidor-seele.md` calls
                    // `gerenciar_voice_rooms` "criar e configurar voice_rooms" and
                    // `administrar_server` "todo o resto sobre o servidor": the
                    // name and the picture of the server itself are not a room,
                    // and somebody trusted to build rooms is not thereby the
                    // person whose server it is.
                    //
                    // Read from PERMISSIONS **now**, like every verb here and for
                    // the same reason. Denial answers, because a refusal nobody
                    // is told about is indistinguishable from a server that is
                    // broken.
                    //
                    // Committed **before** it is announced, like a message and
                    // unlike nothing else here: the bus carries what the
                    // database already holds, so a server that is renamed and
                    // then loses power comes back with the name everybody was
                    // told about.
                    ClientMessage::RenameServer { name } => {
                        if !pode(server, session.person, Permission::AdministerServer).await {
                            recusar(&mut send, session.protocol_version, session.person, "RenameServer").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            crate::persistence::aparencia::definir_nome(&guard, &name)
                        };
                        match feito {
                            Ok(name) => {
                                tracing::info!(by = %session.person, %name, "the server was renamed");
                                let _ = server.events.send(Event::ServerRenamed { name });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::SetNickname { name } => {
                        // Sem permissão, e sem conferir formato: `frame::read`
                        // já recusou o quadro se o nome estivesse vazio ou
                        // passasse de `MAX_NICKNAME_LEN`.
                        //
                        // A unicidade é do banco, e quem a confere é o
                        // `rename` — o mesmo que a entrada usa quando alguém
                        // volta com outro nome. Duas rotas, uma função: é o
                        // que impede uma delas de esquecer a conferência.
                        let feito = {
                            let guard = server.persistence.lock().await;
                            crate::permissions::Permissions::new(&guard)
                                .rename(session.person, &name)
                        };
                        match feito {
                            Ok(()) => {
                                // O nome desta sessão anda junto: ele é o que
                                // vai no `author_nickname` de tudo que ela
                                // publicar daqui em diante, e deixá-lo para
                                // trás faria as mensagens seguintes saírem com
                                // o nome antigo.
                                let name = { let guard = server.persistence.lock().await;
                                    Permissions::new(&guard).person(session.person)?.nickname };
                                server.presentes.lock().await.renomear(session.person, &name);
                                server.occupancy.lock().await.renomear(session.person, &name);
                                apelido_de_agora.clone_from(&name);
                                tracing::info!(
                                    person = %session.person,
                                    "somebody changed their name"
                                );
                                let _ = server.events.send(Event::PersonRenamed {
                                    person: session.person,
                                    nickname: name,
                                });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::SetPersonIcon { icon } => {
                        // **Sem permissão, e é a diferença para o ícone do
                        // servidor.** Aquele muda o que todo mundo vê do
                        // servidor e exige `AdministerServer`; este muda o que
                        // todo mundo vê de quem mandou, e a linha escrita é a
                        // de `session.person` e nenhuma outra. Não há terceiro
                        // envolvido, então não há permissão a conferir.
                        //
                        // O formato não é conferido aqui pela mesma razão que o
                        // do servidor: `frame::read` já recusou o quadro se
                        // aqueles bytes não fossem um PNG dentro do teto, e uma
                        // segunda regra neste arquivo seria a que ficaria para
                        // trás da primeira.
                        let feito = {
                            let guard = server.persistence.lock().await;
                            crate::persistence::definir_icone_da_pessoa(
                                &guard,
                                session.person,
                                icon.as_deref(),
                            )
                        };
                        match feito {
                            Ok(()) => {
                                tracing::info!(
                                    person = %session.person,
                                    bytes = icon.as_ref().map_or(0, Vec::len),
                                    "somebody changed their picture"
                                );
                                let _ = server.events.send(Event::PersonIconChanged {
                                    person: session.person,
                                    icon,
                                });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::SetServerIcon { icon } => {
                        if !pode(server, session.person, Permission::AdministerServer).await {
                            recusar(&mut send, session.protocol_version, session.person, "SetServerIcon").await?;
                            continue;
                        }
                        // Nada confere o formato aqui. `frame::read` já recusou
                        // o quadro se estes bytes não fossem um PNG dentro do
                        // teto — `seele_proto::control::check_icon` —, e uma
                        // segunda regra neste arquivo seria a que ficaria para
                        // trás da primeira.
                        // O ícone animado que valia (protocolo 18): ele vale
                        // pelo PNG, e trocar o PNG pode calá-lo ou acendê-lo
                        // (`perfis::imagens::icone_png_mudou`).
                        let feito = {
                            let guard = server.persistence.lock().await;
                            let antes = crate::persistence::aparencia::icone_animado(&guard)
                                .unwrap_or_default();
                            crate::persistence::aparencia::definir_icone(&guard, icon.as_deref())
                                .map(|()| antes)
                        };
                        match feito {
                            Ok(animado_antes) => {
                                tracing::info!(
                                    by = %session.person,
                                    bytes = icon.as_ref().map_or(0, Vec::len),
                                    "the server changed its icon"
                                );
                                let tirado = icon.is_none();
                                let _ = server.events.send(Event::ServerIconChanged { icon });
                                if let Err(erro) =
                                    crate::perfis::imagens::icone_png_mudou(server, animado_antes, tirado).await
                                {
                                    tracing::warn!(%erro, "o ícone animado não acompanhou o ícone");
                                }
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    // O banner (protocolo 18). Pôr é pelo fluxo de imagem
                    // (`EnviarAoBanner`, em `perfis::imagens`); tirar é este
                    // verbo. Um par que negociou menos não o conhece; se
                    // mandar assim mesmo, é ignorado e dito no log.
                    m @ ClientMessage::RemoveServerBanner
                        if session.protocol_version < seele_proto::vocabulario::desde_do_cliente(&m) =>
                    {
                        tracing::warn!(
                            person = %session.person,
                            versao = session.protocol_version,
                            "um RemoveServerBanner de um par que não negociou o 18: ignorado"
                        );
                    }
                    ClientMessage::RemoveServerBanner => {
                        if !pode(server, session.person, Permission::AdministerServer).await {
                            recusar(&mut send, session.protocol_version, session.person, "RemoveServerBanner").await?;
                            continue;
                        }
                        match crate::perfis::imagens::tirar_banner(server).await {
                            Ok(()) => {
                                tracing::info!(by = %session.person, "the server took its banner down");
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    // **O dono mostra ou esconde a aparência pública**
                    // (protocolo 20, ADR 0080). Um par que negociou menos não
                    // conhece o verbo; se mandar assim mesmo, é ignorado.
                    m @ ClientMessage::DefinirAparenciaPublica { .. }
                        if session.protocol_version < seele_proto::vocabulario::desde_do_cliente(&m) =>
                    {
                        tracing::warn!(
                            person = %session.person,
                            versao = session.protocol_version,
                            "um DefinirAparenciaPublica de um par que não negociou o 20: ignorado"
                        );
                    }
                    ClientMessage::DefinirAparenciaPublica { publica } => {
                        if !pode(server, session.person, Permission::AdministerServer).await {
                            recusar(&mut send, session.protocol_version, session.person, "DefinirAparenciaPublica").await?;
                            continue;
                        }
                        let gravado = {
                            let guard = server.persistence.lock().await;
                            crate::persistence::aparencia::definir_aparencia_publica(&guard, publica)
                        };
                        match gravado {
                            Ok(()) => {
                                tracing::info!(by = %session.person, publica, "a aparência pública do servidor mudou");
                                let _ = server.events.send(Event::AparenciaPublicaDefinida { publica });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    // **O dono muda os MODs à distância** (protocolo 19). Um par
                    // que negociou menos não conhece o verbo; se mandar assim
                    // mesmo, é ignorado e dito no log.
                    m @ ClientMessage::DefinirConjuntoDeMods { .. }
                        if session.protocol_version < seele_proto::vocabulario::desde_do_cliente(&m) =>
                    {
                        tracing::warn!(
                            person = %session.person,
                            versao = session.protocol_version,
                            "um DefinirConjuntoDeMods de um par que não negociou o 19: ignorado"
                        );
                    }
                    ClientMessage::DefinirConjuntoDeMods { ligados, base } => {
                        // **Só o dono declarado** (`--proprietario`, ADR 0064),
                        // pela impressão provada no aperto de mão: a regra que
                        // deixa o dono entrar sem o segredo. Um cargo com
                        // «gerenciar mods» não basta: mudar o conjunto derruba
                        // todo mundo e decide o que roda nesta máquina.
                        let dono = {
                            let guard = server.persistence.lock().await;
                            crate::cargos::efetivas(&guard, session.person)
                                .is_ok_and(|efetivas| efetivas.proprietario)
                        };
                        if !dono {
                            tracing::warn!(person = %session.person, "um DefinirConjuntoDeMods de quem não é o dono: recusado");
                            escrever!(&ServerMessage::ConjuntoDeModsRecusado {
                                motivo: seele_proto::conjunto_de_mods::RecusaDoConjunto::NaoEODono,
                                mod_id: String::new(),
                                atual: String::new(),
                            }).await?;
                            continue;
                        }
                        // Numa tarefa própria: a busca no catálogo pode levar
                        // segundos, e este laço não para por ela. A resposta
                        // volta pela fila de avisos, que só este laço escreve.
                        tracing::info!(by = %session.person, mods = ligados.len(), "o dono pediu outro conjunto de MODs");
                        tokio::spawn(crate::mods::a_distancia::atender(
                            Arc::clone(server),
                            ligados,
                            base,
                            avisos_tx.clone(),
                        ));
                    }
                    // **O selo do perfil** (protocolo 18). Sem campo de pessoa:
                    // o selo é o de quem está na sessão, como o perfil. O
                    // servidor não confere a assinatura (quem vê confere); ele
                    // só recusa, calado, o que diz ser de outra identidade, e
                    // guarda na memória (`Server::selos`). Uma mudança vai a
                    // todos; publicar o mesmo de novo não difunde nada.
                    m @ ClientMessage::PublicarSelo { .. }
                        if session.protocol_version < seele_proto::vocabulario::desde_do_cliente(&m) =>
                    {
                        tracing::warn!(
                            person = %session.person,
                            versao = session.protocol_version,
                            "um PublicarSelo de um par que não negociou o 18: ignorado"
                        );
                    }
                    ClientMessage::PublicarSelo { selo } => {
                        let identidade = {
                            let guard = server.persistence.lock().await;
                            crate::persistence::cego::identidade(&guard, session.person)
                        };
                        if let Some(mudou) = crate::selos::publicar(server, session.person, selo, identidade) {
                            let _ = server.events.send(mudou);
                        }
                    }

                    // ---- moderation ----
                    //
                    // `specs/04-servidor-seele.md` names the four permissions
                    // and migration 1 seeds them on the Comandante and the
                    // Operador; until now nothing on the wire could ask for
                    // any of them, so the app's `EJETAR PLUG DO OPERADOR` sat
                    // drawn and disabled with nothing to call.
                    //
                    // Read from PERMISSIONS **now**, like the four room verbs
                    // above and for the same reason: an operator whose Kick was
                    // revoked a minute ago should not keep it until the next
                    // reconnection. And denial answers, because a refusal
                    // nobody is told about is indistinguishable from a server
                    // that is broken.
                    ClientMessage::KickPerson { person: alvo } => {
                        if !moderavel(server, session.person, alvo, Permission::Kick).await {
                            recusar(&mut send, session.protocol_version, session.person, "KickPerson").await?;
                            continue;
                        }
                        tracing::info!(by = %session.person, %alvo, "kicked");
                        // The target's own session does the disconnecting. It
                        // owns its stream and its cleanup, and reaching into
                        // another connection from here would need a second way
                        // to find one — see the note on `Event::SessionEnded`.
                        let _ = server.events.send(Event::SessionEnded {
                            person: alvo,
                            reason: DisconnectReason::Kicked,
                        });
                        // Num servidor cego, quem é expulso fica fora das
                        // chaves novas (gravado no banco, até voltar por
                        // convite) e a chave gira sem ele (ADR 0076).
                        crate::cego::expulsar(server, alvo).await;
                    }
                    ClientMessage::BanPerson { person: alvo, reason, expires_at } => {
                        // Banning yourself locks a server whose only Comandante
                        // is you, and there is no verb to undo it from outside.
                        if alvo == session.person
                            || !moderavel(server, session.person, alvo, Permission::Ban).await
                        {
                            recusar(&mut send, session.protocol_version, session.person, "BanPerson").await?;
                            continue;
                        }
                        // PERMISSIONS checks the permission again inside `ban`.
                        // Not redundant on purpose: the check above is what
                        // produces the enumerated refusal a client can read,
                        // and the one in there is what no future caller can
                        // forget. specs/08-seguranca.md asks for the second.
                        let gravado = {
                            let guard = server.persistence.lock().await;
                            Permissions::new(&guard).ban(
                                alvo,
                                session.person,
                                motivo_guardado(server, reason.as_deref()),
                                expires_at,
                            )
                        };
                        match gravado {
                            Ok(()) => {
                                tracing::info!(by = %session.person, %alvo, ?expires_at, "banned");
                                // A ban that let the offender stay until they
                                // chose to leave would do nothing about what
                                // prompted it. The handshake refuses them from
                                // here on; this is the session they are in now.
                                let _ = server.events.send(Event::SessionEnded {
                                    person: alvo,
                                    reason: DisconnectReason::Banned,
                                });
                                // E deixa de ser membro para quem fica: o
                                // FORA DO AR (D-fio-4) não mostra banido.
                                if manda_a_lista_de_membros(server) {
                                    let _ =
                                        server.events.send(Event::MembroBanido { person: alvo });
                                }
                                // Num servidor cego, quem sai do grupo gira a
                                // chave (ADR 0076).
                                crate::cego::girar(server, alvo).await;
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::RemoveMessage { message: id } => {
                        // The permission is worded "delete somebody **else's**
                        // message", so an author taking back their own does not
                        // need it — a server where fixing your own typo needs an
                        // operator is a server where people ask an operator
                        // about typos.
                        let alvo = {
                            let mut guard = server.persistence.lock().await;
                            Messages::new(&mut guard).one(id).ok().flatten()
                        };
                        let Some(alvo) = alvo else {
                            // Already gone, or never there. Answered rather
                            // than ignored: a removal that silently does
                            // nothing looks exactly like one that worked.
                            nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(MensagemNaoExiste)).await?;
                            continue;
                        };
                        let seu = alvo.author == session.person;
                        // **Apagar a mensagem de outra pessoa é moderar**, e
                        // moderar tem duas perguntas além da permissão
                        // global — as mesmas de `Kick` e `Ban`.
                        //
                        // A primeira é o canal: quem não lê o canal da
                        // mensagem não a vê, e apagá-la às cegas é a
                        // moderação que a restrição do canal existe para
                        // impedir. A resposta é a de uma mensagem que não
                        // existe, a mesma de cima, para que a diferença não
                        // diga a quem não lê quais ids há lá dentro.
                        //
                        // A segunda é a hierarquia (`moderavel`): `RemoveMessage`
                        // não dá a um Operador a mensagem de quem está acima
                        // dele. A própria mensagem fica de fora das duas, como
                        // sempre ficou.
                        if !seu && !pode_ler_canal(server, session.person, alvo.channel).await {
                            nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(MensagemNaoExiste)).await?;
                            continue;
                        }
                        if !seu && !moderavel(server, session.person, alvo.author, Permission::RemoveMessage).await {
                            recusar(&mut send, session.protocol_version, session.person, "RemoveMessage").await?;
                            continue;
                        }
                        // Soft in PERSISTENCE, gone on screen — and the two are one
                        // decision, not two. `Messages::remove` clears the body
                        // and stamps `deleted_at`; `history` filters those out
                        // and `Room::apply` drops the channel. So the message
                        // **disappears** for everybody, and what survives is a
                        // row that keeps replies pointing at it from dangling
                        // and keeps an operator able to answer "what was
                        // removed and by whom". A visible "removed by operator"
                        // stub was the alternative, and it preserves the
                        // disruption along with the fact of it.
                        let feito = {
                            let mut guard = server.persistence.lock().await;
                            Messages::new(&mut guard).remove(id)
                        };
                        match feito {
                            Ok(()) => {
                                tracing::info!(by = %session.person, %id, own = seu, "message removed");
                                // The Channel comes from the stored row, never
                                // from the asker: the channel the client filled in
                                // is the channel the client can fill in wrong, and
                                // it would aim somebody else's announcement.
                                let _ = server.events.send(Event::MessageRemoved {
                                    channel: alvo.channel,
                                    id,
                                });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    // **Editar a própria mensagem** (protocolo 13).
                    //
                    // As recusas, na ordem em que são perguntadas, e cada uma
                    // com a resposta que não conta o que a pessoa não pode
                    // saber:
                    //
                    // 1. a mensagem não existe, ou foi apagada: `NaoExiste`;
                    // 2. quem pede não lê o canal dela: `NaoExiste` também,
                    //    como no `RemoveMessage` — outra palavra diria a quem
                    //    não lê quais ids há lá dentro;
                    // 3. a mensagem é de outra pessoa: `PermissionDenied`.
                    //    Editar não é moderar, e nem quem administra edita o
                    //    que outro escreveu (`Messages::edit`);
                    // 4. a pessoa já não escreve neste canal: a mesma
                    //    `PermissionDenied`. Quem teve a escrita tirada não
                    //    continua falando pelas mensagens antigas.
                    //
                    // O corpo já veio conferido contra o teto do `SendMessage`
                    // (`Validate`, na leitura do quadro).
                    ClientMessage::EditMessage { id, body } => {
                        let alvo = {
                            let mut guard = server.persistence.lock().await;
                            Messages::new(&mut guard).one(id).ok().flatten()
                        };
                        let Some(alvo) = alvo else {
                            nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(MensagemNaoExiste)).await?;
                            continue;
                        };
                        if !pode_ler_canal(server, session.person, alvo.channel).await {
                            nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(MensagemNaoExiste)).await?;
                            continue;
                        }
                        let escreve = {
                            let guard = server.persistence.lock().await;
                            crate::autorizacao::pode_no_canal(
                                &guard,
                                session.person,
                                alvo.channel,
                                crate::autorizacao::Acesso::Escrita,
                            )
                            .unwrap_or(false)
                        };
                        if alvo.author != session.person || !escreve {
                            recusar(&mut send, session.protocol_version, session.person, "EditMessage").await?;
                            continue;
                        }
                        // **Num servidor cego, a edição também chega cifrada**
                        // (ADR 0076), e um corpo em claro não é gravado. Uma
                        // edição não tem chave de quem escreveu: a recusa vai
                        // com a chave zero, que nenhuma mensagem nova usa.
                        if !crate::cego::corpo_aceito(server, &body) {
                            tracing::warn!(person = %session.person, %id, "edição em claro num servidor cego, recusada");
                            let aviso = ServerMessage::MessageRejected {
                                channel: alvo.channel,
                                client_message_id: ClientMessageId(0),
                                reason: MessageRefusal::ServidorCego,
                            };
                            if entende_a_mensagem(&aviso, session.protocol_version) {
                                escrever!(&aviso).await?;
                            }
                            continue;
                        }
                        let feito = {
                            let mut guard = server.persistence.lock().await;
                            Messages::new(&mut guard).edit(id, session.person, &body)
                        };
                        match feito {
                            Ok(gravada) => {
                                tracing::info!(by = %session.person, %id, "message edited");
                                // O canal e o corpo saem da linha gravada, e
                                // não do pedido: é o que o histórico vai
                                // devolver a quem chegar depois.
                                let _ = server.events.send(Event::MessageEdited {
                                    channel: gravada.channel,
                                    id,
                                    body: gravada.body,
                                });
                            }
                            // Apagada entre a leitura e a gravação, ou de outra
                            // pessoa (`Messages::edit` confere de novo).
                            Err(erro) => match erro.downcast_ref::<crate::persistence::messages::MessageRefusal>() {
                                Some(crate::persistence::messages::MessageRefusal::NotFound) => {
                                    nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(MensagemNaoExiste)).await?;
                                }
                                Some(crate::persistence::messages::MessageRefusal::NotTheAuthor) => {
                                    recusar(&mut send, session.protocol_version, session.person, "EditMessage").await?;
                                }
                                None => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                            },
                        }
                    }
                    // **Desbanir** (protocolo 13): a permissão e a hierarquia
                    // do `BanPerson`. Quem não pode banir uma pessoa não pode
                    // desfazer o banimento que alguém acima pôs nela.
                    ClientMessage::UnbanPerson { person: alvo } => {
                        if alvo == session.person
                            || !moderavel(server, session.person, alvo, Permission::Ban).await
                        {
                            recusar(&mut send, session.protocol_version, session.person, "UnbanPerson").await?;
                            continue;
                        }
                        let (feito, membro, banidos) = {
                            let guard = server.persistence.lock().await;
                            let permissions = Permissions::new(&guard);
                            let feito = permissions.unban(alvo, session.person);
                            let membro = permissions.person(alvo).ok().map(|pessoa| {
                                seele_proto::control::Membro {
                                    id: pessoa.id,
                                    nickname: pessoa.nickname,
                                }
                            });
                            (feito, membro, permissions.banidos())
                        };
                        match feito {
                            Ok(true) => {
                                tracing::info!(by = %session.person, %alvo, "unbanned");
                                // **Voltou a ser membro**, para todo mundo: o
                                // `MembroBanido` a tirou do FORA DO AR de quem
                                // estava na sala, e sem isto ela só voltaria
                                // para quem reconectasse. A variante é a de
                                // uma conta nova, do 9: quem a recebe põe a
                                // pessoa na lista de membros, e é isso que
                                // aconteceu.
                                if manda_a_lista_de_membros(server) {
                                    if let Some(membro) = membro {
                                        let _ = server.events.send(Event::MembroNovo { membro });
                                    }
                                }
                                // E quem pediu recebe a lista como ficou.
                                match banidos {
                                    Ok(banidos) => {
                                        let banidos = banidos_sem_motivo_no_cego(server, banidos);
                                        for parte in partes_dos_banidos(banidos) {
                                            if entende_a_mensagem(&parte, session.protocol_version) {
                                                escrever!(&parte).await?;
                                            }
                                        }
                                    }
                                    Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                                }
                            }
                            // Não havia banimento valendo: respondido, e não
                            // ignorado, como o `RemoveMessage` do que já sumiu.
                            Ok(false) => {
                                nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(BanimentoNaoExiste)).await?;
                            }
                            Err(erro) if matches!(
                                erro.downcast_ref::<crate::permissions::Refusal>(),
                                Some(crate::permissions::Refusal::PermissionDenied)
                            ) => {
                                recusar(&mut send, session.protocol_version, session.person, "UnbanPerson").await?;
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    // **A lista de banidos** (protocolo 13), só para quem pode
                    // banir: o motivo é o registro de quem modera, e não é de
                    // quem só conversa.
                    ClientMessage::ListBans => {
                        if !pode(server, session.person, Permission::Ban).await {
                            recusar(&mut send, session.protocol_version, session.person, "ListBans").await?;
                            continue;
                        }
                        let banidos = {
                            let guard = server.persistence.lock().await;
                            Permissions::new(&guard).banidos()
                        };
                        match banidos {
                            Ok(banidos) => {
                                let banidos = banidos_sem_motivo_no_cego(server, banidos);
                                for parte in partes_dos_banidos(banidos) {
                                    // Um par que negociou menos que o 13 não
                                    // conhece a variante, e não a recebe.
                                    if entende_a_mensagem(&parte, session.protocol_version) {
                                        escrever!(&parte).await?;
                                    }
                                }
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::MovePerson { person: alvo, voice_room: destino } => {
                        if !moderavel(server, session.person, alvo, Permission::MovePerson).await {
                            recusar(&mut send, session.protocol_version, session.person, "MovePerson").await?;
                            continue;
                        }
                        // **Mover troca de sala quem já está numa.** Quem está
                        // fora de toda sala não é posto numa: entrar abre o
                        // microfone, e isso é escolha da pessoa. A causa é a que
                        // o fio tem mais perto: a pessoa não está mais onde quem
                        // pediu a viu.
                        if server.occupancy.lock().await.sessao_da_chamada(alvo).is_none() {
                            nao_deu(
                                &mut send,
                                session.protocol_version,
                                pedido,
                                &ForaDeSala.into(),
                            )
                            .await?;
                            continue;
                        }
                        tracing::info!(by = %session.person, %alvo, voice_room = %destino, "moved");
                        let _ = server.events.send(Event::PersonMoved {
                            person: alvo,
                            voice_room: destino,
                        });
                    }

                    // ---- unmaking a room ----
                    //
                    // `AdministerServer`, and not the `ManageVoiceRooms` the four
                    // room verbs above use. Creating and renaming are mistakes
                    // one survives; this is the one room verb that ends
                    // somebody else's writing, and no screen of this product
                    // brings it back. `specs/04-servidor-seele.md` calls
                    // `gerenciar_voice_rooms` "criar e configurar voice_rooms" and
                    // `administrar_server` "todo o resto sobre o servidor";
                    // destroying every message six people wrote is not
                    // configuration. Read now, from PERMISSIONS, like all the
                    // others.
                    ClientMessage::DeleteVoiceRoom { voice_room: id } => {
                        if !pode(server, session.person, Permission::AdministerServer).await {
                            recusar(&mut send, session.protocol_version, session.person, "DeleteVoiceRoom").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).delete_voice_room(id)
                        };
                        match feito {
                            Ok(()) => {
                                tracing::info!(by = %session.person, voice_room = %id, "voice room destroyed");
                                // A transmissão morre com a sala, e antes do
                                // aviso de que a sala morreu: quem está
                                // desenhando a tela para de desenhá-la porque
                                // ela acabou, e não porque o cômodo sumiu de
                                // baixo dela.
                                // Uma por transmissão: a sala pode ter mais de
                                // uma em curso, e um aviso só deixaria as outras
                                // desenhadas para sempre na tela de quem assiste.
                                for screen in server.telas.lock().await.encerrar_voice_room(id) {
                                    // A transmissão inteira acabou: solta o par
                                    // de **todos** os espectadores dela, e não
                                    // o de um só.
                                    server.pares.lock().await.a_transmissao_acabou(screen);
                                    let _ = server.events.send(Event::ScreenShareStopped {
                                        voice_room: id,
                                        screen,
                                    });
                                }
                                let _ = server.events.send(Event::VoiceRoomDeleted { voice_room: id });
                            }
                            // The only refusal here with a sentence of its own.
                            // Everything else a write can fail with is the
                            // database's business and goes to the operator's log.
                            Err(erro) if erro.downcast_ref::<LastVoiceRoom>().is_some() => {
                                escrever!(&ServerMessage::Alert {
                                    severity: AlertSeverity::Warning,
                                    reason: AlertReason::LastVoiceRoom,
                                    operator_text: None,
                                }).await?;
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    ClientMessage::DeleteChannel { channel: id } => {
                        if !pode(server, session.person, Permission::AdministerServer).await {
                            recusar(&mut send, session.protocol_version, session.person, "DeleteChannel").await?;
                            continue;
                        }
                        let feito = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).delete_channel(id)
                        };
                        match feito {
                            Ok(()) => {
                                tracing::info!(by = %session.person, channel = %id, "channel destroyed");
                                let _ = server.events.send(Event::ChannelDeleted { channel: id });
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }
                    // A read, answered straight down this connection rather
                    // than over the bus: it is nobody else's business how heavy
                    // the channel looked to the person about to be asked whether
                    // they mean it.
                    //
                    // No global permission. Answering tells a person how much is in
                    // a Channel they may already read, and refusing would only mean
                    // the confirmation they are shown is the vaguer one.
                    //
                    // **"They may already read" é a condição, e é conferida.** O
                    // peso de um canal fechado (quantas mensagens, de quantas
                    // pessoas, desde quando) é conteúdo dele. Quem não o lê
                    // recebe a resposta de um canal que não existe — a mesma,
                    // para que a diferença não diga quais canais há.
                    ClientMessage::WeighChannel { channel: id } => {
                        if !pode_ler_canal(server, session.person, id).await {
                            nao_deu(&mut send, session.protocol_version, pedido, &anyhow::Error::new(crate::persistence::channels::NoSuchChannel)).await?;
                            continue;
                        }
                        let pesado = {
                            let guard = server.persistence.lock().await;
                            Channels::new(&guard).weigh_channel(id)
                        };
                        match pesado {
                            Ok(peso) => {
                                escrever!(&ServerMessage::ChannelWeighed {
                                    channel: id,
                                    messages: peso.messages,
                                    authors: peso.authors,
                                    oldest_at_seconds: peso.oldest_at_seconds,
                                }).await?;
                            }
                            Err(erro) => nao_deu(&mut send, session.protocol_version, pedido, &erro).await?,
                        }
                    }

                    // ---- attachments ----
                    //
                    // Only the download crosses control, and only as an ask:
                    // ADR 0027 puts the bytes on a stream of their own in both
                    // directions. Sending is not here at all, because a sender
                    // opens its own stream — see the `accept_uni` task above.
                    ClientMessage::FetchAttachment { attachment } => {
                        // ReadChannel and nothing more: a file hanging off a
                        // message somebody may read is part of that message,
                        // and `Permission::AttachFile` is about putting bytes
                        // on somebody's disk rather than about looking at them.
                        //
                        // **Do canal de onde o arquivo pendura**, e não a
                        // permissão global sozinha. Um anexo é parte de uma
                        // mensagem, a mensagem é de um canal, e conferir só a
                        // permissão geral entregava o arquivo de um canal que
                        // esta pessoa não pode ler — a metade do R01 que sobra
                        // depois de consertar o histórico.
                        //
                        // Anexo que não existe e anexo de canal fechado dão a
                        // **mesma** resposta, `NotFound`, e é deliberado: a
                        // variante já diz as duas coisas por escrito, e separar
                        // as respostas deixaria alguém enumerar o que existe
                        // num canal que ele não pode abrir.
                        let canal_do_arquivo = {
                            let guarda = server.persistence.lock().await;
                            crate::autorizacao::canal_do_anexo(&guarda, attachment)
                                .unwrap_or(None)
                        };
                        let liberado = match canal_do_arquivo {
                            Some(canal) => pode_ler_canal(server, session.person, canal).await,
                            None => false,
                        };
                        if !liberado {
                            escrever!(&ServerMessage::AttachmentUnavailable {
                                attachment,
                                reason: AttachmentRefusal::NotFound,
                            }).await?;
                            continue;
                        }
                        let Some(anexos) = server.anexos.clone() else {
                            escrever!(&ServerMessage::AttachmentUnavailable {
                                attachment,
                                reason: AttachmentRefusal::Unavailable,
                            }).await?;
                            continue;
                        };
                        // In a task of its own, so that a twenty-megabyte
                        // download does not stop this loop from reading the
                        // next control frame. That is the entire point of the
                        // stream being separate, and doing the write here would
                        // hand it back.
                        let para_fora = connection.clone();
                        let contexto = Arc::clone(server);
                        let avisos = avisos_tx.clone();
                        // O número negociado: o fluxo da entrega é lido por
                        // quem negociou, e não por quem fala o desta build.
                        let versao = session.protocol_version;
                        tokio::spawn(async move {
                            match crate::transfer::deliver(
                                &anexos, &contexto, &para_fora, attachment, versao,
                            ).await {
                                Ok(Ok(bytes)) => {
                                    tracing::debug!(%attachment, bytes, "attachment delivered");
                                }
                                Ok(Err(reason)) => {
                                    let _ = avisos.send(ServerMessage::AttachmentUnavailable {
                                        attachment,
                                        reason,
                                    }).await;
                                }
                                Err(erro) => {
                                    tracing::warn!(%attachment, %erro, "attachment delivery failed");
                                    let _ = avisos.send(ServerMessage::AttachmentUnavailable {
                                        attachment,
                                        reason: AttachmentRefusal::Unavailable,
                                    }).await;
                                }
                            }
                        });
                    }

                    // ---- compartilhamento de tela ----
                    //
                    // Só o controle passa aqui. Os quadros vão num fluxo
                    // unidirecional QUIC aberto por quem compartilha, e o §3.1
                    // da spec do recurso é a razão medida: `send_datagram` põe
                    // voz e vídeo na mesma fila FIFO, e
                    // `spikes/tela-no-transporte` viu 16,1% da voz perdida com
                    // o buffer padrão e 98,1% com o buffer pequeno.
                    ClientMessage::StartScreenShare => {
                        // Sentado antes de transmitir. Uma sala de voz vindo de quem
                        // pergunta é uma sala de voz que quem pergunta aponta para
                        // outro lugar, então a mensagem não o carrega e a
                        // resposta é a sala onde a pessoa está.
                        //
                        // `PermissionDenied` é a recusa mais próxima que existe
                        // enumerada, e ela não diz a verdade inteira: a pessoa
                        // **pode**, só não está em sala nenhuma. Um
                        // `NotInVoiceRoom` falta em `AlertReason`, e não foi
                        // acrescentado aqui porque `seele-proto` é de outro
                        // dono nesta rodada — está no relatório. Enquanto isso,
                        // recusar com a frase errada continua sendo melhor que
                        // recusar em silêncio, que é indistinguível de um servidor
                        // quebrado.
                        let Some(voice_room) = current_voice_room else {
                            recusar(&mut send, session.protocol_version, session.person, "StartScreenShare fora de voice room")
                                .await?;
                            continue;
                        };
                        // A mesma permissão da voz, e nenhuma nova: quem não
                        // pode transmitir mídia nesta sala não passa a poder
                        // transmitindo-a como imagem. `specs/08-seguranca.md`:
                        // verificado no servidor, sempre.
                        // Pela permissão de compartilhar, lida agora (os cargos),
                        // e não pelo `may_speak` do aperto de mão.
                        if !crate::cargos::pode(&*server.persistence.lock().await, session.person, Permission::ShareScreen) {
                            recusar(&mut send, session.protocol_version, session.person, "StartScreenShare").await?;
                            continue;
                        }
                        let screen = registry.issue_screen();
                        // **O registro não recusa mais.** A vaga deixou de ser
                        // uma por sala: quem diz que uma transmissão a mais não
                        // cabe é o encaminhador, que mede a subida de quem
                        // hospeda e conta as cópias — e diz isso com
                        // `AlemDoQueOHospedeiroCarrega`, que é uma frase, e não
                        // com `ScreenShareTaken`, que era «alguém chegou antes».
                        // Conferida a sessão, e a vaga de tela é a última escrita
                        // desta família que sobrescrevia em vez de conferir: um
                        // `StartScreenShare` atrasado da conexão velha tomaria a
                        // vaga da nova e anunciaria o fim da tela que a nova
                        // acabou de abrir. Ver
                        // `crate::server::comecar_a_tela_da_conexao_vigente`.
                        // A conexão da chamada, lida antes e solta: com a
                        // mesma conta em dois aparelhos, quem abre a tela é o
                        // da chamada, e não o que conectou por último.
                        let da_chamada =
                            server.occupancy.lock().await.sessao_da_chamada(session.person);
                        let presentes = server.presentes.lock().await;
                        let abertura = crate::server::comecar_a_tela_da_conexao_vigente(
                            &presentes,
                            da_chamada,
                            &mut *server.telas.lock().await,
                            voice_room,
                            session.person,
                            session.id,
                            screen,
                        );
                        drop(presentes);
                        let substituida = match abertura {
                            crate::server::AberturaDeTela::Aberta { substituida } => substituida,
                            // Nada escrito, nada anunciado. Também nada recusado
                            // a quem pediu: quem pediu é uma conexão que esta
                            // pessoa já abandonou, e a resposta iria para uma
                            // ponta que ninguém está lendo. Contado no mesmo
                            // lugar em que o resto do guarda se conta.
                            crate::server::AberturaDeTela::DeConexaoVelha => {
                                server.desassentamentos.conexao_velha();
                                tracing::info!(
                                    person = %session.person,
                                    sessao = %session.id,
                                    "uma conexão velha pediu para transmitir a tela depois de esta pessoa já ter voltado por outra; a vaga da conexão nova ficou onde estava"
                                );
                                continue;
                            }
                        };
                        // A tela que esta pessoa já transmitia aqui acabou de ser
                        // trocada por esta — e quem assiste precisa ouvir isso.
                        // O cliente funde aditivamente: sem o fim da antiga, o
                        // cabeçalho dela fica desenhado para sempre, prometendo
                        // um fluxo que já não tem de onde vir. É o caso do
                        // `StartScreenShare` depois de reconectar, em que a vaga
                        // troca de sessão sem passar por `parar`.
                        if let Some(velha) = substituida {
                            let _ = server.events.send(Event::ScreenShareStopped {
                                voice_room,
                                screen: velha,
                            });
                        }
                        let _ = server.events.send(Event::ScreenShareStarted {
                            voice_room,
                            person: session.person,
                            screen,
                        });
                    }
                    ClientMessage::WatchScreen { screen }
                    | ClientMessage::UnwatchScreen { screen } => {
                        // **A tela pedida tem de ser uma das desta sala**, e a
                        // conferência é a mesma do quadro-chave: sem ela, um id
                        // inventado seria um jeito de assinar a transmissão de
                        // outra sala — e a cópia sairia da subida de quem
                        // hospeda sem ninguém daquela sala ter pedido.
                        //
                        // **Quem compartilha vem junto da conferência**, e não
                        // numa segunda busca: `Pares::escolher` precisa saber
                        // quem é o dono para nunca o escolher para servir a
                        // própria tela, e procurá-lo de novo mais abaixo seria
                        // uma segunda leitura do mesmo registro, com o mutex
                        // solto no meio, podendo discordar da primeira.
                        let dono = match current_voice_room {
                            Some(voice_room) => server
                                .telas
                                .lock()
                                .await
                                .em(voice_room)
                                .into_iter()
                                .find(|(_, corrente)| *corrente == screen)
                                .map(|(quem, _)| quem),
                            None => None,
                        };
                        if let (Some(dono), Some(voice_room)) = (dono, current_voice_room) {
                            let assistir =
                                matches!(message, ClientMessage::WatchScreen { .. });
                            // **A nuvem primeiro** (ADR 0075): quem assiste e
                            // quem transmite estão os dois na nuvem, e então a
                            // assinatura é dela e o cano de quem hospeda não
                            // abre — e fecha, se a sala o abriu sozinha. Largar
                            // vai sempre aos dois: a nuvem esquece o pedido, e
                            // o cano de hoje fecha abaixo.
                            let pela_nuvem = match &server.nuvem {
                                Some(nuvem) => {
                                    nuvem.assistir(session.id, screen, dono, assistir);
                                    assistir && nuvem.assiste_pela_nuvem(session.id, dono).await
                                }
                                None => false,
                            };
                            if pela_nuvem {
                                // E a sala não o liga sozinha depois, numa
                                // geração da nuvem (N14): o pedido pode chegar
                                // antes de o fluxo de quem transmite abrir.
                                let _ = voice_rooms
                                    .of(voice_room)
                                    .await
                                    .send(VoiceRoomCommand::TelaPelaNuvem {
                                        person: session.person,
                                        screen,
                                    })
                                    .await;
                                telas_pedidas.insert(screen);
                                continue;
                            }
                            // **O caminho entre pares é perguntado antes do
                            // cano do servidor**, e é o ponto inteiro da malha:
                            // quando um par assume, esta cópia não sai desta
                            // máquina. Quando não há par — ninguém emprestando,
                            // ninguém com identidade declarada, todo mundo já
                            // servindo —, nada muda em relação a antes desta
                            // onda existir, que é o que «a malha é alívio,
                            // nunca dependência» quer dizer no código.
                            let pelo_par = assistir
                                && apontar_um_par(
                                    server,
                                    voice_rooms,
                                    screen,
                                    voice_room,
                                    dono,
                                    session.person,
                                )
                                .await;
                            let comando = if assistir && !pelo_par {
                                VoiceRoomCommand::TelaAssistir {
                                    person: session.person,
                                    screen,
                                    anunciada_por: Some(dono),
                                }
                            } else {
                                // **Desligado, e não «não ligado».** Quem entra
                                // numa sala com uma transmissão só já entra
                                // ligado nela (`VoiceRoom::tela_abriu`), então
                                // um par que assume encontra o cano do servidor
                                // **já aberto** para esta pessoa. Sem esta
                                // linha o servidor continuaria subindo a cópia
                                // que o par acabou de assumir, e a malha não
                                // teria aliviado nada — que é exatamente o
                                // defeito indistinguível de sucesso se ninguém
                                // olhar de onde os bytes vieram.
                                VoiceRoomCommand::TelaParouDeAssistir {
                                    person: session.person,
                                    screen,
                                }
                            };
                            // O resultado é descartado como nos outros
                            // comandos de sala: a sala que sumiu entre a
                            // conferência e o envio já não tem transmissão para
                            // assistir, e não há o que dizer a quem pediu.
                            let _ = voice_rooms.of(voice_room).await.send(comando).await;
                            // O registro do pedido, e é contra ele que o
                            // braço de `ParFalhou` confere se ainda há o que
                            // reabrir. Escrito depois da conferência da tela:
                            // um `ScreenId` que não é desta sala nunca entra.
                            if assistir {
                                telas_pedidas.insert(screen);
                            } else {
                                telas_pedidas.remove(&screen);
                            }
                            if !assistir {
                                // **O fim bom do repasse, e ele também solta o
                                // par.** Enquanto só `ParFalhou` chamava
                                // `desapontou`, um repasse que terminasse bem
                                // deixava a nomeação de pé e `ja_servindo`
                                // contava aquele par como ocupado pelo resto
                                // da sessão do daemon — com o cliente dele já
                                // tendo devolvido a vaga.
                                //
                                // **Só a nomeação de quem pediu para sair.** A
                                // mesma tela pode estar sendo repassada a outra
                                // pessoa por outro par, e aquele par continua
                                // ocupado.
                                server
                                    .pares
                                    .lock()
                                    .await
                                    .desapontou(screen, session.person);
                            }
                        }
                    }
                    ClientMessage::StopScreenShare => {
                        let parada = match current_voice_room {
                            Some(voice_room) => {
                                server.telas.lock().await.parar(
                                    voice_room,
                                    session.person,
                                    session.id,
                                )
                            }
                            None => None,
                        };
                        if let (Some(voice_room), Some(screen)) = (current_voice_room, parada) {
                            // A transmissão acabou: não há repasse dela para
                            // ninguém, e todo par que a servia volta à fila.
                            server.pares.lock().await.a_transmissao_acabou(screen);
                            let _ = server.events.send(Event::ScreenShareStopped { voice_room, screen });
                        }
                    }
                    ClientMessage::RequestKeyFrame { screen } => {
                        // Conferido contra o registro, e não repassado ao
                        // acaso: um `ScreenId` inventado seria uma maneira de
                        // pedir quadro-chave a quem transmite em outra sala, e
                        // §3.3 conta o que um quadro-chave custa — 65 KiB em
                        // 1080p, 446 ms do orçamento inteiro. Um pedido que
                        // atravessasse salas seria amplificação de graça.
                        let em_curso = match current_voice_room {
                            Some(voice_room) => server.telas.lock().await.em(voice_room),
                            None => Vec::new(),
                        };
                        // A tela pedida tem de ser **uma das** desta sala. Com
                        // mais de uma transmissão a conferência deixou de ser
                        // «é a da sala» e passou a ser «está entre as da sala» —
                        // e afrouxá-la para «existe em algum lugar» reabriria o
                        // pedido que atravessa salas, que é a amplificação que
                        // este trecho existe para impedir.
                        if let Some((sharer, _)) =
                            em_curso.into_iter().find(|(_, corrente)| *corrente == screen)
                        {
                            let _ = server.events.send(Event::KeyFrameRequested {
                                screen,
                                person: session.person,
                                sharer,
                            });
                        }
                    }

                    ClientMessage::MidiaLigada => {
                        if midia_rtp.is_none() {
                            let (sessao, leitura) =
                                crate::midia::MidiaDaSessao::ligar(&connection);
                            tarefas_da_midia.push(AbortaAoSair(tokio::spawn(
                                crate::midia::ler(
                                    leitura,
                                    sessao.clone(),
                                    Arc::clone(server),
                                    session.person,
                                ),
                            )));
                            let _ = saida_por_midia.set(sessao.saida(
                                Arc::clone(server),
                                session.person,
                                avisos_tx.clone(),
                            ));
                            midia_rtp = Some(sessao);
                            tracing::info!(person = %session.person, "a mídia RTP desta sessão foi ligada");
                        }
                    }

                    ClientMessage::TelaPorMidia { abertura } => {
                        // **Quem transmite pela nuvem** (ADR 0075): a abertura
                        // é da nuvem, que a leva a quem assina a tela, e a
                        // entrada RTP até quem hospeda não abre. Vale sem
                        // `MidiaLigada`: a página não tem mídia com quem
                        // hospeda e transmite pela nuvem do mesmo jeito.
                        //
                        // E para quem assiste pelo caminho de hoje (os membros
                        // antigos) a transmissão abre na sala como qualquer
                        // outra, com a entrada que a ponte de quem hospeda
                        // alimenta com o que decifra da nuvem. Sem ninguém
                        // antigo assistindo, nada chega a ela.
                        let na_nuvem = match &server.nuvem {
                            Some(nuvem) if nuvem.na_nuvem(session.id).await => Some(nuvem),
                            _ => None,
                        };
                        // Uma geração nova troca a entrada: a anterior vê o
                        // fim e diz à sala que fechou, e só então a nova abre —
                        // a mesma ordem de dois canais `u` seguidos.
                        let entrada = if let Some(nuvem) = na_nuvem {
                            nuvem.abertura(session.id, abertura);
                            let Ok((cabecalho, _)) =
                                seele_proto::screen::ScreenHeader::decode(&abertura)
                            else {
                                continue;
                            };
                            crate::midia::EntradaPorMidia::da_nuvem(
                                nuvem.tela_da_ponte(session.person),
                                server.events.clone(),
                                cabecalho.screen,
                                session.person,
                            )
                        } else {
                            // Só quem ligou a mídia (`MidiaLigada`) chega aqui
                            // com ela. De um par que não ligou, a transmissão
                            // não tem por onde subir: fica no registro.
                            let Some(midia) = midia_rtp.as_ref() else {
                                tracing::warn!(
                                    person = %session.person,
                                    "um par sem a mídia ligada abriu uma transmissão por RTP; ignorada"
                                );
                                continue;
                            };
                            midia.abrir_entrada()
                        };
                        let contexto = Arc::clone(server);
                        let salas = Arc::clone(voice_rooms);
                        let avisos = avisos_tx.clone();
                        let pessoa = session.person;
                        let sessao = session.id;
                        let (vez, anterior) = GeracaoDaTela::trocar(&geracao_da_tela);
                        tokio::spawn(async move {
                            let parar = vez.depois_de(anterior).await;
                            if let Err(erro) = encaminhar_tela(
                                &contexto,
                                &salas,
                                pessoa,
                                sessao,
                                &avisos,
                                abertura,
                                FonteDaTela::Midia(entrada),
                                parar,
                            )
                            .await
                            {
                                tracing::debug!(%pessoa, %erro, "a tela por RTP terminou");
                            }
                        });
                    }

                    // **O cliente relata a própria recepção** (protocolo 13):
                    // a perda e o jitter da voz que chega a ele, que este
                    // servidor não tem como medir. Entra no sinal **desta**
                    // sessão e de nenhuma outra — o relato é de quem manda
                    // sobre si. A forma, a validade e a conta são de
                    // `crate::sinal`; a frequência já foi julgada pelo `vigia`
                    // acima, antes de este braço rodar.
                    ClientMessage::RelatoDeRecepcao(relato) => {
                        if let Err(motivo) = sinal.relatou(relato, std::time::Instant::now()) {
                            // Ignorado, e a sessão segue. Dito uma vez por
                            // sessão: um cliente defeituoso relata a cada
                            // segundo, e o registro não é lugar para isso.
                            relatos_recusados = relatos_recusados.saturating_add(1);
                            if relatos_recusados == 1 {
                                tracing::warn!(
                                    person = %session.person,
                                    ?motivo,
                                    ?relato,
                                    "relato de recepção fora da faixa, ignorado: o sinal \
                                     desta pessoa segue sem ele"
                                );
                            }
                        }
                    }

                    ClientMessage::EmprestarSubida {
                        consentimento,
                        impressao,
                        locais,
                    } => {
                        // O público **não** vem do cliente: `locais` é o que ele
                        // afirma sobre a própria rede, mas o único endereço em
                        // que este servidor pode confiar é o de onde a conexão
                        // realmente veio. Um público que o cliente inventasse
                        // seria um endereço para o qual outra pessoa discaria
                        // sem saber que está confiando na palavra de um
                        // estranho.
                        let publico = connection.remote_address();
                        // Os dois valores viajam como vieram, sem tradução —
                        // achado do fix round 1 da Task 8. `impressao` e
                        // `locais` não significam mais "eu empresto"; significam
                        // "eu sou esta pessoa, alcançável aqui" e sobrevivem a
                        // `emprestando: false`. É `Pares::escolher`, não
                        // `Pares::declarou`, quem decide quem serve — ver o doc
                        // de `crate::pares`.
                        tracing::info!(
                            person = %session.person,
                            %publico,
                            empresta_conexao = consentimento.empresta_conexao(),
                            pares_que_atende = consentimento.pares_que_atende,
                            assiste_por_par = consentimento.assiste_por_par,
                            "declaração de consentimento no caminho entre pares"
                        );
                        // **A declaração nova desfaz o que ela revoga, e as
                        // duas coisas são um ato só.** Enquanto ela valesse
                        // apenas para a escolha seguinte, baixar o teto — ou o
                        // interruptor de emprestar ir a zero — não desligaria
                        // nada do que já está no ar: a pessoa continuaria
                        // subindo a cópia que acabou de dizer que não quer mais
                        // subir, e o único aviso seria a conta de internet
                        // dela. Vale igual para o outro lado: quem retira o
                        // consentimento de assistir por par deixa de ter o
                        // próprio endereço valendo, e o repasse que existe por
                        // causa daquele endereço tem de acabar.
                        let encerrar = server.pares.lock().await.declarou(
                            session.person,
                            id_da_conexao,
                            consentimento,
                            impressao,
                            locais,
                            publico,
                        );
                        devolver_ao_servidor(server, voice_rooms, &encerrar).await;
                    }
                    ClientMessage::ParFalhou { screen, motivo } => {
                        // O rastro fica mesmo quando não há o que fazer: quem
                        // investigar um par que nunca serve ninguém precisa
                        // achar aqui todo relato que chegou, não só os que
                        // mudaram algum estado.
                        tracing::info!(
                            person = %session.person,
                            %screen,
                            ?motivo,
                            "par relatado como falho no caminho entre pares"
                        );
                        // **`session.person` é quem relatou — a vítima, nunca
                        // quem falhou.** Achado do fix round 2: a primeira
                        // versão chamava `saiu(session.person)`, e uma
                        // `ImpressaoNaoBate` — que só prova que ALGUÉM
                        // enganou quem relata — apagava a identidade de quem
                        // relata pela sessão inteira, porque nada a
                        // redeclara. `ParFalhou` carrega só `screen` de
                        // propósito: quem relata nunca soube a identidade de
                        // quem o enganou, só que a imagem parou.
                        //
                        // **A decisão em si é função pura** —
                        // `crate::pares::quem_desacreditar` — achado do fix
                        // round 3: o teste que o round 2 escreveu exercitava
                        // `apontou`/`quem_foi_apontado` isolados, nunca este
                        // braço, e o revisor reintroduziu
                        // `saiu(session.person)` aqui sem que os 361 testes
                        // do `seele-server` tropeçassem. Extraída, a decisão
                        // é testável sem sessão nenhuma, e este braço só
                        // executa o que ela decidiu.
                        let mut pares = server.pares.lock().await;
                        // **Resolvido contra a nomeação de quem relata.** A
                        // mesma tela pode ter nomeação para vários
                        // espectadores, por pares diferentes; sem
                        // `session.person` na pergunta, um `ImpressaoNaoBate`
                        // desacreditaria o par de outra pessoa.
                        let apontado = pares.quem_foi_apontado(screen, session.person);
                        match crate::pares::quem_desacreditar(motivo, apontado) {
                            Some(quem) => pares.desacreditar(quem),
                            // Sem nomeação guardada — `apontar_um_par` (Task
                            // 10) já chama `Pares::apontou` antes de mandar
                            // `SirvaTelaPara`/`AssistaTelaPor`, então este
                            // ramo é a corrida, não a regra: um `ParFalhou`
                            // que chegue antes da nomeação, ou depois de ela
                            // já ter sido substituída por outra transmissão.
                            // Sem saber quem foi apontado, não há quem
                            // desacreditar; ficar quieto é mais seguro do que
                            // adivinhar.
                            None if motivo == MotivoDeFalhaDePar::ImpressaoNaoBate => {
                                tracing::debug!(
                                    %screen,
                                    "ImpressaoNaoBate relatado sem nomeação guardada para a transmissão"
                                );
                            }
                            None => {}
                        }
                        // A nomeação morre com o relato, **seja qual for o
                        // motivo**. `desacreditar` já apaga as nomeações de
                        // quem apagou; esta linha cobre os quatro motivos de
                        // rotina, em que ninguém é desacreditado e a nomeação
                        // ficaria de pé apontando um par que já não serve —
                        // e um `ParFalhou` seguinte resolveria contra ela.
                        pares.desapontou(screen, session.person);
                        drop(pares);
                        // **E o servidor assume.** É a metade que faz a
                        // promessa da spec de 05/09 valer — *«ninguém perde
                        // imagem por causa da máquina de outra pessoa»* —, e
                        // ela não é opcional: quem relata está sem cano nenhum
                        // desde que o par foi apontado (ver o braço de
                        // `WatchScreen`), então sem esta linha o relato seria
                        // um aviso que não conserta nada e a tela ficaria
                        // parada para sempre.
                        //
                        // `TelaAssistir` põe a pessoa na fila do próximo
                        // quadro-chave, e não no meio do fluxo: entrar num byte
                        // qualquer desloca o enquadramento para sempre.
                        //
                        // **Mas só para quem ainda quer esta tela**, e é a
                        // regressão que o conserto do fim limpo criou: depois
                        // dele, **todo** fim de fluxo de par vira `ParFalhou`,
                        // inclusive os de rotina — a contrapressão, quem
                        // empresta reconectando, quem empresta saindo da sala
                        // —, e todos acontecem com a transmissão ainda no ar.
                        // Sem esta conferência, a sequência «alguém manda
                        // `UnwatchScreen`; algum tempo depois o repasse dele
                        // termina; o relato sai» fazia o servidor **desfazer o
                        // pedido de parar**: a cópia voltava a subir daqui
                        // para uma janela fechada, que é o oposto do alívio
                        // que a malha existe para dar.
                        if !telas_pedidas.contains(&screen) {
                            tracing::info!(
                                person = %session.person,
                                %screen,
                                "um relato de par falho chegou de quem já tinha parado de \
                                 assistir esta transmissão; o cano dela não é reaberto"
                            );
                        } else if let Some(voice_room) = current_voice_room {
                            tracing::info!(
                                person = %session.person,
                                %screen,
                                %voice_room,
                                "o servidor assume a transmissão que o par deixou de servir"
                            );
                            let _ = voice_rooms
                                .of(voice_room)
                                .await
                                .send(VoiceRoomCommand::TelaAssistir {
                                    person: session.person,
                                    screen,
                                    anunciada_por: None,
                                })
                                .await;
                        }
                    }

                    // A nuvem (protocolo 15, ADR 0075): quem conduz é o ator
                    // da nuvem, e a resposta volta pelo barramento de avisos.
                    // Num servidor sem nuvem, nada: o membro nunca recebe
                    // `NuvemLigada` e segue pelo caminho de hoje. A ordem e o
                    // que chega fora dela são do ator, que ignora sem derrubar
                    // a sessão.
                    m @ (ClientMessage::NuvemPossivel
                    | ClientMessage::NuvemAbrir { .. }
                    | ClientMessage::NuvemPublicar { .. }
                    | ClientMessage::NuvemResposta { .. }
                    | ClientMessage::NuvemRecebido { .. }
                    | ClientMessage::NuvemCaiu
                    | ClientMessage::NuvemQueroPublicar) => {
                        if let Some(nuvem) = &server.nuvem {
                            nuvem.mensagem(session.id, m);
                        }
                    }

                    // O servidor cego (ADR 0076): `crate::cego` atende, e
                    // devolve o que responder a quem pediu; o que vai aos
                    // outros sai pelo barramento. Num servidor em claro, a
                    // recusa `NaoECego`.
                    m @ (ClientMessage::CegoNovaEpoca { .. }
                    | ClientMessage::CegoEntregar { .. }
                    | ClientMessage::CegoCriarConvite { .. }
                    | ClientMessage::CegoPedirRemetente
                    | ClientMessage::CegoRegistrar { .. }) => {
                        let respostas =
                            crate::cego::atender(server, session.person, com_a_chave_do_convite, m)
                                .await;
                        for resposta in &respostas {
                            if entende_a_mensagem(resposta, session.protocol_version) {
                                escrever!(resposta).await?;
                            }
                        }
                    }

                    // As reservas do importador (ADR 0077) não são mensagens: o
                    // `validate` as recusa no `decode`, e elas nunca chegam
                    // aqui. O braço existe porque o `match` é exaustivo.
                    ClientMessage::ReservadoAoImportador74
                    | ClientMessage::ReservadoAoImportador75
                    | ClientMessage::ReservadoAoImportador76
                    | ClientMessage::ReservadoAoImportador77 => {}

                    // The handshake is over. Repeating it is a protocol
                    // violation, not a re-authentication.
                    //
                    // Os dois verbos de MOD estão aqui pela mesma razão, e ela
                    // vale ser dita: o aceite é **do aperto de mão**, e não uma
                    // permissão que se concede depois. Quem já está dentro
                    // aceitou o conjunto de quando entrou; se o conjunto mudar,
                    // a sessão acaba e a pessoa lê o novo ao reconectar — ver
                    // `DisconnectReason::ModsMudaram`. Aceitar aqui seria um
                    // segundo caminho para a mesma decisão, e o segundo caminho
                    // é sempre o que esquece uma conferência.
                    ClientMessage::Response { .. }
                    | ClientMessage::Hello { .. }
                    | ClientMessage::AceitarMods { .. }
                    | ClientMessage::RecusarMods
                    // A declaração da ponte também é do aperto de mão: dizer
                    // depois que se entrou por outro caminho não muda a
                    // entrada que já aconteceu.
                    | ClientMessage::EntroPelaPonte { .. }
                    // O pedido de aparência é o primeiro quadro de uma conversa
                    // que não entra (ADR 0080): dentro da sessão, é o par que
                    // não sabe em que conversa está.
                    | ClientMessage::PedirAparencia { .. } => break,
                }
            }

            // Os dois braços de voz que ficavam aqui vivem agora na tarefa de
            // mídia, criada acima. Ver a nota lá: enquanto estavam neste
            // `select!`, uma espera do plano de controle — o mutex do SQLite,
            // ou uma escrita para um par que parou de ler — parava a voz.

            // A lista de MODs deste servidor mudou enquanto esta sessão corria.
            //
            // **O aceite vale para o conjunto que foi lido**, e quem está dentro
            // leu o de antes. ADR 0045: «um servidor que troca de MOD pergunta
            // de novo» — e perguntar aqui criaria um terceiro estado, dentro e
            // sem ter aceito o que vale agora, que ninguém sabe o que enxerga.
            // Reconectar já é um caminho que existe e que a bateria interna
            // percorre sozinha, e ele passa pelo anúncio.
            //
            // `changed()` é cancel-safe, que é o requisito para estar num
            // `select!` — ver a nota da tarefa leitora sobre o que o
            // `frame::read` custava aqui.
            //
            // Vale também para **ligar o primeiro MOD**: quem estava numa sala
            // sem MOD nenhum aceitou o conjunto vazio, e o conjunto vazio tem
            // identidade como qualquer outro. Sem isto, habilitar um MOD só
            // valeria para quem entrasse depois — e a sala inteira continuaria
            // conversando sem nunca ter lido o que passou a ser exigido.
            mudou = aviso_de_mods.changed() => {
                if mudou.is_err() {
                    // O banco foi embora, e com ele o servidor. Nada a decidir.
                    break;
                }
                // **Dormente pela mesma razão que a entrada.** Se o anúncio não
                // alcança par nenhum nesta build, esta sessão nunca foi
                // perguntada e a reconexão também não perguntaria: derrubá-la
                // seria tirar da sala quem entraria de volta no segundo
                // seguinte, sem nunca ler lista nenhuma. Ver
                // `crate::mods::anuncio::o_anuncio_alcanca_alguem`.
                if !crate::mods::anuncio::o_anuncio_alcanca_alguem(server.versao_do_anuncio) {
                    continue;
                }
                let agora = {
                    let guard = server.persistence.lock().await;
                    crate::mods::anuncio::conjunto_exigido(&guard)
                };
                // Um conjunto que não dá para anunciar é tratado como mudança:
                // esta sessão não tem mais como provar que aceitou o que o
                // servidor exige, e continuar seria admitir sem anunciar.
                let identidade_agora = match &agora {
                    Ok(conjunto) => Some(conjunto.identidade.as_str()),
                    Err(motivo) => {
                        tracing::error!(%motivo, "o conjunto de MODs deixou de poder ser anunciado");
                        None
                    }
                };
                if identidade_agora != Some(session.conjunto_aceito.as_str()) {
                    tracing::info!(
                        person = %session.person,
                        aceito = %session.conjunto_aceito,
                        "os MODs deste servidor mudaram; a sessão acaba e a pessoa lê o \
                         conjunto novo ao reconectar"
                    );
                    let motivo = if session.protocol_version >= server.versao_do_anuncio {
                        DisconnectReason::ModsMudaram
                    } else {
                        // Pela razão que `recusa_de_mod` escreve: um motivo que
                        // o par não decodifica é um fluxo de controle morto, e
                        // não um motivo.
                        DisconnectReason::Incompatible
                    };
                    // **A resposta ao dono antes da despedida** (protocolo 19):
                    // quem mudou o conjunto à distância cai também, e a
                    // resposta já está na fila (`mods::a_distancia` a põe ali
                    // com o banco travado, antes de esta leitura acima o
                    // conseguir). Escrita aqui, ela chega antes da queda, e o
                    // app grava o sim antes de voltar. Só o que já estava na
                    // fila; sem esperar por nada.
                    while let Ok(aviso) = avisos_rx.try_recv() {
                        if escrever!(&aviso).await.is_err() {
                            break;
                        }
                    }
                    let _ = frame::write_em(
                        &mut send,
                        session.protocol_version,
                        &ServerMessage::Disconnecting { reason: motivo },
                    )
                    .await;
                    // **Escrever não é entregar**, e este ramo era o único com
                    // despedida a sair sem `despedir`. Sem ele a `Connection` é
                    // recolhida no `break` e o QUIC derruba tudo, inclusive o
                    // quadro que ainda não tinha saído — a pessoa lia erro de
                    // transporte e a casca dizia «não foi possível alcançar o
                    // servidor», mandando-a procurar problema de rede enquanto a
                    // resposta era «os MODs deste servidor mudaram».
                    //
                    // Não é hipótese: era uma falha intermitente da bateria, ~8%
                    // das execuções deste ramo, e foi assim que ela apareceu —
                    // o teste lia o fluxo fechado em 0,01 s, e não um tempo
                    // esgotado. O irmão dela, a moderação, já chamava `despedir`
                    // logo abaixo, e por isso nunca falhou.
                    let _ = send.finish();
                    despedir(&connection, &mut send, b"mods changed").await;
                    break;
                }
            }

            aviso = avisos_rx.recv() => {
                // A razão de uma transferência recusada, ou de um arquivo que
                // não vem. Escrita aqui porque este é o dono do fluxo de
                // controle, e não pela tarefa que descobriu o motivo.
                let Some(aviso) = aviso else { break };
                escrever!(&aviso).await?;
            }

            event = events.recv() => {
                let event = match event {
                    Ok(event) => event,
                    // O barramento passou à frente desta sessão.
                    //
                    // Acontece quando esta sessão fica tempo demais sem voltar
                    // aqui, e há dois jeitos medidos de isso acontecer:
                    // - as escritas para este par bloqueiam — o par parou de
                    //   ler, a janela do QUIC fechou;
                    // - **o par lê, e escreve em rajada**: cada `SendMessage`
                    //   dele passa pelo cadeado de PERSISTENCE e pela fila do
                    //   escritor, e enquanto esta sessão espera ali, os lotes
                    //   dos outros anunciam mais de um anel inteiro. Medido no
                    //   lote Y da F5 (`tests/par_lento.rs`): sob carga, falantes
                    //   que nem assinam o canal foram desligados assim, com o
                    //   resto da rajada sem ler — no cliente, `SemResposta`.
                    // Enquanto isso, ninguém tira evento do barramento para esta
                    // conexão. Passado o anel, o `broadcast` descarta o mais
                    // antigo: `quantos` eventos que existiram e não existem mais
                    // **para esta conexão**, mensagens já gravadas em
                    // PERSISTENCE entre eles.
                    //
                    // Aqui havia um `let Ok(event) = event else { continue }`, e
                    // era a pendência nº 1 inteira: a sessão seguia, calada, com
                    // um buraco permanente no que aquela pessoa vê. Ninguém dos
                    // dois lados ficava sabendo, e não havia número nenhum para
                    // olhar depois.
                    //
                    // Encerrar é o conserto, e não o castigo. O buraco não tem
                    // remendo no lugar: evento não tem endereço, então o servidor
                    // não sabe dizer quais faltaram e o cliente não sabe pedir.
                    // Reconectar e buscar histórico, sim — é caminho que já
                    // existe, já testado, e é o que a bateria interna faz
                    // sozinha. O assento fica reservado pela janela de graça
                    // como em qualquer queda, então voltar não custa o lugar.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(quantos)) => {
                        server.atrasos.registrar(quantos);
                        tracing::warn!(
                            person = %session.person,
                            quantos,
                            "o barramento passou à frente desta sessão; encerrando para ela ressincronizar"
                        );
                        // Com prazo, ao contrário das outras despedidas: este é
                        // o caminho de um par que parou de ler, e escrever para
                        // quem não lê não termina nunca. Sem o prazo, o conserto
                        // trocaria uma sessão com buraco por uma sessão presa.
                        let _ = tokio::time::timeout(
                            Duration::from_secs(1),
                            frame::write_em(&mut send, session.protocol_version, &ServerMessage::Disconnecting {
                                reason: DisconnectReason::FellBehind,
                            }),
                        ).await;
                        let _ = send.finish();
                        // O quadro acima é oportunista: sem crédito, ele não sai.
                        // O código sai sempre, porque o corte não espera crédito, e
                        // quem liga o lê como o mesmo `FellBehind` (contado uma vez
                        // só se o quadro também chegou).
                        despedir_com(
                            &connection,
                            &mut send,
                            seele_proto::transport::CODIGO_FICOU_PARA_TRAS,
                            b"fell behind",
                        )
                        .await;
                        break;
                    }
                    // O barramento fechou: o servidor está indo embora. Era um
                    // `continue`, que num canal fechado é um laço quente para
                    // sempre — `recv` volta na hora, com o mesmo erro.
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                };

                // **A ligação da sala virou.** Uma sessão de convidado sem lugar
                // na ligação nova sai com `ChamadaEncerrada`, pelo braço do
                // fechamento: sem isto, ela continuaria viva e leria a ligação
                // seguinte, em que ninguém a atendeu.
                // Com lugar, nada a fazer.
                let event = match event {
                    Event::LigacaoVirou => {
                        if !perdeu_o_lugar_na_ligacao(server, ligacao) {
                            continue;
                        }
                        tracing::info!(
                            person = %session.person,
                            "sala: a ligação virou sem lugar para esta sessão; ela sai"
                        );
                        Event::ServidorEncerrando {
                            reason: DisconnectReason::ChamadaEncerrada,
                        }
                    }
                    outro => outro,
                };

                // A perda de subida da voz desta pessoa entra no sinal dela. A
                // sala já a media e só a dizia a quem fala (`translate`,
                // abaixo, continua a filtrar o relato por destinatário); o
                // sinal é o que os outros veem dela, e é agregado.
                //
                // E a subida de quem esta pessoa **ouve** — as outras da sala
                // dela — é o que se desconta da perda que o cliente dela
                // relata: o receptor não separa o que a descida dele perdeu do
                // que a subida de quem fala perdeu, e este servidor separa.
                // Fica dentro da conta do sinal desta sessão; a ninguém é dito
                // (a promessa do ADR 0036 é do `translate`, e segue valendo).
                if let Event::UplinkLoss { person, fraction, voice_room } = &event {
                    let agora = std::time::Instant::now();
                    if *person == session.person {
                        sinal.a_voz_perdeu(*fraction, agora);
                    } else if current_voice_room == Some(*voice_room) {
                        sinal.a_voz_ouvida_perdeu(*person, *fraction, agora);
                    }
                }

                // O que desta conexão o escritor anunciou deixa de estar no ar,
                // gravado ou recusado. Antes de qualquer filtro: a conta é do
                // que esta conexão mandou, e não do que ela vê.
                match &event {
                    Event::MessagePosted(message) if message.author == session.person => {
                        if let Some(chave) = message.client_message_id {
                            no_ar.remove(&chave);
                        }
                    }
                    Event::MessageRejected { author, client_message_id: Some(chave), .. }
                        if *author == session.person =>
                    {
                        no_ar.remove(chave);
                    }
                    _ => {}
                }

                // Two events are aimed at **this** connection rather than
                // forwarded by it. They are on the same bus as everything else
                // because a server has no other way for one session to reach
                // another — see the note beside `Event::SessionEnded`.
                // Quantos assistem decide **o que o cano tinha licença de
                // gastar**, e sem esse número a `Subida` não sabe distinguir «não
                // coube» de «não havia o que mandar». Aqui e não no conversor
                // evento→quadro porque aquele é síncrono e este mutex é `await`.
                //
                // Toda sessão faz isto com o mesmo valor, e é idempotente de
                // propósito: o barramento entrega o evento a todas, e escolher
                // uma delas para ser a dona seria inventar um líder onde não há.
                if let Event::ScreenViewers { quantos, .. } = &event {
                    server.subida.lock().await.assistindo(*quantos);
                }
                if matches!(event, Event::ScreenShareStopped { .. }) {
                    server.subida.lock().await.assistindo(0);
                }

                match &event {
                    // O servidor cego (ADR 0076): o aviso diz a quem vai, e
                    // perguntar se esta pessoa tem uma época é ao banco.
                    Event::Cego(aviso) => {
                        if crate::cego::e_para(server, session.person, aviso).await
                            && entende_a_mensagem(&aviso.mensagem, session.protocol_version)
                        {
                            escrever!(&aviso.mensagem).await?;
                        }
                        continue;
                    }
                    // O teto contado do ADR 0038. Entregue só a quem pode agir:
                    // quem entrou numa sala não decide nada sobre o cano da
                    // casa, e um alerta sobre banda na tela de quem não pode
                    // fazer nada a respeito é ruído com aparência de informação.
                    Event::VoiceRoomOverHostUplink {
                        precisa_bps,
                        medido_bps,
                        ..
                    } => {
                        if pode(server, session.person, Permission::AdministerServer).await {
                            escrever!(
                                &ServerMessage::Alert {
                                    severity: AlertSeverity::Warning,
                                    reason: AlertReason::VoiceRoomOverHostUplink {
                                        precisa_bps: *precisa_bps,
                                        medido_bps: *medido_bps,
                                    },
                                    operator_text: None,
                                },
                            )
                            .await?;
                        }
                        continue;
                    }
                    // A escolha do dono sobre a aparência pública (ADR 0080):
                    // só a quem administra e negociou o 20, pela razão do
                    // aviso de cima (perguntar a permissão é ao banco).
                    Event::AparenciaPublicaDefinida { publica } => {
                        let mensagem = ServerMessage::AparenciaPublicaDefinida { publica: *publica };
                        if entende_a_mensagem(&mensagem, session.protocol_version)
                            && pode(server, session.person, Permission::AdministerServer).await
                        {
                            escrever!(&mensagem).await?;
                        }
                        continue;
                    }
                    // A expulsão, endereçada a esta pessoa, e o fechamento do
                    // servidor, endereçado a todas, são o mesmo gesto: o
                    // motivo vem no evento, e o resto deste braço vale para os
                    // dois. Um segundo braço com o mesmo corpo seria uma cópia
                    // esperando ficar para trás.
                    Event::SessionEnded { reason, .. } | Event::ServidorEncerrando { reason }
                        if manda_esta_sessao_embora(&event, session.person) =>
                    {
                        let fechando = matches!(event, Event::ServidorEncerrando { .. });
                        if fechando {
                            tracing::info!(
                                person = %session.person,
                                ?reason,
                                "o servidor está encerrando; esta sessão se despede com o motivo"
                            );
                        } else {
                            tracing::info!(person = %session.person, ?reason, "session ended by an operator");
                        }
                        // Told, and then closed. `specs/02-protocolo.md` wants
                        // a specific reason and `despedir` is what makes sure
                        // it reaches the other end before the connection dies
                        // — without it the client reads a transport error and
                        // says "não foi possível alcançar o servidor", sending
                        // somebody to look for a network problem.
                        // And the seat is **not** held. The grace period exists
                        // for a train going into a tunnel; applied here it
                        // would put a kicked person straight back into the voice room
                        // they were removed from the moment they reconnected,
                        // which is the whole verb undone by a feature meant for
                        // something else.
                        //
                        // **Desocupado aqui, e não no fim da conexão.** O fim
                        // chega depois da despedida, e nesse meio-tempo o cliente
                        // expulso já reconectou e já reentrou na sala — a bateria
                        // interna dele restaura a sala em que estava. Quem ficou
                        // via a sala esvaziar por um instante só porque a sessão
                        // morrendo anunciava uma saída que já não era dela; agora
                        // a saída sai no instante da expulsão, que é quando ela
                        // de fato acontece, e com a sessão certa no anúncio.
                        //
                        // Que o cliente consiga reentrar em seguida é outro
                        // assunto, e não deste guarda. Este comentário dizia que
                        // `EnterVoiceRoom` não confere
                        // `Permission::EnterVoiceRoom`; ele passou a conferir,
                        // e o texto ficou para trás afirmando o contrário do
                        // código logo acima — ver a linha da permissão em
                        // `EnterVoiceRoom`. Um comentário que contradiz a fonte
                        // é pior que comentário nenhum: alguém o lê e reabre um
                        // conserto que já existe.
                        // Sem `if` pelo mesmo motivo do `LeaveVoiceRoom`: a
                        // mídia e a tela de quem foi expulso têm de morrer mesmo
                        // que esta conexão tenha perdido a conta da sala.
                        desassentar(server, voice_rooms, session, Saida::Sala(current_voice_room))
                            .await;
                        current_voice_room = None;
                        midia.entrou(current_voice_room);
                        let _ = frame::write_em(&mut send, session.protocol_version, &ServerMessage::Disconnecting {
                            reason: *reason,
                        }).await;
                        let _ = send.finish();
                        let motivo: &[u8] = if fechando { b"shutting down" } else { b"moderated" };
                        despedir(&connection, &mut send, motivo).await;
                        break;
                    }
                    // **Um lugar na chamada**: onde está a chamada desta conta,
                    // dito a cada conexão dela no que lhe cabe.
                    Event::ChamadaDaConta { person, sessao, voice_room, aparelho, tirada }
                        if *person == session.person =>
                    {
                        let foi_tirada = *tirada == Some(session.id);
                        if foi_tirada {
                            // O servidor já a tirou da sala, da mídia e da tela
                            // (`assentar` da outra conexão); o que falta é o
                            // que só esta tarefa guarda: a sala que ela
                            // lembra e a conta da subida.
                            current_voice_room = None;
                            midia.entrou(current_voice_room);
                        }
                        // Para a conexão que está na chamada, a resposta é
                        // «em nenhum outro aparelho»: é o que apaga uma
                        // pergunta que ela tenha recebido no começo da
                        // sessão, antes de a sala que a reconexão refaz voltar
                        // a ser dela.
                        let noutro = if *sessao == Some(session.id) { None } else { *voice_room };
                        let aviso = ServerMessage::ChamadaNoutroAparelho {
                            voice_room: noutro,
                            aparelho: if noutro.is_some() { aparelho.clone() } else { String::new() },
                            tirou_esta: foi_tirada,
                        };
                        if entende_a_mensagem(&aviso, session.protocol_version) {
                            escrever!(&aviso).await?;
                        } else if foi_tirada {
                            // **O app de antes do 20** não conhece o aviso e
                            // continua se achando na sala (sem ouvir nem ser
                            // ouvido). O que ele sabe mostrar é um aviso com
                            // texto, e a frase diz o que fazer.
                            escrever!(&ServerMessage::Alert {
                                severity: AlertSeverity::Info,
                                reason: AlertReason::OperatorNotice,
                                operator_text: Some(frase_da_chamada_tirada(aparelho)),
                            }).await?;
                        }
                        continue;
                    }
                    Event::PersonMoved { person, voice_room: destino } if *person == session.person => {
                        // A sétima porta, e a única em que o guarda não está no
                        // desmonte: este anúncio chega a **todas** as conexões
                        // desta pessoa, e respondê-lo chama `assentar`, que tira
                        // a pessoa de toda sala anterior sem conferir sessão —
                        // de propósito, para que andar de uma sala para outra não
                        // deixe membro para trás. Respondido pela conexão velha
                        // da queda silenciosa, isso desmonta a mídia e a tela da
                        // nova e a re-senta com um canal morto. Achado por
                        // revisão independente; ver
                        // [`crate::server::a_mudanca_de_sala_e_desta_conexao`].
                        //
                        // Quem prova que esta chamada continua aqui é o teste de
                        // conformidade
                        // `o_anuncio_de_mudanca_de_sala_nao_e_respondido_pela_conexao_velha`,
                        // contra um servidor de verdade: apagada a conferência,
                        // ele reprova. Houve aqui, antes dele, uma prova que lia
                        // este arquivo e cobrava a forma literal do desvio;
                        // revisão independente apontou que ela reprovaria também
                        // numa reescrita equivalente e correta, e ela saiu.
                        let e_minha = {
                            let da_chamada =
                                server.occupancy.lock().await.sessao_da_chamada(session.person);
                            let presentes = server.presentes.lock().await;
                            crate::server::a_mudanca_de_sala_e_desta_conexao(
                                &presentes,
                                da_chamada,
                                session.person,
                                session.id,
                            )
                        };
                        if !e_minha {
                            server.desassentamentos.conexao_velha();
                            tracing::info!(
                                person = %session.person,
                                sessao = %session.id,
                                "uma conexão velha recebeu a mudança de sala desta pessoa; nada foi mexido"
                            );
                            continue;
                        }
                        // Quem saiu da sala entre o pedido e este anúncio
                        // também não é posto noutra (ver `MovePerson`).
                        if current_voice_room.is_none() {
                            continue;
                        }
                        assentar(server, voice_rooms, session, &outbound_tx, &tela_tx, *destino, None).await?;
                        current_voice_room = Some(*destino);
                        midia.entrou(current_voice_room);
                        // Where the connection is now, and then that somebody put it
                        // there. Two frames because they are two different
                        // things: one is state this client has to fold in or go
                        // on speaking into the room it left, the other is a
                        // sentence only a shell knows how to write. Being moved
                        // in silence is indistinguishable from a client that
                        // lost track of where it was.
                        escrever!(&ServerMessage::MovedToVoiceRoom {
                            voice_room: *destino,
                        }).await?;
                        escrever!(&ServerMessage::Alert {
                            severity: AlertSeverity::Info,
                            reason: AlertReason::MovedByOperator,
                            operator_text: None,
                        }).await?;
                        continue;
                    }
                    // A voice room does not vanish from under the feet of the people
                    // speaking in it. The connection comes out first — the same
                    // bookkeeping `LeaveVoiceRoom` does, because it is the same
                    // thing happening without being asked for — and only then
                    // does this client hear that the room is gone.
                    //
                    // Order matters in the other direction too: `PersonLeft`
                    // goes out before `VoiceRoomDeleted` reaches anybody, so no
                    // client is ever holding a roster for a room it has already
                    // been told to forget.
                    Event::VoiceRoomDeleted { voice_room: id } if current_voice_room == Some(*id) => {
                        // A sexta cópia, agora pela mesma `desassentar`. Os
                        // quadros abaixo ficam de fora do guarda de propósito:
                        // dizer a **este** cliente que a sala acabou é verdade
                        // sobre a sala, e não sobre quem é a sessão vigente.
                        desassentar(server, voice_rooms, session, Saida::Sala(Some(*id))).await;
                        current_voice_room = None;
                        midia.entrou(current_voice_room);
                        escrever!(&ServerMessage::VoiceRoomDeleted {
                            voice_room: *id,
                        }).await?;
                        // And then the sentence. Two frames for the reason
                        // `MovedToVoiceRoom` gives: one is state this client has to
                        // fold in or go on sending voice into a room that is
                        // not there, the other is what the person should be
                        // told, and only a shell knows how to say it.
                        escrever!(&ServerMessage::Alert {
                            severity: AlertSeverity::Warning,
                            reason: AlertReason::VoiceRoomDeleted,
                            operator_text: None,
                        }).await?;
                        continue;
                    }
                    // The same for the channel this connection had open. It is
                    // dropped from `channels` here rather than left to rot: that
                    // list is what `translate` filters message traffic by, and
                    // a channel that stayed in it would make this connection the
                    // one that still asks about a room that is gone.
                    Event::ChannelDeleted { channel: id } if channels.contains(id) => {
                        channels.retain(|aberta| aberta != id);
                        escrever!(&ServerMessage::ChannelDeleted {
                            channel: *id,
                        }).await?;
                        escrever!(&ServerMessage::Alert {
                            severity: AlertSeverity::Warning,
                            reason: AlertReason::ChannelDeleted,
                            operator_text: None,
                        }).await?;
                        continue;
                    }
                    _ => {}
                }

                // **A autorização de leitura é conferida aqui, agora, para o
                // canal deste evento.**
                //
                // Antes deste conserto o guarda da difusão era `channels
                // .contains(...)` e nada mais — a lista dos canais que *esta
                // conexão pediu*. Como `JoinChannel` também não conferia nada,
                // o guarda testava a intenção de quem pedia em vez da permissão
                // de quem pediu: assinar era ser servido. Ver R01.
                //
                // Lida a cada evento, e não guardada da assinatura, porque é a
                // outra metade do R08: papel revogado tem de morder a sessão
                // que já está de pé. Uma leitura por destinatário por mensagem,
                // num servidor que a `specs/04-servidor-seele.md` dimensiona em
                // cinquenta pessoas, e as mensagens são de ritmo humano — não é
                // o caminho de quadro de áudio.
                //
                // **E a assinatura, desde o 13, é a própria permissão**
                // ([`Assinatura`]): quem pode ler o canal recebe o que se diz
                // nele sem ter mandado `JoinChannel`. A ordem das duas
                // perguntas é a de antes — a lista, que é de graça, e só
                // então o banco.
                let assinatura = Assinatura::de(&channels, session.protocol_version);
                if let Some(canal) = canal_do_evento(&event) {
                    if !assinatura.contem(canal)
                        || !pode_ler_canal(server, session.person, canal).await
                    {
                        continue;
                    }
                }
                // **O aviso de um MOD pede a permissão, e não a assinatura.** A
                // janela da MESA precisa saber que a mesa do canal 7 mudou mesmo
                // com a conversa de outro canal aberta: a assinatura é de quem
                // lê mensagens, e o aviso é de quem pode ler o canal (rascunho da
                // API 6, §7.3).
                if let Event::ModAviso { canal: Some(canal), .. } = &event {
                    if !pode_ler_canal(server, session.person, *canal).await {
                        continue;
                    }
                }
                // **O aviso à máquina é da conexão que aceitou**, e não da
                // pessoa: outra sessão dela (o navegador) não roda máquina.
                // `translate` não conhece a conexão; o filtro é aqui.
                if let Event::AvisoParaMaquina { conexao, .. } = &event {
                    if *conexao != connection.stable_id() as u64 {
                        continue;
                    }
                }
                // O pedido reenviado a uma sessão que chegou depois dele é só
                // dela: as outras já o mostraram.
                if let Event::PedidoDeMaquina { conexao: Some(conexao), .. } = &event {
                    if *conexao != connection.stable_id() as u64 {
                        continue;
                    }
                }
                if let Some(message) = translate(&event, assinatura, session.person) {
                    if entende_a_mensagem(&message, session.protocol_version) {
                        // **Um evento que não codifica é descartado, e não
                        // encerra a sessão de quem ia recebê-lo.** O conteúdo
                        // de um evento vem de outra pessoa; um `?` aqui dava a
                        // ela o poder de derrubar esta sessão com um campo
                        // fora do teto. Só o erro de validação/codificação é
                        // descartado: ele acontece antes de qualquer byte sair,
                        // então o fluxo continua inteiro. Erro de E/S e o
                        // «ficou para trás» seguem encerrando.
                        if let Err(erro) = escrever!(&message).await {
                            if !so_nao_codificou(&erro) {
                                return Err(erro);
                            }
                            tracing::warn!(
                                %erro,
                                person = %session.person,
                                "uma mensagem nascida de evento não codificou e foi descartada"
                            );
                        }
                    }
                }
                // **Os cargos mudaram e esta pessoa foi atingida**: as
                // permissões dela de novo (ADR 0064). O efeito
                // na mídia não espera por isto: ver `aplicar_os_cargos`.
                if let Event::CargosMudaram { afetadas, .. } = &event {
                    if afetadas.contains(&session.person) {
                        // A voz e a tela já foram aplicadas no servidor por
                        // quem gravou a mudança (`aplicar_os_cargos`); aqui é
                        // só o aviso, que pode atrasar sem custar segurança.
                        let suas = {
                            let db = server.persistence.lock().await;
                            crate::cargos::suas(&db, session.person)
                        };
                        match suas {
                            Ok(suas) => {
                                let mensagem = ServerMessage::SuasPermissoes(suas);
                                if entende_a_mensagem(&mensagem, session.protocol_version) {
                                    escrever!(&mensagem).await?;
                                }
                            }
                            Err(erro) => tracing::warn!(%erro, person = %session.person, "cargos: não deu para ler as permissões de quem foi atingido"),
                        }
                    }
                }
            }

            _ = telemetry.tick() => {
                // Until 0.16 the server measured RTT and loss from QUIC. Since
                // 0.17 it reads the link's `Leitura`, which has no loss (the
                // str0m SCTP does not expose it) and has RTT only once an ICE
                // check was answered (the host is full ICE since 26/10/2026).
                // What is missing goes out as `None`, «not measured», and never
                // as an invented zero. Jitter is measured at the receiver.
                let stats = connection.leitura();

                // A subida deste servidor, medida enquanto ele empurra cópias.
                //
                // Aqui e não numa tarefa própria: este tique já existe, já lê
                // `connection.stats()`, e um relógio a mais para ler o mesmo
                // contador seria uma tarefa por sessão sem nada a mostrar. Quem
                // soma sobre as conexões é a `Subida`; esta linha só entrega a
                // fatia desta.
                let andou = {
                    let mut subida = server.subida.lock().await;
                    subida.observar(
                        std::time::Instant::now(),
                        connection.stable_id() as u64,
                        stats.into(),
                    )
                };
                if let Some(bps) = andou {
                    // Difundido, e não escrito aqui: a subida é do **cano**, e
                    // as três pernas do §5.1 são calculadas em cada cliente.
                    // Mandar só para este par deixaria os outros com o número
                    // velho e a mesma sala com dois tetos diferentes.
                    let _ = server.events.send(Event::HostUplink { bps });
                    // **E as salas, que decidem com este número.**
                    //
                    // O `HostUplink` acima atravessa o fio e serve a conta que
                    // cada cliente faz. O portão que decide quem entra numa
                    // transmissão é deste lado, e ele dividia a hipótese de
                    // `caminho_do_server` enquanto a medida passava por cima
                    // dele a caminho do fio. O produto media a perna certa e
                    // não a usava onde ela decide.
                    voice_rooms.subida_medida(bps).await;
                    // **E o disco, para o arranque seguinte.**
                    //
                    // Sem isto a sonda reaprende de manhã o que mediu ontem, e
                    // o portão recomeça recusando a partir do sétimo
                    // espectador até a primeira janela ensinar de novo. Escrito
                    // aqui e não num tique próprio porque só aqui há notícia:
                    // `observar` devolve `Some` **quando a estimativa andou**,
                    // que em regime é raro.
                    //
                    // Um erro de escrita avisa e não derruba nada: o servidor
                    // continua com o número na memória, e o que se perde é a
                    // memória do próximo arranque.
                    // Com o contexto da medida: quando e em que rede. Ver
                    // `persistence::subida::lembrada_aqui`.
                    let contexto = crate::persistence::subida::Contexto {
                        medida_em: crate::persistence::subida::agora(),
                        rede: crate::persistence::subida::rede_de_agora(),
                    };
                    if let Err(erro) = crate::persistence::subida::lembrar(
                        &*server.persistence.lock().await,
                        bps,
                        &contexto,
                    ) {
                        tracing::warn!(%erro, bps, "não deu para guardar a subida medida");
                    }
                }

                // **O que o enlace não mede vai como `None`** (a Telemetry da
                // linha 2), e nunca como zero.
                let rtt_ms = stats.ida_e_volta.map(|volta| volta.as_secs_f32() * 1000.0);
                let loss_fraction = stats.fracao_de_perda_na_saida;
                // **O sinal, com tudo o que este servidor mede desta pessoa.**
                //
                // Aqui havia um `match (rtt_ms, loss_fraction)` que só
                // alimentava a conta com as duas medidas juntas, e a perda de
                // saída só existe para quem recebe RTP: todos os outros
                // ficavam no «ainda sem medida», que vale 100, para sempre.
                // Que medida entra, e quando, é de `crate::sinal`.
                let ratio = sinal.tique(&stats, std::time::Instant::now());
                last_ratio = ratio;

                escrever!(&ServerMessage::Telemetry(Telemetry {
                    rtt_ms,
                    jitter_ms: None,
                    loss_fraction,
                    subsystems: vec![
                        (Subsystem::Permissions, SubsystemHealth::Nominal),
                        (Subsystem::Media, SubsystemHealth::Nominal),
                        (Subsystem::Persistence, SubsystemHealth::Nominal),
                    ],
                })).await?;

                announce(server, session, &AnnouncedState {
                    muted,
                    total_isolation,
                    speaking: midia.falando(inicio),
                    presence,
                    signal: ratio,
                }).await;
            }
        }
    }

    // A reserva do assento da graça é do `serve`, e não daqui: ver
    // [`reservar_ao_sair`]. Aqui ela só rodava quando o laço saía pelo `break`,
    // e toda saída pelo `?` — uma escrita que falha, a vigia do FellBehind —
    // perdia o assento.
    //
    // Coming out of the occupancy — and being announced — is `serve`'s job, and
    // it happens the moment this returns. It used to happen here, which meant
    // it did not happen at all on any path that left the loop through a `?`:
    // the seat was cleared for a clean shutdown and kept for ever for a broken
    // pipe, which is the case that actually occurs. Doing it there costs the
    // few microseconds between this channel and that one, and covers every exit.

    // Dito só quando aconteceu, e uma vez.
    //
    // Zero é o normal e não merece linha nenhuma; qualquer outro número
    // significa que a voz **saiu deste servidor pela metade** para aquele cliente,
    // e que quem ouviu culpou a rede. Sem esta linha não havia como saber: a
    // recusa era descartada, e recusa de envio soa exatamente igual a perda de
    // rede — com o conserto no lado oposto.
    let recusados = midia.recusados.load(Ordering::Relaxed);
    if recusados > 0 {
        tracing::warn!(
            person = %session.person,
            recusados,
            "o transporte recusou quadros de voz para este cliente; \
             o caminho até ele não comporta o tamanho do datagrama"
        );
    }

    // Os relatos de recepção que não entraram na conta, quando a primeira
    // linha não disse tudo.
    if relatos_recusados > 1 {
        tracing::warn!(
            person = %session.person,
            total = relatos_recusados,
            "relatos de recepção fora da faixa ignorados nesta sessão"
        );
    }

    // E o que o enlace recusou ou descartou nesta conexão.
    //
    // Até a 0.16 era o `STREAM_DATA_BLOCKED` do quinn («o par parou de ler»).
    // O enlace não tem esse contador; tem os dele, e eles respondem à mesma
    // pergunta por outro lado: canais recusados, cortes por fila estourada,
    // violações do envelope, voz descartada na chegada e voz que não saiu.
    // Zero em todos é o normal e não merece linha.
    let contadores = connection.contadores();
    if o_enlace_recusou_algo(&contadores) {
        tracing::warn!(
            person = %session.person,
            canais_recusados = contadores.canais_recusados,
            cortes_por_fila = contadores.cortes_por_fila,
            violacoes = contadores.violacoes,
            voz_descartada = contadores.voz_descartada,
            voz_nao_saiu = contadores.voz_nao_saiu,
            midia_nao_saiu = contadores.midia_nao_saiu,
            midia_malformada = contadores.midia_malformada,
            tunel_descartado = contadores.tunel_descartado,
            tunel_grande_demais = contadores.tunel_grande_demais,
            "o enlace recusou ou descartou coisas desta conexão"
        );
    }

    Ok(())
}

/// Se o enlace recusou ou descartou alguma coisa desta conexão: algum dos
/// contadores **de recusa** saiu do zero.
///
/// O `maior_volume_no_sctp` fica de fora: é uma medida (o maior volume que já
/// esperou na frente da voz), e não uma recusa. Comparar a estrutura inteira
/// com a vazia fazia toda conexão que mandou um arquivo ou uma tela pelo canal
/// sair com o aviso — e com todos os números impressos em zero, porque a
/// linha só listava cinco dos campos. Um aviso que aparece sempre e não diz o
/// quê ensina a não ler o aviso.
const fn o_enlace_recusou_algo(c: &seele_enlace::Contadores) -> bool {
    c.canais_recusados
        + c.cortes_por_fila
        + c.violacoes
        + c.voz_descartada
        + c.voz_nao_saiu
        + c.midia_nao_saiu
        + c.midia_malformada
        + c.tunel_descartado
        + c.tunel_grande_demais
        > 0
}

/// O que uma saída alcança.
///
/// Duas e não quatro: ou a conexão acabou — e aí a pessoa sai de toda sala, da
/// lista de presentes e da tela —, ou ela só saiu de uma sala e a conexão segue
/// viva. Era essa distinção que as seis cópias espalhadas pelo arquivo
/// reimplementavam, cada uma esquecendo uma parte diferente.
#[derive(Debug, Clone, Copy)]
enum Saida {
    /// A conexão acabou, por despedida ou por qualquer `?` do meio do laço.
    Conexao,
    /// A pessoa saiu desta sala, e a conexão continua.
    ///
    /// `None` quando esta conexão não se lembra de sala nenhuma: a mídia, a tela
    /// e a lotação desta sessão são desmontadas do mesmo jeito, porque uma
    /// conexão que perdeu a conta de onde estava é precisamente a que pode ter
    /// deixado estado atrás.
    Sala(Option<VoiceRoomId>),
}

/// Tira esta conexão de onde ela estava, e conta a quem precisa saber.
///
/// A saída simétrica de [`assentar`], e pelo mesmo motivo: escrita seis vezes,
/// a cópia que ganha uma linha nova nunca é a sexta, e a que fica velha é a que
/// deixa alguém numa sala em que não está — ou, pior, **tira** da sala alguém
/// que está.
///
/// # O guarda, e por que ele não é um detalhe de corrida
///
/// Todo o desmonte era chaveado por `PersonId` e nunca comparava a sessão que
/// está morrendo com a que está viva. A aritmética das constantes diz o resto:
/// o cliente manda um `Ping` a cada `KEEPALIVE` (5 s) e entra na bateria interna
/// depois de três perdidos — perto de 15 s —, enquanto o servidor só desiste da
/// conexão muda em `IDLE_TIMEOUT` (20 s). Numa queda **silenciosa** — Wi-Fi
/// oscilando, máquina dormindo, NAT trocando a porta, `CONNECTION_CLOSE` perdido,
/// que é um pacote só e não é retransmitido — a conexão nova sobe **antes** de a
/// velha morrer. Não é uma corrida com probabilidade: é a ordem esperada, com
/// cerca de cinco segundos de folga.
///
/// E o estrago não voltava sozinho. `PersonLeft` e `PersonGone` não são enviados
/// para a própria pessoa (ver `translate`), então quem foi apagado continua
/// desenhando a sala como ocupada por ele; e o cliente funde os eventos de
/// maneira aditiva, sem nenhum evento que reconstrua o roster. A divergência
/// ficava de pé pelo resto da sessão de quem ficou: invisível, mudo, sem vídeo, e
/// sem nenhum sinal para quem foi apagado. É o relato de campo inteiro.
///
/// # Duas estratégias, e qual copiar
///
/// Quem escrever a próxima saída daqui precisa saber que há **duas** formas de
/// perguntar «de quem é esta conexão», e que elas não são intercambiáveis:
///
/// - **Para remover**, cada estado confere no **próprio registro** de qual
///   sessão ele é (`Occupancy::vacate_da_sessao`, `Presentes::saiu(pessoa,
///   sessão)`, `Telas` com `SessionId`, `VoiceRoomCommand::Leave` com sessão).
///   Uma sessão só apaga o que ela mesma escreveu. É o que esta função usa, e é
///   mais forte do que perguntar quem é a vigente, porque não depende de ordem
///   nenhuma — nem a de uma expulsão, em que a conexão nova já subiu quando a
///   expulsa morre.
/// - **Para escrever**, aí sim se pergunta a [`crate::server::Presentes`] se
///   esta é a sessão vigente ([`crate::server::reservar_o_assento_da_carencia`],
///   [`crate::server::comecar_a_tela_da_conexao_vigente`]). Não há registro
///   anterior para comparar: o que se está impedindo é uma conexão velha
///   **gravar** por cima da nova.
///
/// Copiar o modelo de escrita numa remoção reintroduz este defeito pelo avesso;
/// copiar o modelo de remoção numa escrita não tem contra o que comparar. O que
/// **não** se faz, nos dois casos, é uma quarta tabela só para guardar «qual
/// conexão»: uma segunda cópia da mesma contabilidade é o que produziu este
/// defeito.
async fn desassentar(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    session: &Session,
    escopo: Saida,
) {
    // **Sem pergunta central, e isso é a decisão.** A primeira versão deste
    // conserto perguntava uma vez — «esta conexão ainda é a desta pessoa?» — e
    // voltava sem fazer nada quando a resposta era não. Custava o contrário do
    // que ela queria comprar: numa expulsão, a pessoa reconecta em milissegundos
    // e a sessão expulsa morre **depois**, de modo que a pergunta central a
    // impedia de limpar **o que era dela**, e quem foi expulso continuava
    // desenhado na sala para quem ficou.
    //
    // Então o guarda não pergunta quem é a vigente: cada estado confere, no
    // próprio registro, de qual conexão ele é. Uma sessão só apaga o que ela
    // mesma escreveu — é mais forte que a pergunta central, porque não depende de
    // ordem nenhuma, e não tem como virar vazamento.
    // A mídia e a tela primeiro, como as quatro linhas soltas já faziam: elas são
    // o que a pessoa **sente** (não ouvir, não ver), e o roster é o que ela vê.
    //
    // Com a sessão na mão: a tarefa da sala confere o membro antes de tirá-lo, de
    // modo que mesmo uma pergunta respondida entre o assento da conexão nova e o
    // anúncio de presença dela não consegue tirar a nova da sala.
    voice_rooms
        .leave_everywhere(session.person, Some(session.id))
        .await;
    encerrar_telas_desta_conexao(server, voice_rooms, session.person, session.id).await;

    match escopo {
        Saida::Sala(Some(id)) => {
            // Anunciado **só quando houve o que desocupar**. Um `PersonLeft` de
            // uma saída que não aconteceu apaga da tela de todo mundo alguém que
            // está na sala, que é a metade deste defeito que mais custou.
            let desocupou =
                server
                    .occupancy
                    .lock()
                    .await
                    .vacate_da_sessao(id, session.person, session.id);
            if desocupou {
                let _ = server.events.send(Event::PersonLeft {
                    voice_room: id,
                    person: session.person,
                });
                a_conta_saiu_da_chamada(server, session);
            }
        }
        // Sem sala lembrada, varre-se a lotação **por sessão**, como a saída de
        // conexão faz. A versão anterior deste ramo era vazia, com o argumento de
        // que anunciar a saída de uma sala que não se sabe qual é seria adivinhar
        // — mas não é preciso adivinhar nada: `vacate_everywhere_da_sessao`
        // devolve exatamente as salas em que **esta** sessão tinha assento, e se
        // não tinha nenhum a varredura não faz nada e não anuncia nada. Era a
        // única das saídas que desmontava mídia e tela e deixava lotação atrás,
        // que é precisamente a forma do defeito que esta função existe para
        // fechar: uma conexão que perdeu a conta de onde estava é a que mais
        // provavelmente deixou assento para trás.
        Saida::Sala(None) => {
            let salas = server
                .occupancy
                .lock()
                .await
                .vacate_everywhere_da_sessao(session.person, session.id);
            for sala in &salas {
                let _ = server.events.send(Event::PersonLeft {
                    voice_room: *sala,
                    person: session.person,
                });
            }
            if !salas.is_empty() {
                a_conta_saiu_da_chamada(server, session);
            }
        }
        Saida::Conexao => {
            // De toda sala, e não daquela de que esta conexão se lembra: o laço
            // acima pode acabar em qualquer `?`, e um caminho que volta cedo não
            // sabe onde a pessoa estava sentada.
            let salas = server
                .occupancy
                .lock()
                .await
                .vacate_everywhere_da_sessao(session.person, session.id);
            for sala in &salas {
                let _ = server.events.send(Event::PersonLeft {
                    voice_room: *sala,
                    person: session.person,
                });
            }
            if !salas.is_empty() {
                a_conta_saiu_da_chamada(server, session);
            }

            // E sai da lista de presentes, que é o que cobre quem conectou e
            // nunca se sentou: `PersonLeft` diz que uma sala esvaziou, e quem
            // nunca se sentou não produz nenhum.
            let mut presentes = server.presentes.lock().await;

            // Esta conexão ainda é a vigente desta pessoa? **Perguntado antes de
            // remover, e não deduzido do que a remoção devolveu.** A primeira
            // versão contava «não removeu nada e a pessoa continua aqui», o que
            // parece a mesma coisa e não é: desarmado o filtro de sessão de
            // [`Presentes::saiu`], a remoção passa a devolver verdadeiro e o
            // contador nunca anda — então a prova de reversão reprovava na
            // asserção do contador, acusando margem curta, em vez de reprovar na
            // asserção que descreve o defeito. Contado aqui, o número diz o que o
            // nome dele promete: uma conexão velha chegou ao fim depois de a
            // pessoa já ter voltado por outra. Isso é verdade com o guarda armado
            // e com ele desarmado — é a encenação do teste, não o veredito dele.
            // Ver [`crate::server::Desassentamentos`].
            let e_a_vigente = presentes.e_a_vigente(session.person, session.id);
            let pessoa_continua_aqui = presentes.esta_presente(session.person);
            if !e_a_vigente && pessoa_continua_aqui {
                server.desassentamentos.conexao_velha();
            }

            let saiu = presentes.saiu(session.person, session.id);
            // E o guarda tendo trabalhado de fato: nada seu para tirar, e a
            // pessoa segue aqui por outra conexão.
            let defendeu = !saiu && pessoa_continua_aqui;
            drop(presentes);
            if saiu {
                let _ = server.events.send(Event::PersonGone {
                    person: session.person,
                });
            } else if defendeu {
                tracing::info!(
                    person = %session.person,
                    sessao = %session.id,
                    "uma conexão velha acabou depois de esta pessoa já ter voltado por outra; nada foi desmontado"
                );
            }
        }
    }
}

/// A frase do aviso para um app de antes do protocolo 20 que acabou de ser
/// tirado da chamada porque a mesma conta entrou nela por outro aparelho.
fn frase_da_chamada_tirada(aparelho: &str) -> String {
    let onde = if aparelho.is_empty() {
        String::new()
    } else {
        format!(" ({aparelho})")
    };
    format!(
        "Você entrou na chamada em outro aparelho{onde}. Este aparelho saiu da chamada; \
         para voltar para cá, saia da sala e entre de novo."
    )
}

/// **A chamada desta conta acabou**: a conexão que estava nela saiu da sala
/// (pediu, caiu, foi expulsa, a sala foi apagada). Só chamada por quem de
/// fato desocupou um assento **seu** — a conexão tirada por outro aparelho
/// não tem mais assento, e não chega aqui —, e é o que faz os outros
/// aparelhos da mesma conta pararem de perguntar «Você está na chamada em
/// outro aparelho» antes de entrar.
fn a_conta_saiu_da_chamada(server: &Server, session: &Session) {
    let _ = server.events.send(Event::ChamadaDaConta {
        person: session.person,
        sessao: None,
        voice_room: None,
        aparelho: String::new(),
        tirada: None,
    });
}

/// Puts this connection's connection into a voice room, and tells the server.
///
/// One function because there are two ways in — the person asks
/// ([`ClientMessage::EnterVoiceRoom`]) or somebody with [`Permission::MovePerson`]
/// decides — and the bookkeeping either way is identical: out of the old room
/// before into the new one, the occupancy rewritten, the departure and the
/// arrival both announced. Written twice, the copy that gets a channel added is
/// never both of them, and the half that goes stale is the one that leaves
/// somebody in a room they are not in.
async fn assentar(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    session: &Session,
    outbound: &mpsc::Sender<Vec<u8>>,
    tela: &mpsc::Sender<crate::tela::AberturaDeTela>,
    destino: VoiceRoomId,
    // O teto declarado da sala, quando esta entrada deve respeitá-lo.
    //
    // `None` para as duas chamadas que **não** são uma entrada pedida por quem
    // chega, e cada uma por um motivo diferente. A retomada de assento depois de
    // uma reconexão devolve um lugar que já era da pessoa: recusá-la ali seria
    // expulsar alguém por ter caído a rede, e a sala não cresceu por causa dela.
    // A mudança feita por quem tem `MovePerson` é a decisão de um operador sobre
    // o servidor dele, e tem a permissão própria dela como guarda — o teto barra
    // **entrada**, e uma remoção de sala decidida por terceiro não é entrada.
    teto: Option<u16>,
) -> Result<bool> {
    // A sessão guarda o nome do handshake; renomear pode ter ocorrido depois.
    let nickname = {
        let guard = server.persistence.lock().await;
        Permissions::new(&guard).person(session.person)?.nickname
    };

    // **O assento e o teto primeiro; a mídia e a tela depois.**
    //
    // Era o contrário, e era uma falha de confidencialidade, presente na
    // v0.15.1 (revisão do lote I-a da F5, 08/10/2026): a pessoa saía da sala
    // antiga, a tela dela acabava, a mídia dela entrava na sala pedida, e **só
    // então** o teto era conferido. Na recusa nada se desfazia, e quem pedia
    // para entrar numa sala cheia ficava ouvindo a sala que o recusou — e
    // deixava de ouvir e de ser ouvido na sua, sem tela. Um cliente hostil
    // escutava qualquer sala cheia só por pedir. Medido em
    // `seele-conformance/tests/sala_cheia_nao_se_escuta.rs` (o áudio) e em
    // `sala_cheia_nao_leva_a_tela.rs` (a tela).
    //
    // Sentado primeiro, sob a trava da ocupação, a recusa volta sem ter tocado
    // em nada. E a conta do teto e a inserção continuam na mesma trava: ver
    // [`crate::server::Occupancy::sentar_se_couber`], contar fora e sentar
    // dentro deixaria duas entradas simultâneas passarem pela última vaga.
    //
    // No burst of "who is already here": this connection was handed every
    // voice room's occupants when it started, and has been told about every arrival
    // and departure since, wherever it happened. Repeating the room it is
    // walking into would be telling it something it already knows.
    let (saiu_de, tirada) = {
        let mut occupancy = server.occupancy.lock().await;
        // **Um lugar na chamada**: se a mesma conta está sentada por **outra**
        // conexão (outro aparelho), esta entrada a tira de lá — a voz, a
        // câmera e a tela ficam num aparelho só, como no Discord. Lido aqui,
        // na mesma trava do assento, para que a conexão tirada seja
        // exatamente a que o `seat` abaixo derruba.
        let tirada = occupancy
            .sessao_da_chamada(session.person)
            .filter(|anterior| *anterior != session.id);
        // O assento anterior cai dentro do próprio `seat`, que é quem sabe que
        // sentar substitui — e devolve as salas que esvaziaram, que é o que o
        // aviso de saída à sala de onde a pessoa veio precisa. Pedir a remoção
        // por fora seria a sétima cópia do desmonte por pessoa, e é justamente a
        // família de defeito que esta tarefa fechou.
        let quem = crate::server::Occupant {
            person: session.person,
            nickname: nickname.clone(),
            ssrc: session.ssrc,
            sessao: session.id,
            aparelho: session.aparelho.clone(),
        };
        let mut saiu_de = match teto {
            Some(teto) => match occupancy.sentar_se_couber(destino, quem, teto) {
                Ok(saiu_de) => saiu_de,
                Err(crate::server::Lotada) => {
                    // **Nada foi tocado**, e agora é verdade: a ocupação, a
                    // mídia e a tela desta pessoa continuam na sala de onde
                    // ela pediu.
                    tracing::info!(
                        person = %session.person,
                        voice_room = %destino,
                        teto,
                        "recusada a entrada: a sala já tem o tanto de gente que quem hospeda declarou"
                    );
                    return Ok(false);
                }
            },
            None => occupancy.seat(destino, quem),
        };
        saiu_de.retain(|anterior| *anterior != destino);
        (saiu_de, tirada)
    };

    // Out of the old room before into the new one. Without this a person who
    // walks from one voice room to another is still a member of the first, and goes
    // on hearing it.
    // Sem guarda de sessão, e de propósito: andar de uma sala para outra tem de
    // tirar desta pessoa **todo** membro anterior, de qual conexão for, ou ela
    // seguiria ouvindo a sala de onde saiu.
    voice_rooms.leave_everywhere(session.person, None).await;
    // E a tela vai junto. Uma transmissão não anda de sala com quem a manda:
    // quem ficou na sala anterior continuaria vendo o cabeçalho de um fluxo que
    // agora aponta para outro lugar, e o §6 item 3 só permite uma por sala —
    // levar a transmissão pela mão faria a pessoa tomar a vaga da sala nova sem
    // ter pedido.
    encerrar_telas_da_pessoa(server, voice_rooms, session.person).await;
    voice_rooms
        .of(destino)
        .await
        .send(VoiceRoomCommand::Join {
            person: session.person,
            sessao: session.id,
            ssrc: session.ssrc,
            // Lido agora, e não o do aperto de mão: uma revogação de Falar
            // vale também para quem entra numa sala depois dela.
            may_speak: crate::cargos::pode(
                &*server.persistence.lock().await,
                session.person,
                Permission::Speak,
            ),
            outbound: outbound.clone(),
            tela: tela.clone(),
            versao: session.protocol_version,
        })
        .await?;

    // O teto contado do ADR 0038, conferido no instante em que a sala cresceu.
    //
    // Dentro de um `lock` próprio e depois do `seat` acima: o que a conta quer é
    // quantas pessoas há **com** esta, porque é essa sala que passou a existir.
    //
    // Nada aqui barra ninguém. A subida é uma estimativa, e recusar entrada por
    // estimativa tranca a pessoa fora do servidor dela por causa de um número que
    // o servidor deduziu — o `limit` que quem hospeda escreveu continua sendo o
    // único que barra.
    {
        let quantos = server.occupancy.lock().await.quantos(destino);
        let medido = server.subida.lock().await.medida().unwrap_or(0);
        // Os mesmos 60% que o §5.1 do compartilhamento de tela usa. Reusado, e
        // não inventado: uma segunda margem para a mesma máquina seria dois
        // orçamentos discordando sobre o mesmo cano.
        let orcamento = (u64::from(medido) * u64::from(crate::tela::FRACAO_DO_CAMINHO)) / 100;
        let pessoas = u32::try_from(quantos).unwrap_or(u32::MAX);
        // No teto do codec, que é o pior caso: quem está com rede ruim já manda
        // menos por causa do ADR 0036, então o pior caso real é um pouco menor.
        // Errar para cima num aviso é o lado seguro de errar.
        if seele_proto::transport::a_sala_acabou_de_estourar(
            pessoas,
            seele_proto::transport::MAX_BITRATE_BPS,
            orcamento,
        ) {
            let precisa = seele_proto::transport::subida_da_sala_bps(
                pessoas,
                seele_proto::transport::MAX_BITRATE_BPS,
            );
            tracing::info!(
                voice_room = %destino,
                pessoas,
                precisa_bps = precisa,
                medido_bps = medido,
                "esta sala passou do que a subida medida comporta"
            );
            let _ = server.events.send(Event::VoiceRoomOverHostUplink {
                voice_room: destino,
                precisa_bps: precisa,
                medido_bps: medido,
            });
        }
    }

    // Walking from one voice room to another is a departure and an arrival, and both
    // have to be said. Without the first, everybody watching the old room keeps
    // the person in it for ever — invisible while a client only drew its own
    // voice room, and a ghost now that it draws all of them.
    for anterior in saiu_de {
        let _ = server.events.send(Event::PersonLeft {
            voice_room: anterior,
            person: session.person,
        });
    }
    let _ = server.events.send(Event::PersonJoined {
        voice_room: destino,
        profile: PersonProfile {
            id: session.person,
            nickname: nickname.clone(),
            roles: Vec::new(),
            material_e2ee: None,
        },
        ssrc: session.ssrc,
    });

    // E onde está a chamada da conta, para cada conexão dela: a tirada deixa a
    // sala sem ter pedido (e diz «Você entrou na chamada em outro aparelho.»),
    // e as outras passam a perguntar antes de entrar. Para quem está fora da
    // conta, nada muda além do `PersonJoined` acima: a pessoa troca de
    // `ssrc` no mesmo lugar, sem sair nem aparecer duas vezes.
    if let Some(tirada) = tirada {
        tracing::info!(
            person = %session.person,
            sessao = %session.id,
            tirada = %tirada,
            aparelho = %session.aparelho,
            "a chamada desta conta passou para esta conexão; a outra saiu da voz"
        );
    }
    let _ = server.events.send(Event::ChamadaDaConta {
        person: session.person,
        sessao: Some(session.id),
        voice_room: Some(destino),
        aparelho: session.aparelho.clone(),
        tirada,
    });

    // **Nada de tela é reenviado aqui**, e o §3.6 pede que seja — «também
    // enviado a uma pessoa que entra numa sala de voz onde já há transmissão». Ele é
    // atendido em outro lugar e melhor: `ScreenShareStarted` sai pelo
    // barramento **sem filtro**, como `PersonJoined` já sai desde que o cliente
    // passou a desenhar todas as salas de voz, e o que faltava — o que já estava
    // acontecendo antes de esta conexão existir — é mandado uma vez, no começo
    // da sessão, ao lado do retrato da ocupação. Reenviar aqui seria o mesmo
    // quadro duas vezes para quem já o tinha.
    Ok(true)
}

/// Asks PERMISSIONS, right now, whether this person may do something.
///
/// Every call takes the PERSISTENCE lock, which is the point: the answer is the one
/// that is true at the instant the verb is used, not the one that was true when
/// the connection opened. `specs/08-seguranca.md`: "Toda ação é verificada no
/// servidor, sempre." Control verbs are rare enough that the lock costs nothing
/// worth measuring — the frame budget in [`crate::taxa`] already caps how often
/// one connection can ask.
///
/// A database error reads as denial. The alternative is to let a server whose
/// disk is failing hand out `ManageVoiceRooms` to whoever asks while it fails.
async fn pode(server: &Server, person: PersonId, permission: Permission) -> bool {
    let guard = server.persistence.lock().await;
    Permissions::new(&guard)
        .may(person, permission)
        .unwrap_or(false)
}

/// Se esta pessoa pode **ler este canal**, agora.
///
/// A mesma pergunta de [`pode`], num canal, e por [`crate::autorizacao`] — que é
/// onde ela está respondida uma vez em vez de quatro. Falha de banco lê como
/// negação, pela mesma razão de lá.
async fn pode_ler_canal(server: &Server, person: PersonId, channel: ChannelId) -> bool {
    let guard = server.persistence.lock().await;
    crate::autorizacao::pode_no_canal(&guard, person, channel, crate::autorizacao::Acesso::Leitura)
        .unwrap_or(false)
}

/// O canal a que este evento pertence, se ele pertence a um.
///
/// Existe porque [`translate`] é síncrona e não pode perguntar nada ao banco: a
/// autorização é consultada antes dela, e esta função é o que diz sobre qual
/// canal perguntar. Um evento sem canal — telemetria, roster, tela — devolve
/// `None` e não passa pelo guarda, porque não há canal sobre o qual perguntar.
const fn canal_do_evento(event: &Event) -> Option<ChannelId> {
    match event {
        Event::MessagePosted(message) => Some(message.channel),
        Event::MessageEdited { channel, .. } | Event::MessageRemoved { channel, .. } => {
            Some(*channel)
        }
        _ => None,
    }
}

/// Whether this person may aim a moderation verb at that one.
///
/// Two questions, and both have to be yes.
///
/// The first is the permission, asked of PERMISSIONS at the instant the verb is
/// used — `specs/08-seguranca.md`: "Toda ação é verificada no servidor,
/// sempre."
///
/// The second is not in `specs/04-servidor-seele.md`, and is here because
/// leaving it out has a name: **an Operador could ban the Comandante.** The
/// spec gives Operador "moderação", which includes `expulsar` and `banir`, and
/// gives Comandante everything — so promoting a friend to Operador for the
/// evening would hand them the ability to lock you out of the server you are
/// hosting, permanently, with a verb the spec says they should have. That is
/// not moderation; it is a coup with the right permission attached.
///
/// So: somebody holding [`Permission::AdministerServer`] can only be kicked,
/// banned or moved by somebody who holds it too. Between two Comandantes it
/// does nothing, which is right — they already trust each other with the whole
/// server. It matters exactly at the channel the spec draws between the two roles,
/// and it matters more once ADR 0022 puts a server on the open internet, where
/// "the person I promoted" is not always somebody sitting in the same room.
async fn moderavel(
    server: &Server,
    quem: PersonId,
    alvo: PersonId,
    permission: Permission,
) -> bool {
    // **A regra dos cargos** (ADR 0064): a permissão E a
    // hierarquia, lidas do banco agora. Erro de banco é negação.
    let db = server.persistence.lock().await;
    crate::cargos::pode_moderar(&db, quem, alvo, permission)
}

/// Se um cliente nesta versão de protocolo entende esta mensagem.
///
/// **Uma mensagem que o outro lado não conhece não é ignorada por ele.** O
/// postcard não é autodescritivo, e uma variante desconhecida deslocava o fluxo
/// de controle do par para sempre. Desde o 9 o par pula uma variante
/// desconhecida da lista de cima (`control::decode_da_lista`), mas isso é rede
/// de segurança: a regra é quem manda não mandar o que o par não entende
/// (ADR 0058), e esta função é onde o servidor a cumpre.
///
/// # A tabela mora no `seele-proto`
///
/// Até a 0.15 ela era um `match` aqui, com um portão `>=` por variante nova e
/// um `_ => true` para o resto — e foi pelo `_` que `SirvaTelaPara` e
/// `AssistaTelaPor` passaram um tempo sem portão. Com o piso em 9, todos os
/// portões viraram vácuo. A tabela foi para
/// `seele_proto::vocabulario::desde`, exaustiva e sem `_`, com o histórico
/// dos números no doc dela, e a próxima variante não compila sem entrar lá.
///
/// # Por que função pura, e não um `match` dentro do laço
///
/// Porque a promessa é sobre um cliente que este servidor não tem em teste
/// nenhum. Extraída, a regra é afirmável mensagem a mensagem.
#[must_use]
fn entende_a_mensagem(message: &ServerMessage, versao: u8) -> bool {
    versao >= seele_proto::vocabulario::desde(message)
}

/// Devolve ao cano do servidor quem estava sendo servido por um par que deixou
/// de ser consentido.
///
/// # Por que o servidor age, em vez de esperar o relato de quem assiste
///
/// Para o lado de quem **empresta**, esperar quase bastaria: o cliente dele
/// cancela o repasse, o fluxo do par termina limpo, e o `ParFalhou`
/// (`ParouDeMandar`) do fim limpo já reabre o cano — é o caminho provado em
/// 2026-09-09. Para o lado de quem **assiste**, não há relato nenhum a esperar:
/// nada falhou. Quem retirou o consentimento desligou o próprio caminho de
/// propósito, e se o servidor não reabrisse o cano a tela dele simplesmente
/// pararia — o pior defeito desta casa, que é o produto saber e não contar.
///
/// Agir nos dois lados também tira a ida e volta do caminho de quem empresta, e
/// não custa nada: `VoiceRoom::assistir` recusa quem já está assistindo, então
/// um `TelaAssistir` que se cruze com o do relato não abre cano nenhum a mais.
///
/// **A sala é a de quem assiste, e não a de quem retirou.** A declaração de par
/// é global ao daemon e as pessoas trocam de sala sem redeclarar nada — ver
/// [`crate::server::Occupancy::onde_esta`].
async fn devolver_ao_servidor(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    encerrar: &[crate::pares::RepasseAEncerrar],
) {
    for repasse in encerrar {
        let Some(voice_room) = server.occupancy.lock().await.onde_esta(repasse.assiste) else {
            // Quem já não está sentado em lugar nenhum não tem cano a reabrir:
            // a saída dele já desfez a nomeação por outro caminho.
            continue;
        };
        tracing::info!(
            screen = %repasse.screen,
            assiste = %repasse.assiste,
            empresta = %repasse.empresta,
            "o consentimento do caminho entre pares foi retirado; esta tela volta a vir do servidor"
        );
        let _ = voice_rooms
            .of(voice_room)
            .await
            .send(VoiceRoomCommand::TelaAssistir {
                person: repasse.assiste,
                screen: repasse.screen,
                anunciada_por: None,
            })
            .await;
    }
}

/// Tenta pôr um par a servir esta transmissão a quem acabou de pedir para vê-la.
///
/// `true` quando um par foi apontado e as duas mensagens saíram — e é o `true`
/// que faz o braço de `WatchScreen` **não** abrir o cano do servidor para esta
/// pessoa. `false` é o caminho de sempre, e ele é a maioria dos casos: ninguém
/// emprestando **nesta sala**, ninguém livre, ou quem pediu sem identidade
/// declarada.
///
/// # As duas declarações, e por que as duas
///
/// Uma ligação entre pares tem parede simétrica (Task 5): quem atende confere
/// quem chega contra a impressão que o servidor apresentou, e quem disca
/// confere quem atendeu contra a impressão que o servidor apresentou. Então o
/// servidor precisa das **duas** declarações — a de quem empresta, que
/// [`crate::pares::Pares::escolher`] devolve, e a de quem pediu, que só
/// [`crate::pares::Pares::declaracao_de`] tem. Sem a segunda, `SirvaTelaPara`
/// sairia sem impressão a conferir e quem empresta recusaria a ligação de quem
/// ele mesmo foi mandado servir.
///
/// # `SirvaTelaPara` primeiro, e não por estilo
///
/// Quem empresta precisa **passar a atender** antes de quem assiste discar:
/// `crate::pares` não guarda ninguém escutando, e a porta de quem empresta só
/// é armada quando a mensagem chega lá. Os dois avisos saem no mesmo instante
/// pelo mesmo barramento, então esta ordem é só o que dá a quem empresta a
/// dianteira que ele precisa — quem assiste tenta de novo dentro do prazo se
/// chegar cedo demais.
async fn apontar_um_par(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    screen: ScreenId,
    voice_room: VoiceRoomId,
    dono: PersonId,
    quem_quer: PersonId,
) -> bool {
    // **Quem está na sala agora, perguntado agora.** `crate::pares::Pares` é
    // global ao daemon — uma pessoa declara identidade uma vez por sessão, não
    // uma vez por sala —, então sem esta pergunta quem empresta na sala B seria
    // apontado para servir a tela da sala A, e repassaria a tela da sala B a
    // quem nunca entrou nela. A fonte é a `Occupancy`, que é reescrita a cada
    // entrada e saída; guardar a sala dentro da declaração daria um valor
    // escrito uma vez e nunca mais.
    //
    // Lido **antes** de tomar `pares`, e não dentro: dois mutexes tomados na
    // mesma ordem em todo lugar são uma ordem; tomados em ordens diferentes
    // são um travamento esperando o primeiro dia ruim.
    let na_sala: std::collections::HashSet<PersonId> = server
        .occupancy
        .lock()
        .await
        .in_voice_room(voice_room)
        .into_iter()
        .map(|ocupante| ocupante.person)
        .collect();
    // **Quem está recebendo esta transmissão agora.** Um par repassa o que ele
    // mesmo recebe (`crate::enlace::RepasseDeTela::abertura_de`): apontar
    // alguém que não a abriu é mandar quem pediu esperar a ligação fechar, o
    // prazo do par vencer e o `ParFalhou` voltar — segundos de tela parada por
    // uma escolha que este servidor tinha como não fazer.
    //
    // **Só quem recebe do servidor**, e é deliberado: quem recebe por um par já
    // está a um salto, e repassar dali seria o segundo salto de uma árvore que
    // o A1 não entrega (§2 da spec de 05/09). Quando o subprojeto B trouxer a
    // árvore, é este conjunto que cresce.
    //
    // Lido **antes** de tomar `pares`, como `na_sala`, e pela mesma razão:
    // esperar uma resposta de outra tarefa com um mutex do servidor na mão é o
    // travamento esperando o primeiro dia ruim.
    let recebendo = {
        let (responder, resposta) = tokio::sync::oneshot::channel();
        let canal = voice_rooms.of(voice_room).await;
        if canal
            .send(VoiceRoomCommand::QuemRecebe {
                screen,
                para: quem_quer,
                responder,
            })
            .await
            .is_err()
        {
            return false;
        }
        // A sala que sumiu entre a pergunta e a resposta não tem transmissão
        // para repassar; cair para o servidor é o certo.
        resposta.await.unwrap_or_default()
    };
    let (empresta, quem) = {
        let mut pares = server.pares.lock().await;
        let Some(empresta) = pares.escolher(dono, quem_quer, &na_sala, &recebendo) else {
            return false;
        };
        // **O consentimento de quem assiste, e não só o de quem empresta.**
        // `SirvaTelaPara` entrega o endereço de quem pediu a quem vai servi-lo:
        // sem esta porta, o endereço de quem nunca consentiu seria publicado
        // por uma decisão que **outra pessoa** tomou — a de emprestar. O §5 da
        // spec de 05/09 nomeia privacidade como a primeira das duas razões do
        // opt-in, e numa malha «espectadores passam a conhecer o endereço IP
        // uns dos outros».
        //
        // Recusar aqui é cair para o servidor, que é o caminho de sempre: a
        // malha é alívio, nunca dependência, e ninguém perde imagem por ter
        // dito não.
        let Some(quem) = pares.quem_consentiu_assistir_por_par(quem_quer).cloned() else {
            tracing::debug!(
                person = %quem_quer,
                %screen,
                "quem pediu para assistir não consentiu em assistir por par (ou não declarou \
                 identidade); a tela vem do servidor"
            );
            return false;
        };
        pares.apontou(screen, empresta.pessoa, quem_quer);
        (empresta, quem)
    };
    tracing::info!(
        %screen,
        empresta = %empresta.pessoa,
        assiste = %quem_quer,
        enderecos = ?empresta.enderecos,
        "o servidor apontou um par para servir esta transmissão"
    );
    let _ = server.events.send(Event::SirvaTelaPara {
        screen,
        quem_empresta: empresta.pessoa,
        enderecos: quem.enderecos,
        impressao: quem.impressao,
    });
    let _ = server.events.send(Event::AssistaTelaPor {
        screen,
        quem_assiste: quem_quer,
        enderecos: empresta.enderecos,
        impressao: empresta.impressao,
    });
    true
}

/// Lê o fluxo de quem compartilha e o entrega à sala de voz, que o encaminha.
///
/// §5.1, decidido em 22/08/2026: **o servidor encaminha, como já faz com a
/// voz.** Esta é a metade que lê; a que escreve é `crate::tela::bombear`, uma
/// por espectador, e o que as liga é o [`crate::voice_room::VoiceRoom`] — que é o único
/// lugar deste servidor que sabe quem está na sala sem perguntar a ninguém.
///
/// # Só de quem o controle já autorizou
///
/// O fluxo não carrega identidade nenhuma, e não deve carregar: quem manda é a
/// conexão, como o `ssrc` de `VoiceRoom::forward`. Então a primeira pergunta é ao
/// registro que decidiu a corrida do §6 item 3 — esta pessoa está transmitindo
/// em alguma sala? —, e o `ScreenId` que o cabeçalho declara é conferido contra
/// o que **este servidor** atribuiu. Sem essas duas linhas, abrir um fluxo seria
/// uma maneira de compartilhar tela sem pedir, e de assinar a transmissão de
/// outra pessoa.
async fn receber_tela(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    person: PersonId,
    sessao: SessionId,
    avisos: &mpsc::Sender<ServerMessage>,
    geracao_da_tela: &VezDaTela,
    fluxo: &mut crate::transporte::Recebe,
) -> Result<()> {
    if server.telas.lock().await.de(person, sessao).is_none() {
        // Parar o fluxo e não ignorá-lo: um cliente que abriu sem pedir tem de
        // descobrir agora, e não pela imagem que nunca aparece do outro lado.
        // Antes de ler a abertura: quem não transmite não custa uma leitura.
        let _ = fluxo.stop(crate::tela::CODIGO_DE_CORTE);
        bail!("um fluxo de tela chegou de quem não está transmitindo");
    }

    // Inteiro, e não remendado: o byte que a tarefa de aceitação consumiu é o
    // **tipo do fluxo**, e ele vem antes do cabeçalho em vez de ser o primeiro
    // byte dele. Era isto que o `primeiro` carregava de volta para cá.
    let mut abertura = [0_u8; SCREEN_HEADER_LEN];
    fluxo.read_exact(&mut abertura).await?;
    // Só um fluxo de quem transmite troca a geração: um que chegou sem pedir
    // já parou acima, e não derruba a que está na sala.
    let (vez, anterior) = GeracaoDaTela::trocar(geracao_da_tela);
    let parar = vez.depois_de(anterior).await;
    encaminhar_tela(
        server,
        voice_rooms,
        person,
        sessao,
        avisos,
        abertura,
        FonteDaTela::Canal(fluxo),
        parar,
    )
    .await
}

/// A geração vigente da transmissão de uma conexão, partilhada entre o laço
/// da sessão (que abre as da mídia e da nuvem, no `TelaPorMidia`) e a tarefa
/// que aceita os fluxos (que abre as do canal `u`).
type VezDaTela = Arc<std::sync::Mutex<Option<GeracaoDaTela>>>;

/// **Uma geração da transmissão na sala por vez, e na ordem** (N9).
///
/// A mesma transmissão muda de caminho sem mudar de nome: quem transmite pela
/// nuvem e cai sozinho dela (`NuvemCaiu`) volta pelo canal `u` com a mesma
/// tela, e quem volta à nuvem abre outro `TelaPorMidia`. A sala guarda uma
/// transmissão por pessoa e recusa a mesma tela abrindo de novo; e a geração
/// da nuvem não acaba sozinha (a entrada que a ponte alimenta só fecha quando
/// a nuvem desliga). Sem esta ordem, o fluxo novo era recusado como «já
/// tomado», seus bytes iam parar na geração velha, e quando ela fechava levava
/// os espectadores junto: quem assistia via a tela fechar sem reabrir, e o
/// `WatchScreen` que mandava de novo não achava transmissão (achado da N7, o
/// `derrubar-nuvem` da bancada `nuvem-na-pagina.cjs`).
///
/// Cada geração nova manda a anterior parar e espera o fim dela, que diz à
/// sala que fechou (`TelaFechou`), antes de dizer que abriu (`TelaAbriu`). A
/// sala guarda quem assistia entre as duas (`VoiceRoom::tela_abriu`).
struct GeracaoDaTela {
    parar: tokio::sync::watch::Sender<bool>,
    /// Fecha quando a tarefa da geração acaba (o `Sender` cai com ela).
    terminou: tokio::sync::watch::Receiver<()>,
}

/// O lado da geração nova: o que ela segura enquanto vive.
struct MinhaVez {
    parar: tokio::sync::watch::Receiver<bool>,
    _vivo: tokio::sync::watch::Sender<()>,
}

/// Quanto a geração nova espera a anterior fechar. Parar é imediato (as duas
/// esperas de [`encaminhar_tela`] olham o pedido); isto só cobre uma tarefa
/// presa, e depois dele a nova abre como antes.
const ESPERA_DA_GERACAO_ANTERIOR: std::time::Duration = std::time::Duration::from_secs(2);

impl GeracaoDaTela {
    /// Põe uma geração nova na vez e devolve a anterior, se havia.
    fn trocar(vez: &VezDaTela) -> (MinhaVez, Option<Self>) {
        let (parar_tx, parar) = tokio::sync::watch::channel(false);
        let (vivo, terminou) = tokio::sync::watch::channel(());
        let nova = Self {
            parar: parar_tx,
            terminou,
        };
        let anterior = match vez.lock() {
            Ok(mut vez) => vez.replace(nova),
            Err(_) => None,
        };
        (MinhaVez { parar, _vivo: vivo }, anterior)
    }
}

impl MinhaVez {
    /// Manda a anterior parar e espera ela fechar; devolve o pedido de parada
    /// desta, que a tarefa olha enquanto encaminha.
    async fn depois_de(self, anterior: Option<GeracaoDaTela>) -> Self {
        if let Some(mut anterior) = anterior {
            let _ = anterior.parar.send(true);
            // `changed` só volta com erro, quando o `Sender` da anterior cai
            // com a tarefa dela: é o fim.
            let _ = tokio::time::timeout(ESPERA_DA_GERACAO_ANTERIOR, async {
                while anterior.terminou.changed().await.is_ok() {}
            })
            .await;
        }
        self
    }
}

/// De onde vêm os bytes de uma transmissão: do canal `u`, como sempre, ou da
/// mídia RTP de quem transmite (ADR 0067), já no enquadramento da sala.
enum FonteDaTela<'a> {
    Canal(&'a mut crate::transporte::Recebe),
    Midia(crate::midia::EntradaPorMidia),
}

impl FonteDaTela<'_> {
    async fn ler(&mut self, buffer: &mut [u8]) -> Result<crate::midia::Lido> {
        match self {
            Self::Canal(fluxo) => Ok(match fluxo.read(buffer).await? {
                Some(lidos) => {
                    crate::midia::Lido::Bytes(buffer.get(..lidos).unwrap_or_default().to_vec())
                }
                None => crate::midia::Lido::Fim,
            }),
            Self::Midia(entrada) => Ok(entrada.ler().await),
        }
    }

    /// Diz a quem manda que este fluxo não é mais lido. No canal é o `stop`;
    /// na mídia não há o que parar, e quem avisa é o controle.
    fn cortar(&mut self) {
        if let Self::Canal(fluxo) = self {
            let _ = fluxo.stop(crate::tela::CODIGO_DE_CORTE);
        }
    }
}

/// Leva uma transmissão, da abertura ao fim, à sala de voz de quem transmite.
///
/// O que [`receber_tela`] sempre fez, agora com a fonte dita: os bytes vêm do
/// canal ou da mídia, e daqui em diante a sala não distingue.
#[allow(
    clippy::too_many_arguments,
    reason = "a geração (`vez`) é o oitavo: o que a tela é, de onde vem e quando para"
)]
async fn encaminhar_tela(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    person: PersonId,
    sessao: SessionId,
    avisos: &mpsc::Sender<ServerMessage>,
    abertura: [u8; SCREEN_HEADER_LEN],
    mut fonte: FonteDaTela<'_>,
    mut vez: MinhaVez,
) -> Result<()> {
    let Some((voice_room, screen)) = server.telas.lock().await.de(person, sessao) else {
        fonte.cortar();
        bail!("uma transmissão de tela chegou de quem não está transmitindo");
    };
    let (cabecalho, _) = seele_proto::screen::ScreenHeader::decode(&abertura)?;
    if cabecalho.screen != screen {
        fonte.cortar();
        bail!(
            "um fluxo de tela declarou {} e não {screen}",
            cabecalho.screen
        );
    }
    // **O uso justo de tráfego** (`persistence::tela_teto`): com teto, uma
    // abertura mais alta que ele não abre. Um app 18 já escolheu dentro do
    // teto (ele recebeu o `TetoDaTela`); quem chega aqui é um app 17, que não
    // conhece o teto, ou um que o ignorou. A frase é a do
    // `ScreenShareOverHostUplink`, que um app 17 entende: «a sala passou do
    // que este servidor carrega», que é o caso — o que acabou foi a franquia
    // de banda dele. A cadência não se confere: o quadro é cego.
    let teto_da_tela = *server
        .teto_da_tela
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if crate::tela::passa_do_teto(cabecalho.height, teto_da_tela) {
        fonte.cortar();
        tracing::info!(
            %person,
            %screen,
            altura = cabecalho.height,
            "uso justo: uma abertura de tela acima do teto foi cortada"
        );
        encerrar_telas_desta_conexao(server, voice_rooms, person, sessao).await;
        let _ = avisos
            .send(ServerMessage::Alert {
                severity: AlertSeverity::Warning,
                reason: AlertReason::ScreenShareOverHostUplink,
                operator_text: None,
            })
            .await;
        return Ok(());
    }

    let sala = voice_rooms.of(voice_room).await;
    // Uma vaga só: o servidor encerra uma transmissão uma vez, e a segunda razão
    // não teria o que dizer.
    let (fim_tx, mut fim_rx) = mpsc::channel::<crate::tela::FimDaTela>(1);
    // Uma geração da nuvem (a entrada que a ponte alimenta) não liga sozinha
    // quem assiste esta tela pela nuvem (N14).
    let da_nuvem = matches!(&fonte, FonteDaTela::Midia(entrada) if entrada.vem_da_nuvem());
    sala.send(VoiceRoomCommand::TelaAbriu {
        from: person,
        screen,
        abertura: abertura.to_vec(),
        fim: fim_tx,
        da_nuvem,
    })
    .await?;

    let mut buffer = vec![0_u8; crate::tela::LEITURA_LEN];
    loop {
        // Consultado entre duas leituras e não dentro de um `select!`: a
        // leitura do `quinn` não é cancel-safe, e um `select!` que a cancelasse
        // no meio perderia os bytes já retirados do fluxo — o mesmo defeito que
        // a tarefa leitora do controle existe para não ter. (A parada pela
        // geração nova, abaixo, pode: ela larga o fluxo.)
        if let Ok(motivo) = fim_rx.try_recv() {
            tracing::info!(%person, %voice_room, %screen, ?motivo, "o servidor encerrou uma transmissão");
            fonte.cortar();
            // Anunciado, porque o plano de controle é o único lugar de onde a
            // sala aprende que a tela parou. Sem isto ficaria desenhada uma
            // transmissão que já não tem quem a bombeie.
            //
            // Com a sessão na mão, como todo o resto do desmonte: esta
            // tarefa vive fora do laço da sessão e pode chegar aqui depois de
            // a conexão nova da mesma pessoa já ter reaberto a transmissão.
            // Sem o guarda, o fim da tela velha apagaria a nova.
            encerrar_telas_desta_conexao(server, voice_rooms, person, sessao).await;
            // E com nome, para quem a mandava. `ScreenShareStopped` vai para a
            // sala inteira e não carrega razão de propósito — as duas maneiras
            // comuns de acabar já se distinguem sozinhas —, mas esta terceira
            // não: quem apertou parar sabe que apertou, e quem foi parado pelo
            // servidor não descobriria nada. A frase que falta é «a sala cresceu
            // além do que esta subida carrega», e ela é do §5.1.
            //
            // Pela sessão de quem compartilha, que é a única a quem ela
            // interessa, e pelo barramento de avisos: escrever no fluxo de
            // controle daqui exigiria a caneta que o laço da sessão segura.
            if motivo == crate::tela::FimDaTela::AlemDoQueOHospedeiroCarrega {
                let _ = avisos
                    .send(ServerMessage::Alert {
                        severity: AlertSeverity::Warning,
                        reason: AlertReason::ScreenShareOverHostUplink,
                        operator_text: None,
                    })
                    .await;
            }
            // `FluxoMalformado` não ganha frase, e é decisão: ele quer dizer
            // que o cliente escreveu um enquadramento que não é o do §3.6, o
            // que nenhuma frase de interface conserta e nenhum usuário
            // provocou. Fica no log, onde quem escreve cliente vai procurar.
            return Ok(());
        }
        // A transmissão pode ter sido encerrada por fora (a revogação de
        // Compartilhar a tela, em `aplicar_os_cargos`): aí o fluxo é cortado, e
        // nenhum byte a mais vai à sala.
        if server.telas.lock().await.de(person, sessao) != Some((voice_room, screen)) {
            fonte.cortar();
            tracing::info!(%person, %screen, "a transmissão foi encerrada pelo servidor; o fluxo foi cortado");
            // **E a sala fica sabendo, pelo nome desta transmissão.** O
            // controle tirou a vaga — a pessoa parou, ou pediu outra no lugar
            // (a tela trocada pela câmera) —, e este fluxo ainda tinha bytes a
            // caminho. Voltar daqui calado deixava a transmissão registrada na
            // sala para sempre: a próxima da mesma pessoa era recusada como
            // «já tomada», e ficava anunciada sem que nenhum byte dela
            // chegasse a alguém (medido em `tests/camera.rs`).
            //
            // Pelo nome, e não só pela sessão: se a seguinte já está
            // registrada, este fim não é dela.
            let _ = sala
                .send(VoiceRoomCommand::TelaFechou {
                    from: person,
                    sessao,
                    screen,
                })
                .await;
            return Ok(());
        }
        // **Uma geração nova manda esta parar** ([`GeracaoDaTela`]): esta
        // acaba, diz à sala que fechou, e só então a nova abre. Aqui a leitura
        // pode ser cancelada: parando, o fluxo é largado inteiro, e o que já
        // tinha saído dele não serve a ninguém. O pedido cuja ponta caiu (a
        // sessão acabou) desliga o braço, e a leitura segue sozinha.
        let lido = tokio::select! {
            lido = fonte.ler(&mut buffer) => lido?,
            true = async { vez.parar.wait_for(|parar| *parar).await.is_ok() } => {
                fonte.cortar();
                tracing::info!(%person, %screen, "a transmissão mudou de caminho; esta geração fecha para a próxima abrir");
                let _ = sala
                    .send(VoiceRoomCommand::TelaFechou {
                        from: person,
                        sessao,
                        screen,
                    })
                    .await;
                return Ok(());
            }
        };
        match lido {
            // Nada desta vez (a mídia não tem «o fluxo fechou»): volta às
            // duas conferências acima.
            crate::midia::Lido::Nada => {}
            crate::midia::Lido::Bytes(bytes) => {
                // `send` e não `try_send`: encher a fila da sala de voz tem de virar
                // contrapressão no QUIC de quem compartilha, que é onde ela
                // conserta alguma coisa. Descartar aqui deslocaria o
                // enquadramento de todos os espectadores de uma vez.
                sala.send(VoiceRoomCommand::TelaBytes {
                    from: person,
                    bytes,
                })
                .await?;
            }
            crate::midia::Lido::Fim => break,
        }
    }
    // O fim limpo. Quem parou de propósito também manda `StopScreenShare` pelo
    // controle, e é ele que anuncia; quem sumiu é recolhido pelo fim da sessão.
    // Aqui só o encaminhamento morre, que é o que o §5.1 pôs sob esta função.
    let _ = sala
        .send(VoiceRoomCommand::TelaFechou {
            from: person,
            sessao,
            screen,
        })
        .await;
    Ok(())
}

/// **Aplica no servidor, na hora, o que uma mudança de cargos tirou** (ADR
/// 0064; revisão do Codex da 0.17).
///
/// Chamado por quem gravou a mudança, logo depois da transação e **antes** de
/// difundir o `QuadroDeCargos`: para cada pessoa afetada, as salas de voz
/// recebem o que ela pode transmitir agora (o Falar cala o próximo
/// datagrama), e sem Compartilhar a tela as transmissões dela acabam e são
/// anunciadas. Nada disto depende de a sessão dela ler o `ctl`.
pub(crate) async fn aplicar_os_cargos(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    afetadas: &[PersonId],
) {
    for &pessoa in afetadas {
        let (fala, compartilha) = {
            let db = server.persistence.lock().await;
            (
                crate::cargos::pode(&db, pessoa, Permission::Speak),
                crate::cargos::pode(&db, pessoa, Permission::ShareScreen),
            )
        };
        voice_rooms.permissoes(pessoa, fala, compartilha).await;
        // Na nuvem, quem não pode falar sai dos ouvidos de todos (ADR 0075).
        if let Some(nuvem) = &server.nuvem {
            nuvem.fala(pessoa, fala);
        }
        if !compartilha {
            // As transmissões dela, e só elas: o que ela assiste continua.
            let encerradas = server.telas.lock().await.encerrar_de(pessoa, None);
            if !encerradas.is_empty() {
                let mut pares = server.pares.lock().await;
                for (_, screen) in &encerradas {
                    pares.a_transmissao_acabou(*screen);
                }
            }
            for (voice_room, screen) in encerradas {
                tracing::info!(%pessoa, %screen, "cargos: Compartilhar a tela revogado; a transmissão acabou");
                let _ = server
                    .events
                    .send(Event::ScreenShareStopped { voice_room, screen });
            }
        }
    }
    // E o túnel de jogo: quem perdeu o `entrar-no-jogo` sai dos túneis, e os
    // canais que andavam por ele caem, no servidor e agora (ADR 0064).
    crate::tuneis::reconferir(server, Some(afetadas)).await;
}

/// Encerra e anuncia o que **esta conexão** estivesse transmitindo.
///
/// Chamado onde uma conexão acaba — o desmonte de `desassentar` e o fim decidido
/// pelo servidor lá dentro da tarefa da tela. Uma transmissão que sobrevivesse à
/// saída de quem a manda ficaria desenhada para sempre na sala, prometendo um
/// fluxo que não tem mais de onde vir: é o mesmo defeito da pessoa fantasma que
/// `serve` conserta logo acima, com a diferença de que aqui a promessa é de
/// imagem em movimento.
///
/// # Por que são duas funções e não um `Option`
///
/// Porque a assinatura de antes — `sessao: Option<SessionId>` — aceitava calada o
/// argumento errado. Trocar `Some(sessao)` por `None` aqui compilava, passava em
/// toda a árvore e devolvia o defeito inteiro: a tarefa da tela vive **fora** do
/// laço da sessão e pode chegar ao fim depois de a conexão nova da mesma pessoa
/// já ter reaberto a transmissão, e aí o fim da velha apaga a nova. Com dois
/// nomes, essa troca deixou de ser um caractere e passou a ser um `SessionId` que
/// não tem para onde ir — não compila.
async fn encerrar_telas_desta_conexao(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    person: PersonId,
    sessao: SessionId,
) {
    encerrar_telas(server, voice_rooms, person, Some(sessao)).await;
}

/// Encerra e anuncia o que esta pessoa estivesse transmitindo, de qual conexão for.
///
/// Um chamador só, e nomeado para que ele tenha de se explicar: andar de uma sala
/// para outra tem de levar embora **toda** transmissão anterior desta pessoa, ou
/// quem ficou na sala de origem segue vendo o cabeçalho de um fluxo que já aponta
/// para outro lugar.
async fn encerrar_telas_da_pessoa(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    person: PersonId,
) {
    encerrar_telas(server, voice_rooms, person, None).await;
}

/// O corpo das duas acima. Privado: quem chama escolhe pelo nome, não pelo valor.
///
/// # E as nomeações de par, nas três direções
///
/// Sair encerra um repasse tanto quanto um `UnwatchScreen`, e por três caminhos:
/// as transmissões **desta** conexão acabaram (então o par que as servia está
/// livre), o que **a pessoa** assistia acabou para ela (então o par apontado para
/// lhe servir está livre), e um par repassa o que ele mesmo recebe, de modo que
/// ele parando deixa sem imagem quem estava atrás dele. Sem as três, cada saída
/// deixaria uma nomeação de pé, `crate::pares::Pares::ja_servindo` contaria
/// aquele par como ocupado pelo resto da sessão do daemon, e a malha degradaria
/// para a estrela sem um rastro.
///
/// **As duas últimas são por pessoa, e por isso passam pelo guarda.**
/// `crate::pares::Pares` é chaveado por transmissão e por pessoa, sem sessão —
/// dar-lhe uma seria uma tarefa inteira e outra tabela. A primeira direção não
/// precisa: as telas encerradas já vêm filtradas pela sessão, e uma transmissão
/// pertence a uma conexão só. As outras duas só correm quando esta conexão
/// **é** a vigente da pessoa, ou quando a pessoa não tem mais conexão nenhuma —
/// é a estratégia de escrita descrita em [`desassentar`], e é o que impede a
/// conexão que morreu aos 20 s de derrubar para a estrela a malha que a conexão
/// nova da mesma pessoa acabou de montar.
async fn encerrar_telas(
    server: &Server,
    voice_rooms: &crate::voice_room::VoiceRooms,
    person: PersonId,
    sessao: Option<SessionId>,
) {
    let pela_pessoa_inteira = match sessao {
        None => true,
        Some(sessao) => {
            // Quem fala pela pessoa, e não só a vigente: com a mesma conta em
            // dois aparelhos, o da chamada sai levando o que é da pessoa (o
            // que ela assiste por um par), mesmo que outro aparelho tenha
            // conectado depois dele.
            let da_chamada = server.occupancy.lock().await.sessao_da_chamada(person);
            let presentes = server.presentes.lock().await;
            !presentes.esta_presente(person)
                || crate::server::fala_pela_pessoa(&presentes, da_chamada, person, sessao)
        }
    };
    let encerradas = server.telas.lock().await.encerrar_de(person, sessao);
    let orfaos = {
        let mut pares = server.pares.lock().await;
        for (_, screen) in &encerradas {
            // As transmissões **desta** conexão acabaram: nenhum espectador
            // delas segue sendo servido, seja quem for.
            pares.a_transmissao_acabou(*screen);
        }
        if pela_pessoa_inteira {
            pares.quem_assiste_saiu(person);
            pares.quem_empresta_parou(person)
        } else {
            Vec::new()
        }
    };
    devolver_ao_servidor(server, voice_rooms, &orfaos).await;
    for (voice_room, screen) in encerradas {
        let _ = server
            .events
            .send(Event::ScreenShareStopped { voice_room, screen });
    }
}

/// Tells a client the server said no, and why.
async fn recusar(
    send: &mut crate::transporte::Envio,
    versao: u8,
    person: PersonId,
    verbo: &str,
) -> Result<()> {
    tracing::warn!(%person, verbo, "refused: the server said no");
    frame::write_em(
        send,
        versao,
        &ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::PermissionDenied,
            operator_text: None,
        },
    )
    .await
}

/// Diz a quem pediu que o servidor não conseguiu fazer o pedido, e por quê,
/// sem dizer o que o banco acha disso.
///
/// `pedido` é o ordinal do pedido em `ClientMessage`, e a causa sai do erro por
/// [`causa_da_falha`]. O detalhe vai para o registro do operador, que é onde
/// quem desenvolve vai procurá-lo; `specs/02-protocolo.md` não deixa frase livre
/// no fio.
///
/// Até a 0.15 isto respondia `VoiceRoomEntryRefused` a toda falha — renomear,
/// trocar de apelido, apagar uma mensagem que sumiu — e o cliente lia «entrada
/// na sala recusada» (revisão do lote I-a da F5, 08/10/2026).
async fn nao_deu(
    send: &mut crate::transporte::Envio,
    versao: u8,
    pedido: u32,
    erro: &anyhow::Error,
) -> Result<()> {
    let causa = causa_da_falha(erro);
    tracing::warn!(%erro, pedido, ?causa, "um pedido não deu");
    frame::write_em(
        send,
        versao,
        &ServerMessage::Alert {
            severity: AlertSeverity::Warning,
            reason: AlertReason::PedidoRecusado { pedido, causa },
            operator_text: None,
        },
    )
    .await
}

/// A mensagem que um pedido quis apagar já não existe.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("no such message")]
struct MensagemNaoExiste;

/// O banimento que um pedido quis tirar não existe: a pessoa não está banida.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("no such ban")]
struct BanimentoNaoExiste;

/// Um pedido quis mover quem não está em sala de voz nenhuma.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("that person is in no voice room")]
struct ForaDeSala;

/// Qual das três causas do fio é esta falha.
///
/// Só as duas que a pessoa resolve sozinha têm nome — o alvo sumiu, o nome é de
/// outro —, e todo o resto é falha do servidor: o banco, quase sempre.
fn causa_da_falha(erro: &anyhow::Error) -> CausaDaRecusa {
    if erro
        .downcast_ref::<crate::persistence::channels::NoSuchChannel>()
        .is_some()
        || erro.downcast_ref::<MensagemNaoExiste>().is_some()
        || erro.downcast_ref::<BanimentoNaoExiste>().is_some()
        || erro.downcast_ref::<ForaDeSala>().is_some()
    {
        return CausaDaRecusa::NaoExiste;
    }
    if matches!(
        erro.downcast_ref::<crate::permissions::Refusal>(),
        Some(crate::permissions::Refusal::NicknameTaken)
    ) {
        return CausaDaRecusa::NomeTomado;
    }
    CausaDaRecusa::FalhaDoServidor
}

/// How long after the last datagram a person still counts as speaking.
///
/// One telemetry tick is too coarse and one frame is too twitchy: at 20 ms per
/// frame, a quarter of a second is about a dozen frames of grace, which rides
/// out a hiccup without leaving the mark lit through a pause.
const SPEAKING_TAIL: Duration = Duration::from_millis(250);

/// Everything a `PersonState` broadcast carries about one person.
///
/// Grouped rather than passed as six arguments because every one of them is
/// overwritten wholesale on the receiving side: a client folds the entire
/// struct in, so a field left at a default is not left alone — it replaces
/// whatever that client knew.
struct AnnouncedState {
    muted: bool,
    total_isolation: bool,
    speaking: bool,
    presence: Presence,
    signal: u8,
}

/// Tells everybody what this person just announced about themselves.
async fn announce(server: &Server, session: &Session, state: &AnnouncedState) {
    if !fala_pela_pessoa(server, session).await {
        return;
    }
    let _ = server.events.send(Event::PersonState(PersonState {
        person: session.person,
        muted: state.muted,
        total_isolation: state.total_isolation,
        speaking: state.speaking,
        presence: state.presence,
        signal: state.signal,
    }));
}

/// Se esta conexão é a que **fala pela pessoa** agora
/// ([`crate::server::fala_pela_pessoa`]): a da chamada, ou, fora dela, a mais
/// nova.
///
/// É o que deixa o `PersonState` sair de um aparelho só. Com a mesma conta em
/// dois aparelhos, cada conexão publicava o seu a cada tique — um falando, o
/// outro calado — e quem estava na sala via a fala da pessoa piscar (medido
/// em `medida_da_mesma_conta`, na 2.0.5).
async fn fala_pela_pessoa(server: &Server, session: &Session) -> bool {
    let da_chamada = server
        .occupancy
        .lock()
        .await
        .sessao_da_chamada(session.person);
    let presentes = server.presentes.lock().await;
    crate::server::fala_pela_pessoa(&presentes, da_chamada, session.person, session.id)
}

/// Se este servidor manda a lista de membros (o FORA DO AR, D-fio-4).
///
/// A sala pessoal não manda: uma ligação não tem membros, e quem liga não
/// precisa saber quem mais já ligou para a mesma pessoa. O mesmo vale para o
/// `MembroNovo` e o `MembroBanido`.
fn manda_a_lista_de_membros(server: &Server) -> bool {
    server.recepcao.is_none()
}

/// A lista de membros em quadros de [`ServerMessage::Membros`]: partes de até
/// [`seele_proto::control::MAX_MEMBROS_POR_PARTE`], e `fim` só na última.
///
/// Uma lista vazia ainda vira uma parte, vazia e com `fim`: é o `fim` que diz
/// a quem recebe que a lista acabou.
fn partes_dos_membros(membros: Vec<seele_proto::control::Membro>) -> Vec<ServerMessage> {
    if membros.is_empty() {
        return vec![ServerMessage::Membros { membros, fim: true }];
    }
    let quantas = membros
        .len()
        .div_ceil(seele_proto::control::MAX_MEMBROS_POR_PARTE);
    membros
        .chunks(seele_proto::control::MAX_MEMBROS_POR_PARTE)
        .enumerate()
        .map(|(posicao, parte)| ServerMessage::Membros {
            membros: parte.to_vec(),
            fim: posicao + 1 == quantas,
        })
        .collect()
}

/// Os banidos em quadros de [`ServerMessage::Banidos`]: partes de até
/// [`seele_proto::control::MAX_BANIDOS_POR_PARTE`], e `ultima` só na última.
///
/// Uma lista vazia ainda vira uma parte, vazia e com `ultima`: é ela que diz
/// a quem pediu que ninguém está banido, em vez de deixá-lo esperando.
fn partes_dos_banidos(banidos: Vec<seele_proto::control::Banido>) -> Vec<ServerMessage> {
    if banidos.is_empty() {
        return vec![ServerMessage::Banidos {
            banidos,
            ultima: true,
        }];
    }
    let quantas = banidos
        .len()
        .div_ceil(seele_proto::control::MAX_BANIDOS_POR_PARTE);
    banidos
        .chunks(seele_proto::control::MAX_BANIDOS_POR_PARTE)
        .enumerate()
        .map(|(posicao, parte)| ServerMessage::Banidos {
            banidos: parte.to_vec(),
            ultima: posicao + 1 == quantas,
        })
        .collect()
}

/// Os perfis em quadros de [`ServerMessage::Perfis`]: partes de até
/// [`seele_proto::perfil::MAX_PERFIS_POR_PARTE`], e `ultima` só na última.
///
/// Uma lista vazia ainda vira uma parte, vazia e com `ultima`: é ela que diz a
/// quem recebe que a lista acabou.
fn partes_dos_perfis(perfis: Vec<seele_proto::perfil::PerfilPublico>) -> Vec<ServerMessage> {
    if perfis.is_empty() {
        return vec![ServerMessage::Perfis {
            parte: perfis,
            ultima: true,
        }];
    }
    let quantas = perfis
        .len()
        .div_ceil(seele_proto::perfil::MAX_PERFIS_POR_PARTE);
    perfis
        .chunks(seele_proto::perfil::MAX_PERFIS_POR_PARTE)
        .enumerate()
        .map(|(posicao, parte)| ServerMessage::Perfis {
            parte: parte.to_vec(),
            ultima: posicao + 1 == quantas,
        })
        .collect()
}

/// **O número de protocolo a partir do qual uma conexão assina, sem pedir,
/// todo canal de texto que ela pode ler.**
///
/// # O defeito que isto conserta
///
/// A conversa de um canal só era difundida a quem tivesse mandado
/// `JoinChannel`, e o cliente só o manda ao **abrir** o canal. As não lidas e
/// as menções por canal (a mesa de texto da 1.0) contam o que chega: num canal
/// que a pessoa ainda não abriu nesta conexão não chegava nada, e a lista
/// mostrava zero com a conversa andando lá dentro. Depois de uma reconexão era
/// pior: só o canal aberto voltava a ser assinado, e os que já tinham sido
/// abertos antes da queda ficavam mudos.
///
/// # Por que aqui, e não o cliente assinando todos
///
/// Medido antes de decidir (10/11/2026):
///
/// - a lista de canais do `Session` é **inteira** (`read_server`), e o
///   `ChannelInfo` é `{id, name}`: o cliente não sabe quais ele pode ler;
/// - um `JoinChannel` de canal que a pessoa não lê responde com o alerta
///   `PermissionDenied` (R01, de propósito: a recusa de **abrir** tem de ser
///   vista). Assinar todos às cegas poria esse aviso na tela de quem entra num
///   servidor com um canal fechado, sem ter apertado nada;
///   e o alerta não diz de qual pedido é, então o cliente não tem como calá-lo;
/// - um canal criado depois, e uma permissão que muda, pediriam do cliente uma
///   assinatura nova que ele não tem como saber quando mandar.
///
/// A difusão já pergunta ao banco, por evento e por destinatário, se a pessoa
/// pode ler o canal ([`pode_ler_canal`]) — é o guarda do R01 e do R08. Deixar
/// essa pergunta ser a assinatura resolve os quatro casos de uma vez: a
/// entrada, a volta de uma queda (uma conexão nova nasce assinada), o canal
/// criado depois, e a permissão dada ou tirada com a sessão de pé. É o desenho
/// que o aviso de MOD já tem («pede a permissão, e não a assinatura»).
///
/// **O histórico não entra nisto.** Nada é lido do banco nem mandado a mais na
/// entrada: só passa a chegar o que for dito dali em diante. A página de um
/// canal continua sendo pedida quando ele é aberto (`FetchHistory`).
///
/// # O fio não muda, e um par 12 não vê diferença
///
/// Nenhum quadro novo e nenhum campo novo: são os mesmos `MessageReceived`,
/// `MessageEdited` e `MessageRemoved`. O que muda é a quem eles chegam, e só
/// para quem negociou o 13 — um cliente da 0.19 continua recebendo exatamente
/// os canais que assinou, que é o que ele conta e o que a placa de «mensagem
/// nova» dele espera. O `JoinChannel` continua valendo para todos, e a recusa
/// dele continua visível.
///
/// O custo: uma leitura do banco por destinatário por mensagem, agora também
/// para quem não está com o canal aberto. A `specs/04-servidor-seele.md`
/// dimensiona um servidor em cinquenta pessoas, e mensagem é ritmo de gente.
const ASSINA_O_QUE_LE_DESDE: u8 = 13;

/// Quais canais de texto esta conexão recebe: os que ela pediu, ou — desde o
/// [`ASSINA_O_QUE_LE_DESDE`] — todos. **Não é a permissão**: quem a confere é
/// [`pode_ler_canal`], por evento, antes de [`translate`].
#[derive(Debug, Clone, Copy)]
struct Assinatura<'a> {
    /// Os que a conexão pediu com `JoinChannel` (os canais que ela abriu).
    pedidos: &'a [ChannelId],
    /// Se ela recebe todo canal que pode ler, sem pedir.
    todos: bool,
}

impl<'a> Assinatura<'a> {
    /// A de uma conexão que negociou `versao` e pediu `pedidos`.
    const fn de(pedidos: &'a [ChannelId], versao: u8) -> Self {
        Self {
            pedidos,
            todos: versao >= ASSINA_O_QUE_LE_DESDE,
        }
    }

    /// Se o que se diz em `canal` é desta conexão.
    fn contem(self, canal: ChannelId) -> bool {
        self.todos || self.pedidos.contains(&canal)
    }
}

/// Decides whether an event concerns this connection, and what to send.
fn translate(
    event: &Event,
    channels: Assinatura<'_>,
    self_person: PersonId,
) -> Option<ServerMessage> {
    match event {
        // A subida medida andou. Todo mundo recebe, porque o `min` do §5.1 é
        // calculado em cada cliente e esta é uma das três pernas dele.
        Event::HostUplink { bps } => Some(ServerMessage::HostUplink { bps: *bps }),

        // E esta, ao contrário da de cima, é de uma pessoa só.
        //
        // O filtro está aqui e não em quem emite porque a `VoiceRoom` que mede
        // não conhece sessão nenhuma — o barramento é o único caminho de uma
        // para outra. Difundir contaria a toda a sala a qualidade da rede de
        // cada um, que é o oposto da promessa do ADR 0036.
        Event::UplinkLoss {
            person, fraction, ..
        } if *person == self_person => Some(ServerMessage::UplinkLoss {
            fraction: *fraction,
        }),
        Event::UplinkLoss { .. } => None,

        // Nunca por aqui. A audiência deste depende de `AdministerServer`, e
        // conferir permissão é uma pergunta ao banco — `translate` é síncrona e
        // não tem como fazê-la. Quem o entrega é o braço de eventos do laço, que
        // pode esperar. Ver o ADR 0038.
        Event::VoiceRoomOverHostUplink { .. } => None,
        // Atendido no laço (`crate::cego::e_para`), que pergunta ao banco.
        Event::Cego(_) => None,
        // Atendido no laço também: só a quem administra (ADR 0080).
        Event::AparenciaPublicaDefinida { .. } => None,
        // A imagem de alguém, para todo mundo. Sem filtro de canal nem de
        // sala: o roster é do servidor inteiro, e uma pessoa aparece em
        // qualquer lista onde tenha estado — a imagem tem de chegar junto.
        // O nome novo, para todo mundo. Sem filtro: uma pessoa aparece em
        // qualquer lista onde tenha estado, e o nome tem de chegar a todas.
        Event::PersonRenamed { person, nickname } => Some(ServerMessage::PersonRenamed {
            person: *person,
            nickname: nickname.clone(),
        }),
        Event::PersonIconChanged { person, icon } => Some(ServerMessage::PersonIconChanged {
            person: *person,
            icon: icon.clone(),
        }),
        // O perfil mudou: para todo mundo, como o nome. Um par 11 é calado por
        // `entende_a_mensagem`, no laço que escreve.
        Event::PerfilMudou(perfil) => Some(ServerMessage::PerfilMudou(perfil.clone())),
        // O selo do perfil: para todo mundo, como o perfil. Um par 17 é calado
        // por `entende_a_mensagem`.
        Event::SeloDoMembro { pessoa, selo } => Some(ServerMessage::SeloDoMembro {
            pessoa: *pessoa,
            selo: selo.clone(),
        }),
        // A recusa de um envio de imagem: só de quem enviou.
        Event::PerfilRecusado { pessoa, motivo } if *pessoa == self_person => {
            Some(ServerMessage::PerfilRecusado {
                motivo: *motivo,
                campos: Vec::new(),
            })
        }
        Event::PerfilRecusado { .. } => None,
        // Para todo mundo, pela mesma razão do nome: o FORA DO AR é do
        // servidor inteiro.
        Event::MembroNovo { membro } => Some(ServerMessage::MembroNovo {
            membro: membro.clone(),
        }),
        Event::MembroBanido { person } => Some(ServerMessage::MembroBanido { person: *person }),
        Event::MessagePosted(message) => {
            channels
                .contem(message.channel)
                .then(|| ServerMessage::MessageReceived {
                    channel: message.channel,
                    id: message.id,
                    author: message.author,
                    at_seconds: message.created_at,
                    author_nickname: message.author_nickname.clone(),
                    body: message.body.clone(),
                    replies_to: message.replies_to,
                    client_message_id: message.client_message_id,
                    attachment: message.attachment.clone(),
                })
        }
        // A retenção apagou histórico: todo mundo, sem filtro de canal, porque a
        // janela é por idade e atravessa os canais. Ver
        // `AlertReason::RetencaoApagouHistorico`.
        Event::CargosMudaram { quadro, .. } => Some(quadro.clone()),
        Event::HistoricoApagado { apagadas } => Some(ServerMessage::Alert {
            severity: AlertSeverity::Info,
            reason: AlertReason::RetencaoApagouHistorico {
                apagadas: *apagadas as u64,
            },
            operator_text: None,
        }),

        // **Só para quem escreveu.** Uma recusa é uma resposta a uma pessoa, e
        // não notícia da sala: difundi-la contaria a todo mundo que alguém
        // tentou escrever num canal que não podia.
        //
        // **Não passa pelo guarda de leitura de canal**, de propósito, e a razão
        // é a que faz este evento existir: uma das recusas possíveis é
        // justamente «você não pode escrever aqui», e num canal fechado o guarda
        // de leitura calaria a notícia. Quem tentou tem de saber que não passou.
        Event::MessageRejected {
            channel,
            author,
            client_message_id,
            reason,
        } if *author == self_person => {
            client_message_id.map(|client_message_id| ServerMessage::MessageRejected {
                channel: *channel,
                client_message_id,
                reason: *reason,
            })
        }
        Event::MessageRejected { .. } => None,

        Event::MessageEdited { channel, id, body } => {
            channels
                .contem(*channel)
                .then(|| ServerMessage::MessageEdited {
                    channel: *channel,
                    id: *id,
                    body: body.clone(),
                })
        }
        Event::MessageRemoved { channel, id } => {
            channels
                .contem(*channel)
                .then_some(ServerMessage::MessageRemoved {
                    channel: *channel,
                    id: *id,
                })
        }
        // Every voice room, and not only the one this connection is sitting in.
        //
        // The filter that used to be here — `voice_room == Some(*joined)` — is what
        // made four rooms out of five permanently empty on screen: a client was
        // told about arrivals in its own voice room and about nothing else, so the
        // occupants the v3 layout draws under every other voice room were data it had
        // never been sent. Reported from a real session as the voice_rooms showing
        // empty when they were not.
        //
        // Weighed against a count on `VoiceRoomInfo` and against a snapshot the
        // client asks for. The count is cheaper and loses the names the screen
        // is built around; the snapshot keeps the names and goes stale the
        // instant it lands, which is the same bug moving more slowly. This is
        // the only one of the three that is still true a second later.
        //
        // What it costs is that everybody learns where everybody is. That was
        // already the case: `Event::PersonState` — speaking, Sync Ratio, both
        // mutes — has always gone to every connection unfiltered, so a client
        // was already being told about people it had no seat for, and drew them
        // as ghosts with no room. `specs/04-servidor-seele.md` sizes a server at
        // fifty people and five voice_rooms, and the voice room list itself is not filtered
        // per person, so this reveals nothing that walking into the room would
        // not. ADR 0022 opens a server to the internet; what changes there is who
        // may hold an account, which is `crate::admissao`'s question, not this
        // one.
        //
        // Not echoed to the person who caused it: they already know.
        Event::PersonJoined {
            voice_room: joined,
            profile,
            ssrc,
        } => (profile.id != self_person).then(|| ServerMessage::PersonJoined {
            voice_room: *joined,
            profile: profile.clone(),
            ssrc: *ssrc,
        }),
        Event::PersonLeft {
            voice_room: left,
            person,
        } => (*person != self_person).then_some(ServerMessage::PersonLeft {
            voice_room: *left,
            person: *person,
        }),
        // Estes dois **também** não voltam para quem os causou: quem acabou de
        // conectar sabe que conectou, e quem saiu não está mais aqui para ler.
        Event::PersonPresent { quem } => {
            (quem.person != self_person).then(|| ServerMessage::PersonPresent {
                profile: PersonProfile {
                    id: quem.person,
                    nickname: quem.nickname.clone(),
                    roles: Vec::new(),
                    material_e2ee: None,
                },
                ssrc: quem.ssrc,
            })
        }
        Event::PersonGone { person } => {
            (*person != self_person).then_some(ServerMessage::PersonGone { person: *person })
        }
        // Como a chegada, não volta para quem a causou: a própria pessoa sabe
        // por onde entrou.
        Event::PelaPonte { person, ponte } => {
            (*person != self_person).then(|| ServerMessage::PelaPonte {
                pessoa: *person,
                ponte: ponte.clone(),
            })
        }
        // Echoed back to the person it describes, unlike the two above.
        //
        // "They already know" is true of joining and leaving — the client asked
        // for both — and false of everything in here. The Sync Ratio is measured
        // by the *server*, from QUIC's own view of the path, and this broadcast
        // is the only thing that carries it; `speaking` is decided by whether
        // audio is actually arriving, which is likewise the server's to know.
        // Filtering self out left every client's own roster row frozen at
        // `Person::new`'s defaults for the life of the session: nought per cent,
        // which by the three bands reads as critical, beside a telemetry bar
        // measuring the same connection at a hundred.
        //
        // The two flags it also carries are the person's own, so echoing them
        // costs nothing: the server is repeating what this client just said, and
        // a client that folds them back in lands on the value it sent.
        Event::PersonState(state) => Some(ServerMessage::PersonState(*state)),

        // Unfiltered, and to the person who caused it as well.
        //
        // Unlike a voice room arrival, a new room is not something a client can infer
        // from having asked: the identifier is the server's to assign, and the
        // maker needs it as much as everybody else does. Filtering self out here
        // would leave whoever made the room as the one person who cannot see it.
        Event::VoiceRoomCreated { voice_room } => Some(ServerMessage::VoiceRoomCreated {
            voice_room: voice_room.clone(),
        }),
        Event::ChannelCreated { channel } => Some(ServerMessage::ChannelCreated {
            channel: channel.clone(),
        }),
        Event::VoiceRoomRenamed { voice_room, name } => Some(ServerMessage::VoiceRoomRenamed {
            voice_room: *voice_room,
            name: name.clone(),
        }),
        Event::ChannelRenamed { channel, name } => Some(ServerMessage::ChannelRenamed {
            channel: *channel,
            name: name.clone(),
        }),

        // Unfiltered, and to the person who asked as well, like the four above.
        // A header is drawn in every open window: filtering the asker out would
        // leave the one person who renamed the server reading the old name.
        Event::ServerRenamed { name } => Some(ServerMessage::ServerRenamed { name: name.clone() }),
        Event::ServerIconChanged { icon } => {
            Some(ServerMessage::ServerIconChanged { icon: icon.clone() })
        }
        // A todos, como o ícone; quem negociou menos que 18 fica de fora no
        // portão da escrita (`entende_a_mensagem`).
        Event::ServerBannerChanged { banner } => {
            Some(ServerMessage::ServerBannerChanged { banner: *banner })
        }
        // O ícone animado (protocolo 18), pela mesma porta do banner.
        Event::ServerIconImageChanged { icone } => {
            Some(ServerMessage::ServerIconImageChanged { icone: *icone })
        }
        // A todos, como o banner: o teto é do servidor, e quem pode transmitir
        // é quase todo mundo. Quem negociou menos que 18 fica de fora no
        // portão da escrita.
        Event::TetoDaTela { teto } => Some(crate::persistence::tela_teto::mensagem(*teto)),
        // A todos, inclusive à janela de quem pediu a troca: ela também desenha
        // a sessão, e é por este quadro que a casca sabe que o tema publicado é
        // outro (rascunho da API 6, §9).
        Event::TemaMudou { tema } => Some(ServerMessage::TemaMudou { tema: tema.clone() }),
        // A todos os que chegaram até aqui: quem não pode ler o canal já ficou
        // de fora, no laço, antes de `translate`. A janela de quem fez o pedido
        // também recebe (pergunta do PERFIS, 09/10).
        Event::ModAviso {
            mod_id,
            canal,
            carga,
        } => Some(ServerMessage::ModAviso {
            mod_id: mod_id.clone(),
            canal: *canal,
            carga: carga.clone(),
        }),

        // Acted on by the connection they name, in the loop, and carrying
        // nothing for anybody else. A move is visible to everybody as the
        // `PersonLeft` and `PersonJoined` that `assentar` sends, and a session
        // ending is visible as the `PersonLeft` that `serve` sends when the
        // connection is gone — so there is nothing to translate here, and
        // inventing something would be a second way to say what those already
        // say.
        //
        // `ServidorEncerrando` também: cada conexão o atende no laço, no braço
        // da expulsão, e o que o cliente lê é o `Disconnecting` que de lá sai.
        Event::SessionEnded { .. }
        | Event::PersonMoved { .. }
        // A chamada da conta noutro aparelho: cada conexão da pessoa a
        // atende no laço, que sabe qual conexão ela é (`translate` só sabe a
        // pessoa) e tem o assento local a desfazer quando foi tirada.
        | Event::ChamadaDaConta { .. }
        | Event::ServidorEncerrando { .. }
        // A virada da ligação: cada sessão a confere no laço, que sabe em que
        // ligação entrou.
        | Event::LigacaoVirou => None,

        // Unfiltered, like the four announcements above and for the same
        // reason: a room that goes on being drawn until the next handshake is a
        // room people keep trying to walk into. The person who asked included —
        // they need to stop drawing it as much as anybody.
        //
        // The connections that were *inside* the voice room, or had the Channel open,
        // never get here: the loop answers them itself and `continue`s, because
        // they have a connection to pull and a sentence to be told and this function
        // knows about neither.
        Event::VoiceRoomDeleted { voice_room } => Some(ServerMessage::VoiceRoomDeleted {
            voice_room: *voice_room,
        }),
        Event::ChannelDeleted { channel } => {
            Some(ServerMessage::ChannelDeleted { channel: *channel })
        }

        // ---- compartilhamento de tela ----
        //
        // Sem filtro, e a quem compartilha também. É o mesmo caso de
        // `VoiceRoomCreated` e por uma razão mais forte: o `ScreenId` é do servidor
        // para atribuir, e **quem compartilha precisa dele** antes de conseguir
        // abrir um fluxo. Filtrar a si mesmo aqui deixaria quem apertou o botão
        // como a única pessoa incapaz de transmitir.
        //
        // A todo mundo e não só à sala de voz: é a mesma escolha que `PersonJoined`
        // fez ao deixar de filtrar por sala, e pelo mesmo motivo — a v3 desenha
        // todas as salas de voz, e uma sala que não diz que está transmitindo é uma
        // sala em que ninguém sabe que há o que assistir. Não revela nada que
        // entrar na sala já não revelasse.
        Event::ScreenShareStarted {
            voice_room,
            person,
            screen,
        } => Some(ServerMessage::ScreenShareStarted {
            voice_room: *voice_room,
            person: *person,
            screen: *screen,
        }),
        Event::ScreenShareStopped { voice_room, screen } => {
            Some(ServerMessage::ScreenShareStopped {
                voice_room: *voice_room,
                screen: *screen,
            })
        }

        // A todo mundo, como o `ScreenShareStarted` de que ele é a continuação.
        //
        // Quem compartilha precisa de N para dividir o caminho do anfitrião
        // (§5.1) — é a razão de a mensagem existir. Quem assiste precisa dele
        // para a frase que o §5.1 desenha, «720p · 6 pessoas assistindo»: a
        // resolução muda porque N mudou, e uma tela que cai de degrau sem dizer
        // por quê é o produto sabendo algo que quem está na frente dele não
        // sabe. O `voice_room` não viaja porque `ScreenId` já é único neste servidor e
        // quem recebeu o `ScreenShareStarted` já sabe de que sala ele é.
        Event::ScreenViewers {
            voice_room: _,
            screen,
            quantos,
        } => Some(ServerMessage::ScreenViewers {
            tela: *screen,
            quantos: *quantos,
        }),

        // A exceção: este só vai para quem está compartilhando. Um quadro-chave
        // custa 65 KiB em 1080p — 446 ms do orçamento inteiro (§3.3) —, e
        // mandar o pedido para a sala inteira faria toda máquina que assiste
        // acordar para um pedido que não é dela.
        Event::KeyFrameRequested {
            screen,
            person,
            sharer,
        } => (*sharer == self_person).then_some(ServerMessage::KeyFrameRequested {
            screen: *screen,
            person: *person,
        }),

        // As duas exceções do caminho entre pares, pela mesma razão do
        // `KeyFrameRequested` acima: são endereçadas a uma pessoa. E aqui a
        // audiência estreita é **também** privacidade — cada mensagem carrega o
        // endereço e a impressão digital de alguém, e difundi-los à sala
        // inteira daria a topologia de rede de quem empresta a quem nunca vai
        // discar para ela. O §5 da spec de 05/09 nomeia privacidade como a
        // primeira das duas razões do opt-in; espalhar aqui o que o opt-in
        // guardou lá desfaria o opt-in.
        // As duas exceções do caminho entre pares, pela mesma razão do
        // `KeyFrameRequested` acima: são endereçadas a uma pessoa. E aqui a
        // audiência estreita é **também** privacidade — cada mensagem carrega o
        // endereço e a impressão digital de alguém, e difundi-los à sala
        // inteira daria a topologia de rede de quem empresta a quem nunca vai
        // discar para ela. O §5 da spec de 05/09 nomeia privacidade como a
        // primeira das duas razões do opt-in; espalhar aqui o que o opt-in
        // guardou lá desfaria o opt-in.
        Event::SirvaTelaPara {
            screen,
            quem_empresta,
            enderecos,
            impressao,
        } => (*quem_empresta == self_person).then(|| ServerMessage::SirvaTelaPara {
            screen: *screen,
            enderecos: enderecos.clone(),
            impressao: impressao.clone(),
        }),
        Event::AssistaTelaPor {
            screen,
            quem_assiste,
            enderecos,
            impressao,
        } => (*quem_assiste == self_person).then(|| ServerMessage::AssistaTelaPor {
            screen: *screen,
            enderecos: enderecos.clone(),
            impressao: impressao.clone(),
        }),

        Event::Apresentacao {
            motivo,
            para,
            com,
            papel,
            enderecos,
            impressao,
        } => {
            if *para != self_person {
                return None;
            }
            use crate::pares::{MotivoDaApresentacao as Motivo, Papel};
            let enderecos = enderecos.clone();
            let impressao = impressao.clone();
            Some(match (motivo, papel) {
                // O fio da tela é o de sempre, byte a byte.
                (Motivo::Tela { screen }, Papel::Serve) => ServerMessage::SirvaTelaPara {
                    screen: *screen,
                    enderecos,
                    impressao,
                },
                (Motivo::Tela { screen }, Papel::Busca) => ServerMessage::AssistaTelaPor {
                    screen: *screen,
                    enderecos,
                    impressao,
                },
                (Motivo::Tunel { mod_id, nome }, Papel::Serve) => ServerMessage::SirvaTunelPara {
                    mod_id: mod_id.clone(),
                    nome: nome.clone(),
                    quem: *com,
                    enderecos,
                    impressao,
                },
                (Motivo::Tunel { mod_id, nome }, Papel::Busca) => ServerMessage::AlcanceTunelPor {
                    mod_id: mod_id.clone(),
                    nome: nome.clone(),
                    quem: *com,
                    enderecos,
                    impressao,
                },
            })
        }

        // O canal que o repasse cortou por um motivo que não é a falta de
        // concessão (o teto de canais da máquina, ela ter saído): quem o abriu
        // fica sabendo o porquê, e não só vê o socket fechar.
        Event::TunelRecusado {
            para,
            mod_id,
            nome,
            motivo,
        } => (*para == self_person).then(|| ServerMessage::TunelRecusado {
            mod_id: mod_id.clone(),
            nome: nome.clone(),
            motivo: *motivo,
        }),
        // O túnel que acabou é dito a quem servia ou jogava, e a mais ninguém:
        // quem está noutro jogo não tem o que fazer com o fim deste. O corte
        // por versão (nada de 12 chega a um par 11) é de `entende_a_mensagem`,
        // no laço, como em toda mensagem nova.
        Event::TunelEncerrado {
            para,
            mod_id,
            nome,
            motivo,
        } => (*para == self_person).then(|| ServerMessage::TunelEncerrado {
            mod_id: mod_id.clone(),
            nome: nome.clone(),
            motivo: *motivo,
        }),
        // A retirada vai só à máquina que serve: é ela quem confere a ligação
        // direta, onde o servidor não vê os canais.
        Event::TunelRetirado {
            para,
            mod_id,
            nome,
            quem,
        } => (*para == self_person).then(|| ServerMessage::TunelRetirado {
            mod_id: mod_id.clone(),
            nome: nome.clone(),
            quem: *quem,
        }),
        // A máquina: o pedido, o aviso e a dispensa vão só a quem opera (ou foi
        // chamado a operar). A oferta mostra portas e comandos de uma máquina de
        // alguém; difundi-la contaria a todos o que roda na casa de uma pessoa.
        Event::PedidoDeMaquina {
            para,
            conexao: _,
            mod_id,
            hash,
            servidor,
            pedido_por,
            oferta,
            papel,
        } => (*para == self_person).then(|| ServerMessage::PedidoDeMaquina {
            mod_id: mod_id.clone(),
            hash: hash.clone(),
            servidor: servidor.clone(),
            pedido_por: *pedido_por,
            oferta: oferta.clone(),
            papel: *papel,
        }),
        Event::AvisoParaMaquina {
            para,
            conexao: _,
            mod_id,
            servidor,
            carga,
        } => (*para == self_person).then(|| ServerMessage::AvisoParaMaquina {
            mod_id: mod_id.clone(),
            servidor: servidor.clone(),
            carga: carga.clone(),
        }),
        Event::MaquinaDispensada {
            para,
            mod_id,
            servidor,
            motivo,
        } => (*para == self_person).then(|| ServerMessage::MaquinaDispensada {
            mod_id: mod_id.clone(),
            servidor: servidor.clone(),
            motivo: *motivo,
        }),
        // O livro mudou: é da metade de servidor, e não de cliente nenhum.
        Event::Maquina(_) => None,
    }
}

#[cfg(test)]
mod plano_de_midia {
    /// Toda mudança de sala tem de chegar ao plano de mídia.
    ///
    /// # Por que ler o próprio código, e não afirmar sobre um valor
    ///
    /// Porque a propriedade é invisível ao compilador e a qualquer asserção
    /// sobre uma sessão só. `current_voice_room` decide o plano de controle e
    /// `Midia::sala` decide para onde a voz vai; nada no tipo dos dois liga um
    /// ao outro. Uma sétima atribuição escrita amanhã sem a ponte compila,
    /// passa em todo teste que existe, e produz um defeito de uma forma cruel:
    /// a pessoa entra na sala, a lista mostra que ela entrou, o texto funciona,
    /// e a voz dela vai para a sala anterior — ou para lugar nenhum.
    ///
    /// A regra é estreita de propósito. Não se cobra que a ponte seja a linha
    /// seguinte por estilo: cobra-se porque ela **é** a única coisa que faz a
    /// atribuição valer, e separá-la da atribuição é o começo de esquecê-la.
    #[test]
    fn toda_troca_de_sala_atravessa_para_o_plano_de_midia() {
        let fonte = include_str!("session.rs");

        let mut linhas = fonte.lines().enumerate().peekable();
        let mut atribuicoes = 0_usize;
        let mut orfas = Vec::new();

        while let Some((numero, linha)) = linhas.next() {
            let corte = linha.trim();
            // A declaração não é uma troca, e o `Midia::entrou` que a segue não
            // existiria: a tarefa de mídia nasce logo depois dela.
            let e_troca = corte.starts_with("current_voice_room = ") && corte.ends_with(';');
            // O `take` que tira a conexão da sala conta como troca pelo mesmo
            // motivo, escrito com `if let` ou com `let` solto — a saída passou a
            // ser incondicional para não deixar de corrigir dessincronia.
            let e_take = corte == "if let Some(id) = current_voice_room.take() {"
                || (corte.starts_with("let ") && corte.ends_with("= current_voice_room.take();"));
            if !e_troca && !e_take {
                continue;
            }
            atribuicoes += 1;
            let seguinte = linhas.peek().map(|(_, texto)| texto.trim()).unwrap_or("");
            if seguinte != "midia.entrou(current_voice_room);" {
                orfas.push(numero + 1);
            }
        }

        assert!(
            orfas.is_empty(),
            "estas linhas movem `current_voice_room` e não avisam o plano de mídia: {orfas:?}\n\
             A voz é encaminhada a partir de `Midia::sala`, e não deste valor. Sem a ponte, \
             quem trocar de sala continua falando para a sala de antes — e a lista de pessoas \
             mostra a mudança, então nada na tela contradiz o defeito."
        );
        // Se as trocas sumirem, este guarda passa a não guardar nada e ninguém
        // percebe. O número não precisa estar certo; precisa não ser zero.
        assert!(
            atribuicoes >= 6,
            "só {atribuicoes} trocas de sala encontradas — o guarda perdeu o alvo"
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "num teste, o pânico é o relatório"
)]
mod versao_no_fio {
    use super::*;

    /// **Toda escrita do fluxo de controle diz com que carimbo sai.**
    ///
    /// Depois do `Hello`, o par lê o número negociado, e antes dele o carimbo
    /// que mandou (adendo de 08/10/2026, §4). Na 1.0 os dois são 9 e o
    /// `frame::write` de sempre daria o mesmo quadro — e por isso nenhum teste
    /// de fio pegaria uma escrita nova que o esquecesse. Ela só apareceria na
    /// primeira 1.x, como um quadro que a 1.0 não lê.
    ///
    /// Este guarda lê a fonte: nenhuma linha de código antes do primeiro
    /// `#[cfg(test)]` chama `frame::write(`, que carimba com o número desta
    /// build. E, para o corte não esconder código de produção, tudo o que vem
    /// depois dele no nível de cima é módulo de teste.
    #[test]
    fn nenhuma_escrita_da_sessao_sai_sem_o_carimbo() {
        let fonte = include_str!("session.rs");
        let (producao, testes) = fonte.split_at(fonte.find("#[cfg(test)]").unwrap());

        let sem_carimbo: Vec<String> = producao
            .lines()
            .enumerate()
            .filter(|(_, linha)| !linha.trim_start().starts_with("//"))
            .filter(|(_, linha)| linha.contains("frame::write("))
            .map(|(numero, linha)| format!("{}: {}", numero + 1, linha.trim()))
            .collect();
        assert!(
            sem_carimbo.is_empty(),
            "escrita do fluxo de controle sem o carimbo negociado — use \
             `frame::write_em(send, versao, …)`: {sem_carimbo:?}"
        );

        let fora_de_modulo: Vec<&str> = testes
            .lines()
            .filter(|linha| linha.starts_with(|c: char| c.is_ascii_lowercase()))
            .filter(|linha| !linha.starts_with("mod "))
            .collect();
        assert!(
            fora_de_modulo.is_empty(),
            "há código no nível de cima depois do primeiro `#[cfg(test)]`, e o \
             guarda não o lê: {fora_de_modulo:?}"
        );
    }

    /// Uma amostra do que mudou de número ao longo da história: o que nasceu
    /// na v2, na v4, na v6, na v7, na v8 e na própria 1.0, e um motivo novo
    /// dentro de um quadro antigo.
    fn amostra() -> Vec<(ServerMessage, &'static str)> {
        let enderecos = vec![std::net::SocketAddr::from(([203, 0, 113, 9], 8383))];
        vec![
            (ServerMessage::UplinkLoss { fraction: 0.0 }, "UplinkLoss"),
            (
                ServerMessage::SirvaTelaPara {
                    screen: ScreenId(7),
                    enderecos: enderecos.clone(),
                    impressao: "a".repeat(64),
                },
                "SirvaTelaPara",
            ),
            (
                ServerMessage::AssistaTelaPor {
                    screen: ScreenId(7),
                    enderecos,
                    impressao: "a".repeat(64),
                },
                "AssistaTelaPor",
            ),
            (
                ServerMessage::ModReply {
                    request: 1,
                    part: 0,
                    total: 1,
                    payload: "{}".into(),
                },
                "ModReply",
            ),
            (
                ServerMessage::Instancia {
                    identidade: String::new(),
                },
                "Instancia",
            ),
            (
                ServerMessage::MessageRejected {
                    channel: ChannelId(1),
                    client_message_id: seele_proto::ids::ClientMessageId(1),
                    reason: seele_proto::control::MessageRefusal::NoSuchChannel,
                },
                "MessageRejected",
            ),
            (
                ServerMessage::Alert {
                    severity: AlertSeverity::Info,
                    reason: AlertReason::RetencaoApagouHistorico { apagadas: 1 },
                    operator_text: None,
                },
                "Alert com RetencaoApagouHistorico",
            ),
            (
                ServerMessage::Disconnecting {
                    reason: DisconnectReason::ModsDeOutraApi { apis: 1 << 7 },
                },
                "Disconnecting com ModsDeOutraApi",
            ),
        ]
    }

    /// **Tudo sai para quem negociou o mais velho que esta build fala** — o
    /// 10, o primeiro da linha 2, desde a 0.17. Sem esta metade, um portão que
    /// barrasse todo mundo passaria no teste de baixo e desligaria a malha, a
    /// ponte dos MODs e as recusas sem deixar rastro — o produto sabendo e não
    /// contando.
    #[test]
    fn toda_mensagem_de_hoje_sai_para_quem_negociou_o_mais_velho_da_linha() {
        let mais_velho = seele_proto::version::oldest_supported_version();
        assert_eq!(mais_velho, seele_proto::version::PRIMEIRO_DA_LINHA_DOIS);
        for (mensagem, nome) in amostra() {
            assert!(
                entende_a_mensagem(&mensagem, mais_velho),
                "{nome} deixou de sair para quem fala o {mais_velho}"
            );
        }
    }

    /// **Nada sai para um número abaixo da linha 1.** Nenhuma sessão viva
    /// negocia abaixo do 9 — o portão é vácuo hoje, e é este teste que diz
    /// que ele ainda morde no dia em que alguém o desligar. Os portões antigos
    /// (`>= 2` a `>= 8`) e a história deles estão no doc de
    /// `seele_proto::vocabulario::desde`.
    #[test]
    fn nada_sai_para_um_numero_abaixo_da_linha_1() {
        for versao in 0..seele_proto::version::PRIMEIRO_DA_LINHA_UM {
            for (mensagem, nome) in amostra() {
                assert!(
                    !entende_a_mensagem(&mensagem, versao),
                    "{nome} saiu para quem fala o {versao}"
                );
            }
        }
    }

    /// A razão de MOD sai como é para quem fala o 9, e vira `Incompatible`,
    /// que toda build lê, para quem está abaixo do limiar do anúncio.
    #[test]
    fn a_razao_de_mod_sai_para_quem_a_entende_e_vira_incompatible_para_o_resto() {
        let hoje = seele_proto::version::PROTOCOL_VERSION;
        let razao = DisconnectReason::ModsDeOutraApi { apis: 1 << 7 };
        assert_eq!(
            recusa_de_mod(hoje, hoje, razao, String::new()).reason,
            razao
        );
        assert_eq!(
            recusa_de_mod(hoje, hoje + 1, razao, String::new()).reason,
            DisconnectReason::Incompatible
        );
        // E a tabela, e não só o limiar: com o limiar no 8, quem fala o 8 ainda
        // não lê uma razão que nasceu no 9 (o primeiro da linha 1).
        let antes_da_um = seele_proto::version::PRIMEIRO_DA_LINHA_UM - 1;
        assert_eq!(
            recusa_de_mod(antes_da_um, antes_da_um, razao, String::new()).reason,
            DisconnectReason::Incompatible
        );
    }
}

/// O anúncio e o aceite dos MODs, sobre fluxos QUIC de verdade. ADR 0045.
///
/// # Por que os fluxos são de verdade e o `Hello` não é
///
/// Estes testes nasceram quando o aperto de mão inteiro não podia ser
/// percorrido: ele começa por `version::negotiate`, e o anúncio pedia
/// [`seele_proto::mods::VERSAO_DO_ANUNCIO`], então uma acima da versão global —
/// pelo contrato de integração conjunta que aquela constante carregava. **Esse
/// contrato foi cumprido em 14/09/2026** e o limiar padrão passou a ser
/// alcançável; o aperto de mão completo, das duas pontas de produção, está em
/// `tests/aceite_dos_mods.rs`.
///
/// A forma daqui continua valendo e não foi desfeita, porque é ela que cobre o
/// limiar declarado: estes testes abrem uma conexão QUIC de verdade, entregam as
/// duas pontas do fluxo de controle à mesma função que o aperto de mão chama, e
/// fixam o limiar do anúncio por [`crate::ServerConfig::versao_do_anuncio`] — o mesmo
/// caminho que `tests/aceite_dos_mods.rs` usa para pôr um cliente de produção do
/// outro lado. **O que corre é o código de produção, sobre bytes de produção, na
/// versão que um `Hello` de verdade negocia**: nada de versão forjada.
///
/// A outra metade — as duas pontas de produção completando o aceite juntas —
/// está em `tests/aceite_dos_mods.rs`, que é o único crate onde as duas cabem.
#[cfg(test)]
mod o_aceite_dos_mods {
    use std::net::SocketAddr;
    use std::sync::Arc;

    use seele_proto::version::PROTOCOL_VERSION;

    use super::*;
    use crate::persistence::mods::{disable, enable, EnabledMod};
    use crate::persistence::Location;

    /// Um fluxo de controle de verdade, com as quatro pontas na mão.
    struct Fluxo {
        servidor_envia: crate::transporte::Envio,
        servidor_recebe: crate::transporte::Recebe,
        cliente_envia: crate::transporte::Envio,
        cliente_recebe: crate::transporte::Recebe,
        // Vivo enquanto o teste correr: as pontas são donas dos sockets, e a
        // conexão que cai fecha os canais dela.
        _par: seele_enlace::teste::ParDeTeste,
    }

    /// Abre um par de verdade do enlace (ICE, DTLS e SCTP em 127.0.0.1) e
    /// entrega o `ctl` dos dois lados, na posição em que o aperto de mão o
    /// deixa: com o servidor já tendo lido um quadro do cliente.
    async fn fluxo() -> anyhow::Result<Fluxo> {
        let par = seele_enlace::teste::par_em_loopback().await;
        let (mut cliente_envia, cliente_recebe) = par
            .cliente
            .controle()
            .ok_or_else(|| anyhow::anyhow!("o cliente não tem ctl"))?;
        let (servidor_envia, mut servidor_recebe) = par
            .anfitriao
            .controle()
            .ok_or_else(|| anyhow::anyhow!("o anfitrião não tem ctl"))?;
        frame::write(&mut cliente_envia, &ClientMessage::Ping { timestamp: 0 }).await?;
        let _: ClientMessage = frame::read(&mut servidor_recebe).await?;

        Ok(Fluxo {
            servidor_envia,
            servidor_recebe,
            cliente_envia,
            cliente_recebe,
            _par: par,
        })
    }

    /// Um servidor de verdade, em memória, sem ninguém atendendo.
    ///
    /// Não roda o laço: o que estes testes chamam é uma etapa do aperto de mão,
    /// e ela só precisa do banco e do estado compartilhado.
    ///
    /// `limiar` é a versão a partir da qual o anúncio sai. Quem quer provar o
    /// portão passa [`PROTOCOL_VERSION`], que é o que um `Hello` de verdade
    /// negocia e é o padrão desde que a versão global alcançou o anúncio; quem
    /// quer provar a dormência passa um número acima dela.
    async fn servidor_com_limiar(limiar: u8) -> anyhow::Result<Arc<crate::Daemon>> {
        let config = crate::ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            versao_do_anuncio: limiar,
            ..crate::ServerConfig::default()
        };
        Ok(Arc::new(crate::Daemon::bind(config).await?))
    }

    /// Um servidor com o portão dos MODs **de pé**, no limiar que roda hoje.
    async fn servidor() -> anyhow::Result<Arc<crate::Daemon>> {
        servidor_com_limiar(PROTOCOL_VERSION).await
    }

    /// Um servidor com o portão **dormente**: limiar acima da versão global.
    ///
    /// Nenhuma conexão pode negociar acima de `PROTOCOL_VERSION`, então aqui não
    /// existe par capaz de ler o anúncio. Era o estado de todo servidor até
    /// 14/09/2026, quando a integração conjunta com a malha subiu a versão
    /// global para 5 e ela alcançou `seele_proto::mods::VERSAO_DO_ANUNCIO`.
    async fn servidor_dormente() -> anyhow::Result<Arc<crate::Daemon>> {
        servidor_com_limiar(PROTOCOL_VERSION.saturating_add(1)).await
    }

    fn linha(id: &str, hash_de: u8, no_servidor: bool) -> EnabledMod {
        EnabledMod {
            id: id.to_owned(),
            version: "1.0.0".to_owned(),
            hash: format!("{hash_de:02x}").repeat(32),
            repo: "https://github.com/seele/exemplo".to_owned(),
            reach: vec!["ler".to_owned()],
            server_half: no_servidor,
            api: 6,
            tema: false,
            plataformas: None,
        }
    }

    async fn habilitar(daemon: &crate::Daemon, ligado: &EnabledMod) {
        let banco = daemon.server().persistence.lock().await;
        enable(&banco, ligado).expect("habilitar");
    }

    /// **O anúncio.** Identidade, versão e hash — e o que a tela de aceite tem
    /// de dizer antes de qualquer byte ser baixado, inclusive que este MOD roda
    /// na máquina de quem hospeda.
    #[tokio::test(flavor = "multi_thread")]
    async fn o_servidor_anuncia_os_mods_por_identidade_versao_e_hash() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        habilitar(&daemon, &linha("seele/bot", 0xa1, true)).await;

        let mut fluxo = fluxo().await?;
        let servidor = Arc::clone(daemon.server());
        let etapa = tokio::spawn(async move {
            exigir_aceite_dos_mods(
                &mut fluxo.servidor_envia,
                &mut fluxo.servidor_recebe,
                &servidor,
                PROTOCOL_VERSION,
            )
            .await
            .map_err(|recusa| recusa.reason)
        });

        // Este teste não roda a etapa e o cliente no mesmo lugar porque os dois
        // esperam um pelo outro: a etapa escreve e fica esperando a resposta.
        let mut cliente_recebe = fluxo.cliente_recebe;
        // Na versão de agora as plataformas vêm imediatamente antes do anúncio.
        let ServerMessage::PlataformasDosMods { mods: plataformas } =
            frame::read::<ServerMessage>(&mut cliente_recebe).await?
        else {
            anyhow::bail!("o servidor não disse as plataformas antes do anúncio");
        };
        let ServerMessage::ModsExigidos { mods, conjunto } =
            frame::read::<ServerMessage>(&mut cliente_recebe).await?
        else {
            anyhow::bail!("o servidor não anunciou os MODs");
        };
        assert_eq!(plataformas.len(), 1);
        assert_eq!(plataformas[0].hash, mods[0].hash);

        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].id, "seele/bot");
        assert_eq!(mods[0].version, "1.0.0");
        assert_eq!(mods[0].hash, "a1".repeat(32));
        assert_eq!(mods[0].repo, "https://github.com/seele/exemplo");
        assert_eq!(mods[0].reach, vec!["ler"]);
        assert!(
            mods[0].no_servidor,
            "o anúncio não disse que este MOD roda na máquina de quem hospeda"
        );
        assert!(
            !conjunto.is_empty(),
            "o anúncio veio sem a identidade do conjunto, que é contra o que o \
             aceite é guardado"
        );

        // E o aceite fecha a etapa com a mesma identidade que foi anunciada.
        frame::write(
            &mut fluxo.cliente_envia,
            &ClientMessage::AceitarMods {
                conjunto: conjunto.clone(),
            },
        )
        .await?;
        assert_eq!(etapa.await?, Ok(conjunto));
        Ok(())
    }

    /// **A recusa.** Quem lê e diz que não, não entra — e o motivo é o dele, e
    /// não «credencial recusada».
    #[tokio::test(flavor = "multi_thread")]
    async fn quem_recusa_os_mods_nao_passa_do_anuncio() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        habilitar(&daemon, &linha("seele/cor", 0xa1, false)).await;

        let mut fluxo = fluxo().await?;
        let servidor = Arc::clone(daemon.server());
        let etapa = tokio::spawn(async move {
            exigir_aceite_dos_mods(
                &mut fluxo.servidor_envia,
                &mut fluxo.servidor_recebe,
                &servidor,
                PROTOCOL_VERSION,
            )
            .await
            .map_err(|recusa| recusa.reason)
        });

        let mut cliente_recebe = fluxo.cliente_recebe;
        let _ = frame::read::<ServerMessage>(&mut cliente_recebe).await?;
        frame::write(&mut fluxo.cliente_envia, &ClientMessage::RecusarMods).await?;

        assert_eq!(etapa.await?, Err(DisconnectReason::ModsRecusados));
        Ok(())
    }

    /// **O aceite de ontem não vale hoje.** ADR 0045: «um servidor que troca de
    /// MOD pergunta de novo». Este é o caso da reconexão: a máquina tem um
    /// aceite guardado, o servidor trocou de MOD desde então, e o sim antigo
    /// não abre a porta.
    #[tokio::test(flavor = "multi_thread")]
    async fn um_aceite_de_outro_conjunto_nao_reabre_a_porta() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        habilitar(&daemon, &linha("seele/cor", 0xa1, false)).await;

        // O que a máquina guardou na visita anterior.
        let antes = {
            let banco = daemon.server().persistence.lock().await;
            crate::mods::anuncio::conjunto_exigido(&banco)
                .expect("montar")
                .identidade
        };

        // E o servidor trocou de MOD entre uma visita e outra.
        habilitar(&daemon, &linha("seele/bot", 0xb2, true)).await;
        let agora = {
            let banco = daemon.server().persistence.lock().await;
            crate::mods::anuncio::conjunto_exigido(&banco)
                .expect("montar")
                .identidade
        };
        assert_ne!(antes, agora, "o conjunto não mudou; o teste não testa nada");

        let mut fluxo = fluxo().await?;
        let servidor = Arc::clone(daemon.server());
        let etapa = tokio::spawn(async move {
            exigir_aceite_dos_mods(
                &mut fluxo.servidor_envia,
                &mut fluxo.servidor_recebe,
                &servidor,
                PROTOCOL_VERSION,
            )
            .await
            .map_err(|recusa| recusa.reason)
        });

        let mut cliente_recebe = fluxo.cliente_recebe;
        let _ = frame::read::<ServerMessage>(&mut cliente_recebe).await?;
        frame::write(
            &mut fluxo.cliente_envia,
            &ClientMessage::AceitarMods { conjunto: antes },
        )
        .await?;

        assert_eq!(etapa.await?, Err(DisconnectReason::ModsRecusados));
        Ok(())
    }

    /// Desabilitar também troca o conjunto, e o aceite de quando o MOD estava
    /// ligado deixa de valer. Tirar é uma mudança como pôr.
    #[tokio::test(flavor = "multi_thread")]
    async fn desabilitar_um_mod_tambem_invalida_o_aceite_anterior() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        habilitar(&daemon, &linha("seele/cor", 0xa1, false)).await;
        habilitar(&daemon, &linha("seele/bot", 0xb2, true)).await;
        let antes = {
            let banco = daemon.server().persistence.lock().await;
            crate::mods::anuncio::conjunto_exigido(&banco)
                .expect("montar")
                .identidade
        };

        {
            let banco = daemon.server().persistence.lock().await;
            disable(&banco, "seele/bot").expect("desabilitar");
        }

        let mut fluxo = fluxo().await?;
        let servidor = Arc::clone(daemon.server());
        let etapa = tokio::spawn(async move {
            exigir_aceite_dos_mods(
                &mut fluxo.servidor_envia,
                &mut fluxo.servidor_recebe,
                &servidor,
                PROTOCOL_VERSION,
            )
            .await
            .map_err(|recusa| recusa.reason)
        });

        let mut cliente_recebe = fluxo.cliente_recebe;
        let _ = frame::read::<ServerMessage>(&mut cliente_recebe).await?;
        frame::write(
            &mut fluxo.cliente_envia,
            &ClientMessage::AceitarMods { conjunto: antes },
        )
        .await?;

        assert_eq!(etapa.await?, Err(DisconnectReason::ModsRecusados));
        Ok(())
    }

    /// **Um servidor sem MOD não muda de comportamento.** Nenhum quadro sai,
    /// nada é esperado, e a etapa devolve na hora — que é o que mantém todo
    /// servidor de hoje trocando exatamente os quadros que trocava.
    #[tokio::test(flavor = "multi_thread")]
    async fn um_servidor_sem_mod_nao_anuncia_nem_espera() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        let mut fluxo = fluxo().await?;

        let aceito = exigir_aceite_dos_mods(
            &mut fluxo.servidor_envia,
            &mut fluxo.servidor_recebe,
            daemon.server(),
            PROTOCOL_VERSION,
        )
        .await
        .map_err(|recusa| recusa.reason)
        .expect("um servidor sem MOD não recusa ninguém");
        assert!(!aceito.is_empty(), "o conjunto vazio também tem identidade");

        // E nada foi escrito para o outro lado. Um `read` com prazo é a única
        // forma de provar ausência num fluxo que continua aberto.
        let quadro = tokio::time::timeout(
            std::time::Duration::from_millis(300),
            frame::read::<ServerMessage>(&mut fluxo.cliente_recebe),
        )
        .await;
        assert!(
            quadro.is_err(),
            "um servidor sem MOD mandou um quadro que não existia antes desta mudança"
        );
        Ok(())
    }

    /// Uma linha habilitada com hash que não é hash tranca a porta, e o motivo
    /// não é sobre a credencial de quem tentou entrar.
    #[tokio::test(flavor = "multi_thread")]
    async fn um_servidor_que_nao_consegue_se_descrever_nao_admite_ninguem() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        let mut torta = linha("seele/primeiro", 0x00, false);
        torta.hash = String::new();
        habilitar(&daemon, &torta).await;

        let mut fluxo = fluxo().await?;
        let recusa = exigir_aceite_dos_mods(
            &mut fluxo.servidor_envia,
            &mut fluxo.servidor_recebe,
            daemon.server(),
            PROTOCOL_VERSION,
        )
        .await
        .map_err(|recusa| recusa.reason);
        assert_eq!(recusa, Err(DisconnectReason::ModsIndisponiveis));
        Ok(())
    }

    /// **Quem não alcança a versão do anúncio não entra, e não recebe um quadro
    /// que mataria o fluxo de controle dele.**
    ///
    /// É o comportamento que vale hoje para todo cliente publicado, e o motivo
    /// é o verdadeiro: a build dele não tem como ser informada do que este
    /// servidor exige.
    #[tokio::test(flavor = "multi_thread")]
    async fn um_par_velho_e_recusado_sem_receber_o_anuncio() -> anyhow::Result<()> {
        let daemon = servidor().await?;
        habilitar(&daemon, &linha("seele/cor", 0xa1, false)).await;

        let mut fluxo = fluxo().await?;
        let recusa = exigir_aceite_dos_mods(
            &mut fluxo.servidor_envia,
            &mut fluxo.servidor_recebe,
            daemon.server(),
            seele_proto::mods::VERSAO_DO_ANUNCIO - 1,
        )
        .await
        .map_err(|recusa| recusa.reason);
        assert_eq!(recusa, Err(DisconnectReason::Incompatible));

        let quadro = tokio::time::timeout(
            std::time::Duration::from_millis(300),
            frame::read::<ServerMessage>(&mut fluxo.cliente_recebe),
        )
        .await;
        assert!(
            quadro.is_err(),
            "o anúncio saiu para um par que não sabe decodificá-lo, e o fluxo de \
             controle dele morre sem uma palavra"
        );
        Ok(())
    }

    // ------------------------------------------- o portão enquanto dorme
    //
    // Os testes acima correm com o portão de pé, que é o de todo servidor desde
    // que a versão global alcançou a do anúncio. Estes dois correm com o portão
    // dormente — um limiar que nenhum par pode negociar — e provam o contrário:
    // que nesse estado ele **não** recusa ninguém, porque não existe par capaz
    // de aceitar.
    //
    // Eles são o guarda de uma regressão de verdade, e não uma hipótese: na
    // primeira versão daquela entrega, habilitar um MOD passou a recusar toda
    // entrada com `Incompatible` num servidor que funcionava — e sem dar a
    // ninguém a chance de aceitar, porque o anúncio não tinha como sair.
    //
    // Continuam aqui porque o ramo dormente continua no código, à espera da
    // próxima variante que nascer adiantada: «existir não é funcionar», e um
    // ramo que ninguém exercita apodrece em silêncio.

    /// **Com o portão dormente, habilitar um MOD não tranca a porta.**
    ///
    /// Se nenhum par alcança o anúncio, recusar seria cem por cento de recusa
    /// em troca de nada. Quem hospeda lê o aviso no log; quem entra entra, como
    /// entrava antes de o anúncio existir.
    #[tokio::test(flavor = "multi_thread")]
    async fn com_o_portao_dormente_habilitar_um_mod_nao_recusa_ninguem() -> anyhow::Result<()> {
        let daemon = servidor_dormente().await?;
        habilitar(&daemon, &linha("seele/bot", 0xa1, true)).await;

        let mut fluxo = fluxo().await?;
        let aceito = exigir_aceite_dos_mods(
            &mut fluxo.servidor_envia,
            &mut fluxo.servidor_recebe,
            daemon.server(),
            PROTOCOL_VERSION,
        )
        .await
        .map_err(|recusa| recusa.reason)
        .expect("um MOD habilitado trancou um servidor que ninguém consegue sequer perguntar");
        assert!(!aceito.is_empty(), "todo conjunto tem identidade");

        // E nada saiu no fio: mandar o anúncio a um par que não conhece a
        // variante mataria o fluxo de controle dele.
        let quadro = tokio::time::timeout(
            std::time::Duration::from_millis(300),
            frame::read::<ServerMessage>(&mut fluxo.cliente_recebe),
        )
        .await;
        assert!(
            quadro.is_err(),
            "o anúncio saiu num limiar que nenhum par alcança"
        );
        Ok(())
    }

    /// **E uma linha de banco estragada também não tranca.**
    ///
    /// O hash vazio é o caso que o plano do núcleo local mandou escrever à mão,
    /// e ele está nomeado em `NaoDaParaAnunciar::HashQueNaoEHash`. Com o portão
    /// de pé ele barra todo mundo, e é o certo — ver o teste irmão acima. Com o
    /// portão dormente, barrar seria trancar um servidor que funcionava por uma
    /// exigência que não vale no fio.
    #[tokio::test(flavor = "multi_thread")]
    async fn com_o_portao_dormente_uma_linha_estragada_nao_tranca_o_servidor() -> anyhow::Result<()>
    {
        let daemon = servidor_dormente().await?;
        let mut torta = linha("seele/primeiro", 0x00, false);
        torta.hash = String::new();
        habilitar(&daemon, &torta).await;

        let mut fluxo = fluxo().await?;
        let aceito = exigir_aceite_dos_mods(
            &mut fluxo.servidor_envia,
            &mut fluxo.servidor_recebe,
            daemon.server(),
            PROTOCOL_VERSION,
        )
        .await
        .map_err(|recusa| recusa.reason)
        .expect("uma linha com hash vazio trancou o servidor antes de o anúncio existir");
        assert!(!aceito.is_empty(), "todo conjunto tem identidade");
        Ok(())
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "num teste, o pânico é o relatório"
)]
mod fim_de_tela_por_sessao {
    use std::sync::Arc;

    use seele_proto::ids::{PersonId, ScreenId, SessionId, VoiceRoomId};
    use tokio::sync::{broadcast, Mutex};

    use crate::persistence::{Location, Persistence};
    use crate::server::{spawn_writer, Event, Server, Telas};

    /// Um servidor de mentira, com só o que o fim de tela toca: o registro das
    /// transmissões e o barramento por onde o fim é anunciado.
    fn servidor() -> Server {
        let persistence = Arc::new(Mutex::new(
            Persistence::open(&Location::Memory).expect("banco em memória"),
        ));
        let (events, _) = broadcast::channel(64);
        let writes = spawn_writer(Arc::clone(&persistence), events.clone());
        Server {
            esperas: Arc::new(std::sync::Mutex::new(Default::default())),
            mods_em_curso: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            pacotes_conferidos: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            avisador: Arc::new(crate::mods::aviso::Avisador::default()),
            avisador_de_maquinas: Arc::new(crate::mods::aviso::Avisador::default()),
            impressao: [0; 32],
            recepcao: None,
            nuvem: None,
            cego: None,
            persistence,
            events,
            writes,
            slots: Arc::new(Mutex::new(crate::server::Slots::default())),
            occupancy: Arc::new(Mutex::new(crate::server::Occupancy::default())),
            presentes: Arc::new(Mutex::new(crate::server::Presentes::default())),
            subida: Arc::new(Mutex::new(crate::tela::Subida::nova())),
            portaria: Arc::new(Mutex::new(crate::taxa::Portaria::nova())),
            atrasos: Arc::new(crate::server::Atrasos::default()),
            desconhecidas: Arc::new(crate::server::MensagensDesconhecidas::default()),
            desassentamentos: Arc::new(crate::server::Desassentamentos::default()),
            pares: Arc::new(Mutex::new(crate::pares::Pares::default())),
            tuneis: std::sync::Mutex::new(crate::tuneis::Tuneis::default()),
            maquinas: std::sync::Mutex::new(crate::maquinas::Maquinas::default()),
            malha_para_tuneis: true,
            prazo_da_maquina_sumida: crate::PRAZO_DA_MAQUINA_SUMIDA,
            versao_do_anuncio: seele_proto::mods::VERSAO_DO_ANUNCIO,
            telas: Arc::new(Mutex::new(Telas::default())),
            anexos: None,
            perfis: None,
            caminho_bps: None,
            teto_da_tela: Arc::new(std::sync::Mutex::new(None)),
            selos: Arc::default(),
            // Nenhum destes testes executa MOD: eles medem o fim de tela. Sem
            // pasta, um pedido de MOD é recusado antes de chegar ao runtime, que
            // é a resposta certa para um servidor que não hospeda nenhum.
            mods_dir: None,
            conjunto_a_distancia: crate::mods::a_distancia::ConjuntoADistancia::default(),
        }
    }

    /// As salas de voz que o fim de tela agora atravessa: ele devolve ao
    /// servidor os repasses que o par deixou órfãos, e para isso precisa de quem
    /// falar com a sala. Nenhum destes testes abre sala nenhuma, de modo que a
    /// lista fica vazia e as devoluções não têm a quem ir — que é exatamente o
    /// que se quer medir aqui, o fim de tela e não a malha.
    fn salas(server: &Server) -> crate::voice_room::VoiceRooms {
        crate::voice_room::VoiceRooms::new(0, server.events.clone())
    }

    const SALA: VoiceRoomId = VoiceRoomId(1);
    const PESSOA: PersonId = PersonId(10);
    const VELHA: SessionId = SessionId(7);
    const NOVA: SessionId = SessionId(8);
    const TELA_VELHA: ScreenId = ScreenId(100);
    const TELA_NOVA: ScreenId = ScreenId(101);

    /// O fim da tela da conexão velha não apaga a tela da conexão nova.
    ///
    /// O caminho de verdade, e não o texto do arquivo: a tarefa da tela vive
    /// **fora** do laço da sessão, e numa queda silenciosa ela chega ao fim
    /// depois de a conexão nova da mesma pessoa já ter reaberto a transmissão. É
    /// o mesmo defeito de `desassentar`, com imagem em movimento no lugar do
    /// assento, e o relato de campo em que ele aparece é «não ouço nem vejo esse
    /// amigo».
    ///
    /// As duas metades são afirmadas: o `ScreenShareStopped` **não** sai — porque
    /// é ele que apaga a transmissão da tela de quem assiste —, e a transmissão
    /// da conexão nova continua encaminhável, que é o que `Telas::de` responde ao
    /// fluxo que chega.
    #[tokio::test]
    async fn o_fim_da_tela_da_conexao_velha_nao_apaga_a_da_nova() {
        let server = servidor();
        let mut barramento = server.events.subscribe();

        let _ = server
            .telas
            .lock()
            .await
            .comecar(SALA, PESSOA, VELHA, TELA_VELHA);
        // A reconexão: a mesma pessoa, de outra conexão, reabre a transmissão.
        let _ = server
            .telas
            .lock()
            .await
            .comecar(SALA, PESSOA, NOVA, TELA_NOVA);

        super::encerrar_telas_desta_conexao(&server, &salas(&server), PESSOA, VELHA).await;

        assert_eq!(
            server.telas.lock().await.de(PESSOA, NOVA),
            Some((SALA, TELA_NOVA)),
            "a conexão velha, ao morrer, apagou a transmissão que a conexão nova \
             tinha acabado de abrir — quem assiste deixa de ver, e quem transmite \
             não descobre por nada"
        );
        assert!(
            matches!(
                barramento.try_recv(),
                Err(broadcast::error::TryRecvError::Empty)
            ),
            "saiu anúncio de fim de tela por causa de uma conexão que já não é a \
             vigente: é ele que apaga a transmissão da tela de quem assiste"
        );

        // E a simetria, para que o teste não passe por o fim nunca acontecer: a
        // conexão vigente encerra e anuncia.
        super::encerrar_telas_desta_conexao(&server, &salas(&server), PESSOA, NOVA).await;
        assert_eq!(server.telas.lock().await.de(PESSOA, NOVA), None);
        assert!(matches!(
            barramento.try_recv(),
            Ok(Event::ScreenShareStopped {
                voice_room: SALA,
                screen: TELA_NOVA
            })
        ));
    }

    /// A troca de sala leva embora **toda** transmissão anterior da pessoa.
    ///
    /// O contrapeso do teste acima, e a razão de `encerrar_telas_da_pessoa`
    /// existir com nome próprio: aqui o guarda de sessão seria o defeito. Quem
    /// anda de uma sala para outra e deixasse para trás a transmissão de uma
    /// conexão anterior faria quem ficou na sala de origem seguir vendo o
    /// cabeçalho de um fluxo que já aponta para outro lugar.
    #[tokio::test]
    async fn andar_de_sala_leva_embora_a_tela_de_qualquer_conexao() {
        let server = servidor();

        let _ = server
            .telas
            .lock()
            .await
            .comecar(SALA, PESSOA, VELHA, TELA_VELHA);

        super::encerrar_telas_da_pessoa(&server, &salas(&server), PESSOA).await;

        assert!(
            server.telas.lock().await.em(SALA).is_empty(),
            "a transmissão de uma conexão anterior ficou desenhada na sala de onde \
             a pessoa saiu"
        );
    }

    /// Todo fim de tela diz **de qual conexão** ele é — ou é a pessoa inteira,
    /// nomeada.
    ///
    /// # O que este guarda prova, e o que ele não prova
    ///
    /// Ele lê o próprio arquivo, e por isso prova só o **local da chamada**:
    /// quais funções encerram a tela de uma conexão só e quais encerram a da
    /// pessoa inteira. O efeito é dos dois testes acima, que exercitam o
    /// servidor.
    ///
    /// O que sobra para ele é a escolha entre os dois nomes, que nenhum valor
    /// expõe e nenhum tipo impede: `encerrar_telas_da_pessoa` num lugar onde
    /// devia estar `encerrar_telas_desta_conexao` compila e devolve o defeito
    /// inteiro. A troca mais fácil de fazer por descuido — `Some(sessao)` virar
    /// `None` — deixou de existir quando o `Option` virou dois nomes: hoje ela
    /// não compila.
    ///
    /// **E ele deixou de ser a única coisa que prende o fim de tela do
    /// desmonte.** Revisão independente registrou a ressalva: uma prova que lê a
    /// fonte reprova numa reescrita equivalente e correta, e passaria num
    /// servidor em que a chamada certa não produzisse o efeito certo — foi por
    /// isso que uma prova desse feitio saiu do guarda de mudança de sala nesta
    /// mesma entrega. O efeito do fim de tela por sessão passou a ser medido
    /// contra um servidor de verdade pelo teste de conformidade
    /// `a_conexao_velha_nao_encerra_a_tela_que_a_nova_abriu`: trocando a chamada
    /// da linha do desmonte pela da pessoa inteira, ele reprova dizendo que a
    /// transmissão da conexão nova sumiu do servidor. Este teste continua aqui
    /// pelo que ele ainda é o único a fazer: cobrar classificação de uma chamada
    /// nova, em função que ninguém listou.
    ///
    /// Os fins da pessoa inteira estão nomeados um a um de propósito. Uma chamada
    /// nova em função não listada reprova pedindo classificação, em vez de
    /// escolher um padrão por ela.
    #[test]
    fn todo_fim_de_tela_declara_de_qual_sessao_e() {
        let fonte = include_str!("session.rs");

        let esperado = |funcao: &str| match funcao {
            // O desmonte da sessão: só encerra o que for desta conexão.
            "desassentar" => Some("encerrar_telas_desta_conexao("),
            // A troca de sala: leva embora toda transmissão anterior da pessoa.
            "assentar" => Some("encerrar_telas_da_pessoa("),
            // O fim decidido pelo servidor, de dentro da tarefa da tela — a
            // mesma para o canal e para a mídia RTP (ADR 0067).
            "encaminhar_tela" => Some("encerrar_telas_desta_conexao("),
            _ => None,
        };

        let mut funcao = "<fora de qualquer função>";
        let mut chamadas = 0_usize;
        let mut erradas = Vec::new();

        for (numero, linha) in fonte.lines().enumerate() {
            if let Some(nome) = linha
                .strip_prefix("async fn ")
                .or_else(|| linha.strip_prefix("fn "))
            {
                funcao = nome.split('(').next().unwrap_or(nome);
                continue;
            }
            let corte = linha.trim();
            if !corte.starts_with("encerrar_telas_desta_conexao(")
                && !corte.starts_with("encerrar_telas_da_pessoa(")
            {
                continue;
            }
            chamadas += 1;
            match esperado(funcao) {
                Some(nome) if corte.starts_with(nome) => {}
                Some(nome) => erradas.push(format!(
                    "linha {}: em `{funcao}` esperava-se `{nome}`, e está `{corte}`",
                    numero + 1
                )),
                None => erradas.push(format!(
                    "linha {}: `{funcao}` não está classificada aqui — diga se este \
                     fim de tela é de uma conexão só ou da pessoa inteira, e por quê",
                    numero + 1
                )),
            }
        }

        assert!(
            erradas.is_empty(),
            "o fim de tela deixou de dizer de qual sessão é:\n{}\n\
             Encerrar a pessoa inteira onde havia uma conexão faz o fim da \
             transmissão da conexão velha apagar a transmissão da conexão nova da \
             mesma pessoa — a que subiu enquanto a velha ainda não tinha estourado \
             o tempo ocioso.",
            erradas.join("\n")
        );
        // Sem isto o guarda passa a não guardar nada no dia em que as chamadas
        // mudarem de forma, e passa calado.
        assert!(
            chamadas >= 3,
            "só {chamadas} fins de tela encontrados — o guarda perdeu o alvo"
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "num teste, o pânico é o relatório"
)]
mod o_fora_do_ar {
    use super::*;
    use seele_proto::control::{Membro, MAX_MEMBROS_POR_PARTE};

    fn membros(quantos: usize) -> Vec<Membro> {
        (0..quantos)
            .map(|n| Membro {
                id: PersonId(n as u64 + 1),
                nickname: format!("m{n}"),
            })
            .collect()
    }

    /// Os tamanhos e os `fim` de cada parte.
    fn forma(quantos: usize) -> Vec<(usize, bool)> {
        partes_dos_membros(membros(quantos))
            .into_iter()
            .map(|parte| match parte {
                ServerMessage::Membros { membros, fim } => (membros.len(), fim),
                outra => panic!("saiu {outra:?} no lugar de uma parte"),
            })
            .collect()
    }

    /// Uma lista vazia ainda vira uma parte, vazia e com `fim`: sem ela, quem
    /// recebe nunca saberia que a lista acabou.
    #[test]
    fn a_lista_vazia_vira_uma_parte_vazia_com_fim() {
        assert_eq!(forma(0), [(0, true)]);
    }

    /// A lista de banidos se parte do mesmo jeito: `ultima` só na última, uma
    /// parte vazia para a lista vazia, e toda parte passa na validação do fio.
    #[test]
    fn os_banidos_se_partem_como_os_membros() {
        use seele_proto::control::{Banido, Validate, MAX_BANIDOS_POR_PARTE};

        let forma = |quantos: usize| -> Vec<(usize, bool)> {
            let banidos = (0..quantos)
                .map(|n| Banido {
                    person: PersonId(n as u64 + 1),
                    nickname: format!("b{n}"),
                    reason: None,
                    expires_at: None,
                    issued_by: Some(PersonId(1)),
                })
                .collect();
            partes_dos_banidos(banidos)
                .into_iter()
                .map(|parte| {
                    parte.validate().expect("uma parte não passa no fio");
                    match parte {
                        ServerMessage::Banidos { banidos, ultima } => (banidos.len(), ultima),
                        outra => panic!("saiu {outra:?} no lugar de uma parte"),
                    }
                })
                .collect()
        };
        assert_eq!(forma(0), [(0, true)]);
        assert_eq!(forma(1), [(1, true)]);
        assert_eq!(
            forma(MAX_BANIDOS_POR_PARTE),
            [(MAX_BANIDOS_POR_PARTE, true)]
        );
        assert_eq!(
            forma(2 * MAX_BANIDOS_POR_PARTE + 1),
            [
                (MAX_BANIDOS_POR_PARTE, false),
                (MAX_BANIDOS_POR_PARTE, false),
                (1, true)
            ]
        );
    }

    /// `fim` só na última, e nenhuma parte vazia a mais quando a conta fecha.
    #[test]
    fn o_fim_vai_so_na_ultima_parte() {
        assert_eq!(forma(1), [(1, true)]);
        assert_eq!(
            forma(MAX_MEMBROS_POR_PARTE),
            [(MAX_MEMBROS_POR_PARTE, true)]
        );
        assert_eq!(
            forma(MAX_MEMBROS_POR_PARTE + 1),
            [(MAX_MEMBROS_POR_PARTE, false), (1, true)]
        );
        assert_eq!(forma(300), [(MAX_MEMBROS_POR_PARTE, false), (44, true)]);
    }

    /// E cada parte cabe num quadro: a validação do fio aceita todas.
    #[test]
    fn toda_parte_passa_na_validacao_do_fio() {
        for parte in partes_dos_membros(membros(600)) {
            parte.validate().unwrap();
        }
    }
}

#[cfg(test)]
mod a_causa_da_recusa {
    use super::*;

    /// As duas causas que a pessoa resolve sozinha têm nome, e o resto é falha
    /// do servidor.
    #[test]
    fn cada_falha_vira_a_sua_causa() {
        assert_eq!(
            causa_da_falha(&anyhow::Error::new(
                crate::persistence::channels::NoSuchChannel
            )),
            CausaDaRecusa::NaoExiste
        );
        assert_eq!(
            causa_da_falha(&anyhow::Error::new(MensagemNaoExiste)),
            CausaDaRecusa::NaoExiste
        );
        assert_eq!(
            causa_da_falha(&anyhow::Error::new(
                crate::permissions::Refusal::NicknameTaken
            )),
            CausaDaRecusa::NomeTomado
        );
        assert_eq!(
            causa_da_falha(&anyhow::anyhow!("o disco encheu")),
            CausaDaRecusa::FalhaDoServidor
        );
    }
}

/// **Quem recebe a conversa de um canal** ([`Assinatura`]): desde o 13, quem
/// não pediu nada; antes dele, só quem pediu.
#[cfg(test)]
mod a_assinatura_do_que_se_le {
    use super::{translate, Assinatura, ASSINA_O_QUE_LE_DESDE};
    use crate::server::Event;
    use seele_proto::{
        control::ServerMessage,
        ids::{ChannelId, MessageId, PersonId},
    };

    fn editada(canal: u32) -> Event {
        Event::MessageEdited {
            channel: ChannelId(canal),
            id: MessageId(9),
            body: "outra".into(),
        }
    }

    /// O número é o da mesa de texto da 1.0. Baixá-lo põe um par da 0.19 a
    /// receber canais que ele não assinou; subi-lo devolve o defeito das não
    /// lidas que só contam em canal aberto.
    #[test]
    fn o_treze_recebe_sem_pedir_e_o_doze_so_o_que_pediu() {
        assert_eq!(ASSINA_O_QUE_LE_DESDE, 13);
        let chega = |pedidos: &[ChannelId], versao: u8, canal: u32| {
            translate(
                &editada(canal),
                Assinatura::de(pedidos, versao),
                PersonId(1),
            )
            .is_some()
        };
        assert!(chega(&[], 13, 4), "o 13 não recebeu sem pedir");
        assert!(!chega(&[], 12, 4), "o 12 recebeu o que não pediu");
        assert!(
            chega(&[ChannelId(4)], 12, 4),
            "o 12 não recebeu o que pediu"
        );
        assert!(!chega(&[ChannelId(5)], 12, 4));
        assert_eq!(
            translate(&editada(4), Assinatura::de(&[], 13), PersonId(1)),
            Some(ServerMessage::MessageEdited {
                channel: ChannelId(4),
                id: MessageId(9),
                body: "outra".into(),
            })
        );
    }
}

/// O aviso da metade de servidor de um MOD, do barramento ao fio (rascunho da
/// API 6, §7.3; tarefa 8 do plano da F3).
#[cfg(test)]
mod o_aviso_do_mod {
    use super::{translate, Assinatura};
    use crate::server::Event;
    use seele_proto::{
        control::ServerMessage,
        ids::{ChannelId, PersonId},
    };

    /// **Para todos, inclusive a janela de quem pediu** (pergunta do PERFIS,
    /// 09/10): uma regra só, e a janela que gravou confere a revisão. O filtro
    /// de quem pode ler o canal vem antes de `translate`, no laço da sessão; aqui
    /// é a tradução, que não filtra por pessoa nem pela assinatura do canal.
    #[test]
    fn o_aviso_vira_o_mod_aviso_do_fio_para_todos() {
        for canal in [Some(ChannelId(7)), None] {
            let evento = Event::ModAviso {
                mod_id: "seele/mesa".to_owned(),
                canal,
                carga: r#"{"revisao":3}"#.to_owned(),
            };
            assert_eq!(
                translate(&evento, Assinatura::de(&[], 12), PersonId(1)),
                Some(ServerMessage::ModAviso {
                    mod_id: "seele/mesa".to_owned(),
                    canal,
                    carga: r#"{"revisao":3}"#.to_owned(),
                }),
                "o aviso do canal {canal:?} não virou ModAviso para quem não assinou o canal"
            );
        }
    }
}

/// A apresentação pela malha, do barramento ao fio: a da tela sai com os
/// bytes de sempre, e a do túnel com as duas mensagens do protocolo 12.
#[cfg(test)]
mod a_apresentacao {
    use super::{translate, Assinatura};
    use crate::pares::{MotivoDaApresentacao, Papel};
    use crate::server::Event;
    use seele_proto::{
        control::ServerMessage,
        ids::{PersonId, ScreenId},
    };

    fn enderecos() -> Vec<std::net::SocketAddr> {
        vec![std::net::SocketAddr::from(([203, 0, 113, 9], 8383))]
    }

    fn apresentacao(motivo: MotivoDaApresentacao, para: u64, papel: Papel) -> Event {
        Event::Apresentacao {
            motivo,
            para: PersonId(para),
            com: PersonId(if para == 1 { 2 } else { 1 }),
            papel,
            enderecos: enderecos(),
            impressao: "a".repeat(64),
        }
    }

    fn tunel() -> MotivoDaApresentacao {
        MotivoDaApresentacao::Tunel {
            mod_id: "seele/jogo".to_owned(),
            nome: "mundo".to_owned(),
        }
    }

    #[test]
    fn a_apresentacao_de_tunel_vira_as_mensagens_novas_e_a_de_tela_as_de_sempre() {
        let tela = MotivoDaApresentacao::Tela {
            screen: ScreenId(7),
        };
        // A tela: exatamente as mensagens de antes, sem campo novo.
        assert_eq!(
            translate(
                &apresentacao(tela.clone(), 1, Papel::Serve),
                Assinatura::de(&[], 12),
                PersonId(1)
            ),
            Some(ServerMessage::SirvaTelaPara {
                screen: ScreenId(7),
                enderecos: enderecos(),
                impressao: "a".repeat(64),
            })
        );
        assert_eq!(
            translate(
                &apresentacao(tela, 2, Papel::Busca),
                Assinatura::de(&[], 12),
                PersonId(2)
            ),
            Some(ServerMessage::AssistaTelaPor {
                screen: ScreenId(7),
                enderecos: enderecos(),
                impressao: "a".repeat(64),
            })
        );
        // O túnel: quem serve recebe `SirvaTunelPara` (com quem vai jogar) e
        // quem busca recebe `AlcanceTunelPor`.
        let servir = Event::Apresentacao {
            motivo: tunel(),
            para: PersonId(1),
            com: PersonId(2),
            papel: Papel::Serve,
            enderecos: enderecos(),
            impressao: "a".repeat(64),
        };
        let mensagem = translate(&servir, Assinatura::de(&[], 12), PersonId(1));
        assert!(
            matches!(
                &mensagem,
                Some(ServerMessage::SirvaTunelPara { mod_id, nome, quem, enderecos: e, impressao })
                    if mod_id == "seele/jogo" && nome == "mundo" && *quem == PersonId(2)
                        && *e == enderecos()
                        && *impressao == "a".repeat(64)
            ),
            "Tunel+Serve não virou SirvaTunelPara: {mensagem:?}"
        );
        assert_eq!(
            translate(
                &apresentacao(tunel(), 2, Papel::Busca),
                Assinatura::de(&[], 12),
                PersonId(2)
            ),
            Some(ServerMessage::AlcanceTunelPor {
                mod_id: "seele/jogo".to_owned(),
                nome: "mundo".to_owned(),
                quem: PersonId(1),
                enderecos: enderecos(),
                impressao: "a".repeat(64),
            })
        );
        // E só a quem é endereçada: privacidade do endereço, como sempre.
        assert_eq!(
            translate(
                &apresentacao(tunel(), 2, Papel::Busca),
                Assinatura::de(&[], 12),
                PersonId(1)
            ),
            None
        );
    }
}

#[cfg(test)]
mod batida_com_disco_ocupado {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// SQLite espera o escritor externo; o executor continua disponível para
    /// receber e encaminhar mídia. Uma thread só torna o bloqueio observável.
    #[tokio::test]
    async fn a_gravacao_da_batida_nao_bloqueia_o_executor_da_rede() {
        let pasta = tempfile::tempdir().expect("pasta");
        let caminho = pasta.path().join("portaria.db");
        let daemon = crate::Daemon::bind(crate::ServerConfig {
            listen: "127.0.0.1:0".parse().expect("endereço"),
            database: crate::persistence::Location::File(caminho.clone()),
            durabilidade: crate::persistence::Durabilidade::Completa,
            ..crate::ServerConfig::default()
        })
        .await
        .expect("servidor");
        {
            let mut banco = daemon.server().persistence.lock().await;
            crate::portaria::ligar(&mut banco, true).expect("portaria");
        }
        let externo = rusqlite::Connection::open(caminho).expect("segundo escritor");
        externo
            .execute_batch("BEGIN IMMEDIATE")
            .expect("reservar escrita");
        let desbloquear = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            externo.execute_batch("ROLLBACK").expect("soltar escrita");
        });
        let tiques = Arc::new(AtomicUsize::new(0));
        let contador = tiques.clone();
        let batimento = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                contador.fetch_add(1, Ordering::Relaxed);
            }
        });
        let inicio = Instant::now();
        let resultado = consultar_portaria(
            daemon.server(),
            "ab".repeat(32),
            "Pessoa".into(),
            None,
            (crate::portaria::Segredo::Aberto, String::new()),
            None,
        )
        .await;
        let transcorrido = inicio.elapsed();
        let rodadas = tiques.load(Ordering::Relaxed);
        batimento.abort();
        desbloquear.join().expect("escritor");
        daemon.shutdown();
        assert!(
            matches!(
                resultado,
                Err(Refusal {
                    reason: DisconnectReason::AdmissionPending,
                    ..
                })
            ),
            "a batida deve continuar pendente"
        );
        assert!(
            transcorrido >= Duration::from_millis(400),
            "não houve disputa real no SQLite"
        );
        assert!(
            rodadas >= 20,
            "o executor só rodou {rodadas} vezes durante {transcorrido:?} de escrita: a batida parou a rede"
        );
    }
}

#[cfg(test)]
mod o_aviso_do_enlace {
    use super::o_enlace_recusou_algo;
    use seele_enlace::Contadores;

    /// O volume que esperou na frente da voz é medida, e não recusa: sozinho
    /// não acende o aviso. Comparar com `Contadores::default()` reprova aqui.
    #[test]
    fn so_o_volume_medido_nao_e_recusa() {
        let so_volume = Contadores {
            maior_volume_no_sctp: 48_000,
            ..Contadores::default()
        };
        assert!(!o_enlace_recusou_algo(&so_volume));
        assert!(!o_enlace_recusou_algo(&Contadores::default()));
    }

    /// Cada contador de recusa acende o aviso, inclusive os da mídia e do
    /// túnel, que a linha antiga nem imprimia.
    #[test]
    fn cada_recusa_acende_o_aviso() {
        let um = |muda: fn(&mut Contadores)| {
            let mut c = Contadores::default();
            muda(&mut c);
            c
        };
        for c in [
            um(|c| c.canais_recusados = 1),
            um(|c| c.cortes_por_fila = 1),
            um(|c| c.violacoes = 1),
            um(|c| c.voz_descartada = 1),
            um(|c| c.voz_nao_saiu = 1),
            um(|c| c.midia_nao_saiu = 1),
            um(|c| c.midia_malformada = 1),
            um(|c| c.tunel_descartado = 1),
            um(|c| c.tunel_grande_demais = 1),
        ] {
            assert!(o_enlace_recusou_algo(&c), "{c:?} não acendeu o aviso");
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "num teste, o pânico é o relatório"
)]
mod o_banimento_na_entrada {
    //! **O banimento falha fechado**: a conferência da
    //! entrada com o banco que não responde recusa, sem dizer que é
    //! banimento.
    use seele_proto::control::DisconnectReason;
    use seele_proto::ids::PersonId;

    use super::conferir_o_banimento;
    use crate::permissions::Permissions;
    use crate::persistence::{Location, Persistence};

    #[test]
    fn sem_banimento_entra() {
        let banco = Persistence::open(&Location::Memory).expect("banco em memória");
        assert!(conferir_o_banimento(&Permissions::new(&banco), PersonId(7)).is_ok());
    }

    #[test]
    fn com_o_banco_sem_responder_a_entrada_e_recusada_sem_dizer_banimento() {
        let banco = Persistence::open(&Location::Memory).expect("banco em memória");
        // A falha injetada: a pergunta do banimento não acha a tabela.
        banco
            .connection()
            .execute_batch("ALTER TABLE bans RENAME TO bans_fora_do_ar")
            .expect("tirar a tabela do caminho");

        let recusa = conferir_o_banimento(&Permissions::new(&banco), PersonId(7))
            .expect_err("um erro de banco deixou entrar quem pode estar banido");
        assert_eq!(recusa.reason, DisconnectReason::CredentialRejected);
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "num teste, o pânico é o relatório"
)]
mod a_ligacao_que_acaba_enquanto_alguem_entra {
    //! **A corrida do `garantir`** (sala pessoal): quem passou do toque espera
    //! o texto de antes sair do banco, e nessa espera quem recebe desliga e
    //! atende outra pessoa. Quem esperava não pode entrar na ligação seguinte.
    //!
    //! O ponto de pausa é a trava do banco, segura pela prova: quem grava fica
    //! parado no começo da ligação, e o pedido de quem chega fica na fila atrás
    //! dele. A ordem é a da prova, não a do relógio.
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::time::Duration;

    use super::{assinar_o_barramento, conferir_a_ligacao, perdeu_o_lugar_na_ligacao, Ingresso};
    use crate::campainha::Chave;
    use crate::persistence::Location;
    use crate::recepcao::{Entrada, GeracaoDoAtendimento, Recepcao, Sala};
    use crate::server::Event;
    use seele_proto::control::DisconnectReason;

    const DONO: Chave = [1; 32];
    const BIA: Chave = [2; 32];
    const CAIO: Chave = [3; 32];

    async fn sala() -> (
        Arc<crate::Daemon>,
        Arc<crate::server::Server>,
        Arc<Recepcao>,
    ) {
        let config = crate::ServerConfig {
            name: "Sala".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            sala: Some(Sala::de(DONO)),
            ..crate::ServerConfig::default()
        };
        let daemon = Arc::new(crate::Daemon::bind(config).await.expect("a sala subiu"));
        let server = Arc::clone(daemon.server());
        let recepcao = server.recepcao.clone().expect("a sala tem campainha");
        (daemon, server, recepcao)
    }

    fn toca(entrada: Entrada) -> (crate::campainha::IdDoToque, GeracaoDoAtendimento) {
        match entrada {
            Entrada::Toca {
                toque, atendida_na, ..
            } => (toque, atendida_na),
            outra => panic!("devia tocar, e veio {outra:?}"),
        }
    }

    /// Quem chega, parado no `garantir` com a ligação `geracao`, e a prova de
    /// que está parado.
    async fn parado_no_garantir(
        server: &Arc<crate::server::Server>,
        recepcao: &Arc<Recepcao>,
        chave: Chave,
        geracao: u64,
    ) -> tokio::task::JoinHandle<Ingresso> {
        let (server, recepcao) = (Arc::clone(server), Arc::clone(recepcao));
        let entrando =
            tokio::spawn(
                async move { conferir_a_ligacao(&server, &recepcao, chave, geracao).await },
            );
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !entrando.is_finished(),
            "quem chega não esperou quem grava: a pausa não pegou"
        );
        entrando
    }

    /// Quem recebe desliga e atende o Caio, com quem chega ainda parado.
    /// Devolve a ligação do Caio.
    fn desligar_e_atender_o_caio(recepcao: &Recepcao) -> u64 {
        recepcao.desligar();
        let (toque, caio) = toca(recepcao.chegou(CAIO, "caio"));
        assert!(recepcao.atender(toque));
        caio.ler().expect("o Caio foi atendido")
    }

    #[tokio::test]
    async fn quem_foi_atendido_na_ligacao_que_acabou_nao_entra_na_seguinte() {
        let (_daemon, server, recepcao) = sala().await;
        let (toque, bia) = toca(recepcao.chegou(BIA, "bia"));

        let trava = server.persistence.lock().await;
        assert!(recepcao.atender(toque));
        let ligacao_da_bia = bia.ler().expect("a Bia foi atendida");
        let entrando = parado_no_garantir(&server, &recepcao, BIA, ligacao_da_bia).await;
        let ligacao_do_caio = desligar_e_atender_o_caio(&recepcao);
        drop(trava);

        assert_ne!(ligacao_do_caio, ligacao_da_bia);
        assert_eq!(
            entrando.await.unwrap(),
            Ingresso::OutraLigacao,
            "a Bia, atendida numa ligação que acabou, entrou na do Caio sem tocar"
        );
        assert_eq!(
            conferir_a_ligacao(&server, &recepcao, CAIO, ligacao_do_caio).await,
            Ingresso::Segue,
            "o Caio, atendido na ligação em curso, não entrou"
        );
    }

    #[tokio::test]
    async fn quem_entrou_sem_tocar_na_ligacao_que_acabou_nao_entra_na_seguinte() {
        let (_daemon, server, recepcao) = sala().await;
        let (toque, _) = toca(recepcao.chegou(BIA, "bia"));

        let trava = server.persistence.lock().await;
        assert!(recepcao.atender(toque));
        // A segunda conexão da Bia, já aprovada: entra sem tocar.
        let Entrada::Entra {
            geracao: ligacao_da_bia,
        } = recepcao.chegou(BIA, "bia")
        else {
            panic!("a Bia, aprovada, tocou de novo");
        };
        let entrando = parado_no_garantir(&server, &recepcao, BIA, ligacao_da_bia).await;
        let ligacao_do_caio = desligar_e_atender_o_caio(&recepcao);
        drop(trava);

        assert_eq!(
            entrando.await.unwrap(),
            Ingresso::OutraLigacao,
            "a segunda conexão da Bia entrou na ligação do Caio sem tocar"
        );
        assert_eq!(
            conferir_a_ligacao(&server, &recepcao, CAIO, ligacao_do_caio).await,
            Ingresso::Segue
        );
    }

    #[tokio::test]
    async fn sem_ninguem_desligar_quem_espera_entra_na_propria_ligacao() {
        let (_daemon, server, recepcao) = sala().await;
        let (toque, bia) = toca(recepcao.chegou(BIA, "bia"));

        let trava = server.persistence.lock().await;
        assert!(recepcao.atender(toque));
        let ligacao_da_bia = bia.ler().expect("a Bia foi atendida");
        let entrando = parado_no_garantir(&server, &recepcao, BIA, ligacao_da_bia).await;
        drop(trava);

        assert_eq!(entrando.await.unwrap(), Ingresso::Segue);
    }

    /// A segunda janela: quem passou da conferência e ainda está na admissão,
    /// sem o barramento. Quem recebe desliga e atende o Caio antes de a sessão
    /// da Bia assinar: a assinatura confere de novo e recusa.
    #[tokio::test]
    async fn quem_ainda_nao_assinou_o_barramento_quando_a_ligacao_acaba_nao_entra() {
        let (_daemon, server, recepcao) = sala().await;
        let (toque, bia) = toca(recepcao.chegou(BIA, "bia"));
        assert!(recepcao.atender(toque));
        let ligacao_da_bia = bia.ler().expect("a Bia foi atendida");
        assert_eq!(
            conferir_a_ligacao(&server, &recepcao, BIA, ligacao_da_bia).await,
            Ingresso::Segue
        );

        let ligacao_do_caio = desligar_e_atender_o_caio(&recepcao);

        let (_, na_ligacao) = assinar_o_barramento(&server, Some((BIA, ligacao_da_bia)));
        assert!(
            !na_ligacao,
            "a Bia, admitida numa ligação que acabou, entrou na do Caio sem tocar"
        );
        let (_, caio) = assinar_o_barramento(&server, Some((CAIO, ligacao_do_caio)));
        assert!(caio, "o Caio, na ligação em curso, não entrou");
        let (_, dona) = assinar_o_barramento(&server, None);
        assert!(dona, "quem recebe, que atravessa as ligações, não entrou");
    }

    /// A outra ordem: a sessão assinou, e só então quem recebe desliga. O fim
    /// chega pelo barramento, como a quem já estava dentro.
    #[tokio::test]
    async fn quem_ja_assinou_o_barramento_recebe_o_fim_da_ligacao_por_ele() {
        let (_daemon, server, recepcao) = sala().await;
        let (toque, bia) = toca(recepcao.chegou(BIA, "bia"));
        assert!(recepcao.atender(toque));
        let ligacao_da_bia = bia.ler().expect("a Bia foi atendida");
        assert_eq!(
            conferir_a_ligacao(&server, &recepcao, BIA, ligacao_da_bia).await,
            Ingresso::Segue
        );
        let (mut barramento, na_ligacao) =
            assinar_o_barramento(&server, Some((BIA, ligacao_da_bia)));
        assert!(na_ligacao);

        recepcao.desligar();

        let fim = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Event::ServidorEncerrando { reason } = barramento.recv().await.unwrap() {
                    return reason;
                }
            }
        })
        .await
        .expect("o fim da ligação não chegou pelo barramento");
        assert_eq!(fim, DisconnectReason::ChamadaEncerrada);
    }

    /// **A defesa de fundo da saída por conexão**: uma sessão
    /// viva que a conta das conexões deu como fora não atravessa para a
    /// ligação seguinte. A virada chega pelo barramento, sem `ServidorEncerrando`
    /// (ninguém desligou), e é a sessão sem lugar na ligação nova que sai;
    /// quem tem lugar nela, e quem recebe, ficam.
    #[tokio::test]
    async fn a_cada_virada_sai_so_a_sessao_sem_lugar_na_ligacao_nova() {
        let (_daemon, server, recepcao) = sala().await;
        let (toque, bia) = toca(recepcao.chegou(BIA, "bia"));
        assert!(recepcao.atender(toque));
        let ligacao_da_bia = bia.ler().expect("a Bia foi atendida");
        let passagem = recepcao.entrou(BIA, ligacao_da_bia).expect("a Bia entrou");
        let (mut barramento, na_ligacao) =
            assinar_o_barramento(&server, Some((BIA, ligacao_da_bia)));
        assert!(na_ligacao);

        // A conta erra: a Bia sai pela passagem, com a sessão ainda viva.
        recepcao.saiu(BIA, passagem);
        let (toque, caio) = toca(recepcao.chegou(CAIO, "caio"));
        assert!(recepcao.atender(toque));
        let ligacao_do_caio = caio.ler().expect("o Caio foi atendido");
        assert_ne!(ligacao_do_caio, ligacao_da_bia);

        let virou = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match barramento.recv().await.unwrap() {
                    Event::LigacaoVirou => return true,
                    Event::ServidorEncerrando { .. } => return false,
                    _ => {}
                }
            }
        })
        .await
        .expect("a virada não chegou pelo barramento");
        assert!(virou, "a virada chegou como um desligar");
        assert!(
            perdeu_o_lugar_na_ligacao(&server, Some((BIA, ligacao_da_bia))),
            "a sessão da Bia seguiria viva na ligação do Caio"
        );
        assert!(
            !perdeu_o_lugar_na_ligacao(&server, Some((CAIO, ligacao_do_caio))),
            "a sessão do Caio sairia da própria ligação"
        );
        assert!(
            !perdeu_o_lugar_na_ligacao(&server, None),
            "quem recebe, que atravessa as ligações, sairia"
        );
    }
}
