//! **A saída da sala pessoal vale por conexão.**
//!
//! Numa queda silenciosa, a conexão nova sobe antes de o servidor desmontar a
//! velha, e as duas ficam vivas juntas. A velha caindo depois não pode acabar a
//! ligação de quem já voltou: a virada apagaria o texto no meio da conversa, e a
//! sessão viva atravessaria para a ligação seguinte.
//!
//! Por um par cru. Todo endereço daqui é `127.0.0.1`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use seele_proto::codigo::Codigo;
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_proto::ids::{ChannelId, ClientMessageId, PersonId};
use seele_server::frame;
use seele_server::hospedagem::Hospedagem;
use seele_server::recepcao::Aviso;

mod par_cru;
mod vaga;

/// Quem hospeda.
const DONO: u8 = 1;
/// Quem liga e cai.
const B: u8 = 2;

const PRAZO: Duration = Duration::from_secs(10);

fn chave(semente: u8) -> SigningKey {
    SigningKey::from_bytes(&[semente; 32])
}

fn codigo_de(semente: u8) -> Codigo {
    Codigo::da_chave(&chave(semente).verifying_key().to_bytes())
}

async fn subir_a_sala() -> Hospedagem {
    Hospedagem::iniciar_sala(0, &[DONO; 32], "dona", None)
        .await
        .expect("a sala não subiu")
}

fn local(sala: &Hospedagem) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], sala.endereco().port()))
}

/// O que veio depois da prova.
#[derive(Debug)]
enum Fim {
    /// Entrou: o `Session`.
    Entrou {
        person: PersonId,
        /// O canal de texto da sala.
        canal: ChannelId,
        /// Se o servidor mandou `Tocando` antes.
        tocou: bool,
    },
    /// O servidor recusou com esta razão.
    Recusado(DisconnectReason),
}

/// Disca, manda o `Hello`, prova e lê até o `Session` ou o `Disconnecting`. Devolve o par vivo.
async fn entrar(onde: SocketAddr, semente: u8) -> (par_cru::Par, Fim) {
    let pessoa = chave(semente);
    let (ponta, conexao) = par_cru::discar(onde).await;
    let (envio, recebe) = conexao.controle().expect("o enlace entrega o ctl uma vez");
    let mut par = par_cru::Par {
        conexao,
        envio,
        recebe,
        ponta,
    };
    let faixa = seele_proto::FAIXA;
    let hello = ClientMessage::Hello {
        faixa,
        client: "par-cru".into(),
        nickname: format!("pessoa{semente:03}"),
        public_key: pessoa.verifying_key().to_bytes().to_vec(),
        join_secret: None,
        material_e2ee: None,
        apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
    };
    frame::write_em(&mut par.envio, faixa.minima, &hello)
        .await
        .unwrap();
    let desafio = frame::ler_bruto(&mut par.recebe)
        .await
        .unwrap_or_else(|fim| panic!("o desafio não chegou: {fim:?}"));
    let carimbo = desafio[0];
    let ServerMessage::Challenge { nonce } = seele_proto::control::decode(&desafio).unwrap() else {
        panic!("o servidor não mandou Challenge");
    };
    let prova = par_cru::prova(&pessoa, &par.conexao, &nonce);
    frame::write_em(
        &mut par.envio,
        carimbo,
        &ClientMessage::Response { proof: prova },
    )
    .await
    .unwrap();
    let mut tocou = false;
    let fim = loop {
        let quadro = tokio::time::timeout(PRAZO * 2, par.proximo())
            .await
            .expect("nem Session nem Disconnecting")
            .expect("o ctl fechou sem razão");
        match quadro {
            ServerMessage::Tocando { .. } => tocou = true,
            ServerMessage::Session {
                person, channels, ..
            } => {
                break Fim::Entrou {
                    person,
                    canal: channels.first().expect("a sala não tem canal").id,
                    tocou,
                };
            }
            ServerMessage::Disconnecting { reason } => break Fim::Recusado(reason),
            _ => {}
        }
    };
    (par, fim)
}

/// Liga, espera o toque de `semente` e o atende.
async fn ligar_e_ser_atendido(sala: &Hospedagem, semente: u8) -> (par_cru::Par, Fim) {
    let recepcao = sala.recepcao().expect("a sala subiu sem campainha");
    let mut avisos = recepcao.assinar();
    let onde = local(sala);
    let ligando = tokio::spawn(async move { entrar(onde, semente).await });
    let toque = loop {
        let aviso = tokio::time::timeout(PRAZO, avisos.recv())
            .await
            .expect("quem recebe não ficou sabendo que tocava")
            .unwrap();
        if let Aviso::Tocou { toque, codigo, .. } = aviso {
            if codigo == codigo_de(semente) {
                break toque;
            }
        }
    };
    assert!(recepcao.atender(toque), "o toque não estava mais tocando");
    let (par, fim) = tokio::time::timeout(PRAZO, ligando)
        .await
        .expect("quem foi atendido não entrou")
        .unwrap();
    (par, fim)
}

fn pessoa(fim: &Fim) -> PersonId {
    match fim {
        Fim::Entrou { person, .. } => *person,
        Fim::Recusado(reason) => panic!("devia ter entrado, e foi recusado: {reason:?}"),
    }
}

