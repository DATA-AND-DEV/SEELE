#!/bin/sh
# Instala o `seeled` a partir de um release do GitHub.
#
#   curl -fsSL https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh | sh
#
# Antes de rodar isso: você está prestes a executar um script que veio da rede.
# Num produto cujo argumento é não depender de terceiros, isso merece um
# segundo de atenção. Duas alternativas melhores, se preferir:
#
#   1. Baixe, leia, e só então rode:
#        curl -fsSLO https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh
#        less install.sh && sh install.sh
#
#   2. Não use script nenhum: pegue o `.tar.gz` na aba Releases de
#      DATA-AND-DEV/SEELE-RELEASES, confira a soma contra o `SHA256SUMS`
#      publicado ao lado, e descompacte onde quiser.
#
# O que este script faz, e nada além: descobre o sistema, baixa a lista de
# somas da versão pedida e confere nela que a versão publica o servidor para
# este sistema, baixa o pacote, **confere a soma SHA-256** contra aquela lista,
# e copia o binário para um diretório. Não mexe no seu shell, não escreve em
# `/usr`, não pede `sudo`, não manda nada para lugar nenhum.
#
# Variáveis:
#   SEELE_VERSION  versão a instalar (padrão: a última publicada)
#   SEELE_BIN      onde instalar (padrão: ~/.local/bin)
#   SEELE_BASE     de onde baixar (padrão: os releases de
#                  DATA-AND-DEV/SEELE-RELEASES). Serve para espelho interno — e
#                  é o que torna este script testável, em vez de só escrito.
#
# **O modo servidor** (`--servidor`, numa VPS Debian ou Ubuntu, x86_64 ou
# arm64) é o oposto do de cima, e por isso só existe quando pedido: ele precisa
# de root, escreve em `/usr/local/bin`, cria o usuário de sistema `seele`, a
# pasta `/var/lib/seele` e o serviço `seeled.service` do systemd, libera a
# porta do SEELE no `ufw` (se ele estiver ligado), liga o serviço e imprime o
# convite do dono. Com `--cego`, o servidor nasce cego (ADR 0076): guarda tudo
# trancado, e só quem está no grupo tem a chave. O passo a passo, em linguagem
# simples, está em `docs/servidor-na-vps.md`.
#
#   curl -fsSL https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh | sudo sh -s -- --servidor --cego
#
# Rodar de novo atualiza o programa e não mexe nos dados. `--desinstalar` para
# e tira o serviço, e não apaga `/var/lib/seele`.
#
#   SEELE_RAIZ     só para os testes: uma raiz falsa onde o modo servidor
#                  escreve no lugar de `/` (padrão: vazio, a raiz de verdade).

set -eu

# **Dois repositórios, e não um.** As versões moram em SEELE-RELEASES: é lá que
# o `empacotar/publicar.sh` publica, e é para lá que o atualizador do app
# aponta primeiro. O código mora em SEELE, e serve aqui só para a dica de
# compilar.
#
# Antes eram o mesmo nome numa variável só, e este script baixava do
# repositório do código, onde a última versão publicada é a v0.10.0 (medido em
# 04/10/2026): a linha do README instalava, sem avisar, um servidor que nenhum
# cliente 0.15 alcança. O teste
# `os_instaladores_de_uma_linha_baixam_de_onde_o_publicar_publica`, do `xtask`,
# exige que esta casa esteja entre as do `publicar.sh`.
REPO_DAS_VERSOES="DATA-AND-DEV/SEELE-RELEASES"
REPO_DO_CODIGO="DATA-AND-DEV/SEELE"
BIN="${SEELE_BIN:-$HOME/.local/bin}"

erro() {
    printf '\nerro: %s\n' "$1" >&2
    exit 1
}

precisa() {
    command -v "$1" >/dev/null 2>&1 || erro "preciso de \`$1\` e não achei."
}

# O que dizer a quem não tem pacote: compilar do código-fonte, e como.
COMPILAR="Compile do código-fonte: git clone https://github.com/$REPO_DO_CODIGO && cd SEELE && cargo build --release --bin seeled"

aviso() {
    printf '\naviso: %s\n' "$1" >&2
}

