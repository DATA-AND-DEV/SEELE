//! O código de um servidor: o link curto de um convite (ADR 0069).
//!
//! O link completo de um servidor guardado leva endereço, `alt=`, `enc=`, o
//! `fp=` de 64 caracteres e o `v=`, e foi cortado numa conversa: o amigo não
//! entrou. O código é a forma curta da **identidade** do servidor, e não do
//! endereço: quem o tem acha o servidor no ponto de encontro e confere, contra
//! o próprio código, a impressão que o ponto devolve. **Este módulo é o único
//! lugar que deriva, formata, lê e confere um código de servidor**, e mora no
//! `seele-proto` porque o servidor, o app e a página precisam dele (ADR 0002).
//!
//! # A forma, congelada para sempre
//!
//! - **Derivação:** os **primeiros 95 bits da impressão digital** do servidor
//!   (o SHA-256 do DER do certificado longo, os mesmos 32 bytes do `fp=` e do
//!   `a=fingerprint`, ADR 0063), em 19 símbolos de base32 Crockford.
//! - **Verificador:** um 20º símbolo, por **Luhn mod 32** sobre os 19, o mesmo
//!   algoritmo do código de uma pessoa ([`crate::codigo`]): pega toda troca de
//!   um símbolo e toda inversão de dois vizinhos, menos a do par de valores 0 e
//!   31.
//! - **Exibição:** `XXXXX-XXXXX-XXXXX-XXXXX`. Quatro grupos de **cinco**: é o
//!   que o separa, à vista, do código de uma pessoa, que são quatro de quatro.
//! - **Leitura:** a do código de uma pessoa (maiúsculas ou minúsculas, sem
//!   hífen nem espaço; O vale 0, I e L valem 1; U é recusado), com exatamente
//!   20 símbolos.
//!
//! # Por que truncar a impressão, e não um hash novo dela
//!
//! O código de uma pessoa é um hash da chave porque a chave é o que existe. Aqui
//! a impressão **já é** um hash (do certificado), e truncá-la tem uma
//! consequência que um hash novo não teria: os 64 primeiros bits do código são
//! os 16 caracteres hexadecimais com que [`crate::encontro::Marcas::do_servidor`]
//! já forma as marcas do quarto. Quem tem só o código acha o servidor no ponto
//! sem verbo novo e sem registro novo ([`CodigoDoServidor::marcas`]): o
//! servidor guardado continua se registrando como sempre se registrou.
//!
//! Derivação, verificador, alfabeto, exibição e leitura viram contrato público:
//! mudar qualquer um invalida todo código já distribuído. Os vetores ficam em
//! `vetores-de-codigo-do-servidor.json`, na raiz, conferidos por
//! `tests/vetores_de_codigo_do_servidor.rs` contra uma implementação de
//! referência independente, e os testes abaixo prendem cinco deles, calculados
//! fora do Rust.

use std::fmt;

use crate::codigo::{ler_simbolos, luhn_confere, luhn_gerar, simbolo, Leitura};
use crate::encontro::Marcas;

/// Quantos símbolos tem um código de servidor, com o verificador.
pub const SIMBOLOS: usize = 20;

/// Quantos símbolos são de dado: os 95 primeiros bits da impressão.
pub const SIMBOLOS_DE_DADO: usize = 19;

/// Quantos símbolos vão em cada grupo da exibição.
const POR_GRUPO: usize = 5;

/// O código de um servidor, guardado como o valor (0 a 31) de cada símbolo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CodigoDoServidor {
    valores: [u8; SIMBOLOS],
}

