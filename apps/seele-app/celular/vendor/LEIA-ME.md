# Cópias de dependências do casco do celular

## `swift-rs` 1.0.7

A versão de crates.io, sem mudança nenhuma além de uma linha em
`src-rs/build.rs` (`swift build` passa a receber `--build-system native`) e de
um `#![allow]` em `src-rs/lib.rs` para os dois avisos que o rustc 1.97 dá nela:
vinda de crates.io ela tinha o `--cap-lints`; como dependência por caminho, não.

**Por quê.** O Tauri compila a sua parte Swift (e a dos plugins, inclusive o
`seele-celular`) pelo `swift-rs`, que chama `swift build --sdk <iOS> -Xswiftc
-target <ios>`. Desde o Swift 6.2 (Xcode 26) o padrão do SwiftPM é o motor novo,
`swiftbuild`, que ignora esses dois e compila contra o SDK do macOS: o build do
iOS falha com `using sysroot for 'macOS 27.2' but targeting
'arm64-apple-ios13.0.0-simulator'` e `unable to resolve module dependency:
'UIKit'`. Medido aqui com o Xcode 27.2 (Swift 6.4.2). O motor antigo
(`native`, «deprecated») respeita os dois e compila.

**Quando tirar.** Quando o `swift-rs` publicado passar o SDK de um jeito que o
`swiftbuild` respeite (ou o Tauri deixar de usá-lo), apague esta pasta, o
`[patch.crates-io]` e o `exclude` do `Cargo.toml` da raiz. Se o SwiftPM remover
o `native` antes disso, o sintoma é o mesmo erro acima, agora com «unknown
build system».
