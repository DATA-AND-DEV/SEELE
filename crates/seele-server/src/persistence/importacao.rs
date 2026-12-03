//! A importação no banco (ADR 0077): cargos, canais, salas, pessoas e
//! mensagens trazidos de outro lugar, cada um com a `origem` que tinha lá.
//!
//! # Quem pode é conferido fora daqui
//!
//! Como `Channels`, nada aqui pergunta permissão: a regra «só o proprietário»
//! é de [`crate::importacao`], que é o único caminho do fio até estas funções.
//! O que mora aqui é a forma do que se grava e a idempotência pela origem.
//!
//! # A idempotência é do banco
//!
//! Cada tabela ganhou, na migração da importação, um índice único parcial
//! sobre a origem. A pergunta «já existe?» é feita antes de gravar, dentro da
//! mesma transação, e o índice é o que garante que duas importações ao mesmo
//! tempo não criam dois do mesmo.
//!
//! # A ordem do histórico
//!
//! O histórico pagina por id, e não por data (ver `messages.rs`). Um lote é
//! gravado na ordem das datas, e o MOD importa cada canal do mais antigo para o
//! mais novo: num canal criado pela importação, a ordem dos ids é a das datas.
//! **Importar num canal que já tem conversa** põe as mensagens antigas depois
//! das novas na paginação, cada uma com a data dela (`at_seconds`): é o limite
//! documentado, e a razão de a importação criar os canais dela.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use seele_proto::cargos::{
    Mudanca, PedidoDeCargo, Permissao, QuadroDeCargos, RecusaDeCargo, MAX_NOME_DO_CARGO,
    NOME_DO_TODOS,
};
use seele_proto::control::{ChannelInfo, VoiceRoomInfo, MAX_NICKNAME_LEN, MAX_VOICE_ROOM_LIMIT};
use seele_proto::ids::{ChannelId, MessageId, PersonId, RoleId, VoiceRoomId};
use seele_proto::importacao::{
    MensagemHistorica, RecusaDeImportacao, TipoDeCanalImportado, DATA_MINIMA,
};

use super::cargos as banco_de_cargos;
use super::{now_seconds, Persistence};

/// Quanto no futuro uma mensagem histórica pode estar: um dia, para o relógio
/// de quem importa e o de quem hospeda não precisarem concordar.
pub const FOLGA_DO_FUTURO: i64 = 86_400;

/// O resultado de uma função daqui: o erro de fora é o banco (vira
/// [`RecusaDeImportacao::Falhou`] em quem chama), o de dentro é a recusa
/// nomeada.
pub type Importado<T> = Result<std::result::Result<T, RecusaDeImportacao>>;

/// Um cargo importado.
#[derive(Debug, Clone, PartialEq)]
pub struct CargoImportado {
    /// Qual.
    pub cargo: RoleId,
    /// Criado agora.
    pub novo: bool,
    /// O quadro depois da criação, para avisar a todos. `None` quando nada
    /// mudou.
    pub quadro: Option<QuadroDeCargos>,
}

/// Um canal ou uma sala importados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanalImportado {
    /// Um canal de texto, e se nasceu agora.
    Canal(ChannelInfo, bool),
    /// Uma sala de voz, e se nasceu agora.
    Sala(VoiceRoomInfo, bool),
}

/// Uma pessoa importada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PessoaImportada {
    /// Qual.
    pub pessoa: PersonId,
    /// Criada agora.
    pub novo: bool,
    /// A figura que passou a valer, quando mudou (para avisar quem está
    /// dentro).
    pub figura_nova: Option<Vec<u8>>,
}

/// Um lote de histórico gravado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoteGravado {
    /// Quantas entraram agora.
    pub gravadas: u16,
    /// Quantas já estavam.
    pub ja_estavam: u16,
}

/// O cargo que já tem esta origem.
///
/// # Errors
///
/// O banco.
pub fn cargo_da_origem(conexao: &Connection, origem: &str) -> Result<Option<RoleId>> {
    Ok(conexao
        .query_row(
            "SELECT id FROM roles WHERE origem = ?1",
            [origem],
            |linha| linha.get::<_, i64>(0),
        )
        .optional()?
        .map(|id| RoleId(id as u32)))
}

