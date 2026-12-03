//! `GET /v1/listas?desde=` e `POST /v1/listas`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use serde_json::{json, Value};

async fn com_conta() -> (Ambiente, Pessoa, String) {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    (ambiente, pessoa, sessao)
}

async fn gravar(ambiente: &Ambiente, sessao: &str, itens: Value) -> Resposta {
    ambiente
        .com_sessao(
            "POST",
            "/v1/listas",
            Some(json!({ "itens": itens })),
            sessao,
        )
        .await
}

async fn ler(ambiente: &Ambiente, sessao: &str, desde: u64) -> Resposta {
    ambiente
        .com_sessao("GET", &format!("/v1/listas?desde={desde}"), None, sessao)
        .await
}

#[tokio::test]
async fn uma_conta_nova_tem_listas_vazias_na_versao_zero() {
    let (ambiente, _, sessao) = com_conta().await;
    let resposta = ler(&ambiente, &sessao, 0).await;
    assert_eq!(resposta.status, 200, "{resposta:?}");
    assert_eq!(resposta.corpo, json!({ "itens": [], "versao": 0 }));
}

#[tokio::test]
async fn gravar_da_versoes_novas_e_ler_desde_traz_so_o_que_mudou() {
    let (ambiente, _, sessao) = com_conta().await;

    let primeira = gravar(
        &ambiente,
        &sessao,
        json!([
            { "id": "servidor-1", "apagado": false, "cifrado": b64(b"um") },
            { "id": "amigo-1", "apagado": false, "cifrado": b64(b"dois") },
        ]),
    )
    .await;
    assert_eq!(primeira.status, 200, "{primeira:?}");
    assert_eq!(primeira.corpo["versao"], json!(2));
    assert_eq!(
        primeira.corpo["itens"],
        json!([{ "id": "servidor-1", "versao": 1 }, { "id": "amigo-1", "versao": 2 }])
    );

    let segunda = gravar(
        &ambiente,
        &sessao,
        json!([{ "id": "servidor-1", "apagado": false, "cifrado": b64(b"um, mudado") }]),
    )
    .await;
    assert_eq!(segunda.corpo["versao"], json!(3));

    let tudo = ler(&ambiente, &sessao, 0).await;
    assert_eq!(tudo.corpo["versao"], json!(3));
    assert_eq!(
        tudo.corpo["itens"],
        json!([
            { "id": "amigo-1", "versao": 2, "apagado": false, "cifrado": b64(b"dois") },
            { "id": "servidor-1", "versao": 3, "apagado": false, "cifrado": b64(b"um, mudado") },
        ])
    );
    let so_o_novo = ler(&ambiente, &sessao, 2).await;
    assert_eq!(
        so_o_novo.corpo["itens"],
        json!([{ "id": "servidor-1", "versao": 3, "apagado": false, "cifrado": b64(b"um, mudado") }])
    );
}

#[tokio::test]
async fn apagar_um_item_e_uma_marca_que_os_outros_aparelhos_veem() {
    let (ambiente, pessoa, sessao) = com_conta().await;
    gravar(
        &ambiente,
        &sessao,
        json!([{ "id": "amigo-1", "apagado": false, "cifrado": b64(b"dois") }]),
    )
    .await;
    let outro_aparelho = entrar(&ambiente, &pessoa, "Notebook").await;

    gravar(
        &ambiente,
        &sessao,
        json!([{ "id": "amigo-1", "apagado": true, "cifrado": "" }]),
    )
    .await;

    let visto = ler(&ambiente, &outro_aparelho, 1).await;
    assert_eq!(
        visto.corpo["itens"],
        json!([{ "id": "amigo-1", "versao": 2, "apagado": true, "cifrado": "" }])
    );
}

#[tokio::test]
async fn as_listas_de_uma_conta_nao_aparecem_em_outra() {
    let (ambiente, _, sessao) = com_conta().await;
    gravar(
        &ambiente,
        &sessao,
        json!([{ "id": "amigo-1", "apagado": false, "cifrado": b64(b"dois") }]),
    )
    .await;
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let sessao_bia = entrar(&ambiente, &bia, "PC").await;

    let resposta = ler(&ambiente, &sessao_bia, 0).await;

    assert_eq!(resposta.corpo, json!({ "itens": [], "versao": 0 }));
}

#[tokio::test]
async fn listas_exigem_sessao() {
    let ambiente = subir().await;
    let resposta = ambiente
        .pedir(Pedido {
            metodo: "GET",
            caminho: "/v1/listas?desde=0",
            corpo: None,
            sessao: None,
            ip: "198.51.100.1",
        })
        .await;
    assert_eq!(resposta.status, 401);
}

