//! A concessão manual pelo administrador: `seele-contas conceder | revogar |
//! listar`, rodado na VPS pelo dono, **sem rota HTTP**. Concede e revoga um
//! plano, um nome ou a turma beta (`--beta`, com ou sem a isenção do uso
//! justo). Desde a 2.0.3, também os convites beta (`convite criar | listar |
//! cancelar`), o teto da turma (`beta-teto`) e quem administra pelo painel
//! (`admin conceder | revogar | listar`).
//!
//! É a única exceção à chave geral desligada (desenho de hospedagem, nomes e
//! Premium, pedaço B): com ela, o dono testa tudo de verdade (a credencial, os
//! nomes, a frota) sem abrir o Premium ao público. Quem tem acesso ao banco na
//! VPS já tem tudo; o subcomando só escreve as linhas certas, com as mesmas
//! regras das rotas.
//!
//! As funções abrem o banco pelo caminho, como o serviço, e podem rodar com o
//! serviço no ar (o SQLite em WAL aceita os dois).

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension as _};
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::nome_do_servidor::NomeDoServidor;

use crate::correio::data_brasilia;
use crate::planos::Planos;
use crate::{banco, beta, plataforma};

pub use crate::plataforma::{e_beta_tester, e_isento_do_uso_justo};

/// Um dia, em segundos.
const DIA: u64 = 24 * 3600;

fn abrir(caminho: &Path) -> Result<Connection, String> {
    banco::abrir(caminho).map_err(|e| format!("banco {}: {e}", caminho.display()))
}

fn erro(e: rusqlite::Error) -> String {
    e.to_string()
}

