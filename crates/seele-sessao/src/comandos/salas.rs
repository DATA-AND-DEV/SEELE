//! **Salas, canais e o nome do servidor**: criar, renomear e apagar. A
//! primeira fatia do pacote 5, com [`super::texto`].
//!
//! Nada aqui confere se a pessoa pode: quem decide é o servidor
//! (`specs/08-seguranca.md`), e a recusa dele volta como aviso. Nada aqui
//! mexe no `Room` também: uma sala é um fato do servidor, e só ele diz que ela
//! existe, mudou de nome ou acabou.
//!
//! # O nome em branco
//!
//! Um nome que só tem espaço é **desistir**, e não um pedido: volta `None`,
//! e a casca responde `Ok` sem mandar nada — um botão apertado com a caixa
//! vazia não é um erro a pintar de vermelho, e o servidor recusaria de
//! qualquer jeito. O nome que sai é o que a pessoa escreveu, **sem** aparar:
//! os dois clientes sempre mandaram assim, e quem apara (e confere o teto) é
//! o servidor. Um nome acima do teto do fio não é recusado aqui: o
//! enquadramento o recusa, e cada casca diz isso no registro e segue
//! (`recusar_aqui` no motor do desktop, `Feito::nao_saiu` na página).

use seele_proto::ids::{ChannelId, VoiceRoomId};

use super::Pedido;

/// O nome que é desistir: vazio, ou só espaço.
fn em_branco(nome: &str) -> bool {
    nome.trim().is_empty()
}

/// **Criar uma sala de voz** (`criar_voice_room`; no app
/// `create_voice_room`). `linha` liga um canal de texto à sala; sem ele, a
/// sala é só de voz.
#[must_use]
pub fn criar_sala(nome: String, lugares: u16, linha: Option<u32>) -> Option<Pedido> {
    (!em_branco(&nome)).then(|| Pedido::CriarSala {
        nome,
        lugares,
        linha: linha.map(ChannelId),
    })
}

/// **Criar um canal de texto** (`criar_linha`; no app `create_channel`).
#[must_use]
pub fn criar_linha(nome: String) -> Option<Pedido> {
    (!em_branco(&nome)).then_some(Pedido::CriarLinha { nome })
}

/// **Renomear uma sala de voz** (`renomear_voice_room`; no app
/// `rename_voice_room`).
#[must_use]
pub fn renomear_sala(sala: u32, nome: String) -> Option<Pedido> {
    (!em_branco(&nome)).then_some(Pedido::RenomearSala {
        sala: VoiceRoomId(sala),
        nome,
    })
}

/// **Renomear um canal** (`renomear_linha`; no app `rename_channel`).
#[must_use]
pub fn renomear_linha(linha: u32, nome: String) -> Option<Pedido> {
    (!em_branco(&nome)).then_some(Pedido::RenomearLinha {
        linha: ChannelId(linha),
        nome,
    })
}

/// **Renomear o servidor** (`renomear_server`; no app `rename_server`).
#[must_use]
pub fn renomear_servidor(nome: String) -> Option<Pedido> {
    (!em_branco(&nome)).then_some(Pedido::RenomearServidor { nome })
}

/// **Apagar uma sala de voz** (`apagar_voice_room`; no app
/// `delete_voice_room`). Sem conferência deste lado: o servidor recusa a
/// última sala, e diz por quê.
#[must_use]
pub const fn apagar_sala(sala: u32) -> Pedido {
    Pedido::ApagarSala {
        sala: VoiceRoomId(sala),
    }
}

/// **Apagar um canal**, e tudo o que foi escrito nele (`apagar_linha`; no app
/// `delete_channel`).
#[must_use]
pub const fn apagar_linha(linha: u32) -> Pedido {
    Pedido::ApagarLinha {
        linha: ChannelId(linha),
    }
}

#[cfg(test)]
mod testes {
    //! Os valores de antes da unificação, escritos à mão: os dois clientes já
    //! eram iguais aqui (`Connection::create_voice_room` e companhia na FFI,
    //! os braços de `seele_web::comandos` na página).

    use super::*;

    #[test]
    fn em_branco_nao_ha_pedido() {
        for nome in ["", " ", "\t\n "] {
            assert_eq!(criar_sala(nome.into(), 4, None), None);
            assert_eq!(criar_linha(nome.into()), None);
            assert_eq!(renomear_sala(1, nome.into()), None);
            assert_eq!(renomear_linha(1, nome.into()), None);
            assert_eq!(renomear_servidor(nome.into()), None);
        }
    }

    /// O nome sai como veio, com os espaços: quem apara é o servidor.
    #[test]
    fn o_nome_sai_sem_aparar() {
        assert_eq!(
            criar_sala(" Sala ".into(), 4, Some(7)),
            Some(Pedido::CriarSala {
                nome: " Sala ".into(),
                lugares: 4,
                linha: Some(ChannelId(7)),
            })
        );
        assert_eq!(
            criar_sala("Sala".into(), 0, None),
            Some(Pedido::CriarSala {
                nome: "Sala".into(),
                lugares: 0,
                linha: None,
            })
        );
        assert_eq!(
            criar_linha(" geral".into()),
            Some(Pedido::CriarLinha {
                nome: " geral".into()
            })
        );
        assert_eq!(
            renomear_sala(2, "B ".into()),
            Some(Pedido::RenomearSala {
                sala: VoiceRoomId(2),
                nome: "B ".into(),
            })
        );
        assert_eq!(
            renomear_linha(3, "C".into()),
            Some(Pedido::RenomearLinha {
                linha: ChannelId(3),
                nome: "C".into(),
            })
        );
        assert_eq!(
            renomear_servidor("  S".into()),
            Some(Pedido::RenomearServidor { nome: "  S".into() })
        );
    }

    /// Um nome acima do teto do fio não é recusado aqui (ver o doc do
    /// módulo).
    #[test]
    fn o_nome_comprido_nao_e_recusado_aqui() {
        let comprido = "n".repeat(seele_proto::control::MAX_CHANNEL_NAME_LEN + 1);
        assert!(criar_linha(comprido.clone()).is_some());
        assert!(renomear_servidor(comprido).is_some());
    }

    #[test]
    fn apagar_nao_confere_nada() {
        assert_eq!(
            apagar_sala(5),
            Pedido::ApagarSala {
                sala: VoiceRoomId(5)
            }
        );
        assert_eq!(
            apagar_linha(6),
            Pedido::ApagarLinha {
                linha: ChannelId(6)
            }
        );
    }
}
