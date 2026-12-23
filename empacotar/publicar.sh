#!/bin/sh
# Gera os pacotes dos três sistemas e sobe o rascunho do release, sem Actions.
#
#   ./empacotar/publicar.sh 0.1.2
#
# É o `release.yml` inteiro numa máquina só: os três empacotadores de
# `empacotar/`, o `manifesto.py`, as somas de verificação e o rascunho no
# Releases. Ele **orquestra** os irmãos — não repete o que eles fazem, e cada
# armadilha que eles já pagaram continua morando neles.
#
#   macOS   `empacotar/macos.sh`    aqui, nativo, minutos
#   Windows `empacotar/windows.ps1` na sua máquina Windows, por SSH
#   Linux   `empacotar/linux.sh`    aqui, em Docker x86_64 emulado, 30 a 90 min
#
# ---------------------------------------------------------------- a ordem
#
# macOS, Windows, Linux — nessa ordem, e ela não é alfabética.
#
# O Linux é o mais caro dos três por uma ordem de grandeza, e é o único cuja
# falha custa hora e meia para aparecer. Se o que quebrou for o código — e é o
# que mais quebra —, ele quebra igual nos três, e o build nativo do Mac diz isso
# em minutos. Deixar o caro por último é o que transforma «noventa minutos
# perdidos» em «cinco».
#
# Sequencial, e não em paralelo: `macos.sh` e `linux.sh` reescrevem o **mesmo**
# `apps/seele-app/tauri.conf.json` e povoam o mesmo `apps/seele-app/binaries/`.
# Dois deles ao mesmo tempo é um gravando a versão enquanto o outro lê. O
# Windows está noutra máquina e poderia correr junto com um daqui — ganharia uns
# vinte minutos e pagaria com dois builds a interromper quando alguém aperta
# Ctrl-C, e com a saída dos dois embaralhada na mesma tela. O tempo é do
# computador; a clareza é de quem está olhando às duas da manhã.
#
# ------------------------------------------------------- conferir antes de tudo
#
# **Nada compila antes de todas as conferências passarem.** O pior resultado
# possível deste script é noventa minutos de Linux emulado terminando em «não
# consegui alcançar o Windows» — uma frase que custa um segundo para descobrir e
# que este script descobre antes do primeiro `cargo build`. `--conferir` roda só
# essa parte, e é o que se roda antes de sair para o almoço.
#
# ---------------------------------------------------------- o Windows por SSH
#
# O Windows 10/11 traz o **OpenSSH Server** como recurso opcional, desligado de
# fábrica. Ligá-lo é a seção 7 de `docs/windows.md`, e sem ele este script não
# tem como chegar lá.
#
# Duas coisas atravessam o canal, e nenhuma delas encosta no disco de lá:
#
#   1. O trecho de PowerShell a executar, em `-EncodedCommand`. **O shell padrão
#      do OpenSSH no Windows é o `cmd`, não o PowerShell** — tudo o que se manda
#      passa pelas regras de citação do `cmd` antes de chegar a qualquer lugar, e
#      elas comem aspas, `&`, `|`, `^` e acento. Base64 de UTF-16LE não tem
#      nenhum desses caracteres: não há o que o `cmd` possa interpretar.
#
#   2. A chave privada do projeto, **pela entrada padrão**, a cada build.
#
# A chave fica no Mac. Uma chave que existe em dois discos é uma chave com duas
# chances de vazar, e esta é a que deixa qualquer um assinar atualização para
# todo SEELE instalado — `docs/assinatura-e-atualizacao.md`, 1.3, diz o tamanho
# do estrago: quem a perde não consegue rotacionar, porque o app confere contra
# a chave compilada dentro dele.
#
# Ela não vai na linha de comando de propósito. No Windows a linha de comando de
# um processo é legível por outros processos da máquina, e o `sshd` com
# `LogLevel VERBOSE` a escreve no log de eventos. Pela entrada padrão ela existe
# só na memória daquele `powershell.exe`, enquanto ele durar.
#
# O que isso **não** compra, e é honesto dizer: se a máquina Windows estiver
# comprometida, ela vê a chave durante o build — o `cargo tauri` precisa dela em
# claro para assinar. O que se ganha é reduzir a exposição de «sempre» para «os
# minutos de cada empacotamento», e não deixar cópia para trás.
#
# ------------------------------------------------------------- `gh` ou `curl`
#
# `curl`, com um token. O `gh` não está instalado nesta máquina, e pedir que
# esteja é pedir uma instalação a mais para quatro chamadas HTTP — quatro,
# contadas: quem é o token, se ele pode escrever aqui, se já existe release
# nesta tag, e criar o rascunho (mais um POST por arquivo).
#
# O `release.yml` usa `gh` porque ele **já vem** no runner; a mesma frase que o
# justifica lá («nada de dependência a mais num workflow que cria releases»)
# aponta para o outro lado aqui, onde ele não vem. E há um ganho: com `curl` o
# token é um token — de escopo declarado, que se revoga numa tela — em vez do
# estado de sessão que o `gh auth login` guarda no chaveiro com escopos que
# ninguém releu depois.
#
# O token entra no `curl` por `--config -`, e não por `-H`. Argumento de linha de
# comando é público para qualquer `ps` da máquina.
#
#   export SEELE_GITHUB_TOKEN=github_pat_…
#
# Um token fino («fine-grained») com **Contents: Read and write** neste
# repositório basta. Um clássico precisa do escopo `repo`.
#
# ------------------------------------------------------------ o que sai daqui
#
# **Um rascunho, não um release publicado.** Não é timidez: o endereço gravado
# dentro de cada app é `releases/latest/download/latest.json`, e para o GitHub
# `releases/latest` é o último release **publicado**. Enquanto o rascunho for
# rascunho, nenhum SEELE do mundo o enxerga. Publicar é o gesto que faz o botão
# de atualizar de todo mundo ver a versão nova, e ele continua sendo de uma
# pessoa que baixou e abriu pelo menos um dos arquivos.
#
# E uma coisa este release perde por não vir do CI: **atestado de procedência.**
# O `release.yml` assina, com o GitHub, um documento que amarra cada arquivo ao
# commit e à execução que o produziu. Um pacote montado na sua mesa não tem isso
# e não há como ter — o que assina é a infraestrutura, não a chave de ninguém.
# O `SHA256SUMS` continua respondendo «o arquivo chegou inteiro»; os `.sig`
# continuam respondendo «veio de quem tem a chave do projeto»; o que ninguém
# consegue responder é «veio daquele código». Está dito na saída deste script e
# no corpo do release, para quem baixar não descobrir por um comando que falha.

set -u

# --------------------------------------------------------------- constantes

RAIZ="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
CONFIG_TAURI="apps/seele-app/tauri.conf.json"
SISTEMAS="macos windows linux"
API="https://api.github.com"
ENVIO="https://uploads.github.com"

# --------------------------------------------------------------- as opções

VERSAO=""
# **O repositório das versões, e não o do código.**
#
# Eles se separaram quando o código foi fechado: em repositório privado os
# anexos de release deixam de ser públicos, e o atualizador faz um GET simples,
# sem credencial — ele pararia de funcionar em silêncio para todo mundo.
#
# Separar é seguro porque o pacote é assinado com minisign e a chave pública mora
# dentro do app: quem hospeda **não precisa ser confiável**. Trocar de casa não
# enfraquece nada; esquecer de trocar o `endpoints` do `tauri.conf.json` junto,
# sim — e é o que `crates/seele-video/tests/modulo_publicado.rs` prende.
#
# **É uma só a partir da 0.10.1, e a ponte já está do outro lado.** O endereço
# de atualização é gravado dentro do app instalado: quem tem o SEELE de antes só
# conhece o repositório antigo. A 0.10.0 é a versão que carrega a lista com os
# dois endereços, e ela foi publicada **nas duas casas** — quem está em 0.9.x
# acha a 0.10.0 na casa antiga, instala, e a partir dali procura na casa nova.
#
# Isto tem uma condição, e ela é a única coisa que segura o esquema de pé: a
# **0.10.0 tem que continuar publicada em `DATA-AND-DEV/SEELE`**. Apagar aquele
# release corta a ponte, e quem estiver em 0.9.x fica parado numa versão que
# ninguém mais toca — sem saber por quê, porque um atualizador que não acha nada
# não distingue «não há versão nova» de «olhei no lugar errado». Enquanto ela
# estiver lá, publicar só na casa nova não deixa ninguém para trás.
#
# **Desde a 0.16 o app procura só na casa nova** (spec da 0.16, §1, «O que muda
# no papel»). O guarda do `xtask` que segurava o endereço antigo na lista do
# `tauri.conf.json` foi apagado por decisão, como ele mesmo pedia, e no lugar
# dele está `o_atualizador_procura_so_na_casa_que_publica`. A ponte continua de
# pé pelo outro lado: quem está na 0.9.x acha a 0.10.0 na casa antiga, e ela
# carrega a lista com os dois endereços.
REPOS="${SEELE_REPO:-DATA-AND-DEV/SEELE-RELEASES}"
# E o do código, que é outro desde que ele foi fechado.
#
# **São dois papéis e não um.** O commit é a procedência — é dele que este
# release sai —, e ele mora no repositório do código; o release é distribuição, e
# mora no público, porque anexo de repositório privado não é público e o
# atualizador faz um GET sem credencial.
#
# Antes eram o mesmo nome numa variável só, e o script conferia o commit onde
# publicava. Com a separação essa conferência procuraria o commit do código num
# repositório onde ele nunca esteve, e reprovaria todo release — foi o que o
# `xtask` pegou no primeiro teste depois da troca.
REPO_CODIGO="${SEELE_REPO_CODIGO:-DATA-AND-DEV/SEELE}"
WINDOWS="${SEELE_WINDOWS_SSH:-}"
REPO_WINDOWS="${SEELE_WINDOWS_REPO:-C:\\SEELE}"
TOKEN="${SEELE_GITHUB_TOKEN:-${GITHUB_TOKEN:-${GH_TOKEN:-}}}"
PULAR=""
SEM_BATERIA=nao
# O commit em que a bateria já passou, pelo `--validado`; e, conferido, o que
# mudou dele até o que sai (ver `conferir_validacao`).
VALIDADO=""
VALIDADO_COMMIT=""
VALIDADO_MUDOU=""
VALIDADO_TESTES=nao
SEM_PONTO=nao
# O ponto de encontro que o portão do ENC/2 confere. O padrão é o de produção,
# o mesmo `PONTO_PADRAO` que o app usa; a variável existe para conferir uma VPS
# nova antes de o nome apontar para ela.
PONTO_PADRAO_DO_PORTAO="rendzvous.seele.sh"
# **Os MODs oficiais que esta versão pede no catálogo** (<id>@<versão>@<api>). A assinatura do catálogo não basta: o catálogo de hoje,
# assinado, termina na 4.0.0 (API 6), e a 0.17 sairia sem as variantes da API 7 que ela exige. O preflight confere que cada uma está
# em https://mods.seele.sh/catalogo.json com essa API e fora das revogações. Mudar esta lista é mudar o que a versão promete.
# A MESA 4.0.1 (API 6) é o conserto para quem fica na 0.16 e faz parte da mesma entrega (SEQUENCIA-FINAL, passo 3b).
MODS_OFICIAIS_DO_PORTAO="seele/estilo@5.0.0@7 seele/mesa@5.0.0@7 seele/perfis@5.0.0@7 seele/mesa@4.0.1@6"
PONTO_DO_PORTAO="${SEELE_ENCONTRO_DO_PORTAO:-$PONTO_PADRAO_DO_PORTAO}"
PARCIAL=nao
SEM_ASSINATURA=nao
SO_CONFERIR=nao
# Se o .app do macOS vai sair ad-hoc (`conferir_identidade_do_mac`): o AVISO
# volta no fim.
MAC_AD_HOC=nao
# Se o macOS sai pelo fluxo oficial (`SEELE_MAC_ASSINATURA=oficial`): Developer
# ID, notarização, e o par tar/.sig conferido antes do manifesto.
MAC_OFICIAL=nao
SO_ATIVACAO=nao
LINHA_LEGADA=nao

COMMIT=""
TOCOU_WINDOWS=nao
COMECOU_BUILD=nao
FAXINA_FEITA=nao
TEMPORARIO=""
CODIGO_HTTP=""
CORPO_API=""
RELEASE_ID=""
RELEASE_ESTADO=""
RELEASE_URL=""

# --------------------------------------------------------------- a conversa

passo() { printf '→ %s\n' "$1"; }

# Um aviso, com quantas linhas ele tiver.
#
# **Todas as linhas, e não só a primeira.** Este `aviso` imprimia só o `$1`, e
# as chamadas que mandavam o conserto na segunda linha — «Classifique-o em
# ESCOPOS_DE_PRODUTO…», «git push origin v…» — chegavam a quem publica sem ele:
# o script sabia o comando seguinte e não contava.
aviso() {
    printf '!  %s\n' "${1:-}" >&2
    [ "$#" -gt 0 ] && shift
    while [ "$#" -gt 0 ]; do
        printf '   %s\n' "$1" >&2
        shift
    done
}

# Morrer dizendo o que falhou **e** o que fazer.
#
# Não há `set -e` neste arquivo, e a ausência é deliberada. `set -e` transforma
# qualquer falha na mesma frase — nenhuma — e este script existe para atravessar
# duas horas de compilação: cada saída dele tem de dizer em qual passo parou e
# qual é o comando seguinte. Além disso ele **precisa** sobreviver à falha de um
# empacotador para tentar os outros dois, que é exatamente o que `set -e`
# proíbe.
morrer() {
    printf '\n' >&2
    while [ "$#" -gt 0 ]; do
        printf '%s\n' "$1" >&2
        shift
    done
    exit 1
}

uso() {
    printf '%s\n' \
"uso: $0 <versão> [opções]" \
"" \
"  --windows <usuário@máquina>  onde o Windows atende SSH (ou \$SEELE_WINDOWS_SSH)" \
"  --repo-windows <caminho>     o repositório lá (ou \$SEELE_WINDOWS_REPO)" \
"  --repo <dono/repositório>    onde publicar; repita separando por espaço" \
"  --pular <lista>              macos,windows,linux — separados por vírgula" \
"  --sem-bateria                publica sem rodar os testes; para a emergência" \
"  --validado <commit>          a bateria já passou nesse commit (Mac e Windows)," \
"                               e não roda de novo; recusa se dele até aqui mudou" \
"                               o que entra nos pacotes; o corpo do release diz" \
"  --sem-ponto                  publica sem conferir que o ponto de encontro em" \
"                               produção fala o ENC/2; o corpo do release diz" \
"  --parcial                    sobe o rascunho mesmo faltando sistema" \
"  --sem-assinatura             segue sem a chave do projeto (release que não" \
"                               atualiza ninguém)" \
"  --conferir                   só as conferências prévias; não compila nada" \
"  --linha-legada               um conserto da linha do Servidor 0.15: o rascunho" \
"                               sai sem poder virar o latest do GitHub" \
"  --decidir <pedidos> <falhas> a regra de publicação, sozinha, sem compilar" \
"" \
"ambiente:" \
"  SEELE_GITHUB_TOKEN                    token com escrita nos repositórios" \
"  SEELE_REPO                            onde publicar; espaço separa, e o" \
"                                        padrão é só a casa das versões" \
"  TAURI_SIGNING_PRIVATE_KEY             a chave do projeto (fica só aqui)" \
"  TAURI_SIGNING_PRIVATE_KEY_PASSWORD    a senha dela" \
"  SEELE_WINDOWS_SSH                     usuário@máquina do Windows" \
"  SEELE_WINDOWS_REPO                    o repositório lá (hoje: C:\\SEELE)" \
"  SEELE_BATERIA_SEM_WINDOWS=sim         com --validado: os testes do Windows não" \
"                                        rodaram, e o corpo do release diz isso" \
"  SEELE_ENCONTRO_DO_PORTAO              o ponto que o portão do ENC/2 confere" \
"                                        (padrão: rendzvous.seele.sh)" \
"  SEELE_MANIFESTO_ANTERIOR              manifestos a acumular além do publicado" \
"                                        (a 0.16.0 recebe o da 0.15.2 por aqui)" \
"  SEELE_MAC_ASSINATURA=oficial|local    OBRIGATÓRIA quando o macOS é publicado:" \
"                                        oficial = Developer ID, hardened runtime e" \
"                                        notarização; local = NÃO OFICIAL (certificado" \
"                                        caseiro ou ad-hoc). Sem ela, para antes de tudo" \
"  APPLE_SIGNING_IDENTITY                a Developer ID Application (nome ou SHA-1)" \
"  SEELE_MAC_TIME                        o Team ID esperado" \
"  SEELE_MAC_PERFIL_NOTARIZACAO          o perfil do notarytool no chaveiro"
}

# ------------------------------------------------------------- a decisão

# Os pedidos menos as falhas — quem deu certo. Serve à frase de retomada.
sem_falhas() {
    sf_saida=""
    for sf_um in $1; do
        case " $2 " in
            *" $sf_um "*) continue ;;
        esac
        sf_saida="$sf_saida $sf_um"
    done
    printf '%s' "${sf_saida# }"
}

# O que fazer quando um dos três falhou e os outros deram certo.
#
# Está numa função de três argumentos, sem tocar em disco nem em rede, porque é
# aqui que os defeitos moram e um orquestrador que só se prova rodando por
# noventa minutos não se prova nunca. `--decidir` a expõe inteira:
#
#   ./empacotar/publicar.sh --decidir "macos windows linux" "windows"
#
# Imprime a decisão na primeira linha — `publicar`, `publicar-parcial` ou
# `abortar` — e a explicação depois. Devolve 0 quando há o que publicar.
decidir() {
    d_pedidos="$1"
    d_falhas="$2"
    d_parcial="$3"

    d_quantos_pedidos=$(printf '%s' "$d_pedidos" | wc -w | LC_ALL=C tr -d ' ')
    d_quantos_falhas=$(printf '%s' "$d_falhas" | wc -w | LC_ALL=C tr -d ' ')

    if [ "$d_quantos_falhas" -eq 0 ]; then
        echo publicar
        if [ "$d_quantos_pedidos" -eq 0 ]; then
            echo "Nenhum sistema foi pedido: sobe o que já estiver em entrega/."
        else
            printf 'Os sistemas pedidos ficaram prontos: %s.\n' "$d_pedidos"
        fi
        return 0
    fi

    if [ "$d_quantos_falhas" -ge "$d_quantos_pedidos" ]; then
        echo abortar
        printf 'Nenhum dos sistemas pedidos ficou pronto: %s.\n' "$d_falhas"
        echo "Não há pacote novo a publicar; o rascunho não é criado."
        return 1
    fi

    if [ "$d_parcial" = sim ]; then
        echo publicar-parcial
        printf 'Falharam: %s. O rascunho sobe assim mesmo, por --parcial.\n' "$d_falhas"
        echo "O latest.json vai sem esses sistemas: quem os usa aperta o botão de"
        echo "atualizar, não recebe versão nova e não é informado do porquê — fica"
        echo "para trás em silêncio até um release seguinte trazer o sistema de volta."
        return 0
    fi

    echo abortar
    printf 'Falharam: %s.\n' "$d_falhas"
    echo "O que deu certo continua em entrega/ — nada foi apagado."
    echo "Para retomar só o que falta, sem refazer o que já ficou pronto:"
    printf '  %s <versão> --pular %s\n' "$0" "$(sem_falhas "$d_pedidos" "$d_falhas" | LC_ALL=C tr ' ' ',')"
    echo "Se a intenção é publicar faltando sistema, é --parcial, e ela custa: o"
    echo "latest.json sai sem eles e quem os usa deixa de receber atualização."
    return 1
}

# ------------------------------------------------------------- o Windows

# PowerShell em base64 de UTF-16LE, que é o que `-EncodedCommand` come.
#
# Feito com o `python3` que este script já exige para o manifesto, em vez de com
# `iconv | base64`: as opções de quebra de linha do `base64` divergem entre BSD e
# GNU, e uma quebra no meio do argumento é o `cmd` recebendo dois argumentos.
codificar_ps() {
    printf '%s' "$1" | python3 -c 'import base64, sys
sys.stdout.write(base64.b64encode(sys.stdin.buffer.read().decode("utf-8").encode("utf-16-le")).decode())'
}

em_base64() {
    # A chave passa por aqui. `printf` é embutido do shell: nenhum processo novo
    # nasce com o segredo no `argv`.
    printf '%s' "$1" | python3 -c 'import base64, sys
sys.stdout.write(base64.b64encode(sys.stdin.buffer.read()).decode())'
}

# O `ssh` até o Windows, com as opções de toda conversa com ele, num lugar só.
#
# **O sinal de vida é o que separa uma conexão caída de uma espera eterna.** A
# bateria do Windows passa meia hora calada — o veredito só sai no fim —, e na
# terceira rodada da 0.16 (24/10) o Mac dormiu na bateria no meio dela. O
# Windows terminou, não conseguiu entregar a resposta a um Mac dormindo e
# encerrou a sessão; o Mac acordou com a conexão aberta do lado dele, sem nada
# que perguntasse ao outro lado se ela ainda existia, e esperou duas horas por
# um veredito que já tinha se perdido. Com `ServerAliveInterval` ele pergunta a
# cada 30 s; seis perguntas sem resposta, três minutos, e o `ssh` sai com erro —
# que chega a quem publica como «não respondeu com um veredito», com o motivo
# junto.
#
# As três conversas passavam as opções cada uma por si, e a do build já tinha
# ficado sem o `ConnectTimeout`. Num lugar só, nenhuma esquece.
ssh_windows() {
    ssh -o BatchMode=yes -o ConnectTimeout="${SEELE_SSH_TIMEOUT:-15}" \
        -o ServerAliveInterval=30 -o ServerAliveCountMax=6 "$WINDOWS" "$@"
}

# Roda um trecho de PowerShell no Windows e devolve a saída como texto, sem
# `\r`. A saída de erro entra junto de propósito: aqui ela é mensagem para uma
# pessoa ler, e não dado a processar.
no_windows() {
    nw_codificado=$(codificar_ps "$1")
    if [ -z "$nw_codificado" ]; then
        return 1
    fi
    ssh_windows \
        powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass \
        -EncodedCommand "$nw_codificado" </dev/null 2>&1 | LC_ALL=C tr -d '\r'
}

# O mesmo, para quando a saída é **dado**: a de erro fica na de erro, e o
# resultado sai limpo. Misturar as duas aqui corromperia o base64 do zip com uma
# mensagem de aviso, e `b64decode` descarta o que não é do alfabeto — ou seja,
# corromperia em silêncio.
no_windows_dado() {
    nwd_codificado=$(codificar_ps "$1")
    if [ -z "$nwd_codificado" ]; then
        return 1
    fi
    ssh_windows \
        powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass \
        -EncodedCommand "$nwd_codificado" </dev/null
}

# --------------------------------------------------------------- a faxina

# O que este script não pode deixar para trás.
#
# Os três empacotadores gravam a versão no `tauri.conf.json` e a devolvem na
# saída — cada um com o seu `trap`, cada um já mordido uma vez. Quando quem os
# chama morre no meio, esses `trap` costumam rodar (o Ctrl-C vai para o grupo
# inteiro), mas há um caso em que não rodam: a sessão SSH cair leva o
# `powershell.exe` embora sem executar o `finally` dele, e o `tauri.conf.json`
# **da máquina Windows** fica com o número do release gravado.
#
# É por isso que a árvore limpa é conferida antes de começar: qualquer diferença
# neste arquivo depois disso é nossa, e pode ser desfeita sem apagar trabalho de
# ninguém. `COMECOU_BUILD` é o que garante essa frase — enquanto nenhum
# empacotador rodou, este script **não** desfaz nada, porque aí a mudança seria
# de quem estava trabalhando. O teste `o_titulo_da_janela_atravessou_inteiro`
# existe porque isso já vazou para um commit uma vez.
faxina() {
    if [ "$FAXINA_FEITA" = sim ]; then
        return 0
    fi
    FAXINA_FEITA=sim

    if [ -n "$TEMPORARIO" ] && [ -d "$TEMPORARIO" ]; then
        rm -rf "$TEMPORARIO"
    fi

    if [ "$COMECOU_BUILD" = nao ]; then
        return 0
    fi

    if [ -n "$(git -C "$RAIZ" status --porcelain -- "$CONFIG_TAURI" 2>/dev/null)" ]; then
        git -C "$RAIZ" checkout -- "$CONFIG_TAURI" 2>/dev/null
        aviso "o $CONFIG_TAURI ficou com a versão gravada e foi devolvido ao que era."
    fi

    if [ "$TOCOU_WINDOWS" = sim ]; then
        fx_resposta=$(no_windows "\$ErrorActionPreference = 'SilentlyContinue'
Set-Location '$REPO_WINDOWS'
if (git status --porcelain -- '$CONFIG_TAURI') {
    git checkout -- '$CONFIG_TAURI'
    Write-Output 'restaurado'
}")
        case "$fx_resposta" in
            *restaurado*)
                aviso "no Windows o $CONFIG_TAURI também ficou sujo e foi devolvido."
                ;;
        esac
    fi
}

# ------------------------------------------------ as notas de uma versão

# Os escopos cujo conserto a pessoa que baixa o SEELE **sente**.
#
# A lista é escrita à mão de propósito. Um mapa automático precisaria de uma
# regra, e a regra seria sempre alguma variação de "o que está em crates/ é
# produto" — que é falsa: `ffi` é ponte e `xtask` é ferramenta, e os dois moram
# lá. Uma lista curta que alguém revisa quando um escopo novo aparece é mais
# honesta que uma heurística que erra em silêncio.
ESCOPOS_DE_PRODUTO="alcance admissao anexos apelido app atualizador audio media
voice_rooms banda botoes botões captura cascas chamada chegada cliente codec
conformance convite core dispositivos encontro instalador log nucleo subida
enlace entrada escada fontes frases furo hospedagem interface marca medida
permissions mensagens moderar mods plug porta portaria proto rede seguranca
server windows
sessao spike sync taxa tela telemetria tofu tui ui uri varredura voz"

# Os escopos que existem para **montar** o SEELE, e não para usá-lo.
#
# Continuam na página: quem publica, quem empacota noutra máquina e quem
# desconfia de um pacote têm o que fazer com eles. Só não lideram.
ESCOPOS_DE_FERRAMENTA="adr build ci deps empacotar ffi lints publicar release
test teste testes xtask"

# Em que seção um escopo entra.
#
# O padrão de um escopo desconhecido é **produto**, e a escolha tem um lado
# barato e um caro: deixar um conserto de empacotamento à vista custa uma linha
# feia numa página; enterrar uma mudança que a pessoa sente custa ela não saber
# que existe. O erro barato é que vira padrão.
#
# E o desconhecido **avisa**, em `secao_do_escopo` não, mas em quem chama: um
# padrão que decide calado é como uma tabela envelhece sem ninguém perceber.
secao_do_escopo() {
    for se_um in $ESCOPOS_DE_FERRAMENTA; do
        [ "$1" = "$se_um" ] && { printf 'ferramenta'; return 0; }
    done
    for se_um in $ESCOPOS_DE_PRODUTO; do
        [ "$1" = "$se_um" ] && { printf 'produto'; return 0; }
    done
    # Escopo de mais de uma palavra: `fix(som da tela)`, `fix(supply-chain,
    # testes)`. A tabela não vai listar frases — seriam infinitas —, mas jogar
    # essas linhas em «desconhecido» é pior que errar: elas **têm** um escopo
    # conhecido dentro, e o aviso passou três versões acusando `tela` e `testes`
    # de não existirem na tabela onde eles estão desde sempre.
    case "$1" in
        *\ *)
            for se_um in $1; do
                if se_achou=$(secao_do_escopo "$se_um"); then
                    printf '%s' "$se_achou"
                    return 0
                fi
            done
            ;;
    esac

    printf 'produto'
    return 1
}

# O corpo do release, a partir dos assuntos dos commits da faixa.
#
# Lê da **entrada padrão** e escreve na saída, sem tocar em git, em disco nem em
# rede. Isso não é purismo: a página de um release é o lugar onde ninguém
# percebe um defeito até ele estar publicado, e uma função de texto puro se
# prova alimentando texto — `--notas` a expõe inteira:
#
#   git log --no-merges --format='%s' v0.6.1..HEAD | ./empacotar/publicar.sh --notas
#
# Só `feat`, `fix` e `perf` entram. Os prefixos de papel — `docs`, `test`,
# `chore`, `refactor`, `ci`, `build` e `style` — são verdade sobre o commit e
# não são mudança do produto; quem quiser a verdade completa tem a lista
# inteira, logo abaixo na página.
#
# **E todo o resto é contado, e não descartado.** Um assunto sem prefixo, ou com
# um que esta casa não conhece (`wip:`), não diz se muda o produto, e o resumo
# não tem como saber. Ele descartava esses assuntos calado e, com as duas
# seções vazias, afirmava «nenhuma mudança de produto». Foi a frase da página
# da v0.15.0, cuja faixa tinha quatro assuntos sem prefixo, um deles com 85
# arquivos (`14d9c30`); e era a da faixa seguinte, que em 04/10/2026 tinha 169
# assuntos, 146 sem prefixo. Agora a página diz que não adivinha, e quem
# publica é avisado de quantos são.
# A primeira letra em maiúscula, e um ponto no fim.
#
# Os assuntos deste repositório já são frases inteiras em português — «o canal
# ganha por onde ser renomeado» —, e o que falta para elas lerem como frase é
# exatamente isto. Sem acento na primeira letra o `tr` não faz nada, e a linha
# sai como estava, que é melhor que sair errada.
em_maiuscula() {
    em_primeira=$(printf '%s' "$1" | cut -c1 | tr '[:lower:]' '[:upper:]')
    em_resto=$(printf '%s' "$1" | cut -c2-)
    case "$1" in
        *.|*!|*\?) printf '%s%s' "$em_primeira" "$em_resto" ;;
        *) printf '%s%s.' "$em_primeira" "$em_resto" ;;
    esac
}

# Todos os commits da faixa, um por linha, com o resumo curto.
#
# **Por que ele existe ao lado do resumo curado.** As seções de cima escolhem: só
# `feat` e `fix`, agrupados. Isso é o que quase todo mundo quer ler — e é
# exatamente o que não serve para quem foi mandado investigar alguma coisa. Essa
# pessoa precisa da lista inteira, com o resumo de cada commit, para achar o que
# mexeu no que ela está olhando.
#
# O resumo e não o hash sozinho: um hash é um endereço, e uma lista de endereços
# não se lê. Os dois juntos dão a frase e o caminho para o resto dela.
#
# **Com um orçamento em bytes, a lista para quando ele acaba**, e a última linha
# diz quantos ficaram de fora e onde está a lista inteira (ver `LIMITE_DO_CORPO`).
# Os mais recentes ficam, porque é por eles que quem investiga começa.
changelog_dos_commits() {
    cdc_faixa="$1"
    cdc_orcamento="${2:-}"
    cdc_quantos=$(git -C "$RAIZ" log --no-merges --oneline "$cdc_faixa" | grep -c "" || true)
    if [ "${cdc_quantos:-0}" -eq 0 ]; then
        return 0
    fi

    printf '%s\n\n' "## Todos os commits desta versão"
    printf '%s\n\n' \
"São ${cdc_quantos}, do mais recente ao mais antigo. O resumo curado está acima; \
esta lista é para quem precisa achar o commit que mexeu numa coisa específica."
    printf '<details>\n<summary>Abrir a lista</summary>\n\n'
    if [ -z "$cdc_orcamento" ]; then
        git -C "$RAIZ" log --no-merges --format='- `%h` %s' "$cdc_faixa"
    else
        git -C "$RAIZ" log --no-merges --format='- `%h` %s' "$cdc_faixa" \
            | python3 -c 'import sys
orcamento = int(sys.argv[1])
gasto = 0
fora = 0
for linha in sys.stdin.buffer:
    if fora == 0 and gasto + len(linha) <= orcamento:
        sys.stdout.buffer.write(linha)
        gasto += len(linha)
    else:
        fora += 1
open(sys.argv[2], "w").write(str(fora))' "$cdc_orcamento" "$TEMPORARIO/commits-fora"
        cdc_fora=$(cat "$TEMPORARIO/commits-fora" 2>/dev/null)
        if [ "${cdc_fora:-0}" -gt 0 ]; then
            printf '%s\n' "- … e mais ${cdc_fora}, os mais antigos, que não cabem no limite de tamanho da página do GitHub. A lista inteira está no repositório do código, em https://github.com/$REPO_CODIGO/commits/$COMMIT — ou, num clone, \`git log --no-merges $ANTERIOR..$COMMIT\`."
        fi
    fi
    printf '\n</details>\n\n'
}

