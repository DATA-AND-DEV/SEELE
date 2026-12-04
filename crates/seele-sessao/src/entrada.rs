//! O que um texto colado em CONECTAR é: um endereço, um convite, o código de
//! uma pessoa, ou o código de um servidor.
//!
//! Spec de 23/09, «Como um texto colado é classificado»: **uma função só**, e a
//! casca manda todo texto a ela (o `startsWith` de `camada-servidores.js` sai
//! com a tarefa 6g). Ela morava no núcleo (`seele_core::entrada`, que a
//! reexporta); mora aqui para o navegador ler pela mesma função, pelo `.wasm`
//! (`entrada_ler`, em `seele_web::fronteira`), e não por uma cópia em
//! JavaScript. As regras, nesta ordem:
//!
//! 1. `seele://@…` é código de pessoa;
//! 2. **o link curto de um servidor** (ADR 0069), `https://<origem>/#CÓDIGO…` (a
//!    origem do produto, `ORIGEM_DO_NAVEGADOR`), **e o convite curto
//!    `seele://CÓDIGO…`** (emenda de 30/11/2026), é código de servidor, lido por
//!    [`link_curto_do_texto`]: com o código que fecha, código de servidor; com o
//!    código cortado, um símbolo estranho, o verificador errado, outra origem ou
//!    um campo torto, código de servidor com erro, e o motivo diz qual. A regra
//!    que separa o convite curto de um convite comum é a de
//!    `seele_proto::uri::convite_curto_do_texto`: com `fp=`, `alt=`, `enc=`,
//!    porta ou ponto, é sempre convite;
//!
//!    **Logo depois, o convite por nome** `seele://serginho…` (emenda de
//!    03/12/2026 ao ADR 0069), lido por [`convite_por_nome_do_texto`]: é nome
//!    do servidor, que quem chama resolve no serviço de contas antes de seguir
//!    pelo caminho do código. Um nome com a consulta torta é código de
//!    servidor com erro, com o motivo do campo. Com ponto, porta, `fp=`,
//!    `alt=` ou `enc=`, é sempre convite;
//! 3. `seele://…` é convite;
//! 4. um texto sem `.`, `:`, `[`, `]` nem `/` que normaliza para 16 símbolos de
//!    base32 Crockford é código de pessoa, com o verificador certo, ou erro de
//!    digitação, com o verificador errado;
//! 5. **um texto que normaliza para 20 símbolos é código de servidor** (ADR
//!    0069), com o verificador certo, ou código de servidor com erro, com o
//!    verificador errado — **escrito seguido, sem separador nenhum, ou na
//!    forma de exibição** (grupos de cinco). Com hífen ou espaço em outro
//!    agrupamento, ele continua endereço: `my-home-media-server-001` é um nome
//!    de máquina, e não um código com um símbolo trocado;
//! 6. **um texto na forma de exibição do código de um servidor**, com 17 ou
//!    mais símbolos e outro número que não 20, ou com um caractere que não é
//!    de código, é código de servidor com erro (ver abaixo);
//! 7. o resto é endereço.
//!
//! A consequência da regra 4, dita na spec: um nome de máquina de uma palavra
//! só, com exatamente 16 símbolos válidos, passa a exigir `:porta`. Um nome
//! NetBIOS tem no máximo 15 caracteres, e o Bonjour exige `.local`. **A regra 5
//! tem a mesma consequência com 20 símbolos**, e pelo mesmo motivo: um nome de
//! máquina de uma palavra só, sem hífen e sem `u`, com exatamente 20 símbolos
//! do alfabeto, deixa de ser endereço e passa a exigir `:porta`. Com hífens,
//! só se eles caírem de cinco em cinco, como o produto escreve o código.
//!
//! # O texto solto de comprimento errado (a regra 6)
//!
//! O link curto cortado já é dito pelo [`link_curto_do_texto`]. O código
//! **solto** com um símbolo a menos ou a mais é outra conversa: uma palavra de
//! 17, 19 ou 22 letras e números, sem ponto, é também um nome de máquina
//! possível, e a regra 4 só toma 16 símbolos porque esse é o tamanho exato.
//! Por isso o comprimento errado só vira «código com erro» quando o texto está
//! **na forma de exibição** ([`na_forma_de_exibicao`]): grupos de letras e
//! números separados por hífen ou espaço, pelo menos quatro grupos, todos de
//! cinco menos o último, que tem de um a cinco. É a forma que o produto
//! escreve (`XXXXX-XXXXX-XXXXX-XXXXX`), e um nome de máquina com quatro ou mais
//! grupos de exatamente cinco é raro o bastante para a frase certa valer mais.
//! Fora dela — uma palavra só, outros agrupamentos, menos de 17 símbolos —, o
//! texto continua endereço, como era.
//!
//! **Dezesseis símbolos continuam sendo da pessoa**, mesmo agrupados de cinco
//! em cinco (a regra 4 vem antes): um código de servidor cortado em 16
//! símbolos é lido como código de pessoa, quase sempre com erro de digitação.
//! Mudar isso trocaria a leitura de um texto que hoje é código de pessoa.
//!
//! «ESSE É O SEU CÓDIGO» não é daqui: esta função não sabe quem é a máquina. Quem
//! chama compara o [`Entrada::Codigo`] com o código desta máquina.

