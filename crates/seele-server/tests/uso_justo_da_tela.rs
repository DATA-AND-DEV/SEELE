//! **O uso justo de tráfego da tela** (SEELE 2.0.2, protocolo 18), pelo fio de
//! verdade.
//!
//! A frota grava o teto no banco do servidor com ele no ar (`seeled tela-teto`,
//! `persistence::tela_teto`); o servidor relê a chave e avisa quem está dentro
//! (`ServerMessage::TetoDaTela`). Aqui se cobra, com pares crus:
//!
//! - quem negociou o 18 recebe o teto logo depois de entrar; um par 17 não;
//! - o teto tirado com o servidor no ar chega como livre a quem está dentro;
//! - o teto vence sozinho no fim (a virada do mês), sem ninguém gravar nada;
//! - uma abertura de tela mais alta que o teto é cortada, com o
//!   `ScreenShareOverHostUplink` a quem transmitia e o fim anunciado; uma
//!   dentro do teto passa.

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
use seele_proto::ids::{ScreenId, VoiceRoomId};
use seele_server::persistence::tela_teto::{self, TetoDaTela};
use seele_server::persistence::{Location, Persistence};
use seele_server::{frame, Daemon, ServerConfig};
use tokio::sync::mpsc;

mod comum;

const PRAZO: Duration = Duration::from_secs(10);

/// A releitura do teto nos testes: curta, para não esperar meio minuto.
const RELEITURA: Duration = Duration::from_millis(100);

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn publica(semente: u8) -> [u8; 32] {
    SigningKey::from_bytes(&[semente; 32])
        .verifying_key()
        .to_bytes()
}

/// Grava o teto como o `seeled tela-teto` grava: outra conexão ao mesmo banco,
/// com o servidor no ar.
fn gravar(pasta: &Path, teto: Option<TetoDaTela>) {
    let banco = Persistence::open(&Location::File(pasta.join("seele.db"))).unwrap();
    tela_teto::gravar(&banco, teto).unwrap();
}

fn teto_ate(ate: u64) -> TetoDaTela {
    TetoDaTela {
        altura: 720,
        quadros: 30,
        ate,
    }
}

