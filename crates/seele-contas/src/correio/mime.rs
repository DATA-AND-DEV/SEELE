//! A mensagem no formato da internet (RFC 5322 e MIME, RFC 2045 a 2047).
//!
//! Cabeçalhos só em ASCII: o assunto em UTF-8 vai em palavras codificadas do
//! RFC 2047, e cada parte do corpo em quoted-printable (linhas de no máximo 76
//! caracteres, bem abaixo do teto de 998 bytes do RFC 5322). Com HTML, o corpo
//! é `multipart/alternative`: o texto puro primeiro, o HTML depois (o leitor
//! mostra a última parte que souber mostrar).
//!
//! Sem `List-Unsubscribe` de propósito: são avisos da conta, não lista.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

use super::Mensagem;

/// O nome de exibição no `From`.
pub(crate) const NOME_DO_REMETENTE: &str = "SEELE";
/// O remetente quando ninguém disse outro (o modo registrar sem
/// `--smtp-remetente`).
pub(crate) const REMETENTE_PADRAO: &str = "contas@seele.sh";
/// Para onde vão as respostas: o endereço que o site já usa.
pub(crate) const RESPONDER_PARA_PADRAO: &str = "contact@seele.sh";

/// Quem assina as mensagens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cabecalhos {
    /// O endereço do remetente (sai como `SEELE <endereço>`).
    pub(crate) remetente: String,
    /// O `Reply-To`, se houver.
    pub(crate) responder_para: Option<String>,
}

impl Default for Cabecalhos {
    fn default() -> Self {
        Cabecalhos {
            remetente: REMETENTE_PADRAO.to_owned(),
            responder_para: Some(RESPONDER_PARA_PADRAO.to_owned()),
        }
    }
}

/// Um endereço que pode ir dentro de `Nome <endereço>` sem virar outro
/// cabeçalho nem outro endereço: um `@`, nada de espaço, controle, `<>`,
/// aspas, vírgula ou ponto e vírgula.
pub(crate) fn endereco_valido(endereco: &str) -> bool {
    !endereco.is_empty()
        && endereco.len() <= 254
        && endereco.contains('@')
        && !endereco
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\"',;()[]\\".contains(c))
}

impl Cabecalhos {
    /// Confere os dois endereços.
    pub(crate) fn novos(remetente: &str, responder_para: Option<&str>) -> Result<Self, String> {
        if !endereco_valido(remetente) {
            return Err(format!("remetente inválido: {remetente:?}"));
        }
        if let Some(resposta) = responder_para {
            if !endereco_valido(resposta) {
                return Err(format!("endereço de resposta inválido: {resposta:?}"));
            }
        }
        Ok(Cabecalhos {
            remetente: remetente.to_owned(),
            responder_para: responder_para.map(str::to_owned),
        })
    }

