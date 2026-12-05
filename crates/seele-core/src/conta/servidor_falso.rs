//! Um serviço HTTP de mentira em `127.0.0.1`, para os testes da resolução de
//! nomes e da credencial Premium: responde a cada caminho o que o teste mandou,
//! e conta os pedidos. Só em teste.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// Um pedido que chegou: o método, o caminho e se trazia sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pedido {
    pub(crate) metodo: String,
    pub(crate) caminho: String,
    pub(crate) com_sessao: bool,
    /// O cabeçalho `Authorization`, como veio.
    pub(crate) autorizacao: Option<String>,
    /// O corpo, como texto.
    pub(crate) corpo: String,
}

/// O status e o corpo que cada caminho responde.
type Respostas = Arc<Mutex<HashMap<String, (u16, Vec<u8>)>>>;

/// O serviço de mentira.
#[derive(Clone)]
pub(crate) struct ServidorFalso {
    pub(crate) url: String,
    respostas: Respostas,
    pedidos: Arc<Mutex<Vec<Pedido>>>,
}

impl ServidorFalso {
    /// Sobe numa porta livre.
    pub(crate) async fn subir() -> Self {
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("uma porta local");
        let url = format!("http://{}", ouvinte.local_addr().expect("o endereço"));
        let servidor = Self {
            url,
            respostas: Arc::default(),
            pedidos: Arc::default(),
        };
        let atende = servidor.clone();
        tokio::spawn(async move {
            while let Ok((mut conexao, _)) = ouvinte.accept().await {
                let atende = atende.clone();
                tokio::spawn(async move {
                    let _ = atende.atender(&mut conexao).await;
                });
            }
        });
        servidor
    }

    /// Responde `corpo` com `status` a `caminho` (de qualquer método).
    pub(crate) fn responder(&self, caminho: &str, status: u16, corpo: &str) {
        self.responder_bytes(caminho, status, corpo.as_bytes());
    }

    /// Responde os bytes `corpo` (uma imagem, por exemplo) com `status` a
    /// `caminho`, de qualquer método.
    pub(crate) fn responder_bytes(&self, caminho: &str, status: u16, corpo: &[u8]) {
        self.respostas
            .lock()
            .expect("a tabela")
            .insert(caminho.to_owned(), (status, corpo.to_vec()));
    }

    /// Os pedidos que chegaram, na ordem.
    pub(crate) fn pedidos(&self) -> Vec<Pedido> {
        self.pedidos.lock().expect("a lista").clone()
    }

    async fn atender(&self, conexao: &mut tokio::net::TcpStream) -> std::io::Result<()> {
        let mut lido = Vec::new();
        let mut pedaco = [0_u8; 4096];
        let fim_do_cabecalho = loop {
            let n = conexao.read(&mut pedaco).await?;
            if n == 0 {
                return Ok(());
            }
            lido.extend_from_slice(pedaco.get(..n).unwrap_or_default());
            if let Some(fim) = lido.windows(4).position(|j| j == b"\r\n\r\n") {
                break fim + 4;
            }
        };
        let cabecalho =
            String::from_utf8_lossy(lido.get(..fim_do_cabecalho).unwrap_or_default()).into_owned();
        let tamanho: usize = cabecalho
            .lines()
            .find_map(|linha| {
                let (nome, valor) = linha.split_once(':')?;
                nome.eq_ignore_ascii_case("content-length")
                    .then(|| valor.trim().parse().ok())?
            })
            .unwrap_or(0);
        while lido.len() < fim_do_cabecalho + tamanho {
            let n = conexao.read(&mut pedaco).await?;
            if n == 0 {
                break;
            }
            lido.extend_from_slice(pedaco.get(..n).unwrap_or_default());
        }
        let mut primeira = cabecalho.lines().next().unwrap_or_default().split(' ');
        let metodo = primeira.next().unwrap_or_default().to_owned();
        let caminho = primeira.next().unwrap_or_default().to_owned();
        let autorizacao = cabecalho.lines().find_map(|linha| {
            let (nome, valor) = linha.split_once(':')?;
            nome.eq_ignore_ascii_case("authorization")
                .then(|| valor.trim().to_owned())
        });
        let corpo =
            String::from_utf8_lossy(lido.get(fim_do_cabecalho..).unwrap_or_default()).into_owned();
        self.pedidos.lock().expect("a lista").push(Pedido {
            metodo,
            caminho: caminho.clone(),
            com_sessao: autorizacao.is_some(),
            autorizacao,
            corpo,
        });
        let (status, corpo) = self
            .respostas
            .lock()
            .expect("a tabela")
            .get(&caminho)
            .cloned()
            .unwrap_or((404, br#"{"erro":"nao_encontrado"}"#.to_vec()));
        let cabeca = format!(
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            corpo.len()
        );
        conexao.write_all(cabeca.as_bytes()).await?;
        conexao.write_all(&corpo).await?;
        conexao.shutdown().await
    }
}
