//! **O vigia da queda da nuvem** (decisão do coordenador, 02/12/2026): o
//! membro detecta a queda pelo silêncio.
//!
//! Com a voz calada a cada [`INTERVALO_DA_VOZ_CALADA_MS`], toda faixa de voz
//! assinada manda alguma coisa. O worker conta cada pacote que chega de
//! qualquer faixa assinada ([`Vigia::chegou`]); se nenhum chegar no limiar,
//! havendo ao menos uma voz assinada, a nuvem caiu ([`Vigia::calou`]), e a
//! página manda `NuvemCaiu` e volta sozinha ao caminho de hoje. O limiar é
//! [`SILENCIO_QUE_E_QUEDA_MS`] com duas vozes ou mais, e
//! [`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`] com uma só: uma pessoa pode calar
//! sozinha (a pausa de ~1 s do WebKit numa renegociação), todas juntas não. Uma faixa que acaba de ser assinada ganha o prazo inteiro
//! ([`Vigia::assinou`]): os primeiros pacotes dela ainda vêm a caminho.
//!
//! [`INTERVALO_DA_VOZ_CALADA_MS`]: seele_proto::nuvem::INTERVALO_DA_VOZ_CALADA_MS

use seele_proto::nuvem::{SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS, SILENCIO_QUE_E_QUEDA_MS};

/// O instante do último sinal de vida da nuvem, em ms do relógio da página.
#[derive(Debug, Default, Clone, Copy)]
pub struct Vigia {
    ultimo: Option<f64>,
}

impl Vigia {
    /// Sem sinal nenhum ainda.
    #[must_use]
    pub const fn novo() -> Self {
        Self { ultimo: None }
    }

    /// Chegou um pacote de uma faixa assinada.
    pub fn chegou(&mut self, agora_ms: f64) {
        self.ultimo = Some(agora_ms);
    }

    /// Uma faixa foi assinada agora: o prazo recomeça.
    pub fn assinou(&mut self, agora_ms: f64) {
        self.ultimo = Some(agora_ms);
    }

    /// Se a nuvem calou: há `vozes` assinadas e nenhum pacote chegou por mais
    /// do limiar delas ([`SILENCIO_QUE_E_QUEDA_MS`] com duas ou mais,
    /// [`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`] com uma).
    #[must_use]
    pub fn calou(&self, agora_ms: f64, vozes: u32) -> bool {
        let limiar = match vozes {
            0 => return false,
            1 => SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS,
            _ => SILENCIO_QUE_E_QUEDA_MS,
        };
        self.ultimo
            .is_some_and(|ultimo| agora_ms - ultimo > f64::from(limiar))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use seele_proto::nuvem::INTERVALO_DA_VOZ_CALADA_MS;

    /// Um gerador fixo (LCG), para a perda ser a mesma em toda rodada.
    struct Acaso(u64);
    impl Acaso {
        fn proximo(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    /// As chegadas de `vozes` faixas caladas por 60 s, cada uma com 3% de
    /// perda aleatória e um jitter de até ±20 ms, em ordem.
    fn chegadas_com_perda(acaso: &mut Acaso, vozes: u32) -> Vec<f64> {
        let passo = f64::from(INTERVALO_DA_VOZ_CALADA_MS);
        let mut chegadas = Vec::new();
        for voz in 0..vozes {
            let mut t = passo + f64::from(voz) * 37.0;
            while t <= 60_000.0 {
                let jitter = (acaso.proximo() - 0.5) * 40.0;
                if acaso.proximo() >= 0.03 {
                    chegadas.push(t + jitter);
                }
                t += passo;
            }
        }
        chegadas.sort_by(f64::total_cmp);
        chegadas
    }

    /// **3% de perda aleatória por 60 s não dispara a queda**, com uma voz
    /// assinada (o limiar de [`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`]) e com
    /// duas (o de [`SILENCIO_QUE_E_QUEDA_MS`]), só com a voz calada (o pior
    /// caso), e um jitter de até ±20 ms na chegada. O vigia é olhado a cada
    /// 50 ms, mais vezes do que o worker olha.
    #[test]
    fn tres_por_cento_de_perda_por_um_minuto_nao_e_queda() {
        for (vozes, semente) in [1_u32, 2]
            .into_iter()
            .flat_map(|v| (1..=20_u64).map(move |s| (v, s)))
        {
            let mut acaso = Acaso(semente);
            let mut vigia = Vigia::novo();
            vigia.assinou(0.0);
            let chegadas = chegadas_com_perda(&mut acaso, vozes);
            let mut proxima = chegadas.iter().peekable();
            let mut agora = 0.0;
            while agora <= 60_000.0 {
                while let Some(&&chegada) = proxima.peek() {
                    if chegada > agora {
                        break;
                    }
                    vigia.chegou(chegada);
                    proxima.next();
                }
                assert!(
                    !vigia.calou(agora, vozes),
                    "{vozes} voz(es), semente {semente}: queda falsa aos {agora} ms"
                );
                agora += 50.0;
            }
        }
    }

    /// **Os dois limiares** (decisão do coordenador): com duas vozes ou mais
    /// assinadas, a nuvem que some é vista em pouco mais de 800 ms; com uma só,
    /// em pouco mais de 1500 — a pausa de ~1 s do WebKit numa renegociação
    /// (a bancada `nuvem-na-pagina.cjs`) cabe embaixo.
    #[test]
    fn a_nuvem_que_some_e_vista_no_limiar_de_cada_caso() {
        let mut vigia = Vigia::novo();
        vigia.assinou(0.0);
        vigia.chegou(1_000.0);
        assert!(!vigia.calou(1_800.0, 2));
        assert!(vigia.calou(1_801.0, 2));
        assert!(vigia.calou(1_801.0, 5));
        assert!(!vigia.calou(1_801.0, 1), "uma voz só espera mais");
        assert!(
            !vigia.calou(2_100.0, 1),
            "a pausa do WebKit (~1,1 s) não é queda"
        );
        assert!(!vigia.calou(2_500.0, 1));
        assert!(vigia.calou(2_501.0, 1));
    }

    /// Sem voz assinada não há o que vigiar; sem sinal nenhum, também não.
    #[test]
    fn sem_voz_assinada_nao_ha_queda() {
        let mut vigia = Vigia::novo();
        assert!(!vigia.calou(10_000.0, 1), "nada assinado ainda");
        vigia.chegou(0.0);
        assert!(!vigia.calou(10_000.0, 0));
        assert!(vigia.calou(10_000.0, 1));
    }

    /// A faixa que acaba de ser assinada ganha o prazo inteiro.
    #[test]
    fn a_faixa_nova_ganha_o_prazo() {
        let mut vigia = Vigia::novo();
        vigia.chegou(0.0);
        vigia.assinou(5_000.0);
        assert!(!vigia.calou(5_500.0, 2));
        assert!(vigia.calou(5_900.0, 2));
    }
}
