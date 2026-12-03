# 0078 — A Chama é a marca, e o ícone, em todo lugar

Status: **aceito** · decidido pelo dono em 03/12/2026 (aprovação dos protótipos
da interface 2.0 e do site, pedido 7 do pacote da 2.0)
Data: 2026-12-03
**Substitui** o símbolo de dois nós do [0034](0034-a-marca-abandona-as-duas-citacoes-do-anime.md)
como marca, e o mascote de pixel art que a 1.2 pôs no ícone de app. **Não
desfaz** o resto do 0034: as citações do anime continuam fora.

## Contexto

Na 1.2 o produto ficou com duas imagens de si: o **mascote** de pixel art no
ícone de app, no instalador e na página instalada, e o **símbolo de dois nós**
no favicon, na entrada, no celular e no diagnóstico. A folha de marca
(`docs/marca.md`) registrava a divisão como «o mascote é ícone, não marca».

O site novo e os protótipos da interface 2.0, aprovados pelo dono, usam uma
imagem só: a **Chama**, uma chama laranja com dois olhos (função `Chama` de
`src/prototipos/logo/Mascote.tsx` no site, e o pacote oficial que
`scripts/gerar-icone-chama.mjs` escreve em `public/marca/icone-app/`). O
protótipo da interface usa o mesmo arquivo no topo, no favicon e no ícone da
tela inicial. Duas imagens no app e uma terceira no site é o que uma marca não
pode ser.

## Decisão

**A Chama é a marca e o ícone, em todo lugar onde o produto mostra uma imagem
de si:** o ícone do app no macOS, no Windows e no Linux, a lombada e o ícone do
instalador, o favicon, os ícones da página instalada, e a marca dentro da
interface.

- **A fonte é `design/chama/`.** `chama.svg`, `chama-pontos.svg`,
  `chama-muda.svg` e `assinatura.svg` têm o mesmo texto do pacote do site, e
  `gerar-icones.py` escreve todos os tamanhos. O que o build usa são os arquivos
  versionados; o gerador é ferramenta de humano, como eram os dois que saíram.
- **O rosto muda com o tamanho, pela regra do site:** a 16 px e abaixo só a
  silhueta (a forma muda, que é o favicon); de 17 a 32 px só as pupilas,
  maiores; de 48 px para cima o rosto inteiro. Cada tamanho é rasterizado com o
  rosto da sua faixa, nunca reduzido do maior.
- **O enquadramento por sistema é o da 1.2**, com a placa do site: superelipse
  grafite (`#14151B`) no macOS, a Chama solta e transparente no Windows e no
  Linux, BMP de 24 bits sobre o painel do instalador, quadrado grafite opaco
  nos ícones da página (o iOS pinta transparência de preto).
- **Os nomes servidos ficam.** `ui/marca-simbolo.svg`, `ui/marca-muda.svg` e
  `ui/marca-assinatura.svg` trocam de conteúdo e não de nome, e toda referência
  a eles continua valendo.
- **A palheta da Chama é dela**, e não dos tokens: o laranja da Chama
  (`#E0560F`) não é o acento da interface. O acento é cor de ação e muda com o
  tema; a Chama é a mesma no Dock, onde tema nenhum chega. A regra do vermelho
  de falha continua: a marca nunca o usa.
- **Na primeira abertura, a Chama dá as boas-vindas** na entrada do computador,
  grande, com brilho e sombra de chão em CSS. (Esta linha dizia «a LE», como no
  protótipo; em dezembro de 2026 o dono decidiu que os personagens SEE e LE são
  do site e não entram no app, e os WebP da LE saíram de `ui/`.)

`design/marca/` (os dois nós, com o gerador de wordmark e a cartela) e
`design/mascote/` saem do repositório; a história os guarda.
`empacotar/marca-do-instalador.py`, que desenhava os dois nós na lombada e
estava parado desde a 1.2, passa a delegar: escreve só a lombada, pela mesma
função do gerador da Chama. `docs/marca.md` foi
reescrita para a Chama, e `apps/seele-app/tests/marca.rs` cobra as propriedades
novas com o que cobrava antes dito por extenso.

## O que fica de fora

- **A animação da marca.** O 0034 permitia uma, o enlace que se desenha ao
  conectar (`celular-entrada.css`). A Chama não tem enlace; o que o site anima
  nela (piscar, olhar, falar) não entrou no app nesta decisão. A regra da
  conexão no celular fica para a frente visual, que é dona daquele arquivo.
- **A forma no terminal.** A folha antiga descrevia uma forma de três células
  (`■—□`) para a TUI; nenhum código do repositório a desenha hoje, e ela não tem
  equivalente na Chama. Até uma decisão própria, o terminal diz só o nome.

## Consequências

- Uma imagem só entre app, instalador, página, celular e site.
- O ícone de app deixa de ser pixel art: escala por cobertura de área em todo
  tamanho, e a garantia de legibilidade passa da grade exata (1.2) para o rosto
  por faixa, conferido pelo `conferir()` do gerador e pelo teste das faixas.
- A marca deixa de seguir os tokens: um tema de MOD que troca o laranja troca o
  acento e não a Chama.
