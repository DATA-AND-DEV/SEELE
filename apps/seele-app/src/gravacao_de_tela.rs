//! As saídas de quem teve a gravação de tela negada pelo macOS.
//!
//! # O defeito que isto conserta
//!
//! Relato do dono em 13/11/2026, com a 1.0.0: «mesmo que eu permita o
//! compartilhamento de tela nos Ajustes, ele não funciona, não habilita nunca,
//! fica num loop infinito». A caixa de compartilhar mandava «marcar o SEELE
//! nos Ajustes», e ele já estava marcado: a permissão era a de uma versão
//! anterior, e para o binário novo ela não valia. A tela não tinha o que
//! oferecer além do mesmo pedido.
//!
//! # Por que a permissão fica presa à versão anterior
//!
//! O macOS guarda a permissão de gravar a tela junto do **requisito de
//! assinatura** do app que a recebeu. Os pacotes deste produto saem com
//! assinatura ad-hoc (`tauri.conf.json`, `"signingIdentity": "-"`), e nela o
//! requisito é o hash do próprio código: medido em 13/11/2026 com
//! `codesign -dr -`, a 0.17.0, a 0.18.1 e a 1.0.0 têm o mesmo identificador
//! (`tech.datadev.seele`) e três requisitos diferentes, um `cdhash` cada.
//! Depois de uma atualização, a entrada antiga continua nos Ajustes, ligada, e
//! não serve ao binário novo. (O que o `tccd` decide por dentro não foi medido:
//! o banco dele e o registro dele não se leem sem privilégio.)
//!
//! # O que este arquivo oferece, e só por aperto de botão
//!
//! 1. abrir a página certa dos Ajustes ([`abrir_os_ajustes`]);
//! 2. apagar a decisão guardada **deste app** ([`redefinir_a_permissao`]), que
//!    é o que o «−» daquela página faz: `tccutil reset ScreenCapture <id>`.
//!    Sem privilégio, e sem tocar em nenhuma outra permissão nem em nenhum
//!    outro app.
//!
//! Nada daqui roda sozinho: um app que apaga uma permissão sem ninguém pedir é
//! o que ensina a desconfiar dele.

/// A página dos Ajustes do Sistema em que o macOS lista quem pode gravar a
/// tela. A âncora `Privacy_ScreenCapture` está na extensão de Privacidade e
/// Segurança do macOS 27 (lida em 13/11/2026), e é a mesma desde o macOS 13.
pub(crate) const PAGINA_DOS_AJUSTES: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// O nome que o TCC dá à gravação de tela (e do áudio do sistema).
const SERVICO_DO_TCC: &str = "ScreenCapture";

/// Por que uma destas saídas não aconteceu.
///
/// Enum e não frase: a fronteira erro→texto está em `ui/frases.js`, e o guarda
/// `every_refusal_the_bridge_writes_itself_has_a_sentence_in_the_page` cobra
/// uma frase por nome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum FalhaNaGravacaoDeTela {
    /// Este sistema não tem essa página nem essa permissão: só o macOS.
    SoNoMacos,
    /// O sistema não abriu a página dos Ajustes.
    AjustesNaoAbriram,
    /// O sistema não apagou a decisão guardada.
    PermissaoNaoRedefinida,
}

/// Um programa do sistema e os argumentos dele, prontos para rodar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Comando {
    /// O caminho inteiro: nada aqui depende do `PATH` de quem abriu o app.
    pub(crate) programa: &'static str,
    /// Os argumentos, um por posição. Nenhum passa por um shell.
    pub(crate) argumentos: Vec<String>,
}

/// O comando que abre a página dos Ajustes.
#[must_use]
pub(crate) fn comando_dos_ajustes() -> Comando {
    Comando {
        programa: "/usr/bin/open",
        argumentos: vec![PAGINA_DOS_AJUSTES.to_owned()],
    }
}

/// O comando que apaga a decisão guardada sobre **este** app gravar a tela.
///
/// # Errors
///
/// [`FalhaNaGravacaoDeTela::PermissaoNaoRedefinida`] quando o identificador
/// não tem a forma de um identificador de app. **É a guarda que importa
/// aqui:** `tccutil reset ScreenCapture` **sem** identificador apaga a
/// permissão de gravar a tela de **todos** os apps da máquina. Um
/// identificador vazio, ou um que o `tccutil` pudesse ler como outra coisa,
/// nunca chega a ele: sem identificador certo, não há comando.
pub(crate) fn comando_de_redefinir(identificador: &str) -> Result<Comando, FalhaNaGravacaoDeTela> {
    if !e_identificador_de_app(identificador) {
        return Err(FalhaNaGravacaoDeTela::PermissaoNaoRedefinida);
    }
    Ok(Comando {
        programa: "/usr/bin/tccutil",
        argumentos: vec![
            "reset".to_owned(),
            SERVICO_DO_TCC.to_owned(),
            identificador.to_owned(),
        ],
    })
}

