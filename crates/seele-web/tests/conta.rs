//! A conta na página (C4): o que o `.wasm` faz por ela, provado no nativo.
//!
//! A página só **entra** (desenho da conta, decisão F): deriva as chaves da
//! senha, abre o cofre que o serviço devolveu e lê e grava as listas cifradas.
//! Tudo pelo `seele-conta`, o mesmo do app, atrás de uma fronteira de JSON
//! (`conta::operar`). A chave da identidade sai daqui uma vez, em PKCS#8, para
//! a página a importar no WebCrypto como não exportável.
//!
//! Só com a feature `conta` (o `seele_web_conta.wasm`):
//! `cargo test -p seele-web --features conta`.

#![cfg(feature = "conta")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::api::{
    ChavePublica, Cofre, ItemDaLista, PedidoCriarConta, RespostaGravarListas, RespostaListas,
    VersaoDoItem,
};
use seele_conta::listas::{self, Amigo, ChaveDasListas, Conteudo, Lista, Registro, Servidor};
use seele_conta::senha::{self, Parametros};
use seele_conta::{cofre, Aleatorio};
use seele_web::conta::operar;
use serde_json::{json, Value};

struct Contador(u64);

impl Aleatorio for Contador {
    fn preencher(&mut self, destino: &mut [u8]) {
        for byte in destino {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *byte = (self.0 >> 56) as u8;
        }
    }
}

const RAPIDOS: Parametros = Parametros {
    memoria_kib: 64,
    passadas: 1,
    paralelismo: 1,
};

fn b64(bytes: &[u8]) -> String {
    Cofre::try_from(bytes.to_vec()).unwrap().to_string()
}

fn chamar(pedido: Value) -> Value {
    operar(&pedido.to_string())
}

fn acaso(n: usize) -> String {
    let mut bytes = vec![0u8; n];
    Contador(99).preencher(&mut bytes);
    b64(&bytes)
}

/// O vetor fixo de `crates/seele-conta/tests/senha_e_cofre.rs`, pela fronteira
/// da página: se o app e a página divergirem, a conta criada num não abre no
/// outro. O `cargo xtask web` repete este mesmo vetor dentro do `.wasm`.
#[test]
fn derivar_repete_o_vetor_fixo_do_app() {
    let sal = b64(&[0x5e; 16]);
    let saida = chamar(json!({ "acao": "derivar", "senha": "SEELE é nosso", "sal": sal }));
    let auth = seele_conta::api::ChaveDeAuth::from(hex32(VETOR_AUTH));
    assert_eq!(saida["auth"], json!(auth.to_string()), "{saida}");
    // A chave do cofre não sai: fica no `.wasm` para o `abrir`. Um cofre
    // selado com a do vetor abre com ela.
    let identidade = [0x33u8; 32];
    let selado = seele_conta::cofre::selar(
        &seele_conta::senha::derivar("SEELE é nosso", &[0x5e; 16])
            .unwrap()
            .cofre,
        &identidade,
        &mut Contador(4),
    );
    assert!(!saida.to_string().contains(&b64(&hex32(VETOR_COFRE))));
    let aberto = chamar(json!({
        "acao": "abrir",
        "cofre": b64(&selado),
        "chave_publica": seele_conta::chave_publica(&identidade).to_string(),
    }));
    assert_eq!(aberto["identidade"], json!(b64(&identidade)), "{aberto}");
}

const VETOR_AUTH: &str = "b6ba78c1a1b6af501d52d30ffd507f3396e88ba949b722e2a0b2155ca01f428a";
const VETOR_COFRE: &str = "36b226447d8e9204c46a34710606f461621059163cb45d34e26d8b75d8cc6ee5";

fn hex32(texto: &str) -> [u8; 32] {
    let mut saida = [0u8; 32];
    for (i, byte) in saida.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).unwrap();
    }
    saida
}

#[test]
fn derivar_recusa_senha_vazia_e_sal_torto() {
    let vazia = chamar(json!({ "acao": "derivar", "senha": "", "sal": b64(&[1; 16]) }));
    assert_eq!(vazia["erro"], "senha-vazia");
    let torto = chamar(json!({ "acao": "derivar", "senha": "x", "sal": b64(&[1; 15]) }));
    assert_eq!(torto["erro"], "formato");
}

#[test]
fn uma_acao_que_nao_existe_e_um_erro_e_nao_um_panico() {
    assert_eq!(
        chamar(json!({ "acao": "inventar" }))["erro"],
        "acao-desconhecida"
    );
    assert_eq!(operar("não é json")["erro"], "formato");
}

/// Sela a identidade com a senha «senha boa» (parâmetros de produção, como o
/// app) e faz o `derivar` dela pela fronteira: a chave do cofre fica à espera
/// do `abrir`. Devolve o cofre selado.
fn cofre_de(identidade: &[u8; 32]) -> String {
    let chaves = senha::derivar("senha boa", &[9u8; 16]).unwrap();
    let selado = cofre::selar(&chaves.cofre, identidade, &mut Contador(1));
    let derivou =
        chamar(json!({ "acao": "derivar", "senha": "senha boa", "sal": b64(&[9u8; 16]) }));
    assert_eq!(
        derivou["auth"],
        json!(seele_conta::api::ChaveDeAuth::from(chaves.auth).to_string())
    );
    b64(&selado)
}

