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
    ChavePublica, Cofre, ItemDaLista, RespostaGravarListas, RespostaListas, VersaoDoItem,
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
        chamar(json!({ "acao": "criar" }))["erro"],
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