/// Se o texto tem a forma de um identificador de app (`tech.datadev.seele`):
/// letras, algarismos, ponto e hífen, com um ponto no meio e nada nas pontas.
fn e_identificador_de_app(texto: &str) -> bool {
    let so_do_alfabeto = texto
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let partes_cheias = texto.split('.').all(|parte| !parte.is_empty());
    so_do_alfabeto
        && partes_cheias
        && texto.contains('.')
        && !texto.starts_with('-')
        && texto.len() <= 155
}

/// Roda o comando e diz se ele terminou bem. O que o sistema escreveu vai ao
/// registro: uma saída que não funcionou e não deixou rastro é um beco.
fn rodar(comando: &Comando) -> bool {
    let saida = std::process::Command::new(comando.programa)
        .args(&comando.argumentos)
        .stdin(std::process::Stdio::null())
        .output();
    match saida {
        Ok(saida) if saida.status.success() => true,
        Ok(saida) => {
            tracing::warn!(
                programa = comando.programa,
                codigo = ?saida.status.code(),
                dito = %String::from_utf8_lossy(&saida.stderr).trim(),
                "o sistema recusou uma saída da gravação de tela"
            );
            false
        }
        Err(erro) => {
            tracing::warn!(
                programa = comando.programa,
                %erro,
                "não consegui rodar uma saída da gravação de tela"
            );
            false
        }
    }
}

/// Abre a página dos Ajustes em que a gravação de tela é concedida.
///
/// # Errors
///
/// [`FalhaNaGravacaoDeTela::AjustesNaoAbriram`] quando o sistema não abriu, e
/// [`FalhaNaGravacaoDeTela::SoNoMacos`] fora do macOS. Com barulho, ao
/// contrário de `abrir_ajustes_do_microfone`: aqui o botão é a saída de quem
/// está preso, e uma saída que não abriu e não disse nada é o mesmo beco.
pub(crate) fn abrir_os_ajustes() -> Result<(), FalhaNaGravacaoDeTela> {
    if !cfg!(target_os = "macos") {
        return Err(FalhaNaGravacaoDeTela::SoNoMacos);
    }
    if rodar(&comando_dos_ajustes()) {
        Ok(())
    } else {
        Err(FalhaNaGravacaoDeTela::AjustesNaoAbriram)
    }
}

/// Apaga a decisão que o macOS guardou sobre este app gravar a tela.
///
/// Depois disto a entrada do app some da página dos Ajustes, e o próximo
/// pedido de uma execução nova faz o sistema perguntar de novo. O processo que
/// chamou continua com a resposta antiga: o macOS só a refaz quando o app
/// reabre.
///
/// # Errors
///
/// [`FalhaNaGravacaoDeTela::PermissaoNaoRedefinida`] quando o identificador
/// não serve ou o sistema não apagou, e [`FalhaNaGravacaoDeTela::SoNoMacos`]
/// fora do macOS.
pub(crate) fn redefinir_a_permissao(identificador: &str) -> Result<(), FalhaNaGravacaoDeTela> {
    if !cfg!(target_os = "macos") {
        return Err(FalhaNaGravacaoDeTela::SoNoMacos);
    }
    if !rodar(&comando_de_redefinir(identificador)?) {
        return Err(FalhaNaGravacaoDeTela::PermissaoNaoRedefinida);
    }
    tracing::info!(
        identificador,
        "a decisão guardada do macOS sobre gravar a tela foi apagada, a pedido"
    );
    Ok(())
}

