//! O importador do lado do app: a guarda do token, o aceite, o estado e o
//! `buscar` preso às origens, contra um servidor HTTP de mentira em
//! `127.0.0.1` (a única troca de esquema está em `Politica::de_teste`, que só
//! existe em `cfg(test)`).

use super::*;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const TOKEN: &str = "MTIzNDU2Nzg5.token-de-mentira.abcdefghijklmnop";

fn provedor() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

// ---- a chave ----

#[test]
fn o_debug_da_chave_nao_mostra_o_valor() {
    let chave = Chave::nova(TOKEN.to_owned()).expect("chave boa");
    let impresso = format!("{chave:?} {:?}", Some(&chave));
    assert!(!impresso.contains(TOKEN), "{impresso}");
    assert!(!impresso.contains("token-de-mentira"), "{impresso}");
}

#[test]
fn a_chave_que_quebraria_o_cabecalho_e_recusada() {
    for ruim in [
        "",
        "com espaço",
        "com\nquebra",
        "com\rretorno",
        "acentuação",
    ] {
        assert_eq!(
            Chave::nova(ruim.to_owned()).err(),
            Some("valor-invalido"),
            "{ruim:?}"
        );
    }
    assert!(Chave::nova("x".repeat(TETO_DO_VALOR_DA_CHAVE + 1)).is_err());
    assert!(Chave::nova("x".repeat(TETO_DO_VALOR_DA_CHAVE)).is_ok());
}

#[test]
fn a_chave_vai_a_um_arquivo_so_do_dono_e_volta_igual() {
    let config = tempfile::tempdir().expect("pasta");
    let pasta = pasta_do_mod(config.path(), "seele/importar-do-discord").expect("pasta do mod");
    assert!(pasta.ends_with("importar/seele_importar-do-discord"));
    assert_eq!(tem_chave(&pasta, "discord"), Ok(false));
    assert_eq!(ler_chave(&pasta, "discord").err(), Some("sem-chave"));

    let chave = Chave::nova(TOKEN.to_owned()).expect("chave");
    guardar_chave(&pasta, "discord", &chave).expect("guardou");
    assert_eq!(tem_chave(&pasta, "discord"), Ok(true));
    assert_eq!(ler_chave(&pasta, "discord").expect("lida"), chave);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let modo =
            |p: &std::path::Path| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
        assert_eq!(modo(&pasta.join("discord.chave")), 0o600);
        assert_eq!(modo(&pasta), 0o700);
    }
    // Sem parcial esquecido ao lado.
    let nomes: Vec<_> = std::fs::read_dir(&pasta)
        .expect("lista")
        .map(|e| e.expect("entrada").file_name())
        .collect();
    assert_eq!(nomes, vec![std::ffi::OsString::from("discord.chave")]);

    esquecer_chave(&pasta, "discord").expect("esqueceu");
    esquecer_chave(&pasta, "discord").expect("esquecer de novo não é erro");
    assert_eq!(tem_chave(&pasta, "discord"), Ok(false));
}

#[test]
fn o_nome_da_chave_nao_escapa_da_pasta() {
    let config = tempfile::tempdir().expect("pasta");
    let pasta = pasta_do_mod(config.path(), "seele/importar").expect("pasta do mod");
    let chave = Chave::nova(TOKEN.to_owned()).expect("chave");
    for ruim in [
        "",
        "../fora",
        "a/b",
        "Maiuscula",
        "com.ponto",
        &"a".repeat(33),
    ] {
        assert_eq!(
            guardar_chave(&pasta, ruim, &chave),
            Err("valor-invalido"),
            "{ruim:?}"
        );
        assert_eq!(tem_chave(&pasta, ruim), Err("valor-invalido"), "{ruim:?}");
    }
    for ruim in ["", "..", ".escondido", "a\\b", "a b"] {
        assert_eq!(
            pasta_do_mod(config.path(), ruim),
            Err("valor-invalido"),
            "{ruim:?}"
        );
    }
}

// ---- o aceite ----

#[test]
fn o_aceite_e_do_pacote_e_do_servidor() {
    let config = tempfile::tempdir().expect("pasta");
    let pasta = pasta_do_mod(config.path(), "seele/importar").expect("pasta do mod");
    let servidor = nome_do_servidor("impressao-do-servidor-a");
    let outro_servidor = nome_do_servidor("impressao-do-servidor-b");
    assert_eq!(servidor.len(), 16);
    assert_ne!(servidor, outro_servidor);
    let hash = "a".repeat(64);
    let outro_hash = "b".repeat(64);

    assert!(!aceito(&pasta, &servidor, &hash));
    assert_eq!(decidir_aceite(&pasta, &servidor, &hash, true), Ok(true));
    assert!(aceito(&pasta, &servidor, &hash));
    // Outra versão do pacote, ou outro servidor, pede de novo.
    assert!(!aceito(&pasta, &servidor, &outro_hash));
    assert!(!aceito(&pasta, &outro_servidor, &hash));

    assert_eq!(decidir_aceite(&pasta, &servidor, &hash, false), Ok(false));
    assert!(!aceito(&pasta, &servidor, &hash));
    assert_eq!(decidir_aceite(&pasta, &servidor, &hash, false), Ok(false));
    assert_eq!(
        decidir_aceite(&pasta, &servidor, "curto", true),
        Err("valor-invalido")
    );
}

