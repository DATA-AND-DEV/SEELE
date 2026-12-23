//! **O computador dormiu?** Lido do pulo do relógio entre duas voltas do laço do
//! enlace, que corre várias vezes por segundo.
//!
//! Quem fecha o notebook numa chamada e o abre no dia seguinte não pediu para
//! voltar a ela: sem isto, a volta da conexão refazia a sala, com o microfone
//! como estava.
//!
//! # O relógio de parede, e não o [`Instant`](std::time::Instant)
//!
//! No Mac e no Linux o `Instant` para enquanto a máquina dorme, e diria que não
//! se passou nada. O preço é que acertar o relógio do computador para a frente
//! parece sono: a pessoa sai da chamada e lê por quê. O erro contrário abriria
//! um microfone.
//!
//! # Aos pedaços
//!
//! Com a tampa fechada, o Mac acorda sozinho por uns segundos e volta a dormir.
//! Os cochilos seguidos somam: seis de um minuto são o mesmo sono de seis.

use std::time::{Duration, SystemTime};

/// Mais que isto dormido é sono. Uma queda de rede não para o laço, e quem só
/// caiu volta à chamada sozinho, como sempre.
const PULO_DO_SONO: Duration = Duration::from_secs(5 * 60);

/// Um pulo menor que este é a máquina acordada: uma tentativa de voltar segura o
/// laço por alguns segundos.
const COCHILO: Duration = Duration::from_secs(45);

/// Acordada por este tempo sem cochilar, a máquina está em uso, e a soma
/// recomeça.
const ACORDADA: Duration = Duration::from_secs(3 * 60);

/// O que as voltas do laço viram, no relógio de parede.
#[derive(Debug, Default)]
pub(crate) struct Sono {
    visto: Option<SystemTime>,
    dormido: Duration,
    acordada: Duration,
}

impl Sono {
    /// Mais uma volta do laço, às `agora`. Quanto a máquina dormiu, se foi sono;
    /// dito uma vez.
    pub(crate) fn volta(&mut self, agora: SystemTime) -> Option<Duration> {
        let pulo = agora.duration_since(self.visto.replace(agora)?).ok()?;
        if pulo < COCHILO {
            self.acordada += pulo;
            if self.acordada >= ACORDADA {
                self.dormido = Duration::ZERO;
            }
            return None;
        }
        self.acordada = Duration::ZERO;
        self.dormido += pulo;
        (self.dormido > PULO_DO_SONO).then(|| std::mem::take(&mut self.dormido))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    fn agora() -> SystemTime {
        SystemTime::UNIX_EPOCH + S(1_800_000_000)
    }

    #[test]
    fn so_um_pulo_maior_que_cinco_minutos_e_sono_e_ele_e_dito_uma_vez() {
        for passo in [0, 1, 40, 5 * 60] {
            let mut sono = Sono::default();
            assert_eq!(sono.volta(agora()), None, "não há de onde pular");
            assert_eq!(sono.volta(agora() + S(passo)), None, "{passo} s não é sono");
        }
        let noite = S(9 * 3600);
        let mut sono = Sono::default();
        sono.volta(agora());
        assert_eq!(sono.volta(agora() + noite), Some(noite));
        assert_eq!(
            sono.volta(agora() + noite),
            None,
            "o mesmo sono, duas vezes"
        );
        // O relógio acertado para trás não é sono, e a conta segue dali.
        assert_eq!(sono.volta(agora()), None);
        assert_eq!(sono.volta(agora() + S(1)), None);
    }

    /// Os cochilos de uma tampa fechada: 100 s dormindo e 20 s acordada.
    #[test]
    fn os_cochilos_seguidos_somam_e_os_soltos_nao() {
        let cochilar = |acordada: u64| {
            let (mut sono, mut agora) = (Sono::default(), agora());
            sono.volta(agora);
            (0..12).find_map(|_| {
                agora += S(100);
                let dormiu = sono.volta(agora);
                for _ in 0..acordada {
                    agora += S(1);
                    assert_eq!(sono.volta(agora), None, "acordada não é sono");
                }
                dormiu
            })
        };
        assert_eq!(
            cochilar(20),
            Some(S(400)),
            "a tampa fechada passou por rede"
        );
        assert_eq!(cochilar(200), None, "a máquina em uso foi tomada por sono");
    }
}
