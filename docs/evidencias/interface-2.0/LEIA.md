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

**Os textos são os finais da 2.0** (o glossário aplicado, sem caixa alta). As
capturas foram regeradas depois da junção das quatro frentes (textos, visual,
navegação e marca). A tabela abaixo compara **estrutura e comportamento**, e não
frase por frase.

## Como regerar

```sh
PLAYWRIGHT=/caminho/para/node_modules/playwright node tools/capturas-interface-2.cjs
```

- Sem argumento, grava em `docs/evidencias/interface-2.0/`. Uma pasta como
  primeiro argumento grava nela; `--so nome,nome` roda só essas cenas.
- Precisa do Chromium do Playwright (o mesmo das bancadas;
  `apps/seele-app/bancada/playwright.cjs` diz de onde ele vem).
- Leva menos de um minuto. Sai com 1 se alguma cena estourar (erro de página
  ou de roteiro). No fim, lista os comandos que a ponte simulada respondeu com
  `null`: é o que falta na massa, se alguém quiser completá-la.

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

| Captura | O que bate | O que difere, e por quê | O que o app real não tem |
| --- | --- | --- | --- |
| `desktop-boas-vindas` | «Boas-vindas ao SEELE», o subtítulo ao lado da LE acenando, com brilho e sombra de chão | O protótipo tem uma tela de boas-vindas só. No app, o herói entra no alto da entrada de sempre, e só na primeira abertura (lista de servidores vazia, ADR 0078); com um aviso de falha à vista o herói recolhe ao título, para a falha caber na janela; embaixo continuam os três painéis (onde você está, ligar direto, seu servidor). O subtítulo do protótipo («Não pedimos e-mail nem senha») negava a conta opcional, e foi trocado | «Começar», «Já tenho as 24 palavras» e «Explorar sala de exemplo»: o app não tem sala de exemplo, e recuperar pela frase fica em Configurações → conta |
| `desktop-conversa` | Trilha, coluna do servidor com salas e canais, conversa, coluna de pessoas; o servidor acima do nome do canal; quem fala na sala marcado | O alto do app é uma faixa discreta com o nome do servidor, e não a barra «SEELE \| Aplicativo». As salas de voz vêm antes dos canais, com «Entrar na sala». As pessoas se agrupam por onde estão (fora de sala, na sala, no servidor), e não em «Na chamada» e «Disponíveis». O app tem a barra de medidas da chamada no rodapé e «Pessoas banidas» no pé da coluna de pessoas. Sem imagem de perfil na massa, o app mostra as iniciais | O cartão «Tela de Bia · Ao vivo» dentro da conversa: no app, a tela compartilhada só aparece na chamada. Os botões de Início e de Mods na trilha |
| `desktop-chamada` | A tela da Bia em destaque, os cartões de quem está na sala, os controles embaixo, a coluna de pessoas | No app, a tela compartilhada é um palco acima da grade (silenciar, volume, tela cheia, parar de assistir), e não um ladrilho da grade. Os controles são só ícones, sem rótulo (o nome está na dica e no leitor de tela). A tela da chamada recolhe a coluna de canais atrás do botão «Salas e canais», como já fazia antes da 2.0. A imagem cabe no palco: a 1440 × 900, palco de 482 px e imagem de 335, sem rolagem (antes da passada visual, 380 e 540, com a parte de baixo sob rolagem) | A câmera de quem olha na grade: o app tem câmera, mas a ponte simulada não tem vídeo de câmera |
| `desktop-chamada-em-outro-servidor` | O painel da chamada acima do nome, com «Conexão boa», a sala, o servidor de lá e os controles; a vista na Oficina lunar | Sem caixa no meio: a linha «Sua voz está em…» com «Trazer a voz para cá» saiu, e entrar numa sala daqui leva a chamada para cá com um clique (ver `troca-de-chamada/`, abaixo). O app acrescenta o selo «Voz» na trilha. O canal vazio fica sem frase, e o protótipo diz «Ainda não há mensagens» | — |
| `desktop-adicionar-servidor` | A janela «Adicionar um servidor» com as duas escolhas, entrar com um convite e criar um servidor, por cima da sessão | O fundo é escurecido pelo app | — |
| `desktop-previa-convite` | A prévia antes de entrar: voltar, fechar, «Confira antes de entrar», o cartão com a sigla, «Convite por link», o botão de entrar | O app mostra o **endereço** onde o protótipo mostra o nome («Noite de jogos»): o link não traz nome, e o app só sabe o nome de um servidor em que já entrou. A frase única do protótipo vira uma lista do que o app sabe (ainda não entrou, convite de uso único, aprovação ou senha, o servidor atual continua aberto). O botão é «Entrar», e não «Pedir para entrar» | O nome do servidor antes da primeira entrada |
| `desktop-menu-do-servidor` | O menu sob o nome do servidor, com os ícones do protótipo e os mesmos itens: configurações do servidor, convidar pessoas, pedidos para entrar, cargos, moderação, Mods, meus servidores | O app acrescenta «Sair do servidor». Cada item só aparece para quem pode usá-lo (pedidos só para quem hospeda; moderação só com permissão de banir) | — |
| `desktop-conta` | As configurações pessoais na engrenagem junto ao nome, na conta: a conta é opcional, e as 24 palavras são a identidade escrita de outro jeito | No protótipo é uma janela com abas (Áudio, Vídeo, Privacidade, Conta, Aparência). No app é uma tela inteira com a lista de seções à esquerda (Microfone e som, Atalhos, Aparência, Identidade, Conta, Rede, Versões, entre outras); as do servidor ficam no menu do nome do servidor, e nunca as duas portas lado a lado. A conta traz e-mail e senha, entrar ou criar, mostrar a frase, recuperar pela frase e as identidades guardadas | A faixa «Demonstração»: no app a conta é de verdade |
| `desktop-mods` | Os mods do servidor, ligados e desligados, com salvar e descartar | No protótipo é uma janela com três interruptores, nome e descrição. No app são as configurações do servidor, em tela inteira, com abas (instalados, catálogo, armazenamento, permissões, diagnóstico). Cada mod diz o pacote, a versão, a revisão e o estado, com ligar, desligar e apagar; a primeira linha explica «Mods acrescentam jogos e ferramentas ao servidor.» | O nome amigável e a descrição de cada mod: o app mostra o identificador do pacote (`vale/enquetes`) |
| `desktop-pedidos` | O pedido da Nina, com Recusar e Aprovar | No protótipo é uma janela pequena. No app é «Quem pode entrar neste servidor», em tela inteira: os pedidos para entrar, com o código de segurança para conferir, os já decididos, os convites e, ao lado, a senha, o convite e «Exigir aprovação para entrar» | — |
| `desktop-convite` | «Convidar pessoas» dá o link do convite, o link do navegador e o código curto, cada um com o seu copiar | No protótipo é uma janela. No app, «Convidar pessoas» abre a seção «entrada no servidor» das configurações do servidor, que diz até onde o link chega, quando ele vence, e guarda os links completos de reserva | — |
| `desktop-compartilhar` | A escolha do que mostrar em cartões com prévia (a tela inteira, uma janela, outra), e a frase de que quem assiste não ouve a própria voz de volta | O app acrescenta resolução, quadros por segundo e incluir som, e pede «Compartilhar» para começar | — |
| `celular-canais` | Os canais e as salas do servidor, com quem está na sala | No protótipo é uma gaveta sobre a conversa. No app é a aba Servidor (abas Servidor, Conversa, Pessoas, Ajustes), com os servidores numa trilha no alto, as salas antes dos canais («Entrar na sala», «Mudo») e a nota de que criar e apagar salas e canais é pelo app no computador | «Adicionar servidor» dentro da lista: no app é o «+» da trilha |
| `celular-conversa` | O canal no alto com o servidor acima, a conversa, o campo de escrever, as abas no pé | A própria mensagem vem num balão à direita. A quarta aba é Ajustes | — |
| `celular-chamada` | A tela da Bia no alto, os cartões em duas colunas, a sala no pé com sair | No app, a faixa da voz desce ao pé (recolher, sair, som, segure para falar) e as abas somem enquanto a chamada está aberta. O palco tem «Tela cheia» | A fileira de cinco controles com rótulo (silenciar, som, câmera, tela, sair) |
| `celular-chamada-no-texto` | A conversa com a sala de pé numa faixa acima das abas | A faixa do app diz quem fala e o sinal, e traz «Sair», «Som» e «Segure» (falar segurando) | — |
| `celular-convite` | A entrada pelo link do convite, com o campo do nome e «Entrar» | O protótipo é uma página de convite com o nome do servidor e «Como você quer aparecer?». O app pergunta «entrar em 192.168.0.12:8383?» com o endereço, a versão, a validade do link e a identificação do servidor para conferir, e oferece «Agora não» | O nome do servidor (o link não o traz) e «Explorar sala de exemplo» |
| `web-desktop-conversa` | A mesma casa do app no navegador do computador, com a Lia | É a casca larga: sem a faixa do alto, com o endereço curto sob o nome do servidor | Os mesmos de `desktop-conversa` |
| `web-desktop-convite` | O convite aberto numa aba do computador, com a LE na entrada | O protótipo é uma página de convite com o cartão do nome. No app, a entrada da casca larga (as boas-vindas com a LE ao fundo e a faixa que diz de onde a página veio) abre «onde você já esteve» com o endereço do convite posto, esperando Entrar; o nome é pedido depois | O nome do servidor no convite e «Explorar sala de exemplo» |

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

## Fora desta lista

O protótipo tem mais cinco capturas que não foram pedidas aqui:
`celular-tela`, `desktop-nuvem`, `desktop-recuperacao`, `desktop-servidores` e
`web-desktop-previa-convite`.
