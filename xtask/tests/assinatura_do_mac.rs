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

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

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
            .arg(format!(
                ". \"$RAIZ/empacotar/assinatura-do-mac.sh\"\n{trecho}"
            ))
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
        let (estado, texto) = self.rodar("ensaio", "assinar_app_do_mac SEELE.app - \"$DIREITOS\"");
        assert_eq!(
            estado, 0,
            "a assinatura de dentro para fora falhou:\n{texto}"
        );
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
    for binario in [
        app.clone(),
        app.join("Contents/MacOS/seele-app"),
        app.join("Contents/MacOS/seeled"),
    ] {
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
        assert!(
            do_app.contains(direito),
            "o app saiu sem {direito}:\n{do_app}"
        );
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
        detalhes(&app.join("Contents/MacOS/seeled"))
            .contains("Identifier=tech.datadev.seele.seeled"),
        "o seeled tem de levar o identificador sob o do app"
    );

    let (estado, texto) = brinquedo.rodar("ensaio", "conferir_assinatura_do_mac SEELE.app -");
    assert_eq!(
        estado, 0,
        "a conferência do ensaio recusou o que acabou de assinar:\n{texto}"
    );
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
    assert_ne!(
        estado, 0,
        "o ad-hoc satisfez o requisito Developer ID:\n{texto}"
    );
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
    assert_ne!(
        estado, 0,
        "o tar fingiu sair numa pasta que não existe:\n{texto}"
    );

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
    assert!(
        lista.contains("SEELE.app/Contents/_CodeSignature/CodeResources"),
        "{lista}"
    );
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
        .expect(
            "o hardened runtime tem de ligar só dentro do `if modo in (\"oficial\", \"ensaio\")`",
        );
    assert!(
        !macos[condicao..liga].contains("\nelif") && !macos[condicao..liga].contains("\nelse"),
        "o hardened runtime saiu do ramo do oficial e do ensaio"
    );
    // E o Tauri nunca recebe credencial da Apple nesses modos.
    for variavel in [
        "APPLE_CERTIFICATE",
        "APPLE_ID",
        "APPLE_PASSWORD",
        "APPLE_API_KEY",
    ] {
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
    for arquivo in [
        "empacotar/macos.sh",
        "empacotar/assinatura-do-mac.sh",
        "empacotar/publicar.sh",
    ] {
        let texto = ler(arquivo);
        for linha in texto.lines().filter(|l| !l.trim_start().starts_with('#')) {
            for variavel in [
                "SEELE_MAC_TIME=",
                "SEELE_MAC_PERFIL_NOTARIZACAO=",
                "APPLE_SIGNING_IDENTITY=",
            ] {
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

// ---------------------------------------------------------------------------
// Ajustes da verificação do Snake (06/12/2026)
// ---------------------------------------------------------------------------

fn escrever_executavel(caminho: &Path, texto: &str) {
    std::fs::create_dir_all(caminho.parent().expect("pasta")).expect("a pasta dos dublês");
    std::fs::write(caminho, texto).expect("o dublê");
    let _ = Command::new("/bin/chmod").arg("+x").arg(caminho).status();
}

/// Um `codesign` que finge a Developer ID do time ABCDE12345 por cima do
/// ad-hoc de verdade: satisfaz qualquer `-R`, põe `TeamIdentifier` no
/// `-dvvv`, tira o `Timestamp` (e o põe de volta com `FALSO_CARIMBO=sim`) e
/// devolve um requisito designado de Developer ID. O resto é o de verdade.
/// Serve para testar **só** a regra do carimbo, sem a identidade paga.
fn com_codesign_de_developer_id(brinquedo: &Brinquedo) {
    escrever_executavel(
        &brinquedo.base.join("dubles/codesign"),
        r#"#!/bin/sh
case " $* " in
    *" -R "*) exit 0 ;;
    *" -dvvv "*)
        /usr/bin/codesign "$@" 2>&1 | grep -v -e '^TeamIdentifier=' -e '^Timestamp=' >&2
        echo 'TeamIdentifier=ABCDE12345' >&2
        if [ "${FALSO_CARIMBO:-nao}" = sim ]; then echo 'Timestamp=6 Dec 2026 at 15:01:58' >&2; fi
        exit 0
        ;;
    *" -r- "*)
        echo '# designated => identifier "tech.datadev.seele" and anchor apple generic and certificate leaf[subject.OU] = ABCDE12345'
        exit 0
        ;;
esac
exec /usr/bin/codesign "$@"
"#,
    );
}

/// No `oficial`, o carimbo é exigido no app e em cada Mach-O, com ou sem a
/// antiga variável de ensaio no ambiente e com ou sem o argumento de dispensa.
#[test]
fn no_oficial_o_carimbo_e_exigido_sem_influencia_do_ambiente() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    com_codesign_de_developer_id(&brinquedo);
    let caminho = "PATH=\"$PWD/dubles:$PATH\"; export PATH; ";

    let (estado, texto) = brinquedo.rodar(
        "oficial",
        &format!("{caminho}FALSO_CARIMBO=sim; export FALSO_CARIMBO; SEELE_MAC_TIME=ABCDE12345 conferir_assinatura_do_mac SEELE.app -"),
    );
    assert_eq!(
        estado, 0,
        "com o carimbo, o dublê da Developer ID tem de passar:\n{texto}"
    );

    for trecho in [
        "SEM_CARIMBO_DO_MAC=sim; export SEM_CARIMBO_DO_MAC; SEELE_MAC_TIME=ABCDE12345 conferir_assinatura_do_mac SEELE.app -",
        "conferir_assinatura_oficial_do_mac SEELE.app ABCDE12345 sem-carimbo",
    ] {
        let (estado, texto) = brinquedo.rodar("oficial", &format!("{caminho}{trecho}"));
        assert_ne!(estado, 0, "o oficial aceitou assinatura sem carimbo ({trecho}):\n{texto}");
        assert!(
            texto.contains("seele-app: sem carimbo de tempo seguro")
                && texto.contains("seeled: sem carimbo de tempo seguro"),
            "a recusa tem de nomear cada Mach-O sem carimbo:\n{texto}"
        );
    }

    // O ensaio com identidade real dispensa o carimbo, e só pelo argumento.
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        &format!("{caminho}SEELE_MAC_TIME=ABCDE12345 conferir_assinatura_do_mac SEELE.app 0123456789ABCDEF0123456789ABCDEF01234567"),
    );
    assert_eq!(
        estado, 0,
        "o ensaio com identidade não pede carimbo:\n{texto}"
    );
    assert!(texto.contains("carimbo não pedido no ensaio"), "{texto}");

    let ajudante = ler("empacotar/assinatura-do-mac.sh");
    assert!(
        !ajudante.contains("SEM_CARIMBO_DO_MAC"),
        "a dispensa do carimbo voltou a depender de variável de ambiente"
    );
}

