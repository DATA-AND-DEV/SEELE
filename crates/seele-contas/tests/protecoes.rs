//! Os limites de tentativa, a fila de e-mail e o CORS da página.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use comum::*;
use seele_contas::{Correio, CorreioMemoria, CorreioRegistro, Limites, Mensagem};
use serde_json::json;

fn entrar_de(ip: &str, email: &str, auth: &[u8]) -> Pedido<'static> {
    Pedido {
        metodo: "POST",
        caminho: "/v1/entrar",
        corpo: Some(json!({ "email": email, "auth": b64(auth), "aparelho": "PC" })),
        sessao: None,
        ip: Box::leak(ip.to_owned().into_boxed_str()),
    }
}

#[tokio::test]
async fn erros_demais_numa_conta_trancam_a_conta_por_uma_janela_mesmo_de_ips_diferentes() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    let limite = Limites::padrao().falhas_por_conta;
    for i in 0..limite {
        let ip = format!("203.0.113.{i}");
        let resposta = ambiente
            .pedir(entrar_de(&ip, "ana@exemplo.com", &[0; 32]))
            .await;
        assert_eq!(resposta.status, 401, "tentativa {i}");
    }

    // Nem a senha certa entra enquanto a janela não passar.
    let certa = ambiente
        .pedir(entrar_de("192.0.2.200", "ana@exemplo.com", &pessoa.auth))
        .await;
    assert_eq!(certa.status, 429, "{certa:?}");
    assert_eq!(certa.erro(), "limite");

    ambiente.relogio.avancar(Limites::padrao().janela);
    let depois = ambiente
        .pedir(entrar_de("192.0.2.200", "ana@exemplo.com", &pessoa.auth))
        .await;
    assert_eq!(depois.status, 200, "{depois:?}");
}

#[tokio::test]
async fn tentativas_demais_de_um_ip_param_esse_ip_e_so_ele() {
    let mut limites = Limites::padrao();
    limites.entrar_por_ip = 3;
    let ambiente = subir_com(limites).await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    for _ in 0..3 {
        ambiente
            .pedir(entrar_de("203.0.113.9", "ninguem@exemplo.com", &[0; 32]))
            .await;
    }

    let mesmo_ip = ambiente
        .pedir(entrar_de("203.0.113.9", "ana@exemplo.com", &pessoa.auth))
        .await;
    let outro_ip = ambiente
        .pedir(entrar_de("203.0.113.10", "ana@exemplo.com", &pessoa.auth))
        .await;

    assert_eq!(mesmo_ip.status, 429);
    assert_eq!(outro_ip.status, 200);
}

#[tokio::test]
async fn os_limites_de_ip_valem_para_desafio_criar_e_sal() {
    let mut limites = Limites::padrao();
    limites.desafios_por_ip = 2;
    limites.criar_por_ip = 1;
    limites.sal_por_ip = 1;
    let ambiente = subir_com(limites).await;
    let ip = |caminho: &'static str, corpo| Pedido {
        metodo: "POST",
        caminho,
        corpo: Some(corpo),
        sessao: None,
        ip: "203.0.113.50",
    };
    assert_eq!(
        ambiente.pedir(ip("/v1/desafio", json!({}))).await.status,
        200
    );
    assert_eq!(
        ambiente.pedir(ip("/v1/desafio", json!({}))).await.status,
        200
    );
    assert_eq!(
        ambiente.pedir(ip("/v1/desafio", json!({}))).await.status,
        429
    );
    assert_ne!(
        ambiente.pedir(ip("/v1/contas", json!({}))).await.status,
        429
    );
    assert_eq!(
        ambiente.pedir(ip("/v1/contas", json!({}))).await.status,
        429
    );
    let sal = json!({ "email": "a@exemplo.com" });
    assert_eq!(ambiente.pedir(ip("/v1/sal", sal.clone())).await.status, 200);
    assert_eq!(ambiente.pedir(ip("/v1/sal", sal)).await.status, 429);
}

