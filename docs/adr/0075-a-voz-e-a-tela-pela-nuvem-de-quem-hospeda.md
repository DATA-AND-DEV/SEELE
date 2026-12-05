# 0075 — A voz e a tela pela nuvem de quem hospeda

Status: **proposto** · partes N5 (o servidor), N6 (o app), N7 (a página) e N11
(a vez de oferecer) do
plano `docs/superpowers/plans/2026-12-02-voz-e-tela-pela-nuvem.md`, desenho
`docs/superpowers/specs/2026-12-02-tela-pela-nuvem-design.md`, prova
`docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`
Data: 2026-12-02
**Emenda:** [0067](0067-a-tela-por-rtp.md) (quem distribui a tela deixa de ser
só o PC de quem hospeda). **Depende de:** [0058](0058-o-fio-cresce-por-pares.md)
(o fio 15 dito só entre pares 15) e [0074](0074-o-relay-de-quem-usa-e-a-ponte-de-um-amigo.md)
(o teto único da Cloudflare de quem hospeda).

## Contexto

Hoje o PC de quem hospeda distribui a voz e a tela: uma cópia por pessoa que
ouve ou assiste. Para um grupo de dez com uma tela de jogo, são dezenas de
Mbit/s de subida de casa, e é aí que a tela pixeliza e trava. O dono quer a
qualidade do Discord, de graça para quem usa, sem custo para o projeto, e com
a privacidade na mão de quem usa.

A prova (N1, rodadas 1 e 2) mostrou que uma voz Opus e uma tela H.264
**cifradas quadro a quadro** passam pelo SFU do Cloudflare Realtime, com +65 ms
na tela e +20 ms na voz, e que a 3% de perda a tela pela nuvem trava no máximo
o que trava hoje **se** o pedido de quadro-chave for pelo canal de controle e o
vídeo sair com ritmo.

## Decisão

Num servidor cujo anfitrião configurou o SFU da própria Cloudflare (a
credencial, o aceite e um teto abaixo de 90%), a voz, a tela e a câmera dos
membros que sabem saem pela nuvem, cifradas com a chave do grupo, e voltam ao
PC de quem hospeda quando a cota acaba ou a Cloudflare falha.

- **O segredo fica em quem hospeda.** O servidor fala com a API HTTPS do SFU em
  nome de cada membro (`seele_nuvem::api::ClienteDoSfu`); os membros recebem só
  as descrições de sessão da conexão deles.
- **A Cloudflare não lê nada.** Cada quadro sai cifrado de quem transmite
  (`seele_proto::cifra_de_midia`), com a chave da época que o servidor entrega
  pelo canal de controle, que é DTLS com quem hospeda.
- **Quem hospeda pode ver**, como hoje (decisão 5 do dono): tem a chave.
- **Ninguém fica sem imagem nem sem voz:** o membro antigo, a página sem
  `RTCRtpScriptTransform`, a cota no fim e a Cloudflare fora caem no caminho de
  hoje.

## O servidor (N5)

O módulo é `seele_server::nuvem`. Ele tem três peças, cada uma testável
sozinha:

- `nuvem::chave` — o chaveiro do grupo: a chave da época atual, a troca, e os
  remetentes das faixas.
- `nuvem::conducao` — a regra inteira, pura, sem rede e sem relógio: quem
  publica o quê, quem assina o quê, quando trocar a chave, quando desligar. Ela
  recebe eventos (da sessão, das respostas da API, do tique) e devolve efeitos
  (mensagens a mandar, chamadas à API).
- `nuvem` (o ator) — uma tarefa por servidor, como a sala de voz (sem
  `Mutex`): executa os efeitos com o `ClienteDoSfu`, uma chamada por vez **por
  sessão do SFU** (a Cloudflare recusa uma renegociação no meio de outra), e
  conta o uso no arquivo da nuvem, que relê a cada 30 s (o teto e a
  credencial podem mudar com o servidor de pé). A API é testada a cada 30 s
  com a nuvem ligada: uma Cloudflare que some sem nenhuma chamada em curso
  também desliga a nuvem.
- **Silenciar por cargo** fecha as assinaturas da voz da pessoa em todos (a
  faixa dela continua publicada, sem ninguém assinando), e devolve quando ela
  volta a poder falar; **tirar do canal** é a mesma conta (a sala mudou);
  **expulsar** acaba a conexão: as faixas dela são fechadas na sessão dela e
  nas de quem a assinava, e a época troca.

### O contrato com os membros (o fio 15)

Tudo só entre pares 15. A ordem é a que o servidor espera; o que chegar fora
dela é ignorado sem derrubar a sessão (registrado).

