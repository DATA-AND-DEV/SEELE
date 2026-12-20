//! O texto de uma ligação não passa para a ligação seguinte.
//!
//! A sala pessoal é um servidor de banco em memória que fica no ar enquanto o
//! app de quem recebe está aberto, e uma ligação acaba sem a sala fechar. Até
//! esta correção, o que se disse numa ligação continuava no banco, e a pessoa
//! seguinte o lia ao abrir o canal: o cliente pede a página, e o servidor a
//! devolve.
//!
//! A regra: uma ligação é o tempo em que há alguém além de quem hospeda, até a
//! última pessoa de fora sair e a tolerância de reconexão vencer, ou até quem
//! hospeda desligar. Quando ela acaba, o texto dela deixa de existir. Quem
//! entra numa ligação em curso lê o que já foi dito nela, e quem cai e volta
//! dentro da tolerância continua na mesma ligação.
//!
//! Todo endereço daqui é `127.0.0.1`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use seele_core::confere_codigo::chave_do_pino;
use seele_core::enlace::{Aviso as AvisoDoEnlace, Destino, Enlace, Esperada};
use seele_core::{MemoryPinStore, PinStore};
use seele_proto::codigo::Codigo;
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_proto::ids::{ChannelId, ClientMessageId, MessageId};
use seele_server::hospedagem::Hospedagem;
use seele_server::recepcao::Aviso;

mod par_cru;
mod vaga;

/// Quem hospeda.
const DONO: u8 = 1;
/// Quem liga primeiro.
const B: u8 = 2;
/// Quem liga depois.
const C: u8 = 3;
/// Outra pessoa, nova.
const D: u8 = 4;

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

/// Liga para a sala de `DONO` pelo código, com o `Enlace` do produto.
async fn ligar(sala: SocketAddr, semente: u8, apelido: &str) -> Enlace {
    let codigo = codigo_de(DONO);
    Enlace::conectar(
        Destino {
            servidor: sala,
            nome_tls: seele_proto::transport::NOME_DA_SALA.into(),
            chave_do_pin: chave_do_pino(&codigo),
            apelido: apelido.into(),
            segredo: None,
            esperada: Some(Esperada::Codigo(codigo)),
            o_pino_prova_o_servidor: false,
            aceito: None,
        },
        chave(semente),
        Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
    )
    .await
    .unwrap_or_else(|falha| panic!("{apelido} não entrou na ligação: {falha:?}"))
}

/// Liga, espera o toque de `semente` e o atende.
async fn ligar_e_ser_atendido(sala: &Hospedagem, semente: u8, apelido: &str) -> Enlace {
    let recepcao = sala.recepcao().expect("a sala subiu sem campainha");
    let mut avisos = recepcao.assinar();
    let onde = local(sala);
    let apelido = apelido.to_owned();
    let ligando = tokio::spawn(async move { ligar(onde, semente, &apelido).await });
    let toque = loop {
        let aviso = tokio::time::timeout(Duration::from_secs(10), avisos.recv())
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
    tokio::time::timeout(Duration::from_secs(10), ligando)
        .await
        .expect("quem foi atendido não entrou em 10 s")
        .unwrap()
}

fn o_canal(enlace: &Enlace) -> ChannelId {
    enlace
        .sessao()
        .channels
        .first()
        .expect("a sala pessoal não tem canal")
        .id
}

/// Tudo o que chega a `enlace` durante `prazo`. Um prazo fixo, e não um
/// silêncio: o servidor manda quadros periódicos, e um silêncio pode nunca vir.
async fn o_que_chega(enlace: &mut Enlace, prazo: Duration) -> Vec<ServerMessage> {
    let fim = tokio::time::Instant::now() + prazo;
    let mut chegou = Vec::new();
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        if falta.is_zero() {
            return chegou;
        }
        match tokio::time::timeout(falta, enlace.proximo()).await {
            Ok(AvisoDoEnlace::Mensagem(mensagem)) => chegou.push(*mensagem),
            Ok(AvisoDoEnlace::Encerrado(_)) | Err(_) => return chegou,
            Ok(_) => {}
        }
    }
}

