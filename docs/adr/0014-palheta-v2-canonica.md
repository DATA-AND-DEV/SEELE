# 0014 — Palheta v2 como canônica

Status: aceito por default
Contexto: o Claude Design entregou dois protótipos e um arquivo de tokens. `seele-tokens.*` estava em sincronia com o **v1**; o **v2**, artefato mais recente, revisou três cores. Duas palhetas concorrentes no mesmo repositório garantem que alguém construa contra a errada.
Decisão: a palheta do v2 é canônica. `design/seele-tokens.json` e `.css` foram regenerados a partir dela, com índices ANSI 256 recalculados e contraste medido.

| token | v1 | v2 |
|---|---|---|
| `laranja-nerv` | `#FF6B00` | `#F2521F` |
| `vermelho-alerta` | `#E01B24` | `#FF1A1A` |
| `fosforo` | `#3DF57A` | `#6BFFB6` |

Alternativas: manter v1, que era o que os tokens já diziam. Descartado por um motivo que só apareceu ao medir: em v1 o `vermelho-alerta` ficava em **4,14:1, reprovando WCAG AA** — e vermelho é justamente a cor que `specs/07` reserva para erro e queda. O v2 leva para 5,16:1. A revisão não foi só de gosto.

Consequências:

- Mais fácil: uma palheta só; os índices ANSI passam a ser calculados em vez de declarados, e um deles estava errado — o arquivo entregue dizia `ansi256: 208` para `#FF6B00`, quando o vizinho é 202.
- Mais difícil: `laranja-nerv` perdeu contraste, de 7,00:1 (AAA) para 5,71:1 (AA). Continua aprovado, mas não há mais folga.
- Método registrado nos próprios tokens: vizinho mais próximo em CIELAB, **restrito aos índices 16–255**, porque 0–15 são retematizáveis pelo usuário em qualquer terminal.

Quatro achados viraram trabalho de M4 e estão em `docs/tokens-achados.md`: `osso-apagado` reprovando AA para texto pequeno, painel e fundo colapsando no mesmo ansi 232, linhas abaixo do critério de componente não textual, e a ausência de modo sem cor.

Não adotado: a varredura animada do v2 (`seeleVarredura`), por contrariar "movimento é diagnóstico" de `specs/07`. A textura estática de scanline foi mantida. — **Revertido em M5; ver "Revisão em M5 — a varredura passa a existir, como exceção nomeada", no fim deste ADR.** A varredura está no ar, textura e animação, e a segunda metade desta frase nunca foi verdade: nenhuma scanline existiu na folha até M5.

Custo de reverter: **baixo** agora, **médio** depois que M4 começar a construir telas.

## Revisão em M5 — a palheta ganhou seis placas, e o JSON não as carrega de propósito

Status: aceito · a decisão acima continua valendo, isto acrescenta seis valores a ela

O ícone de aplicativo de M5 precisou de uma coisa que a palheta congelada não tinha. `docs/marca.md` proíbe sombra e gradiente, e a profundidade do plug é feita de **cor plana deslocada**: cada placa atrás da marca é um degrau de laranja, três escalonando sobre o negro e três sobre o laranja. São cores da arte, e sem elas o ícone não se desenha.

Decisão: `design/seele-tokens.css` passa a declarar seis valores novos, num bloco próprio e rotulado como da marca:

| token | hex | onde |
|---|---|---|
| `--seele-placa-negro-1` | `#A83A10` | placa mais próxima, sobre negro |
| `--seele-placa-negro-2` | `#7A2A0B` | |
| `--seele-placa-negro-3` | `#4A1806` | placa mais distante, sobre negro |
| `--seele-placa-laranja-1` | `#FFA070` | placa mais distante, sobre laranja |
| `--seele-placa-laranja-2` | `#C4400F` | |
| `--seele-placa-laranja-3` | `#8E2A08` | placa mais próxima, sobre laranja |

Elas não revogam nada: as catorze cores de interface seguem exatamente como estavam, e **nenhuma superfície do produto se pinta com uma placa**. O bloco existe para que a marca desenhada não seja o único lugar do repositório com hexadecimal solto — `apps/seele-app/tests/tokens.rs` reprova literal de cor na folha de estilo, e sem token declarado a arte da marca não teria como entrar no app.

**E `design/seele-tokens.json` deliberadamente não as carrega.** Isto é o que a próxima pessoa precisa ler antes de "consertar" a diferença. Todo item de `cor` no JSON tem `ansi256` e `ansi16`, porque o consumidor dele é `crates/seele-tui/src/theme.rs`, que traduz o arquivo à mão em constantes de terminal — cada cor ali existe para poder ser desenhada num terminal degradando de truecolor para 256 e para 16. As placas nunca serão desenhadas num terminal: `docs/marca.md` é explícito de que dentro da TUI a marca é a forma latina, e o plug com profundidade não aparece. Inventar seis índices ANSI para cores que a TUI não pode pintar seria pior que a ausência delas — seriam seis valores calculados, versionados e conferidos por teste sem nenhum consumidor, e o primeiro a mexer no tema teria seis cores plausíveis à disposição para usar por engano.