1. **Entrar.** O membro que sabe usar a nuvem manda `NuvemPossivel` uma vez,
   depois da entrada. Se a nuvem vale, o servidor responde `ChaveDoGrupo` (a
   época atual) e `NuvemLigada`. Se não vale, nada: o membro segue pelo
   caminho de hoje. Se a nuvem passar a valer depois (o mês virou, o teto
   subiu), o servidor manda as duas mensagens então.
2. **Abrir.** `NuvemAbrir { oferta }` → `sessions/new` → `NuvemAberta {
   resposta }`. Uma sessão do SFU por conexão. Um segundo `NuvemAbrir` da
   mesma conexão troca a sessão: as faixas da velha são fechadas e as
   assinaturas refeitas na nova.
3. **Publicar.** Primeiro a vez: `NuvemQueroPublicar` (sem SDP) →
   `NuvemSuaVez` (ver «a vez», abaixo). Só então `NuvemPublicar { oferta,
   faixas }` → `tracks/new` com nomes
   aleatórios → `NuvemPublicada { resposta, remetentes }`. Publicar não depende
   de permissão: quem decide o que chega a quem é a assinatura (abaixo). Cada
   faixa ganha um remetente que **nunca se repete enquanto o servidor estiver
   de pé**, nem numa época nova: uma faixa já publicada continua com o seu
   remetente depois da troca de chave (só o contador recomeça, sob a chave
   nova), e por isso o servidor não recomeça a numeração na troca.
4. **Assinar.** Quem assina é o servidor, nunca o membro:
   - **a voz:** cada membro pela nuvem assina a `Voz` de cada outro membro
     pela nuvem **na mesma sala de voz**, enquanto quem fala pode falar
     (`Permission::Speak`, relida a cada mudança de cargos);
   - **a tela, a câmera e o som da tela:** quem pediu `WatchScreen` de uma
     transmissão assina as faixas `Tela`, `Camera` e `SomDaTela` de quem
     transmite. **Pela nuvem, assistir é sempre pedido**: a sala não empurra
     a única transmissão para todo mundo.

   O servidor manda `NuvemAssinar { oferta, faixas }` e espera
   `NuvemResposta { resposta }` (levada a `renegotiate`). **Uma de cada vez
   por membro:** o que mais houver para assinar espera a resposta e sai junto
   na assinatura seguinte.
   **A vez de oferecer** (N11, decisão do coordenador de 02/12/2026): a
   colisão saiu do protocolo em vez de ser tratada. Até a N10, um
   `NuvemPublicar` que cruzava com um `NuvemAssinar` era nulo e o membro, o
   «par educado», desfazia a oferta dele e respondia à do servidor; na
   Cloudflare real isso falha nos dois motores: depois do rollback, o
   `setRemoteDescription` da oferta da Cloudflare dá `RTP extension ID
   reassignment not supported (collision on active MID 1, old_uri=
   ssrc-audio-level, new_uri=transport-wide-cc)` — a Cloudflare reusa o
   `mid` desfeito com outro mapa de extensões, e o navegador ainda o
   considera ativo (o `SfuDeTeste`, com o mapa do `str0m`, não reproduz).
   Agora:
   - o membro com faixa nova manda `ClientMessage::NuvemQueroPublicar`
     (sem SDP) e **não cria oferta** até `ServerMessage::NuvemSuaVez`;
   - o servidor dá a vez só quando aquele membro não tem nada em aberto
     (nenhuma chamada em voo, nenhum `NuvemAssinar` sem resposta), e com a
     vez dada **não manda `NuvemAssinar` a ele** até a `NuvemPublicada` (um
     erro da API desliga a nuvem); a vez vem antes de fechar e de assinar
     o que estiver devido, porque é a publicação dele que os outros
     esperam;
   - um `NuvemPublicar` sem vez é recusado (registrado), e a vez vence em
     `PRAZO_DA_VEZ` (5 s, conferido no tique) para um membro que sumiu não
     travar as assinaturas dele;
   - as duas mensagens entram no fim das listas do 15, ainda não
     publicado (exemplares em `fio_2_0` e sementes do fuzz).
   Nunca há duas ofertas cruzadas, e ninguém faz rollback. O par educado
   fica **só como defesa** para a vez que venceu antes de a oferta sair (o
   servidor recusou o `NuvemPublicar` e mandou um `NuvemAssinar`): o membro
   desfaz, responde e pede a vez de novo. No `str0m` isso é seguro; no
   navegador é o caso que falha na Cloudflare, e só acontece com uma página
   que levou mais de 5 s entre a vez e a oferta.
   **Só o que já tem pacotes:** a Cloudflare prende a sessão inteira de quem
   assina uma faixa ainda sem pacotes (achados 3 e 4 da prova). Antes de
   assinar para um membro, o servidor **sonda** a faixa numa sessão
   descartável do SFU e repete a cada segundo até ela passar; quem pede para
   assistir cedo demais não perde a voz.
