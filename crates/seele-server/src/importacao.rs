//! IMPORTAÇÃO — os verbos que trazem outro lugar para cá (protocolo 16, ADR
//! 0077).
//!
//! O app do proprietário, guiado pelo MOD importador, manda cargos, canais,
//! pessoas e mensagens do passado; este módulo decide quem pode, grava pela
//! persistência (`persistence::importacao`) e diz o que avisar.
//!
//! # As três regras, e onde cada uma mora
//!
//! - **Só o proprietário.** [`e_o_dono`] é a primeira pergunta de todo verbo
//!   e do fluxo do anexo, feita no instante do pedido e lida do banco. Nem o
//!   Administrador: escrever o passado de um servidor é decisão de quem é dono
//!   dele. Uma recusa não toca o banco.
//! - **Idempotente pela origem.** A pergunta «já existe?» e o índice único são
//!   da persistência; aqui só se traduz `novo`.
//! - **O histórico não é notícia.** [`atender`] devolve os avisos a difundir, e
//!   o lote de histórico não devolve nenhum: nada de `MessagePosted`, então
//!   nenhuma sessão recebe `MessageReceived`, nenhum MOD é chamado em
//!   `aoAcontecer` (`mods::despacho::momento_de` só vê o barramento) e nenhuma
//!   notificação toca. Cargos e canais, ao contrário, são avisados como os
//!   feitos à mão.
//!
//! # O servidor cego
//!
//! Nada muda aqui: o `corpo` de uma mensagem histórica e os bytes do anexo são
//! guardados como chegaram, cifrados pelo app quando o servidor é cego.

use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{MessageId, PersonId};
use seele_proto::importacao::{
    CabecalhoDeAnexoHistorico, RecusaDeImportacao, RespostaDaImportacao,
};

use crate::persistence::importacao::{self as banco, CanalImportado};
use crate::persistence::{now_seconds, Persistence};
use crate::server::{Event, Server};

/// O que um verbo de importação deu: a resposta, só para quem pediu, e os
/// avisos para o barramento (depois de gravado).
#[derive(Debug)]
pub struct Atendido {
    /// O número do pedido, ecoado.
    pub pedido: u32,
    /// A resposta.
    pub resposta: RespostaDaImportacao,
    /// O que difundir. Vazio numa recusa e em todo lote de histórico.
    pub avisos: Vec<Event>,
}

impl Atendido {
    fn recusado(pedido: u32, motivo: RecusaDeImportacao) -> Self {
        Self {
            pedido,
            resposta: RespostaDaImportacao::Recusada(motivo),
            avisos: Vec::new(),
        }
    }

    /// A mensagem do fio que leva a resposta.
    #[must_use]
    pub fn mensagem(&self) -> ServerMessage {
        ServerMessage::ImportacaoRespondida {
            pedido: self.pedido,
            resposta: self.resposta.clone(),
        }
    }
}

/// Se esta pessoa é o proprietário declarado deste servidor, agora.
///
/// O proprietário de `cargos` (ADR 0064): a conta cuja chave tem a impressão
/// que a máquina que hospeda declarou. Sem dono declarado, ninguém é.
///
/// # Errors
///
/// O banco.
pub fn e_o_dono(persistence: &Persistence, pessoa: PersonId) -> Result<bool> {
    Ok(
        crate::persistence::cargos::ler_estado_de(persistence.connection(), pessoa)?.proprietario
            == Some(pessoa),
    )
}