#[test]
fn abrir_o_cofre_da_a_identidade_em_pkcs8_e_a_chave_publica() {
    let identidade = [0x11u8; 32];
    let selado = cofre_de(&identidade);
    let conta = seele_conta::chave_publica(&identidade);
    let saida = chamar(json!({
        "acao": "abrir",
        "cofre": selado,
        "chave_publica": conta.to_string(),
    }));
    assert!(saida.get("erro").is_none(), "{saida}");
    assert_eq!(saida["identidade"], json!(b64(&identidade)));
    // O PKCS#8 do Ed25519 (RFC 8410): o cabeçalho fixo e os 32 bytes.
    let mut pkcs8 = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    pkcs8.extend_from_slice(&identidade);
    assert_eq!(saida["pkcs8"], json!(b64(&pkcs8)));
    // A chave pública como a página guarda a dela: um vetor de bytes.
    let publica: Vec<u8> = conta.bytes().to_vec();
    assert_eq!(saida["publica"], json!(publica));
    // A chave do cofre some no `abrir`: outro `abrir` pede a senha de novo.
    let de_novo =
        chamar(json!({ "acao": "abrir", "cofre": selado, "chave_publica": conta.to_string() }));
    assert_eq!(de_novo["erro"], "sem-senha");
}

#[test]
fn abrir_o_cofre_recusa_outra_senha_e_outra_pessoa() {
    let identidade = [0x11u8; 32];
    // Um cofre selado com outra senha não abre com a de «senha boa».
    let outra = senha::derivar_com("senha ruim", &[9u8; 16], RAPIDOS).unwrap();
    let de_outra_senha = b64(&cofre::selar(&outra.cofre, &identidade, &mut Contador(2)));
    let selado = cofre_de(&identidade);
    let conta = seele_conta::chave_publica(&identidade);
    let errada = chamar(json!({
        "acao": "abrir",
        "cofre": de_outra_senha,
        "chave_publica": conta.to_string(),
    }));
    assert_eq!(errada["erro"], "nao-abre");

    let de_outro: ChavePublica = seele_conta::chave_publica(&[0x22u8; 32]);
    // A chave do cofre sumiu no `abrir` que falhou: deriva de novo.
    chamar(json!({ "acao": "derivar", "senha": "senha boa", "sal": b64(&[9u8; 16]) }));
    let outra_pessoa = chamar(json!({
        "acao": "abrir",
        "cofre": selado,
        "chave_publica": de_outro.to_string(),
    }));
    assert_eq!(outra_pessoa["erro"], "outra-pessoa");
}

fn item_remoto(identidade: &[u8; 32], conteudo: Conteudo, versao: u64) -> ItemDaLista {
    let chave = ChaveDasListas::da_identidade(identidade);
    let id = chave.id_do_item(&conteudo);
    let registro = Registro {
        mudado_em: 1_000,
        aparelho: "PC da sala".to_owned(),
        conteudo: Some(conteudo),
    };
    let cifrado = listas::cifrar(&chave, &id, &registro, &mut Contador(5)).unwrap();
    ItemDaLista {
        id,
        versao,
        apagado: false,
        cifrado: cifrado.try_into().unwrap(),
    }
}

fn servidor(chave: &str, nome: &str) -> Conteudo {
    Conteudo::Servidor(Servidor {
        chave: chave.to_owned(),
        nome: nome.to_owned(),
        endereco: Some("#ABCD-EFGH".to_owned()),
        convite: None,
        icone: None,
        hospedado_em: Some("PC da sala".to_owned()),
    })
}

fn amigo(codigo: &str, nome: &str) -> Conteudo {
    Conteudo::Amigo(Amigo {
        codigo: codigo.to_owned(),
        nome: nome.to_owned(),
        e_ponte: true,
    })
}

#[test]
fn juntar_abre_as_listas_e_mostra_servidores_e_amigos() {
    let identidade = [7u8; 32];
    let resposta = RespostaListas {
        itens: vec![
            item_remoto(&identidade, servidor("ABCD-EFGH", "Taverna"), 1),
            item_remoto(&identidade, amigo("ana-1234", "Ana"), 2),
        ],
        versao: 2,
    };
    let saida = chamar(json!({
        "acao": "listas_juntar",
        "identidade": b64(&identidade),
        "lista": null,
        "resposta": resposta,
    }));
    assert!(saida.get("erro").is_none(), "{saida}");
    assert_eq!(saida["servidores"][0]["nome"], "Taverna");
    assert_eq!(saida["servidores"][0]["hospedado_em"], "PC da sala");
    assert_eq!(saida["amigos"][0]["codigo"], "ana-1234");
    assert_eq!(saida["amigos"][0]["e_ponte"], true);
    assert_eq!(saida["mudaram"].as_array().unwrap().len(), 2);
    // A lista volta inteira, para a página guardar e mandar de volta.
    let lista: Lista = serde_json::from_value(saida["lista"].clone()).unwrap();
    assert_eq!(lista.versao(), 2);
}

/// **O Cloudflare da pessoa não entra na página** (desde a 2.0.6): o item vem
/// do serviço junto com os outros, e o `listas_juntar` o deixa de fora sem
/// abrir: nem a lista que volta ao JavaScript, nem a vista, nem os ids que
/// mudaram falam dele, e o resto chega como sempre. E a página não o grava.
/// As credenciais são falsas.
#[test]
fn o_cloudflare_da_conta_nao_chega_a_pagina_nem_e_gravado_por_ela() {
    use seele_conta::listas::{ChaveDoCloudflare, Cloudflare};
    let identidade = [7u8; 32];
    let segredo = "tokenFalsoQueONavegadorNuncaVe_0123456789abcdef";
    let cloudflare = Conteudo::Cloudflare(Cloudflare {
        turn: Some(ChaveDoCloudflare {
            id: "idturnfalsoparaapagina".to_owned(),
            segredo: segredo.to_owned(),
        }),
        sfu: None,
        aceite_relay: Some(1),
        aceite_nuvem: None,
        teto_gb: Some(10),
    });
    let id_da_cloudflare = ChaveDasListas::da_identidade(&identidade).id_da_cloudflare();
    let resposta = RespostaListas {
        itens: vec![
            item_remoto(&identidade, cloudflare, 1),
            item_remoto(&identidade, amigo("ana-1234", "Ana"), 2),
        ],
        versao: 2,
    };
    let saida = chamar(json!({
        "acao": "listas_juntar",
        "identidade": b64(&identidade),
        "lista": null,
        "resposta": resposta,
    }));
    assert!(saida.get("erro").is_none(), "{saida}");
    let texto = saida.to_string();
    assert!(
        !texto.contains(segredo),
        "o segredo chegou à página: {texto}"
    );
    assert!(!texto.contains("idturnfalso"), "{texto}");
    assert!(
        !texto.contains(&id_da_cloudflare),
        "o item nem aparece: {texto}"
    );
    assert!(!texto.contains("cloudflare"), "{texto}");
    assert_eq!(saida["mudaram"].as_array().unwrap().len(), 1);
    assert_eq!(saida["ilegiveis"], json!([]));
    assert_eq!(saida["amigos"][0]["codigo"], "ana-1234");
    let lista: Lista = serde_json::from_value(saida["lista"].clone()).unwrap();
    assert_eq!(lista.versao(), 2, "a versão anda, para não pedir de novo");

    let mudou = chamar(json!({
        "acao": "listas_mudar",
        "identidade": b64(&identidade),
        "lista": null,
        "conteudo": { "tipo": "cloudflare", "turn": { "id": "x", "segredo": "y" } },
        "agora_ms": 1,
        "aparelho": "navegador",
    }));
    assert_eq!(mudou["erro"], "formato", "{mudou}");
}

