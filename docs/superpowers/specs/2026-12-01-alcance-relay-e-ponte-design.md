# Alcance: o relay da Cloudflare de cada um e a ponte de um amigo — desenho

**Data:** 2026-12-01 · **Ramo de integração:** `feat/voz-e-diagnostico` (ou um ramo próprio a partir dele)

## Por que

A promessa do SEELE gratuito é ligar, falar e compartilhar a tela de máquina para máquina, sem servidor no meio e sem custo para o dono do projeto. Hoje a escada (rede local, IPv6, porta no roteador, furo de NAT pelo ponto de encontro — ADR 0022, 0063) não tem saída quando as duas redes não deixam o caminho direto abrir (NAT simétrico/CGNAT dos dois lados, rede que só sai por proxy). O dono não quer uma ferramenta que «funciona às vezes»: «vamos testar» tem de funcionar.

O dono decidiu, em 26/10/2026, «sem relay» (ADR 0063). Nesta conversa ele refez a decisão com uma regra de custo: **no nível gratuito, nenhum tráfego passa por máquina paga pelo dono do projeto; quem oferece o caminho arca com ele.** Daí as duas saídas novas.

## Decisões do dono (01/12/2026)

1. **A escada ganha dois degraus no topo, nesta ordem:** caminho direto (a escada de hoje) → **relay TURN da Cloudflare, na conta do próprio usuário**, quando ele configurou → **ponte de um amigo**.
2. **Relay da Cloudflare (a «instância gratuita»):** cada pessoa conecta a **própria** conta Cloudflare (1.000 GB/mês grátis dela). **A chave da API fica no app dela**, nunca numa plataforma. Um aceite explica o que é e o que não é; **o SEELE impõe o teto mensal que a pessoa escolher** (não há confirmação de teto rígido de gasto na Cloudflare).
3. **Ponte de amigo:** o app de um amigo que **ligou a opção** «deixar meus amigos usarem meu PC como ponte» repassa a ligação, com teto de uso, **nunca em rede móvel/medida**, e a ponte de **menor atraso** tem preferência. A ponte é amiga **de quem liga**; **o outro lado autoriza na hora** («A ligação vai passar pelo PC da Maria, amiga do Alexandre. Aceitar?»). O protocolo nasce pronto para, no futuro, abrir a ponte a desconhecidos (opção iii), que **não** entra agora.
4. **Abordagem (A): tudo é TURN.** O app ganha um **cliente TURN** no enlace, e o app do amigo que serve de ponte roda um **servidor TURN embutido**. Cloudflare e amigo são, para o resto do código, «um relay com credencial».
5. **Descoberta (a): perguntar na hora.** Quando o caminho direto (e a Cloudflare, se houver) não abre, o app de quem liga procura, entre os seus AMIGOS que são ponte, quem pode repassar **agora**. Nada de presença publicada: o ponto de encontro não passa a saber quem é amigo de quem nem quem está online.
6. **Servidores (ii):** a ponte também vale para entrar num servidor hospedado em casa, com uma opção de quem hospeda, **«aceitar entradas por ponte de amigos», ligada por padrão**, e a entrada marcada na lista de pessoas («entrou pela ponte da Maria»). Sem aceite a cada entrada.
7. **O aceite viaja pelo ponto de encontro, cifrado (revisão, 1-a):** a pergunta «vai passar pelo PC da Maria, amiga do Alexandre» vai cifrada para a chave do código de quem recebe, **antes** de qualquer candidato da ponte; o ponto só fica sabendo que há uma ponte. Exige um ponto de encontro novo: a ponte na ligação pessoal e o relay de quem hospeda ficam **prontos no código e passam a funcionar quando o dono fizer o deploy**. A ponte não vê o IP de quem recebe antes do aceite.
8. **Só os amigos que já disseram «sou ponte» são procurados (revisão, 2-b):** numa conversa entre amigos, os apps trocam pelo canal cifrado se cada um é ponte, e a agenda guarda essa lembrança local. No aperto, o app procura só esses — nunca a lista inteira —, e o ponto não aprende a lista de amigos. Preço aceito: um amigo só vira ponte depois de ter conversado pelo menos uma vez com a opção ligada.
9. **O relay de quem liga entra por uma segunda chamada (decidido pelo coordenador, a conferir):** se o direto não abriu no prazo, quem liga com chave aloca o relay e **chama de novo** com o candidato `relay` (o `CHAMA` já reserva lugar para um candidato de TURN, e o ponto de hoje repassa: é como o «chama de novo» do IPv6). Funciona com o ponto atual; a Cloudflare só vê as ligações que precisaram dela.
10. **O teto é por app (decidido pelo coordenador, a conferir):** o SEELE conta o que os relays que **ele** alocou passaram; o aviso diz «a mesma chave em outro PC não soma». Ler o uso real da conta (segundo token de Analytics) fica de fora.