/// A mensagem que já tem esta origem neste canal.
///
/// # Errors
///
/// O banco.
pub fn mensagem_da_origem(
    conexao: &Connection,
    canal: ChannelId,
    origem: &str,
) -> Result<Option<MessageId>> {
    Ok(conexao
        .query_row(
            "SELECT id FROM messages WHERE channel_id = ?1 AND origem = ?2",
            params![i64::from(canal.get()), origem],
            |linha| linha.get::<_, i64>(0),
        )
        .optional()?
        .map(|id| MessageId(id as u64)))
}

/// Se esta pessoa é uma pessoa importada.
///
/// # Errors
///
/// O banco.
pub fn e_importada(conexao: &Connection, pessoa: PersonId) -> Result<bool> {
    Ok(conexao
        .query_row(
            "SELECT importada_de IS NOT NULL FROM people WHERE id = ?1",
            [pessoa.get() as i64],
            |linha| linha.get::<_, bool>(0),
        )
        .optional()?
        .unwrap_or(false))
}

/// Cria um cargo importado, ou devolve o que já tem esta origem.
///
/// **Pela regra dos cargos**, e não ao lado dela: a criação é um
/// `PedidoDeCargo::Criar` decidido em nome do proprietário (que pode tudo),
/// e a posição, um `Mover` aparado ao topo. O nome que já existe aqui ganha
/// um número (` 2`, ` 3`…), em vez de recusar: um «Moderador» feito à mão e
/// o «Moderador» de lá são dois cargos.
///
/// # Errors
///
/// O banco.
pub fn importar_cargo(
    persistence: &mut Persistence,
    dono: PersonId,
    origem: &str,
    nome: &str,
    concede: &[Permissao],
    restringe: &[Permissao],
    posicao: u32,
) -> Importado<CargoImportado> {
    let transacao = persistence
        .connection_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(cargo) = cargo_da_origem(&transacao, origem)? {
        return Ok(Ok(CargoImportado {
            cargo,
            novo: false,
            quadro: None,
        }));
    }
    let antes = banco_de_cargos::ler_estado(&transacao)?;
    let Some(nome) = nome_de_cargo_livre(&antes, nome) else {
        return Ok(Err(RecusaDeImportacao::NomeInvalido));
    };
    let criar = PedidoDeCargo::Criar {
        nome,
        concede: concede.to_vec(),
        restringe: restringe.to_vec(),
    };
    let criou = match antes.decidir(dono, antes.revisao, &criar) {
        Ok(mudanca) => mudanca,
        Err(recusa) => return Ok(Err(recusa_do_cargo(recusa))),
    };
    let Mudanca::Criou {
        cargo: ref novo, ..
    } = criou
    else {
        anyhow::bail!("criar um cargo não deu Mudanca::Criou");
    };
    let id = novo.id;
    banco_de_cargos::gravar(&transacao, &criou)?;
    transacao.execute(
        "UPDATE roles SET origem = ?1 WHERE id = ?2",
        params![origem, i64::from(id.get())],
    )?;

    // A posição pedida, aparada entre 1 e o topo. Nasce na 1 (`Criar`), e só
    // um `Mover` a tira de lá.
    let meio = banco_de_cargos::ler_estado(&transacao)?;
    let total = meio
        .cargos
        .values()
        .filter(|cargo| !cargo.e_todos())
        .count();
    let alvo = posicao.clamp(1, u32::try_from(total).unwrap_or(u32::MAX).max(1));
    if alvo != 1 {
        let mover = PedidoDeCargo::Mover {
            cargo: id,
            posicao: alvo,
        };
        match meio.decidir(dono, meio.revisao, &mover) {
            Ok(mudanca) => banco_de_cargos::gravar(&transacao, &mudanca)?,
            Err(recusa) => return Ok(Err(recusa_do_cargo(recusa))),
        }
    }
    let depois = banco_de_cargos::ler_estado(&transacao)?;
    transacao.commit()?;
    Ok(Ok(CargoImportado {
        cargo: id,
        novo: true,
        quadro: Some(depois.quadro()),
    }))
}

