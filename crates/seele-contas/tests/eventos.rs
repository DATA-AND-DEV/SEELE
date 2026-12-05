//! `GET /v1/eventos`: a espera longa da conta (2.0.7).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use std::time::{Duration, Instant};

use comum::*;
use serde_json::{json, Value};

async fn com_conta() -> (Ambiente, Pessoa, String) {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    (ambiente, pessoa, sessao)
}

fn caminho(marcas: &Value) -> String {
    format!(
        "/v1/eventos?listas={}&aparencia={}&conta={}&efeitos={}",
        marcas["listas"],
        marcas["aparencia"].as_str().unwrap(),
        marcas["conta"].as_str().unwrap(),
        marcas["efeitos"],
    )
}

async fn gravar_um_item(ambiente: &Ambiente, sessao: &str, id: &str) -> Resposta {
    ambiente
        .com_sessao(
            "POST",
            "/v1/listas",
            Some(json!({ "itens": [{ "id": id, "apagado": false, "cifrado": b64(b"cifrado") }] })),
            sessao,
        )
        .await
}

#[tokio::test]
async fn sem_marca_responde_na_hora_com_as_marcas_de_agora() {
    let (ambiente, _, sessao) = com_conta().await;
    let inicio = Instant::now();
    let r = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    assert!(inicio.elapsed() < Duration::from_secs(2));
    assert_eq!(r.corpo["listas"], 0);
    assert_eq!(r.corpo["efeitos"], 0);
    assert_eq!(r.corpo["aparencia"].as_str().unwrap().len(), 32);
    assert_eq!(r.corpo["conta"].as_str().unwrap().len(), 32);
    assert!(
        r.cabecalhos.contains("cache-control: no-store"),
        "{}",
        r.cabecalhos
    );
}

#[tokio::test]
async fn sem_sessao_e_401_e_marca_torta_e_400() {
    let (ambiente, _, sessao) = com_conta().await;
    let r = ambiente
        .pedir(Pedido {
            metodo: "GET",
            caminho: "/v1/eventos",
            corpo: None,
            sessao: None,
            ip: "198.51.100.1",
        })
        .await;
    assert_eq!(r.status, 401, "{r:?}");
    let r = ambiente
        .com_sessao(
            "GET",
            "/v1/eventos?listas=x&aparencia=00&conta=00&efeitos=0",
            None,
            &sessao,
        )
        .await;
    assert_eq!(r.status, 400, "{r:?}");
    let r = ambiente
        .com_sessao(
            "GET",
            "/v1/eventos?listas=0&aparencia=zz&conta=00&efeitos=0",
            None,
            &sessao,
        )
        .await;
    assert_eq!(r.status, 400, "{r:?}");
}

#[tokio::test]
async fn uma_marca_velha_responde_na_hora() {
    let (ambiente, _, sessao) = com_conta().await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    assert_eq!(
        gravar_um_item(&ambiente, &sessao, "item-a").await.status,
        200
    );
    let inicio = Instant::now();
    let r = ambiente
        .com_sessao("GET", &caminho(&agora), None, &sessao)
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    assert!(inicio.elapsed() < Duration::from_secs(2));
    assert_eq!(r.corpo["listas"], 1);
    assert_eq!(r.corpo["aparencia"], agora["aparencia"]);
}

/// O caso do dono: o painel (outra sessão da mesma conta) grava o perfil, e
/// o app que esperava acorda na hora, e não no fim da espera.
#[tokio::test]
async fn a_gravacao_de_outra_sessao_acorda_quem_espera_na_hora() {
    let (ambiente, pessoa, sessao_do_app) = com_conta().await;
    let sessao_do_painel = entrar(&ambiente, &pessoa, "painel").await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao_do_app)
        .await
        .corpo;
    let espera = async {
        let inicio = Instant::now();
        let r = ambiente
            .com_sessao("GET", &caminho(&agora), None, &sessao_do_app)
            .await;
        (r, inicio.elapsed())
    };
    let gravacao = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let gravou = Instant::now();
        let r = gravar_um_item(&ambiente, &sessao_do_painel, "perfil-completo").await;
        assert_eq!(r.status, 200, "{r:?}");
        gravou
    };
    let ((r, levou), _) = tokio::join!(espera, gravacao);
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.corpo["listas"], 1);
    assert!(
        levou >= Duration::from_millis(450) && levou < Duration::from_secs(3),
        "esperou e acordou com a gravação: {levou:?}"
    );
}

