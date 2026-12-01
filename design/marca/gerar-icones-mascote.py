#!/usr/bin/env python3
"""Gera os ícones do SEELE (macOS, Windows, instalador, página) a partir do
mascote, `design/marca/mascote.svg`: pixel art numa grade inteira de 32 (só
M/H/V/h/v/z e fill). O mestre é o `SimboloMascote` do site, o mesmo desenho do
favicon de lá, conferido a 16, 32 e 180 px.

    python3 design/marca/gerar-icones-mascote.py            # escreve no repositório
    python3 design/marca/gerar-icones-mascote.py MESTRE.svg SAIDA/

Ferramenta de humano, rodada quando o mascote muda; **não** entra em build nem
em CI. Precisa de macOS (`iconutil`) e de Pillow. O que o build usa são os
arquivos que isto escreve, e eles estão versionados.

Enquadramento, por sistema:
- **macOS** (`icon.icns`): placa negra (#050403) em superelipse de 824 num
  quadro de 1024, transparente fora (a grade da Apple; o macOS não recorta), e o
  mascote a 20x dentro dela (640 px a 1024).
- **Windows e Linux** (`icon.ico`, PNGs): o mascote sozinho, fundo
  transparente, no quadro inteiro. A 32 px é a arte pixel a pixel.
- **Lombada do instalador** (`marca-instalador.bmp`, 52x52, 24 bits): o mascote
  sobre o painel #0A0806, sem canal alfa (o NSIS não tem).
- **Página e celular** (`ui/icone-*.png`): opacos, em placa negra, porque o iOS
  pinta transparência de preto.

Escreve a mesma árvore do repositório:
  apps/seele-app/icons/{32x32,128x128,128x128@2x,icon}.png, icon.ico, icon.icns
  apps/seele-app/marca-instalador.bmp           (lombada do instalador, 52x52, 24 bits)
  apps/seele-app/ui/icone-{180,192,512}.png     (página/celular/notificação)
  previa.png                                     (folha de conferência)

Rasterização exata: a grade é preenchida célula a célula (regra nonzero, pelo
centro da célula), ampliada por vizinho mais próximo até um múltiplo grande e
reduzida por média de área (BOX). Em escala inteira o pixel sai idêntico.
"""
import io
import math
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from PIL import Image

NEGRO = (5, 4, 3, 255)            # #050403, o negro da marca
PAINEL = (10, 8, 6)               # #0A0806, painel do instalador
GRANDE = 1024
PLACA = 824                       # superelipse da grade da Apple (como hoje)
CONTEUDO_MAC = 640                # 20x a grade de 32 dentro da placa de 824


def ler_mestre(caminho):
    raiz = ET.parse(caminho).getroot()
    vb = raiz.get("viewBox")
    if not vb:
        raise SystemExit("o mestre não tem viewBox")
    x0, y0, w, h = (float(v) for v in vb.split())
    if (x0, y0) != (0, 0) or w != int(w) or h != int(h):
        raise SystemExit(f"viewBox não inteiro: {vb}")
    caminhos = []
    for el in raiz.iter():
        tag = el.tag.split("}")[-1]
        if tag in ("svg", "title", "desc", "defs"):
            continue
        if tag == "g":
            if el.get("transform"):
                raise SystemExit("grupo com transform não suportado")
            continue
        if tag != "path":
            raise SystemExit(f"elemento não suportado no mestre: <{tag}>")
        if el.get("transform") or el.get("opacity") or el.get("stroke"):
            raise SystemExit("path com transform/opacity/stroke não suportado")
        caminhos.append((el.get("fill"), el.get("d")))
    return int(w), int(h), caminhos


