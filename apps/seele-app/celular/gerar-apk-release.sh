#!/bin/sh
# Gera o .apk de RELEASE do SEELE para Android: só arm64 (todo celular Android
# vendido desde 2019), com LTO e sem símbolos, assinado pela chave que estiver
# no keystore.properties.
#
#   sh apps/seele-app/celular/gerar-apk-release.sh
#
# A chave: a definitiva do dono, criada por `criar-chave-android.sh`
# (~/.seele-android/keystore.properties). Enquanto ela não existir, a de teste:
#
#   SEELE_ANDROID_ASSINATURA=~/.seele-android/keystore-teste.properties \
#     sh apps/seele-app/celular/gerar-apk-release.sh
#
# Um .apk assinado pela chave de teste não atualiza por cima de um assinado
# pela definitiva (nem o contrário): troca de chave é desinstalar e instalar.
#
# O LTO, uma unidade de código e o strip valem só para este build (variáveis
# CARGO_PROFILE_RELEASE_*): o perfil de release do desktop fica como está.
set -eu

AQUI=$(cd "$(dirname "$0")" && pwd)
PROPRIEDADES="${SEELE_ANDROID_ASSINATURA:-$HOME/.seele-android/keystore.properties}"
if [ ! -r "$PROPRIEDADES" ]; then
  echo "Sem chave em $PROPRIEDADES: rode criar-chave-android.sh, ou aponte" >&2
  echo "SEELE_ANDROID_ASSINATURA para a chave de teste." >&2
  exit 1
fi
export SEELE_ANDROID_ASSINATURA="$PROPRIEDADES"

export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_STRIP=symbols
export CARGO_PROFILE_RELEASE_DEBUG=false

cd "$AQUI"
cargo tauri android build --apk --target aarch64 --split-per-abi

APK=$(find gen/android/app/build/outputs/apk -path '*release*' -name '*.apk' | head -1)
echo
echo "Pronto: $AQUI/$APK"
ls -lh "$APK" | awk '{print "Tamanho:", $5}'
