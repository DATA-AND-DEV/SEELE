//! A `ui/` no navegador (F4 da 0.16, ADR 0057): a ponte web e o executor de
//! MODs dele.
//!
//! **A ponte** (`ui/ponte-web.js`) põe no lugar do `window.__TAURI__` o que o
//! navegador sabe fazer, e recusa com nome o resto. Estes guardas seguram as
//! listas dela contra o que a casca chama e contra o `main.rs`; o
//! comportamento se prova nas bancadas `bancada/ponte-web.cjs` (Node) e
//! `bancada/ponte-sem-gesto.cjs` (Chromium).
//!
//! **O executor** (`ui/mods-no-navegador.js` e `ui/executor-de-mod.html`) se
//! prova por comportamento na bancada `bancada/executor-no-navegador.cjs`, num
//! Chromium e com o motor de verdade. Estes guardas seguram o que a bancada de
//! um dia não vê mudar no dia seguinte: o texto das duas paredes. Um
//! `allow-same-origin` acrescentado, um `connect-src` na CSP do `iframe` ou um
//! script mudado sem o hash refeito são uma linha cada.

#![allow(clippy::expect_used, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use base64::Engine as _;
use sha2::{Digest as _, Sha256};

fn app_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Um arquivo de `apps/seele-app/`, **com os bytes do disco**. O hash da CSP é
/// sobre os bytes que o navegador recebe, e o `.gitattributes` os mantém em LF
/// em todo sistema; normalizar aqui esconderia um checkout que os trocasse.
fn ler(relativo: &str) -> String {
    std::fs::read_to_string(app_dir().join(relativo))
        .unwrap_or_else(|erro| panic!("{relativo}: {erro}"))
}