/// A conta (chave pública em base64url) do e-mail.
fn conta_do_email(banco: &Connection, email: &str) -> Result<String, String> {
    banco
        .query_row(
            "SELECT chave_publica FROM contas WHERE email_norm = ?1",
            params![email.trim().to_lowercase()],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(erro)?
        .ok_or_else(|| format!("nenhuma conta com o e-mail {email}"))
}

/// «até 2 de janeiro…» ou «sem prazo».
fn prazo(instante: Option<u64>) -> String {
    instante.map_or_else(
        || "sem prazo".to_owned(),
        |instante| format!("até {}", data_brasilia(instante)),
    )
}

/// Dá ao e-mail uma assinatura do `plano`, por `dias` (ou sem prazo). A
/// assinatura que houver é encerrada e substituída.
///
/// # Errors
///
/// A frase do erro: sem conta, plano que o `planos.toml` não tem.
pub fn conceder_plano(
    caminho: &Path,
    planos: &Planos,
    email: &str,
    plano: &str,
    dias: Option<u32>,
    agora: u64,
) -> Result<String, String> {
    if planos.plano(plano).is_none() {
        let conhecidos: Vec<&str> = planos.planos.iter().map(|p| p.id.as_str()).collect();
        return Err(format!(
            "o planos.toml não tem o plano {plano:?} (tem: {})",
            conhecidos.join(", ")
        ));
    }
    let mut banco = abrir(caminho)?;
    let tx = banco.transaction().map_err(erro)?;
    let conta = conta_do_email(&tx, email)?;
    tx.execute(
        "UPDATE assinaturas SET estado = 'encerrada', ate = MIN(COALESCE(ate, ?2), ?2)
         WHERE conta = ?1 AND estado != 'encerrada'",
        params![conta, agora],
    )
    .map_err(erro)?;
    let ate = dias.map(|dias| agora + u64::from(dias) * DIA);
    tx.execute(
        "INSERT INTO assinaturas (conta, plano, estado, origem, desde, ate)
         VALUES (?1, ?2, 'ativa', 'concessao', ?3, ?4)",
        params![conta, plano, agora, ate],
    )
    .map_err(erro)?;
    // Nomes incluídos que estavam guardados voltam na hora.
    plataforma::manter(&tx, planos, agora).map_err(erro)?;
    tx.commit().map_err(erro)?;
    Ok(format!("{email}: plano {plano} concedido, {}", prazo(ate)))
}

/// Dá ao e-mail o `nome`, apontado para o `codigo`, por `dias` (ou sem prazo).
///
/// # Errors
///
/// A frase do erro: sem conta, nome ou código inválido, nome de outra conta.
pub fn conceder_nome(
    caminho: &Path,
    email: &str,
    nome: &str,
    codigo: &str,
    dias: Option<u32>,
    agora: u64,
) -> Result<String, String> {
    let nome = NomeDoServidor::ler(nome).map_err(|e| format!("o nome {nome:?} não vale: {e}"))?;
    let codigo =
        CodigoDoServidor::ler(codigo).map_err(|e| format!("o código {codigo:?} não vale: {e}"))?;
    let mut banco = abrir(caminho)?;
    let tx = banco.transaction().map_err(erro)?;
    let conta = conta_do_email(&tx, email)?;
    let dono: Option<String> = tx
        .query_row(
            "SELECT conta FROM nomes WHERE nome = ?1 AND estado != 'liberado'",
            params![nome.as_str()],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(erro)?;
    if dono.is_some_and(|dono| dono != conta) {
        return Err(format!(
            "o nome {nome} é de outra conta; revogue-o antes (seele-contas revogar --nome {nome})"
        ));
    }
    let vale_ate = dias.map(|dias| agora + u64::from(dias) * DIA);
    plataforma::gravar_nome(&tx, &nome, &conta, &codigo, "concessao", vale_ate, agora)
        .map_err(erro)?;
    tx.commit().map_err(erro)?;
    Ok(format!(
        "{email}: nome {nome} → {codigo} concedido, {}",
        prazo(vale_ate)
    ))
}

/// Encerra na hora a assinatura do e-mail. Os nomes incluídos ficam guardados
/// pela carência, como quando uma assinatura acaba.
///
/// # Errors
///
/// A frase do erro: sem conta, sem assinatura.
pub fn revogar_plano(
    caminho: &Path,
    planos: &Planos,
    email: &str,
    agora: u64,
) -> Result<String, String> {
    let mut banco = abrir(caminho)?;
    let tx = banco.transaction().map_err(erro)?;
    let conta = conta_do_email(&tx, email)?;
    let mudou = tx
        .execute(
            "UPDATE assinaturas SET estado = 'encerrada', ate = MIN(COALESCE(ate, ?2), ?2)
             WHERE conta = ?1 AND estado != 'encerrada'",
            params![conta, agora],
        )
        .map_err(erro)?;
    if mudou == 0 {
        return Err(format!("{email} não tem assinatura"));
    }
    plataforma::manter(&tx, planos, agora).map_err(erro)?;
    tx.commit().map_err(erro)?;
    Ok(format!("{email}: assinatura encerrada"))
}

/// Libera um nome na hora, de quem quer que seja.
///
/// # Errors
///
/// A frase do erro: nome inválido ou que ninguém tem.
pub fn revogar_nome(caminho: &Path, nome: &str) -> Result<String, String> {
    let nome = NomeDoServidor::ler(nome).map_err(|e| format!("o nome {nome:?} não vale: {e}"))?;
    let banco = abrir(caminho)?;
    let mudou = banco
        .execute(
            "UPDATE nomes SET estado = 'liberado', guardado_ate = NULL
             WHERE nome = ?1 AND estado != 'liberado'",
            params![nome.as_str()],
        )
        .map_err(erro)?;
    if mudou == 0 {
        return Err(format!("ninguém tem o nome {nome}"));
    }
    Ok(format!("nome {nome} liberado"))
}

/// Põe o e-mail na turma beta ([`e_beta_tester`]) **e** dá a isenção do uso
/// justo (os servidores dele na VPS do SEELE ficam sem o teto de tráfego), como
/// na 2.0.2. Dar de novo mantém o número e o `desde`.
///
/// # Errors
///
/// A frase do erro: sem conta.
pub fn conceder_beta(caminho: &Path, email: &str, agora: u64) -> Result<String, String> {
    conceder_beta_com(caminho, email, true, agora)
}

/// [`conceder_beta`], com a isenção escolhida: `conceder --beta
/// --sem-isencao` dá só a turma. Em quem já é da turma, a isenção passa a ser
/// a pedida.
///
/// # Errors
///
/// A frase do erro: sem conta.
pub fn conceder_beta_com(
    caminho: &Path,
    email: &str,
    isento: bool,
    agora: u64,
) -> Result<String, String> {
    let mut banco = abrir(caminho)?;
    let conta = conta_do_email(&banco, email)?;
    let feito = beta::conceder(&mut banco, &conta, isento, agora).map_err(erro)?;
    let isencao = if isento {
        "sem o uso justo de tráfego"
    } else {
        "com o uso justo de tráfego"
    };
    Ok(match feito {
        beta::Concessao::Nova(numero) => {
            format!("{email}: beta tester nº {numero} ({isencao})")
        }
        beta::Concessao::JaEra(numero) => {
            format!("{email} já era beta tester (nº {numero}); agora {isencao}")
        }
    })
}

/// Tira o e-mail da turma beta, e a isenção junto.
///
/// # Errors
///
/// A frase do erro: sem conta, ou a conta não era beta tester.
pub fn revogar_beta(caminho: &Path, email: &str) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let conta = conta_do_email(&banco, email)?;
    let mudou = banco
        .execute("DELETE FROM beta_testers WHERE conta = ?1", params![conta])
        .map_err(erro)?;
    if mudou == 0 {
        return Err(format!("{email} não é beta tester"));
    }
    Ok(format!("{email}: não é mais beta tester"))
}

/// `revogar --beta --convite N`: tira da turma todo mundo que entrou pelo
/// convite nº `convite` (o que vazou), e o cancela.
///
/// # Errors
///
/// A frase do erro.
pub fn revogar_beta_do_convite(caminho: &Path, convite: i64, agora: u64) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let quantos = beta::tirar_do_convite(&banco, convite).map_err(erro)?;
    let existe = beta::cancelar_convite(&banco, convite, agora).map_err(erro)?;
    if !existe {
        return Err(format!("não há convite nº {convite}"));
    }
    beta::registrar(&banco, None, "convite_cancelado", Some(convite), agora).map_err(erro)?;
    Ok(format!(
        "convite nº {convite} cancelado; {quantos} pessoa(s) saíram da turma"
    ))
}

