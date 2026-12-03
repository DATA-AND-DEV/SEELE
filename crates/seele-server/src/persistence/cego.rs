//! **O servidor cego no banco** (ADR 0076).
//!
//! O que o servidor guarda sem poder abrir: o envelope selado de cada chave
//! por (época, pessoa), o material de chave que cada pessoa publicou no
//! `Hello` e o envelope de cada convite com a chave. E o que ele decide: se é
//! cego (gravado quando nasce, e nunca mais muda), o id do grupo, a época
//! atual, o giro pendente e o contador dos remetentes de mídia.
//!
//! As tabelas são da migração 24 (e a dos expulsos, da 26); as chaves de
//! estado moram na `config` da migração 1, como o proprietário
//! (`persistence::cargos`).

use std::collections::{BTreeSet, HashSet};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension as _};
use seele_proto::cego::{ChaveDeMembro, EnvelopeDaChave, Grupo, RecusaCega, BYTES_DO_GRUPO};
use seele_proto::ids::PersonId;
use seele_proto::quem_tem_a_chave::{EntradaDaLista, RegistroDaChave};

use super::Persistence;

const CHAVE_CEGO: &str = "cego";
const CHAVE_GRUPO: &str = "cego_grupo";
const CHAVE_EPOCA: &str = "cego_epoca";
const CHAVE_GIRO: &str = "cego_giro_pendente";
const CHAVE_REMETENTE: &str = "cego_proximo_remetente";

/// O estado de um servidor cego, como o banco o guarda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estado {
    /// O id do grupo, sorteado quando nasceu.
    pub grupo: Grupo,
    /// A época atual; 0 enquanto o dono não criou a primeira.
    pub epoca: u32,
    /// A época que um giro pede (a atual + 1), ou 0 sem giro pendente.
    pub giro_pendente: u32,
}

/// Por que um banco não pode nascer cego.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NaoNasceCego {
    /// Já há mensagens guardadas em claro: não há conversão (ADR 0076).
    #[error(
        "este banco já tem {0} mensagem(ns) guardada(s) em claro, e um servidor só é cego \
         se nasce cego: não há conversão. Suba sem --cego, ou aponte SEELE_DB para um banco novo"
    )]
    TemMensagensEmClaro(u64),
}

fn ler(conexao: &Connection, chave: &str) -> Result<Option<String>> {
    Ok(conexao
        .query_row(
            "SELECT value FROM config WHERE key = ?1",
            [chave],
            |linha| linha.get::<_, String>(0),
        )
        .optional()?)
}

fn gravar(conexao: &Connection, chave: &str, valor: &str) -> Result<()> {
    conexao.execute(
        "INSERT INTO config (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![chave, valor],
    )?;
    Ok(())
}

