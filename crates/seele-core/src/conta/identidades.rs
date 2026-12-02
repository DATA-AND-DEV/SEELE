//! A pasta da identidade (ADR 0061) com o que a conta pôs ao lado da chave:
//! o **id do aparelho** e o **arquivo de identidades**.
//!
//! - `identity.key` continua o que sempre foi: 32 bytes crus, `0600` (ADR
//!   0017). O contrato com a linha legada (a 0.15 lê o mesmo arquivo) não
//!   muda; a conta só troca o conteúdo, por troca atômica.
//! - `aparelho`: 8 bytes sorteados uma vez por aparelho (decisão M). Vão na
//!   linha `APARELHO` do registro da sala no ponto de encontro, para o ponto
//!   saber qual dos aparelhos da mesma pessoa recebe as ligações. Não mudam
//!   quando a identidade muda: identificam a máquina, não a pessoa.
//! - `identidades/`: as chaves que deixaram de ser deste aparelho (troca de
//!   pessoa, decisão G; «remover minha identidade», decisão H). **Nunca se
//!   apaga uma**: a pessoa recupera qualquer uma pela frase dela
//!   ([`PastaDaIdentidade::frase_da_arquivada`]).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

/// O nome do arquivo do id do aparelho.
pub const ARQUIVO_DO_APARELHO: &str = "aparelho";
/// O nome da pasta do arquivo de identidades.
pub const PASTA_DO_ARQUIVO: &str = "identidades";
/// Os bytes do id do aparelho: os do `seele_proto::encontro::aparelho`.
pub const BYTES_DO_APARELHO: usize = seele_proto::encontro::aparelho::BYTES_DO_APARELHO;

/// Uma identidade guardada no arquivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdentidadeArquivada {
    /// O nome do arquivo dentro de `identidades/`: é por ele que se pede a
    /// frase.
    pub nome: String,
    /// O código daquela identidade.
    pub codigo: String,
    /// Quando foi arquivada, em segundos Unix.
    pub arquivada_em: u64,
}

/// A pasta da identidade.
#[derive(Debug, Clone)]
pub struct PastaDaIdentidade {
    pasta: PathBuf,
}

fn tem_32(bytes: &[u8]) -> bool {
    bytes.len() == 32
}

fn agora_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn codigo_da(chave: &[u8; 32]) -> String {
    let publica = ed25519_dalek::SigningKey::from_bytes(chave)
        .verifying_key()
        .to_bytes();
    crate::Codigo::da_chave(&publica).to_string()
}

impl PastaDaIdentidade {
    /// A pasta em `pasta`.
    #[must_use]
    pub fn nova(pasta: &Path) -> Self {
        Self {
            pasta: pasta.to_path_buf(),
        }
    }

    fn chave(&self) -> PathBuf {
        self.pasta.join("identity.key")
    }

    fn arquivo(&self) -> PathBuf {
        self.pasta.join(PASTA_DO_ARQUIVO)
    }

    /// O id deste aparelho, sorteado e gravado na primeira vez.
    ///
    /// # Errors
    ///
    /// Falha se o disco não deixar ler nem gravar.
    pub fn aparelho(&self) -> Result<[u8; BYTES_DO_APARELHO]> {
        let caminho = self.pasta.join(ARQUIVO_DO_APARELHO);
        let valido = |bytes: &[u8]| bytes.len() == BYTES_DO_APARELHO;
        if let Some(bytes) = crate::arquivo_local::ler(&caminho, valido)
            .with_context(|| format!("não consegui ler {}", caminho.display()))?
        {
            let mut id = [0_u8; BYTES_DO_APARELHO];
            if let Some(lidos) = bytes.get(..BYTES_DO_APARELHO) {
                id.copy_from_slice(lidos);
            }
            return Ok(id);
        }
        std::fs::create_dir_all(&self.pasta)
            .with_context(|| format!("não consegui criar {}", self.pasta.display()))?;
        let id: [u8; BYTES_DO_APARELHO] = rand::random();
        crate::arquivo_local::gravar(&caminho, &id, valido)
            .with_context(|| format!("não consegui gravar {}", caminho.display()))?;
        Ok(id)
    }

    /// Troca a chave deste aparelho por `nova`: a de agora vai para o arquivo
    /// **antes** de a nova entrar. Sem chave de agora, só grava a nova. A
    /// mesma chave não arquiva nada.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo ou a chave nova não gravarem; a chave de antes
    /// continua no lugar se o arquivo falhar.
    pub fn trocar_para(&self, nova: &[u8; 32]) -> Result<()> {
        let atual = crate::arquivo_local::ler(&self.chave(), tem_32)
            .with_context(|| format!("não consegui ler {}", self.chave().display()))?;
        if let Some(atual) = atual {
            let mut chave = [0_u8; 32];
            chave.copy_from_slice(atual.get(..32).unwrap_or(&[0; 32]));
            if &chave == nova {
                return Ok(());
            }
            self.arquivar(&chave)?;
        }
        std::fs::create_dir_all(&self.pasta)
            .with_context(|| format!("não consegui criar {}", self.pasta.display()))?;
        crate::arquivo_local::gravar(&self.chave(), nova, tem_32)
            .with_context(|| format!("não consegui gravar {}", self.chave().display()))
    }

