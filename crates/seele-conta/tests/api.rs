//! Os tipos do contrato da API do serviço de contas (C1 implementa, C2 tipa) e
//! a assinatura das três ações que a chave autoriza.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::api::{
    self, Acao, Assinatura, ChavePublica, Cifrado, Cofre, Desafio, ErroDaApi, ItemDaLista,
    PedidoApagarConta, PedidoCriarConta, PedidoEntrar, PedidoGravarListas, PedidoTrocarSenha,
    RespostaAparelhos, RespostaEntrar, RespostaGravarListas, RespostaListas, Sal,
};
use serde_json::json;
use sha2::{Digest, Sha256};

const IDENTIDADE: [u8; 32] = [0x42; 32];

fn b64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[test]
fn binarios_vao_em_base64url_sem_padding_e_com_tamanho_exato() {
    let sal = Sal::from([0xfbu8; 16]);
    let texto = serde_json::to_string(&sal).unwrap();
    assert_eq!(texto, format!("\"{}\"", b64(&[0xfb; 16])));
    assert!(!texto.contains('=') && !texto.contains('+') && !texto.contains('/'));
    let volta: Sal = serde_json::from_str(&texto).unwrap();
    assert_eq!(volta, sal);

    // Tamanho errado, padding, alfabeto padrão: recusados.
    assert!(serde_json::from_str::<Sal>(&format!("\"{}\"", b64(&[1; 15]))).is_err());
    assert!(serde_json::from_str::<Sal>(&format!("\"{}\"", b64(&[1; 17]))).is_err());
    assert!(serde_json::from_str::<Sal>(&format!("\"{}==\"", b64(&[1; 16]))).is_err());
    assert!(serde_json::from_str::<ChavePublica>(
        "\"++++++++++++++++++++++++++++++++++++++++++8\""
    )
    .is_err());
    assert!(serde_json::from_str::<Assinatura>(&format!("\"{}\"", b64(&[1; 64]))).is_ok());
    assert!(serde_json::from_str::<Desafio>(&format!("\"{}\"", b64(&[1; 31]))).is_err());
}

#[test]
fn cofre_e_item_cifrado_tem_teto() {
    assert!(serde_json::from_str::<Cofre>(&format!("\"{}\"", b64(&vec![0; 4096]))).is_ok());
    assert!(serde_json::from_str::<Cofre>(&format!("\"{}\"", b64(&vec![0; 4097]))).is_err());
    assert!(Cofre::try_from(vec![0u8; 4097]).is_err());
    assert!(serde_json::from_str::<Cifrado>(&format!("\"{}\"", b64(&vec![0; 64 * 1024]))).is_ok());
    assert!(
        serde_json::from_str::<Cifrado>(&format!("\"{}\"", b64(&vec![0; 64 * 1024 + 1]))).is_err()
    );
}

