//! `seeled` — the SEELE daemon.
//!
//! `specs/04-servidor-seele.md`: one instance is a **server Central**. This binary
//! is a thin wrapper; everything it does lives in the library beside it, so the
//! integration tests can drive a server in process (`specs/10-convencoes.md`).

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        reason = "num teste, o pânico é o relatório"
    )
)]

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use anyhow::{Context, Result};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "seele_server=info,seeled=info".into()),
        )
        .init();

    // Subcomandos de operação. Rodam contra o banco e saem, sem subir servidor:
    // o operador está com o `seeled` parado quando faz isto.
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if let Some(primeiro) = argumentos.first() {
        match primeiro.as_str() {
            "convite" => return criar_convite(&argumentos),
            "senha" => return definir_senha(&argumentos),
            "portaria" => return portaria(&argumentos),
            "anexos" => return teto_de_anexos(&argumentos),
            "tela-teto" => return teto_da_tela(&argumentos),
            "aparencia" => return aparencia_para_a_frota(&argumentos),
            "mods" => return mods_para_a_frota(&argumentos),
            "backup" => return guardar_copia(&argumentos),
            "restore" => return restaurar_copia(&argumentos),
            "--ajuda" | "--help" | "-h" => {
                uso();
                return Ok(());
            }
            "--versao" | "--version" | "-V" => {
                println!("seeled {}", versao());
                return Ok(());
            }
            _ => {}
        }
    }

    // `--proprietario <impressão>`: o dono deste servidor (ADR 0064), pela
    // impressão da chave dele, a mesma que a portaria mostra.
    let mut proprietario = None;
    let mut nuvem = None;
    let mut cego = false;
    let mut anunciar = false;
    let mut mods = None;
    let mut posicionais = Vec::new();
    let mut resto = argumentos.iter();
    while let Some(argumento) = resto.next() {
        if argumento == "--nuvem" {
            nuvem = Some(std::path::PathBuf::from(
                resto
                    .next()
                    .context("`--nuvem` precisa do arquivo da nuvem")?,
            ));
        } else if argumento == "--anunciar" {
            // O anúncio no ponto (ADR 0079): só o degrau 4, para ser achado
            // pelo código e pelo nome. Sem a flag, nenhum pacote sai daqui
            // para ponto de encontro nenhum.
            anunciar = true;
        } else if argumento == "--mods" {
            // Os MODs deste servidor (ADR 0045), na pasta dada: os pacotes em
            // `<pasta>/mod-packages/<hash>` e os dados de cada MOD em
            // `<pasta>/mod-data/<id>`, o arranjo da pasta do app. Sem a flag,
            // MODs desligados, como sempre: o `seeled` de quem não a usa não
            // ganha thread de interpretador nem caminho de instalação. Com ela,
            // o dono liga e desliga MODs do app, à distância (protocolo 19).
            mods = Some(std::path::PathBuf::from(
                resto.next().context("`--mods` precisa da pasta dos MODs")?,
            ));
        } else if argumento == "--cego" {
            // O servidor cego (ADR 0076): nasce cego, gravado no banco.
            cego = true;
        } else if argumento == "--proprietario" {
            proprietario = Some(
                resto
                    .next()
                    .context("`--proprietario` precisa da impressão da chave do dono")?
                    .clone(),
            );
        } else {
            posicionais.push(argumento.clone());
        }
    }

    let listen: SocketAddr = posicionais
        .first()
        .cloned()
        // `[::]` e não `0.0.0.0`: o segundo atende só IPv4, e um servidor que não
        // atende em IPv6 não tem o degrau 2 do ADR 0022 nem quando as duas
        // pontas têm IPv6. Ver `seele_server::alcance`.
        .unwrap_or_else(|| format!("[::]:{}", seele_proto::transport::DEFAULT_PORT))
        .parse()
        .context("could not parse the listen address")?;

    let server = seele_server::ServerConfig {
        name: "Casa".into(),
        listen,
        // Em arquivo, não em memória. O padrão da biblioteca é `Memory`, que é
        // o certo para teste e o errado para um daemon: com ele o `seeled`
        // perdia contas, histórico e identidade TLS a cada reinício, e o
        // critério de aceite de M3 — "servidor reiniciado preserva estado e
        // histórico" — só passava nos testes, que pedem arquivo explicitamente.
        database: banco(),
        proprietario,
        nuvem: nuvem.map(conferir_a_nuvem).transpose()?,
        cego,
        mods_dir: mods.map(|pasta| pasta_dos_mods(&pasta)).transpose()?,
        ..seele_server::ServerConfig::default()
    };

    let server = seele_server::Daemon::bind(server).await?;
    let bound = server.local_addr()?;
    println!("seeled listening on {bound}");
    if server.e_cego() {
        println!();
        println!("  SERVIDOR CEGO: o que as pessoas escrevem, mandam, falam e mostram chega");
        println!("  trancado com uma chave que só quem está no grupo tem. Esta máquina não lê.");
        println!("  Ela ainda vê quem está conectado, de que endereço, quando, e o tamanho");
        println!("  do que passa.");
        if !cego {
            println!("  (O banco é de um servidor cego: ele sobe cego mesmo sem --cego.)");
        }
    }

    // What to type on the other machine. A server that only reports
    // `0.0.0.0:8383` has told the operator nothing they can use, and the first
    // thing anybody does with a self-hosted voice server is try it from a
    // second computer.
    if bound.ip().is_unspecified() {
        let lan = lan_address();
        // O IPv6 global vem junto e vem primeiro, porque é o único dos dois que
        // funciona **de fora** sem encaminhar porta nenhuma — degrau 2 do
        // ADR 0022. O da LAN continua ali para quem está na mesma rede.
        let global = global_se_atende(bound, seele_server::alcance::endereco_para_convidar_v6());
        let linhas = para_a_outra_maquina(bound.port(), lan, global, server.fingerprint());
        if !linhas.is_empty() {
            println!();
            for linha in linhas {
                println!("{linha}");
            }
            // Uma linha em branco depois, para o link que se copia não grudar
            // na impressão digital de baixo.
            println!();
        }
    }
    println!("certificate fingerprint: {}", server.fingerprint());

    // **O anúncio no ponto** (ADR 0079), só com `--anunciar`: as marcas do
    // código pelo `MORA3`, pelo socket do servidor, no ponto padrão ou no do
    // `$SEELE_ENCONTRO`. O `seeled` continua sem subir a escada: nada de UPnP
    // nem PCP. O anúncio vive até o fim do `main`.
    let _anuncio = if anunciar {
        anunciar_no_ponto(&server, bound)
    } else {
        None
    };
    println!();
    println!("TOFU (ADR 0003): a client pins this on first contact and refuses");
    println!("to connect silently if it ever changes. Read it out over another");
    println!("channel if somebody asks whether a change was real.");

    // Um servidor sem porteiro na rede é a configuração certa para testar entre
    // duas máquinas e a errada para deixar ligada. Dizer isso em voz alta é o
    // que impede de virar padrão por esquecimento.
    if politica_aberta(&server) && !bound.ip().is_loopback() {
        println!();
        println!("  ATENÇÃO: este servidor aceita qualquer um que alcance a porta.");
        println!("  Para fechar:  seeled senha <a senha>");
        println!("  Ou por convite:  seeled convite <para quem>");
    }

    // **Um sinal encerra, e não mata.** Até a 1.0 o `seeled` não ouvia sinal
    // nenhum: um `systemctl stop`, um `docker stop` ou um Ctrl+C derrubavam o
    // processo no meio, e quem estava dentro lia uma queda de transporte e
    // ficava batendo numa porta fechada. Agora cada sessão recebe o
    // `ServerShuttingDown`, e o banco fecha por conta própria.
    tokio::select! {
        resultado = server.run() => resultado,
        sinal = sinal_de_encerrar() => {
            println!("seeled: {sinal} recebido, avisando quem está dentro");
            server
                .encerrar_avisando(
                    seele_proto::control::DisconnectReason::ServerShuttingDown,
                    PRAZO_DA_DESPEDIDA,
                )
                .await;
            println!("seeled: encerrado");
            Ok(())
        }
    }
}

