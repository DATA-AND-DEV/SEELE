//! **A prova de ponta a ponta da aparência na frota** (2.0.5), em
//! `127.0.0.1`, com os binários de verdade:
//!
//! - o **`seele-contas`** (o serviço, com um banco novo e a chave da frota);
//! - o **`seeled`** no ar sobre a pasta do servidor (cego, com o dono
//!   declarado, como a unidade da frota o sobe), e o `seeled aparencia` que o
//!   agente roda;
//! - o **dono pelo fio** (`seele-server/examples/dono_de_prova.rs`), que
//!   manda o que o app manda;
//! - o **controlador** e o **agente** em processo, com o HTTPS mútuo de
//!   verdade entre os dois e a Vultr de mentira (nada fala com a Vultr).
//!
//! O que se prova:
//!
//! 1. **Mudar pelo app → o painel lê**: o dono troca o nome e o ícone pelo
//!    fio; num passo do controlador a aparência real chega às contas, e o
//!    titular a lê em `GET /v1/servidores-na-vps`, com o ícone pelos bytes.
//! 2. **Mudar pelo painel → o `seeled` aplica → o painel lê o novo**: a ordem
//!    assinada vai às contas, o controlador a confere e a entrega ao agente, o
//!    `seeled` a aplica da caixa — o dono, ainda conectado, ouve na hora — e o
//!    painel lê o nome, o ícone animado e o banner GIF novos, com a pendente
//!    tratada.
//! 3. **Outra pessoa não lê as imagens** (404), e sem sessão, 401.
//!
//! Ignorada por padrão: precisa dos três binários. Para rodar:
//!
//! ```text
//! cargo build -p seele-contas --bin seele-contas
//! cargo build -p seele-server --bin seeled --example dono_de_prova
//! SEELE_PROVA_CONTAS=target/debug/seele-contas \
//! SEELE_PROVA_SEELED=target/debug/seeled \
//! SEELE_PROVA_DONO=target/debug/examples/dono_de_prova \
//!   cargo test -p seele-frota --test aparencia_ponta_a_ponta -- --ignored --nocapture
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    missing_docs
)]

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::process::{Child, Command};

use seele_frota::agente::executor::ExecutorDeMentira;
use seele_frota::agente::{Agente, ConfigDoAgente, Ficha};
use seele_frota::contas::{ChaveDaFrota, ClienteDasContas};
use seele_frota::controlador::banco::Banco;
use seele_frota::controlador::{ConfigDoControlador, Controlador};
use seele_frota::segredo::Segredo;
use seele_frota::teste::VultrDeMentira;
use seele_frota::tls::{self, Identidade};
use seele_frota::vultr::ClienteDaVultr;
use seele_proto::credencial_premium::{CredencialPremium, Direitos};

const TOKEN: &str = "token-de-mentira-da-vultr";
const SEMENTE_DA_DONA: [u8; 32] = [0x61; 32];
const SEMENTE_DA_BIA: [u8; 32] = [0x62; 32];

fn binario(variavel: &str) -> PathBuf {
    let caminho = std::env::var_os(variavel)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("falta {variavel} (ver o topo deste arquivo)"));
    std::fs::canonicalize(&caminho).unwrap_or(caminho)
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn sha(bytes: &[u8]) -> String {
    tls::hex(&Sha256::digest(bytes))
}

/// Um PNG parado e pequeno (cabe no ícone de 8 KiB sem redução).
fn png(lado: u32) -> Vec<u8> {
    let imagem = image::RgbaImage::from_fn(lado, lado, |x, y| {
        image::Rgba([(x * 9) as u8, (y * 9) as u8, 128, 255])
    });
    let mut saida = Vec::new();
    image::DynamicImage::ImageRgba8(imagem)
        .write_to(&mut Cursor::new(&mut saida), image::ImageFormat::Png)
        .unwrap();
    saida
}

