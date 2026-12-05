//! **Uma mensagem do servidor, dobrada no `Room`, e o que a casca ouve dela**,
//! num lugar só.
//!
//! Até aqui eram duas cópias: o `fold` da FFI (que avisava a casca do app pelo
//! `Event`) e o `Sessao::dobrar_com_eventos` do `seele-web` (que montava o
//! mesmo evento em JSON à mão, «flag por flag»), e a conformidade
//! (`dois_produtores_de_eventos.rs`) comparava as duas. Agora as duas chamam
//! [`dobrar`], e cada uma faz com o que volta a sua parte: a FFI converte o
//! [`Evento`] no `Event` dela (`From` exaustivo) e o manda aos ouvintes; a
//! página o serializa direto, e o JSON é o mesmo, porque os nomes das
//! variantes e dos campos são os do `Event`.
//!
//! # Por que efeitos, e não só eventos
//!
//! Quem dobra faz coisas **entre** um evento e o outro, e a ordem é contrato:
//! a revisão sobe **antes** do aviso (a casca relê o número quando o evento
//! chega), e a escolha de tela é esquecida antes do `ScreenChanged`. Por isso
//! [`dobrar`] devolve uma lista de [`Efeito`]s, na ordem em que cada lado os
//! aplica: os eventos, os contadores que sobem e o que só um dos lados faz
//! com o que a sala mudou (o volume de quem trocou de nome, a perda da subida
//! que a voz do app observa, as escolhas de tela de cada ponta). A função não
//! guarda estado nenhum fora do `Room`: o que é de um lado fica no lado.
//!
//! # O que fica de fora
//!
//! - **O peso de um canal** (`ChannelWeighed`, e a recusa de um
//!   `WeighChannel`): a fila de quem pediu é de cada lado (o
//!   `pending_weights` da FFI, os `pesos_pendentes` da página), e a recusa
//!   respondida **não** é dobrada. Cada lado decide antes de chamar.
//! - **As recusas de transferência** (`Room::transfers`): a FFI as drena no
//!   laço da conexão, depois de cada mensagem, e a página no fim do
//!   `dobrar_com_eventos`. O `TransferChanged` de cada lado leva os tipos
//!   dele, e a fila é a mesma.
//!
//! Os testes de baixo fixam, para cada caminho, a mensagem de entrada e os
//! efeitos esperados, escritos à mão, e o JSON de cada evento.

use seele_proto::control::ServerMessage;
use seele_proto::perfil::{ErroDeCampo, RecusaDePerfil};

use crate::retrato::{aviso_de, minha_tela_de, transmissoes_de, EndReason, Notice};
use crate::state::{Changed, Room};

/// Um aviso à casca, nos nomes e campos do `seele_ffi::Event`: é o JSON que a
/// página manda à casca, e a variante de mesmo nome que a FFI manda aos
/// ouvintes. Mudar um nome aqui muda o que as duas cascas recebem.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Evento {
    /// Uma parte da resposta de um pedido de MOD, sem ler o JSON.
    ModReply {
        /// O pedido.
        request: u32,
        /// Qual parte, a partir de zero.
        part: u32,
        /// Quantas partes.
        total: u32,
        /// A carga.
        payload: String,
    },
    /// Um aviso da metade de servidor de um MOD.
    ModAviso {
        /// O MOD.
        mod_id: String,
        /// O canal do aviso; `None` é o servidor inteiro.
        canal: Option<u32>,
        /// A carga, em JSON.
        carga: String,
    },
    /// A lista de pessoas mudou.
    RosterChanged,
    /// A conversa mudou.
    MessagesChanged,
    /// As salas ou os canais mudaram.
    ChannelsChanged,
    /// O nome ou a imagem do servidor mudou.
    ServerChanged,
    /// Os cargos desta sessão mudaram (ADR 0064), com a marca nova.
    CargosChanged {
        /// A marca que o `Room` já subiu.
        marca: u64,
    },
    /// Os perfis públicos mudaram (protocolo 12), com a marca nova.
    PerfisChanged {
        /// A marca que o `Room` já subiu.
        marca: u64,
    },
    /// O servidor recusou um pedido de perfil.
    PerfilRecusado {
        /// O motivo.
        motivo: RecusaDePerfil,
        /// Um erro por campo quando o motivo é `Campos`; vazio nos outros.
        campos: Vec<ErroDeCampo>,
    },
    /// O desfecho de um pedido de conjunto de MODs (protocolo 19).
    ConjuntoDeMods(crate::state::DesfechoDoConjunto),
    /// A lista de banidos mudou (protocolo 13).
    BanidosChanged,
    /// Medidas novas.
    TelemetryChanged,
    /// Um aviso para a faixa.
    NoticeRaised {
        /// O aviso, na forma da casca.
        notice: Notice,
    },
    /// O painel da tela precisa ser redesenhado.
    ScreenChanged,
    /// A sessão acabou.
    Ended {
        /// Por quê.
        reason: EndReason,
    },
}