/// Atende um verbo de importação. `None` se a mensagem não é de importação.
///
/// Erro de banco vira [`RecusaDeImportacao::Falhou`] (registrado), inclusive
/// na pergunta do dono: a dúvida não importa nada.
pub fn atender(
    persistence: &mut Persistence,
    quem: PersonId,
    mensagem: &ClientMessage,
    cego: bool,
) -> Option<Atendido> {
    let pedido = match mensagem {
        ClientMessage::ImportarCargo { pedido, .. }
        | ClientMessage::ImportarCanal { pedido, .. }
        | ClientMessage::ImportarPessoa { pedido, .. }
        | ClientMessage::ImportarHistorico { pedido, .. } => *pedido,
        _ => return None,
    };
    Some(match e_o_dono(persistence, quem) {
        // **Num servidor cego, só o envelope cego** (ADR 0076), a mesma regra
        // do `SendMessage` (`crate::cego::corpo_aceito`): um lote com um corpo
        // em claro é recusado inteiro, e nada é gravado.
        Ok(true) if cego && lote_em_claro(mensagem) => {
            tracing::info!(pessoa = %quem, pedido, "importação recusada: corpo em claro num servidor cego");
            Atendido::recusado(pedido, RecusaDeImportacao::ServidorCego)
        }
        Ok(true) => match executar(persistence, quem, pedido, mensagem) {
            Ok(atendido) => atendido,
            Err(erro) => {
                tracing::warn!(%erro, pedido, "importação: o banco falhou; nada foi gravado");
                Atendido::recusado(pedido, RecusaDeImportacao::Falhou)
            }
        },
        Ok(false) => {
            tracing::info!(pessoa = %quem, pedido, "importação recusada: não é o proprietário");
            Atendido::recusado(pedido, RecusaDeImportacao::SoODono)
        }
        Err(erro) => {
            tracing::warn!(%erro, "importação: o banco não disse quem é o dono");
            Atendido::recusado(pedido, RecusaDeImportacao::Falhou)
        }
    })
}

/// Se um lote de histórico leva algum corpo que não é um envelope cego.
fn lote_em_claro(mensagem: &ClientMessage) -> bool {
    matches!(
        mensagem,
        ClientMessage::ImportarHistorico { lote, .. }
            if lote.iter().any(|m| !seele_proto::cego::e_corpo_cego(&m.corpo))
    )
}

/// Os verbos, já sabido que quem pede é o dono.
fn executar(
    persistence: &mut Persistence,
    dono: PersonId,
    pedido: u32,
    mensagem: &ClientMessage,
) -> Result<Atendido> {
    let feito = |resposta, avisos| Atendido {
        pedido,
        resposta,
        avisos,
    };
    Ok(match mensagem {
        ClientMessage::ImportarCargo {
            origem,
            nome,
            concede,
            restringe,
            posicao,
            ..
        } => match banco::importar_cargo(
            persistence,
            dono,
            origem,
            nome,
            concede,
            restringe,
            *posicao,
        )? {
            Ok(cargo) => {
                let avisos = cargo
                    .quadro
                    .map(|quadro| Event::CargosMudaram {
                        quadro: ServerMessage::QuadroDeCargos(quadro),
                        // Um cargo novo não está com ninguém: o efetivo de
                        // pessoa nenhuma mudou.
                        afetadas: Vec::new(),
                    })
                    .into_iter()
                    .collect();
                feito(
                    RespostaDaImportacao::Cargo {
                        cargo: cargo.cargo,
                        novo: cargo.novo,
                    },
                    avisos,
                )
            }
            Err(motivo) => Atendido::recusado(pedido, motivo),
        },
        ClientMessage::ImportarCanal {
            origem,
            nome,
            tipo,
            leitura_exige,
            escrita_exige,
            ..
        } => match banco::importar_canal(
            persistence,
            origem,
            nome,
            *tipo,
            *leitura_exige,
            *escrita_exige,
        )? {
            Ok(CanalImportado::Canal(canal, novo)) => {
                let resposta = RespostaDaImportacao::Canal {
                    canal: canal.id,
                    novo,
                };
                let avisos = if novo {
                    vec![Event::ChannelCreated { channel: canal }]
                } else {
                    Vec::new()
                };
                feito(resposta, avisos)
            }
            Ok(CanalImportado::Sala(sala, novo)) => {
                let resposta = RespostaDaImportacao::Sala {
                    sala: sala.id,
                    novo,
                };
                let avisos = if novo {
                    vec![Event::VoiceRoomCreated { voice_room: sala }]
                } else {
                    Vec::new()
                };
                feito(resposta, avisos)
            }
            Err(motivo) => Atendido::recusado(pedido, motivo),
        },
        ClientMessage::ImportarPessoa {
            origem,
            nome,
            icone,
            ..
        } => {
            // A mesma regra do `SetPersonIcon` e do ícone do servidor: o
            // quadro já passou por ela no `frame::read`; perguntar de novo
            // aqui é o que dá à recusa o nome certo se um dia o quadro deixar
            // de perguntar.
            if seele_proto::control::check_server_icon(icone.as_deref()).is_err() {
                return Ok(Atendido::recusado(
                    pedido,
                    RecusaDeImportacao::FiguraInvalida,
                ));
            }
            let pessoa = banco::importar_pessoa(persistence, origem, nome, icone.as_deref())?;
            // A figura vai a quem está dentro, para o histórico aberto agora
            // desenhá-la. A pessoa em si não é anunciada: não é membro.
            let avisos = pessoa
                .figura_nova
                .map(|icon| Event::PersonIconChanged {
                    person: pessoa.pessoa,
                    icon: Some(icon),
                })
                .into_iter()
                .collect();
            feito(
                RespostaDaImportacao::Pessoa {
                    pessoa: pessoa.pessoa,
                    novo: pessoa.novo,
                },
                avisos,
            )
        }
        ClientMessage::ImportarHistorico { channel, lote, .. } => {
            match banco::importar_historico(persistence, *channel, lote, now_seconds())? {
                Ok(gravado) => {
                    tracing::info!(
                        canal = %channel,
                        gravadas = gravado.gravadas,
                        ja_estavam = gravado.ja_estavam,
                        "importação: lote de histórico gravado"
                    );
                    // **Sem aviso nenhum**: o histórico não é notícia.
                    feito(
                        RespostaDaImportacao::Historico {
                            gravadas: gravado.gravadas,
                            ja_estavam: gravado.ja_estavam,
                        },
                        Vec::new(),
                    )
                }
                Err(motivo) => Atendido::recusado(pedido, motivo),
            }
        }
        _ => anyhow::bail!("não é um verbo de importação"),
    })
}