ajuda() {
    cat <<'AJUDA'
uso:
  sh install.sh                         instala o seeled em ~/.local/bin (sem sudo)
  sh install.sh --servidor              instala o seeled como serviço numa VPS
  sh install.sh --servidor --cego       o mesmo, com o servidor cego
  sh install.sh --servidor --cego --endereco 203.0.113.7
                                        o endereço público da VPS, que vai no
                                        convite do dono (sem ele, o desta máquina)
  sh install.sh --desinstalar           para e tira o serviço (os dados ficam)

Pela rede, os argumentos vão depois de "sh -s --":
  curl -fsSL https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh | sudo sh -s -- --servidor --cego
AJUDA
}

# ----------------------------------------------------------------- opções

MODO=pessoal
CEGO=nao
DESINSTALAR=nao
# O endereço público que vai no convite do dono (`seeled convite --endereco`).
# Numa VPS que recebe o IP público por fora da máquina, o `seeled` só conhece o
# interno; quem sabe o público é o painel do provedor.
ENDERECO="${SEELE_ENDERECO:-}"
# Sem `shift`: o "$@" inteiro ainda serve ao `sudo` lá embaixo.
espera_endereco=nao
for argumento in "$@"; do
    if [ "$espera_endereco" = sim ]; then
        ENDERECO=$argumento
        espera_endereco=nao
        continue
    fi
    case "$argumento" in
        --servidor)    MODO=servidor ;;
        --cego)        CEGO=sim ;;
        --desinstalar) DESINSTALAR=sim ;;
        --endereco)    espera_endereco=sim ;;
        --endereco=*)  ENDERECO=${argumento#--endereco=} ;;
        --ajuda|-h)    ajuda; exit 0 ;;
        *) erro "não conheço a opção «${argumento}». Veja as que existem com: sh install.sh --ajuda" ;;
    esac
done
if [ "$espera_endereco" = sim ]; then
    erro "--endereco precisa do endereço público da VPS, por exemplo:
       sh install.sh --servidor --cego --endereco 203.0.113.7"
fi
case "$ENDERECO" in
    *[!A-Za-z0-9.:\[\]-]*)
        erro "o endereço «${ENDERECO}» tem caractere que não cabe num endereço.
       Use só o IP ou o nome da VPS, com a porta se quiser: 203.0.113.7 ou vps.exemplo.com:8383" ;;
esac
if [ -n "$ENDERECO" ] && [ "$MODO" != servidor ]; then
    erro "--endereco vale só junto com --servidor:
       sh install.sh --servidor --cego --endereco 203.0.113.7"
fi
if [ "$DESINSTALAR" = sim ]; then
    MODO=servidor
fi
if [ "$CEGO" = sim ] && [ "$MODO" != servidor ]; then
    erro "--cego vale só junto com --servidor:
       sh install.sh --servidor --cego"
fi

# ------------------------------------------------------------ modo servidor
#
# Os caminhos de verdade, que vão escritos na unidade do systemd, e a raiz onde
# o script mexe: vazia numa VPS, uma pasta temporária nos testes.

RAIZ="${SEELE_RAIZ:-}"
BIN_DO_SERVIDOR=/usr/local/bin
DADOS=/var/lib/seele
UNIDADE=/etc/systemd/system/seeled.service
# A porta é a `DEFAULT_PORT` de `crates/seele-proto/src/transport.rs`, e só
# UDP: desde a 0.17 o `seeled` fala WebRTC num socket UDP só, o mesmo para o
# app e para a página, e não abre porta TCP nenhuma.
PORTA=8383
# A marca de que o convite do dono já saiu. O banco é do `seeled`, e este
# script não o lê: é a marca que impede um segundo convite de dono a cada vez
# que alguém reexecuta para atualizar.
MARCA_DO_DONO="$DADOS/.convite-do-dono-criado"