/// Começa o anúncio no ponto (ADR 0079) e diz o código a quem lê o terminal.
///
/// `None` quando não há o que anunciar: `$SEELE_ENCONTRO=nao`, ou uma
/// impressão que não forma marca (só nos testes).
fn anunciar_no_ponto(
    server: &seele_server::Daemon,
    bound: SocketAddr,
) -> Option<seele_server::alcance::encontro::Anuncio> {
    use seele_server::alcance::encontro;
    let enc = server.mensagens_enc()?;
    let pelo = encontro::PeloServidor {
        ponta: server.ponta(),
        enc,
    };
    let escuta = seele_server::alcance::Escuta::nova(bound.port(), server.pilha());
    let Some(convocacao) =
        encontro::Convocacao::com_o_ponto_padrao(pelo, server.fingerprint(), escuta)
    else {
        println!();
        println!(
            "  --anunciar: sem ponto de encontro (${}), nada anunciado.",
            encontro::VARIAVEL
        );
        return None;
    };
    println!();
    println!("anunciando no ponto {}", convocacao.ponto);
    if let Some(codigo) =
        seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(server.fingerprint())
    {
        println!("  código do servidor: {codigo}");
        println!("  convite curto:      seele://{codigo}");
    }
    Some(encontro::anunciar(convocacao))
}

/// Quanto o `seeled` espera as sessões se despedirem antes de fechar a porta.
/// Abaixo dos 10 s que o `docker stop` e os 90 s que o systemd dão antes do
/// `SIGKILL`.
const PRAZO_DA_DESPEDIDA: std::time::Duration = std::time::Duration::from_secs(3);

/// Volta quando chega um pedido de encerrar, com o nome dele: `SIGINT`
/// (Ctrl+C) em todo sistema, e `SIGTERM` no Unix, que é o que o systemd e o
/// Docker mandam.
async fn sinal_de_encerrar() -> &'static str {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut termino) => tokio::select! {
                _ = tokio::signal::ctrl_c() => "SIGINT",
                _ = termino.recv() => "SIGTERM",
            },
            Err(erro) => {
                tracing::warn!(%erro, "não consegui ouvir o SIGTERM; só o Ctrl+C encerra limpo");
                let _ = tokio::signal::ctrl_c().await;
                "SIGINT"
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
        "Ctrl+C"
    }
}

/// O IPv6 global, só quando o socket atende em IPv6.
///
/// `[::]` atende nas duas famílias (`seele_server::alcance` desliga o
/// `IPV6_V6ONLY` à mão), e `0.0.0.0` só em IPv4. Com o segundo, o link do IPv6
/// global mandaria colar um endereço em que ninguém atende, e a falha chegaria
/// a quem colou como se o servidor estivesse fora do ar. O `seeled 0.0.0.0:8383`
/// é o exemplo do README.
fn global_se_atende(escuta: SocketAddr, global: Option<Ipv6Addr>) -> Option<Ipv6Addr> {
    global.filter(|_| escuta.is_ipv6())
}

/// O que dizer a quem vai entrar de outra máquina, uma linha por item.
///
/// **Um link para colar no SEELE, e não um comando para rodar.** A saída de
/// antes mandava rodar o cliente de terminal com o endereço, e ele saiu do
/// repositório com o ADR 0039: quem seguia a primeira coisa que o `seeled`
/// dizia ganhava «comando não encontrado». O cliente que sobrou é o app, e o
/// que o app aceita colar é um `seele://`.
///
/// Os links saem do mesmo construtor que `criar_convite` usa, e pelo mesmo
/// motivo: o `Display` do `SocketAddr` põe os colchetes num IPv6, e o do
/// [`seele_proto::uri::Convite`] escreve o link na forma que
/// [`seele_proto::uri::analisar`] lê. Levam a impressão do certificado e
/// nenhum token: a impressão é o que o app confere no aperto de mão antes de o
/// apelido sair, e o token é de convite, que é de uso único e sai de
/// `seeled convite`.
///
/// Sem endereço nenhum, nada, nem o cabeçalho: uma linha que manda colar o que
/// não está embaixo dela é pior que silêncio.
///
/// Pura de propósito, para o teste ler o que o `seeled` imprime sem subir um
/// servidor: `o_que_o_seeled_manda_colar_e_um_link_com_a_impressao`.
fn para_a_outra_maquina(
    porta: u16,
    lan: Option<IpAddr>,
    global: Option<Ipv6Addr>,
    impressao: &str,
) -> Vec<String> {
    let link = |ip: IpAddr| {
        seele_proto::uri::Convite::novo(SocketAddr::new(ip, porta).to_string())
            .com_impressao_digital(impressao)
            .to_string()
    };
    let mut linhas = Vec::new();
    if lan.is_none() && global.is_none() {
        return linhas;
    }
    linhas.push("na outra máquina, cole no SEELE:".to_owned());
    if let Some(seis) = global {
        linhas.push(format!(
            "  {}   (pela internet, se o firewall do roteador deixar entrar)",
            link(IpAddr::V6(seis))
        ));
    }
    if let Some(lan) = lan {
        linhas.push(format!("  {}   (na mesma rede)", link(lan)));
    }
    linhas
}

