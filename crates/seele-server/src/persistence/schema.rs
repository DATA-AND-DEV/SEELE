//! Embedded migrations.
//!
//! `specs/04-servidor-seele.md`: "migrations embedded in the binary, applied at
//! boot, versioned and irreversible."
//!
//! **Irreversible** is the load-bearing word. There is no `down` step and there
//! never will be: a rollback that runs against a database somebody has already
//! written to loses their messages, and the safe recovery from a bad migration
//! is a backup, not a reverse migration nobody tested.
//!
//! # Table names are in English
//!
//! `specs/04-servidor-seele.md` lists them in Portuguese — `pilotos`, `papeis`,
//! `linhas`. `specs/10-convencoes.md` says "code, identifiers, types and
//! comments: English", and a schema is code. The names below follow the
//! bilingual glossary in `docs/glossario.md`, which `specs/10` makes normative:
//! `Piloto` → `Pilot`, `Linha` → `Line`, and `Cage` stays `Cage`.
//!
//! Worth correcting in `specs/04` so the two documents stop disagreeing.

/// One migration: a version and the SQL that reaches it.
pub struct Migration {
    /// Schema version this migration produces.
    pub version: i64,
    /// What it is for, in one line. Ends up in the log at boot.
    pub description: &'static str,
    /// The statements. Applied inside a transaction.
    pub sql: &'static str,
}

