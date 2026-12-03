//! A prova da nuvem (partes N1 e N1b do plano `2026-12-02-voz-e-tela-pela-nuvem`).
//!
//! A N1b (rodada 2) mede as correções das travadas sob perda: `--correcoes`
//! com `controle`, `rtx`, `periodica` e `ritmo` (ver a medida, «Rodada 2»).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::large_enum_variant,
    missing_docs,
    reason = "bancada de medida: falha é pânico, os números cabem nas conversões, \
              e um cifrador por célula não pede caixa"
)]

// ---- a cifra descartável ------------------------------------------------------

/// A cifra de quadro da prova: AES-256-GCM, um quadro por vez, com um
/// cabeçalho de 9 bytes (época `u8`, contador `u64`) **no fim** do quadro, para
/// não estragar o começo que o empacotador lê. Descartável: a de verdade é a
/// da N3 (`seele_proto::cifra_de_midia`), e esta existe só para responder que
/// forma passa pelo SFU.
mod cifra {
    /// Como o quadro de vídeo é cifrado.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Forma {
        /// Sem cifra: o caminho de hoje.
        Claro,
        /// O quadro Annex-B inteiro cifrado, começos de NAL incluídos.
        Inteiro,
        /// O começo de cada NAL e os primeiros `claro` bytes de cada fatia
        /// (NAL 1 a 5) em claro, SPS e PPS inteiros em claro, o resto cifrado
        /// e **escapado** (a prevenção de emulação do H.264: nenhum `00 00 0x`
        /// com x ≤ 3 dentro do que foi cifrado).
        Nal { claro: usize },
        /// A cifra de verdade, a da N3 (`seele_proto::cifra_de_midia`), com o
        /// `bytes_em_claro` dela. Não passa por este módulo: ver `Saida`.
        DaN3,
    }

    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::Aes256Gcm;

    pub(crate) const CABECALHO: usize = 9;
    pub(crate) const ETIQUETA: usize = 16;

    #[derive(Debug, PartialEq, Eq)]
    pub(crate) enum Erro {
        Curto,
        Autenticacao,
        SemFatia,
    }

    pub(crate) struct Cifrador {
        pub(crate) epoca: u8,
        pub(crate) remetente: u32,
        contador: u64,
        aead: Aes256Gcm,
    }

    fn nonce(remetente: u32, contador: u64) -> [u8; 12] {
        let mut n = [0_u8; 12];
        n[..4].copy_from_slice(&remetente.to_be_bytes());
        n[4..].copy_from_slice(&contador.to_be_bytes());
        n
    }

    fn e_fatia(nal: &[u8]) -> bool {
        matches!(nal.first().map(|b| b & 0x1F), Some(1..=5))
    }

    /// Quantos zeros terminam `dados` (até 2: é o que a regra de escape olha).
    fn zeros_no_fim(dados: &[u8]) -> usize {
        dados.iter().rev().take(2).take_while(|b| **b == 0).count()
    }

    /// A prevenção de emulação do H.264 (7.4.1): depois de dois zeros, um byte
    /// ≤ 3 ganha um `03` antes. `zeros` é quantos zeros vieram logo antes de
    /// `dados`. O fim leva `0x80`, como o `rbsp_stop_one_bit`: assim o trecho
    /// nunca termina em zero, que o próximo começo de NAL engoliria.
    fn escapar(dados: &[u8], mut zeros: usize, saida: &mut Vec<u8>) {
        for &b in dados {
            if zeros >= 2 && b <= 3 {
                saida.push(3);
                zeros = 0;
            }
            saida.push(b);
            zeros = if b == 0 { zeros + 1 } else { 0 };
        }
        saida.push(0x80);
    }

    fn desescapar(dados: &[u8], mut zeros: usize) -> Option<Vec<u8>> {
        let (&fim, dados) = dados.split_last()?;
        if fim != 0x80 {
            return None;
        }
        let mut saida = Vec::with_capacity(dados.len());
        for &b in dados {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            saida.push(b);
            zeros = if b == 0 { zeros + 1 } else { 0 };
        }
        Some(saida)
    }

    impl Cifrador {
        pub(crate) fn novo(chave: [u8; 32], epoca: u8, remetente: u32) -> Self {
            Self {
                epoca,
                remetente,
                contador: 0,
                aead: Aes256Gcm::new(&chave.into()),
            }
        }

        fn cabecalho(&self) -> [u8; CABECALHO] {
            let mut c = [0_u8; CABECALHO];
            c[0] = self.epoca;
            c[1..].copy_from_slice(&self.contador.to_be_bytes());
            c
        }

        /// Cifra `claro` com `aad` = cabeçalho ‖ `extra`, e devolve cifra ‖
        /// etiqueta ‖ cabeçalho. O contador anda.
        fn selar(&mut self, segredo: &[u8], extra: &[u8]) -> Vec<u8> {
            let cabecalho = self.cabecalho();
            let mut aad = cabecalho.to_vec();
            aad.extend_from_slice(extra);
            let n = nonce(self.remetente, self.contador);
            let mut saida = self
                .aead
                .encrypt(
                    &n.into(),
                    Payload {
                        msg: segredo,
                        aad: &aad,
                    },
                )
                .expect("AES-GCM não falha ao cifrar");
            saida.extend_from_slice(&cabecalho);
            self.contador += 1;
            saida
        }

        /// A voz (e o vídeo na forma `Inteiro`): tudo cifrado.
        pub(crate) fn cifrar_tudo(&mut self, quadro: &[u8]) -> Vec<u8> {
            self.selar(quadro, &[])
        }

        pub(crate) fn cifrar_video(&mut self, forma: Forma, quadro: &[u8]) -> Vec<u8> {
            let claro = match forma {
                Forma::Claro => return quadro.to_vec(),
                Forma::Inteiro => return self.cifrar_tudo(quadro),
                Forma::Nal { claro } => claro,
                Forma::DaN3 => unreachable!("a forma da N3 cifra pelo seele_proto"),
            };
            let unidades = nals(quadro);
            // (o que fica em claro, o que é cifrado) de cada NAL.
            let partes: Vec<(&[u8], Option<&[u8]>)> = unidades
                .iter()
                .map(|nal| {
                    if e_fatia(nal) && nal.len() > claro {
                        (&nal[..claro], Some(&nal[claro..]))
                    } else {
                        (*nal, None)
                    }
                })
                .collect();
            let Some(ultima) = partes.iter().rposition(|(_, s)| s.is_some()) else {
                return quadro.to_vec();
            };
            // O AAD é o que fica em claro **das fatias**: o SPS e o PPS ficam
            // de fora, porque um empacotador pode reescrevê-los (o VUI).
            let em_claro: Vec<u8> = partes
                .iter()
                .filter(|(_, s)| s.is_some())
                .flat_map(|(c, _)| c.iter().copied())
                .collect();
            let segredo: Vec<u8> = partes
                .iter()
                .filter_map(|(_, s)| *s)
                .flatten()
                .copied()
                .collect();
            let selado = self.selar(&segredo, &em_claro);
            let mut resto = selado.as_slice();
            let mut saida = Vec::with_capacity(quadro.len() + 64);
            for (i, (c, s)) in partes.iter().enumerate() {
                saida.extend_from_slice(&[0, 0, 0, 1]);
                saida.extend_from_slice(c);
                if let Some(s) = s {
                    let tamanho = if i == ultima { resto.len() } else { s.len() };
                    let (este, depois) = resto.split_at(tamanho);
                    escapar(este, zeros_no_fim(c), &mut saida);
                    resto = depois;
                }
            }
            saida
        }
    }

    pub(crate) struct Decifrador {
        aead: Aes256Gcm,
    }

    impl Decifrador {
        pub(crate) fn novo(chave: [u8; 32]) -> Self {
            Self {
                aead: Aes256Gcm::new(&chave.into()),
            }
        }

        fn abrir(&self, remetente: u32, selado: &[u8], extra: &[u8]) -> Result<Vec<u8>, Erro> {
            if selado.len() < ETIQUETA + CABECALHO {
                return Err(Erro::Curto);
            }
            let (cifra, cabecalho) = selado.split_at(selado.len() - CABECALHO);
            let contador = u64::from_be_bytes(cabecalho[1..].try_into().unwrap());
            let mut aad = cabecalho.to_vec();
            aad.extend_from_slice(extra);
            self.aead
                .decrypt(
                    &nonce(remetente, contador).into(),
                    Payload {
                        msg: cifra,
                        aad: &aad,
                    },
                )
                .map_err(|_| Erro::Autenticacao)
        }

        pub(crate) fn decifrar_tudo(&self, remetente: u32, quadro: &[u8]) -> Result<Vec<u8>, Erro> {
            self.abrir(remetente, quadro, &[])
        }

        pub(crate) fn decifrar_video(
            &self,
            forma: Forma,
            remetente: u32,
            quadro: &[u8],
        ) -> Result<Vec<u8>, Erro> {
            let claro = match forma {
                Forma::Claro => return Ok(quadro.to_vec()),
                Forma::Inteiro => return self.decifrar_tudo(remetente, quadro),
                Forma::Nal { claro } => claro,
                Forma::DaN3 => unreachable!("a forma da N3 decifra pelo seele_proto"),
            };
            let unidades = nals(quadro);
            let mut em_claro = Vec::new();
            let mut selado = Vec::new();
            // (o que ficou em claro, quanto do segredo é desta NAL).
            let mut partes: Vec<(&[u8], Option<usize>)> = Vec::new();
            for nal in &unidades {
                if e_fatia(nal) && nal.len() > claro {
                    let (c, s) = nal.split_at(claro);
                    let s = desescapar(s, zeros_no_fim(c)).ok_or(Erro::Autenticacao)?;
                    em_claro.extend_from_slice(c);
                    partes.push((c, Some(s.len())));
                    selado.extend_from_slice(&s);
                } else {
                    partes.push((nal, None));
                }
            }
            if partes.iter().all(|(_, s)| s.is_none()) {
                return Err(Erro::SemFatia);
            }
            let aberto = self.abrir(remetente, &selado, &em_claro)?;
            let ultima = partes.iter().rposition(|(_, s)| s.is_some()).unwrap();
            let mut resto = aberto.as_slice();
            let mut saida = Vec::with_capacity(aberto.len() + em_claro.len() + 32);
            for (i, (c, s)) in partes.iter().enumerate() {
                saida.extend_from_slice(&[0, 0, 0, 1]);
                saida.extend_from_slice(c);
                if let Some(s) = s {
                    let tamanho = if i == ultima { resto.len() } else { *s };
                    let (este, depois) = resto.split_at(tamanho.min(resto.len()));
                    saida.extend_from_slice(este);
                    resto = depois;
                }
            }
            Ok(saida)
        }
    }

    /// As NALs de um quadro Annex-B, sem os começos (`00 00 01` ou
    /// `00 00 00 01`) e sem os zeros que sobram no fim de cada uma.
    pub(crate) fn nals(quadro: &[u8]) -> Vec<&[u8]> {
        let mut comecos = Vec::new();
        let mut i = 0;
        while i + 2 < quadro.len() {
            if quadro[i] == 0 && quadro[i + 1] == 0 && quadro[i + 2] == 1 {
                comecos.push((i, i + 3));
                i += 3;
            } else {
                i += 1;
            }
        }
        comecos
            .iter()
            .enumerate()
            .map(|(k, &(_, inicio))| {
                let fim = comecos.get(k + 1).map_or(quadro.len(), |&(p, _)| p);
                let mut nal = &quadro[inicio..fim];
                while let Some((&0, antes)) = nal.split_last() {
                    nal = antes;
                }
                nal
            })
            .filter(|nal| !nal.is_empty())
            .collect()
    }

    #[cfg(test)]
    mod testes {
        use super::*;

        const CHAVE: [u8; 32] = [7; 32];

        fn quadro_de_teste() -> Vec<u8> {
            let mut q = vec![
                0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80,
            ];
            q.extend_from_slice(&[0, 0, 0, 1, 0x65]);
            q.extend((0..5000_u32).map(|i| (i * 31 % 251) as u8));
            q.extend_from_slice(&[0, 0, 1, 0x65]);
            q.extend((0..300_u32).map(|i| (i * 17 % 253) as u8));
            q
        }

        #[test]
        fn a_voz_vai_e_volta_e_leva_o_cabecalho_no_fim() {
            let mut c = Cifrador::novo(CHAVE, 3, 42);
            let voz = [0xF8_u8; 120];
            let cifrada = c.cifrar_tudo(&voz);
            assert_eq!(cifrada.len(), 120 + ETIQUETA + CABECALHO);
            assert_eq!(cifrada[cifrada.len() - CABECALHO], 3, "a época");
            assert_eq!(&cifrada[cifrada.len() - 8..], &0_u64.to_be_bytes());
            assert_ne!(&cifrada[..120], &voz[..]);
            let d = Decifrador::novo(CHAVE);
            assert_eq!(d.decifrar_tudo(42, &cifrada).unwrap(), voz);
            // O contador anda.
            let segunda = c.cifrar_tudo(&voz);
            assert_eq!(&segunda[segunda.len() - 8..], &1_u64.to_be_bytes());
        }

        #[test]
        fn um_byte_mudado_ou_outro_remetente_e_recusado() {
            let mut c = Cifrador::novo(CHAVE, 0, 1);
            let mut cifrada = c.cifrar_tudo(b"ola");
            let d = Decifrador::novo(CHAVE);
            assert_eq!(d.decifrar_tudo(2, &cifrada), Err(Erro::Autenticacao));
            cifrada[0] ^= 1;
            assert_eq!(d.decifrar_tudo(1, &cifrada), Err(Erro::Autenticacao));
            assert_eq!(d.decifrar_tudo(1, &[1, 2, 3]), Err(Erro::Curto));
        }

        #[test]
        fn as_nals_saem_sem_os_comecos() {
            let q = quadro_de_teste();
            let n = nals(&q);
            assert_eq!(n.len(), 4);
            assert_eq!(n[0], &[0x67, 0x42, 0xC0, 0x1F]);
            assert_eq!(n[1], &[0x68, 0xCE, 0x3C, 0x80]);
            assert_eq!(n[2].len(), 5001);
            assert_eq!(n[3].len(), 301);
        }

        #[test]
        fn na_forma_nal_os_cabecalhos_e_os_parametros_ficam_em_claro() {
            let q = quadro_de_teste();
            let mut c = Cifrador::novo(CHAVE, 1, 9);
            let forma = Forma::Nal { claro: 3 };
            let cifrado = c.cifrar_video(forma, &q);
            let antes = nals(&q);
            let depois = nals(&cifrado);
            assert_eq!(depois.len(), antes.len(), "nenhuma NAL nova nem perdida");
            assert_eq!(depois[0], antes[0], "SPS em claro");
            assert_eq!(depois[1], antes[1], "PPS em claro");
            assert_eq!(&depois[2][..3], &antes[2][..3], "os 3 primeiros da fatia");
            assert_eq!(&depois[3][..3], &antes[3][..3]);
            assert_ne!(&depois[2][3..40], &antes[2][3..40], "o resto, cifrado");
            let d = Decifrador::novo(CHAVE);
            let decifrado = d.decifrar_video(forma, 9, &cifrado).unwrap();
            assert_eq!(nals(&decifrado), antes);
        }

        #[test]
        fn o_que_foi_cifrado_nunca_forma_um_comeco_de_nal() {
            // Muitos quadros: o contador passa por 1 (`… 00 00 01` no
            // cabeçalho) e por 256, e a cifra sorteia zeros à vontade.
            let mut c = Cifrador::novo(CHAVE, 0, 0);
            let d = Decifrador::novo(CHAVE);
            let forma = Forma::Nal { claro: 1 };
            let mut fatia = vec![0, 0, 0, 1, 0x41];
            fatia.extend(std::iter::repeat_n(0_u8, 2000));
            // Uma NAL de verdade nunca termina em zero (o `rbsp_stop_one_bit`).
            fatia.push(0x80);
            for _ in 0..600 {
                let cifrado = c.cifrar_video(forma, &fatia);
                assert_eq!(nals(&cifrado).len(), 1, "a fatia continua uma só");
                assert_ne!(cifrado.last(), Some(&0), "nunca termina em zero");
                assert_eq!(d.decifrar_video(forma, 0, &cifrado).unwrap(), fatia);
            }
        }

        #[test]
        fn a_forma_inteira_e_a_clara_vao_e_voltam() {
            let q = quadro_de_teste();
            let d = Decifrador::novo(CHAVE);
            let mut c = Cifrador::novo(CHAVE, 0, 5);
            let inteiro = c.cifrar_video(Forma::Inteiro, &q);
            assert_ne!(&inteiro[..4], &[0, 0, 0, 1]);
            assert_eq!(d.decifrar_video(Forma::Inteiro, 5, &inteiro).unwrap(), q);
            // O começo de 3 bytes do quadro de teste volta como era: a forma
            // inteira não olha dentro do quadro.
            assert_eq!(c.cifrar_video(Forma::Claro, &q), q);
            assert_eq!(d.decifrar_video(Forma::Claro, 5, &q).unwrap(), q);
        }

        #[test]
        fn o_sps_e_o_pps_podem_mudar_no_caminho_e_a_fatia_nao() {
            // Um empacotador que reescreva o SPS (o VUI) não derruba o quadro:
            // o SPS e o PPS ficam fora da autenticação. A fatia, não.
            let q = quadro_de_teste();
            let mut c = Cifrador::novo(CHAVE, 1, 9);
            let forma = Forma::Nal { claro: 2 };
            let cifrado = c.cifrar_video(forma, &q);
            let d = Decifrador::novo(CHAVE);
            let mut sps_mudado = cifrado.clone();
            sps_mudado[6] ^= 0x10;
            assert!(d.decifrar_video(forma, 9, &sps_mudado).is_ok());
            let mut fatia_mudada = cifrado.clone();
            let onde = 4 + 4 + 4 + 4 + 4 + 1; // o 2º byte da fatia, em claro
            assert_eq!(fatia_mudada[onde], q[onde]);
            fatia_mudada[onde] ^= 0x10;
            assert_eq!(
                d.decifrar_video(forma, 9, &fatia_mudada),
                Err(Erro::Autenticacao)
            );
        }

        #[test]
        fn sem_fatia_a_forma_nal_recusa() {
            let so_parametros = [0, 0, 0, 1, 0x67, 1, 2, 3];
            let mut c = Cifrador::novo(CHAVE, 0, 0);
            let cifrado = c.cifrar_video(Forma::Nal { claro: 1 }, &so_parametros);
            let d = Decifrador::novo(CHAVE);
            assert_eq!(
                d.decifrar_video(Forma::Nal { claro: 1 }, 0, &cifrado),
                Err(Erro::SemFatia)
            );
        }
    }
}

