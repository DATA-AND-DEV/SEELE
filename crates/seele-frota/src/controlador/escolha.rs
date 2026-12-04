//! **Onde um servidor nasce**: o host de menor carga entre os que têm folga.
//!
//! Folga é estar abaixo dos dois tetos ([`Tetos`]): servidores no host e
//! banda do mês. Entre os que têm folga, ganha o de menos servidores; no
//! empate, o de menos banda no mês; depois o de menos CPU; e, por fim, o
//! identificador, para a escolha ser sempre a mesma com a mesma entrada.
//! Nenhum com folga: `None`, e o controlador pede um host novo.

/// Os tetos por host, configuráveis no controlador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tetos {
    /// Servidores num host (contando os que dormem: eles guardam porta e
    /// disco, e podem acordar).
    pub servidores_por_host: u32,
    /// Bytes no mês por host (entrada e saída). A Vultr cobra o que passa da
    /// franquia do plano; este teto fica abaixo dela.
    pub banda_do_mes_por_host: u64,
}

/// Um host candidato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidato {
    /// O identificador (o ID da Vultr).
    pub id: String,
    /// Servidores no host.
    pub servidores: u32,
    /// Bytes no mês.
    pub banda_do_mes: u64,
    /// CPU, em milésimos por núcleo.
    pub cpu_por_mil: u32,
}

/// O host escolhido, se algum tem folga.
#[must_use]
pub fn escolher<'c>(candidatos: &'c [Candidato], tetos: &Tetos) -> Option<&'c Candidato> {
    candidatos
        .iter()
        .filter(|c| {
            c.servidores < tetos.servidores_por_host && c.banda_do_mes < tetos.banda_do_mes_por_host
        })
        .min_by(|a, b| {
            (a.servidores, a.banda_do_mes, a.cpu_por_mil, &a.id).cmp(&(
                b.servidores,
                b.banda_do_mes,
                b.cpu_por_mil,
                &b.id,
            ))
        })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn c(id: &str, servidores: u32, banda_do_mes: u64, cpu_por_mil: u32) -> Candidato {
        Candidato {
            id: id.into(),
            servidores,
            banda_do_mes,
            cpu_por_mil,
        }
    }

    const TETOS: Tetos = Tetos {
        servidores_por_host: 10,
        banda_do_mes_por_host: 1_000,
    };

    #[test]
    fn a_menor_carga_com_folga() {
        let hosts = [c("a", 5, 100, 10), c("b", 3, 900, 10), c("c", 3, 100, 10)];
        assert_eq!(escolher(&hosts, &TETOS).unwrap().id, "c");
    }

    #[test]
    fn empates_na_banda_e_na_cpu_e_no_id() {
        let hosts = [c("b", 3, 100, 50), c("a", 3, 100, 50), c("c", 3, 100, 10)];
        assert_eq!(escolher(&hosts, &TETOS).unwrap().id, "c");
        let hosts = [c("b", 3, 100, 50), c("a", 3, 100, 50)];
        assert_eq!(escolher(&hosts, &TETOS).unwrap().id, "a");
    }

    #[test]
    fn sem_folga_nenhum() {
        let hosts = [c("a", 10, 0, 0), c("b", 0, 1_000, 0)];
        assert_eq!(escolher(&hosts, &TETOS), None);
        assert_eq!(escolher(&[], &TETOS), None);
        // Quem está no teto de servidores sai, mesmo com pouca banda.
        let hosts = [c("a", 10, 0, 0), c("b", 9, 999, 900)];
        assert_eq!(escolher(&hosts, &TETOS).unwrap().id, "b");
    }
}
