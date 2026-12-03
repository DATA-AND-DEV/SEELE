//! `POST /v1/desafio`, `POST /v1/contas`, `POST /v1/confirmar`, `POST /v1/sal`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use serde_json::json;

#[tokio::test]
async fn o_desafio_tem_32_bytes_e_nunca_se_repete() {
    let ambiente = subir().await;
    let um = ambiente.desafio().await;
    let outro = ambiente.desafio().await;
    assert_eq!(de_b64(&um).len(), 32);
    assert_ne!(um, outro);
}

#[tokio::test]
async fn criar_conta_assinada_manda_o_email_de_confirmacao() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;

    assert_eq!(resposta.status, 201, "{resposta:?}");
    let emails = ambiente.emails().await;
    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].para, "ana@exemplo.com");
    assert!(emails[0]
        .corpo
        .contains("https://contas.exemplo/confirmar?token="));
}

#[tokio::test]
async fn criar_conta_com_assinatura_errada_e_recusado() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let impostor = Pessoa::nova(9, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    let mut pedido = pessoa.pedido_de_criar(&desafio);
    // A chave pública da Ana, assinada pela chave de outra pessoa.
    pedido["assinatura"] = impostor.pedido_de_criar(&desafio)["assinatura"].clone();

    let resposta = ambiente.post("/v1/contas", pedido).await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "assinatura_invalida");
    assert!(ambiente.emails().await.is_empty());
}

#[tokio::test]
async fn a_assinatura_cobre_o_corpo() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    let mut pedido = pessoa.pedido_de_criar(&desafio);
    // Quem estiver no meio troca o e-mail: a assinatura não vale mais.
    pedido["email"] = json!("mallory@exemplo.com");

    let resposta = ambiente.post("/v1/contas", pedido).await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "assinatura_invalida");
}

#[tokio::test]
async fn a_assinatura_e_da_acao_certa() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    let mut pedido = pessoa.pedido_de_criar(&desafio);
    let p = &pedido;
    let campos = [
        p["chave_publica"].as_str().unwrap().to_owned(),
        p["email"].as_str().unwrap().to_owned(),
        p["sal"].as_str().unwrap().to_owned(),
        p["hash_auth_cliente"].as_str().unwrap().to_owned(),
        p["cofre"].as_str().unwrap().to_owned(),
    ];
    let campos: Vec<&str> = campos.iter().map(String::as_str).collect();
    pedido["assinatura"] = json!(pessoa.assinar("trocar-senha", &desafio, &campos));

    let resposta = ambiente.post("/v1/contas", pedido).await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
}

#[tokio::test]
async fn um_desafio_so_vale_uma_vez() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let outra = Pessoa::nova(8, "bia@exemplo.com");
    let desafio = ambiente.desafio().await;
    assert_eq!(
        ambiente
            .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
            .await
            .status,
        201
    );

    let resposta = ambiente
        .post("/v1/contas", outra.pedido_de_criar(&desafio))
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "desafio_invalido");
}

#[tokio::test]
async fn um_desafio_inventado_nao_vale() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = b64(&[1u8; 32]);

    let resposta = ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "desafio_invalido");
}

#[tokio::test]
async fn o_desafio_vence_em_dois_minutos() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente.relogio.avancar(121);

    let resposta = ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;

    assert_eq!(resposta.status, 403, "{resposta:?}");
    assert_eq!(resposta.erro(), "desafio_invalido");
}

#[tokio::test]
async fn um_desafio_gasto_por_assinatura_errada_nao_volta() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    let mut errado = pessoa.pedido_de_criar(&desafio);
    errado["email"] = json!("outro@exemplo.com");
    assert_eq!(ambiente.post("/v1/contas", errado).await.status, 403);

    let resposta = ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;

    assert_eq!(resposta.erro(), "desafio_invalido");
}

