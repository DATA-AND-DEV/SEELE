# Diferenças protótipo × app — entrada, diálogos e configurações

Escopo do filho `fid-dialogos` (ramo `feat/i2-fid-dialogos`). Protótipo aprovado:
`app-interface/capturas-interface/*.png` e `src/prototipos/interface/{Entry,AddServer,Admin,ServerMenu,Call}.tsx`.
App: capturas regeradas de `e2b52693` + `130c1b94` com `tools/capturas-interface-2.cjs`.

Legenda da coluna **Decisão**: «seguir o protótipo»; «manter (motivo: função real X)»;
«decisão do agente: …». O estado final de cada item está na seção «Feito» no fim.

## Achado transversal: os diálogos do protótipo são caixas compactas sobre a sessão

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

## desktop-boas-vindas (a entrada, além do herói)

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Arte | LE acenando | Chama com brilho (pai, `e2b52693`) | feito pelo pai |
| Título | «Boas-vindas ao SEELE» em 2 linhas, coluna da esquerda | 1 linha, largura toda | seguir o protótipo: título grande na coluna do texto |
| Subtítulo | «…você só precisa de um nome. Não pedimos e-mail nem senha.» | «…basta um nome. A conta, com e-mail e senha, é opcional…» | manter (motivo: a conta opcional da 2.0 pede e-mail e senha; a frase do protótipo seria falsa) |
| Ações do herói | «Começar» (principal), «Já tenho as 24 palavras», link «Explorar sala de exemplo» | nenhuma ação no herói; os três painéis embaixo | decisão do agente: «Começar» leva ao nome (o perfil, que é onde o app guarda o nome) e «Já tenho as 24 palavras» abre Configurações → Conta → Recuperar; a sala de exemplo não existe no app e fica fora |
| Passos 1–4 (nome, aviso, 24 palavras, conferir) | assistente de 4 passos | o app cria a identidade sozinho; nome no perfil; 24 palavras em Conta | manter (motivo: o app não tem assistente; não inventar) |
| Cabeçalho | Chama + «SEE**LE**» (LE mais claro), selo «Dados de exemplo» | Chama + «SEELE» + «Voz, vídeo e texto num servidor seu» + Perfil + ajustes | manter (motivo: perfil e ajustes são funções reais; o selo é só do protótipo) |
| Painéis «Onde você está», «Ligar pelo código», «Hospedar» | não existem na primeira abertura | existem | manter (motivo: conectar, amigos e hospedar são funções reais da entrada) |

## desktop-recuperacao

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | passo 3 de 4: «Anote as 24 palavras na ordem», grade 3×8 numerada, «Já anotei» / «Voltar» | sem captura; as palavras ficam em Configurações → Conta → «Mostrar as 24 palavras» | decisão do agente: a captura do app passa a ser a Conta com as palavras à mostra (cena nova no script) |
| Grade das palavras | 3 colunas, número pequeno à esquerda, fonte mono, cada palavra num cartão | lista do app (`#conta-frase`) | seguir o protótipo na grade (3 colunas, número + palavra, mono) |

## desktop-servidores

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | «Seus servidores»: cartão com linhas (sigla, nome, «Abrir →»), botão «Adicionar servidor» | sem captura; a entrada lista os servidores em «Onde você está» | decisão do agente: a captura do app passa a ser a entrada com servidores conhecidos (cena nova) |
| Linha do servidor | sigla em quadrado + nome + «Abrir →» laranja | linha da lista de conhecidos | seguir o protótipo onde a lista já é desenhada (sigla + nome + «Abrir») |

## desktop-adicionar-servidor

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Título, subtítulo, duas opções, textos | iguais | iguais | — |
| Seta das opções | chevron de traço (`›`) | triângulo cheio (`▸`) | seguir o protótipo |
| Desfoque atrás | sessão desfocada | sessão escurecida, nítida | seguir o protótipo |

## desktop-previa-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Título | nome do servidor («Noite de jogos») | endereço («noite.exemplo.br:8383») | manter (motivo: antes de conectar o app só conhece o endereço do link) |
| Voltar | chevron de traço | triângulo cheio | seguir o protótipo |
| Cartão | sigla colorida + nome + «Convite por link» | sigla + endereço + «Convite por link» | — (mesma forma) |
| Aviso | uma linha com ícone de escudo: «Quem cuida do servidor aprova cada entrada…» | lista de 4 marcadores | decisão do agente: as 4 frases são reais e o app não sabe se há aprovação antes de bater; viram linhas com ícone, como a do protótipo, e as duas de detalhe (uso único, o servidor atual continua aberto) ficam mais discretas |
| Botão | «Pedir para entrar» | «Entrar» | manter (motivo: o app só sabe se há aprovação depois de bater na porta) |

## desktop-menu-do-servidor

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Itens | Configurações do servidor, Convidar pessoas, Pedidos para entrar, Cargos, Moderação, Mods, Meus servidores | os mesmos + «Pessoas banidas» + «Sair do servidor»; «Mods do servidor» | «Mods» como no protótipo; «Pessoas banidas» é pedido do pai (sai do pé do painel de pessoas); «Sair do servidor» manter (função real) |
| «Moderação» | abre a escolha de quem remover | abria a lista dos banidos | seguir o protótipo: abre a escolha de quem moderar (`130c1b94`) |
| Contador em «Pedidos para entrar» | número laranja à direita quando há pedidos | não tinha | seguir o protótipo (conta da portaria) |
| Medidas | item 37 px, texto 13 px, raio 6, caixa `#25262e` com borda `#46444f`, largura do conteúdo | item 42 px, texto 14 px, faixa da largura da coluna | seguir o protótipo |
| Cabeçalho (sigla/imagem, «Seu servidor») | — | — | do pai (lista de canais) |

