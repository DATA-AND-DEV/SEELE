//! O esquema do SQLite. Tudo o que o serviço sabe mora aqui.
//!
//! As chaves estrangeiras com `ON DELETE CASCADE` são o que faz «apagar a conta
//! apaga tudo» valer por construção: a sessão, o item, o token de confirmação
//! saem junto com a linha da conta, sem uma lista à mão que alguém esqueça de
//! atualizar.

use std::path::Path;

use rusqlite::Connection;

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    chave TEXT PRIMARY KEY,
    valor BLOB NOT NULL
);
-- Uma linha por conta. `email` é o texto como a pessoa mandou (vai no e-mail);
-- `email_norm` é o que garante um endereço por conta.
CREATE TABLE IF NOT EXISTS contas (
    chave_publica TEXT PRIMARY KEY,
    email TEXT NOT NULL,
    email_norm TEXT NOT NULL UNIQUE,
    confirmada INTEGER NOT NULL DEFAULT 0,
    sal TEXT NOT NULL,
    hash_auth TEXT NOT NULL,
    cofre TEXT NOT NULL,
    versao INTEGER NOT NULL DEFAULT 0,
    criada_em INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS confirmacoes (
    token_hash BLOB PRIMARY KEY,
    chave_publica TEXT NOT NULL REFERENCES contas(chave_publica) ON DELETE CASCADE,
    expira INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS desafios (
    desafio TEXT PRIMARY KEY,
    expira INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessoes (
    id TEXT PRIMARY KEY,
    token_hash BLOB NOT NULL UNIQUE,
    chave_publica TEXT NOT NULL REFERENCES contas(chave_publica) ON DELETE CASCADE,
    nome TEXT NOT NULL,
    criado_em INTEGER NOT NULL,
    visto_em INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessoes_da_conta ON sessoes(chave_publica);
CREATE TABLE IF NOT EXISTS itens (
    chave_publica TEXT NOT NULL REFERENCES contas(chave_publica) ON DELETE CASCADE,
    id TEXT NOT NULL,
    versao INTEGER NOT NULL,
    apagado INTEGER NOT NULL,
    cifrado TEXT NOT NULL,
    -- O tamanho decodificado de `cifrado`, para a cota da conta.
    bytes INTEGER NOT NULL,
    PRIMARY KEY (chave_publica, id)
);
CREATE INDEX IF NOT EXISTS itens_por_versao ON itens(chave_publica, versao);
CREATE TABLE IF NOT EXISTS tentativas (
    chave TEXT PRIMARY KEY,
    inicio INTEGER NOT NULL,
    contagem INTEGER NOT NULL
);
-- A fila de e-mail: o pedido grava, o entregador manda e apaga. Uma queda no
-- meio não perde a confirmação de ninguém.
CREATE TABLE IF NOT EXISTS correio (
    id INTEGER PRIMARY KEY,
    para TEXT NOT NULL,
    assunto TEXT NOT NULL,
    corpo TEXT NOT NULL,
    tentativas INTEGER NOT NULL DEFAULT 0,
    proxima INTEGER NOT NULL
);
";

/// Abre (ou cria) o banco, com WAL e as chaves estrangeiras ligadas.
pub(crate) fn abrir(caminho: &Path) -> rusqlite::Result<Connection> {
    let conexao = Connection::open(caminho)?;
    conexao.pragma_update(None, "journal_mode", "WAL")?;
    conexao.pragma_update(None, "synchronous", "NORMAL")?;
    conexao.pragma_update(None, "foreign_keys", "ON")?;
    conexao.busy_timeout(std::time::Duration::from_secs(5))?;
    conexao.execute_batch(ESQUEMA)?;
    Ok(conexao)
}
