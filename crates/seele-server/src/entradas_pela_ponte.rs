//! **«Aceitar entradas por ponte de amigos»**, a opção de quem hospeda
//! (desenho de alcance, decisão 6 e §3; ADR 0074).
//!
//! Quem entra num servidor sem caminho direto pode chegar pelo PC de um amigo
//! dele (a ponte, `seele_core::repasse_de_amigo`), e diz isso ao entrar
//! (`ClientMessage::EntroPelaPonte`, protocolo 14). Ligada, a entrada pela
//! ponte **não pede aceite** a quem hospeda: a pessoa entra e a lista de
//! pessoas a marca («entrou pela ponte de Maria»). Desligada, o servidor recusa
//! a entrada que declara vir pela ponte, com `DisconnectReason::PonteRecusada`,
//! antes de a sessão existir.
//!
//! **Ligada por padrão.** A migração 23 grava a chave ligada em todo banco,
//! novo ou antigo, e a leitura de um banco sem a chave também diz ligada: é a
//! decisão do dono (opção ii do desenho), e o padrão não depende de quem leu
//! antes ou depois da migração.
//!
//! O que a ponte vê (os IPs das duas pontas, o volume) é do amigo de quem
//! entra, e a conversa continua cifrada de ponta a ponta: a opção não é sobre
//! segurança da conversa, e sim sobre quem hospeda querer saber de antemão por
//! onde cada um chega.

use anyhow::Result;
use rusqlite::{params, OptionalExtension};

use crate::persistence::Persistence;

/// A chave da opção na tabela `configuracao`.
pub const CHAVE: &str = "entradas_pela_ponte";

/// O valor da opção ligada.
const ACEITAS: &str = "aceitas";

/// O valor da opção desligada.
const RECUSADAS: &str = "recusadas";

/// Se este servidor aceita entradas pela ponte de amigos. Sem a chave no
/// banco, sim (o padrão).
///
/// # Errors
///
/// O banco que não responde.
pub fn aceitas(persistence: &Persistence) -> Result<bool> {
    let valor: Option<String> = persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![CHAVE],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(valor.as_deref() != Some(RECUSADAS))
}

/// Liga ou desliga a opção. Quem já está dentro pela ponte continua: a opção
/// decide a entrada, e não expulsa ninguém.
///
/// # Errors
///
/// O banco que não responde.
pub fn aceitar(persistence: &mut Persistence, aceitas: bool) -> Result<()> {
    persistence.connection().execute(
        "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![CHAVE, if aceitas { ACEITAS } else { RECUSADAS }],
    )?;
    Ok(())
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]

    use super::*;
    use crate::persistence::Location;

    #[test]
    fn nasce_ligada_desliga_e_liga_de_novo() {
        let mut banco = Persistence::open(&Location::Memory).unwrap();
        assert!(aceitas(&banco).unwrap(), "ligada por padrão");
        let valor: String = banco
            .connection()
            .query_row(
                "SELECT valor FROM configuracao WHERE chave = ?1",
                params![CHAVE],
                |linha| linha.get(0),
            )
            .unwrap();
        assert_eq!(valor, ACEITAS, "a migração 23 grava a chave ligada");
        aceitar(&mut banco, false).unwrap();
        assert!(!aceitas(&banco).unwrap());
        aceitar(&mut banco, true).unwrap();
        assert!(aceitas(&banco).unwrap());
    }

    #[test]
    fn um_banco_sem_a_chave_aceita() {
        let banco = Persistence::open(&Location::Memory).unwrap();
        banco
            .connection()
            .execute("DELETE FROM configuracao WHERE chave = ?1", params![CHAVE])
            .unwrap();
        assert!(aceitas(&banco).unwrap());
    }
}
