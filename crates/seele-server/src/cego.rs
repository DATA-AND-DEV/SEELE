//! **O servidor cego** (ADR 0076): o servidor que guarda o texto, os anexos e
//! as chaves do grupo sem poder abrir nada.
//!
//! O servidor **não tem chave nenhuma**. O que ele faz é de carteiro e de
//! porteiro: guarda o envelope selado de cada chave por (época, pessoa) e o
//! entrega a cada conexão; pede ao dono a primeira época e, quando alguém sai
//! do grupo (banido ou expulso), pede um giro a quem tem a época atual; pede a
//! quem tem a chave que a entregue a quem chegou sem ela; e recusa o que
//! chegaria em claro. A forma do que ele confere é toda de
//! [`seele_proto::cego`] (`e_corpo_cego`, `e_anexo_cego`, os tetos).
//!
//! O barramento leva os avisos cegos como [`crate::server::Event::Cego`], com
//! o destino dito em [`Destino`]: a sessão de cada conexão decide se o aviso é
//! dela (uma pergunta ao banco, rara: só quando uma chave muda de mãos).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use seele_proto::cego::{
    ChaveDeMembro, EnvelopeDaChave, Grupo, RecusaCega, MAX_ENVELOPES_POR_MENSAGEM,
    MAX_EPOCAS_POR_PEDIDO, MAX_MEMBROS_POR_MENSAGEM,
};
use seele_proto::control::{ClientMessage, Permission, ServerMessage};
use seele_proto::ids::PersonId;
use seele_proto::quem_tem_a_chave::{EntradaDaLista, RegistroDaChave, MAX_REGISTROS_POR_MENSAGEM};

use crate::persistence::Persistence;
use crate::server::{Event, Server};

/// Quantos remetentes de mídia se reservam no banco de cada vez.
pub const BLOCO_DE_REMETENTES: u32 = 1024;

/// O primeiro protocolo que entra num servidor cego (o do `CegoEstado`): um
/// par anterior mandaria texto em claro e não leria nada.
#[must_use]
pub const fn protocolo_minimo() -> u8 {
    seele_proto::vocabulario::desde(&ServerMessage::CegoEstado {
        grupo: Grupo([0; seele_proto::cego::BYTES_DO_GRUPO]),
        epoca: 0,
    })
}

/// Por que o `seeled` não sobe cego.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NaoSobeCego {
    /// `--cego` com `--nuvem` (ou `--nuvem` num banco cego): na 2.0 a nuvem
    /// não liga num servidor cego (ADR 0076, decisão 5).
    #[error(
        "a nuvem não liga num servidor cego: lá quem sorteia a chave da voz é quem hospeda, \
         e num servidor cego quem hospeda não pode tê-la (ADR 0076). Suba sem --nuvem"
    )]
    ComNuvem,
}

/// O servidor cego de pé: o grupo, que não muda, e o que vive só na memória.
#[derive(Debug)]
pub struct Cego {
    /// O id do grupo, sorteado quando o banco nasceu cego.
    pub grupo: Grupo,
    /// A faixa de remetentes reservada no banco: `(próximo, fim exclusivo)`.
    faixa: std::sync::Mutex<(u32, u32)>,
}

/// A quem um aviso cego vai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destino {
    /// Às conexões desta pessoa.
    Pessoa(PersonId),
    /// A quem tem o envelope desta época.
    QuemTem(u32),
    /// A todos.
    Todos,
}

/// Um aviso cego no barramento.
#[derive(Debug, Clone)]
pub struct Aviso {
    /// A quem.
    pub destino: Destino,
    /// Menos esta pessoa (quem chegou sem a chave não é chamado a entregá-la
    /// a si mesmo; quem saiu não é chamado a girar).
    pub exceto: Option<PersonId>,
    /// O quadro.
    pub mensagem: ServerMessage,
}