// ---- o estado ----

#[test]
fn o_estado_e_por_chave_com_os_tetos() {
    let config = tempfile::tempdir().expect("pasta");
    let pasta = pasta_do_mod(config.path(), "seele/importar").expect("pasta do mod");
    let servidor = nome_do_servidor("impressao");

    assert_eq!(ler_estado(&pasta, &servidor, "canal-123"), Ok(None));
    gravar_estado(&pasta, &servidor, "canal-123", "{\"antes\":\"999\"}").expect("gravou");
    assert_eq!(
        ler_estado(&pasta, &servidor, "canal-123"),
        Ok(Some("{\"antes\":\"999\"}".to_owned()))
    );
    // Outro servidor não vê.
    assert_eq!(
        ler_estado(&pasta, &nome_do_servidor("outro"), "canal-123"),
        Ok(None)
    );

    assert_eq!(
        gravar_estado(&pasta, &servidor, "grande", &"x".repeat(TETO_DO_ESTADO + 1)),
        Err("grande-demais")
    );
    gravar_estado(&pasta, &servidor, "no-teto", &"x".repeat(TETO_DO_ESTADO)).expect("cabe");
    for ruim in ["", "../fora", "Maiuscula", &"a".repeat(65)] {
        assert_eq!(
            gravar_estado(&pasta, &servidor, ruim, "x"),
            Err("valor-invalido"),
            "{ruim:?}"
        );
        assert_eq!(
            ler_estado(&pasta, &servidor, ruim),
            Err("valor-invalido"),
            "{ruim:?}"
        );
    }
}

#[test]
fn a_chave_de_estado_numero_4097_e_recusada_e_reescrever_passa() {
    let config = tempfile::tempdir().expect("pasta");
    let pasta = pasta_do_mod(config.path(), "seele/importar").expect("pasta do mod");
    let servidor = nome_do_servidor("impressao");
    let dentro = pasta.join("estado").join(&servidor);
    std::fs::create_dir_all(&dentro).expect("pasta do estado");
    // Encher direto no disco: 4096 `fsync`s seriam o teste mais lento da suíte.
    for n in 0..MAX_CHAVES_DE_ESTADO {
        std::fs::write(dentro.join(format!("k{n}.txt")), "x").expect("chave");
    }
    assert_eq!(
        gravar_estado(&pasta, &servidor, "mais-uma", "x"),
        Err("grande-demais")
    );
    gravar_estado(&pasta, &servidor, "k7", "reescrita").expect("reescrever não conta");
    assert_eq!(
        ler_estado(&pasta, &servidor, "k7"),
        Ok(Some("reescrita".to_owned()))
    );
}

// ---- a política ----

fn url(texto: &str) -> reqwest::Url {
    reqwest::Url::parse(texto).expect("url")
}

#[test]
fn a_politica_de_producao_so_aceita_https_nas_origens() {
    let politica = Politica::das_origens(vec![
        "discord.com".to_owned(),
        "cdn.discordapp.com".to_owned(),
    ]);
    assert!(politica.permite(&url("https://discord.com/api/v10/guilds/1")));
    assert!(politica.permite(&url("https://cdn.discordapp.com/avatars/1/a.png?size=64")));
    for fora in [
        "http://discord.com/api/v10/guilds/1",
        "https://evil.com/discord.com",
        "https://discord.com.evil.com/x",
        "https://sub.discord.com/x",
        "https://user:senha@discord.com/x",
        "http://127.0.0.1:8080/api",
        "https://127.0.0.1/api",
        "file:///etc/passwd",
    ] {
        assert!(!politica.permite(&url(fora)), "{fora}");
    }
}

// ---- buscar, contra um servidor de mentira ----

/// Um servidor HTTP/1.1 mínimo em `127.0.0.1`: responde pelo caminho e guarda
/// os pedidos que recebeu (a linha e os cabeçalhos).
struct Mentira {
    porta: u16,
    pedidos: Arc<Mutex<Vec<String>>>,
}