notas_das_mudancas() {
    ndm_produto=""
    ndm_ferramenta=""
    ndm_novos=""
    ndm_sem_classe=0

    while IFS= read -r ndm_linha; do
        case "$ndm_linha" in
            feat\(*\):\ *|fix\(*\):\ *|perf\(*\):\ *)
                ndm_resto="${ndm_linha#*\(}"
                ndm_escopo="${ndm_resto%%\)*}"
                ndm_assunto="${ndm_linha#*\): }"
                ;;
            feat:\ *|fix:\ *|perf:\ *)
                ndm_escopo=""
                ndm_assunto="${ndm_linha#*: }"
                ;;
            # Os prefixos de papel, com e sem escopo, por extenso.
            #
            # `case` e não expressão regular: o padrão de um `case` POSIX não
            # sabe dizer «letras, um escopo opcional entre parênteses, dois
            # pontos», e cada prefixo escrito é um que alguém decidiu que é
            # papel. Um que não está aqui é contado como desconhecido logo
            # abaixo, que é o lado que não afirma nada.
            docs:\ *|docs\(*\):\ *|test:\ *|test\(*\):\ *|chore:\ *|chore\(*\):\ *|\
            refactor:\ *|refactor\(*\):\ *|ci:\ *|ci\(*\):\ *|build:\ *|build\(*\):\ *|\
            style:\ *|style\(*\):\ *)
                continue
                ;;
            *)
                # Nem produto nem papel: sem prefixo, ou com um que esta casa
                # não conhece. O resumo não sabe se muda o produto, e conta.
                ndm_sem_classe=$((ndm_sem_classe + 1))
                continue
                ;;
        esac

        if [ -n "$ndm_escopo" ]; then
            # **Sem o rótulo do escopo na frente.**
            #
            # Ele saía como `- **sessao** — o canal ganha por onde ser
            # renomeado`, e o `sessao` é jargão desta casa: quem baixa não sabe
            # o que é, e ler uma coluna de rótulos antes de cada frase atrapalha
            # justamente quem a página existe para atender. O escopo continua
            # decidindo **em que seção** a linha cai, que é para o que ele serve.
            ndm_item="- $(em_maiuscula "$ndm_assunto")"
            if ndm_secao=$(secao_do_escopo "$ndm_escopo"); then
                :
            else
                # Desconhecido: entra em produto e é nomeado para quem publica
                # classificar. Uma vez por escopo, não uma vez por commit.
                # Separado por linha, e não por espaço: um escopo pode ter
                # espaço dentro, e a lista separada por espaço se partia nas
                # palavras dele — foi assim que `som da tela` virou três avisos,
                # dois deles sobre escopos que a tabela conhece.
                case "
$ndm_novos" in
                    *"
$ndm_escopo
"*) : ;;
                    *) ndm_novos="$ndm_novos$ndm_escopo
" ;;
                esac
            fi
        else
            # Sem escopo é forma legítima de conventional commit, e descartá-la
            # perderia mudança sem dizer nada.
            ndm_item="- $(em_maiuscula "$ndm_assunto")"
            ndm_secao="produto"
        fi

        if [ "$ndm_secao" = "ferramenta" ]; then
            ndm_ferramenta="$ndm_ferramenta$ndm_item
"
        else
            ndm_produto="$ndm_produto$ndm_item
"
        fi
    done

    printf '%s' "$ndm_novos" | while IFS= read -r ndm_um; do
        [ -n "$ndm_um" ] || continue
        # As chaves não são estilo: sem elas o `»` (0xC2 0xBB) entra no nome da
        # variável em alguns shells, e o script morre com «unbound variable»
        # apontando para um nome que ninguém escreveu. É o mesmo defeito que o
        # empacotador do macOS já teve, e a mesma letra.
        aviso "«${ndm_um}» é um escopo que a tabela de $0 não conhece." \
            "Ele entrou em «O que mudou», que é o lado visível." \
            "Classifique-o em ESCOPOS_DE_PRODUTO ou ESCOPOS_DE_FERRAMENTA."
    done

    # Quantos o resumo não classificou, dito a quem publica, e onde contar o
    # que ele não contou. O arquivo de notas da versão é opcional, e por isso a
    # página não o promete: quem publica é que decide se escreve um.
    if [ "$ndm_sem_classe" -eq 1 ]; then
        aviso "1 assunto desta faixa não diz pelo prefixo se muda o produto:" \
            "não é feat, fix nem perf, e também não é um prefixo de papel." \
            "A página diz que não adivinha. Se ele muda o produto, conte em" \
            "empacotar/notas/${VERSAO:-<versão>}.md, que sai no topo da página."
    elif [ "$ndm_sem_classe" -gt 1 ]; then
        aviso "$ndm_sem_classe assuntos desta faixa não dizem pelo prefixo se mudam o produto:" \
            "não são feat, fix nem perf, e também não são um prefixo de papel." \
            "A página diz que não adivinha. Se algum deles muda o produto, conte em" \
            "empacotar/notas/${VERSAO:-<versão>}.md, que sai no topo da página."
    fi

    if [ -z "$ndm_produto" ] && [ -z "$ndm_ferramenta" ]; then
        # **«Nenhuma mudança de produto» só quando todo assunto é de papel.**
        # Com um assunto que não se classifica, ela seria a afirmação que o
        # resumo não tem como fazer.
        if [ "$ndm_sem_classe" -gt 0 ]; then
            printf '%s\n' \
"_Os commits desta faixa não dizem pelo prefixo se mudam o produto, e este" \
"resumo não adivinha. A lista inteira está logo abaixo._"
            return 0
        fi
        # Uma versão só de papel e teste existe, e a página tem que dizer isso.
        # Uma seção vazia parece defeito de script para quem lê.
        printf '%s\n' \
"_Esta versão não traz nenhuma mudança de produto: só documentação, testes e" \
"arrumação interna. O histórico do repositório tem a lista completa._"
        return 0
    fi

    if [ -n "$ndm_produto" ]; then
        printf '%s\n\n' "## O que mudou"
        printf '%s' "$ndm_produto"
        printf '\n'
    fi
    if [ -n "$ndm_ferramenta" ]; then
        printf '%s\n\n' "## Por baixo"
        printf '%s' "$ndm_ferramenta"
        printf '\n'
    fi
    # E com as seções cheias, o que ficou de fora delas também é dito: uma
    # seção de uma linha só, ao lado de cem assuntos que não se classificaram,
    # passaria pela versão inteira.
    if [ "$ndm_sem_classe" -eq 1 ]; then
        printf '%s\n' \
"_Além destes, 1 commit desta faixa não diz pelo prefixo se muda o produto, e" \
"este resumo não adivinha. A lista inteira está logo abaixo._"
    elif [ "$ndm_sem_classe" -gt 1 ]; then
        printf '%s\n' \
"_Além destes, $ndm_sem_classe commits desta faixa não dizem pelo prefixo se mudam o" \
"produto, e este resumo não adivinha. A lista inteira está logo abaixo._"
    fi
}

# A linha do corpo do release que diz o que a bateria fez antes desta versão.
#
# **Quem baixa não vê o terminal de quem publica.** O `--sem-bateria` grita
# aqui, e a página da versão não dizia nada: «bateria» não aparece no corpo da
# v0.15.0 (medido em 04/10/2026), e uma versão testada e uma pulada saíam com o
# mesmo texto.
#
# Dois argumentos, sem tocar em disco nem em rede, para se provar alimentando
# texto, como o `--notas`: `sim` ou `nao` para o `--sem-bateria`, e os sistemas
# pedidos. O Windows só entra quando foi pedido, porque é só aí que a bateria
# roda lá — e lá ela roda os testes, e não o resto.
#
#   ./empacotar/publicar.sh --linha-da-bateria "macos windows linux" [--sem-bateria]
#
# Com o `--validado`, mais três: o commit em que ela passou, o que mudou dele até
# o que sai, e `sim` quando os testes do `xtask` rodaram de novo aqui. A página
# diz o commit, e não só «foi testada», para que a afirmação seja conferível por
# quem lê.
linha_da_bateria() {
    if [ "$1" = sim ]; then
        printf '%s\n' "**Esta versão saiu com --sem-bateria: não foi testada antes de publicar.**"
        return 0
    fi
    lb_onde="aqui (fmt, clippy, testes, cargo deny, roteiros da casca)"
    case " $2 " in
        *" windows "*) lb_onde="$lb_onde e no Windows (testes)" ;;
    esac
    if [ -n "${3:-}" ]; then
        # O Windows entra sempre: o `--validado` afirma as duas baterias (ver
        # `uso`), e a rodada que só refaz a publicação, com `--pular` nos três,
        # não pede o Windows — e a linha diria que a bateria de lá não rodou.
        lb_onde="aqui (fmt, clippy, testes, cargo deny, roteiros da casca) e no Windows (testes)"
        # A exceção dita por quem publica: os testes do workspace no Windows não
        # rodaram (a 2.0.0 saiu assim, por decisão do dono, com a máquina de lá
        # sem disco para o build de testes). Aí a linha não pode dizer que rodaram.
        lb_xtask=""
        if [ "${SEELE_BATERIA_SEM_WINDOWS:-}" = sim ]; then
            lb_onde="aqui (fmt, clippy, testes, cargo deny, roteiros da casca)"
            lb_xtask=" Os testes do workspace no Windows não rodaram nesta versão."
        fi
        if [ "${5:-nao}" = sim ]; then
            lb_xtask="$lb_xtask Os testes do \`xtask\`, que estão entre o que mudou, rodaram de novo aqui."
        fi
        if [ -z "${4:-}" ]; then
            printf '%s\n' "Bateria: rodou $lb_onde sobre este mesmo commit (\`$3\`), numa rodada anterior desta publicação.$lb_xtask"
            return 0
        fi
        printf '%s\n' "Bateria: rodou $lb_onde sobre o commit \`$3\`, numa rodada anterior desta publicação. Dele até o commit publicado só mudou o que não entra nos pacotes: $4.$lb_xtask"
        return 0
    fi
    printf '%s\n' "Bateria: rodou $lb_onde."
}

# A linha do corpo do release que diz se o ponto de encontro foi conferido, e
# qual.
#
# Como a da bateria: quem baixa não vê o terminal de quem publica, e uma versão
# que saiu com `--sem-ponto` não pode sair com o mesmo texto de uma conferida.
# A linha legada não fala o ENC/2 e não ganha linha nenhuma. Um sinal conferido fora do de produção
# (`SEELE_SINAL_DO_PORTAO`, o ensaio local) também é dito em negrito.
#
# **E qual ponto.** O `SEELE_ENCONTRO_DO_PORTAO` confere uma VPS nova antes de o
# nome apontar para ela, e nesse caso o portão passa com o nome ainda no
# binário velho. A linha dizia «o de produção fala o ENC/2» assim mesmo: a
# armadilha do ADR 0047, dita como conferida (a revisão de 08/10/2026).
#
#   ./empacotar/publicar.sh --linha-do-ponto [--sem-ponto] [--linha-legada]
linha_do_ponto() {
    if [ "$2" = sim ]; then
        return 0
    fi
    if [ "$1" = sim ]; then
        printf '%s\n' "**Esta versão saiu com --sem-ponto: não foi conferido que o ponto de encontro em produção fala o ENC/2. Sem ele, ninguém acha ninguém pelo código.**"
        return 0
    fi
    if [ "$PONTO_DO_PORTAO" != "$PONTO_PADRAO_DO_PORTAO" ]; then
        printf '%s\n' "**Ponto de encontro: conferido em $PONTO_DO_PORTAO, que fala o ENC/2, o ENC/3 e o STUN — e não no padrão: $PONTO_PADRAO_DO_PORTAO, o que o app usa, não foi conferido.**"
        return 0
    fi
    if [ -n "${SEELE_SINAL_DO_PORTAO:-}" ]; then
        printf '%s\n' "**Ponto de encontro: o de produção ($PONTO_DO_PORTAO) fala o ENC/2, o ENC/3 e o STUN; o sinal do navegador foi conferido em ${SEELE_SINAL_DO_PORTAO}, e não o de produção (https://$PONTO_DO_PORTAO/sinal/1).**"
        return 0
    fi
    printf '%s\n' "Ponto de encontro: conferido antes de publicar — o de produção ($PONTO_DO_PORTAO) fala o ENC/2, o ENC/3 e o STUN em toda família que responde, e o sinal do navegador (https://$PONTO_DO_PORTAO/sinal/1) responde pelo protocolo, com o CORS só do web app."
}

# A tag da versão publicada antes desta.
#
# Lê a lista de tags da entrada padrão — de novo para ser testável sem
# repositório. Devolve vazio quando não há anterior, que é o caso da primeira
# publicação e **não** é erro: quem chama diz isso na página em vez de listar o
# histórico inteiro fingindo que é novidade.
tag_anterior() {
    ta_atual="v${1:-}"
    ta_melhor=""
    while IFS= read -r ta_uma; do
        case "$ta_uma" in
            v[0-9]*) : ;;
            *) continue ;;
        esac
        [ "$ta_uma" = "$ta_atual" ] && continue
        if [ -z "$ta_melhor" ]; then
            ta_melhor="$ta_uma"
            continue
        fi
        # A maior das duas, por versão e não por texto: sem isto v0.10.0
        # perderia para v0.9.0, e a faixa do release sairia errada justamente
        # quando o projeto passasse de nove.
        ta_maior=$(printf '%s\n%s\n' "${ta_melhor#v}" "${ta_uma#v}" \
            | sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1)
        ta_melhor="v$ta_maior"
    done
    printf '%s' "$ta_melhor"
}

# --------------------------------------------------- os argumentos da linha

if [ "${1:-}" = "--notas" ]; then
    # O corpo do release a partir dos assuntos, sozinho: sem git e sem rede.
    notas_das_mudancas
    exit 0
fi

if [ "${1:-}" = "--linha-da-bateria" ]; then
    # A linha da bateria do corpo do release, sozinha: sem git e sem rede.
    if [ "$#" -lt 2 ]; then
        morrer "uso: $0 --linha-da-bateria \"<pedidos>\" [--sem-bateria]"
    fi
    if [ "${3:-}" = "--sem-bateria" ]; then
        SEM_BATERIA=sim
    fi
    linha_da_bateria "$SEM_BATERIA" "$2"
    exit 0
fi

if [ "${1:-}" = "--linha-do-ponto" ]; then
    # A linha do ponto do corpo do release, sozinha: sem git e sem rede.
    shift
    for lp_opcao in "$@"; do
        case "$lp_opcao" in
            --sem-ponto) SEM_PONTO=sim ;;
            --linha-legada) LINHA_LEGADA=sim ;;
            *) morrer "uso: $0 --linha-do-ponto [--sem-ponto] [--linha-legada]" ;;
        esac
    done
    linha_do_ponto "$SEM_PONTO" "$LINHA_LEGADA"
    exit 0
fi

if [ "${1:-}" = "--tag-anterior" ]; then
    # A faixa, sozinha: recebe a lista de tags na entrada padrão.
    tag_anterior "${2:-}"
    exit 0
fi

if [ "${1:-}" = "--decidir" ]; then
    # A regra sozinha: sem repositório, sem rede, sem compilar nada.
    if [ "$#" -lt 3 ]; then
        morrer "uso: $0 --decidir \"<pedidos>\" \"<falhas>\" [--parcial]"
    fi
    if [ "${4:-}" = "--parcial" ]; then
        PARCIAL=sim
    fi
    decidir "$2" "$3" "$PARCIAL"
    exit "$?"
fi

while [ "$#" -gt 0 ]; do
    case "$1" in
        --windows)
            if [ "$#" -lt 2 ]; then
                morrer "--windows quer um destino, como alexandre@192.168.0.7"
            fi
            WINDOWS="$2"
            shift 2
            ;;
        --repo-windows)
            if [ "$#" -lt 2 ]; then
                morrer "--repo-windows quer um caminho, como C:\\SEELE"
            fi
            REPO_WINDOWS="$2"
            shift 2
            ;;
        --repo)
            if [ "$#" -lt 2 ]; then
                morrer "--repo quer dono/repositório"
            fi
            REPOS="$2"
            shift 2
            ;;
        --pular)
            if [ "$#" -lt 2 ]; then
                morrer "--pular quer uma lista, como windows,linux"
            fi
            PULAR="$2"
            shift 2
            ;;
        --parcial) PARCIAL=sim; shift ;;
        --sem-bateria) SEM_BATERIA=sim; shift ;;
        --validado)
            if [ "$#" -lt 2 ]; then
                morrer "--validado quer o commit em que a bateria passou, como f9c03fdf"
            fi
            VALIDADO="$2"
            shift 2
            ;;
        --sem-ponto) SEM_PONTO=sim; shift ;;
        --sem-assinatura) SEM_ASSINATURA=sim; shift ;;
        --conferir) SO_CONFERIR=sim; shift ;;
        --so-ativacao) SO_ATIVACAO=sim; shift ;;
        --linha-legada) LINHA_LEGADA=sim; shift ;;
        -h|--help|--ajuda) uso; exit 0 ;;
        -*) uso >&2; morrer "não conheço a opção «${1}»." ;;
        *)
            if [ -n "$VERSAO" ]; then
                uso >&2
                morrer "recebi duas versões: «${VERSAO}» e «${1}»."
            fi
            VERSAO="$1"
            shift
            ;;
    esac
done

if [ -z "$VERSAO" ] && [ "${SO_ATIVACAO:-nao}" != sim ]; then
    uso >&2
    morrer "falta a versão."
fi

# ------------------------------------------------------- quais sistemas

for pulado in $(printf '%s' "$PULAR" | LC_ALL=C tr ',' ' '); do
    case " $SISTEMAS " in
        *" $pulado "*) ;;
        *) morrer "não conheço o sistema «${pulado}»." "Os que existem: $SISTEMAS." ;;
    esac
done

PEDIDOS=""
for sistema in $SISTEMAS; do
    case ",$PULAR," in
        *",$sistema,"*) continue ;;
    esac
    PEDIDOS="$PEDIDOS $sistema"
done
PEDIDOS="${PEDIDOS# }"

pedido() {
    case " $PEDIDOS " in
        *" $1 "*) return 0 ;;
    esac
    return 1
}

# O temporário nasce antes das conferências porque a primeira resposta do
# GitHub já precisa de um lugar para pousar; a faxina o remove em qualquer
# saída, inclusive nas que reprovam.
TEMPORARIO=$(mktemp -d "${TMPDIR:-/tmp}/seele-publicar.XXXXXX" 2>/dev/null)
if [ -z "$TEMPORARIO" ] || [ ! -d "$TEMPORARIO" ]; then
    morrer "não consegui criar um diretório temporário."
fi
CORPO_API="$TEMPORARIO/resposta"
trap 'faxina' EXIT
trap 'faxina; exit 130' INT
trap 'faxina; exit 143' TERM

# =========================================================================
# As conferências. Todas antes do primeiro build, da mais barata para a mais
# cara — o que é local e instantâneo primeiro, a rede por último.
# =========================================================================

conferir_versao() {
    # A mesma regra dos três irmãos, e pelo mesmo motivo: o formato do
    # instalador não sabe representar pré-lançamento por extenso, e recusa
    # **depois** de compilar.
    if ! printf '%s' "$VERSAO" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9]+)?$'; then
        morrer "a versão «${VERSAO}» não serve para o instalador." \
            "Aceito: X.Y.Z, ou X.Y.Z-N com N só de dígitos." \
            "Não serve: -dev, -rc1, -beta.2, +metadados, ou o «v» na frente."
    fi
    passo "versão $VERSAO: ok"
}

# Quem soma os arquivos nesta máquina: `shasum` ou `sha256sum`.
#
# **São dois nomes para a mesma resposta, e nenhuma máquina tem os dois por
# obrigação.** O macOS traz o `shasum`, que é perl; o Git para Windows e a maior
# parte dos Linux trazem o `sha256sum`, do coreutils, e não trazem o outro.
# Exigir um nome só é exigir um sistema só — e foi o que barrou a bateria do
# Windows, onde os testes deste script rodam.
#
# A saída dos dois é a mesma linha, «soma  arquivo», que é o que o SHA256SUMS é.
somador() {
    if command -v shasum >/dev/null 2>&1; then
        printf 'shasum -a 256'
    elif command -v sha256sum >/dev/null 2>&1; then
        printf 'sha256sum'
    fi
}

conferir_ferramentas() {
    # O somador entra nesta conferência por um motivo de tempo, e não de higiene:
    # ele só é usado no fim, depois de todos os builds. Descobrir a falta dele lá
    # é descobri-la duas horas tarde demais.
    for ferramenta in python3 curl git; do
        if ! command -v "$ferramenta" >/dev/null 2>&1; then
            morrer "este script precisa do «${ferramenta}» e ele não está no PATH."
        fi
    done

    # **Estar no PATH não é funcionar, e o Windows tem um caso célebre disso.**
    #
    # O `python3` que aparece no PATH de um Windows sem Python é o atalho da
    # Microsoft Store: um executável que existe, responde ao `command -v`, e ao
    # ser chamado imprime uma propaganda da loja e sai. O `command -v` acima
    # aprova, e a primeira coisa que este script pede ao Python falha dez linhas
    # depois, com uma mensagem sobre a loja no meio de uma publicação.
    #
    # Executar custa milissegundos e responde a pergunta certa.
    if ! python3 -c 'print(1)' >/dev/null 2>&1; then
        morrer "o «python3» do PATH não é um Python que roda." \
            "Num Windows sem Python, o que está no PATH é o atalho da Microsoft" \
            "Store: ele existe, mas só sabe abrir a loja." \
            "" \
            "O que ele respondeu:" \
            "$(python3 -c 'print(1)' 2>&1 | head -c 300)"
    fi
    if [ -z "$(somador)" ]; then
        morrer "este script precisa somar os arquivos e não achou com que." \
            "Serve «shasum» (macOS) ou «sha256sum» (coreutils); nenhum dos dois" \
            "está no PATH."
    fi

    if [ ! -f "$RAIZ/empacotar/manifesto.py" ]; then
        morrer "não achei empacotar/manifesto.py." \
            "Sem ele o release sai sem latest.json e ninguém atualiza a partir dele."
    fi
    if pedido macos && [ ! -f "$RAIZ/empacotar/macos.sh" ]; then
        morrer "não achei empacotar/macos.sh." \
            "Este script orquestra os empacotadores; sem eles não há o que orquestrar."
    fi
    if pedido linux && [ ! -f "$RAIZ/empacotar/linux.sh" ]; then
        morrer "não achei empacotar/linux.sh."
    fi
    if pedido windows && ! command -v ssh >/dev/null 2>&1; then
        morrer "sem «ssh» não há como alcançar o Windows." \
            "Ou instale-o, ou rode com --pular windows."
    fi
    passo "ferramentas e empacotadores irmãos: ok"
}

# A bateria, antes de empacotar qualquer coisa.
#
# **Existe porque quem a rodava era o GitHub Actions, e ele vai sair.** Este
# script sempre soube empacotar e publicar; nunca soube testar. Enquanto o CI
# existia isso não custava nada — a bateria já tinha rodado no push. Sem ele,
# um release sairia sem nada ter sido executado, e o defeito estrearia na
# máquina de quem instalou.
#
# **Nos dois sistemas, e não só neste.** Numa única sessão o Windows encontrou
# três defeitos que o macOS não mostra: dois de fim de linha, em guardas que
# comparavam texto com `\n` num repositório que faz checkout com CRLF, e um
# binário de teste que nem carregava. Rodar só aqui seria trocar a cobertura
# pela conveniência de quem publica.
#
# O Linux fica de fora de propósito: ele roda emulado em Docker e a bateria
# dobraria uma etapa que já custa hora e meia. O que ele tem de próprio é o
# empacotamento, e é isso que `linux.sh` continua provando.
#
# `--sem-bateria` existe para a emergência de madrugada, e ele **grita**: um
# atalho silencioso vira o caminho normal em duas semanas.
# Roda uma etapa da bateria e, se ela reprovar, **mostra o que ela disse**.
#
# Antes cada etapa mandava a saída para /dev/null e a substituía por um palpite
# sobre o motivo. Enquanto o palpite acerta ninguém nota; quando erra, quem
# publica lê uma queixa que não tem relação com o que houve e vai consertar o
# lugar errado. Foi o que aconteceu com o `fmt`, e o diagnóstico existia — o
# script o jogou fora antes de alguém poder lê-lo.
#
# O palpite continua, porque ele é útil: na maioria das vezes acerta e diz o
# conserto numa linha. O que muda é que ele deixou de ser a **única** coisa dita.
# Quanto tempo uma etapa da bateria pode levar antes de ser considerada travada.
#
# **Medido, e não escolhido.** Com tudo compilado, `cargo test --workspace` leva
# 5min22s neste Mac — 284 segundos de teste em 66 alvos, e o cargo roda os
# binários praticamente em série. O resto de uma etapa é compilação, que numa
# máquina fria é a maior parte.
#
# Quarenta minutos é sete vezes a rodada quente, com folga para uma compilação
# do zero num Windows mais lento. Não é para reprovar uma máquina devagar; é
# para reprovar uma que **parou**.
#
# # Por que isto existe
#
# `cargo test --workspace` travou duas vezes no `seele_video`, com onze minutos
# de CPU no mesmo binário e nenhum progresso. Os testes de captura chamam
# `start_capture` e `stop_capture` do ScreenCaptureKit, que são bloqueantes e
# falam por XPC com um serviço do sistema — sob carga esse caminho estola, e não
# há como cancelá-lo de dentro do processo.
#
# Sem prazo, uma bateria travada não termina nunca, e quem está publicando
# desiste e usa `--sem-bateria`. Foi assim que a 0.10.1-1 e a 0.10.3 saíram sem
# teste, e cada uma delas voltou como relato de campo. Um prazo transforma
# «nunca acaba» em «reprovou, e disse que travou» — que é uma coisa com a qual
# se pode fazer alguma coisa.
PRAZO_DA_ETAPA_S="${SEELE_PRAZO_DA_ETAPA_S:-2400}"

#   etapa_da_bateria [--prazo <função>] <queixa> <conserto> <comando…>
#
# A frase de quando o prazo vence fala do `seele-video`, que é o caso conhecido
# da etapa dos testes. Uma etapa que trava por outro motivo diz o seu com
# `--prazo`: a função é chamada depois de o comando ser interrompido, com o
# registro dele em `$TEMPORARIO/bateria.log`, e morre dizendo o que travou.
etapa_da_bateria() {
    eb_prazo=""
    if [ "${1:-}" = "--prazo" ]; then
        eb_prazo="$2"
        shift 2
    fi
    eb_queixa="$1"
    eb_conserto="$2"
    shift 2
    # **O prazo é montado à mão, e não com `timeout`.** O coreutils não está no
    # macOS por padrão, e uma etapa que depende dele reprovaria a máquina de quem
    # publica em vez do código. O que existe em todo lugar é um `sh` que sabe
    # esperar e um relógio que sabe contar.
    (cd "$RAIZ" && "$@") > "$TEMPORARIO/bateria.log" 2>&1 &
    eb_filho=$!
    eb_gasto=0
    while kill -0 "$eb_filho" 2>/dev/null; do
        if [ "$eb_gasto" -ge "$PRAZO_DA_ETAPA_S" ]; then
            kill -9 "$eb_filho" 2>/dev/null || true
            wait "$eb_filho" 2>/dev/null || true
            [ -z "$eb_prazo" ] || "$eb_prazo"
            morrer "a bateria passou de $PRAZO_DA_ETAPA_S segundos e foi interrompida." \
                "Isto não é lentidão: com tudo compilado ela leva uns cinco minutos." \
                "" \
                "O caso conhecido é o \`seele-video\` travando nos testes de captura" \
                "de tela — o \`start_capture\`/\`stop_capture\` do ScreenCaptureKit é" \
                "bloqueante e estola sob carga. Rode-o sozinho para confirmar:" \
                "  cargo test -p seele-video --lib" \
                "" \
                "Para dar mais tempo a uma máquina lenta:" \
                "  SEELE_PRAZO_DA_ETAPA_S=4800 $0 …" \
                "" \
                "As últimas linhas antes de ela parar:" \
                "$(tail -n 20 "$TEMPORARIO/bateria.log")"
        fi
        sleep 5
        eb_gasto=$((eb_gasto + 5))
    done
    if ! wait "$eb_filho"; then
        morrer "$eb_queixa" \
            "$eb_conserto" \
            "" \
            "As últimas linhas do que ela disse — leia-as antes de acreditar na" \
            "queixa acima, que é um palpite:" \
            "$(tail -n 20 "$TEMPORARIO/bateria.log")"
    fi
}

# Os roteiros da casca, uma etapa da bateria (lote RT da F5).
#
# Cada `tools/roteiros/*.js` pela `tools/carga-da-casca.py`, que carrega a
# casca de verdade num `chrome-headless-shell` com um duble do Tauri, e reprova
# num erro de JS que ninguém pegou, num `exigir` do roteiro ou num roteiro que
# não chega ao fim. Até aqui eles só rodavam na bateria da orquestradora, e
# apodreciam calados: o `aceite-de-mods.js` ficou três semanas sem provar nada.
#
# Numa função à parte para poder ser chamada sozinha, sem o resto do script:
# com `RAIZ` e `TEMPORARIO` postos e `morrer` e `etapa_da_bateria` definidas,
# ela roda a etapa e mais nada. Precisa do Python, que este script já exige, e
# do navegador que o Playwright instala: a carga o procura no cache dele, e sem
# ele sai dizendo que não achou e como instalar.
#
# Todos numa chamada, e por nome: a carga roda todos mesmo depois de um
# vermelho, e o fim da saída diz qual roteiro reprovou e com que frase — e é o
# fim que `etapa_da_bateria` mostra. A lista é a mesma do job `bancadas` do
# `ci.yml`, e o teste `todo_roteiro_da_pasta_roda_no_ci_e_no_publicar`
# (`xtask/src/check_runtime.rs`) exige cada arquivo da pasta nas duas.
#
# **Com o prazo dela.** A frase de sempre do prazo vencido fala do
# `seele-video`, que é o caso da etapa dos testes; a desta diz o roteiro que
# travou (`prazo_dos_roteiros`, logo abaixo).
roteiros_da_casca() {
    etapa_da_bateria --prazo prazo_dos_roteiros \
        "um roteiro da casca reprovou, ou falta nesta máquina o navegador que a carga usa." \
        "Leia o fim da saída: ele diz qual roteiro reprovou e com que frase. Sem o navegador, «npx playwright install chromium» o instala." \
        python3 tools/carga-da-casca.py \
        --roteiro tools/roteiros/abertura-com-entrar.js \
        --roteiro tools/roteiros/abrir-versao-que-falha.js \
        --roteiro tools/roteiros/aceite-de-mods-em-corrida.js \
        --roteiro tools/roteiros/aceite-de-mods-que-falha.js \
        --roteiro tools/roteiros/aceite-de-mods-que-nao-abre.js \
        --roteiro tools/roteiros/aceite-de-mods.js \
        --roteiro tools/roteiros/apagar-canal-recusado.js \
        --roteiro tools/roteiros/apelido-no-hello.js \
        --roteiro tools/roteiros/apelido-recusado.js \
        --roteiro tools/roteiros/apps-mais-novos.js \
        --roteiro tools/roteiros/atualizacao.js \
        --roteiro tools/roteiros/avatar-na-chamada.js \
        --roteiro tools/roteiros/banco-do-futuro.js \
        --roteiro tools/roteiros/barra-mac.js \
        --roteiro tools/roteiros/botoes-da-entrada.js \
        --roteiro tools/roteiros/catalogo-de-mods.js \
        --roteiro tools/roteiros/chamar.js \
        --roteiro tools/roteiros/clique-nos-glifos.js \
        --roteiro tools/roteiros/compartilhar.js \
        --roteiro tools/roteiros/dispositivos.js \
        --roteiro tools/roteiros/escolher-transmissao.js \
        --roteiro tools/roteiros/etapa-da-tentativa.js \
        --roteiro tools/roteiros/fechar.js \
        --roteiro tools/roteiros/fora-do-ar.js \
        --roteiro tools/roteiros/hospedar.js \
        --roteiro tools/roteiros/icone-do-server.js \
        --roteiro tools/roteiros/icone-na-trilha.js \
        --roteiro tools/roteiros/ligar.js \
        --roteiro tools/roteiros/ligar-na-sessao.js \
        --roteiro tools/roteiros/medidas.js \
        --roteiro tools/roteiros/meu-servidor.js \
        --roteiro tools/roteiros/nome-ao-hospedar.js \
        --roteiro tools/roteiros/outra-linha.js \
        --roteiro tools/roteiros/outra-linha-pelo-launcher.js \
        --roteiro tools/roteiros/palco.js \
        --roteiro tools/roteiros/pedido-recusado.js \
        --roteiro tools/roteiros/perfil-entrada.js \
        --roteiro tools/roteiros/perfil-salva-sessao.js \
        --roteiro tools/roteiros/perfil-salva.js \
        --roteiro tools/roteiros/perfil-sessao.js \
        --roteiro tools/roteiros/recusa-apagada.js \
        --roteiro tools/roteiros/recusa-sem-dono.js \
        --roteiro tools/roteiros/renomear-canal.js \
        --roteiro tools/roteiros/rodape-do-operador.js \
        --roteiro tools/roteiros/sair-da-sala.js \
        --roteiro tools/roteiros/sala.js \
        --roteiro tools/roteiros/servidor-ja-aberto.js \
        --roteiro tools/roteiros/sessao.js \
        --roteiro tools/roteiros/tela-de-outra-versao.js \
        --roteiro tools/roteiros/tetos-dos-campos.js \
        --roteiro tools/roteiros/toque.js \
        --roteiro tools/roteiros/trocar-de-janela.js \
        --roteiro tools/roteiros/versao-ao-hospedar.js \
        --roteiro tools/roteiros/versao-do-servidor.js
}

# O prazo vencido da etapa dos roteiros: diz qual roteiro travou.
#
# A carga diz cada roteiro **antes** de rodá-lo (`roteiro: rodando <caminho>`)
# e escreve linha a linha, então o último dito no registro é o que rodava
# quando o prazo venceu. Juntos, os roteiros levam segundos: um que trava é um
# navegador que não terminou, e não lentidão.
prazo_dos_roteiros() {
    pr_travado=$(LC_ALL=C sed -n 's/^roteiro: rodando //p' "$TEMPORARIO/bateria.log" | tail -n 1)
    morrer "os roteiros da casca passaram de $PRAZO_DA_ETAPA_S segundos e foram interrompidos." \
        "O roteiro que travou: ${pr_travado:-nenhum; a carga travou antes de dizer o primeiro}." \
        "Juntos, eles levam segundos: isto é um navegador que não terminou, e não lentidão." \
        "Rode-o sozinho, com tudo o que a página disse:" \
        "  python3 tools/carga-da-casca.py --tudo --roteiro ${pr_travado:-<roteiro>}" \
        "" \
        "As últimas linhas antes de ela parar:" \
        "$(tail -n 20 "$TEMPORARIO/bateria.log")"
}

