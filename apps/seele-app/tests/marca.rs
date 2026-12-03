//! A marca, conferida em vez de combinada.
//!
//! `docs/marca.md` é normativo, e uma folha de marca que ninguém verifica dura
//! até o primeiro commit apressado. Estes testes travam as regras que dá para
//! ler num arquivo — as outras (uma forma por tela, área livre) continuam
//! dependendo de olho, e estão escritas lá.
//!
//! A marca já trocou três vezes, e cada troca reescreveu este arquivo do mesmo
//! jeito: onde a decisão sobreviveu, o teste ficou e o comentário conta a razão
//! nova; onde a decisão mudou, o teste foi reescrito para cobrar a propriedade
//! nova, com o que ele cobrava antes dito por extenso. Nenhum foi apagado.
//!
//! - O **ADR 0034** tirou o katakana `ゼーレ` e o plug, e pôs o símbolo de dois
//!   nós e uma ligação.
//! - A **1.2** pôs o mascote de pixel art no ícone de app, e deixou os dois nós
//!   no resto.
//! - O **ADR 0078** pôs a **Chama** em todo lugar: ícone de app, instalador,
//!   favicon, página instalada e a marca dentro da interface. A fonte dela é
//!   `design/chama/`, e `design/marca/` (dois nós) e `design/mascote/` saíram.

#![allow(clippy::expect_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("a raiz do workspace")
        .to_path_buf()
}

fn ler(relativo: &str) -> String {
    let caminho = raiz().join(relativo);
    std::fs::read_to_string(&caminho).unwrap_or_else(|_| panic!("não li {}", caminho.display()))
}

/// Todo SVG de `design/chama/`, achado em disco em vez de listado aqui.
///
/// Uma lista escrita à mão é uma lista que esquece o arquivo novo, e foi assim
/// que a marca velha andou meses com uma variação fora de conferência.
fn svgs_da_marca() -> Vec<String> {
    let pasta = raiz().join("design/chama");
    let mut achados: Vec<String> = std::fs::read_dir(&pasta)
        .unwrap_or_else(|_| panic!("não li {}", pasta.display()))
        .filter_map(|entrada| entrada.ok())
        .map(|entrada| entrada.file_name().to_string_lossy().into_owned())
        .filter(|nome| nome.ends_with(".svg"))
        .map(|nome| format!("design/chama/{nome}"))
        .collect();
    achados.sort();
    assert!(
        achados.len() >= 4,
        "design/chama/ só tem {} SVG; a folha lista a Chama, a das pupilas, a \
         muda e a assinatura",
        achados.len()
    );
    achados
}

/// O valor de um atributo numérico de um elemento já recortado.
fn atributo(elemento: &str, nome: &str, onde: &str) -> f64 {
    let marcador = format!(" {nome}=\"");
    let inicio = elemento
        .find(&marcador)
        .unwrap_or_else(|| panic!("{onde} não tem `{nome}`:\n{elemento}"))
        + marcador.len();
    let resto = &elemento[inicio..];
    let fim = resto
        .find('"')
        .unwrap_or_else(|| panic!("{onde} tem `{nome}` sem fechar"));
    resto[..fim]
        .parse()
        .unwrap_or_else(|_| panic!("{onde} tem `{nome}` que não é número: {}", &resto[..fim]))
}

/// Todos os elementos `<tag ...>` que satisfazem `filtro`.
fn elementos<'a>(svg: &'a str, tag: &str, filtro: impl Fn(&str) -> bool) -> Vec<&'a str> {
    let abertura = format!("<{tag} ");
    svg.match_indices(&abertura)
        .map(|(i, _)| {
            let resto = &svg[i..];
            let fim = resto.find('>').unwrap_or(resto.len());
            &resto[..fim]
        })
        .filter(|trecho| filtro(trecho))
        .collect()
}

/// O SVG sem o comentário de cabeçalho: é o desenho, que é o que se compara.
fn desenho(svg: &str) -> &str {
    svg.find("<svg").map_or(svg, |i| &svg[i..])
}

