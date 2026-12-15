// swift-tools-version:5.5
// A biblioteca iOS do plugin `seele-celular`: a sessão de áudio da chamada.
// O nome do pacote é o do crate: é por ele que o `tauri-plugin` o liga ao app.

import PackageDescription

let package = Package(
  name: "tauri-plugin-seele-celular",
  platforms: [
    .macOS(.v10_13),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "tauri-plugin-seele-celular",
      type: .static,
      targets: ["tauri-plugin-seele-celular"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "tauri-plugin-seele-celular",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)
