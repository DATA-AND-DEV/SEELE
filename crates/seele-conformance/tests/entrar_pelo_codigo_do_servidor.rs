//! **Quem tem só o código de um servidor entra nele** (ADR 0069, pacote B1),
//! com as peças de verdade, na mesma máquina.
//!
//! Sobem um `seele-encontro` real (o `Ponto`) e um `seeled` real que se
//! registra nele pelo `MORA3`, como um servidor guardado faz. Quem entra tem
//! só o texto do código (`XXXXX-XXXXX-XXXXX-XXXXX`): nem endereço, nem `fp=`,
//! nem bilhete. A entrada é a de um convite com bilhete sem os endereços do
//! convite: o `CHAMA` do degrau 4 pelo ponto, com as marcas do código, e os
//! endereços do `AQUI` conferindo dentro do TLS que o certificado começa pelos
//! 95 bits do código.
//!
//! - **Entra**, pelo núcleo (`Chegada::para_o_codigo_do_servidor`) e pela
//!   ponte (`Connection::connect` com o alvo `#CÓDIGO`), e o primeiro contato é
//!   conferido.
//! - **A impressão inteira fica**: o pino sob `#CÓDIGO` guarda os 256 bits, a
//!   ponte diz à casca a impressão a guardar na lista, e a volta com ela
//!   confere o certificado inteiro (`Trust::Known`).
//! - **O impostor é recusado**: quem se registra com as marcas do código e
//!   atende com um certificado que não começa pelos bits dele cai dentro do
//!   TLS, antes do `Hello`, e nada é fixado.
//!
//! **NAT real não é medido aqui**: tudo é laço local, como em
//! `codigo_do_servidor.rs`. Nada fala com a produção: o ponto é local (na
//! ponte, pela `costura_de_teste` da casa), e o `seele-server` e o
//! `seele-core` vêm com o guarda `recusar-encontro-de-producao`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::{Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use seele_core::chegada::Chegada;
use seele_core::enlace::{Destino, Esperada};
use seele_core::tofu::Verdict;
use seele_core::{ConnectError, MemoryPinStore, PinStore};
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::encontro::Vizinhanca;
use seele_server::alcance::encontro::{abrir, Convocacao, Encontro, PeloServidor};
use seele_server::alcance::Escuta;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const LOCAL: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);

/// Um ponto de encontro de verdade, numa linha própria.
fn subir_o_ponto() -> SocketAddr {
    let ponto = seele_encontro::Ponto::abrir(LOCAL, Vizinhanca::TambemAqui).expect("o ponto");
    let endereco = ponto.endereco().expect("o endereço do ponto");
    std::thread::spawn(move || {
        let _ = ponto.servir();
    });
    endereco
}

/// Um `seeled` de verdade em `[::]` de pilha dupla, registrado no ponto com
/// as marcas e a impressão de `impressao_digital`: para o servidor honesto, a
/// dele; para o impostor, a de outro.
async fn registrado(ponto: SocketAddr, impressao_digital: Option<&str>) -> (Arc<Daemon>, Encontro) {
    registrado_com(ponto, impressao_digital, Location::Memory).await
}

/// [`registrado`], com o banco dito: o teste do convite abre o banco por fora.
async fn registrado_com(
    ponto: SocketAddr,
    impressao_digital: Option<&str>,
    database: Location,
) -> (Arc<Daemon>, Encontro) {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        database,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("o seeled"));
    let pelo = PeloServidor {
        ponta: daemon.ponta(),
        enc: daemon.mensagens_enc().expect("a caixa do ENC/3"),
    };
    let escuta = Escuta::nova(daemon.local_addr().unwrap().port(), daemon.pilha());
    let impressao = impressao_digital.unwrap_or(daemon.fingerprint()).to_owned();
    let convocacao = Convocacao::para_servidor(pelo, &impressao, escuta, ponto.to_string())
        .expect("a convocação");
    let encontro = abrir(&convocacao).await.expect("o registro no ponto");
    let rodando = Arc::clone(&daemon);
    tokio::spawn(async move { rodando.run().await });
    (daemon, encontro)
}

/// O texto que o anfitrião manda numa conversa: o código, e mais nada.
fn o_que_se_manda(impressao: &str) -> String {
    CodigoDoServidor::da_impressao_hex(impressao)
        .expect("a impressão de um seeled é um SHA-256 em hexadecimal")
        .to_string()
}

