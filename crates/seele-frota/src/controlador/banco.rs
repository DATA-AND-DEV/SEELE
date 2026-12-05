//! O estado do controlador, em SQLite: os hosts e os servidores da frota.
//!
//! O banco é a verdade do controlador; a Vultr (os hosts) e as contas (os
//! servidores, para o painel) recebem cópias. Um controlador que cai e volta
//! continua de onde parou.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension as _};

use crate::contas::EstadoNaConta;
use crate::ordens::{IdDoServidor, PhcDaSenha, PortaDoServidor};

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS hosts (
    id TEXT PRIMARY KEY,
    ip TEXT,
    porta_do_agente INTEGER NOT NULL,
    estado TEXT NOT NULL,
    ficha TEXT,
    alfinete TEXT,
    criado_em INTEGER NOT NULL,
    vazio_desde INTEGER,
    servidores INTEGER NOT NULL DEFAULT 0,
    banda_do_mes INTEGER NOT NULL DEFAULT 0,
    cpu_por_mil INTEGER NOT NULL DEFAULT 0,
    carga_em INTEGER,
    disco_total INTEGER NOT NULL DEFAULT 0,
    disco_livre INTEGER NOT NULL DEFAULT 0,
    disco_dos_servidores INTEGER NOT NULL DEFAULT 0,
    do_dono INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS servidores (
    id TEXT PRIMARY KEY,
    conta TEXT NOT NULL,
    nome TEXT NOT NULL,
    host TEXT,
    porta INTEGER,
    codigo TEXT,
    estado TEXT NOT NULL,
    criado_em INTEGER NOT NULL,
    convite TEXT,
    convite_ate INTEGER,
    contas_em_dia INTEGER NOT NULL DEFAULT 0,
    aparencia_aplicada TEXT,
    anexos_teto INTEGER NOT NULL DEFAULT 0,
    trafego_franquia INTEGER,
    linha TEXT,
    porta_modo TEXT NOT NULL DEFAULT 'portao',
    senha_phc TEXT,
    aparencia_atual_enviada TEXT,
    mods_aplicados TEXT,
    mods_atuais_enviados TEXT
);
CREATE INDEX IF NOT EXISTS servidores_por_conta ON servidores (conta);
CREATE INDEX IF NOT EXISTS servidores_por_host ON servidores (host);
";

/// As colunas que chegaram depois do esquema primeiro (o disco e o host do
/// dono, na 2.0.2; a linha e o modo de entrar do servidor pedido, depois do
/// teste do dono de 04/12):
/// um banco de antes ganha cada uma na abertura.
///
/// O `senha_phc` é o hash da senha que o app calculou: fica só enquanto o
/// servidor nasce, e [`Banco::servidor_no_ar`] e [`Banco::mudar_estado`] o
/// apagam.
const COLUNAS_NOVAS: &[(&str, &str, &str)] = &[
    ("hosts", "disco_total", "INTEGER NOT NULL DEFAULT 0"),
    ("hosts", "disco_livre", "INTEGER NOT NULL DEFAULT 0"),
    (
        "hosts",
        "disco_dos_servidores",
        "INTEGER NOT NULL DEFAULT 0",
    ),
    ("servidores", "anexos_teto", "INTEGER NOT NULL DEFAULT 0"),
    ("hosts", "do_dono", "INTEGER NOT NULL DEFAULT 0"),
    ("servidores", "trafego_franquia", "INTEGER"),
    ("servidores", "linha", "TEXT"),
    ("servidores", "porta_modo", "TEXT NOT NULL DEFAULT 'portao'"),
    ("servidores", "senha_phc", "TEXT"),
    // A marca da última aparência real gravada nas contas (2.0.5).
    ("servidores", "aparencia_atual_enviada", "TEXT"),
    // O resumo da última ordem de MODs entregue ao agente e a marca do último
    // conjunto real gravado nas contas (2.0.6).
    ("servidores", "mods_aplicados", "TEXT"),
    ("servidores", "mods_atuais_enviados", "TEXT"),
];

fn acrescentar_colunas(c: &Connection) -> rusqlite::Result<()> {
    for (tabela, coluna, tipo) in COLUNAS_NOVAS {
        let tem: bool = c.query_row(
            &format!("SELECT COUNT(*) FROM pragma_table_info('{tabela}') WHERE name = ?1"),
            [coluna],
            |l| l.get::<_, i64>(0).map(|n| n > 0),
        )?;
        if !tem {
            c.execute_batch(&format!("ALTER TABLE {tabela} ADD COLUMN {coluna} {tipo}"))?;
        }
    }
    Ok(())
}

/// Em que pé um host está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoDoHost {
    /// Pedido à Vultr, esperando nascer e registrar.
    Pedido,
    /// Registrado: o alfinete está fixado.
    NoAr,
}

