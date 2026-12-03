//! **O app nativo num servidor cego** (ADR 0076), ponta a ponta: a ponte
//! (`seele_ffi::Connection`, o que o Tauri segura) contra um `seeled --cego`
//! de verdade, e um terceiro cliente cru que só vê o fio.
//!
//! As perguntas que uma pessoa faria:
//!
//! - o dono entra, a primeira chave nasce no app dele, e ele é avisado de que
//!   o histórico não volta sem ela;
//! - o que ele escreve vai ao fio trancado (`cego1:`), sem uma letra do claro;
//! - quem entra depois recebe a chave de quem já tem, e lê;
//! - o anexo sobe com nome e tipo neutros, e quem tem a chave vê o nome real.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use seele_core::{Client, MemoryPinStore};
use seele_ffi::{ConnectConfig, Connection};
use seele_proto::control::{AttachmentInfo, ServerMessage};
use seele_proto::ids::ChannelId;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

const ESPERA: Duration = Duration::from_secs(15);
const LINHA: ChannelId = ChannelId(1);
const DONO: u8 = 1;
const MEMBRO: u8 = 2;
const DE_FORA: u8 = 9;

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

/// Uma ponte com a identidade desta semente, e a linha aberta.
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
    ponte.open_channel(LINHA.0).expect("abrir a linha");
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

