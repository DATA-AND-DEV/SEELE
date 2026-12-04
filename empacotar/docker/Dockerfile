# syntax=docker/dockerfile:1
#
# O `seeled` numa imagem, compilado do código deste repositório.
#
# A alternativa ao `install.sh --servidor` para quem prefere Docker, e o
# caminho de quem tem uma VPS arm64 ou um Linux que não é Debian nem Ubuntu:
# aqui não há pacote baixado, a compilação é feita na própria máquina, na
# arquitetura dela. O passo a passo está em `docs/servidor-na-vps.md`, e o
# jeito de rodar, em `compose.yaml`, ao lado.
#
#   docker build -f empacotar/docker/Dockerfile -t seeled .     (da raiz do repositório)
#
# Dois estágios: o primeiro tem o Rust, o compilador de C e o resto do que a
# compilação pede; a imagem final tem só o Debian mínimo, os certificados e o
# binário, e roda como um usuário sem privilégio.
#
# **A porta.** O `seeled` atende só em 8383/UDP (`DEFAULT_PORT` de
# `crates/seele-proto/src/transport.rs`): desde a 0.17 ele fala WebRTC num
# socket UDP só, o mesmo para o app e para a página, e não abre porta TCP.

ARG DEBIAN=bookworm

# ------------------------------------------------------------- compilação
FROM rust:1-${DEBIAN} AS compilacao

# O mesmo que o `empacotar/linux.sh` instala para compilar o `seeled`, menos o
# que é só do app: o `rquickjs-sys` (os mods) compila C, e o `aws-lc-sys` (o
# DTLS do enlace) pede o clang e o cmake.
RUN apt-get update \
 && apt-get install -y --no-install-recommends clang libclang-dev cmake pkg-config \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /codigo
COPY . .

# A versão que o `seeled --versao` diz (ver `versao()` em
# `crates/seele-server/src/main.rs`). Vazia, ela não é passada: um
# `SEELE_VERSAO` vazio faria o binário responder uma versão em branco, em vez
# de «local (sem versão carimbada)».
ARG SEELE_VERSAO=""

# O `rust-toolchain.toml` fixa a versão do Rust, e o rustup da imagem a
# respeita: a imagem `rust:1` é só o ponto de partida.
#
# **O cache do `target` guarda as dependências, e não o nosso código.** O
# Cargo decide o que recompilar pela data dos arquivos, e um código copiado
# com datas antigas (um `git archive`, um `.tar.gz`) seria tomado por mais
# velho que o que está no cache: medido aqui, a imagem saiu com o
# `seele-proto` de uma compilação anterior e não fechou. O `touch` nos fontes
# do workspace força o nosso código a recompilar sempre; as dependências de
# terceiros, que são a maior parte do tempo, continuam no cache.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/codigo/target \
    if [ -n "$SEELE_VERSAO" ]; then export SEELE_VERSAO; else unset SEELE_VERSAO; fi \
 && find crates apps xtask -type f -exec touch {} + \
 && cargo build --release --locked --bin seeled \
 && cp target/release/seeled /seeled

# ---------------------------------------------------------------- imagem
FROM debian:${DEBIAN}-slim

# Os certificados: os mods que alcançam a rede falam HTTPS (`mods::mundo`).
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd --system seele \
 && useradd --system --gid seele --home-dir /var/lib/seele --no-create-home \
        --shell /usr/sbin/nologin seele \
 && mkdir -p /var/lib/seele \
 && chown seele:seele /var/lib/seele \
 && chmod 0700 /var/lib/seele

COPY --from=compilacao /seeled /usr/local/bin/seeled

ENV SEELE_DB=/var/lib/seele/seele.db
WORKDIR /var/lib/seele
USER seele
VOLUME ["/var/lib/seele"]
EXPOSE 8383/udp

# O `seeled` ouve o SIGTERM do `docker stop` e avisa quem está dentro antes de
# fechar (`sinal_de_encerrar`, 3 s, abaixo dos 10 s do Docker).
STOPSIGNAL SIGTERM

# O programa é o ponto de entrada, e o servidor cego anunciado no ponto de
# encontro (ADR 0079: o código e o nome o acham), o comando padrão. Assim os
# subcomandos rodam pela mesma imagem:
#   docker compose run --rm seele convite --dono dono
#   docker compose run --rm seele backup /var/lib/seele/copia
ENTRYPOINT ["/usr/local/bin/seeled"]
CMD ["--cego", "[::]:8383", "--anunciar"]
