#!/bin/sh
# Empacota o `.dmg` do macOS sem o GitHub Actions.
#
# Faz o mesmo que o job `macos` de `.github/workflows/release.yml`, com uma
# diferença deliberada: **só a arquitetura desta máquina**, sem universal.
#
#   ./empacotar/macos.sh 0.1.2
#
# O workflow compila para `aarch64` e `x86_64` e junta os dois com `lipo`,
# porque um `.dmg` publicado precisa rodar em Mac Intel também. Este script não:
# ele existe para quando o CI está indisponível e o pacote é para máquinas
# conhecidas. **Um `.dmg` feito aqui num Apple Silicon não abre num Mac Intel** —
# se o release for público, o alvo Intel tem que entrar, e a forma de fazer isso
# está no workflow.
#
# Para que o pacote saia atualizável, exporte a chave do projeto antes:
#
#   export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/seele.key)"
#   export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=…
#
# Sem ela sai o `.dmg` de sempre, para baixar à mão.
# `docs/assinatura-e-atualizacao.md` diz de onde a chave vem.
#
# O `.app` sai assinado com o certificado «SEELE Assinatura» quando ele está no
# chaveiro desta máquina (ou com a identidade de `APPLE_SIGNING_IDENTITY`), e
# ad-hoc, com um AVISO em negrito, quando não está. É o que faz a permissão de
# gravar a tela atravessar as atualizações: `empacotar/assinatura-do-mac.sh`
# diz por quê, e `empacotar/certificado/criar-certificado-seele.zsh` cria o
# certificado, uma vez, sem custo. Esse é o caminho `local`, e ele é **NÃO
# OFICIAL**: sem Developer ID e sem notarização, o Gatekeeper recusa o pacote.
#
# # A distribuição oficial: SEELE_MAC_ASSINATURA=oficial
#
#   export SEELE_MAC_ASSINATURA=oficial
#   export APPLE_SIGNING_IDENTITY='Developer ID Application: <nome> (<time>)'
#   export SEELE_MAC_TIME=<time>
#   export SEELE_MAC_PERFIL_NOTARIZACAO=<perfil do notarytool>
#   ./empacotar/macos.sh 2.0.7
#
# A ordem, e ela é o motivo deste modo existir — um tar recriado depois do
# grampo invalidaria a assinatura do atualizador, e um tar feito antes levaria
# um app sem tíquete:
#
#   1. confere identidade, time e credencial **antes** de compilar (falha
#      fechado: sem qualquer uma, nada compila);
#   2. o Tauri monta o `.app` (ad-hoc, com hardened runtime, sem pacote de
#      atualização) e o nosso passo o **reassina de dentro para fora** —
#      `seeled` e o que mais houver, depois o app —, com hardened runtime,
#      carimbo seguro e os direitos de cada binário;
#   3. notariza o app (ZIP), espera `Accepted`, guarda o registro, grampeia;
#   4. só então faz o tar do atualizador **do app grampeado** e o assina com a
#      chave do atualizador que já está nos clientes;
#   5. faz o DMG do **mesmo** app, assina, notariza, grampeia;
#   6. confere tudo de novo no tar extraído e no DMG montado.
#
# SEELE_MAC_ASSINATURA=ensaio faz a mesma ordem com ad-hoc e sem falar com a
# Apple: a notarização para com um aviso explícito, e os pacotes vão para
# `entrega-ensaio/`, que nenhum publicador lê.

set -eu

VERSAO="${1:-}"
if [ -z "$VERSAO" ]; then
    echo "uso: $0 <versão>    (por exemplo: $0 0.1.2)" >&2
    exit 1
fi

if ! printf '%s' "$VERSAO" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9]+)?$'; then
    echo "a versão «${VERSAO}» não serve para o instalador." >&2
    echo "Aceito: X.Y.Z, ou X.Y.Z-N com N só de dígitos." >&2
    exit 1
fi

RAIZ="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$RAIZ"
. "$RAIZ/empacotar/assinatura-do-mac.sh"

