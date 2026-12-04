//! **O teto da tela deste servidor**: o uso justo de tráfego da VPS do SEELE.
//!
//! Desenho de hospedagem, nomes e Premium (decisão do dono, 04/12/2026): um
//! servidor na VPS do SEELE que passou da franquia de tráfego do mês transmite
//! a tela em 720p a 30 quadros até o mês virar. Nada é cortado; voz e texto
//! seguem iguais. Quem mede e decide é a frota (`seele-frota`); quem grava é o
//! agente dela, com `seeled tela-teto 720p30` (ou `livre`), o mesmo caminho do
//! `seeled anexos`. Quem hospeda em casa nunca tem teto: sem a chave, é livre.
//!
//! # Por que na `configuracao`, e lido com o servidor de pé
//!
//! Pela razão que [`super::attachments::QUOTA_KEY`] dá: é configuração que muda
//! em tempo de execução e precisa sobreviver a reinício. Diferente do teto de
//! anexos, este **muda com o servidor no ar** (a franquia acaba no meio de uma
//! noite), e reiniciar o servidor para isso derrubaria todo mundo. O agente
//! grava por outro processo (o SQLite em WAL aceita), e o servidor relê a chave
//! a cada [`crate::tela::RELEITURA_DO_TETO`] e avisa quem está dentro.
//!
//! # O fim vai junto
//!
//! O valor é `«altura» «quadros» «até»`, com o instante (segundos UNIX) em que o
//! teto sai: o 1º dia do mês seguinte, à 00:00 UTC, quando a franquia vira.
//! Passado o `até`, o servidor trata o teto como livre **sozinho**, sem esperar
//! a frota: um controlador fora do ar na virada do mês não deixa ninguém em
//! 720p um dia a mais.

use anyhow::Result;
use rusqlite::{params, OptionalExtension as _};

use super::Persistence;

/// Onde o teto mora na tabela `configuracao`.
pub const CHAVE: &str = "tela_teto";

/// O teto da tela: até que altura, quantos quadros, e até quando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TetoDaTela {
    /// A altura máxima, em pixels.
    pub altura: u16,
    /// Os quadros por segundo no máximo.
    pub quadros: u8,
    /// Quando o teto sai, em segundos UNIX.
    pub ate: u64,
}

impl TetoDaTela {
    /// O teto do uso justo (`seele_proto::degraus::TETO_DO_USO_JUSTO`, 720p a
    /// 30) até o começo do mês seguinte a `agora`.
    #[must_use]
    pub fn do_uso_justo(agora: u64) -> Self {
        let (altura, quadros) = seele_proto::degraus::TETO_DO_USO_JUSTO;
        Self {
            altura: u16::try_from(altura).unwrap_or(u16::MAX),
            quadros: u8::try_from(quadros).unwrap_or(u8::MAX),
            ate: inicio_do_mes_seguinte(agora),
        }
    }

    /// Se ainda vale em `agora`.
    #[must_use]
    pub const fn vale(&self, agora: u64) -> bool {
        agora < self.ate
    }

    fn em_texto(self) -> String {
        format!("{} {} {}", self.altura, self.quadros, self.ate)
    }

    fn do_texto(texto: &str) -> Option<Self> {
        let mut partes = texto.split_whitespace();
        let teto = Self {
            altura: partes.next()?.parse().ok()?,
            quadros: partes.next()?.parse().ok()?,
            ate: partes.next()?.parse().ok()?,
        };
        (partes.next().is_none() && teto.altura > 0 && teto.quadros > 0).then_some(teto)
    }
}

/// O quadro que diz este teto às sessões (`ServerMessage::TetoDaTela`,
/// protocolo 18); `None` vira o livre, tudo zero.
#[must_use]
pub fn mensagem(teto: Option<TetoDaTela>) -> seele_proto::control::ServerMessage {
    let TetoDaTela {
        altura,
        quadros,
        ate,
    } = teto.unwrap_or(TetoDaTela {
        altura: 0,
        quadros: 0,
        ate: 0,
    });
    seele_proto::control::ServerMessage::TetoDaTela {
        altura,
        quadros,
        ate,
    }
}

/// O começo (00:00 UTC do dia 1) do mês seguinte ao de `agora`, em segundos
/// UNIX.
#[must_use]
pub fn inicio_do_mes_seguinte(agora: u64) -> u64 {
    let dias = i64::try_from(agora / 86_400).unwrap_or(i64::MAX);
    let (ano, mes, _) = civil_de_dias(dias);
    let (ano, mes) = if mes == 12 {
        (ano + 1, 1)
    } else {
        (ano, mes + 1)
    };
    u64::try_from(dias_de_civil(ano, mes, 1)).unwrap_or(0) * 86_400
}

/// Dias desde 1970-01-01 para (ano, mês, dia), pelo algoritmo de Howard
/// Hinnant (`civil_from_days`), sem dependência de calendário.
fn civil_de_dias(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(mes <= 2), mes, dia)
}

