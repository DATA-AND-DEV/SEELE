//! O nome personalizado de um servidor (`seele://serginho`) e a assinatura do
//! apontamento que o serviço de nomes devolve.
//!
//! O desenho de hospedagem, nomes e Premium (pedaço B) guarda os nomes no
//! serviço de contas: cada nome aponta para o código de um servidor
//! ([`crate::codigo_do_servidor`], ADR 0069). Quem abre `seele://serginho`
//! pergunta ao serviço (`GET /v1/resolver/serginho`), recebe
//! `{nome, codigo, assinatura}`, confere a assinatura contra a chave pública
//! do serviço ([`conferir_apontamento`]) e segue com o código pelo caminho do
//! convite curto, que confere a impressão do servidor. **Este módulo é o único
//! lugar que diz o que é um nome e o que o serviço assina sobre ele**: o
//! serviço, o app e o painel usam as mesmas regras.
//!
//! # A forma de um nome
//!
//! - de [`MINIMO`] a [`MAXIMO`] caracteres de `[a-z0-9-]`;
//! - sem hífen no começo nem no fim;
//! - fora da lista de [`RESERVADOS`];
//! - e não pode ser o que o convite curto `seele://CÓDIGO`
//!   ([`crate::uri::convite_curto_do_texto`]) leria como código, nem com erro:
//!   com hífen, a forma de exibição
//!   ([`crate::codigo_do_servidor::na_forma_de_exibicao`]); sem hífen, 20
//!   símbolos seguidos do alfabeto, com o verificador certo ou errado. Um nome
//!   que fosse também um código teria duas leituras.
//!
//! A leitura aceita maiúsculas ASCII e as guarda em minúsculas: o nome vem de
//! uma URL, e a autoridade de uma URL não tem caixa. A forma canônica, a que se
//! guarda e a que se assina, é sempre a minúscula.
//!
//! # O que o serviço assina
//!
//! [`ROTULO_DA_RESOLUCAO`] ‖ o nome canônico ‖ o código em 20 símbolos **maiúsculos e sem
//! hífen** (20 bytes ASCII), a escrita canônica dos 20 símbolos do ADR 0069.
//! O código tem tamanho fixo e
//! fica no fim, então a mensagem se lê de um jeito só, mesmo com o nome de
//! tamanho variável. A assinatura viaja em base64url sem `=`. A chave é a
//! mesma da [`crate::credencial_premium`]; os dois rótulos não se encontram.

use std::fmt;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};

use crate::codigo_do_servidor::CodigoDoServidor;

/// O rótulo que vem antes do nome e do código na mensagem assinada.
pub const ROTULO_DA_RESOLUCAO: &[u8] = b"seele/nome/v1";

/// O menor nome, em caracteres.
pub const MINIMO: usize = 3;

/// O maior nome, em caracteres.
pub const MAXIMO: usize = 32;

/// Os nomes que ninguém reserva: os do próprio SEELE, os que confundem com um
/// endereço, e palavrões óbvios. A comparação é com o nome inteiro, e não com
/// um pedaço dele, para não recusar `assistente` por causa de uma sílaba.
pub const RESERVADOS: &[&str] = &[
    // O SEELE e os endereços dele.
    "seele",
    "seele-sh",
    "admin",
    "administrador",
    "root",
    "suporte",
    "ajuda",
    "oficial",
    "sistema",
    "conta",
    "contas",
    "painel",
    "premium",
    "frota",
    "status",
    "www",
    "api",
    "get",
    "docs",
    "mods",
    "mail",
    "email",
    "blog",
    // O que lê como endereço de máquina.
    "localhost",
    "local",
    "broadcasthost",
    // Palavrões óbvios.
    "porra",
    "caralho",
    "merda",
    "puta",
    "puto",
    "foda",
    "foder",
    "fdp",
    "pqp",
    "buceta",
    "cuzao",
    "viado",
    "arrombado",
    "fuck",
    "shit",
    "bitch",
];

/// Um nome de servidor válido, na forma canônica (minúsculas).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NomeDoServidor(String);

