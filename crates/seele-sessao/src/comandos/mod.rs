//! **Os comandos da sessão, na parte que os dois clientes decidem igual**, num
//! lugar só (pacote 5).
//!
//! Cada comando que a casca pede estava escrito duas vezes: num método da
//! `seele_ffi::Connection` e num braço de `seele_web::comandos`. Os dois
//! faziam a mesma conta — o que se apara, o que é engolido calado, o que é
//! recusado antes de sair e com que erro, e qual mensagem sai —, cada um com a
//! sua cópia. Agora a conta mora aqui, uma função pura por comando, e as duas
//! cascas fazem o que volta.
//!
//! # O que volta de cada função
//!
//! - um [`Pedido`]: a mensagem a mandar, já conferida. A página a escreve no
//!   fio (`ClientMessage::from`); a FFI a põe na fila do motor
//!   (`From<Pedido> for Command`, lá). O `match` dos dois lados é exaustivo:
//!   um verbo novo aqui não compila sem o braço dele nas duas cascas;
//! - `None`, quando não há o que pedir (um nome em branco é desistir, e não
//!   um erro);
//! - um [`ErroDoComando`], quando a recusa é desta ponta. Serializa no JSON
//!   que a página já entregava e vira a variante de mesmo nome do
//!   `seele_ffi::ConnectionError` (`From`, exaustivo);
//! - ou um efeito que a casca executa, quando o comando mexe em estado dela
//!   ([`texto::Envio`]: a chave e a pendente são de cada casca).
//!
//! # O que não mora aqui
//!
//! A ida ao fio, o relógio, a chave das mensagens, o `Room` (que cada casca
//! guarda do seu jeito: atrás de um `Mutex` na FFI, solto na página), os
//! eventos que a casca ouve, o portão de versão (que é de quem escreve:
//! `crate::perfil::portao_do_cliente`) e tudo o que é de mídia.
//!
//! # As famílias
//!
//! Uma por fatia, da mais segura para a mais arriscada: [`texto`] e [`salas`]
//! na primeira.
//!
//! # As diferenças que ficaram
//!
//! Onde o app e a página respondem diferente ao mesmo pedido, a diferença
//! **não** foi igualada: a função recebe a [`Casca`] e cada uma segue a dela,
//! como antes. Cada diferença tem o seu teste, e está descrita na função.

use seele_proto::control::ClientMessage;
use seele_proto::ids::{ChannelId, MessageId, VoiceRoomId};

pub mod salas;
pub mod texto;

/// Quem pede: o app ou a página. O mesmo tipo do aperto de mão
/// ([`crate::aperto::Casca`]): as diferenças que ainda esperam decisão do dono
/// são todas do mesmo par.
pub use crate::aperto::Casca;

/// **Por que um comando foi recusado aqui**, antes de qualquer coisa sair.
///
/// Os nomes e os campos são os das variantes de mesmo nome do
/// `seele_ffi::ConnectionError`, e serializam no mesmo JSON: é o contrato com
/// a casca (`frases.js`), e mudar um deles muda a frase na tela dos dois
/// clientes. Os testes de baixo fixam o JSON de cada um, escrito à mão.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum ErroDoComando {
    /// Esta mensagem não existe no servidor: zero é o `id` de uma
    /// **pendente**, que o servidor ainda não confirmou.
    UnknownMessage,
    /// O corpo de uma edição ficou vazio depois de aparado.
    MensagemVazia,
    /// O corpo de uma edição passa do teto do fio. Nada saiu.
    MensagemGrandeDemais {
        /// O teto, em **bytes** (`seele_proto::control::MAX_BODY_LEN`).
        limite_bytes: u64,
    },
}

impl ErroDoComando {
    /// O corpo acima do teto, com o teto.
    #[must_use]
    pub const fn mensagem_grande_demais() -> Self {
        Self::MensagemGrandeDemais {
            limite_bytes: seele_proto::control::MAX_BODY_LEN as u64,
        }
    }
}

/// **Uma mensagem a mandar, já conferida.** Os nomes são os do comando da
/// casca; os campos, os da `ClientMessage` que ele vira.
///
/// Um tipo próprio, e não a `ClientMessage`, porque a FFI não escreve no fio:
/// ela põe um comando na fila do motor (`seele_core::enlace`), e cada verbo
/// tem lá o seu. Com o tipo próprio, a conversão da FFI é um `match`
/// exaustivo, e não um `match` sobre todas as mensagens do protocolo com um
/// braço «isto não acontece».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pedido {
    /// `ClientMessage::CreateVoiceRoom`.
    CriarSala {
        /// O nome, como a pessoa o escreveu (não aparado).
        nome: String,
        /// Os lugares da sala.
        lugares: u16,
        /// O canal de texto ligado à sala, se houver.
        linha: Option<ChannelId>,
    },
    /// `ClientMessage::CreateChannel`.
    CriarLinha {
        /// O nome, como a pessoa o escreveu (não aparado).
        nome: String,
    },
    /// `ClientMessage::RenameVoiceRoom`.
    RenomearSala {
        /// A sala.
        sala: VoiceRoomId,
        /// O nome novo, como a pessoa o escreveu (não aparado).
        nome: String,
    },
    /// `ClientMessage::RenameChannel`.
    RenomearLinha {
        /// O canal.
        linha: ChannelId,
        /// O nome novo, como a pessoa o escreveu (não aparado).
        nome: String,
    },
    /// `ClientMessage::RenameServer`.
    RenomearServidor {
        /// O nome novo, como a pessoa o escreveu (não aparado).
        nome: String,
    },
    /// `ClientMessage::DeleteVoiceRoom`.
    ApagarSala {
        /// A sala.
        sala: VoiceRoomId,
    },
    /// `ClientMessage::DeleteChannel`.
    ApagarLinha {
        /// O canal.
        linha: ChannelId,
    },
    /// `ClientMessage::RemoveMessage`.
    RemoverMensagem {
        /// A mensagem, nunca zero.
        mensagem: MessageId,
    },
    /// `ClientMessage::EditMessage` (protocolo 13).
    EditarMensagem {
        /// A mensagem, nunca zero.
        mensagem: MessageId,
        /// O corpo novo, aparado, não vazio e dentro do teto.
        corpo: String,
    },
}

