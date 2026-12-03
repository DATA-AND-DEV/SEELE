# Interface 2.0 — o app real ao lado do protótipo

Capturas do app **real** (a `apps/seele-app/ui/` de verdade, sem nenhuma
mudança), com os mesmos nomes e enquadramentos das capturas do protótipo
aprovado (`app-interface/capturas-interface/`, no worktree do site):

- desktop e página no computador: 1440 × 900 a 2x (2880 × 1800);
- celular: 390 × 844 a 3x (1170 × 2532).

A massa é a do protótipo, para cada par poder ser lido lado a lado: o «Clube do
Vale», com o #geral e o #combinar-partidas, a «Sala de jogos», a Bia, o Ravi e o
Teo, quem olha (o Alex no desktop, a Lia na página e no celular), a «Oficina
lunar» como segundo servidor, e as mesmas mensagens. O relógio está parado em
03/12/2026, 20:47, em Brasília.

**Depois da passada de fidelidade ao protótipo** (ramo `feat/i2-fidelidade`): o dono viu as
capturas da 2.0 e sentiu falta do que o protótipo tinha. Os personagens SEE e LE são do site e saíram
do app (a Chama está no lugar deles), e a aparência e a organização de cada tela seguem o
protótipo, mantendo o que o app faz de verdade. Cada diferença, com a decisão tomada, está em
[`DIFERENCAS.md`](DIFERENCAS.md); a tabela abaixo resume.

**As imagens lado a lado** (protótipo à esquerda, app à direita, 2000 px de largura) estão em
[`comparacao/`](comparacao/), uma por tela, com o mesmo nome da captura.

## Como regerar

```sh
PLAYWRIGHT=/caminho/para/node_modules/playwright node tools/capturas-interface-2.cjs
```

- Sem argumento, grava em `docs/evidencias/interface-2.0/`. Uma pasta como
  primeiro argumento grava nela; `--so nome,nome` roda só essas cenas.
- Precisa do Chromium do Playwright (o mesmo das bancadas;
  `apps/seele-app/bancada/playwright.cjs` diz de onde ele vem).
- São 24 cenas, as mesmas 24 capturas do protótipo. Leva menos de um minuto. Sai com 1 se alguma cena estourar (erro de página
  ou de roteiro). No fim, lista os comandos que a ponte simulada respondeu com
  `null`: é o que falta na massa, se alguém quiser completá-la.

As imagens lado a lado de `comparacao/` saem das capturas do protótipo
(`capturas-interface/` do protótipo aprovado) e destas, com o protótipo à esquerda (o roteiro
que as monta ficou fora do repositório: é uma colagem de duas imagens, cada uma reduzida a
1000 px de largura, 20 px entre elas, com o rótulo laranja numa faixa de 40 px em cima).

As capturas de `troca-de-chamada/` têm roteiro próprio, com a página e o servidor de verdade
(`tools/capturas-troca-de-chamada.cjs`; o uso está no alto dele).

`docs/evidencias/` está no `.gitignore` (é onde as bancadas escrevem). Estes
arquivos foram versionados à força (`git add -f`); depois disso o Git os
acompanha normalmente, e regerar mostra a diferença.

## Como funciona

`tools/capturas-interface-2.cjs` serve a `ui/` como está e põe um
`window.__TAURI__` simulado antes do primeiro script, como
`apps/seele-app/bancada/telas.cjs` e `tools/bancada-do-celular.py` fazem. Ele
**não é bancada**: não confere nada e não reprova o produto. Por isso mora em
`tools/`, e não em `apps/seele-app/bancada/`, onde o CI cobra cada arquivo.

- A página vem de `https://192.168.0.12:8384`, que é a origem que um
  convidado veria. Nenhum servidor escuta ali: o Playwright atende cada pedido
  com o arquivo da `ui/`, e recusa qualquer pedido a outra origem.
- O desktop sai com a CSP do `tauri.conf.json`. O celular e a página no
  computador recebem a marca da casca (`data-casca`) por um script servido
  antes de todos, que é o que a ponte do navegador faz no produto.
- A sessão do desktop é desenhada como as bancadas a desenham (`desenhar`). No
  celular e na página, a sessão abre pelo `conectar` da casca. O retrato traz o
  protocolo lido de `crates/seele-proto/src/version.rs`, como o de verdade.
