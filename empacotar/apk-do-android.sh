# shellcheck shell=sh
# Para ser carregado com `.` (pelo `publicar.sh`): diz se um `.apk` é o do
# Android **de produção** desta versão, antes de ele ir a um release.
#
# **Por quê.** O Android aceita um `.apk` como atualização do SEELE instalado
# só quando ele vem assinado pelo **mesmo certificado**. Um `.apk` assinado pela
# chave de teste (`keystore-teste.properties`, «CN=SEELE teste») que fosse ao
# release prenderia quem o instalasse a ela: a primeira versão assinada pela
# definitiva não instalaria por cima, e a pessoa teria de desinstalar e perder
# os dados do app. O mesmo vale ao contrário. Por isso só passa o `.apk`
# assinado pela chave definitiva, a de `apps/seele-app/celular/criar-chave-android.sh`.
#
# O que se confere, com as ferramentas do Android SDK (build-tools):
# - `apksigner verify --print-certs`: a assinatura é válida, há **um**
#   signatário, e o DN dele é o da chave definitiva (`DN_DA_CHAVE_DEFINITIVA`),
#   nunca o da de teste nem a de depuração do Android. Com
#   `SEELE_ANDROID_CERTIFICADO_SHA256` no ambiente, o certificado também tem de
#   ser exatamente aquele (o DN se repete numa chave nova; o certificado, não);
# - `aapt2 dump badging`: o pacote é `tech.datadev.seele`, o versionName é a
#   versão publicada e o versionCode é o que o Tauri calcula dela
#   (maior × 1 000 000 + menor × 1 000 + correção: 2.0.7 → 2000007).
#
# O `.apk` não tem `.sig` do atualizador e não entra no latest.json: no Android
# a versão nova se instala por cima, à mão, e não pelo atualizador do Tauri.

# O DN que `criar-chave-android.sh` grava na chave definitiva.
DN_DA_CHAVE_DEFINITIVA="CN=SEELE, O=DataDev, C=BR"
PACOTE_DO_ANDROID="tech.datadev.seele"

# O versionCode que o Tauri dá a uma versão x.y.z. Volta 1 para o que não é
# x.y.z: um sufixo (`-1`) não muda o versionCode, e dois `.apk` com o mesmo
# código não se distinguem no Android.
codigo_de_versao_do_android() {
    printf '%s\n' "$1" | awk -F. '
        NF == 3 && $1 ~ /^[0-9]+$/ && $2 ~ /^[0-9]+$/ && $3 ~ /^[0-9]+$/ && $2 < 1000 && $3 < 1000 {
            printf "%d\n", $1 * 1000000 + $2 * 1000 + $3
            achou = 1
        }
        END { exit achou ? 0 : 1 }'
}

# O caminho de uma ferramenta do build-tools: a do PATH, ou a do build-tools
# mais novo de $ANDROID_HOME, $ANDROID_SDK_ROOT ou ~/Library/Android/sdk.
ferramenta_do_android() {
    if command -v "$1" >/dev/null 2>&1; then
        command -v "$1"
        return 0
    fi
    for fa_sdk in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "${HOME:-}/Library/Android/sdk"; do
        [ -n "$fa_sdk" ] && [ -d "$fa_sdk/build-tools" ] || continue
        fa_versao=$(ls -1 "$fa_sdk/build-tools" 2>/dev/null | sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1)
        if [ -n "$fa_versao" ] && [ -x "$fa_sdk/build-tools/$fa_versao/$1" ]; then
            printf '%s\n' "$fa_sdk/build-tools/$fa_versao/$1"
            return 0
        fi
    done
    return 1
}

