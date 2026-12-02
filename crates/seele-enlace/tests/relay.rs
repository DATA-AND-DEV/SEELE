//! **O cliente TURN de ponta a ponta** (desenho de alcance, §1): duas `Ponta`s
//! de verdade, um servidor TURN de teste e um NAT de mentira na frente do
//! anfitrião. ICE, DTLS e SCTP inteiros; o que é de mentira é só a rede.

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

use seele_enlace::{
    sortear_credencial, CertificadoDtls, Conexao, ConfigDoAnfitriao, Discagem, FalhaDoRelay,
    OrigemDoRelay, Pino, Ponta,
};

use seele_enlace::teste::turn::{NatDeTeste, TurnDeTeste};

const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

fn rastro() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
}

async fn anfitriao() -> (Ponta, CertificadoDtls) {
    let certificado = CertificadoDtls::efemero().unwrap();
    let ponta = Ponta::abrir(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        Some(ConfigDoAnfitriao::novo(certificado.clone())),
    )
    .await
    .unwrap();
    (ponta, certificado)
}

async fn cliente() -> Ponta {
    Ponta::abrir(SocketAddr::from(([127, 0, 0, 1], 0)), None)
        .await
        .unwrap()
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
    a_envio.write_all(b"ola pelo relay").await.unwrap();
    let mut buf = [0_u8; 14];
    tokio::time::timeout(Duration::from_secs(5), b_recebe.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"ola pelo relay");
    b_envio.write_all(b"e de volta").await.unwrap();
    let mut buf = [0_u8; 10];
    tokio::time::timeout(Duration::from_secs(5), a_recebe.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"e de volta");
}

/// **O caso que o relay existe para resolver**: o anfitrião atrás de um NAT
/// que não deixa entrar quem liga, e quem liga sem caminho direto. O anfitrião
/// fica sabendo do endereço no relay (o `CHAMADO` da segunda chamada) e o
/// checa; a ligação abre pelo relay, a conversa atravessa, e os contadores da
/// alocação contam.
#[tokio::test]
async fn so_abre_pelo_relay_com_o_direto_bloqueado() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, certificado) = anfitriao().await;
    let cli = cliente().await;

    // Quem liga aloca, com a permissão para o IP do anfitrião já pedida.
    let alocacao = cli
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .expect("a alocação não deu");
    assert_eq!(alocacao.origem(), &OrigemDoRelay::SuaCloudflare);
    assert_eq!(alocacao.mapeado(), Some(cli.local_addr()));
    let relayed = alocacao.relayed();

    // O NAT do anfitrião só deixa entrar o endereço no relay.
    let nat = NatDeTeste::montar(host.local_addr()).await;
    let face = nat.abrir_para(relayed).await;
    let u = sortear_credencial();
    // O `CHAMADO` com o candidato do relay, como o anfitrião o recebe pelo
    // ponto (do lado de dentro do NAT: a face que fala com o relay).
    assert_eq!(host.chamado(&u, &[face]), 1);

    let mut discagem = Discagem::nova(vec![nat.fora()], Pino::Impressao(certificado.impressao()));
    discagem.credencial = Some(u);
    let (discou, chegou) = tokio::join!(
        cli.discar_com_relays(discagem, vec![alocacao.clone()]),
        aceitar(&host)
    );
    let a = discou.expect("a discagem pelo relay falhou");
    let b = chegou;
    assert_eq!(a.relay(), Some(OrigemDoRelay::SuaCloudflare));
    assert_eq!(a.remote_address(), nat.fora());
    assert_eq!(
        b.relay(),
        None,
        "o anfitrião não sabe que é relay: é um candidato"
    );

    conversar(&a, &b).await;

    assert!(
        nat.largados() > 0,
        "o caminho direto foi tentado e largado pelo NAT"
    );
    assert!(turn.contas.repassados.load(Ordering::Relaxed) > 0);
    assert!(alocacao.bytes_enviados() > 0);
    assert!(alocacao.bytes_recebidos() > 0);
    assert!(
        turn.contas.channel_data_do_cliente.load(Ordering::Relaxed) > 0,
        "depois do ChannelBind o repasse anda por ChannelData"
    );
}

/// **Ligação que abre direto não muda**: com uma alocação na discagem e o
/// caminho direto aberto, o ICE fica com o direto, e a conexão diz que não há
/// relay no caminho.
#[tokio::test]
async fn com_o_direto_aberto_o_caminho_fica_direto() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, certificado) = anfitriao().await;
    let cli = cliente().await;
    let alocacao = cli
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    let discagem = Discagem::nova(
        vec![host.local_addr()],
        Pino::Impressao(certificado.impressao()),
    );
    let (discou, chegou) = tokio::join!(
        cli.discar_com_relays(discagem, vec![alocacao]),
        aceitar(&host)
    );
    let a = discou.unwrap();
    assert_eq!(a.relay(), None);
    assert_eq!(a.remote_address(), host.local_addr());
    conversar(&a, &chegou).await;
}