impl EstadoDoHost {
    fn texto(self) -> &'static str {
        match self {
            Self::Pedido => "pedido",
            Self::NoAr => "no_ar",
        }
    }

    fn do_texto(t: &str) -> Self {
        if t == "no_ar" {
            Self::NoAr
        } else {
            Self::Pedido
        }
    }
}

/// Um host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// O ID da Vultr.
    pub id: String,
    /// O IP, quando a Vultr já deu.
    pub ip: Option<String>,
    /// A porta do agente.
    pub porta_do_agente: u16,
    /// O estado.
    pub estado: EstadoDoHost,
    /// A ficha de registro, em hex, enquanto [`EstadoDoHost::Pedido`].
    pub ficha: Option<String>,
    /// O alfinete do agente, em hex, depois do registro.
    pub alfinete: Option<String>,
    /// Quando foi pedido.
    pub criado_em: u64,
    /// Desde quando está sem servidor nenhum.
    pub vazio_desde: Option<u64>,
    /// A última carga lida: servidores segundo o agente.
    pub servidores_no_agente: u32,
    /// A última carga lida: bytes no mês.
    pub banda_do_mes: u64,
    /// A última carga lida: CPU.
    pub cpu_por_mil: u32,
    /// A última carga lida: o disco.
    pub disco: crate::ordens::Disco,
    /// **Do dono**: um host adotado (`seele-frota adotar-host`), que a frota
    /// não pediu à Vultr. O controlador registra pelo IP anotado, sem
    /// perguntar à Vultr, e **nunca** o devolve: nem vazio, nem sem registrar.
    pub do_dono: bool,
}

/// Um servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Servidor {
    /// O identificador.
    pub id: IdDoServidor,
    /// A conta titular, 64 hex.
    pub conta: String,
    /// O nome que a pessoa deu.
    pub nome: String,
    /// O host, quando já há um.
    pub host: Option<String>,
    /// A porta UDP no host.
    pub porta: Option<u16>,
    /// O código do servidor (ADR 0069).
    pub codigo: Option<String>,
    /// O estado.
    pub estado: EstadoNaConta,
    /// Quando foi pedido.
    pub criado_em: u64,
    /// O convite de dono, até ser entregue (ou vencer).
    pub convite: Option<String>,
    /// Até quando o convite fica guardado.
    pub convite_ate: Option<u64>,
    /// Se a última mudança já foi gravada nas contas.
    pub contas_em_dia: bool,
    /// O resumo da última aparência entregue ao agente.
    pub aparencia_aplicada: Option<String>,
    /// O teto de anexos, em bytes, com que o servidor nasce (vem do plano).
    pub anexos_teto: u64,
    /// A franquia de tráfego por mês do uso justo, em bytes (vem do plano);
    /// `None` sem franquia (ou um servidor de antes dela).
    pub trafego_franquia: Option<u64>,
    /// A linha de servidor com que nasceu; `None` num servidor de antes dela.
    pub linha: Option<String>,
    /// Quem pode entrar: `portao` ou `senha` (o padrão de um de antes é
    /// `portao`, embora ele tenha nascido sem modo decidido).
    pub porta_modo: String,
    /// O hash da senha, só enquanto o servidor nasce.
    pub senha_phc: Option<PhcDaSenha>,
    /// A marca (SHA-256 do JSON) da última aparência real gravada nas
    /// contas: a frota só grava de novo quando ela muda.
    pub aparencia_atual_enviada: Option<String>,
    /// O resumo (SHA-256 do texto) da última ordem de MODs entregue ao
    /// agente, ou recusada aqui: não vai de novo a cada passo.
    pub mods_aplicados: Option<String>,
    /// A marca (SHA-256 do JSON) do último conjunto de MODs real gravado nas
    /// contas.
    pub mods_atuais_enviados: Option<String>,
}