use seele_proto::codigo::{Codigo, CodigoInvalido};
use seele_proto::codigo_do_servidor::{
    na_forma_de_exibicao, CodigoDoServidor, CodigoDoServidorInvalido,
};
use seele_proto::uri::{
    convite_por_nome_do_texto, link_curto_do_texto, ErroDeUri, ErroDoLinkCurto, LinkCurto,
    LinkPorNome,
};

/// O que um texto colado é.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entrada {
    /// Um endereço: `host`, `host:porta` ou `[v6]:porta`, como foi escrito.
    Endereco(String),
    /// Um convite `seele://…`, como foi escrito.
    Convite(String),
    /// O código de uma pessoa, pelo link `seele://@…` ou digitado.
    Codigo(Codigo),
    /// Tem a forma de um código, e não fecha: «ESSE CÓDIGO TEM UM ERRO DE
    /// DIGITAÇÃO», dito sem consultar a rede.
    CodigoComErro,
    /// **O código de um servidor** (ADR 0069), pelo link curto
    /// `https://<origem>/#CÓDIGO…` ou digitado solto.
    ///
    /// Do link vêm também o convite de uso único, a sala e a versão; digitado,
    /// só o código ([`LinkCurto::novo`]). A senha nunca vem (ADR 0006).
    CodigoDoServidor(LinkCurto),
    /// Tem a forma de um código de servidor, ou de um link curto, e não abre.
    /// O motivo diz qual frase: o tamanho (o link cortado na conversa), um
    /// caractere que não é de código, o verificador, a origem ou um campo da
    /// consulta. Dito sem consultar a rede. Para as cascas, o motivo vai como
    /// [`MotivoDoCodigoDoServidor`].
    CodigoDoServidorComErro(ErroDoLinkCurto),
    /// **O nome de um servidor** (`seele://serginho`, emenda de 03/12/2026 ao
    /// ADR 0069), com o convite, a sala e a versão do link.
    ///
    /// Não é endereço, e **nunca vai ao DNS**: quem chama pergunta ao serviço
    /// de contas, confere a assinatura e segue com
    /// [`LinkPorNome::com_codigo`] como num código de servidor.
    NomeDoServidor(LinkPorNome),
}