/// Por que um texto não é um nome de servidor.
///
/// Uma casca decide a frase de cada caso (ADR 0012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NomeInvalido {
    /// Menos de [`MINIMO`] ou mais de [`MAXIMO`] caracteres.
    #[error("um nome tem de 3 a 32 caracteres, e este tem {caracteres}")]
    Tamanho {
        /// Quantos caracteres o texto tem.
        caracteres: usize,
    },
    /// Um caractere fora de `[a-z0-9-]` (com as maiúsculas ASCII aceitas).
    #[error("o caractere {caractere:?} não vale num nome")]
    Caractere {
        /// O primeiro que não vale.
        caractere: char,
    },
    /// Começa ou termina em hífen.
    #[error("um nome não começa nem termina em hífen")]
    Hifen,
    /// Está na lista de [`RESERVADOS`].
    #[error("este nome é reservado")]
    Reservado,
    /// O convite curto leria o texto como um código de servidor.
    #[error("este nome lê como um código")]
    Codigo,
}

/// A assinatura de um apontamento que não confere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ApontamentoInvalido {
    /// O texto não é uma assinatura Ed25519 em base64url.
    #[error("o texto não tem a forma de uma assinatura")]
    Forma,
    /// A assinatura não é do serviço que quem confere conhece, ou é de outro
    /// nome ou de outro código.
    #[error("a assinatura do nome não confere")]
    Assinatura,
}

impl NomeDoServidor {
    /// Lê um nome como ele vem da URL ou do campo do painel.
    ///
    /// # Errors
    ///
    /// [`NomeInvalido`], que diz qual dos casos é. Os casos são conferidos
    /// nesta ordem: tamanho, caracteres, hífen, código, reservado.
    pub fn ler(texto: &str) -> Result<Self, NomeInvalido> {
        let caracteres = texto.chars().count();
        if !(MINIMO..=MAXIMO).contains(&caracteres) {
            return Err(NomeInvalido::Tamanho { caracteres });
        }
        if let Some(caractere) = texto
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || *c == '-'))
        {
            return Err(NomeInvalido::Caractere { caractere });
        }
        if texto.starts_with('-') || texto.ends_with('-') {
            return Err(NomeInvalido::Hifen);
        }
        if leria_como_codigo(texto) {
            return Err(NomeInvalido::Codigo);
        }
        let canonico = texto.to_ascii_lowercase();
        if RESERVADOS.contains(&canonico.as_str()) {
            return Err(NomeInvalido::Reservado);
        }
        Ok(Self(canonico))
    }

    /// O nome canônico.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NomeDoServidor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Se o convite curto leria `texto` como um código de servidor, com ou sem
/// erro: a própria [`crate::uri::convite_curto_do_texto`] decide, para a regra
/// não existir em dois lugares.
fn leria_como_codigo(texto: &str) -> bool {
    crate::uri::convite_curto_do_texto(&format!("seele://{texto}")).is_some()
}

/// O código em 20 símbolos maiúsculos e sem hífen: a escrita que se assina.
#[must_use]
pub fn codigo_canonico(codigo: &CodigoDoServidor) -> String {
    codigo.to_string().replace('-', "")
}

/// O que o serviço assina sobre um apontamento: [`ROTULO_DA_RESOLUCAO`] ‖ nome (minúsculas)
/// ‖ código em 20 símbolos maiúsculos e sem hífen ([`codigo_canonico`]).
#[must_use]
pub fn mensagem_assinada(nome: &NomeDoServidor, codigo: &CodigoDoServidor) -> Vec<u8> {
    let codigo = codigo_canonico(codigo);
    let mut mensagem = Vec::with_capacity(ROTULO_DA_RESOLUCAO.len() + nome.0.len() + codigo.len());
    mensagem.extend_from_slice(ROTULO_DA_RESOLUCAO);
    mensagem.extend_from_slice(nome.0.as_bytes());
    mensagem.extend_from_slice(codigo.as_bytes());
    mensagem
}

