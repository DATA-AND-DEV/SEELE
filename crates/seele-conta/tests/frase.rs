//! A frase de 24 palavras: os vetores oficiais do BIP39, a lista oficial em
//! português, a ida e a volta, a correção de palavra e o sorteio de posições.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::frase::{self, ErroDaFrase, Frase, PALAVRAS_NA_FRASE};
use seele_conta::Aleatorio;
use sha2::{Digest, Sha256};

fn hex(texto: &str) -> [u8; 32] {
    let mut saida = [0u8; 32];
    for (i, byte) in saida.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&texto[2 * i..2 * i + 2], 16).unwrap();
    }
    saida
}

/// Os vetores de 256 bits de `trezor/python-mnemonic/vectors.json`, a
/// referência do BIP39. São em inglês: provam que a conta (entropia → palavras
/// → entropia) é a do BIP39, pelo mesmo caminho que a frase portuguesa usa.
const VETORES_OFICIAIS: &[(&str, &str)] = &[
    (
        "0000000000000000000000000000000000000000000000000000000000000000",
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art",
    ),
    (
        "7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f",
        "legal winner thank year wave sausage worth useful legal winner thank year wave sausage worth useful legal winner thank year wave sausage worth title",
    ),
    (
        "8080808080808080808080808080808080808080808080808080808080808080",
        "letter advice cage absurd amount doctor acoustic avoid letter advice cage absurd amount doctor acoustic avoid letter advice cage absurd amount doctor acoustic bless",
    ),
    (
        "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
        "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo vote",
    ),
    (
        "68a79eaca2324873eacc50cb9c6eca8cc68ea5d936f98787c60c7ebc74e6ce7c",
        "hamster diagram private dutch cause delay private meat slide toddler razor book happy fancy gospel tennis maple dilemma loan word shrug inflict delay length",
    ),
    (
        "9f6a2878b2520799a44ef18bc7df394e7061a224d2c33cd015b157d746869863",
        "panda eyebrow bullet gorilla call smoke muffin taste mesh discover soft ostrich alcohol speed nation flash devote level hobby quick inner drive ghost inside",
    ),
    (
        "066dca1a2bb7e8a1db2832148ce9933eea0f3ac9548d793112d9a95c9407efad",
        "all hour make first leader extend hole alien behind guard gospel lava path output census museum junior mass reopen famous sing advance salt reform",
    ),
    (
        "f585c11aec520db57dd353c69554b21a89b20fb0650966fa0a9d6f74fd989d8f",
        "void come effort suffer camp survey warrior heavy shoot primary clutch crush open amazing screen patrol group space point ten exist slush involve unfold",
    ),
];

#[test]
fn os_vetores_oficiais_do_bip39_batem_nos_dois_sentidos() {
    for (entropia, frase_esperada) in VETORES_OFICIAIS {
        let chave = hex(entropia);
        let palavras = frase::palavras_na_lingua(frase::Lingua::Ingles, &chave);
        assert_eq!(palavras.join(" "), *frase_esperada, "entropia {entropia}");
        let volta = frase::chave_na_lingua(frase::Lingua::Ingles, frase_esperada).unwrap();
        assert_eq!(volta, chave, "entropia {entropia}");
    }
}

/// O SHA-256 de `bitcoin/bips/bip-0039/portuguese.txt` (uma palavra por linha,
/// com `\n` no fim de cada uma). Se a lista embutida mudar uma letra, isto cai.
const SHA256_DA_LISTA_OFICIAL: &str =
    "2685e9c194c82ae67e10ba59d9ea5345a23dc093e92276fc5361f6667d79cd3f";

#[test]
fn a_lista_e_a_oficial_em_portugues() {
    let lista = frase::lista();
    assert_eq!(lista.len(), 2048);
    let mut texto = String::new();
    for palavra in lista {
        texto.push_str(palavra);
        texto.push('\n');
    }
    let resumo = Sha256::digest(texto.as_bytes());
    let resumo: String = resumo.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(resumo, SHA256_DA_LISTA_OFICIAL);
}

#[test]
fn a_chave_zerada_vira_abacate_e_a_checagem() {
    // 23 × a palavra 0, e a última leva 3 bits zerados e os 8 de checagem:
    // SHA-256 de 32 zeros começa com 0x66 = 102, «alinhar» na lista oficial.
    let frase = Frase::da_chave(&[0u8; 32]);
    let palavras = frase.palavras();
    assert_eq!(palavras.len(), PALAVRAS_NA_FRASE);
    assert!(palavras[..23].iter().all(|p| *p == "abacate"));
    assert_eq!(palavras[23], "alinhar");
}

#[test]
fn ida_e_volta_com_chaves_variadas() {
    let mut semente = 0x9e37_79b9_7f4a_7c15u64;
    for _ in 0..200 {
        let mut chave = [0u8; 32];
        for byte in &mut chave {
            semente ^= semente << 13;
            semente ^= semente >> 7;
            semente ^= semente << 17;
            *byte = semente as u8;
        }
        let frase = Frase::da_chave(&chave);
        assert_eq!(frase.chave(), chave);
        let texto = frase.palavras().join(" ");
        assert_eq!(frase::ler(&texto).unwrap(), chave);
    }
}

