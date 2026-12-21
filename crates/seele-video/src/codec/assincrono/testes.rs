//! O mesmo laço da transmissão, com os eventos do sistema escritos à mão.
//! I pede uma imagem, O oferece uma saída e . significa fila vazia neste tique.
use super::*;
use std::collections::VecDeque;

#[derive(Default)]
struct Roteiro {
    fila: VecDeque<char>,
    entradas: Vec<(u8, bool)>,
    colhidas: usize,
    sem_bytes: bool,
    so_delta: bool,
    consultas: usize,
}

impl Roteiro {
    fn com(agenda: &str) -> Self {
        Self {
            fila: agenda.chars().collect(),
            ..Self::default()
        }
    }
}

impl Transformador for Roteiro {
    fn evento(&mut self) -> Result<Option<Evento>, ErroDeVideo> {
        self.consultas += 1;
        Ok(match self.fila.pop_front() {
            Some('I') => Some(Evento::Entrada),
            Some('O') => Some(Evento::Saida),
            Some('!') => {
                return Err(ErroDeVideo::CodecRecusou {
                    operacao: "ler o evento",
                    detalhe: "falha do transformador".into(),
                })
            }
            Some('.') | None => None,
            Some(_) => Some(Evento::Outro),
        })
    }

    fn entregar(&mut self, imagem: &QuadroI420, chave: bool) -> Result<i64, ErroDeVideo> {
        self.entradas.push((*imagem.luma().first().unwrap(), chave));
        Ok(i64::try_from(self.entradas.len()).unwrap())
    }

    fn colher(&mut self) -> Result<Option<Saida>, ErroDeVideo> {
        if self.sem_bytes {
            return Ok(None);
        }
        self.colhidas += 1;
        Ok(Some(Saida {
            quadro: QuadroCodificado {
                bytes: vec![self.colhidas as u8],
                chave: !self.so_delta && self.colhidas == 1,
            },
            carimbo: Some(i64::try_from(self.colhidas).unwrap()),
        }))
    }
}

fn imagem(id: u8) -> Option<QuadroI420> {
    Some(QuadroI420::novo(2, 2, vec![id; 4], vec![128], vec![128]).unwrap())
}

#[test]
fn dois_pedidos_seguidos_com_e_sem_saida_guardam_o_segundo() {
    for (agenda, saidas) in [("II", 0), ("IIO", 1)] {
        let mut mft = Roteiro::com(agenda);
        let mut fluxo = Fluxo::default();
        let agora = Instant::now();
        let a = fluxo.avancar(&mut mft, imagem(1), false, agora).unwrap();
        let b = fluxo.avancar(&mut mft, imagem(2), true, agora).unwrap();
        assert_eq!(mft.entradas, [(1, false), (2, true)], "{agenda}");
        assert_eq!(a.iter().chain(&b).count(), saidas, "{agenda}");
        assert_eq!(mft.colhidas, saidas);
        fluxo.avancar(&mut mft, imagem(3), false, agora).unwrap();
        assert_eq!(mft.entradas.len(), 2, "cada pedido vale uma vez");
    }
}

#[test]
fn alternancia_e_pedido_duplo_no_meio_do_fluxo() {
    for (agenda, saidas) in [("IOIOIO", 3), ("IOIIO", 2)] {
        let mut mft = Roteiro::com(agenda);
        let mut fluxo = Fluxo::default();
        let mut recebidas = Vec::new();
        for id in 1..=3 {
            if let Some(q) = fluxo
                .avancar(&mut mft, imagem(id), false, Instant::now())
                .unwrap()
            {
                recebidas.push(q.bytes);
            }
        }
        assert_eq!(
            mft.entradas,
            [(1, false), (2, false), (3, false)],
            "{agenda}"
        );
        assert_eq!(recebidas, (1..=saidas).map(|n| vec![n]).collect::<Vec<_>>());
    }
}

#[test]
fn colher_a_anterior_nao_perde_a_entrada_deste_tique() {
    let mut mft = Roteiro::com("I.OIO");
    let mut fluxo = Fluxo::default();
    let agora = Instant::now();
    assert!(fluxo
        .avancar(&mut mft, imagem(1), false, agora)
        .unwrap()
        .is_none());
    let primeira = fluxo
        .avancar(&mut mft, imagem(2), true, agora)
        .unwrap()
        .unwrap();
    assert_eq!(primeira.bytes, [1]);
    assert_eq!(mft.entradas, [(1, false), (2, true)]);
    let segunda = fluxo
        .avancar(&mut mft, None, false, agora)
        .unwrap()
        .unwrap();
    assert_eq!(segunda.bytes, [2]);
}

