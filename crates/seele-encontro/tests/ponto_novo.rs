//! O ponto novo (alcance e conta, 01/12/2026) pelo socket de verdade: o relay
//! de quem hospeda, a chave da sala no `QUEM3`, a consulta do aceite selada e
//! o aparelho no registro — e que o app de antes e o ponto de antes continuam
//! se entendendo com o novo.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "teste: uma expectativa quebrada é justamente o que se quer ver falhar"
)]

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signer, SigningKey};
use seele_encontro::assinado;
use seele_encontro::Ponto;
use seele_proto::codigo::Codigo;
use seele_proto::encontro::aceite::{
    self, abrir_decisao, abrir_pedido, selar_decisao, selar_pedido, Consulta, Decide, Decisao,
    PedidoDeAceite,
};
use seele_proto::encontro::aparelho::{
    com_aparelho, ler_outro, mensagem_do_aparelho, prova, Aparelho, AparelhoAssinado,
};
use seele_proto::encontro::linhas;
use seele_proto::encontro::{
    analisar3, atende, chama, ler_resposta3, mensagem_do_moro3, mora3, moro3, quem3, Atende, Chama,
    Credencial, Marca, Marcas, Moro2, Pedido3, Resposta3, Vizinhanca, TAMANHO3,
};

const PRAZO: Duration = Duration::from_secs(5);
const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";

fn socket() -> UdpSocket {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("o loopback não abriu");
    socket.set_read_timeout(Some(PRAZO)).expect("sem prazo");
    socket
}

fn ponto_no_ar() -> SocketAddr {
    let ponto = Ponto::abrir("127.0.0.1:0".parse().unwrap(), Vizinhanca::TambemAqui)
        .expect("o ponto de encontro não subiu");
    let endereco = ponto.endereco().unwrap();
    std::thread::spawn(move || {
        let _ = ponto.servir();
    });
    endereco
}

fn ouvir(socket: &UdpSocket) -> Vec<u8> {
    let mut balde = [0_u8; TAMANHO3 + 1];
    let (n, _) = socket.recv_from(&mut balde).expect("nada chegou no prazo");
    assert_eq!(n, TAMANHO3, "todo datagrama do ENC/3 tem o tamanho fixo");
    balde[..n].to_vec()
}

fn resposta(socket: &UdpSocket) -> Resposta3 {
    ler_resposta3(&ouvir(socket)).expect("não é uma resposta do ENC/3")
}

fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn marcas_da(chave: &SigningKey) -> Marcas {
    Marcas::da_sala(&Codigo::da_chave(&chave.verifying_key().to_bytes()))
}

/// Um `MORO3` assinado de verdade, sem cookie.
fn um_moro3(chave: &SigningKey, marca: Marca, carimbo: u64) -> Moro2 {
    let publica = chave.verifying_key().to_bytes();
    let mensagem = mensagem_do_moro3(&marca, &publica, carimbo, &[]);
    Moro2 {
        marca,
        chave: publica,
        carimbo,
        dicas: Vec::new(),
        assinatura: chave.sign(&mensagem).to_bytes(),
        cookie: None,
    }
}

fn linha_do_aparelho(chave: &SigningKey, moro: &Moro2, aparelho: Aparelho) -> AparelhoAssinado {
    let mensagem = mensagem_do_aparelho(&moro.marca, &moro.chave, moro.carimbo, &aparelho);
    AparelhoAssinado {
        aparelho,
        assinatura: chave.sign(&mensagem).to_bytes(),
    }
}

/// Manda um `MORO3` (com a linha do aparelho, se houver), com a volta do
/// `DESAFIO`, e devolve o datagrama da resposta final.
fn registrar_sala(
    socket: &UdpSocket,
    ponto: SocketAddr,
    chave: &SigningKey,
    moro: &Moro2,
    aparelho: Option<Aparelho>,
) -> Vec<u8> {
    let montar = |moro: &Moro2| {
        let base = moro3(moro);
        match aparelho {
            Some(aparelho) => {
                com_aparelho(&base, &linha_do_aparelho(chave, moro, aparelho)).expect("cabe")
            }
            None => base,
        }
    };
    socket.send_to(&montar(moro), ponto).unwrap();
    let Resposta3::Desafio { cookie, .. } = resposta(socket) else {
        panic!("sem cookie, o MORO3 ouve um DESAFIO");
    };
    let com_cookie = Moro2 {
        cookie: Some(cookie),
        ..moro.clone()
    };
    socket.send_to(&montar(&com_cookie), ponto).unwrap();
    ouvir(socket)
}

