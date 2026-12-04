//! **O modo de entrar de um servidor da frota do SEELE**, pelo `seeled` de
//! verdade.
//!
//! O agente da frota prepara o banco de um servidor novo com subcomandos, antes
//! da primeira subida e na mesma ordem daqui (`seele_frota::agente::executor`):
//! `seeled anexos`, o modo de entrar e `seeled convite --dono`. O modo é um dos
//! dois do HOSPEDAR do PC:
//!
//! - **portão** («Com a sua aprovação»): `seeled portaria ligar`;
//! - **senha**: `seeled senha --phc-stdin`, com o hash Argon2id que o app
//!   calculou (`admissao::hash_da_senha`) na entrada padrão, e `seeled
//!   portaria desligar`.
//!
//! O que este arquivo prende: **o dono, que entra pelo convite de dono, não
//! fica preso na portaria nem precisa da senha**, nem na primeira entrada nem
//! nas voltas; quem não é o dono passa pelo modo pedido; o hash não aparece em
//! saída nenhuma, e um hash torto ou caro demais é recusado sem ser repetido.
//!
//! O servidor sobe em processo como a unidade da frota o sobe: cego e com o
//! `--proprietario` do dono. Os pares são crus, como em
//! `dono_num_servidor_com_senha.rs`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::io::Write as _;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::cego::{self, ChaveDeEnvelope};
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};

mod comum;

/// A semente da chave de quem pediu o servidor à frota.
const DONO: u8 = 1;
/// A semente de quem chega sem ser o dono.
const ESTRANHA: u8 = 7;

const SENHA: &str = "terceiro impacto";

#[derive(Debug, PartialEq, Eq)]
enum Desfecho {
    Entrou,
    Barrado(DisconnectReason),
}

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(
        &SigningKey::from_bytes(&[semente; 32])
            .verifying_key()
            .to_bytes(),
    )
}

/// O material de chave que o app nativo publica num servidor cego.
fn material(semente: u8) -> Vec<u8> {
    let publica = ChaveDeEnvelope::da_semente(&[semente; 32]).publica();
    let assinatura = SigningKey::from_bytes(&[semente; 32]).sign(&cego::o_que_se_assina(&publica));
    cego::material(&publica, &assinatura.to_bytes())
}

fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

/// Roda o `seeled` de verdade no banco da pasta, com `entrada` na entrada
/// padrão.
fn seeled(pasta: &Path, argumentos: &[&str], entrada: Option<&str>) -> std::process::Output {
    let mut filho = std::process::Command::new(env!("CARGO_BIN_EXE_seeled"))
        .args(argumentos)
        .env("SEELE_DB", pasta.join("seele.db"))
        .env(seele_server::alcance::encontro::VARIAVEL, "nao")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("rodar o seeled");
    let mut tubo = filho.stdin.take().unwrap();
    if let Some(entrada) = entrada {
        tubo.write_all(entrada.as_bytes()).unwrap();
    }
    drop(tubo);
    filho.wait_with_output().unwrap()
}

fn texto(saida: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&saida.stdout),
        String::from_utf8_lossy(&saida.stderr)
    )
}

fn seeled_ok(pasta: &Path, argumentos: &[&str], entrada: Option<&str>) -> String {
    let saida = seeled(pasta, argumentos, entrada);
    assert!(
        saida.status.success(),
        "seeled {argumentos:?} falhou: {}",
        texto(&saida)
    );
    texto(&saida)
}

/// O token de um link `seele://…` da saída do `seeled convite`.
fn token_da_saida(saida: &str) -> String {
    let link = saida
        .lines()
        .find_map(|linha| linha.strip_prefix("  seele://"))
        .expect("a linha `  seele://...` que o agente lê");
    seele_proto::uri::analisar(&format!("seele://{link}"))
        .expect("o link analisa")
        .token
        .expect("o link leva o token")
}

/// O modo de entrar, como o agente o aplica (`executor::passos_da_porta`).
enum Modo {
    Portao,
    Senha(String),
}