/// O DMG do `oficial` tem o carimbo conferido por si, e não só o requisito.
#[test]
fn o_dmg_oficial_sem_carimbo_e_recusado() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    com_codesign_de_developer_id(&brinquedo);
    // Qualquer código assinado serve ao dublê; o nome é o do DMG.
    std::fs::copy(
        "/usr/bin/true",
        brinquedo.base.join("SEELE_2.0.7_aarch64.dmg"),
    )
    .expect("o DMG de brinquedo");
    let caminho = "PATH=\"$PWD/dubles:$PATH\"; export PATH; codesign -f -s - SEELE_2.0.7_aarch64.dmg 2>/dev/null; ";

    let (estado, texto) = brinquedo.rodar(
        "oficial",
        &format!("{caminho}conferir_codigo_oficial_do_mac SEELE_2.0.7_aarch64.dmg ABCDE12345 nao"),
    );
    assert_ne!(estado, 0, "o DMG sem carimbo passou:\n{texto}");
    assert!(
        texto.contains("SEELE_2.0.7_aarch64.dmg: sem carimbo de tempo seguro"),
        "{texto}"
    );

    let (estado, texto) = brinquedo.rodar(
        "oficial",
        &format!("{caminho}FALSO_CARIMBO=sim conferir_codigo_oficial_do_mac SEELE_2.0.7_aarch64.dmg ABCDE12345 nao"),
    );
    assert_eq!(estado, 0, "o DMG com carimbo foi recusado:\n{texto}");
    assert!(
        texto.contains("carimbo seguro (6 Dec 2026 at 15:01:58)"),
        "{texto}"
    );

    // E a conferência final do oficial usa essa conferência no DMG.
    let ajudante = ler("empacotar/assinatura-do-mac.sh");
    let final_ = ajudante
        .find("conferir_entrega_final_do_mac() {")
        .expect("a conferência final");
    assert!(
        ajudante[final_..].contains("conferir_codigo_oficial_do_mac \"$cf_dmg\""),
        "a conferência final do oficial não exige o carimbo do DMG"
    );
}

