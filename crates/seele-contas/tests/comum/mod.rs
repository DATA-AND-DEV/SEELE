//! O que os testes de integração do serviço de contas têm em comum: um serviço
//! de verdade numa porta local, um banco numa pasta temporária, um relógio que
//! o teste anda e um cliente HTTP/1.1 cru (o contrato é HTTP, então o teste fala
//! HTTP, e não chama as funções por dentro).

#![allow(dead_code, unreachable_pub, missing_docs)]

use std::net::SocketAddr;
use std::sync::Arc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use seele_contas::{
    Config, CorreioMemoria, Limites, ParametrosArgon, Plataforma, Relogio, Servico,
};

pub const AGORA: u64 = 1_800_000_000;

pub struct Ambiente {
    pub endereco: SocketAddr,
    pub servico: Arc<Servico>,
    pub correio: CorreioMemoria,
    pub relogio: Relogio,
    pub _pasta: tempfile::TempDir,
}

pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn de_b64(texto: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(texto).unwrap()
}

pub async fn subir() -> Ambiente {
    subir_com(Limites::padrao()).await
}

pub async fn subir_com(limites: Limites) -> Ambiente {
    let correio = CorreioMemoria::default();
    subir_completo(limites, Arc::new(correio.clone()), correio).await
}

pub const ORIGEM: &str = "https://seele.exemplo";

/// Sobe com um correio à escolha (`memoria` é o que `emails()` lê).
pub async fn subir_completo(
    limites: Limites,
    entregador: Arc<dyn seele_contas::Correio>,
    correio: CorreioMemoria,
) -> Ambiente {
    subir_tudo(limites, entregador, correio, false, Plataforma::default()).await
}

/// Sobe com a plataforma à escolha (planos, chaves e a chave geral).
pub async fn subir_com_plataforma(premium_ligado: bool, plataforma: Plataforma) -> Ambiente {
    let correio = CorreioMemoria::default();
    subir_tudo(
        Limites::padrao(),
        Arc::new(correio.clone()),
        correio,
        premium_ligado,
        plataforma,
    )
    .await
}

pub async fn subir_tudo(
    limites: Limites,
    entregador: Arc<dyn seele_contas::Correio>,
    correio: CorreioMemoria,
    premium_ligado: bool,
    plataforma: Plataforma,
) -> Ambiente {
    let pasta = tempfile::tempdir().unwrap();
    let relogio = Relogio::manual(AGORA);
    let config = Config {
        banco: pasta.path().join("contas.db"),
        url_publica: "https://contas.exemplo".to_owned(),
        argon: ParametrosArgon::para_teste(),
        confiar_proxy: true,
        limites,
        origens: vec![ORIGEM.to_owned()],
        premium_ligado,
        plataforma,
    };
    let servico = Servico::abrir(config, entregador, relogio.clone()).unwrap();
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endereco = ouvinte.local_addr().unwrap();
    tokio::spawn(seele_contas::servir(ouvinte, servico.clone()));
    Ambiente {
        endereco,
        servico,
        correio,
        relogio,
        _pasta: pasta,
    }
}

/// Uma resposta: o código HTTP e o corpo em JSON (`Value::Null` se vazio).
#[derive(Debug)]
pub struct Resposta {
    pub status: u16,
    pub corpo: Value,
    /// A cabeça da resposta, em minúsculas.
    pub cabecalhos: String,
}

impl Resposta {
    pub fn erro(&self) -> &str {
        self.corpo["erro"].as_str().unwrap_or("")
    }
}

/// Um pedido, com o IP de quem pede no `X-Forwarded-For` (o serviço confia no
/// proxy nos testes) e a sessão opcional.
pub struct Pedido<'a> {
    pub metodo: &'a str,
    pub caminho: &'a str,
    pub corpo: Option<Value>,
    pub sessao: Option<&'a str>,
    pub ip: &'a str,
}

impl Ambiente {
    pub async fn pedir(&self, pedido: Pedido<'_>) -> Resposta {
        let corpo = pedido
            .corpo
            .map(|valor| serde_json::to_vec(&valor).unwrap())
            .unwrap_or_default();
        self.pedir_cru(
            pedido.metodo,
            pedido.caminho,
            &corpo,
            pedido.sessao,
            pedido.ip,
        )
        .await
    }

    pub async fn pedir_cru(
        &self,
        metodo: &str,
        caminho: &str,
        corpo: &[u8],
        sessao: Option<&str>,
        ip: &str,
    ) -> Resposta {
        self.pedir_com(metodo, caminho, corpo, sessao, ip, &[])
            .await
    }