/// Se o servidor está aceitando qualquer um.
fn politica_aberta(server: &seele_server::Daemon) -> bool {
    server
        .politica_de_admissao()
        .map(|politica| politica.aberto())
        .unwrap_or(false)
}

/// A versão deste binário, como quem empacotou a carimbou.
///
/// # Por que não `CARGO_PKG_VERSION`
///
/// Porque ele diria `0.0.0` em todo lugar. A versão do workspace é `0.0.0` de
/// propósito — o número de verdade é escolhido no empacotamento e gravado no
/// `tauri.conf.json` —, então a constante do Cargo não é a versão do produto: é
/// o valor que ninguém atualiza.
///
/// `SEELE_VERSAO` é passada por `empacotar/macos.sh` e pelo workflow de release
/// no momento em que compilam. Um build feito à mão não a tem, e **diz isso**
/// em vez de inventar um número: um `seeled` de desenvolvimento respondendo
/// `0.8.4` é pior que um que responde «local», porque o primeiro mente para
/// quem está tentando descobrir qual binário está rodando.
///
/// É a pendência 30, e ela existia porque a primeira pergunta de qualquer
/// suporte — «qual versão está rodando?» — não tinha resposta pelo binário.
fn versao() -> &'static str {
    option_env!("SEELE_VERSAO").unwrap_or("local (sem versão carimbada)")
}

/// `--nuvem <arquivo>` (ADR 0075): o arquivo é lido já aqui, para o operador
/// saber na hora se ele não abre ou está aberto demais (`chmod 600`), e o que
/// a nuvem vale agora. O segredo nunca é impresso.
fn conferir_a_nuvem(
    arquivo: std::path::PathBuf,
) -> anyhow::Result<seele_server::nuvem::ConfigDaNuvem> {
    let lido = seele_nuvem::credencial::ler(&arquivo)
        .map_err(|erro| anyhow::anyhow!("--nuvem {}: {erro}", arquivo.display()))?;
    match lido.motivo_sem_nuvem_em(seele_nuvem::uso::agora_em_segundos()) {
        None => println!(
            "nuvem: a voz e a tela saem pela nuvem (app …{})",
            lido.sfu
                .as_ref()
                .map(|c| c.final_do_app())
                .unwrap_or_default()
        ),
        Some(motivo) => println!(
            "nuvem: desligada por enquanto ({}); o arquivo é relido a cada 30 s",
            motivo.codigo()
        ),
    }
    Ok(seele_server::nuvem::ConfigDaNuvem::da_cloudflare(arquivo))
}

fn uso() {
    println!("seeled — o servidor SEELE (um servidor)");
    println!();
    println!("  seeled [endereço]              sobe o servidor (padrão [::]:8383)");
    println!("  seeled --proprietario <impressão>  declara o dono (a impressão da chave dele)");
    println!("  seeled --nuvem <arquivo>       a voz e a tela pela nuvem (o arquivo da Cloudflare do app)");
    println!("  seeled --cego                  nasce cego: o conteúdo chega cifrado e a máquina não lê (ADR 0076)");
    println!("  seeled --anunciar              anuncia o servidor no ponto, para o código e o nome o acharem (ADR 0079)");
    println!("  seeled --mods <pasta>          liga os MODs, guardados nesta pasta; o dono os muda pelo app");
    println!("  seeled senha <senha>           exige esta senha para entrar");
    println!("  seeled senha --remover         volta a aceitar qualquer um");
    println!("  seeled senha --phc-stdin       grava o hash Argon2id lido da entrada padrão");
    println!("  seeled portaria [ligar|desligar] quem nunca entrou espera sua aprovação");
    println!("  seeled convite [para quem]     gera um convite de uso único");
    println!(
        "  seeled convite --dono [obs]    o convite do dono: quem o usar primeiro vira o dono"
    );
    println!("  seeled convite ... --endereco <host[:porta]>  o endereço que vai no link");
    println!("  seeled anexos                  mostra o teto de disco dos anexos");
    println!("  seeled anexos <tamanho>        escolhe o teto (ex.: 2G, 500M)");
    println!("  seeled tela-teto [720p30|livre] o teto da tela do uso justo (a frota grava)");
    println!(
        "  seeled aparencia [--json]      o nome e os hashes do ícone e do banner (a frota lê)"
    );
    println!("  seeled aparencia --imagem <sha256>  os bytes de uma delas, em JSON com base64");
    println!(
        "  seeled mods [--json]           os MODs ligados e a última ordem do painel (a frota lê)"
    );
    println!("  seeled backup <pasta>          guarda banco, anexos e perfis numa pasta nova");
    println!("  seeled restore <pasta>         traz uma cópia de volta (com o seeled parado)");
    println!("  seeled --versao                diz qual build é este");
    println!();
    println!("  O convite sai como link seele://, pronto para mandar. Ele já");
    println!("  carrega a impressão digital do certificado, então quem receber");
    println!("  não precisa conferi-la por fora.");
}

/// Onde o servidor guarda tudo.
///
/// As raízes dos MODs da pasta de `--mods`, criada se faltar: o arranjo da
/// pasta do app (`instalar::raizes_de_um_mundo`). Uma pasta que não abre é dita
/// na subida, e não no primeiro MOD que o dono tentar ligar.
fn pasta_dos_mods(pasta: &std::path::Path) -> Result<seele_server::RaizesDosMods> {
    let raizes = seele_server::mods::instalar::raizes_de_um_mundo(pasta);
    std::fs::create_dir_all(raizes.pacotes.join("mod-packages"))
        .and_then(|()| std::fs::create_dir_all(&raizes.dados))
        .with_context(|| format!("não consegui preparar a pasta dos MODs {}", pasta.display()))?;
    Ok(raizes)
}

