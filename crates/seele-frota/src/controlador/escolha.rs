//! **Onde um servidor nasce**: o host de menor carga entre os que têm folga.
//!
//! Folga é passar nos três critérios ([`Tetos`]): servidores no host, banda do
//! mês e **disco** ([`cabe_no_disco`]). Entre os que têm folga, ganha o de
//! menos servidores; no empate, o de menos banda no mês; depois o de menos
//! CPU; e, por fim, o identificador, para a escolha ser sempre a mesma com a
//! mesma entrada. Nenhum com folga: `None`, e o controlador pede um host novo.
//!
//! # A admissão por disco, pelo pior caso
//!
//! Cada servidor tem um **pior caso** de disco: o teto de anexos do plano
//! (ADR 0027: o `seeled` nunca passa dele) mais uma reserva para o banco, os
//! perfis e os mods (o ADR 0048 decidiu que os mods **não têm teto total**;
//! a reserva é uma estimativa, não um limite). O controlador soma o pior caso
//! dos servidores que já estão no host, inclusive os que dormem (os dados
//! ficam), e o chama de **comprometido**.
//!
//! Um servidor novo cabe se, depois de pôr de lado o que os servidores do
//! host ainda podem crescer e o pior caso dele, sobra a folga:
//!
//! ```text
//! ainda_pode_crescer = max(0, comprometido − dos_servidores)
//! cabe ⇔ livre ≥ ainda_pode_crescer + pior_caso_do_novo + folga
//! ```
//!
//! Enquanto ninguém passou do próprio pior caso, isso é o mesmo que
//! `comprometido + pior_caso_do_novo ≤ livre + dos_servidores − folga`: o
//! sistema do host (o Debian, o registro, os binários) entra medido, e não
//! estimado, porque é o que ocupa o disco sem ser servidor. Se os mods
//! passaram da reserva, o que passou some do `livre` e a conta fica mais
//! apertada sozinha: o disco de verdade manda quando a estimativa erra.
//!
//! Um host sem disco medido (`total` zero: o agente não mediu, ou é de antes
//! da medida) não recebe servidor.

use crate::ordens::Disco;

/// Os tetos por host, configuráveis no controlador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tetos {
    /// Servidores num host (contando os que dormem: eles guardam porta e
    /// disco, e podem acordar).
    pub servidores_por_host: u32,
    /// Bytes no mês por host (entrada e saída). A Vultr cobra o que passa da
    /// franquia do plano; este teto fica abaixo dela.
    pub banda_do_mes_por_host: u64,
    /// Os bytes que ficam livres no host mesmo no pior caso de todos os
    /// servidores: atualizações do sistema, registro, uma cópia de segurança
    /// em andamento.
    pub folga_do_disco: u64,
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
    /// O disco, como o agente mediu.
    pub disco: Disco,
    /// A soma do pior caso dos servidores que já estão no host.
    pub comprometido: u64,
}

/// Se um servidor de pior caso `pior_caso` cabe no disco do candidato. Ver o
/// módulo.
#[must_use]
pub fn cabe_no_disco(c: &Candidato, pior_caso: u64, folga: u64) -> bool {
    if c.disco.total == 0 {
        return false;
    }
    let ainda_pode_crescer = c.comprometido.saturating_sub(c.disco.dos_servidores);
    c.disco.livre
        >= ainda_pode_crescer
            .saturating_add(pior_caso)
            .saturating_add(folga)
}

/// Quantos servidores de pior caso `pior_caso` cabem num host vazio com
/// `livre` bytes livres para o usuário `seele` (o que o `df` mostra depois
/// do sistema instalado). A conta do desenho, em código.
#[must_use]
pub fn quantos_cabem(livre: u64, pior_caso: u64, folga: u64) -> u64 {
    livre
        .saturating_sub(folga)
        .checked_div(pior_caso)
        .unwrap_or(0)
}