/// A palheta da Chama, a do pacote oficial do site (`scripts/gerar-icone-chama.mjs`).
const CHAMA: &str = "#E0560F";
const OLHO: &str = "#FFF8EF";
const PUPILA: &str = "#1C1410";
const GRAFITE: &str = "#14151B";
const NOME: &str = "#F3F1FF";

/// A geometria da Chama no quadro de 64, letra por letra a do site.
const COROA: &str = "d=\"M13.5 36C13 28 17.5 22 22 17c2.5-3 3.5-6 3-10 4.5 3 7 7.5 7.5 12C34 14 38 9.5 44 6c-1 5 0 9 2.5 13 3 4.5 5 10 4 17Z\"";
const CORPO: &str = "cx=\"32\" cy=\"42\" rx=\"20\" ry=\"18\"";
const SOLTO: &str = "transform=\"translate(32 32) scale(1.148) translate(-32 -33)\"";

#[test]
fn a_marca_servida_pelo_app_e_a_marca_de_design() {
    // Duas cópias de um arquivo é uma que vai ficar para trás. As do `ui/`
    // existem porque a CSP do app só aceita `'self'`, e o gerador é quem copia.
    //
    // Os nomes servidos ficaram de propósito com o ADR 0078: `marca-simbolo.svg`,
    // `marca-muda.svg` e `marca-assinatura.svg` são referenciados pela entrada,
    // pelo celular, pelo diagnóstico e pela trilha, e trocar o conteúdo sem
    // trocar o nome mantém todas essas referências valendo. O que mudou é de
    // onde vêm: antes de `design/marca/{simbolo,muda,assinatura}.svg`, os dois
    // nós; agora da Chama.
    for (origem, servida) in [
        (
            "design/chama/chama.svg",
            "apps/seele-app/ui/marca-simbolo.svg",
        ),
        (
            "design/chama/assinatura.svg",
            "apps/seele-app/ui/marca-assinatura.svg",
        ),
        (
            "design/chama/chama-muda.svg",
            "apps/seele-app/ui/marca-muda.svg",
        ),
    ] {
        assert_eq!(
            ler(origem),
            ler(servida),
            "{servida} divergiu de {origem}. Rode design/chama/gerar-icones.py."
        );
    }
}

#[test]
fn os_glifos_da_marca_estao_em_contorno() {
    // A regra sobreviveu às três trocas de marca; a razão dela mudou uma vez.
    //
    // A razão velha era o katakana: com `<text>`, `ゼーレ` virava a face japonesa
    // que o sistema tivesse. A razão de hoje vale para o alfabeto latino do
    // mesmo jeito: os SVGs da marca nunca são lidos dentro da página
    // (`marca-muda.svg` é favicon, `marca-simbolo.svg` e `marca-assinatura.svg`
    // entram por `<img>`), e documento isolado não alcança o `@font-face` de
    // `ui/fontes.css`. Um `font-family: "Inter Tight"` cairia na face de sistema.
    // Por isso a assinatura da Chama traz o nome em contorno.
    for arquivo in svgs_da_marca() {
        let svg = ler(&arquivo);
        assert!(
            !svg.contains("<text"),
            "{arquivo} desenha a marca como texto"
        );
        assert!(
            !svg.contains("font-family"),
            "{arquivo} depende de uma fonte instalada"
        );
    }
}

#[test]
fn a_marca_nunca_usa_o_vermelho_de_falha() {
    // Regra 4 da folha, e ela atravessou as três marcas: vermelho é estado de
    // falha, e a marca não pode significar erro.
    //
    // Antes o vermelho era escrito aqui, `#FF1A1A`. A Frequência mudou o valor
    // do token (o nome ficou), e um teste com o valor velho passaria com a marca
    // pintada do vermelho novo. Agora o valor é lido de `tokens.css`, e o velho
    // continua proibido junto.
    let tokens = ler("apps/seele-app/ui/tokens.css");
    let linha = tokens
        .lines()
        .find(|linha| linha.trim_start().starts_with("--seele-vermelho-alerta:"))
        .expect("tokens.css não define --seele-vermelho-alerta");
    let atual = linha
        .split('#')
        .nth(1)
        .map(|resto| format!("#{}", &resto[..6]).to_uppercase())
        .expect("--seele-vermelho-alerta não é hex");
    for arquivo in svgs_da_marca() {
        let svg = ler(&arquivo).to_uppercase();
        for vermelho in ["#FF1A1A", atual.as_str()] {
            assert!(
                !svg.contains(vermelho),
                "{arquivo} usa o vermelho de falha {vermelho}"
            );
        }
    }
}