/// Outra conta gravando não acorda esta.
#[tokio::test]
async fn a_gravacao_de_outra_conta_nao_acorda() {
    let (ambiente, _, sessao) = com_conta().await;
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let sessao_da_bia = entrar(&ambiente, &bia, "PC").await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    let espera = async {
        tokio::time::timeout(
            Duration::from_secs(3),
            ambiente.com_sessao("GET", &caminho(&agora), None, &sessao),
        )
        .await
    };
    let gravacao = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            gravar_um_item(&ambiente, &sessao_da_bia, "item-b")
                .await
                .status,
            200
        );
    };
    let (r, ()) = tokio::join!(espera, gravacao);
    assert!(r.is_err(), "a espera da Ana seguiu pendurada: {r:?}");
}

/// Sem mudança, a espera acaba sozinha com as mesmas marcas (25 s).
#[tokio::test]
async fn sem_mudanca_a_espera_acaba_com_as_mesmas_marcas() {
    let (ambiente, _, sessao) = com_conta().await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    let inicio = Instant::now();
    let r = ambiente
        .com_sessao("GET", &caminho(&agora), None, &sessao)
        .await;
    let levou = inicio.elapsed();
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.corpo, agora);
    assert!(
        levou >= Duration::from_secs(24) && levou < Duration::from_secs(30),
        "{levou:?}"
    );
}

/// Quem espera não segura a vaga das rotas: com mais esperas penduradas que
/// vagas (no máximo 8), um pedido comum ainda é atendido na hora.
#[tokio::test]
async fn quem_espera_nao_segura_vaga() {
    let (ambiente, pessoa, sessao) = com_conta().await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    let mut sessoes = Vec::new();
    for i in 0..12 {
        sessoes.push(entrar(&ambiente, &pessoa, &format!("aparelho {i}")).await);
    }
    let alvo = caminho(&agora);
    let esperas = futures_lite_join(&ambiente, &sessoes, &alvo);
    let comum = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let inicio = Instant::now();
        let r = ambiente
            .com_sessao("GET", "/v1/aparelhos", None, &sessao)
            .await;
        assert_eq!(r.status, 200, "{r:?}");
        let levou = inicio.elapsed();
        // Acorda as esperas, para o teste não durar 25 s.
        assert_eq!(gravar_um_item(&ambiente, &sessao, "fim").await.status, 200);
        levou
    };
    let (respostas, levou) = tokio::join!(esperas, comum);
    assert!(levou < Duration::from_secs(2), "{levou:?}");
    assert!(respostas.iter().all(|r| r.status == 200), "{respostas:?}");
}

/// Até 16 esperas penduradas por conta; a seguinte é 429.
#[tokio::test]
async fn uma_conta_tem_teto_de_esperas() {
    let (ambiente, pessoa, sessao) = com_conta().await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    let mut sessoes = Vec::new();
    for i in 0..16 {
        sessoes.push(entrar(&ambiente, &pessoa, &format!("aparelho {i}")).await);
    }
    let alvo = caminho(&agora);
    let esperas = futures_lite_join(&ambiente, &sessoes, &alvo);
    let excesso = async {
        tokio::time::sleep(Duration::from_millis(800)).await;
        let r = ambiente
            .com_sessao("GET", &caminho(&agora), None, &sessao)
            .await;
        assert_eq!(gravar_um_item(&ambiente, &sessao, "fim").await.status, 200);
        r
    };
    let (respostas, r) = tokio::join!(esperas, excesso);
    assert_eq!(r.status, 429, "{r:?}");
    assert_eq!(r.erro(), "devagar");
    assert!(respostas.iter().all(|r| r.status == 200), "{respostas:?}");
}

/// Todas as esperas ao mesmo tempo, cada uma com a sua sessão.
async fn futures_lite_join(
    ambiente: &Ambiente,
    sessoes: &[String],
    caminho: &str,
) -> Vec<Resposta> {
    let mut tarefas = Vec::new();
    for sessao in sessoes {
        tarefas.push(ambiente.com_sessao("GET", caminho, None, sessao));
    }
    let mut respostas = Vec::new();
    let mut pendentes: Vec<_> = tarefas.into_iter().map(Box::pin).collect();
    // `join_all` sem dependência nova: cada futuro é empurrado até o fim por
    // uma tarefa do próprio teste, na ordem; eles correm juntos porque o
    // `select_all` manual abaixo os sonda todos.
    while !pendentes.is_empty() {
        let (pronta, indice) = std::future::poll_fn(|cx| {
            for (i, futuro) in pendentes.iter_mut().enumerate() {
                if let std::task::Poll::Ready(r) = futuro.as_mut().poll(cx) {
                    return std::task::Poll::Ready((r, i));
                }
            }
            std::task::Poll::Pending
        })
        .await;
        drop(pendentes.swap_remove(indice));
        respostas.push(pronta);
    }
    respostas
}

use std::future::Future as _;

