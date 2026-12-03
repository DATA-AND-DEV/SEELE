//! A pele: cores, medidas e as faces embarcadas.
//!
//! **Compila nos dois sistemas, e fora do Windows ninguém a consome** — a janela
//! é `cfg(windows)`. O `allow` abaixo é para isso e só para isso.
//!
//! Poderia sumir junto com a janela, e não some de propósito: o teste que
//! compara estas cores com o `tokens.css` do produto é o que impede a primeira
//! tela do SEELE de ficar pintada com a cor de ontem, e ele precisa rodar onde a
//! bateria roda primeiro, que é o Mac. Um módulo que só existe no Windows é um
//! guarda que ninguém vê até o fim da corrida.
#![cfg_attr(not(windows), allow(dead_code))]
//!
//! Os valores vêm de `apps/seele-app/ui/tokens.css` e do desenho `Instalador
//! SEELE.dc.html`. Estão repetidos aqui e não lidos de lá de propósito: o CSS é
//! do produto e este binário não o lê em tempo nenhum — mas um teste compara os
//! dois, para a repetição não virar divergência.

/// Uma cor como o GDI a quer: `0x00BBGGRR`.
///
/// **Ao contrário do CSS e do `SetCtlColors`**, que falam em `RRGGBB`. Trocar a
/// ordem não dá erro nenhum: sai um azul onde devia sair laranja, e só quem olha
/// a tela descobre.
pub(crate) const fn cor(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

/// `--seele-negro-absoluto`: o fundo, o grafite azulado da Frequência (2.0).
pub(crate) const NEGRO: u32 = cor(0x17_18_1E);
/// `--seele-negro-painel`: a lombada, a barra de título e o rodapé.
pub(crate) const PAINEL: u32 = cor(0x20_21_27);
/// `--seele-linha`: a borda de 1px que separa as faixas.
pub(crate) const LINHA: u32 = cor(0x2F_30_39);
/// `--seele-linha-forte`: a borda de um campo, e a moldura da janela.
pub(crate) const LINHA_FORTE: u32 = cor(0x44_45_4F);
/// `--seele-osso`: texto corrido.
pub(crate) const OSSO: u32 = cor(0xF1_F0_F4);
/// `--seele-rotulo-painel`: rótulo miúdo, 9–10px, em caixa alta.
pub(crate) const ROTULO: u32 = cor(0xA0_9F_AD);
/// `--seele-laranja-nerv`: o acento, e o passo em que se está.
pub(crate) const LARANJA: u32 = cor(0xF47732);
// `--seele-fosforo` entra junto com o log do passo 03, e não antes: a bateria
// roda o clippy com `-D warnings`, e uma constante sem uso reprova o release.

/// A janela do desenho, em pixels de 96 dpi. Escalada pelo dpi da tela.
pub(crate) const LARGURA: i32 = 680;
/// Barra de título 32 + corpo 392 + rodapé 56.
pub(crate) const ALTURA: i32 = 480;
/// A barra de título própria — a que o NSIS não sabia desenhar.
pub(crate) const BARRA: i32 = 32;
/// A lombada, com a marca e o que o SEELE é.
pub(crate) const LOMBADA: i32 = 188;
/// O rodapé, com o passo escrito e os dois botões.
pub(crate) const RODAPE: i32 = 56;

/// As faces, embutidas no binário.
///
/// Carregadas na memória com `AddFontMemResourceEx` e nunca instaladas: quem
/// roda o instalador não fica com fonte nova no sistema, e quem cancela no
/// primeiro passo não deixa rastro nenhum. Ver `fontes/PROCEDENCIA.md`.
pub(crate) const SAIRA_700: &[u8] = include_bytes!("../fontes/saira-condensed-700.ttf");
/// A condensada de peso médio, para rótulo em caixa alta.
pub(crate) const SAIRA_500: &[u8] = include_bytes!("../fontes/saira-condensed-500.ttf");
/// A monoespaçada, para todo o resto — prosa, caminho, medida.
pub(crate) const PLEX_400: &[u8] = include_bytes!("../fontes/ibm-plex-mono-400.otf");

/// A marca, já desenhada, para a lombada: a Chama (ADR 0078), escrita por
/// `design/chama/gerar-icones.py` — ou só ela, por `empacotar/marca-do-instalador.py`,
/// que chama a mesma função.
pub(crate) const MARCA: &[u8] = include_bytes!("../../seele-app/marca-instalador.bmp");

#[cfg(test)]
mod testes {
    use super::{cor, LARANJA, LINHA, LINHA_FORTE, MARCA, NEGRO, OSSO, PAINEL, ROTULO};

    #[test]
    fn a_ordem_dos_canais_e_a_do_gdi_e_nao_a_do_css() {
        // O laranja do produto é `#F47732` (0.19): muito vermelho, médio verde,
        // pouco azul. No formato do GDI ele tem de sair com o vermelho no byte
        // baixo.
        //
        // Sem este teste, trocar a ordem é um defeito que compila, roda, e só
        // aparece para quem olha a tela — num azul onde devia haver laranja.
        assert_eq!(LARANJA, 0x00_32_77_F4);
        assert_eq!(cor(0xFF_00_00), 0x00_00_00_FF, "vermelho puro");
        assert_eq!(cor(0x00_00_FF), 0x00_FF_00_00, "azul puro");
        assert_eq!(NEGRO, 0x00_1E_18_17);
        assert_eq!(OSSO, 0x00_F4_F0_F1);
    }

    #[test]
    fn as_cores_daqui_sao_as_do_produto() {
        // A pele repete os tokens em vez de ler o CSS — este binário não lê CSS
        // em tempo nenhum. Repetição sem conferência é divergência esperando
        // acontecer: o produto muda de laranja e o instalador continua no
        // antigo, na única tela que aparece antes de o produto existir.
        let caminho =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../seele-app/ui/tokens.css");
        let Ok(css) = std::fs::read_to_string(&caminho) else {
            panic!("não li {}", caminho.display());
        };

        // O valor esperado sai das próprias constantes, de volta do `0x00BBGGRR`
        // do GDI para o `#RRGGBB` do CSS: uma lista à parte no teste seria uma
        // terceira cópia, e foi assim que a pele ficou na cor da 0.18 com a 0.19
        // já no `tokens.css` sem que este guarda dissesse nada da constante.
        let css_de = |gdi: u32| {
            format!(
                "#{:02X}{:02X}{:02X}",
                gdi & 0xFF,
                (gdi >> 8) & 0xFF,
                (gdi >> 16) & 0xFF
            )
        };
        for (nome, constante) in [
            ("--seele-negro-absoluto", NEGRO),
            ("--seele-negro-painel", PAINEL),
            ("--seele-linha", LINHA),
            ("--seele-linha-forte", LINHA_FORTE),
            ("--seele-osso", OSSO),
            ("--seele-rotulo-painel", ROTULO),
            ("--seele-laranja-nerv", LARANJA),
        ] {
            let valor = css_de(constante);
            let valor = valor.as_str();
            // A linha do token, e não uma busca por `nome: valor` grudados: o
            // `tokens.css` alinha os valores em coluna com vários espaços, e um
            // guarda preso ao espaçamento reprova quando alguém alinha a tabela.
            let declarada = css.lines().find(|linha| {
                linha
                    .trim_start()
                    .strip_prefix(nome)
                    .and_then(|resto| resto.trim_start().strip_prefix(':'))
                    .is_some_and(|resto| resto.trim_start().starts_with(valor))
            });
            assert!(
                declarada.is_some(),
                "o `tokens.css` não diz mais `{nome}: {valor}`.\n\
                 A pele do instalador copia esse valor, e as duas divergirem \
                 pinta a primeira tela do produto com a cor de ontem."
            );
        }
    }

    #[test]
    fn o_nsis_e_a_lombada_estao_na_mesma_cor() {
        // O instalador do Tauri (NSIS) pinta a janela com as cores do
        // `instalador.nsh`, e a lombada (`marca-instalador.bmp`) é a mesma
        // para ele e para esta janela. Sem conferência, o `.nsh` ficou na cor
        // da 0.18 até a 2.0, e a lombada num quadrado de outro painel.
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../seele-app");
        let Ok(nsh) = std::fs::read_to_string(raiz.join("instalador.nsh")) else {
            panic!("não li o instalador.nsh");
        };
        let rgb = |gdi: u32| ((gdi & 0xFF) << 16) | (gdi & 0xFF00) | ((gdi >> 16) & 0xFF);
        for (nome, constante) in [
            ("SEELE_NEGRO", NEGRO),
            ("SEELE_PAINEL", PAINEL),
            ("SEELE_LINHA", LINHA),
            ("SEELE_OSSO", OSSO),
            ("SEELE_ROTULO", ROTULO),
            ("SEELE_LARANJA", LARANJA),
        ] {
            let esperado = format!("0x{:06X}", rgb(constante));
            let declarada = nsh.lines().find_map(|linha| {
                let mut partes = linha.split_whitespace();
                (partes.next() == Some("!define") && partes.next() == Some(nome))
                    .then(|| partes.next().map(str::to_owned))
                    .flatten()
            });
            assert_eq!(
                declarada.as_deref(),
                Some(esperado.as_str()),
                "o `instalador.nsh` não define `{nome} {esperado}`, a cor da pele"
            );
        }

        // O primeiro pixel da lombada (24 bits, BGR), a partir do deslocamento
        // que o próprio cabeçalho diz.
        let Some(&[a, b, c, d]) = MARCA.get(10..14) else {
            panic!("o .bmp não tem cabeçalho");
        };
        let inicio = u32::from_le_bytes([a, b, c, d]) as usize;
        let Some(&[b, g, r]) = MARCA.get(inicio..inicio + 3) else {
            panic!("o .bmp não tem pixels");
        };
        assert_eq!(
            cor((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)),
            PAINEL,
            "o fundo da lombada não é o `PAINEL`: regere com design/chama/gerar-icones.py"
        );
    }
}
