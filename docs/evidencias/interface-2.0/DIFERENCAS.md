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

**Fora desta frente:** o comportamento de entrar e trocar de chamada entre servidores (o bloco
«Trazer a voz para cá») é de outro agente (`i2-voz-troca`).

As imagens lado a lado (protótipo à esquerda, app à direita) estão em `comparacao/`.

| Parte | Telas |
| --- | --- |
| [A sessão no computador](#a-sessão-no-computador) | desktop-conversa, desktop-chamada, desktop-chamada-em-outro-servidor, web-desktop-conversa |
| [Entrada, diálogos e configurações](#entrada-diálogos-e-configurações) | desktop-boas-vindas, desktop-recuperacao, desktop-servidores, desktop-adicionar-servidor, desktop-previa-convite, desktop-menu-do-servidor, desktop-convite, desktop-pedidos, desktop-mods, desktop-conta, desktop-nuvem, desktop-compartilhar, web-desktop-convite, web-desktop-previa-convite |
| [Celular](#celular) | celular-canais, celular-conversa, celular-chamada, celular-chamada-no-texto, celular-convite, celular-tela |


## A sessão no computador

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
| Cabeçalho | Chama + «SEE**LE**» (LE mais claro), selo «Dados de exemplo» | Chama + «SEELE» + «Voz, vídeo e texto num servidor seu» + Perfil + ajustes | manter (motivo: perfil e ajustes são funções reais; o selo é só do protótipo) |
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
| Desfoque atrás | sessão desfocada | sessão escurecida, nítida | seguir o protótipo |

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
| Herói «Boas-vindas» atrás do diálogo | não | sim | decisão do agente: a boas-vindas é do app no computador; na página aberta pelo convite ela sai |

### web-desktop-previa-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | a mesma prévia do desktop, «Convite por código», dentro da página | sem captura | decisão do agente: cena nova com a prévia do convite aberta na página (a mesma janela de `camada-servidores.js`) |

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
| Faixa dentro da chamada | a mesma barra, `‹` | «▾ Minimizar» no lugar do nome | seguir o protótipo: o nome da sala continua, a seta gira para baixo e o rótulo de leitor de tela diz «Recolher a chamada» |
| SEGURE (aperte para falar) | não existe | o MUDO vira «Segure» | manter (função real: modo segurar para falar); a palavra fica no rótulo de leitor de tela e o botão ganha o estado visual |

### celular-canais (a gaveta de canais)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Organização | gaveta da esquerda (min(305 px, 88 vw)) por cima da conversa escurecida, com X para fechar | página inteira da aba SERVIDOR | seguir o protótipo: gaveta sobre a conversa escurecida, X e toque fora fecham (voltam à Conversa); decisão do agente: a gaveta para acima da faixa de voz e da navegação, que ficam ao alcance (regra do núcleo) |
| Cabeçalho da gaveta | marca do servidor (37 px, canto 11), nome 16 px peso 650, subtítulo «Servidor de amigos», seta do menu, X | selo + «Clube do Vale» gigante no topo, e de novo «Clube do Vale» com seta | seguir o protótipo: marca (a sigla do servidor), nome, subtítulo e seta do menu do servidor, X; manter (função real) o endereço como subtítulo, já que o app não tem a descrição do servidor |
| Trilha de servidores | não aparece no celular; trocar é pelo menu do servidor («Meus servidores») | Chama + «CDV» + «+» deitados no alto | decisão do agente: fica, compacta, sob o cabeçalho (trocar entre as conversas abertas é função real e a bancada exige a trilha acima das salas); a Chama decorativa sai |
| Ordem dos grupos | «Canais de texto» e depois «Salas de voz» | «Salas de voz» e depois «Canais» | seguir o protótipo |
| Título dos canais | «Canais de texto» | «Canais» | seguir o protótipo |
| Linha de canal | `#` cinza + nome 14 px, 40 px de altura, sem divisória; o atual com fundo `#392b28` e texto `#ffb284` | `#` laranja + nome 17 px, divisória entre linhas, atual sem destaque de fundo | seguir o protótipo (alvo de 44 px) |
| Linha da sala de voz | alto-falante + nome + contagem num selinho (`2`); tocar entra | cartão com «Sala de jogos 2/8» e dois botões «Entrar na sala» e «Mudo» | seguir o protótipo: linha com alto-falante, nome e selinho; tocar a linha entra; decisão do agente: o selinho mostra «2/8» (o limite é real) e o ENTRAR MUDO fica como botão de ícone de 44 no fim da linha (função real: chegar calado) |
| Pessoas na sala | avatar 21 px + nome 12 px + barrinhas laranja de quem fala | ponto + nome + «fala» em verde | seguir o protótipo: a inicial colorida (o app não tem retrato aqui) e as barrinhas laranja; «fala» continua para o leitor de tela |
| Marcas da sala (aqui, senha, cheia) | não tem | «Você está aqui», «Pede senha», «Cheia» | manter (função real) como selinhos pequenos na linha |
| «Adicionar servidor» | linha com `+` no fim da lista | `+` na trilha | seguir o protótipo: linha «Adicionar servidor» que abre o mesmo adicionar; o `+` da trilha sai para não repetir |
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
| Navegação embaixo da faixa | continua | some na chamada (a telemetria entra no lugar) | manter (comportamento da chamada no celular: a fileira da telemetria tem a altura das abas) |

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