/// Prepara o banco como o agente da frota, na mesma ordem, e devolve o token
/// do convite de dono e o de um convite comum (de quem o dono chamaria).
fn preparar_como_a_frota(pasta: &Path, modo: &Modo) -> (String, String) {
    seeled_ok(pasta, &["anexos", "1G"], None);
    match modo {
        Modo::Portao => {
            let saida = seeled_ok(pasta, &["portaria", "ligar"], None);
            assert!(saida.contains("portaria ligada"), "{saida}");
        }
        Modo::Senha(phc) => {
            let saida = seeled_ok(pasta, &["senha", "--phc-stdin"], Some(&format!("{phc}\n")));
            assert!(saida.contains("senha definida"), "{saida}");
            assert!(
                !saida.contains(phc.as_str()),
                "o hash foi impresso: {saida}"
            );
            seeled_ok(pasta, &["portaria", "desligar"], None);
        }
    }
    let dono = token_da_saida(&seeled_ok(
        pasta,
        &[
            "convite",
            "--dono",
            "--endereco",
            "203.0.113.7:8400",
            "Casa",
        ],
        None,
    ));
    let comum = token_da_saida(&seeled_ok(pasta, &["convite", "Bia"], None));
    (dono, comum)
}

/// Sobe o servidor como a unidade da frota: cego e com o `--proprietario`.
async fn subir(pasta: &Path) -> (SocketAddr, Arc<Daemon>) {
    sem_degrau_4();
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(impressao(DONO)),
        cego: true,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("subir"));
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    (endereco, daemon)
}