fn registrar_livre(socket: &UdpSocket, ponto: SocketAddr, marca: &Marca) {
    socket.send_to(&mora3(marca, None), ponto).unwrap();
    let Resposta3::Desafio { cookie, .. } = resposta(socket) else {
        panic!("sem cookie, o MORA3 ouve um DESAFIO");
    };
    socket.send_to(&mora3(marca, Some(&cookie)), ponto).unwrap();
    assert!(matches!(resposta(socket), Resposta3::Morou { .. }));
}

#[test]
fn o_relay_de_quem_hospeda_chega_a_quem_liga_pelo_app() {
    let ponto = ponto_no_ar();
    let marcas = Marcas::do_servidor(FP).unwrap();
    let escuta = socket();
    let servidor = socket();
    registrar_livre(&escuta, ponto, marcas.escuta());
    registrar_livre(&servidor, ponto, marcas.servidor());

    let quem_liga = socket();
    quem_liga
        .send_to(
            &chama(&Chama {
                servidor: marcas.servidor().clone(),
                escuta: marcas.escuta().clone(),
                credencial: Credencial::nova("AbCdEfGhIjKlMnOpQrStUvWxYz012345").unwrap(),
                candidatos: Vec::new(),
            }),
            ponto,
        )
        .unwrap();
    let Resposta3::Chamado(chamado) = resposta(&escuta) else {
        panic!("a escuta tinha de ouvir o CHAMADO");
    };
    let relay: SocketAddr = "127.0.0.1:3478".parse().unwrap();
    let datagrama = linhas::com_relays(
        &atende(&Atende {
            escuta: chamado.escuta,
            id: chamado.id,
            endereco: servidor.local_addr().unwrap(),
            dicas: Vec::new(),
            impressao: Some([7; 32]),
        }),
        &[relay],
    )
    .unwrap();
    escuta.send_to(&datagrama, ponto).unwrap();

    let aqui = ouvir(&quem_liga);
    assert!(
        matches!(ler_resposta3(&aqui), Some(Resposta3::Aqui { endereco, .. }) if endereco == servidor.local_addr().unwrap()),
        "o app de antes lê o AQUI de sempre"
    );
    assert_eq!(linhas::relays(&aqui), vec![relay], "o app novo lê o relay");
}

#[test]
fn a_sala_diz_a_chave_no_quem3_e_o_servidor_guardado_nao() {
    let ponto = ponto_no_ar();
    let chave = SigningKey::from_bytes(&[21; 32]);
    let marcas = marcas_da(&chave);
    let sala = socket();
    let moro = um_moro3(&chave, marcas.escuta().clone(), agora_unix());
    let morou = registrar_sala(&sala, ponto, &chave, &moro, None);
    assert!(matches!(
        ler_resposta3(&morou),
        Some(Resposta3::Morou { .. })
    ));

    let quem_liga = socket();
    quem_liga.send_to(&quem3(marcas.escuta()), ponto).unwrap();
    let aqui = ouvir(&quem_liga);
    assert!(matches!(ler_resposta3(&aqui), Some(Resposta3::Aqui { .. })));
    let dita = linhas::chave(&aqui).expect("a sala diz a chave");
    assert!(
        Codigo::da_chave(&chave.verifying_key().to_bytes()).confere_chave(&dita),
        "e quem liga a confere contra o código"
    );

    let servidor = Marcas::do_servidor(FP).unwrap();
    let anfitriao = socket();
    registrar_livre(&anfitriao, ponto, servidor.escuta());
    quem_liga.send_to(&quem3(servidor.escuta()), ponto).unwrap();
    assert_eq!(linhas::chave(&ouvir(&quem_liga)), None);
}

