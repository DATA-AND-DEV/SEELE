//! **O dono de um servidor cego da VPS do SEELE convida pelo app** (relato do
//! dono, 05/12, app 2.0.4: «num servidor cego eu não consigo pegar o link
//! rápido nem o link de navegador [...] acho que ele nem entende que eu sou o
//! dono daquele servidor»).
//!
//! O servidor é montado como a frota monta (`seele_frota::agente::executor`):
//! a portaria ligada e o convite do dono criados **antes** da primeira subida
//! (`seeled portaria ligar`, `seeled convite --dono`), e a subida com `--cego`
//! e `--proprietario <impressão da chave da conta>`. A conta é a chave da
//! identidade (`seele_core::conta`), então a impressão do `--proprietario` é a
//! da `identity.key` do app do dono.
//!
//! As perguntas, pela ponte de verdade (`seele_ffi::Connection`, o que o
//! Tauri segura):
//!
//! - o dono entra pelo convite do dono e **é o dono**: o servidor diz
//!   `proprietario` nas permissões dele, e o retrato deixa personalizar;
//! - quem chega sem convite não entra (só por convite: a portaria segura);
//! - o dono cria o convite com a chave, e o link dele leva o token e o
//!   `cego=`; o mesmo link na forma do navegador (`https://<origem>/#…`) se lê
//!   igual na página, com o segredo;
//! - quem entra por esse convite recebe a chave pelo envelope do convite,
//!   **sem o dono conectado**, e lê o que o dono escreveu.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use seele_ffi::{ConnectConfig, Connection, ConnectionError, Event, EventListener};
use seele_proto::ids::ChannelId;
use seele_server::persistence::{Location, Persistence};
use seele_server::{Daemon, ServerConfig};

const ESPERA: Duration = Duration::from_secs(15);
const LINHA: ChannelId = ChannelId(1);
const DONO: u8 = 1;
const NAMORADA: u8 = 2;
const DE_FORA: u8 = 9;

fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

fn impressao(semente: u8) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

/// O banco como o agente da frota o deixa antes da primeira subida: a
/// portaria ligada e o convite do dono. Devolve o token do convite do dono.
fn preparar_como_a_frota(banco: &Path) -> String {
    let mut persistence = Persistence::open(&Location::File(banco.to_path_buf())).expect("o banco");
    seele_server::portaria::ligar(&mut persistence, true).expect("portaria ligar");
    seele_server::admissao::criar_convite_do_dono(&mut persistence, "dono").expect("convite --dono")
}

async fn subir_como_a_frota(casa: &Path) -> (SocketAddr, String, Arc<Daemon>) {
    sem_degrau_4();
    let banco = casa.join("seele.db");
    let do_dono = preparar_como_a_frota(&banco);
    let config = ServerConfig {
        name: "Servidor da VPS".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(banco),
        proprietario: Some(impressao(DONO)),
        cego: true,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("subir"));
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    (endereco, do_dono, daemon)
}

/// Os eventos de uma ponte, guardados para o teste ler.
#[derive(Default)]
struct Ouvido(Mutex<Vec<Event>>);

impl EventListener for Ouvido {
    fn on_event(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

impl Ouvido {
    fn convite_cego(&self) -> Option<(String, Option<String>)> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find_map(|evento| match evento {
                Event::ConviteCegoCriado { token, segredo } => {
                    Some((token.clone(), segredo.clone()))
                }
                _ => None,
            })
    }
}

/// Uma ponte com a identidade desta semente, pelo convite `token`.
async fn ponte(
    endereco: SocketAddr,
    casa: &Path,
    nome: &str,
    semente: u8,
    token: Option<String>,
) -> Result<Arc<Connection>, ConnectionError> {
    let pasta = casa.join(nome);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("identity.key"), [semente; 32]).unwrap();
    let home = pasta.to_string_lossy().into_owned();
    let nickname = nome.to_owned();
    tokio::task::spawn_blocking(move || {
        Connection::connect(ConnectConfig {
            server: endereco.to_string(),
            alternate_servers: Vec::new(),
            nickname,
            home,
            join_secret: token,
            expected_fingerprint: None,
            codigo_esperado: None,
            bilhete: None,
            audio: false,
            capture_device: None,
            playback_device: None,
            relays: None,
        })
    })
    .await
    .unwrap()
    .map(|(ponte, _confianca)| ponte)
}