/// Classifica um texto colado em CONECTAR.
#[must_use]
pub fn ler_entrada(texto: &str) -> Entrada {
    let texto = texto.trim();
    // 1. O link da sala: um link que não fecha também é «erro de digitação».
    if let Some(lido) = seele_proto::uri::codigo_do_link(texto) {
        return lido.map_or(Entrada::CodigoComErro, Entrada::Codigo);
    }
    // 2. O link curto de um servidor (ADR 0069), e o convite curto
    //    `seele://CÓDIGO`. Um texto `https://` nunca chega às regras de código
    //    abaixo (tem `:` e `/`), e era endereço; o que [`link_curto_do_texto`]
    //    não reconhece (sem fragmento, com `fp=`, um fragmento que não é
    //    candidato a código; um `seele://` de um convite comum) continua sendo
    //    o que era.
    if let Some(lido) = link_curto_do_texto(texto, seele_proto::uri::ORIGEM_DO_NAVEGADOR) {
        return lido.map_or_else(Entrada::CodigoDoServidorComErro, Entrada::CodigoDoServidor);
    }
    // 2, ainda. O convite por nome, depois do convite curto: nada que o convite
    //    curto reconhece é nome.
    if let Some(lido) = convite_por_nome_do_texto(texto) {
        return lido.map_or_else(Entrada::CodigoDoServidorComErro, Entrada::NomeDoServidor);
    }
    // 3. Um convite.
    if texto.starts_with(seele_proto::uri::ESQUEMA) {
        return Entrada::Convite(texto.to_owned());
    }
    // 4. A forma de um código de pessoa. A leitura do código só ignora hífen e
    //    espaço, então um texto com `.`, `:`, `[`, `]` ou `/` nunca chega aqui
    //    como código: ele tem um símbolo fora do alfabeto. Preso em
    //    `um_codigo_escrito_com_pontos_ou_barras_e_endereco`.
    match Codigo::ler(texto) {
        Ok(codigo) => return Entrada::Codigo(codigo),
        Err(CodigoInvalido::Verificador) => return Entrada::CodigoComErro,
        // Sem dezesseis símbolos do alfabeto, não tem a forma de um código de
        // pessoa.
        Err(CodigoInvalido::Tamanho { .. } | CodigoInvalido::Simbolo { .. }) => {}
    }
    // 5 e 6. O código de um servidor, solto. Vinte símbolos do alfabeto são
    //    código, como dezesseis são de pessoa, se escritos seguidos ou na forma
    //    de exibição; o comprimento errado e o caractere estranho só são ditos
    //    na forma de exibição. Com separador em outro agrupamento, é endereço.
    let tem_separador = texto.chars().any(|c| c == '-' || c.is_whitespace());
    if tem_separador && !na_forma_de_exibicao(texto) {
        return Entrada::Endereco(texto.to_owned());
    }
    match CodigoDoServidor::ler(texto) {
        Ok(codigo) => return Entrada::CodigoDoServidor(LinkCurto::novo(codigo)),
        Err(CodigoDoServidorInvalido::Verificador) => {
            return Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Verificador,
            ));
        }
        Err(erro) if na_forma_de_exibicao(texto) => {
            return Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::Codigo(erro));
        }
        Err(_) => {}
    }
    // 7. O resto.
    Entrada::Endereco(texto.to_owned())
}

/// Por que um código de servidor, ou um link curto, não abre, num formato
/// estável para as cascas: o JSON do comando `ler_entrada` do app e do
/// `entrada_ler` da página.
///
/// `motivo` é o nome estável de cada caso, e a frase que a pessoa lê é da casca
/// (`ui/frases.js`, ADR 0012): `"Tamanho"` (com `simbolos`), `"Simbolo"` (com
/// `caractere`), `"Verificador"`, `"DominioDescontinuado"`, `"OutraOrigem"`,
/// `"ConsultaForaDoFragmento"`, `"MisturaComEndereco"`, `"TokenInvalido"` e
/// `"VoiceRoomInvalido"`. Um
/// campo da consulta com outro defeito que o convite pudesse dizer sai como
/// `"Convite"`, que a leitura de hoje não produz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct MotivoDoCodigoDoServidor {
    /// O nome estável do caso.
    pub motivo: &'static str,
    /// Quantos símbolos o código tem, em `"Tamanho"`.
    pub simbolos: Option<usize>,
    /// O primeiro caractere que não é de código, em `"Simbolo"`.
    pub caractere: Option<char>,
}

