//! **O servidor de VPS anunciado no ponto é achado pelo código e pelo nome**
//! (ADR 0079), com as peças de verdade, na mesma máquina.
//!
//! O defeito do teste do dono (04/12): a frota sobe `seeled --cego
//! --proprietario <dono> [::]:<porta>`, e o `seeled` não falava com o ponto de
//! encontro (o degrau 1 do ADR 0022). Quem chegava com `seele://CÓDIGO`, ou
//! com `seele://nome` (que o serviço de contas resolve num código), perguntava
//! ao ponto pelas marcas do código e não achava ninguém.
//!
//! Aqui sobem um `seele-encontro` real (o `Ponto`) e um `seeled` no modo da
//! frota — cego, com o proprietário declarado, banco em arquivo — e o
//! anúncio do `--anunciar` como o `main` do `seeled` o monta: a
//! `Convocacao::com_o_ponto_padrao` (com o `$SEELE_ENCONTRO` apontando o ponto
//! local) e o `encontro::anunciar`.
//!
//! - **Sem o anúncio, o código não acha o servidor** (o defeito).
//! - **Com o anúncio, `seele://CÓDIGO` entra**, conferindo os 95 bits.
//! - **`seele://nome` entra**: o link lido como nome, o resolvedor do app
//!   (`seele_core::conta::nomes::resolver`) contra um serviço local que
//!   responde o apontamento assinado como o `GET /v1/resolver/{nome}` do
//!   serviço de contas, a assinatura conferida, o código, o ponto, e dentro.
//!
//! **NAT real não é medido aqui**: tudo é laço local. Nada fala com a
//! produção: o ponto e o serviço de nomes são locais, e o `seele-server` e o
//! `seele-core` vêm com o guarda `recusar-encontro-de-producao`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::{Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use seele_core::chegada::{Chegada, Etapa};
use seele_core::enlace::{Destino, Esperada};
use seele_core::tofu::Verdict;
use seele_core::{MemoryPinStore, PinStore};
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::encontro::Vizinhanca;
use seele_proto::nome_do_servidor::{assinar_apontamento, NomeDoServidor};
use seele_server::alcance::encontro::{self, Anuncio, EstadoDoAnuncio, PeloServidor};
use seele_server::alcance::Escuta;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

mod vaga;

const LOCAL: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);

/// O nome do teste do dono.
const NOME: &str = "esquiz0boys";

/// Um ponto de encontro de verdade, numa linha própria.
fn subir_o_ponto() -> SocketAddr {
    let ponto = seele_encontro::Ponto::abrir(LOCAL, Vizinhanca::TambemAqui).expect("o ponto");
    let endereco = ponto.endereco().expect("o endereço do ponto");
    std::thread::spawn(move || {
        let _ = ponto.servir();
    });
    endereco
}

/// `$SEELE_ENCONTRO` apontando o ponto local até cair, inclusive em pânico.
struct AmbienteDoEncontro(Option<std::ffi::OsString>);

impl AmbienteDoEncontro {
    fn apontar(ponto: SocketAddr) -> Self {
        let antes = std::env::var_os(encontro::VARIAVEL);
        std::env::set_var(encontro::VARIAVEL, ponto.to_string());
        Self(antes)
    }
}

impl Drop for AmbienteDoEncontro {
    fn drop(&mut self) {
        match self.0.take() {
            Some(valor) => std::env::set_var(encontro::VARIAVEL, valor),
            None => std::env::remove_var(encontro::VARIAVEL),
        }
    }
}

/// A chave de quem entra: o dono do servidor, como no teste do dono.
fn chave() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[2; 32])
}

/// Um `seeled` no modo da frota: `--cego --proprietario <dono> [::]:0`, com
/// o banco em arquivo.
async fn da_frota(pasta: &std::path::Path) -> Arc<Daemon> {
    let dono = seele_proto::transport::key_fingerprint(&chave().verifying_key().to_bytes());
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(dono),
        cego: true,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("o seeled"));
    assert!(daemon.e_cego(), "o seeled da frota nasce cego");
    let rodando = Arc::clone(&daemon);
    tokio::spawn(async move { rodando.run().await });
    daemon
}

