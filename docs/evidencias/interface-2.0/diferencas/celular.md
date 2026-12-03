# Diferenças do celular: protótipo aprovado × app real

Escopo: `celular-canais`, `celular-conversa`, `celular-chamada`, `celular-chamada-no-texto`,
`celular-convite` e `celular-tela` (cena nova no script). Fontes: capturas do protótipo
(`app-interface/capturas-interface/`), o código dele (`src/prototipos/interface/`: `main.tsx`,
`shell.css`, `Room.tsx`, `room.css`, `Call.tsx`, `call.css`, `Entry.tsx`) e as capturas do app
em `docs/evidencias/interface-2.0/` antes desta passada (base `e2b52693`).

Regras de decisão (do pedido): o protótipo manda na aparência e na organização; o que o app
faz de verdade fica, com um caminho à vista; o que o protótipo não previu segue o espírito
dele e vira **decisão do agente**.

Duas regras do produto, que a bancada do celular (`tools/bancada-do-celular.py`) cobra e esta
passada não desfaz, orientam várias decisões:

- **o núcleo fica sempre ao alcance** (spec 0.16 §6 e §7): o MUDO, o SOM, o SAIR da faixa de
  voz e a aba AJUSTES (a saída de um MOD) nunca ficam cobertos, nem por diálogo de MOD;
- **o estado da conexão fica no alto de toda aba** (o selo `Trust`: «Conexão protegida»,
  «Servidor não conferido»…), porque é o aviso de segurança do celular.

## Comum às telas da sessão (canais, conversa, chamada, chamada no texto)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Navegação inferior: quantas | 3: Canais, Conversa, Pessoas | 4: Servidor, Conversa, Pessoas, Ajustes | decisão do agente: Canais, Conversa, Pessoas como no protótipo, e Ajustes fica como quarta (é a saída de um MOD e tem de ficar acordada com diálogo aberto, spec §7); também se chega a Ajustes pela engrenagem do rodapé da gaveta, como no protótipo |
| Navegação inferior: nome da 1ª | «Canais», ícone de lista (☰) | «Servidor», ícone de duas caixas | seguir o protótipo |
| Navegação inferior: ícone da Conversa | `#` | balão | seguir o protótipo |
| Navegação inferior: desenho | ícone 18 px ao lado do rótulo, 12 px peso 560, cinza claro, fileira de 43 px, fundo `#1b1c22`, borda de cima `#35343e` | ícone em cima do rótulo, 14 px, a ativa em laranja | seguir o protótipo (ícone ao lado), mantendo a ativa marcada em laranja (`aria-current`) e o alvo de 44 px |
| Cabeçalho | 62 px, borda embaixo: ícone do lugar (`#` ou alto-falante, laranja), nome do servidor em 10–11 px em cima, nome do canal/sala em 19 px peso 680 | selo «Servidor · Conexão protegida» em pílula azul + título gigante (`#geral` 40 px, `Sala de jogos` 48 px) | seguir o protótipo no cabeçalho; manter (motivo: o estado da conexão é o aviso de segurança do celular, à vista em toda aba) o selo, numa linha fina sem pílula acima do cabeçalho |
| Busca da conversa | não tem | botão redondo de 44 com lupa ao lado do título | manter (função real: buscar na conversa), como ícone no canto direito do cabeçalho compacto |
| Faixa da chamada (barra compacta) | `‹` + nome da sala (negrito) + «Clube do Vale · ● Conexão boa» + microfone (44, canto 12) + sair (44, vermelho escuro) | borda verde à esquerda, «Sala de jogos 3/8», «Bia fala · sinal 94», três botões redondos com rótulo (Sair, Som, Segure) | seguir o protótipo: seta, nome, servidor · qualidade (as mesmas palavras do painel da chamada do desktop), botões quadrados de 44 só com ícone; decisão do agente: o SOM fica como terceiro botão (função real, e fora da chamada a faixa é o único lugar dele) e a ocupação «3/8» fica ao lado do nome; os estados que já trocavam a segunda linha (reconectando, áudio abrindo) continuam trocando |
| Faixa dentro da chamada | a mesma barra, `‹` | «▾ Minimizar» no lugar do nome | seguir o protótipo: o nome da sala continua, a seta gira para baixo e o rótulo de leitor de tela diz «Recolher a chamada»; decisão do agente: a segunda linha diz «Minimizar» enquanto a chamada está aberta (o toque recolhe, e sem a palavra a seta sozinha não diz isso) |
| SEGURE (aperte para falar) | não existe | o MUDO vira «Segure» | manter (função real: modo segurar para falar); a palavra fica no rótulo de leitor de tela e o botão ganha o estado visual |

