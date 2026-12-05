# O código do casco não mora aqui

A biblioteca do celular é o mesmo `../../src/main.rs` do app do computador
(ver `[lib] path` no `Cargo.toml` desta pasta e `src/celular.rs` do app). Esta
pasta existe só porque o projeto do Xcode que o `cargo tauri ios init` gera
(`gen/apple/project.yml`) aponta para `src/` ao lado do `Cargo.toml`, e o
`xcodegen` recusa um grupo de arquivos que não existe.
