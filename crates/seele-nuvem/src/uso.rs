//! **A regra do uso e do teto** (desenho «a voz e a tela pela nuvem», decisões
//! do coordenador depois da revisão), pura: sem disco e sem relógio.
//!
//! O teto mensal **é um só para o relay TURN e o SFU**: a cota grátis de 1.000
//! GB é da conta, e os dois a dividem. Quem guarda o teto e o uso é quem
//! hospeda: o app no arquivo do relay (`seele_core::relay_cloudflare`), o
//! `seeled` no arquivo de `--nuvem`.
//!
//! # Como se conta
//!
//! Quem hospeda não vê os bytes que a Cloudflare entrega. Ele soma, a cada
//! intervalo, **o maior** entre a estimativa (a taxa medida de cada faixa × o
//! tempo de cada assinatura, que ele conhece porque é ele quem assina, mais a
//! cópia que ele mesmo assina para os membros antigos) e o que os membros
//! dizem ter recebido (`NuvemRecebido`, no fio 15): [`UsoDoMes::somar_sfu`].
//!
//! # Os 90%
//!
//! A nuvem desliga ao chegar a **90% do teto** ([`limite_da_nuvem`]), para a
//! margem de erro da conta nunca virar cobrança. O relay continua até 100%.
//!
//! # O mês
//!
//! O mês é o do relógio em UTC (`AAAA-MM`, [`mes_de`]). O uso leva o mês junto,
//! e um uso de outro mês vale zero: a virada não depende de ninguém estar
//! ligado.

use serde::{Deserialize, Serialize};

/// Um GB, como a Cloudflare conta (decimal).
pub const BYTES_POR_GB: u64 = 1_000_000_000;

/// O teto de quem nunca escolheu: metade da cota grátis, longe da cobrança.
pub const TETO_PADRAO_GB: u32 = 500;

/// O maior teto aceito. Acima da cota grátis é escolha de quem paga, mas um
/// número sem fim seria «sem teto» com outro nome.
pub const TETO_MAXIMO_GB: u32 = 100_000;

/// O teto do mês em GB: o escolhido dentro de `1..=TETO_MAXIMO_GB`, ou o
/// padrão.
#[must_use]
pub fn teto_gb(escolhido: Option<u32>) -> u32 {
    escolhido.unwrap_or(TETO_PADRAO_GB).clamp(1, TETO_MAXIMO_GB)
}

/// O teto do mês em bytes.
#[must_use]
pub fn teto_em_bytes(escolhido: Option<u32>) -> u64 {
    u64::from(teto_gb(escolhido)).saturating_mul(BYTES_POR_GB)
}

/// Até onde a nuvem vai, em bytes, num teto dado: 90% dele, arredondado para
/// baixo (a favor de quem paga).
#[must_use]
pub fn limite_da_nuvem(teto: u64) -> u64 {
    // Dividir antes não estoura.
    teto / 10 * 9 + teto % 10 * 9 / 10
}

/// O uso de um mês, em bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsoDoMes {
    /// O mês, `AAAA-MM`, em UTC.
    pub mes: String,
    /// Os bytes do mês.
    pub bytes: u64,
}

impl UsoDoMes {
    /// Os bytes, se o uso é do mês dado; de outro mês (ou nenhum) vale zero.
    #[must_use]
    pub fn em(uso: Option<&Self>, mes: &str) -> u64 {
        uso.filter(|u| u.mes == mes).map_or(0, |u| u.bytes)
    }

    /// O uso depois de somar `bytes` no mês de `agora` (segundos desde 1970):
    /// o de outro mês recomeça do zero.
    #[must_use]
    pub fn somar(uso: Option<&Self>, bytes: u64, agora: i64) -> Self {
        let mes = mes_de(agora);
        let antes = Self::em(uso, &mes);
        Self {
            mes,
            bytes: antes.saturating_add(bytes),
        }
    }

    /// Como [`Self::somar`], com o uso do SFU de um intervalo: **o maior**
    /// entre o `estimado` por quem hospeda e o `relatado` pelos membros.
    #[must_use]
    pub fn somar_sfu(uso: Option<&Self>, estimado: u64, relatado: u64, agora: i64) -> Self {
        Self::somar(uso, estimado.max(relatado), agora)
    }
}

/// Por que a voz e a tela de um servidor não saem pela nuvem agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemNuvem {
    /// Ninguém configurou o SFU.
    SemCredencial,
    /// Há credencial, mas o aceite (desta versão do texto) não foi dado.
    SemAceite,
    /// O uso do mês (o relay e a nuvem juntos) chegou a 90% do teto.
    NaCota {
        /// O que conta no teto neste mês, em bytes.
        usados: u64,
        /// O teto, em bytes.
        teto: u64,
    },
}

impl SemNuvem {
    /// O nome estável do motivo, para o registro e para a tela escolher a
    /// frase.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::SemCredencial => "sem_credencial",
            Self::SemAceite => "sem_aceite",
            Self::NaCota { .. } => "na_cota",
        }
    }
}

/// A regra inteira: com credencial, com o aceite desta versão do texto
/// ([`crate::credencial::VERSAO_DO_ACEITE_DA_NUVEM`]) e abaixo de 90% do teto,
/// a nuvem vale (`None`); senão, o motivo.
#[must_use]
pub fn motivo_sem_nuvem(
    tem_credencial: bool,
    aceite: Option<u32>,
    usados: u64,
    teto: u64,
) -> Option<SemNuvem> {
    if !tem_credencial {
        return Some(SemNuvem::SemCredencial);
    }
    if aceite != Some(crate::credencial::VERSAO_DO_ACEITE_DA_NUVEM) {
        return Some(SemNuvem::SemAceite);
    }
    (usados >= limite_da_nuvem(teto)).then_some(SemNuvem::NaCota { usados, teto })
}