/// Um dos números que **quem dobra** conta, e que a casca relê quando o
/// evento chega: o nome é o campo do `Snapshot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contador {
    /// `fora_do_ar_revision`: os membros mudaram. Sobe antes do
    /// `RosterChanged`.
    ForaDoAr,
    /// `person_icons_revision`: o retrato de uma pessoa mudou
    /// (`PersonIconChanged`). Sobe antes do `RosterChanged`.
    RetratosDasPessoas,
    /// `messages_revision`: a conversa mudou. Sobe antes do `MessagesChanged`.
    Conversa,
    /// `icon_revision`: a imagem do servidor mudou (`ServerIconChanged`). Sobe
    /// antes do `ServerChanged`.
    RetratoDoServidor,
}

/// Uma coisa a fazer depois de dobrar, na ordem em que vem.
#[derive(Debug, Clone, PartialEq)]
pub enum Efeito {
    /// Alguém trocou de nome (`PersonRenamed`): o volume escolhido para ela,
    /// que é guardado pelo apelido, muda de chave. O nome de antes foi lido do
    /// `Room` antes de ele aprender o novo. Só quando o nome mudou e a pessoa
    /// era conhecida.
    Renomeou {
        /// O nome de antes.
        antes: String,
        /// O de agora.
        agora: String,
    },
    /// O servidor contou quanto da subida desta ponta se perdeu
    /// (`UplinkLoss`): a malha do ADR 0036, que o app liga à voz. A página
    /// não tem a malha.
    PerdeuNaSubida {
        /// A fração perdida.
        fracao: f32,
    },
    /// Um número que quem dobra conta sobe de um.
    Sobe(Contador),
    /// As telas ou a lista de pessoas andaram: cada ponta esquece as escolhas
    /// de tela que a sala desfez, **antes** do `ScreenChanged` que pode vir
    /// logo atrás.
    TelasAndaram {
        /// A transmissão desta pessoa não existe mais (lida depois da dobra):
        /// o teto que ela pediu morre com ela.
        a_propria_saiu: bool,
    },
    /// Um aviso à casca.
    Evento(Evento),
}

/// **O que vai à casca sem passar pelo `Room`**: a resposta e o aviso de um
/// MOD, que não são estado da sala. `None` para qualquer outra mensagem.
///
/// [`dobrar`] começa por aqui; a FFI o chama sozinha quando não consegue o
/// `Room` (o cadeado envenenado), e a resposta ao MOD sai mesmo assim.
#[must_use]
pub fn evento_sem_sala(mensagem: &ServerMessage) -> Option<Evento> {
    match mensagem {
        ServerMessage::ModReply {
            request,
            part,
            total,
            payload,
        } => Some(Evento::ModReply {
            request: *request,
            part: *part,
            total: *total,
            payload: payload.clone(),
        }),
        ServerMessage::ModAviso {
            mod_id,
            canal,
            carga,
        } => Some(Evento::ModAviso {
            mod_id: mod_id.clone(),
            canal: canal.map(|canal| canal.0),
            carga: carga.clone(),
        }),
        _ => None,
    }
}