// ------------------------------------------------------------- a abertura
//
// Relato do dono em 05/12/2026, com a 2.0.5: «depois que atualizo, o Mac não
// deixa compartilhar a tela; em Privacidade está permitido, mas não
// compartilha. Toda vez que reinstalar, ele tem que tirar a permissão velha».
// As saídas acima já existiam, e só apareciam depois de a pessoa abrir a caixa
// de compartilhar, pedir, e ver o pedido negado. A abertura passa a saber o que
// mudou: o app lembra com que requisito de assinatura abriu da última vez, e
// quando ele muda, e a permissão que valia não vale mais, a primeira tela
// oferece refazê-la.
//
// Com o mesmo conserto, o pacote do macOS passa a sair assinado com um
// certificado do dono, quando a máquina que empacota o tem
// (`empacotar/assinatura-do-mac.sh`), e o requisito passa a ser o
// identificador e o certificado, que atravessam as versões. A oferta existe
// para a travessia (a primeira versão assinada assim) e para quando um pacote
// sair ad-hoc de novo, que é quando o requisito volta a mudar a cada versão.

/// O arquivo, na pasta de configuração, em que o app lembra com que requisito
/// de assinatura abriu da última vez, e se o macOS já o deixou gravar a tela.
pub(crate) const ARQUIVO_DA_LEMBRANCA: &str = "gravacao-de-tela.json";

/// Que espécie de assinatura um requisito designado descreve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum EspecieDeAssinatura {
    /// `cdhash H"…"`: o requisito é o próprio código, e muda a cada versão.
    AdHoc,
    /// `identifier "…" and certificate leaf = H"…"`: o identificador e o
    /// certificado, que atravessam as versões.
    Certificado,
    /// Outra forma, que este app não sabe ler.
    Outra,
}

/// A espécie de assinatura que o requisito designado descreve.
#[must_use]
pub(crate) fn especie_do_requisito(requisito: &str) -> EspecieDeAssinatura {
    if requisito.starts_with("cdhash ") {
        EspecieDeAssinatura::AdHoc
    } else if requisito.contains("certificate ") {
        EspecieDeAssinatura::Certificado
    } else {
        EspecieDeAssinatura::Outra
    }
}

/// Por que a abertura oferece refazer a permissão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum MotivoDeRefazer {
    /// O requisito mudou desde a última abertura, e numa abertura anterior o
    /// macOS deixava gravar a tela.
    AssinaturaMudou,
    /// A primeira abertura de uma versão que lembra o requisito, num app que
    /// já era usado: as versões anteriores eram ad-hoc, um requisito cada, e a
    /// permissão delas não vale para esta.
    PrimeiraVersaoQueLembra,
}

/// O que a abertura oferece à página, quando oferece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) struct OfertaDeRefazer {
    /// Por que a oferta apareceu.
    pub(crate) motivo: MotivoDeRefazer,
    /// A espécie de assinatura desta versão: com `AdHoc` a página avisa que a
    /// próxima atualização vai pedir de novo.
    pub(crate) assinatura: EspecieDeAssinatura,
}

/// O que fica no disco entre uma abertura e outra.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Lembranca {
    /// O requisito designado da última abertura, como o `codesign` o escreve.
    pub(crate) requisito: String,
    /// Se em alguma abertura o macOS deixou este app gravar a tela.
    pub(crate) concedida_alguma_vez: bool,
}

/// A decisão da abertura, sem disco e sem sistema.
///
/// Devolve a oferta, quando há, e a lembrança a gravar, quando ela mudou.
/// Sem requisito (o app não está num `.app`, ou o `codesign` não respondeu)
/// não há oferta e nada se grava: uma lembrança vazia faria a próxima abertura
/// achar que a assinatura mudou.
///
/// **Concedida agora não oferece nada**, mude o que mudar: a permissão vale, e
/// refazê-la seria tirar o que funciona.
#[must_use]
pub(crate) fn decidir_na_abertura(
    anterior: Option<&Lembranca>,
    requisito: Option<&str>,
    concedida: bool,
    havia_uso: bool,
) -> (Option<OfertaDeRefazer>, Option<Lembranca>) {
    let Some(requisito) = requisito.filter(|r| !r.is_empty()) else {
        return (None, None);
    };
    let nova = Lembranca {
        requisito: requisito.to_owned(),
        concedida_alguma_vez: concedida || anterior.is_some_and(|a| a.concedida_alguma_vez),
    };
    let motivo = if concedida {
        None
    } else {
        match anterior {
            Some(a) if a.requisito != requisito && a.concedida_alguma_vez => {
                Some(MotivoDeRefazer::AssinaturaMudou)
            }
            Some(_) => None,
            None if havia_uso => Some(MotivoDeRefazer::PrimeiraVersaoQueLembra),
            None => None,
        }
    };
    let oferta = motivo.map(|motivo| OfertaDeRefazer {
        motivo,
        assinatura: especie_do_requisito(requisito),
    });
    let gravar = (anterior != Some(&nova)).then_some(nova);
    (oferta, gravar)
}