async fn subir(pasta: &Path) -> Result<(SocketAddr, Arc<Daemon>)> {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(seele_proto::transport::key_fingerprint(&publica(1))),
        releitura_do_teto: RELEITURA,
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

struct Par {
    _ponta: seele_enlace::Ponta,
    conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    caixa: mpsc::UnboundedReceiver<ServerMessage>,
    sala: VoiceRoomId,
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
            public_key: publica(semente).to_vec(),
            join_secret: None,
            material_e2ee: None,
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    let sala = loop {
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
            ServerMessage::Session { voice_rooms, .. } => {
                break voice_rooms.first().map(|v| v.id).expect("uma sala");
            }
            ServerMessage::Disconnecting { reason } => {
                anyhow::bail!("o servidor recusou a entrada: {reason:?}")
            }
            _ => {}
        }
    };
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
        sala,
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

    /// O próximo `TetoDaTela`, como (altura, quadros, até).
    async fn teto(&mut self) -> Option<(u16, u8, u64)> {
        self.esperar(|m| match m {
            ServerMessage::TetoDaTela {
                altura,
                quadros,
                ate,
            } => Some((*altura, *quadros, *ate)),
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

    /// Entra na sala, pede a tela e devolve o número dela.
    async fn comecar_a_tela(&mut self) -> Result<ScreenId> {
        frame::write(
            &mut self.envio,
            &ClientMessage::EnterVoiceRoom {
                voice_room: self.sala,
                password: None,
            },
        )
        .await?;
        frame::write(&mut self.envio, &ClientMessage::StartScreenShare).await?;
        self.esperar(|m| match m {
            ServerMessage::ScreenShareStarted { screen, .. } => Some(*screen),
            _ => None,
        })
        .await
        .ok_or_else(|| anyhow::anyhow!("a tela não começou"))
    }

    /// Abre o fluxo da tela com uma abertura desta altura e manda alguns
    /// quadros.
    fn transmitir(&self, screen: ScreenId, largura: u16, altura: u16) {
        let conexao = self.conexao.clone();
        tokio::spawn(async move {
            let mut fluxo = conexao.open_uni().await?;
            fluxo
                .write_all(&[seele_proto::stream::StreamType::Screen.byte()])
                .await?;
            let cabecalho = seele_proto::screen::ScreenHeader {
                version: seele_proto::PROTOCOL_VERSION,
                screen,
                source: seele_proto::screen::ScreenSource::Monitor,
                codec: seele_proto::screen::ScreenCodec::H264Baseline,
                width: largura,
                height: altura,
            };
            let mut abertura = vec![0_u8; seele_proto::screen::SCREEN_HEADER_LEN];
            let n = cabecalho.encode(&mut abertura).unwrap();
            fluxo.write_all(&abertura[..n]).await?;
            for i in 0..100_u32 {
                let mut quadro = vec![u8::from(i % 30 == 0)];
                quadro.extend_from_slice(&2_000_u32.to_be_bytes());
                quadro.extend(std::iter::repeat_n(0xAB, 2_000));
                fluxo.write_all(&quadro).await?;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            anyhow::Ok(())
        });
    }
}

fn e_o_alerta_do_teto(m: &ServerMessage) -> bool {
    matches!(
        m,
        ServerMessage::Alert {
            reason: AlertReason::ScreenShareOverHostUplink,
            ..
        }
    )
}

/// **Quem negociou o 18 recebe o teto na entrada, e a mudança com o servidor
/// no ar; um par 17 não recebe nada; o teto vence sozinho.**
#[tokio::test(flavor = "multi_thread")]
async fn o_teto_chega_a_quem_negociou_o_18_muda_no_ar_e_vence_sozinho() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    let ate = agora() + 3600;
    // A frota gravou o teto antes de o servidor subir (o banco já existe).
    drop(Persistence::open(&Location::File(
        pasta.path().join("seele.db"),
    ))?);
    gravar(pasta.path(), Some(teto_ate(ate)));
    let (endereco, daemon) = subir(pasta.path()).await?;

    let mut novo = entrar(endereco, 2, seele_proto::PROTOCOL_VERSION).await?;
    assert_eq!(novo.teto().await, Some((720, 30, ate)));

    let mut velho = entrar(endereco, 3, 17).await?;
    let vistas = velho.tudo_ate_o_pong().await?;
    assert!(
        !vistas
            .iter()
            .any(|m| matches!(m, ServerMessage::TetoDaTela { .. })),
        "um par 17 recebeu o teto: {vistas:?}"
    );

    // A frota tira o teto com o servidor no ar: quem está dentro ouve o livre.
    gravar(pasta.path(), None);
    assert_eq!(novo.teto().await, Some((0, 0, 0)));

    // Um teto que vence em dois segundos (a virada do mês, encurtada): chega,
    // e depois volta ao livre sem ninguém gravar nada.
    let logo = agora() + 2;
    gravar(pasta.path(), Some(teto_ate(logo)));
    assert_eq!(novo.teto().await, Some((720, 30, logo)));
    assert_eq!(novo.teto().await, Some((0, 0, 0)));

    // E o par 17 continua sem ouvir nada disso.
    let vistas = velho.tudo_ate_o_pong().await?;
    assert!(
        !vistas
            .iter()
            .any(|m| matches!(m, ServerMessage::TetoDaTela { .. })),
        "um par 17 recebeu o teto: {vistas:?}"
    );
    daemon.shutdown();
    Ok(())
}

/// **Uma abertura acima do teto é cortada, com o alerta a quem transmitia e o
/// fim anunciado; uma dentro do teto passa.**
#[tokio::test(flavor = "multi_thread")]
async fn a_abertura_acima_do_teto_e_cortada_e_a_de_720_passa() -> Result<()> {
    let pasta = tempfile::tempdir()?;
    drop(Persistence::open(&Location::File(
        pasta.path().join("seele.db"),
    ))?);
    gravar(pasta.path(), Some(teto_ate(agora() + 3600)));
    let (endereco, daemon) = subir(pasta.path()).await?;

    // Um app 17, que não sabe do teto, abre em 1080p: cortado.
    let mut velho = entrar(endereco, 2, 17).await?;
    let screen = velho.comecar_a_tela().await?;
    velho.transmitir(screen, 1920, 1080);
    let mut parou = false;
    let mut alertou = false;
    velho
        .esperar(|m| {
            alertou |= e_o_alerta_do_teto(m);
            parou |=
                matches!(m, ServerMessage::ScreenShareStopped { screen: s, .. } if *s == screen);
            (alertou && parou).then_some(())
        })
        .await
        .expect("a abertura de 1080p não foi cortada com o alerta e o fim");

    // Um app 18 abre em 720p, dentro do teto: nada de alerta nem de fim.
    let mut novo = entrar(endereco, 3, seele_proto::PROTOCOL_VERSION).await?;
    let screen = novo.comecar_a_tela().await?;
    novo.transmitir(screen, 1280, 720);
    tokio::time::sleep(Duration::from_millis(700)).await;
    let vistas = novo.tudo_ate_o_pong().await?;
    assert!(
        !vistas.iter().any(|m| e_o_alerta_do_teto(m)
            || matches!(m, ServerMessage::ScreenShareStopped { screen: s, .. } if *s == screen)),
        "a abertura de 720p foi cortada: {vistas:?}"
    );

    // Sem teto, 1080p passa: a mesma pessoa para, espera o fim da dela, e
    // abre de novo em 1080p.
    gravar(pasta.path(), None);
    assert_eq!(novo.teto().await, Some((0, 0, 0)));
    frame::write(&mut novo.envio, &ClientMessage::StopScreenShare).await?;
    novo.esperar(|m| {
        matches!(m, ServerMessage::ScreenShareStopped { screen: s, .. } if *s == screen)
            .then_some(())
    })
    .await
    .expect("a tela de 720p não parou");
    frame::write(&mut novo.envio, &ClientMessage::StartScreenShare).await?;
    let screen = novo
        .esperar(|m| match m {
            ServerMessage::ScreenShareStarted { screen, .. } => Some(*screen),
            _ => None,
        })
        .await
        .expect("a segunda tela não começou");
    novo.transmitir(screen, 1920, 1080);
    tokio::time::sleep(Duration::from_millis(700)).await;
    let vistas = novo.tudo_ate_o_pong().await?;
    assert!(
        !vistas.iter().any(|m| e_o_alerta_do_teto(m)
            || matches!(m, ServerMessage::ScreenShareStopped { screen: s, .. } if *s == screen)),
        "sem teto, a abertura de 1080p foi cortada: {vistas:?}"
    );
    daemon.shutdown();
    Ok(())
}
