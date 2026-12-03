//! Os limites de tentativa: um contador por chave (`ip:…`, `conta:…`) numa
//! janela fixa, no banco — um reinício do processo não zera ninguém.

use std::net::IpAddr;

use rusqlite::{params, Connection, OptionalExtension as _};

/// A contagem atual da chave, ou zero se a janela dela já passou.
pub(crate) fn contagem(
    conexao: &Connection,
    chave: &str,
    agora: u64,
    janela: u64,
) -> rusqlite::Result<u32> {
    let linha: Option<(u64, u32)> = conexao
        .query_row(
            "SELECT inicio, contagem FROM tentativas WHERE chave = ?1",
            params![chave],
            |linha| Ok((linha.get(0)?, linha.get(1)?)),
        )
        .optional()?;
    Ok(match linha {
        Some((inicio, contagem)) if agora < inicio.saturating_add(janela) => contagem,
        _ => 0,
    })
}

/// Soma um à chave (abrindo uma janela nova se a anterior já passou) e devolve
/// a contagem nova.
pub(crate) fn somar(
    conexao: &Connection,
    chave: &str,
    agora: u64,
    janela: u64,
) -> rusqlite::Result<u32> {
    let atual = contagem(conexao, chave, agora, janela)?;
    if atual == 0 {
        conexao.execute(
            "INSERT INTO tentativas (chave, inicio, contagem) VALUES (?1, ?2, 1)
             ON CONFLICT(chave) DO UPDATE SET inicio = ?2, contagem = 1",
            params![chave, agora],
        )?;
        Ok(1)
    } else {
        conexao.execute(
            "UPDATE tentativas SET contagem = contagem + 1 WHERE chave = ?1",
            params![chave],
        )?;
        Ok(atual.saturating_add(1))
    }
}

/// Soma um e diz se ainda cabe em `maximo`.
pub(crate) fn cabe(
    conexao: &Connection,
    chave: &str,
    agora: u64,
    janela: u64,
    maximo: u32,
) -> rusqlite::Result<bool> {
    Ok(somar(conexao, chave, agora, janela)? <= maximo)
}

/// A chave de um IP. No IPv6, o /64: um assinante costuma ter um /64 inteiro, e
/// contar por endereço deixaria cada um trocar de endereço a cada pedido.
pub(crate) fn chave_do_ip(categoria: &str, ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => format!("ip:{categoria}:{v4}"),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => format!("ip:{categoria}:{v4}"),
            None => {
                let s = v6.segments();
                format!(
                    "ip:{categoria}:{:x}:{:x}:{:x}:{:x}::/64",
                    s[0], s[1], s[2], s[3]
                )
            }
        },
    }
}

/// Esquece as janelas que já passaram.
pub(crate) fn limpar(conexao: &Connection, agora: u64, janela: u64) -> rusqlite::Result<()> {
    conexao.execute(
        "DELETE FROM tentativas WHERE inicio + ?2 <= ?1",
        params![agora, janela],
    )?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn a_janela_conta_e_depois_zera() {
        let conexao = crate::banco::abrir(std::path::Path::new(":memory:")).unwrap();
        assert!(cabe(&conexao, "k", 100, 10, 2).unwrap());
        assert!(cabe(&conexao, "k", 101, 10, 2).unwrap());
        assert!(!cabe(&conexao, "k", 102, 10, 2).unwrap());
        assert!(cabe(&conexao, "k", 110, 10, 2).unwrap());
    }

    #[test]
    fn o_ipv6_conta_pelo_64() {
        let a: IpAddr = "2001:db8:1:2::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:ffff::9".parse().unwrap();
        assert_eq!(chave_do_ip("x", a), chave_do_ip("x", b));
    }
}
