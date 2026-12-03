## A sessão no computador — `desktop-conversa`, `desktop-chamada`, `desktop-chamada-em-outro-servidor`, `web-desktop-conversa`

As quatro capturas mostram a mesma casa: faixa do alto, trilho de servidores, coluna do servidor
(canais, salas, chamada, pessoa), conversa ou chamada no centro e membros à direita. As
diferenças da casa valem para as quatro; depois vêm as de cada captura. **Feito** marca o que
foi aplicado; quando a execução mudou a decisão, a coluna diz como ficou.

### A casa (vale para as quatro)

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Faixa do alto | «SEELE \| Aplicativo» (Chama + nome) à esquerda; «Dados de exemplo» à direita | Faixa fina com «Clube do Vale» e «Servidor» em azul (o estado da conexão) | **Feito.** Chama + SEELE na faixa (que continua arrastando a janela: toda peça nova tem `data-tauri-drag-region`). Sem «Aplicativo» nem «Dados de exemplo» (decisão do agente: no app real os dois não dizem nada). O nome do servidor sai da faixa (já está no alto da coluna); o aviso de conexão continua no chip do alto da coluna |
| Faixa do alto na página (`web-desktop-conversa`) | «SEELE \| SEELE Web» | Sem faixa | **Feito.** Decisão do agente: na página quem desenha o alto é o navegador, e a faixa não volta; a Chama fica no alto do trilho, acima do Início (`larga-base.css`) |
| Topo do trilho | Botão Início (casa), separador | A Chama | **Feito.** Início (casa) abre «Meus servidores» (o mesmo caminho do item do menu do servidor); separador fino abaixo. No aplicativo a Chama vai para a faixa do alto |
| Marcas dos servidores | Imagem do servidor em quadrado arredondado; o atual com barrinha laranja à esquerda | Sigla (CDV, OL) em cinza; o atual com barra laranja | **Feito.** A sigla fica quando o servidor não tem imagem (o app real só tem a imagem que o servidor manda), mas no quadrado com gradiente do protótipo (um tom por posição) e no tamanho dele; o `+` logo depois dos servidores |
| Selo «Voz» sob a sigla | Não existe: quem diz onde está a chamada é o painel da chamada | Selo verde «Voz» no servidor da chamada | **Feito.** Decisão do agente: o selo de texto sai; fica um ponto laranja com o alto-falante no canto da marca, para a trilha ainda dizer onde está a voz (o nome acessível continua dizendo) |
| Ordem dos grupos | «Canais de texto», depois «Salas de voz» | «Salas de voz», depois «Canais» | **Feito**, com os títulos do protótipo |
| Botões de criar (+) e a ajuda (?) nos títulos | Não existem | «+» e «?» sempre visíveis | **Feito.** Decisão do agente: criar canal/sala e a ajuda existem de verdade; ficam nos títulos e aparecem ao passar o ponteiro ou com foco no grupo (o teclado os alcança) |
| Canal na lista | `#` + nome; o atual em fundo laranja escuro | Igual, com × (excluir) e lápis (renomear) sempre visíveis | **Feito.** × e lápis só com o ponteiro na linha ou com foco nela. Nota: um pedido anterior do dono (0.19) trouxe o lápis visível para renomear; ele continua lá, a um gesto, e o teclado o mostra ao focar a linha — o protótipo aprovado agora é a referência |
| Sala de voz na lista | Item de lista: alto-falante + nome + contador; quem está dentro logo abaixo (foto pequena, nome, barras de quem fala); entra-se clicando | Caixa com «2/8», lista com «fala», botão grande «Entrar na sala» e lixeira sempre visível; «Ninguém aqui» com a sala vazia | **Feito.** O item inteiro é o mesmo botão de «Entrar na sala» (`button[data-voice_room]`, o mesmo caminho; já na sala, abre a chamada); o nome acessível diz «Entrar na sala X, N pessoas de L». Contador só com o número de pessoas. Lápis e lixeira só com o ponteiro ou o foco. Sem «Ninguém aqui». Quem fala ganha as barras laranja; o «mudo» fica escrito pequeno |
| Cabeçalho do canal | Ícone `#` em caixa; nome do servidor pequeno acima; nome do canal sem `#` | «Clube do Vale» acima e «#geral» grande; lupa solta à direita | **Feito.** A busca existe de verdade e fica como ícone no canto |
| Painel da direita: título | «Membros» + contador em caixa | «Pessoas» + «2 em salas · 4 no servidor» | **Feito.** O contador é quantas pessoas estão no servidor; o nome acessível diz «N pessoas no servidor» |
| Painel da direita: grupos | «Na chamada · 2» e «Disponíveis · 2» | «Fora das salas de voz», «Sala de jogos · 2/8», «No servidor, fora das salas de voz · 1» | **Feito.** Com uma sala ocupada, o grupo é «Na chamada»; com mais de uma (o protótipo só tem uma), cada grupo leva o nome da sala (decisão do agente). «Disponíveis» junta quem está fora das salas, você no fim |
| Painel da direita: pessoa | Foto, nome (+ «você» pequeno), linha de estado («Dono do servidor», «Compartilhando tela», «Na chamada», «Disponível»); ícone de tela de quem compartilha | Iniciais, nome, seta à direita; quem fala com moldura verde | **Feito.** Sem a seta (a linha continua abrindo a ficha), foto/iniciais de 35 px, a situação embaixo do nome («Compartilhando tela», «Na chamada», «Disponível») e o ícone de tela. Decisão do agente: o papel («Dono do servidor») fica na ficha da pessoa; a linha diz a situação, que muda e é o que se procura ali. Nunca «falando» (pedido do dono, 0.19: quem fala ganha o contorno) |
| «Convidar pessoas» | Botão contornado sob a lista (para quem pode convidar) | Não existe no painel | **Feito.** O mesmo caminho e a mesma condição do «Convidar pessoas» do menu do servidor |
| «Pessoas banidas» | No menu do servidor (moderação) | Botão solto no pé do painel | **Feito.** Sai do painel no computador; o menu do servidor ganhou «Pessoas banidas» (frente das janelas, 130c1b94). O botão continua no documento, escondido, porque a moderação o lê |
| Painel da chamada (fora da sala da chamada) | «● Conexão boa», sala, servidor; microfone, som, câmera, tela, sair | Igual em conteúdo; câmera e tela só aparecem em alguns casos; «×» para sair | **Feito.** «Conexão boa» virou o botão que abre os detalhes técnicos. Ordem câmera → tela nos três lugares (o painel, com os botões de verdade ou as cópias de outra sessão; a bandeja da chamada; o cartão do operador); `bancada/camera.cjs` passou a medir a câmera à esquerda do compartilhar. O × de sair fica (o glifo do núcleo, igual nas três saídas) |
| Área da pessoa | Foto, nome, «Disponível», ajustes; embaixo microfone e som | Igual, mais um terceiro botão «Sair do servidor» | **Feito, com ajuste.** Embaixo, só microfone e som. O SAIR do operador é peça do núcleo da API de mods (sempre à vista e ao alcance, `bancada/nucleo.cjs`), e não pode sumir: fica discreto na linha do nome, ao lado dos ajustes (decisão do agente). Na sala desta sessão ele sobe para o painel da chamada, como antes |
| Barra de status no rodapé | Não existe | «Conectado», Atraso, Oscilação, Perdas, Voz 64k, Conectado há, Sala, Sinal da sala, Caminho | **Feito.** Os números ficam em «Detalhes técnicos», recolhidos; abrem pelo «Conexão boa» (painel da chamada) e pelo estado do enlace (cabeçalho da chamada), e fecham pelo × ou Escape, devolvendo o foco. Fechada, a faixa só aparece com o que precisa ser visto sem pedir (a falha do áudio deste aparelho, o que um MOD pôs nela, o jogo em andamento) |

