//! `POST /v1/entrar`, `POST /v1/sair`, `GET /v1/aparelhos`,
//! `DELETE /v1/aparelhos/{id}`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use serde_json::json;

#[tokio::test]
async fn entrar_devolve_sessao_chave_e_cofre_e_avisa_por_email() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let antes = ambiente.emails().await.len();

    let resposta = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": "Ana@Exemplo.com", "auth": b64(&pessoa.auth), "aparelho": "Notebook da Ana" }),
        )
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    assert_eq!(de_b64(resposta.corpo["sessao"].as_str().unwrap()).len(), 32);
    assert_eq!(
        resposta.corpo["chave_publica"],
        json!(pessoa.chave_publica())
    );
    assert_eq!(resposta.corpo["cofre"], json!(b64(&pessoa.cofre)));
    let emails = ambiente.emails().await;
    assert_eq!(emails.len(), antes + 1);
    let aviso = emails.last().unwrap();
    assert_eq!(aviso.para, "ana@exemplo.com");
    assert!(aviso.corpo.contains("Notebook da Ana"));
    assert!(aviso
        .corpo
        .contains("15 de janeiro de 2027, às 05:00 (horário de Brasília)"));
    let html = aviso.html.as_deref().unwrap();
    assert!(html.contains("Notebook da Ana"));
    assert!(html.contains("15 de janeiro de 2027, às 05:00 (horário de Brasília)"));
    assert_eq!(aviso.assunto, "Nova entrada na sua conta SEELE");
}

#[tokio::test]
async fn entrar_com_auth_errada_e_recusado_igual_a_email_inexistente() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;

    let errada = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": "ana@exemplo.com", "auth": b64(&[0u8; 32]), "aparelho": "PC" }),
        )
        .await;
    let inexistente = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": "ninguem@exemplo.com", "auth": b64(&[0u8; 32]), "aparelho": "PC" }),
        )
        .await;

    assert_eq!(errada.status, 401);
    assert_eq!(errada.erro(), "credenciais");
    assert_eq!(inexistente.status, errada.status);
    assert_eq!(inexistente.corpo, errada.corpo);
}

#[tokio::test]
async fn entrar_antes_de_confirmar_o_email_e_recusado() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;

    let resposta = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": pessoa.email, "auth": b64(&pessoa.auth), "aparelho": "PC" }),
        )
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "email_nao_confirmado");
}

#[tokio::test]
async fn o_nome_do_aparelho_tem_formato() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    for nome in ["", "linha\nnova", &"x".repeat(65)] {
        let resposta = ambiente
            .post(
                "/v1/entrar",
                json!({ "email": pessoa.email, "auth": b64(&pessoa.auth), "aparelho": nome }),
            )
            .await;
        assert_eq!(resposta.status, 400, "{nome:?}: {resposta:?}");
    }
}

#[tokio::test]
async fn aparelhos_lista_as_sessoes_da_conta() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao_pc = entrar(&ambiente, &pessoa, "PC").await;
    ambiente.relogio.avancar(60);
    let _sessao_note = entrar(&ambiente, &pessoa, "Notebook").await;
    ambiente.relogio.avancar(60);

    let resposta = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao_pc)
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    let aparelhos = resposta.corpo["aparelhos"].as_array().unwrap();
    assert_eq!(aparelhos.len(), 2);
    let pc = aparelhos.iter().find(|a| a["nome"] == "PC").unwrap();
    assert_eq!(pc["criado_em"], json!(AGORA));
    // Usar a sessão a dá por vista agora.
    assert_eq!(pc["visto_em"], json!(AGORA + 120));
    let note = aparelhos.iter().find(|a| a["nome"] == "Notebook").unwrap();
    assert_eq!(note["criado_em"], json!(AGORA + 60));
    assert!(pc["id"].as_str().unwrap() != note["id"].as_str().unwrap());
    // O id não é a sessão.
    assert!(aparelhos
        .iter()
        .all(|a| a["id"].as_str().unwrap() != sessao_pc));
}

