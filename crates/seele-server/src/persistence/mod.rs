//! PERSISTENCE — persistent state.
//!
//! `specs/04-servidor-seele.md`:
//!
//! > SQLite, single file, WAL on. Tables: `pessoas`, `papeis`, `pessoas_papeis`,
//! > `voice_rooms`, `linhas`, `mensagens`, `banimentos`, `config`, `schema_version`.
//! >
//! > - Migrations embedded in the binary, applied at boot, versioned and
//! >   irreversible.
//! > - Message history with configurable retention (default: unlimited).
//! > - Index on `(linha_id, criado_em)` for cursor pagination.
//! > - Batched message writes with a time flush (~200 ms), so there is no fsync
//! >   per message.
//!
//! # Why a single connection behind a mutex, and not a pool
//!
//! SQLite in WAL mode allows one writer and many readers, and the target is a
//! server of ~50 people on 1 vCPU (`specs/00-visao-geral.md`). A pool would add
//! contention management for a workload that is a few writes a second. What
//! matters far more is not calling `fsync` per message. `specs/04` asks for
//! batched writes with a ~200 ms flush, which arrives with the text channel in
//! M3.3 — the schema and the index it needs are already here.

use anyhow::{Context, Result};
use rusqlite::Connection;
use rusqlite::OptionalExtension;
use seele_proto::ids::PersonId;

pub mod aparencia;
pub mod attachments;
pub mod cargos;
pub mod cego;
pub mod channels;
pub mod importacao;
pub mod instancia;
pub mod messages;
pub mod mods;
pub mod perfis;
pub mod schema;
pub mod subida;
pub mod tema;

/// O banco de um cliente que hospeda, na pasta dele, com o nome de hoje.
///
/// Faz a mudança de nome no caminho: até a 0.7.7 o arquivo se chamava
/// `dogma.db`, e o nome vinha de Evangelion. O `seeled` já usava `seele.db`;
/// eram os dois clientes que não.
///
/// # Por que renomear em vez de só passar a abrir o novo
///
/// Porque o arquivo antigo não guarda só conversa: ele guarda o **certificado
/// TLS do servidor**, na tabela `configuracao`. Abrir um `seele.db` vazio ao
/// lado de um `dogma.db` cheio geraria uma chave nova, e todo mundo que já
/// entrou naquele servidor tomaria o alarme de pino trocado do ADR 0003 — o
/// alarme reservado a ataque, disparando por causa de uma mudança de nome.
///
/// # Os três arquivos, e não um
///
/// O `-wal` e o `-shm` andam com o banco. Renomear só o principal deixaria um
/// diário órfão, e o SQLite abriria o novo nome **sem** ele: o que estivesse no
/// diário e ainda não tivesse sido incorporado sumiria em silêncio. Ou os três
/// vão juntos, ou nenhum vai.
///
/// Não falha: se o novo já existe, ou se o antigo não existe, ou se o sistema
/// recusar a renomeação, devolve o caminho novo do mesmo jeito. Um cliente que
/// não sobe porque não conseguiu trocar um nome é pior que um cliente que sobe
/// com o banco vazio — e o antigo continua no disco, intacto, para quem quiser
/// mover à mão.
#[must_use]
pub fn banco_do_cliente(pasta: &std::path::Path) -> std::path::PathBuf {
    let novo = pasta.join("seele.db");
    let antigo = pasta.join("dogma.db");
    if novo.exists() || !antigo.exists() {
        return novo;
    }
    for sufixo in ["", "-wal", "-shm"] {
        let de = pasta.join(format!("dogma.db{sufixo}"));
        if de.exists() {
            let para = pasta.join(format!("seele.db{sufixo}"));
            if let Err(erro) = std::fs::rename(&de, &para) {
                tracing::warn!(%erro, ?de, ?para, "não deu para renomear o banco");
            }
        }
    }
    novo
}

/// Where the database lives.
#[derive(Debug, Clone)]
pub enum Location {
    /// A file on disk. `specs/04-servidor-seele.md` defaults to
    /// `/var/lib/seeled/seele.db`.
    File(std::path::PathBuf),
    /// Memory only. Tests, and nothing else: a server that forgets everything on
    /// restart fails its own acceptance criterion.
    Memory,
}

/// The persistent store.
pub struct Persistence {
    connection: Connection,
    /// Um contador que anda toda vez que a lista de MODs exigidos muda.
    ///
    /// # Por que ele mora aqui, e não no `Server`
    ///
    /// Quem escreve na tabela de MODs são dois, e nenhum dos dois tem o
    /// `Server` na mão: a janela que hospeda, pelos comandos do Tauri, e o
    /// despachante, que **desabilita sozinho** um MOD que lançou exceção (ADR
    /// 0045, «falha isolada»). O segundo é o caso que obriga: a lista pode
    /// mudar sem ninguém ter clicado em nada.
    ///
    /// O que os dois têm em comum é este banco. Pendurar o aviso aqui é
    /// pendurá-lo no único lugar por onde toda mudança passa — e `enable` e
    /// `disable` são as duas únicas funções que o tocam.
    ///
    /// Um contador, e não a lista: quem acorda vai ao banco perguntar o que
    /// mudou. A alternativa — publicar o conjunto novo — poria a montagem do
    /// anúncio dentro de quem grava, e uma falha ao montar passaria a poder
    /// fazer `disable` falhar.
    mods_mudaram: tokio::sync::watch::Sender<u64>,
}

