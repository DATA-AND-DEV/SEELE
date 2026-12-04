//! A frase de recuperação: a chave da identidade escrita em 24 palavras.
//!
//! As 24 palavras **são** a chave de 32 bytes (256 bits) mais 8 bits de
//! checagem, pela conta do BIP39 e com a lista oficial em português (desenho
//! da conta, decisão 4). Quem já usa o SEELE ganha a frase sem mudar de
//! código, e a frase recria a identidade em qualquer aparelho, com ou sem o
//! serviço de contas.
//!
//! A lista portuguesa é toda em ASCII, sem acento, e as quatro primeiras
//! letras bastam para distinguir cada palavra. A leitura tira os acentos que
//! alguém digitar, ignora números e pontuação (quem copia dos blocos
//! numerados) e diz quais palavras não estão na lista, com a sugestão mais
//! próxima.

use bip39::{Error as ErroDoBip39, Language, Mnemonic};
use zeroize::Zeroize;

use crate::Aleatorio;

/// Quantas palavras tem a frase: 256 bits + 8 de checagem, 11 bits cada.
pub const PALAVRAS_NA_FRASE: usize = 24;

/// Em quantos blocos a tela mostra a frase, e de quantas palavras cada um.
pub const BLOCOS: usize = 6;
/// Palavras por bloco.
pub const POR_BLOCO: usize = PALAVRAS_NA_FRASE / BLOCOS;

/// A língua da lista. A frase do SEELE é sempre em português; o inglês existe
/// só para conferir a conta com os vetores oficiais do BIP39, que são em
/// inglês.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lingua {
    /// A lista oficial em português: a do SEELE.
    Portugues,
    /// A lista oficial em inglês, a dos vetores de teste do BIP39.
    Ingles,
}

impl Lingua {
    fn do_bip39(self) -> Language {
        match self {
            Lingua::Portugues => Language::Portuguese,
            Lingua::Ingles => Language::English,
        }
    }
}

/// A lista oficial em português, em ordem (2048 palavras).
pub fn lista() -> &'static [&'static str; 2048] {
    Language::Portuguese.word_list()
}

/// A frase de uma chave, para mostrar e conferir.
///
/// Guarda a chave, e a apaga da memória ao sair de cena.
pub struct Frase {
    chave: [u8; 32],
    palavras: [&'static str; PALAVRAS_NA_FRASE],
}

impl Frase {
    /// A frase da chave da identidade.
    pub fn da_chave(chave: &[u8; 32]) -> Self {
        Self {
            chave: *chave,
            palavras: palavras_em_portugues(chave),
        }
    }

    /// As 24 palavras, em ordem.
    pub fn palavras(&self) -> [&'static str; PALAVRAS_NA_FRASE] {
        self.palavras
    }

    /// A chave que a frase escreve.
    pub fn chave(&self) -> [u8; 32] {
        self.chave
    }

