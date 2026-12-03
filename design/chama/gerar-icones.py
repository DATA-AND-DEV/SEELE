#!/usr/bin/env python3
"""Gera a marca e os ícones do SEELE a partir da Chama (ADR 0078).

    python3 design/chama/gerar-icones.py              # escreve no repositório
    python3 design/chama/gerar-icones.py SAIDA/       # escreve numa pasta, com a folha de conferência

Ferramenta de humano, rodada quando a Chama muda; **não** entra em build nem em
CI. Precisa de macOS (`iconutil`), de Pillow e, para a assinatura, de fontTools
com brotli. O que o build usa são os arquivos que isto escreve, e eles estão
versionados.

# De onde vem o desenho

A Chama oficial é a do site (`src/prototipos/logo/Mascote.tsx`, função
`Chama`, e o pacote que `scripts/gerar-icone-chama.mjs` escreve em
`public/marca/icone-app/`), conferida igual ao protótipo da interface
aprovado pelo dono (`src/prototipos/interface/marca/chama.svg`). A geometria
abaixo é aquela, letra por letra, num quadro de 64: a coroa (um caminho), o
corpo (uma elipse), e o rosto. Os SVGs de `design/chama/` saem daqui com o
mesmo texto dos do site, e `apps/seele-app/tests/marca.rs` confere a geometria.

# O rosto muda com o tamanho, e a regra é a do site

- **completo** (48 px e acima): esclera, pupila e o brilho;
- **pontos** (de 17 a 32 px): só as pupilas, maiores (raio 4,1), sem esclera —
  a 32 px a esclera e o brilho viram meio pixel de cinza e a Chama fica cega;
- **nenhum** (16 px e abaixo): só a silhueta, coroa e corpo. A 16 px um olho
  de 2 px é uma sujeira, e a silhueta lê sozinha.

Cada tamanho é rasterizado por conta própria com o rosto da sua faixa, nunca
reduzido do maior.

# Enquadramento, por sistema (as regras da 1.2, com a placa do site)

- **macOS** (`icon.icns`): placa grafite (`#14151B`, a do ladrilho do site) em
  superelipse de 824 num quadro de 1024, transparente fora (a grade da Apple; o
  macOS não recorta), e a Chama dentro dela na escala do ladrilho do site.
- **Windows e Linux** (`icon.ico`, PNGs): a Chama sozinha, fundo transparente,
  no quadro inteiro (o «símbolo solto» do site).
- **Lombada do instalador** (`marca-instalador.bmp`, 52x52, 24 bits): a Chama
  sobre o painel `#202127` do instalador, sem canal alfa (o NSIS não tem). O
  painel é a cor que `instalador.nsh` pinta em volta, e não é da marca.
- **Página e celular** (`ui/icone-*.png`): opacos, quadrado grafite cheio,
  porque o iOS recorta os cantos sozinho e pinta transparência de preto (o
  `apple-touch-icon` do site).

Escreve a mesma árvore do repositório:
  design/chama/{chama,chama-pontos,chama-muda,assinatura}.svg
  apps/seele-app/ui/marca-{simbolo,muda,assinatura}.svg   (cópias: a CSP do app só aceita 'self')
  apps/seele-app/icons/{32x32,128x128,128x128@2x,icon}.png, icon.ico, icon.icns
  apps/seele-app/marca-instalador.bmp
  apps/seele-app/ui/icone-{180,192,512}.png, favicon.ico

Rasterização: cada camada de cor é desenhada a uma resolução de pelo menos
4096 px de lado (as curvas da coroa achatadas em 48 segmentos por trecho) e
reduzida por média de área (BOX). É a cobertura de área de cada pixel, sem
navegador no meio: o mesmo arquivo sai igual em qualquer máquina.
"""
import io
import math
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageDraw

RAIZ = pathlib.Path(__file__).resolve().parents[2]
AQUI = RAIZ / "design/chama"

# ---------------------------------------------------------------- a Chama