if ! MODO_DO_MAC=$(modo_da_assinatura_do_mac); then
    echo "SEELE_MAC_ASSINATURA=«${SEELE_MAC_ASSINATURA:-}» não é modo de assinatura." >&2
    echo "Aceito: local (o padrão, não oficial), oficial ou ensaio." >&2
    exit 1
fi
export MODO_DO_MAC
CONFIG_DE_ORIGEM="$RAIZ/apps/seele-app/tauri.conf.json"

# A identidade **antes** de qualquer compilação: uma variável que nomeia uma
# identidade que não existe para aqui, e não depois de vinte minutos de build.
case "$MODO_DO_MAC" in
    oficial)
        # Falha fechado: sem a Developer ID do time, sem a credencial de
        # notarização ou sem a chave do atualizador, nada compila. Tudo o que
        # é local primeiro (identidade, time, chave, minisign); a única
        # pergunta à Apple antes do build (`notarytool history`, só leitura)
        # vem por último.
        if ! exigir_assinatura_oficial_local_do_mac; then
            echo "" >&2
            echo "O fluxo oficial do macOS parou antes de compilar. Nada foi assinado nem enviado." >&2
            exit 1
        fi
        IDENTIDADE_DO_MAC="$IDENTIDADE_OFICIAL_SHA1"
        if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] || [ -z "$(chave_publica_do_atualizador "$CONFIG_DE_ORIGEM")" ]; then
            echo "o fluxo oficial exige o pacote de atualização assinado, e falta uma metade da chave:" >&2
            echo "a privada em TAURI_SIGNING_PRIVATE_KEY, ou a pública em plugins.updater.pubkey." >&2
            echo "Nada foi perguntado à Apple, compilado, assinado ou enviado." >&2
            exit 1
        fi
        if ! command -v minisign >/dev/null 2>&1; then
            echo "o fluxo oficial confere o .sig do atualizador com o minisign, e ele não está no PATH." >&2
            echo "Nada foi perguntado à Apple, compilado, assinado ou enviado." >&2
            exit 1
        fi
        if ! provar_credencial_de_notarizacao_do_mac; then
            echo "" >&2
            echo "O fluxo oficial do macOS parou antes de compilar. Nada foi assinado nem enviado." >&2
            exit 1
        fi
        ;;
    ensaio)
        if [ -n "${APPLE_SIGNING_IDENTITY:-}" ] && [ "$APPLE_SIGNING_IDENTITY" != "-" ]; then
            # Com a identidade real: assina com ela, sem carimbo e sem
            # notarizar. Prova a identidade e os direitos sem enviar nada.
            if ! resolver_identidade_oficial_do_mac; then
                echo "" >&2
                echo "O ensaio com identidade parou antes de compilar." >&2
                exit 1
            fi
            IDENTIDADE_DO_MAC="$IDENTIDADE_OFICIAL_SHA1"
            negrito_do_mac "ENSAIO do fluxo oficial com a Developer ID: sem carimbo, sem notarização, sem falar com a Apple."
        else
            IDENTIDADE_DO_MAC="-"
            negrito_do_mac "ENSAIO do fluxo oficial: ad-hoc + hardened runtime, sem falar com a Apple."
        fi
        aviso_nao_oficial_do_mac
        ;;
    *)
        if ! IDENTIDADE_DO_MAC=$(escolher_identidade_do_mac); then
            echo "APPLE_SIGNING_IDENTITY=«${APPLE_SIGNING_IDENTITY}» não está em nenhum chaveiro desta máquina." >&2
            echo "Confira com: security find-identity -p codesigning" >&2
            echo "Ou tire a variável para usar «${IDENTIDADE_DO_MAC_PADRAO}» (ou ad-hoc, sem ele)." >&2
            exit 1
        fi
        aviso_nao_oficial_do_mac
        if [ "$IDENTIDADE_DO_MAC" = "-" ]; then
            aviso_ad_hoc_do_mac
        else
            echo "→ o .app será assinado com «${IDENTIDADE_DO_MAC}»"
        fi
        ;;
esac
export IDENTIDADE_DO_MAC