# As bancadas de navegador e a do celular, uma etapa da bateria (D-api-8).
#
# As de `apps/seele-app/bancada/` exercitam o HTML e os scripts de verdade num
# Chromium do Playwright, e muitas promessas da API 6 (as camadas, a capa, o
# núcleo, as regiões do produto) só têm prova nelas. Até a D-api-8 nenhuma
# rodava aqui: o `ci.yml` só roda quando alguém o dispara, e este é o portão
# das versões. A do celular (`tools/bancada-do-celular.py`, da F8) desenha a
# casca no Chromium e no WebKit, e não rodava em lugar nenhum.
#
# **A lista é a dos jobs `bancadas` e `bancadas-de-mod` do `ci.yml`, com o mesmo
# comando de cada `run:`**, e o teste
# `toda_bancada_de_navegador_e_a_do_celular_rodam_no_ci_e_no_publicar`
# (`xtask/src/check_runtime.rs`) exige que as duas sejam a mesma. Depois do
# `cargo xtask web`: três delas leem o `.wasm` do motor que ele compila.
#
# **Todas rodam, mesmo depois de uma vermelha**, como os passos do job, e o fim
# diz quais reprovaram. Cada uma é dita antes de rodar (`bancada: rodando …`),
# para o prazo dizer qual travou (`prazo_das_bancadas`).
#
# Precisa do Playwright de Node (o `npm install --no-save playwright@1.62.1` do job, ou
# `PLAYWRIGHT` apontando um), com o Chromium, e do Playwright de Python com o
# Chromium, o WebKit e o Pillow para a do celular.
bancadas_de_navegador() {
    etapa_da_bateria --prazo prazo_das_bancadas \
        "uma bancada de navegador reprovou, ou falta nesta máquina o Playwright, o Chromium, o WebKit ou o Pillow." \
        "Leia o fim da saída: ele diz quais reprovaram. Sem o Playwright de Node: «npm install --no-save playwright@1.62.1 && npx playwright install chromium webkit» (a versão do ci.yml), ou PLAYWRIGHT=<pasta do pacote>. As jornadas do celular pedem também o axe-core: «npm install --no-save axe-core@4.14.1», ou AXE_CORE=<caminho do axe.min.js>. Para a do celular: «python3 -m pip install playwright pillow && python3 -m playwright install chromium webkit»." \
        todas_as_bancadas_de_navegador
}

# Roda uma bancada e anota se ela reprovou, sem parar as seguintes.
uma_bancada() {
    printf 'bancada: rodando %s\n' "$*"
    BANCADAS_RODADAS=$((BANCADAS_RODADAS + 1))
    if ! "$@"; then
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS $2"
    fi
}

# A lista, e o veredito no fim. Roda a partir de `RAIZ` (`etapa_da_bateria`).
todas_as_bancadas_de_navegador() {
    BANCADAS_RODADAS=0
    BANCADAS_VERMELHAS=""
    uma_bancada node apps/seele-app/bancada/ponte-sem-gesto.cjs
    uma_bancada node apps/seele-app/bancada/compartilhar-por-identidade.cjs
    uma_bancada node apps/seele-app/bancada/conversa-com-estado.cjs
    uma_bancada node apps/seele-app/bancada/qualidade-da-voz.cjs
    uma_bancada node apps/seele-app/bancada/avatares-do-mod.cjs
    uma_bancada node apps/seele-app/bancada/diagnostico-de-mods.cjs
    uma_bancada node apps/seele-app/bancada/aviso-de-qualidade.cjs
    uma_bancada node apps/seele-app/bancada/copiar-diagnostico.cjs
    uma_bancada node apps/seele-app/bancada/entrar-em-mais-um.cjs
    uma_bancada node apps/seele-app/bancada/adicionar-servidor.cjs
    uma_bancada node apps/seele-app/bancada/configuracoes-em-duas-portas.cjs
    uma_bancada node apps/seele-app/bancada/painel-da-chamada.cjs
    uma_bancada node apps/seele-app/bancada/tela-na-grade.cjs
    uma_bancada node apps/seele-app/bancada/convite-vip.cjs
    uma_bancada node apps/seele-app/bancada/relay-da-cloudflare.cjs
    uma_bancada node apps/seele-app/bancada/cloudflare-na-conta.cjs
    uma_bancada node apps/seele-app/bancada/servidores-da-conta.cjs
    uma_bancada node apps/seele-app/bancada/mods-do-dono-a-distancia.cjs
    uma_bancada node apps/seele-app/bancada/nuvem-na-rede.cjs
    uma_bancada node apps/seele-app/bancada/caminho-na-tela.cjs
    uma_bancada node apps/seele-app/bancada/ponte-no-servidor.cjs
    uma_bancada node apps/seele-app/bancada/conta.cjs
    uma_bancada node apps/seele-app/bancada/conta-telas.cjs
    uma_bancada node apps/seele-app/bancada/quem-tem-a-chave.cjs
    uma_bancada node apps/seele-app/bancada/ajustes-v013.cjs
    uma_bancada node apps/seele-app/bancada/escolha-de-versao-de-mod.cjs
    uma_bancada node apps/seele-app/bancada/gif-na-conversa.cjs
    uma_bancada node apps/seele-app/bancada/teto-das-previas.cjs
    uma_bancada node apps/seele-app/bancada/tema-claro-legivel.cjs
    uma_bancada node apps/seele-app/bancada/regioes-do-produto.cjs
    uma_bancada node apps/seele-app/bancada/capa.cjs
    uma_bancada node apps/seele-app/bancada/cor-do-perfil.cjs
    uma_bancada node apps/seele-app/bancada/camadas.cjs
    uma_bancada node apps/seele-app/bancada/saidas-de-quem-hospeda.cjs
    uma_bancada node apps/seele-app/bancada/link-do-navegador.cjs
    uma_bancada node apps/seele-app/bancada/nucleo.cjs
    uma_bancada node apps/seele-app/bancada/codificador-no-rodape.cjs
    uma_bancada node apps/seele-app/bancada/tema-do-servidor.cjs
    uma_bancada node apps/seele-app/bancada/gestao-do-tema.cjs
    uma_bancada node apps/seele-app/bancada/palco-da-chamada.cjs
    uma_bancada node apps/seele-app/bancada/um-redesenho-por-quadro.cjs
    uma_bancada node apps/seele-app/bancada/linhas-pelo-id.cjs
    uma_bancada node apps/seele-app/bancada/executor-no-navegador.cjs target/wasm32-wasip1/release/seele_motor_web.wasm
    uma_bancada node apps/seele-app/bancada/voz-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/recepcao-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/voz-calada-no-cego.cjs target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/identidade-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm
    # A conta na página (C4), contra o `seele-contas` de verdade.
    cargo build --quiet --package seele-contas ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS seele-contas"
    uma_bancada node apps/seele-app/bancada/conta-na-pagina.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/wasm32-unknown-unknown/release/seele_web_conta.wasm target/debug/seele-contas
    cargo build --quiet --package seele-encontro ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS seele-encontro"
    uma_bancada node apps/seele-app/bancada/conta-traz-tudo.cjs target/debug/seele-contas target/debug/seele-encontro
    uma_bancada node apps/seele-app/bancada/recorte-do-perfil.cjs target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/recorte-da-imagem-do-servidor.cjs target/wasm32-unknown-unknown/release/seele_web.wasm
    # O servidor de verdade da bancada da sessão pelo navegador (Tarefa 2.6 da F4).
    cargo build --quiet --package seele-server --example servidor_da_bancada ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS servidor_da_bancada"
    uma_bancada node apps/seele-app/bancada/sessao-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/wasm32-wasip1/release/seele_motor_web.wasm
    uma_bancada node apps/seele-app/bancada/varias-vozes-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/wasm32-wasip1/release/seele_motor_web.wasm
    uma_bancada node apps/seele-app/bancada/quem-fala-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada
    uma_bancada node apps/seele-app/bancada/tempo-real-da-conta.cjs
    uma_bancada node apps/seele-app/bancada/tempo-real-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada chromium
    uma_bancada node apps/seele-app/bancada/tempo-real-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada webkit
    cargo build --quiet --package seele-conformance --example aparelho_da_mesma_conta ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS aparelho_da_mesma_conta"
    uma_bancada node apps/seele-app/bancada/um-lugar-na-chamada.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/debug/examples/aparelho_da_mesma_conta chromium
    uma_bancada node apps/seele-app/bancada/um-lugar-na-chamada.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/debug/examples/aparelho_da_mesma_conta webkit
    # A voz e a tela pela nuvem (N7, ADR 0075), contra o SFU de teste que o
    # mesmo servidor sobe com `--nuvem-de-teste`: nada chama a Cloudflare.
    uma_bancada node apps/seele-app/bancada/nuvem-na-pagina.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/wasm32-unknown-unknown/release/seele_web_cifra.wasm target/debug/examples/servidor_da_bancada chromium
    uma_bancada node apps/seele-app/bancada/nuvem-na-pagina.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/wasm32-unknown-unknown/release/seele_web_cifra.wasm target/debug/examples/servidor_da_bancada webkit
    # A portaria-da-bancada, fora do workspace, como o passo do ci.yml a monta.
    # **O binário é o recém-montado, e a falta do fonte é vermelho.** Um
    # `target/debug/portaria-da-bancada` de outra rodada seria executado e
    # passaria mesmo sem fonte nenhum: ele é apagado antes, e quem monta de
    # novo é o passo abaixo. Sem o fonte ou com o build falho, a etapa nomeia a
    # portaria e a bancada que a usa não tem binário para rodar.
    rm -f target/debug/portaria-da-bancada
    pasta_portaria="$TEMPORARIO/portaria-da-bancada"
    mkdir -p "$pasta_portaria/src" &&
        cp apps/seele-app/bancada/medidas/portaria-2026-10-24/portaria-da-bancada.main.rs.txt "$pasta_portaria/src/main.rs" &&
        printf '[package]\nname = "portaria-da-bancada"\nversion = "0.0.0"\nedition = "2021"\npublish = false\n\n[workspace]\n\n[dependencies]\nseele-server = { path = "%s/crates/seele-server" }\nserde_json = "1"\n' "$RAIZ" > "$pasta_portaria/Cargo.toml" &&
        cargo build --quiet --manifest-path "$pasta_portaria/Cargo.toml" --target-dir target ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS portaria-da-bancada"
    # Dois builds, como no ci.yml: com `--example eco` na mesma linha, o filtro de
    # alvo vale para os dois pacotes e o binário do `seele-encontro` não sai — só
    # um `target/` de outra rodada o tinha, e num clone limpo as bancadas do sinal
    # e do código caíam na mensagem de uso.
    cargo build --quiet --package seele-enlace --example eco ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS eco"
    cargo build --quiet --package seele-encontro ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS seele-encontro"
    cargo build --quiet --package seele-server --example sala_da_bancada ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS sala-da-bancada"
    cargo build --quiet --package seele-server --example guardado_da_bancada ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS guardado-da-bancada"
    cargo test --package xtask pacote_web::tests || BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS cache-web-fixture"
    cargo xtask pacote-web || BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS pacote-web"
    uma_bancada node apps/seele-app/bancada/entrada-celular-sem-marca.cjs
    uma_bancada node apps/seele-app/bancada/entrada-prazos.cjs
    uma_bancada node apps/seele-app/bancada/entrada-simples.cjs
    uma_bancada node apps/seele-app/bancada/boas-vindas-uma-marca.cjs
    uma_bancada node apps/seele-app/bancada/link-na-aba-aberta.cjs
    uma_bancada node apps/seele-app/bancada/sessao-flush-pendente.cjs
    uma_bancada node apps/seele-app/bancada/tags.cjs
    uma_bancada node apps/seele-app/bancada/pacote-web-cache.cjs
    uma_bancada node apps/seele-app/bancada/pacote-web-carregamento.cjs
    uma_bancada node apps/seele-app/bancada/chamada-web.cjs
    uma_bancada node apps/seele-app/bancada/compartilhar-pessoal-web.cjs target/pacote-web/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/entrada-dos-mods.cjs
    uma_bancada node apps/seele-app/bancada/mod-so-com-aceite.cjs
    uma_bancada node apps/seele-app/bancada/icone-das-sessoes.cjs
    uma_bancada node apps/seele-app/bancada/banner-do-servidor.cjs
    uma_bancada node apps/seele-app/bancada/servidores-na-inicial.cjs
    uma_bancada node apps/seele-app/bancada/banner-largura.cjs
    uma_bancada node apps/seele-app/bancada/banner-antes.cjs
    uma_bancada node apps/seele-app/bancada/aparencia-publica.cjs
    uma_bancada node apps/seele-app/bancada/conectados-no-cartao.cjs
    uma_bancada node apps/seele-app/bancada/convites-e-membros.cjs
    uma_bancada node apps/seele-app/bancada/alto-da-conversa.cjs
    uma_bancada node apps/seele-app/bancada/selo-do-perfil.cjs
    uma_bancada node apps/seele-app/bancada/turma-beta.cjs
    uma_bancada node apps/seele-app/bancada/efeitos-opcionais.cjs
    uma_bancada node apps/seele-app/bancada/pessoal-web.cjs
    uma_bancada node apps/seele-app/bancada/pessoal-web-layout-0181.cjs
    uma_bancada node apps/seele-app/bancada/pessoal-web-entrada.cjs
    export SEELE_CHAMADA_WASM=target/pacote-web/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/pessoal-web-integrada.cjs
    uma_bancada node apps/seele-app/bancada/pessoal-codigo-web.cjs
    uma_bancada node apps/seele-app/bancada/chamada-web-recepcao.cjs
    unset SEELE_CHAMADA_WASM
    uma_bancada node apps/seele-app/bancada/rtc-chamada-web.cjs
    uma_bancada node apps/seele-app/bancada/sessao-campainha.cjs
    uma_bancada node apps/seele-app/bancada/saida-pessoal-web.cjs
    # As bancadas da 0.17 (portaria, cargos, hospedar versus atualizar MOD...).
    uma_bancada node apps/seele-app/bancada/atualizar-mod-sem-servidor.cjs
    uma_bancada node apps/seele-app/bancada/aviso-antes-de-atualizar.cjs
    uma_bancada node apps/seele-app/bancada/copia-antes-de-converter.cjs
    uma_bancada node apps/seele-app/bancada/hospedar-com-servidor-no-ar.cjs
    uma_bancada node apps/seele-app/bancada/porta-ao-hospedar.cjs
    uma_bancada node apps/seele-app/bancada/vps-do-seele-ao-hospedar.cjs
    uma_bancada node apps/seele-app/bancada/senha-na-entrada.cjs
    uma_bancada node apps/seele-app/bancada/perfil-da-entrada.cjs
    uma_bancada node apps/seele-app/bancada/espera-e-carregando.cjs
    uma_bancada node apps/seele-app/bancada/diagnostico-0151.cjs
    uma_bancada node apps/seele-app/bancada/estado-por-sessao.cjs
    uma_bancada node apps/seele-app/bancada/palco-na-troca-de-vista.cjs
    uma_bancada node apps/seele-app/bancada/palco-sem-imagem.cjs
    uma_bancada node apps/seele-app/bancada/fora-da-chamada.cjs
    uma_bancada node apps/seele-app/bancada/isolamento-das-sessoes.cjs
    uma_bancada node apps/seele-app/bancada/saida-hospedagem-navegacao.cjs
    uma_bancada node apps/seele-app/bancada/multi-sessao-na-ponte.cjs
    uma_bancada node apps/seele-app/bancada/vista-pessoal-0-17.cjs
    uma_bancada node apps/seele-app/bancada/vista-pessoal-0-17.cjs --janela=1600x919
    uma_bancada node apps/seele-app/bancada/vista-pessoal-0-17.cjs --janela=1280x720
    uma_bancada node apps/seele-app/bancada/palco-depois-de-reconectar.cjs
    uma_bancada node apps/seele-app/bancada/ciclo-de-reconectar-o-servidor.cjs
    uma_bancada node apps/seele-app/bancada/queda-que-volta-sozinha.cjs
    uma_bancada node apps/seele-app/bancada/portaria-por-identidade.cjs
    uma_bancada node apps/seele-app/bancada/recuperar-a-chave.cjs
    uma_bancada node apps/seele-app/bancada/tela-sem-captura-no-navegador.cjs
    uma_bancada node apps/seele-app/bancada/vista-da-entrada-pela-identidade.cjs
    uma_bancada node apps/seele-app/bancada/cargos.cjs
    uma_bancada node apps/seele-app/bancada/credito-no-navegador.cjs chromium playwright
    uma_bancada node apps/seele-app/bancada/navegacao-0-17.cjs
    # A área útil da 0.17: com `--webkit`, uma execução mede os DOIS motores (o mesmo comando do `ci.yml`, ~10 min; cabe no
    # prazo da etapa, `PRAZO_DA_ETAPA_S`, 40 min). Pede o Playwright de Node com o Chromium e o WebKit.
    uma_bancada node apps/seele-app/bancada/pos-release-ui.cjs
    uma_bancada node apps/seele-app/bancada/boas-vindas-sem-pulo.cjs
    uma_bancada node apps/seele-app/bancada/boas-vindas-sem-pulo.cjs --webkit
    uma_bancada node apps/seele-app/bancada/desktop-estreito.cjs
    uma_bancada node apps/seele-app/bancada/mesa-de-texto.cjs
    uma_bancada node apps/seele-app/bancada/chamada-flutuante.cjs
    uma_bancada node apps/seele-app/bancada/divisorias-do-ramal.cjs
    uma_bancada node apps/seele-app/bancada/preferencias-no-arquivo.cjs
    uma_bancada node apps/seele-app/bancada/preferencias-no-arquivo.cjs --webkit
    uma_bancada node apps/seele-app/bancada/sala-parada.cjs
    uma_bancada node apps/seele-app/bancada/sala-parada.cjs --webkit
    uma_bancada node apps/seele-app/bancada/aviso-de-versao.cjs
    uma_bancada node apps/seele-app/bancada/aviso-de-versao.cjs --webkit
    uma_bancada node apps/seele-app/bancada/modais-do-ramal.cjs
    # A moldura na página larga, e o celular e o app sem mudança (2.0.7).
    uma_bancada node apps/seele-app/bancada/moldura-so-na-larga.cjs
    uma_bancada node apps/seele-app/bancada/perfis-no-chat.cjs
    uma_bancada node apps/seele-app/bancada/personalizar-perfil.cjs
    uma_bancada node apps/seele-app/bancada/rolagem-dos-mods.cjs
    uma_bancada node apps/seele-app/bancada/gestao-dos-mods-ramal.cjs
    uma_bancada node apps/seele-app/bancada/temas-do-desktop.cjs
    # A entrada não pisca com a interface antiga ao abrir (21/12), nos dois motores.
    uma_bancada node apps/seele-app/bancada/entrada-sem-pisca.cjs
    uma_bancada node apps/seele-app/bancada/entrada-sem-pisca.cjs --webkit
    uma_bancada node apps/seele-app/bancada/camera.cjs
    uma_bancada node apps/seele-app/bancada/avisos-da-chamada.cjs
    uma_bancada node apps/seele-app/bancada/avisos-da-chamada.cjs --webkit
    uma_bancada node apps/seele-app/bancada/transmissao-que-cai.cjs
    uma_bancada node apps/seele-app/bancada/previas-de-tela.cjs
    uma_bancada node apps/seele-app/bancada/gravacao-de-tela-negada.cjs
    uma_bancada node apps/seele-app/bancada/refazer-permissao-de-tela.cjs
    uma_bancada node apps/seele-app/bancada/apoio-na-ajuda.cjs
    uma_bancada node apps/seele-app/bancada/teste-de-conexao.cjs
    uma_bancada node apps/seele-app/bancada/instalavel.cjs
    uma_bancada node apps/seele-app/bancada/conversa-longa.cjs
    uma_bancada node apps/seele-app/bancada/ficha-de-quem-esta-fora.cjs
    uma_bancada node apps/seele-app/bancada/palco-em-destaque.cjs
    uma_bancada node apps/seele-app/bancada/anexo-com-previa-aberta.cjs
    uma_bancada node apps/seele-app/bancada/visualizador-de-imagens.cjs
    uma_bancada node apps/seele-app/bancada/perfis-de-quem-esta-fora.cjs
    uma_bancada node apps/seele-app/bancada/perfil-com-gif-grande.cjs
    uma_bancada node apps/seele-app/bancada/barra-da-mensagem.cjs
    uma_bancada node apps/seele-app/bancada/canais-de-texto-ramal.cjs
    uma_bancada node apps/seele-app/bancada/camera-na-pilula.cjs
    uma_bancada node apps/seele-app/bancada/mods-na-folha-do-perfil.cjs
    uma_bancada node apps/seele-app/bancada/perfil-como-o-prototipo.cjs
    uma_bancada node apps/seele-app/bancada/redimensionar-sem-rolagem.cjs
    uma_bancada node apps/seele-app/bancada/teclado-da-chamada.cjs
    uma_bancada node apps/seele-app/bancada/celular-ramal-207.cjs
    uma_bancada node apps/seele-app/bancada/tela-cheia-nativa.cjs
    uma_bancada node apps/seele-app/bancada/tela-cheia-nativa.cjs --webkit
    uma_bancada node apps/seele-app/bancada/navegacao-estreita.cjs
    uma_bancada node apps/seele-app/bancada/notificacao-do-sistema.cjs
    uma_bancada node apps/seele-app/bancada/hotfix-0195.cjs
    uma_bancada node apps/seele-app/bancada/proporcao-tela-cheia.cjs
    uma_bancada node apps/seele-app/bancada/tela-cheia-da-propria-transmissao.cjs
    uma_bancada node apps/seele-app/bancada/faixa-do-toque.cjs
    uma_bancada node apps/seele-app/bancada/microfone-por-voz.cjs
    uma_bancada node apps/seele-app/bancada/audio-que-nao-abriu.cjs
    uma_bancada node apps/seele-app/bancada/audio-que-nao-abriu.cjs --webkit
    uma_bancada node apps/seele-app/bancada/plataformas-dos-mods.cjs
    uma_bancada node apps/seele-app/bancada/tunel-de-jogador.cjs
    uma_bancada node apps/seele-app/bancada/aceite-da-maquina.cjs
    uma_bancada node apps/seele-app/bancada/volta-depois-de-salvar-o-conjunto.cjs
    uma_bancada node apps/seele-app/bancada/visual-0174.cjs target/visual-0174
    uma_bancada node apps/seele-app/bancada/mods-nav-0174.cjs target/mods-nav-0174
    uma_bancada node apps/seele-app/bancada/visual-0174.cjs target/visual-0174-extras --extras
    uma_bancada node apps/seele-app/bancada/hospedagem-config-0174.cjs target/hospedagem-config-0174
    uma_bancada node apps/seele-app/bancada/area-util.cjs target/area-util --webkit
    uma_bancada node apps/seele-app/bancada/jornadas-do-celular.cjs --mutantes
    uma_bancada node apps/seele-app/bancada/jornadas-do-celular.cjs target/jornadas-do-celular
    uma_bancada node apps/seele-app/bancada/cargos-pela-tela.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada
    uma_bancada node apps/seele-app/bancada/cargos-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada chromium playwright
    uma_bancada node apps/seele-app/bancada/ficou-para-tras-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada chromium playwright
    uma_bancada node apps/seele-app/bancada/tres-sessoes-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada chromium playwright
    uma_bancada node apps/seele-app/bancada/vista-com-dois-servidores.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/wasm32-wasip1/release/seele_motor_web.wasm chromium playwright
    uma_bancada node apps/seele-app/bancada/portaria-no-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/wasm32-wasip1/release/seele_motor_web.wasm target/debug/portaria-da-bancada chromium playwright
    uma_bancada node apps/seele-app/bancada/senha-pelo-link-do-navegador.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/wasm32-wasip1/release/seele_motor_web.wasm chromium playwright
    uma_bancada node apps/seele-app/bancada/entrar-com-senha-e-aprovacao.cjs target/wasm32-unknown-unknown/release/seele_web.wasm target/debug/examples/servidor_da_bancada target/wasm32-wasip1/release/seele_motor_web.wasm target/debug/portaria-da-bancada chromium playwright
    uma_bancada node apps/seele-app/bancada/rtc-eco.cjs target/debug/examples/eco chromium playwright
    uma_bancada node apps/seele-app/bancada/rtc-credito.cjs target/debug/examples/eco chromium playwright
    uma_bancada node apps/seele-app/bancada/rtc-sinal.cjs target/debug/seele-encontro target/debug/examples/eco target/wasm32-unknown-unknown/release/seele_web.wasm chromium playwright
    uma_bancada node apps/seele-app/bancada/sala-pelo-codigo.cjs target/debug/seele-encontro target/debug/examples/sala_da_bancada target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/codigo-do-servidor.cjs target/debug/seele-encontro target/debug/examples/guardado_da_bancada target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada node apps/seele-app/bancada/cartao-da-conta-entra-direto.cjs target/debug/seele-encontro target/debug/examples/guardado_da_bancada target/wasm32-unknown-unknown/release/seele_web.wasm
    uma_bancada python3 tools/bancada-do-celular.py "$TEMPORARIO/bancada-do-celular"
    # A página num servidor cego (ADR 0076), com o pacote do `pacote-web` acima
    # e o `seeled` de verdade.
    cargo build --quiet --package seele-server --bin seeled ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS seeled"
    uma_bancada python3 tools/bancada-cega.py
    # O convite com a chave de um servidor cego da VPS, pelo link do navegador
    # (2.0.6): o seeled montado como a frota monta, o dono pela ponte do app e
    # a página do pacote-web acima.
    cargo build --quiet --package seele-encontro ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS seele-encontro"
    cargo build --quiet --package seele-conformance --example dono_cego_da_bancada ||
        BANCADAS_VERMELHAS="$BANCADAS_VERMELHAS dono_cego_da_bancada"
    uma_bancada python3 tools/bancada-convite-cego-da-vps.py --navegador ambos
    # A página com a conta do dono num servidor cego da VPS (19/12): a mesma
    # chave de envelope do app, e a chave do grupo chega à página.
    uma_bancada node apps/seele-app/bancada/cego-pela-conta.cjs target/debug/seeled target/debug/seele-contas target/debug/seele-encontro target/debug/examples/dono_cego_da_bancada target/pacote-web
    uma_bancada node apps/seele-app/bancada/cego-pela-conta.cjs target/debug/seeled target/debug/seele-contas target/debug/seele-encontro target/debug/examples/dono_cego_da_bancada target/pacote-web --endereco
    if [ -n "$BANCADAS_VERMELHAS" ]; then
        printf 'bancadas que reprovaram:%s\n' "$BANCADAS_VERMELHAS"
        return 1
    fi
    printf 'bancadas de navegador: as %s passaram\n' "$BANCADAS_RODADAS"
}

# O prazo vencido da etapa das bancadas: diz qual travou, pela última dita.
prazo_das_bancadas() {
    pb_travada=$(LC_ALL=C sed -n 's/^bancada: rodando //p' "$TEMPORARIO/bateria.log" | tail -n 1)
    morrer "as bancadas de navegador passaram de $PRAZO_DA_ETAPA_S segundos e foram interrompidas." \
        "A que travou: ${pb_travada:-nenhuma; a etapa travou antes de dizer a primeira}." \
        "Rode-a sozinha, a partir da raiz do repositório:" \
        "  ${pb_travada:-<bancada>}" \
        "" \
        "As últimas linhas antes de ela parar:" \
        "$(tail -n 20 "$TEMPORARIO/bateria.log")"
}