COR = {
    "chama": "#E0560F",
    "olho": "#FFF8EF",
    "pupila": "#1C1410",
    "grafite": "#14151B",
}
PAINEL_INSTALADOR = (0x20, 0x21, 0x27)  # #202127, o painel que o instalador pinta em volta (--seele-negro-painel)
TINTA_DO_NOME = "#F3F1FF"       # o texto claro da Frequência, sobre o grafite

COROA = ("M13.5 36C13 28 17.5 22 22 17c2.5-3 3.5-6 3-10 4.5 3 7 7.5 7.5 12"
         "C34 14 38 9.5 44 6c-1 5 0 9 2.5 13 3 4.5 5 10 4 17Z")
CORPO = (32, 42, 20, 18)        # cx, cy, rx, ry
OLHOS = (25.5, 38.5)            # x de cada olho


def formas(rosto):
    """A Chama em camadas de cor: [(cor, [forma, ...]), ...] no quadro de 64.

    Uma forma é ("caminho", d) ou ("elipse", cx, cy, rx, ry). Coroa e corpo são
    uma camada só, para a junção dos dois não ganhar costura na redução."""
    camadas = [(COR["chama"], [("caminho", COROA), ("elipse",) + CORPO])]
    if rosto == "pontos":
        camadas.append((COR["pupila"], [("elipse", x + .3, 42.1, 4.1, 4.1) for x in OLHOS]))
    elif rosto == "completo":
        camadas.append((COR["olho"], [("elipse", x, 43, 4.4, 5.2) for x in OLHOS]))
        camadas.append((COR["pupila"], [("elipse", x + .3, 42.1, 2.3, 2.3) for x in OLHOS]))
        camadas.append((COR["olho"], [("elipse", round(x + .3 - .874, 3), 41.134, .782, .782)
                                      for x in OLHOS]))
    elif rosto != "nenhum":
        raise ValueError(rosto)
    return camadas


def rosto_para(px):
    return "nenhum" if px <= 16 else "pontos" if px <= 32 else "completo"


# ---------------------------------------------------------------- os SVGs

def _num(v):
    return f"{v:g}" if not isinstance(v, str) else v


def svg_da_chama(rosto):
    """O texto exato do site: `svg(solto(rosto), 'SEELE')`."""
    partes = []
    for cor, lista in formas(rosto):
        for f in lista:
            if f[0] == "caminho":
                partes.append(f'<path fill="{cor}" d="{f[1]}"/>')
            else:
                _, cx, cy, rx, ry = f
                if rx == ry and (cx, cy) != CORPO[:2]:
                    r = ".782" if rx == .782 else _num(rx)
                    cxs = f"{cx:.3f}" if rx == .782 else _num(cx)
                    partes.append(f'<circle fill="{cor}" cx="{cxs}" cy="{_num(cy)}" r="{r}"/>')
                else:
                    partes.append(f'<ellipse fill="{cor}" cx="{_num(cx)}" cy="{_num(cy)}" '
                                  f'rx="{_num(rx)}" ry="{_num(ry)}"/>')
    # O site intercala esclera, pupila e brilho olho a olho; a ordem de pintura
    # tem de ser a dele para o texto sair igual.
    if rosto == "completo":
        corpo, olhos = partes[:2], partes[2:]
        n = len(OLHOS)
        partes = corpo + [olhos[k + i * n] for k in range(n) for i in range(3)]
    corpo = "".join(partes)
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" role="img" aria-label="SEELE">\n'
            '<title>SEELE</title>\n'
            f'<g transform="translate(32 32) scale(1.148) translate(-32 -33)">{corpo}</g>\n'
            '</svg>\n')


def cabecalho(texto):
    return "<!-- " + texto.strip().replace("--", "—") + " -->\n"


CAB_SIMBOLO = """SEELE · a Chama (ADR 0078). O símbolo inteiro, com o rosto: coroa, corpo,
     esclera, pupila e brilho, no quadro de 64. É o símbolo oficial do site, o
     mesmo texto de `public/marca/icone-app/chama.svg` de lá. Gerado por
     `design/chama/gerar-icones.py`. NÃO editar à mão."""