    pub async fn pedir_com(
        &self,
        metodo: &str,
        caminho: &str,
        corpo: &[u8],
        sessao: Option<&str>,
        ip: &str,
        extras: &[(&str, &str)],
    ) -> Resposta {
        let mut conexao = tokio::net::TcpStream::connect(self.endereco).await.unwrap();
        let mut cabecalho = format!(
            "{metodo} {caminho} HTTP/1.1\r\nHost: contas.exemplo\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\nX-Forwarded-For: {ip}\r\n",
            corpo.len()
        );
        if let Some(sessao) = sessao {
            cabecalho.push_str(&format!("Authorization: Bearer {sessao}\r\n"));
        }
        for (nome, valor) in extras {
            cabecalho.push_str(&format!("{nome}: {valor}\r\n"));
        }
        cabecalho.push_str("\r\n");
        conexao.write_all(cabecalho.as_bytes()).await.unwrap();
        conexao.write_all(corpo).await.unwrap();
        let mut bruto = Vec::new();
        conexao.read_to_end(&mut bruto).await.unwrap();
        let texto = String::from_utf8(bruto).unwrap();
        let (cabeca, corpo) = texto.split_once("\r\n\r\n").unwrap();
        let status = cabeca.split(' ').nth(1).unwrap().parse().unwrap();
        let corpo = if corpo.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(corpo).unwrap_or(Value::String(corpo.to_owned()))
        };
        Resposta {
            status,
            corpo,
            cabecalhos: cabeca.to_lowercase(),
        }
    }

    /// Um pedido de corpo binário (o cofre de imagens), com a resposta em
    /// bytes: o código HTTP, a cabeça em minúsculas e o corpo cru.
    pub async fn pedir_binario(
        &self,
        metodo: &str,
        caminho: &str,
        corpo: &[u8],
        sessao: &str,
    ) -> (u16, String, Vec<u8>) {
        let mut conexao = tokio::net::TcpStream::connect(self.endereco).await.unwrap();
        let cabecalho = format!(
            "{metodo} {caminho} HTTP/1.1\r\nHost: contas.exemplo\r\nConnection: close\r\n\
             Content-Type: application/octet-stream\r\nContent-Length: {}\r\n\
             X-Forwarded-For: 198.51.100.1\r\nAuthorization: Bearer {sessao}\r\n\r\n",
            corpo.len()
        );
        conexao.write_all(cabecalho.as_bytes()).await.unwrap();
        // O serviço pode responder (413) antes de ler o corpo inteiro e fechar.
        let _ = conexao.write_all(corpo).await;
        let mut bruto = Vec::new();
        let _ = conexao.read_to_end(&mut bruto).await;
        let fim = bruto
            .windows(4)
            .position(|janela| janela == b"\r\n\r\n")
            .unwrap();
        let cabeca = String::from_utf8(bruto[..fim].to_vec()).unwrap();
        let status = cabeca.split(' ').nth(1).unwrap().parse().unwrap();
        (status, cabeca.to_lowercase(), bruto[fim + 4..].to_vec())
    }

    pub async fn post(&self, caminho: &str, corpo: Value) -> Resposta {
        self.pedir(Pedido {
            metodo: "POST",
            caminho,
            corpo: Some(corpo),
            sessao: None,
            ip: "198.51.100.1",
        })
        .await
    }

    pub async fn com_sessao(
        &self,
        metodo: &str,
        caminho: &str,
        corpo: Option<Value>,
        sessao: &str,
    ) -> Resposta {
        self.pedir(Pedido {
            metodo,
            caminho,
            corpo,
            sessao: Some(sessao),
            ip: "198.51.100.1",
        })
        .await
    }

    pub async fn desafio(&self) -> String {
        let resposta = self.post("/v1/desafio", json!({})).await;
        assert_eq!(resposta.status, 200, "{resposta:?}");
        resposta.corpo["desafio"].as_str().unwrap().to_owned()
    }

    /// Entrega a fila de e-mail e devolve tudo o que já foi mandado.
    pub async fn emails(&self) -> Vec<seele_contas::Mensagem> {
        self.servico.entregar_correio().await;
        self.correio.mensagens()
    }

    /// O token de confirmação do último e-mail mandado para `para`.
    pub async fn token_de_confirmacao(&self, para: &str) -> String {
        let emails = self.emails().await;
        let email = emails
            .iter()
            .rev()
            .find(|m| m.para == para && m.corpo.contains("/confirmar?token="))
            .expect("e-mail de confirmação");
        let depois = email.corpo.split("/confirmar?token=").nth(1).unwrap();
        depois
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect()
    }
}

/// Uma pessoa de teste: a chave da identidade e o que o aparelho derivaria da
/// senha (aqui, bytes fixos: a derivação é do cliente, C2).
pub struct Pessoa {
    pub chave: SigningKey,
    pub email: String,
    pub sal: [u8; 16],
    pub auth: [u8; 32],
    pub cofre: Vec<u8>,
}