fn numero(conexao: &Connection, chave: &str) -> Result<u32> {
    Ok(ler(conexao, chave)?
        .and_then(|valor| valor.parse().ok())
        .unwrap_or(0))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Option<[u8; BYTES_DO_GRUPO]> {
    let bytes: Vec<u8> = (0..texto.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(texto.get(i..i + 2)?, 16).ok())
        .collect::<Option<_>>()?;
    bytes.try_into().ok()
}

/// O estado cego deste banco, ou `None` num servidor em claro.
///
/// # Errors
///
/// O banco, ou um `cego_grupo` que não é um grupo (o banco foi mexido à mão:
/// um servidor que se diz cego e não sabe o grupo não sobe).
pub fn estado(persistence: &Persistence) -> Result<Option<Estado>> {
    estado_em(persistence.connection())
}

fn estado_em(conexao: &Connection) -> Result<Option<Estado>> {
    if ler(conexao, CHAVE_CEGO)?.as_deref() != Some("1") {
        return Ok(None);
    }
    let grupo = ler(conexao, CHAVE_GRUPO)?
        .as_deref()
        .and_then(de_hex)
        .ok_or_else(|| anyhow::anyhow!("o banco se diz cego e não tem um id de grupo legível"))?;
    Ok(Some(Estado {
        grupo: Grupo(grupo),
        epoca: numero(conexao, CHAVE_EPOCA)?,
        giro_pendente: numero(conexao, CHAVE_GIRO)?,
    }))
}

/// **Faz este banco nascer cego**: grava que é cego e o id do grupo sorteado.
/// Idempotente num banco que já é cego (devolve o estado dele).
///
/// # Errors
///
/// [`NaoNasceCego`] num banco que já tem mensagens (em claro, porque ele não
/// era cego), ou o banco.
pub fn nascer(persistence: &mut Persistence, grupo: Grupo) -> Result<Estado> {
    let transacao = persistence.connection_mut().transaction()?;
    if let Some(estado) = estado_em(&transacao)? {
        return Ok(estado);
    }
    let mensagens: i64 = transacao.query_row("SELECT COUNT(*) FROM messages", [], |l| l.get(0))?;
    if mensagens > 0 {
        return Err(NaoNasceCego::TemMensagensEmClaro(mensagens.unsigned_abs()).into());
    }
    gravar(&transacao, CHAVE_GRUPO, &hex(&grupo.0))?;
    gravar(&transacao, CHAVE_EPOCA, "0")?;
    gravar(&transacao, CHAVE_GIRO, "0")?;
    gravar(&transacao, CHAVE_REMETENTE, "1")?;
    gravar(&transacao, CHAVE_CEGO, "1")?;
    transacao.commit()?;
    Ok(Estado {
        grupo,
        epoca: 0,
        giro_pendente: 0,
    })
}

/// Guarda o material de chave de uma pessoa (já conferido contra a identidade
/// dela), ou o apaga com `None`: quem chegou sem material, ou com um torto,
/// não recebe chave até publicar um que confira.
///
/// # Errors
///
/// O banco.
pub fn guardar_material(
    persistence: &Persistence,
    pessoa: PersonId,
    material: Option<&[u8]>,
) -> Result<()> {
    let conexao = persistence.connection();
    match material {
        Some(material) => conexao.execute(
            "INSERT INTO cego_materiais (pessoa, material) VALUES (?1, ?2)
             ON CONFLICT(pessoa) DO UPDATE SET material = excluded.material",
            params![pessoa.get() as i64, material],
        )?,
        None => conexao.execute(
            "DELETE FROM cego_materiais WHERE pessoa = ?1",
            [pessoa.get() as i64],
        )?,
    };
    Ok(())
}

const NAO_BANIDO: &str = "p.id NOT IN (
    SELECT person_id FROM bans WHERE expires_at IS NULL OR expires_at > ?1
)";

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// **Grava a expulsão** de uma pessoa: ela fica de fora das chaves novas até
/// entrar de novo por um convite válido ([`readmitir`]). Vale depois de um
/// reinício, que é para isso que está no banco (migração 26).
///
/// # Errors
///
/// O banco.
pub fn expulsar(persistence: &Persistence, pessoa: PersonId) -> Result<()> {
    persistence.connection().execute(
        "INSERT OR IGNORE INTO cego_expulsos (pessoa) VALUES (?1)",
        [pessoa.get() as i64],
    )?;
    Ok(())
}

/// **Desfaz a expulsão** de quem entrou de novo por um convite válido.
/// Devolve se a pessoa estava expulsa.
///
/// # Errors
///
/// O banco.
pub fn readmitir(persistence: &Persistence, pessoa: PersonId) -> Result<bool> {
    let apagou = persistence.connection().execute(
        "DELETE FROM cego_expulsos WHERE pessoa = ?1",
        [pessoa.get() as i64],
    )?;
    Ok(apagou > 0)
}

/// Quem está expulso agora.
///
/// # Errors
///
/// O banco.
pub fn expulsos(persistence: &Persistence) -> Result<HashSet<PersonId>> {
    let conexao = persistence.connection();
    let mut consulta = conexao.prepare("SELECT pessoa FROM cego_expulsos")?;
    let expulsos = consulta
        .query_map([], |linha| {
            Ok(PersonId(linha.get::<_, i64>(0)?.unsigned_abs()))
        })?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(expulsos)
}

