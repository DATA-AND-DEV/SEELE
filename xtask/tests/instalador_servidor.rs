//! O modo servidor do `install.sh` (`--servidor`, `--cego`, `--desinstalar`),
//! rodado de verdade, sem root e sem rede.
//!
//! # Como, sem root
//!
//! O script escreve sob `SEELE_RAIZ`, uma pasta temporária, no lugar de `/`, e
//! tudo o que mexe no sistema é um dublê no começo do `PATH`: o `id` responde
//! root, o `useradd`, o `chown`, o `systemctl` e o `ufw` só anotam o que
//! ouviram, o `runuser` executa o resto como se fosse o usuário `seele`, e o
//! `sudo` só anota (ele nunca roda o `sudo` de verdade de quem testa). O
//! pacote vem de uma versão de mentira servida por `file://`, como nos testes
//! do modo de sempre em `empacotamento.rs`, e o `seeled` dentro dele é um
//! `sh` que anota como foi chamado e imprime um convite na forma do de
//! verdade: a linha do link indentada por dois espaços.
//!
//! # O que fica de fora
//!
//! O systemd de verdade, o `useradd` de verdade e o `ufw` de verdade. A unidade
//! é conferida pelo texto; quem prova que ela sobe é uma VPS.

#![cfg(unix)]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static CONTADOR: AtomicUsize = AtomicUsize::new(0);

fn raiz_do_repositorio() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask/ sempre tem pai")
        .to_owned()
}

fn escrever(caminho: &Path, conteudo: &str, executavel: bool) {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai).expect("a pasta tem que ser criável");
    }
    std::fs::write(caminho, conteudo).expect("o arquivo tem que ser gravável");
    if executavel {
        std::fs::set_permissions(caminho, std::fs::Permissions::from_mode(0o755))
            .expect("o arquivo tem que virar executável");
    }
}

const DEBIAN: &str =
    "PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nID=debian\nVERSION_ID=\"12\"\n";
const UBUNTU: &str = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nVERSION_ID=\"24.04\"\n";

/// O `seeled` de mentira. `convite` imprime como o de verdade
/// (`crates/seele-server/src/main.rs`, `criar_convite`); com o arquivo
/// `FALHA_DO_CONVITE` presente, falha como um banco que não abre.
fn seeled_de_mentira(marca: &str, endereco: &str) -> String {
    format!(
        "#!/bin/sh\n\
         # {marca}\n\
         printf 'seeled %s SEELE_DB=%s pwd=%s\\n' \"$*\" \"$SEELE_DB\" \"$(pwd)\" >> \"$REGISTRO\"\n\
         case \"${{1:-}}\" in\n\
             convite)\n\
                 if [ -f \"$FALHA_DO_CONVITE\" ]; then echo 'erro: o banco não abriu' >&2; exit 1; fi\n\
                 echo 'convite criado para dono'\n\
                 echo\n\
                 alvo='{endereco}:8383'\n\
                 anterior=''\n\
                 for arg in \"$@\"; do\n\
                     if [ \"$anterior\" = --endereco ]; then alvo=\"$arg\"; case \"$arg\" in *:*) ;; *) alvo=\"$arg:8383\" ;; esac; fi\n\
                     anterior=\"$arg\"\n\
                 done\n\
                 echo \"  seele://$alvo/?convite=tok123&fp=abcdef\"\n\
                 echo\n\
                 echo '  Vale uma vez só e por sete dias.'\n\
                 ;;\n\
         esac\n"
    )
}

struct Bancada {
    base: PathBuf,
}

/// Como o script chega ao `sh`.
#[derive(Clone, Copy)]
enum Entrada {
    Arquivo,
    Padrao,
}

/// O endereço curto que o get.seele.sh serve.
const ENDERECO_CURTO: &str = "https://get.seele.sh/vps";

/// A cópia que o `scripts/sincronizar-instalador-vps.mjs` do SEELE-SITE
/// publica em `ENDERECO_CURTO`: este `install.sh` com a linha
/// `ENDERECO_CURTO=""`, e só ela, preenchida.
fn copia_do_endereco_curto(pasta: &Path) -> PathBuf {
    let original = std::fs::read_to_string(raiz_do_repositorio().join("install.sh"))
        .expect("o install.sh tem que ser legível");
    let linha = "\nENDERECO_CURTO=\"\"\n";
    assert_eq!(
        original.matches(linha).count(),
        1,
        "o install.sh tem que ter a linha ENDERECO_CURTO=\"\" uma vez só: é ela que o \
         site troca ao copiar o arquivo para {ENDERECO_CURTO}"
    );
    let copia = pasta.join("vps");
    escrever(
        &copia,
        &original.replace(linha, &format!("\nENDERECO_CURTO=\"{ENDERECO_CURTO}\"\n")),
        false,
    );
    copia
}

