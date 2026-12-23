//! **Quanto a janela demora a atender com a caixa de compartilhar aberta.**
//!
//! No Windows, com muitas janelas, o aplicativo ficou perto de 19 s sem
//! responder ao abrir a caixa, e a escolha demorou a marcar (campo, 22/12/2026).
//! Nada no `seele.log` dizia onde o tempo foi. Não é na página: com 60 janelas e
//! um leitor de tela ligado, ela mostra a caixa em 7 ms e marca um cartão em 11.
//!
//! Quando a caixa pede a lista, uma linha à parte acena para a linha da janela
//! dez vezes por segundo, durante vinte segundos, e o registro ganha **uma**
//! linha: quanto a lista levou, quanto o aceno mais demorado esperou, e as
//! prévias. Títulos de janela não entram.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const POR_QUANTO: Duration = Duration::from_secs(20);
const ENTRE_ACENOS: Duration = Duration::from_millis(100);
/// Um aceno que passe disto conta como isto, e a medida acaba.
const DESISTE: Duration = Duration::from_secs(60);

static MEDINDO: AtomicBool = AtomicBool::new(false);
static FONTES: AtomicU64 = AtomicU64::new(0);
static LISTA_MS: AtomicU64 = AtomicU64::new(0);
static PREVIAS: AtomicU64 = AtomicU64::new(0);
static PREVIA_MAIOR_MS: AtomicU64 = AtomicU64::new(0);

fn ms(quanto: Duration) -> u64 {
    u64::try_from(quanto.as_millis()).unwrap_or(u64::MAX)
}

/// A caixa abriu e vai pedir a lista. Uma medida por vez.
pub(crate) fn abriu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if MEDINDO.swap(true, Relaxed) {
        return;
    }
    for conta in [&FONTES, &LISTA_MS, &PREVIAS, &PREVIA_MAIOR_MS] {
        conta.store(0, Relaxed);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let acenos = acenar(POR_QUANTO, |aceno| app.run_on_main_thread(aceno).is_ok());
        let (maior, mediana) = maior_e_mediana(acenos);
        tracing::info!(
            fontes = FONTES.load(Relaxed),
            lista_ms = LISTA_MS.load(Relaxed),
            janela_maior_ms = ms(maior),
            janela_mediana_ms = ms(mediana),
            previas = PREVIAS.load(Relaxed),
            previa_maior_ms = PREVIA_MAIOR_MS.load(Relaxed),
            "caixa de compartilhar: quanto a janela demorou a atender"
        );
        MEDINDO.store(false, Relaxed);
    });
}

/// A lista voltou.
pub(crate) fn listou(fontes: usize, levou: Duration) {
    FONTES.store(fontes as u64, Relaxed);
    LISTA_MS.store(ms(levou), Relaxed);
}

/// Uma prévia voltou, com imagem ou sem.
pub(crate) fn previa(levou: Duration) {
    PREVIAS.fetch_add(1, Relaxed);
    PREVIA_MAIOR_MS.fetch_max(ms(levou), Relaxed);
}

/// Acena, espera a resposta, e guarda quanto ela levou. `mandar` põe o aceno na
/// linha da janela, e diz `false` quando não há mais janela.
fn acenar(
    por_quanto: Duration,
    mut mandar: impl FnMut(Box<dyn FnOnce() + Send>) -> bool,
) -> Vec<Duration> {
    let comeco = Instant::now();
    let mut acenos = Vec::new();
    while comeco.elapsed() < por_quanto {
        let (atendeu, espera) = mpsc::sync_channel(1);
        let pediu = Instant::now();
        if !mandar(Box::new(move || {
            let _ = atendeu.send(());
        })) {
            break;
        }
        let no_prazo = espera.recv_timeout(DESISTE).is_ok();
        acenos.push(pediu.elapsed());
        if !no_prazo {
            break;
        }
        std::thread::sleep(ENTRE_ACENOS);
    }
    acenos
}

fn maior_e_mediana(mut acenos: Vec<Duration>) -> (Duration, Duration) {
    acenos.sort_unstable();
    (
        acenos.last().copied().unwrap_or_default(),
        acenos.get(acenos.len() / 2).copied().unwrap_or_default(),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Uma linha da janela presa aparece no aceno que esperou por ela, e uma
    /// janela que acabou encerra a medida em vez de esperar o prazo.
    #[test]
    fn o_aceno_mais_demorado_e_o_que_esperou_a_janela_presa() {
        let (manda, recebe) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        let janela = std::thread::spawn(move || {
            for (vez, aceno) in recebe.into_iter().enumerate() {
                if vez == 1 {
                    std::thread::sleep(Duration::from_millis(400));
                }
                aceno();
            }
        });
        let acenos = acenar(Duration::from_millis(900), |aceno| {
            manda.send(aceno).is_ok()
        });
        drop(manda);
        assert!(janela.join().is_ok());
        let (maior, mediana) = maior_e_mediana(acenos);
        assert!(maior >= Duration::from_millis(400), "{maior:?}");
        assert!(mediana < Duration::from_millis(300), "{mediana:?}");
        assert!(acenar(Duration::from_secs(9), |_| false).is_empty());
    }
}