impl Cego {
    /// Sobe o servidor cego, se o banco é cego ou se `nascer` pede que nasça.
    ///
    /// - Banco cego: sobe cego, com ou sem `nascer` (não há volta).
    /// - Banco em claro com `nascer`: nasce cego, se não tem mensagem nenhuma
    ///   (não há conversão: [`crate::persistence::cego::NaoNasceCego`]).
    /// - Banco em claro sem `nascer`: `None`, o servidor de sempre.
    ///
    /// `com_nuvem` recusa nos dois primeiros casos ([`NaoSobeCego::ComNuvem`]).
    ///
    /// # Errors
    ///
    /// As recusas acima, ou o banco.
    pub fn subir(
        persistence: &mut Persistence,
        nascer: bool,
        com_nuvem: bool,
    ) -> Result<Option<Self>> {
        let estado = match crate::persistence::cego::estado(persistence)? {
            Some(estado) => {
                if com_nuvem {
                    return Err(NaoSobeCego::ComNuvem.into());
                }
                if !nascer {
                    tracing::warn!(
                        "este banco é de um servidor cego e sobe cego, mesmo sem --cego: \
                         um servidor cego não volta a ser em claro"
                    );
                }
                estado
            }
            None if nascer => {
                if com_nuvem {
                    return Err(NaoSobeCego::ComNuvem.into());
                }
                let grupo = Grupo(
                    seele_proto::cego::acaso()
                        .map_err(|erro| anyhow::anyhow!("não deu para sortear o grupo: {erro}"))?,
                );
                let estado = crate::persistence::cego::nascer(persistence, grupo)?;
                tracing::info!(
                    "o servidor nasceu cego (ADR 0076): o conteúdo chega e fica cifrado"
                );
                estado
            }
            None => return Ok(None),
        };
        tracing::info!(
            epoca = estado.epoca,
            giro_pendente = estado.giro_pendente,
            "servidor cego: o texto, os anexos, a voz e a tela chegam cifrados, e este servidor \
             não tem a chave; ele ainda vê quem está conectado, de onde, quando, e o tamanho do que passa"
        );
        Ok(Some(Self {
            grupo: estado.grupo,
            faixa: std::sync::Mutex::new((0, 0)),
        }))
    }

    /// Um remetente de mídia que nunca se repete neste servidor, nem depois
    /// de um reinício: tirado de uma faixa reservada no banco em blocos de
    /// [`BLOCO_DE_REMETENTES`]. `None` quando os `u32` acabaram.
    ///
    /// # Errors
    ///
    /// O banco.
    pub fn remetente(&self, persistence: &Persistence) -> Result<Option<u32>> {
        let mut faixa = self
            .faixa
            .lock()
            .map_err(|_| anyhow::anyhow!("a faixa de remetentes envenenou"))?;
        if faixa.0 >= faixa.1 {
            match crate::persistence::cego::reservar_remetentes(persistence, BLOCO_DE_REMETENTES)? {
                Some(nova) => *faixa = nova,
                None => return Ok(None),
            }
        }
        let remetente = faixa.0;
        faixa.0 = faixa.0.saturating_add(1);
        Ok(Some(remetente))
    }
}

/// **Quem foi expulso** (o banido já sai pelo banco, pela tabela `bans`): fica
/// de fora das listas de giro, dos pedidos de entrega e dos envelopes novos
/// até entrar de novo por um convite válido. Gravado no banco (migração 26),
/// e não na memória: um reinício do `seeled` não devolve a chave a ninguém.
/// Ver o ADR 0076.
///
/// `None` quando o banco não respondeu: quem chama recusa (fecha), em vez de
/// tratar todo mundo como não expulso.
fn removidos(persistence: &Persistence) -> Option<HashSet<PersonId>> {
    crate::persistence::cego::expulsos(persistence)
        .inspect_err(|erro| {
            tracing::warn!(%erro, "servidor cego: não deu para ler quem foi expulso");
        })
        .ok()
}

/// Manda um aviso cego pelo barramento.
pub fn avisar(
    server: &Server,
    destino: Destino,
    exceto: Option<PersonId>,
    mensagem: ServerMessage,
) {
    let _ = server.events.send(Event::Cego(Arc::new(Aviso {
        destino,
        exceto,
        mensagem,
    })));
}

