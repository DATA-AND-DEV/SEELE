# SEELE no celular: um desenho só para Android, iOS e o navegador do celular

Data: 05/12/2026 · Frente: design-celular (t19b) · Ramo: `feat/design-celular` (de `ba28da74`)

Mockups clicáveis: `scratchpad/design-celular/mockups/index.html` (abrir no navegador; cada tela tem
endereço próprio, por exemplo `index.html#j3-na-sala`). Capturas dos mockups: `mockups/capturas/`.
Capturas da interface de hoje: `scratchpad/design-celular/antes/` (tabela em `antes/medidas.json`).

## O pedido, nas palavras do dono

> Quero um design perfeito, tanto para Android quanto para iOS, e esse mesmo design vai para a versão
> web mobile. Sem bugs, sem nenhum erro. Respeitar o design pattern que já temos (cores, organização,
> logo). Não reinventar, mas deixar bem acabado e as informações bem organizadas. É o usuário COMUM:
> não entende terminologia técnica; melhorar para ele. Não precisa ter conta para usar; quem tem conta
> pode entrar estando na tela inicial OU dentro de um servidor. Dinâmico: atualizei no PC, já mostra no
> celular. Tudo que o Discord tem de bom, replicar; fazer melhor que o Discord.

Uso principal: **conversar por voz enquanto joga no celular.**

## Decisões de base (o que não muda)

- **Sistema visual Frequência, sem cor nova.** Só `tokens.css`: grafite `#17181E`/`#202127`, laranja
  `#F47732` para ação principal, foco e seleção, fósforo para quem fala e para o que está bom, vermelho
  para mudo/erro, Inter nos controles e Inter Tight nos títulos, cantos de 8/10/14 px. A marca é a
  Chama (`marca-simbolo.svg`) e a assinatura (`marca-assinatura.svg`).
- **A mesma organização do protótipo aprovado da 2.0** (`prototipos-interface/DESIGN-APP.md`): no
  celular, o conteúdo do canal primeiro, barra de navegação embaixo com Canais, Conversa, Pessoas e
  Ajustes, e a barra de voz acima dela.
- **A casca continua a mesma `ui/`.** Os `celular-*.js` reorganizam o DOM do desktop e só existem com
  `data-casca="celular"`; o desktop não muda (G1–G5 de `tests/celular.rs`). Um desenho só: o app nativo
  (casco do nativo-celular, t19c) liga a mesma marca e acrescenta `data-nativo="android|ios"`.
- **Toda frase continua em `frases.js`** (P10). As frases novas e trocadas entram em
  `FRASES_DO_CELULAR`.

## Fase 1 — auditoria da interface de hoje

### Como foi medido

`scratchpad/design-celular/auditoria/auditoria.cjs` serve a `ui/` como está (o `servir` das bancadas) e
abre 36 cenas: 13 da entrada (casca web, sem Tauri, a ponte da página) e 23 da sessão (casca celular,
ponte do Tauri simulada, o mesmo molde de `bancada/area-util.cjs`). Cada cena em 360×800, 375×667
(iPhone SE), 390×844 e 430×932, em retrato (e em paisagem nas cenas que giram), no Chromium e no WebKit:
320 capturas em `antes/`. Em cada uma, medido na página: alvos de toque abaixo de 44 px, transbordo
lateral, controle fora da tela, texto abaixo de 12 px, termos técnicos no texto à vista e erros de
página. O produto só tem tema escuro; o claro só existe quando o tema de um servidor o pinta (não há
claro/escuro a escolher).

### Telas e estados que existem hoje

