//! **A cifra do grupo na página** (N7 do plano «a voz e a tela pela nuvem»):
//! o [`Cifrador`] e o [`Decifrador`] de `seele_proto::cifra_de_midia`, atrás
//! de alças, para o worker da `RTCRtpScriptTransform` (`nuvem-cifra-worker.js`).
//!
//! O worker tem a própria instância do `.wasm` (o `seele_web_cifra.wasm`,
//! que só ele baixa, e só quando a nuvem liga), e por ela passa cada quadro
//! codificado que sai para a nuvem (cifrado) e cada um que chega dela
//! (decifrado). O JavaScript só move bytes: a chave, o remetente, o que fica
//! em claro no H.264 e a janela contra repetição moram aqui.
//!
//! # A troca de época
//!
//! Quem hospeda manda a chave nova a todos no mesmo instante
//! (`ServerMessage::ChaveDoGrupo`), e **nunca repete um remetente**, em época
//! nenhuma (contrato da N5). Então, ao chegar uma chave mais nova, cada
//! cifrador vivo recomeça com ela e o **mesmo** remetente (o contador volta a
//! zero sob a chave nova, sem colisão), e o decifrador passa a aceitar a nova
//! e a anterior.
//!
//! [`Cifrador`]: seele_proto::cifra_de_midia::Cifrador
//! [`Decifrador`]: seele_proto::cifra_de_midia::Decifrador

use std::collections::BTreeMap;

use seele_proto::cifra_de_midia::{ChaveDaEpoca, Cifrador, Decifrador, ErroDeCifra};
use seele_proto::nuvem::TipoDeFaixa;

/// Por que a cifra da página não deu conta de um quadro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDaNuvem {
    /// Nenhuma chave chegou ainda: nada se cifra sem ela.
    SemChave,
    /// A alça não é de um cifrador vivo.
    SemCifrador,
    /// O código do tipo de faixa não é um dos quatro.
    TipoDesconhecido,
    /// O que a cifra recusou.
    Cifra(ErroDeCifra),
}

impl core::fmt::Display for ErroDaNuvem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SemChave => f.write_str("sem chave do grupo"),
            Self::SemCifrador => f.write_str("sem cifrador nesta alça"),
            Self::TipoDesconhecido => f.write_str("tipo de faixa desconhecido"),
            Self::Cifra(erro) => write!(f, "{erro:?}"),
        }
    }
}

/// O tipo de faixa pelo número que atravessa a fronteira: 0 voz, 1 tela,
/// 2 câmera, 3 som da tela (a ordem do fio de `TipoDeFaixa`).
#[must_use]
pub const fn tipo_de(codigo: u32) -> Option<TipoDeFaixa> {
    match codigo {
        0 => Some(TipoDeFaixa::Voz),
        1 => Some(TipoDeFaixa::Tela),
        2 => Some(TipoDeFaixa::Camera),
        3 => Some(TipoDeFaixa::SomDaTela),
        _ => None,
    }
}

/// Um cifrador vivo: o de agora, o remetente que quem hospeda deu à faixa e o
/// que ela leva.
struct Vivo {
    cifrador: Cifrador,
    remetente: u32,
    tipo: TipoDeFaixa,
}

/// As chaves, os cifradores das faixas que esta página publica e o
/// decifrador das que ela assina. Um por instância do `.wasm` do worker.
#[derive(Default)]
pub struct CifraDaPagina {
    atual: Option<ChaveDaEpoca>,
    decifrador: Decifrador,
    cifradores: BTreeMap<u32, Vivo>,
    ultima_alca: u32,
}

impl core::fmt::Debug for CifraDaPagina {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CifraDaPagina")
            .field("epoca", &self.epoca())
            .field("cifradores", &self.cifradores.len())
            .finish_non_exhaustive()
    }
}

impl CifraDaPagina {
    /// Sem chave e sem cifrador.
    #[must_use]
    pub fn nova() -> Self {
        Self::default()
    }

    /// A época da chave mais nova que chegou.
    #[must_use]
    pub fn epoca(&self) -> Option<u32> {
        self.atual.as_ref().map(|chave| chave.para_o_fio().0)
    }