#[tokio::test]
async fn os_limites_sobrevivem_a_um_reinicio() {
    let ambiente = subir().await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &pessoa).await;
    for i in 0..Limites::padrao().falhas_por_conta {
        ambiente
            .pedir(entrar_de(
                &format!("203.0.113.{i}"),
                "ana@exemplo.com",
                &[0; 32],
            ))
            .await;
    }
    let reaberto = seele_contas::Servico::abrir(
        ambiente.servico.config().clone(),
        Arc::new(CorreioMemoria::default()),
        ambiente.relogio.clone(),
    )
    .unwrap();
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endereco = ouvinte.local_addr().unwrap();
    tokio::spawn(seele_contas::servir(ouvinte, reaberto.clone()));
    let segundo = Ambiente {
        endereco,
        servico: reaberto,
        correio: CorreioMemoria::default(),
        relogio: ambiente.relogio.clone(),
        _pasta: tempfile::tempdir().unwrap(),
    };

    let certa = segundo
        .pedir(entrar_de("192.0.2.200", "ana@exemplo.com", &pessoa.auth))
        .await;

    assert_eq!(certa.status, 429);
}

/// Um correio que falha as primeiras `falhas` vezes.
struct Instavel {
    falhas: AtomicU32,
    memoria: CorreioMemoria,
}

impl Correio for Instavel {
    fn enviar<'a>(&'a self, mensagem: &'a Mensagem) -> seele_contas::Entrega<'a> {
        Box::pin(async move {
            if self
                .falhas
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return Err("SMTP fora do ar".to_owned());
            }
            self.memoria.enviar(mensagem).await
        })
    }
}

#[tokio::test]
async fn um_email_que_falha_fica_na_fila_e_vai_depois() {
    let memoria = CorreioMemoria::default();
    let instavel = Arc::new(Instavel {
        falhas: AtomicU32::new(2),
        memoria: memoria.clone(),
    });
    let ambiente = subir_completo(Limites::padrao(), instavel, memoria.clone()).await;
    let pessoa = Pessoa::nova(7, "ana@exemplo.com");
    let desafio = ambiente.desafio().await;
    ambiente
        .post("/v1/contas", pessoa.pedido_de_criar(&desafio))
        .await;

    assert!(ambiente.emails().await.is_empty(), "primeira falha");
    // A segunda tentativa só depois da espera.
    assert!(ambiente.emails().await.is_empty(), "ainda esperando");
    ambiente.relogio.avancar(60);
    assert!(ambiente.emails().await.is_empty(), "segunda falha");
    ambiente.relogio.avancar(120);
    let emails = ambiente.emails().await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].corpo.contains("/confirmar?token="));
    // E não vai duas vezes.
    ambiente.relogio.avancar(3600);
    assert_eq!(ambiente.emails().await.len(), 1);
}

#[tokio::test]
async fn o_modo_registrar_escreve_a_mensagem_no_arquivo() {
    let pasta = tempfile::tempdir().unwrap();
    let arquivo = pasta.path().join("correio.log");
    let registro = CorreioRegistro::no_arquivo(arquivo.clone());
    let mensagem = Mensagem {
        para: "ana@exemplo.com".to_owned(),
        assunto: "Olá".to_owned(),
        corpo: "Confirme: https://contas.exemplo/confirmar?token=abc".to_owned(),
        html: Some("<p>Confirme</p>".to_owned()),
    };

    registro.enviar(&mensagem).await.unwrap();
    registro.enviar(&mensagem).await.unwrap();

    let texto = std::fs::read_to_string(arquivo).unwrap();
    assert_eq!(texto.matches("Para: ana@exemplo.com").count(), 2);
    // O texto puro legível, com o link inteiro para copiar…
    assert!(texto.contains("Confirme: https://contas.exemplo/confirmar?token=abc\n"));
    // …e a mensagem MIME inteira, como iria para o SMTP.
    assert_eq!(
        texto.matches("From: SEELE <contas@seele.sh>\r\n").count(),
        2
    );
    assert_eq!(texto.matches("Reply-To: contact@seele.sh\r\n").count(), 2);
    assert_eq!(
        texto
            .matches("Content-Type: multipart/alternative; boundary=")
            .count(),
        2
    );
    assert_eq!(
        texto
            .matches("Content-Type: text/html; charset=utf-8")
            .count(),
        2
    );
    assert_eq!(texto.matches("--- fim ---").count(), 2);

    // O remetente do registro segue o `--smtp-remetente`.
    let outro = pasta.path().join("outro.log");
    CorreioRegistro::no_arquivo(outro.clone())
        .com_remetente("contas@seele.exemplo", None)
        .unwrap()
        .enviar(&mensagem)
        .await
        .unwrap();
    let texto = std::fs::read_to_string(outro).unwrap();
    assert!(texto.contains("From: SEELE <contas@seele.exemplo>\r\n"));
    assert!(!texto.contains("Reply-To"));
}

