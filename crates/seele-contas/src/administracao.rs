//! A concessão manual pelo administrador: `seele-contas conceder | revogar |
//! listar`, rodado na VPS pelo dono, **sem rota HTTP**. Concede e revoga um
//! plano, um nome ou a marca «beta tester» (`--beta`).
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
use crate::{banco, plataforma};

pub use crate::plataforma::e_beta_tester;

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

/// Dá ao e-mail a marca «beta tester» ([`e_beta_tester`]): os servidores
/// dele na VPS do SEELE ficam sem o uso justo de tráfego. Dar de novo não muda
/// nada (fica o `desde` da primeira vez).
///
/// # Errors
///
/// A frase do erro: sem conta.
pub fn conceder_beta(caminho: &Path, email: &str, agora: u64) -> Result<String, String> {
    let banco = abrir(caminho)?;
    let conta = conta_do_email(&banco, email)?;
    let nova = banco
        .execute(
            "INSERT OR IGNORE INTO beta_testers (conta, desde) VALUES (?1, ?2)",
            params![conta, agora],
        )
        .map_err(erro)?;
    Ok(if nova == 0 {
        format!("{email} já era beta tester")
    } else {
        format!("{email}: beta tester (sem o uso justo de tráfego)")
    })
}

/// Tira do e-mail a marca «beta tester».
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
                "SELECT c.email, b.desde
                 FROM beta_testers b JOIN contas c ON c.chave_publica = b.conta
                 WHERE (?1 IS NULL OR b.conta = ?1)
                 ORDER BY c.email_norm",
            )
            .map_err(erro)?;
        let linhas = consulta
            .query_map(params![filtro], |linha| {
                Ok((linha.get::<_, String>(0)?, linha.get::<_, u64>(1)?))
            })
            .map_err(erro)?;
        for linha in linhas {
            let (email, desde) = linha.map_err(erro)?;
            saida.push_str(&format!("  {email}  desde {}\n", data_brasilia(desde)));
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