/// O nome que um cargo importado vai ter: o pedido, ou o pedido com um número
/// se ele já existe aqui. `None` se o nome não serve (vazio, controle, o do
/// `@everyone`) ou se cem números não bastaram.
fn nome_de_cargo_livre(estado: &seele_proto::cargos::Estado, nome: &str) -> Option<String> {
    let nome = nome.trim();
    if nome.is_empty()
        || nome.chars().any(char::is_control)
        || nome.eq_ignore_ascii_case(NOME_DO_TODOS)
    {
        return None;
    }
    let tomado = |candidato: &str| estado.cargos.values().any(|cargo| cargo.nome == candidato);
    (1..=100_u32).find_map(|vez| {
        let candidato = com_numero(nome, vez, "", MAX_NOME_DO_CARGO);
        (!tomado(&candidato)).then_some(candidato)
    })
}

/// `nome` + `sufixo` + (` <vez>` a partir da segunda), cortando o `nome` numa
/// fronteira de caractere para o todo caber em `teto` bytes.
fn com_numero(nome: &str, vez: u32, sufixo: &str, teto: usize) -> String {
    let numero = if vez > 1 {
        format!(" {vez}")
    } else {
        String::new()
    };
    let cabe = teto.saturating_sub(sufixo.len() + numero.len());
    let mut corte = nome.len().min(cabe);
    while !nome.is_char_boundary(corte) {
        corte -= 1;
    }
    let base = nome.get(..corte).unwrap_or_default().trim_end();
    format!("{base}{sufixo}{numero}")
}

/// A recusa de cargo no vocabulário da importação. O nome é o único motivo
/// que o app consegue consertar; o resto (o limite de cargos, uma permissão
/// de MOD que ninguém declarou) é registrado e volta como falha.
fn recusa_do_cargo(recusa: RecusaDeCargo) -> RecusaDeImportacao {
    match recusa {
        RecusaDeCargo::NomeInvalido | RecusaDeCargo::NomeTomado => RecusaDeImportacao::NomeInvalido,
        outra => {
            tracing::info!(motivo = %outra, "importação: a regra dos cargos recusou o cargo");
            RecusaDeImportacao::Falhou
        }
    }
}

/// Cria um canal de texto ou uma sala de voz importados, ou devolve o que já
/// tem esta origem (de qualquer dos dois tipos: a origem é uma só).
///
/// # Errors
///
/// O banco.
pub fn importar_canal(
    persistence: &mut Persistence,
    origem: &str,
    nome: &str,
    tipo: TipoDeCanalImportado,
    leitura_exige: Option<RoleId>,
    escrita_exige: Option<RoleId>,
) -> Importado<CanalImportado> {
    let nome = nome.trim();
    if nome.is_empty() || nome.chars().any(char::is_control) {
        return Ok(Err(RecusaDeImportacao::NomeInvalido));
    }
    let transacao = persistence
        .connection_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existente) = canal_da_origem(&transacao, origem)? {
        return Ok(Ok(existente));
    }
    let feito = match tipo {
        TipoDeCanalImportado::Texto => {
            for cargo in [leitura_exige, escrita_exige].into_iter().flatten() {
                let existe: bool = transacao.query_row(
                    "SELECT EXISTS(SELECT 1 FROM roles WHERE id = ?1)",
                    [i64::from(cargo.get())],
                    |linha| linha.get(0),
                )?;
                if !existe {
                    return Ok(Err(RecusaDeImportacao::CargoNaoExiste));
                }
            }
            // O mesmo id de `Channels::create_channel` (depois do maior já
            // usado, migração 17), numa linha só com a origem e os cargos
            // exigidos: não existe o instante do canal sem origem.
            transacao
                .execute(
                    "INSERT INTO channels (id, name, position, minimum_read_role, minimum_write_role, origem)
                     VALUES ((SELECT maior + 1 FROM maiores_ids WHERE tabela = 'channels'),
                             ?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM channels), ?2, ?3, ?4)",
                    params![
                        nome,
                        leitura_exige.map(|cargo| i64::from(cargo.get())),
                        escrita_exige.map(|cargo| i64::from(cargo.get())),
                        origem
                    ],
                )
                .context("não consegui criar o canal importado")?;
            CanalImportado::Canal(
                ChannelInfo {
                    id: ChannelId(transacao.last_insert_rowid() as u32),
                    name: nome.to_owned(),
                },
                true,
            )
        }
        TipoDeCanalImportado::Voz { limite } => {
            // Zero é «sem limite» lá; aqui toda sala tem um, e o teto do
            // servidor é o que mais se parece com nenhum.
            let limite = if limite == 0 {
                MAX_VOICE_ROOM_LIMIT
            } else {
                limite.min(MAX_VOICE_ROOM_LIMIT)
            };
            transacao
                .execute(
                    "INSERT INTO voice_rooms (id, name, member_limit, position, origem)
                     VALUES ((SELECT maior + 1 FROM maiores_ids WHERE tabela = 'voice_rooms'),
                             ?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM voice_rooms), ?3)",
                    params![nome, i64::from(limite), origem],
                )
                .context("não consegui criar a sala importada")?;
            CanalImportado::Sala(
                VoiceRoomInfo {
                    id: VoiceRoomId(transacao.last_insert_rowid() as u32),
                    name: nome.to_owned(),
                    limit: limite,
                    password_required: false,
                    channel: None,
                },
                true,
            )
        }
    };
    transacao.commit()?;
    Ok(Ok(feito))
}