/// `$SEELE_DB`, ou `seele.db` na pasta de onde o `seeled` foi executado.
fn banco() -> seele_server::persistence::Location {
    let caminho = std::env::var("SEELE_DB").unwrap_or_else(|_| "seele.db".to_owned());
    seele_server::persistence::Location::File(std::path::PathBuf::from(caminho))
}

/// Abre o banco do servidor sem subir o servidor.
fn abrir_banco() -> anyhow::Result<seele_server::persistence::Persistence> {
    seele_server::persistence::Persistence::open(&banco())
}

/// O que `seeled convite` recebeu: `[--dono] [--endereco <host[:porta]>]
/// [para quem]`, em qualquer ordem.
#[derive(Debug, Default, PartialEq, Eq)]
struct PedidoDeConvite {
    dono: bool,
    endereco: Option<String>,
    observacao: String,
}

fn ler_pedido_de_convite(argumentos: &[String]) -> anyhow::Result<PedidoDeConvite> {
    let mut pedido = PedidoDeConvite::default();
    let mut resto = argumentos.iter().skip(1);
    let mut palavras = Vec::new();
    while let Some(argumento) = resto.next() {
        match argumento.as_str() {
            "--dono" => pedido.dono = true,
            "--endereco" => {
                let alvo = resto
                    .next()
                    .context("`--endereco` precisa do endereço (host ou host:porta)")?;
                pedido.endereco = Some(alvo_do_link(alvo)?);
            }
            _ => palavras.push(argumento.clone()),
        }
    }
    pedido.observacao = palavras.join(" ");
    Ok(pedido)
}

/// O alvo do link a partir do que o operador escreveu: `host`, `host:porta`,
/// um IPv4, um IPv6 com ou sem colchetes. Sem porta, a padrão.
fn alvo_do_link(texto: &str) -> anyhow::Result<String> {
    let texto = texto.trim();
    anyhow::ensure!(!texto.is_empty(), "`--endereco` veio vazio");
    if let Ok(endereco) = texto.parse::<SocketAddr>() {
        return Ok(endereco.to_string());
    }
    if let Ok(ip) = texto
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        return Ok(SocketAddr::new(ip, seele_proto::transport::DEFAULT_PORT).to_string());
    }
    let (host, porta) = match texto.rsplit_once(':') {
        Some((host, porta)) => (
            host,
            porta
                .parse::<u16>()
                .with_context(|| format!("a porta de `{texto}` não é um número de porta"))?,
        ),
        None => (texto, seele_proto::transport::DEFAULT_PORT),
    };
    anyhow::ensure!(
        !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
        "`{texto}` não parece um nome de máquina nem um endereço"
    );
    Ok(format!("{host}:{porta}"))
}

fn criar_convite(argumentos: &[String]) -> anyhow::Result<()> {
    let pedido = ler_pedido_de_convite(argumentos)?;
    let observacao = pedido.observacao.clone();
    let mut persistence = abrir_banco()?;
    let token = if pedido.dono {
        seele_server::admissao::criar_convite_do_dono(&mut persistence, &observacao)?
    } else {
        seele_server::admissao::criar_convite(&mut persistence, &observacao)?
    };

    // Cria a identidade se o servidor ainda não subiu nenhuma vez. Sem isto o
    // primeiro convite sairia sem impressão digital — justamente o convite que
    // mais precisa dela, porque é o primeiro contato de alguém.
    let _ = seele_server::tls::Identity::load_or_create(&persistence, vec!["localhost".into()]);
    let impressao = seele_server::Daemon::fingerprint_do_banco(&persistence).ok();
    let alvo = pedido.endereco.clone().unwrap_or_else(|| {
        lan_address().map_or_else(
            || format!("SEU-ENDERECO:{}", seele_proto::transport::DEFAULT_PORT),
            // `SocketAddr` e não `format!("{ip}:{porta}")`: o `Display` do
            // `SocketAddr` põe os colchetes quando o endereço é IPv6, e a
            // interpolação à mão escreveria `2001:db8::1:8383` — exatamente a forma
            // que o cliente agora recusa. Gerar torto e recusar educadamente seria
            // pôr uma frase bonita em cima de um defeito nosso.
            |ip| SocketAddr::new(ip, seele_proto::transport::DEFAULT_PORT).to_string(),
        )
    });

    let mut convite = seele_proto::uri::Convite::novo(alvo).com_token(&token);
    if let Some(impressao) = impressao {
        convite = convite.com_impressao_digital(impressao);
    }

    let para = if observacao.is_empty() {
        String::new()
    } else {
        format!(" ({observacao})")
    };
    if pedido.dono {
        println!("convite do dono criado{para}");
    } else {
        println!(
            "convite criado{}",
            if observacao.is_empty() {
                String::new()
            } else {
                format!(" para {observacao}")
            }
        );
    }
    println!();
    println!("  {convite}");
    println!();
    if pedido.dono {
        println!("  Vale uma vez só e não vence. Quem entrar com ele primeiro vira o dono");
        println!("  deste servidor.");
    } else {
        println!("  Vale uma vez só e por sete dias.");
    }
    Ok(())
}

fn definir_senha(argumentos: &[String]) -> anyhow::Result<()> {
    let mut persistence = abrir_banco()?;
    match argumentos.get(1).map(String::as_str) {
        Some("--remover") => {
            seele_server::admissao::definir_senha(&mut persistence, None)?;
            println!("senha removida. O servidor volta a aceitar qualquer um.");
        }
        Some("--phc-stdin") => {
            // O hash que o app calculou (a frota do SEELE o traz), pela
            // entrada padrão: no argv ele apareceria no `ps` de qualquer um.
            // Nunca é impresso, nem na recusa.
            let phc = ler_a_entrada_padrao(1024)?;
            seele_server::admissao::definir_senha_phc(&mut persistence, phc.trim())?;
            println!("senha definida. Quem entrar precisa dela.");
        }
        Some(senha) if !senha.is_empty() => {
            seele_server::admissao::definir_senha(&mut persistence, Some(senha))?;
            println!("senha definida. Quem entrar precisa dela.");
            println!();
            println!("  Um convite é melhor para uma pessoa só: vale uma vez e");
            println!("  não precisa ser trocado quando alguém sai do grupo.");
        }
        _ => {
            uso();
            anyhow::bail!("`seeled senha` precisa da senha, ou de --remover");
        }
    }
    Ok(())
}

