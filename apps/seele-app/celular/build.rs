//! O `tauri-build` do casco do celular.
//!
//! Sem a conferência do WASM nativo que o `build.rs` do desktop faz: aquela
//! prende o `seele_web.wasm` da chamada pessoal no build de release do
//! computador.
//!
//! **Fora do Android e do iOS a biblioteca sai vazia** (`seele_celular_vazio`,
//! lida no topo do `src/main.rs`): o pacote é membro do workspace, e sem isto
//! o `cargo build --workspace` do computador compilaria o app duas vezes.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(seele_celular_vazio)");
    let alvo = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if alvo != "android" && alvo != "ios" {
        println!("cargo::rustc-cfg=seele_celular_vazio");
    }
    tauri_build::build();
}
