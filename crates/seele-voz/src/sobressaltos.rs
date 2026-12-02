//! **Os sobressaltos de uma fonte**: as lacunas que se ouvem e as travadas da
//! rede, contadas para o registro local de cada chamada (desenho de 01/12/2026,
//! «Voz que aguenta Wi-Fi», objetivo 3).
//!
//! # Por que um contador próprio, e não as métricas do buffer
//!
//! O registro grava **uma amostra por segundo**, e as duas coisas que ele
//! precisa contar duram menos que isso: uma lacuna de 60 ms e uma travada de
//! 120 ms somem dentro de qualquer diferença de contadores cumulativos. Quem as
//! vê é o laço de voz, quadro a quadro; este módulo é o que ele alimenta, e o
//! registro só lê o total.
//!
//! Fora do [`crate::jitter::JitterBuffer`] de propósito: o buffer decide o que
//! tocar, e isto só olha o que ele decidiu e o que chegou. Nada aqui muda uma
//! decisão.
//!
//! # Travada: nada chegou por mais de [`TRAVADA_MS`], com quem fala falando
//!
//! A mesma régua da medição de 01/12 (`docs/medidas/2026-12-01-voz-sob-wifi.md`):
//! o rádio do Wi-Fi para por 100 a 200 ms e devolve tudo de uma vez, ou perde
//! o que estava no ar. Uma pausa de quem fala também é «nada chegou», e não é
//! travada: com DTX e ativação por voz, quem cala não põe nada no fio.
//!
//! O que separa as duas é o carimbo de mídia. Falando sem parar, cada pacote
//! anda um quadro no carimbo e um no número de sequência, perca-se o que se
//! perder no meio; numa pausa, o número anda um e o carimbo salta a pausa
//! inteira. Então uma chegada depois de um silêncio de relógio maior que
//! [`TRAVADA_MS`] é travada quando o carimbo **não** andou mais do que a
//! sequência explica.
//!
//! # Lacuna: [`LACUNA_QUADROS`] lugares ou mais sem voz de verdade
//!
//! A régua da medição («lacunas ≥ 60 ms»): três lugares seguidos de 20 ms em
//! que o buffer não tocou um quadro que chegou. Contam os ocultados, os
//! silenciados e os famintos (fila vazia); não contam os de conforto, que são
//! a pausa de quem fala.
//!
//! A fila vazia é o caso difícil: ela é a travada do rádio **e** o começo de
//! qualquer pausa, e o buffer só descobre qual das duas quando a voz volta. Por
//! isso um trecho só de famintos vira lacuna apenas se uma travada foi vista
//! nele; um trecho com ocultados ou silenciados é perda de rede e vira lacuna
//! sempre, e um trecho que passa por conforto foi pausa e não vira nada.
//!
//! # O quadro recuperado pelo FEC
//!
//! Quando o receptor nativo refizer um quadro perdido pelo LBRR do seguinte
//! (parte A do desenho), aquele lugar **tocou voz**: quem chama
//! [`Sobressaltos::tocou`] com `voz: true`, e ele não entra em lacuna nenhuma.

use crate::jitter::Decision;
use crate::FRAME_SAMPLES;

/// O silêncio de rede, em milissegundos, a partir do qual uma chegada é travada.
pub const TRAVADA_MS: f64 = 100.0;

/// Quantos lugares seguidos sem voz fazem uma lacuna: 3 × 20 ms = 60 ms.
pub const LACUNA_QUADROS: u32 = 3;

/// O que [`Sobressaltos`] contou até agora, cumulativo desde que a fonte nasceu.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ContagemDeSobressaltos {
    /// Trechos de [`LACUNA_QUADROS`] lugares ou mais sem voz.
    pub lacunas: u64,
    /// Chegadas depois de mais de [`TRAVADA_MS`] sem nada, com quem fala falando.
    pub travadas: u64,
    /// A mais longa dessas travadas, em milissegundos.
    pub maior_travada_ms: f64,
}

/// A última chegada que andou para a frente.
#[derive(Debug, Clone, Copy)]
struct Chegada {
    seq: u16,
    carimbo: u32,
    em_ms: f64,
}

/// Os contadores de uma fonte. Ver o módulo.
#[derive(Debug, Clone, Default)]
pub struct Sobressaltos {
    contagem: ContagemDeSobressaltos,
    ultima: Option<Chegada>,
    /// Já tocou voz alguma vez: o preenchimento do começo não é lacuna.
    ja_tocou: bool,
    /// Lugares seguidos sem voz no trecho em curso.
    sem_voz: u32,
    /// O trecho em curso teve ocultado ou silenciado (perda de rede).
    trecho_com_perda: bool,
    /// O trecho em curso passou por conforto (pausa de quem fala).
    trecho_com_conforto: bool,
    /// Uma travada foi vista enquanto o trecho corria.
    trecho_com_travada: bool,
}

