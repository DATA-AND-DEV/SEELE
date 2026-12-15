//! Os guardas da casca do celular (F8 da 0.16).
//!
//! O spec é `docs/superpowers/specs/2026-10-09-0.16-celular-design.md`, §9. A casca
//! do celular é a mesma `ui/` do desktop, reorganizada por `celular-*.css` e com a
//! moldura em `celular-*.js`. Estes guardas seguram as três promessas que tornam
//! isso seguro: o desktop não é alcançado (G1, G2, G4), nenhuma ação nova nasce
//! fora do caminho de sempre (G5), e o tema não chega ao núcleo (G6, G7).

#![allow(clippy::expect_used, clippy::indexing_slicing)]

use std::path::PathBuf;

/// As cascas do navegador: o prefixo dos arquivos, a raiz que toda regra de CSS
/// dela começa, e a primeira linha de todo script dela.
const CASCAS: &[(&str, &str, &str)] = &[
    (
        "celular-",
        ":root[data-casca=\"celular\"]",
        "if (document.documentElement.dataset.casca !== \"celular\") return;",
    ),
    // A casca larga (D-web-3): o desktop no navegador de um computador.
    (
        "larga-",
        ":root[data-casca=\"larga\"]",
        "if (document.documentElement.dataset.casca !== \"larga\") return;",
    ),
];

fn ui() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui")
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(ui().join(nome))
        .unwrap_or_else(|erro| panic!("ui/{nome}: {erro}"))
        .replace("\r\n", "\n")
}

/// Os arquivos de uma casca com esta extensão, achados olhando o diretório, e não
/// por uma lista que alguém tem de lembrar de estender.
fn da_casca(prefixo: &str, extensao: &str) -> Vec<(String, String)> {
    let mut achados: Vec<(String, String)> = std::fs::read_dir(ui())
        .expect("ui/")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefixo) && n.ends_with(extensao))
        .map(|n| {
            let texto = ler(&n);
            (n, texto)
        })
        .collect();
    achados.sort();
    assert!(
        !achados.is_empty(),
        "ui/ não tem nenhum {prefixo}*{extensao}: um guarda sem arquivo passa sem ler nada"
    );
    achados
}

/// Todos os arquivos das cascas do navegador com esta extensão.
fn das_cascas(extensao: &str) -> Vec<(String, String)> {
    CASCAS
        .iter()
        .flat_map(|(prefixo, _, _)| da_casca(prefixo, extensao))
        .collect()
}

fn sem_comentarios_css(css: &str) -> String {
    let mut saida = String::with_capacity(css.len());
    let mut resto = css;
    while let Some(inicio) = resto.find("/*") {
        saida.push_str(&resto[..inicio]);
        match resto[inicio..].find("*/") {
            Some(fim) => resto = &resto[inicio + fim + 2..],
            None => return saida,
        }
    }
    saida.push_str(resto);
    saida
}

