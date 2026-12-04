//! Guards for the half of the shell that only the ACL can answer.
//!
//! `tests/frontend.rs` reads the scripts and can prove that a listener is
//! *written*. It cannot prove that the listener is ever *registered*, and the
//! difference is not academic: `listen()` is not a JavaScript call, it is an
//! IPC call to the `event` core plugin, and every core-plugin call in Tauri v2
//! goes through the capability system before it reaches any code. With no
//! capability file the call is rejected, the returned promise rejects into
//! nothing, and the page keeps running with a listener that will never fire.
//!
//! That is the shape of the bug these guards exist for. They do not read the
//! configuration and agree with it — they build the real app from the real
//! `tauri.conf.json`, put a webview in front of it, and make the same IPC call
//! the frontend makes.

#![allow(
    clippy::expect_used,
    reason = "a test that cannot build the app has nothing left to assert"
)]

// **No Windows este arquivo não compila nada, e não é preguiça.**
//
// O binário destes testes nem chega a rodar lá: `STATUS_ENTRYPOINT_NOT_FOUND`,
// 0xc0000139 — o carregador do Windows achando uma DLL e não achando um export
// dentro dela. Diagnosticado na máquina: não há `WebView2Loader.dll` ao lado do
// executável nem no PATH, e o `webview2-com-sys` a deixa no diretório de build
// em três arquiteturas sem copiar nenhuma. É montagem de toolchain e não código
// daqui — o app empacotado roda naquela máquina todos os dias.
//
// `#[ignore]` foi tentado primeiro e **não serve**: o binário falha ao carregar,
// antes de qualquer atributo de teste ser lido, e a bateria inteira do Windows
// abortava ali. Só não linkar o Tauri resolve.
//
// A cobertura não se perde: o que estes guardas provam é a ACL, que sai do
// `tauri.conf.json` e das capacidades geradas — arquivos iguais nos três
// sistemas. Rodar em dois prova a invariante inteira.
//
// E a dívida não fica invisível, que é a lição desta bateria: o teste logo
// abaixo existe só para aparecer no relatório do Windows dizendo, pelo nome, que
// aqui há algo que não roda. Um `cfg` mudo teria a mesma cor de passar.
#[cfg(not(windows))]
mod guardas {
    use tauri::ipc::CallbackFn;
    use tauri::test::{mock_builder, MockRuntime, INVOKE_KEY};
    use tauri::webview::InvokeRequest;
    use tauri::WebviewWindowBuilder;

    /// The real app: the real `tauri.conf.json`, the real generated ACL.
    ///
    /// The runtime is the mock one — there is no window server in CI, and none is
    /// needed. What is being asked here is decided before any pixel: the capability
    /// resolution happens in `Webview::on_message`, which the mock runtime reaches
    /// exactly as the real one does.
    ///
    /// The plugins are the ones `main.rs` registers, and that is load-bearing: a
    /// call to a plugin that is not there comes back «plugin not found», which is
    /// an error like any other. A guard that only asks whether the call failed
    /// would then pass in a world where the ACL grants everything — so the plugin
    /// is here, and the guard reads the wording.
    fn app() -> tauri::App<MockRuntime> {
        mock_builder()
            .plugin(tauri_plugin_dialog::init())
            .plugin(tauri_plugin_notification::init())
            .build(contexto())
            .expect("the desktop shell must build from its own configuration")
    }

    /// This app's own `tauri.conf.json`, and the ACL generated beside it.
    ///
    /// Behind a function, and it has to be: `generate_context!` embeds `Info.plist`
    /// under a fixed symbol name, so a second expansion anywhere in the same crate
    /// is a duplicate-symbol error at link time. One expansion, called as often as
    /// a test needs a fresh context.
    fn contexto() -> tauri::Context<MockRuntime> {
        tauri::generate_context!()
    }

    /// Makes the same IPC call the frontend makes, and reports what came back.
    fn call(
        webview: &tauri::WebviewWindow<MockRuntime>,
        cmd: &str,
        body: serde_json::Value,
    ) -> Result<(), String> {
        tauri::test::get_ipc_response(
            webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().expect("a constant URL parses"),
                body: body.into(),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|_| ())
        .map_err(|error| format!("{error:?}"))
    }