impl Bancada {
    fn nova(os_release: &str) -> Bancada {
        let base = std::env::temp_dir().join(format!(
            "seele-install-servidor-{}-{}",
            std::process::id(),
            CONTADOR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("versao")).expect("a bancada tem que ser criável");
        escrever(&base.join("raiz/etc/os-release"), os_release, false);
        escrever(&base.join("registro"), "", false);
        let bancada = Bancada { base };
        bancada.dubles();
        bancada
    }

    fn raiz(&self) -> PathBuf {
        self.base.join("raiz")
    }

    fn ferramentas(&self) -> PathBuf {
        self.base.join("ferramentas")
    }

    fn registro(&self) -> String {
        std::fs::read_to_string(self.base.join("registro")).unwrap_or_default()
    }

    fn unidade(&self) -> String {
        std::fs::read_to_string(self.raiz().join("etc/systemd/system/seeled.service"))
            .unwrap_or_default()
    }

    fn instalado(&self) -> Option<Vec<u8>> {
        std::fs::read(self.raiz().join("usr/local/bin/seeled")).ok()
    }

    fn dubles(&self) {
        let f = self.ferramentas();
        let anota = "printf '%s %s\\n' \"$(basename \"$0\")\" \"$*\" >> \"$REGISTRO\"\n";
        escrever(
            &f.join("id"),
            "#!/bin/sh\n[ \"${1:-}\" = -u ] && { echo \"${ID_U:-0}\"; exit 0; }\necho 'uid=0(root)'\n",
            true,
        );
        escrever(
            &f.join("getent"),
            &format!("#!/bin/sh\n{anota}[ -f \"$USUARIO_SEELE\" ]\n"),
            true,
        );
        escrever(
            &f.join("useradd"),
            &format!("#!/bin/sh\n{anota}: > \"$USUARIO_SEELE\"\n"),
            true,
        );
        escrever(&f.join("chown"), &format!("#!/bin/sh\n{anota}"), true);
        escrever(&f.join("systemctl"), &format!("#!/bin/sh\n{anota}"), true);
        escrever(
            &f.join("ufw"),
            &format!(
                "#!/bin/sh\nif [ \"${{1:-}}\" = status ]; then echo \"Status: ${{UFW:-active}}\"; exit 0; fi\n{anota}"
            ),
            true,
        );
        escrever(
            &f.join("runuser"),
            &format!(
                "#!/bin/sh\n{anota}while [ \"$#\" -gt 0 ] && [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n"
            ),
            true,
        );
        escrever(&f.join("sudo"), &format!("#!/bin/sh\n{anota}"), true);
    }

    /// Publica um pacote na versão de mentira e acrescenta a soma dele à lista.
    fn publicar(&self, pacote: &str, seeled: &str) -> Vec<u8> {
        let conteudo = self.base.join("conteudo");
        let _ = std::fs::remove_dir_all(&conteudo);
        escrever(&conteudo.join("seeled"), seeled, true);
        let destino = self.base.join("versao").join(pacote);
        let tar = Command::new("tar")
            .arg("-czf")
            .arg(&destino)
            .arg("-C")
            .arg(&conteudo)
            .arg("seeled")
            .output()
            .expect("o tar tem que executar");
        assert!(
            tar.status.success(),
            "não consegui montar o pacote de mentira"
        );
        let saida = Command::new("shasum")
            .arg("-a")
            .arg("256")
            .arg(&destino)
            .output()
            .or_else(|_| Command::new("sha256sum").arg(&destino).output())
            .expect("esta máquina tem que ter shasum ou sha256sum");
        let soma = String::from_utf8_lossy(&saida.stdout)
            .split_whitespace()
            .next()
            .expect("o somador devolve a soma")
            .to_owned();
        let lista = self.base.join("versao/SHA256SUMS");
        let mut linhas: Vec<String> = std::fs::read_to_string(&lista)
            .unwrap_or_default()
            .lines()
            .filter(|linha| !linha.ends_with(pacote))
            .map(str::to_owned)
            .collect();
        linhas.push(format!("{soma}  {pacote}"));
        escrever(&lista, &(linhas.join("\n") + "\n"), false);
        seeled.as_bytes().to_vec()
    }

    fn rodar(&self, argumentos: &[&str], arquitetura: &str) -> (i32, String) {
        self.rodar_com(argumentos, "Linux", arquitetura, &[])
    }

    fn rodar_com(
        &self,
        argumentos: &[&str],
        sistema: &str,
        arquitetura: &str,
        ambiente: &[(&str, &str)],
    ) -> (i32, String) {
        self.rodar_script_em(
            &raiz_do_repositorio().join("install.sh"),
            Entrada::Arquivo,
            argumentos,
            sistema,
            arquitetura,
            ambiente,
        )
    }

    /// Roda `script` como arquivo (`sh script …`) ou pela entrada padrão, como
    /// no `curl … | sh -s -- …`, em que o `$0` é o próprio `sh`.
    fn rodar_script(
        &self,
        script: &Path,
        entrada: Entrada,
        argumentos: &[&str],
        ambiente: &[(&str, &str)],
    ) -> (i32, String) {
        self.rodar_script_em(script, entrada, argumentos, "Linux", "x86_64", ambiente)
    }

    fn rodar_script_em(
        &self,
        script: &Path,
        entrada: Entrada,
        argumentos: &[&str],
        sistema: &str,
        arquitetura: &str,
        ambiente: &[(&str, &str)],
    ) -> (i32, String) {
        escrever(
            &self.ferramentas().join("uname"),
            &format!(
                "#!/bin/sh\ncase \"${{1:-}}\" in\n    -m) echo '{arquitetura}' ;;\n    *) echo '{sistema}' ;;\nesac\n"
            ),
            true,
        );
        let caminho = std::env::var("PATH").unwrap_or_default();
        let mut comando = Command::new("sh");
        match entrada {
            Entrada::Arquivo => {
                comando.arg(script);
            }
            Entrada::Padrao => {
                comando
                    .arg("-s")
                    .arg("--")
                    .stdin(std::fs::File::open(script).expect("o script tem que ser legível"));
            }
        }
        comando
            .args(argumentos)
            .env("SEELE_VERSION", "v9.9.9")
            .env(
                "SEELE_BASE",
                format!("file://{}", self.base.join("versao").display()),
            )
            .env("SEELE_RAIZ", self.raiz())
            .env("REGISTRO", self.base.join("registro"))
            .env("USUARIO_SEELE", self.base.join("usuario-seele"))
            .env("FALHA_DO_CONVITE", self.base.join("falha-do-convite"))
            .env(
                "PATH",
                format!("{}:{caminho}", self.ferramentas().display()),
            );
        for (nome, valor) in ambiente {
            comando.env(nome, valor);
        }
        let saida = comando.output().expect("o sh tem que executar");
        (
            saida.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&saida.stdout),
                String::from_utf8_lossy(&saida.stderr)
            ),
        )
    }
}

