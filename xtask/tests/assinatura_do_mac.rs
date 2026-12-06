//! A assinatura do macOS (`empacotar/assinatura-do-mac.sh`), com o `codesign`
//! de verdade, num `.app` de brinquedo.
//!
//! O fluxo oficial (Developer ID, notarização) não roda aqui: ele pede a
//! identidade da equipe paga e conversa com a Apple. O que roda é o que não
//! depende de nenhuma das duas, e é onde a ordem e a conferência moram:
//!
//! - a assinatura **de dentro para fora**, com hardened runtime em todos os
//!   Mach-O, os direitos do app só no app e nenhum no `seeled`;
//! - a conferência do `ensaio`, que tem de recusar o que a do `oficial`
//!   recusaria: um binário sem runtime, um direito proibido;
//! - a conferência do `oficial`, que tem de recusar o ad-hoc;
//! - o tar do atualizador, no formato que o atualizador do Tauri lê.
//!
//! E, como texto, a ordem do `macos.sh`: notarizar e grampear o app antes do
//! tar, o tar antes do DMG, e a conferência final depois de tudo.
//!
//! Só no macOS: fora dele não há `codesign`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("o xtask mora na raiz do workspace")
        .to_path_buf()
}

fn ler(caminho: &str) -> String {
    std::fs::read_to_string(raiz().join(caminho)).expect("legível")
}

static CONTADOR: AtomicUsize = AtomicUsize::new(0);

/// Um `.app` de brinquedo: dois executáveis (cópias do `/usr/bin/true`) e o
/// `Info.plist` com o identificador do SEELE.
struct Brinquedo {
    base: PathBuf,
}

impl Brinquedo {
    fn novo() -> Option<Brinquedo> {
        if !cfg!(target_os = "macos") || !Path::new("/usr/bin/codesign").exists() {
            eprintln!("PULADO: sem codesign (só roda no macOS).");
            return None;
        }
        let base = std::env::temp_dir().join(format!(
            "seele-assinatura-mac-{}-{}",
            std::process::id(),
            CONTADOR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&base);
        let macos = base.join("SEELE.app/Contents/MacOS");
        std::fs::create_dir_all(&macos).expect("a pasta do brinquedo");
        for nome in ["seele-app", "seeled"] {
            std::fs::copy("/usr/bin/true", macos.join(nome)).expect("um executável de brinquedo");
        }
        std::fs::write(
            base.join("SEELE.app/Contents/Info.plist"),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\
             <key>CFBundleExecutable</key><string>seele-app</string>\
             <key>CFBundleIdentifier</key><string>tech.datadev.seele</string>\
             <key>CFBundlePackageType</key><string>APPL</string></dict></plist>\n",
        )
        .expect("o Info.plist do brinquedo");
        Some(Brinquedo { base })
    }

    fn app(&self) -> PathBuf {
        self.base.join("SEELE.app")
    }

    /// Roda um trecho de shell com o ajudante carregado, na pasta do
    /// brinquedo. Devolve o estado e a saída inteira.
    fn rodar(&self, modo: &str, trecho: &str) -> (i32, String) {
        let saida = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(". \"$RAIZ/empacotar/assinatura-do-mac.sh\"\n{trecho}"))
            .current_dir(&self.base)
            .env("RAIZ", raiz())
            .env("SEELE_MAC_ASSINATURA", modo)
            .env("DIREITOS", raiz().join("apps/seele-app/Entitlements.plist"))
            .env_remove("DIREITOS_DO_APP_MAC")
            .output()
            .expect("o sh tem de rodar");
        (
            saida.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&saida.stdout),
                String::from_utf8_lossy(&saida.stderr)
            ),
        )
    }

    fn assinar(&self) {
        let (estado, texto) = self.rodar(
            "ensaio",
            "assinar_app_do_mac SEELE.app - \"$DIREITOS\"",
        );
        assert_eq!(estado, 0, "a assinatura de dentro para fora falhou:\n{texto}");
    }
}

impl Drop for Brinquedo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn detalhes(caminho: &Path) -> String {
    let saida = Command::new("/usr/bin/codesign")
        .arg("-dvvv")
        .arg(caminho)
        .output()
        .expect("codesign -dvvv");
    String::from_utf8_lossy(&saida.stderr).into_owned()
}