CAB_PONTOS = """SEELE · a Chama da faixa de 17 a 32 px (ADR 0078): só as pupilas, maiores.
     A 32 px a esclera e o brilho viram meio pixel de cinza; as pupilas de raio
     4,1 ainda dão dois olhos. Gerado por `design/chama/gerar-icones.py`."""
CAB_MUDA = """SEELE · a Chama muda (ADR 0078): só a silhueta, coroa e corpo, para a faixa
     de 16 px. É o favicon: na aba um olho de 2 px é sujeira, e a silhueta lê
     sozinha. O mesmo texto do `favicon.svg` do site. Gerado por
     `design/chama/gerar-icones.py`. NÃO editar à mão."""
CAB_ASSINATURA = """SEELE · assinatura (ADR 0078). A Chama mais o nome SEELE em Inter Tight, em
     contorno: SEE a 780 e LE a 510, como o nome do site. Nome a 0,8 do lado da
     Chama e respiro de 1/3, a proporção do topo do protótipo (Chama de 30 px,
     nome de 24 px, vão de 10 px). Gerado por `design/chama/gerar-icones.py` a
     partir de `design/chama/fontes/inter-tight-latin.woff2`. NÃO editar à mão."""


def svg_da_assinatura():
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer

    fonte = AQUI / "fontes/inter-tight-latin.woff2"
    tamanho = 64 * 24 / 30          # o nome a 24 px ao lado de uma Chama de 30
    respiro = 64 * 10 / 30
    caminhos, x = [], 64 + respiro
    for texto, peso in (("SEE", 780), ("LE", 510)):
        f = instancer.instantiateVariableFont(TTFont(fonte), {"wght": peso})
        em = f["head"].unitsPerEm
        k = tamanho / em
        if not caminhos:
            altura_da_caixa = f["OS/2"].sCapHeight * k
            # O centro da caixa alta no centro óptico da Chama (y = 33 no quadro).
            base = 33 + altura_da_caixa / 2
        glifos, mapa = f.getGlyphSet(), f.getBestCmap()
        d = []
        for letra in texto:
            nome = mapa[ord(letra)]
            caneta = SVGPathPen(glifos, lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
            glifos[nome].draw(TransformPen(caneta, (k, 0, 0, -k, x, base)))
            d.append(caneta.getCommands())
            x += glifos[nome].width * k
        caminhos.append(f'<path fill="{TINTA_DO_NOME}" d="{"".join(d)}"/>')
    largura = math.ceil(x + 1)
    chama = svg_da_chama("completo").split("\n")[2]
    return ('<svg xmlns="http://www.w3.org/2000/svg" '
            f'viewBox="0 0 {largura} 64" width="{largura}" height="64" role="img" aria-label="SEELE">\n'
            '<title>SEELE</title>\n'
            f'{chama}\n' + "\n".join(caminhos) + "\n</svg>\n")


# ---------------------------------------------------------------- o raster

def _fichas(d):
    return re.findall(r"[MmCcZz]|-?(?:\d+\.\d*|\.\d+|\d+)", d)


def poligonos(d, passos=48):
    """O caminho (M, C, c e Z só) achatado em polígonos no quadro de 64."""
    f, i, cmd = _fichas(d), 0, None
    x = y = 0.0
    todos, atual = [], []

    def num():
        nonlocal i
        v = float(f[i]); i += 1
        return v

    while i < len(f):
        if re.fullmatch(r"[A-Za-z]", f[i]):
            cmd = f[i]; i += 1
            if cmd in "Zz":
                if atual:
                    todos.append(atual)
                atual = []
                continue
        if cmd == "M":
            x, y = num(), num()
            atual = [(x, y)]
            cmd = "L"
        elif cmd in "Cc":
            pts = [num() for _ in range(6)]
            if cmd == "c":
                pts = [pts[k] + (x if k % 2 == 0 else y) for k in range(6)]
            p0, p1, p2, p3 = (x, y), pts[0:2], pts[2:4], pts[4:6]
            for s in range(1, passos + 1):
                t = s / passos
                u = 1 - t
                atual.append((u**3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t**3 * p3[0],
                              u**3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t**3 * p3[1]))
            x, y = p3
        else:
            raise SystemExit(f"comando de caminho não suportado: {cmd}")
    if atual:
        todos.append(atual)
    return todos


def superelipse(desenho, cx, cy, lado):
    """A placa do macOS: |x/a|^5 + |y/a|^5 = 1, linha a linha."""
    r = lado / 2
    for yy in range(int(cy - r), int(math.ceil(cy + r)) + 1):
        dy = abs((yy + 0.5 - cy) / r)
        if dy >= 1:
            continue
        meia = (1 - dy ** 5) ** (1 / 5) * r
        desenho.line([(cx - meia, yy), (cx + meia - 1, yy)], fill=255)


def raster(lado, camadas_px, fundo=(0, 0, 0, 0)):
    """camadas_px: [(cor, transformar, formas)] com `transformar(x, y)` do quadro
    de 64 para pixel do quadro de `lado`. Cada camada vira cobertura de área."""
    f = max(4, 4096 // lado)
    grande = lado * f
    img = Image.new("RGBA", (lado, lado), fundo)
    for cor, transformar, lista in camadas_px:
        m = Image.new("L", (grande, grande), 0)
        d = ImageDraw.Draw(m)
        for forma in lista:
            if forma[0] == "superelipse":
                _, cx, cy, l = forma
                superelipse(d, cx * f, cy * f, l * f)
            elif forma[0] == "retangulo":
                d.rectangle([0, 0, grande - 1, grande - 1], fill=255)
            elif forma[0] == "caminho":
                for poli in poligonos(forma[1]):
                    d.polygon([tuple(c * f for c in transformar(*p)) for p in poli], fill=255)
            else:
                _, cx, cy, rx, ry = forma
                (x0, y0), (x1, y1) = transformar(cx - rx, cy - ry), transformar(cx + rx, cy + ry)
                d.ellipse([x0 * f, y0 * f, x1 * f, y1 * f], fill=255)
        cobertura = m.resize((lado, lado), Image.BOX)
        camada = Image.new("RGBA", (lado, lado), cor_rgba(cor))
        camada.putalpha(cobertura)
        img.alpha_composite(camada)
    return img


def cor_rgba(cor):
    if isinstance(cor, tuple):
        return cor + (255,) if len(cor) == 3 else cor
    h = cor.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4)) + (255,)