/// O texto sem os comentários de HTML, de bloco e de linha. A mesma regra do
/// `without_comments` de `tests/frontend.rs`: a prosa ao lado de uma parede a
/// cita, e um guarda que lesse a prosa passaria pelo comentário.
fn sem_comentarios(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(inicio) = resto.find("<!--") {
        saida.push_str(&resto[..inicio]);
        match resto[inicio..].find("-->") {
            Some(fim) => resto = &resto[inicio + fim + 3..],
            None => return saida,
        }
    }
    saida.push_str(resto);

    let mut sem_blocos = String::with_capacity(saida.len());
    let mut resto = saida.as_str();
    while let Some(inicio) = resto.find("/*") {
        sem_blocos.push_str(&resto[..inicio]);
        match resto[inicio..].find("*/") {
            Some(fim) => resto = &resto[inicio + fim + 2..],
            None => return sem_blocos,
        }
    }
    sem_blocos.push_str(resto);

    sem_blocos
        .lines()
        .map(|linha| match linha.find("//") {
            Some(em) if !linha[..em].contains(['"', '`', '\'']) => &linha[..em],
            _ => linha,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// O `iframe` dos executores: o script dele, inteiro, e a CSP, diretiva a
/// diretiva.
struct Iframe {
    script: String,
    csp: BTreeMap<String, BTreeSet<String>>,
}

fn iframe_dos_executores() -> Iframe {
    let html = ler("ui/executor-de-mod.html");
    assert_eq!(
        html.matches("<script").count(),
        1,
        "ui/executor-de-mod.html tem de ter um script só, o que o hash da CSP cobre"
    );
    let (antes, depois) = html
        .split_once("<script>")
        .expect("o script do `iframe` é `<script>`, sem `src` nem atributo");
    let script = depois
        .split_once("</script>")
        .expect("o script do `iframe` fecha")
        .0
        .to_owned();
    // A CSP de um `<meta>` só vale para o que vem depois dele.
    let conteudo = antes
        .split_once("<meta http-equiv=\"Content-Security-Policy\" content=\"")
        .expect("a CSP do `iframe` é um `<meta>` antes do script")
        .1
        .split_once('"')
        .expect("o `content` da CSP fecha")
        .0;
    let mut csp = BTreeMap::new();
    for diretiva in conteudo.split(';').map(str::trim).filter(|d| !d.is_empty()) {
        let mut partes = diretiva.split_whitespace();
        let nome = partes.next().expect("uma diretiva tem nome").to_owned();
        let fontes: BTreeSet<String> = partes.map(str::to_owned).collect();
        assert!(
            csp.insert(nome.clone(), fontes).is_none(),
            "a CSP do `iframe` repete `{nome}`, e o navegador fica com a primeira"
        );
    }
    Iframe { script, csp }
}

/// **O `iframe` só roda o próprio script**, e o hash na CSP é o dele.
///
/// O script é o anfitrião inteiro: o preâmbulo que tira do Worker o
/// armazenamento, o filtro do que o Worker diz e o teto da fila. Um script
/// mudado sem o hash refeito não roda, e todo MOD do celular para de subir.
/// Este guarda diz isso no `cargo test`, e não num telefone.
#[test]
fn o_hash_da_csp_do_iframe_e_o_do_script_dele() {
    let iframe = iframe_dos_executores();
    let hash = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(&iframe.script));
    let esperado = BTreeSet::from([format!("'sha256-{hash}'"), "'wasm-unsafe-eval'".to_owned()]);
    assert_eq!(
        iframe.csp.get("script-src"),
        Some(&esperado),
        "o `script-src` do `iframe` tem de ser o hash do script dele e o \
         `'wasm-unsafe-eval'` do motor, e nada mais. O hash de hoje é \
         'sha256-{hash}'"
    );
}

/// **A CSP do `iframe` não deixa conectar a nada.**
///
/// É a segunda parede: se um MOD um dia sair do motor, ele cai num Worker deste
/// `iframe`, e o Worker herda esta CSP. Com `default-src 'none'` e sem
/// `connect-src`, ele não tem `fetch`, `WebSocket` nem `importScripts` que
/// alcancem nada. As diretivas são exatamente três: uma quarta é uma porta, e
/// quem a abrir tem de passar por aqui.
#[test]
fn a_csp_do_iframe_nao_deixa_conectar_a_nada() {
    let iframe = iframe_dos_executores();
    let nomes: Vec<&str> = iframe.csp.keys().map(String::as_str).collect();
    assert_eq!(
        nomes,
        ["default-src", "script-src", "worker-src"],
        "a CSP do `iframe` dos executores ganhou ou perdeu uma diretiva; um \
         `connect-src` ali deixa um MOD fugido falar com a rede"
    );
    assert_eq!(
        iframe.csp["default-src"],
        BTreeSet::from(["'none'".to_owned()]),
        "o `default-src` do `iframe` é `'none'`: é ele que fecha a rede, as \
         imagens e os quadros que nenhuma outra diretiva nomeia"
    );
    assert_eq!(
        iframe.csp["worker-src"],
        BTreeSet::from(["blob:".to_owned()]),
        "os Workers do `iframe` vêm do `blob:` que ele mesmo monta, e de mais nada"
    );
}

/// **O `iframe` dos executores nunca tem a origem da página.**
///
/// É a origem opaca que tira do MOD fugido o armazenamento da página, onde mora
/// a `CryptoKey` da pessoa. Com `allow-same-origin`, o `iframe` volta a ter a
/// origem dela, e um Worker dele também: foi esse o defeito que tirou o Worker
/// de `blob:` do desktop. O guarda lê o código de toda a `ui/`, e não só o
/// executor: um segundo `iframe` em outro arquivo seria outra porta.
#[test]
fn o_iframe_dos_executores_nunca_tem_a_origem_da_pagina() {
    let executor = sem_comentarios(&ler("ui/mods-no-navegador.js"));
    assert!(
        executor.contains("iframe.sandbox = \"allow-scripts\";"),
        "o `iframe` dos executores deixou de ser criado com \
         `sandbox = \"allow-scripts\"`, e só isso"
    );
    let mut lidos = 0;
    for entrada in std::fs::read_dir(app_dir().join("ui"))
        .expect("ui/")
        .filter_map(Result::ok)
    {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if ![".js", ".html"].iter().any(|e| nome.ends_with(e)) {
            continue;
        }
        lidos += 1;
        let codigo = sem_comentarios(&ler(&format!("ui/{nome}")));
        assert!(
            !codigo.contains("allow-same-origin"),
            "ui/{nome} dá a um `iframe` a origem da página (`allow-same-origin`)"
        );
        let cria_iframe =
            codigo.contains("createElement(\"iframe\")") || codigo.contains("<iframe");
        assert!(
            !cria_iframe || nome == "mods-no-navegador.js",
            "ui/{nome} cria um `iframe`, e o único da `ui/` é o dos executores, \
             em mods-no-navegador.js"
        );
    }
    assert!(
        lidos >= 30,
        "o guarda leu {lidos} arquivos da `ui/`: a leitura quebrou"
    );
}

/// **Cada lugar tem o seu executor, e quem escolhe é o `mods-runtime.js`.**
///
/// No desktop, o QuickJS nativo, do outro lado da ponte do Tauri. No navegador,
/// o mesmo motor num Worker do `iframe` opaco. A `base.js` pede o executor sem
/// saber qual vem, e a escolha é a decisão que a ponte tomou na carga
/// (`PONTE_NO_LUGAR_DO_TAURI`): o lugar se decide num arquivo só. A escolha
/// funcionando se prova na bancada `ciclo-do-executor.cjs`; este guarda segura
/// que a `base.js` não volta a pedir um dos dois pelo nome.
#[test]
fn a_base_pede_o_executor_do_lugar_sem_saber_qual() {
    let base = sem_comentarios(&ler("ui/base.js"));
    assert!(
        base.contains("executorDoMod(mod.id, geracao, mod.hash)"),
        "`base.js` deixou de pedir o executor ao `executorDoMod`"
    );
    for nome in ["executorNativo(", "executorNoNavegador("] {
        assert!(
            !base.contains(nome),
            "`base.js` pede `{nome}` direto, e no outro lugar o MOD sobe no executor errado"
        );
    }
    let runtime = sem_comentarios(&ler("ui/mods-runtime.js"));
    let escolha = runtime
        .split_once("function executorDoMod(")
        .expect("`mods-runtime.js` declara o `executorDoMod`")
        .1
        .split_once("\n}\n")
        .expect("o `executorDoMod` fecha")
        .0;
    for exigido in [
        "PONTE_NO_LUGAR_DO_TAURI",
        "executorNativo(id, geracao, hash)",
        "executorNoNavegador(id, geracao, hash)",
    ] {
        assert!(
            escolha.contains(exigido),
            "o `executorDoMod` deixou de ter `{exigido}`: {escolha}"
        );
    }
}

// ------------------------------------------------------------------- a ponte

/// Cada `ui/*.js`, com o nome, para o guarda dizer onde.
fn scripts_por_arquivo() -> Vec<(String, String)> {
    let mut todos: Vec<(String, String)> = std::fs::read_dir(app_dir().join("ui"))
        .expect("ui/")
        .filter_map(Result::ok)
        .map(|entrada| entrada.file_name().to_string_lossy().into_owned())
        .filter(|nome| nome.ends_with(".js"))
        .map(|nome| {
            let texto = ler(&format!("ui/{nome}"));
            (nome, texto)
        })
        .collect();
    todos.sort();
    assert!(
        todos.len() >= 30,
        "a `ui/` tem {} scripts: a leitura quebrou",
        todos.len()
    );
    todos
}

/// Todo `invoke("nome")` da casca, sem os comentários: a regra do
/// `invoked_commands` de `tests/frontend.rs`.
fn comandos_que_a_casca_chama() -> BTreeSet<String> {
    let mut achados = BTreeSet::new();
    for (_, fonte) in scripts_por_arquivo() {
        let codigo = sem_comentarios(&fonte);
        // O adaptador pessoal usa um wrapper de argumentos estruturados. Só
        // esse alias comprovado de invoke participa da análise.
        if codigo.contains("chamarNativo(") {
            let compacto: String = codigo.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compacto.contains("constchamarNativo=(comando,args={})=>window.__TAURI__.core.invoke(comando,args);"), "chamarNativo deixou de ser o encaminhador direto conferido pelo guarda");
        }
        for chamada in ["invoke(\"", "chamarNativo(\""] {
            for pedaco in codigo.split(chamada).skip(1) {
                if let Some(nome) = pedaco.split('"').next() {
                    achados.insert(nome.to_owned());
                }
            }
        }
    }
    assert!(
        achados.len() >= 100,
        "a casca chama {} comandos: a leitura quebrou",
        achados.len()
    );
    achados
}

fn e_nome_de_comando(nome: &str) -> bool {
    !nome.is_empty() && nome.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

/// Os nomes que uma lista da ponte declara, na forma em que ela as declara:
/// - `const X = new Set([ "a", "b" ]);`: todo nome entre aspas;
/// - `const X = new Map([ ["a", …], ["b", …] ]);`: o primeiro de cada entrada.
fn lista_da_ponte(ponte: &str, lista: &str) -> BTreeSet<String> {
    let codigo = sem_comentarios(ponte);
    let depois = codigo
        .split_once(&format!("const {lista} = new "))
        .unwrap_or_else(|| panic!("a ponte não declara `{lista}`"))
        .1;
    let (tipo, corpo) = depois.split_at(3);
    let corpo = corpo
        .strip_prefix("([")
        .unwrap_or_else(|| panic!("`{lista}` não abre com `new {tipo}([`"))
        .split_once("]);")
        .unwrap_or_else(|| panic!("`{lista}` não fecha com `]);`"))
        .0;
    let nomes: BTreeSet<String> = match tipo {
        "Set" => corpo
            .split('"')
            .skip(1)
            .step_by(2)
            .filter(|nome| e_nome_de_comando(nome))
            .map(str::to_owned)
            .collect(),
        "Map" => primeiros_das_entradas(corpo),
        outro => {
            panic!("`{lista}` é um `{outro}`, e a ponte declara as listas como `Set` ou `Map`")
        }
    };
    for nome in &nomes {
        assert!(
            e_nome_de_comando(nome),
            "`{lista}` tem `{nome}`, que não é nome de comando"
        );
    }
    nomes
}

/// O primeiro texto de cada entrada `[…]` de um `new Map([ … ])`, contando a
/// fundura e pulando o que está dentro de aspas: uma entrada escrita em várias
/// linhas, ou um valor com `[` dentro, não confunde a leitura.
fn primeiros_das_entradas(corpo: &str) -> BTreeSet<String> {
    let mut nomes = BTreeSet::new();
    let mut fundura = 0usize;
    let mut abriu_entrada = false;
    let mut aspas: Option<char> = None;
    let mut texto = String::new();
    let mut escapado = false;
    for c in corpo.chars() {
        if let Some(fecha) = aspas {
            if escapado {
                escapado = false;
                texto.push(c);
            } else if c == '\\' {
                escapado = true;
            } else if c == fecha {
                aspas = None;
                if abriu_entrada {
                    nomes.insert(std::mem::take(&mut texto));
                    abriu_entrada = false;
                }
                texto.clear();
            } else {
                texto.push(c);
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => aspas = Some(c),
            '[' | '{' | '(' => {
                abriu_entrada = fundura == 0 && c == '[';
                fundura += 1;
            }
            ']' | '}' | ')' => fundura = fundura.saturating_sub(1),
            c if c.is_whitespace() => {}
            _ => abriu_entrada = false,
        }
    }
    nomes
}

/// As cinco listas da ponte. A sexta, `ATENDIDOS_APESAR_DA_HOSPEDAGEM`, saiu
/// com a tarefa 19 da F7: o `disconnect`, o único dela, deixou de derrubar a
/// hospedagem.
struct Listas {
    atendidos: BTreeSet<String>,
    so_na_larga: BTreeSet<String>,
    recusados: BTreeSet<String>,
    neutros: BTreeSet<String>,
    a_fazer: BTreeSet<String>,
}

fn listas_da_ponte() -> Listas {
    let ponte = ler("ui/ponte-web.js");
    Listas {
        atendidos: lista_da_ponte(&ponte, "COMANDOS_DA_PONTE"),
        so_na_larga: lista_da_ponte(&ponte, "SO_NA_CASCA_LARGA"),
        recusados: lista_da_ponte(&ponte, "RECUSAS_NOMEADAS"),
        neutros: lista_da_ponte(&ponte, "NEUTROS_DE_QUEM_NAO_HOSPEDA"),
        a_fazer: lista_da_ponte(&ponte, "AINDA_A_FAZER"),
    }
}

/// **Todo comando que a casca chama está na ponte, nas duas cascas.**
///
/// No navegador, um `invoke` que a ponte não conhece é um botão que não faz
/// nada e não diz por quê. Cada comando cai numa lista, e numa só:
/// - `COMANDOS_DA_PONTE`: atendido nas duas cascas;
/// - `SO_NA_CASCA_LARGA`: atendido no PC (D-web-3) e recusado com a frase no
///   celular;
/// - `RECUSAS_NOMEADAS`: recusado com a frase nas duas;
/// - `NEUTROS_DE_QUEM_NAO_HOSPEDA`: os que mexem na hospedagem e respondem o que
///   o desktop responde a quem não hospeda (o guarda abaixo).
///
/// Então no celular atende-se `COMANDOS_DA_PONTE` mais os neutros,
/// e recusa-se o resto; no PC, também os `SO_NA_CASCA_LARGA`. **E a lista não
/// guarda o que a casca não chama mais**: um nome velho é uma porta que
/// ninguém confere.
#[test]
fn todo_comando_que_a_casca_chama_esta_na_ponte_nas_duas_cascas() {
    let chamados = comandos_que_a_casca_chama();
    let l = listas_da_ponte();
    let nomeadas = [
        ("COMANDOS_DA_PONTE", &l.atendidos),
        ("SO_NA_CASCA_LARGA", &l.so_na_larga),
        ("RECUSAS_NOMEADAS", &l.recusados),
        ("NEUTROS_DE_QUEM_NAO_HOSPEDA", &l.neutros),
    ];
    for (i, (nome_a, a)) in nomeadas.iter().enumerate() {
        for (nome_b, b) in nomeadas.iter().skip(i + 1) {
            let nas_duas: Vec<_> = a.intersection(b).collect();
            assert!(
                nas_duas.is_empty(),
                "{nas_duas:?} estão em `{nome_a}` e em `{nome_b}`: cada comando cai numa lista só"
            );
        }
    }
    let todos: BTreeSet<String> = nomeadas
        .iter()
        .flat_map(|(_, lista)| lista.iter().cloned())
        .collect();
    let sem_dono: Vec<_> = chamados.difference(&todos).collect();
    assert!(
        sem_dono.is_empty(),
        "a casca chama no navegador o que a ponte não atende nem recusa, em nenhuma das duas \
         cascas: {sem_dono:?}"
    );
    let velhos: Vec<_> = todos.difference(&chamados).collect();
    assert!(
        velhos.is_empty(),
        "a ponte lista o que a casca não chama mais: {velhos:?}. Tire-os da lista"
    );
    let a_fazer_fora: Vec<_> = l
        .a_fazer
        .iter()
        .filter(|nome| !l.atendidos.contains(*nome) && !l.so_na_larga.contains(*nome))
        .collect();
    assert!(
        a_fazer_fora.is_empty(),
        "`AINDA_A_FAZER` só guarda o que a ponte atende e ainda não tem corpo: {a_fazer_fora:?}"
    );
}

/// Os nomes dos corpos em `ATENDIMENTOS_DA_PONTE`: cada chave do objeto está
/// no começo de uma linha com dois espaços, como `nome: …` ou `nome(…`.
fn corpos_da_ponte(ponte: &str) -> BTreeSet<String> {
    let codigo = sem_comentarios(ponte);
    let objeto = codigo
        .split_once("const ATENDIMENTOS_DA_PONTE = Object.freeze({\n")
        .expect("a ponte não declara `ATENDIMENTOS_DA_PONTE`")
        .1
        .split_once("\n});")
        .expect("`ATENDIMENTOS_DA_PONTE` não fecha com `});`")
        .0;
    let corpos: BTreeSet<String> = objeto
        .lines()
        .filter_map(|linha| linha.strip_prefix("  "))
        .filter_map(|resto| {
            let nome: String = resto
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
                .collect();
            let depois = &resto[nome.len()..];
            (!nome.is_empty() && (depois.starts_with(": ") || depois.starts_with('(')))
                .then_some(nome)
        })
        .collect();
    assert!(
        corpos.len() >= 100,
        "a ponte tem {} corpos: a leitura quebrou",
        corpos.len()
    );
    corpos
}

/// **Todo nome atendido tem corpo, e todo corpo é de um nome atendido.**
///
/// A bancada `ponte-web.cjs` confere o mesmo («as listas e os corpos»), mas só
/// roda no `check-runtime`. O seletor de tela trocou `previas_de_tela` por
/// `previa_de_tela` e `cancelar_previas_de_tela` na lista e não no corpo, e o
/// guarda acima, que só confere as listas contra a casca, não viu: o PC
/// respondia `ComandoDesconhecido` a um comando que a lista diz atender.
#[test]
fn todo_nome_atendido_tem_corpo_e_todo_corpo_esta_numa_lista() {
    let ponte = ler("ui/ponte-web.js");
    let l = listas_da_ponte();
    let corpos = corpos_da_ponte(&ponte);
    let atendidos: BTreeSet<String> = l
        .atendidos
        .iter()
        .chain(&l.so_na_larga)
        .chain(&lista_da_ponte(&ponte, "COMANDOS_DA_PAGINA"))
        .cloned()
        .collect();
    let sem_corpo: Vec<_> = atendidos
        .iter()
        .filter(|nome| !corpos.contains(*nome) && !l.a_fazer.contains(*nome))
        .collect();
    assert!(
        sem_corpo.is_empty(),
        "atendidos sem corpo e fora de `AINDA_A_FAZER`: {sem_corpo:?}"
    );
    let corpo_e_a_fazer: Vec<_> = corpos.intersection(&l.a_fazer).collect();
    assert!(
        corpo_e_a_fazer.is_empty(),
        "têm corpo e ainda estão em `AINDA_A_FAZER`: {corpo_e_a_fazer:?}"
    );
    let corpo_sem_lista: Vec<_> = corpos.difference(&atendidos).collect();
    assert!(
        corpo_sem_lista.is_empty(),
        "corpos que nenhuma lista atende, e que ninguém chama: {corpo_sem_lista:?}"
    );
}

/// O corpo da função de um comando no `main.rs`, sem os comentários.
fn corpo_do_comando(main: &str, comando: &str) -> Option<String> {
    let inicio = [
        format!("\nfn {comando}("),
        format!("\nasync fn {comando}("),
        format!("\nconst fn {comando}("),
        // Com genéricos: desde o lote E54 da F5 o `connect` é
        // `async fn connect<R: tauri::Runtime>(`, e sem estas duas ele sumia
        // deste guarda.
        format!("\nfn {comando}<"),
        format!("\nasync fn {comando}<"),
    ]
    .iter()
    .find_map(|assinatura| main.find(assinatura.as_str()))?;
    let resto = &main[inicio..];
    let abre = resto.find('{')?;
    let mut fundura = 0usize;
    for (onde, c) in resto[abre..].char_indices() {
        match c {
            '{' => fundura += 1,
            '}' => {
                fundura -= 1;
                if fundura == 0 {
                    return Some(sem_comentarios(&resto[abre..=abre + onde]));
                }
            }
            _ => {}
        }
    }
    None
}

/// Se o corpo lê o campo `.nome`, em qualquer grafia: no fim da linha (o
/// `rustfmt` quebra a cadeia em um elo por linha), antes de `.lock()` ou de um
/// `)`. Com fronteira de palavra: `.salas` e `.sala_x` não contam.
fn le_o_campo(corpo: &str, nome: &str) -> bool {
    let agulha = format!(".{nome}");
    corpo.match_indices(&agulha).any(|(onde, _)| {
        corpo[onde + agulha.len()..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

/// **O critério da hospedagem, comando a comando** (`F4/ponte-no-pc.md`, o
/// último item; pedido pela orquestradora em 09/10).
///
/// O navegador não hospeda. Todo comando que a casca chama e cujo corpo, no
/// `main.rs`, mexe na hospedagem local (`hospedagem`, `persistence_hospedada`,
/// `portaria::`, `persistence_do_mod`, `servidor_do_mod`, `sala::`, e a leitura
/// dos campos `.sala` e `.toques`) está numa de duas listas, e nunca solto
/// entre os atendidos:
/// 1. `RECUSAS_NOMEADAS`;
/// 2. `NEUTROS_DE_QUEM_NAO_HOSPEDA`, com a resposta (a bancada `ponte-web.cjs`
///    confere cada uma).
///
/// Havia uma terceira, `ATENDIDOS_APESAR_DA_HOSPEDAGEM`, com o motivo (o
/// `disconnect`). Desde a tarefa 19 da F7 o `disconnect` não toca nas
/// hospedagens, e a lista saiu inteira.
///
/// Um comando novo que mexa na hospedagem reprova até alguém decidir de que
/// lado ele fica. E o contrário também: um neutro que não mexe na hospedagem
/// está na lista errada.
#[test]
fn todo_comando_que_mexe_na_hospedagem_e_recusado_neutro_ou_atendido_com_motivo() {
    let main = ler("src/main.rs");
    let l = listas_da_ponte();
    let mut mexem = BTreeSet::new();
    for comando in comandos_que_a_casca_chama() {
        let Some(corpo) = corpo_do_comando(&main, &comando) else {
            continue;
        };
        // `hospedagens` desde a tarefa 18 da F7 (décima integração): o servidor
        // guardado e a sala pessoal moram em `Session::hospedagens`, e um comando
        // que só lia `.hospedagem` passou a ler `.hospedagens`.
        // `.sala` e `.toques` pela sala viva da F7: o `estado_da_sala` e o
        // `toques_agora` leem `Session::sala` e `Session::toques`, e são neutros
        // («não há sala neste lugar»). Pela leitura do campo com fronteira de
        // palavra (`le_o_campo`), e não pela grafia de uma linha: a marca
        // `".sala\n"` só pegava o campo no fim da linha, e um comando que o lesse
        // numa linha só (`session.sala.lock()`) escapava calado.
        let toca = le_o_campo(&corpo, "sala")
            || le_o_campo(&corpo, "toques")
            || [
                "hospedagem",
                "hospedagens",
                "persistence_hospedada",
                "portaria::",
                "persistence_do_mod",
                // O ajudante da F3 que acha o servidor de um MOD pelas hospedagens
                // (`38421122`, na 0.16/api-6), e a sala pessoal da F7, que mexe nas
                // hospedagens de dentro do `sala.rs` (`sala::subir`,
                // `sala::desligar`, na 0.16/sala-viva). Um comando que só chame um
                // deles mexe na hospedagem sem escrever a palavra no corpo.
                "servidor_do_mod",
                "sala::",
            ]
            .iter()
            .any(|marca| corpo.contains(marca));
        if toca {
            mexem.insert(comando);
        }
    }
    assert!(
        mexem.len() >= 10,
        "o guarda achou {} comandos que mexem na hospedagem ({mexem:?}); em 09/10 eram 13, e a \
         leitura do `main.rs` quebrou",
        mexem.len()
    );
    // **Os que leem a hospedagem só para acertar o que é local, e seguem a lista
    // deles** (décima integração). O `renomear_server` troca o nome pela
    // conexão, que é do navegador também (D-web-3), e só depois, se esta
    // máquina hospeda, acerta o nome no registro local de servidores: no
    // navegador não há registro, e essa parte não acontece. A decisão fica
    // escrita aqui, com o motivo, e o comando continua conferido: ele tem de
    // estar numa lista que o atende.
    let leem_e_seguem_a_lista: &[(&str, &str)] = &[
        (
            "renomear_server",
            "o nome vai pela conexão; o registro local só existe para quem hospeda",
        ),
        // Desde a sala viva da F7 (décima segunda integração): o `connect`
        // pergunta se o alvo é a sala desta máquina, para conferi-la pelo
        // código. No navegador não há sala, e a conexão é a da 2.6.
        (
            "connect",
            "só pergunta se o alvo é a sala desta máquina; no navegador não há sala",
        ),
    ];
    // A agenda e a chamada pessoal ganharam implementações locais reais no
    // navegador. O código nativo ainda toca sala::, mas cada equivalente web
    // precisa estar atendido e chamar a implementação específica abaixo.
    let pessoais: &[(&str, &str)] = &[
        ("meu_codigo", "meuCodigoPessoalWeb()"),
        ("amigos", "contatosPessoaisWeb(true)"),
        ("contatos_da_agenda", "contatosPessoaisWeb()"),
        ("dar_nome_na_agenda", "alterarContatoPessoalWeb("),
        ("adicionar_amigo", "alterarContatoPessoalWeb("),
        ("tirar_dos_amigos", "alterarContatoPessoalWeb("),
        ("bloquear", "alterarContatoPessoalWeb("),
        ("estado_da_sala", "structuredClone(estadoPessoalDaPonte)"),
        ("receber_ligacoes", "pessoalWebNaPonte().receber(receber)"),
        ("atender", "pessoalWebNaPonte().atender()"),
        ("recusar", "pessoalWebNaPonte().recusar()"),
        ("encerrar_a_ligacao", "pessoalWebNaPonte().encerrar()"),
    ];
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    for (comando, implementacao) in pessoais {
        assert!(
            mexem.contains(*comando),
            "{comando} não toca mais sala nativa: reveja este contrato"
        );
        assert!(
            l.atendidos.contains(*comando),
            "{comando} precisa ser atendido nas duas cascas"
        );
        let inicio = ponte
            .find(&format!("  {comando}:"))
            .expect("handler web declarado");
        let trecho = &ponte[inicio..];
        let fim = trecho
            .match_indices("\n  ")
            .find_map(|(em, _)| {
                trecho[em + 3..]
                    .chars()
                    .next()
                    .filter(|c| !c.is_whitespace())
                    .map(|_| em)
            })
            .unwrap_or(trecho.len());
        let handler = &trecho[..fim];
        assert!(
            handler.contains(implementacao),
            "{comando} perdeu seu equivalente local no navegador"
        );
    }
    for (comando, _motivo) in leem_e_seguem_a_lista {
        assert!(
            mexem.contains(*comando),
            "`{comando}` está entre os que leem a hospedagem, e o corpo dele não a lê mais: \
             tire-o da lista"
        );
        assert!(
            l.atendidos.contains(*comando) || l.so_na_larga.contains(*comando),
            "`{comando}` lê a hospedagem só para o que é local, e tem de ser atendido pela \
             ponte numa das listas dela"
        );
    }
    for comando in &mexem {
        assert!(
            leem_e_seguem_a_lista
                .iter()
                .any(|(nome, _)| nome == comando)
                || pessoais.iter().any(|(nome, _)| nome == comando)
                || l.recusados.contains(comando)
                || l.neutros.contains(comando),
            "`{comando}` mexe na hospedagem local (main.rs) e não está em `RECUSAS_NOMEADAS` \
             nem em `NEUTROS_DE_QUEM_NAO_HOSPEDA`: decida de que lado ele fica \
             (F4/ponte-no-pc.md)"
        );
    }
    for comando in &l.neutros {
        assert!(
            mexem.contains(comando),
            "`{comando}` está entre os da hospedagem na ponte, e o corpo dele no `main.rs` não \
             mexe nela: ele é um atendido comum"
        );
    }
}

/// Os números de um valor JSON como `f64`: `-60` da ponte e `-60.0` do Rust
/// são o mesmo número.
fn numeros_como_f64(valor: serde_json::Value) -> serde_json::Value {
    match valor {
        serde_json::Value::Number(n) => serde_json::json!(n.as_f64().expect("um número")),
        serde_json::Value::Array(itens) => {
            serde_json::Value::Array(itens.into_iter().map(numeros_como_f64).collect())
        }
        serde_json::Value::Object(campos) => serde_json::Value::Object(
            campos
                .into_iter()
                .map(|(chave, valor)| (chave, numeros_como_f64(valor)))
                .collect(),
        ),
        outro => outro,
    }
}

/// Uma constante `const NOME: T = <expressão>;` do `main.rs`, com a expressão
/// feita de inteiros multiplicados (`8 * 1024`).
fn inteiro_do_main(main: &str, nome: &str) -> u64 {
    let expressao = main
        .split_once(&format!("const {nome}: "))
        .unwrap_or_else(|| panic!("o `main.rs` não declara `{nome}`"))
        .1
        .split_once('=')
        .expect("a constante tem valor")
        .1
        .split_once(';')
        .expect("a constante fecha")
        .0;
    expressao
        .split('*')
        .map(|fator| {
            fator
                .trim()
                .replace('_', "")
                .parse::<u64>()
                .expect("um inteiro")
        })
        .product()
}

/// **O que a ponte responde sem perguntar a ninguém é o que o desktop
/// responde.** As constantes da casca (o teto da mensagem, os tetos dos
/// campos, as regras da prévia e do ícone, as APIs de MOD aceitas, os domínios
/// de GIF e os controles da voz sem ajuste guardado) moram no Rust. Na ponte elas são uma
/// cópia, e este guarda é o que impede a cópia de discordar: quando o Rust
/// muda, ele reprova e diz o valor novo.
#[test]
fn as_constantes_da_ponte_sao_as_do_desktop() {
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    let json = ponte
        .split_once("const CONSTANTES_DO_DESKTOP = Object.freeze(")
        .expect("a ponte declara `CONSTANTES_DO_DESKTOP`")
        .1
        .split_once(");")
        .expect("`CONSTANTES_DO_DESKTOP` fecha")
        .0;
    let da_ponte: serde_json::Value = serde_json::from_str(json)
        .unwrap_or_else(|erro| panic!("`CONSTANTES_DO_DESKTOP` tem de ser JSON estrito: {erro}"));
    let main = ler("src/main.rs");
    let dominios: Vec<String> = main
        .split_once("const DOMINIOS_DE_GIF: &[&str] = &[")
        .expect("o `main.rs` declara `DOMINIOS_DE_GIF`")
        .1
        .split_once("];")
        .expect("`DOMINIOS_DE_GIF` fecha")
        .0
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    let do_desktop = serde_json::json!({
        "limite_da_mensagem": seele_ffi::Connection::limite_da_mensagem(),
        // Os tetos dos campos que a janela escreve (pendência 58, item 55; lote
        // C55 da F5): a ponte os serve ao perfil do navegador, que grava o
        // apelido desta origem com a mesma conferência do desktop.
        "limites_dos_campos": seele_ffi::Connection::limites_dos_campos(),
        "regras_de_previa": seele_ffi::Connection::preview_rules(),
        "regras_do_icone_do_server": {
            "limite_bytes": inteiro_do_main(&main, "TETO_DO_ICONE"),
            "lado": inteiro_do_main(&main, "LADO_DO_ICONE"),
        },
        "apis_de_mod_aceitas": seele_ffi::mods::APIS_ACEITAS,
        "dominios_de_gif": dominios,
        // O `controles_da_voz` do desktop sem sessão e sem ajuste guardado
        // (main.rs): a supressão em 1 e a abertura padrão dela.
        "controles_da_voz": seele_ffi::ControlesDaVoz {
            supressao: 1.0,
            abertura_dbfs: seele_ffi::ABERTURA_COM_SUPRESSAO_DBFS,
            abertura_escolhida: false,
            abertura_minima_dbfs: seele_ffi::ABERTURA_MINIMA_DBFS,
            abertura_maxima_dbfs: seele_ffi::ABERTURA_MAXIMA_DBFS,
        },
    });
    assert_eq!(
        numeros_como_f64(da_ponte),
        numeros_como_f64(do_desktop.clone()),
        "as `CONSTANTES_DO_DESKTOP` da ponte discordam do Rust. Os valores de hoje são:\n{}",
        serde_json::to_string_pretty(&do_desktop).expect("JSON")
    );
}

/// **A ponte é o primeiro script do `<head>`, e síncrono.**
///
/// A F8 escolhe a casca pela marca `data-casca` na raiz, antes da primeira
/// pintura (§9.2 do spec dela): o `invoke("plataforma")` é assíncrono, e a CSP
/// do pacote não deixa script inline. Então a marca sai da ponte, e a ponte
/// roda antes de tudo. E ela lê a escolha **uma vez**: girar ou redimensionar
/// não troca a casca no meio da sessão, então ela não ouve nada que mude.
#[test]
fn a_ponte_e_o_primeiro_script_do_head_e_le_a_casca_uma_vez() {
    let pagina = sem_comentarios(&ler("ui/index.html"));
    let cabeca = pagina
        .split_once("</head>")
        .expect("o `index.html` tem `</head>`")
        .0;
    let primeiro = pagina
        .split("<script")
        .nth(1)
        .and_then(|resto| resto.split_once('>'))
        .expect("a página tem script")
        .0;
    assert_eq!(
        primeiro.trim(),
        "src=\"ponte-web.js\"",
        "o primeiro script da página tem de ser a ponte, sem `async`, `defer` nem `type`: a \
         marca da casca tem de existir antes da primeira pintura"
    );
    assert!(
        cabeca.contains("<script src=\"ponte-web.js\"></script>"),
        "a ponte tem de carregar dentro do `<head>`"
    );
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    for exigido in [
        "localStorage.getItem(\"seele.casca\")",
        "matchMedia(\"(pointer: coarse)\").matches",
        "innerWidth < 900",
        "document.documentElement.dataset.casca = ",
        "\"web\"",
    ] {
        assert!(ponte.contains(exigido), "a ponte deixou de ter `{exigido}`");
    }
    for proibido in [
        "\"resize\"",
        "\"orientationchange\"",
        ".onchange",
        "addListener(",
    ] {
        assert!(
            !ponte.contains(proibido),
            "a ponte ouve `{proibido}`: a casca é lida uma vez, na carga, e não troca no meio da \
             sessão"
        );
    }
}

/// **O lugar se decide num arquivo só.** O Tauri sempre injeta o
/// `__TAURI_INTERNALS__`, e só a ponte o lê; quem mais precisa saber onde
/// está (o `executorDoMod`) lê a decisão dela, o `PONTE_NO_LUGAR_DO_TAURI`.
/// Dois critérios discordariam no primeiro duble de bancada.
#[test]
fn so_a_ponte_le_o_tauri_para_saber_o_lugar() {
    for (nome, fonte) in scripts_por_arquivo() {
        if nome == "ponte-web.js" {
            continue;
        }
        let codigo = sem_comentarios(&fonte);
        assert!(
            !codigo.contains("__TAURI_INTERNALS__"),
            "ui/{nome} decide o lugar pelo `__TAURI_INTERNALS__`; leia o `PONTE_NO_LUGAR_DO_TAURI`"
        );
    }
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    assert!(
        ponte.contains("const PONTE_NO_LUGAR_DO_TAURI ="),
        "a ponte não declara `PONTE_NO_LUGAR_DO_TAURI`"
    );
}

/// **Nenhum HTML cru na casca.** No navegador, um XSS alcança a chave da
/// pessoa, que mora no armazenamento da origem. A casca monta por
/// `createElement` e `textContent`, e este guarda vale para toda a `ui/`, e não
/// só para a região de MOD.
#[test]
fn nenhum_html_cru_na_casca() {
    let proibidos = [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "createContextualFragment",
        "document.write",
    ];
    for (nome, fonte) in scripts_por_arquivo() {
        for (n, linha) in sem_comentarios(&fonte).lines().enumerate() {
            for proibido in proibidos {
                assert!(
                    !linha.contains(proibido),
                    "ui/{nome}:{} escreve HTML cru (`{proibido}`); no navegador um XSS alcança a \
                     chave da pessoa",
                    n + 1
                );
            }
        }
    }
}

/// Os pares `"a" => "b"` de um trecho de `match` do Rust, com as várias
/// chaves de um braço (`Some("jpg" | "jpeg")`) e o `_ =>` como chave vazia.
fn bracos_do_match(corpo: &str) -> BTreeMap<String, String> {
    let mut pares = BTreeMap::new();
    for linha in corpo.lines() {
        let Some((esquerda, direita)) = linha.split_once("=>") else {
            continue;
        };
        let Some(valor) = direita.split('"').nth(1) else {
            continue;
        };
        let chaves: Vec<&str> = esquerda.split('"').skip(1).step_by(2).collect();
        if chaves.is_empty() && esquerda.trim() == "_" {
            pares.insert(String::new(), valor.to_owned());
        }
        for chave in chaves {
            pares.insert(chave.to_owned(), valor.to_owned());
        }
    }
    pares
}

/// **O arquivo por alça segue as regras do desktop** (`F4/ponte-no-pc.md`, «O
/// arquivo sem caminho»). O tipo de um arquivo escolhido sai da extensão pela
/// tabela do `tipo_alegado`, e não do `File.type`; uma imagem colada ganha a
/// extensão do `guardar_colado` e o mesmo teto. Na ponte isso é uma cópia, e
/// este guarda a prende ao `main.rs`.
#[test]
fn as_regras_do_arquivo_da_ponte_sao_as_do_desktop() {
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    let json = ponte
        .split_once("const REGRAS_DO_ARQUIVO = Object.freeze(")
        .expect("a ponte declara `REGRAS_DO_ARQUIVO`")
        .1
        .split_once(");")
        .expect("`REGRAS_DO_ARQUIVO` fecha")
        .0;
    let da_ponte: serde_json::Value = serde_json::from_str(json)
        .unwrap_or_else(|erro| panic!("`REGRAS_DO_ARQUIVO` tem de ser JSON estrito: {erro}"));
    let main = ler("src/main.rs");
    let tipos =
        bracos_do_match(&corpo_do_comando(&main, "tipo_alegado").expect("o `tipo_alegado`"));
    let colagem: BTreeMap<String, String> =
        bracos_do_match(&corpo_do_comando(&main, "guardar_colado").expect("o `guardar_colado`"))
            .into_iter()
            .filter(|(tipo, _)| tipo.starts_with("image/"))
            .collect();
    let mut por_extensao = tipos.clone();
    let desconhecido = por_extensao
        .remove("")
        .expect("o `tipo_alegado` tem `_ =>`");
    let do_desktop = serde_json::json!({
        "tipos_por_extensao": por_extensao,
        "tipo_desconhecido": desconhecido,
        "extensao_da_colagem": colagem,
        "maior_colagem_bytes": inteiro_do_main(&main, "MAIOR_COLAGEM_BYTES"),
    });
    assert!(
        por_extensao.len() >= 10 && colagem.len() >= 4,
        "a leitura do `main.rs` achou {} extensões e {} tipos de colagem: ela quebrou",
        por_extensao.len(),
        colagem.len()
    );
    assert_eq!(
        numeros_como_f64(da_ponte),
        numeros_como_f64(do_desktop.clone()),
        "as `REGRAS_DO_ARQUIVO` da ponte discordam do `main.rs`. As de hoje são:\n{}",
        serde_json::to_string_pretty(&do_desktop).expect("JSON")
    );
}

/// **A regra da voz sem sessão é a do desktop.** Sem redução de ruído, o
/// `controles_da_voz` do desktop abre o portão em
/// `ABERTURA_SEM_SUPRESSAO_DBFS`, e não na abertura de com supressão. A ponte a
/// aplica com uma cópia, e este guarda a prende ao `seele_ffi`.
#[test]
fn as_regras_da_voz_da_ponte_sao_as_do_desktop() {
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    let json = ponte
        .split_once("const REGRAS_DA_VOZ = Object.freeze(")
        .expect("a ponte declara `REGRAS_DA_VOZ`")
        .1
        .split_once(");")
        .expect("`REGRAS_DA_VOZ` fecha")
        .0;
    let da_ponte: serde_json::Value = serde_json::from_str(json)
        .unwrap_or_else(|erro| panic!("`REGRAS_DA_VOZ` tem de ser JSON estrito: {erro}"));
    let do_desktop = serde_json::json!({
        "abertura_sem_supressao_dbfs": seele_ffi::ABERTURA_SEM_SUPRESSAO_DBFS,
    });
    assert_eq!(
        numeros_como_f64(da_ponte),
        numeros_como_f64(do_desktop.clone()),
        "as `REGRAS_DA_VOZ` da ponte discordam do `seele_ffi`. As de hoje são:\n{}",
        serde_json::to_string_pretty(&do_desktop).expect("JSON")
    );
}

/// **A escada do ícone é a do desktop.** O navegador encolhe a imagem
/// escolhida pelo canvas, com a escada do `icone::encolher` (Tarefa 2.6 da
/// F4): os degraus e o teto do arquivo de origem são cópias, e este guarda as
/// prende a quem as tem. Desde a 0.19 a escada mora em
/// `seele_sessao::reducao` (`DEGRAUS_DO_ICONE`), que o `icone::encolher`
/// chama; o teto do arquivo de origem continua no `icone.rs`.
#[test]
fn a_escada_do_icone_da_ponte_e_a_do_desktop() {
    let ponte = sem_comentarios(&ler("ui/ponte-web.js"));
    let json = ponte
        .split_once("const REGRAS_DO_ICONE = Object.freeze(")
        .expect("a ponte declara `REGRAS_DO_ICONE`")
        .1
        .split_once(");")
        .expect("`REGRAS_DO_ICONE` fecha")
        .0;
    let da_ponte: serde_json::Value = serde_json::from_str(json)
        .unwrap_or_else(|erro| panic!("`REGRAS_DO_ICONE` tem de ser JSON estrito: {erro}"));

    let icone = sem_comentarios(&ler("src/icone.rs"));
    let numero_de = |nome: &str| -> u64 {
        let depois = icone
            .split_once(&format!("const {nome}: "))
            .unwrap_or_else(|| panic!("o `icone.rs` declara `{nome}`"))
            .1;
        depois
            .split_once('=')
            .and_then(|(_, resto)| resto.split_once(';'))
            .expect("a constante tem valor")
            .0
            .split('*')
            .map(|fator| {
                fator
                    .trim()
                    .replace('_', "")
                    .parse::<u64>()
                    .expect("um número")
            })
            .product()
    };
    // O lado do degrau cheio é o do protocolo: `LADO_DO_ICONE` é
    // `MAX_SERVER_ICON_SIDE`, e é dele que o número se lê.
    let controle = sem_comentarios(&ler("../../crates/seele-proto/src/control.rs"));
    let lado: u64 = controle
        .split_once("pub const MAX_SERVER_ICON_SIDE: u32 = ")
        .and_then(|(_, depois)| depois.split_once(';'))
        .expect("o `control.rs` declara `MAX_SERVER_ICON_SIDE`")
        .0
        .trim()
        .parse()
        .expect("um lado");
    let reducao = sem_comentarios(&ler("../../crates/seele-sessao/src/reducao.rs"));
    assert!(
        reducao.contains("const LADO_DO_ICONE: u32 = seele_proto::control::MAX_SERVER_ICON_SIDE;"),
        "o `reducao.rs` deixou de tirar o lado do ícone do protocolo"
    );
    assert!(
        icone.contains("seele_ffi::reducao::icone_do_perfil("),
        "o `icone::encolher` deixou de chamar a escada do `seele-sessao`"
    );
    let degraus: Vec<[u64; 2]> = reducao
        .split_once("const DEGRAUS_DO_ICONE")
        .and_then(|(_, depois)| depois.split_once("= ["))
        .and_then(|(_, depois)| depois.split_once("];"))
        .expect("o `reducao.rs` declara `DEGRAUS_DO_ICONE`")
        .0
        .split('(')
        .skip(1)
        .map(|par| {
            let (maior, bits) = par
                .split_once(')')
                .and_then(|(dentro, _)| dentro.split_once(','))
                .expect("um par (lado, bits)");
            let maior = match maior.trim() {
                "LADO_DO_ICONE" => lado,
                outro => outro.parse().expect("um lado"),
            };
            [maior, bits.trim().parse().expect("os bits")]
        })
        .collect();
    assert!(
        degraus.len() >= 4,
        "li só {degraus:?} da escada do `reducao.rs`"
    );
    let do_desktop = serde_json::json!({
        "degraus": degraus,
        "teto_da_origem": numero_de("TETO_DA_ORIGEM"),
    });
    assert_eq!(
        numeros_como_f64(da_ponte),
        numeros_como_f64(do_desktop.clone()),
        "a escada do ícone da ponte discorda do `reducao.rs` e do `icone.rs`. A de hoje é:\n{}",
        serde_json::to_string_pretty(&do_desktop).expect("JSON")
    );
}

// ------------------------------------------------- a origem do web app

/// A raiz do repositório: `apps/seele-app/` fica duas pastas abaixo dela.
fn raiz_do_repositorio() -> PathBuf {
    app_dir()
        .parent()
        .and_then(std::path::Path::parent)
        .expect("apps/seele-app/ fica dentro do repositório")
        .to_path_buf()
}

/// O lugar único da origem do web app.
const LUGAR_DA_ORIGEM: &str = "crates/seele-proto/src/uri.rs";

/// A origem do web app (a D-web-2), lida do lugar dela, e não copiada para
/// cá: copiá-la seria o defeito que este guarda procura.
fn origem_do_web_app() -> String {
    let uri = std::fs::read_to_string(raiz_do_repositorio().join(LUGAR_DA_ORIGEM))
        .unwrap_or_else(|erro| panic!("{LUGAR_DA_ORIGEM}: {erro}"));
    let marca = "pub const ORIGEM_DO_NAVEGADOR: &str = \"";
    let Some(inicio) = uri.find(marca).map(|n| n + marca.len()) else {
        panic!("não achei a `ORIGEM_DO_NAVEGADOR` em {LUGAR_DA_ORIGEM}; este guarda ficou cego");
    };
    let origem = uri[inicio..]
        .split('"')
        .next()
        .unwrap_or_default()
        .to_owned();
    assert!(
        !origem.is_empty(),
        "a `ORIGEM_DO_NAVEGADOR` voltou a ser vazia, e a D-web-2 decidiu uma (15/10/2026)"
    );
    origem
}

/// **A origem do web app é escrita num lugar só** (D-web-2, 15/10/2026).
///
/// As identidades do navegador moram nela (e a troca de domínio da 0.17 começa identidades novas). Uma cópia escrita
/// à mão — numa bancada, num script da página, numa configuração — é uma
/// segunda verdade que ninguém confere, e o pedido da orquestradora foi um
/// lugar só para cada coisa que precisa do nome. O lugar é a
/// `ORIGEM_DO_NAVEGADOR` do `seele-proto`; quem precisa dela a lê de lá (o
/// `seele-web` pela constante, o `xtask/web/links.mjs` pelo texto do Rust).
///
/// Lê todo arquivo versionado (`git ls-files`), menos os documentos — o spec,
/// o ADR e os passos do dono a nomeiam, e é para isso que existem — e os
/// `spikes/`, que são descartáveis.
#[test]
fn a_origem_do_web_app_e_escrita_num_lugar_so() {
    let origem = origem_do_web_app();
    let raiz = raiz_do_repositorio();
    let listados = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(&raiz)
        .output()
        .expect("o git lista os arquivos versionados; sem ele este guarda não vê nada");
    assert!(listados.status.success(), "o `git ls-files` falhou");
    let mut copias = Vec::new();
    let mut lidos = 0_usize;
    for caminho in listados.stdout.split(|byte| *byte == 0) {
        let caminho = String::from_utf8_lossy(caminho);
        if caminho.is_empty()
            || caminho == LUGAR_DA_ORIGEM
            || caminho.starts_with("docs/")
            || caminho.starts_with("spikes/")
            || caminho.ends_with(".md")
            // Os e-mails da conta, aprovados pelo dono: são texto para pessoas, mandado pelo
            // serviço de contas (e não código que o web app roda), e nomeiam o site no rodapé.
            // `crates/seele-contas/tests/modelos.rs` os prende byte a byte ao protótipo.
            || caminho.starts_with("crates/seele-contas/src/correio/modelos/")
            || caminho.starts_with("crates/seele-contas/tests/emails/")
            || caminho.starts_with("prototipos-email/")
        {
            continue;
        }
        let Ok(bytes) = std::fs::read(raiz.join(caminho.as_ref())) else {
            continue;
        };
        lidos += 1;
        // O NOME INTEIRO, e não um pedaço: com a origem no apex do domínio, ela é sufixo de todo subdomínio do projeto
        // (`mods.seele.sh`, `rendzvous.seele.sh`, `get.seele.sh`), que são outros endereços e não cópias dela.
        let parte_de_nome = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.';
        if bytes.windows(origem.len()).enumerate().any(|(i, janela)| {
            janela == origem.as_bytes()
                // Um endereço de e-mail do domínio (`contas@seele.sh`) é uma caixa de correio, não a origem.
                && (i == 0 || !(parte_de_nome(bytes[i - 1]) || bytes[i - 1] == b'@'))
                && bytes
                    .get(i + origem.len())
                    .is_none_or(|&depois| !(depois.is_ascii_alphanumeric() || depois == b'-'))
        }) {
            copias.push(caminho.into_owned());
        }
    }
    assert!(
        lidos > 500,
        "o guarda leu só {lidos} arquivos: o `git ls-files` não listou o repositório, e ele ficou cego"
    );
    assert!(
        copias.is_empty(),
        "a origem do web app (`{origem}`) está escrita à mão fora de `{LUGAR_DA_ORIGEM}`:\n  {}\n\
         Leia a `seele_proto::uri::ORIGEM_DO_NAVEGADOR` (ou o texto dela, como faz o \
         `xtask/web/links.mjs`), em vez de copiar o nome.",
        copias.join("\n  ")
    );
}

/// Os endereços que a página pode escrever, e por quê. Um endereço que não está
/// aqui é uma origem escrita à mão no código que o navegador roda.
const ENDERECOS_DA_PAGINA: &[(&str, &str, &str)] = &[
    (
        "ui/frases.js",
        "https://get.seele.sh",
        "a `PAGINA_DO_APP`, BAIXAR O APP DO SEELE (o site de downloads, get.seele.sh)",
    ),
    ("ui/glifos.js", "http://www.w3.org", "o namespace do SVG"),
    // O mesmo namespace nos ícones da fidelidade ao protótipo da 2.0 desenhados
    // como imagem `data:` (o alto-falante do cabeçalho da chamada, o do selo de
    // voz na trilha): sem ele o navegador não desenha o SVG.
    (
        "ui/fidelidade-2.css",
        "http://www.w3.org",
        "o namespace do SVG (os ícones em `data:` da fidelidade à 2.0)",
    ),
    // O mesmo namespace, nos outros arquivos que desenham SVG pelo
    // `createElementNS`. É um nome do XML, e o navegador não o busca: não é
    // origem de ninguém, mas o `createElementNS` só aceita ele escrito inteiro.
    (
        "ui/camada-mods.js",
        "http://www.w3.org",
        "o namespace do SVG (os ícones da camada de MODs)",
    ),
    (
        "ui/celular-folhas.js",
        "http://www.w3.org",
        "o namespace do SVG (as folhas do celular)",
    ),
];

/// **A página não escreve outra origem** (D-web-2): o código que o navegador
/// roda não nomeia endereço nenhum além dos de [`ENDERECOS_DA_PAGINA`], cada um
/// no arquivo dele. Os de exemplo de uma frase (`exemplo.br`, `.exemplo`) não
/// são endereço de ninguém. A página fala com a origem dela pelo caminho
/// relativo, e com os servidores pelo que o link traz.
#[test]
fn a_pagina_nao_escreve_outra_origem() {
    let ui = app_dir().join("ui");
    let mut entradas: Vec<_> = std::fs::read_dir(&ui)
        .expect("ui/")
        .filter_map(Result::ok)
        .map(|entrada| entrada.file_name().to_string_lossy().into_owned())
        .filter(|nome| {
            [".js", ".html", ".css", ".json", ".webmanifest"]
                .iter()
                .any(|fim| nome.ends_with(fim))
        })
        .collect();
    entradas.sort();
    assert!(
        entradas.len() > 20,
        "a `ui/` tem só {} arquivos de texto: o guarda ficou cego",
        entradas.len()
    );
    let mut estranhos = Vec::new();
    let mut vistos = BTreeSet::new();
    for nome in &entradas {
        let relativo = format!("ui/{nome}");
        let texto = sem_comentarios(&ler(&relativo));
        for esquema in ["https://", "http://"] {
            for (em, _) in texto.match_indices(esquema) {
                let host: String = texto[em + esquema.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
                    .collect();
                let host = host.trim_end_matches('.');
                if host.is_empty() || host.ends_with(".exemplo") || host.ends_with("exemplo.br") {
                    continue;
                }
                let endereco = format!("{esquema}{host}");
                if ENDERECOS_DA_PAGINA
                    .iter()
                    .any(|(dono, conhecido, _)| *dono == relativo && *conhecido == endereco)
                {
                    vistos.insert((relativo.clone(), endereco));
                } else {
                    estranhos.push(format!("{relativo}: {endereco}"));
                }
            }
        }
    }
    assert!(
        estranhos.is_empty(),
        "a página escreve um endereço que não é dela:\n  {}\n\
         O código que o navegador roda não nomeia origem nenhuma: a dele é a da página \
         (caminho relativo), e a dos servidores vem do link. Se este é um endereço \
         que a página precisa mesmo escrever, ele entra em `ENDERECOS_DA_PAGINA`, com o porquê.",
        estranhos.join("\n  ")
    );
    for (dono, conhecido, porque) in ENDERECOS_DA_PAGINA {
        assert!(
            vistos.contains(&((*dono).to_owned(), (*conhecido).to_owned())),
            "`ENDERECOS_DA_PAGINA` tem `{conhecido}` em `{dono}` ({porque}), e a página não o \
             escreve mais: tire-o da lista"
        );
    }
}

/// As regras de `web/_headers`, na ordem: o caminho e os cabeçalhos dele, com
/// o nome em minúsculas.
fn regras_dos_cabecalhos(texto: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut regras: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for linha in texto.lines() {
        if linha.trim().is_empty() || linha.trim_start().starts_with('#') {
            continue;
        }
        if !linha.starts_with([' ', '\t']) {
            regras.push((linha.trim().to_owned(), Vec::new()));
            continue;
        }
        let (nome, valor) = linha
            .split_once(':')
            .unwrap_or_else(|| panic!("web/_headers: linha sem «:»: {linha}"));
        regras
            .last_mut()
            .unwrap_or_else(|| panic!("web/_headers: cabeçalho antes de caminho: {linha}"))
            .1
            .push((nome.trim().to_ascii_lowercase(), valor.trim().to_owned()));
    }
    regras
}

/// O valor de um cabeçalho numa regra, se ela o tem.
fn cabecalho<'a>(
    regras: &'a [(String, Vec<(String, String)>)],
    caminho: &str,
    nome: &str,
) -> Option<&'a str> {
    regras
        .iter()
        .filter(|(dela, _)| dela == caminho)
        .flat_map(|(_, cabecalhos)| cabecalhos)
        .find(|(dele, _)| dele == nome)
        .map(|(_, valor)| valor.as_str())
}

/// Uma CSP, diretiva a diretiva.
fn diretivas(csp: &str) -> BTreeMap<String, BTreeSet<String>> {
    csp.split(';')
        .filter_map(|diretiva| {
            let mut partes = diretiva.split_whitespace();
            let nome = partes.next()?.to_owned();
            Some((nome, partes.map(str::to_owned).collect()))
        })
        .collect()
}

/// **Os cabeçalhos da origem do web app são um só** (D-web-2): o
/// `web/_headers`, que o host lê, as bancadas servem
/// (`bancada/cabecalhos-da-origem.cjs`) e os passos do dono copiam
/// (`F4/origem-para-o-dono.md`).
///
/// 1. **A CSP da página** é a mesma em `/` e em `/index.html`, só com fontes da
///    origem, `data:` e `https:` — nenhum host de terceiro, nenhum
///    `unsafe-inline` nem `unsafe-eval` —, e fecha o `frame-ancestors`, o
///    `object-src` e o `base-uri`. O `script-src` é `'self'` e a compilação do
///    `.wasm`, e nada mais.
/// 2. **A regra de `/*` não leva CSP**: as regras se somam, e a da página
///    impediria a página de emoldurar o `iframe` dos executores, que traz a dele
///    no `<meta>` e aqui só pede `frame-ancestors 'self'`. E toda regra de um
///    `.html` tem a gêmea sem ele: o Pages responde ao `.html` com um 308.
/// 3. **O HSTS** vale por um ano, pelo menos.
/// 4. **Os passos do dono** trazem o arquivo inteiro.
/// 5. **Nenhuma bancada escreve uma CSP à mão**: elas leem esta. O `telas.cjs`
///    serve a política do desktop (`tauri.conf.json`), que é outra.
#[test]
fn os_cabecalhos_da_origem_sao_um_so() {
    let texto = ler("web/_headers");
    let regras = regras_dos_cabecalhos(&texto);

    // 1.
    let csp =
        cabecalho(&regras, "/", "content-security-policy").expect("o `/` não leva a CSP da página");
    assert_eq!(
        cabecalho(&regras, "/index.html", "content-security-policy"),
        Some(csp),
        "a CSP de `/index.html` não é a de `/`: a página teria duas políticas, pelo caminho"
    );
    let csp = diretivas(csp);
    for (nome, fontes) in &csp {
        for fonte in fontes {
            assert!(
                matches!(
                    fonte.as_str(),
                    "'self'" | "'none'" | "'wasm-unsafe-eval'" | "data:" | "https:"
                ),
                "a CSP da página tem `{fonte}` em `{nome}`: só a origem, `data:` e `https:`, \
                 sem host de terceiro nem `unsafe-*`"
            );
        }
    }
    let so = |nome: &str, fontes: &[&str]| {
        assert_eq!(
            csp.get(nome),
            Some(
                &fontes
                    .iter()
                    .map(|&f| f.to_owned())
                    .collect::<BTreeSet<_>>()
            ),
            "a CSP da página: `{nome}` devia ser {fontes:?}"
        );
    };
    so("script-src", &["'self'", "'wasm-unsafe-eval'"]);
    so("default-src", &["'self'"]);
    so("frame-ancestors", &["'none'"]);
    so("object-src", &["'none'"]);
    so("base-uri", &["'none'"]);

    // 2.
    assert_eq!(
        cabecalho(&regras, "/*", "content-security-policy"),
        None,
        "a regra de `/*` leva CSP, e ela se soma à do `iframe` dos executores"
    );
    assert_eq!(
        cabecalho(&regras, "/executor-de-mod.html", "content-security-policy"),
        Some("frame-ancestors 'self'"),
        "o `iframe` dos executores pede só para ser emoldurado pela página: a política dele \
         está no `<meta>`"
    );
    // E toda regra de um `.html` tem a gêmea sem ele, com os mesmos cabeçalhos:
    // o Pages redireciona `x.html` para `x` com um 308, e a página chega pelo
    // segundo caminho. O `/index.html` vai para `/`, conferido no 1.
    for (caminho, cabecalhos) in &regras {
        let Some(sem) = caminho.strip_suffix(".html") else {
            continue;
        };
        let gemea = if caminho == "/index.html" { "/" } else { sem };
        for (nome, valor) in cabecalhos {
            assert_eq!(
                cabecalho(&regras, gemea, nome),
                Some(valor.as_str()),
                "`{caminho}` leva `{nome}` e `{gemea}` não: o Cloudflare Pages redireciona o \
                 `.html` para o nome sem ele, e a página chegaria sem o cabeçalho"
            );
        }
    }

    // 3.
    let hsts = cabecalho(&regras, "/*", "strict-transport-security").expect("sem HSTS");
    let ano = hsts
        .split(';')
        .find_map(|parte| parte.trim().strip_prefix("max-age="))
        .and_then(|segundos| segundos.parse::<u64>().ok())
        .unwrap_or(0);
    assert!(ano >= 31_536_000, "o HSTS vale menos de um ano: {hsts}");

    // 3b. **A página pode pedir a câmera e o microfone a si mesma, e mais
    // ninguém pode** (a câmera, 1.0): com `camera=()` o `getUserMedia` da
    // página é recusado pelo navegador sem pergunta nenhuma, e a pessoa lê
    // «o sistema não deu a câmera» sobre uma recusa que é deste arquivo.
    let permissoes: BTreeSet<String> = cabecalho(&regras, "/*", "permissions-policy")
        .expect("sem Permissions-Policy")
        .split(',')
        .map(|parte| parte.trim().to_owned())
        .collect();
    for da_pagina in [
        "camera=(self)",
        "microphone=(self)",
        "display-capture=(self)",
    ] {
        assert!(
            permissoes.contains(da_pagina),
            "a Permissions-Policy não traz `{da_pagina}`: a página não pode pedir isto ao \
             navegador, e a recusa chega sem pergunta: {permissoes:?}"
        );
    }

    // 4. (Conferia que os passos do dono, num documento de `docs/superpowers`,
    // traziam o `web/_headers` de hoje. O documento saiu do repositório na
    // limpeza da 1.0, e a conferência saiu com ele.)

    // 5.
    let bancada = app_dir().join("bancada");
    let mut a_mao = Vec::new();
    for entrada in std::fs::read_dir(&bancada)
        .expect("bancada/")
        .filter_map(Result::ok)
    {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if !nome.ends_with(".cjs") || nome == "telas.cjs" {
            continue;
        }
        // Sem os comentários: a prosa de uma bancada cita a política do
        // desktop, e citar não é servir.
        let corpo = sem_comentarios(&std::fs::read_to_string(entrada.path()).expect("bancada"));
        if corpo.contains("default-src") || corpo.contains("frame-ancestors") {
            a_mao.push(nome);
        }
    }
    assert!(
        a_mao.is_empty(),
        "estas bancadas escrevem uma CSP à mão, em vez de ler `web/_headers` por \
         `cabecalhos-da-origem.cjs`: {a_mao:?}"
    );
}