impl Servidor {
    /// O modo de entrar a mandar ao agente. Um servidor `senha` sem o hash
    /// (não acontece pelo controlador: o hash só sai quando ele nasce) cai no
    /// portão, o mais fechado dos dois, e o controlador avisa.
    #[must_use]
    pub fn porta_de_entrar(&self) -> Option<PortaDoServidor> {
        match (self.porta_modo.as_str(), &self.senha_phc) {
            ("senha", Some(phc)) => Some(PortaDoServidor::Senha {
                senha_phc: phc.clone(),
            }),
            ("senha", None) => None,
            _ => Some(PortaDoServidor::Portao),
        }
    }
}

/// O banco.
#[derive(Debug)]
pub struct Banco(Connection);

fn host_da_linha(l: &rusqlite::Row<'_>) -> rusqlite::Result<Host> {
    Ok(Host {
        id: l.get(0)?,
        ip: l.get(1)?,
        porta_do_agente: l.get(2)?,
        estado: EstadoDoHost::do_texto(&l.get::<_, String>(3)?),
        ficha: l.get(4)?,
        alfinete: l.get(5)?,
        criado_em: l.get(6)?,
        vazio_desde: l.get(7)?,
        servidores_no_agente: l.get(8)?,
        banda_do_mes: l.get(9)?,
        cpu_por_mil: l.get(10)?,
        disco: crate::ordens::Disco {
            total: l.get(11)?,
            livre: l.get(12)?,
            dos_servidores: l.get(13)?,
        },
        do_dono: l.get::<_, i64>(14)? != 0,
    })
}

const COLUNAS_DO_HOST: &str = "id, ip, porta_do_agente, estado, ficha, alfinete, criado_em, \
     vazio_desde, servidores, banda_do_mes, cpu_por_mil, disco_total, disco_livre, \
     disco_dos_servidores, do_dono";

fn servidor_da_linha(l: &rusqlite::Row<'_>) -> rusqlite::Result<Servidor> {
    let id: String = l.get(0)?;
    let estado: String = l.get(6)?;
    Ok(Servidor {
        id: IdDoServidor::novo(&id).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                "id torto".into(),
            )
        })?,
        conta: l.get(1)?,
        nome: l.get(2)?,
        host: l.get(3)?,
        porta: l.get(4)?,
        codigo: l.get(5)?,
        estado: EstadoNaConta::do_texto(&estado).unwrap_or(EstadoNaConta::Criando),
        criado_em: l.get(7)?,
        convite: l.get(8)?,
        convite_ate: l.get(9)?,
        contas_em_dia: l.get::<_, i64>(10)? != 0,
        aparencia_aplicada: l.get(11)?,
        anexos_teto: l.get(12)?,
        trafego_franquia: l.get(13)?,
        linha: l.get(14)?,
        porta_modo: l.get(15)?,
        // Um hash torto no banco (só à mão) não vira senha: some.
        senha_phc: l
            .get::<_, Option<String>>(16)?
            .and_then(|t| PhcDaSenha::novo(&t)),
        aparencia_atual_enviada: l.get(17)?,
        mods_aplicados: l.get(18)?,
        mods_atuais_enviados: l.get(19)?,
    })
}

const COLUNAS_DO_SERVIDOR: &str = "id, conta, nome, host, porta, codigo, estado, criado_em, \
     convite, convite_ate, contas_em_dia, aparencia_aplicada, anexos_teto, trafego_franquia, \
     linha, porta_modo, senha_phc, aparencia_atual_enviada, mods_aplicados, \
     mods_atuais_enviados";

impl Banco {
    /// Abre (ou cria) o banco em `caminho`.
    ///
    /// # Errors
    ///
    /// O SQLite não abriu.
    pub fn abrir(caminho: &Path) -> rusqlite::Result<Self> {
        let c = Connection::open(caminho)?;
        c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        c.execute_batch(ESQUEMA)?;
        acrescentar_colunas(&c)?;
        Ok(Self(c))
    }