conferir_o_sistema_do_servidor() {
    [ "$(uname -s)" = Linux ] || erro "o modo --servidor é para uma VPS com Linux (Debian ou Ubuntu), e esta máquina é $(uname -s).
       Para usar o SEELE neste computador, rode sem --servidor."
    [ -r "${RAIZ}/etc/os-release" ] || erro "não achei /etc/os-release, e não sei que Linux é este.
       O modo --servidor conhece Debian e Ubuntu. Em outro sistema, use o Docker:
       veja docs/servidor-na-vps.md."
    distro=$(sed -n 's/^ID=//p' "${RAIZ}/etc/os-release" | tr -d '"' | head -n1)
    parecido=$(sed -n 's/^ID_LIKE=//p' "${RAIZ}/etc/os-release" | tr -d '"' | head -n1)
    case " $distro $parecido " in
        *" debian "*|*" ubuntu "*) : ;;
        *) erro "o modo --servidor conhece Debian e Ubuntu, e este sistema é ${distro:-desconhecido}.
       Em outro sistema, use o Docker: veja docs/servidor-na-vps.md." ;;
    esac
    case "$(uname -m)" in
        x86_64|amd64)  ARQUITETURA=x86_64 ;;
        aarch64|arm64) ARQUITETURA=arm64 ;;
        *) erro "o modo --servidor funciona em máquinas x86_64 e arm64, e esta é $(uname -m).
       $COMPILAR" ;;
    esac
    command -v systemctl >/dev/null 2>&1 || erro "este sistema não tem o systemd (não achei o \`systemctl\`), e o modo
       --servidor liga o SEELE como um serviço dele. Use o Docker: veja
       docs/servidor-na-vps.md."
}

# O `ufw` só conta se estiver ligado. Em inglês de propósito: a saída do
# `ufw status` é traduzida, e «Status: active» é a forma que se pode comparar.
ufw_ligado() {
    command -v ufw >/dev/null 2>&1 && LC_ALL=C ufw status 2>/dev/null | grep -q '^Status: active'
}

liberar_a_porta() {
    if ufw_ligado; then
        printf 'liberando a porta %s (UDP) no firewall (ufw)... ' "$PORTA"
        ufw allow "$PORTA/udp" comment 'SEELE (seeled)' >/dev/null \
            || erro "o ufw não aceitou liberar a porta $PORTA/udp. Libere à mão: ufw allow $PORTA/udp"
        printf 'liberada\n'
    fi
}

fechar_a_porta() {
    if ufw_ligado; then
        ufw delete allow "$PORTA/udp" >/dev/null 2>&1 || true
        printf 'porta %s (UDP) fechada no firewall (ufw)\n' "$PORTA"
    fi
}

# Roda um comando como o usuário `seele`, na pasta dos dados e com o banco
# dele. `runuser` primeiro, porque é do util-linux e está em todo Debian e
# Ubuntu, até no mínimo, onde o `sudo` nem sempre vem.
como_seele() {
    if command -v runuser >/dev/null 2>&1; then
        (cd "${RAIZ}${DADOS}" && runuser -u seele -- env SEELE_DB="${RAIZ}${DADOS}/seele.db" "$@")
    elif command -v sudo >/dev/null 2>&1; then
        (cd "${RAIZ}${DADOS}" && sudo -u seele env SEELE_DB="${RAIZ}${DADOS}/seele.db" "$@")
    else
        erro "preciso do \`runuser\` ou do \`sudo\` para rodar o seeled como o usuário seele."
    fi
}

# A unidade do systemd. O endurecimento é o que um serviço de rede sem
# privilégio aguenta: o `seeled` só escreve na pasta dele, não precisa de
# nenhuma capacidade de root (a porta 8383 é alta), não executa outro programa
# e roda os mods num interpretador sem JIT (QuickJS, ADR 0045), o que deixa o
# `MemoryDenyWriteExecute` ligado. `AF_NETLINK` fica, porque é por ele que o
# Linux responde as interfaces e o roteador padrão (`if-addrs`, `netdev`).
escrever_a_unidade() {
    if [ "$CEGO" = sim ]; then
        execucao="$BIN_DO_SERVIDOR/seeled --cego"
        descricao="SEELE, o servidor (cego)"
    else
        execucao="$BIN_DO_SERVIDOR/seeled"
        descricao="SEELE, o servidor"
    fi
    cat <<UNIDADE
# Escrito pelo install.sh do SEELE (--servidor). Reexecutar o install.sh
# reescreve este arquivo; ajustes seus vão num override:
#   systemctl edit seeled
[Unit]
Description=$descricao
Documentation=https://github.com/$REPO_DO_CODIGO/blob/main/docs/servidor-na-vps.md
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=seele
Group=seele
WorkingDirectory=$DADOS
Environment=SEELE_DB=$DADOS/seele.db
ExecStart=$execucao
Restart=on-failure
RestartSec=5
UMask=0077
LimitNOFILE=65536

NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=$DADOS
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
ProtectProc=invisible
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
RemoveIPC=yes
CapabilityBoundingSet=
AmbientCapabilities=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX AF_NETLINK
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallFilter=~@privileged

[Install]
WantedBy=multi-user.target
UNIDADE
}