O par não está fora de sincronia; ele é assimétrico por decisão. **O CSS é a folha de tudo que se pinta, o JSON é a folha do que o terminal precisa saber pintar** — e as placas só existem do primeiro lado.

Alternativa descartada: pôr as seis no JSON com `ansi256: null`. Custaria um campo opcional num arquivo em que hoje todo campo é obrigatório, e um `null` num arquivo de tokens é um convite a alguém preenchê-lo.

Consequências:

- Quem regenerar o par a partir do JSON precisa **preservar o bloco de placas do CSS**. Ele não sai do JSON e não voltaria sozinho.
- `docs/marca.md` lista as seis na tabela de cores da marca, e o teste que confere que a marca não usa cor fora da lista é o que mantém as duas listas iguais.
- Se algum dia a TUI precisar mesmo de uma placa, este ADR é o lugar de registrar a virada — e aí as seis ganham índice, calculado pelo mesmo método de vizinho em CIELAB restrito a 16–255.

Custo de reverter: **baixo**. Nenhuma superfície depende delas; tirar as seis linhas do CSS custa o ícone de aplicativo, não a interface.

## Qual arquivo é o canônico, e o que fazer ao achar um `magi-tokens`

Status: aceito · não muda nenhuma cor, diz onde elas moram

O arquivo de tokens do produto é `apps/seele-app/ui/tokens.css`, cópia byte a
byte de `design/seele-tokens.css` e conferida como tal por
`apps/seele-app/tests/tokens.rs`. É esse par que a decisão acima congelou, e é
contra ele que qualquer tela se mede.

Um export de design pode trazer `magi-tokens.css` ou `magi-tokens.json`. **Eles
são históricos.** Carregam a palheta v1 — `#FF6B00`, `#E01B24`, `#3DF57A` — que
é exatamente o que este ADR substituiu por `#F2521F`, `#FF1A1A` e `#6BFFB6`. Ler
um deles como autoridade não é hipótese: já aconteceu, e a conclusão foi que o
app estava com as cores erradas quando o app estava com as cores certas. O
sintoma é convincente ao contrário — três cores, todas próximas, todas plausíveis,
e o arquivo com cara de fonte de verdade.

A regra é curta: onde um `magi-tokens` discordar do `tokens.css`, quem está
desatualizado é o `magi-tokens`. Ele não é para ser sincronizado nem consertado;
é para ser reconhecido como o que veio antes.

## Revisão em M5 — a varredura passa a existir, como exceção nomeada

Status: aceito · reverte "não adotado" do bloco original

O bloco de cima diz que a varredura animada do v2 ficou de fora por contrariar
"movimento é diagnóstico" de `specs/07`, e `docs/tokens-achados.md` deixou a
porta aberta com uma condição: "se você quiser a varredura, ela vira exceção
única e explícita ao tema, não um detalhe herdado por acidente". A varredura foi
querida. Isto é a condição sendo cumprida.

Ela é a única animação do produto que não diagnostica nada, e é o único lugar
onde `specs/07` abre exceção. O que a torna aceitável não é ser bonita, é ser
inofensiva: fica atrás de `pointer-events: none`, não intercepta clique nenhum;
é `aria-hidden`, então não existe para quem escuta a tela; e sob
`prefers-reduced-motion: reduce` ela **para sem sumir** — a textura permanece,
a faixa estaciona no meio da janela. Quem pede menos movimento recebe a mesma
tela parada, não uma tela diferente.

O comp declara um irmão, `magiPiscar`, também sem uso. Ele continua sem uso e
sem decisão. Uma exceção nomeada não abre precedente para a próxima.

Custo de reverter: **baixo**. É um elemento em `ui/index.html` e um bloco em
`ui/seele.css`; tirar os dois devolve a interface parada de antes.

## Revisão em M5 — dois nomes novos: `rotulo-painel` e `laranja-carga`

Status: aceito · acrescenta, não repinta

Nenhuma cor mudou de valor. Os dois nomes que entram são de naturezas
diferentes, e só o primeiro é uma decisão.