#[tokio::test]
async fn a_pagina_da_origem_configurada_pode_chamar_a_api() {
    let ambiente = subir().await;

    let previa = ambiente
        .pedir_com(
            "OPTIONS",
            "/v1/entrar",
            b"",
            None,
            "198.51.100.1",
            &[
                ("Origin", ORIGEM),
                ("Access-Control-Request-Method", "POST"),
                (
                    "Access-Control-Request-Headers",
                    "authorization, content-type",
                ),
            ],
        )
        .await;
    let pedido = ambiente
        .pedir_com(
            "POST",
            "/v1/sal",
            br#"{"email":"a@exemplo.com"}"#,
            None,
            "198.51.100.1",
            &[("Origin", ORIGEM)],
        )
        .await;

    assert_eq!(previa.status, 204, "{previa:?}");
    let h = &previa.cabecalhos;
    assert!(
        h.contains(&format!("access-control-allow-origin: {ORIGEM}")),
        "{h}"
    );
    assert!(
        h.contains("access-control-allow-headers:") && h.contains("authorization"),
        "{h}"
    );
    assert!(
        h.contains("access-control-allow-methods:") && h.contains("delete"),
        "{h}"
    );
    assert_eq!(pedido.status, 200);
    assert!(pedido
        .cabecalhos
        .contains(&format!("access-control-allow-origin: {ORIGEM}")));
    assert!(pedido.cabecalhos.contains("vary: origin"));
}

#[tokio::test]
async fn outra_origem_nao_ganha_cors() {
    let ambiente = subir().await;
    let previa = ambiente
        .pedir_com(
            "OPTIONS",
            "/v1/entrar",
            b"",
            None,
            "198.51.100.1",
            &[
                ("Origin", "https://malvado.exemplo"),
                ("Access-Control-Request-Method", "POST"),
            ],
        )
        .await;
    let pedido = ambiente
        .pedir_com(
            "POST",
            "/v1/sal",
            br#"{"email":"a@exemplo.com"}"#,
            None,
            "198.51.100.1",
            &[("Origin", "https://malvado.exemplo")],
        )
        .await;
    assert!(!previa.cabecalhos.contains("access-control-allow-origin"));
    assert!(!pedido.cabecalhos.contains("access-control-allow-origin"));
}

/// Os cabeçalhos e o corpo crus de um pedido HTTP/1.1 ao serviço.
async fn cru(endereco: std::net::SocketAddr, pedido: &[u8]) -> (String, Vec<u8>) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut conexao = tokio::net::TcpStream::connect(endereco).await.unwrap();
    conexao.write_all(pedido).await.unwrap();
    let mut bruto = Vec::new();
    conexao.read_to_end(&mut bruto).await.unwrap();
    let fim = bruto.windows(4).position(|j| j == b"\r\n\r\n").unwrap();
    let cabeca = String::from_utf8(bruto[..fim].to_vec())
        .unwrap()
        .to_lowercase();
    (cabeca, bruto[fim + 4..].to_vec())
}