5. **Fechar.** `NuvemFechou { mids }` diz a um membro que faixas da sessão
   dele foram fechadas: quem ele ouvia saiu da sala, foi silenciado ou saiu do
   servidor; quem ele assistia parou de transmitir; ou ele mesmo foi silenciado
   (então são os `mid` das faixas que ele publicava).
6. **A chave.** `ChaveDoGrupo` sai para todo membro pela nuvem quando a época
   troca: **quando sai do servidor alguém que tinha a chave** (a conexão
   acabou, expulso, banido) e **a cada hora**. Quem entra recebe a atual, e
   nunca as antigas. Quem nunca disse `NuvemPossivel` nunca recebe chave.
   **Quem publica troca de chave ao recebê-la, mantendo o remetente**
   (`Cifrador::novo(chave_nova, remetente)`), sem republicar: como o servidor
   nunca repete um remetente, o nonce não se repete. O servidor manda a chave
   nova a todos no mesmo instante, e o `Decifrador` aceita a atual e a
   anterior.
7. **O uso.** `NuvemRecebido { bytes }` a cada 30 s. O servidor soma ao mês o
   maior entre o que estimou (as faixas que assinou × o tempo, a uma taxa
   nominal por tipo) e o que os membros relataram, no mesmo arquivo do teto do
   relay (`seele_nuvem::credencial::ArquivoDaNuvem::uso_sfu`).
8. **A volta.** `NuvemDesligada { motivo }` para todo membro pela nuvem quando
   o uso chega a 90% do teto (`Cota`), quando a API falha (`Falha`) ou quando
   quem hospeda desliga (`Desligada`). O servidor esquece as sessões do SFU
   (tenta fechá-las). **O membro** fecha a segunda conexão, volta a mandar a
   voz por quem hospeda, manda de novo `WatchScreen` de cada transmissão que
   assistia, e volta a mandar a tela que transmitia pelo caminho de hoje.

### A voz calada

A Cloudflare só assina uma faixa que já tem pacotes (achado 3 da prova). Com o
portão da voz fechado, o app e a página mandam um quadro Opus mínimo (só o
TOC, 1 byte antes da cifra) a cada 200 ms (`INTERVALO_DA_VOZ_CALADA_MS`);
quem ouve ignora, para «quem fala» e para o nível, uma carga decifrada de até
2 bytes (decisão do coordenador, 02/12/2026). **Ela gastou um número de
sequência do RTP**, e quem a ignora desconta esse número da voz que vem depois
(o app, a página e a ponte): uma lacuna de sequência é perda (M1.9), e sem o
desconto cada pausa de quem fala ia ao relato de recepção como a internet ruim
de quem ouvia (relato de 05/12/2026). Eram 400 ms, o intervalo do DTX;
caiu para 200 ms porque com o limiar de queda de 800 ms (abaixo) um único
pacote perdido já fazia uma queda falsa, e a 200 ms são precisos quatro
seguidos (~1 em um milhão a 3% de perda).

### Assistir e pedir quadro-chave

- **A abertura que chega antes da sessão** (achado B da medida na
  Cloudflare real, N11): o app que transmite logo que a nuvem liga
  (`Aviso::PelaNuvem(true)`) manda o `TelaPorMidia` com a sessão do SFU dele
  ainda abrindo. Para a sessão, ele está na nuvem desde o `NuvemLigada`
  (`Conducao::na_nuvem` não exige mais a sessão aberta), e a condução guarda
  a abertura até a sessão abrir, quando ela vale como qualquer outra (vai a
  quem assina a tela dele); se a pessoa parar de transmitir antes, é
  esquecida. Antes disso, quem assinava a tela decifrava os quadros e nunca
  a abria.

- `WatchScreen` de um membro pela nuvem, de uma transmissão de alguém pela
  nuvem, **não abre o cano de quem hospeda** (e fecha o que a sala tivesse
  aberto sozinha): vira assinatura. Nos outros casos, o caminho de hoje.
- **E a sala não o abre sozinha depois** (N14; achado da N12, Chromium, 3 de
  10): a sala liga todo mundo à transmissão única a cada geração que abre, e
  o `WatchScreen` pela nuvem podia chegar antes de o fluxo de quem transmite
  abrir na sala. O fechamento não achava o que fechar, a abertura ligava a
  página, e ela ganhava um cano de quem hospeda (uma cópia na subida, e um
  `ScreenOpened` por outro caminho) até o pedido seguinte, cujo fim apagava o
  palco da nuvem. A sessão diz à sala que a pessoa assiste aquela tela pela
  nuvem (`VoiceRoomCommand::TelaPelaNuvem`), e uma geração que **vem da
  nuvem** (a entrada que a ponte alimenta; `TelaAbriu::da_nuvem`) não a liga.
  Uma geração pelo caminho de hoje (quem transmite caiu da nuvem) liga todos,
  como antes, e é por ela que quem assistia continua vendo; um `WatchScreen`
  pelo caminho de hoje desfaz a marca.