/// Um `xcrun` de mentira para a notarização: o `submit` responde Accepted
/// com o id `id-do-envio`; o `log` obedece a `FALSO_REGISTRO` (`falha`, ou o
/// JSON que escreve no arquivo pedido, com `SHA_DO_ENVIO` trocado pela soma
/// do arquivo que o `submit` recebeu); o `stapler` só anota. Tudo vai para
/// `diario.txt`. Nada fala com a Apple.
fn com_xcrun_da_notarizacao(brinquedo: &Brinquedo) {
    escrever_executavel(
        &brinquedo.base.join("dubles/xcrun"),
        r#"#!/bin/sh
printf 'xcrun %s\n' "$*" >> "$PWD/diario.txt"
case "$1 $2" in
    "notarytool submit")
        shasum -a 256 "$3" | cut -d' ' -f1 > "$PWD/soma-do-envio"
        echo '{"id": "id-do-envio", "status": "Accepted"}'
        exit 0
        ;;
    "notarytool log")
        [ "${FALSO_REGISTRO:-falha}" = falha ] && { echo 'Error: HTTP status code: 500' >&2; exit 1; }
        for ultimo in "$@"; do :; done
        printf '%s\n' "$FALSO_REGISTRO" | sed "s/SHA_DO_ENVIO/$(cat "$PWD/soma-do-envio")/" > "$ultimo"
        exit 0
        ;;
    "stapler "*) exit 0 ;;
esac
exit 1
"#,
    );
}

#[test]
fn a_notarizacao_confere_o_registro_de_cada_envio_antes_do_grampo() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    com_xcrun_da_notarizacao(&brinquedo);
    let rodar = |registro: &str| {
        let _ = std::fs::remove_file(brinquedo.base.join("diario.txt"));
        let (estado, texto) = brinquedo.rodar(
            "oficial",
            &format!(
                "PATH=\"$PWD/dubles:$PATH\"; export PATH; FALSO_REGISTRO='{registro}'; export FALSO_REGISTRO; \
                 SEELE_MAC_PERFIL_NOTARIZACAO=perfil-de-mentira notarizar_do_mac SEELE.app registros"
            ),
        );
        let diario = std::fs::read_to_string(brinquedo.base.join("diario.txt")).unwrap_or_default();
        (estado, texto, diario)
    };

    // O registro não baixa: aceito pela resposta, mas nada é grampeado.
    let (estado, texto, diario) = rodar("falha");
    assert_ne!(estado, 0, "sem o registro, a notarização seguiu:\n{texto}");
    assert!(texto.contains("o registro do envio não baixou"), "{texto}");
    assert!(
        !diario.contains("stapler"),
        "grampeou sem o registro:\n{diario}"
    );

    // O registro é de outro envio, ou não diz Accepted, ou tem erro.
    for (registro, motivo) in [
        (
            r#"{"jobId": "outro", "status": "Accepted", "issues": null}"#,
            "é de outro envio",
        ),
        (
            r#"{"jobId": "id-do-envio", "status": "Invalid", "issues": null}"#,
            "não Accepted",
        ),
        (
            r#"{"jobId": "id-do-envio", "status": "Accepted", "issues": [{"severity": "error", "message": "The binary is not signed.", "path": "x"}]}"#,
            "The binary is not signed.",
        ),
        (
            r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "00", "issues": null}"#,
            "é de outro arquivo",
        ),
    ] {
        let (estado, texto, diario) = rodar(registro);
        assert_ne!(
            estado, 0,
            "um registro que não confere passou ({motivo}):\n{texto}"
        );
        assert!(
            texto.contains(motivo),
            "a recusa não disse «{motivo}»:\n{texto}"
        );
        assert!(
            !diario.contains("stapler"),
            "grampeou com o registro errado:\n{diario}"
        );
    }

    // O registro certo: segue para o grampo e a validação.
    let (estado, texto, diario) = rodar(
        r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": [{"severity": "warning", "message": "aviso", "path": "x"}]}"#,
    );
    assert_eq!(estado, 0, "o registro certo foi recusado:\n{texto}");
    assert!(
        texto.contains("registro conferido: 1 aviso(s), sha256 confere"),
        "{texto}"
    );
    assert!(
        diario.contains("stapler staple") && diario.contains("stapler validate"),
        "não grampeou depois do registro conferido:\n{diario}"
    );
}