bateria() {
    if [ "${SEM_BATERIA:-nao}" = "sim" ]; then
        aviso "bateria pulada por --sem-bateria: este pacote não foi testado."
        return 0
    fi
    if [ -n "$VALIDADO_COMMIT" ]; then
        if [ "$VALIDADO_TESTES" = sim ]; then
            passo "bateria: os testes do xtask, que mudaram depois de $VALIDADO_COMMIT"
            etapa_da_bateria "os testes do xtask reprovaram." \
                "Rode «cargo test -p xtask» e leia." \
                cargo test -p xtask
        fi
        passo "bateria: validada em $VALIDADO_COMMIT, e não roda de novo"
        return 0
    fi

    passo "bateria, aqui"

    # **O codec, exigido e não suposto.**
    #
    # Metade dos testes de tela pula quando o módulo do Cisco não está por
    # perto, e pular tem a mesma cor de passar num relatório verde — foi assim
    # que o `ida_e_volta` ficou anos verde enquanto falhava, e assim que o som
    # da tela do Windows atravessou seis versões quebrado. `SEELE_EXIGE_CODEC`
    # transforma a ausência em erro, e aqui ela é obrigatória: um release não é
    # lugar de descobrir depois.
    #
    # O módulo é o que o próprio app baixa. Se não estiver aqui, abra o SEELE
    # uma vez — ele o busca sozinho — ou aponte `SEELE_OPENH264`.
    if [ -z "${SEELE_OPENH264:-}" ]; then
        for b_tentativa in "$HOME/.config/seele/libopenh264.dylib" \
            "$HOME/.config/seele/libopenh264.so"; do
            if [ -f "$b_tentativa" ]; then
                SEELE_OPENH264="$b_tentativa"
                break
            fi
        done
    fi
    if [ -z "${SEELE_OPENH264:-}" ] || [ ! -f "$SEELE_OPENH264" ]; then
        morrer "não achei o módulo de vídeo do Cisco." \
            "Abra o SEELE uma vez para ele baixá-lo, ou aponte SEELE_OPENH264."
    fi
    export SEELE_OPENH264
    export SEELE_EXIGE_CODEC=1

    # **A tela, exigida e não suposta** — pela mesma razão que o codec.
    #
    # «Fui compartilhar a tela com um amigo e ele estava escutando a própria
    # voz» (2.0.4), depois de o dono já ter pedido isso antes. Os testes que
    # provam o som da tela — inclusive `seele-core/tests/eco_da_tela.rs`, que
    # toca um tom pela saída da voz e exige que ele **não** esteja no som da
    # tela inteira — precisam de Gravação de Tela, e esta bateria roda de um
    # terminal que não a tinha: todos saíam verdes com um `PULADO` que ninguém
    # lia. Com isto, pular vira reprovação, e a mensagem diz como conceder.
    #
    # Só no Mac: é lá que a permissão existe. No Windows a mesma prova roda sem
    # permissão nenhuma.
    if [ "$(uname -s)" = Darwin ]; then
        export SEELE_EXIGE_TELA=1
    fi

    # `--all` porque a raiz é um workspace virtual, e um workspace virtual não
    # tem alvo nenhum para formatar.
    #
    # Sem ele o `cargo fmt` responde «Failed to find targets» e **sai com erro** —
    # e como a saída ia para /dev/null, o script traduzia isso para «o código não
    # está formatado» e mandava rodar um `cargo fmt` que não tinha nada para
    # fazer. Custou uma execução inteira, com o Windows já levado ao commit, para
    # descobrir que a queixa não tinha relação com o motivo.
    etapa_da_bateria "o código não está formatado." "Rode «cargo fmt»." \
        cargo fmt --manifest-path "$RAIZ/Cargo.toml" --all --check
    # **As bancadas de MOD de Node puro, que esta bateria não rodava.**
    #
    # Entre outras coisas, elas guardam que as recusas de mídia, de cartões, de
    # contribuição e do avatar chegam ao seele.log: o `cargo test` confere a
    # porta do registro, mas não enxerga quem a chama. O `release.yml` as roda no
    # `validar`, mas as versões vão para o SEELE-RELEASES por este script, por
    # fora daquele portão, e uma bancada vermelha podia sair publicada sem
    # ninguém ver (revisão do lote CI do plano 1C).
    #
    # A lista é uma só, a de `cargo xtask check-runtime`, e é a mesma que o
    # `validar` e o `ci.yml` rodam: uma bancada nova entra em
    # `xtask/src/check_runtime.rs`, e não aqui. Ela nomeia a bancada que caiu,
    # e reprova sem Node, de propósito.
    #
    # Logo depois da formatação, porque é barata: compila só o `xtask`, e as
    # bancadas, juntas, levaram menos de um segundo neste Mac quando esta etapa
    # entrou (30/09/2026). Aqui a primeira reprovação para
    # tudo, então a ordem decide quanto se espera para descobrir — inclusive a
    # falta do Node. No `validar` ela vem depois dos testes, e roda mesmo que eles
    # reprovem, porque lá uma bancada vermelha não pode pular o clippy e os testes.
    etapa_da_bateria "uma bancada de MOD reprovou, ou não há Node nesta máquina." \
        "Rode «cargo xtask check-runtime» e leia: ele diz qual bancada caiu." \
        cargo xtask check-runtime
    # **Os roteiros da casca, que esta bateria não rodava** (lote RT da F5).
    # Logo depois das bancadas de MOD, pela mesma razão: não compilam nada, e
    # os de hoje levaram 9 s neste Mac (10/10/2026).
    roteiros_da_casca
    # **Os crates do celular dentro do `.wasm`** (ADR 0057, emenda de
    # 08/10/2026), que esta bateria não rodava. O `cargo test` prova o núcleo no
    # nativo, e não o que só existe no `wasm`: os bytes-ouro da linha 1 pela
    # fronteira do `seele-web`, e o motor de MODs do `seele-motor-web` com as
    # importações fixas e o teto de memória, que no `wasm32-wasip1` só vale com
    # o `RustAllocator`. Os sete passos moram em `xtask/src/web.rs`, e são os
    # mesmos que o `validar` do `release.yml` e o job de MOD do `ci.yml` rodam.
    #
    # Precisa dos alvos `wasm32-unknown-unknown` e `wasm32-wasip1`, do Node, de
    # `curl` e de `tar`, e baixa o wasi-sdk uma vez por máquina, conferido pelo
    # SHA-256 fixado. Só há hash fixado para o Mac arm64 e o Linux x86_64: numa
    # máquina sem ele, a etapa reprova antes de começar e diz por quê, em vez de
    # compilar com um SDK que ninguém conferiu. Depois da primeira vez, leva uns
    # quinze segundos.
    etapa_da_bateria "os crates do celular reprovaram dentro do .wasm, ou falta nesta máquina um alvo wasm, o Node ou o hash fixado do wasi-sdk." \
        "Rode «cargo xtask web» e leia: ele diz o passo que caiu, ou o que falta e como resolver." \
        cargo xtask web
    bancadas_de_navegador
    # **As conferências de regra que o `validar` do `release.yml` roda, e esta
    # bateria não rodava** (m3 da revisão final do Plano 1). O `check-api` é o
    # único guarda de que todo nome, momento e evento que uma `api/vN.json`
    # promete ainda tem quem o entregue: uma v6 que promete um momento que
    # ninguém despacha passa no `cargo test` inteiro e só ele reprova (medido).
    # O `check-versao` prova que a versão chega a toda entrega, e o
    # `check-vetores` que todo vetor viaja num clone limpo, o que nenhum teste
    # alcança. O `validar` do `release.yml` roda as três; o job `regras` do
    # `ci.yml` (manual) roda o `check-api` e o `check-versao`, e não o
    # `check-vetores`. As versões saem por aqui, por fora dos dois.
    #
    # Logo depois das bancadas, pela mesma razão: compilam só o `xtask` e levam
    # segundos, e aqui a primeira reprovação para tudo.
    etapa_da_bateria "a API de MODs promete algo que o código não entrega mais." \
        "Rode «cargo xtask check-api» e leia: ele diz qual nome, momento ou evento quebrou." \
        cargo xtask check-api
    etapa_da_bateria "a versão do produto deixou de chegar a uma entrega." \
        "Rode «cargo xtask check-versao» e leia: ele diz qual entrega ficou para trás." \
        cargo xtask check-versao
    etapa_da_bateria "um vetor de teste não está versionado, e um clone limpo não o terá." \
        "Rode «cargo xtask check-vetores» e leia: ele diz qual arquivo falta." \
        cargo xtask check-vetores
    # Como no CI, -D warnings se aplica aos pacotes do workspace. RUSTFLAGS
    # também promovia os avisos de dependências externas por caminho (Tao,
    # excluído no Cargo.toml) e parava antes de verificar o aplicativo.
    # Manter a checagem padrão e cobrir também os recursos opcionais da entrega.
    etapa_da_bateria "o clippy reprovou." \
        "Rode «cargo clippy --workspace --all-targets -- -D warnings»." \
        cargo clippy --workspace --all-targets -- -D warnings
    etapa_da_bateria "o clippy reprovou com todos os recursos." \
        "Rode «cargo clippy --workspace --all-targets --all-features -- -D warnings»." \
        cargo clippy --workspace --all-targets --all-features -- -D warnings
    # Em série: a bateria de conformidade sobe servidores de verdade e disputa
    # portas consigo mesma em paralelo. Ela passa em série, e um release não é
    # lugar de conviver com instabilidade conhecida.
    etapa_da_bateria "a bateria reprovou nesta máquina." \
        "Rode «cargo test --workspace -- --test-threads=1» e leia." \
        cargo test --workspace -- --test-threads=1
    etapa_da_bateria "a regra de dependência do specs/01 foi quebrada." \
        "Rode «cargo xtask check-deps»." \
        cargo xtask check-deps
    etapa_da_bateria "uma licença nova entrou na árvore sem passar pelo deny.toml." \
        "Rode «cargo deny check licenses»." \
        cargo deny check licenses
    # **E os avisos de segurança, que esta bateria não conferia.**
    #
    # O `deny.toml` tem a seção de advisories desde sempre, com a disciplina
    # escrita nela — «no vulnerability is ignored», e a `specs/08-seguranca.md`
    # citada no cabeçalho: *«cargo deny and cargo audit in CI, failing the build
    # on a known vulnerability»*. O que faltava era alguém rodar.
    #
    # O custo dessa falta apareceu em 03/09/2026, quando alguém perguntou se o
    # SEELE é seguro: `rtrb 0.3.4` estava na árvore com uma vulnerabilidade de
    # dupla liberação (RUSTSEC-2026-0274), publicada e não notada. Não era
    # alcançável aqui — o anel só carrega `f32`, e o `Drop` dele não existe —,
    # mas ninguém sabia disso porque ninguém tinha olhado.
    #
    # Depois das licenças e não antes: uma licença nova é decisão de quem
    # publica, um aviso de segurança é notícia do mundo, e a notícia é a que
    # merece ser a última coisa que se lê.
    etapa_da_bateria "há aviso de segurança numa dependência." \
        "Rode «cargo deny check advisories» e leia." \
        cargo deny check advisories
    passo "bateria aqui: ok"

    if pedido windows; then
        passo "bateria, no Windows"
        # **Quem decide é o código de saída do cargo, e não o que apareceu na tela.**
        #
        # Duas armadilhas moram aqui, e as duas fazem uma bateria verde parecer
        # vermelha ou o contrário:
        #
        # A primeira: o cargo escreve o progresso («Compiling seele-proto») na
        # saída de **erro**, e o PowerShell transforma cada uma dessas linhas num
        # registro de erro. Com `$ErrorActionPreference = 'Stop'`, a primeira
        # delas encerra o script inteiro — os testes nunca chegavam a rodar, e a
        # queixa que sobrava era uma linha de compilação apresentada como motivo
        # da reprovação. Por isso o `Stop` saiu daqui.
        #
        # A segunda: `no_windows` junta a saída de erro à normal, então esse
        # mesmo ruído chega até aqui. Julgar por «veio texto» reprovaria todo
        # release. Por isso o Windows agora **diz o veredito**, numa linha que
        # este lado procura; sem ela, não houve resposta, e isso também é falha.
        bw_saida=$(no_windows "Set-Location '${REPO_WINDOWS}'
\$env:SEELE_OPENH264 = \"\$env:APPDATA\tech.datadev.seele\openh264.dll\"
\$env:SEELE_EXIGE_CODEC = '1'
cargo test --workspace 2>&1 | Select-String -Pattern 'test result: FAILED|^error' | Select-Object -First 5
Write-Output ('estado=' + \$LASTEXITCODE)")
        bw_estado=$(printf '%s\n' "$bw_saida" | LC_ALL=C sed -n 's/^estado=//p' | LC_ALL=C tr -d '\r')
        if [ -z "$bw_estado" ]; then
            morrer "a bateria no Windows não respondeu com um veredito." \
                "Sem ele não dá para dizer se ela passou; e um release não sai" \
                "de «provavelmente»." \
                "" \
                "O que veio de lá:" \
                "$bw_saida"
        fi
        if [ "$bw_estado" != "0" ]; then
            morrer "a bateria reprovou no Windows (cargo saiu $bw_estado):" \
                "$(printf '%s\n' "$bw_saida" | LC_ALL=C sed '/^estado=/d')"
        fi
        passo "bateria no Windows: ok"
    fi
}

# **O ponto de encontro em produção fala o ENC/2** (D-enc-2, decidido pelo dono
# em 08/10/2026; ADR 0062).
#
# Desde a 0.16 a sala pessoal se registra pelo ENC/2, e quem liga pelo código
# pergunta por ele. Com o ponto de produção num binário anterior, ninguém acha
# ninguém, e quem liga lê que o ponto não fala a versão 2. É o ADR 0047 de
# novo: dez dias de recurso morto por um binário velho na VPS, com o app certo
# do lado de cá. **A VPS vai antes do app** (spec-mestre da 0.16, §4), e este
# passo é o que impede o esquecimento.
#
# **A 0.17 pede mais (o achado P1 da ativação)**: a sala da 0.17 se registra pelo ENC/3, o navegador
# aprende o próprio endereço pelo STUN deste ponto (e de nenhum outro, D8), e chama o anfitrião por
# `https://<ponto>/sinal/1` (rtc-web.js, `urlDoSinalDoPonto`), um proxy TLS na frente do
# `seele-encontro --sinal`. Um ponto da 0.16 passa no ENC/2 e deixa as três coisas mortas: o release
# sairia verde com o navegador sem alcançar ninguém. Então o `sondar` roda com `--exige-enc3` (o
# ENC/3 de ponta a ponta numa sala efêmera — MORO3, QUEM3, CHAMA/ATENDE — e o STUN Binding em toda
# família que responde), e o sinal é conferido de fora, pelo HTTPS
# de verdade (`conferir_sinal_do_ponto`): o certificado, o 200, o CORS só da origem do web app, e a
# linha `SEELE-SINAL/1 NINGUEM` do protocolo — um 200 de outra coisa não passa.
#
# Quem pergunta é o `sondar`, de fora, falando o protocolo: `--exige-enc2`
# reprova quando alguma família que respondeu ao `ONDE` não fala o ENC/2, e
# mede o relógio do ponto, que tem de estar a menos de 300 s. Ele roda só aqui,
# na máquina de quem publica, e nenhum teste fala com o ponto de produção.
#
# **Antes de qualquer conferência com efeito**, como a das notas: o
# `limpar_entrega` apaga, e o `conferir_windows` leva o Windows a outro commit.
# A linha legada não fala o ENC/2 e não é conferida. `--sem-ponto` pula, para a
# emergência que não depende do ponto, e o corpo do release diz.
conferir_ponto_de_encontro() {
    if [ "$LINHA_LEGADA" = sim ]; then
        passo "linha legada: ela não fala o ENC/2, e o ponto de encontro não é conferido"
        return 0
    fi
    if [ "$SEM_PONTO" = sim ]; then
        aviso "ponto de encontro NÃO conferido, por --sem-ponto." \
            "Se o de produção não falar o ENC/2, ninguém acha ninguém pelo código nesta" \
            "versão. O corpo do release vai dizer isso."
        return 0
    fi
    if ! cpe_saida=$(cargo run --manifest-path "$RAIZ/Cargo.toml" -q -p seele-encontro \
        --example sondar -- --exige-enc2 --exige-enc3 "$PONTO_DO_PORTAO" 2>&1); then
        morrer "o ponto de encontro em produção ($PONTO_DO_PORTAO) não fala o ENC/2, o ENC/3 e o STUN em toda família que responde." \
            "Esta versão acha as pessoas pelo código por ele. Com o ponto velho, ninguém acha" \
            "ninguém, e quem liga lê que o ponto não fala a versão 2." \
            "" \
            "Reimplante a VPS antes (docs/ponto-de-encontro.md, «Subir o seu»)." \
            "O que o sondar disse:" \
            "$cpe_saida" \
            "" \
            "Numa emergência que não depende do ponto: --sem-ponto, e o corpo do release diz."
    fi
    printf '%s\n' "$cpe_saida" | LC_ALL=C sed 's/^/    /'
    if [ "$PONTO_DO_PORTAO" != "$PONTO_PADRAO_DO_PORTAO" ]; then
        aviso "o ponto conferido foi $PONTO_DO_PORTAO, e não o padrão ($PONTO_PADRAO_DO_PORTAO)." \
            "O app pergunta ao padrão. O corpo do release vai dizer que ele não foi conferido."
    fi
    passo "ponto de encontro ($PONTO_DO_PORTAO): fala o ENC/2, o ENC/3 e o STUN em toda família que responde"
    conferir_sinal_do_ponto
}

# O sinal do navegador, pelo caminho que a página usa: `POST https://<ponto>/sinal/1` com a origem do
# web app. `SEELE_SINAL_DO_PORTAO` troca a URL (só para o ensaio local, contra um `--sinal` no
# loopback), e o corpo do release diz que o de produção não foi conferido.
conferir_sinal_do_ponto() {
    csp_origem=$(python3 -I -c 'import re,sys
m = re.search(r"pub const ORIGEM_DO_NAVEGADOR: &str = \"([^\"]+)\";", open(sys.argv[1], encoding="utf-8").read())
print(m.group(1) if m else "")' "$RAIZ/crates/seele-proto/src/uri.rs") || csp_origem=""
    [ -n "$csp_origem" ] || morrer "sinal: não achei a ORIGEM_DO_NAVEGADOR em crates/seele-proto/src/uri.rs."
    # O sinal mora no NOME do ponto, na 443 (rtc-web.js, `urlDoSinalDoPonto`): sem a porta do UDP. Um ponto escrito como IP não tem
    # certificado que o navegador aceite, e a página não chama sinal nenhum: aqui também não há o que conferir, e isso é dito.
    csp_maquina="${PONTO_DO_PORTAO%:*}"
    case "$PONTO_DO_PORTAO" in \[*) csp_maquina="" ;; *:*:*) csp_maquina="" ;; esac
    if [ -z "${SEELE_SINAL_DO_PORTAO:-}" ] && { [ -z "$csp_maquina" ] || printf '%s' "$csp_maquina" | LC_ALL=C grep -Eq '^[0-9.]+$'; }; then
        aviso "o ponto conferido ($PONTO_DO_PORTAO) é um IP: o navegador não tem sinal por ele, e o sinal NÃO foi conferido." \
            "O corpo do release diz que o ponto conferido não é o padrão."
        return 0
    fi
    csp_url="${SEELE_SINAL_DO_PORTAO:-https://$csp_maquina/sinal/1}"
    csp_proto="=https"
    if [ -n "${SEELE_SINAL_DO_PORTAO:-}" ]; then
        csp_proto="=http,https"
        aviso "o sinal conferido foi $csp_url, e não o de produção (https://$PONTO_DO_PORTAO/sinal/1)." \
            "O corpo do release vai dizer que o sinal de produção não foi conferido."
    fi
    # O molde vai inteiro e com os `XXXXXX`, como o do TEMPORARIO lá em cima:
    # `mktemp -d -t nome` é a forma do BSD, e o `mktemp` do GNU (Linux, e o
    # `sh.exe` do Git no Windows) responde «too few X's in template» e sai com 1.
    csp_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-sinal.XXXXXX") || morrer "sinal: sem pasta temporária."
    csp_corpo=$(cargo run --manifest-path "$RAIZ/Cargo.toml" -q -p seele-encontro --example sondar -- --corpo-do-sinal) \
        || { rm -rf "$csp_dir"; morrer "sinal: o sondar não montou o corpo do POST."; }
    # Sem --location: o sinal responde ali mesmo, e um redirecionamento é um proxy errado.
    for csp_quem in "https://$csp_origem" "https://exemplo.invalid"; do
        if ! csp_out=$(curl --fail --silent --show-error --proto "$csp_proto" --max-time 20 \
            --write-out '%{http_code}' --dump-header "$csp_dir/cabecalhos" --output "$csp_dir/corpo" \
            -H "Origin: $csp_quem" -H 'Content-Type: text/plain' --data-binary "$csp_corpo" "$csp_url" 2>&1); then
            rm -rf "$csp_dir"
            morrer "sinal: $csp_url NÃO respondeu ao POST com certificado válido e 2xx: $csp_out" \
                "O navegador chama esse endereço para alcançar o anfitrião atrás de NAT (rtc-web.js)." \
                "Na VPS: o proxy TLS no nome do ponto, na 443, repassando /sinal/1 a 127.0.0.1:8385, e o" \
                "seele-encontro com --sinal 127.0.0.1:8385 (docs/ponto-de-encontro.md). Nada foi publicado."
        fi
        if [ "$csp_out" != 200 ]; then
            rm -rf "$csp_dir"
            morrer "sinal: $csp_url respondeu HTTP $csp_out ao POST, e não 200 (um redirecionamento é um proxy errado)." \
                "Nada foi publicado."
        fi
        csp_acao=$(LC_ALL=C tr -d '\r' < "$csp_dir/cabecalhos" | LC_ALL=C sed -n 's/^[Aa]ccess-[Cc]ontrol-[Aa]llow-[Oo]rigin: *//p' | tail -n 1)
        if [ "$csp_quem" = "https://$csp_origem" ] && [ "$csp_acao" != "https://$csp_origem" ]; then
            rm -rf "$csp_dir"
            morrer "sinal: $csp_url respondeu sem Access-Control-Allow-Origin: https://$csp_origem (veio «${csp_acao}»)." \
                "A página de https://$csp_origem não consegue ler a resposta. O seele-encontro tem de rodar com" \
                "--origem https://$csp_origem (o padrão da 0.17), e o proxy não pode trocar o cabeçalho. Nada foi publicado."
        fi
        if [ "$csp_quem" != "https://$csp_origem" ] && [ -n "$csp_acao" ]; then
            rm -rf "$csp_dir"
            morrer "sinal: $csp_url deixa outra origem ($csp_quem) ler a resposta (Access-Control-Allow-Origin: $csp_acao)." \
                "A resposta diz se um anfitrião está no ar e onde. Nada foi publicado."
        fi
        if ! csp_out=$(cargo run --manifest-path "$RAIZ/Cargo.toml" -q -p seele-encontro --example sondar -- \
            --resposta-do-sinal < "$csp_dir/corpo" 2>&1); then
            rm -rf "$csp_dir"
            morrer "sinal: $csp_url respondeu 2xx, mas não é o sinal do ponto: $csp_out" \
                "Um 200 de outra coisa (a SPA, um proxy que não repassa /sinal/1) não conta. Nada foi publicado."
        fi
    done
    rm -rf "$csp_dir"
    passo "sinal ($csp_url): POST responde SEELE-SINAL/1 NINGUEM, com o CORS só de https://$csp_origem"
}

# **Nada vai a público com um marcador no lugar de um dado de verdade.** A
# chave Pix do README entra pela mão do dono; enquanto o marcador estiver lá, a
# seção «Apoie» mandaria quem quer apoiar para lugar nenhum.
conferir_marcadores() {
    if grep -q 'PIX-A-PREENCHER' "${RAIZ}/README.md"; then
        morrer "o README ainda tem o marcador «PIX-A-PREENCHER» na seção «Apoie»." \
            "Troque-o pela chave Pix aleatória (ou tire a linha do Pix) e publique de novo."
    fi
}

conferir_arvore() {
    if ! git -C "$RAIZ" rev-parse --git-dir >/dev/null 2>&1; then
        morrer "«${RAIZ}» não é um repositório git." \
            "O release aponta para um commit, e sem repositório não há commit a apontar."
    fi

    # Só o que o empacotamento escreve, e não a árvore inteira.
    #
    # A conferência larga bloqueava um repositório onde havia trabalho em curso
    # em qualquer arquivo — inclusive um que o empacotamento nunca toca. Ela
    # parou o dono na primeira execução por causa de um documento de marca que
    # vive editado, e a saída que ela sugeria era `git stash` num arquivo dele.
    #
    # O motivo escrito logo abaixo é a medida certa do escopo: o que precisa
    # estar limpo é o que estes scripts reescrevem e devolvem, para que um resto
    # deixado por uma execução que morreu no meio seja distinguível do que já
    # estava aí. Fora desses caminhos, sujeira não confunde ninguém.
    sujeira=$(git -C "$RAIZ" status --porcelain -- \
        "$CONFIG_TAURI" \
        "apps/seele-app/tauri.release.conf.json" \
        "apps/seele-app/binaries" \
        "empacotar" 2>/dev/null)
    if [ -n "$sujeira" ]; then
        morrer "há trabalho não commitado no que o empacotamento escreve:" \
            "$sujeira" \
            "" \
            "Não é preciosismo. Os empacotadores gravam a versão no $CONFIG_TAURI e a" \
            "devolvem ao sair; se algo morrer no meio, a única forma de eu saber o que é" \
            "resto meu e o que é trabalho seu é ter começado do limpo nestes caminhos." \
            "O resto da árvore não me interessa: commite ou guarde só isto."
    fi

    COMMIT=$(git -C "$RAIZ" rev-parse HEAD 2>/dev/null)
    if [ -z "$COMMIT" ]; then
        morrer "não consegui ler o commit de HEAD."
    fi
    passo "o que o empacotamento escreve está limpo, em $COMMIT"
}

# **`--validado`: a bateria já passou neste código, numa rodada anterior.**
#
# Ela leva de uma a duas horas, e a terceira rodada da 0.16 (24/10) a perdeu no
# fim por um defeito do próprio script (ver `ssh_windows`), com o código já
# provado nas duas máquinas. Rodar tudo de novo para provar o que já foi
# provado é o caminho que empurra quem publica para o `--sem-bateria` — que diz,
# com razão, que a versão não foi testada.
#
# O que separa isto do `--sem-bateria` é que **a afirmação é conferida**, e não
# só declarada: o commit validado tem de estar na história do que sai, e de um
# ao outro só pode ter mudado o que não entra nos pacotes. Uma linha do produto
# depois da bateria, e a validação não vale mais. O que o script não tem como
# conferir é a bateria ter passado lá: essa é a palavra de quem publica, e o
# corpo do release diz o commit, para que ela possa ser verificada.
#
# O `publicar.sh` e os testes do `xtask` não entram nos pacotes, mas os testes
# são testes: se algum dos dois mudou, o `cargo test -p xtask` roda aqui, porque
# teste que não rodou não é teste.
fora_dos_pacotes() {
    case "$1" in
        docs/* | empacotar/notas/* | empacotar/publicar.sh | xtask/tests/*) return 0 ;;
        */*) return 1 ;;
        *.md) return 0 ;;
    esac
    return 1
}

conferir_validacao() {
    if [ -z "$VALIDADO" ]; then
        return 0
    fi
    if [ "$SEM_BATERIA" = sim ]; then
        morrer "--validado e --sem-bateria dizem o oposto sobre a mesma bateria." \
            "Um diz que ela passou; o outro, que ela não rodou. Escolha um."
    fi
    VALIDADO_COMMIT=$(git -C "$RAIZ" rev-parse --verify -q "${VALIDADO}^{commit}" 2>/dev/null)
    if [ -z "$VALIDADO_COMMIT" ]; then
        morrer "não achei o commit «${VALIDADO}» do --validado neste repositório."
    fi
    if ! git -C "$RAIZ" merge-base --is-ancestor "$VALIDADO_COMMIT" "$COMMIT" 2>/dev/null; then
        morrer "o commit validado ($VALIDADO_COMMIT) não está na história de $COMMIT." \
            "A bateria que passou lá não diz nada sobre este código." \
            "Rode a bateria: o mesmo comando, sem o --validado."
    fi
    if ! cv_mudou=$(git -C "$RAIZ" diff --name-only "$VALIDADO_COMMIT" "$COMMIT" 2>/dev/null); then
        morrer "não consegui comparar $VALIDADO_COMMIT com $COMMIT (o git diff falhou)." \
            "Sem a comparação, «validado» seria só a palavra de quem publica."
    fi
    cv_fora=""
    cv_lista=""
    while IFS= read -r cv_um; do
        [ -n "$cv_um" ] || continue
        if ! fora_dos_pacotes "$cv_um"; then
            cv_fora="$cv_fora  $cv_um
"
        fi
        case "$cv_um" in
            empacotar/publicar.sh | xtask/tests/*) VALIDADO_TESTES=sim ;;
        esac
        cv_lista="${cv_lista:+$cv_lista, }\`$cv_um\`"
    done <<EOF
$cv_mudou
EOF
    if [ -n "$cv_fora" ]; then
        morrer "de $VALIDADO_COMMIT até $COMMIT mudou o que entra nos pacotes ou o que a" \
            "bateria prova:" \
            "${cv_fora%?}" \
            "" \
            "A bateria daquele commit não cobre isto. Rode-a: o mesmo comando, sem o" \
            "--validado."
    fi
    VALIDADO_MUDOU="$cv_lista"
    if [ -z "$cv_lista" ]; then
        passo "validado: a bateria passou em $VALIDADO_COMMIT, que é este mesmo commit"
    else
        passo "validado: a bateria passou em $VALIDADO_COMMIT; dele até aqui só mudou o que não entra nos pacotes"
    fi
}

conferir_config_tauri() {
    ct_caminho="$RAIZ/$CONFIG_TAURI"
    if [ ! -f "$ct_caminho" ]; then
        morrer "não achei o $CONFIG_TAURI."
    fi
    # As duas metades do mesmo defeito, e as duas já aconteceram. Os testes de
    # `xtask/tests/empacotamento.rs` guardam o repositório; esta linha guarda
    # **este** empacotamento — começar com o arquivo já corrompido produziria um
    # instalador com «SEELE Â· Entry Plug» na barra de título.
    #
    # A conferência procurava aquele título inteiro até o ADR 0035, que o
    # encurtou para `SEELE` — ASCII puro, sem nada que o cp1252 possa corromper.
    # Procurar um título que não tem mais acento seria um guarda que não guarda,
    # então o alvo passou a ser o **sinal do defeito**: o `Â` que aparece quando
    # UTF-8 é lido como Latin-1. Vale para qualquer caractere acentuado que entre
    # neste arquivo depois, e não só para o que estava lá quando o defeito
    # apareceu.
    if ! python3 -c 'import sys
sys.exit(1 if open(sys.argv[1], "rb").read(3) == b"\xef\xbb\xbf" else 0)' "$ct_caminho"; then
        morrer "o $CONFIG_TAURI está com BOM, e o Tauri recusa o arquivo assim." \
            "A mensagem que ele dá — «expected value at line 1 column 1» — não parece" \
            "ter nada a ver com BOM nenhum."
    fi
    if grep -q 'Â' "$ct_caminho"; then
        morrer "o $CONFIG_TAURI tem o rastro de UTF-8 lido como Latin-1" \
            "(um «Â» sobrando) de algum empacotamento anterior." \
            "Desfaça a mudança nesse arquivo antes de empacotar."
    fi
    passo "$CONFIG_TAURI íntegro"
}

limpar_entrega() {
    if [ ! -d "$RAIZ/entrega" ]; then
        passo "entrega/ ainda não existe; será criada"
        return 0
    fi
    # Restos de **outra** versão, e não restos em geral: retomar um sistema que
    # falhou é o caso normal deste script, e nele os arquivos dos que deram
    # certo têm de continuar ali. O que não pode é o `.dmg` de 0.4.0 subir junto
    # com o release de 0.4.1 — o `SHA256SUMS` cobriria os dois e a página
    # ofereceria duas versões com o mesmo nome de release.
    #
    # O `.DS_Store` fica de fora: ele não é entrega de ninguém, é um arquivo que
    # o Finder escreve sozinho em toda pasta que alguém abriu. Barrar por causa
    # dele manda a pessoa «mover a entrega passada» de um arquivo que ela não
    # criou e que vai voltar sozinho na próxima vez que ela olhar a pasta.
    ce_restos=$(find "$RAIZ/entrega" -type f ! -name "*$VERSAO*" ! -name ".DS_Store" 2>/dev/null)
    if [ -z "$ce_restos" ]; then
        passo "entrega/ sem restos de outra versão"
        return 0
    fi

    # Apagados, e não movidos para o lado. Esta decisão foi revertida em
    # 2026-08-20 a pedido de quem publica: antes o script parava aqui e mandava
    # mover à mão, com o argumento de que «quem apaga entrega passada apaga a
    # entrega que ainda não foi publicada».
    #
    # O argumento continua verdadeiro, e o preço foi aceito de olho aberto:
    # parar era um passo manual em **toda** publicação, e o que se perde é
    # reconstruível a partir do commit que o gerou. O que não foi aceito é
    # apagar calado — daí o nome de cada arquivo na saída, um por linha.
    # O `--conferir` só lê: ele diz o que a publicação de verdade apagaria, e não apaga. Uma entrega pronta de outra versão,
    # ainda não publicada, não pode sumir por uma pergunta de «vale a pena começar?».
    if [ "$SO_CONFERIR" = sim ]; then
        passo "entrega/ tem restos de outra versão; a publicação de verdade os apagaria (o --conferir não apaga nada):"
        printf '%s\n' "$ce_restos" | while IFS= read -r ce_um; do
            [ -n "$ce_um" ] || continue
            printf '     seria apagado: %s\n' "${ce_um#"$RAIZ/"}"
        done
        return 0
    fi
    passo "limpando entrega/ de outra versão"
    printf '%s\n' "$ce_restos" | while IFS= read -r ce_um; do
        [ -n "$ce_um" ] || continue
        printf '     apagado: %s\n' "${ce_um#"$RAIZ/"}"
        rm -f "$ce_um"
    done
}

# **A prova do par**, antes de qualquer rede e de qualquer limpeza: duas
# variáveis não vazias não provam nada. A privada assina um arquivo de nada
# aqui mesmo, o `.sig` tem de existir, e ele tem de conferir com a pública dos
# clientes (`plugins.updater.pubkey`) pelo `minisign`. Pega a senha errada, o
# signatário que «dá certo» sem deixar `.sig` e a chave privada de outro par,
# que sem isto só apareceria na conferência do pacote do Mac, depois de uma
# hora de build, ou nunca, no Linux e no Windows: todo cliente instalado
# recusaria a atualização.
provar_par_da_chave() {
    if ! command -v minisign >/dev/null 2>&1; then
        morrer "provar que a chave privada é o par da pública dos clientes precisa do minisign." \
            "  brew install minisign" \
            "Para empacotar sem o botão de atualizar: --sem-assinatura"
    fi
    . "$RAIZ/empacotar/assinatura-do-mac.sh"
    ppc_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-prova-da-chave.XXXXXX") ||
        morrer "não consegui criar a pasta temporária da prova da chave."
    printf 'seele: prova da chave do atualizador\n' > "$ppc_dir/prova.txt"
    if ! cargo tauri signer sign "$ppc_dir/prova.txt" > "$ppc_dir/saida.txt" 2>&1 < /dev/null; then
        ppc_saida=$(head -c 400 "$ppc_dir/saida.txt")
        rm -rf "$ppc_dir"
        morrer "a chave privada do ambiente não assinou (a senha em TAURI_SIGNING_PRIVATE_KEY_PASSWORD?):" \
            "$ppc_saida" \
            "Nada foi apagado, perguntado à rede ou compilado."
    fi
    if [ ! -s "$ppc_dir/prova.txt.sig" ]; then
        rm -rf "$ppc_dir"
        morrer "«cargo tauri signer sign» terminou sem deixar o .sig da prova." \
            "Nada foi apagado, perguntado à rede ou compilado."
    fi
    if ! ppc_saida=$(conferir_sig_do_atualizador_do_mac "$ppc_dir/prova.txt" "$ppc_dir/prova.txt.sig" "$1" 2>&1); then
        rm -rf "$ppc_dir"
        morrer "a chave privada do ambiente NÃO é o par da pública dos clientes ($CONFIG_TAURI):" \
            "$ppc_saida" \
            "Um pacote assinado com ela seria recusado por todo cliente instalado." \
            "Nada foi apagado, perguntado à rede ou compilado."
    fi
    rm -rf "$ppc_dir"
}

conferir_chave() {
    ck_privada="${TAURI_SIGNING_PRIVATE_KEY:-}"
    ck_publica=$(python3 -c 'import json, sys
config = json.load(open(sys.argv[1], encoding="utf-8"))
print(config.get("plugins", {}).get("updater", {}).get("pubkey", "").strip())' \
        "$RAIZ/$CONFIG_TAURI" 2>/dev/null)

    # **`--sem-assinatura` não assina nada com a chave.** Antes ela só
    # dispensava a exigência, e a chave herdada do ambiente continuava
    # assinando o instalador e o portátil do Windows no fim e entrando no
    # contêiner do Linux: o release que promete não ter latest.json saía com
    # um. As duas metades privadas saem do ambiente deste script aqui, antes de
    # qualquer efeito, e nenhum empacotador nem o laço final as vê.
    if [ "$SEM_ASSINATURA" = sim ] &&
        { [ -n "$ck_privada" ] || [ -n "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]; }; then
        unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
        aviso "a chave privada (ou a senha dela) estava no ambiente, e --sem-assinatura a tirou dele:" \
            "nenhum pacote desta publicação é assinado com ela." \
            "Este release não terá latest.json: ninguém atualiza a partir dele."
        return 0
    fi

    if [ -n "$ck_privada" ] && [ -n "$ck_publica" ]; then
        provar_par_da_chave "$ck_publica"
        passo "as duas metades da chave do projeto: a privada assina, e a assinatura confere com a pública dos clientes"
        return 0
    fi

    if [ "$SEM_ASSINATURA" = sim ]; then
        aviso "seguindo sem assinar, por --sem-assinatura."
        aviso "Este release não terá latest.json: ninguém atualiza a partir dele."
        return 0
    fi

    # Falhar aqui, e não no fim: sem assinatura não há `latest.json`, e um
    # release sem manifesto deixa todo mundo sem atualização até o seguinte —
    # sem que quem o montou tenha como saber. Descobrir isso depois de duas
    # horas de compilação é descobrir tarde demais.
    if [ -z "$ck_publica" ]; then
        morrer "a chave **pública** não está no $CONFIG_TAURI (plugins.updater.pubkey)." \
            "docs/assinatura-e-atualizacao.md, parte 1.1, diz como colá-la lá." \
            "Para empacotar assim mesmo, e sem botão de atualizar: --sem-assinatura"
    fi
    morrer "a chave **privada** não está no ambiente. Para assinar:" \
        "  export TAURI_SIGNING_PRIVATE_KEY=\"\$(cat ~/.tauri/seele.key)\"" \
        "  export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=…" \
        "" \
        "A pública já está no repositório, então este release **deveria** atualizar." \
        "Para empacotar assim mesmo, e sem botão de atualizar: --sem-assinatura"
}

# **A escolha explícita do Mac** (decisão do Alexandre, 06/12/2026, opção B
# do preparo da assinatura oficial). Publicar o macOS pede
# `SEELE_MAC_ASSINATURA=oficial` ou `SEELE_MAC_ASSINATURA=local`, escrito assim,
# em minúsculas e sem espaço. Ausente, vazia ou qualquer outro valor para aqui,
# antes de qualquer efeito: é a primeira conferência depois da versão, antes da
# rede, do ponto de encontro, do preflight, da limpeza de `entrega/`, do SSH,
# do push e do release. Um esquecimento da variável não vira mais, calado, um
# Mac não oficial no rascunho.
#
# - `ensaio` continua não publicando, com a mesma recusa de antes;
# - sem o macOS na publicação (`--pular macos`), nada é exigido;
# - o `macos.sh` sozinho (build local) não passa por aqui: lá, sem a variável,
#   continua valendo o `local` de sempre.
#
# **E o pacote do Mac reaproveitado** (revisão 3 do Snake). Retomar com
# `--pular macos` não compila o Mac, mas o envio sobe tudo o que está em
# `entrega/`, e a limpeza guarda o que é desta versão: um DMG de uma rodada
# anterior subia sem a escolha. A regra acompanha o que vai ao release, e não
# o build pedido: Mac pedido **ou** pacote do Mac desta versão já em
# `entrega/`. Uma entrega de fato sem Mac continua dispensada.

# Os pacotes do Mac desta versão que já estão em `entrega/`, um por linha: o
# que o laço de envio subiria sem que o Mac fosse compilado nesta execução. O
# mesmo critério da limpeza (o nome tem a versão) e do envio (só o primeiro
# nível). Volta 1 quando o `find` falha: um diretório ilegível não é «sem Mac».
#
# **A lista única do que é do Mac** (revisão 4 do Snake): a decisão (aqui), a
# conferência antes do manifesto e o laço de envio perguntam a
# `e_artefato_do_mac`, e nenhum tem padrão próprio. Antes a procura tinha a
# sua lista, mais estreita que o laço de envio, e um
# `SEELE_<versão>_aarch64.app.zip` subia sem a escolha. O filtro da versão é
# o da limpeza: depois dela, o que sobra em entrega/ é o que o laço sobe.
#
# **Sem distinguir maiúsculas** (validação do Snake do candidato mínimo): um
# `SEELE_<versão>_aarch64.DMG` escapava da lista e subia sem a escolha, e no
# `oficial` sem a conferência da Developer ID. O nome é comparado em
# minúsculas, e a lista larga (`mac`, `apple`, `osx`, `.app`) pega também o que
# nenhum empacotador daqui produz: o que ela reconhece e não é um anexo
# conhecido para em `conferir_nomes_em_entrega`.
e_artefato_do_mac() {
    eam_nome=$(printf '%s' "$1" | LC_ALL=C tr '[:upper:]' '[:lower:]')
    case "$eam_nome" in
        *.dmg | *.dmg.* | *.pkg | *.pkg.* | *.mpkg | *.mpkg.* | *.app | *.app.* | *darwin* | *mac* | *apple* | *osx*) return 0 ;;
    esac
    return 1
}

# **Os anexos que um release desta versão pode levar, um por linha** — a lista
# fechada (validação do Snake do candidato mínimo). O envio subia todo arquivo
# regular de entrega/ com nome admissível numa URL: um nome desconhecido, ou
# um do Mac com a caixa trocada, ia ao release. Agora o que vai ao release é
# decidido por nome esperado, e não por exclusão. Cada nome vem de quem o
# produz e de quem o consome:
#
# - Mac (`macos.sh`, na arquitetura da máquina que compila — `aarch64` ou
#   `x86_64`): o DMG, o tar do atualizador e o `.sig` dele (que o
#   `manifesto.py` mapeia), e a CLI avulsa (`install.sh`, `homebrew.sh`). O
#   ZIP do app nenhum empacotador produz; ele está aqui porque a regra da
#   escolha do Mac aprovada pelo Alexandre o lista entre os formatos do Mac
#   (sobe só no `local`, com o aviso; o `oficial` o recusa).
# - Windows (`windows.ps1`): o instalador e o portátil, com os `.sig` que o
#   `manifesto.py` mapeia, e o zip da CLI que o `install.ps1` baixa.
# - Linux (`linux.sh`): o `.deb` e o `.sig` dele, e a CLI (`install.sh`,
#   `homebrew.sh`). O Tauri escreve o `.deb` como `SEELE_…` (as entregas da
#   2.0.x); a bancada e o teste do manifesto usam `seele_…`, e os dois servem.
#   O `linux-arm64` da CLI nenhum empacotador daqui produz, mas o `install.sh`
#   o baixa no modo servidor.
# - O `latest.json` e o `SHA256SUMS`, que o próprio envio monta.
#
# **O tar universal do CI fica de fora, de propósito** (segunda validação do
# Snake). O `release.yml` escreve `SEELE_<versão>_universal.app.tar.gz` e o
# `.sig`, e o `manifesto.py` o reconhece, mas este publicador é o caminho
# sem o GitHub Actions, e nenhum documento prevê levar a saída do CI a uma
# retomada daqui. O DMG e os pacotes de Windows e Linux do CI também têm
# outros nomes, e nenhum está na lista. Uma retomada com o conjunto universal
# para antes de qualquer efeito, dizendo o nome. Pô-lo aqui é decidir que esse
# caminho existe.
anexos_conhecidos() {
    for akn_arq in aarch64 x86_64; do
        printf '%s\n' "SEELE_${VERSAO}_${akn_arq}.dmg" \
            "SEELE_${VERSAO}_${akn_arq}-apple-darwin.app.tar.gz" \
            "SEELE_${VERSAO}_${akn_arq}-apple-darwin.app.tar.gz.sig" \
            "SEELE_${VERSAO}_${akn_arq}.app.zip"
    done
    printf '%s\n' "seele-cli-$VERSAO-macos.tar.gz" \
        "SEELE_${VERSAO}_x64-instalador.exe" "SEELE_${VERSAO}_x64-instalador.exe.sig" \
        "SEELE_${VERSAO}_x64-portatil.tar.gz" "SEELE_${VERSAO}_x64-portatil.tar.gz.sig" \
        "seele-cli-$VERSAO-windows-x86_64.zip" \
        "SEELE_${VERSAO}_amd64.deb" "SEELE_${VERSAO}_amd64.deb.sig" \
        "seele_${VERSAO}_amd64.deb" "seele_${VERSAO}_amd64.deb.sig" \
        "seele-cli-$VERSAO-linux.tar.gz" "seele-cli-$VERSAO-linux-arm64.tar.gz" \
        "SEELE_${VERSAO}_arm64.apk" \
        latest.json SHA256SUMS
}
e_anexo_conhecido() {
    anexos_conhecidos | grep -Fxq -- "$1"
}

# Os arquivos de entrega/ que não são anexo conhecido, um por linha, com a
# marca do Mac quando `e_artefato_do_mac` os reconhece. Recebe os caminhos na
# entrada.
anexos_desconhecidos() {
    while IFS= read -r adc_um; do
        [ -n "$adc_um" ] || continue
        adc_nome=$(basename "$adc_um")
        e_anexo_conhecido "$adc_nome" && continue
        if e_artefato_do_mac "$adc_nome"; then
            printf '  %s   (parece do Mac)\n' "${adc_um#"$RAIZ/"}"
        else
            printf '  %s\n' "${adc_um#"$RAIZ/"}"
        fi
    done
}

# **Em entrega/ só vale arquivo regular** (segunda validação do Snake do
# candidato mínimo). A leitura com `find -type f` não via um link simbólico, e
# o teste `[ -f ]` do envio o seguia: um link com o nome do DMG passava pela
# decisão do começo sem a escolha do Mac, e só a barreira final o recusava,
# depois do SSH e do build. Escreve, um por linha, todo link simbólico de
# entrega/ (com qualquer nome) e toda pasta ou outro tipo com a versão no nome
# ou com o nome de um anexo gerado. Pastas de teste sem a versão continuam
# ignoradas, como sempre: nada as envia.
entradas_irregulares_em_entrega() {
    # As ocultas também (terceira validação do Snake): um link de nome
    # iniciado por ponto escapava do `*`, e um de nome iniciado por dois pontos
    # escapava do `.[!.]*` (quarta).
    for eie_um in "$RAIZ"/entrega/* "$RAIZ"/entrega/.[!.]* "$RAIZ"/entrega/..?*; do
        if [ -L "$eie_um" ]; then
            printf '  %s   (link simbólico)\n' "${eie_um#"$RAIZ/"}"
            continue
        fi
        [ -e "$eie_um" ] || continue
        [ ! -f "$eie_um" ] || continue
        case "$(basename "$eie_um")" in
            *"$VERSAO"* | latest.json | SHA256SUMS) printf '  %s   (não é arquivo regular)\n' "${eie_um#"$RAIZ/"}" ;;
        esac
    done
}

# **A barreira dos nomes antes de qualquer efeito.** O que sobrevive à limpeza
# é o que tem a versão no nome, e é o que o envio subiria: cada um tem de ser
# um anexo conhecido. Um que não é para aqui, dizendo qual, antes da escolha
# do Mac, da rede, da limpeza, do SSH, do build e do GitHub. O que chega
# depois (a transferência do Windows, os builds) passa pela mesma lista antes
# do envio.
conferir_nomes_em_entrega() {
    [ -d "$RAIZ/entrega" ] || return 0
    cne_irregulares=$(entradas_irregulares_em_entrega)
    if [ -n "$cne_irregulares" ]; then
        morrer "entrega/ só aceita arquivo regular, e tem:" \
            "$cne_irregulares" \
            "Um link ou uma pasta com nome de anexo não passa pelas conferências do que sobe." \
            "Publique a partir de uma entrega/ plana, exclusiva desta rodada e sem links." \
            "Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
    if ! cne_todos=$(find "$RAIZ/entrega" -maxdepth 1 -type f -name "*$VERSAO*"); then
        morrer "não consegui listar entrega/ para conferir os nomes dos anexos." \
            "Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
    cne_alheios=$(printf '%s\n' "$cne_todos" | anexos_desconhecidos)
    [ -n "$cne_alheios" ] || return 0
    morrer "entrega/ tem arquivo de $VERSAO que não é anexo conhecido deste release:" \
        "$cne_alheios" \
        "O release leva só os nomes que os empacotadores produzem e os instaladores e o manifesto" \
        "baixam (anexos_conhecidos, em empacotar/publicar.sh). Um nome com a caixa trocada não é" \
        "o mesmo nome. Tire-o de entrega/ ou dê a ele o nome certo." \
        "Nada foi apagado, perguntado à rede, enviado ou compilado."
}

# **No `oficial`, todo `.sig` do Mac casa com um tar presente** (validação do
# Snake do candidato mínimo): um `.sig` de outra arquitetura, sem o tar dele,
# passava no inventário oficial, que só olhava a assinatura irmã do tar
# presente. E o tar é um só, e o `.sig` dele confere com a pública dos
# clientes. Recebe os caminhos dos arquivos do Mac na entrada; escreve os
# órfãos. (No `local` um `.sig` sozinho continua subindo, com o aviso de não
# oficial: é um dos formatos da matriz da escolha do Mac.)
sigs_orfaos_do_mac() {
    while IFS= read -r som_um; do
        [ -n "$som_um" ] || continue
        case "$som_um" in
            *.app.tar.gz.sig) [ -f "${som_um%.sig}" ] || printf '  entrega/%s\n' "${som_um##*/}" ;;
        esac
    done
}
# Sem argumento, em entrega/; com um, na pasta dada (a cópia aprovada).
pacotes_do_mac_em_entrega() {
    pme_pasta="${1:-$RAIZ/entrega}"
    [ -d "$pme_pasta" ] || return 0
    pme_todos=$(find "$pme_pasta" -maxdepth 1 -type f -name "*$VERSAO*") || return 1
    printf '%s\n' "$pme_todos" | while IFS= read -r pme_um; do
        [ -n "$pme_um" ] || continue
        if e_artefato_do_mac "$(basename "$pme_um")"; then printf '%s\n' "$pme_um"; fi
    done
}

