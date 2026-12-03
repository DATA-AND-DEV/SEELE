//! Os quatro verbos de moderação, contra um servidor de verdade.
//!
//! # Por que aqui, e conduzindo um `Connection`
//!
//! Duas coisas que só existem com as duas pontas de pé.
//!
//! **A recusa é do servidor.** É a que passaria por engano mais fácil. Nem o
//! `seele-core` nem o `seele-ffi` conferem permissão nenhuma — de propósito,
//! porque a `specs/08-seguranca.md` põe a decisão no servidor —, então o pedido
//! de uma pessoa sem `Kick` **sai no fio**. Um teste que só olhasse o cliente não
//! distinguiria «a casca não mandou» de «o servidor recusou», e as duas dão
//! exatamente a mesma tela. Aqui a diferença é medida por fora: a vítima
//! continua conectada e sentada, o que só é observável de outra sessão.
//!
//! **A ponte liga em algum lugar.** Um braço vazio no `executar` do `seele-ffi`
//! deixa a árvore inteira verde: o botão não faria nada, em silêncio, no app
//! publicado. Já aconteceu neste projeto. Por isso estes testes conduzem um
//! `Connection` de verdade, que é o mesmo objeto que o comando Tauri segura, e não um
//! `Enlace` — o `Enlace` pula justamente o trecho que some.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use seele_ffi::{
    ConnectConfig, Connection, ConnectionError, EndReason, Event, EventListener, NoticeReason,
};
use seele_server::permissions::{Permissions, COMMANDER_ROLE, OPERATOR_ROLE, PERSON_ROLE};
use seele_server::persistence::{Location, Persistence};
use seele_server::{Daemon, ServerConfig};

mod vaga;

const VOICE_ROOM: u32 = 1;
const LINE: u32 = 1;
const PRAZO: Duration = Duration::from_secs(10);