ALVO="$(rustc -vV | sed -n 's/^host: //p')"
echo "→ alvo desta máquina: $ALVO"

# Absoluto de propósito. Aqui os `cd` acontecem só dentro de subshells, então o
# relativo funcionaria — mas o script irmão do Linux tinha exatamente esta linha
# em relativo, trocava de diretório antes de sair, e a restauração errava o alvo
# em silêncio, deixando a versão do release gravada no repositório. Não vale
# manter a fragilidade só porque neste arquivo ela ainda não disparou.
CONFIG="$RAIZ/apps/seele-app/tauri.conf.json"
cp "$CONFIG" "$CONFIG.original"
# A versão gravada é para o artefato, não para o repositório: um commit
# distraído fixaria no código o número de um release.
trap 'mv "$CONFIG.original" "$CONFIG"' EXIT INT TERM

python3 - "$VERSAO" "$CONFIG" <<'PY'
import json, os, pathlib, sys
caminho = pathlib.Path(sys.argv[2])
config = json.loads(caminho.read_text())
config["version"] = sys.argv[1]

# O pacote que o botão de atualizar baixa, quando esta máquina tem a chave do
# projeto. As duas metades ou nenhuma: a pública vive no repositório, em
# `plugins.updater.pubkey`, e a privada vem do ambiente. Ligar isto com só uma
# delas quebra o empacotamento no último passo.
privada = os.environ.get("TAURI_SIGNING_PRIVATE_KEY", "").strip()
publica = config.get("plugins", {}).get("updater", {}).get("pubkey", "").strip()
if privada and publica and os.environ.get("MODO_DO_MAC", "local") == "local":
    config["bundle"]["createUpdaterArtifacts"] = True
    print("→ com pacote de atualização")
elif privada and publica:
    # No oficial e no ensaio o pacote sai depois do grampo, feito por este
    # script, e não pelo Tauri (ver abaixo).
    pass
elif privada or publica:
    # Qual metade falta, e o que fazer — não só que falta uma.
    #
    # A mensagem antiga dizia «só metade da chave» e parava aí. Quem a lia sabia
    # que algo estava incompleto e não sabia o quê nem onde, o que é a mesma
    # falha que este produto passou o dia consertando na tela: a mensagem tem a
    # informação e não a entrega.
    if privada:
        print("→ a chave privada está no ambiente e a pública não está no "
              "tauri.conf.json (plugins.updater.pubkey).")
    else:
        print("→ a chave pública está no tauri.conf.json e a privada não está "
              "no ambiente. Para assinar:")
        print("→   export TAURI_SIGNING_PRIVATE_KEY=\"$(cat ~/.tauri/seele.key)\"")
        print("→   export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=…")
    print("→ Este .dmg funciona normal; ele só não serve de origem para atualização.")

# A identidade escolhida acima (`assinatura-do-mac.sh`). Escrita no arquivo, e
# não só na variável de ambiente, pelo mesmo motivo do `release.yml`:
# explícito não tem precedência para errar. Com `-` fica o ad-hoc que já está
# no arquivo.
modo = os.environ.get("MODO_DO_MAC", "local")
identidade = os.environ.get("IDENTIDADE_DO_MAC", "-")
if modo in ("oficial", "ensaio"):
    # O Tauri monta e assina ad-hoc, com hardened runtime; a assinatura que
    # vale é a nossa, de dentro para fora, depois (`assinar_app_do_mac`). Assim
    # a identidade oficial nunca passa pelo bundler, que tentaria notarizar
    # sozinho se achasse credencial no ambiente, e a ordem, o carimbo e os
    # direitos de cada binário não dependem da versão dele.
    mac = config["bundle"].setdefault("macOS", {})
    mac["signingIdentity"] = "-"
    mac["hardenedRuntime"] = True
    # O tar do atualizador sai **depois** do grampo, feito por nós: o do Tauri
    # sairia do app ainda sem tíquete.
    config["bundle"]["createUpdaterArtifacts"] = False
    print("→ hardened runtime ligado; o pacote de atualização sai depois do grampo")
