//! **A última imagem da captura, para o pedido de chave com a janela parada.**
//!
//! A captura só entrega quadro quando a tela muda (`FonteDeQuadros`, «`None`
//! não é morte»). Um pedido de chave — quem entrou depois, quem perdeu a
//! referência — fica guardado em `pedido_de_chave` até um quadro novo chegar,
//! e com a janela parada ele não chega: quem assistia via um quadro só, ou
//! preto, até alguém mexer na janela.
//!
//! Esta fonte embrulha a da captura e guarda a última imagem que ela entregou.
//! Quando há chave pedida e a captura está quieta há [`ESPERA_PELA_IMAGEM_NOVA`],
//! a bomba pede ([`FonteComMemoria::repetir_se_parada`]) e o próximo `tomar`
//! devolve essa mesma imagem: o codificador a refaz como chave. É a imagem que
//! já está na tela de quem compartilha, da mesma sessão e da mesma fonte.
//!
//! # Até onde ela vive
//!
//! - Mora **dentro** da fonte, e a bomba larga a fonte ao parar, ao trocar de
//!   degrau ou de escolha (fonte nova, memória nova), quando o sinal para o
//!   vídeo, e quando a thread acaba — inclusive pela queda da captura.
//! - Quando a captura diz que acabou (janela fechada, permissão perdida), a
//!   memória é apagada na hora, antes de a bomba cair.
//! - Nunca vai a disco nem a registro: o `Debug` daqui mostra só as medidas.
//!
//! # O custo
//!
//! Uma cópia dos três planos por quadro novo, para buffers reaproveitados: 3,1 MB
//! em 1080p, 1,4 MB em 720p, sem alocação depois do primeiro quadro. É uma
//! fração do que o próprio codificador lê do mesmo quadro.

use std::cell::RefCell;
use std::fmt;
use std::time::{Duration, Instant};

use seele_video::codec::QuadroI420;

use crate::video::FonteDeQuadros;

/// Quanto tempo sem imagem nova até a última ser repetida para uma chave.
///
/// Uma fonte que mexe entrega em 33 ms a 30 quadros; 200 ms sem nada é janela
/// parada. Também é o intervalo mínimo entre duas repetições quando a chave
/// pedida não saiu (o controle de taxa pulou o quadro, ou o codificador do
/// sistema ainda não devolveu). As chaves que saem são limitadas antes, na
/// bomba: uma por segundo por fluxo (`ENTRE_CHAVES`).
const ESPERA_PELA_IMAGEM_NOVA: Duration = Duration::from_millis(200);

/// A última imagem entregue, em buffers que se reaproveitam.
#[derive(Default)]
struct Memoria {
    /// `Some` quando há imagem guardada.
    medidas: Option<(usize, usize)>,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    /// A última vez que um quadro saiu daqui, novo ou repetido.
    entregue: Option<Instant>,
    /// O próximo `tomar` sem quadro novo devolve a imagem guardada.
    repetir: bool,
}

impl Memoria {
    fn guardar(&mut self, quadro: &QuadroI420) {
        for (destino, origem) in [
            (&mut self.y, quadro.luma()),
            (&mut self.u, quadro.croma_u()),
            (&mut self.v, quadro.croma_v()),
        ] {
            destino.clear();
            destino.extend_from_slice(origem);
        }
        self.medidas = Some((quadro.largura(), quadro.altura()));
    }

    fn copia(&self) -> Option<QuadroI420> {
        let (largura, altura) = self.medidas?;
        QuadroI420::novo(
            largura,
            altura,
            self.y.clone(),
            self.u.clone(),
            self.v.clone(),
        )
        .ok()
    }

    /// Larga a imagem. Os buffers vão junto, e não só o marcador.
    fn apagar(&mut self) {
        *self = Self::default();
    }
}

/// A fonte da captura com a última imagem guardada. Ver o módulo.
pub(super) struct FonteComMemoria<F> {
    fonte: F,
    memoria: RefCell<Memoria>,
}

impl<F> FonteComMemoria<F> {
    pub(super) fn nova(fonte: F) -> Self {
        Self {
            fonte,
            memoria: RefCell::new(Memoria::default()),
        }
    }

    /// Arma a repetição se há imagem guardada e nada saiu há
    /// [`ESPERA_PELA_IMAGEM_NOVA`]. Devolve se armou. Uma armação vale para um
    /// `tomar` só, e a repetição conta como entrega: a próxima só depois de
    /// outra espera inteira.
    pub(super) fn repetir_se_parada(&self, agora: Instant) -> bool {
        let mut memoria = self.memoria.borrow_mut();
        let quieta = memoria
            .entregue
            .is_some_and(|antes| agora.saturating_duration_since(antes) >= ESPERA_PELA_IMAGEM_NOVA);
        memoria.repetir = memoria.medidas.is_some() && quieta;
        memoria.repetir
    }
}

