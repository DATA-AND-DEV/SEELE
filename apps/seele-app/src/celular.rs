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

use std::time::Duration;

use tauri::{AppHandle, Emitter as _, Manager as _, Runtime};
use tauri_plugin_seele_celular::{Aviso, Celular, Chamada, Margens, Permissoes};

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

#[cfg(test)]
mod testes {
    #[test]
    fn a_marca_diz_a_casca_e_a_plataforma() {
        let script = super::marca_da_casca();
        assert!(script.contains(r#"raiz.dataset.casca = "celular""#));
        assert!(script.contains(&format!(r#"raiz.dataset.nativo = "{}""#, super::PLATAFORMA)));
    }
}