| Onde | Tela / estado | Captura |
|---|---|---|
| Início | sem servidores · com servidores · «Conectar» (colar convite) · ajustes do início · perfil do início · conta (no app; no navegador não aparece) · conversa por link | `e01`, `e02`, `e03`, `e11`, `e12`, `e13`, `e10` |
| Convite | «Entrar em <endereço>?» · detalhes técnicos abertos · conectando · esperando aprovação · sem rede · apelido em uso · senha pedida | `e04`–`e09` |
| Servidor | conversa · canais (gaveta) · pessoas · ajustes (lista e seções: áudio, aparência, identidade, este servidor, só no computador) · canal vazio · fora de sala | `s01`–`s09`, `s20`, `s21` |
| Voz | faixa de voz · chamada aberta · voz aberta mudo · áudio não abriu · microfone bloqueado · teclado aberto | `s10`, `s22`, `s17`, `s18`, `s19` |
| Mensagem | folha da mensagem · anexar · ficha da pessoa · perfil · anexo de imagem | `s11`–`s14`, `s23` |
| Queda e fim | reconectando · tirado do servidor | `s15`, `s16` |

### Defeitos encontrados

Severidade: **A** quebra a jornada ou engana; **B** atrapalha muito; **C** acabamento.

| # | Sev. | Onde | Defeito |
|---|---|---|---|
| D1 | A | Início (navegador) | **Não há como entrar na conta.** A seção «Conta» do navegador (`secao-conta-web`) existe no HTML, mas a lista de ajustes do celular (`celular-ajustes.js`) não a inclui; no início não há botão. O dono pede entrar na conta no início e dentro do servidor. |
| D2 | A | Servidor › Ajustes | Mesmo sem conta, nada leva à conta de dentro do servidor. |
| D3 | A | Convite (`e04`) | O campo do nome fica **abaixo da dobra, atrás do pé de três botões** (Entrar, Copiar o link, Agora não): em 390×844 e 375×667 a pessoa vê «Entrar» antes de ver onde escreve o nome. |
| D4 | A | Convite | Um aviso «Continuar nesta aba» com texto sobre identidade e Tela de Início ocupa o meio da tela no primeiro contato de todo mundo que abre o link no navegador. |
| D5 | A | Convite, falha | Um motivo desconhecido aparece cru: `{"SemCaminho":true}` (`e08`). O caminho de reserva de `fraseDoDesfecho` escreve o JSON da recusa. |
| D6 | A | Pessoas (`s03`) | Contagem errada: «Na sala · 0» e «Fora · 3» com duas pessoas na chamada. `naSala()` procura «/» na contagem do grupo, que não tem mais «/». |
| D7 | A | Microfone bloqueado (`s18`) | O aviso do microfone recusado não aparece na casca do celular (a faixa de avisos recolhe o `#aviso-audio`): a pessoa fica sem voz e sem explicação. Não há aviso de microfone cortado pelo sistema (ligação, outro app). |
| D8 | A | Tirado do servidor (`s16`) | «Conexão encerrada» em 56 px, «Você pode entrar de novo» e o único botão diz «Sair». |
| D9 | B | Conversa (`s01`) | O topo não diz em que servidor se está: só «Servidor · Conexão protegida» em 11 px azul e «# geral». |
| D10 | B | Canais (`s21`) | Entrar numa sala não tem botão escrito: só o ícone de microfone cortado (que é «entrar mudo») e a linha da sala. «Ninguém aqui» e «0/8» competem. |
| D11 | B | Faixa de voz | Três ícones sem palavra; o mudo e o aberto diferem só pelo risco no ícone. Nada mostra que você está sendo ouvido. |
| D12 | B | Queda (`s15`) | Reconectar cobre a conversa inteira com contagem regressiva vermelha «até a conexão ser encerrada» e «3 tentativas». |
| D13 | B | Início (`e02`) | Nomes de servidor cortados («Oficina d…», «Bibliotec…») porque «Abrir →» e «Remover» dividem a linha; «Remover» colado a «Abrir», sem confirmação; endereço IP como nome. |
| D14 | B | Início (navegador) | «Amigos», «Código do amigo XXXX-XXXX-XX» para quem nunca teve conta nem código. |
| D15 | B | Ajustes (`s05`–`s09`) | A frase de contexto «Na sala Sala principal · o microfone liga só enquanto o dedo está em «Segure para falar»» se repete, alinhada à direita, no alto de toda seção; dois títulos grandes («Ajustes» e o da seção). |
| D16 | B | Ajustes › Aparência | «Laranja sobre negro — o tema do produto, com contraste corrigido». |
| D17 | B | Ajustes › Áudio | «Microfone usado: Padrão do sistema · Microfone interno [Escolhido]» e «Microfone interno [Em uso]» (o mesmo aparelho duas vezes); «Ao falar» / «Segurar para falar». |
| D18 | B | Conta (no app) | «Criar a conta usa a identidade deste **computador**» no celular; «Não deu certo agora. Tente de novo.» em vermelho antes de qualquer ação. |
| D19 | B | Mensagem (`s11`) | A folha abre com «Remover a mensagem de outra pessoa é pelo SEELE no computador» antes das ações. |
| D20 | B | Anexo de imagem (`s01`, `s23`) | Foto chega como cartão de arquivo «print-da-partida.png 180 KB · Salvar · Ver prévia»; «Ver prévia» vira «Baixando…» (o cartão e o visualizador são do anexos-e-perfis, t198). |
| D21 | C | Pessoas | A aba se chama «Pessoas» e a tela, «Membros». |
| D22 | C | Início | O botão «?» nasce com o anel de foco laranja (o foco programático parece seleção); o mesmo com «Áudio» em Ajustes e «Responder» na folha. |
| D23 | C | Chamada (`s10`) | Quadros sem anel de quem fala e sem sinal de mudo; metade da tela vazia; nenhum controle além da faixa. |
| D24 | C | Ajustes do início (`e11`) | «‹ Início» em 12 px laranja no canto; a placa do perfil sem nome («—»). |
| D25 | C | Conversa por link (`e10`) | «Criar uma conversa / Nova conversa.» em 11 px; o botão «Voltar» com ◀. |
| D26 | C | Folhas | Itens da folha de anexar e da mensagem parecem texto solto (sem cartão nem ícone); sem «Cancelar» visível. |
| D27 | C | Abas | Rótulos em 11 px. |

