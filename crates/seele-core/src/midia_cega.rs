//! **A voz, a tela e a câmera num servidor cego** (ADR 0076).
//!
//! Vai cifrada exatamente a carga do codec, com o
//! [`Cifrador::novo_cego`] (o rodapé leva o remetente): o Opus cru da voz e
//! do som da tela ([`Carga::Voz`]) e o quadro H.264 em Annex B da tela e da
//! câmera ([`Carga::Video`]). Em claro ficam o cabeçalho de mídia
//! (`seele_proto::media`) e o cabeçalho de quadro da tela (5 bytes).
//!
//! **Um remetente por fonte**, dado pelo servidor (`CegoPedirRemetente` →
//! `CegoRemetente`), de um contador gravado no banco: até ele chegar, o que a
//! fonte produz é largado (nada sai em claro). O cifrador de uma fonte vive o
//! quanto vive esta conexão: o contador dele só sobe, então nenhum nonce se
//! repete mesmo que a transmissão feche e abra de novo; uma conexão nova
//! começa sem nenhum e pede remetentes novos. Na época nova o cifrador vivo
//! troca de chave e **mantém o remetente** (o contrato da N5).
//!
//! Quem recebe decifra com as duas chaves mais novas
//! ([`Decifrador::decifrar_cego`]).
//!
//! **A voz de até 2 bytes segue como num servidor comum.** É o quadro de
//! silêncio do DTX do Opus, que a voz deste app numera e manda nas pausas de
//! quem fala com o portão aberto (`crate::voice`). Até a 2.0.5 ele era largado
//! aqui depois de decifrado, com o número já gasto: o buffer de jitter via uma
//! lacuna de sequência, que é perda (M1.9), e o relato de recepção levava ao
//! servidor uma perda que não houve — o sinal de quem só ouvia caía para 70
//! num caminho limpo (relato de 05/12/2026;
//! `seele-conformance/tests/sinal_num_servidor_cego.rs`). Decodificado, ele é
//! silêncio, como sempre foi num servidor comum.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use seele_proto::cifra_de_midia::{Carga, ChaveDaEpoca, Cifrador, Decifrador, ErroDeCifra};

/// De onde sai uma mídia desta ponta: cada uma tem o seu remetente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fonte {
    /// O microfone.
    Voz,
    /// A imagem da tela.
    Tela,
    /// A câmera.
    Camera,
    /// O som da tela.
    SomDaTela,
}

impl Fonte {
    /// A carga desta fonte.
    #[must_use]
    pub const fn carga(self) -> Carga {
        match self {
            Self::Voz | Self::SomDaTela => Carga::Voz,
            Self::Tela | Self::Camera => Carga::Video,
        }
    }
}

/// O que sai de [`MidiaCega::cifrar`].
#[derive(Debug, PartialEq, Eq)]
pub enum Saida {
    /// O servidor não é cego: vai como veio.
    Claro,
    /// Vai isto.
    Cifrado(Vec<u8>),
    /// Servidor cego, e esta fonte ainda não tem chave ou remetente: não vai.
    Largar,
}

/// Por que [`MidiaCega::cifrar`] largou: [`MidiaCega::falta`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falta {
    /// Esta ponta não tem a chave do grupo: nenhuma fonte sai até ela chegar,
    /// e ela só chega de alguém que a tem e está conectado (ADR 0076).
    Chave,
    /// A chave está aqui, e esta fonte ainda não tem cifrador: o remetente
    /// dela não chegou do servidor (`CegoPedirRemetente` sem
    /// `CegoRemetente`).
    Remetente,
}

/// O que sai de [`MidiaCega::decifrar`].
#[derive(Debug, PartialEq, Eq)]
pub enum Entrada {
    /// O servidor não é cego: veio como está.
    Claro,
    /// Decifrado: vai ao decodificador.
    Decifrado(Vec<u8>),
    /// Não abriu: não vai a lugar nenhum, e isto é por quê.
    Largar(NaoAbriu),
}

/// Por que uma carga que chegou não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NaoAbriu {
    /// Esta ponta não tem a chave do grupo.
    SemChave,
    /// Ela foi cifrada com uma chave que esta ponta não tem: mais nova, ou
    /// velha demais.
    OutraChave,
    /// A chave é a certa, e a conferência não fecha: o que quem mandou conferiu
    /// não foi o que chegou. É a tela de uma versão antiga numa placa NVIDIA
    /// (22/12/2026), que só quem compartilha conserta.
    NaoConfere,
    /// Já tinha chegado.
    Repetida,
}

