//! **O cloud-init de um host novo**: o que a Vultr roda no primeiro boot para
//! o host virar parte da frota.
//!
//! Ele:
//!
//! 1. cria o usuário de sistema `seele`, dono das pastas dos servidores;
//! 2. escreve `/etc/seele-frota/agente.env` (`0600`) com o alfinete do
//!    controlador e a ficha de registro, a unidade-modelo
//!    `seele-cego@.service` ([`crate::agente::executor::UNIDADE_MODELO`]) e a
//!    unidade do agente;
//! 3. baixa o pacote com o `seeled` e o `seele-frota-agente`, **confere o
//!    SHA-256** e instala os dois em `/usr/local/bin`;
//! 4. liga o `ufw`: SSH, a porta do agente (só do IP do controlador, quando
//!    ele é dado) e a faixa UDP dos servidores;
//! 5. põe teto no registro do systemd ([`JOURNALD`]): sem ele, o journald
//!    toma até 10% do disco (4 GiB), e a conta do disco por servidor
//!    (`controlador::escolha`) perderia esse tanto sem ninguém ver;
//! 6. liga o agente.
//!
//! # O que vai aqui, e o que não vai
//!
//! O `user_data` fica guardado na Vultr e é legível de dentro do host (pelo
//! serviço de metadados) e por quem tem o token da Vultr. Por isso **nenhum
//! segredo duradouro** vai aqui: o alfinete do controlador é público por
//! natureza, e a ficha de registro só serve até o controlador registrar o
//! host (depois o agente está fixado e a ficha não abre nada). O token da
//! Vultr, a chave da frota e a chave do serviço de contas nunca passam por
//! aqui.
//!
//! Tudo o que entra no texto é conferido antes ([`ErroDoCloudInit`]): hex é
//! hex, a URL do pacote é HTTPS sem espaço nem aspas. Nada vindo de pedido de
//! usuário entra no cloud-init.
//!
//! # O host adotado
//!
//! Um host que já existe (a VPS do dono, que a frota não pediu à Vultr) não
//! passa pelo cloud-init: [`gerar_script`] escreve **o mesmo provisionamento**
//! como um script de shell, para rodar como root no host
//! (`seele-frota adotar-host`, ver `docs/implantar-frota.md`). As mesmas
//! unidades, o mesmo `agente.env`, o mesmo firewall e o mesmo teto do
//! journald; o pacote pode vir de uma URL HTTPS ou de um arquivo já copiado
//! para o host, e o SHA-256 é conferido do mesmo jeito. Diferente do
//! `user_data`, o script tem a ficha e não fica guardado em lugar nenhum:
//! ele nasce `0600` e é apagado depois de rodar.

use std::net::IpAddr;
use std::ops::RangeInclusive;

use crate::agente::executor::UNIDADE_MODELO;
use crate::tls::Alfinete;

/// A unidade do agente.
pub const UNIDADE_DO_AGENTE: &str = r"# Escrito pelo cloud-init da frota do SEELE.
[Unit]
Description=SEELE, o agente da frota
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
EnvironmentFile=/etc/seele-frota/agente.env
ExecStart=/usr/local/bin/seele-frota-agente
Restart=always
RestartSec=5
UMask=0077
NoNewPrivileges=yes
ProtectHome=yes
PrivateTmp=yes

[Install]
WantedBy=multi-user.target
";

/// O teto do registro do systemd no host: 500 MiB, o bastante para semanas de
/// registro de vários servidores cegos (eles quase não escrevem), em vez dos
/// 10% do disco do padrão.
pub const JOURNALD: &str = "# Escrito pelo cloud-init da frota do SEELE: o disco é dos servidores.
[Journal]
SystemMaxUse=500M
";

/// O que o cloud-init de um host precisa saber.
#[derive(Debug, Clone)]
pub struct ParaOCloudInit {
    /// O alfinete do certificado do controlador.
    pub controlador: Alfinete,
    /// A ficha de registro deste host.
    pub ficha: [u8; 32],
    /// O IP de onde o controlador fala, para o firewall; `None` abre a porta
    /// do agente para todos (o TLS mútuo continua barrando quem não é o
    /// controlador).
    pub ip_do_controlador: Option<IpAddr>,
    /// A porta TCP do agente.
    pub porta_do_agente: u16,
    /// A faixa UDP dos servidores.
    pub portas: RangeInclusive<u16>,
    /// O pacote `.tar.gz` com `seeled` e `seele-frota-agente` na raiz.
    pub url_do_pacote: String,
    /// O SHA-256 do pacote, 64 hex.
    pub sha256_do_pacote: String,
}

