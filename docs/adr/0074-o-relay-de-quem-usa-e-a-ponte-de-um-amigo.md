# 0074 — O relay de quem usa e a ponte de um amigo entram na escada

Status: **proposto** · parte P5 do plano
`docs/superpowers/plans/2026-12-01-alcance-e-conta.md`, desenho
`docs/superpowers/specs/2026-12-01-alcance-relay-e-ponte-design.md` (§2, §3, §6)
Data: 2026-12-02
**Emenda:** [0022](0022-alcancar-um-dogma-pela-internet.md) (retransmissão fora
de escopo) e [0063](0063-a-linha-2-fala-webrtc.md) (a linha 2 sem relay).
**Depende de:** [0072](0072-o-repasse-e-um-turn-minimo-proprio.md) (o repasse).

## Contexto

O 0022 deixou a retransmissão fora de escopo por decisão: o tráfego passando
pela máquina de um terceiro é o que separa este produto do que ele existe para
não ser. O 0063 levou a mesma regra à linha 2: o WebRTC dela fala ICE sem TURN.
O resultado é uma escada sem saída quando as duas redes não deixam o caminho
direto abrir (NAT simétrico ou CGNAT dos dois lados, rede que só sai por
proxy). O dono não quer uma ferramenta que «funciona às vezes».

A regra de custo do dono continua: nada no meio pago pelo projeto. Mudam os
terceiros admitidos.

## Decisão

A escada de uma ligação ganha dois degraus no fim, nesta ordem, **só quando o
direto não abriu**:

1. **O relay TURN da Cloudflare na conta de quem liga** (P3): a chave é da
   pessoa, o aceite diz o que a Cloudflare vê e quem paga acima da cota, e o
   app para no teto do mês que a pessoa definiu.
2. **A ponte de um amigo** (P5): o PC de um amigo de quem liga repassa os
   pacotes cifrados pelo repasse embutido (0072).

Nenhum dos dois é do projeto, e nenhum é de um desconhecido. Um relay de
terceiro qualquer continua fora, como no 0022 (a exceção do 0045, por MOD com
tela que nomeia o terceiro, segue igual).

### A ponte de um amigo, como foi construída

- **A opção** «Deixar meus amigos usarem este PC como ponte» nasce
  **desligada**. Ela guarda o teto do mês em GB (padrão 50) e o uso, que zera
  quando o mês vira (UTC): `seele_core::repasse_de_amigo::opcao`.
- **Quando a ponte pode servir** (`PoliticaDoRepasse::pode_servir`), nesta
  ordem:
  1. a opção está ligada;
  2. a rede não é medida (por plataforma, com melhor esforço; **na dúvida, não
     serve**: `apps/seele-app/src/rede_medida.rs`);
  3. há caminho direto de fora;
  4. o uso está abaixo do teto.

  O caminho direto vem da escada do anfitrião: **IPv6 global**, **IP
  próprio** ou, desde a onda 4, **porta no roteador**, com a faixa do repasse
  aberta no mesmo roteador quando um amigo pede (ver «As portas do repasse no
  roteador», abaixo). O furo de NAT não serve a quem chega por relay.
- **Quem pede** é só quem está em **AMIGOS** na agenda da ponte, e não
  bloqueado. Quem não é amigo não recebe resposta nenhuma, nem «agora não»: a
  ponte não confirma que existe.
- **Como se pede.** Datagramas selados direto ao socket da sala do amigo
  (`seele_proto::repasse_de_amigo`, `SEELE-REPASSE/1`).
  - **A cifra:** X25519 da chave efêmera de quem pede com a chave do código da
    ponte, e AES-256-GCM.
  - **A autoria:** o pedido é assinado com Ed25519 pela chave de quem pede, com
    rótulo próprio, efêmera, destino e instante; a tolerância do instante é de
    2 minutos.
  - **O tamanho:** a resposta é sempre menor que o pedido, então não há
    amplificação.

  O desenho falava em conectar à sala e perguntar dentro da conexão. O
  datagrama selado faz o mesmo sem abrir uma sessão inteira por amigo, e sem
  mexer no protocolo de controle.
