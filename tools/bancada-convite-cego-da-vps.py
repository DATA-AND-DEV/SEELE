#!/usr/bin/env python3
"""A bancada do convite cego da VPS: **a namorada entra pelo link do navegador**
(relato do dono, 05/12, app 2.0.4: «num servidor cego eu não consigo pegar o
link rápido nem o link de navegador»; e o caso que o coordenador pediu: o dono
manda à namorada UM link do navegador para ela entrar no servidor cego da VPS
dele, só por convite, sem app).

**O servidor é montado como a frota monta** (`seele_frota::agente::executor`):
num banco novo, `seeled portaria ligar` e `seeled convite --dono --endereco`
antes da primeira subida, e a subida com `--cego --proprietario <impressão da
chave do dono> <endereço> --anunciar --mods <pasta>`. O anúncio vai a um
`seele-encontro` de verdade, local (`$SEELE_ENCONTRO`), para o link curto
(`#CÓDIGO`) achar o servidor como acha o de produção.

**O dono é o app**: `dono_cego_da_bancada` (exemplo do `seele-conformance`)
entra pela ponte do app (`seele_ffi::Connection`) com a chave do dono, cria a
primeira chave do grupo, escreve, e cria o convite com a chave
(`criar_convite_cego`, o CRIAR LINK da seção CONVITES E SEGURANÇA). Depois sai:
a namorada entra **sem o dono conectado**.

**A namorada é a página de produção** (`cargo xtask pacote-web`), servida na
origem do produto (`https://<ORIGEM_DO_NAVEGADOR>`, pela rota do Playwright),
aberta **direto no link** como quem clica no link recebido, e entrando pelo
ENTRAR do diálogo que a carga abre. Nada fala com a internet.

O que se prova, no Chromium e no WebKit:

1. **o link curto do navegador** `https://<origem>/#CÓDIGO?convite=…&cego=…`
   entra, a página recebe a chave pelo envelope do convite e lê o que o dono
   escreveu;
2. **o link completo do navegador** `https://<origem>/#IP:PORTA?fp=…&convite=…
   &cego=…` (o `seele://` que o app 2.0.4 já dá, com o começo trocado) entra
   igual, e lê;
3. **sem convite** (`https://<origem>/#CÓDIGO`), a página não entra: o
   servidor é só por convite;
4. **o dono é o dono**: o servidor diz `proprietario` ao app do dono.

Com `--sem-cego-no-curto`, o link curto vai sem o `cego=` (como a página de
antes desta correção o lia): a página entra, mas **sem a chave**, e a mensagem
fica trancada. É a prova do defeito.

Uso:
    cargo build -p seele-server --bin seeled
    cargo build -p seele-encontro
    cargo build -p seele-conformance --example dono_cego_da_bancada
    cargo xtask pacote-web
    python3 tools/bancada-convite-cego-da-vps.py [--navegador chromium|webkit|ambos] [--capturas PASTA]

Precisa do Playwright do Python com o Chromium e o WebKit. Sai com 1 se algo
reprovar.
"""

import argparse
import contextlib
import json
import pathlib
import re
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request

from playwright.sync_api import sync_playwright

RAIZ = pathlib.Path(__file__).resolve().parent.parent
PRAZO_MS = 30_000
SEMENTE_DO_DONO = "11" * 32
MENSAGEM_DO_DONO = "vem pro servidor, amor"

TIPOS = {".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8",
         ".css": "text/css; charset=utf-8", ".wasm": "application/wasm", ".svg": "image/svg+xml",
         ".png": "image/png", ".json": "application/json", ".woff2": "font/woff2",
         ".webmanifest": "application/manifest+json"}

ESTADO = """() => {
  const sessao = sessaoDaPonte.atual;
  if (!sessao || sessao.acabou) return null;
  const retrato = sessao.retrato();
  const sala = retrato?.sala ?? retrato ?? {};
  return {
    cego: sala.cego ?? null,
    canais: (sala.channels ?? []).map((canal) => canal.id),
    personaliza: sala.may_customise_server ?? null,
  };
}"""

MENSAGENS = """async ([canal]) => {
  await invocarNaPonte("open_channel", { channel: canal });
  return (await invocarNaPonte("messages", {})).map((m) => ({ body: m.body, cego: m.cego ?? null }));
}"""

