//! **A prova de ponta a ponta dos MODs pelo painel** (2.0.6), em
//! `127.0.0.1`, com os binários de verdade e o **catálogo real** de
//! `mods.seele.sh`:
//!
//! - o **`seele-contas`** (o serviço, com um banco novo e a chave da frota);
//! - o **`seeled`** no ar sobre a pasta do servidor, como a unidade da frota o
//!   sobe (cego, com o dono declarado e `--mods` na pasta dele), e o `seeled
//!   mods` que o agente roda;
//! - o **controlador** e o **agente** em processo, com o HTTPS mútuo de
//!   verdade entre os dois e a Vultr de mentira (nada fala com a Vultr);
//! - o **painel** é este teste: pede o desafio às contas, assina a ordem
//!   como o `pedirMods` do `painel.ts` e a manda com a sessão do titular.
//!
//! O que se prova:
//!
//! 1. o painel lê o conjunto real (vazio) assim que o servidor existe;
//! 2. **o painel pede o ESTILO → o `seeled` busca no catálogo assinado e
//!    instala → o painel o vê instalado**, com a pendente tratada;
//! 3. **remover** (o conjunto vazio, com a base) → o painel o vê sair;
//! 4. **outra conta é recusada** (404) e não vê o servidor;
//! 5. **o catálogo fora do ar** (o `seeled` de novo, com um proxy morto) →
//!    a recusa volta ao painel com o motivo e o MOD, e nada muda.
//!
//! Ignorada por padrão: precisa dos binários e da rede (o catálogo real).
//! Para rodar:
//!
//! ```text
//! cargo build -p seele-contas --bin seele-contas
//! cargo build -p seele-server --bin seeled
//! SEELE_PROVA_CONTAS=target/debug/seele-contas \
//! SEELE_PROVA_SEELED=target/debug/seeled \
//!   cargo test -p seele-frota --test mods_ponta_a_ponta -- --ignored --nocapture
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stderr,
    missing_docs
)]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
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
const SEMENTE_DA_DONA: [u8; 32] = [0x71; 32];
const SEMENTE_DA_BIA: [u8; 32] = [0x72; 32];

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

/// Uma conta confirmada e uma sessão dela, direto no banco.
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
/// o dono e `--mods` na pasta), com as variáveis de ambiente dadas.
async fn subir_o_seeled(pasta: &Path, dono: &SigningKey, ambiente: &[(&str, &str)]) -> Filho {
    let impressao = seele_proto::transport::key_fingerprint(&dono.verifying_key().to_bytes());
    let mut comando = Command::new(binario("SEELE_PROVA_SEELED"));
    comando
        .env("SEELE_DB", pasta.join("seele.db"))
        .env("RUST_LOG", "seele_server=info")
        .args([
            "--cego",
            "--proprietario",
            &impressao,
            "127.0.0.1:0",
            "--mods",
        ])
        .arg(pasta)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (chave, valor) in ambiente {
        comando.env(chave, valor);
    }
    let mut filho = comando.spawn().unwrap();
    let mut linhas = BufReader::new(filho.stdout.take().unwrap()).lines();
    tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(linha) = linhas.next_line().await.unwrap() {
            if linha.starts_with("seeled listening on ") {
                return;
            }
        }
        panic!("o seeled saiu sem dizer o endereço");
    })
    .await
    .unwrap();
    // O resto da saída e o registro vão para o stderr do teste (o que o
    // seeled diz das ordens fica na prova).
    let mut registro = BufReader::new(filho.stderr.take().unwrap()).lines();
    tokio::spawn(async move { while let Ok(Some(_)) = linhas.next_line().await {} });
    tokio::spawn(async move {
        while let Ok(Some(linha)) = registro.next_line().await {
            if linha.contains("MOD") || linha.contains("conjunto") || linha.contains("catálogo") {
                eprintln!("seeled: {linha}");
            }
        }
    });
    Filho(filho)
}

