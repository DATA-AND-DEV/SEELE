//! O modo de serviço de ponta a ponta: o `POST /v1/turn` com a credencial
//! Premium, e a alocação de verdade com a credencial TURN que ele emite.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use std::sync::Arc;
use std::time::Duration;

use comum::*;
use ed25519_dalek::SigningKey;
use seele_proto::credencial_premium::{CredencialPremium, Direitos};
use seele_repasse::servico::{self, ConfigDoServico, Servico};
use seele_repasse::{Config, Repasse};

const CHAVE_DO_SERVICO: [u8; 32] = [9; 32];

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn credencial(conta: [u8; 32], chamadas: bool) -> String {
    CredencialPremium::nova(
        conta,
        Direitos {
            servidores_na_vps: 0,
            chamadas_pela_vps: chamadas,
            nomes: 0,
        },
        agora(),
    )
    .emitir(&SigningKey::from_bytes(&CHAVE_DO_SERVICO))
}

/// Sobe o repasse e o HTTP do serviço; devolve a URL e o serviço.
async fn subir(ajustar: impl FnOnce(&mut Config, &mut ConfigDoServico)) -> (String, Arc<Servico>) {
    let mut c = Config::nova("127.0.0.1:0".parse().unwrap());
    let chave = SigningKey::from_bytes(&CHAVE_DO_SERVICO)
        .verifying_key()
        .to_bytes();
    let mut s = ConfigDoServico::nova(chave);
    s.atras_de_proxy = false;
    s.aceitar_destino_local = true;
    c.teto_por_conta = Some(1_000_000);
    ajustar(&mut c, &mut s);
    let servico = Arc::new(Servico::novo(s, vec![Repasse::subir(c).unwrap()]));
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/turn", ouvinte.local_addr().unwrap());
    tokio::spawn(servico::servir(Arc::clone(&servico), ouvinte));
    (url, servico)
}

