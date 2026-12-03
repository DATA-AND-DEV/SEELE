# Interface 2.0 — protótipo aprovado × app entregue, tela a tela

Comparação de cada captura do protótipo aprovado (`app-interface/capturas-interface/`, ramo
`interface-app-2026-12`) com a do app real (`docs/evidencias/interface-2.0/`, mesmos nomes),
pedida pelo dono depois de ver as capturas da 2.0. Cada tabela diz o que o protótipo tem, o que
foi entregue e a decisão:

- **seguir o protótipo** — aparência e organização vêm do protótipo;
- **manter (motivo)** — o app real faz algo que o protótipo não previu, e isso fica;
- **decisão do agente** — o app real precisava de algo que o protótipo não desenhou, e a solução
  segue o espírito dele.

**Decisão do dono que vence o protótipo:** os personagens SEE e LE são do site e **não entram no
app**. Onde o protótipo punha a LE (a boas-vindas), o app mostra a Chama grande com o brilho
laranja (`e2b52693`). Não havia outro uso de personagem no app.

**Troca de chamada entre servidores:** o comportamento veio de outra frente (`i2-voz-troca`) e
está junto desde a junção na entrega 2.0 (ver «Na entrega 2.0», no fim): entrar numa sala de
outro servidor vai direto, como no Discord, e o bloco «Trazer a voz para cá» não existe mais.

As imagens lado a lado (protótipo à esquerda, app à direita) estão em `comparacao/`.

