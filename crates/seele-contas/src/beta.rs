//! **A turma beta** (desde a 2.0.3; desenho
//! `docs/superpowers/specs/2026-12-04-beta-testers-design.md`, com as decisões
//! do dono de 04/12): os convites, o aceite, a saída, os agradecimentos e a
//! Administração do painel.
//!
//! # A turma e a isenção, separadas
//!
//! A tabela `beta_testers` continua sendo «quem está na turma»
//! ([`crate::plataforma::e_beta_tester`]): é o que dá o selo «Beta tester» ou
//! «Premium · Beta tester» e as regalias. A **isenção do uso justo** (o que a
//! marca fazia sozinha na 2.0.2: tirar o teto de tráfego dos servidores do
//! titular na VPS) virou a coluna `isento_uso_justo`, que só o administrador
//! dá, pela linha de comando (decisão 1 do dono). As linhas de antes da
//! migração nascem com ela em 1, então a conta do dono continua isenta; um
//! convite grava 0.
//!
//! # O convite
//!
//! `BETA-XXXXX-XXXXX-XXXXX-XXXXX`: 20 símbolos base32 Crockford, 100 bits do
//! gerador seguro. O serviço guarda só o [`resumo`] (SHA-256 de
//! [`ROTULO_DO_RESUMO`] seguido do código normalizado), nunca o código em
//! claro, que aparece uma vez só, na resposta de quem cria. Uso único e 14
//! dias por padrão; de 1 a [`USOS_MAX`] usos, de 1 a [`DIAS_MAX`] dias, e no
//! máximo [`EM_ABERTO_MAX`] em aberto.
//!
//! # O aceite
//!
//! Uma transação só: o e-mail confirmado, a pessoa fora da turma, o convite
//! existe, não venceu, não foi cancelado e tem usos, e a turma está abaixo do
//! teto ([`teto`], padrão [`TETO_PADRAO`], ajustável sem recompilar). Todo
//! código que não serve recebe a **mesma** resposta (`convite_invalido`) e
//! conta como erro: [`ERROS_POR_CONTA`] por conta e [`ERROS_POR_IP`] por IP
//! numa janela de [`JANELA_DO_ACEITE`].
//!
//! # A Administração
//!
//! Só para contas da tabela `administradores`, que só a linha de comando
//! preenche, e só com a chave `--admin-no-painel` ligada no serviço. Ler não
//! pede nada além da sessão; mudar pede a sessão **elevada** por
//! `POST /v1/admin/elevar`: a chave de autenticação da senha, de novo, e a
//! assinatura da identidade sobre um desafio do serviço. Vale
//! [`PRAZO_DA_ELEVACAO`]. Cada ação fica em `registro_admin`, sem e-mail.
//!
//! O contrato das rotas, para o painel, está no `CONTRATO-API.md` da frente
//! beta-nucleo (resumido nas docs de cada função abaixo).

use rusqlite::{params, Connection, OptionalExtension as _};
use seele_proto::selo_do_perfil::TipoDoSelo;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::http::{Pedido, Resposta};
use crate::rotas::{interno, invalido, ler, ok, sessao, Saida, Sessao};
use crate::servico::Servico;
use crate::{cripto, limites, plataforma};

/// O prefixo do código do convite: separa-o do código do servidor, que tem o
/// mesmo formato em quatro grupos.
pub const PREFIXO: &str = "BETA";

/// O rótulo que vem antes do código normalizado no [`resumo`].
pub const ROTULO_DO_RESUMO: &[u8] = b"seele/convite-beta/v1";

/// O alfabeto base32 Crockford (sem I, L, O, U).
const ALFABETO: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Quantos símbolos o código tem depois do prefixo: 20 × 5 = 100 bits.
pub const SIMBOLOS: usize = 20;

/// Onde a pessoa aceita: o código vai depois do `#`, e por isso não chega ao
/// servidor do site nem ao `Referer`.
pub const LINK: &str = "https://get.seele.sh/beta/#";

/// O teto da turma sem ajuste (decisão 3 do dono).
pub const TETO_PADRAO: u32 = 30;
/// O maior teto aceito.
pub const TETO_MAXIMO: u32 = 10_000;
/// Usos de um convite, no máximo.
pub const USOS_MAX: u32 = 25;
/// Dias de um convite, no máximo.
pub const DIAS_MAX: u32 = 30;
/// Convites em aberto ao mesmo tempo, no máximo.
pub const EM_ABERTO_MAX: u32 = 20;
/// Os padrões de um convite.
pub const USOS_PADRAO: u32 = 1;
/// Os padrões de um convite.
pub const DIAS_PADRAO: u32 = 14;
/// O tamanho da nota do administrador, em code points.
pub const NOTA_MAX: usize = 80;
/// O tamanho do apelido dos agradecimentos, em code points.
pub const APELIDO_MAX: usize = 40;

/// Por quanto tempo a nota de um convite encerrado ainda é guardada.
pub const PRAZO_DA_NOTA: u64 = 30 * DIA;
/// Quanto vale uma sessão elevada.
pub const PRAZO_DA_ELEVACAO: u64 = 10 * 60;

/// A janela dos erros de código no aceite.
pub const JANELA_DO_ACEITE: u64 = 3600;
/// Códigos errados por conta na janela.
pub const ERROS_POR_CONTA: u32 = 5;
/// Códigos errados por IP na janela.
pub const ERROS_POR_IP: u32 = 20;

const DIA: u64 = 24 * 3600;

/// A chave de `ajustes` com o teto da turma.
const AJUSTE_DO_TETO: &str = "beta.teto_da_turma";
/// A chave de `ajustes` com o último número dado: um número nunca volta.
const AJUSTE_DO_NUMERO: &str = "beta.ultimo_numero";

// ---------------------------------------------------------------- o código

/// Um código novo, já escrito `BETA-XXXXX-XXXXX-XXXXX-XXXXX`.
///
/// # Errors
///
/// O gerador do sistema falhou.
pub fn gerar_codigo() -> Result<String, getrandom::Error> {
    let acaso = cripto::aleatorio::<SIMBOLOS>()?;
    // Um símbolo por byte, pelos 5 bits de baixo: 20 × 5 = 100 bits do
    // gerador, sem viés (32 divide 256).
    let simbolos: String = acaso
        .iter()
        .filter_map(|byte| {
            ALFABETO
                .get(usize::from(byte & 0x1F))
                .copied()
                .map(char::from)
        })
        .collect();
    Ok(escrever(&simbolos))
}

