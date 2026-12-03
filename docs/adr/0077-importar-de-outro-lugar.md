# 0077 — Importar de outro lugar: o poder `importar` e o histórico que não é notícia

Status: **Adiada** (decisão do dono, 03/12/2026): fora da 2.0; o código está no
ramo `feat/importar-do-discord`. Antes: **proposto** (pedido do dono de
03/12/2026: «um mod que migra tudo de um servidor do Discord para um server do
SEELE: histórico de mensagens, cargos etc.»)
Data: 2026-12-03
**Depende de:** [0004](0004-autenticacao-chave-publica.md) (a identidade
Ed25519), [0027](0027-anexos.md) (anexos num fluxo próprio),
[0045](0045-mods-o-produto-base-tem-regras-e-um-mod-nao.md) e
[0049](0049-um-mod-deixa-de-rodar-na-janela-do-produto.md) (o que um MOD
alcança), [0058](0058-o-fio-cresce-por-pares.md) (variante nova só no fim),
[0064](0064-cargos-e-permissoes.md) (cargos e o dono declarado) e
[0076](0076-o-servidor-cego.md) (o servidor cego). **O plano:**
`docs/superpowers/plans/2026-12-03-importar-do-discord.md`.

## Adiada

Palavras do dono, 03/12/2026: «esquece esse repo de migração do discord, foi uma
ideia, mas deixa ela de lado». O importador saiu da entrega 2.0 antes de ela
sair, e nada dele foi publicado. O que fica reservado para ele voltar igual:

- **o fio 16:** as variantes 74–77 do cliente (`ImportarCargo`, `ImportarCanal`,
  `ImportarPessoa`, `ImportarHistorico`) e a 86 do servidor
  (`ImportacaoRespondida`) não existem na 2.0 e são recusadas como
  desconhecidas; a próxima variante nova que não for do importador entra
  depois delas, e não no lugar delas;
- **o fluxo:** o byte 4 (`AnexoHistorico`) é recusado como desconhecido;
- **as migrações:** a 25 ficou vazia, só para a 26 do servidor cego não mudar
  de número. Como um banco que já passou pela 25 vazia não a roda de novo, a
  migração da importação, quando voltar, entra com um número novo, e não na 25;
- **a API de mods:** a 9 só existia para o poder `importar` e o campo `origens`,
  e a 2.0 fica na 8. Na volta, a API nova é a próxima que estiver livre.

Ficam também este ADR e o plano
(`docs/superpowers/plans/2026-12-03-importar-do-discord.md`). O resto do texto
abaixo é a decisão como estava quando foi adiada.

## Contexto

Quem chega ao SEELE quase sempre vem de um servidor do Discord, com anos de
conversa, cargos e canais. Sem trazer isso, mudar é recomeçar do zero, e o grupo
não muda.

A API 8 não alcança: a metade de servidor não cria cargos, canais nem mensagens;
`mundo.buscar` é um GET de 2 s sem cabeçalho (o Discord exige
`Authorization: Bot …`); o quintal tem 256 KiB; a metade de cliente não tem rede;
e a metade de máquina foi desenhada para um servidor de jogo (oferta, túnel,
programa), e forçar uma importação nela seria mentir na tela de aceite.

## A decisão

### 1. A fonte é um robô do Discord do próprio dono

O dono cria um robô no portal de desenvolvedores do Discord, liga a intenção de
conteúdo de mensagem e o adiciona ao próprio servidor com *Ver canais* e *Ler
histórico*. **Nunca um token de pessoa**: o «self-bot» viola os termos do
Discord, e o SEELE não ensina ninguém a fazê-lo. O MOD guia a criação do robô
passo a passo, em linguagem simples.

### 2. A importação roda no app do dono, e escreve pelo fio comum

O MOD importador é **só metade de cliente**, roda no app do dono (`"plataformas":
["app"]`) e escreve no servidor SEELE pelos verbos do fio, como qualquer app.
Por isso funciona igual num servidor em claro e num servidor cego: no cego, o
app cifra cada corpo antes de mandar (seção 6).

### 3. A rede é do produto, e o token não sai da máquina

O token do robô **nunca** chega ao JS do MOD. O produto desenha a janela onde o
dono cola o token, o guarda num arquivo só dele (`0600`, na pasta de
configuração, um por MOD), e o usa num pedido HTTPS **só para os hosts que o
manifesto declara em `origens`** (`discord.com`, `cdn.discordapp.com`,
`media.discordapp.net`), mostrados na tela de aceite. O MOD recebe o corpo da
resposta e os cabeçalhos de taxa, e nada mais. O token não vai ao servidor
SEELE, não vai a `seele.log` (o tipo que o carrega esconde o valor no `Debug`)
e não vai a commit.

Se o MOD guardasse o token, ele iria parar num `console.log`, numa mensagem de
erro ou num relatório de defeito: a chave de um robô que lê o servidor inteiro
de alguém. A diferença de grau é a mesma do «único freio» do `api/README.md`:
o MOD manda para fora o que já enxerga; o produto decide o que ele enxerga.

### 4. O poder `importar` (API 9)

A API 8 saiu na 1.2.0 e está congelada; o poder entra na **API 9**, que é a 8
inteira mais:

- `"poderes": ["importar"]`, que exige `"api": 9`, `"plataformas": ["app"]` e a
  metade de cliente — e não exige metade de servidor nem de máquina;
- `"origens": [...]`, os hosts do `buscar`, exigida com `importar` e só com ele;
- a capacidade `importar`, que vem do poder (como `tunel` vem da `porta`), e
  com ela `SeeleUI.importar`: `dono`, `aceite`, `chave.pedir/tem/esquecer`,
  `buscar`, `cargo`, `canal`, `pessoa`, `historico`, `anexo`,
  `estado.ler/gravar`.