- **A abertura da tela** (os onze bytes do `ScreenHeader`) vai sem mensagem
  nova: quem transmite pela nuvem manda `ClientMessage::TelaPorMidia {
  abertura }` a cada geração, **sem precisar de `MidiaLigada`** (a página não
  tem mídia com quem hospeda), e o servidor não abre a entrada RTP; a quem
  assiste pela nuvem ele manda `ServerMessage::TelaPorMidia { faixa: 0,
  abertura }` logo depois do `NuvemAssinar` que traz a faixa `Tela` ou
  `Camera` daquela pessoa, e de novo a cada geração. Nunca
  `FimDaTelaPorMidia` nem quadros pelo cano: o fim é o `NuvemFechou` e o
  `ScreenShareStopped` de hoje. O cliente liga a abertura à faixa da mesma
  pessoa (`FaixaAssinada::pessoa`).
- **O pedido de quadro-chave continua pelo controle** (`RequestKeyFrame` →
  `KeyFrameRequested`, ADR 0067 §4), e não pelo PLI, que a Cloudflare filtra
  (só 24% chegaram na prova).

### A ponte dos membros antigos

Quem não disse `NuvemPossivel` (o 14, a página sem transformação) ou disse
`NuvemCaiu` é um **membro antigo**. Quando um deles está numa sala de voz ou
assiste uma tela de quem está na nuvem, quem hospeda entra na nuvem como mais
um membro, a sessão `PONTE` (sem pessoa; sai sem trocar a época), e assina o
que os antigos precisam: a voz de quem fala nas salas deles e as telas que
eles assistem. Decifra com a chave do grupo e entrega pelo caminho de hoje:

- a voz vai à sala de voz (`VoiceRoomCommand::VozDaPonte`) como datagrama de
  hoje, com o `ssrc` de quem fala, **só aos antigos** daquela sala; a voz
  calada (até 2 bytes) não vai, e a sequência desconta as caladas (acima);
- a tela vai à entrada da transmissão que a sessão de quem transmite abriu
  com o `TelaPorMidia` dela (`EntradaPorMidia::da_nuvem`), e dali à sala
  como qualquer transmissão (canal `u` ou mídia RTP de quem assiste); o
  quadro-chave que falta é pedido pelo controle.

A voz e a tela dos antigos chegam a quem está na nuvem pelo caminho de hoje,
que o app 15 continua ouvindo: a ponte não publica nada (ver «O que ficou de
fora»).

### A queda da nuvem de um membro (`NuvemCaiu`)

Decisão do coordenador de 02/12/2026, achado da N6. `ClientMessage::NuvemCaiu`
entra no fim da lista do cliente do 15 (ainda não publicado). O **membro**
nota a queda pelo silêncio — com a voz calada a cada 200 ms toda voz assinada
manda algo; nenhuma faixa assinada com pacote por 800 ms (havendo ao menos
uma), ou o ICE caído —, manda `NuvemCaiu` e volta sozinho ao caminho de hoje;
se assistia uma tela pela nuvem, manda `WatchScreen` de novo. O **servidor**
fecha o que ele tinha na nuvem (os outros recebem `NuvemFechou` da voz dele,
que agora vem pelo caminho de hoje), não troca a época (ele segue no grupo),
e o passa para a ponte. **Um membro sozinho nunca tira a nuvem dos outros:**
ela desliga para todos (`NuvemDesligada { Falha }`) só se pelo menos dois
membros distintos de uma sala mandarem `NuvemCaiu` em 5 s e eles forem
metade ou mais dela, ou se a API falhar.

O limiar do membro depende de quantas vozes ele assina (decisão do
coordenador, achado da N7): com duas ou mais, todas caladas por
`SILENCIO_QUE_E_QUEDA_MS` (800 ms) é queda; com uma só,
`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS` (1500 ms), as duas no `seele-proto`.
O motivo: ao aplicar a renegociação que assina uma tela, o WebKit para a
própria voz por ~1,0–1,1 s, e com uma voz só isso parecia queda. **A
conferir no Safari de verdade na onda 3.** Um `NuvemPossivel` de novo, ou a nuvem
religando, o devolve à nuvem.

O tique da condução é de 200 ms; a ressonda das faixas sem pacotes (duas
chamadas à API) continua a cada segundo. Medido no teste de ponta a ponta
(`quem_perde_a_nuvem_volta_a_ouvir_pela_ponte_em_menos_de_um_segundo`, SFU de
teste local): ~817 ms do último quadro pela nuvem ao primeiro pela ponte,
dos quais 800 ms são a detecção do membro. Com a Cloudflare de verdade, a
ponte que ainda não existe precisa abrir (ICE, DTLS e duas ou três chamadas
HTTPS), o que pode passar de 200 ms: se a medida real passar de 1 s, o
remédio é manter a ponte aberta (sem assinaturas) enquanto a nuvem estiver
ligada.

