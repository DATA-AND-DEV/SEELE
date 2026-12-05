//! **A aparência pública** (ADR 0080), do lado do servidor, com pares crus.
//!
//! - o pedido no lugar do `Hello` recebe o nome e as referências, e os fluxos
//!   de imagem atendem **só** o banner e o ícone animado citados;
//! - o dono vê a escolha logo depois do `Session` e a troca; quem não
//!   administra recebe a recusa e não muda nada; um par 19 não vê nada disto.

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
use seele_proto::volume::{PedidoDeImagem, RespostaDeImagem};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};
use tokio::sync::mpsc;

mod comum;

const PRAZO: Duration = Duration::from_secs(10);

const DONA: u8 = 1;
const MEMBRO: u8 = 2;

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(
        &SigningKey::from_bytes(&[semente; 32])
            .verifying_key()
            .to_bytes(),
    )
}

async fn subir(pasta: &Path) -> Result<(SocketAddr, Arc<Daemon>)> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(impressao(DONA)),
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr()?.port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok((endereco, daemon))
}

fn gif(tamanho: usize, marca: u8) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.resize(tamanho, marca);
    v
}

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

struct Par {
    _ponta: seele_enlace::Ponta,
    envio: seele_enlace::Envio,
    caixa: mpsc::UnboundedReceiver<ServerMessage>,
}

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
            material_e2ee: None,
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    let (dentro, caixa) = mpsc::unbounded_channel();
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
    tokio::spawn(async move {
        let _conexao = conexao;
        while let Ok(mensagem) = frame::read::<ServerMessage>(&mut recebe).await {
            if dentro.send(mensagem).is_err() {
                break;
            }
        }
    });
    Ok(Par {
        _ponta: ponta,
        envio,
        caixa,
    })
}

impl Par {
    /// Tudo o que chegar até o `Pong` de um `Ping` mandado agora.
    async fn tudo_ate_o_pong(&mut self) -> Result<Vec<ServerMessage>> {
        tokio::time::sleep(Duration::from_millis(300)).await;
        frame::write(&mut self.envio, &ClientMessage::Ping { timestamp: 77 }).await?;
        let mut vistas = Vec::new();
        loop {
            let mensagem = tokio::time::timeout(PRAZO, self.caixa.recv())
                .await?
                .ok_or_else(|| anyhow::anyhow!("a sessão caiu"))?;
            if matches!(mensagem, ServerMessage::Pong { .. }) {
                return Ok(vistas);
            }
            vistas.push(mensagem);
        }
    }
}

fn escolhas(vistas: &[ServerMessage]) -> Vec<bool> {
    vistas
        .iter()
        .filter_map(|m| match m {
            ServerMessage::AparenciaPublicaDefinida { publica } => Some(*publica),
            _ => None,
        })
        .collect()
}

fn publica(daemon: &Daemon) -> bool {
    let db = daemon.server().persistence.blocking_lock();
    seele_server::persistence::aparencia::aparencia_publica(&db).unwrap()
}

/// **O dono vê e troca a escolha; quem não administra, não.**
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_dono_ve_e_troca_a_escolha_e_o_membro_nao() {
    let pasta = tempfile::tempdir().unwrap();
    let (endereco, daemon) = subir(pasta.path()).await.unwrap();

    let mut dona = entrar(endereco, DONA, 20).await.unwrap();
    assert_eq!(
        escolhas(&dona.tudo_ate_o_pong().await.unwrap()),
        vec![true],
        "a dona não recebeu a escolha logo depois do Session"
    );
    let mut membro = entrar(endereco, MEMBRO, 20).await.unwrap();
    assert!(
        escolhas(&membro.tudo_ate_o_pong().await.unwrap()).is_empty(),
        "quem não administra recebeu a escolha"
    );

    // O membro tenta esconder: recusa, e nada muda.
    frame::write(
        &mut membro.envio,
        &ClientMessage::DefinirAparenciaPublica { publica: false },
    )
    .await
    .unwrap();
    let vistas = membro.tudo_ate_o_pong().await.unwrap();
    assert!(vistas.iter().any(|m| matches!(
        m,
        ServerMessage::Alert {
            reason: AlertReason::PermissionDenied,
            ..
        }
    )));
    let d = Arc::clone(&daemon);
    assert!(tokio::task::spawn_blocking(move || publica(&d))
        .await
        .unwrap());

    // A dona esconde: grava, e a escolha nova chega a ela, não ao membro.
    frame::write(
        &mut dona.envio,
        &ClientMessage::DefinirAparenciaPublica { publica: false },
    )
    .await
    .unwrap();
    assert_eq!(
        escolhas(&dona.tudo_ate_o_pong().await.unwrap()),
        vec![false]
    );
    assert!(escolhas(&membro.tudo_ate_o_pong().await.unwrap()).is_empty());
    let d = Arc::clone(&daemon);
    assert!(!tokio::task::spawn_blocking(move || publica(&d))
        .await
        .unwrap());
    daemon.shutdown();
}