/// Lê a entrada padrão até o fim, no máximo `teto` bytes, em UTF-8.
fn ler_a_entrada_padrao(teto: u64) -> anyhow::Result<String> {
    use std::io::Read as _;
    let mut texto = String::new();
    std::io::stdin()
        .take(teto + 1)
        .read_to_string(&mut texto)
        .context("a entrada padrão não leu (UTF-8?)")?;
    if texto.len() as u64 > teto {
        anyhow::bail!("a entrada padrão passou de {teto} bytes");
    }
    Ok(texto)
}

/// `seeled portaria [ligar|desligar]`: mostra ou escolhe se quem nunca entrou
/// espera a aprovação de quem hospeda (`seele_server::portaria`). É o
/// «Com a sua aprovação» do HOSPEDAR; a frota do SEELE o grava antes da
/// primeira subida. O dono não espera: o convite de dono entra direto.
fn portaria(argumentos: &[String]) -> anyhow::Result<()> {
    let mut persistence = abrir_banco()?;
    match argumentos.get(1).map(String::as_str) {
        None => {
            let estado = if seele_server::portaria::ligada(&persistence)? {
                "ligada: quem nunca entrou espera a sua aprovação"
            } else if seele_server::portaria::decidida(&persistence)? {
                "desligada: entra quem tem convite ou a senha"
            } else {
                "nunca decidida (desligada): entra quem tem convite ou a senha"
            };
            println!("portaria {estado}");
        }
        Some("ligar") => {
            seele_server::portaria::ligar(&mut persistence, true)?;
            println!("portaria ligada. Quem nunca entrou espera a sua aprovação.");
        }
        Some("desligar") => {
            seele_server::portaria::ligar(&mut persistence, false)?;
            println!("portaria desligada. Entra quem tem convite ou a senha.");
        }
        Some(outro) => {
            uso();
            anyhow::bail!("não entendi «{outro}»; tente seeled portaria ligar");
        }
    }
    Ok(())
}

/// O caminho do banco em disco, que é onde as cópias leem e escrevem.
fn caminho_do_banco() -> std::path::PathBuf {
    match banco() {
        seele_server::persistence::Location::File(caminho) => caminho,
        // `banco()` só devolve arquivo; o braço existe porque o tipo tem dois.
        seele_server::persistence::Location::Memory => std::path::PathBuf::from("seele.db"),
    }
}

fn dizer_o_que_foi(relatorio: &seele_server::copia::Relatorio) {
    println!(
        "  banco:   {} (esquema {})",
        tamanho(relatorio.bytes_do_banco),
        relatorio.esquema
    );
    for (pasta, arquivos) in &relatorio.arquivos {
        println!("  {pasta}/:  {arquivos} arquivo(s)");
    }
}

/// `seeled backup <pasta>`: guarda tudo numa pasta nova. Ver
/// [`seele_server::copia`]. Funciona com o servidor de pé.
fn guardar_copia(argumentos: &[String]) -> anyhow::Result<()> {
    let Some(destino) = argumentos.get(1) else {
        uso();
        anyhow::bail!("`seeled backup` precisa da pasta onde guardar");
    };
    let destino = std::path::Path::new(destino);
    let relatorio = seele_server::copia::guardar(&caminho_do_banco(), destino)?;
    println!("cópia guardada em {}", destino.display());
    dizer_o_que_foi(&relatorio);
    println!();
    println!("  Ela tem a chave do certificado e os convites: guarde-a como");
    println!("  guardaria uma senha. Para trazer de volta:");
    println!("    seeled restore {}", destino.display());
    Ok(())
}

/// `seeled restore <pasta>`: traz uma cópia de volta, pondo de lado o que
/// está no lugar. Com o servidor parado.
fn restaurar_copia(argumentos: &[String]) -> anyhow::Result<()> {
    let Some(origem) = argumentos.get(1) else {
        uso();
        anyhow::bail!("`seeled restore` precisa da pasta da cópia");
    };
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |desde| desde.as_secs());
    let banco = caminho_do_banco();
    let relatorio = seele_server::copia::restaurar(std::path::Path::new(origem), &banco, agora)?;
    println!("cópia restaurada em {}", banco.display());
    dizer_o_que_foi(&relatorio);
    if !relatorio.posto_de_lado.is_empty() {
        println!();
        println!("  O que estava no lugar não foi apagado. Ficou em:");
        for caminho in &relatorio.posto_de_lado {
            println!("    {}", caminho.display());
        }
    }
    Ok(())
}

/// Mostra ou escolhe o teto de disco dos anexos. ADR 0027.
///
/// Subcomando, e não arquivo: o critério é o que a própria migração 2 escreveu
/// ao criar a tabela `configuracao` — "configuração do servidor que não cabe num
/// arquivo, porque muda em tempo de execução e precisa sobreviver a reinício".
/// Mexer no teto com o servidor no ar é o caso normal, e o TOML que `specs/04`
/// descreve **não existe**: não vai nascer por causa de um número.
fn teto_de_anexos(argumentos: &[String]) -> anyhow::Result<()> {
    use seele_server::persistence::attachments;

    let persistence = abrir_banco()?;
    let Some(pedido) = argumentos.get(1) else {
        let teto = attachments::quota(&persistence)?;
        let escolhido = attachments::quota_is_chosen(&persistence)?;
        println!(
            "teto de anexos: {}{}",
            tamanho(teto),
            if escolhido { "" } else { "  (padrão)" }
        );
        println!(
            "  por arquivo:  {}",
            tamanho(attachments::per_file_limit(teto))
        );
        println!();
        println!("  O servidor nunca guarda mais que isso. Ao encher, o anexo mais");
        println!("  antigo sai, e a mensagem passa a dizer que o arquivo expirou —");
        println!("  o texto sobrevive ao arquivo.");
        println!();
        println!("  Para mudar:  seeled anexos 2G");
        return Ok(());
    };

    let bytes = ler_tamanho(pedido)
        .with_context(|| format!("não entendi o tamanho «{pedido}»; tente 2G, 500M ou 1048576"))?;
    let antes = attachments::quota(&persistence)?;
    attachments::set_quota(&persistence, bytes)?;
    println!("teto de anexos: {}", tamanho(bytes));
    println!(
        "  por arquivo:  {}",
        tamanho(attachments::per_file_limit(bytes))
    );

    // Dito antes de acontecer, e não descoberto depois. Baixar o teto abaixo do
    // que já está guardado é uma escolha legítima — quem hospeda disse que o
    // disco vale menos do que valia — e o despejo acontece na próxima subida.
    if bytes < antes {
        println!();
        println!("  Isto é menos do que antes. Os anexos mais antigos que não");
        println!("  couberem serão descartados na próxima vez que o servidor subir,");
        println!("  e as mensagens deles passarão a dizer que o arquivo expirou.");
    }
    Ok(())
}