### A bancada

`cargo run -p seele-server --example servidor_da_bancada -- --nuvem-de-teste`
sobe o `SfuDeTeste` no mesmo processo, grava um arquivo da nuvem com a
credencial dele e o aceite, e hospeda com a nuvem apontada para ele. A primeira
linha da saída ganha `"nuvem": {"api": "http://127.0.0.1:<porta>/v1"}`; uma
linha `derrubar-nuvem` na entrada padrão derruba o SFU de teste.

### O `seeled` sem janela

`seeled --nuvem <arquivo>` lê a credencial do arquivo, no mesmo formato e com o
mesmo cuidado do app (`0o600`, o segredo nunca no registro). A hospedagem do
app passa o caminho do arquivo dela por `Hospedagem::iniciar_guardado`
(`OpcoesDoGuardado::nuvem`).

## O app (N6)

O orquestrador é `seele_core::nuvem::membro`: um ator por conexão
(`NuvemDoCliente`), que fala com o motor do enlace por uma fila
(`ParaOMotor`) e é abortado quando a conexão cai.

- **A negociação.** Com `NuvemLigada`, o membro abre a conexão com o SFU
  (`NuvemAbrir`, só o canal de dados) e publica a voz; a tela e a câmera são
  publicadas ao transmitir. Uma negociação por vez, e cada publicação pede a
  vez (`NuvemQueroPublicar`, estado `PedindoAVez`): a oferta só é criada com o
  `NuvemSuaVez`, e um `NuvemAssinar` que chega antes da vez é respondido na
  hora. Um `NuvemAssinar` com a oferta dele sem resposta (só se a vez venceu)
  é a defesa: desfaz (`RemetenteDaNuvem::responder_desfazendo`), responde e
  pede a vez de novo.
- **A voz** sai pela nuvem quando ela está ligada (`MediaChannel` ganha o ramo
  `VozDaNuvem`), cifrada com a chave do grupo (`ChaveDoGrupo`; uma época nova
  recria os cifradores), e a que desce entra na mesma cadeia dos datagramas.
  O `ssrc` e a sequência vêm da faixa; a sequência é ajustada pelas vozes
  caladas puladas, para a cadeia não ver perda onde houve silêncio.
- **Quem fala**, pela nuvem, é medido por quem ouve (o servidor não vê a voz):
  uma pessoa fala enquanto chega voz dela que não é a calada, com um rabo de
  250 ms (`RABO_DA_FALA`, o mesmo `SPEAKING_TAIL` do servidor). Vai ao retrato
  por `Aviso::FalandoPelaNuvem`.
- **A tela** que sai vai pela faixa da nuvem (H.264, só Constrained Baseline
  `42e01f`, packetization-mode 1, PT 108 e RTX 109, ritmo ≤ 9 Mbit/s); a que
  desce reaproveita o leitor da faixa da mídia RTP (`LeitorDaFaixa`), com a
  abertura que chega pelo `TelaPorMidia` do servidor. **O quadro-chave é
  pedido pelo controle** (`RequestKeyFrame`), nunca pelo PLI.
- **A queda.** Nenhuma voz assinada com pacote pelo limiar
  (`limiar_do_silencio`: 800 ms com duas vozes assinadas ou mais, 1500 ms com
  uma só, das constantes do `seele-proto`; conferido a cada 100 ms), ou o ICE
  caído: o membro manda `NuvemCaiu` e volta sozinho
  (reenvia os `WatchScreen` e a abertura da transmissão pelo caminho de
  hoje). Um `NuvemDesligada` faz a mesma volta, sem o `NuvemCaiu`.
- **A reconexão** abre uma sessão nova com o SFU: o ator da conexão velha
  morre com ela, e o servidor fecha o que a sessão velha tinha.
- **O retrato** ganha `pela_nuvem`; o registro da chamada grava `como:
  nuvem` (e entrar ou sair da nuvem conta como troca de caminho). A tela da
  ligação diz «PELA NUVEM» no lugar do caminho, e quem hospeda lê a linha do
  servidor: «A voz e a tela deste servidor saem pela nuvem.» ou «A cota da
  nuvem acabou: saindo do seu PC.» (bloco `NUVEM-CHAMADA` de `frases.js`).