/// Os 20 símbolos em grupos de cinco, depois do prefixo.
fn escrever(simbolos: &str) -> String {
    let mut saida = String::from(PREFIXO);
    for (posicao, simbolo) in simbolos.chars().enumerate() {
        if posicao % 5 == 0 {
            saida.push('-');
        }
        saida.push(simbolo);
    }
    saida
}

/// O código como a pessoa colou, normalizado: o link inteiro (tudo até o `#`
/// é ignorado), minúsculas, sem hífens nem espaços, `I`/`L` lidos como `1` e
/// `O` como `0` (como no Crockford). `None` quando não é um código de
/// convite (sem o prefixo, tamanho errado, símbolo de fora).
#[must_use]
pub fn normalizar(texto: &str) -> Option<String> {
    if texto.len() > 200 {
        return None;
    }
    let depois_do_link = texto.rsplit_once('#').map_or(texto, |(_, codigo)| codigo);
    let limpo: String = depois_do_link
        .chars()
        .filter(|c| !matches!(c, '-' | ' ' | '\t'))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let simbolos: String = limpo
        .strip_prefix(PREFIXO)?
        .chars()
        .map(|c| match c {
            'I' | 'L' => '1',
            'O' => '0',
            outro => outro,
        })
        .collect();
    let valido =
        simbolos.len() == SIMBOLOS && simbolos.bytes().all(|byte| ALFABETO.contains(&byte));
    valido.then(|| escrever(&simbolos))
}

/// O que o banco guarda de um código normalizado:
/// `SHA-256(ROTULO_DO_RESUMO ‖ código)`.
#[must_use]
pub fn resumo(codigo_normalizado: &str) -> [u8; 32] {
    let mut mensagem = ROTULO_DO_RESUMO.to_vec();
    mensagem.extend_from_slice(codigo_normalizado.as_bytes());
    cripto::sha256(&mensagem)
}

// ---------------------------------------------------------------- textos

/// Um texto curto sem controles nem marcas de direção (a regra do nome do
/// perfil), aparado, de 1 a `maximo` code points.
fn texto_curto(texto: &str, maximo: usize) -> Option<String> {
    let aparado = texto.trim();
    let proibido = |c: char| {
        c.is_control()
            || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}')
            || ('\u{202A}'..='\u{202E}').contains(&c)
            || ('\u{2066}'..='\u{2069}').contains(&c)
    };
    let tamanho = aparado.chars().count();
    ((1..=maximo).contains(&tamanho) && !aparado.chars().any(proibido)).then(|| aparado.to_owned())
}

/// `d•••@s•••.sh`: a primeira letra do nome, a primeira do domínio e o fim
/// do domínio. O painel nunca recebe um e-mail inteiro desta seção.
#[must_use]
pub fn mascarar(email: &str) -> String {
    let (nome, dominio) = email.split_once('@').unwrap_or((email, ""));
    let primeira = |texto: &str| texto.chars().next().map(String::from).unwrap_or_default();
    let fim = dominio.rsplit_once('.').map_or("", |(_, fim)| fim);
    format!("{}•••@{}•••.{fim}", primeira(nome), primeira(dominio))
}

// ---------------------------------------------------------------- o banco

/// O teto da turma: o ajuste, ou [`TETO_PADRAO`].
///
/// # Errors
///
/// O banco.
pub fn teto(banco: &Connection) -> rusqlite::Result<u32> {
    Ok(ajuste(banco, AJUSTE_DO_TETO)?
        .and_then(|valor| u32::try_from(valor).ok())
        .unwrap_or(TETO_PADRAO))
}

/// Grava o teto da turma (de 1 a [`TETO_MAXIMO`]; quem chama confere).
///
/// # Errors
///
/// O banco.
pub fn definir_teto(banco: &Connection, teto: u32) -> rusqlite::Result<()> {
    banco.execute(
        "INSERT INTO ajustes (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![AJUSTE_DO_TETO, i64::from(teto)],
    )?;
    Ok(())
}

fn ajuste(banco: &Connection, chave: &str) -> rusqlite::Result<Option<i64>> {
    banco
        .query_row(
            "SELECT valor FROM ajustes WHERE chave = ?1",
            params![chave],
            |linha| linha.get(0),
        )
        .optional()
}

/// O próximo «beta tester nº N». Nunca repete, nem depois de alguém sair.
fn proximo_numero(banco: &Connection) -> rusqlite::Result<i64> {
    let maior: i64 = banco.query_row(
        "SELECT COALESCE(MAX(numero), 0) FROM beta_testers",
        [],
        |linha| linha.get(0),
    )?;
    let proximo = ajuste(banco, AJUSTE_DO_NUMERO)?.unwrap_or(0).max(maior) + 1;
    banco.execute(
        "INSERT INTO ajustes (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![AJUSTE_DO_NUMERO, proximo],
    )?;
    Ok(proximo)
}

/// Numera as linhas sem número (as de antes da migração da 2.0.3), pela
/// ordem de `desde`: o dono, que foi o primeiro, fica com o nº 1.
pub(crate) fn numerar_as_antigas(banco: &Connection) -> rusqlite::Result<()> {
    let mut consulta = banco
        .prepare("SELECT conta FROM beta_testers WHERE numero IS NULL ORDER BY desde, rowid")?;
    let contas: Vec<String> = consulta
        .query_map([], |linha| linha.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    drop(consulta);
    for conta in contas {
        let numero = proximo_numero(banco)?;
        banco.execute(
            "UPDATE beta_testers SET numero = ?2 WHERE conta = ?1",
            params![conta, numero],
        )?;
    }
    Ok(())
}

/// De onde veio a vaga na turma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    /// `seele-contas conceder --beta`.
    Administrador,
    /// Um convite, pelo nº dele.
    Convite(i64),
}

/// Põe a conta na turma (quem chama já sabe que ela não está) e devolve o
/// número dela.
fn entrar_na_turma(
    banco: &Connection,
    conta: &str,
    origem: Origem,
    isento: bool,
    agora: u64,
) -> rusqlite::Result<i64> {
    let numero = proximo_numero(banco)?;
    let (texto, convite) = match origem {
        Origem::Administrador => ("administrador", None),
        Origem::Convite(convite) => ("convite", Some(convite)),
    };
    banco.execute(
        "INSERT INTO beta_testers (conta, desde, isento_uso_justo, origem, convite, numero)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![conta, agora, i64::from(isento), texto, convite, numero],
    )?;
    Ok(numero)
}

/// O que `conceder --beta` fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Concessao {
    /// Entrou na turma agora, com este número.
    Nova(i64),
    /// Já era da turma (o número dela); a isenção ficou como pedida.
    JaEra(i64),
}