def escala_em(centro_destino, e, k):
    """(p − (32, 33))·e + centro, em unidades de 64, vezes k px por unidade."""
    cx, cy = centro_destino
    return lambda x, y: (((x - 32) * e + cx) * k, ((y - 33) * e + cy) * k)


def chama_solta(lado, rosto=None):
    """Windows/Linux e favicon: o «símbolo solto» do site, fundo transparente."""
    rosto = rosto or rosto_para(lado)
    t = escala_em((32, 32), 1.148, lado / 64)
    return raster(lado, [(c, t, l) for c, l in formas(rosto)])


def chama_no_mac(lado):
    """Placa grafite em superelipse (824 em 1024), transparente fora, e a Chama
    na escala do ladrilho do site (0,8 com rosto; 0,9 e 0,96 nas faixas miúdas)."""
    rosto = rosto_para(lado)
    placa = lado * 824 / 1024
    folga = (lado - placa) / 2
    e = {"nenhum": .96, "pontos": .9, "completo": .8}[rosto]
    k = placa / 64

    def t(x, y):
        return (folga + ((x - 32) * e + 32) * k, folga + ((y - 33) * e + 32.6) * k)

    return raster(lado, [(COR["grafite"], None, [("superelipse", lado / 2, lado / 2, placa)])]
                  + [(c, t, l) for c, l in formas(rosto)])


