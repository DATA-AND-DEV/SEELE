//! **A entrega de um anexo sai no número que a sessão negociou** (medido na
//! reta final da 2.0, 03/12/2026).
//!
//! Um aplicativo 1.2 fala do 10 ao 13 e negocia o 13 com um servidor 2.0. O
//! servidor carimbava o quadro da entrega do anexo com o número **desta
//! build** (16), e o par recusava o fluxo inteiro: o `decode` dele aceita só
//! carimbos até o 13 (`UnsupportedVersion { found: 16, expected: 13 }`). A
//! página 1.2.0 contra o servidor de bancada da 2.0 entrava, conversava e
//! ouvia, e não baixava nenhum anexo nem imagem de conversa.
//!
//! O teste é o par cru do 13: entra, sobe um anexo, pede de volta e lê o
//! carimbo do primeiro quadro do fluxo da entrega.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::attachment::{AttachmentDelivery, AttachmentHeader};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{AttachmentId, ChannelId, ClientMessageId};
use seele_proto::stream::StreamType;
use seele_proto::version::Faixa;
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};

mod comum;

const PRAZO: Duration = Duration::from_secs(5);

/// A faixa de um aplicativo 1.2.0.
const DA_1_2: Faixa = Faixa {
    minima: 10,
    maxima: 13,
};

struct Par {
    conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    _recebe: seele_enlace::Recebe,
    carimbo: u8,
}

async fn servidor(banco: &Path) -> Result<(SocketAddr, Arc<Daemon>)> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::File(banco.to_path_buf()),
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

/// Entra com a faixa dada, como um cliente dela: o `Hello` no carimbo mínimo,
/// e daí em diante o carimbo que o servidor escolheu.
async fn entrar(endereco: SocketAddr, semente: u8, faixa: Faixa) -> Result<Par> {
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
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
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
        conexao,
        envio,
        _recebe: recebe,
        carimbo,
    })
}

/// Sobe quatro bytes no canal 1 e espera o anexo entrar no banco.
async fn anexar(par: &mut Par, banco: &Path) -> Result<AttachmentId> {
    let bytes = [1_u8, 2, 3, 4];
    let header = AttachmentHeader {
        channel: ChannelId(1),
        client_message_id: ClientMessageId(7),
        body: "olha isto".into(),
        replies_to: None,
        file_name: "retrato.png".into(),
        declared_type: "image/png".into(),
        declared_len: bytes.len() as u64,
        content_hash: seele_proto::attachment::hash(&bytes),
    };
    let quadro = seele_proto::control::encode_em(par.carimbo, &header)?;
    let mut fluxo = par.conexao.open_uni().await?;
    fluxo.write_all(&[StreamType::Attachment.byte()]).await?;
    fluxo
        .write_all(&u32::try_from(quadro.len())?.to_be_bytes())
        .await?;
    fluxo.write_all(&quadro).await?;
    fluxo.write_all(&bytes).await?;
    fluxo.finish()?;
    for _ in 0..50 {
        let achado: Option<i64> = rusqlite::Connection::open(banco)?
            .query_row("SELECT id FROM attachments LIMIT 1", [], |linha| {
                linha.get(0)
            })
            .ok();
        if let Some(id) = achado {
            return Ok(AttachmentId(u64::try_from(id)?));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    anyhow::bail!("o anexo não entrou no banco")
}

/// Pede o anexo e devolve o carimbo do quadro da entrega, e a entrega lida.
async fn baixar(par: &mut Par, anexo: AttachmentId) -> Result<(u8, AttachmentDelivery)> {
    frame::write_em(
        &mut par.envio,
        par.carimbo,
        &ClientMessage::FetchAttachment { attachment: anexo },
    )
    .await?;
    let mut fluxo = tokio::time::timeout(PRAZO, par.conexao.accept_uni()).await??;
    let mut tipo = [0_u8; 1];
    fluxo.read_exact(&mut tipo).await?;
    assert_eq!(tipo[0], StreamType::Attachment.byte(), "o fluxo é de anexo");
    let quadro = frame::ler_bruto(&mut fluxo)
        .await
        .map_err(|fim| anyhow::anyhow!("a entrega não chegou: {fim:?}"))?;
    let entrega = seele_proto::control::decode::<AttachmentDelivery>(&quadro)?;
    Ok((quadro[0], entrega))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_entrega_do_anexo_sai_no_numero_que_o_par_13_negociou() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let banco = pasta.path().join("seele.db");
    let (endereco, _daemon) = servidor(&banco).await?;
    let mut velho = entrar(endereco, 81, DA_1_2).await?;
    assert_eq!(velho.carimbo, 13, "o par da 1.2 negocia o 13");
    let anexo = anexar(&mut velho, &banco).await?;
    let (carimbo, entrega) = baixar(&mut velho, anexo).await?;
    assert_eq!(entrega.attachment, anexo);
    assert_eq!(
        carimbo, 13,
        "a entrega saiu carimbada com {carimbo}, e um aplicativo 1.2 só lê até o 13"
    );
    Ok(())
}

/// O controle: quem fala o número desta build continua recebendo nele.
#[tokio::test(flavor = "multi_thread")]
async fn a_entrega_do_anexo_sai_no_numero_desta_build_para_quem_o_fala() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let banco = pasta.path().join("seele.db");
    let (endereco, _daemon) = servidor(&banco).await?;
    let mut novo = entrar(endereco, 82, seele_proto::FAIXA).await?;
    assert_eq!(novo.carimbo, seele_proto::PROTOCOL_VERSION);
    let anexo = anexar(&mut novo, &banco).await?;
    let (carimbo, _) = baixar(&mut novo, anexo).await?;
    assert_eq!(carimbo, seele_proto::PROTOCOL_VERSION);
    Ok(())
}

/// **A resposta de uma imagem** (a foto e a capa do perfil, e as de MOD) sai
/// no mesmo número: o par 13 pede uma foto que não há, e a recusa já tem de
/// vir num carimbo que ele lê — a foto que existe vem pelo mesmo quadro.
#[tokio::test(flavor = "multi_thread")]
async fn a_resposta_de_imagem_sai_no_numero_que_o_par_13_negociou() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let banco = pasta.path().join("seele.db");
    let (endereco, _daemon) = servidor(&banco).await?;
    let velho = entrar(endereco, 83, DA_1_2).await?;
    let (mut envio, mut recebe) = velho.conexao.open_bi().await?;
    frame::write_em(
        &mut envio,
        velho.carimbo,
        &seele_proto::volume::PedidoDeImagem::LerDoPerfil {
            pessoa: seele_proto::ids::PersonId(1),
            lado: seele_proto::perfil::LadoDoPerfil::Foto,
            hash: [7; 32],
        },
    )
    .await?;
    let quadro = tokio::time::timeout(PRAZO, frame::ler_bruto(&mut recebe))
        .await?
        .map_err(|fim| anyhow::anyhow!("a resposta não chegou: {fim:?}"))?;
    let resposta = seele_proto::control::decode::<seele_proto::volume::RespostaDeImagem>(&quadro)?;
    assert!(
        resposta.erro.is_some(),
        "a foto pedida não existe: {resposta:?}"
    );
    assert_eq!(
        quadro[0], 13,
        "a resposta de imagem saiu carimbada com {}, e um aplicativo 1.2 só lê até o 13",
        quadro[0]
    );
    Ok(())
}