/// **Uma mensagem do servidor, dobrada no `Room`**, e o que cada ponta faz
/// depois, na ordem: os contadores subindo antes do aviso que os faz reler,
/// e os eventos na ordem do `fold` da FFI (a lista de gente, a conversa, os
/// canais, o servidor, os cargos, os perfis, as recusas de perfil, os
/// banidos, as medidas, o aviso, a tela, o fim).
///
/// As recusas de perfil saem uma a uma, da mais antiga à mais nova, e a fila
/// do `Room` fica vazia.
pub fn dobrar(room: &mut Room, mensagem: &ServerMessage) -> Vec<Efeito> {
    if let Some(evento) = evento_sem_sala(mensagem) {
        return vec![Efeito::Evento(evento)];
    }
    let mut efeitos = Vec::new();
    if let Some((antes, agora)) = renomeacao(room, mensagem) {
        efeitos.push(Efeito::Renomeou { antes, agora });
    }
    let mudou = room.apply(mensagem);
    if let ServerMessage::UplinkLoss { fraction } = mensagem {
        efeitos.push(Efeito::PerdeuNaSubida { fracao: *fraction });
    }
    if mudou.membros {
        efeitos.push(Efeito::Sobe(Contador::ForaDoAr));
    }
    if mudou.roster {
        // A revisão dos retratos das pessoas sobe aqui, e não no ramo do
        // servidor: o `PersonIconChanged` marca o roster, e o `ServerIconChanged`
        // marca o servidor. No ramo errado ela nunca subia, e o cache de
        // retratos da casca nunca invalidava.
        if matches!(mensagem, ServerMessage::PersonIconChanged { .. }) {
            efeitos.push(Efeito::Sobe(Contador::RetratosDasPessoas));
        }
        efeitos.push(Efeito::Evento(Evento::RosterChanged));
    }
    if mudou.messages {
        efeitos.push(Efeito::Sobe(Contador::Conversa));
        efeitos.push(Efeito::Evento(Evento::MessagesChanged));
    }
    if mudou.channels {
        efeitos.push(Efeito::Evento(Evento::ChannelsChanged));
    }
    if mudou.server {
        // Só quando foi a imagem: um nome novo já viaja inteiro no retrato.
        if matches!(mensagem, ServerMessage::ServerIconChanged { .. }) {
            efeitos.push(Efeito::Sobe(Contador::RetratoDoServidor));
        }
        efeitos.push(Efeito::Evento(Evento::ServerChanged));
    }
    if mudou.cargos {
        efeitos.push(Efeito::Evento(Evento::CargosChanged {
            marca: room.cargos.marca(),
        }));
    }
    if mudou.perfis {
        efeitos.push(Efeito::Evento(Evento::PerfisChanged {
            marca: room.perfis_marca,
        }));
    }
    if mudou.recusa_de_perfil {
        for recusa in std::mem::take(&mut room.recusas_de_perfil) {
            efeitos.push(Efeito::Evento(Evento::PerfilRecusado {
                motivo: recusa.motivo,
                campos: recusa.campos,
            }));
        }
    }
    if mudou.conjunto_de_mods {
        for desfecho in std::mem::take(&mut room.desfechos_do_conjunto) {
            efeitos.push(Efeito::Evento(Evento::ConjuntoDeMods(desfecho)));
        }
    }
    if mudou.banidos {
        efeitos.push(Efeito::Evento(Evento::BanidosChanged));
    }
    if mudou.telemetry {
        efeitos.push(Efeito::Evento(Evento::TelemetryChanged));
    }
    if mudou.notice {
        if let Some(notice) = room.notice.as_ref() {
            efeitos.push(Efeito::Evento(Evento::NoticeRaised {
                notice: aviso_de(notice),
            }));
        }
    }
    // Lido do `Room` depois da dobra: o que decide entre «acendeu» e «não
    // acendeu» quando só o roster andou é se há transmissão **agora**. E a
    // própria por identidade, e não «a da sala» (ADR 0054).
    if mudou.telas || mudou.roster {
        efeitos.push(Efeito::TelasAndaram {
            a_propria_saiu: minha_tela_de(room, None).is_none(),
        });
        if a_tela_mudou(mudou, !transmissoes_de(room, None).is_empty()) {
            efeitos.push(Efeito::Evento(Evento::ScreenChanged));
        }
    }
    if mudou.ended {
        let reason = room
            .ended
            .as_ref()
            .map_or(EndReason::LinkLost, |fim| fim.reason.into());
        efeitos.push(Efeito::Evento(Evento::Ended { reason }));
    }
    efeitos
}

/// Se o painel da tela precisa ser redesenhado.
///
/// Duas causas e não uma, e a segunda é o §5.1: a contagem de espectadores
/// anda quando o **roster** anda, sem nenhuma mensagem de tela ter chegado.
/// Sem ela, uma quinta pessoa entrando muda o que está saindo e a tela
/// continua escrevendo o número de antes.
///
/// `ha_tela` é lido **depois** de a mensagem ser dobrada, e por isso uma
/// transmissão que acabou de acabar ainda acende o evento: `changed.telas` é
/// a primeira parcela e não depende dele.
#[must_use]
pub const fn a_tela_mudou(changed: Changed, ha_tela: bool) -> bool {
    changed.telas || (changed.roster && ha_tela)
}