### `desktop-conversa` e `web-desktop-conversa`

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Separador do dia | «Hoje» | «Hoje · 3 dez» | Manter (o app real mostra conversas de vários dias, e o dia ajuda) |
| Avatares | Foto de 36 px, quadrado arredondado | Iniciais em quadrado de 40 px | **Feito.** Iniciais quando não há foto (função real), em 36 px e raio de 35% |
| Mensagem seguida do mesmo autor | Sem hora na margem | Hora pequena na margem | **Feito.** Decisão do agente: a hora só aparece com o ponteiro ou o foco na mensagem |
| Cartão «Tela de Bia · Ao vivo» na conversa | Existe | Não existe | Fica de fora: o app real não publica a tela compartilhada na conversa (não inventar função) |
| Rótulo acima do campo | Não há (só para leitor de tela) | «Sua mensagem em #geral» | **Feito.** O rótulo fica só para o leitor de tela |
| Campo | «Escrever em #geral» | «Escreva no canal — Enter envia» | **Feito.** O texto de um MOD no campo continua valendo (só se troca o de fábrica) |
| Dica sob o campo | «Enter envia · Shift+Enter quebra a linha» | Não existe | **Feito** |
| Botão de enviar | Avião de papel + «Enviar», apagado sem texto | Laranja com seta para cima, sempre aceso | **Feito.** Apagado com o campo vazio e sem anexo; o clique continua não enviando nada vazio |
| Anexar | Não existe | Clipe ao lado do campo | Manter (função real), como ícone discreto |
| Pessoa da sala | Ravi «Na chamada», Bia com barras de quem fala | «fala» escrito ao lado do nome | **Feito.** Barras laranja para quem fala |