- Rodado duas vezes, o roteiro escreve os mesmos bytes.

**O que a ponte simulada não dá, a cena põe**, e o roteiro diz isso no
comentário de cada uma:

- **a imagem da tela compartilhada.** A ponte não tem H.264 para o
  decodificador. A cena abre a transmissão pelo evento de verdade
  (`ScreenOpened`) e entrega ao `pintar` do palco (quem desenha cada quadro
  decodificado no produto) um quadro pintado à mão num canvas;
- **as prévias das janelas** em «Compartilhar a tela», pelo evento
  `seele://previa-de-tela`, pintadas do mesmo jeito;
- **a identidade da página** no convite do celular. A de verdade precisa do
  `.wasm`, que não mora na `ui/`. A cena cria a identidade do produto
  (`criarIdentidadeDoNavegador`) com `analisar` e `conectar` trocados, como a
  bancada do celular faz;
- **o link aberto na página do computador.** Sem a identidade da página,
  `oferecerOLinkDoNavegador` não roda. A cena faz o que ele faz: abre
  a lista de servidores e põe o endereço do convite no campo;
- **os valores do convite** (link curto, código, validade do link do
  navegador) e os três MODs instalados são inventados pela cena, no formato
  que o Rust manda.

## Protótipo × app real

| Captura | Como ficou | O que o app real tem a mais, ou não tem |
| --- | --- | --- |
| `desktop-boas-vindas` | A Chama grande com o brilho laranja no lugar da LE; uma marca só no alto (a da faixa da janela é da sessão); «Começar» (abre o perfil) e «Já tenho as 24 palavras» (abre a conta, no recuperar), só na primeira abertura, sem nome escolhido — com um nome, as duas saem | Os três painéis da entrada embaixo (onde você está, ligar direto, seu servidor). Não há sala de exemplo nem assistente de quatro passos: o app cria a identidade sozinho |
| `desktop-recuperacao` | As 24 palavras na grade de três colunas do protótipo, dentro da caixa das Configurações | — |
| `desktop-servidores` | A lista de servidores com a sigla em laranja e «Abrir →» | — |
| `desktop-conversa` | Faixa do alto com a Chama e SEELE; trilha com Início e separador; «Canais de texto» antes de «Salas de voz»; a sala como item de lista com quem está dentro e as barras de quem fala; cabeçalho com o `#` em caixa; «Escrever em #geral», Enviar com o avião de papel e a dica do Enter; «Membros 4» com «Na chamada» e «Disponíveis», a situação sob o nome e «Convidar pessoas» logo abaixo da lista (o Alex é o dono do servidor, como no protótipo; quem não pode convidar não vê o botão) | O anexar (clipe), a busca, criar/renomear/apagar canais e salas (aparecem com o ponteiro), a hora das mensagens seguidas (com o ponteiro). A barra técnica virou «Detalhes técnicos» recolhidos. Não tem o cartão «Tela de Bia» na conversa: a tela compartilhada só aparece na chamada |
| `desktop-chamada` | A coluna do servidor continua à vista; cabeçalho com o alto-falante em caixa; «3 na chamada · Bia está falando» e o estado da conexão (que abre os detalhes técnicos); ladrilhos com nome e estado; controles com a palavra do protótipo, numa saída só; «Convidar pessoas» sob os membros | A tela compartilhada é um palco acima da grade (com silenciar, volume, tela cheia, parar de assistir e a escolha entre transmissões), e não um ladrilho da grade. A câmera de quem olha não aparece: a ponte simulada não tem câmera |
| `desktop-chamada-em-outro-servidor` | O painel da chamada com «Conexão boa» (abre os detalhes técnicos), a sala e o servidor de lá («Sala de jogos · Clube do Vale»), e os cinco controles na ordem do protótipo; o canal vazio com a frase do protótipo; a sala vazia como «Sala de jogos 0»; «Disponíveis · 1». Sem caixa no meio: entrar numa sala daqui leva a chamada para cá com um clique (ver `troca-de-chamada/`, abaixo) | — |
| `desktop-adicionar-servidor` | A janela com as duas escolhas e os chevrons de traço do protótipo | — |
| `desktop-previa-convite` | A prévia com a regra da porta primeiro, com o escudo laranja | O endereço no título: antes de entrar o app não sabe o nome do servidor |
| `desktop-menu-do-servidor` | As medidas e os ícones do protótipo, «Mods», o número de pedidos em laranja, «Pessoas banidas» e «Moderação» | «Sair do servidor». Cada item só aparece para quem pode usá-lo |
| `desktop-conta` | A caixa das Configurações sobre a sessão desfocada, com ✕; «Conta opcional» e «Criar conta» como ação principal | O índice em coluna (dez seções reais) |
| `desktop-mods` | A caixa, a chamada laranja do alto e «Descartar alterações» / «Salvar alterações» | Ativar/Desativar, versão e código (o app não recebe nome legível nem descrição de um mod) e as abas Catálogo, Armazenamento, Permissões e Diagnóstico |
| `desktop-pedidos` | «Pedidos para entrar» numa caixa compacta, os pedidos primeiro e a nota do protótipo | Os decididos, os convites e «Como se entra», na mesma rolagem |
| `desktop-convite` | «Convidar pessoas»: o link de convite com «Copiar link» e o código curto com «Copiar código» | O convite para quem tem o app e os links de reserva, em «Detalhes técnicos» recolhidos |
| `desktop-nuvem` | Dentro da caixa das Configurações | — |
| `desktop-compartilhar` | «O que você quer mostrar?», quem vê, e o ✕ redondo | Resolução, quadros por segundo e incluir som |
| `celular-canais` | A gaveta de canais sobre a conversa, com a trilha e o `+` no alto, e as abas Canais, Conversa, Pessoas e Ajustes | Ajustes como quarta aba (saída de MOD, regra do núcleo) |
| `celular-conversa` | O canal com o servidor acima, a conversa, o campo e o Enviar cinza com o campo vazio | — |
| `celular-chamada` | O palco com as palavras do app e os controles embaixo da imagem; a faixa da voz no pé | Sem a fileira de cinco controles: no navegador não há câmera nem tela, e os controles já estão na faixa |
| `celular-chamada-no-texto` | A conversa com a faixa da sala acima das abas | O SOM como terceiro botão da faixa |
| `celular-convite` | O título com o endereço e a ficha técnica em «Detalhes técnicos» fechada | O nome do servidor (o link não o traz) |
| `celular-tela` | A tela cheia com a barra «Bia · Tela», «Ao vivo» e o X redondo | — |
| `web-desktop-conversa` | A mesma casa do app no navegador; a Chama no alto do trilho, porque na página não há a faixa do alto | O endereço curto sob o nome do servidor |
| `web-desktop-convite` | A entrada larga com o endereço do convite posto, esperando Entrar | O cartão «Você recebeu um convite» do protótipo pediria uma tela nova na página |
| `web-desktop-previa-convite` | A prévia do convite na página | O endereço no título |

