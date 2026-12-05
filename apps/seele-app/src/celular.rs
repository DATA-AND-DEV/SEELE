//! **O casco do celular**: o que este app faz a mais quando roda no Android ou
//! no iOS (`apps/seele-app/celular`, que compila este mesmo `main.rs` como
//! biblioteca do Tauri mobile).
//!
//! O problema que ele resolve é o do navegador do celular: quando o jogo toma
//! o som ou a aba vai para o fundo, o microfone da página para. Aqui a voz é a
//! do desktop, toda no Rust (`seele-ffi`; o `cpal` fala AAudio no Android e
//! CoreAudio no iOS), e o que faltava para ela seguir com o app no fundo é do
//! sistema — o serviço em primeiro plano no Android, a sessão de áudio no iOS
//! — e mora no plugin `tauri-plugin-seele-celular`. Este módulo é a cola:
//!
//! - **a marca da casca** antes da primeira pintura (`data-casca="celular"`,
//!   `data-nativo="android"|"ios"`), combinada com a interface do celular;
//! - **o vigia da chamada**: com uma sessão na voz, o serviço e a notificação
//!   ficam de pé, com a sala, o servidor e o mudo de agora; sem nenhuma, saem;
//! - **os avisos do sistema**: «Desligar microfone» e «Sair da chamada» da
//!   notificação agem aqui, no mesmo caminho do `set_muted` e do
//!   `leave_voice_room` (a página pode estar dormindo), e viram eventos
//!   `seele://celular-*` que o `ui/ponte-celular.js` traduz para a interface;
//! - **as permissões** do microfone e do aviso fixo, em três comandos;
//! - **as margens do sistema** (barras e recorte da câmera), que o WebView do
//!   Android nem sempre põe no `env(safe-area-inset-*)`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use seele_ffi::{Connection, ConnectionError, Event, LimitesDeTela};
use tauri::{AppHandle, Emitter as _, Manager as _, Runtime};
use tauri_plugin_seele_celular::{
    Aviso, Celular, Chamada, CodificacaoDaTela, Margens, OuvinteDaTela, Permissoes,
};

/// De quanto em quanto tempo o vigia olha se há chamada. A entrada na sala é
/// um toque na tela, então o serviço nasce com o app ainda na frente — que é
/// a condição do Android 12+ para um serviço em primeiro plano.
const VOLTA: Duration = Duration::from_millis(500);

/// A plataforma, como a interface a lê em `data-nativo`.
pub(crate) const PLATAFORMA: &str = if cfg!(target_os = "ios") {
    "ios"
} else {
    "android"
};

/// O script que põe a marca da casca antes de qualquer script da página.
///
/// O WebKit (iOS) roda o script de início de documento com o `<html>` já
/// criado; no Android, se ainda não houver, a marca entra assim que ele nascer.
pub(crate) fn marca_da_casca() -> String {
    format!(
        r#"(() => {{
  globalThis.__SEELE_NATIVO__ = "{PLATAFORMA}";
  const marcar = (raiz) => {{ raiz.dataset.casca = "celular"; raiz.dataset.nativo = "{PLATAFORMA}"; }};
  if (document.documentElement) {{ marcar(document.documentElement); return; }}
  new MutationObserver((_, vigia) => {{
    if (!document.documentElement) return;
    marcar(document.documentElement);
    vigia.disconnect();
  }}).observe(document, {{ childList: true }});
}})();"#
    )
}

/// A pasta de dados do app no celular, antes de haver `AppHandle`.
///
/// O desktop acha a sua pelo `HOME` (`config_dir` em `main.rs`), que no
/// celular não serve: no iOS ele é a raiz do contêiner, onde não se escreve, e
/// no Android nem sempre existe. O `SEELE_HOME` decidido aqui vale para o log,
/// a identidade e o resto, como no desktop.
pub(crate) fn assentar_a_pasta() {
    if std::env::var_os("SEELE_HOME").is_some() {
        return;
    }
    let pasta = if cfg!(target_os = "ios") {
        std::env::var("HOME").map(|home| format!("{home}/Library/Application Support/seele"))
    } else {
        // O `filesDir` do pacote. O identificador é o do `tauri.conf.json` do
        // casco; `/data/data/<pacote>` aponta para o usuário principal.
        Ok("/data/data/tech.datadev.seele/files/seele".to_owned())
    };
    if let Ok(pasta) = pasta {
        let _ = std::fs::create_dir_all(&pasta);
        std::env::set_var("SEELE_HOME", pasta);
    }
}

