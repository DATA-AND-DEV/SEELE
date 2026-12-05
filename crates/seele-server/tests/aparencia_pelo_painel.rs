//! **A aparência que o dono manda pelo painel** (SEELE 2.0.5), pela caixa
//! `ordens-do-dono/` da frota e pelo fio de verdade.
//!
//! O agente da frota deixa a ordem assinada em
//! `<pasta do servidor>/ordens-do-dono/<carimbo>-aparencia.ordem`, e o
//! `seeled` no ar a aplica como se o dono tivesse mudado pelo app
//! (`seele_server::frota`). Aqui se cobra:
//!
//! - quem está conectado ouve o nome, o ícone (PNG de 8 KiB e o GIF animado)
//!   e o banner **na hora**, pela vigia da caixa do próprio daemon;
//! - a mesma ordem de novo não muda nada nem difunde nada (idempotente);
//! - de duas na caixa, só a mais nova vale;
//! - ordem de outra chave, de outro servidor, mexida ou com imagem que não
//!   abre é descartada com registro, e o servidor segue de pé;
//! - um campo ausente não apaga o que já estava (o nome muda, o ícone fica);
//! - os arquivos de outros tipos na caixa ficam onde estão;
//! - `frota::resumo_em_json` e `frota::imagem_em_json` (o `seeled aparencia`)
//!   dizem o que vale, e só entregam bytes de imagem atual.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::io::Cursor;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_server::frota::{self, Desfecho, Recusa};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};
use sha2::{Digest as _, Sha256};
use tokio::sync::mpsc;

mod comum;

const PRAZO: Duration = Duration::from_secs(15);

/// A semente da dona (a proprietária declarada).
const DONA: u8 = 1;

/// O identificador do servidor na frota: o nome da pasta do banco.
const ID: &str = "0123456789abcdef0123456789abcdef";

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(
        &SigningKey::from_bytes(&[semente; 32])
            .verifying_key()
            .to_bytes(),
    )
}

