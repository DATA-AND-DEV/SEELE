//! Os tetos: um balde de fichas que se repõe com o tempo.

use std::time::Instant;

/// Um balde de fichas: até `taxa` fichas, repostas à razão de `taxa` por
/// segundo. Cabe no máximo um segundo de rajada.
#[derive(Debug)]
pub(crate) struct Balde {
    taxa: u64,
    fichas: u64,
    ultimo: Instant,
}

impl Balde {
    pub(crate) fn novo(taxa: u64, agora: Instant) -> Balde {
        Balde {
            taxa,
            fichas: taxa,
            ultimo: agora,
        }
    }

    fn repor(&mut self, agora: Instant) {
        let passou = agora.saturating_duration_since(self.ultimo).as_nanos();
        let novas = passou.saturating_mul(u128::from(self.taxa)) / 1_000_000_000;
        if novas == 0 {
            return;
        }
        let novas = u64::try_from(novas).unwrap_or(u64::MAX);
        self.fichas = self.fichas.saturating_add(novas).min(self.taxa);
        self.ultimo = agora;
    }

    /// Tira `n` fichas, se houver. Sem fichas bastantes, não tira nenhuma.
    pub(crate) fn tirar(&mut self, n: u64, agora: Instant) -> bool {
        self.repor(agora);
        if self.fichas < n {
            return false;
        }
        self.fichas -= n;
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Duration;

    #[test]
    fn um_segundo_de_rajada_e_depois_a_taxa() {
        let t0 = Instant::now();
        let mut b = Balde::novo(1_000, t0);
        assert!(b.tirar(600, t0));
        assert!(!b.tirar(600, t0), "não tira parcial");
        assert!(b.tirar(400, t0));
        assert!(!b.tirar(1, t0));
        let t1 = t0 + Duration::from_millis(500);
        assert!(b.tirar(500, t1));
        assert!(!b.tirar(1, t1));
        // Parado muito tempo, não passa de um segundo de rajada.
        let t2 = t1 + Duration::from_secs(60);
        assert!(!b.tirar(1_001, t2));
        assert!(b.tirar(1_000, t2));
    }

    #[test]
    fn taxa_zero_nunca_passa() {
        let t0 = Instant::now();
        let mut b = Balde::novo(0, t0);
        assert!(!b.tirar(1, t0 + Duration::from_secs(10)));
        assert!(b.tirar(0, t0));
    }
}
