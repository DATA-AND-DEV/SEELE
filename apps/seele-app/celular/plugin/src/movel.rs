//! O lado Rust do plugin no Android e no iOS: cada método é uma chamada ao
//! Kotlin (`SeeleCelularPlugin.kt`) ou ao Swift (`SeeleCelularPlugin.swift`).

use std::collections::HashMap;

use tauri::{
    ipc::{Channel, InvokeResponseBody},
    plugin::{PluginApi, PluginHandle},
    Runtime,
};

use crate::{Aviso, Chamada, CodificacaoDaTela, Margens, Permissao, Permissoes};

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

    /// As medidas da tela do aparelho, em pixels, como está agora (em pé ou
    /// deitado): a fonte da conta do codificador da tela.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn medidas_da_tela(&self) -> Result<(u32, u32), String> {
        #[derive(serde::Deserialize)]
        struct Medidas {
            largura: u32,
            altura: u32,
        }
        self.0
            .run_mobile_plugin::<Medidas>("medidasDaTela", ())
            .map(|medidas| (medidas.largura, medidas.altura))
            .map_err(|erro| erro.to_string())
    }

    /// Pede à pessoa para mostrar a tela e, se ela aceitar, liga a captura com
    /// esta codificação. `false` quando ela recusou. Espera a resposta da
    /// folha do sistema, então é `async`.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub async fn pedir_a_tela(&self, codificacao: &CodificacaoDaTela) -> Result<bool, String> {
        #[derive(serde::Deserialize)]
        struct Resposta {
            concedida: bool,
        }
        self.0
            .run_mobile_plugin_async::<Resposta>("pedirATela", codificacao)
            .await
            .map(|resposta| resposta.concedida)
            .map_err(|erro| erro.to_string())
    }

    /// Para a captura da tela (a transmissão já acabou do lado da sala).
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn parar_a_tela(&self) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<serde_json::Value>("pararATela", ())
            .map(|_| ())
            .map_err(|erro| erro.to_string())
    }

    /// O próximo quadro da tela tem de ser um quadro-chave.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn quadro_chave_da_tela(&self) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<serde_json::Value>("quadroChaveDaTela", ())
            .map(|_| ())
            .map_err(|erro| erro.to_string())
    }

    /// O teto de banda andou: o codificador da tela mira abaixo dele.
    ///
    /// # Errors
    ///
    /// O texto do erro do lado nativo.
    pub fn banda_da_tela(&self, bps: u32) -> Result<(), String> {
        let mut argumentos = HashMap::new();
        argumentos.insert("bps", bps);
        self.0
            .run_mobile_plugin::<serde_json::Value>("bandaDaTela", argumentos)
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
