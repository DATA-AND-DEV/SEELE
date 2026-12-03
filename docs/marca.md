# A marca

Normativo, como `specs/07-estetica.md`. A diferença é o alcance: o tema
governa a estética do produto — cores, densidade, tipo — e esta folha governa a
única imagem que o produto tem de si mesmo.

O **ADR 0034** tirou as duas citações do anime da imagem (o katakana `ゼーレ` e a
silhueta do plug) e pôs o símbolo de dois nós. A **1.2** pôs um mascote de pixel
art no ícone de app. O **ADR 0078** trocou as duas imagens por uma só: a
**Chama**, a mesma do site e dos protótipos aprovados da 2.0, em todo lugar onde
o produto mostra uma imagem de si.

---

## A Chama

`design/chama/chama.svg` — a fonte de todas as formas, com o mesmo texto do
pacote oficial do site (`public/marca/icone-app/chama.svg`, saído de
`scripts/gerar-icone-chama.mjs`; o desenho é a função `Chama` de
`src/prototipos/logo/Mascote.tsx`).

Uma chama laranja de duas pontas, com dois olhos. Geometria, num quadro de 64:

| Parte | Forma | Cor |
| --- | --- | --- |
| coroa | caminho `M13.5 36C13 28 … 4 17Z` (as duas pontas) | `#E0560F` |
| corpo | `ellipse cx=32 cy=42 rx=20 ry=18` | `#E0560F` |
| esclera | `ellipse` em x 25,5 e 38,5, `cy=43 rx=4.4 ry=5.2` | `#FFF8EF` |
| pupila | `circle` 0,3 à direita do olho, `cy=42.1 r=2.3` | `#1C1410` |
| brilho | `circle` no alto da pupila, `r=.782` | `#FFF8EF` |

O «símbolo solto» é esse desenho com `translate(32 32) scale(1.148)
translate(-32 -33)`: a caixa da Chama (40 × 54, centro em 32,33) ocupa a altura
do quadro com 1 unidade de folga.

---

## As formas

### O rosto muda com o tamanho

A Chama não tem traço que engrosse; o que some quando ela encolhe é o rosto. Por
isso há três desenhos, e cada tamanho usa o da sua faixa — **nunca** a redução
do maior. É a regra do site.

| Faixa | Arquivo | Rosto | Por quê |
| --- | --- | --- | --- |
| 48 px e acima | `chama.svg` | esclera, pupila e brilho | o brilho ainda vale mais de 1 px a 48 |
| 17 a 32 px | `chama-pontos.svg` | só as pupilas, raio 4,1 | a 32 px a esclera e o brilho viram meio pixel de cinza; as pupilas sozinhas valem 4,7 px com 2,8 px de corpo entre elas |
| 16 px e abaixo | `chama-muda.svg` | nenhum: coroa e corpo | a 16 px um olho de 2 px é sujeira; a silhueta das duas pontas lê sozinha |

`apps/seele-app/tests/marca.rs` confere a conta nas três faixas, e o
`conferir()` do gerador confere os pixels (dois olhos escuros a 32 px, nenhum a
16).

### Forma muda — o favicon

`design/chama/chama-muda.svg`, servida como `ui/marca-muda.svg`. A silhueta,
para onde só cabe uma imagem e nenhum nome: a aba do navegador. É o mesmo texto
do `favicon.svg` do site. **Mínimo: 16 px.**

Para o navegador que não lê favicon em SVG e pede `/favicon.ico` sozinho, há
`ui/favicon.ico` com os três tamanhos do site, cada um com o rosto da sua faixa:
a silhueta a 16, as pupilas a 32, o rosto inteiro a 48.

### Assinatura — a Chama e o nome

`design/chama/assinatura.svg`, servida como `ui/marca-assinatura.svg`.

A Chama mais o nome **SEELE** em Inter Tight, **SEE a 780 e LE a 510** (o nome
do site), em `#F3F1FF`. As medidas são as do topo do protótipo: Chama de 30 px,
nome de 24 px, vão de 10 px — no quadro de 64, nome a 51,2 e respiro de 21,3. O
centro da caixa alta fica no centro óptico da Chama (y = 33).

Onde o nome precisa ser dito junto da imagem: o topo da entrada do celular.
**Mínimo: 24 px de altura de Chama.**

### O ícone de app

Gerado por `design/chama/gerar-icones.py`, com as regras por sistema da 1.2 e a
placa do ladrilho do site:

| Onde | Arquivo | Enquadramento |
| --- | --- | --- |
| macOS | `icons/icon.icns` | placa grafite `#14151B` em superelipse (824 em 1024), transparente fora; Chama a 0,8 da placa (0,9 e 0,96 nas faixas miúdas) |
| Windows e Linux | `icons/icon.ico` (7 tamanhos), PNGs | a Chama solta, fundo transparente, quadro inteiro |
| Instalador do Windows | `marca-instalador.bmp` | Chama de 48 px sobre o painel `#202127` do instalador, 24 bits (o NSIS não tem alfa) |
| Página e celular | `ui/icone-{180,192,512}.png` | quadrado grafite cheio, opaco, Chama a 0,74 (o iOS recorta os cantos e pinta transparência de preto) |

O instalador próprio (`apps/seele-instalador`) usa o mesmo `.ico` e o mesmo
`.bmp`, sem cópia. `empacotar/marca-do-instalador.py` escreve só a lombada, pela
mesma função do gerador; ele não desenha nada por conta própria.

### A boas-vindas — a Chama

Na primeira abertura (lista de servidores vazia), a entrada do computador mostra
a **Chama** grande ao lado de «Boas-vindas ao SEELE» (`ui/boas-vindas.css`). O
protótipo aprovado punha ali a LE acenando; o dono decidiu (dezembro de 2026)
que os personagens SEE e LE são do site e **não entram no aplicativo** — nem na
boas-vindas, nem em estado vazio, erro ou conexão, no computador, no celular ou
na página. O app usa só a Chama.