/// A versão mais nova de um MOD no catálogo real, e o hash dela.
async fn do_catalogo(http: &reqwest::Client, id: &str) -> (String, String) {
    let catalogo: Value = http
        .get("https://mods.seele.sh/catalogo.json")
        .send()
        .await
        .expect("o catálogo real precisa responder para esta prova")
        .json()
        .await
        .unwrap();
    let m = catalogo["mods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .unwrap_or_else(|| panic!("{id} não está no catálogo"));
    let v = m["versoes"].as_array().unwrap().last().unwrap();
    (
        v["versao"].as_str().unwrap().to_owned(),
        v["hash"].as_str().unwrap().to_owned(),
    )
}

/// **O painel pede**: o desafio às contas, a ordem assinada como o
/// `pedirMods` do `painel.ts`, e o POST com a sessão. Devolve o status e a
/// ordem.
async fn pedir_mods(
    http: &reqwest::Client,
    contas: &str,
    sessao: &str,
    chave: &SigningKey,
    id: &str,
    ligados: &[(String, String, String)],
    base: &str,
) -> (u16, Value) {
    let desafio: Value = http
        .post(format!("{contas}/v1/desafio"))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let desafio = desafio["desafio"].as_str().unwrap().to_owned();
    let mut corpo = format!("{id}\n{base}\n{}\n", ligados.len());
    for (mod_id, versao, hash) in ligados {
        corpo.push_str(&format!("{mod_id}\n{versao}\n{hash}\n"));
    }
    let mensagem = format!(
        "SEELE-CONTA-v1\nmods-do-servidor\n{desafio}\n{}",
        sha(corpo.as_bytes())
    );
    let ordem = json!({
        "ligados": ligados.iter().map(|(id, versao, hash)| json!({"id": id, "versao": versao, "hash": hash})).collect::<Vec<_>>(),
        "base": base,
        "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
        "desafio": desafio,
        "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
    });
    let r = http
        .post(format!("{contas}/v1/servidores-na-vps/{id}/mods"))
        .bearer_auth(sessao)
        .json(&ordem)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), ordem)
}

async fn meus_servidores(http: &reqwest::Client, contas: &str, sessao: &str) -> Value {
    let r = http
        .get(format!("{contas}/v1/servidores-na-vps"))
        .bearer_auth(sessao)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    r.json::<Value>().await.unwrap()["servidores"].clone()
}