def chama_em_placa_quadrada(lado):
    """Página e celular: o `apple-touch-icon` do site, quadrado grafite cheio e
    a Chama a 0,74. Opaco: o iOS recorta os cantos e pinta transparência de preto."""
    t = escala_em((32, 32.6), .74, lado / 64)
    return raster(lado, [(COR["grafite"], None, [("retangulo",)])]
                  + [(c, t, l) for c, l in formas("completo")])


# ---------------------------------------------------------------- a escrita

def bmp24(img, destino, fundo):
    q = Image.new("RGB", img.size, fundo)
    q.paste(img, (0, 0), img)
    q.save(destino, format="BMP")


def escrever_lombada(destino):
    """A lombada do instalador do Windows: a Chama solta de 48 px sobre o
    painel, num quadro de 52, em 24 bits. Também é o que
    `empacotar/marca-do-instalador.py` chama, para haver uma lombada só."""
    lomb = Image.new("RGBA", (52, 52), PAINEL_INSTALADOR + (255,))
    lomb.alpha_composite(chama_solta(48), (2, 2))
    bmp24(lomb, destino, PAINEL_INSTALADOR)


def conferir(saida):
    """Reprova antes de dar por pronto: o .ico traz os sete tamanhos, o .icns
    existe, os PNGs são RGBA, e a Chama lê nas faixas miúdas — a 32 px os dois
    olhos (pupilas escuras dentro do corpo) e a 16 px a silhueta sem olho."""
    icons = saida / "apps/seele-app/icons"
    ico = (icons / "icon.ico").read_bytes()
    n = int.from_bytes(ico[4:6], "little")
    if ico[:4] != b"\0\0\1\0" or n != 7:
        raise SystemExit(f"icon.ico com {n} imagens")
    fav = (saida / "apps/seele-app/ui/favicon.ico").read_bytes()
    if fav[:4] != b"\0\0\1\0" or int.from_bytes(fav[4:6], "little") != 3:
        raise SystemExit("favicon.ico sem os três tamanhos")
    if (icons / "icon.icns").read_bytes()[:4] != b"icns":
        raise SystemExit("icon.icns inválido")
    for nome in ("32x32.png", "128x128.png", "128x128@2x.png", "icon.png"):
        if (icons / nome).read_bytes()[25] != 6:
            raise SystemExit(f"{nome} não é RGBA")

    def escuros(img):
        return sum(1 for r, g, b, a in img.get_flattened_data() if a > 200 and r + g + b < 200)

    a32 = Image.open(icons / "32x32.png").convert("RGBA")
    if a32.getpixel((0, 0))[3] != 0 or a32.getpixel((31, 31))[3] != 0:
        raise SystemExit("32x32.png não tem os cantos transparentes")
    if escuros(a32) < 6:
        raise SystemExit("a 32 px a Chama ficou sem olhos")
    a16 = chama_solta(16)
    if escuros(a16) != 0:
        raise SystemExit("a 16 px sobrou rosto na silhueta")


def escrever_svgs(saida):
    destino = saida / "design/chama"
    ui = saida / "apps/seele-app/ui"
    destino.mkdir(parents=True, exist_ok=True)
    ui.mkdir(parents=True, exist_ok=True)
    arquivos = {
        "chama.svg": cabecalho(CAB_SIMBOLO) + svg_da_chama("completo"),
        "chama-pontos.svg": cabecalho(CAB_PONTOS) + svg_da_chama("pontos"),
        "chama-muda.svg": cabecalho(CAB_MUDA) + svg_da_chama("nenhum"),
        "assinatura.svg": cabecalho(CAB_ASSINATURA) + svg_da_assinatura(),
    }
    for nome, texto in arquivos.items():
        (destino / nome).write_text(texto, encoding="utf-8")
    for origem, servida in (("chama.svg", "marca-simbolo.svg"),
                            ("chama-muda.svg", "marca-muda.svg"),
                            ("assinatura.svg", "marca-assinatura.svg")):
        shutil.copyfile(destino / origem, ui / servida)