#[tokio::test]
async fn campos_fora_do_formato_sao_recusados() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    for (campo, valor) in [
        ("sal", json!(b64(&[1u8; 15]))),
        ("hash_auth_cliente", json!(b64(&[1u8; 31]))),
        ("chave_publica", json!("não é base64")),
        ("email", json!("sem-arroba")),
        ("email", json!("ana@exemplo.com\r\nBcc: todos@exemplo.com")),
        ("cofre", json!(b64(&vec![0u8; 4097]))),
    ] {
        let desafio = ambiente.desafio().await;
        let mut pedido = pessoa.pedido_de_criar(&desafio);
        pedido[campo] = valor;
        let resposta = ambiente.post("/v1/contas", pedido).await;
        assert_eq!(resposta.status, 400, "{campo}: {resposta:?}");
        assert_eq!(resposta.erro(), "pedido_invalido");
    }
}

#[tokio::test]
async fn json_quebrado_e_recusado() {
    let ambiente = subir().await;
    let resposta = ambiente
        .pedir_cru("POST", "/v1/contas", b"{nao", None, "198.51.100.1")
        .await;
    assert_eq!(resposta.status, 400);
    assert_eq!(resposta.erro(), "pedido_invalido");
}

#[tokio::test]
async fn rota_que_nao_existe_e_404() {
    let ambiente = subir().await;
    let resposta = ambiente.post("/v1/nada", json!({})).await;
    assert_eq!(resposta.status, 404);
    assert_eq!(resposta.erro(), "nao_encontrado");
}

#[tokio::test]
async fn a_mesma_chave_nao_cria_duas_contas() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let mesma_chave = Pessoa::nova(7, "ana2@exemplo.com");
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .post("/v1/contas", mesma_chave.pedido_de_criar(&desafio))
        .await;

    assert_eq!(resposta.status, 409, "{resposta:?}");
    assert_eq!(resposta.erro(), "conta_existe");
}

#[tokio::test]
async fn email_de_outra_conta_parece_sucesso_e_avisa_o_dono() {
    let ambiente = subir().await;
    let dona = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &dona).await;
    let antes = ambiente.emails().await.len();
    let outro = Pessoa::nova(8, "Ana@Exemplo.com");
    let desafio = ambiente.desafio().await;

    let resposta = ambiente
        .post("/v1/contas", outro.pedido_de_criar(&desafio))
        .await;

    // A resposta é a de sucesso, para não dizer quais e-mails têm conta.
    assert_eq!(resposta.status, 201, "{resposta:?}");
    let emails = ambiente.emails().await;
    assert_eq!(emails.len(), antes + 1);
    let aviso = emails.last().unwrap();
    assert_eq!(aviso.para, "Ana@Exemplo.com");
    assert!(!aviso.corpo.contains("/confirmar?token="));
    // E a conta da dona continua sendo a dela.
    let sal = ambiente
        .post("/v1/sal", json!({ "email": "ana@exemplo.com" }))
        .await;
    assert_eq!(sal.corpo["sal"], json!(b64(&dona.sal)));
}

#[tokio::test]
async fn confirmar_com_token_valido_e_so_uma_vez() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;
    let token = ambiente.token_de_confirmacao("ana@exemplo.com").await;

    let primeira = ambiente
        .post("/v1/confirmar", json!({ "token": token }))
        .await;
    let segunda = ambiente
        .post("/v1/confirmar", json!({ "token": token }))
        .await;

    assert_eq!(primeira.status, 200, "{primeira:?}");
    assert_eq!(segunda.status, 400, "{segunda:?}");
    assert_eq!(segunda.erro(), "token_invalido");
}

#[tokio::test]
async fn o_token_de_confirmacao_vence() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;
    let token = ambiente.token_de_confirmacao("ana@exemplo.com").await;
    ambiente.relogio.avancar(48 * 3600 + 1);

    let resposta = ambiente
        .post("/v1/confirmar", json!({ "token": token }))
        .await;

    assert_eq!(resposta.status, 400, "{resposta:?}");
    assert_eq!(resposta.erro(), "token_invalido");
}

