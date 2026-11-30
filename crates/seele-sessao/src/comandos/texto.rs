//! **A conversa**: mandar, responder, editar, remover, e a chave de uma
//! pendente. A primeira fatia do pacote 5, com [`super::salas`].
//!
//! O que a pendente é, e o que a volta faz com ela, mora em `crate::state` e
//! em `crate::volta`; aqui só a conta de cada comando antes de ela existir.

use seele_proto::control::{ClientMessage, MessageRefusal};
use seele_proto::ids::{ChannelId, ClientMessageId, MessageId};

use super::{Casca, ErroDoComando, Pedido};

/// **Uma mensagem a anotar como pendente**, e a mandar ou não.
///
/// O que a casca faz com ela, na ordem: tira uma chave nova (cada casca tem a
/// sua contagem), anota a pendente com o [`Envio::corpo`] e o
/// [`Envio::responde_a`] (`Room::anotar_resposta`), e então — com
/// [`Envio::recusa`] — marca a pendente como recusada (`Room::recusar_envio`)
/// e **não** manda nada; sem ela, manda [`Envio::mensagem`]. Nos dois casos a
/// resposta é a chave, em texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envio {
    /// O corpo aparado, nunca vazio.
    pub corpo: String,
    /// A mensagem a que esta responde, se responde a alguma. Nunca zero.
    pub responde_a: Option<MessageId>,
    /// O corpo passa do teto do fio (`crate::volta::grande_demais`): a pendente
    /// nasce recusada, e nada sai. O quadro se recusaria a ser codificado, e o
    /// núcleo do desktop trataria isso como enlace caído.
    pub recusa: Option<MessageRefusal>,
}

impl Envio {
    /// A mensagem que sai, com o canal e a chave que a casca tirou.
    #[must_use]
    pub fn mensagem(&self, linha: ChannelId, chave: ClientMessageId) -> ClientMessage {
        ClientMessage::SendMessage {
            channel: linha,
            body: self.corpo.clone(),
            replies_to: self.responde_a,
            client_message_id: chave,
        }
    }
}

/// **Mandar uma mensagem, ou responder a uma** (`send_message`, com ou sem
/// `repliesTo`; no app, `send_message` e `send_reply`).
///
/// `Ok(None)` quando não sobrou texto depois de aparar: não há o que mandar, e
/// a casca responde a chave vazia (`""`), sem erro — quem apertou ENVIAR com o
/// campo em branco não pediu nada.
///
/// # A diferença que ficou
///
/// **Responder ao zero com o corpo em branco.** Zero é o `id` de uma
/// pendente, e não há como responder ao que o servidor ainda não tem: os dois
/// recusam com [`ErroDoComando::UnknownMessage`]. Mas em ordens diferentes:
///
/// - o app ([`Casca::App`], `Connection::send_reply`) confere o zero
///   **antes** de aparar: o corpo em branco respondendo ao zero é
///   `UnknownMessage`;
/// - a página ([`Casca::Pagina`]) apara **antes**: o mesmo pedido é
///   `Ok(None)`, a chave vazia.
///
/// Com texto, os dois recusam o zero igual.
///
/// # Errors
///
/// [`ErroDoComando::UnknownMessage`] quando `responde_a` é zero (na página, só
/// com texto).
pub fn enviar(
    casca: Casca,
    corpo: &str,
    responde_a: Option<u64>,
) -> Result<Option<Envio>, ErroDoComando> {
    let responde_ao_zero = responde_a == Some(0);
    if casca == Casca::App && responde_ao_zero {
        return Err(ErroDoComando::UnknownMessage);
    }
    let corpo = corpo.trim();
    if corpo.is_empty() {
        return Ok(None);
    }
    if responde_ao_zero {
        return Err(ErroDoComando::UnknownMessage);
    }
    Ok(Some(Envio {
        corpo: corpo.to_owned(),
        responde_a: responde_a.map(MessageId),
        recusa: crate::volta::grande_demais(corpo),
    }))
}