    /// The window the frontend actually runs in.
    ///
    /// The label matters and is not decoration: a capability lists the windows it
    /// applies to, so a capability written for `main` grants nothing to a window
    /// called anything else. `tauri.conf.json` names no label, and Tauri's default
    /// is `main`.
    fn main_webview(app: &tauri::App<MockRuntime>) -> tauri::WebviewWindow<MockRuntime> {
        WebviewWindowBuilder::new(app, "main", Default::default())
            .build()
            .expect("the mock runtime always yields a webview")
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn the_page_may_register_an_event_listener() {
        // The whole of `listen()`. Three screens call it — the session's snapshot
        // pump, the call screen's, and the updater's — and the file drop that
        // attaches a file is a fourth. Denied, every one of them is a listener that
        // exists in the source and never receives anything.
        //
        // The two snapshot pumps have a 500 ms `setInterval` beside them and go on
        // looking alive without this; the file drop has nothing beside it, which is
        // why it is the one that was noticed.
        let app = app();
        let webview = main_webview(&app);
        if let Err(erro) = call(
            &webview,
            "plugin:event|listen",
            serde_json::json!({
                "event": "tauri://drag-drop",
                "target": { "kind": "Any" },
                "handler": 1_u32,
            }),
        ) {
            panic!(
                "the page cannot listen for events at all: {erro}\n\n\
                 Every `listen(...)` in `ui/` is dead, and the file drop that \
                 attaches a file is dead with them."
            );
        }
    }

    /// A command of the app's own, standing in for the forty-odd in `main.rs`.
    #[tauri::command]
    fn um_comando_do_proprio_app() -> &'static str {
        "pong"
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn the_shells_own_commands_stay_reachable_from_the_page() {
        // The other side of the same wall. A capability file is what the ACL reads,
        // and the day one is written wrong — an app-level manifest turned on, a
        // window label that does not match — every `invoke("…")` in `ui/` dies at
        // once, which is a far larger outage than the one that brought the file
        // here.
        //
        // The command below is a stand-in and says so: the real ones live in the
        // `main.rs` binary, which an integration test cannot link against. What is
        // being asked is not whether `pasta_de_downloads` exists — `frontend.rs`
        // already ties every `invoke("…")` to a registered command, both ways — but
        // whether a command that is *not* a plugin command still gets through this
        // capability set. That answer does not depend on which command it is.
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![um_comando_do_proprio_app])
            .build(contexto())
            .expect("the desktop shell must build from its own configuration");
        let webview = main_webview(&app);
        let erro = call(&webview, "um_comando_do_proprio_app", serde_json::json!({}));
        assert!(
            erro.is_ok(),
            "the page can no longer call the shell's own commands: {erro:?}"
        );
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn the_page_cannot_open_a_dialog_of_its_own() {
        // The file chooser is a Rust command — `escolher_arquivo` in `main.rs` —
        // and the `dialog` plugin is registered so that command can reach it. The
        // page is not given the same reach, and the difference is the whole of the
        // decision: a dialog this shell opens has a title written in `main.rs` and
        // one thing it can do, and a dialog the page can open is whatever the page
        // asks for, including a save dialog aimed anywhere on the machine.
        //
        // The plugin also drags `tauri-plugin-fs` in with it, whose commands read
        // and write files. None of that is granted either, and that is what this
        // asserts: adding a plugin must not quietly widen what the page may do.
        let app = app();
        let webview = main_webview(&app);
        for comando in ["plugin:dialog|open", "plugin:dialog|save"] {
            let Err(erro) = call(&webview, comando, serde_json::json!({})) else {
                panic!("the page opened `{comando}` on its own");
            };
            // The wording, and not merely the failure: an unregistered plugin also
            // fails, and this guard was vacuous for exactly that reason until the
            // plugin above was registered here.
            assert!(
                erro.contains("not allowed"),
                "`{comando}` failed for some other reason than the ACL, so this \
                 guard is not measuring the ACL: {erro}"
            );
        }
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn a_pagina_nao_notifica_o_sistema_por_conta_propria() {
        // A notificação do sistema sai de um comando desta casca —
        // `notificar_no_sistema`, em `main.rs` —, que confere a preferência no
        // disco e a janela na frente antes de chamar o plugin
        // (`src/notificacao.rs`). O plugin está registrado para esse comando
        // alcançá-lo; a página não recebe o mesmo alcance, e é a decisão
        // inteira: uma notificação aparece por cima de tudo e na tela
        // bloqueada, com o título que quem pede escrever. Aberta à página, a
        // preferência desligada e a janela na frente deixavam de valer para
        // qualquer linha de JavaScript que chamasse `new Notification(...)` —
        // que o script injetado pelo plugin troca por esta mesma chamada.
        let app = app();
        let webview = main_webview(&app);
        for (comando, corpo) in [
            (
                "plugin:notification|notify",
                serde_json::json!({ "options": { "title": "da página" } }),
            ),
            (
                "plugin:notification|request_permission",
                serde_json::json!({}),
            ),
        ] {
            let Err(erro) = call(&webview, comando, corpo) else {
                panic!("a página alcançou `{comando}` sem passar pela casca");
            };
            // A frase, e não só a falha: um plugin não registrado também
            // falha, e este guarda não mediria a ACL.
            assert!(
                erro.contains("not allowed"),
                "`{comando}` falhou por outro motivo que não a ACL, e este \
                 guarda não está medindo a ACL: {erro}"
            );
        }
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn a_pergunta_do_script_do_plugin_de_notificacao_nao_e_recusada() {
        // O `tauri-plugin-notification` injeta um script em toda página
        // (`init-iife.js`), e no macOS e no Linux ele chama
        // `plugin:notification|is_permission_granted` ao carregar, sem `catch`.
        // Recusada pela ACL, a chamada vira uma «promise recusada sem catch», que
        // o `base.js` grava no registro (`unhandledrejection`): uma linha de erro
        // por abertura do app, de um defeito que não é do produto. A resposta no
        // desktop é sempre «sim» e não diz nada do sistema; a permissão existe
        // para o registro ficar limpo, e é a única do plugin na capacidade.
        let app = app();
        let webview = main_webview(&app);
        let erro = call(
            &webview,
            "plugin:notification|is_permission_granted",
            serde_json::json!({}),
        );
        assert!(
            erro.is_ok(),
            "a pergunta que o script do plugin faz ao carregar a página é \
             recusada, e cada abertura deixa uma promise recusada no registro: \
             {erro:?}"
        );
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn a_pagina_que_ouve_o_fechar_consegue_terminar_de_fechar() {
        // **A janela que não fechava** (tarefa 21 da F7, medido no app em 10/10).
        // Com um ouvinte de `onCloseRequested` de pé, o Tauri segura o fechar no
        // Rust e entrega a decisão à página; sem `preventDefault`, quem fecha é o
        // embrulho do `@tauri-apps/api`, chamando `destroy()` — e não `close()`.
        // Sem esta permissão o `destroy()` é recusado numa promise que ninguém
        // vê: a janela fica, o `ExitRequested` nunca chega, e o processo segue
        // vivo, dentro do servidor, sem despedida. Foi o botão vermelho, o Sair
        // do menu e o Cmd+Q de uma build inteira.
        let app = app();
        let webview = main_webview(&app);
        let erro = call(
            &webview,
            "plugin:window|destroy",
            serde_json::json!({ "label": "main" }),
        );
        assert!(
            erro.is_ok(),
            "a página que ouve o pedido de fechar não consegue terminar de fechar a \
             janela: {erro:?}"
        );
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn o_duplo_clique_na_barra_nao_e_recusado() {
        // **O registro do dono** (04/12): «Command
        // plugin:window|internal_toggle_maximize not allowed by ACL», três vezes.
        // Quem chama não é o nosso botão de maximizar (`toggle_maximize`, outro
        // comando, outra permissão): é o script que o Tauri injeta para o
        // `data-tauri-drag-region`, no duplo clique da barra. Sem a permissão, o
        // duplo clique não maximizava e cada um deixava uma recusa no registro.
        //
        // O guarda lê a frase da ACL, e não só o `Ok`: o runtime de teste pode
        // não saber maximizar janela nenhuma, e isso não é o que se pergunta aqui.
        let app = app();
        let webview = main_webview(&app);
        let resposta = call(
            &webview,
            "plugin:window|internal_toggle_maximize",
            serde_json::json!({ "label": "main" }),
        );
        if let Err(erro) = &resposta {
            assert!(
                !erro.contains("not allowed"),
                "o duplo clique na barra é recusado pela ACL: {erro}"
            );
        }
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "o binário de teste não carrega no Windows; ver a nota no topo"
    )]
    fn the_page_may_stop_listening() {
        // The other half of the pair. `listen()` resolves to an unlisten function,
        // and a screen that can subscribe but not unsubscribe leaks a handler per
        // call — and, worse, fails at the moment a screen is torn down rather than
        // at the moment it is built, which is far from the cause.
        let app = app();
        let webview = main_webview(&app);
        let erro = call(
            &webview,
            "plugin:event|unlisten",
            serde_json::json!({ "event": "tauri://drag-drop", "eventId": 1_u32 }),
        );
        assert!(
            erro.is_ok(),
            "the page may subscribe but never unsubscribe: {erro:?}"
        );
    }
}

/// No Windows os guardas acima não rodam, e isto aparece no relatório dizendo-o.
#[cfg(windows)]
#[test]
fn no_windows_estes_guardas_nao_rodam() {
    eprintln!(
        "PARCIAL: os guardas da ACL não rodam no Windows — o binário de teste do \
         Tauri não carrega ali (STATUS_ENTRYPOINT_NOT_FOUND). Ver a nota no topo \
         deste arquivo. Eles rodam no macOS e no Linux, sobre os mesmos arquivos."
    );
}
