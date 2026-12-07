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

## `tao` 0.35.3

A versão de crates.io, sem mudança nenhuma além de uma linha em
`src/platform_impl/ios/view.rs` (`configuration_for_connecting_scene_session`):
`Retained::as_ptr(&config)` virou `Retained::autorelease_ptr(config)`.

**Por quê.** Com o ciclo de vida por cena ligado (o `Info.ios.plist` explica),
o delegate do tao entrega ao UIKit a configuração da cena. A 0.35.3 devolvia o
ponteiro e soltava o objeto no fim da função: o UIKit retinha um objeto já
liberado. No Simulador (build de depuração) passava por sorte; no iPhone de
verdade (iPhone 16 Pro Max, iOS 27.2.1, build release) o app fechava ao abrir,
todas as vezes, com SIGSEGV em `objc_retain` dentro de
`-[UIApplication _connectUISceneFromFBSScene:transitionContext:]` (seis
relatórios em 07/12/2026). O tao 0.37 já faz o autorelease; o
`tauri-runtime-wry` 2.11 ainda pede o 0.35, e não há 0.35.4.

O patch vale para o workspace inteiro (o desktop usa o mesmo tao), mas a linha
só existe no código do iOS.

**Quando tirar.** Quando o Tauri usado aqui pedir um tao com a correção
(0.37 ou mais novo), apague a pasta, a linha do `[patch.crates-io]` e a do
`exclude` no `Cargo.toml` da raiz.