/// Escreve `corpo` e espera o servidor devolvê-lo gravado. Devolve o id.
async fn escrever(enlace: &mut Enlace, corpo: &str, chave_do_envio: u64) -> MessageId {
    let canal = o_canal(enlace);
    enlace
        .dizer(canal, corpo.into(), None, ClientMessageId(chave_do_envio))
        .await
        .expect("escrever");
    let fim = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        assert!(!falta.is_zero(), "«{corpo}» não voltou gravado em 10 s");
        if let Ok(AvisoDoEnlace::Mensagem(mensagem)) =
            tokio::time::timeout(falta, enlace.proximo()).await
        {
            if let ServerMessage::MessageReceived { id, body, .. } = *mensagem {
                if body == corpo {
                    return id;
                }
            }
        }
    }
}

/// O que `enlace` lê do canal ao abri-lo: pede a página como a casca pede, e
/// devolve tudo o que chegou, como texto, para procurar um marcador em
/// qualquer quadro (histórico, edição, resposta).
async fn ler_o_canal(enlace: &mut Enlace) -> String {
    let canal = o_canal(enlace);
    enlace.abrir_linha(canal).await.expect("abrir o canal");
    enlace
        .historico(canal, 100)
        .await
        .expect("pedir o histórico");
    format!(
        "{:?}",
        o_que_chega(enlace, Duration::from_millis(1_500)).await
    )
}

/// Lê o enlace até a despedida.
async fn despedida(enlace: &mut Enlace) -> Option<DisconnectReason> {
    let fim = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        if falta.is_zero() {
            return None;
        }
        match tokio::time::timeout(falta, enlace.proximo()).await {
            Ok(AvisoDoEnlace::Mensagem(mensagem)) => {
                if let ServerMessage::Disconnecting { reason } = *mensagem {
                    return Some(reason);
                }
            }
            Ok(AvisoDoEnlace::Encerrado(seele_core::enlace::Motivo::Moderado(razao))) => {
                return Some(razao);
            }
            Ok(AvisoDoEnlace::Encerrado(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// **Quem hospeda desliga, e outra pessoa liga depois.** O caso 1b da prova:
/// D não estava na ligação de B, e não lê nada dela. A primeira mensagem de D
/// é a de número 1: o número não conta quantas houve antes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn depois_de_quem_hospeda_desligar_a_pessoa_seguinte_nao_le_a_ligacao_anterior() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;
    let recepcao = sala.recepcao().unwrap();

    let mut b = ligar_e_ser_atendido(&sala, B, "bia").await;
    escrever(&mut b, "MARCADOR-DE-B-7d21", 1).await;
    escrever(&mut b, "outra de B", 2).await;

    recepcao.desligar();
    assert_eq!(
        despedida(&mut b).await,
        Some(DisconnectReason::ChamadaEncerrada),
        "B não leu o fim da ligação"
    );

    let mut d = ligar_e_ser_atendido(&sala, D, "davi").await;
    let lido = ler_o_canal(&mut d).await;
    assert!(
        !lido.contains("MARCADOR-DE-B-7d21"),
        "D leu o texto da ligação anterior: {lido}"
    );
    let primeira = escrever(&mut d, "a primeira de D", 1).await;
    assert_eq!(
        primeira,
        MessageId(1),
        "o número da primeira mensagem de D conta as da ligação anterior"
    );
    sala.encerrar().await;
}

/// **Quem entra numa ligação em curso lê o que já foi dito nela.** B continua
/// na ligação quando C é atendido.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quem_entra_numa_ligacao_em_curso_le_o_que_ja_foi_dito() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;

    let mut b = ligar_e_ser_atendido(&sala, B, "bia").await;
    escrever(&mut b, "MARCADOR-EM-CURSO-c41e", 1).await;

    let mut c = ligar_e_ser_atendido(&sala, C, "caio").await;
    let lido = ler_o_canal(&mut c).await;
    assert!(
        lido.contains("MARCADOR-EM-CURSO-c41e"),
        "C entrou com a ligação em curso e não leu o que já tinha sido dito: {lido}"
    );
    let ainda = ler_o_canal(&mut b).await;
    assert!(
        ainda.contains("MARCADOR-EM-CURSO-c41e"),
        "B perdeu o próprio texto quando C entrou: {ainda}"
    );
    sala.encerrar().await;
}

/// **Quem cai e volta dentro da tolerância continua na mesma ligação**, e com
/// o texto dela.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quem_cai_e_volta_dentro_da_tolerancia_continua_com_o_texto() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;

    let mut b = ligar_e_ser_atendido(&sala, B, "bia").await;
    escrever(&mut b, "MARCADOR-DA-VOLTA-5e90", 1).await;
    b.sair().await;
    drop(b);

    // Volta sem tocar: a chave de B ainda está aprovada nesta ligação.
    let mut de_volta = tokio::time::timeout(Duration::from_secs(10), ligar(local(&sala), B, "bia"))
        .await
        .expect("B não voltou sem tocar dentro da tolerância");
    let lido = ler_o_canal(&mut de_volta).await;
    assert!(
        lido.contains("MARCADOR-DA-VOLTA-5e90"),
        "B voltou dentro da tolerância e perdeu o texto da ligação: {lido}"
    );
    sala.encerrar().await;
}

/// **B sai e C liga logo depois, com quem hospeda ainda no ar.** O caso 1 da
/// prova de 20/12. A tolerância de B ainda corre, mas não há ninguém de fora
/// dentro: atender C começa outra ligação (decisão de 20/12). C não lê B,
/// e B, se voltar, toca de novo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn b_sai_e_c_liga_logo_depois_com_quem_hospeda_no_ar_e_nao_le_b() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;
    let recepcao = sala.recepcao().unwrap();
    let _dona = ligar(local(&sala), DONO, "dona").await;

    let mut b = ligar_e_ser_atendido(&sala, B, "bia").await;
    escrever(&mut b, "MARCADOR-B-SO-NESTA-LIGACAO-9f3c", 1).await;
    b.sair().await;
    drop(b);

    let mut c = ligar_e_ser_atendido(&sala, C, "caio").await;
    let lido = ler_o_canal(&mut c).await;
    assert!(
        !lido.contains("MARCADOR-B-SO-NESTA-LIGACAO-9f3c"),
        "C leu o texto da ligação de B: {lido}"
    );

    // B volta: a ligação dele acabou quando C foi atendido, e ele toca.
    let mut avisos = recepcao.assinar();
    let onde = local(&sala);
    let voltando = tokio::spawn(async move { ligar(onde, B, "bia").await });
    let tocou = loop {
        match tokio::time::timeout(Duration::from_secs(10), avisos.recv()).await {
            Ok(Ok(Aviso::Tocou { codigo, .. })) if codigo == codigo_de(B) => break true,
            Ok(Ok(_)) => {}
            _ => break false,
        }
    };
    voltando.abort();
    assert!(tocou, "B voltou à ligação nova sem tocar");
    sala.encerrar().await;
}