impl Drop for Bancada {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// A posição da primeira linha do registro que começa com `prefixo`.
fn posicao(registro: &str, prefixo: &str) -> Option<usize> {
    registro
        .lines()
        .position(|linha| linha.starts_with(prefixo))
}

#[test]
fn o_modo_servidor_cego_instala_o_servico_e_imprime_o_convite_do_dono() {
    let bancada = Bancada::nova(DEBIAN);
    let seeled = bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );

    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    let registro = bancada.registro();

    assert_eq!(
        estado, 0,
        "o modo servidor não instalou:\n{texto}\n{registro}"
    );
    assert_eq!(
        bancada.instalado(),
        Some(seeled),
        "o seeled instalado não é o do pacote"
    );

    let dados = bancada.raiz().join("var/lib/seele");
    let modo = std::fs::metadata(&dados)
        .expect("a pasta dos dados tem que existir")
        .permissions()
        .mode();
    assert_eq!(modo & 0o777, 0o700, "a pasta dos dados não é só do seele");

    let unidade = bancada.unidade();
    for linha in [
        "User=seele",
        "Group=seele",
        "WorkingDirectory=/var/lib/seele",
        "Environment=SEELE_DB=/var/lib/seele/seele.db",
        "ExecStart=/usr/local/bin/seeled --cego [::]:8383 --anunciar",
        "Restart=on-failure",
        "NoNewPrivileges=yes",
        "ProtectSystem=strict",
        "ReadWritePaths=/var/lib/seele",
        "PrivateTmp=yes",
        "ProtectHome=yes",
        "WantedBy=multi-user.target",
    ] {
        assert!(
            unidade.lines().any(|l| l == linha),
            "a unidade não tem «{linha}»:\n{unidade}"
        );
    }
    assert!(
        !unidade.contains(&bancada.raiz().display().to_string()),
        "a unidade levou o caminho da raiz falsa, e não o da máquina:\n{unidade}"
    );

    assert!(
        registro.lines().any(|l| l.starts_with("useradd ")
            && l.contains("--system")
            && l.contains("--shell /usr/sbin/nologin")
            && l.ends_with(" seele")),
        "não criou o usuário de sistema seele sem shell:\n{registro}"
    );
    assert!(
        registro.contains("ufw allow 8383/udp"),
        "com o ufw ligado, não liberou a porta 8383/udp:\n{registro}"
    );

    // O convite do dono, como o usuário seele, com o banco dele, e **antes**
    // de o serviço ligar: um seeled sem convite nenhum aceita qualquer um.
    let convite = posicao(&registro, "seeled convite --dono dono")
        .unwrap_or_else(|| panic!("não pediu o convite do dono:\n{registro}"));
    let linha_do_convite = registro.lines().nth(convite).unwrap_or_default();
    let banco = format!("SEELE_DB={}", dados.join("seele.db").display());
    assert!(
        linha_do_convite.contains(&banco),
        "o convite do dono não foi criado no banco do servidor:\n{linha_do_convite}"
    );
    assert!(
        registro
            .lines()
            .take(convite)
            .any(|l| l.starts_with("runuser -u seele --")),
        "o convite do dono não rodou como o usuário seele:\n{registro}"
    );
    let ligou = posicao(&registro, "systemctl restart seeled.service")
        .unwrap_or_else(|| panic!("não ligou o serviço:\n{registro}"));
    assert!(
        convite < ligou,
        "o serviço ligou antes do convite do dono:\n{registro}"
    );
    assert!(
        registro.contains("systemctl enable --quiet seeled.service"),
        "não deixou o serviço ligando com a máquina:\n{registro}"
    );

