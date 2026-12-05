# 0076 — O servidor cego

Status: **proposto** (frente C do plano `docs/superpowers/plans/2026-12-03-seele-2.0.md`)
Data: 2026-12-03
**Depende de:** [0004](0004-autenticacao-chave-publica.md) (a identidade
Ed25519), [0027](0027-anexos.md) (anexos num fluxo próprio),
[0058](0058-o-fio-cresce-por-pares.md) (variante nova só no fim, e só para
quem negociou), [0064](0064-cargos-e-permissoes.md) (cargos e o dono declarado)
e [0075](0075-a-voz-e-a-tela-pela-nuvem-de-quem-hospeda.md) (a cifra de quadro
da voz e da tela). **O porquê:** `docs/superpowers/specs/2026-12-02-negocio-e-premium.md`.

## Contexto

O Premium do SEELE é um servidor sempre ligado numa VPS. O dono decidiu
(02/12/2026) que ele é **cego**: o dado de quem usa nunca fica sob o poder do
SEELE, e o SEELE não tem acesso a ele. Até a 1.2.0 o `seeled` guarda o texto
em claro no SQLite, os anexos em claro no disco, e repassa a voz e a tela
decifradas do DTLS de cada conexão (`specs/08-seguranca.md`: «não há E2EE»).
Quem opera a máquina lê tudo.

O `Hello` já tem, desde o Servidor 1.0, o assento `material_e2ee` («sempre
`None` no Servidor 1.0; o lugar que uma 1.x vai ocupar sem quebrar o fio»), e
o `PersonProfile` o repassa. Este ADR o ocupa.

## O modelo de ameaça

**Adversários honestos-mas-curiosos:** quem opera a VPS e o próprio SEELE.
Eles rodam o `seeled` como foi publicado, guardam o que ele guarda e podem ler
tudo o que passa pela máquina: o banco, a pasta de anexos, a memória, os
pacotes. Não queremos que leiam **o conteúdo**: o texto, os nomes e os bytes
dos arquivos, a voz, a tela e a câmera.

**Fora do modelo** (dito no documento, `docs/servidor-na-vps.md`, e nas notas
da versão, sem esconder; a interface diz os metadados, no painel do selo):

