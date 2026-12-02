//! Uma API HTTP de mentira, em `127.0.0.1`, para os testes da nuvem: responde
//! o roteiro dado, em ordem (a última resposta se repete), e anota cada pedido.
//! Muda, ela aceita a conexão e nunca responde (o prazo estourado).
//!
//! Só nos testes deste crate e de quem liga a feature `api-de-mentira` (o
//! `seele-core`, o `seele-server`). Nunca no produto.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Um pedido como chegou.
#[derive(Debug, Clone, Default)]
pub struct Pedido {
    /// `POST /v1/apps/... HTTP/1.1`.
    pub linha: String,
    /// O valor do cabeçalho `Authorization`.
    pub autorizacao: Option<String>,
    /// O corpo, como texto.
    pub corpo: String,
}

impl Pedido {
    /// O corpo lido como JSON (`Null` quando vazio).
    pub fn json(&self) -> serde_json::Value {
        if self.corpo.is_empty() {
            return serde_json::Value::Null;
        }
        serde_json::from_str(&self.corpo).unwrap()
    }
}

/// A API de mentira: o endereço e os pedidos anotados.
pub struct ApiDeMentira {
    /// A raiz, `http://127.0.0.1:<porta>`.
    pub url: String,
    pedidos: Arc<Mutex<Vec<Pedido>>>,
}

impl ApiDeMentira {
    /// Sobe a API com um roteiro de respostas `(status, corpo)`.
    pub async fn subir(roteiro: Vec<(u16, String)>) -> Self {
        Self::subir_com(Some(roteiro), Duration::ZERO).await
    }

    /// Sobe a API com uma resposta só, repetida, dada depois de `demora` (a
    /// assinatura da Cloudflare, que passa de 5 s).
    pub async fn devagar(status: u16, corpo: &str, demora: Duration) -> Self {
        Self::subir_com(Some(vec![(status, corpo.to_owned())]), demora).await
    }

    /// Sobe a API com uma resposta só, repetida.
    pub async fn sempre(status: u16, corpo: &str) -> Self {
        Self::subir(vec![(status, corpo.to_owned())]).await
    }

    /// Sobe uma API que aceita a conexão, lê o pedido e nunca responde.
    pub async fn muda() -> Self {
        Self::subir_com(None, Duration::ZERO).await
    }

    async fn subir_com(roteiro: Option<Vec<(u16, String)>>, demora: Duration) -> Self {
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endereco = ouvinte.local_addr().unwrap();
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let anotados = Arc::clone(&pedidos);
        tokio::spawn(async move {
            let mut vez = 0_usize;
            let mut presas = Vec::new();
            while let Ok((mut conexao, _)) = ouvinte.accept().await {
                let pedido = ler_pedido(&mut conexao).await;
                anotados.lock().unwrap().push(pedido);
                let Some(roteiro) = roteiro.as_ref() else {
                    // Muda: a conexão fica aberta, sem resposta.
                    presas.push(conexao);
                    continue;
                };
                let (status, corpo) = roteiro
                    .get(vez)
                    .or_else(|| roteiro.last())
                    .cloned()
                    .unwrap_or((500, String::new()));
                vez += 1;
                if !demora.is_zero() {
                    tokio::time::sleep(demora).await;
                }
                let resposta = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corpo}",
                    corpo.len()
                );
                let _ = conexao.write_all(resposta.as_bytes()).await;
                let _ = conexao.shutdown().await;
            }
        });
        Self {
            url: format!("http://{endereco}"),
            pedidos,
        }
    }

    /// Os pedidos que chegaram até agora.
    pub fn pedidos(&self) -> Vec<Pedido> {
        self.pedidos.lock().unwrap().clone()
    }
}

async fn ler_pedido(conexao: &mut tokio::net::TcpStream) -> Pedido {
    let mut lido = Vec::new();
    let mut pedaco = [0_u8; 4096];
    let (cabeca, mut resto) = loop {
        let n = conexao.read(&mut pedaco).await.unwrap_or(0);
        if n == 0 {
            break (String::new(), Vec::new());
        }
        lido.extend_from_slice(&pedaco[..n]);
        if let Some(fim) = lido.windows(4).position(|j| j == b"\r\n\r\n") {
            break (
                String::from_utf8_lossy(&lido[..fim]).into_owned(),
                lido[fim + 4..].to_vec(),
            );
        }
    };
    let cabecalho = |procurado: &str| {
        cabeca.lines().find_map(|l| {
            let (nome, valor) = l.split_once(':')?;
            nome.eq_ignore_ascii_case(procurado)
                .then(|| valor.trim().to_owned())
        })
    };
    let tamanho = cabecalho("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    while resto.len() < tamanho {
        let n = conexao.read(&mut pedaco).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        resto.extend_from_slice(&pedaco[..n]);
    }
    Pedido {
        linha: cabeca.lines().next().unwrap_or_default().to_owned(),
        autorizacao: cabecalho("authorization"),
        corpo: String::from_utf8_lossy(&resto).into_owned(),
    }
}