/// Por que o cloud-init não foi escrito.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoCloudInit {
    /// A URL do pacote não é HTTPS (ou, no script de um host adotado, um
    /// caminho absoluto), ou tem caractere que não pode.
    UrlDoPacote,
    /// O SHA-256 não tem 64 hex.
    Sha256DoPacote,
    /// A faixa de portas é vazia ou cruza a porta do agente.
    Portas,
}

impl std::fmt::Display for ErroDoCloudInit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UrlDoPacote => {
                "o pacote tem de ser https:// (ou, num host adotado, um caminho absoluto), \
                 sem espaço nem aspas"
            }
            Self::Sha256DoPacote => "o SHA-256 do pacote tem de ter 64 hexadecimais",
            Self::Portas => "a faixa dos servidores é vazia ou cruza a porta do agente",
        })
    }
}

impl std::error::Error for ErroDoCloudInit {}

fn sem_caractere_perigoso(texto: &str) -> bool {
    texto.len() <= 512
        && texto
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"\"'`\\$;|&<>{}()".contains(&b))
}

fn url_serve(url: &str) -> bool {
    url.starts_with("https://") && sem_caractere_perigoso(url)
}

/// Um caminho absoluto no host, sem `..`: o pacote copiado à mão para um host
/// adotado.
fn caminho_serve(caminho: &str) -> bool {
    caminho.starts_with('/')
        && !caminho.split('/').any(|parte| parte == "..")
        && sem_caractere_perigoso(caminho)
}