/// Apagar a conta acorda quem a espera, com 401 na hora.
#[tokio::test]
async fn apagar_a_conta_acorda_quem_espera_com_401() {
    let (ambiente, pessoa, sessao) = com_conta().await;
    let outra = entrar(&ambiente, &pessoa, "notebook").await;
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &outra)
        .await
        .corpo;
    let alvo = caminho(&agora);
    let espera = async {
        let inicio = Instant::now();
        let r = ambiente.com_sessao("GET", &alvo, None, &outra).await;
        (r, inicio.elapsed())
    };
    let apagar = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let desafio = ambiente.desafio().await;
        let r = ambiente
            .com_sessao(
                "DELETE",
                "/v1/conta",
                Some(pessoa.pedido_de_apagar(&desafio)),
                &sessao,
            )
            .await;
        assert_eq!(r.status, 200, "{r:?}");
    };
    let ((r, levou), ()) = tokio::join!(espera, apagar);
    assert_eq!(r.status, 401, "{r:?}");
    assert!(levou < Duration::from_secs(3), "{levou:?}");
}

/// A marca da conta anda com o plano e com a marca beta; a dos efeitos é a
/// da tabela `meta`.
#[tokio::test]
async fn as_marcas_da_conta_e_dos_efeitos_andam() {
    let (ambiente, _, sessao) = com_conta().await;
    let ler = || async {
        ambiente
            .com_sessao("GET", "/v1/eventos", None, &sessao)
            .await
            .corpo
    };
    let antes = ler().await;
    let banco = ambiente._pasta.path().join("contas.db");
    seele_contas::administracao::conceder_beta(&banco, "ana@exemplo.com", 1).unwrap();
    let com_beta = ler().await;
    assert_ne!(com_beta["conta"], antes["conta"], "a marca beta");
    assert_eq!(com_beta["listas"], antes["listas"]);
    assert_eq!(com_beta["aparencia"], antes["aparencia"]);

    let conexao = rusqlite::Connection::open(&banco).unwrap();
    conexao
        .execute(
            "INSERT INTO meta (chave, valor) VALUES ('marca_dos_efeitos', 3)",
            [],
        )
        .unwrap();
    let com_efeitos = ler().await;
    assert_eq!(com_efeitos["efeitos"], 3, "{com_efeitos}");
    assert_eq!(com_efeitos["conta"], com_beta["conta"]);
}

/// **O brilho opcional ao vivo** (junção 2.0.7 do brilho com o tempo real):
/// um dono muda os efeitos e quem espera noutra conta acorda na hora com a
/// marca global nova (o selo dos cartões), e o próprio dono, noutro aparelho,
/// com a marca da conta nova (as chaves de CONFIGURAÇÕES › CONTA).
#[tokio::test]
async fn o_put_dos_efeitos_acorda_todo_mundo_na_hora() {
    let (ambiente, dono, sessao_do_dono) = com_conta().await;
    let outro_aparelho = entrar(&ambiente, &dono, "notebook").await;
    let quem_ve = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &quem_ve).await;
    let sessao_de_quem_ve = entrar(&ambiente, &quem_ve, "PC da Bia").await;
    let marcas = |sessao: String| {
        let ambiente = &ambiente;
        async move {
            ambiente
                .com_sessao("GET", "/v1/eventos", None, &sessao)
                .await
                .corpo
        }
    };
    let da_bia = marcas(sessao_de_quem_ve.clone()).await;
    let do_notebook = marcas(outro_aparelho.clone()).await;
    let esperar = |sessao: String, agora: Value| {
        let ambiente = &ambiente;
        async move {
            let inicio = Instant::now();
            let r = ambiente
                .com_sessao("GET", &caminho(&agora), None, &sessao)
                .await;
            (r, inicio.elapsed())
        }
    };
    let mudar = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let r = ambiente
            .com_sessao(
                "PUT",
                "/v1/efeitos",
                Some(json!({ "brilho": false })),
                &sessao_do_dono,
            )
            .await;
        assert_eq!(r.status, 200, "{r:?}");
    };
    let ((bia, levou_bia), (notebook, levou_notebook), ()) = tokio::join!(
        esperar(sessao_de_quem_ve.clone(), da_bia.clone()),
        esperar(outro_aparelho.clone(), do_notebook.clone()),
        mudar
    );
    for (quem, r, levou) in [
        ("quem vê", &bia, levou_bia),
        ("o outro aparelho do dono", &notebook, levou_notebook),
    ] {
        assert_eq!(r.status, 200, "{quem}: {r:?}");
        assert!(
            levou >= Duration::from_millis(450) && levou < Duration::from_secs(3),
            "{quem} esperou e acordou com o PUT, e não no fim da espera: {levou:?}"
        );
        assert_eq!(r.corpo["efeitos"], 1, "{quem}: {}", r.corpo);
    }
    assert_eq!(
        bia.corpo["conta"], da_bia["conta"],
        "a conta da Bia não mudou"
    );
    assert_ne!(
        notebook.corpo["conta"], do_notebook["conta"],
        "a escolha do dono anda a marca da conta dele"
    );
}
