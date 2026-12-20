//! **O motivo do banimento num servidor cego** (ADR 0076), ponta a
//! ponta: a ponte do app contra um `seeled --cego` de verdade.
//!
//! O motivo é texto livre que quem modera escreve sobre uma pessoa. Num
//! servidor comum ele fica no registro de quem hospeda, como sempre
//! (`mesa_de_texto` confere). Num servidor cego ele ficava em claro na máquina
//! cujo modelo promete não ler texto. As perguntas:
//!
//! - quem modera bane com um motivo, e a pessoa sai banida, como antes;
//! - o motivo não chega ao banco nem ao diário do banco;
//! - um motivo gravado antes desta versão não volta na lista de banidos.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use seele_ffi::{ConnectConfig, Connection, EndReason};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

const ESPERA: Duration = Duration::from_secs(15);
const DONO: u8 = 1;
const MEMBRO: u8 = 2;
const MOTIVO: &str = "MOTIVO-DO-BANIMENTO-3f9a";
const MOTIVO_DE_ANTES: &str = "MOTIVO-GRAVADO-ANTES-7c1e";

fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

fn impressao(semente: u8) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

async fn subir_cego(casa: &Path) -> (SocketAddr, Arc<Daemon>) {
    sem_degrau_4();
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(casa.join("seele.db")),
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
    (endereco, daemon)
}

async fn ponte(endereco: SocketAddr, casa: &Path, nome: &str, semente: u8) -> Arc<Connection> {
    let pasta = casa.join(nome);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("identity.key"), [semente; 32]).unwrap();
    let home = pasta.to_string_lossy().into_owned();
    let nickname = nome.to_owned();
    let (ponte, _confianca) = tokio::task::spawn_blocking(move || {
        Connection::connect(ConnectConfig {
            server: endereco.to_string(),
            alternate_servers: Vec::new(),
            nickname,
            home,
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
    .await
    .unwrap()
    .expect("a ponte entra");
    ponte
}

/// Espera o predicado, sem dormir a thread (o servidor roda neste executor).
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

/// Se `texto` aparece em algum dos arquivos do banco: o principal e o diário
/// (WAL), onde uma escrita recente mora antes de ir ao principal.
fn no_disco(casa: &Path, texto: &str) -> bool {
    ["seele.db", "seele.db-wal"].iter().any(|nome| {
        std::fs::read(casa.join(nome)).is_ok_and(|bytes| {
            bytes
                .windows(texto.len())
                .any(|janela| janela == texto.as_bytes())
        })
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn num_servidor_cego_o_motivo_do_banimento_nao_fica_nem_volta() {
    let casa = tempfile::tempdir().unwrap();
    let (endereco, _daemon) = subir_cego(casa.path()).await;
    let dono = ponte(endereco, casa.path(), "dono", DONO).await;
    let membro = ponte(endereco, casa.path(), "membro", MEMBRO).await;
    assert!(
        ate_que(|| membro.snapshot().me.is_some()).await,
        "o membro entrou sem identidade"
    );
    let quem = membro.snapshot().me.unwrap();

    dono.ban_person(quem, Some(MOTIVO.into()), None)
        .expect("banir");
    assert!(
        ate_que(|| membro.snapshot().ended == Some(EndReason::Banned)).await,
        "o banimento deixou de valer no servidor cego: {:?}",
        membro.snapshot().ended
    );

    // O banco guarda o banimento, sem o motivo.
    let banco = rusqlite::Connection::open(casa.path().join("seele.db")).unwrap();
    let motivos: Vec<Option<String>> = banco
        .prepare("SELECT reason FROM bans")
        .unwrap()
        .query_map([], |linha| linha.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(motivos, [None], "o motivo foi gravado no servidor cego");
    assert!(
        !no_disco(casa.path(), MOTIVO),
        "o motivo está nos arquivos do banco do servidor cego"
    );

    // Um motivo de antes desta versão, já no banco, não volta a quem pede a
    // lista.
    banco
        .execute("UPDATE bans SET reason = ?1", [MOTIVO_DE_ANTES])
        .unwrap();
    drop(banco);
    dono.list_bans().expect("pedir a lista");
    assert!(
        ate_que(|| dono.banidos().len() == 1).await,
        "a lista de banidos não chegou"
    );
    let banido = dono.banidos().remove(0);
    assert_eq!(banido.person, quem);
    assert_eq!(
        banido.reason, None,
        "o servidor cego devolveu um motivo gravado antes"
    );
}
