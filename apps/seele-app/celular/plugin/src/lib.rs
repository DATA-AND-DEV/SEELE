//! **A ponte do SEELE com o sistema do celular.**
//!
//! A voz do SEELE é toda do Rust (`seele-ffi`, áudio pelo `cpal`: AAudio no
//! Android, CoreAudio no iOS) e não depende da página: é isso que a deixa viva
//! com o app no fundo, coisa que a aba do navegador do celular não consegue. O
//! que falta ao Rust é o que só o sistema dá, e é isto que mora aqui:
//!
//! - **Android**: o serviço em primeiro plano do tipo `microphone` (com
//!   `mediaPlayback`), que é a única forma de o Android 14+ deixar um app
//!   capturar o microfone sem estar na frente; a notificação fixa dele, com
//!   «Desligar microfone» e «Sair da chamada»; o foco de áudio que se abaixa em
//!   vez de largar; e o aviso de quando o sistema silencia a captura (uma
//!   ligação, outro app com prioridade).
//! - **iOS**: a `AVAudioSession` em `playAndRecord` + `voiceChat`, misturando
//!   com o som dos outros apps (o jogo continua tocando junto), e a volta
//!   depois de uma interrupção (ligação, Siri).
//!
//! Sem comando que a página chame: quem fala com o plugin é o Rust do app
//! (`src/celular.rs`), pelos métodos de [`Celular`]. No computador o plugin
//! existe e não faz nada, para o workspace compilar igual nos três sistemas.

// Nos testes o `unwrap` é o relatório da falha, como no resto do workspace.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use serde::{Deserialize, Serialize};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

/// O que a notificação da chamada mostra (Android) e o que a sessão de áudio
/// precisa saber (iOS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chamada {
    /// «Na chamada · <sala>».
    pub titulo: String,
    /// O nome do servidor.
    pub texto: String,
    /// Se o microfone está desligado: troca o rótulo do botão.
    pub mudo: bool,
}

/// O estado de uma permissão, nos três valores que a interface usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permissao {
    /// Pode usar.
    Concedida,
    /// A pessoa disse não (no Android, «não perguntar de novo» também).
    Negada,
    /// Ainda não perguntado, ou pode perguntar de novo.
    Perguntar,
}

impl Permissao {
    /// Do estado que o Tauri devolve (`granted`, `denied`, `prompt`,
    /// `prompt-with-rationale`) para o da interface.
    #[must_use]
    pub fn do_sistema(estado: &str) -> Self {
        match estado {
            "granted" => Self::Concedida,
            "denied" => Self::Negada,
            _ => Self::Perguntar,
        }
    }
}

/// As duas permissões da voz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissoes {
    /// O microfone.
    pub microfone: Permissao,
    /// O aviso fixo da chamada (só pedido no Android 13+; no resto, `Concedida`).
    pub notificacoes: Permissao,
}

/// **As margens que o sistema ocupa** por cima do app (barra de status,
/// barra de navegação, recorte da câmera), em pixels CSS (dp no Android,
/// pontos no iOS). O app desenha de ponta a ponta, e o WebView do Android nem
/// sempre as põe no `env(safe-area-inset-*)`: a interface lê estas como
/// `--nativo-seguro-*` (combinado com o t19b).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Margens {
    /// Em cima.
    pub topo: f32,
    /// Embaixo.
    pub pe: f32,
    /// À esquerda.
    pub esq: f32,
    /// À direita.
    pub dir: f32,
    /// **A altura do teclado do sistema** por cima do app, a contar da borda
    /// de baixo da tela (inclui a barra de gestos), e `0` com ele fechado.
    ///
    /// O app desenha de ponta a ponta (`enableEdgeToEdge`), e nesse modo o
    /// Android não encolhe a janela quando o teclado abre: o WebView segue com
    /// a altura inteira, o `visualViewport` não muda e a caixa de escrever da
    /// sessão ficava atrás do teclado. A interface lê este número como
    /// `--nativo-teclado` e encolhe a sessão por ele (`celular-casca.js`).
    /// O iOS não o manda: lá o `visualViewport` já encolhe.
    #[serde(default)]
    pub teclado: f32,
}

/// O que vem do sistema para o Rust.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "tipo", rename_all = "kebab-case")]
pub enum Aviso {
    /// Um botão da notificação (ou do controle da tela bloqueada).
    Acao {
        /// `mudo` ou `sair`.
        acao: String,
    },
    /// O sistema cortou ou devolveu o microfone.
    Microfone {
        /// `cortado` ou `devolvido`.
        estado: String,
        /// `ligacao`, `outro-app`, `sistema` ou `desconhecido`.
        motivo: String,
    },
    /// O app foi para o fundo, ou voltou para a frente.
    Vista {
        /// `frente` ou `fundo`.
        estado: String,
    },
    /// As margens do sistema mudaram (a tela girou, a barra apareceu).
    Margens(Margens),
}

