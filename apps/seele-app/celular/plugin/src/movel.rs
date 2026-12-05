//! O lado Rust do plugin no Android e no iOS: cada método é uma chamada ao
//! Kotlin (`SeeleCelularPlugin.kt`) ou ao Swift (`SeeleCelularPlugin.swift`).

use std::collections::HashMap;

use tauri::{
    ipc::{Channel, InvokeResponseBody},
    plugin::{PluginApi, PluginHandle},
    Runtime,
};

use crate::{Aviso, Chamada, Margens, Permissao, Permissoes};

#[cfg(target_os = "android")]
const PACOTE_ANDROID: &str = "tech.datadev.seele.celular";

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_seele_celular);

/// O nome do único evento que o lado nativo dispara: o tipo vai dentro.
const EVENTO: &str = "aviso";

/// O acesso ao sistema do celular.
pub struct Celular<R: Runtime>(PluginHandle<R>);

pub(crate) fn registrar<R: Runtime>(
    api: PluginApi<R, ()>,
) -> Result<Celular<R>, Box<dyn std::error::Error>> {
    #[cfg(target_os = "android")]
    let handle = api.register_android_plugin(PACOTE_ANDROID, "SeeleCelularPlugin")?;
    #[cfg(target_os = "ios")]
    let handle = api.register_ios_plugin(init_plugin_seele_celular)?;
    Ok(Celular(handle))
}

/// O que `checkPermissions`/`requestPermissions` devolvem: o estado por apelido.
#[derive(serde::Deserialize, Default)]
struct DoSistema {
    microfone: Option<String>,
    notificacoes: Option<String>,
}

impl From<DoSistema> for Permissoes {
    fn from(estado: DoSistema) -> Self {
        Self {
            microfone: estado
                .microfone
                .as_deref()
                .map_or(Permissao::Perguntar, Permissao::do_sistema),
            // Sem o apelido (Android antes do 13, ou o iOS): não há o que pedir.
            notificacoes: estado
                .notificacoes
                .as_deref()
                .map_or(Permissao::Concedida, Permissao::do_sistema),
        }
    }
}

impl<R: Runtime> Celular<R> {
    /// Liga o que segura a chamada com o app no fundo: o serviço e a
    /// notificação no Android, a sessão de áudio no iOS. Chamado de novo com
    /// outro título ou outro mudo, só atualiza.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn entrar_na_chamada(&self, chamada: &Chamada) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<serde_json::Value>("entrarNaChamada", chamada)
            .map(|_| ())
            .map_err(|erro| erro.to_string())
    }

    /// Desliga o serviço e solta a sessão de áudio.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn sair_da_chamada(&self) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<serde_json::Value>("sairDaChamada", ())
            .map(|_| ())
            .map_err(|erro| erro.to_string())
    }

    /// O estado das permissões, sem perguntar nada.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn permissoes(&self) -> Result<Permissoes, String> {
        self.0
            .run_mobile_plugin::<Option<DoSistema>>("checkPermissions", ())
            .map(|estado| estado.unwrap_or_default().into())
            .map_err(|erro| erro.to_string())
    }

    /// Pede ao sistema as permissões que ainda não foram dadas.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    /// Espera a resposta da pessoa, então é `async`.
    pub async fn pedir_permissoes(&self, quais: &[String]) -> Result<Permissoes, String> {
        let mut argumentos = HashMap::new();
        argumentos.insert("permissions", quais.to_vec());
        self.0
            .run_mobile_plugin_async::<Option<DoSistema>>("requestPermissions", argumentos)
            .await
            .map(|estado| estado.unwrap_or_default().into())
            .map_err(|erro| erro.to_string())
    }

    /// Abre a página deste app nos ajustes do sistema.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn abrir_ajustes(&self) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<serde_json::Value>("abrirAjustes", ())
            .map(|_| ())
            .map_err(|erro| erro.to_string())
    }

    /// As margens do sistema agora ([`Margens`]).
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn margens(&self) -> Result<Margens, String> {
        self.0
            .run_mobile_plugin::<Margens>("margens", ())
            .map_err(|erro| erro.to_string())
    }

    /// Escuta os avisos do sistema. Um canal só, para a vida do app.
    pub fn ouvir(&self, ouvinte: impl Fn(Aviso) + Send + Sync + 'static) {
        let canal: Channel<serde_json::Value> = Channel::new(move |corpo| {
            let aviso = match corpo {
                InvokeResponseBody::Json(texto) => serde_json::from_str::<Aviso>(&texto),
                InvokeResponseBody::Raw(bytes) => serde_json::from_slice::<Aviso>(&bytes),
            };
            match aviso {
                Ok(aviso) => ouvinte(aviso),
                Err(erro) => tracing::warn!(%erro, "aviso do sistema que não entendi"),
            }
            Ok(())
        });
        let mut argumentos = HashMap::new();
        argumentos.insert("event", serde_json::Value::from(EVENTO));
        argumentos.insert(
            "handler",
            serde_json::to_value(&canal).unwrap_or(serde_json::Value::Null),
        );
        if let Err(erro) = self
            .0
            .run_mobile_plugin::<serde_json::Value>("registerListener", argumentos)
        {
            tracing::warn!(%erro, "não consegui ouvir os avisos do sistema");
        }
        // O canal fica registrado no Tauri pelo id; o valor daqui pode sair.
        drop(canal);
    }
}