/// O que «mensagem confirmada» promete sobreviver.
///
/// # Por que isto é uma escolha, e por que ela tem de estar escrita
///
/// R14 da revisão da v15. O código dizia «committed, therefore durable,
/// therefore safe to announce» e configurava `synchronous = NORMAL` — e em
/// WAL/NORMAL uma transação confirmada **pode ser revertida** depois de uma queda
/// de energia ou do sistema operacional. É o comportamento documentado pelo
/// SQLite, e é diferente de cair só o processo.
///
/// `specs/04-servidor-seele.md` pede «reinício não perde mensagem confirmada ao
/// cliente», e «reinício» não distingue as duas coisas. Então a distinção passa a
/// ser de quem hospeda, com o custo dito:
///
/// - [`Self::Normal`] sobrevive à queda **do processo**. É o padrão, e é a
///   mesma troca que o agrupamento de escritas já faz: há uma janela de até 200 ms
///   em que a mensagem foi aceita e não está no disco. Uma queda de energia pode
///   levar as últimas transações;
/// - [`Self::Completa`] sobrevive também a **reinício abrupto da máquina**, ao
///   custo de um `fsync` por lote em vez de um por ponto de verificação.
///
/// **Não se mede o custo aqui.** O que este enum entrega é a escolha e a frase
/// honesta; a medida do `fsync` por lote depende do disco de quem hospeda e é
/// evidência de operação, não de teste de unidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Durabilidade {
    /// Sobrevive à queda do processo. `synchronous = NORMAL`. O padrão.
    #[default]
    Normal,
    /// Sobrevive também a reinício abrupto da máquina. `synchronous = FULL`.
    Completa,
}

impl Durabilidade {
    /// O valor do `PRAGMA synchronous` que esta escolha quer dizer.
    #[must_use]
    pub const fn pragma(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Completa => "FULL",
        }
    }

    /// A frase que quem hospeda lê sobre o que está prometido.
    ///
    /// Aqui e não na casca porque a promessa é desta camada: uma casca que a
    /// escrevesse por conta própria seria uma segunda descrição da mesma
    /// garantia, esperando para discordar.
    #[must_use]
    pub const fn promessa(self) -> &'static str {
        match self {
            Self::Normal => {
                "uma mensagem confirmada sobrevive ao aplicativo fechar ou travar;                  uma queda de energia pode levar os últimos segundos"
            }
            Self::Completa => {
                "uma mensagem confirmada sobrevive também a desligar a máquina na                  tomada, ao custo de uma gravação forçada por lote"
            }
        }
    }
}

/// **O banco foi gravado por uma versão mais nova do SEELE**, e esta não o abre
/// (spec da 0.16, §8).
///
/// O `migrate` aplicava só as migrações acima da versão gravada, e uma versão
/// gravada acima de todas as que este build conhece passava calada: o servidor
/// subia sobre colunas e tabelas que não sabe que existem, e escrevia nelas como
/// se o banco fosse do esquema dele. Quem abre a pasta de uma 0.17 com uma 0.16
/// — um atualizador que voltou, uma cópia trazida de outra máquina — estragaria
/// os dados da mais nova sem nenhum aviso.
///
/// A recusa vem **antes de qualquer escrita**, os pragmas inclusive: o banco
/// fica como estava, para a versão que o gravou abri-lo de novo. O nome é o que
/// a casca lê para dizer «atualize o app» (`FalhaAoHospedar::BancoDoFuturo`); o
/// texto é para o registro e para o terminal do `seeled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "o banco está no esquema {gravado}, e este servidor conhece até o {conhecido}: ele foi \
     gravado por uma versão mais nova do SEELE, e esta não o abre para não estragá-lo"
)]
pub struct BancoDoFuturo {
    /// O maior esquema gravado no banco.
    pub gravado: i64,
    /// O maior esquema que este build conhece.
    pub conhecido: i64,
}

/// O maior esquema que este build sabe aplicar.
#[must_use]
pub fn esquema_conhecido() -> i64 {
    schema::MIGRATIONS
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0)
}

/// O maior esquema gravado num banco, ou zero quando ele não tem a tabela das
/// versões (um banco novo). Só lê.
fn esquema_gravado(connection: &Connection) -> i64 {
    connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0)
}

/// O que se leu do esquema de um arquivo de banco, sem migrar nada.
///
/// **Só [`Self::Ausente`] permite dizer «banco novo».** [`Self::NaoESqlite`] e
/// [`Self::Ilegivel`] nunca viram «pronto» nem «banco novo»: quem pergunta (o
/// `antes_de_hospedar` do app) diz «não verificado» e bloqueia com o detalhe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EsquemaGravado {
    /// O arquivo não existe.
    Ausente,
    /// O maior número da tabela das versões (`schema_version`), lido; zero num
    /// SQLite sem a tabela.
    Gravado(i64),
    /// O arquivo existe, e o cabeçalho não é o de um SQLite (inclusive vazio
    /// ou mais curto que o cabeçalho).
    NaoESqlite,
    /// O arquivo existe e não deu para abrir ou ler: permissão, corrompido,
    /// truncado, travado. O texto é o motivo, para o detalhe da tela.
    Ilegivel(String),
}

/// Os 16 bytes com que todo arquivo SQLite 3 começa.
const CABECALHO_DO_SQLITE: &[u8; 16] = b"SQLite format 3\0";

/// **O esquema gravado num arquivo de banco, sem migrar nada** (pedido do
/// ui-ux para a tela ANTES DE HOSPEDAR, pelo `antes_de_hospedar` do app).
///
/// Confere o cabeçalho, abre o SQLite **só para leitura**
/// (`SQLITE_OPEN_READ_ONLY`, sem criar o arquivo), lê o maior número da tabela
/// das versões e fecha. Nenhum pragma é escrito e nenhuma migração roda: é o
/// que deixa a tela dizer «hospedar converte os dados do esquema 13 para o 19»
/// **antes** de converter. (O esquema deste banco mora na tabela
/// `schema_version`, e não no `PRAGMA user_version`.)
#[must_use]
pub fn esquema_gravado_em(caminho: &std::path::Path) -> EsquemaGravado {
    use std::io::Read as _;
    let mut arquivo = match std::fs::File::open(caminho) {
        Ok(arquivo) => arquivo,
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return EsquemaGravado::Ausente,
        Err(erro) => return EsquemaGravado::Ilegivel(erro.to_string()),
    };
    let mut cabecalho = [0_u8; 16];
    match arquivo.read_exact(&mut cabecalho) {
        Ok(()) if &cabecalho == CABECALHO_DO_SQLITE => {}
        Ok(()) => return EsquemaGravado::NaoESqlite,
        Err(erro) if erro.kind() == std::io::ErrorKind::UnexpectedEof => {
            return EsquemaGravado::NaoESqlite
        }
        Err(erro) => return EsquemaGravado::Ilegivel(erro.to_string()),
    }
    drop(arquivo);
    let connection = match Connection::open_with_flags(
        caminho,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(connection) => connection,
        Err(erro) => return EsquemaGravado::Ilegivel(erro.to_string()),
    };
    let tem_a_tabela = connection.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'",
        [],
        |row| row.get::<_, i64>(0),
    );
    match tem_a_tabela {
        Err(erro) => EsquemaGravado::Ilegivel(erro.to_string()),
        Ok(0) => EsquemaGravado::Gravado(0),
        Ok(_) => match connection.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |row| row.get::<_, i64>(0),
        ) {
            Ok(versao) => EsquemaGravado::Gravado(versao),
            Err(erro) => EsquemaGravado::Ilegivel(erro.to_string()),
        },
    }
}