/// `conceder --beta [--sem-isencao]`: põe na turma e dá (ou não) a isenção.
/// Quem já é da turma mantém o número e o `desde`, e a isenção passa a ser
/// a pedida.
///
/// # Errors
///
/// O banco.
pub fn conceder(
    banco: &mut Connection,
    conta: &str,
    isento: bool,
    agora: u64,
) -> rusqlite::Result<Concessao> {
    let tx = banco.transaction()?;
    let atual: Option<i64> = tx
        .query_row(
            "SELECT numero FROM beta_testers WHERE conta = ?1",
            params![conta],
            |linha| linha.get(0),
        )
        .optional()?;
    let feito = match atual {
        Some(numero) => {
            tx.execute(
                "UPDATE beta_testers SET isento_uso_justo = ?2 WHERE conta = ?1",
                params![conta, i64::from(isento)],
            )?;
            Concessao::JaEra(numero)
        }
        None => Concessao::Nova(entrar_na_turma(
            &tx,
            conta,
            Origem::Administrador,
            isento,
            agora,
        )?),
    };
    tx.commit()?;
    Ok(feito)
}

/// Por que um convite não foi criado.
#[derive(Debug)]
pub enum ErroAoCriar {
    /// Já há [`EM_ABERTO_MAX`] convites em aberto.
    Demais,
    /// O gerador do sistema.
    Acaso,
    /// O banco.
    Banco(rusqlite::Error),
}

impl From<rusqlite::Error> for ErroAoCriar {
    fn from(erro: rusqlite::Error) -> Self {
        Self::Banco(erro)
    }
}

/// Um convite recém-criado: a única vez em que o código aparece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConviteNovo {
    /// O nº do convite.
    pub numero: i64,
    /// `BETA-…`.
    pub codigo: String,
    /// Até quando vale (exclusive), em segundos Unix.
    pub vale_ate: u64,
}

impl ConviteNovo {
    /// `https://get.seele.sh/beta/#BETA-…`.
    #[must_use]
    pub fn link(&self) -> String {
        format!("{LINK}{}", self.codigo)
    }
}

/// Cria um convite. `usos`, `dias` e `nota` já conferidos por quem chama.
/// `criado_por` é a conta do administrador (pelo painel) ou `None` (pela
/// linha de comando).
///
/// # Errors
///
/// [`ErroAoCriar`].
pub fn criar_convite(
    banco: &Connection,
    usos: u32,
    dias: u32,
    nota: Option<&str>,
    criado_por: Option<&str>,
    agora: u64,
) -> Result<ConviteNovo, ErroAoCriar> {
    let em_aberto = em_aberto(banco, agora)?;
    if em_aberto >= EM_ABERTO_MAX {
        return Err(ErroAoCriar::Demais);
    }
    let codigo = gerar_codigo().map_err(|_| ErroAoCriar::Acaso)?;
    let vale_ate = agora + u64::from(dias) * DIA;
    banco.execute(
        "INSERT INTO convites_beta (resumo, criado_em, vale_ate, usos_max, nota, criado_por)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            resumo(&codigo).to_vec(),
            agora,
            vale_ate,
            i64::from(usos),
            nota,
            criado_por
        ],
    )?;
    Ok(ConviteNovo {
        numero: banco.last_insert_rowid(),
        codigo,
        vale_ate,
    })
}

/// Quantos convites ainda podem ser usados.
fn em_aberto(banco: &Connection, agora: u64) -> rusqlite::Result<u32> {
    banco.query_row(
        "SELECT COUNT(*) FROM convites_beta
         WHERE cancelado_em IS NULL AND vale_ate > ?1 AND usos < usos_max",
        params![agora],
        |linha| linha.get(0),
    )
}

/// Cancela o convite nº `numero`. `Ok(false)` quando ele não existe;
/// cancelar de novo não muda nada.
///
/// # Errors
///
/// O banco.
pub fn cancelar_convite(banco: &Connection, numero: i64, agora: u64) -> rusqlite::Result<bool> {
    let existe: bool = banco.query_row(
        "SELECT COUNT(*) > 0 FROM convites_beta WHERE id = ?1",
        params![numero],
        |linha| linha.get(0),
    )?;
    if existe {
        banco.execute(
            "UPDATE convites_beta SET cancelado_em = ?2 WHERE id = ?1 AND cancelado_em IS NULL",
            params![numero, agora],
        )?;
    }
    Ok(existe)
}

/// Os convites, do mais novo para o mais velho (no máximo 200), no formato
/// do contrato.
///
/// # Errors
///
/// O banco.
pub fn convites(banco: &Connection, agora: u64) -> rusqlite::Result<Vec<Value>> {
    let mut consulta = banco.prepare(
        "SELECT c.id, c.criado_em, c.vale_ate, c.usos_max, c.usos, c.cancelado_em, c.nota,
                (SELECT COUNT(*) FROM beta_testers b WHERE b.convite = c.id)
         FROM convites_beta c ORDER BY c.id DESC LIMIT 200",
    )?;
    let linhas = consulta.query_map([], |linha| {
        let vale_ate: u64 = linha.get(2)?;
        let usos_max: u32 = linha.get(3)?;
        let usos: u32 = linha.get(4)?;
        let cancelado_em: Option<u64> = linha.get(5)?;
        let estado = if cancelado_em.is_some() {
            "cancelado"
        } else if usos >= usos_max {
            "usado"
        } else if vale_ate <= agora {
            "vencido"
        } else {
            "aberto"
        };
        Ok(json!({
            "numero": linha.get::<_, i64>(0)?,
            "criado_em": linha.get::<_, u64>(1)?,
            "vale_ate": vale_ate,
            "usos_max": usos_max,
            "usos": usos,
            "cancelado_em": cancelado_em,
            "nota": linha.get::<_, Option<String>>(6)?,
            "estado": estado,
            "entraram": linha.get::<_, u32>(7)?,
        }))
    })?;
    linhas.collect()
}

/// Por que um aceite não deu certo.
#[derive(Debug)]
pub enum ErroDoAceite {
    /// O código não serve (forma, inexistente, vencido, cancelado, sem usos).
    Invalido,
    /// A conta já é da turma: o convite não é gasto.
    JaEBeta,
    /// A turma chegou ao teto: o convite não é gasto.
    TurmaCheia,
    /// O e-mail da conta não foi confirmado.
    EmailNaoConfirmado,
    /// O banco.
    Banco(rusqlite::Error),
}

impl From<rusqlite::Error> for ErroDoAceite {
    fn from(erro: rusqlite::Error) -> Self {
        Self::Banco(erro)
    }
}