elif identidade != "-":
    config["bundle"].setdefault("macOS", {})["signingIdentity"] = identidade

caminho.write_text(json.dumps(config, indent=2, ensure_ascii=False) + "\n")
print("→ versão gravada:", config["version"])
PY

# A CLI antes do app, como no workflow: `seeled` e `plug` são o produto
# principal e o que menos pode falhar. Eles entram **dentro** do `.app`, para
# que quem baixa ganhe as duas metades num arquivo só.
echo "→ compilando seeled"
# A versão vai **para dentro** do binário aqui, e não pelo `Cargo.toml`.
#
# A versão do workspace é `0.0.0` de propósito, e quem a carimba é este script —
# no `tauri.conf.json`, que é do app. O `seeled` não passa por ali, então sem
# esta linha ele não teria como responder `--versao` com a verdade. Ver a
# pendência 30 e `seele_server::main::versao`.
SEELE_VERSAO="$VERSAO" cargo build --release --bin seeled --target "$ALVO"

mkdir -p apps/seele-app/binaries
for b in seeled; do
    cp "target/$ALVO/release/$b" "apps/seele-app/binaries/$b-$ALVO"
done

if ! command -v cargo-tauri >/dev/null 2>&1; then
    echo "→ instalando a CLI do Tauri"
    cargo install tauri-cli --version "^2" --locked
fi