fn chave() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[2; 32])
}

/// O modelo dos candidatos, como a ponte o monta: a chave de pino é o alvo
/// `#CÓDIGO`, e o endereço não é discado.
fn modelo(codigo: CodigoDoServidor, esperada: Esperada) -> Destino {
    Destino {
        servidor: SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, 0)),
        nome_tls: "localhost".into(),
        chave_do_pin: format!("#{codigo}"),
        apelido: "visita".into(),
        segredo: None,
        esperada: Some(esperada),
        o_pino_prova_o_servidor: false,
        aceito: None,
    }
}

/// **Entrar só pelo código, e a impressão inteira ficar**, pelo núcleo: a
/// primeira entrada confere os 95 bits e fixa os 256; a volta com a
/// impressão inteira é `Known`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quem_tem_so_o_codigo_entra_e_a_impressao_inteira_fica() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let (daemon, _encontro) = registrado(ponto, None).await;
    let texto = o_que_se_manda(daemon.fingerprint());

    // Daqui para baixo, quem entra só sabe o texto.
    let codigo = CodigoDoServidor::ler(&texto).expect("o código se lê");
    let pins = Arc::new(MemoryPinStore::new());
    let chegado = Chegada::para_o_codigo_do_servidor(
        modelo(codigo, Esperada::CodigoDoServidor(codigo)),
        Some(ponto.to_string()),
    )
    .chegar(chave(), Arc::clone(&pins) as Arc<dyn PinStore>)
    .await
    .unwrap_or_else(|falha| panic!("quem tem só o código não entrou: {falha}"));

    let nomes: Vec<&str> = chegado
        .trilha
        .iter()
        .map(|passo| passo.etapa.nome())
        .collect();
    assert_eq!(nomes.first(), Some(&"Parada"));
    assert_eq!(
        nomes.get(1),
        Some(&"Localizando"),
        "a entrada pelo código começa chamando o ponto: {nomes:?}"
    );
    assert_eq!(nomes.last(), Some(&"Dentro"), "{nomes:?}");
    assert!(
        chegado.trilha.iter().any(|passo| matches!(
            passo.etapa,
            seele_core::chegada::Etapa::Tentando { avisou: true, .. }
        )),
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
        "depois da primeira entrada, a impressão inteira não ficou pinada sob #CÓDIGO"
    );
    drop(chegado);

    // A volta, com a impressão inteira que a casca guardou: 256 bits.
    let volta = Chegada::para_o_codigo_do_servidor(
        modelo(
            codigo,
            Esperada::Certificado(daemon.fingerprint().to_owned()),
        ),
        Some(ponto.to_string()),
    )
    .chegar(chave(), Arc::clone(&pins) as Arc<dyn PinStore>)
    .await
    .unwrap_or_else(|falha| panic!("a volta com a impressão inteira não entrou: {falha}"));
    assert_eq!(volta.enlace.veredito(), &Verdict::Known);
    drop(volta);
    daemon.shutdown();
}

/// **O impostor é recusado.** Um `seeled` com o certificado dele, registrado
/// no ponto com as marcas (e a impressão) da vítima: o `AQUI` aponta para ele,
/// e o DTLS mostra um certificado que não começa pelos bits do código. A
/// entrada cai dentro do TLS, antes do `Hello`, e nada é fixado.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quem_atende_com_um_certificado_que_nao_comeca_pelos_bits_do_codigo_e_recusado() {
    let _vaga = vaga::minha();
    let vitima = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    let codigo = CodigoDoServidor::da_impressao_hex(vitima).unwrap();
    let ponto = subir_o_ponto();
    let (impostor, _encontro) = registrado(ponto, Some(vitima)).await;
    assert!(!codigo.confere_impressao_hex(impostor.fingerprint()));

    let pins = Arc::new(MemoryPinStore::new());
    let falha = Chegada::para_o_codigo_do_servidor(
        modelo(codigo, Esperada::CodigoDoServidor(codigo)),
        Some(ponto.to_string()),
    )
    .chegar(chave(), Arc::clone(&pins) as Arc<dyn PinStore>)
    .await
    .expect_err("o impostor entrou no lugar do servidor do código");
    assert_eq!(
        falha.motivo(),
        &ConnectError::InviteMismatch {
            expected: codigo.to_string(),
            offered: impostor.fingerprint().to_owned(),
        },
        "a recusa não disse o código esperado e a impressão de quem atendeu"
    );
    assert_eq!(
        pins.pinned(&format!("#{codigo}")),
        None,
        "a recusa fixou a chave do impostor"
    );
    impostor.shutdown();
}