/// **O aceite**, numa transação só (ver o topo do módulo). Devolve o número
/// na turma. Não conta os erros: isso é da rota.
///
/// # Errors
///
/// [`ErroDoAceite`].
pub fn aceitar(
    banco: &mut Connection,
    conta: &str,
    codigo: &str,
    agora: u64,
) -> Result<i64, ErroDoAceite> {
    let tx = banco.transaction()?;
    let confirmada: Option<bool> = tx
        .query_row(
            "SELECT confirmada FROM contas WHERE chave_publica = ?1",
            params![conta],
            |linha| linha.get(0),
        )
        .optional()?;
    if confirmada != Some(true) {
        return Err(ErroDoAceite::EmailNaoConfirmado);
    }
    if plataforma::e_beta_tester(&tx, conta)? {
        return Err(ErroDoAceite::JaEBeta);
    }
    let Some(normalizado) = normalizar(codigo) else {
        return Err(ErroDoAceite::Invalido);
    };
    let convite: Option<(i64, u32, u32)> = tx
        .query_row(
            "SELECT id, usos, usos_max FROM convites_beta
             WHERE resumo = ?1 AND cancelado_em IS NULL AND vale_ate > ?2 AND usos < usos_max",
            params![resumo(&normalizado).to_vec(), agora],
            |linha| Ok((linha.get(0)?, linha.get(1)?, linha.get(2)?)),
        )
        .optional()?;
    let Some((id, usos, usos_max)) = convite else {
        return Err(ErroDoAceite::Invalido);
    };
    let na_turma: u32 = tx.query_row("SELECT COUNT(*) FROM beta_testers", [], |linha| {
        linha.get(0)
    })?;
    if na_turma >= teto(&tx)? {
        return Err(ErroDoAceite::TurmaCheia);
    }
    let esgotou = usos + 1 >= usos_max;
    tx.execute(
        "UPDATE convites_beta SET usos = usos + 1,
             esgotado_em = CASE WHEN ?2 THEN ?3 ELSE esgotado_em END
         WHERE id = ?1",
        params![id, esgotou, agora],
    )?;
    let numero = entrar_na_turma(&tx, conta, Origem::Convite(id), false, agora)?;
    tx.commit()?;
    Ok(numero)
}

/// Uma linha da turma no resumo da Administração: `(conta, numero, desde,
/// origem, convite, isento)`.
type LinhaDoResumo = (String, Option<i64>, u64, String, Option<i64>, bool);

/// A linha da turma de uma conta: `(numero, desde, origem, agradecimentos,
/// isento)`.
type LinhaDaTurma = (Option<i64>, u64, String, Option<String>, bool);

fn linha_da_turma(banco: &Connection, conta: &str) -> rusqlite::Result<Option<LinhaDaTurma>> {
    banco
        .query_row(
            "SELECT numero, desde, origem, agradecimentos, isento_uso_justo
             FROM beta_testers WHERE conta = ?1",
            params![conta],
            |linha| {
                Ok((
                    linha.get(0)?,
                    linha.get(1)?,
                    linha.get(2)?,
                    linha.get(3)?,
                    linha.get(4)?,
                ))
            },
        )
        .optional()
}

/// `GET /v1/beta` de uma conta: `{turma, numero, desde, origem,
/// agradecimentos}`.
///
/// # Errors
///
/// O banco.
pub fn estado_da_conta(banco: &Connection, conta: &str) -> rusqlite::Result<Value> {
    Ok(match linha_da_turma(banco, conta)? {
        Some((numero, desde, origem, agradecimentos, _)) => json!({
            "turma": true,
            "numero": numero,
            "desde": desde,
            "origem": origem,
            "agradecimentos": agradecimentos,
        }),
        None => json!({
            "turma": false,
            "numero": null,
            "desde": null,
            "origem": null,
            "agradecimentos": null,
        }),
    })
}

/// O pedaço da turma no `GET /v1/exportar`, ou `null`.
///
/// # Errors
///
/// O banco.
pub fn exportar(banco: &Connection, conta: &str) -> rusqlite::Result<Value> {
    Ok(match linha_da_turma(banco, conta)? {
        Some((numero, desde, origem, agradecimentos, isento)) => json!({
            "numero": numero,
            "desde": desde,
            "origem": origem,
            "agradecimentos": agradecimentos,
            "isento_uso_justo": isento,
        }),
        None => Value::Null,
    })
}

/// O que tirar alguém da turma deu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desfecho {
    /// Saiu (ou já estava fora).
    Saiu,
    /// Não há ninguém com esse número.
    NaoExiste,
    /// A pessoa tem a isenção do uso justo, que só sai pela linha de comando.
    Isento,
}