/// `convite criar [--usos N] [--dias N] [--nota TEXTO]`: o link e o código,
/// **uma vez só** (o banco guarda só o resumo).
///
/// # Errors
///
/// A frase do erro: números fora dos limites, convites demais em aberto.
pub fn criar_convite(
    caminho: &Path,
    usos: Option<u32>,
    dias: Option<u32>,
    nota: Option<&str>,
    agora: u64,
) -> Result<String, String> {
    let (usos, dias, nota) = beta::conferir_convite(usos, dias, nota)?;
    let banco = abrir(caminho)?;
    let novo = beta::criar_convite(&banco, usos, dias, nota.as_deref(), None, agora).map_err(
        |e| match e {
            beta::ErroAoCriar::Demais => format!(
                "já há {} convites em aberto; cancele algum antes",
                beta::EM_ABERTO_MAX
            ),
            beta::ErroAoCriar::Acaso => "o gerador do sistema falhou".to_owned(),
            beta::ErroAoCriar::Banco(e) => e.to_string(),
        },
    )?;
    beta::registrar(&banco, None, "convite_criado", Some(novo.numero), agora).map_err(erro)?;
    Ok(format!(
        "convite nº {} ({usos} uso(s), {})\n\n  {}\n\n  código: {}\n\n\
         O código só aparece agora: o banco guarda só o resumo.",
        novo.numero,
        prazo(Some(novo.vale_ate)),
        novo.link(),
        novo.codigo,
    ))
}

/// `convite listar`: os convites (sem o código, que o banco não tem) e a
/// turma.
///
/// # Errors
///
/// A frase do erro.
pub fn listar_convites(caminho: &Path, agora: u64) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let teto = beta::teto(&banco).map_err(erro)?;
    let mut saida = String::from("convites:\n");
    for convite in beta::convites(&banco, agora).map_err(erro)? {
        let campo = |nome: &str| convite.get(nome).cloned().unwrap_or_default();
        saida.push_str(&format!(
            "  nº {}  {}  {}/{} uso(s)  {} entraram  até {}{}\n",
            campo("numero"),
            campo("estado").as_str().unwrap_or(""),
            campo("usos"),
            campo("usos_max"),
            campo("entraram"),
            data_brasilia(campo("vale_ate").as_u64().unwrap_or(0)),
            campo("nota")
                .as_str()
                .map(|nota| format!("  «{nota}»"))
                .unwrap_or_default(),
        ));
    }
    let na_turma: u32 = banco
        .query_row("SELECT COUNT(*) FROM beta_testers", [], |linha| {
            linha.get(0)
        })
        .map_err(erro)?;
    saida.push_str(&format!("turma: {na_turma} de {teto}\n"));
    Ok(saida)
}