## Objetivos

- Quem não tinha caminho entre duas casas passa a ter: pelo relay da própria Cloudflare, ou por um amigo.
- A conversa continua **cifrada de ponta a ponta** (DTLS com a impressão fixada / a assinatura da sala, ADR 0003, 0063, 0068): nem a Cloudflare nem o amigo ouvem, leem ou alteram.
- O custo nunca cai no dono do projeto, e o usuário nunca é surpreendido por uma conta da Cloudflare.
- O registro de chamada (desenho de voz e diagnóstico) diz por qual caminho a ligação foi: direto, relay da Cloudflare ou ponte de quem.

## Não-objetivos

- A página do navegador (entra na entrega seguinte: o motor de WebRTC dela já fala TURN).
- Ponte de desconhecidos (iii), presença/«online» na lista de amigos, contas na plataforma (frente própria, depois).
- Relay pago pelo projeto. TURN de terceiros além da conta do próprio usuário.

## Anti-objetivos (falha mesmo funcionando)

- Uma ponte ou relay que consiga ler o conteúdo.
- A ponte virar **relay aberto**: repassar para qualquer destino, servir a quem não é amigo, amplificar tráfego (devolver mais do que recebe) ou ser usada para outra coisa que não uma ligação SEELE autorizada — o IP do amigo apareceria em denúncia de abuso.
- O IP de alguém exposto a um desconhecido (a ponte é sempre amiga de quem liga, e o outro lado aceita).
- Custo para o dono do projeto; conta-surpresa para o usuário.
- Piorar o caminho que já funciona: ligação que abre direto não pode ficar mais lenta nem passar a depender de relay.

## O que existe

- **`str0m` não implementa cliente TURN** (README, «NIC enumeration and TURN»): o agente ICE aceita candidatos de qualquer tipo, inclusive `relay`, mas obter o endereço no relay (Allocate, Refresh, permissões, ChannelBind/Send) é de quem usa. O `seele-enlace` já faz a coleta de host e o STUN no ponto de encontro.
- **O soquete UDP do enlace separa pelo primeiro byte** (RFC 7983, `seele-enlace/src/ponta.rs`): STUN 0–3, DTLS 20–63, RTP/RTCP 128–191, o resto é texto do ENC/3. O ChannelData do TURN (64–79) hoje cairia no «resto».
- **O anfitrião é ICE completo e controlado; quem liga sintetiza a descrição remota a partir do convite, sem SDP** (ADR 0063). Os candidatos de quem liga viajam no `CHAMA` do ENC/3, e o anfitrião responde `ATENDE` (com a segunda linha `DTLS …`, ADR 0068/0069). Um ponto de encontro antigo recusa campos a mais na linha — o truque de compatibilidade foi a **segunda linha**.
- **A sala pessoal registra o código no ponto de encontro** quando está «recebendo ligações» (`MORO2/MORO3`, ADR 0060/0062): um amigo com o app aberto é alcançável pelo código.
- **AMIGOS** (`crates/seele-core/src/agenda.rs`, `boot-amigos` em `index.html`): lista local de códigos guardados por botão explícito, «sem online nem presença».
- **A escada do anfitrião** (`crates/seele-server/src/alcance/`: `porta.rs` UPnP, `pcp.rs`, `interfaces.rs`, `encontro.rs`) sabe se esta máquina tem porta aberta no roteador, IPv6 global ou IP público.
- **Registro de chamada e aviso de qualidade** (entrega de 01/12): o registro grava o caminho (`rede_local | ipv6 | endereco_publico | furo_pelo_ponto`, família, tipo do candidato); o aviso tem frases por lado.

## Desenho

### 1. Cliente TURN no enlace (o pedaço maior)

