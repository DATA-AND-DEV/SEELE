//! O retrato sem rede: uma conexão que não existe, com o mesmo `fold` e o mesmo
//! `snapshot` de uma que existe.
//!
//! Para os testes deste crate, que dobram mensagens à mão desde sempre, e para
//! a conformidade dos dois produtores de retrato
//! (`crates/seele-conformance/tests/dois_produtores_de_snapshot.rs`, fase 2 da
//! Tarefa 2.2 da F4). Lá, o `seele-web` recebe as mesmas mensagens, e os dois
//! retratos têm de ser o mesmo campo a campo.
//!
//! Fora dos testes, só existe com a feature `conformidade`, que só o
//! `seele-conformance` liga: o produto não leva uma conexão de mentira.

use std::sync::atomic::{AtomicBool, AtomicU8};
use std::sync::{Arc, Mutex};

use crate::{EscolhaDeTela, Room, Shared, VozDaSala};

/// O `Shared` de uma conexão que nunca abriu, com `apelido` digitado.
pub(crate) fn shared(apelido: &str) -> Arc<Shared> {
    Arc::new(Shared {
        minha_chave: [0; 32],
        caminho_medido: std::sync::atomic::AtomicU32::new(0),
        link_battery: AtomicBool::new(false),
        link_seconds: std::sync::atomic::AtomicU64::new(0),
        link_attempts: std::sync::atomic::AtomicU32::new(0),
        messages_revision: std::sync::atomic::AtomicU64::new(0),
        fora_do_ar_revision: std::sync::atomic::AtomicU64::new(0),
        icon_revision: std::sync::atomic::AtomicU64::new(0),
        person_icons_revision: std::sync::atomic::AtomicU64::new(0),
        perfis: crate::perfis::DoPerfil::negociado(seele_core::PROTOCOL_VERSION),
        room: Mutex::new(Room::new()),
        listeners: Mutex::new(Vec::new()),
        sessao: crate::SessaoId::nova(),
        geracao: std::sync::atomic::AtomicU64::new(1),
        voice: VozDaSala::nova(false, seele_core::DeviceChoice::default()),
        media: Mutex::new(None),
        nickname: Mutex::new(apelido.into()),
        link_state: AtomicU8::new(0),
        rtt_micros: std::sync::atomic::AtomicU64::new(0),
        jitter_de_chegada_micros: std::sync::atomic::AtomicU64::new(0),
        caminho: Mutex::new(None),
        par_escolhido: Mutex::new(None),
        relay_do_caminho: Mutex::new(None),
        pela_nuvem: std::sync::atomic::AtomicBool::new(false),
        falando_pela_nuvem: Mutex::new(std::collections::BTreeSet::new()),
        perda_na_subida: std::sync::atomic::AtomicU32::new(
            crate::amostra_da_voz::SEM_PERDA_NA_SUBIDA,
        ),
        impressao_do_servidor: Mutex::new(None),
        signal: AtomicU8::new(0),
        running: AtomicBool::new(true),
        pending_weights: Mutex::new(Vec::new()),
        tuneis: Mutex::new(crate::TabelaDeTuneis::default()),
        limites_da_tela: Mutex::new(None),
        parada_da_tela: Mutex::new(Default::default()),
        codificador_da_tela: Mutex::new(None),
        tela_escolhida: Mutex::new(EscolhaDeTela::NinguemEscolheu),
        tela_ligada: Mutex::new(seele_core::retrato::TelaLigada::default()),
        fontes_de_tela: Mutex::new(Vec::new()),
        camera: std::sync::Mutex::new(None),
    })
}

/// Os retratos que o desktop desenharia: um logo depois da entrada, e um
/// depois de cada mensagem.
///
/// A entrada é o `room.adopt(client.sessao(), &config.nickname)` do `connect`,
/// e cada mensagem passa pelo `fold` da sessão viva, inteiro. O retrato é o
/// `Connection::snapshot`.
#[cfg(feature = "conformidade")]
#[must_use]
pub fn retratos(
    sessao: &seele_core::SessionInfo,
    apelido: &str,
    sala: Option<seele_core::VoiceRoomId>,
    mensagens: &[seele_core::ServerMessage],
) -> Vec<crate::Snapshot> {
    let shared = shared(apelido);
    adotar(&shared, sessao, apelido, sala);
    let (commands, _fila) = tokio::sync::mpsc::unbounded_channel();
    let conexao = crate::Connection {
        commands,
        shared: Arc::clone(&shared),
        encerrada: Mutex::new(None),
        ligacao: None,
        qualidade: Default::default(),
    };
    let mut retratos = vec![conexao.snapshot()];
    for mensagem in mensagens {
        crate::fold(&shared, mensagem);
        retratos.push(conexao.snapshot());
    }
    retratos
}

/// A entrada na sessão, e na `sala` se a pessoa já começa numa.
#[cfg(feature = "conformidade")]
fn adotar(
    shared: &Arc<crate::Shared>,
    sessao: &seele_core::SessionInfo,
    apelido: &str,
    sala: Option<seele_core::VoiceRoomId>,
) {
    if let Ok(mut room) = shared.room.lock() {
        room.adopt(sessao, apelido);
        if let Some(sala) = sala {
            room.enter_voice_room(sala);
        }
    }
}