    assert!(
        texto.contains(
            "Abra este link no SEELE: você vira o dono deste servidor. Ele vale uma vez."
        ),
        "a frase do convite do dono não saiu:\n{texto}"
    );
    assert!(
        texto.contains("  seele://203.0.113.7:8383/?convite=tok123&fp=abcdef"),
        "o link do dono não saiu:\n{texto}"
    );
    assert!(
        !texto.contains("só vale dentro da rede"),
        "um endereço público foi chamado de interno:\n{texto}"
    );
}

#[test]
fn reexecutar_atualiza_o_programa_sem_criar_outro_dono_nem_outro_usuario() {
    let bancada = Bancada::nova(UBUNTU);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    assert_eq!(estado, 0, "a primeira instalação falhou:\n{texto}");
    // O banco que o seeled de verdade teria criado ao subir.
    escrever(
        &bancada.raiz().join("var/lib/seele/seele.db"),
        "banco",
        false,
    );

    let novo = bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("dois", "203.0.113.7"),
    );
    escrever(&bancada.base.join("registro"), "", false);
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    let registro = bancada.registro();

    assert_eq!(
        estado, 0,
        "a segunda instalação falhou:\n{texto}\n{registro}"
    );
    assert_eq!(
        bancada.instalado(),
        Some(novo),
        "reexecutar não atualizou o programa"
    );
    assert_eq!(
        std::fs::read_to_string(bancada.raiz().join("var/lib/seele/seele.db")).ok(),
        Some("banco".to_owned()),
        "reexecutar mexeu no banco"
    );
    assert!(
        !registro.contains("useradd"),
        "reexecutar criou o usuário de novo:\n{registro}"
    );
    assert!(
        !registro.contains("seeled convite"),
        "reexecutar criou outro convite de dono:\n{registro}"
    );
    assert!(
        registro.contains("systemctl restart seeled.service"),
        "reexecutar não reiniciou o serviço com o programa novo:\n{registro}"
    );
    assert!(
        texto.contains("Este servidor já tem dono")
            && texto.contains("seeled convite \"nome da pessoa\""),
        "reexecutar não disse como criar um convite comum:\n{texto}"
    );
    assert!(
        !texto.contains("Abra este link"),
        "reexecutar imprimiu convite de dono:\n{texto}"
    );
}

#[test]
fn um_servidor_comum_sobe_sem_cego_e_um_cego_nao_volta_atras() {
    // Comum, com o ufw desligado: sem --cego na unidade, e sem mexer no ufw.
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    let (estado, texto) =
        bancada.rodar_com(&["--servidor"], "Linux", "x86_64", &[("UFW", "inactive")]);
    assert_eq!(estado, 0, "o servidor comum não instalou:\n{texto}");
    assert!(
        bancada
            .unidade()
            .lines()
            .any(|l| l == "ExecStart=/usr/local/bin/seeled [::]:8383 --anunciar"),
        "o servidor comum não ficou comum:\n{}",
        bancada.unidade()
    );
    assert!(
        !bancada.registro().contains("ufw allow"),
        "com o ufw desligado, mexeu nele:\n{}",
        bancada.registro()
    );

    // Comum e com dados: pedir --cego é recusado, e nada muda.
    escrever(
        &bancada.raiz().join("var/lib/seele/seele.db"),
        "banco",
        false,
    );
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    assert_ne!(
        estado, 0,
        "um servidor comum com dados virou cego:\n{texto}"
    );
    assert!(
        texto.contains("só\n       é cego se nascer cego"),
        "a recusa não disse por quê:\n{texto}"
    );
    assert!(
        bancada
            .unidade()
            .lines()
            .any(|l| l == "ExecStart=/usr/local/bin/seeled [::]:8383 --anunciar"),
        "a recusa mexeu na unidade"
    );

    // Cego uma vez, cego sempre: reexecutar sem --cego mantém.
    let cega = Bancada::nova(DEBIAN);
    cega.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    assert_eq!(cega.rodar(&["--servidor", "--cego"], "x86_64").0, 0);
    let (estado, texto) = cega.rodar(&["--servidor"], "x86_64");
    assert_eq!(estado, 0, "reexecutar um cego sem --cego falhou:\n{texto}");
    assert!(
        cega.unidade()
            .lines()
            .any(|l| l == "ExecStart=/usr/local/bin/seeled --cego [::]:8383 --anunciar"),
        "um servidor cego deixou de ser cego:\n{}",
        cega.unidade()
    );
    assert!(
        texto.contains("continua cego"),
        "não avisou que continua cego:\n{texto}"
    );
}