/// Um GIF animado de `quadros` quadros, `largura × altura`.
fn gif(largura: u32, altura: u32, quadros: u32) -> Vec<u8> {
    let mut saida = Vec::new();
    {
        let mut codificador = image::codecs::gif::GifEncoder::new(&mut saida);
        codificador
            .set_repeat(image::codecs::gif::Repeat::Infinite)
            .unwrap();
        for n in 0..quadros {
            let quadro = image::RgbaImage::from_fn(largura, altura, |x, y| {
                image::Rgba([(x + n * 50) as u8, (y * 2) as u8, (n * 80) as u8, 255])
            });
            codificador
                .encode_frame(image::Frame::from_parts(
                    quadro,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(120, 1),
                ))
                .unwrap();
        }
    }
    saida
}

fn data_url(tipo: &str, bytes: &[u8]) -> String {
    format!("data:{tipo};base64,{}", STANDARD.encode(bytes))
}

/// A ordem como o painel a assina (`mensagemAssinada` do `painel.ts`).
fn ordem_do_painel(chave: &SigningKey, id: &str, nome: &str, imagem: &str, banner: &str) -> Value {
    let resumo = |s: &str| tls::hex(&Sha256::digest(s.as_bytes()));
    let corpo = format!("{id}\n{nome}\n\n{}\n{}\n", resumo(imagem), resumo(banner));
    let mensagem = format!(
        "SEELE-CONTA-v1\naparencia-do-servidor\nd-ponta\n{}",
        resumo(&corpo)
    );
    json!({
        "nome": nome, "descricao": "", "imagem": imagem, "banner": banner,
        "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
        "desafio": "d-ponta",
        "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
    })
}

/// Um filho que morre com o teste.
struct Filho(Child);

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.0.start_kill();
    }
}

fn porta_livre() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Sobe o `seele-contas` e espera atender.
async fn subir_as_contas(pasta: &Path, chave_da_frota: &str) -> (Filho, String) {
    let porta = porta_livre();
    let url = format!("http://127.0.0.1:{porta}");
    let filho = Command::new(binario("SEELE_PROVA_CONTAS"))
        .args(["--banco"])
        .arg(pasta.join("contas.db"))
        .args(["--escuta", &format!("127.0.0.1:{porta}")])
        .args([
            "--url-publica",
            &url,
            "--correio",
            "registrar",
            "--registro",
        ])
        .arg(pasta.join("correio.log"))
        .args(["--chave-da-frota", chave_da_frota])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let http = reqwest::Client::new();
    for _ in 0..100 {
        if http.get(format!("{url}/v1/plano")).send().await.is_ok() {
            return (Filho(filho), url);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("as contas não subiram");
}

/// Uma conta confirmada e uma sessão dela, gravadas direto no banco (o
/// login tem os seus testes; aqui importa a sessão do titular e a de outra
/// pessoa).
fn sessao(banco: &Path, chave: &SigningKey, nome: &str) -> String {
    let token: [u8; 32] = Sha256::digest(nome.as_bytes()).into();
    let conexao = rusqlite::Connection::open(banco).unwrap();
    conexao.busy_timeout(Duration::from_secs(5)).unwrap();
    let conta = URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes());
    conexao
        .execute(
            "INSERT INTO contas (chave_publica, email, email_norm, confirmada, sal, hash_auth,
                 cofre, criada_em) VALUES (?1, ?2, ?2, 1, '', '', '', ?3)",
            rusqlite::params![conta, format!("{nome}@exemplo.com"), agora()],
        )
        .unwrap();
    conexao
        .execute(
            "INSERT INTO sessoes (id, token_hash, chave_publica, nome, criado_em, visto_em)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            rusqlite::params![nome, Sha256::digest(token).to_vec(), conta, nome, agora()],
        )
        .unwrap();
    URL_SAFE_NO_PAD.encode(token)
}

