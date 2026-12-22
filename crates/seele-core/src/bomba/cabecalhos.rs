//! **Toda chave sai com SPS e PPS na frente, e quadro nenhum sai com o que o
//! RTP perde no caminho: o delimitador, o enchimento e o PPS repetido.**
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
//!
//! # O delimitador e o enchimento
//!
//! O empacotador H.264 do RTP (`str0m`, `packet/h264.rs`) joga fora o
//! delimitador de unidade de acesso (NAL 9) e o enchimento (NAL 12). Num
//! servidor cego e na nuvem, o que vem antes da primeira fatia entra na
//! conferência da cifra (`seele_proto::cifra_de_midia`): quem recebe confere
//! sem eles, a etiqueta não bate, e o quadro é recusado. A NVIDIA põe o
//! delimitador na frente de toda chave, e foi essa a tela preta de 21/12/2026.
//! Os dois saem aqui, antes de cifrar. Não fazem falta a decodificador nenhum,
//! e tirá-los de quem envia serve ao servidor e à página que já estão no ar.
//!
//! # O PPS a mais, e o PPS sozinho
//!
//! O mesmo empacotador guarda um SPS e um PPS, e só os solta juntos, antes da
//! unidade seguinte. O PPS repetido na chave, ou mandado sozinho num quadro
//! comum, não chega, e o quadro é recusado pelo mesmo motivo. **O codificador da
//! Intel repete o PPS em todo quadro por padrão** (`RepeatPPS`, no
//! `mfxstructures.h` do libvpl): a chave abriria, e a imagem ficaria parada. O
//! repetido sai aqui; o que é novo leva o SPS guardado na frente. A RTX 4070 Ti
//! manda um de cada, só nas chaves, e nenhum PC com Intel ou AMD foi medido.
//!
//! **Dois PPS diferentes no mesmo quadro continuam sem passar:** o empacotador
//! só leva o último, e a imagem pode usar os dois.
//!
//! **Só antes da primeira fatia.** Dela em diante os bytes são a imagem,
//! cifrada numa peça só, e nada ali é tocado.

use std::borrow::Cow;

/// O código de início que vai na frente do que é acrescentado.
const INICIO: [u8; 4] = [0, 0, 0, 1];