impl Pessoa {
    pub fn nova(semente: u8, email: &str) -> Self {
        Pessoa {
            chave: SigningKey::from_bytes(&[semente; 32]),
            email: email.to_owned(),
            sal: [semente.wrapping_add(1); 16],
            auth: [semente.wrapping_add(2); 32],
            cofre: vec![semente.wrapping_add(3); 80],
        }
    }

    pub fn chave_publica(&self) -> String {
        b64(self.chave.verifying_key().as_bytes())
    }

    /// A assinatura do contrato: Ed25519 sobre
    /// `"SEELE-CONTA-v1\n" + acao + "\n" + desafio + "\n" + hex(sha256(corpo))`,
    /// com o corpo sendo cada campo da ação seguido de `\n`.
    pub fn assinar(&self, acao: &str, desafio: &str, campos: &[&str]) -> String {
        let mut corpo = String::new();
        for campo in campos {
            corpo.push_str(campo);
            corpo.push('\n');
        }
        let resumo: String = Sha256::digest(corpo.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mensagem = format!("SEELE-CONTA-v1\n{acao}\n{desafio}\n{resumo}");
        b64(&self.chave.sign(mensagem.as_bytes()).to_bytes())
    }

    pub fn pedido_de_criar(&self, desafio: &str) -> Value {
        let chave_publica = self.chave_publica();
        let sal = b64(&self.sal);
        let auth = b64(&self.auth);
        let cofre = b64(&self.cofre);
        let assinatura = self.assinar(
            "criar-conta",
            desafio,
            &[&chave_publica, &self.email, &sal, &auth, &cofre],
        );
        json!({
            "chave_publica": chave_publica,
            "email": self.email,
            "sal": sal,
            "hash_auth_cliente": auth,
            "cofre": cofre,
            "desafio": desafio,
            "assinatura": assinatura,
        })
    }
}

/// Cria a conta e confirma o e-mail.
pub async fn conta_confirmada(ambiente: &Ambiente, pessoa: &Pessoa) {
    let desafio = ambiente.desafio().await;
    let resposta = ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;
    assert_eq!(resposta.status, 201, "{resposta:?}");
    let token = ambiente.token_de_confirmacao(&pessoa.email).await;
    let resposta = ambiente
        .post("/v1/confirmar", json!({ "token": token }))
        .await;
    assert_eq!(resposta.status, 200, "{resposta:?}");
}

/// Entra e devolve a sessão.
pub async fn entrar(ambiente: &Ambiente, pessoa: &Pessoa, aparelho: &str) -> String {
    let resposta = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": pessoa.email, "auth": b64(&pessoa.auth), "aparelho": aparelho }),
        )
        .await;
    assert_eq!(resposta.status, 200, "{resposta:?}");
    resposta.corpo["sessao"].as_str().unwrap().to_owned()
}

impl Pessoa {
    /// O pedido de `POST /v1/senha`, assinado com a chave desta pessoa.
    pub fn pedido_de_senha(
        &self,
        desafio: &str,
        novo_sal: &[u8],
        novo_auth: &[u8],
        novo_cofre: &[u8],
    ) -> Value {
        let chave_publica = self.chave_publica();
        let (novo_sal, novo_auth, novo_cofre) = (b64(novo_sal), b64(novo_auth), b64(novo_cofre));
        let assinatura = self.assinar(
            "trocar-senha",
            desafio,
            &[&chave_publica, &novo_sal, &novo_auth, &novo_cofre],
        );
        json!({
            "chave_publica": chave_publica,
            "novo_sal": novo_sal,
            "novo_auth": novo_auth,
            "novo_cofre": novo_cofre,
            "desafio": desafio,
            "assinatura": assinatura,
        })
    }

    /// O pedido de `DELETE /v1/conta`, assinado com a chave desta pessoa.
    pub fn pedido_de_apagar(&self, desafio: &str) -> Value {
        let chave_publica = self.chave_publica();
        let assinatura = self.assinar("apagar-conta", desafio, &[&chave_publica]);
        json!({ "chave_publica": chave_publica, "desafio": desafio, "assinatura": assinatura })
    }
}

/// Quantas linhas do banco ainda falam desta chave (lido direto do arquivo).
pub fn linhas_da_chave(ambiente: &Ambiente, chave_publica: &str) -> u64 {
    let banco = rusqlite::Connection::open(&ambiente.servico.config().banco).unwrap();
    ["contas", "confirmacoes", "sessoes", "itens", "imagens"]
        .iter()
        .map(|tabela| {
            banco
                .query_row(
                    &format!("SELECT COUNT(*) FROM {tabela} WHERE chave_publica = ?1"),
                    [chave_publica],
                    |linha| linha.get::<_, u64>(0),
                )
                .unwrap()
        })
        .sum()
}
