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

/// **Os relays de uma ligação**, a partir do relay da Cloudflare deste app
/// (desenho de alcance, §1–2).
///
/// A fonte só é chamada quando o caminho direto não abriu: aí pede à API da
/// Cloudflare uma credencial curta (sem chave, sem aceite ou no teto, não vai
/// à rede e a ligação segue sem relay), e o que passou soma no teto do mês no
/// fim da sessão. O cliente TURN do enlace fala UDP: das URLs que a Cloudflare
/// dá, valem as `turn:` de UDP, resolvidas aqui.
pub(crate) fn relays_da_ligacao(relay: Arc<RelayCloudflare>) -> seele_ffi::RelaysDaLigacao {
    let para_pedir = Arc::clone(&relay);
    let fonte = seele_ffi::FonteDeRelays::nova(move || pedir_relays(Arc::clone(&para_pedir)));
    seele_ffi::RelaysDaLigacao {
        fonte,
        somar_uso_da_cloudflare: Arc::new(move |bytes| relay.somar_uso(bytes)),
    }
}

/// **O relay de quem hospeda** (plano de alcance, onda 3, parte H): a mesma
/// Cloudflare deste app, agora do lado de quem recebe. A sala pessoal e o
/// HOSPEDAR AQUI a usam para quem entra pelo ponto sem caminho direto: a
/// credencial é pedida na hora, só na segunda chamada da mesma tentativa (sem
/// chave, sem aceite ou no teto, não vai à rede e nada aloca), e o uso soma
/// no mesmo teto do mês das ligações que esta pessoa faz.
pub(crate) fn relay_de_quem_hospeda(
    relay: Arc<RelayCloudflare>,
) -> seele_server::alcance::encontro::RelayDoAnfitriao {
    let para_pedir = Arc::clone(&relay);
    seele_server::alcance::encontro::RelayDoAnfitriao::novo(
        move || pedir_relays(Arc::clone(&para_pedir)),
        move |bytes| relay.somar_uso(bytes),
    )
}

/// O relay de quem hospeda deste app, se o relay da Cloudflare abre. Um
/// arquivo ilegível não impede de hospedar: quem entra segue a escada de
/// sempre.
pub(crate) fn relay_de_quem_hospeda_do_app<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Option<seele_server::alcance::encontro::RelayDoAnfitriao> {
    use tauri::Manager as _;
    let pasta = crate::config_dir(app);
    app.try_state::<RelayDoApp>()
        .and_then(|estado| estado.relay(Path::new(&pasta)).ok())
        .map(relay_de_quem_hospeda)
}

/// Os relays que a Cloudflare dá agora: uma credencial curta, só os `turn:`
/// de UDP, resolvidos. Vazio sem chave, sem aceite ou no teto.
async fn pedir_relays(relay: Arc<RelayCloudflare>) -> Vec<seele_ffi::Relay> {
    let credenciais = match relay.relays_para_ligacao().await {
        Ok(credenciais) => credenciais,
        Err(motivo) => {
            tracing::info!(
                motivo = motivo.codigo(),
                "sem relay da Cloudflare para esta ligação"
            );
            return Vec::new();
        }
    };
    let mut relays = Vec::new();
    for credencial in credenciais {
        for url in &credencial.urls {
            let Some(destino) = destino_udp(url) else {
                continue;
            };
            let Ok(enderecos) = tokio::net::lookup_host(destino.as_str()).await else {
                continue;
            };
            for endereco in enderecos {
                relays.push(seele_ffi::Relay {
                    endereco,
                    usuario: credencial.usuario.clone(),
                    senha: credencial.senha.clone(),
                    origem: seele_ffi::OrigemDoRelay::SuaCloudflare,
                });
            }
        }
    }
    relays
}

/// `host:porta` de uma URL `turn:` em UDP, ou `None` (`turns:`, TCP, ou uma
/// URL que não se lê). Sem `?transport`, o padrão do TURN é UDP (RFC 7065).
fn destino_udp(url: &str) -> Option<String> {
    let resto = url.strip_prefix("turn:")?;
    let (destino, parametros) = resto.split_once('?').unwrap_or((resto, ""));
    let udp = parametros
        .split('&')
        .filter_map(|p| p.strip_prefix("transport="))
        .all(|t| t.eq_ignore_ascii_case("udp"));
    if !udp || destino.is_empty() {
        return None;
    }
    if destino
        .rsplit_once(':')
        .is_some_and(|(_, porta)| porta.parse::<u16>().is_ok())
        && !destino.ends_with(']')
    {
        Some(destino.to_owned())
    } else {
        Some(format!("{destino}:3478"))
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

#[cfg(test)]
mod testes_do_destino {
    use super::destino_udp;

    #[test]
    fn so_o_turn_de_udp_vira_destino() {
        assert_eq!(
            destino_udp("turn:turn.cloudflare.com:3478?transport=udp").as_deref(),
            Some("turn.cloudflare.com:3478")
        );
        assert_eq!(
            destino_udp("turn:turn.cloudflare.com:53").as_deref(),
            Some("turn.cloudflare.com:53")
        );
        assert_eq!(
            destino_udp("turn:turn.cloudflare.com").as_deref(),
            Some("turn.cloudflare.com:3478")
        );
        assert_eq!(
            destino_udp("turn:turn.cloudflare.com:3478?transport=tcp"),
            None
        );
        assert_eq!(
            destino_udp("turns:turn.cloudflare.com:5349?transport=tcp"),
            None
        );
        assert_eq!(destino_udp("stun:stun.cloudflare.com:3478"), None);
    }
}