/// Deixa o banco, e o que fica ao lado dele, legível só por quem o roda.
///
/// O `seele.db` guarda a chave privada do certificado e os convites, e até
/// aqui nascia com o `umask` de quem rodava o servidor: `0644` no caso comum,
/// legível por qualquer conta da máquina.
///
/// - **A pasta de dados**, quando é este crate que a cria, nasce `0700`. Uma
///   pasta que já existe não é tocada: pode ser de outra coisa.
/// - **O banco** é criado `0600` antes de o SQLite o abrir, e o `-wal` e o
///   `-shm` herdam o modo dele (o SQLite os cria com as permissões do banco).
/// - **Um banco que já existia mais aberto** é corrigido aqui, com os dois ao
///   lado. Se a correção falha (o arquivo é de outra conta), o servidor sobe e
///   **diz**: o banco continua legível por quem não devia.
#[cfg(unix)]
fn fechar_para_o_dono(banco: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};

    if let Some(pasta) = banco.parent().filter(|p| !p.as_os_str().is_empty()) {
        if !pasta.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(pasta)?;
        }
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(banco)
    {
        Ok(_) => {}
        Err(erro) if erro.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(erro) => return Err(erro),
    }
    for sufixo in ["", "-wal", "-shm"] {
        let mut nome = banco.as_os_str().to_owned();
        nome.push(sufixo);
        let arquivo = std::path::PathBuf::from(nome);
        let Ok(dados) = std::fs::metadata(&arquivo) else {
            continue;
        };
        let modo = dados.permissions().mode() & 0o777;
        if modo & 0o077 == 0 {
            continue;
        }
        match std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o600)) {
            Ok(()) => tracing::info!(
                arquivo = %arquivo.display(),
                antes = format_args!("{modo:o}"),
                "o banco estava legível por outras contas; fechado para 600"
            ),
            Err(erro) => tracing::warn!(
                arquivo = %arquivo.display(),
                modo = format_args!("{modo:o}"),
                %erro,
                "o banco está legível por outras contas e não consegui fechá-lo: ele guarda a \
                 chave do certificado e os convites"
            ),
        }
    }
    Ok(())
}

/// No Windows não há modo de arquivo a restringir: vale a ACL do perfil de
/// quem roda, que a pasta de dados herda.
#[cfg(not(unix))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "a mesma assinatura da versão Unix, que falha de verdade"
)]
fn fechar_para_o_dono(_banco: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

impl Persistence {
    /// Opens the database and brings the schema up to date.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be opened, the pragmas cannot be set, or a
    /// migration fails.
    pub fn open(location: &Location) -> Result<Self> {
        Self::abrir_com(location, Durabilidade::default())
    }

    /// O mesmo, dizendo o que «confirmada» promete. R14.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be opened, the pragmas cannot be set, or a
    /// migration fails.
    pub fn abrir_com(location: &Location, durabilidade: Durabilidade) -> Result<Self> {
        let connection = match location {
            Location::File(path) => {
                fechar_para_o_dono(path)
                    .with_context(|| format!("could not prepare {}", path.display()))?;
                Connection::open(path)
                    .with_context(|| format!("could not open {}", path.display()))?
            }
            Location::Memory => Connection::open_in_memory()?,
        };

        // **Um banco do futuro é recusado aqui, antes de qualquer escrita** —
        // os pragmas e o `migrate` inclusive. Ver [`BancoDoFuturo`].
        let gravado = esquema_gravado(&connection);
        let conhecido = esquema_conhecido();
        if gravado > conhecido {
            return Err(BancoDoFuturo { gravado, conhecido }.into());
        }

        // WAL, per specs/04. Readers do not block the writer, and a crash leaves
        // a recoverable log rather than a truncated file.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", durabilidade.pragma())?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        // Without this a second writer fails instantly instead of waiting.
        connection.busy_timeout(std::time::Duration::from_secs(5))?;

        let mut persistence = Self {
            connection,
            mods_mudaram: tokio::sync::watch::Sender::new(0),
        };
        persistence.migrate()?;
        Ok(persistence)
    }

    /// Borrows the connection.
    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Onde uma sessão fica sabendo que a lista de MODs exigidos mudou.
    ///
    /// O valor é um contador sem significado próprio: o que importa é que ele
    /// andou. Quem acorda relê a tabela e compara com o conjunto que aceitou.
    ///
    /// Existe porque um aceite vale para **o conjunto que foi lido**, e quem
    /// está dentro leu o de antes — ver
    /// [`seele_proto::control::DisconnectReason::ModsMudaram`].
    #[must_use]
    pub fn mods_mudaram(&self) -> tokio::sync::watch::Receiver<u64> {
        self.mods_mudaram.subscribe()
    }

    /// Avisa quem espera que a lista de MODs exigidos mudou.
    ///
    /// `pub(crate)` e chamada por exatamente duas funções — `mods::enable` e
    /// `mods::disable` —, porque um aviso que qualquer um pudesse dar seria um
    /// aviso que ninguém consegue confiar.
    pub(crate) fn anotar_mudanca_nos_mods(&self) {
        self.mods_mudaram.send_modify(|quantas| {
            *quantas = quantas.saturating_add(1);
        });
    }

    /// Borrows the connection mutably, for a transaction.
    pub(crate) fn connection_mut(&mut self) -> &mut Connection {
        &mut self.connection
    }

    /// The schema version currently on disk.
    ///
    /// # Errors
    ///
    /// Fails if the version table cannot be read.
    pub fn schema_version(&self) -> Result<i64> {
        Ok(esquema_gravado(&self.connection))
    }

    /// Applies every migration above the current version.
    ///
    /// Each runs in its own transaction, so a failure leaves the database at the
    /// last version that fully succeeded rather than half-way through one.
    fn migrate(&mut self) -> Result<()> {
        self.connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_version (
                 version    INTEGER PRIMARY KEY,
                 applied_at INTEGER NOT NULL
             ) STRICT;",
        )?;

        let current = self.schema_version()?;
        for migration in schema::MIGRATIONS {
            if migration.version <= current {
                continue;
            }
            let transaction = self.connection.transaction()?;
            transaction
                .execute_batch(migration.sql)
                .with_context(|| format!("migration {} failed", migration.version))?;
            if migration.version == 19 {
                crate::permissions::migrar_tags(&transaction)?;
            }
            transaction.execute(
                "INSERT INTO schema_version (version, applied_at) VALUES (?1, ?2)",
                rusqlite::params![migration.version, now_seconds()],
            )?;
            transaction.commit()?;
            tracing::info!(
                version = migration.version,
                description = migration.description,
                "migration applied"
            );
        }
        Ok(())
    }
}