/// Se este aviso é para esta pessoa.
pub async fn e_para(server: &Server, pessoa: PersonId, aviso: &Aviso) -> bool {
    if aviso.exceto == Some(pessoa) {
        return false;
    }
    match aviso.destino {
        Destino::Pessoa(alvo) => alvo == pessoa,
        Destino::Todos => true,
        Destino::QuemTem(epoca) => {
            let guard = server.persistence.lock().await;
            crate::persistence::cego::tem_epoca(&guard, pessoa, epoca).unwrap_or(false)
        }
    }
}

/// Guarda o material que a pessoa publicou no `Hello`, conferido contra a
/// identidade dela. Um material ausente ou torto não impede a entrada: a
/// pessoa entra sem material, não recebe chave, e o registro diz.
pub fn guardar_material(
    persistence: &Persistence,
    pessoa: PersonId,
    identidade: &[u8],
    material: Option<&[u8]>,
) {
    let conferido = material.and_then(|material| {
        match seele_proto::cego::conferir_material(identidade, material) {
            Ok(_) => Some(material),
            Err(erro) => {
                tracing::warn!(
                    %pessoa,
                    %erro,
                    "servidor cego: o material de chave do Hello não confere; a pessoa entra sem \
                     material e não recebe a chave do grupo até publicar um que confira"
                );
                None
            }
        }
    });
    if material.is_none() {
        tracing::warn!(
            %pessoa,
            "servidor cego: o Hello veio sem material de chave; a pessoa entra e não recebe a chave do grupo"
        );
    }
    if let Err(erro) = crate::persistence::cego::guardar_material(persistence, pessoa, conferido) {
        tracing::warn!(%pessoa, %erro, "servidor cego: não deu para guardar o material de chave");
    }
}

fn e_dono(persistence: &Persistence, pessoa: PersonId) -> bool {
    crate::persistence::cego::identidade(persistence, pessoa)
        .ok()
        .flatten()
        .is_some_and(|chave| {
            crate::cargos::e_o_proprietario(
                persistence,
                &seele_proto::transport::key_fingerprint(&chave),
            )
        })
}

/// Os membros a quem uma época nova deve ir: todo membro com material, menos
/// os removidos, até o teto de um quadro (os que não couberem recebem depois
/// pelo `CegoFaltaChave`).
fn para_selar(persistence: &Persistence) -> Vec<ChaveDeMembro> {
    let Some(removidos) = removidos(persistence) else {
        return Vec::new();
    };
    crate::persistence::cego::membros_com_material(persistence)
        .unwrap_or_else(|erro| {
            tracing::warn!(%erro, "servidor cego: não deu para ler os membros com material");
            Vec::new()
        })
        .into_iter()
        .filter(|membro| !removidos.contains(&membro.pessoa))
        .take(MAX_MEMBROS_POR_MENSAGEM)
        .collect()
}

/// Os pedidos de entrega de quem está sem alguma época que existe: um
/// `CegoFaltaChave` por membro com material (menos os removidos e `menos`).
fn faltas(persistence: &Persistence, menos: Option<PersonId>) -> Vec<ServerMessage> {
    let Some(removidos) = removidos(persistence) else {
        return Vec::new();
    };
    crate::persistence::cego::membros_com_material(persistence)
        .unwrap_or_default()
        .into_iter()
        .filter(|membro| Some(membro.pessoa) != menos && !removidos.contains(&membro.pessoa))
        .filter_map(|membro| {
            let epocas = crate::persistence::cego::epocas_que_faltam(
                persistence,
                membro.pessoa,
                MAX_EPOCAS_POR_PEDIDO,
            )
            .ok()?;
            (!epocas.is_empty()).then_some(ServerMessage::CegoFaltaChave { membro, epocas })
        })
        .collect()
}

fn em_partes(envelopes: Vec<EnvelopeDaChave>) -> Vec<ServerMessage> {
    envelopes
        .chunks(MAX_ENVELOPES_POR_MENSAGEM)
        .map(|parte| ServerMessage::CegoChaves {
            envelopes: parte.to_vec(),
        })
        .collect()
}