#[test]
fn sem_o_convite_do_dono_num_servidor_novo_o_servico_nao_liga() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    escrever(&bancada.base.join("falha-do-convite"), "", false);

    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    let registro = bancada.registro();

    assert_ne!(
        estado, 0,
        "sem convite do dono, o script terminou bem:\n{texto}"
    );
    assert!(
        texto.contains("o banco não abriu"),
        "não mostrou o que o seeled disse:\n{texto}"
    );
    assert!(
        !registro.contains("systemctl restart") && !registro.contains("systemctl enable"),
        "sem convite, o servidor ligou aberto a qualquer um:\n{registro}"
    );
    assert!(
        !bancada
            .raiz()
            .join("var/lib/seele/.convite-do-dono-criado")
            .exists(),
        "marcou um convite de dono que não saiu"
    );
}

#[test]
fn um_seeled_que_nao_conhece_o_convite_do_dono_nao_vira_convite_do_dono() {
    // O `seeled convite` de antes da 2.0 lê `--dono` como o nome do convite:
    // imprime um link comum, que não faria ninguém dono.
    let antigo = seeled_de_mentira("antigo", "203.0.113.7")
        .replace("convite criado para dono", "convite criado para --dono");
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar("seele-cli-9.9.9-linux.tar.gz", &antigo);

    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");

    assert_ne!(
        estado, 0,
        "um convite comum saiu como convite do dono:\n{texto}"
    );
    assert!(
        texto.contains("não sabe criar o convite do dono"),
        "não disse por quê:\n{texto}"
    );
    assert!(
        !texto.contains("Abra este link"),
        "imprimiu o link como se fosse do dono:\n{texto}"
    );
}

#[test]
fn um_convite_com_endereco_interno_vem_com_o_aviso_de_trocar() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "10.0.0.5"),
    );
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert!(
        texto.contains("10.0.0.5:8383") && texto.contains("só vale dentro da rede"),
        "o endereço interno no convite não foi apontado:\n{texto}"
    );
}

/// `--endereco` vai ao `seeled convite --dono --endereco`, e o convite sai
/// com o endereço público, sem o aviso de trocar.
#[test]
fn o_endereco_publico_vai_ao_convite_do_dono() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "10.0.0.5"),
    );
    let (estado, texto) = bancada.rodar(
        &["--servidor", "--cego", "--endereco", "203.0.113.7"],
        "x86_64",
    );
    assert_eq!(estado, 0, "{texto}");
    assert!(
        bancada
            .registro()
            .contains("convite --dono --endereco 203.0.113.7 dono"),
        "o endereço não foi ao seeled:\n{}",
        bancada.registro()
    );
    assert!(
        texto.contains("seele://203.0.113.7:8383") && !texto.contains("só vale dentro da rede"),
        "{texto}"
    );
    let (estado, texto) =
        Bancada::nova(DEBIAN).rodar(&["--servidor", "--endereco", "a b"], "x86_64");
    assert_ne!(estado, 0, "{texto}");
    let (estado, texto) = Bancada::nova(DEBIAN).rodar(&["--endereco", "1.2.3.4"], "x86_64");
    assert_ne!(estado, 0, "{texto}");
}

#[test]
fn arm64_baixa_o_pacote_dele_e_sem_ele_recebe_a_frase_de_compilar() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("x86", "203.0.113.7"),
    );

    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "aarch64");
    assert_ne!(estado, 0, "instalou o pacote x86_64 numa arm64:\n{texto}");
    assert!(
        texto.contains("não publica o servidor para linux arm64")
            && texto.contains("Compile do código-fonte")
            && texto.contains("Docker"),
        "a recusa da arm64 não diz o que fazer:\n{texto}"
    );
    assert_eq!(
        bancada.instalado(),
        None,
        "a recusa deixou um seeled instalado"
    );

    let arm = bancada.publicar(
        "seele-cli-9.9.9-linux-arm64.tar.gz",
        &seeled_de_mentira("arm", "203.0.113.7"),
    );
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "aarch64");
    assert_eq!(
        estado, 0,
        "com o pacote arm64 publicado, não instalou:\n{texto}"
    );
    assert_eq!(
        bancada.instalado(),
        Some(arm),
        "não instalou o pacote arm64"
    );
}

#[test]
fn o_modo_servidor_recusa_o_que_nao_conhece_sem_instalar_nada() {
    for (os_release, sistema, arquitetura, frase) in [
        (
            "ID=fedora\nVERSION_ID=41\n",
            "Linux",
            "x86_64",
            "conhece Debian e Ubuntu",
        ),
        (DEBIAN, "Darwin", "arm64", "é para uma VPS com Linux"),
        (DEBIAN, "Linux", "riscv64", "x86_64 e arm64"),
    ] {
        let bancada = Bancada::nova(os_release);
        bancada.publicar(
            "seele-cli-9.9.9-linux.tar.gz",
            &seeled_de_mentira("um", "203.0.113.7"),
        );
        let (estado, texto) =
            bancada.rodar_com(&["--servidor", "--cego"], sistema, arquitetura, &[]);
        assert_ne!(estado, 0, "{sistema} {arquitetura}: instalou:\n{texto}");
        assert!(
            texto.contains(frase),
            "{sistema} {arquitetura}: a recusa não diz por quê:\n{texto}"
        );
        assert_eq!(
            bancada.instalado(),
            None,
            "{sistema} {arquitetura}: instalou o seeled"
        );
        assert!(
            bancada.registro().is_empty(),
            "{sistema} {arquitetura}: mexeu no sistema"
        );
    }
}

