//! O driver que já deixou de responder pode prender até um Release.
//! Cada MFT nasce com um único destinatário para o desmonte. A bomba
//! entrega a posse e sai, sem depender do retorno de uma chamada COM.
use super::{ErroDeVideo, Sistema};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc::{sync_channel, SyncSender},
};

// A troca de resolução pode abrir a sessão seguinte enquanto a anterior
// fecha. Mesmo que o driver nunca volte, a quinta vai direto ao software.
const LIMITE: usize = 4;
static EM_USO: AtomicUsize = AtomicUsize::new(0);

struct Vaga(&'static AtomicUsize);

impl Vaga {
    fn reservar(total: &'static AtomicUsize) -> Option<Self> {
        total
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < LIMITE).then_some(n + 1)
            })
            .ok()
            .map(|_| Self(total))
    }
}

impl Drop for Vaga {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

type Sessao = (Box<dyn Sistema>, Vaga);

pub(in crate::codec) struct EmUso {
    sessao: Option<Sessao>,
    enviar: SyncSender<Sessao>,
}

impl EmUso {
    pub(super) fn novo<S: Sistema + 'static>(
        criar: impl FnOnce() -> Result<S, ErroDeVideo>,
    ) -> Result<Self, ErroDeVideo> {
        let recusa = |detalhe| ErroDeVideo::CodecRecusou {
            operacao: "reservar o desmonte do codificador do sistema",
            detalhe,
        };
        let vaga = Vaga::reservar(&EM_USO)
            .ok_or_else(|| recusa("há quatro sessões abertas ou em desmonte".into()))?;
        let (enviar, receber) = sync_channel::<Sessao>(1);
        // Sem thread não se cria o MFT. Se a abertura falhar, o canal
        // fecha sem envio e a vaga volta também nesse caminho.
        std::thread::Builder::new()
            .name("seele-desmonte-video".into())
            .spawn(move || {
                if let Ok((motor, _vaga)) = receber.recv() {
                    #[cfg(target_os = "windows")]
                    let Ok(_com) = super::super::windows::apartamento_de_desmonte() else {
                        // Não chame o driver sem COM. A vaga fica ocupada
                        // até sair do processo, como num desmonte preso.
                        std::mem::forget((motor, _vaga));
                        return;
                    };
                    drop(motor);
                }
            })
            .map_err(|e| recusa(e.to_string()))?;
        Ok(Self {
            sessao: Some((Box::new(criar()?), vaga)),
            enviar,
        })
    }

    pub(super) fn as_ref(&self) -> &dyn Sistema {
        let Some((motor, _)) = &self.sessao else {
            unreachable!("somente Drop retira o motor, depois do último empréstimo")
        };
        motor.as_ref()
    }

    pub(super) fn as_mut(&mut self) -> &mut dyn Sistema {
        let Some((motor, _)) = &mut self.sessao else {
            unreachable!("somente Drop retira o motor, depois do último empréstimo")
        };
        motor.as_mut()
    }
}

impl Drop for EmUso {
    fn drop(&mut self) {
        if let Some((mut motor, vaga)) = self.sessao.take() {
            drop(motor.tomar_ultima());
            // Um envio para uma vaga, sem fila compartilhada. Mesmo uma
            // falha inesperada da thread não pode chamar o driver aqui.
            if let Err(erro) = self.enviar.try_send((motor, vaga)) {
                std::mem::forget(erro);
                tracing::error!("o desmonte do codificador perdeu a thread de destino");
            }
        }
    }
}

#[test]
fn desmontes_presos_tem_limite_e_uma_vaga_liberada_pode_voltar() {
    static TOTAL: AtomicUsize = AtomicUsize::new(0);
    let mut vagas: Vec<_> = (0..4).map(|_| Vaga::reservar(&TOTAL).unwrap()).collect();
    assert!(Vaga::reservar(&TOTAL).is_none());
    drop(vagas.pop());
    assert!(Vaga::reservar(&TOTAL).is_some());
    drop(vagas);
    assert_eq!(TOTAL.load(Ordering::Relaxed), 0);
}