### `desktop-chamada`

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Coluna de canais na chamada | Continua aberta | Recolhida atrás de «Salas e canais» | **Feito** a partir de 901 px; abaixo disso a gaveta continua (não cabe a coluna) |
| Cabeçalho | Alto-falante em caixa, servidor acima, nome da sala | «Sala de voz · Clube do Vale», «Sala de jogos», chips «Conectado», «No ar · 00:00:00» e «Chat» | **Feito.** A duração vai para os detalhes técnicos («Conectado há»). O estado do enlace («● Conectado», com o caminho quando há) fica à direita da linha de estado e abre os detalhes técnicos (decisão do agente: é o «● Conexão boa» do protótipo, com a palavra real do estado). O «Chat» sai a partir de 901 px: a coluna com os canais está à vista |
| Linha de estado | «3 na chamada · Bia está falando» e «● Conexão boa» à direita | Não existe | **Feito** |
| Tela compartilhada | Ladrilho da grade com «Tela de Bia», «Ver tela», «Ampliar» | Palco acima da grade com «Tela compartilhada · 2 pessoas assistindo», Silenciar, Volume, Tela cheia, Parar de assistir, e a escolha «Bia» / «Parar de ver» embaixo | **Feito, com ajuste.** Decisão do agente: o palco do app (que decodifica a transmissão, com som e volume próprios) continua acima da grade, num ladrilho de cantos de 12 px e com as ações como pastilhas. A tela cabe no palco desde 680 px de vista (era 820, e a coluna de volta deixava a vista em ~760). A escolha entre transmissões fica (as bancadas do palco a usam para trocar e parar de ver) |
| Ladrilhos das pessoas | Grandes (16:10), foto no meio, nome e estado embaixo («falando», «compartilhando a tela», «microfone silenciado») | Cartões baixos com iniciais e nome | **Feito.** 16:10 com o nome à esquerda e o estado à direita; com uma tela no ar, os cartões ficam deitados (a altura vai para a tela, decisão já existente em `tela-chamada.css`) |
| Controles | Cinco botões com rótulo: Ligar microfone, Desligar som, Desligar câmera, Compartilhar tela, Sair da chamada | Seis ícones redondos sem rótulo | **Feito.** Com a palavra do protótipo, que acompanha o estado; «Sair do servidor» sai da bandeja (está no menu do servidor). Na janela baixa (até 600 px de altura) a bandeja volta a só ícones, para não cobrir os nomes |
| Área da pessoa na chamada | Microfone e som | Microfone, som, tela e câmera | **Feito.** Na vista da chamada a tela e a câmera ficam só na bandeja |
| Câmera de quem olha | Na grade | Não aparece (a ponte simulada não tem câmera) | Fora (a cena não tem câmera) |

### `desktop-chamada-em-outro-servidor`

| Item | Protótipo | Entregue | Decisão |
| --- | --- | --- | --- |
| Caixa «Sua voz está em Clube do Vale» + «Trazer a voz para cá» | Não existe | Existe | Não é desta frente: o outro agente (i2-voz-troca) tira esse bloco |
| Canal vazio | «Ainda não há mensagens. O que você escrever aqui aparece para todo mundo do servidor.» em caixa com borda laranja | Nada | **Feito** (só depois da primeira leitura do canal, para não dizer «vazio» de um canal que ainda chega) |
| Sala vazia na lista | «Sala de jogos 0» | «0/8», «Ninguém aqui», «Entrar na sala» | **Feito** (item da lista) |
| Membros | «Disponíveis · 1», Alex «Dono do servidor» | «0 em salas · 1 no servidor», «Fora das salas de voz» | **Feito** («Disponíveis · 1»; a linha diz «Disponível», o papel fica na ficha) |
