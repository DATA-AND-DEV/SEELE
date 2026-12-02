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

  O caminho direto vem da escada do anfitrião: só **IPv6 global** ou **IP
  próprio**. Porta no roteador ainda não conta, porque o UPnP abre só a porta
  da sala e não as portas do repasse. O furo de NAT não serve a quem chega por
  relay.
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

## O que ficou de fora nesta entrega

- **A opção de quem hospeda «aceitar entradas por ponte de amigos»** e a marca
  «entrou pela ponte de Maria» na lista de pessoas. Hoje a ponte só entra na
  ligação **pessoal** (`@CÓDIGO`), sempre com aceite, e a entrada num servidor
  não a usa. Para servidores, quem liga precisa declarar que entra por ponte.
  Isso pede um campo versionado no `Hello` ou um verbo novo, e a marca na
  lista pede um campo novo no fio da lista de pessoas. Fica para a próxima
  versão do protocolo de controle.
- **O relay de quem hospeda** (a linha `RELAY` no `ATENDE`). O ponto novo já
  repassa a linha (P4), mas o enlace do anfitrião ainda não aceita uma conexão
  que chega pelo relay dele: «pelo relay só passam as conexões que esta ponta
  discou». Falta o anfitrião alocar quando chega o `CHAMADO`, dar permissão ao
  IP de quem liga e pôr o candidato `relay` no próprio ICE. Até lá, só quem
  liga usa relay, e a ligação ainda fecha quando um dos lados tem relay.
- **A troca «sou ponte» dentro do mesmo servidor.** Exigiria dizer ao servidor
  a relação de amizade, ou um verbo novo entre pares. Fica coberta pela
  ligação pessoal.
- **UPnP das portas do repasse**, para «porta no roteador» contar como caminho
  alcançável.
- **«Pela ponte de Maria» na tela da ligação.** A amostra da voz já traz o
  nome (`AmostraDaVoz::ponte`), e o registro o grava. Falta a frase no estado
  da ligação.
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