#[derive(Default)]
struct Estado {
    ligada: bool,
    atual: Option<ChaveDaEpoca>,
    decifrador: Decifrador,
    remetentes: BTreeMap<Fonte, u32>,
    cifradores: BTreeMap<Fonte, Cifrador>,
    esperando: VecDeque<Fonte>,
    a_pedir: usize,
}

/// A cifra da mídia de uma conexão com um servidor cego. Barata de clonar:
/// quem cifra a voz, a tela e quem recebe dividem a mesma.
#[derive(Clone, Default)]
pub struct MidiaCega(Arc<Mutex<Estado>>);

impl std::fmt::Debug for MidiaCega {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("MidiaCega");
        if let Ok(estado) = self.0.lock() {
            d.field("ligada", &estado.ligada)
                .field("epoca", &estado.atual.as_ref().map(|c| c.epoca))
                .field("remetentes", &estado.remetentes);
        }
        d.finish_non_exhaustive()
    }
}

impl MidiaCega {
    /// O servidor é cego (`ligada`) e estas são as chaves de mídia que o
    /// chaveiro tem (as duas mais novas bastam, em qualquer ordem). Uma época
    /// nova troca a chave dos cifradores vivos, mantendo o remetente.
    pub fn chaves(&self, ligada: bool, chaves: &[ChaveDaEpoca]) {
        let Ok(mut estado) = self.0.lock() else {
            return;
        };
        estado.ligada = ligada;
        let Some(nova) = chaves.iter().max_by_key(|c| c.epoca) else {
            return;
        };
        let antes = estado.atual.as_ref().map(|c| c.epoca);
        if antes.is_some_and(|e| e >= nova.epoca) {
            return;
        }
        if antes.is_none() {
            estado.decifrador = Decifrador::com_chaves(chaves);
        } else {
            estado.decifrador.trocar_chave(nova);
        }
        let remetentes: Vec<(Fonte, u32)> =
            estado.remetentes.iter().map(|(f, r)| (*f, *r)).collect();
        for (fonte, remetente) in remetentes {
            estado
                .cifradores
                .insert(fonte, Cifrador::novo_cego(nova, remetente));
        }
        estado.atual = Some(nova.clone());
    }

    /// Se o servidor disse que é cego.
    #[must_use]
    pub fn ligada(&self) -> bool {
        self.0.lock().is_ok_and(|e| e.ligada)
    }

    /// Cifra uma carga de `fonte`. Sem remetente, pede um (sai no próximo
    /// [`Self::pedidos`]) e larga.
    #[must_use]
    pub fn cifrar(&self, fonte: Fonte, quadro: &[u8]) -> Saida {
        let Ok(mut estado) = self.0.lock() else {
            return Saida::Largar;
        };
        if !estado.ligada {
            return Saida::Claro;
        }
        if !estado.remetentes.contains_key(&fonte) {
            if !estado.esperando.contains(&fonte) {
                estado.esperando.push_back(fonte);
                estado.a_pedir += 1;
                // Uma linha por fonte e por conexão, e a resposta logo abaixo:
                // é o que diz onde parou uma mídia que não sai.
                tracing::info!(
                    ?fonte,
                    com_a_chave = estado.atual.is_some(),
                    "servidor cego: pedindo o remetente desta fonte; até ele chegar, nada dela sai"
                );
            }
            return Saida::Largar;
        }
        match estado.cifradores.get_mut(&fonte) {
            Some(cifrador) => cifrador
                .cifrar(fonte.carga(), quadro)
                .map_or(Saida::Largar, Saida::Cifrado),
            None => Saida::Largar,
        }
    }

    /// Decifra uma carga que chegou.
    #[must_use]
    pub fn decifrar(&self, carga: Carga, quadro: &[u8]) -> Entrada {
        let Ok(mut estado) = self.0.lock() else {
            return Entrada::Largar(NaoAbriu::SemChave);
        };
        if !estado.ligada {
            return Entrada::Claro;
        }
        match estado.decifrador.decifrar_cego(carga, quadro) {
            Ok((_, claro)) => Entrada::Decifrado(claro),
            Err(erro) => Entrada::Largar(match erro {
                _ if estado.atual.is_none() => NaoAbriu::SemChave,
                ErroDeCifra::EpocaDesconhecida => NaoAbriu::OutraChave,
                ErroDeCifra::Repetido => NaoAbriu::Repetida,
                _ => NaoAbriu::NaoConfere,
            }),
        }
    }