/// O anúncio do `seeled --anunciar`, montado como o `main` o monta, e
/// esperado até o ponto ver o servidor.
async fn anunciado(daemon: &Daemon) -> Anuncio {
    let pelo = PeloServidor {
        ponta: daemon.ponta(),
        enc: daemon.mensagens_enc().expect("a caixa do ENC/3"),
    };
    let escuta = Escuta::nova(daemon.local_addr().unwrap().port(), daemon.pilha());
    let convocacao = encontro::Convocacao::com_o_ponto_padrao(pelo, daemon.fingerprint(), escuta)
        .expect("com o $SEELE_ENCONTRO apontado, há convocação");
    let anuncio = encontro::anunciar(convocacao);
    let mut estado = anuncio.estado();
    tokio::time::timeout(
        Duration::from_secs(5),
        estado.wait_for(|e| matches!(e, EstadoDoAnuncio::Anunciado { .. })),
    )
    .await
    .expect("o ponto não viu o seeled anunciado")
    .unwrap();
    anuncio
}

/// O modelo dos candidatos, como a ponte o monta: a chave de pino é o alvo
/// `#CÓDIGO`, e o endereço não é discado.
fn modelo(codigo: CodigoDoServidor) -> Destino {
    Destino {
        servidor: SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, 0)),
        nome_tls: "localhost".into(),
        chave_do_pin: format!("#{codigo}"),
        apelido: "dono".into(),
        segredo: None,
        esperada: Some(Esperada::CodigoDoServidor(codigo)),
        o_pino_prova_o_servidor: false,
        aceito: None,
    }
}

/// Entra só pelo código, e confere que o primeiro contato saiu conferido.
async fn entrar_pelo_codigo(codigo: CodigoDoServidor, ponto: SocketAddr, daemon: &Daemon) {
    let pins = Arc::new(MemoryPinStore::new());
    let chegado = Chegada::para_o_codigo_do_servidor(modelo(codigo), Some(ponto.to_string()))
        .chegar(chave(), Arc::clone(&pins) as Arc<dyn PinStore>)
        .await
        .unwrap_or_else(|falha| panic!("quem tem só o código não entrou: {falha}"));
    let nomes: Vec<&str> = chegado
        .trilha
        .iter()
        .map(|passo| passo.etapa.nome())
        .collect();
    assert_eq!(nomes.last(), Some(&"Dentro"), "{nomes:?}");
    assert!(
        chegado
            .trilha
            .iter()
            .any(|passo| matches!(passo.etapa, Etapa::Tentando { avisou: true, .. })),
        "os candidatos não vieram do CHAMA pelo ponto: {nomes:?}"
    );
    assert_eq!(
        chegado.enlace.veredito(),
        &Verdict::FirstContactVerified {
            fingerprint: daemon.fingerprint().to_owned()
        },
        "o primeiro contato pelo código não saiu conferido"
    );
    assert_eq!(
        pins.pinned(&format!("#{codigo}")).as_deref(),
        Some(daemon.fingerprint()),
        "a impressão inteira não ficou pinada sob #CÓDIGO"
    );
}

/// Um serviço de nomes local que responde `GET /v1/resolver/{NOME}` como o
/// serviço de contas: `{nome, codigo, assinatura}`, com o apontamento assinado
/// por `servico` (`assinar_apontamento`, a mesma função do serviço). Devolve
/// a URL.
async fn servico_de_nomes(servico: ed25519_dalek::SigningKey, codigo: CodigoDoServidor) -> String {
    let escuta = tokio::net::TcpListener::bind(LOCAL).await.unwrap();
    let url = format!("http://{}", escuta.local_addr().unwrap());
    let nome = NomeDoServidor::ler(NOME).unwrap();
    let corpo = serde_json::json!({
        "nome": NOME,
        "codigo": codigo.to_string(),
        "assinatura": assinar_apontamento(&servico, &nome, &codigo),
    })
    .to_string();
    tokio::spawn(async move {
        while let Ok((mut conexao, _)) = escuta.accept().await {
            let corpo = corpo.clone();
            tokio::spawn(async move {
                let mut lido = Vec::new();
                let mut balde = [0_u8; 1024];
                while !lido.windows(4).any(|j| j == b"\r\n\r\n") {
                    match conexao.read(&mut balde).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => lido.extend_from_slice(balde.get(..n).unwrap_or_default()),
                    }
                }
                let pedido = String::from_utf8_lossy(&lido);
                let resposta = if pedido.starts_with(&format!("GET /v1/resolver/{NOME} ")) {
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                         content-length: {}\r\nconnection: close\r\n\r\n{corpo}",
                        corpo.len()
                    )
                } else {
                    "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                        .to_owned()
                };
                let _ = conexao.write_all(resposta.as_bytes()).await;
                let _ = conexao.shutdown().await;
            });
        }
    });
    url
}

