"""O resumo da prova do casco do celular: uma linha por fase, os dois lados.

    python resumo.py <prova.jsonl> <sonda.jsonl>

Casa cada segundo da sonda (o que o Mac ouviu do celular) com a fase em que o
celular estava, pelo relógio de parede (`quando`). Por fase:

- `ida`: o que a sonda ouviu do microfone do celular, o tom de 1000 Hz
  (mediana da energia e dos blocos de saída com som por segundo);
- `volta`: o que o alto-falante do celular tocou, o tom de 440 Hz da sonda e o
  de 1700 Hz do «jogo», e quantas amostras novas chegaram por segundo;
- o que o Android disse: serviço em primeiro plano e captura silenciada.

E, nas fases com a tela do celular no ar, uma segunda tabela, do lado da sonda
(que assiste): quadros por segundo, quadros-chave, e o som da tela — o
1700 Hz do «jogo» tem de aparecer, e o 440 Hz da própria sonda (que o celular
está tocando no alto-falante) não. A sonda não ouve a própria voz, e a do
celular é 1000 Hz: 440 e 1700 no que ela ouve só vêm do som da tela.

Um seno de amplitude a dá energia perto de a²/4: o 0,3 da injeção dá ~0,02.
"""

import json
import sys
from collections import OrderedDict


def mediana(valores):
    valores = sorted(v for v in valores if v is not None)
    return valores[len(valores) // 2] if valores else None


def main():
    celular = [json.loads(l) for l in open(sys.argv[1], encoding="utf-8") if l.strip()]
    sonda = [json.loads(l) for l in open(sys.argv[2], encoding="utf-8") if '"quando"' in l]
    marcos = [(l["quando"], l["fase"]) for l in celular]
    if not marcos:
        raise SystemExit("prova vazia")

    def fase_em(quando):
        atual = None
        for inicio, nome in marcos:
            if inicio <= quando:
                atual = nome
        return atual

    fases = OrderedDict()
    for linha in celular:
        if "fala_e440" in linha:
            fases.setdefault(linha["fase"], {"celular": [], "sonda": []})["celular"].append(linha)
    for linha in sonda:
        nome = fase_em(linha["quando"])
        if nome in fases:
            fases[nome]["sonda"].append(linha)

    print(f"{'fase':18s} {'ida e1000':>10s} {'blocos/s':>8s} | {'volta e440':>10s} {'e1700':>9s} {'novas/s':>7s} | serviço  silenciada")
    for nome, lados in fases.items():
        c, s = lados["celular"], lados["sonda"]
        ida = mediana([l["e1000"] for l in s])
        blocos = mediana([l["blocos_com_som"] for l in s])
        e440 = mediana([l["fala_e440"] for l in c])
        e1700 = mediana([l["fala_e1700"] for l in c])
        novas = mediana([l.get("fala_amostras_novas") for l in c])
        servico = all(l["servico_em_primeiro_plano"] for l in c)
        silenciada = sorted({str(l["captura_silenciada"]) for l in c})
        print(
            f"{nome:18s} {ida if ida is not None else float('nan'):10.5f} {blocos if blocos is not None else -1:8d} | "
            f"{e440:10.6f} {e1700:9.6f} {novas if novas is not None else -1:7d} | "
            f"{'sim' if servico else 'NÃO':8s} {'/'.join(silenciada)}"
        )

    com_tela = [(nome, lados["sonda"]) for nome, lados in fases.items()
                if any(l.get("tela") for l in lados["sonda"])]
    if com_tela:
        print()
        print(f"{'fase (tela)':18s} {'quadros/s':>9s} {'chaves':>6s} | {'som e1700':>9s} {'som e440 máx':>12s} | abertura")
        for nome, s in com_tela:
            quadros = mediana([l.get("quadros", 0) for l in s])
            chaves = sum(l.get("chaves", 0) for l in s)
            e1700 = mediana([l.get("e1700", 0.0) for l in s])
            e440 = max(l.get("e440", 0.0) for l in s)
            abertura = next((l["abertura"].split(" | ")[0] for l in s if l.get("abertura")), "")
            print(f"{nome:18s} {quadros:9d} {chaves:6d} | {e1700:9.6f} {e440:12.6f} | {abertura}")


if __name__ == "__main__":
    main()