/// O que a notificação deve mostrar agora, ou `None` sem chamada.
fn chamada_de_agora<R: Runtime>(app: &AppHandle<R>) -> Option<Chamada> {
    let session = app.try_state::<crate::Session>()?;
    let sessoes = session.sessoes.todas();
    let sessao = sessoes.iter().find(|sessao| {
        sessao.marcas.encerrada().is_none() && sessao.conexao.amostra_da_voz().is_some()
    })?;
    let retrato = sessao.conexao.snapshot();
    let sala = retrato
        .voice_rooms
        .iter()
        .find(|sala| sala.occupied_by_us)
        .map(|sala| sala.name.clone());
    Some(Chamada {
        titulo: match sala {
            Some(sala) if !sala.is_empty() => format!("Na chamada · {sala}"),
            _ => "Na chamada".to_owned(),
        },
        texto: retrato.server.clone(),
        mudo: retrato.muted,
    })
}

/// Liga, atualiza ou desliga o serviço conforme a chamada.
fn acertar<R: Runtime>(
    app: &AppHandle<R>,
    ultima: &mut Option<Chamada>,
    falhou: &mut Option<Option<Chamada>>,
) {
    let agora = chamada_de_agora(app);
    if agora == *ultima {
        return;
    }
    let celular = app.state::<Celular<R>>();
    let resultado = match &agora {
        Some(chamada) => celular.entrar_na_chamada(chamada),
        None => celular.sair_da_chamada(),
    };
    match resultado {
        Ok(()) => {
            tracing::info!(
                chamada = agora.is_some(),
                "o serviço da chamada acompanhou a voz"
            );
            *ultima = agora;
            *falhou = None;
        }
        // Não guarda: a próxima volta tenta de novo (o Android recusa subir o
        // serviço com o app no fundo, e aceita quando ele volta à frente). O
        // aviso sai uma vez por estado, e não a cada meio segundo.
        Err(erro) => {
            if falhou.as_ref() != Some(&agora) {
                tracing::warn!(%erro, "o serviço da chamada não acompanhou a voz");
                *falhou = Some(agora);
            }
        }
    }
}

/// Sobe o vigia e passa a ouvir o sistema. Uma vez, no `setup`.
pub(crate) fn iniciar<R: Runtime>(app: &AppHandle<R>) {
    let ouvinte = app.clone();
    app.state::<Celular<R>>()
        .ouvir(move |aviso| atender(&ouvinte, aviso));

    let vigia = app.clone();
    let subiu = std::thread::Builder::new()
        .name("chamada-do-celular".into())
        .spawn(move || {
            let (mut ultima, mut falhou) = (None, None);
            loop {
                acertar(&vigia, &mut ultima, &mut falhou);
                std::thread::sleep(VOLTA);
            }
        });
    if let Err(erro) = subiu {
        tracing::warn!(%erro, "o vigia da chamada não subiu: a voz para com o app no fundo");
    }
}

/// O evento `seele://celular-acao`.
#[derive(Debug, Clone, serde::Serialize)]
struct Acao {
    acao: &'static str,
    mudo: bool,
}

