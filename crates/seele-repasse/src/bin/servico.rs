//! `seele-repasse-servico`: o repasse do SEELE para as chamadas pessoais do
//! Premium. Ver `seele_repasse::servico` e `docs/implantar-frota.md`.
//!
//! O uso por conta é gravado a cada minuto em `--uso` (JSON) e zerado na
//! virada do mês (UTC), como o contador do mês do repasse inteiro.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use seele_repasse::servico::{self, ConfigDoServico, Servico};
use seele_repasse::{Config, Conta, Repasse};

fn sair(frase: &str) -> ! {
    eprintln!("seele-repasse-servico: {frase}");
    std::process::exit(2);
}

fn uso() {
    println!("seele-repasse-servico — o repasse do SEELE para as chamadas do Premium");
    println!();
    println!("  --chave-do-servico <base64url>   a chave pública das contas (obrigatória)");
    println!("  --http <ip:porta>                padrão 127.0.0.1:8397 (atrás do proxy TLS)");
    println!("  --turn-v4 <ip:porta> --ip-v4 <ip>  a escuta TURN IPv4 e o IP público dela");
    println!("  --turn-v6 <ip:porta> --ip-v6 <ip>  o mesmo em IPv6 (opcional)");
    println!(
        "  --portas <a-b>                   a faixa dos endereços repassados (padrão: o sistema)"
    );
    println!("  --teto-por-conta <GB>            por mês, padrão 20");
    println!("  --teto-mes <GB>                  do repasse inteiro, padrão 2000");
    println!("  --teto-banda <MB/s>              padrão 50");
    println!("  --alocacoes <n>                  simultâneas, padrão 200");
    println!("  --validade-min <n>               da credencial de uma ligação, padrão 180");
    println!("  --sem-proxy                      o IP de quem pede é o da conexão, sempre");
    println!("  --uso <arquivo>                  padrão /var/lib/seele-repasse/uso.json");
}