/// **A ligação acaba quando a tolerância vence, e o texto sai na hora**, sem
/// esperar a ligação seguinte: quem hospeda, entrando de novo, não acha nada
/// no servidor.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quando_a_tolerancia_vence_o_texto_sai_do_servidor_na_hora() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;
    sala.recepcao()
        .unwrap()
        .definir_tolerancia(Duration::from_millis(300));

    let mut b = ligar_e_ser_atendido(&sala, B, "bia").await;
    escrever(&mut b, "MARCADOR-DA-TOLERANCIA-1b7a", 1).await;
    b.sair().await;
    drop(b);
    tokio::time::sleep(Duration::from_secs(1)).await;

    let mut dona = ligar(local(&sala), DONO, "dona").await;
    let lido = ler_o_canal(&mut dona).await;
    assert!(
        !lido.contains("MARCADOR-DA-TOLERANCIA-1b7a"),
        "a tolerância venceu e o texto continuou no servidor: {lido}"
    );
    sala.encerrar().await;
}

/// **A tela de quem hospeda** (decisão a′): quando a ligação acaba,
/// quem hospeda continua com a conversa na tela; quando a seguinte começa, a
/// sessão dele recebe a remoção de cada mensagem antiga **antes** da primeira
/// da ligação nova, que volta a ser a número 1 e não é descartada como repetida.
/// O que quem hospeda escreveu sozinho entre as duas sai também.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tela_de_quem_hospeda_fica_com_a_conversa_ate_a_seguinte_comecar() {
    let _vaga = vaga::minha();
    let sala = subir_a_sala().await;
    sala.recepcao()
        .unwrap()
        .definir_tolerancia(Duration::from_millis(300));
    let mut dona = ligar(local(&sala), DONO, "dona").await;

    let mut b = ligar_e_ser_atendido(&sala, B, "bia").await;
    let de_b = escrever(&mut b, "MARCADOR-B-a7", 1).await;
    b.sair().await;
    drop(b);

    // A ligação acaba, e a tela de quem hospeda não perde nada.
    let no_fim = o_que_chega(&mut dona, Duration::from_millis(1_500)).await;
    assert!(
        !no_fim
            .iter()
            .any(|quadro| matches!(quadro, ServerMessage::MessageRemoved { .. })),
        "a conversa sumiu da tela de quem hospeda no fim da ligação: {no_fim:?}"
    );

    // Sozinha, quem hospeda escreve: o número não repete o que a tela mostra.
    let sozinha = escrever(&mut dona, "MARCADOR-SOZINHA-3c", 9).await;
    assert!(
        sozinha.get() > de_b.get(),
        "sozinha, quem hospeda ganhou o número {sozinha:?}, que a tela já mostra"
    );

    let mut c = ligar_e_ser_atendido(&sala, C, "caio").await;
    let primeira = escrever(&mut c, "a primeira de C", 1).await;
    assert_eq!(
        primeira,
        MessageId(1),
        "o número de C contou a ligação anterior"
    );

    let na_tela = o_que_chega(&mut dona, Duration::from_millis(1_500)).await;
    let posicao = |achar: &dyn Fn(&ServerMessage) -> bool| na_tela.iter().position(achar);
    let tirou_b =
        posicao(&|q| matches!(q, ServerMessage::MessageRemoved { id, .. } if *id == de_b));
    let tirou_sozinha =
        posicao(&|q| matches!(q, ServerMessage::MessageRemoved { id, .. } if *id == sozinha));
    let chegou_c = posicao(
        &|q| matches!(q, ServerMessage::MessageReceived { body, .. } if body == "a primeira de C"),
    );
    let (Some(tirou_b), Some(tirou_sozinha), Some(chegou_c)) = (tirou_b, tirou_sozinha, chegou_c)
    else {
        panic!("a tela de quem hospeda não recebeu as remoções e a primeira de C: {na_tela:?}");
    };
    assert!(
        tirou_b < chegou_c && tirou_sozinha < chegou_c,
        "a primeira de C chegou antes de a conversa anterior sair da tela: {na_tela:?}"
    );

    let lido = ler_o_canal(&mut c).await;
    assert!(
        !lido.contains("MARCADOR-B-a7") && !lido.contains("MARCADOR-SOZINHA-3c"),
        "C leu a ligação anterior ou o que quem hospeda escreveu sozinha: {lido}"
    );
    sala.encerrar().await;
}