def main():
    if len(sys.argv) == 1:
        saida = RAIZ
    elif len(sys.argv) == 2:
        saida = pathlib.Path(sys.argv[1])
    else:
        print(__doc__.strip().splitlines()[2], file=sys.stderr)
        return 2
    icons = saida / "apps/seele-app/icons"
    ui = saida / "apps/seele-app/ui"
    icons.mkdir(parents=True, exist_ok=True)
    ui.mkdir(parents=True, exist_ok=True)

    escrever_svgs(saida)

    # Windows/Linux: PNGs RGBA e o .ico com 7 tamanhos.
    for nome, lado in [("32x32.png", 32), ("128x128.png", 128),
                       ("128x128@2x.png", 256), ("icon.png", 512)]:
        chama_solta(lado).save(icons / nome)
    tamanhos_ico = [16, 24, 32, 48, 64, 128, 256]
    imagens = [chama_solta(t) for t in tamanhos_ico]
    imagens[-1].save(icons / "icon.ico", format="ICO",
                     sizes=[(t, t) for t in tamanhos_ico], append_images=imagens[:-1])

    # macOS: .icns pelo iconutil, cada tamanho rasterizado por conta própria.
    with tempfile.TemporaryDirectory() as t:
        iset = pathlib.Path(t) / "icon.iconset"
        iset.mkdir()
        for b in [16, 32, 128, 256, 512]:
            chama_no_mac(b).save(iset / f"icon_{b}x{b}.png")
            chama_no_mac(b * 2).save(iset / f"icon_{b}x{b}@2x.png")
        subprocess.run(["iconutil", "-c", "icns", str(iset), "-o",
                        str(icons / "icon.icns")], check=True)

    # Instalador do Windows: lombada 52x52, 24 bits, sobre o painel.
    escrever_lombada(saida / "apps/seele-app/marca-instalador.bmp")

    # Página e celular.
    for lado in (180, 192, 512):
        chama_em_placa_quadrada(lado).save(ui / f"icone-{lado}.png")

    # O `favicon.ico` da página, para o navegador que não lê o favicon em SVG
    # e pede `/favicon.ico` por conta própria (o Safari antes do 26). Os três
    # tamanhos do site, cada um com o rosto da sua faixa: silhueta a 16,
    # pupilas a 32, rosto inteiro a 48.
    favicons = [chama_solta(t) for t in (16, 32, 48)]
    favicons[-1].save(ui / "favicon.ico", format="ICO",
                      sizes=[(16, 16), (32, 32), (48, 48)], append_images=favicons[:-1])

    conferir(saida)
    if saida != RAIZ:
        folha(saida)
    print("ok:", saida)
    return 0


def folha(saida):
    """A folha de conferência (só fora do repositório): a linha de cima é o
    tamanho real; a de baixo, cada tamanho miúdo ampliado por vizinho, para o
    olho ver o pixel."""
    cinza = (128, 128, 128, 255)
    f = Image.new("RGBA", (1700, 1180), cinza)
    f.alpha_composite(chama_no_mac(512), (10, 10))
    x = 540
    for lado in (256, 128, 64, 48, 32, 24, 16):
        f.alpha_composite(chama_solta(lado), (x, 10)); x += lado + 10
    x = 540
    for lado in (256, 128, 64, 32, 16):
        f.alpha_composite(chama_no_mac(lado), (x, 290)); x += lado + 10
    f.alpha_composite(Image.open(saida / "apps/seele-app/marca-instalador.bmp").convert("RGBA"), (1300, 290))
    f.alpha_composite(chama_em_placa_quadrada(192), (1380, 290))
    x = 10
    for lado, zoom in ((16, 16), (32, 8), (48, 5)):
        f.alpha_composite(chama_solta(lado).resize((lado * zoom, lado * zoom), Image.NEAREST), (x, 560))
        x += lado * zoom + 20
    for lado, zoom in ((16, 16), (32, 8)):
        f.alpha_composite(chama_no_mac(lado).resize((lado * zoom, lado * zoom), Image.NEAREST), (x, 560))
        x += lado * zoom + 20
    f.save(saida / "previa.png")


if __name__ == "__main__":
    raise SystemExit(main())