#[tokio::test]
async fn a_pagina_de_confirmar_pede_um_clique_e_confirma_pelo_formulario() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;
    let token = ambiente.token_de_confirmacao("ana@exemplo.com").await;

    // O GET (o link do e-mail) não confirma sozinho: leitores de e-mail abrem
    // links para olhar. Ele mostra um botão.
    let pagina = ambiente
        .pedir_cru(
            "GET",
            &format!("/confirmar?token={token}"),
            b"",
            None,
            "198.51.100.1",
        )
        .await;
    assert_eq!(pagina.status, 200);
    let html = pagina.corpo.as_str().unwrap();
    assert!(html.contains("<form"));
    assert!(html.contains(&token));

    let enviado = ambiente
        .pedir_cru(
            "POST",
            "/confirmar",
            format!("token={token}").as_bytes(),
            None,
            "198.51.100.1",
        )
        .await;
    assert_eq!(enviado.status, 200);
    assert!(enviado.corpo.as_str().unwrap().contains("confirmado"));
    let de_novo = ambiente
        .post("/v1/confirmar", json!({ "token": token }))
        .await;
    assert_eq!(de_novo.erro(), "token_invalido");
}

#[tokio::test]
async fn sal_de_email_existente_e_o_da_conta() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;

    let resposta = ambiente
        .post("/v1/sal", json!({ "email": " ANA@exemplo.com " }))
        .await;

    assert_eq!(resposta.status, 200);
    assert_eq!(resposta.corpo["sal"], json!(b64(&pessoa.sal)));
}

#[tokio::test]
async fn sal_de_email_inexistente_e_falso_estavel_e_do_mesmo_tamanho() {
    let ambiente = subir().await;

    let um = ambiente
        .post("/v1/sal", json!({ "email": "ninguem@exemplo.com" }))
        .await;
    let de_novo = ambiente
        .post("/v1/sal", json!({ "email": "ninguem@exemplo.com" }))
        .await;
    let outro = ambiente
        .post("/v1/sal", json!({ "email": "outro@exemplo.com" }))
        .await;

    assert_eq!(um.status, 200);
    assert_eq!(um.corpo, de_novo.corpo);
    assert_ne!(um.corpo, outro.corpo);
    assert_eq!(de_b64(um.corpo["sal"].as_str().unwrap()).len(), 16);
}

#[tokio::test]
async fn o_sal_falso_sobrevive_a_reinicio() {
    let ambiente = subir().await;
    let antes = ambiente
        .post("/v1/sal", json!({ "email": "ninguem@exemplo.com" }))
        .await;
    // Um segundo serviço no mesmo banco: o segredo do sal falso mora nele.
    let reaberto = seele_contas::Servico::abrir(
        ambiente.servico.config().clone(),
        std::sync::Arc::new(seele_contas::CorreioMemoria::default()),
        ambiente.relogio.clone(),
    )
    .unwrap();
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endereco = ouvinte.local_addr().unwrap();
    tokio::spawn(seele_contas::servir(ouvinte, reaberto.clone()));
    let segundo = Ambiente {
        endereco,
        servico: reaberto,
        correio: seele_contas::CorreioMemoria::default(),
        relogio: ambiente.relogio.clone(),
        _pasta: tempfile::tempdir().unwrap(),
    };

    let depois = segundo
        .post("/v1/sal", json!({ "email": "ninguem@exemplo.com" }))
        .await;

    assert_eq!(antes.corpo, depois.corpo);
}

#[tokio::test]
async fn uma_conta_pendente_e_trocada_por_um_pedido_novo_do_mesmo_email() {
    let ambiente = subir().await;
    let primeira = Pessoa::nova(7, "ana@exemplo.com");
    let segunda = Pessoa::nova(8, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente
        .post("/v1/contas", primeira.pedido_de_criar(&desafio))
        .await;
    let token_velho = ambiente.token_de_confirmacao("ana@exemplo.com").await;
    let desafio = ambiente.desafio().await;
    assert_eq!(
        ambiente
            .post("/v1/contas", segunda.pedido_de_criar(&desafio))
            .await
            .status,
        201
    );

    // O link da primeira tentativa não vale mais; o da segunda vale.
    let velho = ambiente
        .post("/v1/confirmar", json!({ "token": token_velho }))
        .await;
    assert_eq!(velho.erro(), "token_invalido");
    let token = ambiente.token_de_confirmacao("ana@exemplo.com").await;
    assert_eq!(
        ambiente
            .post("/v1/confirmar", json!({ "token": token }))
            .await
            .status,
        200
    );
    let sal = ambiente
        .post("/v1/sal", json!({ "email": "ana@exemplo.com" }))
        .await;
    assert_eq!(sal.corpo["sal"], json!(b64(&segunda.sal)));
}
