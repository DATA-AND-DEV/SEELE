#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::*;

const LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn politica_boa() -> PoliticaDoRepasse {
    PoliticaDoRepasse {
        ligada: true,
        teto_bytes: 500_000_000_000,
        usado_no_mes: 0,
        rede_medida: Some(false),
        ip_publico: Some(LOCAL),
    }
}

#[test]
fn a_politica_diz_o_motivo_na_ordem_da_frase() {
    assert_eq!(politica_boa().pode_servir(), Ok(LOCAL));
    let casos = [
        (
            PoliticaDoRepasse {
                ligada: false,
                rede_medida: None,
                ip_publico: None,
                ..politica_boa()
            },
            AgoraNao::Desligada,
        ),
        (
            PoliticaDoRepasse {
                rede_medida: None,
                ..politica_boa()
            },
            AgoraNao::RedeMedida,
        ),
        (
            PoliticaDoRepasse {
                rede_medida: Some(true),
                ..politica_boa()
            },
            AgoraNao::RedeMedida,
        ),
        (
            PoliticaDoRepasse {
                ip_publico: None,
                usado_no_mes: u64::MAX,
                ..politica_boa()
            },
            AgoraNao::SemCaminho,
        ),
        (
            PoliticaDoRepasse {
                usado_no_mes: 10,
                teto_bytes: 10,
                ..politica_boa()
            },
            AgoraNao::NoTeto,
        ),
    ];
    for (politica, motivo) in casos {
        assert_eq!(politica.pode_servir(), Err(motivo), "{politica:?}");
    }
}

struct Ponte {
    semente: [u8; 32],
    atendente: Arc<AtendenteDoRepasse>,
    endereco: SocketAddr,
    pedidos: Arc<AtomicU64>,
}

impl Ponte {
    fn chave(&self) -> [u8; 32] {
        SigningKey::from_bytes(&self.semente)
            .verifying_key()
            .to_bytes()
    }
}

/// Uma ponte de verdade num socket do laço: o que chega vai ao atendente, e
/// o que ele responde volta a quem mandou.
async fn ponte(
    amigos: Vec<Codigo>,
    politica: impl Fn() -> PoliticaDoRepasse + Send + Sync + 'static,
) -> Ponte {
    let semente = [0x51; 32];
    let atendente = Arc::new(AtendenteDoRepasse::novo(
        semente,
        move |codigo| amigos.contains(codigo),
        politica,
    ));
    let socket = tokio::net::UdpSocket::bind((LOCAL, 0)).await.unwrap();
    let endereco = socket.local_addr().unwrap();
    let pedidos = Arc::new(AtomicU64::new(0));
    let (a, p) = (Arc::clone(&atendente), Arc::clone(&pedidos));
    tokio::spawn(async move {
        let mut buffer = [0_u8; 2048];
        while let Ok((tamanho, de)) = socket.recv_from(&mut buffer).await {
            p.fetch_add(1, Ordering::Relaxed);
            if let Some(resposta) = a.atender(de, &buffer[..tamanho]) {
                assert!(resposta.len() <= tamanho, "a ponte amplificou");
                let _ = socket.send_to(&resposta, de).await;
            }
        }
    });
    Ponte {
        semente,
        atendente,
        endereco,
        pedidos,
    }
}

fn eu() -> SigningKey {
    SigningKey::from_bytes(&[0x77; 32])
}

fn meu_codigo() -> Codigo {
    Codigo::da_chave(&eu().verifying_key().to_bytes())
}

#[tokio::test]
async fn um_amigo_ouve_sirvo_e_ganha_a_credencial_para_o_par() {
    let ponte = ponte(vec![meu_codigo()], politica_boa).await;
    let (resposta, atraso) = perguntar(
        ponte.endereco,
        &ponte.chave(),
        &eu(),
        Pergunta::PodeServir,
        PRAZO_DA_PERGUNTA,
    )
    .await
    .unwrap();
    assert_eq!(resposta, Resposta::Sirvo);
    assert!(atraso < PRAZO_DA_PERGUNTA);
    assert_eq!(
        ponte.atendente.usado_no_mes(),
        None,
        "perguntar não sobe o repasse"
    );

    let oferta = Oferta {
        amigo: AmigoQueRepassa {
            codigo: Codigo::da_chave(&ponte.chave()),
            nome: "Maria".to_owned(),
        },
        sala: ponte.endereco,
        chave: ponte.chave(),
        atraso,
    };
    let relay = credencial_para(&oferta, LOCAL, &eu(), PRAZO_DA_PERGUNTA)
        .await
        .unwrap();
    assert_eq!(
        relay.endereco.ip(),
        LOCAL,
        "o IP de fora que a política deu"
    );
    assert_ne!(relay.endereco.port(), 0);
    assert_eq!(
        relay.origem,
        seele_enlace::OrigemDoRelay::Repasse {
            nome: "Maria".to_owned()
        }
    );
    assert!(!relay.usuario.is_empty() && !relay.senha.is_empty());
    assert_eq!(
        ponte.atendente.usado_no_mes(),
        Some(0),
        "o repasse subiu sob demanda"
    );
    assert_eq!(ponte.atendente.encerrar(), Some(0));
}

