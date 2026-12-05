//! **Um lugar na chamada, para quem fala o 19** (protocolo 20, frente «um
//! lugar na chamada»).
//!
//! A mesma conta em dois aparelhos: o servidor deixa a voz em um só, e
//! entrar por um tira o outro da chamada. Quem negociou o 20 fica sabendo por
//! `ChamadaNoutroAparelho`; quem negociou o 19 não conhece essa mensagem, e
//! um quadro dela derrubaria o `decode` dele. Para ele, o servidor manda o
//! aviso do operador de sempre (`Alert` com `OperatorNotice`), que todo
//! cliente desde o 1.0 desenha com o texto que vem nele.
//!
//! O teste é o par cru: dois aparelhos com a mesma chave, um no 19 e outro no
//! 20, e os quadros lidos em bruto, com o carimbo de cada um.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::control::{AlertReason, ClientMessage, ServerMessage};
use seele_proto::ids::VoiceRoomId;
use seele_proto::version::Faixa;
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};

mod comum;

const SALA: VoiceRoomId = VoiceRoomId(1);

/// Um aplicativo 2.0.5: fala até o 19.
const DO_19: Faixa = Faixa {
    minima: 10,
    maxima: 19,
};

/// Um aplicativo com o um lugar na chamada.
const DO_20: Faixa = Faixa {
    minima: 10,
    maxima: 20,
};

struct Par {
    envio: seele_enlace::Envio,
    recebe: seele_enlace::Recebe,
    carimbo: u8,
    _conexao: seele_enlace::Conexao,
}

async fn servidor() -> Result<(SocketAddr, Arc<Daemon>)> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::Memory,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = daemon.local_addr()?;
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok((endereco, daemon))
}

async fn entrar(endereco: SocketAddr, semente: u8, faixa: Faixa, client: &str) -> Result<Par> {
    let comum::Ligado {
        ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await?;
    std::mem::forget(ponta);
    let chave = SigningKey::from_bytes(&[semente; 32]);
    frame::write_em(
        &mut envio,
        faixa.minima,
        &ClientMessage::Hello {
            faixa,
            client: client.into(),
            nickname: "eu".into(),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: None,
            material_e2ee: None,
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    let desafio = frame::ler_bruto(&mut recebe)
        .await
        .map_err(|fim| anyhow::anyhow!("o desafio não chegou: {fim:?}"))?;
    let carimbo = desafio[0];
    let ServerMessage::Challenge { nonce } = seele_proto::control::decode(&desafio)? else {
        anyhow::bail!("o servidor não mandou Challenge");
    };
    frame::write_em(
        &mut envio,
        carimbo,
        &ClientMessage::Response {
            proof: chave
                .sign(&comum::prova_amarrada(&conexao, &nonce))
                .to_bytes()
                .to_vec(),
        },
    )
    .await?;
    loop {
        if let ServerMessage::Session { .. } = frame::read::<ServerMessage>(&mut recebe).await? {
            break;
        }
    }
    Ok(Par {
        envio,
        recebe,
        carimbo,
        _conexao: conexao,
    })
}

async fn sentar(par: &mut Par) -> Result<()> {
    frame::write_em(
        &mut par.envio,
        par.carimbo,
        &ClientMessage::EnterVoiceRoom {
            voice_room: SALA,
            password: None,
        },
    )
    .await
}

/// Lê em bruto o que chegar por `por`: o carimbo e a mensagem de cada quadro.
async fn ler_por(par: &mut Par, por: Duration) -> Vec<(u8, ServerMessage)> {
    let mut lidas = Vec::new();
    let fim = tokio::time::Instant::now() + por;
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        if falta.is_zero() {
            return lidas;
        }
        match tokio::time::timeout(falta, frame::ler_bruto(&mut par.recebe)).await {
            Ok(Ok(bruto)) => {
                let mensagem = seele_proto::control::decode::<ServerMessage>(&bruto)
                    .expect("um quadro que o par entende");
                lidas.push((bruto[0], mensagem));
            }
            Ok(Err(fim)) => panic!("a conexão acabou: {fim:?}"),
            Err(_) => return lidas,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn o_19_tirado_da_chamada_le_o_aviso_do_operador_e_nenhum_quadro_do_20() -> Result<()> {
    let (endereco, daemon) = servidor().await?;
    let mut velho = entrar(endereco, 41, DO_19, "2.0.5").await?;
    assert_eq!(velho.carimbo, 19);
    sentar(&mut velho).await?;
    ler_por(&mut velho, Duration::from_millis(400)).await;

    // O mesmo dono, pelo navegador que fala o 20: chega sabendo da chamada.
    // O app 2.0.5 se apresenta só com a versão (`quem_sou_eu` do núcleo de
    // então), e o servidor o chama de «app», sem o sistema.
    let mut novo = entrar(endereco, 41, DO_20, "navegador/2.0.6").await?;
    assert_eq!(novo.carimbo, 20);
    let chegada = ler_por(&mut novo, Duration::from_millis(400)).await;
    assert!(
        chegada.iter().any(|(_, m)| matches!(
            m,
            ServerMessage::ChamadaNoutroAparelho {
                voice_room: Some(SALA),
                tirou_esta: false,
                aparelho,
            } if aparelho == "app"
        )),
        "quem chega pelo 20 não ficou sabendo da chamada no app: {chegada:?}"
    );

    // E entra por ele: o velho sai da chamada.
    sentar(&mut novo).await?;
    let vistas = ler_por(&mut velho, Duration::from_millis(700)).await;
    assert!(
        vistas.iter().all(|(carimbo, _)| *carimbo <= 19),
        "o 19 recebeu quadro carimbado acima do que negociou: {vistas:?}"
    );
    let aviso = vistas.iter().find_map(|(_, m)| match m {
        ServerMessage::Alert {
            reason: AlertReason::OperatorNotice,
            operator_text: Some(texto),
            ..
        } => Some(texto.clone()),
        _ => None,
    });
    let aviso = aviso.unwrap_or_else(|| panic!("o 19 tirado não foi avisado: {vistas:?}"));
    assert!(
        aviso.contains("outro aparelho (navegador)"),
        "o aviso não diz por onde a conta entrou: {aviso}"
    );

    // No servidor, a conta está sentada uma vez, pelo aparelho novo.
    let ocupacao = daemon.server().occupancy.lock().await;
    assert_eq!(ocupacao.quantos(SALA), 1);
    Ok(())
}
