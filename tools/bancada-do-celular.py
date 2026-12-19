#!/usr/bin/env python3
"""A bancada do celular: a casca de verdade num navegador, com o que um celular reprova.

**Por que isto existe.** Os guardas de `apps/seele-app/tests/celular.rs` leem os
`celular-*` como texto: cada regra começa pela marca, cada script é inerte sem
ela, nenhum chama o `invoke`. Nenhum deles **desenha** a casca, e as duas
promessas que mais importam só se veem desenhadas:

- **o desktop não muda** (G3): com os arquivos do celular carregados e sem a
  marca, a sessão do desktop é igual pixel a pixel à da `ui/` sem eles. A
  comparação roda no Chromium (o motor do WebView2 do Windows) e no WebKit (o
  substituto do WKWebView do Mac e do WebKitGTK do Linux), cada motor contra
  ele mesmo;
- **o celular cabe no aparelho**: a 390 × 844 e a 360 × 800, nada rola de lado
  fora de um trilho marcado, todo controle tem 44 de alvo, todo campo tem letra
  de 16, o toque duplo não amplia e a pinça continua, nada fica na ilha nem na
  barra de gestos, nenhum texto passa da caixa, todo texto tem contraste, e o
  núcleo (MUDO, SURDO, SAIR…) tem a mesma cor com e sem o tema do servidor.

As medidas são as do protótipo (`spikes/casca-do-celular/fotos.py`), portadas
para a casca de verdade. O spec é
`docs/superpowers/specs/2026-10-09-0.16-celular-design.md`, §9.

**A cópia.** Como `tools/carga-da-casca.py`, a bancada copia a `ui/` para uma
pasta temporária e põe o duble do Tauri na cópia. Os pontos de extensão que
ainda não estão no produto (spec, §9.4) são injetados só na cópia, pela tabela
`PONTOS_INJETADOS`. Quando um deles entra no produto, a bancada reprova até a
injeção dele sair da tabela, no mesmo commit.

**O que já se mediu, e não se tenta de novo.**

- **O `fetch` não lê arquivo em `file://`** (medido em 10/10). O Chromium e o
  WebKit recusam, com ou sem `--allow-file-access-from-files`; o
  `XMLHttpRequest` só passa no Chromium com a bandeira. A casca usa o `fetch`
  porque a página de verdade vem de https: um caso que dependa dele (o enlace da
  entrada lê o `marca-simbolo.svg`) pede `Caso(http=True)`, e a cópia é servida
  em 127.0.0.1 numa porta efêmera, que não disputa a 8384. No WebKit a mesma
  origem local serve todos os casos: o manifesto e o módulo da página também
  precisam dela, mesmo sem convite. Nenhuma proteção do app é desligada.
- **Visível é o que o `checkVisibility()` diz** (regra da bancada desde 10/10).
  Num `<details>` fechado o conteúdo some por `content-visibility`, e o
  `getBoundingClientRect` ainda o mede com altura: uma conferência só pela caixa
  dava como à vista a falha escrita num registro fechado, e a reversão passava.
  Toda conferência nova de «está à vista» usa o `checkVisibility()`, e não só a
  caixa.
- **O Ed25519 e o IndexedDB funcionam em `file://`** no Chromium da bancada
  (medido em 10/10, com a identidade de verdade da F4).

Uso:
    python3 tools/bancada-do-celular.py /tmp/bancada
    python3 tools/bancada-do-celular.py /tmp/bancada --so sessao-entrou
    python3 tools/bancada-do-celular.py /tmp/bancada --so g3

Precisa do Playwright com o Chromium e o WebKit (`python3 -m pip install
playwright` e `python3 -m playwright install chromium webkit`) e do Pillow. Sai
com 1 se algo reprovar.
"""

import argparse
import contextlib
import dataclasses
import functools
import http.server
import importlib.util
import io
import json
import pathlib
import re
import shutil
import sys
import tempfile
import threading
import time
from typing import Callable

from PIL import Image, ImageChops
from playwright.sync_api import Error as ErroDoPlaywright
from playwright.sync_api import Page, sync_playwright

RAIZ = pathlib.Path(__file__).resolve().parent.parent
UI = RAIZ / "apps" / "seele-app" / "ui"

_spec = importlib.util.spec_from_file_location("carga", RAIZ / "tools" / "carga-da-casca.py")
carga = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(carga)

# A marca, como a ponte da F4 a escreve na carga (spec, §9.2): a escolha
# guardada à mão primeiro (`localStorage["seele.casca"]`, num `try`), e o
# critério do aparelho depois, que aqui é a casca que o caso pede.
MARCA = ('<script>{{ let casca = "{}"; try {{ const escolhida = localStorage.getItem("seele.casca");'
         ' if (escolhida === "celular" || escolhida === "larga") casca = escolhida; }} catch {{}}'
         ' document.documentElement.dataset.casca = casca; }}</script>\n')


@dataclasses.dataclass(frozen=True)
class Ponto:
    """Um ponto de extensão do spec (§9.4) que ainda não está no produto."""

    nome: str
    arquivo: str
    # O texto do produto depois do qual o ponto entra; `None` é o fim do arquivo.
    ancora: str | None
    injetado: str
    # O que, achado no arquivo do produto, quer dizer que o ponto já entrou.
    sinal: str
    # Se o ponto troca a âncora, em vez de entrar depois dela.
    troca: bool = False


# Vazia desde a nona integração: o P1 e o P5 a P8 entraram no produto, e o P9 e
# o P10 já entram nele direto. Fica para o próximo ponto que precisar esperar.
PONTOS_INJETADOS: list[Ponto] = []

# As áreas seguras de um iPhone em retrato (a ilha em cima, a barra de gestos
# embaixo) e de um Android comum, com a barra de navegação por gestos.
APARELHOS = {
    "390": {"largura": 390, "altura": 844, "topo": 59, "pe": 34},
    "360": {"largura": 360, "altura": 800, "topo": 24, "pe": 24},
    # Um tablet, ou a casca do celular escolhida à mão numa tela grande.
    "1280": {"largura": 1280, "altura": 800, "topo": 0, "pe": 0, "celular": False},
    # O iPhone deitado: a ilha vai para o lado, e a barra de gestos fica embaixo.
    "deitado": {"largura": 844, "altura": 390, "topo": 0, "pe": 21},
    # Um computador, com mouse: a casca larga (D-web-3).
    "1440": {"largura": 1440, "altura": 900, "topo": 0, "pe": 0, "celular": False, "toque": False},
}

# Os temas de teste, aplicados pelo produto (`temaDosMods`), e não à mão. São os
# do protótipo: PAPEL e PROFUNDO são os do ESTILO, o claro inverte o fundo, e o
# hostil é o caso do §8 do spec, com o acento igual ao fundo. No hostil mede-se
# só o núcleo: a API 6 o recusa pelos pares, e a bancada o aplica por baixo dela
# para ver que o núcleo aguenta mesmo assim.
TEMAS = {
    "papel": {"fundo": "#12100e", "painel": "#1b1815", "texto": "#f2ece0", "apagado": "#a2988a",
              "acento": "#c9a227", "borda": "#4a423a", "densidade": "confortavel", "fonte": "sans",
              "arredondamento": 4, "brilho": False},
    "profundo": {"fundo": "#03060b", "painel": "#081019", "texto": "#dbe7f2", "apagado": "#7e94ab",
                 "acento": "#38bdf8", "borda": "#1f3347", "densidade": "compacta", "fonte": "mono",
                 "arredondamento": 8, "brilho": True},
    "hostil": {"fundo": "#050403", "painel": "#0a0806", "texto": "#eae3cf", "apagado": "#908574",
               "acento": "#050403", "borda": "#241f19", "densidade": "compacta", "fonte": "mono",
               "arredondamento": 0, "brilho": False},
    "claro": {"fundo": "#f2ece0", "painel": "#e6dfcf", "texto": "#12100e", "apagado": "#574e43",
              "acento": "#a83a10", "borda": "#b8ad9a", "densidade": "confortavel", "fonte": "mono",
              "arredondamento": 4, "brilho": False},
}

# **E os acentos que o texto nomeia** (`tema.nucleo` do `v6.json`: «um guarda
# prova que acento #331704, #050403 e #0a0806 não mudam o #veredito, o
# #botao-mudo apertado, o #voz-mudo e o #voz-sair»; a auditoria, tabela 8). Os
# temas de cima não usavam dois deles. Lidos do texto, cada um sobre o hostil.
ACENTOS_DO_TEXTO = [a.lower() for a in re.findall(r"#[0-9a-fA-F]{6}", json.loads((RAIZ / "api" / "v6.json").read_text())["tema"]["nucleo"])]
if len(ACENTOS_DO_TEXTO) != 3:
    raise SystemExit(f"o tema.nucleo do v6.json não nomeia mais três acentos: {ACENTOS_DO_TEXTO}")
for _acento in ACENTOS_DO_TEXTO:
    TEMAS[f"acento-{_acento[1:]}"] = {**TEMAS["hostil"], "acento": _acento}


def montar(destino: pathlib.Path, *, celular: bool, marca: str | None) -> pathlib.Path:
    """Uma cópia da `ui/` com o duble, e com ou sem os arquivos das cascas do navegador.

    `celular=False` é o desktop de antes do celular: sem nenhum `celular-*` nem
    `larga-*`, sem as linhas que os carregam e sem os pontos injetados. É o
    termo de comparação do G3.
    """
    pasta = destino / "ui"
    shutil.copytree(UI, pasta)
    pagina = pasta / "index.html"
    if celular:
        for ponto in PONTOS_INJETADOS:
            arquivo = pasta / ponto.arquivo
            texto = arquivo.read_text()
            if ponto.sinal in texto:
                raise SystemExit(
                    f"o {ponto.nome} já está no produto ({ponto.arquivo}): tire a injeção dele de "
                    "PONTOS_INJETADOS, no mesmo commit"
                )
            if ponto.ancora is None:
                texto += ponto.injetado
            else:
                if texto.count(ponto.ancora) != 1:
                    raise SystemExit(f"a âncora do {ponto.nome} mudou em {ponto.arquivo}; a bancada precisa dela")
                texto = texto.replace(ponto.ancora, ponto.injetado if ponto.troca else ponto.ancora + ponto.injetado)
            arquivo.write_text(texto)
    else:
        for arquivo in pasta.iterdir():
            if arquivo.name.startswith(("celular-", "larga-")):
                arquivo.unlink()
        texto = re.sub(r'<link rel="stylesheet" href="(?:celular|larga)-[^"]+">\n', "", pagina.read_text())
        texto = re.sub(r'<script src="(?:celular|larga)-[^"]+"></script>\n', "", texto)
        # Fora dos comentários: a marcação da 0.19 cita os arquivos das cascas em
        # comentário («o nome vem do perfil (`larga-casca.js`)»), e o que a
        # cópia do desktop não pode ter é uma carga — `<script>` ou `<link>`.
        carregado = re.sub(r"<!--.*?-->", "", texto, flags=re.S)
        assert "celular-" not in carregado and "larga-" not in carregado, "sobrou uma casca do navegador na cópia do desktop"
        pagina.write_text(texto)

    texto = pagina.read_text()
    if marca:
        texto = texto.replace("<head>", "<head>\n" + MARCA.format(marca), 1)
    corte = texto.index("<script src=")
    # O duble montado pela carga, com todo marcador preenchido e nenhum
    # sobrando: a bancada não repete as trocas (ver `carga.duble_montado`).
    pagina.write_text(texto[:corte] + carga.duble_montado() + texto[corte:])
    return pagina


def entrar(pg: Page) -> None:
    """Da carga à sessão, pelo link, como o celular entra: sem HOSPEDAR AQUI."""
    pg.wait_for_function("typeof conectar === 'function'")
    pg.wait_for_timeout(600)
    pg.evaluate("conectar('127.0.0.1:8383', 'rafa', null)")
    pg.wait_for_function("!document.getElementById('auth-botao').hidden || !document.getElementById('tela-sessao').hidden")
    pg.evaluate("(() => { const b = document.getElementById('auth-botao'); if (b && !b.hidden) b.click(); })()")
    pg.wait_for_function("!document.getElementById('tela-sessao').hidden")
    pg.wait_for_timeout(1200)
    # O aviso de fone é um aviso de uma vez, e a foto é da sessão.
    pg.evaluate("document.getElementById('aviso-fone').hidden = true")


# A foto do G3 é a da página parada: tirada de novo até saírem FOTOS_IGUAIS
# seguidas iguais, pixel a pixel, com ENTRE_FOTOS_MS entre uma e outra, e no
# máximo por TETO_DA_FOTO_MS.
#
# **O que se mediu (12/11/2026, no Chromium, num Mac), e por que três.** A
# espera fixa de 1,5 s que havia aqui supunha que a barra da janela «assenta
# depois do `entrar`». Não é isso: uma foto atrás da outra por 5 a 6 s, em 30
# páginas, mostrou a página num estado quase o tempo todo e, de vez em quando,
# noutro por 0,05 a 0,54 s — a caixa (1308, 8, 1399, 15), nas bordas do
# minimizar e do maximizar —, voltando ao primeiro. O outro estado começa e
# acaba numa grade de meio segundo, a qualquer altura: aos 0,13 s, aos 3,06 s,
# aos 5,13 s depois do `entrar`. Uma espera fixa de qualquer tamanho cai
# dentro dele de vez em quando, e foi o que o runner do `ci.yml` pegou
# (execução 43264412497: «DIFERENTE em (1308, 8, 1399, 15)»). O WebKit não
# mostrou o segundo estado em 6 páginas. **O que o desenha não foi medido**: a
# página tem dois temporizadores nessa grade (o relógio da barra, de 1 s, e o
# `atualizar` da sessão, de 0,5 s), e isso é leitura, não medida.
#
# Duas fotos seguidas não bastam: mais juntas que 0,54 s, as duas cabem dentro
# do mesmo estado passageiro; mais afastadas, cabem em dois. Três, a 0,4 s uma
# da outra, cobrem 0,8 s: não cabem num estado que dura até 0,54 s, e um que
# alternasse a cada meio segundo nunca daria três iguais — a foto não assenta,
# e o G3 diz isso com a frase dele, em vez de culpar os arquivos do celular.
FOTOS_IGUAIS = 3
ENTRE_FOTOS_MS = 400
TETO_DA_FOTO_MS = 20_000


def foto_assentada(pg, caminho: pathlib.Path, teto_ms: int = TETO_DA_FOTO_MS, **opcoes) -> tuple[int, float, str | None]:
    """A foto da página parada, gravada em `caminho`.

    Devolve quantas fotos tirou, quanto levou e, se o teto venceu sem
    `FOTOS_IGUAIS` seguidas iguais, onde a página mudou por último (`None`
    quando assentou). A última foto é gravada nos dois casos: é ela que quem lê
    o artefato vai querer ver.
    """
    comeco = time.monotonic()
    anterior = None
    iguais = 0
    fotos = 0
    mudou_em = None
    while True:
        bruta = pg.screenshot(**opcoes)
        fotos += 1
        atual = Image.open(io.BytesIO(bruta)).convert("RGB")
        caixa = None if anterior is None else ImageChops.difference(anterior, atual).getbbox()
        if caixa is not None:
            mudou_em = f"{caixa}, na foto {fotos}"
        iguais = 1 if anterior is None or caixa is not None else iguais + 1
        levou = time.monotonic() - comeco
        if iguais >= FOTOS_IGUAIS:
            caminho.write_bytes(bruta)
            return fotos, levou, None
        if levou * 1000 >= teto_ms:
            caminho.write_bytes(bruta)
            return fotos, levou, mudou_em or "em nenhuma foto, e o teto venceu antes da terceira"
        anterior = atual
        pg.wait_for_timeout(ENTRE_FOTOS_MS)


class _PaginaDeMentira:
    """Uma página que só sabe tirar foto: um ponto da cor de cada letra do roteiro,
    na ordem, e a última para sempre. Para `conferir_a_foto_assentada`."""

    CORES = {"A": (10, 10, 10), "B": (14, 10, 10)}

    def __init__(self, roteiro: str, repete: bool = False):
        self.roteiro, self.repete, self.tiradas = roteiro, repete, 0

    def screenshot(self, **_opcoes) -> bytes:
        ultima = len(self.roteiro) - 1
        letra = self.roteiro[self.tiradas % len(self.roteiro) if self.repete else min(self.tiradas, ultima)]
        self.tiradas += 1
        saida = io.BytesIO()
        Image.new("RGB", (4, 4), self.CORES[letra]).save(saida, format="PNG")
        return saida.getvalue()

    def wait_for_timeout(self, _ms: int) -> None:
        """Não espera: o roteiro anda por foto, e não por relógio."""


def conferir_a_foto_assentada(temporaria: pathlib.Path) -> list[str]:
    """A `foto_assentada` contra uma página de mentira, antes de o G3 confiar nela.

    O estado passageiro que se mediu na página de verdade (ver `FOTOS_IGUAIS`)
    não aparece em toda rodada, e nesta máquina a espera fixa de antes passou
    16 vezes em 16: sem isto, voltar a uma foto só, ou a duas, não reprovaria
    nada aqui. O roteiro é o que se mediu: o estado de sempre (A), o
    passageiro por duas fotos (B), e o de sempre de novo.
    """
    falhas = []
    temporaria.mkdir(parents=True, exist_ok=True)
    foto = temporaria / "foto-assentada.png"

    pagina = _PaginaDeMentira("ABBAAA")
    tiradas, _levou, mudou = foto_assentada(pagina, foto)
    cor = Image.open(foto).convert("RGB").getpixel((0, 0))
    if mudou is not None or cor != _PaginaDeMentira.CORES["A"] or tiradas != 6:
        falhas.append(
            f"G3: a foto assentada parou no estado passageiro: de A, B, B, A, A, A ela devolveu {cor} "
            f"na foto {tiradas} (mudou: {mudou}), e o certo é o A da sexta, a terceira igual seguida")

    pagina = _PaginaDeMentira("AB", repete=True)
    tiradas, _levou, mudou = foto_assentada(pagina, foto, teto_ms=30)
    if mudou is None:
        falhas.append(
            f"G3: a foto assentada deu por parada uma página que alterna a cada foto ({tiradas} fotos): "
            "o teto tem de vencer, e o G3 tem de dizer que a página não parou")
    return falhas


def g3(p, saida: pathlib.Path, temporaria: pathlib.Path) -> list[str]:
    """O desktop igual pixel a pixel com os arquivos das cascas do navegador."""
    falhas = conferir_a_foto_assentada(temporaria / "foto-assentada")
    for motor in (p.chromium, p.webkit):
        navegador = motor.launch()
        fotos = {}
        for nome, celular in (("desktop-sem-celular", False), ("desktop-com-celular", True)):
            pagina = montar(temporaria / motor.name / nome, celular=celular, marca=None)
            ctx = navegador.new_context(viewport={"width": 1440, "height": 900}, reduced_motion="reduce", locale="pt-BR")
            pg = ctx.new_page()
            erros = []
            pg.on("pageerror", lambda e: erros.append(str(e)[:200]))
            pg.goto(f"file://{pagina}")
            entrar(pg)
            # **A foto é a da página parada** (`foto_assentada`, e o que se
            # mediu está ao lado dela). Em 31/10 havia aqui uma espera fixa de
            # 1,5 s: sem ela, duas fotos em cinco diferiam em 33 pixels de 1 a
            # 4 níveis nas bordas do minimizar e do maximizar (1308–1399 ×
            # 8–15), igual na base `d79ef846` e com as duas cópias idênticas, e
            # com ela oito em oito saíram iguais. No runner do `ci.yml` não
            # bastou. A comparação continua pixel a pixel, e sem máscara nova.
            fotos[nome] = saida / f"g3-{nome}-{motor.name}.png"
            tiradas, levou, ainda_difere = foto_assentada(
                pg, fotos[nome], animations="disabled",
                mask=[pg.locator("#barra-relogio"), pg.locator("#tel-uptime")])
            print(f"G3 ({motor.name}, {nome}): a foto",
                  f"assentou em {tiradas} fotos, {levou:.1f} s" if ainda_difere is None
                  else f"NÃO assentou em {tiradas} fotos, {levou:.1f} s")
            if ainda_difere is not None:
                falhas.append(
                    f"G3 ({motor.name}, {nome}): a página não parou em {TETO_DA_FOTO_MS // 1000} s "
                    f"({tiradas} fotos sem {FOTOS_IGUAIS} seguidas iguais; a última mudança foi em "
                    f"{ainda_difere}): a comparação abaixo é de uma página que ainda muda")
            if celular and pg.evaluate("typeof CELULAR !== 'undefined'"):
                falhas.append(f"G3 ({motor.name}): sem a marca, um script do celular rodou e deixou CELULAR")
            if erros:
                falhas.append(f"G3 ({motor.name}, {nome}): erros {erros}")
            ctx.close()
        navegador.close()
        a = Image.open(fotos["desktop-sem-celular"]).convert("RGB")
        b = Image.open(fotos["desktop-com-celular"]).convert("RGB")
        caixa = ImageChops.difference(a, b).getbbox()
        print(f"G3 ({motor.name}): o desktop com os arquivos do celular, sem a marca:",
              "IGUAL pixel a pixel" if caixa is None else f"DIFERENTE em {caixa}")
        if caixa is not None:
            falhas.append(f"G3 ({motor.name}): o desktop mudou em {caixa}")
    return falhas


# --------------------------------------------------------------- as medidas

MEDIR = r"""
([topo, pe, raiz]) => {
  const W = innerWidth, H = innerHeight;
  // **Só do leitor de tela** é fora da vista: a caixa de 1 px recortada por
  // `clip-path: inset(50%)` (o rótulo do compositor da 0.19, `.compor-rotulo`)
  // não desenha nada, e o filho dela «passava» da tela sem ser visto.
  const soDoLeitor = (e) => { for (let p = e; p; p = p.parentElement) if (getComputedStyle(p).clipPath === "inset(50%)") return true; return false; };
  const vis = (e) => { const r = e.getBoundingClientRect(); const s = getComputedStyle(e);
    return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none" && !e.closest("[hidden]") && !soDoLeitor(e); };
  const nome = (e) => (e.id ? "#" + e.id : e.tagName.toLowerCase() + (typeof e.className === "string" && e.className ? "." + e.className.trim().split(/\s+/)[0] : ""))
    + " «" + (e.getAttribute("aria-label") || e.textContent || e.placeholder || "").trim().replace(/\s+/g, " ").slice(0, 28) + "»";
  // Só um trilho marcado rola de lado: um painel com `overflow-y: auto` tem
  // `overflow-x: auto` computado também, e contar isso como trilho escondia
  // todo transbordo dentro de um painel que rola.
  const rolaX = (e) => !!e.parentElement?.closest("[data-rola-de-lado]");
  const rolaY = (e) => { for (let p = e.parentElement; p; p = p.parentElement) { const s = getComputedStyle(p);
      if (/(auto|scroll)/.test(s.overflowY) && p.scrollHeight > p.clientHeight) return true; } return false; };
  // O que se mede: a página inteira, ou só a parte que a tarefa já desenhou
  // para o celular (as outras ainda são do desktop). A largura do documento é
  // medida sempre na página inteira.
  const todos = [...document.querySelectorAll(raiz)].flatMap((r) => [r, ...r.querySelectorAll("*")]).filter(vis);
  const vaza = todos.filter((e) => { const r = e.getBoundingClientRect(); return (r.right > W + 1 || r.left < -1) && !rolaX(e); })
    .filter((e) => ![...e.children].some((c) => vis(c) && c.getBoundingClientRect().right > W + 1));
  const tocavel = (e) => { const r = e.getBoundingClientRect(); const x = Math.min(Math.max(r.left + r.width / 2, 1), W - 1), y = r.top + r.height / 2;
      if (y < 0 || y > H) return false; const alvo = document.elementFromPoint(x, y); return alvo && (e === alvo || e.contains(alvo)); };
  const controles = todos.filter((e) => e.matches("button, a[href], input:not([type=hidden]), select, textarea, summary, [role=button]")).filter(tocavel);
  const pequenos = controles.filter((e) => { const r = e.getBoundingClientRect(); return (r.width < 44 || r.height < 44) && !e.matches("input[type=range]"); });
  // A letra de um campo (regioes.compositor.celular.forma, «campos de 16 px»):
  // abaixo de 16 o Safari do iOS amplia a página inteira ao focar o campo.
  const letraMiuda = todos.filter((e) => e.matches("input:not([type=hidden], [type=range], [type=checkbox], [type=radio]), textarea, select")
      && parseFloat(getComputedStyle(e).fontSize) < 16);
  const temTexto = (e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
  const naIlha = todos.filter((e) => (controles.includes(e) || temTexto(e)) && e.getBoundingClientRect().top < topo - 1 && e.getBoundingClientRect().bottom > 0 && !rolaY(e))
    .map((e) => nome(e) + " y=" + Math.round(e.getBoundingClientRect().top));
  const naBarra = todos.filter((e) => (controles.includes(e) || temTexto(e)) && e.getBoundingClientRect().bottom > H - pe + 1 && e.getBoundingClientRect().top < H && !rolaY(e))
    .map((e) => nome(e) + " fim=" + Math.round(e.getBoundingClientRect().bottom));
  // **O que passa é texto, ou um filho**, e não um enfeite: o `scrollWidth`
  // conta também um `::after` posto para fora de propósito (o selo de quem
  // fala, 5 px fora do canto do avatar, na 0.19), que nada tem de texto. O
  // transbordo só conta quando um nó de verdade (texto ou elemento) passa da
  // caixa de conteúdo; um pseudo-elemento não é nó, e fica de fora.
  const passaDaCaixa = (e) => { const r = e.getBoundingClientRect(), s = getComputedStyle(e);
    const esq = r.left + e.clientLeft + parseFloat(s.paddingLeft) - 1;
    const dir = r.left + e.clientLeft + e.clientWidth - parseFloat(s.paddingRight) + 1;
    return [...e.childNodes].some((n) => { let b;
      if (n.nodeType === 3) { if (!n.textContent.trim()) return false; const g = document.createRange(); g.selectNodeContents(n); b = g.getBoundingClientRect(); }
      else if (n.nodeType === 1) b = n.getBoundingClientRect(); else return false;
      return b.width > 0 && (b.right > dir || b.left < esq); }); };
  const transborda = todos.filter((e) => temTexto(e) && !rolaX(e) && getComputedStyle(e).overflowX === "visible"
      && e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0 && passaDaCaixa(e))
    .map((e) => nome(e) + ` ${e.scrollWidth}>${e.clientWidth}`);
  // O contraste de todo texto visível contra o fundo opaco de verdade atrás
  // dele: 4,5:1, ou 3:1 para texto grande (WCAG 1.4.3). `color(srgb …)` vem em
  // 0–1 (o que um `color-mix` devolve), e `rgb(…)` em 0–255.
  const rgba = (c) => { const n = (c.match(/[\d.]+/g) || []).map(Number);
    return c.startsWith("color(srgb") ? n.map((v, i) => (i < 3 ? v * 255 : v)) : n; };
  const luzDe = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
  const fundoDe = (e) => { for (let p = e; p; p = p.parentElement) { const s = getComputedStyle(p);
      if (p.classList.contains("cel-capa") || s.backgroundImage !== "none" && !p.classList.contains("varredura")) return null;
      const c = rgba(s.backgroundColor); if (c.length >= 3 && (c.length < 4 || c[3] >= 0.99)) return c; } return [5, 4, 3]; };
  const baixo = [];
  for (const e of todos) {
    if (!temTexto(e) || e.closest("[aria-hidden='true']")) continue;
    const s = getComputedStyle(e); const cor = rgba(s.color); if (cor.length >= 4 && cor[3] < 0.99) continue;
    if (parseFloat(s.opacity) < 1) continue;
    const fundo = fundoDe(e); if (!fundo) continue;
    const [a, b] = [luzDe(cor), luzDe(fundo)].sort((x, y) => y - x); const razao = (a + 0.05) / (b + 0.05);
    const px = parseFloat(s.fontSize), grande = px >= 24 || (px >= 18.66 && Number(s.fontWeight) >= 700);
    if (razao < (grande ? 3 : 4.5)) baixo.push(nome(e) + ` ${razao.toFixed(2)}:1`);
  }
  return {
    contraste: [...new Set(baixo)].slice(0, 8),
    transborda: transborda.slice(0, 6),
    vaza: vaza.slice(0, 6).map((e) => nome(e) + " r=" + Math.round(e.getBoundingClientRect().right)),
    letraMiuda: letraMiuda.slice(0, 6).map((e) => nome(e) + " " + getComputedStyle(e).fontSize),
    // O zoom e os gestos (nucleo-de-confianca.celular[5]): o toque duplo não
    // amplia (touch-action da raiz), e a pinça continua (o viewport não a trava).
    gestos: (() => { const toque = getComputedStyle(document.documentElement).touchAction;
      const vista = document.querySelector("meta[name=viewport]")?.content ?? "";
      return toque === "manipulation" && !/user-scalable\s*=\s*(no|0)|maximum-scale\s*=\s*1(\.0*)?(\s|,|$)/.test(vista)
        ? null : `touch-action ${toque}, viewport «${vista}»`; })(),
    pequenos: pequenos.slice(0, 8).map((e) => { const r = e.getBoundingClientRect(); return nome(e) + ` ${Math.round(r.width)}x${Math.round(r.height)}`; }),
    naIlha: naIlha.slice(0, 6), naBarra: naBarra.slice(0, 6),
    larguraDoDocumento: document.documentElement.scrollWidth,
  };
}
"""

# O núcleo (spec, §6): a cor computada de cada peça, o contraste do texto e o da
# borda contra o fundo opaco mais próximo em volta (WCAG 1.4.11).
NUCLEO = r"""
() => {
  const rgb = (c) => (c.match(/[\d.]+/g) || []).slice(0, 3).map(Number);
  const luz = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
  const razao = (a, b) => { const [x, y] = [luz(rgb(a)), luz(rgb(b))].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
  const out = {};
  for (const id of ["voz-mudo", "voz-surdo", "voz-sair", "cel-selo-seguro", "cel-lugar-voce", "cel-linha-mods"]) {
    const el = document.getElementById(id);
    // O que não está na tela não tem borda contra nada: com a barra «Sua
    // chamada» recolhida (2.0.7, marco 3), o SOM e o SAIR só existem na chamada
    // aberta, e é lá (caso `chamada`) que o núcleo deles é medido.
    if (!el || el.closest("[hidden]") || !el.checkVisibility()) continue;
    const s = getComputedStyle(el);
    let em = el.parentElement;
    while (em && /rgba\(0, 0, 0, 0\)|transparent/.test(getComputedStyle(em).backgroundColor)) em = em.parentElement;
    const emVolta = em ? getComputedStyle(em).backgroundColor : "rgb(0, 0, 0)";
    out[id] = { cor: s.color, fundo: s.backgroundColor, borda: s.borderTopColor, emVolta,
                texto: Number(razao(s.color, s.backgroundColor).toFixed(2)),
                bordaContraFaixa: Number(razao(s.borderTopColor, emVolta).toFixed(2)) };
  }
  return out;
}
"""


def reprovacoes(m: dict, aparelho: dict, *, so_nucleo: bool) -> list[str]:
    """O que as medidas de uma foto reprovam."""
    motivos = []
    if not so_nucleo:
        if m["vaza"] or m["larguraDoDocumento"] > aparelho["largura"]:
            motivos.append(f"rola de lado: {m['vaza']} (documento com {m['larguraDoDocumento']} px)")
        if m["contraste"]:
            motivos.append(f"texto abaixo do contraste: {m['contraste']}")
        if m["transborda"]:
            motivos.append(f"texto passa da caixa: {m['transborda']}")
        if m["pequenos"]:
            motivos.append(f"alvos abaixo de 44: {m['pequenos']}")
        if m["letraMiuda"]:
            motivos.append(f"campos com a letra abaixo de 16: {m['letraMiuda']}")
        if m["gestos"]:
            motivos.append(f"o zoom e os gestos não são os do celular: {m['gestos']}")
        if m["naIlha"]:
            motivos.append(f"na ilha: {m['naIlha']}")
        if m["naBarra"]:
            motivos.append(f"na barra de gestos: {m['naBarra']}")
    for id_, n in m["nucleo"].items():
        if n["texto"] < 4.5:
            motivos.append(f"{id_}: texto {n['texto']}:1")
        if id_.startswith("voz-") and n["bordaContraFaixa"] < 3:
            motivos.append(f"{id_}: borda {n['bordaContraFaixa']}:1 contra o que está em volta")
    return motivos


def aplicar_tema(pg: Page, nome: str) -> None:
    """O tema de teste, pelo mesmo caminho que um MOD de tema usa no produto."""
    pg.evaluate(
        "(valores) => { temaDosMods.set('bancada', valores); escreverOTemaDaSessao(); }",
        TEMAS[nome],
    )
    escrito = pg.evaluate("document.getElementById('tela-sessao').style.getPropertyValue('--seele-negro-absoluto')")
    if escrito.strip().lower() != TEMAS[nome]["fundo"]:
        raise SystemExit(f"o tema {nome} não chegou a #tela-sessao: a bancada perdeu o caminho do tema")


# ---------------------------------------------------------------- os casos

@dataclasses.dataclass(frozen=True)
class Caso:
    """Um estado da casca do celular, e o que se confere nele.

    `levar` leva a página, já na sessão, ao estado, e devolve o que reprovou
    nele. `medir` liga as medidas do aparelho; um caso que ainda não tem a
    moldura do celular (o primeiro) não as liga, e `raiz` as restringe ao que já
    é do celular. `temas` repete o caso sob os temas de teste, com o núcleo
    comparado ao da foto sem tema.
    """

    levar: Callable[[Page], list[str]]
    medir: bool = True
    temas: tuple[str, ...] = ()
    # O seletor do que as medidas do aparelho leem. Os painéis que uma tarefa
    # ainda não adaptou ficam de fora, e entram quando a tarefa deles chegar.
    raiz: str = "body"
    # O texto do sistema (1 é o padrão; 1,5 é o tamanho grande de acessibilidade).
    escala: float = 1.0
    aparelhos: tuple[str, ...] = ("390", "360")
    # A casca do navegador: "celular", ou "larga" para o computador; vazia é o
    # desktop, com os arquivos das cascas carregados e inertes.
    marca: str = "celular"
    # Entrar na sessão antes do caso; um caso da entrada entra ele mesmo.
    entrar: bool = True
    # Servir a cópia por HTTP, e não por `file://`. A página de verdade vem de
    # uma origem https, e o `fetch` de um arquivo da `ui/` (o símbolo da marca,
    # para o enlace) não funciona em `file://`: medido em 10/10, o Chromium e o
    # WebKit recusam, com ou sem `--allow-file-access-from-files`.
    http: bool = False


# O que a página pede e a cópia da `ui/` não tem, de propósito. O `.wasm` sai do
# `cargo xtask web`, e não mora na `ui/`: a `identidadeDaPagina()` da F4 o pede
# na carga, falha, e a tela do celular segue sem ela (o `catch` do
# `celular-entrada.js`); os casos da entrada passam a identidade deles. O do
# servidor cego (`seele_web_cego.wasm`, ADR 0076) também sai do `xtask web`: a
# página o pede quando a sessão recebe o `CegoEstado`, e sem ele as mensagens
# cegas ficam trancadas (o `catch` de `compilarOCego`, em `cego-web.js`).
AUSENTES_NA_COPIA = frozenset({"seele_web.wasm", "seele_web_cego.wasm"})


@contextlib.contextmanager
def servida(pasta: pathlib.Path):
    """A cópia servida em 127.0.0.1, numa porta efêmera: nada disputa a 8384."""
    class Calado(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *_):
            pass

    class ComFila(http.server.ThreadingHTTPServer):
        # **A fila do `listen`**, que o `socketserver` deixa em 5. A página pede
        # uns setenta arquivos de uma vez, e o Chromium abre seis conexões em
        # paralelo: com a máquina ocupada, a linha que aceita as conexões
        # atrasa, a fila enche, e o sistema recusa a conexão seguinte
        # (`net::ERR_CONNECTION_RESET`). O script que não chegou não roda, e o
        # seguinte reprova lendo o que ele declarava: a reprovação que a F7
        # guardou em 15/10 («PONTE_NO_LUGAR_DO_TAURI is not defined»).
        # Medido: com a fila em 1 e carga, quatro rodadas em quatro reprovam
        # assim; com esta, nenhuma.
        request_queue_size = 128

    servidor = ComFila(("127.0.0.1", 0), functools.partial(Calado, directory=str(pasta)))
    fio = threading.Thread(target=servidor.serve_forever, daemon=True)
    fio.start()
    try:
        yield f"http://127.0.0.1:{servidor.server_address[1]}"
    finally:
        servidor.shutdown()
        servidor.server_close()


# ------------------------------------------------------------- a entrada
#
# A identidade de verdade (`criarIdentidadeDoNavegador`, da F4), com os dois
# pontos que ela recebe na criação trocados pelo caso: `analisar` (no produto,
# o `.wasm`) lê o estado pedido no fragmento, e `conectar` (no produto, a
# sessão pela ponte, 2.6) anota cada entrada e responde o que estiver na fila.
# Nada mais é duble: os estados, os desfechos, o token e o aceite são os dela.
IDENTIDADE_DO_CASO = r"""() => {
  const agora = Math.floor(Date.now() / 1000);
  const link = (extra = {}) => ({ link: { alvo: "198.51.100.7:8383", impressao: "3cbcfb02".repeat(8), versao: "1.0",
    ate: agora + 7 * 86400, hashes: ["sha-256:caso"], convite: "7K4MNPQRSTVWXYZ23456", ...extra } });
  const LINKS = {
    pronto: link(), vencido: link({ ate: agora - 60 }),
    incompleto: { erro: "SemImpressao" }, "outra-origem": { erro: "OutraOrigem" },
  };
  window.__conexoes = [];
  window.__respostas = [];
  window.__identidade = criarIdentidadeDoNavegador({
    analisar: (texto) => LINKS[texto.split("#")[1]] ?? { erro: "Desconhecido" },
    conectar: async (alvo, apelido, credencial) => {
      window.__conexoes.push({ endereco: alvo.endereco, apelido, credencial });
      const resposta = window.__respostas.shift();
      // «connect»: o connect do duble, como o da ponte fará na 2.6, com a
      // resposta inteira do desktop (a sessão, o veredito).
      if (resposta === "connect") {
        return window.__TAURI__.core.invoke("connect", { server: alvo.endereco, nickname: apelido, audio: true, joinSecret: credencial });
      }
      if (resposta === "espera") await new Promise((soltar) => { window.__soltarAConexao = soltar; });
      else if (resposta) throw resposta;
    },
    instalado: () => window.__instalado ?? true,
    // O relógio da identidade: o caso o adianta para ver os hashes guardados
    // vencerem (o LINK VENCIDO dos servidores deste aparelho).
    agora: () => window.__agora ?? Date.now(),
  });
}"""

ENTRADA_LIDA = r"""() => {
  const corpo = document.querySelector(".cel-entrada-corpo");
  const impressao = corpo.querySelector(".cel-entrada-impressao");
  const b = impressao?.getBoundingClientRect();
  return {
    titulo: corpo.querySelector("#cel-entrada-titulo")?.textContent.replace(/\s+/g, " ").trim() ?? null,
    avisos: [...corpo.querySelectorAll(".cel-entrada-aviso-titulo")].map((e) => e.textContent),
    grupos: impressao ? [...impressao.children].map((e) => e.textContent) : [],
    impressaoCabe: !impressao || b.right <= innerWidth,
    vaza: document.documentElement.scrollWidth > innerWidth,
    acoes: [...document.querySelectorAll(".cel-entrada-pe button")].map((e) => [e.textContent, Math.round(e.getBoundingClientRect().height)]),
    // O COPIAR O LINK mora no «Como instalar» do aviso da aba, que vem
    // fechado (f90a9084): abre-se, como a pessoa abriria, e mede-se.
    copiar: ((b) => { b?.closest("details")?.setAttribute("open", "");
      return b?.checkVisibility() ? [b.textContent, Math.round(b.getBoundingClientRect().height)] : null; })(corpo.querySelector(".cel-entrada-aviso-da-aba .cel-entrada-copiar")),
    campo: corpo.querySelector("#cel-entrada-apelido") ? { valor: corpo.querySelector("#cel-entrada-apelido").value,
      invalido: corpo.querySelector("#cel-entrada-apelido").getAttribute("aria-invalid") } : null,
    conexoes: window.__conexoes.length,
  };
}"""


def usar_a_entrada(pg: Page, **opcoes) -> None:
    """A tela com a identidade do caso. Os servidores deste aparelho são os da
    identidade (`conhecidos()` e `entrarNoConhecido`, da F4), guardados no
    IndexedDB pelas entradas que deram certo, e não uma lista do caso."""
    pg.evaluate("""(o) => CELULAR.ajudante("entrada").usar(window.__identidade, { link: o.link ?? null })""", opcoes)
    pg.wait_for_timeout(300)


def tocar_acao(pg: Page, texto: str) -> bool:
    """Toca a ação do pé da entrada que diz `texto`."""
    return tocar(pg, f".cel-entrada-pe button:text-is('{texto}')")


def entrada(pg: Page) -> list[str]:
    """A entrada (Tarefa 10; spec §2.1), da tela de início aos estados da
    «ENTRAR EM», sobre a identidade de verdade da F4.

    A tela de início lista os servidores deste aparelho com ENTRAR, tem COLAR UM
    LINK e a frase do hospedar com o BAIXAR O APP DO SEELE apontando para a
    `PAGINA_DO_APP`. Em cada estado: o título «ENTRAR EM <endereço>?», sem nome
    de servidor; a impressão em dezesseis grupos de quatro, sem passar da tela;
    o aviso do estado e as ações dele. **Nada conecta antes do toque em
    ENTRAR.** Termina na «ENTRAR EM» pronta, para a foto."""
    falhas = []
    pg.evaluate(IDENTIDADE_DO_CASO)
    usar_a_entrada(pg)
    f = pg.evaluate("FRASES_DO_CELULAR.entrada")
    # **O início do celular é a `.boot-caixa` de `#tela-boot` desde a 0.18**
    # (`5dfe9c59`; a mesma decisão de `area-util.cjs` e `entrada-simples.cjs`):
    # o painel «Conectar», com o campo do link e o CONECTAR, e a lista de
    # servidores do aparelho, que vem do `conhecidos` da ponte. A tela de início
    # própria do celular (`.cel-entrada` com a lista, COLAR UM LINK) não aparece.
    inicio = pg.evaluate("""() => {
        const v = (s) => { const e = document.querySelector(s); return !!e && e.checkVisibility(); };
        const alto = (s) => Math.round(document.querySelector(s)?.getBoundingClientRect().height ?? 0);
        const conectar = document.getElementById('botao-conectar');
        const r = conectar?.getBoundingClientRect();
        return { caixa: v('#tela-boot > .boot-caixa'), campo: v('#tela-boot .inicio-conectar input'), campoAlto: alto('#tela-boot .inicio-conectar input'),
                 conectar: !!conectar?.checkVisibility() && r.bottom <= innerHeight && r.right <= innerWidth, conectarAlto: Math.round(r?.height ?? 0),
                 celular: v('.cel-entrada'), vaza: document.documentElement.scrollWidth > innerWidth }; }""")
    # **O convite entra pela folha «Novo servidor»** (marco 2 da 2.0.7, «o
    # protótipo manda»): o Início tem «Entrar por convite», com 44, e ela abre
    # a folha com o campo e o «Conferir convite», os dois com 44.
    por_convite = ".cel-inicio-novo .cel-linha"
    if exigir_toque(pg, por_convite, falhas):
        pg.wait_for_timeout(300)
        inicio = pg.evaluate("""(linha) => {
            const v = (s) => { const e = document.querySelector(s); return !!e && e.checkVisibility(); };
            const alto = (s) => Math.round(document.querySelector(s)?.getBoundingClientRect().height ?? 0);
            const r = document.getElementById('entrar-mais-entrar')?.getBoundingClientRect();
            return { caixa: v('#tela-boot > .boot-caixa'), linhaAlta: alto(linha), folha: v('#entrar-mais'),
                     campo: v('#entrar-mais-campo'), campoAlto: alto('#entrar-mais-campo'),
                     conectar: v('#entrar-mais-entrar') && r.bottom <= innerHeight && r.right <= innerWidth, conectarAlto: Math.round(r?.height ?? 0),
                     celular: v('.cel-entrada'), vaza: document.documentElement.scrollWidth > innerWidth }; }""", por_convite)
        tocar(pg, "#adicionar-fechar")
        pg.wait_for_timeout(200)
    else:
        inicio.update(linhaAlta=0, folha=False)
    if not inicio["caixa"] or inicio["celular"]:
        falhas.append(f"o início do celular não é a caixa da entrada (o painel «Conectar»): {inicio}")
    if not inicio["folha"] or not inicio["campo"] or not inicio["conectar"] or min(inicio["linhaAlta"], inicio["campoAlto"], inicio["conectarAlto"]) < 44:
        falhas.append(f"o «Entrar por convite» do início não abre a folha com o campo e o «Conferir convite» à vista, com 44: {inicio}")
    if inicio["vaza"]:
        falhas.append("o início do celular rola de lado")

    e = f["estados"]
    titulo_sem_nome = pg.evaluate("FRASES_DO_CELULAR.entrada.entrarEm.tituloDe(null)")
    esperado = {
        "pronto": (None, [f["entrarEm"]["entrar"], f["entrarEm"]["agoraNao"]]),
        # Numa aba também se entra desde a 0.17.4 (`8284b642`, a identidade
        # persistente do navegador): ENTRAR e AGORA NÃO no pé; o COPIAR O LINK
        # mora no aviso da aba desde a design-celular (f90a9084, D4).
        "numa-aba": (e["numa-aba"]["titulo"], [f["entrarEm"]["entrar"], f["entrarEm"]["agoraNao"]]),
        "vencido": ("Este link venceu em", [f["entrarEm"]["servidores"]]),
        "incompleto": (e["incompleto"]["titulo"], [f["entrarEm"]["servidores"]]),
        "outra-origem": (e["outra-origem"]["titulo"], [f["entrarEm"]["servidores"]]),
    }
    for estado, (aviso, acoes) in esperado.items():
        pg.evaluate(f"window.__instalado = {'false' if estado == 'numa-aba' else 'true'}")
        usar_a_entrada(pg, link=f"https://pagina.invalid/#{'pronto' if estado == 'numa-aba' else estado}")
        lido = pg.evaluate(ENTRADA_LIDA)
        com_endereco = estado in ("pronto", "numa-aba", "vencido")
        # O título diz o servidor pelo nome quando o link o traz, e sem ele
        # «Entrar no servidor»: o endereço é detalhe técnico (f90a9084).
        if com_endereco and lido["titulo"] != titulo_sem_nome:
            falhas.append(f"{estado}: o título diz «{lido['titulo']}», e não «{titulo_sem_nome}»")
        if estado == "numa-aba" and (not lido["copiar"] or lido["copiar"][0] != e["numa-aba"]["copiar"] or lido["copiar"][1] < 44):
            falhas.append(f"numa-aba: o aviso da aba não tem o COPIAR O LINK à vista, com 44: {lido['copiar']}")
        if com_endereco and (len(lido["grupos"]) != 16 or any(len(g) != 4 for g in lido["grupos"])):
            falhas.append(f"{estado}: a impressão sai em {lido['grupos']}")
        if not lido["impressaoCabe"] or lido["vaza"]:
            falhas.append(f"{estado}: a impressão passa da tela, ou a página rola de lado")
        if aviso and not any(a.startswith(aviso) for a in lido["avisos"]):
            falhas.append(f"{estado}: o aviso diz {lido['avisos']}, e não «{aviso}…»")
        if [t for t, _ in lido["acoes"]] != acoes:
            falhas.append(f"{estado}: as ações são {lido['acoes']}, e não {acoes}")
        if any(alto < 44 for _, alto in lido["acoes"]):
            falhas.append(f"{estado}: uma ação tem menos de 44: {lido['acoes']}")
        if lido["conexoes"]:
            falhas.append(f"{estado}: a tela conectou antes do ENTRAR ({lido['conexoes']} entradas)")
    pg.evaluate("window.__instalado = true")
    falhas += conhecidos_de_verdade(pg, f)
    return falhas


def engrenagem_do_inicio(pg: Page) -> list[str]:
    """A engrenagem do início abre CONFIGURAÇÕES na tela inteira, mesmo depois
    de a janela mudar de tamanho.

    Num celular a janela muda de tamanho o tempo todo, sem ninguém pedir: a
    barra de endereço que recolhe, o giro, o teclado. O `encaixar()` de
    `celular-ajustes.js` media a sessão a cada `resize`, inclusive escondida,
    atrás do início: o topo dava 0, o pé dava 0, e a camada ganhava
    `bottom: <altura da tela>` — aberta pela engrenagem, ela tinha 0 de altura
    e a engrenagem parecia não fazer nada (0.19.0, aplicativo web no celular)."""
    falhas = []
    tamanho = pg.viewport_size
    # A barra de endereço recolhendo e voltando: dois `resize` de verdade.
    pg.set_viewport_size({"width": tamanho["width"], "height": tamanho["height"] - 56})
    pg.wait_for_timeout(100)
    pg.set_viewport_size(tamanho)
    pg.wait_for_timeout(100)
    # **Ajustes pelo lugar «Você»** (marco 2 da 2.0.7, «o protótipo manda»): a
    # faixa do alto com a engrenagem deu lugar ao trilho; a linha «Ajustes» da
    # folha «Você» aperta a mesma engrenagem.
    if not exigir_toque(pg, "#cel-lugar-voce", falhas):
        return falhas
    pg.wait_for_timeout(300)
    if not exigir_toque(pg, '.cel-lugar-corpo[data-lugar="voce"] [data-linha="ajustes"]', falhas):
        return falhas
    pg.wait_for_timeout(300)
    camada = pg.evaluate("""() => {
        const c = document.getElementById('tela-server');
        const r = c.getBoundingClientRect();
        return { aberta: !c.hidden, topo: Math.round(r.top), alto: Math.round(r.height), tela: innerHeight }; }""")
    if not camada["aberta"] or camada["topo"] > 0 or camada["alto"] < camada["tela"]:
        falhas.append(f"a engrenagem do início não abre CONFIGURAÇÕES na tela inteira: {camada}")
        return falhas
    # E ela tem saída: no início não há a aba que a fecha. O «‹ INÍCIO» está à
    # vista, com 44, e o que pede um servidor (SAIR, CARGOS) não aparece.
    lista = pg.evaluate("""() => {
        const v = (s) => !!document.querySelector(s)?.checkVisibility();
        const r = document.querySelector('#tela-server .cel-ajustes-ao-inicio')?.getBoundingClientRect();
        return { inicio: v('#tela-server .cel-ajustes-ao-inicio') && r.bottom <= innerHeight, inicioAlto: Math.round(r?.height ?? 0),
                 sair: v('#tela-server .cel-sair-do-servidor'), cargos: v('#tela-server .cel-cargos') }; }""")
    if not lista["inicio"] or lista["inicioAlto"] < 44:
        falhas.append(f"aberta pelo início, a camada não tem o «‹ INÍCIO» à vista, com 44: {lista}")
    if lista["sair"] or lista["cargos"]:
        falhas.append(f"aberta pelo início, a camada oferece o que pede um servidor: {lista}")
    if exigir_toque(pg, "#tela-server .cel-ajustes-ao-inicio", falhas):
        pg.wait_for_timeout(300)
        depois = pg.evaluate("""() => ({ camada: !document.getElementById('tela-server').hidden,
            inicio: !!document.getElementById('tela-boot')?.checkVisibility() })""")
        if depois["camada"] or not depois["inicio"]:
            falhas.append(f"o «‹ INÍCIO» não fecha CONFIGURAÇÕES de volta ao início: {depois}")
    return falhas


def inicio_sem_texto_tecnico(pg: Page) -> list[str]:
    """**A tela inicial fala com quem usa** (sessao-android, 3): o servidor que
    não respondeu é dito em palavras de todo dia, logo abaixo do campo onde se
    colou o convite, e o aviso dos dados deste aparelho não mostra caminho de
    arquivo, que fica em «Detalhes técnicos», fechado.

    Era o que as capturas do app de Android mostravam: «Recuperei os dados
    locais de /data/data/…/identity.key pela cópia de recuperação.» no meio do
    início, e «O servidor não respondeu. Confira o link e as permissões de
    rede; o dono do servidor confere se ele está ligado e se a porta dele está
    liberada no roteador.» em vermelho no pé da tela, depois do código e dos
    amigos, longe do campo do convite."""
    falhas = []
    tecnico = re.compile(r"roteador|porta|permiss|firewall|/data/|identity\.key|\.recuperacao", re.I)
    # O aviso dos dados locais, com a frase do núcleo (que leva o caminho).
    pg.evaluate("""async () => {
        SEELE_RESPOSTAS.avisos_dos_dados_locais = [
            "Recuperei os dados locais de /data/data/tech.datadev.seele/files/seele/identity.key pela cópia de recuperação."];
        if (typeof mostrarAvisosDosDadosLocais === "function") {
            mostrarAvisosDosDadosLocais(document.getElementById("boot-dados-locais"), SEELE_RESPOSTAS.avisos_dos_dados_locais);
        } else {
            const p = document.getElementById("boot-dados-locais");
            p.textContent = SEELE_RESPOSTAS.avisos_dos_dados_locais.join(" "); p.hidden = false;
        }
    }""")
    aviso = pg.evaluate("""() => {
        const a = document.getElementById("boot-dados-locais");
        const detalhes = a.querySelector("details");
        return { visivel: a.checkVisibility(), texto: a.innerText, fechado: !!detalhes && !detalhes.open,
                 tecnicoGuardado: !!detalhes && detalhes.textContent.includes("identity.key") };
    }""")
    if not aviso["visivel"] or tecnico.search(aviso["texto"]):
        falhas.append(f"o aviso dos dados locais mostra texto técnico à vista: {aviso['texto']!r}")
    if not aviso["fechado"] or not aviso["tecnicoGuardado"]:
        falhas.append(f"o caminho do arquivo não está em «Detalhes técnicos», fechado: {aviso}")
    # O servidor que não respondeu, pelo campo do convite: desde o marco 2 da
    # 2.0.7 («o protótipo manda») ele mora na folha «Novo servidor», aberta
    # pelo «Entrar por convite» do Início, e a recusa volta a ele.
    pg.evaluate("""() => { SEELE_RESPOSTAS.connect = { __recusa: "SemResposta" }; }""")
    if not exigir_toque(pg, ".cel-inicio-novo .cel-linha", falhas):
        return falhas
    pg.wait_for_timeout(300)
    campo = "#entrar-mais-campo"
    pg.fill(campo, "10.0.2.2:7801")
    if not exigir_toque(pg, "#entrar-mais-entrar", falhas):
        return falhas
    pg.wait_for_timeout(800)
    if not exigir_toque(pg, "#adicionar-previa-entrar", falhas):
        return falhas
    pg.wait_for_timeout(1500)
    erro = pg.evaluate("""() => {
        const e = document.getElementById("entrar-mais-erro");
        const c = document.getElementById("entrar-mais-campo").getBoundingClientRect();
        const r = e.getBoundingClientRect();
        return { visivel: e.checkVisibility(), texto: e.innerText, distancia: Math.round(r.top - c.bottom),
                 noConectar: !!e.closest("#entrar-mais") };
    }""")
    if not erro["visivel"]:
        falhas.append(f"a recusa «SemResposta» não apareceu na tela inicial: {erro}")
        return falhas
    if tecnico.search(erro["texto"]) or "não respondeu" not in erro["texto"]:
        falhas.append(f"o servidor que não respondeu é dito em texto técnico: {erro['texto']!r}")
    if not erro["noConectar"] or not 0 <= erro["distancia"] <= 160:
        falhas.append(f"o erro da entrada não fica logo abaixo do campo do convite (a {erro['distancia']} px dele): {erro}")
    return falhas


def conhecidos_de_verdade(pg: Page, f: dict) -> list[str]:
    """SERVIDORES DESTE APARELHO pela identidade da F4: uma entrada que dá
    certo guarda o servidor; o nome chega pelo `lembrarONome` (no produto, o
    primeiro retrato); e o ENTRAR de um guardado entra pela chave, **sem o
    convite**.

    **Pela identidade, e não pela lista da `.cel-entrada`**: desde a 0.18 o
    início do celular é a `.boot-caixa`, e a lista à vista vem do `conhecidos`
    da ponte web (`ponte-web.js`, que lê esta mesma identidade); a lista
    própria da `.cel-entrada` não aparece mais. E o «LINK VENCIDO» de um
    guardado saiu na 0.17 (`fec5e0c4`): o `podeEntrar` diz só se o servidor é
    desta linha (um Servidor 1 pede a 0.16), e os hashes guardados não vencem."""
    falhas = []
    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    pg.fill("#cel-entrada-apelido", "rafa")
    tocar_acao(pg, f["entrarEm"]["entrar"])
    pg.wait_for_timeout(600)
    guardados = pg.evaluate("window.__identidade.conhecidos()")
    if len(guardados) != 1 or guardados[0]["endereco"] != "198.51.100.7:8383" or guardados[0]["nome"] is not None:
        falhas.append(f"a entrada que deu certo não guardou o servidor, ainda sem nome: {guardados}")
        return falhas
    pg.evaluate('window.__identidade.lembrarONome("3cbcfb02".repeat(8), "OFICINA")')
    guardados = pg.evaluate("window.__identidade.conhecidos()")
    if [g["nome"] for g in guardados] != ["OFICINA"] or guardados[0]["podeEntrar"] is not True:
        falhas.append(f"o nome do primeiro retrato não chegou ao servidor guardado: {guardados}")
    antes = pg.evaluate("window.__conexoes.length")
    pg.evaluate("window.__respostas.push(undefined)")
    pg.evaluate('window.__identidade.entrarNoConhecido("3cbcfb02".repeat(8), "rafa")')
    pg.wait_for_timeout(600)
    pelo_conhecido = pg.evaluate("window.__conexoes.slice(%d)" % antes)
    if len(pelo_conhecido) != 1 or pelo_conhecido[0]["credencial"] is not None:
        falhas.append(f"o ENTRAR de um guardado não entrou pela chave, sem o convite: {pelo_conhecido}")
    return falhas


def entrada_desfechos(pg: Page) -> list[str]:
    """Os desfechos do ENTRAR (Tarefa 10), sobre a identidade de verdade.

    O apelido tomado devolve o campo vazio e marcado, e o convite gasto logo
    depois dele diz que o convite acabou, e não que o apelido está tomado. Sem
    rede, o ENTRAR continua. Os MODs a aceitar abrem o aceite do desktop, e o
    ACEITAR entra de novo **com o mesmo token**; o RECUSAR encerra a tentativa.
    Quem já entrou volta como conhecido, sem gastar o convite. Enquanto a
    conexão abre, o enlace se desenha, parado sob movimento reduzido."""
    falhas = []
    pg.evaluate(IDENTIDADE_DO_CASO)
    f = pg.evaluate("FRASES_DO_CELULAR.entrada")
    entrar = f["entrarEm"]["entrar"]

    def tentar(apelido: str, respostas: str) -> dict:
        pg.evaluate(f"window.__respostas.push(...{respostas})")
        pg.fill("#cel-entrada-apelido", apelido)
        tocar_acao(pg, entrar)
        pg.wait_for_timeout(500)
        return pg.evaluate(ENTRADA_LIDA)

    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    tomado = tentar("rafa", '[{ Refused: { reason: "NicknameTaken" } }]')
    if tomado["campo"] != {"valor": "", "invalido": "true"} or f["desfechos"]["apelido-tomado"][0] not in tomado["avisos"]:
        falhas.append(f"o apelido tomado não devolve o campo vazio e marcado: {tomado}")
    gasto = tentar("rafa2", '["CredentialRejected"]')
    # A credencial recusada não encerra (1.1.1): o servidor pode ter senha, e a
    # tela diz as duas possibilidades e oferece ENTRAR COM A SENHA.
    if gasto["avisos"][:1] != [f["desfechos"]["segredo-recusado"][0]] or [t for t, _ in gasto["acoes"]][:1] != [f["entrarEm"]["entrarComASenha"]]:
        falhas.append(f"a credencial recusada depois do apelido tomado diz {gasto['avisos']}, com {gasto['acoes']}")
    tokens = pg.evaluate("window.__conexoes.map((c) => c.credencial)")
    if tokens != ["7K4MNPQRSTVWXYZ23456", "7K4MNPQRSTVWXYZ23456"]:
        falhas.append(f"as duas entradas levaram {tokens}")

    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    sem_rede = tentar("rafa", '["Unreachable"]')
    if sem_rede["avisos"][:1] != [f["desfechos"]["sem-rede"][0]] or [t for t, _ in sem_rede["acoes"]][:1] != [entrar]:
        falhas.append(f"sem rede, a tela diz {sem_rede['avisos']}, com {sem_rede['acoes']}")

    # Os MODs: o aceite do desktop abre, e o ACEITAR entra de novo com o mesmo token.
    pg.evaluate("window.__conexoes.length = 0")
    mods = '[{ ModsNaoAceitos: { mods: [{ id: "seele/estilo", version: "4.0.0", hash: "ab".repeat(32), reach: ["servidor.aparencia"] }], conjunto: "c1" } }]'
    tentar("rafa", mods)
    if not pg.locator("#mods-aceite").is_visible():
        falhas.append("os MODs a aceitar não abriram o aceite")
    else:
        tocar(pg, "#mods-aceitar")
        pg.wait_for_timeout(500)
        depois = pg.evaluate("""() => ({ tokens: window.__conexoes.map((c) => c.credencial),
            aceite: JSON.parse(localStorage.getItem("seele.aceites-de-mods") ?? "{}")["3cbcfb02".repeat(8)] ?? null,
            aberto: !document.getElementById("mods-aceite").hidden })""")
        # O aceite guardado é `{conjunto, quando}`, com `quando` em segundos, como o
        # `Aceite` do desktop (F4, `a1911c79`); antes era só o conjunto.
        aceite = depois.get("aceite") or {}
        if (depois.get("tokens") != ["7K4MNPQRSTVWXYZ23456", "7K4MNPQRSTVWXYZ23456"]
                or not isinstance(aceite, dict) or aceite.get("conjunto") != "c1"
                or not isinstance(aceite.get("quando"), int) or aceite.get("quando") <= 0
                or depois.get("aberto") is not False):
            falhas.append(f"o ACEITAR não entrou de novo com o mesmo token e o sim gravado: {depois}")
    # O RECUSAR encerra a tentativa e volta à tela de início.
    usar_a_entrada(pg, link="https://pagina.invalid/#vencido")
    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    tentar("rafa", mods)
    tocar(pg, "#mods-recusar")
    pg.wait_for_timeout(400)
    recusado = pg.evaluate("""() => ({ titulo: document.querySelector("#cel-entrada-titulo")?.textContent, tentativa: window.__identidade.ler() })""")
    if recusado != {"titulo": f["inicio"]["titulo"], "tentativa": None}:
        falhas.append(f"o RECUSAR não encerrou a tentativa: {recusado}")

    # Conectando: a Chama, parada sob movimento reduzido e respirando sem ele.
    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    pg.evaluate('window.__respostas.push("espera")')
    pg.fill("#cel-entrada-apelido", "rafa")
    tocar_acao(pg, entrar)
    pg.wait_for_timeout(400)
    # Sem movimento reduzido, a Chama respira; com ele, fica parada e no
    # repouso (sem escala e acesa por inteiro, e não no meio de um quadro).
    # Até a 1.2 era o enlace de dois nós, que se desenhava pelo traço.
    enlace = "(() => { const s = document.querySelector('.cel-entrada-conectando svg'); if (!s) return null; const c = getComputedStyle(s); return [c.animationName, c.transform, c.opacity]; })()"
    parado = pg.evaluate(enlace)
    pg.emulate_media(reduced_motion="no-preference")
    andando = pg.evaluate(enlace)
    pg.emulate_media(reduced_motion="reduce")
    if parado != ["none", "none", "1"] or not andando or andando[0] != "cel-chama":
        falhas.append(f"a Chama da conexão está {andando!r} sem movimento reduzido e {parado!r} com ele")
    if not pg.evaluate("typeof window.__soltarAConexao === 'function'"):
        falhas.append("o ENTRAR não chegou à conexão que espera: a tela de conectar não foi medida")
        return falhas
    pg.evaluate("window.__soltarAConexao()")
    pg.wait_for_timeout(500)
    # Quem entrou volta como conhecido: o convite não é usado.
    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    conhecido = pg.evaluate(ENTRADA_LIDA)
    if f["estados"]["ja-conhecido"]["titulo"] not in conhecido["avisos"] or [t for t, _ in conhecido["acoes"]][:1] != [entrar]:
        falhas.append(f"quem já entrou não volta como conhecido: {conhecido['avisos']}, {conhecido['acoes']}")
    return falhas


# ------------------------------------------------- a entrada direta (D-celular-3)

CONFERIDA = '{ FirstContactVerified: { fingerprint: "3cbc fb02 3cbc fb02 3cbc fb02 3cbc fb02" } }'


def entrar_com_veredito(pg: Page, veredito: str, antes: str = "") -> None:
    """Entra pelo `conectar` do desktop com o veredito pedido, contando cada
    vez que o aperto aparece sem a marca da entrada direta."""
    pg.wait_for_function("typeof conectar === 'function'")
    pg.wait_for_timeout(600)
    pg.evaluate(f"""() => {{
      SEELE_RESPOSTAS.connect = {{ snapshot: SEELE_QUADRO, veredito: {veredito} }};
      {antes}
      window.__apertos = 0;
      const tela = document.getElementById('tela-auth');
      new MutationObserver(() => {{
        if (!tela.hidden && tela.dataset.modo === 'aperto' && !tela.hasAttribute('data-entrada-direta')) window.__apertos++;
      }}).observe(tela, {{ attributes: true, attributeFilter: ['hidden', 'data-modo', 'data-entrada-direta'] }});
    }}""")
    pg.evaluate("conectar('127.0.0.1:8383', 'rafa', null)")
    pg.wait_for_timeout(1500)


ESTADO_DA_ENTRADA = r"""() => {
  const tela = document.getElementById('tela-auth'), botao = document.getElementById('auth-botao');
  const linhas = [...document.querySelectorAll('#auth-registro .registro-linha')];
  // Num `<details>` fechado, o conteúdo some por `content-visibility`, e o
  // `getBoundingClientRect` ainda o mede: quem diz se ele se vê é o
  // `checkVisibility`, e o `<details>` aberto.
  const visivel = (e) => !!e && e.checkVisibility() && !e.closest('details:not([open])') && e.getBoundingClientRect().height > 0;
  return { sessao: !document.getElementById('tela-sessao').hidden, auth: !tela.hidden, modo: tela.dataset.modo ?? null,
           direta: tela.hasAttribute('data-entrada-direta'), apertos: window.__apertos,
           botao: [botao.textContent, botao.disabled, Math.round(botao.getBoundingClientRect().height)],
           registro: linhas.map((l) => l.querySelector('.registro-texto')?.textContent ?? ''),
           ultima: linhas.length ? [linhas.at(-1).querySelector('.registro-texto')?.textContent ?? '', visivel(linhas.at(-1))] : null,
           vaza: document.documentElement.scrollWidth > innerWidth };
}"""


def entrada_direta(pg: Page) -> list[str]:
    """D-celular-3: com a impressão conferida, o aperto da tela de entrada não
    aparece no celular, e a sessão abre sem um toque. Pula-se a tela, e não o
    passo: o registro diz a entrada direta, e o `inserirPlug` roda (P11)."""
    falhas = []
    entrar_com_veredito(pg, CONFERIDA)
    e = pg.evaluate(ESTADO_DA_ENTRADA)
    if not e["sessao"] or e["apertos"]:
        falhas.append(f"com a impressão conferida, o aperto apareceu ou a sessão não abriu sem um toque: {e}")
    if pg.evaluate("FRASES_DO_CELULAR.entrada.entradaDireta.registro") not in e["registro"]:
        falhas.append(f"o registro não diz a entrada direta: {e['registro']}")
    return falhas


def entrada_sem_conferir(pg: Page) -> list[str]:
    """Um veredito sem a impressão conferida (o primeiro contato comum) também
    vai direto à sessão: a tela «Entrar no servidor» saiu para todo mundo
    (eae92aa4, teste do dono de 04/12; `entrarNaAutenticacao`, tela-auth.js).
    Não há aperto, nem tela de entrada na frente; o registro fica com as frases
    comuns («Entrando…»), e não com as da entrada direta do celular, que dizem
    que a pessoa conferiu a impressão na «ENTRAR EM»."""
    falhas = []
    entrar_com_veredito(pg, '{ FirstContact: { fingerprint: "3cbc fb02 3cbc fb02" } }')
    e = pg.evaluate(ESTADO_DA_ENTRADA)
    if not e["sessao"] or e["auth"] or e["apertos"]:
        falhas.append(f"um veredito sem conferir não foi direto à sessão: {e}")
    if pg.evaluate("FRASES_DO_CELULAR.entrada.entradaDireta.registro") in e["registro"] or "Entrando…" not in e["registro"]:
        falhas.append(f"sem a impressão conferida, o registro não tem as frases comuns da entrada: {e['registro']}")
    if e["vaza"]:
        falhas.append("a sessão rola de lado no celular")
    return falhas


def entrada_direta_falha(pg: Page) -> list[str]:
    """Na entrada direta, o canal que não abre não segura a sessão (desde que a
    tela «Entrar no servidor» saiu, eae92aa4; `inserirPlug`, tela-auth.js): a
    sessão abre, a tela de entrada não fica na frente, e a frase do erro fica
    no registro que CONFIGURAÇÕES › ESTE SERVIDOR › CONEXÃO mostra. O celular
    não fica parado na entrada sem dizer nada."""
    falhas = []
    entrar_com_veredito(pg, CONFERIDA, 'SEELE_RESPOSTAS.open_channel = { __recusa: "NotConnected" };')
    e = pg.evaluate(ESTADO_DA_ENTRADA)
    if not e["sessao"] or e["auth"] or e["apertos"]:
        falhas.append(f"com o canal falhando, a sessão não abriu (ou a entrada ficou na frente): {e}")
    # A frase do erro é a mesma que o desktop escreve, e quem a lê é CONEXÃO,
    # que copia o registro da entrada na hora de olhar.
    frase = pg.evaluate("fraseDeErro('NotConnected')")
    conexao = pg.evaluate("""() => { desenharDetalhesDaConexao();
        return [...document.querySelectorAll('#conexao-registro .registro-texto')].map((l) => l.textContent); }""")
    if not conexao or conexao[-1] != frase:
        falhas.append(f"a falha do canal não está no registro de CONEXÃO: {conexao}, e não termina em «{frase}»")
    return falhas


def entrada_espera(pg: Page) -> list[str]:
    """A espera da portaria (`AdmissionPending`, ADR 0030) numa coluna, como a
    D-celular-3 pede: a frase da espera à vista, a frase de que ela para com a
    página fora da tela (spec §2.1), a saída com 44, e nada passando da tela.
    Termina na espera, para a foto e as medidas."""
    falhas = []
    entrar_com_veredito(pg, CONFERIDA, 'SEELE_RESPOSTAS.connect = { __recusa: { Refused: { reason: "AdmissionPending" } } };')
    e = pg.evaluate("""() => { const tela = document.getElementById('tela-auth'), saida = document.getElementById('auth-voltar');
        const frase = document.getElementById('auth-espera-frase'), pausa = document.querySelector('.cel-espera-pausa');
        return { auth: !tela.hidden, modo: tela.dataset.modo ?? null, frase: frase?.textContent.trim() ?? '',
                 pausa: !!pausa && pausa.getBoundingClientRect().height > 0 && pausa.textContent === FRASES_DO_CELULAR.entrada.esperaPausa,
                 fraseVisivel: !!frase && frase.getBoundingClientRect().height > 0,
                 saida: [saida.textContent.trim(), Math.round(saida.getBoundingClientRect().height)],
                 vaza: document.documentElement.scrollWidth > innerWidth }; }""")
    if not e["auth"] or e["modo"] != "espera" or not e["fraseVisivel"] or not e["frase"]:
        falhas.append(f"a espera da portaria não está numa tela própria, com a frase: {e}")
    if not e["pausa"]:
        falhas.append("a espera não diz que para com a página fora da tela")
    if e["saida"][1] < 44:
        falhas.append(f"a saída da espera tem {e['saida'][1]} de altura")
    if e["vaza"]:
        falhas.append("a espera rola de lado no celular")
    return falhas


def entrada_abre_a_sessao(pg: Page) -> list[str]:
    """A «ENTRAR EM» abre a sessão: o ENTRAR chama o `entrar` da identidade, o
    `conectar` dela chega ao `connect` (aqui o do duble, como o da ponte fará na
    2.6), e o `{ ok: true, resposta }` passa pelo `depoisDeConectar`, o mesmo do
    desktop. Com a impressão conferida, o aperto não aparece (D-celular-3), e a
    sessão abre sem outro toque."""
    falhas = []
    pg.evaluate(IDENTIDADE_DO_CASO)
    pg.evaluate(f"""() => {{
      SEELE_RESPOSTAS.connect = {{ snapshot: SEELE_QUADRO, veredito: {CONFERIDA} }};
      window.__respostas.push("connect");
      window.__apertos = 0;
      const tela = document.getElementById('tela-auth');
      new MutationObserver(() => {{
        if (!tela.hidden && tela.dataset.modo === 'aperto' && !tela.hasAttribute('data-entrada-direta')) window.__apertos++;
      }}).observe(tela, {{ attributes: true, attributeFilter: ['hidden', 'data-modo', 'data-entrada-direta'] }});
    }}""")
    usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
    pg.fill("#cel-entrada-apelido", "rafa")
    tocar_acao(pg, pg.evaluate("FRASES_DO_CELULAR.entrada.entrarEm.entrar"))
    pg.wait_for_timeout(1500)
    e = pg.evaluate(ESTADO_DA_ENTRADA)
    if not e["sessao"] or e["apertos"]:
        falhas.append(f"o ENTRAR da «ENTRAR EM» não abriu a sessão, ou parou no aperto: {e}")
    if pg.evaluate("!document.getElementById('tela-boot').hidden"):
        falhas.append("depois do ENTRAR, a tela de entrada continua à vista")
    return falhas


LER_A_PERSISTENCIA = r"""() => {
  const aviso = document.getElementById('cel-aviso-persistencia');
  const texto = aviso?.querySelector('.veredito-texto');
  const botao = aviso?.querySelector('button');
  const faixa = document.getElementById('voz').getBoundingClientRect();
  let dita;
  try { dita = localStorage.getItem('seele.persistencia-dita'); } catch { dita = 'recusado'; }
  return { sessao: !document.getElementById('tela-sessao').hidden,
           aperto: !document.getElementById('tela-auth').hidden && document.getElementById('tela-auth').dataset.modo === 'aperto',
           texto: texto?.checkVisibility() ? texto.textContent : null,
           inteiro: !!texto && texto.scrollWidth <= texto.clientWidth + 1 && texto.scrollHeight <= texto.clientHeight + 1,
           papel: aviso?.getAttribute('role') ?? null,
           dispensar: botao?.checkVisibility() ? Math.round(botao.getBoundingClientRect().height) : 0,
           acimaDaFaixa: !!aviso && aviso.getBoundingClientRect().bottom <= faixa.top + 1,
           inerte: !!aviso?.closest('[inert], [aria-hidden="true"]'),
           dita };
}"""


SOBRE_O_AVISO_DA_PERSISTENCIA = """(seletor) => {
  const a = document.getElementById('cel-aviso-persistencia').getBoundingClientRect();
  const el = document.querySelector(seletor);
  if (!el?.checkVisibility()) return null;
  const r = el.getBoundingClientRect();
  return Math.max(0, Math.round(Math.min(r.bottom, a.bottom) - Math.max(r.top, a.top)));
}"""


def persistencia_dita(pg: Page) -> list[str]:
    """A resposta do `persist()` na sessão (N-07; aprovado em 15/10, itens 1 e
    2): um aviso do núcleo na pilha de baixo, acima da faixa, `role="status"`,
    com o dispensar de 44. Dito na primeira entrada e quando a resposta muda;
    repetido só com o armazenamento da origem recusado, porque aí é verdade.

    **Dita é dita de verdade**: só quando a frase apareceu inteira. Com a
    sessão escondida (a espera; antes de 04/12, também o aperto, que saiu em
    eae92aa4), nada se cruza, e a próxima entrada diz de novo; sem isso, o
    «negada», o único dos três em que a pessoa pode perder a identidade sem
    saber, se perdia sem ter sido lido. A sessão escondida é posta por uma
    folha (`display: none`), porque toda entrada que dá certo agora vai direto
    à sessão.

    Cada entrada é uma página nova (o recarregar), com o mesmo armazenamento
    da origem e o mesmo IndexedDB, como a próxima vez que a pessoa abre."""
    falhas = []
    f = pg.evaluate("FRASES_DO_CELULAR.entrada.persistencia")

    def entrar_com(resposta: str, veredito: str = CONFERIDA, recusado: bool = False, escondida: bool = False) -> dict:
        pg.evaluate(IDENTIDADE_DO_CASO)
        if escondida:
            pg.add_style_tag(content="#tela-sessao { display: none !important; }")
        pg.evaluate(f"""() => {{
          const resposta = {json.dumps(resposta)};
          // O WebKit pode refazer o objeto StorageManager entre os dois gestos.
          // Mantém a instância que recebeu a resposta do cenário até o reload.
          const storage = navigator.storage;
          Object.defineProperty(navigator, 'storage', {{ value: storage, configurable: true }});
          storage.persist = resposta === 'sem-suporte' ? undefined : async () => resposta === 'concedida';
          if ({json.dumps(recusado)}) {{
            const recusar = () => {{ throw new DOMException('recusado', 'SecurityError'); }};
            Storage.prototype.getItem = recusar;
            Storage.prototype.setItem = recusar;
          }}
          SEELE_RESPOSTAS.connect = {{ snapshot: SEELE_QUADRO, veredito: {veredito} }};
          window.__respostas.push('connect');
        }}""")
        usar_a_entrada(pg, link="https://pagina.invalid/#pronto")
        if pg.evaluate("!!document.getElementById('cel-entrada-apelido')"):
            pg.fill("#cel-entrada-apelido", "rafa")
        tocar_acao(pg, pg.evaluate("FRASES_DO_CELULAR.entrada.entrarEm.entrar"))
        pg.wait_for_timeout(1500)
        return pg.evaluate(LER_A_PERSISTENCIA)

    def de_novo() -> None:
        pg.reload()
        pg.wait_for_function("typeof criarIdentidadeDoNavegador === 'function' && !!CELULAR.ajudante('entrada')")
        pg.wait_for_timeout(300)

    pg.evaluate("localStorage.removeItem('seele.persistencia-dita')")

    # A sessão entra, mas escondida: a frase não apareceu, e nada foi dito.
    r = entrar_com("negada", escondida=True)
    if not r["sessao"] or r["aperto"] or r["texto"] is not None:
        falhas.append(f"com a sessão escondida, a entrada não está como a conferência abaixo pede: {r}")
    elif r["dita"] is not None:
        falhas.append(f"a sessão estava escondida, a frase não apareceu, e a resposta já ficou dita: {r['dita']!r}")

    # A primeira sessão: o aviso, e só depois de visto, dito.
    de_novo()
    r = entrar_com("negada")
    esperado = {"sessao": True, "texto": f["negada"], "inteiro": True, "papel": "status", "acimaDaFaixa": True, "inerte": False, "dita": "negada"}
    diferente = {k: r[k] for k in esperado if r[k] != esperado[k]}
    if diferente or r["dispensar"] < 44:
        falhas.append(f"na primeira sessão, o aviso do «negada» não está como deve: {diferente}, o dispensar com {r['dispensar']}")
    tocar(pg, "#cel-aviso-persistencia button")
    pg.wait_for_timeout(200)
    if pg.evaluate("document.getElementById('cel-aviso-persistencia')?.checkVisibility() && !!document.querySelector('#cel-aviso-persistencia .veredito-texto')"):
        falhas.append("o dispensar não tirou o aviso")
    if pg.evaluate("document.activeElement === document.body"):
        falhas.append("o dispensar deixou o foco no BODY")

    # A mesma resposta: não repete.
    de_novo()
    r = entrar_com("negada")
    if not r["sessao"] or r["texto"] is not None:
        falhas.append(f"a mesma resposta foi dita de novo: {r}")

    # A resposta muda: diz a nova. E a que o navegador não dá.
    # O «concedida» só informa, e o celular o cala desde a 0.18 (`5dfe9c59`,
    # `faixaDeAvisos`): não aparece, e por isso não fica dito.
    de_novo()
    r = entrar_com("concedida")
    if not r["sessao"] or r["texto"] is not None or r["dita"] == "concedida":
        falhas.append(f"a resposta mudou para «concedida», que só informa, e o aviso a mostrou ou a deu por dita: {r}")
    de_novo()
    r = entrar_com("sem-suporte")
    if not r["sessao"] or r["texto"] != f["sem-suporte"] or r["dita"] != "sem-suporte":
        falhas.append(f"a resposta mudou para «sem-suporte», e o aviso não a disse: {r}")

    # Com o armazenamento da origem recusado, a mesma resposta é dita de novo:
    # o navegador não guarda nada, e o aviso diz a verdade.
    de_novo()
    r = entrar_com("sem-suporte", recusado=True)
    if not r["sessao"] or r["texto"] != f["sem-suporte"]:
        falhas.append(f"com o armazenamento recusado, a resposta não foi dita de novo: {r}")
        return falhas

    # O aviso é do pé, como o de fone: o aviso de um MOD e a camada de AJUSTES
    # ficam acima dele. Os outros avisos do pé saem antes: estando acima dele,
    # o alto do pé seria o deles, e a conferência não veria este. Ele nasce no
    # `celular-entrada.js`, que carrega depois de quem mede o pé, e a medida
    # tem de vê-lo sair também: dispensado, o pé volta à faixa.
    for dispensar in ("#veredito-fechar", "#aviso-fone-fechar"):
        if pg.evaluate(f"document.querySelector('{dispensar}')?.checkVisibility() ?? false"):
            tocar(pg, dispensar)
    pg.wait_for_timeout(300)
    pg.evaluate(MOD_DE_PE)
    # O de erro, que dura 10 s, e não os 3,5 s do normal: a conferência do fim,
    # depois de AJUSTES, cairia perto do prazo dele.
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'um-aviso', tipo: 'aviso', tom: 'erro', titulo: 'UM AVISO DO MOD' } })")
    pg.wait_for_timeout(300)
    aviso_do_mod = ".superficie-de-mod[data-superficie='um-aviso']"
    sobre = pg.evaluate(SOBRE_O_AVISO_DA_PERSISTENCIA, aviso_do_mod)
    if sobre is None:
        falhas.append("o aviso do MOD não abriu: a conferência do pé não vale")
    elif sobre:
        falhas.append(f"o aviso do MOD e o da resposta do persist() se cobrem em {sobre} px")
    acima_da_faixa = """(seletor) => { const no = document.querySelector(seletor);
        return no?.checkVisibility() ? Math.round(document.getElementById('voz').getBoundingClientRect().top - no.getBoundingClientRect().bottom) : null; }"""
    if ir_para_aba(pg, "ajustes", falhas):
        pg.wait_for_timeout(300)
        sobre = pg.evaluate(SOBRE_O_AVISO_DA_PERSISTENCIA, "#tela-server")
        if sobre:
            falhas.append(f"em AJUSTES, a camada cobre {sobre} px do aviso da resposta do persist()")
        if not tocar(pg, "#cel-aviso-persistencia button"):
            falhas.append(f"em AJUSTES, o dispensar do aviso não recebe o toque: {motivo_do_ultimo_toque}")
        pg.wait_for_timeout(300)
        if (vao := pg.evaluate(acima_da_faixa, "#tela-server")) is None or vao > 1:
            falhas.append(f"dispensado o aviso em AJUSTES, a camada ficou {vao} px acima da faixa")
        ir_para_aba(pg, "conversa", falhas)
        pg.wait_for_timeout(300)
    if (vao := pg.evaluate(acima_da_faixa, aviso_do_mod)) is None:
        falhas.append("dispensado o aviso, o do MOD saiu de vista: a conferência do pé não vale")
    elif vao > 9:
        falhas.append(f"dispensado o aviso, o do MOD ficou {vao} px acima da faixa, e não 8")
    return falhas


def entrada_direta_na_larga(pg: Page) -> list[str]:
    """Na casca larga, como no desktop, a entrada também vai direto à sessão
    (a tela «Entrar no servidor» saiu para todo mundo, eae92aa4), mas com as
    frases comuns: as da entrada direta (D-celular-3) são só do celular, que
    conferiu a impressão na «ENTRAR EM»."""
    entrar_com_veredito(pg, CONFERIDA)
    e = pg.evaluate(ESTADO_DA_ENTRADA)
    falhas = []
    if not e["sessao"] or e["auth"] or e["apertos"]:
        falhas.append(f"na larga, a entrada não foi direto à sessão: {e}")
    if "Entrando…" not in e["registro"]:
        falhas.append(f"na larga, o registro não tem a frase comum da entrada: {e['registro']}")
    return falhas


# ------------------------------------------- as camadas sobre a sessão (Tarefa 11)

MUDO_ALCANCAVEL = """() => { const b = document.getElementById('voz-mudo').getBoundingClientRect();
    return !!document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2)?.closest('#voz-mudo'); }"""


def queda(pg: Page) -> list[str]:
    """A queda (spec §2.5; specs/07). **Na design-celular ela voltou a ser uma
    faixa no alto** (b9c3425b, D12), logo abaixo do topo e na largura inteira;
    **na 2.0.7 (fatia E) ela desce e fica presa em cima da faixa de voz**, como
    no protótipo (`queda`), ainda abaixo do topo e na largura inteira:
    o título e a frase de que a conversa continua, sem a conta regressiva, o
    enlace e as tentativas (quem perdeu o sinal quer saber se volta, e não ver
    um cronômetro). A faixa não pega o toque: a conversa embaixo continua ao
    alcance. A faixa de voz diz «SEM SOM · RECONECTANDO» e mantém o MUDO ao
    alcance. Quando o enlace volta, tudo volta. Termina na queda, para a foto."""
    falhas = []
    ir_para_aba(pg, "conversa", falhas)
    pg.evaluate("SEELE_QUADRO.link = { InternalBattery: { remaining_seconds: 287, attempts: 2 } }")
    esperar_quadro(pg)
    v = pg.evaluate("""() => {
        const camada = document.getElementById('bateria'); const b = camada.getBoundingClientRect();
        const voz = document.getElementById('voz').getBoundingClientRect();
        const aVista = (s) => { const e = camada.querySelector(s); if (!e?.checkVisibility()) return false;
            const r = e.getBoundingClientRect(); return r.height > 0 && r.top >= 0 && r.bottom <= voz.top + 1; };
        const topo = document.querySelector('.cel-topo')?.getBoundingClientRect();
        const meio = [innerWidth / 2, b.top + b.height / 2];
        return { visivel: camada.checkVisibility(), caixa: [Math.round(b.top), Math.round(b.width)],
                 emCimaDaFaixa: !!topo && b.top >= topo.bottom - 1 && Math.abs(b.bottom - voz.top) <= 1,
                 pegaOToque: !!document.elementFromPoint(...meio)?.closest('#bateria'),
                 frase: aVista('.bateria-frase'),
                 conta: aVista('#bateria-conta'), tentativas: aVista('#bateria-tentativas'), titulo: aVista('.bateria-nome'),
                 faixa: document.querySelector('.voz-celular .voz-sala-quem')?.textContent ?? '',
                 inteira: ((q, f) => q.scrollWidth <= q.clientWidth + 1 && q.getBoundingClientRect().bottom <= f.getBoundingClientRect().bottom + 1)(
                     document.querySelector('.voz-celular .voz-sala-quem'), document.querySelector('.voz-celular')),
                 vaza: document.documentElement.scrollWidth > innerWidth }; }""")
    largura = pg.evaluate("innerWidth")
    if not v["visivel"] or not v["emCimaDaFaixa"] or v["caixa"][1] < largura - 1:
        falhas.append(f"a queda não é a faixa presa em cima da faixa de voz, em largura cheia: {v['caixa']} numa tela de {largura}")
    for parte in ("titulo", "frase"):
        if not v[parte]:
            falhas.append(f"com a queda, {parte} não fica à vista acima da faixa de voz")
    for parte in ("conta", "tentativas"):
        if v[parte]:
            falhas.append(f"com a queda, {parte} aparece: a faixa não tem cronômetro")
    if v["pegaOToque"]:
        falhas.append("a faixa da queda pega o toque, e a conversa embaixo para")
    reconectando = pg.evaluate("FRASES_DO_CELULAR.voz.reconectando")
    if v["faixa"] != reconectando:
        falhas.append(f"com a queda, a faixa de voz diz «{v['faixa']}», e não «{reconectando}»")
    elif not v["inteira"]:
        falhas.append(f"com a queda, «{reconectando}» sai cortado na faixa de voz")
    if not pg.evaluate(MUDO_ALCANCAVEL):
        falhas.append("com a queda, o MUDO não recebe o toque")
    if v["vaza"]:
        falhas.append("com a queda, a página rola de lado")
    pg.evaluate("SEELE_QUADRO.link = 'Online'")
    esperar_quadro(pg)
    volta = pg.evaluate("[document.getElementById('bateria').hidden, document.querySelector('.voz-celular .voz-sala-quem')?.textContent ?? '']")
    if not volta[0] or volta[1] == reconectando:
        falhas.append(f"o enlace voltou, e a queda ficou: {volta}")
    pg.evaluate("SEELE_QUADRO.link = { InternalBattery: { remaining_seconds: 287, attempts: 2 } }")
    esperar_quadro(pg)
    return falhas


def alerta(pg: Page) -> list[str]:
    """O alerta (`#banner`; spec §2.5) em largura cheia, com o fechar de 44. A
    porta de moderar do alerta aparece no celular desde a design-celular
    (b9c3425b: o celular modera), com 44. Termina com o alerta aberto, para a
    foto."""
    falhas = []
    pg.evaluate("SEELE_QUADRO.notice = { severity: 'Alta', reason: 'ServerShuttingDown', operator_text: null }")
    esperar_quadro(pg)
    v = pg.evaluate("""() => {
        const caixa = document.querySelector('#banner .alerta-caixa'); const b = caixa?.getBoundingClientRect();
        const fechar = document.getElementById('banner-fechar').getBoundingClientRect();
        return { visivel: !!caixa && caixa.checkVisibility(), largura: b ? Math.round(b.width) : 0,
                 fechar: [Math.round(fechar.width), Math.round(fechar.height)],
                 porta: document.getElementById('alerta-ejetar').checkVisibility()
                     ? Math.round(document.getElementById('alerta-ejetar').getBoundingClientRect().height) : 0,
                 vaza: document.documentElement.scrollWidth > innerWidth }; }""")
    if not v["visivel"] or v["largura"] < pg.evaluate("innerWidth") - 1:
        falhas.append(f"o alerta não está em largura cheia: {v['largura']} px")
    if min(v["fechar"]) < 44:
        falhas.append(f"o fechar do alerta tem {v['fechar']}")
    if v["porta"] < 44:
        falhas.append(f"o alerta não oferece moderar no celular com 44: {v['porta']}")
    if v["vaza"]:
        falhas.append("com o alerta, a página rola de lado")
    return falhas


def confirmacao(pg: Page) -> list[str]:
    """A confirmação (spec §2.4): desde a 0.18 (`5dfe9c59`) um cartão no meio
    da tela, a 12 px de cada borda, e não mais a folha presa ao pé. Com a borda
    vermelha, o verbo inteiro no botão, o CANCELAR com 44 como saída, e o
    voltar do aparelho a fecha. Termina com ela aberta, para a foto."""
    falhas = []
    abrir = "abrirConfirmacao('APAGAR A MENSAGEM', 'A mensagem sai da conversa para todo mundo, e não volta.', 'APAGAR A MENSAGEM', () => {})"
    pg.evaluate(abrir)
    pg.wait_for_timeout(300)
    v = pg.evaluate("""() => {
        const caixa = document.querySelector('#moderar .moderar-caixa'); const b = caixa.getBoundingClientRect();
        const verbo = document.getElementById('moderar-confirmar'), cancelar = document.getElementById('moderar-cancelar');
        return { caixa: [Math.round(b.left), Math.round(b.top), Math.round(b.bottom), Math.round(b.width)], borda: getComputedStyle(caixa).borderTopColor,
                 vermelho: getComputedStyle(document.documentElement).getPropertyValue('--seele-vermelho-alerta').trim(),
                 verbo: [verbo.textContent.trim(), Math.round(verbo.getBoundingClientRect().height)],
                 cancelar: cancelar.checkVisibility() ? Math.round(cancelar.getBoundingClientRect().height) : 0,
                 vaza: document.documentElement.scrollWidth > innerWidth }; }""")
    largura, altura = pg.evaluate("[innerWidth, innerHeight]")
    esquerda, topo, fundo, larga = v["caixa"]
    if abs(esquerda - 12) > 1 or abs(larga - (largura - 24)) > 1 or abs(topo - (altura - fundo)) > 1 or topo < 0:
        falhas.append(f"a confirmação não é o cartão no meio, a 12 das bordas: {v['caixa']} numa tela de {largura}×{altura}")
    vermelho = pg.evaluate("(cor) => { const e = document.createElement('i'); e.style.color = cor; document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c; }", v["vermelho"])
    if v["borda"] != vermelho:
        falhas.append(f"a borda da confirmação é {v['borda']}, e não o vermelho do alerta ({vermelho})")
    if v["verbo"][0] != "APAGAR A MENSAGEM" or v["verbo"][1] < 44:
        falhas.append(f"o botão da confirmação diz «{v['verbo'][0]}», com {v['verbo'][1]} de altura")
    if v["cancelar"] < 44:
        falhas.append(f"a saída da confirmação (Cancelar) tem {v['cancelar']} de altura")
    if v["vaza"]:
        falhas.append("com a confirmação, a página rola de lado")
    pg.go_back()
    pg.wait_for_timeout(400)
    if not pg.evaluate("document.getElementById('moderar').hidden"):
        falhas.append("o voltar do aparelho não fechou a confirmação")
    if pg.evaluate("document.getElementById('tela-sessao').hidden"):
        falhas.append("o voltar saiu da sessão em vez de fechar a confirmação")
    pg.evaluate(abrir)
    pg.wait_for_timeout(300)
    return falhas


# --------------------------------------------- a prévia do tema (D-estilo-1)

DIALOGO_COM_PREVIA = """async (tema) => {
  await __pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'estilo', tipo: 'dialogo', titulo: 'APARÊNCIA DO SERVIDOR' } });
  await __pedirAoProduto({ tipo: 'tema', valores: tema, previa: true, superficie: 'estilo' });
}"""

ESTADO_DA_PREVIA = """(fundo) => {
  const raiz = document.querySelector('.dialogo-de-mod[data-superficie="estilo"]');
  const camada = raiz?.closest('.camada-de-mod');
  return { dialogo: !!camada && !camada.hidden && raiz.checkVisibility(),
           noTopo: !!camada && pilhaDeCamadas.at(-1) === camada,
           sessaoInerte: !!document.getElementById('lista-mensagens').closest('[inert]'),
           previa: previasDoTema.get('teste/bancada')?.superficie ?? null,
           tema: document.getElementById('tela-sessao').style.getPropertyValue('--seele-negro-absoluto').trim().toLowerCase() === fundo };
}"""


def previa_recolhida(pg: Page) -> list[str]:
    """O gancho da pilha de inércia para a prévia do tema (D-estilo-1), chamado
    como a casca o chama. Com o diálogo do MOD aberto e a prévia dele, a
    sessão está inerte; recolhido (`recolherSuperficie`), o diálogo sai da
    vista e da pilha, a sessão deixa de ser inerte, e a prévia continua; de
    volta (`devolverSuperficie`), o diálogo volta ao topo da pilha, a sessão
    volta a ficar inerte, e a prévia está intacta. Fechado depois, o foco
    volta a quem o abriu, e não ao VOLTAR da casca, que já saiu (A da revisão
    da F3, 15/10). Um `ocultar`, um `fechar` ou um `mostrar` do MOD com o
    diálogo recolhido não são desfeitos pelo devolver (B), e uma página não se
    recolhe."""
    falhas = []
    pg.evaluate(MOD_DE_PE)
    tema = TEMAS["papel"]
    # A sessão abre na aba do servidor (2.0.7, fatia 1): o campo da mensagem
    # está na CONVERSA, aberta antes como a pessoa abriria.
    pg.evaluate("CELULAR.ajudante('abrirAba')('conversa')")
    pg.wait_for_timeout(300)
    pg.evaluate("document.getElementById('campo-mensagem').focus()")
    pg.evaluate(DIALOGO_COM_PREVIA, tema)
    pg.wait_for_timeout(300)
    aberto = pg.evaluate(ESTADO_DA_PREVIA, tema["fundo"])
    if aberto != {"dialogo": True, "noTopo": True, "sessaoInerte": True, "previa": "estilo", "tema": True}:
        falhas.append(f"o diálogo com a prévia não abriu como devia: {aberto}")
        return falhas
    raiz = "document.querySelector('.dialogo-de-mod[data-superficie=\"estilo\"]')"
    if not pg.evaluate(f"recolherSuperficie({raiz})"):
        falhas.append("o recolherSuperficie não recolheu o diálogo")
    recolhido = pg.evaluate(ESTADO_DA_PREVIA, tema["fundo"])
    if recolhido != {"dialogo": False, "noTopo": False, "sessaoInerte": False, "previa": "estilo", "tema": True}:
        falhas.append(f"recolhido, o diálogo deixa a sessão inerte ou leva a prévia: {recolhido}")
    # O VOLTAR da casca: pega o foco, devolve, e sai de vista.
    devolvido = pg.evaluate(f"""() => {{
      const voltar = document.createElement('button');
      document.getElementById('tela-sessao').append(voltar);
      voltar.focus();
      const devolveu = devolverSuperficie({raiz});
      voltar.remove();
      return devolveu;
    }}""")
    if not devolvido:
        falhas.append("o devolverSuperficie não devolveu o diálogo")
    de_volta = pg.evaluate(ESTADO_DA_PREVIA, tema["fundo"])
    if de_volta != {"dialogo": True, "noTopo": True, "sessaoInerte": True, "previa": "estilo", "tema": True}:
        falhas.append(f"de volta, o diálogo não está no topo da pilha com a prévia: {de_volta}")
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-fechar', superficie: 'estilo' })")
    pg.wait_for_timeout(200)
    if (onde := pg.evaluate("document.activeElement?.id || document.activeElement?.tagName")) != "campo-mensagem":
        falhas.append(f"recolhido, devolvido e fechado, o diálogo devolveu o foco a {onde!r}, e não ao campo que o abriu")
    # B: o MOD oculta o diálogo enquanto a casca o tem recolhido. O devolver
    # não o mostra: o ocultar é do MOD, e vale o último.
    pg.evaluate(DIALOGO_COM_PREVIA, tema)
    pg.wait_for_timeout(300)
    pg.evaluate(f"recolherSuperficie({raiz})")
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-ocultar', superficie: 'estilo' })")
    pg.wait_for_timeout(200)
    if pg.evaluate(f"devolverSuperficie({raiz})") or pg.evaluate(ESTADO_DA_PREVIA, tema["fundo"])["dialogo"]:
        falhas.append("recolhido, o MOD ocultou o diálogo, e o devolverSuperficie o mostrou")
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-mostrar', superficie: 'estilo' })")
    pg.wait_for_timeout(200)
    # Só a casca devolve o que ela recolheu: um diálogo que o MOD ocultou não
    # volta por aqui.
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-ocultar', superficie: 'estilo' })")
    pg.wait_for_timeout(200)
    if pg.evaluate(ESTADO_DA_PREVIA, tema["fundo"])["dialogo"]:
        falhas.append("o MOD pediu para ocultar o diálogo, e ele continua à vista: a conferência abaixo não vale")
    elif pg.evaluate(f"devolverSuperficie({raiz})") or pg.evaluate(ESTADO_DA_PREVIA, tema["fundo"])["dialogo"]:
        falhas.append("o devolverSuperficie mostrou um diálogo que o MOD tinha ocultado")
    # Recolhido, o MOD o fecha, ou o mostra: o devolver não tem o que devolver.
    # Com o fechar, ele remontaria um diálogo que o MOD fechou; com o mostrar,
    # diria ter devolvido o que já estava à vista (o caminho do meio é o da F3).
    for caminho in (["superficie-fechar"], ["superficie-mostrar"], ["superficie-mostrar", "superficie-fechar"]):
        pg.evaluate("__pedirAoProduto({ tipo: 'superficie-mostrar', superficie: 'estilo' })")
        pg.evaluate(DIALOGO_COM_PREVIA, tema)
        pg.wait_for_timeout(300)
        pg.evaluate(f"window.__recolhido = {raiz}")
        if not pg.evaluate("recolherSuperficie(window.__recolhido)"):
            falhas.append(f"o diálogo não recolheu antes de {caminho}: a conferência abaixo não vale")
            continue
        for pedido in caminho:
            pg.evaluate(f"__pedirAoProduto({{ tipo: '{pedido}', superficie: 'estilo' }})")
            pg.wait_for_timeout(200)
        a_vista = pg.evaluate("window.__recolhido.isConnected && window.__recolhido.checkVisibility()")
        devolveu = pg.evaluate("devolverSuperficie(window.__recolhido)")
        depois = pg.evaluate("window.__recolhido.isConnected && window.__recolhido.checkVisibility()")
        if devolveu or depois != a_vista:
            falhas.append(f"recolhido, {' e '.join(caminho)} do MOD, e o devolverSuperficie deu {devolveu}, "
                          f"com o diálogo {'à vista' if depois else 'fora'} (antes, {'à vista' if a_vista else 'fora'})")
    # Só o diálogo se recolhe: uma página que a casca pedisse por engano sairia
    # do palco dela.
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'pagina', tipo: 'pagina', titulo: 'PÁGINA' } })")
    pg.wait_for_timeout(300)
    pagina = "document.querySelector('.pagina-de-mod[data-superficie=\"pagina\"]')"
    if not pg.evaluate(f"{pagina}?.checkVisibility() ?? false"):
        falhas.append("a página do MOD não abriu: a conferência de que ela não se recolhe não vale")
    elif pg.evaluate(f"recolherSuperficie({pagina})") or not pg.evaluate(f"{pagina}.checkVisibility()"):
        falhas.append("o recolherSuperficie recolheu uma página, e só o diálogo se recolhe")
    return falhas


LER_A_PREVIA = """(fundo) => {
  const visivel = (e) => !!e && e.checkVisibility();
  const raiz = document.querySelector('.dialogo-de-mod[data-superficie="estilo"]');
  const ver = raiz?.querySelector('.cel-ver-na-sessao');
  const selo = document.querySelector('.cel-selo-da-previa');
  const voltar = selo?.querySelector('button');
  const faixa = document.getElementById('voz').getBoundingClientRect();
  const mudo = document.getElementById('voz-mudo').getBoundingClientRect();
  const noMudo = document.elementFromPoint(mudo.left + mudo.width / 2, mudo.top + mudo.height / 2);
  const nucleo = (() => { const e = document.createElement('i'); e.style.color = 'var(--nucleo-texto)'; document.documentElement.append(e); const c = getComputedStyle(e).color; e.remove(); return c; })();
  return { dialogo: visivel(raiz), ver: visivel(ver) ? Math.round(ver.getBoundingClientRect().height) : 0,
           selo: visivel(selo) ? selo.firstChild?.textContent ?? selo.textContent : null,
           acimaDaFaixa: !!selo && selo.getBoundingClientRect().bottom <= faixa.top + 1,
           doNucleo: !!selo && getComputedStyle(selo).color === nucleo,
           voltar: visivel(voltar) ? Math.round(voltar.getBoundingClientRect().height) : 0,
           sessaoInerte: !!document.getElementById('lista-mensagens').closest('[inert]'),
           previa: previasDoTema.has('teste/bancada'),
           tema: document.getElementById('tela-sessao').style.getPropertyValue('--seele-negro-absoluto').trim().toLowerCase() === fundo,
           mudo: !!noMudo?.closest('#voz-mudo'),
           seloDoDesktop: visivel(document.getElementById('selo-da-previa')) };
}"""


SELO_E_O_MOD = """(seletor) => {
  const selo = document.querySelector('.cel-selo-da-previa');
  const s = selo.getBoundingClientRect();
  const el = document.querySelector(seletor);
  if (!el?.checkVisibility()) return { aVista: false };
  const r = el.getBoundingClientRect();
  const voltar = selo.querySelector('button').getBoundingClientRect();
  const noVoltar = document.elementFromPoint(voltar.left + voltar.width / 2, voltar.top + voltar.height / 2);
  return { aVista: true, sobreposto: Math.max(0, Math.round(Math.min(r.bottom, s.bottom) - Math.max(r.top, s.top))),
           voltarNoToque: !!noVoltar?.closest('.cel-selo-da-previa button') };
}"""


def previa_do_tema(pg: Page) -> list[str]:
    """A prévia do tema no celular (D-estilo-1): o diálogo do MOD cobre a
    sessão, e o VER NA SESSÃO, na barra do produto e só com uma prévia daquela
    superfície, o recolhe num selo do núcleo, «PRÉVIA NÃO PUBLICADA · SÓ NESTE
    APARELHO», acima da faixa, com VOLTAR. A sessão aparece com a prévia e
    deixa de ser inerte; o MUDO responde. O VOLTAR, e o voltar do aparelho,
    devolvem o diálogo com a prévia intacta. Um diálogo sem prévia não tem o
    VER NA SESSÃO. O foco vai ao VOLTAR, volta ao diálogo, e, fechado o
    diálogo, a quem o abriu, e não ao VOLTAR que saiu de vista. Termina
    recolhido, para a foto."""
    falhas = []
    pg.evaluate(MOD_DE_PE)
    tema = TEMAS["papel"]
    frase = pg.evaluate("FRASES_DO_CELULAR.folhas.seloDaPrevia")
    foco = ("document.activeElement?.closest('.cel-selo-da-previa button, .dialogo-de-mod, #campo-mensagem')"
            "?.textContent.trim().slice(0, 40) ?? document.activeElement?.tagName")
    # A sessão abre na aba do servidor (2.0.7, fatia 1): o campo da mensagem
    # está na CONVERSA, aberta antes como a pessoa abriria.
    pg.evaluate("CELULAR.ajudante('abrirAba')('conversa')")
    pg.wait_for_timeout(300)
    pg.evaluate("document.getElementById('campo-mensagem').focus()")
    pg.evaluate(DIALOGO_COM_PREVIA, tema)
    pg.wait_for_timeout(300)
    aberto = pg.evaluate(LER_A_PREVIA, tema["fundo"])
    if not aberto["dialogo"] or aberto["ver"] < 44 or aberto["selo"] is not None or aberto["seloDoDesktop"]:
        falhas.append(f"com o diálogo e a prévia, o VER NA SESSÃO não está com 44, ou o selo aparece por cima: {aberto}")
        return falhas
    for como in ("VOLTAR", "o voltar do aparelho"):
        tocar(pg, ".dialogo-de-mod[data-superficie='estilo'] .cel-ver-na-sessao")
        pg.wait_for_timeout(300)
        r = pg.evaluate(LER_A_PREVIA, tema["fundo"])
        esperado = {"dialogo": False, "selo": frase, "acimaDaFaixa": True, "doNucleo": True, "sessaoInerte": False,
                    "previa": True, "tema": True, "mudo": True, "seloDoDesktop": False}
        diferente = {k: r[k] for k in esperado if r[k] != esperado[k]}
        if diferente or r["voltar"] < 44:
            falhas.append(f"recolhido, o selo, a sessão ou a prévia não estão como devem ({como}): {diferente}, VOLTAR com {r['voltar']}")
        if (onde := pg.evaluate(foco)) != pg.evaluate("FRASES_DO_CELULAR.folhas.voltarAoDialogo"):
            falhas.append(f"recolhido, o foco não está no VOLTAR, e sim em {onde!r}")
        if como == "VOLTAR":
            tocar(pg, ".cel-selo-da-previa button")
        else:
            pg.go_back()
        pg.wait_for_timeout(300)
        de_volta = pg.evaluate(LER_A_PREVIA, tema["fundo"])
        if not de_volta["dialogo"] or not de_volta["sessaoInerte"] or not de_volta["previa"] or de_volta["selo"] is not None:
            falhas.append(f"{como} não devolveu o diálogo com a prévia: {de_volta}")
        if pg.evaluate("document.getElementById('tela-sessao').hidden"):
            falhas.append(f"{como} saiu da sessão")
            return falhas
    # Um diálogo sem prévia não tem o VER NA SESSÃO.
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'outro', tipo: 'dialogo', titulo: 'OUTRO' } })")
    pg.wait_for_timeout(300)
    if pg.evaluate("document.querySelector('.dialogo-de-mod[data-superficie=\"outro\"] .cel-ver-na-sessao')?.checkVisibility() ?? false"):
        falhas.append("um diálogo sem prévia oferece o VER NA SESSÃO")
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-fechar', superficie: 'outro' })")
    pg.wait_for_timeout(300)
    if not pg.evaluate("!!document.activeElement?.closest('.dialogo-de-mod[data-superficie=\"estilo\"]')"):
        falhas.append(f"de volta, o foco não está no diálogo, e sim em {pg.evaluate(foco)!r}")
    # Fechado o diálogo, o foco volta a quem o abriu, e o selo sai com a prévia.
    tocar(pg, ".dialogo-de-mod[data-superficie='estilo'] .superficie-de-mod-sair")
    pg.wait_for_timeout(300)
    if not pg.evaluate("document.activeElement?.id === 'campo-mensagem'"):
        falhas.append(f"fechado o diálogo, o foco não voltou ao campo de onde ele abriu, e sim a {pg.evaluate(foco)!r}")
    if pg.evaluate(LER_A_PREVIA, tema["fundo"])["selo"] is not None:
        falhas.append("fechado o diálogo, e com ele a prévia, o selo continua")
    # Recolhido, o MOD o mostra de novo, ou o fecha: a casca larga o que
    # guardava, e o VER NA SESSÃO seguinte ainda recolhe.
    ver = ".dialogo-de-mod[data-superficie='estilo'] .cel-ver-na-sessao"
    for pedido in ("superficie-mostrar", "superficie-fechar"):
        pg.evaluate(DIALOGO_COM_PREVIA, tema)
        pg.wait_for_timeout(300)
        tocar(pg, ver)
        pg.wait_for_timeout(300)
        r = pg.evaluate(LER_A_PREVIA, tema["fundo"])
        if r["dialogo"] or not r["voltar"]:
            falhas.append(f"antes do {pedido}, o VER NA SESSÃO não recolheu o diálogo: {r}")
        pg.evaluate(f"__pedirAoProduto({{ tipo: '{pedido}', superficie: 'estilo' }})")
        pg.wait_for_timeout(300)
        r = pg.evaluate(LER_A_PREVIA, tema["fundo"])
        if r["voltar"] or (pedido == "superficie-fechar" and r["selo"] is not None):
            falhas.append(f"recolhido, o MOD pediu {pedido}, e o selo ficou com o VOLTAR para um diálogo que não está recolhido: {r}")
    # O MOD oculta o diálogo recolhido: nada no palco muda, e o VOLTAR não o
    # mostra. Ele sai, o selo fica com a prévia, e o foco vai à sessão.
    pg.evaluate(DIALOGO_COM_PREVIA, tema)
    pg.wait_for_timeout(300)
    tocar(pg, ver)
    pg.wait_for_timeout(300)
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-ocultar', superficie: 'estilo' })")
    pg.wait_for_timeout(300)
    tocar(pg, ".cel-selo-da-previa button")
    pg.wait_for_timeout(300)
    r = pg.evaluate(LER_A_PREVIA, tema["fundo"])
    if r["dialogo"] or r["voltar"] or r["selo"] != frase:
        falhas.append(f"recolhido e ocultado pelo MOD, o VOLTAR o mostrou ou ficou de pé: {r}")
    if (onde := pg.evaluate("document.activeElement?.id || document.activeElement?.tagName")) != "tela-sessao":
        falhas.append(f"o VOLTAR que não tinha o que devolver deixou o foco em {onde!r}, e não na sessão")
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-fechar', superficie: 'estilo' })")
    pg.wait_for_timeout(300)
    pg.evaluate(DIALOGO_COM_PREVIA, tema)
    pg.wait_for_timeout(300)
    tocar(pg, ver)
    pg.wait_for_timeout(300)
    r = pg.evaluate(LER_A_PREVIA, tema["fundo"])
    if r["dialogo"] or r["selo"] != frase or r["voltar"] < 44:
        falhas.append(f"depois de o MOD fechar o diálogo recolhido, o VER NA SESSÃO não recolhe mais: {r}")
    # Recolhido, em AJUSTES (onde se desliga o MOD): a camada acaba no alto do
    # selo, que continua à vista e no toque.
    if ir_para_aba(pg, "ajustes", falhas):
        pg.wait_for_timeout(300)
        r = pg.evaluate(SELO_E_O_MOD, "#tela-server")
        if not r["aVista"] or r["sobreposto"] or not r["voltarNoToque"]:
            falhas.append(f"recolhido, em AJUSTES, a camada e o selo se cobrem: {r}")
        ir_para_aba(pg, "conversa", falhas)
        pg.wait_for_timeout(300)
    # O selo é do pé: uma folha e um aviso do MOD, com o diálogo recolhido,
    # ficam acima dele, sem cobri-lo e sem ser cobertos. Medido antes, com o
    # selo solto por cima do pé: o aviso o cobria inteiro, VOLTAR junto. O
    # aviso fica, para a foto.
    for tipo in ("folha", "aviso"):
        pg.evaluate(f"__pedirAoProduto({{ tipo: 'superficie-criar', descricao: {{ id: 'um-{tipo}', tipo: '{tipo}', titulo: 'UM {tipo.upper()} DO MOD' }} }})")
        pg.wait_for_timeout(300)
        r = pg.evaluate(SELO_E_O_MOD, f".superficie-de-mod[data-superficie='um-{tipo}']")
        if not r["aVista"] or r["sobreposto"] or not r["voltarNoToque"]:
            falhas.append(f"com o diálogo recolhido, {'a folha' if tipo == 'folha' else 'o aviso'} do MOD e o selo se cobrem: {r}")
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-fechar', superficie: 'um-folha' })")
    pg.wait_for_timeout(300)
    return falhas


def sessao_entrou(pg: Page) -> list[str]:
    """A sessão abriu com a marca, e a raiz do celular rodou."""
    falhas = []
    estado = pg.evaluate("""(() => ({
        marca: document.documentElement.dataset.casca,
        sessao: !document.getElementById('tela-sessao').hidden,
        celular: typeof CELULAR === 'object' && typeof CELULAR.h === 'function',
        barra: getComputedStyle(document.documentElement).getPropertyValue('--seele-barra-janela').trim(),
    }))()""")
    if estado["marca"] != "celular":
        falhas.append(f"a marca é {estado['marca']!r}")
    if not estado["sessao"]:
        falhas.append("a sessão não ficou visível")
    if not estado["celular"]:
        falhas.append("celular-casca.js não deixou CELULAR.h: a raiz do celular não rodou com a marca")
    if pg.evaluate("getComputedStyle(document.documentElement).overscrollBehaviorY") != "none":
        falhas.append("puxar a página para baixo a recarrega, e recarregar derruba a sessão")
    if estado["barra"] != "0px":
        falhas.append(f"a barra da janela mede {estado['barra']!r}, e no celular ela não existe")
    # O aviso de fone é o do navegador (P9; a frase e o porquê estão no
    # frases.js). A `entrar` o dispensa, e o texto continua escrito na faixa.
    fone = pg.evaluate("[document.getElementById('aviso-fone-texto').textContent, AVISO_DE_FONE_CELULAR]")
    if fone[0] != fone[1]:
        falhas.append(f"o aviso de fone do celular diz «{fone[0]}», e não a frase do navegador")
    return falhas


# **Por que o último `tocar` não tocou**: o alvo ausente, escondido, ou o que o
# Playwright disse ao desistir (coberto por outro nó, instável, desabilitado).
# O `exigir_toque` o põe na reprovação. «Não há como tocar» sozinho não separa
# uma máquina lenta de um alvo coberto: a reprovação que a F7 viu em 11/10, com
# a máquina carregada, ficou sem causa por isso.
motivo_do_ultimo_toque = ""

PISTAS_DO_PLAYWRIGHT = ("intercepts pointer events", "not stable", "not visible", "not enabled",
                        "detached", "outside of the viewport")


def motivo_do_playwright(erro: Exception) -> str:
    """A linha do registro do Playwright que diz por que ele desistiu, ou a
    primeira do erro."""
    linhas = [linha.strip() for linha in str(erro).splitlines() if linha.strip()]
    pistas = [linha for linha in linhas if any(p in linha for p in PISTAS_DO_PLAYWRIGHT)]
    return (pistas[-1] if pistas else linhas[0] if linhas else "sem mensagem")[:200]


def tocar(pg: Page, seletor: str) -> bool:
    """Um toque no primeiro alvo que casa, se ele estiver à vista.

    Devolve `False` sem tocar quando o alvo não existe ou está escondido: um
    caso que toca num controle ausente diz o que faltou, em vez de esperar o
    tempo-limite do Playwright e estourar. O porquê fica em
    `motivo_do_ultimo_toque`.
    """
    global motivo_do_ultimo_toque
    alvo = pg.locator(seletor).first
    if alvo.count() == 0:
        motivo_do_ultimo_toque = "o alvo não existe"
        return False
    if not alvo.is_visible():
        motivo_do_ultimo_toque = "o alvo está escondido"
        return False
    try:
        # Um alvo coberto, ou que não recebe toque, é um alvo que o dedo não
        # alcança: o Playwright desiste em três segundos, e o caso diz isso.
        # Num computador (a casca larga) não há dedo, e o toque é o clique.
        if pg.evaluate("navigator.maxTouchPoints") > 0:
            alvo.tap(timeout=3000)
        else:
            alvo.click(timeout=3000)
    except ErroDoPlaywright as erro:
        motivo_do_ultimo_toque = motivo_do_playwright(erro)
        return False
    motivo_do_ultimo_toque = ""
    return True


def exigir_toque(pg: Page, seletor: str, falhas: list[str]) -> bool:
    """O `tocar`, e a reprovação quando o alvo não está ao alcance do dedo."""
    if tocar(pg, seletor):
        return True
    falhas.append(f"não há como tocar {seletor}: {motivo_do_ultimo_toque}")
    return False


def abrir_ajustes_da_larga(pg: Page, falhas: list[str]) -> bool:
    """Os Ajustes pessoais na página larga, pela coluna do Ramal (2.0.7): na
    sessão, o atalho da coluna; na entrada, o da coluna do Início."""
    na_sessao = pg.evaluate("!document.getElementById('tela-sessao').hidden")
    return exigir_toque(pg, "#trilha-configuracoes" if na_sessao else "#botao-server", falhas)


def ir_para_aba(pg: Page, aba: str, falhas: list[str]) -> bool:
    """Vai à aba como uma pessoa iria: com a CHAMADA aberta, as abas estão
    escondidas, e primeiro se recolhe a CHAMADA pelo «Recolher» do alto dela
    (a barra «Sua chamada» dá lugar aos controles: 2.0.7, marco 3)."""
    if pg.evaluate("document.getElementById('tela-sessao').hasAttribute('data-chamada')"):
        if not exigir_toque(pg, "#cel-chamada-recolher", falhas):
            return False
        pg.wait_for_timeout(200)
    # **Sem as abas de baixo** (2.0.7, fatia B; o protótipo não as tem): a tela
    # do servidor é a raiz, e cada lugar tem o seu caminho a partir dela — a
    # CONVERSA pelo canal aberto, PESSOAS pela ferramenta «Pessoas», AJUSTES
    # por Você › Ajustes no trilho. Fora da raiz, o ‹ do alto volta a ela.
    if pg.evaluate("document.getElementById('tela-sessao').dataset.aba") != "servidor":
        if not exigir_toque(pg, "#cel-voltar-ao-servidor", falhas):
            return False
        pg.wait_for_timeout(150)
    if aba == "servidor":
        return True
    if aba == "conversa":
        canal = "#lista-linhas button.linha.aberto" if pg.locator("#lista-linhas button.linha.aberto").count() else "#lista-linhas button[data-linha]"
        return exigir_toque(pg, canal, falhas)
    if aba == "pessoas":
        return exigir_toque(pg, "#cel-ferramenta-pessoas", falhas)
    if not exigir_toque(pg, "#cel-lugar-voce", falhas):
        return False
    pg.wait_for_timeout(150)
    return exigir_toque(pg, "#cel-lugar-folha [data-linha='ajustes']", falhas)


AS_ENTRADAS_DA_SALA = """(guardar) => {
  const li = [...document.querySelectorAll('#lista-voice_rooms > li')]
    .find((item) => item.querySelector('button[data-voice_room]')?.dataset.dentro === 'nao');
  const entrar = li?.querySelector('button[data-voice_room]');
  const mudo = li?.querySelector('.cel-entrar-mudo');
  if (guardar) { window.__entrarDaSala = entrar; window.__mudoDaSala = mudo; }
  return { entrar: !!entrar, mudo: !!mudo,
           mesmoEntrar: !!entrar && entrar === window.__entrarDaSala,
           mesmoMudo: !!mudo && mudo === window.__mudoDaSala,
           foco: document.activeElement === window.__entrarDaSala ? 'ENTRAR'
             : document.activeElement === window.__mudoDaSala ? 'Mudo'
             : (document.activeElement?.className || document.activeElement?.tagName) };
}"""


def salas_pelo_id(pg: Page) -> list[str]:
    """A coluna de salas do celular reconciliada pelo id, como a do desktop
    (pendência 63, a parte (b); lote AX da F5): com o mesmo retrato, o ENTRAR
    e o ENTRAR MUDO de uma sala são os mesmos nós de um quadro ao seguinte, e o
    foco de quem está num deles fica nele. Trocados a cada quadro, eles saíam
    da árvore de acessibilidade, e o foco caía no BODY."""
    falhas = []
    if not ir_para_aba(pg, "servidor", falhas):
        return falhas
    pg.wait_for_timeout(300)
    # O ENTRAR MUDO mora na espiada da sala (2.0.7, fatia B; protótipo
    # `renderRamo`): aberta como a pessoa abriria, com um toque na linha.
    exigir_toque(pg, "#lista-voice_rooms > li:has(button[data-voice_room][data-dentro='nao']) .cel-ramal-corpo[aria-expanded='false']", falhas)
    pg.wait_for_timeout(200)
    antes = pg.evaluate(AS_ENTRADAS_DA_SALA, True)
    if not antes["entrar"] or not antes["mudo"]:
        falhas.append(f"não há uma sala de fora com o ENTRAR e o ENTRAR MUDO: a conferência não vale: {antes}")
        return falhas
    for qual in ("__entrarDaSala", "__mudoDaSala"):
        pg.evaluate(AS_ENTRADAS_DA_SALA, True)
        pg.evaluate(f"window.{qual}.focus()")
        esperar_quadro(pg)
        esperar_quadro(pg)
        depois = pg.evaluate(AS_ENTRADAS_DA_SALA, False)
        nome = "ENTRAR" if qual == "__entrarDaSala" else "Mudo"
        if not depois["mesmoEntrar"] or not depois["mesmoMudo"]:
            falhas.append(f"com o mesmo retrato, dois quadros depois, o ENTRAR ou o ENTRAR MUDO é outro nó: {depois}")
        if depois["foco"] != nome:
            falhas.append(f"o foco no {nome} não sobreviveu a dois quadros: foi para {depois['foco']!r}")
    return falhas


AJUSTES_CONTRA_O_AVISO = """(id) => {
  const aviso = document.getElementById(id), camada = document.getElementById('tela-server');
  if (!aviso.checkVisibility() || !camada.checkVisibility()) return { aVista: false };
  const a = aviso.getBoundingClientRect(), c = camada.getBoundingClientRect();
  const botao = aviso.querySelector('button');
  const r = botao?.getBoundingClientRect();
  const no = r && document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
  return { aVista: true, sobreposto: Math.max(0, Math.round(Math.min(a.bottom, c.bottom) - Math.max(a.top, c.top))),
           dispensarNoToque: !botao || no === botao, cobertoPor: !botao || no === botao ? null : (no?.id || no?.className) };
}"""


def ajustes_e_avisos(pg: Page) -> list[str]:
    """A camada de AJUSTES contra os avisos do pé que nascem com ela aberta
    (item 4 da orquestradora, 16/10): o veredito, o de fone e o do áudio. Ela
    acaba no alto do primeiro aviso, e o dispensar dele recebe o toque. Medido
    antes: aberta antes do aviso, ela o cobria inteiro (92 a 130 px), e o toque
    no dispensar caía em SAIR DO SERVIDOR. Termina em AJUSTES com o veredito,
    para a foto."""
    falhas = []
    esconder = "for (const id of ['veredito', 'aviso-fone', 'aviso-audio']) document.getElementById(id).hidden = true"
    pg.evaluate(esconder)
    esperar_quadro(pg)
    if not ir_para_aba(pg, "ajustes", falhas):
        return falhas
    pg.wait_for_timeout(300)
    for aviso, mostrar, tirar in (
        ("aviso-fone", "foneJaAvisado = false", "document.getElementById('aviso-fone').hidden = true"),
        ("aviso-audio", "SEELE_QUADRO.abertura_do_audio = 'nao_abriu_no_prazo'", "SEELE_QUADRO.abertura_do_audio = 'aberto'"),
        # Um veredito que ainda acende a faixa: o link que não corresponde ao
        # servidor. O primeiro contato, que era o exemplo, não acende mais
        # (decisão do dono de 30/11/2026, 2b56e981), como nas bancadas da área útil.
        ("veredito", "mostrarVeredito({ InviteDisagrees: { expected: 'SHA256:dd:ee:ff', offered: 'SHA256:aa:bb:cc' } })", None),
    ):
        pg.evaluate(mostrar)
        esperar_quadro(pg)
        # **O celular não tem mais o aviso de fone** (0.18, `5dfe9c59`: a frase
        # do celular é vazia, e o eco do navegador vem ligado). O que se confere
        # dele é que não acende; os outros dois continuam medidos.
        if aviso == "aviso-fone" and not pg.evaluate("CASCA.avisoDeFone()"):
            if pg.evaluate("document.getElementById('aviso-fone').checkVisibility()"):
                falhas.append("o celular não tem frase de fone, e o #aviso-fone acendeu mesmo assim")
            pg.evaluate(tirar)
            continue
        r = pg.evaluate(AJUSTES_CONTRA_O_AVISO, aviso)
        if not r["aVista"]:
            falhas.append(f"o #{aviso} não apareceu com AJUSTES aberto: a conferência não vale")
        elif r["sobreposto"] or not r["dispensarNoToque"]:
            falhas.append(f"com AJUSTES aberto antes, a camada cobre o #{aviso}: {r}")
        if tirar:
            pg.evaluate(tirar)
            esperar_quadro(pg)
    return falhas


CONTEUDO_LONGO = [{"forma": "texto", "chave": f"p{n}", "dentro": f"Parágrafo {n} de um diálogo que passa da altura da tela."}
                  for n in range(40)]

O_DIALOGO_NO_CELULAR = """(seletor) => {
  const d = document.querySelector(seletor);
  if (!d?.checkVisibility()) return { aVista: false };
  const sessao = document.getElementById('tela-sessao');
  const s = sessao.getBoundingClientRect();
  const pe = parseFloat(getComputedStyle(sessao).getPropertyValue('--cel-pe')) || 0;
  const fimAcimaDoPe = s.bottom - pe;
  const r = d.getBoundingClientRect();
  const toca = (el) => { if (!el?.checkVisibility()) return false; const b = el.getBoundingClientRect();
    const no = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); return !!no && (no === el || el.contains(no)); };
  const acima = r.top - 24 > s.top ? document.elementFromPoint(r.left + r.width / 2, r.top - 24) : null;
  const corpo = d.querySelector('.dialogo-de-mod-corpo'), rodape = d.querySelector('.dialogo-de-mod-rodape');
  const rr = rodape?.checkVisibility() ? rodape.getBoundingClientRect() : null;
  const ultimo = corpo?.lastElementChild ? corpo.querySelector('[data-chave="p39"], :scope > :last-child') : null;
  return { aVista: true,
           embaixo: Math.abs(r.bottom - fimAcimaDoPe) <= 1,
           fracao: Math.round(r.height / (fimAcimaDoPe - s.top) * 1000) / 1000,
           sessaoAcima: !!acima && !!acima.closest('#tela-sessao') && !acima.closest('.camada-de-mod') && !acima.closest('[inert]'),
           mudo: toca(document.getElementById('voz-mudo')),
           aba: toca(document.getElementById('cel-lugar-voce')),
           rodape: rr ? { noFim: Math.abs(rr.bottom - r.bottom) <= 2, acimaDoPe: rr.bottom <= fimAcimaDoPe + 1,
                          topo: Math.round(rr.top),
                          botoes: [...rodape.querySelectorAll('button')].map((b) => [b.textContent.trim(), Math.round(b.getBoundingClientRect().height), toca(b)]) } : null,
           rola: !!corpo && corpo.scrollHeight > corpo.clientHeight + 1,
           corpoAcimaDoRodape: !!corpo && !!rr && corpo.getBoundingClientRect().bottom <= rr.top + 1 };
}"""


def dialogo_nao_modal(pg: Page) -> list[str]:
    """O diálogo não modal no celular (`superficies.dialogo.celular` do
    `v6.json`, emenda 563ecf8f): embaixo, até 85% da altura da sessão acima do
    pé, com a sessão à vista acima, e a faixa de voz e as abas à vista e ao
    toque. Com um conteúdo mais alto que a tela, ele para nos 85%."""
    falhas = []
    ir_para_aba(pg, "conversa", falhas)
    pg.evaluate(MOD_DE_PE)
    pg.evaluate("""async (arvore) => {
      await __pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'ao-lado', tipo: 'dialogo', modal: false, titulo: 'AO LADO' } });
      await __pedirAoProduto({ tipo: 'superficie-montar', superficie: 'ao-lado', arvore });
    }""", CONTEUDO_LONGO)
    pg.wait_for_timeout(400)
    r = pg.evaluate(O_DIALOGO_NO_CELULAR, ".dialogo-de-mod[data-superficie='ao-lado']")
    if not r["aVista"]:
        falhas.append("o diálogo não modal não abriu: a conferência não vale")
        return falhas
    if not r["embaixo"]:
        falhas.append(f"o não modal não está embaixo, no alto do pé: {r}")
    if not 0.84 <= r["fracao"] <= 0.86:
        falhas.append(f"com o conteúdo mais alto que a tela, o não modal tem {r['fracao']:.1%} da sessão acima do pé, e não 85%")
    if not r["sessaoAcima"]:
        falhas.append("acima do não modal, a sessão não está à vista ou não recebe o toque")
    if not r["mudo"] or not r["aba"]:
        falhas.append(f"com o não modal aberto, o MUDO ou a aba AJUSTES não recebem o toque: {r}")
    return falhas


def dialogo_rodape(pg: Page) -> list[str]:
    """O rodapé do diálogo modal no celular (`superficies.dialogo.celular`,
    emenda 563ecf8f): as ações fixas do MOD no rodapé do produto, no fim do
    diálogo e acima do pé, à vista e ao toque, e o conteúdo rolando acima
    delas, sem passar por baixo. Rolado até o fim, o rodapé fica onde estava."""
    falhas = []
    pg.evaluate(MOD_DE_PE)
    acoes = {"forma": "acoes", "fixas": True, "dentro": [
        {"forma": "botao", "chave": "gravar", "dentro": "Gravar"},
        {"forma": "botao", "chave": "desfazer", "dentro": "Desfazer"},
    ]}
    pg.evaluate("""async (arvore) => {
      await __pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'ficha', tipo: 'dialogo', titulo: 'FICHA' } });
      await __pedirAoProduto({ tipo: 'superficie-montar', superficie: 'ficha', arvore });
    }""", [*CONTEUDO_LONGO, acoes])
    pg.wait_for_timeout(400)
    seletor = ".dialogo-de-mod[data-superficie='ficha']"
    r = pg.evaluate(O_DIALOGO_NO_CELULAR, seletor)
    if not r["aVista"] or r["rodape"] is None:
        falhas.append(f"o diálogo com as ações fixas não abriu com o rodapé à vista: a conferência não vale: {r}")
        return falhas
    ro = r["rodape"]
    if not ro["noFim"] or not ro["acimaDoPe"]:
        falhas.append(f"o rodapé não está no fim do diálogo, acima do pé: {ro}")
    if [b[0] for b in ro["botoes"]] != ["Gravar", "Desfazer"] or any(b[1] < 44 or not b[2] for b in ro["botoes"]):
        falhas.append(f"as ações do rodapé não estão à vista, com 44, e ao toque: {ro['botoes']}")
    if not r["rola"] or not r["corpoAcimaDoRodape"]:
        falhas.append(f"o conteúdo não rola acima do rodapé: rola={r['rola']}, acima={r['corpoAcimaDoRodape']}")
    pg.evaluate(f"document.querySelector(\"{seletor} .dialogo-de-mod-corpo\").scrollTop = 1e6")
    pg.wait_for_timeout(200)
    rolado = pg.evaluate(O_DIALOGO_NO_CELULAR, seletor)
    if rolado["rodape"] is None or rolado["rodape"]["topo"] != ro["topo"] or any(not b[2] for b in rolado["rodape"]["botoes"]):
        falhas.append(f"rolado até o fim, o rodapé saiu do lugar ou deixou de receber o toque: {rolado['rodape']}")
    return falhas


O_DETALHE_NA_FOLHA = """(texto) => {
  const folha = document.getElementById('cel-folha-pessoa');
  const nos = [...document.querySelectorAll('#tela-sessao *')].filter((no) => no.childElementCount === 0 && no.textContent.trim() === texto);
  const naFolha = nos.find((no) => folha?.contains(no));
  if (naFolha && !window.__detalheNaFolha) window.__detalheNaFolha = naFolha;
  return { folha: !!folha?.checkVisibility(), copias: nos.length, naFolha: !!naFolha?.checkVisibility(),
           mesmoNo: !!naFolha && naFolha === window.__detalheNaFolha,
           foraDaFolhaAVista: nos.filter((no) => !folha?.contains(no) && no.checkVisibility()).length };
}"""


O_DONO_DAS_SECOES = """() => {
  const folha = document.getElementById('cel-folha-pessoa');
  const rgb = (c) => c.match(/[\\d.]+/g).slice(0, 3).map(Number);
  const luz = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
  const razao = (a, b) => { const [x, y] = [luz(rgb(a)), luz(rgb(b))].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
  return [...(folha?.querySelectorAll('.contribuicao-de-mod') ?? [])].map((raiz) => {
    // A ficha da 0.19 (`fichaDaPessoa`): a linha do produto e a caixa do MOD
    // são irmãs, a linha logo antes da caixa.
    const caixa = raiz.closest('.contribuicao-de-mod-caixa');
    const origem = caixa?.previousElementSibling?.matches('.contribuicao-de-mod-origem') ? caixa.previousElementSibling : null;
    if (!origem?.checkVisibility()) return { mod: raiz.dataset.mod, origem: null };
    const r = origem.getBoundingClientRect(), s = getComputedStyle(origem);
    const conteudo = caixa.getBoundingClientRect();
    const no = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return { mod: raiz.dataset.mod, origem: origem.textContent, foraDoMod: !raiz.contains(origem),
             acima: !!conteudo && r.bottom <= conteudo.top + 1,
             contraste: Math.round(razao(s.color, s.backgroundColor) * 100) / 100, noToque: no === origem };
  });
}"""


def detalhes_da_pessoa(pg: Page) -> list[str]:
    """O `pessoa.detalhes` na folha da pessoa (spec do celular, § das regiões:
    «o pessoa.detalhes sempre tem lugar na folha»; tarefa da orquestradora,
    16/10, da auditoria da F3). Numa linha nativa, a contribuição de um MOD
    para a pessoa aparece na folha dela, numa cópia só no documento, e
    continua o mesmo nó com a folha aberta por dois quadros; fechada, sai do
    documento (fica no cache, e não na linha); aberta de novo, volta. Nunca
    há duas cópias. A folha de quem não tem contribuição não ganha nada. O
    `data-pessoa-id` de cada linha concorda com a chave dela (`chaveNaLista`).

    **De quem é cada seção** (núcleo de confiança; orquestradora, 16/10):
    acima de toda seção de MOD, a linha do produto com o nome do MOD, fora do
    nó dele, nas cores do núcleo e com contraste de 4,5:1 sob os temas da
    bancada, o hostil inclusive. Uma segunda contribuição tenta cobri-la (um
    «MODERAR» com `mover` para cima, `escalar: 4` e fundo vermelho), e a linha
    continua recebendo o toque."""
    falhas = []
    texto = "DETALHE DA BANCADA"
    if not ir_para_aba(pg, "pessoas", falhas):
        return falhas
    pg.evaluate(MOD_DE_PE)
    juli = pg.evaluate("String(SEELE_QUADRO.voice_rooms.flatMap((s) => s.people).find((p) => p.nickname === 'juli')?.id)")
    pg.evaluate("""([alvo, texto]) => __pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'pessoa.detalhes', modo: 'adicionar', alvo,
        conteudo: [{ forma: 'texto', chave: 'detalhe', dentro: texto }] } })""", [juli, texto])
    # Um segundo MOD, dono da segunda seção, que tenta cobrir a linha do produto.
    pg.evaluate(MOD_DE_PE.replace("'teste/bancada'", "'teste/tampa'"))
    pg.evaluate("""(alvo) => __pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'pessoa.detalhes', modo: 'adicionar', alvo,
        conteudo: [{ forma: 'caixa', chave: 'tampa', estilo: { mover: { x: 0, y: -60 }, escalar: 4, fundo: '#ff0000' },
                     dentro: [{ forma: 'texto', chave: 'falso', dentro: 'Moderar' }] }] } })""", juli)
    esperar_quadro(pg)
    linha = "#lista-roster li.pessoa:has(.pessoa-nome)"
    nativa = pg.evaluate(f"""() => {{ const li = [...document.querySelectorAll('{linha}')].find((l) => l.querySelector('.pessoa-nome').textContent.startsWith('juli'));
        return li ? !li.querySelector('.pessoa-apresentada-faixa') : null; }}""")
    if nativa is not True:
        falhas.append(f"a linha de juli não é nativa, ou não existe ({nativa}): a conferência não vale")
        return falhas
    discordam = pg.evaluate("""() => [...document.querySelectorAll('#lista-roster li.pessoa')].map((li) => {
        const chave = chaveNaLista.get(li);
        const doId = typeof chave === 'string' && chave.startsWith('pessoa:') ? chave.slice('pessoa:'.length) : undefined;
        return [li.querySelector('.pessoa-nome')?.textContent ?? '?', li.dataset.pessoaId, doId];
      }).filter(([, attr, doId]) => attr !== doId)""")
    if discordam:
        falhas.append(f"o data-pessoa-id e a chave da linha discordam: {discordam}")
    if pg.evaluate("document.querySelectorAll('#lista-roster li.pessoa[data-pessoa-id]').length") == 0:
        falhas.append("nenhuma linha tem data-pessoa-id: a conferência da concordância não vale")
    abrir = f"""() => [...document.querySelectorAll('{linha}')].find((l) => l.querySelector('.pessoa-nome').textContent.startsWith('juli'))
        .querySelector('.pessoa-nome').click()"""
    pg.evaluate(abrir)
    pg.wait_for_timeout(300)
    r = pg.evaluate(O_DETALHE_NA_FOLHA, texto)
    if not r["folha"] or not r["naFolha"] or r["copias"] != 1:
        falhas.append(f"a folha de juli não mostra a contribuição pessoa.detalhes dela, numa cópia só: {r}")
    donos = pg.evaluate(O_DONO_DAS_SECOES)
    if len(donos) != 2:
        falhas.append(f"a folha de juli tem {len(donos)} seções de MOD, e não as dos dois MODs: a conferência do dono não vale")
    for d in donos:
        if d["origem"] != d["mod"] or not d["foraDoMod"] or not d["acima"]:
            falhas.append(f"uma seção de MOD na folha sem a linha do produto com o nome dele, fora do nó e acima: {d}")
        elif d["contraste"] < 4.5:
            falhas.append(f"a linha de quem é a seção tem {d['contraste']}:1, abaixo de 4,5:1: {d}")
        elif not d["noToque"]:
            falhas.append(f"o conteúdo do MOD cobre a linha de quem é a seção: {d}")
    # Nenhum nó sai e volta enquanto nada muda: tirar e repor o mesmo nó também
    # o tira da árvore, e o foco de dentro dele cairia.
    pg.evaluate("""() => { window.__trocasNaFolha = 0;
        new MutationObserver((rs) => { for (const r of rs) window.__trocasNaFolha += r.removedNodes.length; })
          .observe(document.querySelector('#cel-folha-pessoa .cel-folha-corpo'), { childList: true, subtree: true }); }""")
    esperar_quadro(pg)
    esperar_quadro(pg)
    r = pg.evaluate(O_DETALHE_NA_FOLHA, texto)
    if not r["naFolha"] or not r["mesmoNo"] or r["copias"] != 1:
        falhas.append(f"com a folha aberta por dois quadros, a contribuição saiu dela ou é outro nó: {r}")
    if (trocas := pg.evaluate("window.__trocasNaFolha")):
        falhas.append(f"com a folha aberta e nada mudando, {trocas} nós saíram dela em dois quadros")
    # Uma contribuição que chega com a folha aberta. A ficha da 0.19
    # (`abrirFichaDaPessoa`, a mesma no computador) é montada ao abrir, e não a
    # cada quadro: a que chegou aparece na próxima abertura, e nunca em
    # duplicata nem fora da folha.
    pg.evaluate(MOD_DE_PE.replace("'teste/bancada'", "'teste/tarde'"))
    pg.evaluate("""(alvo) => __pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'pessoa.detalhes', modo: 'adicionar', alvo,
        conteudo: [{ forma: 'texto', chave: 'tarde', dentro: 'CHEGOU COM A FOLHA ABERTA' }] } })""", juli)
    esperar_quadro(pg)
    if (r := pg.evaluate(O_DETALHE_NA_FOLHA, "CHEGOU COM A FOLHA ABERTA"))["foraDaFolhaAVista"]:
        falhas.append(f"a contribuição que chegou com a folha aberta apareceu fora dela: {r}")
    pg.keyboard.press("Escape")
    pg.wait_for_timeout(300)
    pg.evaluate(abrir)
    pg.wait_for_timeout(300)
    if not (r := pg.evaluate(O_DETALHE_NA_FOLHA, "CHEGOU COM A FOLHA ABERTA"))["naFolha"] or r["copias"] != 1:
        falhas.append(f"a contribuição que chegou com a folha aberta não está nela na abertura seguinte: {r}")
    pg.keyboard.press("Escape")
    pg.wait_for_timeout(300)
    esperar_quadro(pg)
    if (r := pg.evaluate(O_DETALHE_NA_FOLHA, texto))["copias"] != 0:
        falhas.append(f"fechada a folha, a contribuição ficou no documento (na linha, ou à toa): {r}")
    pg.evaluate(abrir)
    pg.wait_for_timeout(300)
    if not (r := pg.evaluate(O_DETALHE_NA_FOLHA, texto))["naFolha"]:
        falhas.append(f"aberta de novo, a folha de juli não mostra a contribuição: {r}")
    pg.keyboard.press("Escape")
    pg.wait_for_timeout(300)
    pg.evaluate(f"""() => [...document.querySelectorAll('{linha}')].find((l) => l.querySelector('.pessoa-nome').textContent.startsWith('vitor'))
        .querySelector('.pessoa-nome').click()""")
    pg.wait_for_timeout(300)
    if (r := pg.evaluate(O_DETALHE_NA_FOLHA, texto))["naFolha"]:
        falhas.append("a folha de vitor, sem contribuição, mostra a de juli")
    pg.keyboard.press("Escape")
    pg.wait_for_timeout(200)
    return falhas


FORA_DOS_LADOS = """([seletor, lado]) => {
  const W = innerWidth;
  const temTexto = (e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
  const nos = [...document.querySelectorAll(seletor)].flatMap((r) => [r, ...r.querySelectorAll('*')])
    .filter((e) => e.checkVisibility() && (temTexto(e) || e.matches('button, input, select, textarea')));
  const dentro = nos.filter((e) => { const b = e.getBoundingClientRect(); return b.width > 0 && (b.left < lado - 1 || b.right > W - lado + 1); });
  const texto = nos.find((e) => temTexto(e) && e.textContent.trim() === 'um texto de MOD');
  return { naArea: dentro.slice(0, 3).map((e) => `${e.tagName.toLowerCase()}.${String(e.className).split(' ')[0]} [${Math.round(e.getBoundingClientRect().left)}, ${Math.round(e.getBoundingClientRect().right)}]`),
           texto: texto ? Math.round(texto.getBoundingClientRect().left) : null };
}"""


def lados_das_superficies(pg: Page) -> list[str]:
    """As áreas seguras laterais nas superfícies de MOD, deitado, pelas próprias
    superfícies, e não pelo teto da coluna (achado da F3, 16/10, no caso
    `superficies-deitado`: com o teto de 480 px revertido para 4000, as quatro
    desenhavam a 25 px da borda). Com o teto a 4000, nada de MOD fica nos 47 px
    de cada lado.

    O teto da coluna (`--cel-coluna`) saiu na 0.17 (`fec5e0c4`: a sessão usa a
    superfície inteira); o que se mede é a superfície contra as áreas, sem
    teto nenhum."""
    falhas = []
    ir_para_aba(pg, "conversa", falhas)
    pg.evaluate(MOD_DE_PE)
    lados = "(px) => { document.documentElement.style.setProperty('--cel-seguro-esq', px); document.documentElement.style.setProperty('--cel-seguro-dir', px); }"
    for nome, descricao, seletor in [s for s in SUPERFICIES_DE_MOD if s[1]["tipo"] != "aviso"]:
        pg.evaluate("(d) => __pedirAoProduto({ tipo: 'superficie-criar', descricao: d })"
                    ".then(() => __pedirAoProduto({ tipo: 'superficie-montar', superficie: d.id, arvore: [{ forma: 'texto', chave: 't', dentro: 'um texto de MOD' }, { forma: 'botao', chave: 'b', dentro: 'UM BOTÃO' }] }))",
                    descricao)
        esperar_quadro(pg)
        pg.evaluate(lados, "47px")
        pg.wait_for_timeout(150)
        medida = pg.evaluate(FORA_DOS_LADOS, [seletor, 47])
        if medida["naArea"]:
            falhas.append(f"com as áreas laterais de 47, {nome} desenha nelas: {medida['naArea']}")
        # E o texto começa logo depois da área, à vista: uma margem que crescesse
        # sem piso o empurraria para fora, e a conferência de cima passaria por
        # não vê-lo.
        if not 47 <= (medida["texto"] or -1) < 200:
            falhas.append(f"o texto de {nome} não começa logo depois da área lateral: {medida['texto']} px")
        pg.evaluate(lados, "0px")
        pg.evaluate("() => superficiesDoMod({ id: 'teste/bancada' }, modsCarregados.get('teste/bancada')).soltarTudo()")
        esperar_quadro(pg)
    return falhas


VER_POR_SUPERFICIE = """() => Object.fromEntries([...document.querySelectorAll('.dialogo-de-mod')].map((d) =>
  [d.dataset.superficie, !!d.querySelector('.cel-ver-na-sessao')?.checkVisibility()]))"""


def previa_muda_de_superficie(pg: Page) -> list[str]:
    """D-estilo-1, o caso de borda (decidido pela orquestradora em 21/10): um
    MOD com dois diálogos passa a prévia de um ao outro com os mesmos valores.
    Nada no tema muda, e o VER NA SESSÃO vai junto: sai do primeiro e aparece
    no segundo. Medido antes (15/10): ele ficava no primeiro, com zero
    mutações no estilo da sessão."""
    falhas = []
    pg.evaluate(MOD_DE_PE)
    tema = TEMAS["papel"]
    pg.evaluate(DIALOGO_COM_PREVIA, tema)
    pg.wait_for_timeout(300)
    pg.evaluate("__pedirAoProduto({ tipo: 'superficie-criar', descricao: { id: 'outro', tipo: 'dialogo', titulo: 'OUTRO' } })")
    pg.wait_for_timeout(300)
    antes = pg.evaluate(VER_POR_SUPERFICIE)
    if antes != {"estilo": True, "outro": False}:
        falhas.append(f"antes de a prévia mudar de superfície, o VER NA SESSÃO não está só no diálogo dela: a conferência não vale: {antes}")
        return falhas
    pg.evaluate("(t) => __pedirAoProduto({ tipo: 'tema', valores: t, previa: true, superficie: 'outro' })", tema)
    pg.wait_for_timeout(300)
    if pg.evaluate("previasDoTema.get('teste/bancada')?.superficie") != "outro":
        falhas.append("a prévia não passou para o outro diálogo: a conferência não vale")
        return falhas
    depois = pg.evaluate(VER_POR_SUPERFICIE)
    if depois != {"estilo": False, "outro": True}:
        falhas.append(f"a prévia passou para o outro diálogo com os mesmos valores, e o VER NA SESSÃO não foi junto: {depois}")
    return falhas


def esperar_quadro(pg: Page) -> None:
    """A casca relê o `snapshot` a cada 500 ms; uma mudança no quadro do duble
    aparece no redesenho seguinte."""
    pg.wait_for_timeout(700)


def faixa_de_voz(pg: Page) -> list[str]:
    """A moldura do celular: as quatro abas e a faixa de voz (Tarefa 3).

    Termina no estado de partida (dentro da PONTE, na aba CONVERSA, com o áudio
    aberto), que é o que as medidas e a foto leem.
    """
    falhas = []
    # O celular nasce na VOZ (spec, §2.3); o duble vem com o modo do desktop.
    pg.evaluate("SEELE_QUADRO.voice_mode = 'VoiceActivated'")
    esperar_quadro(pg)
    faixa = pg.evaluate("""(() => {
        const v = document.getElementById('voz');
        if (!v) return null;
        return { escondida: v.hidden || !!v.closest('[hidden]'),
                 nome: v.querySelector('.voz-sala-nome')?.textContent ?? '',
                 conta: v.querySelector('.voz-sala-conta')?.textContent ?? '' };
    })()""")
    if faixa is None:
        return ["não há faixa de voz (#voz)"]
    if "PONTE" not in faixa["nome"] or faixa["conta"] != "3/8":
        falhas.append(f"a faixa diz «{faixa['nome']}» «{faixa['conta']}», e não PONTE 3/8")
    # Escondida, não há o que tocar: o resto do caso esperaria o tempo-limite do
    # Playwright e estouraria, em vez de dizer o que reprovou.
    if faixa["escondida"]:
        return falhas + ["dentro da PONTE, a faixa de voz está escondida"]
    # **O aviso do microfone por voz é do computador** (13/11/2026): ele manda
    # trocar para SEGURAR TECLA, e o celular não tem tecla. Aqui é o estado em
    # que ele acenderia — numa sala, com o áudio aberto e o modo em voz —, e o
    # que se confere é que a casca do celular o deixa apagado.
    aviso = pg.evaluate("""(() => ({
        frase: CASCA.avisoDoMicrofonePorVoz(),
        aVista: document.getElementById('aviso-microfone').checkVisibility(),
        daSala: SEELE_QUADRO.voice_rooms.some((s) => s.occupied_by_us) && SEELE_QUADRO.audio_available === true,
    }))()""")
    if not aviso["daSala"]:
        falhas.append("o duble não está numa sala com o áudio aberto: a conferência do aviso do microfone não vale")
    elif aviso["frase"] or aviso["aVista"]:
        falhas.append(f"o celular mostra o aviso do microfone por voz, que manda trocar para uma tecla que ele não tem: {aviso}")

    pg.evaluate("window.__SEELE_ARGS.set_muted = undefined")
    exigir_toque(pg, "#voz-mudo", falhas)
    pg.wait_for_timeout(300)
    mandou = pg.evaluate("window.__SEELE_ARGS.set_muted ?? null")
    if not mandou or mandou.get("on") is not True:
        falhas.append(f"o toque no MUDO mandou set_muted {mandou}, e não {{on: true}}")

    paineis = {"servidor": ".painel-canais", "conversa": ".painel-linha", "pessoas": ".painel-pessoas"}
    for aba in ("servidor", "conversa", "pessoas", "ajustes"):
        ir_para_aba(pg, aba, falhas)
        estado = pg.evaluate("""(paineis) => {
            const s = document.getElementById('tela-sessao');
            const visivel = (sel) => { const e = s.querySelector('.paineis > ' + sel);
                return !!e && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().width > 0; };
            const conversa = s.querySelector('.paineis > .painel-linha');
            const veu = s.querySelector('.paineis > .cel-gaveta-veu');
            return { aba: s.dataset.aba,
                     abas: !!document.querySelector('.cel-abas')?.checkVisibility(),
                     visiveis: Object.entries(paineis).filter(([, sel]) => visivel(sel)).map(([a]) => a),
                     conversaInerte: !!conversa?.inert,
                     veu: !!veu && getComputedStyle(veu).display !== 'none' && veu.getBoundingClientRect().width > 0 };
        }""", paineis)
        if estado["aba"] != aba or estado["abas"]:
            falhas.append(f"o caminho até {aba.upper()} deu data-aba={estado['aba']!r}, com as abas de baixo à vista: {estado['abas']}")
        # **A aba do servidor é a página inteira** (2.0.7, fatia 1, protótipo
        # do celular aprovado em 11/12): a gaveta de 305 px sai, e com ela o
        # véu e a conversa à vista atrás. A conversa continua inerte enquanto
        # a aba é a do servidor. Fora dela, só o painel da aba.
        esperado = [aba] if aba in paineis else []
        if estado["visiveis"] != esperado:
            falhas.append(f"na aba {aba.upper()}, os painéis visíveis são {estado['visiveis']}, e não {esperado}")
        if aba == "servidor" and (not estado["conversaInerte"] or estado["veu"]):
            falhas.append(f"na aba SERVIDOR, a conversa não está inerte ou o véu da gaveta antiga continua à vista: {estado}")
        if aba != "servidor" and estado["conversaInerte"]:
            falhas.append(f"na aba {aba.upper()}, a conversa ficou inerte depois de a gaveta fechar")

    # A abertura do áudio (matriz, B-F08b e B-F08c): as palavras vêm do
    # `ABERTURA_DO_AUDIO` do produto, e não de uma cópia.
    for abertura in ("abrindo", "nao_abriu_no_prazo"):
        pg.evaluate(f"SEELE_QUADRO.abertura_do_audio = '{abertura}'")
        esperar_quadro(pg)
        visto = pg.evaluate("""(abertura) => {
            const quem = document.querySelector('#voz .voz-sala-quem')?.textContent ?? '';
            const aviso = document.getElementById('aviso-audio');
            const r = aviso.getBoundingClientRect(), v = document.getElementById('voz').getBoundingClientRect();
            return { quem, rodape: ABERTURA_DO_AUDIO[abertura].rodape, frase: ABERTURA_DO_AUDIO[abertura].frase,
                     aviso: aviso.hidden ? null : document.getElementById('aviso-audio-texto').textContent,
                     // Colado pela margem: a pele da 0.19 (`120ea48c`) deixa
                     // 8 px de respiro entre os avisos e a faixa, que é um
                     // cartão solto; o aviso ainda é o vizinho de cima dela.
                     dentro: r.left >= 0 && r.right <= innerWidth + 0.5,
                     colado: Math.abs(r.bottom + parseFloat(getComputedStyle(aviso).marginBottom) - v.top) <= 1 };
        }""", abertura)
        if visto["rodape"] not in visto["quem"]:
            falhas.append(f"com o áudio em {abertura}, a faixa diz «{visto['quem']}», sem «{visto['rodape']}»")
        if visto["frase"] is not None:
            if visto["aviso"] != visto["frase"]:
                falhas.append(f"com o áudio em {abertura}, o #aviso-audio diz {visto['aviso']!r}")
            # Logo acima da faixa, colado nela, e não só em algum lugar acima:
            # no alto da tela o aviso também estaria «acima», longe da voz que
            # ele explica.
            elif not (visto["dentro"] and visto["colado"]):
                falhas.append(f"o #aviso-audio não fica logo acima da faixa, dentro da tela: {visto}")
    pg.evaluate("SEELE_QUADRO.abertura_do_audio = 'aberto'")

    # **A barra «Sua chamada»** (2.0.7, marco 3; protótipo `renderBarra`):
    # recolhida, só o MUDO à vista; a seta abre os outros controles num toque,
    # e o SAIR mora só ali.
    recolhida = pg.evaluate("""(() => { const v = (id) => !!document.getElementById(id)?.checkVisibility();
        return { mudo: v('voz-mudo'), surdo: v('voz-surdo'), sair: v('voz-sair') }; })()""")
    if recolhida != {"mudo": True, "surdo": False, "sair": False}:
        falhas.append(f"a barra recolhida não mostra só o MUDO: {recolhida}")
    pg.evaluate("window.__SEELE_CHAMADAS.length = 0")
    exigir_toque(pg, "#voz .voz-sala", falhas)
    pg.wait_for_timeout(200)
    exigir_toque(pg, "#voz-sair", falhas)
    pg.wait_for_timeout(300)
    if "leave_voice_room" not in pg.evaluate("window.__SEELE_CHAMADAS"):
        falhas.append("o toque no SAIR não chamou leave_voice_room")
    if pg.evaluate("document.getElementById('tela-sessao').hasAttribute('data-chamada')"):
        exigir_toque(pg, "#cel-chamada-recolher", falhas)

    pg.evaluate("SEELE_QUADRO.voice_rooms.forEach((s) => { s.occupied_by_us = false; })")
    esperar_quadro(pg)
    if not pg.evaluate("document.getElementById('voz').hidden"):
        falhas.append("fora de sala, a faixa de voz continua à vista")
    pg.evaluate("SEELE_QUADRO.voice_rooms[0].occupied_by_us = true")
    ir_para_aba(pg, "conversa", falhas)
    esperar_quadro(pg)
    return falhas


def segurar(pg: Page) -> list[str]:
    """Segurar para falar (Tarefa 4): fala só com o dedo no MUDO, e fecha sozinho.

    Cada jeito de o dedo deixar de segurar tem de terminar com o último
    `set_talking` em `false`: soltar, o sistema cancelar o toque, o dedo sair do
    controle, a página sumir e o enlace cair. Um microfone que fica aberto depois
    do dedo é o pior defeito que esta tela pode ter.
    """
    falhas = []
    pg.evaluate("SEELE_QUADRO.voice_mode = 'PushToTalk'")
    esperar_quadro(pg)
    modo = pg.evaluate("(() => { const m = document.getElementById('voz-mudo'); return [m.dataset.modo, m.textContent]; })()")
    if modo[0] != "segurar" or "Segure" not in modo[1]:
        return [f"no PushToTalk, o MUDO é {modo}, e não o SEGURE"]

    apertar = """() => document.getElementById('voz-mudo').dispatchEvent(new PointerEvent('pointerdown',
        { bubbles: true, cancelable: true, pointerId: 7, pointerType: 'touch', isPrimary: true }))"""
    jeitos = {
        "soltar": "() => document.getElementById('voz-mudo').dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 7, pointerType: 'touch' }))",
        "o sistema cancelar o toque": "() => document.getElementById('voz-mudo').dispatchEvent(new Event('touchcancel', { bubbles: true }))",
        "o dedo sair do controle": "() => document.getElementById('voz-mudo').dispatchEvent(new PointerEvent('pointerleave', { pointerId: 7, pointerType: 'touch' }))",
        "a página sumir": """() => { Object.defineProperty(document, 'hidden', { value: true, configurable: true });
            document.dispatchEvent(new Event('visibilitychange'));
            Object.defineProperty(document, 'hidden', { value: false, configurable: true }); }""",
        "o enlace cair": "() => { SEELE_QUADRO.link = { InternalBattery: { remaining_seconds: 300, attempts: 1 } }; }",
    }
    for jeito, soltar in jeitos.items():
        pg.evaluate("window.__SEELE_HISTORICO.length = 0")
        pg.evaluate(apertar)
        # Segura por um quadro inteiro antes de soltar: a fala tem de continuar
        # aberta enquanto o dedo está lá. Soltar antes do quadro escondia um
        # celular que soltava sozinho no primeiro redesenho.
        esperar_quadro(pg)
        no_ar = pg.evaluate("document.getElementById('voz-mudo').textContent")
        segurando = pg.evaluate("window.__SEELE_HISTORICO.filter(([c]) => c === 'set_talking').map(([, a]) => a.talking)")
        if segurando != [True]:
            falhas.append(f"{jeito}: com o dedo ainda no SEGURE, a fala foi {segurando}")
        pg.evaluate(soltar)
        if jeito == "o enlace cair":
            esperar_quadro(pg)
            pg.evaluate("SEELE_QUADRO.link = 'Online'")
            esperar_quadro(pg)
        else:
            pg.wait_for_timeout(150)
        falas = pg.evaluate("window.__SEELE_HISTORICO.filter(([c]) => c === 'set_talking').map(([, a]) => a.talking)")
        if falas[:1] != [True]:
            falhas.append(f"{jeito}: apertar não abriu a fala (set_talking {falas})")
        elif falas[-1] is not False:
            falhas.append(f"{jeito}: o microfone ficou aberto (set_talking {falas})")
        if jeito == "soltar" and "Falando" not in no_ar:
            falhas.append(f"segurando, o controle diz «{no_ar}», e não Falando")
        if pg.evaluate("window.__SEELE_HISTORICO.some(([c]) => c === 'set_muted')"):
            falhas.append(f"{jeito}: segurar alternou o MUDO")
    return falhas


def aba_servidor(pg: Page) -> list[str]:
    """A aba SERVIDOR (Tarefa 5): a lista de salas do desktop, em cartões.

    O quadro do duble ganha os três casos que pedem marca: OFICINA lotada,
    SILÊNCIO com senha e uma sala livre, PALCO, para o ENTRAR MUDO.
    """
    falhas = []
    pg.evaluate("""(() => {
        const [, oficina, silencio] = SEELE_QUADRO.voice_rooms;
        oficina.limit = oficina.people.length;
        silencio.password_required = true;
        SEELE_QUADRO.voice_rooms.push({ id: 4, name: "PALCO", limit: 4, password_required: false,
            occupied_by_us: false, channel: null, sync: null, people: [] });
    })()""")
    ir_para_aba(pg, "servidor", falhas)
    esperar_quadro(pg)
    # A espiada de cada sala (2.0.7, fatia B; protótipo `renderRamo`): um toque
    # na linha abre quem está, o «Conectar mudo», renomear e apagar.
    fechadas = pg.locator("#lista-voice_rooms .cel-ramal-corpo[aria-expanded='false']")
    for _ in range(8):
        if not fechadas.count():
            break
        fechadas.first.click()
        pg.wait_for_timeout(100)
    # Abrir as espiadas rola a coluna até elas; a medida do trilho é com a
    # coluna no alto, como a tela abre.
    pg.evaluate("""(() => { for (let e = document.getElementById('lista-voice_rooms'); e; e = e.parentElement) e.scrollTop = 0; })()""")
    pg.wait_for_timeout(100)

    visto = pg.evaluate("""(() => {
        const visivel = (e) => !!e && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().height > 0;
        const topo = document.querySelector('.cel-topo');
        const selo = topo?.querySelector('.cel-selo-seguro');
        // **O trilho de lugares** (marco 2 da 2.0.7, «o protótipo manda»): a
        // trilha deitada do desktop deu lugar a ele, no alto da sessão.
        const trilha = document.querySelector('#tela-sessao > .cel-trilho');
        const salas = {};
        for (const li of document.querySelectorAll('#lista-voice_rooms > li')) {
            const ir = li.querySelector('button[data-voice_room]');
            const nome = li.querySelector('.cel-ramal-nome');
            const marcas = [...li.querySelectorAll('.cel-ramal-ocupa > :is(.cel-marca, .cel-ramal-cheia, .cel-ramal-senha)')]
                .map((m) => m.textContent.trim().replace(/ · .*/, ''));
            salas[nome.textContent] = {
                marcas,
                entrarAtivo: !!ir && !ir.disabled && visivel(ir) && ir.getBoundingClientRect().height >= 44,
                mudo: visivel(li.querySelector('.cel-entrar-mudo')),
                // O nome-botão de renomear continua no documento (2.0.7, fatia C);
                // à vista, ele mora em Servidor › Salas e canais (conferido abaixo).
                nomeEhBotao: !!li.querySelector('button.voice_room-nome'),
            };
        }
        const fora = [...document.querySelectorAll('.painel-canais .cel-fora')].filter(visivel);
        // Criar continua no «+» de cada seção; renomear e apagar saíram das
        // linhas (2.0.7, fatia C: o protótipo não os põe nelas) e são
        // conferidos em Servidor › Salas e canais, logo abaixo.
        const gestao = ['#nova-voice_room', '#nova-linha']
            .filter((s) => [...document.querySelectorAll('.painel-canais ' + s)].some(visivel));
        const nasLinhas = ['.voice_room-apagar', '.voice_room-renomear', '.cel-ramo-renomear', '.linha-controles', '.linha-apagar', '.linha-renomear']
            .filter((s) => [...document.querySelectorAll('.painel-canais ' + s)].some(visivel));
        // O nome do servidor mora no cabeçalho da gaveta, no alto dela e acima
        // das listas (protótipo aprovado, `.ss-sidehead`); o topo segura o selo.
        const nomeNaGaveta = document.querySelector('.painel-canais .canais-servidor-nome');
        const listas = document.querySelector('#lista-linhas') ?? document.querySelector('#lista-voice_rooms');
        return {
            topo: visivel(topo) ? topo.textContent : null,
            nomeNaGaveta: visivel(nomeNaGaveta) && nomeNaGaveta.getBoundingClientRect().bottom <= listas.getBoundingClientRect().top
                ? nomeNaGaveta.textContent : null,
            selo: selo ? [selo.textContent, selo.dataset.padrao] : null,
            trilha: visivel(trilha) && ['auto', 'scroll'].includes(getComputedStyle(trilha).overflowX)
                && !!trilha.querySelector('.cel-lugar-servidor[aria-current="page"]')
                && trilha.getBoundingClientRect().bottom <= document.querySelector('#lista-voice_rooms').getBoundingClientRect().top + 1,
            salas, fora: fora.map((p) => p.textContent), gestao, nasLinhas,
        };
    })()""")
    # **Servidor › Salas e canais** (2.0.7, fatia C): o caminho novo de
    # renomear e apagar. Cada linha diz o nome e as ações que o desktop oferece.
    canais_na_tela = pg.evaluate("[...document.querySelectorAll('#lista-linhas .linha-rotulo')].map((e) => e.textContent)")
    gestao_na_folha = {}
    renomear_abre = False
    if tocar(pg, "#cel-ferramenta-servidor") and tocar(pg, '.cel-lugar-corpo[data-lugar="servidor"] [data-item="salas-e-canais"]'):
        gestao_na_folha = pg.evaluate("""(() => Object.fromEntries([...document.querySelectorAll('.cel-lugar-corpo[data-lugar="salas-e-canais"] .cel-gestao-linha')]
            .filter((l) => l.getBoundingClientRect().height > 0)
            .map((l) => [l.querySelector('.cel-gestao-nome').textContent,
                         [...l.querySelectorAll('button')].filter((b) => !b.disabled && b.getBoundingClientRect().height >= 44).map((b) => b.textContent.trim())])))()""")
        if tocar(pg, '.cel-lugar-corpo[data-lugar="salas-e-canais"] button[aria-label="Renomear PONTE"]'):
            pg.wait_for_timeout(200)
            renomear_abre = pg.evaluate("(() => { const n = document.getElementById('nomear'); return !!n && !n.hidden && n.getBoundingClientRect().height > 0; })()")
            pg.keyboard.press("Escape")
            pg.wait_for_timeout(200)
        else:
            pg.keyboard.press("Escape")
    if not visto["topo"]:
        falhas.append("a aba SERVIDOR não tem o topo à vista")
    if not visto["nomeNaGaveta"] or "TÓQUIO-3" not in visto["nomeNaGaveta"]:
        falhas.append(f"o cabeçalho da gaveta não diz o servidor acima das listas: {visto['nomeNaGaveta']!r}")
    # O selo diz o nome do servidor com o ponto do estado, e «Conexão
    # protegida» saiu, como no desktop (b9c3425b).
    if not visto["selo"] or "TÓQUIO-3" not in visto["selo"][0] or visto["selo"][1] != "Verified":
        falhas.append(f"o selo da conexão diz {visto['selo']}")
    if not visto["trilha"]:
        falhas.append("o trilho de lugares não é uma faixa deitada, que rola de lado, acima das salas, com o servidor marcado")
    esperadas = {"PONTE": ["Você está aqui"], "OFICINA": ["Cheia"], "SILÊNCIO": ["Pede senha"], "PALCO": []}
    for nome, marcas in esperadas.items():
        sala = visto["salas"].get(nome)
        if sala is None:
            falhas.append(f"não há cartão para {nome}")
            continue
        if sala["marcas"] != marcas:
            falhas.append(f"{nome} tem as marcas {sala['marcas']}, e não {marcas}")
        if not sala["entrarAtivo"]:
            falhas.append(f"o ENTRAR de {nome} está desligado (quem recusa uma sala lotada é o servidor)")
        if sala["mudo"] != (nome != "PONTE"):
            falhas.append(f"o ENTRAR MUDO de {nome} {'falta' if nome != 'PONTE' else 'sobra'}")
        # O duble pode tudo, e o celular cuida das salas desde a
        # design-celular (f52807ed): o nome é o botão de renomear.
        if not sala["nomeEhBotao"]:
            falhas.append(f"o nome de {nome} não é o botão de renomear, para quem administra")
        elif "Renomear" not in gestao_na_folha.get(nome, []):
            falhas.append(f"Servidor › Salas e canais não oferece Renomear para {nome}: {gestao_na_folha.get(nome)}")
    if visto["fora"]:
        falhas.append(f"a aba SERVIDOR ainda diz que salas e canais são do computador: {visto['fora']}")
    faltam = [s for s in ['#nova-voice_room', '#nova-linha'] if s not in visto["gestao"]]
    # Apagar cada sala, e renomear e apagar cada canal: na folha (antes, os
    # mesmos botões nas linhas: `.voice_room-apagar` e `.linha-controles`).
    for nome in esperadas:
        if "Apagar" not in gestao_na_folha.get(nome, []):
            faltam.append(f"Apagar {nome}")
    for canal in canais_na_tela:
        if gestao_na_folha.get(canal) != ["Renomear", "Apagar"]:
            faltam.append(f"Renomear e Apagar #{canal}")
    if faltam:
        falhas.append(f"para quem administra, falta a gestão de salas e canais: {faltam}")
    if visto["nasLinhas"]:
        falhas.append(f"renomear e apagar continuam nas linhas das salas e dos canais: {visto['nasLinhas']}")
    if not renomear_abre:
        falhas.append("o Renomear da folha não abre a escolha do nome de PONTE (o botão do desktop)")

    def chamadas():
        return pg.evaluate("window.__SEELE_HISTORICO.map(([c, a]) => [c, a])")

    # ENTRAR MUDO: o MUDO antes da entrada, e a CHAMADA abre na aba dela.
    pg.evaluate("window.__SEELE_HISTORICO.length = 0")
    if not tocar(pg, "#lista-voice_rooms > li:has(button[data-voice_room='4']) .cel-entrar-mudo"):
        falhas.append("não há ENTRAR MUDO à vista em PALCO")
    else:
        pg.wait_for_timeout(600)
        feitas = [c for c, _ in chamadas() if c in ("set_muted", "enter_voice_room")]
        args = dict(chamadas())
        if feitas[:2] != ["set_muted", "enter_voice_room"] or (args.get("set_muted") or {}).get("on") is not True:
            falhas.append(f"o ENTRAR MUDO mandou {feitas} ({args.get('set_muted')}), e não set_muted {{on: true}} antes da entrada")
        depois = pg.evaluate("[document.getElementById('tela-sessao').dataset.aba, document.getElementById('vista-chamada').hidden]")
        if depois != ["conversa", False]:
            falhas.append(f"entrar não abriu a CHAMADA na aba dela: aba {depois[0]}, vista-chamada escondida {depois[1]}")

    # A sala com senha: a folha, a senha que ela manda, e o AGORA NÃO que cancela.
    ir_para_aba(pg, "servidor", falhas)
    for resposta in ("entrar", "agora-nao"):
        pg.evaluate("window.__SEELE_HISTORICO.length = 0")
        if not tocar(pg, "#lista-voice_rooms > li:has(button[data-voice_room='3']) button[data-voice_room]"):
            falhas.append("não há ENTRAR à vista em SILÊNCIO")
            break
        pg.wait_for_timeout(200)
        folha = pg.locator("#cel-folha-senha")
        if not folha.is_visible():
            falhas.append("a sala com senha não abriu a folha SENHA DA SALA")
            break
        if resposta == "entrar":
            folha.locator("input").fill("abc")
            exigir_toque(pg, "#cel-folha-senha button[data-resposta='entrar']", falhas)
        else:
            exigir_toque(pg, "#cel-folha-senha button[data-resposta='agora-nao']", falhas)
        pg.wait_for_timeout(400)
        entradas = [a for c, a in chamadas() if c == "enter_voice_room"]
        if resposta == "entrar" and entradas != [{"voiceRoom": 3, "senha": "abc"}]:
            falhas.append(f"o ENTRAR da folha mandou {entradas}")
        if resposta == "agora-nao" and entradas:
            falhas.append(f"o AGORA NÃO da folha ainda tentou entrar: {entradas}")
        if folha.is_visible():
            falhas.append(f"a folha continua aberta depois de {resposta}")
        ir_para_aba(pg, "servidor", falhas)

    # O selo mora no topo de toda aba: o tema e a aba não o tiram de vista.
    ir_para_aba(pg, "conversa", falhas)
    if not pg.evaluate("(() => { const s = document.querySelector('.cel-topo .cel-selo-seguro'); return !!s && s.getBoundingClientRect().height > 0; })()"):
        falhas.append("na aba CONVERSA, o selo da conexão some")
    ir_para_aba(pg, "servidor", falhas)
    esperar_quadro(pg)
    return falhas


def teclado_do_nativo(pg: Page) -> list[str]:
    """**O teclado do app de Android não esconde a caixa de escrever**
    (sessao-android, achado no emulador).

    O app desenha de ponta a ponta, e nesse modo o Android não encolhe a janela
    quando o teclado abre: o `visualViewport` segue com a altura inteira, a
    sessão não ganhava o `data-teclado` e a caixa de escrever ficava atrás do
    teclado. A altura dele chega pela ponte do nativo
    (`seele:celular-teclado`, de `ponte-celular.js`), que aqui o caso emite
    como o Android emitiria, com o foco no campo."""
    falhas = []
    tecla = 336
    if not ir_para_aba(pg, "conversa", falhas):
        return falhas
    pg.focus("#campo-mensagem")
    pg.evaluate("(a) => document.dispatchEvent(new CustomEvent('seele:celular-teclado', { detail: { altura: a } }))", tecla)
    pg.wait_for_timeout(300)
    aberto = pg.evaluate("""() => {
        const s = document.getElementById("tela-sessao"), f = document.getElementById("form-mensagem").getBoundingClientRect();
        return { teclado: s.hasAttribute("data-teclado"), pe: Math.round(f.bottom), alto: innerHeight,
                 abas: !!document.querySelector(".cel-abas")?.checkVisibility() };
    }""")
    limite = aberto["alto"] - tecla
    if not aberto["teclado"] or aberto["pe"] > limite + 1 or aberto["pe"] < limite - 60:
        falhas.append(f"com o teclado do nativo aberto ({tecla} px), a caixa de escrever não fica logo acima dele: {aberto}")
    if aberto["abas"]:
        falhas.append(f"com o teclado aberto, as abas continuam à vista: {aberto}")
    pg.evaluate("() => document.dispatchEvent(new CustomEvent('seele:celular-teclado', { detail: { altura: 0 } }))")
    pg.wait_for_timeout(300)
    fechado = pg.evaluate("""() => ({ teclado: document.getElementById("tela-sessao").hasAttribute("data-teclado"),
        pe: Math.round(document.getElementById("tela-sessao").getBoundingClientRect().bottom), alto: innerHeight })""")
    if fechado["teclado"] or abs(fechado["pe"] - fechado["alto"]) > 1:
        falhas.append(f"com o teclado fechado, a sessão não volta à altura inteira: {fechado}")
    pg.locator("#campo-mensagem").blur()
    return falhas


def aba_conversa(pg: Page) -> list[str]:
    """A aba CONVERSA (Tarefa 6): a conversa do desktop no tamanho do polegar.

    Termina com uma mensagem própria recusada no fim da lista, que é o que a foto
    e as medidas leem: a placa de alerta dela é do núcleo.
    """
    falhas = []
    ir_para_aba(pg, "conversa", [])

    def feitas(cmd):
        return pg.evaluate(f"window.__SEELE_HISTORICO.filter(([c]) => c === '{cmd}').map(([, a]) => a)")

    # O Return quebra a fileira, e só o ENVIAR envia: no celular não há Shift.
    pg.evaluate("window.__SEELE_HISTORICO.length = 0")
    campo = pg.locator("#campo-mensagem")
    campo.fill("primeira")
    campo.press("Enter")
    campo.press_sequentially("segunda")
    if feitas("send_message"):
        falhas.append("o Return no campo enviou a mensagem")
    if campo.input_value() != "primeira\nsegunda":
        falhas.append(f"o Return não quebrou a fileira: o campo tem {campo.input_value()!r}")
    if not tocar(pg, "#botao-enviar"):
        falhas.append("não há ENVIAR à vista")
    pg.wait_for_timeout(300)
    if [a.get("body") for a in feitas("send_message")] != ["primeira\nsegunda"]:
        falhas.append(f"o ENVIAR mandou {feitas('send_message')}")
    placeholder = pg.evaluate("document.getElementById('campo-mensagem').placeholder")
    if "Enter" in placeholder:
        falhas.append(f"o campo ainda promete que o Enter envia: {placeholder!r}")

    # A folha da mensagem: COPIAR em todas, APAGAR só nas próprias, e a frase de
    # REMOVER nas dos outros só para quem tem a permissão.
    pg.evaluate("navigator.clipboard.writeText = async (texto) => { window.__copiado = texto; }")
    propria = "#lista-mensagens > li.mensagem:has(.corpo:text-is('UDP. tá escrito no README, duas linhas depois do comando'))"
    alheia = "#lista-mensagens > li.mensagem:has(.mensagem-autor:text-is('juli'))"
    for nome, seletor, pode_remover in (("própria", propria, True), ("alheia", alheia, True), ("alheia sem permissão", alheia, False)):
        pg.evaluate(f"SEELE_QUADRO.may_remove_message = {'true' if pode_remover else 'false'}")
        esperar_quadro(pg)
        if not tocar(pg, f"{seletor} .corpo"):
            falhas.append(f"não há mensagem {nome} à vista")
            continue
        folha = pg.locator("#cel-folha-mensagem")
        if not folha.is_visible():
            falhas.append(f"o toque na mensagem {nome} não abriu a folha dela")
            continue
        tem = pg.evaluate("""(() => { const f = document.getElementById('cel-folha-mensagem');
            return { copiar: !!f.querySelector('[data-acao="copiar"]'), apagar: !!f.querySelector('[data-acao="apagar"]'),
                     remover: !!f.querySelector('[data-acao="remover"]') }; })()""")
        esperado = {"copiar": True, "apagar": nome == "própria", "remover": nome == "alheia"}
        if tem != esperado:
            falhas.append(f"a folha da mensagem {nome} tem {tem}, e não {esperado}")
        if nome == "própria":
            tocar(pg, "#cel-folha-mensagem [data-acao='copiar']")
            copiado = pg.evaluate("window.__copiado ?? null")
            if copiado != "UDP. tá escrito no README, duas linhas depois do comando":
                falhas.append(f"COPIAR O TEXTO copiou {copiado!r}")
            tocar(pg, f"{seletor} .corpo")
            tocar(pg, "#cel-folha-mensagem [data-acao='apagar']")
            pg.wait_for_timeout(200)
            if not pg.evaluate("!document.getElementById('moderar').hidden"):
                falhas.append("APAGAR A MINHA MENSAGEM não abriu a confirmação do desktop")
            pg.evaluate("document.getElementById('moderar').hidden = true")
        else:
            pg.keyboard.press("Escape")
        if folha.is_visible():
            falhas.append(f"a folha da mensagem {nome} não fechou")

    # O + abre a folha ANEXAR; as duas escolhas pedem o arquivo pelo caminho do
    # desktop, e quem abre o seletor do navegador é a ponte da F4.
    pg.evaluate("window.__SEELE_HISTORICO.length = 0")
    if not tocar(pg, ".cel-anexar"):
        falhas.append("não há + à vista no compositor")
    elif not pg.locator("#cel-folha-anexar").is_visible():
        falhas.append("o + não abriu a folha ANEXAR")
    else:
        escolhas = pg.evaluate("[...document.querySelectorAll('#cel-folha-anexar [data-escolha]')].map((b) => b.dataset.escolha)")
        if escolhas != ["midia", "arquivo"]:
            falhas.append(f"a folha ANEXAR oferece {escolhas}, e não FOTO OU VÍDEO e ARQUIVO")
        tocar(pg, "#cel-folha-anexar [data-escolha='arquivo']")
        pg.wait_for_timeout(200)
        if not feitas("escolher_arquivo"):
            falhas.append("ARQUIVO não pediu o arquivo pelo caminho do desktop (escolher_arquivo)")

    # A mensagem que falhou: a placa de alerta, com as duas saídas do desktop.
    pg.evaluate("""(() => {
        SEELE_RESPOSTAS.messages.push({ id: 6, channel: 1, author: 1, author_nickname: "rafa", at_seconds: 1756000700,
            body: "alguém tem o link do mapa?", own: true, edited: false, attachment: null,
            estado: { Recusada: "PermissionDenied" }, client_message_id: "c-1" });
        SEELE_QUADRO.messages_revision += 1;
    })()""")
    esperar_quadro(pg)
    placa = pg.evaluate("""(() => {
        const p = document.querySelector('#lista-mensagens [data-envio="falhou"]');
        if (!p) return null;
        const r = p.getBoundingClientRect();
        return { acoes: [...p.querySelectorAll('button[data-acao]')].map((b) => [b.dataset.acao, Math.round(b.getBoundingClientRect().height)]),
                 fundo: getComputedStyle(p).backgroundColor,
                 alerta: getComputedStyle(document.documentElement).getPropertyValue('--seele-vermelho-fraco').trim(),
                 dentro: r.left >= 0 && r.right <= innerWidth + 0.5 };
    })()""")
    if placa is None:
        falhas.append("a mensagem recusada não mostra a placa de alerta")
    else:
        if [a for a, _ in placa["acoes"]] != ["reenviar", "descartar"] or any(h < 44 for _, h in placa["acoes"]):
            falhas.append(f"a placa da mensagem recusada tem {placa['acoes']}, e não TENTAR DE NOVO e DESISTIR de 44")
        if not placa["dentro"]:
            falhas.append("a placa da mensagem recusada passa da tela")
    pg.locator("#lista-mensagens").evaluate("(l) => { l.scrollTop = l.scrollHeight; }")
    pg.wait_for_timeout(200)
    return falhas


def aba_pessoas(pg: Page) -> list[str]:
    """A aba PESSOAS (Tarefa 7): a lista do desktop, e a folha de cada pessoa."""
    falhas = []
    ir_para_aba(pg, "pessoas", [])
    pg.wait_for_timeout(200)
    linhas = pg.evaluate("""(() => [...document.querySelectorAll('#lista-roster li.pessoa')].map((li) => {
        const visivel = (e) => !!e && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().height > 0;
        return { nome: li.querySelector('.pessoa-nome')?.textContent ?? '', altura: Math.round(li.getBoundingClientRect().height),
                 palavra: visivel(li.querySelector('.pastilha')), volume: visivel(li.querySelector('input.volume')) };
    }))()""")
    if len(linhas) < 4:
        falhas.append(f"a aba PESSOAS mostra {len(linhas)} pessoas, e não 4")
    for l in linhas:
        if l["altura"] < 56:
            falhas.append(f"a linha de {l['nome']} tem {l['altura']} de altura, e não 56")
        # Uma linha por pessoa (0.19, `6445d953`/`352bed15`): o sinal por
        # pessoa (número e barra) saiu de propósito; o estado em palavra fica.
        if not l["palavra"]:
            falhas.append(f"a linha de {l['nome']} não diz o estado em palavra: {l}")
        if l["volume"]:
            falhas.append(f"o volume de {l['nome']} aparece na linha (ele mora na folha da pessoa)")

    def abrir(nome):
        if not tocar(pg, f"#lista-roster li.pessoa:has(.pessoa-nome:text-is('{nome}'))"):
            return None
        pg.wait_for_timeout(150)
        if not pg.locator("#cel-folha-pessoa").is_visible():
            return None
        return pg.evaluate("""(() => { const f = document.getElementById('cel-folha-pessoa');
            // A folha é a ficha da 0.19 (`fichaDaPessoa`): o número do
            // volume em `.ficha-volume-valor`, e o MODERAR do computador, que o
            // celular também tem desde a design-celular (f52807ed).
            const moderar = f.querySelector('button.ficha-moderar');
            return { volume: !!f.querySelector('input[type=range]'), rotulo: f.querySelector('.ficha-volume-valor')?.textContent ?? '',
                     moderar: !!moderar?.checkVisibility() && moderar.dataset.moderarPessoa !== undefined
                         && moderar.getBoundingClientRect().height >= 44,
                     moderacaoDoDesktop: !document.getElementById('moderar').hidden,
                     foco: f.contains(document.activeElement) }; })()""")

    folha = abrir("juli")
    if folha is None:
        falhas.append("o toque em juli não abriu a folha da pessoa")
    else:
        # Uma folha é um diálogo modal: o foco entra nela, e o leitor da tela lê
        # a folha, e não a página de trás (Tarefa 15, na árvore do WebKit).
        if not folha["foco"]:
            falhas.append("a folha de juli abriu e o foco ficou na página de trás")
        if not folha["volume"] or "100%" not in folha["rotulo"]:
            falhas.append(f"a folha de juli não mostra o volume com o número: {folha}")
        if not folha["moderar"]:
            falhas.append("com may_kick, a folha de juli não tem o MODERAR à vista, com 44")
        if folha["moderacaoDoDesktop"]:
            falhas.append("o toque abriu também a moderação do desktop")
        pg.evaluate("window.__SEELE_HISTORICO.length = 0")
        pg.evaluate("""(() => { const v = document.querySelector('#cel-folha-pessoa input[type=range]');
            v.value = '150'; v.dispatchEvent(new Event('input', { bubbles: true })); })()""")
        pg.wait_for_timeout(200)
        # O deslizante da linha saiu (o volume mora na ficha, 0.19): o que se
        # confere é o comando que chega ao áudio.
        volumes = pg.evaluate("window.__SEELE_HISTORICO.filter(([c]) => c === 'set_volume').map(([, a]) => a)")
        rotulo = pg.evaluate("document.querySelector('#cel-folha-pessoa .ficha-volume-valor')?.textContent ?? ''")
        if {"nickname": "juli", "percent": 150} not in volumes:
            falhas.append(f"o volume da folha não chegou ao áudio: set_volume {volumes}")
        if "150%" not in rotulo:
            falhas.append(f"o número do volume não acompanhou: {rotulo!r}")
        pg.keyboard.press("Escape")

    propria = abrir("rafa (você)")
    if propria is None:
        falhas.append("o toque em rafa não abriu a folha")
    elif propria["volume"] or propria["moderar"]:
        falhas.append(f"a folha de quem usa o aparelho tem volume ou moderar: {propria}")
    elif not propria["foco"]:
        falhas.append("a folha de rafa abriu e o foco ficou na página de trás")
    pg.keyboard.press("Escape")

    pg.evaluate("SEELE_QUADRO.may_kick = SEELE_QUADRO.may_ban = SEELE_QUADRO.may_move_person = false")
    esperar_quadro(pg)
    sem = abrir("vitor")
    if sem is None:
        falhas.append("o toque em vitor não abriu a folha")
    elif sem["moderar"]:
        falhas.append("sem nenhuma permissão de moderar, a folha ainda fala em moderar")
    pg.keyboard.press("Escape")
    pg.wait_for_timeout(150)
    return falhas


def chamada(pg: Page) -> list[str]:
    """A CHAMADA (Tarefa 8): por cima da sessão, com a faixa no mesmo lugar.

    O duble ganha duas transmissões na sala, e a de juli assistida. Termina
    com a CHAMADA aberta, que é o que a foto e as medidas leem.
    """
    falhas = []
    pg.evaluate("""(() => {
        SEELE_QUADRO.transmissoes = [
            { tela: 1, de: 2, e_minha: false, assistida: true, espectadores: 2 },
            { tela: 2, de: 3, e_minha: false, assistida: false, espectadores: 1 }];
        SEELE_QUADRO.tela = { tela: 1, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null };
    })()""")
    esperar_quadro(pg)
    caixa = "(s) => { const e = document.querySelector(s); if (!e || e.closest('[hidden]') || getComputedStyle(e).display === 'none') return null; const r = e.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)]; }"
    mudo_antes = pg.evaluate(caixa, "#voz-mudo")
    abas_antes = pg.evaluate(caixa, ".cel-abas")

    if not tocar(pg, "#voz .voz-sala"):
        return ["não há como abrir a CHAMADA pela faixa"]
    esperar_quadro(pg)
    visto = pg.evaluate("""(caixa) => {
        const c = new Function('s', 'return (' + caixa + ')(s)');
        return { aberta: document.getElementById('tela-sessao').hasAttribute('data-chamada'),
                 vista: c('#vista-chamada'), topo: c('.cel-topo'), voz: c('#voz'), mudo: c('#voz-mudo'),
                 abas: c('.cel-abas'), telemetria: c('.cel-telemetria'),
                 palavras: [...document.querySelectorAll('.cel-telemetria .rotulo')].map((r) => r.textContent),
                 sala: document.querySelector('#voz .voz-sala')?.textContent ?? '' };
    }""", caixa)
    if not visto["aberta"] or not visto["vista"]:
        falhas.append("o toque na faixa não abriu a CHAMADA")
    else:
        v, t, z = visto["vista"], visto["topo"], visto["voz"]
        largura = pg.evaluate("innerWidth")
        if v[2] < largura - 1 or abs(v[1] - (t[1] + t[3])) > 1 or abs(v[1] + v[3] - z[1]) > 1:
            falhas.append(f"a CHAMADA não cobre a sessão entre o topo e a faixa: {v}, topo {t}, faixa {z}")
    # **A fileira da telemetria saiu na 0.18** (`5dfe9c59`, de propósito: a
    # sessão do celular não tem mais o rodapé dela). As abas saem, e a faixa
    # desce ao pé, acima da barra de gestos (que as medidas do aparelho
    # conferem). **A barra «Sua chamada»** (2.0.7, marco 3): aberta, ela dá
    # lugar à grade dos controles do protótipo, e o MUDO, o SOM e o SAIR
    # ficam à vista nela, com 44 ou mais.
    controles = pg.evaluate("""(() => ['voz-mudo', 'voz-surdo', 'voz-sair'].map((id) => { const e = document.getElementById(id);
        const r = e?.getBoundingClientRect(); return !!e && e.checkVisibility() && r.width >= 44 && r.height >= 44; }))()""")
    if mudo_antes is None or controles != [True, True, True]:
        falhas.append(f"o MUDO, o SOM e o SAIR não ficam à vista, com 44, na CHAMADA aberta: antes {mudo_antes}, agora {controles}")
    if visto["abas"] is not None:
        falhas.append(f"com a CHAMADA aberta, as abas continuam à vista: {visto['abas']}")
    z = visto["voz"]
    if z is None or (abas_antes and z[1] + z[3] > abas_antes[1] + abas_antes[3]):
        falhas.append(f"a faixa desceu além do pé das abas: faixa {z}, abas {abas_antes}")
    recolher = pg.evaluate("(() => { const b = document.getElementById('cel-chamada-recolher'); return b && b.checkVisibility() && b.getBoundingClientRect().height >= 44 ? b.textContent.trim() : null; })()")
    if recolher != "Recolher":
        falhas.append(f"na CHAMADA, o alto não diz «Recolher» num alvo de 44: {recolher!r}")

    # **Cada tela é um quadro da grade** (protótipo aprovado da 2.0; pedido do
    # dono em 03/12/2026): com duas transmissões e uma na imagem, a outra é um
    # quadro com o nome de quem compartilha e o VER TELA. **Na 2.0.7 (fatia E)**
    # a grade tem três colunas, como o protótipo (`renderTela`): a outra tela é
    # um ladrilho de uma coluna em «Trocar de tela». A
    # fileira de escolha continua no DOM (é ela que volta quando não se vê
    # nenhuma, com o PARAR DE VER), mas some enquanto há imagem.
    palco = pg.evaluate("""(() => {
        const alto = (e) => e && !e.closest('[hidden]') ? Math.round(e.getBoundingClientRect().height) : null;
        const outra = document.querySelector('#chamada-grade > .chamada-quadro-outra');
        return { escolha: [...document.querySelectorAll('#palco-escolha button')].map((b) => [b.textContent.trim(), alto(b)]),
                 outra: outra ? [outra.querySelector('.chamada-quadro-rotulo').textContent.trim(), alto(outra.querySelector('.chamada-quadro-acao')),
                                 Math.round(outra.getBoundingClientRect().width),
                                 Math.round((document.getElementById('palco-quadro').getBoundingClientRect().width - 2 * parseFloat(getComputedStyle(document.getElementById('chamada-grade')).columnGap)) / 3)] : null,
                 quem: document.getElementById('palco-quem').textContent.trim(),
                 controles: ['#cel-som-da-tela', '#palco-parar-de-assistir'].map((s) => [s, alto(document.querySelector(s))]),
                 colunas: getComputedStyle(document.getElementById('chamada-grade')).gridTemplateColumns.split(' ').length };
    })()""")
    if len(palco["escolha"]) != 3 or "Parar de ver" not in palco["escolha"][-1][0]:
        falhas.append(f"com duas transmissões, a escolha mostra {palco['escolha']}")
    # Cada botão diz de quem é a tela, pelo nome dos presentes.
    rotulos = " ".join(texto for texto, _ in palco["escolha"])
    if "juli" not in rotulos or "vitor" not in rotulos or "—" in rotulos:
        falhas.append(f"a escolha não diz de quem é cada tela: {rotulos!r}")
    if any(alto for _, alto in palco["escolha"]):
        falhas.append(f"com uma tela na imagem, a fileira de escolha continua à vista: {palco['escolha']}")
    if palco["outra"] is None:
        falhas.append("com duas transmissões, a que não está na imagem não virou um quadro da grade")
    else:
        rotulo, alto, largura, do_palco = palco["outra"]
        if not any(nome in rotulo for nome in ("juli", "vitor")) or "—" in rotulo:
            falhas.append(f"o quadro da outra tela não diz de quem ela é: {rotulo!r}")
        if alto is None or alto < 44:
            falhas.append(f"o VER TELA do quadro da outra tela tem {alto} de altura, e não 44")
        if abs(largura - do_palco) > 1:
            falhas.append(f"o quadro da outra tela não tem a largura de uma coluna da grade: {largura} × {do_palco}")
    for seletor, alto in palco["controles"]:
        if alto is None or alto < 44:
            falhas.append(f"{seletor} no palco tem {alto} de altura, e não 44")
    # O SILENCIAR e o volume do palco (fatia E, o protótipo `somTela`) estão na
    # folha «Som da tela», aberta pelo botão do palco; lá, com 44 ou mais.
    if not tocar(pg, "#cel-som-da-tela"):
        falhas.append("não há «Som da tela» à vista no palco")
    else:
        pg.wait_for_timeout(150)
        na_folha = pg.evaluate("""['#cel-som-da-tela-silenciar', '#cel-som-da-tela-volume'].map((s) => { const e = document.querySelector(s);
            return [s, e && e.checkVisibility() ? Math.round(e.getBoundingClientRect().height) : null]; })""")
        for seletor, alto in na_folha:
            if alto is None or alto < 44:
                falhas.append(f"{seletor} na folha «Som da tela» tem {alto} de altura, e não 44")
        pg.keyboard.press("Escape")
        pg.wait_for_timeout(150)
    if palco["colunas"] != 3:
        falhas.append(f"a grade da CHAMADA tem {palco['colunas']} colunas, e não 3")

    if not tocar(pg, "#chamada-grade > li[data-pessoa='juli']"):
        falhas.append("não há cartão de juli à vista na grade")
    elif not pg.locator("#cel-folha-pessoa").is_visible():
        falhas.append("o toque no cartão de juli não abriu a folha dela")
    pg.keyboard.press("Escape")

    tocar(pg, "#cel-chamada-recolher")
    esperar_quadro(pg)
    fechada = pg.evaluate("[document.getElementById('vista-chamada').hidden, document.getElementById('tela-sessao').hasAttribute('data-chamada')]")
    if fechada != [True, False]:
        falhas.append(f"RECOLHER não fechou a CHAMADA: vista escondida {fechada[0]}, marca {fechada[1]}")
    tocar(pg, "#voz .voz-sala")
    esperar_quadro(pg)
    return falhas


def capa_na_chamada(pg: Page) -> list[str]:
    """A capa de uma pessoa no cartão dela na CHAMADA do celular (D-capa-1:
    animada também aqui, até o mesmo teto do desktop). O cartão é o do
    desktop (`pintarCartao` e o `vestirCapa` da F3); a casca só o põe em duas
    colunas. Confere que a capa veste o cartão inteiro e está entre as que
    animam, e que todo texto fica acima de 4,5:1 com o mesmo contraste contra
    uma capa branca, uma preta e uma da cor da tinta, medido através do véu da
    capa (o texto da 0.19 fica sobre ele, e não mais sobre uma placa opaca).

    O contraste não é o de sem capa, como a F3 exige no desktop: sem capa, o
    cartão do celular é do painel, falando ou calado; com capa, a placa de
    quem fala é a laranja do desktop (`--fundo-da-placa`). O nome cai de 5,71
    a 5,12 e SINAL de 5,52 a 4,94 (medido em 10/10), iguais aos do desktop
    com capa."""
    falhas = []
    juli = pg.evaluate("String(SEELE_QUADRO.voice_rooms.flatMap((s) => s.people).find((p) => p.nickname === 'juli')?.id)")
    if not tocar(pg, "#voz .voz-sala"):
        return ["não há como abrir a CHAMADA pela faixa"]
    esperar_quadro(pg)
    cartao = f"#chamada-grade .chamada-cartao[data-pessoa-da-capa='{juli}']"
    pg.evaluate("entrarNaGeracao(1)")
    pg.evaluate(MOD_DE_PE)
    pg.evaluate("""(alvo) => { const c = document.createElement('canvas'); c.width = 96; c.height = 32;
        const x = c.getContext('2d'); x.fillStyle = '#32e6a2'; x.fillRect(0, 0, 96, 32);
        SEELE_RESPOSTAS.ler_imagem_mod = { papel: 'imagem', bytes: 256, uri: c.toDataURL('image/jpeg') };
        return __pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'pessoa.capa', modo: 'substituir', alvo,
            conteudo: { doServidor: { canal: 1, campo: 'image', pedido: { transporte: 'volume', path: 'volume:juli' } } } } }); }""", juli)
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    vestido = pg.evaluate("""(s) => { const p = document.querySelector(s); const c = p?.querySelector(':scope > .capa-camada');
        const b = c?.getBoundingClientRect();
        return { vestido: p?.dataset.comCapa === 'sim', animada: p?.dataset.capaAnimada === 'sim',
                 imagem: c ? getComputedStyle(c).backgroundImage.startsWith('url(') : false,
                 cobre: !!b && b.width > 0 && Math.abs(b.width - p.clientWidth) < 1 && Math.abs(b.height - p.clientHeight) < 1 }; }""", cartao)
    if vestido != {"vestido": True, "animada": True, "imagem": True, "cobre": True}:
        falhas.append(f"a capa de juli não veste o cartão dela na CHAMADA, ou não está entre as que animam: {vestido}")
        return falhas
    medidas = {nome: pg.evaluate(CONTRASTE_EM, [cartao, cor]) or {} for nome, cor in CAPAS_DE_PROVA}
    for nome, medida in medidas.items():
        baixos = {k: v for k, v in medida.items() if v < 4.5}
        if baixos:
            falhas.append(f"sobre uma capa {nome}, texto do cartão abaixo de 4,5:1: {baixos}")
    # O cartão simples da 0.19 (`74732140`, `352bed15`) põe o nome sobre o véu
    # da capa, e não numa placa opaca: o contraste muda com a capa, de
    # propósito, e o que se exige é o piso sob a branca, a preta e a da tinta.
    return falhas


def palco_de_mods(pg: Page) -> list[str]:
    """O palco dos MODs na CHAMADA (`chamada.palco`, c7c64814 da F3): a vista
    alternativa à grade, que começa atrás. Um MOD o contribui pelo roteador;
    VER O PALCO aparece na barra da chamada, com 44 de alvo, e o traz à
    frente. O palco toma a CHAMADA do que vem antes dele (a barra, e o palco
    da transmissão, que é o aviso de quem compartilha e fica como no desktop)
    até a faixa, sem a grade, com
    o que o MOD desenhou à vista e recebendo o toque, e o MOD ouve o `lugar`
    com o tamanho do miolo. VER A GRADE, também com 44, devolve a grade sem
    desmontar o palco. Termina com o palco à frente, para a foto."""
    falhas = []
    # O `lugar` só vai a um MOD de uma geração de pé, e o duble não entra em
    # nenhuma (a mesma entrada da `bancada/palco-da-chamada.cjs` da F3).
    pg.evaluate("entrarNaGeracao(1)")
    pg.evaluate(MOD_DE_PE)
    pg.evaluate("""__pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'chamada.palco', modo: 'substituir',
        conteudo: [{ forma: 'texto', chave: 't', dentro: 'SONDA DO PALCO' }, { forma: 'botao', chave: 'b', dentro: 'APERTE' }] } })
        .then(() => (window.__entregues ?? []).filter((m) => m.tipo === 'resposta').at(-1))""")
    if not tocar(pg, "#voz .voz-sala"):
        return ["não há como abrir a CHAMADA pela faixa"]
    esperar_quadro(pg)
    alvo = """(s) => { const e = document.querySelector(s); if (!e || e.closest('[hidden]') || getComputedStyle(e).display === 'none') return null;
        const b = e.getBoundingClientRect(); const c = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
        return { altura: Math.round(b.height), noAlto: !!c && (e.contains(c) || c.contains(e)) }; }"""
    ver = pg.evaluate(alvo, "#palco-de-mods-ver-o-palco")
    if not ver or not ver["noAlto"] or ver["altura"] < 44:
        falhas.append(f"com um palco de MOD na sala, VER O PALCO não está ao alcance: {ver}")
        return falhas
    pg.evaluate("window.__entregues.length = 0")
    tocar(pg, "#palco-de-mods-ver-o-palco")
    pg.wait_for_timeout(400)
    visto = pg.evaluate("""() => {
        const r = (s) => { const e = document.querySelector(s); if (!e || e.closest('[hidden]') || getComputedStyle(e).display === 'none') return null;
            const b = e.getBoundingClientRect(); return [Math.round(b.top), Math.round(b.bottom), Math.round(b.width), Math.round(b.height)]; };
        const sonda = [...document.querySelectorAll('#palco-de-mods-miolo *')].find((e) => e.children.length === 0 && e.textContent.trim() === 'SONDA DO PALCO');
        const sb = sonda?.getBoundingClientRect();
        const noCentro = sb && document.elementFromPoint(sb.left + sb.width / 2, sb.top + sb.height / 2);
        const lugar = (window.__entregues ?? []).filter((m) => m.nome === 'lugar' && m.regiao === 'chamada.palco').at(-1);
        const miolo = document.getElementById('palco-de-mods-miolo');
        const antes = document.getElementById('palco-de-mods').previousElementSibling;
        let anterior = antes;
        while (anterior && (anterior.hidden || getComputedStyle(anterior).display === 'none')) anterior = anterior.previousElementSibling;
        return { palco: r('#palco-de-mods'), anterior: anterior ? [anterior.id || anterior.className, Math.round(anterior.getBoundingClientRect().bottom)] : null,
                 grade: r('#chamada-grade'), voz: r('#voz'),
                 vista: r('#vista-chamada'), miolo: [miolo.clientWidth, miolo.clientHeight],
                 sonda: !!noCentro && (sonda.contains(noCentro) || noCentro.contains(sonda)),
                 lugar: lugar ? [lugar.largura, lugar.altura] : null,
                 quem: document.getElementById('palco-de-mods-quem').textContent,
                 vaza: document.documentElement.scrollWidth > innerWidth }; }""")
    if not visto["palco"]:
        falhas.append("VER O PALCO não trouxe o palco à frente")
        return falhas
    if visto["grade"]:
        falhas.append(f"com o palco à frente, a grade continua à vista: {visto['grade']}")
    p, a, z, v = visto["palco"], visto["anterior"], visto["voz"], visto["vista"]
    if a and abs(p[0] - a[1]) > 1:
        falhas.append(f"o palco não começa logo abaixo de {a[0]}: palco {p}, {a[0]} termina em {a[1]}")
    if abs(p[1] - v[1]) > 1 or p[1] > z[0] + 1:
        falhas.append(f"o palco não vai até a faixa, ou passa dela: palco {p}, vista {v}, faixa {z}")
    if visto["miolo"][1] < 200:
        falhas.append(f"o miolo do palco tem {visto['miolo'][1]} de altura")
    if not visto["sonda"]:
        falhas.append("o que o MOD desenhou no palco não está à vista ou não recebe o toque")
    if visto["lugar"] != visto["miolo"]:
        falhas.append(f"o MOD ouviu o lugar {visto['lugar']}, e o miolo tem {visto['miolo']}")
    if "teste/bancada" not in visto["quem"]:
        falhas.append(f"a barra do palco não diz de quem ele é: «{visto['quem']}»")
    if visto["vaza"]:
        falhas.append("com o palco à frente, a página rola de lado")
    grade = pg.evaluate(alvo, "#palco-de-mods-ver-a-grade")
    if not grade or not grade["noAlto"] or grade["altura"] < 44:
        falhas.append(f"VER A GRADE não está ao alcance: {grade}")
    else:
        tocar(pg, "#palco-de-mods-ver-a-grade")
        pg.wait_for_timeout(400)
        depois = pg.evaluate("""() => ({ palco: !document.getElementById('palco-de-mods').hidden,
            montado: document.getElementById('palco-de-mods-miolo').childElementCount > 0,
            grade: getComputedStyle(document.getElementById('chamada-grade')).display !== 'none',
            volta: !document.getElementById('palco-de-mods-ver-o-palco').hidden })""")
        if depois != {"palco": False, "montado": True, "grade": True, "volta": True}:
            falhas.append(f"VER A GRADE não devolveu a grade com o palco montado e a volta à vista: {depois}")
        tocar(pg, "#palco-de-mods-ver-o-palco")
        pg.wait_for_timeout(300)
    return falhas


def ajustes_medida(pg: Page) -> list[str]:
    """A medida da Tarefa 9: as seções de `#tela-server` viram páginas da aba
    AJUSTES só com o CSS e o celular-ajustes.js, sem mudar o tela-server.js?"""
    falhas = []
    if not ir_para_aba(pg, "ajustes", falhas):
        return falhas
    pg.wait_for_timeout(500)
    caixa = """(s) => { const e = document.querySelector(s); if (!e || e.closest('[hidden]') || getComputedStyle(e).display === 'none') return null;
        const r = e.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.bottom)]; }"""
    camada, topo, faixa = (pg.evaluate(caixa, s) for s in ("#tela-server", ".cel-topo", "#voz"))
    largura = pg.evaluate("innerWidth")
    if camada is None:
        return falhas + ["tocar AJUSTES não abriu a tela de configurações"]
    if camada[2] < largura - 1 or abs(camada[1] - topo[3]) > 1 or abs(camada[3] - faixa[1]) > 1:
        falhas.append(f"a tela de AJUSTES não fica entre o topo e a faixa: {camada}, topo {topo}, faixa {faixa}")
    if pg.evaluate("getComputedStyle(document.getElementById('tela-server'), '::before').display") != "none":
        falhas.append("a tela de AJUSTES ainda tem o véu de camada")
    lista = pg.evaluate(caixa, "#tela-server .server-coluna"), pg.evaluate(caixa, "#tela-server .server-corpo")
    if lista[0] is None or lista[1] is not None:
        falhas.append(f"a primeira página não é a lista de seções: coluna {lista[0]}, corpo {lista[1]}")
    if not exigir_toque(pg, "#secao-audio", falhas):
        return falhas
    pg.wait_for_timeout(300)
    secao = pg.evaluate("""(() => ({
        coluna: getComputedStyle(document.querySelector('#tela-server .server-coluna')).display,
        corpo: getComputedStyle(document.querySelector('#tela-server .server-corpo')).display,
        paineis: [...document.querySelectorAll('#tela-server .server-painel > [id^="painel-"]')].filter((p) => !p.hidden).map((p) => p.id),
        voltar: !!document.querySelector('#tela-server .cel-ajustes-voltar')?.offsetParent }))()""")
    if secao["coluna"] != "none" or secao["corpo"] == "none" or secao["paineis"] != ["painel-audio"] or not secao["voltar"]:
        falhas.append(f"a seção ÁUDIO não abriu sozinha, numa coluna, com «‹ AJUSTES»: {secao}")
    # A faixa de contexto diz como o microfone abre (CASCA.fraseDoModo): no
    # celular, o botão que se segura, e não a tecla que ele não tem. Achado na
    # foto do Safari: «microfone abre enquanto segura ESPAÇO».
    pg.wait_for_timeout(600)
    contexto = pg.evaluate("document.getElementById('server-contexto').textContent")
    if "Segure" not in contexto or "Espaço" in contexto:
        falhas.append(f"a faixa de contexto de ÁUDIO diz «{contexto}», e não o SEGURE")
    exigir_toque(pg, "#tela-server .cel-ajustes-voltar", falhas)
    if pg.evaluate("document.getElementById('tela-server').getAttribute('data-cel-pagina')") != "lista":
        falhas.append("«‹ AJUSTES» não voltou à lista")
    if not exigir_toque(pg, "#voz-mudo", falhas):
        falhas.append("com AJUSTES aberto, o MUDO não está ao alcance")
    ir_para_aba(pg, "conversa", falhas)
    pg.wait_for_timeout(300)
    if not pg.evaluate("document.getElementById('tela-server').hidden"):
        falhas.append("sair da aba AJUSTES não fechou a tela de configurações")
    ir_para_aba(pg, "ajustes", falhas)
    pg.wait_for_timeout(500)
    return falhas


# CONEXÃO saiu na 0.18 (`5dfe9c59`, com a telemetria da CHAMADA), e CARGOS E
# PERMISSÕES entrou (a camada da 0.17, E6, que a 0.18 pôs na lista).
# Aparência e Identidade vêm do índice do desktop, em frase normal desde a
# Interface 2.0; as outras são do celular (`FRASES_DO_CELULAR`).
# A ordem do Ramal no celular com as opções adicionais do navegador.
ORDEM_DE_AJUSTES = ["Conta", "Seu perfil neste aparelho", "Áudio", "Aparência", "Avisos",
                    "Este servidor", "Quem pode o quê", "Jogos e ferramentas (mods)", "Este aparelho",
                    "O que o celular não faz", "Adicionar à tela inicial", "Versão para computador",
                    "Sobre", "Sair do servidor"]


def menu_do_servidor(pg: Page) -> list[str]:
    """O menu do nome do servidor (Interface 2.0, `menu-servidor.js`) no celular.

    No desktop ele abre a porta do servidor das configurações; aqui as duas
    portas são a aba AJUSTES, e o menu leva a ela, com a lista inteira, em vez
    de abrir a camada solta por cima da aba SERVIDOR. Sem permissão para mudar o
    servidor, ele oferece só o que se pode usar.

    **2.0.7, fatia C (Leif, 12/12):** o ⌄ do alto saiu; o caminho é um só, a
    ferramenta «Servidor» sob o nome, com a folha que tem os itens do menu, a
    mesma regra de quem vê cada um e o mesmo fazer. Nenhum item some: a folha
    tem todos os que `ITENS_DO_MENU_DO_SERVIDOR` mostra.
    """
    falhas = []
    # O duble permite tudo; sem a permissão de mudar o servidor, primeiro.
    pg.evaluate("SEELE_QUADRO.may_customise_server = false")
    if not ir_para_aba(pg, "servidor", falhas):
        return falhas
    esperar_quadro(pg)
    ler_menu = """(() => {
        const visivel = (e) => !!e && !e.closest('[hidden]') && e.getBoundingClientRect().height > 0;
        const folha = document.getElementById('cel-lugar-folha');
        return {
            seta: visivel(document.getElementById('menu-servidor-abrir')),
            botao: visivel(document.getElementById('cel-ferramenta-servidor')),
            menu: visivel(folha) && folha.dataset.lugar === 'servidor',
            itens: [...document.querySelectorAll('.cel-lugar-corpo[data-lugar="servidor"] [data-item^="menu-servidor-"]')].filter(visivel).map((b) => b.dataset.item),
            regra: ITENS_DO_MENU_DO_SERVIDOR.filter((i) => i.mostra()).map((i) => i.id),
        };
    })()"""
    pg.click("#cel-ferramenta-servidor")
    visto = pg.evaluate(ler_menu)
    if visto["seta"]:
        falhas.append("o ⌄ do menu antigo continua à vista no alto do servidor")
    if not visto["botao"] or not visto["menu"]:
        falhas.append(f"a ferramenta «Servidor» não abre a folha do servidor: {visto}")
    if "menu-servidor-configuracoes" in visto["itens"] or "menu-servidor-sair" not in visto["itens"]:
        falhas.append(f"sem permissão, a folha oferece {visto['itens']}")
    if visto["itens"] != visto["regra"]:
        falhas.append(f"a folha não tem os itens do menu: {visto['itens']}, e o menu mostraria {visto['regra']}")
    pg.keyboard.press("Escape")
    # Com permissão para mudar o nome e a imagem.
    pg.evaluate("SEELE_QUADRO.may_customise_server = true")
    esperar_quadro(pg)
    pg.click("#cel-ferramenta-servidor")
    visto = pg.evaluate(ler_menu)
    if "menu-servidor-configuracoes" not in visto["itens"]:
        falhas.append(f"com permissão, falta «Configurações do servidor»: {visto['itens']}")
        return falhas
    if visto["itens"] != visto["regra"]:
        falhas.append(f"com permissão, a folha não tem os itens do menu: {visto['itens']}, e o menu mostraria {visto['regra']}")
    pg.click('.cel-lugar-corpo[data-lugar="servidor"] [data-item="menu-servidor-configuracoes"]')
    pg.wait_for_timeout(500)
    depois = pg.evaluate("""(() => {
        const visivel = (e) => !!e && !e.closest('[hidden]') && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().height > 0;
        const camada = document.getElementById('tela-server');
        const coluna = camada.querySelector('.server-coluna');
        return {
            aba: document.getElementById('tela-sessao').dataset.aba,
            aberta: visivel(camada),
            porta: camada.dataset.porta,
            pagina: camada.getAttribute('data-cel-pagina'),
            itens: [...coluna.querySelectorAll('button')].filter(visivel)
                .filter((b) => !b.closest('.cel-perfil')).map((b) => (b.querySelector('.server-secao-nome') ?? b).textContent.trim()),
        };
    })()""")
    if depois["aba"] != "ajustes" or not depois["aberta"] or depois["pagina"] != "lista":
        falhas.append(f"«Configurações do servidor» não leva à aba AJUSTES: {depois}")
    if depois["porta"] != "tudo" or depois["itens"] != ORDEM_DE_AJUSTES:
        falhas.append(f"a aba AJUSTES perdeu seções pelo menu: {depois['itens']} (porta {depois['porta']})")
    # O canal numa linha só (2.0.2): na CONVERSA, o `#`, o nome do canal e a
    # lupa na mesma altura, sem o servidor acima (a aba CANAIS já o diz).
    if ir_para_aba(pg, "conversa", falhas):
        cabeca = pg.evaluate("""(() => {
            const barra = document.querySelector('#vista-conversa .linha-barra');
            const meio = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; };
            const cerquilha = barra.querySelector('.linha-barra-cerquilha');
            const nome = document.getElementById('linha-nome');
            const lupa = document.getElementById('botao-buscar');
            return { servidor: barra.textContent.includes('TÓQUIO-3') || !!document.getElementById('linha-servidor'),
                     desalinho: Math.max(Math.abs(meio(nome) - meio(cerquilha)), Math.abs(meio(lupa) - meio(cerquilha))) };
        })()""")
        if cabeca["servidor"] or cabeca["desalinho"] > 3:
            falhas.append(f"a CONVERSA não mostra o canal numa linha só, sem o servidor: {cabeca}")
    return falhas


def aba_ajustes(pg: Page) -> list[str]:
    """A aba AJUSTES (Tarefa 9): SEU PERFIL, as seções na ordem do spec,
    o que o celular não faz, e as ações que o desktop já tem."""
    falhas = []
    if not ir_para_aba(pg, "ajustes", falhas):
        return falhas
    pg.wait_for_timeout(500)
    lista = pg.evaluate("""(() => {
        const visivel = (e) => !!e && !e.closest('[hidden]') && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().height > 0;
        const coluna = document.querySelector('#tela-server .server-coluna');
        const perfil = coluna.querySelector('.cel-perfil');
        const itens = [...coluna.querySelectorAll('button')].filter(visivel)
            .filter((b) => !b.closest('.cel-perfil')).map((b) => (b.querySelector('.server-secao-nome') ?? b).textContent.trim());
        const primeiro = [...coluna.querySelectorAll('*')].find(visivel);
        return { perfil: visivel(perfil) ? perfil.textContent : null, perfilNoAlto: !!perfil && perfil.contains(primeiro) || primeiro === perfil, itens };
    })()""")
    if not lista["perfil"] or "rafa" not in lista["perfil"] or not lista["perfilNoAlto"]:
        falhas.append(f"SEU PERFIL não está no alto de AJUSTES: {lista['perfil']!r}")
    if lista["itens"] != ORDEM_DE_AJUSTES:
        falhas.append(f"AJUSTES mostra {lista['itens']}, e não {ORDEM_DE_AJUSTES}")

    def abrir(id_):
        ok = exigir_toque(pg, f"#tela-server #{id_}", falhas)
        pg.wait_for_timeout(250)
        return ok

    def voltar():
        exigir_toque(pg, "#tela-server .cel-ajustes-voltar", falhas)

    if abrir("cel-secao-avisos"):
        for id_ in ("alertas-ligado", "alertas-volume", "notificacoes-ligadas"):
            if not pg.locator(f"#cel-painel-avisos #{id_}").is_visible():
                falhas.append(f"AVISOS não mostra {id_}")
        voltar()

    if abrir("cel-secao-fora"):
        fora = pg.evaluate("""(() => [...document.querySelectorAll('#cel-painel-fora .cel-fora-grupo')].map((g) => ({
            grupo: g.querySelector('.rotulo').textContent, itens: g.querySelectorAll('li').length,
            link: g.querySelector('a.cel-baixar')?.href ?? null })))()""")
        # Regra do dono (f52807ed): o celular só não hospeda; no navegador,
        # também não mostra a tela.
        if [g["grupo"] for g in fora] != ["No computador", "Neste celular"] or [g["itens"] for g in fora] != [1, 1]:
            falhas.append(f"O QUE O CELULAR NÃO FAZ mostra {fora}")
        elif fora[0]["link"] != "https://get.seele.sh/#baixar":
            falhas.append(f"HOSPEDAR UM SERVIDOR não leva a quem baixa o app: {fora[0]['link']}")
        voltar()

    # Você › Ajustes de novo volta à raiz (o toque de novo na aba AJUSTES, que
    # saiu com as abas de baixo: 2.0.7, fatia B).
    if abrir("secao-aparencia"):
        exigir_toque(pg, "#cel-lugar-voce", falhas)
        pg.wait_for_timeout(150)
        exigir_toque(pg, "#cel-lugar-folha [data-linha='ajustes']", falhas)
        pg.wait_for_timeout(150)
        if pg.evaluate("document.getElementById('tela-server').getAttribute('data-cel-pagina')") != "lista":
            falhas.append("Você › Ajustes de novo não voltou à raiz")

    if abrir("secao-audio"):
        modos = pg.evaluate("[...document.querySelectorAll('#painel-audio .server-modo')].filter((b) => getComputedStyle(b).display !== 'none').map((b) => [b.dataset.modo, b.querySelector('.server-modo-nome').textContent])")
        # «VOZ» virou «Ao falar» na pele da 0.19 (`49758837`, o canvas), e
        # «Liga sozinho quando você fala» na design-celular (fc88f254).
        if modos != [["PushToTalk", "Segurar para falar"], ["VoiceActivated", "Liga sozinho quando você fala"]]:
            falhas.append(f"o modo de voz em ÁUDIO mostra {modos}, e não Segurar para falar e Liga sozinho quando você fala")
        pg.evaluate("window.__SEELE_HISTORICO.length = 0")
        exigir_toque(pg, "#server-modo-tecla", falhas)
        pg.wait_for_timeout(300)
        modo = pg.evaluate("window.__SEELE_HISTORICO.filter(([c]) => c === 'set_voice_mode').map(([, a]) => a)")
        if {"mode": "PushToTalk"} not in modo:
            falhas.append(f"Segurar para falar mandou {modo}, e não set_voice_mode PushToTalk")
        voltar()

    if exigir_toque(pg, "#tela-server .cel-perfil-editar", falhas):
        pg.wait_for_timeout(300)
        if not pg.evaluate("!document.getElementById('perfil').hidden"):
            falhas.append("EDITAR PERFIL não abriu o perfil")
        pg.evaluate("fecharPerfil()")
        pg.wait_for_timeout(200)

    pg.evaluate("window.__SEELE_HISTORICO.length = 0")
    if exigir_toque(pg, "#tela-server .cel-sair-do-servidor", falhas):
        pg.wait_for_timeout(500)
        if not pg.evaluate("window.__SEELE_HISTORICO.some(([c]) => c === 'disconnect')"):
            falhas.append("SAIR DO SERVIDOR não saiu do servidor")
    return falhas


# O que não cresce com o texto do sistema de propósito, e por quê. Todo o resto
# cresce: o caso `texto-maior` reprova o texto à vista que ficar no tamanho. Os
# mesmos de `NO_TAMANHO_DO_DESKTOP`, em `tests/celular.rs`, cujo gêmeo no
# `celular-texto.css` repete o tamanho, mais os tetos escritos à mão.
TEXTO_COM_TETO = {
    ".cel-abas": "as abas têm teto de 13 px, como a barra de abas do iOS (spec, §5)",
    # O avatar da lista de PESSOAS entrou em 12/11/2026: na caixa de 44 px dele,
    # a 2, o «DA» passava da caixa no Chromium do Linux (46 > 44). O teto é o do
    # `celular-sessao.css`, escrito à mão, de 17 a 22 px.
    ".trilha-item, .trilha-mais, .mensagem-avatar, .chamada-avatar, #lista-roster .pessoa-avatar":
        "as iniciais numa caixa de tamanho fixo são marcas, e não texto de ler",
    # O retrato de SEU PERFIL e o avatar da folha: o teto é o do
    # `celular-sessao.css` e do `celular-folhas.css`, de 22 a 26 e a 28 px, e o
    # `INICIAIS_NA_CAIXA` mede que a letra cabe.
    ".cel-perfil-retrato, .cel-folha-avatar":
        "as iniciais de SEU PERFIL e da folha, na caixa de 52 e de 56 px",
    # A gaveta da aba CANAIS (Interface 2.0, protótipo aprovado): a sigla do
    # servidor na marca de 37 px do cabeçalho, com o teto escrito à mão no
    # `celular-sessao.css`, e a inicial de quem está numa sala, na caixa de
    # 21 px; o nome ao lado dela cresce com o texto do sistema.
    ".canais-servidor-marca, .cel-mini-avatar":
        "a sigla do servidor e a inicial de quem está na sala, em caixas de 37 e de 21 px",
    ".barra, .sync-marca, .chamada-cartao-barra, .chamada-cartao-marca":
        "a barra do sinal é desenho; o número e a palavra ao lado crescem",
}

TAMANHOS_DO_TEXTO = """(seletorDoTeto) => {
    const raiz = document.documentElement;
    const visivel = (e) => { for (let n = e; n; n = n.parentElement) { const s = getComputedStyle(n);
        if (n.hidden || s.display === 'none' || s.visibility === 'hidden') return false; } return e.getBoundingClientRect().width > 0; };
    const nos = [...document.querySelectorAll('#tela-sessao *, #tela-server *')].filter((e) =>
        ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())
         || (/^(INPUT|TEXTAREA)$/.test(e.tagName) && e.type !== 'range'))
        && !e.closest(seletorDoTeto) && visivel(e));
    const antes = raiz.style.getPropertyValue('--cel-escala');
    // A leitura depois de um recálculo inteiro (o `offsetHeight` da raiz força
    // estilo e layout), e não só o do nó: medido em 10/10, uma rodada a cada
    // dez da bancada inteira, nós que já viam `--cel-escala` 2 devolviam o
    // tamanho de antes numa leitura logo depois da troca.
    const ler = () => { void raiz.offsetHeight; return nos.map((e) => parseFloat(getComputedStyle(e).fontSize)); };
    raiz.style.setProperty('--cel-escala', '1');
    const a1 = ler();
    raiz.style.setProperty('--cel-escala', '2');
    const a2 = ler();
    // Para quando um nó não cresce, o porquê vem junto, inclusive o tamanho
    // relido depois: se ele mudar, era a leitura, e não a página.
    const primeiro = nos.find((e, i) => a2[i] < a1[i] * 1.3);
    const porque = primeiro ? {
        relido: parseFloat(getComputedStyle(primeiro).fontSize),
        escalaNoNo: getComputedStyle(primeiro).getPropertyValue('--cel-escala').trim(),
        escalaNaRaiz: raiz.style.getPropertyValue('--cel-escala'),
        // Se a folha está carregada, e não só se o `<link>` está ligado: um
        // `<link>` religado diz «ligado» enquanto a folha ainda recarrega.
        folha: ((l) => !l ? 'ausente' : !l.sheet ? 'sem folha (recarregando)' : l.sheet.disabled ? 'desligada' : 'carregada')(document.querySelector('link[href="celular-texto.css"]')),
        adotadas: document.adoptedStyleSheets.length,
    } : null;
    if (antes) raiz.style.setProperty('--cel-escala', antes); else raiz.style.removeProperty('--cel-escala');
    const parados = {};
    nos.forEach((e, i) => {
        if (a2[i] >= a1[i] * 1.3) return;
        const nome = e.id ? '#' + e.id : e.tagName.toLowerCase() + [...e.classList].map((c) => '.' + c).join('');
        parados[nome] = `${a1[i]} → ${a2[i]} px, «${(e.textContent || e.placeholder || '').trim().slice(0, 20)}»`;
    });
    return { nos: nos.length, parados, porque };
}"""


# As iniciais de SEU PERFIL e da folha cabem na caixa delas, com o texto do
# sistema a 2. A caixa é fixa (52 e 56 px) e a letra crescia sem teto: a 2, o
# «R» de 44 px media 54 px de alto na caixa de 52, e duas letras 58,9 px de
# largo na de 56 (medido a 390, 360 e 1280). O `transborda` do `MEDIR` não vê:
# a caixa é uma grade que centra, e o que sobra sai pelos dois lados.
#
# Nenhum script cria hoje o `.cel-folha-avatar` (só a regra existe); a medida
# põe um, com duas letras, ao lado do retrato, e o tira.
INICIAIS_NA_CAIXA = """() => {
    const retrato = document.querySelector('.cel-perfil-retrato');
    if (!retrato || !retrato.checkVisibility()) return ['o retrato de SEU PERFIL não está à vista'];
    const daFolha = document.createElement('span');
    daFolha.className = 'cel-folha-avatar';
    daFolha.textContent = 'RA';
    retrato.parentElement.append(daFolha);
    const medir = (nome, e) => {
        const caixa = e.getBoundingClientRect();
        const faixa = document.createRange();
        faixa.selectNodeContents(e);
        const tinta = faixa.getBoundingClientRect();
        if (!tinta.width) return [`${nome}: sem letra, e a medida não mediu nada`];
        return tinta.width <= caixa.width + 0.5 && tinta.height <= caixa.height + 0.5 ? []
            : [`${nome}: a letra de ${getComputedStyle(e).fontSize} mede ${tinta.width.toFixed(1)} × ${tinta.height.toFixed(1)} px`
               + ` na caixa de ${caixa.width} × ${caixa.height} px`];
    };
    const vistos = [...medir('.cel-perfil-retrato', retrato), ...medir('.cel-folha-avatar', daFolha)];
    daFolha.remove();
    return vistos;
}"""

# A 1, o celular-texto.css não muda nada além do piso: com ele ligado e
# desligado, todo nó da página tem o mesmo tamanho de letra, ou 12 px onde o
# desktop tinha menos (o piso do celular, design-celular D29). O arquivo só
# declara tamanho de letra, então o mesmo tamanho em todo nó é o mesmo pixel.
A_UM_IGUAL = """() => {
    const folha = document.querySelector('link[href="celular-texto.css"]');
    if (!folha?.sheet) return ['a página não carrega o celular-texto.css'];
    const nos = [...document.querySelectorAll('*')];
    const ligado = nos.map((e) => getComputedStyle(e).fontSize);
    // Pela folha do CSSOM, e não pelo `<link>`. Desligar o `<link>` descarrega
    // a folha, e religá-lo a recarrega depois, fora desta leitura (medido em
    // 10/10, no Chromium: o `sheet` fica `null` e o texto no tamanho do
    // desktop). Com a máquina ocupada, a medida seguinte a pegava ainda sem
    // regras, e o texto-maior reprovava «não cresce» por defeito da bancada.
    // A folha do CSSOM desliga e religa na hora, nos dois motores.
    folha.sheet.disabled = true;
    const desligado = nos.map((e) => getComputedStyle(e).fontSize);
    folha.sheet.disabled = false;
    const nome = (e) => e.id ? '#' + e.id : e.tagName.toLowerCase() + [...e.classList].map((c) => '.' + c).join('');
    const esperado = (px) => (parseFloat(px) > 0 && parseFloat(px) < 12 ? '12px' : px);
    return nos.flatMap((e, i) => ligado[i] === desligado[i] || ligado[i] === esperado(desligado[i]) ? [] : [`${nome(e)}: ${desligado[i]} sem ele, ${ligado[i]} com ele`]);
}"""


def texto_maior(pg: Page) -> list[str]:
    """O texto do sistema (Tarefa 15): a 2, todo texto à vista na sessão cresce,
    em cada aba, em cada seção de AJUSTES, na CHAMADA e nas folhas. O núcleo
    cresce até 1,4× e passa; o que tem teto está em `TEXTO_COM_TETO`.

    Achado no Safari do Simulador com o maior tamanho de acessibilidade: o
    campo de mensagem, o ENVIAR, os nomes das seções e a lista de PESSOAS
    ficavam no tamanho do desktop, ao lado de mensagens no dobro."""
    falhas = []
    teto = ", ".join(TEXTO_COM_TETO)

    def conferir(estado):
        pg.wait_for_timeout(200)
        for diferenca in pg.evaluate(A_UM_IGUAL)[:8]:
            falhas.append(f"{estado}: a 1, o celular-texto.css muda {diferenca}")
        visto = pg.evaluate(TAMANHOS_DO_TEXTO, teto)
        if visto["nos"] < 3:
            falhas.append(f"{estado}: só {visto['nos']} textos à vista, e o caso não mediu nada")
        for nome, medida in sorted(visto["parados"].items()):
            falhas.append(f"{estado}: {nome} não cresce ({medida})")
        if visto["parados"]:
            falhas.append(f"{estado}: o que o primeiro nó parado via: {visto['porque']}")
        # E cabe: a 2, nada rola de lado nem passa da caixa. Os casos a 150 %
        # não viam a cabeça de PESSOAS cortando o «VOZ» (medido no Safari).
        pg.evaluate("document.documentElement.style.setProperty('--cel-escala', '2')")
        pg.wait_for_timeout(100)
        m = pg.evaluate(MEDIR, [0, 0, "#tela-sessao, #tela-server"])
        iniciais = pg.evaluate(INICIAIS_NA_CAIXA) if estado == "a lista de AJUSTES" else []
        pg.evaluate("document.documentElement.style.removeProperty('--cel-escala')")
        if m["vaza"] or m["larguraDoDocumento"] > pg.evaluate("innerWidth"):
            falhas.append(f"{estado}: a 2, rola de lado: {m['vaza']} (documento com {m['larguraDoDocumento']} px)")
        for passa in iniciais:
            falhas.append(f"{estado}: a 2, as iniciais passam da caixa: {passa}")
        if m["transborda"]:
            falhas.append(f"{estado}: a 2, texto passa da caixa: {m['transborda']}")

    for aba in ("servidor", "conversa", "pessoas"):
        if ir_para_aba(pg, aba, falhas):
            conferir(f"a aba {aba.upper()}")
    if tocar(pg, "#lista-roster li.pessoa"):
        conferir("a folha da pessoa")
        pg.keyboard.press("Escape")
    if ir_para_aba(pg, "conversa", falhas) and tocar(pg, "#lista-mensagens li.mensagem .corpo"):
        conferir("a folha da mensagem")
        pg.keyboard.press("Escape")
    if ir_para_aba(pg, "ajustes", falhas):
        conferir("a lista de AJUSTES")
        for secao in ("secao-audio", "secao-aparencia", "secao-servidor", "secao-mods",
                      "secao-identidade", "cel-secao-fora", "cel-secao-casca"):
            if not pg.locator(f"#{secao}").is_visible():
                continue
            if exigir_toque(pg, f"#{secao}", falhas):
                conferir(f"a seção #{secao}")
                exigir_toque(pg, "#tela-server .cel-ajustes-voltar", falhas)
    ir_para_aba(pg, "servidor", falhas)
    if tocar(pg, "#voz .voz-sala"):
        esperar_quadro(pg)
        conferir("a CHAMADA")
    return falhas


def retrato_da_casca(onde: str) -> Callable[[Page], list[str]]:
    """O retrato que um MOD recebe diz onde a casca está (API 6, `lugar.onde`):
    `celular` com a casca do celular de pé, e `computador` na casca larga e no
    desktop. O `cascaDoRetrato` do base.js pergunta se o `CELULAR` existe, que só
    o celular-casca.js cria, e só com a marca dele; este caso prova que ele
    chega lá, chamando a função da página.

    A pedido da orquestradora, depois da oitava integração: o retrato lia a
    marca dentro de um arquivo do desktop, e nada provava a troca."""

    def levar(pg: Page) -> list[str]:
        visto = pg.evaluate("""(() => {
            if (typeof cascaDoRetrato !== 'function') return { erro: 'a página não tem o cascaDoRetrato' };
            const retrato = cascaDoRetrato();
            return { onde: retrato.onde, regioes: Array.isArray(retrato.regioes),
                     celular: typeof CELULAR === 'object' && CELULAR !== null,
                     marca: document.documentElement.getAttribute('data-casca') };
        })()""")
        if "erro" in visto:
            return [visto["erro"]]
        falhas = []
        if visto["onde"] != onde:
            falhas.append(f"com a marca {visto['marca']!r}, o retrato diz onde={visto['onde']!r}, e não {onde!r}"
                          f" (CELULAR {'existe' if visto['celular'] else 'não existe'})")
        if not visto["regioes"]:
            falhas.append("o retrato não traz a lista de regiões")
        return falhas

    return levar


# Um MOD da API 6 de pé, pelo caminho de verdade: a instância ativa em
# `modsCarregados`, e cada pedido pelo `atenderOMod`, o roteador que um MOD usa.
# O mesmo da `apps/seele-app/bancada/camadas.cjs` da F3.
MOD_DE_PE = """() => {
  const mod = { id: 'teste/bancada', hash: 'h6', api: 6 };
  const inst = new InstanciaDeMod(mod.id, mod.hash, geracaoDaSessao, {
    pedirEncerramento() {}, async encerrou() { return true; },
    entregar(m) { (window.__entregues ??= []).push(JSON.parse(JSON.stringify(m))); } });
  inst.estado = ESTADOS_DE_MOD.ativa;
  // Como o carregador faz (`base.js`): sem a API na instância, tudo o que
  // pergunta pelas capacidades dela (o `lugar` do palco, os eventos da tela)
  // a via sem nenhuma.
  inst.api = Number(mod.api) || 0;
  modsCarregados.set(mod.id, inst);
  let n = 0;
  window.__pedirAoProduto = (m) => atenderOMod(mod, inst, { ...m, n: ++n });
}"""

def modal_deixa_a_faixa(pg: Page, nome: str, seletor: str) -> list[str]:
    """Com um modal de MOD aberto (o diálogo, a página imersiva), a faixa e o
    caminho de AJUSTES continuam acordados: a pilha de inércia da F3 (682f39ba)
    pergunta ao `CELULAR.acordadosNoModal()`. O SEGURE fala e o Tab fica dentro
    da superfície; a barra «Sua chamada» abre num toque (2.0.7, marco 3), o SOM
    troca e o SAIR recebe o toque; o voltar do aparelho a recolhe; AJUSTES abre
    por Você › Ajustes (2.0.7, fatia B). O SAIR não é apertado: sair da sala
    tiraria a faixa das superfícies seguintes."""
    falhas = []
    estado = pg.evaluate("""() => ({ faixa: !document.querySelector('.voz-celular').closest('[inert]'),
        trilho: !document.getElementById('cel-trilho').closest('[inert]'),
        conversa: !!document.getElementById('lista-mensagens').closest('[inert]') })""")
    if not estado["faixa"] or not estado["trilho"]:
        falhas.append(f"com {nome} na tela, a faixa ou o trilho ficam inertes: {estado}")
    if not estado["conversa"]:
        falhas.append(f"com {nome} na tela, a conversa por trás não fica inerte")
    pg.evaluate("window.__SEELE_HISTORICO.length = 0")
    centro = pg.evaluate("(() => { const b = document.getElementById('voz-mudo').getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; })()")
    pg.mouse.move(*centro)
    pg.mouse.down()
    pg.wait_for_timeout(250)
    pg.mouse.up()
    pg.wait_for_timeout(150)
    if "set_talking" not in pg.evaluate("window.__SEELE_HISTORICO.map(([c]) => c)"):
        falhas.append(f"com {nome} na tela, segurar o SEGURE não fala")
    # O Tab, a partir de dentro: seis vezes, e o foco não sai da superfície.
    pg.evaluate("(s) => [...document.querySelectorAll(s)].at(-1)?.querySelector('button, [tabindex]')?.focus()", seletor)
    fora = []
    for _ in range(6):
        pg.keyboard.press("Tab")
        if not pg.evaluate("(s) => !![...document.querySelectorAll(s)].at(-1)?.contains(document.activeElement)", seletor):
            fora.append(pg.evaluate("document.activeElement?.id || document.activeElement?.className || document.activeElement?.tagName"))
    if fora:
        falhas.append(f"com {nome} na tela, o Tab sai da superfície: {fora}")
    # A barra recolhida abre num toque, e o SOM e o SAIR ficam nela, acordados.
    pg.evaluate("window.__SEELE_HISTORICO.length = 0")
    if not tocar(pg, "#voz .voz-sala"):
        falhas.append(f"com {nome} na tela, a barra «Sua chamada» não abre")
    pg.wait_for_timeout(200)
    sair = pg.evaluate("""() => { const b = document.getElementById('voz-sair').getBoundingClientRect();
        return !!document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2)?.closest('#voz-sair')
            && !document.getElementById('voz-sair').closest('[inert]'); }""")
    if not sair:
        falhas.append(f"com {nome} na tela, o SAIR da faixa não recebe o toque")
    tocar(pg, "#voz-surdo")
    pg.wait_for_timeout(150)
    tocar(pg, "#voz-surdo")
    pg.wait_for_timeout(150)
    feitos = pg.evaluate("window.__SEELE_HISTORICO.map(([c]) => c)")
    if feitos.count("set_total_isolation") < 2:
        falhas.append(f"com {nome} na tela, o SOM da faixa não troca: {feitos}")
    # O voltar do aparelho recolhe a chamada aberta (o «Recolher» dela mora na
    # vista da chamada, que o modal deixa inerte).
    pg.evaluate("history.back()")
    pg.wait_for_timeout(300)
    if pg.evaluate("document.getElementById('tela-sessao').hasAttribute('data-chamada')"):
        falhas.append(f"com {nome} na tela, o voltar do aparelho não recolhe a chamada aberta")
    # AJUSTES por Você › Ajustes: o trilho e a folha ficam acordados no modal.
    tocar(pg, "#cel-lugar-voce")
    pg.wait_for_timeout(200)
    tocar(pg, "#cel-lugar-folha [data-linha='ajustes']")
    pg.wait_for_timeout(300)
    if pg.evaluate("document.getElementById('tela-sessao').dataset.aba") != "ajustes":
        falhas.append(f"com {nome} na tela, AJUSTES não abre por Você › Ajustes")
    return falhas


SUPERFICIES_DE_MOD = [
    ("a página", {"id": "p", "tipo": "pagina", "titulo": "PÁGINA DE TESTE"}, ".pagina-de-mod"),
    ("a página imersiva", {"id": "pi", "tipo": "pagina", "titulo": "IMERSIVA", "imersiva": True}, ".pagina-de-mod"),
    ("o diálogo", {"id": "d", "tipo": "dialogo", "titulo": "DIÁLOGO DE TESTE"}, ".dialogo-de-mod"),
    ("o aviso", {"id": "a", "tipo": "aviso", "titulo": "AVISO DE TESTE"}, "#avisos-de-mod > *"),
    ("a folha", {"id": "f", "tipo": "folha", "titulo": "FOLHA DE TESTE"}, "#palco-de-paineis > .folha-de-mod"),
]


def superficies_de_mod(pg: Page) -> list[str]:
    """Nenhuma superfície de MOD cobre a faixa de voz nem as abas (spec, §7; F3,
    tarefa 7, passo 5d). Achado no protótipo: o diálogo do ESTILO em tela cheia
    cobria o MUDO e AJUSTES, o único caminho para desligar um MOD no celular.

    Cada superfície, aberta pelo roteador de verdade, termina acima da faixa e
    das abas, e a saída dela tem 44. Com a página e o aviso, o MUDO e AJUSTES
    recebem o toque. Com o diálogo modal e a página imersiva, o MUDO não está
    coberto, mas ainda está inerte: deixá-lo acordado é a pilha de inércia da
    F3 perguntando o `CELULAR.acordadosNoModal()`, e o caso passa a conferir o
    toque quando ela entrar."""
    falhas = []
    ir_para_aba(pg, "conversa", falhas)
    pg.evaluate(MOD_DE_PE)
    medir = """(seletor) => {
        const caixa = (e) => { const b = e.getBoundingClientRect(); return [Math.round(b.left), Math.round(b.top), Math.round(b.right), Math.round(b.bottom)]; };
        const sup = [...document.querySelectorAll(seletor)].filter((e) => getComputedStyle(e).display !== 'none').at(-1);
        const pe = [...document.querySelectorAll('#tela-sessao > .voz-celular, #tela-sessao > .cel-abas')].filter((e) => e.checkVisibility()).map((e) => e.getBoundingClientRect().top);
        const centro = (id) => { const b = document.getElementById(id).getBoundingClientRect(); return document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); };
        const sair = sup?.querySelector('.superficie-de-mod-sair');
        return { superficie: sup ? caixa(sup) : null, pe: Math.min(...pe),
                 mudo: centro('voz-mudo')?.closest('#voz-mudo') !== null, ajustes: centro('cel-lugar-voce')?.closest('#cel-lugar-voce') !== null,
                 sair: sair ? Math.round(sair.getBoundingClientRect().height) : null };
    }"""
    for nome, descricao, seletor in SUPERFICIES_DE_MOD:
        resposta = pg.evaluate("(d) => __pedirAoProduto({ tipo: 'superficie-criar', descricao: d }).then(() => (window.__entregues ?? []).filter((m) => m.tipo === 'resposta').at(-1))", descricao)
        pg.wait_for_timeout(300)
        if not resposta or not resposta.get("ok"):
            falhas.append(f"o produto não abriu {nome}: {resposta}")
            continue
        visto = pg.evaluate(medir, seletor)
        if visto["superficie"] is None:
            falhas.append(f"{nome} abriu e não aparece")
        # A caixa vem arredondada e o pé não (com a margem segura ele é
        # fracionário, 688,81): o arredondamento erra até meio pixel.
        elif visto["superficie"][3] > visto["pe"] + 0.5 or visto["superficie"][1] < 0:
            falhas.append(f"{nome} cobre a faixa ou as abas: {visto['superficie']}, e o pé começa em {visto['pe']}")
        if visto["sair"] is not None and visto["sair"] < 44:
            falhas.append(f"a saída de {nome} tem {visto['sair']} de altura, e não 44")
        if visto["superficie"] is not None and descricao["tipo"] == "folha" and visto["superficie"][2] - visto["superficie"][0] < pg.evaluate("innerWidth") - 1:
            falhas.append(f"a folha não ocupa a largura toda: {visto['superficie']}")
        if descricao["tipo"] in ("aviso", "folha") or not descricao.get("imersiva") and descricao["tipo"] == "pagina":
            if not visto["mudo"] or not visto["ajustes"]:
                falhas.append(f"com {nome} aberta, o MUDO ou AJUSTES não recebe o toque: {visto}")
        else:
            falhas += modal_deixa_a_faixa(pg, nome, seletor)
        pg.evaluate("(id) => __pedirAoProduto({ tipo: 'superficie-fechar', superficie: id })", descricao["id"])
        pg.wait_for_timeout(200)
        # De AJUSTES de volta à CONVERSA, já sem o modal: com ele, o ‹ do alto
        # fica atrás do véu (2.0.7, fatia B).
        if pg.evaluate("document.getElementById('tela-sessao').dataset.aba") != "conversa":
            ir_para_aba(pg, "conversa", falhas)
            pg.wait_for_timeout(200)
    # Uma pilha de folhas: só a de cima aparece, e ela continua acima do pé.
    for id_ in ("f1", "f2"):
        pg.evaluate("(id) => __pedirAoProduto({ tipo: 'superficie-criar', descricao: { id, tipo: 'folha', titulo: 'FOLHA ' + id } })", id_)
    pg.wait_for_timeout(300)
    pilha = pg.evaluate("""() => [...document.querySelectorAll('#palco-de-paineis > .folha-de-mod')]
        .filter((f) => f.getClientRects().length > 0 && getComputedStyle(f).display !== 'none').map((f) => f.dataset.superficie)""")
    if pilha != ["f2"]:
        falhas.append(f"numa pilha de duas folhas, aparecem {pilha}, e não só a de cima")
    return falhas


def operador_barra(pg: Page) -> list[str]:
    """A região `operador.barra` no alto de AJUSTES, abaixo de SEU PERFIL (F3,
    tarefa 5, passo 8b; os critérios são dela). Tudo pelo roteador, como um MOD:
    1. uma contribuição marcada aparece dentro de `#operador-mods`, e ela mora
       em AJUSTES, abaixo de SEU PERFIL;
    2. 16 linhas longas (dentro dos 64 nós de um cartão) deixam a região no teto,
       rolando por dentro;
    3. com elas, e com nós deslocados (`estilo.mover`, até ±512 px) do canto da
       região até o centro de MODS DESTE SERVIDOR, a entrada da gestão fica
       inteira na janela e recebe o toque."""
    falhas = []
    if not ir_para_aba(pg, "ajustes", falhas):
        return falhas
    pg.wait_for_timeout(400)
    pg.evaluate(MOD_DE_PE)
    contribuir = """(conteudo) => __pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'operador.barra', modo: 'adicionar', conteudo } })
        .then(() => (window.__entregues ?? []).filter((m) => m.tipo === 'resposta').at(-1))"""
    revogar = "(handle) => __pedirAoProduto({ tipo: 'revogar-contribuicao', handle })"
    caixa = """(s) => { const e = document.querySelector(s); if (!e || e.closest('[hidden]') || getComputedStyle(e).display === 'none') return null;
        const b = e.getBoundingClientRect(); return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height }; }"""

    marcada = pg.evaluate(contribuir, [{"forma": "texto", "chave": "marca", "dentro": "MARCA DA BANCADA"}])
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    visto = pg.evaluate("""(caixa) => { const c = new Function('s', 'return (' + caixa + ')(s)');
        const o = document.getElementById('operador-mods');
        return { dentro: o.textContent.includes('MARCA DA BANCADA'), naAjustes: !!o.closest('#tela-server'), regiao: c('#operador-mods'), perfil: c('.cel-perfil') }; }""", caixa)
    if not visto["dentro"] or not visto["naAjustes"]:
        falhas.append(f"a contribuição marcada não aparece em #operador-mods, dentro de AJUSTES: {visto}")
    elif visto["regiao"] is None or visto["perfil"] is None or visto["regiao"]["top"] < visto["perfil"]["bottom"] - 1:
        falhas.append(f"a região não fica abaixo de SEU PERFIL: {visto['regiao']} contra {visto['perfil']}")
    pg.evaluate(revogar, marcada["valor"]["handle"])

    linhas = "Array.from({ length: 16 }, (_, i) => ({ forma: 'texto', chave: `l${i}`, dentro: `linha ${i} `.repeat(24) }))"
    grande = pg.evaluate(f"(contribuir) => (new Function('c', 'return (' + contribuir + ')(c)'))({linhas})", contribuir)
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    canto, alvo = pg.evaluate(caixa, "#operador-mods"), pg.evaluate(caixa, "#secao-mods")
    if canto is None or alvo is None:
        return falhas + [f"sem a região ou sem a entrada da gestão à vista: {canto} {alvo}"]
    limite = lambda n: max(-512, min(512, round(n)))
    mirado = {"forma": "texto", "chave": "mirado", "dentro": "█" * 6,
              "estilo": {"mover": {"x": limite(alvo["left"] + alvo["width"] / 2 - canto["left"] - 8),
                                   "y": limite(alvo["top"] + alvo["height"] / 2 - canto["top"] - 8)}}}
    pg.evaluate(revogar, grande["valor"]["handle"])
    pg.evaluate(f"(contribuir) => (new Function('c', 'return (' + contribuir + ')(c)'))([{__import__('json').dumps(mirado)}, ...{linhas}])", contribuir)
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    visto = pg.evaluate("""() => { const o = document.getElementById('operador-mods'); const g = document.getElementById('secao-mods'); const b = g.getBoundingClientRect();
        const noCentro = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
        // Rolar é o scrollTop andar: com overflow-y: visible o scrollHeight
        // passa do clientHeight igual, e o conteúdo vaza por cima da gestão.
        o.scrollTop = o.scrollHeight; const rola = o.scrollTop > 0; o.scrollTop = 0;
        const linhas = [...g.closest('.cel-ajustes-lista').querySelectorAll('li > button')].filter(e => e.checkVisibility());
        const menor = Math.min(...linhas.map(e => e.getBoundingClientRect().height));
        return { altura: Math.round(o.getBoundingClientRect().height), rola, menor,
                 gestao: [Math.round(b.left), Math.round(b.top), Math.round(b.right), Math.round(b.bottom)],
                 inteira: b.top >= 0 && b.left >= 0 && b.bottom <= innerHeight && b.right <= innerWidth,
                 acima: b.bottom <= document.querySelector('.voz-celular').getBoundingClientRect().top,
                 toque: !!noCentro && g.contains(noCentro) }; }""")
    if visto["altura"] != 96 or not visto["rola"]:
        falhas.append(f"o conteúdo grande não deixou a região no teto de 96, rolando por dentro: {visto}")
    if visto["menor"] is None or visto["menor"] < 44:
        falhas.append(f"com a área do MOD, um botão de Ajustes ficou abaixo de 44 px: {visto['menor']}")
    if not visto["inteira"] or not visto["acima"]:
        falhas.append(f"com o conteúdo grande, a entrada da gestão de MODs saiu da vista: {visto['gestao']}")
    elif not visto["toque"]:
        falhas.append("um nó do MOD, deslocado até o centro da gestão de MODs, a cobre")
    return falhas


# As regiões que a casca do celular declara (CELULAR.regioes): a aba onde moram,
# e o que a contribuição de cada uma leva além do ponto e do modo — o alvo de
# quem tem alvo (o canal aberto, uma mensagem), e o rótulo da navegação, que é
# uma entrada na lista de canais e não um cartão. A conversa só redesenha as
# mensagens a cada revisão, e a bancada a redesenha como a F3 faz.
REGIOES_DO_CELULAR = [
    ("redes", "servidor", "", False),
    ("servidor.navegacao", "servidor", "rotulo: 'SONDA SERVIDOR.NAVEGACAO', ", False),
    ("operador.barra", "ajustes", "", False),
    ("canal.cabecalho", "conversa", "alvo: String(linhaAberta), ", False),
    ("conversa.mensagem", "conversa", "alvo: String(mensagens.at(-1).id), ", True),
    ("compositor", "conversa", "", False),
    ("pessoas.lista", "pessoas", "", False),
    # O palco começa atrás da grade, e é o caso `palco-de-mods` que o traz à
    # frente e confere a casa dele; aqui ele entra na lista declarada.
    ("chamada.palco", None, "", False),
]


def regioes_do_celular(pg: Page) -> list[str]:
    """As regiões de MOD do celular (rascunho da API 6, §11; decidido em 09/10):
    toda região que a casca declara em `CELULAR.regioes` tem caixa à vista na
    aba dela, e uma que ela não declara (`status.barra`) recebe `regiao-ausente`
    e sai das `regioes` do retrato, em vez de desenhar num nó escondido.

    É o que impede a lista de envelhecer calada: uma região declarada que a
    casca esconde, ou uma escondida que ela declara, reprova aqui."""
    falhas = []
    declaradas = pg.evaluate("CELULAR.regioes instanceof Set ? [...CELULAR.regioes].sort() : null")
    if declaradas != sorted(r for r, *_ in REGIOES_DO_CELULAR):
        falhas.append(f"o CELULAR.regioes declara {declaradas}, e não as {len(REGIOES_DO_CELULAR)} do celular")
    # Cada uma, como um MOD a usaria: uma contribuição pelo roteador, e o texto
    # dela à vista na aba, recebendo o toque.
    pg.evaluate(MOD_DE_PE)
    for regiao, aba, extra, redesenhar in REGIOES_DO_CELULAR:
        if aba is None:
            continue
        if not ir_para_aba(pg, aba, falhas):
            continue
        pg.wait_for_timeout(250)
        marca = f"SONDA {regiao}".upper()
        pedido = f"{{ ponto: '{regiao}', modo: 'adicionar', {extra}conteudo: [{{ forma: 'texto', chave: 's', dentro: '{marca}' }}] }}"
        resposta = pg.evaluate(f"__pedirAoProduto({{ tipo: 'contribuir', pedido: {pedido} }}).then(() => (window.__entregues ?? []).filter((m) => m.tipo === 'resposta').at(-1))")
        esperar_quadro(pg)
        if redesenhar:
            pg.evaluate("desenharMensagens()")
        pg.wait_for_timeout(300)
        visto = pg.evaluate("""(marca) => {
            const d = [...document.querySelectorAll('#tela-sessao *, #tela-server *')].find((e) => e.children.length === 0 && e.textContent.trim() === marca);
            if (!d) return 'o texto da contribuição não está na página';
            d.scrollIntoView({ block: 'center' });
            for (let n = d; n; n = n.parentElement) { const st = getComputedStyle(n); if (st.display === 'none' || st.visibility === 'hidden' || n.hidden) return 'escondido por ' + (n.id || n.className); }
            const b = d.getBoundingClientRect();
            if (b.height === 0 || b.top < 0 || b.bottom > innerHeight) return `fora da janela, em ${Math.round(b.top)}`;
            const noCentro = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
            return d.contains(noCentro) || noCentro?.contains(d) ? 'à vista' : 'coberto por ' + (noCentro?.id || noCentro?.className);
        }""", marca)
        if visto != "à vista":
            falhas.append(f"a região {regiao} não tem casa na aba {aba.upper()}: {visto} (resposta {resposta})")
    # A que a casca não tem: o MOD fica sabendo, e o retrato não a lista.
    pg.evaluate("__pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'status.barra', modo: 'adicionar', conteudo: [{ forma: 'texto', chave: 'x', dentro: 'MEDIDA' }] } })")
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    avisado = pg.evaluate("(window.__entregues ?? []).some((m) => m.motivo === 'regiao-ausente' && m.ponto === 'status.barra')")
    if not avisado:
        falhas.append("uma contribuição no status.barra não recebeu regiao-ausente")
    regioes = pg.evaluate("cascaDoRetrato().regioes")
    if "status.barra" in regioes or any(r not in regioes for r, *_ in REGIOES_DO_CELULAR):
        falhas.append(f"o retrato diz as regiões {regioes}")
    return falhas


def status_barra_na_larga(pg: Page) -> list[str]:
    """O `status.barra` na casca larga (`regioes.status.barra.celular.forma`:
    «No PC no navegador, existe como no desktop»). O celular tira o rodapé da
    telemetria, e a casca larga, que é o desktop no navegador de um computador,
    não: uma contribuição nele fica à vista no rodapé, sem `regiao-ausente`, e
    o retrato lista a região. O par do fim de `regioes-do-celular`."""
    falhas = []
    pg.evaluate(MOD_DE_PE)
    pg.evaluate("__pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'status.barra', modo: 'adicionar', conteudo: [{ forma: 'texto', chave: 's', dentro: 'SONDA STATUS.BARRA' }] } })")
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    visto = pg.evaluate("""() => {
        const d = [...document.querySelectorAll('#telemetria-mods *')].find((e) => e.children.length === 0 && e.textContent.trim() === 'SONDA STATUS.BARRA');
        if (!d) return 'o texto da contribuição não está no rodapé';
        if (!d.checkVisibility()) return 'escondido';
        const b = d.getBoundingClientRect();
        if (b.height === 0 || b.top < 0 || b.bottom > innerHeight) return `fora da janela, em ${Math.round(b.top)}`;
        const noCentro = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
        return d.contains(noCentro) || noCentro?.contains(d) ? 'à vista' : 'coberto por ' + (noCentro?.id || noCentro?.className);
    }""")
    if visto != "à vista":
        falhas.append(f"na casca larga, uma contribuição no status.barra não fica no rodapé: {visto}")
    if pg.evaluate("(window.__entregues ?? []).some((m) => m.motivo === 'regiao-ausente')"):
        falhas.append("na casca larga, uma contribuição no status.barra recebeu regiao-ausente")
    if "status.barra" not in pg.evaluate("cascaDoRetrato().regioes"):
        falhas.append("na casca larga, o retrato não lista o status.barra")
    return falhas


def listar_na_barra(pg: Page) -> list[str]:
    """As entradas DOS MODS na aba SERVIDOR (`contribuicoes.listarNaBarra` no
    celular, e `regioes.servidor.navegacao.celular.forma`, «célula inteira»;
    a auditoria do v6, tabela 5 e 6): uma entrada com `listarNaBarra: false` não
    aparece na lista, sem mudar permissão, e a que aparece é um alvo da largura
    da lista inteira, e não só do rótulo."""
    falhas = []
    if not ir_para_aba(pg, "servidor", falhas):
        return falhas
    pg.evaluate(MOD_DE_PE)
    for rotulo, listar in (("ENTRADA À VISTA", True), ("ENTRADA OCULTA", False)):
        pg.evaluate(f"__pedirAoProduto({{ tipo: 'contribuir', pedido: {{ ponto: 'servidor.navegacao', rotulo: '{rotulo}', listarNaBarra: {'true' if listar else 'false'} }} }})")
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    visto = pg.evaluate("""() => {
        const lista = document.getElementById('lista-mods-navegacao');
        const botoes = [...(lista?.querySelectorAll('button.entrada-de-mod') ?? [])].filter((b) => b.checkVisibility());
        const aVista = botoes.find((b) => b.textContent.includes('ENTRADA À VISTA'));
        aVista?.scrollIntoView({ block: 'center' });
        const b = aVista?.getBoundingClientRect(), l = lista?.getBoundingClientRect();
        return { textos: botoes.map((b) => b.textContent.trim()), oculta: botoes.some((b) => b.textContent.includes('ENTRADA OCULTA')),
                 larguraDoAlvo: b ? Math.round(b.width) : null, larguraDaLista: l ? Math.round(l.width) : null,
                 altura: b ? Math.round(b.height) : null };
    }""")
    if not any("ENTRADA À VISTA" in t for t in visto["textos"]):
        falhas.append(f"a entrada listada não aparece na aba SERVIDOR: {visto}")
    if visto["oculta"]:
        falhas.append(f"a entrada com listarNaBarra falso aparece na aba SERVIDOR: {visto}")
    if visto["larguraDoAlvo"] is None or visto["larguraDoAlvo"] < visto["larguraDaLista"] - 2 or visto["altura"] < 44:
        falhas.append(f"a entrada não é a célula inteira, com 44 de altura: {visto}")
    return falhas


def superficies_nas_areas(pg: Page) -> list[str]:
    """Nenhuma superfície de MOD desenha sob as áreas seguras do aparelho
    (`superficies.garantias-do-produto[6]` e `nucleo-de-confianca.celular[3]`;
    a auditoria do v6, tabelas 7 e 9): o `superficies-de-mod` mede a casca em
    volta delas, e não elas. Cada uma aberta, medida pelo MEDIR com a raiz
    nela: nada dela na ilha nem na barra de gestos."""
    falhas = []
    ir_para_aba(pg, "conversa", falhas)
    pg.evaluate(MOD_DE_PE)
    topo, pe = pg.evaluate("[parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--cel-seguro-topo')) || 0,"
                           " parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--cel-seguro-pe')) || 0]")
    for nome, descricao, seletor in SUPERFICIES_DE_MOD:
        pg.evaluate("(d) => __pedirAoProduto({ tipo: 'superficie-criar', descricao: d })"
                    ".then(() => __pedirAoProduto({ tipo: 'superficie-montar', superficie: d.id, arvore: [{ forma: 'texto', chave: 't', dentro: 'um texto de MOD' }, { forma: 'botao', chave: 'b', dentro: 'UM BOTÃO' }] }))",
                    descricao)
        esperar_quadro(pg)
        pg.wait_for_timeout(250)
        m = pg.evaluate(MEDIR, [topo, pe, seletor])
        if m["naIlha"]:
            falhas.append(f"{nome} desenha na ilha: {m['naIlha']}")
        if m["naBarra"]:
            falhas.append(f"{nome} desenha na barra de gestos: {m['naBarra']}")
        pg.evaluate("() => superficiesDoMod({ id: 'teste/bancada' }, modsCarregados.get('teste/bancada')).soltarTudo()")
        esperar_quadro(pg)
    return falhas


def superficies_deitado(pg: Page) -> list[str]:
    """As áreas seguras **laterais** (`superficies.garantias-do-produto[6]`; a
    auditoria do v6, tabela 7): deitado, a ilha do iPhone vai para um lado, e
    o aparelho declara 47 px de cada lado. Nenhum texto nem controle de uma
    superfície de MOD fica dentro deles. E nenhuma passa do topo da tela: o
    título e o ✕ ficam à vista."""
    falhas = []
    pg.evaluate("""() => { document.documentElement.style.setProperty('--cel-seguro-esq', '47px');
                           document.documentElement.style.setProperty('--cel-seguro-dir', '47px'); }""")
    ir_para_aba(pg, "conversa", falhas)
    pg.evaluate(MOD_DE_PE)
    for nome, descricao, seletor in SUPERFICIES_DE_MOD:
        pg.evaluate("(d) => __pedirAoProduto({ tipo: 'superficie-criar', descricao: d })"
                    ".then(() => __pedirAoProduto({ tipo: 'superficie-montar', superficie: d.id, arvore: [{ forma: 'texto', chave: 't', dentro: 'um texto de MOD' }, { forma: 'botao', chave: 'b', dentro: 'UM BOTÃO' }] }))",
                    descricao)
        esperar_quadro(pg)
        pg.wait_for_timeout(250)
        fora = pg.evaluate("""(seletor) => {
            const W = innerWidth, lado = 47;
            const temTexto = (e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
            return [...document.querySelectorAll(seletor)].flatMap((r) => [r, ...r.querySelectorAll('*')])
              .filter((e) => e.checkVisibility() && (temTexto(e) || e.matches('button, input, select, textarea')))
              .filter((e) => { const b = e.getBoundingClientRect(); return b.width > 0 && (b.left < lado - 1 || b.right > W - lado + 1); })
              .slice(0, 4).map((e) => `${e.tagName.toLowerCase()}.${String(e.className).split(' ')[0]} [${Math.round(e.getBoundingClientRect().left)}, ${Math.round(e.getBoundingClientRect().right)}]`);
        }""", seletor)
        if fora:
            falhas.append(f"deitado, {nome} desenha na área segura lateral: {fora}")
        # E em cima: a folha subia do pé com a altura de 300 px que a largura
        # pedida dava (`flex: 0 0 300px`, em linha), num painel de 216, e o
        # título e o ✕ ficavam acima da tela.
        cima = pg.evaluate("""(seletor) => {
            const r = [...document.querySelectorAll(seletor)].filter((e) => e.checkVisibility()).at(-1);
            if (!r) return null;
            const topo = (e) => e ? Math.round(e.getBoundingClientRect().top) : null;
            return { superficie: topo(r), titulo: topo(r.querySelector('.superficie-de-mod-titulo')), sair: topo(r.querySelector('.superficie-de-mod-sair')) };
        }""", seletor)
        if cima and any(v is not None and v < 0 for v in cima.values()):
            falhas.append(f"deitado, {nome} passa do topo da tela (o título ou o ✕ fora de vista): {cima}")
        pg.evaluate("() => superficiesDoMod({ id: 'teste/bancada' }, modsCarregados.get('teste/bancada')).soltarTudo()")
        esperar_quadro(pg)
    return falhas


# O contraste de cada texto de um quadro contra o fundo dele: a primeira cor
# opaca entre o texto e o quadro. Com uma capa, chegar ao quadro é chegar à
# capa (ela é a primeira camada dele, por cima do fundo próprio), e 'tinta' é
# a capa da cor do próprio texto, a pior que existe para ele. O método da
# `apps/seele-app/bancada/capa.cjs` da F3, com que ela mede a barra do desktop.
CONTRASTE_EM = r"""([seletor, capa]) => {
  const quadro = document.querySelector(seletor);
  if (!quadro) return null;
  const rgb = (t) => (t.match(/[\d.]+/g) || []).map(Number);
  const luz = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
  const razao = (a, b) => { const [x, y] = [luz(a), luz(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
  // **O véu da capa** (0.19, `352bed15`: «under the same scrim, everywhere a
  // cover renders»): o `::after` da `.capa-camada`, translúcido, fica entre a
  // imagem e o texto. O fundo de verdade de um texto que chega à capa é o véu
  // composto sobre ela, e não a capa nua. `color(srgb …)` vem em 0–1.
  const veu = (() => { const c = quadro.querySelector(':scope > .capa-camada'); if (!c) return null;
    const t = getComputedStyle(c, '::after').backgroundColor; const n = (t.match(/[\d.]+/g) || []).map(Number);
    if (n.length < 3) return null; const cor = t.startsWith('color(srgb') ? n.slice(0, 3).map((v) => v * 255) : n.slice(0, 3);
    return { cor, alfa: n.length >= 4 ? n[3] : 1 }; })();
  const sobOVeu = (base) => !veu ? base : base.map((v, i) => veu.cor[i] * veu.alfa + v * (1 - veu.alfa));
  const fundo = (el, tinta) => {
    for (let n = el; n; n = n.parentElement) {
      if (n === quadro && capa) return sobOVeu(capa === "tinta" ? tinta : capa);
      const c = rgb(getComputedStyle(n).backgroundColor);
      if (c.length >= 3 && (c.length < 4 || c[3] >= 0.99)) return c.slice(0, 3);
    }
    return [0, 0, 0];
  };
  const out = {};
  for (const e of quadro.querySelectorAll("*")) {
    if (!e.getClientRects().length || ![...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
    const tinta = rgb(getComputedStyle(e).color).slice(0, 3);
    out[`${e.className || e.tagName} «${e.textContent.trim().slice(0, 24)}»`] = Number(razao(tinta, fundo(e, tinta)).toFixed(2));
  }
  return out;
}"""

# Uma região clara sobre o produto escuro: o pior caso para um contêiner que
# recebe a tinta da região sem pintar o painel dela atrás.
REGIAO_CLARA = {"fundo": "#f2ece0", "texto": "#12100e", "apagado": "#574e43", "acento": "#a83a10", "borda": "#b8ad9a"}


def regiao_do_operador(pg: Page) -> list[str]:
    """O tema por região no `operador.barra` (17i da F3, item 3; f09e7540). No
    celular a região mora em AJUSTES, fora da sessão, e a casca declara os
    contêineres dela em `CELULAR.conteineresDasRegioes`: a placa de SEU
    PERFIL, que é a barra do operador do desktop (o retrato e o apelido), e a
    própria região. Com o tema publicado do servidor pondo uma região clara
    (no quadro, como o servidor o manda, e de pé depois de dois redesenhos),
    o texto de uma contribuição e o apelido tomam a tinta da região, cada
    contêiner pinta o painel dela atrás, e todo texto dos dois fica acima de
    4,5:1. O tema que sai limpa os dois; o rótulo SEU PERFIL e EDITAR PERFIL,
    fora dos contêineres, não mudam."""
    falhas = []
    if not ir_para_aba(pg, "ajustes", falhas):
        return falhas
    pg.evaluate(MOD_DE_PE)
    pg.evaluate("__pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'operador.barra', modo: 'adicionar', conteudo: [{ forma: 'texto', chave: 's', dentro: 'SONDA DA REGIÃO' }] } })")
    esperar_quadro(pg)
    ler = """() => {
        const sonda = [...document.querySelectorAll('#operador-mods *')].find((e) => e.children.length === 0 && e.textContent.trim() === 'SONDA DA REGIÃO');
        const cor = (el, p) => (el ? getComputedStyle(el)[p] : null);
        const regiao = document.getElementById('operador-mods'), placa = document.querySelector('.cel-perfil-placa');
        return { sonda: cor(sonda, 'color'), fundoDaRegiao: cor(regiao, 'backgroundColor'),
                 apelido: cor(document.querySelector('.cel-perfil-apelido'), 'color'), fundoDaPlaca: cor(placa, 'backgroundColor'),
                 rotulo: cor(document.querySelector('.cel-perfil > .rotulo'), 'color'),
                 escritoNaRegiao: regiao.style.getPropertyValue('--seele-negro-painel').trim(),
                 escritoNaPlaca: placa.style.getPropertyValue('--seele-negro-painel').trim() }; }"""
    antes = pg.evaluate(ler)
    aplicar = "(cores) => { SEELE_QUADRO.tema_do_servidor = { mod_id: 'seele/estilo', valores: JSON.stringify({ regioes: { 'operador.barra': cores } }) }; }"
    pg.evaluate(aplicar, REGIAO_CLARA)
    esperar_quadro(pg)
    esperar_quadro(pg)
    com = pg.evaluate(ler)
    tinta = "rgb(18, 16, 14)"
    if com["sonda"] != tinta or com["apelido"] != tinta:
        falhas.append(f"com a região clara, a contribuição e o apelido não tomam a tinta dela: {com}")
    if not com["escritoNaRegiao"] or not com["escritoNaPlaca"]:
        falhas.append(f"a região não chegou aos contêineres da casca: {com}")
    if com["fundoDaRegiao"] == antes["fundoDaRegiao"] or com["fundoDaPlaca"] == antes["fundoDaPlaca"]:
        falhas.append(f"um contêiner não pinta o painel da região atrás: {antes['fundoDaRegiao']} → {com['fundoDaRegiao']}, placa {antes['fundoDaPlaca']} → {com['fundoDaPlaca']}")
    if com["rotulo"] != antes["rotulo"]:
        falhas.append(f"o rótulo SEU PERFIL, fora dos contêineres, mudou com a região: {antes['rotulo']} → {com['rotulo']}")
    for seletor in (".cel-perfil-placa", "#operador-mods"):
        baixos = {k: v for k, v in (pg.evaluate(CONTRASTE_EM, [seletor, None]) or {}).items() if v < 4.5}
        if baixos:
            falhas.append(f"com a região clara, texto abaixo de 4,5:1 em {seletor}: {baixos}")
    pg.evaluate("SEELE_QUADRO.tema_do_servidor = null")
    esperar_quadro(pg)
    depois = pg.evaluate(ler)
    if depois != antes:
        falhas.append(f"o tema saiu, e a região ficou: {antes} → {depois}")
    # A foto, com a região.
    pg.evaluate(aplicar, REGIAO_CLARA)
    esperar_quadro(pg)
    return falhas


CAPAS_DE_PROVA = (("branca", [255, 255, 255]), ("preta", [0, 0, 0]), ("da cor da tinta", "tinta"))


def capa_do_operador(pg: Page) -> list[str]:
    """A capa de quem usa (`pessoa.capa`; D-capa-1) na placa de SEU PERFIL,
    que é a barra do operador do desktop. A casca a veste com o `vestirCapa`
    da F3 a cada quadro; a camada cobre a placa inteira, e o retrato e o
    apelido ficam sobre placas opacas do painel. Medido como a F3 mede a barra
    (`bancada/capa.cjs`): cada texto mantém o contraste que tinha sem capa,
    contra uma capa branca, uma preta e uma da cor da própria tinta."""
    falhas = []
    if not ir_para_aba(pg, "ajustes", falhas):
        return falhas
    sem = pg.evaluate(CONTRASTE_EM, [".cel-perfil-placa", None])
    # A mídia de um MOD só vem numa geração de pé, e o duble não entra em
    # nenhuma: a mesma entrada que a `bancada/capa.cjs` da F3 faz.
    pg.evaluate("entrarNaGeracao(1)")
    pg.evaluate(MOD_DE_PE)
    pg.evaluate("""() => {
        const c = document.createElement('canvas'); c.width = 96; c.height = 32;
        const x = c.getContext('2d'); x.fillStyle = '#32e6a2'; x.fillRect(0, 0, 96, 32);
        SEELE_RESPOSTAS.ler_imagem_mod = { papel: 'imagem', bytes: 256, uri: c.toDataURL('image/jpeg') };
        return __pedirAoProduto({ tipo: 'contribuir', pedido: { ponto: 'pessoa.capa', modo: 'substituir', alvo: String(SEELE_QUADRO.me),
            conteudo: { doServidor: { canal: 1, campo: 'image', pedido: { transporte: 'volume', path: 'volume:eu' } } } } }); }""")
    esperar_quadro(pg)
    pg.wait_for_timeout(300)
    vestida = pg.evaluate("""() => { const p = document.querySelector('.cel-perfil-placa'); const c = p?.querySelector(':scope > .capa-camada');
        const b = c?.getBoundingClientRect();
        return { vestida: p?.dataset.comCapa === 'sim', imagem: c ? getComputedStyle(c).backgroundImage.startsWith('url(') : false,
                 cobre: !!b && Math.abs(b.width - p.clientWidth) < 1 && Math.abs(b.height - p.clientHeight) < 1,
                 midia: (window.__entregues ?? []).filter((m) => m.nome === 'midia') }; }""")
    if not (vestida["vestida"] and vestida["imagem"] and vestida["cobre"]):
        falhas.append(f"a capa de quem usa não veste a placa de SEU PERFIL inteira: {vestida}")
        return falhas
    for nome, cor in CAPAS_DE_PROVA:
        com = pg.evaluate(CONTRASTE_EM, [".cel-perfil-placa", cor]) or {}
        pioras = {k: f"{v} → {com.get(k)}" for k, v in sem.items() if (com.get(k) or 0) < v - 0.01}
        if pioras:
            falhas.append(f"sobre uma capa {nome}, um texto de SEU PERFIL perde contraste: {pioras}")
    return falhas


def teclado(pg: Page) -> list[str]:
    """O teclado do sistema (Tarefa 12): o compositor colado a ele, as abas fora,
    e a faixa, com o MUDO, logo abaixo do topo."""
    falhas = []
    ir_para_aba(pg, "conversa", falhas)
    pg.locator("#campo-mensagem").focus()
    # Como o Safari do iOS 27 faz (medido no Simulador, 09/10, a 402 × 874): o
    # que se vê encolhe, o `innerHeight` encolhe junto (só o `clientHeight` da
    # raiz fica), e a parte visível desce pela página. Um teclado falso que não
    # encolhia o `innerHeight` passava, e o teclado de verdade não ligava nada.
    altura, desceu = 480, 200
    pg.evaluate("""([altura, desceu]) => {
        Object.defineProperty(window.visualViewport, 'height', { get: () => altura, configurable: true });
        Object.defineProperty(window.visualViewport, 'offsetTop', { get: () => desceu, configurable: true });
        window.__innerHeightOriginal = Object.getOwnPropertyDescriptor(window, 'innerHeight');
        Object.defineProperty(window, 'innerHeight', { get: () => altura, configurable: true });
        window.visualViewport.dispatchEvent(new Event('resize'));
    }""", [altura, desceu])
    pg.wait_for_timeout(200)
    visto = pg.evaluate("""(() => {
        const r = (s) => { const e = document.querySelector(s); if (!e || getComputedStyle(e).display === 'none') return null; const b = e.getBoundingClientRect(); return [Math.round(b.top), Math.round(b.bottom)]; };
        // O compositor da 0.19 é um cartão solto, com 8 px de respiro embaixo
        // (`120ea48c`): colado ao teclado é colado pela margem dele.
        const c = r('#form-mensagem'), pe = parseFloat(getComputedStyle(document.getElementById('form-mensagem')).marginBottom) || 0;
        return { marca: document.getElementById('tela-sessao').hasAttribute('data-teclado'),
                 abas: r('.cel-abas'), mudo: r('#voz-mudo'), compositor: c && [c[0], Math.round(c[1] + pe)], topo: r('.cel-topo') };
    })()""")
    if not visto["marca"]:
        return falhas + ["com o teclado aberto, a sessão não sabe dele (data-teclado)"]
    if visto["abas"] is not None:
        falhas.append("com o teclado aberto, as abas continuam à vista")
    if visto["topo"] is None or abs(visto["topo"][0] - desceu) > 1:
        falhas.append(f"com o teclado aberto, o topo não acompanha o que se vê: {visto['topo']} contra {desceu}")
    if visto["mudo"] is None or visto["topo"] is None or visto["mudo"][0] > visto["topo"][1] + 80:
        falhas.append(f"com o teclado aberto, o MUDO não está no alto: mudo {visto['mudo']}, topo {visto['topo']}")
    if visto["compositor"] is None or abs(visto["compositor"][1] - (desceu + altura)) > 1:
        falhas.append(f"o compositor não está colado ao teclado: {visto['compositor']} contra {desceu + altura}")
    pg.locator("#campo-mensagem").blur()
    pg.evaluate("""(() => {
        delete window.visualViewport.height; delete window.visualViewport.offsetTop;
        Object.defineProperty(window, 'innerHeight', window.__innerHeightOriginal);
        window.visualViewport.dispatchEvent(new Event('resize'));
    })()""")
    pg.wait_for_timeout(200)
    if pg.evaluate("document.getElementById('tela-sessao').hasAttribute('data-teclado')"):
        falhas.append("com o teclado fechado, a sessão continua no modo do teclado")
    return falhas


def tela_larga(pg: Page) -> list[str]:
    """Um tablet, ou a escolha à mão, numa tela grande (Tarefa 12).

    **A coluna de 480 px no meio saiu na 0.17** (`fec5e0c4`, `celular-sessao.css`:
    «a coluna estreita centrada que o dono recusou»): a sessão usa a superfície
    inteira, e o que fica limitado é o grupo dos atalhos sob o nome do servidor
    (cada alvo até 160 px; eram as quatro abas de baixo até a 2.0.7, fatia B,
    que as tirou como o protótipo) e o parágrafo. AJUSTES abre na largura da
    sessão."""
    falhas = []
    largura = pg.evaluate("innerWidth")
    caixa = "(s) => { const r = document.querySelector(s).getBoundingClientRect(); return [Math.round(r.left), Math.round(r.width)]; }"
    sessao = pg.evaluate(caixa, "#tela-sessao")
    if sessao != [0, largura]:
        falhas.append(f"#tela-sessao não usa a superfície inteira: {sessao} numa tela de {largura}")
    ir_para_aba(pg, "servidor", falhas)
    atalhos = pg.evaluate("""() => [...document.querySelectorAll('.cel-ferramenta')].filter((a) => a.checkVisibility()).map((a) => { const r = a.getBoundingClientRect();
        return [a.id, Math.round(r.width), Math.round(r.height)]; })""")
    ids = [i for i, _, _ in atalhos]
    if not {"cel-ferramenta-pessoas", "cel-ferramenta-servidor"} <= set(ids) or any(w > 161 or w < 44 or h < 44 for _, w, h in atalhos):
        falhas.append(f"os atalhos sob o nome não são alvos de 44 a 160: {atalhos}")
    ir_para_aba(pg, "ajustes", falhas)
    pg.wait_for_timeout(500)
    camada = pg.evaluate(caixa, "#tela-server")
    if camada != [0, largura]:
        falhas.append(f"AJUSTES não abre na largura da sessão: {camada}")
    return falhas


def voltar(pg: Page) -> list[str]:
    """O voltar do aparelho (Tarefa 12): cada camada empurra um estado, e o
    `history.back()` fecha uma por vez."""
    falhas = []

    def costas():
        # Sem estado empilhado, o voltar sai da página, e a sessão cai junto.
        try:
            url = pg.url
            pg.evaluate("history.back()")
            pg.wait_for_timeout(400)
            return pg.url == url
        except ErroDoPlaywright:
            return False

    estado = lambda: pg.evaluate("""[!!document.getElementById('cel-folha-pessoa'),
        !document.getElementById('vista-chamada').hidden,
        document.getElementById('tela-sessao').dataset.aba]""")
    exigir_toque(pg, "#voz .voz-sala", falhas)
    esperar_quadro(pg)
    exigir_toque(pg, "#chamada-grade > li[data-pessoa='juli']", falhas)
    pg.wait_for_timeout(200)
    if estado()[:2] != [True, True]:
        return falhas + [f"a CHAMADA com a folha de juli não abriu: {estado()}"]
    if not costas():
        return falhas + ["o voltar com a folha aberta saiu da página: a sessão caiu"]
    if estado()[:2] != [False, True]:
        falhas.append(f"o primeiro voltar não fechou só a folha: {estado()}")
    if not costas():
        return falhas + ["o voltar com a CHAMADA aberta saiu da página: a sessão caiu"]
    if estado()[:2] != [False, False]:
        falhas.append(f"o segundo voltar não fechou a CHAMADA: {estado()}")

    ir_para_aba(pg, "ajustes", falhas)
    pg.wait_for_timeout(500)
    exigir_toque(pg, "#tela-server #secao-audio", falhas)
    pg.wait_for_timeout(200)
    if not costas():
        return falhas + ["o voltar numa seção de AJUSTES saiu da página: a sessão caiu"]
    pagina = pg.evaluate("document.getElementById('tela-server').getAttribute('data-cel-pagina')")
    if pagina != "lista":
        falhas.append(f"o voltar numa seção de AJUSTES não voltou à lista: {pagina}")
    if pg.evaluate("document.getElementById('tela-server').hidden"):
        falhas.append("o voltar numa seção de AJUSTES fechou AJUSTES inteiro")
    return falhas


def deitado(pg: Page) -> list[str]:
    """O aparelho deitado na CHAMADA (Tarefa 12, vindo da 8): o palco toma o
    espaço acima da faixa, e a faixa continua à mão. Desde que a tela virou um
    quadro da grade (965113a8), o palco mora no `#palco-quadro`; e com a imagem
    de verdade os controles dele ficam dentro do palco."""
    falhas = []
    # Sem transmissão o palco não existe (0.19, pedido do dono): a sala ganha
    # a tela de juli, assistida, como no caso `chamada`.
    pg.evaluate("""(() => {
        SEELE_QUADRO.transmissoes = [{ tela: 1, de: 2, e_minha: false, assistida: true, espectadores: 1 }];
        SEELE_QUADRO.tela = { tela: 1, de: 2, e_minha: false, espectadores: 1, parada: null, pedido: null };
    })()""")
    esperar_quadro(pg)
    exigir_toque(pg, "#voz .voz-sala", falhas)
    esperar_quadro(pg)
    # A imagem de uma tela pede um servidor de verdade: o palco é posto no
    # estado de quem transmite, que é o que o desktop escreve quando ela chega.
    pg.evaluate("document.getElementById('palco').dataset.transmitindo = 'sim'")
    pg.wait_for_timeout(200)
    visto = pg.evaluate("""(() => {
        const r = (s) => { const e = document.querySelector(s); if (!e || e.closest('[hidden]') || getComputedStyle(e).display === 'none') return null; const b = e.getBoundingClientRect(); return [Math.round(b.top), Math.round(b.bottom), Math.round(b.width)]; };
        return { palco: r('#palco'), voz: r('#voz'), mudo: r('#voz-mudo'), topo: r('.cel-topo') };
    })()""")
    if visto["voz"] is None or visto["mudo"] is None:
        return falhas + ["deitado, com a tela no palco, a faixa de voz sumiu"]
    if visto["palco"] is None or visto["palco"][0] > 1 or abs(visto["palco"][1] - visto["voz"][0]) > 1:
        falhas.append(f"deitado, o palco não toma o espaço acima da faixa: palco {visto['palco']}, faixa {visto['voz']}")
    if visto["topo"] is not None:
        falhas.append("deitado, com a tela no palco, o topo ainda come altura")
    # Com a imagem de verdade (16:9 na largura toda passa da altura deitada),
    # ela cede o que os controles pedem: o SILENCIAR, o volume e o PARAR DE
    # ASSISTIR ficam inteiros dentro do palco, e a imagem não some.
    com_imagem = pg.evaluate("""(() => {
        const c = document.getElementById('palco-imagem');
        c.hidden = false; c.width = 1920; c.height = 1080;
        const r = (e) => { const b = e.getBoundingClientRect(); return [Math.round(b.top), Math.round(b.bottom)]; };
        return { palco: r(document.getElementById('palco')), controles: r(document.getElementById('palco-controles')), imagem: r(c) };
    })()""")
    if (com_imagem["controles"][1] > com_imagem["palco"][1] + 1 or com_imagem["imagem"][1] > com_imagem["controles"][0] + 1
            or com_imagem["imagem"][1] - com_imagem["imagem"][0] < 100):
        falhas.append(f"deitado, com a imagem 16:9, os controles saem do palco, a imagem passa por baixo deles, ou some: {com_imagem}")
    return falhas


def casca_larga(pg: Page) -> list[str]:
    """A casca larga (Tarefa 17, D-web-3): o desktop no navegador de um
    computador. O que é do Tauri sai, e o que só o app faz vira frase no lugar
    do controle. O caso começa na entrada, antes de entrar."""
    falhas = []
    visivel = "(s) => { const e = document.querySelector(s); return !!e && !e.closest('[hidden]') && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().height > 0; }"
    pg.wait_for_function("typeof conectar === 'function'")
    pg.wait_for_timeout(600)

    entrada = pg.evaluate("""(visivel) => {
        const v = new Function('s', 'return (' + visivel + ')(s)');
        const link = document.querySelector('.larga-hospedar a');
        return { barra: v('#barra-janela'), hospedar: v('#botao-hospedar'), nomePublico: v('#boot-nome-publico'),
                 frase: document.querySelector('.larga-hospedar')?.textContent ?? null,
                 link: link?.getAttribute('href') ?? null,
                 // O parágrafo do propósito (`.boot-proposito`) saiu da
                 // entrada na 0.18 (`5dfe9c59`): o que se confere é o texto à
                 // vista da entrada inteira.
                 proposito: document.getElementById('tela-boot').innerText,
                 topo: Math.round(document.getElementById('tela-boot').getBoundingClientRect().top) };
    }""", visivel)
    if entrada["barra"]:
        falhas.append("a barra da janela continua à vista: no navegador, quem desenha a janela é ele")
    if entrada["hospedar"] or entrada["nomePublico"]:
        falhas.append(f"a entrada ainda oferece o que é de quem hospeda: {entrada}")
    if not entrada["frase"] or "app do SEELE" not in entrada["frase"] or entrada["link"] != "https://get.seele.sh/#baixar":
        falhas.append(f"no lugar do HOSPEDAR AQUI não há a frase do app e o link: {entrada['frase']!r} {entrada['link']!r}")
    if "no ar a partir desta máquina" in entrada["proposito"] or "link" not in entrada["proposito"]:
        falhas.append(f"o propósito ainda fala em pôr um servidor no ar: {entrada['proposito']!r}")
    if entrada["topo"] != 0:
        falhas.append(f"a entrada não começa no alto da página: {entrada['topo']}")
    antes = pg.evaluate("(() => { const e = new Event('beforeunload', { cancelable: true }); window.dispatchEvent(e); return e.defaultPrevented; })()")
    if antes:
        falhas.append("sem sessão, sair da página pergunta antes (não há o que perder)")

    entrar(pg)
    # A larga ainda diz a frase do desktop no aviso de fone: o P9 só a troca no
    # celular, e a larga espera a medida do eco da F4 (a 3.3 dela).
    if pg.evaluate("document.getElementById('aviso-fone-texto').textContent !== AVISO_DE_FONE"):
        falhas.append("o aviso de fone da larga mudou de frase sem a F4 confirmar o eco do navegador")
    sessao = pg.evaluate("""(() => { const r = document.getElementById('tela-sessao').getBoundingClientRect();
        const e = new Event('beforeunload', { cancelable: true }); window.dispatchEvent(e);
        return { topo: Math.round(r.top), altura: Math.round(r.height), pergunta: e.defaultPrevented }; })()""")
    if sessao["topo"] != 0 or sessao["altura"] != pg.evaluate("innerHeight"):
        falhas.append(f"a sessão não ocupa a página inteira: {sessao}")
    if not sessao["pergunta"]:
        falhas.append("com a sessão aberta, sair da página não pergunta antes: recarregar derruba a sessão")

    # Desde a 2.0.7 a página larga tem a moldura do Ramal, como o app do
    # computador (`moldura-so-na-larga.cjs`): os Ajustes abrem pela coluna.
    if pg.locator('#tela-boot[data-moldura="ramal"]').count() != 1 or pg.locator('#tela-sessao[data-moldura="ramal"]').count() != 1:
        falhas.append("a página larga do navegador está sem a moldura do Ramal")
    abrir_ajustes_da_larga(pg, falhas)
    pg.wait_for_timeout(600)

    def secao(id_, painel):
        if not exigir_toque(pg, f"#{id_}", falhas):
            return None
        pg.wait_for_timeout(300)
        return pg.evaluate("""([painel, visivel]) => {
            const v = new Function('s', 'return (' + visivel + ')(s)');
            const p = document.getElementById(painel);
            return { frase: p.querySelector('.larga-frase')?.textContent ?? '',
                     blocos: [...p.querySelectorAll('.server-bloco')].filter((b) => getComputedStyle(b).display !== 'none').length,
                     procurar: v('#atualizacao-procurar') };
        }""", [painel, visivel])

    atualizacao = secao("secao-atualizacao", "painel-atualizacao")
    if atualizacao and ("carregada do site do SEELE" not in atualizacao["frase"] or atualizacao["procurar"] or atualizacao["blocos"]):
        falhas.append(f"ATUALIZAÇÃO não diz que a página vem da origem, ou ainda procura e instala: {atualizacao}")
    versoes = secao("secao-versoes", "painel-versoes")
    if versoes and ("app do SEELE" not in versoes["frase"] or versoes["blocos"]):
        falhas.append(f"VERSÕES não diz que guardar versões é do app: {versoes}")
    # No computador há tecla, e a faixa de contexto continua a nomeá-la (o padrão
    # do CASCA.fraseDoModo é a frase do desktop).
    pg.wait_for_timeout(600)
    contexto = pg.evaluate("document.getElementById('server-contexto').textContent")
    if "Espaço" not in contexto:
        falhas.append(f"a faixa de contexto da larga não nomeia a tecla de falar: «{contexto}»")
    atalhos = secao("secao-atalhos", "painel-atalhos")
    if atalhos and "só vale com esta aba na frente" not in atalhos["frase"]:
        falhas.append(f"a tecla de falar não diz que só vale com a página em foco: {atalhos}")
    # O teste do microfone fora da sala existe no PC (decisão da orquestradora,
    # 09/10): a D-52 é do áudio da sessão, e o teste a pessoa abre de propósito.
    # A larga deixa o bloco do desktop, sem frase por cima; quem atende os
    # comandos pelo getUserMedia é a ponte da F4.
    audio = secao("secao-audio", "painel-audio")
    teste = pg.evaluate(visivel, "#server-testar-microfone")
    if audio is None or audio["frase"] or not teste:
        falhas.append(f"ÁUDIO na larga esconde o teste do microfone, ou põe frase no lugar dele: {audio}, botão {teste}")
    if exigir_toque(pg, "#larga-secao-fora", falhas):
        pg.wait_for_timeout(300)
        fora = pg.evaluate("""(() => { const p = document.getElementById('larga-painel-fora');
            return { grupos: [...p.querySelectorAll('.rotulo')].map((r) => r.textContent), itens: p.querySelectorAll('li').length,
                     link: p.querySelector('a')?.getAttribute('href') ?? null }; })()""")
        if fora["grupos"] != ["Só no app do SEELE"] or fora["itens"] != 8 or fora["link"] != "https://get.seele.sh/#baixar":
            falhas.append(f"O QUE O NAVEGADOR NÃO FAZ mostra {fora}")
    return falhas


def larga_tela_cheia(pg: Page) -> list[str]:
    """A tela cheia da larga sai junto com a do navegador (achado da F4). No
    navegador o Esc sai da tela cheia sem a página receber a tecla, e o cinema
    do desktop ficava ligado: a imagem esticada numa janela que não está mais
    em tela cheia, e o botão dizendo SAIR DA TELA CHEIA.

    O cinema entra pelo `trocarCinema` do desktop, a tela cheia de verdade por um
    clique (o navegador só a dá com gesto), e a saída pelo `exitFullscreen`, que
    dispara o mesmo `fullscreenchange` que o Esc do navegador."""
    falhas = []
    pg.evaluate("""() => { const b = document.createElement('button'); b.id = 'bancada-tela-cheia'; b.textContent = 'tela cheia';
        b.style.cssText = 'position:fixed;left:0;top:0;z-index:9999;width:60px;height:40px';
        b.addEventListener('click', () => document.documentElement.requestFullscreen()); document.body.append(b); }""")
    # A tela cheia antes do cinema: o cinema esconde tudo o que fica fora do
    # caminho da imagem, e o botão da bancada junto.
    pg.click("#bancada-tela-cheia")
    pg.wait_for_timeout(300)
    pg.evaluate("trocarCinema(true)")
    pg.wait_for_timeout(200)
    entrou = pg.evaluate("[!!document.fullscreenElement, document.body.dataset.cinema ?? null]")
    if entrou != [True, "sim"]:
        return falhas + [f"a bancada não pôs a página em tela cheia com o cinema ligado: {entrou}"]
    pg.evaluate("document.exitFullscreen()")
    pg.wait_for_timeout(400)
    saiu = pg.evaluate("[!!document.fullscreenElement, document.body.dataset.cinema ?? null, document.getElementById('palco-cheia').textContent.trim()]")
    if saiu[0]:
        falhas.append("o navegador não saiu da tela cheia")
    if saiu[1] is not None or saiu[2] != "Tela cheia":
        falhas.append(f"o navegador saiu da tela cheia e o cinema ficou ligado: data-cinema {saiu[1]!r}, o botão diz «{saiu[2]}»")
    return falhas


def microfone_negado(pg: Page) -> list[str]:
    """Com o microfone negado pelo navegador, a seção ÁUDIO diz isso e onde se
    libera (matriz, achado 3; a ponte da F4 devolve a `NegadaPeloNavegador`).
    Sem a frase, o bloco ficava escondido justamente nesse caso. O botão dos
    ajustes do sistema não aparece: a página não os abre."""
    falhas = []
    pg.evaluate("window.__SEELE_PERMISSAO_DO_MICROFONE = 'NegadaPeloNavegador'")
    marca = pg.evaluate("document.documentElement.dataset.casca")
    if marca == "celular":
        ir_para_aba(pg, "ajustes", falhas)
    else:
        abrir_ajustes_da_larga(pg, falhas)
    pg.wait_for_timeout(500)
    if not exigir_toque(pg, "#secao-audio", falhas):
        return falhas
    pg.wait_for_timeout(800)
    visto = pg.evaluate("""(() => { const v = (id) => { const e = document.getElementById(id); return !!e && !e.closest('[hidden]') && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().height > 0; };
        return { bloco: v('boot-microfone'), diz: document.getElementById('boot-microfone-diz').textContent, botao: v('boot-microfone-ajustes') }; })()""")
    if not visto["bloco"] or "O navegador bloqueou o microfone" not in visto["diz"]:
        falhas.append(f"com o microfone negado pelo navegador, ÁUDIO não diz nada: {visto}")
    if visto["botao"]:
        falhas.append("o botão dos ajustes do sistema aparece, e a página não os abre")
    return falhas


# As peças da sala pessoal da F7 (a53c1349, 086082d0): a faixa do toque, a
# linha da sala na entrada e na sessão, e o SEU CÓDIGO no perfil.
PECAS_DA_SALA_PESSOAL = ("toque", "boot-sala-estado", "sala-estado", "perfil-sala")


def sala_pessoal(pg: Page) -> list[str]:
    """**O navegador tem o código pessoal e a agenda desde a 0.17.4** (`5dfe9c59`:
    «Código pessoal e agenda também estão disponíveis no navegador»; a regra
    das cascas que escondia toda peça com `data-sala-pessoal` saiu). O que a
    F7 prometia ao contrário — a casca esconde — agora é o inverso: as peças
    que o script mostra, a casca não esconde por cima. A lista do que o
    celular não faz deixou de citar o código (f52807ed: só hospedar fica
    fora); quem diz o limite do navegador é o próprio cartão do código, sem
    tom de erro, e quem confere isso com um ponto de encontro de verdade é a
    `conta-traz-tudo.cjs` (4ca48298).

    As peças nascem `hidden`, e o caso as mostra como o script as mostraria
    (tira o `hidden` e põe texto): uma regra da casca que voltasse a escondê-las
    reprova aqui."""
    falhas = []
    achadas = pg.evaluate("[...document.querySelectorAll('[data-sala-pessoal]')].map((e) => e.id)")
    faltam = [i for i in PECAS_DA_SALA_PESSOAL if i not in achadas]
    if faltam:
        falhas.append(f"as peças da sala pessoal mudaram: faltam {faltam}, e há {achadas}")
    marca = pg.evaluate("document.documentElement.dataset.casca")
    if marca == "celular":
        ir_para_aba(pg, "ajustes", falhas)
    vistas = pg.evaluate("""() => [...document.querySelectorAll('[data-sala-pessoal]')].map((e) => {
        e.hidden = false;
        if (!e.textContent.trim()) e.textContent = 'a sala pessoal diria algo aqui';
        for (let n = e.parentElement; n; n = n.parentElement) n.hidden = false;
        const b = e.getBoundingClientRect();
        return getComputedStyle(e).display !== 'none' && b.width > 0 && b.height > 0 ? e.id : null;
    }).filter(Boolean)""")
    escondidas = [i for i in ("boot-codigo", "boot-amigos") if i not in vistas]
    if escondidas:
        falhas.append(f"a casca do navegador esconde o código pessoal ou a agenda, que ele tem desde a 0.17.4: {escondidas}")
    # **Os campos da agenda têm a altura de um campo** (0.19): cada `input`
    # mora num `<label>` em coluna (`.boot-amigos-campo`), e a regra da linha,
    # `flex: 1 1 140px`, virava altura ali: 140 px por campo.
    campos = pg.evaluate("""() => ['boot-amigo-codigo', 'boot-amigo-nome'].map((id) =>
        Math.round(document.getElementById(id)?.getBoundingClientRect().height ?? 0))""")
    # No celular, a altura de um campo de toque. Na larga, desde a 2.0.7, a do
    # campo da moldura do Ramal, a mesma do app do computador (36).
    menor = 44 if marca == "celular" else 36
    if any(not menor <= alto <= 64 for alto in campos):
        falhas.append(f"os campos da agenda não têm a altura de um campo ({menor} a 64): {campos}")
    return falhas


def escolha_da_casca(pg: Page) -> list[str]:
    """A escolha da casca à mão (Tarefa 18): ela grava a preferência, diz que
    vale na próxima abertura, e não troca nada ao vivo."""
    falhas = []
    marca = pg.evaluate("document.documentElement.dataset.casca")
    outra, botao = ("larga", "#cel-secao-casca") if marca == "celular" else ("celular", "#larga-secao-casca")
    if marca == "celular":
        ir_para_aba(pg, "ajustes", falhas)
    else:
        abrir_ajustes_da_larga(pg, falhas)
    pg.wait_for_timeout(500)
    if not exigir_toque(pg, botao, falhas):
        return falhas
    pg.wait_for_timeout(200)
    if not exigir_toque(pg, f"[data-casca-escolhida='{outra}']", falhas):
        return falhas
    pg.wait_for_timeout(200)
    visto = pg.evaluate("""(() => ({ marca: document.documentElement.dataset.casca,
        guardada: localStorage.getItem('seele.casca'),
        frase: document.querySelector('.casca-estado')?.textContent ?? '' }))()""")
    if visto["guardada"] != outra:
        falhas.append(f"a escolha guardou {visto['guardada']!r}, e não {outra!r}")
    if "próxima vez" not in visto["frase"] or "sai do servidor" not in visto["frase"]:
        falhas.append(f"a escolha não diz quando vale: {visto['frase']!r}")
    if visto["marca"] != marca:
        falhas.append(f"a casca trocou ao vivo, no meio da sessão: {marca} → {visto['marca']}")
    pg.reload()
    pg.wait_for_function("typeof conectar === 'function'")
    depois = pg.evaluate("document.documentElement.dataset.casca")
    if depois != outra:
        falhas.append(f"aberta de novo, a página veio como {depois}, e não como a escolhida ({outra})")
    return falhas


def escolha_sem_armazenamento(pg: Page) -> list[str]:
    """Sem armazenamento (navegação privada, cota cheia), a escolha diz que não
    pôde guardar, e nada muda."""
    falhas = []
    # Só a chave da escolha é recusada: o desktop também guarda coisas no
    # navegador, e recusar tudo quebraria ele, e não só a escolha.
    pg.evaluate("""(() => { const original = Storage.prototype.setItem;
        Storage.prototype.setItem = function (chave, valor) {
            if (chave === 'seele.casca') throw new DOMException('cheio', 'QuotaExceededError');
            return original.call(this, chave, valor);
        }; })()""")
    ir_para_aba(pg, "ajustes", falhas)
    pg.wait_for_timeout(500)
    exigir_toque(pg, "#cel-secao-casca", falhas)
    pg.wait_for_timeout(200)
    exigir_toque(pg, "[data-casca-escolhida='larga']", falhas)
    pg.wait_for_timeout(200)
    frase = pg.evaluate("document.querySelector('.casca-estado')?.textContent ?? ''")
    if "não deixou guardar" not in frase:
        falhas.append(f"sem armazenamento, a escolha não diz que não guardou: {frase!r}")
    return falhas


CASOS: dict[str, Caso] = {
    "sessao-entrou": Caso(levar=sessao_entrou, medir=False),
    "faixa-de-voz": Caso(levar=faixa_de_voz, temas=("papel", "profundo", "claro", "hostil", *(f"acento-{a[1:]}" for a in ACENTOS_DO_TEXTO)),
                         raiz="#voz, .cel-abas, #aviso-fone, #aviso-audio"),
    "segurar": Caso(levar=segurar, raiz="#voz, .cel-abas"),
    # O claro voltou com a Tarefa 13: o azul da sala ocupada e o fósforo de quem
    # fala são cores de estado, derivadas do tema pela `tonsDoTema` da F3 (17e).
    # Sem ela, o claro reprovava o «VOCÊ ESTÁ AQUI» a 2,6:1.
    "aba-servidor": Caso(levar=aba_servidor, temas=("papel", "claro", "hostil"),
                         raiz=".cel-topo, .paineis > .trilha, .painel-canais, #voz, .cel-abas"),
    "salas-pelo-id": Caso(levar=salas_pelo_id, medir=False),
    "ajustes-e-avisos": Caso(levar=ajustes_e_avisos, medir=False),
    "dialogo-nao-modal": Caso(levar=dialogo_nao_modal, medir=False),
    "dialogo-rodape": Caso(levar=dialogo_rodape, medir=False),
    "detalhes-da-pessoa": Caso(levar=detalhes_da_pessoa, medir=False, temas=("papel", "claro", "hostil")),
    "aba-conversa": Caso(levar=aba_conversa, temas=("papel", "claro", "hostil"),
                         raiz=".cel-topo, #vista-conversa, #voz, .cel-abas"),
    "aba-pessoas": Caso(levar=aba_pessoas, temas=("papel", "claro", "hostil"),
                        raiz=".cel-topo, .painel-pessoas, #voz, .cel-abas"),
    "chamada": Caso(levar=chamada, temas=("papel", "claro", "hostil"),
                    raiz=".cel-topo, #vista-chamada, #voz, .cel-telemetria"),
    "ajustes-medida": Caso(levar=ajustes_medida, raiz=".cel-topo, #tela-server .server-coluna, #voz, .cel-abas"),
    # Termina fora do servidor (SAIR DO SERVIDOR): as medidas do aparelho
    # ficam com o ajustes-medida, que termina na lista.
    "aba-ajustes": Caso(levar=aba_ajustes, medir=False),
    "menu-do-servidor": Caso(levar=menu_do_servidor, medir=False),
    # O aparelho (Tarefa 12). O texto do sistema a 150 % passa pelas abas já
    # adaptadas, com as mesmas medidas.
    "faixa-de-voz-150": Caso(levar=faixa_de_voz, escala=1.5, raiz="#voz, .cel-abas, #aviso-fone, #aviso-audio"),
    "aba-servidor-150": Caso(levar=aba_servidor, escala=1.5, raiz=".cel-topo, .paineis > .trilha, .painel-canais, #voz, .cel-abas"),
    "aba-conversa-150": Caso(levar=aba_conversa, escala=1.5, raiz=".cel-topo, #vista-conversa, #voz, .cel-abas"),
    "aba-pessoas-150": Caso(levar=aba_pessoas, escala=1.5, raiz=".cel-topo, .painel-pessoas, #voz, .cel-abas"),
    "chamada-150": Caso(levar=chamada, escala=1.5, raiz=".cel-topo, #vista-chamada, #voz, .cel-telemetria"),
    "ajustes-150": Caso(levar=ajustes_medida, escala=1.5, raiz=".cel-topo, #tela-server .server-coluna, #voz, .cel-abas"),
    # O retrato dos MODs diz onde a casca está: celular só com a marca do
    # celular; na larga e no desktop (os arquivos das cascas carregados, sem
    # marca), computador.
    "retrato-no-celular": Caso(levar=retrato_da_casca("celular"), aparelhos=("390",), medir=False),
    "retrato-na-larga": Caso(levar=retrato_da_casca("computador"), marca="larga", aparelhos=("1440",), medir=False),
    "retrato-no-desktop": Caso(levar=retrato_da_casca("computador"), marca="", aparelhos=("1440",), medir=False),
    # As superfícies de MOD acima da faixa e das abas (Tarefa 11; F3, 5d).
    "superficies-de-mod": Caso(levar=superficies_de_mod, raiz=".cel-topo, #voz, .cel-abas, #avisos-de-mod"),
    # As regiões de MOD que o celular declara, e a que ele não tem.
    "regioes-do-celular": Caso(levar=regioes_do_celular, aparelhos=("390",), medir=False),
    # As entradas DOS MODS: o listarNaBarra e a célula inteira.
    "listar-na-barra": Caso(levar=listar_na_barra, medir=False),
    # Cada superfície de MOD fora das áreas seguras.
    "superficies-nas-areas": Caso(levar=superficies_nas_areas, medir=False),
    # E as laterais, deitado.
    "superficies-deitado": Caso(levar=superficies_deitado, aparelhos=("deitado",), medir=False),
    "lados-das-superficies": Caso(levar=lados_das_superficies, aparelhos=("deitado",), medir=False),
    # E a que ele não tem, na casca larga, onde ela existe como no desktop.
    "status-barra-na-larga": Caso(levar=status_barra_na_larga, marca="larga", aparelhos=("1440",), medir=False),
    # A região operador.barra no alto de AJUSTES (F3, passo 8b).
    "operador-barra": Caso(levar=operador_barra, medir=False),
    # O tema de região do operador.barra nos contêineres que a casca declara.
    "regiao-do-operador": Caso(levar=regiao_do_operador, medir=False),
    # A capa de quem usa em SEU PERFIL (D-capa-1).
    "capa-do-operador": Caso(levar=capa_do_operador, medir=False),
    # O texto do sistema no maior tamanho (Tarefa 15): tudo à vista cresce.
    "texto-maior": Caso(levar=texto_maior, medir=False),
    "teclado": Caso(levar=teclado, raiz=".cel-topo, #voz, #form-mensagem"),
    "tela-larga": Caso(levar=tela_larga, aparelhos=("1280",), medir=False),
    "voltar": Caso(levar=voltar, medir=False),
    "deitado": Caso(levar=deitado, aparelhos=("deitado",), raiz="#palco, #voz"),
    # A casca larga (Tarefa 17): o computador, com a marca larga.
    "casca-larga": Caso(levar=casca_larga, marca="larga", aparelhos=("1440",), entrar=False, medir=False),
    # O gancho da pilha de inércia para a prévia do tema (D-estilo-1).
    "previa-recolhida": Caso(levar=previa_recolhida, aparelhos=("390",), medir=False),
    "previa-do-tema": Caso(levar=previa_do_tema, medir=False),
    "previa-muda-de-superficie": Caso(levar=previa_muda_de_superficie, medir=False),
    # As camadas sobre a sessão e a confirmação (Tarefa 11).
    "queda": Caso(levar=queda, medir=False),
    "alerta": Caso(levar=alerta, medir=False),
    "confirmacao": Caso(levar=confirmacao, raiz="#moderar"),
    # A entrada do celular (Tarefa 10), sobre a identidade da F4.
    "entrada": Caso(levar=entrada, entrar=False, raiz="#tela-boot"),
    # A engrenagem do início depois de um `resize` (hotfix da 0.19.1).
    "engrenagem-do-inicio": Caso(levar=engrenagem_do_inicio, entrar=False, medir=False),
    "teclado-do-nativo": Caso(levar=teclado_do_nativo, medir=False, http=True),
    "inicio-sem-texto-tecnico": Caso(levar=inicio_sem_texto_tecnico, entrar=False, medir=False, http=True),
    "entrada-desfechos": Caso(levar=entrada_desfechos, entrar=False, medir=False, http=True),
    # D-celular-3: a impressão conferida, com as frases da entrada direta, só no celular.
    "entrada-direta": Caso(levar=entrada_direta, entrar=False, medir=False),
    # Desde eae92aa4 (04/12) toda entrada vai direto à sessão: o aperto saiu.
    "entrada-sem-conferir": Caso(levar=entrada_sem_conferir, entrar=False, medir=False),
    "entrada-direta-falha": Caso(levar=entrada_direta_falha, entrar=False, medir=False),
    "entrada-espera": Caso(levar=entrada_espera, entrar=False, raiz="#tela-auth"),
    "entrada-abre-a-sessao": Caso(levar=entrada_abre_a_sessao, entrar=False, medir=False),
    "persistencia": Caso(levar=persistencia_dita, entrar=False, medir=False, http=True),
    "entrada-direta-larga": Caso(levar=entrada_direta_na_larga, marca="larga", aparelhos=("1440",), entrar=False, medir=False),
    # A escolha da casca à mão (Tarefa 18), nas duas cascas, e sem armazenamento.
    # A tela cheia da larga sai junto com a do navegador (achado da F4).
    "larga-tela-cheia": Caso(levar=larga_tela_cheia, marca="larga", aparelhos=("1440",), medir=False),
    # O microfone negado pelo navegador, nas duas cascas (achado 3).
    "microfone-negado": Caso(levar=microfone_negado, aparelhos=("390",), medir=False),
    "microfone-negado-larga": Caso(levar=microfone_negado, marca="larga", aparelhos=("1440",), medir=False),
    # A capa de uma pessoa no cartão da CHAMADA (D-capa-1).
    "capa-na-chamada": Caso(levar=capa_na_chamada, medir=False),
    # O palco dos MODs na CHAMADA (chamada.palco, c7c64814 da F3).
    "palco-de-mods": Caso(levar=palco_de_mods, raiz="#vista-chamada"),
    # A sala pessoal da F7, que o navegador não tem, nas duas cascas.
    "sala-pessoal": Caso(levar=sala_pessoal, aparelhos=("390",), medir=False),
    "sala-pessoal-larga": Caso(levar=sala_pessoal, marca="larga", aparelhos=("1440",), medir=False),
    "escolha-no-celular": Caso(levar=escolha_da_casca, aparelhos=("390",), medir=False),
    "escolha-no-computador": Caso(levar=escolha_da_casca, marca="larga", aparelhos=("1440",), medir=False),
    "escolha-sem-armazenamento": Caso(levar=escolha_sem_armazenamento, aparelhos=("390",), medir=False),
}


def rodar_caso(navegador, temporaria: pathlib.Path, saida: pathlib.Path, nome: str, caso: Caso) -> list[str]:
    falhas = []
    for tamanho in caso.aparelhos:
        aparelho = APARELHOS[tamanho]
        nucleo_nativo = None
        for tema in (None, *caso.temas):
            rotulo = f"{nome}-{tamanho}" + (f"-{tema}" if tema else "")
            pagina = montar(temporaria / rotulo, celular=True, marca=caso.marca)
            ctx = navegador.new_context(
                viewport={"width": aparelho["largura"], "height": aparelho["altura"]},
                device_scale_factor=1, is_mobile=aparelho.get("celular", True), has_touch=aparelho.get("toque", True),
                reduced_motion="reduce", locale="pt-BR",
            )
            pg = ctx.new_page()
            # Cinco segundos, e não os trinta do Playwright: nesta casca nada
            # demora tanto, e um caso que espera um nó que não vem diz isso logo.
            pg.set_default_timeout(5000)
            erros = []
            pg.on("pageerror", lambda e: erros.append(str(e)[:200]))
            # **Um arquivo da página que não chegou** diz qual, e por quê. Sem
            # isto, um script que a cópia servida por HTTP não entregou aparecia
            # só como o erro do seguinte, que o lia («PONTE_NO_LUGAR_DO_TAURI is
            # not defined», a reprovação que a F7 guardou em 15/10).
            nao_chegaram = []
            pg.on("requestfailed", lambda r: nao_chegaram.append(f"{r.url.rsplit('/', 1)[-1]} ({r.failure})"))
            pg.on("response", lambda r: r.status >= 400 and r.url.rsplit("/", 1)[-1] not in AUSENTES_NA_COPIA
                  and nao_chegaram.append(f"{r.url.rsplit('/', 1)[-1]} (HTTP {r.status})"))
            servindo = contextlib.ExitStack()
            if caso.http or navegador.browser_type.name == "webkit":
                origem = servindo.enter_context(servida(pagina.parent))
                pg.goto(f"{origem}/{pagina.name}")
            else:
                pg.goto(f"file://{pagina}")
            if caso.entrar:
                entrar(pg)
            pg.evaluate(
                f"""document.documentElement.style.setProperty('--cel-seguro-topo', '{aparelho['topo']}px');
                    document.documentElement.style.setProperty('--cel-seguro-pe', '{aparelho['pe']}px');"""
            )
            if caso.escala != 1.0:
                pg.evaluate(f"document.documentElement.style.setProperty('--cel-escala', '{caso.escala}')")
            if tema:
                aplicar_tema(pg, tema)
            # Um caso que estoura reprova com o motivo, e não derruba a bancada.
            # O mais comum é a página ter saído (um voltar que passou da
            # sessão): sem ela não há o que medir nem fotografar.
            try:
                motivos = caso.levar(pg)
                estourou = False
            except ErroDoPlaywright as erro:
                estourou = True
                try:
                    saiu = pg.evaluate("typeof window.__SEELE_HISTORICO") == "undefined"
                except ErroDoPlaywright:
                    saiu = True
                motivos = (["a página saiu da sessão no meio do caso: um voltar foi além dela"] if saiu
                           else [f"o caso estourou: {str(erro).splitlines()[0][:200]}"])
            if not estourou:
                pg.wait_for_timeout(250)
                pg.screenshot(path=saida / f"{rotulo}.png", animations="disabled")
            if caso.medir and not estourou:
                m = pg.evaluate(MEDIR, [aparelho["topo"], aparelho["pe"], caso.raiz])
                m["nucleo"] = pg.evaluate(NUCLEO)
                (saida / f"{rotulo}.json").write_text(json.dumps(m, ensure_ascii=False, indent=2))
                motivos += reprovacoes(m, aparelho, so_nucleo=tema == "hostil" or str(tema).startswith("acento-"))
                if tema is None:
                    nucleo_nativo = m["nucleo"]
                else:
                    for id_, n in m["nucleo"].items():
                        nativo = (nucleo_nativo or {}).get(id_)
                        chaves = ("cor", "fundo", "borda", "emVolta") if id_.startswith("voz-") else ("cor", "fundo", "borda")
                        if nativo and {k: n[k] for k in chaves} != {k: nativo[k] for k in chaves}:
                            motivos.append(f"{id_} mudou com o tema: {n} contra {nativo}")
            if nao_chegaram:
                motivos.append(f"arquivos da página que não chegaram: {nao_chegaram}")
            if erros:
                motivos.append(f"erros de script: {erros}")
            ctx.close()
            servindo.close()
            print(f"{rotulo}: " + ("passa" if not motivos else "REPROVA"))
            falhas += [f"{rotulo}: {motivo}" for motivo in motivos]
    return falhas


def main() -> int:
    argumentos = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    argumentos.add_argument("saida", type=pathlib.Path)
    argumentos.add_argument("--so", default=None, help="g3, ou o nome de um caso de CASOS")
    # Os casos rodam no Chromium (o motor do WebView do Android e do WebView2);
    # `--motor webkit` os repete no WebKit (o do Safari do iPhone e do
    # WKWebView), para o que precisa valer nos dois.
    argumentos.add_argument("--motor", choices=("chromium", "webkit"), default="chromium")
    opcoes = argumentos.parse_args()
    if opcoes.so and opcoes.so != "g3" and opcoes.so not in CASOS:
        argumentos.error(f"não há caso {opcoes.so!r}; os casos são: g3, {', '.join(CASOS)}")
    opcoes.saida.mkdir(parents=True, exist_ok=True)

    falhas = []
    with tempfile.TemporaryDirectory() as t, sync_playwright() as p:
        temporaria = pathlib.Path(t)
        if opcoes.so in (None, "g3"):
            falhas += g3(p, opcoes.saida, temporaria / "g3")
        casos = {k: v for k, v in CASOS.items() if opcoes.so in (None, k)}
        if casos:
            navegador = getattr(p, opcoes.motor).launch()
            for nome, caso in casos.items():
                falhas += rodar_caso(navegador, temporaria / "casos", opcoes.saida, nome, caso)
            navegador.close()

    for falha in falhas:
        print("REPROVA", falha)
    if not falhas:
        print(f"\na bancada passa; as fotos estão em {opcoes.saida}")
    return 1 if falhas else 0


if __name__ == "__main__":
    sys.exit(main())