/// **A lista em partes** (protocolo 17): a primeira com `de_novo` quando é a
/// inteira. Uma lista inteira vazia ainda sai, numa parte: é ela que diz ao
/// app que este servidor guarda a lista.
fn lista_em_partes(entradas: &[EntradaDaLista], inteira: bool) -> Vec<ServerMessage> {
    if entradas.is_empty() {
        return if inteira {
            vec![ServerMessage::CegoLista {
                entradas: Vec::new(),
                de_novo: true,
                resposta: false,
            }]
        } else {
            Vec::new()
        };
    }
    entradas
        .chunks(MAX_REGISTROS_POR_MENSAGEM)
        .enumerate()
        .map(|(n, parte)| ServerMessage::CegoLista {
            entradas: parte.to_vec(),
            de_novo: inteira && n == 0,
            resposta: false,
        })
        .collect()
}

/// **Avisa a todos as linhas da lista que mudaram** (um envelope novo, um
/// registro novo), menos `exceto`. O portão por versão da sessão deixa um par
/// 16 de fora.
fn avisar_linhas(
    server: &Server,
    persistence: &Persistence,
    quais: &[(u32, PersonId)],
    exceto: Option<PersonId>,
) {
    if quais.is_empty() {
        return;
    }
    let entradas = crate::persistence::cego::entradas(persistence, quais).unwrap_or_else(|erro| {
        tracing::warn!(%erro, "servidor cego: não deu para ler as linhas da lista");
        Vec::new()
    });
    for parte in lista_em_partes(&entradas, false) {
        avisar(server, Destino::Todos, exceto, parte);
    }
}

/// O que uma conexão recebe ao entrar num servidor cego.
#[derive(Debug, Default)]
pub struct Entrada {
    /// Os quadros, na ordem: `CegoEstado`, `CegoChaves`, o envelope do
    /// convite, e os pedidos (giro, entregas pendentes).
    pub quadros: Vec<ServerMessage>,
    /// Se a pessoa entrou com um convite que levava a chave: ela pode selar
    /// as chaves para si (`CegoEntregar`).
    pub com_a_chave_do_convite: bool,
}

/// **A entrada de uma conexão** num servidor cego, logo depois da `Session`:
/// o estado, as chaves dela, o envelope do convite que ela gastou, e o que
/// lhe cabe pedir. E, para os outros, o pedido de entrega das épocas que ela
/// não tem.
pub async fn na_entrada(server: &Server, pessoa: PersonId, convite: Option<&str>) -> Entrada {
    let Some(cego) = server.cego.as_deref() else {
        return Entrada::default();
    };
    let guard = server.persistence.lock().await;
    let estado = match crate::persistence::cego::estado(&guard) {
        Ok(Some(estado)) => estado,
        Ok(None) => return Entrada::default(),
        Err(erro) => {
            tracing::warn!(%erro, "servidor cego: não deu para ler o estado");
            return Entrada::default();
        }
    };
    let mut entrada = Entrada::default();
    entrada.quadros.push(ServerMessage::CegoEstado {
        grupo: cego.grupo,
        epoca: estado.epoca,
    });
    // A lista de quem tem a chave, inteira, logo depois do estado (o 17; a
    // sessão não a escreve a um par 16). Vem antes de qualquer pedido de giro
    // ou de entrega: é por ela que o app sabe que pode registrar o que selar.
    let lista = crate::persistence::cego::lista(&guard).unwrap_or_else(|erro| {
        tracing::warn!(%erro, "servidor cego: não deu para ler a lista de quem tem a chave");
        Vec::new()
    });
    entrada.quadros.extend(lista_em_partes(&lista, true));
    let minhas = crate::persistence::cego::envelopes_de(&guard, pessoa).unwrap_or_default();
    let tem_a_atual = estado.epoca > 0 && minhas.iter().any(|e| e.epoca == estado.epoca);
    entrada.quadros.extend(em_partes(minhas));
    if let Some(token) = convite {
        if let Ok(Some(envelope)) = crate::persistence::cego::envelope_do_convite(&guard, token) {
            entrada
                .quadros
                .push(ServerMessage::CegoEnvelopeDoConvite { envelope });
            entrada.com_a_chave_do_convite = true;
        }
    }
    let removida = removidos(&guard).is_none_or(|removidos| removidos.contains(&pessoa));
    if estado.epoca == 0 && e_dono(&guard, pessoa) {
        // A primeira época nasce no app do dono.
        entrada.quadros.push(ServerMessage::CegoGire {
            epoca: 1,
            membros: para_selar(&guard),
        });
    } else if tem_a_atual && !removida {
        // Quem tem a chave atual é chamado ao giro pendente, e a entregar o
        // que falta a quem chegou enquanto ninguém com a chave estava aqui.
        if estado.giro_pendente == estado.epoca.saturating_add(1) {
            entrada.quadros.push(ServerMessage::CegoGire {
                epoca: estado.giro_pendente,
                membros: para_selar(&guard),
            });
        }
        entrada.quadros.extend(faltas(&guard, Some(pessoa)));
    }
    // E quem chegou sem alguma época pede a quem a tem.
    if estado.epoca > 0 && !removida {
        if let Ok(Some(membro)) = crate::persistence::cego::membro(&guard, pessoa) {
            let epocas =
                crate::persistence::cego::epocas_que_faltam(&guard, pessoa, MAX_EPOCAS_POR_PEDIDO)
                    .unwrap_or_default();
            if !epocas.is_empty() {
                drop(guard);
                avisar(
                    server,
                    Destino::QuemTem(estado.epoca),
                    Some(pessoa),
                    ServerMessage::CegoFaltaChave { membro, epocas },
                );
            }
        }
    }
    entrada
}