#[tokio::test]
async fn itens_fora_do_formato_sao_recusados_sem_gravar_nada() {
    let (ambiente, _, sessao) = com_conta().await;
    for itens in [
        json!([{ "id": "", "apagado": false, "cifrado": b64(b"x") }]),
        json!([{ "id": "com espaço", "apagado": false, "cifrado": b64(b"x") }]),
        json!([{ "id": "x".repeat(65), "apagado": false, "cifrado": b64(b"x") }]),
        json!([{ "id": "a", "apagado": false, "cifrado": "não é base64" }]),
        json!([{ "id": "a", "apagado": false, "cifrado": b64(&vec![0u8; 64 * 1024 + 1]) }]),
        // O mesmo id duas vezes no mesmo pedido.
        json!([
            { "id": "a", "apagado": false, "cifrado": b64(b"x") },
            { "id": "a", "apagado": false, "cifrado": b64(b"y") },
        ]),
        // Um bom e um ruim: nenhum entra.
        json!([
            { "id": "bom", "apagado": false, "cifrado": b64(b"x") },
            { "id": "", "apagado": false, "cifrado": b64(b"y") },
        ]),
    ] {
        let resposta = gravar(&ambiente, &sessao, itens.clone()).await;
        assert_eq!(resposta.status, 400, "{itens}: {resposta:?}");
    }
    assert_eq!(
        ler(&ambiente, &sessao, 0).await.corpo,
        json!({ "itens": [], "versao": 0 })
    );
}

#[tokio::test]
async fn desde_fora_do_formato_e_recusado() {
    let (ambiente, _, sessao) = com_conta().await;
    let resposta = ambiente
        .com_sessao("GET", "/v1/listas?desde=ontem", None, &sessao)
        .await;
    assert_eq!(resposta.status, 400);
    let sem = ambiente
        .com_sessao("GET", "/v1/listas", None, &sessao)
        .await;
    assert_eq!(sem.status, 200, "sem `desde` é desde zero");
}

#[tokio::test]
async fn a_cota_de_itens_por_conta_vale() {
    let mut limites = seele_contas::Limites::padrao();
    limites.itens_por_conta = 3;
    let ambiente = subir_com(limites).await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    let item = |id: &str| json!({ "id": id, "apagado": false, "cifrado": b64(b"x") });
    assert_eq!(
        gravar(&ambiente, &sessao, json!([item("a"), item("b"), item("c")]))
            .await
            .status,
        200
    );

    let passou = gravar(&ambiente, &sessao, json!([item("d")])).await;
    // Mudar um que já existe continua valendo.
    let mudou = gravar(&ambiente, &sessao, json!([item("a")])).await;

    assert_eq!(passou.status, 413, "{passou:?}");
    assert_eq!(passou.erro(), "cota");
    assert_eq!(mudou.status, 200);
}

#[tokio::test]
async fn a_cota_de_bytes_por_conta_vale() {
    let mut limites = seele_contas::Limites::padrao();
    limites.bytes_por_conta = 100;
    let ambiente = subir_com(limites).await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;

    let cabe = gravar(
        &ambiente,
        &sessao,
        json!([{ "id": "a", "apagado": false, "cifrado": b64(&[0u8; 60]) }]),
    )
    .await;
    let nao_cabe = gravar(
        &ambiente,
        &sessao,
        json!([{ "id": "b", "apagado": false, "cifrado": b64(&[0u8; 60]) }]),
    )
    .await;
    // Trocar o `a` por um menor libera espaço.
    let troca = gravar(
        &ambiente,
        &sessao,
        json!([
            { "id": "a", "apagado": false, "cifrado": b64(&[0u8; 30]) },
            { "id": "b", "apagado": false, "cifrado": b64(&[0u8; 60]) },
        ]),
    )
    .await;

    assert_eq!(cabe.status, 200);
    assert_eq!(nao_cabe.status, 413);
    assert_eq!(troca.status, 200, "{troca:?}");
}

#[tokio::test]
async fn um_corpo_grande_demais_e_413() {
    let (ambiente, _, sessao) = com_conta().await;
    let enorme = vec![b' '; 4 * 1024 * 1024 + 1];
    let resposta = ambiente
        .pedir_cru("POST", "/v1/listas", &enorme, Some(&sessao), "198.51.100.1")
        .await;
    assert_eq!(resposta.status, 413);
}
