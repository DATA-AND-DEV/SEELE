//! **Os fluxos próprios saem no número que a sessão negociou** (reta final da
//! 2.0, 03/12/2026).
//!
//! Um servidor 1.2 fala do 10 ao 13 e negocia o 13 com um aplicativo 2.0. O
//! aplicativo carimbava o cabeçalho do anexo e o pedido de imagem com o
//! número desta build (16), e o servidor recusava o fluxo: a bancada da
//! sessão pela página 2.0 contra o servidor 1.2.0 mostrou o anexo «caindo»
//! logo depois de subir inteiro.
//!
//! O servidor de mentira aqui aperta a mão no 13 e lê o carimbo do primeiro
//! quadro de cada fluxo que o aplicativo abre.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use super::*;

/// O número que um servidor 1.2.0 negocia com quem fala do 10 ao 16.
const DA_1_2: u8 = 13;

/// O carimbo do primeiro quadro de cada fluxo que o aplicativo abriu.
struct Servidor {
    carimbos: mpsc::UnboundedReceiver<(&'static str, u8)>,
}

async fn enlace_com_servidor_13() -> (Enlace, Servidor) {
    let certificado = crate::transporte::CertificadoDtls::efemero().expect("certificado");
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("socket");
    let endereco = socket.local_addr().expect("endereço");
    let escuta = crate::transporte::Ponta::de_socket(
        socket,
        Some(crate::transporte::ConfigDoAnfitriao::novo(certificado)),
    )
    .expect("ponta");
    let (viu, carimbos) = mpsc::unbounded_channel::<(&'static str, u8)>();
    tokio::spawn(async move {
        let Some(conexao) = escuta.aceitar().await else {
            return;
        };
        let Some((mut envio, mut recebe)) = conexao.controle() else {
            return;
        };
        // `Hello` e `Response` ignorados: não há assinatura a conferir. O
        // `Challenge` sai no 13, e é dele que o cliente adota o número.
        let _ = crate::frame::read::<ClientMessage>(&mut recebe).await;
        let _ = crate::frame::write_em(
            &mut envio,
            DA_1_2,
            &ServerMessage::Challenge { nonce: vec![0; 32] },
        )
        .await;
        let _ = crate::frame::read::<ClientMessage>(&mut recebe).await;
        let _ = crate::frame::write_em(
            &mut envio,
            DA_1_2,
            &ServerMessage::Session {
                id: seele_proto::ids::SessionId(1),
                person: PersonId(1),
                ssrc: seele_proto::ids::Ssrc(1),
                server: "servidor 1.2".into(),
                voice_rooms: vec![],
                channels: vec![],
                roles: vec![],
                permissions: vec![],
            },
        )
        .await;
        tokio::spawn(async move {
            while crate::frame::read::<ClientMessage>(&mut recebe)
                .await
                .is_ok()
            {}
        });
        // O anexo sobe num fluxo de ida; a imagem, num de ida e volta.
        let uni = {
            let conexao = conexao.clone();
            let viu = viu.clone();
            tokio::spawn(async move {
                while let Ok(mut fluxo) = conexao.accept_uni().await {
                    let mut tipo = [0_u8; 1];
                    if fluxo.read_exact(&mut tipo).await.is_err() {
                        continue;
                    }
                    if let Ok(quadro) = crate::frame::ler_bruto(&mut fluxo).await {
                        let _ = viu.send(("anexo", quadro[0]));
                    }
                }
            })
        };
        while let Ok((_envio, mut entrada)) = conexao.accept_bi().await {
            if let Ok(quadro) = crate::frame::ler_bruto(&mut entrada).await {
                let _ = viu.send(("imagem", quadro[0]));
            }
        }
        uni.abort();
        drop((conexao, escuta));
    });

    let ponta = crate::transporte::abrir_ponta(None).expect("ponta");
    let conexao = crate::client::discar(
        ponta.ponta(),
        vec![endereco],
        None,
        seele_proto::transport::HANDSHAKE_TIMEOUT,
    )
    .await
    .expect("discar");
    let destino = Destino {
        servidor: endereco,
        nome_tls: "localhost".into(),
        chave_do_pin: endereco.to_string(),
        apelido: "pessoa".into(),
        segredo: None,
        esperada: None,
        o_pino_prova_o_servidor: true,
        aceito: None,
    };
    let enlace = Enlace::conectar_sobre(
        ponta,
        conexao,
        None,
        destino,
        SigningKey::from_bytes(&[6; 32]),
        Arc::new(crate::tofu::MemoryPinStore::new()),
        None,
    )
    .await
    .expect("o aperto de mão com o servidor 1.2 de mentira");
    (enlace, Servidor { carimbos })
}

async fn carimbo_de(servidor: &mut Servidor, qual: &str) -> u8 {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let (de, carimbo) = servidor.carimbos.recv().await.expect("o servidor parou");
            if de == qual {
                return carimbo;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("o fluxo de {qual} não chegou ao servidor"))
}

#[tokio::test]
async fn o_cabecalho_do_anexo_sai_no_numero_que_o_servidor_1_2_negociou() {
    let (enlace, mut servidor) = enlace_com_servidor_13().await;
    let pasta = tempfile::tempdir().expect("pasta");
    let caminho = pasta.path().join("retrato.png");
    std::fs::write(&caminho, [1_u8, 2, 3, 4]).expect("o arquivo");
    enlace
        .anexar(Anexo {
            linha: ChannelId(1),
            id: ClientMessageId(9),
            corpo: "olha isto".into(),
            responde_a: None,
            caminho,
            nome: "retrato.png".into(),
            tipo: "image/png".into(),
            cego: None,
        })
        .await
        .expect("a sessão está de pé");
    let carimbo = carimbo_de(&mut servidor, "anexo").await;
    assert_eq!(
        carimbo, DA_1_2,
        "o cabeçalho do anexo saiu carimbado com {carimbo}, e um servidor 1.2 só lê até o 13"
    );
}

#[tokio::test]
async fn o_pedido_de_imagem_sai_no_numero_que_o_servidor_1_2_negociou() {
    let (enlace, mut servidor) = enlace_com_servidor_13().await;
    let (resposta, _volta) = tokio::sync::oneshot::channel();
    enlace
        .imagem_de_mod(
            seele_proto::volume::PedidoDeImagem::LerDoPerfil {
                pessoa: PersonId(2),
                lado: seele_proto::perfil::LadoDoPerfil::Foto,
                hash: [7; 32],
            },
            Vec::new(),
            resposta,
        )
        .await
        .expect("a sessão está de pé");
    let carimbo = carimbo_de(&mut servidor, "imagem").await;
    assert_eq!(
        carimbo, DA_1_2,
        "o pedido de imagem saiu carimbado com {carimbo}, e um servidor 1.2 só lê até o 13"
    );
}