fn direitos(caminho: &Path) -> String {
    let saida = Command::new("/usr/bin/codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(caminho)
        .output()
        .expect("codesign -d --entitlements");
    String::from_utf8_lossy(&saida.stdout).into_owned()
}

#[test]
fn o_ensaio_assina_tudo_com_runtime_e_so_o_app_leva_direitos() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    let app = brinquedo.app();
    for binario in [app.clone(), app.join("Contents/MacOS/seele-app"), app.join("Contents/MacOS/seeled")] {
        let d = detalhes(&binario);
        assert!(
            d.contains("(adhoc,runtime)"),
            "{} saiu sem hardened runtime:\n{d}",
            binario.display()
        );
    }
    let do_app = direitos(&app);
    for direito in [
        "com.apple.security.device.audio-input",
        "com.apple.security.device.camera",
        "com.apple.security.cs.disable-library-validation",
    ] {
        assert!(do_app.contains(direito), "o app saiu sem {direito}:\n{do_app}");
    }
    assert!(
        !do_app.contains("get-task-allow"),
        "get-task-allow na distribuição:\n{do_app}"
    );
    let do_seeled = direitos(&app.join("Contents/MacOS/seeled"));
    assert!(
        do_seeled.trim().is_empty(),
        "o seeled não precisa de direito nenhum, e saiu com:\n{do_seeled}"
    );
    assert!(
        detalhes(&app.join("Contents/MacOS/seeled")).contains("Identifier=tech.datadev.seele.seeled"),
        "o seeled tem de levar o identificador sob o do app"
    );

    let (estado, texto) = brinquedo.rodar("ensaio", "conferir_assinatura_do_mac SEELE.app -");
    assert_eq!(estado, 0, "a conferência do ensaio recusou o que acabou de assinar:\n{texto}");
}

#[test]
fn a_conferencia_do_ensaio_recusa_um_binario_sem_runtime() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    // O seeled sem runtime, e o app reassinado por cima, para o selo do
    // bundle continuar válido: só a flag é que falta.
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        "codesign -f -s - SEELE.app/Contents/MacOS/seeled 2>/dev/null && \
         codesign -f -s - --options runtime --entitlements \"$DIREITOS\" SEELE.app 2>/dev/null && \
         conferir_assinatura_do_mac SEELE.app -",
    );
    assert_ne!(estado, 0, "um seeled sem runtime passou:\n{texto}");
    assert!(
        texto.contains("seeled: sem hardened runtime"),
        "a recusa tem de nomear o binário:\n{texto}"
    );
}

#[test]
fn a_conferencia_recusa_get_task_allow() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    let ruim = brinquedo.base.join("ruim.plist");
    std::fs::write(
        &ruim,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\
         <key>com.apple.security.get-task-allow</key><true/></dict></plist>\n",
    )
    .expect("os direitos ruins");
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        "codesign -f -s - --options runtime --entitlements ruim.plist SEELE.app 2>/dev/null && \
         conferir_assinatura_do_mac SEELE.app -",
    );
    assert_ne!(estado, 0, "get-task-allow passou:\n{texto}");
    assert!(
        texto.contains("direito proibido na distribuição com.apple.security.get-task-allow"),
        "{texto}"
    );
}

#[test]
fn a_conferencia_oficial_recusa_o_ad_hoc() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    let (estado, texto) = brinquedo.rodar(
        "oficial",
        "SEELE_MAC_TIME=ABCDE12345 conferir_assinatura_do_mac SEELE.app -",
    );
    assert_ne!(estado, 0, "o oficial aceitou ad-hoc:\n{texto}");
    assert!(
        texto.contains("não está assinado com Developer ID Application do time ABCDE12345"),
        "{texto}"
    );
    // Recusado por não satisfazer o requisito, e não por erro de sintaxe dele:
    // com o requisito quebrado, esta recusa passava e a Developer ID certa
    // também era recusada.
    assert!(
        !texto.contains("não conseguiu testar o requisito"),
        "o codesign não entendeu o requisito:\n{texto}"
    );
}