- **O aviso de qualidade e o diagnóstico** continuam medindo o lado de quem
  ouve: a voz da nuvem entra na mesma cadeia dos datagramas, e a janela de
  recepção relata a perda e o jitter (`RelatoDeRecepcao`) como antes; o
  registro da chamada guarda as amostras com `pela_nuvem`. **O que deixa de
  medir é a subida**: o servidor não vê a voz que vai pela nuvem, então não há
  `UplinkLoss` dela. Duas consequências: a perda entre quem fala e a
  Cloudflare entra inteira na conta da descida de quem ouve (o sinal de
  `seele-server/src/sinal.rs` desconta só a subida que mede), e a malha do ADR
  0036 (encolher o microfone pela perda de subida) não reage pela nuvem. Fica
  para depois: medir a subida pelo RTCP da Cloudflare (os relatos de recepção
  do SFU chegam à conexão do membro).

Medido nos testes de ponta a ponta (`seele-conformance`,
`voz_e_tela_pela_nuvem.rs`, com o `SfuDeTeste` e o servidor real), 02/12/2026:

- a primeira voz chega em < 500 ms; a faixa de quem está calado continua
  assinável;
- a nuvem inteira cai: a maior lacuna da voz fica entre 0,2 e 0,8 s;
- **um membro só** perde a nuvem (`SfuDeTeste::derrubar_sessao`): ele nota em
  ~0,8 s, passa à ponte, continua ouvindo e sendo ouvido, os outros ficam na
  nuvem, e a maior lacuna de cada voz é de 0,82–0,84 s (a folga até 1 s é
  pequena: quase toda a lacuna é o limiar);
- **3% de perda por 60 s** em duas pessoas caladas não derruba ninguém (com a
  voz calada a 400 ms, derrubava com um único pacote perdido);
- a tela com todo PLI filtrado: a primeira chave chega em ~100 ms pelo
  controle; com 3% de perda na rede, o NACK/RTX recupera quase tudo (~300
  quadros em 10 s, a maior lacuna ~0,1 s). Uma perda que o RTX não recupere
  (não medida) pode deixar a imagem parada até ~2 s a cada quebra: quem
  transmite manda no máximo uma chave a cada 2 s (`ENTRE_CHAVES_PELA_MIDIA`),
  e quem assiste repete o pedido a cada 1 s.

## A página (N7)

A página fala com o SFU por uma `RTCPeerConnection` (`ui/nuvem-web.js`,
`criarANuvemDaPagina`), negociada pelo controle, e cifra e decifra num worker
(`ui/nuvem-cifra-worker.js`) pela `RTCRtpScriptTransform`.

- **Quem pode.** Sem `RTCRtpScriptTransform` a página não manda
  `NuvemPossivel` e fica no caminho de hoje, como um membro antigo: o servidor
  a atende pela ponte.
- **A cifra num terceiro `.wasm`** (crate `seele-web-cifra`, decisão do
  coordenador): o `seele_web.wasm` da página não leva a cifra do grupo (o teto
  dele), só guarda a chave e a passa ao worker; o `seele_web_cifra.wasm` (teto
  `TETO_DO_WASM_DA_CIFRA`, 72 000 bytes) só é baixado quando a nuvem liga. Dois
  workers por conexão, um para o que sai e um para o que chega.
- **A negociação** segue a do app: uma por vez, e cada publicação pede a vez
  (`nuvem_quero_publicar`). O pedido fica **fora** da fila das descrições de
  sessão: a vez espera a resposta a um `NuvemAssinar` em aberto, e esse
  `NuvemAssinar` precisa passar pela fila. Com o `NuvemSuaVez`, a publicação
  mais antiga entra na fila e a oferta sai; ao terminar, a página pede a vez
  da seguinte. Os transceptores da faixa nova são acrescentados antes da vez
  (os do `addTransceiver` nunca são casados com uma oferta remota, então a
  assinatura que chega nesse meio tempo não os toca). O desfazer na
  colisão ficou só como defesa (a vez que venceu).
- **A voz** sai pela faixa da nuvem: a faixa leva um silêncio do
  `AudioContext`, e o worker troca cada quadro pelo Opus do portão de hoje (ou
  pela voz calada, a cada `INTERVALO_DA_VOZ_CALADA_MS`). A que desce entra na
  recepção da voz por uma fonte opaca (`voz_chegou_da_nuvem`). **A voz e a
  tela de quem não está na nuvem** (o 14, a página sem transformação, quem
  mandou `NuvemCaiu`) continuam chegando pelo caminho de hoje: a voz pelo
  datagrama de quem hospeda, a tela pelo `WatchScreen` de hoje. A página não
  precisou mudar para isso (bancada, caso 4).
- **A tela** sai só em H.264 Constrained Baseline `42e01f`: o WebKit não monta
  o `42001f`. A abertura vai pelo `TelaPorMidia`, com as medidas reais, e o
  palco (`palco-imagem.js`) não mudou: recebe os mesmos `ScreenOpened`,
  `ScreenFrame` e `ScreenClosed` do fluxo de quem hospeda.
