//! **A entrada num servidor pela ponte de um amigo** (protocolo 14, onda 4 do
//! alcance, parte A; ADR 0074), no que o servidor põe no fio.
//!
//! Quem entra pela ponte declara, entre o desafio e a prova
//! (`ClientMessage::EntroPelaPonte`). Com a opção de quem hospeda «aceitar
//! entradas por ponte de amigos» ligada (o padrão), a pessoa entra e quem está
//! dentro a vê marcada (`ServerMessage::PelaPonte`, atrás do `PersonPresent`);
//! desligada, a entrada é recusada com `PonteRecusada`. Um par 13 não vê nada
//! disso, e a entrada dele é a de sempre.
//!
//! # Por que um par cru
//!
//! O que está sob teste é o fio do servidor. A declaração do lado de quem
//! entra (o `seele-sessao::aperto` e o caminho do enlace no `seele-core`) tem
//! testes próprios.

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
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_proto::ids::PersonId;
use seele_proto::version::Faixa;
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};

mod comum;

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

/// Um par cru que já entrou.
struct Par {
    _ponta: (seele_enlace::Ponta, seele_enlace::Conexao),
    recebe: seele_enlace::Recebe,
    _envio: seele_enlace::Envio,
    person: PersonId,
}

/// Como o par cru entra.
#[derive(Clone)]
struct Entrada {
    semente: u8,
    /// A faixa que o `Hello` diz.
    faixa: Faixa,
    /// O nome da ponte, se declara.
    ponte: Option<String>,
}

impl Entrada {
    fn direta(semente: u8) -> Self {
        Self {
            semente,
            faixa: seele_proto::FAIXA,
            ponte: None,
        }
    }

    fn pela_ponte(semente: u8, ponte: &str) -> Self {
        Self {
            ponte: Some(ponte.into()),
            ..Self::direta(semente)
        }
    }
}

/// Entra, e devolve o par ou a razão da recusa.
async fn tentar(endereco: SocketAddr, entrada: Entrada) -> Result<Result<Par, DisconnectReason>> {
    let comum::Ligado {
        ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await?;
    let chave = SigningKey::from_bytes(&[entrada.semente; 32]);
    frame::write_em(
        &mut envio,
        entrada.faixa.minima,
        &ClientMessage::Hello {
            faixa: entrada.faixa,
            client: "par-cru".into(),
            nickname: format!("pessoa{:03}", entrada.semente),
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
    if let Some(ponte) = entrada.ponte {
        frame::write_em(
            &mut envio,
            carimbo,
            &ClientMessage::EntroPelaPonte { ponte },
        )
        .await?;
    }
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
        match frame::read::<ServerMessage>(&mut recebe).await? {
            ServerMessage::Session { person, .. } => {
                return Ok(Ok(Par {
                    _ponta: (ponta, conexao.clone()),
                    recebe,
                    _envio: envio,
                    person,
                }))
            }
            ServerMessage::Disconnecting { reason } => return Ok(Err(reason)),
            _ => {}
        }
    }
}

async fn entrar(endereco: SocketAddr, entrada: Entrada) -> Result<Par> {
    tentar(endereco, entrada)
        .await?
        .map_err(|razao| anyhow::anyhow!("recusado: {razao:?}"))
}

/// Os quadros que chegam até `fim` de silêncio, ou cinco segundos.
async fn ouvir(par: &mut Par, silencio: Duration) -> Vec<ServerMessage> {
    let mut ouvidos = Vec::new();
    let limite = tokio::time::Instant::now() + Duration::from_secs(5);
    while let Ok(Ok(mensagem)) = tokio::time::timeout(
        silencio.min(limite.saturating_duration_since(tokio::time::Instant::now())),
        frame::read::<ServerMessage>(&mut par.recebe),
    )
    .await
    {
        ouvidos.push(mensagem);
    }
    ouvidos
}

fn marcas(ouvidos: &[ServerMessage]) -> Vec<(PersonId, Option<String>)> {
    ouvidos
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PelaPonte { pessoa, ponte } => Some((*pessoa, ponte.clone())),
            _ => None,
        })
        .collect()
}