/// **Atende um pedido cego** e devolve o que responder a quem pediu. O que
/// vai para os outros sai pelo barramento.
pub async fn atender(
    server: &Server,
    pessoa: PersonId,
    com_a_chave_do_convite: bool,
    pedido: ClientMessage,
) -> Vec<ServerMessage> {
    let recusa = |motivo| vec![ServerMessage::CegoRecusado { motivo }];
    let Some(cego) = server.cego.as_deref() else {
        tracing::info!(%pessoa, "pedido cego num servidor em claro");
        return recusa(RecusaCega::NaoECego);
    };
    match pedido {
        ClientMessage::CegoNovaEpoca { epoca, envelopes } => {
            nova_epoca(server, cego, pessoa, epoca, &envelopes).await
        }
        ClientMessage::CegoEntregar { envelopes } => {
            entregar(server, pessoa, com_a_chave_do_convite, &envelopes).await
        }
        ClientMessage::CegoCriarConvite {
            observacao,
            entra_direto,
            envelope,
        } => criar_convite(server, pessoa, observacao, entra_direto, &envelope).await,
        ClientMessage::CegoRegistrar { registros } => {
            registrar(server, cego, pessoa, &registros).await
        }
        ClientMessage::CegoPedirRemetente => {
            let guard = server.persistence.lock().await;
            match cego.remetente(&guard) {
                Ok(Some(remetente)) => vec![ServerMessage::CegoRemetente { remetente }],
                Ok(None) => {
                    tracing::error!("servidor cego: os remetentes de mídia acabaram");
                    recusa(RecusaCega::FalhaDoServidor)
                }
                Err(erro) => {
                    tracing::warn!(%erro, "servidor cego: não deu para reservar remetentes");
                    recusa(RecusaCega::FalhaDoServidor)
                }
            }
        }
        _ => Vec::new(),
    }
}

