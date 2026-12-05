//! **Medida, e não exigência**: o que o `seeled` faz hoje com a mesma chave em
//! dois aparelhos ao mesmo tempo. Não reprova; escreve o que viu, para o
//! relatório da frente «um lugar na chamada». As exigências estão em
//! `mesma_conta_em_dois_aparelhos.rs`.

#![allow(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "num teste de medida, o pânico e a impressão são o relatório"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::SigningKey;
use seele_core::enlace::{Aviso, Destino, Enlace};
use seele_core::{MemoryPinStore, PinStore, Room};
use seele_proto::ids::ClientMessageId;
use seele_proto::ids::{ChannelId, Ssrc, VoiceRoomId};
use seele_proto::MediaHeader;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const SALA: VoiceRoomId = VoiceRoomId(1);

async fn servidor() -> Result<(SocketAddr, Arc<Daemon>)> {
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            ..ServerConfig::default()
        })
        .await?,
    );
    let endereco = daemon.local_addr()?;
    let servindo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = servindo.run().await;
    });
    Ok((endereco, daemon))
}

async fn conectar(endereco: SocketAddr, semente: u8, apelido: &str) -> Result<Enlace> {
    Ok(Enlace::conectar(
        Destino {
            servidor: endereco,
            nome_tls: "localhost".into(),
            chave_do_pin: endereco.to_string(),
            apelido: apelido.to_owned(),
            segredo: None,
            esperada: None,
            o_pino_prova_o_servidor: true,
            aceito: None,
        },
        SigningKey::from_bytes(&[semente; 32]),
        Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
    )
    .await?)
}

fn sala_local(enlace: &Enlace, apelido: &str) -> Room {
    let mut room = Room::new();
    room.adopt(enlace.sessao(), apelido);
    room
}

/// Aplica o que chegar por `por` e devolve o nome de cada mensagem.
async fn absorver(enlace: &mut Enlace, room: &mut Room, por: Duration) -> Vec<String> {
    let mut vistas = Vec::new();
    let fim = tokio::time::Instant::now() + por;
    while tokio::time::Instant::now() < fim {
        match tokio::time::timeout(Duration::from_millis(50), enlace.proximo()).await {
            Ok(Aviso::Mensagem(mensagem)) => {
                let nome = format!("{:?}", *mensagem);
                let curto: String = nome.chars().take(90).collect();
                vistas.push(curto);
                room.apply(&mensagem);
            }
            Ok(outro) => vistas.push(format!("<aviso {outro:?}>").chars().take(90).collect()),
            Err(_) => {}
        }
    }
    vistas
}

fn datagrama(ssrc: Ssrc, seq: u16) -> Vec<u8> {
    let header = MediaHeader {
        ssrc: ssrc.get(),
        seq,
        timestamp: u32::from(seq) * 960,
    };
    let mut bytes = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
    let tamanho = header
        .encode_datagram(b"mesma conta", &mut bytes)
        .expect("um datagrama bem-formado");
    bytes.truncate(tamanho);
    bytes
}