/// O nome de antes e o de agora de quem o servidor anunciou que trocou de
/// nome. `None` para qualquer outra mensagem, para uma pessoa que o `Room`
/// não conhece, e para um nome que não mudou.
fn renomeacao(room: &Room, mensagem: &ServerMessage) -> Option<(String, String)> {
    let ServerMessage::PersonRenamed { person, nickname } = mensagem else {
        return None;
    };
    let antes = &room.people.get(person)?.nickname;
    (antes != nickname).then(|| (antes.clone(), nickname.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seele_proto::control::{
        AlertReason, AlertSeverity, ChannelInfo, DisconnectReason, Membro, Permission,
        PersonProfile, Telemetry, VoiceRoomInfo,
    };
    use seele_proto::ids::{
        ChannelId, MessageId, PersonId, ScreenId, SessionId, Ssrc, VoiceRoomId,
    };
    use seele_proto::perfil::{CampoDoPerfil, MotivoDoCampo};

    use crate::retrato::{NoticeReason, Severity};
    use crate::SessionInfo;

    use Efeito::{Evento as E, Sobe, TelasAndaram};

    const EU: PersonId = PersonId(7);
    const SALA: VoiceRoomId = VoiceRoomId(2);

    fn sala() -> Room {
        let mut room = Room::new();
        room.adopt(
            &SessionInfo {
                id: SessionId(41),
                person: EU,
                ssrc: Ssrc(700),
                server: "Casa".into(),
                voice_rooms: vec![VoiceRoomInfo {
                    id: SALA,
                    name: "SALA-02".into(),
                    limit: 0,
                    password_required: false,
                    channel: Some(ChannelId(1)),
                }],
                channels: vec![ChannelInfo {
                    id: ChannelId(1),
                    name: "geral".into(),
                }],
                permissions: vec![Permission::Speak],
            },
            "marcela",
        );
        room
    }

    fn perfil(id: u64, apelido: &str) -> PersonProfile {
        PersonProfile {
            id: PersonId(id),
            nickname: apelido.into(),
            roles: Vec::new(),
            material_e2ee: None,
        }
    }

    fn entra(room: &mut Room, id: u64, apelido: &str) {
        let _ = room.apply(&ServerMessage::PersonJoined {
            voice_room: SALA,
            profile: perfil(id, apelido),
            ssrc: Ssrc(900),
        });
    }

    #[test]
    fn a_resposta_e_o_aviso_de_um_mod_vao_a_casca_sem_tocar_o_room() {
        let mut room = sala();
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::ModReply {
                    request: 3,
                    part: 0,
                    total: 1,
                    payload: r#"{"ok":true}"#.into(),
                }
            ),
            vec![E(Evento::ModReply {
                request: 3,
                part: 0,
                total: 1,
                payload: r#"{"ok":true}"#.into(),
            })]
        );
        let aviso = ServerMessage::ModAviso {
            mod_id: "seele/enquete".into(),
            canal: Some(ChannelId(1)),
            carga: r#"{"votos":2}"#.into(),
        };
        let esperado = Evento::ModAviso {
            mod_id: "seele/enquete".into(),
            canal: Some(1),
            carga: r#"{"votos":2}"#.into(),
        };
        assert_eq!(dobrar(&mut room, &aviso), vec![E(esperado.clone())]);
        assert_eq!(evento_sem_sala(&aviso), Some(esperado));
        assert_eq!(evento_sem_sala(&ServerMessage::Pong { timestamp: 1 }), None);
    }

    #[test]
    fn os_membros_sobem_o_fora_do_ar_antes_do_roster() {
        let mut room = sala();
        let efeitos = dobrar(
            &mut room,
            &ServerMessage::Membros {
                membros: vec![Membro {
                    id: PersonId(8),
                    nickname: "ana".into(),
                }],
                fim: true,
            },
        );
        assert_eq!(efeitos.first(), Some(&Sobe(Contador::ForaDoAr)));
        assert!(!efeitos.contains(&Sobe(Contador::RetratosDasPessoas)));
    }

    #[test]
    fn quem_entra_na_sala_sem_transmissao_nao_acende_a_tela() {
        let mut room = sala();
        let efeitos = dobrar(
            &mut room,
            &ServerMessage::PersonJoined {
                voice_room: SALA,
                profile: perfil(9, "bia"),
                ssrc: Ssrc(900),
            },
        );
        let sem_membros: Vec<_> = efeitos
            .into_iter()
            .filter(|efeito| *efeito != Sobe(Contador::ForaDoAr))
            .collect();
        assert_eq!(
            sem_membros,
            vec![
                E(Evento::RosterChanged),
                TelasAndaram {
                    a_propria_saiu: true
                },
            ]
        );
    }

    #[test]
    fn a_imagem_de_uma_pessoa_sobe_a_revisao_dos_retratos_antes_do_aviso() {
        let mut room = sala();
        entra(&mut room, 9, "bia");
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::PersonIconChanged {
                    person: PersonId(9),
                    icon: Some(vec![0x89, 0x50, 0x4e, 0x47]),
                }
            ),
            vec![
                Sobe(Contador::RetratosDasPessoas),
                E(Evento::RosterChanged),
                TelasAndaram {
                    a_propria_saiu: true
                },
            ]
        );
    }

    #[test]
    fn a_conversa_sobe_a_revisao_antes_do_aviso_e_a_repetida_nao_avisa() {
        let mut room = sala();
        let _ = room.apply(&ServerMessage::MovedToVoiceRoom { voice_room: SALA });
        let dita = ServerMessage::MessageReceived {
            channel: ChannelId(1),
            id: MessageId(51),
            author: PersonId(8),
            at_seconds: 1_790_000_000,
            author_nickname: "ana".into(),
            body: "oi".into(),
            replies_to: None,
            client_message_id: None,
            attachment: None,
        };
        // O canal não está aberto: a mensagem é não lida, e a contagem dela
        // está na lista de canais. A conversa vem antes dos canais.
        assert_eq!(
            dobrar(&mut room, &dita),
            vec![
                Sobe(Contador::Conversa),
                E(Evento::MessagesChanged),
                E(Evento::ChannelsChanged),
            ]
        );
        assert_eq!(dobrar(&mut room, &dita), Vec::new());
    }

    #[test]
    fn o_servidor_sobe_a_revisao_so_pela_imagem() {
        let mut room = sala();
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::ServerRenamed {
                    name: "Casa Nova".into()
                }
            ),
            vec![E(Evento::ServerChanged)]
        );
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::ServerIconChanged {
                    icon: Some(vec![0x89, 0x50, 0x4e, 0x47]),
                }
            ),
            vec![Sobe(Contador::RetratoDoServidor), E(Evento::ServerChanged)]
        );
    }

    #[test]
    fn um_canal_novo_e_as_medidas_avisam_cada_um_o_seu() {
        let mut room = sala();
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::ChannelCreated {
                    channel: ChannelInfo {
                        id: ChannelId(2),
                        name: "avisos".into(),
                    },
                }
            ),
            vec![E(Evento::ChannelsChanged)]
        );
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::Telemetry(Telemetry {
                    rtt_ms: Some(31.0),
                    jitter_ms: Some(2.5),
                    loss_fraction: Some(0.0),
                    subsystems: Vec::new(),
                })
            ),
            vec![E(Evento::TelemetryChanged)]
        );
    }

    #[test]
    fn a_perda_da_subida_vem_como_efeito_antes_das_medidas() {
        let mut room = sala();
        let efeitos = dobrar(&mut room, &ServerMessage::UplinkLoss { fraction: 0.04 });
        assert_eq!(
            efeitos.first(),
            Some(&Efeito::PerdeuNaSubida { fracao: 0.04 })
        );
    }

    #[test]
    fn um_alerta_levanta_o_aviso_na_forma_da_casca() {
        let mut room = sala();
        assert_eq!(
            dobrar(
                &mut room,
                &ServerMessage::Alert {
                    severity: AlertSeverity::Warning,
                    reason: AlertReason::VoiceRoomFull,
                    operator_text: None,
                }
            ),
            vec![E(Evento::NoticeRaised {
                notice: Notice {
                    severity: Severity::Warning,
                    reason: NoticeReason::VoiceRoomFull,
                    operator_text: None,
                },
            })]
        );
    }

    #[test]
    fn a_transmissao_que_comeca_e_a_troca_de_nome_com_ela_no_ar() {
        let mut room = sala();
        let _ = room.apply(&ServerMessage::MovedToVoiceRoom { voice_room: SALA });
        entra(&mut room, 9, "bia");
        let comecou = dobrar(
            &mut room,
            &ServerMessage::ScreenShareStarted {
                voice_room: SALA,
                person: PersonId(9),
                screen: ScreenId(3),
            },
        );
        assert_eq!(
            comecou,
            vec![
                TelasAndaram {
                    a_propria_saiu: true
                },
                E(Evento::ScreenChanged),
            ]
        );
        let minha = dobrar(
            &mut room,
            &ServerMessage::ScreenShareStarted {
                voice_room: SALA,
                person: EU,
                screen: ScreenId(4),
            },
        );
        assert_eq!(
            minha,
            vec![
                TelasAndaram {
                    a_propria_saiu: false
                },
                E(Evento::ScreenChanged),
            ]
        );
        // Com uma transmissão no ar, mexer em quem está na sala acende a tela;
        // o nome de antes vem primeiro, lido antes de o `Room` aprender o novo.
        let renomeada = dobrar(
            &mut room,
            &ServerMessage::PersonRenamed {
                person: PersonId(9),
                nickname: "bianca".into(),
            },
        );
        assert_eq!(
            renomeada.first(),
            Some(&Efeito::Renomeou {
                antes: "bia".into(),
                agora: "bianca".into(),
            })
        );
        assert!(renomeada.ends_with(&[
            E(Evento::RosterChanged),
            TelasAndaram {
                a_propria_saiu: false
            },
            E(Evento::ScreenChanged),
        ]));
    }

    #[test]
    fn o_mesmo_nome_ou_uma_pessoa_desconhecida_nao_renomeiam() {
        let mut room = sala();
        entra(&mut room, 9, "bia");
        let igual = dobrar(
            &mut room,
            &ServerMessage::PersonRenamed {
                person: PersonId(9),
                nickname: "bia".into(),
            },
        );
        assert!(!igual
            .iter()
            .any(|efeito| matches!(efeito, Efeito::Renomeou { .. })));
        let desconhecida = dobrar(
            &mut room,
            &ServerMessage::PersonRenamed {
                person: PersonId(99),
                nickname: "zeca".into(),
            },
        );
        assert!(!desconhecida
            .iter()
            .any(|efeito| matches!(efeito, Efeito::Renomeou { .. })));
    }

    #[test]
    fn a_recusa_de_perfil_sai_como_evento_e_esvazia_a_fila() {
        let mut room = sala();
        let efeitos = dobrar(
            &mut room,
            &ServerMessage::PerfilRecusado {
                motivo: RecusaDePerfil::Campos,
                campos: vec![ErroDeCampo {
                    campo: CampoDoPerfil::Bio,
                    motivo: MotivoDoCampo::Longo,
                }],
            },
        );
        assert_eq!(
            efeitos,
            vec![E(Evento::PerfilRecusado {
                motivo: RecusaDePerfil::Campos,
                campos: vec![ErroDeCampo {
                    campo: CampoDoPerfil::Bio,
                    motivo: MotivoDoCampo::Longo,
                }],
            })]
        );
        assert!(room.recusas_de_perfil.is_empty());
    }

    /// **O desfecho do conjunto à distância vem antes da queda** (protocolo
    /// 19): o servidor responde ao dono e logo derruba a sessão com
    /// `ModsMudaram`. Os dois saem como eventos, nessa ordem, e a fila fica
    /// vazia: é a ordem que deixa a casca gravar o sim antes de voltar.
    #[test]
    fn o_desfecho_do_conjunto_sai_antes_da_queda_e_esvazia_a_fila() {
        use crate::state::DesfechoDoConjunto;
        use seele_proto::conjunto_de_mods::RecusaDoConjunto;
        let mut room = sala();
        let identidade = "cd".repeat(32);
        let mut efeitos = dobrar(
            &mut room,
            &ServerMessage::ConjuntoDeModsDefinido {
                identidade: identidade.clone(),
            },
        );
        efeitos.extend(dobrar(
            &mut room,
            &ServerMessage::Disconnecting {
                reason: DisconnectReason::ModsMudaram,
            },
        ));
        assert_eq!(
            efeitos.first(),
            Some(&E(Evento::ConjuntoDeMods(DesfechoDoConjunto::Definido {
                identidade
            })))
        );
        assert!(matches!(efeitos.last(), Some(E(Evento::Ended { .. }))));
        assert!(room.desfechos_do_conjunto.is_empty());

        let mut room = sala();
        let efeitos = dobrar(
            &mut room,
            &ServerMessage::ConjuntoDeModsRecusado {
                motivo: RecusaDoConjunto::CatalogoForaDoAr,
                mod_id: "seele/multiplayer".into(),
                atual: String::new(),
            },
        );
        assert_eq!(
            efeitos,
            vec![E(Evento::ConjuntoDeMods(DesfechoDoConjunto::Recusado {
                motivo: RecusaDoConjunto::CatalogoForaDoAr,
                mod_id: "seele/multiplayer".into(),
                atual: String::new(),
            }))]
        );
        assert!(room.desfechos_do_conjunto.is_empty());
    }

    #[test]
    fn a_despedida_que_acaba_a_sessao_diz_o_motivo() {
        let mut room = sala();
        let efeitos = dobrar(
            &mut room,
            &ServerMessage::Disconnecting {
                reason: DisconnectReason::Kicked,
            },
        );
        assert_eq!(
            efeitos.last(),
            Some(&E(Evento::Ended {
                reason: EndReason::Kicked
            }))
        );
    }

    /// O JSON de cada evento, escrito à mão: é o que a casca da página recebe,
    /// e o do `seele_ffi::Event` de mesmo nome.
    #[test]
    fn o_json_de_cada_evento_e_o_da_casca() {
        let casos: Vec<(Evento, &str)> = vec![
            (
                Evento::ModReply {
                    request: 3,
                    part: 0,
                    total: 1,
                    payload: "{}".into(),
                },
                r#"{"ModReply":{"request":3,"part":0,"total":1,"payload":"{}"}}"#,
            ),
            (
                Evento::ModAviso {
                    mod_id: "a/b".into(),
                    canal: None,
                    carga: "1".into(),
                },
                r#"{"ModAviso":{"mod_id":"a/b","canal":null,"carga":"1"}}"#,
            ),
            (Evento::RosterChanged, r#""RosterChanged""#),
            (Evento::MessagesChanged, r#""MessagesChanged""#),
            (Evento::ChannelsChanged, r#""ChannelsChanged""#),
            (Evento::ServerChanged, r#""ServerChanged""#),
            (
                Evento::CargosChanged { marca: 4 },
                r#"{"CargosChanged":{"marca":4}}"#,
            ),
            (
                Evento::PerfisChanged { marca: 2 },
                r#"{"PerfisChanged":{"marca":2}}"#,
            ),
            (
                Evento::PerfilRecusado {
                    motivo: RecusaDePerfil::Campos,
                    campos: vec![ErroDeCampo {
                        campo: CampoDoPerfil::Bio,
                        motivo: MotivoDoCampo::Longo,
                    }],
                },
                r#"{"PerfilRecusado":{"motivo":"Campos","campos":[{"campo":"Bio","motivo":"Longo"}]}}"#,
            ),
            (Evento::BanidosChanged, r#""BanidosChanged""#),
            (Evento::TelemetryChanged, r#""TelemetryChanged""#),
            (
                Evento::NoticeRaised {
                    notice: Notice {
                        severity: Severity::Warning,
                        reason: NoticeReason::VoiceRoomFull,
                        operator_text: None,
                    },
                },
                r#"{"NoticeRaised":{"notice":{"severity":"Warning","reason":"VoiceRoomFull","operator_text":null}}}"#,
            ),
            (Evento::ScreenChanged, r#""ScreenChanged""#),
            (
                Evento::Ended {
                    reason: EndReason::FellBehind,
                },
                r#"{"Ended":{"reason":"FellBehind"}}"#,
            ),
        ];
        for (evento, json) in casos {
            assert_eq!(serde_json::to_string(&evento).unwrap(), json, "{evento:?}");
        }
    }

    #[test]
    fn o_roster_redesenha_a_tela_so_quando_ha_tela() {
        let so_roster = Changed {
            roster: true,
            ..Changed::default()
        };
        let so_tela = Changed {
            telas: true,
            ..Changed::default()
        };
        assert!(a_tela_mudou(so_roster, true));
        assert!(!a_tela_mudou(so_roster, false));
        assert!(a_tela_mudou(so_tela, false));
        assert!(a_tela_mudou(so_tela, true));
        assert!(!a_tela_mudou(Changed::default(), true));
    }
}
