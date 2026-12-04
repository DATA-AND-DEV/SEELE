//! `seele-frota-agente`: o agente de um host da frota. Ver
//! `seele_frota::agente` e `docs/implantar-frota.md`.

use std::sync::Arc;

use seele_frota::agente::executor::Systemd;
use seele_frota::agente::{Agente, ConfigDoAgente};

#[tokio::main]
async fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if argumentos
        .iter()
        .any(|a| a == "--ajuda" || a == "-h" || a == "--help")
    {
        println!("seele-frota-agente — o agente de um host da frota do SEELE");
        println!();
        println!("  Lê a configuração das variáveis SEELE_FROTA_* (o arquivo de ambiente");
        println!("  que o cloud-init escreve em /etc/seele-frota/agente.env) e serve o");
        println!("  HTTPS mútuo do controlador. Ver docs/implantar-frota.md.");
        return;
    }
    let config = match ConfigDoAgente::do_ambiente() {
        Ok(c) => c,
        Err(frase) => {
            eprintln!("seele-frota-agente: {frase}");
            std::process::exit(2);
        }
    };
    let escuta = config.escuta;
    let agente = match Agente::novo(config, Arc::new(Systemd::default())) {
        Ok(a) => a,
        Err(erro) => {
            eprintln!("seele-frota-agente: não subiu: {erro}");
            std::process::exit(1);
        }
    };
    let ouvinte = match tokio::net::TcpListener::bind(escuta).await {
        Ok(o) => o,
        Err(erro) => {
            eprintln!("seele-frota-agente: a porta {escuta} não abriu: {erro}");
            std::process::exit(1);
        }
    };
    println!(
        "seele-frota-agente no ar em {escuta} (alfinete {})",
        agente.alfinete().em_hex()
    );
    tokio::select! {
        resultado = Arc::clone(&agente).servir(ouvinte) => {
            if let Err(erro) = resultado {
                eprintln!("seele-frota-agente: {erro}");
                std::process::exit(1);
            }
        }
        _ = tokio::signal::ctrl_c() => {}
    }
}