/// `convite cancelar --numero N`.
///
/// # Errors
///
/// A frase do erro: o convite não existe.
pub fn cancelar_convite(caminho: &Path, numero: i64, agora: u64) -> Result<String, String> {
    let banco = abrir(caminho)?;
    if !beta::cancelar_convite(&banco, numero, agora).map_err(erro)? {
        return Err(format!("não há convite nº {numero}"));
    }
    beta::registrar(&banco, None, "convite_cancelado", Some(numero), agora).map_err(erro)?;
    Ok(format!(
        "convite nº {numero} cancelado (quem já entrou continua na turma;          para tirar todos: revogar --beta --convite {numero})"
    ))
}

/// `beta-teto [N]`: mostra ou muda o teto da turma.
///
/// # Errors
///
/// A frase do erro: teto fora de 1 a [`beta::TETO_MAXIMO`].
pub fn teto_da_turma(caminho: &Path, novo: Option<u32>, agora: u64) -> Result<String, String> {
    let banco = abrir(caminho)?;
    if let Some(novo) = novo {
        if !(1..=beta::TETO_MAXIMO).contains(&novo) {
            return Err(format!("o teto vai de 1 a {}", beta::TETO_MAXIMO));
        }
        beta::definir_teto(&banco, novo).map_err(erro)?;
        beta::registrar(&banco, None, "teto", Some(i64::from(novo)), agora).map_err(erro)?;
    }
    let teto = beta::teto(&banco).map_err(erro)?;
    let na_turma: u32 = banco
        .query_row("SELECT COUNT(*) FROM beta_testers", [], |linha| {
            linha.get(0)
        })
        .map_err(erro)?;
    Ok(format!("teto da turma: {teto} ({na_turma} na turma)"))
}

/// `admin conceder --email E`: a conta passa a ver a Administração no painel
/// (com a chave `--admin-no-painel` ligada no serviço).
///
/// # Errors
///
/// A frase do erro: sem conta.
pub fn conceder_admin(caminho: &Path, email: &str, agora: u64) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let conta = conta_do_email(&banco, email)?;
    let nova = banco
        .execute(
            "INSERT OR IGNORE INTO administradores (conta, desde) VALUES (?1, ?2)",
            params![conta, agora],
        )
        .map_err(erro)?;
    Ok(if nova == 0 {
        format!("{email} já administrava")
    } else {
        format!("{email}: administra pelo painel")
    })
}

/// `admin revogar --email E`.
///
/// # Errors
///
/// A frase do erro: sem conta, ou a conta não administrava.
pub fn revogar_admin(caminho: &Path, email: &str) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let conta = conta_do_email(&banco, email)?;
    let mudou = banco
        .execute(
            "DELETE FROM administradores WHERE conta = ?1",
            params![conta],
        )
        .map_err(erro)?;
    if mudou == 0 {
        return Err(format!("{email} não administrava"));
    }
    // A elevação que houver cai junto.
    banco
        .execute(
            "UPDATE sessoes SET elevada_ate = NULL WHERE chave_publica = ?1",
            params![conta],
        )
        .map_err(erro)?;
    Ok(format!("{email}: não administra mais"))
}

/// `admin listar`.
///
/// # Errors
///
/// A frase do erro.
pub fn listar_admins(caminho: &Path) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let mut consulta = banco
        .prepare(
            "SELECT c.email, a.desde FROM administradores a
             JOIN contas c ON c.chave_publica = a.conta ORDER BY c.email_norm",
        )
        .map_err(erro)?;
    let linhas = consulta
        .query_map([], |linha| {
            Ok((linha.get::<_, String>(0)?, linha.get::<_, u64>(1)?))
        })
        .map_err(erro)?;
    let mut saida = String::from("administradores:\n");
    for linha in linhas {
        let (email, desde) = linha.map_err(erro)?;
        saida.push_str(&format!("  {email}  desde {}\n", data_brasilia(desde)));
    }
    Ok(saida)
}