| D28 | C | Ajustes › Áudio (`s05`) | A caixa «Diminuir barulho de fundo» tem 18×18 px de alvo (em todas as medidas e nos dois motores). |
| D29 | C | Toda a sessão | Texto abaixo de 12 px em uso corrente: rótulos das abas, «2/8», «você está aqui» (10 px), «Ouvindo», cabeçalhos «Servidores» e «Amigos» do início, «Sala de espera». |

### Medidas (320 capturas, `antes/medidas.json`)

| Medida | Resultado |
|---|---|
| Transbordo lateral | nenhum, em nenhuma cena, medida ou motor |
| Controle fora da tela | nenhum medido pela página; o campo do nome do convite (D3) fica abaixo da dobra porque a página rola, e por isso só a captura o mostra |
| Alvos abaixo de 44 px | só a caixa de D28 |
| Texto abaixo de 12 px | em 31 das 36 cenas (D29) |
| Termos técnicos à vista | identidade (9 cenas), hospedar (5), mods (2), «Servidor 2.0», «Identificação do servidor», chave |
| Erros de página | nenhum do produto. Os 160 «Refused to apply a stylesheet» do WebKit vêm da captura do Playwright, que injeta um `<style>` que a política `style-src 'self'` do produto recusa (reproduzido isolado: o erro surge na hora do `screenshot`). Os 320 «404» são o `seele_web.wasm`, que a bancada não compila (a entrada usa o dublê de identidade). `previa.image` nulo em `s23` é o dublê da auditoria, que não devolve imagem. |

### Glossário: termo técnico → palavra do usuário

A regra é a do glossário da 2.0 (`prototipos-interface/GLOSSARIO.md`): dizer o que a pessoa vê ou faz,
uma palavra para cada coisa, e o termo técnico só dentro de «Detalhes técnicos», fechado.