/// O requisito designado na saída do `codesign -d -r-`.
///
/// Com certificado ele vem como `designated => …`; no ad-hoc o `codesign` o
/// deduz e escreve com um `# ` na frente (`# designated => cdhash H"…"`).
#[must_use]
pub(crate) fn ler_requisito(saida: &str) -> Option<String> {
    saida.lines().find_map(|linha| {
        let linha = linha.trim().trim_start_matches('#').trim_start();
        linha
            .strip_prefix("designated => ")
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(str::to_owned)
    })
}

/// O `.app` em que este executável está, quando está num.
fn pacote_deste_app() -> Option<std::path::PathBuf> {
    let executavel = std::env::current_exe().ok()?;
    // …/SEELE.app/Contents/MacOS/seele-app
    let pacote = executavel.parent()?.parent()?.parent()?;
    (pacote.extension()? == "app").then(|| pacote.to_path_buf())
}

/// O requisito designado deste app, lido pelo `codesign` do sistema.
fn requisito_deste_app() -> Option<String> {
    let pacote = pacote_deste_app()?;
    let saida = std::process::Command::new("/usr/bin/codesign")
        .args(["-d", "-r-"])
        .arg(&pacote)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    let mut texto = String::from_utf8_lossy(&saida.stdout).into_owned();
    texto.push('\n');
    texto.push_str(&String::from_utf8_lossy(&saida.stderr));
    ler_requisito(&texto)
}

/// Lê a lembrança da última abertura. Ausente ou ilegível é o mesmo que
/// nenhuma: o pior caso é uma oferta a mais, que a pessoa dispensa.
fn ler_a_lembranca(pasta: &std::path::Path) -> Option<Lembranca> {
    let texto = std::fs::read_to_string(pasta.join(ARQUIVO_DA_LEMBRANCA)).ok()?;
    serde_json::from_str(&texto).ok()
}

/// Grava a lembrança inteira ou nada: num arquivo vizinho, e troca de nome.
fn gravar_a_lembranca(pasta: &std::path::Path, lembranca: &Lembranca) {
    let gravar = || -> std::io::Result<()> {
        std::fs::create_dir_all(pasta)?;
        let provisorio = pasta.join(format!("{ARQUIVO_DA_LEMBRANCA}.novo"));
        let texto = serde_json::to_string_pretty(lembranca).map_err(std::io::Error::other)?;
        std::fs::write(&provisorio, texto)?;
        std::fs::rename(&provisorio, pasta.join(ARQUIVO_DA_LEMBRANCA))
    };
    if let Err(erro) = gravar() {
        tracing::warn!(%erro, "não consegui guardar a assinatura desta abertura");
    }
}

/// A conferência inteira, com disco e sistema. Só no macOS.
fn conferir_na_abertura(pasta: &std::path::Path, havia_uso: bool) -> Option<OfertaDeRefazer> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let requisito = requisito_deste_app();
    let anterior = ler_a_lembranca(pasta);
    let concedida = matches!(
        seele_ffi::permissao_de_tela_sem_sessao(),
        seele_ffi::PermissaoDeTela::Concedida
    );
    let (oferta, gravar) = decidir_na_abertura(
        anterior.as_ref(),
        requisito.as_deref(),
        concedida,
        havia_uso,
    );
    if let Some(lembranca) = gravar {
        gravar_a_lembranca(pasta, &lembranca);
    }
    tracing::info!(
        assinatura = ?requisito.as_deref().map(especie_do_requisito),
        mudou = anterior.as_ref().map(|a| Some(&a.requisito) != requisito.as_ref()),
        concedida,
        ?oferta,
        "gravação de tela na abertura"
    );
    oferta
}

/// Se o app já era usado nesta máquina, anotado antes de a janela existir.
static HAVIA_USO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
/// A conferência desta execução: uma vez só, porque o macOS também só
/// responde uma vez por processo.
static OFERTA: std::sync::OnceLock<Option<OfertaDeRefazer>> = std::sync::OnceLock::new();
/// Se a oferta já foi entregue a uma página: uma janela só a mostra.
static ENTREGUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Anota se o app já era usado aqui. Chamado no `setup`, **antes** de a
/// janela existir, porque é ela que cria a identidade (ver
/// `o_padrao_do_microfone_e_assentado_antes_de_a_janela_existir`); quem
/// responde é a FFI, dona da identidade.
pub(crate) fn anotar_o_uso_anterior(pasta: &str) {
    let _ = HAVIA_USO.set(seele_ffi::ja_usava_esta_maquina(pasta));
}