const SPS: u8 = 7;
const PPS: u8 = 8;
const IDR: u8 = 5;
/// O delimitador de unidade de acesso.
const DELIMITADOR: u8 = 9;
const ENCHIMENTO: u8 = 12;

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

    /// O que o empacotador do RTP não leva.
    fn o_rtp_joga_fora(&self) -> bool {
        matches!(self.tipo(), DELIMITADOR | ENCHIMENTO)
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

    /// Os bytes como devem sair: sem o delimitador, o enchimento e o PPS
    /// repetido de antes da primeira fatia, e com o SPS e o PPS que faltavam.
    ///
    /// Os dois só faltam numa chave (a marca do codificador, ou uma fatia IDR)
    /// ou num quadro comum com um PPS novo, e só entram se já passaram por
    /// aqui. Sem cópia no caso comum: o quadro que já vem pronto, e o que só
    /// tem o que tirar no começo.
    pub(super) fn completar<'a>(&mut self, bytes: &'a [u8], chave: bool) -> Cow<'a, [u8]> {
        let partes = unidades(bytes);
        let saida = self.montar(bytes, &partes, chave);
        for parte in &partes {
            let guardado = match parte.tipo() {
                SPS => &mut self.sps,
                PPS => &mut self.pps,
                _ => continue,
            };
            if guardado.as_deref() != Some(parte.corpo) {
                *guardado = Some(parte.corpo.to_vec());
            }
        }
        saida
    }

    /// O quadro de [`Self::completar`], com o que estava guardado **antes** dele.
    fn montar<'a>(&self, bytes: &'a [u8], partes: &[Unidade<'_>], chave: bool) -> Cow<'a, [u8]> {
        // Sem fatia não há imagem, e não há antes dela.
        let Some((antes, ponto)) = partes
            .iter()
            .position(Unidade::e_fatia)
            .and_then(|n| Some((partes.get(..n)?, partes.get(n)?.codigo)))
        else {
            return Cow::Borrowed(bytes);
        };
        let chave = chave || partes.iter().any(|parte| parte.tipo() == IDR);
        let tem = |tipo| antes.iter().any(|parte| parte.tipo() == tipo);
        let mut falta_sps = self.sps.as_deref().filter(|_| !tem(SPS));
        let falta_pps = self.pps.as_deref().filter(|_| !tem(PPS));
        // O PPS sozinho que quem assiste já tem: ele veio com a última chave.
        let ja_foi = self
            .pps
            .as_deref()
            .filter(|_| !chave && falta_sps.is_some());

        let mut saida = Vec::new();
        let mut desde = 0;
        for (n, esta) in antes.iter().enumerate() {
            let e_pps = esta.tipo() == PPS;
            let repetido = || {
                ja_foi == Some(esta.corpo) || antes.iter().take(n).any(|a| a.corpo == esta.corpo)
            };
            if esta.o_rtp_joga_fora() || (e_pps && repetido()) {
                saida.extend_from_slice(bytes.get(desde..esta.codigo).unwrap_or_default());
                // Cada unidade vai do código dela ao da seguinte.
                desde = antes.get(n + 1).map_or(ponto, |seguinte| seguinte.codigo);
            } else if let Some(sps) = falta_sps.filter(|_| e_pps) {
                // Colado no PPS, e não na fatia: os dois só chegam juntos, e um
                // SEI entre eles passaria na frente.
                saida.extend_from_slice(bytes.get(desde..esta.codigo).unwrap_or_default());
                saida.extend_from_slice(&INICIO);
                saida.extend_from_slice(sps);
                desde = esta.codigo;
                falta_sps = None;
            }
        }
        // Antes da primeira fatia, e não no começo: um SEI que já esteja na
        // frente continua na frente.
        for nal in [falta_sps, falta_pps]
            .into_iter()
            .flatten()
            .filter(|_| chave)
        {
            saida.extend_from_slice(bytes.get(desde..ponto).unwrap_or_default());
            saida.extend_from_slice(&INICIO);
            saida.extend_from_slice(nal);
            desde = ponto;
        }
        let resto = bytes.get(desde..).unwrap_or_default();
        if saida.is_empty() {
            return Cow::Borrowed(resto);
        }
        saida.extend_from_slice(resto);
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

    // A 4070 Ti entregou [9, 7, 8, 5] nas 18 chaves da sonda. Cobrimos
    // também [9, 1] nos quadros comuns, independentemente do codificador.
    #[test]
    fn a_chave_da_nvidia_e_o_quadro_comum_saem_sem_o_delimitador_do_rtp() {
        let mut c = CabecalhosDaChave::default();
        let idr = [0x65, 0x88, 0x84];
        let chave = quadro(&[&[9, 0x10], &SPS_A, &PPS_A, &idr]);
        assert_eq!(
            c.completar(&chave, true).as_ref(),
            quadro(&[&SPS_A, &PPS_A, &idr])
        );
        let delta = [0, 0, 1, 9, 0x30, 0, 0, 1, 0x41, 0x9a, 2];
        assert_eq!(c.completar(&delta, false).as_ref(), &delta[5..]);
    }

    #[test]
    fn limpa_o_enchimento_e_repete_os_cabecalhos_sem_tocar_na_imagem() {
        let mut c = CabecalhosDaChave::default();
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        let sei = [6, 0, 0, 3, 1, 0x80];
        let idr = [0x65, 0x88, 1];
        let enchimento = [12, 0xff, 0x80];
        let mut entrada = quadro(&[&[9, 0x10], &sei, &enchimento, &idr, &enchimento, &idr]);
        entrada.extend_from_slice(&[0, 0]);
        let mut esperado = quadro(&[&sei, &SPS_A, &PPS_A, &idr, &enchimento, &idr]);
        esperado.extend_from_slice(&[0, 0]);
        assert_eq!(c.completar(&entrada, true).as_ref(), esperado);
    }

    #[test]
    fn a_limpeza_so_alcanca_o_prefixo_de_uma_imagem() {
        let mut c = CabecalhosDaChave::default();
        for bytes in [
            quadro(&[&[9, 0x10], &[12, 0x80]]),
            quadro(&[&[0x41, 0x90], &[9, 0x30], &[12, 0x80]]),
            quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]),
        ] {
            assert!(matches!(c.completar(&bytes, false), Cow::Borrowed(_)));
        }
    }

    /// O RTP só leva o SPS e o PPS juntos, e um de cada: o PPS a mais, ou
    /// sozinho, se perde no caminho, e quem assiste recusava o quadro.
    #[test]
    fn o_pps_repetido_sai_uma_vez_e_o_quadro_comum_nao_o_leva_de_novo() {
        let mut c = CabecalhosDaChave::default();
        let idr = [0x65, 0x88, 0x84];
        let chave = quadro(&[&SPS_A, &PPS_A, &PPS_A, &idr]);
        assert_eq!(
            c.completar(&chave, true).as_ref(),
            quadro(&[&SPS_A, &PPS_A, &idr])
        );
        let comum = [0x41, 0x9a, 2];
        let saida = quadro(&[&[9, 0x30], &PPS_A, &comum]);
        let saida = c.completar(&saida, false);
        assert_eq!(saida.as_ref(), quadro(&[&comum]));
        assert!(matches!(saida, Cow::Borrowed(_)));
        // Com o SPS ao lado, os dois chegam: fica como veio.
        let com_os_dois = quadro(&[&SPS_A, &PPS_A, &comum]);
        assert_eq!(c.completar(&com_os_dois, false).as_ref(), com_os_dois);
    }

    #[test]
    fn o_pps_novo_leva_o_sps_guardado_na_frente() {
        let mut c = CabecalhosDaChave::default();
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        let pps_b = [0x68, 0x5b, 0x3c, 0x80];
        let comum = [0x41, 0x9a, 2];
        assert_eq!(
            c.completar(&quadro(&[&pps_b, &comum]), false).as_ref(),
            quadro(&[&SPS_A, &pps_b, &comum])
        );
        assert_eq!(
            c.completar(&quadro(&[&pps_b, &comum]), false).as_ref(),
            quadro(&[&comum]),
            "o PPS novo já tinha ido"
        );
        // Na chave, colado no PPS: um SEI entre os dois sairia na frente deles.
        let (sei, idr) = ([6, 5, 1, 0x80], [0x65, 7]);
        assert_eq!(
            c.completar(&quadro(&[&pps_b, &sei, &idr]), true).as_ref(),
            quadro(&[&SPS_A, &pps_b, &sei, &idr])
        );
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
    fn so_o_que_falta_entra_e_entra_antes_da_fatia() {
        let mut c = CabecalhosDaChave::default();
        c.completar(&quadro(&[&SPS_A, &PPS_A, &[0x65, 1]]), true);
        // Delimitador (9), SPS presente, PPS ausente, código de 3 bytes.
        let mut so_sps = quadro(&[&[0x09, 0xf0], &SPS_A]);
        so_sps.extend_from_slice(&[0, 0, 1, 0x65, 2]);
        let saida = c.completar(&so_sps, true);
        assert_eq!(tipos(&saida), vec![SPS, PPS, IDR]);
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