def subcaminhos(d):
    fichas = re.findall(r"[MmHhVvZzLl]|-?\d*\.?\d+", d)
    i, x, y, atual, todos, cmd = 0, 0.0, 0.0, None, [], None
    while i < len(fichas):
        f = fichas[i]
        if re.fullmatch(r"[A-Za-z]", f):
            cmd = f
            i += 1
            if cmd in "Zz":
                if atual:
                    todos.append(atual)
                    x, y = atual[0]
                atual = None
                continue
        if cmd in "Mm":
            nx, ny = float(fichas[i]), float(fichas[i + 1]); i += 2
            if cmd == "m" and atual is not None or cmd == "m" and todos:
                nx, ny = x + nx, y + ny
            if atual:
                todos.append(atual)
            x, y = nx, ny
            atual = [(x, y)]
            cmd = "L" if cmd == "M" else "l"
        elif cmd in "Ll":
            nx, ny = float(fichas[i]), float(fichas[i + 1]); i += 2
            if cmd == "l":
                nx, ny = x + nx, y + ny
            x, y = nx, ny; atual.append((x, y))
        elif cmd in "Hh":
            v = float(fichas[i]); i += 1
            x = x + v if cmd == "h" else v; atual.append((x, y))
        elif cmd in "Vv":
            v = float(fichas[i]); i += 1
            y = y + v if cmd == "v" else v; atual.append((x, y))
        else:
            raise SystemExit(f"comando não suportado: {cmd}")
    if atual:
        todos.append(atual)
    for s in todos:
        for (ax, ay) in s:
            if ax != int(ax) or ay != int(ay):
                raise SystemExit("coordenada fora da grade inteira")
    return todos


def enrolamento(px, py, polis):
    w = 0
    for p in polis:
        n = len(p)
        for k in range(n):
            (x1, y1), (x2, y2) = p[k], p[(k + 1) % n]
            if y1 <= py < y2 or y2 <= py < y1:
                xc = x1 + (py - y1) * (x2 - x1) / (y2 - y1)
                if xc > px:
                    w += 1 if y2 > y1 else -1
    return w


def cor(hexa):
    hexa = hexa.lstrip("#")
    if len(hexa) == 3:
        hexa = "".join(c * 2 for c in hexa)
    return tuple(int(hexa[i:i + 2], 16) for i in (0, 2, 4)) + (255,)


def grade(caminho):
    w, h, caminhos = ler_mestre(caminho)
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    px = img.load()
    for fill, d in caminhos:
        c = cor(fill)
        polis = subcaminhos(d)
        for yy in range(h):
            for xx in range(w):
                if enrolamento(xx + 0.5, yy + 0.5, polis) != 0:
                    px[xx, yy] = c
    return img


def escalar(base, lado):
    """A grade em `lado` px: inteiro → vizinho; senão vizinho a 64x + BOX."""
    w = base.width
    if lado % w == 0:
        return base.resize((lado, lado), Image.NEAREST)
    grande = base.resize((w * 64, w * 64), Image.NEAREST)
    return grande.resize((lado, lado), Image.BOX)


def superelipse(lado):
    """Máscara da placa do macOS (superelipse n=5, como o gerador atual)."""
    sobre = 4
    L = lado * sobre
    m = Image.new("L", (L, L), 0)
    px = m.load()
    r = L / 2
    for y in range(L):
        dy = abs((y + 0.5 - r) / r)
        lim = (1 - dy ** 5) ** (1 / 5) if dy < 1 else 0
        meia = int(round(lim * r))
        for x in range(int(r - meia), int(r + meia)):
            px[x, y] = 255
    return m.resize((lado, lado), Image.BOX)


def mac(base, lado):
    """Placa negra em superelipse, transparente fora, mascote centrado."""
    escala = lado / GRANDE
    placa = round(PLACA * escala)
    folga = (lado - placa) // 2
    quadro = Image.new("RGBA", (lado, lado), (0, 0, 0, 0))
    fundo = Image.new("RGBA", (placa, placa), NEGRO)
    quadro.paste(fundo, (folga, folga), superelipse(placa))
    conteudo = round(CONTEUDO_MAC * escala)
    m = escalar(base, conteudo)
    o = (lado - conteudo) // 2
    quadro.alpha_composite(m, (o, o))
    return quadro


def solto(base, lado):
    """Windows/Linux: o mascote sozinho, fundo transparente, quadro inteiro."""
    return escalar(base, lado)


def em_placa_quadrada(base, lado, fracao):
    """Página/celular: opaco (o iOS pinta transparência de preto)."""
    q = Image.new("RGBA", (lado, lado), NEGRO)
    c = round(lado * fracao / base.width) * base.width or round(lado * fracao)
    m = escalar(base, c)
    o = (lado - c) // 2
    q.alpha_composite(m, (o, o))
    return q


def bmp24(img, destino, fundo):
    q = Image.new("RGB", img.size, fundo)
    q.paste(img, (0, 0), img)
    q.save(destino, format="BMP")