/// O canal ou a sala que já tem esta origem.
fn canal_da_origem(conexao: &Connection, origem: &str) -> Result<Option<CanalImportado>> {
    let canal = conexao
        .query_row(
            "SELECT id, name FROM channels WHERE origem = ?1",
            [origem],
            |linha| {
                Ok(ChannelInfo {
                    id: ChannelId(linha.get::<_, i64>(0)? as u32),
                    name: linha.get(1)?,
                })
            },
        )
        .optional()?;
    if let Some(canal) = canal {
        return Ok(Some(CanalImportado::Canal(canal, false)));
    }
    let sala = conexao
        .query_row(
            "SELECT id, name, member_limit, password_hash IS NOT NULL, channel_id
             FROM voice_rooms WHERE origem = ?1",
            [origem],
            |linha| {
                Ok(VoiceRoomInfo {
                    id: VoiceRoomId(linha.get::<_, i64>(0)? as u32),
                    name: linha.get(1)?,
                    limit: linha.get::<_, i64>(2)? as u16,
                    password_required: linha.get(3)?,
                    channel: linha
                        .get::<_, Option<i64>>(4)?
                        .map(|id| ChannelId(id as u32)),
                })
            },
        )
        .optional()?;
    Ok(sala.map(|sala| CanalImportado::Sala(sala, false)))
}

/// O sufixo do apelido de uma pessoa importada, tirado do prefixo da origem:
/// `discord:123` dá ` · Discord`.
fn sufixo_da_origem(origem: &str) -> String {
    let lugar = origem
        .split_once(':')
        .map_or("importada", |(lugar, _)| lugar);
    let mut letras = lugar.chars();
    let lugar = match letras.next() {
        Some(primeira) => primeira.to_uppercase().chain(letras).collect::<String>(),
        None => "importada".to_owned(),
    };
    format!(" · {lugar}")
}