/// **Um par 19 não vê nada disto**, e o verbo dele é ignorado.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn um_par_19_nao_ve_a_escolha_e_o_verbo_e_ignorado() {
    let pasta = tempfile::tempdir().unwrap();
    let (endereco, daemon) = subir(pasta.path()).await.unwrap();
    let mut dona = entrar(endereco, DONA, 19).await.unwrap();
    assert!(escolhas(&dona.tudo_ate_o_pong().await.unwrap()).is_empty());
    frame::write(
        &mut dona.envio,
        &ClientMessage::DefinirAparenciaPublica { publica: false },
    )
    .await
    .unwrap();
    assert!(escolhas(&dona.tudo_ate_o_pong().await.unwrap()).is_empty());
    let d = Arc::clone(&daemon);
    assert!(tokio::task::spawn_blocking(move || publica(&d))
        .await
        .unwrap());
    daemon.shutdown();
}

/// Lê uma imagem pela conversa de aparência.
async fn ler(
    conexao: &seele_enlace::Conexao,
    pedido: PedidoDeImagem,
) -> (RespostaDeImagem, Vec<u8>) {
    let (mut envio, mut entrada) = conexao.open_bi().await.unwrap();
    frame::write(&mut envio, &pedido).await.unwrap();
    envio.finish().unwrap();
    let resposta: RespostaDeImagem = frame::read(&mut entrada).await.unwrap();
    let bytes = entrada.read_to_end(20 << 20).await.unwrap();
    (resposta, bytes)
}

/// **O pedido no lugar do `Hello`**: o nome, o ícone (sem bytes, se o hash já
/// está com quem pede) e as referências; os fluxos atendem só as imagens
/// citadas, e nada mais.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_pedido_recebe_a_aparencia_e_so_as_imagens_citadas() {
    let pasta = tempfile::tempdir().unwrap();
    let (endereco, daemon) = subir(pasta.path()).await.unwrap();
    seele_server::perfis::imagens::icone_do_painel(daemon.server(), png(5), Some(&gif(3_000, 5)))
        .await
        .unwrap();
    seele_server::perfis::imagens::banner_do_painel(daemon.server(), &gif(120_000, 5))
        .await
        .unwrap();

    let comum::Ligado {
        ponta: _ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await.unwrap();
    frame::write_em(
        &mut envio,
        seele_proto::version::VERSAO_MINIMA,
        &ClientMessage::PedirAparencia {
            faixa: seele_proto::version::FAIXA,
            ja_tem: vec![sha(&png(5))],
        },
    )
    .await
    .unwrap();
    let resposta = tokio::time::timeout(PRAZO, frame::read::<ServerMessage>(&mut recebe))
        .await
        .unwrap()
        .unwrap();
    let ServerMessage::AparenciaPublica {
        aparencia: Some(aparencia),
    } = resposta
    else {
        panic!("a resposta não é a aparência: {resposta:?}");
    };
    assert_eq!(aparencia.nome, "Casa");
    let icone = aparencia.icone.unwrap();
    assert_eq!(icone.hash, sha(&png(5)));
    assert_eq!(icone.png, None, "o PNG que quem pede já tem viajou");
    let banner = aparencia.banner.unwrap();
    assert_eq!(banner.hash, sha(&gif(120_000, 5)));

    // Uma imagem que a resposta não citou: recusada, sem bytes.
    let (recusa, nada) = ler(&conexao, PedidoDeImagem::LerDoBanner { hash: [9; 32] }).await;
    assert_eq!(recusa.erro.as_deref(), Some("pedido-desconhecido"));
    assert!(nada.is_empty());
    // O banner citado: os bytes.
    let (ok, bytes) = ler(&conexao, PedidoDeImagem::LerDoBanner { hash: banner.hash }).await;
    assert_eq!(ok.erro, None);
    assert_eq!(bytes, gif(120_000, 5));

    // Ninguém entrou.
    let pessoas = rusqlite::Connection::open(pasta.path().join("seele.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM people", [], |l| l.get::<_, i64>(0))
        .unwrap();
    assert_eq!(pessoas, 0);
    daemon.shutdown();
}

/// **O pedido sem perfis nem ícone**: o nome do arranque, e nada mais.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sem_imagens_vem_so_o_nome() {
    let pasta = tempfile::tempdir().unwrap();
    let (endereco, daemon) = subir(pasta.path()).await.unwrap();
    let comum::Ligado {
        ponta: _ponta,
        conexao: _conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await.unwrap();
    frame::write_em(
        &mut envio,
        seele_proto::version::VERSAO_MINIMA,
        &ClientMessage::PedirAparencia {
            faixa: seele_proto::version::FAIXA,
            ja_tem: vec![],
        },
    )
    .await
    .unwrap();
    let resposta = frame::read::<ServerMessage>(&mut recebe).await.unwrap();
    assert_eq!(
        resposta,
        ServerMessage::AparenciaPublica {
            aparencia: Some(seele_proto::aparencia_publica::AparenciaPublica {
                nome: "Casa".into(),
                icone: None,
                icone_animado: None,
                banner: None,
            })
        }
    );
    daemon.shutdown();
}
