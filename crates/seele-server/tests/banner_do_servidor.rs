//! **O banner do servidor** (protocolo 18, SEELE 2.0.2), pelo fio de verdade.
//!
//! O banner segue o caminho da capa do perfil: os bytes sobem e descem pelo
//! fluxo de imagem (`PedidoDeImagem::EnviarAoBanner` e `LerDoBanner`), moram
//! em `perfis/<sha256>`, e o controle só leva a referência
//! (`ServerMessage::ServerBannerChanged`). Aqui se cobra, com um par cru:
//!
//! - quem administra põe; todos os que negociaram o 18 ouvem, e leem os
//!   bytes pelo hash; um par 17 (a 2.0.1) não ouve nada;
//! - o banner sobrevive a reiniciar (a referência no banco, o arquivo na
//!   pasta, e a varredura de órfãos da subida não o leva), e chega logo depois
//!   do aperto de mão a quem negociou o 18;
//! - quem não administra é recusado, no envio e no verbo de tirar;
//! - tirar avisa a todos e apaga o arquivo;
//! - o servidor cego guarda e repassa do mesmo jeito: é aparência pública.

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
use seele_proto::control::{AlertReason, ClientMessage, ServerMessage};
use seele_proto::perfil::{ImagemDoPerfil, TipoDaImagem, TETO_DA_IMAGEM};
use seele_proto::volume::{PedidoDeImagem, RespostaDeImagem};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};
use tokio::sync::mpsc;

mod comum;

const PRAZO: Duration = Duration::from_secs(10);

/// A semente de quem hospeda (a proprietária declarada).
const DONA: u8 = 1;

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(
        &SigningKey::from_bytes(&[semente; 32])
            .verifying_key()
            .to_bytes(),
    )
}

/// O material E2EE de uma semente: o servidor cego só deixa entrar quem o
/// manda, e o servidor em claro o guarda sem pedir.
fn material(semente: u8) -> Vec<u8> {
    let chave = SigningKey::from_bytes(&[semente; 32]);
    let publica = seele_proto::cego::ChaveDeEnvelope::da_semente(&[semente; 32]).publica();
    let assinatura = chave.sign(&seele_proto::cego::o_que_se_assina(&publica));
    seele_proto::cego::material(&publica, &assinatura.to_bytes())
}

struct Casa {
    endereco: SocketAddr,
    daemon: Arc<Daemon>,
}

async fn subir(pasta: &Path, cego: bool) -> Result<Casa> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(impressao(DONA)),
        cego,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr()?.port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok(Casa { endereco, daemon })
}

