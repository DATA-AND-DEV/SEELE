//! **O cliente TURN do enlace (P1) contra o repasse de verdade (P2)**: os dois
//! foram escritos em paralelo, cada um com o seu par de teste, e é aqui que se
//! prova que falam o mesmo TURN. A ligação só abre pelo repasse — o anfitrião
//! atrás de um NAT que não deixa entrar quem liga —, com a credencial presa ao
//! par, como a ponte de um amigo vai emitir.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs,
    unreachable_pub
)]

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use seele_enlace::teste::turn::NatDeTeste;
use seele_enlace::{
    sortear_credencial, CertificadoDtls, ConfigDoAnfitriao, Discagem, OrigemDoRelay, Pino, Ponta,
    Relay,
};
use seele_repasse::{Config, Repasse};

const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

#[tokio::test]
async fn a_ligacao_abre_pelo_repasse_de_um_amigo() {
    let repasse = Repasse::subir(Config::nova(SocketAddr::new(LOOPBACK, 0))).unwrap();
    let certificado = CertificadoDtls::efemero().unwrap();
    let host = Ponta::abrir(
        SocketAddr::new(LOOPBACK, 0),
        Some(ConfigDoAnfitriao::novo(certificado.clone())),
    )
    .await
    .unwrap();
    let cli = Ponta::abrir(SocketAddr::new(LOOPBACK, 0), None)
        .await
        .unwrap();

    // A credencial vale para o par: quem liga, e qualquer porta do IP do outro
    // lado (o NAT do anfitrião escolhe a dele).
    let (usuario, senha) = repasse.emitir(
        [cli.local_addr(), SocketAddr::new(LOOPBACK, 0)],
        Duration::from_secs(600),
    );
    let relay = Relay {
        endereco: repasse.endereco(),
        usuario,
        senha,
        origem: OrigemDoRelay::Repasse {
            nome: "Maria".to_owned(),
        },
    };
    let alocacao = cli
        .alocar(relay, vec![LOOPBACK])
        .await
        .expect("o repasse não alocou para o cliente do enlace");

    let nat = NatDeTeste::montar(host.local_addr()).await;
    let face = nat.abrir_para(alocacao.relayed()).await;
    let u = sortear_credencial();
    assert_eq!(host.chamado(&u, &[face]), 1);
    let mut discagem = Discagem::nova(vec![nat.fora()], Pino::Impressao(certificado.impressao()));
    discagem.credencial = Some(u);
    let (discou, chegou) = tokio::join!(
        cli.discar_com_relays(discagem, vec![alocacao.clone()]),
        async {
            tokio::time::timeout(Duration::from_secs(15), host.aceitar())
                .await
                .expect("o anfitrião não recebeu ninguém em 15 s")
                .expect("a ponta do anfitrião fechou")
        }
    );
    let a = discou.expect("a discagem pelo repasse falhou");
    assert_eq!(
        a.relay(),
        Some(OrigemDoRelay::Repasse {
            nome: "Maria".to_owned()
        })
    );

    let (mut a_envio, _a_recebe) = a.controle().unwrap();
    let (_b_envio, mut b_recebe) = chegou.controle().unwrap();
    a_envio.write_all(b"pelo pc da maria").await.unwrap();
    let mut buf = [0_u8; 16];
    tokio::time::timeout(Duration::from_secs(5), b_recebe.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"pelo pc da maria");

    assert!(alocacao.bytes_enviados() > 0 && alocacao.bytes_recebidos() > 0);
    assert!(
        repasse.uso().usado_no_mes > 0,
        "o repasse contou o que passou"
    );
}