**`--seele-rotulo-painel`** é semântico e hoje é um apelido: vale
`var(--seele-osso-apagado)`, exatamente o que os rótulos já valiam. Ele existe
porque `docs/tokens-achados.md` registra uma pendência sobre essa cor — 4,11:1,
que passa só como texto grande, enquanto a escala tipográfica põe rótulo de
painel em 9–10px — e diz que a correção é subir a cor ou garantir que nada
necessário dependa só dela. Título de painel é informação necessária: é o que
diz qual painel é aquele. Enquanto a decisão não vem, todo título passa pelo
nome semântico, e o dia em que ela vier é **uma linha** em `seele-tokens.css` e
não uma varredura por seis folhas. O rótulo secundário que não é título de
painel continua em `osso-apagado`; separar os dois é justamente o ponto.

**`--seele-laranja-carga`** (`#2B0F05`) é transcrição. O inventário do comp,
§11.5, lista cinco literais que o v2 usa e que nenhum arquivo de token nomeia; é
o primeiro deles a ser desenhado no produto, no polígono MAGI que ainda não
acendeu. Não é `laranja-fraco #331704`: o v1 usava `#331704` ali e o v2
escureceu o valor, e os dois convivem no mesmo desenho. Inline ele seria cor
literal numa folha, que `apps/seele-app/tests/tokens.rs` recusa — e com razão,
porque uma cor que existe num cliente e não no outro é a forma como as duas
paletas se separam.

Custo de reverter: **baixo** para o segundo (um token e um seletor). Para o
primeiro, reverter é trocar o nome de volta por `osso-apagado` em cada título —
que é precisamente o trabalho que ele existe para evitar.

## Adendo — o rótulo miúdo sai do apelido (21/08/2026)

`--seele-rotulo-painel` era apelido de `osso-apagado`, e `osso-apagado` mede
4,11:1: passa como texto grande e a escala põe rótulo de painel em 9–10px, que
não é texto grande. O achado 3 de `docs/tokens-achados.md` deixou a decisão
pendente entre duas opções — subir a cor, ou garantir que nenhuma informação
necessária dependa dela. Título de painel **é** informação necessária: é o que
diz qual painel é aquele.

Veio a primeira opção. O nome passou a ser cor própria, `#908574`, medindo
5,52:1 sobre `negro-painel`. A mira acima de 4,5:1 é deliberada: a varredura
pinta por cima do texto e cobra da razão, e sob ela o mesmo par entrega 4,97:1 —
uma cor escolhida para bater exatamente 4,5:1 no vácuo chegaria à tela reprovada.

`osso-apagado` não mudou. A palheta v2 continua canônica; o que mudou foi de
onde o rótulo miúdo tira a cor dele.

## Adendo — 2026-08-31 · os comps saíram da árvore

Os três arquivos que davam procedência a esta palheta — `Entry Plug v1`, `v2` e
`v3`, em `design/` — foram removidos. Eles carregavam no nome a citação que os
ADRs 0033, 0034 e 0035 tiraram do resto do produto, e eram o último lugar da
árvore onde ela aparecia como **nome de arquivo**.

**A palheta não muda com isto**, e é o que este adendo existe para dizer: os
valores congelados aqui e em `design/seele-tokens.css` continuam exatamente os
mesmos. O que saiu foi o desenho de onde eles foram lidos, não o que foi lido.

As dezenove citações espalhadas pelo código passaram a dizer `comp v2` e
`comp v3` em vez do caminho — a prosa ao redor delas já falava assim, e um
caminho que não resolve é pior que nome nenhum: ele manda alguém procurar.

Quem precisar dos comps os encontra no histórico do git, no commit anterior a
este. Eles não foram perdidos; deixaram de ser árvore viva.


## Adendo — 2026-09-19 · duas pilhas de tipo, nomeadas

`--seele-mono` deixou de carregar a pilha e passou a apontar para uma:
`var(--seele-pilha-mono)`. A pilha que ele tinha está intacta, com o mesmo
primeiro nome e os mesmos recuos — o que mudou é que agora ela tem nome, e
existe uma segunda ao lado, `--seele-pilha-sans`.

### Por que dois nomes em vez de um valor

Porque um MOD de tema precisa poder trocar a família **dentro da sessão**, e a
alternativa que estava sobre a mesa era deixá-lo escrever uma família qualquer.
Isso quebraria o que este ADR congela: a escala daqui é medida — tamanho,
entrelinha e contraste andam juntos —, e uma família de fora move os três de uma
vez sem nada conferir o resultado.

Com dois nomes, a escolha existe e a régua continua sendo do produto. As duas
pilhas são as que ele já serve: `@font-face` entrega «IBM Plex Mono» e «Saira
Condensed», e o guarda de `tests/fontes.rs` passou a exigir as duas — a que
ninguém escolheu hoje é a que cai em silêncio amanhã. Ele pegou a primeira
tentativa, que pedia «Saira» e não «Saira Condensed».

### O que não mudou