fn arquivos(pasta: &Path) -> Vec<String> {
    let mut nomes: Vec<String> = std::fs::read_dir(pasta.join("perfis"))
        .map(|dir| {
            dir.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|nome| !nome.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    nomes.sort();
    nomes
}

struct Par {
    _ponta: seele_enlace::Ponta,
    conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    caixa: mpsc::UnboundedReceiver<ServerMessage>,
}

/// Um aperto de mão inteiro, com `maxima` como o maior número que o par fala.
async fn entrar(endereco: SocketAddr, semente: u8, maxima: u8) -> Result<Par> {
    let comum::Ligado {
        ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await?;
    let chave = SigningKey::from_bytes(&[semente; 32]);
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa: seele_proto::version::Faixa {
                minima: seele_proto::version::VERSAO_MINIMA,
                maxima,
            },
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: None,
            material_e2ee: Some(material(semente)),
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    loop {
        match tokio::time::timeout(PRAZO, frame::read::<ServerMessage>(&mut recebe)).await?? {
            ServerMessage::Challenge { nonce } => {
                frame::write(
                    &mut envio,
                    &ClientMessage::Response {
                        proof: chave
                            .sign(&comum::prova_amarrada(&conexao, &nonce))
                            .to_bytes()
                            .to_vec(),
                    },
                )
                .await?;
            }
            ServerMessage::Session { .. } => break,
            ServerMessage::Disconnecting { reason } => {
                anyhow::bail!("o servidor recusou a entrada: {reason:?}")
            }
            _ => {}
        }
    }
    let (dentro, caixa) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok(mensagem) = frame::read::<ServerMessage>(&mut recebe).await {
            if dentro.send(mensagem).is_err() {
                break;
            }
        }
    });
    Ok(Par {
        _ponta: ponta,
        conexao,
        envio,
        caixa,
    })
}

impl Par {
    async fn esperar<T>(
        &mut self,
        mut serve: impl FnMut(&ServerMessage) -> Option<T>,
    ) -> Option<T> {
        let fim = tokio::time::Instant::now() + PRAZO;
        loop {
            let resto = fim.checked_duration_since(tokio::time::Instant::now())?;
            let mensagem = tokio::time::timeout(resto, self.caixa.recv())
                .await
                .ok()??;
            if let Some(achado) = serve(&mensagem) {
                return Some(achado);
            }
        }
    }

    /// O próximo anúncio do banner.
    async fn anuncio(&mut self) -> Option<Option<ImagemDoPerfil>> {
        self.esperar(|m| match m {
            ServerMessage::ServerBannerChanged { banner } => Some(*banner),
            _ => None,
        })
        .await
    }

    /// Tudo o que chegar até o `Pong` de um `Ping` mandado agora.
    async fn tudo_ate_o_pong(&mut self) -> Result<Vec<ServerMessage>> {
        tokio::time::sleep(Duration::from_millis(300)).await;
        frame::write(&mut self.envio, &ClientMessage::Ping { timestamp: 77 }).await?;
        let mut vistas = Vec::new();
        loop {
            let mensagem = tokio::time::timeout(PRAZO, self.caixa.recv())
                .await?
                .ok_or_else(|| anyhow::anyhow!("fluxo fechado"))?;
            if matches!(mensagem, ServerMessage::Pong { timestamp: 77 }) {
                return Ok(vistas);
            }
            vistas.push(mensagem);
        }
    }

    async fn enviar_banner(&self, corpo: Vec<u8>) -> Result<RespostaDeImagem> {
        let (mut envia, mut recebe) = self.conexao.open_bi().await?;
        frame::write(
            &mut envia,
            &PedidoDeImagem::EnviarAoBanner {
                bytes: corpo.len() as u64,
            },
        )
        .await?;
        let escritora = tokio::spawn(async move {
            for bloco in corpo.chunks(65536) {
                if envia.write_all(bloco).await.is_err() {
                    return;
                }
            }
            let _ = envia.finish();
        });
        let resposta =
            tokio::time::timeout(PRAZO, frame::read::<RespostaDeImagem>(&mut recebe)).await??;
        escritora.abort();
        Ok(resposta)
    }

    async fn ler_banner(&self, hash: [u8; 32]) -> Result<std::result::Result<Vec<u8>, String>> {
        let (mut envia, mut recebe) = self.conexao.open_bi().await?;
        frame::write(&mut envia, &PedidoDeImagem::LerDoBanner { hash }).await?;
        envia.finish()?;
        let resposta: RespostaDeImagem = frame::read(&mut recebe).await?;
        if let Some(erro) = resposta.erro {
            return Ok(Err(erro));
        }
        let bytes = recebe.read_to_end(TETO_DA_IMAGEM).await?;
        anyhow::ensure!(bytes.len() as u64 == resposta.bytes, "resposta truncada");
        Ok(Ok(bytes))
    }
}

/// Um GIF de mentira (só a assinatura conta), bem maior que um quadro de
/// controle: é o que o caminho da capa existe para levar.
fn gif(tamanho: usize, marca: u8) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.resize(tamanho, marca);
    v
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    let mut soma = seele_proto::attachment::ContentDigest::new();
    soma.feed(bytes);
    soma.finish()
}

