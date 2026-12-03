//! `seele-contas` — sobe o serviço de contas. Ver `docs/implantar-contas.md`.
//!
//! ```text
//! seele-contas --banco /var/lib/seele-contas/contas.db \
//!     --url-publica https://contas.seele.exemplo --confiar-proxy \
//!     --origem https://seele.exemplo \
//!     --correio smtp --smtp-host smtp.exemplo.com --smtp-remetente contas@seele.exemplo \
//!     --smtp-usuario contas@seele.exemplo        # senha em SEELE_CONTAS_SMTP_SENHA
//! ```

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use seele_contas::{
    Config, Correio, CorreioRegistro, Limites, ModoTls, ParametrosArgon, Relogio, Servico, Smtp,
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
  --ajuda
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
}

enum Leitura {
    Rodar(Box<Opcoes>),
    Ajuda,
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
    };
    let mut argumentos = std::env::args().skip(1);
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
            "--ajuda" | "-h" | "--help" => return Ok(Leitura::Ajuda),
            outro => return Err(format!("não conheço {outro}")),
        }
    }
    Ok(Leitura::Rodar(Box::new(o)))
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
        Ok(Leitura::Rodar(opcoes)) => opcoes,
        Err(erro) => {
            eprintln!("seele-contas: {erro}\n\n{AJUDA}");
            return ExitCode::FAILURE;
        }
    };
    match rodar(&opcoes) {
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
    let config = Config {
        banco: o.banco.clone(),
        url_publica,
        argon: ParametrosArgon::padrao(),
        confiar_proxy: o.confiar_proxy,
        limites: Limites::padrao(),
        origens: o.origens.clone(),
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
