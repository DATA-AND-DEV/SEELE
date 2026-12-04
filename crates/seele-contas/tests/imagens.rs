//! O cofre de imagens (desde a 2.0.2): `PUT`, `GET` e `DELETE` em
//! `/v1/imagens/{id}`, a cota por conta, o teto do corpo, o exportar e o apagar.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use seele_conta::imagens::{self, ChaveDasImagens};
use seele_contas::Limites;
use serde_json::json;

async fn com_conta_e(limites: Limites) -> (Ambiente, Pessoa, String) {
    let ambiente = subir_com(limites).await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let sessao = entrar(&ambiente, &pessoa, "PC").await;
    (ambiente, pessoa, sessao)
}

async fn com_conta() -> (Ambiente, Pessoa, String) {
    com_conta_e(Limites::padrao()).await
}

/// Um id do cofre: 32 bytes em base64url.
fn id(semente: u8) -> String {
    b64(&[semente; 32])
}

fn caminho(id: &str) -> String {
    format!("/v1/imagens/{id}")
}

#[tokio::test]
async fn a_imagem_cifrada_vai_volta_crua_e_some_ao_apagar() {
    let (ambiente, _, sessao) = com_conta().await;
    // Uma imagem selada de verdade pelo cliente: o serviço guarda o que não lê.
    let chave = ChaveDasImagens::da_identidade(&[7; 32]);
    struct Fixo;
    impl seele_conta::Aleatorio for Fixo {
        fn preencher(&mut self, destino: &mut [u8]) {
            destino.fill(9);
        }
    }
    let selada = imagens::selar(&chave, "image/png", b"\x89PNG\r\n\x1a\nfoto", &mut Fixo).unwrap();

    let (status, _, corpo) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), &selada.cifrado, &sessao)
        .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&corpo));
    let resposta: serde_json::Value = serde_json::from_slice(&corpo).unwrap();
    assert_eq!(resposta["id"], json!(id(1)));
    assert_eq!(resposta["bytes"], json!(selada.cifrado.len()));
    assert_eq!(resposta["usados"], json!(selada.cifrado.len()));
    assert_eq!(resposta["cota"], json!(25 * 1024 * 1024));

    let (status, cabeca, corpo) = ambiente
        .pedir_binario("GET", &caminho(&id(1)), &[], &sessao)
        .await;
    assert_eq!(status, 200);
    assert!(
        cabeca.contains("content-type: application/octet-stream"),
        "{cabeca}"
    );
    assert!(cabeca.contains("cache-control: no-store"), "{cabeca}");
    assert_eq!(
        corpo, selada.cifrado,
        "o cofre devolve os bytes como vieram"
    );
    assert_eq!(
        imagens::abrir(&chave, &corpo).unwrap().sha256,
        selada.sha256
    );

    let apagou = ambiente
        .com_sessao("DELETE", &caminho(&id(1)), None, &sessao)
        .await;
    assert_eq!(apagou.status, 200, "{apagou:?}");
    let (status, _, _) = ambiente
        .pedir_binario("GET", &caminho(&id(1)), &[], &sessao)
        .await;
    assert_eq!(status, 404);
    let de_novo = ambiente
        .com_sessao("DELETE", &caminho(&id(1)), None, &sessao)
        .await;
    assert_eq!((de_novo.status, de_novo.erro()), (404, "nao_encontrado"));
}

#[tokio::test]
async fn sem_sessao_id_ruim_ou_corpo_vazio_sao_recusados() {
    let (ambiente, _, sessao) = com_conta().await;
    let sem = ambiente
        .pedir_cru("PUT", &caminho(&id(1)), b"x", None, "198.51.100.1")
        .await;
    assert_eq!((sem.status, sem.erro()), (401, "nao_autorizado"));
    for ruim in [
        "curto".to_owned(),
        format!("{}A", id(1)),
        id(1).replace('A', "+"),
        "../../etc".to_owned(),
    ] {
        let (status, _, _) = ambiente
            .pedir_binario("PUT", &format!("/v1/imagens/{ruim}"), b"x", &sessao)
            .await;
        assert!(status == 400 || status == 404, "{ruim}: {status}");
    }
    let (status, _, corpo) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), &[], &sessao)
        .await;
    assert_eq!(status, 400, "{}", String::from_utf8_lossy(&corpo));
}

/// **Cada conta tem o seu cofre**: o mesmo id em outra conta é outra imagem, e
/// uma conta não lê nem apaga a da outra.
#[tokio::test]
async fn uma_conta_nao_ve_nem_apaga_a_imagem_da_outra() {
    let (ambiente, _, ana) = com_conta().await;
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let bia = entrar(&ambiente, &bia, "PC").await;
    let (status, _, _) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), b"da ana", &ana)
        .await;
    assert_eq!(status, 200);
    let (status, _, _) = ambiente
        .pedir_binario("GET", &caminho(&id(1)), &[], &bia)
        .await;
    assert_eq!(status, 404);
    let apagar = ambiente
        .com_sessao("DELETE", &caminho(&id(1)), None, &bia)
        .await;
    assert_eq!(apagar.status, 404);
    let (status, _, _) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), b"da bia", &bia)
        .await;
    assert_eq!(status, 200);
    let (_, _, corpo) = ambiente
        .pedir_binario("GET", &caminho(&id(1)), &[], &ana)
        .await;
    assert_eq!(corpo, b"da ana");
}

