//! Há voz no som que passa: é o que acende a marca de quem está falando.
//!
//! **Quem decide é o som, e não o pacote.** Com o microfone sempre aberto os
//! pacotes não param: no silêncio, o DTX do Opus ainda manda um quadro de um
//! byte a cada 20 ms e um de tamanho normal a cada 420 ms, e com um ventilador
//! baixo no fundo ele nem chega a ligar. Contar pacote, ou o tamanho dele,
//! acende a marca de quem está calado.
//!
//! A régua é a da ativação por voz ([`VoiceGate`]), no som de quem fala como os
//! outros o ouvem: depois do ganho automático na saída, e decodificado na
//! chegada. Assim a pessoa e a sala veem a mesma coisa.

use crate::gate::{GateConfig, GateMode, VoiceGate};

/// Por quanto tempo a marca fica acesa depois do último quadro com voz, em
/// milissegundos: o bastante para ela não piscar entre duas palavras.
const CAUDA_MS: u32 = 250;

/// Quantos decibéis acima do fundo está a voz de alguém.
///
/// Doze, e não os nove do portão, por dois motivos. O portão fecha 6 dB abaixo
/// de onde abre, a 3 do fundo, e um ventilador grave oscila mais que isso: ele
/// fica aberto depois da frase, e a marca tem de apagar. E aqui o ganho
/// automático já passou: ele sobe até 2% por quadro, 8,6 dB no segundo que o
/// portão lembra, e com nove o fundo levantado por ele acendia a marca sozinho.
const MARGEM_DB: f32 = 12.0;

/// A marca de uma pessoa.
#[derive(Debug)]
pub struct Fala {
    portao: VoiceGate,
    /// Quantos lugares de 20 ms a marca ainda fica acesa.
    restam: u32,
}

impl Fala {
    /// A marca de quem ainda não falou.
    #[must_use]
    pub fn nova() -> Self {
        let regua = GateConfig {
            // A cauda é contada aqui, porque um lugar sem som também a gasta.
            hangover_ms: 0,
            margem_db: MARGEM_DB,
            ..GateConfig::dos_controles(0, true)
        };
        Self {
            portao: VoiceGate::new(regua, GateMode::VoiceActivated),
            restam: 0,
        }
    }

    /// Um lugar de 20 ms passou, com este som ou sem nenhum. Devolve se a marca
    /// fica acesa.
    pub fn passou(&mut self, som: Option<&[f32]>) -> bool {
        self.restam = if som.is_some_and(|som| self.portao.update(som)) {
            CAUDA_MS.div_ceil(crate::FRAME_MS)
        } else {
            self.restam.saturating_sub(1)
        };
        self.acesa()
    }

    /// Se a marca está acesa.
    #[must_use]
    pub const fn acesa(&self) -> bool {
        self.restam > 0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::gate::rms_de_dbfs;

    /// Os lugares de 20 ms da cauda.
    const CAUDA: usize = (CAUDA_MS / crate::FRAME_MS) as usize;

    /// Um quadro com este nível, em dBFS.
    fn quadro(dbfs: f32) -> Vec<f32> {
        vec![rms_de_dbfs(dbfs); crate::FRAME_SAMPLES]
    }

    /// **Acende no primeiro quadro com voz, e apaga um quarto de segundo depois
    /// do último**: com o fundo tocando, com silêncio, e sem quadro nenhum.
    #[test]
    fn acende_no_primeiro_quadro_e_apaga_depois_da_cauda() {
        let (fundo, silencio) = (quadro(-65.0), quadro(-120.0));
        for resto in [Some(fundo.as_slice()), Some(silencio.as_slice()), None] {
            let mut fala = Fala::nova();
            assert!(
                (0..50).all(|_| !fala.passou(resto)),
                "a marca acendeu sem voz nenhuma"
            );
            assert!(fala.passou(Some(&quadro(-30.0))), "a voz não acendeu");
            let acesa = (0..200).take_while(|_| fala.passou(resto)).count();
            assert_eq!(acesa, CAUDA, "a marca não apagou na hora");
        }
    }

    /// **Um fundo que não muda não é voz**: o silêncio do DTX, e o ventilador
    /// de quem desligou a redução de ruído. Só os dez quadros de medir o fundo
    /// podem acender a marca, uma vez.
    #[test]
    fn um_fundo_constante_nao_segura_a_marca() {
        for dbfs in [-100.0_f32, -60.0, -50.0, -40.0, -36.0] {
            let mut fala = Fala::nova();
            let fundo = quadro(dbfs);
            let acesos = (0..500).filter(|_| fala.passou(Some(&fundo))).count();
            assert!(
                acesos <= 10 + CAUDA,
                "um fundo de {dbfs} dBFS acendeu a marca por {acesos} quadros"
            );
        }
    }

    /// **O ganho automático que sobe depois da frase não é voz.** Ele levanta o
    /// fundo 2% por quadro, até oito vezes, e o ventilador oscila por cima: com
    /// a margem do portão, a marca acendia de novo com a pessoa calada.
    #[test]
    fn o_ganho_que_sobe_depois_da_frase_nao_acende_a_marca() {
        let mut fala = Fala::nova();
        let ventilador = |volta: u32| {
            if volta.is_multiple_of(2) {
                -46.5
            } else {
                -43.5
            }
        };
        for volta in 0..50 {
            fala.passou(Some(&quadro(ventilador(volta))));
        }
        for _ in 0..50 {
            assert!(fala.passou(Some(&quadro(-15.0))), "a frase não acendeu");
        }
        let mut ganho = 1.0_f32;
        let mut acesos = 0;
        for volta in 0..200 {
            ganho = (ganho * 1.02).min(8.0);
            let fundo: Vec<f32> = quadro(ventilador(volta))
                .iter()
                .map(|a| a * ganho)
                .collect();
            acesos += usize::from(fala.passou(Some(&fundo)));
        }
        assert_eq!(acesos, CAUDA, "o fundo levantado pelo ganho virou fala");
    }
}