| Termo de hoje | Onde aparece | Palavra do usuário |
|---|---|---|
| servidor cego | painel do site, frota | servidor na nuvem do SEELE (*«o SEELE guarda, mas não lê»*) — no celular não aparece |
| impressão / impressão digital / fp | convite, avisos | (some) · em «Detalhes técnicos»: identificação do servidor |
| Identificação do servidor | convite | (some do corpo) · «É mesmo o servidor da Lia» no passo de entrar |
| convite com chave | links | convite |
| código do servidor | colar link | convite (o campo aceita link ou código: «Cole o link aqui») |
| época | interno | (nunca na tela) |
| portaria / batida / admissão | espera | aprovação · «Falta a Lia aprovar você» |
| degrau | interno | (nunca na tela) |
| retransmissor / relay | rede | (some) · em «Detalhes técnicos»: conexão pela nuvem |
| ponto de encontro | rede | (some) |
| identidade (do navegador) | entrada, ajustes | seu perfil neste aparelho · «Sem conta: seu perfil fica só neste aparelho» |
| as 24 palavras | conta | palavras de recuperação (só na tela de criar conta, com explicação) |
| hospedar / quem hospeda | convite, ajustes | criar um servidor seu · «o servidor da Lia», «o computador da Lia» |
| Servidor 2.0 (versão) | convite, início | (some) · em «Detalhes técnicos» |
| endereço (`lia.exemplo.br:8383`) | título do convite | o servidor da Lia / o nome do servidor · endereço em «Detalhes técnicos» |
| Link vencido / link do navegador / outra origem | início, convite | «Precisa de um link novo» |
| Conexão protegida / conexão segura | topo | (some do topo; está implícito) |
| Conexão boa / instável / sinal | faixa, ficha | só quando ruim: «Conexão fraca» |
| Conectado / enlace | chamada | (some; o anel verde diz) |
| Mods / mods deste servidor | ajustes | jogos e ferramentas do servidor (mods) |
| Cargos e permissões | ajustes | quem pode o quê (só para quem administra) |
| Versão desta página | ajustes | usar a versão para computador (em «Avançado») |
| Disponível só no computador | ajustes | o que só dá no computador |
| Segurar para falar / Ao falar | áudio | só enquanto segura o botão / quando você fala |
| Sem som / surdo | faixa | Som desligado |
| Mudo | faixa | Mudo (fica: é palavra comum) |
| Membros | pessoas | Pessoas |
| Sessão / sessões | vários | conversa aberta / servidor aberto |
| Prévia / Ver prévia | anexo | ver a foto |
| sem-rede / SemCaminho / AdmissionPending | falhas | frase de gente + o que fazer |
| persistência / navegador pode apagar | aviso | «Para não perder seu perfil, ponha o SEELE na tela inicial» |
| telemetria, ms, perda, kbps | chamada | (some; fica no diagnóstico) |
| moderação tirou você | fim | «Um moderador tirou você do servidor» |

A bancada `termos-do-celular.cjs` (fase 3) reprova estes termos no texto à vista de toda cena, fora de
«Detalhes técnicos».

## Fase 2 — o desenho

### Navegação (igual no Android, no iOS e no navegador)

```
┌──────────────────────────────┐  área segura de cima (env(safe-area-inset-top))
│ [CL] Casa do Lago ▾      🔍  │  topo: servidor (toque abre o menu do servidor) e canal
│      # geral                 │
├──────────────────────────────┤
│                              │  conteúdo da aba
│                              │
├──────────────────────────────┤
│ 🔊 Sala principal  [🎙][🎧][⇥]│  doca de voz (só numa chamada): Microfone · Som · Sair, com palavra
│ ● Casa do Lago     Mic  Som Sair│
├──────────────────────────────┤
│  ☰ Canais  # Conversa  👥 Pessoas  ⚙ Ajustes │  abas (12 px, alvo 52 px)
└──────────────────────────────┘  área segura de baixo
```

