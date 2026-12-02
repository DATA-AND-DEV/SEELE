# 0072 — O repasse é um servidor TURN mínimo, próprio

Status: **proposto** · parte P2 do plano
`docs/superpowers/plans/2026-12-01-alcance-e-conta.md`, desenho
`docs/superpowers/specs/2026-12-01-alcance-relay-e-ponte-design.md` (§3, «O
servidor TURN embutido»)
Data: 2026-12-01

## Contexto

Na ponte de um amigo, o app do amigo roda um servidor TURN embutido (decisão 4
do desenho: «tudo é TURN»). O desenho deixou para quem constrói escolher entre
um crate de servidor TURN mantido, de licença permitida, e um servidor mínimo
próprio, e pôs entre os anti-objetivos a ponte virar **relay aberto**:
repassar para qualquer destino, amplificar tráfego, servir a quem não foi
autorizado. É o IP do amigo que apareceria numa denúncia de abuso.

Então o servidor precisa, além do RFC 8656: uma credencial que vale para **um
par de endereços** e não para um usuário; só repassar entre os dois; um para um;
tetos de banda, de alocações e de bytes no mês, com o contador nas mãos de quem
embute; silêncio para quem não está num par; subir e descer sob demanda dentro
do app.

## Os crates olhados

- **`turn`** (webrtc-rs, MIT/Apache-2.0, 0.17): servidor e cliente TURN
  genéricos, assíncronos. A autorização é por usuário (um `AuthHandler` devolve
  a chave); prender a credencial a um par, recusar destino fora dele, contar o
  mês e não responder a estranhos exigiria embrulhar ou bifurcar o laço do
  servidor — justamente a parte que importa.
- **`turn-server`** (mycrl, MIT, 4.1): um serviço completo, com API gRPC,
  Prometheus e TLS no padrão. É um processo para implantar, não uma biblioteca
  para embutir com regras próprias.
- **`turn-rs`** (mycrl, GPL-2.0-or-later): fora da lista do `deny.toml`.

## Decisão

**Um servidor mínimo próprio, no crate `seele-repasse`**, folha no grafo (sem
crate nenhum da casa: fala o TURN público, não o fio do SEELE).

- **O que fala:** TURN sobre UDP — Allocate (credencial de longo prazo,
  MESSAGE-INTEGRITY HMAC-SHA1 com a chave MD5, que é o que todo cliente fala,
  o navegador inclusive), Refresh, CreatePermission, ChannelBind/ChannelData e
  Send/Data indication. FINGERPRINT em toda resposta. Nada de TCP, TLS, DTLS,
  EVEN-PORT, RESERVATION-TOKEN nem repasse entre famílias (o endereço repassado
  é da família da porta de escuta). Binding não é respondido: o repasse não é
  um servidor STUN aberto.
- **Credencial por par:** `Alca::emitir([a, b], validade) -> (usuario, senha)`.
  Usuário e senha derivam de um segredo sorteado na subida (HMAC), em
  hexadecimal. Um dos dois lados aloca (qualquer um); o outro é o **único**
  destino. Um endereço casa pelo IP e pela porta, e **porta zero quer dizer
  qualquer porta daquele IP** — o lado atrás de NAT simétrico chega por uma
  porta que ninguém conhece de antemão. **Uma alocação viva por credencial.**
  Vencida a credencial, não aloca nem renova.
- **Sem amplificação:** quem não é lado de nenhuma credencial viva não recebe
  nenhum byte, nem com a senha certa. O desafio (401/438, maior que o pedido)
  vai só aos lados de um par, até 5 por segundo por IP. A NONCE prende o
  endereço de quem pediu e a hora (HMAC do segredo), e vale 10 minutos. No
  repasse, cada datagrama que entra produz no máximo um que sai, com a mesma
  carga.
- **Destino fora do par:** CreatePermission e ChannelBind respondem 403; Send e
  ChannelData para fora são descartados; dado que chega ao endereço repassado
  de fora do par, ou sem permissão, é descartado.
- **Tetos:** alocações simultâneas (508 no teto); banda em bytes por segundo,
  somando entrada e saída de todas as alocações, com um segundo de rajada (o
  excesso é descartado); bytes no mês, entrada e saída de cada pacote
  repassado — no teto, nada passa e nada aloca (508). O contador começa de
  `Config::usado_no_mes` e volta em `Alca::uso()` e no `Alca::encerrar()`;
  guardar e virar o mês é de quem embute. Credencial já com alocação: 486.
- **Portas:** cada alocação tem endereço repassado próprio (o RFC identifica a
  alocação por ele). `Config::portas` dá a faixa, para quem abre o roteador por
  UPnP; com IPv6 global ou IP público, o sistema escolhe.
- **Execução:** sem tokio. Uma linha bloqueante para a porta de escuta e uma
  por alocação, acordando a cada 100 ms para ver se é hora de parar, como o
  `seele-encontro`. O teto padrão é de 4 alocações. `Alca::encerrar()` (ou
  soltar a `Alca`) para tudo e fecha as portas antes de voltar.
- **Dependências:** `hmac` 0.12 e `sha1` 0.10 (já na árvore, pelo STUN do
  `str0m`), `crc32fast` e `getrandom` 0.4 (já na árvore), e **`md-5` 0.10, a
  única nova** — RustCrypto, Rust puro, MIT OR Apache-2.0 — para a chave da
  credencial de longo prazo, que o RFC 8489 fixa em MD5.

## Consequências

- O código que decide se o IP do amigo repassa alguma coisa é pequeno e todo
  nosso, e cada regra acima tem teste (`crates/seele-repasse/tests/repasse.rs`),
  com um cliente TURN de teste escrito à parte do codec do crate. O codec é
  conferido contra o vetor de resposta do RFC 5769 e contra um pedido
  autenticado montado por outra implementação.
- **O risco é a interoperabilidade**: nenhum cliente TURN de terceiros rodou
  contra ele ainda. A prova é a ligação de ponta a ponta do cliente TURN do
  enlace (parte P1) pelo repasse, na integração; e, na entrega da página, o
  motor de WebRTC do navegador.
- Quem embute (a parte P5) decide os dois endereços do par — o de quem liga, como
  a ponte o vê, e o IP do destino, provavelmente com porta zero —, a validade
  (a alocação não renova depois dela, então a validade cobre a ligação inteira),
  a faixa de portas no roteador e o contador do mês.
- Se um dia o repasse precisar de TCP/TLS (rede que só sai pela 443), é outro
  ADR: este é só UDP.
