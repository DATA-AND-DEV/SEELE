## A sessão no computador — `desktop-conversa`, `desktop-chamada`, `desktop-chamada-em-outro-servidor`, `web-desktop-conversa`

As quatro capturas mostram a mesma casa: faixa do alto, trilho de servidores, coluna do servidor
(canais, salas, chamada, pessoa), conversa ou chamada no centro e membros à direita. As
diferenças da casa valem para as quatro; depois vêm as de cada captura.

### A casa (vale para as quatro)

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Faixa do alto | «SEELE \| Aplicativo» (Chama + nome) à esquerda; «Dados de exemplo» à direita | Faixa fina com «Clube do Vale» e «Servidor» em azul (o estado da conexão) | Seguir o protótipo: Chama + SEELE na faixa (que continua sendo a barra que arrasta a janela). Sem «Aplicativo» nem «Dados de exemplo» (decisão do agente: no app real os dois não dizem nada). O nome do servidor sai da faixa (já está no alto da coluna); o aviso de conexão não confirmada continua no chip do alto da coluna, onde já aparecia |
| Faixa do alto na página (`web-desktop-conversa`) | «SEELE \| SEELE Web» | Sem faixa | Manter sem faixa (decisão do agente: na página quem desenha o alto é o navegador; a Chama fica no alto do trilho, como já está) |
| Topo do trilho | Botão Início (casa), separador | A Chama | Seguir o protótipo: Início (casa) abre «Meus servidores» (o mesmo caminho do item do menu do servidor); separador fino abaixo. A Chama vai para a faixa do alto |
| Marcas dos servidores | Imagem do servidor em quadrado arredondado; o atual com barrinha laranja à esquerda | Sigla (CDV, OL) em cinza; o atual com barra laranja | Manter a sigla quando o servidor não tem imagem (o app real só tem a imagem que o servidor manda), mas no quadrado colorido do protótipo (um tom por servidor) e no tamanho dele |
| Selo «Voz» sob a sigla | Não existe: quem diz onde está a chamada é o painel da chamada | Selo verde «Voz» no servidor da chamada | Decisão do agente: o selo de texto sai; fica um ponto discreto com o alto-falante no canto da marca, para a trilha ainda dizer onde está a voz (o nome acessível continua dizendo) |
| Ordem dos grupos | «Canais de texto», depois «Salas de voz» | «Salas de voz», depois «Canais» | Seguir o protótipo, com os títulos dele |
| Botões de criar (+) e a ajuda (?) nos títulos | Não existem | «+» e «?» sempre visíveis | Decisão do agente: criar canal/sala e a ajuda existem de verdade; ficam nos títulos, mas só aparecem ao passar o ponteiro ou com foco no grupo |
| Canal na lista | `#` + nome; o atual em fundo laranja escuro | Igual, com × (excluir) e lápis (renomear) sempre visíveis | Seguir o protótipo: × e lápis só ao passar o ponteiro ou com foco na linha |
| Sala de voz na lista | Item de lista: alto-falante + nome + contador; quem está dentro logo abaixo (foto pequena, nome, barras de quem fala); entra-se clicando | Caixa com «2/8», lista com «fala», botão grande «Entrar na sala» e lixeira sempre visível; «Ninguém aqui» com a sala vazia | Seguir o protótipo: o item inteiro é o botão, e o clique chama o mesmo caminho de «Entrar na sala» (já na sala, o clique abre a chamada). Contador só com o número de pessoas; o limite (8) fica no nome acessível e na dica. Lixeira só ao passar o ponteiro. Sem «Ninguém aqui» |
| Cabeçalho do canal | Ícone `#` em caixa; nome do servidor pequeno acima; nome do canal sem `#` | «Clube do Vale» acima e «#geral» grande; lupa solta à direita | Seguir o protótipo. A busca existe de verdade: fica como botão de ícone no canto do cabeçalho |
| Painel da direita: título | «Membros» + contador em caixa | «Pessoas» + «2 em salas · 4 no servidor» | Seguir o protótipo |
| Painel da direita: grupos | «Na chamada · 2» e «Disponíveis · 2» | «Fora das salas de voz», «Sala de jogos · 2/8», «No servidor, fora das salas de voz · 1» | Seguir o protótipo: um grupo por sala com gente («Na Sala de jogos · 2»; o app tem várias salas, o protótipo uma só — decisão do agente) e «Disponíveis» para o resto, você incluído |
| Painel da direita: pessoa | Foto, nome (+ «você» pequeno), linha de estado («Dono do servidor», «Compartilhando tela», «Na chamada», «Disponível»); ícone de tela de quem compartilha | Iniciais, nome, seta à direita; quem fala com moldura verde | Seguir o protótipo: sem seta (a linha continua abrindo a ficha da pessoa ao clicar), com a linha de estado e o ícone de tela. Iniciais quando não há foto (função real) |
| «Convidar pessoas» | Botão contornado sob a lista (para quem pode convidar) | Não existe no painel | Seguir o protótipo: mesmo caminho do «Convidar pessoas» do menu do servidor |
| «Pessoas banidas» | No menu do servidor (moderação) | Botão solto no pé do painel | Seguir o protótipo: sai do painel; o menu do servidor ganhou «Pessoas banidas» (frente das janelas, 130c1b94) |
| Painel da chamada (fora da sala da chamada) | «● Conexão boa», sala, servidor; microfone, som, câmera, tela, sair | Igual em conteúdo; câmera e tela só aparecem em alguns casos; «×» para sair | Seguir o protótipo: os cinco, com o ícone de sair do protótipo |
| Área da pessoa | Foto, nome, «Disponível», ajustes; embaixo microfone e som | Igual, mais um terceiro botão «Sair do servidor» | Seguir o protótipo: microfone e som. Sair do servidor fica no menu do servidor, onde já existe |
| Barra de status no rodapé | Não existe | «Conectado», Atraso, Oscilação, Perdas, Voz 64k, Conectado há, Sala, Sinal da sala, Caminho | Seguir o protótipo e o DESIGN-APP: os números vão para «Detalhes técnicos», recolhidos, que abrem ao clicar em «Conexão boa» (painel da chamada e cabeçalho da chamada). Avisos de falha do aparelho e o que um mod põe nessa faixa continuam aparecendo, só quando existem (função real) |