- **Voltar do sistema** (botão/gesto do Android, gesto do iOS e do navegador) fecha o que estiver por
  cima: folha → gaveta → seção de ajustes → chamada aberta → nada (nunca sai do servidor). Já existe
  (`CELULAR.ajudante("empilhar")`); passa a cobrir todas as folhas novas.
- **Teclado:** com um campo em foco, as abas saem e a doca sobe para o alto (já existe); o campo fica
  colado ao teclado. Vale também para os campos das folhas (convite, conta).
- **Paisagem:** a conversa e os ajustes continuam em uma coluna centrada (máx. 600 px); a chamada em
  destaque e a tela cheia usam a largura toda.

### Componentes (todos com tokens existentes)

| Componente | Desenho | Muda o quê |
|---|---|---|
| Topo do servidor | avatar do servidor 32 px, nome do servidor (12 px, apagado, com ▾) em cima do canal (18 px Inter Tight); busca à direita | hoje: só canal e «Servidor · Conexão protegida» |
| Doca de voz | nome da sala + servidor; 3 controles de 60×56 com ícone e palavra; microfone verde quando você está sendo ouvido, vermelho com «Mudo» quando desligado | hoje: 3 ícones 44 sem palavra |
| Aviso da doca | faixa fixa acima da doca, vermelha (microfone cortado/bloqueado) ou laranja (sem conexão), com uma ação | novo |
| Aviso que passa | cartão flutuante de 1 linha, some em 4 s, `role="status"` | novo (voltou do jogo, saiu da sala, a conta chegou) |
| Folha | sobe da borda, alça, título, ações em lista com ícone, «Cancelar» quando não há X | uniformiza as folhas de hoje |
| Linha de lista | 56 px, ícone 24, título 15 px + linha de apoio 13 px, seta | uniformiza ajustes e folhas |
| Cartão de sala de voz | nome, «3 de 8», quem está (quem fala em verde, escrito «falando»), «Entrar na chamada» + «Mudo» | hoje: botão só com ícone |
| Quadro da chamada | anel verde de 3 px em quem fala, ícone de mudo, nome | hoje: sem anel nem mudo |

### O microfone como máquina de estados

O controle que mais importa enquanto se joga. Cada estado tem cor, ícone e palavra próprios, e o
leitor de tela ouve o estado e o que o toque faz.

```
              entrar na sala (permissão concedida)
[fora] ───────────────────────────────▶ [ligado] ◀──toque──▶ [mudo]
   │                                     │  ▲                   (vermelho, «Mudo»)
   │ permissão negada                    │  │ voz detectada → [falando] (verde)
   ▼                                     │  │
[bloqueado] ──abrir ajustes──▶ (volta)   │  └── «Ligar de novo» ──┐
 (folha; continua ouvindo)               ▼                        │
                              seele:celular-microfone cortado → [cortado] (faixa vermelha fixa)
modo «só enquanto segura»: [segurar] ──dedo no botão──▶ [falando] ──solta/sai/tela some──▶ [segurar]
```

- Sair da chamada não pergunta «tem certeza?»: sai e mostra «Você saiu da Sala principal · Voltar»
  por 6 s (desfazer em vez de confirmar). O mesmo para remover um servidor da lista do início.
- Gesto nunca é o único caminho: deslizar para fechar a foto tem o X; toque longo na mensagem tem o
  toque simples; deslizar a gaveta tem a aba Canais.

### As oito jornadas

Cada uma tem telas nos mockups (o roteiro à esquerda do `index.html` lista todas).

