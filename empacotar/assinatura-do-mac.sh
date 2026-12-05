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

# Confere o `.app` assinado: a assinatura inteira válida, o requisito designado
# do app com o identificador e o certificado, e cada executável de dentro
# (`seele-app`, `seeled`) assinado com o **mesmo** certificado.
#
#   conferir_assinatura_do_mac <caminho do .app> <identidade ou ->
#
# Devolve 1 dizendo o que não bateu. Com `-`, só confere que é ad-hoc.
conferir_assinatura_do_mac() {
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
    ca_esperada=$(security find-identity -p codesigning 2>/dev/null |
        grep -F -e "\"$ca_identidade\"" -e " $ca_identidade " | head -n 1 |
        awk '{print $2}' | tr 'A-F' 'a-f')
    if [ -n "$ca_esperada" ] && [ "$ca_esperada" != "$ca_folha" ]; then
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