#[test]
fn ler_aceita_maiusculas_acentos_espacos_e_numeros_dos_blocos() {
    let chave = [7u8; 32];
    let palavras = Frase::da_chave(&chave).palavras();
    // Como alguém copia dos blocos numerados: «1. palavra», quebras de linha,
    // vírgulas, maiúsculas.
    let mut texto = String::new();
    for (i, palavra) in palavras.iter().enumerate() {
        texto.push_str(&format!("{}. {},\n  ", i + 1, palavra.to_uppercase()));
    }
    assert_eq!(frase::ler(&texto).unwrap(), chave);
    // Um acento que a lista não tem não muda a palavra.
    let com_acento = palavras.join(" ").replacen("a", "á", 1);
    assert_eq!(frase::ler(&com_acento).unwrap(), chave);
}

#[test]
fn ler_conta_as_palavras() {
    let palavras = Frase::da_chave(&[1u8; 32]).palavras();
    let curta = palavras[..23].join(" ");
    assert_eq!(
        frase::ler(&curta),
        Err(ErroDaFrase::Quantidade { achadas: 23 })
    );
    let longa = format!("{} abacate", palavras.join(" "));
    assert_eq!(
        frase::ler(&longa),
        Err(ErroDaFrase::Quantidade { achadas: 25 })
    );
}

#[test]
fn ler_aponta_todas_as_palavras_erradas_com_sugestao() {
    let palavras = Frase::da_chave(&[3u8; 32]).palavras();
    let mut erradas: Vec<String> = palavras.iter().map(|p| (*p).to_owned()).collect();
    erradas[0] = "abacatte".to_owned();
    erradas[5] = "xyzwq".to_owned();
    match frase::ler(&erradas.join(" ")) {
        Err(ErroDaFrase::Palavras(lista)) => {
            assert_eq!(lista.len(), 2);
            assert_eq!(lista[0].posicao, 1);
            assert_eq!(lista[0].palavra, "abacatte");
            assert_eq!(lista[0].sugestao, Some("abacate"));
            assert_eq!(lista[1].posicao, 6);
            assert_eq!(lista[1].sugestao, None);
        }
        outro => panic!("esperava palavras erradas, veio {outro:?}"),
    }
}

#[test]
fn ler_confere_a_checagem() {
    let mut palavras: Vec<&str> = Frase::da_chave(&[5u8; 32]).palavras().to_vec();
    // Trocar a primeira palavra por outra da lista quebra a checagem (com
    // 8 bits de checagem, uma troca passa com chance 1/256: a escolha abaixo é
    // fixa e conferida).
    palavras[0] = if palavras[0] == "zumbido" {
        "abacate"
    } else {
        "zumbido"
    };
    assert_eq!(frase::ler(&palavras.join(" ")), Err(ErroDaFrase::Checagem));
}

#[test]
fn sugerir_corrige_digitacao_e_completa_pelo_prefixo() {
    assert_eq!(frase::sugerir("abacate"), Some("abacate"));
    assert_eq!(frase::sugerir("ABACATE"), Some("abacate"));
    assert_eq!(frase::sugerir("abacat"), Some("abacate"));
    assert_eq!(frase::sugerir("abacte"), Some("abacate"));
    assert_eq!(frase::sugerir("zumbdo"), Some("zumbido"));
    assert_eq!(frase::sugerir("zool"), Some("zoologia"));
    assert_eq!(frase::sugerir("qwertyuiop"), None);
    assert_eq!(frase::sugerir(""), None);
}

#[test]
fn com_prefixo_lista_para_completar() {
    let lista = frase::com_prefixo("abac");
    assert_eq!(lista, &["abacate"]);
    assert!(frase::com_prefixo("ab").len() > 1);
    assert!(frase::com_prefixo("qqq").is_empty());
}

struct Contador(u8);

impl Aleatorio for Contador {
    fn preencher(&mut self, destino: &mut [u8]) {
        for byte in destino {
            self.0 = self.0.wrapping_mul(97).wrapping_add(13);
            *byte = self.0;
        }
    }
}

#[test]
fn o_sorteio_de_posicoes_da_posicoes_distintas_de_1_a_24_em_ordem() {
    let mut acaso = Contador(1);
    for quantas in [1, 3, 4, 24] {
        let posicoes = frase::sortear_posicoes(&mut acaso, quantas);
        assert_eq!(posicoes.len(), quantas);
        assert!(posicoes.windows(2).all(|par| par[0] < par[1]));
        assert!(posicoes.iter().all(|p| (1..=24).contains(p)));
    }
    // Pedir mais do que há devolve todas.
    assert_eq!(frase::sortear_posicoes(&mut acaso, 30).len(), 24);
}

#[test]
fn conferir_posicoes_compara_as_palavras_digitadas() {
    let frase = Frase::da_chave(&[9u8; 32]);
    let palavras = frase.palavras();
    let respostas = [(2, palavras[1]), (10, palavras[9]), (24, palavras[23])];
    assert!(frase.conferir(&respostas));
    let maiusculas = [(2, palavras[1].to_uppercase())];
    assert!(frase.conferir(&maiusculas));
    let errada = [(2, "zzz")];
    assert!(!frase.conferir(&errada));
    assert!(!frase.conferir(&[(0, palavras[0])]));
    assert!(!frase.conferir(&[(25, palavras[0])]));
}

#[test]
fn os_blocos_numerados_sao_seis_de_quatro() {
    let frase = Frase::da_chave(&[11u8; 32]);
    let blocos = frase.blocos();
    assert_eq!(blocos.len(), 6);
    assert_eq!(blocos[0][0].0, 1);
    assert_eq!(blocos[5][3].0, 24);
    assert_eq!(blocos[2][1].1, frase.palavras()[9]);
}
