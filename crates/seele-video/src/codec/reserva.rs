//! A biblioteca já está carregada quando o sistema assume a tela. Se o
//! transformador falhar durante a transmissão, o mesmo fluxo recomeça em IDR.
use super::{
    nal_e_chave, BibliotecaDeVideo, Cadencia, CodificaVideo, Codificador, ConfigDoCodificador,
    ErroDeVideo, QuadroCodificado, QuadroI420, Resolucao,
};
mod desmonte;
use desmonte::EmUso;
use std::sync::atomic::{AtomicUsize, Ordering};

static TROCAS: AtomicUsize = AtomicUsize::new(0);

/// Trocas em curso de transmissão do MFT para o OpenH264 neste processo.
/// Não conta o software escolhido já na abertura.
#[must_use]
pub fn trocas_para_software() -> usize {
    TROCAS.load(Ordering::Relaxed)
}

pub(super) trait Sistema: CodificaVideo {
    fn tomar_ultima(&mut self) -> Option<QuadroI420>;
}

pub(super) enum ComReserva {
    Sistema {
        motor: EmUso,
        biblioteca: BibliotecaDeVideo,
    },
    Software {
        motor: Box<dyn CodificaVideo>,
        precisa_chave: bool,
        pendente: Option<QuadroI420>,
    },
}

// A reserva guarda uma captura. Mesmo ao depurar, só mostrar o motor.
impl std::fmt::Debug for ComReserva {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComReserva")
            .field("nome", &self.nome())
            .finish_non_exhaustive()
    }
}

impl ComReserva {
    pub(super) fn novo<S: Sistema + 'static>(
        biblioteca: &BibliotecaDeVideo,
        criar: impl FnOnce() -> Result<S, ErroDeVideo>,
    ) -> Result<Self, ErroDeVideo> {
        Ok(Self::Sistema {
            motor: EmUso::novo(criar)?,
            biblioteca: biblioteca.clone(),
        })
    }

    fn atual(&self) -> &dyn CodificaVideo {
        match self {
            Self::Sistema { motor, .. } => motor.as_ref(),
            Self::Software { motor, .. } => motor.as_ref(),
        }
    }

    fn atual_mut(&mut self) -> &mut dyn CodificaVideo {
        match self {
            Self::Sistema { motor, .. } => motor.as_mut(),
            Self::Software { motor, .. } => motor.as_mut(),
        }
    }
}

impl CodificaVideo for ComReserva {
    fn nome(&self) -> &str {
        self.atual().nome()
    }
    fn medidas(&self) -> (usize, usize) {
        self.atual().medidas()
    }
    fn resolucao(&self) -> Resolucao {
        self.atual().resolucao()
    }
    fn cadencia(&self) -> Cadencia {
        self.atual().cadencia()
    }
    fn quadros_por_segundo(&self) -> u32 {
        self.atual().quadros_por_segundo()
    }
    fn teto_bps(&self) -> u32 {
        self.atual().teto_bps()
    }
    fn ajustar_teto(&mut self, valor: u32) -> Result<(), ErroDeVideo> {
        self.atual_mut().ajustar_teto(valor)
    }
    fn ajustar_quadros(&mut self, valor: u32) -> Result<u32, ErroDeVideo> {
        self.atual_mut().ajustar_quadros(valor)
    }
    fn codificar(
        &mut self,
        quadro: &QuadroI420,
        pedido: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        self.codificar_ou_colher(Some(quadro.clone()), pedido)
    }
    fn codificar_ou_colher(
        &mut self,
        nova: Option<QuadroI420>,
        pedido: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        let mut imagem = nova;
        if let Self::Sistema { motor, biblioteca } = self {
            let motor = motor.as_mut();
            let erro = match motor.codificar_ou_colher(imagem.take(), pedido) {
                Err(erro @ ErroDeVideo::CodecRecusou { .. }) => erro,
                // Uma imagem com medidas erradas, por exemplo, não prova falha do MFT.
                outro => return outro,
            };
            let config = ConfigDoCodificador {
                medidas: Some(motor.medidas()),
                resolucao: motor.resolucao(),
                cadencia: motor.cadencia(),
                teto_bps: motor.teto_bps(),
            };
            let mut reserva = Codificador::novo(biblioteca, config)?;
            reserva.ajustar_quadros(motor.quadros_por_segundo())?;
            // A bomba perde o acesso ao MFT e a toda a saída antiga aqui.
            // O driver pode demorar a soltar a sessão sem atrasar a nova IDR.
            *self = Self::Software {
                motor: Box::new(reserva),
                precisa_chave: true,
                pendente: motor.tomar_ultima(),
            };
            // Não alternar no meio de um fluxo entre um driver que pode
            // continuar preso e o software. A próxima abertura tenta o MFT.
            let trocas_para_software = TROCAS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            tracing::warn!(%erro, trocas_para_software, "o codificador do sistema falhou, a tela passou para o OpenH264");
        }

        let Self::Software {
            motor,
            precisa_chave,
            pendente,
        } = self
        else {
            return Ok(None);
        };
        let Some(imagem) = imagem.or(pendente.take()) else {
            return Ok(None);
        };
        let pronto = motor.codificar(&imagem, pedido || *precisa_chave)?;
        if *precisa_chave {
            // Se o controle de taxa pulou a primeira imagem, insista mesmo
            // sem mudança na janela. Nunca publique uma referência órfã.
            if !pronto
                .as_ref()
                .is_some_and(|q| q.chave && nal_e_chave(&q.bytes))
            {
                *pendente = Some(imagem);
                return Ok(None);
            }
            *precisa_chave = false;
        }
        Ok(pronto)
    }
}

#[cfg(test)]
mod testes;