// ---- o quadro e a voz de mentira ------------------------------------------------

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cifra::{Cifrador, Decifrador, Forma};
use rand::{RngExt, SeedableRng};
use seele_enlace::teste::config_de_rtc_cru;
use str0m::format::Codec;
use str0m::media::{Direction, KeyframeRequestKind, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcConfig};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

const QUADROS_POR_SEGUNDO: u32 = 30;
const VOZ: usize = 120;
const VOZ_A_CADA: Duration = Duration::from_millis(20);
const CONGELADO: Duration = Duration::from_millis(200);
const REPETIR_O_PEDIDO: Duration = Duration::from_millis(300);
const ENTRE_CHAVES: Duration = Duration::from_millis(300);
/// O que o produto espera por uma retransmissão (`midia::ESPERA_PELA_RETRANSMISSAO`).
const ESPERA_PELA_RETRANSMISSAO: Duration = Duration::from_millis(500);
/// Quem transmite cifra voz e vídeo com **um** contador: o nonce é remetente ‖
/// contador, e dois contadores com o mesmo remetente repetiriam nonces.
const REMETENTE: u32 = 0x5EE1_0001;
const CHAVE_DO_GRUPO: [u8; 32] = [0x42; 32];

const SPS: [u8; 8] = [0x67, 0x42, 0xC0, 0x1F, 0x8C, 0x8D, 0x40, 0x50];
const PPS: [u8; 4] = [0x68, 0xCE, 0x3C, 0x80];
const INICIO_DE_NAL: [u8; 4] = [0, 0, 0, 1];
const MARCA: &[u8; 4] = b"SEEL";
/// A marca e três campos em hexadecimal: id (8), instante (16), tamanho (8).
/// Em texto para não haver `00 00 01` dentro do NAL.
const CAMPOS: usize = 4 + 8 + 16 + 8;

// ---- as correções da rodada 2 ----------------------------------------------------

/// O que a rodada 2 liga em cima do caminho de hoje e da nuvem, para medir as
/// travadas sob perda (parte N1b do plano).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Correcoes {
    /// 1. O pedido de chave **por fora do RTP**, como o produto já faz (ADR
    ///    0067 §4): quem assiste avisa quem hospeda pelo canal de controle, e
    ///    quem hospeda avisa quem transmite (`KeyFrameRequested`). Aqui, um
    ///    fluxo confiável de dois saltos com atraso e retransmissão
    ///    ([`Controle`]), no lugar do PLI.
    controle: bool,
    /// 2. O teto de retransmissão do `str0m` para o vídeo (o
    ///    `DEFAULT_RTX_RATIO_CAP`, 15% dos bytes do último segundo), trocado
    ///    pelo valor daqui em quem manda vídeo: quem transmite e, no caminho de
    ///    hoje, quem hospeda. `None` aqui é «como está».
    rtx: Option<TetoDeRtx>,
    /// 3. Uma chave a cada tanto, sem esperar pedido.
    chave_a_cada: Option<Duration>,
    /// Fora do plano: um ritmo de saída, em kbit/s, em quem manda vídeo. Sem
    /// a estimativa de banda o `str0m` não tem ritmo, e a chave sai numa
    /// rajada maior que a janela de NACK de quem recebe (os 100 números de
    /// sequência do `MAX_MISORDER`): o que se perde no começo dela sai da
    /// janela antes do primeiro NACK. O produto tem ritmo (`midia::configurar`
    /// liga a estimativa, e o ritmo é a estimativa × 1,1).
    ritmo_kbps: Option<u64>,
}

/// O teto novo de retransmissão: uma razão, ou nenhum.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TetoDeRtx {
    Razao(f32),
    Nenhum,
}

impl TetoDeRtx {
    const fn do_str0m(self) -> Option<f32> {
        match self {
            Self::Razao(r) => Some(r),
            Self::Nenhum => None,
        }
    }
}

impl Correcoes {
    /// Lê `nada`, ou `controle`, `rtx`, `periodica` juntos por `+`.
    fn ler(texto: &str, op: &Opcoes) -> Self {
        let mut c = Self::default();
        for parte in texto.split('+') {
            match parte {
                "nada" => {}
                "controle" => c.controle = true,
                "rtx" => c.rtx = Some(op.teto_rtx),
                "periodica" => c.chave_a_cada = Some(op.chave_a_cada),
                "ritmo" => c.ritmo_kbps = Some(op.ritmo_kbps),
                outra => panic!("correção desconhecida: {outra}"),
            }
        }
        c
    }

    fn nome(&self) -> String {
        let mut partes = Vec::new();
        if self.controle {
            partes.push("controle".to_owned());
        }
        if let Some(teto) = self.rtx {
            partes.push(match teto {
                TetoDeRtx::Razao(r) => format!("RTX {}%", (r * 100.0).round()),
                TetoDeRtx::Nenhum => "RTX sem teto".to_owned(),
            });
        }
        if let Some(a_cada) = self.chave_a_cada {
            partes.push(format!("chave a cada {} s", uma_casa(a_cada.as_secs_f64())));
        }
        if let Some(kbps) = self.ritmo_kbps {
            partes.push(format!("ritmo {} Mbit/s", uma_casa(kbps as f64 / 1000.0)));
        }
        if partes.is_empty() {
            "—".to_owned()
        } else {
            partes.join(" + ")
        }
    }
}

/// O canal de controle de mentira: dois saltos (quem assiste → quem hospeda →
/// quem transmite), cada um com o atraso de ida `ida` e um fluxo confiável por
/// baixo (o QUIC ou o TCP do controle). Um salto atravessa um enlace com
/// perda (o de quem assiste no primeiro, o de quem transmite no segundo):
/// cada tentativa some com a perda da medida, e a seguinte sai depois de
/// `rto`.
#[derive(Debug)]
struct Controle {
    ida: Duration,
    rto: Duration,
    perda: f64,
    sorte: Mutex<rand::rngs::StdRng>,
}

impl Controle {
    fn novo(ida: Duration, perda: f64, semente: u64) -> Self {
        Self {
            ida,
            // A primeira retransmissão de um fluxo confiável sai depois de umas
            // duas idas e voltas (o PTO do QUIC: RTT + 4·variação + espera do
            // ACK), e nunca antes de 100 ms.
            rto: (ida * 4).max(Duration::from_millis(100)),
            perda,
            sorte: Mutex::new(rand::rngs::StdRng::seed_from_u64(semente)),
        }
    }

    /// Quanto um pedido leva de quem assiste a quem transmite.
    fn atraso(&self) -> Duration {
        let mut sorte = self.sorte.lock().unwrap();
        let mut total = Duration::ZERO;
        for _salto in 0..2 {
            total += self.ida;
            while self.perda > 0.0 && sorte.random_bool(self.perda) {
                total += self.rto;
            }
        }
        total
    }
}

/// Quantos bytes uma ponta pôs na rede e quantos tirou dela.
#[derive(Debug, Default)]
struct Contagem {
    /// Tudo o que saiu, antes da perda: é o que o enlace de quem manda gasta.
    saiu: AtomicU64,
    /// Tudo o que entrou, depois da perda.
    chegou: AtomicU64,
}