async fn nova_epoca(
    server: &Server,
    cego: &Cego,
    pessoa: PersonId,
    epoca: u32,
    envelopes: &[EnvelopeDaChave],
) -> Vec<ServerMessage> {
    let mut guard = server.persistence.lock().await;
    let Some(removidos) = removidos(&guard) else {
        return vec![ServerMessage::CegoRecusado {
            motivo: RecusaCega::FalhaDoServidor,
        }];
    };
    if removidos.contains(&pessoa) {
        return vec![ServerMessage::CegoRecusado {
            motivo: RecusaCega::SemPermissao,
        }];
    }
    // Quem foi removido não recebe a época nova, nem que quem girou o liste.
    let envelopes: Vec<EnvelopeDaChave> = envelopes
        .iter()
        .filter(|envelope| !removidos.contains(&envelope.para))
        .cloned()
        .collect();
    let dono = e_dono(&guard, pessoa);
    let criada =
        match crate::persistence::cego::criar_epoca(&mut guard, pessoa, dono, epoca, &envelopes) {
            Ok(Ok(criada)) => criada,
            Ok(Err(motivo)) => {
                tracing::info!(%pessoa, epoca, ?motivo, "servidor cego: época nova recusada");
                return vec![ServerMessage::CegoRecusado { motivo }];
            }
            Err(erro) => {
                tracing::warn!(%pessoa, epoca, %erro, "servidor cego: não deu para gravar a época");
                return vec![ServerMessage::CegoRecusado {
                    motivo: RecusaCega::FalhaDoServidor,
                }];
            }
        };
    tracing::info!(
        %pessoa,
        epoca,
        envelopes = criada.envelopes.len(),
        "servidor cego: época nova"
    );
    let pedidos = faltas(&guard, None)
        .into_iter()
        .filter(|falta| matches!(falta, ServerMessage::CegoFaltaChave { epocas, .. } if epocas.contains(&epoca)))
        .collect::<Vec<_>>();
    let linhas: Vec<(u32, PersonId)> = criada.envelopes.iter().map(|e| (e.epoca, e.para)).collect();
    avisar_linhas(server, &guard, &linhas, None);
    drop(guard);
    for envelope in criada.envelopes {
        avisar(
            server,
            Destino::Pessoa(envelope.para),
            None,
            ServerMessage::CegoChaves {
                envelopes: vec![envelope],
            },
        );
    }
    avisar(
        server,
        Destino::Todos,
        None,
        ServerMessage::CegoEstado {
            grupo: cego.grupo,
            epoca,
        },
    );
    for pedido in pedidos {
        let membro = match &pedido {
            ServerMessage::CegoFaltaChave { membro, .. } => Some(membro.pessoa),
            _ => None,
        };
        avisar(server, Destino::QuemTem(epoca), membro, pedido);
    }
    Vec::new()
}

async fn entregar(
    server: &Server,
    pessoa: PersonId,
    a_si_mesmo: bool,
    envelopes: &[EnvelopeDaChave],
) -> Vec<ServerMessage> {
    let entrega = {
        let mut guard = server.persistence.lock().await;
        let Some(removidos) = removidos(&guard) else {
            return vec![ServerMessage::CegoRecusado {
                motivo: RecusaCega::FalhaDoServidor,
            }];
        };
        let (validos, para_removidos): (Vec<EnvelopeDaChave>, Vec<EnvelopeDaChave>) = envelopes
            .iter()
            .cloned()
            .partition(|envelope| !removidos.contains(&envelope.para));
        crate::persistence::cego::entregar(&mut guard, pessoa, a_si_mesmo, &validos)
            .map(|entrega| (entrega, !para_removidos.is_empty()))
    };
    let (mut entrega, para_removidos) = match entrega {
        Ok(entrega) => entrega,
        Err(erro) => {
            tracing::warn!(%pessoa, %erro, "servidor cego: não deu para gravar a entrega");
            return vec![ServerMessage::CegoRecusado {
                motivo: RecusaCega::FalhaDoServidor,
            }];
        }
    };
    if para_removidos {
        entrega.recusa.get_or_insert(RecusaCega::SemPermissao);
    }
    {
        let linhas: Vec<(u32, PersonId)> =
            entrega.gravados.iter().map(|e| (e.epoca, e.para)).collect();
        let guard = server.persistence.lock().await;
        avisar_linhas(server, &guard, &linhas, None);
    }
    let mut por_pessoa: HashMap<PersonId, Vec<EnvelopeDaChave>> = HashMap::new();
    for envelope in entrega.gravados {
        por_pessoa.entry(envelope.para).or_default().push(envelope);
    }
    for (para, envelopes) in por_pessoa {
        tracing::info!(de = %pessoa, %para, quantos = envelopes.len(), "servidor cego: chaves entregues");
        for parte in em_partes(envelopes) {
            avisar(server, Destino::Pessoa(para), None, parte);
        }
    }
    entrega
        .recusa
        .map(|motivo| {
            tracing::info!(%pessoa, ?motivo, "servidor cego: parte da entrega recusada");
            vec![ServerMessage::CegoRecusado { motivo }]
        })
        .unwrap_or_default()
}