# Preenche `MAC_REAPROVEITADO` (os pacotes do Mac já em `entrega/`, quando o
# Mac não foi pedido) e `MAC_A_PUBLICAR` (sim quando há Mac nesta publicação).
ver_mac_a_publicar() {
    MAC_REAPROVEITADO=""
    MAC_A_PUBLICAR=nao
    if pedido macos; then
        MAC_A_PUBLICAR=sim
        return 0
    fi
    if ! MAC_REAPROVEITADO=$(pacotes_do_mac_em_entrega); then
        morrer "não consegui listar entrega/ atrás de pacotes do Mac desta versão." \
            "Sem isso não sei se esta publicação leva um Mac. Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
    [ -z "$MAC_REAPROVEITADO" ] || MAC_A_PUBLICAR=sim
}

exigir_escolha_do_mac() {
    ver_mac_a_publicar
    [ "$MAC_A_PUBLICAR" = sim ] || return 0
    if [ -n "$MAC_REAPROVEITADO" ]; then
        eem_reaproveitado=$(printf '%s\n' "$MAC_REAPROVEITADO" | while IFS= read -r eem_um; do
            printf '  %s\n' "${eem_um#"$RAIZ/"}"
        done)
    fi
    case "${SEELE_MAC_ASSINATURA-}" in
        local | oficial) return 0 ;;
        ensaio)
            morrer "SEELE_MAC_ASSINATURA=ensaio não publica: ele assina ad-hoc, pula a notarização" \
                "e deixa os pacotes em entrega-ensaio/." \
                "Para publicar: SEELE_MAC_ASSINATURA=oficial, ou SEELE_MAC_ASSINATURA=local (não oficial)." \
                "Nada foi apagado, perguntado à rede, enviado ou compilado."
            ;;
    esac
    if [ -z "${SEELE_MAC_ASSINATURA+definida}" ]; then
        eem_estado="não está definida"
    else
        eem_estado="vale «${SEELE_MAC_ASSINATURA}», que não é modo de assinatura para publicar"
    fi
    if [ -n "$MAC_REAPROVEITADO" ]; then
        morrer "publicar o macOS pede a escolha explícita da assinatura, e SEELE_MAC_ASSINATURA $eem_estado." \
            "O Mac não foi pedido nesta execução, mas entrega/ já tem pacotes do Mac de $VERSAO," \
            "e eles subiriam com este release (pacote reaproveitado):" \
            "$eem_reaproveitado" \
            "Escolha uma das duas, exatamente assim (minúsculas, sem espaço):" \
            "  SEELE_MAC_ASSINATURA=oficial   a distribuição: o pacote reaproveitado tem de passar na" \
            "                                 conferência oficial (Developer ID do time, carimbo seguro," \
            "                                 notarização e grampo). Pede também APPLE_SIGNING_IDENTITY," \
            "                                 SEELE_MAC_TIME e SEELE_MAC_PERFIL_NOTARIZACAO." \
            "  SEELE_MAC_ASSINATURA=local     NÃO OFICIAL, de propósito: o pacote sobe como está, sem" \
            "                                 notarização; o Gatekeeper recusa o pacote baixado." \
            "Para publicar sem o macOS: tire esses arquivos de entrega/ (e use --pular macos)." \
            "Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
    morrer "publicar o macOS pede a escolha explícita da assinatura, e SEELE_MAC_ASSINATURA $eem_estado." \
        "Escolha uma das duas, exatamente assim (minúsculas, sem espaço):" \
        "  SEELE_MAC_ASSINATURA=oficial   a distribuição: Developer ID do time, hardened runtime," \
        "                                 carimbo seguro, notarização e grampo. Pede também" \
        "                                 APPLE_SIGNING_IDENTITY, SEELE_MAC_TIME e SEELE_MAC_PERFIL_NOTARIZACAO." \
        "  SEELE_MAC_ASSINATURA=local     NÃO OFICIAL, de propósito: certificado «SEELE Assinatura» ou" \
        "                                 ad-hoc, sem notarização; o Gatekeeper recusa o pacote baixado." \
        "Para publicar sem o macOS: --pular macos." \
        "Nada foi apagado, perguntado à rede, enviado ou compilado."
}

# O alvo do Mac que o `macos.sh` compilaria nesta máquina: o mesmo `host` do
# `rustc` que ele usa; sem o `rustc`, a arquitetura do `uname`.
alvo_do_mac() {
    adm_alvo=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')
    case "$adm_alvo" in
        *-apple-darwin) printf '%s\n' "$adm_alvo"; return 0 ;;
    esac
    case "$(uname -m)" in
        arm64 | aarch64) printf '%s\n' aarch64-apple-darwin ;;
        *) printf '%s\n' "$(uname -m)-apple-darwin" ;;
    esac
}

# **A decisão sobre o Mac que já está em entrega/, antes de qualquer efeito,
# também quando o Mac vai ser compilado agora** (validação do Snake do
# candidato mínimo). No `oficial` com o Mac pedido, o build substitui
# exatamente o DMG, o tar, o `.sig` e a CLI da arquitetura desta máquina;
# qualquer outro arquivo do Mac já em entrega/ (o ZIP do app, os de outra
# arquitetura, um `.sig` sem tar) a conferência oficial recusaria só depois da
# limpeza, do SSH e do build. Ele para aqui. Com o Mac pulado, o reaproveitado
# do `oficial` passa pela conferência inteira em `conferir_identidade_do_mac`,
# também antes de qualquer efeito. Os arquivos que o build produzir passam
# pela conferência de depois.
conferir_mac_ja_em_entrega() {
    [ "${MAC_A_PUBLICAR:-nao}" = sim ] || return 0
    if ! cmj_todos=$(pacotes_do_mac_em_entrega); then
        morrer "não consegui listar entrega/ atrás de pacotes do Mac desta versão." \
            "Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
    [ -n "$cmj_todos" ] || return 0
    pedido macos || return 0
    [ "${SEELE_MAC_ASSINATURA-}" = oficial ] || return 0
    cmj_alvo=$(alvo_do_mac)
    cmj_arq=${cmj_alvo%%-*}
    cmj_alheios=$(printf '%s\n' "$cmj_todos" | while IFS= read -r cmj_um; do
        [ -n "$cmj_um" ] || continue
        case "$(basename "$cmj_um")" in
            # O `(` de abertura: sem ele o bash 3.2 do macOS lê o `)` do
            # padrão como o fim do `$(…)`.
            ("SEELE_${VERSAO}_${cmj_arq}.dmg" | "SEELE_${VERSAO}_${cmj_alvo}.app.tar.gz" | "SEELE_${VERSAO}_${cmj_alvo}.app.tar.gz.sig" | "seele-cli-$VERSAO-macos.tar.gz") ;;
            (*) printf '  %s\n' "${cmj_um#"$RAIZ/"}" ;;
        esac
    done)
    if [ -n "$cmj_alheios" ]; then
        morrer "o macOS oficial vai ser compilado agora e substitui o DMG, o tar, o .sig e a CLI de $cmj_alvo;" \
            "entrega/ já tem outro arquivo do Mac, que o build não substitui e a conferência oficial recusaria:" \
            "$cmj_alheios" \
            "Tire-o de entrega/. Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
}

# **A conferência oficial do que está em `entrega/`**, a mesma no build e na
# retomada: exatamente um tar do atualizador com `.sig` que confere com a
# pública dos clientes; exatamente um DMG; o app do tar e o do DMG com
# Developer ID do time, carimbo, tíquete grampeado e aceitos pelo Gatekeeper
# (`conferir_entrega_final_do_mac`); e o `seeled` avulso da CLI com Developer
# ID do time, hardened runtime e carimbo. Morre na primeira falta, dizendo que
# nada foi ao GitHub.
#
# O tíquete do `seeled` avulso não é conferível aqui: binário solto não leva
# grampo, e o Gatekeeper (`spctl`) não avalia ferramenta de linha de comando.
# O registro da notarização dele é conferido pelo `macos.sh` na hora do envio.
#
# **A pasta lida** (quarta validação do Snake do candidato mínimo): sem
# argumento, entrega/ — a conferência de antes de qualquer efeito, quando a
# cópia aprovada ainda não existe. Com um argumento, a pasta dada: a conferência
# que aprova o envio lê a cópia aprovada (`$APROVADOS`), a mesma que o
# manifesto lê e que sobe, e não entrega/. As mensagens nomeiam entrega/, que é
# onde quem publica corrige.
conferir_mac_oficial_em_entrega() {
    cmo_pasta="${1:-$RAIZ/entrega}"
    . "$RAIZ/empacotar/assinatura-do-mac.sh"
    # Todo arquivo do Mac que subiria tem de ser um dos quatro que esta
    # conferência prova (revisão 4 do Snake): outro — um ZIP do app, por
    # exemplo — subiria ao lado do DMG oficial sem conferência nenhuma.
    if ! cmo_todos=$(pacotes_do_mac_em_entrega "$cmo_pasta"); then
        morrer "não consegui listar entrega/ atrás de pacotes do Mac." "Nada foi ao GitHub."
    fi
    cmo_alheios=$(printf '%s\n' "$cmo_todos" | while IFS= read -r cmo_um; do
        [ -n "$cmo_um" ] || continue
        case "$(basename "$cmo_um")" in
            # O `(` de abertura: sem ele o bash 3.2 do macOS lê o `)` do
            # padrão como o fim do `$(…)`.
            # Só os nomes conhecidos (`anexos_conhecidos`), e o ZIP do app não.
            (*.app.zip) printf '  entrega/%s\n' "${cmo_um##*/}" ;;
            (*) e_anexo_conhecido "$(basename "$cmo_um")" || printf '  entrega/%s\n' "${cmo_um##*/}" ;;
        esac
    done)
    if [ -n "$cmo_alheios" ]; then
        morrer "o macOS oficial confere o tar do atualizador, o .sig, o DMG e a CLI, e entrega/ tem outro arquivo do Mac:" \
            "$cmo_alheios" \
            "Ele subiria com este release sem conferência oficial. Tire-o de entrega/. Nada foi ao GitHub."
    fi
    cmo_orfaos=$(printf '%s\n' "$cmo_todos" | sigs_orfaos_do_mac)
    if [ -n "$cmo_orfaos" ]; then
        morrer "o macOS oficial confere cada .sig do atualizador com o tar dele, e entrega/ tem .sig sem tar:" \
            "$cmo_orfaos" \
            "Tire-o de entrega/. Nada foi ao GitHub."
    fi
    if ! cmo_publica=$(chave_publica_do_atualizador "$RAIZ/$CONFIG_TAURI") || [ -z "$cmo_publica" ]; then
        morrer "não consegui ler a chave pública dos clientes em $CONFIG_TAURI (plugins.updater.pubkey)." \
            "Nada foi ao GitHub."
    fi
    if ! cmo_tars=$(find "$cmo_pasta" -maxdepth 1 -type f -name "SEELE_${VERSAO}_*.app.tar.gz"); then
        morrer "não consegui listar entrega/ atrás do tar do atualizador do macOS." "Nada foi ao GitHub."
    fi
    cmo_quantos=$(printf '%s' "$cmo_tars" | grep -c . || true)
    if [ "$cmo_quantos" -ne 1 ]; then
        morrer "o macOS oficial pede exatamente um tar do atualizador em entrega/, e achei $cmo_quantos." \
            "Nada foi ao GitHub."
    fi
    if [ ! -s "$cmo_tars.sig" ]; then
        morrer "o tar do atualizador do macOS está sem o .sig: $(basename "$cmo_tars")" \
            "Sem ele não há entrada de Mac no latest.json. Nada foi ao GitHub."
    fi
    if ! conferir_sig_do_atualizador_do_mac "$cmo_tars" "$cmo_tars.sig" "$cmo_publica"; then
        morrer "o .sig do macOS não confere com a chave pública dos clientes (plugins.updater.pubkey)." \
            "Todo Mac que atualizasse recusaria o pacote. Nada foi ao GitHub."
    fi
    if ! cmo_dmgs=$(find "$cmo_pasta" -maxdepth 1 -type f -name "SEELE_${VERSAO}_*.dmg"); then
        morrer "não consegui listar entrega/ atrás do DMG do macOS." "Nada foi ao GitHub."
    fi
    if [ "$(printf '%s' "$cmo_dmgs" | grep -c . || true)" -ne 1 ]; then
        morrer "o macOS oficial pede exatamente um DMG de $VERSAO em entrega/." "Nada foi ao GitHub."
    fi
    if [ "$cmo_pasta" = "$RAIZ/entrega" ]; then
        passo "macOS oficial: conferindo o app do tar e o DMG (assinatura, tíquete, Gatekeeper)"
    else
        passo "macOS oficial: conferindo, na cópia aprovada que sobe, o app do tar e o DMG (assinatura, tíquete, Gatekeeper)"
    fi
    if ! conferir_entrega_final_do_mac "$cmo_tars" "$cmo_dmgs" "${IDENTIDADE_OFICIAL_SHA1:--}"; then
        morrer "o tar ou o DMG do macOS em entrega/ não passou na conferência oficial." \
            "Nada foi ao GitHub."
    fi
    cmo_cli="$cmo_pasta/seele-cli-$VERSAO-macos.tar.gz"
    if [ ! -f "$cmo_cli" ]; then
        morrer "o macOS oficial pede a CLI avulsa em entrega/, e não há $(basename "$cmo_cli")." \
            "Nada foi ao GitHub."
    fi
    if ! cmo_lista=$(tar -tzf "$cmo_cli") || [ "$cmo_lista" != seeled ]; then
        morrer "$(basename "$cmo_cli") não é o tar de um seeled só (o tar falhou, ou traz outra coisa)." \
            "Nada foi ao GitHub."
    fi
    cmo_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-cli-do-mac.XXXXXX") ||
        morrer "não consegui criar a pasta temporária da conferência da CLI do macOS."
    if ! tar -xzf "$cmo_cli" -C "$cmo_dir" ||
        ! conferir_codigo_oficial_do_mac "$cmo_dir/seeled" "${SEELE_MAC_TIME:-}" sim; then
        rm -rf "$cmo_dir"
        morrer "o seeled avulso de $(basename "$cmo_cli") não passou na conferência oficial" \
            "(Developer ID do time, hardened runtime e carimbo). Nada foi ao GitHub."
    fi
    rm -rf "$cmo_dir"
}

# Com que identidade o `.app` do macOS vai sair, dito **antes** de compilar.
#
# Sem o certificado «SEELE Assinatura» no chaveiro (nem `APPLE_SIGNING_IDENTITY`),
# o pacote sai ad-hoc, e depois desta atualização quem usa o Mac refaz a
# permissão de gravar a tela (relato do dono em 05/12/2026). Não reprova: o
# pacote funciona, e o app oferece «Refazer a permissão» ao abrir. Mas o AVISO
# vem aqui, em negrito, onde ainda dá para parar e rodar o script do
# certificado. Uma `APPLE_SIGNING_IDENTITY` que não existe reprova: quem a pôs
# pediu aquela. `empacotar/assinatura-do-mac.sh` diz o resto.
#
# Com um pacote do Mac reaproveitado (revisão 3 do Snake): no `oficial`, a
# identidade e o time são conferidos como num build, e o pacote que já está em
# `entrega/` passa **agora** pela conferência oficial inteira
# (`conferir_mac_oficial_em_entrega`), antes de qualquer rede e de qualquer
# limpeza — a variável sozinha não basta. Não há envio à Apple numa retomada,
# então a credencial de notarização não é perguntada. No `local`, o aviso de
# não oficial, e o pacote sobe como está.
conferir_identidade_do_mac() {
    [ "${MAC_A_PUBLICAR:-nao}" = sim ] || return 0
    . "$RAIZ/empacotar/assinatura-do-mac.sh"
    if ! cim_modo=$(modo_da_assinatura_do_mac); then
        morrer "SEELE_MAC_ASSINATURA=«${SEELE_MAC_ASSINATURA:-}» não é modo de assinatura." \
            "Aceito para publicar: oficial, ou local (não oficial)."
    fi
    case "$cim_modo" in
        ensaio)
            morrer "SEELE_MAC_ASSINATURA=ensaio não publica: ele assina ad-hoc, pula a notarização" \
                "e deixa os pacotes em entrega-ensaio/." \
                "Para publicar: SEELE_MAC_ASSINATURA=oficial, ou SEELE_MAC_ASSINATURA=local (não oficial)."
            ;;
        oficial)
            # Falha fechado, e antes de qualquer efeito: a identidade, o time,
            # as ferramentas da conferência do par tar/.sig — tudo local —, e
            # só então a credencial de notarização, que é a primeira (e só
            # leitura) conversa com a Apple.
            if [ "$SEM_ASSINATURA" = sim ]; then
                morrer "o macOS oficial não sai com --sem-assinatura: o tar do atualizador tem de" \
                    "ser assinado com a chave que os clientes já têm, depois do grampo."
            fi
            if ! exigir_assinatura_oficial_local_do_mac; then
                morrer "o fluxo oficial do macOS parou antes de qualquer efeito (o que falta está logo acima)." \
                    "Nada foi apagado, perguntado à rede, compilado, assinado ou enviado."
            fi
            if ! command -v minisign >/dev/null 2>&1; then
                morrer "o fluxo oficial confere o .sig do atualizador com o minisign, e ele não está no PATH." \
                    "  brew install minisign"
            fi
            if [ -n "${MAC_REAPROVEITADO:-}" ]; then
                passo "macOS OFICIAL reaproveitado: o pacote de entrega/ passa pela conferência oficial antes de tudo"
                conferir_mac_oficial_em_entrega
                MAC_OFICIAL=sim
                passo "macOS OFICIAL reaproveitado: Developer ID «${IDENTIDADE_OFICIAL_NOME}», time ${SEELE_MAC_TIME}; tar, DMG e CLI conferidos"
                return 0
            fi
            if ! provar_credencial_de_notarizacao_do_mac; then
                morrer "o fluxo oficial do macOS parou antes de qualquer efeito (o que falta está logo acima)." \
                    "Nada foi apagado, compilado, assinado ou enviado."
            fi
            MAC_OFICIAL=sim
            passo "macOS OFICIAL: Developer ID «${IDENTIDADE_OFICIAL_NOME}», time ${SEELE_MAC_TIME}, notarização pelo perfil «${SEELE_MAC_PERFIL_NOTARIZACAO}»"
            return 0
            ;;
    esac
    aviso "macOS NÃO OFICIAL (SEELE_MAC_ASSINATURA=local): sem Developer ID e sem notarização," \
        "o Gatekeeper recusa o pacote baixado. A distribuição é SEELE_MAC_ASSINATURA=oficial."
    if [ -n "${MAC_REAPROVEITADO:-}" ]; then
        aviso "macOS reaproveitado de entrega/, sem compilar, e NÃO OFICIAL: sobe como está:" \
            "$(printf '%s\n' "$MAC_REAPROVEITADO" | while IFS= read -r cim_um; do printf '  %s\n' "${cim_um#"$RAIZ/"}"; done)"
        return 0
    fi
    if ! cim_identidade=$(escolher_identidade_do_mac); then
        morrer "APPLE_SIGNING_IDENTITY=«${APPLE_SIGNING_IDENTITY}» não está em nenhum chaveiro desta máquina." \
            "Confira com: security find-identity -p codesigning" \
            "Ou tire a variável: sem ela vale «${IDENTIDADE_DO_MAC_PADRAO}», ou ad-hoc sem ele."
    fi
    if [ "$cim_identidade" = "-" ]; then
        MAC_AD_HOC=sim
        aviso_ad_hoc_do_mac
    else
        passo "macOS: o .app será assinado com «${cim_identidade}» (a permissão de gravar a tela atravessa as versões)"
    fi
}

conferir_docker() {
    pedido linux || return 0
    if ! command -v docker >/dev/null 2>&1; then
        morrer "o pacote do Linux precisa do Docker e ele não está no PATH." \
            "Ou instale-o, ou rode com --pular linux."
    fi
    if ! docker info >/dev/null 2>&1; then
        morrer "o Docker está instalado e não responde — o daemon não está no ar." \
            "Abra o Docker Desktop e espere ele ficar verde, ou rode com --pular linux." \
            "Saber disto agora custa um segundo; saber daqui a uma hora custa a hora."
    fi
    passo "Docker responde"
}

# **A chave só vai a um Docker desta máquina.** O `linux.sh` põe a chave do
# atualizador e a senha dela dentro do contêiner, e com um `DOCKER_HOST` ou um
# contexto herdados que apontem para outra máquina, o `docker run` as entregaria
# a um daemon que ninguém aprovou. O `linux.sh` recusa isso também, mas só
# depois da bateria, do Windows e da limpeza: aqui a recusa vem antes da rede e
# de qualquer efeito. A regra mora em `empacotar/docker-local.sh` e só lê a
# configuração local (o ambiente e o `docker context inspect`).
conferir_destino_do_docker() {
    pedido linux || return 0
    if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]; then
        return 0
    fi
    # Sem o docker no PATH, quem diz é o `conferir_docker`, com o conserto.
    command -v docker >/dev/null 2>&1 || return 0
    . "$RAIZ/empacotar/docker-local.sh"
    if ! exigir_docker_local_para_a_chave; then
        morrer "o Linux não é empacotado com a chave num Docker de outra máquina." \
            "Para seguir sem o Linux: --pular linux. Sem a chave em lugar nenhum: --sem-assinatura." \
            "Nada foi apagado, perguntado à rede, enviado ou compilado."
    fi
    passo "Docker local ($DOCKER_DESTINO): a chave do atualizador não sai desta máquina"
}

# **O `.apk` do Android, quando ele está em entrega/.** Nenhum empacotador
# daqui o produz: quem publica o gera com `gerar-apk-release.sh` num worktree
# limpo do commit da publicação e o copia para
# `entrega/SEELE_<versão>_arm64.apk`. Daí em diante ele é um anexo como os
# outros (o inventário, o `SHA256SUMS` e o envio), fora do latest.json.
#
# Só o de produção sobe: assinado pela chave definitiva, com o pacote, a
# versão e o versionCode desta publicação (`empacotar/apk-do-android.sh`).
# Conferido três vezes: no começo, antes de qualquer efeito; antes de montar o
# corpo do release, que traz o certificado; e na cópia aprovada, que é o que
# sobe. Sem `.apk`, nada é exigido.
#
#   conferir_android <pasta> <o que não aconteceu, para a recusa>
conferir_android() {
    APK_CERTIFICADO_SHA256=""
    can_apk="$1/SEELE_${VERSAO}_arm64.apk"
    [ -e "$can_apk" ] || [ -L "$can_apk" ] || return 0
    . "$RAIZ/empacotar/apk-do-android.sh"
    if ! conferir_apk_do_android "$can_apk" "$VERSAO"; then
        morrer "o .apk do Android em entrega/ não é o de produção de v$VERSAO (logo acima)." \
            "Ele não sobe assim. Tire-o de entrega/ para publicar sem o Android." \
            "$2"
    fi
    passo "Android: SEELE_${VERSAO}_arm64.apk é $PACOTE_DO_ANDROID $VERSAO, assinado pela chave definitiva (certificado SHA-256 $APK_CERTIFICADO_SHA256)"
}

