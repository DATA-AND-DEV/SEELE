//! **O relay de quem hospeda, do lado do anfitrião** (plano de alcance, onda
//! 3, parte H): o anfitrião aloca no relay **dele**, e quem liga — sem relay
//! nenhum — entra pelo endereço no relay como entraria por qualquer candidato.
//!
//! O anfitrião fica atrás de um NAT de mentira que não deixa entrar quem liga:
//! o único caminho é o endereço no relay do anfitrião, que o `ATENDE` diria a
//! quem liga. O que entra pela alocação chega desembrulhado e passa pelos
//! mesmos portões; o que sai pelo candidato `relay` local vai embrulhado.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub
)]

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::time::Duration;

use seele_enlace::teste::turn::{NatDeTeste, TurnDeTeste};
use seele_enlace::{
    sortear_credencial, CertificadoDtls, Conexao, ConfigDoAnfitriao, Discagem, OrigemDoRelay, Pino,
    Ponta,
};

const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

async fn anfitriao() -> (Ponta, CertificadoDtls) {
    let certificado = CertificadoDtls::efemero().unwrap();
    let ponta = Ponta::abrir(
        SocketAddr::new(LOOPBACK, 0),
        Some(ConfigDoAnfitriao::novo(certificado.clone())),
    )
    .await
    .unwrap();
    (ponta, certificado)
}

async fn aceitar(host: &Ponta) -> Conexao {
    tokio::time::timeout(Duration::from_secs(15), host.aceitar())
        .await
        .expect("o anfitrião não recebeu ninguém em 15 s")
        .expect("a ponta do anfitrião fechou")
}

async fn conversar(a: &Conexao, b: &Conexao) {
    let (mut a_envio, mut a_recebe) = a.controle().unwrap();
    let (mut b_envio, mut b_recebe) = b.controle().unwrap();
    a_envio.write_all(b"pelo relay dela").await.unwrap();
    let mut buf = [0_u8; 15];
    tokio::time::timeout(Duration::from_secs(5), b_recebe.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"pelo relay dela");
    b_envio.write_all(b"e de volta").await.unwrap();
    let mut buf = [0_u8; 10];
    tokio::time::timeout(Duration::from_secs(5), a_recebe.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"e de volta");
}

/// **O caso**: quem liga não tem relay, o NAT do anfitrião não o deixa
/// entrar, e o anfitrião aloca no relay dele ao atender a segunda chamada. A
/// ligação abre pelo endereço no relay do anfitrião, a conversa atravessa, e
/// a conta é da alocação do anfitrião.
#[tokio::test]
async fn quem_liga_sem_relay_entra_pelo_relay_do_anfitriao() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, certificado) = anfitriao().await;
    let cli = Ponta::abrir(SocketAddr::new(LOOPBACK, 0), None)
        .await
        .unwrap();

    // O anfitrião aloca, com a permissão para o IP de quem liga.
    let alocacao = host
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .expect("o anfitrião não alocou");

    // O NAT do anfitrião não deixa entrar ninguém de fora: o caminho direto
    // está fechado. O `CHAMADO` traz o candidato de quem liga como o
    // anfitrião o veria, e o furo por ele não chega a lugar nenhum.
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let morto = std::net::UdpSocket::bind(SocketAddr::new(LOOPBACK, 0)).unwrap();
    let face_morta = nat.abrir_para(morto.local_addr().unwrap()).await;
    let u = sortear_credencial();
    assert_eq!(
        host.chamado_com_relays(&u, &[face_morta], vec![alocacao.clone()]),
        1
    );

    // Quem liga disca o endereço público (fechado) e o endereço no relay do
    // anfitrião, que o `AQUI` lhe deu, como dois candidatos quaisquer.
    let mut discagem = Discagem::nova(
        vec![nat.fora(), alocacao.relayed()],
        Pino::Impressao(certificado.impressao()),
    );
    discagem.credencial = Some(u);
    let (discou, chegou) = tokio::join!(cli.discar(discagem), aceitar(&host));
    let a = discou.expect("a discagem pelo relay do anfitrião falhou");
    let b = chegou;
    assert_eq!(a.relay(), None, "quem liga não alocou nada");
    assert_eq!(a.remote_address(), alocacao.relayed());
    assert_eq!(
        b.relay(),
        Some(OrigemDoRelay::SuaCloudflare),
        "o caminho do anfitrião é o relay dele"
    );

    conversar(&a, &b).await;

    assert!(nat.largados() > 0, "o caminho direto foi tentado e largado");
    assert!(turn.contas.repassados.load(Ordering::Relaxed) > 0);
    assert!(alocacao.bytes_enviados() > 0 && alocacao.bytes_recebidos() > 0);
}