desinstalar_o_servidor() {
    printf 'parando o serviço seeled... '
    systemctl disable --now seeled.service >/dev/null 2>&1 || true
    rm -f "${RAIZ}${UNIDADE}"
    systemctl daemon-reload >/dev/null 2>&1 || true
    printf 'parado e removido\n'
    fechar_a_porta

    printf '\nNada dos dados foi apagado. Ficou tudo onde estava:\n'
    printf '  %-23s conversas, convites e a identificação do servidor\n' "$DADOS"
    printf '  %-23s o programa, para fazer uma cópia ou reinstalar\n' "$BIN_DO_SERVIDOR/seeled"
    printf '  %-23s o usuário de sistema\n' "seele"
    printf '\nPara guardar uma cópia antes de apagar:\n'
    printf '  sudo env SEELE_DB=%s/seele.db %s/seeled backup /root/seele-copia\n' "$DADOS" "$BIN_DO_SERVIDOR"
    printf '\nPara apagar de vez (sem volta):\n'
    printf '  sudo rm -rf %s && sudo rm %s/seeled && sudo userdel seele\n' "$DADOS" "$BIN_DO_SERVIDOR"
}

# Um endereço que só vale dentro da rede do provedor. Algumas VPS (as que dão o
# IP público por fora da máquina) só conhecem este, e o convite sai com ele.
endereco_interno() {
    case "$1" in
        10.*|192.168.*|172.1[6-9].*|172.2[0-9].*|172.3[01].*|100.6[4-9].*|100.[7-9][0-9].*|100.1[01][0-9].*|100.12[0-7].*|SEU-ENDERECO*|\[f[cd]*) return 0 ;;
        *) return 1 ;;
    esac
}

