//! **A importação** (protocolo 16, ADR 0077): o que o app do proprietário
//! manda para trazer cargos, canais, pessoas e histórico de outro lugar
//! (o primeiro é o Discord, pelo MOD importador) para um servidor SEELE.
//!
//! # As regras que valem para todo verbo daqui
//!
//! - **Só o proprietário.** O servidor confere a chave de quem pede contra o
//!   proprietário declarado por quem hospeda, no instante do pedido. Nem o
//!   Administrador importa: escrever o passado de um servidor é decisão de quem
//!   é dono dele.
//! - **Idempotente pela `origem`.** Cada coisa importada leva o identificador
//!   que tinha lá (`discord:<id>`), e o servidor guarda esse identificador. Um
//!   pedido repetido com a mesma origem devolve o que já existe (`novo:
//!   false`), em vez de criar de novo: a importação que caiu no meio roda de
//!   novo sem duplicar nada.
//! - **O histórico não é notícia.** Uma mensagem importada não vai a ninguém
//!   como `MessageReceived`, não toca notificação e não chega a MOD nenhum
//!   como `MessageReceived`: ela aparece quando alguém lê o histórico daquele
//!   canal. Cargos e canais importados, ao contrário, são avisados como os
//!   criados à mão, porque mudam a casa de todo mundo agora.
//! - **No servidor cego** (ADR 0076), `corpo` é o blob de
//!   `crate::cego::cifrar_corpo`, cifrado pelo app com a chave da época e com
//!   a AD presa ao canal e ao autor — aqui, a pessoa importada —, e os bytes do
//!   anexo vão cifrados como os de um anexo comum: o servidor guarda o que
//!   recebeu.
//!
//! Cada verbo leva um `pedido`, número escolhido pelo app, e a resposta volta
//! em [`crate::control::ServerMessage::ImportacaoRespondida`] com o mesmo
//! número. É o que deixa o app ter vários pedidos em voo sem confundir as
//! respostas.

use serde::{Deserialize, Serialize};

use crate::control::{check_bounds, ControlError, MAX_BODY_LEN};
use crate::ids::{ChannelId, MessageId, PersonId, RoleId, VoiceRoomId};

/// O teto de uma `origem`, em bytes: `discord:` e um snowflake de até 20
/// dígitos cabem com folga, e um prefixo de outro lugar também.
pub const MAX_ORIGEM_LEN: usize = 64;

/// O teto do nome de uma pessoa importada, em bytes. O nome que fica no
/// servidor ganha o sufixo « · Discord» (e um número, se colidir); por isso o
/// que chega é menor que o apelido inteiro
/// ([`crate::control::MAX_NICKNAME_LEN`]).
pub const MAX_NOME_IMPORTADO_LEN: usize = 20;

/// Quantas mensagens um lote de histórico leva, no máximo. O quadro inteiro
/// continua preso aos 16 KiB de [`crate::control::MAX_FRAME_LEN`], então um
/// lote de corpos longos leva menos: o app enche o lote até o quadro caber.
pub const MAX_LOTE_DE_HISTORICO: usize = 32;

/// O teto do nome de um cargo importado, em bytes: o de um cargo.
pub const MAX_NOME_DE_CARGO_IMPORTADO: usize = crate::cargos::MAX_NOME_DO_CARGO;

/// A menor data aceita para uma mensagem histórica: 01/01/2015, segundos
/// desde 1970. Antes disso não há Discord, e uma data zero quase sempre é um
/// campo que o app esqueceu de preencher.
pub const DATA_MINIMA: i64 = 1_420_070_400;

/// O que se cria ao importar um canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TipoDeCanalImportado {
    /// Um canal de texto.
    Texto,
    /// Uma sala de voz, com o limite de pessoas dentro (0 é sem limite, que o
    /// servidor troca pelo teto dele).
    Voz {
        /// Quantas pessoas cabem.
        limite: u16,
    },
}