TENTATIVA = """async () => (await identidadeDaPagina()).ler()"""


def porta_livre(tipo=socket.SOCK_STREAM):
    with socket.socket(socket.AF_INET, tipo) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def origem_do_web_app():
    texto = (RAIZ / "crates/seele-proto/src/uri.rs").read_text(encoding="utf-8")
    achado = re.search(r'pub const ORIGEM_DO_NAVEGADOR: &str = "([^"]+)"', texto)
    if not achado:
        sys.exit("não achei a ORIGEM_DO_NAVEGADOR em crates/seele-proto/src/uri.rs")
    return "https://" + achado.group(1)


class Bancada:
    def __init__(self):
        self.falhas = []

    def confere(self, caso, condicao, detalhe=""):
        print(("  ok    " if condicao else "  FALHA ") + caso + ("" if condicao else f": {detalhe}"))
        if not condicao:
            self.falhas.append(f"{caso}: {detalhe}")
        return condicao


def esperar(pagina, funcao, args=None, prazo_ms=PRAZO_MS, intervalo=0.25):
    ate = time.monotonic() + prazo_ms / 1000
    valor = None
    while time.monotonic() < ate:
        try:
            valor = pagina.evaluate(funcao, args) if args is not None else pagina.evaluate(funcao)
        except Exception as falha:  # a página pode estar navegando
            valor = None
            print(f"    (esperando: {falha.__class__.__name__})")
        if valor:
            return valor
        time.sleep(intervalo)
    return valor


def esperar_no_registro(arquivo, padrao, prazo=20):
    ate = time.monotonic() + prazo
    while time.monotonic() < ate:
        texto = arquivo.read_text(errors="replace") if arquivo.exists() else ""
        achado = re.search(padrao, texto)
        if achado:
            return achado
        time.sleep(0.2)
    return None