/// `seeled tela-teto [720p30|livre] [--ate <segundos UNIX>]`: o teto da tela
/// do uso justo de tráfego (`persistence::tela_teto`).
///
/// Quem o grava é o agente da frota do SEELE, com o servidor **no ar**: a
/// sessão relê a chave a cada 30 s e avisa quem está dentro. Sem `--ate`, o
/// teto vai até o começo do mês seguinte (UTC), quando a franquia vira; passado
/// o fim, o servidor volta ao livre sozinho.
fn teto_da_tela(argumentos: &[String]) -> anyhow::Result<()> {
    use seele_server::persistence::tela_teto::{self, TetoDaTela};

    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let persistence = abrir_banco()?;
    let mut pedido = None;
    let mut ate = None;
    let mut resto = argumentos.iter().skip(1);
    while let Some(argumento) = resto.next() {
        if argumento == "--ate" {
            let valor = resto.next().context("`--ate` precisa dos segundos UNIX")?;
            ate = Some(
                valor
                    .parse::<u64>()
                    .with_context(|| format!("`--ate` não entendeu «{valor}»"))?,
            );
        } else if pedido.is_none() {
            pedido = Some(argumento.clone());
        } else {
            anyhow::bail!("não entendi «{argumento}»; tente seeled tela-teto 720p30");
        }
    }
    let Some(pedido) = pedido else {
        match tela_teto::ler(&persistence)? {
            Some(teto) if teto.vale(agora) => println!(
                "teto da tela: {}p {} quadros, até {} (segundos UNIX)",
                teto.altura, teto.quadros, teto.ate
            ),
            Some(_) => println!("teto da tela: livre (o teto gravado já venceu)"),
            None => println!("teto da tela: livre"),
        }
        println!();
        println!("  É o uso justo de tráfego dos servidores na VPS do SEELE: passada a");
        println!("  franquia do mês, a tela vai em 720p a 30 até o mês virar. Voz e texto");
        println!("  seguem iguais. Quem grava é a frota; quem hospeda em casa não tem teto.");
        return Ok(());
    };
    if pedido == "livre" {
        anyhow::ensure!(ate.is_none(), "`livre` não leva `--ate`");
        tela_teto::gravar(&persistence, None)?;
        println!("teto da tela: livre");
        return Ok(());
    }
    let (altura, quadros) = tela_teto::ler_degrau(&pedido)
        .with_context(|| format!("não entendi «{pedido}»; tente 720p30 ou livre"))?;
    let ate = ate.unwrap_or_else(|| tela_teto::inicio_do_mes_seguinte(agora));
    anyhow::ensure!(ate > agora, "`--ate` já passou");
    tela_teto::gravar(
        &persistence,
        Some(TetoDaTela {
            altura,
            quadros,
            ate,
        }),
    )?;
    println!("teto da tela: {altura}p {quadros} quadros, até {ate} (segundos UNIX)");
    Ok(())
}

/// `seeled aparencia [--json]` e `seeled aparencia --imagem <sha256>`: o que
/// o agente da frota lê, com o servidor no ar, para o painel mostrar
/// (`seele_server::frota`). Só leitura.
fn aparencia_para_a_frota(argumentos: &[String]) -> anyhow::Result<()> {
    use seele_server::frota;
    let persistence = abrir_banco()?;
    match argumentos.get(1).map(String::as_str) {
        None | Some("--json") => {
            println!("{}", frota::resumo_em_json(&persistence, "Casa")?);
        }
        Some("--imagem") => {
            let pedido = argumentos
                .get(2)
                .context("`--imagem` precisa do SHA-256 da imagem")?;
            let seele_server::persistence::Location::File(caminho) = banco() else {
                anyhow::bail!("o banco não está em arquivo");
            };
            let perfis = caminho
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join(seele_server::persistence::perfis::PASTA_DAS_IMAGENS);
            match frota::imagem_em_json(&persistence, &perfis, pedido)? {
                Some(imagem) => println!("{imagem}"),
                None => {
                    anyhow::bail!("{pedido} não é o ícone, o ícone animado nem o banner atuais")
                }
            }
        }
        Some(outro) => anyhow::bail!("não entendi «{outro}»; tente seeled aparencia --json"),
    }
    Ok(())
}

/// `seeled mods [--json]`: o conjunto de MODs ligado e a última ordem de MODs
/// do painel, o que o agente da frota lê para o painel mostrar
/// (`seele_server::frota::mods`). Só leitura.
fn mods_para_a_frota(argumentos: &[String]) -> anyhow::Result<()> {
    match argumentos.get(1).map(String::as_str) {
        None | Some("--json") => {
            let persistence = abrir_banco()?;
            println!(
                "{}",
                seele_server::frota::mods::resumo_em_json(&persistence)?
            );
            Ok(())
        }
        Some(outro) => anyhow::bail!("não entendi «{outro}»; tente seeled mods --json"),
    }
}

