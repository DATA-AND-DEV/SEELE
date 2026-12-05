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
//! # O teto de anexos e o convite de dono
//!
//! Antes da primeira subida, o executor roda `seeled anexos <bytes>` no banco
//! do servidor, com o usuário `seele`: o mesmo subcomando de quem hospeda
//! numa VPS própria (ADR 0027), sem mexer no banco à mão. O número vem do
//! plano ([`Criacao::anexos_teto`]); o servidor nasce já com ele, e o
//! `seeled` nunca guarda mais que isso (o mais velho sai).
//!
//! O convite sai do `seeled convite --dono --endereco <ip>:<porta>`, também
//! rodado **antes** da primeira subida, como no `install.sh`: um `seeled` sem
//! convite nenhum no banco aceitaria qualquer um que chegasse primeiro. A subida é com
//! `--cego` (o banco nasce cego), `--proprietario <impressão da chave de
//! quem pediu>` (ADR 0064) e `--anunciar` (ADR 0079): o servidor se registra
//! no ponto de encontro padrão, e quem tem só o código (`seele://CÓDIGO`) ou
//! um nome (`seele://nome`) o acha. O `--anunciar` vai **depois** do
//! endereço: um `seeled` de antes dele o lê como um segundo posicional e o
//! ignora, em vez de não subir.
//!
//! # Quem pode entrar
//!
//! Entre o teto de anexos e o convite, o executor aplica o modo de entrar
//! pedido ([`Criacao::porta_de_entrar`], [`passos_da_porta`]), com os mesmos
//! subcomandos que quem hospeda numa VPS própria tem: `seeled portaria ligar`
//! («Com a sua aprovação», o padrão) ou `seeled senha --phc-stdin` e `seeled
//! portaria desligar` («Com senha»). **O hash da senha vai pela entrada
//! padrão**, nunca no argv (que qualquer usuário do host lê no `ps`), e a
//! senha em texto claro nunca chega aqui: o app a transforma em PHC.
//!
//! # As ordens do dono
//!
//! Aparência e mods chegam assinados pelo navegador do dono e são deixados na
//! pasta `ordens-do-dono/` do servidor, um arquivo por ordem. Desde a 2.0.5 o
//! `seeled` consome as de **aparência** (`*-aparencia.ordem`): confere a
//! assinatura do dono de novo e aplica como se o dono tivesse mandado pelo
//! app (ver `seele_server::frota`). Desde a 2.0.6, também as de **MODs**
//! (`*-mod.ordem`): o conjunto que o dono quer ligado, aplicado pelo mesmo
//! código do `DefinirConjuntoDeMods` do app (`seele_server::frota::mods`).
//!
//! # A aparência real
//!
//! [`Executor::aparencia`] roda `seeled aparencia --json` (como o usuário
//! `seele`, sobre o banco do servidor) e devolve o nome, os hashes das
//! imagens e a última ordem tratada; o agente só relê quando
//! [`Executor::carimbo_do_banco`] (o `mtime` do banco e do WAL) muda, e anexa o
//! resumo a cada servidor de `GET /v1/servidores`. Os bytes de uma imagem
//! saem por `GET /v1/servidores/{id}/imagem/{sha256}`, só de imagem atual.
//! Junto, [`Executor::mods`] roda `seeled mods --json`: o conjunto ligado, a
//! identidade dele e a última ordem de MODs (2.0.6).
//!
//! # O tráfego de cada servidor e o teto da tela
//!
//! O uso justo de tráfego (desenho de hospedagem, nomes e Premium, «O uso
//! justo de tráfego») mede cada servidor pela **contabilidade de IP do
//! systemd**: a unidade-modelo tem `IPAccounting=yes`, e
//! [`Executor::trafego`] lê `IPIngressBytes` e `IPEgressBytes` da instância
//! (`systemctl show`). Quem conta é o kernel (BPF no cgroup da unidade), sem
//! regra de firewall por porta e sem confiar no `seeled`. O contador volta a
//! zero quando a unidade reinicia; o agente guarda o acumulado do mês.
//!
//! O teto da tela vai com `seeled tela-teto 720p30` (ou `livre`) no banco do
//! servidor, com ele no ar: o `seeled` relê a chave sozinho.
//!
//! # O disco
//!
//! [`Executor::disco`] mede o disco das pastas dos servidores com `df -Pk`
//! (o livre e o total do ponto de vista de quem não é root) e `du -sk` (o que
//! as pastas ocupam), os dois do coreutils, sem crate nova. O controlador usa
//! a medida para a admissão por disco (`controlador::escolha`).

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ordens::{
    BytesDaImagem, Disco, IdDoServidor, PortaDoServidor, ResumoDaAparencia, ResumoDosMods,
};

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
# Os MODs do servidor (2.0.5), na pasta dele: o dono os liga e desliga pelo
# app, e o `seeled` os busca no catálogo assinado (https://mods.seele.sh, a
# única saída de rede que ele faz por isso). Depois do endereço: um `seeled`
# anterior à 2.0.5 lê os dois como posicionais a mais e os ignora.
ExecStart=/usr/local/bin/seeled --cego --proprietario ${DONO} [::]:${PORTA} --anunciar --mods /var/lib/seele-frota/servidores/%i
# O uso justo de tráfego: o kernel conta os bytes desta instância, e o agente
# os lê com `systemctl show -p IPIngressBytes -p IPEgressBytes`.
IPAccounting=yes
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
    /// O teto de anexos, em bytes, gravado com `seeled anexos` antes da
    /// primeira subida.
    pub anexos_teto: u64,
    /// A linha pedida, quando veio. O [`Systemd`] roda o `seeled` único do
    /// host (quem confere a linha é o controlador); vai aqui para o executor
    /// de um host com mais de uma linha, quando houver.
    pub linha: Option<String>,
    /// Quem pode entrar, aplicado no banco antes da primeira subida.
    pub porta_de_entrar: PortaDoServidor,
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
    /// O disco das pastas dos servidores.
    ///
    /// # Errors
    ///
    /// O `df` ou o `du` falharam, ou a saída não leu.
    fn disco(&self) -> io::Result<Disco>;
    /// Os bytes que entraram e saíram pela unidade do servidor desde que ela
    /// subiu pela última vez (a contabilidade de IP do systemd); `None` se a
    /// unidade não está rodando ou não conta.
    ///
    /// # Errors
    ///
    /// O `systemctl` falhou.
    fn trafego(&self, id: &IdDoServidor) -> io::Result<Option<u64>>;
    /// Põe (`true`) ou tira o teto da tela do uso justo:
    /// `seeled tela-teto 720p30` ou `livre`, com o servidor no ar.
    ///
    /// # Errors
    ///
    /// O `seeled` recusou.
    fn teto_da_tela(&self, id: &IdDoServidor, teto: bool) -> io::Result<()>;
    /// Quando o banco do servidor mudou por último (o maior `mtime` de
    /// `seele.db` e do `seele.db-wal`): o agente só relê a aparência quando
    /// isto muda. `None` se não se sabe (relê sempre).
    fn carimbo_do_banco(&self, id: &IdDoServidor) -> Option<std::time::SystemTime> {
        let _ = id;
        None
    }
    /// A aparência real: `seeled aparencia --json`, com o servidor no ar ou
    /// não. `None` de um executor que não sabe ler.
    ///
    /// # Errors
    ///
    /// O `seeled` recusou, ou a saída não leu.
    fn aparencia(&self, id: &IdDoServidor) -> io::Result<Option<ResumoDaAparencia>> {
        let _ = id;
        Ok(None)
    }
    /// Os bytes de uma imagem atual da aparência: `seeled aparencia --imagem
    /// <sha256>`. `sha256` já passou por [`crate::ordens::e_sha256`].
    ///
    /// # Errors
    ///
    /// O `seeled` recusou (inclusive: o hash não é de uma imagem atual), ou a
    /// saída não leu.
    fn imagem_da_aparencia(
        &self,
        id: &IdDoServidor,
        sha256: &str,
    ) -> io::Result<Option<BytesDaImagem>> {
        let _ = (id, sha256);
        Ok(None)
    }
    /// O conjunto de MODs: `seeled mods --json`, com o servidor no ar ou não.
    /// `None` de um executor que não sabe ler.
    ///
    /// # Errors
    ///
    /// O `seeled` recusou (um de antes da 2.0.6 não tem o subcomando), ou a
    /// saída não leu.
    fn mods(&self, id: &IdDoServidor) -> io::Result<Option<ResumoDosMods>> {
        let _ = id;
        Ok(None)
    }
}

