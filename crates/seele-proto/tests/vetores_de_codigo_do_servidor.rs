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
    texto.push_str("  ]\n}\n");
    texto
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
             alguma impressão mudou: isso invalida todo código de servidor já \
             distribuído, e a mudança tem de ser desfeita (ADR 0069, «forma \
             congelada»).",
            caminho.display()
        );
    }
}