/// Revisão 2 do Snake: o registro sem soma (ou com soma vazia) e o problema
/// sem gravidade passavam, e o grampo era chamado. Para o app, o DMG e o
/// binário solto da CLI, os três têm de parar antes do grampo.
#[test]
fn o_registro_sem_soma_ou_com_problema_sem_gravidade_para_os_tres_envios() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    com_xcrun_da_notarizacao(&brinquedo);
    std::fs::copy(
        "/usr/bin/true",
        brinquedo.base.join("SEELE_2.0.7_aarch64.dmg"),
    )
    .expect("o DMG de brinquedo");
    std::fs::create_dir_all(brinquedo.base.join("cli")).expect("a pasta da CLI");
    std::fs::copy("/usr/bin/true", brinquedo.base.join("cli/seeled"))
        .expect("o seeled avulso de brinquedo");
    let rodar = |alvo: &str, registro: &str| {
        let _ = std::fs::remove_file(brinquedo.base.join("diario.txt"));
        let (estado, texto) = brinquedo.rodar(
            "oficial",
            &format!(
                "PATH=\"$PWD/dubles:$PATH\"; export PATH; FALSO_REGISTRO='{registro}'; export FALSO_REGISTRO; \
                 SEELE_MAC_PERFIL_NOTARIZACAO=perfil-de-mentira notarizar_do_mac {alvo} registros"
            ),
        );
        let diario = std::fs::read_to_string(brinquedo.base.join("diario.txt")).unwrap_or_default();
        (estado, texto, diario)
    };
    for alvo in ["SEELE.app", "SEELE_2.0.7_aarch64.dmg", "cli/seeled"] {
        for (registro, motivo) in [
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "issues": null}"#,
                "não traz o sha256",
            ),
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "", "issues": null}"#,
                "não traz o sha256",
            ),
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": null, "issues": []}"#,
                "não traz o sha256",
            ),
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": [{"message": "sem gravidade", "path": "x"}]}"#,
                "problema sem gravidade reconhecida",
            ),
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": [{"severity": "Warning", "message": "maiúscula", "path": "x"}]}"#,
                "problema sem gravidade reconhecida",
            ),
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": ["texto solto"]}"#,
                "problema ilegível",
            ),
            (
                r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": {"a": 1}}"#,
                "não é uma lista",
            ),
            (r#"["id-do-envio", "Accepted"]"#, "não é um objeto JSON"),
        ] {
            let (estado, texto, diario) = rodar(alvo, registro);
            assert_ne!(estado, 0, "{alvo}: o registro passou ({motivo}):\n{texto}");
            assert!(
                texto.contains(motivo),
                "{alvo}: a recusa não disse «{motivo}»:\n{texto}"
            );
            assert!(
                !diario.contains("stapler"),
                "{alvo}: grampeou com o registro ruim:\n{diario}"
            );
        }
        // O controle: com a soma certa, segue (e grampeia o que leva grampo).
        let (estado, texto, diario) = rodar(
            alvo,
            r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": null}"#,
        );
        assert_eq!(estado, 0, "{alvo}: o registro certo foi recusado:\n{texto}");
        assert_eq!(
            diario.contains("stapler staple"),
            alvo != "cli/seeled",
            "{alvo}: o grampo só vale para app e DMG:\n{diario}"
        );
    }
}