/// Por que um texto não é um código de servidor.
///
/// Uma casca decide a frase de cada caso (ADR 0012). [`Self::Verificador`] é o
/// «erro de digitação»: o texto tem a forma de um código, e um símbolo está
/// errado. Um tipo próprio, e não o [`crate::codigo::CodigoInvalido`], porque
/// o tamanho que se diz é outro, e porque uma casca que recebeu um erro de
/// código de servidor sabe que a pessoa estava entrando num servidor, e não
/// ligando para alguém.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CodigoDoServidorInvalido {
    /// Sem hífen e sem espaço, o texto não tem 20 símbolos.
    #[error("um código de servidor tem 20 símbolos, e este tem {simbolos}")]
    Tamanho {
        /// Quantos símbolos o texto tem.
        simbolos: usize,
    },
    /// Um caractere que não é do alfabeto.
    #[error("o caractere {caractere:?} não é de código")]
    Simbolo {
        /// O primeiro que não é.
        caractere: char,
    },
    /// Os 20 símbolos são do alfabeto, e o verificador não bate.
    #[error("o verificador do código não bate: um símbolo foi digitado errado")]
    Verificador,
}

impl CodigoDoServidor {
    /// O código do servidor cuja impressão digital (o SHA-256 do DER do
    /// certificado) é `impressao`.
    #[must_use]
    pub fn da_impressao(impressao: &[u8; 32]) -> Self {
        let mut valores = [0_u8; SIMBOLOS];
        let bits = noventa_e_cinco_bits(impressao);
        for (indice, valor) in valores.iter_mut().take(SIMBOLOS_DE_DADO).enumerate() {
            let deslocamento = 5 * (SIMBOLOS_DE_DADO - 1 - indice);
            *valor = u8::try_from((bits >> deslocamento) & 0x1F).unwrap_or(0);
        }
        let verificador = luhn_gerar(valores.get(..SIMBOLOS_DE_DADO).unwrap_or(&[]));
        if let Some(ultimo) = valores.last_mut() {
            *ultimo = verificador;
        }
        Self { valores }
    }

    /// O código da impressão escrita como o `fp=` a escreve: 64 caracteres
    /// hexadecimais, com qualquer caixa. `None` para outro texto.
    #[must_use]
    pub fn da_impressao_hex(texto: &str) -> Option<Self> {
        impressao_de_hex(texto).map(|impressao| Self::da_impressao(&impressao))
    }

    /// Lê um código como uma pessoa o digita.
    ///
    /// # Errors
    ///
    /// [`CodigoDoServidorInvalido`], que diz qual dos três casos é.
    pub fn ler(texto: &str) -> Result<Self, CodigoDoServidorInvalido> {
        let valores = ler_simbolos::<SIMBOLOS>(texto).map_err(|falha| match falha {
            Leitura::Simbolo(caractere) => CodigoDoServidorInvalido::Simbolo { caractere },
            Leitura::Tamanho(simbolos) => CodigoDoServidorInvalido::Tamanho { simbolos },
        })?;
        if !luhn_confere(&valores) {
            return Err(CodigoDoServidorInvalido::Verificador);
        }
        Ok(Self { valores })
    }

    /// Se `impressao` é a deste código: se os 95 primeiros bits dela são os
    /// dele.
    ///
    /// São 95 bits, e não a impressão inteira. O ADR 0069 diz o que isso custa
    /// a quem tenta se passar por um servidor. É a conferência da **primeira**
    /// entrada pelo código; depois dela, quem abre o link fixa a impressão
    /// inteira, e as voltas conferem 256 bits (no app, o pino sob o alvo
    /// `#CÓDIGO` e a impressão guardada na lista de servidores; na página, o
    /// servidor guardado pela impressão). Na primeira, a barreira é esta
    /// conferência mais o DTLS preso à impressão conferida.
    #[must_use]
    pub fn confere_impressao(&self, impressao: &[u8; 32]) -> bool {
        Self::da_impressao(impressao) == *self
    }

    /// [`Self::confere_impressao`], com a impressão em hexadecimal. Um texto
    /// que não é uma impressão não confere.
    #[must_use]
    pub fn confere_impressao_hex(&self, texto: &str) -> bool {
        impressao_de_hex(texto).is_some_and(|impressao| self.confere_impressao(&impressao))
    }

