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
-- O cofre de imagens (desde a 2.0.2): a foto e a capa do perfil completo,
-- cifradas no aparelho com uma chave que o serviço não tem. O `id` é do acaso
-- do cliente (nada derivado do conteúdo); `bytes` é o tamanho de `cifrado`,
-- para a cota. Bancos de antes ganham a tabela aqui mesmo.
CREATE TABLE IF NOT EXISTS imagens (
    chave_publica TEXT NOT NULL REFERENCES contas(chave_publica) ON DELETE CASCADE,
    id TEXT NOT NULL,
    cifrado BLOB NOT NULL,
    bytes INTEGER NOT NULL,
    criada_em INTEGER NOT NULL,
    PRIMARY KEY (chave_publica, id)
);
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
    -- O mesmo corpo em HTML (NULL: só texto). Bancos de antes ganham a
    -- coluna em `abrir`.
    html TEXT,
    tentativas INTEGER NOT NULL DEFAULT 0,
    proxima INTEGER NOT NULL
);

-- ------------------------------------------------------------ a plataforma
-- Os direitos (desenho de hospedagem, nomes e Premium, pedaço B). Nenhuma
-- destas tabelas guarda conteúdo de servidor. As contas são a chave pública em
-- base64url, como em `contas`. Bancos de antes ganham as tabelas aqui mesmo:
-- `CREATE TABLE IF NOT EXISTS` é a migração.

-- Uma assinatura muda de estado só por um aviso da cobrança ou pela concessão
-- do administrador. `ate` é o fim do período (NULL: sem fim); em carência,
-- `carencia_ate` é quando ela vira `encerrada`. A atual de uma conta é a
-- mais nova que não está `encerrada`.
CREATE TABLE IF NOT EXISTS assinaturas (
    id INTEGER PRIMARY KEY,
    conta TEXT NOT NULL REFERENCES contas(chave_publica) ON DELETE CASCADE,
    plano TEXT NOT NULL,
    estado TEXT NOT NULL CHECK (estado IN ('ativa', 'em_carencia', 'encerrada')),
    origem TEXT NOT NULL CHECK (origem IN ('cobranca', 'concessao')),
    desde INTEGER NOT NULL,
    ate INTEGER,
    carencia_ate INTEGER
);
CREATE INDEX IF NOT EXISTS assinaturas_da_conta ON assinaturas(conta, estado);
CREATE TABLE IF NOT EXISTS familias (
    id INTEGER PRIMARY KEY,
    titular TEXT NOT NULL UNIQUE REFERENCES contas(chave_publica) ON DELETE CASCADE,
    criada_em INTEGER NOT NULL
);
-- `convidado` é o código de pessoa (`@XXXX-XXXX-XXXX-XXXX`) ou o e-mail
-- normalizado; `conta` fica vazia até a pessoa aceitar. Uma pessoa está em
-- uma família só.
CREATE TABLE IF NOT EXISTS familia_membros (
    id TEXT PRIMARY KEY,
    familia INTEGER NOT NULL REFERENCES familias(id) ON DELETE CASCADE,
    convidado TEXT NOT NULL,
    conta TEXT REFERENCES contas(chave_publica) ON DELETE CASCADE,
    estado TEXT NOT NULL CHECK (estado IN ('convidado', 'membro')),
    convidado_em INTEGER NOT NULL,
    entrou_em INTEGER,
    UNIQUE (familia, convidado)
);
CREATE UNIQUE INDEX IF NOT EXISTS uma_familia_por_pessoa
    ON familia_membros(conta) WHERE conta IS NOT NULL;