/// O requisito Developer ID chega ao `codesign` como texto válido: no ad-hoc
/// a resposta é «não satisfaz» (saída 3), e não erro de sintaxe (saída 1).
/// A forma `-R="=…"` dava `==…` ao `codesign` e reprovou a primeira
/// assinatura real com a Developer ID.
#[test]
fn o_requisito_developer_id_e_texto_que_o_codesign_entende() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    let (estado, texto) = brinquedo.rodar(
        "oficial",
        "satisfaz_developer_id_do_mac SEELE.app ABCDE12345",
    );
    assert_ne!(estado, 0, "o ad-hoc satisfez o requisito Developer ID:\n{texto}");
    assert!(
        !texto.contains("não conseguiu testar o requisito"),
        "o codesign não entendeu o requisito:\n{texto}"
    );
    let ajudante = ler("empacotar/assinatura-do-mac.sh");
    assert!(
        !ajudante.contains("-R=\"="),
        "a forma -R=\"=…\" voltou: o codesign a lê como «==…»"
    );
}

#[test]
fn o_local_continua_aceitando_o_cdhash_do_ad_hoc() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    let (estado, texto) = brinquedo.rodar("local", "conferir_assinatura_do_mac SEELE.app -");
    assert_eq!(estado, 0, "o local recusou o ad-hoc:\n{texto}");
    assert!(texto.contains("cdhash"), "{texto}");
}

#[test]
fn um_modo_que_nao_existe_nao_cai_no_local() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    let (estado, texto) = brinquedo.rodar("ofical", "modo_da_assinatura_do_mac");
    assert_ne!(estado, 0, "«ofical» virou modo:\n{texto}");
}

#[test]
fn o_tar_do_atualizador_tem_tudo_debaixo_do_app_e_nada_do_finder() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    // Um atributo estendido no app: não pode atravessar para o tar.
    let _ = Command::new("/usr/bin/xattr")
        .args(["-w", "com.seele.teste", "1"])
        .arg(brinquedo.app().join("Contents/Info.plist"))
        .status();
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        "empacotar_tar_do_atualizador_do_mac SEELE.app saida/SEELE.app.tar.gz",
    );
    // A pasta de saída não existe: o tar tem de falhar dizendo.
    assert_ne!(estado, 0, "o tar fingiu sair numa pasta que não existe:\n{texto}");

    std::fs::create_dir_all(brinquedo.base.join("saida")).expect("a pasta de saída");
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        "empacotar_tar_do_atualizador_do_mac SEELE.app saida/SEELE.app.tar.gz",
    );
    assert_eq!(estado, 0, "o tar não saiu:\n{texto}");
    let lista = Command::new("tar")
        .args(["-tzf"])
        .arg(brinquedo.base.join("saida/SEELE.app.tar.gz"))
        .output()
        .expect("tar -t");
    let lista = String::from_utf8_lossy(&lista.stdout).into_owned();
    // O atualizador do Tauri tira o primeiro componente de cada caminho: tudo
    // tem de estar debaixo de `SEELE.app/`.
    for linha in lista.lines() {
        assert!(
            linha == "SEELE.app/" || linha.starts_with("SEELE.app/"),
            "entrada fora do app: {linha}\n{lista}"
        );
        assert!(!linha.contains("/._"), "metadado do Finder no tar: {linha}");
    }
    assert!(lista.contains("SEELE.app/Contents/_CodeSignature/CodeResources"), "{lista}");
    let pax = Command::new("python3")
        .args([
            "-I",
            "-c",
            "import sys, tarfile\nprint(sum(len(m.pax_headers) for m in tarfile.open(sys.argv[1])))",
        ])
        .arg(brinquedo.base.join("saida/SEELE.app.tar.gz"))
        .output();
    if let Ok(pax) = pax {
        assert_eq!(
            String::from_utf8_lossy(&pax.stdout).trim(),
            "0",
            "o tar levou atributos estendidos em cabeçalhos pax"
        );
    }
}

/// A posição da primeira ocorrência de `trecho` no `macos.sh`, fora dos
/// comentários.
fn posicao(texto: &str, trecho: &str) -> usize {
    let mut pos = 0;
    for linha in texto.lines() {
        if !linha.trim_start().starts_with('#') {
            if let Some(i) = linha.find(trecho) {
                return pos + i;
            }
        }
        pos += linha.len() + 1;
    }
    panic!("o macos.sh não tem «{trecho}» fora dos comentários");
}

