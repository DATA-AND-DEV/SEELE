//! **Toda chave sai com SPS e PPS na frente.**
//!
//! Quem assiste só arma o decodificador com uma chave que traga o SPS — é dele
//! que sai o perfil (`palco-imagem.js`, `armarPeloSps`). O OpenH264 repete SPS e
//! PPS em toda IDR; um codificador do sistema pode mandá-los só na primeira, e
//! aí quem entra depois, ou quem perdeu a referência, recebe chave atrás de
//! chave que não arma nada.
//!
//! Aqui o último SPS e o último PPS que passaram ficam guardados, e uma chave
//! que chega sem eles ganha os dois logo antes da primeira fatia. São
//! cabeçalhos, sem pixel nenhum; esquecidos a cada fluxo novo, porque o
//! codificador novo tem os dele.

use std::borrow::Cow;

/// O código de início que vai na frente do que é acrescentado.
const INICIO: [u8; 4] = [0, 0, 0, 1];

const SPS: u8 = 7;
const PPS: u8 = 8;
const IDR: u8 = 5;

/// O último SPS e o último PPS deste fluxo.
#[derive(Debug, Default)]
pub(super) struct CabecalhosDaChave {
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
}

/// Uma unidade NAL dentro do quadro Annex-B.
struct Unidade<'a> {
    /// Onde o código de início dela começa, com o zero a mais do de 4 bytes.
    codigo: usize,
    corpo: &'a [u8],
}

impl Unidade<'_> {
    fn tipo(&self) -> u8 {
        self.corpo.first().map_or(0, |b| b & 0x1f)
    }

    /// Fatia de imagem (1 a 5): o que tem de vir depois dos cabeçalhos.
    fn e_fatia(&self) -> bool {
        (1..=5).contains(&self.tipo())
    }
}

/// As unidades de um quadro Annex-B, na ordem.
fn unidades(bytes: &[u8]) -> Vec<Unidade<'_>> {
    let inicios: Vec<usize> = bytes
        .windows(3)
        .enumerate()
        .filter(|(_, janela)| *janela == [0, 0, 1])
        .map(|(i, _)| i)
        .collect();
    let mut saida = Vec::with_capacity(inicios.len());
    for (n, &inicio) in inicios.iter().enumerate() {
        let fim = inicios.get(n + 1).copied().unwrap_or(bytes.len());
        let Some(corpo) = bytes.get(inicio + 3..fim) else {
            continue;
        };
        // Os zeros do fim são o zero a mais do próximo código de 4 bytes, ou
        // enchimento: o RBSP termina num bit 1, nunca num byte zero.
        let util = corpo.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
        let Some(corpo) = corpo.get(..util) else {
            continue;
        };
        let codigo = if inicio > 0 && bytes.get(inicio - 1) == Some(&0) {
            inicio - 1
        } else {
            inicio
        };
        if !corpo.is_empty() {
            saida.push(Unidade { codigo, corpo });
        }
    }
    saida
}

impl CabecalhosDaChave {
    /// Fluxo novo, codificador novo: o que estava guardado não vale mais.
    pub(super) fn esquecer(&mut self) {
        self.sps = None;
        self.pps = None;
    }

    /// Os bytes como devem sair: iguais, ou com o SPS e o PPS que faltavam.
    ///
    /// Só mexe numa chave (a marca do codificador, ou uma fatia IDR) a que
    /// falta um dos dois e que tem o que faltava guardado. Sem cópia no caso
    /// comum, que é todo quadro que não é chave.
    pub(super) fn completar<'a>(&mut self, bytes: &'a [u8], chave: bool) -> Cow<'a, [u8]> {
        let partes = unidades(bytes);
        let (mut tem_sps, mut tem_pps, mut tem_idr) = (false, false, false);
        let mut primeira_fatia = None;
        for parte in &partes {
            match parte.tipo() {
                SPS => {
                    tem_sps = true;
                    if self.sps.as_deref() != Some(parte.corpo) {
                        self.sps = Some(parte.corpo.to_vec());
                    }
                }
                PPS => {
                    tem_pps = true;
                    if self.pps.as_deref() != Some(parte.corpo) {
                        self.pps = Some(parte.corpo.to_vec());
                    }
                }
                tipo => {
                    tem_idr |= tipo == IDR;
                    if parte.e_fatia() && primeira_fatia.is_none() {
                        primeira_fatia = Some(parte.codigo);
                    }
                }
            }
        }
        if !(chave || tem_idr) || (tem_sps && tem_pps) {
            return Cow::Borrowed(bytes);
        }
        let faltam: Vec<&[u8]> = [
            (!tem_sps).then_some(self.sps.as_deref()).flatten(),
            (!tem_pps).then_some(self.pps.as_deref()).flatten(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if faltam.is_empty() {
            return Cow::Borrowed(bytes);
        }
        // Antes da primeira fatia, e não no começo: um delimitador de unidade
        // de acesso ou um SEI que já esteja na frente continua na frente.
        let ponto = primeira_fatia.unwrap_or(0).min(bytes.len());
        let (antes, depois) = bytes.split_at(ponto);
        let extra: usize = faltam.iter().map(|nal| INICIO.len() + nal.len()).sum();
        let mut saida = Vec::with_capacity(bytes.len() + extra);
        saida.extend_from_slice(antes);
        for nal in faltam {
            saida.extend_from_slice(&INICIO);
            saida.extend_from_slice(nal);
        }
        saida.extend_from_slice(depois);
        Cow::Owned(saida)
    }
}