impl Sobressaltos {
    /// Uma fonte que ainda não mandou nada.
    #[must_use]
    pub fn novo() -> Self {
        Self::default()
    }

    /// Um pacote chegou: o número de sequência, o carimbo de mídia e quando,
    /// em milissegundos de um relógio monotônico qualquer.
    ///
    /// Um pacote velho (reordenado ou repetido) não move nada: ele não diz
    /// quando a rede voltou.
    pub fn chegou(&mut self, seq: u16, carimbo: u32, em_ms: f64) {
        let agora = Chegada {
            seq,
            carimbo,
            em_ms,
        };
        let Some(antes) = self.ultima else {
            self.ultima = Some(agora);
            return;
        };
        let passos = seq.wrapping_sub(antes.seq);
        // Meia volta da sequência para trás é um pacote velho.
        if passos == 0 || passos > u16::MAX / 2 {
            return;
        }
        self.ultima = Some(agora);
        let silencio_ms = em_ms - antes.em_ms;
        if silencio_ms <= TRAVADA_MS {
            return;
        }
        // O carimbo que a sequência explica, com meio quadro de folga para um
        // emissor que arredonda o relógio ao trocar de aparelho.
        let explicado = u64::from(passos) * FRAME_SAMPLES as u64 + FRAME_SAMPLES as u64 / 2;
        let andou = u64::from(carimbo.wrapping_sub(antes.carimbo));
        if andou > explicado {
            // Pausa de quem fala: o carimbo saltou o silêncio.
            return;
        }
        self.contagem.travadas += 1;
        self.contagem.maior_travada_ms = self.contagem.maior_travada_ms.max(silencio_ms);
        if self.sem_voz > 0 {
            self.trecho_com_travada = true;
        }
    }

    /// O buffer decidiu um lugar. `voz` diz se o lugar tocou voz de verdade
    /// (um [`Decision::Play`], ou um quadro refeito pelo FEC).
    pub fn tocou<T>(&mut self, decisao: &Decision<T>, voz: bool) {
        if voz {
            self.fechar_o_trecho();
            self.ja_tocou = true;
            return;
        }
        if !self.ja_tocou {
            return;
        }
        match decisao {
            Decision::Play(_) => {
                // Um `Play` que não virou voz (o decodificador recusou) é um
                // lugar sem voz como os outros, e sem pista de pausa.
                self.sem_voz += 1;
            }
            Decision::Conceal | Decision::Silence => {
                self.sem_voz += 1;
                self.trecho_com_perda = true;
            }
            Decision::Starved => {
                self.sem_voz += 1;
            }
            Decision::Comfort => {
                self.sem_voz += 1;
                self.trecho_com_conforto = true;
            }
        }
    }

    /// O total até agora.
    #[must_use]
    pub fn contagem(&self) -> ContagemDeSobressaltos {
        self.contagem
    }