-- `nome` na forma canônica de `seele_proto::nome_do_servidor`; o código na
-- forma de exibição. `vale_ate`: o fim de um nome avulso ou concedido com
-- prazo (NULL: enquanto houver o direito). Um nome `liberado` pode ser
-- reservado de novo, por qualquer um.
CREATE TABLE IF NOT EXISTS nomes (
    nome TEXT PRIMARY KEY,
    conta TEXT NOT NULL REFERENCES contas(chave_publica) ON DELETE CASCADE,
    codigo_do_servidor TEXT NOT NULL,
    origem TEXT NOT NULL CHECK (origem IN ('incluido', 'avulso', 'concessao')),
    estado TEXT NOT NULL CHECK (estado IN ('ativo', 'guardado', 'liberado')),
    guardado_ate INTEGER,
    vale_ate INTEGER,
    criado_em INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS nomes_da_conta ON nomes(conta);
-- Preenchida pela frota (pedaço C), pela rota interna. Sem chave estrangeira
-- para `contas`: o registro é da frota, e um servidor de quem apagou a conta
-- continua na lista dela até dormir (`bancado` falso).
-- `bancado_por`: `assinatura:<chave em base64url>` ou `contribuicoes`.
CREATE TABLE IF NOT EXISTS servidores_na_vps (
    id TEXT PRIMARY KEY,
    conta_titular TEXT NOT NULL,
    codigo_do_servidor TEXT,
    host_da_frota TEXT NOT NULL,
    estado TEXT NOT NULL CHECK (estado IN ('criando', 'no_ar', 'dormindo', 'apagado')),
    bancado_por TEXT NOT NULL,
    aparencia_pendente TEXT,
    criado_em INTEGER NOT NULL,
    atualizado_em INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS servidores_do_titular ON servidores_na_vps(conta_titular);
-- Só a estrutura: ainda não há cobrança. Ativa no período [desde, ate).
CREATE TABLE IF NOT EXISTS contribuicoes (
    id INTEGER PRIMARY KEY,
    servidor TEXT NOT NULL REFERENCES servidores_na_vps(id) ON DELETE CASCADE,
    conta TEXT NOT NULL,
    valor_centavos INTEGER NOT NULL,
    desde INTEGER NOT NULL,
    ate INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS contribuicoes_do_servidor ON contribuicoes(servidor);
-- A marca «beta tester» (desde a 2.0.2): dada e tirada só pelo administrador
-- (`seele-contas conceder --beta`, `revogar --beta`), sem rota pública. Hoje
-- ela tira o uso justo de tráfego dos servidores do titular na VPS do SEELE
-- (a frota a lê pela rota interna) e dá o selo «Premium · Beta tester». Não é
-- um plano e não dá direito nenhum sozinha.
CREATE TABLE IF NOT EXISTS beta_testers (
    conta TEXT PRIMARY KEY REFERENCES contas(chave_publica) ON DELETE CASCADE,
    desde INTEGER NOT NULL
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
    migrar(&conexao)?;
    Ok(conexao)
}

/// O que mudou no esquema depois da primeira versão implantada. O `CREATE
/// TABLE IF NOT EXISTS` não acrescenta coluna a uma tabela que já existe.
fn migrar(conexao: &Connection) -> rusqlite::Result<()> {
    let tem_html: bool = conexao.query_row(
        "SELECT COUNT(*) > 0 FROM pragma_table_info('correio') WHERE name = 'html'",
        [],
        |linha| linha.get(0),
    )?;
    if !tem_html {
        conexao.execute_batch("ALTER TABLE correio ADD COLUMN html TEXT")?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn um_banco_de_antes_ganha_a_coluna_do_html_e_guarda_a_fila() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("contas.db");
        {
            let velho = Connection::open(&caminho).unwrap();
            velho
                .execute_batch(
                    "CREATE TABLE correio (id INTEGER PRIMARY KEY, para TEXT NOT NULL,
                     assunto TEXT NOT NULL, corpo TEXT NOT NULL,
                     tentativas INTEGER NOT NULL DEFAULT 0, proxima INTEGER NOT NULL);
                     INSERT INTO correio (para, assunto, corpo, proxima)
                     VALUES ('a@b.c', 'oi', 'texto', 0);",
                )
                .unwrap();
        }
        let banco = abrir(&caminho).unwrap();
        let (corpo, html): (String, Option<String>) = banco
            .query_row("SELECT corpo, html FROM correio", [], |l| {
                Ok((l.get(0)?, l.get(1)?))
            })
            .unwrap();
        assert_eq!(corpo, "texto");
        assert_eq!(html, None);
        // E ganha as tabelas da plataforma.
        let tabelas: u32 = banco
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN
                 ('assinaturas', 'familias', 'familia_membros', 'nomes',
                  'servidores_na_vps', 'contribuicoes')",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(tabelas, 6);
        // E o cofre de imagens da 2.0.2.
        let imagens: u32 = banco
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'imagens'",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(imagens, 1);
        // De novo: a migração não roda duas vezes.
        drop(banco);
        abrir(&caminho).unwrap();
    }
}