/// O `seeled` no ar sobre `pasta`, como a unidade da frota o sobe (cego, com
/// o dono), num endereço local. Devolve também o convite do dono.
async fn subir_o_seeled(pasta: &Path, dono: &SigningKey) -> (Filho, String, String) {
    let seeled = binario("SEELE_PROVA_SEELED");
    let banco = pasta.join("seele.db");
    let convite = std::process::Command::new(&seeled)
        .env("SEELE_DB", &banco)
        .args(["convite", "--dono", "--endereco", "127.0.0.1:9", "Dona"])
        .output()
        .unwrap();
    assert!(convite.status.success(), "{convite:?}");
    let saida = String::from_utf8_lossy(&convite.stdout);
    let token = saida
        .split("convite=")
        .nth(1)
        .and_then(|resto| resto.split(|c: char| c == '&' || c.is_whitespace()).next())
        .unwrap_or_else(|| panic!("sem convite na saída: {saida}"))
        .to_owned();
    let impressao = seele_proto::transport::key_fingerprint(&dono.verifying_key().to_bytes());
    let mut filho = Command::new(&seeled)
        .env("SEELE_DB", &banco)
        .args(["--cego", "--proprietario", &impressao, "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut linhas = BufReader::new(filho.stdout.take().unwrap()).lines();
    let endereco = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(linha) = linhas.next_line().await.unwrap() {
            if let Some(endereco) = linha.strip_prefix("seeled listening on ") {
                return endereco.trim().to_owned();
            }
        }
        panic!("o seeled saiu sem dizer o endereço");
    })
    .await
    .unwrap();
    // O resto da saída é escoado, para o seeled não travar escrevendo.
    tokio::spawn(async move { while let Ok(Some(_)) = linhas.next_line().await {} });
    (Filho(filho), endereco, token)
}

async fn get(http: &reqwest::Client, url: &str, sessao: Option<&str>) -> (u16, String, Vec<u8>) {
    let mut pedido = http.get(url);
    if let Some(s) = sessao {
        pedido = pedido.bearer_auth(s);
    }
    let r = pedido.send().await.unwrap();
    let status = r.status().as_u16();
    let tipo = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let cache = r
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    (
        status,
        format!("{tipo} | {cache}"),
        r.bytes().await.unwrap().to_vec(),
    )
}

type Linhas = tokio::io::Lines<BufReader<tokio::process::ChildStdout>>;

/// A próxima linha JSON do dono de prova.
async fn proxima_do_dono(linhas: &mut Linhas) -> Value {
    let linha = tokio::time::timeout(Duration::from_secs(90), linhas.next_line())
        .await
        .expect("o dono demorou")
        .unwrap()
        .expect("o dono saiu");
    serde_json::from_str::<Value>(&linha).unwrap()
}

async fn meu_servidor(http: &reqwest::Client, contas: &str, sessao: &str) -> Value {
    let (status, _, corpo) = get(
        http,
        &format!("{contas}/v1/servidores-na-vps"),
        Some(sessao),
    )
    .await;
    assert_eq!(status, 200);
    let lista: Value = serde_json::from_slice(&corpo).unwrap();
    lista["servidores"][0].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "precisa dos binários do seele-contas, do seeled e do dono_de_prova (ver o topo)"]
