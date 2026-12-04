//! O executável `seele-contas`: sobe, atende, entrega a fila de e-mail sozinho
//! e recusa uma configuração errada.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Processo(Child);

impl Drop for Processo {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn post(endereco: &str, caminho: &str, corpo: &str) -> (u16, String) {
    let mut conexao = TcpStream::connect(endereco).unwrap();
    write!(
        conexao,
        "POST {caminho} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{corpo}",
        corpo.len()
    )
    .unwrap();
    let mut texto = String::new();
    conexao.read_to_string(&mut texto).unwrap();
    let (cabeca, corpo) = texto.split_once("\r\n\r\n").unwrap();
    (
        cabeca.split(' ').nth(1).unwrap().parse().unwrap(),
        corpo.to_owned(),
    )
}

#[test]
fn sobe_atende_e_entrega_o_correio_no_modo_registrar() {
    let pasta = tempfile::tempdir().unwrap();
    let log = pasta.path().join("correio.log");
    let mut filho = Command::new(env!("CARGO_BIN_EXE_seele-contas"))
        .args(["--banco"])
        .arg(pasta.path().join("contas.db"))
        .args(["--escuta", "127.0.0.1:0"])
        .args(["--url-publica", "https://contas.exemplo"])
        .args(["--correio", "registrar"])
        .arg("--registro")
        .arg(&log)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let saida = BufReader::new(filho.stderr.take().unwrap());
    let _processo = Processo(filho);
    // A primeira linha diz onde ele está ouvindo.
    let mut endereco = None;
    for linha in saida.lines() {
        let linha = linha.unwrap();
        if let Some(resto) = linha.split("ouvindo em ").nth(1) {
            endereco = Some(resto.trim().to_owned());
            break;
        }
    }
    let endereco = endereco.expect("a linha «ouvindo em …»");

    let (status, corpo) = post(&endereco, "/v1/desafio", "{}");
    assert_eq!(status, 200, "{corpo}");

    // Uma conta criada põe um e-mail na fila, e o entregador do binário o
    // escreve no registro sem ninguém pedir.
    let desafio: serde_json::Value = serde_json::from_str(&corpo).unwrap();
    let desafio = desafio["desafio"].as_str().unwrap();
    let pedido = criar(desafio);
    let (status, corpo) = post(&endereco, "/v1/contas", &pedido);
    assert_eq!(status, 201, "{corpo}");
    let limite = Instant::now() + Duration::from_secs(20);
    loop {
        let texto = std::fs::read_to_string(&log).unwrap_or_default();
        if texto.contains("https://contas.exemplo/confirmar?token=") {
            break;
        }
        assert!(Instant::now() < limite, "o e-mail não chegou ao registro");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn criar(desafio: &str) -> String {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use ed25519_dalek::Signer as _;
    use sha2::Digest as _;
    let chave = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
    let b = |x: &[u8]| URL_SAFE_NO_PAD.encode(x);
    let (pk, email, sal, auth, cofre) = (
        b(chave.verifying_key().as_bytes()),
        "ana@exemplo.com".to_owned(),
        b(&[1; 16]),
        b(&[2; 32]),
        b(&[3; 40]),
    );
    let corpo = format!("{pk}\n{email}\n{sal}\n{auth}\n{cofre}\n");
    let resumo: String = sha2::Sha256::digest(corpo.as_bytes())
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect();
    let mensagem = format!("SEELE-CONTA-v1\ncriar-conta\n{desafio}\n{resumo}");
    let assinatura = b(&chave.sign(mensagem.as_bytes()).to_bytes());
    serde_json::json!({
        "chave_publica": pk, "email": email, "sal": sal, "hash_auth_cliente": auth,
        "cofre": cofre, "desafio": desafio, "assinatura": assinatura,
    })
    .to_string()
}

#[test]
fn recusa_configuracao_incompleta() {
    let pasta = tempfile::tempdir().unwrap();
    for argumentos in [
        // Sem a URL pública não há link de confirmação.
        vec!["--escuta", "127.0.0.1:0", "--correio", "registrar"],
        // SMTP sem TLS para fora da máquina.
        vec![
            "--escuta",
            "127.0.0.1:0",
            "--url-publica",
            "https://c.exemplo",
            "--correio",
            "smtp",
            "--smtp-host",
            "smtp.exemplo.com",
            "--smtp-modo",
            "local",
            "--smtp-remetente",
            "c@exemplo.com",
        ],
        // Correio desconhecido.
        vec![
            "--escuta",
            "127.0.0.1:0",
            "--url-publica",
            "https://c.exemplo",
            "--correio",
            "pombo",
        ],
    ] {
        let saida = Command::new(env!("CARGO_BIN_EXE_seele-contas"))
            .arg("--banco")
            .arg(pasta.path().join("contas.db"))
            .args(&argumentos)
            .output()
            .unwrap();
        assert!(!saida.status.success(), "{argumentos:?} devia falhar");
    }
}

#[test]
fn ajuda_sai_com_sucesso() {
    let saida = Command::new(env!("CARGO_BIN_EXE_seele-contas"))
        .arg("--ajuda")
        .output()
        .unwrap();
    assert!(saida.status.success());
    assert!(String::from_utf8_lossy(&saida.stdout).contains("--correio"));
}

/// Um pedido cru com cabeçalhos, e a cabeça da resposta em minúsculas.
fn pedir_com_origem(
    endereco: &str,
    metodo: &str,
    caminho: &str,
    origem: &str,
    extra: &str,
    corpo: &str,
) -> (u16, String) {
    let mut conexao = TcpStream::connect(endereco).unwrap();
    write!(
        conexao,
        "{metodo} {caminho} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nOrigin: {origem}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{corpo}",
        corpo.len()
    )
    .unwrap();
    let mut texto = String::new();
    conexao.read_to_string(&mut texto).unwrap();
    let (cabeca, _) = texto.split_once("\r\n\r\n").unwrap();
    (
        cabeca.split(' ').nth(1).unwrap().parse().unwrap(),
        cabeca.to_ascii_lowercase(),
    )
}

/// A origem da página do navegador, lida do `uri.rs` (a
/// `seele_proto::uri::ORIGEM_DO_NAVEGADOR`) em vez de escrita aqui: o guarda
/// `a_origem_do_web_app_e_escrita_num_lugar_so` recusa uma segunda cópia.
fn origem_do_navegador() -> String {
    let uri = include_str!("../../seele-proto/src/uri.rs");
    let marca = "pub const ORIGEM_DO_NAVEGADOR: &str = \"";
    let resto = &uri[uri.find(marca).expect("a ORIGEM_DO_NAVEGADOR no uri.rs") + marca.len()..];
    format!(
        "https://{}",
        &resto[..resto.find('"').expect("o fim da constante")]
    )
}

/// **As duas origens da implantação** (`docs/implantar-contas.md`): a página
/// do navegador (a `ORIGEM_DO_NAVEGADOR` do `uri.rs`, que entra) e, desde 03/12/2026, a página
/// de criar conta do site (`https://get.seele.sh/conta/`, acréscimo à decisão
/// F), cada uma com o seu `--origem`. A de criar chama `POST /v1/desafio`,
/// `POST /v1/contas` e `POST /v1/confirmar` de outra origem: a prévia `OPTIONS`
/// e a resposta levam o `Access-Control-Allow-Origin` dela. Uma origem que só
/// começa igual (`https://get.seele.sh.malvado.exemplo`) não leva.
#[test]
fn as_duas_origens_da_implantacao_ganham_cors_para_criar_a_conta() {
    let pasta = tempfile::tempdir().unwrap();
    let mut filho = Command::new(env!("CARGO_BIN_EXE_seele-contas"))
        .args(["--banco"])
        .arg(pasta.path().join("contas.db"))
        .args(["--escuta", "127.0.0.1:0"])
        .args(["--url-publica", "https://contas.exemplo"])
        .args(["--origem", &origem_do_navegador()])
        .args(["--origem", "https://get.seele.sh"])
        .args(["--correio", "registrar"])
        .arg("--registro")
        .arg(pasta.path().join("correio.log"))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let saida = BufReader::new(filho.stderr.take().unwrap());
    let _processo = Processo(filho);
    let endereco = saida
        .lines()
        .map(Result::unwrap)
        .find_map(|linha| {
            linha
                .split("ouvindo em ")
                .nth(1)
                .map(|r| r.trim().to_owned())
        })
        .expect("a linha «ouvindo em …»");

    let previa =
        "Access-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: content-type\r\n";
    for origem in ["https://get.seele.sh".to_owned(), origem_do_navegador()] {
        let origem = origem.as_str();
        for caminho in [
            "/v1/desafio",
            "/v1/contas",
            "/v1/confirmar",
            "/v1/sal",
            "/v1/entrar",
        ] {
            let (status, cabeca) =
                pedir_com_origem(&endereco, "OPTIONS", caminho, origem, previa, "");
            assert_eq!(status, 204, "{origem} {caminho}: {cabeca}");
            assert!(
                cabeca.contains(&format!("access-control-allow-origin: {origem}\r\n")),
                "{origem} {caminho}: {cabeca}"
            );
            assert!(
                cabeca.contains("access-control-allow-headers: authorization, content-type"),
                "{cabeca}"
            );
            assert!(
                cabeca.contains("access-control-allow-methods:") && cabeca.contains("post"),
                "{cabeca}"
            );
        }
    }

    // O pedido de verdade, de get.seele.sh: o desafio e a conta criada.
    let (status, cabeca) = pedir_com_origem(
        &endereco,
        "POST",
        "/v1/desafio",
        "https://get.seele.sh",
        "",
        "{}",
    );
    assert_eq!(status, 200);
    assert!(
        cabeca.contains("access-control-allow-origin: https://get.seele.sh\r\n"),
        "{cabeca}"
    );
    let (_, corpo) = post(&endereco, "/v1/desafio", "{}");
    let desafio: serde_json::Value = serde_json::from_str(&corpo).unwrap();
    let pedido = criar(desafio["desafio"].as_str().unwrap());
    let (status, cabeca) = pedir_com_origem(
        &endereco,
        "POST",
        "/v1/contas",
        "https://get.seele.sh",
        "",
        &pedido,
    );
    assert_eq!(status, 201, "{cabeca}");
    assert!(
        cabeca.contains("access-control-allow-origin: https://get.seele.sh\r\n"),
        "{cabeca}"
    );

    // Parecida não é igual.
    for intrusa in [
        "https://get.seele.sh.malvado.exemplo",
        "http://get.seele.sh",
        "https://get.seele.sh/",
    ] {
        let (_, cabeca) = pedir_com_origem(&endereco, "OPTIONS", "/v1/contas", intrusa, previa, "");
        assert!(
            !cabeca.contains("access-control-allow-origin"),
            "{intrusa}: {cabeca}"
        );
    }
}