/// As assinaturas, os nomes e os beta testers, de todas as contas ou de um
/// e-mail.
///
/// # Errors
///
/// A frase do erro.
pub fn listar(caminho: &Path, email: Option<&str>) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let filtro = match email {
        Some(email) => Some(conta_do_email(&banco, email)?),
        None => None,
    };
    let mut saida = String::from("assinaturas:\n");
    {
        let mut consulta = banco
            .prepare(
                "SELECT c.email, a.plano, a.estado, a.origem, a.ate, a.carencia_ate
                 FROM assinaturas a JOIN contas c ON c.chave_publica = a.conta
                 WHERE a.estado != 'encerrada' AND (?1 IS NULL OR a.conta = ?1)
                 ORDER BY c.email_norm, a.id",
            )
            .map_err(erro)?;
        let linhas = consulta
            .query_map(params![filtro], |linha| {
                Ok((
                    linha.get::<_, String>(0)?,
                    linha.get::<_, String>(1)?,
                    linha.get::<_, String>(2)?,
                    linha.get::<_, String>(3)?,
                    linha.get::<_, Option<u64>>(4)?,
                    linha.get::<_, Option<u64>>(5)?,
                ))
            })
            .map_err(erro)?;
        for linha in linhas {
            let (email, plano, estado, origem, ate, carencia_ate) = linha.map_err(erro)?;
            saida.push_str(&format!(
                "  {email}  {plano}  {estado}  ({origem})  {}",
                prazo(ate)
            ));
            if let Some(carencia_ate) = carencia_ate {
                saida.push_str(&format!("  carência até {}", data_brasilia(carencia_ate)));
            }
            saida.push('\n');
        }
    }
    saida.push_str("beta testers:\n");
    {
        let mut consulta = banco
            .prepare(
                "SELECT c.email, b.desde, b.numero, b.origem, b.convite, b.isento_uso_justo
                 FROM beta_testers b JOIN contas c ON c.chave_publica = b.conta
                 WHERE (?1 IS NULL OR b.conta = ?1)
                 ORDER BY b.numero",
            )
            .map_err(erro)?;
        let linhas = consulta
            .query_map(params![filtro], |linha| {
                Ok((
                    linha.get::<_, String>(0)?,
                    linha.get::<_, u64>(1)?,
                    linha.get::<_, Option<i64>>(2)?,
                    linha.get::<_, String>(3)?,
                    linha.get::<_, Option<i64>>(4)?,
                    linha.get::<_, bool>(5)?,
                ))
            })
            .map_err(erro)?;
        for linha in linhas {
            let (email, desde, numero, origem, convite, isento) = linha.map_err(erro)?;
            saida.push_str(&format!(
                "  nº {}  {email}  desde {}  ({}){}\n",
                numero.map_or_else(|| "?".to_owned(), |n| n.to_string()),
                data_brasilia(desde),
                convite.map_or(origem, |n| format!("convite nº {n}")),
                if isento { "  isento do uso justo" } else { "" },
            ));
        }
    }
    saida.push_str("nomes:\n");
    let mut consulta = banco
        .prepare(
            "SELECT n.nome, c.email, n.codigo_do_servidor, n.origem, n.estado, n.vale_ate,
                    n.guardado_ate
             FROM nomes n JOIN contas c ON c.chave_publica = n.conta
             WHERE n.estado != 'liberado' AND (?1 IS NULL OR n.conta = ?1)
             ORDER BY n.nome",
        )
        .map_err(erro)?;
    let linhas = consulta
        .query_map(params![filtro], |linha| {
            Ok((
                linha.get::<_, String>(0)?,
                linha.get::<_, String>(1)?,
                linha.get::<_, String>(2)?,
                linha.get::<_, String>(3)?,
                linha.get::<_, String>(4)?,
                linha.get::<_, Option<u64>>(5)?,
                linha.get::<_, Option<u64>>(6)?,
            ))
        })
        .map_err(erro)?;
    for linha in linhas {
        let (nome, email, codigo, origem, estado, vale_ate, guardado_ate) = linha.map_err(erro)?;
        saida.push_str(&format!(
            "  {nome} → {codigo}  {email}  {estado}  ({origem})"
        ));
        if vale_ate.is_some() {
            saida.push_str(&format!("  {}", prazo(vale_ate)));
        }
        if let Some(guardado_ate) = guardado_ate {
            saida.push_str(&format!("  guardado até {}", data_brasilia(guardado_ate)));
        }
        saida.push('\n');
    }
    Ok(saida)
}