/// O relógio da medida: um só no processo, lido pelos dois lados.
fn agora_us() -> u64 {
    static ZERO: OnceLock<Instant> = OnceLock::new();
    ZERO.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// Um quadro com forma de H.264 Annex-B, com `tamanho` bytes ao todo: a chave
/// é SPS + PPS + NAL 5, o delta um NAL 1, e o fim do NAL é `0x80`, como o
/// `rbsp_stop_one_bit` de um quadro de verdade.
fn quadro_h264(chave: bool, id: u32, instante_us: u64, tamanho: usize) -> Vec<u8> {
    let minimo = INICIO_DE_NAL.len() * 3 + SPS.len() + PPS.len() + 2 + CAMPOS;
    let tamanho = tamanho.max(minimo);
    let mut q = Vec::with_capacity(tamanho);
    if chave {
        q.extend_from_slice(&INICIO_DE_NAL);
        q.extend_from_slice(&SPS);
        q.extend_from_slice(&INICIO_DE_NAL);
        q.extend_from_slice(&PPS);
    }
    q.extend_from_slice(&INICIO_DE_NAL);
    q.push(if chave { 0x65 } else { 0x41 });
    q.extend_from_slice(MARCA);
    q.extend_from_slice(format!("{id:08x}{instante_us:016x}{tamanho:08x}").as_bytes());
    q.resize(tamanho - 1, 0xA5);
    q.push(0x80);
    q
}

/// O que o receptor lê de volta: (é chave, id, instante, tamanho declarado).
fn ler_quadro_h264(dados: &[u8]) -> Option<(bool, u32, u64, usize)> {
    let onde = dados
        .get(..96.min(dados.len()))?
        .windows(MARCA.len())
        .position(|j| j == MARCA)?;
    let nal = *dados.get(onde.checked_sub(1)?)?;
    let campos = std::str::from_utf8(dados.get(onde + 4..onde + CAMPOS)?).ok()?;
    let id = u32::from_str_radix(campos.get(0..8)?, 16).ok()?;
    let instante = u64::from_str_radix(campos.get(8..24)?, 16).ok()?;
    let tamanho = usize::from_str_radix(campos.get(24..32)?, 16).ok()?;
    Some((nal & 0x1F == 5, id, instante, tamanho))
}

fn voz(numero: u32, instante_us: u64) -> Vec<u8> {
    let mut pacote = Vec::with_capacity(VOZ);
    pacote.push(0xF8);
    pacote.extend_from_slice(&numero.to_be_bytes());
    pacote.extend_from_slice(&instante_us.to_be_bytes());
    pacote.resize(VOZ, 0x5A);
    pacote
}

fn ler_voz(dados: &[u8]) -> Option<(u32, u64)> {
    if dados.len() != VOZ {
        return None;
    }
    Some((
        u32::from_be_bytes(dados.get(1..5)?.try_into().ok()?),
        u64::from_be_bytes(dados.get(5..13)?.try_into().ok()?),
    ))
}

// ---- a cifra de quem transmite e de quem assiste ------------------------------------

use seele_proto::cifra_de_midia as n3;

/// Os remetentes da forma da N3: **um por faixa** (o contrato do
/// `cifra_de_midia`: um remetente nunca se repete sob a mesma chave).
const REMETENTE_DO_VIDEO: u32 = 1;
const REMETENTE_DA_VOZ: u32 = 2;

fn chave_da_n3() -> n3::ChaveDaEpoca {
    n3::ChaveDaEpoca::de_bytes(0, CHAVE_DO_GRUPO)
}

/// Quem transmite cifra pela forma da prova ou pela da N3.
enum Saida {
    Prova(Cifrador),
    DaN3 {
        video: n3::Cifrador,
        voz: n3::Cifrador,
    },
}

impl Saida {
    fn nova(forma: Forma) -> Self {
        if forma == Forma::DaN3 {
            Self::DaN3 {
                video: n3::Cifrador::novo(&chave_da_n3(), REMETENTE_DO_VIDEO),
                voz: n3::Cifrador::novo(&chave_da_n3(), REMETENTE_DA_VOZ),
            }
        } else {
            Self::Prova(Cifrador::novo(CHAVE_DO_GRUPO, 0, REMETENTE))
        }
    }

    fn video(&mut self, forma: Forma, quadro: &[u8]) -> Vec<u8> {
        match self {
            Self::Prova(c) => c.cifrar_video(forma, quadro),
            Self::DaN3 { video, .. } => video.cifrar(n3::Carga::Video, quadro).unwrap(),
        }
    }

    fn voz(&mut self, forma: Forma, pacote: Vec<u8>) -> Vec<u8> {
        match self {
            Self::Prova(_) if forma == Forma::Claro => pacote,
            Self::Prova(c) => c.cifrar_tudo(&pacote),
            Self::DaN3 { voz, .. } => voz.cifrar(n3::Carga::Voz, &pacote).unwrap(),
        }
    }
}

/// Quem assiste decifra pela forma da prova ou pela da N3.
enum Entrada {
    Prova(Decifrador),
    DaN3(n3::Decifrador),
}

impl Entrada {
    fn nova(forma: Forma) -> Self {
        if forma == Forma::DaN3 {
            Self::DaN3(n3::Decifrador::com_chaves(&[chave_da_n3()]))
        } else {
            Self::Prova(Decifrador::novo(CHAVE_DO_GRUPO))
        }
    }

    fn video(&mut self, forma: Forma, quadro: &[u8]) -> Result<Vec<u8>, ()> {
        match self {
            Self::Prova(d) => d.decifrar_video(forma, REMETENTE, quadro).map_err(drop),
            Self::DaN3(d) => d
                .decifrar(n3::Carga::Video, REMETENTE_DO_VIDEO, quadro)
                .map_err(drop),
        }
    }

    fn voz(&mut self, forma: Forma, pacote: Vec<u8>) -> Result<Vec<u8>, ()> {
        match self {
            Self::Prova(_) if forma == Forma::Claro => Ok(pacote),
            Self::Prova(d) => d.decifrar_tudo(REMETENTE, &pacote).map_err(drop),
            Self::DaN3(d) => d
                .decifrar(n3::Carga::Voz, REMETENTE_DA_VOZ, &pacote)
                .map_err(drop),
        }
    }
}

// ---- uma ponta: um `Rtc`, um socket e a perda ------------------------------------

/// O que a lógica de cima pede a uma ponta.
enum Pedido {
    Escrever {
        tipo: MediaKind,
        tempo: MediaTime,
        dados: Vec<u8>,
    },
    PedirChave,
    /// Aceita uma oferta nova (renegociação) e devolve a resposta.
    AceitarOferta {
        oferta: String,
        resposta: tokio::sync::oneshot::Sender<Result<String, String>>,
    },
}

/// O que a ponta conta para cima.
enum Aviso {
    Ligou,
    Midia {
        tipo: MediaKind,
        dados: Vec<u8>,
        tempo: MediaTime,
        contiguo: bool,
    },
    PedidoDeChave,
    /// Um pedido de chave que chegou pelo canal de controle (correção 1).
    PedidoPeloControle,
}

/// A perda de um enlace: cada datagrama RTP ou RTCP (o primeiro byte entre
/// 128 e 191, RFC 7983) que entra ou sai some com a probabilidade `p`. ICE e
/// DTLS passam sempre, para a medida não depender da sorte da ligação.
struct Perda {
    p: f64,
    sorte: rand::rngs::StdRng,
}

impl Perda {
    fn nova(p: f64, semente: u64) -> Self {
        Self {
            p,
            sorte: rand::rngs::StdRng::seed_from_u64(semente),
        }
    }

    fn some(&mut self, datagrama: &[u8]) -> bool {
        self.p > 0.0
            && datagrama.first().is_some_and(|b| (128..=191).contains(b))
            && self.sorte.random_bool(self.p)
    }
}

struct Ponta {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    perda: Perda,
    tipos: HashMap<Mid, MediaKind>,
    contagem: Arc<Contagem>,
    /// O teto de retransmissão do vídeo que esta ponta manda, se muda.
    teto_rtx: Option<TetoDeRtx>,
    /// O ritmo de saída desta ponta, se tem.
    ritmo: Option<Ritmo>,
}

/// Um balde de fichas na saída do socket: o que o `str0m` manda espera a vez
/// para sair a `bps`, com uma folga de 5 ms de rajada. É o papel do ritmo do
/// `str0m` com a estimativa ligada, sem a estimativa. Como no dele, a voz
/// passa na frente do vídeo: aqui, todo datagrama pequeno (a voz, o RTCP, o
/// ICE) fura a fila, e só o vídeo espera.
struct Ritmo {
    bps: f64,
    fichas: f64,
    quando: Instant,
    fila: std::collections::VecDeque<(SocketAddr, Vec<u8>)>,
}

/// Até este tamanho, um datagrama não espera o ritmo (a voz tem 120 bytes de
/// carga, e o menor pacote de vídeo da carga, mais de 1000).
const PEQUENO: usize = 400;

impl Ritmo {
    fn novo(kbps: u64) -> Self {
        Self {
            bps: kbps as f64 * 1000.0,
            fichas: 0.0,
            quando: Instant::now(),
            fila: std::collections::VecDeque::new(),
        }
    }

    fn folga(&self) -> f64 {
        self.bps / 8.0 * 0.005
    }

    /// Tira da fila o que já pode sair agora.
    fn liberar(&mut self, agora: Instant) -> Vec<(SocketAddr, Vec<u8>)> {
        let passou = agora.saturating_duration_since(self.quando).as_secs_f64();
        self.quando = agora;
        self.fichas = (self.fichas + passou * self.bps / 8.0).min(self.folga());
        let mut saem = Vec::new();
        while let Some((_, dados)) = self.fila.front() {
            let custo = dados.len() as f64;
            if self.fichas < custo && self.fichas < self.folga() {
                break;
            }
            self.fichas -= custo;
            saem.extend(self.fila.pop_front());
        }
        saem
    }

    /// Quando o primeiro da fila pode sair.
    fn proximo(&self, agora: Instant) -> Option<Instant> {
        let (_, dados) = self.fila.front()?;
        let falta = (dados.len() as f64 - self.fichas).max(0.0);
        Some(agora + Duration::from_secs_f64(falta * 8.0 / self.bps))
    }
}

fn pt_de(rtc: &mut Rtc, mid: Mid, tipo: MediaKind) -> Option<str0m::format::PayloadParams> {
    let codec = if tipo == MediaKind::Video {
        Codec::H264
    } else {
        Codec::Opus
    };
    let escritor = rtc.writer(mid)?;
    let pt = escritor
        .payload_params()
        .find(|p| p.spec().codec == codec)
        .copied();
    pt
}

impl Ponta {
    /// A correção 2: o mesmo cache de retransmissão do `str0m` (o
    /// `send_buffer_video` de pacotes, os 3 s do `DEFAULT_RTX_CACHE_DURATION`),
    /// com outro teto. Só nas faixas de vídeo que esta ponta manda.
    fn trocar_o_teto_de_rtx(&mut self, teto: TetoDeRtx) {
        let pacotes = configuracao().send_buffer_video();
        let videos: Vec<Mid> = self
            .tipos
            .iter()
            .filter(|(_, t)| **t == MediaKind::Video)
            .map(|(m, _)| *m)
            .collect();
        for mid in videos {
            let achou = self
                .rtc
                .direct_api()
                .stream_tx_by_mid(mid, None)
                .map(|faixa| {
                    faixa.set_rtx_cache(pacotes, Duration::from_secs(3), teto.do_str0m());
                });
            if std::env::var_os("PROVA_DETALHE").is_some() {
                eprintln!(
                    "      {}: teto de RTX {teto:?} no vídeo {mid}: {}",
                    self.local.port(),
                    if achou.is_some() {
                        "posto"
                    } else {
                        "sem faixa de envio"
                    }
                );
            }
        }
    }

    fn mid_de(&self, tipo: MediaKind) -> Option<Mid> {
        self.tipos
            .iter()
            .find(|(_, t)| **t == tipo)
            .map(|(m, _)| *m)
    }

    async fn rodar(
        mut self,
        mut pedidos: mpsc::UnboundedReceiver<Pedido>,
        avisos: mpsc::UnboundedSender<Aviso>,
    ) {
        let mut buffer = vec![0_u8; 2000];
        if let Some(teto) = self.teto_rtx {
            self.trocar_o_teto_de_rtx(teto);
        }
        loop {
            let agora = Instant::now();
            let _ = self.rtc.handle_input(Input::Timeout(agora));
            let prazo = loop {
                match self.rtc.poll_output() {
                    Ok(Output::Timeout(quando)) => break quando,
                    Ok(Output::Transmit(t)) => {
                        if let Some(ritmo) =
                            self.ritmo.as_mut().filter(|_| t.contents.len() > PEQUENO)
                        {
                            ritmo.fila.push_back((t.destination, t.contents.to_vec()));
                        } else {
                            self.contagem
                                .saiu
                                .fetch_add(t.contents.len() as u64, Ordering::Relaxed);
                            if !self.perda.some(&t.contents) {
                                let _ = self.socket.send_to(&t.contents, t.destination).await;
                            }
                        }
                    }
                    Ok(Output::Event(evento)) => {
                        let aviso = match evento {
                            Event::Connected => Some(Aviso::Ligou),
                            Event::MediaAdded(m) => {
                                self.tipos.insert(m.mid, m.kind);
                                None
                            }
                            Event::MediaData(d) => {
                                self.tipos.get(&d.mid).map(|tipo| Aviso::Midia {
                                    tipo: *tipo,
                                    tempo: d.time,
                                    contiguo: d.contiguous,
                                    dados: d.data.to_vec(),
                                })
                            }
                            Event::KeyframeRequest(_) => Some(Aviso::PedidoDeChave),
                            Event::IceConnectionStateChange(estado) => {
                                if std::env::var_os("PROVA_DETALHE").is_some() {
                                    eprintln!("      {}: ICE {estado:?}", self.local.port());
                                }
                                None
                            }
                            _ => None,
                        };
                        if let Some(aviso) = aviso {
                            if avisos.send(aviso).is_err() {
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("      {}: o str0m parou: {e}", self.local.port());
                        return;
                    }
                }
            };
            let mut acordar = prazo.min(agora + Duration::from_millis(20));
            if let Some(ritmo) = self.ritmo.as_mut() {
                let agora = Instant::now();
                for (destino, dados) in ritmo.liberar(agora) {
                    self.contagem
                        .saiu
                        .fetch_add(dados.len() as u64, Ordering::Relaxed);
                    if !self.perda.some(&dados) {
                        let _ = self.socket.send_to(&dados, destino).await;
                    }
                }
                if let Some(proximo) = ritmo.proximo(agora) {
                    acordar = acordar.min(proximo);
                }
            }
            tokio::select! {
                pronto = self.socket.readable() => {
                    if pronto.is_err() {
                        return;
                    }
                    for _ in 0..64 {
                        let Ok((tamanho, de)) = self.socket.try_recv_from(&mut buffer) else {
                            break;
                        };
                        let dados = &buffer[..tamanho];
                        if self.perda.some(dados) {
                            continue;
                        }
                        self.contagem.chegou.fetch_add(tamanho as u64, Ordering::Relaxed);
                        if let Ok(recebido) = Receive::new(Protocol::Udp, de, self.local, dados) {
                            let _ = self.rtc.handle_input(Input::Receive(Instant::now(), recebido));
                        }
                    }
                }
                pedido = pedidos.recv() => {
                    let Some(pedido) = pedido else { return };
                    let agora = Instant::now();
                    match pedido {
                        Pedido::Escrever { tipo, tempo, dados } => {
                            if let Some(mid) = self.mid_de(tipo) {
                                if let Some(pt) = pt_de(&mut self.rtc, mid, tipo) {
                                    if let Some(w) = self.rtc.writer(mid) {
                                        let _ = w.write(pt.pt(), agora, tempo, dados);
                                    }
                                }
                            }
                        }
                        Pedido::AceitarOferta { oferta, resposta } => {
                            let r = str0m::change::SdpOffer::from_sdp_string(&oferta)
                                .map_err(|e| e.to_string())
                                .and_then(|o| {
                                    self.rtc.sdp_api().accept_offer(o).map_err(|e| e.to_string())
                                })
                                .map(|r| r.to_sdp_string());
                            let _ = resposta.send(r);
                        }
                        Pedido::PedirChave => {
                            if let Some(mid) = self.mid_de(MediaKind::Video) {
                                if let Some(mut w) = self.rtc.writer(mid) {
                                    let _ = w.request_keyframe(None, KeyframeRequestKind::Pli);
                                }
                            }
                        }
                    }
                }
                () = tokio::time::sleep_until(tokio::time::Instant::from_std(acordar)) => {}
            }
        }
    }
}

/// Liga uma ponta numa tarefa e devolve os dois lados dela.
fn ligar(
    ponta: Ponta,
) -> (
    mpsc::UnboundedSender<Pedido>,
    mpsc::UnboundedReceiver<Aviso>,
) {
    let (pedidos, pedidos_rx) = mpsc::unbounded_channel();
    let (avisos_tx, avisos) = mpsc::unbounded_channel();
    tokio::spawn(ponta.rodar(pedidos_rx, avisos_tx));
    (pedidos, avisos)
}

fn configuracao() -> RtcConfig {
    // A do produto (`midia::configurar`), sem a estimativa de banda: a carga
    // daqui é de taxa fixa, igual nos dois caminhos.
    config_de_rtc_cru()
        .clear_codecs()
        .enable_h264(true)
        .enable_opus(true, false)
        .set_reordering_timeout_video(Some(ESPERA_PELA_RETRANSMISSAO))
        .set_reordering_size_audio(0)
}

/// O endereço desta máquina no caminho até `destino` (o truque do `connect`
/// num socket UDP: nada sai, e o sistema escolhe a interface).
fn ip_ate(destino: SocketAddr) -> IpAddr {
    let s = std::net::UdpSocket::bind(SocketAddr::new(
        if destino.is_ipv4() {
            IpAddr::from([0, 0, 0, 0])
        } else {
            IpAddr::from([0_u16; 8])
        },
        0,
    ))
    .unwrap();
    s.connect(destino).unwrap();
    s.local_addr().unwrap().ip()
}

async fn socket_em(ip: IpAddr) -> (UdpSocket, SocketAddr) {
    let socket = UdpSocket::bind(SocketAddr::new(ip, 0)).await.unwrap();
    let _ = socket2::SockRef::from(&socket).set_recv_buffer_size(4 * 1024 * 1024);
    let _ = socket2::SockRef::from(&socket).set_send_buffer_size(1024 * 1024);
    let local = socket.local_addr().unwrap();
    (socket, local)
}

// ---- o que se mede ----------------------------------------------------------------

#[derive(Default)]
struct Painel {
    /// Quem transmite gera só depois que as duas pontas estão ligadas.
    transmitir: AtomicBool,
    gerados: AtomicU64,
    chaves: AtomicU64,
    pedidos_recebidos: AtomicU64,
    voz_enviada: Mutex<Vec<u64>>,
    /// (quando ficou exibível, latência), em µs.
    exibidos: Mutex<Vec<(u64, u64)>>,
    /// (quando saiu, latência), em µs.
    voz_chegou: Mutex<Vec<(u64, u64)>>,
    quadros_entregues: AtomicU64,
    indecifraveis: AtomicU64,
    voz_indecifravel: AtomicU64,
    quebras: AtomicU64,
    pedidos: AtomicU64,
    pedidos_pelo_controle: AtomicU64,
}

/// O resultado de uma rodada, já recortado na janela.
#[derive(Debug, Clone)]
struct Medida {
    gerados: u64,
    entregues: u64,
    exibidos: u64,
    indecifraveis: u64,
    quebras: u64,
    pedidos: u64,
    latencias_ms: Vec<f64>,
    congelado_ms: f64,
    travadas: u64,
    voz_enviada: u64,
    voz_latencias_ms: Vec<f64>,
    voz_indecifravel: u64,
    chaves: u64,
    pedidos_recebidos: u64,
    /// Dos que chegaram, quantos vieram pelo canal de controle.
    pedidos_pelo_controle: u64,
    /// O que saiu do enlace de quem transmite, em kbit/s, na janela.
    kbps_saida: f64,
    /// O que chegou pelo enlace de quem assiste, em kbit/s, na janela.
    kbps_chegada: f64,
}

impl Medida {
    fn mediana(v: &[f64]) -> f64 {
        percentil(v, 0.5)
    }

    fn voz_perdida(&self) -> f64 {
        if self.voz_enviada == 0 {
            return 0.0;
        }
        1.0 - self.voz_latencias_ms.len() as f64 / self.voz_enviada as f64
    }
}

fn percentil(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut o = v.to_vec();
    o.sort_by(f64::total_cmp);
    o[((o.len() - 1) as f64 * p).round() as usize]
}

/// Os bytes de quem transmite (saída) e de quem assiste (chegada) no começo
/// e no fim da janela.
#[derive(Debug, Clone, Copy, Default)]
struct Bytes {
    saida: (u64, u64),
    chegada: (u64, u64),
}

fn kbps(bytes: (u64, u64), inicio: u64, fim: u64) -> f64 {
    let segundos = fim.saturating_sub(inicio) as f64 / 1e6;
    if segundos <= 0.0 {
        return f64::NAN;
    }
    bytes.1.saturating_sub(bytes.0) as f64 * 8.0 / 1000.0 / segundos
}

/// Corta o painel na janela `[inicio, fim)` (µs do relógio da medida).
fn recortar(painel: &Painel, inicio: u64, fim: u64, gerados: (u64, u64), bytes: Bytes) -> Medida {
    let exibidos: Vec<(u64, u64)> = painel
        .exibidos
        .lock()
        .unwrap()
        .iter()
        .copied()
        .filter(|(t, _)| (inicio..fim).contains(t))
        .collect();
    let mut congelado = 0_u64;
    let mut travadas = 0_u64;
    let mut anterior = inicio;
    for t in exibidos.iter().map(|(t, _)| *t).chain([fim]) {
        let buraco = t.saturating_sub(anterior);
        if buraco > CONGELADO.as_micros() as u64 {
            congelado += buraco;
            travadas += 1;
        }
        anterior = t;
    }
    let enviadas: Vec<u64> = painel
        .voz_enviada
        .lock()
        .unwrap()
        .iter()
        .copied()
        .filter(|t| (inicio..fim).contains(t))
        .collect();
    let voz: Vec<f64> = painel
        .voz_chegou
        .lock()
        .unwrap()
        .iter()
        .filter(|(saiu, _)| (inicio..fim).contains(saiu))
        .map(|(_, l)| *l as f64 / 1000.0)
        .collect();
    Medida {
        gerados: gerados.1 - gerados.0,
        entregues: painel.quadros_entregues.load(Ordering::Relaxed),
        exibidos: exibidos.len() as u64,
        indecifraveis: painel.indecifraveis.load(Ordering::Relaxed),
        quebras: painel.quebras.load(Ordering::Relaxed),
        pedidos: painel.pedidos.load(Ordering::Relaxed),
        latencias_ms: exibidos.iter().map(|(_, l)| *l as f64 / 1000.0).collect(),
        congelado_ms: congelado as f64 / 1000.0,
        travadas,
        voz_enviada: enviadas.len() as u64,
        voz_latencias_ms: voz,
        voz_indecifravel: painel.voz_indecifravel.load(Ordering::Relaxed),
        chaves: painel.chaves.load(Ordering::Relaxed),
        pedidos_recebidos: painel.pedidos_recebidos.load(Ordering::Relaxed),
        pedidos_pelo_controle: painel.pedidos_pelo_controle.load(Ordering::Relaxed),
        kbps_saida: kbps(bytes.saida, inicio, fim),
        kbps_chegada: kbps(bytes.chegada, inicio, fim),
    }
}

// ---- quem transmite, quem assiste, e o anfitrião de hoje ----------------------------

#[derive(Debug, Clone, Copy)]
struct Carga {
    delta: usize,
    chave: usize,
}

async fn transmitir(
    pedidos: mpsc::UnboundedSender<Pedido>,
    mut avisos: mpsc::UnboundedReceiver<Aviso>,
    forma: Forma,
    carga: Carga,
    chave_a_cada: Option<Duration>,
    painel: Arc<Painel>,
) {
    let mut cifrador = Saida::nova(forma);
    let periodo = Duration::from_secs(1) / QUADROS_POR_SEGUNDO;
    let mut quadro = tokio::time::interval(periodo);
    quadro.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut fala = tokio::time::interval(VOZ_A_CADA);
    fala.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut id = 0_u32;
    let mut numero_da_voz = 0_u32;
    let mut quer_chave = true;
    let mut ultima_chave: Option<Instant> = None;
    let mut zero_us: Option<u64> = None;
    loop {
        tokio::select! {
            aviso = avisos.recv() => match aviso {
                None => return,
                Some(aviso @ (Aviso::PedidoDeChave | Aviso::PedidoPeloControle)) => {
                    painel.pedidos_recebidos.fetch_add(1, Ordering::Relaxed);
                    if matches!(aviso, Aviso::PedidoPeloControle) {
                        painel.pedidos_pelo_controle.fetch_add(1, Ordering::Relaxed);
                    }
                    if ultima_chave.is_none_or(|c| c.elapsed() >= ENTRE_CHAVES) {
                        quer_chave = true;
                    }
                }
                Some(_) => {}
            },
            _ = quadro.tick() => {
                if !painel.transmitir.load(Ordering::Acquire) {
                    continue;
                }
                // A correção 3: a chave periódica, contada da última chave
                // (pedida ou não), como o GOP de um codificador.
                if chave_a_cada.is_some_and(|a_cada| ultima_chave.is_some_and(|c| c.elapsed() >= a_cada)) {
                    quer_chave = true;
                }
                let instante = agora_us();
                let zero = *zero_us.get_or_insert(instante);
                let chave = quer_chave;
                let dados = quadro_h264(chave, id, instante, if chave { carga.chave } else { carga.delta });
                let dados = cifrador.video(forma, &dados);
                if chave && std::env::var_os("PROVA_DETALHE").is_some() {
                    eprintln!("      t={}ms chave {id} de {} bytes sai", agora_us() / 1000, dados.len());
                }
                let tempo = MediaTime::from_90khz((instante - zero) * 9 / 100);
                if pedidos.send(Pedido::Escrever { tipo: MediaKind::Video, tempo, dados }).is_err() {
                    return;
                }
                id += 1;
                painel.gerados.fetch_add(1, Ordering::Relaxed);
                if chave {
                    quer_chave = false;
                    ultima_chave = Some(Instant::now());
                    painel.chaves.fetch_add(1, Ordering::Relaxed);
                }
            }
            _ = fala.tick() => {
                if !painel.transmitir.load(Ordering::Acquire) {
                    continue;
                }
                let instante = agora_us();
                let dados = cifrador.voz(forma, voz(numero_da_voz, instante));
                let tempo = MediaTime::new(
                    u64::from(numero_da_voz) * 960,
                    str0m::media::Frequency::FORTY_EIGHT_KHZ,
                );
                numero_da_voz += 1;
                if pedidos.send(Pedido::Escrever { tipo: MediaKind::Audio, tempo, dados }).is_err() {
                    return;
                }
                painel.voz_enviada.lock().unwrap().push(instante);
            }
        }
    }
}

/// O decodificador de mentira de `rtp_sob_perda.rs`: um delta só é exibível se
/// a cadeia desde a última chave está inteira; quebrada, pede chave (PLI) e
/// repete o pedido a cada 300 ms.
///
/// Com `controle` (a correção 1), o pedido vai pelo canal de controle a quem
/// transmite, e não pelo RTP.
async fn assistir(
    pedidos: mpsc::UnboundedSender<Pedido>,
    mut avisos: mpsc::UnboundedReceiver<Aviso>,
    forma: Forma,
    controle: Option<(Arc<Controle>, mpsc::UnboundedSender<Aviso>)>,
    painel: Arc<Painel>,
) {
    let mut decifrador = Entrada::nova(forma);
    let mut ultimo: Option<u32> = None;
    let mut quebrada = false;
    let mut ultimo_pedido: Option<Instant> = None;
    let mut vozes: HashSet<u32> = HashSet::new();
    let mut relogio = tokio::time::interval(Duration::from_millis(50));
    loop {
        tokio::select! {
            aviso = avisos.recv() => match aviso {
                None => return,
                Some(Aviso::Midia { tipo: MediaKind::Video, dados, .. }) => {
                    painel.quadros_entregues.fetch_add(1, Ordering::Relaxed);
                    let aberto = decifrador.video(forma, &dados);
                    let lido = aberto.as_deref().ok().and_then(ler_quadro_h264);
                    if aberto.is_err() {
                        painel.indecifraveis.fetch_add(1, Ordering::Relaxed);
                    }
                    let exibivel = lido.filter(|(chave, id, _, tamanho)| {
                        let inteiro = aberto.as_ref().is_ok_and(|a| a.len() == *tamanho);
                        let segue = ultimo.is_some_and(|u| *id == u + 1);
                        inteiro && (*chave || (segue && !quebrada))
                    });
                    if std::env::var_os("PROVA_DETALHE").is_some() && (quebrada || exibivel.is_none()) {
                        eprintln!(
                            "      t={}ms quadro {:?} tamanho {} aberto {:?} último {:?} quebrada {quebrada}",
                            agora_us() / 1000,
                            lido.map(|(c, id, _, t)| (c, id, t)),
                            dados.len(),
                            aberto.as_ref().map(Vec::len),
                            ultimo,
                        );
                    }
                    match (lido, exibivel) {
                        (Some((_, id, _, _)), _) if ultimo.is_some_and(|u| id <= u) => {}
                        (_, Some((_, id, instante, _))) => {
                            let agora = agora_us();
                            painel.exibidos.lock().unwrap().push((agora, agora.saturating_sub(instante)));
                            ultimo = Some(id);
                            quebrada = false;
                        }
                        _ => {
                            if !quebrada {
                                quebrada = true;
                                ultimo_pedido = None;
                                painel.quebras.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                }
                Some(Aviso::Midia { tipo: MediaKind::Audio, dados, .. }) => {
                    let aberto = decifrador.voz(forma, dados);
                    match aberto.ok().as_deref().and_then(ler_voz) {
                        Some((n, saiu)) => {
                            if vozes.insert(n) {
                                painel.voz_chegou.lock().unwrap().push((saiu, agora_us().saturating_sub(saiu)));
                            }
                        }
                        None => {
                            painel.voz_indecifravel.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                Some(_) => {}
            },
            _ = relogio.tick() => {}
        }
        if quebrada && ultimo_pedido.is_none_or(|q| q.elapsed() >= REPETIR_O_PEDIDO) {
            ultimo_pedido = Some(Instant::now());
            painel.pedidos.fetch_add(1, Ordering::Relaxed);
            if let Some((canal, a_quem_transmite)) = &controle {
                let atraso = canal.atraso();
                let a_quem_transmite = a_quem_transmite.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(atraso).await;
                    let _ = a_quem_transmite.send(Aviso::PedidoPeloControle);
                });
            } else if pedidos.send(Pedido::PedirChave).is_err() {
                return;
            }
        }
    }
}

/// O anfitrião de hoje (ADR 0067): recebe o quadro de quem transmite e o
/// repassa, quadro a quadro, a quem assiste; o pedido de chave de quem assiste
/// vai a quem transmite. Não abre nada: com cifra, repassa a cifra.
async fn repassar(
    de_quem_transmite: (
        mpsc::UnboundedSender<Pedido>,
        mpsc::UnboundedReceiver<Aviso>,
    ),
    a_quem_assiste: (
        mpsc::UnboundedSender<Pedido>,
        mpsc::UnboundedReceiver<Aviso>,
    ),
    avisos_de_ligado: mpsc::UnboundedSender<Aviso>,
) {
    let (a_transmissor, mut do_transmissor) = de_quem_transmite;
    let (ao_espectador, mut do_espectador) = a_quem_assiste;
    loop {
        tokio::select! {
            aviso = do_transmissor.recv() => match aviso {
                None => return,
                Some(Aviso::Midia { tipo, dados, tempo, contiguo }) => {
                    if std::env::var_os("PROVA_DETALHE").is_some()
                        && tipo == MediaKind::Video
                        && cifra::nals(&dados).iter().any(|n| n.first().is_some_and(|b| b & 0x1F == 5))
                    {
                        eprintln!("      anfitrião: chave de {} bytes, contígua {contiguo}", dados.len());
                    }
                    let _ = ao_espectador.send(Pedido::Escrever { tipo, tempo, dados });
                }
                Some(Aviso::Ligou) => {
                    let _ = avisos_de_ligado.send(Aviso::Ligou);
                }
                Some(_) => {}
            },
            aviso = do_espectador.recv() => match aviso {
                None => return,
                Some(Aviso::PedidoDeChave) => {
                    let _ = a_transmissor.send(Pedido::PedirChave);
                }
                Some(Aviso::Ligou) => {
                    let _ = avisos_de_ligado.send(Aviso::Ligou);
                }
                Some(_) => {}
            },
        }
    }
}

/// Repassa os avisos de uma ponta a quem a usa, contando os `Ligou` à parte.
fn separar_ligado(
    mut avisos: mpsc::UnboundedReceiver<Aviso>,
    ligados: mpsc::UnboundedSender<Aviso>,
) -> mpsc::UnboundedReceiver<Aviso> {
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(aviso) = avisos.recv().await {
            let r = if matches!(aviso, Aviso::Ligou) {
                ligados.send(aviso)
            } else {
                tx.send(aviso)
            };
            if r.is_err() {
                return;
            }
        }
    });
    rx
}

// ---- os caminhos --------------------------------------------------------------------

/// As pontas de quem transmite e de quem assiste, já com o caminho montado.
struct Montado {
    transmissor: (
        mpsc::UnboundedSender<Pedido>,
        mpsc::UnboundedReceiver<Aviso>,
    ),
    /// Na nuvem, `None` até quem transmite estar mandando: a Cloudflare só
    /// deixa assinar uma faixa que já tem pacotes (ver [`assinar_na_nuvem`]).
    espectador: Option<(
        mpsc::UnboundedSender<Pedido>,
        mpsc::UnboundedReceiver<Aviso>,
    )>,
    /// Quantos `Ligou` esperar antes de transmitir.
    ligacoes: usize,
    ligados: mpsc::UnboundedReceiver<Aviso>,
    ligados_tx: mpsc::UnboundedSender<Aviso>,
    publicado: Option<Publicado>,
}

/// O que quem assiste precisa para assinar, na nuvem.
struct Publicado {
    sessao: String,
    /// A resposta do SFU à publicação (a conferência mostra a forma dela).
    resposta: String,
    nome_v: String,
    nome_a: String,
    ip: IpAddr,
    perda: f64,
    semente: u64,
    /// A contagem de bytes de quem vai assistir.
    contagem: Arc<Contagem>,
}

/// Uma oferta de `a` (só envio) aceita por `b`: devolve os mids de vídeo e voz.
fn negociar(a: &mut Rtc, b: &mut Rtc, direcao: Direction) -> (Mid, Mid) {
    let mut mudanca = a.sdp_api();
    let video = mudanca.add_media(MediaKind::Video, direcao, None, None, None);
    let audio = mudanca.add_media(MediaKind::Audio, direcao, None, None, None);
    let (oferta, pendente) = mudanca.apply().unwrap();
    let resposta = b.sdp_api().accept_offer(oferta).unwrap();
    a.sdp_api().accept_answer(pendente, resposta).unwrap();
    (video, audio)
}

/// O que cada caminho põe nas pontas: as contagens de bytes de quem transmite
/// e de quem assiste, e o teto de retransmissão de quem manda vídeo.
struct Pontas {
    transmissor: Arc<Contagem>,
    espectador: Arc<Contagem>,
    teto_rtx: Option<TetoDeRtx>,
    ritmo_kbps: Option<u64>,
}

/// O caminho de hoje: quem transmite → o anfitrião → quem assiste, tudo nesta
/// máquina, com a perda nos dois enlaces de fora (o de quem transmite e o de
/// quem assiste), como na nuvem.
async fn montar_hoje(perda: f64, semente: u64, pontas: Pontas) -> Montado {
    let ip = IpAddr::from([127, 0, 0, 1]);
    let (s_t, e_t) = socket_em(ip).await;
    let (s_a1, e_a1) = socket_em(ip).await;
    let (s_a2, e_a2) = socket_em(ip).await;
    let (s_e, e_e) = socket_em(ip).await;
    let agora = Instant::now();
    let mut transmissor = configuracao().build(agora);
    let mut anfitriao_de_la = configuracao().build(agora);
    let mut anfitriao_de_ca = configuracao().build(agora);
    let mut espectador = configuracao().build(agora);
    let (v1, a1) = negociar(&mut transmissor, &mut anfitriao_de_la, Direction::SendOnly);
    let (v2, a2) = negociar(&mut anfitriao_de_ca, &mut espectador, Direction::SendOnly);
    transmissor.add_local_candidate(Candidate::host(e_t, "udp").unwrap());
    anfitriao_de_la.add_local_candidate(Candidate::host(e_a1, "udp").unwrap());
    transmissor.add_remote_candidate(Candidate::host(e_a1, "udp").unwrap());
    anfitriao_de_ca.add_local_candidate(Candidate::host(e_a2, "udp").unwrap());
    espectador.add_local_candidate(Candidate::host(e_e, "udp").unwrap());
    anfitriao_de_ca.add_remote_candidate(Candidate::host(e_e, "udp").unwrap());
    let tipos = |v: Mid, a: Mid| HashMap::from([(v, MediaKind::Video), (a, MediaKind::Audio)]);
    let ponta = |rtc, socket, local, p, s, t, contagem| Ponta {
        rtc,
        socket,
        local,
        perda: Perda::nova(p, s),
        tipos: t,
        contagem,
        // Quem manda vídeo aqui: quem transmite e o anfitrião, a quem assiste.
        teto_rtx: pontas.teto_rtx,
        ritmo: pontas.ritmo_kbps.map(Ritmo::novo),
    };
    let sem_contar = || Arc::new(Contagem::default());
    let t = ligar(ponta(
        transmissor,
        s_t,
        e_t,
        perda,
        semente,
        tipos(v1, a1),
        pontas.transmissor,
    ));
    // O anfitrião de lá só recebe vídeo: sem ritmo.
    let la = ligar(Ponta {
        ritmo: None,
        ..ponta(
            anfitriao_de_la,
            s_a1,
            e_a1,
            0.0,
            0,
            tipos(v1, a1),
            sem_contar(),
        )
    });
    let ca = ligar(ponta(
        anfitriao_de_ca,
        s_a2,
        e_a2,
        0.0,
        0,
        tipos(v2, a2),
        sem_contar(),
    ));
    // Quem assiste só manda RTCP: sem ritmo.
    let e = ligar(Ponta {
        ritmo: None,
        ..ponta(
            espectador,
            s_e,
            e_e,
            perda,
            semente ^ 0xE5,
            tipos(v2, a2),
            pontas.espectador,
        )
    });
    let (ligados_tx, ligados) = mpsc::unbounded_channel();
    tokio::spawn(repassar(la, ca, ligados_tx.clone()));
    let t = (t.0, separar_ligado(t.1, ligados_tx.clone()));
    let e = (e.0, separar_ligado(e.1, ligados_tx.clone()));
    Montado {
        transmissor: t,
        espectador: Some(e),
        ligacoes: 4,
        ligados,
        ligados_tx,
        publicado: None,
    }
}

// ---- a medida de uma célula ----------------------------------------------------------

#[derive(Debug, Clone)]
enum Caminho {
    Hoje,
    /// A API do SFU e o nome da linha na tabela.
    Nuvem(Arc<sfu::Api>, &'static str),
}

impl Caminho {
    fn nome(&self) -> &'static str {
        match self {
            Self::Hoje => "hoje (anfitrião)",
            Self::Nuvem(_, nome) => nome,
        }
    }
}

const fn nome_da_forma(forma: Forma) -> &'static str {
    match forma {
        Forma::Claro => "claro",
        Forma::Inteiro => "inteiro",
        Forma::Nal { .. } => "NAL",
        Forma::DaN3 => "N3",
    }
}

#[derive(Debug, Clone, Copy)]
struct Opcoes {
    aquecimento: Duration,
    janela: Duration,
    carga: Carga,
    semente: u64,
    /// As correções desta célula (rodada 2).
    correcoes: Correcoes,
    /// A ida de cada salto do canal de controle (correção 1).
    ida_do_controle: Duration,
    /// O teto que a correção 2 põe.
    teto_rtx: TetoDeRtx,
    /// O intervalo da chave periódica (correção 3).
    chave_a_cada: Duration,
    /// O ritmo de saída da variante fora do plano.
    ritmo_kbps: u64,
}

async fn medir(caminho: &Caminho, forma: Forma, perda: f64, op: Opcoes) -> Medida {
    let contagem_t = Arc::new(Contagem::default());
    let contagem_e = Arc::new(Contagem::default());
    let pontas = Pontas {
        transmissor: Arc::clone(&contagem_t),
        espectador: Arc::clone(&contagem_e),
        teto_rtx: op.correcoes.rtx,
        ritmo_kbps: op.correcoes.ritmo_kbps,
    };
    let mut montado = match caminho {
        Caminho::Hoje => montar_hoje(perda, op.semente, pontas).await,
        Caminho::Nuvem(api, _) => montar_na_nuvem(api, perda, op.semente, pontas).await,
    };
    let prazo = tokio::time::Instant::now() + Duration::from_secs(15);
    for _ in 0..montado.ligacoes {
        tokio::time::timeout_at(prazo, montado.ligados.recv())
            .await
            .expect("as pontas não ligaram em 15 s")
            .expect("uma ponta caiu antes de ligar");
    }
    let painel = Arc::new(Painel::default());
    // Quem transmite ouve a ponta dele e, com a correção 1, o canal de controle.
    let (a_quem_transmite, avisos_de_quem_transmite) = mpsc::unbounded_channel();
    let mut da_ponta = montado.transmissor.1;
    let repasse = a_quem_transmite.clone();
    tokio::spawn(async move {
        while let Some(aviso) = da_ponta.recv().await {
            if repasse.send(aviso).is_err() {
                return;
            }
        }
    });
    let controle = op.correcoes.controle.then(|| {
        (
            Arc::new(Controle::novo(op.ida_do_controle, perda, op.semente ^ 0xC0)),
            a_quem_transmite,
        )
    });
    let tarefas = [tokio::spawn(transmitir(
        montado.transmissor.0,
        avisos_de_quem_transmite,
        forma,
        op.carga,
        op.correcoes.chave_a_cada,
        Arc::clone(&painel),
    ))];
    painel.transmitir.store(true, Ordering::Release);
    let espectador = match (montado.espectador.take(), &montado.publicado, caminho) {
        (Some(e), _, _) => e,
        (None, Some(p), Caminho::Nuvem(api, _)) => {
            let e = assinar_na_nuvem(api, p, montado.ligados_tx.clone()).await;
            tokio::time::timeout_at(
                tokio::time::Instant::now() + Duration::from_secs(15),
                montado.ligados.recv(),
            )
            .await
            .expect("quem assiste não ligou em 15 s")
            .expect("quem assiste caiu antes de ligar");
            e
        }
        _ => unreachable!("sem quem assiste"),
    };
    let [transmissao] = tarefas;
    let tarefas = [
        transmissao,
        tokio::spawn(assistir(
            espectador.0,
            espectador.1,
            forma,
            controle,
            Arc::clone(&painel),
        )),
    ];
    tokio::time::sleep(op.aquecimento).await;
    let inicio = agora_us();
    let gerados_antes = painel.gerados.load(Ordering::Relaxed);
    let bytes_antes = (
        contagem_t.saiu.load(Ordering::Relaxed),
        contagem_e.chegou.load(Ordering::Relaxed),
    );
    tokio::time::sleep(op.janela).await;
    let fim = agora_us();
    let gerados_depois = painel.gerados.load(Ordering::Relaxed);
    let bytes = Bytes {
        saida: (bytes_antes.0, contagem_t.saiu.load(Ordering::Relaxed)),
        chegada: (bytes_antes.1, contagem_e.chegou.load(Ordering::Relaxed)),
    };
    painel.transmitir.store(false, Ordering::Release);
    // A voz e os quadros dos últimos instantes ainda chegam.
    tokio::time::sleep(Duration::from_secs(1)).await;
    for t in tarefas {
        t.abort();
    }
    if let Caminho::Nuvem(api, _) = caminho {
        api.encerrar().await;
    }
    recortar(&painel, inicio, fim, (gerados_antes, gerados_depois), bytes)
}

#[cfg(test)]
mod testes_do_caminho {
    use super::*;

    fn rapido() -> Opcoes {
        Opcoes {
            aquecimento: Duration::from_millis(500),
            janela: Duration::from_secs(3),
            carga: Carga {
                delta: 6 * 1024,
                chave: 40 * 1024,
            },
            semente: 1,
            correcoes: Correcoes::default(),
            ida_do_controle: Duration::from_millis(25),
            teto_rtx: TetoDeRtx::Razao(0.5),
            chave_a_cada: Duration::from_secs(1),
            ritmo_kbps: 3_000,
        }
    }

    #[test]
    fn as_correcoes_se_leem_e_se_nomeiam() {
        let op = rapido();
        assert_eq!(Correcoes::ler("nada", &op), Correcoes::default());
        assert_eq!(Correcoes::ler("nada", &op).nome(), "—");
        let todas = Correcoes::ler("controle+rtx+periodica", &op);
        assert!(todas.controle);
        assert_eq!(todas.rtx, Some(TetoDeRtx::Razao(0.5)));
        assert_eq!(todas.chave_a_cada, Some(Duration::from_secs(1)));
        assert_eq!(todas.nome(), "controle + RTX 50% + chave a cada 1,0 s");
        let sem_teto = Opcoes {
            teto_rtx: TetoDeRtx::Nenhum,
            ..op
        };
        assert_eq!(Correcoes::ler("rtx", &sem_teto).nome(), "RTX sem teto");
    }

    #[test]
    fn o_canal_de_controle_soma_os_dois_saltos_e_uma_retransmissao_por_tentativa_perdida() {
        let ida = Duration::from_millis(25);
        let limpo = Controle::novo(ida, 0.0, 7);
        assert_eq!(limpo.atraso(), Duration::from_millis(50));
        assert_eq!(limpo.rto, Duration::from_millis(100));

        // A 50% de perda por tentativa, cada salto espera em média uma
        // retransmissão: 2 × 25 ms + 2 × 100 ms.
        let ruim = Controle::novo(ida, 0.5, 7);
        let atrasos: Vec<Duration> = (0..4000).map(|_| ruim.atraso()).collect();
        for a in &atrasos {
            let a_mais = a
                .checked_sub(Duration::from_millis(50))
                .expect("menos que a ida");
            assert_eq!(a_mais.as_millis() % 100, 0, "{a:?}");
        }
        let media = atrasos.iter().sum::<Duration>().as_secs_f64() / atrasos.len() as f64;
        assert!((0.22..0.28).contains(&media), "média {media}");
    }

    #[test]
    fn o_ritmo_espalha_uma_rajada_na_taxa_dele() {
        // 8 Mbit/s = 1000 bytes por ms; a folga é de 5 ms (5000 bytes).
        let mut ritmo = Ritmo::novo(8_000);
        let destino = SocketAddr::from(([127, 0, 0, 1], 9));
        let zero = ritmo.quando;
        for _ in 0..100 {
            ritmo.fila.push_back((destino, vec![0; 1000]));
        }
        // Sem fichas ainda, nada sai.
        assert!(ritmo.liberar(zero).is_empty());
        let depois = |ms| zero + Duration::from_millis(ms);
        // Um pacote por ms: em 50 ms, 50.
        let mut sairam = 0;
        for ms in 1..=50 {
            sairam += ritmo.liberar(depois(ms)).len();
        }
        assert!((49..=51).contains(&sairam), "{sairam}");
        let proximo = ritmo.proximo(depois(50)).unwrap();
        assert!(proximo <= depois(51), "{proximo:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn com_ritmo_o_caminho_de_hoje_continua_entregando() {
        let op = Opcoes {
            correcoes: Correcoes::ler("ritmo", &rapido()),
            ..rapido()
        };
        let m = medir(&Caminho::Hoje, Forma::DaN3, 0.0, op).await;
        assert!(m.exibidos * 100 >= m.gerados * 95, "{m:?}");
        assert_eq!(m.indecifraveis, 0, "{m:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_chave_periodica_sai_sem_ninguem_pedir() {
        let op = Opcoes {
            correcoes: Correcoes::ler("periodica", &rapido()),
            ..rapido()
        };
        let m = medir(&Caminho::Hoje, Forma::DaN3, 0.0, op).await;
        assert_eq!(m.pedidos, 0, "{m:?}");
        // A primeira chave, e uma por segundo nos 3,5 s.
        assert!(m.chaves >= 4, "{m:?}");
        assert!(m.exibidos * 100 >= m.gerados * 95, "{m:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn com_o_controle_o_pedido_de_chave_so_chega_por_fora_do_rtp_e_a_banda_e_contada() {
        let op = Opcoes {
            correcoes: Correcoes::ler("controle+rtx", &rapido()),
            ..rapido()
        };
        let m = medir(&Caminho::Hoje, Forma::DaN3, 0.03, op).await;
        assert_eq!(m.pedidos_recebidos, m.pedidos_pelo_controle, "{m:?}");
        assert_eq!(m.indecifraveis, 0, "{m:?}");
        // A carga é de 30 × 6 KiB por segundo (≈ 1,5 Mbit/s), mais as chaves,
        // a voz e as retransmissões.
        assert!((1200.0..4000.0).contains(&m.kbps_saida), "{m:?}");
        assert!((1000.0..4000.0).contains(&m.kbps_chegada), "{m:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn pelo_caminho_de_hoje_a_forma_nal_chega_e_a_inteira_nao() {
        let nal = medir(&Caminho::Hoje, Forma::Nal { claro: 1 }, 0.0, rapido()).await;
        assert!(nal.gerados >= 80, "{nal:?}");
        assert!(nal.exibidos * 100 >= nal.gerados * 95, "NAL: {nal:?}");
        assert_eq!(nal.indecifraveis, 0, "NAL: {nal:?}");
        assert!(nal.voz_perdida() < 0.02, "NAL: {nal:?}");

        let inteiro = medir(&Caminho::Hoje, Forma::Inteiro, 0.0, rapido()).await;
        assert!(
            inteiro.exibidos * 2 < inteiro.gerados,
            "inteiro: {inteiro:?}"
        );
        // A voz é toda cifrada nas duas formas, e o Opus não olha dentro.
        assert!(inteiro.voz_perdida() < 0.02, "inteiro: {inteiro:?}");
    }

    #[test]
    fn o_candidato_da_cloudflare_vira_um_que_o_str0m_le() {
        let da_cloudflare = "v=0\r\na=candidate:1 1 udp 2130706431 203.0.113.7 3478 typ host ufrag ab12 generation 0\r\na=mid:0\r\n";
        let normalizado = candidatos_para_o_str0m(da_cloudflare);
        assert_eq!(
            normalizado,
            "v=0\r\na=candidate:1 1 udp 2130706431 203.0.113.7 3478 typ host generation 0 ufrag ab12\r\na=mid:0\r\n"
        );
        // Uma linha que não é candidato passa como está.
        assert_eq!(candidatos_para_o_str0m("a=mid:0\n"), "a=mid:0\n");
    }

    fn tem(carga: &[u8], agulha: &[u8]) -> bool {
        carga.windows(agulha.len()).any(|j| j == agulha)
    }

    /// O SFU de teste fiel (N8) filtra o PLI como a Cloudflare, e quem assiste
    /// entra depois de quem transmite mandar: sem a chave pedida, os primeiros
    /// quadros não decodificam. Estes testes provam que **a forma passa e o SFU
    /// não lê**; as travadas são da medida, contra a Cloudflare real.
    async fn sfu_que_repassa_todo_pli() -> seele_enlace::teste::sfu::SfuDeTeste {
        seele_enlace::teste::sfu::SfuDeTeste::subir_com(seele_enlace::teste::sfu::Configuracao {
            fracao_de_pli: 1.0,
            ..Default::default()
        })
        .await
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn pelo_sfu_de_teste_a_forma_nal_chega_e_o_sfu_nao_le_nada() {
        let teste = sfu_que_repassa_todo_pli().await;
        let api = Arc::new(sfu::Api::nova(
            &teste.url(),
            teste.app_id().to_owned(),
            teste.segredo().to_owned(),
        ));
        let nuvem = Caminho::Nuvem(Arc::clone(&api), "SFU de teste");

        let nal = medir(&nuvem, Forma::Nal { claro: 1 }, 0.0, rapido()).await;
        assert!(nal.gerados >= 80, "{nal:?}");
        assert!(nal.exibidos * 100 >= nal.gerados * 95, "NAL: {nal:?}");
        assert_eq!(nal.indecifraveis, 0, "NAL: {nal:?}");
        assert!(nal.voz_perdida() < 0.02, "NAL: {nal:?}");
        let vistas = teste.cargas_vistas();
        assert!(!vistas.is_empty());
        // Nem a marca do quadro nem o enchimento da voz passam legíveis.
        assert!(!vistas.iter().any(|c| tem(c, MARCA)), "o SFU leu um quadro");
        assert!(
            !vistas.iter().any(|c| tem(c, &[0x5A; 16])),
            "o SFU leu uma voz"
        );

        // O controle: sem cifra, o SFU lê os dois.
        let claro = medir(&nuvem, Forma::Claro, 0.0, rapido()).await;
        assert!(
            claro.exibidos * 100 >= claro.gerados * 95,
            "claro: {claro:?}"
        );
        let vistas = teste.cargas_vistas();
        assert!(vistas.iter().any(|c| tem(c, MARCA)));
        assert!(vistas.iter().any(|c| tem(c, &[0x5A; 16])));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_forma_da_n3_passa_pelo_str0m_e_pelo_sfu_de_teste_sem_ser_lida() {
        // A cifra de verdade (`seele_proto::cifra_de_midia`), um remetente por
        // faixa, como o contrato dela pede.
        let hoje = medir(&Caminho::Hoje, Forma::DaN3, 0.0, rapido()).await;
        assert!(hoje.exibidos * 100 >= hoje.gerados * 95, "hoje: {hoje:?}");
        assert_eq!(hoje.indecifraveis, 0, "hoje: {hoje:?}");
        assert!(hoje.voz_perdida() < 0.02, "hoje: {hoje:?}");

        let teste = sfu_que_repassa_todo_pli().await;
        let api = Arc::new(sfu::Api::nova(
            &teste.url(),
            teste.app_id().to_owned(),
            teste.segredo().to_owned(),
        ));
        let nuvem = Caminho::Nuvem(api, "SFU de teste");
        let m = medir(&nuvem, Forma::DaN3, 0.0, rapido()).await;
        assert!(m.exibidos * 100 >= m.gerados * 95, "nuvem: {m:?}");
        assert_eq!(m.indecifraveis, 0, "nuvem: {m:?}");
        assert!(m.voz_perdida() < 0.02, "nuvem: {m:?}");
        let vistas = teste.cargas_vistas();
        assert!(!vistas.iter().any(|c| tem(c, MARCA)), "o SFU leu um quadro");
        assert!(
            !vistas.iter().any(|c| tem(c, &[0x5A; 16])),
            "o SFU leu uma voz"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_conferencia_da_api_roda_inteira_contra_o_sfu_de_teste() {
        let teste = seele_enlace::teste::sfu::SfuDeTeste::subir().await;
        let api = Arc::new(sfu::Api::nova(
            &teste.url(),
            teste.app_id().to_owned(),
            teste.segredo().to_owned(),
        ));
        assert_eq!(api.com_segredo_errado().await.0, 401);
        conferir_api(&api).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn com_perda_o_caminho_de_hoje_recupera_a_forma_nal() {
        let m = medir(&Caminho::Hoje, Forma::Nal { claro: 1 }, 0.03, rapido()).await;
        assert!(m.exibidos * 100 >= m.gerados * 80, "{m:?}");
        assert_eq!(m.indecifraveis, 0, "{m:?}");
    }
}

// ---- a nuvem ---------------------------------------------------------------------------

/// O subconjunto da API HTTPS do Cloudflare Realtime SFU que a prova usa
/// (conferido em developers.cloudflare.com/realtime/sfu/https-api em
/// 02/12/2026): `sessions/new`, `tracks/new` (local e remota),
/// `renegotiate` e `tracks/close`. A base é a da Cloudflare
/// (`https://rtc.live.cloudflare.com/v1`) ou a do SFU de teste da N2.
mod sfu {
    use serde_json::{json, Value};
    use std::sync::Mutex;
    use std::time::Duration;

    pub(crate) const BASE_DA_CLOUDFLARE: &str = "https://rtc.live.cloudflare.com/v1";

    pub(crate) struct Api {
        base: String,
        app: String,
        segredo: String,
        http: reqwest::Client,
        /// As sessões abertas nesta célula, para fechar no fim.
        sessoes: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl std::fmt::Debug for Api {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            // O segredo nunca sai daqui.
            f.debug_struct("Api")
                .field("base", &self.base)
                .finish_non_exhaustive()
        }
    }

    pub(crate) struct Remotas {
        pub(crate) oferta: Option<String>,
        /// (nome da faixa, mid desta sessão).
        pub(crate) mids: Vec<(String, String)>,
    }

    impl Api {
        pub(crate) fn nova(base: &str, app: String, segredo: String) -> Self {
            let _ = rustls::crypto::ring::default_provider().install_default();
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                // A Cloudflare segura um `tracks/new` de assinatura enquanto
                // quem publica está ligando (mais de 5 s, na prova).
                .timeout(Duration::from_secs(20))
                .build()
                .expect("o cliente HTTP");
            Self {
                base: base.trim_end_matches('/').to_owned(),
                app,
                segredo,
                http,
                sessoes: Mutex::new(Vec::new()),
            }
        }

        pub(crate) fn base(&self) -> &str {
            &self.base
        }

        async fn pedir(
            &self,
            metodo: reqwest::Method,
            caminho: &str,
            corpo: Option<Value>,
        ) -> Value {
            let url = format!("{}/apps/{}/{caminho}", self.base, self.app);
            let mut pedido = self.http.request(metodo, &url).bearer_auth(&self.segredo);
            if let Some(corpo) = corpo {
                pedido = pedido
                    .header("content-type", "application/json")
                    .body(corpo.to_string());
            }
            let resposta = pedido.send().await.unwrap_or_else(|e| {
                let mut causas = Vec::new();
                let mut fonte = std::error::Error::source(&e);
                while let Some(f) = fonte {
                    causas.push(f.to_string());
                    fonte = f.source();
                }
                panic!("{caminho}: {e} ({})", causas.join(" ← "))
            });
            let estado = resposta.status();
            let texto = resposta.text().await.unwrap_or_default();
            assert!(estado.is_success(), "{caminho}: HTTP {estado}: {texto}");
            let valor: Value = serde_json::from_str(&texto).unwrap_or(Value::Null);
            if let Some(erro) = valor.get("errorCode") {
                panic!("{caminho}: {erro} {}", valor["errorDescription"]);
            }
            valor
        }

        /// `sessions/new` **com** uma oferta: (sessão, resposta).
        pub(crate) async fn nova_sessao_com_oferta(&self, oferta: &str) -> (String, String) {
            let corpo = json!({ "sessionDescription": { "type": "offer", "sdp": oferta } });
            let v = self
                .pedir(reqwest::Method::POST, "sessions/new", Some(corpo))
                .await;
            let id = v["sessionId"].as_str().expect("sessionId").to_owned();
            self.sessoes.lock().unwrap().push((id.clone(), Vec::new()));
            let resposta = v["sessionDescription"]["sdp"]
                .as_str()
                .expect("a resposta")
                .to_owned();
            (id, resposta)
        }

        pub(crate) async fn nova_sessao(&self) -> String {
            let v = self
                .pedir(reqwest::Method::POST, "sessions/new", None)
                .await;
            let id = v["sessionId"].as_str().expect("sessionId").to_owned();
            self.sessoes.lock().unwrap().push((id.clone(), Vec::new()));
            id
        }

        fn lembrar_mids(&self, sessao: &str, mids: impl IntoIterator<Item = String>) {
            if let Some((_, m)) = self
                .sessoes
                .lock()
                .unwrap()
                .iter_mut()
                .find(|(s, _)| s == sessao)
            {
                m.extend(mids);
            }
        }

        /// Publica as faixas `(mid, nome)` da oferta e devolve a resposta.
        pub(crate) async fn publicar(
            &self,
            sessao: &str,
            oferta: &str,
            faixas: &[(String, String)],
        ) -> String {
            let corpo = json!({
                "sessionDescription": { "type": "offer", "sdp": oferta },
                "tracks": faixas.iter().map(|(mid, nome)| json!({
                    "location": "local", "mid": mid, "trackName": nome,
                })).collect::<Vec<_>>(),
            });
            let v = self
                .pedir(
                    reqwest::Method::POST,
                    &format!("sessions/{sessao}/tracks/new"),
                    Some(corpo),
                )
                .await;
            self.lembrar_mids(sessao, faixas.iter().map(|(m, _)| m.clone()));
            super::candidatos_para_o_str0m(
                v["sessionDescription"]["sdp"].as_str().expect("a resposta"),
            )
        }

        /// Assina as faixas `(sessão de quem publica, nome)`.
        pub(crate) async fn assinar(&self, sessao: &str, de: &[(String, String)]) -> Remotas {
            self.tentar_assinar(sessao, de)
                .await
                .unwrap_or_else(|erros| panic!("assinar: {erros:?}"))
        }

        /// Como [`Api::assinar`], mas devolve os erros de cada faixa (a
        /// Cloudflare responde 200 e põe o erro dentro da faixa).
        pub(crate) async fn tentar_assinar(
            &self,
            sessao: &str,
            de: &[(String, String)],
        ) -> Result<Remotas, Vec<String>> {
            let corpo = json!({
                "tracks": de.iter().map(|(s, nome)| json!({
                    "location": "remote", "sessionId": s, "trackName": nome,
                })).collect::<Vec<_>>(),
            });
            let v = self
                .pedir(
                    reqwest::Method::POST,
                    &format!("sessions/{sessao}/tracks/new"),
                    Some(corpo),
                )
                .await;
            let faixas = v["tracks"].as_array().expect("tracks");
            // A Cloudflare responde 200 e põe o erro de cada faixa dentro dela.
            let erros: Vec<String> = faixas
                .iter()
                .filter_map(|t| {
                    t.get("errorCode")
                        .map(|e| format!("{e}: {}", t["errorDescription"]))
                })
                .collect();
            if !erros.is_empty() {
                return Err(erros);
            }
            let mids: Vec<(String, String)> = faixas
                .iter()
                .map(|t| {
                    (
                        t["trackName"].as_str().unwrap_or_default().to_owned(),
                        t["mid"].as_str().expect("mid").to_owned(),
                    )
                })
                .collect();
            self.lembrar_mids(sessao, mids.iter().map(|(_, m)| m.clone()));
            let oferta = (v["requiresImmediateRenegotiation"].as_bool() == Some(true)).then(|| {
                super::candidatos_para_o_str0m(
                    v["sessionDescription"]["sdp"].as_str().expect("a oferta"),
                )
            });
            Ok(Remotas { oferta, mids })
        }

        pub(crate) async fn renegociar(&self, sessao: &str, resposta: &str) {
            let corpo = json!({ "sessionDescription": { "type": "answer", "sdp": resposta } });
            self.pedir(
                reqwest::Method::PUT,
                &format!("sessions/{sessao}/renegotiate"),
                Some(corpo),
            )
            .await;
        }

        /// `sessions/new` com um segredo que não é o do app: (estado, corpo).
        pub(crate) async fn com_segredo_errado(&self) -> (u16, String) {
            let url = format!("{}/apps/{}/sessions/new", self.base, self.app);
            let r = self
                .http
                .post(&url)
                .bearer_auth("0".repeat(64))
                .send()
                .await
                .expect("o pedido");
            let estado = r.status().as_u16();
            (estado, r.text().await.unwrap_or_default())
        }

        /// `tracks/close` com `force`: devolve o corpo da resposta.
        pub(crate) async fn fechar_a_forca(&self, sessao: &str, mids: &[String]) -> Value {
            let corpo = json!({
                "tracks": mids.iter().map(|m| json!({ "mid": m })).collect::<Vec<_>>(),
                "force": true,
            });
            self.pedir(
                reqwest::Method::PUT,
                &format!("sessions/{sessao}/tracks/close"),
                Some(corpo),
            )
            .await
        }

        pub(crate) async fn estado(&self, sessao: &str) -> Value {
            self.pedir(reqwest::Method::GET, &format!("sessions/{sessao}"), None)
                .await
        }

        /// Fecha as faixas de todas as sessões desta célula (`force`, sem SDP).
        pub(crate) async fn encerrar(&self) {
            let sessoes = std::mem::take(&mut *self.sessoes.lock().unwrap());
            for (sessao, mids) in sessoes {
                if mids.is_empty() {
                    continue;
                }
                let corpo = json!({
                    "tracks": mids.iter().map(|m| json!({ "mid": m })).collect::<Vec<_>>(),
                    "force": true,
                });
                let url = format!(
                    "{}/apps/{}/sessions/{sessao}/tracks/close",
                    self.base, self.app
                );
                // O fim não reprova a medida: a sessão expira sozinha.
                let _ = self
                    .http
                    .put(&url)
                    .bearer_auth(&self.segredo)
                    .header("content-type", "application/json")
                    .body(corpo.to_string())
                    .send()
                    .await;
            }
        }
    }
}

/// Um nome de faixa aleatório (16 bytes em hex), nunca o nome de ninguém.
fn nome_aleatorio() -> String {
    let bytes: [u8; 16] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// O endereço do SFU, para escolher a interface do candidato local.
async fn endereco_do_sfu(api: &sfu::Api) -> SocketAddr {
    let sem_esquema = api
        .base()
        .split("://")
        .nth(1)
        .unwrap_or(api.base())
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    let com_porta = if sem_esquema.contains(':') {
        sem_esquema
    } else {
        format!("{sem_esquema}:443")
    };
    // IPv4 primeiro: o `rtc.live.cloudflare.com` também tem IPv6, mas os
    // candidatos ICE da Cloudflare são só IPv4 (achado da prova, 02/12/2026), e
    // um candidato local IPv6 não forma par com nenhum.
    let enderecos: Vec<SocketAddr> = tokio::net::lookup_host(com_porta).await.unwrap().collect();
    enderecos
        .iter()
        .find(|e| e.is_ipv4())
        .or_else(|| enderecos.first())
        .copied()
        .expect("o endereço do SFU")
}

/// A nuvem: quem transmite publica uma sessão no SFU, quem assiste abre outra e
/// assina as duas faixas. A perda fica nos dois enlaces, como em `montar_hoje`.
async fn montar_na_nuvem(api: &Arc<sfu::Api>, perda: f64, semente: u64, pontas: Pontas) -> Montado {
    let ip = ip_ate(endereco_do_sfu(api).await);
    let (s_t, e_t) = socket_em(ip).await;
    let agora = Instant::now();

    // Quem transmite.
    let mut transmissor = configuracao().build(agora);
    transmissor.add_local_candidate(Candidate::host(e_t, "udp").unwrap());
    let mut mudanca = transmissor.sdp_api();
    let v = mudanca.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let a = mudanca.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    let (oferta, pendente) = mudanca.apply().unwrap();
    let nome_v = nome_aleatorio();
    let nome_a = nome_aleatorio();
    let sessao_t = api.nova_sessao().await;
    let resposta_do_sfu = api
        .publicar(
            &sessao_t,
            &oferta.to_sdp_string(),
            &[
                (v.to_string(), nome_v.clone()),
                (a.to_string(), nome_a.clone()),
            ],
        )
        .await;
    transmissor
        .sdp_api()
        .accept_answer(
            pendente,
            str0m::change::SdpAnswer::from_sdp_string(&resposta_do_sfu).unwrap(),
        )
        .unwrap();

    let t = ligar(Ponta {
        rtc: transmissor,
        socket: s_t,
        local: e_t,
        perda: Perda::nova(perda, semente),
        tipos: HashMap::from([(v, MediaKind::Video), (a, MediaKind::Audio)]),
        contagem: pontas.transmissor,
        // Na nuvem, só quem transmite manda vídeo do nosso lado: a quem
        // assiste, retransmite a Cloudflare.
        teto_rtx: pontas.teto_rtx,
        ritmo: pontas.ritmo_kbps.map(Ritmo::novo),
    });
    let (ligados_tx, ligados) = mpsc::unbounded_channel();
    let t = (t.0, separar_ligado(t.1, ligados_tx.clone()));
    Montado {
        transmissor: t,
        espectador: None,
        ligacoes: 1,
        ligados,
        ligados_tx,
        publicado: Some(Publicado {
            sessao: sessao_t,
            resposta: resposta_do_sfu,
            nome_v,
            nome_a,
            ip,
            perda,
            semente,
            contagem: pontas.espectador,
        }),
    }
}

/// Abre uma sessão e assina as faixas de quem publica; recusada, tenta de
/// novo **numa sessão nova**. A Cloudflare só deixa assinar uma faixa quando
/// quem publica já está ligado e mandando pacotes dela: antes de ligar,
/// responde `not_found_track_error`; ligado e sem pacotes ainda,
/// `empty_track_error` (os dois com 200, o erro dentro da faixa). E a sessão
/// da tentativa recusada fica esperando uma resposta SDP, e não serve mais
/// (`invalid_session_description`). Achados da prova, 02/12/2026; o SFU de
/// teste da N2 deixa assinar antes.
async fn assinar_com_espera(api: &sfu::Api, de: &[(String, String)]) -> (String, sfu::Remotas) {
    let prazo = Instant::now() + Duration::from_secs(20);
    loop {
        let sessao = api.nova_sessao().await;
        match api.tentar_assinar(&sessao, de).await {
            Ok(r) => return (sessao, r),
            Err(erros) if Instant::now() < prazo => {
                assert!(
                    erros
                        .iter()
                        .all(|e| e.contains("not_found_track_error")
                            || e.contains("empty_track_error")),
                    "assinar: {erros:?}"
                );
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(erros) => panic!("assinar, depois de 20 s: {erros:?}"),
        }
    }
}

/// Quem assiste: uma sessão nova que assina as faixas de quem já transmite.
async fn assinar_na_nuvem(
    api: &Arc<sfu::Api>,
    p: &Publicado,
    ligados: mpsc::UnboundedSender<Aviso>,
) -> (
    mpsc::UnboundedSender<Pedido>,
    mpsc::UnboundedReceiver<Aviso>,
) {
    let (s_e, e_e) = socket_em(p.ip).await;
    let mut espectador = configuracao().build(Instant::now());
    espectador.add_local_candidate(Candidate::host(e_e, "udp").unwrap());
    let (sessao_e, remotas) = assinar_com_espera(
        api,
        &[
            (p.sessao.clone(), p.nome_v.clone()),
            (p.sessao.clone(), p.nome_a.clone()),
        ],
    )
    .await;
    let oferta = remotas
        .oferta
        .expect("o SFU não mandou oferta para assinar");
    let resposta = espectador
        .sdp_api()
        .accept_offer(str0m::change::SdpOffer::from_sdp_string(&oferta).unwrap())
        .unwrap();
    api.renegociar(&sessao_e, &resposta.to_sdp_string()).await;
    let mut tipos_e = HashMap::new();
    for (nome, mid) in &remotas.mids {
        let tipo = if *nome == p.nome_v {
            MediaKind::Video
        } else {
            MediaKind::Audio
        };
        tipos_e.insert(Mid::from(mid.as_str()), tipo);
    }
    let e = ligar(Ponta {
        rtc: espectador,
        socket: s_e,
        local: e_e,
        perda: Perda::nova(p.perda, p.semente ^ 0xE5),
        tipos: tipos_e,
        contagem: Arc::clone(&p.contagem),
        teto_rtx: None,
        ritmo: None,
    });
    (e.0, separar_ligado(e.1, ligados))
}

// ---- o que a N2 pediu para conferir na Cloudflare real ----------------------------------

/// Reescreve as extensões das linhas `a=candidate` na ordem que o parser do
/// str0m 0.24.1 aceita (`raddr`/`rport`, `tcptype`, `generation`,
/// `network-id`, `ufrag`, `network-cost`), e tira as que ele não conhece.
///
/// A Cloudflare escreve `… typ host ufrag <u> generation 0`: o RFC 8839 deixa
/// as extensões em qualquer ordem, mas o str0m exige a dele e o fim da linha
/// logo depois; com a ordem da Cloudflare a linha inteira deixa de ser
/// candidato, o str0m fica sem par nenhum e o ICE nunca sai de `Checking`
/// (achado da prova, 02/12/2026; o SFU de teste da N2 escreve na ordem do
/// str0m, por isso não aparecia).
fn candidatos_para_o_str0m(sdp: &str) -> String {
    const ORDEM: [&str; 7] = [
        "raddr",
        "rport",
        "tcptype",
        "generation",
        "network-id",
        "ufrag",
        "network-cost",
    ];
    let mut saida = String::with_capacity(sdp.len());
    for linha in sdp.split_inclusive('\n') {
        let corpo = linha.trim_end_matches(['\r', '\n']);
        let fim = &linha[corpo.len()..];
        let partes: Vec<&str> = corpo.split(' ').collect();
        let typ = partes.iter().position(|p| *p == "typ");
        match typ {
            Some(t) if corpo.starts_with("a=candidate:") && partes.len() > t + 1 => {
                let mut nova: Vec<&str> = partes[..=t + 1].to_vec();
                let extras: Vec<(&str, &str)> = partes[t + 2..]
                    .chunks(2)
                    .filter_map(|par| Some((*par.first()?, *par.get(1)?)))
                    .collect();
                for chave in ORDEM {
                    if let Some((k, v)) = extras.iter().find(|(k, _)| *k == chave) {
                        nova.push(k);
                        nova.push(v);
                    }
                }
                saida.push_str(&nova.join(" "));
                saida.push_str(fim);
            }
            _ => saida.push_str(linha),
        }
    }
    saida
}

/// As linhas de um SDP que dizem a forma dele, sem endereços: o grupo, as
/// mídias (com a porta: 0 é mídia parada), a direção, o ICE-lite e os codecs.
fn forma_do_sdp(sdp: &str) -> Vec<String> {
    let mut linhas = Vec::new();
    let mut candidatos = Vec::new();
    for l in sdp.lines() {
        if l.starts_with("a=candidate") {
            // `a=candidate:<f> <c> <transporte> <prioridade> <endereço> <porta> typ <tipo>`
            let c: Vec<&str> = l.split_whitespace().collect();
            let familia = match c.get(4).map(|e| e.parse::<IpAddr>()) {
                Some(Ok(IpAddr::V4(_))) => "IPv4",
                Some(Ok(IpAddr::V6(_))) => "IPv6",
                _ => "nome",
            };
            candidatos.push(format!(
                "{} {familia} {}",
                c.get(2).unwrap_or(&"?").to_lowercase(),
                c.get(7).unwrap_or(&"?")
            ));
        } else if l.starts_with("a=group")
            || l.starts_with("m=")
            || l.starts_with("a=ice-lite")
            || l.starts_with("a=mid")
            || matches!(l, "a=sendonly" | "a=recvonly" | "a=sendrecv" | "a=inactive")
            || (l.starts_with("a=rtpmap") && (l.contains("H264") || l.contains("opus")))
            || (l.starts_with("a=fmtp") && l.contains("profile-level-id"))
        {
            linhas.push(l.to_owned());
        }
    }
    linhas.push(format!("(candidatos: {})", candidatos.join(", ")));
    linhas
}

/// Espera o `Ligou` de uma conexão da nuvem: o tempo, ou `None` no prazo.
async fn esperar_ligar(
    conexao: &mut seele_enlace::nuvem::ConexaoDaNuvem,
    prazo: Duration,
) -> Option<Duration> {
    let inicio = Instant::now();
    tokio::time::timeout(prazo, async {
        loop {
            match conexao.receber().await {
                Some(seele_enlace::nuvem::EventoDaNuvem::Ligou) => return Some(inicio.elapsed()),
                Some(_) => {}
                None => return None,
            }
        }
    })
    .await
    .ok()
    .flatten()
}

/// A conferência da N6 (`--conferir-abertura`): a sessão aberta **com** a
/// oferta de abertura da `seele_enlace::nuvem` (só um canal de dados) liga, e
/// depois uma voz publicada numa renegociação chega a quem a assina, também
/// numa sessão aberta assim. Imprime só códigos, tempos e contagens.
async fn conferir_abertura(api: &Arc<sfu::Api>) {
    use seele_enlace::nuvem::{ConexaoDaNuvem, EventoDaNuvem};
    use seele_enlace::Trilha;

    println!("## Abertura só com canal de dados\n");
    let mut a = ConexaoDaNuvem::abrir().await.unwrap();
    let ra = a.remetente();
    let oferta = ra.abrir().await.unwrap();
    let linhas_m: Vec<&str> = oferta.lines().filter(|l| l.starts_with("m=")).collect();
    println!("- oferta de abertura: {linhas_m:?}");
    let (sessao_a, resposta) = api.nova_sessao_com_oferta(&oferta).await;
    println!(
        "- `sessions/new` com ela: aceita; resposta com {:?}",
        resposta
            .lines()
            .filter(|l| l.starts_with("m="))
            .collect::<Vec<_>>()
    );
    ra.aceitar_resposta(&resposta).await.unwrap();
    match esperar_ligar(&mut a, Duration::from_secs(15)).await {
        Some(t) => println!("- ICE e DTLS ligaram em {} ms", t.as_millis()),
        None => {
            println!("- **não ligou em 15 s**");
            api.encerrar().await;
            return;
        }
    }

    println!("\n## A voz publicada numa renegociação\n");
    let publicacao = ra.oferecer(&[Trilha::Som]).await.unwrap();
    let mid = publicacao.mids[0].clone();
    let nome = nome_aleatorio();
    let resposta = api
        .publicar(&sessao_a, &publicacao.sdp, &[(mid.clone(), nome.clone())])
        .await;
    ra.aceitar_resposta(&resposta).await.unwrap();
    println!("- `tracks/new` local com a oferta da voz: aceito, resposta aceita pelo str0m");
    let falar = tokio::spawn({
        let ra = ra.clone();
        let mid = mid.clone();
        async move {
            for n in 0..2000_u32 {
                let _ = ra.mandar(&mid, u64::from(n) * 960, voz(n, agora_us()).into());
                tokio::time::sleep(VOZ_A_CADA).await;
            }
        }
    });

    // Quem assina: outra sessão aberta igual; a assinatura recusada (a faixa
    // ainda sem pacotes) prende a sessão, e a tentativa seguinte é noutra.
    let inicio = Instant::now();
    let mut tentativas = 0;
    let (mut b, rb, assinatura, sessao_b) = loop {
        tentativas += 1;
        let mut b = ConexaoDaNuvem::abrir().await.unwrap();
        let rb = b.remetente();
        let (sessao_b, resposta) = api.nova_sessao_com_oferta(&rb.abrir().await.unwrap()).await;
        rb.aceitar_resposta(&resposta).await.unwrap();
        if esperar_ligar(&mut b, Duration::from_secs(15))
            .await
            .is_none()
        {
            println!("- quem assina: **não ligou em 15 s**");
            falar.abort();
            api.encerrar().await;
            return;
        }
        match api
            .tentar_assinar(&sessao_b, &[(sessao_a.clone(), nome.clone())])
            .await
        {
            Ok(r) => break (b, rb, r, sessao_b),
            Err(erros) if inicio.elapsed() < Duration::from_secs(20) => {
                println!("- assinatura {tentativas} recusada: {erros:?}");
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            Err(erros) => panic!("assinar, depois de 20 s: {erros:?}"),
        }
    };
    println!(
        "- assinada na tentativa {tentativas}, {} ms depois de a voz começar",
        inicio.elapsed().as_millis()
    );
    let oferta = assinatura.oferta.expect("a nuvem não mandou oferta");
    let resposta = rb.responder(&oferta).await.unwrap();
    api.renegociar(&sessao_b, &resposta).await;
    let mid_em_b = assinatura.mids[0].1.clone();
    let mut chegaram = 0_u32;
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(evento) = b.receber().await {
            if let EventoDaNuvem::Quadro { mid, bytes, .. } = evento {
                if mid == mid_em_b && ler_voz(&bytes).is_some() {
                    chegaram += 1;
                }
            }
        }
    })
    .await;
    println!("- em 3 s, {chegaram} pacotes de voz chegaram inteiros a quem assina (150 saíram)");
    let fechou = api.fechar_a_forca(&sessao_a, &[mid]).await;
    println!("- `tracks/close` da voz na sessão de quem publica: {fechou}");
    falar.abort();
    drop((a, b));
    api.encerrar().await;
}

/// Roda as conferências e imprime o que a Cloudflare devolveu. Nunca imprime
/// o segredo nem endereços.
async fn conferir_api(api: &Arc<sfu::Api>) {
    println!("## 1. Segredo errado\n");
    let (estado, corpo) = api.com_segredo_errado().await;
    println!("`POST sessions/new` com um segredo errado: HTTP {estado}, corpo `{corpo}`\n");

    println!("## 2. Publicar e assinar (as respostas da Cloudflare)\n");
    let mut montado = montar_na_nuvem(
        api,
        0.0,
        1,
        Pontas {
            transmissor: Arc::default(),
            espectador: Arc::default(),
            teto_rtx: None,
            ritmo_kbps: None,
        },
    )
    .await;
    let p = montado.publicado.take().expect("publicado");
    println!(
        "A resposta à publicação (o str0m aceitou):\n\n```\n{}\n```\n",
        forma_do_sdp(&p.resposta).join("\n")
    );
    let (sessao_t, nome_v, nome_a) = (p.sessao.clone(), p.nome_v.clone(), p.nome_a.clone());
    let de = [
        (sessao_t.clone(), nome_v.clone()),
        (sessao_t.clone(), nome_a.clone()),
    ];
    let descartavel = api.nova_sessao().await;
    match api.tentar_assinar(&descartavel, &de).await {
        Ok(_) => println!("Assinar antes de quem publica ligar: aceito.\n"),
        Err(erros) => println!("Assinar antes de quem publica ligar: recusado, `{erros:?}`\n"),
    }
    tokio::time::timeout(Duration::from_secs(15), montado.ligados.recv())
        .await
        .expect("quem transmite não ligou em 15 s");
    let painel = Arc::new(Painel::default());
    let transmissao = tokio::spawn(transmitir(
        montado.transmissor.0,
        montado.transmissor.1,
        Forma::Claro,
        Carga {
            delta: 4 * 1024,
            chave: 16 * 1024,
        },
        None,
        Arc::clone(&painel),
    ));
    painel.transmitir.store(true, Ordering::Release);
    let antes = Instant::now();
    let (sessao_e, remotas) = assinar_com_espera(api, &de).await;
    println!(
        "Depois de quem publica ligar e mandar: aceito em {} ms.\n",
        antes.elapsed().as_millis()
    );
    let oferta = remotas.oferta.clone().expect("a oferta para assinar");
    println!(
        "A oferta para assinar:\n\n```\n{}\n```\n",
        forma_do_sdp(&oferta).join("\n")
    );
    let mut espectador = configuracao().build(Instant::now());
    let (s_e, e) = socket_em(p.ip).await;
    espectador.add_local_candidate(Candidate::host(e, "udp").unwrap());
    let resposta = espectador
        .sdp_api()
        .accept_offer(str0m::change::SdpOffer::from_sdp_string(&oferta).unwrap())
        .map(|r| r.to_sdp_string());
    println!("O str0m aceita a oferta: {}\n", resposta.is_ok());
    let resposta = resposta.expect("o str0m recusou a oferta");
    api.renegociar(&sessao_e, &resposta).await;
    let (pedidos_e, mut avisos_e) = ligar(Ponta {
        rtc: espectador,
        socket: s_e,
        local: e,
        perda: Perda::nova(0.0, 2),
        tipos: HashMap::new(),
        contagem: Arc::default(),
        teto_rtx: None,
        ritmo: None,
    });
    let mut chegou = 0_u32;
    let ate = tokio::time::Instant::now() + Duration::from_secs(15);
    let mut ligou = false;
    while chegou < 20 {
        match tokio::time::timeout_at(ate, avisos_e.recv()).await {
            Ok(Some(Aviso::Ligou)) => ligou = true,
            Ok(Some(Aviso::Midia { .. })) => chegou += 1,
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    println!("Quem assiste ligou: {ligou}; mídias recebidas: {chegou}\n");

    println!("## 3. Todas as mídias de quem assiste paradas, e assinar de novo\n");
    let mids: Vec<String> = remotas.mids.iter().map(|(_, m)| m.clone()).collect();
    let fechou = api.fechar_a_forca(&sessao_e, &mids).await;
    println!(
        "`tracks/close` (force) das {} faixas de quem assiste: `{fechou}`\n",
        mids.len()
    );
    let estado = api.estado(&sessao_e).await;
    println!("`GET` da sessão depois: `{estado}`\n");
    let de_novo = api
        .assinar(&sessao_e, &[(sessao_t.clone(), nome_v), (sessao_t, nome_a)])
        .await;
    match de_novo.oferta {
        Some(oferta) => {
            println!(
                "A oferta nova:\n\n```\n{}\n```\n",
                forma_do_sdp(&oferta).join("\n")
            );
            let (tx, rx) = tokio::sync::oneshot::channel();
            pedidos_e
                .send(Pedido::AceitarOferta {
                    oferta: candidatos_para_o_str0m(&oferta),
                    resposta: tx,
                })
                .ok();
            let aceita = rx.await.expect("a ponta de quem assiste");
            println!(
                "O str0m aceita a oferta nova: {}\n",
                aceita
                    .as_ref()
                    .map_or_else(|e| format!("não, `{e}`"), |_| "sim".to_owned())
            );
            if let Ok(r) = aceita {
                api.renegociar(&sessao_e, &r).await;
                let mut chegou = 0_u32;
                let ate = tokio::time::Instant::now() + Duration::from_secs(10);
                while chegou < 20 {
                    match tokio::time::timeout_at(ate, avisos_e.recv()).await {
                        Ok(Some(Aviso::Midia { .. })) => chegou += 1,
                        Ok(Some(_)) => {}
                        Ok(None) | Err(_) => break,
                    }
                }
                println!("Mídias recebidas depois de assinar de novo: {chegou}\n");
            }
        }
        None => println!("Sem oferta nova (requiresImmediateRenegotiation falso).\n"),
    }
    transmissao.abort();
    api.encerrar().await;
}

// ---- o relatório -------------------------------------------------------------------------

fn uma_casa(v: f64) -> String {
    if v.is_nan() {
        "—".to_owned()
    } else {
        format!("{v:.1}").replace('.', ",")
    }
}

fn linha(caminho: &str, correcoes: &str, forma: Forma, perda: f64, m: &Medida) -> String {
    format!(
        "| {caminho} | {correcoes} | {} | {} | {}/{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} → {} | {} | {} |",
        nome_da_forma(forma),
        uma_casa(perda * 100.0) + "%",
        m.exibidos,
        m.gerados,
        m.indecifraveis,
        uma_casa(Medida::mediana(&m.latencias_ms)),
        uma_casa(percentil(&m.latencias_ms, 0.95)),
        m.travadas,
        uma_casa(m.congelado_ms),
        uma_casa(m.voz_perdida() * 100.0) + "%",
        uma_casa(Medida::mediana(&m.voz_latencias_ms)),
        uma_casa(percentil(&m.voz_latencias_ms, 0.95)),
        m.chaves,
        m.pedidos,
        m.pedidos_recebidos,
        m.kbps_saida.round(),
        m.kbps_chegada.round(),
    )
}

const CABECALHO_DA_TABELA: &str = "| caminho | correções | forma | perda | exibidos/gerados | indecifráveis | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | voz perdida | voz mediana (ms) | voz p95 (ms) | chaves | pedidos → chegaram | kbps de quem transmite | kbps de quem assiste |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|";

/// As rodadas de uma célula somadas: as latências de todas juntas, o resto
/// somado, e a banda pela média.
fn juntar(ms: &[Medida]) -> Medida {
    let n = ms.len().max(1) as f64;
    Medida {
        gerados: ms.iter().map(|m| m.gerados).sum(),
        entregues: ms.iter().map(|m| m.entregues).sum(),
        exibidos: ms.iter().map(|m| m.exibidos).sum(),
        indecifraveis: ms.iter().map(|m| m.indecifraveis).sum(),
        quebras: ms.iter().map(|m| m.quebras).sum(),
        pedidos: ms.iter().map(|m| m.pedidos).sum(),
        latencias_ms: ms
            .iter()
            .flat_map(|m| m.latencias_ms.iter().copied())
            .collect(),
        congelado_ms: ms.iter().map(|m| m.congelado_ms).sum(),
        travadas: ms.iter().map(|m| m.travadas).sum(),
        voz_enviada: ms.iter().map(|m| m.voz_enviada).sum(),
        voz_latencias_ms: ms
            .iter()
            .flat_map(|m| m.voz_latencias_ms.iter().copied())
            .collect(),
        voz_indecifravel: ms.iter().map(|m| m.voz_indecifravel).sum(),
        chaves: ms.iter().map(|m| m.chaves).sum(),
        pedidos_recebidos: ms.iter().map(|m| m.pedidos_recebidos).sum(),
        pedidos_pelo_controle: ms.iter().map(|m| m.pedidos_pelo_controle).sum(),
        kbps_saida: ms.iter().map(|m| m.kbps_saida).sum::<f64>() / n,
        kbps_chegada: ms.iter().map(|m| m.kbps_chegada).sum::<f64>() / n,
    }
}

struct Argumentos {
    caminhos: Vec<String>,
    formas: Vec<Forma>,
    perdas: Vec<f64>,
    /// As correções de cada célula, como `Correcoes::ler` as lê.
    correcoes: Vec<String>,
    rodadas: u32,
    sfu_url: Option<String>,
    conferir_api: bool,
    conferir_abertura: bool,
    servir_sfu_de_teste: bool,
    op: Opcoes,
}

fn argumentos() -> Argumentos {
    let mut a = Argumentos {
        caminhos: vec!["hoje".into(), "teste".into(), "nuvem".into()],
        formas: vec![Forma::Claro, Forma::Inteiro, Forma::Nal { claro: 1 }],
        perdas: vec![0.0, 0.03],
        correcoes: vec!["nada".into()],
        rodadas: 3,
        sfu_url: None,
        conferir_api: false,
        conferir_abertura: false,
        servir_sfu_de_teste: false,
        op: Opcoes {
            aquecimento: Duration::from_secs(3),
            janela: Duration::from_secs(20),
            carga: Carga {
                delta: 20 * 1024,
                chave: 120 * 1024,
            },
            semente: 20_261_202,
            correcoes: Correcoes::default(),
            ida_do_controle: Duration::from_millis(25),
            teto_rtx: TetoDeRtx::Razao(0.5),
            chave_a_cada: Duration::from_secs(2),
            // A carga é de ≈ 4,9 Mbit/s; o produto põe o vídeo a 60% do
            // caminho estimado e ritma a 1,1 × a estimativa: ≈ 1,8 × a carga.
            ritmo_kbps: 9_000,
        },
    };
    let lista: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < lista.len() {
        let valor = || lista.get(i + 1).cloned().expect("falta o valor");
        match lista[i].as_str() {
            "--caminhos" => a.caminhos = valor().split(',').map(str::to_owned).collect(),
            "--formas" => {
                a.formas = valor()
                    .split(',')
                    .map(|f| match f {
                        "claro" => Forma::Claro,
                        "inteiro" => Forma::Inteiro,
                        "n3" => Forma::DaN3,
                        nal if nal.starts_with("nal") => Forma::Nal {
                            claro: nal.trim_start_matches("nal").parse().unwrap_or(1),
                        },
                        outra => panic!("forma desconhecida: {outra}"),
                    })
                    .collect();
            }
            "--perdas" => a.perdas = valor().split(',').map(|p| p.parse().unwrap()).collect(),
            "--rodadas" => a.rodadas = valor().parse().unwrap(),
            "--segundos" => a.op.janela = Duration::from_secs(valor().parse().unwrap()),
            "--delta-kib" => a.op.carga.delta = valor().parse::<usize>().unwrap() * 1024,
            "--chave-kib" => a.op.carga.chave = valor().parse::<usize>().unwrap() * 1024,
            "--semente" => a.op.semente = valor().parse().unwrap(),
            "--correcoes" => a.correcoes = valor().split(',').map(str::to_owned).collect(),
            "--controle-ms" => {
                a.op.ida_do_controle = Duration::from_millis(valor().parse().unwrap());
            }
            "--teto-rtx" => {
                a.op.teto_rtx = match valor().as_str() {
                    "sem" => TetoDeRtx::Nenhum,
                    r => TetoDeRtx::Razao(r.parse().unwrap()),
                };
            }
            "--ritmo-kbps" => a.op.ritmo_kbps = valor().parse().unwrap(),
            "--chave-a-cada-ms" => {
                a.op.chave_a_cada = Duration::from_millis(valor().parse().unwrap());
            }
            "--sfu-url" => a.sfu_url = Some(valor()),
            "--servir-sfu-de-teste" => {
                a.servir_sfu_de_teste = true;
                i += 1;
                continue;
            }
            "--conferir-api" => {
                a.conferir_api = true;
                i += 1;
                continue;
            }
            "--conferir-abertura" => {
                a.conferir_abertura = true;
                i += 1;
                continue;
            }
            outro => panic!("argumento desconhecido: {outro}"),
        }
        i += 2;
    }
    a
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    if std::env::var_os("RUST_LOG").is_some() {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .init();
    }
    let a = argumentos();
    let da_cloudflare = || {
        let app = std::env::var("SEELE_CF_SFU_APP_ID").ok()?;
        let segredo = std::env::var("SEELE_CF_SFU_SEGREDO").ok()?;
        let base = a.sfu_url.as_deref().unwrap_or(sfu::BASE_DA_CLOUDFLARE);
        eprintln!("nuvem: {base}");
        Some(Arc::new(sfu::Api::nova(base, app, segredo)))
    };
    if a.servir_sfu_de_teste {
        // Para a bancada do navegador (`prova-da-nuvem.cjs --sfu-de-teste`):
        // uma linha JSON com a base, o app e o segredo (sorteados, deste
        // processo), e o SFU fica de pé até a entrada padrão fechar.
        let teste = seele_enlace::teste::sfu::SfuDeTeste::subir().await;
        println!(
            "{}",
            serde_json::json!({ "url": teste.url(), "app": teste.app_id(), "segredo": teste.segredo() })
        );
        let mut entrada = tokio::io::stdin();
        let mut lixo = [0_u8; 64];
        while tokio::io::AsyncReadExt::read(&mut entrada, &mut lixo)
            .await
            .unwrap_or(0)
            > 0
        {}
        eprintln!("SFU de teste: {} bytes entregues", teste.bytes_entregues());
        return;
    }
    if a.conferir_abertura {
        let api = match da_cloudflare() {
            Some(api) => api,
            None => {
                // Sem credencial: contra o SFU de teste fiel (N8), para provar
                // o roteiro antes de gastar a Cloudflare.
                let teste = seele_enlace::teste::sfu::SfuDeTeste::subir().await;
                let api = Arc::new(sfu::Api::nova(
                    &teste.url(),
                    teste.app_id().to_owned(),
                    teste.segredo().to_owned(),
                ));
                conferir_abertura(&api).await;
                drop(teste);
                return;
            }
        };
        conferir_abertura(&api).await;
        return;
    }
    if a.conferir_api {
        let api =
            da_cloudflare().expect("sem SEELE_CF_SFU_APP_ID e SEELE_CF_SFU_SEGREDO no ambiente");
        conferir_api(&api).await;
        return;
    }
    let mut caminhos = Vec::new();
    // O SFU de teste vive até o fim da medida.
    let mut sfus_de_teste = Vec::new();
    for c in &a.caminhos {
        match c.as_str() {
            "hoje" => caminhos.push(Caminho::Hoje),
            "teste" => {
                let teste = seele_enlace::teste::sfu::SfuDeTeste::subir().await;
                let api = sfu::Api::nova(&teste.url(), teste.app_id().to_owned(), teste.segredo().to_owned());
                caminhos.push(Caminho::Nuvem(Arc::new(api), "SFU de teste (N2)"));
                sfus_de_teste.push(teste);
            }
            "nuvem" => match da_cloudflare() {
                Some(api) => caminhos.push(Caminho::Nuvem(api, "nuvem (Cloudflare)")),
                None => eprintln!(
                    "nuvem: sem SEELE_CF_SFU_APP_ID e SEELE_CF_SFU_SEGREDO no ambiente; fica de fora"
                ),
            },
            outro => panic!("caminho desconhecido: {outro}"),
        }
    }
    println!(
        "carga: vídeo {} quadros/s, delta {} KiB, chave {} KiB; voz {} bytes a cada {} ms; janela {} s depois de {} s; {} rodada(s)\n",
        QUADROS_POR_SEGUNDO,
        a.op.carga.delta / 1024,
        a.op.carga.chave / 1024,
        VOZ,
        VOZ_A_CADA.as_millis(),
        a.op.janela.as_secs(),
        a.op.aquecimento.as_secs(),
        a.rodadas,
    );
    println!("{CABECALHO_DA_TABELA}");
    let correcoes: Vec<Correcoes> = a
        .correcoes
        .iter()
        .map(|c| Correcoes::ler(c, &a.op))
        .collect();
    if a.correcoes.iter().any(|c| c != "nada") {
        println!(
            "correções: canal de controle com {} ms por salto; teto de RTX {:?}; chave periódica a cada {} ms; ritmo {} kbit/s\n",
            a.op.ida_do_controle.as_millis(),
            a.op.teto_rtx,
            a.op.chave_a_cada.as_millis(),
            a.op.ritmo_kbps,
        );
    }
    // As células na ordem em que rodaram, e as rodadas de cada uma.
    let mut resumo: Vec<(String, String, Forma, f64, Vec<Medida>)> = Vec::new();
    for rodada in 0..a.rodadas {
        for perda in &a.perdas {
            for forma in &a.formas {
                for correcao in &correcoes {
                    for caminho in &caminhos {
                        let op = Opcoes {
                            semente: a.op.semente + u64::from(rodada),
                            correcoes: *correcao,
                            ..a.op
                        };
                        let m = medir(caminho, *forma, *perda, op).await;
                        let nome = correcao.nome();
                        println!("{}", linha(caminho.nome(), &nome, *forma, *perda, &m));
                        eprintln!(
                            "    entregues {}, quebras {}, pedidos {} (chegaram {}, pelo controle {}), chaves {}",
                            m.entregues, m.quebras, m.pedidos, m.pedidos_recebidos, m.pedidos_pelo_controle, m.chaves
                        );
                        let mesma = |c: &&mut (String, String, Forma, f64, Vec<Medida>)| {
                            c.0 == caminho.nome() && c.1 == nome && c.2 == *forma && c.3 == *perda
                        };
                        match resumo.iter_mut().find(mesma) {
                            Some(celula) => celula.4.push(m),
                            None => resumo.push((
                                caminho.nome().to_owned(),
                                nome,
                                *forma,
                                *perda,
                                vec![m],
                            )),
                        }
                    }
                }
            }
        }
    }
    if a.rodadas > 1 {
        println!(
            "\nAs rodadas juntas (latências de todas as rodadas; travadas, congelado, chaves e pedidos somados; banda pela média):\n"
        );
        println!("{CABECALHO_DA_TABELA}");
        for (caminho, nome, forma, perda, ms) in &resumo {
            println!("{}", linha(caminho, nome, *forma, *perda, &juntar(ms)));
        }
    }
}