- **A descoberta:**
  1. Quem liga procura **em paralelo** só os amigos **lembrados como ponte**
     (no máximo 8). Acha a sala de cada um pelo código no ponto de encontro e
     confere a chave contra o código.
  2. Pergunta só «pode servir agora?», **sem o destino**.
  3. Entre as que dizem «sirvo», vale a de menor atraso.
  4. **Depois do aceite**, e só então, quem liga pede a credencial **para
     aquele destino**. A ponte emite uma credencial de 12 horas presa ao par
     `[IP de quem liga, IP de quem recebe]`. A porta zero vale qualquer porta,
     o que cobre o NAT simétrico. A ponte não cruza famílias de endereço.
- **A credencial nunca passa pelo ponto de encontro.** O ponto vê o que já via:
  a busca pelo código.
- **O aceite de quem recebe**, na ligação pessoal:
  1. Vai pelo ponto novo, cifrado para a chave do código de quem recebe
     (`CONSULTA`/`DECIDIU`, P4).
  2. A sala de quem recebe põe a pergunta na tela, que nomeia quem liga e a
     ponte e diz que a ponte vê o IP.
  3. Sem resposta em 23 s, é recusa.
  4. Recusada, a ponte nem emite.
  5. **Sem a linha `CHAVE` no `QUEM3`, o ponto é antigo** e a ponte não entra:
     a ligação segue como antes.
- **A lembrança «é ponte»** fica na agenda: `Contato.repasse`, com o valor e o
  quando. Depois de uma ligação pessoal com um amigo, nos dois sentidos, o app
  pergunta «pode servir?» à sala dele pelo mesmo canal selado. Qualquer
  resposta que não seja «agora não, desligada» quer dizer «é ponte».
  «Desligada» quer dizer que não é. O silêncio não muda nada. Uma lembrança
  mais velha nunca troca a guardada. Não houve mudança no fio de controle:
  pares antigos simplesmente não respondem ao pedido selado.
- **O registro de chamada** grava os relays assim:

  | campo | relay da Cloudflare | ponte de um amigo |
  |---|---|---|
  | `como` | `relay_cloudflare` | `ponte` |
  | `candidato` | `relay` | `relay` |
  | `ponte` (o nome do amigo) | não aparece | aparece |

  O campo `ponte` só aparece quando há ponte: o arquivo de uma chamada direta
  não muda.
- **A tela da ligação diz por onde a conversa anda** (onda 4, parte C), discreto,
  na pílula do estado, depois de CONEXÃO NO AR:

  | o caminho | a tela diz |
  |---|---|
  | direto | nada |
  | a Cloudflare de quem liga | «PELO SEU RELAY» |
  | a Cloudflare de quem hospeda | «PELO RELAY DE» e o nome do servidor (na sala pessoal, o apelido de quem recebe) |
  | a ponte de um amigo | «PELA PONTE DE» e o nome que quem liga deu ao amigo |

  - **Quem decide é o núcleo**, `Enlace::relay_no_caminho`
    (`enlace/relay_no_caminho.rs`). O relay desta máquina é o candidato
    **local** do par. O de quem hospeda é o **remoto**: quem liga não alocou
    nada e só sabe porque o endereço do par é um dos que o anfitrião mandou
    na linha `RELAY`. Com os dois, vale o desta máquina, que é o que soma no
    teto dela.
  - **A volta acrescenta** à sessão os endereços `RELAY` que recebe, porque o
    anfitrião pode alocar outro endereço na volta. Sem isso, a tela calava
    depois de uma volta pelo relay do anfitrião.
  - **O retrato da FFI** leva `relay_do_caminho` (`seele_ffi::relay_do_caminho`):
    um `tipo` de uma lista fechada e, na ponte, o nome. Nenhum endereço,
    nenhuma credencial. O registro de chamada tira dali o nome da ponte.
  - **Na bateria a tela também não diz nada**: o caminho de antes caiu.
  - **Só o app.** O retrato do navegador não traz o campo. Para a tela poder
    dizer «relay», o guarda «a ui/ não oferece TURN» ganhou a `tela-chamada.js`
    entre os arquivos da exceção de REDE: a tela só lê o retrato.

### O que cada terceiro vê

| quem | vê | não vê |
|---|---|---|
| a Cloudflare (relay de quem liga) | os IPs das duas pontas, horário e volume | o conteúdo (DTLS de ponta a ponta) |
| o amigo que é ponte | os IPs das duas pontas e o volume, e que os dois se falaram | o conteúdo |
| o ponto de encontro | a busca pelo código, como antes, e o aceite **selado** (sabe que houve uma consulta, não quem é a ponte) | a credencial da ponte, o nome dela, a decisão em claro |