/// Uma mensagem do passado, dentro de um lote de
/// [`crate::control::ClientMessage::ImportarHistorico`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MensagemHistorica {
    /// O identificador da mensagem lá (`discord:<id>`): a chave da
    /// idempotência, única por canal.
    pub origem: String,
    /// Quem escreveu: uma pessoa importada (a resposta de
    /// [`crate::control::ClientMessage::ImportarPessoa`]). Uma pessoa de
    /// verdade é recusada ([`RecusaDeImportacao::AutorNaoImportado`]): o
    /// histórico não põe palavras na boca de quem tem conta aqui.
    pub autor: PersonId,
    /// Quando foi escrita lá, em segundos desde 1970.
    pub em_segundos: i64,
    /// O texto (no servidor cego, já cifrado pelo app). Até
    /// [`MAX_BODY_LEN`].
    pub corpo: String,
    /// A `origem` da mensagem a que esta responde, se ela já foi importada
    /// neste canal. O servidor a liga pelo id dele; uma origem que ele não
    /// conhece fica sem ligação, e o app já escreveu a citação no `corpo`.
    pub cita: Option<String>,
}

/// O que o servidor respondeu a um verbo de importação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RespostaDaImportacao {
    /// O cargo (novo, ou o que já tinha essa origem).
    Cargo {
        /// Qual.
        cargo: RoleId,
        /// Criado agora (`false`: já existia, e o nome e as listas foram
        /// mantidos como estavam aqui).
        novo: bool,
    },
    /// O canal de texto.
    Canal {
        /// Qual.
        canal: ChannelId,
        /// Criado agora.
        novo: bool,
    },
    /// A sala de voz.
    Sala {
        /// Qual.
        sala: VoiceRoomId,
        /// Criada agora.
        novo: bool,
    },
    /// A pessoa importada.
    Pessoa {
        /// Qual.
        pessoa: PersonId,
        /// Criada agora.
        novo: bool,
    },
    /// O lote de histórico.
    Historico {
        /// Quantas entraram agora.
        gravadas: u16,
        /// Quantas já estavam (a mesma origem neste canal).
        ja_estavam: u16,
    },
    /// O anexo de uma mensagem histórica (pelo fluxo próprio).
    Anexo {
        /// A mensagem que leva o anexo.
        mensagem: MessageId,
        /// Criada agora.
        novo: bool,
    },
    /// Recusado, com o porquê.
    Recusada(RecusaDeImportacao),
}

/// Por que um verbo de importação foi recusado. Lista fechada, como toda
/// recusa deste fio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecusaDeImportacao {
    /// Quem pediu não é o proprietário do servidor.
    SoODono,
    /// A `origem` está vazia, grande demais ou tem caractere de controle.
    OrigemInvalida,
    /// O nome está vazio, grande demais ou tem caractere de controle.
    NomeInvalido,
    /// O canal do lote não existe (ou não é de texto).
    CanalNaoExiste,
    /// O cargo exigido para ler ou escrever não existe.
    CargoNaoExiste,
    /// O autor de uma mensagem não é uma pessoa importada.
    AutorNaoImportado,
    /// A data de uma mensagem está antes de [`DATA_MINIMA`] ou no futuro.
    DataInvalida,
    /// O anexo passa do teto de anexos deste servidor.
    AnexoGrande,
    /// A figura da pessoa não é um PNG que caiba no teto.
    FiguraInvalida,
    /// O servidor não conseguiu gravar (o disco, o banco).
    Falhou,
    /// **Num servidor cego, um corpo (ou um anexo) em claro** (ADR 0076): o
    /// app que importa tem de cifrar com a chave da época, como num envio
    /// comum; nada é gravado.
    ServidorCego,
}

/// O cabeçalho do fluxo de um anexo histórico
/// ([`crate::stream::StreamType::AnexoHistorico`]): a mensagem do passado e o
/// arquivo dela chegam juntos, pela mesma razão do
/// [`crate::attachment::AttachmentHeader`] — a mensagem só existe quando o
/// arquivo chegou inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CabecalhoDeAnexoHistorico {
    /// O número do pedido, para a resposta.
    pub pedido: u32,
    /// O canal.
    pub channel: ChannelId,
    /// A mensagem, como num lote de histórico.
    pub mensagem: MensagemHistorica,
    /// O nome do arquivo (presente, e não endereço: ver
    /// [`crate::attachment::AttachmentHeader::file_name`]).
    pub file_name: String,
    /// O tipo que o app diz que os bytes são.
    pub declared_type: String,
    /// Quantos bytes seguem, conferido contra o teto antes do primeiro byte.
    pub declared_len: u64,
    /// O SHA-256 dos bytes.
    pub content_hash: [u8; crate::attachment::CONTENT_HASH_LEN],
}

