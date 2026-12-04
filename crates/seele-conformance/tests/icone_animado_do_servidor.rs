//! **O ícone animado do servidor, da conexão de verdade** (protocolo 18, SEELE
//! 2.0.2; pedido do dono de 04/12, «GIF se mexe em todo lugar»).
//!
//! O servidor já tem prova própria
//! (`seele-server/tests/icone_animado_do_servidor.rs`, com um par cru). O que
//! este arquivo prova é o trecho do lado de cá: a `Connection` do desktop sobe a
//! versão animada pelo fluxo de imagem com o SHA-256 do PNG que ela anima, o
//! anúncio dobra no retrato (`Snapshot::icone_animado_do_servidor`) quando o PNG
//! guardado é esse, os bytes descem pelo hash, e quem conecta depois recebe a
//! referência no aperto de mão. Quem não administra ouve `SemPermissao`; outro
//! PNG cala a animação nos dois, e tirar o ícone também.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use seele_ffi::perfis::ErroDoPerfil;
use seele_ffi::{ConnectConfig, Connection, ConnectionError};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

async fn server(pasta: &std::path::Path, dona: String) -> Result<(SocketAddr, Arc<Daemon>)> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(dona),
        ..ServerConfig::default()
    };
    let servidor = Arc::new(Daemon::bind(config).await?);
    let endereco = servidor.local_addr()?;
    let aceitando = Arc::clone(&servidor);
    tokio::spawn(async move {
        let _ = aceitando.run().await;
    });
    Ok((endereco, servidor))
}

async fn conectar(endereco: SocketAddr, casa: String, apelido: &str) -> Result<Arc<Connection>> {
    let apelido = apelido.to_owned();
    let conexao = tokio::task::spawn_blocking(move || {
        Connection::connect(ConnectConfig {
            server: endereco.to_string(),
            alternate_servers: Vec::new(),
            nickname: apelido,
            home: casa,
            join_secret: None,
            expected_fingerprint: None,
            codigo_esperado: None,
            bilhete: None,
            audio: false,
            capture_device: None,
            playback_device: None,
            relays: None,
        })
        .map(|(connection, _confianca)| connection)
    })
    .await?
    .map_err(|erro: ConnectionError| anyhow::anyhow!("{erro:?}"))?;
    Ok(conexao)
}

/// Espera o retrato dizer o que `serve` quer, ou desiste.
async fn esperar_o_retrato(
    conexao: &Connection,
    mut serve: impl FnMut(&seele_ffi::Snapshot) -> bool,
) -> bool {
    for _ in 0..100 {
        if serve(&conexao.snapshot()) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// O menor PNG válido que dá para escrever à mão, no lado pedido.
///
/// À mão e não com um crate de imagem: o que este teste precisa é de bytes que
/// `check_server_icon` aceite, e trazer um decodificador para produzir oito
/// dezenas de bytes seria pagar caro por uma constante.
fn image_de_teste(lado: u32) -> Vec<u8> {
    let mut png = Vec::new();
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&lado.to_be_bytes());
    ihdr.extend_from_slice(&lado.to_be_bytes());
    // 8 bits, cor 6 (RGBA), sem compressão exótica, sem entrelaçamento.
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    png.extend_from_slice(&u32::try_from(ihdr.len() - 4).unwrap_or(0).to_be_bytes());
    png.extend_from_slice(&ihdr);
    png.extend_from_slice(&crc(&ihdr).to_be_bytes());
    // Um IEND vazio fecha o arquivo. Nada aqui decodifica a imagem — o que se
    // confere é o cabeçalho, e é ele que este teste precisa ter honesto.
    png.extend_from_slice(&0_u32.to_be_bytes());
    png.extend_from_slice(b"IEND");
    png.extend_from_slice(&crc(b"IEND").to_be_bytes());
    png
}

fn crc(dados: &[u8]) -> u32 {
    let mut valor = 0xFFFF_FFFF_u32;
    for byte in dados {
        valor ^= u32::from(*byte);
        for _ in 0..8 {
            valor = if valor & 1 == 1 {
                (valor >> 1) ^ 0xEDB8_8320
            } else {
                valor >> 1
            };
        }
    }
    valor ^ 0xFFFF_FFFF
}

/// Um GIF de mentira (só a assinatura conta), maior que o teto do ícone PNG.
fn gif(tamanho: usize) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.resize(tamanho, 0x1C);
    v
}

