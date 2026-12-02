//! O envio por SMTP: o diálogo mínimo do RFC 5321, com TLS implícito (porta
//! 465) ou STARTTLS (porta 587), e `AUTH PLAIN` só por dentro do TLS.
//!
//! Por que não o `lettre`: ver o `Cargo.toml`. O que sai daqui são mensagens de
//! texto curtas, de um remetente só, e o diálogo inteiro cabe neste arquivo.
//!
//! **Sem rebaixamento:** no modo STARTTLS, um servidor que não anuncia o
//! STARTTLS é um erro (e a senha não sai). Sem TLS só se fala com um SMTP na
//! própria máquina (um `postfix` local, por exemplo).

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use rustls_platform_verifier::BuilderVerifierExt as _;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName};
use tokio_rustls::TlsConnector;

use super::{Correio, Entrega, Mensagem};

/// O teto de uma entrega inteira, da conexão ao `QUIT`.
const PRAZO: Duration = Duration::from_secs(30);

/// Como o SMTP fala TLS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoTls {
    /// TLS desde o primeiro byte (em geral a porta 465).
    Implicito,
    /// Começa em claro e sobe o TLS com `STARTTLS` (em geral a porta 587).
    /// Sem o `STARTTLS` anunciado, não manda.
    StartTls,
    /// Sem TLS. Só aceito para um servidor na própria máquina.
    SemTlsLocal,
}

/// Um servidor SMTP de saída.
#[derive(Clone)]
pub struct Smtp {
    host: String,
    porta: u16,
    modo: ModoTls,
    remetente: String,
    credenciais: Option<(String, String)>,
    tls: Arc<rustls::ClientConfig>,
}

impl std::fmt::Debug for Smtp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A senha não vai para log nenhum.
        f.debug_struct("Smtp")
            .field("host", &self.host)
            .field("porta", &self.porta)
            .field("modo", &self.modo)
            .field("remetente", &self.remetente)
            .field("usuario", &self.credenciais.as_ref().map(|c| &c.0))
            .finish_non_exhaustive()
    }
}

fn provedor() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn sem_quebra(texto: &str) -> bool {
    !texto.contains(['\r', '\n'])
}

impl Smtp {
    /// Um servidor SMTP, conferindo o certificado pelas raízes do sistema.
    pub fn novo(
        host: &str,
        porta: u16,
        modo: ModoTls,
        remetente: &str,
        credenciais: Option<(String, String)>,
    ) -> Result<Self, String> {
        if modo == ModoTls::SemTlsLocal && !local(host) {
            return Err(format!(
                "SMTP sem TLS só para um servidor nesta máquina, e {host} não é"
            ));
        }
        if !sem_quebra(remetente) || !remetente.contains('@') {
            return Err(format!("remetente inválido: {remetente:?}"));
        }
        let tls = rustls::ClientConfig::builder_with_provider(provedor())
            .with_safe_default_protocol_versions()
            .and_then(|b| b.with_platform_verifier())
            .map_err(|e| e.to_string())?
            .with_no_client_auth();
        Ok(Smtp {
            host: host.to_owned(),
            porta,
            modo,
            remetente: remetente.to_owned(),
            credenciais,
            tls: Arc::new(tls),
        })
    }

    /// Confia só nestas raízes (certificados DER) em vez das do sistema: um
    /// relay interno com uma autoridade própria.
    pub fn com_raizes(mut self, raizes: Vec<Vec<u8>>) -> Result<Self, String> {
        let mut loja = rustls::RootCertStore::empty();
        for raiz in raizes {
            loja.add(CertificateDer::from(raiz))
                .map_err(|e| e.to_string())?;
        }
        let tls = rustls::ClientConfig::builder_with_provider(provedor())
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(loja)
            .with_no_client_auth();
        self.tls = Arc::new(tls);
        Ok(self)
    }