async fn servidor_de_mentira() -> Mentira {
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("porta");
    let porta = ouvinte.local_addr().expect("endereço").port();
    let pedidos = Arc::new(Mutex::new(Vec::new()));
    let guardados = Arc::clone(&pedidos);
    tokio::spawn(async move {
        loop {
            let Ok((mut fluxo, _)) = ouvinte.accept().await else {
                return;
            };
            let guardados = Arc::clone(&guardados);
            tokio::spawn(async move {
                let mut lido = Vec::new();
                let mut pedaco = [0u8; 4096];
                while !lido.windows(4).any(|j| j == b"\r\n\r\n") {
                    match fluxo.read(&mut pedaco).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => lido.extend_from_slice(pedaco.get(..n).unwrap_or_default()),
                    }
                }
                let pedido = String::from_utf8_lossy(&lido).into_owned();
                let caminho = pedido.split_whitespace().nth(1).unwrap_or("/").to_owned();
                guardados.lock().expect("pedidos").push(pedido);
                let (status, extras, corpo): (&str, String, Vec<u8>) = match caminho.as_str() {
                    "/api/pagina" => (
                        "200 OK",
                        "x-ratelimit-remaining: 4\r\nx-ratelimit-reset-after: 1.5\r\n".to_owned(),
                        b"[{\"id\":\"1\"}]".to_vec(),
                    ),
                    "/api/limite" => (
                        "429 Too Many Requests",
                        "retry-after: 2.25\r\nx-ratelimit-global: true\r\n".to_owned(),
                        b"{\"retry_after\":2.25}".to_vec(),
                    ),
                    "/api/grande" => (
                        "200 OK",
                        String::new(),
                        vec![b'x'; TETO_DO_CORPO_AO_MOD + 1],
                    ),
                    "/api/fora" => (
                        "302 Found",
                        format!("location: http://localhost:{porta}/api/pagina\r\n"),
                        Vec::new(),
                    ),
                    "/api/dentro" => (
                        "302 Found",
                        "location: /api/pagina\r\n".to_owned(),
                        Vec::new(),
                    ),
                    "/figura?size=64" => ("200 OK", String::new(), vec![0u8; 9 * 1024]),
                    "/figura?size=32" => ("200 OK", String::new(), png(32, 32)),
                    "/sem-figura?size=64" | "/sem-figura?size=32" => {
                        ("200 OK", String::new(), b"<html>".to_vec())
                    }
                    _ => ("404 Not Found", String::new(), Vec::new()),
                };
                let cabeca = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n{extras}\r\n",
                    corpo.len()
                );
                let _ = fluxo.write_all(cabeca.as_bytes()).await;
                let _ = fluxo.write_all(&corpo).await;
                let _ = fluxo.shutdown().await;
            });
        }
    });
    Mentira { porta, pedidos }
}

/// Um PNG que só tem o que a regra do ícone lê: a assinatura e o `IHDR`.
fn png(largura: u32, altura: u32) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&largura.to_be_bytes());
    bytes.extend_from_slice(&altura.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn politica_local() -> Politica {
    Politica::de_teste(vec!["127.0.0.1".to_owned()])
}

#[tokio::test]
async fn buscar_leva_a_chave_no_cabecalho_e_devolve_a_taxa() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let chave = Chave::nova(TOKEN.to_owned()).expect("chave");
    let resposta = buscar(
        &politica_local(),
        &format!("http://127.0.0.1:{}/api/pagina", mentira.porta),
        Some((&chave, "Bot")),
    )
    .await
    .expect("buscou");
    assert_eq!(resposta.status, 200);
    assert_eq!(resposta.corpo, "[{\"id\":\"1\"}]");
    assert_eq!(resposta.restantes, Some(4));
    assert_eq!(resposta.reinicia_em, Some(1.5));
    assert_eq!(resposta.retry_after, None);
    assert!(!resposta.global);
    let pedidos = mentira.pedidos.lock().expect("pedidos").clone();
    let pedido = pedidos.first().expect("um pedido").to_ascii_lowercase();
    assert!(pedido.starts_with("get /api/pagina "), "{pedido}");
    assert!(pedido.contains(&format!(
        "authorization: bot {}",
        TOKEN.to_ascii_lowercase()
    )));
    // O que o MOD recebe, em JSON, não tem a chave.
    let json = serde_json::to_string(&resposta).expect("json");
    assert!(!json.contains(TOKEN));
    assert!(
        json.contains("\"retryAfter\":null") && json.contains("\"reiniciaEm\":1.5"),
        "{json}"
    );
}