    /// **Por que [`Self::cifrar`] largou** um quadro. A falta da chave vem
    /// primeiro: sem ela nada sai, e o remetente não adianta.
    #[must_use]
    pub fn falta(&self) -> Falta {
        match self.0.lock() {
            Ok(estado) if estado.atual.is_none() => Falta::Chave,
            _ => Falta::Remetente,
        }
    }

    /// Se esta ponta pode cifrar: num servidor comum, sempre; num cego, só
    /// com a chave de mídia do grupo.
    #[must_use]
    pub fn tem_a_chave(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|estado| !estado.ligada || estado.atual.is_some())
    }

    /// Quantos `CegoPedirRemetente` mandar agora.
    #[must_use]
    pub fn pedidos(&self) -> usize {
        self.0
            .lock()
            .map_or(0, |mut estado| std::mem::take(&mut estado.a_pedir))
    }

    /// Uma conexão nova: os pedidos sem resposta se perderam com a velha, e
    /// saem de novo no próximo [`Self::pedidos`].
    pub fn nova_conexao(&self) {
        if let Ok(mut estado) = self.0.lock() {
            estado.a_pedir = estado.esperando.len();
        }
    }

    /// Chegaram remetentes (`CegoRemetente`), na ordem dos pedidos.
    pub fn remetentes_chegaram(&self, remetentes: &[u32]) {
        let Ok(mut estado) = self.0.lock() else {
            return;
        };
        for &remetente in remetentes {
            let Some(fonte) = estado.esperando.pop_front() else {
                break;
            };
            tracing::info!(?fonte, "servidor cego: o remetente desta fonte chegou");
            estado.remetentes.insert(fonte, remetente);
            if let Some(chave) = estado.atual.clone() {
                estado
                    .cifradores
                    .insert(fonte, Cifrador::novo_cego(&chave, remetente));
            }
        }
    }

    /// **A voz de um datagrama** (cabeçalho de mídia em claro, Opus
    /// cifrado). `None` é largar.
    #[must_use]
    pub fn cifrar_datagrama(&self, datagrama: Vec<u8>) -> Option<Vec<u8>> {
        let corte = seele_proto::media::HEADER_LEN.min(datagrama.len());
        let (cabecalho, carga) = datagrama.split_at(corte);
        match self.cifrar(Fonte::Voz, carga) {
            Saida::Claro => Some(datagrama),
            Saida::Cifrado(cifrado) => {
                let mut fora = Vec::with_capacity(cabecalho.len() + cifrado.len());
                fora.extend_from_slice(cabecalho);
                fora.extend_from_slice(&cifrado);
                Some(fora)
            }
            Saida::Largar => None,
        }
    }

    /// A voz de um datagrama que chegou. `None` é largar.
    #[must_use]
    pub fn decifrar_datagrama(&self, datagrama: Vec<u8>) -> Option<Vec<u8>> {
        let corte = seele_proto::media::HEADER_LEN.min(datagrama.len());
        let (cabecalho, carga) = datagrama.split_at(corte);
        match self.decifrar(Carga::Voz, carga) {
            Entrada::Claro => Some(datagrama),
            Entrada::Decifrado(claro) => {
                let mut fora = Vec::with_capacity(cabecalho.len() + claro.len());
                fora.extend_from_slice(cabecalho);
                fora.extend_from_slice(&claro);
                Some(fora)
            }
            Entrada::Largar(_) => None,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn chave(epoca: u32) -> ChaveDaEpoca {
        ChaveDaEpoca {
            epoca,
            chave: [u8::try_from(epoca).unwrap(); 32],
        }
    }

    #[test]
    fn num_servidor_comum_nada_muda() {
        let midia = MidiaCega::default();
        assert_eq!(midia.cifrar(Fonte::Voz, b"opus"), Saida::Claro);
        assert_eq!(midia.decifrar(Carga::Voz, b"opus"), Entrada::Claro);
        assert_eq!(midia.cifrar_datagrama(vec![1; 20]), Some(vec![1; 20]));
        assert_eq!(midia.pedidos(), 0);
    }

    #[test]
    fn sem_remetente_larga_e_pede_um_por_fonte() {
        let midia = MidiaCega::default();
        midia.chaves(true, &[chave(1)]);
        assert_eq!(midia.cifrar(Fonte::Voz, b"opus"), Saida::Largar);
        assert_eq!(midia.cifrar(Fonte::Voz, b"opus"), Saida::Largar);
        assert_eq!(midia.cifrar(Fonte::Tela, b"h264"), Saida::Largar);
        assert_eq!(midia.pedidos(), 2, "um pedido por fonte, não por quadro");
        assert_eq!(midia.pedidos(), 0);
        midia.remetentes_chegaram(&[7, 8]);
        assert!(matches!(
            midia.cifrar(Fonte::Voz, b"opus"),
            Saida::Cifrado(_)
        ));
    }

    #[test]
    fn a_voz_e_a_tela_passam_e_a_epoca_nova_mantem_o_remetente() {
        let quem_fala = MidiaCega::default();
        let quem_ouve = MidiaCega::default();
        quem_fala.chaves(true, &[chave(1)]);
        quem_ouve.chaves(true, &[chave(1)]);
        let _ = quem_fala.cifrar(Fonte::Voz, b"x");
        let _ = quem_fala.cifrar(Fonte::Tela, b"x");
        assert_eq!(quem_fala.pedidos(), 2);
        quem_fala.remetentes_chegaram(&[40, 41]);

        let mut datagrama = vec![1_u8; seele_proto::media::HEADER_LEN];
        datagrama.extend_from_slice(b"opus de verdade");
        let cifrado = quem_fala.cifrar_datagrama(datagrama.clone()).unwrap();
        assert_eq!(&cifrado[..seele_proto::media::HEADER_LEN], &datagrama[..11]);
        assert!(!cifrado.windows(5).any(|w| w == b"opus "));
        assert_eq!(
            quem_ouve.decifrar_datagrama(cifrado.clone()),
            Some(datagrama)
        );
        assert_eq!(quem_ouve.decifrar_datagrama(cifrado), None, "repetido");

        let Saida::Cifrado(quadro) = quem_fala.cifrar(Fonte::Tela, b"\0\0\0\x01\x65quadro") else {
            panic!()
        };
        assert_eq!(
            quem_ouve.decifrar(Carga::Video, &quadro),
            Entrada::Decifrado(b"\0\0\0\x01\x65quadro".to_vec())
        );

        // A época 2: o mesmo remetente, a chave nova; quem ouve abre as duas.
        quem_fala.chaves(true, &[chave(1), chave(2)]);
        quem_ouve.chaves(true, &[chave(1), chave(2)]);
        let Saida::Cifrado(novo) = quem_fala.cifrar(Fonte::Voz, b"depois") else {
            panic!()
        };
        let mut decifrador = Decifrador::com_chaves(&[chave(2)]);
        assert_eq!(
            decifrador.decifrar_cego(Carga::Voz, &novo).unwrap(),
            (40, b"depois".to_vec())
        );
        assert_eq!(
            quem_ouve.decifrar(Carga::Voz, &novo),
            Entrada::Decifrado(b"depois".to_vec())
        );
        assert_eq!(quem_fala.pedidos(), 0, "a época nova não pede remetente");
    }

    /// O quadro de silêncio do DTX (até 2 bytes) gastou um número de
    /// sequência: largado, ele seria uma lacuna, e lacuna é perda. Chega ao
    /// decodificador como num servidor comum.
    #[test]
    fn a_voz_calada_decifrada_segue_ao_decodificador() {
        let midia = MidiaCega::default();
        midia.chaves(true, &[chave(1)]);
        let _ = midia.cifrar(Fonte::Voz, b"x");
        midia.remetentes_chegaram(&[3]);
        let Saida::Cifrado(calada) = midia.cifrar(Fonte::Voz, &[0xf8, 0xff]) else {
            panic!()
        };
        let ouve = MidiaCega::default();
        ouve.chaves(true, &[chave(1)]);
        assert_eq!(
            ouve.decifrar(Carga::Voz, &calada),
            Entrada::Decifrado(vec![0xf8, 0xff])
        );
    }
}