/// A oferta da abertura, para a primeira página que perguntar; `None` para as
/// seguintes, fora do macOS, e quando não há o que oferecer.
pub(crate) fn oferta_da_abertura(pasta: &std::path::Path) -> Option<OfertaDeRefazer> {
    let oferta = *OFERTA
        .get_or_init(|| conferir_na_abertura(pasta, HAVIA_USO.get().copied().unwrap_or(false)));
    if ENTREGUE.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return None;
    }
    oferta
}

/// **Refazer a permissão**, as três coisas em ordem: apaga a decisão guardada
/// deste app ([`redefinir_a_permissao`]), pede de novo (o pedido é o que põe o
/// SEELE outra vez na lista dos Ajustes, desligado, para a pessoa ligar) e
/// abre a página dos Ajustes.
///
/// # Errors
///
/// A falha do passo que parou. Sem apagar, nada mais roda.
pub(crate) fn refazer_a_permissao(identificador: &str) -> Result<(), FalhaNaGravacaoDeTela> {
    redefinir_a_permissao(identificador)?;
    let resposta = seele_ffi::pedir_permissao_de_tela_sem_sessao();
    tracing::info!(
        ?resposta,
        "pedido de gravar a tela depois de refazer a permissão"
    );
    abrir_os_ajustes()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O identificador de verdade, lido do `tauri.conf.json` deste app.
    fn identificador_do_app() -> String {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        conf.get("identifier")
            .and_then(serde_json::Value::as_str)
            .expect("o identificador do app")
            .to_owned()
    }

    /// **O `tccutil reset ScreenCapture` sem identificador apaga a permissão
    /// de todos os apps.** O comando sai com as três posições, e a terceira é o
    /// identificador deste app, inteiro.
    #[test]
    fn redefinir_leva_o_servico_e_o_identificador_deste_app_e_mais_nada() {
        let id = identificador_do_app();
        let comando = comando_de_redefinir(&id).expect("o identificador do app serve");
        assert_eq!(comando.programa, "/usr/bin/tccutil");
        assert_eq!(comando.argumentos, ["reset", "ScreenCapture", id.as_str()]);
    }

    /// Sem identificador certo não há comando: nem vazio, nem com espaço, nem
    /// uma opção no lugar dele, nem um que termine ou comece em ponto.
    #[test]
    fn redefinir_sem_identificador_certo_nao_vira_comando() {
        for ruim in [
            "",
            " ",
            "seele",
            "-b",
            "--all",
            ".tech.datadev.seele",
            "tech.datadev.seele.",
            "tech..seele",
            "tech.datadev.seele outro.app",
            "tech.datadev.seele\n",
            "tech/datadev",
            "*",
        ] {
            assert_eq!(
                comando_de_redefinir(ruim),
                Err(FalhaNaGravacaoDeTela::PermissaoNaoRedefinida),
                "«{ruim}» virou comando: o tccutil sem identificador certo apaga a \
                 gravação de tela de todos os apps"
            );
        }
    }

    /// A página é a da gravação de tela, pelo esquema que o macOS abre, e vai
    /// num argumento só.
    #[test]
    fn os_ajustes_abrem_na_pagina_da_gravacao_de_tela() {
        let comando = comando_dos_ajustes();
        assert_eq!(comando.programa, "/usr/bin/open");
        assert_eq!(
            comando.argumentos,
            ["x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"]
        );
    }

    /// **Reabrir passa pela despedida.** `AppHandle::restart`, chamado da linha
    /// principal (onde um comando síncrono roda), reinicia sem o
    /// `RunEvent::Exit`: a sessão e as hospedagens cairiam sem se despedir, e
    /// quem ficou só notaria pelo prazo de ociosidade. O comando usa o
    /// `request_restart`, que passa por ele (lido no `tauri` 2.11.5, `app.rs`).
    #[test]
    fn reabrir_o_app_pede_a_saida_em_vez_de_reiniciar_por_cima() {
        let main = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
            .expect("o main.rs");
        let corpo = main
            .split("fn reabrir_o_app(")
            .nth(1)
            .and_then(|resto| resto.split("\n}\n").next())
            .expect("o comando `reabrir_o_app` saiu do main.rs");
        assert!(
            corpo.contains("app.request_restart();"),
            "`reabrir_o_app` não pede a saída pelo `request_restart`: {corpo}"
        );
        assert!(
            !corpo.contains(".restart()"),
            "`reabrir_o_app` chama o `restart`, que da linha principal sai sem o \
             `RunEvent::Exit` e sem despedir ninguém: {corpo}"
        );
    }

    /// As falhas atravessam com os nomes que `ui/frases.js` ramifica.
    #[test]
    fn as_falhas_atravessam_pelo_nome() {
        let nome = |falha: FalhaNaGravacaoDeTela| serde_json::to_string(&falha).expect("json");
        assert_eq!(nome(FalhaNaGravacaoDeTela::SoNoMacos), "\"SoNoMacos\"");
        assert_eq!(
            nome(FalhaNaGravacaoDeTela::AjustesNaoAbriram),
            "\"AjustesNaoAbriram\""
        );
        assert_eq!(
            nome(FalhaNaGravacaoDeTela::PermissaoNaoRedefinida),
            "\"PermissaoNaoRedefinida\""
        );
    }

    // ------------------------------------------------------- a abertura

    fn lembranca(requisito: &str, concedida_alguma_vez: bool) -> Lembranca {
        Lembranca {
            requisito: requisito.to_owned(),
            concedida_alguma_vez,
        }
    }

    const ADHOC_1: &str = "cdhash H\"3a91f202966965579e950c3de20bf720b2642a18\"";
    const ADHOC_2: &str = "cdhash H\"0b5e3d4c2a1f00112233445566778899aabbccdd\"";
    const CERT: &str = "identifier \"tech.datadev.seele\" and certificate leaf = \
                        H\"df2262342b499d1b09aa7293a172830e75adf5e1\"";

    /// O caso do relato: a versão anterior tinha a permissão, a nova tem outro
    /// requisito, e o macOS diz que não.
    #[test]
    fn a_assinatura_que_mudou_depois_de_concedida_oferece_refazer() {
        let (oferta, gravar) =
            decidir_na_abertura(Some(&lembranca(ADHOC_1, true)), Some(ADHOC_2), false, true);
        assert_eq!(
            oferta,
            Some(OfertaDeRefazer {
                motivo: MotivoDeRefazer::AssinaturaMudou,
                assinatura: EspecieDeAssinatura::AdHoc,
            })
        );
        assert_eq!(gravar, Some(lembranca(ADHOC_2, true)));
    }

    /// Concedida agora: nada a refazer, mude o que mudar.
    #[test]
    fn concedida_agora_nao_oferece_nada() {
        let (oferta, gravar) =
            decidir_na_abertura(Some(&lembranca(ADHOC_1, true)), Some(CERT), true, true);
        assert_eq!(oferta, None);
        assert_eq!(gravar, Some(lembranca(CERT, true)));
    }

    /// O mesmo requisito da última abertura: a permissão que não vale não é
    /// culpa da atualização, e a caixa de compartilhar tem as saídas dela.
    #[test]
    fn o_mesmo_requisito_nao_oferece_nem_grava() {
        let (oferta, gravar) =
            decidir_na_abertura(Some(&lembranca(CERT, true)), Some(CERT), false, true);
        assert_eq!(oferta, None);
        assert_eq!(gravar, None, "gravou a mesma lembrança a cada abertura");
    }

    /// Quem nunca teve a permissão não tem o que refazer.
    #[test]
    fn mudou_sem_nunca_ter_sido_concedida_nao_oferece() {
        let (oferta, gravar) =
            decidir_na_abertura(Some(&lembranca(ADHOC_1, false)), Some(ADHOC_2), false, true);
        assert_eq!(oferta, None);
        assert_eq!(gravar, Some(lembranca(ADHOC_2, false)));
    }

    /// A travessia: a primeira versão que lembra, num app que já era usado.
    #[test]
    fn a_primeira_versao_que_lembra_oferece_a_quem_ja_usava() {
        let (oferta, gravar) = decidir_na_abertura(None, Some(CERT), false, true);
        assert_eq!(
            oferta,
            Some(OfertaDeRefazer {
                motivo: MotivoDeRefazer::PrimeiraVersaoQueLembra,
                assinatura: EspecieDeAssinatura::Certificado,
            })
        );
        assert_eq!(gravar, Some(lembranca(CERT, false)));
    }

    /// Instalação nova: nada a refazer.
    #[test]
    fn a_instalacao_nova_nao_oferece() {
        let (oferta, gravar) = decidir_na_abertura(None, Some(CERT), false, false);
        assert_eq!(oferta, None);
        assert_eq!(gravar, Some(lembranca(CERT, false)));
    }

    /// Sem requisito não há decisão: nem oferta, nem lembrança vazia que faria
    /// a próxima abertura achar que mudou.
    #[test]
    fn sem_requisito_nao_decide_nada() {
        for requisito in [None, Some("")] {
            assert_eq!(
                decidir_na_abertura(Some(&lembranca(ADHOC_1, true)), requisito, false, true),
                (None, None)
            );
        }
    }

    /// As duas formas que o `codesign -d -r-` escreve, lidas da saída real
    /// (05/12/2026, o SEELE 2.0.5 instalado e um binário de teste).
    #[test]
    fn o_requisito_sai_das_duas_formas_do_codesign() {
        let adhoc = "Executable=/Applications/SEELE.app/Contents/MacOS/seele-app\n\
                     # designated => cdhash H\"3a91f202966965579e950c3de20bf720b2642a18\"\n";
        assert_eq!(ler_requisito(adhoc).as_deref(), Some(ADHOC_1));
        let cert = format!("Executable=/x\ndesignated => {CERT}\n");
        assert_eq!(ler_requisito(&cert).as_deref(), Some(CERT));
        assert_eq!(ler_requisito("code object is not signed at all\n"), None);
        assert_eq!(ler_requisito(""), None);
    }

    #[test]
    fn a_especie_sai_do_requisito() {
        assert_eq!(especie_do_requisito(ADHOC_1), EspecieDeAssinatura::AdHoc);
        assert_eq!(especie_do_requisito(CERT), EspecieDeAssinatura::Certificado);
        // A outra forma que o `codesign` escreve para um autoassinado (medida
        // em 05/12/2026 com o certificado que o script do dono cria).
        assert_eq!(
            especie_do_requisito(
                "identifier \"tech.datadev.seele\" and certificate root = \
                 H\"88b904726c2ec5baadcbbe6a64469756d28fe5ca\""
            ),
            EspecieDeAssinatura::Certificado
        );
        assert_eq!(
            especie_do_requisito("anchor apple"),
            EspecieDeAssinatura::Outra
        );
    }

    /// A lembrança vai e volta pelo disco, e um arquivo estragado conta como
    /// nenhum.
    #[test]
    fn a_lembranca_vai_e_volta_pelo_disco() {
        let pasta = tempfile::tempdir().expect("pasta");
        assert_eq!(ler_a_lembranca(pasta.path()), None);
        let l = lembranca(CERT, true);
        gravar_a_lembranca(pasta.path(), &l);
        assert_eq!(ler_a_lembranca(pasta.path()), Some(l));
        std::fs::write(pasta.path().join(ARQUIVO_DA_LEMBRANCA), "{").expect("escrever");
        assert_eq!(ler_a_lembranca(pasta.path()), None);
    }

    /// A oferta e as razões atravessam pelos nomes que a página ramifica.
    #[test]
    fn a_oferta_atravessa_pelos_nomes() {
        let oferta = OfertaDeRefazer {
            motivo: MotivoDeRefazer::PrimeiraVersaoQueLembra,
            assinatura: EspecieDeAssinatura::Certificado,
        };
        assert_eq!(
            serde_json::to_string(&oferta).expect("json"),
            "{\"motivo\":\"PrimeiraVersaoQueLembra\",\"assinatura\":\"Certificado\"}"
        );
    }

    /// **Refazer passa pela guarda do identificador**: apagar vem primeiro, e
    /// sem identificador certo nada roda (nem o pedido, nem os Ajustes).
    #[test]
    fn refazer_sem_identificador_certo_nao_roda_nada() {
        let esperado = if cfg!(target_os = "macos") {
            FalhaNaGravacaoDeTela::PermissaoNaoRedefinida
        } else {
            FalhaNaGravacaoDeTela::SoNoMacos
        };
        assert_eq!(refazer_a_permissao(""), Err(esperado));
        assert_eq!(refazer_a_permissao("--all"), Err(esperado));
    }
}