/// O inverso de [`civil_de_dias`] (`days_from_civil`).
fn dias_de_civil(ano: i64, mes: i64, dia: i64) -> i64 {
    let ano = if mes <= 2 { ano - 1 } else { ano };
    let era = ano.div_euclid(400);
    let yoe = ano.rem_euclid(400);
    let mp = if mes > 2 { mes - 3 } else { mes + 9 };
    let doy = (153 * mp + 2) / 5 + dia - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `720p30`, `720p` (30 quadros) ou `720` → (altura, quadros); `None` se não
/// é isso. É o que `seeled tela-teto` aceita.
#[must_use]
pub fn ler_degrau(texto: &str) -> Option<(u16, u8)> {
    let texto = texto.trim().to_ascii_lowercase();
    let (altura, quadros) = match texto.split_once('p') {
        Some((altura, "")) => (altura, "30"),
        Some((altura, quadros)) => (altura, quadros),
        None => (texto.as_str(), "30"),
    };
    let altura: u16 = altura.parse().ok()?;
    let quadros: u8 = quadros.parse().ok()?;
    let cabe =
        (1..=seele_proto::screen::MAX_SCREEN_SIDE).contains(&altura) && (1..=60).contains(&quadros);
    cabe.then_some((altura, quadros))
}

/// O teto gravado, vencido ou não; `None` sem teto (ou com um valor que não se
/// lê, que é tratado como livre e dito no registro por quem chama).
///
/// # Errors
///
/// O erro do banco.
pub fn ler(persistence: &Persistence) -> Result<Option<TetoDaTela>> {
    let valor: Option<String> = persistence
        .connection()
        .query_row(
            "SELECT CAST(valor AS TEXT) FROM configuracao WHERE chave = ?1",
            [CHAVE],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(valor.as_deref().and_then(TetoDaTela::do_texto))
}

/// O teto que vale em `agora`: o gravado, se ainda não venceu.
///
/// # Errors
///
/// O erro do banco.
pub fn vigente(persistence: &Persistence, agora: u64) -> Result<Option<TetoDaTela>> {
    Ok(ler(persistence)?.filter(|teto| teto.vale(agora)))
}

/// Grava o teto, ou o tira (`None`, livre).
///
/// # Errors
///
/// O erro do banco.
pub fn gravar(persistence: &Persistence, teto: Option<TetoDaTela>) -> Result<()> {
    match teto {
        Some(teto) => {
            persistence.connection().execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![CHAVE, teto.em_texto()],
            )?;
        }
        None => {
            persistence
                .connection()
                .execute("DELETE FROM configuracao WHERE chave = ?1", [CHAVE])?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]
mod testes {
    use super::*;

    /// 2026-12-04 12:00 UTC.
    const DIA_4: u64 = 1_796_385_600;
    /// 2027-01-01 00:00 UTC.
    const JANEIRO: u64 = 1_798_761_600;

    #[test]
    fn o_mes_seguinte_vira_o_ano_e_respeita_fevereiro() {
        assert_eq!(inicio_do_mes_seguinte(DIA_4), JANEIRO);
        // 31/12 às 23:59:59 ainda é dezembro.
        assert_eq!(inicio_do_mes_seguinte(JANEIRO - 1), JANEIRO);
        // 1º de janeiro à 00:00 já é janeiro: o seguinte é fevereiro.
        assert_eq!(inicio_do_mes_seguinte(JANEIRO), JANEIRO + 31 * 86_400);
        // Fevereiro de 2028 (bissexto) tem 29 dias.
        let dia = |a, m, d| u64::try_from(dias_de_civil(a, m, d)).unwrap() * 86_400;
        assert_eq!(dia(2027, 1, 1), JANEIRO);
        assert_eq!(inicio_do_mes_seguinte(dia(2028, 2, 10)), dia(2028, 3, 1));
        assert_eq!(dia(2028, 3, 1) - dia(2028, 2, 1), 29 * 86_400);
        assert_eq!(inicio_do_mes_seguinte(dia(2027, 2, 28)), dia(2027, 3, 1));
        assert_eq!(inicio_do_mes_seguinte(0), 31 * 86_400);
    }

    #[test]
    fn le_o_degrau_como_quem_hospeda_o_escreve() {
        assert_eq!(ler_degrau("720p30"), Some((720, 30)));
        assert_eq!(ler_degrau("720P"), Some((720, 30)));
        assert_eq!(ler_degrau("540p15"), Some((540, 15)));
        assert_eq!(ler_degrau("720"), Some((720, 30)));
        for torto in [
            "", "p30", "720p0", "720p61", "0p30", "1921p30", "livre", "720p30x",
        ] {
            assert_eq!(ler_degrau(torto), None, "{torto}");
        }
    }

    #[test]
    fn grava_le_vence_e_tira() {
        let banco = Persistence::open(&super::super::Location::Memory).unwrap();
        assert_eq!(ler(&banco).unwrap(), None);
        let teto = TetoDaTela::do_uso_justo(DIA_4);
        assert_eq!(
            teto,
            TetoDaTela {
                altura: 720,
                quadros: 30,
                ate: JANEIRO
            }
        );
        gravar(&banco, Some(teto)).unwrap();
        assert_eq!(ler(&banco).unwrap(), Some(teto));
        assert_eq!(vigente(&banco, DIA_4).unwrap(), Some(teto));
        // Virou o mês: livre, sem ninguém mexer no banco.
        assert_eq!(vigente(&banco, JANEIRO).unwrap(), None);
        assert_eq!(ler(&banco).unwrap(), Some(teto));
        gravar(&banco, None).unwrap();
        assert_eq!(ler(&banco).unwrap(), None);
        // Tirar o que não existe não é erro.
        gravar(&banco, None).unwrap();
    }
}