/// **Pela ponte**, como o app entra: o alvo `#CÓDIGO`, sem endereço, sem
/// impressão e sem bilhete. O primeiro contato é conferido, a impressão a
/// guardar na lista é a inteira, e a volta com ela é `Known`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pela_ponte_o_alvo_do_codigo_entra_e_a_volta_confere_a_impressao_inteira() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let (daemon, _encontro) = registrado(ponto, None).await;
    let codigo = CodigoDoServidor::ler(&o_que_se_manda(daemon.fingerprint())).unwrap();

    let casa = tempfile::tempdir().unwrap();
    std::fs::write(casa.path().join("identity.key"), [2_u8; 32]).unwrap();
    let home = casa.path().display().to_string();
    let _ponto_da_casa =
        seele_ffi::costura_de_teste::usar_o_ponto_nesta_casa(&home, &ponto.to_string());
    let config = |impressao: Option<String>| seele_ffi::ConnectConfig {
        server: seele_ffi::alvo_do_codigo_do_servidor(&codigo),
        alternate_servers: Vec::new(),
        nickname: "visita".into(),
        home: home.clone(),
        join_secret: None,
        expected_fingerprint: impressao,
        codigo_esperado: None,
        bilhete: None,
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    };

    let primeira = config(None);
    let (conexao, confianca) =
        tokio::task::spawn_blocking(move || seele_ffi::Connection::connect(primeira))
            .await
            .unwrap()
            .unwrap_or_else(|falha| panic!("a ponte não entrou pelo código: {falha:?}"));
    assert_eq!(
        confianca,
        seele_ffi::Trust::FirstContactVerified {
            fingerprint: daemon.fingerprint().to_owned()
        }
    );
    assert_eq!(
        conexao.codigo_da_ligacao(),
        None,
        "entrar num servidor não é ligar"
    );
    // O que o `connect` do app grava na lista de servidores, sob `#CÓDIGO`.
    let guardada = seele_ffi::impressao_a_guardar(&confianca, None, None);
    assert_eq!(guardada.as_deref(), Some(daemon.fingerprint()));
    let saiu =
        tokio::task::spawn_blocking(move || conexao.encerrar_e_esperar(Duration::from_secs(5)))
            .await
            .unwrap();
    assert!(saiu, "a primeira entrada não se despediu em 5 s");

    let volta = config(guardada);
    let (conexao, confianca) =
        tokio::task::spawn_blocking(move || seele_ffi::Connection::connect(volta))
            .await
            .unwrap()
            .unwrap_or_else(|falha| panic!("a volta pela ponte não entrou: {falha:?}"));
    assert_eq!(confianca, seele_ffi::Trust::Known);
    let saiu =
        tokio::task::spawn_blocking(move || conexao.encerrar_e_esperar(Duration::from_secs(5)))
            .await
            .unwrap();
    assert!(saiu, "a volta não se despediu em 5 s");
    daemon.shutdown();
}