#[tokio::test]
async fn buscar_sem_chave_nao_manda_authorization_e_le_o_429() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let resposta = buscar(
        &politica_local(),
        &format!("http://127.0.0.1:{}/api/limite", mentira.porta),
        None,
    )
    .await
    .expect("buscou");
    assert_eq!(resposta.status, 429);
    assert_eq!(resposta.retry_after, Some(2.25));
    assert!(resposta.global);
    let pedidos = mentira.pedidos.lock().expect("pedidos").clone();
    assert!(!pedidos
        .concat()
        .to_ascii_lowercase()
        .contains("authorization"));
}

#[tokio::test]
async fn buscar_fora_das_origens_nem_sai() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let chave = Chave::nova(TOKEN.to_owned()).expect("chave");
    let so_discord = Politica::de_teste(vec!["discord.com".to_owned()]);
    for (politica, endereco) in [
        (
            &so_discord,
            format!("http://127.0.0.1:{}/api/pagina", mentira.porta),
        ),
        (
            &politica_local(),
            format!("http://localhost:{}/api/pagina", mentira.porta),
        ),
        (&politica_local(), "não é url".to_owned()),
    ] {
        assert_eq!(
            buscar(politica, &endereco, Some((&chave, "Bot")))
                .await
                .err(),
            Some("fora-das-origens"),
            "{endereco}"
        );
    }
    assert!(mentira.pedidos.lock().expect("pedidos").is_empty());
}

#[tokio::test]
async fn o_redirecionamento_fica_nas_origens() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let fora = buscar(
        &politica_local(),
        &format!("http://127.0.0.1:{}/api/fora", mentira.porta),
        None,
    )
    .await;
    assert_eq!(fora.err(), Some("fora-das-origens"));
    let dentro = buscar(
        &politica_local(),
        &format!("http://127.0.0.1:{}/api/dentro", mentira.porta),
        None,
    )
    .await
    .expect("seguiu dentro das origens");
    assert_eq!(dentro.status, 200);
}

#[tokio::test]
async fn o_corpo_acima_de_192_kib_e_grande_demais() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let grande = buscar(
        &politica_local(),
        &format!("http://127.0.0.1:{}/api/grande", mentira.porta),
        None,
    )
    .await;
    assert_eq!(grande.err(), Some("grande-demais"));
}

#[tokio::test]
async fn um_esquema_que_nao_e_bot_nem_bearer_e_recusado() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let chave = Chave::nova(TOKEN.to_owned()).expect("chave");
    let endereco = format!("http://127.0.0.1:{}/api/pagina", mentira.porta);
    assert_eq!(
        buscar(&politica_local(), &endereco, Some((&chave, "Basic")))
            .await
            .err(),
        Some("valor-invalido")
    );
    buscar(&politica_local(), &endereco, Some((&chave, "Bearer")))
        .await
        .expect("Bearer passa");
}

#[tokio::test]
async fn a_figura_cai_para_32_e_a_que_nao_serve_fica_de_fora() {
    provedor();
    let mentira = servidor_de_mentira().await;
    let figura = baixar_figura(
        &politica_local(),
        &format!("http://127.0.0.1:{}/figura?size=1024", mentira.porta),
    )
    .await;
    assert_eq!(figura, Some(png(32, 32)));
    let sem = baixar_figura(
        &politica_local(),
        &format!("http://127.0.0.1:{}/sem-figura", mentira.porta),
    )
    .await;
    assert_eq!(sem, None);
    let pedidos = mentira.pedidos.lock().expect("pedidos").clone();
    assert!(pedidos
        .iter()
        .any(|p| p.starts_with("GET /figura?size=64 ")));
    assert!(pedidos
        .iter()
        .any(|p| p.starts_with("GET /figura?size=32 ")));
}

// ---- o que o MOD manda ----

#[test]
fn as_permissoes_sao_as_do_produto_pelo_nome() {
    assert_eq!(
        permissoes(&["ReadChannel".to_owned(), "WriteChannel".to_owned()]).map(|v| v.len()),
        Ok(2)
    );
    assert_eq!(
        permissoes(&["Voar".to_owned()]).err(),
        Some("valor-invalido")
    );
    assert_eq!(permissoes(&[]).map(|v| v.len()), Ok(0));
}

#[test]
fn a_mensagem_do_mod_vem_em_camel_case() {
    let lida: MensagemDoMod = serde_json::from_str(
        r#"{"origem":"discord:msg:1","autor":7,"emSegundos":1700000000,"corpo":"oi","cita":null}"#,
    )
    .expect("lida");
    let fio = lida.no_fio();
    assert_eq!(fio.autor.0, 7);
    assert_eq!(fio.em_segundos, 1_700_000_000);
    assert!(serde_json::from_str::<MensagemDoMod>(
        r#"{"origem":"x","autor":7,"emSegundos":1,"corpo":"oi","extra":1}"#
    )
    .is_err());
}
