//! **Quem roda os servidores cegos no host.**
//!
//! # Por que systemd, e não processos filhos do agente
//!
//! Cada servidor é uma instância da unidade-modelo `seele-cego@.service`
//! ([`UNIDADE_MODELO`]), com a porta e o dono num arquivo de ambiente
//! próprio (`/etc/seele-frota/servidores/<id>.env`) e a pasta de dados
//! própria (`/var/lib/seele-frota/servidores/<id>`). Escolhido assim porque:
//!
//! - **o agente pode cair, ser atualizado ou reiniciar sem derrubar nenhum
//!   servidor**: os servidores não são filhos dele;
//! - o systemd já reinicia quem cai (`Restart=on-failure`), religa tudo
//!   quando o host volta (`enable`) e guarda o registro de cada um no
//!   journal;
//! - o endurecimento é o mesmo do `seeled.service` do `install.sh`, unidade
//!   por unidade, com `ReadWritePaths` só na pasta daquele servidor: um
//!   servidor não lê a pasta do vizinho.
//!
//! O preço é o agente rodar como root (para o `systemctl` e o `runuser`). Ele
//! só aceita conexão do controlador (TLS mútuo de [`crate::tls`]) e só executa
//! programas fixos, com argumentos que já passaram pela forma estrita do
//! [`IdDoServidor`]; nada vindo do fio vira comando de shell.
//!
//! «Dormir» é `systemctl disable --now` (não volta no reinício, os dados
//! ficam); «parar» é só `stop` (volta no reinício); «acordar» é `enable
//! --now`; «apagar» é `disable --now` e remover a pasta e o arquivo de
//! ambiente.
//!
//! # O convite de dono
//!
//! Sai do `seeled convite --dono --endereco <ip>:<porta>` rodado **antes** da
//! primeira subida, como no `install.sh`: um `seeled` sem convite nenhum no
//! banco aceitaria qualquer um que chegasse primeiro. A subida é com
//! `--cego` (o banco nasce cego) e `--proprietario <impressão da chave de
//! quem pediu>` (ADR 0064).
//!
//! # As ordens do dono
//!
//! Aparência e mods chegam assinados pelo navegador do dono e são deixados na
//! pasta `ordens-do-dono/` do servidor, um arquivo por ordem. **O `seeled` da
//! 2.0.2 ainda não lê essa pasta**: consumir a ordem (conferir a assinatura do
//! dono e aplicar como se o dono tivesse mandado pelo app) é trabalho do
//! servidor, fora desta frente. Ver `docs/implantar-frota.md`.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use crate::ordens::IdDoServidor;

/// A unidade-modelo do systemd, uma instância por servidor. O
/// [`crate::cloud_init`] a escreve em `/etc/systemd/system/seele-cego@.service`.
pub const UNIDADE_MODELO: &str = r"# Escrito pelo cloud-init da frota do SEELE. Uma instância por servidor:
#   systemctl status seele-cego@<id>
[Unit]
Description=SEELE, servidor cego da frota (%i)
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=seele
Group=seele
EnvironmentFile=/etc/seele-frota/servidores/%i.env
WorkingDirectory=/var/lib/seele-frota/servidores/%i
Environment=SEELE_DB=/var/lib/seele-frota/servidores/%i/seele.db
ExecStart=/usr/local/bin/seeled --cego --proprietario ${DONO} [::]:${PORTA}
Restart=on-failure
RestartSec=5
UMask=0077
LimitNOFILE=65536

NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=/var/lib/seele-frota/servidores/%i
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
ProtectProc=invisible
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
RemoveIPC=yes
CapabilityBoundingSet=
AmbientCapabilities=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX AF_NETLINK
SystemCallArchitectures=native

[Install]
WantedBy=multi-user.target
";

/// O que se pede ao executor para criar um servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Criacao {
    /// O servidor.
    pub id: IdDoServidor,
    /// A porta UDP escolhida pelo agente.
    pub porta: u16,
    /// A impressão da chave de quem pediu (`key_fingerprint`, 64 hex).
    pub proprietario: String,
    /// O IP público do host.
    pub ip_publico: IpAddr,
    /// A observação do convite.
    pub rotulo: String,
}