#[test]
fn janela_parada_entrega_o_ultimo_quadro_mesmo_sem_nova_captura() {
    // Nem a permissão para enviar, nem a saída estavam prontas no tique da captura.
    let mut mft = Roteiro::com(".I.O");
    let mut fluxo = Fluxo::default();
    let agora = Instant::now();
    assert!(fluxo
        .avancar(&mut mft, imagem(42), true, agora)
        .unwrap()
        .is_none());
    assert!(fluxo
        .avancar(&mut mft, None, false, agora)
        .unwrap()
        .is_none());
    let saida = fluxo
        .avancar(&mut mft, None, false, agora)
        .unwrap()
        .unwrap();
    assert!(saida.chave);
    assert_eq!(mft.entradas, [(42, true)]);
    assert!(fluxo
        .avancar(&mut mft, None, false, agora + PRAZO)
        .unwrap()
        .is_none());
    assert_eq!(mft.colhidas, 1);
}

#[test]
fn antes_da_permissao_so_fica_a_imagem_mais_recente_e_o_pedido_de_chave() {
    let mut mft = Roteiro::com("..IO");
    let mut fluxo = Fluxo::default();
    for id in 1..=3 {
        fluxo
            .avancar(&mut mft, imagem(id), id == 1, Instant::now())
            .unwrap();
    }
    assert_eq!(mft.entradas, [(3, true)]);
}

#[test]
fn falta_de_entrada_ou_de_saida_tem_prazo_mesmo_com_imagens_e_eventos_novos() {
    for (agenda, falta) in [("x..", "entrada"), ("III.xx", "saída")] {
        let mut mft = Roteiro::com(agenda);
        let mut fluxo = Fluxo::default();
        let agora = Instant::now();
        fluxo.avancar(&mut mft, imagem(1), false, agora).unwrap();
        fluxo
            .avancar(
                &mut mft,
                imagem(2),
                false,
                agora + PRAZO - Duration::from_millis(1),
            )
            .unwrap();
        let erro = fluxo
            .avancar(&mut mft, None, false, agora + PRAZO)
            .unwrap_err();
        assert!(erro.to_string().contains(falta), "{erro}");
    }
}

#[test]
fn nem_fila_vazia_nem_fila_infinita_prendem_a_bomba() {
    for agenda in [String::new(), "x".repeat(10_000)] {
        let mut mft = Roteiro::com(&agenda);
        let mut fluxo = Fluxo::default();
        assert!(fluxo
            .avancar(&mut mft, imagem(1), false, Instant::now())
            .unwrap()
            .is_none());
        assert!(mft.consultas <= EVENTOS_POR_PASSO);
    }
}

#[test]
fn erro_do_sistema_chega_sem_esperar_o_prazo() {
    let mut mft = Roteiro::com("!");
    let mut fluxo = Fluxo::default();
    let erro = fluxo
        .avancar(&mut mft, imagem(1), false, Instant::now())
        .unwrap_err();
    assert!(erro.to_string().contains("falha do transformador"));
}

#[test]
fn a_quinta_imagem_nao_sobrescreve_a_primeira_ainda_retida() {
    use std::{cell::Cell, rc::Rc};
    const SEM_RETENCAO: u32 = 0x100;
    // Falta de informação, flags zeradas e outra bandeira presente.
    for flags in [None, Some(0), Some(0x04), Some(0x08)] {
        let mut amostras = Amostras::novas(flags, SEM_RETENCAO);
        let mut retidas = Vec::new();
        for id in 1..=9 {
            let amostra = amostras.obter(|| Ok(Rc::new(Cell::new(0)))).unwrap();
            amostra.set(id);
            retidas.push(amostra);
        }
        let lidas: Vec<_> = retidas.iter().map(|a| a.get()).collect();
        assert_eq!(lidas, (1..=9).collect::<Vec<_>>(), "{flags:?}");
    }
}

#[test]
fn so_a_garantia_explicita_permite_reusar_a_amostra() {
    use std::rc::Rc;
    const SEM_RETENCAO: u32 = 0x100;
    let mut amostras = Amostras::novas(Some(SEM_RETENCAO | 4), SEM_RETENCAO);
    let primeira = amostras.obter(|| Ok(Rc::new(1))).unwrap();
    let segunda = amostras.obter(|| Ok(Rc::new(2))).unwrap();
    assert!(Rc::ptr_eq(&primeira, &segunda));
}

#[test]
fn cada_saida_com_um_quadro_de_atraso_renova_o_prazo_enquanto_a_janela_muda() {
    let mut mft = Roteiro::com("I.IOIOIOIO");
    let mut fluxo = Fluxo::default();
    let inicio = Instant::now();
    fluxo.avancar(&mut mft, imagem(1), false, inicio).unwrap();
    // Mais de um prazo inteiro com a saída sempre um quadro atrás.
    for passo in 1_u8..=4 {
        let agora = inicio + PRAZO / 2 * u32::from(passo);
        let saida = fluxo
            .avancar(&mut mft, imagem(passo + 1), false, agora)
            .unwrap()
            .unwrap();
        assert_eq!(saida.bytes, [passo]);
    }
    // O último progresso renova o prazo, mas não quita a quinta entrega.
    let erro = fluxo
        .avancar(&mut mft, None, false, inicio + PRAZO * 3)
        .unwrap_err();
    assert!(erro.to_string().contains("saída"), "{erro}");
}

