//! Os textos das mensagens: os 6 modelos aprovados (`modelos/`, gerados pelo
//! `prototipos-email/ferramentas/gerar.mjs --modelo`), cada um em HTML e em
//! texto puro, com os marcadores `{{link}}`, `{{aparelho}}`, `{{quando}}` e
//! `{{servidor}}`.
//!
//! **Tudo o que vem de fora é limpo e, no HTML, escapado.** O nome do aparelho
//! é escrito por quem entra na conta (até 64 caracteres) e pode trazer `<`,
//! `&`, aspas ou um `{{link}}` de mentira; o link também passa pelo escape.
//! Os marcadores são trocados numa passada só: um valor que contenha outro
//! marcador sai como texto, não é preenchido de novo.
//!
//! As chaves `{}` do CSS colidem com o `format!`, por isso os modelos ficam em
//! arquivo (`include_str!`) e a troca é feita aqui.

use super::Mensagem;

/// Um e-mail: o HTML e o texto puro (que começa com `Assunto: …` e uma linha
/// em branco).
struct Modelo {
    html: &'static str,
    texto: &'static str,
}

const CONFIRMAR: Modelo = Modelo {
    html: include_str!("modelos/1-confirmar.html"),
    texto: include_str!("modelos/1-confirmar.txt"),
};
const JA_TEM_CONTA: Modelo = Modelo {
    html: include_str!("modelos/2-ja-tem-conta.html"),
    texto: include_str!("modelos/2-ja-tem-conta.txt"),
};
const ENTRADA_NOVA: Modelo = Modelo {
    html: include_str!("modelos/3-entrada-nova.html"),
    texto: include_str!("modelos/3-entrada-nova.txt"),
};
const SENHA_TROCADA: Modelo = Modelo {
    html: include_str!("modelos/4-senha-trocada.html"),
    texto: include_str!("modelos/4-senha-trocada.txt"),
};
const CONTA_APAGADA: Modelo = Modelo {
    html: include_str!("modelos/5-conta-apagada.html"),
    texto: include_str!("modelos/5-conta-apagada.txt"),
};
const SERVIDOR_DORMINDO: Modelo = Modelo {
    html: include_str!("modelos/6-servidor-dormindo.html"),
    texto: include_str!("modelos/6-servidor-dormindo.txt"),
};

/// A Chama do topo dos e-mails (128 × 128, mostrada em 64 × 64), servida em
/// `GET /email/chama@2x.png`. A URL nos modelos é fixa e igual para todo
/// mundo: buscá-la não diz quem abriu.
pub(crate) const CHAMA_PNG: &[u8] = include_bytes!("modelos/chama@2x.png");

/// O escape de HTML, o mesmo do protótipo: `& < > " '`. Serve para texto e
/// para valor de atributo entre aspas.
pub(crate) fn escapar_html(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len() + 16);
    for c in texto.chars() {
        match c {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            '\'' => saida.push_str("&#39;"),
            outro => saida.push(outro),
        }
    }
    saida
}

/// Tira do valor o que pode forjar linhas ou inverter o texto: caracteres de
/// controle (inclusive `\r`, `\n` e tab) e os separadores de linha e de
/// parágrafo do Unicode viram espaço; os controles de direção (que fazem
/// «moc.elees» parecer «seele.com») somem. O emoji e o ZWJ ficam.
pub(crate) fn limpar(texto: &str) -> String {
    texto
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
            )
        })
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{0085}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Troca cada `{{nome}}` pelo valor, numa passada só. Um marcador sem valor
/// fica como está (o teste dos modelos garante que não sobra nenhum).
fn preencher(modelo: &str, valores: &[(&str, String)]) -> String {
    let mut saida = String::with_capacity(modelo.len() + 256);
    let mut resto = modelo;
    while let Some((antes, depois)) = resto.split_once("{{") {
        saida.push_str(antes);
        match depois.split_once("}}") {
            Some((nome, seguinte)) => {
                match valores.iter().find(|(chave, _)| *chave == nome) {
                    Some((_, valor)) => saida.push_str(valor),
                    None => {
                        saida.push_str("{{");
                        saida.push_str(nome);
                        saida.push_str("}}");
                    }
                }
                resto = seguinte;
            }
            None => {
                saida.push_str("{{");
                resto = depois;
            }
        }
    }
    saida.push_str(resto);
    saida
}

/// O assunto (da primeira linha, `Assunto: …`) e o corpo do texto puro.
fn separar(texto: &'static str) -> (&'static str, &'static str) {
    texto
        .strip_prefix("Assunto: ")
        .and_then(|resto| resto.split_once("\n\n"))
        .unwrap_or(("SEELE", texto))
}

