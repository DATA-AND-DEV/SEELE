//! **O convite que entra direto** (ADR 0071), pelo aperto de mão de verdade.
//!
//! Quem hospeda escolhe, convite por convite, «entra direto» ou «passa pelo
//! porteiro». Este arquivo prende as três respostas que a portaria dá a quem
//! chega com um convite, num servidor com ela **ligada**:
//!
//! - o VIP entra sem esperar, e a decisão fica gravada em nome do convite;
//! - o que passa pelo porteiro fica na fila, como sempre;
//! - **quem está banido não entra, nem com o VIP**, e o convite não gasta uso
//!   nenhum com ele.
//!
//! E o uso por pessoa: quem entrou volta com o mesmo link sem gastar outro, e o
//! último uso não é de dois.
//!
//! # Por que um par cru, e não um `Client`
//!
//! O mesmo motivo de `janela_do_comandante.rs`: `seele-core` não pode ser
//! dependência daqui (ADR 0002).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_server::admissao::{self, TermosDoConvite};
use seele_server::frame;
use seele_server::hospedagem::Hospedagem;
use seele_server::persistence::Location;

mod comum;

/// A semente da chave de quem hospeda.
const DONO: u8 = 1;
/// A semente de quem foi banido antes do convite.
const BANIDA: u8 = 9;

/// O que aconteceu com uma tentativa de entrar.
#[derive(Debug, PartialEq, Eq)]
enum Desfecho {
    /// O servidor mandou `Session`: a conta existe e está dentro.
    Entrou,
    /// O servidor encerrou o aperto de mão, com o motivo.
    Barrado(DisconnectReason),
}

fn chave(semente: u8) -> Vec<u8> {
    SigningKey::from_bytes(&[semente; 32])
        .verifying_key()
        .to_bytes()
        .to_vec()
}

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(&chave(semente))
}