#[test]
fn sem_root_roda_de_novo_com_sudo_e_as_opcoes_erradas_sao_recusadas() {
    let bancada = Bancada::nova(DEBIAN);
    let (_, texto) = bancada.rodar_com(
        &["--servidor", "--cego"],
        "Linux",
        "x86_64",
        &[("ID_U", "1000")],
    );
    let registro = bancada.registro();
    let script = raiz_do_repositorio().join("install.sh");
    assert!(
        registro.lines().any(|l| l.starts_with("sudo env ")
            && l.ends_with(&format!("sh {} --servidor --cego", script.display()))),
        "sem root, não rodou de novo com sudo e as mesmas opções:\n{registro}\n{texto}"
    );
    assert!(
        texto.contains("precisa de root"),
        "não disse por que pediu o sudo:\n{texto}"
    );
    assert_eq!(bancada.instalado(), None, "sem root, instalou mesmo assim");

    let (estado, texto) = bancada.rodar(&["--cego"], "x86_64");
    assert_ne!(estado, 0, "--cego sozinho foi aceito:\n{texto}");
    assert!(
        texto.contains("--cego vale só junto com --servidor"),
        "{texto}"
    );

    let (estado, texto) = bancada.rodar(&["--servidr"], "x86_64");
    assert_ne!(estado, 0, "uma opção errada foi aceita:\n{texto}");
    assert!(texto.contains("não conheço a opção «--servidr»"), "{texto}");
}

#[test]
fn desinstalar_para_o_servico_e_guarda_os_dados() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    assert_eq!(bancada.rodar(&["--servidor", "--cego"], "x86_64").0, 0);
    escrever(
        &bancada.raiz().join("var/lib/seele/seele.db"),
        "banco",
        false,
    );
    escrever(&bancada.base.join("registro"), "", false);

    // Sem rede nenhuma: a base aponta para uma porta que recusa.
    let (estado, texto) = bancada.rodar_com(
        &["--desinstalar"],
        "Linux",
        "x86_64",
        &[("SEELE_BASE", "http://127.0.0.1:9/v9.9.9")],
    );
    let registro = bancada.registro();

    assert_eq!(estado, 0, "desinstalar falhou:\n{texto}\n{registro}");
    assert!(
        registro.contains("systemctl disable --now seeled.service"),
        "não parou o serviço:\n{registro}"
    );
    assert!(bancada.unidade().is_empty(), "a unidade ficou");
    assert!(
        registro.contains("ufw delete allow 8383/udp"),
        "não fechou a porta:\n{registro}"
    );
    assert_eq!(
        std::fs::read_to_string(bancada.raiz().join("var/lib/seele/seele.db")).ok(),
        Some("banco".to_owned()),
        "desinstalar apagou os dados"
    );
    assert!(
        texto.contains("Nada dos dados foi apagado") && texto.contains("/var/lib/seele"),
        "não disse onde os dados ficaram:\n{texto}"
    );
}