#[tokio::test]
async fn sem_sessao_ou_com_sessao_inventada_e_401() {
    let ambiente = subir().await;
    let sem = ambiente
        .pedir(Pedido {
            metodo: "GET",
            caminho: "/v1/aparelhos",
            corpo: None,
            sessao: None,
            ip: "198.51.100.1",
        })
        .await;
    let inventada = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &b64(&[5u8; 32]))
        .await;
    assert_eq!(sem.status, 401);
    assert_eq!(sem.erro(), "nao_autorizado");
    assert_eq!(inventada.status, 401);
}

#[tokio::test]
async fn sair_acaba_com_a_sessao() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;

    let saiu = ambiente.com_sessao("POST", "/v1/sair", None, &sessao).await;
    let depois = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao)
        .await;

    assert_eq!(saiu.status, 200, "{saiu:?}");
    assert_eq!(depois.status, 401);
}

#[tokio::test]
async fn encerrar_um_aparelho_pela_lista() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao_pc = entrar(&ambiente, &pessoa, "PC").await;
    let sessao_perdido = entrar(&ambiente, &pessoa, "Celular perdido").await;
    let lista = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao_pc)
        .await;
    let id = lista.corpo["aparelhos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["nome"] == "Celular perdido")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let encerrado = ambiente
        .com_sessao("DELETE", &format!("/v1/aparelhos/{id}"), None, &sessao_pc)
        .await;

    assert_eq!(encerrado.status, 200, "{encerrado:?}");
    let perdido = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao_perdido)
        .await;
    assert_eq!(perdido.status, 401);
    let de_novo = ambiente
        .com_sessao("DELETE", &format!("/v1/aparelhos/{id}"), None, &sessao_pc)
        .await;
    assert_eq!(de_novo.status, 404);
}

#[tokio::test]
async fn nao_se_encerra_o_aparelho_de_outra_conta() {
    let ambiente = subir().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    conta_confirmada(&ambiente, &bia).await;
    let sessao_ana = entrar(&ambiente, &ana, "PC").await;
    let sessao_bia = entrar(&ambiente, &bia, "PC").await;
    let lista = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao_bia)
        .await;
    let id_bia = lista.corpo["aparelhos"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let resposta = ambiente
        .com_sessao(
            "DELETE",
            &format!("/v1/aparelhos/{id_bia}"),
            None,
            &sessao_ana,
        )
        .await;

    assert_eq!(resposta.status, 404);
    let ainda = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao_bia)
        .await;
    assert_eq!(ainda.status, 200);
}

#[tokio::test]
async fn a_sessao_parada_por_90_dias_acaba() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    ambiente.relogio.avancar(90 * 24 * 3600);

    let resposta = ambiente
        .com_sessao("GET", "/v1/aparelhos", None, &sessao)
        .await;

    assert_eq!(resposta.status, 401);
}

#[tokio::test]
async fn um_nome_de_aparelho_hostil_chega_escapado_no_email() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    // Sem caracteres de controle (o `/v1/entrar` recusa), mas com tudo o que
    // quebraria o HTML: tags, aspas, `&`, um marcador e emoji.
    let hostil = "<img src=x onerror=\"alert(1)\"> & 'oi' {{link}} 🔥";

    let resposta = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": "ana@exemplo.com", "auth": b64(&pessoa.auth), "aparelho": hostil }),
        )
        .await;

    assert_eq!(resposta.status, 200, "{resposta:?}");
    let aviso = ambiente.emails().await.pop().unwrap();
    let html = aviso.html.unwrap();
    assert!(!html.contains("onerror=\"alert"));
    assert_eq!(html.matches("<img ").count(), 1, "só a Chama");
    assert_eq!(
        html.matches(
            "&lt;img src=x onerror=&quot;alert(1)&quot;&gt; &amp; &#39;oi&#39; {{link}} 🔥"
        )
        .count(),
        2
    );
    assert!(aviso.corpo.contains(&format!("Aparelho: {hostil}\n")));

    // Com quebra de linha, o nome nem passa da porta.
    let resposta = ambiente
        .post(
            "/v1/entrar",
            json!({ "email": "ana@exemplo.com", "auth": b64(&pessoa.auth), "aparelho": "PC\r\nNão foi você?" }),
        )
        .await;
    assert_eq!(resposta.status, 400);
}