- Implementa, sobre UDP, o subconjunto de TURN (RFC 8656) que uma ligação precisa: **Allocate** com credencial de longo prazo (usuário/senha que expiram), **Refresh** antes do vencimento, **CreatePermission** só para o par da ligação, e o repasse por **ChannelBind/ChannelData** (com Send/Data indication como recuo). O candidato `relay` resultante entra no `str0m` como qualquer outro, e o ICE escolhe.
- A triagem do soquete passa a reconhecer o ChannelData (64–79) e as respostas STUN do servidor TURN, sem quebrar o ENC/3 nem a mídia.
- Tetos e portões do enlace valem para o tráfego vindo do relay (é entrada não confiável como qualquer outra).
- **O relay só entra quando o direto não abriu** num prazo curto (sugestão: 4–6 s, fechado por medida), e não em toda ligação: não atrasa o caminho que funciona e não conta à Cloudflare (nem ao amigo) o IP de quem nunca precisou deles.

### 2. O relay da Cloudflare de cada um

- **Configuração** (Configurações › Rede): a pessoa cola o **ID da chave TURN** e o **token da API** da conta Cloudflare dela, lê o aceite e define o **teto mensal em GB** (padrão sugerido: bem abaixo de 1.000, ex. 500). A chave fica no armazenamento do app (com a mesma proteção dos outros segredos locais), nunca sai da máquina a não ser para a API da Cloudflare.
- **O aceite diz a verdade** (texto base, ajustável pelo UX):
  > Quando a ligação direta não abre, ela passa pelo relay da Cloudflare, na **sua** conta. A conversa vai criptografada: a Cloudflare não ouve, não lê e não guarda o conteúdo. Ela vê os endereços IP, o horário e o volume, segundo a política de privacidade dela. O uso conta na sua cota grátis de 1.000 GB por mês. Acima dela, a Cloudflare cobra **você**, e o SEELE para de usar o relay quando chegar no limite que você definir.
- **Quem usa a chave:** qualquer lado que a tenha. **Quem liga** com chave aloca o próprio relay depois do prazo e manda o candidato `relay` num **segundo `CHAMA`** (decisão 9; sem deploy). **Quem hospeda** (depende do ponto novo, decisão 7) (sala pessoal ou HOSPEDAR AQUI) com chave aloca o próprio relay e anuncia o candidato no `ATENDE`: é assim que «quem hospeda emite para quem entra nos servidores dele» — o convidado sem caminho chega pelo relay do anfitrião, e quem paga é o anfitrião.
- **O teto é do SEELE:** o app conta os bytes que passaram pelos relays que ele alocou no mês (o cliente TURN vê tudo o que manda e recebe por eles) e **para de alocar** ao chegar no teto; a tela de configuração mostra o uso do mês. Ao bater o teto, a ligação que precisaria do relay diz isso numa frase, e a escada segue para a ponte.
- **Credenciais curtas:** pedidas à API da Cloudflare na hora de usar, com validade curta (o necessário para a ligação), nunca guardadas.

### 3. A ponte de um amigo

- **A opção** (Configurações › Rede): «Deixar meus amigos usarem este PC como ponte», **desligada por padrão**, com teto mensal em GB e a explicação: o amigo repassa pacotes cifrados, não ouve nada, e vê os IPs das duas pontas.
- **Quem pode ser ponte agora:** o app aberto e «recebendo ligações», com a opção ligada, abaixo do teto, **com caminho alcançável de fora** (porta aberta no roteador, IPv6 global ou IP público — a escada do anfitrião já sabe), e **fora de rede móvel/medida** (melhor esforço por plataforma: conexão medida no Windows, interface «cara»/modo de pouco uso de dados no macOS; na dúvida, não serve).
- **O servidor TURN embutido:** sobe só quando alguém pede e a ponte pode servir; **só repassa entre os dois endereços autorizados naquela credencial**, com credencial curta emitida pela própria ponte para aquela ligação, por definição 1:1 (nunca devolve mais do que recebe), com o teto de banda e de alocações simultâneas. Usar um crate de servidor TURN mantido e com licença permissiva compatível com a licença dupla do projeto (AGPL + comercial) e com o `deny.toml`, ou um servidor mínimo próprio se nenhum servir — decisão de quem constrói, registrada em ADR.
- **Quem é ponte, lembrado localmente (decisão 8):** toda conversa entre dois amigos (ligação pessoal ou o mesmo servidor) troca, pelo canal cifrado, «sou ponte: sim/não»; a agenda guarda o último valor e quando foi dito. Desligar a opção é dito na próxima conversa.
- **Descoberta, «perguntar na hora»:** quando o direto (e a Cloudflare) não abriu, o app de quem liga, **em paralelo**, para cada AMIGO **lembrado como ponte**:
  1. acha a sala do amigo pelo código no ponto de encontro (como uma ligação acha hoje);
  2. **conecta direto à sala do amigo** — a ponte, por definição, é alcançável — e confere a identidade pela chave do código, como uma ligação confere;
  3. pergunta, **por esse canal cifrado**, só «você pode servir agora?» — sem dizer o destino. A ponte só atende se **quem pede está na lista de AMIGOS dela**, e responde com o endereço do TURN embutido e a credencial curta, ou com «agora não» (sem opção, sem caminho, rede medida, no teto). Nada de clique na ponte.
  - **A credencial nunca passa pelo ponto de encontro.** O ponto só vê o que já vê numa ligação (a busca pelo código).
  - Entre as pontes que aceitaram, vale a de **menor atraso** (o RTT da própria conexão à ponte).