    async fn entregar(&self, mensagem: &Mensagem) -> Result<(), String> {
        if !sem_quebra(&mensagem.para) || !sem_quebra(&mensagem.assunto) {
            return Err("destinatário ou assunto com quebra de linha".to_owned());
        }
        let tcp = TcpStream::connect((self.host.as_str(), self.porta))
            .await
            .map_err(|e| format!("conectar a {}:{}: {e}", self.host, self.porta))?;
        let texto = montar(&self.remetente, mensagem, SystemTime::now());
        match self.modo {
            ModoTls::Implicito => {
                let tls = self.subir_tls(tcp).await?;
                let mut conversa = Conversa::new(tls);
                conversa.esperar(&[220]).await?;
                conversa.ehlo(self.dominio()).await?;
                self.depois_do_ehlo(&mut conversa, mensagem, &texto, true)
                    .await
            }
            ModoTls::StartTls => {
                let mut conversa = Conversa::new(tcp);
                conversa.esperar(&[220]).await?;
                let capacidades = conversa.ehlo(self.dominio()).await?;
                if !capacidades.lines().any(|l| {
                    l.get(4..)
                        .is_some_and(|c| c.trim().eq_ignore_ascii_case("STARTTLS"))
                }) {
                    return Err("o servidor não anunciou STARTTLS; não mando em claro".to_owned());
                }
                conversa.comando("STARTTLS", &[220]).await?;
                let tls = self.subir_tls(conversa.soltar()?).await?;
                let mut conversa = Conversa::new(tls);
                conversa.ehlo(self.dominio()).await?;
                self.depois_do_ehlo(&mut conversa, mensagem, &texto, true)
                    .await
            }
            ModoTls::SemTlsLocal => {
                let mut conversa = Conversa::new(tcp);
                conversa.esperar(&[220]).await?;
                conversa.ehlo(self.dominio()).await?;
                self.depois_do_ehlo(&mut conversa, mensagem, &texto, false)
                    .await
            }
        }
    }

    fn dominio(&self) -> &str {
        self.remetente
            .rsplit_once('@')
            .map_or("localhost", |(_, dominio)| dominio)
    }

    async fn subir_tls(
        &self,
        tcp: TcpStream,
    ) -> Result<tokio_rustls::client::TlsStream<TcpStream>, String> {
        let nome = ServerName::try_from(self.host.clone()).map_err(|e| e.to_string())?;
        TlsConnector::from(self.tls.clone())
            .connect(nome, tcp)
            .await
            .map_err(|e| format!("TLS com {}: {e}", self.host))
    }

    async fn depois_do_ehlo<S: AsyncRead + AsyncWrite + Unpin>(
        &self,
        conversa: &mut Conversa<S>,
        mensagem: &Mensagem,
        texto: &str,
        com_tls: bool,
    ) -> Result<(), String> {
        if let Some((usuario, senha)) = &self.credenciais {
            if !com_tls {
                return Err("não mando a senha do SMTP sem TLS".to_owned());
            }
            let plain = STANDARD.encode(format!("\0{usuario}\0{senha}"));
            conversa
                .comando(&format!("AUTH PLAIN {plain}"), &[235])
                .await?;
        }
        conversa
            .comando(&format!("MAIL FROM:<{}>", self.remetente), &[250])
            .await?;
        conversa
            .comando(&format!("RCPT TO:<{}>", mensagem.para), &[250, 251])
            .await?;
        conversa.comando("DATA", &[354]).await?;
        conversa.escrever(&pontos(texto)).await?;
        conversa.comando(".", &[250]).await?;
        // O `QUIT` é cortesia: a mensagem já foi aceita.
        let _ = conversa.comando("QUIT", &[221]).await;
        Ok(())
    }
}

impl Correio for Smtp {
    fn enviar<'a>(&'a self, mensagem: &'a Mensagem) -> Entrega<'a> {
        Box::pin(async move {
            tokio::time::timeout(PRAZO, self.entregar(mensagem))
                .await
                .map_err(|_| "SMTP passou do prazo".to_owned())?
        })
    }
}