/// **O convite não chega ao impostor** (revisão do B1). O impostor tem um
/// convite de uso único no banco dele; quem entra pelo código o leva, e a
/// entrada cai dentro do TLS, antes do `Hello`. Quem prova que o `Hello` não
/// saiu é o convite: ele continua valendo, e outra chave, com outro apelido,
/// entra com ele direto no impostor, pela impressão dele. Se o `Hello` da
/// entrada pelo código tivesse saído, o convite estaria gasto (o molde é
/// `a_impressao_que_nao_confere_nao_gasta_o_convite`, em `convite.rs`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_convite_nao_chega_a_quem_atende_com_outro_certificado() {
    let _vaga = vaga::minha();
    let vitima = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    let codigo = CodigoDoServidor::da_impressao_hex(vitima).unwrap();
    let pasta = tempfile::tempdir().unwrap();
    let banco = pasta.path().join("seele.db");
    let convite = {
        let mut persistence =
            seele_server::persistence::Persistence::open(&Location::File(banco.clone())).unwrap();
        seele_server::admissao::criar_convite(&mut persistence, "para a visita").unwrap()
    };
    let ponto = subir_o_ponto();
    let (impostor, _encontro) = registrado_com(ponto, Some(vitima), Location::File(banco)).await;

    let pins = Arc::new(MemoryPinStore::new());
    let mut com_convite = modelo(codigo, Esperada::CodigoDoServidor(codigo));
    com_convite.segredo = Some(convite.clone());
    let falha = Chegada::para_o_codigo_do_servidor(com_convite, Some(ponto.to_string()))
        .chegar(chave(), Arc::clone(&pins) as Arc<dyn PinStore>)
        .await
        .expect_err("o impostor entrou no lugar do servidor do código");
    assert!(
        matches!(falha.motivo(), ConnectError::InviteMismatch { .. }),
        "{falha}"
    );
    tokio::time::timeout(Duration::from_secs(10), impostor.wait_idle())
        .await
        .expect("a conexão recusada continuou de pé no impostor");

    // O mesmo convite, outra chave e outro apelido, direto no impostor.
    let endereco = SocketAddr::from((
        std::net::Ipv4Addr::LOCALHOST,
        impostor.local_addr().unwrap().port(),
    ));
    let direto = Destino {
        servidor: endereco,
        nome_tls: "localhost".into(),
        chave_do_pin: endereco.to_string(),
        apelido: "outra".into(),
        segredo: Some(convite),
        esperada: Some(Esperada::Certificado(impostor.fingerprint().to_owned())),
        o_pino_prova_o_servidor: true,
        aceito: None,
    };
    let entrou = seele_core::enlace::Enlace::conectar(
        direto,
        ed25519_dalek::SigningKey::from_bytes(&[9; 32]),
        Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
    )
    .await
    .expect("o convite foi gasto: o `Hello` da entrada pelo código saiu antes da conferência");
    drop(entrou);
    impostor.shutdown();
}

/// **O convite curto `seele://CÓDIGO`, colado, entra pela ponte** (ADR 0069,
/// emenda de 30/11/2026): a leitura do texto colado (`ler_entrada`) dá o
/// código, o alvo `#CÓDIGO` e o convite, e a ponte entra com eles, conferindo
/// o certificado pelo código.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_convite_curto_colado_entra_pela_ponte() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let (daemon, _encontro) = registrado(ponto, None).await;
    let codigo = CodigoDoServidor::ler(&o_que_se_manda(daemon.fingerprint())).unwrap();
    let colado = seele_proto::uri::LinkCurto::novo(codigo)
        .com_token("7K4MNPQRSTVWXYZ23456")
        .link_do_app()
        .unwrap();
    assert!(
        colado.starts_with("seele://") && !colado.contains("fp="),
        "{colado}"
    );

    let seele_ffi::entrada::Entrada::CodigoDoServidor(curto) =
        seele_ffi::entrada::ler_entrada(&colado)
    else {
        panic!("o convite curto colado não foi lido como código do servidor: {colado}");
    };
    assert_eq!(curto.codigo, codigo);
    assert_eq!(curto.token.as_deref(), Some("7K4MNPQRSTVWXYZ23456"));

    let casa = tempfile::tempdir().unwrap();
    std::fs::write(casa.path().join("identity.key"), [3_u8; 32]).unwrap();
    let home = casa.path().display().to_string();
    let _ponto_da_casa =
        seele_ffi::costura_de_teste::usar_o_ponto_nesta_casa(&home, &ponto.to_string());
    let config = seele_ffi::ConnectConfig {
        server: seele_ffi::alvo_do_codigo_do_servidor(&curto.codigo),
        alternate_servers: Vec::new(),
        nickname: "visita".into(),
        home: home.clone(),
        join_secret: curto.token.clone(),
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    };
    let (conexao, confianca) =
        tokio::task::spawn_blocking(move || seele_ffi::Connection::connect(config))
            .await
            .unwrap()
            .unwrap_or_else(|falha| panic!("o convite curto não entrou pela ponte: {falha:?}"));
    assert_eq!(
        confianca,
        seele_ffi::Trust::FirstContactVerified {
            fingerprint: daemon.fingerprint().to_owned()
        }
    );
    let saiu =
        tokio::task::spawn_blocking(move || conexao.encerrar_e_esperar(Duration::from_secs(5)))
            .await
            .unwrap();
    assert!(saiu, "a entrada pelo convite curto não se despediu em 5 s");
    daemon.shutdown();
}