    /// As marcas do servidor no quarto, tiradas do código: as mesmas que
    /// [`Marcas::do_servidor`] tira da impressão inteira.
    #[must_use]
    pub fn marcas(&self) -> Marcas {
        Marcas::do_codigo_do_servidor(self)
    }

    /// Os 64 primeiros bits da impressão, como os 16 caracteres hexadecimais
    /// **minúsculos** que o `fp=` traz no começo: o prefixo das marcas
    /// ([`Marcas::do_codigo_do_servidor`]). O ponto compara a marca byte a
    /// byte, e a impressão do servidor é escrita em minúsculas
    /// (`transport::certificate_fingerprint`).
    pub(crate) fn prefixo_das_marcas(&self) -> String {
        let bits = self
            .valores
            .iter()
            .take(SIMBOLOS_DE_DADO)
            .fold(0_u128, |bits, valor| (bits << 5) | u128::from(*valor));
        // Dos 95, os 64 de cima.
        let primeiros = u64::try_from(bits >> (5 * SIMBOLOS_DE_DADO - 64)).unwrap_or(0);
        format!("{primeiros:016x}")
    }
}

impl fmt::Display for CodigoDoServidor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (indice, valor) in self.valores.iter().enumerate() {
            if indice > 0 && indice % POR_GRUPO == 0 {
                f.write_str("-")?;
            }
            write!(f, "{}", simbolo(*valor))?;
        }
        Ok(())
    }
}

/// Quantos símbolos, no mínimo, um texto na forma de exibição precisa ter
/// para o comprimento errado ser dito como erro de código de servidor: um a
/// mais que o código de uma pessoa (16), que tem a leitura dele.
pub const MINIMO_DO_CODIGO_ERRADO: usize = 17;

/// Se `texto` está na forma em que o produto escreve um código de servidor
/// (`XXXXX-XXXXX-XXXXX-XXXXX`), com qualquer número de símbolos a partir de
/// [`MINIMO_DO_CODIGO_ERRADO`]: grupos separados por hífen ou espaço (os
/// separadores que a leitura do código ignora), feitos só de letras e números
/// ASCII, pelo menos quatro grupos, e todos de exatamente cinco menos o último,
/// que tem de um a cinco.
///
/// **A regra única** de quando um texto com separador é lido como código de
/// servidor (com erro, se for o caso), e não como nome de máquina: a do texto
/// colado solto (`seele_sessao::entrada`) e a do convite curto
/// `seele://CÓDIGO` ([`crate::uri::link_curto_do_texto`]). Um nome de máquina
/// com quatro ou mais grupos de exatamente cinco é raro o bastante para a
/// frase certa valer mais. Só letras e números ASCII nos grupos: um texto com
/// `.`, `:`, `[`, `]` ou `/` nunca está nesta forma.
#[must_use]
pub fn na_forma_de_exibicao(texto: &str) -> bool {
    let grupos: Vec<&str> = texto
        .split(|c: char| c == '-' || c.is_whitespace())
        .filter(|grupo| !grupo.is_empty())
        .collect();
    let Some((ultimo, antes)) = grupos.split_last() else {
        return false;
    };
    let so_de_codigo = grupos
        .iter()
        .all(|grupo| grupo.chars().all(|c| c.is_ascii_alphanumeric()));
    let simbolos: usize = grupos.iter().map(|grupo| grupo.len()).sum();
    grupos.len() >= 4
        && so_de_codigo
        && antes.iter().all(|grupo| grupo.len() == POR_GRUPO)
        && (1..=POR_GRUPO).contains(&ultimo.len())
        && simbolos >= MINIMO_DO_CODIGO_ERRADO
}

/// Os 95 primeiros bits de `impressao`, alinhados à direita.
fn noventa_e_cinco_bits(impressao: &[u8; 32]) -> u128 {
    let mut primeiros = [0_u8; 16];
    if let (Some(destino), Some(doze)) = (primeiros.get_mut(4..), impressao.get(..12)) {
        destino.copy_from_slice(doze);
    }
    // Os 96 primeiros bits, alinhados à direita; os 95 que importam são os
    // mais significativos deles.
    u128::from_be_bytes(primeiros) >> 1
}

