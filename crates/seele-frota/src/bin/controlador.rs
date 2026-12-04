//! `seele-frota`: o controlador da frota do SEELE. Ver
//! `seele_frota::controlador` e `docs/implantar-frota.md`.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use seele_frota::contas::{ChaveDaFrota, ClienteDasContas};
use seele_frota::controlador::adocao::{self, Adocao};
use seele_frota::controlador::banco::Banco;
use seele_frota::controlador::planos::PlanosDaFrota;
use seele_frota::controlador::{api, ConfigDoControlador, Controlador, INTERVALO_DO_PASSO};
use seele_frota::segredo::Segredo;
use seele_frota::tls::Identidade;
use seele_frota::vultr::{ClienteDaVultr, Url, API_DA_VULTR};

/// A variável do token da Vultr (o `EnvironmentFile=` da unidade, `0600`).
const VARIAVEL_DO_TOKEN: &str = "SEELE_FROTA_VULTR_TOKEN";

fn uso() {
    println!("seele-frota — o controlador da frota do SEELE");
    println!();
    println!("  seele-frota [opções]            sobe o controlador (desligado sem --frota-ligada)");
    println!("  seele-frota chave-publica [--pasta P]");
    println!("                                  mostra a chave pública da frota (para o");
    println!("                                  --chave-da-frota das contas) e o alfinete");
    println!("  seele-frota adotar-host --ip <ip> --pacote <caminho no host | https://…>");
    println!("              --pacote-sha256 <hex> --saida <arquivo> [--pasta P]");
    println!("              [--ip-do-controlador <ip>] [--porta-do-agente <n>]");
    println!("                                  anota um host que já existe (do dono: nunca");
    println!("                                  devolvido à Vultr) e grava em --saida, 0600, o");
    println!("                                  script que o provisiona (tem a ficha de registro)");
    println!();
    println!("  --frota-ligada                  liga a chave geral: cria servidores e pede hosts");
    println!("  --sem-vultr                     nunca fala com a Vultr (nem com o token dado):");
    println!("                                  ligada, a frota só usa os hosts adotados");
    println!("  --escuta <ip:porta>             padrão 127.0.0.1:8396 (atrás do proxy TLS)");
    println!("  --pasta <pasta>                 padrão /var/lib/seele-frota/controlador");
    println!("  --chave-do-servico <base64url>  a chave pública das contas (planos.toml)");
    println!("  --contas <url>                  a raiz do serviço de contas (rota /interno)");
    println!("  --vultr <url>                   padrão {API_DA_VULTR}");
    println!("  --token-arquivo <arquivo>       o token da Vultr; sem isto, ${VARIAVEL_DO_TOKEN}");
    println!("  --regiao <id> --plano <id> --os <id>   padrão sao, vhp-1c-2gb, 2136 (Debian 12)");
    println!("  --planos <arquivo>              o planos.toml das contas: o teto de anexos de");
    println!("                                  cada servidor (sem isto, 5 GiB para todos)");
    println!(
        "  --reserva-por-servidor <MiB>    padrão 1536 (banco, perfis e mods, além dos anexos)"
    );
    println!("  --folga-do-disco <GiB>          padrão 8 (livre em cada host no pior caso)");
    println!("  --servidores-por-host <n>       padrão 20");
    println!("  --banda-por-host <GB>           padrão 1500 (por mês, entrada e saída)");
    println!("  --dias-para-devolver <n>        padrão 3");
    println!("  --carencia-dias <n>             padrão 7");
    println!("  --hosts-no-maximo <n>           padrão 5");
    println!("  --ip-do-controlador <ip>        o firewall dos hosts só abre o agente para ele");
    println!("  --pacote-url <https://…>        o .tar.gz com seeled e seele-frota-agente");
    println!("  --pacote-sha256 <hex>           o SHA-256 dele");
    println!(
        "  --pacote-linha <linha>          a linha de servidor do seeled do pacote (padrão: a"
    );
    println!("                                  desta compilação); a única que a frota aceita");
}

fn sair(frase: &str) -> ! {
    eprintln!("seele-frota: {frase}");
    std::process::exit(2);
}