#[tokio::test]
async fn quem_nao_e_amigo_nao_ouve_nada() {
    let ponte = ponte(vec![Codigo::da_chave(&[1; 32])], politica_boa).await;
    for pergunta in [Pergunta::PodeServir, Pergunta::CredencialPara(LOCAL)] {
        let falha = perguntar(
            ponte.endereco,
            &ponte.chave(),
            &eu(),
            pergunta,
            Duration::from_millis(500),
        )
        .await
        .unwrap_err();
        assert_eq!(falha, FalhaDaPergunta::Calada);
    }
    assert!(
        ponte.pedidos.load(Ordering::Relaxed) >= 2,
        "os pedidos chegaram"
    );
    assert_eq!(ponte.atendente.usado_no_mes(), None, "nem subiu o repasse");
}

#[tokio::test]
async fn agora_nao_diz_por_que_e_nao_emite() {
    let desligada = Arc::new(AtomicBool::new(true));
    let d = Arc::clone(&desligada);
    let ponte = ponte(vec![meu_codigo()], move || PoliticaDoRepasse {
        ligada: !d.load(Ordering::Relaxed),
        ..politica_boa()
    })
    .await;
    let (resposta, _) = perguntar(
        ponte.endereco,
        &ponte.chave(),
        &eu(),
        Pergunta::CredencialPara(LOCAL),
        PRAZO_DA_PERGUNTA,
    )
    .await
    .unwrap();
    assert_eq!(resposta, Resposta::AgoraNao(AgoraNao::Desligada));
    assert_eq!(ponte.atendente.usado_no_mes(), None);

    // Ligada, emite; desligada de novo, o repasse sem alocação desce.
    desligada.store(false, Ordering::Relaxed);
    let (resposta, _) = perguntar(
        ponte.endereco,
        &ponte.chave(),
        &eu(),
        Pergunta::CredencialPara(LOCAL),
        PRAZO_DA_PERGUNTA,
    )
    .await
    .unwrap();
    assert!(matches!(resposta, Resposta::Credencial(_)));
    desligada.store(true, Ordering::Relaxed);
    let (resposta, _) = perguntar(
        ponte.endereco,
        &ponte.chave(),
        &eu(),
        Pergunta::PodeServir,
        PRAZO_DA_PERGUNTA,
    )
    .await
    .unwrap();
    assert_eq!(resposta, Resposta::AgoraNao(AgoraNao::Desligada));
    assert_eq!(
        ponte.atendente.usado_no_mes(),
        None,
        "desligar a opção não deixa porta aberta"
    );
}

#[tokio::test]
async fn um_destino_de_outra_familia_nao_ganha_credencial() {
    let ponte = ponte(vec![meu_codigo()], politica_boa).await;
    let (resposta, _) = perguntar(
        ponte.endereco,
        &ponte.chave(),
        &eu(),
        Pergunta::CredencialPara("2001:db8::1".parse().unwrap()),
        PRAZO_DA_PERGUNTA,
    )
    .await
    .unwrap();
    assert_eq!(resposta, Resposta::AgoraNao(AgoraNao::SemCaminho));
}

fn pedido_de(
    ponte: &[u8; 32],
    quem_diz: [u8; 32],
    assina: &SigningKey,
    instante: u64,
) -> [u8; fio::TAMANHO_DO_PEDIDO] {
    fio::selar_pedido(
        ponte,
        [9; 32],
        &quem_diz,
        Pergunta::PodeServir,
        instante,
        |mensagem| assina.sign(mensagem).to_bytes(),
    )
    .unwrap()
    .0
}

#[test]
fn assinatura_de_outra_chave_ou_pedido_velho_cala() {
    let semente = [0x51; 32];
    let chave_da_ponte = SigningKey::from_bytes(&semente).verifying_key().to_bytes();
    let agora = 1_796_000_000_000_u64;
    let atendente =
        AtendenteDoRepasse::novo(semente, |_| true, politica_boa).com_relogio(move || agora);
    let origem: SocketAddr = "127.0.0.1:5000".parse().unwrap();
    let minha = eu().verifying_key().to_bytes();

    assert!(atendente
        .atender(origem, &pedido_de(&chave_da_ponte, minha, &eu(), agora))
        .is_some());
    // Diz ser eu e assina com outra chave.
    let outra = SigningKey::from_bytes(&[3; 32]);
    assert!(atendente
        .atender(origem, &pedido_de(&chave_da_ponte, minha, &outra, agora))
        .is_none());
    // Velho, ou do futuro, demais.
    for instante in [
        agora - fio::TOLERANCIA_DO_INSTANTE_MS - 1,
        agora + fio::TOLERANCIA_DO_INSTANTE_MS + 1,
    ] {
        assert!(atendente
            .atender(origem, &pedido_de(&chave_da_ponte, minha, &eu(), instante))
            .is_none());
    }
    // Para outra ponte.
    let outra_ponte = SigningKey::from_bytes(&[4; 32]).verifying_key().to_bytes();
    assert!(atendente
        .atender(origem, &pedido_de(&outra_ponte, minha, &eu(), agora))
        .is_none());
    // Lixo.
    assert!(atendente.atender(origem, b"SEELE-ENC/3 QUEM3 x").is_none());
}

#[test]
fn so_desligada_quer_dizer_que_nao_e_ponte() {
    assert!(repassa_pela_resposta(&Resposta::Sirvo));
    for motivo in [
        AgoraNao::NoTeto,
        AgoraNao::RedeMedida,
        AgoraNao::SemCaminho,
        AgoraNao::Ocupada,
    ] {
        assert!(
            repassa_pela_resposta(&Resposta::AgoraNao(motivo)),
            "{motivo:?}"
        );
    }
    assert!(!repassa_pela_resposta(&Resposta::AgoraNao(
        AgoraNao::Desligada
    )));
}
