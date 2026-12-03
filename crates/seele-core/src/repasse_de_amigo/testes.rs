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

// ---- A porta no roteador (plano de alcance, onda 4, parte B) ----

/// A ponte atrás de um roteador: ligada, fora de rede medida, sem IP de fora.
fn politica_atras_do_roteador() -> PoliticaDoRepasse {
    PoliticaDoRepasse {
        ip_publico: None,
        ..politica_boa()
    }
}

/// Uma faixa de `tamanho` portas seguidas livres em todos os IPv4, como o
/// repasse sobe.
fn faixa_livre(tamanho: u16) -> std::ops::RangeInclusive<u16> {
    for _ in 0..64 {
        let primeira = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        let inicio = primeira.local_addr().unwrap().port();
        let Some(fim) = inicio.checked_add(tamanho - 1) else {
            continue;
        };
        drop(primeira);
        if (inicio..=fim).all(|p| std::net::UdpSocket::bind(("0.0.0.0", p)).is_ok()) {
            return inicio..=fim;
        }
    }
    panic!("nenhuma faixa livre");
}

/// O roteador de teste: conta os pedidos, guarda a faixa pedida, responde
/// com o IP dado (ou recusa) e anota quando a faixa é devolvida.
#[derive(Clone, Default)]
struct RoteadorDeTeste {
    pedidos: Arc<AtomicU64>,
    faixa: Arc<Mutex<Option<std::ops::RangeInclusive<u16>>>>,
    devolvida: Arc<AtomicBool>,
    recusa: bool,
}

impl RoteadorDeTeste {
    fn mapeador(&self) -> impl Fn(std::ops::RangeInclusive<u16>) -> PedidoDePortas + Send + Sync {
        let roteador = self.clone();
        move |portas| {
            let roteador = roteador.clone();
            Box::pin(async move {
                roteador.pedidos.fetch_add(1, Ordering::SeqCst);
                *roteador.faixa.lock().unwrap() = Some(portas);
                if roteador.recusa {
                    return Err("o roteador recusou".to_owned());
                }
                let devolvida = Arc::clone(&roteador.devolvida);
                Ok(PortasNoRoteador::novas(LOCAL, move || {
                    devolvida.store(true, Ordering::SeqCst);
                }))
            })
        }
    }

    fn pedidos(&self) -> u64 {
        self.pedidos.load(Ordering::SeqCst)
    }
}