## desktop-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Onde abre | caixa «Convidar pessoas» com o nome do servidor de subtítulo | Configurações do servidor → «Entrada» (A PORTA), tela cheia, duas colunas | seguir o protótipo na moldura (caixa); a seção continua a mesma |
| Link principal | «Link de convite» com «Copiar link» laranja; «Quem abrir o link entra pelo navegador.» | `seele://7K4M…` e, abaixo, o link do navegador | decisão do agente: o link do navegador vem primeiro (é o que serve a quem não tem o app); o `seele://` e os links reserva vão para «Detalhes técnicos» recolhidos |
| Código curto | campo mono + «Copiar código»; «Quem recebe o código pode digitá-lo em Adicionar servidor.» | frase «Código do servidor: 7K4MNPQRST…» | seguir o protótipo: campo + botão copiar |
| «Cada entrada passa por você» | cartão explicando pedidos | não existe (quem pode entrar fica na coluna da direita) | manter a coluna «Quem pode entrar» (senha, convite de uso único, aprovação são reais) |
| Links reserva («Convite alternativo», «Link reserva do navegador») | não existem | visíveis | decisão do agente: dentro de «Detalhes técnicos» |

## desktop-pedidos

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura | caixa «Pedidos para entrar» com o nome do servidor | tela cheia «Quem pode entrar neste servidor», selo «1 pedido» | seguir o protótipo na moldura e no título |
| Linha do pedido | avatar, nome, «Quer entrar em Clube do Vale», Recusar / Aprovar | «Diz chamar-se «Nina»», detalhe do convite, «Conferir código de segurança» | manter o conteúdo (motivo: o app não confirma o nome, e o código de segurança é real); forma da linha como no protótipo |
| Nota | «O pedido fica salvo no servidor enquanto ninguém decide, mesmo se a pessoa fechar a página.» | não tem | seguir o protótipo |
| Coluna «Como se entra» (senha, convite, aprovação) e «Já decididos», «Convites» | não existem | visíveis | manter (funções reais); decisão do agente: abaixo dos pedidos, recolhidas em «Como se entra» |
| Fechar | ✕ | «Fechar» | seguir o protótipo |

## desktop-mods

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura | caixa «Mods» com o nome do servidor | Configurações do servidor → Mods | moldura da caixa (achado transversal) |
| Cabeçalho laranja | «Mods acrescentam jogos e ferramentas ao servidor / Ligue só os mods que fazem sentido…» | «Mods acrescentam jogos e ferramentas ao servidor.» simples | seguir o protótipo |
| Linha | nome legível + descrição + chave Ligado/Desligado | identificador `vale/enquetes`, versão, código, selo, «Apagar mod», «Ativar/Desativar», caixa de seleção | manter (motivo: ativar/desativar/apagar/escolher para o servidor são reais); decisão do agente: versão e código ficam como estão (o app não tem nome legível nem descrição no `ModInstalado`) |
| Abas Catálogo, Armazenamento, Permissões, Diagnóstico | não existem | existem | manter (funções reais) |
| Rodapé | «Descartar alterações» / «Salvar alterações» | «Descartar» / «Salvar alterações» | seguir o protótipo no texto |

## desktop-conta

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Moldura | caixa «Configurações / Suas escolhas neste computador», abas | tela cheia, coluna | achado transversal |
| Cartão «Conta opcional» | frase + «Sem conta» + botão laranja «Criar uma conta» | e-mail, senha, «Entrar», «Criar conta» sempre abertos | manter os campos (motivo: entrar e criar são reais); decisão do agente: «Criar conta» passa a ser o principal |
| Cartão «As 24 palavras» | texto + nota | «Mostrar as 24 palavras» + texto | — (mesma função) |
| «Recuperar com as 24 palavras», «Identidades guardadas» | não aparecem | aparecem | manter (funções reais) |

## desktop-nuvem

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | «Configurações do servidor»: «Onde Clube do Vale funciona», «Neste computador», «Sua conta na Cloudflare», «Chamadas pela Cloudflare» | sem captura; a função mora em Configurações → «Rede» (relay e nuvem) | decisão do agente: cena nova com a seção Rede, na mesma caixa |

## desktop-compartilhar

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Título | «O que você quer mostrar?» | «Compartilhar a tela» | seguir o protótipo |
| Subtítulo | «Quem está na Sala de jogos, em Clube do Vale, vê só o que você escolher.» | rótulo «O que mostrar» | seguir o protótipo (com a sala e o servidor do retrato) |
| Fechar | ✕ redondo | «esc fecha» | seguir o protótipo (✕; Esc continua fechando) |
| Escolher | clicar no cartão já compartilha | escolher o cartão + «Compartilhar» | manter (motivo: resolução, quadros e som são escolhas reais antes de começar) |
| Resolução, quadros, som | não existem | visíveis | manter (função real) |
| Nota do som | igual | igual + «e você continua ouvindo todos» | — |

## web-desktop-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Tela | cartão «Você recebeu um convite / Clube do Vale» + «Como você quer aparecer?» + nome + «Entrar» | entrada larga com o diálogo «Onde você já esteve» e o endereço posto | captura refeita pelo caminho real (`oferecerOLinkDoNavegador`); a página pede o nome no `#tela-auth` depois de conectar |
| Herói «Boas-vindas» atrás do diálogo | não | sim | decisão do agente: a boas-vindas é do app no computador; na página aberta pelo convite ela sai |

## web-desktop-previa-convite

| Item | Protótipo | Entregue | Decisão |
|---|---|---|---|
| Cena | a mesma prévia do desktop, «Convite por código», dentro da página | sem captura | decisão do agente: cena nova com a prévia do convite aberta na página (a mesma janela de `camada-servidores.js`) |