#[test]
fn juntar_com_a_chave_de_outra_identidade_nao_le_nada() {
    let resposta = RespostaListas {
        itens: vec![item_remoto(&[7u8; 32], amigo("ana-1234", "Ana"), 1)],
        versao: 1,
    };
    let saida = chamar(json!({
        "acao": "listas_juntar",
        "identidade": b64(&[8u8; 32]),
        "lista": null,
        "resposta": resposta,
    }));
    assert_eq!(saida["amigos"], json!([]));
    assert_eq!(saida["ilegiveis"].as_array().unwrap().len(), 1);
}

#[test]
fn os_contatos_da_pagina_somam_aos_amigos_e_sobem_cifrados() {
    let identidade = [7u8; 32];
    let mudou = chamar(json!({
        "acao": "listas_mudar",
        "identidade": b64(&identidade),
        "lista": null,
        "conteudo": { "tipo": "amigo", "codigo": "bia-5678", "nome": "Bia" },
        "agora_ms": 5_000,
        "aparelho": "navegador",
    }));
    assert!(mudou.get("erro").is_none(), "{mudou}");
    assert_eq!(mudou["amigos"][0]["codigo"], "bia-5678");
    let id = mudou["id"].as_str().unwrap().to_owned();

    // Sem acaso bastante, nada sai (um nonce zerado não é nonce).
    let curto = chamar(json!({
        "acao": "listas_enviar",
        "identidade": b64(&identidade),
        "lista": mudou["lista"],
        "acaso": acaso(4),
    }));
    assert_eq!(curto["erro"], "acaso-curto");
    assert_eq!(curto["precisa"], 12);

    let envio = chamar(json!({
        "acao": "listas_enviar",
        "identidade": b64(&identidade),
        "lista": mudou["lista"],
        "acaso": acaso(12),
    }));
    assert!(envio.get("erro").is_none(), "{envio}");
    let item = &envio["pedido"]["itens"][0];
    assert_eq!(item["id"], json!(id));
    assert_eq!(item["apagado"], false);
    // O serviço não lê o nome do amigo.
    assert!(!envio.to_string().contains("Bia"));
    // E o que subiu abre com a chave das listas da mesma identidade.
    let cifrado: seele_conta::api::Cifrado =
        serde_json::from_value(item["cifrado"].clone()).unwrap();
    let chave = ChaveDasListas::da_identidade(&identidade);
    let aberto = listas::decifrar(&chave, &id, cifrado.bytes()).unwrap();
    assert_eq!(aberto.conteudo, Some(amigo_sem_ponte("bia-5678", "Bia")));

    // O serviço gravou: a pendência some, e um envio novo não leva nada.
    let gravou = RespostaGravarListas {
        versao: 3,
        itens: vec![VersaoDoItem { id, versao: 3 }],
    };
    let depois = chamar(json!({
        "acao": "listas_enviado",
        "identidade": b64(&identidade),
        "lista": mudou["lista"],
        "enviada": mudou["lista"],
        "resposta": gravou,
    }));
    assert!(depois.get("erro").is_none(), "{depois}");
    let de_novo = chamar(json!({
        "acao": "listas_enviar",
        "identidade": b64(&identidade),
        "lista": depois["lista"],
        "acaso": acaso(12),
    }));
    assert_eq!(de_novo["pedido"]["itens"], json!([]));
}

fn amigo_sem_ponte(codigo: &str, nome: &str) -> Conteudo {
    Conteudo::Amigo(Amigo {
        codigo: codigo.to_owned(),
        nome: nome.to_owned(),
        e_ponte: false,
    })
}

#[test]
fn o_que_mudou_durante_o_envio_continua_pendente() {
    let identidade = [7u8; 32];
    let base = json!({ "acao": "listas_mudar", "identidade": b64(&identidade), "lista": null,
        "conteudo": { "tipo": "amigo", "codigo": "bia-5678", "nome": "Bia" },
        "agora_ms": 5_000, "aparelho": "navegador" });
    let antes = chamar(base);
    let enviada = antes["lista"].clone();
    let id = antes["id"].as_str().unwrap().to_owned();
    // Enquanto o envio ia, a pessoa renomeou a Bia.
    let renomeada = chamar(
        json!({ "acao": "listas_mudar", "identidade": b64(&identidade),
        "lista": enviada, "conteudo": { "tipo": "amigo", "codigo": "bia-5678", "nome": "Beatriz" },
        "agora_ms": 6_000, "aparelho": "navegador" }),
    );
    let depois = chamar(json!({
        "acao": "listas_enviado",
        "identidade": b64(&identidade),
        "lista": renomeada["lista"],
        "enviada": enviada,
        "resposta": RespostaGravarListas { versao: 3, itens: vec![VersaoDoItem { id, versao: 3 }] },
    }));
    let envio = chamar(json!({
        "acao": "listas_enviar",
        "identidade": b64(&identidade),
        "lista": depois["lista"],
        "acaso": acaso(12),
    }));
    assert_eq!(envio["pedido"]["itens"].as_array().unwrap().len(), 1);
}