1. **Primeira vez, sem conta** — `j1-convite` → `j1-entrando` → (`j1-espera`) → `j1-dentro`.
   Convite com **um** botão principal, o nome visível sem rolar, «Sem cadastro: basta um nome»,
   «Entrar na conta» para quem tem, «Detalhes técnicos» fechado. O título diz de quem é o servidor
   quando o link traz o nome; sem nome, «Entrar no servidor» e o endereço curto em segundo plano
   (antes de conectar o app não sabe o nome: o link de hoje traz o endereço). «Copiar o link» e
   «instalar» saem do convite (vão para Ajustes › Pôr na tela inicial). Ao entrar, um cartão de
   boas-vindas (uma vez por servidor) leva às salas de voz.
2. **Conta** — `j2-inicio` (botão «Entrar» no alto do início), `j2-folha-conta` (folha de e-mail e
   senha, de qualquer lugar), `j2-conta-chegou` (o aviso diz o que veio; servidores da conta marcados;
   amigos com estado ao vivo) e `j2-servidor` (cartão do perfil no alto de Ajustes, dentro do servidor,
   com «Entrar na conta»; a chamada continua). O que chega e quando é das frentes servidores-da-conta
   (t18z) e tempo-real (t196); esta frente desenha e liga a folha e o lugar.
3. **Voz enquanto joga** — `j3-canais` (salas de voz antes dos canais de texto, «Entrar na chamada»
   escrito), `j3-permissao` (explicação antes do pedido do sistema, só na primeira sala),
   `j3-na-sala` (a doca), `j3-chamada` (grade com anel de quem fala e controles grandes), `j3-voltou`
   (voltou do jogo: «Você continuou na Sala principal»), `j3-cortado` (o celular cortou o microfone:
   faixa fixa com «Ligar de novo»), `j3-negado` (bloqueado: passo a passo e «Abrir ajustes do celular»
   no nativo; continua ouvindo).
4. **Mensagens e fotos** — `j4-conversa`, `j4-folha` (ações primeiro), `j4-respondendo`,
   `j4-anexar`, `j4-imagem` (tela cheia com fechar, salvar, pinça e deslizar). Reações: o servidor não
   tem; fora deste trabalho.
5. **Tela e câmera em destaque** — `j5-grade`, `j5-destaque`, `j5-cheia`. O palco e a tela cheia são
   do palco-da-chamada (t193); aqui ficam o lugar no celular, a doca no destaque e a saída sempre à
   vista.
6. **Perfil e aparência** — `j6-ajustes` (reorganizado em Você · Voz · <servidor> · Ajuda),
   `j6-perfil`, `j6-aparencia` (brilhos dos outros: brilho-opcional, t197).
7. **Convites e links** — `j7-menu` (o nome do servidor no topo abre o menu), `j7-convidar`
   (compartilhar pela folha do sistema e copiar; sem permissão, diz a quem pedir), `j7-link-chegou`
   (abrir outro convite sem derrubar a chamada).
8. **Configurações em linguagem simples** — `j8-som`, `j8-so-pc`.

Estados: `j-pessoas` (contagem certa), `e-sem-rede` (faixa no alto, não a tela inteira),
`e-saiu-da-sala`, `e-expulso`, `e-link-vencido` (o que houve, por quê, o que fazer).

### Ponte com o app nativo (combinada com o nativo-celular, t19c)

- O casco põe, antes da primeira pintura, `data-casca="celular"` e `data-nativo="android"|"ios"`.
  A interface esconde no nativo o que é só do navegador: instalar na tela inicial, «abra no
  navegador», versão desta página, avisos de identidade do navegador.
- `ui/ponte-celular.js` é do t19c (só ganchos, sem desenho e sem frase; carrega logo depois de
  `base.js`; fora do app nativo não faz nada). O nome não começa com `celular-` porque a guarda G5 de
  `tests/celular.rs` proíbe chamar o Rust nos `celular-*.js`: a ponte chama, a moldura não, como na
  `ponte-web.js`. Expõe
  `CELULAR_NATIVO = { plataforma, permissoes(), pedirPermissoes(quais), abrirAjustes() }`.