#[test]
fn a_ordem_do_macos_sh_e_app_notarizado_tar_dmg_e_conferencia() {
    let macos = ler("empacotar/macos.sh");
    let assinar = posicao(&macos, "assinar_app_do_mac \"$APP\"");
    let notarizar_app = posicao(&macos, "notarizar_do_mac \"$APP\"");
    let tar = posicao(&macos, "empacotar_tar_do_atualizador_do_mac \"$APP\"");
    let sig = posicao(&macos, "assinar_tar_do_atualizador_do_mac \"$TAR\"");
    let conferir_sig = posicao(&macos, "conferir_sig_do_atualizador_do_mac \"$TAR\"");
    let dmg = posicao(&macos, "criar_dmg_do_mac \"$APP\"");
    let assinar_dmg = posicao(&macos, "assinar_dmg_do_mac \"$DMG\"");
    let notarizar_dmg = posicao(&macos, "notarizar_do_mac \"$DMG\"");
    let final_ = posicao(&macos, "conferir_entrega_final_do_mac \"$TAR\" \"$DMG\"");
    let ordem = [
        ("assinar o app", assinar),
        ("notarizar e grampear o app", notarizar_app),
        ("fazer o tar do app grampeado", tar),
        ("assinar o tar com a chave do atualizador", sig),
        ("conferir o .sig", conferir_sig),
        ("fazer o DMG do mesmo app", dmg),
        ("assinar o DMG", assinar_dmg),
        ("notarizar e grampear o DMG", notarizar_dmg),
        ("conferir tudo de novo", final_),
    ];
    for par in ordem.windows(2) {
        assert!(
            par[0].1 < par[1].1,
            "no macos.sh, «{}» tem de vir antes de «{}»",
            par[0].0,
            par[1].0
        );
    }
}

#[test]
fn o_hardened_runtime_so_liga_nos_modos_que_reassinam() {
    // O `tauri.conf.json` do repositório continua ad-hoc sem runtime (ver
    // `o_build_ad_hoc_do_mac_nao_liga_o_hardened_runtime` no app); quem liga é
    // o `macos.sh`, na configuração temporária, e só no oficial e no ensaio.
    let macos = ler("empacotar/macos.sh");
    let liga = macos
        .find("mac[\"hardenedRuntime\"] = True")
        .expect("o macos.sh não liga o hardened runtime em lugar nenhum");
    let condicao = macos[..liga]
        .rfind("if modo in (\"oficial\", \"ensaio\"):")
        .expect("o hardened runtime tem de ligar só dentro do `if modo in (\"oficial\", \"ensaio\")`");
    assert!(
        !macos[condicao..liga].contains("\nelif") && !macos[condicao..liga].contains("\nelse"),
        "o hardened runtime saiu do ramo do oficial e do ensaio"
    );
    // E o Tauri nunca recebe credencial da Apple nesses modos.
    for variavel in ["APPLE_CERTIFICATE", "APPLE_ID", "APPLE_PASSWORD", "APPLE_API_KEY"] {
        assert!(
            macos.contains(&format!("-u {variavel} ")),
            "o build do oficial não tira {variavel} do ambiente do Tauri"
        );
    }
}

#[test]
fn identidade_time_e_perfil_nao_ficam_no_repositorio() {
    // Os três vêm do ambiente. Um Team ID ou um perfil escrito num destes
    // arquivos seria o repositório decidindo por quem publica.
    for arquivo in ["empacotar/macos.sh", "empacotar/assinatura-do-mac.sh", "empacotar/publicar.sh"] {
        let texto = ler(arquivo);
        for linha in texto.lines().filter(|l| !l.trim_start().starts_with('#')) {
            for variavel in ["SEELE_MAC_TIME=", "SEELE_MAC_PERFIL_NOTARIZACAO=", "APPLE_SIGNING_IDENTITY="] {
                if let Some(depois) = linha.split(variavel).nth(1) {
                    let valor = depois.trim_start_matches(['"', '\'']);
                    assert!(
                        valor.is_empty()
                            || valor.starts_with('$')
                            || valor.starts_with('<')
                            // Uma mensagem que cita o valor do ambiente.
                            || valor.starts_with('«')
                            || valor.starts_with("ABCDE12345")
                            || valor.starts_with("Developer ID Application: <"),
                        "{arquivo} fixa {variavel}: {linha}"
                    );
                }
            }
        }
    }
}