async fn ouve(de: &Enlace, para: &Enlace, primeiro_seq: u16) -> bool {
    let canal = para.media();
    let vozes: Vec<Vec<u8>> = (0..3)
        .map(|i| datagrama(de.sessao().ssrc, primeiro_seq + i))
        .collect();
    for voz in &vozes {
        let _ = de.media().send(voz.clone());
    }
    let fim = tokio::time::Instant::now() + Duration::from_millis(1500);
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        if falta.is_zero() {
            return false;
        }
        match tokio::time::timeout(falta, canal.next()).await {
            Ok(Ok(bytes)) if vozes.contains(&bytes) => return true,
            Ok(Ok(_)) => {}
            _ => return false,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn medida_de_hoje() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, daemon) = servidor().await?;
    // A e B são a mesma chave (semente 41), em dois «aparelhos»; Q é outra.
    let mut a = conectar(endereco, 41, "eu").await?;
    let mut q = conectar(endereco, 42, "q").await?;
    let mut sala_a = sala_local(&a, "eu");
    let mut sala_q = sala_local(&q, "q");
    absorver(&mut a, &mut sala_a, Duration::from_millis(300)).await;
    absorver(&mut q, &mut sala_q, Duration::from_millis(300)).await;

    let mut b = conectar(endereco, 41, "eu").await?;
    let mut sala_b = sala_local(&b, "eu");
    let vistas_q = absorver(&mut q, &mut sala_q, Duration::from_millis(500)).await;
    let vistas_a = absorver(&mut a, &mut sala_a, Duration::from_millis(500)).await;
    absorver(&mut b, &mut sala_b, Duration::from_millis(300)).await;
    eprintln!("== 1. B (mesma chave de A) conecta");
    eprintln!(
        "   pessoa de A = {:?}, de B = {:?}; sessão A = {:?}, B = {:?}",
        a.sessao().person,
        b.sessao().person,
        a.sessao().id,
        b.sessao().id
    );
    eprintln!("   A continua de pé? estado = {:?}", a.estado());
    eprintln!("   Q viu: {vistas_q:?}");
    eprintln!("   A viu: {vistas_a:?}");
    eprintln!(
        "   presentes para Q: {:?} (todos: {})",
        sala_q.presentes,
        daemon.server().presentes.lock().await.todos().len()
    );

    // Texto: os dois aparelhos recebem?
    q.dizer(ChannelId(1), "oi".into(), None, ClientMessageId(1))
        .await?;
    let texto_a = absorver(&mut a, &mut sala_a, Duration::from_millis(500)).await;
    let texto_b = absorver(&mut b, &mut sala_b, Duration::from_millis(500)).await;
    let chegou = |vistas: &[String]| vistas.iter().any(|v| v.starts_with("MessageReceived"));
    eprintln!(
        "== 2. Q escreve: chegou a A? {} — a B? {}",
        chegou(&texto_a),
        chegou(&texto_b)
    );

    // Voz: A entra com Q.
    a.entrar_na_voice_room(SALA, None).await?;
    sala_a.enter_voice_room(SALA);
    q.entrar_na_voice_room(SALA, None).await?;
    sala_q.enter_voice_room(SALA);
    tokio::time::sleep(Duration::from_millis(400)).await;
    absorver(&mut a, &mut sala_a, Duration::from_millis(300)).await;
    absorver(&mut q, &mut sala_q, Duration::from_millis(300)).await;
    let vistas_b = absorver(&mut b, &mut sala_b, Duration::from_millis(300)).await;
    eprintln!(
        "== 3. A e Q na voz: A→Q {} Q→A {}; sentados = {}",
        ouve(&a, &q, 100).await,
        ouve(&q, &a, 200).await,
        daemon.server().occupancy.lock().await.quantos(SALA)
    );
    eprintln!("   B (fora da voz) viu: {vistas_b:?}");
    eprintln!("   B se vê sentado na sala? {:?}", sala_b.seats.get(&SALA));

    // B entra na mesma sala, com A ainda nela.
    b.entrar_na_voice_room(SALA, None).await?;
    sala_b.enter_voice_room(SALA);
    tokio::time::sleep(Duration::from_millis(400)).await;
    let vistas_a = absorver(&mut a, &mut sala_a, Duration::from_millis(500)).await;
    let vistas_q = absorver(&mut q, &mut sala_q, Duration::from_millis(500)).await;
    absorver(&mut b, &mut sala_b, Duration::from_millis(300)).await;
    eprintln!("== 4. B entra na voz com A ainda nela");
    eprintln!(
        "   sentados = {} (Q + a conta?)",
        daemon.server().occupancy.lock().await.quantos(SALA)
    );
    eprintln!(
        "   Q→B {}  B→Q {}  Q→A {}  A→Q {}",
        ouve(&q, &b, 300).await,
        ouve(&b, &q, 400).await,
        ouve(&q, &a, 500).await,
        ouve(&a, &q, 600).await
    );
    eprintln!("   A viu (foi avisado?): {vistas_a:?}");
    eprintln!(
        "   A ainda se acha na sala? {:?}",
        sala_a.current_voice_room
    );
    eprintln!("   Q viu: {vistas_q:?}");
    eprintln!("   assentos para Q: {:?}", sala_q.seats.get(&SALA));
    eprintln!(
        "   contadores da sala: {:?}",
        daemon.voice_rooms().contadores(SALA).await
    );

    // B fecha o app; A continua.
    b.sair().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let vistas_q = absorver(&mut q, &mut sala_q, Duration::from_millis(500)).await;
    eprintln!("== 5. B fecha (A continua conectado: {:?})", a.estado());
    eprintln!("   Q viu: {vistas_q:?}");
    eprintln!(
        "   presentes para Q: {:?}; no servidor: {}",
        sala_q.presentes,
        daemon.server().presentes.lock().await.todos().len()
    );
    eprintln!("   assentos para Q: {:?}", sala_q.seats.get(&SALA));
    Ok(())
}