/// Revisão 3 do Snake: um `shasum` que imprime a soma certa e sai com erro
/// passava, porque o `cut` do pipe escondia o retorno, e o grampo era
/// chamado. A soma tem de ter dado certo, e não só deixado texto.
#[test]
fn uma_soma_que_falha_depois_de_imprimir_nao_vira_grampo() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    com_xcrun_da_notarizacao(&brinquedo);
    let registro = r#"{"jobId": "id-do-envio", "status": "Accepted", "sha256": "SHA_DO_ENVIO", "issues": null}"#;
    let rodar = |shasum: &str| {
        let _ = std::fs::remove_file(brinquedo.base.join("diario.txt"));
        escrever_executavel(&brinquedo.base.join("dubles/shasum"), shasum);
        let (estado, texto) = brinquedo.rodar(
            "oficial",
            &format!(
                "PATH=\"$PWD/dubles:$PATH\"; export PATH; FALSO_REGISTRO='{registro}'; export FALSO_REGISTRO; \
                 SEELE_MAC_PERFIL_NOTARIZACAO=perfil-de-mentira notarizar_do_mac SEELE.app registros"
            ),
        );
        let diario = std::fs::read_to_string(brinquedo.base.join("diario.txt")).unwrap_or_default();
        (estado, texto, diario)
    };
    // A reprodução: a soma de verdade na saída, e o retorno 7.
    let (estado, texto, diario) = rodar("#!/bin/sh\n/usr/bin/shasum \"$@\"\nexit 7\n");
    assert_ne!(estado, 0, "a soma que falhou passou:\n{texto}");
    assert!(
        texto.contains("o shasum falhou"),
        "a recusa não disse que a soma falhou:\n{texto}"
    );
    assert!(
        !diario.contains("stapler"),
        "grampeou com a soma que falhou:\n{diario}"
    );
    // Uma saída que não é SHA-256, com retorno 0.
    let (estado, texto, diario) = rodar("#!/bin/sh\necho 'abc  arquivo'\nexit 0\n");
    assert_ne!(estado, 0, "uma soma que não é SHA-256 passou:\n{texto}");
    assert!(texto.contains("não saiu como SHA-256"), "{texto}");
    assert!(!diario.contains("stapler"), "{diario}");
    // O controle: a soma de verdade, com retorno 0, segue para o grampo.
    let (estado, texto, diario) = rodar("#!/bin/sh\nexec /usr/bin/shasum \"$@\"\n");
    assert_eq!(estado, 0, "a soma certa foi recusada:\n{texto}");
    assert!(diario.contains("stapler staple"), "{diario}");
}

/// Varredura da revisão 3 do Snake: um `file` que falha não é «nenhum
/// Mach-O de dentro». Antes a lista saía vazia, e o `seeled` ficava sem a
/// assinatura de dentro para fora sem ninguém saber.
#[test]
fn um_file_que_falha_nao_pula_os_mach_o_de_dentro() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    escrever_executavel(
        &brinquedo.base.join("dubles/file"),
        "#!/bin/sh\necho 'file: erro de leitura' >&2\nexit 1\n",
    );
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        "PATH=\"$PWD/dubles:$PATH\"; export PATH; assinar_app_do_mac SEELE.app - \"$DIREITOS\"",
    );
    assert_ne!(
        estado, 0,
        "a assinatura seguiu sem saber o que há dentro:\n{texto}"
    );
    assert!(texto.contains("não leu"), "{texto}");
}