/// O que o sistema avisou.
fn atender<R: Runtime>(app: &AppHandle<R>, aviso: Aviso) {
    let Some(session) = app.try_state::<crate::Session>() else {
        return;
    };
    match aviso {
        Aviso::Acao { acao } if acao == "mudo" => {
            let mudo = !chamada_de_agora(app).is_some_and(|chamada| chamada.mudo);
            if let Err(erro) = crate::em_todas(&session, |conexao| conexao.set_muted(mudo)) {
                tracing::warn!(?erro, "o mudo da notificação não entrou");
            }
            let _ = app.emit("seele://celular-acao", Acao { acao: "mudo", mudo });
        }
        Aviso::Acao { acao } if acao == "sair" => {
            let mudo = chamada_de_agora(app).is_some_and(|chamada| chamada.mudo);
            for sessao in session.sessoes.todas() {
                if sessao.conexao.amostra_da_voz().is_some() {
                    if let Err(erro) = sessao.conexao.leave_voice_room() {
                        tracing::warn!(?erro, "a saída pela notificação não entrou");
                    }
                }
            }
            let _ = app.emit("seele://celular-acao", Acao { acao: "sair", mudo });
        }
        Aviso::Acao { acao } => tracing::warn!(%acao, "ação da notificação que não conheço"),
        Aviso::Microfone { estado, motivo } => {
            tracing::info!(%estado, %motivo, "o sistema mexeu no microfone");
            // No iOS a interrupção para o RemoteIO, e ele não volta sozinho:
            // reabrir os dois lados no aparelho padrão é o mesmo caminho da
            // troca de aparelho do desktop. No Android o AAudio segue
            // entregando quadros (zerados) e volta por conta própria.
            if cfg!(target_os = "ios") && estado == "devolvido" {
                for sessao in session.sessoes.todas() {
                    if sessao.conexao.amostra_da_voz().is_some() {
                        if let Err(erro) = sessao.conexao.set_capture_device(None) {
                            tracing::warn!(?erro, "o microfone não reabriu depois da interrupção");
                        }
                        if let Err(erro) = sessao.conexao.set_playback_device(None) {
                            tracing::warn!(?erro, "a saída não reabriu depois da interrupção");
                        }
                    }
                }
            }
            let _ = app.emit(
                "seele://celular-microfone",
                serde_json::json!({ "estado": estado, "motivo": motivo }),
            );
        }
        Aviso::Vista { estado } => {
            let _ = app.emit(
                "seele://celular-vista",
                serde_json::json!({ "estado": estado }),
            );
        }
        Aviso::Margens(margens) => {
            let _ = app.emit("seele://celular-margens", margens);
        }
    }
}

/// O estado das permissões da voz, sem perguntar nada.
///
/// Os três comandos são `async` de propósito: um comando síncrono roda na
/// thread principal, e a chamada ao Kotlin/Swift espera a resposta dele.
///
/// # Errors
///
/// O texto do erro do sistema.
#[tauri::command]
pub(crate) async fn celular_permissoes<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Permissoes, String> {
    app.state::<Celular<R>>().permissoes()
}

/// Pede ao sistema as permissões da voz (`microfone`, `notificacoes`). A
/// interface mostra antes a folha que explica o porquê.
///
/// # Errors
///
/// O texto do erro do sistema.
#[tauri::command]
pub(crate) async fn celular_pedir_permissoes<R: Runtime>(
    app: AppHandle<R>,
    quais: Option<Vec<String>>,
) -> Result<Permissoes, String> {
    let quais = quais.unwrap_or_else(|| vec!["microfone".into(), "notificacoes".into()]);
    app.state::<Celular<R>>().pedir_permissoes(&quais).await
}

/// Abre a página do SEELE nos ajustes do sistema (permissão negada).
///
/// # Errors
///
/// O texto do erro do sistema.
#[tauri::command]
pub(crate) async fn celular_abrir_ajustes<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    app.state::<Celular<R>>().abrir_ajustes()
}

/// As margens do sistema agora (`--nativo-seguro-*` na interface). A ponte
/// pede uma vez ao carregar; depois chegam pelo `seele://celular-margens`.
///
/// # Errors
///
/// O texto do erro do sistema.
#[tauri::command]
pub(crate) async fn celular_margens<R: Runtime>(app: AppHandle<R>) -> Result<Margens, String> {
    app.state::<Celular<R>>().margens()
}

