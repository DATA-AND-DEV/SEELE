//! O plugin não tem comando que a página chame: quem fala com ele é o Rust do
//! app (`src/celular.rs` do `seele-app`). A lista vazia diz isso ao Tauri, e a
//! capacidade da janela não precisa abrir nada para ele.
const COMMANDS: &[&str] = &[];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .ios_path("ios")
        .build();
}
