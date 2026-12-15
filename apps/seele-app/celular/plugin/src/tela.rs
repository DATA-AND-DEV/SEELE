//! **A tela do celular, do lado do Rust**: a quem entregar o que a captura do
//! Android produz.
//!
//! A captura e o codificador são do sistema (`TelaDoCelular.kt`); os quadros e
//! o som chegam por métodos nativos (`jni_tela.rs`) em threads do Java, a
//! qualquer hora. Este módulo só guarda o ouvinte que o app registrou e passa
//! adiante: não sabe de sessão nem de sala.
#![cfg_attr(
    not(target_os = "android"),
    allow(
        dead_code,
        reason = "quem entrega é o `jni_tela.rs`, que só existe no Android; no Mac, só os testes"
    )
)]

use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

/// Quem recebe a tela: o app, que a põe na transmissão da sala.
pub trait OuvinteDaTela: Send + Sync {
    /// Um quadro H.264 Annex-B. `chave` diz se dá para começar por ele (vem com
    /// SPS e PPS na frente). Devolve quantos quadros estão na fila contando
    /// este, ou `None` se ele foi recusado (o codificador manda o próximo como
    /// chave).
    fn quadro(&self, chave: bool, bytes: Vec<u8>) -> Option<u32>;

    /// Amostras de 16 bits intercaladas do som dos outros apps (nunca deste).
    fn som(&self, amostras: &[i16], taxa: u32, canais: u16);

    /// A captura parou sem o app pedir: o sistema a tirou, a pessoa tocou em
    /// «parar» no aviso do sistema, ou o codificador falhou.
    fn parou(&self, motivo: &str);
}

static OUVINTE: RwLock<Option<Arc<dyn OuvinteDaTela>>> = RwLock::new(None);

/// Registra quem recebe a tela, no lugar do anterior.
pub fn ouvir_a_tela(ouvinte: Arc<dyn OuvinteDaTela>) {
    if let Ok(mut atual) = OUVINTE.write() {
        *atual = Some(ouvinte);
    }
}

fn ouvinte() -> Option<Arc<dyn OuvinteDaTela>> {
    OUVINTE.read().ok().and_then(|atual| atual.clone())
}

pub(crate) fn entregar_quadro(chave: bool, bytes: Vec<u8>) -> Option<u32> {
    ouvinte()?.quadro(chave, bytes)
}

pub(crate) fn entregar_som(amostras: &[i16], taxa: u32, canais: u16) {
    if let Some(ouvinte) = ouvinte() {
        ouvinte.som(amostras, taxa, canais);
    }
}

pub(crate) fn avisar_que_parou(motivo: &str) {
    tracing::info!(motivo, "a captura da tela do celular parou");
    if let Some(ouvinte) = ouvinte() {
        ouvinte.parou(motivo);
    }
}

/// **O que o codificador de hardware deve fazer**: as medidas (pares), a
/// cadência e o teto de banda. Vem da mesma conta da câmera
/// (`seele_ffi::codificacao_da_camera`), com as medidas da tela do celular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodificacaoDaTela {
    /// Largura, em pixels.
    pub largura: u32,
    /// Altura, em pixels.
    pub altura: u32,
    /// Quadros por segundo.
    pub quadros: u32,
    /// Bits por segundo.
    pub bits: u32,
}

#[cfg(test)]
mod testes {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Anotador {
        visto: Mutex<Vec<String>>,
    }

    impl OuvinteDaTela for Anotador {
        fn quadro(&self, chave: bool, bytes: Vec<u8>) -> Option<u32> {
            self.visto
                .lock()
                .unwrap()
                .push(format!("quadro {chave} {}", bytes.len()));
            Some(1)
        }
        fn som(&self, amostras: &[i16], taxa: u32, canais: u16) {
            self.visto
                .lock()
                .unwrap()
                .push(format!("som {} {taxa} {canais}", amostras.len()));
        }
        fn parou(&self, motivo: &str) {
            self.visto.lock().unwrap().push(format!("parou {motivo}"));
        }
    }

    #[test]
    fn o_que_a_captura_entrega_vai_ao_ouvinte_registrado() {
        let anotador = Arc::new(Anotador::default());
        ouvir_a_tela(anotador.clone());
        assert_eq!(entregar_quadro(true, vec![0, 0, 0, 1, 0x67]), Some(1));
        entregar_som(&[1, 2, 3, 4], 48_000, 2);
        avisar_que_parou("sistema");
        assert_eq!(
            *anotador.visto.lock().unwrap(),
            ["quadro true 5", "som 4 48000 2", "parou sistema"]
        );
    }

    #[test]
    fn a_codificacao_vai_ao_kotlin_com_os_nomes_dele() {
        let texto = serde_json::to_string(&CodificacaoDaTela {
            largura: 1280,
            altura: 720,
            quadros: 30,
            bits: 2_500_000,
        })
        .unwrap();
        assert_eq!(
            texto,
            r#"{"largura":1280,"altura":720,"quadros":30,"bits":2500000}"#
        );
    }
}
