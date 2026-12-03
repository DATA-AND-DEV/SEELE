//! O envio por SMTP, contra um servidor SMTP de teste: sem TLS (só local),
//! STARTTLS e TLS implícito, com um certificado de uma raiz de teste.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use seele_contas::{Correio, Mensagem, ModoTls, Smtp};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::rustls;

/// O que o servidor de teste viu.
#[derive(Debug, Default, Clone)]
struct Visto {
    comandos: Vec<String>,
    dados: String,
    tls: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Jeito {
    Simples,
    ComStartTls,
    Implicito,
    /// Anuncia sem STARTTLS: o cliente que exige TLS tem de desistir.
    SemAnunciarStartTls,
    /// Recusa o destinatário.
    RecusaRcpt,
}

struct Certificado {
    der: Vec<u8>,
    chave: Vec<u8>,
}

fn certificado() -> Certificado {
    let gerado = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    Certificado {
        der: gerado.cert.der().to_vec(),
        chave: gerado.signing_key.serialize_der(),
    }
}

fn aceitador(cert: &Certificado) -> tokio_rustls::TlsAcceptor {
    let provedor = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provedor)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(cert.der.clone())],
            rustls::pki_types::PrivateKeyDer::Pkcs8(cert.chave.clone().into()),
        )
        .unwrap();
    tokio_rustls::TlsAcceptor::from(Arc::new(config))
}

async fn conversar<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    jeito: Jeito,
    visto: &Arc<Mutex<Visto>>,
    ja_tls: bool,
) -> Option<S> {
    let mut leitor = BufReader::new(stream);
    if !ja_tls || jeito == Jeito::Implicito {
        leitor
            .get_mut()
            .write_all(b"220 teste ESMTP\r\n")
            .await
            .ok()?;
    }
    let mut linha = String::new();
    loop {
        linha.clear();
        if leitor.read_line(&mut linha).await.ok()? == 0 {
            return None;
        }
        let comando = linha.trim_end().to_owned();
        visto.lock().unwrap().comandos.push(comando.clone());
        let maiusculo = comando.to_uppercase();
        let resposta: &[u8] = if maiusculo.starts_with("EHLO") {
            if matches!(jeito, Jeito::ComStartTls | Jeito::RecusaRcpt) && !ja_tls {
                b"250-teste\r\n250-STARTTLS\r\n250 AUTH PLAIN\r\n"
            } else {
                b"250-teste\r\n250 AUTH PLAIN\r\n"
            }
        } else if maiusculo == "STARTTLS" {
            leitor.get_mut().write_all(b"220 vai\r\n").await.ok()?;
            return Some(leitor.into_inner());
        } else if maiusculo.starts_with("AUTH PLAIN") {
            b"235 ok\r\n"
        } else if maiusculo.starts_with("MAIL FROM") {
            b"250 ok\r\n"
        } else if maiusculo.starts_with("RCPT TO") {
            if jeito == Jeito::RecusaRcpt {
                b"550 nao conheco\r\n"
            } else {
                b"250 ok\r\n"
            }
        } else if maiusculo == "DATA" {
            leitor.get_mut().write_all(b"354 manda\r\n").await.ok()?;
            let mut dados = String::new();
            loop {
                linha.clear();
                leitor.read_line(&mut linha).await.ok()?;
                if linha == ".\r\n" {
                    break;
                }
                // O inverso do «dot-stuffing» (RFC 5321 §4.5.2).
                dados.push_str(linha.strip_prefix('.').unwrap_or(&linha));
            }
            visto.lock().unwrap().dados = dados;
            b"250 aceito\r\n"
        } else if maiusculo == "QUIT" {
            leitor.get_mut().write_all(b"221 tchau\r\n").await.ok()?;
            return None;
        } else {
            b"500 hein\r\n"
        };
        leitor.get_mut().write_all(resposta).await.ok()?;
    }
}

/// Sobe um servidor SMTP de teste para uma conexão. Devolve a porta e o que
/// ele viu.
async fn servidor(jeito: Jeito, cert: &Certificado) -> (u16, Arc<Mutex<Visto>>) {
    let ouvinte = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    let visto = Arc::new(Mutex::new(Visto::default()));
    let aceitador = aceitador(cert);
    let visto_dentro = visto.clone();
    tokio::spawn(async move {
        let (conexao, _) = ouvinte.accept().await.unwrap();
        let visto = visto_dentro;
        if jeito == Jeito::Implicito {
            let tls = aceitador.accept(conexao).await.unwrap();
            visto.lock().unwrap().tls = true;
            conversar(tls, jeito, &visto, true).await;
        } else if let Some(conexao) = conversar(conexao, jeito, &visto, false).await {
            let tls = aceitador.accept(conexao).await.unwrap();
            visto.lock().unwrap().tls = true;
            conversar(tls, jeito, &visto, true).await;
        }
    });
    (porta, visto)
}