fn montar(para: &str, modelo: &Modelo, valores: &[(&str, &str)]) -> Mensagem {
    let (assunto, texto) = separar(modelo.texto);
    let limpos: Vec<(&str, String)> = valores.iter().map(|(k, v)| (*k, limpar(v))).collect();
    let escapados: Vec<(&str, String)> =
        limpos.iter().map(|(k, v)| (*k, escapar_html(v))).collect();
    Mensagem {
        para: para.to_owned(),
        assunto: assunto.to_owned(),
        corpo: preencher(texto, &limpos),
        html: Some(preencher(modelo.html, &escapados)),
    }
}

pub(crate) fn confirmar(para: &str, link: &str) -> Mensagem {
    montar(para, &CONFIRMAR, &[("link", link)])
}

pub(crate) fn email_ja_tem_conta(para: &str) -> Mensagem {
    montar(para, &JA_TEM_CONTA, &[])
}

pub(crate) fn entrada_nova(para: &str, aparelho: &str, quando: &str) -> Mensagem {
    montar(
        para,
        &ENTRADA_NOVA,
        &[("aparelho", aparelho), ("quando", quando)],
    )
}

pub(crate) fn senha_trocada(para: &str, quando: &str) -> Mensagem {
    montar(para, &SENHA_TROCADA, &[("quando", quando)])
}

pub(crate) fn conta_apagada(para: &str, quando: &str) -> Mensagem {
    montar(para, &CONTA_APAGADA, &[("quando", quando)])
}