/// Cria uma pessoa importada, ou atualiza o nome e a figura da que já tem esta
/// origem.
///
/// **Sem chave de verdade.** A `public_key` são 32 bytes aleatórios: a privada
/// não existe em lugar nenhum, e o aperto de mão recusa a linha de uma pessoa
/// importada mesmo assim (`Permissions::registrar_ou_achar`). O apelido é
/// `<nome> · Discord`, único (com ` 2`, ` 3`… se colidir), e sem a tag de
/// quem tem conta: ninguém daqui consegue ter exatamente esse apelido, porque
/// o de toda conta leva `#TAG`.
///
/// `icone` `None` mantém a figura que havia: o app manda sem figura quando não
/// conseguiu baixá-la, e isso não é a pessoa ter tirado a figura lá.
///
/// # Errors
///
/// O banco.
pub fn importar_pessoa(
    persistence: &mut Persistence,
    origem: &str,
    nome: &str,
    icone: Option<&[u8]>,
) -> Result<PessoaImportada> {
    let nome = nome.trim();
    let sufixo = sufixo_da_origem(origem);
    let transacao = persistence
        .connection_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existente: Option<(i64, String, Option<Vec<u8>>)> = transacao
        .query_row(
            "SELECT id, nickname_base, icon FROM people WHERE importada_de = ?1",
            [origem],
            |linha| Ok((linha.get(0)?, linha.get(1)?, linha.get(2)?)),
        )
        .optional()?;
    let resultado = if let Some((id, base, figura)) = existente {
        // O nome muda só se o de lá mudou: a primeira forma (sem número) do
        // apelido de agora já é a que o nome pediria.
        if com_numero(nome, 1, &sufixo, MAX_NICKNAME_LEN) != base {
            let apelido = apelido_livre(&transacao, nome, &sufixo, Some(id))?;
            transacao.execute(
                "UPDATE people SET nickname = ?1, nickname_base = ?1 WHERE id = ?2",
                params![apelido, id],
            )?;
        }
        let figura_nova = match icone {
            Some(nova) if figura.as_deref() != Some(nova) => {
                transacao.execute(
                    "UPDATE people SET icon = ?1 WHERE id = ?2",
                    params![nova, id],
                )?;
                Some(nova.to_vec())
            }
            _ => None,
        };
        PessoaImportada {
            pessoa: PersonId(id as u64),
            novo: false,
            figura_nova,
        }
    } else {
        let apelido = apelido_livre(&transacao, nome, &sufixo, None)?;
        let chave: [u8; 32] = rand::random();
        transacao.execute(
            "INSERT INTO people
               (nickname, nickname_base, nickname_tag, public_key, created_at, icon, importada_de)
             VALUES (?1, ?1, '', ?2, ?3, ?4, ?5)",
            params![apelido, chave.as_slice(), now_seconds(), icone, origem],
        )?;
        PessoaImportada {
            pessoa: PersonId(transacao.last_insert_rowid() as u64),
            novo: true,
            figura_nova: icone.map(<[u8]>::to_vec),
        }
    };
    transacao.commit()?;
    Ok(resultado)
}

/// Um apelido único para uma pessoa importada (fora `propria`, a linha dela).
fn apelido_livre(
    conexao: &Connection,
    nome: &str,
    sufixo: &str,
    propria: Option<i64>,
) -> Result<String> {
    for vez in 1..=1000_u32 {
        let candidato = com_numero(nome, vez, sufixo, MAX_NICKNAME_LEN);
        let tomado: bool = conexao.query_row(
            "SELECT EXISTS(SELECT 1 FROM people WHERE nickname = ?1 AND id <> ?2)",
            params![candidato, propria.unwrap_or(-1)],
            |linha| linha.get(0),
        )?;
        if !tomado {
            return Ok(candidato);
        }
    }
    anyhow::bail!("mil pessoas importadas com o mesmo nome: nenhuma foi criada")
}

/// Confere um lote antes de gravar (ou, no anexo, antes do primeiro byte): o
/// canal de texto existe, todo autor é uma pessoa importada, toda data está
/// entre [`DATA_MINIMA`] e `agora` mais [`FOLGA_DO_FUTURO`].
///
/// O lote inteiro é recusado pela primeira mensagem que não serve: um lote
/// pela metade deixaria o app sem saber o que reenviar.
///
/// # Errors
///
/// O banco.
pub fn conferir_lote(
    conexao: &Connection,
    canal: ChannelId,
    lote: &[MensagemHistorica],
    agora: i64,
) -> Importado<()> {
    let existe: bool = conexao.query_row(
        "SELECT EXISTS(SELECT 1 FROM channels WHERE id = ?1)",
        [i64::from(canal.get())],
        |linha| linha.get(0),
    )?;
    if !existe {
        return Ok(Err(RecusaDeImportacao::CanalNaoExiste));
    }
    for mensagem in lote {
        if !e_importada(conexao, mensagem.autor)? {
            return Ok(Err(RecusaDeImportacao::AutorNaoImportado));
        }
        if mensagem.em_segundos < DATA_MINIMA
            || mensagem.em_segundos > agora.saturating_add(FOLGA_DO_FUTURO)
        {
            return Ok(Err(RecusaDeImportacao::DataInvalida));
        }
    }
    Ok(Ok(()))
}

