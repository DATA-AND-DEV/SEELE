# A assinatura do `.app` do macOS: com que identidade, e a conferência depois.
#
# Carregado com `.` por `empacotar/macos.sh` e `empacotar/publicar.sh`; não é
# para rodar sozinho. POSIX sh, como os dois.
#
# # O defeito que isto conserta
#
# Relato do dono em 05/12/2026, com a 2.0.5: «depois que atualizo, o Mac não
# deixa compartilhar a tela; em Privacidade está permitido, mas não
# compartilha. Toda vez que reinstalar, ele tem que tirar a permissão velha».
#
# O macOS guarda a permissão de gravar a tela (e a de microfone, câmera e rede
# local) junto do **requisito designado** do app. O pacote saía com assinatura
# ad-hoc (`"signingIdentity": "-"`), e nela o requisito é o hash do próprio
# código: medido em 05/12/2026 no SEELE 2.0.5 instalado,
# `# designated => cdhash H"3a91f2…"`, `Signature=adhoc`, sem `TeamIdentifier`.
# Cada versão tem outro hash, e a linha antiga dos Ajustes, ligada, não casa
# com o binário novo.
#
# # O conserto, sem pagar a Apple
#
# Um certificado de assinatura de código **autoassinado**, criado uma vez no
# chaveiro de quem publica, e que nunca sai de lá:
# `SEELE-RELEASES/certificado/criar-certificado-seele.zsh`. Assinado com ele, o
# requisito designado passa a ser
#
#   identifier "tech.datadev.seele" and certificate root = H"<SHA-1 do certificado>"
#
# (`root` ou `leaf`, conforme o `codesign` monta a cadeia; num certificado
# autoassinado os dois são o hash do mesmo certificado — medido em 05/12/2026,
# saíram os dois em certificados de teste diferentes), que é igual em todas as versões assinadas com o mesmo certificado: a
# permissão dada a uma vale para a seguinte. Não engana o Gatekeeper (só a
# notarização, que exige a conta paga, faz isso), e não precisa: a primeira
# abertura continua pelo «Abrir mesmo assim», como no ad-hoc.
#
# Sem o certificado nesta máquina, o pacote sai ad-hoc como antes, com um AVISO
# em negrito: funciona, e cada atualização volta a pedir a permissão.
#
# # A assinatura oficial (2.0.7): Developer ID, hardened runtime, notarização
#
# Com a conta paga da Apple, a distribuição passa a ser assinada com uma
# identidade **Developer ID Application** do time, com hardened runtime e
# carimbo de tempo seguro, notarizada e grampeada. O requisito designado vira
# o padrão da Apple para Developer ID (âncora Apple, os dois marcadores de
# classe do certificado e o time), igual em todas as versões do mesmo time — o
# que o certificado caseiro fazia, e agora também o Gatekeeper aceita.
#
# `SEELE_MAC_ASSINATURA` escolhe o caminho, e só o `oficial` é distribuição:
#
#   local    (padrão) o de sempre: «SEELE Assinatura», APPLE_SIGNING_IDENTITY
#            ou ad-hoc, sem hardened runtime, sem notarização. **NÃO OFICIAL**:
#            serve ao build local e aos testes, e diz isso em negrito.
#   oficial  Developer ID Application do time de SEELE_MAC_TIME, hardened
#            runtime, timestamp seguro, notarização com o perfil do chaveiro
#            SEELE_MAC_PERFIL_NOTARIZACAO, grampo. **Falha fechado**: faltando
#            a identidade, o time ou a credencial, para antes de compilar.
#   ensaio   a mesma ordem do oficial, com assinatura ad-hoc + hardened runtime
#            e sem falar com a Apple: a notarização e o grampo param com um
#            aviso explícito, e os pacotes vão para `entrega-ensaio/`, que
#            nenhum publicador lê. Serve para provar a ordem sem a conta.
#            Com APPLE_SIGNING_IDENTITY e SEELE_MAC_TIME, assina com a
#            Developer ID de verdade (sem carimbo, que é pedido à Apple) e
#            confere como o oficial: prova a identidade sem notarizar.
#
# Identidade, time e perfil vêm **só do ambiente**: nenhum deles fica escrito
# no repositório. O caminho ad-hoc + hardened runtime do `ensaio` não serve
# para uso: sem Team ID o TCC não guarda a permissão de gravar a tela
# (`apps/seele-app/tests/empacotamento.rs`,
# `o_build_ad_hoc_do_mac_nao_liga_o_hardened_runtime`), e por isso o
# `tauri.conf.json` do repositório continua ad-hoc **sem** hardened runtime; é
# o `macos.sh` que liga o runtime, na configuração temporária, nos dois modos
# que reassinam.

# O nome que o script do certificado dá a ele.
IDENTIDADE_DO_MAC_PADRAO="SEELE Assinatura"
# O identificador do app (`tauri.conf.json`), que entra no requisito.
IDENTIFICADOR_DO_APP_MAC="tech.datadev.seele"

# Negrito só num terminal: num registro, os códigos sairiam como lixo.
negrito_do_mac() {
    if [ -t 2 ]; then
        printf '\033[1m%s\033[0m\n' "$1" >&2
    else
        printf '%s\n' "$1" >&2
    fi
}

# Se a identidade está num chaveiro da lista desta pessoa, pelo nome entre
# aspas ou pelo SHA-1. Sem o `-v` de propósito: o `-v` só lista as identidades
# **confiáveis**, e o `codesign` assina também com uma que não foi marcada
# como confiável (medido em 05/12/2026); a conferência de depois do build é
# que diz se a assinatura saiu certa.
identidade_do_mac_existe() {
    security find-identity -p codesigning 2>/dev/null |
        grep -F -e "\"$1\"" -e " $1 " >/dev/null
}

# A identidade com que o `.app` será assinado, numa linha: a de
# `APPLE_SIGNING_IDENTITY`, quando posta; senão «SEELE Assinatura», quando está
# no chaveiro; senão `-`, que é ad-hoc.
#
# Devolve 1 quando `APPLE_SIGNING_IDENTITY` nomeia uma identidade que não está
# em chaveiro nenhum: quem pôs a variável pediu aquela, e trocá-la calado pelo
# ad-hoc seria publicar o defeito que a variável existia para evitar.
escolher_identidade_do_mac() {
    if [ -n "${APPLE_SIGNING_IDENTITY:-}" ] && [ "$APPLE_SIGNING_IDENTITY" != "-" ]; then
        if ! identidade_do_mac_existe "$APPLE_SIGNING_IDENTITY"; then
            return 1
        fi
        printf '%s\n' "$APPLE_SIGNING_IDENTITY"
        return 0
    fi
    if command -v security >/dev/null 2>&1 && identidade_do_mac_existe "$IDENTIDADE_DO_MAC_PADRAO"; then
        printf '%s\n' "$IDENTIDADE_DO_MAC_PADRAO"
        return 0
    fi
    printf '%s\n' "-"
}

# O AVISO de quando não há certificado. Antes do build, para quem publica
# decidir se para e cria o certificado; e de novo no fim.
aviso_ad_hoc_do_mac() {
    negrito_do_mac "AVISO: o .app do macOS vai sair com assinatura AD-HOC."
    negrito_do_mac "       Depois desta atualização, quem usa o Mac terá de refazer a permissão"
    negrito_do_mac "       de gravar a tela (o app oferece «Refazer a permissão» ao abrir)."
    printf '%s\n' \
        "       Para a assinatura fixa, sem custo, rode uma vez nesta máquina:" \
        "         zsh ~/SEELE/SEELE-RELEASES/certificado/criar-certificado-seele.zsh" \
        "       (a mesma cópia está em empacotar/certificado/ neste repositório)" \
        "       ou ponha em APPLE_SIGNING_IDENTITY o nome de outra identidade do chaveiro." >&2
}

# O requisito designado de um código assinado, numa linha (sem o `# ` que o
# `codesign` põe na frente do ad-hoc).
requisito_do_mac() {
    codesign -d -r- "$1" 2>/dev/null | sed -n 's/^#* *designated => //p' | head -n 1
}

# O hash do certificado num requisito (`… certificate leaf = H"abc…"`, ou
# `certificate root`), ou nada.
folha_do_requisito() {
    printf '%s\n' "$1" | sed -En 's/.*certificate (leaf|root) = H"([0-9a-fA-F]*)".*/\2/p' |
        tr 'A-F' 'a-f'
}