impl From<Pedido> for ClientMessage {
    fn from(pedido: Pedido) -> Self {
        match pedido {
            Pedido::CriarSala {
                nome,
                lugares,
                linha,
            } => Self::CreateVoiceRoom {
                name: nome,
                limit: lugares,
                channel: linha,
            },
            Pedido::CriarLinha { nome } => Self::CreateChannel { name: nome },
            Pedido::RenomearSala { sala, nome } => Self::RenameVoiceRoom {
                voice_room: sala,
                name: nome,
            },
            Pedido::RenomearLinha { linha, nome } => Self::RenameChannel {
                channel: linha,
                name: nome,
            },
            Pedido::RenomearServidor { nome } => Self::RenameServer { name: nome },
            Pedido::ApagarSala { sala } => Self::DeleteVoiceRoom { voice_room: sala },
            Pedido::ApagarLinha { linha } => Self::DeleteChannel { channel: linha },
            Pedido::RemoverMensagem { mensagem } => Self::RemoveMessage { message: mensagem },
            Pedido::EditarMensagem { mensagem, corpo } => Self::EditMessage {
                id: mensagem,
                body: corpo,
            },
        }
    }
}

#[cfg(test)]
mod testes {
    //! **O JSON de cada erro, escrito à mão.** É o que a página entregava ao
    //! JavaScript antes da unificação (os `json!` de `seele_web::comandos`), e
    //! o que a FFI serializa do `ConnectionError`.

    use super::*;
    use serde_json::json;

    #[test]
    fn o_json_de_cada_erro_e_o_de_antes() {
        let em_json = |erro: ErroDoComando| serde_json::to_value(erro).unwrap();
        assert_eq!(
            em_json(ErroDoComando::UnknownMessage),
            json!("UnknownMessage")
        );
        assert_eq!(
            em_json(ErroDoComando::MensagemVazia),
            json!("MensagemVazia")
        );
        assert_eq!(
            em_json(ErroDoComando::mensagem_grande_demais()),
            json!({ "MensagemGrandeDemais": { "limite_bytes": 4096 } })
        );
    }

    /// Cada pedido vira a mensagem do fio com os campos no lugar, escrita à
    /// mão.
    #[test]
    fn cada_pedido_vira_a_sua_mensagem() {
        let casos = [
            (
                Pedido::CriarSala {
                    nome: " Sala ".into(),
                    lugares: 4,
                    linha: Some(ChannelId(7)),
                },
                ClientMessage::CreateVoiceRoom {
                    name: " Sala ".into(),
                    limit: 4,
                    channel: Some(ChannelId(7)),
                },
            ),
            (
                Pedido::CriarLinha {
                    nome: "geral".into(),
                },
                ClientMessage::CreateChannel {
                    name: "geral".into(),
                },
            ),
            (
                Pedido::RenomearSala {
                    sala: VoiceRoomId(2),
                    nome: "B".into(),
                },
                ClientMessage::RenameVoiceRoom {
                    voice_room: VoiceRoomId(2),
                    name: "B".into(),
                },
            ),
            (
                Pedido::RenomearLinha {
                    linha: ChannelId(3),
                    nome: "C".into(),
                },
                ClientMessage::RenameChannel {
                    channel: ChannelId(3),
                    name: "C".into(),
                },
            ),
            (
                Pedido::RenomearServidor { nome: "S".into() },
                ClientMessage::RenameServer { name: "S".into() },
            ),
            (
                Pedido::ApagarSala {
                    sala: VoiceRoomId(5),
                },
                ClientMessage::DeleteVoiceRoom {
                    voice_room: VoiceRoomId(5),
                },
            ),
            (
                Pedido::ApagarLinha {
                    linha: ChannelId(6),
                },
                ClientMessage::DeleteChannel {
                    channel: ChannelId(6),
                },
            ),
            (
                Pedido::RemoverMensagem {
                    mensagem: MessageId(8),
                },
                ClientMessage::RemoveMessage {
                    message: MessageId(8),
                },
            ),
            (
                Pedido::EditarMensagem {
                    mensagem: MessageId(9),
                    corpo: "novo".into(),
                },
                ClientMessage::EditMessage {
                    id: MessageId(9),
                    body: "novo".into(),
                },
            ),
        ];
        for (pedido, esperada) in casos {
            assert_eq!(ClientMessage::from(pedido), esperada);
        }
    }
}