fn indentar(texto: &str, espacos: usize) -> String {
    let margem = " ".repeat(espacos);
    texto
        .lines()
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("{margem}{l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// O que já passou na conferência, pronto para entrar no texto.
struct Conferido {
    sha: String,
    primeira: u16,
    ultima: u16,
    regra_do_agente: String,
}

fn conferir(
    p: &ParaOCloudInit,
    pacote_serve: fn(&str) -> bool,
) -> Result<Conferido, ErroDoCloudInit> {
    if !pacote_serve(&p.url_do_pacote) {
        return Err(ErroDoCloudInit::UrlDoPacote);
    }
    let sha = p.sha256_do_pacote.to_ascii_lowercase();
    if crate::tls::de_hex::<32>(&sha).is_none() {
        return Err(ErroDoCloudInit::Sha256DoPacote);
    }
    if p.portas.is_empty() || p.portas.contains(&p.porta_do_agente) {
        return Err(ErroDoCloudInit::Portas);
    }
    let regra_do_agente = match p.ip_do_controlador {
        Some(ip) => format!(
            "ufw allow from {ip} to any port {} proto tcp",
            p.porta_do_agente
        ),
        None => format!("ufw allow {}/tcp", p.porta_do_agente),
    };
    Ok(Conferido {
        sha,
        primeira: *p.portas.start(),
        ultima: *p.portas.end(),
        regra_do_agente,
    })
}

/// O conteúdo do `agente.env`.
fn agente_env(p: &ParaOCloudInit, c: &Conferido) -> String {
    format!(
        "SEELE_FROTA_CONTROLADOR={controlador}\n\
         SEELE_FROTA_FICHA={ficha}\n\
         SEELE_FROTA_ESCUTA=[::]:{porta}\n\
         SEELE_FROTA_PORTAS={primeira}-{ultima}\n\
         SEELE_FROTA_PASTA=/var/lib/seele-frota/agente\n",
        controlador = p.controlador.em_hex(),
        ficha = crate::tls::hex(&p.ficha),
        porta = p.porta_do_agente,
        primeira = c.primeira,
        ultima = c.ultima,
    )
}

/// O corpo da instalação, igual nos dois caminhos: o usuário, as pastas, o
/// pacote conferido, o firewall e o journald. `obter` põe o pacote em
/// `$trabalho/pacote.tar.gz`; `ligar` liga o agente.
fn instalacao(c: &Conferido, obter: &str, ligar: &str) -> String {
    format!(
        "id seele >/dev/null 2>&1 || useradd --system --no-create-home --home-dir /var/lib/seele-frota --shell /usr/sbin/nologin seele\n\
         mkdir -p /var/lib/seele-frota/servidores /var/lib/seele-frota/agente /etc/seele-frota/servidores\n\
         chown seele:seele /var/lib/seele-frota/servidores\n\
         chmod 0700 /var/lib/seele-frota/agente /etc/seele-frota/servidores\n\
         trabalho=$(mktemp -d)\n\
         {obter}\n\
         echo '{sha}  '\"$trabalho/pacote.tar.gz\" | sha256sum -c -\n\
         tar -xzf \"$trabalho/pacote.tar.gz\" -C \"$trabalho\" seeled seele-frota-agente\n\
         install -m 0755 \"$trabalho/seeled\" \"$trabalho/seele-frota-agente\" /usr/local/bin/\n\
         rm -rf \"$trabalho\"\n\
         ufw allow 22/tcp\n\
         {regra_do_agente}\n\
         ufw allow {primeira}:{ultima}/udp\n\
         ufw --force enable\n\
         systemctl restart systemd-journald\n\
         systemctl daemon-reload\n\
         {ligar}\n",
        sha = c.sha,
        regra_do_agente = c.regra_do_agente,
        primeira = c.primeira,
        ultima = c.ultima,
    )
}

fn baixar(url: &str) -> String {
    format!("curl -fsSL --proto '=https' --retry 5 -o \"$trabalho/pacote.tar.gz\" '{url}'")
}

/// Escreve o cloud-init.
///
/// # Errors
///
/// Algum valor não passou na conferência.
pub fn gerar(p: &ParaOCloudInit) -> Result<String, ErroDoCloudInit> {
    let c = conferir(p, url_serve)?;
    let instalar = format!(
        "set -eu\n{}",
        instalacao(
            &c,
            &baixar(&p.url_do_pacote),
            "systemctl enable --now seele-frota-agente.service"
        )
    );
    Ok(format!(
        "#cloud-config\n\
         # Escrito pelo controlador da frota do SEELE (docs/implantar-frota.md).\n\
         # Sem segredo duradouro: a ficha de registro só vale até o controlador\n\
         # registrar este host.\n\
         package_update: true\n\
         packages:\n  - ufw\n  - curl\n  - ca-certificates\n\
         write_files:\n\
         \x20 - path: /etc/seele-frota/agente.env\n\
         \x20   permissions: '0600'\n\
         \x20   owner: root:root\n\
         \x20   content: |\n{env}\n\
         \x20 - path: /etc/systemd/system/seele-cego@.service\n\
         \x20   permissions: '0644'\n\
         \x20   content: |\n{modelo}\n\
         \x20 - path: /etc/systemd/journald.conf.d/seele-frota.conf\n\
         \x20   permissions: '0644'\n\
         \x20   content: |\n{journald}\n\
         \x20 - path: /etc/systemd/system/seele-frota-agente.service\n\
         \x20   permissions: '0644'\n\
         \x20   content: |\n{agente}\n\
         \x20 - path: /root/instalar-seele-frota.sh\n\
         \x20   permissions: '0700'\n\
         \x20   content: |\n{instalar}\n\
         runcmd:\n\
         \x20 - [sh, /root/instalar-seele-frota.sh]\n",
        env = indentar(&agente_env(p, &c), 6),
        modelo = indentar(UNIDADE_MODELO, 6),
        agente = indentar(UNIDADE_DO_AGENTE, 6),
        journald = indentar(JOURNALD, 6),
        instalar = indentar(&instalar, 6),
    ))
}

/// O marcador dos documentos embutidos no script. Entre aspas simples no
/// `<<`: o shell não expande nada dentro (o `${DONO}` da unidade-modelo fica
/// como está).
const FIM: &str = "SEELE_FROTA_FIM";

fn escrever(caminho: &str, modo: &str, conteudo: &str) -> String {
    debug_assert!(!conteudo.lines().any(|l| l == FIM));
    let conteudo = conteudo.trim_end_matches('\n');
    format!(
        "install -m {modo} /dev/null {caminho}\n\
         cat > {caminho} <<'{FIM}'\n{conteudo}\n{FIM}\n"
    )
}

/// Escreve **o provisionamento de um host adotado**: o mesmo do
/// [`gerar`], como um script de shell para rodar como root no host
/// (`sh <arquivo>`). O pacote vem de `url_do_pacote`, que aqui pode ser uma
/// URL HTTPS ou um caminho absoluto no host (o `.tar.gz` copiado antes).
///
/// Rodar de novo é seguro: as unidades e o `agente.env` são reescritos, e o
/// agente é **reiniciado** (não só ligado), para ler a ficha nova de uma
/// segunda adoção.
///
/// **O texto tem a ficha**: grave-o com modo `0600`
/// ([`crate::arquivo::gravar_privado`]) e apague-o depois de rodar.
///
/// # Errors
///
/// Algum valor não passou na conferência.
pub fn gerar_script(p: &ParaOCloudInit) -> Result<String, ErroDoCloudInit> {
    let c = conferir(p, |pacote| url_serve(pacote) || caminho_serve(pacote))?;
    let obter = if url_serve(&p.url_do_pacote) {
        baixar(&p.url_do_pacote)
    } else {
        format!("cp '{}' \"$trabalho/pacote.tar.gz\"", p.url_do_pacote)
    };
    Ok(format!(
        "#!/bin/sh\n\
         # Escrito por `seele-frota adotar-host` (docs/implantar-frota.md): o\n\
         # provisionamento do cloud-init da frota, para um host que já existe.\n\
         # TEM A FICHA DE REGISTRO: não copie para outro lugar, e apague depois\n\
         # de rodar.\n\
         set -eu\n\
         [ \"$(id -u)\" = 0 ] || {{ echo 'rode como root' >&2; exit 1; }}\n\
         export DEBIAN_FRONTEND=noninteractive\n\
         apt-get update -q\n\
         apt-get install -y -q ufw curl ca-certificates\n\
         mkdir -p /etc/seele-frota /etc/systemd/journald.conf.d\n\
         chmod 0700 /etc/seele-frota\n\
         {env}\
         {modelo}\
         {journald}\
         {agente}\
         {instalar}\
         systemctl --no-pager --lines=0 status seele-frota-agente.service\n",
        env = escrever("/etc/seele-frota/agente.env", "0600", &agente_env(p, &c)),
        modelo = escrever(
            "/etc/systemd/system/seele-cego@.service",
            "0644",
            UNIDADE_MODELO
        ),
        journald = escrever(
            "/etc/systemd/journald.conf.d/seele-frota.conf",
            "0644",
            JOURNALD
        ),
        agente = escrever(
            "/etc/systemd/system/seele-frota-agente.service",
            "0644",
            UNIDADE_DO_AGENTE
        ),
        instalar = instalacao(
            &c,
            &obter,
            "systemctl enable seele-frota-agente.service\n\
             systemctl restart seele-frota-agente.service"
        ),
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn base() -> ParaOCloudInit {
        ParaOCloudInit {
            controlador: Alfinete([0xcd; 32]),
            ficha: [0x11; 32],
            ip_do_controlador: Some("198.51.100.4".parse().unwrap()),
            porta_do_agente: 8443,
            portas: 9000..=9499,
            url_do_pacote: "https://github.com/DATA-AND-DEV/SEELE/releases/download/v2.0.2/seele-frota-linux-x86_64.tar.gz".into(),
            sha256_do_pacote: "AB".repeat(32),
        }
    }

    #[test]
    fn tem_o_que_o_host_precisa() {
        let texto = gerar(&base()).unwrap();
        assert!(texto.starts_with("#cloud-config\n"));
        assert!(texto.contains(&format!("SEELE_FROTA_CONTROLADOR={}", "cd".repeat(32))));
        assert!(texto.contains(&format!("SEELE_FROTA_FICHA={}", "11".repeat(32))));
        assert!(texto.contains("SEELE_FROTA_PORTAS=9000-9499"));
        assert!(texto.contains(&format!("echo '{}  '", "ab".repeat(32))));
        assert!(texto.contains("sha256sum -c -"));
        assert!(texto.contains("ufw allow from 198.51.100.4 to any port 8443 proto tcp"));
        assert!(texto.contains("ufw allow 9000:9499/udp"));
        assert!(texto.contains(
            "      ExecStart=/usr/local/bin/seeled --cego --proprietario ${DONO} [::]:${PORTA} --anunciar --mods /var/lib/seele-frota/servidores/%i\n"
        ));
        assert!(texto.contains("systemctl enable --now seele-frota-agente.service"));
        assert!(texto.contains("/etc/systemd/journald.conf.d/seele-frota.conf"));
        assert!(texto.contains("      SystemMaxUse=500M"));
        // Sem linha com tabulação, e cada bloco de conteúdo indentado.
        assert!(!texto.contains('\t'));
        for linha in texto
            .lines()
            .skip_while(|l| !l.contains("content: |"))
            .skip(1)
            .take(3)
        {
            assert!(linha.starts_with("      "), "{linha:?}");
        }
    }

    #[test]
    fn sem_o_ip_do_controlador_a_porta_abre_para_todos() {
        let mut p = base();
        p.ip_do_controlador = None;
        assert!(gerar(&p).unwrap().contains("ufw allow 8443/tcp"));
    }

    #[test]
    fn o_script_do_host_adotado_faz_o_mesmo_que_o_cloud_init() {
        let mut p = base();
        p.url_do_pacote = "/root/seele-frota-linux-x86_64.tar.gz".into();
        let script = gerar_script(&p).unwrap();
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains("set -eu\n"));
        // O mesmo agente.env, num arquivo que nasce 0600 antes de receber a ficha.
        let env = script.find("install -m 0600 /dev/null /etc/seele-frota/agente.env\n");
        let ficha = script.find(&format!("SEELE_FROTA_FICHA={}", "11".repeat(32)));
        assert!(env.unwrap() < ficha.unwrap());
        assert!(script.contains(&format!("SEELE_FROTA_CONTROLADOR={}", "cd".repeat(32))));
        assert!(script.contains("SEELE_FROTA_PORTAS=9000-9499"));
        // As mesmas unidades, sem indentação e sem expandir o ${DONO}.
        assert!(
            script.contains("cat > /etc/systemd/system/seele-cego@.service <<'SEELE_FROTA_FIM'")
        );
        assert!(script.contains(
            "\nExecStart=/usr/local/bin/seeled --cego --proprietario ${DONO} [::]:${PORTA} --anunciar --mods /var/lib/seele-frota/servidores/%i\n"
        ));
        assert!(script.contains("\nExecStart=/usr/local/bin/seele-frota-agente\n"));
        assert!(script.contains("\nSystemMaxUse=500M\nSEELE_FROTA_FIM\n"));
        // O pacote copiado, conferido pelo SHA-256 antes de instalar.
        let copia =
            script.find("cp '/root/seele-frota-linux-x86_64.tar.gz' \"$trabalho/pacote.tar.gz\"");
        let conferencia = script.find("sha256sum -c -");
        let instalacao = script.find("install -m 0755 \"$trabalho/seeled\"");
        assert!(copia.unwrap() < conferencia.unwrap());
        assert!(conferencia.unwrap() < instalacao.unwrap());
        assert!(!script.contains("curl -fsSL"));
        // O mesmo firewall, e o agente reiniciado (lê a ficha de uma segunda adoção).
        assert!(script.contains("ufw allow from 198.51.100.4 to any port 8443 proto tcp"));
        assert!(script.contains("ufw allow 9000:9499/udp"));
        assert!(script.contains("systemctl restart seele-frota-agente.service"));
        // Cada documento embutido fecha.
        let aberturas = script.matches("<<'SEELE_FROTA_FIM'").count();
        let fechos = script.lines().filter(|l| *l == "SEELE_FROTA_FIM").count();
        assert_eq!((aberturas, fechos), (4, 4));
    }

    #[test]
    fn o_script_e_shell_valido() {
        use std::io::Write as _;
        let mut p = base();
        p.url_do_pacote = "/root/seele-frota-linux-x86_64.tar.gz".into();
        let mut sh = std::process::Command::new("sh")
            .arg("-n")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        sh.stdin
            .take()
            .unwrap()
            .write_all(gerar_script(&p).unwrap().as_bytes())
            .unwrap();
        assert!(sh.wait().unwrap().success());
    }

    #[test]
    fn o_script_tambem_baixa_pela_url() {
        let script = gerar_script(&base()).unwrap();
        assert!(script.contains("curl -fsSL --proto '=https'"));
        assert!(script.contains("sha256sum -c -"));
    }

    #[test]
    fn o_cloud_init_nao_aceita_caminho_e_o_script_recusa_o_torto() {
        let mut p = base();
        p.url_do_pacote = "/root/pacote.tar.gz".into();
        assert_eq!(gerar(&p).unwrap_err(), ErroDoCloudInit::UrlDoPacote);
        for torto in [
            "root/pacote.tar.gz",
            "/root/../etc/x",
            "/root/pa'cote",
            "/root/a b",
        ] {
            p.url_do_pacote = torto.into();
            assert_eq!(
                gerar_script(&p).unwrap_err(),
                ErroDoCloudInit::UrlDoPacote,
                "{torto}"
            );
        }
    }

    #[test]
    fn recusa_o_que_nao_serve() {
        let mut p = base();
        p.url_do_pacote = "http://x/pacote".into();
        assert_eq!(gerar(&p).unwrap_err(), ErroDoCloudInit::UrlDoPacote);
        p.url_do_pacote = "https://x/pa'cote; rm -rf /".into();
        assert_eq!(gerar(&p).unwrap_err(), ErroDoCloudInit::UrlDoPacote);
        let mut p = base();
        p.sha256_do_pacote = "zz".into();
        assert_eq!(gerar(&p).unwrap_err(), ErroDoCloudInit::Sha256DoPacote);
        let mut p = base();
        p.porta_do_agente = 9100;
        assert_eq!(gerar(&p).unwrap_err(), ErroDoCloudInit::Portas);
    }
}
