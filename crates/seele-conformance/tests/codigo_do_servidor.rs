//! **Quem tem só o código de um servidor acha o servidor e confere quem
//! atende** (ADR 0069), com as peças de verdade, na mesma máquina.
//!
//! Sobem um `seele-encontro` real (o `Ponto`, e o `Sinal` do `POST /sinal/1`
//! no mesmo quarto) e um `seeled` real que se registra nele pelo `MORA3`, como
//! um servidor guardado faz. Quem liga recebe **só o texto do código**
//! (`XXXXX-XXXXX-XXXXX-XXXXX`), e nada do convite: nem endereço, nem `fp=`, nem
//! bilhete. Dele tira as marcas (`CodigoDoServidor::marcas`), chama pelo sinal
//! e recebe um `AQUI` com o endereço **e a impressão** que o servidor disse no
//! `ATENDE`; confere a impressão contra o código, e disca com ela como o pino
//! do DTLS. É o caminho da página.
//!
//! E o caminho do app, pelo ENC/3 em UDP: o `CHAMA` acha o endereço só com as
//! marcas do código, o `AQUI` do ENC/3 continua sem a impressão, e quem liga
//! confere o certificado que o DTLS mostra contra o código.
//!
//! E o caso hostil: quem ocupa as marcas do código e atende dizendo outra
//! impressão é pego pela conferência; e quem atende dizendo a impressão certa,
//! sem ter o certificado dela, é pego pelo DTLS. O ponto não decide em quem se
//! confia: ele repassa o que foi dito.
//!
//! **NAT real não é medido aqui**: tudo é laço local, como em
//! `enc3_ponta_a_ponta.rs`. Nada fala com a produção: o ponto é local, e o
//! `seele-server` vem com o guarda `recusar-encontro-de-producao`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::io::{Read, Write};
use std::net::{Ipv6Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use seele_proto::codigo_do_servidor::{impressao_de_hex, CodigoDoServidor};
use seele_proto::encontro::{
    self, Atende, Chama, Credencial, Marcas, Resposta3, RespostaDoSinal, Vizinhanca,
};
use seele_server::alcance::encontro::{abrir, Convocacao, Encontro, PeloServidor};
use seele_server::alcance::Escuta;
use seele_server::persistence::Location;
use seele_server::transporte::{Discagem, FalhaAoDiscar, Pino, Ponta};
use seele_server::{Daemon, ServerConfig};

const LOCAL: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);

/// Um ponto de encontro de verdade e o sinal dele, no mesmo quarto, cada um
/// numa linha de execução própria. Devolve o endereço UDP do ponto e o TCP do
/// sinal.
fn ponto_e_sinal() -> (SocketAddr, SocketAddr) {
    let ponto = seele_encontro::Ponto::abrir(LOCAL, Vizinhanca::TambemAqui).expect("o ponto");
    let endereco = ponto.endereco().expect("o endereço do ponto");
    let sinal = seele_encontro::sinal::Sinal::abrir(
        LOCAL,
        ponto.quarto(),
        Vizinhanca::TambemAqui,
        vec![seele_encontro::sinal::origem_do_produto()],
    )
    .expect("o sinal");
    let do_sinal = sinal.endereco().expect("o endereço do sinal");
    std::thread::spawn(move || {
        let _ = ponto.servir();
    });
    std::thread::spawn(move || {
        let _ = sinal.servir();
    });
    (endereco, do_sinal)
}

