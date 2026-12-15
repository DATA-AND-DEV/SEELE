#!/bin/sh
# Gera o app do SEELE para iOS sem o `cargo tauri ios build`:
#
#   sh apps/seele-app/celular/gerar-ios.sh simulador
#   EQUIPE=<team id> ID=tech.datadev.seele.<voce> \
#     sh apps/seele-app/celular/gerar-ios.sh iphone
#
# Por que não o da CLI: o `cargo tauri ios build` recusa compilar quando o
# runtime do Simulador da mesma versão do SDK não está instalado («Xcode
# Simulator SDK 27.2 is not installed», com o runtime 27.0 aqui), e a fase
# «Build Rust Code» do projeto Xcode (`cargo tauri ios xcode-script`) só
# funciona com um `cargo tauri ios dev|build` aberto, que entrega as opções a
# ela por um WebSocket. Este script faz as duas metades à mão:
#
#   1. compila a biblioteca do app (`libseele_celular.a`) com a feature
#      `tauri/custom-protocol`: a página vai dentro do app, como no build da
#      CLI (sem ela o app procura um servidor de desenvolvimento no Mac);
#   2. põe a biblioteca onde o projeto a espera (`Externals/arm64/<config>`) e
#      roda o `xcodebuild` com um `cargo` de passagem que pula só o
#      `tauri ios xcode-script`.
#
# simulador: testado (Xcode 27.2, runtime iOS 27.0). Instalar e abrir:
#   xcrun simctl install booted <app> && xcrun simctl launch booted tech.datadev.seele
# iphone: NÃO testado aqui (não há iPhone nesta máquina). Precisa do Apple ID
#   no Xcode (Settings › Accounts), da equipe (EQUIPE, o Team ID de 10
#   letras) e de um identificador só seu (ID). Instalar:
#   xcrun devicectl device install app --device <iPhone> <app>
set -eu

MODO=${1:?use: gerar-ios.sh simulador|iphone}
AQUI=$(cd "$(dirname "$0")" && pwd)
RAIZ=$(cd "$AQUI/../../.." && pwd)
CONFIG=debug
PASTA=${PASTA_DO_BUILD:-$RAIZ/target/ios-xcode}
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3} IPHONEOS_DEPLOYMENT_TARGET=15.0

case "$MODO" in
  simulador)
    ALVO=aarch64-apple-ios-sim
    set -- -sdk iphonesimulator -destination 'generic/platform=iOS Simulator'
    ;;
  iphone)
    ALVO=aarch64-apple-ios
    : "${EQUIPE:?EQUIPE=<Team ID da equipe pessoal>}" "${ID:?ID=<identificador só seu>}"
    set -- -sdk iphoneos -destination 'generic/platform=iOS' -allowProvisioningUpdates \
      CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM="$EQUIPE" PRODUCT_BUNDLE_IDENTIFIER="$ID"
    ;;
  *) echo "modo desconhecido: $MODO (simulador ou iphone)" >&2; exit 2 ;;
esac

cd "$RAIZ"
cargo xtask wasm-nativo
cargo build -p seele-celular --lib --target "$ALVO" --features tauri/custom-protocol
# O Xcode copia "assets" mesmo sem recursos extras. O Git não guarda a
# pasta vazia que o Tauri cria ao inicializar o projeto.
mkdir -p "$AQUI/gen/apple/assets" "$AQUI/gen/apple/Externals/arm64/$CONFIG"
cp "target/$ALVO/debug/libseele_celular.a" "$AQUI/gen/apple/Externals/arm64/$CONFIG/libapp.a"

PASSAGEM=$(mktemp -d)
trap 'rm -rf "${PASSAGEM:?}"' EXIT
CARGO_DE_VERDADE=$(command -v cargo)
cat >"$PASSAGEM/cargo" <<EOF
#!/bin/sh
# A biblioteca já foi compilada acima: a fase do Xcode não tem o que fazer.
if [ "\$1" = tauri ] && [ "\$2" = ios ] && [ "\$3" = xcode-script ]; then exit 0; fi
exec "$CARGO_DE_VERDADE" "\$@"
EOF
chmod +x "$PASSAGEM/cargo"

PATH="$PASSAGEM:$PATH" xcodebuild -project "$AQUI/gen/apple/seele-celular.xcodeproj" \
  -scheme seele-celular_iOS -configuration "$CONFIG" ARCHS=arm64 ONLY_ACTIVE_ARCH=YES \
  -derivedDataPath "$PASTA" "$@" build

APP=$(find "$PASTA/Build/Products" -maxdepth 2 -name 'SEELE.app' -path "*$CONFIG-iphone*" | head -1)
echo
echo "Pronto: $APP"