#[test]
fn a_consulta_vai_selada_e_a_decisao_volta_so_para_quem_perguntou() {
    let ponto = ponto_no_ar();
    let semente = [33; 32];
    let chave = SigningKey::from_bytes(&semente);
    let marcas = marcas_da(&chave);
    let sala = socket();
    let moro = um_moro3(&chave, marcas.escuta().clone(), agora_unix());
    registrar_sala(&sala, ponto, &chave, &moro, None);

    // Quem liga acha a chave pelo QUEM3, confere contra o código e sela.
    let quem_liga = socket();
    quem_liga.send_to(&quem3(marcas.escuta()), ponto).unwrap();
    let dita = linhas::chave(&ouvir(&quem_liga)).unwrap();
    assert!(Codigo::da_chave(&chave.verifying_key().to_bytes()).confere_chave(&dita));
    let pedido = PedidoDeAceite {
        quem_liga: "Alexandre".to_owned(),
        quem_repassa: "Maria".to_owned(),
    };
    let (envelope, volta) = selar_pedido(&dita, [0x5A; 32], &pedido).unwrap();
    quem_liga
        .send_to(
            &aceite::consulta(&Consulta {
                escuta: marcas.escuta().clone(),
                envelope,
            }),
            ponto,
        )
        .unwrap();

    // A sala recebe, abre com a semente dela, e decide.
    let consultado = aceite::ler_consultado(&ouvir(&sala)).expect("a sala ouve o CONSULTADO");
    assert_eq!(consultado.envelope, envelope, "o envelope chega como saiu");
    let (lido, volta_da_sala) = abrir_pedido(&semente, &consultado.envelope).unwrap();
    assert_eq!(lido, pedido);
    sala.send_to(
        &aceite::decide(&Decide {
            escuta: consultado.escuta,
            id: consultado.id,
            decisao: selar_decisao(&volta_da_sala, Decisao::Aceito),
        }),
        ponto,
    )
    .unwrap();

    let decidiu = aceite::ler_decidiu(&ouvir(&quem_liga)).expect("quem liga ouve o DECIDIU");
    assert_eq!(abrir_decisao(&volta, &decidiu.decisao), Ok(Decisao::Aceito));
}

#[test]
fn a_consulta_para_uma_sala_que_nao_esta_no_ar_ouve_ninguem() {
    let ponto = ponto_no_ar();
    let marcas = marcas_da(&SigningKey::from_bytes(&[34; 32]));
    let quem_liga = socket();
    quem_liga
        .send_to(
            &aceite::consulta(&Consulta {
                escuta: marcas.escuta().clone(),
                envelope: [0; aceite::BYTES_DO_ENVELOPE],
            }),
            ponto,
        )
        .unwrap();
    assert_eq!(
        resposta(&quem_liga),
        Resposta3::Ninguem {
            marca: marcas.escuta().clone()
        }
    );
}

#[test]
fn vale_o_ultimo_aparelho_que_ligou_e_o_que_perdeu_ouve_outro_com_a_prova() {
    let ponto = ponto_no_ar();
    let chave = SigningKey::from_bytes(&[45; 32]);
    let marca = marcas_da(&chave).servidor().clone();
    let agora = agora_unix();
    let pc = socket();
    let notebook = socket();
    let do_pc = Aparelho {
        id: [1; 8],
        ligou: agora - 100,
    };
    let do_notebook = Aparelho {
        id: [2; 8],
        ligou: agora - 50,
    };

    let primeiro = um_moro3(&chave, marca.clone(), agora);
    assert!(matches!(
        ler_resposta3(&registrar_sala(&pc, ponto, &chave, &primeiro, Some(do_pc))),
        Some(Resposta3::Morou { .. })
    ));
    let segundo = um_moro3(&chave, marca.clone(), agora + 1);
    assert!(matches!(
        ler_resposta3(&registrar_sala(
            &notebook,
            ponto,
            &chave,
            &segundo,
            Some(do_notebook)
        )),
        Some(Resposta3::Morou { .. })
    ));

    // O PC reavive, com carimbo mais novo: perde, e ouve quem ficou.
    let terceiro = um_moro3(&chave, marca.clone(), agora + 2);
    let resposta_do_pc = registrar_sala(&pc, ponto, &chave, &terceiro, Some(do_pc));
    let outro = ler_outro(&resposta_do_pc).expect("o PC ouve OUTRO");
    assert_eq!(outro.aparelho, do_notebook.id);
    assert_eq!(outro.prova, prova(&terceiro.assinatura));
    assert_eq!(ler_resposta3(&resposta_do_pc), None, "o app de antes cala");

    // E quem pergunta acha o notebook.
    let quem_liga = socket();
    quem_liga.send_to(&quem3(&marca), ponto).unwrap();
    assert!(matches!(
        resposta(&quem_liga),
        Resposta3::Aqui { endereco, .. } if endereco == notebook.local_addr().unwrap()
    ));
}