/// A última linha de `saida` que começa com `{`: o `seeled` escreve o
/// registro dele (as migrações de um banco novo, um aviso) no mesmo stdout,
/// antes do JSON.
fn linha_do_json(saida: &str) -> &str {
    saida
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with('{'))
        .unwrap_or("")
}

/// Lê a saída do `seeled aparencia --json`, conferindo a forma.
///
/// # Errors
///
/// A saída não é um resumo que sirva.
pub fn resumo_da_saida(saida: &str) -> io::Result<ResumoDaAparencia> {
    let resumo: ResumoDaAparencia = serde_json::from_str(linha_do_json(saida))
        .map_err(|erro| io::Error::other(format!("a saída do seeled aparencia não leu: {erro}")))?;
    if resumo.serve() {
        Ok(resumo)
    } else {
        Err(io::Error::other("o resumo da aparência veio torto"))
    }
}

/// Lê a saída do `seeled mods --json`, conferindo a forma.
///
/// # Errors
///
/// A saída não é um resumo que sirva.
pub fn mods_da_saida(saida: &str) -> io::Result<ResumoDosMods> {
    let resumo: ResumoDosMods = serde_json::from_str(linha_do_json(saida))
        .map_err(|erro| io::Error::other(format!("a saída do seeled mods não leu: {erro}")))?;
    if resumo.serve() {
        Ok(resumo)
    } else {
        Err(io::Error::other("o resumo dos MODs veio torto"))
    }
}