/// Lê `2G`, `500M`, `1024K` ou um número de bytes.
///
/// Binário e não decimal: um gibibyte é o que o teto padrão é, e um produto que
/// dissesse «1G» querendo dizer 10^9 estaria mentindo sobre o número que a
/// pessoa escolheu — que é a única coisa que esta decisão promete.
fn ler_tamanho(texto: &str) -> anyhow::Result<u64> {
    let texto = texto.trim();
    let (numero, escala) = match texto.chars().last() {
        Some('G' | 'g') => (&texto[..texto.len() - 1], 1024 * 1024 * 1024),
        Some('M' | 'm') => (&texto[..texto.len() - 1], 1024 * 1024),
        Some('K' | 'k') => (&texto[..texto.len() - 1], 1024),
        _ => (texto, 1),
    };
    let valor: u64 = numero.trim().parse()?;
    valor
        .checked_mul(escala)
        .ok_or_else(|| anyhow::anyhow!("esse número não cabe"))
}

/// Escreve um número de bytes do jeito que quem hospeda o escreveria.
fn tamanho(bytes: u64) -> String {
    const GIB: u64 = 1024 * 1024 * 1024;
    const MIB: u64 = 1024 * 1024;
    const KIB: u64 = 1024;
    if bytes >= GIB && bytes.is_multiple_of(GIB) {
        format!("{} GiB", bytes / GIB)
    } else if bytes >= MIB && bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else if bytes >= KIB && bytes.is_multiple_of(KIB) {
        format!("{} KiB", bytes / KIB)
    } else {
        format!("{bytes} bytes")
    }
}