fn hex(hash: &[u8; 32]) -> String {
    seele_proto::attachment::hex(hash)
}

fn banners(vistas: &[ServerMessage]) -> usize {
    vistas
        .iter()
        .filter(|m| matches!(m, ServerMessage::ServerBannerChanged { .. }))
        .count()
}

/// O caminho inteiro, num servidor em claro ou cego.
async fn por_e_ler_e_sobreviver(cego: bool) -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let corpo = gif(300_000, 7);
    let esperado = ImagemDoPerfil {
        hash: sha(&corpo),
        tipo: TipoDaImagem::Gif,
        bytes: 300_000,
    };
    {
        let casa = subir(pasta.path(), cego).await?;
        let mut dona = entrar(casa.endereco, DONA, 18).await?;
        // Num servidor sem banner, ninguém ouve nada na chegada.
        assert_eq!(banners(&dona.tudo_ate_o_pong().await?), 0);

        // No cego, só a dona entra sem convite; no claro, mais dois.
        let mut outros = if cego {
            None
        } else {
            Some((
                entrar(casa.endereco, 2, 18).await?,
                entrar(casa.endereco, 3, 17).await?,
            ))
        };

        let resposta = dona.enviar_banner(corpo.clone()).await?;
        assert_eq!(resposta.erro, None, "o envio da dona foi recusado");
        assert_eq!(dona.anuncio().await, Some(Some(esperado)));
        assert_eq!(arquivos(pasta.path()), vec![hex(&esperado.hash)]);
        assert_eq!(dona.ler_banner(esperado.hash).await?, Ok(corpo.clone()));
        assert_eq!(
            dona.ler_banner([0; 32]).await?,
            Err("mudou".to_owned()),
            "um hash que não é o atual não lê bytes de outra imagem"
        );

        if let Some((visita, antiga)) = outros.as_mut() {
            assert_eq!(visita.anuncio().await, Some(Some(esperado)));
            assert_eq!(visita.ler_banner(esperado.hash).await?, Ok(corpo.clone()));
            // A 2.0.1 não conhece o banner e não ouve nada dele.
            assert_eq!(banners(&antiga.tudo_ate_o_pong().await?), 0);
        }
        casa.daemon.shutdown();
    }

    // O reinício: a referência no banco, o arquivo na pasta (a varredura de
    // órfãos da subida não o leva), e o anúncio logo depois do aperto de mão.
    let casa = subir(pasta.path(), cego).await?;
    let mut de_volta = entrar(casa.endereco, DONA, 18).await?;
    let chegada = de_volta.tudo_ate_o_pong().await?;
    assert!(
        chegada.contains(&ServerMessage::ServerBannerChanged {
            banner: Some(esperado)
        }),
        "quem negociou o 18 não recebeu o banner na chegada: {chegada:?}"
    );
    assert_eq!(arquivos(pasta.path()), vec![hex(&esperado.hash)]);
    assert_eq!(de_volta.ler_banner(esperado.hash).await?, Ok(corpo));
    if !cego {
        let mut antiga = entrar(casa.endereco, 3, 17).await?;
        assert_eq!(
            banners(&antiga.tudo_ate_o_pong().await?),
            0,
            "um par 17 recebeu o banner na chegada"
        );
    }
    casa.daemon.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn o_banner_vai_pelo_caminho_da_capa_chega_ao_18_e_sobrevive_a_reiniciar() -> Result<()> {
    por_e_ler_e_sobreviver(false).await
}