/// Lê a saída do `seeled aparencia --imagem`, conferindo que os bytes são do
/// hash pedido.
///
/// # Errors
///
/// A saída não leu, ou o hash não bate.
pub fn bytes_da_saida(saida: &str, sha256: &str) -> io::Result<BytesDaImagem> {
    use base64::Engine as _;
    use sha2::{Digest as _, Sha256};
    let imagem: BytesDaImagem = serde_json::from_str(linha_do_json(saida)).map_err(|erro| {
        io::Error::other(format!(
            "a saída do seeled aparencia --imagem não leu: {erro}"
        ))
    })?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&imagem.base64)
        .map_err(|_| io::Error::other("o base64 da imagem não leu"))?;
    if imagem.sha256 != sha256
        || crate::tls::hex(&Sha256::digest(&bytes)) != sha256
        || !crate::ordens::TIPOS_DA_IMAGEM.contains(&imagem.tipo.as_str())
    {
        return Err(io::Error::other("a imagem não é a do hash pedido"));
    }
    Ok(imagem)
}

/// O maior `mtime` de `seele.db` e `seele.db-wal` em `pasta`.
fn carimbo_da_pasta(pasta: &Path) -> Option<std::time::SystemTime> {
    ["seele.db", "seele.db-wal"]
        .iter()
        .filter_map(|nome| {
            std::fs::metadata(pasta.join(nome))
                .and_then(|m| m.modified())
                .ok()
        })
        .max()
}

/// Os bytes de uma saída de `systemctl show -p IPIngressBytes -p
/// IPEgressBytes --value` (uma linha por propriedade), somados; `None` se
/// alguma não é número (`[not set]`: a unidade não está rodando, ou a
/// contabilidade está desligada).
#[must_use]
pub fn bytes_do_show(saida: &str) -> Option<u64> {
    let mut linhas = saida.lines().filter(|l| !l.trim().is_empty());
    let entrada: u64 = linhas.next()?.trim().parse().ok()?;
    let saida: u64 = linhas.next()?.trim().parse().ok()?;
    Some(entrada.saturating_add(saida))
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
    rodar_com_entrada(programa, argumentos, pasta, None)
}

