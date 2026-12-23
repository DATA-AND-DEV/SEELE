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

use std::time::{Duration, SystemTime};

/// Mais que isto entre duas voltas é sono. Uma queda de rede não para o laço, e
/// quem só caiu volta à chamada sozinho, como sempre.
const PULO_DO_SONO: Duration = Duration::from_secs(5 * 60);

/// Quando foi a última volta do laço, no relógio de parede.
#[derive(Debug, Default)]
pub(crate) struct Sono {
    visto: Option<SystemTime>,
}

impl Sono {
    /// Mais uma volta do laço, às `agora`. Quanto o relógio pulou desde a
    /// anterior, se foi sono.
    pub(crate) fn volta(&mut self, agora: SystemTime) -> Option<Duration> {
        let antes = self.visto.replace(agora)?;
        agora
            .duration_since(antes)
            .ok()
            .filter(|pulo| *pulo > PULO_DO_SONO)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_um_pulo_maior_que_cinco_minutos_e_sono_e_ele_e_dito_uma_vez() {
        let mut sono = Sono::default();
        let mut agora = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(
            sono.volta(agora),
            None,
            "a primeira volta não tem de onde pular"
        );
        for passo in [0, 1, 40, 5 * 60] {
            agora += Duration::from_secs(passo);
            assert_eq!(sono.volta(agora), None, "{passo} s não é sono");
        }
        let noite = Duration::from_secs(9 * 3600);
        agora += noite;
        assert_eq!(sono.volta(agora), Some(noite));
        assert_eq!(sono.volta(agora), None, "o mesmo sono foi dito duas vezes");
        // O relógio acertado para trás não é sono, e a conta segue dali.
        agora -= noite;
        assert_eq!(sono.volta(agora), None);
        assert_eq!(sono.volta(agora + Duration::from_secs(1)), None);
    }
}