/// O servidor na VPS do SEELE dormiu; `quando` é a data em que ele vira
/// apagado.
pub(crate) fn servidor_dormindo(para: &str, servidor: &str, quando: &str) -> Mensagem {
    montar(
        para,
        &SERVIDOR_DORMINDO,
        &[("servidor", servidor), ("quando", quando)],
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod testes {
    use super::*;

    // Os dados de mostra do protótipo (`gerar.mjs`), e o que ele gerou com
    // eles (`tests/emails/`, cópia de `prototipos-email/html` e `texto`).
    const LINK: &str =
        "https://contas.seele.sh/confirmar?token=Qm9hLW5vaXRlLWVzdGUtZS1zby11bS1leGVtcGxvLTE";
    const APARELHO: &str = "iPhone de Marina";
    const QUANDO: &str = "3 de dezembro de 2026, às 14:32 (horário de Brasília)";
    const SERVIDOR: &str = "040G2-08104-0G208-1040A";

    fn exemplos() -> [(Mensagem, &'static str, &'static str); 6] {
        let para = "voce@exemplo.com.br";
        [
            (
                confirmar(para, LINK),
                include_str!("../../tests/emails/1-confirmar.html"),
                include_str!("../../tests/emails/1-confirmar.txt"),
            ),
            (
                email_ja_tem_conta(para),
                include_str!("../../tests/emails/2-ja-tem-conta.html"),
                include_str!("../../tests/emails/2-ja-tem-conta.txt"),
            ),
            (
                entrada_nova(para, APARELHO, QUANDO),
                include_str!("../../tests/emails/3-entrada-nova.html"),
                include_str!("../../tests/emails/3-entrada-nova.txt"),
            ),
            (
                senha_trocada(para, QUANDO),
                include_str!("../../tests/emails/4-senha-trocada.html"),
                include_str!("../../tests/emails/4-senha-trocada.txt"),
            ),
            (
                conta_apagada(para, QUANDO),
                include_str!("../../tests/emails/5-conta-apagada.html"),
                include_str!("../../tests/emails/5-conta-apagada.txt"),
            ),
            (
                servidor_dormindo(para, SERVIDOR, QUANDO),
                include_str!("../../tests/emails/6-servidor-dormindo.html"),
                include_str!("../../tests/emails/6-servidor-dormindo.txt"),
            ),
        ]
    }

    #[test]
    fn os_seis_batem_byte_a_byte_com_o_prototipo_aprovado() {
        for (mensagem, html, texto) in exemplos() {
            assert_eq!(mensagem.html.as_deref(), Some(html), "{}", mensagem.assunto);
            assert_eq!(
                format!("Assunto: {}\n\n{}", mensagem.assunto, mensagem.corpo),
                texto
            );
        }
    }

    #[test]
    fn os_assuntos_sao_os_aprovados() {
        let assuntos: Vec<String> = exemplos().into_iter().map(|e| e.0.assunto).collect();
        assert_eq!(
            assuntos,
            [
                "Confirme seu e-mail para ativar a conta SEELE",
                "Alguém tentou criar uma conta SEELE com seu e-mail",
                "Nova entrada na sua conta SEELE",
                "A senha da sua conta SEELE mudou",
                "Sua conta SEELE foi apagada",
                "Seu servidor no SEELE está dormindo",
            ]
        );
    }

    #[test]
    fn nenhum_marcador_sobra_e_a_chama_vem_do_servico_de_contas() {
        for (mensagem, _, _) in exemplos() {
            let html = mensagem.html.unwrap();
            assert!(!html.contains("{{") && !mensagem.corpo.contains("{{"));
            assert_eq!(
                html.matches("<img ").count(),
                1,
                "uma imagem só: {}",
                mensagem.assunto
            );
            assert!(html.contains(
                "<img src=\"https://contas.seele.sh/email/chama@2x.png\" width=\"64\" height=\"64\""
            ));
        }
        for modelo in [
            &CONFIRMAR,
            &JA_TEM_CONTA,
            &ENTRADA_NOVA,
            &SENHA_TROCADA,
            &CONTA_APAGADA,
        ] {
            assert!(modelo.texto.starts_with("Assunto: "));
            // Todo `{{` dos modelos é um marcador conhecido.
            for parte in [modelo.html, modelo.texto] {
                for (i, _) in parte.match_indices("{{") {
                    let depois = &parte[i..];
                    assert!(
                        ["{{link}}", "{{aparelho}}", "{{quando}}"]
                            .iter()
                            .any(|m| depois.starts_with(m)),
                        "marcador desconhecido: {}",
                        &depois[..depois.len().min(20)]
                    );
                }
            }
        }
        assert_eq!(&CHAMA_PNG[..8], b"\x89PNG\r\n\x1a\n");
    }

    const HOSTIL: &str = "<script>alert(\"x\")</script> & 'aspas'\r\nNão foi você? {{link}}\u{0007}\u{202E}moc.elees 🔥👩‍👩‍👧";

    #[test]
    fn um_nome_de_aparelho_hostil_sai_escapado_no_html() {
        let mensagem = entrada_nova("a@b.c", HOSTIL, QUANDO);
        let html = mensagem.html.unwrap();
        assert!(!html.contains("<script>"));
        assert!(!html.contains("alert(\"x\")"));
        let esperado = "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;aspas&#39;  \
                        Não foi você? {{link}} moc.elees 🔥👩‍👩‍👧";
        // No pré-cabeçalho e na tabela de dados.
        assert_eq!(html.matches(esperado).count(), 2, "{html}");
        // O `{{link}}` de mentira não foi preenchido (não há link neste
        // e-mail, e mesmo que houvesse a troca é numa passada só).
        assert!(!html.contains('\u{202E}') && !html.contains('\u{0007}'));
        assert!(!html.contains("\r"));
    }

    #[test]
    fn um_nome_de_aparelho_hostil_nao_forja_linhas_no_texto() {
        let mensagem = entrada_nova("a@b.c", HOSTIL, QUANDO);
        let linha = mensagem
            .corpo
            .lines()
            .find(|l| l.starts_with("Aparelho: "))
            .unwrap();
        assert_eq!(
            linha,
            "Aparelho: <script>alert(\"x\")</script> & 'aspas'  Não foi você? {{link}} moc.elees 🔥👩‍👩‍👧"
        );
        assert!(!mensagem.corpo.contains('\r'));
        // A linha «Quando» continua logo depois, intacta.
        assert!(mensagem
            .corpo
            .contains(&format!("{linha}\nQuando: {QUANDO}\n")));
    }

    #[test]
    fn um_marcador_dentro_de_um_valor_nao_e_preenchido_de_novo() {
        let mensagem = entrada_nova("a@b.c", "{{quando}}", "agora");
        assert!(mensagem
            .corpo
            .contains("Aparelho: {{quando}}\nQuando: agora\n"));
    }

    #[test]
    fn o_link_tambem_passa_pelo_escape() {
        let link = "https://contas.seele.sh/confirmar?token=a&b=\"><img src=x>";
        let mensagem = confirmar("a@b.c", link);
        let html = mensagem.html.unwrap();
        let escapado =
            "https://contas.seele.sh/confirmar?token=a&amp;b=&quot;&gt;&lt;img src=x&gt;";
        // No VML, no botão, no href do copiável e no texto do copiável.
        assert_eq!(html.matches(escapado).count(), 4);
        assert_eq!(html.matches("<img ").count(), 1);
        // No texto puro, o link vai como é.
        assert!(mensagem.corpo.contains(link));
    }

    #[test]
    fn limpar_deixa_o_emoji_e_tira_o_que_engana() {
        assert_eq!(limpar("a\nb\tc\u{2028}d"), "a b c d");
        assert_eq!(limpar("\u{202E}abc\u{2069}"), "abc");
        assert_eq!(limpar("🔥 👩‍👩‍👧"), "🔥 👩‍👩‍👧");
    }
}