instalar_o_servidor() {
    # O programa: copia e renomeia, como no modo de cima, porque o serviço
    # pode estar rodando o de agora.
    mkdir -p "${RAIZ}${BIN_DO_SERVIDOR}"
    cp "$TRABALHO/seeled" "${RAIZ}${BIN_DO_SERVIDOR}/seeled.novo"
    chmod 755 "${RAIZ}${BIN_DO_SERVIDOR}/seeled.novo"
    mv -f "${RAIZ}${BIN_DO_SERVIDOR}/seeled.novo" "${RAIZ}${BIN_DO_SERVIDOR}/seeled"
    printf 'programa instalado em %s/seeled\n' "$BIN_DO_SERVIDOR"

    # O usuário: de sistema, sem shell e sem pasta pessoal além da dos dados.
    if ! getent passwd seele >/dev/null 2>&1; then
        useradd --system --user-group --home-dir "$DADOS" --no-create-home \
            --shell /usr/sbin/nologin seele \
            || erro "não consegui criar o usuário de sistema seele."
        printf 'usuário de sistema seele criado\n'
    fi

    # A pasta: só o seele entra. O `-R` acerta o dono do que alguém tenha
    # posto ali como root (um `seeled restore` rodado com sudo, por exemplo).
    mkdir -p "${RAIZ}${DADOS}"
    chown -R seele:seele "${RAIZ}${DADOS}"
    chmod 0700 "${RAIZ}${DADOS}"

    mkdir -p "$(dirname "${RAIZ}${UNIDADE}")"
    escrever_a_unidade > "${RAIZ}${UNIDADE}.novo"
    mv -f "${RAIZ}${UNIDADE}.novo" "${RAIZ}${UNIDADE}"
    systemctl daemon-reload
    printf 'serviço seeled.service escrito em %s\n' "$UNIDADE"

    liberar_a_porta

    # **O convite do dono sai antes de o serviço ligar pela primeira vez.** Um
    # `seeled` sem senha e sem convite nenhum no banco aceita qualquer um que
    # alcance a porta (`admissao::Politica::aberto`), e numa VPS a porta está
    # na internet. Com o convite gravado antes, ele já nasce fechado.
    CONVITE_DO_DONO=""
    if [ ! -f "${RAIZ}${MARCA_DO_DONO}" ]; then
        banco_existia=nao
        if [ -f "${RAIZ}${DADOS}/seele.db" ]; then
            banco_existia=sim
        fi
        systemctl stop seeled.service >/dev/null 2>&1 || true
        printf 'criando o convite do dono... '
        if [ -n "$ENDERECO" ]; then
            saida_do_convite=$(como_seele "${RAIZ}${BIN_DO_SERVIDOR}/seeled" convite --dono --endereco "$ENDERECO" "dono" 2>&1) \
                && convite_ok=sim || convite_ok=nao
        else
            saida_do_convite=$(como_seele "${RAIZ}${BIN_DO_SERVIDOR}/seeled" convite --dono "dono" 2>&1) \
                && convite_ok=sim || convite_ok=nao
        fi
        CONVITE_DO_DONO=$(printf '%s\n' "$saida_do_convite" \
            | sed -n 's/^  \(seele:\/\/[^ ]*\).*$/\1/p' | head -n1)
        # Um `seeled` de antes da 2.0 não conhece o `--dono` e o lê como o
        # nome de um convite comum: o link sairia, e não faria ninguém dono.
        if printf '%s\n' "$saida_do_convite" | grep -q 'para --dono'; then
            convite_ok=nao
            saida_do_convite="esta versão do seeled não sabe criar o convite do dono (ele chegou na 2.0).
       Instale a 2.0 ou mais nova: SEELE_VERSION=v2.0.0"
        fi
        if [ "$convite_ok" = sim ] && [ -n "$CONVITE_DO_DONO" ]; then
            date '+%d/%m/%Y %H:%M' > "${RAIZ}${MARCA_DO_DONO}"
            chown seele:seele "${RAIZ}${MARCA_DO_DONO}"
            printf 'criado\n'
        elif [ "$banco_existia" = sim ]; then
            CONVITE_DO_DONO=""
            printf 'não saiu\n'
            aviso "o seeled não criou o convite do dono. Ele disse:
$saida_do_convite
       Os dados já existiam, então o servidor vai ligar como estava."
        else
            printf 'não saiu\n'
            erro "o seeled não criou o convite do dono. Ele disse:
$saida_do_convite

       O serviço ficou desligado de propósito: sem convite, o servidor
       aceitaria qualquer um que o alcançasse pela internet. Resolva e rode
       este script de novo."
        fi
    fi

    systemctl enable --quiet seeled.service \
        || erro "o systemd não aceitou ligar o seeled.service na inicialização."
    systemctl restart seeled.service \
        || erro "o serviço não entrou no ar. O motivo está no registro:
       journalctl -u seeled -n 50 --no-pager"

    if [ "$CEGO" = sim ]; then
        printf '\nservidor cego no ar.\n'
        printf '  Ele guarda tudo trancado; só quem está no grupo tem a chave.\n'
    else
        printf '\nservidor no ar.\n'
    fi
    printf '  ver se está de pé:   systemctl status seeled\n'
    printf '  ver o registro:      journalctl -u seeled -f\n'
    printf '  atualizar:           rode este mesmo comando de novo\n'

    if [ -n "$CONVITE_DO_DONO" ]; then
        printf '\nAbra este link no SEELE: você vira o dono deste servidor. Ele vale uma vez.\n\n'
        printf '  %s\n' "$CONVITE_DO_DONO"
        endereco=$(printf '%s' "$CONVITE_DO_DONO" | sed 's#^seele://\([^/?]*\).*#\1#')
        if endereco_interno "$endereco"; then
            aviso "este link leva o endereço ${endereco}, que só vale dentro da rede do
       provedor. Antes de abrir, troque no link esse endereço pelo endereço
       público da VPS (o painel do provedor mostra), mantendo o :${PORTA}.
       Numa instalação nova, passe-o direto: --endereco <IP público>."
        fi
    else
        printf '\nEste servidor já tem dono'
        if [ -f "${RAIZ}${MARCA_DO_DONO}" ]; then
            printf ' (o convite do dono saiu em %s)' "$(cat "${RAIZ}${MARCA_DO_DONO}")"
        fi
        printf '.\nPara chamar mais alguém, crie um convite comum pelo app (Configurações,\n'
        printf 'Entrada, Criar convite), ou aqui:\n'
        printf '  sudo -u seele env SEELE_DB=%s/seele.db %s/seeled convite "nome da pessoa"\n' "$DADOS" "$BIN_DO_SERVIDOR"
    fi
}