impl crate::control::Validate for CabecalhoDeAnexoHistorico {
    fn validate(&self) -> Result<(), ControlError> {
        check_mensagem(&self.mensagem)?;
        // O mesmo teto e a mesma regra do nome de um anexo comum.
        check_bounds(
            "file_name",
            self.file_name.len(),
            crate::control::MAX_FILE_NAME_LEN,
        )?;
        check_bounds(
            "declared_type",
            self.declared_type.len(),
            crate::control::MAX_DECLARED_TYPE_LEN,
        )?;
        if self.file_name.trim().is_empty() || self.file_name.contains('\0') {
            return Err(ControlError::FieldOutOfRange { field: "file_name" });
        }
        if self.declared_len == 0 {
            return Err(ControlError::FieldOutOfRange {
                field: "declared_len",
            });
        }
        Ok(())
    }
}

/// Confere uma `origem`: não vazia, até [`MAX_ORIGEM_LEN`], sem controle.
///
/// # Errors
///
/// [`ControlError::FieldTooLong`] pelo tamanho, e [`ControlError::Malformed`]
/// pela forma.
pub fn check_origem(origem: &str) -> Result<(), ControlError> {
    check_bounds("origem", origem.len(), MAX_ORIGEM_LEN)?;
    if origem.is_empty() || origem.chars().any(char::is_control) {
        return Err(ControlError::Malformed);
    }
    Ok(())
}

/// Confere um nome importado (de cargo, canal ou pessoa) contra `teto`.
///
/// # Errors
///
/// Como [`check_origem`].
pub fn check_nome_importado(
    campo: &'static str,
    nome: &str,
    teto: usize,
) -> Result<(), ControlError> {
    check_bounds(campo, nome.len(), teto)?;
    if nome.trim().is_empty() || nome.chars().any(char::is_control) {
        return Err(ControlError::Malformed);
    }
    Ok(())
}

/// Confere uma mensagem histórica pela forma (a data e o autor são do
/// servidor, que responde com a recusa nomeada).
///
/// # Errors
///
/// Como [`check_origem`].
pub fn check_mensagem(mensagem: &MensagemHistorica) -> Result<(), ControlError> {
    check_origem(&mensagem.origem)?;
    check_bounds("corpo", mensagem.corpo.len(), MAX_BODY_LEN)?;
    if let Some(cita) = &mensagem.cita {
        check_origem(cita)?;
    }
    Ok(())
}

/// Confere um lote inteiro: não vazio, até [`MAX_LOTE_DE_HISTORICO`].
///
/// # Errors
///
/// Como [`check_origem`].
pub fn check_lote(lote: &[MensagemHistorica]) -> Result<(), ControlError> {
    check_bounds("lote", lote.len(), MAX_LOTE_DE_HISTORICO)?;
    if lote.is_empty() {
        return Err(ControlError::Malformed);
    }
    lote.iter().try_for_each(check_mensagem)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mensagem(origem: &str) -> MensagemHistorica {
        MensagemHistorica {
            origem: origem.into(),
            autor: PersonId(7),
            em_segundos: DATA_MINIMA + 1,
            corpo: "oi".into(),
            cita: None,
        }
    }

    #[test]
    fn a_origem_tem_forma() {
        assert!(check_origem("discord:1234567890123456789").is_ok());
        assert!(check_origem("").is_err());
        assert!(check_origem("discord:\n1").is_err());
        assert!(check_origem(&"x".repeat(MAX_ORIGEM_LEN + 1)).is_err());
    }

    #[test]
    fn o_lote_nao_e_vazio_nem_grande() {
        assert!(check_lote(&[]).is_err());
        assert!(check_lote(&[mensagem("discord:1")]).is_ok());
        let grande: Vec<_> = (0..=MAX_LOTE_DE_HISTORICO)
            .map(|i| mensagem(&format!("discord:{i}")))
            .collect();
        assert!(check_lote(&grande).is_err());
    }

    #[test]
    fn o_corpo_tem_o_teto_do_envio() {
        let mut m = mensagem("discord:1");
        m.corpo = "a".repeat(MAX_BODY_LEN + 1);
        assert!(check_mensagem(&m).is_err());
    }

    #[test]
    fn o_nome_nao_e_so_espaco() {
        assert!(check_nome_importado("nome", "  ", 20).is_err());
        assert!(check_nome_importado("nome", "Ana", 20).is_ok());
    }
}