/// Um aperto de mão inteiro, com a chave desta semente e este segredo.
async fn tentar(endereco: SocketAddr, semente: u8, segredo: Option<&str>) -> Result<Desfecho> {
    let comum::Ligado {
        ponta: _ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await?;
    let chave = SigningKey::from_bytes(&[semente; 32]);
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa: seele_proto::FAIXA,
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: segredo.map(str::to_owned),
            material_e2ee: Some(material(semente)),
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    loop {
        match frame::read::<ServerMessage>(&mut recebe).await? {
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
            ServerMessage::Session { .. } => return Ok(Desfecho::Entrou),
            ServerMessage::Disconnecting { reason } => return Ok(Desfecho::Barrado(reason)),
            _ => {}
        }
    }
}

async fn desfecho(endereco: SocketAddr, semente: u8, segredo: Option<&str>) -> Desfecho {
    tokio::time::timeout(Duration::from_secs(20), tentar(endereco, semente, segredo))
        .await
        .expect("a tentativa teve resposta dentro do prazo")
        .expect("o aperto de mão terminou")
}

fn configuracao(pasta: &Path, chave: &str) -> Option<String> {
    use rusqlite::OptionalExtension as _;
    rusqlite::Connection::open(pasta.join("seele.db"))
        .unwrap()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            [chave],
            |l| l.get(0),
        )
        .optional()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_portao_o_dono_entra_pelo_convite_e_quem_chega_espera() {
    let pasta = tempfile::tempdir().unwrap();
    let (dono, comum) = preparar_como_a_frota(pasta.path(), &Modo::Portao);
    assert_eq!(
        configuracao(pasta.path(), "portaria").as_deref(),
        Some("ligada")
    );
    assert_eq!(configuracao(pasta.path(), "senha_server"), None);
    assert!(seeled_ok(pasta.path(), &["portaria"], None).contains("portaria ligada"));
    let (endereco, _daemon) = subir(pasta.path()).await;

    assert_eq!(
        desfecho(endereco, DONO, Some(&dono)).await,
        Desfecho::Entrou,
        "o dono ficou preso na portaria com o convite de dono"
    );
    // E nas voltas, sem segredo nenhum (o app não reenvia o convite gasto).
    assert_eq!(
        desfecho(endereco, DONO, None).await,
        Desfecho::Entrou,
        "o dono não voltou à própria casa"
    );
    // Quem o dono chama pelo convite comum espera a aprovação dele.
    assert_eq!(
        desfecho(endereco, ESTRANHA, Some(&comum)).await,
        Desfecho::Barrado(DisconnectReason::AdmissionPending),
        "no portão, quem chega pelo convite comum entrou sem aprovação"
    );
    // Sem convite, ninguém passa.
    assert_ne!(desfecho(endereco, 9, None).await, Desfecho::Entrou);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn com_senha_o_dono_entra_sem_ela_e_os_outros_so_com_ela() {
    let pasta = tempfile::tempdir().unwrap();
    // O hash que o app calcula, com a mesma função com que o servidor grava.
    let phc = seele_server::admissao::hash_da_senha(SENHA).unwrap();
    assert!(seele_server::admissao::phc_que_serve(&phc));
    let (dono, _comum) = preparar_como_a_frota(pasta.path(), &Modo::Senha(phc.clone()));
    assert_eq!(
        configuracao(pasta.path(), "senha_server").as_deref(),
        Some(phc.as_str()),
        "o banco não guardou o hash que o app mandou"
    );
    assert_eq!(
        configuracao(pasta.path(), "portaria").as_deref(),
        Some("desligada")
    );
    let (endereco, _daemon) = subir(pasta.path()).await;

    assert_eq!(
        desfecho(endereco, DONO, Some(&dono)).await,
        Desfecho::Entrou,
        "o dono precisou da senha com o convite de dono"
    );
    assert_eq!(
        desfecho(endereco, DONO, None).await,
        Desfecho::Entrou,
        "o dono teve de digitar a senha da própria casa na volta"
    );
    assert_eq!(
        desfecho(endereco, ESTRANHA, None).await,
        Desfecho::Barrado(DisconnectReason::CredentialRejected),
        "sem a senha, alguém passou"
    );
    assert_eq!(
        desfecho(endereco, ESTRANHA, Some("terceiro impact0")).await,
        Desfecho::Barrado(DisconnectReason::CredentialRejected),
        "a senha errada passou"
    );
    // Com a senha, entra direto: a portaria está desligada.
    assert_eq!(
        desfecho(endereco, ESTRANHA, Some(SENHA)).await,
        Desfecho::Entrou,
        "a senha certa (gravada como hash do app) não entrou"
    );
}

#[test]
fn o_hash_torto_ou_caro_e_recusado_sem_ser_repetido() {
    let pasta = tempfile::tempdir().unwrap();
    let bom = seele_server::admissao::hash_da_senha(SENHA).unwrap();
    // Os mesmos sal e hash, com 4 GiB de memória: travaria a máquina a cada
    // senha conferida.
    let caro = bom.replacen("m=19456", "m=4194304", 1);
    let argon2i = bom.replacen("$argon2id$", "$argon2i$", 1);
    for torto in ["a senha em claro".to_owned(), String::new(), caro, argon2i] {
        let saida = seeled(pasta.path(), &["senha", "--phc-stdin"], Some(&torto));
        assert!(!saida.status.success(), "aceitou «{torto}»");
        let dito = texto(&saida);
        assert!(
            torto.is_empty() || !dito.contains(torto.as_str()),
            "a recusa repetiu o que veio: {dito}"
        );
        assert_eq!(configuracao(pasta.path(), "senha_server"), None);
    }
    // Entrada grande demais: recusada antes de ler o resto.
    let enorme = "a".repeat(64 * 1024);
    assert!(
        !seeled(pasta.path(), &["senha", "--phc-stdin"], Some(&enorme))
            .status
            .success()
    );
    // A portaria: mostrar, nunca decidida, e um pedido que não existe.
    assert!(seeled_ok(pasta.path(), &["portaria"], None).contains("nunca decidida"));
    assert!(!seeled(pasta.path(), &["portaria", "talvez"], None)
        .status
        .success());
    seeled_ok(pasta.path(), &["portaria", "desligar"], None);
    assert!(seeled_ok(pasta.path(), &["portaria"], None).contains("portaria desligada"));
}