/// O `HEAD` da Chama responde igual ao `GET`, sem corpo: há proxy de imagem
/// e verificador de link que perguntam antes de baixar, e um 404 ali faz a
/// imagem parecer quebrada.
#[tokio::test]
async fn o_head_da_chama_responde_como_o_get_sem_corpo() {
    let ambiente = subir().await;
    let (cabeca_get, corpo_get) = cru(
        ambiente.endereco,
        b"GET /email/chama@2x.png HTTP/1.1\r\nHost: contas.exemplo\r\nConnection: close\r\n\r\n",
    )
    .await;
    let (cabeca, corpo) = cru(
        ambiente.endereco,
        b"HEAD /email/chama@2x.png HTTP/1.1\r\nHost: contas.exemplo\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(cabeca.starts_with("http/1.1 200"), "{cabeca}");
    assert!(cabeca.contains("content-type: image/png"), "{cabeca}");
    assert!(cabeca.contains("cache-control: public, max-age=31536000, immutable"));
    assert!(cabeca.contains("x-content-type-options: nosniff"));
    let tamanho = include_bytes!("../src/correio/modelos/chama@2x.png").len();
    assert!(
        cabeca.contains(&format!("content-length: {tamanho}")),
        "o HEAD não disse o tamanho do PNG: {cabeca}"
    );
    assert!(
        corpo.is_empty(),
        "o HEAD mandou {} bytes de corpo",
        corpo.len()
    );
    // As mesmas linhas de cabeçalho do GET, menos a data.
    let sem_data = |cabeca: &str| {
        cabeca
            .lines()
            .filter(|linha| !linha.starts_with("date:"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(sem_data(&cabeca), sem_data(&cabeca_get));
    assert_eq!(corpo_get.len(), tamanho);

    // E o HEAD do que não existe continua 404.
    let (outro, _) = cru(
        ambiente.endereco,
        b"HEAD /email/outra.png HTTP/1.1\r\nHost: contas.exemplo\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(outro.starts_with("http/1.1 404"), "{outro}");
}

#[tokio::test]
async fn a_chama_do_email_sai_do_proprio_servico_com_cache_longo() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let ambiente = subir().await;

    let mut conexao = tokio::net::TcpStream::connect(ambiente.endereco)
        .await
        .unwrap();
    conexao
        .write_all(b"GET /email/chama@2x.png HTTP/1.1\r\nHost: contas.exemplo\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut bruto = Vec::new();
    conexao.read_to_end(&mut bruto).await.unwrap();
    let fim = bruto.windows(4).position(|j| j == b"\r\n\r\n").unwrap();
    let cabeca = String::from_utf8(bruto[..fim].to_vec())
        .unwrap()
        .to_lowercase();
    let corpo = &bruto[fim + 4..];

    assert!(cabeca.starts_with("http/1.1 200"), "{cabeca}");
    assert!(cabeca.contains("content-type: image/png"));
    assert!(cabeca.contains("cache-control: public, max-age=31536000, immutable"));
    assert!(cabeca.contains("x-content-type-options: nosniff"));
    assert!(!cabeca.contains("set-cookie"));
    // O PNG da Chama, 128 × 128, igual ao do protótipo.
    assert_eq!(&corpo[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&corpo[16..24], &[0, 0, 0, 128, 0, 0, 0, 128]);
    assert_eq!(corpo, include_bytes!("../src/correio/modelos/chama@2x.png"));

    // A API continua sem cache, e outro caminho em /email/ não existe.
    let api = ambiente.post("/v1/desafio", json!({})).await;
    assert!(api.cabecalhos.contains("cache-control: no-store"));
    let outro = ambiente
        .pedir_com("GET", "/email/outra.png", b"", None, "198.51.100.1", &[])
        .await;
    assert_eq!(outro.status, 404);
}