/// Um `POST` cru em HTTP/1.1, sem cliente HTTP: o `reqwest` do workspace
/// vem sem provedor de TLS quando a frota entra na mesma compilação.
async fn pedir(url: &str, autorizacao: Option<&str>, destino: &str) -> (u16, serde_json::Value) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let resto = url.strip_prefix("http://").unwrap();
    let (endereco, caminho) = resto.split_at(resto.find('/').unwrap());
    let corpo = serde_json::json!({ "destino": destino }).to_string();
    let cabecalho = autorizacao
        .map(|a| format!("Authorization: {a}\r\n"))
        .unwrap_or_default();
    let pedido = format!(
        "POST {caminho} HTTP/1.1\r\nHost: {endereco}\r\n{cabecalho}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );
    let mut conexao = tokio::net::TcpStream::connect(endereco).await.unwrap();
    conexao.write_all(pedido.as_bytes()).await.unwrap();
    let mut resposta = Vec::new();
    conexao.read_to_end(&mut resposta).await.unwrap();
    let resposta = String::from_utf8(resposta).unwrap();
    let status = resposta[9..12].parse().unwrap();
    let (_, corpo) = resposta.split_once("\r\n\r\n").unwrap();
    (
        status,
        serde_json::from_str(corpo).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn emite_para_quem_tem_o_direito_e_a_ligacao_passa_contando_na_conta() {
    let (url, servico) = subir(|_, _| {}).await;
    let conta = [4; 32];
    let cabecalho = format!("SEELE-Premium {}", credencial(conta, true));
    let (status, corpo) = pedir(&url, Some(&cabecalho), "127.0.0.1").await;
    assert_eq!(status, 200, "{corpo}");
    let endereco: std::net::SocketAddr = corpo["endereco"].as_str().unwrap().parse().unwrap();
    assert_eq!(endereco, servico.alcas()[0].endereco_anunciado());
    assert!(corpo["vale_ate"].as_u64().unwrap() > agora());
    let cred = (
        corpo["usuario"].as_str().unwrap().to_owned(),
        corpo["senha"].as_str().unwrap().to_owned(),
    );
    // Uma ligação de verdade, entre dois soquetes da máquina.
    let resultado = tokio::task::spawn_blocking(move || {
        let par = soquete();
        let mut cliente = Cliente::novo(soquete(), endereco, &cred);
        cliente.alocar().expect("a credencial do serviço aloca");
        let destino = par.local_addr().unwrap();
        cliente.ligar_canal(0x4000, destino).sucesso();
        cliente.enviar_canal(0x4000, &[1u8; 100]);
        receber(&par, Duration::from_secs(2)).is_some()
    })
    .await
    .unwrap();
    assert!(resultado, "os dados passaram");
    let uso = servico.alcas()[0].uso_por_conta();
    assert!(uso[&conta] > 0, "contou na conta de quem pediu");
}

#[tokio::test(flavor = "multi_thread")]
async fn recusas() {
    let (url, _) = subir(|_, s| s.pedidos_por_minuto = 3).await;
    let com = |c: &str| format!("SEELE-Premium {c}");
    // Sem o direito às chamadas pela VPS.
    let (status, corpo) = pedir(&url, Some(&com(&credencial([1; 32], false))), "127.0.0.1").await;
    assert_eq!((status, corpo["erro"].as_str()), (403, Some("sem_direito")));
    // Sem cabeçalho, outro esquema, credencial forjada.
    assert_eq!(pedir(&url, None, "127.0.0.1").await.0, 401);
    let bearer = format!("Bearer {}", credencial([1; 32], true));
    assert_eq!(pedir(&url, Some(&bearer), "127.0.0.1").await.0, 401);
    let forjada = CredencialPremium::nova(
        [1; 32],
        Direitos {
            servidores_na_vps: 0,
            chamadas_pela_vps: true,
            nomes: 0,
        },
        agora(),
    )
    .emitir(&SigningKey::from_bytes(&[8; 32]));
    let (status, corpo) = pedir(&url, Some(&com(&forjada)), "127.0.0.1").await;
    assert_eq!(
        (status, corpo["erro"].as_str()),
        (401, Some("credencial_invalida"))
    );
    // Destino torto, ou de outra família.
    let boa = com(&credencial([2; 32], true));
    let (status, corpo) = pedir(&url, Some(&boa), "não é ip").await;
    assert_eq!(
        (status, corpo["erro"].as_str()),
        (400, Some("destino_invalido"))
    );
    assert_eq!(pedir(&url, Some(&boa), "::1").await.0, 400);
    // A mesma conta, depressa demais: 3 por minuto (os recusados pelo
    // destino não contam).
    for _ in 0..3 {
        assert_eq!(pedir(&url, Some(&boa), "127.0.0.1").await.0, 200);
    }
    let (status, corpo) = pedir(&url, Some(&boa), "127.0.0.1").await;
    assert_eq!((status, corpo["erro"].as_str()), (429, Some("devagar")));
}

#[tokio::test(flavor = "multi_thread")]
async fn destino_local_e_cota_de_banda() {
    let conta = [3; 32];
    let (url, _) = subir(|c, s| {
        s.aceitar_destino_local = false;
        c.teto_por_conta = Some(10);
        c.usado_por_conta.insert(conta, 10);
    })
    .await;
    let cabecalho = format!("SEELE-Premium {}", credencial([5; 32], true));
    // Para dentro da rede da VPS, nunca.
    for local in ["10.0.0.1", "192.168.1.1", "169.254.169.254", "127.0.0.1"] {
        let (status, corpo) = pedir(&url, Some(&cabecalho), local).await;
        assert_eq!(
            (status, corpo["erro"].as_str()),
            (400, Some("destino_invalido")),
            "{local}"
        );
    }
    // A conta no teto do mês não ganha credencial nova.
    let cabecalho = format!("SEELE-Premium {}", credencial(conta, true));
    let (status, corpo) = pedir(&url, Some(&cabecalho), "8.8.8.8").await;
    assert_eq!(
        (status, corpo["erro"].as_str()),
        (403, Some("cota_de_banda"))
    );
}