**A tela de aceite é do produto**, como a da metade de máquina: o MOD não a
desenha, não a cobre e não a lê. Ela diz quem pede, que o MOD vai ler o servidor
do Discord por aqueles endereços com uma chave que fica neste computador, e que
vai criar cargos, canais e mensagens antigas neste servidor — sem avisar
ninguém. O aceite fica guardado por MOD, pacote (hash) e servidor.

### 5. No fio: verbos só do proprietário, idempotentes pela origem

Protocolo 16, depois do bloco do servidor cego: `ImportarCargo`,
`ImportarCanal`, `ImportarPessoa`, `ImportarHistorico`, a resposta
`ImportacaoRespondida` e o fluxo `AnexoHistorico` (byte 4).
`crates/seele-proto/src/importacao.rs`.

- **Só o proprietário declarado**, conferido no servidor a cada pedido. Nem o
  Administrador: escrever o passado de um servidor é decisão de quem é dono
  dele, e o app confere a mesma coisa antes de mandar (`so-o-dono`), para a
  tela dizer por quê.
- **Idempotentes pela `origem`** (`discord:<id>`), guardada em cargos, canais,
  salas, pessoas e mensagens. A importação que caiu roda de novo e não duplica;
  o MOD guarda o cursor por canal na máquina do dono (`estado`), e o servidor é
  quem garante que nada entra duas vezes.
- **O histórico não é notícia.** Uma mensagem importada guarda a data de lá e
  não sai como `MessageReceived` para ninguém, não toca notificação e não chega
  a MOD nenhum: ela aparece quando alguém lê o histórico do canal. Cargos e
  canais importados, ao contrário, são avisados como os criados à mão, porque
  mudam a casa de todo mundo agora.

### 6. No servidor cego

Cada `corpo` vai como o blob de `seele_proto::cego::cifrar_corpo`, com a chave
da época, e a AD prende o canal e o **autor: a pessoa importada** (é ela quem
aparece como autora, e é contra ela que todo membro confere). O anexo vai pela
cifra de anexo do cego. A chave é a da época atual do chaveiro da sala do dono,
relida a cada verbo; sem ela, o app recusa com `falta-a-chave` e nada sai. O
servidor guarda o que recebeu e não lê, e **recusa o claro**: um lote com um
corpo que não é envelope cego, ou um anexo histórico em claro, volta como
`servidor-cego` e nada é gravado (a regra do envio comum). O que ele ainda vê é
o que o ADR 0076 já diz: quem é o dono, quando, e o tamanho.

### 7. Pessoas importadas

Cada autor do Discord vira uma **pessoa importada**: uma linha em `people` com
`importada_de = "discord:<id>"`, o nome de lá com o sufixo « · Discord» (único
no servidor) e a figura de lá, se couber no teto da figura. Ela **não tem
chave**: a chave pública guardada são 32 bytes aleatórios de que ninguém tem a
privada, e o aperto de mão recusa, por precaução, qualquer linha importada. Ela
não aparece na lista de membros nem recebe cargos: só aparece no histórico.

## O que fica de fora, e o que acontece com cada coisa

O relatório final do MOD diz cada um, com a contagem:

| do Discord | no SEELE |
|---|---|
| cor do cargo | não existe no SEELE: fica de fora |
| permissões sem equivalente (gerenciar servidor, convites, apelidos, emojis, webhooks, eventos, threads…) | ficam de fora, pelo nome |
| `@everyone` | o do SEELE não é mexido |
| cargos de robô (`managed`) | ficam de fora |
| categorias | não existem no SEELE: os canais saem na ordem delas, com o nome da categoria na frente se o dono pedir |
| permissão por canal | só o que vira «cargo exigido para ler/escrever» (o `@everyone` nega e exatamente um cargo permite); o resto fica de fora |
| threads e fóruns | ficam de fora nesta versão |
| mensagens de sistema (entrou, impulsionou, fixou…) | ficam de fora, contadas |
| resposta | ligada pela origem, e citada no texto |
| anexo acima do teto do servidor | vira o link original (que o Discord faz expirar) |
| embed | vira link |
| figurinha | vira «[figurinha: nome]» |
| enquete | vira o texto da pergunta e das opções |
| mensagem fixada | o SEELE não fixa: ganha «(fixada no Discord)» no fim |
| reações, edições antigas | ficam de fora |

## O próximo passo: reivindicar o próprio histórico (fora desta entrega)

Quem tinha conta no Discord e entra no SEELE quer ver as próprias mensagens como
suas. O desenho: a pessoa pede, no SEELE, para reivindicar `Fulano · Discord`; o
robô do dono manda a ela, por mensagem direta no Discord, um código de uso
único; ela cola o código no SEELE; o servidor liga a pessoa importada à
identidade dela (a mensagem continua dizendo que veio do Discord). Pede um
verbo novo, a mensagem direta do robô (escrever, e não só ler) e uma decisão do
dono sobre o que acontece com o nome antigo. Não entra agora.

## Consequências

- Um protocolo novo de quatro verbos e um fluxo, com bytes-ouro.
- Uma API de MOD nova (9) só por um poder, com o custo de escrever a v9 inteira.
- O `buscar` do produto é a primeira rede de saída com cabeçalho de autorização
  num MOD; ela fica presa às `origens` mostradas na tela, e só a este poder.
- A paginação do histórico é por id: uma importação feita depois de existir
  conversa nova dá ids maiores a mensagens antigas (ver o que o servidor fez no
  `FetchHistory`, `crates/seele-server/src/importacao.rs`).
