//! Os vetores do código de um servidor, e das marcas que ele dá no quarto, para
//! quem reimplementar a derivação fora daqui — a página, um indexador, um
//! teste de campo — provar que não divergiu (ADR 0069, no molde dos vetores do
//! código de uma pessoa, `vetores_de_codigo.rs`).
//!
//! Duas conferências, e as duas reprovam:
//!
//! 1. **Contra uma implementação de referência independente**, escrita aqui de
//!    outro jeito: a impressão vira um texto de bits, os 95 primeiros são
//!    cortados de cinco em cinco, e o verificador é achado **por busca** (o
//!    único símbolo que faz a soma de Luhn fechar), e não pela fórmula de
//!    `luhn_gerar`. As marcas saem do texto hexadecimal da impressão, por
//!    `Marcas::do_servidor`, e não do código. Duas implementações concordando é
//!    o que separa um vetor de um espelho do código.
//! 2. **Contra o arquivo comitado**, `vetores-de-codigo-do-servidor.json`, na
//!    raiz. O teste **escreve** o arquivo e reprova se o comitado divergir: é
//!    essa ordem que impede alguém de editar um código até o teste passar. E
//!    como a forma é congelada para sempre, um vetor que mude de valor é um
//!    código distribuído que deixou de valer: a resposta certa é desfazer a
//!    mudança, e não comitar o arquivo novo.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::path::PathBuf;

use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::encontro::Marcas;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Os casos, e por que cada um está aqui.
fn casos() -> Vec<(&'static str, [u8; 32])> {
    let mut contagem = [0_u8; 32];
    for (indice, byte) in contagem.iter_mut().enumerate() {
        *byte = u8::try_from(indice).expect("32 cabe num byte");
    }
    let mut exemplo = [0_u8; 32];
    let texto = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    for (indice, byte) in exemplo.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&texto[2 * indice..2 * indice + 2], 16).expect("hex");
    }
    vec![
        // Os dois extremos de bytes.
        ("zeros", [0; 32]),
        ("ff", [0xFF; 32]),
        // Impressões sem padrão de byte repetido.
        ("uns", [1; 32]),
        ("contagem", contagem),
        // A impressão de exemplo dos documentos e dos testes do encontro.
        ("exemplo", exemplo),
    ]
}

/// A implementação de referência, independente de `CodigoDoServidor`.
mod referencia {
    const ALFABETO: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

    /// Se a sequência inteira, com o verificador no fim, fecha no Luhn mod 32:
    /// da direita para a esquerda, um símbolo sim e outro não é dobrado, e o
    /// dobro é reduzido somando os seus «dígitos» na base 32.
    fn fecha(valores: &[u32]) -> bool {
        let soma: u32 = valores
            .iter()
            .rev()
            .enumerate()
            .map(|(posicao, valor)| {
                if posicao % 2 == 1 {
                    let dobro = 2 * valor;
                    dobro / 32 + dobro % 32
                } else {
                    *valor
                }
            })
            .sum();
        soma.is_multiple_of(32)
    }

