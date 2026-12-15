#!/usr/bin/env python3
"""Gera o ícone do app do iOS (casco do celular) a partir da Chama.

    python3 design/chama/gerar-icones-ios.py

Ferramenta de humano, como o `gerar-icones.py` ao lado, de onde vêm a
geometria, as cores e a rasterização: aqui só muda o destino. O
`cargo tauri ios init` deixou em `gen/apple` o ícone padrão do Tauri, e o app
saía com ele em vez da Chama do desktop.

Enquadramento: o do «página e celular» do gerador (o `apple-touch-icon` do
site): quadrado grafite cheio, opaco, a Chama a 0,74. O iOS recorta os cantos
sozinho e pinta transparência de preto, por isso não há canal alfa. O rosto
segue a regra do tamanho (`rosto_para`): completo de 48 px para cima, só as
pupilas até 32 px. Cada arquivo é rasterizado no seu tamanho, nunca reduzido.

Escreve os PNGs que o `Contents.json` do conjunto já lista, sem mudar a lista.
"""
import importlib.util
import json
import pathlib

AQUI = pathlib.Path(__file__).resolve().parent
RAIZ = AQUI.parents[1]
CONJUNTO = RAIZ / "apps/seele-app/celular/gen/apple/Assets.xcassets/AppIcon.appiconset"

_spec = importlib.util.spec_from_file_location("gerar_icones", AQUI / "gerar-icones.py")
g = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(g)


def icone(lado):
    rosto = g.rosto_para(lado)
    t = g.escala_em((32, 32.6), .74, lado / 64)
    img = g.raster(lado, [(g.COR["grafite"], None, [("retangulo",)])]
                   + [(c, t, l) for c, l in g.formas(rosto)])
    return img.convert("RGB")  # sem alfa: a App Store e o iOS exigem opaco


def main():
    lista = json.loads((CONJUNTO / "Contents.json").read_text())["images"]
    for item in lista:
        pontos = float(item["size"].split("x")[0])
        lado = round(pontos * int(item["scale"].rstrip("x")))
        icone(lado).save(CONJUNTO / item["filename"], optimize=True)
        print(f'{item["filename"]}: {lado} px, rosto {g.rosto_para(lado)}')


if __name__ == "__main__":
    main()