fn mensagem() -> Mensagem {
    Mensagem {
        para: "ana@exemplo.com".to_owned(),
        assunto: "Alguém tentou criar uma conta SEELE com seu e-mail".to_owned(),
        corpo: "Olá!\n.linha que começa com ponto\nFim.\n".to_owned(),
        html: Some("<p>Olá!</p>\n.<b>ponto</b> = sinal\n".to_owned()),
    }
}

fn smtp(porta: u16, modo: ModoTls, cert: &Certificado) -> Smtp {
    Smtp::novo(
        "localhost",
        porta,
        modo,
        "contas@seele.exemplo",
        Some(("usuario".to_owned(), "segredo".to_owned())),
    )
    .unwrap()
    .com_raizes(vec![cert.der.clone()])
    .unwrap()
}

/// O inverso do quoted-printable.
fn decodificar_qp(texto: &str) -> String {
    let junto = texto.replace("=\r\n", "");
    let bytes = junto.as_bytes();
    let mut saida = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
            saida.push(u8::from_str_radix(hex, 16).unwrap());
            i += 3;
        } else {
            saida.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(saida).unwrap()
}

/// As duas partes (texto, HTML) decodificadas do que chegou no DATA.
fn partes_recebidas(dados: &str) -> Vec<(String, String)> {
    let (cabeca, corpo) = dados.split_once("\r\n\r\n").unwrap();
    let fronteira = cabeca
        .split_once("boundary=\"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0;
    let fim = format!("--{fronteira}--\r\n");
    assert!(corpo.ends_with(&fim));
    corpo
        .strip_suffix(&fim)
        .unwrap()
        .split(&format!("--{fronteira}\r\n"))
        .skip(1)
        .map(|parte| {
            let (cabecalhos, conteudo) = parte.split_once("\r\n\r\n").unwrap();
            assert!(cabecalhos.contains("Content-Transfer-Encoding: quoted-printable"));
            (cabecalhos.to_owned(), decodificar_qp(conteudo))
        })
        .collect()
}

#[tokio::test]
async fn starttls_autentica_e_entrega_a_mensagem_inteira() {
    let cert = certificado();
    let (porta, visto) = servidor(Jeito::ComStartTls, &cert).await;

    smtp(porta, ModoTls::StartTls, &cert)
        .enviar(&mensagem())
        .await
        .unwrap();

    let visto = visto.lock().unwrap().clone();
    assert!(visto.tls);
    let comandos = visto.comandos.join("\n");
    assert!(comandos.contains("STARTTLS"));
    let plain = STANDARD.encode(b"\0usuario\0segredo");
    assert!(comandos.contains(&format!("AUTH PLAIN {plain}")));
    // A senha só passa depois do TLS: o AUTH vem depois do STARTTLS.
    assert!(comandos.find("STARTTLS").unwrap() < comandos.find("AUTH").unwrap());
    assert!(comandos.contains("MAIL FROM:<contas@seele.exemplo>"));
    assert!(comandos.contains("RCPT TO:<ana@exemplo.com>"));
    let dados = &visto.dados;
    assert!(dados.is_ascii());
    assert!(dados.lines().all(|l| l.len() <= 998));
    assert!(dados.contains("From: SEELE <contas@seele.exemplo>\r\n"));
    assert!(dados.contains("To: ana@exemplo.com\r\n"));
    assert!(dados.contains("Reply-To: contact@seele.sh\r\n"));
    assert!(dados.contains("Auto-Submitted: auto-generated\r\n"));
    assert!(!dados.to_lowercase().contains("list-unsubscribe"));
    // O assunto (51 bytes) em duas palavras do RFC 2047, numa linha dobrada.
    let (um, dois) = "Alguém tentou criar uma conta SEELE com seu e-mail".split_at(45);
    assert!(dados.contains(&format!(
        "Subject: =?UTF-8?B?{}?=\r\n =?UTF-8?B?{}?=\r\n",
        STANDARD.encode(um),
        STANDARD.encode(dois)
    )));
    assert!(dados.contains("MIME-Version: 1.0\r\n"));
    assert!(dados.contains("Content-Type: multipart/alternative; boundary=\"=_seele_"));
    assert!(dados.contains("Date: "));
    assert!(dados.contains("Message-ID: <"));
    assert!(dados.contains("@seele.exemplo>\r\n"));
    let partes = partes_recebidas(dados);
    assert_eq!(partes.len(), 2);
    assert!(partes[0]
        .0
        .contains("Content-Type: text/plain; charset=utf-8"));
    assert_eq!(
        partes[0].1,
        "Olá!\r\n.linha que começa com ponto\r\nFim.\r\n"
    );
    assert!(partes[1]
        .0
        .contains("Content-Type: text/html; charset=utf-8"));
    assert_eq!(partes[1].1, "<p>Olá!</p>\r\n.<b>ponto</b> = sinal\r\n");
}

#[tokio::test]
async fn o_endereco_de_resposta_muda_ou_some() {
    let cert = certificado();
    let (porta, visto) = servidor(Jeito::ComStartTls, &cert).await;
    smtp(porta, ModoTls::StartTls, &cert)
        .com_responder_para(Some("suporte@seele.exemplo"))
        .unwrap()
        .enviar(&mensagem())
        .await
        .unwrap();
    assert!(visto
        .lock()
        .unwrap()
        .dados
        .contains("Reply-To: suporte@seele.exemplo\r\n"));

    let (porta, visto) = servidor(Jeito::ComStartTls, &cert).await;
    smtp(porta, ModoTls::StartTls, &cert)
        .com_responder_para(None)
        .unwrap()
        .enviar(&mensagem())
        .await
        .unwrap();
    assert!(!visto.lock().unwrap().dados.contains("Reply-To"));

    assert!(smtp(1, ModoTls::StartTls, &cert)
        .com_responder_para(Some("a@b.c\r\nBcc: todos@exemplo.com"))
        .is_err());
    assert!(Smtp::novo(
        "localhost",
        1,
        ModoTls::StartTls,
        "x@y.z>, outro@exemplo.com",
        None
    )
    .is_err());
}

#[tokio::test]
async fn tls_implicito_entrega() {
    let cert = certificado();
    let (porta, visto) = servidor(Jeito::Implicito, &cert).await;

    smtp(porta, ModoTls::Implicito, &cert)
        .enviar(&mensagem())
        .await
        .unwrap();

    let visto = visto.lock().unwrap().clone();
    assert!(visto.tls);
    assert!(!visto.dados.is_empty());
}

#[tokio::test]
async fn sem_tls_so_vale_para_um_smtp_local_e_entrega() {
    let cert = certificado();
    let (porta, visto) = servidor(Jeito::Simples, &cert).await;

    Smtp::novo(
        "127.0.0.1",
        porta,
        ModoTls::SemTlsLocal,
        "contas@seele.exemplo",
        None,
    )
    .unwrap()
    .enviar(&mensagem())
    .await
    .unwrap();

    let visto = visto.lock().unwrap().clone();
    assert!(!visto.tls);
    assert!(!visto.comandos.iter().any(|c| c.starts_with("AUTH")));
    assert!(!visto.dados.is_empty());
    assert!(Smtp::novo(
        "smtp.exemplo.com",
        25,
        ModoTls::SemTlsLocal,
        "contas@seele.exemplo",
        None
    )
    .is_err());
}

#[tokio::test]
async fn starttls_exigido_e_nao_anunciado_desiste_sem_mandar_a_senha() {
    let cert = certificado();
    let (porta, visto) = servidor(Jeito::SemAnunciarStartTls, &cert).await;

    let resultado = smtp(porta, ModoTls::StartTls, &cert)
        .enviar(&mensagem())
        .await;

    assert!(resultado.is_err());
    let visto = visto.lock().unwrap().clone();
    assert!(!visto.comandos.iter().any(|c| c.starts_with("AUTH")));
    assert!(visto.dados.is_empty());
}

#[tokio::test]
async fn um_certificado_de_outra_raiz_e_recusado() {
    let cert = certificado();
    let outro = certificado();
    let (porta, visto) = servidor(Jeito::Implicito, &cert).await;

    let resultado = smtp(porta, ModoTls::Implicito, &outro)
        .enviar(&mensagem())
        .await;

    assert!(resultado.is_err());
    assert!(visto.lock().unwrap().dados.is_empty());
}

#[tokio::test]
async fn destinatario_recusado_e_erro() {
    let cert = certificado();
    let (porta, _) = servidor(Jeito::RecusaRcpt, &cert).await;

    let resultado = smtp(porta, ModoTls::StartTls, &cert)
        .enviar(&mensagem())
        .await;

    assert!(resultado.unwrap_err().contains("550"));
}

#[tokio::test]
async fn um_destinatario_com_quebra_de_linha_e_recusado_antes_de_conectar() {
    let cert = certificado();
    let mut ruim = mensagem();
    ruim.para = "ana@exemplo.com\r\nRCPT TO:<todos@exemplo.com>".to_owned();
    let resultado = smtp(1, ModoTls::StartTls, &cert).enviar(&ruim).await;
    assert!(resultado.is_err());
}