    /// O código da impressão, como texto de exibição.
    pub(super) fn codigo(impressao: &[u8; 32]) -> String {
        let bits: String = impressao.iter().map(|byte| format!("{byte:08b}")).collect();
        let mut valores: Vec<u32> = (0..19)
            .map(|indice| {
                u32::from_str_radix(&bits[5 * indice..5 * indice + 5], 2).expect("cinco bits")
            })
            .collect();
        let verificador = (0..32)
            .find(|candidato| {
                let mut com = valores.clone();
                com.push(*candidato);
                fecha(&com)
            })
            .expect("algum símbolo fecha a soma");
        valores.push(verificador);
        let simbolos: Vec<char> = valores
            .iter()
            .map(|valor| ALFABETO.as_bytes()[*valor as usize] as char)
            .collect();
        simbolos
            .chunks(5)
            .map(|grupo| grupo.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("-")
    }
}

#[test]
fn cada_codigo_e_o_da_referencia_independente() {
    for (nome, impressao) in casos() {
        let codigo = CodigoDoServidor::da_impressao(&impressao);
        assert_eq!(
            codigo.to_string(),
            referencia::codigo(&impressao),
            "o vetor {nome} divergiu da implementação de referência"
        );
        assert_eq!(
            codigo.marcas(),
            Marcas::do_servidor(&hex(&impressao)).expect("uma impressão dá marcas"),
            "as marcas do código de {nome} não são as da impressão"
        );
    }
}

fn montar_json() -> String {
    use std::fmt::Write as _;
    let mut texto = String::from(
        "{\n  \"gerado_por\": \"seele-proto CodigoDoServidor::da_impressao\",\n  \"vetores\": [\n",
    );
    let todos = casos();
    for (indice, (nome, impressao)) in todos.iter().enumerate() {
        let codigo = CodigoDoServidor::da_impressao(impressao);
        let marcas = codigo.marcas();
        let virgula = if indice + 1 == todos.len() { "" } else { "," };
        let _ = writeln!(
            texto,
            "    {{ \"nome\": {nome:?}, \"impressao\": \"{}\", \"codigo\": \"{codigo}\", \"aviso\": \"{}\", \"escuta\": \"{}\", \"servidor\": \"{}\" }}{virgula}",
            hex(impressao),
            marcas.aviso().texto(),
            marcas.escuta().texto(),
            marcas.servidor().texto()
        );
    }
    // **Os convites curtos** (emenda de 30/11/2026 ao ADR 0069): vetores novos
    // de link, à parte, sem tocar nos de código acima, que são congelados. Só a
    // forma `seele://`: a do navegador leva a origem, que mora num lugar só.
    texto.push_str("  ],\n  \"convites_curtos\": [\n");
    let links = convites_curtos();
    for (indice, (nome, link)) in links.iter().enumerate() {
        let virgula = if indice + 1 == links.len() { "" } else { "," };
        let _ = writeln!(
            texto,
            "    {{ \"nome\": {nome:?}, \"link\": {link:?} }}{virgula}"
        );
    }
    // **O convite curto com a chave** (`cego=`, ADR 0076, lido desde a
    // 2.0.3): outra lista, acrescentada depois das congeladas.
    texto.push_str("  ],\n  \"convites_curtos_cegos\": [\n");
    let cegos = convites_curtos_cegos();
    for (indice, (nome, link)) in cegos.iter().enumerate() {
        let virgula = if indice + 1 == cegos.len() { "" } else { "," };
        let _ = writeln!(
            texto,
            "    {{ \"nome\": {nome:?}, \"link\": {link:?} }}{virgula}"
        );
    }
    texto.push_str("  ]\n}\n");
    texto
}

/// Os convites curtos com o segredo do convite com a chave (`cego=`).
fn convites_curtos_cegos() -> Vec<(String, String)> {
    use seele_proto::uri::LinkCurto;
    casos()
        .into_iter()
        .map(|(nome, impressao)| {
            let link = LinkCurto::novo(CodigoDoServidor::da_impressao(&impressao))
                .com_token("7K4MNPQRSTVWXYZ23456")
                .com_segredo_cego([7; 32])
                .com_voice_room(2)
                .com_versao("2.0")
                .link_do_app()
                .expect("o token é do alfabeto");
            (format!("{nome}-cego"), link)
        })
        .collect()
}

/// **O convite curto cego se lê de volta** com o segredo, e a forma dele é
/// congelada em literal, como a dos outros.
#[test]
fn o_convite_curto_cego_se_le_de_volta_e_nao_muda() {
    for (nome, link) in convites_curtos_cegos() {
        let lido = seele_proto::uri::convite_curto_do_texto(&link)
            .unwrap_or_else(|| panic!("{nome}: {link} não é convite curto"))
            .unwrap_or_else(|erro| panic!("{nome}: {link} não abre: {erro:?}"));
        assert_eq!(
            lido.segredo_cego,
            Some(seele_proto::uri::SegredoCego([7; 32])),
            "{nome}"
        );
    }
    let calculado = CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFY").expect("código");
    assert_eq!(
        seele_proto::uri::LinkCurto::novo(calculado)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_segredo_cego([7; 32])
            .com_voice_room(2)
            .com_versao("2.0")
            .link_do_app()
            .expect("o token é do alfabeto"),
        "seele://7JYFP-0GJV9-SRZ2E-1AVFY?convite=7K4MNPQRSTVWXYZ23456&cego=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc&room=2&v=2.0",
        "a forma congelada do convite curto cego mudou"
    );
}

/// Os convites curtos dos vetores: o código sozinho e com o convite, a sala e a
/// versão, de cada impressão dos casos.
fn convites_curtos() -> Vec<(String, String)> {
    use seele_proto::uri::LinkCurto;
    let mut links = Vec::new();
    for (nome, impressao) in casos() {
        let codigo = CodigoDoServidor::da_impressao(&impressao);
        let so = LinkCurto::novo(codigo)
            .link_do_app()
            .expect("sem token, não falha");
        let tudo = LinkCurto::novo(codigo)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_voice_room(2)
            .com_versao("2.0")
            .link_do_app()
            .expect("o token é do alfabeto");
        links.push((nome.to_owned(), so));
        links.push((format!("{nome}-com-convite"), tudo));
    }
    links
}

/// **Cada convite curto dos vetores se lê de volta** no código dele, e o mesmo
/// código com `fp=` é recusado como mistura de código e endereço.
#[test]
fn os_convites_curtos_se_leem_de_volta() {
    for ((nome, impressao), par) in casos().into_iter().zip(convites_curtos().chunks(2)) {
        let codigo = CodigoDoServidor::da_impressao(&impressao);
        for (_, link) in par {
            let lido = seele_proto::uri::convite_curto_do_texto(link)
                .unwrap_or_else(|| panic!("{nome}: {link} não é convite curto"))
                .unwrap_or_else(|erro| panic!("{nome}: {link} não abre: {erro:?}"));
            assert_eq!(lido.codigo, codigo, "{nome}");
        }
        // O código que fecha, com o `fp=`, é a mistura que a leitura recusa
        // (revisão do pacote C), e nunca um convite curto que abre.
        let misturado = format!("seele://{codigo}?fp={}", hex(&impressao));
        assert_eq!(
            seele_proto::uri::convite_curto_do_texto(&misturado),
            Some(Err(seele_proto::uri::ErroDoLinkCurto::MisturaComEndereco)),
            "{nome}"
        );
    }
}

fn caminho_do_arquivo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("vetores-de-codigo-do-servidor.json")
}