/// `curl -fsSL https://get.seele.sh/vps | sudo sh`: a cópia do endereço curto
/// instala o servidor cego sem opção nenhuma, aceita as de quem roda, e as
/// frases citam o comando curto.
#[test]
fn a_copia_do_endereco_curto_ja_vem_no_modo_servidor_cego() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    let copia = copia_do_endereco_curto(&bancada.base);

    let (estado, texto) = bancada.rodar_script(&copia, Entrada::Padrao, &[], &[]);
    let registro = bancada.registro();
    assert_eq!(
        estado, 0,
        "a cópia curta não instalou:\n{texto}\n{registro}"
    );
    assert!(
        bancada
            .unidade()
            .lines()
            .any(|l| l == "ExecStart=/usr/local/bin/seeled --cego [::]:8383 --anunciar"),
        "a cópia curta não instalou o servidor cego:\n{}",
        bancada.unidade()
    );
    assert!(
        texto.contains("  seele://203.0.113.7:8383/?convite=tok123&fp=abcdef"),
        "a cópia curta não imprimiu o convite do dono:\n{texto}"
    );

    // As opções continuam passáveis, depois do `sh -s --`.
    let (estado, texto) = bancada.rodar_script(&copia, Entrada::Padrao, &["--ajuda"], &[]);
    assert_eq!(estado, 0, "{texto}");
    assert!(
        texto.contains(&format!(
            "curl -fsSL {ENDERECO_CURTO} | sudo sh -s -- --porta 8384"
        )),
        "a ajuda da cópia curta não mostra o comando curto:\n{texto}"
    );

    // Sem root, pelo `curl | sh`: diz o comando curto com o sudo, com e sem
    // as opções de quem rodou, e não instala nada.
    let sem_root = Bancada::nova(DEBIAN);
    let copia = copia_do_endereco_curto(&sem_root.base);
    let (estado, texto) = sem_root.rodar_script(&copia, Entrada::Padrao, &[], &[("ID_U", "1000")]);
    assert_ne!(estado, 0, "{texto}");
    assert!(
        texto.contains(&format!("curl -fsSL {ENDERECO_CURTO} | sudo sh"))
            && !texto.contains("raw.githubusercontent.com"),
        "sem root, a cópia curta não disse o comando curto com sudo:\n{texto}"
    );
    let (_, texto) = sem_root.rodar_script(
        &copia,
        Entrada::Padrao,
        &["--porta", "8384"],
        &[("ID_U", "1000")],
    );
    assert!(
        texto.contains(&format!(
            "curl -fsSL {ENDERECO_CURTO} | sudo sh -s -- --porta 8384"
        )),
        "sem root, a cópia curta perdeu as opções de quem rodou:\n{texto}"
    );
    assert_eq!(sem_root.instalado(), None, "sem root, instalou mesmo assim");

    // Baixada num arquivo e rodada sem root: roda de novo com sudo, com as
    // opções de quem rodou, sem repetir as que o arquivo já põe.
    let (_, _) = sem_root.rodar_script(&copia, Entrada::Arquivo, &[], &[("ID_U", "1000")]);
    assert!(
        sem_root
            .registro()
            .lines()
            .any(|l| l.starts_with("sudo env ") && l.ends_with(&format!("sh {}", copia.display()))),
        "a cópia curta baixada não rodou de novo com sudo:\n{}",
        sem_root.registro()
    );

    // O install.sh do repositório continua pedindo --servidor.
    let (_, texto) = Bancada::nova(DEBIAN).rodar(&["--ajuda"], "x86_64");
    assert!(
        !texto.contains(ENDERECO_CURTO),
        "o install.sh do repositório se diz a cópia curta:\n{texto}"
    );
}