    /// As palavras em seis blocos de quatro, cada uma com a posição (de 1 a
    /// 24), como a tela mostra.
    pub fn blocos(&self) -> [[(usize, &'static str); POR_BLOCO]; BLOCOS] {
        let mut blocos = [[(0, ""); POR_BLOCO]; BLOCOS];
        for (i, palavra) in self.palavras.iter().enumerate() {
            if let Some(lugar) = blocos
                .get_mut(i / POR_BLOCO)
                .and_then(|bloco| bloco.get_mut(i % POR_BLOCO))
            {
                *lugar = (i + 1, *palavra);
            }
        }
        blocos
    }

    /// Confere as palavras que a pessoa digitou nas posições sorteadas
    /// ([`sortear_posicoes`]). Posições contam de 1. Maiúsculas e acentos não
    /// importam. Sem resposta nenhuma, não confere.
    pub fn conferir<S: AsRef<str>>(&self, respostas: &[(usize, S)]) -> bool {
        !respostas.is_empty()
            && respostas.iter().all(|(posicao, digitada)| {
                posicao
                    .checked_sub(1)
                    .and_then(|i| self.palavras.get(i))
                    .is_some_and(|certa| normalizar(digitada.as_ref()) == *certa)
            })
    }
}

impl Drop for Frase {
    fn drop(&mut self) {
        self.chave.zeroize();
    }
}

impl std::fmt::Debug for Frase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Nunca as palavras: elas são a chave.
        f.write_str("Frase(…)")
    }
}

/// As 24 palavras de uma chave na língua dada.
pub fn palavras_na_lingua(lingua: Lingua, chave: &[u8; 32]) -> [&'static str; PALAVRAS_NA_FRASE] {
    let mut palavras = [""; PALAVRAS_NA_FRASE];
    // 32 bytes são sempre uma entropia válida para o BIP39 (256 bits).
    if let Ok(frase) = Mnemonic::from_entropy_in(lingua.do_bip39(), chave) {
        for (lugar, palavra) in palavras.iter_mut().zip(frase.words()) {
            *lugar = palavra;
        }
    }
    palavras
}

/// As 24 palavras de uma chave na lista portuguesa, pela conta do BIP39 feita
/// aqui: os 256 bits da chave e os 8 primeiros do SHA-256 dela, de 11 em 11
/// bits, cada grupo o índice de uma palavra. É o mesmo que
/// [`palavras_na_lingua`] em português (o teste `palavras_em_portugues_e_o_bip39`
/// confere), sem levar ao `.wasm` da página a lista inglesa nem a máquina do
/// `Mnemonic`, que a língua escolhida em tempo de execução arrastava.
fn palavras_em_portugues(chave: &[u8; 32]) -> [&'static str; PALAVRAS_NA_FRASE] {
    use sha2::{Digest, Sha256};
    let checagem = Sha256::digest(chave);
    let lista = lista();
    let bit = |i: usize| -> usize {
        let byte = chave
            .get(i / 8)
            .or_else(|| checagem.get(i / 8 - 32))
            .copied()
            .unwrap_or(0);
        usize::from((byte >> (7 - i % 8)) & 1)
    };
    let mut palavras = [""; PALAVRAS_NA_FRASE];
    for (n, lugar) in palavras.iter_mut().enumerate() {
        let indice = (0..11).fold(0, |acc, k| (acc << 1) | bit(n * 11 + k));
        *lugar = lista.get(indice).copied().unwrap_or("");
    }
    palavras
}

/// Uma palavra que não está na lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalavraErrada {
    /// A posição na frase, de 1 a 24.
    pub posicao: usize,
    /// A palavra como foi lida (já sem acento e em minúsculas).
    pub palavra: String,
    /// A palavra da lista mais próxima, se houver uma perto o bastante.
    pub sugestao: Option<&'static str>,
}

/// Por que um texto não é uma frase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDaFrase {
    /// Não são 24 palavras.
    Quantidade {
        /// Quantas palavras foram achadas.
        achadas: usize,
    },
    /// Palavras fora da lista, todas de uma vez, em ordem.
    Palavras(Vec<PalavraErrada>),
    /// As palavras estão na lista, mas a checagem não bate: alguma está
    /// trocada ou fora de ordem.
    Checagem,
}

/// Lê a frase digitada (ou colada) e devolve a chave da identidade.
///
/// A conta do BIP39 de volta, feita aqui na lista portuguesa como em
/// [`Frase::da_chave`]: o índice de cada palavra dá 11 bits, os 256 primeiros
/// são a chave e os 8 últimos têm de ser os 8 primeiros do SHA-256 dela. É o
/// mesmo que [`chave_na_lingua`] em português (o teste
/// `ler_em_portugues_e_o_bip39` confere), sem levar ao `.wasm` da página a
/// máquina do `Mnemonic` nem a lista inglesa.
pub fn ler(texto: &str) -> Result<[u8; 32], ErroDaFrase> {
    use sha2::{Digest, Sha256};
    let lista = lista();
    let mut palavras = separar(texto);
    let indices = indices_na_lista(lista, &palavras);
    palavras.zeroize();
    let mut indices = indices?;
    let mut bits = [0u8; 33];
    for (n, indice) in indices.iter().enumerate() {
        for k in 0..11 {
            let i = n * 11 + k;
            if (indice >> (10 - k)) & 1 == 1 {
                if let Some(byte) = bits.get_mut(i / 8) {
                    *byte |= 1 << (7 - i % 8);
                }
            }
        }
    }
    indices.zeroize();
    let mut chave = [0u8; 32];
    if let Some(bytes) = bits.get(..32) {
        chave.copy_from_slice(bytes);
    }
    let checagem = bits.get(32).copied();
    bits.zeroize();
    if Sha256::digest(chave).first().copied() != checagem {
        chave.zeroize();
        return Err(ErroDaFrase::Checagem);
    }
    Ok(chave)
}