/// **A cota é por conta** (25 MiB em produção; aqui, 100 bytes): passar dela
/// é 413 `cota` e nada fica; regravar o mesmo id troca o tamanho, e apagar
/// libera o espaço.
#[tokio::test]
async fn a_cota_de_imagens_e_por_conta_e_regravar_troca_o_tamanho() {
    let limites = Limites {
        bytes_de_imagens_por_conta: 100,
        ..Limites::padrao()
    };
    let (ambiente, _, sessao) = com_conta_e(limites).await;
    let (status, _, _) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), &[1; 60], &sessao)
        .await;
    assert_eq!(status, 200);
    let (status, _, corpo) = ambiente
        .pedir_binario("PUT", &caminho(&id(2)), &[2; 60], &sessao)
        .await;
    assert_eq!(status, 413);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&corpo).unwrap(),
        json!({ "erro": "cota" })
    );
    let (status, _, _) = ambiente
        .pedir_binario("GET", &caminho(&id(2)), &[], &sessao)
        .await;
    assert_eq!(status, 404, "a imagem recusada ficou");
    // O mesmo id, maior: os 60 de antes saem da conta.
    let (status, _, corpo) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), &[3; 100], &sessao)
        .await;
    assert_eq!(status, 200);
    let resposta: serde_json::Value = serde_json::from_slice(&corpo).unwrap();
    assert_eq!(resposta["usados"], json!(100));
    ambiente
        .com_sessao("DELETE", &caminho(&id(1)), None, &sessao)
        .await;
    let (status, _, _) = ambiente
        .pedir_binario("PUT", &caminho(&id(2)), &[2; 60], &sessao)
        .await;
    assert_eq!(status, 200, "apagar não liberou o espaço");
}

/// **O teto do corpo é o do cliente**: a maior imagem selada (10 MiB e o
/// envelope) passa; um byte a mais é 413 `grande_demais`, antes da rota.
#[tokio::test]
async fn o_teto_do_corpo_e_a_maior_imagem_selada() {
    let (ambiente, _, sessao) = com_conta().await;
    let teto = imagens::TETO_DA_IMAGEM_CIFRADA;
    assert_eq!(teto, 10 * 1024 * 1024 + 94);
    let (status, _, corpo) = ambiente
        .pedir_binario("PUT", &caminho(&id(1)), &vec![1; teto], &sessao)
        .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&corpo));
    let (status, _, corpo) = ambiente
        .pedir_binario("PUT", &caminho(&id(2)), &vec![1; teto + 1], &sessao)
        .await;
    assert_eq!(status, 413);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&corpo).unwrap(),
        json!({ "erro": "grande_demais" })
    );
    // As outras rotas seguem com o teto delas.
    let grande = ambiente
        .pedir_cru(
            "POST",
            "/v1/sair",
            &vec![b' '; 64 * 1024 + 1],
            Some(&sessao),
            "198.51.100.1",
        )
        .await;
    assert_eq!(grande.status, 413);
}

#[tokio::test]
async fn as_imagens_entram_no_exportar_e_somem_com_a_conta() {
    let (ambiente, pessoa, sessao) = com_conta().await;
    for (semente, tamanho) in [(1, 10), (2, 20)] {
        let (status, _, _) = ambiente
            .pedir_binario(
                "PUT",
                &caminho(&id(semente)),
                &vec![semente; tamanho],
                &sessao,
            )
            .await;
        assert_eq!(status, 200);
    }
    let exportado = ambiente
        .com_sessao("GET", "/v1/exportar", None, &sessao)
        .await;
    assert_eq!(exportado.status, 200, "{exportado:?}");
    let imagens = exportado.corpo["imagens"].as_array().unwrap();
    let mut vistas: Vec<(String, u64)> = imagens
        .iter()
        .map(|i| {
            (
                i["id"].as_str().unwrap().to_owned(),
                i["bytes"].as_u64().unwrap(),
            )
        })
        .collect();
    vistas.sort();
    let mut esperadas = vec![(id(1), 10), (id(2), 20)];
    esperadas.sort();
    assert_eq!(vistas, esperadas);
    assert!(imagens.iter().all(|i| i.get("cifrado").is_none()));

    let desafio = ambiente.desafio().await;
    let apagou = ambiente
        .com_sessao(
            "DELETE",
            "/v1/conta",
            Some(pessoa.pedido_de_apagar(&desafio)),
            &sessao,
        )
        .await;
    assert_eq!(apagou.status, 200, "{apagou:?}");
    assert_eq!(linhas_da_chave(&ambiente, &pessoa.chave_publica()), 0);
}

/// **Os limites e o CORS são os das outras rotas com sessão**: cada pedido ao
/// cofre conta no limite por IP, e a página de outra origem pode fazer o `PUT`.
#[tokio::test]
async fn o_cofre_conta_no_limite_de_sessao_e_tem_cors() {
    let limites = Limites {
        sessao_por_ip: 3,
        ..Limites::padrao()
    };
    let (ambiente, _, sessao) = com_conta_e(limites).await;
    let mut codigos = Vec::new();
    for _ in 0..4 {
        let (status, _, _) = ambiente
            .pedir_binario("GET", &caminho(&id(1)), &[], &sessao)
            .await;
        codigos.push(status);
    }
    assert_eq!(codigos, [404, 404, 404, 429]);

    let previa = ambiente
        .pedir_com(
            "OPTIONS",
            &caminho(&id(1)),
            &[],
            None,
            "198.51.100.2",
            &[("Origin", ORIGEM), ("Access-Control-Request-Method", "PUT")],
        )
        .await;
    assert_eq!(previa.status, 204);
    assert!(
        previa
            .cabecalhos
            .contains(&format!("access-control-allow-origin: {ORIGEM}")),
        "{}",
        previa.cabecalhos
    );
    assert!(previa.cabecalhos.contains("put"), "{}", previa.cabecalhos);
}
