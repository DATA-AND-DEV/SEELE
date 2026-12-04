//! O estado do controlador, em SQLite: os hosts e os servidores da frota.
//!
//! O banco é a verdade do controlador; a Vultr (os hosts) e as contas (os
//! servidores, para o painel) recebem cópias. Um controlador que cai e volta
//! continua de onde parou.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension as _};

use crate::contas::EstadoNaConta;
use crate::ordens::IdDoServidor;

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
    carga_em INTEGER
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
    aparencia_aplicada TEXT
);
CREATE INDEX IF NOT EXISTS servidores_por_conta ON servidores (conta);
CREATE INDEX IF NOT EXISTS servidores_por_host ON servidores (host);
";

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
    })
}

const COLUNAS_DO_HOST: &str = "id, ip, porta_do_agente, estado, ficha, alfinete, criado_em, \
     vazio_desde, servidores, banda_do_mes, cpu_por_mil";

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
    })
}

const COLUNAS_DO_SERVIDOR: &str = "id, conta, nome, host, porta, codigo, estado, criado_em, \
     convite, convite_ate, contas_em_dia, aparencia_aplicada";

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
            "UPDATE hosts SET servidores = ?2, banda_do_mes = ?3, cpu_por_mil = ?4, carga_em = ?5
             WHERE id = ?1",
            params![
                id,
                carga.servidores,
                carga.banda_do_mes,
                carga.cpu_por_mil,
                agora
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

    /// Anota um servidor pedido.
    ///
    /// # Errors
    ///
    /// O SQLite recusou.
    pub fn novo_servidor(
        &self,
        id: &IdDoServidor,
        conta: &str,
        nome: &str,
        agora: u64,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO servidores (id, conta, nome, estado, criado_em) VALUES (?1, ?2, ?3, 'criando', ?4)",
            params![id.como_texto(), conta, nome, agora],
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
             estado = 'no_ar', contas_em_dia = 0 WHERE id = ?1",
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
            "UPDATE servidores SET estado = ?2, contas_em_dia = 0 WHERE id = ?1",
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