## A troca de chamada entre servidores (`troca-de-chamada/`)

Capturas do app **de verdade** (a página com o `seele_web.wasm`, entrando em dois
`servidor_da_bancada` hospedados como o app hospeda; nada simulado), gravadas
por `tools/capturas-troca-de-chamada.cjs`, nos dois enquadramentos do protótipo
(`desktop-*` a 1440 × 900 @2, `celular-*` a 390 × 844 @3). A pessoa está na Sala
de jogos do Clube do Vale, com o microfone desligado, e olha a Oficina lunar:

| Captura | O que mostra |
|---|---|
| `*-antes` | A vista na Oficina lunar com a chamada no Clube do Vale: o painel da chamada (no celular, a faixa de voz) diz «Sala de jogos · Clube do Vale»; nenhuma caixa «Sua voz está em…» |
| `*-depois` | Um clique em «Entrar na sala» da Sala de jogos da Oficina lunar: a chamada abre lá, sem confirmação nem tela no meio; o microfone continua desligado |
| `*-depois-no-canal` | De volta ao canal: o painel (ou a faixa) diz «Sala de jogos · Oficina lunar» |

O roteiro confere, pelos retratos dos dois servidores, que a voz saiu do Clube
do Vale e entrou na Oficina lunar, que o mudo seguiu, e que nenhuma caixa abriu.