conferir_windows() {
    pedido windows || return 0

    if [ -z "$WINDOWS" ]; then
        morrer "não sei onde fica o Windows." \
            "  export SEELE_WINDOWS_SSH=usuário@máquina    (ou --windows)" \
            "docs/windows.md, seção 7, liga o OpenSSH Server lá e mostra como conferir." \
            "Sem Windows não há instalador de Windows: para seguir sem ele, --pular windows."
    fi
    case "$REPO_WINDOWS" in
        *"'"*)
            morrer "o caminho do repositório no Windows tem uma aspa simples, e eu mando" \
                "o caminho dentro de uma string do PowerShell. Mova o repositório para um" \
                "caminho sem aspas."
            ;;
    esac

    passo "alcançando $WINDOWS por SSH"
    cw_resposta=$(no_windows "\$ErrorActionPreference = 'SilentlyContinue'
if (-not (Test-Path '$REPO_WINDOWS')) { Write-Output 'repositorio=ausente'; exit 0 }
Set-Location '$REPO_WINDOWS'
Write-Output 'repositorio=presente'
if (Test-Path 'empacotar\\windows.ps1') { Write-Output 'script=presente' } else { Write-Output 'script=ausente' }
if (Get-Command git) { Write-Output 'git=presente' } else { Write-Output 'git=ausente' }
if (Get-Command cargo) { Write-Output 'cargo=presente' } else { Write-Output 'cargo=ausente' }
Write-Output ('head=' + (git rev-parse HEAD))
# O arquivo que o windows.ps1 grava e devolve ao sair: uma rodada que morreu
# no meio o deixa editado, e essa é a sujeira que é nossa para desfazer.
if (git status --porcelain -- '$CONFIG_TAURI') { git checkout -- '$CONFIG_TAURI'; Write-Output 'restaurei=sim' } else { Write-Output 'restaurei=nao' }
# Depois de restaurar o que era nosso, o que sobrar é trabalho de quem está
# naquela máquina — e apagar trabalho de alguém sem perguntar é o único
# movimento daqui que não dá para desfazer.
if (git status --porcelain) { Write-Output 'sujo=sim' } else { Write-Output 'sujo=nao' }
\$restos = @(Get-ChildItem 'entrega' -File -ErrorAction SilentlyContinue | Where-Object { \$_.Name -notlike '*$VERSAO*' })
foreach (\$r in \$restos) { Write-Output ('apaguei=' + \$r.Name); Remove-Item \$r.FullName -Force }
Write-Output ('restos=' + \$restos.Count)")

    case "$cw_resposta" in
        *repositorio=*) ;;
        *)
            morrer "não consegui rodar nada em $WINDOWS." \
                "O que veio de lá:" \
                "$cw_resposta" \
                "" \
                "Os suspeitos, em ordem:" \
                "  1. o OpenSSH Server não está ligado lá — docs/windows.md, seção 7;" \
                "  2. a sua chave não está no authorized_keys **certo**: contas de" \
                "     administrador usam C:\\ProgramData\\ssh\\administrators_authorized_keys," \
                "     e não a pasta do usuário. É a pegadinha mais comum;" \
                "  3. o firewall de lá não deixa entrar na porta 22;" \
                "  4. o powershell.exe não está no PATH do serviço." \
                "" \
                "Confira à mão com:  ssh $WINDOWS powershell -Command \"echo ok\""
            ;;
    esac
    case "$cw_resposta" in
        *repositorio=ausente*)
            morrer "em $WINDOWS não há repositório em «${REPO_WINDOWS}»." \
                "Clone-o lá, ou aponte para onde ele está:" \
                "  --repo-windows 'D:\\caminho\\SEELE'"
            ;;
    esac
    case "$cw_resposta" in
        *script=ausente*)
            morrer "o repositório de lá não tem empacotar\\windows.ps1." \
                "Ele está velho demais: atualize-o antes."
            ;;
    esac
    case "$cw_resposta" in
        *git=ausente*)
            morrer "não há git no PATH de $WINDOWS." \
                "docs/windows.md, seção 1.4, instala-o."
            ;;
    esac
    case "$cw_resposta" in
        *cargo=ausente*)
            morrer "não há cargo no PATH de $WINDOWS." \
                "docs/windows.md, seção 1.2, instala o Rust com o alvo MSVC." \
                "Ele precisa estar no PATH **do serviço de SSH**, e não só no do seu" \
                "terminal: instale como o usuário que atende o SSH, ou reinicie a máquina" \
                "depois de instalar."
            ;;
    esac
    case "$cw_resposta" in
        *restaurei=sim*)
            passo "em $WINDOWS: $CONFIG_TAURI restaurado (resto de uma rodada interrompida)"
            ;;
    esac
    case "$cw_resposta" in
        *sujo=sim*)
            # Já restauramos o que era nosso, então isto é trabalho de quem está
            # naquela máquina.
            #
            # Antes isto matava o release, e o argumento escrito era: um
            # `reset --hard` apagaria sem volta, e um `stash` deixaria sedimento
            # que ninguém limpa. A primeira metade continua valendo e é por isso
            # que não há `reset` aqui. A segunda caiu na prática: parar custava
            # uma viagem até a outra máquina **depois** de o SSH já estar de pé,
            # e a árvore de lá chega suja quase sempre, porque o próprio
            # empacotamento regenera arquivos nela.
            #
            # E há um motivo que o argumento antigo não via: uma árvore suja no
            # commit certo **compila diferente do commit**. O release deixaria
            # de sair do código que a tag aponta, e isso é pior que o sedimento.
            #
            # O sedimento é tratado, e não ignorado: o stash leva o número do
            # release no nome, e a contagem da pilha é impressa. Uma pilha que
            # cresce aparece na tela em vez de crescer calada.
            #
            # Só o rastreado, e isso é o **padrão** de `git stash push`: sem
            # `-u` ele não toca em arquivo não rastreado. É o que se quer —
            # aquele arquivo não impede `checkout` nem muda o que compila, e
            # arrastá-lo tiraria da outra máquina coisa que ninguém pediu para
            # guardar.
            #
            # Houve aqui um `--untracked-files=no`, escrito por simetria com o
            # `git status` da linha de baixo. **Aquela bandeira não existe** em
            # `git stash push`, e o git respondia com o texto de uso — o stash
            # não acontecia e o `checkout` seguinte falhava. Encontrado rodando
            # de verdade contra a máquina Windows, e não por leitura.
            passo "há trabalho não commitado em $WINDOWS; guardando num stash"
            cw_guarda=$(no_windows "\$ErrorActionPreference = 'Stop'
Set-Location '$REPO_WINDOWS'
git stash push --quiet --message 'seele: antes do release $VERSAO'
Write-Output ('sobrou=' + (git status --porcelain --untracked-files=no).Length)
Write-Output ('pilha=' + (git stash list | Measure-Object).Count)")
            case "$cw_guarda" in
                *sobrou=0*|*sobrou=*[!0-9]*) ;;
                *)
                    morrer "não consegui guardar o trabalho solto em $WINDOWS." \
                        "Não vou compilar um release a partir de uma árvore que não é o commit." \
                        "Rode lá:  git -C '$REPO_WINDOWS' status" \
                        "" \
                        "O que veio de lá:" \
                        "$cw_guarda"
                    ;;
            esac
            # `LC_ALL=C` porque o que vem do Windows não é UTF-8.
            #
            # O PowerShell manda bytes que não formam texto válido nesta locale, e
            # o `sed` do BSD **aborta a linha inteira** ao topar com um deles —
            # «RE error: illegal byte sequence», na saída de erro, enquanto o
            # script segue como se nada fosse. Nos dois primeiros é ruído; no
            # `head=` é a decisão de saber se o Windows está no commit deste
            # release, e um `cw_head` vazio por sed abortado é indistinguível de
            # um Windows no commit errado.
            #
            # Sob C não há sequência ilegal: byte é byte, e é tudo o que se
            # precisa para achar um prefixo ASCII.
            printf '%s\n' "$cw_guarda" | LC_ALL=C sed -n 's/^pilha=/     stashes em '"$WINDOWS"' agora: /p' | LC_ALL=C tr -d '\r'
            printf '     recupere lá com:  git stash list  e  git stash pop\n'
            ;;
    esac
    printf '%s\n' "$cw_resposta" | LC_ALL=C sed -n 's/^apaguei=/     apagado em '"$WINDOWS"': /p' | LC_ALL=C tr -d '\r'
    case "$cw_resposta" in
        *restos=0*) ;;
        *restos=*)
            passo "entrega\\ de $WINDOWS limpo de outra versão"
            ;;
    esac

    cw_head=$(printf '%s\n' "$cw_resposta" | LC_ALL=C sed -n 's/^head=//p' | LC_ALL=C tr -d '\r')
    if [ "$cw_head" != "$COMMIT" ]; then
        # O Windows tem de estar no **mesmo commit**, e não na ponta do ramo: um
        # release cujos três pacotes vêm de códigos diferentes é três releases
        # com o mesmo número.
        #
        # É por isso que não é um `git pull` do outro lado. `pull` traz a ponta
        # do ramo remoto, que só coincide com este `HEAD` por sorte — e, se este
        # commit ainda não saiu daqui, ele **não existe no remoto** e nenhum
        # `pull` o alcança. Daí a ordem ser: garantir que ele está lá, depois
        # mandar buscar exatamente ele.
        if ! git -C "$RAIZ" ls-remote --exit-code origin "$COMMIT" >/dev/null 2>&1; then
            passo "empurrando $COMMIT para o origin (o Windows não alcança o que não saiu daqui)"
            if ! git -C "$RAIZ" push origin HEAD >/dev/null 2>&1; then
                morrer "não consegui empurrar $COMMIT para o origin." \
                    "O Windows busca o commit pelo remoto, e ele não está lá." \
                    "Rode:  git -C '$RAIZ' push origin HEAD"
            fi
        fi

        passo "levando $WINDOWS ao commit $COMMIT"
        # Sem stash aqui: a árvore já foi limpa acima, no `sujo=sim`, e um
        # segundo `stash` neste ponto nunca teria o que guardar. Código que não
        # dá para observar rodando é código que ninguém percebe quando quebra.
        cw_troca=$(no_windows "\$ErrorActionPreference = 'Stop'
Set-Location '$REPO_WINDOWS'
git fetch --all --quiet
git checkout --quiet $COMMIT
Write-Output ('head=' + (git rev-parse HEAD))")
        cw_head=$(printf '%s\n' "$cw_troca" | LC_ALL=C sed -n 's/^head=//p' | LC_ALL=C tr -d '\r')
        if [ "$cw_head" != "$COMMIT" ]; then
            morrer "não consegui levar $WINDOWS ao commit deste release." \
                "  aqui: $COMMIT" \
                "  lá:   ${cw_head:-desconhecido}" \
                "" \
                "O que veio de lá:" \
                "$cw_troca"
        fi
    fi
    passo "Windows pronto, no mesmo commit"
}

# ------------------------------------------------------------ o GitHub

# Uma chamada à API. Deixa o corpo em `$CORPO_API` e o código em `$CODIGO_HTTP`.
#
# O corpo vai para arquivo, e não para a saída padrão, por um motivo de shell e
# não de gosto: `x=$(chamar_api …)` roda a função numa subshell, e a atribuição
# de `$CODIGO_HTTP` lá dentro morre com ela. Quem lesse o corpo assim ficaria
# com o código da chamada **anterior** — e o erro seria «funcionou» quando não
# funcionou.
#
# O token entra por `--config -`, e não por `-H`: em `ps` a linha de comando do
# `curl` é pública, e um token nela é um token vazado para quem quer que
# compartilhe a máquina.
chamar_api() {
    ca_metodo="$1"
    ca_url="$2"
    ca_corpo="${3:-}"

    if [ -n "$ca_corpo" ]; then
        ca_bruto=$(printf 'header = "Authorization: Bearer %s"\n' "$TOKEN" | curl --config - \
            -sS -X "$ca_metodo" \
            -H 'Accept: application/vnd.github+json' \
            -H 'X-GitHub-Api-Version: 2022-11-28' \
            -H 'Content-Type: application/json' \
            --data-binary "@$ca_corpo" \
            -w '\n%{http_code}' "$ca_url" 2>&1)
    else
        ca_bruto=$(printf 'header = "Authorization: Bearer %s"\n' "$TOKEN" | curl --config - \
            -sS -X "$ca_metodo" \
            -H 'Accept: application/vnd.github+json' \
            -H 'X-GitHub-Api-Version: 2022-11-28' \
            -w '\n%{http_code}' "$ca_url" 2>&1)
    fi

    CODIGO_HTTP=$(printf '%s\n' "$ca_bruto" | tail -n 1)
    printf '%s\n' "$ca_bruto" | sed '$d' > "$CORPO_API"
}

# Lista os rascunhos que já subiram inteiros, para uma mensagem de falha.
#
# Quando a segunda casa falha, a primeira ficou de pé — e um rascunho não avisa
# ninguém de que existe. Dizer onde ele está é a diferença entre limpá-lo e
# descobri-lo meses depois, ao lado de um release publicado com o mesmo número.
rascunhos_ate_agora() {
    if [ -z "$1" ]; then
        printf '%s' ""
        return
    fi
    printf '\n%s\n' "Estes rascunhos ficaram inteiros e ninguém os apagou:"
    printf '%s' "$1" | while IFS='	' read -r ra_repo ra_url; do
        [ -n "$ra_repo" ] || continue
        printf '  %s: %s\n' "$ra_repo" "$ra_url"
    done
}