#[test]
fn identidade_torta_e_lista_torta_sao_formato() {
    let torta = chamar(
        json!({ "acao": "listas_juntar", "identidade": b64(&[1; 31]),
        "lista": null, "resposta": { "itens": [], "versao": 0 } }),
    );
    assert_eq!(torta["erro"], "formato");
    let lista = chamar(
        json!({ "acao": "listas_juntar", "identidade": b64(&[1; 32]),
        "lista": { "nada": 1 }, "resposta": { "itens": [], "versao": 0 } }),
    );
    assert_eq!(lista["erro"], "formato");
}

/// **Só a bancada cria conta pela página** (`prova`): a página de verdade só
/// entra (decisão F). O pedido sai assinado pela identidade dada e com o cofre
/// selado pela senha, como o app o faria.
#[cfg(feature = "prova")]
#[test]
fn a_bancada_cria_a_conta_que_a_pagina_abre() {
    use seele_conta::api::PedidoCriarConta;
    let identidade = [0x44u8; 32];
    let desafio = seele_conta::api::Desafio::from([0x55u8; 32]);
    let pedido = seele_web::conta::criar_para_a_bancada(
        &json!({
            "identidade": b64(&identidade),
            "email": "ana@exemplo.com",
            "senha": "senha boa",
            "sal": b64(&[9u8; 16]),
            "desafio": desafio.to_string(),
            "acaso": acaso(12),
        })
        .to_string(),
    );
    let pedido: PedidoCriarConta = serde_json::from_value(pedido).unwrap();
    assert!(pedido.verificar());
    assert_eq!(
        pedido.chave_publica,
        seele_conta::chave_publica(&identidade)
    );
    // E o cofre abre pela fronteira, depois do `derivar` da mesma senha.
    chamar(json!({ "acao": "derivar", "senha": "senha boa", "sal": b64(&[9u8; 16]) }));
    let aberto = chamar(json!({
        "acao": "abrir",
        "cofre": pedido.cofre.to_string(),
        "chave_publica": pedido.chave_publica.to_string(),
    }));
    assert_eq!(aberto["identidade"], json!(b64(&identidade)), "{aberto}");
}

// ------------------------------------------------- criar pelo navegador
//
// Desde 03/12/2026 (acréscimo à decisão F) a conta também se cria fora do
// app, pela página de criar do get.seele.sh, com este mesmo `.wasm`: uma
// identidade nova (`gerar`), as 24 palavras conferidas (`conferir`) e o
// `POST /v1/contas` (`criar`). O que sai daqui tem de ser o que o app manda
// para a mesma identidade, senha, sal, nonce e desafio, byte a byte.

/// O acaso de uma vez, devolvido na ordem: o mesmo que a página manda.
struct Replay(Vec<u8>, usize);

impl Aleatorio for Replay {
    fn preencher(&mut self, destino: &mut [u8]) {
        for byte in destino {
            *byte = self.0[self.1];
            self.1 += 1;
        }
    }
}

/// O vetor de criar: a identidade, a senha, o desafio e o acaso (16 bytes de
/// sal e 12 de nonce) fixos. O mesmo vetor está em
/// `crates/seele-conta/tests/api.rs` (o lado do app) e dentro do `.wasm` em
/// `xtask/web/conta.mjs`.
const VETOR_CRIAR_IDENTIDADE: [u8; 32] = [0x42; 32];
const VETOR_CRIAR_SENHA: &str = "Açaí na praça";
const VETOR_CRIAR_EMAIL: &str = "ana@exemplo.com";
const VETOR_CRIAR_DESAFIO: [u8; 32] = [0x07; 32];

fn vetor_criar_acaso() -> Vec<u8> {
    (0u8..28)
        .map(|i| i.wrapping_mul(37).wrapping_add(11))
        .collect()
}

/// O pedido como o app o monta (`seele_core::conta::Conta::criar`): o sal
/// sai do acaso, a senha deriva, o cofre sela com o nonce que segue, e a
/// identidade assina.
fn como_o_app(
    identidade: &[u8; 32],
    email: &str,
    senha_: &str,
    desafio: [u8; 32],
    acaso: Vec<u8>,
) -> PedidoCriarConta {
    let mut acaso = Replay(acaso, 0);
    let sal = senha::novo_sal(&mut acaso);
    let chaves = senha::derivar(senha_, &sal).unwrap();
    let selado = cofre::selar(&chaves.cofre, identidade, &mut acaso);
    PedidoCriarConta::assinar(
        identidade,
        email.to_owned(),
        sal.into(),
        chaves.auth.into(),
        selado.try_into().unwrap(),
        desafio.into(),
    )
}

/// Os campos do pedido do vetor, como o serviço os recebe. Calculados uma vez
/// pelo lado do app e fixados: se o app ou a página mudar um byte, a conta
/// criada num deixa de abrir no outro.
const VETOR_CRIAR_PEDIDO: [(&str, &str); 6] = [
    (
        "chave_publica",
        "IVL40Zt5HSRFMkLhXy6rbLfP-ntqXtMAl5YOBpiB2xI",
    ),
    ("sal", "CzBVep_E6Q4zWH2ix-wRNg"),
    (
        "hash_auth_cliente",
        "0RGRa6ano4BwehhALDhPJs6YMGdyNQigyzAcorGRWe4",
    ),
    (
        "cofre",
        "AVuApcrvFDleg6jN8hLFvlulNE8uUBzkcU5J650qaTaw6Ag831LC6m7JZR1GHZIQPwDufU6BsM5ujAZdzg",
    ),
    ("desafio", "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"),
    (
        "assinatura",
        "gdHbpUE_xiPooWxMkQHHy8QXQ6Fs0qwG1SuVhDdMxtS1p2q52_Mrv_fWF70CayhWoubCeWtYdG6QdcApfq-_Cw",
    ),
];

