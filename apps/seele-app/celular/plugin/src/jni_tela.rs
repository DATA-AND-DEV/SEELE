//! **Os métodos nativos da tela do Android** (`NativoDaTela`, em
//! `TelaDoCelular.kt`): os quadros H.264 do codificador de hardware, o som do
//! AudioPlaybackCapture e o aviso de que a captura parou.
//!
//! Tudo o que chega daqui vai a quem o app registrou em
//! [`crate::ouvir_a_tela`]; sem ouvinte, o quadro é recusado (-1) e o som é
//! largado. É o mesmo `unsafe` de `jni_inicio.rs`, e só o atributo: o nome do
//! símbolo tem de ser o que a máquina Java procura (`#[unsafe(no_mangle)]`).
#![allow(unsafe_code)]

use jni::errors::LogErrorAndDefault;
use jni::objects::{JByteArray, JClass, JShortArray, JString};
use jni::sys::{jboolean, jint};
use jni::EnvUnowned;

/// `NativoDaTela.quadro(bytes, chave)`: quantos quadros estão na fila, ou -1.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tech_datadev_seele_celular_NativoDaTela_quadro<'caller>(
    mut env: EnvUnowned<'caller>,
    _classe: JClass<'caller>,
    bytes: JByteArray<'caller>,
    chave: jboolean,
) -> jint {
    env.with_env(|env| -> jni::errors::Result<jint> {
        let bytes = env.convert_byte_array(&bytes)?;
        let na_fila = crate::tela::entregar_quadro(chave, bytes);
        Ok(na_fila.map_or(-1, |n| jint::try_from(n).unwrap_or(jint::MAX)))
    })
    .resolve::<LogErrorAndDefault>()
}

/// `NativoDaTela.som(amostras, quantos, taxa, canais)`: 16 bits intercaladas.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tech_datadev_seele_celular_NativoDaTela_som<'caller>(
    mut env: EnvUnowned<'caller>,
    _classe: JClass<'caller>,
    amostras: JShortArray<'caller>,
    quantos: jint,
    taxa: jint,
    canais: jint,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let quantos = usize::try_from(quantos).unwrap_or(0);
        let mut som = vec![0_i16; quantos];
        amostras.get_region(env, 0, &mut som)?;
        crate::tela::entregar_som(
            &som,
            u32::try_from(taxa).unwrap_or(0),
            u16::try_from(canais).unwrap_or(0),
        );
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

/// `NativoDaTela.parou(motivo)`: a captura caiu sem o Rust pedir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tech_datadev_seele_celular_NativoDaTela_parou<'caller>(
    mut env: EnvUnowned<'caller>,
    _classe: JClass<'caller>,
    motivo: JString<'caller>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let motivo = motivo.try_to_string(env)?;
        crate::tela::avisar_que_parou(&motivo);
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}