fn local(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Uma conversa SMTP: lê respostas (de uma ou várias linhas) e manda comandos.
struct Conversa<S> {
    leitor: BufReader<S>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Conversa<S> {
    fn new(stream: S) -> Self {
        Conversa {
            leitor: BufReader::new(stream),
        }
    }

    /// Devolve a conexão crua (para o STARTTLS). Sobrou byte no buffer, é o
    /// servidor falando antes da hora: recusa.
    fn soltar(self) -> Result<S, String> {
        if self.leitor.buffer().is_empty() {
            Ok(self.leitor.into_inner())
        } else {
            Err("o servidor falou antes do TLS subir".to_owned())
        }
    }

    async fn escrever(&mut self, texto: &str) -> Result<(), String> {
        let stream = self.leitor.get_mut();
        stream
            .write_all(texto.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stream.flush().await.map_err(|e| e.to_string())
    }

    /// Lê uma resposta inteira e exige um dos códigos.
    async fn esperar(&mut self, codigos: &[u16]) -> Result<String, String> {
        let mut resposta = String::new();
        loop {
            let mut linha = String::new();
            let lidos = self
                .leitor
                .read_line(&mut linha)
                .await
                .map_err(|e| e.to_string())?;
            if lidos == 0 {
                return Err("o servidor SMTP fechou a conexão".to_owned());
            }
            if resposta.len() > 64 * 1024 {
                return Err("resposta SMTP grande demais".to_owned());
            }
            resposta.push_str(&linha);
            // `250-…` continua; `250 …` (ou só `250`) termina.
            if linha.as_bytes().get(3) != Some(&b'-') {
                break;
            }
        }
        let codigo: u16 = resposta
            .get(..3)
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| format!("resposta SMTP sem código: {resposta:?}"))?;
        if codigos.contains(&codigo) {
            Ok(resposta)
        } else {
            Err(format!("SMTP respondeu {}", resposta.trim_end()))
        }
    }

    async fn comando(&mut self, comando: &str, codigos: &[u16]) -> Result<String, String> {
        self.escrever(&format!("{comando}\r\n")).await?;
        self.esperar(codigos).await
    }

    async fn ehlo(&mut self, dominio: &str) -> Result<String, String> {
        self.comando(&format!("EHLO {dominio}"), &[250]).await
    }
}

/// O «dot-stuffing» do RFC 5321 §4.5.2: uma linha que começa com ponto ganha
/// outro ponto, para não ser lida como o fim da mensagem.
fn pontos(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len() + 8);
    for linha in texto.split_inclusive("\r\n") {
        if linha.starts_with('.') {
            saida.push('.');
        }
        saida.push_str(linha);
    }
    if !saida.ends_with("\r\n") {
        saida.push_str("\r\n");
    }
    saida
}

/// A mensagem no formato do RFC 5322: cabeçalhos ASCII (o assunto em UTF-8
/// pela codificação do RFC 2047) e o corpo em base64, com quebras CRLF.
fn montar(remetente: &str, mensagem: &Mensagem, agora: SystemTime) -> String {
    let segundos = agora
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dominio = remetente.rsplit_once('@').map_or("localhost", |(_, d)| d);
    let id: String = crate::cripto::aleatorio::<16>()
        .unwrap_or([0; 16])
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let corpo_crlf = mensagem.corpo.replace("\r\n", "\n").replace('\n', "\r\n");
    let codificado = STANDARD.encode(corpo_crlf.as_bytes());
    let mut corpo = String::with_capacity(codificado.len() + codificado.len() / 76 * 2 + 2);
    for pedaco in codificado.as_bytes().chunks(76) {
        corpo.push_str(&String::from_utf8_lossy(pedaco));
        corpo.push_str("\r\n");
    }
    format!(
        "Date: {}\r\n\
         From: {remetente}\r\n\
         To: {}\r\n\
         Subject: =?UTF-8?B?{}?=\r\n\
         Message-ID: <{id}@{dominio}>\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Transfer-Encoding: base64\r\n\
         \r\n\
         {corpo}",
        super::data_rfc5322(segundos),
        mensagem.para,
        STANDARD.encode(mensagem.assunto.as_bytes()),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn linhas_que_comecam_com_ponto_ganham_outro() {
        assert_eq!(pontos(".a\r\nb\r\n.\r\n"), "..a\r\nb\r\n..\r\n");
        assert_eq!(pontos("sem fim"), "sem fim\r\n");
    }

    #[test]
    fn so_localhost_e_loopback_sao_locais() {
        assert!(local("localhost"));
        assert!(local("127.0.0.1"));
        assert!(local("[::1]"));
        assert!(!local("smtp.exemplo.com"));
        assert!(!local("10.0.0.1"));
    }
}