/// **Mostra a tela do celular à sala** (só no Android; no iOS a captura de
/// outros apps é o ReplayKit da conta paga, e o comando responde
/// `ScreenShareUnavailable`).
///
/// A ordem importa: a transmissão é pedida ao servidor **antes** da folha do
/// sistema, para que a porta dos quadros já exista quando o codificador
/// começar; se a pessoa recusar, a transmissão para na hora. Volta `false`
/// quando ela recusou — não é erro, e a interface não diz nada.
///
/// # Errors
///
/// Os de [`Connection::compartilhar_tela_de_fora`], e `ScreenShareUnavailable`
/// quando o sistema não deu as medidas ou a folha não abriu.
#[tauri::command]
pub(crate) async fn celular_mostrar_tela<R: Runtime>(
    app: AppHandle<R>,
    carimbo: crate::sessoes::CarimboDaJanela,
    limites: LimitesDeTela,
) -> Result<bool, ConnectionError> {
    if cfg!(target_os = "ios") {
        return Err(ConnectionError::ScreenShareUnavailable);
    }
    let conexao = app.state::<crate::Session>().conexao(carimbo)?;
    let celular = app.state::<Celular<R>>();
    let (largura, altura) = celular.medidas_da_tela().map_err(|erro| {
        tracing::warn!(%erro, "o Android não deu as medidas da tela");
        ConnectionError::ScreenShareUnavailable
    })?;
    let conta = conexao.codificacao_da_tela_de_fora(largura, altura, limites);
    let codificacao = CodificacaoDaTela {
        largura: multiplo_de_16(conta.largura),
        altura: multiplo_de_16(conta.altura),
        quadros: conta.quadros,
        // O teto do fluxo, e o codificador mira abaixo dele (85%), como faz a
        // cada `CameraBudget`.
        bits: conta.banda_bps / 100 * 85,
    };
    conexao.compartilhar_tela_de_fora(codificacao.largura, codificacao.altura, limites)?;
    tauri_plugin_seele_celular::ouvir_a_tela(Arc::new(PonteDaTela {
        app: app.clone(),
        conexao: Arc::downgrade(&conexao),
        parou: AtomicBool::new(false),
        quadros: AtomicU64::new(0),
        recusados: AtomicU64::new(0),
        nivel: std::sync::Mutex::new((0, 0.0, 0.0)),
    }));
    tracing::info!(
        largura = codificacao.largura,
        altura = codificacao.altura,
        quadros = codificacao.quadros,
        bits = codificacao.bits,
        "pedindo a tela do celular"
    );
    match celular.pedir_a_tela(&codificacao).await {
        Ok(true) => Ok(true),
        Ok(false) => {
            let _ = conexao.parar_de_compartilhar();
            Ok(false)
        }
        Err(erro) => {
            tracing::warn!(%erro, "a folha da tela não abriu");
            let _ = conexao.parar_de_compartilhar();
            Err(ConnectionError::ScreenShareUnavailable)
        }
    }
}

/// Os codificadores de hardware pedem lados múltiplos de 16 (alguns recusam o
/// resto, outros cortam). Para baixo, e nunca menos que 16.
const fn multiplo_de_16(lado: u32) -> u32 {
    let lado = lado / 16 * 16;
    if lado < 16 {
        16
    } else {
        lado
    }
}

/// O que a captura do Android entrega vai à transmissão desta conexão.
///
/// A conexão é fraca: quem a segura é a sessão, e uma tela que sobrevivesse a
/// ela empurraria quadros para uma sessão que acabou.
struct PonteDaTela<R: Runtime> {
    app: AppHandle<R>,
    conexao: Weak<Connection>,
    /// A captura já foi mandada parar: dito uma vez só.
    parou: AtomicBool,
    /// Quantos quadros chegaram e quantos a transmissão recusou, para o
    /// registro dizer que a tela anda (e por que não anda).
    quadros: AtomicU64,
    recusados: AtomicU64,
    /// O nível do som capturado nos últimos 30 s: (amostras, soma dos
    /// quadrados, pico). O registro diz que o som anda, ou que chega mudo —
    /// zero exato é um app que proíbe a captura (o Chrome, por exemplo).
    nivel: std::sync::Mutex<(u64, f64, f32)>,
}

impl<R: Runtime> PonteDaTela<R> {
    /// A transmissão acabou do lado da sala (a pessoa parou pela interface, o
    /// servidor encerrou, a sessão caiu): a captura do Android para junto.
    fn parar_a_captura(&self) {
        if !self.parou.swap(true, Ordering::AcqRel) {
            if let Err(erro) = self.app.state::<Celular<R>>().parar_a_tela() {
                tracing::warn!(%erro, "a captura da tela não parou");
            }
        }
    }