#[test]
fn os_vetores_comitados_batem_com_esta_implementacao() {
    let esperado = montar_json();
    let caminho = caminho_do_arquivo();

    let comitado = std::fs::read_to_string(&caminho).unwrap_or_default();
    if comitado != esperado {
        std::fs::write(&caminho, &esperado).expect("escrever os vetores");
        panic!(
            "vetores-de-codigo-do-servidor.json estava diferente e foi reescrito em {}.\n\
             Se o arquivo ainda não existia, comite-o. Se ele existia, o código de \
             alguma impressão, ou a forma de um convite curto, mudou: isso invalida \
             todo código e todo convite curto já distribuídos, e a mudança tem de \
             ser desfeita (ADR 0069, «forma congelada»). A regravação não conserta: \
             `os_vetores_fixos_nao_mudam` falha sempre que a forma muda.",
            caminho.display()
        );
    }
}

/// **A forma congelada, em literais** (revisão do pacote C): o teste de cima
/// regrava o JSON e só falha na primeira rodada; este falha sempre que o código
/// ou o convite curto de uma impressão mudar.
#[test]
fn os_vetores_fixos_nao_mudam() {
    use seele_proto::uri::LinkCurto;
    let fixos = [
        (
            [0_u8; 32],
            "00000-00000-00000-00000",
            "seele://00000-00000-00000-00000?convite=7K4MNPQRSTVWXYZ23456&room=2&v=2.0",
        ),
        (
            seele_proto::codigo_do_servidor::impressao_de_hex(
                "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9",
            )
            .expect("a impressão do exemplo"),
            "7JYFP-0GJV9-SRZ2E-1AVFY",
            "seele://7JYFP-0GJV9-SRZ2E-1AVFY?convite=7K4MNPQRSTVWXYZ23456&room=2&v=2.0",
        ),
    ];
    for (impressao, codigo, convite) in fixos {
        let calculado = CodigoDoServidor::da_impressao(&impressao);
        assert_eq!(calculado.to_string(), codigo, "o código congelado mudou");
        assert_eq!(
            LinkCurto::novo(calculado)
                .com_token("7K4MNPQRSTVWXYZ23456")
                .com_voice_room(2)
                .com_versao("2.0")
                .link_do_app()
                .expect("o token é do alfabeto"),
            convite,
            "a forma congelada do convite curto mudou"
        );
        assert_eq!(
            LinkCurto::novo(calculado).link_do_app().expect("sem token"),
            format!("seele://{codigo}")
        );
    }
}