/// O mesmo corte de `tests/frontend.rs` (`without_comments`): blocos `/* */`, e
/// `//` até o fim da linha quando não há aspa antes dele na linha.
fn sem_comentarios_js(js: &str) -> String {
    sem_comentarios_css(js)
        .lines()
        .map(|linha| match linha.find("//") {
            Some(em) if !linha[..em].contains(['"', '`', '\'']) => &linha[..em],
            _ => linha,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Um bloco de regra: o prelúdio (seletor ou at-rule) e o corpo. `@media`,
/// `@supports` e `@container` abrem blocos de regras; o resto é devolvido inteiro.
struct Bloco {
    preludio: String,
    corpo: String,
}

fn blocos(css: &str) -> Vec<Bloco> {
    blocos_com_contexto(css)
        .into_iter()
        .map(|(_, bloco)| bloco)
        .collect()
}

/// Como `blocos`, e com as at-rules em volta de cada um, de fora para dentro.
fn blocos_com_contexto(css: &str) -> Vec<(Vec<String>, Bloco)> {
    fn ler_blocos(texto: &str, contexto: &[String], saida: &mut Vec<(Vec<String>, Bloco)>) {
        let mut resto = texto;
        while let Some(abre) = resto.find('{') {
            let preludio = resto[..abre].trim().to_owned();
            let mut nivel = 0usize;
            let mut fecha = None;
            for (i, c) in resto[abre..].char_indices() {
                match c {
                    '{' => nivel += 1,
                    '}' => {
                        nivel -= 1;
                        if nivel == 0 {
                            fecha = Some(abre + i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let fecha = fecha.unwrap_or_else(|| panic!("chave sem par perto de «{preludio}»"));
            let corpo = &resto[abre + 1..fecha];
            if ["@media", "@supports", "@container"]
                .iter()
                .any(|a| preludio.starts_with(a))
            {
                let mut dentro = contexto.to_vec();
                dentro.push(preludio);
                ler_blocos(corpo, &dentro, saida);
            } else {
                saida.push((
                    contexto.to_vec(),
                    Bloco {
                        preludio,
                        corpo: corpo.to_owned(),
                    },
                ));
            }
            resto = &resto[fecha + 1..];
        }
    }
    let mut saida = Vec::new();
    ler_blocos(&sem_comentarios_css(css), &[], &mut saida);
    saida
}

/// Os seletores de uma lista, separados só pelas vírgulas de fora: dentro de
/// `:is(button, .botao)` a vírgula é do argumento, e partir ali reprovaria uma
/// regra que começa pela marca.
fn seletores(preludio: &str) -> Vec<&str> {
    let mut partes = Vec::new();
    let mut nivel = 0i32;
    let mut inicio = 0;
    for (i, c) in preludio.char_indices() {
        match c {
            '(' | '[' => nivel += 1,
            ')' | ']' => nivel -= 1,
            ',' if nivel == 0 => {
                partes.push(&preludio[inicio..i]);
                inicio = i + 1;
            }
            _ => {}
        }
    }
    partes.push(&preludio[inicio..]);
    partes
}

/// G1. Sem a marca, nada do celular casa com nada do desktop. Uma animação tem
/// nome global, e por isso o dela tem prefixo: um `@keyframes seele-varredura`
/// aqui trocaria a varredura do desktop sem casar seletor nenhum.
#[test]
fn toda_regra_das_cascas_do_navegador_comeca_pela_marca() {
    let mut fora = Vec::new();
    for (prefixo, marca, _) in CASCAS {
        for (nome, css) in da_casca(prefixo, ".css") {
            for bloco in blocos(&css) {
                if let Some(animacao) = bloco.preludio.strip_prefix("@keyframes") {
                    if !animacao.trim().starts_with("cel-") {
                        fora.push(format!("{nome}: @keyframes{animacao}"));
                    }
                    continue;
                }
                for seletor in seletores(&bloco.preludio) {
                    let seletor_ok = seletor.trim().starts_with(marca)
                        || seletor.trim().starts_with(&format!(":where({marca})"));
                    if !seletor_ok {
                        fora.push(format!(
                            "{nome}: {} (a raiz dela é {marca})",
                            seletor.trim()
                        ));
                    }
                }
            }
        }
    }
    assert!(
        fora.is_empty(),
        "estas regras não começam pela raiz da casca delas (ou animam com um nome sem `cel-`), \
         e alcançam o desktop:\n{}",
        fora.join("\n")
    );
}

/// As formas de ler a marca: o atributo (num seletor de CSS, num `[data-casca`
/// de JS, num `getAttribute`) e o `dataset`. O `?.` sai antes da comparação: a
/// leitura da oitava integração era `dataset?.casca`.
/// O prefixo das regras do desktop que o 0.19 escreveu fora da casca do celular
/// (`:root:not([data-casca="celular"]) …`, commit 49758837, o desenho do canvas
/// 0.19): só nestes dois arquivos, e só nesta forma negativa. O app de desktop
/// nunca põe a marca, então a regra vale sempre ali; no celular ela se desliga e
/// a folha dele (`celular-sessao.css`) manda.
const FORA_DO_CELULAR: &str = ":root:not([data-casca=\"celular\"])";
// `redesenho-019-mods.css` (a terceira passada do 0.19: os MODs e a chamada) é
// só do desktop e se escreve inteira na forma negativa, como as duas de cima; a
// leitura positiva da marca continua reprovada nela.
const COM_O_DESKTOP_FORA_DO_CELULAR: &[&str] = &[
    "tela-sessao.css",
    "tela-chamada.css",
    "redesenho-019-mods.css",
    // A boas-vindas da entrada (ADR 0078) é só do computador, e se esconde do
    // celular pela mesma forma negativa: o celular entra pelo convite.
    "boas-vindas.css",
    // A fidelidade ao protótipo aprovado da 2.0 (a sessão e a chamada no
    // computador) se escreve inteira na forma negativa; a positiva continua
    // reprovada nela (a Chama da página mora em `larga-base.css`).
    "fidelidade-2.css",
    // O palco da chamada e a grade que usa o espaço (05/12/2026) são só do
    // computador: o celular tem o arranjo dele (`celular-sessao.css`).
    "palco-da-chamada.css",
];

const LEITURAS_DA_MARCA: &[&str] = &[
    "data-casca",
    "dataset.casca",
    "dataset[\"casca\"]",
    "dataset['casca']",
    "dataset[`casca`]",
];

/// O código de um arquivo de texto da `ui/`, sem os comentários da língua dele.
fn codigo_de(nome: &str, texto: &str) -> String {
    if nome.ends_with(".js") {
        sem_comentarios_js(texto)
    } else if nome.ends_with(".css") {
        sem_comentarios_css(texto)
    } else {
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
        saida
    }
}

/// G2. A marca é do celular e da ponte da F4, e de mais ninguém: um arquivo do
/// desktop que a lesse passaria a mudar com ela. Lê o código sem os comentários,
/// e em toda forma de ler a marca: na oitava integração, o `cascaDoRetrato` da F3
/// lia `dataset?.casca`, e o guarda só reprovou porque o comentário ao lado citava
/// `data-casca`. Sem o comentário, o código passava; com o comentário e sem o
/// código, o guarda reprovava um texto.
#[test]
fn nenhum_arquivo_do_desktop_cita_a_marca() {
    let mut leem = Vec::new();
    let mut lidos = 0;
    for entrada in std::fs::read_dir(ui()).expect("ui/").filter_map(Result::ok) {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        let do_desktop = !CASCAS
            .iter()
            .any(|(prefixo, _, _)| nome.starts_with(prefixo))
            && nome != "ponte-web.js";
        let de_texto = [".css", ".js", ".html"].iter().any(|e| nome.ends_with(e));
        if !(do_desktop && de_texto) {
            continue;
        }
        lidos += 1;
        let mut codigo = codigo_de(&nome, &ler(&nome))
            .replace("?.[", "[")
            .replace("?.", ".");
        // A forma negativa do 0.19 passa nos dois arquivos que o desenho tocou; a leitura
        // positiva (`[data-casca="celular"] …`, `dataset.casca`) continua reprovando em todos.
        if COM_O_DESKTOP_FORA_DO_CELULAR.contains(&nome.as_str()) {
            codigo = codigo.replace(FORA_DO_CELULAR, "");
        }
        for leitura in LEITURAS_DA_MARCA {
            if codigo.contains(leitura) {
                leem.push(format!("{nome}: {leitura}"));
            }
        }
    }
    assert!(
        lidos >= 20,
        "o guarda leu {lidos} arquivos do desktop: a leitura da ui/ quebrou"
    );
    assert!(
        leem.is_empty(),
        "o desktop lê a marca da casca, e passaria a mudar com ela:\n{}",
        leem.join("\n")
    );
}

/// G4. Um script do celular carregado no desktop não faz nada: é uma IIFE cuja
/// primeira linha volta sem a marca.
#[test]
fn todo_script_das_cascas_do_navegador_e_inerte_sem_a_marca() {
    for (prefixo, _, guarda) in CASCAS {
        for (nome, js) in da_casca(prefixo, ".js") {
            let codigo = sem_comentarios_js(&js);
            let codigo = codigo.trim().trim_start_matches("\"use strict\";").trim();
            assert!(
                codigo.starts_with("(() => {") && codigo.ends_with("})();"),
                "{nome}: o código mora inteiro numa IIFE, e nada roda fora dela"
            );
            let corpo = codigo["(() => {".len()..].trim_start();
            assert!(
                corpo.starts_with(guarda),
                "{nome}: a primeira linha da IIFE tem de ser `{guarda}`"
            );
        }
    }
}

/// G5. «Nenhum `invoke` novo» é promessa só enquanto nenhum script do celular
/// chama o Rust: as ações passam pelos controles e funções que já existem.
#[test]
fn nenhum_script_das_cascas_do_navegador_chama_o_invoke() {
    for (nome, js) in das_cascas(".js") {
        assert!(
            !sem_comentarios_js(&js).contains("invoke("),
            "{nome} chama `invoke(`: o celular aciona o caminho do desktop, e não abre outro"
        );
    }
}

/// G7. O tema escreve uma lista fechada de `--seele-*`, e o núcleo do celular é
/// `--nucleo-*` declarado na raiz. Se uma tabela do tema passasse a escrever um
/// `--nucleo-*`, o MUDO teria dono fora do produto.
#[test]
fn o_tema_nunca_escreve_o_nucleo() {
    let base = ler("base.js");
    for tabela in [
        "TEMA_DA_API",
        "NUMEROS_DA_API",
        "BANDEIRAS_DA_API",
        "MEDIDAS_DA_API",
    ] {
        let inicio = base
            .find(&format!("const {tabela} = Object.freeze("))
            .unwrap_or_else(|| {
                panic!("base.js não declara {tabela}: a leitura deste guarda quebrou")
            });
        let corpo = &base[inicio..];
        let corpo = &corpo[..corpo.find("\n});").expect("o fim da tabela")];
        let tokens: Vec<&str> = corpo.split('"').filter(|s| s.starts_with("--")).collect();
        assert!(
            !tokens.is_empty(),
            "{tabela} sem nenhum token: a leitura deste guarda quebrou"
        );
        for token in tokens {
            assert!(
                token.starts_with("--seele-"),
                "{tabela} escreve {token}, e o tema só escreve `--seele-*`"
            );
        }
    }
}

/// G6. O núcleo do celular lê só o núcleo: nenhuma cor, borda, fundo ou família de
/// letra dos seletores do núcleo vem de um `--seele-*`, que o tema reescreve.
const SELETORES_DO_NUCLEO: &[&str] = &[
    "#voz-mudo",
    "#voz-surdo",
    "#voz-sair",
    ".voz-nucleo",
    ".voz-controles",
    ".cel-selo-seguro",
    "#cel-aba-ajustes",
    "[data-nucleo]",
    ".cel-nucleo",
    ".cel-placa-de-alerta",
    // A mensagem que não foi gravada: a placa de alerta é do núcleo, e um tema
    // não apaga o aviso de que algo se perdeu.
    "[data-envio=\"falhou\"]",
    "[data-envio=\"sem-resposta\"]",
    // A linha MODS DESTE SERVIDOR em AJUSTES: a saída do tema, como a aba.
    "#secao-mods",
];
const PROPRIEDADES_DE_COR: &[&str] = &[
    "color",
    "background",
    "background-color",
    "border",
    "border-color",
    "border-top",
    "border-top-color",
    "border-right",
    "border-bottom",
    "border-left",
    "border-left-color",
    "outline",
    "outline-color",
    "font-family",
    "box-shadow",
];

#[test]
fn o_nucleo_do_celular_so_le_o_nucleo() {
    let mut lidos = 0;
    let mut fora = Vec::new();
    for (nome, css) in da_casca("celular-", ".css") {
        for bloco in blocos(&css) {
            if !SELETORES_DO_NUCLEO
                .iter()
                .any(|s| bloco.preludio.contains(s))
            {
                continue;
            }
            lidos += 1;
            for declaracao in bloco.corpo.split(';') {
                let Some((propriedade, valor)) = declaracao.split_once(':') else {
                    continue;
                };
                if PROPRIEDADES_DE_COR.contains(&propriedade.trim())
                    && valor.contains("var(--seele-")
                {
                    fora.push(format!(
                        "{nome}: {} {{ {}: {} }}",
                        bloco.preludio,
                        propriedade.trim(),
                        valor.trim()
                    ));
                }
            }
        }
    }
    assert!(lidos >= 3, "o guarda achou {lidos} regras do núcleo: a faixa de voz não está nos celular-*.css que ele lê");
    assert!(
        fora.is_empty(),
        "o núcleo lê o que o tema escreve:\n{}",
        fora.join("\n")
    );
}

// ------------------------------------------------------- o texto do sistema

/// O texto do sistema (spec, §5): a casca escala a escala de tipo inteira do
/// produto. O desktop declara o tamanho da letra em cerca de 270 regras, metade
/// em token e metade em px, e escalar à mão uma a uma deixava de fora o que
/// ninguém lembrou (medido no Safari do Simulador: as seções de AJUSTES, a
/// CHAMADA, o campo de mensagem e as folhas ficavam no tamanho do desktop, ao
/// lado de mensagens no dobro).
///
/// Por isso cada regra do desktop que declara tamanho de letra ganha um gêmeo
/// gerado, `:where(<marca>) <o mesmo seletor>`, na mesma ordem:
/// - o tamanho que escala vem vezes a escala, com o piso de 12 px
///   (`max(12px, calc(<tamanho> * var(--cel-escala)))`; design-celular, D29);
/// - o que segue o pai (`inherit`, `em`, `%`, `font: inherit`) vem igual, e
///   cresce com o pai;
/// - o de `NO_TAMANHO_DO_DESKTOP` vem igual, e fica.
///
/// O `:where()` não pesa: o gêmeo tem a especificidade da regra dele, e o
/// arquivo carrega depois do desktop. Como toda declaração de tamanho tem o seu
/// gêmeo na mesma ordem, o cascateamento do desktop se repete inteiro, escalado:
/// um gêmeo que faltasse deixaria um gêmeo anterior vencer a regra que antes o
/// vencia (medido: o `.linha-renomear { font-size: inherit }` perdia para o
/// gêmeo do `.botao-fantasma`, e o lápis do canal ia de 14 a 13 px a 1). As
/// regras escritas à mão nos `celular-*.css`, que pesam a marca, continuam
/// ganhando (os tetos das abas, do núcleo e da telemetria). A 1, todo nó tem o
/// mesmo tamanho com e sem o arquivo, a não ser o que o piso de 12 px sobe: a
/// bancada confere (caso `texto-maior`).
const TEXTO_GERADO: &str = "celular-texto.css";

/// O que fica no tamanho do desktop com qualquer texto do sistema: o gêmeo
/// repete o tamanho, sem a escala. A bancada aceita os mesmos (`TEXTO_COM_TETO`,
/// caso `texto-maior`).
const NO_TAMANHO_DO_DESKTOP: &[(&str, &str)] = &[
    (
        ".trilha-item",
        "as iniciais de um servidor numa caixa de tamanho fixo: marca, e não texto de ler",
    ),
    (".trilha-mais", "o + da trilha, na mesma caixa"),
    (
        ".mensagem-avatar",
        "as iniciais de quem escreveu, numa caixa de tamanho fixo",
    ),
    (
        ".chamada-avatar",
        "as iniciais do cartão da CHAMADA, numa caixa de tamanho fixo",
    ),
    (
        ".barra",
        "a barra do sinal é desenho; o número e a palavra ao lado crescem",
    ),
    (".pessoa .barra", "a mesma barra, na lista de PESSOAS"),
    (".sync-marca", "o pedaço vazio da barra"),
    (
        ".server-atualizacao-barra",
        "a barra do progresso da atualização",
    ),
];

/// As folhas do desktop, na ordem em que o index.html as carrega.
fn folhas_do_desktop() -> Vec<String> {
    let html = ler("index.html");
    let folhas: Vec<String> = html
        .split("<link rel=\"stylesheet\" href=\"")
        .skip(1)
        .filter_map(|resto| resto.split('"').next())
        .filter(|folha| {
            !CASCAS
                .iter()
                .any(|(prefixo, _, _)| folha.starts_with(prefixo))
        })
        .map(str::to_owned)
        .collect();
    assert!(
        folhas.len() >= 10,
        "o index.html carrega só {folhas:?}: a leitura das folhas quebrou"
    );
    folhas
}

/// O tamanho de letra que uma regra declara, quando declara.
enum Tamanho {
    /// Em px, rem ou token: o gêmeo multiplica pela escala.
    Escala(String),
    /// `inherit`, `em` ou `%`: o gêmeo repete, e ele cresce com o pai.
    SegueOPai(String),
}

/// `calc(<tamanho> * var(--cel-escala, 1))`: a regra do desktop que já multiplica
/// pela escala, com `1` de reserva onde a escala não existe (`pessoal-web.css`,
/// 09d1e914). O gêmeo repete o valor como está: escalar de novo contaria a escala
/// duas vezes, e omitir o gêmeo deixaria um gêmeo anterior vencer a regra.
fn se_escala_sozinho(valor: &str) -> bool {
    valor.starts_with("calc(") && valor.ends_with(" * var(--cel-escala, 1))")
}

/// A última declaração de tamanho de uma regra, contando o `font: inherit`. Uma
/// forma que este guarda não conhece reprova, e não passa calada.
fn tamanho_da_letra(onde: &str, corpo: &str) -> Option<Tamanho> {
    let numero = |valor: &str, unidade: &str| {
        valor
            .strip_suffix(unidade)
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.'))
    };
    let mut tamanho = None;
    for declaracao in corpo.split(';') {
        let Some((propriedade, valor)) = declaracao.split_once(':') else {
            continue;
        };
        let valor = valor.trim();
        match propriedade.trim() {
            "font-size" => {
                tamanho = Some(
                    if numero(valor, "px")
                        || numero(valor, "rem")
                        || (valor.starts_with("var(--seele-t-") && valor.ends_with(')'))
                    {
                        Tamanho::Escala(valor.to_owned())
                    } else if valor == "inherit"
                        || valor == "0"
                        || se_escala_sozinho(valor)
                        || numero(valor, "em")
                        || numero(valor, "%")
                    {
                        // `0` esconde o texto da regra (o REMOVER que vira ×): zero escalado é
                        // zero, e o gêmeo precisa existir só para o gêmeo anterior, de
                        // `10px`, não vencer a regra que o zera.
                        Tamanho::SegueOPai(valor.to_owned())
                    } else {
                        panic!(
                            "{onde}: `font-size: {valor}` é uma forma que o gerador do texto do \
                             sistema não conhece; ensine `tamanho_da_letra` a lê-la"
                        )
                    },
                );
            }
            "font" if valor == "inherit" => {
                tamanho = Some(Tamanho::SegueOPai("inherit".to_owned()))
            }
            "font" => panic!(
                "{onde}: `font: {valor}` traz o tamanho no atalho; ensine `tamanho_da_letra` \
                 a lê-lo"
            ),
            _ => {}
        }
    }
    tamanho
}

/// O conteúdo de `celular-texto.css`: os gêmeos, folha a folha, na ordem do
/// index.html, com as at-rules de cada regra em volta dela.
fn texto_do_celular() -> String {
    let marca = CASCAS[0].1;
    let mut saida = String::from(
        "/* SEELE — o texto do sistema no celular (F8). GERADO: não edite à mão.\n \
         *\n \
         * Regere com `SEELE_REGERAR_TEXTO=1 cargo test -p seele-app --test celular`,\n \
         * que também reprova quando este arquivo fica atrás do CSS do desktop. O\n \
         * porquê e o que fica no tamanho estão em `tests/celular.rs` (`TEXTO_GERADO`,\n \
         * `NO_TAMANHO_DO_DESKTOP`) e no spec, §5. */\n",
    );
    for folha in folhas_do_desktop() {
        let mut da_folha = String::new();
        for (contexto, bloco) in blocos_com_contexto(&ler(&folha)) {
            if bloco.preludio.starts_with('@') {
                continue;
            }
            let onde = format!("{folha}: {}", bloco.preludio);
            let Some(tamanho) = tamanho_da_letra(&onde, &bloco.corpo) else {
                continue;
            };
            // Os seletores da regra, separados pelo valor do gêmeo: o tamanho vezes
            // a escala, ou o mesmo tamanho (o que segue o pai e o que fica).
            let mut escalados = Vec::new();
            let mut iguais = Vec::new();
            for seletor in seletores(&bloco.preludio) {
                let seletor = seletor.split_whitespace().collect::<Vec<_>>().join(" ");
                // A raiz não casa debaixo da marca; o corpo, a casca escala ela
                // mesma em celular-base.css.
                if seletor == "html" {
                    continue;
                }
                // `:root:not([data-casca="celular"]) …` (0.19, 49758837): a regra já nasce
                // fora do celular, que tem a folha dele; não casa sob a marca, e não pede gêmeo.
                if seletor.starts_with(FORA_DO_CELULAR) {
                    continue;
                }
                assert!(
                    !seletor.starts_with(":root") && !seletor.starts_with("html"),
                    "{onde}: um seletor preso à raiz não tem gêmeo debaixo da marca"
                );
                let gemeo = format!(":where({marca}) {seletor}");
                let fica = NO_TAMANHO_DO_DESKTOP.iter().any(|(s, _)| *s == seletor);
                match &tamanho {
                    Tamanho::Escala(_) if !fica => escalados.push(gemeo),
                    _ => iguais.push(gemeo),
                }
            }
            let valor = match &tamanho {
                Tamanho::Escala(v) | Tamanho::SegueOPai(v) => v,
            };
            let recuo = "  ".repeat(contexto.len());
            let mut regras = String::new();
            for (gemeos, declarado) in [
                // Com o piso de 12 px (design-celular, D29): abaixo disso o texto
                // de uso corrente não se lê de relance no celular. A escala 1
                // continua igual ao desktop em tudo que já tinha 12 ou mais.
                (
                    escalados,
                    format!("max(12px, calc({valor} * var(--cel-escala)))"),
                ),
                (iguais, valor.clone()),
            ] {
                if !gemeos.is_empty() {
                    regras.push_str(&format!(
                        "{recuo}{} {{ font-size: {declarado}; }}\n",
                        gemeos.join(&format!(",\n{recuo}"))
                    ));
                }
            }
            if regras.is_empty() {
                continue;
            }
            for (nivel, at) in contexto.iter().enumerate().rev() {
                let fora = "  ".repeat(nivel);
                regras = format!("{fora}{at} {{\n{regras}{fora}}}\n");
            }
            da_folha.push_str(&regras);
        }
        if !da_folha.is_empty() {
            saida.push_str(&format!("\n/* {folha} */\n{da_folha}"));
        }
    }
    saida
}

/// Com `SEELE_REGERAR_TEXTO=1`, escreve o arquivo uma vez por processo, e de uma
/// vez: os guardas deste arquivo correm em paralelo, e o G1 lê os `celular-*.css`
/// enquanto este escreve. O nome provisório não termina em `.css`, e o G1 não o vê.
fn regerar_o_texto_se_pedido() {
    static FEITO: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if std::env::var("SEELE_REGERAR_TEXTO").as_deref() != Ok("1") {
        return;
    }
    FEITO.get_or_init(|| {
        let provisorio = ui().join(format!("{TEXTO_GERADO}.novo"));
        std::fs::write(&provisorio, texto_do_celular()).expect("o texto gerado é gravável");
        std::fs::rename(&provisorio, ui().join(TEXTO_GERADO))
            .expect("o texto gerado troca de nome");
    });
}

#[test]
fn o_texto_do_sistema_alcanca_todo_tamanho_do_desktop() {
    regerar_o_texto_se_pedido();
    let esperado = texto_do_celular();
    let no_disco = ler(TEXTO_GERADO);
    assert!(
        no_disco == esperado,
        "ui/{TEXTO_GERADO} está atrás do CSS do desktop: uma regra nova ou mudada não cresce \
         com o texto do sistema no celular. Regere com SEELE_REGERAR_TEXTO=1 cargo test -p \
         seele-app --test celular"
    );
    // O gêmeo vence a regra dele por vir depois: o arquivo gerado carrega depois de
    // toda folha do desktop que tem gêmeo nele.
    let html = ler("index.html");
    let posicao = |folha: &str| {
        html.find(&format!("href=\"{folha}\""))
            .unwrap_or_else(|| panic!("o index.html não carrega {folha}"))
    };
    let gerado = posicao(TEXTO_GERADO);
    for folha in folhas_do_desktop() {
        if no_disco.contains(&format!("/* {folha} */")) {
            assert!(
                posicao(&folha) < gerado,
                "{folha} carrega depois de {TEXTO_GERADO}, e a regra dele vence o gêmeo"
            );
        }
    }
}

/// Os avatares de iniciais da sessão: marca numa caixa de tamanho fixo, e não
/// texto de ler (`TEXTO_COM_TETO`, na bancada do celular).
const AVATARES_DE_INICIAIS: &[&str] = &[
    ".pessoa-avatar",
    ".chamada-avatar",
    ".mensagem-avatar",
    // O retrato de SEU PERFIL (52 px) e o avatar da folha (56 px): a 2, a letra
    // de 44 px media 54 px de alto numa caixa de 52, e duas letras 58,9 px de
    // largo numa de 56 (medido na bancada do celular, a 390, 360 e 1280).
    ".cel-perfil-retrato",
    ".cel-folha-avatar",
];

/// O valor de uma propriedade no corpo de uma regra: a última declaração dela.
fn declarado<'a>(corpo: &'a str, propriedade: &str) -> Option<&'a str> {
    corpo
        .split(';')
        .filter_map(|declaracao| declaracao.split_once(':'))
        .filter(|(nome, _)| nome.trim() == propriedade)
        .map(|(_, valor)| valor.trim())
        .next_back()
}

/// `<n>px`, como número.
fn em_px(valor: &str) -> Option<f32> {
    valor.trim().strip_suffix("px")?.trim().parse().ok()
}

/// **As iniciais numa caixa fixa têm teto.**
///
/// A regra do celular que dá a um avatar de iniciais a caixa dele, em px, e faz
/// a letra crescer com o texto do sistema tem de parar a letra antes da caixa:
/// `min(calc(<n>px * var(--cel-escala)), <teto>px)`, com o teto até metade da
/// largura. A caixa não cresce, e duas letras na metade dela cabem nos dois
/// motores.
///
/// O avatar da lista de PESSOAS não tinha: `calc(17px * var(--cel-escala))`
/// numa caixa de 44 px. A 2, o «DA» media 46 px no Chromium do Linux e passava
/// da caixa (execução 43264412497 do `ci.yml`, em 12/11/2026, a primeira em
/// que a bancada do celular rodou lá). Quem via era só a bancada, pelo pixel,
/// e a largura da letra é de cada sistema. Este guarda lê a regra.
#[test]
fn as_iniciais_numa_caixa_fixa_tem_teto() {
    let mut conferidas = Vec::new();
    let mut fora = Vec::new();
    for (arquivo, css) in da_casca(CASCAS[0].0, ".css") {
        for bloco in blocos(&css) {
            let de_avatar = seletores(&bloco.preludio).iter().any(|seletor| {
                AVATARES_DE_INICIAIS
                    .iter()
                    .any(|avatar| seletor.trim().ends_with(avatar))
            });
            let (Some(largura), Some(letra)) = (
                declarado(&bloco.corpo, "width").and_then(em_px),
                declarado(&bloco.corpo, "font-size"),
            ) else {
                continue;
            };
            if !de_avatar || !letra.contains("var(--cel-escala)") {
                continue;
            }
            let onde = format!("{arquivo}: {}", bloco.preludio);
            let teto = letra
                .strip_prefix("min(")
                .and_then(|resto| resto.strip_suffix(')'))
                .and_then(|dentro| dentro.rsplit_once(','))
                .and_then(|(_, teto)| em_px(teto));
            match teto {
                Some(teto) if teto <= largura / 2.0 => conferidas.push(onde),
                Some(teto) => fora.push(format!(
                    "{onde}: o teto de {teto} px passa da metade da caixa de {largura} px"
                )),
                None => fora.push(format!(
                    "{onde}: `font-size: {letra}` cresce sem teto numa caixa de {largura} px"
                )),
            }
        }
    }
    assert!(
        fora.is_empty(),
        "iniciais que crescem com o texto do sistema e passam da caixa fixa delas:\n{}",
        fora.join("\n")
    );
    assert!(
        conferidas
            .iter()
            .any(|onde| onde.contains(".pessoa-avatar"))
            && conferidas
                .iter()
                .any(|onde| onde.contains(".chamada-avatar"))
            && conferidas
                .iter()
                .any(|onde| onde.contains(".cel-perfil-retrato"))
            && conferidas
                .iter()
                .any(|onde| onde.contains(".cel-folha-avatar")),
        "o guarda não achou as regras do avatar da lista de PESSOAS, do cartão da CHAMADA, \
         do retrato de SEU PERFIL e do avatar da folha com teto — achou {conferidas:?} —, e \
         sem elas ele passa sem conferir nada"
    );
}

// ---------------------------------------------------------------- as frases

/// Os literais de texto de um código JS sem comentários, nas três aspas. Num
/// literal de crase, cada `${…}` vira um espaço: o que se lê é o texto em volta.
fn literais_js(codigo: &str) -> Vec<String> {
    let mut saida = Vec::new();
    let mut letras = codigo.chars().peekable();
    while let Some(c) = letras.next() {
        if !matches!(c, '"' | '\'' | '`') {
            continue;
        }
        let mut literal = String::new();
        let mut chaves = 0usize;
        while let Some(d) = letras.next() {
            match d {
                '\\' => {
                    if let Some(e) = letras.next() {
                        literal.push(e);
                    }
                }
                '$' if c == '`' && chaves == 0 && letras.peek() == Some(&'{') => {
                    letras.next();
                    chaves = 1;
                    literal.push(' ');
                }
                '{' if chaves > 0 => chaves += 1,
                '}' if chaves > 0 => chaves -= 1,
                _ if chaves > 0 => {}
                _ if d == c => break,
                _ => literal.push(d),
            }
        }
        saida.push(literal);
    }
    saida
}

/// Se um literal é uma frase de tela, e não um seletor, um nome de classe ou de
/// evento: um rótulo em caixa alta (uma palavra de quatro letras ou mais, toda
/// maiúscula), uma letra acentuada, ou uma das palavras curtas do português
/// entre espaços. Os nomes de etiqueta do DOM que o código compara são caixa
/// alta e não são frase.
fn e_frase(literal: &str) -> bool {
    const ETIQUETAS: &[&str] = &["INPUT", "TEXTAREA", "BUTTON", "SELECT"];
    const CURTAS: &[&str] = &[
        "de", "da", "do", "das", "dos", "o", "a", "os", "as", "é", "e", "em", "no", "na", "nos",
        "nas", "um", "uma", "para", "pelo", "pela", "com", "que", "se", "não", "ao",
    ];
    if ETIQUETAS.contains(&literal) {
        return false;
    }
    let palavras: Vec<&str> = literal
        .split(|c: char| !c.is_alphabetic())
        .filter(|p| !p.is_empty())
        .collect();
    let rotulo = palavras
        .iter()
        .any(|p| p.chars().count() >= 4 && p.chars().all(char::is_uppercase));
    let acento = literal
        .chars()
        .any(|c| "áéíóúâêôãõçàÁÉÍÓÚÂÊÔÃÕÇÀ".contains(c));
    let portugues = literal.contains(' ')
        && literal
            .split_whitespace()
            .any(|p| CURTAS.contains(&p.to_lowercase().as_str()));
    rotulo || acento || portugues
}

/// As frases das cascas do navegador moram no `frases.js` (P10): nenhum script
/// delas escreve uma frase de tela. É a fronteira de sempre do produto (o
/// cabeçalho do `frases.js`): uma tela nova que precise dizer algo acrescenta a
/// frase lá, e não um dicionário próprio.
#[test]
fn nenhum_script_das_cascas_do_navegador_escreve_frase_de_tela() {
    let mut escritas = Vec::new();
    let mut lidos = 0;
    for (nome, js) in das_cascas(".js") {
        for literal in literais_js(&sem_comentarios_js(&js)) {
            lidos += 1;
            if e_frase(&literal) {
                escritas.push(format!("{nome}: «{literal}»"));
            }
        }
    }
    assert!(
        lidos >= 100,
        "o guarda leu {lidos} literais: a leitura dos scripts quebrou"
    );
    assert!(
        escritas.is_empty(),
        "estas frases estão escritas nos scripts das cascas, e vão para FRASES_DO_CELULAR \
         ou FRASES_DA_LARGA, no frases.js:\n{}",
        escritas.join("\n")
    );
}

/// G8. O ponto da casca na coluna de salas (`CASCA.vestirASala`, aprovado pela
/// orquestradora em 16/10; pendência 63(b) no celular): **uma chamada só**, no
/// `desenharCanais`, sobre o `li` montado, **antes** do `reconciliarALista` da
/// coluna. Depois da reconciliação, o que a casca acrescenta sairia no quadro
/// seguinte, e o ENTRAR e o ENTRAR MUDO voltariam a ser outros nós a cada quadro
/// (o caso `salas-pelo-id` da `bancada-do-celular.py` mede isso no navegador).
/// Duas chamadas vestiriam a sala duas vezes. No desktop o ponto não faz nada: o
/// `CASCA` do `base.js` o declara vazio.
#[test]
fn a_casca_veste_a_sala_uma_vez_e_antes_da_reconciliacao() {
    let sessao = codigo_de("tela-sessao.js", &ler("tela-sessao.js"));
    let chamadas: Vec<usize> = sessao
        .match_indices("CASCA.vestirASala(")
        .map(|(onde, _)| onde)
        .collect();
    assert_eq!(
        chamadas.len(),
        1,
        "tela-sessao.js chama o CASCA.vestirASala {} vezes, e não uma",
        chamadas.len()
    );
    let desenhar = sessao
        .find("function desenharCanais(")
        .expect("tela-sessao.js sem o desenharCanais: a leitura deste guarda quebrou");
    let reconciliar = sessao[desenhar..]
        .find("reconciliarALista(")
        .map(|onde| desenhar + onde)
        .expect("o desenharCanais sem o reconciliarALista: a leitura deste guarda quebrou");
    assert!(
        desenhar < chamadas[0] && chamadas[0] < reconciliar,
        "o CASCA.vestirASala tem de estar no desenharCanais, antes do reconciliarALista da coluna de salas"
    );

    // Desde a fidelidade ao protótipo da 2.0 o ponto tem o feitio do
    // computador por padrão (a sala como item de lista, `vestirASalaComoItem`),
    // e o celular o troca inteiro pelo dele: um script do celular carregado no
    // desktop continua sem efeito, porque é o `base.js` quem declara o padrão.
    let base = codigo_de("base.js", &ler("base.js"));
    assert!(
        base.contains("vestirASala: (item, sala) => vestirASalaComoItem(item, sala)"),
        "o CASCA do base.js tem de declarar o vestirASala com o feitio do computador, e nada mais"
    );
}

/// G9. O `pessoa.detalhes` tem **um** dono (aprovado pela orquestradora em
/// 16/10; desde a 0.19, um só nas duas cascas). A contribuição é um nó por
/// pessoa (o cache de `montarContribuicao`), e um nó não mora em dois lugares:
/// a ficha da pessoa (`fichaDaPessoa`, em `tela-sessao.js`) o monta, no modal
/// do desktop e na folha do celular, e ninguém mais. Um segundo lugar que o
/// monte é a porta para o nó voltar a ser disputado (a folha o tirava da linha,
/// e a linha o tomava de volta a cada quadro: o caso `detalhes-da-pessoa` da
/// bancada mediu isso).
#[test]
fn o_detalhe_da_pessoa_tem_um_dono_por_casca() {
    let montagem = "conteudoDasContribuicoes(\"pessoa.detalhes\"";
    let mut onde = Vec::new();
    for entrada in std::fs::read_dir(ui()).expect("ui/ ilegível") {
        let nome = entrada
            .expect("ui/ ilegível")
            .file_name()
            .to_string_lossy()
            .into_owned();
        if !nome.ends_with(".js") {
            continue;
        }
        let vezes = codigo_de(&nome, &ler(&nome)).matches(montagem).count();
        if vezes > 0 {
            onde.push(format!("{nome} ×{vezes}"));
        }
    }
    onde.sort();
    assert_eq!(
        onde,
        ["tela-sessao.js ×1"],
        "o pessoa.detalhes é montado fora do lugar combinado (a ficha da pessoa)"
    );
    let sessao = codigo_de("tela-sessao.js", &ler("tela-sessao.js"));
    let ficha = sessao
        .split("function fichaDaPessoa(id)")
        .nth(1)
        .and_then(|resto| resto.split("\n}\n").next())
        .unwrap_or_default();
    assert!(
        ficha.contains(montagem),
        "o pessoa.detalhes saiu da ficha da pessoa, que é o lugar dele nas duas cascas"
    );
}

// ---------------------------------------------------------------------------
// G10. Um nome global, um script.
//
// Os scripts clássicos de uma página dividem um escopo global só: uma `function`
// declarada de novo toma o lugar da outra, calada, e um `let`, `const` ou
// `class` repetido derruba o script que chega depois. Achado pela F4 (21/10): a
// `instalarDoCatalogo` do `camada-mods.js`, que carrega depois da
// `ponte-web.js`, tomava o lugar da dela, e o comando respondia `false` sem
// buscar nada. As três cascas (desktop, celular e web) carregam o mesmo
// `index.html`, na mesma ordem (o pacote do web app copia a `ui/` como ela é);
// o `executor-de-mod.html` é outra página, com o escopo dele.

/// Os nomes que dois scripts da mesma página declaram **de propósito**, cada um
/// com a razão. Fechada: um nome repetido fora dela reprova, e um nome dela que
/// deixou de ser repetido também, para ela não envelhecer.
const GLOBAIS_REPETIDOS_DE_PROPOSITO: &[(&str, &str)] = &[];

#[derive(Debug, Clone, PartialEq)]
enum Ficha {
    Nome(String),
    Sinal(char),
    /// Uma cadeia, um modelo, uma expressão regular ou um número.
    Valor,
}

#[derive(Debug)]
struct Lida {
    ficha: Ficha,
    /// Quantas chaves, parênteses e colchetes estão abertos em volta dela.
    fundura: i32,
    /// Se uma quebra de linha veio antes dela (a inserção de `;` do JS).
    linha_nova_antes: bool,
}

fn comeca_nome(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

fn segue_nome(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Depois desta ficha, uma `/` abre uma expressão regular, e não divide.
fn regex_depois(anterior: Option<&Lida>) -> bool {
    match anterior.map(|l| &l.ficha) {
        None => true,
        Some(Ficha::Sinal(c)) => !matches!(c, ')' | ']' | '}'),
        Some(Ficha::Nome(n)) => matches!(
            n.as_str(),
            "return"
                | "typeof"
                | "case"
                | "in"
                | "of"
                | "new"
                | "delete"
                | "void"
                | "throw"
                | "else"
                | "do"
                | "yield"
                | "await"
                | "instanceof"
        ),
        Some(Ficha::Valor) => false,
    }
}

fn pular_cadeia(c: &[char], mut i: usize) -> usize {
    let aspa = c[i];
    i += 1;
    while i < c.len() && c[i] != aspa && c[i] != '\n' {
        i += if c[i] == '\\' { 2 } else { 1 };
    }
    i + 1
}

fn pular_regex(c: &[char], mut i: usize) -> usize {
    let mut classe = false;
    i += 1;
    while i < c.len() && c[i] != '\n' {
        match c[i] {
            '\\' => i += 1,
            '[' => classe = true,
            ']' => classe = false,
            '/' if !classe => {
                i += 1;
                while i < c.len() && c[i].is_ascii_alphabetic() {
                    i += 1;
                }
                return i;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// Um modelo (`` `…` ``), com as expressões `${…}` de dentro.
fn pular_modelo(c: &[char], mut i: usize) -> usize {
    i += 1;
    while i < c.len() {
        match c[i] {
            '\\' => i += 2,
            '`' => return i + 1,
            '$' if c.get(i + 1) == Some(&'{') => i = ler_fichas(c, i + 2, true).1,
            _ => i += 1,
        }
    }
    i
}

/// As fichas de um trecho de JS, sem os comentários. Com `ate_o_fecho`, para no
/// `}` que fecha uma expressão `${…}` de modelo e devolve o índice depois dele.
/// Devolve também a menor fundura vista e a do fim: um leitor que entendeu o
/// trecho termina em zero e nunca desce abaixo dele.
fn ler_fichas(c: &[char], mut i: usize, ate_o_fecho: bool) -> (Vec<Lida>, usize, (i32, i32)) {
    let mut saida: Vec<Lida> = Vec::new();
    let mut fundura = 0;
    let mut menor = 0;
    let mut linha_nova = false;
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' {
            linha_nova = true;
            i += 1;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                linha_nova |= c[i] == '\n';
                i += 1;
            }
            i += 2;
            continue;
        }
        let ficha = if ch == '\'' || ch == '"' {
            i = pular_cadeia(c, i);
            Ficha::Valor
        } else if ch == '`' {
            i = pular_modelo(c, i);
            Ficha::Valor
        } else if ch == '/' && regex_depois(saida.last()) {
            i = pular_regex(c, i);
            Ficha::Valor
        } else if comeca_nome(ch) {
            let inicio = i;
            while i < c.len() && segue_nome(c[i]) {
                i += 1;
            }
            Ficha::Nome(c[inicio..i].iter().collect())
        } else if ch.is_ascii_digit() {
            while i < c.len() && (segue_nome(c[i]) || c[i] == '.') {
                i += 1;
            }
            Ficha::Valor
        } else {
            i += 1;
            if matches!(ch, '}' | ')' | ']') {
                if ch == '}' && fundura == 0 && ate_o_fecho {
                    return (saida, i, (menor, fundura));
                }
                fundura -= 1;
                menor = menor.min(fundura);
            }
            saida.push(Lida {
                ficha: Ficha::Sinal(ch),
                fundura,
                linha_nova_antes: linha_nova,
            });
            linha_nova = false;
            if matches!(ch, '{' | '(' | '[') {
                fundura += 1;
            }
            continue;
        };
        saida.push(Lida {
            ficha,
            fundura,
            linha_nova_antes: linha_nova,
        });
        linha_nova = false;
    }
    (saida, i, (menor, fundura))
}

/// Uma ficha depois da qual uma quebra de linha pode terminar a instrução.
fn fecha_expressao(ficha: &Ficha) -> bool {
    matches!(
        ficha,
        Ficha::Nome(_) | Ficha::Valor | Ficha::Sinal(')' | ']' | '}')
    )
}

/// A ficha `k` começa uma instrução do nível de cima.
fn comeca_instrucao(f: &[Lida], k: usize) -> bool {
    k == 0
        || matches!(f[k - 1].ficha, Ficha::Sinal(';' | '}'))
        || (f[k].linha_nova_antes && fecha_expressao(&f[k - 1].ficha))
}

/// Os nomes de um padrão de desestruturação (`{ a, b: c, ...d }`, `[a, b]`) que
/// começa em `m`; devolve o índice depois dele.
fn nomes_do_padrao(f: &[Lida], m: usize, nomes: &mut Vec<String>) -> usize {
    let fundura = f[m].fundura;
    let mut k = m + 1;
    while k < f.len() && !(f[k].fundura == fundura && matches!(f[k].ficha, Ficha::Sinal('}' | ']')))
    {
        if let Ficha::Nome(nome) = &f[k].ficha {
            let depois = f.get(k + 1).map(|l| &l.ficha);
            let antes = &f[k - 1].ficha;
            if f[k].fundura == fundura + 1
                && matches!(depois, Some(Ficha::Sinal(',' | '}' | ']' | '=')))
                && *antes != Ficha::Sinal('=')
            {
                nomes.push(nome.clone());
            }
        }
        k += 1;
    }
    k + 1
}

/// Os declaradores de um `let`, `const` ou `var` que começam em `m`, até o fim
/// da instrução; devolve o índice depois dela.
fn nomes_declarados(f: &[Lida], mut m: usize, nomes: &mut Vec<String>) -> usize {
    loop {
        match f.get(m).map(|l| &l.ficha) {
            Some(Ficha::Nome(nome)) => {
                nomes.push(nome.clone());
                m += 1;
            }
            Some(Ficha::Sinal('{' | '[')) => m = nomes_do_padrao(f, m, nomes),
            _ => return m,
        }
        loop {
            match f.get(m) {
                None => return m,
                Some(l) if l.fundura == 0 && l.ficha == Ficha::Sinal(',') => {
                    m += 1;
                    break;
                }
                Some(l) if l.fundura == 0 && l.ficha == Ficha::Sinal(';') => return m + 1,
                Some(l)
                    if l.fundura == 0
                        && l.linha_nova_antes
                        && matches!(l.ficha, Ficha::Nome(_))
                        && fecha_expressao(&f[m - 1].ficha) =>
                {
                    return m;
                }
                _ => m += 1,
            }
        }
    }
}

/// Os nomes que um script clássico declara no escopo global: `function`
/// (também `async` e `function*`), `class`, `let`, `const` e `var` no nível de
/// cima, no começo de uma instrução. Dentro de uma IIFE, nada é global.
fn globais_declarados(js: &str) -> Result<Vec<String>, String> {
    let c: Vec<char> = js.chars().collect();
    let (f, _, (menor, fim)) = ler_fichas(&c, 0, false);
    // **A conta das chaves é a prova de que o leitor entendeu o arquivo.** Uma
    // expressão regular lida como divisão, ou uma cadeia mal fechada, a
    // desequilibra, e daí em diante ele perderia as declarações do nível de
    // cima sem reprovar nada.
    if menor < 0 || fim != 0 {
        return Err(format!(
            "a conta das chaves não fecha (a menor fundura é {menor}, e a do fim, {fim})"
        ));
    }
    let mut nomes = Vec::new();
    let mut k = 0;
    while k < f.len() {
        let palavra = match &f[k].ficha {
            Ficha::Nome(n) if f[k].fundura == 0 && comeca_instrucao(&f, k) => n.as_str(),
            _ => {
                k += 1;
                continue;
            }
        };
        let funcao_em = match palavra {
            "function" => Some(k),
            "async" if matches!(f.get(k + 1).map(|l| &l.ficha), Some(Ficha::Nome(n)) if n == "function") => {
                Some(k + 1)
            }
            _ => None,
        };
        if let Some(em) = funcao_em {
            let mut m = em + 1;
            if f.get(m).map(|l| &l.ficha) == Some(&Ficha::Sinal('*')) {
                m += 1;
            }
            if let Some(Ficha::Nome(nome)) = f.get(m).map(|l| &l.ficha) {
                nomes.push(nome.clone());
            }
            k = m + 1;
        } else if palavra == "class" {
            if let Some(Ficha::Nome(nome)) = f.get(k + 1).map(|l| &l.ficha) {
                nomes.push(nome.clone());
            }
            k += 2;
        } else if matches!(palavra, "let" | "const" | "var") {
            k = nomes_declarados(&f, k + 1, &mut nomes);
        } else {
            k += 1;
        }
    }
    Ok(nomes)
}

/// Os scripts clássicos de uma página, na ordem dela: `(nome, código)`. Os de
/// `type="module"` têm escopo próprio e ficam de fora.
fn scripts_da_pagina(pagina: &str) -> Vec<(String, String)> {
    let html = codigo_de(pagina, &ler(pagina));
    let mut scripts = Vec::new();
    let mut resto = html.as_str();
    let mut inline = 0;
    while let Some(abre) = resto.find("<script") {
        let depois = &resto[abre..];
        let fim_da_tag = depois.find('>').expect("uma <script> sem `>`");
        let tag = &depois[..fim_da_tag];
        let corpo_e_resto = &depois[fim_da_tag + 1..];
        let fecha = corpo_e_resto
            .find("</script>")
            .expect("uma <script> sem </script>");
        if !tag.contains("type=\"module\"") {
            match tag.split("src=\"").nth(1).and_then(|s| s.split('"').next()) {
                Some(src) => scripts.push((src.to_string(), ler(src))),
                None => {
                    inline += 1;
                    scripts.push((
                        format!("{pagina} (script {inline} no HTML)"),
                        corpo_e_resto[..fecha].to_string(),
                    ));
                }
            }
        }
        resto = &corpo_e_resto[fecha..];
    }
    scripts
}

#[test]
fn nenhum_nome_global_e_declarado_por_dois_scripts_da_mesma_pagina() {
    let mut repetidos: Vec<String> = Vec::new();
    let mut de_proposito_vistos: Vec<&str> = Vec::new();
    for pagina in ["index.html", "executor-de-mod.html"] {
        let scripts = scripts_da_pagina(pagina);
        assert!(
            !scripts.is_empty(),
            "{pagina} sem script nenhum: a leitura deste guarda quebrou"
        );
        let mut donos: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        let mut total = 0;
        for (nome, codigo) in &scripts {
            let mut deste = globais_declarados(codigo).unwrap_or_else(|erro| {
                panic!("o leitor do G10 não entendeu o {nome}: {erro}; consertar o leitor, e não o script")
            });
            deste.sort();
            deste.dedup();
            total += deste.len();
            for global in deste {
                donos.entry(global).or_default().push(nome.clone());
            }
        }
        if pagina == "index.html" {
            assert!(
                total > 100 && donos.contains_key("desenharCanais") && donos.contains_key("CASCA"),
                "o index.html declara só {total} globais, sem o `desenharCanais` ou o `CASCA`: a leitura deste guarda quebrou"
            );
        }
        for (global, scripts) in donos.into_iter().filter(|(_, s)| s.len() > 1) {
            match GLOBAIS_REPETIDOS_DE_PROPOSITO
                .iter()
                .find(|(nome, _)| *nome == global)
            {
                Some((nome, _)) => de_proposito_vistos.push(nome),
                None => repetidos.push(format!("{pagina}: `{global}` em {}", scripts.join(", "))),
            }
        }
    }
    assert!(
        repetidos.is_empty(),
        "dois scripts da mesma página declaram o mesmo nome global (o de depois toma o lugar do de antes, \
         ou derruba o próprio script):\n{}",
        repetidos.join("\n")
    );
    let velhos: Vec<&str> = GLOBAIS_REPETIDOS_DE_PROPOSITO
        .iter()
        .map(|(nome, _)| *nome)
        .filter(|nome| !de_proposito_vistos.contains(nome))
        .collect();
    assert!(
        velhos.is_empty(),
        "estes nomes estão na lista dos repetidos de propósito e não se repetem mais; saem dela: {velhos:?}"
    );
}

// ------------------------------------------------- a mesa de texto da 1.0

/// **No celular, responder e editar moram na folha da mensagem** — e são os
/// botões do desktop que ela aperta.
///
/// A fileira da mensagem não mostra botões no celular (um toque nela abre a
/// folha), então sem estas duas ações na folha a resposta e a edição não
/// existiriam ali. E quem decide se há o que oferecer continua sendo o
/// `tela-sessao.js` (`botaoDeResponder`, `botaoDeEditar`): a folha pergunta
/// pelo botão na fileira e o aperta. Uma segunda regra aqui — «é minha, então
/// edita» — ofereceria EDITAR num servidor que não conhece a edição.
///
/// O que se vê está na `bancada/mesa-de-texto.cjs` (o caso do celular).
#[test]
fn responder_e_editar_moram_na_folha_da_mensagem_e_apertam_o_botao_do_desktop() {
    let conversa = sem_comentarios_js(&ler("celular-conversa.js"));
    for (acao, botao) in [
        ("responder", "button[data-responder]"),
        ("editar", "button[data-editar]"),
    ] {
        let passa = format!(
            "{acao}: item.querySelector(\"{botao}\") ? () => item.querySelector(\"{botao}\")?.click() : null,"
        );
        assert!(
            conversa.contains(&passa),
            "a folha da mensagem não recebe o `{acao}` pelo botão do desktop (`{botao}`), \
             ou o recebe mesmo quando o desktop não o oferece"
        );
    }
    assert!(
        !conversa.contains("podeEditarMensagem") && !conversa.contains("mesaDeTextoNoServidor"),
        "o celular decide por conta própria se a mensagem pode ser editada: a regra é uma só, \
         e mora no tela-sessao.js"
    );

    let folhas = sem_comentarios_js(&ler("celular-folhas.js"));
    let folha = folhas
        .split("function folhaDaMensagem(")
        .nth(1)
        .and_then(|resto| resto.split("\n  }\n").next())
        .expect("`folhaDaMensagem` saiu do celular-folhas.js");
    for acao in [
        "if (responder) acoes.push({ texto: PALAVRAS.responder, dados: { acao: \"responder\" }, fazer: responder });",
        "if (editar) acoes.push({ texto: PALAVRAS.editarMinha, dados: { acao: \"editar\" }, fazer: editar });",
    ] {
        assert!(folha.contains(acao), "a folha da mensagem perdeu `{acao}`:\n{folha}");
    }
    // Os botões da fileira saem da vista no celular, e ficam no documento: é
    // neles que a folha aperta. `display: none` não os tira da árvore do DOM.
    let css = sem_comentarios_css(&ler("celular-sessao.css"));
    assert!(
        css.contains(
            ":root[data-casca=\"celular\"] #lista-mensagens .mensagem-acoes {\n  display: none;"
        ),
        "os botões de responder e editar da fileira aparecem no celular, ao lado da folha"
    );
    // E o modo de escrever tem saída sem teclado físico: o botão da faixa.
    let pagina = ler("index.html");
    assert!(
        pagina.contains("<button id=\"compor-modo-cancelar\""),
        "a faixa do modo de escrever não tem botão de cancelar: no celular não há Esc"
    );
    assert!(
        css.contains(
            ":root[data-casca=\"celular\"] .compor-modo-cancelar {\n  min-height: var(--cel-alvo);"
        ),
        "o cancelar da faixa não tem o tamanho de um alvo de dedo no celular"
    );
}

// ------------------------------------------------- a TELA do app de Android
//
// botao-tela-android: o botão TELA do celular aperta o COMPARTILHAR do desktop
// (`operador-vista`), e lá, no app de Android, o toque vai ao aviso do sistema
// pela ponte nativa (`CELULAR_NATIVO.mostrarTela`), e não à caixa de escolher
// telas do computador. Os guardas rodam o código de verdade no `node`, como
// os do `frontend.rs`: sem a ligação, ou com a frase errada para o aparelho,
// eles reprovam.

/// Roda `script` no `node` com `fonte` na entrada. Sem `node` fora do CI, o
/// guarda avisa e não roda (o mesmo acordo dos guardas do `frontend.rs`).
fn rodar_no_node(nome: &str, script: &str, fonte: &str) {
    use std::io::Write;
    let mut filho = match std::process::Command::new("node")
        .args(["-e", script])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(filho) => filho,
        Err(erro) if std::env::var_os("CI").is_none() => {
            eprintln!("sem `node` ({erro}): o guarda «{nome}» não rodou");
            return;
        }
        Err(erro) => panic!("o CI tem `node`, e ele não subiu: {erro}"),
    };
    filho
        .stdin
        .take()
        .expect("stdin")
        .write_all(fonte.as_bytes())
        .expect("a fonte ao node");
    let saida = filho.wait_with_output().expect("node");
    assert!(
        saida.status.success(),
        "{nome}:\n{}{}",
        String::from_utf8_lossy(&saida.stdout),
        String::from_utf8_lossy(&saida.stderr)
    );
}

/// O trecho de `fonte` que começa em `inicio` e vai até o primeiro `fim`
/// depois dele (o `fim` incluído).
fn trecho(arquivo: &str, fonte: &str, inicio: &str, fim: &str) -> String {
    let (_, resto) = fonte
        .split_once(inicio)
        .unwrap_or_else(|| panic!("{arquivo} não tem mais `{inicio}`"));
    let (corpo, _) = resto
        .split_once(fim)
        .unwrap_or_else(|| panic!("{arquivo}: `{inicio}` sem o fim `{fim:?}`"));
    format!("{inicio}{corpo}{fim}")
}

#[test]
fn no_app_de_android_o_compartilhar_pede_a_tela_ao_aviso_do_sistema() {
    let compartilhar = ler("camada-compartilhar.js");
    let chamada = ler("tela-chamada.js");
    let fonte = [
        trecho(
            "camada-compartilhar.js",
            &compartilhar,
            "let filaDeTela = Promise.resolve();",
            "\n}\n",
        ),
        trecho(
            "camada-compartilhar.js",
            &compartilhar,
            "const LIMITES_DA_TELA_DO_CELULAR = ",
            "\n}\n\n/** O que a caixa diz",
        )
        .replace("\n\n/** O que a caixa diz", "\n"),
        trecho(
            "camada-compartilhar.js",
            &compartilhar,
            "function porQueNaoHaTela() {",
            "\n}\n",
        ),
        trecho(
            "tela-chamada.js",
            &chamada,
            "$(\"operador-vista\").addEventListener(\"click\", async () => {",
            "\n});\n",
        ),
    ]
    .join("\n");
    let script = r#"
const fs = require("fs"), vm = require("vm");
const fonte = fs.readFileSync(0, "utf8");
const falhas = [];
const tique = () => new Promise((r) => setImmediate(r));
function montar(pode, resposta) {
  const reg = { pedidos: [], invokes: [], abriu: 0, atualizou: 0, ditas: [], pedindoDurante: null };
  const botao = {
    dataset: { modo: "compartilhar" }, attrs: {},
    setAttribute(k, v) { this.attrs[k] = String(v); },
    removeAttribute(k) { delete this.attrs[k]; },
    hasAttribute(k) { return k in this.attrs; },
    addEventListener(tipo, fn) { if (tipo === "click") this.clicar = fn; },
  };
  const ctx = vm.createContext({
    console, setImmediate,
    $: (id) => (id === "operador-vista" ? botao : null),
    document: { getElementById: (id) => (id === "operador-vista" ? botao : null) },
    CELULAR_NATIVO: pode === undefined ? undefined : {
      podeMostrarTela: pode,
      mostrarTela: (limites) => {
        reg.pedidos.push(limites);
        reg.pedindoDurante = botao.attrs["data-pedindo"] ?? null;
        return typeof resposta === "function" ? resposta() : resposta;
      },
    },
    invoke: async (cmd) => { reg.invokes.push(cmd); },
    abrirCompartilhar: async () => { reg.abriu++; },
    atualizarChamada: async () => { reg.atualizou++; },
    CASCA: { dizerFalhaDaTela: (frase) => reg.ditas.push(frase) },
    fraseDeErro: (falha) => "frase:" + falha,
    anunciar: (frase) => reg.ditas.push("anunciado:" + frase),
    esquecerAQuedaDaTela: () => {},
    permissaoDeTela: "NaoSeSabe",
    telaPeloNavegador: () => false,
  });
  vm.runInContext(fonte, ctx);
  if (typeof botao.clicar !== "function") throw new Error("o COMPARTILHAR não registrou o clique");
  return { reg, botao, ctx };
}
(async () => {
  // (a) Aceita no aviso: a tela vai à sala pelos limites do celular, sem caixa.
  {
    const { reg, botao } = montar(true, Promise.resolve(true));
    await botao.clicar(); await tique();
    const l = reg.pedidos[0];
    if (reg.pedidos.length !== 1) falhas.push("(a) o toque não pediu a tela ao Android: " + JSON.stringify(reg));
    else if (l.com_som !== true || l.altura_maxima !== 720 || l.quadros_maximos !== 30 || l.banda_bps !== null)
      falhas.push("(a) os limites da tela do celular mudaram: " + JSON.stringify(l));
    if (reg.abriu !== 0) falhas.push("(a) abriu a caixa de escolher telas do computador no celular");
    if (reg.pedindoDurante !== "sim") falhas.push("(a) o botão não disse que espera o aviso do Android");
    if ("data-pedindo" in botao.attrs) falhas.push("(a) o botão ficou esperando depois da resposta");
    if (reg.atualizou !== 1) falhas.push("(a) a chamada não se redesenhou depois da resposta");
    if (reg.ditas.length) falhas.push("(a) disse alguma coisa num caso que deu certo: " + reg.ditas);
  }
  // (b) Recusa no aviso: volta ao estado de antes, calado.
  {
    const { reg, botao } = montar(true, Promise.resolve(false));
    await botao.clicar(); await tique();
    if (reg.pedidos.length !== 1) falhas.push("(b) o toque não pediu a tela ao Android");
    if (reg.ditas.length) falhas.push("(b) a recusa da pessoa virou frase de erro: " + reg.ditas);
    if (reg.invokes.length || reg.abriu) falhas.push("(b) a recusa fez mais que voltar: " + JSON.stringify(reg));
    if ("data-pedindo" in botao.attrs) falhas.push("(b) o botão ficou esperando depois da recusa");
  }
  // (c) Falha de verdade: a frase do erro chega à casca.
  {
    const { reg, botao } = montar(true, () => Promise.reject("ScreenShareUnavailable"));
    await botao.clicar(); await tique();
    if (reg.ditas.join() !== "frase:ScreenShareUnavailable")
      falhas.push("(c) a falha não foi dita pela casca: " + JSON.stringify(reg.ditas));
    if ("data-pedindo" in botao.attrs) falhas.push("(c) o botão ficou esperando depois da falha");
  }
  // (d) No ar: o mesmo botão para, pelo caminho de sempre.
  {
    const { reg, botao } = montar(true, Promise.resolve(true));
    botao.dataset.modo = "parar";
    await botao.clicar(); await tique();
    if (reg.invokes.join() !== "parar_de_compartilhar" || reg.pedidos.length)
      falhas.push("(d) no ar, o toque não parou a tela: " + JSON.stringify(reg));
  }
  // (e) Dois toques com o aviso aberto: um pedido só.
  {
    let soltar;
    const { reg, botao } = montar(true, () => new Promise((r) => { soltar = r; }));
    const um = botao.clicar(), dois = botao.clicar();
    await tique();
    soltar(true);
    await Promise.all([um, dois]); await tique();
    if (reg.pedidos.length !== 1) falhas.push("(e) o segundo toque abriu outro aviso: " + reg.pedidos.length);
  }
  // (f) Sem a ponte que pode (computador, navegador, iPhone): a caixa de sempre.
  for (const pode of [undefined, false]) {
    const { reg, botao, ctx } = montar(pode, Promise.resolve(true));
    await botao.clicar(); await tique();
    if (reg.abriu !== 1 || reg.pedidos.length) falhas.push(`(f ${pode}) sem a ponte, não abriu a caixa de sempre`);
    if (!ctx.porQueNaoHaTela()) falhas.push(`(f ${pode}) sem a ponte, a falta de captura não é dita`);
  }
  // (g) No app de Android o COMPARTILHAR não fica apagado pela lista do computador.
  {
    const { ctx } = montar(true, Promise.resolve(true));
    if (ctx.porQueNaoHaTela() !== null) falhas.push("(g) no Android o botão sai marcado indisponível: " + ctx.porQueNaoHaTela());
  }
  if (falhas.length) { console.log(falhas.join("\n")); process.exit(1); }
})().catch((e) => { console.log(e.stack || e); process.exit(1); });
"#;
    let contexto = "const FRASES_DA_TELA_NO_NAVEGADOR = { palco: \"sem tela\" };\n";
    rodar_no_node(
        "o COMPARTILHAR do app de Android não pede a tela ao aviso do sistema como devia",
        script,
        &format!("{contexto}{fonte}"),
    );
}

#[test]
fn a_tela_do_celular_segue_o_compartilhar_e_para_pela_notificacao() {
    // O botão TELA do celular aperta o COMPARTILHAR e mostra o estado dele.
    let voz = sem_comentarios_js(&ler("celular-voz.js"));
    let botao = trecho(
        "celular-voz.js",
        &voz,
        "const tela = h(\"button\", {",
        "\n  }, ",
    );
    assert!(
        botao.contains("doDesktop(\"operador-vista\").click();"),
        "a TELA do celular não aperta o COMPARTILHAR do desktop:\n{botao}"
    );
    let desenho = trecho(
        "celular-voz.js",
        &voz,
        "function desenharTela() {",
        "\n  }\n",
    );
    for lido in [
        "vista.hasAttribute(\"data-pedindo\")",
        "vista.dataset.modo === \"parar\"",
        "PALAVRAS.pararTela",
        "PALAVRAS.telaEsperando",
        "tela.setAttribute(\"aria-pressed\", String(estado === \"no-ar\"));",
    ] {
        assert!(
            desenho.contains(lido),
            "a TELA do celular não desenha `{lido}`:\n{desenho}"
        );
    }
    assert!(
        voz.contains("attributeFilter: [\"data-pedindo\", \"data-modo\"]"),
        "a TELA não acompanha o aviso do Android abrindo e fechando"
    );
    assert!(
        voz.contains("CASCA.dizerFalhaDaTela = (frase) =>"),
        "a falha ao pedir a tela não passa no aviso do celular"
    );
    // A ponte diz que pode só no Android.
    let ponte = ler("ponte-celular.js");
    assert!(
        ponte.contains("podeMostrarTela: plataforma === \"android\","),
        "a ponte do celular não diz `podeMostrarTela` só no Android"
    );
    // O «Parar a tela» da notificação para a captura e avisa o Rust.
    let servico =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "celular/plugin/android/src/main/java/tech/datadev/seele/celular/ChamadaService.kt",
        ))
        .expect("ChamadaService.kt");
    assert!(
        servico.contains(
            "if (comTela) construtor.addAction(0, \"Parar a tela\", acao(TELA_PARAR, 3))"
        ),
        "a notificação não oferece «Parar a tela» com a tela no ar"
    );
    assert!(
        servico.contains("TELA_PARAR -> pararATelaPelaNotificacao()")
            && servico.contains("if (tinha) NativoDaTela.parou(\"notificacao\")"),
        "o «Parar a tela» da notificação não para a transmissão pelo Rust"
    );
}

#[test]
fn o_que_o_celular_nao_faz_diz_a_tela_certa_para_cada_aparelho() {
    let frases = ler("frases.js");
    let grupos = trecho(
        "frases.js",
        &frases,
        "gruposFora: (plataforma, podeMostrarTela) => Object.freeze([",
        "\n    ]),\n",
    );
    let fonte = format!(
        "const {}",
        grupos
            .replacen("gruposFora: ", "gruposFora = ", 1)
            .trim_end()
            .trim_end_matches(',')
    );
    let script = r#"
const fs = require("fs"), vm = require("vm");
const ctx = vm.createContext({});
vm.runInContext(fs.readFileSync(0, "utf8") + "\n;globalThis.grupos = gruposFora;", ctx);
const falhas = [];
const tela = (plataforma, pode) => ctx.grupos(plataforma, pode)
  .flatMap(([, itens]) => Object.values(itens))
  .find(([nome]) => /tela/i.test(nome));
const hospedar = (plataforma, pode) => ctx.grupos(plataforma, pode)
  .flatMap(([, itens]) => Object.values(itens))
  .some(([nome]) => nome === "Criar um servidor seu");
// O app de Android mostra a tela: ela não está entre o que o celular não faz.
if (tela("android", true)) falhas.push("no app de Android a tela aparece como o que o celular não faz: " + tela("android", true));
// O iPhone ainda não: a frase diz iPhone, e não promete versão.
const ios = tela("ios", false);
if (!ios || !/iPhone/.test(ios[1]) || /próxima versão/.test(ios[1]))
  falhas.push("no app do iPhone a frase da tela não diz o iPhone: " + JSON.stringify(ios));
// O navegador do celular não deixa.
const web = tela(undefined, false);
if (!web || !/navegador do celular/.test(web[1]))
  falhas.push("no navegador do celular a frase da tela não diz o navegador: " + JSON.stringify(web));
for (const [p, pode] of [["android", true], ["ios", false], [undefined, false]])
  if (!hospedar(p, pode)) falhas.push(`hospedar sumiu do que o celular não faz (${p})`);
if (falhas.length) { console.log(falhas.join("\n")); process.exit(1); }
"#;
    rodar_no_node(
        "«O que o celular não faz» não diz a tela certa para cada aparelho",
        script,
        &fonte,
    );
    let ajustes = ler("celular-ajustes.js");
    assert!(
        ajustes.contains("PALAVRAS.gruposFora(document.documentElement.dataset.nativo, globalThis.CELULAR_NATIVO?.podeMostrarTela === true)"),
        "os Ajustes do celular não dizem aos grupos o aparelho e se a ponte mostra a tela"
    );
}

/// As telas fora do servidor, no app nativo: o casco desenha de ponta a ponta,
/// e a barra do sistema (relógio, bateria) e a barra de gestos ficam por cima
/// da página. A tela inicial desenhava o logo, o «?», o «Entrar» e a engrenagem
/// debaixo do relógio (`release-abriu.png`, 2.0.7), e as telas de hospedar o
/// título no alto e o «Voltar» na barra de gestos. As de dentro do servidor, a
/// portaria, o convite, a espera, o fim e as folhas já leem `--cel-seguro-*`.
///
/// Cada uma destas tem, **só no app nativo** (`[data-nativo]`), uma regra fora
/// de `@media` que reserva o topo (`--cel-seguro-topo`) e o pé
/// (`--cel-seguro-pe`). No navegador do celular nada muda: lá a página vive
/// abaixo da barra do navegador, e o `env(safe-area-inset-*)` segue como era.
/// A tela inicial rola inteira, e por isso a faixa do topo é `sticky`: o que
/// rola passa por baixo dela, e não por baixo do relógio.
#[test]
fn as_telas_fora_do_servidor_respeitam_as_margens_do_sistema_no_app_nativo() {
    const NATIVO: &str = ":root[data-casca=\"celular\"][data-nativo]";
    const TELAS: &[&str] = &[
        "#tela-boot",
        "#tela-servidores",
        "#tela-preparar",
        "#tela-antes-de-hospedar",
    ];
    let regras: Vec<(String, String)> = da_casca("celular-", ".css")
        .into_iter()
        .flat_map(|(_, css)| blocos_com_contexto(&css))
        .filter(|(contexto, _)| contexto.is_empty())
        .flat_map(|(_, bloco)| {
            seletores(&bloco.preludio)
                .into_iter()
                .map(|s| {
                    (
                        s.split_whitespace().collect::<Vec<_>>().join(" "),
                        bloco.corpo.clone(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut falhas = Vec::new();
    for tela in TELAS {
        // A regra é da tela mesma, ou do pseudo-elemento dela, ou de um filho
        // direto: o que encosta na borda da tela.
        let dela: Vec<&(String, String)> = regras
            .iter()
            .filter(|(seletor, _)| {
                seletor
                    .strip_prefix(NATIVO)
                    .and_then(|resto| resto.trim_start().strip_prefix(tela))
                    .is_some_and(|resto| resto.is_empty() || resto.starts_with([':', ' ', '>']))
            })
            .collect();
        for margem in ["--cel-seguro-topo", "--cel-seguro-pe"] {
            if !dela.iter().any(|(_, corpo)| corpo.contains(margem)) {
                falhas.push(format!(
                    "{tela}: nenhuma regra de {NATIVO} reserva {margem} (as dela: {:?})",
                    dela.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>()
                ));
            }
        }
    }
    let faixa = regras.iter().find(|(seletor, corpo)| {
        seletor.starts_with(NATIVO)
            && seletor.contains("#tela-boot")
            && corpo.contains("--cel-seguro-topo")
            && corpo.contains("sticky")
    });
    if faixa.is_none() {
        falhas.push(
            "#tela-boot rola inteira, e a faixa do topo não fica parada (`sticky`): o que rola \
             passaria por baixo do relógio"
                .to_owned(),
        );
    }
    // As camadas de tela cheia (`fixed`, filhas do `<body>`): a caixa delas se
    // centra ou se estica na janela, e só fica entre as barras se a camada as
    // tirar do lugar dela. A borda transparente faz isso para todas de uma vez.
    const CAMADAS: &[&str] = &[
        "portaria",
        "porta",
        "servidores",
        "entrar-mais",
        "recorte",
        "perfil",
        "ficha-pessoa",
        "nomear",
        "ajuda",
        "compartilhar",
        "mods-aceite",
        "travessia",
        "refazer-tela",
        "maquina-aceite",
        "hospedando",
        "sair-da-espera",
        "outro-aparelho",
        "moderar",
        "cargos",
    ];
    let pagina = ler("index.html");
    let declara = |corpo: &str, propriedade: &str, margem: &str| {
        corpo.split(';').any(|d| {
            d.split_once(':')
                .is_some_and(|(nome, valor)| nome.trim() == propriedade && valor.contains(margem))
        })
    };
    for camada in CAMADAS {
        assert!(
            pagina.contains(&format!("id=\"{camada}\"")),
            "a camada #{camada} sumiu da página: tire-a da lista"
        );
        let seletor = format!("{NATIVO} #{camada}");
        let corpos: Vec<&str> = regras
            .iter()
            .filter(|(s, _)| *s == seletor)
            .map(|(_, c)| c.as_str())
            .collect();
        for (propriedade, margem) in [
            ("border-top", "--cel-seguro-topo"),
            ("border-bottom", "--cel-seguro-pe"),
        ] {
            if !corpos.iter().any(|c| declara(c, propriedade, margem)) {
                falhas.push(format!(
                    "#{camada}: a caixa se centra na janela inteira, e nenhuma regra de \
                     {NATIVO} tira {margem} dela ({propriedade})"
                ));
            }
        }
    }
    // As folhas de baixo: a mais alta para abaixo da barra do sistema.
    for (folha, propriedade) in [(".cel-folha", "max-height"), (".cel-folha-alta", "top")] {
        let seletor = format!("{NATIVO} {folha}");
        if !regras
            .iter()
            .any(|(s, c)| *s == seletor && declara(c, propriedade, "--cel-seguro-topo"))
        {
            falhas.push(format!(
                "{folha}: o {propriedade} dela não desconta a barra do sistema no app nativo"
            ));
        }
    }
    // CONFIGURAÇÕES (`#tela-server`): dentro do servidor mora abaixo do topo
    // da sessão (`--cel-ajustes-topo`), aberta do início é a tela inteira. O
    // recuo é o que a barra passa da borda dela, nos dois casos (relato do
    // dono, 2.0.7: o «‹ Ajustes» de CONTA debaixo do relógio do iPhone).
    let camada_de_ajustes = regras.iter().any(|(seletor, corpo)| {
        seletor == ":root[data-casca=\"celular\"] #tela-server"
            && declara(corpo, "padding", "--cel-seguro-topo")
            && declara(corpo, "padding", "--cel-ajustes-topo")
            && declara(corpo, "padding", "--cel-seguro-pe")
    });
    if !camada_de_ajustes {
        falhas.push(
            "#tela-server: aberta do início, a camada de AJUSTES não desconta as barras do \
             sistema (o recuo de `--cel-seguro-topo|pe` menos `--cel-ajustes-topo|pe`)"
                .to_owned(),
        );
    }
    assert!(
        falhas.is_empty(),
        "no app nativo, estas telas desenham debaixo da barra do sistema:\n{}",
        falhas.join("\n")
    );
}

/// A escolha de texto grande não pode ficar presa quando a pessoa volta
/// ao tamanho padrão. Rode o mesmo leitor do iOS com as duas notificações.
#[test]
fn a_escala_do_texto_volta_ao_padrao_sem_reabrir_o_celular() {
    let fonte = trecho(
        "celular-casca.js",
        &ler("celular-casca.js"),
        "function acompanharTextoDoSistema()",
        "acompanharTextoDoSistema();",
    );
    rodar_no_node(
        "tamanho de texto do iOS",
        r#"
const assert = require("node:assert/strict");
let tamanho = 17, mudou, voltou;
const valores = new Map();
const sonda = { style: {} };
const documento = {
  body: { append: elemento => assert.equal(elemento, sonda) },
  addEventListener: (evento, f) => { if (evento === "visibilitychange") voltou = f; },
};
require("node:vm").runInNewContext(require("fs").readFileSync(0, "utf8"), {
  h: () => sonda, document: documento,
  raiz: { style: { setProperty: (k,v) => valores.set(k,v), removeProperty: k => valores.delete(k) } },
  getComputedStyle: () => ({ fontSize: tamanho + "px" }),
  ResizeObserver: class { constructor(f) { mudou = f; } observe(e) { assert.equal(e, sonda); } },
});
const escala = () => Number(valores.get("--cel-escala") ?? 1);
assert.equal(escala(), 1);
tamanho = 42; mudou(); assert.equal(escala(), 2);
tamanho = 17; voltou(); assert.equal(escala(), 1);
tamanho = 22; voltou(); assert.equal(escala(), 22 / 17);
tamanho = 15; mudou(); assert.equal(escala(), 1);
"#,
        &fonte,
    );
}

/// Um tema pode trocar só uma cor. Todos os demais papéis da sessão, até
/// os apelidos, precisam vir da Frequência, sem contaminar o resto do app.
#[test]
fn o_tema_do_celular_preserva_a_paleta_original_e_devolve_o_ramal() {
    let dados = serde_json::json!({
        "api": trecho("base.js", &ler("base.js"), "const TEMA_DA_API = ", "\n});"),
        "js": ler("celular-ramal.js"),
        "css": sem_comentarios_css(&ler("celular-ramal.css")),
        "tokens": sem_comentarios_css(&ler("tokens.css")),
    });
    rodar_no_node(
        "paleta da sessão com tema",
        r##"
const assert = require("node:assert/strict");
const { api, js, css, tokens } = JSON.parse(require("fs").readFileSync(0, "utf8"));
const escritos = new Map();
const raiz = { dataset: { casca: "celular" }, style: { setProperty: (k,v) => escritos.set(k,v) } };
let observar, tema = false, leituras = 0;
const sessao = { dataset: {}, style: { getPropertyValue: k =>
  tema && k === "--seele-negro-absoluto" ? "#123456" : "" } };
const ctx = {
  document: { documentElement: raiz, getElementById: () => sessao, querySelector: () => null },
  matchMedia: () => ({ matches: true, addEventListener() {} }),
  CASCA: {},
  MutationObserver: class { constructor(f) { observar = f; } observe() {} },
  getComputedStyle(alvo) {
    assert.equal(alvo, raiz);
    assert.ok("lerFrequencia" in raiz.dataset);
    leituras++;
    return { getPropertyValue: nome => tokens.includes(nome + ":") ? "original:" + nome : "" };
  },
};
require("node:vm").runInNewContext(api + "\n" + js, ctx);
assert.equal(sessao.dataset.celMoldura, "ramal");
assert.equal(leituras, 0);
tema = true;
observar();
assert.equal(sessao.dataset.celMoldura, undefined);
assert.ok(!("lerFrequencia" in raiz.dataset));
const pares = [...css.matchAll(/(--seele-[\w-]+):\s*var\((--cel-frequencia-[\w-]+)\)/g)];
assert.equal(pares.length, escritos.size);
for (const [, nome, variavel] of pares) assert.equal(escritos.get(variavel), "original:" + nome);
assert.ok(pares.some(([, nome]) => nome === "--seele-bg"));
tema = false;
observar();
assert.equal(sessao.dataset.celMoldura, "ramal");
tema = true;
observar();
assert.equal(leituras, 1);
assert.equal(raiz.dataset.tema, "claro");
"##,
        &dados.to_string(),
    );
}