/// **A chave de uma pendente**, como a casca a manda (em texto: ela passa de
/// 2^53, e o `Number` do JavaScript a arredondaria).
///
/// `None` para um texto que não é número: não é a chave de pendente nenhuma.
/// TENTAR DE NOVO responde `false` («essa já foi confirmada», que é a honesta)
/// e DESCARTAR responde nada, nos dois clientes.
#[must_use]
pub fn chave_da_pendente(texto: &str) -> Option<ClientMessageId> {
    texto.parse::<u64>().ok().map(ClientMessageId)
}

/// **Remover uma mensagem** (`remover_mensagem`; no app, `remove_message`).
///
/// # Errors
///
/// [`ErroDoComando::UnknownMessage`] para o zero: uma pendente não existe no
/// servidor, e não há o que tirar de canal nenhum. Quem quer largar uma
/// pendente a descarta pela chave.
pub const fn remover_mensagem(mensagem: u64) -> Result<Pedido, ErroDoComando> {
    if mensagem == 0 {
        return Err(ErroDoComando::UnknownMessage);
    }
    Ok(Pedido::RemoverMensagem {
        mensagem: MessageId(mensagem),
    })
}

/// **Editar uma mensagem sua** (protocolo 13; `editar_mensagem`, no app
/// `edit_message`). O corpo passa pelo mesmo `trim` do envio.
///
/// O portão de versão não é daqui: é de quem escreve, com o número negociado
/// (`crate::perfil::portao_do_cliente`), e vem **depois** destas recusas nos
/// dois clientes.
///
/// # Errors
///
/// Nesta ordem: [`ErroDoComando::UnknownMessage`] para o zero (uma pendente),
/// [`ErroDoComando::MensagemVazia`] quando não sobrou texto, e
/// [`ErroDoComando::MensagemGrandeDemais`] acima do teto do fio.
pub fn editar_mensagem(mensagem: u64, corpo: &str) -> Result<Pedido, ErroDoComando> {
    if mensagem == 0 {
        return Err(ErroDoComando::UnknownMessage);
    }
    let corpo = corpo.trim();
    if corpo.is_empty() {
        return Err(ErroDoComando::MensagemVazia);
    }
    if crate::volta::grande_demais(corpo).is_some() {
        return Err(ErroDoComando::mensagem_grande_demais());
    }
    Ok(Pedido::EditarMensagem {
        mensagem: MessageId(mensagem),
        corpo: corpo.to_owned(),
    })
}

#[cfg(test)]
mod testes {
    //! Os valores de antes da unificação, escritos à mão: os da FFI
    //! (`Connection::enviar`, `send_reply`, `edit_message`, `remove_message`)
    //! e os da página (`seele_web::comandos`), que já eram iguais — menos a
    //! diferença de [`enviar`], que tem teste próprio.

    use super::*;
    use seele_proto::control::MAX_BODY_LEN;

    const AS_DUAS: [Casca; 2] = [Casca::App, Casca::Pagina];

    #[test]
    fn a_mensagem_sai_aparada_com_a_resposta_e_sem_recusa() {
        for casca in AS_DUAS {
            assert_eq!(
                enviar(casca, "  oi  ", None),
                Ok(Some(Envio {
                    corpo: "oi".into(),
                    responde_a: None,
                    recusa: None,
                }))
            );
            assert_eq!(
                enviar(casca, "concordo", Some(9)),
                Ok(Some(Envio {
                    corpo: "concordo".into(),
                    responde_a: Some(MessageId(9)),
                    recusa: None,
                }))
            );
        }
        let envio = enviar(Casca::Pagina, "x", Some(9)).unwrap().unwrap();
        assert_eq!(
            envio.mensagem(ChannelId(1), ClientMessageId(42)),
            ClientMessage::SendMessage {
                channel: ChannelId(1),
                body: "x".into(),
                replies_to: Some(MessageId(9)),
                client_message_id: ClientMessageId(42),
            }
        );
    }