if [ "$MODO" = servidor ]; then
    conferir_o_sistema_do_servidor

    # **Root, ou de novo com sudo.** Só dá para rodar de novo um script que
    # está num arquivo: pelo `curl | sh` o `$0` é o próprio `sh`, e aí a saída
    # é dizer o comando com o sudo no lugar certo.
    if [ "$(id -u)" != 0 ]; then
        if command -v sudo >/dev/null 2>&1 && [ -r "$0" ] && grep -q '^REPO_DAS_VERSOES=' "$0" 2>/dev/null; then
            printf 'o modo servidor mexe no sistema (usuário, pasta e serviço) e precisa de root.\n'
            printf 'vou rodar de novo com sudo; ele pode pedir a sua senha.\n'
            exec sudo env SEELE_VERSION="${SEELE_VERSION:-}" SEELE_BASE="${SEELE_BASE:-}" sh "$0" "$@"
        fi
        erro "o modo servidor mexe no sistema e precisa de root. Rode com sudo:
       curl -fsSL https://raw.githubusercontent.com/$REPO_DO_CODIGO/main/install.sh | sudo sh -s -- $*"
    fi

    if [ "$DESINSTALAR" = sim ]; then
        desinstalar_o_servidor
        exit 0
    fi

    # **Um servidor só é cego se nascer cego** (ADR 0076), e não volta. Este
    # script sabe o que instalou pela unidade: cega uma vez, cega sempre; comum
    # e com dados, não vira cega por uma opção a mais.
    if [ -f "${RAIZ}${UNIDADE}" ]; then
        if grep -q -- '--cego' "${RAIZ}${UNIDADE}"; then
            if [ "$CEGO" != sim ]; then
                aviso "este servidor nasceu cego e continua cego: não há volta."
                CEGO=sim
            fi
        elif [ "$CEGO" = sim ] && [ -f "${RAIZ}${DADOS}/seele.db" ]; then
            erro "já há um servidor comum aqui, com dados em ${DADOS}, e um servidor só
       é cego se nascer cego: os dados que ele já guarda não ficam trancados
       depois. Nada foi mudado.

       Para atualizar o servidor comum, rode sem --cego.
       Para começar um servidor cego do zero: sh install.sh --desinstalar,
       mude a pasta de lugar (sudo mv ${DADOS} ${DADOS}.antiga) e instale de novo."
        fi
    fi
fi

precisa curl
precisa tar

# ---------------------------------------------------------------- plataforma

case "$(uname -s)" in
    Linux)  SISTEMA=linux ;;
    Darwin) SISTEMA=macos ;;
    *)      erro "sistema não suportado por este script: $(uname -s).
       No Windows use o install.ps1, ou baixe o .zip na aba Releases de
       $REPO_DAS_VERSOES." ;;
esac

# ------------------------------------------------------------------- versão

if [ -n "${SEELE_VERSION:-}" ]; then
    VERSAO="$SEELE_VERSION"
