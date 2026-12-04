//! `seele-contas` — sobe o serviço de contas. Ver `docs/implantar-contas.md`.
//!
//! ```text
//! seele-contas --banco /var/lib/seele-contas/contas.db \
//!     --url-publica https://contas.seele.exemplo --confiar-proxy \
//!     --origem https://seele.exemplo \
//!     --correio smtp --smtp-host smtp.exemplo.com --smtp-remetente contas@seele.exemplo \
//!     --smtp-usuario contas@seele.exemplo        # senha em SEELE_CONTAS_SMTP_SENHA
//!     --planos /etc/seele-contas/planos.toml \
//!     --chave-do-servico /etc/seele-contas/servico.chave
//!
//! seele-contas conceder --banco … --planos … --email ana@exemplo.com --plano premium --dias 30
//! seele-contas conceder --banco … --email ana@exemplo.com --nome serginho --codigo XXXXX-…
//! seele-contas revogar  --banco … --planos … --email ana@exemplo.com
//! seele-contas revogar  --banco … --nome serginho
//! seele-contas conceder --banco … --email dono@exemplo.com --beta
//! seele-contas revogar  --banco … --email dono@exemplo.com --beta
//! seele-contas listar   --banco … [--email ana@exemplo.com]
//! seele-contas conceder --banco … --email amigo@exemplo.com --beta --sem-isencao
//! seele-contas revogar  --banco … --beta --convite 7
//! seele-contas convite criar    --banco … [--usos 1] [--dias 14] [--nota "…"]
//! seele-contas convite listar   --banco …
//! seele-contas convite cancelar --banco … --numero 7
//! seele-contas beta-teto --banco … [30]
//! seele-contas admin conceder --banco … --email dono@exemplo.com
//! seele-contas admin revogar  --banco … --email dono@exemplo.com
//! seele-contas admin listar   --banco …
//! seele-contas chave-publica --chave-do-servico /etc/seele-contas/servico.chave
//! ```

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use seele_contas::{
    administracao, ChaveDoServico, Config, Correio, CorreioRegistro, Limites, ModoTls,
    ParametrosArgon, Planos, Plataforma, Relogio, Servico, Smtp,
};

/// De quanto em quanto tempo a fila de e-mail e a limpeza rodam.
const INTERVALO_DO_ENTREGADOR: Duration = Duration::from_secs(2);

/// O `Reply-To` padrão: o endereço de contato que o site já usa.
const RESPONDER_PARA_PADRAO: &str = "contact@seele.sh";

/// O remetente do modo registrar quando não vem `--smtp-remetente`.
const REMETENTE_DO_REGISTRO: &str = "contas@seele.sh";

/// A variável de ambiente da senha do SMTP: nunca em argumento, que qualquer
/// usuário da máquina lê em `ps`.
const VARIAVEL_DA_SENHA: &str = "SEELE_CONTAS_SMTP_SENHA";