    fn arquivar(&self, chave: &[u8; 32]) -> Result<()> {
        let pasta = self.arquivo();
        std::fs::create_dir_all(&pasta)
            .with_context(|| format!("não consegui criar {}", pasta.display()))?;
        let codigo = codigo_da(chave).replace('-', "");
        let agora = agora_s();
        // O mesmo código arquivado duas vezes no mesmo segundo é a mesma
        // chave: sobrescrever é guardar o mesmo conteúdo.
        let destino = pasta.join(format!("{codigo}-{agora}.key"));
        crate::arquivo_local::gravar(&destino, chave, tem_32)
            .with_context(|| format!("não consegui arquivar em {}", destino.display()))
    }

    /// As identidades arquivadas, da mais nova para a mais velha.
    #[must_use]
    pub fn arquivadas(&self) -> Vec<IdentidadeArquivada> {
        let Ok(entradas) = std::fs::read_dir(self.arquivo()) else {
            return Vec::new();
        };
        let mut lista: Vec<IdentidadeArquivada> = entradas
            .filter_map(Result::ok)
            .filter_map(|entrada| {
                let nome = entrada.file_name().to_string_lossy().into_owned();
                let (_, quando) = nome.strip_suffix(".key")?.rsplit_once('-')?;
                let arquivada_em = quando.parse().ok()?;
                let chave = self.ler_arquivada(&nome)?;
                Some(IdentidadeArquivada {
                    codigo: codigo_da(&chave),
                    nome,
                    arquivada_em,
                })
            })
            .collect();
        lista.sort_by(|a, b| {
            b.arquivada_em
                .cmp(&a.arquivada_em)
                .then(a.nome.cmp(&b.nome))
        });
        lista
    }

    fn ler_arquivada(&self, nome: &str) -> Option<[u8; 32]> {
        // Só um nome da própria pasta: nada de `..` nem de caminho.
        if nome.contains(['/', '\\']) || nome.starts_with('.') {
            return None;
        }
        let bytes = crate::arquivo_local::ler(&self.arquivo().join(nome), tem_32).ok()??;
        let mut chave = [0_u8; 32];
        chave.copy_from_slice(bytes.get(..32)?);
        Some(chave)
    }

    /// A frase de 24 palavras de uma identidade arquivada, para a pessoa
    /// anotar e recuperar quando quiser.
    #[must_use]
    pub fn frase_da_arquivada(&self, nome: &str) -> Option<seele_conta::frase::Frase> {
        self.ler_arquivada(nome)
            .map(|chave| seele_conta::frase::Frase::da_chave(&chave))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_com(chave: Option<[u8; 32]>) -> (tempfile::TempDir, PastaDaIdentidade) {
        let dir = tempfile::tempdir().unwrap();
        if let Some(chave) = chave {
            std::fs::write(dir.path().join("identity.key"), chave).unwrap();
        }
        let pasta = PastaDaIdentidade::nova(dir.path());
        (dir, pasta)
    }

    #[test]
    fn o_id_do_aparelho_nasce_uma_vez_e_fica() {
        let (dir, pasta) = pasta_com(Some([1; 32]));
        let primeiro = pasta.aparelho().unwrap();
        assert_eq!(pasta.aparelho().unwrap(), primeiro);
        assert_eq!(
            std::fs::read(dir.path().join(ARQUIVO_DO_APARELHO)).unwrap(),
            primeiro
        );
        // Trocar de pessoa não troca o aparelho.
        pasta.trocar_para(&[2; 32]).unwrap();
        assert_eq!(pasta.aparelho().unwrap(), primeiro);
    }

    #[test]
    fn trocar_arquiva_a_chave_de_antes_e_a_frase_dela_volta() {
        let (dir, pasta) = pasta_com(Some([1; 32]));
        pasta.trocar_para(&[2; 32]).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("identity.key")).unwrap(),
            [2; 32]
        );
        let arquivadas = pasta.arquivadas();
        assert_eq!(arquivadas.len(), 1);
        assert_eq!(arquivadas[0].codigo, codigo_da(&[1; 32]));
        let frase = pasta.frase_da_arquivada(&arquivadas[0].nome).unwrap();
        assert_eq!(frase.chave(), [1; 32]);
    }

    #[test]
    fn a_mesma_chave_nao_arquiva_nada_e_sem_chave_so_grava() {
        let (dir, pasta) = pasta_com(None);
        pasta.trocar_para(&[3; 32]).unwrap();
        pasta.trocar_para(&[3; 32]).unwrap();
        assert!(pasta.arquivadas().is_empty());
        assert_eq!(
            std::fs::read(dir.path().join("identity.key")).unwrap(),
            [3; 32]
        );
    }

    #[test]
    fn um_nome_de_fora_da_pasta_nao_e_lido() {
        let (_dir, pasta) = pasta_com(Some([1; 32]));
        assert!(pasta.frase_da_arquivada("../identity.key").is_none());
        assert!(pasta.frase_da_arquivada(".escondido").is_none());
    }
}