# Confere o `.app` assinado, conforme o modo (`SEELE_MAC_ASSINATURA`):
#
#   conferir_assinatura_do_mac <caminho do .app> <identidade ou ->
#
# - `oficial`: Developer ID do time esperado, carimbo de tempo seguro e
#   hardened runtime em **todos** os Mach-O, e os direitos de cada um
#   (`conferir_assinatura_oficial_do_mac`);
# - `ensaio`: ad-hoc, com hardened runtime e os mesmos direitos em todos os
#   Mach-O (`conferir_assinatura_de_ensaio_do_mac`);
# - `local`: a conferência de antes — cdhash no ad-hoc, ou o requisito preso
#   ao certificado caseiro (`conferir_assinatura_caseira_do_mac`).
#
# Devolve 1 dizendo o que não bateu.
conferir_assinatura_do_mac() {
    if ! cad_modo=$(modo_da_assinatura_do_mac); then
        printf 'SEELE_MAC_ASSINATURA=«%s» não é modo de assinatura: local, oficial ou ensaio.\n' \
            "${SEELE_MAC_ASSINATURA:-}" >&2
        return 1
    fi
    case "$cad_modo" in
        oficial) conferir_assinatura_oficial_do_mac "$1" "${SEELE_MAC_TIME:-}" ;;
        ensaio)
            if [ "${2:--}" = "-" ]; then
                conferir_assinatura_de_ensaio_do_mac "$1"
            else
                # O ensaio com a identidade real: a conferência do oficial,
                # menos o carimbo (o ensaio não pede carimbo à Apple). A
                # dispensa vai por argumento, e não por variável de ambiente:
                # uma variável herdada não pode tirar o carimbo do oficial.
                conferir_assinatura_oficial_do_mac "$1" "${SEELE_MAC_TIME:-}" sem-carimbo
            fi
            ;;
        *) conferir_assinatura_caseira_do_mac "$1" "$2" ;;
    esac
}