#[test]
fn criar_da_o_pedido_do_app_byte_a_byte() {
    let saida = chamar(json!({
        "acao": "criar",
        "identidade": b64(&VETOR_CRIAR_IDENTIDADE),
        "email": VETOR_CRIAR_EMAIL,
        "senha": VETOR_CRIAR_SENHA,
        "desafio": b64(&VETOR_CRIAR_DESAFIO),
        "acaso": b64(&vetor_criar_acaso()),
    }));
    assert!(saida.get("erro").is_none(), "{saida}");
    let do_app = como_o_app(
        &VETOR_CRIAR_IDENTIDADE,
        VETOR_CRIAR_EMAIL,
        VETOR_CRIAR_SENHA,
        VETOR_CRIAR_DESAFIO,
        vetor_criar_acaso(),
    );
    assert_eq!(saida["pedido"], serde_json::to_value(&do_app).unwrap());
    for (campo, valor) in VETOR_CRIAR_PEDIDO {
        assert_eq!(
            saida["pedido"][campo],
            json!(valor),
            "o vetor fixo mudou em {campo}"
        );
    }
    assert_eq!(saida["pedido"]["email"], json!(VETOR_CRIAR_EMAIL));
    assert!(do_app.verificar());
    // A chave para o WebCrypto: o PKCS#8 da identidade, e a pública da conta.
    assert_eq!(
        saida["publica"],
        json!(seele_conta::chave_publica(&VETOR_CRIAR_IDENTIDADE)
            .bytes()
            .to_vec())
    );
    let pkcs8: String = serde_json::from_value(saida["pkcs8"].clone()).unwrap();
    assert!(pkcs8.starts_with("MC4CAQAwBQYDK2VwBCIEI"), "{pkcs8}");
}

#[test]
fn a_conta_criada_aqui_abre_pela_senha_e_e_a_mesma_pessoa() {
    let identidade = [0x5au8; 32];
    let criou = chamar(json!({
        "acao": "criar",
        "identidade": b64(&identidade),
        "email": "  bia@exemplo.com ",
        "senha": "senha da bia",
        "desafio": b64(&[1u8; 32]),
        "acaso": acaso(28),
    }));
    let pedido: PedidoCriarConta = serde_json::from_value(criou["pedido"].clone()).unwrap();
    // O e-mail vai aparado, como o app manda.
    assert_eq!(pedido.email, "bia@exemplo.com");
    assert!(pedido.verificar());
    let derivou = chamar(
        json!({ "acao": "derivar", "senha": "senha da bia", "sal": pedido.sal.to_string() }),
    );
    assert_eq!(derivou["auth"], json!(pedido.hash_auth_cliente.to_string()));
    let aberto = chamar(json!({
        "acao": "abrir",
        "cofre": pedido.cofre.to_string(),
        "chave_publica": pedido.chave_publica.to_string(),
    }));
    assert_eq!(aberto["identidade"], json!(b64(&identidade)), "{aberto}");
    assert_eq!(aberto["pkcs8"], criou["pkcs8"]);
}

#[test]
fn criar_recusa_acaso_curto_senha_vazia_e_desafio_torto() {
    let base = json!({
        "acao": "criar",
        "identidade": b64(&[3u8; 32]),
        "email": "a@b.c",
        "senha": "x",
        "desafio": b64(&[1u8; 32]),
        "acaso": acaso(27),
    });
    let curto = chamar(base.clone());
    assert_eq!(curto["erro"], "acaso-curto");
    assert_eq!(curto["precisa"], 28);
    let mut vazia = base.clone();
    vazia["acaso"] = json!(acaso(28));
    vazia["senha"] = json!("");
    assert_eq!(chamar(vazia)["erro"], "senha-vazia");
    let mut torto = base;
    torto["acaso"] = json!(acaso(28));
    torto["desafio"] = json!(b64(&[1u8; 31]));
    assert_eq!(chamar(torto)["erro"], "formato");
}

#[test]
fn gerar_da_uma_identidade_as_24_palavras_dela_e_tres_posicoes() {
    let mut bytes = vec![0u8; 96];
    Contador(7).preencher(&mut bytes);
    let saida = chamar(json!({ "acao": "gerar", "acaso": b64(&bytes) }));
    assert!(saida.get("erro").is_none(), "{saida}");
    let identidade: [u8; 32] = bytes[..32].try_into().unwrap();
    assert_eq!(saida["identidade"], json!(b64(&identidade)));
    let frase = seele_conta::frase::Frase::da_chave(&identidade);
    assert_eq!(saida["blocos"], json!(frase.blocos()));
    let palavras: Vec<String> = saida["blocos"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|bloco| {
            bloco
                .as_array()
                .unwrap()
                .iter()
                .map(|par| par[1].as_str().unwrap().to_owned())
        })
        .collect();
    assert_eq!(palavras.len(), 24);
    // As palavras voltam à mesma chave: são a identidade escrita de outro jeito.
    assert_eq!(
        seele_conta::frase::ler(&palavras.join(" ")).unwrap(),
        identidade
    );
    let posicoes: Vec<usize> = serde_json::from_value(saida["posicoes"].clone()).unwrap();
    assert_eq!(posicoes.len(), 3);
    assert!(
        posicoes.windows(2).all(|p| p[0] < p[1]) && posicoes.iter().all(|p| (1..=24).contains(p))
    );
    // O app pede quatro: `quantas` muda o número.
    let quatro = chamar(json!({ "acao": "gerar", "acaso": b64(&bytes), "quantas": 4 }));
    assert_eq!(quatro["posicoes"].as_array().unwrap().len(), 4);
    assert_eq!(
        chamar(json!({ "acao": "gerar", "acaso": b64(&bytes), "quantas": 0 }))["erro"],
        "formato"
    );
    let curto = chamar(json!({ "acao": "gerar", "acaso": b64(&bytes[..31]) }));
    assert_eq!(curto["erro"], "acaso-curto");
}