/// [`rodar`], com `entrada` na entrada padrão do programa: o caminho do que
/// não pode ir a argumento (o hash da senha, que no argv apareceria no `ps`
/// de qualquer usuário do host).
fn rodar_com_entrada(
    programa: &str,
    argumentos: &[&str],
    pasta: Option<&Path>,
    entrada: Option<&[u8]>,
) -> io::Result<String> {
    use std::io::Write as _;
    use std::process::Stdio;

    let mut comando = Command::new(programa);
    comando.args(argumentos);
    if let Some(pasta) = pasta {
        comando.current_dir(pasta);
    }
    comando
        .stdin(if entrada.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut filho = comando.spawn()?;
    if let Some(entrada) = entrada {
        // Escreve e fecha: o `seeled` lê até o fim da entrada.
        let mut tubo = filho
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("sem a entrada padrão do filho"))?;
        tubo.write_all(entrada)?;
    }
    let saida = filho.wait_with_output()?;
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

/// O disco de uma linha de dados do `df -Pk` (`sistema blocos usados livres
/// uso% ponto`), em bytes. O total é usados + livres: o que quem não é root
/// pode ter, sem os blocos guardados para o root.
#[must_use]
pub fn disco_do_df(saida: &str) -> Option<(u64, u64)> {
    let linha = saida.lines().nth(1)?;
    let campos: Vec<&str> = linha.split_whitespace().collect();
    // O nome do sistema de arquivos pode ter espaço: conta-se do fim.
    let n = campos.len();
    if n < 6 {
        return None;
    }
    let usados: u64 = campos.get(n - 4)?.parse().ok()?;
    let livres: u64 = campos.get(n - 3)?.parse().ok()?;
    Some((
        usados.saturating_add(livres).saturating_mul(1024),
        livres.saturating_mul(1024),
    ))
}

/// Os bytes da primeira coluna do `du -sk`.
#[must_use]
pub fn bytes_do_du(saida: &str) -> Option<u64> {
    saida
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()
        .map(|k| k.saturating_mul(1024))
}

/// Mede o disco de `pasta` (ou da primeira pasta acima dela que existe, para
/// o `df`) com `df -Pk` e `du -sk`.
fn medir_disco(pasta: &Path) -> io::Result<Disco> {
    let torta = || io::Error::other("a saída do df ou do du não leu");
    let existente = pasta
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "nenhuma pasta para medir"))?;
    let (total, livre) = disco_do_df(&rodar("df", &["-Pk", &existente.to_string_lossy()], None)?)
        .ok_or_else(torta)?;
    let dos_servidores = if pasta.exists() {
        bytes_do_du(&rodar("du", &["-sk", &pasta.to_string_lossy()], None)?).ok_or_else(torta)?
    } else {
        0
    };
    Ok(Disco {
        total,
        livre,
        dos_servidores,
    })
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
        // O teto de anexos primeiro: o banco nasce aqui, já com ele.
        rodar(
            "runuser",
            &[
                "-u",
                "seele",
                "--",
                "env",
                &banco,
                &seeled,
                "anexos",
                &c.anexos_teto.to_string(),
            ],
            Some(&pasta),
        )?;
        // Quem pode entrar, antes da primeira subida e do convite: o servidor
        // nunca fica no ar sem o modo pedido. Ver [`passos_da_porta`].
        for (argumentos, entrada) in passos_da_porta(&c.porta_de_entrar) {
            let mut todos = vec!["-u", "seele", "--", "env", &banco, &seeled];
            todos.extend_from_slice(&argumentos);
            rodar_com_entrada("runuser", &todos, Some(&pasta), entrada)?;
        }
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

    fn disco(&self) -> io::Result<Disco> {
        medir_disco(&self.dados)
    }

    fn trafego(&self, id: &IdDoServidor) -> io::Result<Option<u64>> {
        let saida = rodar(
            "systemctl",
            &[
                "show",
                "-p",
                "IPIngressBytes",
                "-p",
                "IPEgressBytes",
                "--value",
                &unidade(id),
            ],
            None,
        )?;
        Ok(bytes_do_show(&saida))
    }

    fn teto_da_tela(&self, id: &IdDoServidor, teto: bool) -> io::Result<()> {
        let pasta = self.pasta(id);
        let banco = format!("SEELE_DB={}", pasta.join("seele.db").to_string_lossy());
        let seeled = self.seeled.to_string_lossy().into_owned();
        rodar(
            "runuser",
            &[
                "-u",
                "seele",
                "--",
                "env",
                &banco,
                &seeled,
                "tela-teto",
                if teto { "720p30" } else { "livre" },
            ],
            Some(&pasta),
        )
        .map(drop)
    }

    fn carimbo_do_banco(&self, id: &IdDoServidor) -> Option<std::time::SystemTime> {
        carimbo_da_pasta(&self.pasta(id))
    }

    fn aparencia(&self, id: &IdDoServidor) -> io::Result<Option<ResumoDaAparencia>> {
        let pasta = self.pasta(id);
        if !pasta.join("seele.db").exists() {
            return Ok(None);
        }
        let saida = self.seeled_como_seele(&pasta, &["aparencia", "--json"])?;
        resumo_da_saida(&saida).map(Some)
    }

    fn imagem_da_aparencia(
        &self,
        id: &IdDoServidor,
        sha256: &str,
    ) -> io::Result<Option<BytesDaImagem>> {
        if !crate::ordens::e_sha256(sha256) {
            return Ok(None);
        }
        let pasta = self.pasta(id);
        if !pasta.join("seele.db").exists() {
            return Ok(None);
        }
        let saida = self.seeled_como_seele(&pasta, &["aparencia", "--imagem", sha256])?;
        bytes_da_saida(&saida, sha256).map(Some)
    }

    fn mods(&self, id: &IdDoServidor) -> io::Result<Option<ResumoDosMods>> {
        let pasta = self.pasta(id);
        if !pasta.join("seele.db").exists() {
            return Ok(None);
        }
        let saida = self.seeled_como_seele(&pasta, &["mods", "--json"])?;
        mods_da_saida(&saida).map(Some)
    }
}