Nenhum valor de cor, espaçamento, peso ou tamanho. O arquivo continua sendo
cópia byte a byte de `design/seele-tokens.css`, e a ordem continua sendo:
mudar o design primeiro, este ADR em seguida, e só então copiar.


## Adendo — 2026-09-20 · o rótulo sobe de 10px para 12px

`--seele-t-rotulo` passa de 10px para 12px, e `--seele-t-micro` de 9px para
10px. Nenhuma cor, peso, espaçamento ou borda muda.

### Por que

A auditoria de UX/UI de 20/09/2026, achado U04: «Rótulos muito pequenos, botões
visualmente pouco diferenciados e campos sem hierarquia de tarefa. As ações
principais parecem controles auxiliares.»

O rótulo é a medida mais usada desta interface — ele nomeia todo controle, toda
seção, toda pastilha e todo par de dados. A 10px em caixa alta com 0,22em de
tracking ele é pequeno duas vezes: a caixa alta tira a altura de x que ajuda a
ler, e o tracking separa as letras que formam a palavra. Foi a combinação, e não
o número sozinho, que a auditoria encontrou.

O micro acompanha pela proporção: ele é a régua ao lado do rótulo, e uma régua
menor do que aquilo que ela mede não ajuda ninguém.

### O que este número **não** é

Não é uma alegação de conformidade. A WCAG não fixa tamanho mínimo de texto — o
que ela fixa é contraste e alvo —, e a própria auditoria é explícita: «Medir
contraste e alvos; não declarar conformidade sem medida.»

Doze é o tamanho em que este rótulo, nesta face e com este tracking, deixa de
pedir aproximação numa janela a distância de braço. Quem quiser afirmar mais que
isso precisa medir com pessoas, e a auditoria também diz isso — «não aprovar
apenas por opinião estética».

### O que o contraste ganhou de graça, e o que ele não perdeu

`--seele-rotulo-painel` foi escolhido em `#908574` porque «a escala põe rótulo
em 9–10px, que não é texto grande». A 12px ele continua não sendo texto grande —
o corte da WCAG é 18pt, ou 14pt em negrito —, então a cor não é afrouxada junto.
Os 5,52:1 medidos continuam sendo o piso, e continuam acima de AA sob a
varredura.

### A ordem

A mesma de sempre, e ela foi seguida: `design/seele-tokens.css` primeiro, este
ADR em seguida, e só então a cópia byte a byte para `apps/seele-app/ui/`.


## Adendo — 2026-12-20 · a paleta do convite no Ramal

Os valores de `--seele-ramal-claro-*` e `--seele-ramal-escuro-*` passam a
seguir a paleta da página de convite no aplicativo e na web. Escuro continua
sendo o padrão. A escolha de aparência de cada pessoa permanece como estava.

### Por que

Em 19/12, Alexandre pediu que quem vem do site reconheça o mesmo produto ao
abrir o aplicativo. Em 20/12, aprovou a direção visual com atenção especial ao
contraste entre texto e fundo.

### O que mudou

No Claro, a tinta `#23203D` escreve sobre o creme `#FFF9E9` e o azul
`#293DA1` identifica a navegação. No Escuro, a tinta vira painel, o creme
vira texto e o fundo é `#18162B`. Nos dois temas, o amarelo do papel
(`#F5D473`) destaca a ação principal e indica onde a pessoa está na navegação.

O aviso deixa de compartilhar o amarelo do convite. Uma pendência usa
terracota no Claro (`#83371E`) e pêssego no Escuro (`#FFC0A8`), junto do
rótulo que explica o estado. A conexão e a fala continuam verdes.

### O contraste medido

A medição da proposta cobriu 54 pares de cores sólidas por tema. O menor
contraste de texto foi 6,07:1. A verificação independente de qualidade mediu
também os pixels das telas a 1440 e 390 px. Encontrou 4,84:1 no texto de
«Enviar» com o campo vazio, no Claro a 1440 px.

O token de texto inativo passou de `#5A5362` para `#514859`. O fundo lavanda
`#E9E8F1` continuou distinguindo o botão do campo creme. Depois do ajuste,
a nova medição no Chromium encontrou **5,65:1** em «Enviar» (texto
`#605768` sobre `#E9E8F1`), o menor valor entre os textos reavaliados.
O anel de foco de «Enviar» mediu 8,78:1 no Claro e 9,08:1
no Escuro. Os resultados valem para os pares examinados nos temas do produto.

### A ordem

A integração já trazia a cópia da interface. Este adendo regulariza o
congelamento em `design/seele-tokens.css` e mantém a cópia em
`apps/seele-app/ui/tokens.css` idêntica byte a byte. Para as próximas mudanças,
a ordem continua sendo design, adendo e cópia para a interface.