### Proteções contra relay aberto (somadas às do 0072)

- A ponte só emite para amigos, e só para o par pedido, um para um.
- A opção desligada, o teto, a rede medida ou a falta de caminho dizem «agora
  não». Nos dois últimos casos, a ponte desce o repasse que não tem alocação
  viva.
- O pedido é calado quando a assinatura não confere, quando o instante está
  fora da tolerância ou quando o pedido é para outra ponte.
- O atendimento na sala tem teto: 60 pedidos de ponte e 6 consultas por
  minuto.

### A volta da bateria pelo relay (onda 3, parte R)

Uma ligação que abriu pelo relay e caía no meio voltava pela escada de sempre,
justamente a que não abria. Agora a volta da bateria (`enlace::voltar`):

1. tenta o caminho direto primeiro, como sempre, e depois o ponto (o `CHAMA` e
   o IPv6);
2. se nada disso abre, e a sessão tem fonte de relays, pede credencial **nova**
   à mesma fonte da entrada. A da Cloudflare é curta e pedida na hora. A da
   ponte é pedida de novo ao amigo, porque o repasse dele pode ter caído junto.
   Com a credencial, a volta aloca da ponta nova, chama de novo com o endereço
   no relay e disca por ele (`enlace/de_volta_pelo_relay.rs`).

Outras regras da volta:

- **Quem entrou pelo relay chama pelo ponto** na volta, qualquer que seja o
  escopo do endereço que o ponto deu: a sessão entrou por ele.
- **Quem entrou direto** volta como antes, e só chega ao relay se nem o direto
  nem o ponto o trouxerem. Sem fonte, nada muda.
- **O uso do relay da volta** entra em `Enlace::uso_dos_relays` ao lado do uso
  da entrada, e soma no teto de quem paga.
- **O aceite não se repete na mesma ligação.** A fonte da ponte é uma por
  ligação e lembra as pontes que quem recebe já aceitou nela. A volta pela
  mesma ponte não pergunta de novo. Uma ponte de outro amigo é outra pessoa
  vendo o IP de quem recebe, e é perguntada. O desenho permite isso: a sala de
  quem recebe não condiciona o candidato da ponte a uma consulta nova, e o
  aceite foi dado para esta ligação e esta ponte.

### O relay de quem hospeda (onda 3, parte H)

A sala pessoal e o HOSPEDAR AQUI alocam na Cloudflare de quem hospeda, e quem
entra pelo ponto sem caminho direto passa pelo relay do anfitrião. Quem liga
não precisa de chave nenhuma.

- **Só quando o direto não abriu.** Na primeira chamada ninguém aloca. Quem
  liga, depois do prazo da discagem, chama de novo pelo ponto, também sem relay
  próprio (`Chamada::chamar_de_novo`), e é no segundo `CHAMADO` da mesma
  tentativa que o anfitrião aloca.
- **Como o anfitrião reconhece a segunda chamada**, sem campo novo no fio: um
  `CHAMADO` com um `U` ainda não visto e algum candidato em comum com um
  `CHAMADO` atendido nos últimos 30 s. O ponto põe por último o endereço que
  viu de quem liga, e a segunda chamada sai do mesmo socket. Quando a segunda
  chamada é a do IPv6 ou a do relay de quem liga, o endereço visto também se
  repete, e o relay do anfitrião vai no mesmo `AQUI`.
- **A alocação sai em até 2 s** (o ponto espera o `ATENDE` por 3 s), numa
  tarefa à parte. Os `CHAMADO`s que chegam enquanto ela sai esperam a mesma
  resposta. O anfitrião põe a alocação como candidato `relay` local do par do
  `CHAMADO` (`Ponta::chamado_com_relays`) e manda o endereço numa linha `RELAY`
  do `ATENDE`. O ponto novo a repassa no `AQUI`.
- **Uma alocação, dividida.** O TURN dá uma alocação por 5-tupla (RFC 8656 §5),
  e o anfitrião atende por um socket só. `Ponta::alocar` devolve a alocação
  viva que a ponta já tem naquele servidor, com permissão para os IPs novos, e
  um pedido que chega enquanto a primeira sai espera por ela. Isso vale também
  para a volta da parte R. O uso de uma alocação dividida soma uma vez só
  (`UsoDoRelay::mesma_alocacao`).