### `desktop-conversa` e `web-desktop-conversa`

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Separador do dia | «Hoje» | «Hoje · 3 dez» | Manter (o app real mostra conversas de vários dias, e o dia ajuda) |
| Avatares | Foto de 36 px, quadrado arredondado | Iniciais em quadrado de 40 px | Iniciais quando não há foto (função real), no tamanho e no raio do protótipo |
| Mensagem seguida do mesmo autor | Sem hora na margem | Hora pequena na margem | Manter (a hora aparece; no protótipo ela só some); decisão do agente: só ao passar o ponteiro |
| Cartão «Tela de Bia · Ao vivo» na conversa | Existe | Não existe | Fica de fora: o app real não publica a tela compartilhada na conversa (não inventar função) |
| Rótulo acima do campo | Não há (só para leitor de tela) | «Sua mensagem em #geral» | Seguir o protótipo: o rótulo fica só para leitor de tela |
| Campo | «Escrever em #geral» | «Escreva no canal — Enter envia» | Seguir o protótipo |
| Dica sob o campo | «Enter envia · Shift+Enter quebra a linha» | Não existe | Seguir o protótipo |
| Botão de enviar | Avião de papel + «Enviar», apagado sem texto | Laranja com seta para cima, sempre aceso | Seguir o protótipo |
| Anexar | Não existe | Clipe ao lado do campo | Manter (função real), como botão de ícone discreto |
| Pessoa da sala | Ravi «Na chamada», Bia com barras de quem fala | «fala» escrito ao lado do nome | Seguir o protótipo: barras laranja para quem fala |

### `desktop-chamada`

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Coluna de canais na chamada | Continua aberta | Recolhida atrás de «Salas e canais» | Seguir o protótipo: a coluna fica |
| Cabeçalho | Alto-falante em caixa, servidor acima, nome da sala | «Sala de voz · Clube do Vale», «Sala de jogos», chips «Conectado», «No ar · 00:00:00» e «Chat» | Seguir o protótipo (mesmo cabeçalho dos canais). Duração e enlace vão para os Detalhes técnicos; «Chat» (ligação direta) só onde ele existe |
| Linha de estado | «3 na chamada · Bia está falando» e «● Conexão boa» à direita | Não existe | Seguir o protótipo; «Conexão boa» abre os Detalhes técnicos |
| Tela compartilhada | Ladrilho da grade com «Tela de Bia», «Ver tela», «Ampliar» | Palco acima da grade com «Tela compartilhada · 2 pessoas assistindo», Silenciar, Volume, Tela cheia, Parar de assistir, e a escolha «Bia» / «Parar de ver» embaixo | Decisão do agente: o palco do app (que decodifica a transmissão) continua, mas vestido como o ladrilho do protótipo: barra embaixo com o ícone de tela e «Tela de Bia», e as ações como chips (silenciar, volume, tela cheia, parar de assistir). A escolha entre transmissões só aparece quando há mais de uma |
| Ladrilhos das pessoas | Grandes (16:10), foto no meio, nome e estado embaixo («falando», «compartilhando a tela», «microfone silenciado») | Cartões baixos com iniciais e nome | Seguir o protótipo |
| Controles | Cinco botões com rótulo: Ligar microfone, Desligar som, Desligar câmera, Compartilhar tela, Sair da chamada | Seis ícones redondos sem rótulo | Seguir o protótipo: com rótulo |
| Câmera de quem olha | Na grade | Não aparece (a ponte simulada não tem câmera) | Fora (a cena não tem câmera) |

### `desktop-chamada-em-outro-servidor`

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Caixa «Sua voz está em Clube do Vale» + «Trazer a voz para cá» | Não existe | Existe | Não é desta frente: o outro agente (i2-voz-troca) tira esse bloco |
| Canal vazio | «Ainda não há mensagens. O que você escrever aqui aparece para todo mundo do servidor.» em caixa com borda laranja | Nada | Seguir o protótipo |
| Sala vazia na lista | «Sala de jogos 0» | «0/8», «Ninguém aqui», «Entrar na sala» | Seguir o protótipo (item da lista) |
| Membros | «Disponíveis · 1», Alex «Dono do servidor» | «0 em salas · 1 no servidor», «Fora das salas de voz» | Seguir o protótipo |