## celular-canais (a gaveta de canais)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Organização | gaveta da esquerda (min(305 px, 88 vw)) por cima da conversa escurecida, com X para fechar | página inteira da aba SERVIDOR | seguir o protótipo: gaveta sobre a conversa escurecida, X e toque fora fecham (voltam à Conversa); decisão do agente: a gaveta para acima da faixa de voz e da navegação, que ficam ao alcance (regra do núcleo) |
| Cabeçalho da gaveta | marca do servidor (37 px, canto 11), nome 16 px peso 650, subtítulo «Servidor de amigos», seta do menu, X | selo + «Clube do Vale» gigante no topo, e de novo «Clube do Vale» com seta | seguir o protótipo: marca (a sigla do servidor), nome, subtítulo e seta do menu do servidor, X; manter (função real) o endereço como subtítulo, já que o app não tem a descrição do servidor |
| Trilha de servidores | não aparece no celular; trocar é pelo menu do servidor («Meus servidores») | Chama + «CDV» + «+» deitados no alto | decisão do agente: fica, compacta, no alto da gaveta, acima do cabeçalho do servidor (trocar entre as conversas abertas é função real e a bancada exige a trilha acima das salas); quadrados de 44, canto 12; a Chama decorativa sai |
| Ordem dos grupos | «Canais de texto» e depois «Salas de voz» | «Salas de voz» e depois «Canais» | seguir o protótipo |
| Título dos canais | «Canais de texto» | «Canais» | seguir o protótipo |
| Linha de canal | `#` cinza + nome 14 px, 40 px de altura, sem divisória; o atual com fundo `#392b28` e texto `#ffb284` | `#` laranja + nome 17 px, divisória entre linhas, atual sem destaque de fundo | seguir o protótipo (alvo de 44 px) |
| Linha da sala de voz | alto-falante + nome + contagem num selinho (`2`); tocar entra | cartão com «Sala de jogos 2/8» e dois botões «Entrar na sala» e «Mudo» | seguir o protótipo: linha com alto-falante, nome e selinho; tocar a linha entra; decisão do agente: o selinho mostra «2/8» (o limite é real) e o ENTRAR MUDO fica como botão de ícone de 44 no fim da linha (função real: chegar calado) |
| Pessoas na sala | avatar 21 px + nome 12 px + barrinhas laranja de quem fala | ponto + nome + «fala» em verde | seguir o protótipo: a inicial colorida (o app não tem retrato aqui) e as barrinhas laranja; «fala» continua para o leitor de tela |
| Marcas da sala (aqui, senha, cheia) | não tem | «Você está aqui», «Pede senha», «Cheia» | manter (função real) como selinhos pequenos na linha |
| «Adicionar servidor» | linha com `+` no fim da lista | `+` na trilha | decisão do agente (mudou na correção): o `+` fica na trilha, que é a versão deitada da trilha do desktop e já está no alto da gaveta; uma linha a mais no fim da lista repetiria o mesmo adicionar |
| Aviso «Salas e canais» | não tem | caixa tracejada «Criar, renomear e apagar… é pelo SEELE no computador» | manter (só aparece para quem administra, e explica por que não há `+`), como nota pequena sem caixa |
| Rodapé da gaveta | avatar 34 + nome + «● Disponível» + engrenagem (configurações); embaixo microfone e fone lado a lado | não tem (o operador do desktop some no celular) | seguir o protótipo: o operador do desktop volta no rodapé da gaveta (retrato, nome, estado, engrenagem que abre Ajustes, MUDO e SOM), com alvos de 44 |

## celular-conversa

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cabeçalho | ver «Comum» | ver «Comum» | seguir o protótipo |
| Avatar nas mensagens | avatar 30 px (canto 9) à esquerda de cada mensagem | sem avatar | seguir o protótipo, com a inicial colorida do app |
| Mensagem própria | igual às outras, só o texto mais claro | balão marrom à direita | seguir o protótipo |
| Cartão «Tela de Bia · Ao vivo · Ver tela» na conversa | cartão com a imagem da tela compartilhada | não existe | manter fora: o app não põe a transmissão na conversa (não inventar função); a tela compartilhada está na chamada |
| Compositor | campo de canto 14, 46 px, borda; botão de enviar separado, quadrado de 46, ícone de avião de papel | pílula com `+` redondo, texto e botão redondo laranja com seta para cima | seguir o protótipo: campo com canto 14 e o enviar quadrado com avião de papel, laranja só quando há o que enviar; manter (função real: anexar) o `+` como ícone dentro do campo |
| Faixa e navegação | ver «Comum» | ver «Comum» | seguir o protótipo |