/// Os tipos de NAL de um quadro, na ordem. Para os testes daqui e da bomba.
#[cfg(test)]
pub(super) fn tipos(bytes: &[u8]) -> Vec<u8> {
    unidades(bytes).iter().map(Unidade::tipo).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    const SPS_A: [u8; 6] = [0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01];
    const PPS_A: [u8; 4] = [0x68, 0xce, 0x3c, 0x80];

    fn nal(corpo: &[u8]) -> Vec<u8> {
        let mut v = INICIO.to_vec();
        v.extend_from_slice(corpo);
        v
    }

    fn quadro(partes: &[&[u8]]) -> Vec<u8> {
        partes.iter().flat_map(|p| nal(p)).collect()
    }

    /// O caminho de hardware simulado: SPS e PPS só na primeira IDR.
    #[test]
    fn a_idr_sem_cabecalho_ganha_o_sps_e_o_pps_da_anterior() {
        let mut c = CabecalhosDaChave::default();
        let primeira = quadro(&[&SPS_A, &PPS_A, &[0x65, 0x88, 0x84]]);
        assert_eq!(c.completar(&primeira, true).as_ref(), &primeira[..]);
        let delta = quadro(&[&[0x41, 0x9a, 0x02]]);
        assert!(matches!(c.completar(&delta, false), Cow::Borrowed(_)));
        let segunda = quadro(&[&[0x65, 0x88, 0x99]]);
        let saida = c.completar(&segunda, true);
        assert_eq!(tipos(&saida), vec![SPS, PPS, IDR]);
        assert_eq!(
            saida.as_ref(),
            &quadro(&[&SPS_A, &PPS_A, &[0x65, 0x88, 0x99]])[..]
        );
    }

    #[test]
    fn so_o_que_falta_entra_e_entra_depois_do_delimitador() {
        let mut c = CabecalhosDaChave::default();
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        // Delimitador (9), SPS presente, PPS ausente, código de 3 bytes.
        let mut so_sps = quadro(&[&[0x09, 0xf0], &SPS_A]);
        so_sps.extend_from_slice(&[0, 0, 1, 0x65, 2]);
        let saida = c.completar(&so_sps, true);
        assert_eq!(tipos(&saida), vec![9, SPS, PPS, IDR]);
    }

    #[test]
    fn a_fatia_idr_sem_a_marca_de_chave_tambem_e_completada() {
        let mut c = CabecalhosDaChave::default();
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        let idr = quadro(&[&[0x65, 7]]);
        let saida = c.completar(&idr, false);
        assert_eq!(tipos(&saida), vec![SPS, PPS, IDR]);
    }

    #[test]
    fn sem_nada_guardado_ou_depois_de_esquecer_a_chave_sai_como_veio() {
        let mut c = CabecalhosDaChave::default();
        let sozinha = quadro(&[&[0x65, 7]]);
        assert!(matches!(c.completar(&sozinha, true), Cow::Borrowed(_)));
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        c.esquecer();
        assert!(matches!(c.completar(&sozinha, true), Cow::Borrowed(_)));
    }

    #[test]
    fn o_sps_novo_substitui_o_guardado() {
        let mut c = CabecalhosDaChave::default();
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        let sps_b = [0x67, 0x42, 0xc0, 0x28, 0xda, 0x02];
        c.completar(&quadro(&[&sps_b, &PPS_A, &[0x65, 1]]), true);
        let idr = quadro(&[&[0x65, 9]]);
        let saida = c.completar(&idr, true);
        assert_eq!(saida.as_ref(), &quadro(&[&sps_b, &PPS_A, &[0x65, 9]])[..]);
    }
}