/// Espera a sala contar exatamente `n` conexões vivas de `quem`, e dá à
/// recepção o tempo de ouvir o fim da que saiu.
async fn esperar_conexoes(sala: &Hospedagem, quem: PersonId, n: usize) {
    let servidor = sala.servidor();
    let fim = tokio::time::Instant::now() + PRAZO;
    loop {
        if servidor.presentes.lock().await.conexoes(quem) == n {
            tokio::time::sleep(Duration::from_millis(200)).await;
            return;
        }
        assert!(
            tokio::time::Instant::now() < fim,
            "{quem} não ficou com {n} conexão(ões)"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Escreve `corpo` no `canal` por `par` e espera voltar gravado.
async fn escrever(par: &mut par_cru::Par, canal: ChannelId, corpo: &str) {
    par.mandar(&ClientMessage::SendMessage {
        channel: canal,
        body: corpo.into(),
        replies_to: None,
        client_message_id: ClientMessageId(1),
    })
    .await
    .unwrap();
    loop {
        let quadro = tokio::time::timeout(PRAZO, par.proximo())
            .await
            .expect("a mensagem não voltou gravada")
            .unwrap();
        if matches!(quadro, ServerMessage::MessageReceived { ref body, .. } if body == corpo) {
            return;
        }
    }
}

/// O que `par` lê do `canal` ao pedir o histórico, como texto.
async fn ler_o_canal(par: &mut par_cru::Par, canal: ChannelId) -> String {
    par.mandar(&ClientMessage::FetchHistory {
        channel: canal,
        cursor: None,
        limit: 100,
    })
    .await
    .unwrap();
    let mut lido = Vec::new();
    let fim = tokio::time::Instant::now() + Duration::from_millis(1_500);
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        if falta.is_zero() {
            break;
        }
        match tokio::time::timeout(falta, par.proximo()).await {
            Ok(Ok(quadro)) => lido.push(quadro),
            _ => break,
        }
    }
    format!("{lido:?}")
}

/// **A queda da conexão velha não tira da ligação quem já voltou**. Numa queda silenciosa, a conexão nova sobe
/// antes de o servidor desmontar a velha: as duas ficam vivas juntas, e é o
/// caso comum. A saída da sala vale por conexão: a velha caindo depois não
/// abre a tolerância de quem está dentro pela nova, a ligação não acaba e o
/// texto dela continua no banco.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queda_da_conexao_velha_nao_tira_quem_ja_voltou() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;
    let recepcao = sala.recepcao().unwrap();
    recepcao.definir_tolerancia(Duration::from_millis(300));
    let chave_b = chave(B).verifying_key().to_bytes();

    let (velha, fim) = ligar_e_ser_atendido(&sala, B).await;
    let pessoa_b = pessoa(&fim);
    let geracao = recepcao.geracao();

    // B volta por outra conexão, com a velha ainda viva.
    let (mut nova, fim) = entrar(local(&sala), B).await;
    let Fim::Entrou {
        person,
        canal,
        tocou,
    } = fim
    else {
        panic!("a volta com a conexão velha viva foi recusada: {fim:?}");
    };
    assert!(!tocou, "quem voltou à mesma ligação tocou de novo");
    assert_eq!(person, pessoa_b, "a volta entrou com outra conta");
    escrever(&mut nova, canal, "MARCADOR-5d0c").await;

    // A velha cai, e a tolerância inteira passa.
    drop(velha);
    esperar_conexoes(&sala, pessoa_b, 1).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    recepcao.vencer_a_ligacao();
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(
        recepcao.geracao(),
        geracao,
        "a queda da conexão velha acabou a ligação de quem já tinha voltado"
    );
    assert!(
        recepcao.continua_na_ligacao(chave_b, geracao),
        "a queda da conexão velha tirou B da ligação"
    );
    assert!(
        ler_o_canal(&mut nova, canal)
            .await
            .contains("MARCADOR-5d0c"),
        "o texto da ligação saiu do banco com B ainda nela"
    );
    sala.encerrar().await;
}

/// **O mesmo para quem recebe:** a conexão velha de quem recebe caindo,
/// com a nova viva, não desliga a ligação.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queda_da_conexao_velha_de_quem_recebe_nao_desliga() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;
    let recepcao = sala.recepcao().unwrap();
    let chave_b = chave(B).verifying_key().to_bytes();

    let (_b, fim) = ligar_e_ser_atendido(&sala, B).await;
    let _ = pessoa(&fim);
    let geracao = recepcao.geracao();

    let (velha, fim) = entrar(local(&sala), DONO).await;
    let pessoa_dona = pessoa(&fim);
    let (_nova, fim) = entrar(local(&sala), DONO).await;
    assert_eq!(pessoa(&fim), pessoa_dona);
    drop(velha);
    esperar_conexoes(&sala, pessoa_dona, 1).await;

    assert_eq!(
        recepcao.geracao(),
        geracao,
        "a queda da conexão velha de quem recebe desligou a ligação"
    );
    assert!(
        recepcao.continua_na_ligacao(chave_b, geracao),
        "a queda da conexão velha de quem recebe tirou B da ligação"
    );
    sala.encerrar().await;
}