/// A assinatura do serviço sobre um apontamento, em base64url sem `=`.
#[must_use]
pub fn assinar_apontamento(
    chave_do_servico: &SigningKey,
    nome: &NomeDoServidor,
    codigo: &CodigoDoServidor,
) -> String {
    let assinatura = chave_do_servico.sign(&mensagem_assinada(nome, codigo));
    URL_SAFE_NO_PAD.encode(assinatura.to_bytes())
}

/// Confere a assinatura de um apontamento contra a chave pública do serviço.
///
/// # Errors
///
/// [`ApontamentoInvalido`].
pub fn conferir_apontamento(
    chave_do_servico: &[u8; 32],
    nome: &NomeDoServidor,
    codigo: &CodigoDoServidor,
    assinatura: &str,
) -> Result<(), ApontamentoInvalido> {
    // 86 caracteres: não se decodifica nada maior.
    if assinatura.len() > 128 {
        return Err(ApontamentoInvalido::Forma);
    }
    let assinatura: [u8; 64] = URL_SAFE_NO_PAD
        .decode(assinatura)
        .map_err(|_| ApontamentoInvalido::Forma)?
        .try_into()
        .map_err(|_| ApontamentoInvalido::Forma)?;
    let chave =
        VerifyingKey::from_bytes(chave_do_servico).map_err(|_| ApontamentoInvalido::Assinatura)?;
    chave
        .verify_strict(
            &mensagem_assinada(nome, codigo),
            &Signature::from_bytes(&assinatura),
        )
        .map_err(|_| ApontamentoInvalido::Assinatura)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A mesma semente de teste de `credencial_premium`.
    const SEMENTE: [u8; 32] = [7; 32];

    /// Assinaturas calculadas pelo `cryptography` do Python.
    const SERGINHO: &str =
        "yNI7jm3mptuVsUnySj2Rj-6igPCvYtpzKyTkJvrgj3yM4c5M40NIRKIbOcvcXX-YxBR4jbbmLlXafdAkay__BA";
    const A_1: &str =
        "PI0zQJHUHGuuYDV-ovhbgMbDOLUQSgjpoOq3RXw8GDZfZFni_E5bkSc26MYentLHuCn-vhxhkh6IWqoe0tkPBQ";

    fn chave() -> SigningKey {
        SigningKey::from_bytes(&SEMENTE)
    }

    fn publica() -> [u8; 32] {
        chave().verifying_key().to_bytes()
    }

    fn nome(texto: &str) -> NomeDoServidor {
        NomeDoServidor::ler(texto).unwrap()
    }

    fn codigo(texto: &str) -> CodigoDoServidor {
        CodigoDoServidor::ler(texto).unwrap()
    }

    #[test]
    fn os_vetores_calculados_fora_do_rust() {
        for (n, c, esperada) in [
            ("serginho", "040G2-08104-0G208-1040A", SERGINHO),
            ("a-1", "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZK", A_1),
        ] {
            assert_eq!(
                assinar_apontamento(&chave(), &nome(n), &codigo(c)),
                esperada
            );
            assert_eq!(
                conferir_apontamento(&publica(), &nome(n), &codigo(c), esperada),
                Ok(())
            );
        }
    }

    #[test]
    fn a_mensagem_e_rotulo_nome_e_codigo_exibido() {
        assert_eq!(
            mensagem_assinada(&nome("serginho"), &codigo("040g208104og2081040a")),
            b"seele/nome/v1serginho040G2081040G2081040A".to_vec()
        );
    }

    #[test]
    fn outro_nome_outro_codigo_ou_outra_chave_nao_conferem() {
        let c = codigo("040G2-08104-0G208-1040A");
        assert_eq!(
            conferir_apontamento(&publica(), &nome("serginha"), &c, SERGINHO),
            Err(ApontamentoInvalido::Assinatura)
        );
        assert_eq!(
            conferir_apontamento(
                &publica(),
                &nome("serginho"),
                &codigo("ZZZZZ-ZZZZZ-ZZZZZ-ZZZZK"),
                SERGINHO
            ),
            Err(ApontamentoInvalido::Assinatura)
        );
        let outra = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
        assert_eq!(
            conferir_apontamento(&outra, &nome("serginho"), &c, SERGINHO),
            Err(ApontamentoInvalido::Assinatura)
        );
        assert_eq!(
            conferir_apontamento(&publica(), &nome("serginho"), &c, "curta"),
            Err(ApontamentoInvalido::Forma)
        );
    }

    #[test]
    fn le_os_nomes_validos_em_minusculas() {
        assert_eq!(nome("serginho").as_str(), "serginho");
        assert_eq!(nome("Serginho").as_str(), "serginho");
        assert_eq!(nome("a-1").as_str(), "a-1");
        assert_eq!(
            nome("os-amigos-do-bairro").to_string(),
            "os-amigos-do-bairro"
        );
        assert!(NomeDoServidor::ler(&"a".repeat(MAXIMO)).is_ok());
    }

    #[test]
    fn recusa_o_tamanho() {
        assert_eq!(
            NomeDoServidor::ler("ab"),
            Err(NomeInvalido::Tamanho { caracteres: 2 })
        );
        assert_eq!(
            NomeDoServidor::ler(&"a".repeat(MAXIMO + 1)),
            Err(NomeInvalido::Tamanho { caracteres: 33 })
        );
    }

    #[test]
    fn recusa_caracteres_fora_do_alfabeto() {
        for (texto, caractere) in [
            ("ser.ginho", '.'),
            ("são-paulo", 'ã'),
            ("@abc", '@'),
            ("a_b", '_'),
            ("a b", ' '),
            ("host:8383", ':'),
            ("[::1]", '['),
            ("a%20", '%'),
        ] {
            assert_eq!(
                NomeDoServidor::ler(texto),
                Err(NomeInvalido::Caractere { caractere }),
                "{texto}"
            );
        }
    }

    #[test]
    fn recusa_hifen_nas_pontas() {
        assert_eq!(NomeDoServidor::ler("-abc"), Err(NomeInvalido::Hifen));
        assert_eq!(NomeDoServidor::ler("abc-"), Err(NomeInvalido::Hifen));
    }

    #[test]
    fn recusa_o_que_le_como_codigo() {
        assert_eq!(
            NomeDoServidor::ler("040G2-08104-0G208-1040A"),
            Err(NomeInvalido::Codigo)
        );
        assert_eq!(
            NomeDoServidor::ler("040g208104og2081040a"),
            Err(NomeInvalido::Codigo)
        );
        // Com o verificador errado o convite curto ainda o lê como código
        // (e diz «erro de digitação»): também não é nome.
        assert_eq!(
            NomeDoServidor::ler("040G2-08104-0G208-1040B"),
            Err(NomeInvalido::Codigo)
        );
        assert_eq!(
            NomeDoServidor::ler("040g208104og2081040b"),
            Err(NomeInvalido::Codigo)
        );
        // A forma de exibição com outro número de símbolos também.
        assert_eq!(
            NomeDoServidor::ler("abcde-fghjk-mnpqr-st"),
            Err(NomeInvalido::Codigo)
        );
        // Com hífen fora da forma de exibição, ou com um `u`, não é código.
        assert!(NomeDoServidor::ler("os-amigos-do-bairro").is_ok());
        assert!(NomeDoServidor::ler("uuuuuuuuuuuuuuuuuuuu").is_ok());
    }

    #[test]
    fn recusa_os_reservados_em_qualquer_caixa() {
        for texto in [
            "seele",
            "SEELE",
            "localhost",
            "www",
            "api",
            "get",
            "docs",
            "mods",
        ] {
            assert_eq!(
                NomeDoServidor::ler(texto),
                Err(NomeInvalido::Reservado),
                "{texto}"
            );
        }
        // Só o nome inteiro: um pedaço não conta.
        assert!(NomeDoServidor::ler("seele-da-galera").is_ok());
    }

    #[test]
    fn todo_reservado_tem_a_forma_de_um_nome() {
        for reservado in RESERVADOS {
            assert!(
                (MINIMO..=MAXIMO).contains(&reservado.len())
                    && reservado
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{reservado}"
            );
        }
    }
}