/// **O controle: um servidor comum não muda.** Quem entra depois lê o que foi
/// dito antes, porque um servidor é um lugar, e não uma ligação.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn num_servidor_comum_quem_entra_depois_le_o_que_foi_dito_antes() {
    let _vaga = vaga::minha();
    let guardado = Hospedagem::iniciar(
        0,
        seele_server::persistence::Location::Memory,
        "Casa",
        None,
        |_| Ok(()),
    )
    .await
    .unwrap();
    let onde = SocketAddr::from(([127, 0, 0, 1], guardado.endereco().port()));

    let mut b = par_cru::ate_a_prova(onde, &chave(B), "bia").await;
    let canal = loop {
        if let ServerMessage::Session { channels, .. } =
            tokio::time::timeout(Duration::from_secs(10), b.proximo())
                .await
                .expect("B não entrou no servidor")
                .unwrap()
        {
            break channels.first().expect("o servidor não tem canal").id;
        }
    };
    b.mandar(&ClientMessage::SendMessage {
        channel: canal,
        body: "MARCADOR-SERVIDOR-88e1".into(),
        replies_to: None,
        client_message_id: ClientMessageId(1),
    })
    .await
    .unwrap();
    loop {
        if let ServerMessage::MessageReceived { body, .. } =
            tokio::time::timeout(Duration::from_secs(10), b.proximo())
                .await
                .expect("a mensagem de B não voltou gravada")
                .unwrap()
        {
            if body == "MARCADOR-SERVIDOR-88e1" {
                break;
            }
        }
    }
    drop(b);

    let mut c = par_cru::ate_a_prova(onde, &chave(C), "caio").await;
    c.mandar(&ClientMessage::FetchHistory {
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
        match tokio::time::timeout(falta, c.proximo()).await {
            Ok(Ok(quadro)) => lido.push(quadro),
            _ => break,
        }
    }
    assert!(
        format!("{lido:?}").contains("MARCADOR-SERVIDOR-88e1"),
        "num servidor comum, quem entrou depois não leu o histórico: {lido:?}"
    );
    guardado.encerrar().await;
}
