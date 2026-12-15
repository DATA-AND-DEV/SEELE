#!/bin/sh
# Prévia local no Mac com Apple Silicon. Execute "preparar" ao mudar a UI.
# Sem argumentos, abre o Mac e o iPhone de 440 pt. "celular-menor" abre
# só o iPhone de 375 pt. O Mac e cada simulador têm perfis de teste próprios.
set -eu
umask 077
cd "$(dirname "$0")/.."
raiz=$(pwd -P)
destino="$raiz/target/telas-mac"
desktop="$destino/seele-app"
celular="$raiz/target/ios-xcode/Build/Products/debug-iphonesimulator/SEELE.app"
modo=${1:-ambos}

falhar() {
    printf '%s\n' "$1" >&2
    exit 1
}

uso="Uso: sh tools/telas-mac.sh [preparar|desktop|celular|celular-menor|ambos]"
test "$#" -le 1 || falhar "$uso"
case "$modo" in
    desktop|ambos) abrir_mac=sim ;;
    preparar|celular|celular-menor) abrir_mac=nao ;;
    *) falhar "$uso" ;;
esac
mkdir -p "$destino"

if [ "$modo" = preparar ]; then
    # O gerador do simulador também prepara o WASM que o desktop incorpora.
    unset CARGO_TARGET_DIR PASTA_DO_BUILD TAURI_CONFIG SEELE_VERSAO
    export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3} CARGO_PROFILE_DEV_DEBUG=0
    # O servidor local de teste só existe com as verificações de debug.
    export CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=true
    sh apps/seele-app/celular/gerar-ios.sh simulador
    test -x "$celular/SEELE" || falhar "O Xcode não gerou o app do simulador."
    cargo build --locked -p seele-app --features tauri/custom-protocol,aparelho-de-mentira
    # Um 'cargo test' futuro pode substituir o executável de target/debug.
    cp target/debug/seele-app "$desktop.novo"
    mv "$desktop.novo" "$desktop"
    printf '%s\n' "Pronto. Para abrir os dois, rode sh tools/telas-mac.sh"
    exit 0
fi

preparar="Rode sh tools/telas-mac.sh preparar antes de abrir."
if [ "$abrir_mac" = sim ]; then
    test -x "$desktop" || falhar "$preparar"
    if ps -ax -o comm= | grep -Fqx "$desktop"; then
        falhar "O desktop desta prévia já está aberto. Para abrir só o iOS, rode sh tools/telas-mac.sh celular."
    fi
fi
if [ "$modo" != desktop ]; then
    test -x "$celular/SEELE" || falhar "$preparar"
    dev=$(xcode-select -p)
    hub="$dev/../Applications/DeviceHub.app"
    simulador="$dev/Applications/Simulator.app"
    if [ ! -d "$hub" ] && [ ! -d "$simulador" ]; then
        falhar "O Xcode selecionado não tem Device Hub nem Simulator."
    fi
    # Nunca use 'booted', que pode escolher um aparelho de outro projeto.
    nome="SEELE 207 Telas"
    arquivo="$destino/simulador"
    tipo=com.apple.CoreSimulator.SimDeviceType.iPhone-16-Pro-Max
    if [ "$modo" = celular-menor ]; then
        nome="SEELE 207 Telas SE"
        arquivo="$destino/simulador-se"
        tipo=com.apple.CoreSimulator.SimDeviceType.iPhone-SE-3rd-generation
    fi
    if [ ! -f "$arquivo" ]; then
        id=$(xcrun simctl create "$nome" "$tipo")
        printf '%s\n' "$id" >"$arquivo"
    fi
    id=$(cat "$arquivo")
    xcrun simctl list devices available -j | python3 -c '
import json, sys
nome, udid, tipo = sys.argv[1:]
devices = json.load(sys.stdin)["devices"]
sys.exit(not any(d["udid"] == udid and d["name"] == nome and d.get("deviceTypeIdentifier") == tipo
                 for group in devices.values() for d in group))
' "$nome" "$id" "$tipo" || falhar "O simulador de teste salvo em $arquivo não está disponível. Nenhum outro será usado."
    xcrun simctl bootstatus "$id" -b
    pacote=tech.datadev.seele
    instalado=$(xcrun simctl get_app_container "$id" "$pacote" app 2>/dev/null || true)
    if [ -z "$instalado" ] || ! diff -qr "$celular" "$instalado" >/dev/null; then
        xcrun simctl install "$id" "$celular"
    fi
    SIMCTL_CHILD_SEELE_MODO_LOCAL=1 xcrun simctl launch "$id" "$pacote"
    if [ -d "$hub" ]; then
        open "$hub"
        printf 'No Device Hub, selecione “%s”.\n' "$nome"
    else
        open "$simulador" --args -CurrentDeviceUDID "$id"
    fi
fi

if [ "$abrir_mac" = sim ]; then
    export SEELE_HOME="$destino/perfil-mac" SEELE_WEBVIEW_DESCARTAVEL=1
    export SEELE_MODO_LOCAL=1 SEELE_AUDIO_DE_MENTIRA=1
    mkdir -p "$SEELE_HOME"
    exec "$desktop"
fi