# A conferência do caminho `local`: a assinatura inteira válida, o requisito
# designado do app com o identificador e o certificado, e cada executável de
# dentro (`seele-app`, `seeled`) assinado com o **mesmo** certificado. Com `-`,
# só confere que é ad-hoc. Recusaria a assinatura oficial de propósito: o
# requisito Developer ID não é «identificador + hash do certificado».
conferir_assinatura_caseira_do_mac() {
    ca_app="$1"
    ca_identidade="$2"
    if [ ! -d "$ca_app" ]; then
        printf 'não achei o .app em %s para conferir a assinatura.\n' "$ca_app" >&2
        return 1
    fi
    if ! codesign --verify --deep --strict "$ca_app" 2>/dev/null; then
        printf 'a assinatura de %s não confere (codesign --verify --deep --strict):\n' "$ca_app" >&2
        codesign --verify --deep --strict "$ca_app" >&2 2>&1 || true
        return 1
    fi
    ca_requisito=$(requisito_do_mac "$ca_app")
    printf '→ requisito designado do app: %s\n' "$ca_requisito"

    if [ "$ca_identidade" = "-" ]; then
        case "$ca_requisito" in
            # O AVISO já saiu antes do build e sai de novo no fim.
            cdhash*) return 0 ;;
        esac
        printf 'pedi ad-hoc e o requisito não é um cdhash: %s\n' "$ca_requisito" >&2
        return 1
    fi

    ca_folha=$(folha_do_requisito "$ca_requisito")
    case "$ca_requisito" in
        "identifier \"$IDENTIFICADOR_DO_APP_MAC\" and certificate leaf = H\"$ca_folha\"") ;;
        "identifier \"$IDENTIFICADOR_DO_APP_MAC\" and certificate root = H\"$ca_folha\"") ;;
        *)
            printf 'o requisito do app não é o identificador mais o certificado:\n  %s\n' "$ca_requisito" >&2
            printf 'esperava: identifier "%s" and certificate root (ou leaf) = H"…"\n' "$IDENTIFICADOR_DO_APP_MAC" >&2
            return 1
            ;;
    esac
    if [ -z "$ca_folha" ]; then
        printf 'o requisito do app não tem a folha do certificado: %s\n' "$ca_requisito" >&2
        return 1
    fi

    # A folha esperada, do chaveiro: o SHA-1 que o `find-identity` lista.
    # O `security` fora do pipe, e a folha esperada obrigatória (varredura da
    # revisão 3 do Snake): um `security` que falhava deixava a esperada vazia,
    # e a conferência de «assinado com outro certificado» era pulada.
    if ! ca_identidades=$(security find-identity -p codesigning 2>/dev/null); then
        printf 'não consegui ler as identidades do chaveiro (security find-identity) para conferir a folha de «%s».\n' \
            "$ca_identidade" >&2
        return 1
    fi
    ca_esperada=$(printf '%s\n' "$ca_identidades" |
        grep -F -e "\"$ca_identidade\"" -e " $ca_identidade " | head -n 1 |
        awk '{print $2}' | tr 'A-F' 'a-f')
    if [ -z "$ca_esperada" ]; then
        printf '«%s» não está nas identidades do chaveiro, e não sei qual folha esperar.\n' "$ca_identidade" >&2
        return 1
    fi
    if [ "$ca_esperada" != "$ca_folha" ]; then
        printf 'o app foi assinado com outro certificado: folha %s, e «%s» é %s.\n' \
            "$ca_folha" "$ca_identidade" "$ca_esperada" >&2
        return 1
    fi

    # Os acompanhantes: tudo o que é executável em Contents/MacOS.
    ca_ruins=0
    for ca_bin in "$ca_app"/Contents/MacOS/*; do
        [ -f "$ca_bin" ] || continue
        ca_dele=$(folha_do_requisito "$(requisito_do_mac "$ca_bin")")
        if [ "$ca_dele" != "$ca_folha" ]; then
            printf '%s não foi assinado com o mesmo certificado (folha «%s»).\n' \
                "${ca_bin#"$ca_app"/}" "$ca_dele" >&2
            ca_ruins=1
        else
            printf '→ %s: mesmo certificado\n' "${ca_bin#"$ca_app"/}"
        fi
    done
    [ "$ca_ruins" -eq 0 ] || return 1
    printf '→ assinado com «%s» (folha %s): a permissão do macOS atravessa as versões\n' \
        "$ca_identidade" "$ca_folha"
}

# =========================================================================
# A assinatura oficial (Developer ID) e o ensaio dela.
# =========================================================================

# O modo, numa linha: `local`, `oficial` ou `ensaio`. Sem a variável, `local`.
# Devolve 1 para qualquer outro valor: um erro de digitação em
# `SEELE_MAC_ASSINATURA` que caísse calado no `local` publicaria o pacote não
# oficial que a variável existia para evitar.
modo_da_assinatura_do_mac() {
    case "${SEELE_MAC_ASSINATURA:-local}" in
        local | oficial | ensaio) printf '%s\n' "${SEELE_MAC_ASSINATURA:-local}" ;;
        *) return 1 ;;
    esac
}

# O aviso de que o pacote não é a distribuição oficial. Sai no `local` e no
# `ensaio`, antes do build e no fim.
aviso_nao_oficial_do_mac() {
    negrito_do_mac "NÃO OFICIAL: este .app do macOS não tem Developer ID nem notarização."
    printf '%s\n' \
        "       Serve ao build local e aos testes. O Gatekeeper o recusa ao baixar." \
        "       A distribuição é SEELE_MAC_ASSINATURA=oficial (empacotar/assinatura-do-mac.sh)." >&2
}

# O prefixo que a Apple dá ao nome de toda identidade Developer ID de app.
PREFIXO_DEVELOPER_ID="Developer ID Application: "

# As identidades **válidas** de assinatura de código desta máquina, uma por
# linha: «SHA-1<TAB>nome». Aqui o `-v` é de propósito, ao contrário de
# `identidade_do_mac_existe`: a distribuição exige cadeia confiável e chave
# privada, e o `find-identity` só lista identidade que tem as duas.
identidades_validas_do_mac() {
    security find-identity -v -p codesigning 2>/dev/null |
        sed -n 's/^ *[0-9][0-9]*) \([0-9A-Fa-f]\{40\}\) "\(.*\)"$/\1	\2/p'
}

# O PEM do certificado de SHA-1 `$1`, procurado pelo nome `$2`. Só lê o
# chaveiro.
certificado_do_mac() {
    security find-certificate -a -Z -p -c "$2" 2>/dev/null | awk -v alvo="$1" '
        /^SHA-1 hash: / { atual = toupper($3); next }
        /-----BEGIN CERTIFICATE-----/ { dentro = (atual == toupper(alvo)) }
        dentro { print }
        /-----END CERTIFICATE-----/ { dentro = 0 }'
}

# Confere, antes de qualquer compilação, tudo o que o fluxo oficial precisa, e
# diz **tudo** o que falta de uma vez — e não uma coisa por execução:
#
#   APPLE_SIGNING_IDENTITY        «Developer ID Application: Nome (TIME)» ou o
#                                 SHA-1 dela (o SHA-1 desfaz a ambiguidade de
#                                 quando há um certificado renovado ao lado)
#   SEELE_MAC_TIME                o Team ID esperado, dez caracteres
#   SEELE_MAC_PERFIL_NOTARIZACAO  o perfil do chaveiro do `notarytool`
#
# Com tudo certo, preenche `IDENTIDADE_OFICIAL_SHA1` e `IDENTIDADE_OFICIAL_NOME`
# (por isso não se chama dentro de `$(…)`). Devolve 1, com as mensagens na
# saída de erro, quando falta qualquer coisa.
#
# **Primeiro o que é local, depois a Apple.** `exigir_assinatura_oficial_do_mac`
# é as duas metades, nesta ordem:
#
#   exigir_assinatura_oficial_local_do_mac    as variáveis, a identidade, o time
#                                             no nome e no OU, a validade e as
#                                             ferramentas do Xcode — sem rede;
#   provar_credencial_de_notarizacao_do_mac   o perfil, com `notarytool history`.
#
# Quem tem outras checagens locais (a chave do atualizador, a PONTA, o
# `minisign`) chama a primeira, faz as suas e só então a segunda: a regra é
# que nada fale com fora antes de tudo o que se confere aqui ter passado.
exigir_assinatura_oficial_do_mac() {
    exigir_assinatura_oficial_local_do_mac || return 1
    provar_credencial_de_notarizacao_do_mac || return 1
    printf '→ macOS oficial: «%s» (%s), time %s, notarização pelo perfil «%s»\n' \
        "$IDENTIDADE_OFICIAL_NOME" "$IDENTIDADE_OFICIAL_SHA1" "$SEELE_MAC_TIME" "$SEELE_MAC_PERFIL_NOTARIZACAO"
}

# A metade local: não fala com a Apple nem com rede nenhuma. Preenche
# `IDENTIDADE_OFICIAL_SHA1` e `IDENTIDADE_OFICIAL_NOME`.
exigir_assinatura_oficial_local_do_mac() {
    if [ -z "${SEELE_MAC_PERFIL_NOTARIZACAO:-}" ]; then
        EO_FALTA_PERFIL=" SEELE_MAC_PERFIL_NOTARIZACAO"
    else
        EO_FALTA_PERFIL=""
    fi
    resolver_identidade_oficial_do_mac || return 1
    for eo_ferramenta in notarytool stapler; do
        if ! xcrun --find "$eo_ferramenta" >/dev/null 2>&1; then
            printf 'o fluxo oficial precisa do «%s» do Xcode (xcrun --find %s).\n' \
                "$eo_ferramenta" "$eo_ferramenta" >&2
            return 1
        fi
    done
}

# A metade que fala com a Apple: a credencial de notarização, provada com
# `notarytool history`, que só lê o histórico do time e não envia arquivo
# nenhum. Sem ela, o fluxo pararia depois de vinte minutos de build, no
# primeiro envio. É **leitura** na Apple, mas é rede: vem depois de toda
# checagem local.
provar_credencial_de_notarizacao_do_mac() {
    if [ -z "${SEELE_MAC_PERFIL_NOTARIZACAO:-}" ]; then
        printf 'falta SEELE_MAC_PERFIL_NOTARIZACAO (o perfil do notarytool store-credentials).\n' >&2
        return 1
    fi
    if ! eo_saida=$(xcrun notarytool history --keychain-profile "$SEELE_MAC_PERFIL_NOTARIZACAO" \
        --output-format json 2>&1 >/dev/null); then
        printf 'a credencial de notarização «%s» não funcionou (notarytool history):\n%s\n' \
            "$SEELE_MAC_PERFIL_NOTARIZACAO" "$(printf '%s' "$eo_saida" | head -c 600)" >&2
        printf '%s\n' \
            "Guarde-a uma vez neste Mac, fora do chat e fora do repositório:" \
            "  xcrun notarytool store-credentials \"$SEELE_MAC_PERFIL_NOTARIZACAO\" --apple-id <e-mail> --team-id ${SEELE_MAC_TIME:-<time>}" \
            "(pede a senha específica de app), ou com --key/--key-id/--issuer de uma chave do App Store Connect." >&2
        return 1
    fi
    printf '→ credencial de notarização «%s»: responde (notarytool history, sem envio)\n' "$SEELE_MAC_PERFIL_NOTARIZACAO"
}

# A metade de `exigir_assinatura_oficial_do_mac` que não fala com a Apple: as
# variáveis, a identidade Developer ID válida com chave privada, o time no nome
# e no OU do certificado, a validade. Preenche `IDENTIDADE_OFICIAL_SHA1` e
# `IDENTIDADE_OFICIAL_NOME`. Usada sozinha pelo `ensaio` com identidade real,
# que assina com ela e não notariza.
resolver_identidade_oficial_do_mac() {
    IDENTIDADE_OFICIAL_SHA1=""
    IDENTIDADE_OFICIAL_NOME=""
    eo_faltam=""
    [ -n "${APPLE_SIGNING_IDENTITY:-}" ] && [ "${APPLE_SIGNING_IDENTITY}" != "-" ] ||
        eo_faltam="$eo_faltam APPLE_SIGNING_IDENTITY"
    [ -n "${SEELE_MAC_TIME:-}" ] || eo_faltam="$eo_faltam SEELE_MAC_TIME"
    eo_faltam="$eo_faltam${EO_FALTA_PERFIL:-}"
    EO_FALTA_PERFIL=""
    if [ -n "$eo_faltam" ]; then
        printf 'o fluxo oficial do macOS precisa de variáveis que não estão no ambiente:%s\n' "$eo_faltam" >&2
        printf '%s\n' \
            "  export APPLE_SIGNING_IDENTITY='Developer ID Application: <nome> (<time>)'   # ou o SHA-1" \
            "  export SEELE_MAC_TIME=<Team ID de dez caracteres>" \
            "  export SEELE_MAC_PERFIL_NOTARIZACAO=<perfil do notarytool store-credentials>" \
            "Nada disso fica no repositório." >&2
        return 1
    fi
    if ! printf '%s' "$SEELE_MAC_TIME" | grep -Eq '^[A-Z0-9]{10}$'; then
        printf 'SEELE_MAC_TIME=«%s» não tem a forma de um Team ID (dez letras maiúsculas ou dígitos).\n' \
            "$SEELE_MAC_TIME" >&2
        return 1
    fi
    for eo_ferramenta in security codesign openssl xcrun; do
        if ! command -v "$eo_ferramenta" >/dev/null 2>&1; then
            printf 'o fluxo oficial precisa de «%s», e ele não está no PATH.\n' "$eo_ferramenta" >&2
            return 1
        fi
    done

    eo_linhas=$(identidades_validas_do_mac | awk -F '	' -v p="$APPLE_SIGNING_IDENTITY" \
        'toupper($1) == toupper(p) || $2 == p')
    eo_quantas=$(printf '%s' "$eo_linhas" | grep -c . || true)
    if [ "$eo_quantas" -eq 0 ]; then
        printf 'não há identidade válida «%s» com chave privada no chaveiro desta máquina.\n' \
            "$APPLE_SIGNING_IDENTITY" >&2
        eo_devid=$(identidades_validas_do_mac | cut -f2 | grep -F "$PREFIXO_DEVELOPER_ID" || true)
        if [ -n "$eo_devid" ]; then
            printf 'Developer ID Application que existem aqui:\n%s\n' "$eo_devid" >&2
        else
            printf '%s\n' \
                "Nenhuma Developer ID Application válida neste Mac (security find-identity -v -p codesigning)." \
                "Ela é criada pela equipe paga: Xcode › Settings › Accounts › (a equipe) ›" \
                "Manage Certificates › + › Developer ID Application." >&2
        fi
        return 1
    fi
    if [ "$eo_quantas" -gt 1 ]; then
        printf 'APPLE_SIGNING_IDENTITY=«%s» casa com %s identidades válidas:\n%s\n' \
            "$APPLE_SIGNING_IDENTITY" "$eo_quantas" "$eo_linhas" >&2
        printf 'Ponha em APPLE_SIGNING_IDENTITY o SHA-1 da que deve assinar.\n' >&2
        return 1
    fi
    IDENTIDADE_OFICIAL_SHA1=$(printf '%s\n' "$eo_linhas" | cut -f1 | tr 'a-f' 'A-F')
    IDENTIDADE_OFICIAL_NOME=$(printf '%s\n' "$eo_linhas" | cut -f2-)
    case "$IDENTIDADE_OFICIAL_NOME" in
        "$PREFIXO_DEVELOPER_ID"*"($SEELE_MAC_TIME)") ;;
        "$PREFIXO_DEVELOPER_ID"*)
            printf '«%s» é Developer ID de outro time; o esperado é %s (SEELE_MAC_TIME).\n' \
                "$IDENTIDADE_OFICIAL_NOME" "$SEELE_MAC_TIME" >&2
            return 1
            ;;
        *)
            printf '«%s» não é Developer ID Application.\n' "$IDENTIDADE_OFICIAL_NOME" >&2
            printf '%s\n' \
                "Apple Development e Apple Distribution não servem fora da App Store: o Gatekeeper" \
                "só aceita, num app baixado, Developer ID Application notarizada." >&2
            return 1
            ;;
    esac
    # O OU do certificado, e não só o nome: o nome é texto que qualquer
    # certificado pode ter; o OU é o campo que o requisito Developer ID prende.
    eo_pem=$(certificado_do_mac "$IDENTIDADE_OFICIAL_SHA1" "$IDENTIDADE_OFICIAL_NOME")
    if [ -z "$eo_pem" ]; then
        printf 'não consegui ler o certificado de «%s» (%s) no chaveiro.\n' \
            "$IDENTIDADE_OFICIAL_NOME" "$IDENTIDADE_OFICIAL_SHA1" >&2
        return 1
    fi
    eo_assunto=$(printf '%s\n' "$eo_pem" | openssl x509 -noout -subject -nameopt RFC2253 2>/dev/null)
    case ",${eo_assunto#subject=}," in
        *",OU=$SEELE_MAC_TIME,"*) ;;
        *)
            printf 'o certificado de «%s» não tem OU=%s: %s\n' \
                "$IDENTIDADE_OFICIAL_NOME" "$SEELE_MAC_TIME" "$eo_assunto" >&2
            return 1
            ;;
    esac
    if ! printf '%s\n' "$eo_pem" | openssl x509 -noout -checkend 0 >/dev/null 2>&1; then
        printf 'o certificado de «%s» está vencido.\n' "$IDENTIDADE_OFICIAL_NOME" >&2
        return 1
    fi
    printf '→ identidade: «%s» (%s), time %s, certificado válido\n' \
        "$IDENTIDADE_OFICIAL_NOME" "$IDENTIDADE_OFICIAL_SHA1" "$SEELE_MAC_TIME"
}

# O executável principal de um bundle, pelo `CFBundleExecutable`.
executavel_principal_do_mac() {
    ep_nome=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$1/Contents/Info.plist" 2>/dev/null)
    [ -n "$ep_nome" ] || return 1
    printf '%s\n' "$1/Contents/MacOS/$ep_nome"
}

# Todos os Mach-O de dentro de um `.app`, do mais fundo ao mais raso, menos o
# executável principal (que é assinado junto com o bundle, por último).
#
# Procura em `Contents` inteiro, e não só em `Contents/MacOS`: uma biblioteca
# ou um plug-in que entre numa versão futura tem de ser assinado e conferido
# sem ninguém lembrar de mexer aqui.
#
# **Uma falha não é «nenhum Mach-O»** (varredura da revisão 3 do Snake): no
# pipe `find | while | sort | cut`, um `find` ou um `file` que falhassem davam
# uma lista vazia, e a assinatura e a conferência pulavam juntas o que não
# viram. Agora cada um é conferido, e a função volta 1.
machos_de_dentro_do_mac() {
    md_principal=$(executavel_principal_do_mac "$1") || return 1
    if ! command -v file >/dev/null 2>&1; then
        printf 'listar os Mach-O de %s precisa do «file», e ele não está no PATH.\n' "$1" >&2
        return 1
    fi
    if ! md_todos=$(find "$1/Contents" -type f); then
        printf 'não consegui listar %s/Contents.\n' "$1" >&2
        return 1
    fi
    md_marcados=""
    md_velho_ifs=$IFS
    IFS='
'
    for md_um in $md_todos; do
        IFS=$md_velho_ifs
        [ "$md_um" = "$md_principal" ] && continue
        if ! md_tipo=$(file -b "$md_um"); then
            printf 'o «file» não leu %s.\n' "$md_um" >&2
            return 1
        fi
        case "$md_tipo" in
            *Mach-O*) ;;
            *) continue ;;
        esac
        md_fundo=$(printf '%s' "$md_um" | tr -cd '/' | wc -c | tr -d ' ')
        md_marcados="$md_marcados$md_fundo	$md_um
"
    done
    IFS=$md_velho_ifs
    [ -n "$md_marcados" ] || return 0
    if ! md_ordenados=$(printf '%s' "$md_marcados" | sort -rn -k1,1); then
        printf 'não consegui ordenar os Mach-O de %s.\n' "$1" >&2
        return 1
    fi
    printf '%s\n' "$md_ordenados" | while IFS= read -r md_linha; do
        printf '%s\n' "${md_linha#*	}"
    done
}

# Os bundles aninhados (framework, plug-in, auxiliar), do mais fundo ao mais
# raso. Hoje não há nenhum; o laço existe para o dia em que houver.
bundles_de_dentro_do_mac() {
    find "$1/Contents" -mindepth 1 -type d \( -name '*.framework' -o -name '*.app' \
        -o -name '*.xpc' -o -name '*.appex' -o -name '*.bundle' -o -name '*.plugin' \) |
        while IFS= read -r bd_um; do
            printf '%s\t%s\n' "$(printf '%s' "$bd_um" | tr -cd '/' | wc -c | tr -d ' ')" "$bd_um"
        done | sort -rn -k1,1 | cut -f2-
}

# Assina o `.app` de dentro para fora, com hardened runtime em tudo:
#
#   assinar_app_do_mac <.app> <identidade ou -> <Entitlements.plist do app>
#
# 1. cada Mach-O de dentro (`seeled` e o que vier), do mais fundo ao mais raso,
#    **sem direitos**: o `seeled` não abre microfone, câmera nem biblioteca de
#    outro time (ver `Entitlements.plist`), e o Tauri lhe dava os do app;
# 2. cada bundle aninhado;
# 3. o app, com os direitos do `Entitlements.plist`.
#
# Com identidade real o carimbo é o seguro da Apple (`--timestamp`, que
# conversa com o servidor de carimbo dela); com `-` é `--timestamp=none`, e o
# ensaio não fala com a Apple nem para isso.
assinar_app_do_mac() {
    aa_app="$1"
    aa_identidade="$2"
    aa_direitos="$3"
    aa_carimbo=$(carimbo_do_mac "$aa_identidade")
    if [ ! -f "$aa_direitos" ]; then
        printf 'não achei os direitos do app em %s.\n' "$aa_direitos" >&2
        return 1
    fi
    aa_lista=$(machos_de_dentro_do_mac "$aa_app") || {
        printf 'não li o CFBundleExecutable de %s.\n' "$aa_app" >&2
        return 1
    }
    # Sem subshell de `| while`: uma falha aqui dentro tem de parar a função.
    # A lista é uma linha por caminho; o IFS de quebra de linha só vale na
    # expansão de cada `for`.
    aa_velho_ifs=$IFS
    IFS='
'
    for aa_um in $aa_lista; do
        IFS=$aa_velho_ifs
        aa_relativo=${aa_um#"$aa_app"/}
        case "$aa_relativo" in
            # Os acompanhantes de Contents/MacOS ganham identificador sob o do
            # app; o resto (dentro de bundles) fica com o que o bundle diz.
            Contents/MacOS/*)
                set -- --identifier "$IDENTIFICADOR_DO_APP_MAC.$(basename "$aa_um")"
                ;;
            *) set -- ;;
        esac
        if ! codesign --force --sign "$aa_identidade" --options runtime "$aa_carimbo" "$@" "$aa_um"; then
            printf 'não consegui assinar %s.\n' "$aa_relativo" >&2
            return 1
        fi
        printf '→ assinado: %s (hardened runtime, sem direitos)\n' "$aa_relativo"
    done
    IFS='
'
    for aa_um in $(bundles_de_dentro_do_mac "$aa_app"); do
        IFS=$aa_velho_ifs
        if ! codesign --force --sign "$aa_identidade" --options runtime "$aa_carimbo" "$aa_um"; then
            printf 'não consegui assinar %s.\n' "${aa_um#"$aa_app"/}" >&2
            return 1
        fi
        printf '→ assinado: %s (bundle, hardened runtime)\n' "${aa_um#"$aa_app"/}"
    done
    IFS=$aa_velho_ifs
    if ! codesign --force --sign "$aa_identidade" --options runtime "$aa_carimbo" \
        --entitlements "$aa_direitos" "$aa_app"; then
        printf 'não consegui assinar %s.\n' "$aa_app" >&2
        return 1
    fi
    printf '→ assinado: %s (hardened runtime, direitos de %s)\n' "$(basename "$aa_app")" "$(basename "$aa_direitos")"
}

# O carimbo de tempo de uma assinatura: o seguro da Apple (`--timestamp`) com
# identidade real no `oficial`; `--timestamp=none` no ad-hoc e em todo o
# `ensaio`, que não fala com a Apple nem para pedir carimbo.
carimbo_do_mac() {
    if [ "$1" = "-" ] || [ "$(modo_da_assinatura_do_mac 2>/dev/null)" != oficial ]; then
        printf '%s\n' "--timestamp=none"
    else
        printf '%s\n' "--timestamp"
    fi
}

# Os direitos com valor verdadeiro de um código assinado, um por linha, em
# ordem. Nada quando não há direitos.
direitos_do_mac() {
    # Se o codesign não lê o código, falha: «sem direitos» é uma resposta, e
    # não pode ser o que sobra de um erro.
    dm_xml=$(codesign -d --entitlements - --xml "$1" 2>/dev/null) || return 1
    printf '%s' "$dm_xml" | python3 -c 'import plistlib, sys
dados = sys.stdin.buffer.read().strip()
if dados:
    for chave, valor in sorted(plistlib.loads(dados).items()):
        if valor is True:
            print(chave)
        else:
            print(chave + "=" + repr(valor))'
}

# Os direitos que um arquivo de direitos declara, no mesmo formato.
direitos_do_arquivo_do_mac() {
    python3 -c 'import plistlib, sys
with open(sys.argv[1], "rb") as arquivo:
    for chave, valor in sorted(plistlib.load(arquivo).items()):
        if valor is True:
            print(chave)
        else:
            print(chave + "=" + repr(valor))' "$1"
}

# Os direitos que **nunca** saem na distribuição. `get-task-allow` deixa
# qualquer processo do usuário se anexar ao app e a notarização o recusa; os
# outros abrem a memória executável, e o SEELE não precisa de nenhum deles: o
# WebAssembly da interface roda no processo do WebKit, que é da Apple e tem o
# direito dele, e o QuickJS dos MODs é interpretador, sem JIT.
DIREITOS_PROIBIDOS_DO_MAC="com.apple.security.get-task-allow
com.apple.security.cs.allow-jit
com.apple.security.cs.allow-unsigned-executable-memory
com.apple.security.cs.disable-executable-page-protection
com.apple.security.cs.allow-dyld-environment-variables"

# Confere os direitos de cada Mach-O: o principal exatamente com os do
# `Entitlements.plist` que está ao lado deste script no repositório; os de
# dentro, sem nenhum; nenhum com direito proibido.
conferir_direitos_do_mac() {
    cd_app="$1"
    cd_arquivo="${DIREITOS_DO_APP_MAC:-${RAIZ:-.}/apps/seele-app/Entitlements.plist}"
    if [ ! -f "$cd_arquivo" ]; then
        printf 'não achei os direitos esperados do app em %s.\n' "$cd_arquivo" >&2
        return 1
    fi
    cd_ruins=0
    cd_esperados=$(direitos_do_arquivo_do_mac "$cd_arquivo")
    cd_principal=$(executavel_principal_do_mac "$cd_app") || return 1
    if ! cd_do_app=$(direitos_do_mac "$cd_app"); then
        printf 'não consegui ler os direitos de %s (codesign -d --entitlements).\n' "$cd_app" >&2
        return 1
    fi
    if [ "$cd_do_app" != "$cd_esperados" ]; then
        printf 'os direitos do app não são os do %s:\n  assinados: %s\n  esperados: %s\n' \
            "$(basename "$cd_arquivo")" "$(printf '%s' "$cd_do_app" | tr '\n' ' ')" \
            "$(printf '%s' "$cd_esperados" | tr '\n' ' ')" >&2
        cd_ruins=1
    else
        printf '→ direitos do app: %s\n' "$(printf '%s' "$cd_do_app" | tr '\n' ' ')"
    fi
    if ! cd_machos=$(machos_de_dentro_do_mac "$cd_app"); then
        printf 'não consegui listar os Mach-O de %s para conferir os direitos.\n' "$cd_app" >&2
        return 1
    fi
    cd_velho_ifs=$IFS
    IFS='
'
    for cd_um in $cd_machos; do
        IFS=$cd_velho_ifs
        if ! cd_dele=$(direitos_do_mac "$cd_um"); then
            printf 'não consegui ler os direitos de %s.\n' "${cd_um#"$cd_app"/}" >&2
            cd_ruins=1
            continue
        fi
        if [ -n "$cd_dele" ]; then
            printf '%s tem direitos, e não precisa de nenhum: %s\n' \
                "${cd_um#"$cd_app"/}" "$(printf '%s' "$cd_dele" | tr '\n' ' ')" >&2
            cd_ruins=1
        else
            printf '→ direitos de %s: nenhum\n' "${cd_um#"$cd_app"/}"
        fi
    done
    IFS='
'
    for cd_um in "$cd_app" "$cd_principal" $cd_machos; do
        IFS=$cd_velho_ifs
        if ! cd_dele=$(direitos_do_mac "$cd_um"); then
            cd_ruins=1
            continue
        fi
        for cd_proibido in $DIREITOS_PROIBIDOS_DO_MAC; do
            if printf '%s\n' "$cd_dele" | grep -qx "$cd_proibido\(=.*\)\{0,1\}"; then
                printf '%s tem o direito proibido na distribuição %s.\n' \
                    "${cd_um#"$cd_app"/}" "$cd_proibido" >&2
                cd_ruins=1
            fi
        done
    done
    IFS=$cd_velho_ifs
    return "$cd_ruins"
}

# Os detalhes da assinatura de um código (`codesign -dvvv`), numa variável.
detalhes_do_mac() {
    codesign -dvvv "$1" 2>&1
}

# Se o `codesign -dvvv` mostra a flag de hardened runtime.
tem_runtime_do_mac() {
    printf '%s\n' "$1" | grep -Eq '^CodeDirectory .*flags=0x[0-9a-f]+\([^)]*runtime[^)]*\)'
}

# O requisito que toda assinatura Developer ID Application satisfaz: âncora
# Apple, o marcador do intermediário Developer ID (6.2.6) e o da folha
# Developer ID Application (6.1.13). O time entra junto, na hora de conferir.
REQUISITO_DEVELOPER_ID_DO_MAC='anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists'

# Se um código (Mach-O, `.app` ou `.dmg`) satisfaz o requisito Developer ID do
# time dado:
#
#   satisfaz_developer_id_do_mac <caminho> <time>
#
# `-R` e o texto vão em **dois argumentos**, com o `=` só no começo do texto
# (`=` diz ao `codesign` que é requisito em texto, e não arquivo). Com o `=`
# colado ao `-R` e outro no texto, o `codesign` recebe `==…`, recusa por erro
# de sintaxe (saída 1) e
# a conferência reprovava toda assinatura, inclusive a Developer ID certa —
# visto na primeira assinatura real. A saída 3 é «não satisfaz»; qualquer outra
# falha (sintaxe, arquivo) é mostrada, para não se passar por «não satisfaz».
satisfaz_developer_id_do_mac() {
    sd_erro=$(codesign --verify --strict \
        -R "=$REQUISITO_DEVELOPER_ID_DO_MAC and certificate leaf[subject.OU] = \"$2\"" \
        "$1" 2>&1) && return 0
    sd_saida=$?
    if [ "$sd_saida" -ne 3 ]; then
        printf 'o codesign não conseguiu testar o requisito em %s (saída %s): %s\n' \
            "$1" "$sd_saida" "$sd_erro" >&2
    fi
    return 1
}

# A conferência do `oficial`, em **cada** Mach-O e no app:
#
#   conferir_assinatura_oficial_do_mac <.app> <time> [sem-carimbo]
#
# - `codesign --verify --deep --strict` do app inteiro;
# - o requisito Developer ID com `subject.OU` igual ao time esperado;
# - `TeamIdentifier` igual ao time;
# - carimbo de tempo seguro (`Timestamp=`; `Signed Time=` é o relógio local e
#   não conta). Só o `ensaio` com identidade real o dispensa, e só pelo
#   terceiro argumento `sem-carimbo`; no `oficial` o argumento é ignorado e o
#   carimbo é exigido sempre. Nenhuma variável de ambiente mexe nisso;
# - flag de hardened runtime;
# - o identificador do app, e o requisito designado com o time;
# - os direitos (`conferir_direitos_do_mac`).
#
# Não precisa do chaveiro: confere o que está no arquivo, e por isso roda igual
# no tar extraído e no DMG montado.
conferir_assinatura_oficial_do_mac() {
    co_app="$1"
    co_time="$2"
    # A dispensa só vale com `ensaio` **explícito**: no `oficial`, no `local`
    # e num modo inválido o carimbo é exigido, com ou sem o argumento.
    co_carimbo=exigido
    if [ "${3:-}" = sem-carimbo ] && [ "$(modo_da_assinatura_do_mac 2>/dev/null)" = ensaio ]; then
        co_carimbo=dispensado
    fi
    if [ -z "$co_time" ]; then
        printf 'conferir a assinatura oficial pede o time esperado (SEELE_MAC_TIME).\n' >&2
        return 1
    fi
    if [ ! -d "$co_app" ]; then
        printf 'não achei o .app em %s para conferir a assinatura.\n' "$co_app" >&2
        return 1
    fi
    if ! codesign --verify --deep --strict --verbose=2 "$co_app" 2>/dev/null; then
        printf 'a assinatura de %s não confere (codesign --verify --deep --strict):\n' "$co_app" >&2
        codesign --verify --deep --strict --verbose=2 "$co_app" >&2 2>&1 || true
        return 1
    fi
    co_ruins=0
    co_principal=$(executavel_principal_do_mac "$co_app") || return 1
    if ! co_machos=$(machos_de_dentro_do_mac "$co_app"); then
        printf 'não consegui listar os Mach-O de %s para conferir.\n' "$co_app" >&2
        return 1
    fi
    co_velho_ifs=$IFS
    IFS='
'
    for co_um in "$co_app" "$co_principal" $co_machos; do
        IFS=$co_velho_ifs
        co_rotulo=${co_um#"$co_app"/}
        [ "$co_um" = "$co_app" ] && co_rotulo=$(basename "$co_app")
        if ! satisfaz_developer_id_do_mac "$co_um" "$co_time"; then
            printf '%s não está assinado com Developer ID Application do time %s.\n' "$co_rotulo" "$co_time" >&2
            co_ruins=1
            continue
        fi
        co_detalhes=$(detalhes_do_mac "$co_um")
        if ! printf '%s\n' "$co_detalhes" | grep -qx "TeamIdentifier=$co_time"; then
            printf '%s: TeamIdentifier não é %s.\n' "$co_rotulo" "$co_time" >&2
            co_ruins=1
        fi
        if [ "$co_carimbo" = exigido ] &&
            ! printf '%s\n' "$co_detalhes" | grep -q '^Timestamp='; then
            printf '%s: sem carimbo de tempo seguro (assine com --timestamp).\n' "$co_rotulo" >&2
            co_ruins=1
        fi
        if ! tem_runtime_do_mac "$co_detalhes"; then
            printf '%s: sem hardened runtime (--options runtime).\n' "$co_rotulo" >&2
            co_ruins=1
        fi
        if [ "$co_carimbo" = dispensado ]; then
            printf '→ %s: Developer ID do time %s, hardened runtime (carimbo não pedido no ensaio)\n' "$co_rotulo" "$co_time"
        else
            printf '→ %s: Developer ID do time %s, carimbo seguro, hardened runtime\n' "$co_rotulo" "$co_time"
        fi
    done
    IFS=$co_velho_ifs
    co_ident=$(detalhes_do_mac "$co_app" | sed -n 's/^Identifier=//p')
    if [ "$co_ident" != "$IDENTIFICADOR_DO_APP_MAC" ]; then
        printf 'o identificador do app é «%s», e não %s.\n' "$co_ident" "$IDENTIFICADOR_DO_APP_MAC" >&2
        co_ruins=1
    fi
    co_requisito=$(requisito_do_mac "$co_app")
    printf '→ requisito designado do app: %s\n' "$co_requisito"
    case "$co_requisito" in
        *"identifier \"$IDENTIFICADOR_DO_APP_MAC\""*"anchor apple generic"*"subject.OU] = $co_time"* | \
            *"identifier \"$IDENTIFICADOR_DO_APP_MAC\""*"anchor apple generic"*"subject.OU] = \"$co_time\""*) ;;
        *)
            printf 'o requisito designado não é o de Developer ID do time %s.\n' "$co_time" >&2
            co_ruins=1
            ;;
    esac
    conferir_direitos_do_mac "$co_app" || co_ruins=1
    return "$co_ruins"
}

# A conferência Developer ID de **um** código solto — o DMG, o `seeled` avulso
# da CLI —, sempre com carimbo, porque só é chamada no `oficial`:
#
#   conferir_codigo_oficial_do_mac <caminho> <time> <runtime: sim|nao>
#
# - `codesign --verify --strict`;
# - o requisito Developer ID com `subject.OU` igual ao time;
# - `TeamIdentifier` igual ao time;
# - `Timestamp=` (o carimbo seguro da Apple);
# - com `sim`, a flag de hardened runtime (o DMG não tem: runtime é de
#   executável).
conferir_codigo_oficial_do_mac() {
    cc_alvo="$1"
    cc_time="$2"
    cc_runtime="${3:-nao}"
    cc_nome=$(basename "$cc_alvo")
    if [ -z "$cc_time" ]; then
        printf 'conferir %s pede o time esperado (SEELE_MAC_TIME).\n' "$cc_nome" >&2
        return 1
    fi
    if ! codesign --verify --strict "$cc_alvo" 2>/dev/null; then
        printf 'a assinatura de %s não confere (codesign --verify --strict).\n' "$cc_nome" >&2
        return 1
    fi
    if ! satisfaz_developer_id_do_mac "$cc_alvo" "$cc_time"; then
        printf '%s não está assinado com Developer ID Application do time %s.\n' "$cc_nome" "$cc_time" >&2
        return 1
    fi
    cc_ruins=0
    cc_detalhes=$(detalhes_do_mac "$cc_alvo")
    if ! printf '%s\n' "$cc_detalhes" | grep -qx "TeamIdentifier=$cc_time"; then
        printf '%s: TeamIdentifier não é %s.\n' "$cc_nome" "$cc_time" >&2
        cc_ruins=1
    fi
    if ! printf '%s\n' "$cc_detalhes" | grep -q '^Timestamp='; then
        printf '%s: sem carimbo de tempo seguro (assine com --timestamp).\n' "$cc_nome" >&2
        cc_ruins=1
    fi
    if [ "$cc_runtime" = sim ] && ! tem_runtime_do_mac "$cc_detalhes"; then
        printf '%s: sem hardened runtime (--options runtime).\n' "$cc_nome" >&2
        cc_ruins=1
    fi
    if [ "$cc_ruins" -eq 0 ]; then
        printf '→ %s: Developer ID do time %s, carimbo seguro (%s)%s\n' "$cc_nome" "$cc_time" \
            "$(printf '%s\n' "$cc_detalhes" | sed -n 's/^Timestamp=//p' | head -n 1)" \
            "$([ "$cc_runtime" = sim ] && printf ', hardened runtime')"
    fi
    return "$cc_ruins"
}

# A conferência do `ensaio`: a mesma, com ad-hoc no lugar do Developer ID.
# Hardened runtime e direitos em todos os Mach-O; requisito por cdhash.
conferir_assinatura_de_ensaio_do_mac() {
    ce_app="$1"
    if ! codesign --verify --deep --strict --verbose=2 "$ce_app" 2>/dev/null; then
        printf 'a assinatura de %s não confere (codesign --verify --deep --strict):\n' "$ce_app" >&2
        codesign --verify --deep --strict --verbose=2 "$ce_app" >&2 2>&1 || true
        return 1
    fi
    ce_ruins=0
    ce_principal=$(executavel_principal_do_mac "$ce_app") || return 1
    if ! ce_machos=$(machos_de_dentro_do_mac "$ce_app"); then
        printf 'não consegui listar os Mach-O de %s para conferir.\n' "$ce_app" >&2
        return 1
    fi
    ce_velho_ifs=$IFS
    IFS='
'
    for ce_um in "$ce_app" "$ce_principal" $ce_machos; do
        IFS=$ce_velho_ifs
        ce_rotulo=${ce_um#"$ce_app"/}
        [ "$ce_um" = "$ce_app" ] && ce_rotulo=$(basename "$ce_app")
        ce_detalhes=$(detalhes_do_mac "$ce_um")
        if ! printf '%s\n' "$ce_detalhes" | grep -qx 'Signature=adhoc'; then
            printf '%s: o ensaio assina ad-hoc, e esta assinatura não é.\n' "$ce_rotulo" >&2
            ce_ruins=1
        fi
        if ! tem_runtime_do_mac "$ce_detalhes"; then
            printf '%s: sem hardened runtime (--options runtime).\n' "$ce_rotulo" >&2
            ce_ruins=1
        else
            printf '→ %s: ad-hoc, hardened runtime\n' "$ce_rotulo"
        fi
    done
    IFS=$ce_velho_ifs
    ce_requisito=$(requisito_do_mac "$ce_app")
    printf '→ requisito designado do app: %s\n' "$ce_requisito"
    case "$ce_requisito" in
        cdhash*) ;;
        *)
            printf 'no ensaio (ad-hoc) o requisito deveria ser um cdhash: %s\n' "$ce_requisito" >&2
            ce_ruins=1
            ;;
    esac
    conferir_direitos_do_mac "$ce_app" || ce_ruins=1
    return "$ce_ruins"
}

# =========================================================================
# Notarização, grampo, o tar do atualizador e o DMG — nesta ordem.
# =========================================================================

# Notariza e grampeia um `.app`, um `.dmg` ou um arquivo solto:
#
#   notarizar_do_mac <alvo> <pasta para o registro da Apple>
#
# No `oficial`: o `.app` (e o arquivo solto) vão num ZIP feito pelo `ditto`, o
# `.dmg` vai como está; `notarytool submit --wait`; o registro da Apple fica na
# pasta dada, aceito ou não; só `Accepted` segue; depois `stapler staple` e
# `stapler validate` (um arquivo solto não aceita grampo: o Gatekeeper o
# confere pela rede).
#
# **O registro é obrigatório em cada envio.** Aceito pela resposta do `submit`,
# o registro (`notarytool log`) tem de baixar e de dizer o mesmo: o `jobId`
# deste envio, `status` Accepted, o SHA-256 do arquivo enviado (**obrigatório**:
# sem o campo, vazio ou diferente, para) e nenhum problema que não seja
# `warning` (`error`, gravidade ausente ou desconhecida, item ilegível: para).
# Sem o registro, ou com ele discordando, para aqui — antes do grampo. Os
# avisos (`warning`) são contados e mostrados, e não param.
#
# No `ensaio` (e no `local`): **não envia nada**. Diz em negrito que a Apple
# entraria ali e devolve 0, para que o resto da ordem seja ensaiado.
notarizar_do_mac() {
    nz_alvo="$1"
    nz_registros="$2"
    nz_nome=$(basename "$nz_alvo")
    if [ "$(modo_da_assinatura_do_mac 2>/dev/null)" != oficial ]; then
        case "$nz_alvo" in
            *.app | *.dmg) nz_e_grampo=" e seria grampeado (stapler staple)" ;;
            *) nz_e_grampo=" (binário solto não leva grampo)" ;;
        esac
        negrito_do_mac "ENSAIO: aqui $nz_nome iria à Apple (notarytool submit --wait)$nz_e_grampo."
        printf '%s\n' "       Nada foi enviado. Sem notarização, o Gatekeeper recusa este pacote." >&2
        return 0
    fi
    mkdir -p "$nz_registros" || return 1
    case "$nz_alvo" in
        *.dmg) nz_envio="$nz_alvo" ;;
        *)
            nz_envio="$nz_registros/$nz_nome.zip"
            rm -f "$nz_envio"
            if ! ditto -c -k --sequesterRsrc --keepParent "$nz_alvo" "$nz_envio"; then
                printf 'não consegui fazer o ZIP de %s para a notarização.\n' "$nz_nome" >&2
                return 1
            fi
            ;;
    esac
    printf '→ notarizando %s (notarytool submit --wait; costuma levar minutos)\n' "$nz_nome"
    nz_resposta="$nz_registros/notarizacao-$nz_nome.resposta.json"
    xcrun notarytool submit "$nz_envio" --keychain-profile "$SEELE_MAC_PERFIL_NOTARIZACAO" \
        --wait --output-format json > "$nz_resposta" 2> "$nz_registros/notarizacao-$nz_nome.erro.txt"
    nz_saida=$?
    nz_id=$(python3 -c 'import json, sys
try:
    print(json.load(open(sys.argv[1])).get("id", ""))
except Exception:
    pass' "$nz_resposta")
    nz_estado=$(python3 -c 'import json, sys
try:
    print(json.load(open(sys.argv[1])).get("status", ""))
except Exception:
    pass' "$nz_resposta")
    nz_registro="$nz_registros/notarizacao-$nz_nome.registro.json"
    rm -f "$nz_registro"
    nz_tem_registro=nao
    if [ -n "$nz_id" ] && xcrun notarytool log "$nz_id" --keychain-profile "$SEELE_MAC_PERFIL_NOTARIZACAO" \
        "$nz_registro" >/dev/null 2>"$nz_registros/notarizacao-$nz_nome.registro.erro.txt" &&
        [ -s "$nz_registro" ]; then
        nz_tem_registro=sim
    fi
    if [ "$nz_saida" -ne 0 ] || [ "$nz_estado" != Accepted ]; then
        printf 'a Apple não aceitou %s (estado «%s», id «%s», saída %s).\n' \
            "$nz_nome" "${nz_estado:-sem resposta}" "${nz_id:-—}" "$nz_saida" >&2
        printf 'O registro está em %s. Nada depois deste passo foi feito.\n' "$nz_registros" >&2
        head -c 1500 "$nz_registro" >&2 2>/dev/null || true
        head -c 600 "$nz_registros/notarizacao-$nz_nome.erro.txt" >&2 2>/dev/null || true
        return 1
    fi
    if [ "$nz_tem_registro" != sim ]; then
        printf 'a Apple aceitou %s (id %s), mas o registro do envio não baixou (notarytool log):\n' \
            "$nz_nome" "$nz_id" >&2
        head -c 600 "$nz_registros/notarizacao-$nz_nome.registro.erro.txt" >&2 2>/dev/null || true
        printf '\nSem o registro conferido, nada é grampeado. Baixe-o de novo com:\n' >&2
        printf '  xcrun notarytool log %s --keychain-profile "%s" registro.json\n' \
            "$nz_id" "$SEELE_MAC_PERFIL_NOTARIZACAO" >&2
        return 1
    fi
    # O `shasum` sozinho na substituição, e não num pipe (revisão 3 do Snake):
    # em `$(shasum … | cut …)` o retorno é o do `cut`, e uma soma que falhou
    # depois de imprimir um texto plausível passava. O campo sai por expansão,
    # e tem de ser exatamente 64 dígitos hexadecimais.
    if ! nz_soma=$(shasum -a 256 "$nz_envio"); then
        printf 'não consegui somar %s para conferir o registro (o shasum falhou). Nada foi grampeado.\n' "$nz_envio" >&2
        return 1
    fi
    nz_sha=${nz_soma%%[!0-9A-Fa-f]*}
    case "$nz_sha" in
        *[!0-9a-f]* | "")
            printf 'a soma de %s não saiu como SHA-256 («%s»). Nada foi grampeado.\n' "$nz_envio" \
                "$(printf '%s' "$nz_soma" | head -c 100)" >&2
            return 1
            ;;
    esac
    if [ "${#nz_sha}" -ne 64 ]; then
        printf 'a soma de %s não saiu como SHA-256 («%s»). Nada foi grampeado.\n' "$nz_envio" \
            "$(printf '%s' "$nz_soma" | head -c 100)" >&2
        return 1
    fi
    if ! nz_conferido=$(python3 -I -c 'import json, sys
registro, envio, sha = sys.argv[1], sys.argv[2], sys.argv[3]
try:
    dados = json.load(open(registro))
except Exception as erro:
    print("o registro não é JSON legível: %s" % erro)
    sys.exit(1)
if not isinstance(dados, dict):
    print("o registro não é um objeto JSON")
    sys.exit(1)
erros = []
if dados.get("jobId") != envio:
    erros.append("é de outro envio (jobId %r, esperado %r)" % (dados.get("jobId"), envio))
if dados.get("status") != "Accepted":
    erros.append("diz status %r, e não Accepted" % dados.get("status"))
soma = dados.get("sha256")
if not isinstance(soma, str) or not soma.strip():
    erros.append("não traz o sha256 do arquivo enviado (sem ele, não há prova de que é este arquivo)")
elif soma.strip().lower() != sha.lower():
    erros.append("é de outro arquivo (sha256 %s, enviado %s)" % (soma, sha))
problemas = dados.get("issues")
if problemas is None:
    problemas = []
if not isinstance(problemas, list):
    erros.append("a lista de problemas (issues) não é uma lista: %r" % (problemas,))
    problemas = []
avisos = 0
for p in problemas:
    if not isinstance(p, dict):
        erros.append("problema ilegível: %r" % (p,))
        continue
    gravidade = p.get("severity")
    if gravidade == "warning":
        avisos += 1
    elif gravidade == "error":
        erros.append("problema: %s (%s)" % (p.get("message"), p.get("path")))
    else:
        erros.append("problema sem gravidade reconhecida (%r): %s (%s)" % (gravidade, p.get("message"), p.get("path")))
if erros:
    print("; ".join(erros))
    sys.exit(1)
print("%d aviso(s), sha256 confere" % avisos)
' "$nz_registro" "$nz_id" "$nz_sha"); then
        printf 'o registro da notarização de %s não confere: %s\n' "$nz_nome" "$nz_conferido" >&2
        printf 'O registro está em %s. Nada foi grampeado.\n' "$nz_registro" >&2
        return 1
    fi
    printf '→ %s: Accepted (id %s; registro conferido: %s)\n' "$nz_nome" "$nz_id" "$nz_conferido"
    case "$nz_alvo" in
        *.app | *.dmg)
            if ! xcrun stapler staple "$nz_alvo"; then
                printf 'não consegui grampear o tíquete em %s.\n' "$nz_nome" >&2
                return 1
            fi
            if ! xcrun stapler validate "$nz_alvo"; then
                printf 'o grampo de %s não confere (stapler validate).\n' "$nz_nome" >&2
                return 1
            fi
            printf '→ %s: grampeado e validado\n' "$nz_nome"
            ;;
    esac
}

# O tar do atualizador, a partir do `.app` **já grampeado**, no formato que o
# Tauri faz e que o atualizador dele lê (`tauri-plugin-updater`, macOS: tira o
# primeiro componente de cada caminho): tudo debaixo de `SEELE.app/`, sem
# metadados do Mac (`._*`), sem atributos estendidos, dono numérico.
#
#   empacotar_tar_do_atualizador_do_mac <.app> <saída .app.tar.gz>
#
# O tíquete grampeado é arquivo (`Contents/CodeResources`), e não atributo, e
# por isso atravessa o tar.
empacotar_tar_do_atualizador_do_mac() {
    et_app="$1"
    et_saida="$2"
    rm -f "$et_saida" "$et_saida.sig"
    if ! COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs --no-acls --no-fflags --numeric-owner \
        -czf "$et_saida" -C "$(dirname "$et_app")" "$(basename "$et_app")"; then
        printf 'não consegui fazer o tar do atualizador de %s.\n' "$et_app" >&2
        return 1
    fi
    # A listagem é lida uma vez, com o código de saída conferido: um tar que
    # não lista não pode passar por «nada fora do app».
    if ! et_lista=$(tar -tzf "$et_saida") || [ -z "$et_lista" ]; then
        printf 'não consegui listar o tar do atualizador %s.\n' "$et_saida" >&2
        return 1
    fi
    et_fora=$(printf '%s\n' "$et_lista" | grep -v "^$(basename "$et_app")\(/\|$\)" || true)
    if [ -n "$et_fora" ]; then
        printf 'o tar do atualizador tem entradas fora de %s:\n%s\n' "$(basename "$et_app")" "$et_fora" >&2
        return 1
    fi
    if printf '%s\n' "$et_lista" | grep -q '/\._'; then
        printf 'o tar do atualizador levou metadados do Mac (._*).\n' >&2
        return 1
    fi
    printf '→ tar do atualizador: %s (%s entradas)\n' "$et_saida" "$(printf '%s\n' "$et_lista" | grep -c .)"
}

# Assina o tar com a chave do atualizador, a do ambiente
# (`TAURI_SIGNING_PRIVATE_KEY` e a senha), que é a que já está instalada nos
# clientes. A chave não vai em argumento.
assinar_tar_do_atualizador_do_mac() {
    if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
        printf 'sem TAURI_SIGNING_PRIVATE_KEY no ambiente, o tar do atualizador não é assinado.\n' >&2
        return 1
    fi
    rm -f "$1.sig"
    if ! cargo tauri signer sign "$1" >/dev/null 2>"$1.erro"; then
        printf 'não consegui assinar %s com a chave do atualizador:\n%s\n' "$1" "$(head -c 400 "$1.erro")" >&2
        rm -f "$1.erro"
        return 1
    fi
    rm -f "$1.erro"
    if [ ! -s "$1.sig" ]; then
        printf '«cargo tauri signer sign» não deixou o .sig ao lado de %s.\n' "$1" >&2
        return 1
    fi
    printf '→ assinado com a chave do atualizador: %s.sig\n' "$(basename "$1")"
}

# A chave pública que os clientes instalados têm (`plugins.updater.pubkey` do
# `tauri.conf.json`), em base64 como lá.
chave_publica_do_atualizador() {
    python3 -c 'import json, sys
print(json.load(open(sys.argv[1], encoding="utf-8")).get("plugins", {}).get("updater", {}).get("pubkey", "").strip())' "$1"
}

# Confere um `.sig` do atualizador contra a chave pública, pelo `minisign` —
# o mesmo algoritmo e o mesmo formato que o `tauri-plugin-updater` confere no
# cliente. Os dois arquivos do Tauri são base64 do texto do minisign.
#
#   conferir_sig_do_atualizador_do_mac <arquivo> <arquivo.sig> <chave pública em base64>
conferir_sig_do_atualizador_do_mac() {
    if ! command -v minisign >/dev/null 2>&1; then
        printf 'conferir a assinatura do atualizador precisa do minisign (brew install minisign).\n' >&2
        return 1
    fi
    if [ -z "$3" ]; then
        printf 'não há chave pública do atualizador para conferir %s.\n' "$(basename "$1")" >&2
        return 1
    fi
    cs_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-sig.XXXXXX") || return 1
    if ! printf '%s' "$3" | python3 -c 'import base64, sys
sys.stdout.buffer.write(base64.b64decode(sys.stdin.read().strip()))' > "$cs_dir/chave.pub" ||
        ! python3 -c 'import base64, sys
sys.stdout.buffer.write(base64.b64decode(open(sys.argv[1]).read().strip()))' "$2" > "$cs_dir/assinatura.minisig"; then
        printf 'a chave pública ou o .sig de %s não é base64.\n' "$(basename "$1")" >&2
        rm -rf "$cs_dir"
        return 1
    fi
    if ! cs_saida=$(minisign -V -q -m "$1" -x "$cs_dir/assinatura.minisig" -p "$cs_dir/chave.pub" 2>&1); then
        printf '%s NÃO confere com a chave pública do atualizador:\n%s\n' "$(basename "$1")" "$cs_saida" >&2
        rm -rf "$cs_dir"
        return 1
    fi
    rm -rf "$cs_dir"
    printf '→ %s confere com a chave pública do atualizador\n' "$(basename "$2")"
}

# O DMG, a partir do **mesmo** `.app` grampeado, com o arranjo de janela que o
# Tauri dá ao dele (`bundle_dmg.sh`, que o build com `--bundles app,dmg` deixa
# em `target/release/bundle/dmg/`; os números são os que o Tauri passa, medidos
# com `cargo tauri bundle -vv`).
#
#   criar_dmg_do_mac <.app> <saída .dmg> <bundle_dmg.sh> <ícone .icns>
criar_dmg_do_mac() {
    cg_app="$1"
    cg_saida="$2"
    cg_script="$3"
    cg_icone="$4"
    if [ ! -x "$cg_script" ]; then
        printf 'não achei o bundle_dmg.sh do Tauri em %s (ele sai do build com --bundles app,dmg).\n' "$cg_script" >&2
        return 1
    fi
    rm -f "$cg_saida"
    if ! (cd "$(dirname "$cg_app")" && "$cg_script" --volname SEELE \
        --icon "$(basename "$cg_app")" 180 170 --app-drop-link 480 170 --window-size 660 400 \
        --hide-extension "$(basename "$cg_app")" --volicon "$cg_icone" \
        "$cg_saida" "$(basename "$cg_app")"); then
        printf 'não consegui montar o DMG %s.\n' "$cg_saida" >&2
        return 1
    fi
    [ -s "$cg_saida" ] || {
        printf 'o bundle_dmg.sh terminou sem deixar %s.\n' "$cg_saida" >&2
        return 1
    }
}

# Assina o DMG (sem hardened runtime, que é de executável): identidade real
# com carimbo seguro, ou ad-hoc sem carimbo.
assinar_dmg_do_mac() {
    set -- "$1" "$2" "$(carimbo_do_mac "$2")"
    if ! codesign --force --sign "$2" "$3" "$1"; then
        printf 'não consegui assinar o DMG %s.\n' "$1" >&2
        return 1
    fi
    printf '→ DMG assinado: %s\n' "$(basename "$1")"
}

# A conferência final, nos dois produtos **como saem**: o tar extraído e o DMG
# montado. Assinatura de todos os Mach-O; no `oficial`, também o tíquete e o
# Gatekeeper; e o app dos dois tem de ser o mesmo, arquivo por arquivo.
#
#   conferir_entrega_final_do_mac <.app.tar.gz> <.dmg> <identidade ou ->
conferir_entrega_final_do_mac() {
    cf_tar="$1"
    cf_dmg="$2"
    cf_identidade="$3"
    cf_modo=$(modo_da_assinatura_do_mac 2>/dev/null) || cf_modo=local
    cf_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-entrega-mac.XXXXXX") || return 1
    cf_ruins=0

    printf '→ conferindo o tar extraído\n'
    mkdir -p "$cf_dir/tar"
    if ! tar -xzf "$cf_tar" -C "$cf_dir/tar"; then
        printf 'não consegui extrair %s.\n' "$cf_tar" >&2
        rm -rf "$cf_dir"
        return 1
    fi
    conferir_assinatura_do_mac "$cf_dir/tar/SEELE.app" "$cf_identidade" || cf_ruins=1
    if [ "$cf_modo" = oficial ]; then
        xcrun stapler validate "$cf_dir/tar/SEELE.app" || cf_ruins=1
        if ! cf_gk=$(spctl -a -vv -t exec "$cf_dir/tar/SEELE.app" 2>&1); then
            printf 'o Gatekeeper recusou o app do tar:\n%s\n' "$cf_gk" >&2
            cf_ruins=1
        else
            printf '→ Gatekeeper, app do tar: %s\n' "$(printf '%s' "$cf_gk" | tr '\n' ' ')"
        fi
    fi

    printf '→ conferindo o DMG\n'
    if [ "$cf_modo" = oficial ]; then
        # Requisito, time **e carimbo**, conferidos aqui por si, e não
        # deixados por conta do Gatekeeper e do tíquete logo abaixo.
        conferir_codigo_oficial_do_mac "$cf_dmg" "${SEELE_MAC_TIME:-}" nao || cf_ruins=1
        xcrun stapler validate "$cf_dmg" || cf_ruins=1
        if ! cf_gk=$(spctl -a -vv -t open --context context:primary-signature "$cf_dmg" 2>&1); then
            printf 'o Gatekeeper recusou o DMG:\n%s\n' "$cf_gk" >&2
            cf_ruins=1
        else
            printf '→ Gatekeeper, DMG: %s\n' "$(printf '%s' "$cf_gk" | tr '\n' ' ')"
        fi
    else
        if ! codesign --verify --strict "$cf_dmg" 2>/dev/null; then
            printf 'a assinatura do DMG não confere.\n' >&2
            cf_ruins=1
        else
            printf '→ DMG: %s\n' "$(codesign -dvv "$cf_dmg" 2>&1 | grep -E '^(Signature|Identifier)=' | tr '\n' ' ')"
        fi
        cf_gk=$(spctl -a -vv -t open --context context:primary-signature "$cf_dmg" 2>&1 || true)
        printf '→ Gatekeeper, DMG (esperado recusar, sem notarização): %s\n' "$(printf '%s' "$cf_gk" | tr '\n' ' ')"
    fi
    mkdir -p "$cf_dir/montado"
    if ! hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$cf_dir/montado" "$cf_dmg" >/dev/null 2>&1; then
        printf 'não consegui montar %s.\n' "$cf_dmg" >&2
        rm -rf "$cf_dir"
        return 1
    fi
    if [ ! -d "$cf_dir/montado/SEELE.app" ]; then
        printf 'o DMG não tem SEELE.app na raiz.\n' >&2
        cf_ruins=1
    else
        conferir_assinatura_do_mac "$cf_dir/montado/SEELE.app" "$cf_identidade" || cf_ruins=1
        if [ "$cf_modo" = oficial ]; then
            xcrun stapler validate "$cf_dir/montado/SEELE.app" || cf_ruins=1
        fi
        if cf_diff=$(diff -qr "$cf_dir/tar/SEELE.app" "$cf_dir/montado/SEELE.app" 2>&1); then
            printf '→ o app do tar e o do DMG são o mesmo, arquivo por arquivo\n'
        else
            printf 'o app do tar e o do DMG diferem:\n%s\n' "$cf_diff" >&2
            cf_ruins=1
        fi
    fi
    if hdiutil detach "$cf_dir/montado" >/dev/null 2>&1 ||
        hdiutil detach -force "$cf_dir/montado" >/dev/null 2>&1; then
        rm -rf "$cf_dir"
    else
        # Nunca `rm -rf` num ponto ainda montado.
        printf 'não consegui desmontar %s; desmonte com: hdiutil detach "%s"\n' \
            "$cf_dir/montado" "$cf_dir/montado" >&2
        cf_ruins=1
    fi
    return "$cf_ruins"
}