/// Quem roda os servidores. Chamado fora do executor assíncrono (bloqueia).
pub trait Executor: Send + Sync + 'static {
    /// Prepara a pasta, gera o convite de dono e liga. Devolve a saída do
    /// `seeled convite`, de onde sai o link.
    ///
    /// # Errors
    ///
    /// Algum passo falhou; o que já foi feito é desfeito.
    fn criar(&self, criacao: &Criacao) -> io::Result<String>;
    /// `systemctl stop`.
    ///
    /// # Errors
    ///
    /// O systemd recusou.
    fn parar(&self, id: &IdDoServidor) -> io::Result<()>;
    /// `systemctl disable --now`.
    ///
    /// # Errors
    ///
    /// O systemd recusou.
    fn dormir(&self, id: &IdDoServidor) -> io::Result<()>;
    /// `systemctl enable --now`.
    ///
    /// # Errors
    ///
    /// O systemd recusou.
    fn acordar(&self, id: &IdDoServidor) -> io::Result<()>;
    /// Desliga e remove os dados.
    ///
    /// # Errors
    ///
    /// O systemd recusou, ou a pasta não saiu.
    fn apagar(&self, id: &IdDoServidor) -> io::Result<()>;
    /// Deixa uma ordem do dono na pasta do servidor.
    ///
    /// # Errors
    ///
    /// A pasta não aceita escrita.
    fn entregar_ordem_do_dono(&self, id: &IdDoServidor, tipo: &str, ordem: &str) -> io::Result<()>;
}

/// O executor de produção. Ver o módulo.
#[derive(Debug, Clone)]
pub struct Systemd {
    /// `/var/lib/seele-frota/servidores`.
    pub dados: PathBuf,
    /// `/etc/seele-frota/servidores`.
    pub ambientes: PathBuf,
    /// `/usr/local/bin/seeled`.
    pub seeled: PathBuf,
}

impl Default for Systemd {
    fn default() -> Self {
        Self {
            dados: PathBuf::from("/var/lib/seele-frota/servidores"),
            ambientes: PathBuf::from("/etc/seele-frota/servidores"),
            seeled: PathBuf::from("/usr/local/bin/seeled"),
        }
    }
}

fn rodar(programa: &str, argumentos: &[&str], pasta: Option<&Path>) -> io::Result<String> {
    let mut comando = Command::new(programa);
    comando.args(argumentos);
    if let Some(pasta) = pasta {
        comando.current_dir(pasta);
    }
    let saida = comando.output()?;
    let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
    if saida.status.success() {
        Ok(texto)
    } else {
        Err(io::Error::other(format!(
            "{programa} saiu com {}: {}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr)
                .chars()
                .take(300)
                .collect::<String>()
        )))
    }
}

fn unidade(id: &IdDoServidor) -> String {
    format!("seele-cego@{id}.service")
}

impl Systemd {
    fn pasta(&self, id: &IdDoServidor) -> PathBuf {
        self.dados.join(id.como_texto())
    }

    fn ambiente(&self, id: &IdDoServidor) -> PathBuf {
        self.ambientes.join(format!("{id}.env"))
    }

    fn criar_sem_desfazer(&self, c: &Criacao) -> io::Result<String> {
        let pasta = self.pasta(&c.id);
        std::fs::create_dir_all(&pasta)?;
        std::fs::create_dir_all(&self.ambientes)?;
        let pasta_texto = pasta.to_string_lossy().into_owned();
        rodar("chown", &["seele:seele", &pasta_texto], None)?;
        rodar("chmod", &["0700", &pasta_texto], None)?;
        crate::arquivo::gravar_privado(
            &self.ambiente(&c.id),
            format!("PORTA={}\nDONO={}\n", c.porta, c.proprietario).as_bytes(),
        )?;
        let banco = format!("SEELE_DB={}", pasta.join("seele.db").to_string_lossy());
        let endereco = SocketAddr::new(c.ip_publico, c.porta).to_string();
        let seeled = self.seeled.to_string_lossy().into_owned();
        let saida = rodar(
            "runuser",
            &[
                "-u",
                "seele",
                "--",
                "env",
                &banco,
                &seeled,
                "convite",
                "--dono",
                "--endereco",
                &endereco,
                &c.rotulo,
            ],
            Some(&pasta),
        )?;
        rodar("systemctl", &["enable", "--now", &unidade(&c.id)], None)?;
        Ok(saida)
    }
}