/// Revisão 2 do Snake: a dispensa do carimbo só vale com `ensaio` explícito.
/// Em `local` e num modo inválido, a chamada direta com `sem-carimbo` tem de
/// exigir o carimbo como o `oficial`.
#[test]
fn a_dispensa_do_carimbo_so_vale_no_ensaio_explicito() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    com_codesign_de_developer_id(&brinquedo);
    let trecho = "PATH=\"$PWD/dubles:$PATH\"; export PATH; conferir_assinatura_oficial_do_mac SEELE.app ABCDE12345 sem-carimbo";
    for modo in ["local", "ofical", "oficial"] {
        let (estado, texto) = brinquedo.rodar(modo, trecho);
        assert_ne!(
            estado, 0,
            "modo «{modo}» aceitou código sem carimbo com a dispensa:\n{texto}"
        );
        assert!(
            texto.contains("sem carimbo de tempo seguro"),
            "{modo}: {texto}"
        );
    }
    let (estado, texto) = brinquedo.rodar("ensaio", trecho);
    assert_eq!(estado, 0, "o ensaio explícito dispensa o carimbo:\n{texto}");
}

#[test]
fn o_macos_sh_confere_o_local_antes_de_perguntar_a_apple_e_nomeia_os_tres_envios() {
    let macos = ler("empacotar/macos.sh");
    let local = posicao(&macos, "exigir_assinatura_oficial_local_do_mac");
    let chave = posicao(
        &macos,
        "[ -z \"${TAURI_SIGNING_PRIVATE_KEY:-}\" ] || [ -z \"$(chave_publica_do_atualizador",
    );
    let minisign = posicao(&macos, "command -v minisign");
    let apple = posicao(&macos, "provar_credencial_de_notarizacao_do_mac");
    assert!(
        local < chave && chave < minisign && minisign < apple,
        "no macos.sh, a identidade, a chave e o minisign têm de vir antes da pergunta à Apple"
    );
    for envio in ["envio 1 de 3", "envio 2 de 3", "envio 3 de 3"] {
        assert!(
            macos.contains(envio),
            "o macos.sh não nomeia o {envio} à Apple"
        );
    }
    // O seeled avulso é conferido como oficial antes de ir à Apple.
    let cli = posicao(&macos, "conferir_codigo_oficial_do_mac \"$SEELED_AVULSO\"");
    let envio_cli = posicao(&macos, "notarizar_do_mac \"$SEELED_AVULSO\"");
    assert!(
        cli < envio_cli,
        "o seeled avulso vai à Apple sem ser conferido"
    );
    let docs = ler("docs/assinatura-e-atualizacao.md");
    assert!(
        docs.contains("três envios") && docs.contains("seeled") && docs.contains("notarytool log"),
        "o docs não documenta os três envios e a conferência do registro"
    );
}

/// Da mesma classe, achado fora dos nove pontos: um Mach-O que o `codesign`
/// não lê passava por «direitos: nenhum», porque o erro virava texto vazio.
#[test]
fn um_binario_que_o_codesign_nao_le_nao_passa_por_sem_direitos() {
    let Some(brinquedo) = Brinquedo::novo() else {
        return;
    };
    brinquedo.assinar();
    let (estado, texto) = brinquedo.rodar(
        "ensaio",
        "cp /usr/bin/true SEELE.app/Contents/MacOS/extra && \
         codesign --remove-signature SEELE.app/Contents/MacOS/extra && \
         conferir_direitos_do_mac SEELE.app",
    );
    assert_ne!(
        estado, 0,
        "um binário sem assinatura passou como «sem direitos»:\n{texto}"
    );
    assert!(
        texto.contains("não consegui ler os direitos de Contents/MacOS/extra"),
        "{texto}"
    );
}