/// O que a casca do desktop ouviria de uma mensagem: os eventos, na ordem em
/// que saíram, e os quatro números que quem dobra conta, lidos logo depois.
#[cfg(feature = "conformidade")]
#[derive(Debug, Clone, PartialEq)]
pub struct Ouvido {
    /// Os eventos que o `fold` mandou aos ouvintes.
    pub eventos: Vec<crate::Event>,
    /// O `icon_revision` do retrato.
    pub icon_revision: u64,
    /// O `person_icons_revision` do retrato.
    pub person_icons_revision: u64,
    /// O `messages_revision` do retrato.
    pub messages_revision: u64,
    /// O `fora_do_ar_revision` do retrato.
    pub fora_do_ar_revision: u64,
}

/// Os eventos que o desktop ouviria, mensagem por mensagem: a mesma entrada de
/// [`retratos`], com um ouvinte inscrito pelo `Connection::subscribe` de
/// verdade, e o caminho inteiro de uma mensagem na sessão viva — o `receber`
/// (que responde o peso de uma linha antes de dobrar) e as transferências
/// drenadas depois, como o laço da conexão faz.
#[cfg(feature = "conformidade")]
#[must_use]
pub fn eventos(
    sessao: &seele_core::SessionInfo,
    apelido: &str,
    sala: Option<seele_core::VoiceRoomId>,
    mensagens: &[seele_core::ServerMessage],
) -> Vec<Ouvido> {
    struct Anota(Mutex<Vec<crate::Event>>);
    impl crate::EventListener for Anota {
        fn on_event(&self, event: crate::Event) {
            if let Ok(mut anotados) = self.0.lock() {
                anotados.push(event);
            }
        }
    }

    let shared = shared(apelido);
    adotar(&shared, sessao, apelido, sala);
    let (commands, _fila) = tokio::sync::mpsc::unbounded_channel();
    let conexao = crate::Connection {
        commands,
        shared: Arc::clone(&shared),
        encerrada: Mutex::new(None),
        ligacao: None,
        qualidade: Default::default(),
    };
    let anota = Arc::new(Anota(Mutex::new(Vec::new())));
    conexao.subscribe(Arc::clone(&anota) as Arc<dyn crate::EventListener>);
    mensagens
        .iter()
        .map(|mensagem| {
            crate::receber(&shared, mensagem);
            for aviso in shared.drain_transfers() {
                shared.notify(&crate::Event::TransferChanged { transfer: aviso });
            }
            let eventos = anota
                .0
                .lock()
                .map(|mut anotados| std::mem::take(&mut *anotados))
                .unwrap_or_default();
            let retrato = conexao.snapshot();
            Ouvido {
                eventos,
                icon_revision: retrato.icon_revision,
                person_icons_revision: retrato.person_icons_revision,
                messages_revision: retrato.messages_revision,
                fora_do_ar_revision: retrato.fora_do_ar_revision,
            }
        })
        .collect()
}

/// O que a casca do desktop recebe de uma entrada que falhou: a regra do
/// `classify_connect_failure`, para a conformidade dos dois produtores de
/// recusa (`dois_produtores_de_recusa.rs`). O navegador recusa pela
/// `seele_web::ligacao`, e a frase na tela tem de ser a mesma.
#[cfg(feature = "conformidade")]
#[must_use]
pub fn recusa(erro: &seele_core::ConnectError) -> crate::ConnectionError {
    crate::classify_connect_failure(erro)
}

/// A conversa do canal aberto que a casca do desktop lê (o `messages` da
/// `Connection`), de um `Room` montado à mão: para a conformidade dos dois
/// produtores da conversa (`dois_produtores_da_conversa.rs`).
#[cfg(feature = "conformidade")]
#[must_use]
pub fn conversa(room: &Room) -> Vec<crate::Message> {
    crate::messages_of(room)
}

/// O FORA DO AR que a casca do desktop lê (o `membros_fora_do_ar`).
#[cfg(feature = "conformidade")]
#[must_use]
pub fn fora_do_ar(room: &Room) -> Vec<crate::MembroForaDoAr> {
    let shared = shared("");
    if let Ok(mut dentro) = shared.room.lock() {
        *dentro = room.clone();
    }
    let (commands, _fila) = tokio::sync::mpsc::unbounded_channel();
    let conexao = crate::Connection {
        commands,
        shared,
        encerrada: Mutex::new(None),
        ligacao: None,
        qualidade: Default::default(),
    };
    conexao.membros_fora_do_ar()
}

/// A prévia de um anexo que a casca do desktop recebe (o `preview_of`), para a
/// conformidade dos dois produtores de prévia (`dois_produtores_da_previa.rs`).
#[cfg(feature = "conformidade")]
#[must_use]
pub fn previa(
    attachment: u64,
    claimed: &str,
    chegada: Option<seele_core::enlace::Previa>,
) -> crate::Preview {
    crate::preview_of(attachment, claimed, chegada)
}