    #[test]
    fn em_branco_nao_ha_o_que_mandar() {
        for casca in AS_DUAS {
            assert_eq!(enviar(casca, "", None), Ok(None));
            assert_eq!(enviar(casca, " \n\t ", None), Ok(None));
            assert_eq!(enviar(casca, "  ", Some(9)), Ok(None));
        }
    }

    /// O teto é de bytes: 4096 cabem, 4097 nascem recusados com o teto.
    #[test]
    fn acima_do_teto_a_pendente_nasce_recusada() {
        for casca in AS_DUAS {
            let cabe = "a".repeat(MAX_BODY_LEN);
            assert_eq!(enviar(casca, &cabe, None).unwrap().unwrap().recusa, None);
            let passa = "a".repeat(MAX_BODY_LEN + 1);
            assert_eq!(
                enviar(casca, &passa, None).unwrap().unwrap().recusa,
                Some(MessageRefusal::TooLong { limit: 4096 })
            );
            // 2049 letras «á» são 4098 bytes.
            let acentos = "á".repeat(2049);
            assert!(enviar(casca, &acentos, None)
                .unwrap()
                .unwrap()
                .recusa
                .is_some());
        }
    }

    #[test]
    fn responder_ao_zero_com_texto_e_recusado_nas_duas() {
        for casca in AS_DUAS {
            assert_eq!(
                enviar(casca, "x", Some(0)),
                Err(ErroDoComando::UnknownMessage)
            );
        }
    }

    /// **A diferença, presa**: o app confere o zero antes de aparar, a página
    /// depois. Ver o doc de [`enviar`].
    #[test]
    fn responder_ao_zero_em_branco_e_erro_no_app_e_nada_na_pagina() {
        assert_eq!(
            enviar(Casca::App, "   ", Some(0)),
            Err(ErroDoComando::UnknownMessage)
        );
        assert_eq!(enviar(Casca::Pagina, "   ", Some(0)), Ok(None));
    }

    #[test]
    fn a_chave_da_pendente_e_um_numero_em_texto() {
        assert_eq!(chave_da_pendente("42"), Some(ClientMessageId(42)));
        assert_eq!(
            chave_da_pendente("18446744073709551615"),
            Some(ClientMessageId(u64::MAX))
        );
        assert_eq!(chave_da_pendente("abc"), None);
        assert_eq!(chave_da_pendente(""), None);
        assert_eq!(chave_da_pendente("-1"), None);
        assert_eq!(chave_da_pendente("18446744073709551616"), None);
    }

    #[test]
    fn remover_recusa_o_zero() {
        assert_eq!(remover_mensagem(0), Err(ErroDoComando::UnknownMessage));
        assert_eq!(
            remover_mensagem(5),
            Ok(Pedido::RemoverMensagem {
                mensagem: MessageId(5)
            })
        );
    }

    /// As quatro saídas da edição, na ordem: o zero vence o corpo vazio, e o
    /// vazio vence o grande.
    #[test]
    fn a_edicao_recusa_na_ordem_e_sai_aparada() {
        assert_eq!(editar_mensagem(0, ""), Err(ErroDoComando::UnknownMessage));
        assert_eq!(editar_mensagem(5, "  "), Err(ErroDoComando::MensagemVazia));
        assert_eq!(
            editar_mensagem(5, &"a".repeat(MAX_BODY_LEN + 1)),
            Err(ErroDoComando::MensagemGrandeDemais { limite_bytes: 4096 })
        );
        assert_eq!(
            editar_mensagem(5, "  novo  "),
            Ok(Pedido::EditarMensagem {
                mensagem: MessageId(5),
                corpo: "novo".into(),
            })
        );
        // O teto conta depois de aparar.
        let com_margem = format!("  {}  ", "a".repeat(MAX_BODY_LEN));
        assert!(editar_mensagem(5, &com_margem).is_ok());
    }
}