else
    printf 'procurando a última versão... '
    # Sem `jq`: a API devolve o campo numa linha previsível, e depender de mais
    # uma ferramenta para ler um número seria pior.
    VERSAO=$(curl -fsSL "https://api.github.com/repos/$REPO_DAS_VERSOES/releases/latest" 2>/dev/null \
        | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n1)
    [ -n "$VERSAO" ] || erro "não achei nenhuma versão publicada em $REPO_DAS_VERSOES.

       Se ainda não houver release publicado (um rascunho não conta), ou se a
       API do GitHub não respondeu, este script não tem de onde baixar.
       $COMPILAR"
    printf '%s\n' "$VERSAO"
fi

NUMERO="${VERSAO#v}"
PACOTE="seele-cli-${NUMERO}-${SISTEMA}.tar.gz"
SISTEMA_DITO="$SISTEMA"
# O modo servidor aceita arm64 (muita VPS barata é arm64), e o pacote dele tem
# nome próprio. O modo de cima continua só com o x86_64, conferido mais abaixo.
if [ "$MODO" = servidor ] && [ "$ARQUITETURA" = arm64 ]; then
    PACOTE="seele-cli-${NUMERO}-linux-arm64.tar.gz"
    SISTEMA_DITO="linux arm64"
fi
BASE="${SEELE_BASE:-https://github.com/$REPO_DAS_VERSOES/releases/download/$VERSAO}"

TRABALHO=$(mktemp -d)
# Sai limpo mesmo se algo falhar no meio: um diretório temporário com binários
# pela metade é o tipo de coisa que confunde na próxima tentativa.
trap 'rm -rf "$TRABALHO"' EXIT INT TERM

# ------------------------------------------------- o que esta versão publica

# **A lista de somas antes do pacote.** Ela sai em todo release e diz o que ele
# publica. Baixar o pacote primeiro respondia a falta dele com «não consegui
# baixar», que não diz se foi a rede, o nome ou a versão — e é a falta que
# acontece: a v0.15.0 não publica pacote do Linux (medido em 04/10/2026).
#
# **E a falta da lista não é uma coisa só.** O código de saída do curl separa a
# versão que não existe (22, um HTTP de 400 para cima; 37, o arquivo que não
# está lá quando a base é um `file://`) da rede que não respondeu (todo o
# resto). Uma frase só para os dois dizia «este release não publica
# SHA256SUMS» a quem estava sem rede, e mandava baixar sem conferir.
printf 'conferindo o que a versão %s publica... ' "$VERSAO"
codigo=0
curl -fsSL -o "$TRABALHO/SHA256SUMS" "$BASE/SHA256SUMS" || codigo=$?
case "$codigo" in
    0) : ;;
    22|37) erro "não achei $BASE/SHA256SUMS: a versão $VERSAO não existe ali, ou não publica a lista de somas.

       Confira o nome da versão em https://github.com/$REPO_DAS_VERSOES/releases.
       Sem soma não há o que conferir, e instalar um binário sem conferir é
       exatamente o que este script deveria evitar. Baixe manualmente só se
       aceitar o risco conscientemente." ;;
    *) erro "não consegui falar com $BASE (o curl saiu com $codigo).

       Confira a rede e tente de novo. Nada foi instalado." ;;
esac

ESPERADA=$(grep " \*\{0,1\}$PACOTE\$" "$TRABALHO/SHA256SUMS" | awk '{print $1}' | head -n1)
if [ -z "$ESPERADA" ]; then
    if [ "$MODO" = servidor ]; then
        erro "a versão $VERSAO não publica o servidor para ${SISTEMA_DITO}.
       $COMPILAR
       Ou use o Docker, que compila sozinho: veja docs/servidor-na-vps.md."
    fi
    erro "a versão $VERSAO não publica o servidor para ${SISTEMA_DITO}.
       $COMPILAR"
fi
printf '%s\n' "$PACOTE"