- **Um palco por tela** (N14): a mesma tela pode chegar pelos dois caminhos
  (a troca de caminho, e o fim do cano de quem hospeda, que vem por outro
  canal, sem ordem com o controle). A nuvem é **mais uma leitura** no filtro
  das leituras dos fluxos (`criarOFiltroDasLeituras`, em `sessao-web.js`, pelo
  `telaDaNuvem` da sessão), como o `LEITURA_DA_NUVEM` da tela ligada do
  `.wasm`: a abertura mais nova vence, de qualquer caminho, e o fim, os
  quadros e o som de um caminho substituído não chegam ao palco.
- **O quadro-chave** pedido pelo controle (`KeyFrameRequested`): no WebKit
  26.5, pelo `RTCRtpScriptTransformer.generateKeyFrame` (12–40 ms até a
  chave). **O Chromium 151 não tem** nem esse nem o
  `RTCRtpSender.generateKeyFrame` (achado da N9): a página desliga e religa a
  codificação (`encodings[0].active`), o que reinicia o codificador, e a
  próxima é chave (2–9 ms; `replaceTrack` não serve, e mudar a escala serve,
  mas muda a medida). No máximo um reinício a cada 300 ms, porque os pedidos
  vêm em rajada. Na bancada, cada pedido vira chave em ~150 ms, que é a
  granularidade da leitura.
- **A queda.** O vigia (`seele_web_cifra::vigia`) conta cada pacote de faixa
  assinada; com os limiares do `seele-proto` (800 ms com duas vozes assinadas
  ou mais, 1500 ms com uma), olhado a cada 100 ms, ou com o ICE em `failed`, a
  página manda `NuvemCaiu` e volta sozinha (a voz a quem hospeda, a tela
  assistida pedida de novo, a transmissão pelo fluxo). O teste nativo cobre 3%
  de perda aleatória por 60 s, com uma voz e com duas.

A bancada `apps/seele-app/bancada/nuvem-na-pagina.cjs`, no Chromium e no WebKit,
usa o `servidor_da_bancada --nuvem-de-teste` (o `SfuDeTeste`) e roda seis
casos:

1. a nuvem liga;
2. a voz vai e volta pela nuvem, com uma das duas ordens que colidiam
   forçada (`--colisao antes`, o padrão: o pedido de vez sai com o
   `NuvemAssinar` sem resposta, e a vez espera a resposta; `--colisao
   depois`: o Beto entra primeiro, recebe a vez e segura a oferta enquanto a
   Ana entra e publica, e a assinatura da voz dela espera a publicação dele;
   `--colisao nenhuma`: a ordem da rede), exigindo zero colisão, uma
   publicação e a ordem da vez no rastro;
3. a tela vai e volta pela nuvem, e o pedido de quadro-chave vira chave em até
   1 s, sem nenhuma queda vista até ali, com a pausa do WebKit dentro;
4. um membro fora da nuvem ouve e vê quem está nela, e é ouvido e visto;
5. o `derrubar-nuvem` traz tudo de volta ao caminho de hoje;
6. a página sem transformação fica no caminho de hoje.

No WebKit, a maior lacuna medida entre pacotes que chegam fica em ~1,05 s
(a pausa da renegociação); no Chromium, em ~35 ms.

**A pausa do WebKit, medida na N10** (20 rodadas no WebKit, com a colisão
forçada e tratada em todas, antes da vez da N11): o maior silêncio da voz do WebKit em quem o
assina sozinho ficou entre 410 e 1070 ms nas 19 rodadas verdes (~1,05 s na
maioria); em **1 de 20** a voz não voltou dentro dos 1500 ms, quem a assinava
viu queda e **voltou pela ponte** (o recuo funcionou: a voz seguiu pelo caminho
de hoje). O limiar não mudou. Na bancada, uma queda num caso em que quem
assiste é o WebKit e há renegociação de tela (os casos 3 e 4) é **aviso** no
relatório, com a medida e a conferência do recuo, e os casos seguintes, que
dependem da nuvem, não rodam naquela rodada; qualquer outra queda continua
falha.

**A conferir na onda 3:**

- Com o WebKit assistindo, duas renegociações seguidas (trocar de tela e voltar)
  já somaram uma vez mais de 1500 ms de silêncio na voz dele, e quem o assinava
  sozinho viu queda (1 em 3 rodadas).
- Esses números são do WebKit do Playwright, e não do Safari: a pausa (e o
  1 em 20 acima de 1500 ms da N10) vai à conferência no Safari real.

### A medida da vez (N11)

