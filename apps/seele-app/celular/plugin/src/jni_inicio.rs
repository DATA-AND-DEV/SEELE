//! **O que o Rust precisa do Android antes da primeira chamada**, e que o
//! Tauri não entrega: a máquina Java e o `Context` do app.
//!
//! Dois crates do caminho da voz pedem isso, cada um no seu canto:
//!
//! - o `cpal` (AAudio) lista os aparelhos de som pelo `AudioManager` do Java, e
//!   acha a máquina Java pelo `ndk-context`. Sem ele, a thread que abre o áudio
//!   entra em pânico («android context was not initialized») e a sala fica muda;
//! - o `rustls-platform-verifier`, que o `reqwest` usa para conferir os
//!   certificados pelo Android (as contas, o ponto de encontro, a nuvem). Sem
//!   ele, cada conexão HTTPS entra em pânico («Expect rustls-platform-verifier
//!   to be initialized»). A metade Kotlin dele vem do repositório maven que o
//!   próprio crate traz (`gen/android/build.gradle.kts`).
//!
//! Quem chama é o `SeeleCelularPlugin` (Kotlin), ao nascer, com o `Context` da
//! aplicação: antes de o Rust do app pedir qualquer coisa ao plugin.
//!
//! # O `unsafe` daqui
//!
//! É o único deste crate. O workspace proíbe `unsafe` (`forbid`); este crate
//! declara o próprio bloco de lints com `unsafe_code = "deny"`, como o
//! `seele-video` (ADR 0041), e o `allow` está **nesta linha e em nenhuma
//! outra**. Duas coisas pedem: exportar o método nativo com o nome que o Java
//! procura (`no_mangle`), e entregar ao `ndk-context` os dois ponteiros crus, que
//! é a única forma que ele aceita.
#![allow(unsafe_code)]

use std::sync::Once;

use jni::errors::LogErrorAndDefault;
use jni::objects::JObject;
use jni::EnvUnowned;

/// Uma vez por processo: a `Activity` renasce (girar a tela, voltar do fundo)
/// e o plugin com ela, mas a máquina Java e a aplicação são as mesmas. O
/// `ndk-context` recusa uma segunda inicialização.
static UMA_VEZ: Once = Once::new();

/// `SeeleCelularPlugin.iniciarNativo(contexto)`, no Kotlin.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tech_datadev_seele_celular_SeeleCelularPlugin_iniciarNativo<'caller>(
    mut env: EnvUnowned<'caller>,
    _plugin: JObject<'caller>,
    contexto: JObject<'caller>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        if UMA_VEZ.is_completed() {
            return Ok(());
        }
        let maquina = env.get_java_vm()?;
        // A referência global nunca é solta: o `ndk-context` guarda o ponteiro
        // até o processo acabar, e é isso que ela garante.
        let aplicacao = env.new_global_ref(&contexto)?.into_raw();
        UMA_VEZ.call_once(|| {
            // SAFETY: os dois ponteiros vêm da própria máquina Java, vivos
            // pelo processo inteiro (a máquina é uma só; a referência global
            // acima nunca é solta), e o `Once` garante uma chamada só, que é o
            // contrato do `ndk-context`.
            unsafe {
                ndk_context::initialize_android_context(maquina.get_raw().cast(), aplicacao.cast());
            }
        });
        rustls_platform_verifier::android::init_with_env(env, contexto)?;
        tracing::info!(
            "o Android entregou a máquina Java ao áudio e à conferência de certificados"
        );
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}