struct Opcoes {
    config: ConfigDoControlador,
    escuta: SocketAddr,
    pasta: PathBuf,
    contas: Option<Url>,
    vultr: Url,
    token_arquivo: Option<PathBuf>,
    sem_vultr: bool,
}

fn ler_opcoes(argumentos: &[String]) -> Opcoes {
    let mut chave_do_servico = None;
    let mut config = ConfigDoControlador::nova([0; 32]);
    let mut escuta: SocketAddr = ([127, 0, 0, 1], 8396).into();
    let mut pasta = PathBuf::from("/var/lib/seele-frota/controlador");
    let mut contas = None;
    let mut vultr = Url::parse(API_DA_VULTR).unwrap_or_else(|_| sair("a URL da Vultr"));
    let mut token_arquivo = None;
    let mut sem_vultr = false;
    let mut resto = argumentos.iter();
    while let Some(opcao) = resto.next() {
        if opcao == "--frota-ligada" {
            config.frota_ligada = true;
            continue;
        }
        if opcao == "--sem-vultr" {
            sem_vultr = true;
            continue;
        }
        let valor = resto
            .next()
            .unwrap_or_else(|| sair(&format!("{opcao} precisa de um valor")));
        let numero = |v: &str| -> u64 {
            v.parse()
                .unwrap_or_else(|_| sair(&format!("{opcao}: {v} não é um número")))
        };
        match opcao.as_str() {
            "--escuta" => {
                escuta = valor
                    .parse()
                    .unwrap_or_else(|_| sair("--escuta não é ip:porta"))
            }
            "--pasta" => pasta = PathBuf::from(valor),
            "--chave-do-servico" => {
                chave_do_servico = Some(
                    seele_proto::credencial_premium::chave_publica_do_texto(valor).unwrap_or_else(
                        |_| sair("--chave-do-servico não é uma chave pública em base64url"),
                    ),
                );
            }
            "--contas" => {
                contas = Some(Url::parse(valor).unwrap_or_else(|_| sair("--contas não é uma URL")))
            }
            "--vultr" => {
                vultr = Url::parse(valor).unwrap_or_else(|_| sair("--vultr não é uma URL"))
            }
            "--token-arquivo" => token_arquivo = Some(PathBuf::from(valor)),
            "--regiao" => config.regiao = valor.clone(),
            "--planos" => {
                config.planos = PlanosDaFrota::do_arquivo(std::path::Path::new(valor))
                    .unwrap_or_else(|e| sair(&e));
            }
            "--reserva-por-servidor" => {
                config.reserva_por_servidor = numero(valor).saturating_mul(1 << 20);
            }
            "--folga-do-disco" => {
                config.tetos.folga_do_disco = numero(valor).saturating_mul(1 << 30);
            }
            "--plano" => config.plano = valor.clone(),
            "--os" => {
                config.os_id =
                    u32::try_from(numero(valor)).unwrap_or_else(|_| sair("--os grande demais"))
            }
            "--servidores-por-host" => {
                config.tetos.servidores_por_host = u32::try_from(numero(valor))
                    .unwrap_or_else(|_| sair("--servidores-por-host grande demais"));
            }
            "--banda-por-host" => {
                config.tetos.banda_do_mes_por_host = numero(valor).saturating_mul(1_000_000_000);
            }
            "--dias-para-devolver" => config.dias_para_devolver = numero(valor),
            "--carencia-dias" => config.carencia_dias = numero(valor),
            "--hosts-no-maximo" => {
                config.hosts_no_maximo = u32::try_from(numero(valor))
                    .unwrap_or_else(|_| sair("--hosts-no-maximo grande demais"));
            }
            "--ip-do-controlador" => {
                config.ip_do_controlador = Some(
                    valor
                        .parse()
                        .unwrap_or_else(|_| sair("--ip-do-controlador não é um IP")),
                );
            }
            "--pacote-url" => config.url_do_pacote = valor.clone(),
            "--pacote-sha256" => config.sha256_do_pacote = valor.clone(),
            "--pacote-linha" => {
                if !seele_frota::ordens::linha_que_serve(valor) {
                    sair("--pacote-linha não é uma linha (2, 3… ou 0.15)");
                }
                config.linha_do_pacote = valor.clone();
            }
            _ => sair(&format!("não conheço a opção {opcao} (veja --ajuda)")),
        }
    }
    config.chave_do_servico = chave_do_servico
        .unwrap_or_else(|| sair("falta --chave-do-servico (a chave pública das contas)"));
    Opcoes {
        config,
        escuta,
        pasta,
        contas,
        vultr,
        token_arquivo,
        sem_vultr,
    }
}