/// O mês (UTC), como `ano * 12 + mês - 1` (Howard Hinnant, civil_from_days).
fn mes_de(segundos: u64) -> u32 {
    let dias = (segundos / 86_400) as i64 + 719_468;
    let era = dias.div_euclid(146_097);
    let doe = dias.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    u32::try_from(ano * 12 + mes - 1).unwrap_or(0)
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Option<Conta> {
    if texto.len() != 64 {
        return None;
    }
    let mut conta = [0u8; 32];
    for (i, byte) in conta.iter_mut().enumerate() {
        *byte = u8::from_str_radix(texto.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(conta)
}

/// Lê o uso guardado, se for deste mês.
fn ler_uso(arquivo: &PathBuf) -> (u64, HashMap<Conta, u64>) {
    let Ok(bytes) = std::fs::read(arquivo) else {
        return (0, HashMap::new());
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return (0, HashMap::new());
    };
    if v.get("mes").and_then(serde_json::Value::as_u64) != Some(u64::from(mes_de(agora()))) {
        return (0, HashMap::new());
    }
    let contas = v
        .get("contas")
        .and_then(serde_json::Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(k, n)| Some((de_hex(k)?, n.as_u64()?)))
                .collect()
        })
        .unwrap_or_default();
    (
        v.get("total")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        contas,
    )
}

fn gravar_uso(arquivo: &PathBuf, mes: u32, servico: &Servico) {
    let mut total = 0u64;
    let mut contas: HashMap<String, u64> = HashMap::new();
    for alca in servico.alcas() {
        total = total.saturating_add(alca.uso().usado_no_mes);
        for (conta, n) in alca.uso_por_conta() {
            *contas.entry(hex(&conta)).or_insert(0) += n;
        }
    }
    let corpo = serde_json::json!({ "mes": mes, "total": total, "contas": contas });
    let temporario = arquivo.with_extension("novo");
    if std::fs::write(&temporario, corpo.to_string()).is_ok() {
        let _ = std::fs::rename(&temporario, arquivo);
    }
}

#[tokio::main]
async fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if argumentos
        .iter()
        .any(|a| a == "--ajuda" || a == "-h" || a == "--help")
    {
        uso();
        return;
    }
    let mut chave = None;
    let mut http: SocketAddr = ([127, 0, 0, 1], 8397).into();
    let mut familias: Vec<(SocketAddr, Option<IpAddr>)> = Vec::new();
    let (mut turn_v4, mut ip_v4, mut turn_v6, mut ip_v6) = (None, None, None, None);
    let mut portas = None;
    let mut teto_por_conta = 20u64;
    let mut teto_mes = 2_000u64;
    let mut teto_banda = 50u64;
    let mut alocacoes = 200usize;
    let mut validade = 180u64;
    let mut atras_de_proxy = true;
    let mut arquivo = PathBuf::from("/var/lib/seele-repasse/uso.json");
    let mut resto = argumentos.iter();
    while let Some(opcao) = resto.next() {
        if opcao == "--sem-proxy" {
            atras_de_proxy = false;
            continue;
        }
        let valor = resto
            .next()
            .unwrap_or_else(|| sair(&format!("{opcao} precisa de um valor")));
        let numero = || -> u64 {
            valor
                .parse()
                .unwrap_or_else(|_| sair(&format!("{opcao}: não é um número")))
        };
        let endereco = || -> SocketAddr {
            valor
                .parse()
                .unwrap_or_else(|_| sair(&format!("{opcao}: não é ip:porta")))
        };
        let ip = || -> IpAddr {
            valor
                .parse()
                .unwrap_or_else(|_| sair(&format!("{opcao}: não é um IP")))
        };
        match opcao.as_str() {
            "--chave-do-servico" => {
                chave = Some(
                    seele_proto::credencial_premium::chave_publica_do_texto(valor).unwrap_or_else(
                        |_| sair("--chave-do-servico não é uma chave em base64url"),
                    ),
                );
            }
            "--http" => http = endereco(),
            "--turn-v4" => turn_v4 = Some(endereco()),
            "--ip-v4" => ip_v4 = Some(ip()),
            "--turn-v6" => turn_v6 = Some(endereco()),
            "--ip-v6" => ip_v6 = Some(ip()),
            "--portas" => {
                let (a, b) = valor
                    .split_once('-')
                    .unwrap_or_else(|| sair("--portas é a-b"));
                let (a, b): (u16, u16) = (
                    a.parse().unwrap_or_else(|_| sair("--portas é a-b")),
                    b.parse().unwrap_or_else(|_| sair("--portas é a-b")),
                );
                portas = Some(a..=b);
            }
            "--teto-por-conta" => teto_por_conta = numero(),
            "--teto-mes" => teto_mes = numero(),
            "--teto-banda" => teto_banda = numero(),
            "--alocacoes" => alocacoes = usize::try_from(numero()).unwrap_or(200),
            "--validade-min" => validade = numero(),
            "--uso" => arquivo = PathBuf::from(valor),
            _ => sair(&format!("não conheço a opção {opcao} (veja --ajuda)")),
        }
    }
    let chave = chave.unwrap_or_else(|| sair("falta --chave-do-servico"));
    if let Some(t) = turn_v4 {
        familias.push((t, ip_v4));
    }
    if let Some(t) = turn_v6 {
        familias.push((t, ip_v6));
    }
    if familias.is_empty() {
        sair("falta --turn-v4 (e o --ip-v4 público dela)");
    }
    if let Some(pasta) = arquivo.parent() {
        let _ = std::fs::create_dir_all(pasta);
    }
    let (usado, por_conta) = ler_uso(&arquivo);
    let mut alcas = Vec::new();
    for (i, (escuta, anunciado)) in familias.into_iter().enumerate() {
        let mut c = Config::nova(escuta);
        c.ip_anunciado = anunciado;
        c.portas.clone_from(&portas);
        c.realm = seele_proto::uri::ORIGEM_DO_NAVEGADOR.into();
        c.teto_alocacoes = alocacoes;
        c.teto_banda = teto_banda.saturating_mul(1_000_000);
        c.teto_mes = teto_mes.saturating_mul(1_000_000_000);
        c.teto_por_conta = Some(teto_por_conta.saturating_mul(1_000_000_000));
        // O uso guardado é do serviço inteiro: entra todo na primeira família,
        // e o teto por conta continua valendo por família (o pior caso é o
        // dobro, para quem usa IPv4 e IPv6 no mesmo mês).
        if i == 0 {
            c.usado_no_mes = usado;
            c.usado_por_conta = por_conta.clone();
        }
        let alca = Repasse::subir(c).unwrap_or_else(|e| sair(&format!("o TURN em {escuta}: {e}")));
        println!(
            "seele-repasse-servico: TURN em {} (anuncia {})",
            alca.endereco(),
            alca.endereco_anunciado()
        );
        alcas.push(alca);
    }
    let mut config = ConfigDoServico::nova(chave);
    config.validade = Duration::from_secs(validade.saturating_mul(60));
    config.atras_de_proxy = atras_de_proxy;
    let servico = Arc::new(Servico::novo(config, alcas));
    let ouvinte = tokio::net::TcpListener::bind(http)
        .await
        .unwrap_or_else(|e| sair(&format!("a porta {http}: {e}")));
    println!("seele-repasse-servico: HTTP em {http}");
    let guardar = {
        let servico = Arc::clone(&servico);
        let arquivo = arquivo.clone();
        async move {
            let mut mes = mes_de(agora());
            let mut relogio = tokio::time::interval(Duration::from_secs(60));
            loop {
                relogio.tick().await;
                let agora_mes = mes_de(agora());
                if agora_mes != mes {
                    // A virada do mês: o uso por conta recomeça. O contador do
                    // repasse inteiro também, mas ele só sobe com o processo:
                    // a unidade do systemd reinicia o serviço no dia 1.
                    for alca in servico.alcas() {
                        alca.zerar_contas();
                    }
                    mes = agora_mes;
                }
                gravar_uso(&arquivo, mes, &servico);
            }
        }
    };
    tokio::select! {
        () = servico::servir(Arc::clone(&servico), ouvinte) => {}
        () = guardar => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    gravar_uso(&arquivo, mes_de(agora()), &servico);
}