## celular-chamada

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cabeçalho | alto-falante + «Clube do Vale» / «Sala de jogos» | «Sala de voz · Clube do Vale» + título gigante + «● Conectado» em pílula | seguir o protótipo |
| Linha de estado | «3 na chamada» à esquerda, «● Conexão boa» à direita | não tem (a pílula «Conectado» no título) | seguir o protótipo, com o estado do enlace que o app já tem |
| Tela compartilhada | a imagem enche um cartão de canto 16, com «Tela de Bia» em chip sobre a imagem e «Ver tela» / «Ampliar» em chips | cabeçalho «Tela compartilhada · 2 pessoas assistindo» + botão «Tela cheia», imagem num quadro dentro do cartão | seguir o protótipo: imagem enchendo o cartão, os controles em chips por cima; manter (funções reais) «Tela cheia» (é o «Ver tela» do app) e «2 pessoas assistindo»; «Ampliar» não existe no app (não inventar) |
| Cartões das pessoas | retrato grande no centro, nome embaixo à esquerda sobre degradê, canto 16 | inicial pequena no canto, nome embaixo dela, borda verde em quem fala | seguir o protótipo: inicial grande no centro, nome embaixo; quem fala ganha o anel laranja do protótipo |
| Fileira de controles na chamada | Silenciar, Som, Câmera, Tela, Sair | não tem; os controles estão na faixa | decisão do agente: não repetir. O celular não tem câmera nem compartilhar tela pelo navegador, e Silenciar, Som e Sair estão na faixa logo abaixo, no mesmo lugar dentro e fora da chamada (dois MUDOs seriam ambíguos) |
| Navegação embaixo da faixa | continua | some na chamada, e a faixa desce para o lugar dela | manter (comportamento da chamada no celular desde a 0.18: o MUDO não muda de coluna ao abrir a chamada, e a bancada cobra isso) |

## celular-chamada-no-texto

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Tudo | conversa + barra compacta da chamada + navegação | conversa + faixa de voz + abas | seguir o protótipo pelas linhas «Comum» e «celular-conversa» |

## celular-convite (a «Entrar em» do link)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Barra de cima | Chama + «SEELE» (+ «Dados de exemplo», só da demonstração) | «‹ Voltar» | seguir o protótipo: Chama + SEELE; manter (função real) o «Voltar», à direita |
| Cartão | tudo dentro de um cartão de canto 16 | sem cartão | seguir o protótipo |
| Linha de cima do cartão | «Você recebeu um convite» (laranja, mono) | não tem | seguir o protótipo |
| Nome do servidor | «Clube do Vale» + marca «CV» + «Funciona no computador de quem hospeda o servidor.» | «Entrar em 192.168.0.12:8383?» | manter o título com o endereço (motivo: antes de conectar o app não sabe o nome; mostrar o que o link diz seria confiar nele); seguir o protótipo na frase de baixo; sem marca (não há nome para a sigla) |
| Ficha técnica (endereço, versão, validade, identificação em 16 grupos) | não aparece | à vista, com a identificação num cartão azul | decisão do agente: em «Detalhes técnicos», fechado (DESIGN-APP: jargão em Detalhes técnicos); a identificação continua conferida pelo app, que recusa quem atender com outra |
| Pergunta do nome | «Como você quer aparecer?» em 30 px + «Seu nome» + explicação | «Como você quer aparecer» como rótulo pequeno | seguir o protótipo; a explicação diz «do servidor» (o app não sabe o nome) e «nem cadastro» no lugar de «nem senha» (motivo: um servidor pode pedir a senha dele) |
| Caixa «No navegador você entra por convite…» | sim | não tem | seguir o protótipo |
| Nota da identidade | «Sua identidade fica guardada neste navegador, neste aparelho. Apagar os dados do site apaga a identidade junto.» | «Sua identidade fica neste navegador. Não é transferida para outro aparelho.» | seguir o protótipo |
| «Explorar sala de exemplo» | sim | não tem | manter fora (só da demonstração) |
| «Testar problemas de entrada» | detalhe fechado | o teste de conexão aparece quando a entrada falha por rede | manter (o app oferece o teste na falha, que é quando ele serve) |
| «Agora não» | não tem | botão secundário | manter (função real: sair sem entrar) |