/// **O defeito**: o `seeled` da frota sem o anúncio não é achado pelo
/// código. O ponto não o conhece, e a entrada não passa de «Localizando».
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sem_o_anuncio_o_codigo_nao_acha_o_servidor_da_frota() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let pasta = tempfile::tempdir().unwrap();
    let daemon = da_frota(pasta.path()).await;
    let codigo = CodigoDoServidor::da_impressao_hex(daemon.fingerprint()).unwrap();

    let pins = Arc::new(MemoryPinStore::new());
    let tentativa = tokio::time::timeout(
        Duration::from_secs(30),
        Chegada::para_o_codigo_do_servidor(modelo(codigo), Some(ponto.to_string()))
            .chegar(chave(), Arc::clone(&pins) as Arc<dyn PinStore>),
    )
    .await
    .expect("a entrada pelo código não terminou em 30 s");
    let Err(falha) = tentativa else {
        panic!(
            "sem anúncio, o código achou o servidor da frota: o ponto o conhecia por outro caminho"
        )
    };
    // O ponto respondeu que ninguém mora nas marcas do código: é o defeito, e
    // não uma falha de rede do teste.
    assert!(
        format!("{falha:?}").contains("NaoLocalizou(NinguemMora)"),
        "a entrada falhou por outro motivo: {falha:?}"
    );
    assert_eq!(pins.pinned(&format!("#{codigo}")), None);
    daemon.shutdown();
}

/// **`seele://CÓDIGO` abre o servidor da frota anunciado.**
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_convite_curto_abre_o_servidor_da_frota_anunciado() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let _ambiente = AmbienteDoEncontro::apontar(ponto);
    let pasta = tempfile::tempdir().unwrap();
    let daemon = da_frota(pasta.path()).await;
    let _anuncio = anunciado(&daemon).await;

    // O que o dono manda numa conversa, e daqui para baixo é só o que se sabe.
    let codigo = CodigoDoServidor::da_impressao_hex(daemon.fingerprint()).unwrap();
    let colado = format!("seele://{codigo}");
    let curto = seele_proto::uri::convite_curto_do_texto(&colado)
        .expect("o convite curto é lido como código")
        .expect("o código confere");
    entrar_pelo_codigo(curto.codigo, ponto, &daemon).await;
    daemon.shutdown();
}

/// **`seele://nome` abre o servidor da frota anunciado**: resolver → código
/// → ponto → dentro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_nome_abre_o_servidor_da_frota_anunciado() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let _ambiente = AmbienteDoEncontro::apontar(ponto);
    let pasta = tempfile::tempdir().unwrap();
    let daemon = da_frota(pasta.path()).await;
    let _anuncio = anunciado(&daemon).await;

    // O serviço de contas concedeu o nome a este código (o
    // `seele-contas conceder-nome` do teste do dono).
    let servico = ed25519_dalek::SigningKey::from_bytes(&[21; 32]);
    let do_servidor = CodigoDoServidor::da_impressao_hex(daemon.fingerprint()).unwrap();
    let url = servico_de_nomes(servico.clone(), do_servidor).await;

    // Quem entra tem o link do nome, a URL do serviço e a chave pública dele.
    let link = seele_proto::uri::convite_por_nome_do_texto(&format!("seele://{NOME}"))
        .expect("o link é lido como nome")
        .expect("o nome vale");
    let codigo = seele_core::conta::nomes::resolver(
        &url,
        Some(&servico.verifying_key().to_bytes()),
        &link.nome,
    )
    .await
    .unwrap_or_else(|erro| panic!("o nome não resolveu: {erro}"));
    assert_eq!(codigo, do_servidor);
    let curto = link.com_codigo(codigo);
    entrar_pelo_codigo(curto.codigo, ponto, &daemon).await;

    // E a assinatura de outra chave não abre o nome.
    let outra = ed25519_dalek::SigningKey::from_bytes(&[22; 32]);
    assert_eq!(
        seele_core::conta::nomes::resolver(
            &url,
            Some(&outra.verifying_key().to_bytes()),
            &link.nome
        )
        .await,
        Err(seele_core::conta::nomes::ErroDoNome::NaoConfere)
    );
    daemon.shutdown();
}