impl Executor for Systemd {
    fn criar(&self, c: &Criacao) -> io::Result<String> {
        match self.criar_sem_desfazer(c) {
            Ok(saida) => Ok(saida),
            Err(erro) => {
                let _ = self.apagar(&c.id);
                Err(erro)
            }
        }
    }

    fn parar(&self, id: &IdDoServidor) -> io::Result<()> {
        rodar("systemctl", &["stop", &unidade(id)], None).map(drop)
    }

    fn dormir(&self, id: &IdDoServidor) -> io::Result<()> {
        rodar("systemctl", &["disable", "--now", &unidade(id)], None).map(drop)
    }

    fn acordar(&self, id: &IdDoServidor) -> io::Result<()> {
        rodar("systemctl", &["enable", "--now", &unidade(id)], None).map(drop)
    }

    fn apagar(&self, id: &IdDoServidor) -> io::Result<()> {
        let _ = rodar("systemctl", &["disable", "--now", &unidade(id)], None);
        let pasta = self.pasta(id);
        if pasta.exists() {
            std::fs::remove_dir_all(pasta)?;
        }
        let ambiente = self.ambiente(id);
        if ambiente.exists() {
            std::fs::remove_file(ambiente)?;
        }
        Ok(())
    }

    fn entregar_ordem_do_dono(&self, id: &IdDoServidor, tipo: &str, ordem: &str) -> io::Result<()> {
        entregar_na_pasta(&self.pasta(id), tipo, ordem)?;
        let caixa = self.pasta(id).join("ordens-do-dono");
        rodar(
            "chown",
            &["-R", "seele:seele", &caixa.to_string_lossy()],
            None,
        )
        .map(drop)
    }
}

/// Deixa a ordem em `<pasta>/ordens-do-dono/<carimbo>-<tipo>.ordem`.
fn entregar_na_pasta(pasta: &Path, tipo: &str, ordem: &str) -> io::Result<()> {
    if !pasta.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "o servidor não existe aqui",
        ));
    }
    let caixa = pasta.join("ordens-do-dono");
    std::fs::create_dir_all(&caixa)?;
    let carimbo = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    crate::arquivo::gravar_privado(
        &caixa.join(format!("{carimbo}-{tipo}.ordem")),
        ordem.as_bytes(),
    )
}

/// Tira o link `seele://…` da saída do `seeled convite` (a linha com dois
/// espaços na frente, como o `install.sh` lê).
#[must_use]
pub fn convite_da_saida(saida: &str) -> Option<String> {
    saida
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .find(|p| p.starts_with("seele://"))
        .map(str::to_owned)
}

/// O código do servidor (ADR 0069), pela impressão `fp=` do convite.
#[must_use]
pub fn codigo_do_convite(convite: &str) -> Option<String> {
    let (_, consulta) = convite.split_once('?')?;
    let fp = consulta.split('&').find_map(|p| p.strip_prefix("fp="))?;
    seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(fp).map(|c| c.to_string())
}

#[cfg(any(test, feature = "de-mentira"))]
pub use mentira::{ExecutorDeMentira, IMPRESSAO_DE_MENTIRA};

#[cfg(any(test, feature = "de-mentira"))]
mod mentira {
    use super::*;

    /// Um executor de mentira, para os testes: anota as chamadas, cria a pasta de
    /// verdade (para as ordens do dono) e devolve um convite com uma impressão
    /// válida.
    #[derive(Debug, Default)]
    pub struct ExecutorDeMentira {
        /// Onde ficam as pastas dos servidores.
        pub dados: PathBuf,
        /// As chamadas, em ordem: `"criar <id> <porta> <proprietario>"`, `"dormir <id>"`…
        pub chamadas: Mutex<Vec<String>>,
        /// Se `true`, criar falha.
        pub falhar: std::sync::atomic::AtomicBool,
    }

    /// A impressão do convite de mentira.
    pub const IMPRESSAO_DE_MENTIRA: &str =
        "3cbcfb02a6e9c7c2ab1b0d7d4f1a4b0c9e8f7a6b5c4d3e2f1a0b9c8d7e6f5a4b";