- o mesmo `ui/marca-simbolo.svg` da trilha, sem cópia nem bitmap;
- o brilho laranja atrás dela e a sombra no chão são CSS, com as variáveis de
  `tokens.css`, e não pintados na imagem.

---

## As regras

1. **`border-radius` nunca na Chama.** Ela é solta ou vai sobre a placa.
   **Exceção nomeada: o `.icns` do macOS**, onde a placa é uma superelipse de
   824 num quadro de 1024 — a grade da Apple, `|x/a|^5 + |y/b|^5 = 1`,
   desenhada em `design/chama/gerar-icones.py`. O macOS não recorta ícone de
   aplicativo, e um quadrado sangrado fica mais duro que todo vizinho no Dock.
   Quem encontrar a curva no gerador e quiser endireitá-la está revogando esta
   linha, não corrigindo um deslize. Os ícones da página são quadrados porque o
   iOS e o Android recortam sozinhos.
2. **Uma forma por tela.** Se a Chama está no canto, a assinatura não aparece
   ali.
3. **Nunca deformar, rotacionar ou espelhar a Chama, nem trocar o rosto de
   faixa.** O rosto inteiro a 16 px é sujeira; a silhueta a 128 px é uma Chama
   cega.
4. **Vermelho de falha (`--seele-vermelho-alerta`) é proibido na marca.** Ela
   não pode significar erro, e a queda de conexão não a pinta de nada.
5. **Área livre** em volta de qualquer forma: um quarto da altura da Chama.
6. Sem sombra, contorno extra, gradiente ou Chama sobre imagem. Sobre fundo
   claro ou desconhecido ela vai sobre a placa grafite.
7. **O nome em contorno, em Inter Tight** — ver abaixo.
8. Abaixo do mínimo, **trocar de forma** — nunca reduzir mais.

### As cores são as da Chama

| Papel | Valor |
| --- | --- |
| Chama (coroa e corpo) | `#E0560F` |
| Esclera e brilho | `#FFF8EF` |
| Pupila | `#1C1410` |
| Placa | `#14151B` (grafite) |
| Nome na assinatura | `#F3F1FF` |

**A palheta é da Chama, e não dos tokens.** Até a 1.2 a marca usava só cores de
`tokens.css`; o ADR 0078 desligou as duas coisas de propósito. O laranja da
Chama não é o acento da interface (`--seele-laranja-nerv`): o acento é cor de
ação, foco e seleção, e muda com o tema; a Chama é a mesma em todo lugar,
inclusive no Dock e na barra de tarefas, onde tema nenhum chega. Um teste
confere que nenhum SVG da marca usa cor fora desta tabela, e que o gerador
desenha com a mesma lista.

---

## O comportamento

No app a Chama é **parada**. O site a anima (piscar, olhar o ponteiro, falar), e
essa vida não entrou no app com o ADR 0078.

A animação que a folha antiga permitia — o enlace que se desenhava do nó cheio
ao vazio enquanto o celular conecta (`celular-entrada.css`) — não tem assunto na
Chama, que não tem enlace. Até uma decisão nova, a tela de conectar do celular
mostra a Chama inteira e parada.

A queda continua sem pintar a marca: o alerta é da interface em volta.

---

## No terminal

A TUI não desenha SVG. A folha antiga descrevia uma forma de três células
(`■—□`) para o símbolo de dois nós; nenhum código a desenha hoje, e ela não tem
equivalente na Chama. Até uma decisão própria, o terminal diz só o nome,
**SEELE**.

---

## Por que o nome está em contorno

`design/chama/assinatura.svg` não contém `<text>`: o nome está convertido em
`<path>`, a partir de `design/chama/fontes/inter-tight-latin.woff2` (a Inter
Tight variável, OFL, a mesma dos protótipos; licença ao lado).

Os SVGs da marca nunca são lidos dentro da página: `marca-muda.svg` é favicon, e
`marca-simbolo.svg` e `marca-assinatura.svg` entram por `<img>`. Nos três casos o
SVG é um **documento isolado** — o `@font-face` de `ui/fontes.css` não alcança
lá dentro, e um `font-family: "Inter Tight"` cairia na face de sistema. Embutir
a fonte em `data:` custaria dezenas de KB por arquivo. Contorno custa o tamanho
do desenho e não depende de nada.

O peso de cada metade sai da fonte variável instanciada (`fontTools`), e não de
`font-weight`: em contorno não existe peso, existe o desenho de cada glifo.

`apps/seele-app/tests/marca.rs` reprova qualquer SVG da marca que volte a ter
`<text>` ou `font-family`.

---

## Como regerar

```sh
python3 design/chama/gerar-icones.py          # tudo, no repositório
python3 design/chama/gerar-icones.py SAIDA/   # numa pasta, com a folha de conferência previa.png
```

Só roda no macOS (usa o `iconutil`), com Pillow, e fontTools com brotli para a
assinatura. **Não roda em build nem em CI** — o que o build usa são os arquivos
versionados. Rode quando a Chama mudar (no site primeiro), confira a folha, e
comite o resultado. O rasterizador é do próprio gerador, sem navegador: rodado
duas vezes, ele escreve os mesmos bytes.

---

## Direitos

`specs/07-estetica.md` vale aqui inteiro: a estética é referência, não material
do anime, e o 0034 continua de pé — nenhum frame, nenhum logotipo de terceiro
entra no produto ou no repositório. A Chama, a LE e o SEE são desenho original
do projeto (os dois personagens, só no site); o nome sai numa fonte livre.