/// Seconds since the Unix epoch.
///
/// One helper rather than a call at each site, so every timestamp in the
/// database means the same thing.
#[must_use]
pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// A imagem de perfil de uma pessoa, ou `None` quando ela não tem.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn icone_da_pessoa(persistence: &Persistence, person: PersonId) -> Result<Option<Vec<u8>>> {
    let guardado: Option<Option<Vec<u8>>> = persistence
        .connection()
        .query_row(
            "SELECT icon FROM people WHERE id = ?1",
            rusqlite::params![person.get() as i64],
            |linha| linha.get(0),
        )
        .optional()?;
    // Zero byte é ausência, e não uma imagem vazia — a mesma leitura que
    // `aparencia::icone` faz do ícone do servidor, e pelo mesmo motivo: um
    // `BLOB` de tamanho zero não é um PNG, então guardá-lo como se fosse um
    // seria guardar uma figura que nenhum lado consegue desenhar.
    Ok(guardado.flatten().filter(|bytes| !bytes.is_empty()))
}

/// Grava a imagem de perfil de alguém. `None` a tira.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn definir_icone_da_pessoa(
    persistence: &Persistence,
    person: PersonId,
    icone: Option<&[u8]>,
) -> Result<()> {
    persistence.connection().execute(
        "UPDATE people SET icon = ?1 WHERE id = ?2",
        rusqlite::params![icone, person.get() as i64],
    )?;
    Ok(())
}