RAIZ = pathlib.Path(__file__).resolve().parents[2]


def conferir(base, saida):
    """Reprova antes de dar por pronto: a 32 px é a grade exata, o .ico traz os
    sete tamanhos e o .icns existe."""
    icons = saida / "apps/seele-app/icons"
    a = Image.open(icons / "32x32.png").convert("RGBA")
    if a.tobytes() != base.tobytes():
        raise SystemExit("32x32.png não é a grade do mestre pixel a pixel")
    ico = (icons / "icon.ico").read_bytes()
    n = int.from_bytes(ico[4:6], "little")
    if ico[:4] != b"\0\0\1\0" or n != 7:
        raise SystemExit(f"icon.ico com {n} imagens")
    if (icons / "icon.icns").read_bytes()[:4] != b"icns":
        raise SystemExit("icon.icns inválido")
    for nome in ("32x32.png", "128x128.png", "128x128@2x.png", "icon.png"):
        if (icons / nome).read_bytes()[25] != 6:
            raise SystemExit(f"{nome} não é RGBA")


def main():
    if len(sys.argv) == 1:
        mestre, saida = RAIZ / "design/marca/mascote.svg", RAIZ
    elif len(sys.argv) == 3:
        mestre, saida = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    else:
        print(__doc__.strip().splitlines()[5], file=sys.stderr)
        return 2
    base = grade(mestre)
    icons = saida / "apps/seele-app/icons"
    ui = saida / "apps/seele-app/ui"
    icons.mkdir(parents=True, exist_ok=True)
    ui.mkdir(parents=True, exist_ok=True)

    # Windows/Linux: PNGs RGBA e o .ico com 7 tamanhos.
    for nome, lado in [("32x32.png", 32), ("128x128.png", 128),
                       ("128x128@2x.png", 256), ("icon.png", 512)]:
        solto(base, lado).save(icons / nome)
    tamanhos_ico = [16, 24, 32, 48, 64, 128, 256]
    # Cada tamanho vai rasterizado por conta própria, não reduzido do maior.
    imagens = [solto(base, t) for t in tamanhos_ico]
    imagens[-1].save(icons / "icon.ico", format="ICO",
                     sizes=[(t, t) for t in tamanhos_ico], append_images=imagens[:-1])

    # macOS: .icns pelo iconutil, cada tamanho rasterizado por conta própria.
    with tempfile.TemporaryDirectory() as t:
        iset = pathlib.Path(t) / "icon.iconset"
        iset.mkdir()
        for b in [16, 32, 128, 256, 512]:
            mac(base, b).save(iset / f"icon_{b}x{b}.png")
            mac(base, b * 2).save(iset / f"icon_{b}x{b}@2x.png")
        subprocess.run(["iconutil", "-c", "icns", str(iset), "-o",
                        str(icons / "icon.icns")], check=True)

    # Instalador do Windows: lombada 52x52, 24 bits, sobre o painel.
    lomb = Image.new("RGBA", (52, 52), PAINEL + (255,))
    lomb.alpha_composite(escalar(base, 48), (2, 2))
    bmp24(lomb, saida / "apps/seele-app/marca-instalador.bmp", PAINEL)

    # Página e celular.
    for lado in (180, 192, 512):
        em_placa_quadrada(base, lado, 0.625).save(ui / f"icone-{lado}.png")

    conferir(base, saida)
    if saida == RAIZ:
        print("ok:", saida)
        return 0

    # Folha de conferência (só fora do repositório).
    folha = Image.new("RGBA", (1400, 620), (128, 128, 128, 255))
    folha.alpha_composite(mac(base, 512), (10, 10))
    x = 540
    for lado in (256, 128, 64, 48, 32, 24, 16):
        folha.alpha_composite(solto(base, lado), (x, 10)); x += lado + 10
    x = 540
    for lado in (256, 128, 64, 32, 16):
        folha.alpha_composite(mac(base, lado), (x, 300)); x += lado + 10
    folha.alpha_composite(Image.open(saida / "apps/seele-app/marca-instalador.bmp").convert("RGBA"), (540, 570))
    folha.alpha_composite(em_placa_quadrada(base, 192, 0.625), (1190, 300))
    folha.save(saida / "previa.png")
    print("ok:", saida)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