/// Grava um lote de mensagens do passado num canal de texto.
///
/// Na ordem das datas, com a `created_at` de lá, o autor importado e a
/// `replies_to` ligada pela `cita` (a origem de uma mensagem já importada
/// neste canal; uma que o servidor não conhece fica sem ligação). Uma origem
/// que já está neste canal conta em `ja_estavam` e não é tocada.
///
/// **Nada aqui avisa ninguém**: quem chama não difunde o que foi gravado.
///
/// # Errors
///
/// O banco.
pub fn importar_historico(
    persistence: &mut Persistence,
    canal: ChannelId,
    lote: &[MensagemHistorica],
    agora: i64,
) -> Importado<LoteGravado> {
    let transacao = persistence
        .connection_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Err(recusa) = conferir_lote(&transacao, canal, lote, agora)? {
        return Ok(Err(recusa));
    }
    let mut em_ordem: Vec<&MensagemHistorica> = lote.iter().collect();
    em_ordem.sort_by_key(|mensagem| mensagem.em_segundos);
    let mut gravado = LoteGravado {
        gravadas: 0,
        ja_estavam: 0,
    };
    for mensagem in em_ordem {
        if gravar_uma(&transacao, canal, mensagem)?.is_some() {
            gravado.gravadas = gravado.gravadas.saturating_add(1);
        } else {
            gravado.ja_estavam = gravado.ja_estavam.saturating_add(1);
        }
    }
    transacao.commit()?;
    Ok(Ok(gravado))
}

/// Grava uma mensagem histórica já conferida. `None` se a origem já estava
/// neste canal.
///
/// # Errors
///
/// O banco.
pub fn gravar_uma(
    conexao: &Connection,
    canal: ChannelId,
    mensagem: &MensagemHistorica,
) -> Result<Option<MessageId>> {
    if mensagem_da_origem(conexao, canal, &mensagem.origem)?.is_some() {
        return Ok(None);
    }
    let responde = match &mensagem.cita {
        Some(cita) => mensagem_da_origem(conexao, canal, cita)?,
        None => None,
    };
    conexao.execute(
        "INSERT INTO messages (channel_id, author_id, body, created_at, replies_to, origem)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            i64::from(canal.get()),
            mensagem.autor.get() as i64,
            mensagem.corpo,
            mensagem.em_segundos,
            responde.map(|id| id.get() as i64),
            mensagem.origem
        ],
    )?;
    Ok(Some(MessageId(conexao.last_insert_rowid() as u64)))
}

/// Apaga de verdade a linha de uma mensagem histórica cujo anexo não chegou a
/// ser guardado. Ninguém a viu (o histórico não é notícia), e uma mensagem
/// sem o arquivo dela impediria a próxima tentativa de trazê-lo.
///
/// # Errors
///
/// O banco.
pub fn desfazer_mensagem(conexao: &Connection, id: MessageId) -> Result<()> {
    conexao.execute("DELETE FROM messages WHERE id = ?1", [id.get() as i64])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_numero_cabe_no_teto_e_nao_corta_um_caractere_ao_meio() {
        assert_eq!(com_numero("Ana", 1, " · Discord", 32), "Ana · Discord");
        assert_eq!(com_numero("Ana", 3, " · Discord", 32), "Ana · Discord 3");
        let longo = "ç".repeat(20);
        for vez in [1, 2, 99, 1000] {
            let feito = com_numero(&longo, vez, " · Discord", MAX_NICKNAME_LEN);
            assert!(feito.len() <= MAX_NICKNAME_LEN, "{feito}");
            assert!(feito.ends_with(" · Discord") || feito.contains(" · Discord "));
        }
    }

    #[test]
    fn o_sufixo_vem_do_lugar_da_origem() {
        assert_eq!(sufixo_da_origem("discord:1"), " · Discord");
        assert_eq!(sufixo_da_origem("semdoispontos"), " · Importada");
    }
}