    /// A voz voltou: o trecho em curso vira lacuna, ou não.
    fn fechar_o_trecho(&mut self) {
        let foi_lacuna = self.sem_voz >= LACUNA_QUADROS
            && !self.trecho_com_conforto
            && (self.trecho_com_perda || self.trecho_com_travada);
        if foi_lacuna {
            self.contagem.lacunas += 1;
        }
        self.sem_voz = 0;
        self.trecho_com_perda = false;
        self.trecho_com_conforto = false;
        self.trecho_com_travada = false;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const Q: u32 = FRAME_SAMPLES as u32;

    fn play() -> Decision<()> {
        Decision::Play(())
    }

    /// Uma fala contínua, um pacote a cada 20 ms, sem nada de errado.
    #[test]
    fn fala_limpa_nao_conta_nada() {
        let mut s = Sobressaltos::novo();
        for i in 0..100_u16 {
            s.chegou(i, u32::from(i) * Q, f64::from(i) * 20.0);
            s.tocou(&play(), true);
        }
        assert_eq!(s.contagem(), ContagemDeSobressaltos::default());
    }

    /// O rádio para 150 ms e devolve tudo: a primeira chegada depois dele é
    /// uma travada, e a fila vazia no meio vira uma lacuna.
    #[test]
    fn o_radio_que_para_e_devolve_e_travada_e_lacuna() {
        let mut s = Sobressaltos::novo();
        for i in 0..10_u16 {
            s.chegou(i, u32::from(i) * Q, f64::from(i) * 20.0);
            s.tocou(&play(), true);
        }
        // 7 lugares famintos enquanto nada chega.
        for _ in 0..7 {
            s.tocou(&Decision::<()>::Starved, false);
        }
        // O pacote 10 chega 150 ms depois do 9, com o carimbo de um quadro.
        s.chegou(10, 10 * Q, 9.0 * 20.0 + 150.0);
        s.tocou(&play(), true);
        let contagem = s.contagem();
        assert_eq!(contagem.travadas, 1);
        assert!((contagem.maior_travada_ms - 150.0).abs() < 1e-9);
        assert_eq!(contagem.lacunas, 1);
    }

    /// O rádio perde o que estava no ar: a sequência pula, o carimbo pula na
    /// mesma medida, e isso é travada (nada chegou), não pausa.
    #[test]
    fn a_rajada_perdida_e_travada() {
        let mut s = Sobressaltos::novo();
        s.chegou(0, 0, 0.0);
        s.chegou(8, 8 * Q, 160.0);
        assert_eq!(s.contagem().travadas, 1);
    }

    /// Quem fala calou dois segundos: o número anda um, o carimbo salta a
    /// pausa. Não é travada, e o trecho de conforto não é lacuna.
    #[test]
    fn a_pausa_de_quem_fala_nao_e_travada_nem_lacuna() {
        let mut s = Sobressaltos::novo();
        s.chegou(0, 0, 0.0);
        s.tocou(&play(), true);
        for _ in 0..5 {
            s.tocou(&Decision::<()>::Starved, false);
        }
        for _ in 0..95 {
            s.tocou(&Decision::<()>::Comfort, false);
        }
        s.chegou(1, 100 * Q, 2000.0);
        s.tocou(&play(), true);
        assert_eq!(s.contagem(), ContagemDeSobressaltos::default());
    }

    /// Fila vazia sem travada nenhuma (uma pausa curta que o buffer pulou por
    /// ressincronia) não é lacuna: não há prova de rede.
    #[test]
    fn fila_vazia_sem_travada_nao_e_lacuna() {
        let mut s = Sobressaltos::novo();
        s.chegou(0, 0, 0.0);
        s.tocou(&play(), true);
        for _ in 0..4 {
            s.tocou(&Decision::<()>::Starved, false);
        }
        s.chegou(1, 30 * Q, 600.0);
        s.tocou(&play(), true);
        assert_eq!(s.contagem().lacunas, 0);
    }

    /// Perda de rede ocultada: três lugares seguidos são uma lacuna, dois não.
    #[test]
    fn tres_lugares_perdidos_sao_lacuna_dois_nao() {
        let mut s = Sobressaltos::novo();
        s.tocou(&play(), true);
        s.tocou(&Decision::<()>::Conceal, false);
        s.tocou(&Decision::<()>::Silence, false);
        s.tocou(&play(), true);
        assert_eq!(s.contagem().lacunas, 0);
        s.tocou(&Decision::<()>::Conceal, false);
        s.tocou(&Decision::<()>::Silence, false);
        s.tocou(&Decision::<()>::Silence, false);
        s.tocou(&play(), true);
        assert_eq!(s.contagem().lacunas, 1);
    }

    /// O quadro refeito pelo FEC tocou voz: o lugar dele quebra o trecho.
    #[test]
    fn o_quadro_do_fec_quebra_a_lacuna() {
        let mut s = Sobressaltos::novo();
        s.tocou(&play(), true);
        s.tocou(&Decision::<()>::Conceal, false);
        s.tocou(&Decision::<()>::Conceal, true);
        s.tocou(&Decision::<()>::Silence, false);
        s.tocou(&play(), true);
        assert_eq!(s.contagem().lacunas, 0);
    }

    /// O preenchimento do começo, antes da primeira voz, não é lacuna.
    #[test]
    fn o_comeco_nao_e_lacuna() {
        let mut s = Sobressaltos::novo();
        for _ in 0..10 {
            s.tocou(&Decision::<()>::Starved, false);
        }
        s.tocou(&play(), true);
        assert_eq!(s.contagem().lacunas, 0);
    }

    /// Um pacote reordenado que chega tarde não move a última chegada, e não
    /// fabrica travada na volta.
    #[test]
    fn o_pacote_velho_nao_move_nada() {
        let mut s = Sobressaltos::novo();
        s.chegou(5, 5 * Q, 100.0);
        s.chegou(4, 4 * Q, 300.0);
        s.chegou(6, 6 * Q, 310.0);
        assert_eq!(s.contagem().travadas, 1, "6 chegou 210 ms depois do 5");
        let mut s = Sobressaltos::novo();
        s.chegou(5, 5 * Q, 100.0);
        s.chegou(4, 4 * Q, 110.0);
        s.chegou(6, 6 * Q, 120.0);
        assert_eq!(s.contagem().travadas, 0);
    }

    /// A sequência dá a volta em 65535 sem fabricar travada nem pacote velho.
    #[test]
    fn a_volta_da_sequencia() {
        let mut s = Sobressaltos::novo();
        s.chegou(u16::MAX, 0, 0.0);
        s.chegou(0, Q, 20.0);
        s.chegou(1, 2 * Q, 200.0);
        assert_eq!(s.contagem().travadas, 1);
    }
}