#[test]
fn a_marca_so_usa_as_cores_da_chama() {
    // Aqui morava `a_marca_so_usa_cores_que_os_tokens_definem`, que cobrava que
    // todo SVG da marca usasse só quatro cores de `tokens.css` (laranja
    // `#F2521F`, negro `#050403`, osso `#EAE3CF`, osso apagado `#7A7061`), para
    // a folha de marca e os tokens não divergirem.
    //
    // O ADR 0078 desligou a marca dos tokens de propósito. A Chama é um desenho
    // com palheta própria — a do pacote oficial do site —, e o laranja dela
    // (`#E0560F`) não é o acento da interface (`--seele-laranja-nerv`): o acento
    // é cor de ação, foco e seleção, e muda com o tema; a Chama é a mesma em
    // todo lugar, inclusive no Dock, onde tema nenhum chega. O que continua
    // valendo é a intenção: uma lista fechada de cores, e nenhuma que apareça
    // num arquivo sem estar nela.
    let permitidas = [CHAMA, OLHO, PUPILA, GRAFITE, NOME];
    for arquivo in svgs_da_marca() {
        let svg = ler(&arquivo).to_uppercase();
        for achado in svg
            .match_indices('#')
            .map(|(i, _)| &svg[i..(i + 7).min(svg.len())])
        {
            assert!(
                permitidas.contains(&achado),
                "{arquivo} usa {achado}, que não é cor da Chama"
            );
        }
    }
    // E o gerador desenha com a mesma lista: é dele que saem os PNGs, que este
    // teste não sabe ler.
    let gerador = ler("design/chama/gerar-icones.py").to_uppercase();
    for cor in permitidas {
        assert!(
            gerador.contains(&format!("\"{cor}\"")),
            "o gerador não declara {cor}; os ícones podem ter saído de outra palheta"
        );
    }
}

#[test]
fn toda_variacao_carrega_a_geometria_da_chama() {
    // Aqui morava `toda_variacao_carrega_a_geometria_do_simbolo`, que cobrava as
    // três formas do símbolo de dois nós (o enlace `M34 34L62 62`, o nó cheio de
    // 24 e o nó vazio de 20) letra por letra em `simbolo.svg` e em cinco
    // variações. A intenção sobrevive inteira: uma marca com duas geometrias é
    // duas marcas.
    //
    // A geometria agora é a da Chama do site: a coroa (um caminho), o corpo
    // (uma elipse) e o enquadramento do «símbolo solto». Toda variação traz as
    // três letra por letra; o que cada faixa troca é o rosto.
    let chama = ler("design/chama/chama.svg");
    for forma in [COROA, CORPO, SOLTO] {
        assert!(
            chama.contains(forma),
            "chama.svg mudou de geometria: não achei `{forma}`. Se a mudança é \
             de propósito (o site mudou a Chama), este teste é que tem de mudar junto."
        );
    }
    for arquivo in svgs_da_marca() {
        let svg = ler(&arquivo);
        for forma in [COROA, CORPO, SOLTO] {
            assert!(
                svg.contains(forma),
                "{arquivo} não traz `{forma}` da Chama. Rode design/chama/gerar-icones.py."
            );
        }
    }
    // A assinatura leva a Chama inteira, rosto e tudo, e não uma cópia parecida.
    let grupo = |svg: &str| {
        let inicio = svg.find("<g ").expect("sem o grupo da Chama");
        let fim = svg[inicio..].find("</g>").expect("o grupo não fecha") + inicio;
        svg[inicio..fim].to_owned()
    };
    assert_eq!(
        grupo(&ler("design/chama/assinatura.svg")),
        grupo(&chama),
        "a Chama da assinatura não é a de chama.svg"
    );
}