#[tokio::test(flavor = "multi_thread")]
async fn o_servidor_cego_guarda_e_repassa_o_banner() -> Result<()> {
    por_e_ler_e_sobreviver(true).await
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_nao_administra_e_recusado_e_tirar_avisa_e_apaga() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let casa = subir(pasta.path(), false).await?;
    let mut dona = entrar(casa.endereco, DONA, 18).await?;
    let mut visita = entrar(casa.endereco, 2, 18).await?;

    // O envio de quem não administra é recusado antes de qualquer byte.
    let resposta = visita.enviar_banner(gif(50_000, 1)).await?;
    assert_eq!(resposta.erro.as_deref(), Some("sem-permissao"));
    assert!(arquivos(pasta.path()).is_empty());

    let corpo = gif(80_000, 2);
    assert_eq!(dona.enviar_banner(corpo.clone()).await?.erro, None);
    let imagem = dona.anuncio().await.flatten().expect("o anúncio do banner");
    assert_eq!(visita.anuncio().await, Some(Some(imagem)));

    // Tirar sem permissão: recusado, e nada muda.
    frame::write(&mut visita.envio, &ClientMessage::RemoveServerBanner).await?;
    visita
        .esperar(|m| {
            matches!(
                m,
                ServerMessage::Alert {
                    reason: AlertReason::PermissionDenied,
                    ..
                }
            )
            .then_some(())
        })
        .await
        .expect("o servidor recusou calado");
    assert_eq!(arquivos(pasta.path()), vec![hex(&imagem.hash)]);

    // Trocar apaga o anterior; tirar avisa a todos e apaga o arquivo.
    let outro = gif(90_000, 3);
    assert_eq!(dona.enviar_banner(outro.clone()).await?.erro, None);
    assert_eq!(
        dona.anuncio().await.flatten().map(|i| i.hash),
        Some(sha(&outro))
    );
    assert_eq!(arquivos(pasta.path()), vec![hex(&sha(&outro))]);

    frame::write(&mut dona.envio, &ClientMessage::RemoveServerBanner).await?;
    assert_eq!(dona.anuncio().await, Some(None));
    assert_eq!(
        visita.anuncio().await.flatten().map(|i| i.hash),
        Some(sha(&outro))
    );
    assert_eq!(visita.anuncio().await, Some(None));
    assert!(
        arquivos(pasta.path()).is_empty(),
        "o arquivo ficou depois de tirar"
    );

    // Tirar sem banner não difunde nada.
    frame::write(&mut dona.envio, &ClientMessage::RemoveServerBanner).await?;
    assert_eq!(banners(&dona.tudo_ate_o_pong().await?), 0);
    casa.daemon.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn o_banner_e_a_foto_de_alguem_dividem_o_arquivo_sem_um_apagar_o_outro() -> Result<()> {
    // O endereço é o conteúdo: a mesma imagem como banner e como foto é um
    // arquivo só, e trocar a foto não pode levar o banner junto.
    let pasta = tempfile::tempdir()?;
    let casa = subir(pasta.path(), false).await?;
    let mut dona = entrar(casa.endereco, DONA, 18).await?;
    let corpo = gif(40_000, 9);
    assert_eq!(dona.enviar_banner(corpo.clone()).await?.erro, None);
    let imagem = dona.anuncio().await.flatten().expect("o anúncio");

    let enviar_ao_perfil = |bytes: Vec<u8>| {
        let conexao = dona.conexao.clone();
        async move {
            let (mut envia, mut recebe) = conexao.open_bi().await?;
            frame::write(
                &mut envia,
                &PedidoDeImagem::EnviarAoPerfil {
                    lado: seele_proto::perfil::LadoDoPerfil::Foto,
                    bytes: bytes.len() as u64,
                },
            )
            .await?;
            envia.write_all(&bytes).await?;
            envia.finish()?;
            anyhow::Ok(frame::read::<RespostaDeImagem>(&mut recebe).await?)
        }
    };
    assert_eq!(enviar_ao_perfil(corpo.clone()).await?.erro, None);
    assert_eq!(enviar_ao_perfil(gif(41_000, 8)).await?.erro, None);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        arquivos(pasta.path()).contains(&hex(&imagem.hash)),
        "trocar a foto apagou o arquivo do banner"
    );
    assert_eq!(dona.ler_banner(imagem.hash).await?, Ok(corpo));
    casa.daemon.shutdown();
    Ok(())
}