- **Depois do aceite**, e só então, quem liga pede à ponte escolhida a credencial **para aquele destino** (os dois endereços autorizados), e o candidato da ponte segue para quem recebe.
- **O aceite do outro lado, na ligação pessoal (decisão 7, pelo ponto novo, cifrado para a chave do código de quem recebe):** quem recebe vê, antes de o caminho pela ponte ser testado, «A ligação vai passar pelo PC de **Maria**, amiga de **Alexandre**. Ela não ouve a conversa, mas vê o seu IP. Aceitar?» [Aceitar] [Recusar]. Recusou: a ligação diz que não há caminho. O nome da ponte é o que quem liga diz (informativo); a segurança da conversa não depende dele.
- **Em servidores (ii):** quem hospeda tem «Aceitar entradas por ponte de amigos» (ligada por padrão, em Configurações do servidor/hospedagem). Ligada, a entrada pela ponte não pede aceite; desligada, o servidor recusa a entrada que declara vir por ponte com uma frase clara. A lista de pessoas marca quem «entrou pela ponte de Maria».
- **O fio pode mudar**, versionado: o pedido de credencial à ponte, a declaração de «entro por ponte» e o candidato `relay` no `CHAMA`/`ATENDE`. Pares antigos continuam com a escada de hoje; um ponto de encontro antigo não pode quebrar ligações que já funcionam (o mesmo cuidado da segunda linha do `ATENDE`). **Qualquer mudança que exija reimplantar o ponto de encontro de produção é feita no código e parada antes do deploy**: o deploy é do dono.

### 4. O que a pessoa vê

- No registro de chamada: o caminho ganha `relay_cloudflare` e `ponte` (com o nome do amigo), e o tipo de candidato `relay`.
- Na ligação: o estado diz, quando for o caso, «pela ponte de Maria» ou «pelo seu relay».
- Uma ligação que não abriu diz o porquê e o próximo passo, sem jargão: sem caminho direto, sem relay configurado ou no teto, nenhum amigo-ponte disponível agora.

### 5. IPv6 entre duas casas (medida, não código)

Um roteiro curto em `docs/` para o dono e um amigo: cada um anota a rede (IPv6 sim/não), faz a ligação, e os dois mandam o COPIAR DIAGNÓSTICO; o registro já grava família e caminho. O resultado entra como medida (`docs/medidas/`) e decide se o IPv6 merece mais trabalho.

### 6. ADR

Um ADR novo emenda o 0022 e o 0063: o relay deixa de estar fora da linha 2 **quando é do próprio usuário** (Cloudflare na conta dele) **ou de um amigo** (a ponte), com a regra de custo do dono, as proteções contra relay aberto e o que cada terceiro vê.

## Abordagens consideradas

- **(A) Tudo é TURN** — escolhida: um mecanismo no cliente, dois provedores (Cloudflare e o TURN embutido do amigo); o navegador ganha os dois na entrega seguinte sem invenção.
- **(B) Cloudflare por TURN e a ponte por um repasse próprio** — recusada: dois mecanismos para manter e defender, e a página não usaria a ponte.
- **Descoberta por presença publicada** — recusada: o ponto de encontro passaria a guardar quem é amigo de quem e quem está online (ADR 0022 evitou esse metadado).
- **Ponte de qualquer usuário (iii)** — adiada: IP para desconhecidos, Sybil, anti-abuso e LGPD fazem dela um projeto à parte; o protocolo nasce pronto para ela.
- **Relay pago pelo projeto / Cloudflare na conta do dono** — recusada: o custo cresce com os usuários e cai no dono.

## O que fica para quem constrói

O formato das mensagens novas; o crate (ou servidor mínimo) do TURN embutido; o prazo do «direto não abriu» e da corrida das pontes (por medida); a detecção de rede medida por plataforma; os textos finais (UX) dentro do sentido acima; onde exatamente ficam as opções nas Configurações; como o teto conta e zera no mês.