fn erro(e: impl std::fmt::Debug) -> anyhow::Error {
    anyhow::anyhow!("{e:?}")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dona_anima_o_icone_e_quem_chega_depois_o_ve() -> Result<()> {
    let _vaga = vaga::minha();
    let pasta = tempfile::tempdir()?;
    let casa_da_dona = pasta.path().join("dona").to_string_lossy().into_owned();
    let casa_da_visita = pasta.path().join("visita").to_string_lossy().into_owned();
    std::fs::create_dir_all(&casa_da_dona)?;
    std::fs::create_dir_all(&casa_da_visita)?;
    let dona = seele_ffi::impressao_desta_maquina(&casa_da_dona).map_err(erro)?;
    let (endereco, servidor) = server(pasta.path(), dona).await?;

    let conexao = conectar(endereco, casa_da_dona, "dona").await?;
    assert!(
        esperar_o_retrato(&conexao, |_| conexao.fala_o_banner()).await,
        "um servidor 2.0.2 não negociou o 18"
    );
    assert_eq!(conexao.snapshot().icone_animado_do_servidor, None);

    // A animação sobe **antes** do PNG que ela anima: guardada, e calada até
    // as duas metades se encontrarem.
    let png = image_de_teste(64);
    let corpo = gif(60_000);
    let hash = seele_ffi::perfis::hash_da_imagem(&corpo);
    let hex = seele_proto::attachment::hex(&hash);
    conexao
        .enviar_icone_animado_do_servidor(corpo.clone(), seele_ffi::perfis::hash_da_imagem(&png))
        .await
        .map_err(erro)?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        conexao.snapshot().icone_animado_do_servidor,
        None,
        "a animação foi anunciada sem o PNG que ela anima"
    );
    conexao.set_server_icon(Some(png)).map_err(erro)?;
    let animado = |retrato: &seele_ffi::Snapshot| {
        retrato
            .icone_animado_do_servidor
            .as_ref()
            .is_some_and(|icone| icone.hash == hex)
    };
    assert!(
        esperar_o_retrato(&conexao, animado).await,
        "o anúncio do ícone animado não chegou ao retrato"
    );
    assert_eq!(
        conexao
            .icone_animado_do_servidor(hash)
            .await
            .map_err(erro)?
            .as_slice(),
        corpo.as_slice()
    );

    // Quem chega depois recebe a referência no aperto de mão, e não pode
    // trocar.
    let visita = conectar(endereco, casa_da_visita, "visita").await?;
    assert!(
        esperar_o_retrato(&visita, animado).await,
        "quem chegou depois não recebeu o ícone animado"
    );
    assert_eq!(
        visita
            .icone_animado_do_servidor(hash)
            .await
            .map(|b| b.len()),
        Ok(corpo.len())
    );
    assert_eq!(
        visita
            .enviar_icone_animado_do_servidor(gif(10_000), [0; 32])
            .await,
        Err(ErroDoPerfil::SemPermissao)
    );

    // Outro PNG (o de um app 17, que não sabe da animação) a cala nos dois.
    conexao
        .set_server_icon(Some(image_de_teste(32)))
        .map_err(erro)?;
    assert!(esperar_o_retrato(&visita, |r| r.icone_animado_do_servidor.is_none()).await);
    assert!(esperar_o_retrato(&conexao, |r| r.icone_animado_do_servidor.is_none()).await);

    // De novo, agora na ordem de sempre do app (o PNG e logo a animação), e
    // tirar o ícone a apaga.
    let png = image_de_teste(48);
    conexao.set_server_icon(Some(png.clone())).map_err(erro)?;
    conexao
        .enviar_icone_animado_do_servidor(corpo.clone(), seele_ffi::perfis::hash_da_imagem(&png))
        .await
        .map_err(erro)?;
    assert!(esperar_o_retrato(&visita, animado).await);
    conexao.set_server_icon(None).map_err(erro)?;
    assert!(esperar_o_retrato(&visita, |r| r.icone_animado_do_servidor.is_none()).await);
    assert!(esperar_o_retrato(&conexao, |r| r.icone_animado_do_servidor.is_none()).await);

    servidor.shutdown();
    Ok(())
}