/// Distingue dois anexos históricos que chegariam ao mesmo arquivo de
/// rascunho.
static RASCUNHOS: AtomicU64 = AtomicU64::new(0);

/// Recebe um fluxo [`seele_proto::stream::StreamType::AnexoHistorico`] (o byte
/// do tipo já lido): o cabeçalho, os bytes, a mensagem do passado com o
/// arquivo dela.
///
/// Como o anexo comum (`transfer::receive`): o teto é conferido contra o
/// tamanho declarado **antes do primeiro byte** (`AnexoGrande`), os bytes vão
/// ao mesmo cofre pelo mesmo hash, e a mensagem só nasce quando eles fecharam.
/// Diferente dele: só o dono, idempotente pela origem (uma origem que já está
/// no canal responde `novo: false` sem ler os bytes) e **sem aviso** — o
/// histórico não é notícia. Sem o orçamento de bytes por pessoa: quem importa
/// é o dono, e o teto do cofre continua valendo.
///
/// Devolve a resposta a escrever no controle, ou `None` quando o cabeçalho
/// nem chegou (não há a quem responder).
pub async fn receber_anexo(
    cofre: Option<&crate::transfer::Vault>,
    server: &Server,
    pessoa: PersonId,
    fluxo: &mut crate::transporte::Recebe,
) -> Option<ServerMessage> {
    let cabecalho: CabecalhoDeAnexoHistorico = match crate::frame::read(fluxo).await {
        Ok(cabecalho) => cabecalho,
        Err(erro) => {
            tracing::debug!(%pessoa, %erro, "um anexo histórico chegou sem cabeçalho");
            let _ = fluxo.stop(crate::tela::CODIGO_DE_CORTE);
            return None;
        }
    };
    let pedido = cabecalho.pedido;
    let resposta = match receber_bytes(cofre, server, pessoa, &cabecalho, fluxo).await {
        Ok(resposta) => resposta,
        Err(erro) => {
            tracing::warn!(%pessoa, %erro, "importação: o anexo histórico falhou");
            RespostaDaImportacao::Recusada(RecusaDeImportacao::Falhou)
        }
    };
    if matches!(
        resposta,
        RespostaDaImportacao::Recusada(_) | RespostaDaImportacao::Anexo { novo: false, .. }
    ) {
        // O que não foi lido não fica pendurado: o app descobre agora.
        let _ = fluxo.stop(crate::tela::CODIGO_DE_CORTE);
    }
    Some(ServerMessage::ImportacaoRespondida { pedido, resposta })
}