/// Every migration, in order.
///
/// **Append only once shipped.** Editing a migration that has reached a real
/// database means two installations claiming the same version with different
/// shapes, which is worse than any mistake the edit would fix. Before the first
/// release there is no such database, so migration 1 is still editable — and
/// saying so precisely is better than a rule nobody believes.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "initial schema: pilots, roles, cages, lines, messages, bans",
        sql: r#"
        -- specs/04-servidor-seele.md, domain model:
        --   Dogma (the instance)
        --    ├─ Cage    — voice channel
        --    ├─ Line    — text channel
        --    ├─ Pilot   — user account
        --    └─ Role    — set of permissions

        CREATE TABLE pilots (
            id           INTEGER PRIMARY KEY,
            nickname     TEXT    NOT NULL UNIQUE,
            -- ADR 0004: identity is an Ed25519 public key, 32 bytes.
            public_key   BLOB    NOT NULL UNIQUE,
            created_at   INTEGER NOT NULL,
            last_seen_at INTEGER
        ) STRICT;

        CREATE TABLE roles (
            id          INTEGER PRIMARY KEY,
            name        TEXT    NOT NULL UNIQUE,
            -- Permissions as JSON arrays of names rather than bitmasks.
            -- specs/04 has twelve today and expects more; a bitmask would make
            -- every addition a migration and every dump unreadable.
            permissions TEXT    NOT NULL,
            -- specs/04-servidor-seele.md: "permissões negadas vencem concedidas".
            -- That sentence is empty without an explicit denial to win with:
            -- a model of grants alone has nothing for a denial to beat. A role
            -- may therefore both grant and deny, and denial wins across every
            -- role a pilot holds.
            denials     TEXT    NOT NULL DEFAULT '[]'
        ) STRICT;

        CREATE TABLE pilot_roles (
            pilot_id INTEGER NOT NULL REFERENCES pilots(id) ON DELETE CASCADE,
            role_id  INTEGER NOT NULL REFERENCES roles(id)  ON DELETE CASCADE,
            PRIMARY KEY (pilot_id, role_id)
        ) STRICT;

        CREATE TABLE cages (
            id             INTEGER PRIMARY KEY,
            name           TEXT    NOT NULL,
            member_limit   INTEGER NOT NULL,
            -- specs/08-seguranca.md forbids home-made cryptography, so a Cage
            -- password is stored hashed by the same primitive as anything else.
            password_hash  TEXT,
            minimum_role   INTEGER REFERENCES roles(id),
            -- specs/04: a Cage may have an associated Line, but need not.
            line_id        INTEGER REFERENCES lines(id),
            position       INTEGER NOT NULL DEFAULT 0
        ) STRICT;

        CREATE TABLE lines (
            id                 INTEGER PRIMARY KEY,
            name               TEXT    NOT NULL,
            minimum_read_role  INTEGER REFERENCES roles(id),
            minimum_write_role INTEGER REFERENCES roles(id),
            position           INTEGER NOT NULL DEFAULT 0
        ) STRICT;

        CREATE TABLE messages (
            id                INTEGER PRIMARY KEY,
            line_id           INTEGER NOT NULL REFERENCES lines(id) ON DELETE CASCADE,
            author_id         INTEGER NOT NULL REFERENCES pilots(id),
            body              TEXT    NOT NULL,
            created_at        INTEGER NOT NULL,
            edited_at         INTEGER,
            deleted_at        INTEGER,
            replies_to        INTEGER REFERENCES messages(id),
            -- specs/02-protocolo.md makes the send idempotent by this. Gap G9:
            -- the field was named in the notes and missing from the payload.
            client_message_id INTEGER
        ) STRICT;

        -- specs/04-servidor-seele.md asks for an index on (linha_id, criado_em)
        -- for cursor pagination. Two indexes rather than one, because they serve
        -- different questions:
        --
        --   by_line_id    pagination. The cursor is a message id, and ids are
        --                 monotonic while created_at is a wall clock that can
        --                 tie or step backwards. Paginating by time would drop
        --                 or repeat messages whenever it did.
        --   by_line_time  retention sweeps, which genuinely ask about time.
        CREATE INDEX messages_by_line_id ON messages (line_id, id DESC);
        CREATE INDEX messages_by_line_time ON messages (line_id, created_at);

        -- The idempotency key only has to be unique per author, and only when
        -- present: a partial index keeps NULLs out of the way.
        CREATE UNIQUE INDEX messages_idempotency
            ON messages (author_id, client_message_id)
            WHERE client_message_id IS NOT NULL;

        CREATE TABLE bans (
            id          INTEGER PRIMARY KEY,
            pilot_id    INTEGER NOT NULL REFERENCES pilots(id) ON DELETE CASCADE,
            issued_by   INTEGER NOT NULL REFERENCES pilots(id),
            reason      TEXT,
            created_at  INTEGER NOT NULL,
            -- NULL means permanent.
            expires_at  INTEGER
        ) STRICT;

        CREATE INDEX bans_by_pilot ON bans (pilot_id, expires_at);

        CREATE TABLE config (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        ) STRICT;

        -- specs/04-servidor-seele.md names the four defaults.
        INSERT INTO roles (id, name, permissions, denials) VALUES
            (1, 'Commander', '["ViewCage","InsertPlug","Speak","ReadLine","WriteLine","RemoveMessage","MovePilot","Kick","Ban","ManageCages","ManageRoles","AdministerDogma"]', '[]'),
            (2, 'Operator',  '["ViewCage","InsertPlug","Speak","ReadLine","WriteLine","RemoveMessage","MovePilot","Kick","Ban"]', '[]'),
            (3, 'Pilot',     '["ViewCage","InsertPlug","Speak","ReadLine","WriteLine"]', '[]'),
            -- specs/04: Observador is "só ouvir e ler". The denial is explicit
            -- rather than merely absent, so that granting somebody Observer
            -- alongside Pilot silences them instead of quietly doing nothing.
            (4, 'Observer',  '["ViewCage","InsertPlug","ReadLine"]', '["Speak","WriteLine"]');
    "#,
    },
    Migration {
        version: 2,
        description: "admissão no Dogma: senha e convites de uso único",
        sql: r#"
            -- specs/08-seguranca.md fechava com [EM ABERTO — escolher em M2]:
            -- "chave pública como mecanismo primário, com convite por token de
            -- uso único para entrada em um Dogma. Senha como fallback opcional
            -- configurável pelo operador." É isto.

            -- Configuração do Dogma que não cabe num arquivo, porque muda em
            -- tempo de execução e precisa sobreviver a reinício.
            -- `ANY` porque aqui cabem tanto o hash da senha (texto) quanto o
            -- certificado e a chave TLS (bytes). STRICT permite `ANY`, e é
            -- melhor que uma segunda tabela só pela diferença de tipo.
            CREATE TABLE configuracao (
                chave TEXT PRIMARY KEY,
                valor ANY  NOT NULL
            ) STRICT;

            CREATE TABLE convites (
                token      TEXT PRIMARY KEY,
                criado_em  INTEGER NOT NULL,
                expira_em  INTEGER NOT NULL,
                -- NULL enquanto não usado. O UPDATE de consumo condiciona a
                -- esta coluna ser NULL, e é isso que impede dois clientes de
                -- gastarem o mesmo convite ao mesmo tempo.
                usado_em   INTEGER,
                -- Para quem o operador mandou. Só para ele se lembrar.
                observacao TEXT NOT NULL DEFAULT ''
            ) STRICT;

            -- A varredura de convites vencidos e a listagem para o operador
            -- olham por prazo, não por token.
            CREATE INDEX convites_por_prazo ON convites(expira_em) WHERE usado_em IS NULL;
        "#,
    },
    Migration {
        version: 3,
        description: "attachments: rows that outlive their bytes (ADR 0027)",
        sql: r#"
            -- ADR 0027. The bytes live in `anexos/`, beside the database and
            -- not inside it; this table is the index over them, and it is the
            -- **truth**: a file missing from the directory reads exactly as an
            -- expired one, which is a state the design already has.
            CREATE TABLE attachments (
                id            INTEGER PRIMARY KEY,
                message_id    INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                -- SHA-256 of the content, lowercase hex. This is also the file
                -- name on disk: no byte anybody else chose ever reaches the
                -- filesystem. Not UNIQUE — two pilots sending the same picture
                -- get two rows and one blob, which is the whole of the
                -- deduplication.
                content_hash  TEXT    NOT NULL,
                -- The name the sender gave it. A column, never a path.
                file_name     TEXT    NOT NULL,
                -- The type the sender claimed. A claim, not a fact: nothing
                -- decides what to decode from this alone.
                declared_type TEXT    NOT NULL,
                byte_size     INTEGER NOT NULL,
                created_at    INTEGER NOT NULL,
                -- NULL while the bytes exist. Expiring stamps this and deletes
                -- the blob; the row stays so the message can still say that a
                -- file was here, with its name and its size. A row deleted
                -- instead would render as a message with nothing in it, and
                -- nobody would know there had been a file at all.
                --
                -- The consequence is written in the ADR and accepted: this
                -- table never loses rows, only bytes, so it grows forever.
                expired_at    INTEGER
            ) STRICT;

            -- Eviction asks one question — "which live attachment is the
            -- oldest" — and asks it on the way in to every transfer.
            CREATE INDEX attachments_oldest_live
                ON attachments (created_at, id) WHERE expired_at IS NULL;
            -- "How many live rows still point at these bytes." The answer is
            -- what decides whether deleting a row may delete the blob.
            CREATE INDEX attachments_by_hash ON attachments (content_hash);
            -- Drawing a page of history joins this per message.
            CREATE INDEX attachments_by_message ON attachments (message_id);

            -- `Permission::AttachFile` is the thirteenth variant, and the
            -- thirteenth variant is mechanical in the code and **not**
            -- mechanical in the database: the seeded roles are JSON inside a
            -- column, and a Dogma that already exists needs its rows brought
            -- forward or nobody there may ever send a file.
            --
            -- Not folded into WriteLine. "May write" and "may put a gigabyte on
            -- my laptop" are separate questions, and answering the second one
            -- separately is most of the point of hosting for your own friends.
            --
            -- Written against the roles that still carry their seeded names
            -- rather than against identifiers, and guarded by `NOT EXISTS`, so
            -- that this is idempotent and so that a role somebody rebuilt by
            -- hand is not overwritten by a migration.
            UPDATE roles SET permissions = json_insert(permissions, '$[#]', 'AttachFile')
             WHERE name IN ('Commander', 'Operator', 'Pilot')
               AND NOT EXISTS (
                   SELECT 1 FROM json_each(roles.permissions) WHERE value = 'AttachFile'
               );

            -- Denied on purpose, and not merely absent. Migration 1 wrote the
            -- reason on the Observer's line and it holds here word for word:
            -- an explicit denial is what makes granting Observer to somebody
            -- who is also a Pilot take the ability away, instead of quietly
            -- doing nothing. `specs/04-servidor-seele.md`: negadas vencem
            -- concedidas — a sentence that is empty without a denial to win
            -- with.
            UPDATE roles SET denials = json_insert(denials, '$[#]', 'AttachFile')
             WHERE name = 'Observer'
               AND NOT EXISTS (
                   SELECT 1 FROM json_each(roles.denials) WHERE value = 'AttachFile'
               );
        "#,
    },
    Migration {
        version: 4,
        description: "portaria: TOFU aplicado a gente, uma linha por impressão digital (ADR 0030)",
        sql: r#"
            -- ADR 0030. A terceira camada de admissão, e a única que decide
            -- sobre **gente** em vez de sobre um segredo: quem hospeda vê quem
            -- bateu e escolhe.

            -- A chave é a impressão digital, e não `pilot_id`, de propósito.
            --
            -- A conta é consequência da chave — `register_or_find` a cria a
            -- partir dela — e uma decisão sobre quem entra tem que sobreviver à
            -- conta ser apagada, renomeada ou recriada. É também o que a pessoa
            -- que aprova está olhando na tela, então é o que fica gravado: o que
            -- se decide e o que se guarda são a mesma string.
            --
            -- Sem FOREIGN KEY para `pilots` pelo mesmo motivo. Um pedido de
            -- alguém que nunca virou conta é um estado normal aqui, não órfão.
            CREATE TABLE portaria (
                impressao   TEXT PRIMARY KEY,

                -- 'pendente' | 'admitido' | 'recusado'.
                --
                -- Texto e não inteiro porque este banco é lido à mão pelo dono
                -- da máquina no dia em que a tela não bastar, e é ele quem tem a
                -- autoridade final sobre a própria porta.
                veredito    TEXT    NOT NULL,

                -- O apelido **pedido** na batida, guardado como foi digitado.
                --
                -- Não é identidade e esta coluna não finge que seja: ela existe
                -- para quem hospeda reconhecer o pedido, e a linha de cima do
                -- cartão continua sendo a impressão. Congelado no momento da
                -- batida em vez de lido de `pilots` na hora de mostrar, porque o
                -- que se decidiu foi sobre o que estava escrito ali.
                apelido     TEXT    NOT NULL DEFAULT '',

                -- Com que segredo chegou: 'aberto' | 'senha' | 'convite'.
                -- Prova exibida a quem decide, nunca decisão por si — ADR 0030
                -- recusa aprovar sozinho quem traz convite válido.
                segredo     TEXT    NOT NULL DEFAULT 'aberto',

                -- A observação que quem hospeda escreveu ao gerar o convite.
                -- `criar_convite` já guardava este campo e nada o lia; «chegou
                -- com o convite *para o Rafael*» é a melhor prova que existe.
                observacao  TEXT    NOT NULL DEFAULT '',

                bateu_em    INTEGER NOT NULL,
                -- Quantas vezes bateu. Tentar de novo é o caminho normal quando
                -- o pedido está pendente, e não deve virar uma fila de linhas.
                batidas     INTEGER NOT NULL DEFAULT 1,
                -- NULL enquanto ninguém decidiu.
                decidido_em INTEGER
            ) STRICT;

            -- A fila que a tela desenha: pendentes, mais antigo primeiro.
            CREATE INDEX portaria_pendentes
                ON portaria (bateu_em) WHERE decidido_em IS NULL;

            -- O interruptor. Ausente = desligada, que é o comportamento de
            -- antes desta migração — um Dogma que já existe não muda de
            -- comportamento por ter sido migrado.
            --
            -- O `seeled` continua subindo sem portaria (ADR 0021 mantém o padrão
            -- aberto, e este ADR não mexe nele). Quem liga é o botão HOSPEDAR
            -- AQUI, na primeira vez que sobe um Dogma, porque quem apertou um
            -- botão não aceitou cerimônia nenhuma.
        "#,
    },
    Migration {
        version: 5,
        description: "vocabulário: Pilot vira Person em tabela, coluna, papel e permissão",
        sql: r#"
            -- O vocabulário de Evangelion sai do código — o ADR 0033 já o tinha
            -- tirado da tela —, e `Pilot` era o nome da conta de uma pessoa. O
            -- lado Rust já mudou; esta migração é o outro lado do mesmo rename,
            -- para que um banco que já existe continue casando com as consultas.
            --
            -- **Migração nova em vez de editar a 1**, que é a regra escrita no
            -- alto deste arquivo: a 1 já chegou a banco de verdade, e editá-la
            -- faria duas instalações reivindicarem a mesma versão com formas
            -- diferentes. Uma varredura de renomeação a editou por acidente em
            -- 2026-08-24; foi revertida, e o que ela queria fazer está aqui.

            ALTER TABLE pilots RENAME TO people;
            ALTER TABLE pilot_roles RENAME TO person_roles;
            ALTER TABLE person_roles RENAME COLUMN pilot_id TO person_id;
            ALTER TABLE bans RENAME COLUMN pilot_id TO person_id;

            -- SQLite não renomeia índice; o caminho é derrubar e refazer.
            -- Barato: `bans` é pequena por construção. `DROP INDEX` não é passo
            -- de volta — não perde linha nenhuma —, e por isso não cai na regra
            -- que `no_migration_contains_a_down_step` cobra.
            DROP INDEX IF EXISTS bans_by_pilot;
            CREATE INDEX bans_by_person ON bans (person_id, expires_at);

            -- Dados semeados pela migração 1, gravados em todo banco existente.
            -- `Pilot` é o papel de quem só conversa, e o nome dele aparece na
            -- tela de papéis.
            UPDATE roles SET name = 'Person' WHERE name = 'Pilot';

            -- `permissions` e `denials` são arrays JSON de **nomes**, então o
            -- rename do enum em Rust não chega sozinho até aqui: sem isto um
            -- banco antigo guarda "MovePilot", o código procura "MovePerson", e
            -- a permissão de mover alguém some sem erro nenhum.
            UPDATE roles SET permissions = replace(permissions, 'MovePilot', 'MovePerson');
            UPDATE roles SET denials     = replace(denials,     'MovePilot', 'MovePerson');
        "#,
    },
    Migration {
        version: 6,
        description: "vocabulário: Cage vira VoiceRoom em tabela e permissão",
        sql: r#"
            -- Segundo lado do mesmo rename da migração 5, agora para o `Cage`,
            -- que era o termo de Evangelion para a sala de voz. A tela já dizia
            -- "sala de voz" desde o ADR 0033.

            ALTER TABLE cages RENAME TO voice_rooms;

            -- Os nomes de permissão são gravados como **texto** dentro dos
            -- arrays JSON de `roles`, então o rename do enum em Rust não chega
            -- aqui sozinho — foi assim que "MovePilot" quase sumiu na migração
            -- anterior. `ManageCages` antes de `ViewCage`: trocar o mais curto
            -- primeiro deixaria `ManageVoiceRooms` impossível de casar depois.
            UPDATE roles SET permissions = replace(permissions, 'ManageCages', 'ManageVoiceRooms');
            UPDATE roles SET denials     = replace(denials,     'ManageCages', 'ManageVoiceRooms');
            UPDATE roles SET permissions = replace(permissions, 'ViewCage', 'ViewVoiceRoom');
            UPDATE roles SET denials     = replace(denials,     'ViewCage', 'ViewVoiceRoom');
        "#,
    },
    Migration {
        version: 7,
        description: "vocabulário: Dogma vira Server na permissão gravada",
        sql: r#"
            -- Terceiro lado do rename das migrações 5 e 6. `Dogma` era o termo
            -- de Evangelion para o próprio servidor, e a única aparição dele em
            -- **dado gravado** é o nome da permissão dentro dos arrays JSON de
            -- `roles` — o resto era tipo, campo e comentário, que o Rust
            -- resolveu sozinho.
            UPDATE roles SET permissions = replace(permissions, 'AdministerDogma', 'AdministerServer');
            UPDATE roles SET denials     = replace(denials,     'AdministerDogma', 'AdministerServer');
        "#,
    },
    Migration {
        version: 8,
        description: "vocabulário: Line vira Channel em tabela, coluna, índice e permissão",
        sql: r#"
            -- Último dos quatro renames. `Line` não vinha de Evangelion, ao
            -- contrário de `Dogma`, `Cage` e `Pilot` — mas a tela já dizia
            -- "canal de texto" desde o ADR 0033, e deixar o único sotaque velho
            -- no meio dos três novos era pior que trocar.

            ALTER TABLE lines RENAME TO channels;
            ALTER TABLE messages RENAME COLUMN line_id TO channel_id;
            ALTER TABLE voice_rooms RENAME COLUMN line_id TO channel_id;

            -- Índice não se renomeia em SQLite: derruba e refaz. Os dois
            -- carregam o nome velho no próprio identificador, e `DROP INDEX`
            -- não perde linha nenhuma — não é passo de volta.
            DROP INDEX IF EXISTS messages_by_line_id;
            DROP INDEX IF EXISTS messages_by_line_time;
            CREATE INDEX messages_by_channel_id ON messages (channel_id, id DESC);
            CREATE INDEX messages_by_channel_time ON messages (channel_id, created_at);

            -- Como nas três anteriores: nome de permissão é texto dentro do
            -- JSON de `roles`, e o rename do enum em Rust não chega aqui
            -- sozinho.
            UPDATE roles SET permissions = replace(permissions, 'ReadLine',  'ReadChannel');
            UPDATE roles SET denials     = replace(denials,     'ReadLine',  'ReadChannel');
            UPDATE roles SET permissions = replace(permissions, 'WriteLine', 'WriteChannel');
            UPDATE roles SET denials     = replace(denials,     'WriteLine', 'WriteChannel');
        "#,
    },
    Migration {
        version: 9,
        description: "vocabulário: InsertPlug vira EnterVoiceRoom na permissão gravada",
        sql: r#"
            -- «Inserir plug» era como se entrava numa sala de voz, e o plug de
            -- entrada é o objeto de Evangelion que o ADR 0034 já tirou da marca.
            -- Última aparição do vocabulário em dado gravado.
            UPDATE roles SET permissions = replace(permissions, 'InsertPlug', 'EnterVoiceRoom');
            UPDATE roles SET denials     = replace(denials,     'InsertPlug', 'EnterVoiceRoom');
        "#,
    },
    Migration {
        version: 10,
        description: "cada pessoa pode ter uma imagem, como o servidor já tinha",
        sql: r#"
            -- A imagem de perfil, pedida pela comp da 0.9.0.
            --
            -- Coluna e não tabela: é no máximo uma por pessoa, sempre lida
            -- junto do apelido, e uma tabela seria uma junção em toda leitura
            -- de roster para guardar um campo opcional.
            --
            -- `BLOB` com os mesmos limites do ícone do servidor —
            -- `MAX_SERVER_ICON_LEN` e `MAX_SERVER_ICON_SIDE`, 8 KiB e 256 px,
            -- só PNG. Os limites são conferidos no protocolo, antes de o byte
            -- chegar aqui: `specs/08-seguranca.md` manda limitar toda entrada
            -- de rede antes de gravá-la, e o banco não sabe o que é um PNG.
            --
            -- `NULL` é «não tem», e é onde toda conta que já existe começa.
            --
            -- **`people` e não `pilots`.** A tabela nasceu `pilots` na migração
            -- 1 e a 5 a renomeou — «piloto» era vocabulário de Evangelion, e o
            -- ADR 0035 o tirou do código gravado. Uma migração nova escreve o
            -- nome de agora; o nome antigo só aparece nas migrações que são
            -- anteriores ao rename, e é assim que elas continuam corretas
            -- quando rodam num banco vazio.
            ALTER TABLE people ADD COLUMN icon BLOB;
        "#,
    },
    Migration {
        version: 11,
        description: "MODs habilitados neste servidor, e o quintal de dados de cada um",
        sql: r#"
            -- ADR 0045. O que este servidor exige de quem entra.
            --
            -- `hash` é texto e não BLOB porque ele é lido por uma pessoa
            -- comparando com o que o indexador publica — a mesma razão pela
            -- qual o `pins` do ADR 0017 é texto puro.
            --
            -- `enabled` é coluna e não a ausência da linha porque desabilitar
            -- preserva os dados: apagar a linha ao desabilitar tornaria o ato
            -- destrutivo, e ninguém desabilita para testar o que não volta.
            CREATE TABLE mods (
                id         TEXT PRIMARY KEY NOT NULL,
                version    TEXT NOT NULL,
                hash       TEXT NOT NULL,
                enabled    INTEGER NOT NULL DEFAULT 1,
                config     TEXT NOT NULL DEFAULT '{}'
            );

            -- O quintal do ADR 0045: cada MOD escreve só sob a chave dele, com
            -- teto conferido no código. Tabela e não coluna porque são muitas
            -- linhas por MOD e nenhuma é lida junto do resto.
            CREATE TABLE mod_data (
                mod_id     TEXT NOT NULL REFERENCES mods(id),
                key        TEXT NOT NULL,
                value      BLOB NOT NULL,
                PRIMARY KEY (mod_id, key)
            );
        "#,
    },
    Migration {
        version: 12,
        description: "o que a tela de aceite precisa dizer antes de qualquer byte ser baixado",
        sql: r#"
            -- ADR 0045. O anúncio manda identidade, versão e hash — e mais três
            -- coisas que a pessoa lê **antes** de decidir: de que repositório o
            -- MOD veio, o que ele declara alcançar, e se ele roda na máquina de
            -- quem hospeda.
            --
            -- Colunas e não leitura do disco no aperto de mão, por duas razões:
            --
            --   1. elas são gravadas no mesmo ato que grava o `hash`, portanto
            --      descrevem **os bytes que o hash cobre**. Lidas do disco a
            --      cada entrada, descreveriam o que estiver lá agora — e uma
            --      pasta mexida depois de habilitada faria o anúncio contar uma
            --      coisa e o hash provar outra;
            --   2. o aperto de mão é o pior lugar para ir ao disco: é uma
            --      leitura por MOD por pessoa que entra.
            --
            -- `reach` é JSON, pela mesma razão que `roles.permissions`: são
            -- poucos nomes, crescem, e um dump tem de continuar legível.
            --
            -- Os padrões existem porque a migração roda contra linhas que já
            -- existem. Uma linha escrita antes desta coluna fica sem repositório
            -- e sem alcance declarado — e é isto que ela de fato é: o produto
            -- não sabe. Quem quiser a informação re-habilita o MOD, que é um
            -- clique, e a re-habilitação regrava as três.
            ALTER TABLE mods ADD COLUMN repo        TEXT    NOT NULL DEFAULT '';
            ALTER TABLE mods ADD COLUMN reach       TEXT    NOT NULL DEFAULT '[]';
            ALTER TABLE mods ADD COLUMN server_half INTEGER NOT NULL DEFAULT 0;
        "#,
    },
    Migration {
        version: 13,
        description: "cada servidor ganha uma identidade própria, que atravessa reinício",
        sql: r#"
            -- Plano de isolamento de 18/09, P1 «identidade do servidor e
            -- identidade da sessão estão incompletas».
            --
            -- Até aqui um servidor era reconhecido pelo endereço e pela
            -- impressão digital do certificado. Nenhum dos dois o identifica:
            --
            --   * o endereço muda. A mesma casa responde por `192.168.0.10`, por
            --     um par NAT com porta que troca a cada sessão, e por um nome que
            --     alguém registrou ontem;
            --   * a impressão digital pode **repetir**. `uma_chave_por_maquina`
            --     faz bancos diferentes herdarem a mesma chave TLS do legado, de
            --     propósito, para quem já hospedava não ver o alarme de chave
            --     trocada. Dois servidores desta máquina podem apresentar a
            --     mesma.
            --
            -- Então endereço e impressão, juntos, não distinguem dois servidores
            -- lógicos — e é sobre essa distinção que o aceite de MODs, o estado e
            -- os arquivos precisam se apoiar.
            --
            -- Uma linha, uma vez, gravada no primeiro arranque e nunca mais. Ela
            -- é do **banco**: copiar o arquivo copia a identidade, e é isso que
            -- se quer — um backup restaurado é o mesmo servidor, não outro.
            --
            -- `CHECK(id = 1)` porque a tabela tem uma linha só. Sem ele, um
            -- `INSERT` errado num caminho futuro daria duas identidades ao mesmo
            -- servidor, e a pergunta «qual das duas» não tem resposta boa.
            CREATE TABLE IF NOT EXISTS instancia (
                id           INTEGER PRIMARY KEY CHECK (id = 1),
                identidade   TEXT    NOT NULL,
                nascida_em   INTEGER NOT NULL
            );
        "#,
    },
    Migration {
        version: 14,
        description: "a API de MOD que cada MOD habilitado pede, para o anúncio dizer e o aperto de mão conferir",
        sql: r#"
            -- D-fio-7 (spec-mestre da 0.16): o anúncio diz a API de cada MOD, e
            -- um servidor recusa antes do convite quem não roda uma delas.
            --
            -- Coluna, e não leitura do disco no aperto de mão, pelas mesmas
            -- razões da migração 12: ela é gravada no mesmo ato que grava o
            -- `hash`, e o aperto de mão é o pior lugar para ir ao disco.
            --
            -- O zero é «não preenchida», e é o que uma linha gravada antes desta
            -- coluna de fato é. Quem a preenche é a subida do servidor, lendo o
            -- `mod.json` da pasta do hash — os bytes que a exigência cobre —, e
            -- quem a regrava é re-habilitar o MOD. Esta migração não inventa um
            -- número que o produto não sabe.
            --
            -- É o esquema 14, e é por ele que o launcher da 0.16 distingue um
            -- banco da 0.15 (13 ou menos, que ele copia) de um da 0.16.
            ALTER TABLE mods ADD COLUMN api INTEGER NOT NULL DEFAULT 0;
        "#,
    },
    Migration {
        version: 15,
        description: "o tema que a metade de servidor de um MOD declara, guardado pelo servidor",
        sql: r#"
            -- Rascunho da API 6, §9: o tema é dado do servidor. A metade de
            -- servidor só roda dentro de `aoPedir` e de `aoAcontecer`, sem gancho
            -- de carga, e um tema que dependesse dela sumiria a cada reinício do
            -- `seeled`. Quem guarda é o servidor, e é daqui que sai o
            -- `TemaMudou` logo depois do `Session`.
            --
            -- Uma linha por MOD, e não uma só para o servidor: desligar um MOD
            -- preserva os dados dele (ADR 0045), e o tema é um dado. Religado,
            -- ele volta com o tema que tinha.
            --
            -- `valores` é o JSON do tema, como o fio o leva; nulo quando o MOD
            -- o tirou e continua sendo o escolhido.
            --
            -- `escolhido` é o tema por servidor (decisão do dono, 09/10/2026):
            -- o índice parcial impede, no banco, duas linhas escolhidas. Em
            -- vigor está o tema do escolhido, **se ele estiver ligado** — uma
            -- leitura com a tabela `mods`, e não uma coluna de «ativo» que teria
            -- de ser mantida em dia por todo caminho que liga e desliga.
            CREATE TABLE temas_dos_mods (
                mod_id     TEXT PRIMARY KEY NOT NULL REFERENCES mods(id),
                valores    TEXT,
                escolhido  INTEGER NOT NULL DEFAULT 0 CHECK (escolhido IN (0, 1))
            );
            CREATE UNIQUE INDEX um_tema_por_servidor
                ON temas_dos_mods (escolhido) WHERE escolhido = 1;
        "#,
    },
    Migration {
        version: 16,
        description: "se cada MOD habilitado declara o tema, para a tela de aceite dizer antes de aceitar",
        sql: r#"
            -- D-api-8 (spec-mestre da 0.16): o anúncio diz se um MOD pode pintar
            -- a aparência do servidor inteiro, porque quem aceita tem de saber
            -- antes de aceitar.
            --
            -- Coluna, pela razão da migração 14: o anúncio lê só o banco, e o
            -- aperto de mão é o pior lugar para ir ao disco.
            --
            -- **Nula é «não preenchida»**: um booleano não tem um zero que diga
            -- «não sei», como a `api` tem. Quem a preenche é a subida do
            -- servidor, na mesma passada e na mesma leitura do `mod.json` que
            -- preenchem a `api`; quem a regrava é habilitar o MOD. Até lá, o
            -- anúncio a diz falsa, e a subida nomeia a linha no registro.
            ALTER TABLE mods ADD COLUMN tema INTEGER;
        "#,
    },
    Migration {
        version: 17,
        description: "o id de uma sala de voz ou de um canal apagado nunca volta",
        sql: r#"
            -- Revisão do lote 58-2 da F5 (O2). `voice_rooms` e `channels`
            -- nasceram com `id INTEGER PRIMARY KEY`, sem `AUTOINCREMENT`, e o
            -- SQLite dá a uma linha sem id o maior que existe mais um: apagar a
            -- sala mais nova e criar outra dava à nova o id da apagada. O cliente
            -- não distinguia uma da outra, e só o servidor conserta isso.
            --
            -- **Uma marca do maior id já usado, e não o `AUTOINCREMENT`.** Ele
            -- pede refazer as duas tabelas, e refazer `channels` com as chaves
            -- estrangeiras ligadas apaga em cascata as mensagens; desligá-las não
            -- vale dentro da transação em que cada migração roda. A marca chega
            -- ao mesmo lugar sem tocar nas tabelas: começa no maior id de cada
            -- uma, os gatilhos a sobem a cada inserção (com id explícito também,
            -- como a semente da primeira subida), e quem cria pede o seguinte a
            -- ela (`Channels::create_voice_room` e `create_channel`).
            --
            -- O limite, que nenhuma migração desfaz: um id apagado antes desta
            -- migração, acima do maior que sobrou, não deixou rastro, e pode
            -- voltar uma vez.
            CREATE TABLE maiores_ids (
                tabela TEXT    PRIMARY KEY NOT NULL,
                maior  INTEGER NOT NULL
            ) STRICT;
            INSERT INTO maiores_ids (tabela, maior) VALUES
                ('voice_rooms', COALESCE((SELECT MAX(id) FROM voice_rooms), 0)),
                ('channels',    COALESCE((SELECT MAX(id) FROM channels), 0));
            CREATE TRIGGER voice_rooms_sobem_o_maior_id AFTER INSERT ON voice_rooms
            BEGIN
                UPDATE maiores_ids SET maior = MAX(maior, NEW.id) WHERE tabela = 'voice_rooms';
            END;
            CREATE TRIGGER channels_sobem_o_maior_id AFTER INSERT ON channels
            BEGIN
                UPDATE maiores_ids SET maior = MAX(maior, NEW.id) WHERE tabela = 'channels';
            END;
        "#,
    },
    Migration {
        version: 18,
        description: "cargos (ADR 0064): posição, @everyone, Transmitir tela, Administrador e as permissões de MOD",
        sql: r#"
            -- ADR 0064. Os quatro papéis viram cargos com posição, e a regra
            -- passa a ser a soma das concessões menos as restrições. A prova de
            -- que ninguém ganhou nada está em `persistence::cargos`, contra a
            -- função legada copiada literalmente.
            --
            -- `permissions` e `denials` FICAM, com os mesmos nomes JSON: passam
            -- a ser lidas como «concede» e «restringe». Renomear as colunas não
            -- ganharia nada e mexeria em todo banco existente.

            -- A posição. Quanto maior, mais alto; o @everyone é 0.
            ALTER TABLE roles ADD COLUMN position INTEGER NOT NULL DEFAULT 0;

            -- Os cargos feitos à mão (fora dos quatro semeados) ficam EMBAIXO,
            -- pela ordem do id: um cargo baixo administra menos, e é o lado
            -- seguro para um cargo que ninguém ordenou.
            UPDATE roles SET position = (
                SELECT COUNT(*) FROM roles AS outro
                 WHERE outro.id NOT IN (0, 1, 2, 3, 4) AND outro.id <= roles.id
            ) WHERE id NOT IN (0, 1, 2, 3, 4);
            -- Depois deles: Observer, Person, Operator e Commander, nessa ordem.
            UPDATE roles SET position =
                (SELECT COUNT(*) FROM roles WHERE id NOT IN (0, 1, 2, 3, 4))
                + CASE id WHEN 4 THEN 1 WHEN 3 THEN 2 WHEN 2 THEN 3 WHEN 1 THEN 4 END
             WHERE id IN (1, 2, 3, 4);

            -- O @everyone, com o id 0 e VAZIO de propósito: quem teve o Person
            -- revogado não pode passar a ter coisa nenhuma. `OR IGNORE` para um
            -- banco em que alguém já criou à mão um papel com esse nome — aí o
            -- @everyone fica ausente, e ausente lê como vazio.
            INSERT OR IGNORE INTO roles (id, name, permissions, denials, position)
                VALUES (0, '@everyone', '[]', '[]', 0);

            -- Transmitir tela espelha Falar: até aqui a tela era conferida
            -- pelo `may_speak`. Onde Falar é concedido, a tela é concedida;
            -- onde Falar é negado, a tela é restringida. Transmitir continua
            -- exatamente igual a falar até alguém separar.
            UPDATE roles SET permissions = json_insert(permissions, '$[#]', 'ShareScreen')
             WHERE EXISTS (SELECT 1 FROM json_each(roles.permissions) WHERE value = 'Speak')
               AND NOT EXISTS (SELECT 1 FROM json_each(roles.permissions) WHERE value = 'ShareScreen');
            UPDATE roles SET denials = json_insert(denials, '$[#]', 'ShareScreen')
             WHERE EXISTS (SELECT 1 FROM json_each(roles.denials) WHERE value = 'Speak')
               AND NOT EXISTS (SELECT 1 FROM json_each(roles.denials) WHERE value = 'ShareScreen');

            -- O Administrador vai para quem já concedia AS TREZE legadas — na
            -- prática, o Commander. Para as treze o efeito é idêntico; o que ele
            -- acrescenta são as permissões que ainda não existiam.
            UPDATE roles SET permissions = json_insert(permissions, '$[#]', 'Administrator')
             WHERE (SELECT COUNT(DISTINCT value) FROM json_each(roles.permissions)
                     WHERE value IN ('ViewVoiceRoom', 'EnterVoiceRoom', 'Speak', 'ReadChannel',
                                     'WriteChannel', 'RemoveMessage', 'MovePerson', 'Kick', 'Ban',
                                     'ManageVoiceRooms', 'ManageRoles', 'AdministerServer',
                                     'AttachFile')) = 13
               AND NOT EXISTS (SELECT 1 FROM json_each(roles.permissions) WHERE value = 'Administrator');

            -- Um id de cargo apagado nunca volta, pela razão da migração 17:
            -- o `minimum_*_role` de um canal apontaria para o cargo novo.
            INSERT OR IGNORE INTO maiores_ids (tabela, maior)
                VALUES ('roles', COALESCE((SELECT MAX(id) FROM roles), 0));
            CREATE TRIGGER roles_sobem_o_maior_id AFTER INSERT ON roles
            BEGIN
                UPDATE maiores_ids SET maior = MAX(maior, NEW.id) WHERE tabela = 'roles';
            END;

            -- A revisão do conjunto de cargos: sobe a cada mudança aceita, e
            -- todo verbo de gestão diz a que viu. Uma linha só.
            CREATE TABLE revisao_dos_cargos (
                id      INTEGER PRIMARY KEY CHECK (id = 1),
                revisao INTEGER NOT NULL
            ) STRICT;
            INSERT INTO revisao_dos_cargos (id, revisao) VALUES (1, 0);

            -- As permissões que cada MOD declara no `mod.json` (campo
            -- `permissoes`), gravadas ao habilitar, com os bytes que o hash
            -- cobre — a mesma razão das colunas da migração 12. Uma ação só é
            -- autorizável se estiver aqui E o MOD estiver ligado. Desligar não
            -- apaga: o ADR 0045 preserva os dados.
            CREATE TABLE mod_permissoes (
                mod_id TEXT    NOT NULL REFERENCES mods(id),
                acao   TEXT    NOT NULL,
                nome   TEXT    NOT NULL,
                todos  INTEGER NOT NULL DEFAULT 0 CHECK (todos IN (0, 1)),
                PRIMARY KEY (mod_id, acao)
            ) STRICT;
        "#,
    },
    Migration {
        version: 19,
        description: "stable account tags and full display names",
        sql: r#"
            ALTER TABLE people ADD COLUMN nickname_base TEXT NOT NULL DEFAULT '';
            ALTER TABLE people ADD COLUMN nickname_tag TEXT NOT NULL DEFAULT '';
            CREATE UNIQUE INDEX people_tag ON people(nickname_tag) WHERE nickname_tag <> '';
            UPDATE people SET nickname_base = nickname;
        "#,
    },
    // O PERFIS oficial (0.19) é a 20. A API 8 também nasceu na 20, e na fusão
    // (§8 de `docs/0.19/perfis-oficiais.md`) a dela virou a 21: só bancos de
    // desenvolvimento da `desenho/api-8-partes` chegaram à 20 de plataformas.
    Migration {
        version: 20,
        description: "perfis oficiais: o perfil público de cada pessoa e o livro da migração do MOD",
        sql: r#"
            -- Uma linha por pessoa. As imagens são endereçadas pelo SHA-256 e
            -- moram em disco, em `perfis/<hex>` ao lado do banco; aqui ficam só o
            -- hash, o tipo e o tamanho. `revisao` sobe a cada escrita, inclusive
            -- de imagem: é o que `GravarPerfil` confere.
            CREATE TABLE perfis (
                pessoa       INTEGER PRIMARY KEY REFERENCES people(id),
                revisao      INTEGER NOT NULL,
                nome_exibido TEXT    NOT NULL DEFAULT '',
                pronomes     TEXT    NOT NULL DEFAULT '',
                status       TEXT    NOT NULL DEFAULT '',
                bio          TEXT    NOT NULL DEFAULT '',
                cor          TEXT    NOT NULL DEFAULT '#f2521f',
                efeito       TEXT    NOT NULL DEFAULT 'nenhum'
                    CHECK (efeito IN ('nenhum','aurora','brilho','pulso')),
                foto_hash    BLOB, foto_tipo TEXT, foto_bytes INTEGER,
                capa_hash    BLOB, capa_tipo TEXT, capa_bytes INTEGER
            ) STRICT;

            -- O que a migração do MOD PERFIS fez com cada pessoa. Quem está aqui
            -- não é migrado de novo. Sem chave estrangeira de propósito: o livro
            -- guarda também o que não deu para trazer.
            CREATE TABLE perfis_migracao (
                pessoa         INTEGER PRIMARY KEY,
                revisao_no_mod INTEGER NOT NULL,
                -- 'trazida' | 'nenhuma' | 'falhou:<motivo>'
                foto           TEXT    NOT NULL,
                capa           TEXT    NOT NULL,
                avisada        INTEGER NOT NULL DEFAULT 0
            ) STRICT;
        "#,
    },
    // A API 8 nasceu na 20 da `desenho/api-8-partes`; na fusão com a 0.19 é a
    // 21 (ver a 20, acima).
    Migration {
        version: 21,
        description: "as plataformas em que cada MOD habilitado roda, para o catálogo dizer antes de baixar",
        sql: r#"
            -- API 8: o catálogo diz em que plataformas cada MOD roda, para o
            -- navegador não oferecer o que só o app executa.
            --
            -- Coluna, pela razão das migrações 14 e 16: ela é gravada no mesmo
            -- ato que grava o `hash`, e o catálogo lê só o banco — o pedido não
            -- vai ao disco por MOD.
            --
            -- **Nula é «não preenchida»**, como a `tema` da 16: uma linha
            -- gravada antes desta coluna não sabe, e esta migração não inventa
            -- o que o produto não sabe. Quem a preenche é a subida do servidor,
            -- na mesma passada e na mesma leitura do `mod.json` que preenchem
            -- a `api` e o `tema`; quem a regrava é habilitar o MOD. Até lá o
            -- catálogo diz as duas, que é o que um manifesto sem a chave diz.
            --
            -- O texto é o JSON da lista, como o catálogo a leva: `["app"]`.
            ALTER TABLE mods ADD COLUMN plataformas TEXT;
        "#,
    },
    // O convite VIP (ADR 0071). Colunas novas, e não uma tabela refeita: o
    // `expira_em NOT NULL` da 2 não sai sem `DROP TABLE`, que esta lista não
    // tem, e «sem prazo» cabe numa coluna própria sem mentir no prazo.
    Migration {
        version: 22,
        description: "convites de vários usos, que podem entrar direto, com prazo opcional, revogáveis e com a lista de quem entrou",
        sql: r#"
            -- Quantas pessoas o convite deixa entrar. **O padrão é 1**, e é o
            -- que todo convite que já existia era: de uso único.
            ALTER TABLE convites ADD COLUMN usos_maximos INTEGER NOT NULL DEFAULT 1
                CHECK (usos_maximos >= 1);
            -- Quantas já entraram. O `UPDATE` de consumo condiciona a esta
            -- coluna ser menor que `usos_maximos`, na mesma operação que a
            -- soma: é o que decide a corrida pelo último uso, como o
            -- `usado_em IS NULL` decidia a do uso único.
            ALTER TABLE convites ADD COLUMN usos_gastos INTEGER NOT NULL DEFAULT 0;
            -- 1 = quem chega com ele entra sem esperar a portaria (o VIP).
            -- **O padrão da coluna é 0**, que é como os convites que já
            -- existiam se comportam: passam pelo porteiro. O padrão de um
            -- convite **novo** é escolha da tela, e não desta coluna.
            ALTER TABLE convites ADD COLUMN entra_direto INTEGER NOT NULL DEFAULT 0
                CHECK (entra_direto IN (0, 1));
            -- 0 = sem prazo: `expira_em` fica com a hora da criação e não é
            -- lido. Os de antes têm prazo, o deles.
            ALTER TABLE convites ADD COLUMN tem_prazo INTEGER NOT NULL DEFAULT 1
                CHECK (tem_prazo IN (0, 1));
            -- Quando quem hospeda apertou REVOGAR. NULL enquanto vale.
            ALTER TABLE convites ADD COLUMN revogado_em INTEGER;

            -- Um convite já usado gastou o seu único uso.
            UPDATE convites SET usos_gastos = 1 WHERE usado_em IS NOT NULL;

            -- Quem entrou com cada convite. **O uso é por pessoa**, e a chave
            -- primária é isso: quem já entrou com o convite e volta com ele não
            -- gasta outro. A impressão é a da chave **provada** — a linha só é
            -- gravada depois da assinatura —, e o apelido é o que a pessoa
            -- pediu ao entrar, congelado como o da `portaria`.
            --
            -- Os convites gastos antes desta migração não têm linha aqui: não
            -- se sabe quem os gastou, e esta migração não inventa.
            CREATE TABLE convite_usos (
                token     TEXT    NOT NULL REFERENCES convites(token),
                impressao TEXT    NOT NULL,
                apelido   TEXT    NOT NULL DEFAULT '',
                usado_em  INTEGER NOT NULL,
                PRIMARY KEY (token, impressao)
            ) STRICT;
        "#,
    },
    // A opção de quem hospeda «aceitar entradas por ponte de amigos» (ADR
    // 0074, onda 4 do alcance). Uma linha na `configuracao` da 2, e não uma
    // coluna: é um interruptor do servidor, como a portaria.
    Migration {
        version: 23,
        description: "aceitar entradas pela ponte de amigos, ligada por padrão",
        sql: r#"
            -- **Ligada em todo banco**, novo ou antigo: é o padrão decidido
            -- (opção ii do desenho de alcance), e quem hospeda a desliga nas
            -- configurações. `OR IGNORE`: quem já decidiu não é desfeito.
            INSERT OR IGNORE INTO configuracao (chave, valor)
                VALUES ('entradas_pela_ponte', 'aceitas');
        "#,
    },
    // O servidor cego (ADR 0076). As chaves de estado (`cego`, `cego_grupo`,
    // `cego_epoca`, `cego_giro_pendente`, `cego_proximo_remetente`) moram na
    // `config` da 1, como o proprietário, e só são escritas quando o banco
    // nasce cego (`persistence::cego::nascer`): esta migração não decide nada
    // por um banco em claro. A 25 é do importador do Discord.
    Migration {
        version: 24,
        description: "o servidor cego: os envelopes das chaves por época, o material de cada pessoa e o envelope de cada convite com a chave",
        sql: r#"
            -- A chave de cada época selada para cada pessoa: o servidor guarda
            -- e entrega, e não abre. Nunca sobrescrita.
            CREATE TABLE IF NOT EXISTS cego_envelopes (
                epoca  INTEGER NOT NULL CHECK (epoca >= 1),
                pessoa INTEGER NOT NULL REFERENCES people(id),
                selado BLOB    NOT NULL,
                PRIMARY KEY (epoca, pessoa)
            ) STRICT;
            CREATE INDEX IF NOT EXISTS cego_envelopes_por_pessoa ON cego_envelopes (pessoa, epoca);

            -- O `material_e2ee` que a pessoa publicou no `Hello`, já conferido
            -- contra a identidade dela.
            CREATE TABLE IF NOT EXISTS cego_materiais (
                pessoa   INTEGER PRIMARY KEY REFERENCES people(id),
                material BLOB    NOT NULL
            ) STRICT;

            -- O envelope das chaves que um convite leva (o segredo que o abre
            -- vai só no link).
            CREATE TABLE IF NOT EXISTS cego_convites (
                token    TEXT PRIMARY KEY REFERENCES convites(token),
                envelope BLOB NOT NULL
            ) STRICT;
        "#,
    },
    // **Reservado: importador do Discord, adiado — ADR 0077.** A migração da
    // importação era a 25 e saiu da 2.0 antes de publicar (decisão do dono de
    // 03/12/2026; o código está no ramo `feat/importar-do-discord`). Fica
    // vazia só porque o executor exige números sem buraco
    // (`versions_start_at_one_and_never_skip`), e a 26 do servidor cego não
    // muda de número. Um banco que passou por esta 25 vazia não a roda de
    // novo: quando o importador voltar, a migração dele entra com um número
    // novo, e não aqui.
    Migration {
        version: 25,
        description: "reservado: importador do Discord, adiado (ADR 0077); não faz nada",
        sql: r#"
            -- Reservado: importador do Discord, adiado — ADR 0077. Sem SQL.
        "#,
    },
    // **A expulsão no servidor cego** (ADR 0076): quem foi expulso fica de
    // fora das chaves novas — das listas de giro, dos pedidos de entrega e dos
    // envelopes — até entrar de novo por um convite válido, que é o que
    // expulsar quer dizer. Era só da memória do processo, e um reinício do
    // `seeled` devolvia a chave a quem tinha sido expulso sem convite nenhum.
    // O banido não precisa disto: ele já sai pela tabela `bans`.
    //
    // `IF NOT EXISTS`, como as da 24: a tabela só é escrita num banco cego, e a
    // rebobinagem dos testes de migração a replaya sem tê-la largado.
    Migration {
        version: 26,
        description: "o servidor cego: quem foi expulso fica fora das chaves novas até voltar por convite",
        sql: r#"
            CREATE TABLE IF NOT EXISTS cego_expulsos (
                pessoa INTEGER PRIMARY KEY REFERENCES people(id)
            ) STRICT;
        "#,
    },
    // **A lista de quem tem a chave** (ADR 0076, protocolo 17): o registro
    // assinado de quem selou cada envelope, ao lado dele. O servidor só guarda
    // o que confere (a assinatura, quem assina é quem mandou, o resumo bate
    // com o envelope guardado), e nunca sobrescreve: o primeiro vale, como o
    // envelope. Os campos são os do `RegistroDaChave`, um por coluna, e é por
    // eles que o servidor devolve a lista; ele não consegue mudar nenhum sem
    // quebrar a assinatura.
    Migration {
        version: 27,
        description: "o servidor cego: o registro assinado de quem selou cada envelope (a lista de quem tem a chave)",
        sql: r#"
            CREATE TABLE IF NOT EXISTS cego_registros (
                epoca           INTEGER NOT NULL CHECK (epoca >= 1),
                pessoa          INTEGER NOT NULL REFERENCES people(id),
                identidade_para BLOB    NOT NULL,
                material_para   BLOB    NOT NULL,
                nome_para       TEXT    NOT NULL,
                por             INTEGER NOT NULL,
                identidade_por  BLOB    NOT NULL,
                quando          INTEGER NOT NULL,
                resumo          BLOB    NOT NULL,
                assinatura      BLOB    NOT NULL,
                PRIMARY KEY (epoca, pessoa)
            ) STRICT;
        "#,
    },
    // SEELE 2.0.3: a moldura Prisma da turma beta (`Efeito::Prisma`, no fio
    // 18). O `CHECK` da 20 não conhece um quinto efeito, e trocá-lo pediria
    // refazer a tabela (um `DROP`, que esta lista não aceita). Então a Prisma
    // grava `efeito = 'aurora'` e `prisma = 1`: um servidor de antes que abra
    // este banco lê a Aurora, que é o que a Prisma vira para quem não a
    // conhece.
    Migration {
        version: 28,
        description: "a moldura Prisma da turma beta, guardada como Aurora marcada",
        sql: r#"
            ALTER TABLE perfis ADD COLUMN prisma INTEGER NOT NULL DEFAULT 0
                CHECK (prisma IN (0, 1));
        "#,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_start_at_one_and_never_skip() {
        // A gap would make the runner's 'apply everything above the current
        // version' silently correct and impossible to reason about.
        for (index, migration) in MIGRATIONS.iter().enumerate() {
            assert_eq!(
                migration.version,
                index as i64 + 1,
                "migration {} is out of order",
                migration.description
            );
        }
    }

    #[test]
    fn every_migration_says_what_it_is_for() {
        assert!(MIGRATIONS.iter().all(|m| !m.description.is_empty()));
        assert!(MIGRATIONS.iter().all(|m| !m.sql.trim().is_empty()));
    }

    #[test]
    fn no_migration_contains_a_down_step() {
        // specs/04-servidor-seele.md: irreversible. A rollback run against a
        // database somebody has written to loses their messages, and the safe
        // recovery from a bad migration is a backup.
        for migration in MIGRATIONS {
            let sql = migration.sql.to_ascii_uppercase();
            assert!(!sql.contains("DROP TABLE"), "{}", migration.description);
            assert!(!sql.contains("DROP COLUMN"), "{}", migration.description);
        }
    }
}