# Acha o release desta tag num repositório, e diz em que estado ele está.
#
# Rascunho **não** cria tag, então `releases/tags/<tag>` não o encontra: é
# preciso listar. É a única coisa que este script faz diferente do `release.yml`,
# onde o `gh release view` esconde essa distinção.
#
# Responde em três variáveis porque `sh` não devolve mais que um número, e
# porque quem chama precisa dos três: o id para apagar, o estado para decidir, a
# URL para dizer onde está o que impede.
procurar_release() {
    pr_repo="$1"
    RELEASE_ID=""
    RELEASE_ESTADO=""
    RELEASE_URL=""

    chamar_api GET "$API/repos/$pr_repo/releases?per_page=100"
    if [ "$CODIGO_HTTP" != "200" ]; then
        morrer "não consegui listar os releases de $pr_repo (HTTP $CODIGO_HTTP)." \
            "$(head -c 500 "$CORPO_API")"
    fi
    pr_achado=$(python3 -c 'import json, sys
alvo = sys.argv[2]
for release in json.load(open(sys.argv[1], encoding="utf-8")):
    if release.get("tag_name") == alvo:
        print(release["id"])
        print("rascunho" if release.get("draft") else "publicado")
        print(release.get("html_url", ""))
        break' "$CORPO_API" "v$VERSAO" 2>/dev/null)

    RELEASE_ID=$(printf '%s\n' "$pr_achado" | sed -n 1p)
    RELEASE_ESTADO=$(printf '%s\n' "$pr_achado" | sed -n 2p)
    RELEASE_URL=$(printf '%s\n' "$pr_achado" | sed -n 3p)
}

conferir_github() {
    if [ -z "$TOKEN" ]; then
        morrer "não há token para falar com o GitHub." \
            "  export SEELE_GITHUB_TOKEN=…" \
            "" \
            "Um token fino («fine-grained») com **Contents: Read and write** neste" \
            "repositório basta; um clássico precisa do escopo «repo»." \
            "github.com/settings/tokens"
    fi

    passo "conferindo o token no GitHub"
    chamar_api GET "$API/user"
    if [ "$CODIGO_HTTP" != "200" ]; then
        morrer "o GitHub não aceitou o token (HTTP $CODIGO_HTTP)." \
            "$(head -c 500 "$CORPO_API")" \
            "" \
            "Se for «Bad credentials», ele expirou ou foi revogado."
    fi
    cg_quem=$(python3 -c 'import json, sys
print(json.load(open(sys.argv[1], encoding="utf-8")).get("login", "?"))' "$CORPO_API" 2>/dev/null)

    # Cada casa, e todas antes de compilar.
    #
    # A conferência inteira existe para custar segundos: descobrir na hora de
    # subir que o token não escreve na segunda casa custaria o build inteiro, e
    # deixaria o release **meio publicado** — uma casa com a versão nova, a outra
    # sem. Enquanto a migração durar, meio publicado é pior que não publicado:
    # parte de quem usa recebe a atualização e parte não, e ninguém dos dois
    # lados sabe em qual metade está.
    for cg_repo in $REPOS; do
        chamar_api GET "$API/repos/$cg_repo"
        if [ "$CODIGO_HTTP" != "200" ]; then
            morrer "não consegui ler $cg_repo (HTTP $CODIGO_HTTP)." \
                "$(head -c 500 "$CORPO_API")"
        fi
        if ! python3 -c 'import json, sys
dados = json.load(open(sys.argv[1], encoding="utf-8"))
sys.exit(0 if dados.get("permissions", {}).get("push") else 1)' "$CORPO_API" 2>/dev/null; then
            morrer "o token de «${cg_quem}» enxerga $cg_repo mas não pode escrever nele." \
                "Criar release é escrita. Dê-lhe **Contents: Read and write**."
        fi
        passo "token de $cg_quem, com escrita em $cg_repo"
    done

    # O commit tem de existir lá.
    #
    # O rascunho nasce apontando para ele, e é ele que vira a tag na hora de
    # publicar. Um rascunho apontando para um commit que o GitHub não conhece é
    # um release que ninguém consegue rastrear.
    # No repositório do **código**, que é onde o commit vive. O release sai no
    # das versões, e a tag dele lá não tem como apontar para um commit que
    # aquele repositório nunca viu.
    chamar_api GET "$API/repos/$REPO_CODIGO/commits/$COMMIT"
    if [ "$CODIGO_HTTP" != "200" ]; then
        morrer "o commit $COMMIT não está em $REPO_CODIGO (HTTP $CODIGO_HTTP)." \
            "É dele que este release sai, e é a procedência do que vai no pacote." \
            "Empurre-o antes:  git push"
    fi
    passo "o commit está no repositório do código"

    for cg_repo in $REPOS; do
        procurar_release "$cg_repo"
        if [ "$RELEASE_ESTADO" = publicado ]; then
            # A mesma regra do release.yml, e a mesma razão: rascunho se
            # substitui sem cerimônia, publicado é decisão que uma pessoa tomou.
            morrer "já existe um release **publicado** em v$VERSAO, e eu não o apago." \
                "  $RELEASE_URL" \
                "" \
                "Publique noutra versão, ou remova-o à mão se a intenção é mesmo substituí-lo."
        fi
        if [ "$RELEASE_ESTADO" = rascunho ]; then
            aviso "já há um rascunho em v$VERSAO em $cg_repo; será substituído no fim."
        fi
        passo "v$VERSAO livre no Releases de $cg_repo"
    done
}

# Passa os assuntos que o `git log` já devolveu a `notas_das_mudancas`.
#
# Lidos antes, e não num pipe, para que o status do git possa ser testado. O
# `$(…)` tira a quebra do fim, e o `read` da outra ponta descarta uma última
# linha que não a tenha: por isso o `printf` com `\n`, e só quando há o que ler.
# Uma faixa sem commits é entrada vazia, e não uma linha vazia, que contaria
# como um assunto sem classe.
resumir_assuntos() {
    {
        if [ -n "$1" ]; then
            printf '%s\n' "$1"
        fi
    } | notas_das_mudancas
}

# A faixa desta versão: da tag publicada antes dela até o HEAD.
#
# Define `ANTERIOR` e `FAIXA`. É só `git tag` e uma comparação de versões, sem
# rede e sem compilar, e por isso as conferências podem pedi-la — e o corpo do
# release, no fim, a pede de novo em vez de depender de elas terem rodado.
#
# **Volta 1, com `ANTERIOR` e `FAIXA` vazias, quando o `git tag` falha.** A lista
# de tags era lida numa substituição de comando e passada a `tag_anterior` por um
# pipe: o status do git se perdia, e um git que não leu as tags era contado como
# «não há versão anterior», que é a primeira publicação. Quem chama decide o que
# fazer com a falha.
faixa_da_versao() {
    ANTERIOR=""
    FAIXA=""
    if ! fv_tags=$(git -C "$RAIZ" tag --list 'v*'); then
        return 1
    fi
    ANTERIOR=$(printf '%s\n' "$fv_tags" | tag_anterior "$VERSAO")
    if [ -n "$ANTERIOR" ]; then
        FAIXA="$ANTERIOR..HEAD"
    else
        # A primeira publicação. Dizer isso é melhor que listar o histórico
        # inteiro como se tudo fosse novidade desta versão.
        FAIXA=""
    fi
}

# Os assuntos da faixa que o resumo não sabe classificar, ditos **agora**.
#
# O aviso mora em `notas_das_mudancas`, e ela só era chamada ao montar o corpo
# do release, depois da bateria, dos três builds e do «--- publicando ---»: quem
# publica lia que um assunto não dizia pelo prefixo se muda o produto horas
# depois de começar, e o `--conferir` saía sem nunca classificar. O conselho do
# aviso — contar em `empacotar/notas/<versão>.md` — também não se segue depois
# de começar sem abortar, porque `conferir_arvore` exige `empacotar/` limpo.
#
# Aqui a classificação roda **só pelos avisos**: a saída padrão, que é o corpo,
# vai para o ralo, e o corpo de verdade continua montado no fim, como sempre. O
# custo é um `git log` entre duas tags.
#
# **Aqui o git que falha para o script.** O `git tag` e o `git log` são lidos
# fora de um pipe, e o status de cada um é testado: um git que não leu as tags
# dizia «é a primeira versão publicada», e um que não leu os commits dizia
# «classificadas», sem ter lido nenhum. Nas conferências a falha é barata de
# dizer e cara de calar.
conferir_notas() {
    if ! faixa_da_versao; then
        morrer "não consegui listar as tags do repositório (o git tag --list falhou)." \
            "Sem elas não sei qual é a faixa de v$VERSAO, e não tenho como dizer o que o" \
            "resumo das mudanças não classifica." \
            "Confira o repositório:  git -C '$RAIZ' tag --list 'v*'"
    fi
    if [ -z "$FAIXA" ]; then
        passo "v$VERSAO é a primeira versão publicada: não há mudanças a classificar"
        return 0
    fi
    if ! cn_assuntos=$(git -C "$RAIZ" log --no-merges --format='%s' "$FAIXA"); then
        morrer "não consegui ler os commits de $FAIXA (o git log falhou)." \
            "Sem eles não sei se algum assunto escapa da classificação do resumo." \
            "Confira o repositório:  git -C '$RAIZ' log $FAIXA"
    fi
    resumir_assuntos "$cn_assuntos" >/dev/null
    passo "mudanças desde $ANTERIOR classificadas (o que o resumo não classifica está dito acima, se houve)"
}

# As condições que as notas desta versão ainda esperam.
#
# Uma nota pode afirmar o que ainda não foi medido, desde que diga isso: a frase
# leva, antes dela, um `<!-- CONDIÇÃO: o que falta -->`. O comentário some na
# página do GitHub, e por isso avisar não basta: quem publica sem abrir o
# arquivo não o lê. **O script não publica enquanto houver um.** Cumprida a
# condição, apaga-se o comentário; se ela não vai ser cumprida, sai a frase.
#
# O marcador é o comentário que **começa** pela condição, e não a palavra, que
# aparece em texto comum. Mas ele vale partido em linhas e em minúsculas: o
# primeiro comentário de condição deste repositório nasceu com o `<!--` sozinho
# numa linha, e um marcador que só valesse na forma exata o deixaria passar.
#
# **Antes de qualquer conferência com efeito.** O `limpar_entrega` apaga, e o
# `conferir_windows` leva o Windows a outro commit: uma publicação que não vai
# sair não tem por que mexer em nada. E depois de `conferir_ferramentas`, que é
# quem prova que o `python3` roda.
conferir_condicoes_das_notas() {
    ccn_arquivo="$RAIZ/empacotar/notas/$VERSAO.md"
    if [ ! -f "$ccn_arquivo" ]; then
        passo "v$VERSAO não tem notas próprias: nenhuma condição a esperar"
        return 0
    fi
    if ! ccn_pendentes=$(python3 -c 'import re, sys, unicodedata
with open(sys.argv[1], encoding="utf-8") as arquivo:
    texto = unicodedata.normalize("NFC", arquivo.read())
marcador = re.compile(r"<!--\s*condição:(.*?)(?:-->|\Z)", re.I | re.S)
for achado in marcador.finditer(texto):
    linha = texto.count("\n", 0, achado.start(1)) + 1
    print("  linha %d: %s" % (linha, " ".join(achado.group(1).split())))' "$ccn_arquivo"); then
        morrer "não consegui ler empacotar/notas/$VERSAO.md atrás de condições pendentes." \
            "Sem isso não sei se as notas afirmam algo que ainda não pode sair."
    fi
    if [ -n "$ccn_pendentes" ]; then
        morrer "as notas de v$VERSAO esperam uma condição, e não saem antes dela." \
            "Em empacotar/notas/$VERSAO.md:" \
            "$ccn_pendentes" \
            "" \
            "Cumprida a condição, apague o comentário «<!-- CONDIÇÃO: … -->» e faça o" \
            "commit. Se ela não vai ser cumprida, tire das notas o que depende dela."
    fi
    passo "notas de v$VERSAO: nenhuma condição pendente"
}

# ---------------------------------------- o preflight de ativação do domínio novo
#
# O produto aponta para o domínio novo, e o domínio antigo será APOSENTADO: não há recuo para ele. O mapa exato:
#   a origem do web app    o WEB APP, lida de crates/seele-proto/src/uri.rs (`ORIGEM_DO_NAVEGADOR`), e não escrita aqui
#   get.seele.sh           o site e os downloads do desktop
#   docs.seele.sh          a documentação (a interna e a dos MODs)
#   mods.seele.sh          o indexador/catálogo de MODs
#   rendzvous.seele.sh     o ponto de encontro (escrito «rendzvous», sem o «e» do meio)
# Publicar uma versão enquanto esse domínio não existe entrega um app cujos links e cujo catálogo não respondem. Este preflight RECUSA a
# publicação (e o --conferir) até que a infraestrutura nova exista. NÃO HÁ OPÇÃO QUE O PULE.

preflight_de_ativacao() {
    command -v python3 >/dev/null 2>&1 || morrer "preflight de ativação: falta o python3 (lê a origem do produto)."
    command -v curl >/dev/null 2>&1 || morrer "preflight de ativação: falta o curl (confere o HTTPS)."
    # A origem do web app vem do produto, no mesmo texto que o `xtask/web/links.mjs` lê; se não achar, recusa.
    pda_origem=$(python3 -I -c 'import re,sys
m = re.search(r"pub const ORIGEM_DO_NAVEGADOR: &str = \"([^\"]+)\";", open(sys.argv[1], encoding="utf-8").read())
print(m.group(1) if m else "")' "$RAIZ/crates/seele-proto/src/uri.rs") || pda_origem=""
    [ -n "$pda_origem" ] || morrer "preflight de ativação: não achei a ORIGEM_DO_NAVEGADOR em crates/seele-proto/src/uri.rs, ou ela está vazia." \
        "Sem ela não há como saber qual origem conferir. Nada foi publicado."
    # A resolução não é conferida à parte: o HTTPS de cada nome não sai sem ela, e o rendzvous é resolvido família por família
    # pelo sondar, em conferir_ponto_de_encontro, que roda antes deste.
    # HTTPS com certificado VÁLIDO (o curl confere a cadeia e o nome; nada de -k), e o CONTEÚDO de quem devia responder. Um 200 não
    # basta: o Pages devolve o index.html da SPA com 200 para qualquer caminho, um domínio estacionado também responde 200, e um
    # catálogo copiado sem a assinatura certa responde 200. Cada página tem a marca do que ela é; o catálogo e as revogações são
    # conferidos pela assinatura, com o código e a chave do app (crates/seele-sessao/examples/conferir_catalogo.rs).
    # Molde inteiro e com os `XXXXXX`: `mktemp -d -t nome` só existe assim no BSD (veja em conferir_sinal_do_ponto).
    pda_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-preflight.XXXXXX") || morrer "preflight de ativação: sem pasta temporária."
    pda_baixar() { # url arquivo [--sem-redirecionar]
        pda_seguir=--location
        [ "${3:-}" = "--sem-redirecionar" ] && pda_seguir=""
        # shellcheck disable=SC2086
        if ! pda_out=$(curl --fail --silent --show-error $pda_seguir --proto '=https' --max-time 20 \
            --write-out '%{http_code} %{url_effective}' --output "$2" "$1" 2>&1); then
            rm -rf "$pda_dir"
            morrer "preflight de ativação: $1 NÃO responde por HTTPS com certificado válido: $pda_out" \
                "Veja preparacao-0.17/ATIVACAO-SEELE-SH.md. Nada foi publicado."
        fi
        # O `--fail` deixa passar um 3xx (sem --location, é a resposta final): o status tem de ser 200, dito.
        pda_status=${pda_out%% *}
        if [ "$pda_status" != 200 ]; then
            rm -rf "$pda_dir"
            morrer "preflight de ativação: $1 respondeu HTTP $pda_status, e não 200 (${pda_out#* })." \
                "Nada foi publicado."
        fi
        pda_host_pedido=$(printf '%s' "$1" | LC_ALL=C sed -E 's#^https://([^/]+).*#\1#')
        pda_host_final=$(printf '%s' "${pda_out#* }" | LC_ALL=C sed -E 's#^https://([^/]+).*#\1#')
        if [ "$pda_host_pedido" != "$pda_host_final" ]; then
            rm -rf "$pda_dir"
            morrer "preflight de ativação: $1 redirecionou para outro nome ($pda_out)." \
                "Cada nome serve o que é dele, sem recuo para outro host. Nada foi publicado."
        fi
    }
    for pda_par in "https://$pda_origem/|id=\"tela-boot\"|o web app (apps/seele-app/ui/index.html)" \
        "https://get.seele.sh/|Voz, tela e mensagens em grupo|o site (SEELE-SITE)" \
        "https://docs.seele.sh/|Documentação do SEELE|a documentação (gerar_docs.py)" \
        "https://mods.seele.sh/|SEELE MODS|o índice dos MODs (SEELE-MODS-INDEXER)"; do
        pda_url=${pda_par%%|*}; pda_resto=${pda_par#*|}; pda_marca=${pda_resto%%|*}; pda_quem=${pda_resto#*|}
        pda_baixar "$pda_url" "$pda_dir/pagina"
        if ! LC_ALL=C grep -qF -- "$pda_marca" "$pda_dir/pagina"; then
            rm -rf "$pda_dir"
            morrer "preflight de ativação: $pda_url responde, mas NÃO é $pda_quem (falta «${pda_marca}» na página)." \
                "Um 200 de outra coisa (a SPA de outro projeto, um domínio estacionado) não conta. Nada foi publicado."
        fi
        passo "ativação: $pda_url é $pda_quem, com certificado válido"
    done
    for pda_arq in catalogo.json catalogo.json.minisig revogacoes.json revogacoes.json.minisig; do
        pda_baixar "https://mods.seele.sh/$pda_arq" "$pda_dir/$pda_arq" --sem-redirecionar
    done
    if ! pda_out=$(cargo run --manifest-path "$RAIZ/Cargo.toml" -q -p seele-sessao --example conferir_catalogo -- \
        "$pda_dir/catalogo.json" "$pda_dir/catalogo.json.minisig" "$pda_dir/revogacoes.json" "$pda_dir/revogacoes.json.minisig" \
        "$RAIZ/apps/seele-app/chaves/mods.pub" $(for pda_mod in $MODS_OFICIAIS_DO_PORTAO; do printf -- '--exige %s ' "$pda_mod"; done) 2>&1); then
        rm -rf "$pda_dir"
        morrer "preflight de ativação: o catálogo de https://mods.seele.sh NÃO serve a esta versão: $pda_out" \
            "O app lê catalogo.json, revogacoes.json e as duas assinaturas (apps/seele-app/src/catalogo.rs) e recusa o que não" \
            "confere; e esta versão pede os MODs oficiais $MODS_OFICIAIS_DO_PORTAO. Nada foi publicado."
    fi
    passo "ativação: https://mods.seele.sh: $pda_out"
    rm -rf "$pda_dir"
    # O ponto de encontro: o UDP (ENC/1, /2, /3 e o STUN) e o HTTPS do sinal são conferidos pelo protocolo em
    # conferir_ponto_de_encontro, e não aqui por um código de status.
}

# =========================================================================

# **`--so-ativacao`: a checagem isolada do domínio e do ponto, que só lê.** O `--conferir` NÃO é só leitura do lado do Windows
# (o conferir_windows limpa a entrega de lá, guarda o que estiver sujo e leva a árvore de lá a outro commit, e empurra o commit ao
# origin se faltar). Para perguntar «o ponto e os cinco nomes estão de pé?» sem tocar em nada: o sondar, o sinal, as páginas e o
# catálogo assinado, e nada mais. Não pede versão.
if [ "${SO_ATIVACAO:-nao}" = sim ]; then
    printf -- '--- conferindo só a ativação (nada é escrito, nada é empurrado, o Windows não é tocado) ---\n'
    conferir_ponto_de_encontro
    preflight_de_ativacao
    printf -- '--- ativação conferida ---\n'
    exit 0
fi

printf -- '--- conferindo antes de compilar ---\n'
conferir_versao
# Os nomes do que já está em entrega/ e a escolha do Mac antes de tudo o mais:
# sem eles, nada a seguir vale a pena.
conferir_nomes_em_entrega
exigir_escolha_do_mac
conferir_mac_ja_em_entrega
conferir_ferramentas
conferir_condicoes_das_notas
conferir_marcadores
conferir_arvore
conferir_validacao
conferir_config_tauri
# O `.apk` que já está em entrega/, antes de qualquer efeito: um de teste para
# aqui, e não depois de três horas de bateria e de build.
conferir_android "$RAIZ/entrega" "Nada foi apagado, perguntado à rede, enviado ou compilado."
# **A chave do atualizador e o destino do Docker antes de qualquer efeito.** A
# prova do par e a leitura do contexto do Docker só usam esta máquina: uma
# chave de outro par, uma senha errada ou um Docker de outra máquina param
# antes da rede, da limpeza de entrega/ e do Windows.
conferir_chave
conferir_destino_do_docker
# **A identidade do Mac antes de qualquer efeito.** O ponto de encontro e o
# preflight falam com a rede, e o limpar_entrega apaga arquivos: um Mac
# oficial sem identidade, time ou credencial tem de parar antes deles, e não
# só antes do build. A única conversa que vem antes é a pergunta (só leitura)
# do oficial à Apple, que é a própria conferência da credencial, depois das
# checagens locais dele. (A ordem do resto, a chave inclusive, é a de sempre.)
conferir_identidade_do_mac
conferir_ponto_de_encontro
preflight_de_ativacao
limpar_entrega
conferir_docker
conferir_windows
conferir_github
# Por último, para que o aviso seja a última coisa que quem publica lê antes do
# veredito, e não uma linha perdida entre as perguntas ao Docker e ao Windows.
conferir_notas
# Depois das conferências e **antes** de empacotar: descobrir que a bateria
# reprovou vale minutos aqui e uma hora e meia depois do Linux.
printf -- '--- tudo conferido ---\n'

if [ "$SO_CONFERIR" = sim ]; then
    printf '\n'
    printf '%s\n' "Nada foi compilado — era --conferir." \
        "A bateria também não rodou: ela compila o mundo, e --conferir existe" \
        "para responder em segundos se vale a pena começar." \
        "Para valer, e reservando o resto da tarde:" \
        "  $0 $VERSAO"
    exit 0
fi

# **Depois do `--conferir` e antes de empacotar.** Depois porque a bateria
# compila o workspace inteiro e o `--conferir` existe para responder em segundos;
# antes porque descobrir que ela reprovou custa minutos aqui e uma hora e meia
# depois do Linux.
#
# **E o Mac não dorme daqui em diante.** Na terceira rodada da 0.16 (24/10), na
# bateria, ele dormiu por inatividade quatro vezes em duas horas — o
# `pmset -g log` mostra cada uma —, e a que caiu no fim da bateria do Windows
# levou o veredito junto (ver `ssh_windows`). O `caffeinate -i` segura o sono por
# inatividade, na bateria também, e o `-w` o amarra a este processo: quando o
# script sai, por onde sair, ele sai junto, sem faxina. Fechar a tampa na
# bateria ainda faz dormir, e isso nenhuma asserção impede.
if command -v caffeinate >/dev/null 2>&1; then
    caffeinate -i -w "$$" >/dev/null 2>&1 &
    passo "o Mac fica acordado até o fim (fechar a tampa na bateria ainda o faz dormir)"
fi
bateria

# =========================================================================
# Os builds.
# =========================================================================

COMECOU_BUILD=sim
FALHAS=""

empacotar_macos() {
    passo "macOS: empacotando aqui (nativo)"
    "$RAIZ/empacotar/macos.sh" "$VERSAO"
}

empacotar_linux() {
    passo "Linux: empacotando em Docker x86_64 (emulado; 30 a 90 minutos)"
    "$RAIZ/empacotar/linux.sh" "$VERSAO"
}

empacotar_windows() {
    TOCOU_WINDOWS=sim
    passo "Windows: empacotando em $WINDOWS"

    # A chave atravessa aqui, e só aqui: pela entrada padrão, dentro do canal
    # cifrado, em base64 para não haver quebra de linha a interpretar. Ela não
    # toca no disco de lá e não aparece em `argv` nenhum.
    ew_envelope=""
    if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
        ew_envelope="chave=$(em_base64 "$TAURI_SIGNING_PRIVATE_KEY")"
    fi
    if [ -n "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]; then
        ew_envelope="$ew_envelope
senha=$(em_base64 "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD")"
    fi

    # `[char]10` e não a crase de escape do PowerShell: este texto está dentro
    # de aspas duplas de shell, onde crase abre substituição de comando.
    ew_condutor="\$ErrorActionPreference = 'Stop'
foreach (\$linha in ([Console]::In.ReadToEnd() -split ([char]10))) {
    \$linha = \$linha.Trim()
    if (-not \$linha) { continue }
    \$par = \$linha.Split('=', 2)
    \$valor = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String(\$par[1]))
    if (\$par[0] -eq 'chave') { \$env:TAURI_SIGNING_PRIVATE_KEY = \$valor }
    if (\$par[0] -eq 'senha') { \$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = \$valor }
}
Set-Location '$REPO_WINDOWS'
& .\\empacotar\\windows.ps1 -Versao '$VERSAO'
\$codigo = \$LASTEXITCODE
if (\$null -ne \$codigo -and \$codigo -ne 0) { exit \$codigo }
exit 0"

    ew_codificado=$(codificar_ps "$ew_condutor")
    if [ -z "$ew_codificado" ]; then
        aviso "não consegui codificar o comando para o Windows."
        return 1
    fi
    printf '%s\n' "$ew_envelope" | ssh_windows \
        powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass \
        -EncodedCommand "$ew_codificado" || return 1

    # Trazer os arquivos de volta.
    #
    # Zip pela **saída padrão em base64**, e não `scp`: com o `cmd` de shell
    # padrão não há expansão de `entrega\*` do outro lado, e a versão do `scp`
    # que o Windows traz varia entre a que fala SFTP e a que não fala. Isto aqui
    # depende só de `ssh` e `powershell`, que é o mínimo que já precisamos ter.
    # Custa um terço a mais de bytes numa rede local, o que é nada.
    #
    # Só o que casa com esta versão: o `entrega\` de lá é do dono da máquina, e
    # arrastar tudo traria o instalador da versão passada para dentro deste
    # release.
    passo "Windows: trazendo o que saiu de lá"
    no_windows_dado "\$ErrorActionPreference = 'Stop'
Set-Location '$REPO_WINDOWS'
\$saida = Join-Path \$env:TEMP 'seele-entrega.zip'
if (Test-Path \$saida) { Remove-Item \$saida -Force }
\$arquivos = @(Get-ChildItem 'entrega' -File | Where-Object { \$_.Name -like '*$VERSAO*' })
if (\$arquivos.Count -eq 0) { throw 'nada em entrega com esta versao' }
Compress-Archive -Path \$arquivos.FullName -DestinationPath \$saida -Force
[Console]::Out.Write([Convert]::ToBase64String([IO.File]::ReadAllBytes(\$saida)))
Remove-Item \$saida -Force" > "$TEMPORARIO/entrega.b64" || return 1

    if ! python3 -c 'import base64, sys
open(sys.argv[2], "wb").write(base64.b64decode(open(sys.argv[1], encoding="ascii").read().strip()))' \
        "$TEMPORARIO/entrega.b64" "$TEMPORARIO/entrega.zip" 2>/dev/null; then
        aviso "o que veio do Windows não é base64 — a saída de lá veio misturada."
        return 1
    fi

    mkdir -p "$RAIZ/entrega"
    if ! python3 -m zipfile -e "$TEMPORARIO/entrega.zip" "$RAIZ/entrega"; then
        aviso "o zip que veio do Windows não abriu."
        return 1
    fi

    # Chegou mesmo o que interessa? O resto do script trata a ausência do
    # instalador como «o Windows não entrou», e é melhor saber agora.
    #
    # **O nome é `-instalador.exe`, e não `-setup.exe`.** Aqui estava escrito
    # `-setup.exe`, que é o do NSIS — e o ADR 0043 tirou o NSIS da entrega: o
    # `windows.ps1` escreve `SEELE_<versão>_x64-instalador.exe` e mais nada.
    # O build de lá terminava certo, o arquivo chegava, e esta linha declarava
    # «o Windows não entrou» — a pior forma de errar, porque acusa a máquina
    # que fez o trabalho.
    #
    # Encontrado publicando a v0.11.0. Nenhum teste pegou porque o dublê de SSH
    # fabricava um zip com `-setup.exe` dentro: o vetor concordava com o
    # defeito. Agora há um guarda que amarra este padrão ao nome que o
    # `windows.ps1` de fato escreve — `xtask/tests/empacotamento.rs`.
    if [ -z "$(find "$RAIZ/entrega" -type f -name "*_${VERSAO}_*-instalador.exe" 2>/dev/null)" ]; then
        aviso "veio arquivo do Windows, mas nenhum instalador de $VERSAO."
        return 1
    fi
    # **E o portátil, que é o que o launcher guarda ao lado de outra versão**
    # (spec 0.16, §1). Sem ele a versão sai sem linha no launcher do Windows,
    # e ninguém saberia: o instalador chega, a página sai inteira, e o defeito
    # só aparece no dia em que alguém tenta abrir esta linha por outra.
    if [ -z "$(find "$RAIZ/entrega" -type f -name "*_${VERSAO}_*-portatil.tar.gz" 2>/dev/null)" ]; then
        aviso "veio o instalador do Windows, mas nenhum pacote portátil de $VERSAO." \
            "O windows.ps1 de lá é de antes do portátil? O launcher precisa dele para" \
            "guardar esta versão ao lado de outra."
        return 1
    fi
    passo "Windows: instalador e portátil em entrega/"
}

for sistema in $SISTEMAS; do
    pedido "$sistema" || continue

    printf '\n=== %s ===\n' "$sistema"
    resultado=0
    case "$sistema" in
        macos) empacotar_macos || resultado=1 ;;
        windows) empacotar_windows || resultado=1 ;;
        linux) empacotar_linux || resultado=1 ;;
    esac

    if [ "$resultado" -ne 0 ]; then
        FALHAS="$FALHAS $sistema"
        aviso "$sistema falhou. Sigo com os outros — o que já saiu fica em entrega/."
    fi
done
FALHAS="${FALHAS# }"

# =========================================================================

printf '\n--- o que fazer com o que saiu ---\n'
VEREDITO=$(decidir "$PEDIDOS" "$FALHAS" "$PARCIAL")
ESTADO="$?"
printf '%s\n' "$VEREDITO" | sed 1d

if [ "$ESTADO" -ne 0 ]; then
    # Sair por aqui não é sair mal: entrega/ está de pé, a árvore vai ser
    # devolvida ao que era pela faxina, e nada foi ao GitHub.
    exit 1
fi

# **O guarda tem que contar o que a etapa seguinte vai subir, e nada mais.**
#
# Ele contava arquivos com `find -type f`, e um `.DS_Store` é um arquivo. Uma
# `entrega/` com nada dentro além do lixo que o Finder deixa passava por aqui
# inteira, e a publicação morria três passos adiante em
# «`shasum: *: No such file or directory`» — que é o `*` que não casou com nada,
# porque glob de shell não pega ponto-arquivo. Duas contagens diferentes da mesma
# pasta, e quem lê o erro fica sabendo do glob antes de saber da pasta vazia.
#
# Agora conta-se com o **mesmo glob** que o laço de envio usa. Se ele não casar
# aqui, não casaria lá.
PACOTES=0
for adm_um in "$RAIZ"/entrega/*; do
    [ -f "$adm_um" ] || continue
    case "$(basename "$adm_um")" in
        # Estes dois nascem aqui dentro, depois deste ponto. Contá-los seria
        # deixar uma sobra de execução anterior fingir que há pacote.
        SHA256SUMS | latest.json) continue ;;
    esac
    PACOTES=$((PACOTES + 1))
done

if [ "$PACOTES" -eq 0 ]; then
    morrer "não há nenhum pacote em entrega/, e um release sem pacote não" \
        "atualiza ninguém." \
        "" \
        "Nenhum sistema foi pedido nesta execução — «--pular» levou os três —," \
        "então o script contava com pacotes que já estivessem lá. Um" \
        "«--conferir» anterior limpa entrega/ dos restos de outra versão, e é" \
        "o caminho mais curto para chegar aqui com a pasta vazia." \
        "" \
        "Peça pelo menos um sistema:" \
        "  $0 $VERSAO --pular linux"
fi

# =========================================================================
# A publicação.
# =========================================================================

printf '\n--- publicando ---\n'

# O corpo do release: as notas de sempre, mais a verdade sobre estes pacotes.
#
# No corpo, e não só na tela deste script, porque quem baixa não vê esta tela.
# As NOTAS-DE-RELEASE ensinam a conferir a procedência com
# `gh attestation verify`; para um release montado à mão esse comando **não
# encontra atestado**, e uma pessoa cuidadosa que o rode sem este aviso conclui
# adulteração onde só houve ausência de CI.
NOTAS="$TEMPORARIO/corpo.md"

# A faixa desta versão, e as mudanças dentro dela.
#
# Antes disto a página abria com 259 linhas explicando o que é o `plug` e onde
# ele mora — texto que não muda de uma versão para a outra e que já está no
# README. Quem chegava na página de uma versão nova para saber **o que mudou**
# não achava em lugar nenhum, e o histórico do repositório, que é onde a
# resposta sempre esteve, não é o lugar onde alguém procura depois de clicar num
# link de download.
#
# **Aqui a falha do git só é dita, e a publicação segue.** As conferências já
# leram as tags e os commits uma vez; um segundo erro do git no mesmo script é
# raro demais para abortar o que horas de build acabaram de montar. O que não
# pode é o corpo afirmar o que o script não leu sem que quem publica saiba.
if ! faixa_da_versao; then
    aviso "não consegui listar as tags de novo ao montar o corpo do release (o git tag --list falhou)." \
        "O corpo vai dizer que esta é a primeira versão publicada, e pode não ser." \
        "Confira o rascunho antes de publicar."
fi

# O corpo inteiro. O argumento é o orçamento da lista de todos os commits, em
# bytes; vazio, ela sai inteira (ver `LIMITE_DO_CORPO`, logo depois).
montar_corpo() {
    # **O aviso desta versão, e só dela.**
    #
    # `NOTAS-DE-RELEASE.md` é o texto que sai em toda página — onde baixar, como
    # conferir. O que faltava era o oposto: uma frase que vale para **uma**
    # versão e some na seguinte.
    #
    # Sem isso, a única forma de avisar era editar o arquivo permanente e lembrar
    # de desfazer depois — e um aviso que sobrevive à versão que ele descreve é
    # pior que nenhum: ele manda fazer algo que já não é preciso.
    #
    # Vem **antes** de tudo, inclusive de «o que mudou». Um aviso é instrução,
    # e instrução que aparece depois da lista de novidades chega depois de a
    # pessoa já ter clicado em baixar.
    if [ -f "$RAIZ/empacotar/notas/$VERSAO.md" ]; then
        cat "$RAIZ/empacotar/notas/$VERSAO.md"
        printf '\n---\n\n'
    fi

    if [ -n "$FAIXA" ]; then
        # Qual faixa é esta. Sem a linha, «o que mudou» não diz **desde quando**,
        # e quem pulou uma versão fica sem saber se o que está lendo cobre a
        # distância que ele andou.
        printf '%s\n\n' "_As mudanças de \`$ANTERIOR\` até \`v$VERSAO\`._"
        if assuntos=$(git -C "$RAIZ" log --no-merges --format='%s' "$FAIXA"); then
            resumir_assuntos "$assuntos"
        else
            # Sem o resumo, e sem a frase «nenhuma mudança de produto» que o
            # `notas_das_mudancas` diria a uma entrada vazia.
            aviso "não consegui ler os commits de $FAIXA ao montar o corpo do release (o git log falhou)." \
                "A seção de mudanças do corpo sai sem o resumo." \
                "Confira o rascunho antes de publicar."
        fi
        printf '\n'
        changelog_dos_commits "$FAIXA" "${1:-}"
    else
        printf '%s\n' \
"_Primeira versão publicada: não há uma anterior contra a qual comparar. O" \
"histórico do repositório tem tudo o que veio antes._"
        printf '\n'
    fi
    if [ -f "$RAIZ/.github/NOTAS-DE-RELEASE.md" ]; then
        printf '\n---\n\n'
        cat "$RAIZ/.github/NOTAS-DE-RELEASE.md"
    fi
    # O Android, quando o `.apk` está nesta publicação (`conferir_android`,
    # logo antes do corpo, deixa o certificado). O certificado vai por
    # extenso: é ele, e não o nome do arquivo, que diz se o `.apk` é nosso.
    if [ -n "${APK_CERTIFICADO_SHA256:-}" ]; then
        printf '\n---\n\n'
        printf '%s\n' \
"## Android" \
"" \
"O SEELE para Android é o \`SEELE_${VERSAO}_arm64.apk\` desta página (celulares de 64 bits," \
"Android 8 ou mais novo). Baixe-o no celular, abra-o e permita a instalação quando" \
"o Android pedir. Antes de abrir, confira:" \
"" \
"- a soma do arquivo, contra a linha dele no \`SHA256SUMS\` desta página;" \
"- o certificado que o assinou, SHA-256 \`$APK_CERTIFICADO_SHA256\`. Toda versão do" \
"  SEELE para Android sai com este mesmo certificado, e o Android só instala uma por" \
"  cima da outra quando ele é o mesmo." \
"" \
"No Android o SEELE não se atualiza sozinho: a versão nova sai aqui, e instalá-la por" \
"cima mantém os dados do app."
    fi
    printf '\n---\n\n'
    printf '%s\n' \
"## Como esta versão foi montada" \
"" \
"**Fora da integração contínua.** Os pacotes desta página foram construídos nas" \
"máquinas de quem publica — macOS e Linux num Mac, Windows numa máquina Windows" \
"alcançada por SSH — a partir do commit \`$COMMIT\`." \
"" \
"$(linha_da_bateria "$SEM_BATERIA" "$PEDIDOS" "$VALIDADO_COMMIT" "$VALIDADO_MUDOU" "$VALIDADO_TESTES")" \
"" \
"$(linha_do_ponto "$SEM_PONTO" "$LINHA_LEGADA")" \
"" \
"A consequência, e ela muda o que conferir: **não há atestado de procedência do" \
"GitHub para esta versão.** \`gh attestation verify\` vai responder que não" \
"encontrou atestado para estes arquivos, e isso é o esperado aqui — não é sinal" \
"de adulteração. O atestado é assinado pela infraestrutura que compila, e uma" \
"mesa não é essa infraestrutura." \
"" \
"O que continua valendo:" \
"" \
"- o \`SHA256SUMS\` responde **«o arquivo chegou inteiro»**;" \
"- os \`.sig\`, quando estiverem aqui, respondem **«veio de quem tem a chave do" \
"  projeto»** — e é essa a assinatura que o próprio SEELE confere antes de" \
"  instalar uma atualização." \
"" \
"O que ninguém consegue responder sobre esta versão é **«veio daquele código»**." \
"Versões saídas do workflow respondem, e a seção acima explica como."
}

# **A página de um release no GitHub tem teto: 125 000 caracteres no corpo.**
#
# A 0.16 foi a primeira a passar dele. A faixa desde a v0.15.2 tem 1684 commits,
# e só a lista de todos eles dava 285 785 caracteres; a página da v0.15.2 inteira
# tinha 15 153. O GitHub respondeu 422 depois de duas horas de build, e quem
# publica leu o limite na resposta da API, e não aqui.
#
# Medido em bytes, e não em caracteres: o acento conta dois, e o teto real fica
# com folga, sem depender de como o GitHub conta. Quando a lista não cabe, ela
# sai com os mais recentes que couberem e diz onde está o resto; quando nem o
# resto cabe, o script para **antes** de falar com o GitHub, dizendo o que
# encurtar.
LIMITE_DO_CORPO="${SEELE_LIMITE_DO_CORPO:-125000}"
conferir_android "$RAIZ/entrega" "Nada foi ao GitHub."
APK_DO_CORPO="$APK_CERTIFICADO_SHA256"
montar_corpo > "$NOTAS"
mc_tamanho=$(wc -c < "$NOTAS" | tr -d ' ')
if [ "$mc_tamanho" -gt "$LIMITE_DO_CORPO" ]; then
    # Os avisos do resumo já saíram na primeira volta; as outras duas são só
    # medida e corte, e repeti-los seria ruído.
    montar_corpo 0 > "$NOTAS" 2>/dev/null
    mc_resto=$(wc -c < "$NOTAS" | tr -d ' ')
    montar_corpo "$((LIMITE_DO_CORPO - mc_resto - 1000))" > "$NOTAS" 2>/dev/null
    aviso "a lista de todos os commits não coube na página do release: o corpo teria" \
        "$mc_tamanho bytes, e o GitHub recusa acima de $LIMITE_DO_CORPO caracteres." \
        "Ela sai com os mais recentes que couberam e diz onde está o resto."
    mc_tamanho=$(wc -c < "$NOTAS" | tr -d ' ')
fi
if [ "$mc_tamanho" -gt "$LIMITE_DO_CORPO" ]; then
    morrer "o corpo do release tem $mc_tamanho bytes mesmo sem a lista de commits, e o" \
        "GitHub recusa acima de $LIMITE_DO_CORPO caracteres." \
        "O que sobra são as notas da versão (empacotar/notas/$VERSAO.md) e o texto" \
        "fixo de .github/NOTAS-DE-RELEASE.md: encurte as notas." \
        "" \
        "Nada foi ao GitHub, e os arquivos continuam em entrega/."
fi

PEDIDO="$TEMPORARIO/pedido.json"

# Uma volta por casa, e os mesmos pacotes em todas.
#
# O que muda de uma para outra é só o `latest.json`: as URLs de download dentro
# dele apontam para quem hospeda os anexos, e um manifesto da casa nova servido
# pela casa antiga mandaria o app buscar arquivos onde ele ainda não pode chegar.
# Por isso ele é refeito aqui dentro, e o `SHA256SUMS` junto — ele soma o
# `latest.json` também, e uma soma que não confere é a acusação mais barata de
# adulteração que existe.
#
# Os pacotes, esses, são bit a bit os mesmos: compilados uma vez, assinados uma
# vez, subidos duas. É essa a diferença entre esta volta e rodar o script duas
# vezes — a segunda casa custa o upload, e não mais uma hora e meia de Linux.
# **A assinatura do nosso instalador, sem a qual ele não atualiza ninguém.**
#
# O `manifesto.py` só monta entrada para arquivo que tenha um `.sig` ao lado, e
# o empacotador do Tauri assina só o que ele mesmo produz. O nosso instalador
# saía sem assinatura, o manifesto caía no `-setup.exe` do NSIS, e quem instalou
# pelo nosso passava a atualizar por outro programa — com outra ideia de onde o
# SEELE mora e outra chave de registro para descrevê-lo.
#
# O sintoma, relatado: «depois da versão 10.1-1 toda vez que atualizo e fecho o
# app, ao abrir de novo volta pra essa versão». A pasta intacta e **uma só**
# entrada em Programas e Recursos — a nossa — dizem que o NSIS nunca completou.
# E o app não tinha como saber: o atualizador do Tauri descarta o retorno do
# `ShellExecuteW` e sai com código zero de qualquer jeito.
#
# Aqui e não no `windows.ps1` porque a chave do projeto mora **nesta** máquina,
# e mandá-la para a máquina do Windows por SSH seria pôr a chave onde ela não
# precisa estar.
#
# **O portátil passa pelo mesmo laço, e pelo mesmo motivo** (spec 0.16, §1): o
# `manifesto.py` só o põe no `versions[]` com o `.sig` ao lado, e sem ele a
# linha não existe no launcher do Windows.
#
# **Sempre de novo, aqui.** Um `.sig` que já estava ao lado, de uma rodada
# anterior numa retomada que refez o instalador, era aceito sem conferência, e
# o manifesto levava uma assinatura que não confere com o arquivo novo: todo
# Windows que atualizasse recusaria o pacote. Assinar é barato; a conferência
# de todos os `.sig`, antes do manifesto, prova o resto.
if [ "$SEM_ASSINATURA" != sim ] && [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
    for ai_um in "$RAIZ"/entrega/*-instalador.exe "$RAIZ"/entrega/*-portatil.tar.gz; do
        [ -f "$ai_um" ] || continue
        rm -f "$ai_um.sig"
        passo "assinando $(basename "$ai_um")"
        if cargo tauri signer sign "$ai_um" > "$TEMPORARIO/assinatura" 2>&1; then
            # A CLI escreve a assinatura na saída, entre linhas de prosa. O
            # arquivo `.sig` ao lado é o que o `manifesto.py` lê, e é ele que
            # tem de existir — a CLI já o escreve, e esta conferência é para o
            # dia em que ela parar de escrever.
            if [ ! -f "$ai_um.sig" ]; then
                morrer "«cargo tauri signer sign» não deixou o .sig ao lado de" \
                    "$(basename "$ai_um")." \
                    "$(head -c 400 "$TEMPORARIO/assinatura")"
            fi
        else
            morrer "não consegui assinar $(basename "$ai_um")." \
                "$(head -c 400 "$TEMPORARIO/assinatura")" \
                "" \
                "Sem esta assinatura não há entrada de Windows no manifesto:" \
                "o `manifesto.py` só monta entrada para arquivo que tenha um" \
                "`.sig` ao lado, e o NSIS — que antes caía aqui — saiu da" \
                "entrega no ADR 0043. A página sai sem Windows no latest.json," \
                "e quem usa Windows aperta atualizar e não recebe nada, sem ser" \
                "informado do porquê."
        fi
    done
fi

# **O par tar/.sig do macOS, conferido antes do manifesto** (item 5 da
# auditoria da 2.0.7). O `latest.json` leva a assinatura do `.sig` e o
# endereço do tar; se o tar foi refeito depois de assinado — por exemplo, de
# um app grampeado depois —, a assinatura velha não confere e todo Mac que
# atualizar recusa o pacote. Por isso a conferência é com a chave pública que
# **os clientes já têm** (`plugins.updater.pubkey`), e só depois vêm o
# `latest.json` e o `SHA256SUMS`.
#
# No `oficial` o par é obrigatório, e o app de dentro do tar e o DMG têm de
# estar assinados com Developer ID, grampeados e aceitos pelo Gatekeeper. No
# `local`, um tar com `.sig` é conferido quando há minisign; um tar sem `.sig`
# continua de fora do manifesto, como sempre.
#
# **O que vai subir decide, e não o build pedido** (revisão 3 do Snake): sem
# pacote do Mac em `entrega/`, nada é exigido, em modo nenhum; com pacote do
# Mac, a escolha explícita tem de estar feita (ela já foi exigida nas
# conferências; isto é a mesma regra aqui, onde o pacote vai subir), e o
# `oficial` passa pela conferência oficial inteira, compilado agora ou
# reaproveitado.
#
# **Na cópia aprovada** (quarta validação do Snake do candidato mínimo): tudo o
# que esta conferência lê — o tar, o `.sig`, o DMG, a CLI — vem de
# `$APROVADOS`, a mesma cópia que o manifesto lê e que sobe, nos dois modos.
conferir_par_do_atualizador_do_mac() {
    . "$RAIZ/empacotar/assinatura-do-mac.sh"
    if ! cpa_mac=$(pacotes_do_mac_em_entrega "$APROVADOS"); then
        morrer "não consegui listar entrega/ atrás de pacotes do Mac." "Nada foi ao GitHub."
    fi
    [ -n "$cpa_mac" ] || return 0
    case "${SEELE_MAC_ASSINATURA-}" in
        local | oficial) cpa_modo="$SEELE_MAC_ASSINATURA" ;;
        *)
            morrer "entrega/ tem pacotes do Mac de $VERSAO e SEELE_MAC_ASSINATURA não é oficial nem local." \
                "Eles não sobem sem a escolha explícita. Nada foi ao GitHub."
            ;;
    esac
    # O laço de envio só sobe arquivo do Mac com esta marca (revisão 4 do
    # Snake); quem morre abaixo não chega lá.
    MAC_CONFERIDO=sim
    if [ "$cpa_modo" = oficial ]; then
        conferir_mac_oficial_em_entrega "$APROVADOS"
        return 0
    fi
    cpa_publica=$(chave_publica_do_atualizador "$RAIZ/$CONFIG_TAURI")
    if ! cpa_tars=$(find "$APROVADOS" -maxdepth 1 -type f -name "SEELE_${VERSAO}_*.app.tar.gz"); then
        morrer "não consegui listar entrega/ atrás do tar do atualizador do macOS." "Nada foi ao GitHub."
    fi
    cpa_quantos=$(printf '%s' "$cpa_tars" | grep -c . || true)
    [ "$cpa_quantos" -gt 0 ] || return 0
    printf '%s\n' "$cpa_tars" | while IFS= read -r cpa_um; do
        [ -n "$cpa_um" ] || continue
        [ -s "$cpa_um.sig" ] || continue
        if ! command -v minisign >/dev/null 2>&1; then
            aviso "sem minisign, o .sig de $(basename "$cpa_um") não foi conferido com a chave pública dos clientes."
            continue
        fi
        if ! conferir_sig_do_atualizador_do_mac "$cpa_um" "$cpa_um.sig" "$cpa_publica"; then
            exit 1
        fi
    done || morrer "o .sig do macOS não confere com a chave pública dos clientes (plugins.updater.pubkey)." \
        "Todo Mac que atualizasse recusaria o pacote. Nada foi ao GitHub."
}

# **Os nomes do que vai subir, antes de qualquer conferência do Mac** (validação
# do Snake do candidato mínimo): todo arquivo de entrega/ tem de ser um anexo
# conhecido (`anexos_conhecidos`), também o que chegou depois da barreira do
# começo, como a transferência do Windows ou um build.
# **O inventário aprovado** (segunda validação do Snake do candidato mínimo).
# Daqui em diante as conferências, as somas e o envio usam esta lista, e não o
# que estiver na pasta: antes eles reliam entrega/, e um arquivo criado depois
# da última conferência (por outro processo, ou por quem escreve ali no
# intervalo) entrava no SHA256SUMS e subia. A lista é fixada aqui, antes da
# barreira dos nomes e da conferência do Mac, e depois delas a pasta tem de
# continuar igual a ela: o que aparecer durante a conferência do Mac não
# entra sem ter passado por ela. O `latest.json` e o `SHA256SUMS`, que o envio
# gera de propósito, entram em cada casa (`envio_do_release`).
inventario_de_entrega() {
    for ia_um in "$RAIZ"/entrega/*; do
        [ -f "$ia_um" ] && [ ! -L "$ia_um" ] || continue
        case "$(basename "$ia_um")" in
            latest.json | SHA256SUMS) continue ;;
        esac
        basename "$ia_um"
    done
}
INVENTARIO_APROVADO=$(inventario_de_entrega)

# **Os bytes aprovados** (terceira validação do Snake do candidato mínimo). O
# inventário guardava só nomes: um pacote trocado depois da conferência, com o
# mesmo nome, entrava nas somas e subia. Agora, no momento em que o inventário
# é fixado, cada arquivo é copiado para uma pasta privada do publicador
# (`$TEMPORARIO/aprovados`, fora de entrega/, apagada pela faxina no sucesso e
# na falha), e a soma de cada cópia é fixada em `$TEMPORARIO/somas-aprovadas`.
# A conferência do Mac (quarta validação do Snake) lê esta cópia, e não
# entrega/; o manifesto também; o `SHA256SUMS` sai das somas fixadas, e o envio
# sobe a cópia, com os bytes conferidos contra a soma fixada no mesmo instante
# em que são entregues ao `curl` (`ENVIO_CONFERIDO`). Depois da conferência, os
# bytes de entrega/ continuam tendo de ser os aprovados: não é mais a prova do
# que foi conferido, é o que mantém entrega/ igual ao que sobe.
APROVADOS="$TEMPORARIO/aprovados"
SOMAS_APROVADAS="$TEMPORARIO/somas-aprovadas"
SOMAS_DO_ENVIO="$TEMPORARIO/somas-do-envio"
aprovar_conteudo() {
    rm -rf "$APROVADOS"
    if ! mkdir -m 700 "$APROVADOS"; then
        morrer "não consegui criar a pasta privada dos pacotes aprovados." "Nada foi ao GitHub."
    fi
    for apc_nome in $INVENTARIO_APROVADO; do
        if ! cp "$RAIZ/entrega/$apc_nome" "$APROVADOS/$apc_nome" || ! chmod 444 "$APROVADOS/$apc_nome"; then
            morrer "não consegui copiar entrega/$apc_nome para a pasta privada dos aprovados." "Nada foi ao GitHub."
        fi
    done
    : > "$SOMAS_APROVADAS"
    [ -n "$INVENTARIO_APROVADO" ] || return 0
    # shellcheck disable=SC2086 # um nome por palavra, de propósito
    if ! (cd "$APROVADOS" && $(somador) $INVENTARIO_APROVADO) > "$SOMAS_APROVADAS"; then
        morrer "não consegui somar os pacotes aprovados." "Nada foi ao GitHub."
    fi
}
aprovar_conteudo

# Os aprovados cujos bytes na pasta `$1` não são os fixados, ou que não se
# deixam ler, um por linha, com o rótulo `$2` na frente.
bytes_divergentes_em() {
    # shellcheck disable=SC2086 # um nome por palavra, de propósito
    bde_agora=$(cd "$1" 2>/dev/null && $(somador) $INVENTARIO_APROVADO 2>/dev/null)
    printf '%s\n' "$bde_agora" | awk -v fixas="$SOMAS_APROVADAS" -v rotulo="$2" '
        BEGIN { while ((getline linha < fixas) > 0) { split(linha, c, " "); fixa[c[2]] = c[1] } }
        NF >= 2 { agora[$2] = $1 }
        END { for (nome in fixa) if (agora[nome] != fixa[nome]) print "  " rotulo nome }' | LC_ALL=C sort
}
bytes_divergentes_em_entrega() { bytes_divergentes_em "$RAIZ/entrega" entrega/; }

# A soma esperada de um arquivo do envio (`$SOMAS_DO_ENVIO`, montado em cada
# casa), e se a cópia privada dele é arquivo regular, legível, com essa soma.
conferir_soma_do_envio() {
    csde_caminho="$APROVADOS/$1"
    [ -f "$csde_caminho" ] && [ ! -L "$csde_caminho" ] && [ -r "$csde_caminho" ] || return 1
    csde_esperada=$(awk -v nome="$1" '$2 == nome { print $1 }' "$SOMAS_DO_ENVIO")
    [ -n "$csde_esperada" ] || return 1
    csde_agora=$($(somador) "$csde_caminho" 2>/dev/null) || return 1
    [ "${csde_agora%% *}" = "$csde_esperada" ]
}
adm_irregulares=$(entradas_irregulares_em_entrega)
if [ -n "$adm_irregulares" ]; then
    morrer "entrega/ só aceita arquivo regular, e tem:" \
        "$adm_irregulares" \
        "Ele chegou depois da conferência do começo (um build, ou a transferência do Windows)." \
        "Publique a partir de uma entrega/ plana, exclusiva desta rodada e sem links. Nada foi ao GitHub."
fi
adm_alheios=$(printf '%s\n' "$INVENTARIO_APROVADO" | while IFS= read -r adm_nome; do
    [ -z "$adm_nome" ] || printf '%s\n' "$RAIZ/entrega/$adm_nome"
done | anexos_desconhecidos)
if [ -n "$adm_alheios" ]; then
    morrer "entrega/ tem arquivo que não é anexo conhecido deste release:" \
        "$adm_alheios" \
        "Ele chegou depois da conferência do começo (um build, ou a transferência do Windows)." \
        "Tire-o de entrega/ ou dê a ele o nome certo, e rode de novo só a publicação. Nada foi ao GitHub."
fi
conferir_par_do_atualizador_do_mac

# **Todo `.sig` do que sobe, conferido antes do manifesto.** O `manifesto.py`
# monta entrada para todo arquivo com `.sig` ao lado, e ninguém conferia os do
# Windows e do Linux: um `.sig` velho de uma retomada, ou um que veio de outra
# máquina, ia para o latest.json, e todo cliente recusaria a atualização. Com
# a chave, cada um tem de conferir com a pública dos clientes; sob
# `--sem-assinatura`, nenhum pode estar lá, porque o release promete não ter
# latest.json. Lê a cópia aprovada, a mesma que o manifesto lê e que sobe.
#
# Só o `.sig` com o seu pacote ao lado no inventário: é o que o `manifesto.py`
# anuncia (o mesmo critério de `manifesto_previsto`). Um `.sig` sozinho não
# entra no latest.json, e o que a escolha do Mac diz dele continua com
# `conferir_par_do_atualizador_do_mac`.
conferir_assinaturas_da_entrega() {
    cae_sigs=""
    for cae_nome in $INVENTARIO_APROVADO; do
        case "$cae_nome" in
            *.sig)
                printf '%s\n' "$INVENTARIO_APROVADO" | grep -Fxq -- "${cae_nome%.sig}" || continue
                cae_sigs="$cae_sigs$APROVADOS/$cae_nome
"
                ;;
        esac
    done
    [ -n "$cae_sigs" ] || return 0
    if [ "$SEM_ASSINATURA" = sim ]; then
        morrer "--sem-assinatura, e entrega/ tem .sig:" \
            "$(printf '%s' "$cae_sigs" | while IFS= read -r cae_um; do printf '  entrega/%s\n' "${cae_um##*/}"; done)" \
            "O manifesto.py os poria no latest.json sem prova de que conferem. Tire-os de entrega/," \
            "ou publique com a chave (sem --sem-assinatura). Nada foi ao GitHub."
    fi
    . "$RAIZ/empacotar/assinatura-do-mac.sh"
    if ! cae_publica=$(chave_publica_do_atualizador "$RAIZ/$CONFIG_TAURI") || [ -z "$cae_publica" ]; then
        morrer "não consegui ler a chave pública dos clientes em $CONFIG_TAURI (plugins.updater.pubkey)." \
            "Nada foi ao GitHub."
    fi
    printf '%s' "$cae_sigs" | while IFS= read -r cae_sig; do
        [ -n "$cae_sig" ] || continue
        conferir_sig_do_atualizador_do_mac "${cae_sig%.sig}" "$cae_sig" "$cae_publica" || exit 1
    done || morrer "um .sig de entrega/ não confere com a chave pública dos clientes (plugins.updater.pubkey)." \
        "O latest.json o anunciaria, e quem atualizasse por ele recusaria o pacote." \
        "Nada foi ao GitHub."
    passo "todos os .sig do que sobe conferem com a chave pública dos clientes"
}
conferir_assinaturas_da_entrega