async fn receber_bytes(
    cofre: Option<&crate::transfer::Vault>,
    server: &Server,
    pessoa: PersonId,
    cabecalho: &CabecalhoDeAnexoHistorico,
    fluxo: &mut crate::transporte::Recebe,
) -> Result<RespostaDaImportacao> {
    let recusa = |motivo| Ok(RespostaDaImportacao::Recusada(motivo));
    let canal = cabecalho.channel;
    let mensagem = &cabecalho.mensagem;

    // O dono, a origem que já está, e o lote de um: tudo antes do teto.
    {
        let guard = server.persistence.lock().await;
        if !e_o_dono(&guard, pessoa)? {
            tracing::info!(%pessoa, "anexo histórico recusado: não é o proprietário");
            return recusa(RecusaDeImportacao::SoODono);
        }
        if !crate::cego::corpo_aceito(server, &mensagem.corpo) {
            tracing::info!(%pessoa, "anexo histórico recusado: corpo em claro num servidor cego");
            return recusa(RecusaDeImportacao::ServidorCego);
        }
        if let Some(id) = banco::mensagem_da_origem(guard.connection(), canal, &mensagem.origem)? {
            return Ok(RespostaDaImportacao::Anexo {
                mensagem: id,
                novo: false,
            });
        }
        if let Err(motivo) = banco::conferir_lote(
            guard.connection(),
            canal,
            std::slice::from_ref(mensagem),
            now_seconds(),
        )? {
            return recusa(motivo);
        }
    }

    // Um servidor que não guarda arquivo tem teto zero: o app escreve o link.
    let Some(cofre) = cofre else {
        return recusa(RecusaDeImportacao::AnexoGrande);
    };
    let rascunho = format!(
        "historico-{}-{}",
        pessoa.get(),
        RASCUNHOS.fetch_add(1, Ordering::Relaxed)
    );
    let reserva = {
        // O cofre primeiro, a persistência depois. Sempre (ver `transfer`).
        let mut livro = cofre.ledger.lock().await;
        let guard = server.persistence.lock().await;
        match cofre
            .store
            .reserve(&mut livro, &guard, cabecalho.declared_len, &rascunho)?
        {
            Ok(reserva) => reserva,
            Err(motivo) => {
                // Grande demais para o arquivo, ou sem lugar no teto: nos dois
                // casos o app faz o mesmo — escreve o link na mensagem.
                tracing::info!(%pessoa, ?motivo, "anexo histórico acima do teto");
                return recusa(RecusaDeImportacao::AnexoGrande);
            }
        }
    };

    // Num servidor cego, os bytes também: o cabeçalho cego é conferido antes
    // de qualquer byte ir ao disco, como no anexo comum.
    let chegou = crate::transfer::drain(
        fluxo,
        reserva.scratch(),
        cabecalho.declared_len,
        server.cego.is_some(),
    )
    .await;
    let resumo = match chegou {
        Ok(resumo) if resumo == cabecalho.content_hash => resumo,
        Ok(_) | Err(_) => {
            tracing::info!(%pessoa, "anexo histórico: o tamanho ou o hash não fecharam");
            let mut livro = cofre.ledger.lock().await;
            cofre.store.abandon(&mut livro, reserva);
            return recusa(RecusaDeImportacao::Falhou);
        }
    };

    let mut livro = cofre.ledger.lock().await;
    let guard = server.persistence.lock().await;
    // Outra tentativa pode ter chegado antes, enquanto os bytes subiam.
    if let Some(id) = banco::mensagem_da_origem(guard.connection(), canal, &mensagem.origem)? {
        cofre.store.abandon(&mut livro, reserva);
        return Ok(RespostaDaImportacao::Anexo {
            mensagem: id,
            novo: false,
        });
    }
    let Some(id) = banco::gravar_uma(guard.connection(), canal, mensagem)? else {
        cofre.store.abandon(&mut livro, reserva);
        anyhow::bail!("a origem apareceu entre a pergunta e a gravação");
    };
    let hash = seele_proto::attachment::hex(&resumo);
    let guardado = cofre.store.keep(
        &mut livro,
        &guard,
        reserva,
        &crate::persistence::attachments::Landing {
            content_hash: &hash,
            message: id,
            file_name: &cabecalho.file_name,
            declared_type: &cabecalho.declared_type,
        },
    );
    if let Err(erro) = guardado {
        desfazer(&guard, id);
        return Err(erro);
    }
    tracing::info!(%pessoa, mensagem = %id, bytes = cabecalho.declared_len, "importação: anexo histórico guardado");
    Ok(RespostaDaImportacao::Anexo {
        mensagem: id,
        novo: true,
    })
}

/// Tira a mensagem cujo arquivo não ficou (ver `banco::desfazer_mensagem`).
fn desfazer(persistence: &Persistence, id: MessageId) {
    if let Err(erro) = banco::desfazer_mensagem(persistence.connection(), id) {
        tracing::error!(%erro, mensagem = %id, "não consegui desfazer a mensagem sem anexo");
    }
}
