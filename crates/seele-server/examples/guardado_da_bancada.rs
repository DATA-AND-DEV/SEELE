//! **Um servidor guardado registrado num ponto de encontro, para as
//! bancadas** (ADR 0069): o servidor que um link curto acha pelo código.
//!
//!     cargo run -p seele-server --example guardado_da_bancada <ponto> [--convites] [--portaria]
//!
//! Sobe um `seeled`, em `[::]` de pilha dupla, com o banco numa pasta
//! temporária (e, com `--convites`, quatro convites de uso único nele; com
//! `--portaria`, a portaria do ADR 0030 ligada), e o registra no ponto dado
//! pelo `MORA3`, com
//! as marcas da impressão dele, como um servidor guardado se registra
//! (`Convocacao::para_servidor`). A primeira linha da saída é um JSON:
//!
//! ```json
//! {"codigo": "XXXXX-XXXXX-XXXXX-XXXXX", "impressao": "<hex64>", "porta": 54321,
//!  "convites": ["…", "…", "…", "…"]}
//! ```
//!
//! Com convites no banco, o servidor deixa de ser aberto: só entra quem leva
//! um, ou uma chave que ele já conhece. É por isso que um convite que ainda
//! entra prova que nenhum `Hello` o levou antes.
//!
//! Fecha quando a bancada fecha a entrada.
//!
//! **Não é o app**: sem escada, sem UPnP nem PCP. O ponto é o da bancada, em
//! `127.0.0.1`; o de produção é recusado pelas paredes de sempre.

#![allow(clippy::print_stdout, reason = "a saída é o contrato com a bancada")]

use std::io::Read as _;
use std::net::{Ipv6Addr, SocketAddr};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_server::alcance::encontro::{abrir, Convocacao, PeloServidor};
use seele_server::alcance::Escuta;
use seele_server::persistence::{Location, Persistence};
use seele_server::{Daemon, ServerConfig};

#[tokio::main]
async fn main() -> Result<()> {
    let mut argumentos = std::env::args().skip(1);
    let ponto = argumentos
        .next()
        .ok_or_else(|| anyhow!("uso: guardado_da_bancada <ponto> [--portaria]"))?;
    let opcoes: Vec<String> = argumentos.collect();
    let com_portaria = opcoes.iter().any(|opcao| opcao == "--portaria");
    let com_convites = opcoes.iter().any(|opcao| opcao == "--convites");
    let pasta =
        std::env::temp_dir().join(format!("seele-guardado-da-bancada-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta)?;
    let banco = Location::File(pasta.join("seele.db"));
    let convites = {
        let mut persistence = Persistence::open(&banco)?;
        if com_portaria {
            seele_server::portaria::ligar(&mut persistence, true)?;
        }
        (0..if com_convites { 4 } else { 0 })
            .map(|n| {
                seele_server::admissao::criar_convite(&mut persistence, &format!("bancada {n}"))
            })
            .collect::<Result<Vec<_>>>()?
    };
    let config = ServerConfig {
        name: "Casa da bancada".into(),
        listen: SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        database: banco,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let pelo = PeloServidor {
        ponta: daemon.ponta(),
        enc: daemon
            .mensagens_enc()
            .ok_or_else(|| anyhow!("o seeled subiu sem a caixa do ENC/3"))?,
    };
    let porta = daemon.local_addr()?.port();
    let escuta = Escuta::nova(porta, daemon.pilha());
    let impressao = daemon.fingerprint().to_owned();
    let convocacao = Convocacao::para_servidor(pelo, &impressao, escuta, ponto)
        .ok_or_else(|| anyhow!("a impressão do seeled não forma marcas"))?;
    let _encontro = abrir(&convocacao)
        .await
        .map_err(|falha| anyhow!("o seeled não se registrou no ponto: {falha:?}"))?;
    let codigo = CodigoDoServidor::da_impressao_hex(&impressao)
        .ok_or_else(|| anyhow!("a impressão do seeled não dá código"))?;
    let rodando = Arc::clone(&daemon);
    tokio::spawn(async move { rodando.run().await });
    println!(
        "{}",
        serde_json::json!({
            "codigo": codigo.to_string(),
            "impressao": impressao,
            "porta": porta,
            "convites": convites,
        })
    );

    // Até a bancada fechar o tubo.
    tokio::task::spawn_blocking(|| {
        let mut resto = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut resto);
    })
    .await?;
    daemon.shutdown();
    let _ = std::fs::remove_dir_all(&pasta);
    Ok(())
}