/// [`ler`] na língua dada, pelo `Mnemonic` do `bip39` (a conta de referência,
/// e a única para a lista inglesa dos vetores oficiais).
pub fn chave_na_lingua(lingua: Lingua, texto: &str) -> Result<[u8; 32], ErroDaFrase> {
    let mut palavras = separar(texto);
    let conferidas = indices_na_lista(lingua.do_bip39().word_list(), &palavras).map(|_| ());
    let mut juntas = palavras.join(" ");
    palavras.zeroize();
    let lida = conferidas.map(|()| Mnemonic::parse_in_normalized(lingua.do_bip39(), &juntas));
    juntas.zeroize();
    let frase = lida?.map_err(|erro| match erro {
        ErroDoBip39::BadWordCount(achadas) => ErroDaFrase::Quantidade { achadas },
        _ => ErroDaFrase::Checagem,
    })?;
    let (entropia, tamanho) = frase.to_entropy_array();
    let mut chave = [0u8; 32];
    match entropia.get(..tamanho) {
        Some(bytes) if tamanho == 32 => chave.copy_from_slice(bytes),
        _ => return Err(ErroDaFrase::Checagem),
    }
    Ok(chave)
}

/// O índice de cada palavra na lista; ou quantas palavras vieram, se não são
/// 24; ou todas as que não estão na lista, com a sugestão de cada uma.
fn indices_na_lista(
    lista: &'static [&'static str; 2048],
    palavras: &[String],
) -> Result<[usize; PALAVRAS_NA_FRASE], ErroDaFrase> {
    if palavras.len() != PALAVRAS_NA_FRASE {
        return Err(ErroDaFrase::Quantidade {
            achadas: palavras.len(),
        });
    }
    let mut indices = [0usize; PALAVRAS_NA_FRASE];
    let mut erradas = Vec::new();
    for (i, (palavra, lugar)) in palavras.iter().zip(indices.iter_mut()).enumerate() {
        match lista.binary_search(&palavra.as_str()) {
            Ok(indice) => *lugar = indice,
            Err(_) => erradas.push(PalavraErrada {
                posicao: i + 1,
                palavra: palavra.clone(),
                sugestao: sugerir_na_lista(lista, palavra),
            }),
        }
    }
    if erradas.is_empty() {
        Ok(indices)
    } else {
        indices.zeroize();
        Err(ErroDaFrase::Palavras(erradas))
    }
}

/// A palavra da lista mais próxima do que foi digitado: ela mesma, se está na
/// lista; a única que começa assim (três letras ou mais); ou a de menor
/// distância de edição, se a distância for pequena (uma letra até sete
/// letras, duas acima). Longe de tudo, nenhuma.
pub fn sugerir(digitada: &str) -> Option<&'static str> {
    let palavra = normalizar(digitada);
    sugerir_na_lista(lista(), &palavra)
}

/// As palavras da lista que começam com `prefixo`, para completar enquanto a
/// pessoa digita.
pub fn com_prefixo(prefixo: &str) -> &'static [&'static str] {
    prefixadas(lista(), &normalizar(prefixo))
}