| Parte | Telas |
| --- | --- |
| [A sessão no computador](#a-sessão-no-computador) | desktop-conversa, desktop-chamada, desktop-chamada-em-outro-servidor, web-desktop-conversa |
| [Entrada, diálogos e configurações](#entrada-diálogos-e-configurações) | desktop-boas-vindas, desktop-recuperacao, desktop-servidores, desktop-adicionar-servidor, desktop-previa-convite, desktop-menu-do-servidor, desktop-convite, desktop-pedidos, desktop-mods, desktop-conta, desktop-nuvem, desktop-compartilhar, web-desktop-convite, web-desktop-previa-convite |
| [Celular](#celular) | celular-canais, celular-conversa, celular-chamada, celular-chamada-no-texto, celular-convite, celular-tela |


## A sessão no computador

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
| Caixa «Sua voz está em Clube do Vale» + «Trazer a voz para cá» | Não existe | Existia | **Feito** pela troca de chamada (`i2-voz-troca`, junta na entrega 2.0): o bloco saiu; o painel da chamada diz a sala e o servidor de lá («Sala de jogos · Clube do Vale»), e entrar numa sala daqui leva a chamada com um clique |
| Canal vazio | «Ainda não há mensagens. O que você escrever aqui aparece para todo mundo do servidor.» em caixa com borda laranja | Nada | **Feito** (só depois da primeira leitura do canal, para não dizer «vazio» de um canal que ainda chega) |
| Sala vazia na lista | «Sala de jogos 0» | «0/8», «Ninguém aqui», «Entrar na sala» | **Feito** (item da lista) |
| Membros | «Disponíveis · 1», Alex «Dono do servidor» | «0 em salas · 1 no servidor», «Fora das salas de voz» | **Feito** («Disponíveis · 1»; a linha diz «Disponível», o papel fica na ficha) |

## Entrada, diálogos e configurações

_Diferenças protótipo × app — entrada, diálogos e configurações_

Escopo do filho `fid-dialogos` (ramo `feat/i2-fid-dialogos`). Protótipo aprovado:
`app-interface/capturas-interface/*.png` e `src/prototipos/interface/{Entry,AddServer,Admin,ServerMenu,Call}.tsx`.
App: capturas regeradas de `e2b52693` + `130c1b94` com `tools/capturas-interface-2.cjs`.

Legenda da coluna **Decisão**: «seguir o protótipo»; «manter (motivo: função real X)»;
«decisão do agente: …». O estado final de cada item está na seção «Feito» no fim.

### Achado transversal: os diálogos do protótipo são caixas compactas sobre a sessão

No protótipo, Convidar, Pedidos, Mods, Configurações do servidor (nuvem) e Configurações (conta)
são **caixas de ~710 px** centradas sobre a sessão desfocada, com título + subtítulo + ✕ no alto.
No app, as Configurações (`#tela-server`) e a portaria (`#portaria`) já são diálogos
(`role="dialog"`), mas ocupam a janela inteira com fundo opaco.

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura dos diálogos de administração | caixa centrada, ~710 px, raio 12, borda, sombra; sessão desfocada atrás | camada de tela cheia, fundo opaco | seguir o protótipo: caixa centrada com véu e desfoque |
| Índice das Configurações | 5 abas no alto (Áudio, Vídeo, Privacidade, Conta, Aparência) | coluna de 10 seções à esquerda | decisão do agente: mantém a coluna dentro da caixa (são 10 seções reais; abas não cabem), mais estreita |
| Fechar | ✕ no canto | «◂ Voltar ao servidor» | seguir o protótipo: ✕ com nome acessível «Fechar»; o caminho é o mesmo |
| Faixa «Fora das salas · microfone abre…» acima do título | não existe | existe | manter (motivo: diz o estado do microfone enquanto a pessoa mexe no áudio); menor |

### desktop-boas-vindas (a entrada, além do herói)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Arte | LE acenando | Chama com brilho (pai, `e2b52693`) | feito pelo pai |
| Título | «Boas-vindas ao SEELE» em 2 linhas, coluna da esquerda | 1 linha, largura toda | seguir o protótipo: título grande na coluna do texto |
| Subtítulo | «…você só precisa de um nome. Não pedimos e-mail nem senha.» | «…basta um nome. A conta, com e-mail e senha, é opcional…» | manter (motivo: a conta opcional da 2.0 pede e-mail e senha; a frase do protótipo seria falsa) |
| Ações do herói | «Começar» (principal), «Já tenho as 24 palavras», link «Explorar sala de exemplo» | nenhuma ação no herói; os três painéis embaixo | decisão do agente: «Começar» leva ao nome (o perfil, que é onde o app guarda o nome) e «Já tenho as 24 palavras» abre Configurações → Conta → Recuperar; a sala de exemplo não existe no app e fica fora |
| Passos 1–4 (nome, aviso, 24 palavras, conferir) | assistente de 4 passos | o app cria a identidade sozinho; nome no perfil; 24 palavras em Conta | manter (motivo: o app não tem assistente; não inventar) |
| Cabeçalho | Chama + «SEE**LE**» (LE mais claro), selo «Dados de exemplo» | Chama + «SEELE» + «Voz, vídeo e texto num servidor seu» + Perfil + ajustes | manter (motivo: perfil e ajustes são funções reais; o selo é só do protótipo). **Uma marca só no alto:** a assinatura da faixa da janela (Chama + SEELE) é da sessão, e sai das outras telas, onde o cabeçalho já traz a marca (entrega 2.0) |
| Ações com o nome já escolhido | — (o protótipo só desenha a primeira abertura) | «Começar» e «Já tenho as 24 palavras» apareciam também para quem já tinha nome | **Feito** (entrega 2.0): as duas são de quem ainda não escolheu o nome; com um nome, saem (`desenharPerfilDaEntrada`). A captura mostra a primeira abertura de verdade, sem nome («—» no canto) |
| Painéis «Onde você está», «Ligar pelo código», «Hospedar» | não existem na primeira abertura | existem | manter (motivo: conectar, amigos e hospedar são funções reais da entrada) |

### desktop-recuperacao

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | passo 3 de 4: «Anote as 24 palavras na ordem», grade 3×8 numerada, «Já anotei» / «Voltar» | sem captura; as palavras ficam em Configurações → Conta → «Mostrar as 24 palavras» | decisão do agente: a captura do app passa a ser a Conta com as palavras à mostra (cena nova no script) |
| Grade das palavras | 3 colunas, número pequeno à esquerda, fonte mono, cada palavra num cartão | lista do app (`#conta-frase`) | seguir o protótipo na grade (3 colunas, número + palavra, mono) |

### desktop-servidores

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | «Seus servidores»: cartão com linhas (sigla, nome, «Abrir →»), botão «Adicionar servidor» | sem captura; a entrada lista os servidores em «Onde você está» | decisão do agente: a captura do app passa a ser a entrada com servidores conhecidos (cena nova) |
| Linha do servidor | sigla em quadrado + nome + «Abrir →» laranja | linha da lista de conhecidos | seguir o protótipo onde a lista já é desenhada (sigla + nome + «Abrir») |

### desktop-adicionar-servidor

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Título, subtítulo, duas opções, textos | iguais | iguais | — |
| Seta das opções | chevron de traço (`›`) | triângulo cheio (`▸`) | seguir o protótipo |
| Desfoque atrás | sessão desfocada | sessão escurecida, nítida | manter por ora (a moldura é de `navegacao-2.css` e do componente `camada-nomear`, compartilhado) |

### desktop-previa-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Título | nome do servidor («Noite de jogos») | endereço («noite.exemplo.br:8383») | manter (motivo: antes de conectar o app só conhece o endereço do link) |
| Voltar | chevron de traço | triângulo cheio | seguir o protótipo |
| Cartão | sigla colorida + nome + «Convite por link» | sigla + endereço + «Convite por link» | — (mesma forma) |
| Aviso | uma linha com ícone de escudo: «Quem cuida do servidor aprova cada entrada…» | lista de 4 marcadores | decisão do agente: as 4 frases são reais e o app não sabe se há aprovação antes de bater; viram linhas com ícone, como a do protótipo, e as duas de detalhe (uso único, o servidor atual continua aberto) ficam mais discretas |
| Botão | «Pedir para entrar» | «Entrar» | manter (motivo: o app só sabe se há aprovação depois de bater na porta) |

### desktop-menu-do-servidor

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Itens | Configurações do servidor, Convidar pessoas, Pedidos para entrar, Cargos, Moderação, Mods, Meus servidores | os mesmos + «Pessoas banidas» + «Sair do servidor»; «Mods do servidor» | «Mods» como no protótipo; «Pessoas banidas» é pedido do pai (sai do pé do painel de pessoas); «Sair do servidor» manter (função real) |
| «Moderação» | abre a escolha de quem remover | abria a lista dos banidos | seguir o protótipo: abre a escolha de quem moderar (`130c1b94`) |
| Contador em «Pedidos para entrar» | número laranja à direita quando há pedidos | não tinha | seguir o protótipo (conta da portaria) |
| Medidas | item 37 px, texto 13 px, raio 6, caixa `#25262e` com borda `#46444f`, largura do conteúdo | item 42 px, texto 14 px, faixa da largura da coluna | seguir o protótipo |
| Cabeçalho (sigla/imagem, «Seu servidor») | — | — | do pai (lista de canais) |

### desktop-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Onde abre | caixa «Convidar pessoas» com o nome do servidor de subtítulo | Configurações do servidor → «Entrada» (A PORTA), tela cheia, duas colunas | seguir o protótipo na moldura (caixa); a seção continua a mesma |
| Link principal | «Link de convite» com «Copiar link» laranja; «Quem abrir o link entra pelo navegador.» | `seele://7K4M…` e, abaixo, o link do navegador | decisão do agente: o link do navegador vem primeiro (é o que serve a quem não tem o app); o `seele://` e os links reserva vão para «Detalhes técnicos» recolhidos |
| Código curto | campo mono + «Copiar código»; «Quem recebe o código pode digitá-lo em Adicionar servidor.» | frase «Código do servidor: 7K4MNPQRST…» | seguir o protótipo: campo + botão copiar |
| «Cada entrada passa por você» | cartão explicando pedidos | não existe (quem pode entrar fica na coluna da direita) | manter a coluna «Quem pode entrar» (senha, convite de uso único, aprovação são reais) |
| Links reserva («Convite alternativo», «Link reserva do navegador») | não existem | visíveis | decisão do agente: dentro de «Detalhes técnicos» |

### desktop-pedidos

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura | caixa «Pedidos para entrar» com o nome do servidor | tela cheia «Quem pode entrar neste servidor», selo «1 pedido» | seguir o protótipo na moldura e no título |
| Linha do pedido | avatar, nome, «Quer entrar em Clube do Vale», Recusar / Aprovar | «Diz chamar-se «Nina»», detalhe do convite, «Conferir código de segurança» | manter o conteúdo (motivo: o app não confirma o nome, e o código de segurança é real); forma da linha como no protótipo |
| Nota | «O pedido fica salvo no servidor enquanto ninguém decide, mesmo se a pessoa fechar a página.» | não tem | seguir o protótipo |
| Coluna «Como se entra» (senha, convite, aprovação) e «Já decididos», «Convites» | não existem | visíveis | manter (funções reais); decisão do agente: abaixo dos pedidos, recolhidas em «Como se entra» |
| Fechar | ✕ | «Fechar» | seguir o protótipo |

### desktop-mods

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura | caixa «Mods» com o nome do servidor | Configurações do servidor → Mods | moldura da caixa (achado transversal) |
| Cabeçalho laranja | «Mods acrescentam jogos e ferramentas ao servidor / Ligue só os mods que fazem sentido…» | «Mods acrescentam jogos e ferramentas ao servidor.» simples | seguir o protótipo |
| Linha | nome legível + descrição + chave Ligado/Desligado | identificador `vale/enquetes`, versão, código, selo, «Apagar mod», «Ativar/Desativar», caixa de seleção | manter (motivo: ativar/desativar/apagar/escolher para o servidor são reais); decisão do agente: versão e código ficam como estão (o app não tem nome legível nem descrição no `ModInstalado`) |
| Abas Catálogo, Armazenamento, Permissões, Diagnóstico | não existem | existem | manter (funções reais) |
| Rodapé | «Descartar alterações» / «Salvar alterações» | «Descartar» / «Salvar alterações» | seguir o protótipo no texto |

### desktop-conta

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura | caixa «Configurações / Suas escolhas neste computador», abas | tela cheia, coluna | achado transversal |
| Cartão «Conta opcional» | frase + «Sem conta» + botão laranja «Criar uma conta» | e-mail, senha, «Entrar», «Criar conta» sempre abertos | manter os campos (motivo: entrar e criar são reais); decisão do agente: «Criar conta» passa a ser o principal |
| Cartão «As 24 palavras» | texto + nota | «Mostrar as 24 palavras» + texto | — (mesma função) |
| «Recuperar com as 24 palavras», «Identidades guardadas» | não aparecem | aparecem | manter (funções reais) |

### desktop-nuvem

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | «Configurações do servidor»: «Onde Clube do Vale funciona», «Neste computador», «Sua conta na Cloudflare», «Chamadas pela Cloudflare» | sem captura; a função mora em Configurações → «Rede» (relay e nuvem) | decisão do agente: cena nova com a seção Rede, na mesma caixa |

### desktop-compartilhar

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Título | «O que você quer mostrar?» | «Compartilhar a tela» | seguir o protótipo |
| Subtítulo | «Quem está na Sala de jogos, em Clube do Vale, vê só o que você escolher.» | rótulo «O que mostrar» | seguir o protótipo (com a sala e o servidor do retrato) |
| Fechar | ✕ redondo | «esc fecha» | seguir o protótipo (✕; Esc continua fechando) |
| Escolher | clicar no cartão já compartilha | escolher o cartão + «Compartilhar» | manter (motivo: resolução, quadros e som são escolhas reais antes de começar) |
| Resolução, quadros, som | não existem | visíveis | manter (função real) |
| Nota do som | igual | igual + «e você continua ouvindo todos» | — |

### web-desktop-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Tela | cartão «Você recebeu um convite / Clube do Vale» + «Como você quer aparecer?» + nome + «Entrar» | entrada larga com o diálogo «Onde você já esteve» e o endereço posto | captura refeita pelo caminho real (`oferecerOLinkDoNavegador`); a página pede o nome no `#tela-auth` depois de conectar |
| Herói «Boas-vindas» atrás do diálogo | não | sim | manter (motivo: esconder pela casca larga exigiria ler a marca da casca numa folha do desktop, o que `tests/celular.rs` proíbe) |

### web-desktop-previa-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | a mesma prévia do desktop, «Convite por código», dentro da página | sem captura | decisão do agente: cena nova com a prévia do convite aberta na página (a mesma janela de `camada-servidores.js`) |

### Feito

| Tela | O que mudou | Commit |
|---|---|---|
| desktop-menu-do-servidor | «Moderação» abre a escolha de quem moderar; «Pessoas banidas» (só para quem pode banir, num servidor que conhece a lista) chama o mesmo `abrirBanidos` do botão do pé do painel de pessoas | `130c1b94` |
| desktop-menu-do-servidor | caixa da largura do conteúdo, item de 37 px e 13 px, ícones na cor do texto, «Mods», número laranja de pedidos (folha nova `menu-servidor.css`, depois de `navegacao-2.css`) | `0e8aaa05` |
| todas as Configurações (convite, conta, mods, nuvem, recuperação) | caixa centrada sobre a sessão escurecida e desfocada, raio 12, sombra, ✕ no canto (o mesmo `#server-fechar`; o texto «Voltar ao servidor» continua sendo o nome acessível) | `dc752738` |
| desktop-convite | bloco «Convidar pessoas»: «Link de convite» (o do navegador) com «Copiar link» principal, «Código curto» num campo com «Copiar código», «Para quem tem o SEELE» (o `seele://`), e «Detalhes técnicos» recolhidos com a validade, os links reserva e a explicação do alcance | `dc752738` |
| desktop-conta | «Conta opcional» no nome do cartão; «Criar conta» como ação principal | `dc752738` |
| desktop-mods | a chamada laranja do alto («Mods acrescentam jogos e ferramentas ao servidor / Ligue só os mods que fazem sentido…»); «Descartar alterações» | `dc752738` |
| desktop-pedidos | caixa compacta de até 760 px, «Pedidos para entrar» com o nome do servidor embaixo, os pedidos primeiro e a nota do protótipo; decididos, convites e «Como se entra» abaixo, na mesma rolagem; ✕ | `61edea6c` |
| desktop-adicionar-servidor, desktop-previa-convite | chevrons de traço do `Icon.tsx`; a regra da porta primeiro, com o escudo laranja; os outros fatos discretos; a sigla no quadrado azulado | `0b44e3c9` |
| desktop-compartilhar | «O que você quer mostrar?», «Quem está na {sala}, em {servidor}, vê só o que você escolher.», ✕ redondo (Esc continua) | `2820c0a6` |
| desktop-boas-vindas | «Começar» (abre «Seu perfil», o nome) e «Já tenho as 24 palavras» (abre Conta no campo de recuperar) | `7bf959c9` |
| desktop-recuperacao | as 24 palavras na grade de três colunas, número pequeno + palavra em mono, cada casa lida como «n. palavra» | `7bf959c9` |
| desktop-servidores | sigla de duas letras do nome (CV, OL, DA) em laranja e «Abrir →» como texto laranja | `7d42b08c` |
| capturas | cenas novas: desktop-servidores, desktop-recuperacao, desktop-nuvem, web-desktop-previa-convite | `7d42b08c` |
| desktop-boas-vindas | o brilho da Chama abria 7 px de rolagem horizontal a 1280 (`entrada-simples.cjs` reprovava desde `e2b52693`) | `ea2e63dd` |

### Ficou como está (e por quê)

- **Índice das Configurações em coluna, e não em abas**: dez seções reais.
- **Mods com «Ativar/Desativar», versão e código**, em vez da chave Ligado/Desligado com nome e
  descrição: o `ModInstalado` não traz nome legível nem descrição, e o rascunho com «Salvar
  alterações» já é o ato único do protótipo. As abas Catálogo, Armazenamento, Permissões e
  Diagnóstico são funções reais.
- **Prévia com o endereço no título e «Entrar»**: antes de bater, o app não sabe o nome nem se há
  aprovação.
- **Sem assistente de 4 passos na primeira abertura**: o app cria a identidade sozinho; o nome é o
  perfil e as 24 palavras ficam na Conta. As ações da boas-vindas levam a esses dois lugares.
- **Desfoque atrás de «Adicionar um servidor»**: a moldura dessa janela mora em `navegacao-2.css`
  e no componente `camada-nomear` (compartilhado); fica para quem cuida dele.
- **web-desktop-convite**: a página aberta pelo convite mostra a entrada larga com o diálogo de
  endereço posto; o cartão «Você recebeu um convite / Como você quer aparecer?» do protótipo
  pediria uma tela nova na página, fora deste escopo. A boas-vindas continua atrás do diálogo,
  porque esconder pela casca larga exigiria ler a marca da casca numa folha do desktop
  (`tests/celular.rs` proíbe).

## Celular

_Diferenças do celular: protótipo aprovado × app real_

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

### Comum às telas da sessão (canais, conversa, chamada, chamada no texto)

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

### celular-canais (a gaveta de canais)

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

### celular-conversa

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cabeçalho | ver «Comum» | ver «Comum» | seguir o protótipo |
| Avatar nas mensagens | avatar 30 px (canto 9) à esquerda de cada mensagem | sem avatar | seguir o protótipo, com a inicial colorida do app |
| Mensagem própria | igual às outras, só o texto mais claro | balão marrom à direita | seguir o protótipo |
| Cartão «Tela de Bia · Ao vivo · Ver tela» na conversa | cartão com a imagem da tela compartilhada | não existe | manter fora: o app não põe a transmissão na conversa (não inventar função); a tela compartilhada está na chamada |
| Compositor | campo de canto 14, 46 px, borda; botão de enviar separado, quadrado de 46, ícone de avião de papel | pílula com `+` redondo, texto e botão redondo laranja com seta para cima | seguir o protótipo: campo com canto 14 e o enviar quadrado com avião de papel, laranja só quando há o que enviar; manter (função real: anexar) o `+` como ícone dentro do campo |
| Faixa e navegação | ver «Comum» | ver «Comum» | seguir o protótipo |

### celular-chamada

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cabeçalho | alto-falante + «Clube do Vale» / «Sala de jogos» | «Sala de voz · Clube do Vale» + título gigante + «● Conectado» em pílula | seguir o protótipo |
| Linha de estado | «3 na chamada» à esquerda, «● Conexão boa» à direita | não tem (a pílula «Conectado» no título) | seguir o protótipo, com o estado do enlace que o app já tem |
| Tela compartilhada | a imagem enche um cartão de canto 16, com «Tela de Bia» em chip sobre a imagem e «Ver tela» / «Ampliar» em chips | cabeçalho «Tela compartilhada · 2 pessoas assistindo» + botão «Tela cheia», imagem num quadro dentro do cartão | seguir o protótipo: imagem enchendo o cartão, os controles em chips por cima; manter (funções reais) «Tela cheia» (é o «Ver tela» do app) e «2 pessoas assistindo»; «Ampliar» não existe no app (não inventar) |
| Cartões das pessoas | retrato grande no centro, nome embaixo à esquerda sobre degradê, canto 16 | inicial pequena no canto, nome embaixo dela, borda verde em quem fala | seguir o protótipo: inicial grande no centro, nome embaixo; quem fala ganha o anel laranja do protótipo |
| Fileira de controles na chamada | Silenciar, Som, Câmera, Tela, Sair | não tem; os controles estão na faixa | decisão do agente: não repetir. O celular não tem câmera nem compartilhar tela pelo navegador, e Silenciar, Som e Sair estão na faixa logo abaixo, no mesmo lugar dentro e fora da chamada (dois MUDOs seriam ambíguos) |
| Navegação embaixo da faixa | continua | some na chamada, e a faixa desce para o lugar dela | manter (comportamento da chamada no celular desde a 0.18: o MUDO não muda de coluna ao abrir a chamada, e a bancada cobra isso) |

### celular-chamada-no-texto

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Tudo | conversa + barra compacta da chamada + navegação | conversa + faixa de voz + abas | seguir o protótipo pelas linhas «Comum» e «celular-conversa» |

### celular-convite (a «Entrar em» do link)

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

### celular-tela (o visualizador da tela compartilhada; cena nova)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | «Tela de Bia», «● Ao vivo», «Mirante do lago», «Ampliar pixels», X; imagem centrada no preto | não havia cena; o app tem o «Tela cheia» (cinema) com o botão «Sair da tela cheia» | acrescentar a cena (abre a chamada com a tela da Bia e toca «Tela cheia») |
| Cabeçalho | título, «Ao vivo», nome da janela, botões | só o botão «Sair da tela cheia» preso embaixo | seguir o protótipo: faixa de cima com «Tela de Bia», «Ao vivo» e o fechar (X) no lugar do botão de baixo; o nome da janela não chega ao celular (não inventar); «Ampliar pixels» não existe no app |

### Depois da correção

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

## Na junção

O que mudou ao juntar as três frentes (sessão, janelas e celular) no ramo `feat/i2-fidelidade`:

- **A caixa das Configurações tem 1260 px** (era 1180, `def7b935`). A 1440 px ela ocupava 82% da
  janela, e a `bancada/area-util.cjs` reprova abaixo de 85% nas telas de configurar (pedido do
  dono, 0.17: nada aglomerado numa coluna estreita). A 1260 px são 87%, e ela continua caixa.
- **O menu do servidor não tem folha própria**: o `menu-servidor.css` citado na tabela «Feito» das
  janelas saiu antes da junção (`9ab02583`); as regras do menu moram em `navegacao-2.css`, porque
  `tests/frontend.rs` reprova a mesma classe desenhada por duas folhas.
- **A placa da chamada diz só o servidor** («Clube do Vale», acima do nome da sala), no computador
  e no celular, como no protótipo; no computador o alto-falante em caixa diz que é sala de voz.
- **Ordem câmera → tela** nos três lugares do computador (o painel da chamada, a bandeja da vista
  da chamada e o cartão do operador), a pedido de quem coordena e como no protótipo.
- **O `celular-texto.css` foi regerado** depois de cada junção (`SEELE_REGERAR_TEXTO=1`), e não
  resolvido à mão.

## Na entrega 2.0

O que mudou ao juntar a fidelidade e a troca de chamada (`i2-voz-troca`) sobre a entrega 2.0
(servidor cego), no ramo `feat/ajustes-sobre-entrega`:

- **A troca de chamada manda no comportamento, a fidelidade na aparência.** No celular, a faixa
  da voz é a barra compacta do protótipo também com a chamada noutro servidor: a seta, a sala
  em cima e o servidor de lá embaixo, e o toque e o SAIR apertam os do painel da chamada do
  desktop (`celular-voz.js`). «Trazer a voz para cá» não voltou em lugar nenhum.
- **«Convidar pessoas» no painel de membros** (desktop-conversa, desktop-chamada): o botão já
  existia (`e2cb4c72`), mas só aparece para quem hospeda, e as capturas mostravam o Alex sem
  hospedar. Agora as duas cenas são do dono do servidor, como no protótipo, e o botão fica logo
  abaixo da lista, e não preso ao pé da coluna. Quem não pode convidar não o vê
  (`bancada/configuracoes-em-duas-portas.cjs` cobra as duas coisas e o caminho até A PORTA).
- **Uma marca só no alto da boas-vindas** e as ações só sem nome escolhido
  (`bancada/boas-vindas-uma-marca.cjs`). Na entrada, a faixa da janela perde a linha de baixo e o
  cabeçalho encosta nela: sem a assinatura, ela ficava como uma tira escura vazia. Ela não sai
  (é por onde se arrasta a janela, e onde ficam os semáforos do macOS e os botões do Windows), e
  por isso o cabeçalho também não sobe para dentro dela.
- **Sem cor fora dos tokens** (`tests/tokens.rs` reprovava já na fidelidade): os tons das marcas
  da trilha e o fundo do palco do celular são misturas das cores da palheta, no mesmo tom.