/// Tira da turma a pessoa de nº `numero`, menos quem tem a isenção (que só
/// sai pela linha de comando, `revogar --beta`).
///
/// # Errors
///
/// O banco.
pub fn tirar_pelo_numero(banco: &Connection, numero: i64) -> rusqlite::Result<Desfecho> {
    let isento: Option<bool> = banco
        .query_row(
            "SELECT isento_uso_justo FROM beta_testers WHERE numero = ?1",
            params![numero],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(match isento {
        None => Desfecho::NaoExiste,
        Some(true) => Desfecho::Isento,
        Some(false) => {
            banco.execute(
                "DELETE FROM beta_testers WHERE numero = ?1",
                params![numero],
            )?;
            Desfecho::Saiu
        }
    })
}

/// A própria pessoa sai (`DELETE /v1/beta`), menos quem tem a isenção.
///
/// # Errors
///
/// O banco.
pub fn sair(banco: &Connection, conta: &str) -> rusqlite::Result<Desfecho> {
    let isento: Option<bool> = banco
        .query_row(
            "SELECT isento_uso_justo FROM beta_testers WHERE conta = ?1",
            params![conta],
            |linha| linha.get(0),
        )
        .optional()?;
    if isento == Some(true) {
        return Ok(Desfecho::Isento);
    }
    banco.execute("DELETE FROM beta_testers WHERE conta = ?1", params![conta])?;
    Ok(Desfecho::Saiu)
}

/// `revogar --beta --convite N`: tira da turma, de uma vez, todo mundo que
/// entrou pelo convite nº `convite` (o que vazou). Devolve quantos.
///
/// # Errors
///
/// O banco.
pub fn tirar_do_convite(banco: &Connection, convite: i64) -> rusqlite::Result<usize> {
    banco.execute(
        "DELETE FROM beta_testers WHERE convite = ?1",
        params![convite],
    )
}

/// Se a conta é administradora (a tabela, sem olhar a chave do painel).
///
/// # Errors
///
/// O banco.
pub fn e_admin(banco: &Connection, conta: &str) -> rusqlite::Result<bool> {
    banco.query_row(
        "SELECT COUNT(*) > 0 FROM administradores WHERE conta = ?1",
        params![conta],
        |linha| linha.get(0),
    )
}

/// Anota uma ação de administração: quem (a conta, ou `None` pela linha de
/// comando), qual e o alvo (nº do convite, nº na turma ou o teto).
///
/// # Errors
///
/// O banco.
pub fn registrar(
    banco: &Connection,
    quem: Option<&str>,
    acao: &str,
    alvo: Option<i64>,
    agora: u64,
) -> rusqlite::Result<()> {
    banco.execute(
        "INSERT INTO registro_admin (quando, quem, acao, alvo) VALUES (?1, ?2, ?3, ?4)",
        params![agora, quem, acao, alvo],
    )?;
    Ok(())
}

/// A limpeza periódica: a nota de um convite encerrado (cancelado, esgotado
/// ou vencido) some [`PRAZO_DA_NOTA`] depois.
///
/// # Errors
///
/// O banco.
pub fn limpar(banco: &Connection, agora: u64) -> rusqlite::Result<()> {
    banco.execute(
        "UPDATE convites_beta SET nota = NULL
         WHERE nota IS NOT NULL
           AND MIN(COALESCE(cancelado_em, vale_ate), COALESCE(esgotado_em, vale_ate), vale_ate)
               + ?2 <= ?1",
        params![agora, PRAZO_DA_NOTA],
    )?;
    Ok(())
}

// ---------------------------------------------------------------- as rotas

/// As rotas da turma e da Administração; `None` quando o caminho não é delas.
pub(crate) fn atender(servico: &Servico, pedido: &Pedido) -> Option<Saida> {
    let caminho = pedido.caminho.as_str();
    Some(match (pedido.metodo.as_str(), caminho) {
        ("POST", "/v1/beta/aceitar") => aceitar_rota(servico, pedido),
        ("GET", "/v1/beta") => ver(servico, pedido),
        ("PUT", "/v1/beta/agradecimentos") => agradecimentos(servico, pedido),
        ("DELETE", "/v1/beta") => sair_rota(servico, pedido),
        (_, _) if caminho.starts_with("/v1/admin/") => admin(servico, pedido),
        _ => return None,
    })
}

#[derive(Deserialize)]
struct PedidoDeAceite {
    codigo: String,
}

/// `POST /v1/beta/aceitar {codigo}` → `{numero, desde}`.
fn aceitar_rota(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let agora = servico.relogio.agora();
    let chave_da_conta = format!("beta:conta:{}", s.chave_publica);
    let chave_do_ip = limites::chave_do_ip("beta-aceitar", pedido.ip);
    {
        let banco = servico.banco();
        let da_conta =
            limites::contagem(&banco, &chave_da_conta, agora, JANELA_DO_ACEITE).map_err(interno)?;
        let do_ip =
            limites::contagem(&banco, &chave_do_ip, agora, JANELA_DO_ACEITE).map_err(interno)?;
        if da_conta >= ERROS_POR_CONTA || do_ip >= ERROS_POR_IP {
            return Err(Resposta::erro(429, "limite"));
        }
    }
    let p: PedidoDeAceite = ler(pedido)?;
    let resultado = aceitar(&mut servico.banco(), &s.chave_publica, &p.codigo, agora);
    match resultado {
        Ok(numero) => ok(json!({ "numero": numero, "desde": agora })),
        Err(ErroDoAceite::Invalido) => {
            let banco = servico.banco();
            for chave in [&chave_da_conta, &chave_do_ip] {
                limites::somar(&banco, chave, agora, JANELA_DO_ACEITE).map_err(interno)?;
            }
            Err(Resposta::erro(400, "convite_invalido"))
        }
        Err(ErroDoAceite::JaEBeta) => Err(Resposta::erro(409, "ja_e_beta")),
        Err(ErroDoAceite::TurmaCheia) => Err(Resposta::erro(409, "turma_cheia")),
        Err(ErroDoAceite::EmailNaoConfirmado) => Err(Resposta::erro(403, "email_nao_confirmado")),
        Err(ErroDoAceite::Banco(erro)) => Err(interno(erro)),
    }
}

/// `GET /v1/beta`.
fn ver(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    ok(estado_da_conta(&servico.banco(), &s.chave_publica).map_err(interno)?)
}

#[derive(Deserialize)]
struct PedidoDeAgradecimentos {
    apelido: Option<String>,
}

/// `PUT /v1/beta/agradecimentos {apelido | null}` → `{agradecimentos}`.
fn agradecimentos(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let p: PedidoDeAgradecimentos = ler(pedido)?;
    let apelido = match p.apelido {
        Some(texto) => Some(texto_curto(&texto, APELIDO_MAX).ok_or_else(invalido)?),
        None => None,
    };
    let mudou = servico
        .banco()
        .execute(
            "UPDATE beta_testers SET agradecimentos = ?2 WHERE conta = ?1",
            params![s.chave_publica, apelido],
        )
        .map_err(interno)?;
    if mudou == 0 {
        return Err(Resposta::erro(404, "nao_e_beta"));
    }
    ok(json!({ "agradecimentos": apelido }))
}

/// `DELETE /v1/beta`.
fn sair_rota(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    match sair(&servico.banco(), &s.chave_publica).map_err(interno)? {
        Desfecho::Isento => Err(Resposta::erro(409, "isento_so_pela_linha")),
        Desfecho::Saiu | Desfecho::NaoExiste => ok(json!({})),
    }
}

// ---------------------------------------------------------------- administração

/// A sessão de um administrador, com o painel ligado; senão, 404 (painel
/// desligado) ou 403 `nao_admin`.
fn sessao_de_admin(servico: &Servico, pedido: &Pedido) -> Result<Sessao, Resposta> {
    if !servico.config.plataforma.admin_no_painel {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    let s = sessao(servico, pedido)?;
    if !e_admin(&servico.banco(), &s.chave_publica).map_err(interno)? {
        return Err(Resposta::erro(403, "nao_admin"));
    }
    Ok(s)
}

/// Até quando a sessão está elevada, se está.
fn elevada_ate(banco: &Connection, sessao: &Sessao, agora: u64) -> rusqlite::Result<Option<u64>> {
    let ate: Option<Option<u64>> = banco
        .query_row(
            "SELECT elevada_ate FROM sessoes WHERE id = ?1",
            params![sessao.id],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(ate.flatten().filter(|ate| *ate > agora))
}

/// [`sessao_de_admin`], e mais: a sessão elevada; senão, 403
/// `sessao_nao_elevada`.
fn sessao_elevada(servico: &Servico, pedido: &Pedido) -> Result<Sessao, Resposta> {
    let s = sessao_de_admin(servico, pedido)?;
    let agora = servico.relogio.agora();
    if elevada_ate(&servico.banco(), &s, agora)
        .map_err(interno)?
        .is_none()
    {
        return Err(Resposta::erro(403, "sessao_nao_elevada"));
    }
    Ok(s)
}

fn admin(servico: &Servico, pedido: &Pedido) -> Saida {
    let caminho = pedido.caminho.as_str();
    match (pedido.metodo.as_str(), caminho) {
        ("POST", "/v1/admin/elevar") => elevar(servico, pedido),
        ("GET", "/v1/admin/beta") => resumo_admin(servico, pedido),
        ("POST", "/v1/admin/beta/convites") => criar_rota(servico, pedido),
        ("PUT", "/v1/admin/beta/teto") => teto_rota(servico, pedido),
        ("DELETE", _) if caminho.starts_with("/v1/admin/beta/convites/") => cancelar_rota(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/admin/beta/convites/"),
        ),
        ("DELETE", _) if caminho.starts_with("/v1/admin/beta/turma/") => tirar_rota(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/admin/beta/turma/"),
        ),
        _ => {
            // Com o painel desligado, a seção inteira não existe.
            sessao_de_admin(servico, pedido)?;
            Err(Resposta::erro(404, "nao_encontrado"))
        }
    }
}

#[derive(Deserialize)]
struct PedidoDeElevacao {
    auth: String,
    desafio: String,
    assinatura: String,
}

/// `POST /v1/admin/elevar {auth, desafio, assinatura}` → `{elevada_ate}`.
///
/// A senha, de novo (a chave de autenticação, conferida como no `entrar`, e
/// contando nas falhas da conta), e a assinatura da identidade sobre um
/// desafio de uso único, ação `elevar-sessao`, campos `[chave_publica]`.
fn elevar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao_de_admin(servico, pedido)?;
    let limites_ = &servico.config.limites;
    crate::rotas::limitar_ip(servico, pedido, "assinados", limites_.assinados_por_ip)?;
    let p: PedidoDeElevacao = ler(pedido)?;
    let Some(auth) = cripto::de_b64_exato(&p.auth, 32) else {
        return Err(invalido());
    };
    let agora = servico.relogio.agora();
    let (email_norm, hash): (String, String) = servico
        .banco()
        .query_row(
            "SELECT email_norm, hash_auth FROM contas WHERE chave_publica = ?1",
            params![s.chave_publica],
            |linha| Ok((linha.get(0)?, linha.get(1)?)),
        )
        .map_err(interno)?;
    let chave_das_falhas = format!("conta:{email_norm}");
    let falhas = limites::contagem(&servico.banco(), &chave_das_falhas, agora, limites_.janela)
        .map_err(interno)?;
    if falhas >= limites_.falhas_por_conta {
        return Err(Resposta::erro(429, "limite"));
    }
    let chave: [u8; 32] = cripto::de_b64_exato(&s.chave_publica, 32)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| interno("chave pública da sessão ilegível"))?;
    crate::rotas::conferir_assinatura(
        servico,
        "elevar-sessao",
        &chave,
        &p.desafio,
        &p.assinatura,
        &[&s.chave_publica],
    )?;
    if !cripto::auth_confere(&hash, &auth) {
        limites::somar(&servico.banco(), &chave_das_falhas, agora, limites_.janela)
            .map_err(interno)?;
        return Err(Resposta::erro(401, "credenciais"));
    }
    let ate = agora + PRAZO_DA_ELEVACAO;
    let banco = servico.banco();
    banco
        .execute(
            "UPDATE sessoes SET elevada_ate = ?2 WHERE id = ?1",
            params![s.id, ate],
        )
        .map_err(interno)?;
    registrar(&banco, Some(&s.chave_publica), "elevou", None, agora).map_err(interno)?;
    ok(json!({ "elevada_ate": ate }))
}

/// `GET /v1/admin/beta`: o resumo, os convites, a turma (sem e-mail) e o
/// registro (as 100 ações mais recentes, com quem mascarado).
fn resumo_admin(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao_de_admin(servico, pedido)?;
    let agora = servico.relogio.agora();
    let planos = &servico.config.plataforma.planos;
    let banco = servico.banco();
    let feito = (|| -> rusqlite::Result<Value> {
        let teto = teto(&banco)?;
        let na_turma: u32 = banco.query_row("SELECT COUNT(*) FROM beta_testers", [], |linha| {
            linha.get(0)
        })?;
        let mut consulta = banco.prepare(
            "SELECT conta, numero, desde, origem, convite, isento_uso_justo
             FROM beta_testers ORDER BY numero",
        )?;
        let linhas: Vec<LinhaDoResumo> = consulta
            .query_map([], |linha| {
                Ok((
                    linha.get(0)?,
                    linha.get(1)?,
                    linha.get(2)?,
                    linha.get(3)?,
                    linha.get(4)?,
                    linha.get(5)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        drop(consulta);
        let mut turma = Vec::with_capacity(linhas.len());
        for (conta, numero, desde, origem, convite, isento) in linhas {
            let premium = plataforma::tipo_do_selo_da_conta(&banco, planos, &conta, agora)?
                == Some(TipoDoSelo::PremiumBeta);
            turma.push(json!({
                "numero": numero,
                "desde": desde,
                "origem": origem,
                "convite": convite,
                "isento_uso_justo": isento,
                "premium": premium,
            }));
        }
        let mut consulta = banco.prepare(
            "SELECT r.quando, c.email, r.acao, r.alvo
             FROM registro_admin r LEFT JOIN contas c ON c.chave_publica = r.quem
             ORDER BY r.id DESC LIMIT 100",
        )?;
        let registro: Vec<Value> = consulta
            .query_map([], |linha| {
                let email: Option<String> = linha.get(1)?;
                Ok(json!({
                    "quando": linha.get::<_, u64>(0)?,
                    "quem": email.map_or_else(|| "linha de comando".to_owned(), |e| mascarar(&e)),
                    "acao": linha.get::<_, String>(2)?,
                    "alvo": linha.get::<_, Option<i64>>(3)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        drop(consulta);
        Ok(json!({
            "teto": teto,
            "na_turma": na_turma,
            "convites_em_aberto": em_aberto(&banco, agora)?,
            "elevada_ate": elevada_ate(&banco, &s, agora)?,
            "limites": {
                "usos_max": USOS_MAX,
                "dias_max": DIAS_MAX,
                "em_aberto_max": EM_ABERTO_MAX,
                "teto_max": TETO_MAXIMO,
            },
            "convites": convites(&banco, agora)?,
            "turma": turma,
            "registro": registro,
        }))
    })()
    .map_err(interno)?;
    ok(feito)
}

#[derive(Deserialize)]
struct PedidoDeConvite {
    #[serde(default)]
    usos: Option<u32>,
    #[serde(default)]
    dias: Option<u32>,
    #[serde(default)]
    nota: Option<String>,
}

/// Confere os números e a nota de um convite (as mesmas regras na rota e na
/// linha de comando).
///
/// # Errors
///
/// A frase do que está fora.
pub fn conferir_convite(
    usos: Option<u32>,
    dias: Option<u32>,
    nota: Option<&str>,
) -> Result<(u32, u32, Option<String>), String> {
    let usos = usos.unwrap_or(USOS_PADRAO);
    let dias = dias.unwrap_or(DIAS_PADRAO);
    if !(1..=USOS_MAX).contains(&usos) {
        return Err(format!("os usos vão de 1 a {USOS_MAX}"));
    }
    if !(1..=DIAS_MAX).contains(&dias) {
        return Err(format!("os dias vão de 1 a {DIAS_MAX}"));
    }
    let nota = match nota {
        None => None,
        Some(texto) if texto.trim().is_empty() => None,
        Some(texto) => Some(texto_curto(texto, NOTA_MAX).ok_or_else(|| {
            format!("a nota tem até {NOTA_MAX} caracteres, sem caracteres de controle")
        })?),
    };
    Ok((usos, dias, nota))
}

/// `POST /v1/admin/beta/convites {usos?, dias?, nota?}` → `{numero, codigo,
/// link, vale_ate}`.
fn criar_rota(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao_elevada(servico, pedido)?;
    let p: PedidoDeConvite = ler(pedido)?;
    let (usos, dias, nota) =
        conferir_convite(p.usos, p.dias, p.nota.as_deref()).map_err(|_| invalido())?;
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    let novo = match criar_convite(
        &banco,
        usos,
        dias,
        nota.as_deref(),
        Some(&s.chave_publica),
        agora,
    ) {
        Ok(novo) => novo,
        Err(ErroAoCriar::Demais) => return Err(Resposta::erro(409, "convites_demais")),
        Err(ErroAoCriar::Acaso) => return Err(interno("o gerador do sistema falhou")),
        Err(ErroAoCriar::Banco(erro)) => return Err(interno(erro)),
    };
    registrar(
        &banco,
        Some(&s.chave_publica),
        "convite_criado",
        Some(novo.numero),
        agora,
    )
    .map_err(interno)?;
    ok(json!({
        "numero": novo.numero,
        "codigo": novo.codigo,
        "link": novo.link(),
        "vale_ate": novo.vale_ate,
    }))
}

fn numero_do_caminho(texto: &str) -> Result<i64, Resposta> {
    texto
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| Resposta::erro(404, "nao_encontrado"))
}

/// `DELETE /v1/admin/beta/convites/{numero}`.
fn cancelar_rota(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    let s = sessao_elevada(servico, pedido)?;
    let numero = numero_do_caminho(texto)?;
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    if !cancelar_convite(&banco, numero, agora).map_err(interno)? {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    registrar(
        &banco,
        Some(&s.chave_publica),
        "convite_cancelado",
        Some(numero),
        agora,
    )
    .map_err(interno)?;
    ok(json!({}))
}

/// `DELETE /v1/admin/beta/turma/{numero}`.
fn tirar_rota(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    let s = sessao_elevada(servico, pedido)?;
    let numero = numero_do_caminho(texto)?;
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    match tirar_pelo_numero(&banco, numero).map_err(interno)? {
        Desfecho::NaoExiste => Err(Resposta::erro(404, "nao_encontrado")),
        Desfecho::Isento => Err(Resposta::erro(409, "isento_so_pela_linha")),
        Desfecho::Saiu => {
            registrar(
                &banco,
                Some(&s.chave_publica),
                "tirou_da_turma",
                Some(numero),
                agora,
            )
            .map_err(interno)?;
            ok(json!({}))
        }
    }
}

#[derive(Deserialize)]
struct PedidoDeTeto {
    teto: u32,
}

/// `PUT /v1/admin/beta/teto {teto}` → `{teto}`.
fn teto_rota(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao_elevada(servico, pedido)?;
    let p: PedidoDeTeto = ler(pedido)?;
    if !(1..=TETO_MAXIMO).contains(&p.teto) {
        return Err(invalido());
    }
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    definir_teto(&banco, p.teto).map_err(interno)?;
    registrar(
        &banco,
        Some(&s.chave_publica),
        "teto",
        Some(i64::from(p.teto)),
        agora,
    )
    .map_err(interno)?;
    ok(json!({ "teto": p.teto }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn o_codigo_gerado_tem_a_forma_e_100_bits_distintos() {
        let a = gerar_codigo().unwrap();
        let b = gerar_codigo().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), "BETA-XXXXX-XXXXX-XXXXX-XXXXX".len());
        assert!(a.starts_with("BETA-"));
        assert_eq!(normalizar(&a).as_deref(), Some(a.as_str()));
    }

    #[test]
    fn normalizar_aceita_o_que_a_pessoa_cola() {
        let canonico = "BETA-0123A-BCDEF-GHJKM-NPQRS";
        for colado in [
            canonico,
            "beta-0123a-bcdef-ghjkm-npqrs",
            "BETA0123ABCDEFGHJKMNPQRS",
            "  BETA 0123A BCDEF GHJKM NPQRS ",
            "https://get.seele.sh/beta/#BETA-0123A-BCDEF-GHJKM-NPQRS",
            // I e L viram 1, O vira 0.
            "BETA-O123A-BCDEF-GHJKM-NPQRS",
        ] {
            assert_eq!(normalizar(colado).as_deref(), Some(canonico), "{colado}");
        }
        assert_eq!(
            normalizar("BETA-L1I1I-BCDEF-GHJKM-NPQRS").as_deref(),
            Some("BETA-11111-BCDEF-GHJKM-NPQRS")
        );
    }

    #[test]
    fn normalizar_recusa_o_que_nao_e_convite() {
        for texto in [
            "",
            "BETA",
            // O código de um servidor: o mesmo formato, sem o prefixo.
            "0123A-BCDEF-GHJKM-NPQRS",
            "BETA-0123A-BCDEF-GHJKM-NPQR",
            "BETA-0123A-BCDEF-GHJKM-NPQRST",
            "BETA-0123A-BCDEF-GHJKM-NPQRU",
            "ALFA-0123A-BCDEF-GHJKM-NPQRS",
            &"B".repeat(500),
        ] {
            assert_eq!(normalizar(texto), None, "{texto}");
        }
    }

    #[test]
    fn o_resumo_tem_rotulo_e_e_do_normalizado() {
        let codigo = "BETA-0123A-BCDEF-GHJKM-NPQRS";
        let mut esperado = b"seele/convite-beta/v1".to_vec();
        esperado.extend_from_slice(codigo.as_bytes());
        assert_eq!(resumo(codigo), cripto::sha256(&esperado));
        assert_eq!(
            resumo(&normalizar("beta0123abcdefghjkmnpqrs").unwrap()),
            resumo(codigo)
        );
    }

    #[test]
    fn mascarar_nao_entrega_o_email() {
        assert_eq!(mascarar("dono@seele.sh"), "d•••@s•••.sh");
        assert_eq!(mascarar("x"), "x•••@•••.");
    }

    #[test]
    fn os_limites_do_convite() {
        assert_eq!(conferir_convite(None, None, None).unwrap(), (1, 14, None));
        assert!(conferir_convite(Some(0), None, None).is_err());
        assert!(conferir_convite(Some(26), None, None).is_err());
        assert!(conferir_convite(None, Some(31), None).is_err());
        assert!(conferir_convite(None, None, Some(&"n".repeat(81))).is_err());
        assert!(conferir_convite(None, None, Some("a\u{202E}b")).is_err());
        assert_eq!(
            conferir_convite(Some(25), Some(30), Some(" evento ")).unwrap(),
            (25, 30, Some("evento".to_owned()))
        );
    }

    fn banco() -> Connection {
        crate::banco::abrir(std::path::Path::new(":memory:")).unwrap()
    }

    fn conta(banco: &Connection, chave: &str, confirmada: bool) {
        banco
            .execute(
                "INSERT INTO contas (chave_publica, email, email_norm, confirmada, sal, hash_auth,
                     cofre, criada_em) VALUES (?1, ?1, ?1, ?2, '', '', '', 0)",
                params![chave, confirmada],
            )
            .unwrap();
    }

    #[test]
    fn o_aceite_gasta_o_convite_e_respeita_o_teto() {
        let mut b = banco();
        for c in ["ana", "bia", "caio", "duda"] {
            conta(&b, c, true);
        }
        conta(&b, "eva", false);
        let convite = criar_convite(&b, 2, 14, Some("grupo"), None, 1000).unwrap();
        assert!(matches!(
            aceitar(&mut b, "eva", &convite.codigo, 1001),
            Err(ErroDoAceite::EmailNaoConfirmado)
        ));
        assert_eq!(aceitar(&mut b, "ana", &convite.codigo, 1001).unwrap(), 1);
        // Já é da turma: não gasta.
        assert!(matches!(
            aceitar(&mut b, "ana", &convite.codigo, 1001),
            Err(ErroDoAceite::JaEBeta)
        ));
        // Teto em 2: a Bia entra, a turma enche.
        definir_teto(&b, 2).unwrap();
        assert_eq!(aceitar(&mut b, "bia", &convite.codigo, 1002).unwrap(), 2);
        let outro = criar_convite(&b, 1, 14, None, None, 1003).unwrap();
        assert!(matches!(
            aceitar(&mut b, "caio", &outro.codigo, 1004),
            Err(ErroDoAceite::TurmaCheia)
        ));
        // O de dois usos esgotou.
        definir_teto(&b, 30).unwrap();
        assert!(matches!(
            aceitar(&mut b, "caio", &convite.codigo, 1005),
            Err(ErroDoAceite::Invalido)
        ));
        // O outro não foi gasto pela turma cheia.
        assert_eq!(aceitar(&mut b, "caio", &outro.codigo, 1006).unwrap(), 3);
        // Vencido e cancelado: o mesmo erro.
        let vencido = criar_convite(&b, 1, 1, None, None, 0).unwrap();
        assert!(matches!(
            aceitar(&mut b, "duda", &vencido.codigo, DIA),
            Err(ErroDoAceite::Invalido)
        ));
        let cancelado = criar_convite(&b, 1, 14, None, None, 2000).unwrap();
        assert!(cancelar_convite(&b, cancelado.numero, 2001).unwrap());
        assert!(matches!(
            aceitar(&mut b, "duda", &cancelado.codigo, 2002),
            Err(ErroDoAceite::Invalido)
        ));
        // Quem entra por convite não tem a isenção.
        let isento: bool = b
            .query_row(
                "SELECT isento_uso_justo FROM beta_testers WHERE conta = 'ana'",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert!(!isento);
        // O código em claro não está no banco.
        let guardado: Vec<u8> = b
            .query_row(
                "SELECT resumo FROM convites_beta WHERE id = ?1",
                params![convite.numero],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(guardado, resumo(&convite.codigo).to_vec());
    }

    #[test]
    fn o_numero_nunca_volta() {
        let mut b = banco();
        for c in ["ana", "bia"] {
            conta(&b, c, true);
        }
        assert_eq!(
            conceder(&mut b, "ana", true, 10).unwrap(),
            Concessao::Nova(1)
        );
        assert_eq!(sair(&b, "ana").unwrap(), Desfecho::Isento);
        assert_eq!(
            conceder(&mut b, "ana", false, 11).unwrap(),
            Concessao::JaEra(1)
        );
        assert_eq!(sair(&b, "ana").unwrap(), Desfecho::Saiu);
        assert_eq!(
            conceder(&mut b, "bia", false, 12).unwrap(),
            Concessao::Nova(2)
        );
        assert_eq!(
            conceder(&mut b, "ana", false, 13).unwrap(),
            Concessao::Nova(3)
        );
    }

    #[test]
    fn no_maximo_vinte_em_aberto_e_a_nota_some_depois_de_30_dias() {
        let b = banco();
        for _ in 0..EM_ABERTO_MAX {
            criar_convite(&b, 1, 1, Some("n"), None, 0).unwrap();
        }
        assert!(matches!(
            criar_convite(&b, 1, 1, None, None, 0),
            Err(ErroAoCriar::Demais)
        ));
        // Vencidos, não contam mais.
        assert!(criar_convite(&b, 1, 1, None, None, DIA).is_ok());
        limpar(&b, DIA + PRAZO_DA_NOTA - 1).unwrap();
        let com_nota: u32 = b
            .query_row(
                "SELECT COUNT(*) FROM convites_beta WHERE nota IS NOT NULL",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(com_nota, EM_ABERTO_MAX);
        limpar(&b, DIA + PRAZO_DA_NOTA).unwrap();
        let com_nota: u32 = b
            .query_row(
                "SELECT COUNT(*) FROM convites_beta WHERE nota IS NOT NULL",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(com_nota, 0);
    }
}