- **Tetos.** Uma alocação por tentativa (a mesma, dividida); no máximo 6
  tentativas servidas ao mesmo tempo e 6 novas por minuto (cada uma pede uma
  credencial à fonte: na Cloudflare, uma chamada à API). O uso soma no teto do
  mês de quem hospeda a cada reavivamento do registro e quando o encontro para.
  O teto do mês é o da própria `RelayCloudflare`: no teto, a fonte não dá
  relay e nada aloca.
- **Com o ponto antigo, nada muda.** Ele descarta a linha `RELAY`. Quem liga
  faz uma ida e volta a mais ao ponto e recebe a falha de antes
  (`NatNaoAbriu`).
- **A volta da bateria** faz o mesmo. Depois do direto, do `CHAMA`, do IPv6 e
  do relay de quem liga, se nenhuma segunda chamada foi atendida, chama de
  novo pelo ponto (`voltar_pelo_relay_de_quem_hospeda`). Uma sessão que entrou
  pelo relay do anfitrião chama pelo ponto na volta, como a que entrou pelo
  relay de quem liga.
- **No app**, a mesma `RelayDoApp` das ligações vira o `RelayDoAnfitriao` da
  sala pessoal e do servidor guardado (`rede::relay_de_quem_hospeda`), e a
  chave colada depois de hospedar vale no próximo `CHAMADO`.

### As portas do repasse no roteador (onda 4, parte B)

Antes, o repasse só servia com IPv6 global ou IP próprio: atrás de um
roteador, as portas do TURN embutido não eram mapeadas, e a porta da sala
aberta por UPnP não bastava.

- **Uma faixa fixa e pequena:** `PORTAS_DO_REPASSE`, 8390 a 8394
  (`seele_core::repasse_de_amigo`): a porta de escuta e uma por alocação (o
  teto do repasse é de quatro). Longe da 8383 (servidor) e da 8385 (sala). O
  app sobe o repasse sempre nela, e quem abre o roteador à mão sabe o que
  abrir. No `seele-repasse`, com a escuta na porta zero e uma faixa em
  `Config::portas`, a escuta toma a primeira porta livre da faixa e as
  alocações as outras.
- **O mapeamento é pedido quando um amigo pede**, e só quando a sala pessoal
  abriu a porta dela no mesmo roteador (o degrau `PortaNoRoteador`): sem IP
  de fora, com a opção ligada e fora de rede medida, o atendente da ponte
  pede a faixa ao roteador (`AtendenteDoRepasse::com_mapeador`, montado no
  app com `alcance::porta::abrir_faixa`).
  - Cada porta é pedida com a **mesma porta de fora e de dentro**, porque o
    repasse anuncia a porta local no endereço repassado. Não há recuo para
    «qualquer porta».
  - Uma porta recusada desfaz as que já tinham aberto, e a falha diz qual foi.
  - O IP público vem do roteador, conferido como global antes de mapear (o
    mesmo cuidado do CGNAT da porta da sala). É ele o `ip_anunciado` do
    repasse.
- **Enquanto o roteador responde, a ponte cala.** O pedido de quem liga se
  repete a cada 400 ms, e a repetição acha a resposta. O roteador tem 8 s;
  depois disso, conta como recusa.
- **Recusado, «agora não, sem caminho», como antes**, e a recusa vale por
  5 minutos: os pedidos seguintes nem incomodam o roteador.
- **A faixa volta ao roteador quando o repasse desce:** a sala desceu, a
  política deixou de servir (opção desligada, teto, rede medida), ou o
  repasse ficou ocioso por 2 minutos, sem alocação viva e sem pedido de
  amigo (`AtendenteDoRepasse::arrumar`, na volta de fundo do app). Uma
  credencial emitida e não usada morre junto. A volta da ligação já pede
  outra. Devolver confere o dono de cada regra, como a porta da sala. Se o
  app cair de mau jeito, a validade de uma hora fecha as regras sozinha.
- **A tela de Configurações › Rede** conta a porta no roteador como caminho
  até o roteador recusar a faixa.

### A ponte de um amigo na entrada num servidor (onda 4, parte A)

A ponte deixa de ser só da ligação pessoal. Quem entra num servidor hospedado
e não abre pelo direto, pela Cloudflare nem pelo relay de quem hospeda tenta a
ponte de um amigo lembrado, como último degrau. **Sem aceite a cada entrada**:
quem hospeda decidiu de antemão, pela opção «aceitar entradas por ponte de
amigos», ligada por padrão (decisão 6 do desenho).

