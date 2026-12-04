//! **O ícone animado do servidor** (protocolo 18, SEELE 2.0.2), pelo fio de
//! verdade.
//!
//! O ícone de sempre é um PNG de até 8 KiB no controle (`SetServerIcon`). A
//! versão animada dele (um GIF que se mexe) segue o caminho do banner: os
//! bytes pelo fluxo de imagem (`PedidoDeImagem::EnviarAoIcone`, com o SHA-256
//! do PNG que ela anima, e `LerDoIcone`), e o controle só leva a referência
//! (`ServerMessage::ServerIconImageChanged`). Aqui se cobra, com um par cru:
//!
//! - o envio que chega antes do PNG dele fica guardado e só passa a valer (e
//!   a ser anunciado) quando o PNG chega;
//! - todos os que negociaram o 18 ouvem e leem pelo hash; um par 17 não ouve;
//! - outro PNG (um app 17) cala a versão animada; tirar o ícone a apaga;
//! - quem não administra é recusado;
//! - sobrevive a reiniciar, e o servidor cego guarda e repassa igual.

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
use seele_proto::control::{ClientMessage, ServerMessage};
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

    /// O próximo anúncio do ícone animado.
    async fn anuncio(&mut self) -> Option<Option<ImagemDoPerfil>> {
        self.esperar(|m| match m {
            ServerMessage::ServerIconImageChanged { icone } => Some(*icone),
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

    async fn por_png(&mut self, png: Option<Vec<u8>>) -> Result<()> {
        frame::write(&mut self.envio, &ClientMessage::SetServerIcon { icon: png }).await?;
        Ok(())
    }

    async fn enviar_icone(&self, png: [u8; 32], corpo: Vec<u8>) -> Result<RespostaDeImagem> {
        let (mut envia, mut recebe) = self.conexao.open_bi().await?;
        frame::write(
            &mut envia,
            &PedidoDeImagem::EnviarAoIcone {
                png,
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

    async fn ler_icone(&self, hash: [u8; 32]) -> Result<std::result::Result<Vec<u8>, String>> {
        let (mut envia, mut recebe) = self.conexao.open_bi().await?;
        frame::write(&mut envia, &PedidoDeImagem::LerDoIcone { hash }).await?;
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

fn gif(tamanho: usize, marca: u8) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.resize(tamanho, marca);
    v
}

/// Um PNG de verdade o bastante para a conferência do protocolo; `marca`
/// muda os bytes (e o hash) sem mudar o lado.
fn png(marca: u8) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(&13_u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&64_u32.to_be_bytes());
    bytes.extend_from_slice(&64_u32.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, marca]);
    bytes
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    let mut soma = seele_proto::attachment::ContentDigest::new();
    soma.feed(bytes);
    soma.finish()
}

fn hex(hash: &[u8; 32]) -> String {
    seele_proto::attachment::hex(hash)
}

fn anuncios(vistas: &[ServerMessage]) -> usize {
    vistas
        .iter()
        .filter(|m| matches!(m, ServerMessage::ServerIconImageChanged { .. }))
        .count()
}

async fn o_caminho_inteiro(cego: bool) -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let corpo = gif(220_000, 7);
    let um = png(1);
    let esperado = ImagemDoPerfil {
        hash: sha(&corpo),
        tipo: TipoDaImagem::Gif,
        bytes: 220_000,
    };
    {
        let casa = subir(pasta.path(), cego).await?;
        let mut dona = entrar(casa.endereco, DONA, 18).await?;
        assert_eq!(anuncios(&dona.tudo_ate_o_pong().await?), 0);
        let mut outros = if cego {
            None
        } else {
            Some((
                entrar(casa.endereco, 2, 18).await?,
                entrar(casa.endereco, 3, 17).await?,
            ))
        };

        // O fluxo antes do controle: guardado, calado, e ninguém lê.
        let resposta = dona.enviar_icone(sha(&um), corpo.clone()).await?;
        assert_eq!(resposta.erro, None, "o envio da dona foi recusado");
        assert_eq!(anuncios(&dona.tudo_ate_o_pong().await?), 0);
        assert_eq!(arquivos(pasta.path()), vec![hex(&esperado.hash)]);
        assert_eq!(
            dona.ler_icone(esperado.hash).await?,
            Err("mudou".to_owned())
        );

        // O PNG chega: a versão animada passa a valer e é anunciada.
        dona.por_png(Some(um.clone())).await?;
        assert_eq!(dona.anuncio().await, Some(Some(esperado)));
        assert_eq!(dona.ler_icone(esperado.hash).await?, Ok(corpo.clone()));
        if let Some((visita, antiga)) = outros.as_mut() {
            assert_eq!(visita.anuncio().await, Some(Some(esperado)));
            assert_eq!(visita.ler_icone(esperado.hash).await?, Ok(corpo.clone()));
            assert_eq!(anuncios(&antiga.tudo_ate_o_pong().await?), 0);
        }
        casa.daemon.shutdown();
    }

    // O reinício: anunciado logo depois do aperto de mão, a quem fala o 18.
    let casa = subir(pasta.path(), cego).await?;
    let mut de_volta = entrar(casa.endereco, DONA, 18).await?;
    let chegada = de_volta.tudo_ate_o_pong().await?;
    assert!(
        chegada.contains(&ServerMessage::ServerIconImageChanged {
            icone: Some(esperado)
        }),
        "quem negociou o 18 não recebeu o ícone animado na chegada: {chegada:?}"
    );
    assert_eq!(arquivos(pasta.path()), vec![hex(&esperado.hash)]);
    assert_eq!(de_volta.ler_icone(esperado.hash).await?, Ok(corpo));
    if !cego {
        let mut antiga = entrar(casa.endereco, 3, 17).await?;
        assert_eq!(anuncios(&antiga.tudo_ate_o_pong().await?), 0);
    }
    casa.daemon.shutdown();
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn o_icone_animado_vale_com_o_png_dele_chega_ao_18_e_sobrevive_a_reiniciar() -> Result<()> {
    o_caminho_inteiro(false).await
}

#[tokio::test(flavor = "multi_thread")]
async fn o_servidor_cego_guarda_e_repassa_o_icone_animado() -> Result<()> {
    o_caminho_inteiro(true).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outro_png_cala_tirar_apaga_e_quem_nao_administra_e_recusado() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let casa = subir(pasta.path(), false).await?;
    let mut dona = entrar(casa.endereco, DONA, 18).await?;
    let mut visita = entrar(casa.endereco, 2, 18).await?;
    let um = png(1);

    let resposta = visita.enviar_icone(sha(&um), gif(50_000, 1)).await?;
    assert_eq!(resposta.erro.as_deref(), Some("sem-permissao"));
    assert!(arquivos(pasta.path()).is_empty());

    // O controle antes do fluxo: vale na hora do envio.
    dona.por_png(Some(um.clone())).await?;
    let corpo = gif(80_000, 2);
    assert_eq!(dona.enviar_icone(sha(&um), corpo.clone()).await?.erro, None);
    let imagem = dona.anuncio().await.flatten().expect("o anúncio");
    assert_eq!(imagem.hash, sha(&corpo));
    assert_eq!(visita.anuncio().await, Some(Some(imagem)));

    // Outro PNG (o que um app 17 faria): cala, e o arquivo fica.
    dona.por_png(Some(png(2))).await?;
    assert_eq!(dona.anuncio().await, Some(None));
    assert_eq!(visita.anuncio().await, Some(None));
    assert_eq!(arquivos(pasta.path()), vec![hex(&imagem.hash)]);
    // O PNG de antes de volta: vale de novo.
    dona.por_png(Some(um.clone())).await?;
    assert_eq!(dona.anuncio().await, Some(Some(imagem)));

    // Tirar o ícone: cala e apaga o arquivo.
    dona.por_png(None).await?;
    assert_eq!(dona.anuncio().await, Some(None));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        arquivos(pasta.path()).is_empty(),
        "o arquivo ficou depois de tirar o ícone"
    );
    // E pôr o PNG de novo não ressuscita nada.
    dona.por_png(Some(um)).await?;
    assert_eq!(anuncios(&dona.tudo_ate_o_pong().await?), 0);
    casa.daemon.shutdown();
    Ok(())
}