/// A mensagem assinada, montada aqui à mão a partir do texto do contrato, sem
/// passar pelo código do crate.
fn mensagem_do_contrato(acao: &str, desafio: &str, campos: &[&str]) -> Vec<u8> {
    let mut corpo = String::new();
    for campo in campos {
        corpo.push_str(campo);
        corpo.push('\n');
    }
    let resumo: String = Sha256::digest(corpo.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("SEELE-CONTA-v1\n{acao}\n{desafio}\n{resumo}").into_bytes()
}

fn verificar_a_mao(publica: &ChavePublica, mensagem: &[u8], assinatura: &Assinatura) -> bool {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let chave = VerifyingKey::from_bytes(publica.bytes()).unwrap();
    chave
        .verify(mensagem, &Signature::from_bytes(assinatura.bytes()))
        .is_ok()
}

#[test]
fn criar_conta_assina_os_campos_na_ordem_do_contrato() {
    let desafio = Desafio::from([7u8; 32]);
    let pedido = PedidoCriarConta::assinar(
        &IDENTIDADE,
        "Pessoa@Exemplo.com".to_owned(),
        Sal::from([1u8; 16]),
        [2u8; 32].into(),
        Cofre::try_from(vec![3u8; 61]).unwrap(),
        desafio.clone(),
    );
    assert_eq!(
        pedido.chave_publica,
        seele_conta::chave_publica(&IDENTIDADE)
    );
    let valor = serde_json::to_value(&pedido).unwrap();
    let campo = |nome: &str| valor[nome].as_str().unwrap().to_owned();
    let mensagem = mensagem_do_contrato(
        "criar-conta",
        &campo("desafio"),
        &[
            &campo("chave_publica"),
            "Pessoa@Exemplo.com",
            &campo("sal"),
            &campo("hash_auth_cliente"),
            &campo("cofre"),
        ],
    );
    assert_eq!(pedido.mensagem(), mensagem);
    assert!(verificar_a_mao(
        &pedido.chave_publica,
        &mensagem,
        &pedido.assinatura
    ));
    assert!(pedido.verificar());
    // Os nomes de campo do contrato, nem um a mais.
    let mut chaves: Vec<&str> = valor
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    chaves.sort_unstable();
    assert_eq!(
        chaves,
        [
            "assinatura",
            "chave_publica",
            "cofre",
            "desafio",
            "email",
            "hash_auth_cliente",
            "sal"
        ]
    );
}

#[test]
fn trocar_senha_e_apagar_conta_assinam_os_seus_campos() {
    let desafio = Desafio::from([9u8; 32]);
    let troca = PedidoTrocarSenha::assinar(
        &IDENTIDADE,
        Sal::from([4u8; 16]),
        [5u8; 32].into(),
        Cofre::try_from(vec![6u8; 61]).unwrap(),
        desafio.clone(),
    );
    let valor = serde_json::to_value(&troca).unwrap();
    let campo = |nome: &str| valor[nome].as_str().unwrap().to_owned();
    let mensagem = mensagem_do_contrato(
        "trocar-senha",
        &campo("desafio"),
        &[
            &campo("chave_publica"),
            &campo("novo_sal"),
            &campo("novo_auth"),
            &campo("novo_cofre"),
        ],
    );
    assert!(verificar_a_mao(
        &troca.chave_publica,
        &mensagem,
        &troca.assinatura
    ));
    assert!(troca.verificar());

    let apagar = PedidoApagarConta::assinar(&IDENTIDADE, desafio);
    let valor = serde_json::to_value(&apagar).unwrap();
    let campo = |nome: &str| valor[nome].as_str().unwrap().to_owned();
    let mensagem = mensagem_do_contrato(
        "apagar-conta",
        &campo("desafio"),
        &[&campo("chave_publica")],
    );
    assert!(verificar_a_mao(
        &apagar.chave_publica,
        &mensagem,
        &apagar.assinatura
    ));
    assert!(apagar.verificar());
}

#[test]
fn a_assinatura_nao_vale_em_outra_acao_nem_com_campo_mexido() {
    let desafio = Desafio::from([1u8; 32]);
    let mut pedido = PedidoCriarConta::assinar(
        &IDENTIDADE,
        "a@b.c".to_owned(),
        Sal::from([1u8; 16]),
        [2u8; 32].into(),
        Cofre::try_from(vec![3u8; 10]).unwrap(),
        desafio.clone(),
    );
    pedido.email = "outra@b.c".to_owned();
    assert!(!pedido.verificar());

    // A assinatura de «apagar-conta» sobre o mesmo desafio não serve para
    // trocar a senha, e nenhuma delas é uma assinatura de 32 bytes crus (a
    // regra dos 32 bytes do ADR 0061, decisão J).
    let apagar = PedidoApagarConta::assinar(&IDENTIDADE, desafio.clone());
    let mensagem = api::mensagem_assinada(
        Acao::TrocarSenha,
        &desafio,
        &[&apagar.chave_publica.to_string()],
    );
    assert!(!verificar_a_mao(
        &apagar.chave_publica,
        &mensagem,
        &apagar.assinatura
    ));
    assert!(apagar.mensagem().len() > 32);
}

#[test]
fn as_respostas_do_servico_se_leem() {
    let publica = seele_conta::chave_publica(&IDENTIDADE);
    let entrar: RespostaEntrar = serde_json::from_value(json!({
        "sessao": "abc.def",
        "chave_publica": publica.to_string(),
        "cofre": b64(&[1, 2, 3]),
    }))
    .unwrap();
    assert_eq!(entrar.chave_publica, publica);
    assert_eq!(entrar.cofre.bytes(), &[1, 2, 3]);

    let listas: RespostaListas = serde_json::from_value(json!({
        "itens": [{"id": "x", "versao": 3, "apagado": true, "cifrado": b64(&[9])}],
        "versao": 7,
    }))
    .unwrap();
    assert_eq!(listas.versao, 7);
    assert_eq!(
        listas.itens,
        vec![ItemDaLista {
            id: "x".to_owned(),
            versao: 3,
            apagado: true,
            cifrado: Cifrado::try_from(vec![9]).unwrap(),
        }]
    );

    let gravou: RespostaGravarListas =
        serde_json::from_value(json!({"versao": 8, "itens": [{"id": "x", "versao": 8}]})).unwrap();
    assert_eq!(gravou.itens[0].versao, 8);

    let aparelhos: RespostaAparelhos = serde_json::from_value(json!({
        "aparelhos": [{"id": "d1", "nome": "PC da sala", "criado_em": 1_700_000_000u64, "visto_em": 1_700_000_100u64}],
    }))
    .unwrap();
    assert_eq!(aparelhos.aparelhos[0].nome, "PC da sala");

    let erro: ErroDaApi = serde_json::from_value(json!({"erro": "email_nao_confirmado"})).unwrap();
    assert_eq!(erro.erro, "email_nao_confirmado");
    assert!(erro.e(api::erros::EMAIL_NAO_CONFIRMADO));
}

#[test]
fn os_pedidos_tem_os_campos_do_contrato() {
    let entrar = PedidoEntrar {
        email: "a@b.c".to_owned(),
        auth: [1u8; 32].into(),
        aparelho: "notebook".to_owned(),
    };
    let valor = serde_json::to_value(&entrar).unwrap();
    assert_eq!(valor["auth"], json!(b64(&[1; 32])));
    assert_eq!(valor["aparelho"], json!("notebook"));

    let gravar = PedidoGravarListas { itens: vec![] };
    assert_eq!(serde_json::to_value(&gravar).unwrap(), json!({"itens": []}));

    let troca = PedidoTrocarSenha::assinar(
        &IDENTIDADE,
        Sal::from([4u8; 16]),
        [5u8; 32].into(),
        Cofre::try_from(vec![6u8; 4]).unwrap(),
        Desafio::from([0u8; 32]),
    );
    let mut chaves: Vec<String> = serde_json::to_value(&troca)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    chaves.sort_unstable();
    assert_eq!(
        chaves,
        [
            "assinatura",
            "chave_publica",
            "desafio",
            "novo_auth",
            "novo_cofre",
            "novo_sal"
        ]
    );

    assert_eq!(
        api::cabecalho_da_sessao("tok"),
        ("Authorization", "Bearer tok".to_owned())
    );
}

/// **O vetor de criar a conta, do lado do app.** A sequência é a do
/// `seele_core::conta::Conta::criar`: o sal sai do acaso, a senha deriva com
/// os parâmetros de produção, o cofre sela com o nonce que segue no mesmo
/// acaso, e a identidade assina. A página de criar do get.seele.sh faz o mesmo
/// pelo `seele_web_conta.wasm` (`crates/seele-web/tests/conta.rs`, e dentro do
/// `.wasm` em `xtask/web/conta.mjs`), e os três fixam estes mesmos bytes: se
/// um lado mudar, a conta criada num deixa de abrir no outro.
#[test]
fn criar_conta_repete_o_vetor_fixo_que_a_pagina_tambem_repete() {
    struct Replay(Vec<u8>, usize);
    impl seele_conta::Aleatorio for Replay {
        fn preencher(&mut self, destino: &mut [u8]) {
            for byte in destino {
                *byte = self.0[self.1];
                self.1 += 1;
            }
        }
    }
    let acaso: Vec<u8> = (0u8..28)
        .map(|i| i.wrapping_mul(37).wrapping_add(11))
        .collect();
    let mut acaso = Replay(acaso, 0);
    let sal = seele_conta::senha::novo_sal(&mut acaso);
    let chaves = seele_conta::senha::derivar("Açaí na praça", &sal).unwrap();
    let selado = seele_conta::cofre::selar(&chaves.cofre, &IDENTIDADE, &mut acaso);
    let pedido = PedidoCriarConta::assinar(
        &IDENTIDADE,
        "ana@exemplo.com".to_owned(),
        sal.into(),
        chaves.auth.into(),
        selado.try_into().unwrap(),
        Desafio::from([0x07; 32]),
    );
    assert!(pedido.verificar());
    let json = serde_json::to_value(&pedido).unwrap();
    for (campo, valor) in [
        ("chave_publica", "IVL40Zt5HSRFMkLhXy6rbLfP-ntqXtMAl5YOBpiB2xI"),
        ("sal", "CzBVep_E6Q4zWH2ix-wRNg"),
        ("hash_auth_cliente", "0RGRa6ano4BwehhALDhPJs6YMGdyNQigyzAcorGRWe4"),
        (
            "cofre",
            "AVuApcrvFDleg6jN8hLFvlulNE8uUBzkcU5J650qaTaw6Ag831LC6m7JZR1GHZIQPwDufU6BsM5ujAZdzg",
        ),
        (
            "assinatura",
            "gdHbpUE_xiPooWxMkQHHy8QXQ6Fs0qwG1SuVhDdMxtS1p2q52_Mrv_fWF70CayhWoubCeWtYdG6QdcApfq-_Cw",
        ),
    ] {
        assert_eq!(json[campo], json!(valor), "o vetor fixo mudou em {campo}");
    }
}