    /// Um banco em memória (os testes).
    ///
    /// # Errors
    ///
    /// O SQLite não abriu.
    pub fn em_memoria() -> rusqlite::Result<Self> {
        let c = Connection::open_in_memory()?;
        c.execute_batch(ESQUEMA)?;
        Ok(Self(c))
    }

    /// Anota um host recém-pedido à Vultr.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn novo_host(
        &self,
        id: &str,
        porta: u16,
        ficha_hex: &str,
        agora: u64,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO hosts (id, porta_do_agente, estado, ficha, criado_em, vazio_desde)
             VALUES (?1, ?2, 'pedido', ?3, ?4, ?4)",
            params![id, porta, ficha_hex, agora],
        )?;
        Ok(())
    }

    /// Anota um host **adotado**: um que já existe, com o IP sabido e a ficha
    /// que o script de provisionamento leva (`do_dono`). Ele fica `pedido`
    /// até o registro, como o da Vultr.
    ///
    /// # Errors
    ///
    /// O SQLite recusou: o id já existe.
    pub fn adotar_host(
        &self,
        id: &str,
        ip: &str,
        porta: u16,
        ficha_hex: &str,
        agora: u64,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO hosts (id, ip, porta_do_agente, estado, ficha, criado_em, vazio_desde, do_dono)
             VALUES (?1, ?2, ?3, 'pedido', ?4, ?5, ?5, 1)",
            params![id, ip, porta, ficha_hex, agora],
        )?;
        Ok(())
    }

    /// Troca a ficha de um host adotado que ainda não registrou (adotar de
    /// novo, com um script novo). Devolve se havia um host assim.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn nova_ficha_do_adotado(&self, id: &str, ficha_hex: &str) -> rusqlite::Result<bool> {
        let mudou = self.0.execute(
            "UPDATE hosts SET ficha = ?2 WHERE id = ?1 AND do_dono = 1 AND estado = 'pedido'",
            params![id, ficha_hex],
        )?;
        Ok(mudou > 0)
    }

    /// Todos os hosts.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn hosts(&self) -> rusqlite::Result<Vec<Host>> {
        let mut s = self.0.prepare(&format!(
            "SELECT {COLUNAS_DO_HOST} FROM hosts ORDER BY criado_em, id"
        ))?;
        let linhas = s.query_map([], host_da_linha)?;
        linhas.collect()
    }

    /// Um host.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn host(&self, id: &str) -> rusqlite::Result<Option<Host>> {
        self.0
            .query_row(
                &format!("SELECT {COLUNAS_DO_HOST} FROM hosts WHERE id = ?1"),
                [id],
                host_da_linha,
            )
            .optional()
    }

    /// O host nasceu e registrou: guarda o IP e o alfinete, esquece a ficha.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn host_registrado(&self, id: &str, ip: &str, alfinete_hex: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE hosts SET ip = ?2, alfinete = ?3, ficha = NULL, estado = ?4 WHERE id = ?1",
            params![id, ip, alfinete_hex, EstadoDoHost::NoAr.texto()],
        )?;
        Ok(())
    }

    /// A carga lida do agente.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn carga(
        &self,
        id: &str,
        carga: &crate::ordens::Carga,
        agora: u64,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE hosts SET servidores = ?2, banda_do_mes = ?3, cpu_por_mil = ?4, carga_em = ?5,
             disco_total = ?6, disco_livre = ?7, disco_dos_servidores = ?8
             WHERE id = ?1",
            params![
                id,
                carga.servidores,
                carga.banda_do_mes,
                carga.cpu_por_mil,
                agora,
                carga.disco.total,
                carga.disco.livre,
                carga.disco.dos_servidores,
            ],
        )?;
        Ok(())
    }

    /// Marca (ou desmarca) desde quando o host está vazio.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn vazio_desde(&self, id: &str, desde: Option<u64>) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE hosts SET vazio_desde = ?2 WHERE id = ?1",
            params![id, desde],
        )?;
        Ok(())
    }

    /// Esquece um host (devolvido à Vultr).
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn esquecer_host(&self, id: &str) -> rusqlite::Result<()> {
        self.0.execute("DELETE FROM hosts WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Quantos servidores ocupam o host (todos menos os apagados).
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn ocupacao(&self, host: &str) -> rusqlite::Result<u32> {
        self.0.query_row(
            "SELECT COUNT(*) FROM servidores WHERE host = ?1 AND estado != 'apagado'",
            [host],
            |l| l.get(0),
        )
    }

    /// A soma do pior caso de disco dos servidores do host que não estão
    /// apagados (os que dormem guardam os dados): o teto de anexos de cada um
    /// (`padrao` para um servidor anotado sem teto) mais `reserva`.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn comprometido(&self, host: &str, padrao: u64, reserva: u64) -> rusqlite::Result<u64> {
        let (anexos, quantos): (u64, u64) = self.0.query_row(
            "SELECT COALESCE(SUM(CASE WHEN anexos_teto > 0 THEN anexos_teto ELSE ?2 END), 0),
                    COUNT(*)
             FROM servidores WHERE host = ?1 AND estado != 'apagado'",
            params![host, padrao],
            |l| Ok((l.get(0)?, l.get(1)?)),
        )?;
        Ok(anexos.saturating_add(quantos.saturating_mul(reserva)))
    }

    /// Anota um servidor pedido, com o teto de anexos do plano.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    #[allow(clippy::too_many_arguments)]
    pub fn novo_servidor(
        &self,
        id: &IdDoServidor,
        conta: &str,
        nome: &str,
        anexos_teto: u64,
        trafego_franquia: Option<u64>,
        agora: u64,
        linha: Option<&str>,
        porta: &PortaDoServidor,
    ) -> rusqlite::Result<()> {
        let senha_phc = match porta {
            PortaDoServidor::Portao => None,
            PortaDoServidor::Senha { senha_phc } => Some(senha_phc.como_texto()),
        };
        self.0.execute(
            "INSERT INTO servidores (id, conta, nome, estado, criado_em, anexos_teto,
                                     trafego_franquia, linha, porta_modo, senha_phc)
             VALUES (?1, ?2, ?3, 'criando', ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id.como_texto(),
                conta,
                nome,
                agora,
                anexos_teto,
                trafego_franquia,
                linha,
                porta.modo(),
                senha_phc
            ],
        )?;
        Ok(())
    }

    /// Um servidor.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn servidor(&self, id: &IdDoServidor) -> rusqlite::Result<Option<Servidor>> {
        self.0
            .query_row(
                &format!("SELECT {COLUNAS_DO_SERVIDOR} FROM servidores WHERE id = ?1"),
                [id.como_texto()],
                servidor_da_linha,
            )
            .optional()
    }

    /// Os servidores, todos ou de uma conta.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn servidores(&self, conta: Option<&str>) -> rusqlite::Result<Vec<Servidor>> {
        let mut s = self.0.prepare(&format!(
            "SELECT {COLUNAS_DO_SERVIDOR} FROM servidores
             WHERE (?1 IS NULL OR conta = ?1) ORDER BY criado_em, id"
        ))?;
        let linhas = s.query_map([conta], servidor_da_linha)?;
        linhas.collect()
    }

    /// Quantos servidores da conta contam na cota (todos menos os apagados).
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn na_cota(&self, conta: &str) -> rusqlite::Result<u32> {
        self.0.query_row(
            "SELECT COUNT(*) FROM servidores WHERE conta = ?1 AND estado != 'apagado'",
            [conta],
            |l| l.get(0),
        )
    }

    /// O servidor nasceu num host: guarda tudo e o convite até `convite_ate`.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    #[allow(clippy::too_many_arguments)]
    pub fn servidor_no_ar(
        &self,
        id: &IdDoServidor,
        host: &str,
        porta: u16,
        codigo: Option<&str>,
        convite: &str,
        convite_ate: u64,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET host = ?2, porta = ?3, codigo = ?4, convite = ?5, convite_ate = ?6,
             estado = 'no_ar', contas_em_dia = 0, senha_phc = NULL WHERE id = ?1",
            params![id.como_texto(), host, porta, codigo, convite, convite_ate],
        )?;
        Ok(())
    }

    /// Muda o estado (e marca as contas como atrasadas).
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn mudar_estado(&self, id: &IdDoServidor, estado: EstadoNaConta) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET estado = ?2, contas_em_dia = 0, senha_phc = NULL WHERE id = ?1",
            params![id.como_texto(), estado.como_texto()],
        )?;
        Ok(())
    }

    /// Tira o convite (entregue, ou vencido).
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn tirar_convite(&self, id: &IdDoServidor) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET convite = NULL, convite_ate = NULL WHERE id = ?1",
            [id.como_texto()],
        )?;
        Ok(())
    }

    /// Tira os convites vencidos.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn tirar_convites_vencidos(&self, agora: u64) -> rusqlite::Result<usize> {
        self.0.execute(
            "UPDATE servidores SET convite = NULL, convite_ate = NULL
             WHERE convite IS NOT NULL AND convite_ate <= ?1",
            [agora],
        )
    }

    /// As contas já sabem da última mudança.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn contas_em_dia(&self, id: &IdDoServidor) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET contas_em_dia = 1 WHERE id = ?1",
            [id.como_texto()],
        )?;
        Ok(())
    }

    /// Anota a última aparência real gravada nas contas.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn aparencia_atual_enviada(&self, id: &IdDoServidor, marca: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET aparencia_atual_enviada = ?2 WHERE id = ?1",
            params![id.como_texto(), marca],
        )?;
        Ok(())
    }

    /// Anota a última ordem de MODs entregue (ou recusada aqui).
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn mods_aplicados(&self, id: &IdDoServidor, resumo: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET mods_aplicados = ?2 WHERE id = ?1",
            params![id.como_texto(), resumo],
        )?;
        Ok(())
    }

    /// Anota o último conjunto de MODs real gravado nas contas.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn mods_atuais_enviados(&self, id: &IdDoServidor, marca: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET mods_atuais_enviados = ?2 WHERE id = ?1",
            params![id.como_texto(), marca],
        )?;
        Ok(())
    }

    /// Anota a última aparência entregue.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn aparencia_aplicada(&self, id: &IdDoServidor, resumo: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE servidores SET aparencia_aplicada = ?2 WHERE id = ?1",
            params![id.como_texto(), resumo],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_banco_de_antes_do_disco_ganha_as_colunas() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("controlador.db");
        {
            let c = Connection::open(&caminho).unwrap();
            c.execute_batch(
                "CREATE TABLE hosts (id TEXT PRIMARY KEY, ip TEXT, porta_do_agente INTEGER NOT NULL,
                 estado TEXT NOT NULL, ficha TEXT, alfinete TEXT, criado_em INTEGER NOT NULL,
                 vazio_desde INTEGER, servidores INTEGER NOT NULL DEFAULT 0,
                 banda_do_mes INTEGER NOT NULL DEFAULT 0, cpu_por_mil INTEGER NOT NULL DEFAULT 0,
                 carga_em INTEGER);
                 CREATE TABLE servidores (id TEXT PRIMARY KEY, conta TEXT NOT NULL,
                 nome TEXT NOT NULL, host TEXT, porta INTEGER, codigo TEXT, estado TEXT NOT NULL,
                 criado_em INTEGER NOT NULL, convite TEXT, convite_ate INTEGER,
                 contas_em_dia INTEGER NOT NULL DEFAULT 0, aparencia_aplicada TEXT);
                 INSERT INTO hosts (id, porta_do_agente, estado, criado_em) VALUES ('h', 1, 'no_ar', 0);
                 INSERT INTO servidores (id, conta, nome, host, estado, criado_em)
                 VALUES ('00000000000000000000000000000000', 'c', 'n', 'h', 'no_ar', 0);",
            )
            .unwrap();
        }
        let b = Banco::abrir(&caminho).unwrap();
        assert_eq!(b.hosts().unwrap()[0].disco, crate::ordens::Disco::default());
        // O servidor de antes da linha e do modo: sem linha, portão, sem hash.
        let antigo = b
            .servidor(&IdDoServidor::novo(&"0".repeat(32)).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            (antigo.linha, antigo.porta_modo.as_str(), antigo.senha_phc),
            (None, "portao", None)
        );
        // E sem aparência real gravada nas contas (2.0.5): a primeira leitura
        // do agente a grava.
        assert_eq!(antigo.aparencia_atual_enviada, None);
        b.aparencia_atual_enviada(&antigo.id, "marca").unwrap();
        assert_eq!(
            b.servidor(&antigo.id)
                .unwrap()
                .unwrap()
                .aparencia_atual_enviada
                .as_deref(),
            Some("marca")
        );
        // O servidor de antes, sem teto anotado, conta com o padrão.
        assert_eq!(b.comprometido("h", 5, 1).unwrap(), 6);
        // Abrir de novo não tenta acrescentar outra vez.
        drop(b);
        Banco::abrir(&caminho).unwrap();
    }

    #[test]
    fn o_hash_da_senha_so_fica_ate_o_servidor_nascer() {
        let b = Banco::em_memoria().unwrap();
        let id = |c: char| IdDoServidor::novo(&c.to_string().repeat(32)).unwrap();
        let phc = PhcDaSenha::novo(crate::ordens::testes::PHC).unwrap();
        let senha = PortaDoServidor::Senha {
            senha_phc: phc.clone(),
        };
        b.novo_servidor(&id('1'), "c", "a", 10, None, 0, Some("2"), &senha)
            .unwrap();
        let s = b.servidor(&id('1')).unwrap().unwrap();
        assert_eq!(s.linha.as_deref(), Some("2"));
        assert_eq!(s.porta_modo, "senha");
        assert_eq!(s.porta_de_entrar(), Some(senha.clone()));
        // O `Debug` do servidor não leva o hash.
        assert!(!format!("{s:?}").contains("argon2"), "{s:?}");
        b.servidor_no_ar(&id('1'), "h", 9000, None, "seele://x", 1)
            .unwrap();
        let s = b.servidor(&id('1')).unwrap().unwrap();
        assert_eq!(
            (s.porta_modo.as_str(), s.senha_phc.as_ref()),
            ("senha", None)
        );
        let guardado: Option<String> =
            b.0.query_row("SELECT senha_phc FROM servidores", [], |l| l.get(0))
                .unwrap();
        assert_eq!(guardado, None, "o hash ficou no banco do controlador");
        // Um `senha` sem hash (só à mão) não vira servidor aberto.
        assert_eq!(s.porta_de_entrar(), None);
        b.novo_servidor(&id('2'), "c", "b", 10, None, 0, None, &senha)
            .unwrap();
        b.mudar_estado(&id('2'), EstadoNaConta::Apagado).unwrap();
        assert_eq!(b.servidor(&id('2')).unwrap().unwrap().senha_phc, None);
    }

    #[test]
    fn o_comprometido_soma_o_pior_caso_menos_os_apagados() {
        let b = Banco::em_memoria().unwrap();
        let id = |c: char| IdDoServidor::novo(&c.to_string().repeat(32)).unwrap();
        let portao = PortaDoServidor::Portao;
        b.novo_servidor(&id('1'), "c", "a", 10, Some(300), 0, None, &portao)
            .unwrap();
        b.novo_servidor(&id('2'), "c", "b", 20, None, 0, None, &portao)
            .unwrap();
        b.novo_servidor(&id('3'), "c", "c", 40, None, 0, None, &portao)
            .unwrap();
        assert_eq!(b.comprometido("h", 5, 1).unwrap(), 0, "ainda sem host");
        for (i, c) in ['1', '2', '3'].into_iter().enumerate() {
            b.servidor_no_ar(&id(c), "h", 9000 + i as u16, None, "x", 1)
                .unwrap();
        }
        b.mudar_estado(&id('2'), EstadoNaConta::Dormindo).unwrap();
        b.mudar_estado(&id('3'), EstadoNaConta::Apagado).unwrap();
        assert_eq!(b.comprometido("h", 5, 1).unwrap(), 10 + 20 + 2);
        assert_eq!(b.servidor(&id('1')).unwrap().unwrap().anexos_teto, 10);
        assert_eq!(
            b.servidor(&id('1')).unwrap().unwrap().trafego_franquia,
            Some(300)
        );
        assert_eq!(
            b.servidor(&id('2')).unwrap().unwrap().trafego_franquia,
            None
        );
    }
}