    /// Chegou a chave de uma época. Uma mais nova que a atual vira a atual,
    /// e os cifradores vivos recomeçam com ela e o mesmo remetente; uma que
    /// não é mais nova não muda nada.
    pub fn chave(&mut self, epoca: u32, chave: [u8; 32]) {
        let nova = ChaveDaEpoca::de_bytes(epoca, chave);
        if self.epoca().is_some_and(|atual| atual >= epoca) {
            return;
        }
        self.decifrador.trocar_chave(&nova);
        for vivo in self.cifradores.values_mut() {
            vivo.cifrador = Cifrador::novo(&nova, vivo.remetente);
        }
        self.atual = Some(nova);
    }

    /// Um cifrador para uma faixa publicada, com o remetente que quem
    /// hospeda deu a ela (`NuvemPublicada`): a alça dele.
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::SemChave`] antes da primeira chave.
    pub fn cifrador(&mut self, remetente: u32, tipo: TipoDeFaixa) -> Result<u32, ErroDaNuvem> {
        let chave = self.atual.as_ref().ok_or(ErroDaNuvem::SemChave)?;
        self.ultima_alca = self.ultima_alca.wrapping_add(1);
        let alca = self.ultima_alca;
        self.cifradores.insert(
            alca,
            Vivo {
                cifrador: Cifrador::novo(chave, remetente),
                remetente,
                tipo,
            },
        );
        Ok(alca)
    }

    /// Esquece um cifrador: a faixa saiu.
    pub fn soltar(&mut self, alca: u32) {
        self.cifradores.remove(&alca);
    }

    /// Cifra um quadro codificado da faixa da alça.
    ///
    /// # Errors
    ///
    /// [`ErroDaNuvem::SemCifrador`], ou o que a cifra recusou.
    pub fn cifrar(&mut self, alca: u32, quadro: &[u8]) -> Result<Vec<u8>, ErroDaNuvem> {
        let vivo = self
            .cifradores
            .get_mut(&alca)
            .ok_or(ErroDaNuvem::SemCifrador)?;
        vivo.cifrador
            .cifrar(vivo.tipo.carga(), quadro)
            .map_err(ErroDaNuvem::Cifra)
    }

    /// Decifra um quadro de uma faixa assinada, com o remetente que veio em
    /// `FaixaAssinada`.
    ///
    /// # Errors
    ///
    /// O que a cifra recusou: curto, época desconhecida, repetido, adulterado.
    pub fn decifrar(
        &mut self,
        tipo: TipoDeFaixa,
        remetente: u32,
        quadro: &[u8],
    ) -> Result<Vec<u8>, ErroDaNuvem> {
        self.decifrador
            .decifrar(tipo.carga(), remetente, quadro)
            .map_err(ErroDaNuvem::Cifra)
    }
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use seele_proto::cifra_de_midia::bytes_em_claro;

    /// Uma fatia IDR do OpenH264, em Annex-B: SPS, PPS e a fatia.
    fn chave_h264() -> Vec<u8> {
        let mut quadro = vec![
            0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80,
        ];
        quadro.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84]);
        quadro.extend((0..300_u32).map(|i| (i * 7 + 3) as u8));
        quadro
    }

    #[test]
    fn sem_chave_nao_ha_cifrador() {
        let mut cifra = CifraDaPagina::nova();
        assert_eq!(
            cifra.cifrador(1, TipoDeFaixa::Voz),
            Err(ErroDaNuvem::SemChave)
        );
        assert_eq!(cifra.cifrar(1, b"x"), Err(ErroDaNuvem::SemCifrador));
    }

    #[test]
    fn ida_e_volta_entre_duas_paginas_na_voz_e_no_video() {
        let mut quem_manda = CifraDaPagina::nova();
        let mut quem_ouve = CifraDaPagina::nova();
        quem_manda.chave(3, [9; 32]);
        quem_ouve.chave(3, [9; 32]);
        let voz = quem_manda.cifrador(10, TipoDeFaixa::Voz).unwrap();
        let tela = quem_manda.cifrador(11, TipoDeFaixa::Tela).unwrap();

        let opus = [0x78_u8, 1, 2, 3, 4, 5, 6, 7, 8];
        let cifrado = quem_manda.cifrar(voz, &opus).unwrap();
        assert_ne!(&cifrado[..opus.len()], &opus[..]);
        assert_eq!(
            quem_ouve.decifrar(TipoDeFaixa::Voz, 10, &cifrado).unwrap(),
            opus
        );

        let quadro = chave_h264();
        let cifrado = quem_manda.cifrar(tela, &quadro).unwrap();
        let claro = bytes_em_claro(seele_proto::cifra_de_midia::Carga::Video, &quadro);
        assert_eq!(
            &cifrado[..claro],
            &quadro[..claro],
            "o claro do H.264 sai igual"
        );
        assert_eq!(
            quem_ouve.decifrar(TipoDeFaixa::Tela, 11, &cifrado).unwrap(),
            quadro
        );
        // Com o remetente de outra faixa, não decifra.
        let outro = quem_manda.cifrar(tela, &quadro).unwrap();
        assert!(quem_ouve.decifrar(TipoDeFaixa::Tela, 10, &outro).is_err());
    }

    /// **A troca de época** (contrato da N5): o cifrador vivo passa à chave
    /// nova com o mesmo remetente; quem ouve decifra a nova e ainda a anterior
    /// (um quadro atrasado da velha), e quem não recebeu a nova não decifra.
    #[test]
    fn a_epoca_nova_troca_os_cifradores_vivos_com_o_mesmo_remetente() {
        let mut quem_manda = CifraDaPagina::nova();
        let mut quem_ouve = CifraDaPagina::nova();
        let mut quem_saiu = CifraDaPagina::nova();
        for pagina in [&mut quem_manda, &mut quem_ouve, &mut quem_saiu] {
            pagina.chave(1, [1; 32]);
        }
        let voz = quem_manda.cifrador(5, TipoDeFaixa::Voz).unwrap();
        let velho = quem_manda.cifrar(voz, b"antes da troca").unwrap();

        quem_manda.chave(2, [2; 32]);
        quem_ouve.chave(2, [2; 32]);
        assert_eq!(quem_manda.epoca(), Some(2));
        let novo = quem_manda.cifrar(voz, b"depois da troca").unwrap();

        assert_eq!(
            quem_ouve.decifrar(TipoDeFaixa::Voz, 5, &novo).unwrap(),
            b"depois da troca"
        );
        assert_eq!(
            quem_ouve.decifrar(TipoDeFaixa::Voz, 5, &velho).unwrap(),
            b"antes da troca"
        );
        assert!(quem_saiu.decifrar(TipoDeFaixa::Voz, 5, &novo).is_err());
        // Uma chave velha que chega atrasada não volta atrás.
        quem_manda.chave(1, [1; 32]);
        assert_eq!(quem_manda.epoca(), Some(2));
    }

    #[test]
    fn o_repetido_e_o_adulterado_sao_recusados_e_o_solto_some() {
        let mut quem_manda = CifraDaPagina::nova();
        let mut quem_ouve = CifraDaPagina::nova();
        quem_manda.chave(7, [4; 32]);
        quem_ouve.chave(7, [4; 32]);
        let voz = quem_manda.cifrador(1, TipoDeFaixa::SomDaTela).unwrap();
        let cifrado = quem_manda.cifrar(voz, b"som").unwrap();
        assert!(quem_ouve
            .decifrar(TipoDeFaixa::SomDaTela, 1, &cifrado)
            .is_ok());
        assert!(quem_ouve
            .decifrar(TipoDeFaixa::SomDaTela, 1, &cifrado)
            .is_err());
        let mut torto = quem_manda.cifrar(voz, b"som").unwrap();
        torto[0] ^= 1;
        assert!(quem_ouve
            .decifrar(TipoDeFaixa::SomDaTela, 1, &torto)
            .is_err());
        quem_manda.soltar(voz);
        assert_eq!(
            quem_manda.cifrar(voz, b"som"),
            Err(ErroDaNuvem::SemCifrador)
        );
    }

    #[test]
    fn os_codigos_dos_tipos_sao_a_ordem_do_fio() {
        assert_eq!(tipo_de(0), Some(TipoDeFaixa::Voz));
        assert_eq!(tipo_de(1), Some(TipoDeFaixa::Tela));
        assert_eq!(tipo_de(2), Some(TipoDeFaixa::Camera));
        assert_eq!(tipo_de(3), Some(TipoDeFaixa::SomDaTela));
        assert_eq!(tipo_de(4), None);
    }
}