/// `--porta` vai à unidade, ao ufw e ao convite do dono; reexecutar sem ela
/// mantém a da unidade, e desinstalar fecha a certa.
#[test]
fn a_porta_pedida_vai_a_unidade_ao_firewall_e_ao_convite() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego", "--porta", "8384"], "x86_64");
    let registro = bancada.registro();
    assert_eq!(estado, 0, "{texto}\n{registro}");
    assert!(
        bancada
            .unidade()
            .lines()
            .any(|l| l == "ExecStart=/usr/local/bin/seeled --cego [::]:8384 --anunciar"),
        "a porta não foi à unidade:\n{}",
        bancada.unidade()
    );
    assert!(
        registro.contains("ufw allow 8384/udp") && !registro.contains("ufw allow 8383/udp"),
        "o ufw não liberou a porta pedida:\n{registro}"
    );
    assert!(
        texto.contains("  seele://203.0.113.7:8384/?convite=tok123&fp=abcdef"),
        "o convite do dono não leva a porta pedida:\n{texto}"
    );
    assert!(
        texto.contains("porta:               8384, tipo UDP"),
        "{texto}"
    );

    // Reexecutar sem --porta: a da unidade continua.
    escrever(
        &bancada.raiz().join("var/lib/seele/seele.db"),
        "banco",
        false,
    );
    escrever(&bancada.base.join("registro"), "", false);
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert!(
        bancada
            .unidade()
            .lines()
            .any(|l| l == "ExecStart=/usr/local/bin/seeled --cego [::]:8384 --anunciar"),
        "reexecutar sem --porta voltou à padrão:\n{}",
        bancada.unidade()
    );
    assert!(
        texto.contains("convite --endereco <IP público>:8384"),
        "a dica do convite comum não leva a porta:\n{texto}"
    );

    // Mudar de porta fecha a antiga.
    escrever(&bancada.base.join("registro"), "", false);
    let (estado, texto) = bancada.rodar(&["--servidor", "--porta=8390"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    let registro = bancada.registro();
    assert!(
        registro.contains("ufw delete allow 8384/udp") && registro.contains("ufw allow 8390/udp"),
        "mudar de porta não trocou a regra do ufw:\n{registro}"
    );

    // Desinstalar fecha a porta que a unidade usava.
    escrever(&bancada.base.join("registro"), "", false);
    let (estado, texto) = bancada.rodar(&["--desinstalar"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert!(
        bancada.registro().contains("ufw delete allow 8390/udp"),
        "desinstalar não fechou a porta da unidade:\n{}",
        bancada.registro()
    );

    // Com --endereco, a porta vai junto ao seeled, também em IPv6.
    for (endereco, esperado) in [
        ("203.0.113.9", "--endereco 203.0.113.9:8384 dono"),
        (
            "vps.exemplo.org:9000",
            "--endereco vps.exemplo.org:9000 dono",
        ),
        ("2001:db8::1", "--endereco [2001:db8::1]:8384 dono"),
        ("[2001:db8::1]", "--endereco [2001:db8::1]:8384 dono"),
    ] {
        let outra = Bancada::nova(DEBIAN);
        outra.publicar(
            "seele-cli-9.9.9-linux.tar.gz",
            &seeled_de_mentira("um", "10.0.0.5"),
        );
        let (estado, texto) = outra.rodar(
            &[
                "--servidor",
                "--cego",
                "--porta",
                "8384",
                "--endereco",
                endereco,
            ],
            "x86_64",
        );
        assert_eq!(estado, 0, "{endereco}: {texto}");
        assert!(
            outra.registro().contains(esperado),
            "{endereco}: o endereço com a porta não foi ao seeled:\n{}",
            outra.registro()
        );
    }

    // O que não é porta é recusado antes de mexer no sistema.
    for (argumentos, frase) in [
        (&["--servidor", "--porta", "80"][..], "fora do intervalo"),
        (&["--servidor", "--porta", "70000"][..], "fora do intervalo"),
        (
            &["--servidor", "--porta", "oito"][..],
            "não é um número de porta",
        ),
        (&["--servidor", "--porta"][..], "--porta precisa do número"),
        (
            &["--porta", "8384"][..],
            "--porta vale só junto com --servidor",
        ),
    ] {
        let recusa = Bancada::nova(DEBIAN);
        let (estado, texto) = recusa.rodar(argumentos, "x86_64");
        assert_ne!(estado, 0, "{argumentos:?}: aceitou:\n{texto}");
        assert!(texto.contains(frase), "{argumentos:?}: {texto}");
        assert!(
            recusa.registro().is_empty(),
            "{argumentos:?}: mexeu no sistema"
        );
    }
}

/// **O anúncio no ponto** (ADR 0079): ligado por padrão, com o endereço
/// escrito e o `--anunciar` depois dele; o `--sem-anunciar` fica guardado na
/// unidade e sobrevive ao comando curto; e uma unidade de antes do anúncio
/// passa a anunciar ao atualizar, na porta que já tinha.
#[test]
fn o_anuncio_no_ponto_e_padrao_e_a_escolha_de_desligar_fica() {
    let bancada = Bancada::nova(DEBIAN);
    bancada.publicar(
        "seele-cli-9.9.9-linux.tar.gz",
        &seeled_de_mentira("um", "203.0.113.7"),
    );
    let linha = |b: &Bancada| {
        b.unidade()
            .lines()
            .find(|l| l.starts_with("ExecStart="))
            .unwrap_or_default()
            .to_owned()
    };
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego", "--sem-anunciar"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert_eq!(linha(&bancada), "ExecStart=/usr/local/bin/seeled --cego");
    assert!(
        bancada
            .unidade()
            .lines()
            .any(|l| l == "# Sem anúncio no ponto de encontro (--sem-anunciar)."),
        "a escolha de não anunciar não ficou na unidade:\n{}",
        bancada.unidade()
    );
    assert!(texto.contains("sem anúncio (--sem-anunciar)"), "{texto}");
    escrever(
        &bancada.raiz().join("var/lib/seele/seele.db"),
        "banco",
        false,
    );

    // O comando curto de novo, sem opção: continua sem anúncio.
    let (estado, texto) = bancada.rodar(&["--servidor", "--cego"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert_eq!(linha(&bancada), "ExecStart=/usr/local/bin/seeled --cego");

    // --anunciar volta, e a marca sai.
    let (estado, texto) = bancada.rodar(&["--servidor", "--anunciar"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert_eq!(
        linha(&bancada),
        "ExecStart=/usr/local/bin/seeled --cego [::]:8383 --anunciar"
    );
    assert!(!bancada.unidade().contains("--sem-anunciar"));
    assert!(
        texto.contains("seele://CÓDIGO e seele://nome acham"),
        "{texto}"
    );

    // Uma unidade de antes do anúncio, noutra porta: passa a anunciar, e a
    // porta continua.
    let antiga = bancada.raiz().join("etc/systemd/system/seeled.service");
    let texto_antigo = bancada
        .unidade()
        .replace("[::]:8383 --anunciar", "[::]:8384");
    escrever(&antiga, &texto_antigo, false);
    let (estado, texto) = bancada.rodar(&["--servidor"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert_eq!(
        linha(&bancada),
        "ExecStart=/usr/local/bin/seeled --cego [::]:8384 --anunciar"
    );

    // E a porta lida de uma unidade com anúncio, sem --porta.
    let (estado, texto) = bancada.rodar(&["--servidor"], "x86_64");
    assert_eq!(estado, 0, "{texto}");
    assert_eq!(
        linha(&bancada),
        "ExecStart=/usr/local/bin/seeled --cego [::]:8384 --anunciar"
    );

    // Fora do modo servidor, a opção é recusada antes de mexer no sistema.
    let recusa = Bancada::nova(DEBIAN);
    let (estado, texto) = recusa.rodar(&["--sem-anunciar"], "x86_64");
    assert_ne!(estado, 0, "{texto}");
    assert!(texto.contains("valem só junto com --servidor"), "{texto}");
    assert!(recusa.registro().is_empty());
}