/// Anda o controlador até o painel ler um servidor que passa em `pronto`,
/// ou desiste em ~90 s (a busca no catálogo real pode levar segundos).
async fn ate(
    controlador: &Controlador,
    http: &reqwest::Client,
    contas: &str,
    sessao: &str,
    o_que: &str,
    pronto: impl Fn(&Value) -> bool,
) -> Value {
    let mut lido = Value::Null;
    for _ in 0..90 {
        let r = controlador.passo().await;
        for acao in r.acoes.iter().filter(|a| a.contains("MODs")) {
            eprintln!("controlador: {acao}");
        }
        lido = meus_servidores(http, contas, sessao).await[0].clone();
        if pronto(&lido) {
            return lido;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    panic!("{o_que}: o painel não chegou lá; o último lido foi {lido}");
}

fn ids_ligados(servidor: &Value) -> Vec<String> {
    servidor["mods_atuais"]["ligados"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|m| m["id"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "precisa dos binários do seele-contas e do seeled, e da rede (ver o topo)"]
async fn o_dono_instala_e_remove_mods_pelo_painel_e_o_painel_ve() {
    let _ = ClienteDasContas::novo(
        &"http://127.0.0.1:1".parse().unwrap(),
        ChaveDaFrota::da_semente([3; 32]),
    );
    let pasta = tempfile::tempdir().unwrap();
    let dona = SigningKey::from_bytes(&SEMENTE_DA_DONA);
    let bia = SigningKey::from_bytes(&SEMENTE_DA_BIA);
    let http = reqwest::Client::new();
    let estilo = do_catalogo(&http, "seele/estilo").await;
    let multiplayer = do_catalogo(&http, "seele/multiplayer").await;
    eprintln!("catálogo real: seele/estilo {estilo:?}, seele/multiplayer {multiplayer:?}");

    // As contas de verdade, o controlador e o agente em processo.
    let chave_da_frota = ChaveDaFrota::da_semente([3; 32]);
    let (_contas, contas) = subir_as_contas(pasta.path(), &chave_da_frota.publica_em_hex()).await;
    let banco_das_contas = pasta.path().join("contas.db");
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
    assert!(pasta_do_servidor.is_dir());
    let seeled = subir_o_seeled(&pasta_do_servidor, &dona, &[]).await;
    let sessao_da_dona = sessao(&banco_das_contas, &dona, "dona");
    let sessao_da_bia = sessao(&banco_das_contas, &bia, "bia");

    // 1. O painel lê o conjunto real, vazio.
    let lido = ate(
        &controlador,
        &http,
        &contas,
        &sessao_da_dona,
        "o conjunto vazio",
        |s| s.get("mods_atuais").is_some(),
    )
    .await;
    assert_eq!(lido["mods_atuais"]["ligados"], json!([]), "{lido}");
    let base_vazia = lido["mods_atuais"]["identidade"]
        .as_str()
        .unwrap()
        .to_owned();
    eprintln!("1. o painel lê o conjunto vazio: {}", lido["mods_atuais"]);

    // 2. O painel pede o ESTILO → o seeled instala → o painel o vê.
    let pedido_do_estilo = vec![(
        "seele/estilo".to_owned(),
        estilo.0.clone(),
        estilo.1.clone(),
    )];
    let (status, ordem) = pedir_mods(
        &http,
        &contas,
        &sessao_da_dona,
        &dona,
        &id,
        &pedido_do_estilo,
        &base_vazia,
    )
    .await;
    assert_eq!(status, 200);
    let pendente = meus_servidores(&http, &contas, &sessao_da_dona).await[0].clone();
    assert_eq!(pendente["mods_pendente"], ordem, "o painel vê a pendente");
    let lido = ate(
        &controlador,
        &http,
        &contas,
        &sessao_da_dona,
        "o ESTILO instalado",
        |s| ids_ligados(s) == ["seele/estilo"],
    )
    .await;
    let atual = &lido["mods_atuais"];
    assert_eq!(atual["ligados"][0]["versao"], estilo.0.as_str());
    assert_eq!(atual["ligados"][0]["hash"], estilo.1.as_str());
    assert_eq!(atual["ultima_ordem"]["resultado"], "aplicada", "{lido}");
    assert_eq!(
        atual["ultima_ordem"]["assinatura_sha256"],
        sha(ordem["assinatura"].as_str().unwrap().as_bytes())
    );
    assert_eq!(lido.get("mods_pendente"), None, "a pendente foi tratada");
    assert!(
        pasta_do_servidor
            .join("mod-packages")
            .join(&estilo.1)
            .join("mod.json")
            .is_file(),
        "o pacote ficou no cache pelo hash"
    );
    eprintln!("2. o painel vê o ESTILO instalado: {atual}");

    // 3. Remover: o conjunto vazio, com a base de agora.
    let base = atual["identidade"].as_str().unwrap().to_owned();
    let (status, _) = pedir_mods(&http, &contas, &sessao_da_dona, &dona, &id, &[], &base).await;
    assert_eq!(status, 200);
    let lido = ate(
        &controlador,
        &http,
        &contas,
        &sessao_da_dona,
        "o ESTILO removido",
        |s| s.get("mods_pendente").is_none() && ids_ligados(s).is_empty(),
    )
    .await;
    assert_eq!(lido["mods_atuais"]["ultima_ordem"]["resultado"], "aplicada");
    assert_eq!(lido["mods_atuais"]["identidade"], base_vazia.as_str());
    eprintln!("3. o painel vê o ESTILO removido: {}", lido["mods_atuais"]);

    // 4. Outra conta: o servidor não é dela (404), nem com a chave dela, e ela
    // não o vê.
    let (status, _) = pedir_mods(
        &http,
        &contas,
        &sessao_da_bia,
        &bia,
        &id,
        &pedido_do_estilo,
        "",
    )
    .await;
    assert_eq!(status, 404, "a Bia não pede MODs no servidor da Dona");
    assert_eq!(
        meus_servidores(&http, &contas, &sessao_da_bia).await,
        json!([])
    );
    // A Dona mandando uma ordem assinada pela Bia: a chave não é a da sessão.
    let (status, _) = pedir_mods(
        &http,
        &contas,
        &sessao_da_dona,
        &bia,
        &id,
        &pedido_do_estilo,
        "",
    )
    .await;
    assert_eq!(status, 403);
    eprintln!("4. a outra conta é recusada (404 e 403)");

    // 5. O catálogo fora do ar: o seeled de novo, com um proxy morto. O
    // MULTIPLAYER não está no cache, então precisa do catálogo.
    drop(seeled);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _seeled = subir_o_seeled(
        &pasta_do_servidor,
        &dona,
        &[
            ("HTTPS_PROXY", "http://127.0.0.1:1"),
            ("https_proxy", "http://127.0.0.1:1"),
        ],
    )
    .await;
    let (status, ordem) = pedir_mods(
        &http,
        &contas,
        &sessao_da_dona,
        &dona,
        &id,
        &[(
            "seele/multiplayer".to_owned(),
            multiplayer.0.clone(),
            multiplayer.1.clone(),
        )],
        &base_vazia,
    )
    .await;
    assert_eq!(status, 200);
    let lido = ate(
        &controlador,
        &http,
        &contas,
        &sessao_da_dona,
        "a recusa do catálogo fora",
        |s| s["mods_atuais"]["ultima_ordem"]["resultado"] == "recusada",
    )
    .await;
    let ultima = &lido["mods_atuais"]["ultima_ordem"];
    assert_eq!(ultima["motivo"], "catalogo_fora_do_ar", "{lido}");
    assert_eq!(ultima["mod_id"], "seele/multiplayer");
    assert_eq!(
        ultima["assinatura_sha256"],
        sha(ordem["assinatura"].as_str().unwrap().as_bytes())
    );
    assert!(ids_ligados(&lido).is_empty(), "nada mudou");
    assert_eq!(lido.get("mods_pendente"), None);
    assert!(!pasta_do_servidor
        .join("mod-packages")
        .join(&multiplayer.1)
        .exists());
    eprintln!("5. o catálogo fora volta ao painel com o motivo: {ultima}");
}