- **Um servidor ativo e malicioso** — um `seeled` adulterado — pode declarar
  membro alguém que ninguém convidou e receber a chave dele como receberia
  qualquer membro, ou dar o mesmo remetente de mídia a duas faixas. A defesa
  está nos apps, e é parcial: cada app recusa um remetente que já recebeu na
  mesma época. Na 2.0.0 era só isso. **Desde o fio 17**, a lista de quem tem
  a chave (seção [A lista de quem tem a chave](#a-lista-de-quem-tem-a-chave))
  mostra a cada membro quem recebeu a chave, quem a entregou e quando, com a
  assinatura de quem entregou conferida no app: um estranho posto no grupo
  pelo servidor aparece como uma entrada que não confere, ou que pede
  conferência. Ela **detecta**, não impede: o servidor adulterado ainda
  recebe a chave do estranho, e os membros veem o alarme. Uma transparência
  de chaves de verdade (um registro só-de-acrescentar, auditado de fora)
  continua para depois.
- **Metadados.** O servidor continua sabendo **quem** está conectado, **de que
  IP**, **quando**, em que sala e canal, e **o tamanho** do que trafega (o
  texto vai enchido até múltiplos de 32 bytes, o que esconde o tamanho exato,
  não a ordem de grandeza). Cargos, permissões, convites, banimentos, apelidos,
  nomes de canais e salas e os ícones continuam sendo do servidor: são o que
  ele precisa para autorizar.
- **Um membro.** Quem tem a chave lê, inclusive o que foi escrito antes de ele
  entrar (decisão abaixo). Tirá-lo do grupo protege só o que vier depois.

## Decisão

Um servidor é **cego** quando nasce cego: `seeled --cego` grava no banco que
ele é cego, sorteia o **id do grupo** (16 bytes) e nunca mais muda. Não há
conversão de um banco em claro para cego (o `--cego` num banco que já tem
mensagens em claro é recusado com uma frase), nem volta: um banco cego sobe
cego mesmo sem a opção. Num servidor cego:

1. **O texto e os anexos chegam cifrados** com a chave do grupo e são
   guardados como vieram. O servidor recusa um corpo que não seja um envelope
   cego (`MessageRefusal::ServidorCego`) e um anexo que não tenha o nome e o
   tipo neutros (`AttachmentRefusal::Malformed`). Ele confere o tamanho e o
   SHA-256 **do que está cifrado**, como confere hoje.
2. **A voz e a tela** saem de cada app cifradas quadro a quadro com a chave de
   mídia da época (a cifra do ADR 0075, com o remetente no rodapé), e o
   servidor as repassa sem decifrar, inclusive pela página (RTP).
3. **A autorização continua no servidor**, como hoje: cargos, permissões,
   convites, banimentos, a portaria e as taxas são metadados.
4. **O servidor não modera conteúdo** e **não roda mods que leem mensagens**:
   esses rodam nos apps dos membros. A menção (o alerta `Mentioned`) passa a
   ser conferida pelo app que decifrou.
5. **A nuvem (ADR 0075) não liga num servidor cego na 2.0**: lá quem sorteia a
   chave é quem hospeda, e aqui quem hospeda não pode tê-la. `--cego --nuvem`
   é recusado; juntar os dois (a chave de mídia da época cega levada à nuvem)
   fica para depois.

### A chave do grupo, por época

- **Nasce no app do dono.** Quando o dono (o declarado por `--proprietario` ou
  o que entrou pelo convite do dono, abaixo) entra num servidor cego sem época
  nenhuma, o servidor lhe pede a época 1 (`CegoGire`); o app sorteia 32 bytes,
  sela para si e para quem mais houver, e manda `CegoNovaEpoca`.
- **Cada membro recebe a chave selada para ele.** O servidor guarda só o
  envelope selado, por (época, pessoa), e o entrega a cada conexão
  (`CegoChaves`). Nenhum app guarda a chave do grupo em disco: ela volta do
  servidor, selada, a cada entrada.
- **Quem entra recebe a época atual e as anteriores** que quem entrega tiver:
  como no resto do produto, quem entra lê o histórico do canal. É uma escolha
  de produto, não de cifra, e pode ser revista.
- **Tirar alguém do grupo gira a chave.** Banir e expulsar marcam o giro
  pendente (gravado no banco) e o servidor manda `CegoGire` a todo membro
  conectado que tem a época atual; **o primeiro** `CegoNovaEpoca` com a época
  seguinte vale, os outros são recusados (`EpocaFora`). Sem ninguém com a chave
  conectado, o giro espera, e até lá as mensagens novas seguem na época atual.
  Mensagens antigas continuam legíveis para quem tinha a época antiga.
- **Quem foi tirado fica de fora das chaves novas, gravado no banco.** O banido
  sai pela tabela `bans`; o expulso, pela `cego_expulsos` (migração 26): fica
  fora das listas de giro, dos pedidos de entrega e dos envelopes **até entrar
  de novo por um convite válido**, que é o que expulsar quer dizer. Expulsar
  não é banir: ele pode reconectar, mas sem convite não recebe época nova, nem
  depois de um reinício do `seeled` (na primeira versão a expulsão vivia só na
  memória do processo, e o reinício devolvia a chave a quem tinha sido
  expulso). Quem volta por convite recebe o envelope do convite e as épocas
  que lhe faltam de quem as tem.
- **Quem entra com o dono offline** lê assim que qualquer membro com a chave
  estiver conectado (o servidor lhe manda `CegoFaltaChave` e o app entrega
  sozinho, sem perguntar: quem decide quem é membro é a portaria, que já
  decidiu), ou **na hora**, se quem convidou deixou a chave no convite.

### A chave de envelope de cada pessoa

O envelope é selado para uma chave **X25519** da pessoa, publicada no
`material_e2ee` do `Hello` e assinada pela identidade Ed25519 dela:

```text
material_e2ee = 0x01 ‖ X25519 pública (32) ‖ assinatura Ed25519 (64)      97 bytes
assinado      = "SEELE-CEGO-v1 chave\0" ‖ X25519 pública
```

- **No app nativo** a X25519 é **derivada da Ed25519** que já existe (a
  conversão do `encontro::aceite`: `to_montgomery` da pública, a metade baixa
  do SHA-512 da semente como escalar). Nada novo a guardar.
- **Na página e no celular** a chave Ed25519 é do WebCrypto e não exporta (é
  de propósito: `identidade-web.js`), então não dá para derivar. A página
  sorteia uma X25519 por servidor, guarda os 32 bytes no mesmo banco da
  identidade cifrados por uma chave AES do WebCrypto que não exporta, e a
  assina com a Ed25519 dela.
- **Quem sela confere a assinatura** contra a identidade que o servidor diz
  ser daquela pessoa. O servidor guarda o material (`cego_materiais`) e o
  repassa em `ChaveDeMembro`.

### O envelope selado

A selagem anônima do `encontro::aceite` (como o `crypto_box_seal`), com outro
rótulo e os dados associados que prendem o envelope ao grupo, à época e à
pessoa:

```text
selado = efêmera pública (32) ‖ chave cifrada (32) ‖ etiqueta (16)          80 bytes
k      = SHA-256("SEELE-CEGO-v1 envelope\0" ‖ X25519(e, B) ‖ E ‖ B)
nonce  = 0¹² (k é de uso único)
AD     = "SEELE-CEGO-v1 envelope\0" ‖ grupo (16) ‖ época u32 BE ‖ para u64 BE
```

### As chaves de uso, derivadas da chave da época

```text
k_texto = SHA-256("SEELE-CEGO-v1 texto\0" ‖ k)
k_anexo = SHA-256("SEELE-CEGO-v1 anexo\0" ‖ k)     e, por arquivo, SHA-256(k_anexo ‖ sal)
k_midia = SHA-256("SEELE-CEGO-v1 midia\0" ‖ k)     a chave do Cifrador do ADR 0075
```

### O texto

O corpo de `SendMessage`, `EditMessage` e do cabeçalho do anexo continua
`String` (nada muda no fio das mensagens de texto, no histórico, na edição, na
resposta nem na remoção):

```text
corpo  = "cego1:" ‖ base64url sem preenchimento(bruto)
bruto  = 0x01 ‖ época u32 BE ‖ nonce (12, sorteado) ‖ cifrado ‖ etiqueta (16)
AD     = "SEELE-CEGO-v1 texto\0" ‖ grupo (16) ‖ canal u32 BE ‖ autor u64 BE ‖ 0x01 ‖ época u32 BE
claro  = 0x01 ‖ texto (u32 BE + UTF-8) ‖ 0x00 | 0x01 ‖ [nome (u16 BE + UTF-8) ‖ tipo (u16 BE + UTF-8) ‖ tamanho u64 BE] ‖ zeros até múltiplo de 32
```

O canal e o autor nos dados associados impedem o servidor de mudar uma
mensagem de canal ou de autor sem que ela pare de abrir. O teto do corpo
continua `MAX_BODY_LEN` (4 KiB) no fio; com o base64 e o enchimento, o texto
de uma mensagem cega cabe em **até 3.000 bytes** (`cego::MAX_TEXTO`).

### Os anexos

O app cifra o arquivo antes de subir, em blocos (a construção STREAM), e sobe
com `file_name = "cifrado"` e `declared_type = "application/octet-stream"`; o
nome, o tipo e o tamanho de verdade vão **dentro** do corpo cifrado:

```text
arquivo = "SCA1" ‖ época u32 BE ‖ sal (32) ‖ bloco₀ ‖ bloco₁ ‖ …
bloco   = cifrado (até 64 KiB de claro) ‖ etiqueta (16)
chave   = SHA-256(k_anexo ‖ sal)
nonce   = 0³ ‖ índice u64 BE ‖ (1 no último bloco, 0 nos outros)
AD      = os 40 bytes do cabeçalho
```

### A voz e a tela

O `Cifrador` do ADR 0075 com `k_midia` e o **rodapé cego**, que leva o
remetente (quem recebe pelo servidor não tem o `FaixaAssinada` da nuvem):

```text
[ em claro ][ cifrado ][ etiqueta: 16 ][ remetente u32 BE ‖ época u8 ‖ contador u64 BE ]
```

O remetente é dado pelo servidor (`CegoPedirRemetente` → `CegoRemetente`), um
por cifrador, de um contador **gravado no banco** e reservado em blocos, para
nunca se repetir sob a mesma chave, nem depois de um reinício. Um cifrador vivo
que recebe uma época nova continua com o mesmo remetente (o contrato da N5).

### O convite com a chave

Quem convida pelo app (`CegoCriarConvite`, exige `AdministerServer`) pode
deixar a chave no convite: o app sorteia 32 bytes, que vão **só no link**
(`cego=` no `seele://`, ao lado do `convite=`), nunca no `Hello`. O servidor
guarda o envelope do convite junto ao token e o entrega a quem o gastou
(`CegoEnvelopeDoConvite`). Quem entra abre, sela as chaves para si
(`CegoEntregar`) e lê na hora.

```text
k_conv   = SHA-256("SEELE-CEGO-v1 convite\0" ‖ os 32 bytes do link)
envelope = nonce (12) ‖ cifrado ‖ etiqueta (16)
claro    = n × (época u32 BE ‖ chave 32), até 64 épocas
AD       = "SEELE-CEGO-v1 convite\0" ‖ grupo (16)
```

Uma época que gira depois do convite não está nele: quem entra lê o que ele
leva e espera o resto de um membro conectado.

### O convite do dono (VPS)

`seeled convite --dono` grava um convite de uso único que, gasto num servidor
sem dono declarado, **declara dono** quem o gastou (gravado no banco; o
`--proprietario` da linha de comando continua valendo acima dele). É o que o
`install.sh --servidor --cego` imprime no fim.

### O fio (o 15, ainda não publicado)

Tudo no fim das listas do 15, para quem o negociou (`vocabulario::desde`). Um
par 14 ou anterior **não entra** num servidor cego (`Incompatible`): ele
mandaria texto em claro e não leria nada.

| Do app | Do servidor |
|---|---|
| `CegoNovaEpoca { epoca, envelopes }` | `CegoEstado { grupo, epoca }` — logo depois da `Session` |
| `CegoEntregar { envelopes }` | `CegoChaves { envelopes }` — as suas, na entrada e quando chegam |
| `CegoCriarConvite { observacao, entra_direto, envelope }` | `CegoGire { epoca, membros }` — crie esta época para estes membros |
| `CegoPedirRemetente` | `CegoFaltaChave { membro, epocas }` — entregue a este membro |
| | `CegoEnvelopeDoConvite { envelope }` |
| | `CegoConviteCriado { token }` |
| | `CegoRemetente { remetente }` |
| | `CegoRecusado { motivo }` |

`EnvelopeDaChave { para, epoca, selado }` e `ChaveDeMembro { pessoa,
identidade, material }`. Os tetos (`cego::MAX_*`) estão no `seele-proto`.

**O app só manda texto depois do `CegoEstado`** num servidor que ele já sabe
cego (lembrado pela impressão do certificado, ou o `cego=` do link); num
servidor que ele ainda não conhece, o servidor recusa o claro de qualquer
jeito e nada é guardado, mas aquele texto passou pela memória do servidor.

Desde o fio 17, a lista de quem tem a chave acrescenta `CegoRegistrar` (app)
e `CegoLista` (servidor), na seção dela abaixo.

### O banco

Migração embutida (como todas): `config` ganha `cego`, `cego_grupo`,
`cego_epoca`, `cego_giro_pendente` e `cego_proximo_remetente`; tabelas
`cego_envelopes (epoca, pessoa, selado)`, `cego_materiais (pessoa, material)`
e `cego_convites (token, envelope)`. As mensagens ficam em `mensagens.body`,
como `cego1:…`; os anexos, como os blobs cifrados, na pasta de sempre.

## A lista de quem tem a chave

*Adendo de 03/12/2026, fio 17.*

### A decisão

O modelo de ameaça deixava de fora o servidor ativo e malicioso: um `seeled`
adulterado pode pôr no grupo uma identidade que ninguém convidou, pedir a um
membro que sele a chave para ela, e ler tudo dali em diante. O app sela para
quem o servidor diz que é membro; sem uma lista, ninguém vê a mais.

**Cada entrega da chave vira uma entrada assinada por quem a entregou**, e o
servidor guarda essas entradas junto do envelope e as entrega a todos os
membros. O app de cada membro confere a lista sozinho, sem confiar no
servidor, e mostra quem tem a chave: o nome, quem o adicionou, quando, e um
aviso quando algo não confere. O servidor pode **esconder** uma entrada ou
**recusar** guardá-la, mas não consegue **mudá-la** nem **inventá-la** sem a
identidade de um membro: a assinatura quebra, e cada app vê.

Por que assim, e não outra coisa:

- **Quem assina é quem selou**, com a identidade Ed25519 que já é a pessoa no
  SEELE (ADR 0004). Não há chave nova a guardar, e «adicionado por Lia» quer
  dizer que a identidade de Lia assinou.
- **O servidor guarda e repete, não decide.** Ele já guarda os envelopes; a
  entrada vai na mesma linha lógica (época, pessoa), e só é guardada se o
  resumo dela bate com o envelope guardado. Uma lista que o servidor
  montasse seria a palavra dele.
- **Detectar, e não impedir.** Impedir pediria que cada membro aprovasse
  cada entrada antes de selar (um acordo entre apps que nem sempre estão
  ligados). A lista deixa o grupo funcionar como antes e põe o alarme na
  frente de todos, que é o que dá para fazer sem mudar como a chave anda.
- **Um código para ler em voz alta.** Um servidor que mostre listas
  diferentes a membros diferentes (esconder o estranho de uns e não de
  outros) é pego por duas pessoas que comparam o código da lista.

### Cada entrada (`RegistroDaChave`)

Em `seele_proto::quem_tem_a_chave`:

| Campo | O quê |
|---|---|
| `epoca` | a época da chave entregue |
| `para` | o `PersonId` de quem recebeu |
| `identidade_para` | a identidade Ed25519 de quem recebeu (32 bytes) |
| `material_para` | o material de chave dela, o do `Hello` (97 bytes: a X25519 assinada pela identidade) |
| `nome_para` | o nome de quem recebeu, como quem entregou o via (até 64 bytes) |
| `por` | o `PersonId` de quem entregou |
| `identidade_por` | a identidade de quem entregou (32 bytes) |
| `quando` | segundos desde 1970, no relógio de quem entregou |
| `resumo` | SHA-256 do envelope selado (32 bytes) |
| `assinatura` | Ed25519 de `identidade_por` sobre o texto abaixo (64 bytes) |

O texto assinado tem rótulo e domínio próprios, e o tamanho na frente de cada
campo variável (dois registros diferentes nunca assinam os mesmos bytes):

```text
"SEELE-CEGO-v1 registro\0" ‖ grupo (16) ‖ época u32 BE ‖ para u64 BE
  ‖ identidade_para (u16 BE + bytes) ‖ material_para (u16 BE + bytes)
  ‖ nome_para (u16 BE + UTF-8) ‖ por u64 BE ‖ identidade_por (u16 BE + bytes)
  ‖ quando u64 BE ‖ resumo (u16 BE + bytes)
```

Os vetores fixos estão em `crates/seele-proto/tests/vetores/quem-tem-a-chave.txt`.

### O que o servidor guarda

A migração 27 cria `cego_registros (epoca, pessoa, identidade_para,
material_para, nome_para, por, identidade_por, quando, resumo, assinatura)`,
chave (época, pessoa). O servidor guarda um registro só se:

- quem o mandou é o `por` dele, e a `identidade_por` é a identidade com que
  essa pessoa entrou;
- a `identidade_para` é a identidade guardada de `para`;
- a assinatura e o material conferem (as funções de forma e de assinatura do
  `seele-proto`, as mesmas do app);
- existe o envelope (época, para), e o `resumo` bate com ele;
- ainda não há registro para (época, para): o primeiro vale.

A lista que ele manda é `cego_envelopes` com `cego_registros` ao lado (LEFT
JOIN): uma entrega sem registro (de um app 2.0.0) aparece como linha sem
registro, e não some.

### Como o app confere, sem confiar no servidor

`conferir_lista` (pura, no `seele-proto`; o chaveiro do `seele-sessao` a chama
no app e na página) olha cada linha e dá a ela uma situação, da melhor à pior:

- **Conferida:** a assinatura é de `identidade_por` sobre o texto acima, o
  material é da `identidade_para`, e quem entregou já tinha a chave naquela
  época (a cadeia, abaixo).
- **Sem registro:** a entrega existe e veio sem entrada (um app 2.0.0 a fez).
  Não dá para dizer quem adicionou.
- **Sem origem:** a assinatura confere, mas quem entregou não está na cadeia.
- **Não confere:** a assinatura não bate (`Assinatura`), o material não é da
  identidade (`Material`), o registro fala de outra linha (`ForaDoLugar`), o
  envelope que **este app recebeu** não é o registrado (`EnvelopeTrocado`), ou
  a mesma pessoa aparece com duas identidades (`IdentidadeTrocada`).

**A cadeia.** A raiz é a entrada da época 1 que alguém fez para si mesmo
(quem criou a chave). Duas raízes acendem o alarme («duas pessoas aparecem
como quem criou a chave») e nenhuma vale. A identidade deste app também é
âncora. Uma entrada de outra pessoa precisa de quem entregou já na cadeia na
mesma época; a entrada que alguém faz para si numa época nova precisa dele na
cadeia na época anterior (é o giro).

**O que este app sabe sozinho.** O resumo do envelope que ele recebeu, que o
servidor não consegue trocar sem que a linha dele deixe de conferir; e as
entregas que ele mesmo fez e o servidor confirmou: uma delas que suma da lista
vira «Você entregou a chave a X, e o servidor não mostra isso».

**O código da lista** é o SHA-256 das linhas em ordem (época, pessoa), com o
texto assinado e a assinatura de cada uma, em quatro grupos de hex: quem
recebeu a mesma lista vê o mesmo código, e um campo mudado muda o código.

### O aviso que o app mostra

No painel do selo «Servidor cego», a seção **Quem tem a chave** (a mesma no
app, na página e no celular; frases em `FRASES_DO_CEGO`):

- cada pessoa com o nome, «Criou a chave» ou «Adicionada por Lia», e quando;
- «Confira» (tracejado, sem vermelho) para sem registro e sem origem, com o
  porquê em palavras simples;
- «Não confere» em vermelho para a entrada adulterada, e no alto: «**Atenção:
  algo nesta lista não confere.** Alguém pode ter sido colocado no grupo sem
  que ninguém do grupo tenha entregado a chave. Não mande nada que você não
  quer que essa pessoa leia, e avise quem cuida do servidor.»; também para a
  entrega que sumiu e para duas origens;
- com alarme, o selo fica vermelho («Servidor cego · atenção») e o painel
  abre sozinho, uma vez por lista;
- recolhidos, em «Detalhes para conferir»: o código da lista para ler em voz
  alta, a impressão curta de cada pessoa e as entregas dela;
- num servidor que não guarda a lista: «Este servidor ainda não mostra a lista
  de quem tem a chave. Ele precisa ser atualizado para isso.»

Sem «época», «envelope» nem nome de algoritmo na tela.

### O fio 17

`PROTOCOL_VERSION` vai a 17, com as variantes no fim das listas (ADR 0058):

| Do app | Do servidor |
|---|---|
| 74–77 reservadas ao importador (ADR 0077) | 86 reservada ao importador |
| 78 `CegoRegistrar { registros }` (até 32) | 87 `CegoLista { entradas, de_novo, resposta }` (até 32 linhas por mensagem) |

As reservas são variantes sem campo que `validate` recusa
(`ControlError::Reservado`) e que o decodificador da lista trata como
desconhecidas: nada as manda, e um quadro com elas não vira mensagem.

- **Na entrada**, logo depois do `CegoEstado`, o servidor manda a lista
  inteira em partes (`de_novo` na primeira; uma lista vazia ainda é uma
  mensagem), antes de qualquer `CegoGire` ou `CegoFaltaChave`.
- **Quando chegam envelopes ou registros**, as linhas mudadas vão a todos os
  membros 17.
- **Ao `CegoRegistrar`**, quem mandou ouve um `CegoLista { resposta: true }`
  com as linhas que pediu: é como o app sabe o que o servidor guardou (e o
  que sumir depois disso é «entrega sumida»).
- **O app só registra depois de ver um `CegoLista`**: é como ele sabe que o
  servidor é 17.

**Compatível com a 2.0.0 nos dois sentidos**, sem negociação nova:

- **App 2.0.0 num servidor 17:** negocia 16; o servidor nunca lhe manda
  `CegoLista` (o portão de versão de sempre, também nos quadros da entrada),
  e ele entra, recebe a chave, entrega e conversa como antes. As entregas que
  ele faz aparecem aos outros como «Confira» (sem registro).
- **App 17 num servidor 2.0.0:** negocia 16; nenhum `CegoLista` chega, o app
  nunca manda `CegoRegistrar`, e a interface diz que este servidor ainda não
  mostra a lista.

Provado com binários reais da v2.0.0 (`tools/bancada-cega.py`, a página de
verdade contra o `seeled --cego` de verdade): a página 2.0.0 no servidor novo
e a página nova no servidor 2.0.0 negociam 16 e fazem o roteiro inteiro; a
nova no novo negocia 17, as duas páginas veem o mesmo código, e um registro
mudado no banco não confere na página que volta.

### Limites

- **Detecta, não impede.** O estranho recebe a chave; o alarme diz isso a
  todos, e o remédio é humano (tirar, banir, não usar aquele servidor).
- **Esconder é possível.** O servidor pode não mostrar uma entrega. O app
  pega a que ele mesmo fez e o servidor confirmou, e duas pessoas que
  comparam o código pegam listas diferentes; uma entrega de terceiros
  escondida de todos igualmente não aparece (é também uma entrega que não
  aconteceu para ninguém ver).
- **A entrega sumida é por sessão.** O app lembra as entregas confirmadas
  enquanto está ligado; reiniciado, só as da sessão nova contam.
- **Quem entrou pelo convite com a chave** sela a chave para si **sem se
  registrar** (2.0.6) e aparece como «Confira» (sem registro): quem selou o
  convite não estava ligado para registrar. O convite em si é do dono, e o
  aviso pede só que se confira. Até a 2.0.5 o app se registrava a si mesmo,
  e numa época 1 (todo servidor novo da VPS, em que o dono criou a chave e
  saiu) esse auto-registro era uma **segunda raiz**: a lista acendia «duas
  pessoas aparecem como quem criou a chave» para todos, a convidada inclusive
  (relato do dono, 05/12). Desde a 2.0.6, além de não escrever o registro, a
  conferência sabe duas coisas **desta sessão**: que este app criou a época 1
  (e então a origem é ele, e um auto-registro de outra pessoa na época 1 não
  é raiz) e que a chave da época 1 dele veio do convite (e então o
  auto-registro dele mesmo não é raiz). Duas raízes de outras pessoas seguem
  acendendo o alarme. O que fica: um auto-registro antigo (de quem entrou por
  um app até a 2.0.5) ainda acende o alarme para um terceiro membro, para
  quem volta numa sessão nova e para os apps até a 2.0.5; uma convidada
  nova, sem registro, não acende nada para ninguém, a 2.0.4 inclusive.
- **Entregas de apps 2.0.0** aparecem como «Confira» até a pessoa receber de
  novo a chave de um app 17 (num giro).
- **Sem fixar a raiz** (TOFU): um servidor que mostre a um membro novo uma
  lista inteira diferente, com raiz própria, só é pego comparando o código.
- **Uma entrega desfeita por uma corrida com o banimento** pode aparecer como
  sumida.
- O nome em `nome_para` é o que quem entregou via: um apelido trocado depois
  não muda a entrada.

## O que a interface diz

Em linguagem simples (o glossário da interface nova), num servidor cego:

- «**Servidor cego.** O que vocês escrevem, mandam, falam e mostram fica
  trancado com uma chave que só quem está no grupo tem. Quem cuida da máquina
  não consegue ler.»
- «**O que ele ainda vê:** quem está conectado, de que endereço, quando, e o
  tamanho do que passa. Não vê o conteúdo.»
- «**Ainda sem a chave.** Assim que alguém do grupo estiver conectado, as
  mensagens abrem sozinhas.» — no lugar de cada mensagem que não abre.

## Consequências

- O operador de uma VPS deixa de ser alguém em quem é preciso confiar o
  conteúdo; continua sendo alguém em quem se confia a disponibilidade e os
  metadados.
- O servidor não consegue moderar o que não lê. Moderar volta a ser coisa de
  pessoas (cargos, remover mensagem, banir), que continua funcionando.
- Mods que leem mensagens no servidor não rodam num servidor cego (recusados
  na carga, com o motivo).
- Perder todos os apps que têm a chave é perder o histórico: o servidor não tem
  como devolver. É o preço de ele não ter a chave, e a interface diz isso ao
  dono na criação.
- O texto de uma mensagem cega cabe em até 3.000 bytes, não 4 KiB.
- Testes que prendem a promessa: o texto enviado **não aparece** em nenhum
  byte do SQLite (com o WAL) nem da pasta de anexos; o giro tira quem saiu; a
  entrada com o dono desligado; a voz e a tela passam cifradas pelo servidor.