## celular-tela (o visualizador da tela compartilhada; cena nova)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | «Tela de Bia», «● Ao vivo», «Mirante do lago», «Ampliar pixels», X; imagem centrada no preto | não havia cena; o app tem o «Tela cheia» (cinema) com o botão «Sair da tela cheia» | acrescentar a cena (abre a chamada com a tela da Bia e toca «Tela cheia») |
| Cabeçalho | título, «Ao vivo», nome da janela, botões | só o botão «Sair da tela cheia» preso embaixo | seguir o protótipo: faixa de cima com «Tela de Bia», «Ao vivo» e o fechar (X) no lugar do botão de baixo; o nome da janela não chega ao celular (não inventar); «Ampliar pixels» não existe no app |

## Depois da correção

Ramo `feat/i2-fid-celular`, commits `d8180567` (comum), `0e55725d` (gaveta), `7fd13f63`
(conversa), `9566989d` (chamada), `d2542bbf` (convite), `07923b59` (tela cheia e cena
`celular-tela`), `06ebc20b` (o namespace do SVG) e os consertos que a bancada do celular
achou: `f6acb05d` (a gaveta e a bancada), `05a025e4` (servidor acima do canal) e `4c743f7a`
(contraste sob tema claro). As capturas novas estão em
`docs/evidencias/interface-2.0/` com os nomes das cenas. O que ficou diferente do plano acima:

- **Gaveta**: a trilha com o `+` fica no alto da gaveta (ver «Adicionar servidor»). O
  cabeçalho mostra a marca, o nome, o apoio que o app já tinha, a seta do menu do servidor e
  o X. A conversa fica atrás, escurecida e inerte (`inert`), e o véu e o X voltam a ela.
- **Faixa**: o MUDO, o SOM e o SAIR são quadrados de 44 numa placa do núcleo; a borda deles é
  uma cor inteira do núcleo (`--nucleo-apagado`), porque a mistura com transparência dava
  1,18:1 contra a placa e a bancada pede 3:1.
- **Qualidade da conexão** (decisão do agente): o ponto leva a cor e a palavra («Conexão boa»)
  fica no tom da linha. No protótipo a palavra é verde, mas sob um tema claro de servidor o
  verde ficava a 4,17:1, abaixo dos 4,5 de uma letra de 12 px.
- **Palco**: as fichas sobre a imagem e os controles embaixo dela usam as cores do núcleo, que
  o tema do servidor não alcança (a imagem não tem tema; sob um tema claro o texto do tema
  ficava a 1,06:1 sobre o escuro do palco).
- **Chamada**: a ficha de cima do palco diz de quem é a tela com as palavras do palco do app
  («Bia · Tela»), e não «Tela de Bia»; a escolha das transmissões e os controles do palco
  (silenciar, volume, parar de assistir) ficam embaixo da imagem, com 44 de alvo, porque são
  funções reais que o protótipo não tem.
- **Tela cheia**: a barra de cima usa as mesmas palavras do palco («Bia · Tela») e o selo «Ao
  vivo»; o SAIR vira o X redondo de 44 e continua com o nome «Sair da tela cheia» para o
  leitor de tela. No modo ampliado na página (sem tela cheia de verdade) ele segue com a
  palavra «Voltar à imagem». Deitado, a barra sai e a imagem fica com a tela toda.
- **Convite**: como planejado. O título com o endereço, a pergunta em 26 px, a ficha técnica
  em «Detalhes técnicos» fechado, Entrar e Agora não no pé.

### O que mudou na bancada do celular

`tools/bancada-do-celular.py` passa a conferir a gaveta, sem afrouxar o resto:

- na aba SERVIDOR, os painéis à vista são o dos canais e a conversa atrás, que tem de estar
  inerte e coberta pelo véu; nas outras abas, só o painel da aba, e a conversa não pode ter
  ficado inerte;
- o nome do servidor é conferido no cabeçalho da gaveta, acima das listas (o topo continua com
  o selo da conexão, conferido como antes);
- a sigla do servidor (marca de 37 px) e a inicial de quem está numa sala (caixa de 21 px)
  entram em `TEXTO_COM_TETO`, como as outras iniciais em caixa fixa.