# O `.apk` aprovado, que é o que sobe, conferido de novo, e com o mesmo
# certificado que o corpo do release anuncia (ou nenhum dos dois).
conferir_android "$APROVADOS" "Nada foi ao GitHub."
if [ "$APK_CERTIFICADO_SHA256" != "$APK_DO_CORPO" ]; then
    morrer "o .apk aprovado e o corpo do release não falam do mesmo Android:" \
        "  no corpo:   ${APK_DO_CORPO:-sem Android}" \
        "  o aprovado: ${APK_CERTIFICADO_SHA256:-sem .apk}" \
        "entrega/ mudou entre a montagem do corpo e a aprovação. Nada foi ao GitHub."
fi

# **O conjunto do laço de envio, pela mesma lista do Mac** (revisão 4 do
# Snake). O laço logo abaixo sobe tudo o que está em entrega/; aqui, antes do
# primeiro pedido ao GitHub (e antes de apagar o rascunho anterior), todo
# arquivo que `e_artefato_do_mac` reconhece tem de ter passado pela escolha e
# pela conferência de `conferir_par_do_atualizador_do_mac`. (Os nomes
# desconhecidos já pararam logo antes dela.)
for adm_mac in $INVENTARIO_APROVADO; do
    if e_artefato_do_mac "$adm_mac" && [ "${MAC_CONFERIDO:-nao}" != sim ]; then
        morrer "«${adm_mac}» é do Mac e não passou pela escolha nem pela conferência do Mac." \
            "Nada foi ao GitHub."
    fi
done

# A cópia que a conferência do Mac leu continua com os bytes fixados (quarta
# validação do Snake): é ela que o manifesto lê e que sobe.
adm_copia=$(bytes_divergentes_em "$APROVADOS" "")
if [ -n "$adm_copia" ]; then
    morrer "a cópia aprovada do publicador (fora de entrega/) mudou durante as conferências:" \
        "$adm_copia" \
        "Ela é o que foi conferido e o que subiria. Nada foi ao GitHub."
fi

# A pasta continua sendo o inventário aprovado depois da conferência do Mac,
# nos nomes e nos bytes.
adm_bytes=$(bytes_divergentes_em_entrega)
if [ "$(inventario_de_entrega)" != "$INVENTARIO_APROVADO" ] || [ -n "$(entradas_irregulares_em_entrega)" ] ||
    [ -n "$adm_bytes" ]; then
    morrer "entrega/ mudou durante as conferências do que sobe (algo foi criado, trocado de tipo, apagado ou reescrito ali)." \
        "${adm_bytes:+Bytes diferentes dos aprovados, ou ilegíveis:}" \
        "$adm_bytes" \
        "O que aparecesse agora subiria sem ter passado por elas." \
        "Publique a partir de uma entrega/ exclusiva desta rodada, sem outra escrita. Nada foi ao GitHub."
fi


# **Se a rodada gera manifesto, decidido uma vez, pelo inventário** (quarta
# validação do Snake do candidato mínimo). O `manifesto.py` escreve o
# `latest.json` quando há ao menos um `.sig` com o seu pacote ao lado; todo
# `.sig` de `anexos_conhecidos` é de um pacote que ele sabe anunciar. Antes, a
# presença do `latest.json` na hora decidia o laço e a lista esperada: um
# `latest.json` que sumisse encolhia a própria lista de comparação.
manifesto_previsto() {
    for mpv_nome in $INVENTARIO_APROVADO; do
        case "$mpv_nome" in
            *.sig) printf '%s\n' "$INVENTARIO_APROVADO" | grep -Fxq -- "${mpv_nome%.sig}" && return 0 ;;
        esac
    done
    return 1
}
if manifesto_previsto; then MANIFESTO_PREVISTO=sim; else MANIFESTO_PREVISTO=nao; fi

# O conjunto do envio de cada casa: o inventário aprovado, o `latest.json`
# quando a rodada o prevê, e o `SHA256SUMS` quando o argumento é `com-somas`.
# Um nome por linha, fixo para a rodada inteira: nada aqui olha a pasta.
envio_do_release() {
    printf '%s\n' "$INVENTARIO_APROVADO"
    [ "$MANIFESTO_PREVISTO" != sim ] || printf '%s\n' latest.json
    [ "${1:-}" != com-somas ] || printf '%s\n' SHA256SUMS
}
ENVIO_ESPERADO=$(envio_do_release com-somas)

# **O envio de um arquivo, com os bytes conferidos no mesmo instante** (quarta
# validação do Snake). Antes, a soma era calculada numa abertura da cópia e o
# `curl` a reabria depois. Agora este ajudante abre o arquivo uma vez (sem
# seguir link, e só arquivo regular), lê os bytes para a memória, confere a
# soma deles com a fixada e, só se bater, chama o `curl` com os mesmos
# argumentos e entrega a ele **esses bytes** por um tubo
# (`--data-binary @/dev/fd/N`). O `curl` não abre o arquivo. Se não bater, o
# `curl` não roda, e a última linha é `nao-conferido` no lugar do código HTTP.
#   python3 -c "$ENVIO_CONFERIDO" <arquivo> <soma esperada> curl <argumentos…>
# A entrada (a configuração com o token) passa direto ao `curl`.
ENVIO_CONFERIDO='import hashlib, os, stat, subprocess, sys
caminho, esperada, comando = sys.argv[1], sys.argv[2], sys.argv[3:]
try:
    descritor = os.open(caminho, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(descritor, "rb") as arquivo:
        if not stat.S_ISREG(os.fstat(arquivo.fileno()).st_mode):
            raise OSError("não é arquivo regular")
        corpo = arquivo.read()
except OSError as erro:
    sys.stdout.buffer.write(("não consegui ler %s: %s\nnao-conferido\n" % (os.path.basename(caminho), erro)).encode("utf-8"))
    sys.exit(1)
if not esperada or hashlib.sha256(corpo).hexdigest() != esperada:
    sys.stdout.buffer.write(("os bytes lidos de %s não têm a soma aprovada\nnao-conferido\n" % os.path.basename(caminho)).encode("utf-8"))
    sys.exit(1)
leitura, escrita = os.pipe()
filho = subprocess.Popen([comando[0], "--data-binary", "@/dev/fd/%d" % leitura] + comando[1:], pass_fds=(leitura,))
os.close(leitura)
try:
    with os.fdopen(escrita, "wb") as tubo:
        tubo.write(corpo)
except BrokenPipeError:
    pass
sys.exit(filho.wait())'


# **Na hora do envio, a pasta é o conjunto do envio, nem mais nem menos.** Um
# arquivo a mais (criado depois da última conferência, inclusive pelo
# manifesto, que lê a pasta inteira) ou um aprovado que sumiu interrompe antes
# de esta casa falar com o GitHub.
conferir_entrega_igual_ao_envio() {
    ceie_envio="$ENVIO_ESPERADO"
    ceie_irregulares=$(entradas_irregulares_em_entrega)
    ceie_sobras=$(for ceie_um in "$RAIZ"/entrega/*; do
        [ -f "$ceie_um" ] || continue
        printf '%s\n' "$ceie_envio" | grep -Fxq -- "$(basename "$ceie_um")" || printf '  %s\n' "${ceie_um#"$RAIZ/"}"
    done)
    ceie_faltas=$(printf '%s\n' "$ceie_envio" | while IFS= read -r ceie_nome; do
        [ -n "$ceie_nome" ] || continue
        [ -f "$RAIZ/entrega/$ceie_nome" ] && [ ! -L "$RAIZ/entrega/$ceie_nome" ] ||
            printf '  entrega/%s\n' "$ceie_nome"
    done)
    # Os bytes de entrega/ ainda são os aprovados, e a cópia privada tem só o
    # conjunto do envio (o manifesto escreve nela).
    ceie_bytes=$(bytes_divergentes_em_entrega)
    ceie_copia=$(
        for ceie_um in "$APROVADOS"/* "$APROVADOS"/.[!.]* "$APROVADOS"/..?*; do
            [ -e "$ceie_um" ] || [ -L "$ceie_um" ] || continue
            printf '%s\n' "$ceie_envio" | grep -Fxq -- "$(basename "$ceie_um")" || printf '  apareceu: %s\n' "$(basename "$ceie_um")"
        done
        printf '%s\n' "$ceie_envio" | while IFS= read -r ceie_nome; do
            [ -n "$ceie_nome" ] || continue
            [ -f "$APROVADOS/$ceie_nome" ] && [ ! -L "$APROVADOS/$ceie_nome" ] || printf '  sumiu: %s\n' "$ceie_nome"
        done
    )
    [ -n "$ceie_irregulares$ceie_sobras$ceie_faltas$ceie_bytes$ceie_copia" ] || return 0
    morrer "entrega/ mudou depois da última conferência, e o envio usa só o inventário aprovado." \
        "${ceie_sobras:+Apareceu (não passou pelas conferências):}" \
        "$ceie_sobras" \
        "${ceie_irregulares:+Não é arquivo regular:}" \
        "$ceie_irregulares" \
        "${ceie_faltas:+Sumiu (estava aprovado):}" \
        "$ceie_faltas" \
        "${ceie_bytes:+Bytes diferentes dos aprovados, ou ilegíveis:}" \
        "$ceie_bytes" \
        "${ceie_copia:+Na cópia aprovada do publicador (fora de entrega/):}" \
        "$ceie_copia" \
        "Publique a partir de uma entrega/ exclusiva desta rodada, sem outra escrita. Nada foi a $1." \
        "$(rascunhos_ate_agora "$RASCUNHOS")"
}

RASCUNHOS=""
for pub_repo in $REPOS; do
    printf '\n'
    passo "publicando em $pub_repo"

    # **Acumulado** (spec 0.16, §1): o manifesto novo começa do que está
    # publicado, e não do zero. Sem isso, cada release apagaria a lista das
    # anteriores, e o launcher esqueceria o que existe.
    #
    # `SEELE_MANIFESTO_ANTERIOR` acrescenta outros, separados por espaço: o de
    # um release que não é o `latest` e por isso não está no endereço de cima.
    # A 0.16.0 não precisa dele, porque a 0.15.2 saiu como `latest` (D-linha-2).
    # Ver `docs/versoes-lado-a-lado.md`, §3.
    ma_anteriores=""
    ma_baixado="$TEMPORARIO/anterior-$pub_repo-latest.json"
    mkdir -p "$(dirname "$ma_baixado")"
    rm -f "$ma_baixado"
    curl -fsSL "https://github.com/$pub_repo/releases/latest/download/latest.json" \
        -o "$ma_baixado" > /dev/null 2>&1 || true
    if [ -s "$ma_baixado" ]; then
        ma_anteriores="--anterior $ma_baixado"
    else
        aviso "não baixei o latest.json publicado em $pub_repo." \
            "O manifesto sai só com esta versão e o que SEELE_MANIFESTO_ANTERIOR trouxer," \
            "e o launcher de quem atualizar esquece as outras."
    fi
    for ma_extra in ${SEELE_MANIFESTO_ANTERIOR:-}; do
        if [ ! -s "$ma_extra" ]; then
            morrer "SEELE_MANIFESTO_ANTERIOR aponta para «${ma_extra}», que não existe ou está vazio."
        fi
        ma_anteriores="$ma_anteriores --anterior $ma_extra"
    done

    # shellcheck disable=SC2086 # as opções do anterior são palavras separadas de propósito
    # O manifesto lê a cópia aprovada (os `.sig` e os bytes dos pacotes do
    # launcher), e não entrega/, e escreve o `latest.json` nela. O da casa
    # anterior e o `SHA256SUMS` dela saem antes (estão fixados em 444).
    rm -f "$APROVADOS/latest.json" "$APROVADOS/SHA256SUMS"
    if ! python3 "$RAIZ/empacotar/manifesto.py" "$APROVADOS" "v$VERSAO" --repo "$pub_repo" $ma_anteriores; then
        morrer "o manifesto de $pub_repo não saiu." \
            "Sem ele o botão de atualizar do app não acha este release."
    fi
    # O previsto, e só ele: a decisão é do inventário (`MANIFESTO_PREVISTO`),
    # e não da presença do arquivo agora.
    if [ "$MANIFESTO_PREVISTO" = sim ]; then
        if [ ! -f "$APROVADOS/latest.json" ] || [ -L "$APROVADOS/latest.json" ] || [ ! -s "$APROVADOS/latest.json" ]; then
            morrer "a rodada prevê o latest.json (há .sig com o seu pacote no inventário aprovado)," \
                "e ele não está na cópia do publicador depois do manifesto de $pub_repo." \
                "Sem ele o botão de atualizar do app não acha este release. Nada foi a $pub_repo." \
                "$(rascunhos_ate_agora "$RASCUNHOS")"
        fi
        chmod 444 "$APROVADOS/latest.json" || morrer "não consegui fixar o latest.json."
    elif [ -e "$APROVADOS/latest.json" ] || [ -L "$APROVADOS/latest.json" ]; then
        morrer "apareceu um latest.json na cópia do publicador, e a rodada não o prevê" \
            "(nenhum .sig com o seu pacote no inventário aprovado). Nada foi a $pub_repo." \
            "$(rascunhos_ate_agora "$RASCUNHOS")"
    fi

    passo "somando os arquivos"
    # O `SHA256SUMS` sai das somas fixadas na aprovação, mais a do
    # `latest.json` que o manifesto acabou de escrever na cópia, e não de uma
    # releitura de entrega/. Ele e o `latest.json` são copiados para entrega/,
    # como sempre estiveram ali.
    # A soma do `latest.json` e a do `SHA256SUMS` ficam fixadas aqui, como as
    # dos pacotes, e o envio confere cada um contra ela.
    cp "$SOMAS_APROVADAS" "$SOMAS_DO_ENVIO"
    if [ "$MANIFESTO_PREVISTO" = sim ]; then
        if ! (cd "$APROVADOS" && $(somador) latest.json) >> "$SOMAS_DO_ENVIO"; then
            morrer "não consegui somar o latest.json."
        fi
    fi
    rm -f "$APROVADOS/SHA256SUMS"
    for ss_nome in $(envio_do_release); do
        awk -v nome="$ss_nome" '$2 == nome { print; exit }' "$SOMAS_DO_ENVIO"
    done > "$APROVADOS/SHA256SUMS"
    if [ "$(grep -c . "$APROVADOS/SHA256SUMS")" != "$(envio_do_release | grep -c .)" ] ||
        ! chmod 444 "$APROVADOS/SHA256SUMS" ||
        ! (cd "$APROVADOS" && $(somador) SHA256SUMS) >> "$SOMAS_DO_ENVIO"; then
        morrer "não consegui montar o SHA256SUMS das somas aprovadas."
    fi
    rm -f "$RAIZ/entrega/SHA256SUMS" "$RAIZ/entrega/latest.json"
    for ss_nome in SHA256SUMS latest.json; do
        printf '%s\n' "$ENVIO_ESPERADO" | grep -Fxq -- "$ss_nome" || continue
        cp "$APROVADOS/$ss_nome" "$RAIZ/entrega/$ss_nome" ||
            morrer "não consegui copiar o $ss_nome para entrega/."
    done
    conferir_entrega_igual_ao_envio "$pub_repo"

    # O rascunho anterior desta tag sai antes, para não acumular duplicata. Só o
    # rascunho: o publicado já foi barrado lá atrás, nas conferências.
    procurar_release "$pub_repo"
    if [ "$RELEASE_ESTADO" = rascunho ] && [ -n "$RELEASE_ID" ]; then
        passo "apagando o rascunho anterior de v$VERSAO"
        chamar_api DELETE "$API/repos/$pub_repo/releases/$RELEASE_ID"
        if [ "$CODIGO_HTTP" != "204" ]; then
            aviso "não consegui apagar o rascunho anterior (HTTP $CODIGO_HTTP); sigo."
        fi
    fi

    # **O `target_commitish` só vai para a casa que conhece o commit.**
    #
    # Ele é onde a tag vai nascer quando alguém publicar o rascunho. O commit
    # deste release mora no repositório do **código**; o das versões nunca o viu,
    # e o GitHub recusa o release inteiro com um 422 em cima desse campo — foi o
    # que aconteceu na primeira publicação depois da separação das casas.
    #
    # Sem o campo, a tag nasce no ramo padrão daquele repositório. Não se perde
    # procedência com isso: o commit está escrito por extenso no corpo do
    # release, que é onde uma pessoa o procura, e é o mesmo texto nas duas casas.
    if [ "$pub_repo" = "$REPO_CODIGO" ]; then
        pub_alvo="$COMMIT"
    else
        pub_alvo=""
    fi
    # **A linha legada nunca vira o `latest`** (spec 0.16, D-linha-1). Como
    # `latest`, quem está na 0.15.1 receberia a 0.15.2 pelo atualizador, e o
    # launcher leria o manifesto do release errado. `make_latest` vai como
    # texto porque é assim que a API do GitHub o define.
    if ! python3 -c 'import json, sys
tag, commit, notas, destino, legada = sys.argv[1:6]
corpo = {
    "tag_name": tag,
    "name": "SEELE " + tag,
    "draft": True,
    "prerelease": False,
    "body": open(notas, encoding="utf-8").read(),
}
if commit:
    corpo["target_commitish"] = commit
if legada == "sim":
    corpo["make_latest"] = "false"
with open(destino, "w", encoding="utf-8") as saida:
    json.dump(corpo, saida)' "v$VERSAO" "$pub_alvo" "$NOTAS" "$PEDIDO" "$LINHA_LEGADA"; then
        morrer "não consegui montar o pedido de criação do release."
    fi

    passo "criando o rascunho de v$VERSAO"
    chamar_api POST "$API/repos/$pub_repo/releases" "$PEDIDO"
    if [ "$CODIGO_HTTP" != "201" ]; then
        morrer "o GitHub recusou criar o release em $pub_repo (HTTP $CODIGO_HTTP)." \
            "$(head -c 500 "$CORPO_API")" \
            "$(rascunhos_ate_agora "$RASCUNHOS")" \
            "" \
            "Os arquivos continuam em entrega/. Para tentar só a publicação de novo:" \
            "  $0 $VERSAO --pular $(printf '%s' "$SISTEMAS" | LC_ALL=C tr ' ' ',')${VALIDADO:+ --validado $VALIDADO}"
    fi
    NOVO_ID=$(python3 -c 'import json, sys
print(json.load(open(sys.argv[1], encoding="utf-8"))["id"])' "$CORPO_API")
    NOVA_URL=$(python3 -c 'import json, sys
print(json.load(open(sys.argv[1], encoding="utf-8")).get("html_url", ""))' "$CORPO_API")

    # A fonte dos nomes é o conjunto do envio, conferido logo depois das
    # somas, e não a pasta.
    #
    # O arquivo enviado é a cópia aprovada, conferida contra a soma fixada logo
    # antes do envio; ausente, ilegível ou com outra soma, interrompe (terceira
    # validação do Snake: antes o laço pulava o que deixara de ser arquivo e a
    # publicação saía com 0).
    ENVIADOS=""
    for nome_do_envio in $ENVIO_ESPERADO; do
        arquivo="$APROVADOS/$nome_do_envio"
        if ! conferir_soma_do_envio "$nome_do_envio"; then
            morrer "o aprovado «${nome_do_envio}» não está na cópia do publicador com os bytes aprovados" \
                "(ausente, ilegível, link ou com outra soma), e não subiu a $pub_repo." \
                "O rascunho ficou pela metade em:" \
                "  $NOVA_URL" \
                "$(rascunhos_ate_agora "$RASCUNHOS")" \
                "" \
                "Apague o que ficou pela metade e rode de novo, de uma entrega/ exclusiva desta rodada."
        fi
        nome=$(basename "$arquivo")
        # Nome que precise de escape na URL é nome que eu não sei subir sem
        # corrompê-lo, e os empacotadores nunca produziram um.
        case "$nome" in
            *[!A-Za-z0-9._-]*)
                morrer "o arquivo «${nome}» tem caractere que eu não sei pôr numa URL." \
                    "Renomeie-o antes de publicar."
                ;;
        esac

        envio_soma=$(awk -v nome="$nome_do_envio" '$2 == nome { print $1 }' "$SOMAS_DO_ENVIO")
        passo "subindo $nome"
        # Os bytes vão ao `curl` pelo `ENVIO_CONFERIDO`, conferidos contra a
        # soma fixada na mesma leitura que os entrega (o `--data-binary`).
        envio_bruto=$(printf 'header = "Authorization: Bearer %s"\n' "$TOKEN" |
            python3 -c "$ENVIO_CONFERIDO" "$arquivo" "$envio_soma" curl --config - \
            -sS -X POST \
            -H 'Accept: application/vnd.github+json' \
            -H 'Content-Type: application/octet-stream' \
            -w '\n%{http_code}' \
            "$ENVIO/repos/$pub_repo/releases/$NOVO_ID/assets?name=$nome" 2>&1)
        envio_codigo=$(printf '%s\n' "$envio_bruto" | tail -n 1)
        if [ "$envio_codigo" = nao-conferido ]; then
            morrer "o aprovado «${nome_do_envio}» não tinha, na leitura para o envio, os bytes aprovados," \
                "e não subiu a $pub_repo: $(printf '%s\n' "$envio_bruto" | sed '$d' | head -c 300)" \
                "O rascunho ficou pela metade em:" \
                "  $NOVA_URL" \
                "$(rascunhos_ate_agora "$RASCUNHOS")" \
                "" \
                "Apague o que ficou pela metade e rode de novo, de uma entrega/ exclusiva desta rodada."
        fi
        if [ "$envio_codigo" != "201" ]; then
            morrer "o envio de «${nome}» para $pub_repo falhou (HTTP $envio_codigo)." \
                "$(printf '%s\n' "$envio_bruto" | sed '$d' | head -c 500)" \
                "" \
                "O rascunho ficou pela metade em:" \
                "  $NOVA_URL" \
                "$(rascunhos_ate_agora "$RASCUNHOS")" \
                "" \
                "Apague o que ficou pela metade e rode de novo — os arquivos" \
                "continuam em entrega/."
        fi
        ENVIADOS="$ENVIADOS$nome_do_envio
"
    done
    # O sucesso desta casa exige o conjunto inteiro: o aprovado, o latest.json
    # e o SHA256SUMS.
    if [ "$ENVIADOS" != "$ENVIO_ESPERADO
" ]; then
        morrer "o que subiu a $pub_repo não é o conjunto aprovado." \
            "Faltou: $(printf '%s\n' "$ENVIO_ESPERADO" | while IFS= read -r ec_nome; do
                printf '%s\n' "$ENVIADOS" | grep -Fxq -- "$ec_nome" || printf '%s ' "$ec_nome"
            done)" \
            "O rascunho ficou pela metade em:" \
            "  $NOVA_URL" \
            "$(rascunhos_ate_agora "$RASCUNHOS")"
    fi

    RASCUNHOS="$RASCUNHOS$pub_repo	$NOVA_URL
"
done

# =========================================================================
# A tag, no repositório do **código**.
# =========================================================================
#
# **Ela é a memória de qual commit virou qual versão, e não havia nenhuma.**
#
# O release nascia rascunho em `DATA-AND-DEV/SEELE-RELEASES`, e um rascunho do
# GitHub não cria tag. Publicá-lo criava a tag **lá**, apontando para o `main`
# daquele repositório — que não é este histórico e não serve como ponta de faixa.
#
# O preço apareceu no changelog. `tag_anterior` lê `git tag --list` daqui, então
# depois da 0.10.0 ele respondia sempre `v0.10.0`: a página da 0.10.3 sairia com
# 55 commits, repetindo tudo que a 0.10.1 e a 0.10.2 já tinham contado. Relatado
# assim: «você tem errado muito as versões, toma cuidado em escrever changelog
# errado». Não era descuido de quem escreve — saía sozinho.
#
# Aqui e não antes do release: uma tag empurrada antes de a página existir
# afirmaria uma versão que talvez não suba. Depois, ela descreve o que aconteceu.
#
# Anotada e não leve, porque ela carrega o motivo e a data; e no `$COMMIT`, que é
# o mesmo que o corpo do release nomeia como procedência.
passo "marcando v$VERSAO no repositório do código"
TAG_ATUAL=$(git -C "$RAIZ" rev-list -n 1 "v$VERSAO" 2>/dev/null || true)
if [ -n "$TAG_ATUAL" ] && [ "$TAG_ATUAL" != "$COMMIT" ]; then
    # Repetir a publicação é normal; repeti-la de outro commit não é. Uma tag que
    # muda de commit apaga a resposta a «de onde saiu aquela versão», que é a
    # única coisa que ela existe para responder.
    morrer "v$VERSAO já está marcada aqui, em $TAG_ATUAL, e este release saiu de" \
        "$COMMIT." \
        "" \
        "Uma versão sai de um commit só. Se a marca é que está errada:" \
        "  git tag -d v$VERSAO && git push origin :refs/tags/v$VERSAO"
fi
if [ -z "$TAG_ATUAL" ]; then
    if git -C "$RAIZ" tag -a "v$VERSAO" "$COMMIT" -m "SEELE $VERSAO"; then
        if git -C "$RAIZ" push -q origin "v$VERSAO"; then
            echo "     v$VERSAO → $COMMIT, aqui e no origin"
        else
            # Não é fatal: a página está de pé e os pacotes subiram. É alto
            # porque a próxima publicação lê esta lista para saber onde a faixa
            # do changelog começa, e sem a marca ela recomeça na versão errada.
            aviso "a tag v$VERSAO ficou só nesta máquina." \
                "Empurre-a, ou o changelog da próxima versão vai repetir esta:" \
                "  git push origin v$VERSAO"
        fi
    else
        aviso "não consegui marcar v$VERSAO em $COMMIT." \
            "Faça à mão, ou o changelog da próxima versão vai repetir esta:" \
            "  git tag -a v$VERSAO $COMMIT -m \"SEELE $VERSAO\" && git push origin v$VERSAO"
    fi
else
    echo "     v$VERSAO já estava marcada em $COMMIT"
fi

# =========================================================================
# O que ficou faltando, dito por extenso.
# =========================================================================

printf '\n--- pronto, e ainda não está publicado ---\n\n'
printf '%s\n' "O rascunho está em:"
printf '%s' "$RASCUNHOS" | while IFS='	' read -r fim_repo fim_url; do
    [ -n "$fim_repo" ] || continue
    printf '  %s\n    %s\n' "$fim_repo" "$fim_url"
done
printf '\n'
if [ "$(printf '%s' "$RASCUNHOS" | grep -c .)" -gt 1 ]; then
    printf '%s\n' \
"**São dois, e os dois têm de ser publicados.** Enquanto a migração durar, quem" \
"tem o SEELE de antes só olha para o repositório antigo, e quem instalou depois" \
"olha primeiro para o novo. Publicar só um deixa metade das pessoas numa versão" \
"que ninguém mais toca — e um atualizador que não acha nada não sabe dizer se" \
"não há versão nova ou se ele olhou no lugar errado." \
""
fi
if [ "$LINHA_LEGADA" = sim ]; then
    printf '%s\n' \
"**Este é um conserto da linha do Servidor 0.15, e ele não pode virar o latest.**" \
"Ao publicar o rascunho, DESMARQUE «Set as the latest release». O pedido já foi" \
"com make_latest=false, mas a tela do GitHub pode marcar a caixa de novo. Como" \
"latest, quem está na 0.15.1 receberia esta versão pelo atualizador, e o" \
"launcher leria o manifesto do release errado." \
"" \
"Depois de publicar a 0.16, um conserto da linha legada só chega ao launcher se" \
"o latest.json do release latest for refeito com ele: docs/versoes-lado-a-lado.md," \
"seção 3." \
""
fi
printf '%s\n' \
"**Ele é rascunho, e rascunho ninguém enxerga.** O endereço gravado dentro de" \
"cada SEELE instalado é releases/latest/download/latest.json, e «latest» é o" \
"último release **publicado**. Enquanto este não for publicado à mão, nenhum" \
"app do mundo vê a versão nova — é de propósito, e é o que mantém a decisão de" \
"lançar com uma pessoa." \
"" \
"Antes de apertar o botão:" \
"  1. baixe pelo menos um dos arquivos e abra-o;" \
"  2. confira as somas contra o SHA256SUMS desta página;" \
"  3. leia o corpo do release até o fim — a última seção dele é sobre esta" \
"     versão em particular." \
"" \
"O que este release **perdeu** por não ter vindo do CI: atestado de procedência." \
"O release.yml assina, com o GitHub, um documento que amarra cada arquivo ao" \
"commit e à execução que o produziu; nada montado numa mesa consegue isso. Quem" \
"rodar «gh attestation verify» nestes arquivos vai receber que não há atestado," \
"e isso é o esperado, não adulteração. O SHA256SUMS continua respondendo «o" \
"arquivo chegou inteiro» e os .sig continuam respondendo «veio de quem tem a" \
"chave do projeto». «Veio daquele código» é a pergunta que fica sem resposta, e" \
"ela está escrita no corpo do release para quem baixar não descobrir sozinho."

if [ "${MAC_AD_HOC:-nao}" = sim ] && pedido macos; then
    printf '\n'
    aviso_ad_hoc_do_mac
fi

if [ -n "$FALHAS" ]; then
    printf '\n'
    aviso "faltam sistemas neste release: $FALHAS."
    aviso "Quem os usa não recebe esta atualização, e não é avisado do porquê."
fi

if [ -n "$(find "$RAIZ/entrega" -type f -name '*.app.tar.gz' 2>/dev/null)" ]; then
    printf '\n'
    printf '%s\n' \
"O .dmg desta entrega saiu com a arquitetura **desta** máquina, e só ela — é o" \
"que empacotar/macos.sh faz, e está escrito no cabeçalho dele. O latest.json" \
"oferece o pacote do Mac só ao alvo que casa; Macs da outra arquitetura não" \
"recebem esta versão. Para os dois, o caminho é o workflow."
fi

exit 0