fn chave_publica(argumentos: &[String]) {
    let pasta = match argumentos {
        [opcao, pasta] if opcao == "--pasta" => PathBuf::from(pasta),
        [] => PathBuf::from("/var/lib/seele-frota/controlador"),
        _ => sair("uso: seele-frota chave-publica [--pasta P]"),
    };
    let chave = ChaveDaFrota::carregar_ou_criar(&pasta.join("chave-da-frota"))
        .unwrap_or_else(|e| sair(&format!("a chave da frota: {e}")));
    let identidade =
        Identidade::carregar_ou_criar(&pasta.join("identidade"), "seele-frota-controlador")
            .unwrap_or_else(|e| sair(&format!("a identidade: {e}")));
    println!(
        "chave pública da frota (--chave-da-frota das contas): {}",
        chave.publica_em_hex()
    );
    println!(
        "alfinete do controlador (vai no cloud-init dos hosts): {}",
        identidade.alfinete().em_hex()
    );
}

fn adotar_host(argumentos: &[String]) {
    let mut pasta = PathBuf::from("/var/lib/seele-frota/controlador");
    let (mut ip, mut pacote, mut sha, mut saida) = (None, None, None, None);
    let mut ip_do_controlador = None;
    let mut porta_do_agente = seele_frota::agente::PORTA_DO_AGENTE;
    let mut resto = argumentos.iter();
    while let Some(opcao) = resto.next() {
        let valor = resto
            .next()
            .unwrap_or_else(|| sair(&format!("{opcao} precisa de um valor")));
        match opcao.as_str() {
            "--pasta" => pasta = PathBuf::from(valor),
            "--ip" => {
                ip = Some(valor.parse().unwrap_or_else(|_| sair("--ip não é um IP")));
            }
            "--ip-do-controlador" => {
                ip_do_controlador = Some(
                    valor
                        .parse()
                        .unwrap_or_else(|_| sair("--ip-do-controlador não é um IP")),
                );
            }
            "--porta-do-agente" => {
                porta_do_agente = valor
                    .parse()
                    .unwrap_or_else(|_| sair("--porta-do-agente não é uma porta"));
            }
            "--pacote" => pacote = Some(valor.clone()),
            "--pacote-sha256" => sha = Some(valor.clone()),
            "--saida" => saida = Some(PathBuf::from(valor)),
            _ => sair(&format!("adotar-host: não conheço a opção {opcao}")),
        }
    }
    let ip = ip.unwrap_or_else(|| sair("adotar-host: falta --ip"));
    let saida = saida.unwrap_or_else(|| sair("adotar-host: falta --saida"));
    if ip_do_controlador.is_none() {
        eprintln!(
            "seele-frota: sem --ip-do-controlador, a porta {porta_do_agente} do host abre para \
             todos (o TLS mútuo ainda recusa quem não é o controlador)"
        );
    }
    std::fs::create_dir_all(&pasta)
        .unwrap_or_else(|e| sair(&format!("a pasta {}: {e}", pasta.display())));
    let identidade =
        Identidade::carregar_ou_criar(&pasta.join("identidade"), "seele-frota-controlador")
            .unwrap_or_else(|e| sair(&format!("a identidade: {e}")));
    let banco = Banco::abrir(&pasta.join("controlador.db"))
        .unwrap_or_else(|e| sair(&format!("o banco: {e}")));
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let adotado = adocao::adotar(
        &banco,
        identidade.alfinete(),
        &Adocao {
            ip,
            porta_do_agente,
            portas: seele_frota::agente::FAIXA_PADRAO,
            ip_do_controlador,
            pacote: pacote.unwrap_or_else(|| sair("adotar-host: falta --pacote")),
            sha256_do_pacote: sha.unwrap_or_else(|| sair("adotar-host: falta --pacote-sha256")),
        },
        agora,
    )
    .unwrap_or_else(|e| sair(&e));
    seele_frota::arquivo::gravar_privado(&saida, adotado.script.as_bytes())
        .unwrap_or_else(|e| sair(&format!("o script em {}: {e}", saida.display())));
    println!(
        "host {} {} (do dono: o controlador nunca o devolve à Vultr)",
        adotado.id,
        if adotado.de_novo {
            "adotado de novo, com ficha nova: o script de antes não vale mais"
        } else {
            "adotado"
        }
    );
    println!(
        "o script de provisionamento está em {} (0600, tem a ficha de registro).",
        saida.display()
    );
    println!("leve-o ao host sem mostrar o conteúdo, rode como root (sh <arquivo>) e apague-o.");
    println!("o controlador registra o host no passo seguinte em que o agente responder.");
}