/// Sorteia `quantas` posições distintas, de 1 a 24, em ordem crescente, para
/// a pessoa confirmar que anotou a frase. Pedir mais de 24 devolve as 24.
pub fn sortear_posicoes(acaso: &mut impl Aleatorio, quantas: usize) -> Vec<usize> {
    let mut posicoes: Vec<usize> = (1..=PALAVRAS_NA_FRASE).collect();
    let quantas = quantas.min(PALAVRAS_NA_FRASE);
    // Fisher–Yates parcial, com sorteio sem viés por rejeição.
    for i in 0..quantas {
        let restam = PALAVRAS_NA_FRASE - i;
        let j = i + sortear_abaixo(acaso, restam);
        posicoes.swap(i, j);
    }
    posicoes.truncate(quantas);
    posicoes.sort_unstable();
    posicoes
}

/// Um número uniforme em `0..n`, para `n` de 1 a 256.
fn sortear_abaixo(acaso: &mut impl Aleatorio, n: usize) -> usize {
    let teto = 256 - (256 % n);
    loop {
        let mut byte = [0u8; 1];
        acaso.preencher(&mut byte);
        let valor = usize::from(byte[0]);
        if valor < teto {
            return valor % n;
        }
    }
}

fn prefixadas<'a>(lista: &'a [&'static str], prefixo: &str) -> &'a [&'static str] {
    let inicio = lista.partition_point(|palavra| *palavra < prefixo);
    let resto = lista.get(inicio..).unwrap_or_default();
    let fim = resto.partition_point(|palavra| palavra.starts_with(prefixo));
    resto.get(..fim).unwrap_or_default()
}

fn sugerir_na_lista(lista: &'static [&'static str; 2048], palavra: &str) -> Option<&'static str> {
    if palavra.is_empty() {
        return None;
    }
    if let Ok(i) = lista.binary_search(&palavra) {
        return lista.get(i).copied();
    }
    if palavra.chars().count() >= 3 {
        if let [unica] = prefixadas(lista, palavra) {
            return Some(unica);
        }
    }
    let limite = if palavra.chars().count() <= 7 { 1 } else { 2 };
    let mut melhor: Option<(usize, &'static str)> = None;
    for candidata in lista {
        let distancia = distancia(palavra, candidata);
        if distancia <= limite && melhor.is_none_or(|(d, _)| distancia < d) {
            melhor = Some((distancia, candidata));
        }
    }
    melhor.map(|(_, palavra)| palavra)
}

/// Distância de edição com transposição de vizinhas (Damerau restrita): o
/// erro de digitação mais comum, «abcate» por «abacte», conta 1.
fn distancia(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let largura = b.len() + 1;
    let mut tabela = vec![0usize; (a.len() + 1) * largura];
    let celula = |i: usize, j: usize| i * largura + j;
    for i in 0..=a.len() {
        if let Some(c) = tabela.get_mut(celula(i, 0)) {
            *c = i;
        }
    }
    for j in 0..=b.len() {
        if let Some(c) = tabela.get_mut(celula(0, j)) {
            *c = j;
        }
    }
    let ler = |tabela: &[usize], i: usize, j: usize| tabela.get(celula(i, j)).copied().unwrap_or(0);
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let ai = a.get(i - 1);
            let bj = b.get(j - 1);
            let custo = usize::from(ai != bj);
            let mut valor = (ler(&tabela, i - 1, j) + 1)
                .min(ler(&tabela, i, j - 1) + 1)
                .min(ler(&tabela, i - 1, j - 1) + custo);
            if i > 1 && j > 1 && ai == b.get(j - 2) && a.get(i - 2) == bj {
                valor = valor.min(ler(&tabela, i - 2, j - 2) + 1);
            }
            if let Some(c) = tabela.get_mut(celula(i, j)) {
                *c = valor;
            }
        }
    }
    ler(&tabela, a.len(), b.len())
}

/// Tira o acento de uma letra minúscula do português.
fn sem_acento(letra: char) -> char {
    match letra {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        outra => outra,
    }
}