/// **O caso da parte A:** com a opção ligada (o padrão), quem entra pela ponte
/// de Maria entra, e quem já estava dentro o vê marcado logo atrás da chegada;
/// quem chega depois recebe a marca na fotografia do começo.
#[tokio::test(flavor = "multi_thread")]
async fn com_a_opcao_ligada_a_marca_chega_a_quem_esta_dentro() -> Result<()> {
    let (endereco, daemon) = servidor().await?;
    {
        let banco = daemon.server().persistence.lock().await;
        assert!(
            seele_server::entradas_pela_ponte::aceitas(&banco)?,
            "a opção nasce ligada"
        );
    }
    let mut ana = entrar(endereco, Entrada::direta(41)).await?;
    let _ = ouvir(&mut ana, Duration::from_millis(300)).await;

    let bia = entrar(endereco, Entrada::pela_ponte(42, "Maria")).await?;
    let ouvidos = ouvir(&mut ana, Duration::from_millis(500)).await;
    let chegada = ouvidos
        .iter()
        .position(|m| matches!(m, ServerMessage::PersonPresent { profile, .. } if profile.id == bia.person))
        .expect("a chegada de Bia");
    let marca = ouvidos
        .iter()
        .position(|m| matches!(m, ServerMessage::PelaPonte { pessoa, .. } if *pessoa == bia.person))
        .expect("a marca de Bia");
    assert!(chegada < marca, "a marca vem atrás da chegada");
    assert_eq!(
        marcas(&ouvidos),
        vec![(bia.person, Some("Maria".to_owned()))]
    );

    let mut caio = entrar(endereco, Entrada::direta(43)).await?;
    let fotografia = ouvir(&mut caio, Duration::from_millis(500)).await;
    assert_eq!(
        marcas(&fotografia),
        vec![(bia.person, Some("Maria".to_owned()))],
        "quem chega depois recebe a marca de quem já estava"
    );
    assert!(
        !marcas(&fotografia).iter().any(|(p, _)| *p == ana.person),
        "quem entrou direto não é marcado"
    );
    Ok(())
}

/// Com a opção desligada, a entrada que declara a ponte é recusada com o nome
/// dela, antes de existir sessão: quem está dentro não vê ninguém chegar. A
/// entrada direta continua.
#[tokio::test(flavor = "multi_thread")]
async fn com_a_opcao_desligada_a_entrada_pela_ponte_e_recusada() -> Result<()> {
    let (endereco, daemon) = servidor().await?;
    {
        let mut banco = daemon.server().persistence.lock().await;
        seele_server::entradas_pela_ponte::aceitar(&mut banco, false)?;
    }
    let mut ana = entrar(endereco, Entrada::direta(51)).await?;
    let _ = ouvir(&mut ana, Duration::from_millis(300)).await;

    let recusa = tentar(endereco, Entrada::pela_ponte(52, "Maria")).await?;
    assert!(
        matches!(recusa, Err(DisconnectReason::PonteRecusada)),
        "a recusa tem nome"
    );
    let ouvidos = ouvir(&mut ana, Duration::from_millis(400)).await;
    assert!(
        !ouvidos
            .iter()
            .any(|m| matches!(m, ServerMessage::PersonPresent { .. })),
        "ninguém chegou: {ouvidos:?}"
    );
    assert!(entrar(endereco, Entrada::direta(53)).await.is_ok());

    // E ligada de novo, a mesma pessoa entra.
    {
        let mut banco = daemon.server().persistence.lock().await;
        seele_server::entradas_pela_ponte::aceitar(&mut banco, true)?;
    }
    assert!(entrar(endereco, Entrada::pela_ponte(52, "Maria"))
        .await
        .is_ok());
    Ok(())
}

/// **Um par 13 continua se falando com este servidor**: entra como antes e
/// não recebe a marca de quem entrou pela ponte (não a leria).
#[tokio::test(flavor = "multi_thread")]
async fn um_par_13_entra_e_nao_ve_a_marca() -> Result<()> {
    let (endereco, _daemon) = servidor().await?;
    let treze = Faixa {
        minima: 10,
        maxima: 13,
    };
    let mut velho = entrar(
        endereco,
        Entrada {
            semente: 61,
            faixa: treze,
            ponte: None,
        },
    )
    .await?;
    let _ = ouvir(&mut velho, Duration::from_millis(300)).await;
    let bia = entrar(endereco, Entrada::pela_ponte(62, "Maria")).await?;
    let ouvidos = ouvir(&mut velho, Duration::from_millis(500)).await;
    assert!(
        ouvidos
            .iter()
            .any(|m| matches!(m, ServerMessage::PersonPresent { profile, .. } if profile.id == bia.person)),
        "o par 13 vê a chegada como sempre"
    );
    assert!(marcas(&ouvidos).is_empty(), "e não vê a marca: {ouvidos:?}");
    Ok(())
}

/// Quem negociou o 13 e manda a declaração fala um vocabulário que não
/// negociou: o segundo quadro tem de ser a prova.
#[tokio::test(flavor = "multi_thread")]
async fn a_declaracao_num_aperto_13_e_violacao() -> Result<()> {
    let (endereco, _daemon) = servidor().await?;
    let recusa = tentar(
        endereco,
        Entrada {
            semente: 71,
            faixa: Faixa {
                minima: 10,
                maxima: 13,
            },
            ponte: Some("Maria".into()),
        },
    )
    .await?;
    assert!(
        matches!(recusa, Err(DisconnectReason::ProtocolViolation)),
        "{recusa:?}",
        recusa = recusa.as_ref().err()
    );
    Ok(())
}