/// Um aperto de mão inteiro, com a chave desta semente e este segredo.
async fn tentar(endereco: SocketAddr, semente: u8, segredo: Option<&str>) -> Result<Desfecho> {
    let comum::Ligado {
        ponta: _ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await?;
    let assinante = SigningKey::from_bytes(&[semente; 32]);
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa: seele_proto::FAIXA,
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: assinante.verifying_key().to_bytes().to_vec(),
            join_secret: segredo.map(str::to_owned),
            material_e2ee: None,
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;

    loop {
        match frame::read::<ServerMessage>(&mut recebe).await? {
            ServerMessage::Challenge { nonce } => {
                frame::write(
                    &mut envio,
                    &ClientMessage::Response {
                        proof: assinante
                            .sign(&comum::prova_amarrada(&conexao, &nonce))
                            .to_bytes()
                            .to_vec(),
                    },
                )
                .await?;
            }
            ServerMessage::Session { .. } => return Ok(Desfecho::Entrou),
            ServerMessage::Disconnecting { reason } => return Ok(Desfecho::Barrado(reason)),
            // Outro quadro do aperto de mão: segue lendo.
            _ => {}
        }
    }
}

async fn desfecho(endereco: SocketAddr, semente: u8, segredo: Option<&str>) -> Desfecho {
    tokio::time::timeout(Duration::from_secs(20), tentar(endereco, semente, segredo))
        .await
        .expect("a tentativa teve resposta dentro do prazo")
        .expect("o aperto de mão terminou")
}

/// Nenhum teste daqui fala com o ponto de encontro de produção. Ver
/// `janela_do_comandante.rs`.
fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

/// Os tokens que o servidor de teste nasce com.
struct Convites {
    vip: String,
    vip_de_dois: String,
    porteiro: String,
}

/// Um servidor com a portaria **ligada**, como o HOSPEDAR AQUI o sobe, com
/// três convites e uma conta banida.
async fn com_portaria() -> (Hospedagem, Convites) {
    sem_degrau_4();
    let mut convites = None;
    let hospedagem = Hospedagem::iniciar(0, Location::Memory, "Casa", None, |persistence| {
        seele_server::portaria::ligar(persistence, true)?;
        seele_server::cargos::declarar_proprietario(persistence, &impressao(DONO))?;
        seele_server::portaria::admitir_o_dono(persistence, &impressao(DONO))?;

        // A banida já foi membro: tem conta, e o banimento é sobre ela.
        let permissoes = seele_server::permissions::Permissions::new(persistence);
        let dono = permissoes.register_or_find(&chave(DONO), "dono")?;
        let banida = permissoes.register_or_find(&chave(BANIDA), "pessoa009")?;
        permissoes.ban(banida.id, dono.id, Some("teste"), None)?;

        let vip = admissao::criar_convite_com(
            persistence,
            &TermosDoConvite {
                observacao: "para a turma".into(),
                usos_maximos: 1,
                ..TermosDoConvite::default()
            },
        )?;
        let vip_de_dois = admissao::criar_convite_com(
            persistence,
            &TermosDoConvite {
                observacao: "para dois".into(),
                usos_maximos: 2,
                ..TermosDoConvite::default()
            },
        )?;
        let porteiro = admissao::criar_convite_com(
            persistence,
            &TermosDoConvite {
                observacao: "pelo porteiro".into(),
                entra_direto: false,
                ..TermosDoConvite::default()
            },
        )?;
        convites = Some(Convites {
            vip,
            vip_de_dois,
            porteiro,
        });
        Ok(())
    })
    .await
    .expect("subir");
    (hospedagem, convites.expect("os convites"))
}

fn endereco(hospedagem: &Hospedagem) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], hospedagem.endereco().port()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_vip_entra_direto_e_o_do_porteiro_espera() {
    let (hospedagem, convites) = com_portaria().await;
    let endereco = endereco(&hospedagem);

    assert_eq!(
        desfecho(endereco, 20, Some(&convites.vip)).await,
        Desfecho::Entrou,
        "o convite VIP mandou esperar a portaria"
    );
    assert_eq!(
        desfecho(endereco, 21, Some(&convites.porteiro)).await,
        Desfecho::Barrado(DisconnectReason::AdmissionPending),
        "o convite que passa pelo porteiro deixou entrar sem perguntar"
    );

    let banco = hospedagem.persistence();
    let banco = banco.lock().await;
    let fila = seele_server::portaria::pedidos(&banco).unwrap();
    let do_vip = fila
        .iter()
        .find(|pedido| pedido.impressao == impressao(20))
        .expect("a admissão do VIP");
    assert!(do_vip.admitido && do_vip.decidido_em.is_some());
    assert_eq!(do_vip.segredo, "convite-direto");
    assert_eq!(do_vip.observacao, "para a turma");
    let do_porteiro = fila
        .iter()
        .find(|pedido| pedido.impressao == impressao(21))
        .expect("o pedido do porteiro");
    assert_eq!(do_porteiro.decidido_em, None);
    assert_eq!(do_porteiro.segredo, "convite");
    drop(banco);

    hospedagem.encerrar().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_esta_banido_nao_entra_nem_com_o_vip_e_o_uso_fica() {
    let (hospedagem, convites) = com_portaria().await;
    let endereco = endereco(&hospedagem);

    assert_eq!(
        desfecho(endereco, BANIDA, Some(&convites.vip)).await,
        Desfecho::Barrado(DisconnectReason::Banned),
        "o convite VIP deixou entrar quem está banido"
    );
    {
        let banco = hospedagem.persistence();
        let banco = banco.lock().await;
        assert!(
            !seele_server::portaria::ja_admitido(&banco, &impressao(BANIDA)).unwrap(),
            "o convite gravou uma admissão em nome de quem está banido"
        );
        let lista = admissao::listar_convites(&banco).unwrap();
        let vip = lista.iter().find(|c| c.token == convites.vip).unwrap();
        assert_eq!(vip.usos_gastos, 0, "a banida gastou o uso do convite");
    }

    // O uso continua lá para quem ele era.
    assert_eq!(
        desfecho(endereco, 30, Some(&convites.vip)).await,
        Desfecho::Entrou
    );

    hospedagem.encerrar().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_uso_e_por_pessoa_e_o_ultimo_nao_e_de_dois() {
    let (hospedagem, convites) = com_portaria().await;
    let endereco = endereco(&hospedagem);

    // A primeira pessoa entra, e volta com o mesmo link três vezes.
    for _ in 0..3 {
        assert_eq!(
            desfecho(endereco, 40, Some(&convites.vip_de_dois)).await,
            Desfecho::Entrou
        );
    }
    // Sobrou um uso, e é da segunda.
    assert_eq!(
        desfecho(endereco, 41, Some(&convites.vip_de_dois)).await,
        Desfecho::Entrou,
        "as voltas da primeira pessoa gastaram o uso da segunda"
    );
    // A terceira encontra o convite esgotado, com a recusa uniforme.
    assert_eq!(
        desfecho(endereco, 42, Some(&convites.vip_de_dois)).await,
        Desfecho::Barrado(DisconnectReason::CredentialRejected)
    );

    let banco = hospedagem.persistence();
    let banco = banco.lock().await;
    let lista = admissao::listar_convites(&banco).unwrap();
    let de_dois = lista
        .iter()
        .find(|c| c.token == convites.vip_de_dois)
        .unwrap();
    assert_eq!((de_dois.usos_gastos, de_dois.usos_maximos), (2, 2));
    let quem: Vec<String> = de_dois
        .quem_entrou
        .iter()
        .map(|q| q.impressao.clone())
        .collect();
    assert_eq!(quem, [impressao(40), impressao(41)]);
    assert_eq!(
        de_dois.quem_entrou.first().map(|q| q.apelido.as_str()),
        Some("pessoa040")
    );
    drop(banco);

    hospedagem.encerrar().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_convite_revogado_nao_abre() {
    let (hospedagem, convites) = com_portaria().await;
    let endereco = endereco(&hospedagem);
    {
        let banco = hospedagem.persistence();
        let mut banco = banco.lock().await;
        assert!(admissao::revogar_convite(&mut banco, &convites.vip).unwrap());
    }

    assert_eq!(
        desfecho(endereco, 50, Some(&convites.vip)).await,
        Desfecho::Barrado(DisconnectReason::CredentialRejected)
    );

    hospedagem.encerrar().await;
}

/// **Quem já é membro não gasta uso de um link VIP** (pedido do dono em
/// 01/12/2026): um membro que clica no convite que alguém mandou no grupo
/// entra como sempre entrou, e o uso continua lá para quem ainda não é.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_ja_e_membro_entra_sem_gastar_o_uso_de_outro_convite() {
    let (hospedagem, convites) = com_portaria().await;
    let endereco = endereco(&hospedagem);

    // A pessoa 50 vira membro pelo VIP de um uso.
    assert_eq!(
        desfecho(endereco, 50, Some(&convites.vip)).await,
        Desfecho::Entrou
    );
    // E depois clica no VIP de dois, que circulou no grupo.
    assert_eq!(
        desfecho(endereco, 50, Some(&convites.vip_de_dois)).await,
        Desfecho::Entrou,
        "um membro com outro convite VIP não entrou"
    );
    {
        let banco = hospedagem.persistence();
        let banco = banco.lock().await;
        let lista = admissao::listar_convites(&banco).unwrap();
        let de_dois = lista
            .iter()
            .find(|c| c.token == convites.vip_de_dois)
            .unwrap();
        assert_eq!(
            de_dois.usos_gastos, 0,
            "o membro gastou um uso do convite que era para gente nova"
        );
        assert!(de_dois.quem_entrou.is_empty());
    }

    // Os dois usos continuam para quem ainda não é membro.
    for semente in [51, 52] {
        assert_eq!(
            desfecho(endereco, semente, Some(&convites.vip_de_dois)).await,
            Desfecho::Entrou
        );
    }

    hospedagem.encerrar().await;
}