// Público para o símbolo do método nativo sair na biblioteca do app (o Java o
// procura pelo nome); ninguém o chama pelo Rust.
#[cfg(target_os = "android")]
#[doc(hidden)]
pub mod jni_inicio;
// O mesmo motivo do de cima: os métodos nativos da tela (`NativoDaTela`).
#[cfg(target_os = "android")]
#[doc(hidden)]
pub mod jni_tela;
mod tela;
pub use tela::{ouvir_a_tela, CodificacaoDaTela, OuvinteDaTela};
#[cfg(mobile)]
mod movel;
#[cfg(mobile)]
pub use movel::Celular;

/// No computador não há sistema a quem pedir nada: tudo responde «pronto».
#[cfg(desktop)]
pub struct Celular<R: Runtime>(std::marker::PhantomData<fn() -> R>);

#[cfg(desktop)]
impl<R: Runtime> Celular<R> {
    /// Nada a ligar.
    ///
    /// # Errors
    ///
    /// Nunca.
    pub fn entrar_na_chamada(&self, _chamada: &Chamada) -> Result<(), String> {
        Ok(())
    }
    /// Nada a desligar.
    ///
    /// # Errors
    ///
    /// Nunca.
    pub fn sair_da_chamada(&self) -> Result<(), String> {
        Ok(())
    }
    /// Tudo concedido.
    ///
    /// # Errors
    ///
    /// Nunca.
    pub fn permissoes(&self) -> Result<Permissoes, String> {
        Ok(Permissoes {
            microfone: Permissao::Concedida,
            notificacoes: Permissao::Concedida,
        })
    }
    /// O mesmo de [`Self::permissoes`].
    ///
    /// # Errors
    ///
    /// Nunca.
    pub async fn pedir_permissoes(&self, _quais: &[String]) -> Result<Permissoes, String> {
        self.permissoes()
    }
    /// Nada a abrir.
    ///
    /// # Errors
    ///
    /// Nunca.
    pub fn abrir_ajustes(&self) -> Result<(), String> {
        Ok(())
    }
    /// Ninguém avisa nada.
    pub fn ouvir(&self, _ouvinte: impl Fn(Aviso) + Send + Sync + 'static) {}
}

/// O plugin. O app o registra e depois usa `app.state::<Celular<R>>()`.
#[must_use]
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("seele-celular")
        .setup(|app, api| {
            use tauri::Manager as _;
            #[cfg(mobile)]
            app.manage(movel::registrar(api)?);
            #[cfg(desktop)]
            {
                let _ = api;
                app.manage(Celular::<R>(std::marker::PhantomData));
            }
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_estado_do_sistema_vira_o_da_interface() {
        assert_eq!(Permissao::do_sistema("granted"), Permissao::Concedida);
        assert_eq!(Permissao::do_sistema("denied"), Permissao::Negada);
        assert_eq!(Permissao::do_sistema("prompt"), Permissao::Perguntar);
        assert_eq!(
            Permissao::do_sistema("prompt-with-rationale"),
            Permissao::Perguntar
        );
    }

    #[test]
    fn os_avisos_do_sistema_chegam_pelo_tipo() {
        let acao: Aviso = serde_json::from_str(r#"{"tipo":"acao","acao":"mudo"}"#).unwrap();
        assert_eq!(
            acao,
            Aviso::Acao {
                acao: "mudo".into()
            }
        );
        let mic: Aviso =
            serde_json::from_str(r#"{"tipo":"microfone","estado":"cortado","motivo":"ligacao"}"#)
                .unwrap();
        assert!(matches!(mic, Aviso::Microfone { .. }));
        let vista: Aviso = serde_json::from_str(r#"{"tipo":"vista","estado":"fundo"}"#).unwrap();
        assert_eq!(
            vista,
            Aviso::Vista {
                estado: "fundo".into()
            }
        );
        // O Kotlin manda as margens no mesmo canal, com a chave `tipo` ao lado.
        let margens: Aviso =
            serde_json::from_str(r#"{"tipo":"margens","topo":24.0,"pe":48,"esq":0,"dir":29.5}"#)
                .unwrap();
        assert_eq!(
            margens,
            Aviso::Margens(Margens {
                topo: 24.0,
                pe: 48.0,
                esq: 0.0,
                dir: 29.5,
                teclado: 0.0,
            })
        );
        // O teclado vem do Android; o iOS não o manda, e ele vale zero.
        let com_teclado: Aviso = serde_json::from_str(
            r#"{"tipo":"margens","topo":52,"pe":24,"esq":0,"dir":0,"teclado":336.5}"#,
        )
        .unwrap();
        assert_eq!(
            com_teclado,
            Aviso::Margens(Margens {
                topo: 52.0,
                pe: 24.0,
                esq: 0.0,
                dir: 0.0,
                teclado: 336.5,
            })
        );
    }

    #[test]
    fn a_chamada_vai_em_camel_case() {
        let texto = serde_json::to_string(&Chamada {
            titulo: "Na chamada · Geral".into(),
            texto: "Casa".into(),
            mudo: true,
        })
        .unwrap();
        assert_eq!(
            texto,
            r#"{"titulo":"Na chamada · Geral","texto":"Casa","mudo":true}"#
        );
    }
}