- Eventos no `document` (CustomEvent), que a interface consome igual no nativo e no navegador (no
  navegador esta frente os emite a partir de `visibilitychange`, `MediaStreamTrack.onmute/onunmute` e
  do `AudioContext` interrompido):
  - `seele:celular-acao` `{acao: "mudo"|"sair", mudo}` — veio da notificação ou da tela bloqueada;
  - `seele:celular-microfone` `{estado: "cortado"|"devolvido", motivo}` — ligação, outro app, sistema;
  - `seele:celular-vista` `{estado: "frente"|"fundo"}` — foi para o jogo, voltou.
- Mudo e saída vindos da notificação passam pelo mesmo caminho do Rust que `set_muted` e
  `leave_voice_room`: o retrato reflete, e a interface relê ao acordar.
- O que o nativo não faz, e a interface esconde com `data-nativo`: a oferta de atualização do
  desktop (o atualizador compila no app, mas não serve no celular) e instalar MOD por pasta (responde
  «nada escolhido»).
- **Tela cheia no nativo é no-op** (a API de tela cheia não age no WebView). Por isso a tela cheia do
  celular (`j5-cheia`) é da própria interface: o quadro toma a tela, topo, doca e abas saem, a área
  segura é respeitada e o voltar do sistema sai dela. No navegador a mesma tela também pede a tela
  cheia do navegador, quando ele deixa.
- Notificação do Android (textos desta frente): «Na chamada · <sala>», «<servidor>», botões
  «Desligar microfone»/«Ligar microfone» e «Sair da chamada».

### Coordenação com as outras frentes

| Frente | O que esta frente usa | Como |
|---|---|---|
| palco-da-chamada (t193) | destaque e tela cheia | o celular só posiciona e mantém a doca e a saída |
| anexos-e-perfis (t198) | cartão de imagem e visualizador | a conversa do celular mostra o cartão dele; o visualizador ganha a barra do celular |
| tempo-real (t196) | perfil e amigos ao vivo | os nós que ele atualiza são os mesmos; nada novo aqui |
| servidores-da-conta (t18z) | o que a conta traz | a folha de conta e o aviso «sua conta trouxe…» leem o resultado dele |
| um-lugar-na-chamada (t195) | chamada num aparelho só | o aviso «você está na chamada no computador» usa o aviso da doca |
| brilho-opcional (t197) | liga/desliga brilhos dos outros | a linha em Aparência chama a preferência dele |

### Acessibilidade (meta: WCAG 2.2 AA)

- Alvo de toque ≥ 44×44 (o desenho usa 48–60 nos controles de voz); contraste ≥ 4,5:1 em texto
  (tokens já medidos: osso-apagado 7,7:1, rótulo 6,2:1, laranja-claro 7,8:1 no laranja-fraco).
- Estado nunca só por cor: «Mudo», «falando», «Conexão fraca» escritos.
- Leitor de tela: controles com `aria-pressed` e rótulo que diz o estado e o que o toque faz (já é o
  padrão de hoje); folhas `role="dialog"` com foco preso e devolvido; avisos em `role="status"` e o do
  microfone cortado em `role="alert"`; o foco programático não pinta o anel (só `:focus-visible`).
- Fonte grande: `--cel-escala` (o texto dinâmico do iOS) continua; nada em altura fixa que corte texto.
- Movimento: a Chama que respira e os avisos respeitam `prefers-reduced-motion`.

## Fase 3 — plano de implementação e prova

1. Frases novas e trocadas em `FRASES_DO_CELULAR` (o glossário acima).
2. Topo do servidor com o nome do servidor; menu do servidor no toque.
3. Doca de voz com palavras e estados (falando, mudo); aviso da doca; avisos que passam.
4. Eventos `seele:celular-*` (consumo, e emissão no navegador); folha de permissão; folha de bloqueado.
5. Convite: nome à vista, um botão principal, «Entrar na conta», detalhes técnicos; falha sem JSON cru.
6. Conta: botão no início, folha de entrar (usa `conta-web.js`), cartão em Ajustes do servidor.
7. Ajustes reorganizados; frase de contexto fora das seções; Aparência e Áudio em palavras simples.
8. Canais: salas de voz com «Entrar na chamada» e «Mudo» escritos; Pessoas com contagem certa.
9. Queda como faixa; fim com «Voltar ao início»; folhas uniformes; foco sem anel programático.
10. Início: nomes inteiros, «Remover» fora da linha, sem «Amigos» sem conta.

