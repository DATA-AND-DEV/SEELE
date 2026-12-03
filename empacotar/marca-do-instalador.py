#!/usr/bin/env python3
"""Escreve a lombada do instalador do Windows (`marca-instalador.bmp`) com a Chama.

    python3 empacotar/marca-do-instalador.py [apps/seele-app/marca-instalador.bmp]

# Quem desenha não é mais este arquivo

Este arquivo desenhava ele mesmo o símbolo de dois nós, em Python puro, num
`.bmp` de 52 × 52. Desde a 1.2 quem escreve a lombada é o gerador da marca, e
desde o ADR 0078 a marca é a Chama: o desenho de cá ficou para trás e, rodado,
teria posto os dois nós de volta no instalador.

Agora ele **delega**: chama as mesmas funções de `design/chama/gerar-icones.py`
que escrevem a lombada quando o gerador roda inteiro (a Chama solta de 48 px,
com o rosto da faixa dela, sobre o painel do instalador, em 24 bits). Uma
lombada só, de um desenho só. Para regerar a marca inteira, rode o gerador; este
arquivo fica para quem só precisa da lombada, e para o caminho que o
`apps/seele-instalador` cita.

# Por que o `.bmp` é gerado, e não exportado à mão

Continua valendo: o NSIS e o instalador próprio só desenham `.bmp`, e um `.bmp`
é opaco. Uma marca exportada de um `.png` com transparência chega com o fundo
que o exportador achou e fica com uma auréola em volta, sobre o painel. Gerando,
o fundo é o próprio painel e não há o que compor.

O que mudou é a dependência: o gerador usa Pillow (só Pillow para a lombada; o
`iconutil` e o `fontTools` são do resto do gerador, que aqui não roda).
"""

import importlib.util
import pathlib
import sys

# Importar o gerador não deixa `__pycache__` dentro de `design/chama/`.
sys.dont_write_bytecode = True

RAIZ = pathlib.Path(__file__).resolve().parents[1]
GERADOR = RAIZ / "design/chama/gerar-icones.py"
PADRAO = RAIZ / "apps/seele-app/marca-instalador.bmp"


def carregar_o_gerador():
    especie = importlib.util.spec_from_file_location("gerar_icones_da_chama", GERADOR)
    if especie is None or especie.loader is None:
        raise SystemExit(f"não achei o gerador da marca em {GERADOR}")
    modulo = importlib.util.module_from_spec(especie)
    especie.loader.exec_module(modulo)
    return modulo


def main() -> int:
    if len(sys.argv) > 2:
        print(__doc__.strip().splitlines()[2], file=sys.stderr)
        return 2
    destino = pathlib.Path(sys.argv[1]) if len(sys.argv) == 2 else PADRAO
    gerador = carregar_o_gerador()
    destino.parent.mkdir(parents=True, exist_ok=True)
    gerador.escrever_lombada(destino)
    print("ok:", destino)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