impl<F: FonteDeQuadros> FonteDeQuadros for FonteComMemoria<F> {
    fn tomar(&self) -> Option<QuadroI420> {
        let nova = self.fonte.tomar();
        let mut memoria = self.memoria.borrow_mut();
        // Janela fechada ou permissão perdida: a imagem sai daqui agora, e
        // não quando a bomba terminar de cair.
        if self.fonte.acabou().is_some() {
            memoria.apagar();
            return nova;
        }
        match nova {
            Some(quadro) => {
                memoria.guardar(&quadro);
                memoria.repetir = false;
                memoria.entregue = Some(Instant::now());
                Some(quadro)
            }
            None if std::mem::take(&mut memoria.repetir) => {
                let repetida = memoria.copia();
                if repetida.is_some() {
                    memoria.entregue = Some(Instant::now());
                }
                repetida
            }
            None => None,
        }
    }

    fn tomar_som(&self) -> Vec<f32> {
        self.fonte.tomar_som()
    }

    fn acabou(&self) -> Option<String> {
        self.fonte.acabou()
    }
}

/// Só as medidas: a imagem nunca vai a registro.
impl<F> fmt::Debug for FonteComMemoria<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let medidas = self.memoria.try_borrow().ok().and_then(|m| m.medidas);
        f.debug_struct("FonteComMemoria")
            .field("guardada", &medidas)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::cell::Cell;

    /// Entrega os quadros da lista, um por `tomar`, e depois nada.
    struct Lista {
        quadros: RefCell<Vec<QuadroI420>>,
        acabou: Cell<bool>,
    }

    impl FonteDeQuadros for Lista {
        fn tomar(&self) -> Option<QuadroI420> {
            let mut q = self.quadros.borrow_mut();
            (!q.is_empty()).then(|| q.remove(0))
        }
        fn acabou(&self) -> Option<String> {
            self.acabou.get().then(|| "a janela fechou".to_owned())
        }
    }

    fn imagem(marca: u8) -> QuadroI420 {
        QuadroI420::novo(4, 2, vec![marca; 8], vec![marca; 2], vec![marca; 2]).unwrap()
    }

    fn fonte(quadros: Vec<QuadroI420>) -> FonteComMemoria<Lista> {
        FonteComMemoria::nova(Lista {
            quadros: RefCell::new(quadros),
            acabou: Cell::new(false),
        })
    }

    #[test]
    fn com_a_janela_parada_a_ultima_imagem_volta_uma_vez_quando_pedida() {
        let f = fonte(vec![imagem(1), imagem(2)]);
        assert_eq!(f.tomar(), Some(imagem(1)));
        assert_eq!(f.tomar(), Some(imagem(2)));
        assert_eq!(f.tomar(), None, "sem pedido, quieta continua quieta");
        let depois = Instant::now() + ESPERA_PELA_IMAGEM_NOVA;
        assert!(f.repetir_se_parada(depois));
        assert_eq!(
            f.tomar(),
            Some(imagem(2)),
            "a repetida é a última, não a primeira"
        );
        assert_eq!(f.tomar(), None, "uma armação vale um quadro só");
    }

    /// A repetição renova a espera: um pedido atrás do outro com a janela
    /// parada não vira uma chave por tique.
    #[test]
    fn depois_de_repetir_so_repete_de_novo_apos_outra_espera() {
        // Relógio de verdade: a entrega é marcada com `Instant::now()`.
        let espera = ESPERA_PELA_IMAGEM_NOVA + Duration::from_millis(20);
        let f = fonte(vec![imagem(1)]);
        f.tomar();
        std::thread::sleep(espera);
        assert!(f.repetir_se_parada(Instant::now()));
        assert_eq!(f.tomar(), Some(imagem(1)));
        assert!(
            !f.repetir_se_parada(Instant::now()),
            "repetiu de novo sem esperar: a janela parada vira uma chave por tique"
        );
        assert_eq!(f.tomar(), None);
        std::thread::sleep(espera);
        assert!(f.repetir_se_parada(Instant::now()));
    }

    #[test]
    fn antes_da_espera_nao_repete() {
        let f = fonte(vec![imagem(1)]);
        f.tomar();
        assert!(!f.repetir_se_parada(Instant::now()));
        assert_eq!(f.tomar(), None);
    }

    #[test]
    fn sem_imagem_guardada_nao_repete() {
        let f = fonte(vec![]);
        assert_eq!(f.tomar(), None);
        let depois = Instant::now() + Duration::from_secs(5);
        assert!(!f.repetir_se_parada(depois));
        assert_eq!(f.tomar(), None);
    }

    #[test]
    fn a_janela_que_fecha_apaga_a_imagem_na_hora() {
        let f = fonte(vec![imagem(9)]);
        f.tomar();
        f.fonte.acabou.set(true);
        let depois = Instant::now() + ESPERA_PELA_IMAGEM_NOVA;
        f.repetir_se_parada(depois);
        assert_eq!(f.tomar(), None, "repetiu a imagem de uma janela que fechou");
        assert!(f.memoria.borrow().medidas.is_none());
        assert!(
            f.memoria.borrow().y.is_empty(),
            "os pixels ficaram na memória"
        );
    }

    #[test]
    fn o_debug_nao_leva_pixel() {
        let f = fonte(vec![imagem(0xAB)]);
        f.tomar();
        let texto = format!("{f:?}");
        assert!(texto.contains("(4, 2)"), "{texto}");
        assert!(!texto.contains("171"), "{texto}");
    }
}