    /// O domínio do remetente (para o `Message-ID` e o `EHLO`).
    pub(crate) fn dominio(&self) -> &str {
        self.remetente
            .rsplit_once('@')
            .map_or("localhost", |(_, dominio)| dominio)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sem_quebra(texto: &str) -> bool {
    !texto.contains(['\r', '\n'])
}

/// Monta a mensagem inteira, com CRLF. `segundos` é a hora do cabeçalho
/// `Date`; `aleatorio` dá os 32 bytes do `Message-ID` e da fronteira MIME.
pub(crate) fn montar(
    cabecalhos: &Cabecalhos,
    mensagem: &Mensagem,
    segundos: u64,
    aleatorio: [u8; 32],
) -> Result<String, String> {
    if !sem_quebra(&mensagem.para) || !sem_quebra(&mensagem.assunto) {
        return Err("destinatário ou assunto com quebra de linha".to_owned());
    }
    let (id, fronteira) = aleatorio.split_at(16);
    let mut saida = String::with_capacity(
        mensagem.corpo.len() * 2 + mensagem.html.as_ref().map_or(0, |h| h.len() * 2) + 1024,
    );
    let mut cabecalho = |nome: &str, valor: &str| {
        saida.push_str(nome);
        saida.push_str(": ");
        saida.push_str(valor);
        saida.push_str("\r\n");
    };
    cabecalho("Date", &super::data_rfc5322(segundos));
    cabecalho(
        "From",
        &format!("{NOME_DO_REMETENTE} <{}>", cabecalhos.remetente),
    );
    cabecalho("To", &mensagem.para);
    if let Some(resposta) = &cabecalhos.responder_para {
        cabecalho("Reply-To", resposta);
    }
    cabecalho("Subject", &assunto_codificado(&mensagem.assunto));
    cabecalho(
        "Message-ID",
        &format!("<{}@{}>", hex(id), cabecalhos.dominio()),
    );
    // Avisa os robôs de férias e afins que ninguém escreveu isto à mão
    // (RFC 3834): sem resposta automática.
    cabecalho("Auto-Submitted", "auto-generated");
    cabecalho("MIME-Version", "1.0");
    match &mensagem.html {
        None => {
            parte(&mut saida, "text/plain", &mensagem.corpo);
        }
        Some(html) => {
            // `=_` nunca aparece em quoted-printable (o `=` é sempre seguido
            // de dois dígitos hex ou da quebra): a fronteira não colide com o
            // conteúdo, seja ele qual for.
            let fronteira = format!("=_seele_{}", hex(fronteira));
            saida.push_str(&format!(
                "Content-Type: multipart/alternative; boundary=\"{fronteira}\"\r\n\r\n"
            ));
            saida.push_str(&format!("--{fronteira}\r\n"));
            parte(&mut saida, "text/plain", &mensagem.corpo);
            saida.push_str(&format!("--{fronteira}\r\n"));
            parte(&mut saida, "text/html", html);
            saida.push_str(&format!("--{fronteira}--\r\n"));
        }
    }
    Ok(saida)
}

/// Os cabeçalhos de uma parte e o corpo em quoted-printable.
fn parte(saida: &mut String, tipo: &str, corpo: &str) {
    saida.push_str("Content-Type: ");
    saida.push_str(tipo);
    saida.push_str("; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n");
    saida.push_str(&quoted_printable(corpo));
}

/// O assunto como palavras codificadas do RFC 2047 (`=?UTF-8?B?…?=`). Cada
/// palavra tem no máximo 75 caracteres (§2), então o texto é cortado em
/// pedaços de até 45 bytes, sempre entre caracteres (§5: uma palavra não
/// pode partir um caractere ao meio), e as palavras vão em linhas dobradas.
pub(crate) fn assunto_codificado(assunto: &str) -> String {
    const POR_PALAVRA: usize = 45;
    let mut palavras = Vec::new();
    let mut pedaco = String::new();
    for c in assunto.chars() {
        if pedaco.len() + c.len_utf8() > POR_PALAVRA {
            palavras.push(std::mem::take(&mut pedaco));
        }
        pedaco.push(c);
    }
    if !pedaco.is_empty() || palavras.is_empty() {
        palavras.push(pedaco);
    }
    palavras
        .iter()
        .map(|p| format!("=?UTF-8?B?{}?=", STANDARD.encode(p.as_bytes())))
        .collect::<Vec<_>>()
        .join("\r\n ")
}

/// O quoted-printable do RFC 2045 §6.7, com as quebras do texto (`\n` ou
/// `\r\n`) virando quebras CRLF de verdade e linhas de até 76 caracteres
/// (as mais longas ganham a quebra suave `=`).
pub(crate) fn quoted_printable(texto: &str) -> String {
    const LARGURA: usize = 76;
    let normalizado = texto.replace("\r\n", "\n");
    let mut saida = String::with_capacity(normalizado.len() * 3 / 2);
    let linhas: Vec<&str> = normalizado.split('\n').collect();
    let ultima = linhas.len().saturating_sub(1);
    for (i, linha) in linhas.iter().enumerate() {
        // O texto que termina em `\n` não cria uma linha vazia a mais.
        if i == ultima && linha.is_empty() {
            break;
        }
        let bytes = linha.as_bytes();
        let mut coluna = 0;
        for (j, &b) in bytes.iter().enumerate() {
            let fim_da_linha = j + 1 == bytes.len();
            let literal = match b {
                // Espaço e tab no fim da linha somem em trânsito: codificados.
                b' ' | b'\t' => !fim_da_linha,
                b'=' => false,
                33..=126 => true,
                _ => false,
            };
            let largura = if literal { 1 } else { 3 };
            // Sobra lugar para o `=` da quebra suave, a não ser que este seja
            // o último caractere da linha.
            let limite = if fim_da_linha { LARGURA } else { LARGURA - 1 };
            if coluna + largura > limite {
                saida.push_str("=\r\n");
                coluna = 0;
            }
            if literal {
                saida.push(char::from(b));
            } else {
                saida.push_str(&format!("={b:02X}"));
            }
            coluna += largura;
        }
        saida.push_str("\r\n");
    }
    saida
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
pub(crate) mod testes {
    use super::*;

    /// O inverso do quoted-printable, para os testes.
    pub(crate) fn decodificar_qp(texto: &str) -> String {
        let junto = texto.replace("=\r\n", "");
        let bytes = junto.as_bytes();
        let mut saida = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'=' {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
                saida.push(u8::from_str_radix(hex, 16).unwrap());
                i += 3;
            } else {
                saida.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(saida).unwrap()
    }

    #[test]
    fn quoted_printable_vai_e_volta_e_respeita_a_largura() {
        let textos = [
            "Olá!\nLinha com = sinal e ação.\n",
            "espaço no fim \ne tab\t\n",
            &"x".repeat(300),
            &"ç".repeat(100),
            "https://contas.seele.sh/confirmar?token=Qm9hLW5vaXRlLWVzdGUtZS1zby11bS1leGVtcGxvLTE\n",
            "🔥 emoji 👩‍👩‍👧 e <script>\n",
        ];
        for texto in textos {
            let qp = quoted_printable(texto);
            assert!(qp.ends_with("\r\n"));
            for linha in qp.split("\r\n") {
                assert!(linha.len() <= 76, "linha longa: {linha:?}");
                assert!(linha.is_ascii());
                assert!(!linha.ends_with(' ') && !linha.ends_with('\t'));
            }
            let volta = decodificar_qp(&qp);
            let esperado = texto.replace('\n', "\r\n");
            let esperado = if esperado.ends_with("\r\n") {
                esperado
            } else {
                format!("{esperado}\r\n")
            };
            assert_eq!(volta, esperado);
        }
        assert_eq!(quoted_printable("a=b"), "a=3Db\r\n");
        assert_eq!(quoted_printable("fim \n"), "fim=20\r\n");
    }

    #[test]
    fn o_assunto_vira_palavras_de_no_maximo_75_caracteres() {
        for assunto in [
            "Alguém tentou criar uma conta SEELE com seu e-mail",
            "Confirme seu e-mail para ativar a conta SEELE",
            "ááááááááááááááááááááááááááááááááááááááááááááááááá",
            "🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥",
        ] {
            let codificado = assunto_codificado(assunto);
            let mut volta = Vec::new();
            for palavra in codificado.split("\r\n ") {
                assert!(palavra.len() <= 75, "{palavra}");
                let dentro = palavra
                    .strip_prefix("=?UTF-8?B?")
                    .and_then(|p| p.strip_suffix("?="))
                    .unwrap();
                // Cada palavra decodifica sozinha em UTF-8 válido.
                let pedaco = String::from_utf8(STANDARD.decode(dentro).unwrap()).unwrap();
                volta.push(pedaco);
            }
            assert_eq!(volta.concat(), assunto);
        }
    }

    /// Uma mensagem lida de volta: os cabeçalhos (desdobrados) e as partes.
    struct Lida {
        cabecalhos: Vec<(String, String)>,
        partes: Vec<(Vec<(String, String)>, String)>,
    }

    impl Lida {
        fn cabecalho(&self, nome: &str) -> Option<&str> {
            self.cabecalhos
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(nome))
                .map(|(_, v)| v.as_str())
        }
    }

    fn ler_cabecalhos(bloco: &str) -> Vec<(String, String)> {
        let mut saida: Vec<(String, String)> = Vec::new();
        for linha in bloco.split("\r\n") {
            if linha.starts_with(' ') || linha.starts_with('\t') {
                // Linha dobrada (RFC 5322 §2.2.3): continua a anterior.
                saida.last_mut().unwrap().1.push_str(linha);
            } else {
                let (nome, valor) = linha.split_once(": ").unwrap();
                saida.push((nome.to_owned(), valor.to_owned()));
            }
        }
        saida
    }

    /// Um parser de MIME do tamanho do que sai daqui: cabeçalhos, a fronteira
    /// do `multipart/alternative` e as partes em quoted-printable.
    fn ler(mensagem: &str) -> Lida {
        let (bloco, corpo) = mensagem.split_once("\r\n\r\n").unwrap();
        let cabecalhos = ler_cabecalhos(bloco);
        let tipo = &cabecalhos
            .iter()
            .find(|(n, _)| n == "Content-Type")
            .unwrap()
            .1;
        let fronteira = tipo
            .strip_prefix("multipart/alternative; boundary=\"")
            .and_then(|f| f.strip_suffix('"'))
            .unwrap();
        let fim = format!("--{fronteira}--\r\n");
        let corpo = corpo
            .strip_suffix(&fim)
            .expect("termina na fronteira final");
        let mut partes = Vec::new();
        for parte in corpo.split(&format!("--{fronteira}\r\n")).skip(1) {
            let (bloco, conteudo) = parte.split_once("\r\n\r\n").unwrap();
            assert!(!conteudo.contains(fronteira));
            partes.push((ler_cabecalhos(bloco), decodificar_qp(conteudo)));
        }
        Lida { cabecalhos, partes }
    }

    fn decodificar_assunto(valor: &str) -> String {
        // Espaço entre palavras codificadas vizinhas não conta (RFC 2047 §6.2).
        valor
            .split_whitespace()
            .map(|palavra| {
                let dentro = palavra
                    .strip_prefix("=?UTF-8?B?")
                    .and_then(|p| p.strip_suffix("?="))
                    .unwrap();
                String::from_utf8(STANDARD.decode(dentro).unwrap()).unwrap()
            })
            .collect()
    }

    #[test]
    fn os_cinco_emails_saem_em_mime_valido_e_voltam_iguais() {
        use crate::correio::textos;
        let quando = "3 de dezembro de 2026, às 14:32 (horário de Brasília)";
        let mensagens = [
            textos::confirmar(
                "voce@exemplo.com.br",
                "https://contas.seele.sh/confirmar?token=Qm9hLW5vaXRlLWVzdGUtZS1zby11bS1leGVtcGxvLTE",
            ),
            textos::email_ja_tem_conta("voce@exemplo.com.br"),
            textos::entrada_nova("voce@exemplo.com.br", "iPhone de Marina", quando),
            textos::senha_trocada("voce@exemplo.com.br", quando),
            textos::conta_apagada("voce@exemplo.com.br", quando),
        ];
        let cabecalhos = Cabecalhos::default();
        for (n, mensagem) in mensagens.iter().enumerate() {
            let mut aleatorio = [0u8; 32];
            aleatorio[0] = n as u8 + 1;
            aleatorio[31] = 0xab;
            // 2026-12-03 17:32 UTC.
            let bruto = montar(&cabecalhos, mensagem, 1_796_319_120, aleatorio).unwrap();

            // Só ASCII, CRLF em toda quebra, nenhuma linha acima de 998
            // bytes (e as do corpo, de 76).
            assert!(bruto.is_ascii());
            assert!(!bruto.replace("\r\n", "").contains(['\r', '\n']));
            assert!(bruto.split("\r\n").all(|l| l.len() <= 998));
            let corpo = bruto.split_once("\r\n\r\n").unwrap().1;
            assert!(corpo.split("\r\n").all(|l| l.len() <= 76));

            let lida = ler(&bruto);
            assert_eq!(
                lida.cabecalho("Date"),
                Some("Thu, 03 Dec 2026 17:32:00 +0000")
            );
            assert_eq!(lida.cabecalho("From"), Some("SEELE <contas@seele.sh>"));
            assert_eq!(lida.cabecalho("To"), Some("voce@exemplo.com.br"));
            assert_eq!(lida.cabecalho("Reply-To"), Some("contact@seele.sh"));
            assert_eq!(lida.cabecalho("Auto-Submitted"), Some("auto-generated"));
            assert_eq!(lida.cabecalho("MIME-Version"), Some("1.0"));
            assert_eq!(lida.cabecalho("List-Unsubscribe"), None);
            assert_eq!(
                lida.cabecalho("Message-ID").unwrap(),
                format!("<{:02x}{}@seele.sh>", n + 1, "00".repeat(15))
            );
            assert_eq!(
                decodificar_assunto(lida.cabecalho("Subject").unwrap()),
                mensagem.assunto
            );
            assert_eq!(
                lida.cabecalho("Content-Type").unwrap(),
                format!(
                    "multipart/alternative; boundary=\"=_seele_{}ab\"",
                    "00".repeat(15)
                )
            );

            // Texto primeiro, HTML depois, iguais ao que os textos montaram.
            assert_eq!(lida.partes.len(), 2);
            let tipo = |i: usize| -> &str {
                &lida.partes[i]
                    .0
                    .iter()
                    .find(|(n, _)| n == "Content-Type")
                    .unwrap()
                    .1
            };
            assert_eq!(tipo(0), "text/plain; charset=utf-8");
            assert_eq!(tipo(1), "text/html; charset=utf-8");
            for (cabecalhos_da_parte, _) in &lida.partes {
                assert!(cabecalhos_da_parte
                    .iter()
                    .any(|(n, v)| n == "Content-Transfer-Encoding" && v == "quoted-printable"));
            }
            assert_eq!(lida.partes[0].1, mensagem.corpo.replace('\n', "\r\n"));
            assert_eq!(
                lida.partes[1].1,
                mensagem.html.as_ref().unwrap().replace('\n', "\r\n")
            );
        }
    }

    #[test]
    fn sem_html_sai_texto_puro_e_cada_mensagem_tem_fronteira_propria() {
        let mensagem = Mensagem {
            para: "a@b.c".to_owned(),
            assunto: "Oi".to_owned(),
            corpo: "só texto\n".to_owned(),
            html: None,
        };
        let bruto = montar(&Cabecalhos::default(), &mensagem, 0, [7; 32]).unwrap();
        assert!(bruto.contains(
            "Content-Type: text/plain; charset=utf-8\r\n\
             Content-Transfer-Encoding: quoted-printable\r\n\r\ns=C3=B3 texto\r\n"
        ));
        assert!(!bruto.contains("multipart"));

        let com_html = Mensagem {
            html: Some("<p>oi</p>".to_owned()),
            ..mensagem.clone()
        };
        let um = super::super::mensagem_mime(&Cabecalhos::default(), &com_html).unwrap();
        let outro = super::super::mensagem_mime(&Cabecalhos::default(), &com_html).unwrap();
        let fronteira = |m: &str| {
            m.split_once("boundary=")
                .unwrap()
                .1
                .lines()
                .next()
                .unwrap()
                .to_owned()
        };
        assert_ne!(fronteira(&um), fronteira(&outro));

        let mut ruim = mensagem;
        ruim.assunto = "Oi\r\nBcc: todos@exemplo.com".to_owned();
        assert!(montar(&Cabecalhos::default(), &ruim, 0, [0; 32]).is_err());
    }

    #[test]
    fn enderecos_que_quebrariam_o_cabecalho_sao_recusados() {
        assert!(endereco_valido("contas@seele.sh"));
        for ruim in [
            "",
            "sem-arroba",
            "a@b.c\r\nBcc: x@y.z",
            "a b@c.d",
            "x@y.z>, outro@w.v",
            "\"a\"@b.c",
        ] {
            assert!(!endereco_valido(ruim), "{ruim:?}");
        }
        assert!(Cabecalhos::novos("contas@seele.sh", Some("contact@seele.sh")).is_ok());
        assert!(Cabecalhos::novos("contas@seele.sh", Some("a\nb@c")).is_err());
    }
}
