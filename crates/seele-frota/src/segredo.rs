//! **O segredo que não aparece**: o token da Vultr, e qualquer outro valor que
//! não pode ir a registro, a saída ou a erro.
//!
//! O desenho põe entre os anti-objetivos «qualquer chave ou token (Vultr, chave
//! do serviço, Cloudflare) em repositório, registro, saída de teste ou
//! commit». O [`Segredo`] é a forma de o compilador ajudar nisso:
//!
//! - o `Debug` escreve `Segredo(oculto)`, e não há `Display` nem `Serialize`:
//!   um `{:?}` descuidado num registro não vaza nada, e um `{}` nem compila;
//! - o valor só sai por [`Segredo::expor`], que é fácil de achar numa revisão;
//! - os erros de leitura dizem o nome da variável ou o caminho do arquivo,
//!   nunca o conteúdo.
//!
//! O token chega por uma variável de ambiente (o `EnvironmentFile=` da unidade
//! do systemd, um arquivo `chmod 600` na VPS) ou por um arquivo próprio.

use std::fmt;
use std::path::Path;

/// Um valor secreto. Ver o módulo.
#[derive(Clone, PartialEq, Eq)]
pub struct Segredo(String);

impl fmt::Debug for Segredo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Segredo(oculto)")
    }
}

/// Por que o segredo não foi lido. Nunca leva o valor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoSegredo {
    /// A variável não existe, ou não é texto.
    SemVariavel(String),
    /// O arquivo não abriu.
    SemArquivo(String),
    /// Veio vazio, ou só com espaço.
    Vazio,
    /// Tem um caractere de controle no meio (ia quebrar o cabeçalho HTTP).
    Torto,
}

impl fmt::Display for ErroDoSegredo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SemVariavel(nome) => write!(f, "a variável de ambiente {nome} não existe"),
            Self::SemArquivo(caminho) => write!(f, "o arquivo {caminho} não abriu"),
            Self::Vazio => f.write_str("o segredo veio vazio"),
            Self::Torto => f.write_str("o segredo tem um caractere de controle no meio"),
        }
    }
}

impl std::error::Error for ErroDoSegredo {}

impl Segredo {
    /// Embrulha um valor, sem o espaço das pontas (a quebra de linha de um
    /// arquivo escrito com `echo`).
    ///
    /// # Errors
    ///
    /// Vazio, ou com caractere de controle no meio.
    pub fn novo(valor: impl Into<String>) -> Result<Self, ErroDoSegredo> {
        let valor = valor.into();
        let aparado = valor.trim();
        if aparado.is_empty() {
            return Err(ErroDoSegredo::Vazio);
        }
        if aparado.chars().any(char::is_control) {
            return Err(ErroDoSegredo::Torto);
        }
        Ok(Self(aparado.to_owned()))
    }

    /// Lê da variável de ambiente `nome`.
    ///
    /// # Errors
    ///
    /// A variável não existe, ou o valor não serve ([`Segredo::novo`]).
    pub fn da_variavel(nome: &str) -> Result<Self, ErroDoSegredo> {
        let valor = std::env::var(nome).map_err(|_| ErroDoSegredo::SemVariavel(nome.to_owned()))?;
        Self::novo(valor)
    }

    /// Lê do arquivo `caminho`, inteiro.
    ///
    /// # Errors
    ///
    /// O arquivo não abre, ou o conteúdo não serve ([`Segredo::novo`]).
    pub fn do_arquivo(caminho: &Path) -> Result<Self, ErroDoSegredo> {
        let valor = std::fs::read_to_string(caminho)
            .map_err(|_| ErroDoSegredo::SemArquivo(caminho.display().to_string()))?;
        Self::novo(valor)
    }

    /// O valor, para o único lugar que precisa dele (o cabeçalho
    /// `Authorization`). Cada chamada é um lugar a conferir numa revisão.
    #[must_use]
    pub fn expor(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_debug_nao_mostra_o_valor() {
        let s = Segredo::novo("abc-123-valor-de-verdade").unwrap();
        let texto = format!("{s:?} {:?}", Some(&s));
        assert!(!texto.contains("abc"), "{texto}");
        assert_eq!(texto, "Segredo(oculto) Some(Segredo(oculto))");
    }

    #[test]
    fn apara_e_recusa_o_que_nao_serve() {
        assert_eq!(Segredo::novo("  xyz\n").unwrap().expor(), "xyz");
        assert_eq!(Segredo::novo(" \n"), Err(ErroDoSegredo::Vazio));
        assert_eq!(Segredo::novo("a\nb"), Err(ErroDoSegredo::Torto));
    }

    #[test]
    fn os_erros_nao_levam_o_conteudo() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("token");
        std::fs::write(&caminho, "conteudo\u{7}secreto").unwrap();
        let erro = Segredo::do_arquivo(&caminho).unwrap_err();
        assert_eq!(erro, ErroDoSegredo::Torto);
        assert!(!erro.to_string().contains("secreto"));
        let erro = Segredo::do_arquivo(&pasta.path().join("nao-existe")).unwrap_err();
        assert!(erro.to_string().contains("nao-existe"));
        let erro = Segredo::da_variavel("SEELE_FROTA_VARIAVEL_QUE_NAO_EXISTE").unwrap_err();
        assert!(erro
            .to_string()
            .contains("SEELE_FROTA_VARIAVEL_QUE_NAO_EXISTE"));
    }
}
