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
    atualizado_em INTEGER NOT NULL,
    -- A aparência real (2.0.5): o que o `seeled` diz, pela frota. JSON.
    aparencia_atual TEXT,
    -- Os MODs pelo painel (2.0.6): a ordem assinada que espera, e o conjunto
    -- real que o `seeled` diz, pela frota. JSON.
    mods_pendente TEXT,
    mods_atuais TEXT
);
CREATE INDEX IF NOT EXISTS servidores_do_titular ON servidores_na_vps(conta_titular);
-- As imagens da aparência real (2.0.5), pelo SHA-256 dos bytes: a frota as
-- manda, e só o titular de um servidor que as cita as lê. Até 4 MiB cada.
CREATE TABLE IF NOT EXISTS imagens_de_servidor (
    sha256 TEXT PRIMARY KEY,
    tipo TEXT NOT NULL,
    bytes BLOB NOT NULL,
    criado_em INTEGER NOT NULL
);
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
-- A turma beta da 2.0.3 (`beta.rs`). As colunas novas de `beta_testers`
-- entram em `migrar`, para o banco de antes e o novo terem a mesma forma.
-- Os convites: só o resumo do código, nunca o código em claro; a nota some
-- 30 dias depois do convite encerrado.
CREATE TABLE IF NOT EXISTS convites_beta (
    id INTEGER PRIMARY KEY,
    resumo BLOB NOT NULL UNIQUE,
    criado_em INTEGER NOT NULL,
    vale_ate INTEGER NOT NULL,
    usos_max INTEGER NOT NULL,
    usos INTEGER NOT NULL DEFAULT 0,
    esgotado_em INTEGER,
    cancelado_em INTEGER,
    nota TEXT,
    criado_por TEXT REFERENCES contas(chave_publica) ON DELETE SET NULL
);
-- Quem vê a Administração no painel: só a linha de comando escreve aqui.
CREATE TABLE IF NOT EXISTS administradores (
    conta TEXT PRIMARY KEY REFERENCES contas(chave_publica) ON DELETE CASCADE,
    desde INTEGER NOT NULL
);
-- Cada ação de administração, sem e-mail: quem (NULL pela linha de comando),
-- qual e o alvo (nº do convite, nº na turma ou o teto).
CREATE TABLE IF NOT EXISTS registro_admin (
    id INTEGER PRIMARY KEY,
    quando INTEGER NOT NULL,
    quem TEXT REFERENCES contas(chave_publica) ON DELETE SET NULL,
    acao TEXT NOT NULL,
    alvo INTEGER
);
-- Ajustes numéricos que o administrador muda sem recompilar (o teto da turma).
CREATE TABLE IF NOT EXISTS ajustes (
    chave TEXT PRIMARY KEY,
    valor INTEGER NOT NULL
);
-- Os efeitos Premium que o dono mostra (`efeitos.rs`, desde a 2.0.6): o selo
-- no perfil, o brilho e o carimbo nos servidores dele. Sem linha, tudo
-- ligado. A volta é `DROP TABLE efeitos_da_conta` (o binário de antes não a lê).
CREATE TABLE IF NOT EXISTS efeitos_da_conta (
    conta TEXT PRIMARY KEY REFERENCES contas(chave_publica) ON DELETE CASCADE,
    selo INTEGER NOT NULL DEFAULT 1,
    brilho INTEGER NOT NULL DEFAULT 1,
    carimbo INTEGER NOT NULL DEFAULT 1,
    mudado_em INTEGER NOT NULL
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
    migrar_a_turma_beta(conexao)?;
    // A aparência real da 2.0.5. A tabela das imagens nasce pelo `CREATE
    // TABLE IF NOT EXISTS`; a volta é [`VOLTA_DA_APARENCIA_REAL`].
    if !tem_coluna(conexao, "servidores_na_vps", "aparencia_atual")? {
        conexao.execute_batch("ALTER TABLE servidores_na_vps ADD COLUMN aparencia_atual TEXT")?;
    }
    // Os MODs pelo painel da 2.0.6; a volta é
    // `mods_pelo_painel::VOLTA_DOS_MODS_PELO_PAINEL`.
    for coluna in ["mods_pendente", "mods_atuais"] {
        if !tem_coluna(conexao, "servidores_na_vps", coluna)? {
            conexao.execute_batch(&format!(
                "ALTER TABLE servidores_na_vps ADD COLUMN {coluna} TEXT"
            ))?;
        }
    }
    Ok(())
}

/// **A volta da 2.0.5** (a aparência real), para rodar à mão com o serviço
/// parado, se for preciso voltar o banco ao esquema da 2.0.4 e não só o
/// binário: o binário da 2.0.4 ignora a coluna e a tabela, então trocar o
/// binário já basta. Testada em `a_aparencia_real_sobe_e_desce`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const VOLTA_DA_APARENCIA_REAL: &str = "DROP TABLE IF EXISTS imagens_de_servidor;
ALTER TABLE servidores_na_vps DROP COLUMN aparencia_atual;";