# **A arquitetura, depois da lista.** O pacote do macOS é só da arquitetura de
# quem o compila — `empacotar/macos.sh` empacota o `seeled` do alvo daquela
# máquina —, e quem publica compila num Mac Apple Silicon. O do Linux, quando
# houver, sai x86_64.
if [ "$SISTEMA" = macos ]; then
    # Pelo `hw.optional.arm64`, e não pelo `uname -m`: num terminal sob
    # Rosetta, o `uname -m` de um Mac Apple Silicon diz x86_64, e recusaria a
    # máquina certa. Num Mac Intel o `sysctl -in` devolve vazio, que é «não».
    #
    # **Com `/usr/sbin` e `/sbin` no fim do `PATH` desta chamada.** É lá que o
    # macOS guarda o `sysctl`, e um `curl | sh` num `sh` mínimo, num contêiner ou
    # sob `env -i` nem sempre os tem: o comando não era achado, o
    # `2>/dev/null || true` engolia o erro, e o vazio é exatamente a resposta de
    # um Mac Intel — um Mac Apple Silicon recebia «este Mac é Intel». No **fim**
    # e não por caminho absoluto, para que um `sysctl` que a pessoa já tenha no
    # `PATH` continue sendo o que responde.
    if [ "$(PATH="$PATH:/usr/sbin:/sbin" sysctl -in hw.optional.arm64 2>/dev/null || true)" != 1 ]; then
        erro "o pacote do macOS desta versão é só para Apple Silicon, e este Mac é Intel.
       $COMPILAR"
    fi
fi
if [ "$SISTEMA" = linux ] && [ "$MODO" != servidor ]; then
    case "$(uname -m)" in
        x86_64|amd64) : ;;
        *) erro "no Linux só há pacote para x86_64, e esta máquina é $(uname -m).
       $COMPILAR" ;;
    esac
fi

# --------------------------------------------------------------------- baixa

printf 'baixando %s\n' "$PACOTE"
curl -fsSL -o "$TRABALHO/$PACOTE" "$BASE/$PACOTE" \
    || erro "não consegui baixar $PACOTE, que o SHA256SUMS da versão $VERSAO lista."

# ------------------------------------------------------------------ confere

printf 'conferindo a soma... '
if command -v sha256sum >/dev/null 2>&1; then
    OBTIDA=$(sha256sum "$TRABALHO/$PACOTE" | awk '{print $1}')
elif command -v shasum >/dev/null 2>&1; then
    OBTIDA=$(shasum -a 256 "$TRABALHO/$PACOTE" | awk '{print $1}')
else
    erro "preciso de \`sha256sum\` ou \`shasum\` para conferir a soma."
fi

if [ "$ESPERADA" != "$OBTIDA" ]; then
    erro "A SOMA NÃO CONFERE.

       esperada: $ESPERADA
       obtida:   $OBTIDA

       O arquivo baixado não é o que foi publicado. Não instale.
       Pode ser corrupção no caminho — ou não."
fi
printf 'confere\n'

# ------------------------------------------------------------------ instala

tar -xzf "$TRABALHO/$PACOTE" -C "$TRABALHO"

if [ "$MODO" = servidor ]; then
    [ -f "$TRABALHO/seeled" ] || erro "o pacote não traz \`seeled\`."
    instalar_o_servidor
    exit 0
fi

mkdir -p "$BIN"

for programa in seeled; do
    [ -f "$TRABALHO/$programa" ] || erro "o pacote não traz \`$programa\`."
    # Copia e depois renomeia: substituir um binário em uso falha no meio se
    # for escrito por cima.
    cp "$TRABALHO/$programa" "$BIN/$programa.novo"
    chmod +x "$BIN/$programa.novo"
    mv -f "$BIN/$programa.novo" "$BIN/$programa"
done

# O macOS põe em quarentena o que veio da rede e recusa abrir sem isso.
if [ "$SISTEMA" = macos ] && command -v xattr >/dev/null 2>&1; then
    xattr -d com.apple.quarantine "$BIN/seeled" 2>/dev/null || true
fi

printf '\ninstalado em %s\n' "$BIN"
printf '  seeled  o servidor\n'

case ":$PATH:" in
    *":$BIN:"*) ;;
    *)
        printf '\n  %s não está no seu PATH. Acrescente:\n' "$BIN"
        printf '    export PATH="%s:$PATH"\n' "$BIN"
        ;;
esac

printf '\npara começar:\n'
printf '  seeled 0.0.0.0:8383      numa máquina\n'
printf "  e conecte pelo app SEELE da outra\n"
printf "\npara remover: rm %s/seeled\n" "$BIN"