#[test]
fn uma_linha_de_aparelho_que_nao_confere_vale_a_regra_de_hoje() {
    let ponto = ponto_no_ar();
    let chave = SigningKey::from_bytes(&[46; 32]);
    let marca = marcas_da(&chave).servidor().clone();
    let agora = agora_unix();
    let pc = socket();
    let outro_lugar = socket();
    let primeiro = um_moro3(&chave, marca.clone(), agora);
    registrar_sala(
        &pc,
        ponto,
        &chave,
        &primeiro,
        Some(Aparelho {
            id: [1; 8],
            ligou: agora,
        }),
    );
    // Alguém com outra chave assina uma linha de aparelho «mais nova» e a
    // pendura num MORO3 de verdade: a linha não confere, e o registro segue a
    // regra de hoje (o carimbo mais novo vence), sem calar o PC.
    let segundo = um_moro3(&chave, marca.clone(), agora + 1);
    let impostora = SigningKey::from_bytes(&[99; 32]);
    let base = moro3(&segundo);
    let pendurada = com_aparelho(
        &base,
        &linha_do_aparelho(
            &impostora,
            &segundo,
            Aparelho {
                id: [9; 8],
                ligou: agora + 1,
            },
        ),
    )
    .unwrap();
    outro_lugar.send_to(&pendurada, ponto).unwrap();
    let Resposta3::Desafio { cookie, .. } = resposta(&outro_lugar) else {
        panic!("DESAFIO");
    };
    let com_cookie = Moro2 {
        cookie: Some(cookie),
        ..segundo.clone()
    };
    let pendurada = com_aparelho(
        &moro3(&com_cookie),
        &linha_do_aparelho(
            &impostora,
            &com_cookie,
            Aparelho {
                id: [9; 8],
                ligou: agora + 1,
            },
        ),
    )
    .unwrap();
    outro_lugar.send_to(&pendurada, ponto).unwrap();
    assert!(matches!(resposta(&outro_lugar), Resposta3::Morou { .. }));
    // O PC, reavivando com o aparelho dele, volta a valer: o registro de
    // agora não tem aparelho (a linha falsa não contou).
    let terceiro = um_moro3(&chave, marca, agora + 2);
    assert!(matches!(
        ler_resposta3(&registrar_sala(
            &pc,
            ponto,
            &chave,
            &terceiro,
            Some(Aparelho {
                id: [1; 8],
                ligou: agora
            })
        )),
        Some(Resposta3::Morou { .. })
    ));
}

#[test]
fn o_moro3_com_aparelho_ainda_registra_num_ponto_de_antes() {
    // O ponto de antes lê só a primeira linha e confere a assinatura de
    // sempre: o MORO3 com a linha do aparelho tem de passar nas duas.
    let chave = SigningKey::from_bytes(&[47; 32]);
    let moro = um_moro3(&chave, marcas_da(&chave).servidor().clone(), agora_unix());
    let datagrama = com_aparelho(
        &moro3(&moro),
        &linha_do_aparelho(
            &chave,
            &moro,
            Aparelho {
                id: [1; 8],
                ligou: moro.carimbo,
            },
        ),
    )
    .unwrap();
    let Some(Pedido3::Moro3(lido)) = analisar3(&datagrama) else {
        panic!("o ponto de antes lê o MORO3");
    };
    assert!(
        assinado::conferir3(&lido),
        "e a assinatura de sempre confere"
    );
}

#[test]
fn um_moro3_de_antes_continua_morando_no_ponto_novo() {
    let ponto = ponto_no_ar();
    let chave = SigningKey::from_bytes(&[48; 32]);
    let moro = um_moro3(&chave, marcas_da(&chave).servidor().clone(), agora_unix());
    let sala = socket();
    assert!(matches!(
        ler_resposta3(&registrar_sala(&sala, ponto, &chave, &moro, None)),
        Some(Resposta3::Morou { .. })
    ));
}