# `signingIdentity: "-"` está no `tauri.conf.json`: é assinatura ad-hoc, que
# não vale para o Gatekeeper — só a notarização vale — mas **é o que faz a
# permissão de microfone grudar** dentro de uma versão. Sem assinatura de bundle
# o macOS não tem a que identidade prender a autorização, e pergunta de novo a
# cada abertura sem nunca lembrar. Entre versões o ad-hoc não basta (o
# requisito é o hash do código), e por isso, quando há o certificado, a
# identidade dele entra no lugar do `-` (ver o começo deste arquivo).
#
# `app,dmg` e não só `dmg`, pela mesma razão do workflow: o `.app` sempre é
# construído — o `.dmg` é uma imagem com ele dentro —, mas pedi-lo por nome é o
# que faz sair o `.app.tar.gz` que o atualizador baixa.
echo "→ empacotando o .dmg"
# O pacote de atualização de uma compilação anterior sai antes (varredura da
# revisão 3 do Snake): ele não leva versão no nome, e um build sem a chave
# deixaria o `SEELE.app.tar.gz` e o `.sig` de antes no lugar, para serem
# copiados abaixo com o nome desta versão — com uma assinatura válida para o
# conteúdo velho.
rm -f "$RAIZ"/target/release/bundle/macos/*.app.tar.gz "$RAIZ"/target/release/bundle/macos/*.app.tar.gz.sig
# A mesma versão que foi para o seeled, e pelo mesmo motivo: o `Hello` do
# cliente se apresenta com ela. Sem isto o app empacotado aqui diria
# "connection/local" — ver `quem_sou_eu` em seele-core/src/client.rs.
if [ "$MODO_DO_MAC" = local ]; then
    if [ "$IDENTIDADE_DO_MAC" != "-" ]; then
        APPLE_SIGNING_IDENTITY="$IDENTIDADE_DO_MAC"
        export APPLE_SIGNING_IDENTITY
    fi
    (cd apps/seele-app && SEELE_VERSAO="$VERSAO" cargo tauri build --config tauri.release.conf.json --bundles app,dmg)
else
    # Sem nenhuma credencial da Apple no ambiente do bundler: com elas, o Tauri
    # importaria certificado no chaveiro (APPLE_CERTIFICATE) ou notarizaria
    # sozinho (APPLE_ID…, APPLE_API_…), fora da ordem deste script. O DMG que
    # ele faz aqui é descartado: o pedido de `dmg` é para ele deixar o
    # `bundle_dmg.sh` com que o DMG de verdade é montado do app grampeado.
    (cd apps/seele-app && env -u APPLE_SIGNING_IDENTITY -u APPLE_CERTIFICATE \
        -u APPLE_CERTIFICATE_PASSWORD -u APPLE_ID -u APPLE_PASSWORD -u APPLE_TEAM_ID \
        -u APPLE_API_KEY -u APPLE_API_ISSUER -u APPLE_API_KEY_PATH -u TAURI_SIGNING_PRIVATE_KEY \
        -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
        SEELE_VERSAO="$VERSAO" cargo tauri build --config tauri.release.conf.json --bundles app,dmg)
fi

APP="$RAIZ/target/release/bundle/macos/SEELE.app"
ARQUITETURA="${ALVO%%-*}"
if [ "$MODO_DO_MAC" != local ]; then
    # ------------------------------------------------ oficial e ensaio
    TRABALHO="$RAIZ/target/release/bundle/assinatura-$MODO_DO_MAC"
    rm -rf "$TRABALHO"
    mkdir -p "$TRABALHO/registros"
    # O app trabalhado é uma cópia: o que o Tauri deixou fica como saiu.
    ditto "$APP" "$TRABALHO/SEELE.app"
    APP="$TRABALHO/SEELE.app"
    rm -f "$RAIZ/target/release/bundle/dmg/SEELE_${VERSAO}_${ARQUITETURA}.dmg"

    echo "→ 1/7 assinando de dentro para fora"
    assinar_app_do_mac "$APP" "$IDENTIDADE_DO_MAC" "$RAIZ/apps/seele-app/Entitlements.plist" || exit 1
    conferir_assinatura_do_mac "$APP" "$IDENTIDADE_DO_MAC" || exit 1

    echo "→ 2/7 notarizando e grampeando o .app (envio 1 de 3 à Apple)"
    notarizar_do_mac "$APP" "$TRABALHO/registros" || exit 1
    # O grampo não muda a assinatura; conferir de novo é o que prova isso.
    conferir_assinatura_do_mac "$APP" "$IDENTIDADE_DO_MAC" >/dev/null || exit 1

    echo "→ 3/7 o tar do atualizador, do app grampeado"
    TAR="$TRABALHO/SEELE_${VERSAO}_${ALVO}.app.tar.gz"
    empacotar_tar_do_atualizador_do_mac "$APP" "$TAR" || exit 1
    if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
        assinar_tar_do_atualizador_do_mac "$TAR" || exit 1
        # A pública dos clientes; no ensaio, a da chave descartável, se dada.
        CHAVE_PUBLICA="$(chave_publica_do_atualizador "$CONFIG_DE_ORIGEM")"
        if [ "$MODO_DO_MAC" = ensaio ] && [ -n "${SEELE_ENSAIO_CHAVE_PUBLICA:-}" ]; then
            CHAVE_PUBLICA="$SEELE_ENSAIO_CHAVE_PUBLICA"
            echo "→ ensaio: o .sig é conferido com a chave pública de SEELE_ENSAIO_CHAVE_PUBLICA, e não com a dos clientes"
        fi
        conferir_sig_do_atualizador_do_mac "$TAR" "$TAR.sig" "$CHAVE_PUBLICA" || exit 1
    else
        # Só chega aqui no ensaio: o oficial exige a chave antes de compilar.
        negrito_do_mac "ENSAIO: sem TAURI_SIGNING_PRIVATE_KEY, o tar sai sem .sig."
    fi

    echo "→ 4/7 o DMG do mesmo app"
    DMG="$TRABALHO/SEELE_${VERSAO}_${ARQUITETURA}.dmg"
    criar_dmg_do_mac "$APP" "$DMG" "$RAIZ/target/release/bundle/dmg/bundle_dmg.sh" \
        "$RAIZ/apps/seele-app/icons/icon.icns" || exit 1
    assinar_dmg_do_mac "$DMG" "$IDENTIDADE_DO_MAC" || exit 1

    echo "→ 5/7 notarizando e grampeando o DMG (envio 2 de 3 à Apple)"
    notarizar_do_mac "$DMG" "$TRABALHO/registros" || exit 1

    echo "→ 6/7 conferindo de novo no tar extraído e no DMG montado"
    conferir_entrega_final_do_mac "$TAR" "$DMG" "$IDENTIDADE_DO_MAC" || exit 1

    # O `seeled` avulso, da CLI (seele-cli-<versão>-macos.tar.gz): a mesma
    # identidade e o mesmo runtime. É o **terceiro envio** à Apple. Binário
    # solto não aceita grampo; no oficial ele vai à Apple num ZIP, e o
    # Gatekeeper confere o tíquete pela rede.
    echo "→ 7/7 o seeled avulso da CLI: assinar e notarizar (envio 3 de 3 à Apple)"
    SEELED_AVULSO="$TRABALHO/cli/seeled"
    mkdir -p "$TRABALHO/cli"
    cp "target/$ALVO/release/seeled" "$SEELED_AVULSO"
    codesign --force --sign "$IDENTIDADE_DO_MAC" --options runtime "$(carimbo_do_mac "$IDENTIDADE_DO_MAC")" \
        --identifier "$IDENTIFICADOR_DO_APP_MAC.seeled" "$SEELED_AVULSO" || exit 1
    if [ "$MODO_DO_MAC" = oficial ]; then
        conferir_codigo_oficial_do_mac "$SEELED_AVULSO" "$SEELE_MAC_TIME" sim || exit 1
    fi
    notarizar_do_mac "$SEELED_AVULSO" "$TRABALHO/registros" || exit 1

    if [ "$MODO_DO_MAC" = oficial ]; then DESTINO=entrega; else DESTINO=entrega-ensaio; fi
    mkdir -p "$DESTINO"
    # Só os do Mac: em entrega/ podem já estar o .deb e o instalador do
    # Windows desta mesma versão.
    rm -f "$DESTINO/SEELE_${VERSAO}_${ARQUITETURA}.dmg" "$DESTINO/SEELE_${VERSAO}_${ALVO}.app.tar.gz" \
        "$DESTINO/SEELE_${VERSAO}_${ALVO}.app.tar.gz.sig" "$DESTINO/seele-cli-$VERSAO-macos.tar.gz"
    cp "$DMG" "$DESTINO/"
    cp "$TAR" "$DESTINO/"
    [ ! -f "$TAR.sig" ] || cp "$TAR.sig" "$DESTINO/"
    tar -czf "$DESTINO/seele-cli-$VERSAO-macos.tar.gz" -C "$TRABALHO/cli" seeled
    echo
    echo "--- $DESTINO ---"
    (cd "$DESTINO" && shasum -a 256 *)
    echo "Registros da Apple (no oficial): $TRABALHO/registros"
    if [ "$MODO_DO_MAC" = ensaio ]; then
        echo
        negrito_do_mac "ENSAIO: nada aqui é distribuível. A notarização e o grampo foram pulados,"
        negrito_do_mac "        e $DESTINO/ não é lido por nenhum publicador."
    else
        echo
        echo "Depois de reunir os três sistemas em entrega/, monte o manifesto:"
        echo "  python3 empacotar/manifesto.py entrega v$VERSAO"
    fi
    exit 0
fi

# A assinatura que saiu, conferida antes de qualquer coisa ir para entrega/: o
# requisito designado do app (identificador + certificado) e o `seeled` de
# dentro com o mesmo certificado. Um pacote assinado errado é o defeito do
# relato de volta, e ele só aparece depois da atualização, na máquina de quem
# usa.
echo "→ conferindo a assinatura do .app"
conferir_assinatura_do_mac "$RAIZ/target/release/bundle/macos/SEELE.app" "$IDENTIDADE_DO_MAC"

DESTINO=entrega
mkdir -p "$DESTINO"
# Filtrado pela versão, e não por horário de modificação.
#
# O `-newer` funcionava e funcionava por sorte: ele responde «apareceu depois
# que comecei», que é quase sempre a mesma coisa que «é o desta execução» e não
# é a mesma pergunta. O `target/bundle` acumula versões, e o irmão deste script
# no Windows reprovou exatamente assim — dois instaladores lado a lado, um de
# cada versão. A versão está no nome do arquivo; é a resposta direta.
padrao="*_${VERSAO}_*.dmg"
# O `rw.NNNNN.<nome>.dmg` fica de fora.
#
# É a imagem de leitura e escrita que o `bundle_dmg.sh` monta para copiar o
# `.app` para dentro, e que deveria sumir no fim. Quando o empacotamento é
# interrompido — ou quando o `hdiutil` não desmonta —, ela sobra, casa com este
# mesmo padrão, e vira um segundo «pacote» que não é pacote nenhum.
#
# Aconteceu, e o script parou dizendo que achou dois `.dmg` de 0.6.3 depois de a
# assinatura já ter dado certo — a pior hora possível para parar.
encontrados=$(find target -type f -name "$padrao" ! -name 'rw.*' | wc -l | tr -d ' ')
if [ "$encontrados" != "1" ]; then
    echo "esperava exatamente um .dmg de $VERSAO e achei $encontrados." >&2
    echo "Procurei por «${padrao}» em target/." >&2
    find target -type f -name "$padrao" ! -name 'rw.*' >&2
    exit 1
fi
find target -type f -name "$padrao" ! -name 'rw.*' -exec cp {} "$DESTINO/" \;

# O pacote de atualização e a assinatura dele, quando este empacotamento teve a
# chave. O nome leva o alvo desta máquina de propósito: `empacotar/manifesto.py`
# lê a arquitetura daí, e um pacote só-ARM oferecido a um Mac Intel instala um
# app que não abre.
# Um, e exatamente um — nunca «o primeiro que aparecer».
#
# Este arquivo **não leva versão no nome**: ele é sempre `SEELE.app.tar.gz`. O
# `head -n 1` que estava aqui pegava o primeiro que o `find` devolvesse em toda
# a árvore, e o renomeava com a versão desta execução. Uma sobra de um
# empacotamento antigo — um universal, um alvo diferente — seria publicada como
# se fosse esta versão, assinada, e o atualizador a instalaria sem reclamar,
# porque a assinatura estaria certa: errado é o *conteúdo*, e nenhuma
# conferência do caminho pergunta isso.
#
# É o mesmo defeito que o `.dmg` e o `.deb` tiveram, na sua forma mais cara: lá
# a contagem errada **parava** o empacotamento; aqui ela entregava o pacote
# errado calada.
tarballs=$(find target/release/bundle/macos -type f -name '*.app.tar.gz' 2>/dev/null)
quantos_tarballs=$(printf '%s' "$tarballs" | grep -c . || true)
if [ "$quantos_tarballs" -gt 1 ]; then
    echo "achei $quantos_tarballs pacotes de atualização e não sei qual é o desta versão:" >&2
    echo "$tarballs" >&2
    echo "Eles não levam versão no nome. Limpe target/release/bundle/macos e" >&2
    echo "empacote de novo." >&2
    exit 1
fi
tarball=$(printf '%s' "$tarballs" | head -n 1)
if [ -n "$tarball" ]; then
    cp "$tarball" "$DESTINO/SEELE_${VERSAO}_${ALVO}.app.tar.gz"
    cp "$tarball.sig" "$DESTINO/SEELE_${VERSAO}_${ALVO}.app.tar.gz.sig"
    echo "→ pacote de atualização em $DESTINO"
fi

tar -czf "$DESTINO/seele-cli-$VERSAO-macos.tar.gz" -C "target/$ALVO/release" seeled

echo
echo "--- entrega ---"
(cd "$DESTINO" && shasum -a 256 *)
echo
echo "Este .dmg roda só em $ALVO. Para Mac Intel, o workflow é o caminho."
echo
aviso_nao_oficial_do_mac
if [ "$IDENTIDADE_DO_MAC" = "-" ]; then
    echo
    aviso_ad_hoc_do_mac
fi
if [ -n "$tarball" ]; then
    echo
    echo "Depois de reunir os três sistemas em entrega/, monte o manifesto:"
    echo "  python3 empacotar/manifesto.py entrega v$VERSAO"
    echo "Sem ele o botão de atualizar do app não acha este release."
fi