    /// A cada 30 s de som, uma linha: o pico e o RMS do que a captura entregou.
    fn anotar_o_nivel(&self, amostras: &[f32], por_segundo: u32, levou: bool) {
        let Ok(mut nivel) = self.nivel.lock() else {
            return;
        };
        let (quantas, quadrados, pico) = &mut *nivel;
        *quantas += amostras.len() as u64;
        for amostra in amostras {
            *quadrados += f64::from(*amostra) * f64::from(*amostra);
            *pico = pico.max(amostra.abs());
        }
        if *quantas >= u64::from(por_segundo) * 30 && por_segundo > 0 {
            let rms = (*quadrados / *quantas as f64).sqrt();
            tracing::info!(
                pico = *pico,
                rms,
                levou,
                "o som da tela do celular nos últimos 30 s"
            );
            *nivel = (0, 0.0, 0.0);
        }
    }
}

impl<R: Runtime> OuvinteDaTela for PonteDaTela<R> {
    fn quadro(&self, chave: bool, bytes: Vec<u8>) -> Option<u32> {
        let Some(conexao) = self.conexao.upgrade() else {
            self.parar_a_captura();
            return None;
        };
        let tamanho = bytes.len();
        let resultado = conexao.quadro_da_camera(chave, bytes);
        let n = self.quadros.fetch_add(1, Ordering::Relaxed) + 1;
        // O primeiro, e depois um a cada potência de dois: a tela anda.
        if n.is_power_of_two() {
            tracing::info!(n, chave, tamanho, ?resultado, "quadros da tela do celular");
        }
        match resultado {
            Ok(na_fila) => Some(na_fila),
            Err(ConnectionError::CameraNotLive | ConnectionError::NotConnected) => {
                self.parar_a_captura();
                None
            }
            Err(erro) => {
                let recusados = self.recusados.fetch_add(1, Ordering::Relaxed) + 1;
                if recusados.is_power_of_two() {
                    tracing::warn!(recusados, ?erro, "a transmissão recusou quadros da tela");
                }
                None
            }
        }
    }

    fn som(&self, amostras: &[i16], taxa: u32, canais: u16) {
        if let Some(conexao) = self.conexao.upgrade() {
            let amostras: Vec<f32> = amostras.iter().map(|a| f32::from(*a) / 32_768.0).collect();
            let levou = conexao.som_da_tela_de_fora(&amostras, taxa, canais);
            self.anotar_o_nivel(&amostras, taxa.saturating_mul(u32::from(canais)), levou);
        }
    }

    fn parou(&self, motivo: &str) {
        self.parou.store(true, Ordering::Release);
        tracing::info!(
            motivo,
            "a tela do celular parou pelo sistema; a transmissão para junto"
        );
        if let Some(conexao) = self.conexao.upgrade() {
            let _ = conexao.parar_de_compartilhar();
        }
    }
}

/// O que a sala pede ao codificador de fora chega aqui, antes de ir à janela:
/// o quadro-chave e a banda vão ao codificador da tela do celular. Sem tela
/// ligada, o lado do Kotlin não faz nada (a câmera da janela trata os dela).
pub(crate) fn ao_evento_da_sessao<R: Runtime>(app: &AppHandle<R>, evento: &Event) {
    let celular = app.state::<Celular<R>>();
    let feito = match evento {
        Event::CameraKeyFrameRequested { .. } => celular.quadro_chave_da_tela(),
        Event::CameraBudget { bps, .. } => celular.banda_da_tela(*bps),
        _ => return,
    };
    if let Err(erro) = feito {
        tracing::warn!(%erro, "o pedido não chegou ao codificador da tela");
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn os_lados_do_codificador_sao_multiplos_de_16() {
        assert_eq!(super::multiplo_de_16(642), 640);
        assert_eq!(super::multiplo_de_16(1430), 1424);
        assert_eq!(super::multiplo_de_16(1920), 1920);
        assert_eq!(super::multiplo_de_16(8), 16);
    }

    #[test]
    fn a_marca_diz_a_casca_e_a_plataforma() {
        let script = super::marca_da_casca();
        assert!(script.contains(r#"raiz.dataset.casca = "celular""#));
        assert!(script.contains(&format!(r#"raiz.dataset.nativo = "{}""#, super::PLATAFORMA)));
    }
}
