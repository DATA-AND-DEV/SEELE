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
  mesma época. **Na 2.0 é só isso.** A lista «quem tem a chave», que mostraria
  a todos quem recebeu a chave da época (com a impressão de cada um), é
  trabalho futuro: o app não a mostra, e o fio do 16 não leva a ninguém além de
  quem sela a relação de quem recebeu (`CegoGire` e `CegoFaltaChave` vão só a
  quem entrega; `CegoChaves` leva só os envelopes da própria pessoa). Sem ela,
  um `seeled` adulterado que ponha alguém no grupo não é percebido pelos
  membros. Uma transparência de chaves de verdade fica para depois dela.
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

### O banco

Migração embutida (como todas): `config` ganha `cego`, `cego_grupo`,
`cego_epoca`, `cego_giro_pendente` e `cego_proximo_remetente`; tabelas
`cego_envelopes (epoca, pessoa, selado)`, `cego_materiais (pessoa, material)`
e `cego_convites (token, envelope)`. As mensagens ficam em `mensagens.body`,
como `cego1:…`; os anexos, como os blobs cifrados, na pasta de sempre.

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