Prova: bancada `jornadas-do-celular.cjs` (as oito jornadas × 4 medidas, a paisagem e o 360×800 de três
botões × Chromium e WebKit), axe-core sem violação em cada tela, o glossário conferido na mesma
bancada em toda tela (o texto à vista, fora de «Detalhes técnicos»), mutantes (cada bancada reverte o
conserto e tem de reprovar), capturas `depois/` lado a lado com `antes/`, revisão de design das
capturas finais. `tests/celular.rs` (G1–G5, P10) e as bancadas de celular existentes continuam
passando.

### Ajustes do coordenador (t6f) e o que mudou ao implementar

- **A única limitação do celular é hospedar um servidor.** Tirar e bloquear pessoas, criar e renomear
  salas e canais, cargos («Quem pode o quê») e MODs existem no celular. «Só no computador» diz só
  «Criar um servidor seu». Os MODs no celular são a mesma seção do desktop, ligar e desligar pelo
  catálogo assinado (protocolo 19, 3d3db6ae), sem «Instalar de uma pasta» no nativo e na web.
- **Mostrar a tela:** no app Android, quando o casco provar a captura (`CELULAR_NATIVO.podeMostrarTela`,
  falso até lá e sempre falso no iOS): o botão TELA aparece na faixa da chamada e aperta o mesmo
  `operador-vista` do desktop. No iPhone fica para depois da conta paga (ReplayKit); na web do celular
  o navegador não deixa. Sem o casco que pode, o botão não existe (nada de botão que não funciona).
- **Reações a mensagens:** lacuna para o dono (o Discord tem; o servidor não). Não inventadas.
- **Entrar na conta:** pela seção Conta, a primeira dos Ajustes, que usa a `conta-web.js` na web e o
  painel da conta no nativo; o «Entrar» do início abre a mesma seção, e de dentro do servidor ela abre
  sem derrubar a chamada.
- **Medidas:** as quatro em retrato, a paisagem do convite e o Android de 360×800 com a barra de três
  botões (360×728 à página).
- **O microfone cortado (D7):** a faixa vermelha fica enquanto o sistema não devolve o microfone, e
  «Seu microfone voltou» passa quando devolve. Não há «Ligar de novo»: o microfone volta quando o
  sistema o devolve (a ligação acaba, o outro app solta), e um botão que pede de novo não tem o que
  fazer antes disso.
- **Letra de 12 px para cima** em todo texto de uso corrente: o gerador do `celular-texto.css` põe o
  piso, e as regras escritas à mão subiram. Ficam de fora as iniciais em caixa fixa (avatares).
- **O painel da conta** (24 palavras, recuperar, perfis guardados) é o mesmo do desktop e da frente das
  contas (t18z) e guarda os termos dele; a bancada os aceita só nas cenas da conta.
- **Sem cartão de boas-vindas, sem menu no nome do servidor e sem folha de convidar** (j7): ficaram
  para depois (RELATORIO, o que ficou de fora).

## Fora deste trabalho

- Reações a mensagens (o servidor não tem): lacuna anotada para o dono.
- Criar um servidor pelo celular (o celular não hospeda, ADR 0057). Mostrar a tela: só no app Android
  quando a captura estiver provada.
- O casco nativo, o serviço de voz em segundo plano e a notificação (nativo-celular, t19c).
- O conteúdo do palco, do visualizador de imagem e do perfil ao vivo (t193, t198, t196).