impl Systemd {
    /// `runuser -u seele -- env SEELE_DB=<pasta>/seele.db seeled <argumentos>`:
    /// como o usuário do servidor, para nenhum arquivo do SQLite (o `-wal`, o
    /// `-shm`) nascer do root na pasta dele.
    fn seeled_como_seele(&self, pasta: &Path, argumentos: &[&str]) -> io::Result<String> {
        let banco = format!("SEELE_DB={}", pasta.join("seele.db").to_string_lossy());
        let seeled = self.seeled.to_string_lossy().into_owned();
        let mut todos = vec!["-u", "seele", "--", "env", &banco, &seeled];
        todos.extend_from_slice(argumentos);
        rodar("runuser", &todos, Some(pasta))
    }
}

/// **Os subcomandos do `seeled` que aplicam o modo de entrar**, na ordem, cada
/// um com o que vai na entrada padrão:
///
/// - portão («Com a sua aprovação»): `seeled portaria ligar`;
/// - senha: `seeled senha --phc-stdin` com o PHC na entrada padrão (nunca no
///   argv), e `seeled portaria desligar`.
///
/// Os mesmos passos do PC (`preparar_a_casa_de_quem_hospeda`): lá a semente
/// da portaria ou a senha com ela desligada. O dono não depende de nenhum dos
/// dois: o convite de dono entra direto (ADR 0071) e o `--proprietario` o
/// dispensa da senha nas voltas.
#[must_use]
pub fn passos_da_porta(porta: &PortaDoServidor) -> Vec<(Vec<&'static str>, Option<&[u8]>)> {
    match porta {
        PortaDoServidor::Portao => vec![(vec!["portaria", "ligar"], None)],
        PortaDoServidor::Senha { senha_phc } => vec![
            (
                vec!["senha", "--phc-stdin"],
                Some(senha_phc.como_texto().as_bytes()),
            ),
            (vec!["portaria", "desligar"], None),
        ],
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
pub use mentira::{AparenciaDeMentira, ExecutorDeMentira, DISCO_FOLGADO, IMPRESSAO_DE_MENTIRA};

#[cfg(any(test, feature = "de-mentira"))]
mod mentira {
    use super::*;
    use std::sync::Mutex;

    /// O resumo da aparência de um servidor e os bytes de cada imagem dele,
    /// pelo hash.
    pub type AparenciaDeMentira = (
        ResumoDaAparencia,
        std::collections::BTreeMap<String, BytesDaImagem>,
    );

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
        /// O disco que [`Executor::disco`] responde.
        pub disco: Mutex<Disco>,
        /// O contador de tráfego de cada servidor que [`Executor::trafego`]
        /// responde (o do systemd, que volta a zero quando a unidade
        /// reinicia).
        pub trafego: Mutex<std::collections::BTreeMap<IdDoServidor, u64>>,
        /// A aparência de cada servidor, e os bytes de cada imagem (pelo
        /// hash), que [`Executor::aparencia`] e
        /// [`Executor::imagem_da_aparencia`] respondem.
        pub aparencias: Mutex<std::collections::BTreeMap<IdDoServidor, AparenciaDeMentira>>,
        /// O carimbo do banco que [`Executor::carimbo_do_banco`] responde
        /// sem o `seeled` de verdade (`None`: não se sabe, relê sempre).
        pub carimbo: Mutex<Option<std::time::SystemTime>>,
        /// Quantas vezes a aparência foi lida.
        pub leituras_da_aparencia: std::sync::atomic::AtomicU32,
        /// O conjunto de MODs de cada servidor que [`Executor::mods`]
        /// responde sem o `seeled` de verdade.
        pub mods: Mutex<std::collections::BTreeMap<IdDoServidor, ResumoDosMods>>,
        /// O `seeled` de verdade, para a prova ponta a ponta local: com ele,
        /// a aparência e as imagens saem do `seeled aparencia` rodado direto
        /// (sem `runuser`) no banco de `<dados>/<id>/seele.db`, e o carimbo
        /// do banco é o de verdade.
        pub seeled: Option<PathBuf>,
    }

    /// O disco de mentira de um host novo: 1 TiB, todo livre.
    pub const DISCO_FOLGADO: Disco = Disco {
        total: 1 << 40,
        livre: 1 << 40,
        dos_servidores: 0,
    };

    /// A impressão do convite de mentira.
    pub const IMPRESSAO_DE_MENTIRA: &str =
        "3cbcfb02a6e9c7c2ab1b0d7d4f1a4b0c9e8f7a6b5c4d3e2f1a0b9c8d7e6f5a4b";

    impl ExecutorDeMentira {
        /// Com as pastas em `dados`.
        #[must_use]
        pub fn novo(dados: PathBuf) -> Self {
            Self {
                dados,
                disco: Mutex::new(DISCO_FOLGADO),
                ..Self::default()
            }
        }

        /// Troca o disco que o executor responde.
        pub fn definir_disco(&self, disco: Disco) {
            *self.disco.lock().unwrap_or_else(|e| e.into_inner()) = disco;
        }

        /// Com o `seeled` de verdade (ver o campo [`Self::seeled`]).
        #[must_use]
        pub fn com_seeled(mut self, seeled: PathBuf) -> Self {
            self.seeled = Some(seeled);
            self
        }

        /// Troca a aparência que o executor responde para `id`, com os bytes
        /// das imagens: `(tipo, bytes)` de cada uma.
        pub fn definir_aparencia(
            &self,
            id: &IdDoServidor,
            resumo: ResumoDaAparencia,
            imagens: &[(&str, &[u8])],
        ) {
            use base64::Engine as _;
            use sha2::{Digest as _, Sha256};
            let bytes = imagens
                .iter()
                .map(|(tipo, b)| {
                    let sha256 = crate::tls::hex(&Sha256::digest(b));
                    (
                        sha256.clone(),
                        BytesDaImagem {
                            sha256,
                            tipo: (*tipo).to_owned(),
                            base64: base64::engine::general_purpose::STANDARD.encode(b),
                        },
                    )
                })
                .collect();
            self.aparencias
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id.clone(), (resumo, bytes));
        }

        fn rodar_seeled(
            &self,
            seeled: &Path,
            id: &IdDoServidor,
            argumentos: &[&str],
        ) -> io::Result<String> {
            let pasta = self.dados.join(id.como_texto());
            let banco = format!("SEELE_DB={}", pasta.join("seele.db").to_string_lossy());
            let seeled = seeled.to_string_lossy().into_owned();
            let mut todos = vec![banco.as_str(), seeled.as_str()];
            todos.extend_from_slice(argumentos);
            rodar("env", &todos, Some(&pasta))
        }

        /// Troca o contador de tráfego que o executor responde para `id`.
        pub fn definir_trafego(&self, id: &IdDoServidor, bytes: u64) {
            self.trafego
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id.clone(), bytes);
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
            self.anotar(format!(
                "criar {} {} {} anexos={} linha={} porta={}",
                c.id,
                c.porta,
                c.proprietario,
                c.anexos_teto,
                c.linha.as_deref().unwrap_or("-"),
                c.porta_de_entrar.modo()
            ));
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

        fn disco(&self) -> io::Result<Disco> {
            Ok(*self.disco.lock().unwrap_or_else(|e| e.into_inner()))
        }

        fn trafego(&self, id: &IdDoServidor) -> io::Result<Option<u64>> {
            Ok(self
                .trafego
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(id)
                .copied())
        }

        fn teto_da_tela(&self, id: &IdDoServidor, teto: bool) -> io::Result<()> {
            self.anotar(format!(
                "tela-teto {id} {}",
                if teto { "720p30" } else { "livre" }
            ));
            Ok(())
        }

        fn carimbo_do_banco(&self, id: &IdDoServidor) -> Option<std::time::SystemTime> {
            match &self.seeled {
                Some(_) => carimbo_da_pasta(&self.dados.join(id.como_texto())),
                None => *self.carimbo.lock().unwrap_or_else(|e| e.into_inner()),
            }
        }

        fn aparencia(&self, id: &IdDoServidor) -> io::Result<Option<ResumoDaAparencia>> {
            self.leituras_da_aparencia
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Some(seeled) = &self.seeled {
                let saida = self.rodar_seeled(seeled, id, &["aparencia", "--json"])?;
                return resumo_da_saida(&saida).map(Some);
            }
            Ok(self
                .aparencias
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(id)
                .map(|(resumo, _)| resumo.clone()))
        }

        fn imagem_da_aparencia(
            &self,
            id: &IdDoServidor,
            sha256: &str,
        ) -> io::Result<Option<BytesDaImagem>> {
            if let Some(seeled) = &self.seeled {
                let saida = self.rodar_seeled(seeled, id, &["aparencia", "--imagem", sha256])?;
                return bytes_da_saida(&saida, sha256).map(Some);
            }
            Ok(self
                .aparencias
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(id)
                .and_then(|(_, imagens)| imagens.get(sha256).cloned()))
        }

        fn mods(&self, id: &IdDoServidor) -> io::Result<Option<ResumoDosMods>> {
            if let Some(seeled) = &self.seeled {
                let saida = self.rodar_seeled(seeled, id, &["mods", "--json"])?;
                return mods_da_saida(&saida).map(Some);
            }
            Ok(self
                .mods
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(id)
                .cloned())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_resumo_e_os_bytes_da_saida_do_seeled_mesmo_com_registro_antes() {
        use base64::Engine as _;
        use sha2::{Digest as _, Sha256};
        let png = b"\x89PNG\r\n\x1a\n fingido".to_vec();
        let sha = crate::tls::hex(&Sha256::digest(&png));
        let saida = format!(
            "2026-12-05T02:02:20Z INFO migration applied version=1\n\
             {{\"nome\":\"Casa\",\"icone\":{{\"sha256\":\"{sha}\",\"tipo\":\"image/png\",\"bytes\":{}}},\
             \"icone_animado\":null,\"banner\":null,\"ultima_ordem\":null}}\n",
            png.len()
        );
        let resumo = resumo_da_saida(&saida).unwrap();
        assert_eq!(resumo.nome, "Casa");
        assert_eq!(resumo.icone.as_ref().unwrap().sha256, sha);
        // Sem JSON, ou um resumo torto (hash que não é hash): erro.
        assert!(resumo_da_saida("só registro\n").is_err());
        assert!(resumo_da_saida(&saida.replace(&sha, "../x")).is_err());

        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let saida = format!(
            "aviso\n{{\"sha256\":\"{sha}\",\"tipo\":\"image/png\",\"base64\":\"{b64}\"}}\n"
        );
        assert_eq!(bytes_da_saida(&saida, &sha).unwrap().base64, b64);
        // Pedido um hash, veio outro; bytes que não batem; tipo estranho.
        assert!(bytes_da_saida(&saida, &"ab".repeat(32)).is_err());
        let outro = base64::engine::general_purpose::STANDARD.encode(b"outro");
        assert!(bytes_da_saida(&saida.replace(&b64, &outro), &sha).is_err());
        assert!(bytes_da_saida(&saida.replace("image/png", "text/html"), &sha).is_err());
    }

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
    fn le_o_df_e_o_du() {
        // `df -Pk` de um Debian 12 numa VPS de 50 GB.
        let df = "Filesystem     1024-blocks     Used Available Capacity Mounted on\n\
                  /dev/vda1         48254668  2104320  43666020       5% /\n";
        let (total, livre) = disco_do_df(df).unwrap();
        assert_eq!(livre, 43_666_020 * 1024);
        assert_eq!(
            total,
            (2_104_320 + 43_666_020) * 1024,
            "sem os blocos do root"
        );
        // O nome com espaço (um volume no macOS) conta do fim.
        let df = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                  map auto_home 0 0 0 100% /System/Volumes/Data/home\n";
        assert_eq!(disco_do_df(df), Some((0, 0)));
        assert_eq!(disco_do_df("Filesystem\n"), None);
        assert_eq!(disco_do_df(""), None);
        assert_eq!(
            bytes_do_du("5120\t/var/lib/seele-frota/servidores\n"),
            Some(5 << 20)
        );
        assert_eq!(bytes_do_du("du: não deu"), None);
    }

    #[test]
    fn mede_o_disco_de_uma_pasta_de_verdade() {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::write(pasta.path().join("anexo"), vec![7u8; 64 * 1024]).unwrap();
        let d = medir_disco(pasta.path()).unwrap();
        assert!(d.total >= d.livre && d.total > 0, "{d:?}");
        assert!(d.dos_servidores >= 64 * 1024, "{d:?}");
        // Pasta que ainda não existe: o df da de cima, e nada ocupado.
        let d = medir_disco(&pasta.path().join("ainda/nao")).unwrap();
        assert_eq!(d.dos_servidores, 0);
        assert!(d.total > 0);
    }

    #[test]
    fn a_unidade_modelo_e_cega_e_tem_o_dono() {
        assert!(UNIDADE_MODELO
            .contains("seeled --cego --proprietario ${DONO} [::]:${PORTA} --anunciar --mods "));
        // Os MODs na pasta da instância, que a unidade deixa escrever; e a
        // saída para o catálogo não é barrada (sem IPAddressDeny, com AF_INET).
        assert!(UNIDADE_MODELO.contains("--mods /var/lib/seele-frota/servidores/%i\n"));
        assert!(!UNIDADE_MODELO.contains("IPAddressDeny"));
        assert!(UNIDADE_MODELO.contains("RestrictAddressFamilies=AF_INET AF_INET6"));
        assert!(UNIDADE_MODELO.contains("ReadWritePaths=/var/lib/seele-frota/servidores/%i"));
        assert!(UNIDADE_MODELO.contains("User=seele"));
        // O uso justo: o kernel conta os bytes da instância.
        assert!(UNIDADE_MODELO.contains("\nIPAccounting=yes\n"));
    }

    #[test]
    fn le_o_trafego_do_systemctl_show() {
        assert_eq!(bytes_do_show("1200\n3400\n"), Some(4600));
        assert_eq!(bytes_do_show("  7 \n\n 8\n"), Some(15));
        // A unidade parada, ou sem a contabilidade.
        assert_eq!(bytes_do_show("[not set]\n[not set]\n"), None);
        assert_eq!(bytes_do_show("12\n"), None);
        assert_eq!(bytes_do_show(""), None);
    }

    #[test]
    fn os_passos_da_porta_nunca_poem_o_hash_no_argv() {
        let portao = passos_da_porta(&PortaDoServidor::Portao);
        assert_eq!(portao, vec![(vec!["portaria", "ligar"], None)]);
        let phc = crate::ordens::PhcDaSenha::novo(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJBUVVFVEVN",
        )
        .unwrap();
        let porta = PortaDoServidor::Senha {
            senha_phc: phc.clone(),
        };
        let senha = passos_da_porta(&porta);
        assert_eq!(
            senha,
            vec![
                (
                    vec!["senha", "--phc-stdin"],
                    Some(phc.como_texto().as_bytes())
                ),
                (vec!["portaria", "desligar"], None),
            ]
        );
        for (argumentos, _) in &senha {
            assert!(argumentos.iter().all(|a| !a.contains("argon2")));
        }
    }

    #[test]
    fn a_entrada_padrao_chega_ao_programa() {
        let saida = rodar_com_entrada("cat", &[], None, Some(b"pela entrada")).unwrap();
        assert_eq!(saida, "pela entrada");
        // Sem entrada, o filho lê o fim na hora (não herda a do agente).
        assert_eq!(rodar("cat", &[], None).unwrap(), "");
        let erro = rodar_com_entrada("sh", &["-c", "cat >/dev/null; exit 3"], None, Some(b"x"))
            .unwrap_err();
        assert!(erro.to_string().contains("sh saiu com"), "{erro}");
    }

    #[test]
    fn le_os_mods_da_saida_do_seeled_e_recusa_o_torto() {
        let hash = "ab".repeat(32);
        let saida = format!(
            "2026-12-05T02:02:20Z INFO migration applied version=1\n\
             {{\"identidade\":\"{}\",\"ligados\":[{{\"id\":\"seele/estilo\",\"versao\":\"5.0.1\",\"hash\":\"{hash}\"}}],\
             \"ultima_ordem\":{{\"assinatura_sha256\":\"{hash}\",\"resultado\":\"recusada\",\"motivo\":\"catalogo_fora_do_ar\",\"mod_id\":\"seele/estilo\",\"quando\":1}}}}\n",
            "11".repeat(32)
        );
        let lido = mods_da_saida(&saida).unwrap();
        assert_eq!(lido.ligados[0].id, "seele/estilo");
        assert_eq!(
            lido.ultima_ordem.unwrap().motivo.as_deref(),
            Some("catalogo_fora_do_ar")
        );
        for torto in [
            r#"{"identidade":"x","ligados":[]}"#.to_owned(),
            format!(
                "{{\"identidade\":\"{}\",\"ligados\":[{{\"id\":\"a/b\",\"versao\":\"1\",\"hash\":\"zz\"}}]}}",
                "11".repeat(32)
            ),
            format!(
                "{{\"identidade\":\"{}\",\"ligados\":[],\"ultima_ordem\":{{\"assinatura_sha256\":\"{hash}\",\"resultado\":\"talvez\",\"quando\":1}}}}",
                "11".repeat(32)
            ),
            format!(
                "{{\"identidade\":\"{}\",\"ligados\":[],\"ultima_ordem\":{{\"assinatura_sha256\":\"{hash}\",\"resultado\":\"recusada\",\"motivo\":\"Com Espaço\",\"quando\":1}}}}",
                "11".repeat(32)
            ),
        ] {
            assert!(mods_da_saida(&torto).is_err(), "{torto}");
        }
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