/// Um `seeled` de verdade em `[::]` de pilha dupla, registrado no ponto com
/// as marcas e a impressão de `impressao_digital`. Para o servidor honesto, é
/// a dele; para o impostor, a de outro.
async fn registrado(ponto: SocketAddr, impressao_digital: Option<&str>) -> (Arc<Daemon>, Encontro) {
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        database: Location::Memory,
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

fn credencial(u: &str) -> Credencial {
    Credencial::nova(u).expect("um U de 32 alfanuméricos")
}

/// O `POST /sinal/1` da página, com a origem do produto. Devolve o corpo.
fn post(sinal: SocketAddr, corpo: &str) -> String {
    let mut conexao = TcpStream::connect(sinal).expect("o sinal atende");
    conexao
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    write!(
        conexao,
        "POST /sinal/1 HTTP/1.1\r\nHost: x\r\nOrigin: {}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{corpo}",
        seele_encontro::sinal::origem_do_produto(),
        corpo.len()
    )
    .unwrap();
    let mut texto = String::new();
    conexao.read_to_string(&mut texto).unwrap();
    let (cabecalho, corpo) = texto.split_once("\r\n\r\n").expect("uma resposta HTTP");
    assert!(cabecalho.starts_with("HTTP/1.1 200"), "{cabecalho}");
    corpo.to_owned()
}

/// Chama pelo sinal com as marcas do código, levando `candidato` (a ponta de
/// quem liga) e o `U`, e lê a resposta.
async fn chamar_pelo_sinal(
    sinal: SocketAddr,
    marcas: &Marcas,
    u: &str,
    candidato: SocketAddr,
) -> RespostaDoSinal {
    let corpo = encontro::pedido_do_sinal(&Chama {
        servidor: marcas.servidor().clone(),
        escuta: marcas.escuta().clone(),
        credencial: credencial(u),
        candidatos: vec![candidato],
    });
    let resposta = tokio::task::spawn_blocking(move || post(sinal, &corpo))
        .await
        .unwrap();
    encontro::ler_resposta_do_sinal(&resposta)
        .unwrap_or_else(|| panic!("o sinal respondeu uma linha que não se lê: {resposta}"))
}

/// O texto que o anfitrião manda numa conversa: o código, e mais nada.
fn o_que_se_manda(daemon: &Daemon) -> String {
    CodigoDoServidor::da_impressao_hex(daemon.fingerprint())
        .expect("a impressão de um seeled é um SHA-256 em hexadecimal")
        .to_string()
}

/// **O caminho da página**: só o código, o sinal, o `AQUI` com a impressão
/// que confere, e o DTLS fechado com ela.
#[tokio::test(flavor = "multi_thread")]
async fn quem_tem_so_o_codigo_acha_o_servidor_pelo_sinal_e_entra_com_a_impressao_que_confere() {
    let (ponto, sinal) = ponto_e_sinal();
    let (daemon, _encontro) = registrado(ponto, None).await;
    let texto = o_que_se_manda(&daemon);

    // Daqui para baixo, quem liga só sabe o texto.
    let codigo = CodigoDoServidor::ler(&texto).expect("o código se lê");
    let quem_liga = Ponta::abrir(LOCAL, None).await.expect("a ponta");
    let u = seele_server::transporte::sortear_credencial();
    let resposta = chamar_pelo_sinal(sinal, &codigo.marcas(), &u, quem_liga.local_addr()).await;
    let RespostaDoSinal::Aqui {
        endereco,
        impressao: Some(impressao),
        ..
    } = resposta
    else {
        panic!("o sinal não devolveu AQUI com a impressão: {resposta:?}");
    };
    assert_eq!(endereco.port(), daemon.local_addr().unwrap().port());
    assert!(
        codigo.confere_impressao(&impressao),
        "a impressão que o servidor disse não confere com o código dele"
    );
    assert_eq!(Some(impressao), impressao_de_hex(daemon.fingerprint()));

    // E a impressão do ponto, conferida contra o código, é a do DTLS: a
    // discagem com ela de pino entra.
    let mut discagem = Discagem::nova(vec![endereco], Pino::Impressao(impressao));
    discagem.credencial = Some(u);
    let conexao = quem_liga
        .discar(discagem)
        .await
        .expect("a discagem com a impressão que o código conferiu");
    assert_eq!(conexao.impressao_dtls_do_par(), impressao);
    daemon.shutdown();
}

/// **O caminho do app**: o `CHAMA` pelo ENC/3 acha o endereço só com as
/// marcas do código. O `AQUI` do ENC/3 não ganhou campo, e quem liga confere
/// contra o código o certificado que o DTLS mostra.
#[tokio::test(flavor = "multi_thread")]
async fn o_chama_por_udp_acha_o_endereco_so_com_as_marcas_do_codigo() {
    let (ponto, _) = ponto_e_sinal();
    let (daemon, _encontro) = registrado(ponto, None).await;
    let codigo = CodigoDoServidor::ler(&o_que_se_manda(&daemon)).unwrap();
    let marcas = codigo.marcas();

    let quem_liga = Ponta::abrir(LOCAL, None).await.expect("a ponta");
    let mut caixa = quem_liga.mensagens_enc().expect("a caixa");
    let u = seele_server::transporte::sortear_credencial();
    let pedido = encontro::chama(&Chama {
        servidor: marcas.servidor().clone(),
        escuta: marcas.escuta().clone(),
        credencial: credencial(&u),
        candidatos: Vec::new(),
    });
    quem_liga
        .enviar_bruto(ponto, &pedido)
        .expect("o CHAMA saiu");
    let ate = tokio::time::Instant::now() + Duration::from_secs(6);
    let mut achado = None;
    while let Ok(Some((de, bytes))) = tokio::time::timeout_at(ate, caixa.recv()).await {
        if de.ip().to_canonical() != ponto.ip().to_canonical() {
            continue;
        }
        if let Some(resposta) = encontro::ler_resposta3(&bytes) {
            assert_eq!(
                bytes,
                encontro::resposta3(&resposta),
                "o AQUI do ENC/3 não é mais o datagrama de sempre"
            );
            achado = Some(resposta);
            break;
        }
    }
    let Some(Resposta3::Aqui {
        marca, endereco, ..
    }) = achado
    else {
        panic!("o ponto não devolveu AQUI pelo ENC/3: {achado:?}");
    };
    assert_eq!(&marca, marcas.servidor());
    assert_eq!(endereco.port(), daemon.local_addr().unwrap().port());

    let mut discagem = Discagem::nova(vec![endereco], Pino::Qualquer);
    discagem.credencial = Some(u);
    let conexao = quem_liga
        .discar(discagem)
        .await
        .expect("a discagem pelo AQUI");
    assert!(
        codigo.confere_impressao(&conexao.impressao_dtls_do_par()),
        "o certificado que o DTLS mostrou não confere com o código"
    );
    daemon.shutdown();
}

/// Uma escuta de mentira num socket cru: registra as duas marcas e atende o
/// próximo `CHAMADO` dizendo `dita` como a impressão.
async fn impostor_cru(ponto: SocketAddr, marcas: &Marcas, dita: [u8; 32]) {
    let socket = tokio::net::UdpSocket::bind(LOCAL).await.unwrap();
    let mut balde = [0_u8; encontro::TAMANHO3 + 1];
    let mut cookie = None;
    let mut morou = false;
    for _ in 0..3 {
        for marca in [marcas.escuta(), marcas.servidor()] {
            socket
                .send_to(&encontro::mora3(marca, cookie.as_ref()), ponto)
                .await
                .unwrap();
        }
        let ate = tokio::time::Instant::now() + Duration::from_millis(500);
        while let Ok(Ok((n, _))) = tokio::time::timeout_at(ate, socket.recv_from(&mut balde)).await
        {
            match encontro::ler_resposta3(&balde[..n]) {
                Some(Resposta3::Desafio { cookie: c, .. }) => cookie = Some(c),
                Some(Resposta3::Morou { .. }) => morou = true,
                _ => {}
            }
        }
        if morou {
            break;
        }
    }
    assert!(morou, "o impostor não se registrou");
    let endereco = socket.local_addr().unwrap();
    let escuta = marcas.escuta().clone();
    tokio::spawn(async move {
        let mut balde = [0_u8; encontro::TAMANHO3 + 1];
        while let Ok((n, de)) = socket.recv_from(&mut balde).await {
            if let Some(Resposta3::Chamado(chamado)) = encontro::ler_resposta3(&balde[..n]) {
                let atende = encontro::atende(&Atende {
                    escuta: escuta.clone(),
                    id: chamado.id,
                    endereco,
                    dicas: Vec::new(),
                    impressao: Some(dita),
                });
                let _ = socket.send_to(&atende, de).await;
            }
        }
    });
}

/// **Quem ocupa as marcas e diz outra impressão é pego pela conferência.**
/// As marcas são os 64 primeiros bits; o código confere 95. Uma impressão com
/// os mesmos 64 (o mesmo lugar no quarto) e outro bit entre o 64º e o 95º
/// não passa, e uma qualquer, menos ainda.
#[tokio::test(flavor = "multi_thread")]
async fn quem_ocupa_as_marcas_e_diz_outra_impressao_e_pego_pela_conferencia() {
    let vitima = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    let codigo = CodigoDoServidor::da_impressao_hex(vitima).unwrap();
    let verdadeira = impressao_de_hex(vitima).unwrap();
    let mut mesmas_marcas = verdadeira;
    mesmas_marcas[10] ^= 0x01;
    assert_eq!(
        CodigoDoServidor::da_impressao(&mesmas_marcas).marcas(),
        codigo.marcas(),
        "o caso de teste devia dividir as marcas com a vítima"
    );

    for dita in [mesmas_marcas, [0x5A; 32]] {
        let (ponto, sinal) = ponto_e_sinal();
        impostor_cru(ponto, &codigo.marcas(), dita).await;
        let u = seele_server::transporte::sortear_credencial();
        let resposta = chamar_pelo_sinal(
            sinal,
            &codigo.marcas(),
            &u,
            "127.0.0.1:51000".parse().unwrap(),
        )
        .await;
        let RespostaDoSinal::Aqui {
            impressao: Some(recebida),
            ..
        } = resposta
        else {
            panic!("o sinal não devolveu o AQUI do impostor: {resposta:?}");
        };
        assert_eq!(recebida, dita, "o ponto mudou a impressão que foi dita");
        assert!(
            !codigo.confere_impressao(&recebida),
            "a impressão de quem ocupou as marcas passou na conferência do código"
        );
    }
}

/// **Quem ocupa as marcas e diz a impressão certa, sem ter o certificado
/// dela, é pego pelo DTLS.** A conferência do código passa (a impressão dita é
/// a da vítima), e a discagem com ela de pino cai no aperto: o impostor só
/// consegue «não entra».
#[tokio::test(flavor = "multi_thread")]
async fn quem_diz_a_impressao_certa_sem_o_certificado_dela_e_pego_pelo_dtls() {
    let vitima = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    let codigo = CodigoDoServidor::da_impressao_hex(vitima).unwrap();
    let (ponto, sinal) = ponto_e_sinal();
    // Um seeled de verdade, com o certificado dele, registrado com as marcas
    // e a impressão da vítima.
    let (impostor, _encontro) = registrado(ponto, Some(vitima)).await;
    assert!(!codigo.confere_impressao_hex(impostor.fingerprint()));

    let quem_liga = Ponta::abrir(LOCAL, None).await.expect("a ponta");
    let u = seele_server::transporte::sortear_credencial();
    let resposta = chamar_pelo_sinal(sinal, &codigo.marcas(), &u, quem_liga.local_addr()).await;
    let RespostaDoSinal::Aqui {
        endereco,
        impressao: Some(impressao),
        ..
    } = resposta
    else {
        panic!("o sinal não devolveu o AQUI do impostor: {resposta:?}");
    };
    assert!(
        codigo.confere_impressao(&impressao),
        "o impostor disse a impressão da vítima, e ela confere com o código"
    );
    let mut discagem = Discagem::nova(vec![endereco], Pino::Impressao(impressao));
    discagem.credencial = Some(u);
    discagem.prazo = Duration::from_secs(5);
    let falha = quem_liga
        .discar(discagem)
        .await
        .expect_err("o impostor entrou com o certificado dele no lugar do da vítima");
    assert!(
        matches!(falha, FalhaAoDiscar::ImpressaoDiferente { .. }),
        "{falha:?}"
    );
    impostor.shutdown();
}