/// **Os registros de quem selou** (o 17): guarda os que conferem
/// ([`crate::persistence::cego::guardar_registro`]), responde a quem mandou
/// com as linhas como ficaram (`resposta`: é por ela que o app confere que o
/// que ele entregou aparece) e avisa os outros das que mudaram.
async fn registrar(
    server: &Server,
    cego: &Cego,
    pessoa: PersonId,
    registros: &[RegistroDaChave],
) -> Vec<ServerMessage> {
    let guard = server.persistence.lock().await;
    let mut guardados = Vec::new();
    for registro in registros {
        match crate::persistence::cego::guardar_registro(&guard, &cego.grupo, pessoa, registro) {
            Ok(Ok(())) => guardados.push((registro.epoca, registro.para)),
            Ok(Err(motivo)) => {
                tracing::info!(
                    %pessoa,
                    para = %registro.para,
                    epoca = registro.epoca,
                    ?motivo,
                    "servidor cego: registro da chave não guardado"
                );
            }
            Err(erro) => {
                tracing::warn!(%pessoa, %erro, "servidor cego: não deu para gravar o registro");
            }
        }
    }
    let pedidas: Vec<(u32, PersonId)> = registros.iter().map(|r| (r.epoca, r.para)).collect();
    let resposta = crate::persistence::cego::entradas(&guard, &pedidas).unwrap_or_default();
    avisar_linhas(server, &guard, &guardados, Some(pessoa));
    drop(guard);
    if !guardados.is_empty() {
        tracing::info!(%pessoa, quantos = guardados.len(), "servidor cego: registros da chave guardados");
    }
    vec![ServerMessage::CegoLista {
        entradas: resposta,
        de_novo: false,
        resposta: true,
    }]
}

async fn criar_convite(
    server: &Server,
    pessoa: PersonId,
    observacao: String,
    entra_direto: bool,
    envelope: &[u8],
) -> Vec<ServerMessage> {
    let recusa = |motivo| vec![ServerMessage::CegoRecusado { motivo }];
    let mut guard = server.persistence.lock().await;
    if !crate::cargos::pode(&guard, pessoa, Permission::AdministerServer) {
        return recusa(RecusaCega::SemPermissao);
    }
    if !seele_proto::cego::e_envelope_de_convite(envelope) {
        return recusa(RecusaCega::EnvelopeInvalido);
    }
    let termos = crate::admissao::TermosDoConvite {
        observacao,
        entra_direto,
        ..crate::admissao::TermosDoConvite::default()
    };
    let criado = crate::admissao::criar_convite_com(&mut guard, &termos).and_then(|token| {
        crate::persistence::cego::guardar_convite(&guard, &token, envelope)?;
        Ok(token)
    });
    match criado {
        Ok(token) => {
            tracing::info!(%pessoa, entra_direto, "servidor cego: convite com a chave criado");
            vec![ServerMessage::CegoConviteCriado { token }]
        }
        Err(erro) => {
            tracing::warn!(%pessoa, %erro, "servidor cego: não deu para criar o convite");
            recusa(RecusaCega::FalhaDoServidor)
        }
    }
}

/// **Alguém foi expulso** (`KickPerson`): grava a expulsão (ela vale até a
/// pessoa entrar de novo por um convite válido, também depois de um
/// reinício) e gira a chave sem ela ([`girar`]). Num servidor em claro, nada.
pub async fn expulsar(server: &Server, expulso: PersonId) {
    if server.cego.is_none() {
        return;
    }
    {
        let guard = server.persistence.lock().await;
        if let Err(erro) = crate::persistence::cego::expulsar(&guard, expulso) {
            tracing::warn!(%expulso, %erro, "servidor cego: não deu para gravar a expulsão");
        }
    }
    girar(server, expulso).await;
}