/// Serve um atendente já montado num socket do laço, como [`ponte`].
async fn servir(atendente: AtendenteDoRepasse) -> Ponte {
    let semente = [0x51; 32];
    let atendente = Arc::new(atendente);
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

fn oferta_de(ponte: &Ponte) -> Oferta {
    Oferta {
        amigo: AmigoQueRepassa {
            codigo: Codigo::da_chave(&ponte.chave()),
            nome: "Maria".to_owned(),
        },
        sala: ponte.endereco,
        chave: ponte.chave(),
        atraso: Duration::ZERO,
    }
}

async fn pergunta(ponte: &Ponte, pergunta: Pergunta) -> Resposta {
    perguntar(
        ponte.endereco,
        &ponte.chave(),
        &eu(),
        pergunta,
        PRAZO_DA_PERGUNTA,
    )
    .await
    .unwrap()
    .0
}

#[test]
fn a_faixa_fixa_cabe_a_escuta_e_o_teto_de_alocacoes() {
    let portas = PORTAS_DO_REPASSE.clone().count();
    assert_eq!(
        portas,
        1 + seele_repasse::Config::nova("0.0.0.0:0".parse().unwrap()).teto_alocacoes,
        "uma porta de escuta e uma por alocação, nada além"
    );
    assert!(!PORTAS_DO_REPASSE.contains(&seele_proto::transport::DEFAULT_PORT));
    assert!(
        !PORTAS_DO_REPASSE.contains(&8385),
        "nem a porta da sala pessoal"
    );
}

#[tokio::test]
async fn atras_do_roteador_a_ponte_abre_a_faixa_e_serve_pelo_ip_que_ele_deu() {
    let roteador = RoteadorDeTeste::default();
    let faixa = faixa_livre(3);
    let amigos = [meu_codigo()];
    let ponte = servir(
        AtendenteDoRepasse::novo(
            [0x51; 32],
            move |c| amigos.contains(c),
            politica_atras_do_roteador,
        )
        .com_portas(faixa.clone())
        .com_mapeador(roteador.mapeador()),
    )
    .await;

    assert_eq!(
        pergunta(&ponte, Pergunta::PodeServir).await,
        Resposta::Sirvo
    );
    assert_eq!(roteador.pedidos(), 1, "a faixa é pedida uma vez só");
    assert_eq!(*roteador.faixa.lock().unwrap(), Some(faixa.clone()));
    assert_eq!(ponte.atendente.pode_servir_agora(), Ok(()));

    let relay = credencial_para(&oferta_de(&ponte), LOCAL, &eu(), PRAZO_DA_PERGUNTA)
        .await
        .unwrap();
    assert_eq!(relay.endereco.ip(), LOCAL, "o IP que o roteador deu");
    assert!(
        faixa.contains(&relay.endereco.port()),
        "a escuta {} na faixa mapeada {faixa:?}",
        relay.endereco
    );
    assert_eq!(roteador.pedidos(), 1, "e a faixa aberta serve de novo");
    assert!(!roteador.devolvida.load(Ordering::SeqCst));

    assert_eq!(ponte.atendente.encerrar(), Some(0));
    assert!(
        roteador.devolvida.load(Ordering::SeqCst),
        "descer o repasse devolve a faixa"
    );
}

#[tokio::test]
async fn o_roteador_que_recusa_deixa_a_ponte_dizer_agora_nao() {
    let roteador = RoteadorDeTeste {
        recusa: true,
        ..RoteadorDeTeste::default()
    };
    let amigos = [meu_codigo()];
    let ponte = servir(
        AtendenteDoRepasse::novo(
            [0x51; 32],
            move |c| amigos.contains(c),
            politica_atras_do_roteador,
        )
        .com_portas(faixa_livre(3))
        .com_mapeador(roteador.mapeador()),
    )
    .await;
    assert_eq!(
        pergunta(&ponte, Pergunta::CredencialPara(LOCAL)).await,
        Resposta::AgoraNao(AgoraNao::SemCaminho)
    );
    assert_eq!(
        pergunta(&ponte, Pergunta::PodeServir).await,
        Resposta::AgoraNao(AgoraNao::SemCaminho)
    );
    assert_eq!(roteador.pedidos(), 1, "a recusa vale por um tempo");
    assert_eq!(ponte.atendente.usado_no_mes(), None, "nem subiu o repasse");
    assert_eq!(
        ponte.atendente.pode_servir_agora(),
        Err(AgoraNao::SemCaminho)
    );
}

#[tokio::test]
async fn com_caminho_direto_ou_sem_a_faixa_o_roteador_nao_e_incomodado() {
    let roteador = RoteadorDeTeste::default();
    let amigos = [meu_codigo()];
    let direto = servir(
        AtendenteDoRepasse::novo([0x51; 32], move |c| amigos.contains(c), politica_boa)
            .com_portas(faixa_livre(3))
            .com_mapeador(roteador.mapeador()),
    )
    .await;
    assert_eq!(
        pergunta(&direto, Pergunta::PodeServir).await,
        Resposta::Sirvo
    );

    let amigos = [meu_codigo()];
    let sem_faixa = servir(
        AtendenteDoRepasse::novo(
            [0x51; 32],
            move |c| amigos.contains(c),
            politica_atras_do_roteador,
        )
        .com_mapeador(roteador.mapeador()),
    )
    .await;
    assert_eq!(
        pergunta(&sem_faixa, Pergunta::PodeServir).await,
        Resposta::AgoraNao(AgoraNao::SemCaminho)
    );

    let desligada = AtendenteDoRepasse::novo(
        [0x51; 32],
        |_| true,
        || PoliticaDoRepasse {
            ligada: false,
            ..politica_atras_do_roteador()
        },
    )
    .com_portas(faixa_livre(3))
    .com_mapeador(roteador.mapeador());
    assert_eq!(desligada.pode_servir_agora(), Err(AgoraNao::Desligada));
    assert_eq!(roteador.pedidos(), 0);
}

#[tokio::test]
async fn a_faixa_ociosa_ou_a_opcao_desligada_devolvem_o_roteador() {
    let roteador = RoteadorDeTeste::default();
    let ligada = Arc::new(AtomicBool::new(true));
    let l = Arc::clone(&ligada);
    let amigos = [meu_codigo()];
    let ponte = servir(
        AtendenteDoRepasse::novo(
            [0x51; 32],
            move |c| amigos.contains(c),
            move || PoliticaDoRepasse {
                ligada: l.load(Ordering::SeqCst),
                ..politica_atras_do_roteador()
            },
        )
        .com_portas(faixa_livre(3))
        .com_mapeador(roteador.mapeador()),
    )
    .await;

    // Ociosa: perguntou e não pediu credencial.
    assert_eq!(
        pergunta(&ponte, Pergunta::PodeServir).await,
        Resposta::Sirvo
    );
    ponte.atendente.arrumar_com(Duration::from_secs(3600));
    assert!(
        !roteador.devolvida.load(Ordering::SeqCst),
        "ainda não ociosa"
    );
    ponte.atendente.arrumar_com(Duration::ZERO);
    assert!(
        roteador.devolvida.load(Ordering::SeqCst),
        "ociosa, devolvida"
    );

    // Aberta de novo, com o repasse de pé e sem alocação; a opção desligada
    // desce os dois.
    roteador.devolvida.store(false, Ordering::SeqCst);
    assert!(matches!(
        pergunta(&ponte, Pergunta::CredencialPara(LOCAL)).await,
        Resposta::Credencial(_)
    ));
    assert_eq!(roteador.pedidos(), 2);
    ligada.store(false, Ordering::SeqCst);
    assert_eq!(
        pergunta(&ponte, Pergunta::PodeServir).await,
        Resposta::AgoraNao(AgoraNao::Desligada)
    );
    assert_eq!(ponte.atendente.usado_no_mes(), None);
    assert!(roteador.devolvida.load(Ordering::SeqCst));
}