async fn a_aparencia_vai_do_app_ao_painel_e_do_painel_ao_servidor() {
    // O cliente das contas instala o provedor de cripto do rustls (o da
    // frota); o `reqwest` deste teste precisa dele antes.
    let _ = ClienteDasContas::novo(
        &"http://127.0.0.1:1".parse().unwrap(),
        ChaveDaFrota::da_semente([3; 32]),
    );
    let pasta = tempfile::tempdir().unwrap();
    let dona = SigningKey::from_bytes(&SEMENTE_DA_DONA);
    let bia = SigningKey::from_bytes(&SEMENTE_DA_BIA);
    let http = reqwest::Client::new();

    // As contas de verdade.
    let chave_da_frota = ChaveDaFrota::da_semente([3; 32]);
    let (_contas, contas) = subir_as_contas(pasta.path(), &chave_da_frota.publica_em_hex()).await;
    let banco_das_contas = pasta.path().join("contas.db");

    // O controlador e o agente, em processo.
    let servico = SigningKey::from_bytes(&[9; 32]);
    let mut config = ConfigDoControlador::nova(servico.verifying_key().to_bytes());
    config.frota_ligada = true;
    config.url_do_pacote = "https://exemplo.invalid/seele-frota.tar.gz".into();
    config.sha256_do_pacote = "00".repeat(32);
    let vultr = VultrDeMentira::subir(TOKEN).await;
    let identidade = Identidade::gerar("controlador").unwrap();
    let relogio = Arc::new(AtomicU64::new(agora()));
    let r = Arc::clone(&relogio);
    let controlador = Arc::new(
        Controlador::novo(
            config,
            Banco::em_memoria().unwrap(),
            identidade.clone(),
            Some(ClienteDaVultr::novo(
                vultr.url(),
                Segredo::novo(TOKEN).unwrap(),
            )),
            Some(ClienteDasContas::novo(&contas.parse().unwrap(), chave_da_frota).unwrap()),
        )
        .com_relogio(Arc::new(move || r.load(Ordering::Relaxed))),
    );
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    controlador.usar_porta_do_agente(ouvinte.local_addr().unwrap().port());
    let credencial = CredencialPremium::nova(
        dona.verifying_key().to_bytes(),
        Direitos {
            servidores_na_vps: 1,
            chamadas_pela_vps: true,
            nomes: 0,
        },
        relogio.load(Ordering::Relaxed),
    )
    .emitir(&servico);
    let pedido = controlador.pedir(&credencial, "Casa").await.unwrap();
    let id = pedido.id.como_texto().to_owned();

    let instancia = &vultr.instancias()[0];
    let linha = |prefixo: &str| {
        instancia
            .cloud_init
            .lines()
            .find_map(|l| l.trim().strip_prefix(prefixo))
            .unwrap()
            .to_owned()
    };
    let host = pasta.path().join("host");
    let executor = Arc::new(
        ExecutorDeMentira::novo(host.join("servidores")).com_seeled(binario("SEELE_PROVA_SEELED")),
    );
    let agente = Agente::novo(
        ConfigDoAgente {
            escuta: ouvinte.local_addr().unwrap(),
            controlador: identidade.alfinete(),
            ficha: Ficha(tls::de_hex::<32>(&linha("SEELE_FROTA_FICHA=")).unwrap()),
            portas: 8400..=8999,
            pasta: host.join("agente"),
        },
        Arc::clone(&executor),
    )
    .unwrap();
    tokio::spawn(agente.servir(ouvinte));
    vultr.nascer(&instancia.id);
    for _ in 0..3 {
        controlador.passo().await;
    }
    let pasta_do_servidor = host.join("servidores").join(&id);
    assert!(
        pasta_do_servidor.is_dir(),
        "o agente criou a pasta do servidor"
    );

    // O seeled no ar sobre a pasta, e o dono entrando pelo fio.
    let (_seeled, endereco, convite) = subir_o_seeled(&pasta_do_servidor, &dona).await;
    let icone_do_app = png(48);
    let arquivo_do_icone = pasta.path().join("icone.png");
    std::fs::write(&arquivo_do_icone, &icone_do_app).unwrap();
    let mut dono = Command::new(binario("SEELE_PROVA_DONO"))
        .arg(&endereco)
        .arg(&convite)
        .arg(tls::hex(&SEMENTE_DA_DONA))
        .arg("Casa pelo App")
        .arg(&arquivo_do_icone)
        .arg("Casa pelo Painel")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut do_dono = BufReader::new(dono.stdout.take().unwrap()).lines();
    assert_eq!(
        proxima_do_dono(&mut do_dono).await,
        json!({ "entrou": true })
    );
    assert_eq!(
        proxima_do_dono(&mut do_dono).await,
        json!({ "aplicado": true })
    );

    // 1. Mudou pelo app → num passo, o painel lê.
    let sessao_da_dona = sessao(&banco_das_contas, &dona, "dona");
    let sessao_da_bia = sessao(&banco_das_contas, &bia, "bia");
    let r = controlador.passo().await;
    eprintln!("passo: {:?}", r.acoes);
    let s = meu_servidor(&http, &contas, &sessao_da_dona).await;
    let atual = &s["aparencia_atual"];
    assert_eq!(atual["nome"], "Casa pelo App", "{s}");
    assert_eq!(atual["icone"]["sha256"], sha(&icone_do_app));
    assert_eq!(atual["icone"]["tipo"], "image/png");
    let rota = |h: &str| format!("{contas}/v1/servidores-na-vps/{id}/imagem/{h}");
    let (status, cabeca, bytes) =
        get(&http, &rota(&sha(&icone_do_app)), Some(&sessao_da_dona)).await;
    assert_eq!((status, bytes == icone_do_app), (200, true), "{cabeca}");
    assert_eq!(cabeca, "image/png | private, max-age=31536000, immutable");

    // 2. Mudou pelo painel → o seeled aplica (o dono conectado ouve) → o
    // painel lê o novo.
    let icone_do_painel = gif(96, 96, 3);
    let banner_do_painel = gif(960, 320, 4);
    let ordem = ordem_do_painel(
        &dona,
        &id,
        "Casa pelo Painel",
        &data_url("image/gif", &icone_do_painel),
        &data_url("image/gif", &banner_do_painel),
    );
    let r = http
        .post(format!("{contas}/v1/servidores-na-vps/{id}/aparencia"))
        .bearer_auth(&sessao_da_dona)
        .json(&ordem)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let r = controlador.passo().await;
    eprintln!("passo: {:?}", r.acoes);
    assert!(
        r.acoes
            .iter()
            .any(|a| a.contains("aparência entregue ao host")),
        "{:?}",
        r.acoes
    );
    let ouvido = proxima_do_dono(&mut do_dono).await;
    assert_eq!(
        ouvido,
        json!({ "viu": "Casa pelo Painel", "icone": true, "banner": true }),
        "quem está conectado vê na hora"
    );
    let mut lido = Value::Null;
    for _ in 0..20 {
        controlador.passo().await;
        lido = meu_servidor(&http, &contas, &sessao_da_dona).await;
        if lido["aparencia_atual"]["nome"] == "Casa pelo Painel" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let atual = &lido["aparencia_atual"];
    assert_eq!(atual["nome"], "Casa pelo Painel", "{lido}");
    assert_eq!(atual["ultima_ordem"]["resultado"], "aplicada", "{lido}");
    assert_eq!(
        atual["ultima_ordem"]["assinatura_sha256"],
        sha(ordem["assinatura"].as_str().unwrap().as_bytes())
    );
    assert_eq!(
        lido.get("aparencia_pendente"),
        None,
        "a pendente foi tratada"
    );
    assert_eq!(atual["icone_animado"]["tipo"], "image/gif", "{lido}");
    assert_eq!(
        atual["banner"]["tipo"], "image/gif",
        "o GIF do banner fica GIF"
    );
    let banner = atual["banner"]["sha256"].as_str().unwrap().to_owned();
    let animado = atual["icone_animado"]["sha256"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, cabeca, bytes) = get(&http, &rota(&banner), Some(&sessao_da_dona)).await;
    assert_eq!(status, 200);
    assert!(cabeca.starts_with("image/gif"), "{cabeca}");
    assert_eq!(sha(&bytes), banner);
    let (status, _, _) = get(&http, &rota(&animado), Some(&sessao_da_dona)).await;
    assert_eq!(status, 200);

    // 3. Outra pessoa não lê as imagens; sem sessão, 401.
    for h in [
        &banner,
        &animado,
        &atual["icone"]["sha256"].as_str().unwrap().to_owned(),
    ] {
        let (status, _, bytes) = get(&http, &rota(h), Some(&sessao_da_bia)).await;
        assert_eq!(status, 404, "a Bia não lê {h}");
        assert!(bytes.len() < 200);
        let (status, _, _) = get(&http, &rota(h), None).await;
        assert_eq!(status, 401);
    }
    let (status, _, corpo) = get(
        &http,
        &format!("{contas}/v1/servidores-na-vps"),
        Some(&sessao_da_bia),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&corpo).unwrap()["servidores"],
        json!([])
    );

    let _ = tokio::time::timeout(Duration::from_secs(5), dono.wait()).await;
}
