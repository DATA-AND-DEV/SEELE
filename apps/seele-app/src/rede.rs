//! CONFIGURAÇÕES › REDE: o relay da Cloudflare de cada um (desenho de alcance,
//! §2), do lado da casca.
//!
//! A regra mora em `seele_core::relay_cloudflare`; aqui ficam a instância
//! única do app e a tradução para o que a tela lê.

use std::path::Path;
use std::sync::{Arc, Mutex};

use seele_ffi::relay_cloudflare::{EstadoDoRelay, RelayCloudflare};

/// O nome do arquivo, na pasta de configuração do app (`config_dir`).
pub(crate) const ARQUIVO: &str = "relay-cloudflare";

/// O relay deste app, aberto uma vez e dividido entre a tela e a ligação.
///
/// **Uma instância só**, e é o motivo de ser estado do Tauri: duas sobre o
/// mesmo arquivo se atropelariam — a da ligação regravaria o uso com o teto
/// velho que a tela acabou de trocar. A ligação (integração com o cliente TURN
/// do enlace) pega o relay daqui: `relays_para_ligacao` e `somar_uso`.
#[derive(Default)]
pub(crate) struct RelayDoApp(Mutex<Option<Arc<RelayCloudflare>>>);

impl RelayDoApp {
    /// O relay, aberto na primeira vez que alguém pede.
    ///
    /// # Errors
    ///
    /// `"disco"` com o arquivo ilegível ou corrompido sem cópia válida. Os
    /// bytes ficam onde estão, e a próxima chamada tenta de novo.
    pub(crate) fn relay(&self, pasta: &Path) -> Result<Arc<RelayCloudflare>, String> {
        let mut aberto = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(relay) = aberto.as_ref() {
            return Ok(Arc::clone(relay));
        }
        let relay = RelayCloudflare::abrir(pasta.join(ARQUIVO)).map_err(|erro| {
            tracing::warn!(erro = %format!("{erro:#}"), "o relay da Cloudflare não abriu");
            "disco".to_owned()
        })?;
        let relay = Arc::new(relay);
        *aberto = Some(Arc::clone(&relay));
        Ok(relay)
    }
}

/// Uma falha de disco, dita no registro e à tela pelo código.
fn disco(erro: &anyhow::Error) -> String {
    tracing::warn!(erro = %format!("{erro:#}"), "o relay da Cloudflare não gravou");
    "disco".to_owned()
}

/// Guarda a chave colada e devolve o estado novo.
///
/// # Errors
///
/// O código da recusa (`id_vazio`, `id_invalido`, `token_vazio`,
/// `token_invalido`, `disco`), nunca o texto recusado.
pub(crate) fn configurar(
    relay: &RelayCloudflare,
    id: &str,
    token: &str,
) -> Result<EstadoDoRelay, String> {
    relay
        .configurar(id, token)
        .map_err(|recusa| recusa.codigo().to_owned())?;
    Ok(relay.estado())
}

/// Dá ou retira o aceite.
///
/// # Errors
///
/// `"disco"`.
pub(crate) fn aceitar(relay: &RelayCloudflare, aceito: bool) -> Result<EstadoDoRelay, String> {
    relay.aceitar(aceito).map_err(|e| disco(&e))?;
    Ok(relay.estado())
}

/// Troca o teto do mês (o núcleo o põe dentro dos limites).
///
/// # Errors
///
/// `"disco"`.
pub(crate) fn definir_teto(relay: &RelayCloudflare, gb: u32) -> Result<EstadoDoRelay, String> {
    relay.definir_teto_gb(gb).map_err(|e| disco(&e))?;
    Ok(relay.estado())
}

/// Apaga a chave desta máquina.
///
/// # Errors
///
/// `"disco"`.
pub(crate) fn esquecer(relay: &RelayCloudflare) -> Result<EstadoDoRelay, String> {
    relay.esquecer_chave().map_err(|e| disco(&e))?;
    Ok(relay.estado())
}

/// TESTAR A CHAVE: pede credenciais à Cloudflare, como uma ligação pediria, e
/// joga fora. Prova que a chave e o token valem antes da ligação que precisa.
///
/// # Errors
///
/// O código do motivo (`seele_core::relay_cloudflare::Motivo::codigo`).
pub(crate) async fn testar(relay: &RelayCloudflare) -> Result<EstadoDoRelay, String> {
    match relay.relays_para_ligacao().await {
        Ok(_) => Ok(relay.estado()),
        Err(motivo) => {
            tracing::info!(?motivo, "teste da chave da Cloudflare recusado");
            Err(motivo.codigo().to_owned())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta() -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("seele-app-rede-{:016x}", rand_u64()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn rand_u64() -> u64 {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        );
        h.finish()
    }

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_tela_e_a_ligacao_contam_no_mesmo_relay() {
        // Duas instâncias sobre o mesmo arquivo se atropelariam: a da ligação
        // gravaria o uso com o teto velho que a tela acabou de trocar.
        let dir = pasta();
        let estado = RelayDoApp::default();
        let a = estado.relay(&dir).unwrap();
        let b = estado.relay(&dir).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        definir_teto(&a, 7).unwrap();
        b.somar_uso(10);
        let lido = RelayCloudflare::abrir(dir.join(ARQUIVO)).unwrap().estado();
        assert_eq!((lido.teto_gb, lido.usados_no_mes), (7, 10));
    }

    #[test]
    fn arquivo_corrompido_e_dito_e_preservado() {
        let dir = pasta();
        std::fs::write(dir.join(ARQUIVO), b"{quebrado").unwrap();
        let estado = RelayDoApp::default();
        assert_eq!(estado.relay(&dir).err().as_deref(), Some("disco"));
        assert_eq!(std::fs::read(dir.join(ARQUIVO)).unwrap(), b"{quebrado");
    }

    #[test]
    fn a_recusa_chega_a_tela_pelo_codigo() {
        let dir = pasta();
        let relay = RelayDoApp::default().relay(&dir).unwrap();
        assert_eq!(
            configurar(&relay, "", "t").err().as_deref(),
            Some("id_vazio")
        );
        assert_eq!(
            configurar(&relay, "a/b", "t").err().as_deref(),
            Some("id_invalido")
        );
        assert_eq!(
            configurar(&relay, ID, "").err().as_deref(),
            Some("token_vazio")
        );
        assert_eq!(
            configurar(&relay, ID, "a b").err().as_deref(),
            Some("token_invalido")
        );
        let estado = configurar(&relay, ID, "token").unwrap();
        assert_eq!(estado.final_da_chave.as_deref(), Some("cdef"));
        let estado = aceitar(&relay, true).unwrap();
        assert!(estado.aceito);
        assert_eq!(definir_teto(&relay, 0).unwrap().teto_gb, 1);
        assert!(!esquecer(&relay).unwrap().configurado);
    }

    #[tokio::test]
    async fn testar_sem_chave_diz_o_motivo_sem_ir_a_rede() {
        let dir = pasta();
        let relay = RelayDoApp::default().relay(&dir).unwrap();
        assert_eq!(testar(&relay).await.err().as_deref(), Some("sem_chave"));
        configurar(&relay, ID, "token").unwrap();
        assert_eq!(testar(&relay).await.err().as_deref(), Some("sem_aceite"));
    }
}