#[test]
fn uma_saida_antiga_nao_quita_a_imagem_seguinte_se_o_motor_parar() {
    let mut mft = Roteiro::com("II.O");
    let mut fluxo = Fluxo::default();
    let agora = Instant::now();
    fluxo.avancar(&mut mft, imagem(1), true, agora).unwrap();
    let anterior = fluxo
        .avancar(&mut mft, imagem(2), false, agora)
        .unwrap()
        .unwrap();
    assert_eq!(anterior.bytes, [1]);
    assert_eq!(mft.entradas.len(), 2);
    let erro = fluxo
        .avancar(&mut mft, None, false, agora + PRAZO)
        .unwrap_err();
    assert!(erro.to_string().contains("saída"), "{erro}");
}

#[test]
fn duas_saidas_antes_da_proxima_entrada_chegam_na_ordem() {
    let mut mft = Roteiro::com("II..OOIO");
    let mut fluxo = Fluxo::default();
    let agora = Instant::now();
    let mut recebidas = Vec::new();
    for nova in [imagem(1), imagem(2), imagem(3), None, None] {
        if let Some(q) = fluxo.avancar(&mut mft, nova, false, agora).unwrap() {
            recebidas.push(q.bytes);
        }
    }
    assert_eq!(recebidas, [vec![1], vec![2], vec![3]]);
    assert_eq!(mft.entradas, [(1, false), (2, false), (3, false)]);
    assert_eq!(mft.colhidas, 3);
    assert!(fluxo
        .avancar(&mut mft, None, false, agora + PRAZO)
        .unwrap()
        .is_none());
}

#[test]
fn pedido_em_voo_nao_forca_duas_chaves_e_o_seguinte_continua_valendo() {
    // Saída antes da permissão, depois dela ou com crédito do passo anterior.
    for agenda in ["I.OII", "I.IOI", "II.OI"] {
        let mut mft = Roteiro::com(agenda);
        let mut fluxo = Fluxo::default();
        let agora = Instant::now();
        fluxo.avancar(&mut mft, imagem(1), true, agora).unwrap();
        // A bomba só pode baixar o pedido depois de ver esta saída.
        let chave = fluxo.avancar(&mut mft, imagem(2), true, agora).unwrap();
        assert!(chave.unwrap().chave, "{agenda}");
        assert_eq!(mft.entradas, [(1, true), (2, false)], "{agenda}");
        // Outra solicitação já no próximo tique, sem uma borda falsa entre elas.
        fluxo.avancar(&mut mft, imagem(3), true, agora).unwrap();
        assert_eq!(mft.entradas.get(2), Some(&(3, true)), "{agenda}");
    }
}

#[test]
fn pedido_em_voo_ignora_delta_anterior_mas_pode_insistir_se_foi_recusado() {
    let mut mft = Roteiro::com("I.I.IOIOI");
    mft.so_delta = true;
    let mut fluxo = Fluxo::default();
    for id in 1..=5 {
        fluxo
            .avancar(&mut mft, imagem(id), id >= 2, Instant::now())
            .unwrap();
    }
    // A 1ª saída só responde à imagem 1. A 2ª responde à 2, sem IDR.
    assert_eq!(
        mft.entradas,
        [(1, false), (2, true), (3, false), (4, false), (5, true)]
    );
}

#[test]
fn pedido_ja_atendido_durante_a_pausa_nao_forca_outra_chave() {
    let mut mft = Roteiro::com("I.OIO");
    let mut fluxo = Fluxo::default();
    let agora = Instant::now();
    fluxo.avancar(&mut mft, imagem(1), true, agora).unwrap();
    assert!(
        fluxo
            .avancar(&mut mft, None, true, agora)
            .unwrap()
            .unwrap()
            .chave
    );
    fluxo.avancar(&mut mft, imagem(2), false, agora).unwrap();
    assert_eq!(mft.entradas, [(1, true), (2, false)]);
}

#[test]
fn um_aviso_sem_quadro_nao_reinicia_o_prazo_de_saida() {
    let mut mft = Roteiro::com("I.O.O");
    mft.sem_bytes = true;
    let mut fluxo = Fluxo::default();
    let agora = Instant::now();
    fluxo.avancar(&mut mft, imagem(1), false, agora).unwrap();
    assert!(fluxo
        .avancar(&mut mft, None, false, agora + PRAZO / 2)
        .unwrap()
        .is_none());
    let erro = fluxo
        .avancar(&mut mft, None, false, agora + PRAZO)
        .unwrap_err();
    assert!(erro.to_string().contains("saída"), "{erro}");
    assert!(mft.fila.is_empty());
}