def main():
    argumentos = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    argumentos.add_argument("--pacote", default=str(RAIZ / "target/pacote-web"))
    argumentos.add_argument("--seeled", default=str(RAIZ / "target/debug/seeled"))
    argumentos.add_argument("--encontro", default=str(RAIZ / "target/debug/seele-encontro"))
    argumentos.add_argument("--dono", default=str(RAIZ / "target/debug/examples/dono_cego_da_bancada"))
    argumentos.add_argument("--navegador", default="ambos", choices=["chromium", "webkit", "ambos"])
    argumentos.add_argument("--capturas", default=None, help="pasta das capturas de tela")
    argumentos.add_argument("--sem-cego-no-curto", action="store_true",
                            help="o link curto sem o cego= (a prova do defeito)")
    a = argumentos.parse_args()
    pacote = pathlib.Path(a.pacote)
    for caminho in (pacote / "index.html", pathlib.Path(a.seeled), pathlib.Path(a.encontro), pathlib.Path(a.dono)):
        if not caminho.exists():
            sys.exit(f"falta {caminho}: veja o «Uso» no começo deste arquivo")
    capturas = pathlib.Path(a.capturas) if a.capturas else None
    if capturas:
        capturas.mkdir(parents=True, exist_ok=True)
    origem = origem_do_web_app()
    navegadores = ["chromium", "webkit"] if a.navegador == "ambos" else [a.navegador]
    bancada = Bancada()

    with tempfile.TemporaryDirectory(prefix="convite-cego-vps-") as pasta, contextlib.ExitStack() as pilha:
        pasta = pathlib.Path(pasta)
        # ------------------------------------------------ o ponto de encontro
        porta_do_ponto = porta_livre(socket.SOCK_DGRAM)
        porta_do_sinal = porta_livre()
        ponto = f"127.0.0.1:{porta_do_ponto}"
        registro_do_ponto = open(pasta / "encontro.log", "w")
        do_ponto = subprocess.Popen([a.encontro, "--porta", str(porta_do_ponto), "--rede-local",
                                     "--sinal", f"127.0.0.1:{porta_do_sinal}", "--origem", origem],
                                    stdout=registro_do_ponto, stderr=subprocess.STDOUT)
        pilha.callback(do_ponto.wait)
        pilha.callback(do_ponto.terminate)
        if not esperar_no_registro(pasta / "encontro.log", r"sinal do navegador atendendo"):
            sys.exit("o seele-encontro não subiu:\n" + (pasta / "encontro.log").read_text())

        # ----------------------------------- o servidor, como a frota monta
        servidores = pasta / "servidores" / ("ab" * 16)
        servidores.mkdir(parents=True)
        banco = servidores / "seele.db"
        porta = porta_livre(socket.SOCK_DGRAM)
        endereco = f"127.0.0.1:{porta}"
        ambiente = {"SEELE_DB": str(banco), "PATH": "/usr/bin:/bin", "RUST_LOG": "info",
                    "SEELE_ENCONTRO": ponto}

        def seeled(*args):
            return subprocess.run([a.seeled, *args], cwd=servidores, env=ambiente,
                                  capture_output=True, text=True, check=True).stdout

        seeled("portaria", "ligar")
        achado = re.search(r"seele://\S+", seeled("convite", "--dono", "--endereco", endereco))
        if not achado:
            sys.exit("o seeled não deu o convite do dono")
        convite_do_dono = achado.group(0)
        impressao_do_dono = subprocess.run([a.dono, "impressao", SEMENTE_DO_DONO], capture_output=True,
                                           text=True, check=True).stdout.strip()
        registro = open(pasta / "seeled.log", "w")
        servidor = subprocess.Popen([a.seeled, "--cego", "--proprietario", impressao_do_dono, endereco,
                                     "--anunciar", "--mods", str(servidores)],
                                    cwd=servidores, env=ambiente, stdout=registro, stderr=subprocess.STDOUT)
        pilha.callback(servidor.wait)
        pilha.callback(servidor.terminate)
        if not esperar_no_registro(pasta / "seeled.log", r"anunciando no ponto"):
            sys.exit("o seeled não anunciou:\n" + (pasta / "seeled.log").read_text())
        time.sleep(1.5)

        casa_do_dono = pasta / "casa-do-dono"
        primeira_vez = [True]

        def convite_do_app():
            """O dono, pelo app, cria um convite com a chave. Uso único: um por entrada."""
            convite = convite_do_dono if primeira_vez[0] else "-"
            primeira_vez[0] = False
            saida = subprocess.run([a.dono, str(casa_do_dono), endereco, convite, SEMENTE_DO_DONO, MENSAGEM_DO_DONO],
                                   capture_output=True, text=True, timeout=90)
            if saida.returncode != 0:
                bancada.confere("o dono, pelo app, cria o convite", False, saida.stderr[-800:])
                return None
            criado = json.loads(saida.stdout.strip().splitlines()[-1])
            lista = criado.get("lista") or {}
            if lista.get("pessoas", 0) > 1:
                bancada.confere(f"o dono, de volta pelo app, vê {lista['pessoas']} pessoas na lista sem alarme",
                                not lista["duas_origens"] and lista["alarmes"] == 0, str(lista))
            return criado

        print("0. O dono entra pelo app e é o dono")
        primeiro = convite_do_app()
        if not primeiro:
            return relatar(bancada, pasta)
        bancada.confere("o servidor diz ao app do dono que ele é o proprietário", primeiro["proprietario"] is True, str(primeiro))
        bancada.confere("o retrato do dono deixa personalizar o servidor", primeiro["personaliza"] is True, str(primeiro))
        codigo = primeiro["codigo"]
        bancada.confere("o app sabe o código do servidor", bool(codigo), str(primeiro))
        convites = [primeiro]

        def link_curto(convite):
            cego = "" if a.sem_cego_no_curto else f"&cego={convite['segredo']}"
            return f"{origem}/#{codigo}?convite={convite['token']}{cego}"

        def link_completo(convite):
            return f"{origem}/#" + convite["link"].removeprefix("seele://")

        with sync_playwright() as pw:
            for nome in navegadores:
                print(f"\n== {nome}")
                tipo = getattr(pw, nome)
                navegador = tipo.launch()

                def contexto_do_produto():
                    contexto = navegador.new_context(viewport={"width": 1280, "height": 800})

                    def servir(rota):
                        url = rota.request.url
                        if url.startswith(f"{origem}/sinal-da-bancada"):
                            pedido = urllib.request.Request(f"http://127.0.0.1:{porta_do_sinal}/sinal/1",
                                                            data=rota.request.post_data_buffer, method="POST",
                                                            headers={"content-type": "text/plain", "origin": origem})
                            try:
                                with urllib.request.urlopen(pedido, timeout=10) as resposta:
                                    return rota.fulfill(status=resposta.status, content_type="text/plain; charset=utf-8",
                                                        body=resposta.read())
                            except urllib.error.HTTPError as falha:
                                return rota.fulfill(status=falha.code, body=falha.read())
                        nome_do_arquivo = url.removeprefix(origem).split("#")[0].split("?")[0].lstrip("/") or "index.html"
                        arquivo = (pacote / nome_do_arquivo).resolve()
                        if not str(arquivo).startswith(str(pacote.resolve())) or not arquivo.is_file():
                            return rota.fulfill(status=404, body="")
                        return rota.fulfill(status=200, content_type=TIPOS.get(arquivo.suffix, "application/octet-stream"),
                                            body=arquivo.read_bytes())

                    # Nada fala com a internet: só a origem do produto (servida
                    # daqui) e o loopback.
                    contexto.route("**/*", lambda rota: servir(rota) if rota.request.url.startswith(origem)
                                   else (rota.continue_() if re.match(r"^https?://(127\.0\.0\.1|localhost)(:\d+)?/", rota.request.url)
                                         else rota.abort()))
                    contexto.add_init_script("try { localStorage.setItem('seele.casca', 'larga'); } catch {}")
                    return contexto

                def abrir_pelo_link(link, quem):
                    contexto = contexto_do_produto()
                    pagina = contexto.new_page()
                    pagina.registro = []
                    pagina.on("console", lambda m: pagina.registro.append(f"{m.type}: {m.text}"))
                    pagina.on("pageerror", lambda e: pagina.registro.append(f"pageerror: {e}"))
                    pagina.goto(link)
                    pagina.wait_for_function("typeof identidadeDaPagina === 'function' && typeof pontoDoCodigoDoServidor === 'function'")
                    # O ponto da bancada no lugar do de produção (como a
                    # `codigo-do-servidor.cjs`): o sinal vai pela origem do
                    # produto, e a bancada o repassa ao local.
                    pagina.evaluate("([ponto, sinal]) => { window.pontoDoCodigoDoServidor = async () => ({ ponto, urlDoSinal: () => sinal }); }",
                                    [ponto, f"{origem}/sinal-da-bancada"])
                    pagina.quem = quem
                    return pagina

                def entrar_pelo_dialogo(pagina):
                    """O ENTRAR do diálogo que a carga do link abriu, como a pessoa faria."""
                    aberto = esperar(pagina, "() => { const c = document.getElementById('servidores-endereco'); return c && !document.getElementById('servidores').hidden && c.value ? c.value : null; }",
                                     prazo_ms=10_000)
                    if not aberto:
                        return None, "o diálogo não abriu com o link"
                    pagina.click("#servidores-forma button[type=submit]")
                    # A primeira entrada desta página pergunta o nome («Como
                    # você quer aparecer?»): a pessoa escreve e salva.
                    perfil = esperar(pagina, "() => { const p = document.getElementById('perfil'); return p && !p.hidden; }", prazo_ms=8_000)
                    if perfil:
                        pagina.fill("#perfil-apelido", pagina.quem)
                        pagina.click("#perfil-salvar")
                    return aberto, None

                def capturar(pagina, nome_da_captura):
                    if capturas:
                        pagina.screenshot(path=str(capturas / f"{nome}-{nome_da_captura}.png"))

                def provar_a_entrada(caso, link):
                    print(f"{caso}: {link[:90]}…")
                    pagina = abrir_pelo_link(link, "namorada")
                    capturar(pagina, f"{caso.split('.')[0]}-link-aberto")
                    alvo, erro = entrar_pelo_dialogo(pagina)
                    bancada.confere(f"[{nome}] {caso}: a carga do link oferece o servidor", alvo is not None, erro or "")
                    if alvo is None:
                        capturar(pagina, f"{caso.split('.')[0]}-sem-dialogo")
                        return None
                    estado = esperar(pagina, "() => { const e = (" + ESTADO + ")(); return e?.cego?.tem_a_chave ? e : null; }")
                    entrou = bancada.confere(f"[{nome}] {caso}: entra e recebe a chave pelo envelope do convite", bool(estado),
                                             f"{pagina.evaluate(ESTADO)} · tentativa: {pagina.evaluate(TENTATIVA)} · console: {pagina.registro[-6:]}")
                    if not entrou:
                        capturar(pagina, f"{caso.split('.')[0]}-falhou")
                        return pagina
                    canal = estado["canais"][0]
                    lidas = esperar(pagina, "async ([c]) => { const m = await (" + MENSAGENS + ")([c]); return m.some((x) => x.body === '" + MENSAGEM_DO_DONO + "') ? m : null; }", [canal])
                    bancada.confere(f"[{nome}] {caso}: lê o que o dono escreveu", bool(lidas), str(pagina.evaluate("async ([c]) => (" + MENSAGENS + ")([c])", [canal]))[:300])
                    bancada.confere(f"[{nome}] {caso}: não é dona", estado.get("personaliza") is not True, str(estado))
                    # **Sem alarme na lista** (o auto-registro do convite era uma
                    # segunda origem e acendia o vermelho na cara dela).
                    lista = esperar(pagina, "() => (" + ESTADO + ")()?.cego?.lista ?? null")
                    selo = pagina.evaluate("() => document.getElementById('cego-selo')?.dataset.alarme ?? null")
                    bancada.confere(f"[{nome}] {caso}: a lista de quem tem a chave não acende o alarme",
                                    bool(lista) and not pagina.evaluate("(l) => listaComAlarme(l)", lista) and selo != "sim",
                                    f"selo: {selo} · lista: {str(lista)[:500]}")
                    time.sleep(1.0)
                    capturar(pagina, f"{caso.split('.')[0]}-dentro")
                    return pagina

                # 1. o link curto do navegador
                pagina = provar_a_entrada("1. link curto do navegador", link_curto(convites.pop()))
                if pagina:
                    pagina.context.close()
                # 2. o link completo do navegador (o seele:// do app 2.0.4, com o começo trocado)
                convite = convite_do_app()
                if convite:
                    pagina = provar_a_entrada("2. link completo do navegador", link_completo(convite))
                    if pagina:
                        pagina.context.close()
                # 3. sem convite: não entra
                print("3. sem convite")
                pagina = abrir_pelo_link(f"{origem}/#{codigo}", "de-fora")
                alvo, erro = entrar_pelo_dialogo(pagina)
                time.sleep(6)
                estado = pagina.evaluate(ESTADO)
                tela = pagina.evaluate("() => ({ erro: document.getElementById('servidores-erro')?.textContent ?? null, tentativa: null })")
                bancada.confere(f"[{nome}] 3. sem convite, a página não entra no servidor só por convite",
                                not (estado and (estado.get("cego") or {}).get("tem_a_chave")) and not (estado and estado.get("canais")),
                                f"{estado} · {tela} · console: {pagina.registro[-6:]}")
                print(f"    (o que a página disse: {pagina.evaluate(TENTATIVA)} · {tela} · {[r for r in pagina.registro if 'Refused' in r or 'recus' in r.lower()][-2:]})")
                capturar(pagina, "3-sem-convite")
                pagina.context.close()
                navegador.close()
                # o próximo navegador usa um convite novo
                if nome != navegadores[-1]:
                    proximo = convite_do_app()
                    if proximo:
                        convites.append(proximo)
        return relatar(bancada, pasta)


def relatar(bancada, pasta):
    if bancada.falhas:
        print("\nREPROVOU:\n  " + "\n  ".join(bancada.falhas))
        for nome in ("seeled.log", "encontro.log"):
            registro = pasta / nome
            if registro.exists():
                print(f"\núltimas linhas do {nome}:\n" + "\n".join(registro.read_text(errors="replace").splitlines()[-25:]))
        return 1
    print("\no convite cego da VPS pelo link do navegador: tudo certo")
    return 0


if __name__ == "__main__":
    sys.exit(main())