/// O mês (`AAAA-MM`, UTC) de um instante em segundos desde 1970.
///
/// O `days_to_civil` de Howard Hinnant, sem crate de calendário.
#[must_use]
pub fn mes_de(segundos: i64) -> String {
    let dias = segundos.div_euclid(86_400);
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let dia_da_era = z - era * 146_097;
    let ano_da_era =
        (dia_da_era - dia_da_era / 1_460 + dia_da_era / 36_524 - dia_da_era / 146_096) / 365;
    let dia_do_ano = dia_da_era - (365 * ano_da_era + ano_da_era / 4 - ano_da_era / 100);
    let mes_desde_marco = (5 * dia_do_ano + 2) / 153;
    let mes = if mes_desde_marco < 10 {
        mes_desde_marco + 3
    } else {
        mes_desde_marco - 9
    };
    let ano = ano_da_era + era * 400 + i64::from(mes <= 2);
    format!("{ano:04}-{mes:02}")
}

/// Agora, em segundos desde 1970 (zero se o relógio está antes disso).
#[must_use]
pub fn agora_em_segundos() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// 2026-11-30T23:59:59Z e o segundo seguinte.
    const FIM_DE_NOVEMBRO: i64 = 1_796_083_199;
    const COMECO_DE_DEZEMBRO: i64 = 1_796_083_200;
    const GB: u64 = BYTES_POR_GB;

    #[test]
    fn soma_o_maior_entre_o_estimado_e_o_relatado() {
        let uso = UsoDoMes::somar_sfu(None, 100, 40, COMECO_DE_DEZEMBRO);
        let uso = UsoDoMes::somar_sfu(Some(&uso), 10, 70, COMECO_DE_DEZEMBRO);
        assert_eq!(
            uso,
            UsoDoMes {
                mes: "2026-12".into(),
                bytes: 170
            }
        );
    }

    #[test]
    fn o_uso_recomeca_na_virada_do_mes() {
        let novembro = UsoDoMes::somar(None, GB, FIM_DE_NOVEMBRO);
        assert_eq!(UsoDoMes::em(Some(&novembro), "2026-11"), GB);
        assert_eq!(UsoDoMes::em(Some(&novembro), "2026-12"), 0);
        let dezembro = UsoDoMes::somar(Some(&novembro), 5, COMECO_DE_DEZEMBRO);
        assert_eq!((dezembro.mes.as_str(), dezembro.bytes), ("2026-12", 5));
    }

    #[test]
    fn a_cota_da_nuvem_e_noventa_por_cento() {
        assert_eq!(limite_da_nuvem(GB), GB * 9 / 10);
        assert_eq!(limite_da_nuvem(500 * GB), 450 * GB);
        assert_eq!(limite_da_nuvem(15), 13);
        let exato = u128::from(u64::MAX) * 9 / 10;
        assert_eq!(u128::from(limite_da_nuvem(u64::MAX)), exato);
    }

    #[test]
    fn a_nuvem_vale_com_credencial_aceite_e_abaixo_de_noventa_por_cento() {
        let aceite = Some(crate::credencial::VERSAO_DO_ACEITE_DA_NUVEM);
        assert_eq!(
            motivo_sem_nuvem(false, aceite, 0, GB),
            Some(SemNuvem::SemCredencial)
        );
        assert_eq!(
            motivo_sem_nuvem(true, None, 0, GB),
            Some(SemNuvem::SemAceite)
        );
        assert_eq!(
            motivo_sem_nuvem(true, Some(0), 0, GB),
            Some(SemNuvem::SemAceite)
        );
        assert_eq!(motivo_sem_nuvem(true, aceite, GB * 9 / 10 - 1, GB), None);
        assert_eq!(
            motivo_sem_nuvem(true, aceite, GB * 9 / 10, GB),
            Some(SemNuvem::NaCota {
                usados: GB * 9 / 10,
                teto: GB
            })
        );
    }

    #[test]
    fn o_teto_fica_dentro_dos_limites() {
        assert_eq!(teto_gb(None), TETO_PADRAO_GB);
        assert_eq!(teto_gb(Some(0)), 1);
        assert_eq!(teto_gb(Some(1_000_000)), TETO_MAXIMO_GB);
        assert_eq!(teto_em_bytes(Some(2)), 2 * GB);
    }

    #[test]
    fn o_mes_e_o_do_relogio_em_utc() {
        assert_eq!(mes_de(0), "1970-01");
        assert_eq!(mes_de(1_709_208_000), "2024-02");
        assert_eq!(mes_de(FIM_DE_NOVEMBRO), "2026-11");
        assert_eq!(mes_de(COMECO_DE_DEZEMBRO), "2026-12");
        assert_eq!(mes_de(1_798_761_600), "2027-01");
        assert_eq!(mes_de(1_798_761_599), "2026-12");
    }

    #[test]
    fn cada_motivo_tem_um_codigo_estavel() {
        let motivos: Vec<&str> = [
            SemNuvem::SemCredencial,
            SemNuvem::SemAceite,
            SemNuvem::NaCota { usados: 0, teto: 0 },
        ]
        .iter()
        .map(SemNuvem::codigo)
        .collect();
        assert_eq!(motivos, ["sem_credencial", "sem_aceite", "na_cota"]);
    }
}
