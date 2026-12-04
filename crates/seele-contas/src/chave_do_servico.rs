//! A chave Ed25519 do serviço: a que assina a credencial Premium e o
//! apontamento de um nome (`seele_proto::credencial_premium`,
//! `seele_proto::nome_do_servidor`).
//!
//! Mora num arquivo da VPS (`--chave-do-servico`), e **nunca** no repositório,
//! num registro ou numa saída: o arquivo tem a semente de 32 bytes em
//! base64url e uma quebra de linha, e o serviço só aceita lê-lo com o modo
//! `600` (ninguém além do dono lê). Se o arquivo não existe, a subida gera uma
//! chave nova e o cria já com `600`. O que se imprime é só a pública, para o
//! `planos.toml`.

use std::path::Path;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::SigningKey;

/// A chave do serviço. O `Debug` não mostra a semente.
#[derive(Clone)]
pub struct ChaveDoServico(SigningKey);

impl std::fmt::Debug for ChaveDoServico {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ChaveDoServico")
            .field(&self.publica_em_texto())
            .finish()
    }
}

impl ChaveDoServico {
    /// A chave de uma semente conhecida. Para testes.
    pub fn da_semente(semente: [u8; 32]) -> Self {
        ChaveDoServico(SigningKey::from_bytes(&semente))
    }

    /// Lê a chave do arquivo, ou gera uma e cria o arquivo com o modo `600`.
    /// Devolve também se ela acabou de ser gerada.
    ///
    /// # Errors
    ///
    /// A frase do erro: o arquivo não lê, não tem a forma, ou outros usuários
    /// da máquina conseguem lê-lo.
    pub fn ler_ou_gerar(caminho: &Path) -> Result<(Self, bool), String> {
        match std::fs::read_to_string(caminho) {
            Ok(texto) => {
                conferir_modo(caminho)?;
                let semente: [u8; 32] = URL_SAFE_NO_PAD
                    .decode(texto.trim())
                    .ok()
                    .and_then(|bytes| bytes.try_into().ok())
                    .ok_or_else(|| {
                        format!(
                            "chave do serviço {}: não é uma semente de 32 bytes em base64url",
                            caminho.display()
                        )
                    })?;
                Ok((ChaveDoServico(SigningKey::from_bytes(&semente)), false))
            }
            Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => {
                let semente = crate::cripto::aleatorio::<32>().map_err(|e| e.to_string())?;
                criar_privado(caminho, &format!("{}\n", URL_SAFE_NO_PAD.encode(semente)))?;
                Ok((ChaveDoServico(SigningKey::from_bytes(&semente)), true))
            }
            Err(erro) => Err(format!("chave do serviço {}: {erro}", caminho.display())),
        }
    }

    /// A chave de assinar, para os módulos do `seele-proto`.
    pub(crate) fn assinante(&self) -> &SigningKey {
        &self.0
    }

    /// A pública, em bytes.
    pub fn publica(&self) -> [u8; 32] {
        self.0.verifying_key().to_bytes()
    }

    /// A pública como o `planos.toml` a publica.
    pub fn publica_em_texto(&self) -> String {
        seele_proto::credencial_premium::chave_publica_em_texto(&self.publica())
    }
}

#[cfg(unix)]
fn conferir_modo(caminho: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    let modo = std::fs::metadata(caminho)
        .map_err(|e| format!("chave do serviço {}: {e}", caminho.display()))?
        .permissions()
        .mode();
    if modo & 0o077 != 0 {
        return Err(format!(
            "chave do serviço {}: outros usuários da máquina conseguem lê-la (modo {:o}); \
             rode chmod 600 nela",
            caminho.display(),
            modo & 0o777
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn conferir_modo(_caminho: &Path) -> Result<(), String> {
    Ok(())
}

/// Cria o arquivo só se ele não existe, já com o modo `600` no Unix: não há
/// instante em que outro usuário consiga lê-lo.
fn criar_privado(caminho: &Path, texto: &str) -> Result<(), String> {
    use std::io::Write as _;
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opcoes.mode(0o600);
    }
    let mut arquivo = opcoes
        .open(caminho)
        .map_err(|e| format!("criar a chave do serviço {}: {e}", caminho.display()))?;
    arquivo
        .write_all(texto.as_bytes())
        .and_then(|()| arquivo.sync_all())
        .map_err(|e| format!("gravar a chave do serviço {}: {e}", caminho.display()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn gera_com_600_e_le_a_mesma_de_volta() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("servico.chave");
        let (gerada, nova) = ChaveDoServico::ler_ou_gerar(&caminho).unwrap();
        assert!(nova);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let modo = std::fs::metadata(&caminho).unwrap().permissions().mode();
            assert_eq!(modo & 0o777, 0o600);
        }
        let (lida, nova) = ChaveDoServico::ler_ou_gerar(&caminho).unwrap();
        assert!(!nova);
        assert_eq!(lida.publica(), gerada.publica());
    }

    #[cfg(unix)]
    #[test]
    fn recusa_um_arquivo_que_outros_leem() {
        use std::os::unix::fs::PermissionsExt as _;
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("servico.chave");
        ChaveDoServico::ler_ou_gerar(&caminho).unwrap();
        std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o644)).unwrap();
        let erro = ChaveDoServico::ler_ou_gerar(&caminho).unwrap_err();
        assert!(erro.contains("chmod 600"), "{erro}");
    }

    #[test]
    fn o_debug_nao_mostra_a_semente() {
        let chave = ChaveDoServico::da_semente([7; 32]);
        let texto = format!("{chave:?}");
        assert!(texto.contains(&chave.publica_em_texto()));
        assert!(!texto.contains(&URL_SAFE_NO_PAD.encode([7_u8; 32])));
    }
}