/// Se a tabela tem a coluna.
fn tem_coluna(conexao: &Connection, tabela: &str, coluna: &str) -> rusqlite::Result<bool> {
    conexao.query_row(
        "SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
        rusqlite::params![tabela, coluna],
        |linha| linha.get(0),
    )
}

/// A turma beta da 2.0.3: a marca de antes vira «está na turma», e a isenção
/// do uso justo, uma coluna. `isento_uso_justo` nasce em **1** para as linhas
/// que já existem (todas dadas à mão pelo administrador, a do dono incluída:
/// o sentido de antes não muda); o convite grava 0. O número na turma é
/// dado às linhas antigas pela ordem de `desde`. E a sessão ganha a elevação
/// da Administração.
fn migrar_a_turma_beta(conexao: &Connection) -> rusqlite::Result<()> {
    let colunas = [
        ("isento_uso_justo", "INTEGER NOT NULL DEFAULT 1"),
        ("origem", "TEXT NOT NULL DEFAULT 'administrador'"),
        ("convite", "INTEGER"),
        ("numero", "INTEGER"),
        ("agradecimentos", "TEXT"),
    ];
    for (coluna, tipo) in colunas {
        if !tem_coluna(conexao, "beta_testers", coluna)? {
            conexao.execute_batch(&format!(
                "ALTER TABLE beta_testers ADD COLUMN {coluna} {tipo}"
            ))?;
        }
    }
    conexao.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS beta_testers_numero ON beta_testers(numero);
         CREATE INDEX IF NOT EXISTS beta_testers_convite ON beta_testers(convite);",
    )?;
    crate::beta::numerar_as_antigas(conexao)?;
    if !tem_coluna(conexao, "sessoes", "elevada_ate")? {
        conexao.execute_batch("ALTER TABLE sessoes ADD COLUMN elevada_ate INTEGER")?;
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

    /// **A aparência real da 2.0.5 sobe e desce**: um banco da 2.0.4 ganha a
    /// coluna e a tabela sem perder nada; a volta tira as duas e o banco
    /// continua abrindo (e sobe de novo).
    #[test]
    fn a_aparencia_real_sobe_e_desce() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("contas.db");
        {
            // O esquema da 2.0.4: a tabela sem a coluna, e sem a das imagens.
            let velho = Connection::open(&caminho).unwrap();
            velho
                .execute_batch(
                    "CREATE TABLE servidores_na_vps (id TEXT PRIMARY KEY,
                         conta_titular TEXT NOT NULL, codigo_do_servidor TEXT,
                         host_da_frota TEXT NOT NULL, estado TEXT NOT NULL,
                         bancado_por TEXT NOT NULL, aparencia_pendente TEXT,
                         criado_em INTEGER NOT NULL, atualizado_em INTEGER NOT NULL);
                     INSERT INTO servidores_na_vps VALUES ('s', 't', NULL, 'h', 'no_ar',
                         'contribuicoes', '{\"nome\":\"x\"}', 1, 1);",
                )
                .unwrap();
        }
        let tabela = |banco: &Connection| -> bool {
            banco
                .query_row(
                    "SELECT COUNT(*) > 0 FROM sqlite_master WHERE name = 'imagens_de_servidor'",
                    [],
                    |l| l.get(0),
                )
                .unwrap()
        };
        let banco = abrir(&caminho).unwrap();
        assert!(tem_coluna(&banco, "servidores_na_vps", "aparencia_atual").unwrap());
        assert!(tabela(&banco));
        banco
            .execute(
                "UPDATE servidores_na_vps SET aparencia_atual = '{}' WHERE id = 's'",
                [],
            )
            .unwrap();
        banco
            .execute(
                "INSERT INTO imagens_de_servidor VALUES ('h', 'image/png', x'00', 1)",
                [],
            )
            .unwrap();
        // A volta.
        banco.execute_batch(VOLTA_DA_APARENCIA_REAL).unwrap();
        assert!(!tem_coluna(&banco, "servidores_na_vps", "aparencia_atual").unwrap());
        assert!(!tabela(&banco));
        let pendente: String = banco
            .query_row(
                "SELECT aparencia_pendente FROM servidores_na_vps WHERE id = 's'",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(pendente, "{\"nome\":\"x\"}", "a volta não perde o resto");
        drop(banco);
        // E sobe de novo, vazia.
        let banco = abrir(&caminho).unwrap();
        assert!(tem_coluna(&banco, "servidores_na_vps", "aparencia_atual").unwrap());
        assert!(tabela(&banco));
    }

    /// **Os MODs pelo painel (2.0.6) sobem e descem**: um banco da 2.0.5
    /// ganha as duas colunas sem perder nada; a volta tira as duas e o banco
    /// continua abrindo (e sobe de novo).
    #[test]
    fn os_mods_pelo_painel_sobem_e_descem() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("contas.db");
        {
            // O esquema da 2.0.5: com a aparência real, sem os MODs.
            let velho = Connection::open(&caminho).unwrap();
            velho
                .execute_batch(
                    "CREATE TABLE servidores_na_vps (id TEXT PRIMARY KEY,
                         conta_titular TEXT NOT NULL, codigo_do_servidor TEXT,
                         host_da_frota TEXT NOT NULL, estado TEXT NOT NULL,
                         bancado_por TEXT NOT NULL, aparencia_pendente TEXT,
                         criado_em INTEGER NOT NULL, atualizado_em INTEGER NOT NULL,
                         aparencia_atual TEXT);
                     INSERT INTO servidores_na_vps VALUES ('s', 't', NULL, 'h', 'no_ar',
                         'contribuicoes', NULL, 1, 1, '{\"nome\":\"x\"}');",
                )
                .unwrap();
        }
        let banco = abrir(&caminho).unwrap();
        for coluna in ["mods_pendente", "mods_atuais"] {
            assert!(tem_coluna(&banco, "servidores_na_vps", coluna).unwrap());
        }
        banco
            .execute(
                "UPDATE servidores_na_vps SET mods_pendente = '{}', mods_atuais = '{}'",
                [],
            )
            .unwrap();
        // A volta.
        banco
            .execute_batch(crate::mods_pelo_painel::VOLTA_DOS_MODS_PELO_PAINEL)
            .unwrap();
        for coluna in ["mods_pendente", "mods_atuais"] {
            assert!(!tem_coluna(&banco, "servidores_na_vps", coluna).unwrap());
        }
        let atual: String = banco
            .query_row(
                "SELECT aparencia_atual FROM servidores_na_vps WHERE id = 's'",
                [],
                |l| l.get(0),
            )
            .unwrap();
        assert_eq!(atual, "{\"nome\":\"x\"}", "a volta não perde o resto");
        drop(banco);
        // E sobe de novo.
        let banco = abrir(&caminho).unwrap();
        for coluna in ["mods_pendente", "mods_atuais"] {
            assert!(tem_coluna(&banco, "servidores_na_vps", coluna).unwrap());
        }
    }

    /// **A marca da 2.0.2 vira a turma da 2.0.3** sem mudar de sentido: as
    /// linhas de antes ficam isentas do uso justo (a do dono incluída) e
    /// ganham número pela ordem de chegada.
    #[test]
    fn a_marca_beta_de_antes_vira_turma_isenta_e_numerada() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("contas.db");
        {
            let velho = Connection::open(&caminho).unwrap();
            velho
                .execute_batch(
                    "CREATE TABLE contas (chave_publica TEXT PRIMARY KEY, email TEXT NOT NULL,
                         email_norm TEXT NOT NULL UNIQUE, confirmada INTEGER NOT NULL DEFAULT 0,
                         sal TEXT NOT NULL, hash_auth TEXT NOT NULL, cofre TEXT NOT NULL,
                         versao INTEGER NOT NULL DEFAULT 0, criada_em INTEGER NOT NULL);
                     CREATE TABLE sessoes (id TEXT PRIMARY KEY, token_hash BLOB NOT NULL UNIQUE,
                         chave_publica TEXT NOT NULL, nome TEXT NOT NULL,
                         criado_em INTEGER NOT NULL, visto_em INTEGER NOT NULL);
                     CREATE TABLE beta_testers (conta TEXT PRIMARY KEY, desde INTEGER NOT NULL);
                     INSERT INTO contas VALUES ('dono', 'd', 'd', 1, '', '', '', 0, 0);
                     INSERT INTO contas VALUES ('amigo', 'a', 'a', 1, '', '', '', 0, 0);
                     INSERT INTO beta_testers VALUES ('amigo', 200);
                     INSERT INTO beta_testers VALUES ('dono', 100);",
                )
                .unwrap();
        }
        let banco = abrir(&caminho).unwrap();
        let linhas: Vec<(String, i64, bool, String)> = banco
            .prepare(
                "SELECT conta, numero, isento_uso_justo, origem FROM beta_testers ORDER BY numero",
            )
            .unwrap()
            .query_map([], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            linhas,
            vec![
                ("dono".to_owned(), 1, true, "administrador".to_owned()),
                ("amigo".to_owned(), 2, true, "administrador".to_owned()),
            ]
        );
        assert!(tem_coluna(&banco, "sessoes", "elevada_ate").unwrap());
        // De novo: nada muda.
        drop(banco);
        let banco = abrir(&caminho).unwrap();
        let maior: i64 = banco
            .query_row("SELECT MAX(numero) FROM beta_testers", [], |l| l.get(0))
            .unwrap();
        assert_eq!(maior, 2);
    }
}