/// Uma palavra em minúsculas e sem acento, e sem o que não é letra.
fn normalizar(palavra: &str) -> String {
    palavra
        .chars()
        .flat_map(char::to_lowercase)
        .map(sem_acento)
        .filter(|c| c.is_alphabetic())
        .collect()
}

/// As palavras de um texto: letras juntas são uma palavra; números,
/// pontuação, espaço e quebra de linha separam (e os números dos blocos
/// numerados somem).
fn separar(texto: &str) -> Vec<String> {
    let mut palavras = Vec::new();
    let mut atual = String::new();
    for letra in texto.chars().flat_map(char::to_lowercase).map(sem_acento) {
        if letra.is_alphabetic() {
            atual.push(letra);
        } else if !atual.is_empty() {
            palavras.push(std::mem::take(&mut atual));
        }
    }
    if !atual.is_empty() {
        palavras.push(atual);
    }
    palavras
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn distancia_conta_troca_insercao_remocao_e_transposicao() {
        assert_eq!(distancia("abacate", "abacate"), 0);
        assert_eq!(distancia("abacatte", "abacate"), 1);
        assert_eq!(distancia("abacte", "abacate"), 1);
        assert_eq!(distancia("abcaate", "abacate"), 1);
        assert_eq!(distancia("xbacate", "abacate"), 1);
        assert_eq!(distancia("", "abc"), 3);
    }

    #[test]
    fn separar_tira_numeros_e_pontuacao() {
        assert_eq!(
            separar("1. Abacate,\n2) ÁBACO  3-zumbido"),
            ["abacate", "abaco", "zumbido"]
        );
    }

    #[test]
    fn palavras_em_portugues_e_o_bip39() {
        let mut chave = [0u8; 32];
        for semente in 0u32..512 {
            for (i, byte) in chave.iter_mut().enumerate() {
                *byte = (semente.wrapping_mul(2_654_435_761) >> (i % 24)) as u8 ^ i as u8;
            }
            assert_eq!(
                palavras_em_portugues(&chave),
                palavras_na_lingua(Lingua::Portugues, &chave),
                "semente {semente}"
            );
        }
        for fixa in [[0u8; 32], [0xff; 32], [0x42; 32]] {
            assert_eq!(
                palavras_em_portugues(&fixa),
                palavras_na_lingua(Lingua::Portugues, &fixa)
            );
        }
    }

    #[test]
    fn ler_em_portugues_e_o_bip39() {
        let lista = lista();
        let mut chave = [0u8; 32];
        for semente in 0u32..512 {
            for (i, byte) in chave.iter_mut().enumerate() {
                *byte = (semente.wrapping_mul(2_654_435_761) >> (i % 24)) as u8 ^ i as u8;
            }
            let palavras = palavras_em_portugues(&chave);
            let texto = palavras.join(" ");
            assert_eq!(ler(&texto), Ok(chave), "semente {semente}");
            assert_eq!(ler(&texto), chave_na_lingua(Lingua::Portugues, &texto));
            // Uma palavra trocada por outra da lista: os dois recusam (ou os
            // dois aceitam, a chance de 1/256 da checagem) com a mesma chave.
            let posicao = semente as usize % PALAVRAS_NA_FRASE;
            let mut trocadas = palavras;
            trocadas[posicao] = lista[(semente as usize * 7 + 1) % 2048];
            let trocado = trocadas.join(" ");
            assert_eq!(
                ler(&trocado),
                chave_na_lingua(Lingua::Portugues, &trocado),
                "semente {semente}"
            );
        }
        for fixa in [[0u8; 32], [0xff; 32], [0x42; 32]] {
            let texto = palavras_em_portugues(&fixa).join(" ");
            assert_eq!(ler(&texto), Ok(fixa));
        }
    }

    #[test]
    fn a_lista_esta_em_ordem_para_a_busca_binaria() {
        assert!(lista().windows(2).all(|par| par[0] < par[1]));
        assert!(Language::English
            .word_list()
            .windows(2)
            .all(|par| par[0] < par[1]));
    }
}
