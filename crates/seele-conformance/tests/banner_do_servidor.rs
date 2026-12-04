//! **O banner do servidor, da conexão de verdade** (protocolo 18, SEELE 2.0.2).
//!
//! O servidor já tem prova própria (`seele-server/tests/banner_do_servidor.rs`,
//! com um par cru). O que este arquivo prova é o trecho do lado de cá: a
//! `Connection` do desktop sobe o banner pelo fluxo de imagem, o anúncio dobra
//! no retrato (`Snapshot::banner_do_servidor`), os bytes descem pelo hash e
//! ficam no cache, e quem conecta depois recebe a referência no aperto de mão.
//! Quem não administra ouve `SemPermissao`, e nada muda.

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

/// Um GIF de mentira (só a assinatura conta) do tamanho de uma faixa de
/// verdade, muito maior que um quadro de controle.
fn gif(tamanho: usize) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.resize(tamanho, 0x42);
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dona_sobe_o_banner_e_quem_chega_depois_o_ve() -> Result<()> {
    let _vaga = vaga::minha();
    let pasta = tempfile::tempdir()?;
    let casa_da_dona = pasta.path().join("dona").to_string_lossy().into_owned();
    let casa_da_visita = pasta.path().join("visita").to_string_lossy().into_owned();
    std::fs::create_dir_all(&casa_da_dona)?;
    std::fs::create_dir_all(&casa_da_visita)?;
    let dona = seele_ffi::impressao_desta_maquina(&casa_da_dona)
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
    let (endereco, servidor) = server(pasta.path(), dona).await?;

    let conexao = conectar(endereco, casa_da_dona, "dona").await?;
    assert!(
        esperar_o_retrato(&conexao, |_| conexao.fala_o_banner()).await,
        "um servidor 2.0.2 não negociou o 18"
    );
    assert_eq!(conexao.snapshot().banner_do_servidor, None);

    let corpo = gif(250_000);
    let hash = seele_ffi::perfis::hash_da_imagem(&corpo);
    conexao
        .enviar_banner_do_servidor(corpo.clone())
        .await
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
    let hex = seele_proto::attachment::hex(&hash);
    assert!(
        esperar_o_retrato(&conexao, |retrato| {
            retrato
                .banner_do_servidor
                .as_ref()
                .is_some_and(|banner| banner.hash == hex)
        })
        .await,
        "o anúncio do banner não chegou ao retrato"
    );
    assert_eq!(
        conexao
            .banner_do_servidor(hash)
            .await
            .map_err(|erro| anyhow::anyhow!("{erro:?}"))?
            .as_slice(),
        corpo.as_slice()
    );

    // Quem chega depois recebe a referência no aperto de mão, e não pode
    // trocar.
    let visita = conectar(endereco, casa_da_visita, "visita").await?;
    assert!(
        esperar_o_retrato(&visita, |retrato| {
            retrato
                .banner_do_servidor
                .as_ref()
                .is_some_and(|banner| banner.hash == hex)
        })
        .await,
        "quem chegou depois não recebeu o banner"
    );
    assert_eq!(
        visita.banner_do_servidor(hash).await.map(|b| b.len()),
        Ok(corpo.len())
    );
    assert_eq!(
        visita.enviar_banner_do_servidor(gif(10_000)).await,
        Err(ErroDoPerfil::SemPermissao)
    );

    // Tirar chega aos dois.
    conexao
        .tirar_banner_do_servidor()
        .map_err(|erro| anyhow::anyhow!("{erro:?}"))?;
    assert!(esperar_o_retrato(&visita, |r| r.banner_do_servidor.is_none()).await);
    assert!(esperar_o_retrato(&conexao, |r| r.banner_do_servidor.is_none()).await);

    servidor.shutdown();
    Ok(())
}