/// Sobe um servidor numa porta que o sistema escolhe, com o banco num arquivo.
///
/// Num arquivo e não em memória porque alguns testes daqui precisam **ser** o
/// operador do servidor para além do que o protocolo oferece: não há verbo para
/// conceder papel, e a metade da moderação que só aparece entre um Operador e
/// um Comandante ficaria sem teste. Abrir uma segunda conexão ao mesmo arquivo
/// e mexer no PERMISSIONS é encenar o que uma tela de papéis fará um dia.
async fn server(marca: &str) -> Result<(SocketAddr, Arc<Daemon>, std::path::PathBuf)> {
    let mut arquivo = std::env::temp_dir();
    arquivo.push(format!("seele-moderacao-{marca}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&arquivo);

    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::File(arquivo.clone()),
        ..ServerConfig::default()
    };
    let servidor = Arc::new(Daemon::bind(config).await?);
    let endereco = servidor.local_addr()?;
    let aceitando = Arc::clone(&servidor);
    tokio::spawn(async move {
        let _ = aceitando.run().await;
    });
    Ok((endereco, servidor, arquivo))
}

/// Onde mora a identidade de um apelido, sem mexer no que já está lá.
///
/// **Sem apagar**, e isso é o ponto: o ADR 0004 faz da chave a identidade e o
/// ADR 0017 prende o apelido a ela, então uma casa limpa é uma chave nova, e uma
/// chave nova pedindo um apelido que já é de alguém é recusada com
/// `CredentialRejected`. Voltar depois de ser expulso tem que ser a **mesma
/// pessoa** voltando, ou o teste mediria outra coisa.
///
/// Uma casa por apelido e por processo, apagada uma vez em [`nascer`].
fn casa(nome: &str) -> String {
    let mut caminho = std::env::temp_dir();
    caminho.push(format!("seele-moderacao-{nome}-{}", std::process::id()));
    caminho.to_string_lossy().into_owned()
}

/// A primeira vinda de um apelido: casa limpa, identidade nova.
fn nascer(nome: &str) -> String {
    let caminho = casa(nome);
    let _ = std::fs::remove_dir_all(&caminho);
    caminho
}

fn conectar(endereco: SocketAddr, apelido: &str) -> Result<Arc<Connection>, ConnectionError> {
    Connection::connect(ConnectConfig {
        server: endereco.to_string(),
        alternate_servers: Vec::new(),
        nickname: apelido.to_owned(),
        home: casa(apelido),
        join_secret: None,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        // Não há placa de som numa máquina de integração contínua, e nada aqui
        // depende de áudio.
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    })
    .map(|(connection, _confianca)| connection)
}

/// Conecta fora da thread que desenha, como o comando do Tauri faz.
///
/// Estreia um apelido: a casa é apagada primeiro, então esta é uma identidade
/// nova contra um servidor recém-nascido. Voltar usa [`voltar`], que guarda a
/// chave.
async fn entrar(endereco: SocketAddr, apelido: &str) -> Result<Arc<Connection>> {
    let _ = nascer(apelido);
    voltar(endereco, apelido).await
}

/// Reconecta com a **mesma** identidade.
async fn voltar(endereco: SocketAddr, apelido: &str) -> Result<Arc<Connection>> {
    let apelido = apelido.to_owned();
    Ok(tokio::task::spawn_blocking(move || conectar(endereco, &apelido)).await??)
}

/// Espera até o snapshot dizer o que o teste quer, ou desistir.
fn ate<F: Fn(&Connection) -> bool>(connection: &Connection, pronto: F) -> bool {
    ate_em(connection, PRAZO, pronto)
}

/// O mesmo, com prazo escolhido.
///
/// Existe para a única espera deste arquivo que depende do **transporte** e não
/// do servidor: `Connection::disconnect` para o laço da casca, e o `Drop` do
/// enlace é um `abort`, de modo que nenhum `CONNECTION_CLOSE` sai. O servidor só
/// dá aquela conexão por morta no tempo ocioso do QUIC, e esperar menos que isso
/// seria medir o relógio da máquina.
fn ate_em<F: Fn(&Connection) -> bool>(connection: &Connection, prazo: Duration, pronto: F) -> bool {
    let fim = Instant::now() + prazo;
    while Instant::now() < fim {
        if pronto(connection) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    pronto(connection)
}

/// Quantas pessoas o snapshot desenha num voice room.
fn sentados(connection: &Connection, voice_room: u32) -> usize {
    connection
        .snapshot()
        .voice_rooms
        .iter()
        .find(|desenhado| desenhado.id == voice_room)
        .map_or(0, |desenhado| desenhado.people.len())
}

/// Se o snapshot desenha **esta pessoa** sentada num voice room.
///
/// Contar não serve quando há mais de uma visita em jogo: um assento que some e
/// outro que aparece no mesmo instante deixam a conta parada, e a asserção
/// passaria por empate.
fn sentado(connection: &Connection, voice_room: u32, quem: u64) -> bool {
    connection
        .snapshot()
        .voice_rooms
        .iter()
        .find(|desenhado| desenhado.id == voice_room)
        .is_some_and(|desenhado| desenhado.people.iter().any(|pessoa| pessoa.id == quem))
}

/// O último aviso que a tela mostraria.
fn aviso(connection: &Connection) -> Option<NoticeReason> {
    connection.snapshot().notice.map(|notice| notice.reason)
}

/// Conta as recusas, em vez de olhar a última.
///
/// `Snapshot::notice` guarda **a última**, então quatro pedidos recusados em
/// seguida deixam o mesmo valor lá e três deles passariam de graça: o aviso do
/// primeiro responderia pelos outros. Contar é o que separa os quatro.
#[derive(Default)]
struct Recusas(std::sync::Mutex<usize>);

impl EventListener for Recusas {
    fn on_event(&self, event: Event) {
        if let Event::NoticeRaised { notice } = event {
            if notice.reason == NoticeReason::PermissionDenied {
                if let Ok(mut quantas) = self.0.lock() {
                    *quantas += 1;
                }
            }
        }
    }
}

impl Recusas {
    fn quantas(&self) -> usize {
        self.0.lock().map(|quantas| *quantas).unwrap_or(0)
    }
}

/// Dá um papel a uma conta, e tira os outros.
///
/// Encena a tela de papéis que ainda não existe. Numa segunda conexão ao mesmo
/// arquivo: o SQLite serializa escritores, e é assim que `permissions` já é testado
/// contra concorrência de verdade.
fn dar_papel(
    arquivo: &std::path::Path,
    person: seele_proto::ids::PersonId,
    papel: seele_proto::ids::RoleId,
) {
    let persistence =
        Persistence::open(&Location::File(arquivo.to_path_buf())).expect("abrir o banco");
    let permissions = Permissions::new(&persistence);
    for tinha in [COMMANDER_ROLE, OPERATOR_ROLE, PERSON_ROLE] {
        if tinha != papel {
            permissions.revoke_role(person, tinha).expect("revogar");
        }
    }
    permissions.grant_role(person, papel).expect("conceder");
}

/// Entra e **recebe o Comandante pelo banco**, e volta para o `Session` trazer
/// a moderação.
///
/// Desde a 0.17 ninguém vira Comandante por chegar primeiro (ADR 0064: o dono
/// é declarado pela máquina que hospeda, e a ordem da rede não dá autoridade).
/// O anfitrião destes testes ganha o cargo pelo mesmo caminho que o Operador
/// já ganhava aqui, e o que cada teste mede continua o mesmo.
async fn entrar_como_comandante(
    endereco: SocketAddr,
    arquivo: &std::path::Path,
    apelido: &str,
) -> Result<Arc<Connection>> {
    let primeira = entrar(endereco, apelido).await?;
    let eu = seele_proto::ids::PersonId(primeira.snapshot().me.expect("identidade"));
    dar_papel(arquivo, eu, COMMANDER_ROLE);
    drop(primeira);
    voltar(endereco, apelido).await
}

#[tokio::test(flavor = "multi_thread")]
async fn um_pessoa_comum_e_recusado_pelo_server_e_nao_pela_casca() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, servidor, _arquivo) = server("recusa").await?;

    // O anfitrião conecta primeiro e vira Comandante. Aqui ele é a vítima e a
    // testemunha ao mesmo tempo: se qualquer verbo tivesse passado, a sessão
    // dele acabaria, ou ele mudaria de sala.
    let anfitriao = entrar(endereco, "anfitriao-recusa").await?;
    anfitriao.enter_voice_room(VOICE_ROOM, None)?;
    anfitriao.open_channel(LINE)?;
    anfitriao.send_message(LINE, "verificando harmônicos".into())?;
    // **Uma mensagem confirmada**, e não uma que só existe aqui.
    //
    // Era `!messages().is_empty()`, e a lista passou a carregar também as
    // pendentes — o que esta máquina escreveu e o servidor ainda não gravou. Uma
    // pendente tem `id` zero, porque não existe id de algo que o servidor não
    // conhece, e `remove_message(0)` não endereça mensagem nenhuma: o servidor
    // respondia «não há tal mensagem» no lugar da recusa de permissão que este
    // teste mede.
    //
    // Ver `seele_ffi::Message::id`. O caller errado aqui era este teste, e o
    // próximo seria uma tela — por isso o guarda também entrou na ponte.
    assert!(
        ate(&anfitriao, |connection| connection
            .messages()
            .iter()
            .any(|mensagem| mensagem.id != 0)),
        "a mensagem do anfitrião não foi gravada; não há o que tentar apagar"
    );
    let alvo = anfitriao.snapshot().me.expect("o anfitrião tem identidade");
    let mensagem = anfitriao
        .messages()
        .into_iter()
        .find(|mensagem| mensagem.id != 0)
        .expect("a asserção acima garante que há uma gravada")
        .id;

    let intruso = entrar(endereco, "intruso-recusa").await?;
    let pode = intruso.snapshot();
    assert!(
        !pode.may_kick && !pode.may_ban && !pode.may_remove_message && !pode.may_move_person,
        "a segunda conta chegou podendo moderar, e este teste não mede mais nada"
    );

    // Os quatro pedidos **saem no fio**: nada no core nem na ponte confere
    // permissão. É essa a razão de este teste existir aqui.
    //
    // Contados um a um, e não lidos do `Snapshot`: aquele guarda o último
    // aviso, então a recusa do primeiro verbo responderia pelos outros três e
    // um `if` esquecido em qualquer um deles passaria despercebido. Cada verbo
    // tem a sua checagem, e um `if` esquecido é uma porta aberta.
    let recusas = Arc::new(Recusas::default());
    intruso.subscribe(Arc::clone(&recusas) as Arc<dyn EventListener>);

    let mut esperadas = 0;
    for (verbo, pedido) in [
        ("expulsar", intruso.kick_person(alvo)),
        ("banir", intruso.ban_person(alvo, None, None)),
        ("remover_mensagem", intruso.remove_message(mensagem)),
        ("mover_pessoa", intruso.move_person(alvo, VOICE_ROOM)),
    ] {
        pedido.unwrap_or_else(|erro| panic!("{verbo} não chegou a ser pedido: {erro}"));
        esperadas += 1;
        assert!(
            ate(&intruso, |_| recusas.quantas() >= esperadas),
            "{verbo}: o servidor recusou em silêncio — {} recusas depois de {esperadas} \
             pedidos, e um silêncio não se distingue de um servidor quebrado",
            recusas.quantas()
        );
    }
    assert_eq!(
        recusas.quantas(),
        4,
        "quatro verbos, quatro recusas: {:?}",
        aviso(&intruso)
    );

    // E o que prova que a recusa é do **servidor**: o alvo continua de pé. Uma
    // casca que tivesse escondido os botões produziria exatamente a mesma tela
    // do lado do intruso, e nenhuma diferença aqui.
    let vitima = anfitriao.snapshot();
    assert_eq!(vitima.ended, None, "o intruso derrubou o Comandante");
    assert!(
        vitima
            .voice_rooms
            .iter()
            .any(|voice_room| voice_room.id == VOICE_ROOM && voice_room.occupied_by_us),
        "o Comandante saiu da sala de voz por conta de um pedido recusado"
    );
    assert_eq!(
        anfitriao.messages().len(),
        1,
        "o intruso apagou a mensagem do Comandante"
    );

    // Nem no banco: uma reconexão é a leitura mais crua que existe.
    let de_volta = entrar(endereco, "testemunha-recusa").await?;
    assert!(
        de_volta.snapshot().ended.is_none(),
        "a testemunha nem conseguiu entrar"
    );

    servidor.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn expulsar_acaba_com_a_sessao_e_deixa_voltar() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, servidor, arquivo) = server("expulsar").await?;

    let anfitriao = entrar_como_comandante(endereco, &arquivo, "anfitriao-expulsar").await?;
    assert!(
        anfitriao.snapshot().may_kick,
        "quem hospeda não recebeu Kick, e o verbo não tem quem o use"
    );

    let visita = entrar(endereco, "visita-expulsar").await?;
    visita.enter_voice_room(VOICE_ROOM, None)?;
    let quem = visita.snapshot().me.expect("a visita tem identidade");
    assert!(
        ate(&anfitriao, |connection| sentados(connection, VOICE_ROOM)
            == 1),
        "a visita não chegou a sentar; expulsar não mede nada"
    );

    anfitriao.kick_person(quem)?;

    // Um: a sessão acaba, e **com o motivo enumerado**. Uma queda sem motivo
    // manda a pessoa procurar problema de rede.
    assert!(
        ate(&visita, |connection| connection.snapshot().ended.is_some()),
        "a sessão da visita continuou de pé depois da expulsão"
    );
    assert_eq!(
        visita.snapshot().ended,
        Some(EndReason::Kicked),
        "a visita foi derrubada sem saber que foi expulsa"
    );

    // Dois: expulsar esvazia a sala **na hora** — e isto se mede sem corrida,
    // numa segunda visita que fica calada de propósito.
    //
    // A asserção seguinte («Três») custa o tempo ocioso do transporte inteiro
    // porque espera o cliente expulso fechar; ela prova que a pessoa some, mas
    // não prova **quando**. A diferença importa: uma expulsão que só esvaziasse a
    // sala aos 20 s, junto com o tempo ocioso, seria indistinguível de uma
    // expulsão que não desocupa nada — e foi exatamente essa cobertura que se
    // perdeu quando «Três» passou a fechar o cliente antes de medir.
    //
    // Aqui ela volta, por construção e não por sorte: o cliente é parado **antes**
    // da expulsão, então não há bateria interna reconectando e reentrando na sala
    // no meio da medida, e o único evento capaz de desocupar o assento dentro do
    // prazo é a própria expulsão. O prazo é o discriminante, e ele é conferido
    // logo abaixo em vez de ficar de palavra.
    assert!(
        PRAZO * 2 <= seele_proto::transport::IDLE_TIMEOUT,
        "o prazo desta asserção deixou de ser mais curto que o tempo ocioso do \
         transporte: o assento sumindo por tempo ocioso passaria por expulsão, e a \
         asserção deixaria de medir o que diz medir"
    );
    let calada = entrar(endereco, "visita-calada").await?;
    calada.enter_voice_room(VOICE_ROOM, None)?;
    let quem_calou = calada
        .snapshot()
        .me
        .expect("a segunda visita tem identidade");
    assert!(
        ate(&anfitriao, |connection| sentado(
            connection, VOICE_ROOM, quem_calou
        )),
        "a segunda visita não chegou a sentar; expulsá-la não mediria nada"
    );
    calada.disconnect();
    anfitriao.kick_person(quem_calou)?;
    assert!(
        ate(&anfitriao, |connection| !sentado(
            connection, VOICE_ROOM, quem_calou
        )),
        "a expulsão não tirou a pessoa da sala de voz dentro de {PRAZO:?}. Como o \
         cliente dela já estava parado, nada além da expulsão podia desocupar o \
         assento — e o tempo ocioso do transporte, que desocuparia, é pelo menos o \
         dobro deste prazo, como a conferência logo acima garante."
    );

    // Três: a sala esvazia para quem ficou — **depois** de o cliente expulso ser
    // fechado de verdade.
    //
    // Esta linha media outra coisa até 2026-09-13, e media por um defeito. A
    // bateria interna do cliente reconecta em milissegundos e **reentra na sala
    // em que estava**, então a pessoa expulsa volta a ocupar o assento quase no
    // mesmo instante. O que esvaziava a sala na tela de quem ficou era a sessão
    // morrendo depois disso e anunciando uma saída que já não era dela: o
    // `PersonLeft` chegava **atrás** do `PersonJoined` da conexão nova e apagava
    // do roster alguém que estava sentado. É exatamente o defeito de campo «o
    // anfitrião não vê um amigo que se vê dentro da sala», e desde que o desmonte
    // passou a conferir de qual sessão ele é (ver `desassentar`), esse anúncio
    // indevido não sai mais.
    //
    // Então o teste fecha o cliente antes de medir. O que fica provado é o que o
    // servidor promete: a expulsão acaba com a sessão, e a sala esvazia quando não
    // há mais conexão daquela pessoa. **Que um expulso consiga reentrar na hora
    // não é deste teste e não é conserto deste guarda** — `EnterVoiceRoom` não
    // confere `Permission::EnterVoiceRoom`, e isso é a pendência #34 de
    // `docs/pendencias.md`, aberta e com as duas metades descritas.
    //
    // O que **esta** linha não cobre, e por isso a asserção «Dois» existe acima:
    // com o cliente expulso ainda conectado, aqui não se afirma nada sobre a
    // janela curta, porque enquanto a #34 estiver aberta a reentrada é legítima e
    // medir 0 sentados nessa janela seria medir quem chega primeiro ao relógio.
    //
    // O que continua provado sobre a expulsão em si: a sessão acaba de verdade e
    // com o motivo certo (a asserção acima), o assento **não** fica guardado pela
    // carência (a asserção «Quatro», abaixo) e a contabilidade por sessão que a
    // expulsão usa está provada nos testes de unidade de `Occupancy` e `Presentes`
    // em `seele-server`.
    visita.disconnect();
    assert!(
        ate_em(
            &anfitriao,
            seele_proto::transport::IDLE_TIMEOUT + Duration::from_secs(8),
            |connection| sentados(connection, VOICE_ROOM) == 0
        ),
        "quem foi expulso e desconectou continua desenhado na sala de voz"
    );

    // Quatro: expulsar é esta sessão e nada além dela — e o assento **não** fica
    // guardado. A janela de carência existe para um trem entrando num túnel;
    // aplicada aqui, devolveria a pessoa à sala de voz de onde ela foi tirada no
    // instante em que reconectasse, e o verbo estaria desfeito por um recurso
    // feito para outra coisa.
    let de_volta = voltar(endereco, "visita-expulsar").await?;
    assert_eq!(de_volta.snapshot().ended, None, "expulsar virou banimento");
    assert!(
        !de_volta
            .snapshot()
            .voice_rooms
            .iter()
            .any(|voice_room| voice_room.occupied_by_us),
        "quem voltou caiu de novo dentro da sala de voz de onde tinha sido expulso"
    );

    servidor.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn banir_acaba_com_a_sessao_e_impede_de_voltar() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, servidor, arquivo) = server("banir").await?;

    let anfitriao = entrar_como_comandante(endereco, &arquivo, "anfitriao-banir").await?;
    let visita = entrar(endereco, "visita-banir").await?;
    let quem = visita.snapshot().me.expect("a visita tem identidade");

    anfitriao.ban_person(quem, Some("inundou a Linha".into()), None)?;

    assert!(
        ate(&visita, |connection| connection.snapshot().ended.is_some()),
        "a sessão de quem foi banido continuou de pé"
    );
    assert_eq!(
        visita.snapshot().ended,
        Some(EndReason::Banned),
        "quem foi banido foi derrubado sem saber por quê"
    );

    // A metade que separa banir de expulsar: a volta é recusada. Sem esta
    // asserção, `banir` implementado como `expulsar` passa o teste inteiro.
    let recusado = tokio::task::spawn_blocking(move || conectar(endereco, "visita-banir")).await?;
    assert!(
        recusado.is_err(),
        "quem foi banido reconectou; banir virou expulsar"
    );

    servidor.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn apagar_uma_mensagem_tira_ela_da_conversa_de_todo_mundo() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, servidor, arquivo) = server("apagar").await?;

    let anfitriao = entrar_como_comandante(endereco, &arquivo, "anfitriao-apagar").await?;
    anfitriao.open_channel(LINE)?;

    let visita = entrar(endereco, "visita-apagar").await?;
    visita.open_channel(LINE)?;
    visita.send_message(LINE, "padrão azul".into())?;
    visita.send_message(LINE, "isto some".into())?;

    assert!(
        ate(&anfitriao, |connection| connection.messages().len() == 2),
        "as duas mensagens não chegaram ao Comandante"
    );
    let some = anfitriao.messages()[1].id;

    anfitriao.remove_message(some)?;

    // Some, e não fica marcada. As duas metades da decisão estão amarradas:
    // `Messages::remove` limpa o corpo e carimba `deleted_at`, o `history`
    // filtra o que está carimbado, e o `Room::apply` tira a linha da tela. O que
    // a linha sobrevivente serve é a não deixar resposta apontando para o vazio.
    assert!(
        ate(&anfitriao, |connection| connection.messages().len() == 1),
        "a mensagem apagada continua na conversa de quem apagou"
    );
    assert!(
        ate(&visita, |connection| connection.messages().len() == 1),
        "a mensagem apagada continua na conversa de quem a escreveu"
    );
    assert_eq!(anfitriao.messages()[0].body, "padrão azul");

    // E a outra metade da permissão: o autor apaga a **própria** sem ter
    // `RemoveMessage`. A permissão do specs/04 diz «de outra pessoa», e um
    // servidor onde consertar o próprio erro de digitação precisa de um operador é
    // um servidor onde se fala com o operador sobre erros de digitação.
    assert!(
        !visita.snapshot().may_remove_message,
        "a visita tem a permissão, e esta metade do teste não mede nada"
    );
    let propria = visita.messages()[0].id;
    visita.remove_message(propria)?;
    assert!(
        ate(&visita, |connection| connection.messages().is_empty()),
        "o autor não conseguiu apagar a própria mensagem: {:?}",
        aviso(&visita)
    );
    assert!(
        ate(&anfitriao, |connection| connection.messages().is_empty()),
        "a remoção pelo autor não chegou a quem estava lendo"
    );

    servidor.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn mover_leva_a_pessoa_e_a_conta_na_sala_nova() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, servidor, arquivo) = server("mover").await?;

    let anfitriao = entrar_como_comandante(endereco, &arquivo, "anfitriao-mover").await?;
    anfitriao.create_voice_room("SALA-02 SALA DOS FUNDOS".into(), 8, None)?;
    assert!(
        ate(&anfitriao, |connection| connection
            .snapshot()
            .voice_rooms
            .len()
            == 2),
        "a segunda sala de voz não foi feita, e não há para onde mover ninguém"
    );
    let destino = anfitriao.snapshot().voice_rooms[1].id;

    let visita = entrar(endereco, "visita-mover").await?;
    visita.enter_voice_room(VOICE_ROOM, None)?;
    let quem = visita.snapshot().me.expect("a visita tem identidade");
    assert!(
        ate(&visita, |connection| connection
            .snapshot()
            .voice_rooms
            .iter()
            .any(
                |voice_room| voice_room.id == VOICE_ROOM && voice_room.occupied_by_us
            )),
        "a visita não entrou na primeira sala de voz"
    );
    // **E o servidor confirmou a entrada, antes de mover.** O `occupied_by_us` da
    // visita é otimista: a FFI o marca quando o pedido sai para o enlace
    // (`seele-ffi`, `Command::EnterVoiceRoom`), e não quando o servidor o assenta.
    // Sem esta espera, o `MovePerson` podia chegar ao servidor antes do
    // `EnterVoiceRoom`: o servidor movia a visita para a segunda sala, e o
    // `EnterVoiceRoom` atrasado a sentava de volta na primeira — e quem assiste
    // via, corretamente, `[(1, 1), (2, 0)]` (a falha de 26/10/2026 na suíte
    // inteira, que não reproduziu isolada; a ordem não foi traçada naquela
    // execução). O roster de quem assiste é o que o servidor publicou, e é ele
    // que diz que a entrada aconteceu.
    assert!(
        ate(&anfitriao, |connection| sentado(
            connection, VOICE_ROOM, quem
        ) && !sentado(
            connection, destino, quem
        )),
        "o servidor não confirmou a visita na primeira sala de voz; mover agora \
         disputaria com a entrada dela"
    );

    anfitriao.move_person(quem, destino)?;

    // Um: quem foi movido muda de sala do próprio lado. Sem isto a pessoa
    // continuaria mandando voz para a sala que ela acha que ainda é a dela.
    assert!(
        ate(&visita, |connection| connection
            .snapshot()
            .voice_rooms
            .iter()
            .any(
                |voice_room| voice_room.id == destino && voice_room.occupied_by_us
            )),
        "quem foi movido continua desenhado na sala de voz antiga"
    );
    assert!(
        !visita
            .snapshot()
            .voice_rooms
            .iter()
            .any(|voice_room| voice_room.id == VOICE_ROOM && voice_room.occupied_by_us),
        "a pessoa ficou nas duas salas de voz ao mesmo tempo"
    );

    // Dois: a pessoa é **contada**. Ser movido em silêncio é indistinguível de
    // um cliente que se perdeu de onde estava.
    assert!(
        ate(&visita, |connection| aviso(connection)
            == Some(NoticeReason::MovedByOperator)),
        "quem foi movido não recebeu aviso nenhum: {:?}",
        aviso(&visita)
    );

    // Três: todo mundo vê. Para quem assiste, um movimento é uma saída e uma
    // entrada, que é o que o roster já sabe desenhar.
    assert!(
        ate(&anfitriao, |connection| sentados(connection, destino) == 1
            && sentados(connection, VOICE_ROOM) == 0),
        "quem assiste vê a visita em {:?}",
        anfitriao
            .snapshot()
            .voice_rooms
            .iter()
            .map(|voice_room| (voice_room.id, voice_room.people.len()))
            .collect::<Vec<_>>()
    );

    servidor.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn um_operador_modera_pessoas_e_nao_o_comandante() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, servidor, arquivo) = server("hierarquia").await?;

    // O anfitrião recebe o Comandante (desde a 0.17, ninguém o ganha por
    // chegar primeiro: ADR 0064).
    let anfitriao = entrar_como_comandante(endereco, &arquivo, "anfitriao-hierarquia").await?;
    let comandante = anfitriao.snapshot().me.expect("identidade");

    // O segundo chega como Pessoa; é promovido a Operador pelo banco, que é o
    // que a tela de papéis fará um dia.
    let operador = entrar(endereco, "operador-hierarquia").await?;
    dar_papel(
        &arquivo,
        seele_proto::ids::PersonId(operador.snapshot().me.expect("identidade")),
        OPERATOR_ROLE,
    );
    drop(operador);
    let operador = voltar(endereco, "operador-hierarquia").await?;
    let poderes = operador.snapshot();
    assert!(
        poderes.may_kick && poderes.may_ban,
        "o Operador não recebeu a moderação que o specs/04 lhe dá: {poderes:?}"
    );

    // O verbo funciona: sem esta metade, «o Operador não bane o Comandante»
    // passaria com um Operador que não consegue banir ninguém.
    let visita = entrar(endereco, "visita-hierarquia").await?;
    let alguem = visita.snapshot().me.expect("identidade");
    operador.kick_person(alguem)?;
    assert!(
        ate(&visita, |connection| connection.snapshot().ended
            == Some(EndReason::Kicked)),
        "o Operador não conseguiu expulsar um Pessoa comum"
    );

    // E não funciona para cima. A `specs/04-servidor-seele.md` dá «moderação»
    // ao Operador e tudo ao Comandante, o que sozinho deixaria promover um
    // amigo por uma noite significar entregar-lhe a chave de trancar você fora
    // do seu próprio servidor, para sempre, com um verbo que a spec diz que ele
    // deve ter.
    operador.ban_person(comandante, None, None)?;
    assert!(
        ate(&operador, |connection| aviso(connection)
            == Some(NoticeReason::PermissionDenied)),
        "o servidor deixou o Operador banir o Comandante em silêncio"
    );
    assert_eq!(
        anfitriao.snapshot().ended,
        None,
        "o Operador baniu o Comandante do servidor que ele hospeda"
    );
    let ainda =
        tokio::task::spawn_blocking(move || conectar(endereco, "anfitriao-hierarquia")).await?;
    assert!(
        ainda.is_ok(),
        "o Comandante ficou trancado para fora do próprio servidor: {ainda:?}"
    );

    servidor.shutdown();
    Ok(())
}