/// Sem alocação, a discagem é a de sempre: nenhum Allocate sai.
#[tokio::test]
async fn sem_relay_nada_vai_ao_servidor_turn() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, certificado) = anfitriao().await;
    let cli = cliente().await;
    let discagem = Discagem::nova(
        vec![host.local_addr()],
        Pino::Impressao(certificado.impressao()),
    );
    let (discou, _chegou) = tokio::join!(cli.discar(discagem), aceitar(&host));
    assert_eq!(discou.unwrap().relay(), None);
    assert_eq!(turn.contas.allocates.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn credencial_errada_e_recusada() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let cli = cliente().await;
    let mut relay = turn.relay(OrigemDoRelay::Repasse {
        nome: "Maria".into(),
    });
    relay.senha = "errada".into();
    let falha = cli.alocar(relay, vec![LOOPBACK]).await.unwrap_err();
    assert_eq!(falha, FalhaDoRelay::CredencialRecusada);
    assert_eq!(turn.contas.vivas.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn relay_mudo_desiste_no_prazo() {
    rastro();
    let mudo = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let cli = cliente().await;
    let relay = seele_enlace::Relay {
        endereco: mudo.local_addr().unwrap(),
        usuario: "ana".into(),
        senha: "segredo".into(),
        origem: OrigemDoRelay::SuaCloudflare,
    };
    let inicio = std::time::Instant::now();
    let falha = cli.alocar(relay, vec![]).await.unwrap_err();
    assert_eq!(falha, FalhaDoRelay::SemResposta);
    assert!(inicio.elapsed() <= seele_enlace::relay::PRAZO_DA_ALOCACAO + Duration::from_secs(1));
}

/// A última cópia da alocação caiu: a ponta a libera no servidor (Refresh com
/// vida zero), sem esperar ela vencer lá.
#[tokio::test]
async fn soltar_a_alocacao_libera_no_servidor() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let cli = cliente().await;
    let alocacao = cli
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    assert_eq!(turn.contas.vivas.load(Ordering::Relaxed), 1);
    let copia = alocacao.clone();
    drop(alocacao);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        turn.contas.vivas.load(Ordering::Relaxed),
        1,
        "a cópia segura"
    );
    drop(copia);
    tokio::time::timeout(Duration::from_secs(3), async {
        while turn.contas.vivas.load(Ordering::Relaxed) != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a alocação não foi liberada");
    assert_eq!(turn.contas.liberacoes.load(Ordering::Relaxed), 1);
}

/// **A triagem não quebra o ENC/3**: um datagrama com primeiro byte na faixa
/// do ChannelData (64 a 79) de quem não é servidor TURN segue para a fila do
/// ponto de encontro, como antes; e lixo vindo do servidor TURN não vai.
#[tokio::test]
async fn channel_data_de_quem_nao_e_relay_segue_para_o_enc() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let cli = cliente().await;
    let _alocacao = cli
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    let mut enc = cli.mensagens_enc().unwrap();
    let estranho = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    estranho
        .send_to(b"@\x00\x00\x03abc", cli.local_addr())
        .await
        .unwrap();
    let (de, bytes) = tokio::time::timeout(Duration::from_secs(2), enc.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(de, estranho.local_addr().unwrap());
    assert_eq!(bytes, b"@\x00\x00\x03abc");
    assert!(enc.try_recv().is_err());
}

/// O uso guardado de uma alocação continua legível depois de ela ser
/// liberada, e não a segura viva.
#[tokio::test]
async fn o_uso_nao_segura_a_alocacao() {
    rastro();
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let cli = cliente().await;
    let alocacao = cli
        .alocar(turn.relay(OrigemDoRelay::SuaCloudflare), vec![LOOPBACK])
        .await
        .unwrap();
    let uso = alocacao.uso();
    assert!(uso.bytes_totais() > 0, "o Allocate e o desafio já contam");
    drop(alocacao);
    tokio::time::timeout(Duration::from_secs(3), async {
        while turn.contas.vivas.load(Ordering::Relaxed) != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("o uso segurou a alocação");
    assert!(!uso.viva());
    assert_eq!(uso.origem(), &OrigemDoRelay::SuaCloudflare);
}