impl MotivoDoCodigoDoServidor {
    /// O motivo de `erro`.
    #[must_use]
    pub fn de(erro: &ErroDoLinkCurto) -> Self {
        let so = |motivo| Self {
            motivo,
            simbolos: None,
            caractere: None,
        };
        match erro {
            ErroDoLinkCurto::Codigo(CodigoDoServidorInvalido::Tamanho { simbolos }) => Self {
                simbolos: Some(*simbolos),
                ..so("Tamanho")
            },
            ErroDoLinkCurto::Codigo(CodigoDoServidorInvalido::Simbolo { caractere }) => Self {
                caractere: Some(*caractere),
                ..so("Simbolo")
            },
            ErroDoLinkCurto::Codigo(CodigoDoServidorInvalido::Verificador) => so("Verificador"),
            ErroDoLinkCurto::DominioDescontinuado => so("DominioDescontinuado"),
            ErroDoLinkCurto::OutraOrigem => so("OutraOrigem"),
            ErroDoLinkCurto::ConsultaForaDoFragmento => so("ConsultaForaDoFragmento"),
            ErroDoLinkCurto::MisturaComEndereco => so("MisturaComEndereco"),
            ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido) => so("TokenInvalido"),
            ErroDoLinkCurto::Convite(ErroDeUri::VoiceRoomInvalido) => so("VoiceRoomInvalido"),
            ErroDoLinkCurto::Convite(
                ErroDeUri::DominioDescontinuado
                | ErroDeUri::EsquemaDesconhecido
                | ErroDeUri::SemEndereco
                | ErroDeUri::EnderecoInvalido
                | ErroDeUri::EnderecoIpv6SemColchetes
                | ErroDeUri::BilheteInvalido
                | ErroDeUri::ImpressaoDigitalInvalida,
            ) => so("Convite"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O código da chave de zeros, o mesmo dos vetores do `seele-proto`.
    const DE_ZEROS: &str = "CSM7-NBFR-CAYQ-EV4Y";
    /// O mesmo, com o último símbolo trocado: o verificador não bate.
    const TORTO: &str = "CSM7-NBFR-CAYQ-EV4Z";

    fn zeros() -> Codigo {
        Codigo::da_chave(&[0; 32])
    }

    #[test]
    fn o_link_da_sala_e_codigo() {
        assert_eq!(
            ler_entrada(&format!("seele://@{DE_ZEROS}")),
            Entrada::Codigo(zeros())
        );
        assert_eq!(
            ler_entrada(&format!("seele://@{TORTO}")),
            Entrada::CodigoComErro,
            "um link da sala com o verificador errado não foi dito como erro de digitação"
        );
        assert_eq!(
            ler_entrada("seele://@curto"),
            Entrada::CodigoComErro,
            "um link da sala que não fecha virou outra coisa"
        );
    }

    #[test]
    fn um_link_seele_sem_arroba_e_convite() {
        let link = "seele://192.168.0.7:8383?fp=ab";
        assert_eq!(ler_entrada(link), Entrada::Convite(link.into()));
    }

    #[test]
    fn um_codigo_digitado_de_qualquer_jeito_e_codigo() {
        for escrito in [
            DE_ZEROS,
            "csm7-nbfr-cayq-ev4y",
            "csm7 nbfr cayq ev4y",
            "CSM7NBFRCAYQEV4Y",
            "  CSM7-NBFR-CAYQ-EV4Y\n",
        ] {
            assert_eq!(
                ler_entrada(escrito),
                Entrada::Codigo(zeros()),
                "{escrito:?} não foi lido como o código"
            );
        }
    }

    #[test]
    fn o_o_vale_zero_e_o_i_e_o_l_valem_um() {
        // Um código que tenha 0 e 1, escrito como uma pessoa escreveria.
        let (codigo, escrito) = (0..=u8::MAX)
            .map(|n| Codigo::da_chave(&[n; 32]))
            .map(|codigo| (codigo, codigo.to_string()))
            .find(|(_, escrito)| escrito.contains('0') && escrito.contains('1'))
            .expect("algum código com 0 e com 1");
        let trocado = escrito
            .replace('0', "O")
            .replacen('1', "I", 1)
            .replace('1', "l");
        assert_eq!(
            ler_entrada(&trocado),
            Entrada::Codigo(codigo),
            "{trocado:?} não foi lido como {escrito}"
        );
    }

    #[test]
    fn um_codigo_com_o_verificador_errado_e_erro_de_digitacao() {
        assert_eq!(ler_entrada(TORTO), Entrada::CodigoComErro);
        assert_eq!(ler_entrada("csm7nbfrcayqev4z"), Entrada::CodigoComErro);
    }

    #[test]
    fn enderecos_continuam_enderecos() {
        for escrito in [
            "casa.exemplo",
            "casa.exemplo:8383",
            "10.0.0.1:8383",
            "10.0.0.1",
            "[::1]:8383",
            "servidor",
            "meu-servidor",
            // Dezesseis caracteres com um U, que não é do alfabeto: não tem a
            // forma de um código.
            "UUUUUUUUUUUUUUUU",
            // Quinze símbolos válidos: um a menos que um código.
            "CSM7NBFRCAYQEV4",
        ] {
            assert_eq!(
                ler_entrada(escrito),
                Entrada::Endereco(escrito.into()),
                "{escrito:?} deixou de ser endereço"
            );
        }
    }

    #[test]
    fn um_nome_de_uma_palavra_com_dezesseis_simbolos_exige_a_porta() {
        // A regra da spec, dita num teste: sem `:porta` ele tem a forma de um
        // código, e com ela é um endereço.
        assert_eq!(ler_entrada("csm7nbfrcayqev4z"), Entrada::CodigoComErro);
        assert_eq!(
            ler_entrada("csm7nbfrcayqev4z:8383"),
            Entrada::Endereco("csm7nbfrcayqev4z:8383".into())
        );
    }

    #[test]
    fn um_codigo_escrito_com_pontos_ou_barras_e_endereco() {
        // A regra 3 da spec: só um texto sem `.`, `:`, `[`, `]` nem `/` tem a
        // forma de um código. Se a leitura do código passar a ignorar algum
        // deles, este teste reprova antes de um endereço virar ligação.
        for escrito in [
            "CSM7.NBFR.CAYQ.EV4Y",
            "CSM7/NBFR/CAYQ/EV4Y",
            "CSM7:NBFR:CAYQ:EV4Y",
            "[CSM7NBFRCAYQEV4Y]",
        ] {
            assert_eq!(
                ler_entrada(escrito),
                Entrada::Endereco(escrito.into()),
                "{escrito:?} virou código"
            );
        }
    }

    #[test]
    fn o_texto_vem_sem_os_espacos_das_pontas() {
        assert_eq!(
            ler_entrada("  casa.exemplo:8383 \n"),
            Entrada::Endereco("casa.exemplo:8383".into())
        );
    }

    /// A origem do produto, lida do lugar dela.
    const ORIGEM: &str = seele_proto::uri::ORIGEM_DO_NAVEGADOR;

    /// O código de servidor de uma impressão de exemplo, o mesmo dos vetores
    /// do `seele-proto` (`codigo_do_servidor`).
    const DO_SERVIDOR: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";
    /// O mesmo, com o último símbolo trocado: o verificador não bate.
    const DO_SERVIDOR_TORTO: &str = "7JYFP-0GJV9-SRZ2E-1AVFZ";

    fn do_servidor() -> CodigoDoServidor {
        CodigoDoServidor::ler(DO_SERVIDOR).expect("o vetor é um código")
    }

    fn com_erro(erro: CodigoDoServidorInvalido) -> Entrada {
        Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::Codigo(erro))
    }

    #[test]
    fn o_link_curto_e_codigo_de_servidor_com_token_sala_e_versao() {
        assert_eq!(
            ler_entrada(&format!("https://{ORIGEM}/#{DO_SERVIDOR}")),
            Entrada::CodigoDoServidor(LinkCurto::novo(do_servidor()))
        );
        assert_eq!(
            ler_entrada(&format!(
                "  https://{ORIGEM}/#{DO_SERVIDOR}?convite=7k4m&room=3&v=1.2.0 \n"
            )),
            Entrada::CodigoDoServidor(
                LinkCurto::novo(do_servidor())
                    .com_token("7K4M")
                    .com_voice_room(3)
                    .com_versao("1.2.0")
            )
        );
    }

    #[test]
    fn o_link_curto_que_nao_abre_diz_o_motivo() {
        // Cortado na conversa: o caso que motivou o link curto.
        assert_eq!(
            ler_entrada(&format!("https://{ORIGEM}/#7JYFP-0GJV9-SRZ2E-1AVF")),
            com_erro(CodigoDoServidorInvalido::Tamanho { simbolos: 19 })
        );
        assert_eq!(
            ler_entrada(&format!("https://{ORIGEM}/#{DO_SERVIDOR_TORTO}")),
            com_erro(CodigoDoServidorInvalido::Verificador)
        );
        assert_eq!(
            ler_entrada(&format!("https://{ORIGEM}/#7JYFP-0GJV9-SRZ2E-1AVFU")),
            com_erro(CodigoDoServidorInvalido::Simbolo { caractere: 'U' })
        );
        assert_eq!(
            ler_entrada(&format!("https://outra.exemplo/#{DO_SERVIDOR}")),
            Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::OutraOrigem)
        );
        assert_eq!(
            ler_entrada(&format!("https://{ORIGEM}/#{DO_SERVIDOR}?convite=a-b")),
            Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido))
        );
    }

    #[test]
    fn um_link_https_que_nao_e_link_curto_continua_endereco() {
        // Com `fp=`, é o link completo do navegador: a casca o separa pelo
        // `analisar_link`, como antes. Sem fragmento, ou com um fragmento que
        // não é candidato a código, nada muda.
        let fp = "ab".repeat(32);
        for texto in [
            format!("https://{ORIGEM}/#host?fp={fp}"),
            format!("https://{ORIGEM}/#{DO_SERVIDOR}?fp={fp}"),
            format!("https://{ORIGEM}/"),
            format!("https://{ORIGEM}/#casa.exemplo:8383"),
            format!("https://{ORIGEM}/#curto"),
        ] {
            assert_eq!(
                ler_entrada(&texto),
                Entrada::Endereco(texto.clone()),
                "{texto}"
            );
        }
    }

    #[test]
    fn um_codigo_de_servidor_digitado_de_qualquer_jeito_e_codigo_de_servidor() {
        for escrito in [
            DO_SERVIDOR,
            "7jyfp-0gjv9-srz2e-1avfy",
            "7jyfp 0gjv9 srz2e 1avfy",
            "7JYFP0GJV9SRZ2E1AVFY",
            "  7JYFP-0GJV9-SRZ2E-1AVFY\n",
            // O O vale zero, como no código de uma pessoa.
            "7JYFP-OGJV9-SRZ2E-1AVFY",
        ] {
            assert_eq!(
                ler_entrada(escrito),
                Entrada::CodigoDoServidor(LinkCurto::novo(do_servidor())),
                "{escrito:?} não foi lido como o código do servidor"
            );
        }
    }

    #[test]
    fn um_codigo_de_servidor_com_o_verificador_errado_e_dito() {
        assert_eq!(
            ler_entrada(DO_SERVIDOR_TORTO),
            com_erro(CodigoDoServidorInvalido::Verificador)
        );
        // Uma palavra só, com vinte símbolos: como os dezesseis da pessoa,
        // exige a porta para ser endereço.
        assert_eq!(
            ler_entrada("7jyfp0gjv9srz2e1avfz"),
            com_erro(CodigoDoServidorInvalido::Verificador)
        );
        assert_eq!(
            ler_entrada("7jyfp0gjv9srz2e1avfz:8383"),
            Entrada::Endereco("7jyfp0gjv9srz2e1avfz:8383".into())
        );
    }

    #[test]
    fn o_codigo_de_servidor_solto_de_tamanho_errado_so_e_dito_na_forma_de_exibicao() {
        // Na forma de exibição, com 17 a 19 ou 21 ou mais símbolos: o código
        // cortado ou com um a mais, e a frase é a do tamanho.
        for (escrito, simbolos) in [
            ("7JYFP-0GJV9-SRZ2E-1A", 17),
            ("7JYFP-0GJV9-SRZ2E-1AVF", 19),
            ("7jyfp 0gjv9 srz2e 1avf", 19),
            ("7JYFP-0GJV9-SRZ2E-1AVFY-X", 21),
            ("7JYFP-0GJV9-SRZ2E-1AVFY-XYZ", 23),
        ] {
            assert_eq!(
                ler_entrada(escrito),
                com_erro(CodigoDoServidorInvalido::Tamanho { simbolos }),
                "{escrito:?}"
            );
        }
        // Na forma de exibição, com um caractere que não é de código.
        assert_eq!(
            ler_entrada("7JYFP-0GJV9-SRZ2E-1AVFU"),
            com_erro(CodigoDoServidorInvalido::Simbolo { caractere: 'U' })
        );
        // Fora dela, o comprimento errado continua endereço: uma palavra só
        // (um nome de máquina possível), outro agrupamento, ou menos de 17
        // símbolos.
        for escrito in [
            "7JYFP0GJV9SRZ2E1AVF",
            "7JYFP0GJV9SRZ2E1AVFYX",
            "casa-do-alexandre-01",
            "7JYFP-0GJV9-SRZ2E-1AVFYX",
            "7JYF-P0GJ-V9SR-Z2E1-AV",
            // Vinte símbolos com hífens fora dos grupos de cinco: um nome de
            // máquina (revisão do B1), e não um código com erro.
            "my-home-media-server-001",
            "7JYF-P0GJ-V9SR-Z2E1-AVFY",
            "7JYFP-0GJV9-SRZ2E",
            "UUUUU-UUUUU-UUUUU-U",
            "7JYFP.0GJV9.SRZ2E.1AVFY",
            "7JYFP/0GJV9/SRZ2E/1AVFY",
            "7JYFP:0GJV9:SRZ2E:1AVFY",
            "[7JYFP0GJV9SRZ2E1AVFY]",
        ] {
            assert_eq!(
                ler_entrada(escrito),
                Entrada::Endereco(escrito.into()),
                "{escrito:?} deixou de ser endereço"
            );
        }
    }

    #[test]
    fn dezesseis_simbolos_continuam_da_pessoa_mesmo_agrupados_de_cinco() {
        // Um código de servidor cortado em 16 símbolos é lido como o de uma
        // pessoa (a regra 4 vem antes), quase sempre com erro de digitação.
        assert_eq!(ler_entrada("7JYFP-0GJV9-SRZ2E-1"), Entrada::CodigoComErro);
        let pessoa = zeros().to_string().replace('-', "");
        let agrupado = format!(
            "{}-{}-{}-{}",
            &pessoa[..5],
            &pessoa[5..10],
            &pessoa[10..15],
            &pessoa[15..]
        );
        assert_eq!(ler_entrada(&agrupado), Entrada::Codigo(zeros()));
    }

    #[test]
    fn o_motivo_vai_as_cascas_pelo_nome() {
        let motivo = |texto: &str| match ler_entrada(texto) {
            Entrada::CodigoDoServidorComErro(erro) => MotivoDoCodigoDoServidor::de(&erro),
            outra => panic!("{texto:?} virou {outra:?}"),
        };
        assert_eq!(
            motivo("7JYFP-0GJV9-SRZ2E-1AVF"),
            MotivoDoCodigoDoServidor {
                motivo: "Tamanho",
                simbolos: Some(19),
                caractere: None,
            }
        );
        assert_eq!(
            motivo("7JYFP-0GJV9-SRZ2E-1AVFU"),
            MotivoDoCodigoDoServidor {
                motivo: "Simbolo",
                simbolos: None,
                caractere: Some('U'),
            }
        );
        assert_eq!(motivo(DO_SERVIDOR_TORTO).motivo, "Verificador");
        assert_eq!(
            motivo(&format!("https://web.seele.app.br/#{DO_SERVIDOR}")).motivo,
            "DominioDescontinuado"
        );
        assert_eq!(
            motivo(&format!("https://outra.exemplo/#{DO_SERVIDOR}")).motivo,
            "OutraOrigem"
        );
        assert_eq!(
            motivo(&format!("https://{ORIGEM}/?x=1#{DO_SERVIDOR}")).motivo,
            "ConsultaForaDoFragmento"
        );
        assert_eq!(
            motivo(&format!("https://{ORIGEM}/#{DO_SERVIDOR}?convite=a-b")).motivo,
            "TokenInvalido"
        );
        assert_eq!(
            motivo(&format!("https://{ORIGEM}/#{DO_SERVIDOR}?room=x")).motivo,
            "VoiceRoomInvalido"
        );
    }

    /// **O convite curto `seele://CÓDIGO`** (emenda de 30/11/2026) é código de
    /// servidor, com as mesmas frases de erro; um convite comum continua
    /// convite.
    #[test]
    fn o_convite_curto_e_codigo_de_servidor_e_o_comum_continua_convite() {
        assert_eq!(
            ler_entrada(&format!("seele://{DO_SERVIDOR}?convite=7k4m&room=3")),
            Entrada::CodigoDoServidor(
                LinkCurto::novo(do_servidor())
                    .com_token("7K4M")
                    .com_voice_room(3)
            )
        );
        assert_eq!(
            ler_entrada(&format!("seele://{}", DO_SERVIDOR.to_lowercase())),
            Entrada::CodigoDoServidor(LinkCurto::novo(do_servidor()))
        );
        assert_eq!(
            ler_entrada("seele://7JYFP-0GJV9-SRZ2E-1AVF"),
            com_erro(CodigoDoServidorInvalido::Tamanho { simbolos: 19 })
        );
        assert_eq!(
            ler_entrada(&format!("seele://{DO_SERVIDOR_TORTO}")),
            com_erro(CodigoDoServidorInvalido::Verificador)
        );
        // O código que fecha, misturado com um endereço, é recusado com o
        // motivo dele (revisão do pacote C), e não lido como convite.
        assert_eq!(
            ler_entrada(&format!("seele://{DO_SERVIDOR}?fp={}", "ab".repeat(32))),
            Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::MisturaComEndereco)
        );
        assert_eq!(
            MotivoDoCodigoDoServidor::de(&ErroDoLinkCurto::MisturaComEndereco).motivo,
            "MisturaComEndereco"
        );
        for convite in [
            format!("seele://7JYFP-0GJV9-SRZ2E-1AVFZ?fp={}", "ab".repeat(32)),
            "seele://192.168.0.7:8383?fp=ab".to_owned(),
            "seele://casa.exemplo".to_owned(),
            "seele://servidor:8383".to_owned(),
            "seele://my-home-media-server-001.local".to_owned(),
            "seele://7JYFP0GJV9SRZ2E1AVF:8383".to_owned(),
        ] {
            assert_eq!(
                ler_entrada(&convite),
                Entrada::Convite(convite.clone()),
                "{convite}"
            );
        }
        assert_eq!(
            ler_entrada("seele://@CSM7-NBFR-CAYQ-EV4Y"),
            Entrada::Codigo(zeros())
        );
    }

    /// **O convite por nome** (emenda de 03/12/2026 ao ADR 0069): é nome do
    /// servidor, e não endereço; com porta, ponto ou `fp=`, continua convite.
    #[test]
    fn o_convite_por_nome_e_nome_do_servidor_e_nunca_endereco() {
        let nome = |texto: &str| {
            seele_proto::nome_do_servidor::NomeDoServidor::ler(texto).expect("é nome")
        };
        assert_eq!(
            ler_entrada("seele://serginho"),
            Entrada::NomeDoServidor(LinkPorNome {
                nome: nome("serginho"),
                token: None,
                voice_room: None,
                versao: None,
            })
        );
        assert_eq!(
            ler_entrada("seele://Clube-do-Vale?convite=7k4m&room=2&v=2.0.2"),
            Entrada::NomeDoServidor(LinkPorNome {
                nome: nome("clube-do-vale"),
                token: Some("7K4M".to_owned()),
                voice_room: Some(2),
                versao: Some("2.0.2".to_owned()),
            })
        );
        // O que antes era convite para uma máquina da rede local sem porta.
        for antes_maquina in [
            "seele://servidor",
            "seele://my-home-media-server-001",
            "seele://7JYFP0GJV9SRZ2E1AVF",
        ] {
            assert!(
                matches!(ler_entrada(antes_maquina), Entrada::NomeDoServidor(_)),
                "{antes_maquina}"
            );
        }
        assert_eq!(
            ler_entrada("seele://serginho?room=x"),
            Entrada::CodigoDoServidorComErro(ErroDoLinkCurto::Convite(
                ErroDeUri::VoiceRoomInvalido
            ))
        );
        for convite in [
            "seele://serginho:8383",
            "seele://serginho.local",
            "seele://localhost",
            "seele://ab",
        ] {
            assert_eq!(
                ler_entrada(convite),
                Entrada::Convite(convite.to_owned()),
                "{convite}"
            );
        }
        let com_fp = format!("seele://serginho?fp={}", "ab".repeat(32));
        assert_eq!(ler_entrada(&com_fp), Entrada::Convite(com_fp.clone()));
        // Digitado solto, sem `seele://`, um nome continua endereço.
        assert_eq!(
            ler_entrada("serginho"),
            Entrada::Endereco("serginho".to_owned())
        );
    }
}