async fn ate_que(mut pronto: impl FnMut() -> bool) -> bool {
    let prazo = tokio::time::Instant::now() + ESPERA;
    while tokio::time::Instant::now() < prazo {
        if pronto() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    pronto()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_dono_da_vps_e_dono_convida_com_a_chave_e_a_convidada_le_sem_ele() {
    let casa = tempfile::tempdir().unwrap();
    let (endereco, do_dono, _daemon) = subir_como_a_frota(casa.path()).await;

    // ------------------------------------------------ o dono entra e é dono
    let dono = ponte(endereco, casa.path(), "dono", DONO, Some(do_dono))
        .await
        .expect("o dono entra pelo convite do dono");
    let ouvido = Arc::new(Ouvido::default());
    dono.subscribe(Arc::clone(&ouvido) as Arc<dyn EventListener>);
    dono.open_channel(LINHA.0).expect("abrir a linha");
    assert!(
        ate_que(|| dono.snapshot().cego.is_some_and(|cego| cego.tem_a_chave)).await,
        "a primeira chave não nasceu no app do dono: {:?}",
        dono.snapshot().cego
    );
    assert!(
        dono.snapshot().may_customise_server,
        "o retrato do dono não deixa personalizar o servidor"
    );
    dono.pedir_cargos().expect("pedir os cargos");
    assert!(
        ate_que(|| dono
            .cargos_na_tela()
            .suas
            .is_some_and(|suas| suas.proprietario))
        .await,
        "o servidor não disse ao dono que ele é o proprietário: {:?}",
        dono.cargos_na_tela().suas
    );
    let codigo = dono
        .codigo_do_servidor()
        .expect("o código do servidor desta sessão");

    // --------------------------------------- sem convite, ninguém entra
    let sem_convite = ponte(endereco, casa.path(), "de-fora", DE_FORA, None).await;
    assert!(
        sem_convite.is_err(),
        "um servidor só por convite deixou entrar quem chegou sem convite"
    );

    // ------------------------------------- o dono escreve e convida
    dono.send_message(LINHA.0, "vem pro servidor, amor".into())
        .expect("mandar");
    assert!(
        ate_que(|| dono
            .messages()
            .iter()
            .any(|m| m.body == "vem pro servidor, amor" && m.id != 0))
        .await,
        "a mensagem do dono não foi confirmada"
    );
    dono.criar_convite_cego("namorada".into(), true)
        .expect("criar o convite com a chave");
    assert!(
        ate_que(|| ouvido.convite_cego().is_some()).await,
        "o ConviteCegoCriado não voltou"
    );
    let (token, segredo) = ouvido.convite_cego().unwrap();
    let segredo = segredo.expect("o convite com a chave volta com o segredo");
    let link = dono.link_do_convite_cego(&endereco.to_string(), &token, Some(&segredo));
    assert!(
        link.contains(&format!("convite={token}")) && link.contains(&format!("cego={segredo}")),
        "o link do convite não leva o token e o cego=: {link}"
    );

    // **O link do navegador** do mesmo convite: o corpo do `seele://` no
    // fragmento da origem do produto. A página o lê com o segredo.
    let do_navegador = format!(
        "https://{}/#{}",
        seele_proto::uri::ORIGEM_DO_NAVEGADOR,
        link.trim_start_matches("seele://")
    );
    let lido = seele_web::link_do_navegador(&do_navegador, seele_proto::uri::ORIGEM_DO_NAVEGADOR);
    assert_eq!(lido["link"]["convite"], token.as_str(), "{lido}");
    assert_eq!(lido["link"]["cego"], segredo.as_str(), "{lido}");
    // **E o link curto do navegador** (`#CÓDIGO?convite=…&cego=…`): a página
    // tem de levar o segredo também, ou a convidada entra sem a chave.
    let curto = format!(
        "https://{}/#{codigo}?convite={token}&cego={segredo}",
        seele_proto::uri::ORIGEM_DO_NAVEGADOR
    );
    let lido_curto = seele_web::link_curto(&curto, seele_proto::uri::ORIGEM_DO_NAVEGADOR);
    assert_eq!(
        lido_curto["link_curto"]["convite"],
        token.as_str(),
        "{lido_curto}"
    );
    assert_eq!(
        lido_curto["link_curto"]["cego"],
        segredo.as_str(),
        "o link curto do navegador perde o cego=: {lido_curto}"
    );

    // --------------- o dono sai, e a convidada entra pelo link e lê
    dono.disconnect();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let lido = seele_proto::uri::analisar(&link).expect("o link se lê");
    let namorada = ponte(
        endereco,
        casa.path(),
        "namorada",
        NAMORADA,
        lido.token.clone(),
    )
    .await
    .expect("a convidada entra pelo convite com a chave");
    namorada.entregar_segredo_cego_do_convite(lido.segredo_cego.as_ref().expect("o cego="));
    namorada.open_channel(LINHA.0).expect("abrir a linha");
    assert!(
        ate_que(|| namorada
            .snapshot()
            .cego
            .is_some_and(|cego| cego.tem_a_chave))
        .await,
        "a convidada não recebeu a chave pelo envelope do convite: {:?}",
        namorada.snapshot().cego
    );
    assert!(
        ate_que(|| namorada
            .messages()
            .iter()
            .any(|m| m.body == "vem pro servidor, amor"))
        .await,
        "a convidada não lê o que o dono escreveu: {:?}",
        namorada
            .messages()
            .iter()
            .map(|m| m.body.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        !namorada.snapshot().may_customise_server,
        "a convidada não é dona"
    );
    // **A lista de quem tem a chave, na tela dela, sem alarme**: até a 2.0.5
    // o auto-registro do convite era uma segunda «origem» e acendia o
    // vermelho na cara de quem acabou de entrar.
    let com_as_duas = || {
        namorada
            .snapshot()
            .cego
            .and_then(|cego| cego.lista)
            .filter(|lista| lista.pessoas.len() == 2)
    };
    assert!(
        ate_que(|| com_as_duas().is_some()).await,
        "a lista com o dono e a convidada não chegou: {:?}",
        namorada.snapshot().cego.and_then(|cego| cego.lista)
    );
    let lista = com_as_duas().unwrap();
    assert!(
        !lista.duas_origens && lista.alarmes == 0 && lista.sumidas.is_empty(),
        "a lista acende o alarme na tela da convidada: {lista:#?}"
    );
}
