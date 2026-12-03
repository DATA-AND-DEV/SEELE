//! `POST /v1/senha`, `GET /v1/exportar`, `DELETE /v1/conta`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use serde_json::json;

async fn trocar_sem_sessao(ambiente: &Ambiente, pessoa: &Pessoa) -> Resposta {
    let desafio = ambiente.desafio().await;
    ambiente
        .post(
            "/v1/senha",
            pessoa.pedido_de_senha(&desafio, &[40; 16], &[41; 32], &[42; 90]),
        )
        .await
}

#[tokio::test]
async fn trocar_a_senha_pela_frase_sem_sessao() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let antes = ambiente.emails().await.len();

    let resposta = trocar_sem_sessao(&ambiente, &pessoa).await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    // O sal novo vale, a chave de autenticação velha não, a nova sim, e o
    // cofre que volta é o novo.
    let sal = ambiente
        .post("/v1/sal", json!({ "email": pessoa.email }))
        .await;
    assert_eq!(sal.corpo["sal"], json!(b64(&[40; 16])));
    let velha = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": pessoa.email, "auth": b64(&pessoa.auth), "aparelho": "PC" }),
        )
        .await;
    assert_eq!(velha.status, 401);
    let nova = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": pessoa.email, "auth": b64(&[41; 32]), "aparelho": "PC" }),
        )
        .await;
    assert_eq!(nova.status, 200, "{nova:?}");
    assert_eq!(nova.corpo["cofre"], json!(b64(&[42; 90])));
    let emails = ambiente.emails().await;
    assert!(emails[antes..]
        .iter()
        .any(|m| m.para == pessoa.email && m.assunto.contains("senha")));
}

#[tokio::test]
async fn trocar_a_senha_derruba_as_outras_sessoes_e_mantem_a_de_quem_trocou() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let minha = entrar(&ambiente, &pessoa, "PC").await;
    let outra = entrar(&ambiente, &pessoa, "Notebook").await;
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .com_sessao(
            "POST",
            "/v1/senha",
            Some(pessoa.pedido_de_senha(&desafio, &[40; 16], &[41; 32], &[42; 90])),
            &minha,
        )
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    assert_eq!(
        ambiente
            .com_sessao("GET", "/v1/aparelhos", None, &minha)
            .await
            .status,
        200
    );
    assert_eq!(
        ambiente
            .com_sessao("GET", "/v1/aparelhos", None, &outra)
            .await
            .status,
        401
    );
}

#[tokio::test]
async fn sem_assinatura_da_chave_a_senha_nao_muda_nem_com_sessao() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let ladrao = Pessoa::nova(9, "x@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    let desafio = ambiente.desafio().await;
    let mut pedido = ladrao.pedido_de_senha(&desafio, &[40; 16], &[41; 32], &[42; 90]);
    pedido["chave_publica"] = json!(pessoa.chave_publica());

    let resposta = ambiente
        .com_sessao("POST", "/v1/senha", Some(pedido), &sessao)
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "assinatura_invalida");
    let sal = ambiente
        .post("/v1/sal", json!({ "email": pessoa.email }))
        .await;
    assert_eq!(sal.corpo["sal"], json!(b64(&pessoa.sal)));
}

#[tokio::test]
async fn a_sessao_de_uma_conta_nao_troca_a_senha_de_outra() {
    let ambiente = subir().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    conta_confirmada(&ambiente, &bia).await;
    let sessao_ana = entrar(&ambiente, &ana, "PC").await;
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .com_sessao(
            "POST",
            "/v1/senha",
            Some(bia.pedido_de_senha(&desafio, &[40; 16], &[41; 32], &[42; 90])),
            &sessao_ana,
        )
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
}

#[tokio::test]
async fn trocar_a_senha_de_chave_sem_conta_e_404() {
    let ambiente = subir().await;
    let ninguem = Pessoa::nova(7, "ana@exemplo.com");
    let resposta = trocar_sem_sessao(&ambiente, &ninguem).await;
    assert_eq!(resposta.status, 404, "{resposta:?}");
}