#[test]
fn o_favicon_e_a_forma_muda() {
    // A aba do navegador desenha 16 px e nada mais, e a folha manda trocar de
    // forma em vez de reduzir. Com os dois nós a razão era o traço (0,67 px a
    // 16 px); com a Chama é o rosto: um olho de 2 px é sujeira na aba. A forma
    // muda é a silhueta, e o favicon é ela.
    let pagina = ler("apps/seele-app/ui/index.html");
    let icone = pagina
        .lines()
        .find(|linha| linha.contains("rel=\"icon\""))
        .expect("a página não declara favicon");
    assert!(
        icone.contains("marca-muda.svg"),
        "o favicon não é a forma muda: {icone}"
    );
    let muda = ler("apps/seele-app/ui/marca-muda.svg").to_uppercase();
    for cor in [OLHO, PUPILA] {
        assert!(
            !muda.contains(cor),
            "a forma muda tem rosto ({cor}); a 16 px ele vira sujeira"
        );
    }
}

#[test]
fn cada_faixa_de_icone_aguenta_os_pixeis_dela() {
    // Aqui morava a conta do símbolo de dois nós: em cada faixa
    // (`icone-app-128.svg` a partir de 48 px, `icone-app-16.svg` abaixo), e no
    // menor tamanho que ela serve, o traço tinha de valer 1 px inteiro e o furo
    // do nó vazio 2 px, com massas iguais entre os dois nós; e um caminho só,
    // de um traço só, para o nome não voltar para dentro do ícone. Antes dela,
    // eram quatro faixas do plug.
    //
    // A Chama não tem traço, e o que some quando ela encolhe é o rosto. A
    // intenção é a mesma — reprovar a redução que faz o ícone desaparecer — e a
    // conta agora é do rosto, nas três faixas do site:
    //
    // - **completo**, de 48 px para cima: o brilho do olho, o menor detalhe,
    //   tem de valer pelo menos 1 px de diâmetro a 48;
    // - **pontos**, de 17 a 32 px: as pupilas sozinhas têm de valer pelo menos
    //   4 px de diâmetro a 32 e deixar pelo menos 2 px de corpo entre elas —
    //   abaixo disso os dois olhos viram uma mancha só;
    // - **nenhum**, até 16 px: a silhueta, coroa e corpo, e nada mais.
    //
    // Continua valendo, e é o resto das marcas velhas que sobreviveu: no ícone o
    // nome não entra em tamanho nenhum.
    let escala = 1.148; // o «símbolo solto»: a Chama de 54 de altura no quadro de 64
    let px = |unidades: f64, lado: f64| unidades * escala * lado / 64.0;

    let completo = desenho(&ler("design/chama/chama.svg")).to_owned();
    let brilhos = elementos(&completo, "circle", |c| c.contains(OLHO));
    assert_eq!(
        brilhos.len(),
        2,
        "a Chama completa tem {} brilhos",
        brilhos.len()
    );
    for brilho in brilhos {
        let r = atributo(brilho, "r", "chama.svg");
        assert!(
            px(2.0 * r, 48.0) >= 1.0,
            "a 48 px o brilho do olho vale {:.2} px; abaixo de 1 ele some",
            px(2.0 * r, 48.0)
        );
    }

    let pontos = desenho(&ler("design/chama/chama-pontos.svg")).to_owned();
    assert!(
        !pontos.to_uppercase().contains(OLHO),
        "a Chama das pupilas ainda tem esclera ou brilho, que a 32 px são cinza"
    );
    let pupilas = elementos(&pontos, "circle", |c| c.contains(PUPILA));
    assert_eq!(
        pupilas.len(),
        2,
        "a Chama das pupilas tem {} pupilas",
        pupilas.len()
    );
    let (a, b) = (pupilas[0], pupilas[1]);
    let (ra, rb) = (
        atributo(a, "r", "chama-pontos.svg"),
        atributo(b, "r", "chama-pontos.svg"),
    );
    let vao = (atributo(b, "cx", "chama-pontos.svg") - atributo(a, "cx", "chama-pontos.svg")).abs()
        - ra
        - rb;
    assert!(
        px(2.0 * ra.min(rb), 32.0) >= 4.0,
        "a 32 px a pupila vale {:.2} px; abaixo de 4 a Chama fica cega",
        px(2.0 * ra.min(rb), 32.0)
    );
    assert!(
        px(vao, 32.0) >= 2.0,
        "a 32 px sobram {:.2} px entre as pupilas; abaixo de 2 os olhos viram um",
        px(vao, 32.0)
    );

    let muda = desenho(&ler("design/chama/chama-muda.svg")).to_owned();
    assert_eq!(
        muda.matches("<path").count()
            + muda.matches("<ellipse").count()
            + muda.matches("<circle").count(),
        2,
        "a forma muda é coroa e corpo, e nada mais"
    );

    // O gerador escolhe a faixa pelo tamanho com os mesmos cortes.
    let gerador = ler("design/chama/gerar-icones.py");
    assert!(
        gerador.contains("\"nenhum\" if px <= 16 else \"pontos\" if px <= 32 else \"completo\""),
        "o gerador não escolhe o rosto pelos cortes de 16 e 32 px"
    );

    for arquivo in svgs_da_marca() {
        if arquivo.ends_with("assinatura.svg") {
            continue;
        }
        let svg = ler(&arquivo);
        assert!(
            !svg.contains(NOME),
            "{arquivo} traz a tinta do nome; o nome não entra no ícone"
        );
    }
}