fn material(semente: u8) -> Vec<u8> {
    let chave = SigningKey::from_bytes(&[semente; 32]);
    let publica = seele_proto::cego::ChaveDeEnvelope::da_semente(&[semente; 32]).publica();
    let assinatura = chave.sign(&seele_proto::cego::o_que_se_assina(&publica));
    seele_proto::cego::material(&publica, &assinatura.to_bytes())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Um PNG parado de `largura × altura`, num degradê (para não comprimir a
/// nada).
fn png(largura: u32, altura: u32) -> Vec<u8> {
    let imagem = image::RgbaImage::from_fn(largura, altura, |x, y| {
        image::Rgba([(x * 7) as u8, (y * 5) as u8, ((x + y) * 3) as u8, 255])
    });
    let mut saida = Vec::new();
    image::DynamicImage::ImageRgba8(imagem)
        .write_to(&mut Cursor::new(&mut saida), image::ImageFormat::Png)
        .unwrap();
    saida
}

/// Um GIF animado de `quadros` quadros.
fn gif(lado: u32, quadros: u32) -> Vec<u8> {
    let mut saida = Vec::new();
    {
        let mut codificador = image::codecs::gif::GifEncoder::new(&mut saida);
        codificador
            .set_repeat(image::codecs::gif::Repeat::Infinite)
            .unwrap();
        for n in 0..quadros {
            let quadro = image::RgbaImage::from_fn(lado, lado, |x, y| {
                image::Rgba([(x * 4 + n * 60) as u8, (y * 4) as u8, (n * 90) as u8, 255])
            });
            codificador
                .encode_frame(image::Frame::from_parts(
                    quadro,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(100, 1),
                ))
                .unwrap();
        }
    }
    saida
}

fn data_url(tipo: &str, bytes: &[u8]) -> String {
    format!("data:{tipo};base64,{}", STANDARD.encode(bytes))
}

/// A ordem como o painel a assina (`mensagemAssinada` do `painel.ts`),
/// refeita aqui à mão, sem as funções do servidor.
fn ordem(
    semente: u8,
    id: &str,
    nome: &str,
    imagem: Option<&str>,
    banner: Option<&str>,
    desafio: &str,
) -> String {
    let chave = SigningKey::from_bytes(&[semente; 32]);
    let resumo = |s: &str| hex(&Sha256::digest(s.as_bytes()));
    let corpo = format!(
        "{id}\n{nome}\nOs amigos de sempre\n{}\n{}\n",
        imagem.map(resumo).unwrap_or_default(),
        banner.map(resumo).unwrap_or_default()
    );
    let mensagem = format!(
        "SEELE-CONTA-v1\naparencia-do-servidor\n{desafio}\n{}",
        resumo(&corpo)
    );
    serde_json::json!({
        "nome": nome,
        "descricao": "Os amigos de sempre",
        "imagem": imagem,
        "banner": banner,
        "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
        "desafio": desafio,
        "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
    })
    .to_string()
}

/// Deixa a ordem na caixa como o agente deixa.
fn entregar(caixa: &Path, carimbo: u128, texto: &str) -> PathBuf {
    std::fs::create_dir_all(caixa).unwrap();
    let arquivo = caixa.join(format!("{carimbo}-aparencia.ordem"));
    std::fs::write(&arquivo, texto).unwrap();
    arquivo
}

struct Casa {
    endereco: SocketAddr,
    daemon: Arc<Daemon>,
    pasta: PathBuf,
}

async fn subir(raiz: &Path, nome_da_pasta: &str) -> Result<Casa> {
    let pasta = raiz.join(nome_da_pasta);
    std::fs::create_dir_all(&pasta)?;
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(impressao(DONA)),
        cego: true,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr()?.port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok(Casa {
        endereco,
        daemon,
        pasta,
    })
}

struct Par {
    _ponta: seele_enlace::Ponta,
    /// Segurada: largar a conexão a fecha.
    _conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    caixa: mpsc::UnboundedReceiver<ServerMessage>,
}

async fn entrar(endereco: SocketAddr, semente: u8) -> Result<Par> {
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
                maxima: seele_proto::version::PROTOCOL_VERSION,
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
        _conexao: conexao,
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

    /// Tudo o que chegar até o `Pong` de um `Ping` mandado agora.
    async fn tudo_ate_o_pong(&mut self) -> Result<Vec<ServerMessage>> {
        tokio::time::sleep(Duration::from_millis(300)).await;
        frame::write(&mut self.envio, &ClientMessage::Ping { timestamp: 77 }).await?;
        let mut vistas = Vec::new();
        loop {
            let mensagem = tokio::time::timeout(PRAZO, self.caixa.recv())
                .await?
                .ok_or_else(|| anyhow::anyhow!("a conexão caiu"))?;
            if matches!(mensagem, ServerMessage::Pong { .. }) {
                return Ok(vistas);
            }
            vistas.push(mensagem);
        }
    }
}

fn e_de_aparencia(m: &ServerMessage) -> bool {
    matches!(
        m,
        ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerIconChanged { .. }
            | ServerMessage::ServerIconImageChanged { .. }
            | ServerMessage::ServerBannerChanged { .. }
    )
}

#[tokio::test]
async fn a_ordem_do_painel_chega_a_quem_esta_conectado_na_hora() -> Result<()> {
    let raiz = tempfile::tempdir()?;
    let casa = subir(raiz.path(), ID).await?;
    let mut par = entrar(casa.endereco, DONA).await?;
    let caixa = casa.pasta.join("ordens-do-dono");

    let icone = data_url("image/gif", &gif(96, 3));
    let banner = data_url("image/png", &png(600, 200));
    let arquivo = entregar(
        &caixa,
        1,
        &ordem(DONA, ID, "Casa da Ana", Some(&icone), Some(&banner), "d1"),
    );
    // Um arquivo de outro tipo na caixa não é deste módulo: fica.
    // Um tipo que ninguém lê (as de MODs, desde a 2.0.6, são da vigia
    // também: `frota::mods`).
    let de_mod = caixa.join("1-outra-coisa.ordem");
    std::fs::write(&de_mod, "de outro")?;

    // A vigia do próprio daemon (a cada 5 s) aplica, e todos ouvem.
    let nome = par
        .esperar(|m| match m {
            ServerMessage::ServerRenamed { name } => Some(name.clone()),
            _ => None,
        })
        .await;
    assert_eq!(nome.as_deref(), Some("Casa da Ana"));
    let icone_png = par
        .esperar(|m| match m {
            ServerMessage::ServerIconChanged { icon } => Some(icon.clone()),
            _ => None,
        })
        .await
        .flatten()
        .expect("o ícone PNG chegou");
    assert!(icone_png.len() <= seele_proto::control::MAX_SERVER_ICON_LEN);
    assert!(seele_proto::control::check_server_icon(Some(&icone_png)).is_ok());
    let animado = par
        .esperar(|m| match m {
            ServerMessage::ServerIconImageChanged { icone } => Some(*icone),
            _ => None,
        })
        .await
        .flatten()
        .expect("o ícone animado chegou");
    assert_eq!(animado.tipo, seele_proto::perfil::TipoDaImagem::Gif);
    let banner_anunciado = par
        .esperar(|m| match m {
            ServerMessage::ServerBannerChanged { banner } => Some(*banner),
            _ => None,
        })
        .await
        .flatten()
        .expect("o banner chegou");

    // A ordem saiu da caixa; o arquivo do mod ficou.
    for _ in 0..50 {
        if !arquivo.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!arquivo.exists(), "a ordem aplicada ficou na caixa");
    assert!(de_mod.exists(), "a vigia mexeu num arquivo que não é dela");

    // O resumo (o `seeled aparencia --json`) diz o que vale.
    let server = Arc::clone(casa.daemon.server());
    let resumo = {
        let db = server.persistence.lock().await;
        frota::resumo_em_json(&db, "Casa")?
    };
    assert_eq!(resumo["nome"], "Casa da Ana");
    assert_eq!(resumo["icone"]["sha256"], hex(&Sha256::digest(&icone_png)));
    assert_eq!(resumo["icone_animado"]["sha256"], hex(&animado.hash));
    assert_eq!(resumo["icone_animado"]["tipo"], "image/gif");
    assert_eq!(resumo["banner"]["sha256"], hex(&banner_anunciado.hash));
    assert_eq!(resumo["ultima_ordem"]["resultado"], "aplicada");
    // E os bytes do banner, pelo hash, são os do arquivo (o `--imagem`).
    let bytes_do_banner = {
        let db = server.persistence.lock().await;
        frota::imagem_em_json(
            &db,
            &casa.pasta.join("perfis"),
            &hex(&banner_anunciado.hash),
        )?
        .expect("o banner atual se lê")
    };
    let lidos = STANDARD.decode(bytes_do_banner["base64"].as_str().unwrap())?;
    assert_eq!(hex(&Sha256::digest(&lidos)), hex(&banner_anunciado.hash));
    // Um hash que não é de imagem atual não lê nada.
    {
        let db = server.persistence.lock().await;
        assert!(
            frota::imagem_em_json(&db, &casa.pasta.join("perfis"), &"ab".repeat(32))?.is_none()
        );
        assert!(frota::imagem_em_json(&db, &casa.pasta.join("perfis"), "../seele.db").is_err());
    }

    // A mesma ordem de novo: sai da caixa sem difundir nada.
    entregar(
        &caixa,
        2,
        &ordem(DONA, ID, "Casa da Ana", Some(&icone), Some(&banner), "d1"),
    );
    let desfechos = frota::processar_a_caixa(&server, &caixa, ID, &impressao(DONA)).await;
    // A vigia do daemon pode pegá-la antes desta volta: o que importa é que
    // ninguém a aplique de novo.
    assert!(
        !desfechos.iter().any(|(_, d)| *d == Desfecho::Aplicada),
        "{desfechos:?}"
    );
    let vistas = par.tudo_ate_o_pong().await?;
    assert!(
        !vistas.iter().any(e_de_aparencia),
        "uma ordem repetida difundiu: {vistas:?}"
    );

    // Uma ordem nova com o mesmo ícone e o mesmo banner, só o nome muda: só
    // o nome é difundido.
    entregar(
        &caixa,
        3,
        &ordem(
            DONA,
            ID,
            "Casa da Ana e do Bia",
            Some(&icone),
            Some(&banner),
            "d2",
        ),
    );
    let desfechos = frota::processar_a_caixa(&server, &caixa, ID, &impressao(DONA)).await;
    let vistas = par.tudo_ate_o_pong().await?;
    let de_aparencia: Vec<_> = vistas.iter().filter(|m| e_de_aparencia(m)).collect();
    assert!(
        matches!(de_aparencia.as_slice(), [ServerMessage::ServerRenamed { name }] if name == "Casa da Ana e do Bia"),
        "{de_aparencia:?} {desfechos:?}"
    );
    Ok(())
}

#[tokio::test]
async fn ordens_tortas_saem_com_registro_e_a_mais_nova_vence() -> Result<()> {
    let raiz = tempfile::tempdir()?;
    // Fora da pasta da frota: sem vigia, a caixa só anda quando o teste manda.
    let casa = subir(raiz.path(), "casa-de-teste").await?;
    assert!(frota::caixa_do_banco(&casa.pasta.join("seele.db")).is_none());
    let caixa = casa.pasta.join("ordens-do-dono");
    let server = Arc::clone(casa.daemon.server());
    let mut par = entrar(casa.endereco, DONA).await?;
    let dona = impressao(DONA);
    let volta = |server: Arc<seele_server::server::Server>, caixa: PathBuf, dona: String| async move {
        frota::processar_a_caixa(&server, &caixa, ID, &dona).await
    };

    // De outra chave (que se diz ela mesma): não é a dona.
    entregar(&caixa, 10, &ordem(2, ID, "Tomado", None, None, "x"));
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Descartada(Recusa::NaoEODono));
    // Da dona, mas para outro servidor.
    entregar(
        &caixa,
        11,
        &ordem(DONA, &"f".repeat(32), "Outro", None, None, "x"),
    );
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Descartada(Recusa::Assinatura));
    // Mexida no caminho.
    let mut mexida: serde_json::Value =
        serde_json::from_str(&ordem(DONA, ID, "Casa", None, None, "x"))?;
    mexida["nome"] = "Trocado".into();
    entregar(&caixa, 12, &mexida.to_string());
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Descartada(Recusa::Assinatura));
    // Não é JSON.
    entregar(&caixa, 13, "{não é json");
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Descartada(Recusa::Forma));
    // Assinada, mas a "imagem" não é imagem: recusada e anotada.
    let lixo = data_url("image/png", b"isto nao e um png de verdade");
    entregar(&caixa, 14, &ordem(DONA, ID, "Casa", Some(&lixo), None, "x"));
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Descartada(Recusa::Imagem("imagem")));
    let vistas = par.tudo_ate_o_pong().await?;
    assert!(!vistas.iter().any(e_de_aparencia), "{vistas:?}");
    assert!(
        std::fs::read_dir(&caixa)?.next().is_none(),
        "sobrou ordem torta na caixa"
    );

    // Duas na caixa: a mais velha sai sem ser aplicada; vale a mais nova.
    let icone = data_url("image/png", &png(64, 64));
    entregar(
        &caixa,
        20,
        &ordem(DONA, ID, "Velha", Some(&icone), None, "a"),
    );
    entregar(
        &caixa,
        21,
        &ordem(DONA, ID, "Nova", Some(&icone), None, "b"),
    );
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(
        d.iter().map(|(_, d)| d.clone()).collect::<Vec<_>>(),
        vec![Desfecho::Descartada(Recusa::Vencida), Desfecho::Aplicada]
    );
    let nome = par
        .esperar(|m| match m {
            ServerMessage::ServerRenamed { name } => Some(name.clone()),
            _ => None,
        })
        .await;
    assert_eq!(nome.as_deref(), Some("Nova"));
    let icone_antes = {
        let db = server.persistence.lock().await;
        seele_server::persistence::aparencia::icone(&db)?
    };
    assert!(icone_antes.is_some());

    // Só o nome: o ícone fica (o painel não reenviou os bytes dele).
    entregar(&caixa, 30, &ordem(DONA, ID, "Só o nome", None, None, "c"));
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Aplicada);
    {
        let db = server.persistence.lock().await;
        assert_eq!(
            seele_server::persistence::aparencia::icone(&db)?,
            icone_antes
        );
        assert_eq!(
            seele_server::persistence::aparencia::nome(&db, "Casa")?,
            "Só o nome"
        );
        assert_eq!(seele_server::persistence::aparencia::banner(&db)?, None);
    }

    // A ordem «Nova» de antes volta à caixa (as contas a guardaram de novo,
    // ou alguém a repetiu): já foi tratada, e não desfaz a mais nova.
    entregar(
        &caixa,
        40,
        &ordem(DONA, ID, "Nova", Some(&icone), None, "b"),
    );
    let d = volta(Arc::clone(&server), caixa.clone(), dona.clone()).await;
    assert_eq!(d[0].1, Desfecho::Descartada(Recusa::Repetida));
    let db = server.persistence.lock().await;
    assert_eq!(
        seele_server::persistence::aparencia::nome(&db, "Casa")?,
        "Só o nome"
    );
    let ultima = frota::ultima_ordem(&db)?.unwrap();
    assert_eq!(ultima.resultado, "aplicada");
    Ok(())
}
