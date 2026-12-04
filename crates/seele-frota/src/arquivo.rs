//! Gravar um arquivo de uma vez, e só para o dono.

use std::io::{self, Write as _};
use std::path::Path;

/// Grava `conteudo` em `caminho` com modo `0600` (em Unix), por um arquivo
/// temporário ao lado e um `rename`: quem lê nunca vê metade.
///
/// # Errors
///
/// A pasta não aceita escrita.
pub fn gravar_privado(caminho: &Path, conteudo: &[u8]) -> io::Result<()> {
    let mut temporario = caminho.as_os_str().to_owned();
    temporario.push(".novo");
    let temporario = std::path::PathBuf::from(temporario);
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opcoes.mode(0o600);
    }
    let mut arquivo = opcoes.open(&temporario)?;
    arquivo.write_all(conteudo)?;
    arquivo.sync_all()?;
    drop(arquivo);
    std::fs::rename(&temporario, caminho)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grava_e_regrava() {
        let pasta = tempfile::tempdir().unwrap();
        let c = pasta.path().join("x");
        gravar_privado(&c, b"um").unwrap();
        gravar_privado(&c, b"dois").unwrap();
        assert_eq!(std::fs::read(&c).unwrap(), b"dois");
        assert!(!pasta.path().join("x.novo").exists());
    }
}