#[tokio::main]
async fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    match argumentos.first().map(String::as_str) {
        Some("--ajuda" | "-h" | "--help") => {
            uso();
            return;
        }
        Some("chave-publica") => {
            chave_publica(argumentos.get(1..).unwrap_or_default());
            return;
        }
        Some("adotar-host") => {
            adotar_host(argumentos.get(1..).unwrap_or_default());
            return;
        }
        _ => {}
    }
    let o = ler_opcoes(&argumentos);
    if let Err(e) = std::fs::create_dir_all(&o.pasta) {
        sair(&format!("a pasta {}: {e}", o.pasta.display()));
    }
    let identidade =
        Identidade::carregar_ou_criar(&o.pasta.join("identidade"), "seele-frota-controlador")
            .unwrap_or_else(|e| sair(&format!("a identidade: {e}")));
    let banco = Banco::abrir(&o.pasta.join("controlador.db"))
        .unwrap_or_else(|e| sair(&format!("o banco: {e}")));
    let token = match &o.token_arquivo {
        Some(arquivo) => Segredo::do_arquivo(arquivo),
        None => Segredo::da_variavel(VARIAVEL_DO_TOKEN),
    };
    let vultr = match token {
        _ if o.sem_vultr => None,
        Ok(token) => Some(ClienteDaVultr::novo(o.vultr.clone(), token)),
        Err(erro) if o.config.frota_ligada => sair(&format!(
            "a frota ligada precisa do token da Vultr (ou de --sem-vultr, só com hosts \
             adotados): {erro}"
        )),
        Err(_) => None,
    };
    if o.config.frota_ligada
        && !o.sem_vultr
        && (o.config.url_do_pacote.is_empty() || o.config.sha256_do_pacote.is_empty())
    {
        sair("a frota ligada precisa de --pacote-url e --pacote-sha256 (o cloud-init dos hosts novos)");
    }
    let contas = match &o.contas {
        Some(url) => {
            let chave = ChaveDaFrota::carregar_ou_criar(&o.pasta.join("chave-da-frota"))
                .unwrap_or_else(|e| sair(&format!("a chave da frota: {e}")));
            Some(
                ClienteDasContas::novo(url, chave)
                    .unwrap_or_else(|e| sair(&format!("as contas: {e}"))),
            )
        }
        None => None,
    };
    let ligada = o.config.frota_ligada;
    let sem_vultr = o.sem_vultr;
    let controlador = Arc::new(Controlador::novo(
        o.config, banco, identidade, vultr, contas,
    ));
    let ouvinte = tokio::net::TcpListener::bind(o.escuta)
        .await
        .unwrap_or_else(|e| sair(&format!("a porta {}: {e}", o.escuta)));
    println!(
        "seele-frota no ar em {} — frota {} (alfinete {})",
        o.escuta,
        if ligada && sem_vultr {
            "LIGADA, sem a Vultr: só os hosts adotados"
        } else if ligada {
            "LIGADA"
        } else {
            "desligada: responde ao estado e recusa criar"
        },
        controlador.alfinete().em_hex()
    );
    let manutencao = {
        let c = Arc::clone(&controlador);
        async move {
            let mut relogio = tokio::time::interval(INTERVALO_DO_PASSO);
            loop {
                relogio.tick().await;
                for acao in c.passo().await.acoes {
                    println!("seele-frota: {acao}");
                }
            }
        }
    };
    tokio::select! {
        () = api::servir(Arc::clone(&controlador), ouvinte) => {}
        () = manutencao => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
