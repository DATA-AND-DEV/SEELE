//! **A aparência pública de um servidor** (ADR 0080): o que um servidor diz de
//! si a quem ainda não entrou, para o cartão da tela inicial mostrar o nome, o
//! ícone, o ícone animado e o banner antes da primeira entrada.
//!
//! A conversa é a de antes da sessão. Quem pede abre a conexão de sempre e
//! confere quem atendeu dentro do DTLS. No `ctl`, **no lugar do `Hello`**, ele
//! manda [`crate::control::ClientMessage::PedirAparencia`]. O servidor responde
//! [`crate::control::ServerMessage::AparenciaPublica`] e atende, na mesma
//! conexão, só os pedidos `LerDoBanner` e `LerDoIcone` do fluxo de imagem
//! ([`FLUXOS_DE_IMAGEM`] no máximo, por [`PRAZO_DOS_FLUXOS`]). Depois fecha.
//! Não há pessoa, conta, portaria nem convite gasto.
//!
//! # O que é público, e o que não é
//!
//! Só o que este módulo descreve: o nome e as três imagens. Nada de lista de
//! membros, contagem, canais, salas, cargos, tema, MODs nem cofre. Num servidor
//! cego (ADR 0076), o que ele protege é o conteúdo (texto, anexos, voz, tela),
//! e nada disso passa por aqui.
//!
//! O dono pode esconder a aparência pública
//! ([`crate::control::ClientMessage::DefinirAparenciaPublica`]). A resposta
//! então vem com `aparencia: None`.

use serde::{Deserialize, Serialize};

use crate::control::ControlError;
use crate::perfil::ImagemDoPerfil;

/// Quantos hashes o pedido pode dizer que já tem: o ícone PNG, o banner e o
/// ícone animado, e um de folga.
pub const MAX_JA_TEM: usize = 4;

/// Quantos fluxos de imagem o servidor atende numa conexão de aparência: o
/// banner e o ícone animado.
pub const FLUXOS_DE_IMAGEM: usize = 2;

/// Por quanto tempo, depois da resposta, o servidor espera os fluxos de
/// imagem. Um banner de 10 MiB por uma conexão de casa cabe com folga.
pub const PRAZO_DOS_FLUXOS: std::time::Duration = std::time::Duration::from_secs(30);

/// O ícone PNG, pelo hash, com os bytes só quando quem pediu não os tem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconePublico {
    /// SHA-256 do PNG.
    pub hash: [u8; 32],
    /// O PNG, até [`crate::control::MAX_SERVER_ICON_LEN`]; `None` quando o hash
    /// estava no `ja_tem` do pedido.
    pub png: Option<Vec<u8>>,
}

/// O que o servidor mostra de si a quem ainda não entrou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AparenciaPublica {
    /// O nome, com as regras de `RenameServer`.
    pub nome: String,
    /// O ícone PNG do protocolo, quando há um.
    pub icone: Option<IconePublico>,
    /// A versão animada do ícone (protocolo 18), só a referência.
    pub icone_animado: Option<ImagemDoPerfil>,
    /// O banner 3:1 (protocolo 18), só a referência.
    pub banner: Option<ImagemDoPerfil>,
}

/// Confere o pedido: no máximo [`MAX_JA_TEM`] hashes.
///
/// # Errors
///
/// [`ControlError::FieldTooLong`] com mais hashes que o teto.
pub fn conferir_pedido(ja_tem: &[[u8; 32]]) -> Result<(), ControlError> {
    crate::control::check_bounds("ja_tem", ja_tem.len(), MAX_JA_TEM)
}

/// Confere a resposta: o nome, o tamanho do PNG e o das referências.
///
/// # Errors
///
/// O [`ControlError`] do campo que não passou.
pub fn conferir(aparencia: &AparenciaPublica) -> Result<(), ControlError> {
    crate::control::conferir_nome_do_servidor(&aparencia.nome)?;
    if let Some(IconePublico { png: Some(png), .. }) = &aparencia.icone {
        // O mesmo PNG pequeno de `SetServerIcon`: a mesma função, e não uma
        // segunda lista de regras.
        crate::control::check_server_icon(Some(png))?;
    }
    for imagem in [&aparencia.icone_animado, &aparencia.banner]
        .into_iter()
        .flatten()
    {
        if imagem.bytes == 0 || imagem.bytes as usize > crate::perfil::TETO_DA_IMAGEM {
            return Err(ControlError::FieldOutOfRange { field: "banner" });
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::perfil::TipoDaImagem;

    fn imagem(bytes: u32) -> ImagemDoPerfil {
        ImagemDoPerfil {
            hash: [7; 32],
            tipo: TipoDaImagem::Gif,
            bytes,
        }
    }

    /// O cabeçalho de um PNG de 16×16: é o que `check_server_icon` lê.
    fn png_de_prova() -> Vec<u8> {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&16_u32.to_be_bytes());
        png.extend_from_slice(&16_u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        png
    }

    fn aparencia() -> AparenciaPublica {
        AparenciaPublica {
            nome: "esquiz0boys".into(),
            icone: Some(IconePublico {
                hash: [1; 32],
                png: Some(png_de_prova()),
            }),
            icone_animado: Some(imagem(2_000)),
            banner: Some(imagem(300_000)),
        }
    }

    #[test]
    fn a_aparencia_comum_passa() {
        assert_eq!(conferir(&aparencia()), Ok(()));
        let sem_bytes = AparenciaPublica {
            icone: Some(IconePublico {
                hash: [1; 32],
                png: None,
            }),
            ..aparencia()
        };
        assert_eq!(conferir(&sem_bytes), Ok(()));
    }

    #[test]
    fn os_tetos_valem() {
        let png_grande = AparenciaPublica {
            icone: Some(IconePublico {
                hash: [1; 32],
                png: Some(vec![0; crate::control::MAX_SERVER_ICON_LEN + 1]),
            }),
            ..aparencia()
        };
        assert!(conferir(&png_grande).is_err());
        let png_vazio = AparenciaPublica {
            icone: Some(IconePublico {
                hash: [1; 32],
                png: Some(Vec::new()),
            }),
            ..aparencia()
        };
        assert!(conferir(&png_vazio).is_err());
        let banner_grande = AparenciaPublica {
            banner: Some(imagem(crate::perfil::TETO_DA_IMAGEM as u32 + 1)),
            ..aparencia()
        };
        assert!(conferir(&banner_grande).is_err());
        let animado_vazio = AparenciaPublica {
            icone_animado: Some(imagem(0)),
            ..aparencia()
        };
        assert!(conferir(&animado_vazio).is_err());
        let sem_nome = AparenciaPublica {
            nome: "   ".into(),
            ..aparencia()
        };
        assert!(conferir(&sem_nome).is_err());
        assert!(conferir_pedido(&[[0; 32]; MAX_JA_TEM]).is_ok());
        assert!(conferir_pedido(&[[0; 32]; MAX_JA_TEM + 1]).is_err());
    }
}