const AJUDA: &str = "\
seele-contas — o serviço de contas do SEELE

  --banco ARQUIVO          o SQLite (padrão: contas.db)
  --escuta ENDEREÇO        onde ouvir HTTP (padrão: 127.0.0.1:8390)
  --url-publica URL        o endereço público, para o link do e-mail (obrigatório)
  --confiar-proxy          ler o IP do X-Forwarded-For quando a conexão vem desta máquina
  --origem ORIGEM          uma origem de navegador que pode chamar a API (repetível)
  --correio registrar|smtp como mandar e-mail (obrigatório)
  --registro ARQUIVO       no modo registrar, o arquivo (padrão: a saída de erro)
  --smtp-host HOST
  --smtp-porta PORTA       (padrão: 465 implícito, 587 starttls, 25 local)
  --smtp-modo implicito|starttls|local   (padrão: starttls)
  --smtp-remetente E-MAIL  o endereço do From (sai como «SEELE <E-MAIL>»)
  --smtp-usuario USUÁRIO   a senha vai em SEELE_CONTAS_SMTP_SENHA
  --responder-para E-MAIL  o Reply-To (padrão: contact@seele.sh)

  A plataforma (Premium, família, nomes; desligada por padrão):
  --premium-ligado         liga a chave geral do Premium (sem ela, contratar dá 403)
  --planos ARQUIVO         o planos.toml com os números (padrão: nenhum plano)
  --chave-do-servico ARQUIVO  a chave Ed25519 do serviço (criada com modo 600 se não existe)
  --chave-da-frota HEX64   a chave pública da frota, para as rotas /interno/
  --admin-no-painel        liga a Administração da turma beta no painel (rotas /v1/admin/*)
  --ajuda

  Subcomandos locais (sem rota HTTP), com --banco e, onde o plano importa, --planos:
  conceder --email E-MAIL --plano ID [--dias N]
  conceder --email E-MAIL --nome NOME --codigo CÓDIGO [--dias N]
  revogar  --email E-MAIL        (a assinatura)
  revogar  --nome NOME
  conceder --email E-MAIL --beta [--sem-isencao]
                           (turma beta; sem --sem-isencao, também sem o uso justo de tráfego)
  revogar  --email E-MAIL --beta   (tira a turma e a isenção)
  revogar  --beta --convite Nº     (tira da turma todos que entraram pelo convite, e o cancela)
  listar   [--email E-MAIL]
  convite criar [--usos N] [--dias N] [--nota TEXTO]   (o link e o código, uma vez só)
  convite listar
  convite cancelar --numero Nº
  beta-teto [N]                    (mostra ou muda o teto da turma; padrão 30)
  admin conceder --email E-MAIL | admin revogar --email E-MAIL | admin listar
  chave-publica --chave-do-servico ARQUIVO   (imprime a pública, para o planos.toml)
";

struct Opcoes {
    banco: PathBuf,
    escuta: SocketAddr,
    url_publica: Option<String>,
    confiar_proxy: bool,
    origens: Vec<String>,
    correio: Option<String>,
    registro: Option<PathBuf>,
    smtp_host: Option<String>,
    smtp_porta: Option<u16>,
    smtp_modo: ModoTls,
    smtp_remetente: Option<String>,
    smtp_usuario: Option<String>,
    responder_para: String,
    premium_ligado: bool,
    planos: Option<PathBuf>,
    chave_do_servico: Option<PathBuf>,
    chave_da_frota: Option<[u8; 32]>,
    // Os subcomandos.
    email: Option<String>,
    plano: Option<String>,
    dias: Option<u32>,
    nome: Option<String>,
    codigo: Option<String>,
    /// `conceder --beta` e `revogar --beta`: a turma beta.
    beta: bool,
    /// `conceder --beta --sem-isencao`: só a turma, com o uso justo.
    sem_isencao: bool,
    /// `--admin-no-painel`: as rotas `/v1/admin/*`.
    admin_no_painel: bool,
    /// O subcomando de `convite` e `admin`.
    sub: Option<String>,
    /// `convite criar --usos`.
    usos: Option<u32>,
    /// `convite criar --nota`.
    nota: Option<String>,
    /// `convite cancelar --numero` e `revogar --beta --convite`.
    numero: Option<i64>,
    /// O teto de `beta-teto N`.
    teto: Option<u32>,
}

/// O que fazer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Comando {
    Servir,
    Conceder,
    Revogar,
    Listar,
    ChavePublica,
    Convite,
    BetaTeto,
    Admin,
}

enum Leitura {
    Rodar(Comando, Box<Opcoes>),
    Ajuda,
}

/// 64 caracteres hexadecimais → 32 bytes.
fn de_hex64(texto: &str) -> Option<[u8; 32]> {
    let bytes = texto.trim().as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut saida = [0_u8; 32];
    for (byte, par) in saida.iter_mut().zip(bytes.chunks_exact(2)) {
        let texto = std::str::from_utf8(par).ok()?;
        *byte = u8::from_str_radix(texto, 16).ok()?;
    }
    Some(saida)
}

fn ler_argumentos() -> Result<Leitura, String> {
    let mut o = Opcoes {
        banco: PathBuf::from("contas.db"),
        escuta: SocketAddr::from(([127, 0, 0, 1], 8390)),
        url_publica: None,
        confiar_proxy: false,
        origens: Vec::new(),
        correio: None,
        registro: None,
        smtp_host: None,
        smtp_porta: None,
        smtp_modo: ModoTls::StartTls,
        smtp_remetente: None,
        smtp_usuario: None,
        responder_para: RESPONDER_PARA_PADRAO.to_owned(),
        premium_ligado: false,
        planos: None,
        chave_do_servico: None,
        chave_da_frota: None,
        email: None,
        plano: None,
        dias: None,
        nome: None,
        codigo: None,
        beta: false,
        sem_isencao: false,
        admin_no_painel: false,
        sub: None,
        usos: None,
        nota: None,
        numero: None,
        teto: None,
    };
    let mut argumentos = std::env::args().skip(1).peekable();
    let comando = match argumentos.peek().map(String::as_str) {
        Some("conceder") => Comando::Conceder,
        Some("revogar") => Comando::Revogar,
        Some("listar") => Comando::Listar,
        Some("chave-publica") => Comando::ChavePublica,
        Some("convite") => Comando::Convite,
        Some("beta-teto") => Comando::BetaTeto,
        Some("admin") => Comando::Admin,
        _ => Comando::Servir,
    };
    if comando != Comando::Servir {
        argumentos.next();
    }
    if matches!(comando, Comando::Convite | Comando::Admin) {
        o.sub = argumentos.next_if(|a| !a.starts_with("--"));
    }
    if comando == Comando::BetaTeto {
        if let Some(n) = argumentos.next_if(|a| !a.starts_with("--")) {
            o.teto = Some(
                n.parse()
                    .map_err(|_| "beta-teto pede um número".to_owned())?,
            );
        }
    }
    while let Some(argumento) = argumentos.next() {
        let mut valor = |nome: &str| {
            argumentos
                .next()
                .ok_or_else(|| format!("{nome} pede um valor"))
        };
        match argumento.as_str() {
            "--banco" => o.banco = PathBuf::from(valor("--banco")?),
            "--escuta" => {
                o.escuta = valor("--escuta")?
                    .parse()
                    .map_err(|_| "--escuta pede um endereço, como 127.0.0.1:8390".to_owned())?;
            }
            "--url-publica" => o.url_publica = Some(valor("--url-publica")?),
            "--confiar-proxy" => o.confiar_proxy = true,
            "--origem" => o.origens.push(valor("--origem")?),
            "--correio" => o.correio = Some(valor("--correio")?),
            "--registro" => o.registro = Some(PathBuf::from(valor("--registro")?)),
            "--smtp-host" => o.smtp_host = Some(valor("--smtp-host")?),
            "--smtp-porta" => {
                o.smtp_porta = Some(
                    valor("--smtp-porta")?
                        .parse()
                        .map_err(|_| "--smtp-porta pede um número".to_owned())?,
                );
            }
            "--smtp-modo" => {
                o.smtp_modo = match valor("--smtp-modo")?.as_str() {
                    "implicito" => ModoTls::Implicito,
                    "starttls" => ModoTls::StartTls,
                    "local" => ModoTls::SemTlsLocal,
                    outro => return Err(format!("--smtp-modo não conhece {outro}")),
                };
            }
            "--smtp-remetente" => o.smtp_remetente = Some(valor("--smtp-remetente")?),
            "--smtp-usuario" => o.smtp_usuario = Some(valor("--smtp-usuario")?),
            "--responder-para" => o.responder_para = valor("--responder-para")?,
            "--premium-ligado" => o.premium_ligado = true,
            "--planos" => o.planos = Some(PathBuf::from(valor("--planos")?)),
            "--chave-do-servico" => {
                o.chave_do_servico = Some(PathBuf::from(valor("--chave-do-servico")?));
            }
            "--chave-da-frota" => {
                o.chave_da_frota = Some(
                    de_hex64(&valor("--chave-da-frota")?)
                        .ok_or("--chave-da-frota pede a chave pública em 64 hexadecimais")?,
                );
            }
            "--email" => o.email = Some(valor("--email")?),
            "--plano" => o.plano = Some(valor("--plano")?),
            "--dias" => {
                o.dias = Some(
                    valor("--dias")?
                        .parse()
                        .map_err(|_| "--dias pede um número".to_owned())?,
                );
            }
            "--nome" => o.nome = Some(valor("--nome")?),
            "--codigo" => o.codigo = Some(valor("--codigo")?),
            "--beta" => o.beta = true,
            "--sem-isencao" => o.sem_isencao = true,
            "--admin-no-painel" => o.admin_no_painel = true,
            "--usos" => {
                o.usos = Some(
                    valor("--usos")?
                        .parse()
                        .map_err(|_| "--usos pede um número".to_owned())?,
                );
            }
            "--nota" => o.nota = Some(valor("--nota")?),
            "--numero" | "--convite" => {
                o.numero = Some(
                    valor("--numero")?
                        .parse()
                        .map_err(|_| "--numero e --convite pedem o nº do convite".to_owned())?,
                );
            }
            "--ajuda" | "-h" | "--help" => return Ok(Leitura::Ajuda),
            outro => return Err(format!("não conheço {outro}")),
        }
    }
    Ok(Leitura::Rodar(comando, Box::new(o)))
}

fn montar_correio(o: &Opcoes) -> Result<Arc<dyn Correio>, String> {
    match o.correio.as_deref() {
        Some("registrar") => {
            eprintln!(
                "seele-contas: correio no modo registrar — o link de confirmação vai para o \
                 registro, não para a pessoa. Só para testar a implantação."
            );
            let registro = match &o.registro {
                Some(arquivo) => CorreioRegistro::no_arquivo(arquivo.clone()),
                None => CorreioRegistro::na_saida(),
            };
            Ok(Arc::new(registro.com_remetente(
                o.smtp_remetente.as_deref().unwrap_or(REMETENTE_DO_REGISTRO),
                Some(&o.responder_para),
            )?))
        }
        Some("smtp") => {
            let host = o
                .smtp_host
                .as_deref()
                .ok_or("--correio smtp pede --smtp-host")?;
            let remetente = o
                .smtp_remetente
                .as_deref()
                .ok_or("--correio smtp pede --smtp-remetente")?;
            let porta = o.smtp_porta.unwrap_or(match o.smtp_modo {
                ModoTls::Implicito => 465,
                ModoTls::StartTls => 587,
                ModoTls::SemTlsLocal => 25,
            });
            let credenciais = match &o.smtp_usuario {
                Some(usuario) => {
                    let senha = std::env::var(VARIAVEL_DA_SENHA).map_err(|_| {
                        format!("--smtp-usuario pede a senha em {VARIAVEL_DA_SENHA}")
                    })?;
                    Some((usuario.clone(), senha))
                }
                None => None,
            };
            Ok(Arc::new(
                Smtp::novo(host, porta, o.smtp_modo, remetente, credenciais)?
                    .com_responder_para(Some(&o.responder_para))?,
            ))
        }
        Some(outro) => Err(format!("--correio não conhece {outro} (registrar ou smtp)")),
        None => Err("falta --correio (registrar ou smtp)".to_owned()),
    }
}

fn main() -> ExitCode {
    let opcoes = match ler_argumentos() {
        Ok(Leitura::Ajuda) => {
            print!("{AJUDA}");
            return ExitCode::SUCCESS;
        }
        Ok(Leitura::Rodar(comando, opcoes)) => (comando, opcoes),
        Err(erro) => {
            eprintln!("seele-contas: {erro}\n\n{AJUDA}");
            return ExitCode::FAILURE;
        }
    };
    let (comando, opcoes) = opcoes;
    let resultado = match comando {
        Comando::Servir => rodar(&opcoes),
        Comando::Conceder
        | Comando::Revogar
        | Comando::Listar
        | Comando::Convite
        | Comando::BetaTeto
        | Comando::Admin => {
            administrar(comando, &opcoes).map(|texto| println!("{}", texto.trim_end()))
        }
        Comando::ChavePublica => chave_publica(&opcoes),
    };
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("seele-contas: {erro}");
            ExitCode::FAILURE
        }
    }
}

fn rodar(o: &Opcoes) -> Result<(), String> {
    let url_publica = o
        .url_publica
        .as_deref()
        .ok_or("falta --url-publica (o endereço do link de confirmação)")?
        .trim_end_matches('/')
        .to_owned();
    if !(url_publica.starts_with("https://") || url_publica.starts_with("http://")) {
        return Err(format!(
            "--url-publica precisa de http(s)://, e veio {url_publica}"
        ));
    }
    let correio = montar_correio(o)?;
    let plataforma = montar_plataforma(o)?;
    if o.premium_ligado {
        eprintln!("seele-contas: o Premium está LIGADO (--premium-ligado)");
    }
    let config = Config {
        banco: o.banco.clone(),
        url_publica,
        argon: ParametrosArgon::padrao(),
        confiar_proxy: o.confiar_proxy,
        limites: Limites::padrao(),
        origens: o.origens.clone(),
        premium_ligado: o.premium_ligado,
        plataforma,
    };
    let servico = Servico::abrir(config, correio, Relogio::sistema()).map_err(|e| e.to_string())?;
    let executor = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    executor.block_on(async move {
        let ouvinte = tokio::net::TcpListener::bind(o.escuta)
            .await
            .map_err(|e| format!("ouvir em {}: {e}", o.escuta))?;
        let endereco = ouvinte.local_addr().map_err(|e| e.to_string())?;
        eprintln!("seele-contas: ouvindo em {endereco}");
        let entregador = {
            let servico = servico.clone();
            async move {
                loop {
                    servico.entregar_correio().await;
                    servico.limpar();
                    tokio::time::sleep(INTERVALO_DO_ENTREGADOR).await;
                }
            }
        };
        tokio::select! {
            () = seele_contas::servir(ouvinte, servico.clone()) => {}
            () = entregador => {}
            () = desligar() => eprintln!("seele-contas: desligando"),
        }
        Ok(())
    })
}

fn ler_planos(o: &Opcoes) -> Result<Planos, String> {
    match &o.planos {
        Some(caminho) => Planos::do_arquivo(caminho),
        None => Ok(Planos::default()),
    }
}

/// Os planos e as chaves. A chave do serviço é criada (modo `600`) se o
/// arquivo não existe; e, se o `planos.toml` publica uma pública, ela tem de
/// ser a desta chave. Só a pública aparece na saída.
fn montar_plataforma(o: &Opcoes) -> Result<Plataforma, String> {
    let planos = ler_planos(o)?;
    let chave_do_servico = match &o.chave_do_servico {
        Some(caminho) => {
            let (chave, gerada) = ChaveDoServico::ler_ou_gerar(caminho)?;
            if gerada {
                eprintln!(
                    "seele-contas: chave do serviço nova em {} (modo 600)",
                    caminho.display()
                );
            }
            match &planos.chave_publica_do_servico {
                Some(publicada) if *publicada != chave.publica_em_texto() => {
                    return Err(format!(
                        "o planos.toml publica a chave {publicada}, e a chave do serviço em {} \
                         é outra ({}): quem confere a credencial recusaria tudo",
                        caminho.display(),
                        chave.publica_em_texto()
                    ));
                }
                Some(_) => {}
                None => eprintln!(
                    "seele-contas: publique no planos.toml: chave_publica_do_servico = \"{}\"",
                    chave.publica_em_texto()
                ),
            }
            Some(chave)
        }
        None => {
            eprintln!(
                "seele-contas: sem --chave-do-servico, a credencial Premium e a resolução de \
                 nomes respondem 503"
            );
            None
        }
    };
    Ok(Plataforma {
        planos,
        chave_do_servico,
        chave_da_frota: o.chave_da_frota,
        admin_no_painel: o.admin_no_painel,
    })
}

/// `conceder`, `revogar` e `listar`: escrevem no banco direto, sem HTTP.
fn administrar(comando: Comando, o: &Opcoes) -> Result<String, String> {
    let agora = Relogio::sistema().agora();
    let planos = ler_planos(o);
    let email = || o.email.as_deref().ok_or("falta --email");
    match comando {
        Comando::Conceder if o.beta => {
            if o.plano.is_some() || o.nome.is_some() {
                return Err("conceder --beta não vai junto com --plano nem --nome".to_owned());
            }
            administracao::conceder_beta_com(&o.banco, email()?, !o.sem_isencao, agora)
        }
        Comando::Revogar if o.beta => {
            if o.nome.is_some() {
                return Err("revogar --beta não vai junto com --nome".to_owned());
            }
            match o.numero {
                Some(convite) => administracao::revogar_beta_do_convite(&o.banco, convite, agora),
                None => administracao::revogar_beta(&o.banco, email()?),
            }
        }
        Comando::Convite => match o.sub.as_deref() {
            Some("criar") => {
                administracao::criar_convite(&o.banco, o.usos, o.dias, o.nota.as_deref(), agora)
            }
            Some("listar") => administracao::listar_convites(&o.banco, agora),
            Some("cancelar") => {
                let numero = o.numero.ok_or("convite cancelar pede --numero")?;
                administracao::cancelar_convite(&o.banco, numero, agora)
            }
            _ => Err("convite pede criar, listar ou cancelar".to_owned()),
        },
        Comando::BetaTeto => administracao::teto_da_turma(&o.banco, o.teto, agora),
        Comando::Admin => match o.sub.as_deref() {
            Some("conceder") => administracao::conceder_admin(&o.banco, email()?, agora),
            Some("revogar") => administracao::revogar_admin(&o.banco, email()?),
            Some("listar") => administracao::listar_admins(&o.banco),
            _ => Err("admin pede conceder, revogar ou listar".to_owned()),
        },
        Comando::Conceder => match (&o.plano, &o.nome) {
            (Some(plano), None) => {
                administracao::conceder_plano(&o.banco, &planos?, email()?, plano, o.dias, agora)
            }
            (None, Some(nome)) => {
                let codigo = o.codigo.as_deref().ok_or("conceder --nome pede --codigo")?;
                administracao::conceder_nome(&o.banco, email()?, nome, codigo, o.dias, agora)
            }
            _ => Err("conceder pede --plano ou --nome (um dos dois)".to_owned()),
        },
        Comando::Revogar => match &o.nome {
            Some(nome) => administracao::revogar_nome(&o.banco, nome),
            None => administracao::revogar_plano(&o.banco, &planos?, email()?, agora),
        },
        Comando::Listar => administracao::listar(&o.banco, o.email.as_deref()),
        Comando::Servir | Comando::ChavePublica => Err("comando errado".to_owned()),
    }
}

/// `chave-publica`: imprime a pública da chave do serviço (criando-a se não
/// existe), para o `planos.toml`. A semente nunca sai.
fn chave_publica(o: &Opcoes) -> Result<(), String> {
    let caminho = o
        .chave_do_servico
        .as_deref()
        .ok_or("chave-publica pede --chave-do-servico")?;
    let (chave, gerada) = ChaveDoServico::ler_ou_gerar(caminho)?;
    if gerada {
        eprintln!(
            "seele-contas: chave do serviço nova em {} (modo 600)",
            caminho.display()
        );
    }
    println!("{}", chave.publica_em_texto());
    Ok(())
}

/// Espera o Ctrl-C ou, no Unix, o SIGTERM do systemd. Todo o estado já está no
/// banco: parar no meio não perde nada.
async fn desligar() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut termino) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = termino.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