- **Protocolo 14.** Três itens novos, todos no fim das listas (ADR 0058):
  `ClientMessage::EntroPelaPonte { ponte }`, `ServerMessage::PelaPonte { pessoa,
  ponte }` e `DisconnectReason::PonteRecusada`. O nome da ponte tem até 64
  bytes, sem controle (`MAX_NOME_DA_PONTE_LEN`).
- **A declaração vai entre o desafio e a prova**, e não no `Hello`. O `Hello` é
  posicional e sai carimbado com a mínima: quem entra só sabe a versão
  negociada pelo carimbo do `Challenge`. O `Aperto` (seele-sessao) declara só
  quando o carimbo é 14 ou mais e o caminho que o enlace escolheu é a ponte de
  um amigo (`OrigemDoRelay::Repasse { nome }`). A prova segue logo depois
  (`Aperto::enviado`).
- **O servidor** aceita a declaração como segundo quadro só num aperto 14; num
  aperto 13 ela é `ProtocolViolation`. Depois da prova conferida, com a opção
  desligada, recusa com `PonteRecusada` antes de existir sessão: ninguém lá
  dentro vê a pessoa chegar.
- **A opção mora no banco do servidor**, na tabela `configuracao`, chave
  `entradas_pela_ponte` (`aceitas`/`recusadas`). A migração 23 grava
  `aceitas`, e a falta da chave também vale como aceita
  (`seele_server::entradas_pela_ponte`). Mudar a opção vale na próxima entrada:
  quem já está dentro fica.
- **A marca na lista.** O servidor guarda, por presente, a ponte que a conexão
  vigente declarou (`Presentes::marcar_a_ponte`). Quem está dentro recebe
  `PelaPonte` logo atrás do `PersonPresent` de quem chegou. Quem chega depois
  recebe a marca na fotografia do começo, atrás do `PersonPresent` de cada
  presente. Uma reconexão por outro caminho troca a marca (ou a tira, com
  `ponte: None`). Pares 13 não recebem nada disso (`entende_a_mensagem`).
- **No app**, a mesma `PonteDaLigacao` entra na entrada num servidor com
  `aceite_de: None` (`repasse_de_amigo::ponte_na_entrada`); a sala desta
  própria máquina não a usa. A opção fica em A PORTA, bloco PONTE DE AMIGOS
  (`entradas_pela_ponte` e `aceitar_entradas_pela_ponte`). A marca «entrou pela
  ponte de Maria» aparece na linha da pessoa, na sala de voz e fora das salas.
  A recusa diz quem pode mudar (`MOTIVOS.PonteRecusada`).

## O que ficou de fora nesta entrega

- **A troca «sou ponte» dentro do mesmo servidor.** Exigiria dizer ao servidor
  a relação de amizade, ou um verbo novo entre pares. Fica coberta pela
  ligação pessoal.
- **O relay de quem hospeda no registro de chamada.** A tela o diz, mas o
  registro grava `como` só para o relay desta máquina (`relay_cloudflare`) e
  para a ponte. Quem entrou pelo relay do anfitrião aparece com o caminho que
  a chegada deu e com um candidato que não é `relay`. Pede um valor novo de
  `como` no formato do registro.
- **O PCP da faixa do repasse no IPv6.** Com IPv6 global, a ponte serve como
  antes, sem pedir ao firewall do roteador que deixe entrar na faixa: o `Ok`
  do PCP não prova nada (`alcance::pcp`), e o IPv6 global já contava.
- **A rede medida no Mac ligado ao Wi‑Fi de um celular** não é percebida: o
  macOS só a diz pela API do Network.framework. O texto da opção avisa.

## Consequências

- O 0022 e o 0063 deixam de dizer que todo relay está fora. Continuam fora o
  relay do projeto e o de desconhecidos. A linha 2 (navegador) continua sem
  TURN nesta entrega: o guarda «a ui/ não oferece TURN» ganhou só a exceção de
  REDE, no app.
- O seele-core passa a depender do seele-repasse, que é folha (`check-deps`).
- A sala pessoal sobe com `Hospedagem::iniciar_sala_com_atencoes`, e as
  atenções são montadas no próprio servidor com a semente da sala. No app, a
  semente continua pedida num lugar só (o guarda do frontend).