/// **Quem estava expulso entrou de novo por um convite válido**: volta às
/// chaves. Devolve se a pessoa estava expulsa. Num servidor em claro, `false`.
pub fn readmitir(server: &Server, persistence: &Persistence, pessoa: PersonId) -> bool {
    if server.cego.is_none() {
        return false;
    }
    match crate::persistence::cego::readmitir(persistence, pessoa) {
        Ok(estava) => {
            if estava {
                tracing::info!(%pessoa, "servidor cego: quem foi expulso voltou por convite");
            }
            estava
        }
        Err(erro) => {
            tracing::warn!(%pessoa, %erro, "servidor cego: não deu para desfazer a expulsão");
            false
        }
    }
}

/// **Alguém saiu do grupo** (banido ou expulso): marca o giro pendente e pede
/// a época seguinte a quem tem a atual, sem quem saiu. Sem ninguém com a
/// chave conectado, o pedido fica gravado e sai quando alguém com ela entrar
/// ([`na_entrada`]). Quem saiu fica de fora pelo banco: o banido pela tabela
/// `bans`, o expulso pela `cego_expulsos` ([`expulsar`]). Num servidor em
/// claro, nada.
pub async fn girar(server: &Server, removido: PersonId) {
    if server.cego.is_none() {
        return;
    }
    let guard = server.persistence.lock().await;
    let seguinte = match crate::persistence::cego::marcar_giro(&guard) {
        Ok(Some(seguinte)) => seguinte,
        Ok(None) => return,
        Err(erro) => {
            tracing::warn!(%removido, %erro, "servidor cego: não deu para marcar o giro");
            return;
        }
    };
    let membros = para_selar(&guard);
    drop(guard);
    tracing::info!(%removido, epoca = seguinte, "servidor cego: alguém saiu do grupo; giro pedido");
    avisar(
        server,
        Destino::QuemTem(seguinte.saturating_sub(1)),
        Some(removido),
        ServerMessage::CegoGire {
            epoca: seguinte,
            membros,
        },
    );
}

/// Se um corpo de mensagem pode ser guardado aqui: num servidor cego, só um
/// envelope cego (`cego::e_corpo_cego`); num em claro, qualquer um.
#[must_use]
pub fn corpo_aceito(server: &Server, corpo: &str) -> bool {
    server.cego.is_none() || seele_proto::cego::e_corpo_cego(corpo)
}

/// Se uma metade de servidor de MOD lê mensagens: a que trata os momentos do
/// texto (`MessageReceived`, `MessageEdited`). Num servidor cego ela não é
/// carregada: os MODs que leem mensagens rodam nos apps (ADR 0076).
#[must_use]
pub fn mod_le_mensagens(fonte: &str) -> bool {
    fonte.contains("MessageReceived") || fonte.contains("MessageEdited")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod testes {
    use super::*;

    #[test]
    fn o_protocolo_minimo_e_o_16() {
        assert_eq!(protocolo_minimo(), 16);
    }

    #[test]
    fn um_mod_que_trata_o_texto_le_mensagens() {
        assert!(mod_le_mensagens(
            "function aoAcontecer(m, c) { if (m === 'MessageReceived') {} }"
        ));
        assert!(!mod_le_mensagens(
            "function aoAcontecer(m, c) { if (m === 'PersonJoined') {} }"
        ));
    }

    #[test]
    fn nasce_sobe_e_recusa_a_nuvem() {
        let mut banco = Persistence::open(&crate::persistence::Location::Memory).unwrap();
        assert!(Cego::subir(&mut banco, false, false).unwrap().is_none());
        assert!(Cego::subir(&mut banco, true, true).is_err());
        let cego = Cego::subir(&mut banco, true, false).unwrap().unwrap();
        // Sem a opção, sobe cego, com o mesmo grupo.
        let de_novo = Cego::subir(&mut banco, false, false).unwrap().unwrap();
        assert_eq!(cego.grupo, de_novo.grupo);
        assert!(Cego::subir(&mut banco, false, true).is_err());
        assert_eq!(cego.remetente(&banco).unwrap(), Some(1));
        assert_eq!(cego.remetente(&banco).unwrap(), Some(2));
        // Outro processo (o reinício) começa no bloco seguinte.
        assert_eq!(
            de_novo.remetente(&banco).unwrap(),
            Some(1 + BLOCO_DE_REMETENTES)
        );
    }
}