/// Todo membro (conta não banida) que publicou material, em ordem de id.
///
/// # Errors
///
/// O banco.
pub fn membros_com_material(persistence: &Persistence) -> Result<Vec<ChaveDeMembro>> {
    let conexao = persistence.connection();
    let mut consulta = conexao.prepare(&format!(
        "SELECT p.id, p.public_key, m.material FROM people p
         JOIN cego_materiais m ON m.pessoa = p.id
         WHERE {NAO_BANIDO}
         ORDER BY p.id"
    ))?;
    let membros = consulta
        .query_map([agora()], |linha| {
            Ok(ChaveDeMembro {
                pessoa: PersonId(linha.get::<_, i64>(0)?.unsigned_abs()),
                identidade: linha.get(1)?,
                material: linha.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(membros)
}

/// Um membro com material, se esta pessoa é um.
///
/// # Errors
///
/// O banco.
pub fn membro(persistence: &Persistence, pessoa: PersonId) -> Result<Option<ChaveDeMembro>> {
    Ok(membros_com_material(persistence)?
        .into_iter()
        .find(|membro| membro.pessoa == pessoa))
}

/// Se a pessoa é membro agora: tem conta e não está banida.
fn e_membro(conexao: &Connection, pessoa: PersonId) -> Result<bool> {
    let achou: Option<i64> = conexao
        .query_row(
            &format!("SELECT 1 FROM people p WHERE p.id = ?2 AND {NAO_BANIDO}"),
            params![agora(), pessoa.get() as i64],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(achou.is_some())
}

/// A chave pública Ed25519 de uma pessoa.
///
/// # Errors
///
/// O banco.
pub fn identidade(persistence: &Persistence, pessoa: PersonId) -> Result<Option<Vec<u8>>> {
    Ok(persistence
        .connection()
        .query_row(
            "SELECT public_key FROM people WHERE id = ?1",
            [pessoa.get() as i64],
            |linha| linha.get(0),
        )
        .optional()?)
}

/// Os envelopes guardados para uma pessoa, da época mais antiga à mais nova.
///
/// # Errors
///
/// O banco.
pub fn envelopes_de(persistence: &Persistence, pessoa: PersonId) -> Result<Vec<EnvelopeDaChave>> {
    let conexao = persistence.connection();
    let mut consulta = conexao
        .prepare("SELECT epoca, selado FROM cego_envelopes WHERE pessoa = ?1 ORDER BY epoca")?;
    let envelopes = consulta
        .query_map([pessoa.get() as i64], |linha| {
            Ok(EnvelopeDaChave {
                para: pessoa,
                epoca: u32::try_from(linha.get::<_, i64>(0)?).unwrap_or(u32::MAX),
                selado: linha.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(envelopes)
}

fn epocas_de_em(conexao: &Connection, pessoa: PersonId) -> Result<HashSet<u32>> {
    let mut consulta = conexao.prepare("SELECT epoca FROM cego_envelopes WHERE pessoa = ?1")?;
    let epocas = consulta
        .query_map([pessoa.get() as i64], |linha| linha.get::<_, i64>(0))?
        .map(|epoca| epoca.map(|e| u32::try_from(e).unwrap_or(u32::MAX)))
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(epocas)
}

/// Se a pessoa tem o envelope desta época.
///
/// # Errors
///
/// O banco.
pub fn tem_epoca(persistence: &Persistence, pessoa: PersonId, epoca: u32) -> Result<bool> {
    Ok(epoca > 0 && epocas_de_em(persistence.connection(), pessoa)?.contains(&epoca))
}

/// As épocas que existem (têm ao menos um envelope), em ordem.
fn epocas_existentes(conexao: &Connection) -> Result<BTreeSet<u32>> {
    let mut consulta = conexao.prepare("SELECT DISTINCT epoca FROM cego_envelopes")?;
    let epocas = consulta
        .query_map([], |linha| linha.get::<_, i64>(0))?
        .map(|epoca| epoca.map(|e| u32::try_from(e).unwrap_or(u32::MAX)))
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    Ok(epocas)
}

/// As épocas existentes que esta pessoa não tem, das mais novas às mais
/// antigas, até `teto` (as mais novas importam mais: é nelas que se escreve).
///
/// # Errors
///
/// O banco.
pub fn epocas_que_faltam(
    persistence: &Persistence,
    pessoa: PersonId,
    teto: usize,
) -> Result<Vec<u32>> {
    let conexao = persistence.connection();
    let tem = epocas_de_em(conexao, pessoa)?;
    let mut faltam: Vec<u32> = epocas_existentes(conexao)?
        .into_iter()
        .rev()
        .filter(|epoca| !tem.contains(epoca))
        .take(teto)
        .collect();
    faltam.sort_unstable();
    Ok(faltam)
}

/// Uma época nova, como foi gravada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpocaCriada {
    /// A época.
    pub epoca: u32,
    /// Os envelopes gravados (os para não membros ficaram de fora).
    pub envelopes: Vec<EnvelopeDaChave>,
}

/// **Cria a época `epoca`** com os envelopes de quem girou, numa transação: a
/// primeira que chega com a época seguinte vale, e as outras encontram a época
/// já subida (`EpocaFora`). `pode` diz se quem pede foi chamado a girar
/// (conferido aqui dentro, contra o estado da mesma transação).
///
/// Envelopes fora da forma (tamanho, outra época, repetidos) recusam o pedido
/// inteiro (`EnvelopeInvalido`). Envelopes para quem não é membro (banido
/// entre o `CegoGire` e a resposta, ou uma conta que não existe) são deixados
/// de fora; sem nenhum válido, `EnvelopeInvalido`.
///
/// # Errors
///
/// O banco. As recusas são `Ok(Err(_))`.
pub fn criar_epoca(
    persistence: &mut Persistence,
    quem: PersonId,
    e_dono: bool,
    epoca: u32,
    envelopes: &[EnvelopeDaChave],
) -> Result<std::result::Result<EpocaCriada, RecusaCega>> {
    let transacao = persistence
        .connection_mut()
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let Some(estado) = estado_em(&transacao)? else {
        return Ok(Err(RecusaCega::NaoECego));
    };
    if Some(epoca) != estado.epoca.checked_add(1) {
        return Ok(Err(RecusaCega::EpocaFora));
    }
    // Quem pode criar a época seguinte: o dono, para a primeira; num giro
    // pendente, quem tem a época atual (é a quem o `CegoGire` vai).
    let pode = if estado.epoca == 0 {
        e_dono
    } else {
        estado.giro_pendente == epoca && epocas_de_em(&transacao, quem)?.contains(&estado.epoca)
    };
    if !pode {
        return Ok(Err(RecusaCega::SemPermissao));
    }
    let mut vistos = HashSet::new();
    let forma_ok = envelopes.iter().all(|envelope| {
        envelope.epoca == epoca
            && envelope.selado.len() == seele_proto::cego::BYTES_DO_SELADO
            && vistos.insert(envelope.para)
    });
    if !forma_ok {
        return Ok(Err(RecusaCega::EnvelopeInvalido));
    }
    let mut gravados = Vec::new();
    for envelope in envelopes {
        if !e_membro(&transacao, envelope.para)? {
            tracing::info!(para = %envelope.para, epoca, "cego: envelope para quem não é membro, deixado de fora");
            continue;
        }
        transacao.execute(
            "INSERT OR IGNORE INTO cego_envelopes (epoca, pessoa, selado) VALUES (?1, ?2, ?3)",
            params![
                i64::from(epoca),
                envelope.para.get() as i64,
                envelope.selado
            ],
        )?;
        gravados.push(envelope.clone());
    }
    if gravados.is_empty() {
        return Ok(Err(RecusaCega::EnvelopeInvalido));
    }
    gravar(&transacao, CHAVE_EPOCA, &epoca.to_string())?;
    gravar(&transacao, CHAVE_GIRO, "0")?;
    transacao.commit()?;
    Ok(Ok(EpocaCriada {
        epoca,
        envelopes: gravados,
    }))
}

/// O que uma entrega gravou, e a primeira recusa, se houve.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entrega {
    /// Os envelopes gravados agora (os que já existiam não contam: não se
    /// sobrescreve).
    pub gravados: Vec<EnvelopeDaChave>,
    /// A primeira recusa, se algum envelope ficou de fora.
    pub recusa: Option<RecusaCega>,
}

/// **Entrega chaves a quem não tem**: só de épocas que `quem` tem (ou, com
/// `a_si_mesmo`, envelopes para `quem` de épocas que existem: quem entrou com
/// a chave no convite sela as chaves para si), para membros. Não sobrescreve
/// um envelope que já existe.
///
/// # Errors
///
/// O banco.
pub fn entregar(
    persistence: &mut Persistence,
    quem: PersonId,
    a_si_mesmo: bool,
    envelopes: &[EnvelopeDaChave],
) -> Result<Entrega> {
    let transacao = persistence
        .connection_mut()
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let Some(estado) = estado_em(&transacao)? else {
        return Ok(Entrega {
            gravados: Vec::new(),
            recusa: Some(RecusaCega::NaoECego),
        });
    };
    let minhas = epocas_de_em(&transacao, quem)?;
    let mut entrega = Entrega::default();
    let recusar = |entrega: &mut Entrega, motivo| {
        entrega.recusa.get_or_insert(motivo);
    };
    for envelope in envelopes {
        if envelope.selado.len() != seele_proto::cego::BYTES_DO_SELADO {
            recusar(&mut entrega, RecusaCega::EnvelopeInvalido);
            continue;
        }
        if envelope.epoca == 0 || envelope.epoca > estado.epoca {
            recusar(&mut entrega, RecusaCega::EpocaFora);
            continue;
        }
        let para_si = a_si_mesmo && envelope.para == quem;
        if !minhas.contains(&envelope.epoca) && !para_si {
            recusar(&mut entrega, RecusaCega::SemPermissao);
            continue;
        }
        if !e_membro(&transacao, envelope.para)? {
            recusar(&mut entrega, RecusaCega::EnvelopeInvalido);
            continue;
        }
        let gravou = transacao.execute(
            "INSERT OR IGNORE INTO cego_envelopes (epoca, pessoa, selado) VALUES (?1, ?2, ?3)",
            params![
                i64::from(envelope.epoca),
                envelope.para.get() as i64,
                envelope.selado
            ],
        )?;
        if gravou == 1 {
            entrega.gravados.push(envelope.clone());
        }
    }
    transacao.commit()?;
    Ok(entrega)
}

/// **Marca o giro pendente** (alguém saiu do grupo) e devolve a época que ele
/// pede. Sem época nenhuma ainda não há o que girar: a primeira, quando o dono
/// a criar, já sai sem quem saiu. Um giro já pendente continua o mesmo.
///
/// # Errors
///
/// O banco.
pub fn marcar_giro(persistence: &Persistence) -> Result<Option<u32>> {
    let conexao = persistence.connection();
    let Some(estado) = estado_em(conexao)? else {
        return Ok(None);
    };
    if estado.epoca == 0 {
        return Ok(None);
    }
    let seguinte = estado.epoca.saturating_add(1);
    gravar(conexao, CHAVE_GIRO, &seguinte.to_string())?;
    Ok(Some(seguinte))
}

/// Guarda o envelope de um convite com a chave, junto ao token.
///
/// # Errors
///
/// O banco.
pub fn guardar_convite(persistence: &Persistence, token: &str, envelope: &[u8]) -> Result<()> {
    persistence.connection().execute(
        "INSERT INTO cego_convites (token, envelope) VALUES (?1, ?2)
         ON CONFLICT(token) DO UPDATE SET envelope = excluded.envelope",
        params![token, envelope],
    )?;
    Ok(())
}

/// O envelope do convite com este token, se ele levava a chave.
///
/// # Errors
///
/// O banco.
pub fn envelope_do_convite(persistence: &Persistence, token: &str) -> Result<Option<Vec<u8>>> {
    Ok(persistence
        .connection()
        .query_row(
            "SELECT envelope FROM cego_convites WHERE token = ?1",
            [token],
            |linha| linha.get(0),
        )
        .optional()?)
}

/// **Reserva um bloco de remetentes de mídia**: devolve `(início, fim)`, com
/// `fim` exclusivo, e grava `fim` como o próximo não reservado. Um reinício
/// recomeça do próximo bloco, e um remetente nunca se repete neste servidor.
/// `None` quando os `u32` acabaram.
///
/// # Errors
///
/// O banco.
pub fn reservar_remetentes(persistence: &Persistence, bloco: u32) -> Result<Option<(u32, u32)>> {
    let conexao = persistence.connection();
    let inicio = numero(conexao, CHAVE_REMETENTE)?.max(1);
    let Some(fim) = inicio.checked_add(bloco) else {
        return Ok(None);
    };
    gravar(conexao, CHAVE_REMETENTE, &fim.to_string())?;
    Ok(Some((inicio, fim)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod testes {
    use super::*;
    use crate::persistence::Location;

    fn banco() -> Persistence {
        Persistence::open(&Location::Memory).unwrap()
    }

    #[test]
    fn um_banco_em_claro_nao_e_cego_e_nasce_cego_uma_vez() {
        let mut banco = banco();
        assert_eq!(estado(&banco).unwrap(), None);
        let grupo = Grupo([7; 16]);
        let nasceu = nascer(&mut banco, grupo).unwrap();
        assert_eq!(nasceu.grupo, grupo);
        assert_eq!(nasceu.epoca, 0);
        // De novo, com outro grupo: o de nascença fica.
        assert_eq!(nascer(&mut banco, Grupo([9; 16])).unwrap().grupo, grupo);
        assert_eq!(estado(&banco).unwrap().unwrap().grupo, grupo);
    }

    #[test]
    fn os_remetentes_saem_em_blocos_que_nao_se_repetem() {
        let mut banco = banco();
        nascer(&mut banco, Grupo([1; 16])).unwrap();
        assert_eq!(reservar_remetentes(&banco, 4).unwrap(), Some((1, 5)));
        assert_eq!(reservar_remetentes(&banco, 4).unwrap(), Some((5, 9)));
        gravar(
            banco.connection(),
            CHAVE_REMETENTE,
            &(u32::MAX - 1).to_string(),
        )
        .unwrap();
        assert_eq!(reservar_remetentes(&banco, 4).unwrap(), None);
    }

    #[test]
    fn o_hex_do_grupo_vai_e_volta() {
        let grupo = [0xab, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0xff];
        assert_eq!(de_hex(&hex(&grupo)), Some(grupo));
        assert_eq!(de_hex("zz"), None);
    }
}

// ---------------------------------------------------------------------------
// A lista de quem tem a chave (protocolo 17)
// ---------------------------------------------------------------------------

/// Por que um registro não foi guardado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistroRecusado {
    /// Quem mandou não é quem diz que selou, ou a identidade não é a dele.
    NaoEQuemSelou,
    /// A identidade de quem recebeu não é a que este servidor conhece.
    OutraPessoa,
    /// A assinatura ou o material não conferem.
    NaoConfere,
    /// Não há envelope guardado para aquela época e pessoa, ou o resumo não
    /// é o dele.
    SemEnvelope,
    /// Já havia um registro: o primeiro vale.
    JaHavia,
}

/// **Guarda um registro**, se ele confere: quem o mandou é quem selou (pela
/// identidade guardada), a pessoa que recebeu é a que o servidor conhece, a
/// assinatura e o material conferem, e o resumo é o do envelope guardado.
///
/// # Errors
///
/// O banco. As recusas são `Ok(Err(_))`.
pub fn guardar_registro(
    persistence: &Persistence,
    grupo: &Grupo,
    quem: PersonId,
    registro: &RegistroDaChave,
) -> Result<std::result::Result<(), RegistroRecusado>> {
    let conexao = persistence.connection();
    if registro.por != quem
        || identidade(persistence, quem)?.as_deref() != Some(&registro.identidade_por[..])
    {
        return Ok(Err(RegistroRecusado::NaoEQuemSelou));
    }
    if identidade(persistence, registro.para)?.as_deref() != Some(&registro.identidade_para[..]) {
        return Ok(Err(RegistroRecusado::OutraPessoa));
    }
    if seele_proto::quem_tem_a_chave::conferir_registro(grupo, registro).is_err() {
        return Ok(Err(RegistroRecusado::NaoConfere));
    }
    let selado: Option<Vec<u8>> = conexao
        .query_row(
            "SELECT selado FROM cego_envelopes WHERE epoca = ?1 AND pessoa = ?2",
            params![i64::from(registro.epoca), registro.para.get() as i64],
            |linha| linha.get(0),
        )
        .optional()?;
    let confere = selado.is_some_and(|selado| {
        seele_proto::quem_tem_a_chave::resumo_do_selado(&selado)[..] == registro.resumo[..]
    });
    if !confere {
        return Ok(Err(RegistroRecusado::SemEnvelope));
    }
    let gravou = conexao.execute(
        "INSERT OR IGNORE INTO cego_registros
            (epoca, pessoa, identidade_para, material_para, nome_para, por, identidade_por,
             quando, resumo, assinatura)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            i64::from(registro.epoca),
            registro.para.get() as i64,
            registro.identidade_para,
            registro.material_para,
            registro.nome_para,
            registro.por.get() as i64,
            registro.identidade_por,
            i64::try_from(registro.quando).unwrap_or(i64::MAX),
            registro.resumo,
            registro.assinatura,
        ],
    )?;
    Ok(if gravou == 1 {
        Ok(())
    } else {
        Err(RegistroRecusado::JaHavia)
    })
}

const SELECT_DA_LISTA: &str =
    "SELECT e.epoca, e.pessoa, r.identidade_para, r.material_para, r.nome_para, r.por,
            r.identidade_por, r.quando, r.resumo, r.assinatura
       FROM cego_envelopes e
       LEFT JOIN cego_registros r ON r.epoca = e.epoca AND r.pessoa = e.pessoa";

fn entrada_da_linha(linha: &rusqlite::Row<'_>) -> rusqlite::Result<EntradaDaLista> {
    let epoca = u32::try_from(linha.get::<_, i64>(0)?).unwrap_or(u32::MAX);
    let para = PersonId(u64::try_from(linha.get::<_, i64>(1)?).unwrap_or(0));
    let registro = match linha.get::<_, Option<Vec<u8>>>(2)? {
        None => None,
        Some(identidade_para) => Some(RegistroDaChave {
            epoca,
            para,
            identidade_para,
            material_para: linha.get(3)?,
            nome_para: linha.get(4)?,
            por: PersonId(u64::try_from(linha.get::<_, i64>(5)?).unwrap_or(0)),
            identidade_por: linha.get(6)?,
            quando: u64::try_from(linha.get::<_, i64>(7)?).unwrap_or(0),
            resumo: linha.get(8)?,
            assinatura: linha.get(9)?,
        }),
    };
    Ok(EntradaDaLista {
        epoca,
        para,
        registro,
    })
}

/// **A lista inteira**: cada envelope guardado, e o registro dele se houver,
/// em ordem de época e pessoa.
///
/// # Errors
///
/// O banco.
pub fn lista(persistence: &Persistence) -> Result<Vec<EntradaDaLista>> {
    let conexao = persistence.connection();
    let mut consulta = conexao.prepare(&format!("{SELECT_DA_LISTA} ORDER BY e.epoca, e.pessoa"))?;
    let entradas = consulta
        .query_map([], entrada_da_linha)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(entradas)
}

/// As linhas da lista destas (época, pessoa), as que existem.
///
/// # Errors
///
/// O banco.
pub fn entradas(
    persistence: &Persistence,
    quais: &[(u32, PersonId)],
) -> Result<Vec<EntradaDaLista>> {
    let conexao = persistence.connection();
    let mut consulta = conexao.prepare(&format!(
        "{SELECT_DA_LISTA} WHERE e.epoca = ?1 AND e.pessoa = ?2"
    ))?;
    let mut feitas = Vec::new();
    for (epoca, pessoa) in quais {
        if let Some(entrada) = consulta
            .query_row(
                params![i64::from(*epoca), pessoa.get() as i64],
                entrada_da_linha,
            )
            .optional()?
        {
            feitas.push(entrada);
        }
    }
    Ok(feitas)
}