/// Espera um quadro do fio que o predicado aceite.
async fn no_fio<T>(
    cliente: &mut Client,
    mut quero: impl FnMut(&ServerMessage) -> Option<T>,
) -> Option<T> {
    let prazo = tokio::time::Instant::now() + ESPERA;
    loop {
        let restante = prazo.saturating_duration_since(tokio::time::Instant::now());
        if restante.is_zero() {
            return None;
        }
        let Ok(Ok(evento)) = tokio::time::timeout(restante, cliente.next_event()).await else {
            return None;
        };
        if let Some(achado) = quero(&evento) {
            return Some(achado);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_texto_e_o_anexo_vao_trancados_e_quem_entra_depois_le_quando_a_chave_chega() {
    let casa = tempfile::tempdir().unwrap();
    let (endereco, _daemon) = subir_cego(casa.path()).await;

    // O dono: a primeira chave nasce no app dele, com o aviso.
    let dono = ponte(endereco, casa.path(), "dono", DONO).await;
    assert!(
        ate_que(|| dono.snapshot().cego.is_some_and(|cego| cego.tem_a_chave)).await,
        "a primeira chave do grupo não nasceu no app do dono: {:?}",
        dono.snapshot().cego
    );
    assert!(
        dono.snapshot().cego.is_some_and(|cego| cego.aviso_ao_dono),
        "o dono criou a chave e não foi avisado de que o histórico não volta sem ela"
    );

    // Quem só vê o fio.
    let mut fio = Client::connect(
        endereco,
        "localhost",
        &endereco.to_string(),
        "de-fora",
        &ed25519_dalek::SigningKey::from_bytes(&[DE_FORA; 32]),
        Arc::new(MemoryPinStore::new()),
        None,
        None,
    )
    .await
    .expect("o cliente cru entra");
    fio.join_channel(LINHA).await.expect("a linha");

    // O texto vai trancado.
    dono.send_message(LINHA.0, "o segredo da festa".into())
        .expect("mandar");
    let corpo = no_fio(&mut fio, |mensagem| match mensagem {
        ServerMessage::MessageReceived {
            body,
            attachment: None,
            ..
        } if !body.is_empty() => Some(body.clone()),
        _ => None,
    })
    .await
    .expect("a mensagem do dono não passou pelo fio");
    assert!(corpo.starts_with("cego1:"), "foi ao fio em claro: {corpo}");
    assert!(!corpo.contains("segredo"), "o claro vazou no fio: {corpo}");

    // Quem entra depois recebe a chave de quem tem, e lê.
    let membro = ponte(endereco, casa.path(), "membro", MEMBRO).await;
    assert!(
        ate_que(|| membro
            .messages()
            .iter()
            .any(|mensagem| mensagem.body == "o segredo da festa"))
        .await,
        "o membro não abriu a mensagem: chave {:?}, mensagens {:?}",
        membro.snapshot().cego,
        membro
            .messages()
            .iter()
            .map(|m| (m.body.clone(), m.cego))
            .collect::<Vec<_>>()
    );

    // O anexo sobe com nome e tipo neutros.
    let foto = casa.path().join("foto-da-festa.png");
    std::fs::write(&foto, vec![0x5a_u8; 200_000]).unwrap();
    dono.send_attachment(
        LINHA.0,
        "olha a foto".into(),
        foto.to_string_lossy().into_owned(),
        "foto-da-festa.png".into(),
        "image/png".into(),
    )
    .expect("mandar o anexo");
    let (anexo, corpo): (AttachmentInfo, String) = no_fio(&mut fio, |mensagem| match mensagem {
        ServerMessage::MessageReceived {
            body,
            attachment: Some(anexo),
            ..
        } => Some((anexo.clone(), body.clone())),
        _ => None,
    })
    .await
    .expect("o anexo do dono não passou pelo fio");
    assert_eq!(anexo.file_name, "cifrado", "o nome real foi ao servidor");
    assert_eq!(anexo.declared_type, "application/octet-stream");
    assert!(anexo.byte_size > 200_000, "o tamanho é o do cifrado");
    assert!(
        corpo.starts_with("cego1:") && !corpo.contains("foto"),
        "{corpo}"
    );

    assert!(
        ate_que(|| membro.messages().iter().any(|mensagem| {
            mensagem.body == "olha a foto"
                && mensagem.attachment.as_ref().is_some_and(|anexo| {
                    anexo.file_name == "foto-da-festa.png"
                        && anexo.declared_type == "image/png"
                        && anexo.byte_size == 200_000
                })
        }))
        .await,
        "o membro não viu o anexo com o nome real"
    );

    dono.disconnect();
    membro.disconnect();
}

/// **Quem tem a chave, no app nativo** (o fio 17): a ponte assina com a
/// `identity.key` o que sela, o servidor guarda, e as duas pontas veem a
/// mesma lista conferida: o dono criou a chave, o membro foi adicionado por
/// ele. Depois, o servidor muda um registro no banco, e o membro que volta
/// vê a entrada que não confere.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_app_nativo_registra_o_que_sela_e_ve_quando_o_servidor_muda_a_lista() {
    use seele_proto::quem_tem_a_chave::Situacao;

    let casa = tempfile::tempdir().unwrap();
    let (endereco, _daemon) = subir_cego(casa.path()).await;
    let dono = ponte(endereco, casa.path(), "dono", DONO).await;
    assert!(ate_que(|| dono.snapshot().cego.is_some_and(|cego| cego.tem_a_chave)).await);
    let membro = ponte(endereco, casa.path(), "membro", MEMBRO).await;

    let lista_de = |ponte: &Connection| ponte.snapshot().cego.and_then(|cego| cego.lista);
    let conferida_com_dois = |ponte: &Connection| {
        lista_de(ponte).is_some_and(|lista| {
            lista.pessoas.len() == 2
                && lista
                    .pessoas
                    .iter()
                    .all(|p| p.situacao == Situacao::Conferida && p.tem_a_atual)
        })
    };
    assert!(
        ate_que(|| conferida_com_dois(&dono) && conferida_com_dois(&membro)).await,
        "a lista não chegou conferida: dono {:#?}, membro {:#?}",
        lista_de(&dono),
        lista_de(&membro)
    );
    let do_dono = lista_de(&dono).unwrap();
    let do_membro = lista_de(&membro).unwrap();
    assert_eq!(
        do_dono.codigo, do_membro.codigo,
        "as duas pontas veem listas diferentes"
    );
    let criou = do_dono
        .pessoas
        .iter()
        .find(|p| p.criou_a_chave)
        .expect("quem criou");
    assert!(criou.nome.starts_with("dono"), "{criou:#?}");
    let adicionado = do_dono
        .pessoas
        .iter()
        .find(|p| !p.criou_a_chave)
        .expect("o membro");
    // O nome é o que o `Room` de quem selou conhecia: o apelido com a marca do
    // servidor (`membro#37BY`).
    assert!(adicionado.nome.starts_with("membro"), "{adicionado:#?}");
    assert!(
        adicionado
            .nome_de_quem_adicionou
            .as_deref()
            .is_some_and(|nome| nome.starts_with("dono")),
        "{adicionado:#?}"
    );

    // O servidor muda o nome no registro do membro: a assinatura quebra.
    membro.disconnect();
    let banco = rusqlite::Connection::open(casa.path().join("seele.db")).unwrap();
    let mudados = banco
        .execute(
            "UPDATE cego_registros SET nome_para = 'intrusa' WHERE nome_para LIKE 'membro%'",
            [],
        )
        .unwrap();
    assert_eq!(mudados, 1);
    drop(banco);
    let membro = ponte(endereco, casa.path(), "membro", MEMBRO).await;
    assert!(
        ate_que(|| lista_de(&membro).is_some_and(|lista| lista.alarmes > 0)).await,
        "o registro mudado passou: {:#?}",
        lista_de(&membro)
    );
    let lista = lista_de(&membro).unwrap();
    let mudada = lista
        .pessoas
        .iter()
        .find(|p| p.nome == "intrusa")
        .expect("a entrada mudada");
    assert!(mudada.situacao.alarme(), "{mudada:#?}");
    assert_ne!(
        lista.codigo, do_dono.codigo,
        "o código não mudou com a lista"
    );

    dono.disconnect();
    membro.disconnect();
}