Contra a **Cloudflare real** (`servidor_da_bancada --nuvem-da-cloudflare`,
02/12/2026), a bancada `nuvem-na-pagina.cjs` com `--colisao antes` e
`--colisao depois`, no Chromium e no WebKit: todas verdes, zero colisão, uma
publicação, e a ordem da vez no rastro (por exemplo, no WebKit `antes`:
`NuvemAssinar` → pedido de vez → resposta → `NuvemSuaVez` 514 ms depois →
`NuvemPublicar` → `NuvemPublicada`). As mesmas quatro contra o `SfuDeTeste`.
Os testes de ponta a ponta do servidor
(`pedir_a_vez_com_a_assinatura_em_voo_espera_e_nada_cruza`,
`com_a_vez_na_mao_a_assinatura_espera_a_publicacao`) cobrem as duas ordens
com o `SfuDeTeste`, e o segundo falha com a vez que não segura a
assinatura.

O preço da vez é uma ida e volta a mais no controle antes de cada
publicação (na bancada local, ~2 ms; na Cloudflare, a vez sai assim que a
resposta da assinatura em aberto volta da API).

## O SPS fora do que se confere (N12)

**O defeito** (achado A da medida na Cloudflare real, bancada
`app-para-a-pagina-pela-nuvem.cjs`): com o app transmitindo pelo VideoToolbox
(o codificador do sistema do macOS), toda chave falhava ao decifrar na página,
no Chromium e no WebKit, e nada decodificava; com o OpenH264, nenhuma.

**A causa, com o rastro** (N12, 02/12/2026): o SPS do VideoToolbox não traz
VUI (`vui_parameters_present_flag = 0`), e o desempacotador H.264 do libwebrtc
(Chromium 151, WebKit 26.5) **reescreve o SPS na chegada**, antes da
`RTCRtpScriptTransform` de quem assiste, pondo um VUI com
`bitstream_restriction`: saiu `27 64 00 1f ac 56 80 f0 11 7e d0` (11 bytes),
chegou `27 64 00 1f ac 56 80 f0 11 7e e0 1b 41 10 8d 40` (16 bytes). O PPS, o
SEI (que a suspeita inicial apontava) e a fatia chegam como saíram. O SPS
estava nos dados associados da cifra (`claro_conferido`), e a etiqueta não
conferia. O SPS do OpenH264 já traz o VUI e não é reescrito; o `str0m` não
reescreve nada; e os codificadores dos navegadores entregam à transformação
de envio um SPS com VUI e sem SEI. Por isso só app (VideoToolbox) → página
falhava; app → app, página → app e página → página não.

**A decisão** (aprovada pelo coordenador): o SPS fica em claro **sem ser
conferido**. O PPS, o SEI, o cabeçalho da fatia em claro e todo o resto do
começo continuam nos dados associados. A outra saída, o app reescrever o SPS
como o libwebrtc reescreveria para que o navegador não mexa, foi descartada:
dependeria de uma regra interna do navegador, que pode mudar entre versões e
quebrar em silêncio.

**O risco que fica:** quem está no meio (a Cloudflare, ou quem estiver entre
ela e um membro) pode trocar o SPS de uma chave sem ser notado. Ele não lê
nada da imagem (o conteúdo continua cifrado e autenticado), mas pode bagunçar
a imagem (outra resolução, outro perfil) ou entregar ao decodificador de quem
assiste um SPS hostil. É risco que o decodificador já corre: ele recebe bytes
não confiáveis dos próprios membros, que têm a chave.

**Compatibilidade:** a mudança altera os dados associados de toda chave de
vídeo. App e página precisam da mesma versão da cifra; nada disso foi
publicado.

**Os testes:** o vetor real do VideoToolbox (e o do OpenH264) gravado pelo
exemplo `vetor-do-videotoolbox` do `seele-video`, e a chave como o navegador a
entregou à transformação, em `crates/seele-proto/tests/vetores/`. Eles provam,
na `cifra_de_midia` e no `.wasm` do worker (`xtask/web/nuvem.mjs`), que a chave
com o SPS reescrito decifra, e que o PPS, o SEI ou o começo da fatia mudados
continuam recusados (`Adulterado`); no `str0m`, app → app pelo SFU de teste,
os quadros reais chegam iguais. A bancada `app-para-a-pagina-pela-nuvem.cjs ...
sistema --sfu-de-teste` roda o VideoToolbox de verdade até o decodificador da
página.

## O que ficou de fora

- Simulcast, a sala pessoal, as máquinas do SEELE, o uso pela API de
  analytics (o plano).
- **A ponte não publica na nuvem** a voz e a tela dos membros antigos. Quem
  está na nuvem (o app 15 e a página) as recebe pelo caminho de hoje: a voz
  pelo datagrama de quem hospeda, a tela pelo `WatchScreen` de hoje.

## Consequências

- O `seele-server` passa a depender do `seele-nuvem` (folha, já permitido no
  `check-deps`).
- O fio 15 ganha quem o use: o servidor deixa de ignorar as mensagens da nuvem.
