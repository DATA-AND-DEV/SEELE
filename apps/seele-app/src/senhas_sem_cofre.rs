//! `senhas.rs` onde não há cofre ligado (o app do celular): nada é guardado, e a
//! caixa de lembrar não aparece.
use zeroize::Zeroizing;

pub(crate) async fn ler(_: &str, _: &str) -> Option<Zeroizing<String>> {
    None
}

pub(crate) async fn assentar(_: &str, _: &str, _: Zeroizing<String>, _: bool) {}

pub(crate) async fn ha(_: &str, _: &str) -> bool {
    false
}

pub(crate) async fn esquecer(_: &str, _: &str) -> bool {
    false
}

pub(crate) async fn esquecer_com_o_servidor(_: &str, _: &str) {}

pub(crate) async fn terminar_de_esquecer(_: String) {}

pub(crate) async fn esquecer_as_desta_pessoa(_: &str) -> bool {
    true
}

#[tauri::command]
pub(crate) async fn lembra_senhas() -> bool {
    false
}