/// Todas as imagens de perfil que existem, por pessoa.
///
/// Lida de uma vez ao abrir a sessão, e não uma consulta por pessoa: o roster
/// chega inteiro num instante só, e uma consulta por linha é o padrão que
/// transforma uma sala de vinte em vinte idas ao banco.
///
/// **Só quem tem.** Uma pessoa sem imagem não aparece no resultado, e o quadro
/// dela não é mandado — quem não tem imagem não custa nada a quem entra.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn icones_das_pessoas(persistence: &Persistence) -> Result<Vec<(PersonId, Vec<u8>)>> {
    let mut consulta = persistence
        .connection()
        .prepare("SELECT id, icon FROM people WHERE icon IS NOT NULL")?;
    let mut linhas = consulta.query([])?;
    let mut achados = Vec::new();
    while let Some(linha) = linhas.next()? {
        let id: i64 = linha.get(0)?;
        let bytes: Vec<u8> = linha.get(1)?;
        if bytes.is_empty() {
            continue;
        }
        achados.push((PersonId(id as u64), bytes));
    }
    Ok(achados)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um banco num arquivo, com a tabela das versões dizendo `esquema` e uma
    /// tabela que nenhum build desta linha conhece. Numa pasta própria.
    fn banco_no_esquema(nome: &str, esquema: i64) -> std::path::PathBuf {
        static VEZ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let pasta = std::env::temp_dir().join(format!(
            "seele-esquema-{nome}-{}-{}",
            std::process::id(),
            VEZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).expect("pasta");
        let arquivo = pasta.join("seele.db");
        let conexao = Connection::open(&arquivo).expect("criar");
        conexao
            .execute_batch(
                "CREATE TABLE schema_version (
                     version    INTEGER PRIMARY KEY,
                     applied_at INTEGER NOT NULL
                 ) STRICT;
                 CREATE TABLE de_outra_versao (coisa INTEGER);",
            )
            .expect("as tabelas");
        conexao
            .execute(
                "INSERT INTO schema_version (version, applied_at) VALUES (?1, 0)",
                [esquema],
            )
            .expect("a versão");
        arquivo
    }

    /// **Um banco do futuro é recusado pelo nome, e fica como estava** (spec da
    /// 0.16, §8). Gravado por uma versão que conhece um esquema a mais que este
    /// build: abrir devolve [`BancoDoFuturo`], o arquivo tem os mesmos bytes de
    /// antes, e nenhuma tabela deste build entrou nele.
    #[test]
    fn um_banco_do_futuro_e_recusado_sem_ser_tocado() {
        let conhecido = esquema_conhecido();
        let arquivo = banco_no_esquema("futuro", conhecido + 1);
        let antes = std::fs::read(&arquivo).expect("ler");

        let Err(erro) = Persistence::open(&Location::File(arquivo.clone())) else {
            panic!("abriu um banco gravado por uma versão mais nova, e escreveria nele");
        };
        assert_eq!(
            erro.downcast_ref::<BancoDoFuturo>(),
            Some(&BancoDoFuturo {
                gravado: conhecido + 1,
                conhecido,
            }),
            "a recusa não tem o nome que a casca lê: {erro:#}"
        );
        assert_eq!(
            std::fs::read(&arquivo).expect("ler de novo"),
            antes,
            "o banco recusado foi tocado"
        );
        let tabelas: i64 = Connection::open(&arquivo)
            .expect("abrir para olhar")
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'mods'",
                [],
                |linha| linha.get(0),
            )
            .expect("contar");
        assert_eq!(
            tabelas, 0,
            "uma tabela deste build entrou no banco recusado"
        );
    }

    /// O controle da recusa: o banco no esquema que este build conhece abre. Sem
    /// ele, um `>=` no lugar do `>` recusaria todo banco já migrado.
    #[test]
    fn um_banco_no_esquema_deste_build_abre() {
        let arquivo = banco_no_esquema("deste", esquema_conhecido());
        Persistence::open(&Location::File(arquivo)).expect("o banco deste build não abriu");
    }

    fn memory() -> Persistence {
        Persistence::open(&Location::Memory).expect("in-memory database")
    }

    /// **A escolha de durabilidade chega ao pragma.** R14.
    ///
    /// Um enum que não mexesse no `PRAGMA synchronous` seria um interruptor
    /// decorativo, e a frase de [`Durabilidade::promessa`] passaria a prometer o
    /// que o banco não faz — que é pior que não ter a escolha.
    #[test]
    fn a_escolha_de_durabilidade_chega_ao_banco() {
        for (escolha, esperado) in [
            // `1` é NORMAL e `2` é FULL, como o SQLite os devolve.
            (Durabilidade::Normal, 1_i64),
            (Durabilidade::Completa, 2_i64),
        ] {
            let banco = Persistence::abrir_com(&Location::Memory, escolha).expect("abrir");
            let lido: i64 = banco
                .connection()
                .query_row("PRAGMA synchronous", [], |row| row.get(0))
                .expect("ler o pragma");
            assert_eq!(
                lido, esperado,
                "a escolha {escolha:?} não chegou ao banco: a promessa de \
                 `Durabilidade::promessa` passa a descrever outra coisa"
            );
        }
    }

    /// E o padrão é o que sobrevive à queda do **processo**, não da energia.
    ///
    /// Preso por escrito porque é a frase que o produto diz a quem hospeda. Se
    /// alguém trocar o padrão, é aqui que a conversa acontece.
    #[test]
    fn o_padrao_sobrevive_ao_processo_e_nao_a_tomada() {
        assert_eq!(Durabilidade::default(), Durabilidade::Normal);
        assert_eq!(Durabilidade::Normal.pragma(), "NORMAL");
        assert!(
            Durabilidade::Normal.promessa().contains("energia"),
            "a promessa do padrão deixou de dizer o que ele **não** cobre"
        );
        assert!(
            Durabilidade::Completa.promessa().contains("tomada"),
            "a promessa do modo completo deixou de dizer o que ele cobre a mais"
        );
    }

    #[test]
    fn a_fresh_database_reaches_the_latest_version() {
        let persistence = memory();
        let expected = schema::MIGRATIONS
            .last()
            .map_or(0, |migration| migration.version);
        assert_eq!(persistence.schema_version().unwrap(), expected);
    }

    #[test]
    fn migrating_twice_is_a_no_op() {
        // The boot path runs this every start. A second run must not fail and
        // must not apply anything again.
        let path = tempfile::tempdir().unwrap();
        let file = Location::File(path.path().join("dogma.db"));

        let first = Persistence::open(&file).unwrap();
        let version = first.schema_version().unwrap();
        drop(first);

        let second = Persistence::open(&file).unwrap();
        assert_eq!(second.schema_version().unwrap(), version);
    }

    #[test]
    fn the_four_default_roles_exist() {
        // specs/04-servidor-seele.md: Comandante, Operador, Pessoa, Observador.
        let persistence = memory();
        let mut statement = persistence
            .connection()
            .prepare("SELECT name FROM roles ORDER BY id")
            .unwrap();
        let names: Vec<String> = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        // Desde a migração 18 (ADR 0064) há também o `@everyone`, no id 0 e
        // vazio — a base que todo mundo tem sem ninguém atribuir.
        assert_eq!(
            names,
            vec!["@everyone", "Commander", "Operator", "Person", "Observer"]
        );
    }

    #[test]
    fn an_observer_cannot_speak_and_a_person_can() {
        // The role definitions are data, so they deserve the same scrutiny as
        // code. specs/04 gives Observador "só ouvir e ler".
        let persistence = memory();
        let permissions = |name: &str| -> String {
            persistence
                .connection()
                .query_row(
                    "SELECT permissions FROM roles WHERE name = ?1",
                    [name],
                    |row| row.get(0),
                )
                .unwrap()
        };
        assert!(permissions("Person").contains("Speak"));
        assert!(!permissions("Observer").contains("Speak"));
        assert!(permissions("Observer").contains("ReadChannel"));
        assert!(!permissions("Observer").contains("WriteChannel"));
    }

    #[test]
    fn the_three_roles_that_may_speak_may_also_attach_and_the_observer_is_denied() {
        // ADR 0027 puts `AttachFile` on Commander, Operator and Person, and
        // denies it on Observer **explicitly**. The difference between denying
        // and omitting is the whole of "negadas vencem concedidas": an omission
        // does nothing when the same person also holds Person.
        let persistence = memory();
        let column = |role: &str, column: &str| -> String {
            persistence
                .connection()
                .query_row(
                    &format!("SELECT {column} FROM roles WHERE name = ?1"),
                    [role],
                    |row| row.get(0),
                )
                .unwrap()
        };
        for role in ["Commander", "Operator", "Person"] {
            assert!(
                column(role, "permissions").contains("AttachFile"),
                "{role} may write and may not attach"
            );
        }
        assert!(!column("Observer", "permissions").contains("AttachFile"));
        assert!(
            column("Observer", "denials").contains("AttachFile"),
            "the Observer is merely missing the permission, so holding Person \
             alongside would grant it back"
        );
    }

    #[test]
    fn a_server_that_predates_attachments_gets_the_permission_at_the_next_boot() {
        // The upgrade path, which is the case that matters: the roles are JSON
        // inside a column, so the thirteenth variant is free in the code and
        // costs a migration in the database. Without this, nobody on a server
        // that already exists could ever send a file.
        let directory = tempfile::tempdir().unwrap();
        let file = Location::File(directory.path().join("dogma.db"));

        {
            let persistence = Persistence::open(&file).unwrap();
            // Rewind to exactly what migration 1 left behind, and forget that
            // migration 3 ever ran.
            //
            // `>= 3`, and not `= 3`, and this cost a green test once. `migrate`
            // asks the database for its version with `MAX(version)` and skips
            // everything at or below it, so deleting the row for 3 while 4 sits
            // beside it rewinds nothing at all: the maximum is still 4 and
            // migration 3 is skipped exactly as before. The rewind has to forget
            // **every** version above the one being replayed, or this test goes
            // on passing by never running the thing it is about.
            //
            // Found when migration 4 landed (ADR 0030). Every migration after 3
            // has to drop its own tables here too, for the same reason
            // `attachments` is dropped: the replay re-runs their `CREATE TABLE`.
            persistence
                .connection()
                .execute_batch(
                    "UPDATE roles SET permissions = replace(permissions, ',\"AttachFile\"', ''),
                                      denials     = replace(denials,     ',\"AttachFile\"', '');
                     DELETE FROM schema_version WHERE version >= 3;

                     -- A migração 25 (a importação, ADR 0077), pela regra de
                     -- baixo: os cinco índices parciais e as cinco colunas
                     -- de origem saem, senão o replay para com «duplicate
                     -- column name». Os índices antes das colunas, que o
                     -- SQLite não larga coluna indexada.
                     DROP INDEX roles_por_origem;
                     DROP INDEX channels_por_origem;
                     DROP INDEX voice_rooms_por_origem;
                     DROP INDEX people_por_origem;
                     DROP INDEX messages_por_origem;
                     ALTER TABLE roles DROP COLUMN origem;
                     ALTER TABLE channels DROP COLUMN origem;
                     ALTER TABLE voice_rooms DROP COLUMN origem;
                     ALTER TABLE people DROP COLUMN importada_de;
                     ALTER TABLE messages DROP COLUMN origem;

                     -- A migração 23 (a opção da ponte, ADR 0074), pela regra
                     -- de baixo: ela só grava uma linha na `configuracao`, que
                     -- é da 2 e fica. O `OR IGNORE` do replay a aceitaria de
                     -- volta, mas a rebobinagem deixa o banco como a 22 o via.
                     DELETE FROM configuracao WHERE chave = 'entradas_pela_ponte';

                     -- A migração 22 (o convite VIP, ADR 0071), pela regra de
                     -- baixo: a tabela nova sai, e as cinco colunas que ela
                     -- acrescentou a `convites` (que é da 2 e fica) também,
                     -- senão o replay para com «duplicate column name».
                     DROP TABLE convite_usos;
                     ALTER TABLE convites DROP COLUMN usos_maximos;
                     ALTER TABLE convites DROP COLUMN usos_gastos;
                     ALTER TABLE convites DROP COLUMN entra_direto;
                     ALTER TABLE convites DROP COLUMN tem_prazo;
                     ALTER TABLE convites DROP COLUMN revogado_em;

                     -- A parte da migração 18 (os cargos, ADR 0064), pela
                     -- regra de baixo. Antes da 17, porque o gatilho dela sobe
                     -- a marca da 17. (cargos-backend F, 24/10/2026.)
                     DROP TRIGGER roles_sobem_o_maior_id;
                     DROP TABLE revisao_dos_cargos;
                     DROP TABLE mod_permissoes;
                     DELETE FROM roles WHERE id = 0;
                     ALTER TABLE roles DROP COLUMN position;
                     UPDATE roles SET permissions = replace(replace(permissions, ',\"ShareScreen\"', ''), ',\"Administrator\"', ''),
                                      denials     = replace(denials, ',\"ShareScreen\"', '');

                     -- A migração 20 (perfis oficiais): as duas tabelas. `perfis`
                     -- aponta para `people`, então sai antes da 19 mexer nela.
                     DROP TABLE perfis;
                     DROP TABLE perfis_migracao;

                     -- A migração 19 acrescentou base/tag e índice; esta
                     -- fixture rebobina o schema antes de testar o replay.
                     DROP INDEX people_tag;
                     ALTER TABLE people DROP COLUMN nickname_base;
                     ALTER TABLE people DROP COLUMN nickname_tag;

                     -- A parte da migração 17 (os ids que não voltam), pela
                     -- regra de baixo: a marca e os dois gatilhos que a sobem.
                     -- Antes das renomeações das migrações 6 e 8, porque os
                     -- gatilhos são das tabelas que elas renomeiam.
                     DROP TRIGGER voice_rooms_sobem_o_maior_id;
                     DROP TRIGGER channels_sobem_o_maior_id;
                     DROP TABLE maiores_ids;

                     DROP TABLE attachments;
                     DROP TABLE portaria;

                     -- A parte da migração 11 (ADR 0045), pela regra que o
                     -- comentário acima escreve: ela cria duas tabelas, e o
                     -- replay refaz o `CREATE TABLE` de cada uma. `mod_data`
                     -- primeiro porque ela referencia `mods`.
                     --
                     -- A da migração 15 (o tema do servidor) antes das duas,
                     -- porque ela também referencia `mods`.
                     DROP TABLE temas_dos_mods;
                     DROP TABLE mod_data;
                     DROP TABLE mods;

                     -- A parte da migração 10, pela mesma regra: ela acrescenta
                     -- uma coluna, e um `ALTER TABLE ADD COLUMN` reaplicado
                     -- para com «duplicate column name». O SQLite sabe
                     -- `DROP COLUMN` desde a 3.35, que é a que o `rusqlite`
                     -- deste projeto embute.
                     ALTER TABLE people DROP COLUMN icon;

                     -- A parte da migração 5, desfeita pela mesma regra que o
                     -- comentário acima escreve. Ela não cria tabela: renomeia.
                     -- Então o que a rebobinagem tem de desfazer é o rename, ou
                     -- o replay encontra `people` onde procura `pilots` e para
                     -- com «no such table» — que foi exatamente o que aconteceu
                     -- quando a 5 entrou.
                     -- A parte da migração 9, pela mesma regra.
                     UPDATE roles SET permissions = replace(permissions, 'EnterVoiceRoom', 'InsertPlug');
                     UPDATE roles SET denials     = replace(denials,     'EnterVoiceRoom', 'InsertPlug');

                     -- A parte da migração 8, pela mesma regra.
                     ALTER TABLE channels RENAME TO lines;
                     ALTER TABLE messages RENAME COLUMN channel_id TO line_id;
                     ALTER TABLE voice_rooms RENAME COLUMN channel_id TO line_id;
                     DROP INDEX IF EXISTS messages_by_channel_id;
                     DROP INDEX IF EXISTS messages_by_channel_time;
                     UPDATE roles SET permissions = replace(permissions, 'ReadChannel',  'ReadLine');
                     UPDATE roles SET denials     = replace(denials,     'ReadChannel',  'ReadLine');
                     UPDATE roles SET permissions = replace(permissions, 'WriteChannel', 'WriteLine');
                     UPDATE roles SET denials     = replace(denials,     'WriteChannel', 'WriteLine');

                     -- A parte da migração 7, pela mesma regra.
                     UPDATE roles SET permissions = replace(permissions, 'AdministerServer', 'AdministerDogma');
                     UPDATE roles SET denials     = replace(denials,     'AdministerServer', 'AdministerDogma');

                     -- A parte da migração 6, pela mesma regra.
                     ALTER TABLE voice_rooms RENAME TO cages;
                     UPDATE roles SET permissions = replace(permissions, 'ManageVoiceRooms', 'ManageCages');
                     UPDATE roles SET denials     = replace(denials,     'ManageVoiceRooms', 'ManageCages');
                     UPDATE roles SET permissions = replace(permissions, 'ViewVoiceRoom', 'ViewCage');
                     UPDATE roles SET denials     = replace(denials,     'ViewVoiceRoom', 'ViewCage');

                     ALTER TABLE people RENAME TO pilots;
                     ALTER TABLE person_roles RENAME TO pilot_roles;
                     ALTER TABLE pilot_roles RENAME COLUMN person_id TO pilot_id;
                     ALTER TABLE bans RENAME COLUMN person_id TO pilot_id;
                     DROP INDEX IF EXISTS bans_by_person;
                     UPDATE roles SET name = 'Pilot' WHERE name = 'Person';
                     UPDATE roles SET permissions = replace(permissions, 'MovePerson', 'MovePilot');
                     UPDATE roles SET denials     = replace(denials,     'MovePerson', 'MovePilot');",
                )
                .unwrap();
            // `'Pilot'` e não `'Person'`: aqui o banco está rebobinado para
            // antes da 5, e o papel ainda carrega o nome velho.
            assert!(!persistence
                .connection()
                .query_row::<String, _, _>(
                    "SELECT permissions FROM roles WHERE name = 'Pilot'",
                    [],
                    |row| row.get(0)
                )
                .unwrap()
                .contains("AttachFile"));
        }

        let persistence = Persistence::open(&file).unwrap();
        let person: String = persistence
            .connection()
            .query_row(
                "SELECT permissions FROM roles WHERE name = 'Person'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            person.contains("AttachFile"),
            "the old server was left behind"
        );
        // E a 23 refeita: o servidor que vem de antes dela também aceita
        // entradas pela ponte de amigos (o padrão, ADR 0074).
        let ponte: String = persistence
            .connection()
            .query_row(
                "SELECT valor FROM configuracao WHERE chave = 'entradas_pela_ponte'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(ponte, "aceitas", "a migração 23 não refez a opção da ponte");
    }

    #[test]
    fn the_permission_is_not_added_twice_by_a_second_boot() {
        // `migrate` skips applied versions, so this can only happen if somebody
        // reruns the statement — but a migration that is not idempotent is a
        // migration nobody may ever replay, and the guard is one clause.
        let persistence = memory();
        persistence
            .connection()
            .execute_batch(
                schema::MIGRATIONS[2]
                    .sql
                    .rsplit_once("CREATE INDEX attachments_by_message ON attachments (message_id);")
                    .map_or("", |(_, rest)| rest),
            )
            .unwrap();
        let person: String = persistence
            .connection()
            .query_row(
                "SELECT permissions FROM roles WHERE name = 'Person'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(person.matches("AttachFile").count(), 1);
    }

    #[test]
    fn write_ahead_logging_is_on() {
        // specs/04-servidor-seele.md asks for it by name. Without WAL a reader
        // blocks the writer, and the voice room tasks read while messages are written.
        let path = tempfile::tempdir().unwrap();
        let persistence = Persistence::open(&Location::File(path.path().join("dogma.db"))).unwrap();
        let mode: String = persistence
            .connection()
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");
    }

    #[test]
    fn foreign_keys_are_enforced() {
        // Off by default in SQLite. A message pointing at a deleted Channel would
        // otherwise survive happily and surface as a crash somewhere else.
        let persistence = memory();
        let result = persistence.connection().execute(
            "INSERT INTO messages (channel_id, author_id, body, created_at)
             VALUES (999, 999, 'orphan', 0)",
            [],
        );
        assert!(result.is_err(), "an orphan message was accepted");
    }

    #[test]
    fn a_nickname_cannot_be_taken_twice() {
        let persistence = memory();
        let insert = |nick: &str, key: &[u8]| {
            persistence.connection().execute(
                "INSERT INTO people (nickname, public_key, created_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![nick, key, now_seconds()],
            )
        };
        assert!(insert("marcela", &[1; 32]).is_ok());
        assert!(insert("marcela", &[2; 32]).is_err(), "duplicate nickname");
        assert!(insert("rafael", &[1; 32]).is_err(), "duplicate public key");
    }

    /// **Os quatro casos do esquema gravado**, e ler não migra nem cria.
    #[test]
    fn o_esquema_gravado_distingue_os_quatro_casos_sem_migrar_nem_criar() {
        let pasta = tempfile::tempdir().expect("tempdir");
        let caminho = pasta.path().join("seele.db");
        assert_eq!(esquema_gravado_em(&caminho), EsquemaGravado::Ausente);
        assert!(!caminho.exists(), "a leitura criou o arquivo");

        drop(Persistence::open(&Location::File(caminho.clone())).expect("abrir"));
        assert_eq!(
            esquema_gravado_em(&caminho),
            EsquemaGravado::Gravado(esquema_conhecido())
        );

        // Um banco parado no esquema 3, como uma versão velha o deixaria.
        {
            let conexao = Connection::open(&caminho).expect("abrir cru");
            conexao
                .execute("DELETE FROM schema_version WHERE version > 3", [])
                .expect("voltar o esquema");
        }
        assert_eq!(esquema_gravado_em(&caminho), EsquemaGravado::Gravado(3));
        assert_eq!(
            esquema_gravado_em(&caminho),
            EsquemaGravado::Gravado(3),
            "a leitura migrou o banco"
        );

        // Não é SQLite: texto, vazio e curto demais.
        let lixo = pasta.path().join("lixo.db");
        std::fs::write(&lixo, b"isto nao e um sqlite de jeito nenhum").expect("escrever");
        assert_eq!(esquema_gravado_em(&lixo), EsquemaGravado::NaoESqlite);
        let vazio = pasta.path().join("vazio.db");
        std::fs::write(&vazio, b"").expect("escrever");
        assert_eq!(esquema_gravado_em(&vazio), EsquemaGravado::NaoESqlite);

        // Truncado: o cabeçalho é de SQLite e o resto sumiu.
        let inteiro = std::fs::read(&caminho).expect("ler");
        let truncado = pasta.path().join("truncado.db");
        std::fs::write(&truncado, &inteiro[..200]).expect("escrever");
        assert!(
            matches!(esquema_gravado_em(&truncado), EsquemaGravado::Ilegivel(_)),
            "{:?}",
            esquema_gravado_em(&truncado)
        );

        // Corrompido no meio: as páginas viram lixo.
        let mut estragado = inteiro.clone();
        for byte in estragado.iter_mut().skip(100) {
            *byte = 0xA5;
        }
        let corrompido = pasta.path().join("corrompido.db");
        std::fs::write(&corrompido, &estragado).expect("escrever");
        assert!(
            matches!(esquema_gravado_em(&corrompido), EsquemaGravado::Ilegivel(_)),
            "{:?}",
            esquema_gravado_em(&corrompido)
        );
    }

    /// Sem permissão de leitura: ilegível, com o motivo, e nunca «banco novo».
    #[cfg(unix)]
    #[test]
    fn um_banco_sem_permissao_de_leitura_e_ilegivel() {
        use std::os::unix::fs::PermissionsExt as _;
        let pasta = tempfile::tempdir().expect("tempdir");
        let caminho = pasta.path().join("seele.db");
        drop(Persistence::open(&Location::File(caminho.clone())).expect("abrir"));
        std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        let lido = esquema_gravado_em(&caminho);
        std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        // Quem roda como root lê mesmo sem permissão: aí o teste não mede nada.
        if lido == EsquemaGravado::Gravado(esquema_conhecido()) {
            return;
        }
        assert!(matches!(lido, EsquemaGravado::Ilegivel(_)), "{lido:?}");
    }

    #[cfg(unix)]
    fn modo(caminho: &std::path::Path) -> u32 {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(caminho)
            .unwrap_or_else(|erro| panic!("{}: {erro}", caminho.display()))
            .permissions()
            .mode()
            & 0o777
    }

    #[cfg(unix)]
    fn ao_lado(banco: &std::path::Path, sufixo: &str) -> std::path::PathBuf {
        let mut nome = banco.as_os_str().to_owned();
        nome.push(sufixo);
        nome.into()
    }

    /// O `seele.db` guarda a chave privada do certificado e os convites: só o
    /// dono lê. A pasta de dados que este crate cria nasce fechada, e o banco
    /// e os dois arquivos do WAL também, seja qual for o `umask` de quem roda.
    #[cfg(unix)]
    #[test]
    fn o_banco_novo_e_a_pasta_dele_nascem_so_do_dono() {
        let pasta = tempfile::tempdir().expect("tempdir");
        let dados = pasta.path().join("dados");
        let banco = dados.join("seele.db");
        let aberto = Persistence::open(&Location::File(banco.clone())).expect("abrir");
        assert_eq!(modo(&dados), 0o700, "a pasta de dados");
        assert_eq!(modo(&banco), 0o600, "o banco");
        for sufixo in ["-wal", "-shm"] {
            let arquivo = ao_lado(&banco, sufixo);
            assert!(
                arquivo.exists(),
                "o banco aberto em WAL não tem o `{sufixo}`"
            );
            assert_eq!(modo(&arquivo), 0o600, "o `{sufixo}`");
        }
        drop(aberto);
    }

    /// Um banco que já existia mais aberto que isso (criado por uma versão
    /// anterior, com o `umask` comum) é corrigido na abertura, com o que
    /// estiver ao lado dele.
    #[cfg(unix)]
    #[test]
    fn um_banco_que_ja_existia_aberto_demais_e_fechado_na_abertura() {
        use std::os::unix::fs::PermissionsExt as _;
        let pasta = tempfile::tempdir().expect("tempdir");
        let banco = pasta.path().join("seele.db");
        drop(Persistence::open(&Location::File(banco.clone())).expect("criar"));
        let ao_lado_dele = [ao_lado(&banco, "-wal"), ao_lado(&banco, "-shm")];
        for arquivo in ao_lado_dele.iter().chain([&banco]) {
            // O SQLite apaga os dois do WAL ao fechar o último; o que uma
            // queda deixaria para trás é posto de volta à mão.
            if !arquivo.exists() {
                std::fs::write(arquivo, b"").expect("deixar para trás");
            }
            std::fs::set_permissions(arquivo, std::fs::Permissions::from_mode(0o644))
                .expect("abrir demais");
        }
        let aberto = Persistence::open(&Location::File(banco.clone())).expect("reabrir");
        assert_eq!(modo(&banco), 0o600, "o banco");
        for arquivo in &ao_lado_dele {
            if arquivo.exists() {
                assert_eq!(modo(arquivo), 0o600, "{}", arquivo.display());
            }
        }
        drop(aberto);
    }
}