#   conferir_apk_do_android <arquivo .apk> <versão>
#
# Devolve 0 e deixa o SHA-256 do certificado em `APK_CERTIFICADO_SHA256`
# quando o `.apk` é o de produção desta versão; 1 com o porquê na saída de erro.
conferir_apk_do_android() {
    APK_CERTIFICADO_SHA256=""
    cad_apk="$1"
    cad_nome=$(basename "$1")
    if [ ! -f "$cad_apk" ] || [ -L "$cad_apk" ]; then
        printf '%s não é um arquivo regular.\n' "$cad_nome" >&2
        return 1
    fi
    if ! cad_codigo=$(codigo_de_versao_do_android "$2"); then
        printf 'a versão %s não vira versionCode do Android (espero x.y.z, sem sufixo).\n' "$2" >&2
        return 1
    fi
    if ! cad_apksigner=$(ferramenta_do_android apksigner) || ! cad_aapt2=$(ferramenta_do_android aapt2); then
        printf '%s\n' \
            "conferir o .apk precisa do apksigner e do aapt2 (build-tools do Android SDK)," \
            "e não os achei no PATH, em \$ANDROID_HOME, em \$ANDROID_SDK_ROOT nem em ~/Library/Android/sdk." >&2
        return 1
    fi
    # O apksigner roda em Java. O /usr/bin/java do macOS é um atalho que só
    # funciona com um JDK instalado; o do Homebrew é o mesmo que o
    # criar-chave-android.sh usa.
    cad_caminho="$PATH"
    if ! java -version >/dev/null 2>&1 && [ -x /opt/homebrew/opt/openjdk@17/bin/java ]; then
        cad_caminho="/opt/homebrew/opt/openjdk@17/bin:$PATH"
    fi
    if ! cad_certs=$(PATH="$cad_caminho" "$cad_apksigner" verify --print-certs "$cad_apk" 2>&1); then
        printf 'o apksigner não aceitou a assinatura de %s:\n%s\n' "$cad_nome" "$(printf '%s' "$cad_certs" | head -c 400)" >&2
        return 1
    fi
    cad_dns=$(printf '%s\n' "$cad_certs" | sed -n 's/^Signer #[0-9]* certificate DN: //p')
    cad_quantos=$(printf '%s' "$cad_dns" | grep -c . || true)
    if [ "$cad_quantos" != 1 ]; then
        printf '%s tem %s signatários; o de produção tem exatamente um, a chave definitiva.\n' "$cad_nome" "$cad_quantos" >&2
        return 1
    fi
    case "$cad_dns" in
        *[Tt][Ee][Ss][Tt]* | *"Android Debug"*)
            printf '%s\n' \
                "$cad_nome está assinado pela chave de TESTE ou de depuração ($cad_dns)." \
                "Um .apk assim no release prende quem o instalar a essa chave: a versão assinada pela" \
                "definitiva não instalaria por cima. Gere-o com a chave definitiva (criar-chave-android.sh" \
                "e gerar-apk-release.sh, sem SEELE_ANDROID_ASSINATURA apontando para a de teste)." >&2
            return 1
            ;;
    esac
    if [ "$cad_dns" != "$DN_DA_CHAVE_DEFINITIVA" ]; then
        printf '%s está assinado por «%s», e a chave definitiva é «%s».\n' "$cad_nome" "$cad_dns" "$DN_DA_CHAVE_DEFINITIVA" >&2
        return 1
    fi
    cad_sha=$(printf '%s\n' "$cad_certs" | sed -n 's/^Signer #1 certificate SHA-256 digest: //p' | tr 'A-F' 'a-f')
    if [ -z "$cad_sha" ]; then
        printf 'o apksigner não disse o SHA-256 do certificado de %s.\n' "$cad_nome" >&2
        return 1
    fi
    if [ -n "${SEELE_ANDROID_CERTIFICADO_SHA256:-}" ]; then
        cad_fixado=$(printf '%s' "$SEELE_ANDROID_CERTIFICADO_SHA256" | tr 'A-F' 'a-f' | tr -d ': ')
        if [ "$cad_sha" != "$cad_fixado" ]; then
            printf '%s\n' \
                "o certificado de $cad_nome não é o fixado em SEELE_ANDROID_CERTIFICADO_SHA256:" \
                "  no .apk: $cad_sha" \
                "  fixado:  $cad_fixado" >&2
            return 1
        fi
    fi
    if ! cad_badging=$("$cad_aapt2" dump badging "$cad_apk" 2>&1); then
        printf 'o aapt2 não leu %s:\n%s\n' "$cad_nome" "$(printf '%s' "$cad_badging" | head -c 400)" >&2
        return 1
    fi
    cad_linha=$(printf '%s\n' "$cad_badging" | grep '^package: ' | head -n 1)
    cad_pacote=$(printf '%s\n' "$cad_linha" | sed -n "s/^package: name='\([^']*\)'.*/\1/p")
    cad_vcodigo=$(printf '%s\n' "$cad_linha" | sed -n "s/.* versionCode='\([^']*\)'.*/\1/p")
    cad_vnome=$(printf '%s\n' "$cad_linha" | sed -n "s/.* versionName='\([^']*\)'.*/\1/p")
    if [ "$cad_pacote" != "$PACOTE_DO_ANDROID" ] || [ "$cad_vnome" != "$2" ] || [ "$cad_vcodigo" != "$cad_codigo" ]; then
        printf '%s\n' \
            "$cad_nome não é o SEELE $2 para Android:" \
            "  pacote:      «${cad_pacote}» (espero «${PACOTE_DO_ANDROID}»)" \
            "  versionName: «${cad_vnome}» (espero «${2}»)" \
            "  versionCode: «${cad_vcodigo}» (espero «${cad_codigo}»)" >&2
        return 1
    fi
    APK_CERTIFICADO_SHA256="$cad_sha"
}
