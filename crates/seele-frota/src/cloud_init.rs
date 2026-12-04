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
    /// A URL do pacote não é HTTPS, ou tem caractere que não pode.
    UrlDoPacote,
    /// O SHA-256 não tem 64 hex.
    Sha256DoPacote,
    /// A faixa de portas é vazia ou cruza a porta do agente.
    Portas,
}

impl std::fmt::Display for ErroDoCloudInit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UrlDoPacote => "a URL do pacote tem de ser https://, sem espaço nem aspas",
            Self::Sha256DoPacote => "o SHA-256 do pacote tem de ter 64 hexadecimais",
            Self::Portas => "a faixa dos servidores é vazia ou cruza a porta do agente",
        })
    }
}

impl std::error::Error for ErroDoCloudInit {}

fn url_serve(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() <= 512
        && url
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"\"'`\\$;|&<>{}()".contains(&b))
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

/// Escreve o cloud-init.
///
/// # Errors
///
/// Algum valor não passou na conferência.
pub fn gerar(p: &ParaOCloudInit) -> Result<String, ErroDoCloudInit> {
    if !url_serve(&p.url_do_pacote) {
        return Err(ErroDoCloudInit::UrlDoPacote);
    }
    let sha = p.sha256_do_pacote.to_ascii_lowercase();
    if crate::tls::de_hex::<32>(&sha).is_none() {
        return Err(ErroDoCloudInit::Sha256DoPacote);
    }
    if p.portas.is_empty() || p.portas.contains(&p.porta_do_agente) {
        return Err(ErroDoCloudInit::Portas);
    }
    let (primeira, ultima) = (*p.portas.start(), *p.portas.end());
    let regra_do_agente = match p.ip_do_controlador {
        Some(ip) => format!(
            "ufw allow from {ip} to any port {} proto tcp",
            p.porta_do_agente
        ),
        None => format!("ufw allow {}/tcp", p.porta_do_agente),
    };
    let instalar = format!(
        "set -eu\n\
         id seele >/dev/null 2>&1 || useradd --system --no-create-home --home-dir /var/lib/seele-frota --shell /usr/sbin/nologin seele\n\
         mkdir -p /var/lib/seele-frota/servidores /var/lib/seele-frota/agente /etc/seele-frota/servidores\n\
         chown seele:seele /var/lib/seele-frota/servidores\n\
         chmod 0700 /var/lib/seele-frota/agente /etc/seele-frota/servidores\n\
         trabalho=$(mktemp -d)\n\
         curl -fsSL --proto '=https' --retry 5 -o \"$trabalho/pacote.tar.gz\" '{url}'\n\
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
         systemctl enable --now seele-frota-agente.service\n",
        url = p.url_do_pacote,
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
         \x20   content: |\n\
         \x20     SEELE_FROTA_CONTROLADOR={controlador}\n\
         \x20     SEELE_FROTA_FICHA={ficha}\n\
         \x20     SEELE_FROTA_ESCUTA=[::]:{porta}\n\
         \x20     SEELE_FROTA_PORTAS={primeira}-{ultima}\n\
         \x20     SEELE_FROTA_PASTA=/var/lib/seele-frota/agente\n\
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
        controlador = p.controlador.em_hex(),
        ficha = crate::tls::hex(&p.ficha),
        porta = p.porta_do_agente,
        modelo = indentar(UNIDADE_MODELO, 6),
        agente = indentar(UNIDADE_DO_AGENTE, 6),
        journald = indentar(JOURNALD, 6),
        instalar = indentar(&instalar, 6),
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
            "      ExecStart=/usr/local/bin/seeled --cego --proprietario ${DONO} [::]:${PORTA}"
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