    impl ExecutorDeMentira {
        /// Com as pastas em `dados`.
        #[must_use]
        pub fn novo(dados: PathBuf) -> Self {
            Self {
                dados,
                ..Self::default()
            }
        }

        fn anotar(&self, linha: String) {
            self.chamadas
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(linha);
        }

        /// As chamadas até agora.
        #[must_use]
        pub fn chamadas(&self) -> Vec<String> {
            self.chamadas
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        }
    }

    impl Executor for ExecutorDeMentira {
        fn criar(&self, c: &Criacao) -> io::Result<String> {
            if self.falhar.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(io::Error::other("falha de mentira"));
            }
            std::fs::create_dir_all(self.dados.join(c.id.como_texto()))?;
            self.anotar(format!("criar {} {} {}", c.id, c.porta, c.proprietario));
            let endereco = SocketAddr::new(c.ip_publico, c.porta);
            Ok(format!(
            "convite do dono criado ({})\n\n  seele://{endereco}/?fp={IMPRESSAO_DE_MENTIRA}&convite=TOKENDEMENTIRA\n\n",
            c.rotulo
        ))
        }

        fn parar(&self, id: &IdDoServidor) -> io::Result<()> {
            self.anotar(format!("parar {id}"));
            Ok(())
        }

        fn dormir(&self, id: &IdDoServidor) -> io::Result<()> {
            self.anotar(format!("dormir {id}"));
            Ok(())
        }

        fn acordar(&self, id: &IdDoServidor) -> io::Result<()> {
            self.anotar(format!("acordar {id}"));
            Ok(())
        }

        fn apagar(&self, id: &IdDoServidor) -> io::Result<()> {
            let pasta = self.dados.join(id.como_texto());
            if pasta.exists() {
                std::fs::remove_dir_all(pasta)?;
            }
            self.anotar(format!("apagar {id}"));
            Ok(())
        }

        fn entregar_ordem_do_dono(
            &self,
            id: &IdDoServidor,
            tipo: &str,
            ordem: &str,
        ) -> io::Result<()> {
            entregar_na_pasta(&self.dados.join(id.como_texto()), tipo, ordem)?;
            self.anotar(format!("ordem-do-dono {id} {tipo}"));
            Ok(())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_convite_e_o_codigo_da_saida() {
        let saida = format!(
            "convite do dono criado (Ana)\n\n  seele://203.0.113.7:8400/?fp={IMPRESSAO_DE_MENTIRA}&convite=ABC\n\n  Vale uma vez só e não vence.\n"
        );
        let convite = convite_da_saida(&saida).unwrap();
        assert!(convite.starts_with("seele://203.0.113.7:8400/?fp="));
        let codigo = codigo_do_convite(&convite).unwrap();
        assert_eq!(
            Some(codigo),
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(
                IMPRESSAO_DE_MENTIRA
            )
            .map(|c| c.to_string())
        );
        assert_eq!(convite_da_saida("nada aqui"), None);
        assert_eq!(codigo_do_convite("seele://x:1/?convite=A"), None);
    }

    #[test]
    fn a_unidade_modelo_e_cega_e_tem_o_dono() {
        assert!(UNIDADE_MODELO.contains("seeled --cego --proprietario ${DONO} [::]:${PORTA}"));
        assert!(UNIDADE_MODELO.contains("ReadWritePaths=/var/lib/seele-frota/servidores/%i"));
        assert!(UNIDADE_MODELO.contains("User=seele"));
    }

    #[test]
    fn a_ordem_do_dono_vai_para_a_caixa() {
        let pasta = tempfile::tempdir().unwrap();
        let e = ExecutorDeMentira::novo(pasta.path().to_owned());
        let id = IdDoServidor::novo(&"1".repeat(32)).unwrap();
        assert!(
            e.entregar_ordem_do_dono(&id, "aparencia", "x").is_err(),
            "sem servidor"
        );
        std::fs::create_dir_all(pasta.path().join(id.como_texto())).unwrap();
        e.entregar_ordem_do_dono(&id, "aparencia", "assinada")
            .unwrap();
        let caixa = pasta.path().join(id.como_texto()).join("ordens-do-dono");
        let arquivos: Vec<_> = std::fs::read_dir(caixa).unwrap().collect();
        assert_eq!(arquivos.len(), 1);
    }
}
