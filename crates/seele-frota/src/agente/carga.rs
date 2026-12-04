//! **A carga do host**: a banda do mês e a CPU, lidas do Linux.
//!
//! - A banda soma os bytes recebidos e enviados por todas as interfaces menos
//!   a `lo` (`/proc/net/dev`). Os contadores do kernel voltam a zero quando o
//!   host reinicia; o [`ContadorDoMes`] guarda o acumulado do mês e soma só o
//!   que andou desde a última leitura, e zera na virada do mês (UTC).
//! - A CPU é a carga média do último minuto (`/proc/loadavg`) dividida pelos
//!   núcleos, em milésimos.
//!
//! Fora do Linux (os testes no macOS) as leituras dão `None` e a carga sai
//! zerada; a parte pura é testada com textos de exemplo.

use serde::{Deserialize, Serialize};

/// O total de bytes (recebidos + enviados) das interfaces, menos a `lo`, de
/// um texto no formato de `/proc/net/dev`.
#[must_use]
pub fn bytes_da_rede(texto: &str) -> u64 {
    texto
        .lines()
        .skip(2)
        .filter_map(|linha| {
            let (nome, resto) = linha.split_once(':')?;
            if nome.trim() == "lo" {
                return None;
            }
            let campos: Vec<u64> = resto
                .split_whitespace()
                .filter_map(|c| c.parse().ok())
                .collect();
            // Recebidos é o 1º campo; enviados, o 9º.
            Some(campos.first()?.saturating_add(*campos.get(8)?))
        })
        .fold(0u64, u64::saturating_add)
}

/// A carga do último minuto por núcleo, em milésimos, de um texto no formato
/// de `/proc/loadavg`.
#[must_use]
pub fn cpu_por_mil(loadavg: &str, nucleos: usize) -> u32 {
    let carga: f64 = loadavg
        .split_whitespace()
        .next()
        .and_then(|c| c.parse().ok())
        .unwrap_or(0.0);
    let nucleos = nucleos.max(1) as f64;
    let por_mil = (carga / nucleos * 1000.0).round();
    if por_mil.is_finite() && por_mil > 0.0 {
        por_mil.min(f64::from(u32::MAX)) as u32
    } else {
        0
    }
}

/// O mês (UTC) de um instante em segundos UNIX, como `ano * 12 + mês - 1`.
#[must_use]
pub fn mes_de(segundos: u64) -> u32 {
    // Dias desde 1970-01-01 para ano/mês, pelo algoritmo de Howard Hinnant
    // (civil_from_days), sem dependência de calendário.
    let dias = (segundos / 86_400) as i64 + 719_468;
    let era = dias.div_euclid(146_097);
    let doe = dias.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    u32::try_from(ano * 12 + mes - 1).unwrap_or(0)
}

/// O acumulado da banda no mês, que sobrevive a reinícios do host (o agente o
/// grava no estado dele).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ContadorDoMes {
    /// O mês do acumulado ([`mes_de`]).
    pub mes: u32,
    /// Os bytes do mês até a última leitura.
    pub acumulado: u64,
    /// O contador do kernel na última leitura.
    pub ultimo_lido: u64,
}

impl ContadorDoMes {
    /// Soma a leitura `lido` (o total do kernel agora), em `agora`, e devolve
    /// o acumulado do mês.
    pub fn somar(&mut self, lido: u64, agora: u64) -> u64 {
        let mes = mes_de(agora);
        // Contador menor do que o último: o host reiniciou e o kernel voltou
        // a zero. O que andou é tudo o que ele tem agora.
        let andou = if lido >= self.ultimo_lido {
            lido - self.ultimo_lido
        } else {
            lido
        };
        if mes == self.mes {
            self.acumulado = self.acumulado.saturating_add(andou);
        } else {
            // Mês novo: o que andou desde a última leitura fica no mês novo
            // (a leitura é frequente; a diferença é pequena).
            self.mes = mes;
            self.acumulado = andou;
        }
        self.ultimo_lido = lido;
        self.acumulado
    }
}

/// `/proc/net/dev` agora, se for Linux.
#[must_use]
pub fn ler_rede() -> Option<u64> {
    std::fs::read_to_string("/proc/net/dev")
        .ok()
        .map(|t| bytes_da_rede(&t))
}

/// `/proc/loadavg` agora, por núcleo, se for Linux.
#[must_use]
pub fn ler_cpu() -> Option<u32> {
    let texto = std::fs::read_to_string("/proc/loadavg").ok()?;
    let nucleos = std::thread::available_parallelism().map_or(1, |n| n.get());
    Some(cpu_por_mil(&texto, nucleos))
}

#[cfg(test)]
mod testes {
    use super::*;

    const NET_DEV: &str = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 1000000    100    0    0    0     0          0         0  1000000     100    0    0    0     0       0          0
  eth0: 5000      10    0    0    0     0          0         0     7000      20    0    0    0     0       0          0
  ens3:  300       1    0    0    0     0          0         0      200       1    0    0    0     0       0          0
";

    #[test]
    fn soma_a_rede_sem_a_lo() {
        assert_eq!(bytes_da_rede(NET_DEV), 5000 + 7000 + 300 + 200);
        assert_eq!(bytes_da_rede(""), 0);
    }

    #[test]
    fn cpu_por_nucleo() {
        assert_eq!(cpu_por_mil("0.50 0.40 0.30 1/200 1234\n", 1), 500);
        assert_eq!(cpu_por_mil("2.00 0.40 0.30 1/200 1234\n", 4), 500);
        assert_eq!(cpu_por_mil("lixo", 2), 0);
        assert_eq!(cpu_por_mil("1.0", 0), 1000, "zero núcleos conta como um");
    }

    #[test]
    fn o_mes_em_utc() {
        // 2026-12-03T00:00:00Z e 2026-12-31T23:59:59Z: dezembro de 2026.
        assert_eq!(mes_de(1_796_256_000), 2026 * 12 + 11);
        assert_eq!(mes_de(1_798_761_599), 2026 * 12 + 11);
        // 2027-01-01T00:00:00Z: janeiro de 2027.
        assert_eq!(mes_de(1_798_761_600), 2027 * 12);
        assert_eq!(mes_de(0), 1970 * 12);
        // 2024-02-29 (bissexto).
        assert_eq!(mes_de(1_709_164_800), 2024 * 12 + 1);
    }

    #[test]
    fn o_contador_sobrevive_ao_reinicio_e_vira_o_mes() {
        let dez = 1_796_256_000;
        let jan = 1_798_761_600;
        let mut c = ContadorDoMes::default();
        assert_eq!(c.somar(1000, dez), 1000);
        assert_eq!(c.somar(1500, dez + 60), 1500);
        // Reiniciou: o kernel voltou a zero e já andou 200.
        assert_eq!(c.somar(200, dez + 120), 1700);
        // Virou o mês.
        assert_eq!(c.somar(300, jan), 100);
    }
}