/// **Sem alocação, o `CHAMADO` é o de sempre**: `chamado_com_relays` sem
/// relay nenhum é o `chamado`, e o caminho direto abre direto.
#[tokio::test]
async fn sem_alocacao_o_chamado_e_o_de_sempre() {
    let (host, certificado) = anfitriao().await;
    let cli = Ponta::abrir(SocketAddr::new(LOOPBACK, 0), None)
        .await
        .unwrap();
    let u = sortear_credencial();
    assert_eq!(
        host.chamado_com_relays(&u, &[cli.local_addr()], Vec::new()),
        1
    );
    let mut discagem = Discagem::nova(
        vec![host.local_addr()],
        Pino::Impressao(certificado.impressao()),
    );
    discagem.credencial = Some(u);
    let (discou, chegou) = tokio::join!(cli.discar(discagem), aceitar(&host));
    let a = discou.unwrap();
    assert_eq!(a.relay(), None);
    assert_eq!(chegou.relay(), None);
    conversar(&a, &chegou).await;
}

/// **O `CHAMADO` repetido** (o ponto repassa cada repetição do `CHAMA`) com a
/// mesma alocação não junta o candidato duas vezes, e a ligação abre.
#[tokio::test]
async fn o_chamado_repetido_com_a_mesma_alocacao_abre_igual() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, certificado) = anfitriao().await;
    let cli = Ponta::abrir(SocketAddr::new(LOOPBACK, 0), None)
        .await
        .unwrap();
    let alocacao = host
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let morto = std::net::UdpSocket::bind(SocketAddr::new(LOOPBACK, 0)).unwrap();
    let face_morta = nat.abrir_para(morto.local_addr().unwrap()).await;
    let u = sortear_credencial();
    for _ in 0..3 {
        host.chamado_com_relays(&u, &[face_morta], vec![alocacao.clone()]);
    }
    let mut discagem = Discagem::nova(
        vec![alocacao.relayed()],
        Pino::Impressao(certificado.impressao()),
    );
    discagem.credencial = Some(u);
    let (discou, chegou) = tokio::join!(cli.discar(discagem), aceitar(&host));
    let a = discou.expect("a discagem falhou");
    assert_eq!(chegou.relay(), Some(OrigemDoRelay::SuaCloudflare));
    conversar(&a, &chegou).await;
    assert_eq!(
        turn.contas.allocates.load(Ordering::Relaxed),
        2,
        "um 401 e um Allocate"
    );
}

/// **Uma alocação por servidor**: o TURN dá uma por 5-tupla, e a ponta é um
/// socket só. Pedir de novo o mesmo servidor, com a primeira viva, devolve a
/// mesma alocação (com a permissão para os IPs novos), sem Allocate novo; com
/// todas as cópias soltas, a próxima é uma alocação nova.
#[tokio::test]
async fn pedir_de_novo_o_mesmo_servidor_devolve_a_alocacao_viva() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, _) = anfitriao().await;
    let primeira = host
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    let segunda = host
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    assert_eq!(primeira, segunda);
    assert!(primeira.uso().mesma_alocacao(&segunda.uso()));
    assert_eq!(
        turn.contas.allocates.load(Ordering::Relaxed),
        2,
        "um 401 e um Allocate"
    );
    drop((primeira, segunda));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(turn.contas.liberacoes.load(Ordering::Relaxed), 1);
    let terceira = host
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    assert!(terceira.viva());
    assert_eq!(turn.contas.allocates.load(Ordering::Relaxed), 4);
}

/// Dois pedidos ao mesmo servidor **ao mesmo tempo** (o anfitrião atendendo
/// duas pessoas de uma vez): o segundo espera a alocação do primeiro, e os
/// dois recebem a mesma.
#[tokio::test]
async fn dois_pedidos_ao_mesmo_tempo_recebem_a_mesma_alocacao() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, _) = anfitriao().await;
    let (a, b) = tokio::join!(
        host.alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK]),
        host.alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK]),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(a, b);
    assert_eq!(
        turn.contas.allocates.load(Ordering::Relaxed),
        2,
        "um 401 e um Allocate"
    );
    assert_eq!(turn.contas.vivas.load(Ordering::Relaxed), 1);
}