/// This machine's address on the network somebody in the next room can reach.
///
/// Asked of the interfaces, not of the default route. A VPN captures the
/// default route, and the address it hands back is the tunnel's — reachable by
/// nobody on the local network. That was a real field failure, and it is why
/// this is one call into `seele_server::alcance` instead of the four channels of
/// UDP trickery that used to live here.
fn lan_address() -> Option<std::net::IpAddr> {
    seele_server::alcance::endereco_de_rede_local()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_seeled_nao_sobe_a_escada_sem_o_ponto_padrao() {
        // O `seeled` não sobe a escada do ADR 0022: ele é o servidor de VPS, o
        // degrau 1, e não convoca ponto de encontro nenhum. Se um dia passar a
        // subir, é com o ponto padrão — sem ele, desde a decisão (d) do lote
        // G-servidor da F5, a convocação sem `$SEELE_ENCONTRO` é «nenhum
        // ponto», e quem roda o servidor de terminal perderia o degrau 4 em
        // silêncio. As agulhas vêm partidas para não casarem com este texto.
        let fonte: String = include_str!("main.rs")
            .lines()
            .filter(|linha| !linha.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let corpo = fonte
            .split_once("async fn main(")
            .and_then(|(_, depois)| depois.split_once("\n}\n"))
            .map(|(corpo, _)| corpo)
            .expect("o `main` do `seeled` está neste arquivo");
        for sem_o_padrao in [
            concat!("Hospedagem::", "iniciar("),
            concat!("Convocacao::", "do_ambiente("),
        ] {
            assert!(
                !corpo.contains(sem_o_padrao),
                "o `main` do `seeled` chama `{sem_o_padrao}`, que sem `$SEELE_ENCONTRO` não convoca \
                 ponto nenhum: quem roda o servidor de terminal perde o degrau 4 em silêncio. Use \
                 `Hospedagem::iniciar_com_o_ponto_padrao` ou `Convocacao::com_o_ponto_padrao`"
            );
        }
    }

    #[test]
    fn o_anuncio_no_ponto_so_sai_com_a_flag() {
        // ADR 0079: o `seeled` anuncia no ponto só com `--anunciar`, e pelo
        // ponto padrão (ou o do ambiente), nunca pela escada. As agulhas vêm
        // partidas para não casarem com este texto.
        let fonte: String = include_str!("main.rs")
            .lines()
            .filter(|linha| !linha.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let corpo = fonte
            .split_once("async fn main(")
            .and_then(|(_, depois)| depois.split_once("\n}\n"))
            .map(|(corpo, _)| corpo)
            .expect("o `main` do `seeled` está neste arquivo");
        let chamada = concat!("anunciar_no_", "ponto(");
        assert_eq!(corpo.matches(chamada).count(), 1);
        let antes = corpo.split_once(chamada).map(|(antes, _)| antes).unwrap();
        assert!(
            antes.trim_end().ends_with(concat!("if anun", "ciar {")),
            "o anúncio no ponto saiu do `if anunciar`: um `seeled` sem a flag falaria com o ponto"
        );
        assert!(!corpo.contains(concat!("Escada::", "subir(")));
        let funcao = fonte
            .split_once(concat!("fn anunciar_no_", "ponto("))
            .and_then(|(_, depois)| depois.split_once("\n}\n"))
            .map(|(corpo, _)| corpo)
            .unwrap();
        assert!(funcao.contains(concat!("Convocacao::com_o_", "ponto_padrao(")));
    }

    #[test]
    fn o_endereco_do_convite_aceita_host_ip_e_porta() {
        assert_eq!(
            alvo_do_link("vps.exemplo.org").unwrap(),
            "vps.exemplo.org:8383"
        );
        assert_eq!(
            alvo_do_link("vps.exemplo.org:9000").unwrap(),
            "vps.exemplo.org:9000"
        );
        assert_eq!(alvo_do_link("203.0.113.7").unwrap(), "203.0.113.7:8383");
        assert_eq!(
            alvo_do_link("203.0.113.7:9000").unwrap(),
            "203.0.113.7:9000"
        );
        assert_eq!(alvo_do_link("2001:db8::1").unwrap(), "[2001:db8::1]:8383");
        assert_eq!(alvo_do_link("[2001:db8::1]").unwrap(), "[2001:db8::1]:8383");
        assert_eq!(
            alvo_do_link("[2001:db8::1]:9000").unwrap(),
            "[2001:db8::1]:9000"
        );
        assert!(alvo_do_link("").is_err());
        assert!(alvo_do_link("vps:porta").is_err());
        assert!(alvo_do_link("com espaço").is_err());
    }

    #[test]
    fn o_convite_le_dono_endereco_e_observacao_em_qualquer_ordem() {
        let pedido = |args: &[&str]| {
            let mut todos = vec!["convite".to_owned()];
            todos.extend(args.iter().map(|a| (*a).to_owned()));
            ler_pedido_de_convite(&todos).unwrap()
        };
        assert_eq!(
            pedido(&["--dono", "dono"]),
            PedidoDeConvite {
                dono: true,
                endereco: None,
                observacao: "dono".into()
            }
        );
        assert_eq!(
            pedido(&["Ana", "--endereco", "vps.exemplo.org", "Souza"]),
            PedidoDeConvite {
                dono: false,
                endereco: Some("vps.exemplo.org:8383".into()),
                observacao: "Ana Souza".into()
            }
        );
        assert!(ler_pedido_de_convite(&["convite".into(), "--endereco".into()]).is_err());
    }

    #[test]
    fn o_tamanho_e_lido_em_binario_e_nao_em_decimal() {
        // Um produto que dissesse «1G» querendo dizer 10^9 estaria mentindo
        // sobre o número que a pessoa escolheu, e esse número é a única coisa
        // que o ADR 0027 promete.
        assert_eq!(ler_tamanho("1G").expect("1G"), 1024 * 1024 * 1024);
        assert_eq!(ler_tamanho("2g").expect("2g"), 2 * 1024 * 1024 * 1024);
        assert_eq!(ler_tamanho("500M").expect("500M"), 500 * 1024 * 1024);
        assert_eq!(ler_tamanho("64k").expect("64k"), 64 * 1024);
        assert_eq!(ler_tamanho(" 4096 ").expect("cru"), 4096);
    }

    #[test]
    fn um_tamanho_que_nao_e_tamanho_recusa_em_vez_de_virar_zero() {
        // Virar zero seria um servidor que aceita a transferência e não consegue
        // guardá-la, e ninguém teria digitado isso de propósito.
        for torto in ["", "muito", "-1", "1TB", "3,5G", "999999999999999999999G"] {
            assert!(ler_tamanho(torto).is_err(), "aceitou «{torto}»");
        }
    }

    #[test]
    fn o_que_o_seeled_manda_colar_e_um_link_com_a_impressao() {
        // A saída de antes mandava rodar um cliente de terminal que saiu do
        // repositório com o ADR 0039: quem seguia a linha ganhava «comando não
        // encontrado» na primeira coisa que fazia com um servidor novo. O que
        // se cola no SEELE é um link, e o link é o que leva a impressão.
        const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
        let lan: std::net::IpAddr = "192.168.0.7".parse().expect("IPv4 de exemplo");
        let global: std::net::Ipv6Addr = "2001:db8::7".parse().expect("IPv6 de exemplo");

        let linhas = para_a_outra_maquina(8383, Some(lan), Some(global), FP);

        assert_eq!(
            linhas.first().map(String::as_str),
            Some("na outra máquina, cole no SEELE:"),
            "a primeira linha tem de dizer onde o link vai, e não o que rodar: {linhas:#?}"
        );
        for linha in &linhas {
            assert!(
                !linha.contains("connection"),
                "o seeled manda rodar um programa que não existe mais: «{linha}»"
            );
        }

        let links: Vec<seele_proto::uri::Convite> = linhas
            .iter()
            .skip(1)
            .map(|linha| {
                let link = linha.split_whitespace().next().unwrap_or_default();
                seele_proto::uri::analisar(link).unwrap_or_else(|falha| {
                    panic!(
                        "«{linha}» não começa por um link que o SEELE aceita colar ({falha}): \
                         quem copiar a linha ganha uma recusa em vez de um servidor"
                    )
                })
            })
            .collect();
        assert_eq!(
            links.len(),
            2,
            "com endereço da rede e IPv6 global, saem os dois links: {linhas:#?}"
        );
        for link in &links {
            assert_eq!(
                link.impressao_digital.as_deref(),
                Some(FP),
                "o link de {} saiu sem a impressão do certificado, e quem o colar \
                 fixa a chave sem nada que a confirme",
                link.alvo
            );
            assert_eq!(
                link.token, None,
                "o link de {} leva um token de convite: o que o seeled imprime ao \
                 subir é o endereço, e um convite é de uso único",
                link.alvo
            );
        }

        // O IPv6 primeiro, porque é o único dos dois que alcança de fora sem
        // porta encaminhada (degrau 2 do ADR 0022); o da rede depois.
        let alvos: Vec<&str> = links.iter().map(|link| link.alvo.as_str()).collect();
        assert_eq!(
            alvos,
            ["[2001:db8::7]:8383", "192.168.0.7:8383"],
            "os alvos saíram na ordem errada ou com a forma errada (o IPv6 vai \
             entre colchetes): {linhas:#?}"
        );
        assert!(
            linhas
                .get(1)
                .is_some_and(|linha| linha.contains("pela internet")),
            "a linha do IPv6 tem de dizer que é o caminho de fora: {linhas:#?}"
        );
        assert!(
            linhas
                .get(2)
                .is_some_and(|linha| linha.contains("na mesma rede")),
            "a linha da LAN tem de dizer que só vale na mesma rede: {linhas:#?}"
        );

        // Sem endereço nenhum, nada: um cabeçalho sem link embaixo manda colar
        // o que não está ali.
        assert!(
            para_a_outra_maquina(8383, None, None, FP).is_empty(),
            "sem endereço para dar, o seeled não pode mandar colar nada"
        );
        // E com um só, um só.
        assert_eq!(
            para_a_outra_maquina(8383, Some(lan), None, FP).len(),
            2,
            "só com a LAN, saem o cabeçalho e o link da LAN"
        );
    }

    #[test]
    fn o_link_do_ipv6_so_sai_quando_o_socket_atende_em_ipv6() {
        let global: std::net::Ipv6Addr = "2001:db8::7".parse().expect("IPv6 de exemplo");
        assert_eq!(
            global_se_atende("0.0.0.0:8383".parse().expect("IPv4"), Some(global)),
            None,
            "o `seeled 0.0.0.0:8383` atende só em IPv4, e o link do IPv6 global \
             mandaria colar um endereço em que ninguém atende"
        );
        assert_eq!(
            global_se_atende("[::]:8383".parse().expect("IPv6"), Some(global)),
            Some(global),
            "o `[::]` atende nas duas famílias, e o link do IPv6 global é o único \
             que alcança de fora sem porta encaminhada: ele não pode sumir"
        );
    }

    #[test]
    fn o_tamanho_volta_escrito_como_alguem_o_escreveria() {
        assert_eq!(tamanho(1024 * 1024 * 1024), "1 GiB");
        assert_eq!(tamanho(64 * 1024 * 1024), "64 MiB");
        assert_eq!(tamanho(1500), "1500 bytes");
    }
}