/// O host escolhido para um servidor de pior caso `pior_caso`, se algum tem
/// folga.
#[must_use]
pub fn escolher<'c>(
    candidatos: &'c [Candidato],
    tetos: &Tetos,
    pior_caso: u64,
) -> Option<&'c Candidato> {
    candidatos
        .iter()
        .filter(|c| {
            c.servidores < tetos.servidores_por_host
                && c.banda_do_mes < tetos.banda_do_mes_por_host
                && cabe_no_disco(c, pior_caso, tetos.folga_do_disco)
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

    const GIB: u64 = 1 << 30;

    fn c(id: &str, servidores: u32, banda_do_mes: u64, cpu_por_mil: u32) -> Candidato {
        Candidato {
            id: id.into(),
            servidores,
            banda_do_mes,
            cpu_por_mil,
            disco: Disco {
                total: 1_000 * GIB,
                livre: 1_000 * GIB,
                dos_servidores: 0,
            },
            comprometido: 0,
        }
    }

    const TETOS: Tetos = Tetos {
        servidores_por_host: 10,
        banda_do_mes_por_host: 1_000,
        folga_do_disco: 8 * GIB,
    };

    #[test]
    fn a_menor_carga_com_folga() {
        let hosts = [c("a", 5, 100, 10), c("b", 3, 900, 10), c("c", 3, 100, 10)];
        assert_eq!(escolher(&hosts, &TETOS, GIB).unwrap().id, "c");
    }

    #[test]
    fn empates_na_banda_e_na_cpu_e_no_id() {
        let hosts = [c("b", 3, 100, 50), c("a", 3, 100, 50), c("c", 3, 100, 10)];
        assert_eq!(escolher(&hosts, &TETOS, GIB).unwrap().id, "c");
        let hosts = [c("b", 3, 100, 50), c("a", 3, 100, 50)];
        assert_eq!(escolher(&hosts, &TETOS, GIB).unwrap().id, "a");
    }

    #[test]
    fn sem_folga_nenhum() {
        let hosts = [c("a", 10, 0, 0), c("b", 0, 1_000, 0)];
        assert_eq!(escolher(&hosts, &TETOS, GIB), None);
        assert_eq!(escolher(&[], &TETOS, GIB), None);
        // Quem está no teto de servidores sai, mesmo com pouca banda.
        let hosts = [c("a", 10, 0, 0), c("b", 9, 999, 900)];
        assert_eq!(escolher(&hosts, &TETOS, GIB).unwrap().id, "b");
    }

    /// Um host de 50 GB depois do Debian: ~41 GiB livres para o `seele`.
    fn host_de_50_gb(comprometido: u64, dos_servidores: u64) -> Candidato {
        let livre_vazio = 41 * GIB;
        Candidato {
            disco: Disco {
                total: 43 * GIB,
                livre: livre_vazio - dos_servidores,
                dos_servidores,
            },
            comprometido,
            ..c("h", 0, 0, 0)
        }
    }

    #[test]
    fn o_disco_pelo_pior_caso() {
        let premium = 5 * GIB + 3 * GIB / 2; // 6,5 GiB
        let familia = 10 * GIB + 3 * GIB / 2; // 11,5 GiB
                                              // Vazio: cabem 5 do Premium (5 × 6,5 = 32,5 ≤ 41 − 8 = 33).
        assert_eq!(quantos_cabem(41 * GIB, premium, 8 * GIB), 5);
        assert_eq!(quantos_cabem(41 * GIB, familia, 8 * GIB), 2);
        assert!(cabe_no_disco(
            &host_de_50_gb(4 * premium, 0),
            premium,
            8 * GIB
        ));
        assert!(!cabe_no_disco(
            &host_de_50_gb(5 * premium, 0),
            premium,
            8 * GIB
        ));
        // Os servidores já ocupando o que prometeram não abrem lugar novo:
        // o que eles ocupam sai do livre e do que ainda podem crescer.
        assert!(!cabe_no_disco(
            &host_de_50_gb(5 * premium, 20 * GIB),
            premium,
            8 * GIB
        ));
        // Uma Família (11,5) cabe ao lado de três Premium (19,5 + 11,5 = 31).
        assert!(cabe_no_disco(
            &host_de_50_gb(3 * premium, 0),
            familia,
            8 * GIB
        ));
        assert!(!cabe_no_disco(
            &host_de_50_gb(4 * premium, 0),
            familia,
            8 * GIB
        ));
    }

    #[test]
    fn os_mods_que_passam_da_reserva_apertam_a_conta() {
        // Um servidor prometeu 6,5 GiB e ocupa 15 (mods sem teto, ADR 0048):
        // não pode mais crescer pela conta, mas os 15 saíram do livre.
        let gib = GIB;
        let h = host_de_50_gb(13 * gib / 2, 15 * gib);
        assert_eq!(h.disco.livre, 26 * gib);
        assert!(cabe_no_disco(&h, 13 * gib / 2, 8 * gib));
        assert!(!cabe_no_disco(&h, 19 * gib, 8 * gib));
    }

    #[test]
    fn sem_disco_medido_nao_recebe() {
        let mut h = c("a", 0, 0, 0);
        h.disco = Disco::default();
        assert!(!cabe_no_disco(&h, 1, 0));
        assert_eq!(escolher(&[h], &TETOS, 1), None);
    }
}
