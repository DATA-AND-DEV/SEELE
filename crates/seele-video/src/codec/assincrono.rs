//! Ordens do transformador assíncrono. Uma entrada é permissão para
//! `ProcessInput`, não confirmação de que a imagem anterior saiu. A saída tem
//! sua própria fila. O código aqui também roda nos testes sem Media Foundation.

use std::time::{Duration, Instant};

use super::{ErroDeVideo, QuadroCodificado, QuadroI420};

// 15 tiques a 30 Hz. Até no piso de 5 Hz há duas novas consultas antes do
// prazo. Nenhum destes prazos se aplica quando só a captura está quieta.
const PRAZO: Duration = Duration::from_millis(500);
const EVENTOS_POR_PASSO: usize = 16;

pub(super) enum Evento {
    Entrada,
    Saida,
    Outro,
}

pub(super) struct Saida {
    pub(super) quadro: QuadroCodificado,
    /// O instante da amostra na linha do tempo do MFT, quando disponível.
    pub(super) carimbo: Option<i64>,
}

pub(super) trait Transformador {
    /// A fila vazia devolve `None` imediatamente. Nunca espera um evento.
    fn evento(&mut self) -> Result<Option<Evento>, ErroDeVideo>;
    /// Devolve o carimbo desta entrada, na mesma unidade das saídas.
    fn entregar(&mut self, imagem: &QuadroI420, chave: bool) -> Result<i64, ErroDeVideo>;
    fn colher(&mut self) -> Result<Option<Saida>, ErroDeVideo>;
}

#[derive(Default)]
pub(super) struct Fluxo {
    pedidos: u32,
    saida_anunciada: bool,
    espera_entrada: Option<Instant>,
    espera_saida: Option<Instant>,
    ultima_entrega: i64,
    chave_em_voo: Option<i64>,
    chave: bool,
    // Uma só imagem crua, movida da captura. Também serve para a primeira
    // chave da reserva, caso a janela pare de mudar bem na hora da falha.
    pub(super) ultima: Option<QuadroI420>,
}

impl Fluxo {
    fn entregar_se_pedido(
        &mut self,
        mft: &mut impl Transformador,
        agora: Instant,
    ) -> Result<(), ErroDeVideo> {
        if self.pedidos != 0 && self.espera_entrada.is_some() {
            if let Some(imagem) = &self.ultima {
                self.ultima_entrega = mft.entregar(imagem, self.chave)?;
                if self.chave {
                    self.chave_em_voo = Some(self.ultima_entrega);
                }
                self.pedidos -= 1;
                self.chave = false;
                self.espera_entrada = None;
                self.espera_saida.get_or_insert(agora);
            }
        }
        Ok(())
    }

    /// No máximo uma entrega e um quadro de saída por passo. Nem uma fila
    /// vazia nem uma enxurrada de eventos impede a bomba de ler `Parar`.
    pub(super) fn avancar(
        &mut self,
        mft: &mut impl Transformador,
        nova: Option<QuadroI420>,
        chave: bool,
        agora: Instant,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        if nova.is_some() {
            self.ultima = nova;
            self.espera_entrada.get_or_insert(agora);
        }
        // Sem imagem a entregar, a bomba mantém o pedido até sair a
        // chave. Um tique só de colheita não deve armar a próxima imagem.
        // A bomba mantém o pedido até ver a chave. Não o envie duas
        // vezes, mesmo se a próxima permissão vier antes da resposta.
        if self.espera_entrada.is_some() && self.chave_em_voo.is_none() {
            self.chave |= chave;
        }
        self.entregar_se_pedido(mft, agora)?;

        let mut pronta = None;
        for _ in 0..EVENTOS_POR_PASSO {
            let evento = if self.saida_anunciada {
                Evento::Saida
            } else if let Some(evento) = mft.evento()? {
                evento
            } else {
                break;
            };
            match evento {
                Evento::Entrada => {
                    self.pedidos =
                        self.pedidos
                            .checked_add(1)
                            .ok_or_else(|| ErroDeVideo::CodecRecusou {
                                operacao: "registrar pedido de entrada",
                                detalhe: "pedidos em excesso".into(),
                            })?;
                    self.entregar_se_pedido(mft, agora)?;
                }
                Evento::Saida => {
                    // Se a saída veio antes do próximo pedido de entrada,
                    // podemos continuar lendo. Uma segunda saída espera o
                    // próximo passo, na ordem, sem perder o aviso nem o H.264.
                    self.saida_anunciada = pronta.is_some();
                    if self.saida_anunciada {
                        break;
                    }
                    if let Some(saida) = mft.colher()? {
                        // Há progresso, mas o último quadro da janela pode
                        // continuar pendente. Não suponha uma saída por entrada.
                        let anterior = saida.carimbo.is_some_and(|t| t < self.ultima_entrega);
                        self.espera_saida = anterior.then_some(agora);
                        // Um delta atrasado não é uma recusa. Ao alcançar a
                        // imagem marcada, a bomba pode insistir se ainda não
                        // houve chave. Sem carimbo, só sabemos que houve saída.
                        if self
                            .chave_em_voo
                            .is_some_and(|pedido| saida.carimbo.is_none_or(|t| t >= pedido))
                        {
                            self.chave_em_voo = None;
                        }
                        pronta = Some(saida.quadro);
                    }
                }
                Evento::Outro => {}
            }
            if pronta.is_some() && self.espera_entrada.is_none() {
                break;
            }
        }

        for (inicio, etapa) in [
            (self.espera_entrada, "entrada"),
            (self.espera_saida, "saída"),
        ] {
            if inicio.is_some_and(|desde| agora.saturating_duration_since(desde) >= PRAZO) {
                return Err(ErroDeVideo::CodecRecusou {
                    operacao: "aguardar o codificador assíncrono",
                    detalhe: format!("sem {etapa} em {} ms", PRAZO.as_millis()),
                });
            }
        }
        Ok(pronta)
    }
}

/// A amostra é um objeto contado por referência. Clonar o ponteiro
/// não copia os pixels. Só se pode reescrevê-los se o transformador garante
/// que largou a amostra antes de voltar de `ProcessInput`.
#[derive(Debug)]
pub(super) struct Amostras<T> {
    pode_reusar: bool,
    guardada: Option<T>,
}

impl<T: Clone> Amostras<T> {
    pub(super) fn novas(bandeiras: Option<u32>, sem_retencao: u32) -> Self {
        Self {
            pode_reusar: bandeiras.is_some_and(|valor| valor & sem_retencao != 0),
            guardada: None,
        }
    }

    pub(super) fn obter(
        &mut self,
        criar: impl FnOnce() -> Result<T, ErroDeVideo>,
    ) -> Result<T, ErroDeVideo> {
        if let Some(amostra) = &self.guardada {
            return Ok(amostra.clone());
        }
        let nova = criar()?;
        if self.pode_reusar {
            self.guardada = Some(nova.clone());
        }
        Ok(nova)
    }
}

#[cfg(test)]
mod testes;