#[test]
fn conferir_aceita_as_palavras_certas_sem_acento_e_recusa_as_outras() {
    let identidade = [0x21u8; 32];
    let palavras = seele_conta::frase::Frase::da_chave(&identidade).palavras();
    let certas = json!([
        [2, palavras[1].to_uppercase()],
        [9, palavras[8]],
        [24, palavras[23]]
    ]);
    let confere =
        chamar(json!({ "acao": "conferir", "identidade": b64(&identidade), "respostas": certas }));
    assert_eq!(confere, json!({ "confere": true }));
    let errada = json!([[2, palavras[1]], [9, palavras[9]]]);
    let nao =
        chamar(json!({ "acao": "conferir", "identidade": b64(&identidade), "respostas": errada }));
    assert_eq!(nao, json!({ "confere": false }));
    let nada =
        chamar(json!({ "acao": "conferir", "identidade": b64(&identidade), "respostas": [] }));
    assert_eq!(nada, json!({ "confere": false }));
}

/// As palavras de `gerar`, como a página as recebe nos blocos.
fn palavras_de(gerou: &Value) -> Vec<String> {
    gerou["blocos"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|bloco| bloco.as_array().unwrap().clone())
        .map(|par| par[1].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn ler_frase_da_a_mesma_identidade_que_gerar_deu() {
    let mut bytes = vec![0u8; 96];
    Contador(11).preencher(&mut bytes);
    let gerou = chamar(json!({ "acao": "gerar", "acaso": b64(&bytes) }));
    let palavras = palavras_de(&gerou);
    let lida = chamar(json!({ "acao": "ler_frase", "frase": palavras.join(" ") }));
    let identidade: [u8; 32] = bytes[..32].try_into().unwrap();
    assert_eq!(
        lida,
        json!({
            "identidade": gerou["identidade"],
            // Aqui em base64url, a forma de `chave_publica` na API (no `abrir`
            // e no `criar`, a `publica` é a lista de bytes do WebCrypto).
            "publica": seele_conta::chave_publica(&identidade).to_string(),
        })
    );
}

#[test]
fn ler_frase_aceita_o_texto_como_a_pessoa_cola() {
    let identidade = [0x4du8; 32];
    let palavras = seele_conta::frase::Frase::da_chave(&identidade).palavras();
    // Copiado dos blocos numerados, com quebras de linha, maiúsculas, espaços
    // a mais e um acento que a lista não tem.
    let mut texto = String::from("  \n");
    for (i, palavra) in palavras.iter().enumerate() {
        let palavra = if i % 2 == 0 {
            palavra.to_uppercase()
        } else {
            (*palavra).to_owned()
        };
        texto.push_str(&format!(
            "{}. {palavra}{}",
            i + 1,
            if i % 4 == 3 { "\n\n" } else { "   " }
        ));
    }
    let texto = texto.replacen('a', "á", 1);
    let lida = chamar(json!({ "acao": "ler_frase", "frase": texto }));
    assert_eq!(lida["identidade"], json!(b64(&identidade)), "{lida}");
}

#[test]
fn ler_frase_aponta_a_palavra_errada_com_a_posicao_e_a_sugestao() {
    let palavras = seele_conta::frase::Frase::da_chave(&[3u8; 32]).palavras();
    let mut erradas: Vec<String> = palavras.iter().map(|p| (*p).to_owned()).collect();
    erradas[0] = "Abacatte".to_owned();
    erradas[5] = "xyzwq".to_owned();
    let lida = chamar(json!({ "acao": "ler_frase", "frase": erradas.join(" ") }));
    assert_eq!(
        lida,
        json!({
            "erro": "frase-palavras",
            "erradas": [
                { "posicao": 1, "palavra": "abacatte", "sugestao": "abacate" },
                { "posicao": 6, "palavra": "xyzwq", "sugestao": null },
            ],
        })
    );
}

#[test]
fn ler_frase_conta_as_palavras_e_confere_a_checagem() {
    let palavras = seele_conta::frase::Frase::da_chave(&[5u8; 32]).palavras();
    let curta = chamar(json!({ "acao": "ler_frase", "frase": palavras[..23].join(" ") }));
    assert_eq!(curta, json!({ "erro": "frase-quantidade", "achadas": 23 }));
    let vazia = chamar(json!({ "acao": "ler_frase", "frase": " \n " }));
    assert_eq!(vazia, json!({ "erro": "frase-quantidade", "achadas": 0 }));
    // A troca de `ler_confere_a_checagem` em `seele-conta`: fixa e conferida.
    let mut trocada = palavras.to_vec();
    trocada[0] = if trocada[0] == "zumbido" {
        "abacate"
    } else {
        "zumbido"
    };
    let lida = chamar(json!({ "acao": "ler_frase", "frase": trocada.join(" ") }));
    assert_eq!(lida, json!({ "erro": "frase-checagem" }));
    let sem_frase = chamar(json!({ "acao": "ler_frase" }));
    assert_eq!(sem_frase, json!({ "erro": "formato" }));
}

// ------------------------------------------------- o perfil inteiro (2.0.2)

type Grande = seele_conta::api::BinarioAte<{ seele_conta::imagens::TETO_DA_IMAGEM_CIFRADA }>;

fn b64_grande(bytes: &[u8]) -> String {
    Grande::try_from(bytes.to_vec()).unwrap().to_string()
}

fn de_b64_grande(texto: &Value) -> Vec<u8> {
    serde_json::from_value::<Grande>(texto.clone())
        .unwrap()
        .em_bytes()
}

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

/// **A página e o app selam do mesmo jeito**: a imagem que a página sela, o
/// app abre (pelo `seele-conta`), e a que o app sela, a página abre.
#[test]
fn a_imagem_selada_na_pagina_abre_no_app_e_a_do_app_abre_na_pagina() {
    use seele_conta::imagens::{self, ChaveDasImagens};
    let identidade = [7u8; 32];
    let selou = chamar(json!({
        "acao": "imagem_selar", "identidade": b64(&identidade),
        "bytes": b64_grande(PNG), "tipo": "image/png", "acaso": acaso(12),
    }));
    assert!(selou.get("erro").is_none(), "{selou}");
    assert_eq!(selou["sha256"], imagens::sha256_hex(PNG));
    let chave = ChaveDasImagens::da_identidade(&identidade);
    let no_app = imagens::abrir(&chave, &de_b64_grande(&selou["cifrado"])).unwrap();
    assert_eq!(
        (no_app.bytes.as_slice(), no_app.tipo.as_str()),
        (PNG, "image/png")
    );

    let do_app = imagens::selar(&chave, "image/png", PNG, &mut Contador(3)).unwrap();
    let abriu = chamar(json!({
        "acao": "imagem_abrir", "identidade": b64(&identidade),
        "cifrado": b64_grande(&do_app.cifrado),
    }));
    assert!(abriu.get("erro").is_none(), "{abriu}");
    assert_eq!(de_b64_grande(&abriu["bytes"]), PNG);
    assert_eq!(abriu["tipo"], "image/png");
    assert_eq!(abriu["sha256"], do_app.sha256);

    let outra = chamar(json!({
        "acao": "imagem_abrir", "identidade": b64(&[8u8; 32]),
        "cifrado": b64_grande(&do_app.cifrado),
    }));
    assert_eq!(outra["erro"], "nao-abre");
}

/// **A página não sela o que o servidor recusaria**: o tipo tem de ser o dos
/// bytes, HEIC não, nada vazio, e o acaso do nonce tem de vir inteiro.
#[test]
fn imagem_selar_recusa_tipo_trocado_heic_vazia_e_acaso_curto() {
    let selar = |bytes: &[u8], tipo: &str, n: usize| {
        chamar(json!({
            "acao": "imagem_selar", "identidade": b64(&[7u8; 32]),
            "bytes": b64_grande(bytes), "tipo": tipo, "acaso": acaso(n),
        }))
    };
    assert_eq!(selar(PNG, "image/jpeg", 12)["erro"], "imagem-tipo");
    let heic = b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00mif1heic";
    assert_eq!(selar(heic, "image/heic", 12)["erro"], "imagem-tipo");
    assert_eq!(selar(&[], "image/png", 12)["erro"], "imagem-vazia");
    let curto = selar(PNG, "image/png", 4);
    assert_eq!(curto["erro"], "acaso-curto", "{curto}");
    assert_eq!(curto["precisa"], 12);
}

fn foto(sha256: &str) -> Value {
    json!({ "id": b64(&[1u8; 32]), "tipo": "image/png", "bytes": 12, "sha256": sha256 })
}

fn perfil_da_pagina(nome: &str) -> Value {
    json!({
        "revisao": 0, "nome_exibido": nome, "pronomes": "ela/dela", "status": "no ar",
        "bio": "um\ndois", "cor": "#B48CFF", "efeito": "Brilho",
        "foto": foto(&"AB".repeat(32)), "capa": null,
    })
}

/// **`perfil_validar` é a regra do servidor**: apara, põe a cor e o sha256 em
/// minúsculas, e o primeiro campo que não passa volta com o motivo.
#[test]
fn perfil_validar_normaliza_e_diz_o_campo_e_o_motivo() {
    let ok = chamar(json!({ "acao": "perfil_validar", "perfil": perfil_da_pagina("  Ana  ") }));
    assert!(ok.get("erro").is_none(), "{ok}");
    assert_eq!(ok["perfil"]["nome_exibido"], "Ana");
    assert_eq!(ok["perfil"]["cor"], "#b48cff");
    assert_eq!(ok["perfil"]["foto"]["sha256"], "ab".repeat(32));

    let casos = [
        (
            "nome_exibido",
            json!("n".repeat(41)),
            "nome_exibido",
            "longo",
        ),
        ("bio", json!("um\u{202e}dois"), "bio", "controle"),
        ("status", json!("a\nb"), "status", "controle"),
        ("cor", json!("roxo"), "cor", "formato"),
        ("efeito", json!("Fogo"), "efeito", "formato"),
        ("foto", foto("curto"), "foto", "formato"),
        (
            "capa",
            json!({ "id": "x", "tipo": "image/png", "bytes": 1, "sha256": "ab".repeat(32) }),
            "capa",
            "formato",
        ),
        (
            "foto",
            json!({ "id": b64(&[1u8; 32]), "tipo": "image/heic", "bytes": 1, "sha256": "ab".repeat(32) }),
            "foto",
            "formato",
        ),
    ];
    for (chave, valor, campo, motivo) in casos {
        let mut perfil = perfil_da_pagina("Ana");
        perfil[chave] = valor;
        let saida = chamar(json!({ "acao": "perfil_validar", "perfil": perfil }));
        assert_eq!(
            (
                saida["erro"].as_str(),
                saida["campo"].as_str(),
                saida["motivo"].as_str()
            ),
            (Some("perfil-invalido"), Some(campo), Some(motivo)),
            "{chave}: {saida}"
        );
    }
}

/// **O `listas_mudar` aceita o perfil inteiro**: validado, com a revisão
/// contada sobre a da lista, e mostrado no `perfil` da resposta. O mesmo
/// conteúdo não muda nada; o recusado não entra.
#[test]
fn listas_mudar_aceita_o_perfil_completo_e_conta_a_revisao() {
    let identidade = b64(&[7u8; 32]);
    let mudar = |lista: &Value, perfil: Value| {
        let mut conteudo = perfil;
        conteudo["tipo"] = json!("perfil_completo");
        chamar(json!({
            "acao": "listas_mudar", "identidade": identidade, "lista": lista,
            "conteudo": conteudo, "agora_ms": 10, "aparelho": "navegador",
        }))
    };
    let primeira = mudar(&Value::Null, perfil_da_pagina(" Ana "));
    assert!(primeira.get("erro").is_none(), "{primeira}");
    assert_eq!(primeira["perfil"]["revisao"], 1);
    assert_eq!(primeira["perfil"]["nome_exibido"], "Ana");
    let segunda = mudar(&primeira["lista"], perfil_da_pagina("Ana Maria"));
    assert_eq!(segunda["perfil"]["revisao"], 2);
    assert_eq!(segunda["id"], primeira["id"], "um item só por conta");
    let igual = mudar(&segunda["lista"], perfil_da_pagina("Ana Maria"));
    assert_eq!(
        igual["perfil"]["revisao"], 2,
        "o mesmo conteúdo mudou a revisão"
    );
    let mut ruim = perfil_da_pagina("Ana");
    ruim["efeito"] = json!("Fogo");
    assert_eq!(mudar(&segunda["lista"], ruim)["erro"], "perfil-invalido");

    // Vai cifrado como o app o lê.
    let envio = chamar(json!({
        "acao": "listas_enviar", "identidade": identidade, "lista": segunda["lista"],
        "acaso": acaso(12),
    }));
    let item = &envio["pedido"]["itens"][0];
    let chave = ChaveDasListas::da_identidade(&[7u8; 32]);
    let cifrado: seele_conta::api::Cifrado =
        serde_json::from_value(item["cifrado"].clone()).unwrap();
    let aberto = listas::decifrar(&chave, item["id"].as_str().unwrap(), cifrado.bytes()).unwrap();
    let Some(Conteudo::PerfilCompleto(perfil)) = aberto.conteudo else {
        panic!("não é o perfil inteiro: {aberto:?}");
    };
    assert_eq!(
        (perfil.nome_exibido.as_str(), perfil.revisao),
        ("Ana Maria", 2)
    );
}

/// **A Prisma (2.0.3) entra pela página** como entra pelo app: o
/// `perfil_validar` e o `listas_mudar` a aceitam (o servidor guarda e repassa,
/// sem conferir o selo; quem vê é que só a desenha com o selo da turma), ela
/// vai cifrada com o nome do enum do proto e volta pelo `listas_juntar`. Até a
/// 2.0.3 a página recusava (`efeito`, `formato`) e não tinha como gravá-la.
#[test]
fn a_prisma_da_turma_entra_pela_pagina_e_volta_cifrada() {
    let mut prisma = perfil_da_pagina("Ana");
    prisma["efeito"] = json!("Prisma");
    let validado = chamar(json!({ "acao": "perfil_validar", "perfil": prisma }));
    assert!(validado.get("erro").is_none(), "{validado}");
    assert_eq!(validado["perfil"]["efeito"], "Prisma");

    let identidade = [7u8; 32];
    let mut conteudo = prisma;
    conteudo["tipo"] = json!("perfil_completo");
    let mudada = chamar(json!({
        "acao": "listas_mudar", "identidade": b64(&identidade), "lista": null,
        "conteudo": conteudo, "agora_ms": 10, "aparelho": "navegador",
    }));
    assert!(mudada.get("erro").is_none(), "{mudada}");
    let envio = chamar(json!({
        "acao": "listas_enviar", "identidade": b64(&identidade), "lista": mudada["lista"],
        "acaso": acaso(12),
    }));
    let item = &envio["pedido"]["itens"][0];
    let cifrado: seele_conta::api::Cifrado =
        serde_json::from_value(item["cifrado"].clone()).unwrap();
    let chave = ChaveDasListas::da_identidade(&identidade);
    let aberto = listas::decifrar(&chave, item["id"].as_str().unwrap(), cifrado.bytes()).unwrap();
    let Some(Conteudo::PerfilCompleto(perfil)) = aberto.conteudo else {
        panic!("não é o perfil inteiro: {aberto:?}");
    };
    // O app lê o efeito pelo enum do proto (`aplicar_perfil_completo`).
    assert_eq!(
        serde_json::from_value::<seele_proto::perfil::Efeito>(json!(perfil.efeito)).unwrap(),
        seele_proto::perfil::Efeito::Prisma
    );
    let juntada = chamar(json!({
        "acao": "listas_juntar", "identidade": b64(&identidade), "lista": null,
        "resposta": { "itens": [{ "id": item["id"], "versao": 1, "apagado": false, "cifrado": item["cifrado"] }], "versao": 1 },
    }));
    assert_eq!(juntada["perfil"]["efeito"], "Prisma", "{juntada}");
}

/// **Quem só tem o app 2.0.1 tem só o nome**: a página o mostra como perfil,
/// sem imagens; e sem perfil nenhum, `null`.
#[test]
fn o_perfil_da_vista_cai_para_o_nome_do_antigo() {
    let identidade = [7u8; 32];
    let antigo = Conteudo::Perfil(seele_conta::listas::Perfil {
        nome: Some("Ana".to_owned()),
        avatar: None,
        banner: None,
    });
    let saida = chamar(json!({
        "acao": "listas_juntar", "identidade": b64(&identidade), "lista": null,
        "resposta": RespostaListas { itens: vec![item_remoto(&identidade, antigo, 1)], versao: 1 },
    }));
    assert_eq!(saida["perfil"]["nome_exibido"], "Ana");
    assert_eq!(saida["perfil"]["revisao"], 0);
    assert_eq!(saida["perfil"]["foto"], Value::Null);
    let vazia = chamar(json!({
        "acao": "listas_juntar", "identidade": b64(&identidade), "lista": null,
        "resposta": RespostaListas { itens: vec![], versao: 0 },
    }));
    assert_eq!(vazia["perfil"], Value::Null);
}
