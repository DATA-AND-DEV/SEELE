# shellcheck shell=sh
# Para ser carregado com `.` (por `publicar.sh`, `linux.sh` e o roteiro da
# publicação): diz se o Docker deste ambiente é **desta máquina**.
#
# **Por quê** (revisão 3 do Snake, 06/12/2026): o `linux.sh` passa a chave do
# atualizador e a senha dela para dentro do contêiner. Com um `DOCKER_HOST` ou
# um contexto do Docker herdados que apontem para outra máquina, o
# `docker run` entrega as duas a um daemon que ninguém aprovou — o canal pode
# até ser cifrado, mas quem roda o contêiner lê o ambiente dele. A regra:
# **segredo só entra em contêiner de Docker local.** Local é um socket Unix
# (`unix://…`): o Docker Desktop, o Colima e o OrbStack são assim. `tcp://`,
# `ssh://`, `npipe://` e qualquer outra coisa contam como remotos, inclusive
# `tcp://127.0.0.1`, que pode ser um túnel para outra máquina.
#
# O que isto NÃO vê: um socket Unix que é ele mesmo um encaminhamento para
# outra máquina (`ssh -L /caminho.sock:…`). Esse caso fica com quem montou o
# encaminhamento.
#
# Uma exceção para um destino remoto legítimo não existe aqui de propósito: a
# decisão de criar uma é do dono do projeto (Alexandre).

# Devolve 0 quando o destino efetivo do Docker é um socket Unix. Deixa o
# destino lido em `DOCKER_DESTINO`. Só lê a configuração local (o ambiente e o
# `docker context inspect`, que não fala com o daemon).
destino_do_docker_e_local() {
    DOCKER_DESTINO=""
    # O DOCKER_HOST vence qualquer contexto, como no próprio docker.
    if [ -n "${DOCKER_HOST:-}" ]; then
        DOCKER_DESTINO="$DOCKER_HOST (DOCKER_HOST)"
        case "$DOCKER_HOST" in
            unix://*) return 0 ;;
            *) return 1 ;;
        esac
    fi
    # O contexto em vigor (o DOCKER_CONTEXT, ou o escolhido com
    # `docker context use`). O código de saída é conferido antes do texto: um
    # contexto que não abre não é prova de nada.
    if ! dl_saida=$(docker context inspect --format '{{.Endpoints.docker.Host}}' 2>&1); then
        DOCKER_DESTINO="ilegível: «docker context inspect» falhou ($(printf '%s' "$dl_saida" | tr '\n' ' ' | head -c 300))"
        return 1
    fi
    DOCKER_DESTINO="$dl_saida (contexto ${DOCKER_CONTEXT:-em uso})"
    case "$dl_saida" in
        *'
'*) return 1 ;;
        unix://*) return 0 ;;
    esac
    return 1
}

# A recusa, para quem vai pôr a chave ou a senha no contêiner. Devolve 1 com a
# explicação na saída de erro quando o destino não é local.
exigir_docker_local_para_a_chave() {
    if destino_do_docker_e_local; then
        return 0
    fi
    printf '%s\n' \
        "o Docker deste ambiente não é desta máquina: $DOCKER_DESTINO." \
        "A chave do atualizador e a senha dela entram no contêiner do Linux, e um daemon" \
        "de outra máquina as receberia. Elas só vão a um Docker local (socket unix://)." \
        "  - tire o DOCKER_HOST e o DOCKER_CONTEXT herdados, ou «docker context use desktop-linux»;" \
        "  - ou empacote o Linux sem a chave (o .deb sai sem atualização) ou com --pular linux." \
        "Um destino remoto aprovado não tem exceção aqui: criar uma é decisão do dono do projeto." >&2
    return 1
}