/// Os 32 bytes de uma impressão escrita em hexadecimal: exatamente 64
/// caracteres, com qualquer caixa. `None` para outro texto.
///
/// É a leitura do `fp=` em bytes, para quem precisa da impressão crua: o
/// código, e o `ATENDE` do servidor guardado, que a diz ao ponto (ADR 0069).
#[must_use]
pub fn impressao_de_hex(texto: &str) -> Option<[u8; 32]> {
    let bytes = texto.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut impressao = [0_u8; 32];
    for (byte, par) in impressao.iter_mut().zip(bytes.chunks_exact(2)) {
        let alto = char::from(*par.first()?).to_digit(16)?;
        let baixo = char::from(*par.get(1)?).to_digit(16)?;
        *byte = u8::try_from(alto * 16 + baixo).ok()?;
    }
    Some(impressao)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os vetores que uma implementação de referência **independente**, em
    /// Python, calculou em 30/11/2026 (os 95 primeiros bits da impressão,
    /// Crockford, Luhn mod 32), com o prefixo das marcas ao lado. A mesma
    /// implementação reproduz o vetor de zeros do código de uma pessoa
    /// (`CSM7-NBFR-CAYQ-EV4Y`), o que prova que o Luhn dela é o de
    /// [`crate::codigo`].
    const VETORES: [(&str, &str, &str, &str); 5] = [
        (
            "zeros",
            "0000000000000000000000000000000000000000000000000000000000000000",
            "00000-00000-00000-00000",
            "0000000000000000",
        ),
        (
            "ff",
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZK",
            "ffffffffffffffff",
        ),
        (
            "uns",
            "0101010101010101010101010101010101010101010101010101010101010101",
            "040G2-08104-0G208-1040A",
            "0101010101010101",
        ),
        (
            "contagem",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "000G4-0R40M-30E20-9185Y",
            "0001020304050607",
        ),
        (
            "exemplo",
            "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9",
            "7JYFP-0GJV9-SRZ2E-1AVFY",
            "3cbcfb0212da738f",
        ),
    ];

    fn impressao(hex: &str) -> [u8; 32] {
        impressao_de_hex(hex).expect("o vetor é uma impressão")
    }

    #[test]
    fn o_codigo_de_cada_impressao_e_o_da_referencia() {
        for (nome, hex, esperado, prefixo) in VETORES {
            let codigo = CodigoDoServidor::da_impressao(&impressao(hex));
            assert_eq!(
                codigo.to_string(),
                esperado,
                "o vetor {nome} divergiu da implementação de referência"
            );
            assert_eq!(codigo.prefixo_das_marcas(), prefixo, "{nome}");
            assert_eq!(CodigoDoServidor::da_impressao_hex(hex), Some(codigo));
            assert_eq!(
                CodigoDoServidor::da_impressao_hex(&hex.to_ascii_uppercase()),
                Some(codigo),
                "{nome}: o `fp=` em maiúsculas é a mesma impressão"
            );
        }
    }

    #[test]
    fn o_codigo_lido_e_o_mesmo_e_confere_a_impressao() {
        for (nome, hex, esperado, _) in VETORES {
            let lido = CodigoDoServidor::ler(esperado).unwrap();
            assert_eq!(
                lido,
                CodigoDoServidor::da_impressao(&impressao(hex)),
                "{nome}"
            );
            assert!(lido.confere_impressao(&impressao(hex)), "{nome}");
            assert!(lido.confere_impressao_hex(hex), "{nome}");
        }
        let exemplo = CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFY").unwrap();
        assert!(!exemplo.confere_impressao(&[0; 32]));
        assert!(!exemplo.confere_impressao_hex("não é uma impressão"));
    }

    /// **São 95 bits, e nem um a mais nem um a menos.** Mudar qualquer bit dos
    /// 95 primeiros muda o código; mudar o 96º, ou qualquer um depois dele,
    /// não muda. É o limite que o ADR 0069 escreve, dito por um teste.
    #[test]
    fn o_codigo_confere_os_95_primeiros_bits_e_so_eles() {
        let base = impressao(VETORES[4].1);
        let codigo = CodigoDoServidor::da_impressao(&base);
        for bit in 0..256_usize {
            let mut outra = base;
            outra[bit / 8] ^= 0x80 >> (bit % 8);
            assert_eq!(
                codigo.confere_impressao(&outra),
                bit >= 95,
                "trocar o bit {bit} da impressão"
            );
        }
    }

    #[test]
    fn a_leitura_e_tolerante_ao_que_uma_pessoa_digita() {
        let certo = CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFY").unwrap();
        for variante in [
            "7jyfp-0gjv9-srz2e-1avfy",
            "7JYFP0GJV9SRZ2E1AVFY",
            "7JYFP 0GJV9 SRZ2E 1AVFY",
            " 7jyfp 0gjv9-srz2e 1avfy ",
            // A exibição do código de uma pessoa (grupos de quatro) é só
            // pontuação: a leitura não depende dos grupos.
            "7JYF-P0GJ-V9SR-Z2E1-AVFY",
        ] {
            assert_eq!(
                CodigoDoServidor::ler(variante).unwrap(),
                certo,
                "{variante:?}"
            );
        }
        // O → 0, e I ou L → 1.
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-OGJV9-SRZ2E-IAVFY").unwrap(),
            certo
        );
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-lAVFY").unwrap(),
            certo
        );
    }

    #[test]
    fn o_que_nao_e_codigo_e_recusado_com_o_motivo() {
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVF"),
            Err(CodigoDoServidorInvalido::Tamanho { simbolos: 19 })
        );
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFYY"),
            Err(CodigoDoServidorInvalido::Tamanho { simbolos: 21 })
        );
        // O código de uma pessoa não é um código de servidor: 16 símbolos.
        assert_eq!(
            CodigoDoServidor::ler("CSM7-NBFR-CAYQ-EV4Y"),
            Err(CodigoDoServidorInvalido::Tamanho { simbolos: 16 })
        );
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFU"),
            Err(CodigoDoServidorInvalido::Simbolo { caractere: 'U' })
        );
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFÇ"),
            Err(CodigoDoServidorInvalido::Simbolo { caractere: 'Ç' })
        );
        // O último símbolo trocado: o verificador não bate.
        assert_eq!(
            CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFZ"),
            Err(CodigoDoServidorInvalido::Verificador)
        );
    }

    /// O verificador pega **toda** troca de um símbolo, em toda posição.
    #[test]
    fn toda_troca_de_um_simbolo_e_pega() {
        for (nome, hex, _, _) in VETORES {
            let certo = CodigoDoServidor::da_impressao(&impressao(hex));
            for posicao in 0..SIMBOLOS {
                for valor in 0..32_u8 {
                    if valor == certo.valores[posicao] {
                        continue;
                    }
                    let mut errado = certo.valores;
                    errado[posicao] = valor;
                    assert!(
                        !luhn_confere(&errado),
                        "{nome}: trocar a posição {posicao} por {valor} passou"
                    );
                }
            }
        }
    }

    /// E toda inversão de dois vizinhos, menos a do par de valores 0 e 31 — a
    /// fraqueza conhecida do Luhn mod N, a mesma do código de uma pessoa. Em
    /// todas as posições vizinhas, e não numa só: são 20 símbolos, e o fator
    /// do Luhn alterna a partir da direita.
    #[test]
    fn toda_inversao_de_vizinhos_e_pega_menos_a_de_0_e_31() {
        for posicao in 0..SIMBOLOS - 1 {
            for a in 0..32_u8 {
                for b in 0..32_u8 {
                    if a == b {
                        continue;
                    }
                    let mut valores = [0_u8; SIMBOLOS];
                    valores[posicao] = a;
                    valores[posicao + 1] = b;
                    if posicao + 1 < SIMBOLOS_DE_DADO {
                        valores[SIMBOLOS - 1] = luhn_gerar(&valores[..SIMBOLOS_DE_DADO]);
                    } else if !luhn_confere(&valores) {
                        // A inversão que alcança o verificador só se mede num
                        // código que fecha: aqui o par (a, b) não é um.
                        continue;
                    }
                    let mut invertido = valores;
                    invertido.swap(posicao, posicao + 1);
                    let fraqueza = (a == 0 && b == 31) || (a == 31 && b == 0);
                    assert_eq!(
                        luhn_confere(&invertido),
                        fraqueza,
                        "inverter {a} e {b} nas posições {posicao} e {}",
                        posicao + 1
                    );
                }
            }
        }
    }

    /// **As marcas do código são as da impressão inteira**: quem tem só o
    /// código pergunta ao quarto pelas mesmas marcas com que o servidor
    /// guardado se registra (`Marcas::do_servidor`, com o `fp=` que ele
    /// escreve, em minúsculas). Uma impressão que chega em maiúsculas dá o
    /// mesmo código, e o código dá as marcas da impressão **minusculizada**,
    /// que é a que o servidor escreve e registra: `Marcas::do_servidor` não
    /// normaliza a caixa, e o ponto compara a marca byte a byte.
    #[test]
    fn as_marcas_do_codigo_sao_as_da_impressao_inteira() {
        let mut impressoes: Vec<String> = VETORES.iter().map(|v| v.1.to_owned()).collect();
        // E impressões sem padrão nenhum: os SHA-256 de alguns textos.
        for semente in 0..64_u8 {
            use sha2::{Digest, Sha256};
            let digest: [u8; 32] = Sha256::digest([semente]).into();
            impressoes.push(digest.iter().map(|b| format!("{b:02x}")).collect());
        }
        for hex in impressoes {
            let codigo = CodigoDoServidor::da_impressao_hex(&hex).unwrap();
            assert_eq!(
                codigo.marcas(),
                Marcas::do_servidor(&hex).unwrap(),
                "as marcas do código de {hex} não são as da impressão"
            );
            // E depois de escrito e lido de volta, que é o caminho de quem
            // recebeu o código numa conversa.
            let relido = CodigoDoServidor::ler(&codigo.to_string()).unwrap();
            assert_eq!(relido.marcas(), Marcas::do_servidor(&hex).unwrap());
            // E com a impressão em maiúsculas: as marcas são as da minúscula.
            let maiuscula = CodigoDoServidor::da_impressao_hex(&hex.to_ascii_uppercase()).unwrap();
            assert_eq!(maiuscula, codigo);
            assert_eq!(
                maiuscula.marcas(),
                Marcas::do_servidor(&hex.to_ascii_lowercase()).unwrap()
            );
        }
    }

    #[test]
    fn a_impressao_em_hex_tem_64_caracteres_hexadecimais() {
        assert_eq!(impressao_de_hex(&"ab".repeat(32)), Some([0xAB; 32]));
        assert_eq!(impressao_de_hex(&"AB".repeat(32)), Some([0xAB; 32]));
        for torto in [
            "ab".repeat(31),
            "ab".repeat(33),
            format!("{}g", "a".repeat(63)),
            format!("{}é", "a".repeat(62)),
            format!("+{}", "a".repeat(63)),
            String::new(),
        ] {
            assert_eq!(impressao_de_hex(&torto), None, "{torto:?}");
        }
    }

    #[test]
    fn a_exibicao_sao_quatro_grupos_de_cinco() {
        let texto = CodigoDoServidor::da_impressao(&[0x5A; 32]).to_string();
        let grupos: Vec<&str> = texto.split('-').collect();
        assert_eq!(grupos.len(), 4, "{texto}");
        assert!(grupos.iter().all(|grupo| grupo.len() == 5), "{texto}");
    }
}