#[test]
fn os_icones_de_windows_e_linux_sao_png_de_32_bits() {
    // Desde a 1.2 o ícone de Windows e Linux vai sozinho, de fundo transparente,
    // e o do macOS sobre uma placa em superelipse. Com o ADR 0078 quem vai é a
    // Chama, e a placa do macOS passou de negra a grafite (a do site).
    // O que dá para conferir daqui sem um decodificador é o formato — assinatura
    // de PNG e tipo de cor 6 (RGBA) no byte 25, que é o que o gerador escreve
    // e o que o `.ico` embute. A garantia de pixel — os cantos transparentes, os
    // dois olhos a 32 px e a silhueta sem rosto a 16 — é do `conferir()` de
    // `design/chama/gerar-icones.py`, que reprova antes de dar o trabalho por
    // pronto. (Na 1.2 o mesmo `conferir()` exigia a grade do mascote pixel a
    // pixel a 32 px; antes, com o símbolo, ele nasceu de uma falha do
    // `qlmanage`: tamanho certo, arte num canto, branco no resto.)
    for arquivo in ["32x32.png", "128x128.png", "128x128@2x.png", "icon.png"] {
        let png = std::fs::read(raiz().join("apps/seele-app/icons").join(arquivo))
            .unwrap_or_else(|_| panic!("não li o ícone {arquivo}"));
        assert_eq!(&png[0..4], b"\x89PNG", "{arquivo} não é um PNG");
        assert_eq!(
            png[25], 6,
            "{arquivo} não é RGBA: não é o que o gerador escreve"
        );
    }
}

#[test]
fn o_ico_do_windows_traz_todos_os_tamanhos() {
    // Foi um `.ico` faltando que quebrou o release do Windows uma vez. Este
    // confere que ele existe **e** que não é um arquivo de um tamanho só, que é
    // como um ícone fica serrilhado na barra de tarefas.
    let ico = std::fs::read(raiz().join("apps/seele-app/icons/icon.ico")).expect("icon.ico");
    assert_eq!(&ico[0..4], &[0, 0, 1, 0], "não é um .ico");

    let imagens = u16::from_le_bytes([ico[4], ico[5]]);
    assert!(
        imagens >= 6,
        "o .ico traz só {imagens} tamanho(s); a barra de tarefas e o instalador pedem mais"
    );
}