#[tokio::test]
async fn o_desafio_da_senha_nao_vale_duas_vezes() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let desafio = ambiente.desafio().await;
    let pedido = pessoa.pedido_de_senha(&desafio, &[40; 16], &[41; 32], &[42; 90]);
    assert_eq!(ambiente.post("/v1/senha", pedido.clone()).await.status, 200);

    let repetido = ambiente.post("/v1/senha", pedido).await;

    assert_eq!(repetido.status, 403);
    assert_eq!(repetido.erro(), "desafio_invalido");
}

#[tokio::test]
async fn exportar_traz_o_que_o_servidor_tem_e_nada_de_segredo() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    ambiente
        .com_sessao(
            "POST",
            "/v1/listas",
            Some(json!({ "itens": [{ "id": "s1", "apagado": false, "cifrado": b64(b"xyz") }] })),
            &sessao,
        )
        .await;

    let resposta = ambiente
        .com_sessao("GET", "/v1/exportar", None, &sessao)
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    let conta = &resposta.corpo["conta"];
    assert_eq!(conta["chave_publica"], json!(pessoa.chave_publica()));
    assert_eq!(conta["email"], json!(pessoa.email));
    assert_eq!(conta["confirmada"], json!(true));
    assert_eq!(conta["sal"], json!(b64(&pessoa.sal)));
    assert_eq!(conta["cofre"], json!(b64(&pessoa.cofre)));
    assert_eq!(resposta.corpo["aparelhos"].as_array().unwrap().len(), 1);
    assert_eq!(resposta.corpo["itens"][0]["id"], json!("s1"));
    assert_eq!(resposta.corpo["itens"][0]["cifrado"], json!(b64(b"xyz")));
    let texto = resposta.corpo.to_string();
    assert!(!texto.contains("argon2"), "o hash da autenticação não sai");
    assert!(!texto.contains(&sessao), "a sessão não sai");
}

#[tokio::test]
async fn apagar_a_conta_apaga_tudo() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    ambiente
        .com_sessao(
            "POST",
            "/v1/listas",
            Some(json!({ "itens": [{ "id": "s1", "apagado": false, "cifrado": b64(b"xyz") }] })),
            &sessao,
        )
        .await;
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .com_sessao(
            "DELETE",
            "/v1/conta",
            Some(pessoa.pedido_de_apagar(&desafio)),
            &sessao,
        )
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    assert_eq!(
        ambiente
            .com_sessao("GET", "/v1/aparelhos", None, &sessao)
            .await
            .status,
        401
    );
    // O e-mail volta a ser de ninguém (sal falso, e dá para criar de novo).
    let sal = ambiente
        .post("/v1/sal", json!({ "email": pessoa.email }))
        .await;
    assert_ne!(sal.corpo["sal"], json!(b64(&pessoa.sal)));
    conta_confirmada(&ambiente, &Pessoa::nova(8, "ana@exemplo.com")).await;
    // E no banco não ficou nada da chave.
    assert_eq!(linhas_da_chave(&ambiente, &pessoa.chave_publica()), 0);
}

#[tokio::test]
async fn apagar_pela_frase_sem_sessao() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .pedir(Pedido {
            metodo: "DELETE",
            caminho: "/v1/conta",
            corpo: Some(pessoa.pedido_de_apagar(&desafio)),
            sessao: None,
            ip: "198.51.100.1",
        })
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    assert_eq!(linhas_da_chave(&ambiente, &pessoa.chave_publica()), 0);
}

#[tokio::test]
async fn apagar_exige_a_assinatura_da_chave() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let outro = Pessoa::nova(9, "x@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    let desafio = ambiente.desafio().await;
    let mut pedido = outro.pedido_de_apagar(&desafio);
    pedido["chave_publica"] = json!(pessoa.chave_publica());

    let resposta = ambiente
        .com_sessao("DELETE", "/v1/conta", Some(pedido), &sessao)
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(
        ambiente
            .com_sessao("GET", "/v1/aparelhos", None, &sessao)
            .await
            .status,
        200
    );
}
