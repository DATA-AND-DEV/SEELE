# Assinatura e atualização — o passo a passo

Este documento é para uma pessoa, uma vez. Nada aqui se faz duas vezes, e é por
isso que está escrito: quem fizer isso não vai lembrar dos detalhes daqui a seis
meses, e quem herdar o projeto nunca os soube.

**Tudo o que está aqui é opcional.** Enquanto nada disto for feito, o repositório
compila, o `release.yml` roda, e a página de release sai como sempre saiu: um
instalador por sistema, para baixar à mão, com os avisos do sistema operacional
que as `NOTAS-DE-RELEASE.md` explicam. O que falta sem isto é o botão de
atualizar e o silêncio do SmartScreen.

---

## O que o botão de atualizar diz quando não dá, e por quê

São sete respostas possíveis, e na tela cada uma é **uma frase** — o estado, e o
que fazer. O porquê fica aqui, porque ele não muda o que a pessoa faz e cabia
mal embaixo de um botão.

Duas delas mandam **não** tentar de novo, e as duas são as que mais custam se
alguém insistir:

| A tela diz | O que houve | Por que não adianta insistir |
|---|---|---|
| «este SEELE saiu sem chave de atualização» | Este executável foi compilado antes de a chave do projeto existir, ou saiu do código-fonte na sua máquina | Não há chave dentro dele para conferir pacote nenhum. Não é defeito, e nenhuma versão futura conserta **este** binário: baixe o instalador novo da página de releases |
| «o pacote baixado não foi assinado por este projeto» | O pacote chegou inteiro e a assinatura não é a nossa | Apertar de novo baixa o mesmo pacote da mesma origem. Baixe da página de releases, e — se o SEELE que você está atualizando veio de outro lugar — confira com quem o hospedou de onde ele veio |

As outras cinco:

| A tela diz | O que houve |
|---|---|
| «não consegui perguntar se há versão nova» | A rede falhou, ou a página de releases respondeu algo que o app não entendeu. Nada foi baixado. Tentar de novo faz sentido |
| «ainda não há versão publicada para baixar» | A rede **funcionou**. A página respondeu, e não há nela nenhum release com manifesto de atualização. Enquanto não sair um por este caminho, este app é o mais recente que existe |
| «há versão nova, mas não para este sistema nem para este processador» | O release existe e não traz pacote para este sistema operacional ou esta arquitetura |
| «a troca dos arquivos falhou» | O pacote chegou inteiro e conferido, e a substituição dos arquivos não completou. Quase sempre é outra cópia do SEELE aberta |
| «não há versão nova escolhida para instalar» | Instalar sempre instala o que a última procura encontrou, e não houve procura |

**A diferença entre as duas primeiras da segunda tabela é a que este projeto
errou uma vez**, e vale escrever: o botão dizia «a página não respondeu» sobre
uma página que tinha respondido perfeitamente. Mandar conferir a conexão é
mandar procurar defeito onde não há. São variantes separadas por isso.

**Só uma das sete fala em «meia instalação»**, a da troca de arquivos, e é a
única em que ela poderia existir. Nas outras seis nada instalado chega a ser
tocado: o pacote é baixado inteiro para a memória e a assinatura é conferida
**antes** do primeiro arquivo. Rede que cai, download truncado, pacote
adulterado — os três terminam com o app exatamente como estava, e uma frase que
tranquilizasse sobre isso estaria inventando o susto que ela vem acalmar.

---

## São duas assinaturas, e elas não se substituem

Confundir as duas é o erro que faz o trabalho todo parecer redundante.

| | quem confere | o que ela responde | sem ela |
|---|---|---|---|
| **do sistema operacional** | Windows e macOS, na hora de abrir | «quem produziu este arquivo?» | o SmartScreen reclama e o Smart App Control **bloqueia** |
| **do projeto** | o próprio SEELE, na hora de atualizar | «este pacote veio de vocês?» | o botão de atualizar não existe |

Um instalador com assinatura Authenticode perfeita continua sendo **qualquer**
instalador: é o `latest.json` que diz qual baixar, e é a assinatura do projeto
que impede que ele aponte para outro. As duas são necessárias e nenhuma cobre o
buraco da outra. ADR 0026.

**Faça a do projeto primeiro.** Ela é gratuita, leva cinco minutos, e é a que
resolve a queixa que custou um teste real — as duas máquinas em versões
diferentes.

### E no Windows são três defesas, não uma

Este documento dizia «SmartScreen» em todo lugar, como se fosse uma coisa só.
Não é, e a diferença decide se assinar é conforto ou se é o que torna o programa
instalável. A pergunta veio de quem estava pagando a conta, o que é a hora certa
de ela vir.

| | o que faz | assinar resolve? |
|---|---|---|
| **SmartScreen** | avisa: «O Windows protegeu o computador» | **sim**, e há contorno sem assinar — *Mais informações → Executar assim mesmo* |
| **Smart App Control** | **impede a execução**, e não oferece «executar assim mesmo» | **sim, e é a única saída** |
| **Defender Antivírus** | varre em busca de malware | **não.** Se ele acusar, é falso positivo, e o caminho é submeter a amostra à Microsoft |

O **Smart App Control** é o que mais surpreende, e foi o que apareceu no primeiro
teste com máquina de outra pessoa. Ele é do Windows 11, só liga em instalação
limpa, e passa um tempo em avaliação antes de se ligar sozinho — então duas
máquinas iguais se comportam diferente e ninguém entende por quê. Quando está
ligado não há caixa a dispensar: o programa não abre.

Uma consequência prática: **desligar o Smart App Control é caminho sem volta.**
Depois de desligado, só reinstalando o Windows para religá-lo. Não é conselho a
dar a quem só queria conversar com um amigo — o que se dá é um instalador
assinado.

E vale dizer o que a assinatura **não** compra: reputação é acumulada, então um
certificado novo pode continuar tomando aviso do SmartScreen nas primeiras
instalações, até o serviço ver o arquivo circular. O Smart App Control é o caso
em que a assinatura vale imediatamente.

---

## Parte 1 — a chave do projeto (grátis, cinco minutos)

É uma chave `minisign`. O `cargo tauri` a gera.

```sh
cargo install tauri-cli --version "^2" --locked   # se ainda não tiver
mkdir -p ~/.tauri
cargo tauri signer generate -w ~/.tauri/seele.key
```

Ele pede uma senha. **Use uma**, e guarde-a onde guarda as outras — o modo sem
senha existe para automação e não é o seu caso. No fim ficam dois arquivos:

- `~/.tauri/seele.key` — a privada. Nunca entra no repositório.
- `~/.tauri/seele.key.pub` — a pública. Vai para o repositório, em texto claro.

### 1.1 — a pública vai para o `tauri.conf.json`

Abra `~/.tauri/seele.key.pub`. É uma única linha em base64. Cole-a em
`apps/seele-app/tauri.conf.json`, no lugar da string vazia:

```json
  "plugins": {
    "updater": {
      "endpoints": [
        "https://github.com/DATA-AND-DEV/SEELE-RELEASES/releases/latest/download/latest.json"
      ],
      "pubkey": "COLE-A-LINHA-AQUI",
```

**Cuidado com o arquivo:** ele não pode ganhar BOM. Se editar no Bloco de Notas
do Windows, salve como "UTF-8" e não como "UTF-8 com BOM" — o analisador do Tauri
recusa o arquivo e a mensagem que ele dá (`expected value at line 1 column 1`)
não parece ter nada a ver.

Comite essa mudança. A chave pública é pública; é isso que ela é.

### 1.2 — a privada vira segredo do repositório

Em **Settings → Secrets and variables → Actions → New repository secret**:

| segredo | conteúdo |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | o conteúdo **inteiro** de `~/.tauri/seele.key`, copiado e colado |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | a senha que você escolheu |

O conteúdo do arquivo, e não o caminho dele: o runner não tem o seu disco.

### 1.3 — guarde a privada onde você não a perca

Escrito sem rodeio, porque é a única parte irreversível deste documento:

> **Se você perder a chave privada ou a senha, ninguém que já instalou o SEELE
> vai conseguir atualizar de novo.** Não há como rotacionar a chave para quem já
> está instalado: o app confere contra a chave que foi compilada dentro dele. A
> saída é publicar uma versão com a chave nova e pedir a cada pessoa que baixe e
> instale à mão — exatamente o problema que este trabalho existe para acabar.

Duas cópias, em lugares que não falham juntos. Um gerenciador de senhas e um
papel guardado servem.

### 1.4 — conferir

Rode o workflow **Release** pela aba Actions, com uma versão de teste
(`0.0.1`, por exemplo). Nos registros do job de cada sistema você deve ver a CLI
do Tauri dizendo `Finished 1 updater signature at:` e, no job `publicar`, o
`latest.json` impresso inteiro. Se ele não aparecer, o passo `Manifesto de
atualização` diz por quê.

O rascunho fica em Releases, não publicado. **Enquanto ele não for publicado à
mão, nenhum app do mundo o enxerga** — `releases/latest` só conta releases
publicados e que não sejam pré-lançamento. É de propósito: a decisão de lançar
continua sendo de uma pessoa.

---

## Parte 2 — assinatura do Windows (Azure Artifact Signing)

O nome mudou: o serviço se chamava **Azure Trusted Signing** e agora é **Azure
Artifact Signing**. É o mesmo produto, e é o único caminho barato para uma
assinatura que o SmartScreen aceite — na ordem de dez dólares por mês, sem token
físico, com o certificado ficando na nuvem da Microsoft.

A alternativa é um certificado OV ou EV de autoridade comum: entre 200 e 600
dólares por ano, e o EV exige um token USB que não entra num runner do GitHub.

**Conte com alguns dias**, não com uma tarde: a validação de identidade é feita
por gente.

### 2.1 — antes de começar

- Uma assinatura do Azure com cartão cadastrado.
- **Identidade validável.** Como pessoa física, a Microsoft pede três anos de
  histórico verificável (documento, endereço, presença pública). Como empresa,
  pede CNPJ e um número D-U-N-S. A validação individual costuma ser a que trava.

### 2.2 — criar a conta de assinatura

No portal do Azure:

1. **Create a resource** → procure por **Trusted Signing** (ou **Artifact
   Signing**) → **Create**.
2. Escolha um grupo de recursos, um nome para a conta e uma região. **Anote a
   região**: ela decide o endereço do serviço, que é `https://<região>.codesigning.azure.net`
   — por exemplo `https://eus.codesigning.azure.net` para East US.
3. Plano: o **Basic** basta para este volume.

### 2.3 — validar a identidade

Dentro da conta criada, **Identity validations** → **New identity validation**.
Preencha exatamente como consta nos documentos: um espaço a mais no nome da
empresa reprova. Envie e espere.

O nome que você põe aqui é o que o Windows vai mostrar como publicador do
instalador. Escolha pensando em quem vai ler o aviso.

### 2.4 — criar o perfil de certificado

Depois de a validação passar: **Certificate profiles** → **New certificate
profile** → tipo **Public Trust**. Dê um nome e anote-o.

### 2.5 — criar a identidade que o CI usa

O runner precisa entrar no Azure sozinho. Isso é um **app registration** no
Microsoft Entra ID:

1. **Entra ID** → **App registrations** → **New registration**. Nome livre.
   Anote o **Application (client) ID** e o **Directory (tenant) ID**.
2. Dentro dele, **Certificates & secrets** → **New client secret**. **Copie o
   valor agora**: o portal não o mostra de novo. Anote também a validade — um
   segredo que expira derruba a assinatura sem aviso, e a data é a única coisa
   deste documento que tem prazo.
3. Volte à conta de assinatura → **Access control (IAM)** → **Add role
   assignment** → o papel cujo nome termina em **Certificate Profile Signer**
   (a Microsoft o chamava de "Trusted Signing Certificate Profile Signer" antes
   da troca de nome do serviço) → atribua ao app registration criado.

O passo 3 é o que costuma faltar: sem ele o app registration existe, autentica, e
recebe "acesso negado" na hora de assinar.

### 2.6 — os seis segredos

Em **Settings → Secrets and variables → Actions**:

| segredo | onde estava |
|---|---|
| `AZURE_ENDPOINT` | `https://<região>.codesigning.azure.net`, do passo 2.2 |
| `AZURE_ARTIFACT_SIGNING_ACCOUNT` | o nome da conta, do passo 2.2 |
| `AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE` | o nome do perfil, do passo 2.4 |
| `AZURE_CLIENT_ID` | Application (client) ID, do passo 2.5 |
| `AZURE_CLIENT_SECRET` | o valor do client secret, do passo 2.5 |
| `AZURE_TENANT_ID` | Directory (tenant) ID, do passo 2.5 |

**Os três primeiros juntos ou nenhum.** Com apenas parte deles, o workflow avisa
e sai sem assinar, em vez de quebrar no fim do build.

### 2.7 — o que esperar

Assinado, o instalador para de ser "publicador desconhecido". O SmartScreen pode
ainda mostrar o aviso nas primeiras semanas: ele também pesa reputação, e
reputação se acumula com downloads. O que a assinatura garante é que a reputação
passa a se acumular **na sua identidade**, em vez de recomeçar do zero a cada
versão — que é a situação de hoje.

---

## Parte 3 — assinatura do macOS (Apple)

Esta parte o `release.yml` já esperava antes deste trabalho; os segredos estão lá
desde então. Resumo do que preencher:

1. Conta paga no **Apple Developer Program** (99 dólares por ano).
2. Certificado **Developer ID Application** — criado no portal, instalado no
   Chaveiro, exportado como `.p12` com senha.
3. `base64 -i certificado.p12 | pbcopy` → é isso que vai no segredo.
4. Uma **senha específica de app** em appleid.apple.com, para a notarização.

| segredo | conteúdo |
|---|---|
| `APPLE_CERTIFICATE` | o `.p12` em base64 |
| `APPLE_CERTIFICATE_PASSWORD` | a senha da exportação |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: Nome (TEAMID)`, como aparece no Chaveiro |
| `APPLE_ID` | o e-mail da conta |
| `APPLE_PASSWORD` | a senha específica de app |
| `APPLE_TEAM_ID` | o identificador de dez caracteres |

### Com a conta paga, empacotando à mão: `SEELE_MAC_ASSINATURA=oficial`

A partir da 2.0.7, `empacotar/macos.sh` e `empacotar/publicar.sh` têm um fluxo
oficial, ligado só por ambiente (nada disto fica no repositório):

```sh
export SEELE_MAC_ASSINATURA=oficial
export APPLE_SIGNING_IDENTITY='Developer ID Application: <nome> (<time>)'   # ou o SHA-1
export SEELE_MAC_TIME=<time>
export SEELE_MAC_PERFIL_NOTARIZACAO=<perfil>
```

O perfil é guardado uma vez no chaveiro, fora do chat:
`xcrun notarytool store-credentials <perfil> --apple-id <e-mail> --team-id <time>`
(pede a senha específica de app), ou com a chave de API do App Store Connect.

O fluxo **falha fechado**: sem a Developer ID válida do time (nome e OU), sem a
credencial de notarização, sem a chave do atualizador ou sem `minisign`, para
antes de compilar. A ordem é a que a auditoria da 2.0.7 pediu, e está no
cabeçalho do `macos.sh`: o app é reassinado de dentro para fora com hardened
runtime e carimbo seguro, notarizado e grampeado; só então sai o tar do
atualizador, assinado com a chave de sempre; o DMG sai do mesmo app, assinado,
notarizado e grampeado; tudo é conferido de novo no tar extraído e no DMG
montado; e o `publicar.sh` confere o par tar/`.sig` com a chave pública dos
clientes antes do `latest.json` e do `SHA256SUMS`.

**Primeiro o que é local, depois a Apple, depois os efeitos.** A identidade, o
time (no nome e no OU do certificado), o perfil nomeado, a chave do atualizador
e o `minisign` são conferidos sem rede. Só então vem a primeira conversa com a
Apple: `notarytool history`, que só lê o histórico e prova a credencial. No
`publicar.sh`, as duas conferências (chave e identidade) vêm antes do ponto de
encontro e do preflight, que falam com a rede, e antes da limpeza de `entrega/`,
que apaga arquivos.

**O Mac vai à Apple em três envios** (`notarytool submit --wait`), nesta ordem:

| Envio | O que vai | Depois do aceite |
|---|---|---|
| 1 | o `SEELE.app`, num ZIP do `ditto` | grampo no app; o tar do atualizador sai dele |
| 2 | o DMG, como está | grampo no DMG |
| 3 | o `seeled` avulso da CLI (`seele-cli-<versão>-macos.tar.gz`), num ZIP | nenhum: binário solto não leva grampo, e o Gatekeeper confere o tíquete pela rede |

Em cada envio, o registro do serviço (`notarytool log <id>`) **tem de baixar e
conferir**: o `jobId` daquele envio, `status` Accepted, o SHA-256 do arquivo
enviado (obrigatório: sem ele, vazio ou diferente, para) e nenhum problema que
não seja `warning` (`error`, gravidade ausente ou desconhecida: para). Sem o
registro, ou com ele discordando, o fluxo para antes do grampo. Os avisos são
contados e mostrados. Os registros ficam em
`target/release/bundle/assinatura-oficial/registros/`.

O carimbo de tempo seguro é exigido no `oficial` em cada Mach-O, no app, no DMG
e no `seeled` avulso, sem variável de ambiente que o dispense. Só o `ensaio` com
identidade real deixa de pedir o carimbo, e isso vai por argumento da função de
conferência, não por ambiente.

`SEELE_MAC_ASSINATURA=ensaio` faz a mesma ordem sem falar com a Apple (ad-hoc,
ou a Developer ID sem carimbo, se posta) e deixa tudo em `entrega-ensaio/`, que
nenhum publicador lê.

**Publicar o macOS exige a escolha explícita** (decisão do Alexandre,
06/12/2026). O `publicar.sh` só segue com uma destas duas, escritas assim:

| Valor | O que é |
|---|---|
| `SEELE_MAC_ASSINATURA=oficial` | a distribuição: Developer ID do time, hardened runtime, carimbo seguro, notarização e grampo |
| `SEELE_MAC_ASSINATURA=local` | **não oficial**, de propósito: certificado «SEELE Assinatura» ou ad-hoc, sem notarização; o Gatekeeper recusa o pacote baixado |

Ausente, vazia ou com qualquer outro valor (maiúsculas e espaços inclusive: o
valor não é normalizado), o `publicar.sh` para logo depois de conferir a versão,
antes da rede, do ponto de encontro, do preflight, da limpeza de `entrega/`, do
SSH, do push e do release, e diz as duas escolhas. Vale também para o
`--conferir`. `ensaio` continua recusado.

**O que conta como «publicar o macOS» é o que vai ao release, e não o build
pedido.** A regra vale para todo artefato de Mac — o DMG, o tar do
atualizador, o `.sig` dele, o ZIP do app e o `seeled` da CLI
(`seele-cli-<versão>-macos.tar.gz`) —, compilado nesta execução **ou**
reaproveitado de `entrega/` por uma rodada anterior, com ou sem
`--pular macos`. O `publicar.sh` reconhece esses arquivos por uma lista só
(`e_artefato_do_mac`), a mesma na decisão do começo e na conferência antes do
envio, para que nenhum formato fique de fora. Com `oficial`, o pacote
reaproveitado passa pela conferência oficial inteira antes de qualquer efeito
(tar com `.sig` que confere com a pública dos clientes, DMG, app do tar e do
DMG com Developer ID do time, carimbo, tíquete grampeado e Gatekeeper, e o
`seeled` avulso com Developer ID, hardened runtime e carimbo), e um arquivo de
Mac fora desses quatro é recusado. Com `local`, ele sobe como está, com o
aviso de não oficial. Uma publicação sem nenhum artefato de Mac
(`--pular macos` e nada do Mac desta versão em `entrega/`) não pede a
variável.

**O release leva só anexos conhecidos** (validação do Snake do candidato
mínimo). O `publicar.sh` tem a lista fechada do que um release pode levar
(`anexos_conhecidos`): o que os empacotadores produzem e os instaladores e o
manifesto baixam — no Mac, o DMG, o tar do atualizador e o `.sig` dele, em
`aarch64` ou `x86_64`, a CLI e o ZIP do app da regra acima; no Windows, o
instalador, o portátil, os `.sig` deles e o zip da CLI; no Linux, o `.deb`, o
`.sig` dele e as CLIs; e o `latest.json` e o `SHA256SUMS`. Um arquivo de
`entrega/` com a versão no nome que não está na lista para a publicação antes
de qualquer efeito, dizendo qual é; o que chega depois (a transferência do
Windows, um build) para antes do GitHub. O nome é comparado exatamente: um
`SEELE_<versão>_aarch64.DMG` não é o DMG. A lista do que é do Mac
(`e_artefato_do_mac`) não distingue maiúsculas, e serve para dizer, na recusa,
que o arquivo parece do Mac.

**O envio usa o inventário aprovado, e não a pasta** (segunda validação do
Snake). Depois da última conferência, a lista do que está em `entrega/` fica
fixa (`INVENTARIO_APROVADO`). O `SHA256SUMS` e o laço de envio usam essa
lista, mais o `latest.json` e o próprio `SHA256SUMS`, que o envio gera. Se
`entrega/` tiver um arquivo a mais na hora do envio (criado depois das
conferências, por outro processo ou pelo manifesto), ou se um aprovado tiver
sumido, a publicação para antes de aquela casa falar com o GitHub. Publique a
partir de uma `entrega/` plana, exclusiva da rodada e sem links.

Em `entrega/` só vale arquivo regular. Um link simbólico (com qualquer nome,
inclusive oculto ou começado por dois pontos),
ou uma pasta ou outro tipo com a versão no nome ou com o nome de um anexo
gerado, para a publicação antes de qualquer efeito, e de novo antes do GitHub
se aparecer depois. O inventário aprovado só tem arquivos regulares.

**Os bytes enviados são os aprovados** (terceira validação do Snake). No
momento em que o inventário é fixado, o publicador copia cada arquivo para uma
pasta privada dele (`$TEMPORARIO/aprovados`, fora de `entrega/`, apagada no
sucesso, na falha e no Ctrl-C) e fixa a soma de cada cópia. **A conferência do
Mac que aprova o envio lê essa cópia, e não `entrega/`** (quarta validação):
no `oficial`, o tar, o `.sig`, o DMG e a CLI que passam pela assinatura, pelo
tíquete, pelo Gatekeeper e pelo par do atualizador são os da cópia; no `local`,
o `.sig` é conferido com o tar da cópia. A conferência de antes de qualquer
efeito, num Mac oficial reaproveitado, ainda lê `entrega/`, porque a cópia não
existe nessa hora; ela não aprova o envio, que depende da segunda. Depois da
conferência, os bytes da cópia têm de continuar os fixados, e os de `entrega/`
também. Daí em diante o manifesto lê a cópia e escreve nela o `latest.json`, e
o `SHA256SUMS` sai das somas fixadas. No envio, cada arquivo da cópia é lido
uma vez para a memória, a soma desses bytes é conferida com a fixada e, só se
bater, **esses bytes** vão ao `curl` por um tubo: o `curl` não reabre o
arquivo. Os bytes de `entrega/` são conferidos de novo antes de cada casa; uma
troca ali depois disso não chega ao release, porque o que sobe é a cópia.

O sucesso de cada casa exige o conjunto inteiro: ao fim do envio, o que subiu
tem de ser o inventário aprovado mais o `SHA256SUMS` e, quando a rodada prevê
manifesto, o `latest.json`; senão a publicação sai com erro, nomeando o que
faltou. **Esse conjunto é decidido uma vez, pelo inventário** (quarta
validação): a rodada prevê o `latest.json` quando o inventário tem um `.sig`
com o seu pacote ao lado, que é quando o `manifesto.py` o escreve. Previsto e
não gerado, ausente, ilegível ou com outros bytes no envio, interrompe com
erro que o nomeia; gerado sem estar previsto, também. A soma do `latest.json`
e a do `SHA256SUMS` são fixadas quando eles são gerados, e o envio confere os
dois como os pacotes. Uma rodada sem nenhum `.sig` (`--sem-assinatura`) sobe
sem `latest.json`, como antes.

O tar universal que o workflow do CI produz
(`SEELE_<versão>_universal.app.tar.gz` e o `.sig`) **não** está na lista: o
`publicar.sh` é o caminho sem o GitHub Actions, e levar a saída do CI a uma
retomada daqui não é um caminho previsto. Uma retomada com ele para antes de
qualquer efeito. O build desta máquina (`macos.sh`) escreve `aarch64` ou
`x86_64`, e esses estão na lista.

No `oficial`, todo `.sig` do atualizador do Mac em `entrega/` tem de casar com
um tar presente: um `.sig` de outra arquitetura, sem o tar dele, para a
conferência oficial. (O tar é um só, e o `.sig` dele confere com a pública
dos clientes.)

No `oficial` com o Mac pedido, o que já está em `entrega/` é decidido antes de
qualquer efeito: o build substitui o DMG, o tar, o `.sig` e a CLI da
arquitetura desta máquina, e qualquer outro arquivo do Mac que já estava ali
(o ZIP do app, os de outra arquitetura) para a publicação antes da rede, da
limpeza, do SSH e do build.

O `macos.sh` sozinho (o build local) não mudou: sem a variável, ele continua no
`local` de sempre, **não oficial**, com o aviso em negrito.

Consequência conhecida: um roteiro que chame o `publicar.sh` deste ramo sem a
variável passa a parar ali. É o caso do `publicar-2.0.7.zsh` original, se o
preparo for levado ao ramo da entrega: ele precisa de
`export SEELE_MAC_ASSINATURA=local` (não oficial) antes de rodar. A variante
`publicar-2.0.7-assinatura-oficial.zsh` já exporta `oficial`.

O `tauri.conf.json` continua ad-hoc **sem** hardened runtime: os dois juntos não
guardam a permissão de gravar a tela (ver o teste
`o_build_ad_hoc_do_mac_nao_liga_o_hardened_runtime`). Quem liga o runtime é o
`macos.sh`, na configuração temporária, nos dois modos que reassinam. Os
direitos do app estão em `apps/seele-app/Entitlements.plist`, cada um com o
porquê; o `seeled` não leva nenhum.

**Não remova o `signingIdentity: "-"` do `tauri.conf.json` achando que ele foi
substituído.** Ele é assinatura ad-hoc, e é o que faz a permissão de microfone
grudar no macOS; o workflow o troca pela identidade de verdade quando o segredo
existe, e o mantém quando não existe. Sem ele — nem ad-hoc nem real — o macOS
pergunta pelo microfone a cada abertura e nunca lembra da resposta.

### Sem a conta paga: o certificado «SEELE Assinatura»

O ad-hoc segura a permissão **dentro** de uma versão, e não entre versões: o
requisito designado dele é o hash do código (`cdhash H"…"`), e cada versão tem
outro. Depois de atualizar, a gravação de tela aparece ligada nos Ajustes e não
vale (relato do dono em 05/12/2026, com a 2.0.5).

Sem pagar a Apple, o conserto é um certificado de assinatura de código
**autoassinado**, criado uma vez no chaveiro de login de quem publica, com a
chave privada não exportável:

```sh
zsh empacotar/certificado/criar-certificado-seele.zsh
```

(A mesma cópia fica em `SEELE-RELEASES/certificado/`.) Com ele no chaveiro,
`empacotar/macos.sh` e `empacotar/publicar.sh` assinam o `.app` e o `seeled` de
dentro com «SEELE Assinatura» sozinhos (`empacotar/assinatura-do-mac.sh`), e o
requisito passa a ser `identifier "tech.datadev.seele" and certificate root =
H"…"`, igual em todas as versões. Sem ele, o pacote sai ad-hoc com um AVISO em
negrito, antes do build e no fim. `APPLE_SIGNING_IDENTITY` continua mandando
quando posta.

Não vale para o Gatekeeper (a primeira abertura de um SEELE baixado continua
pelo «Abrir mesmo assim») e não vale no `release.yml`: o certificado nunca sai
do Mac de quem publica, então o CI continua ad-hoc. Na travessia (a primeira
versão assinada assim), o app oferece «Refazer a permissão» ao abrir
(`apps/seele-app/src/gravacao_de_tela.rs`).

---

## Empacotar à mão, com as chaves

Quando a cota de Actions acaba — já aconteceu —, `empacotar/` faz o mesmo.

### O caminho de um comando

`empacotar/publicar.sh` faz o `release.yml` inteiro a partir do Mac: os três
sistemas, o manifesto, as somas e o rascunho no Releases.

```sh
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/seele.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD='a senha'
export SEELE_GITHUB_TOKEN=…            # Contents: Read and write
export SEELE_WINDOWS_SSH=voce@windows  # docs/windows.md, seção 7

./empacotar/publicar.sh --conferir 0.1.2   # segundos: confere tudo e não compila
./empacotar/publicar.sh 0.1.2              # a rodada inteira, uma a duas horas
```

O Windows é alcançado por SSH, e **a chave privada não vai para o disco de lá**:
ela atravessa pela entrada padrão a cada empacotamento. Ligar o OpenSSH Server
naquela máquina é a seção 7 de `docs/windows.md`.

Rode o `--conferir` antes de sair da frente do computador. Ele responde em
segundos a pergunta que, sem ele, custa noventa minutos de Linux emulado para
ser respondida: está tudo no lugar para esta rodada terminar?

O que sai é um **rascunho**, e o que ele perde por não vir do CI está escrito na
saída do script e no corpo do release: não há atestado de procedência, e não há
como haver — `gh attestation verify` vai dizer que não encontrou atestado, e isso
é o esperado. As `NOTAS-DE-RELEASE.md` explicam isso a quem baixa.

### Os três, um de cada vez

Para rodar cada um por conta própria — ou quando um deles falhou e só ele precisa
ser refeito. Para que o pacote saia atualizável, exporte a chave antes:

```sh
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/seele.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD='a senha'

./empacotar/macos.sh 0.1.2
./empacotar/linux.sh 0.1.2
```

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~\.tauri\seele.key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = 'a senha'

.\empacotar\windows.ps1 -Versao 0.1.2
```

Depois de reunir os três sistemas na mesma pasta `entrega/`, monte o manifesto —
**este passo é o que o CI faria por você, e esquecê-lo deixa todo mundo sem
atualização até o release seguinte**:

```sh
python3 empacotar/manifesto.py entrega v0.1.2
```

Suba tudo o que estiver em `entrega/`, `latest.json` inclusive.

A assinatura do Windows pelo Azure **não** acontece no caminho manual: ela
depende do `signCommand` que só o workflow escreve. Um instalador feito à mão sai
sem ela, e é o comportamento certo — a alternativa seria pôr a credencial do
Azure na máquina de quem empacota.

---

## Resumo dos segredos

| segredo | para quê | sem ele |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | assina o pacote de atualização | não há botão de atualizar |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | abre a chave acima | idem |
| `AZURE_ENDPOINT` | assinatura do Windows | SmartScreen reclama |
| `AZURE_ARTIFACT_SIGNING_ACCOUNT` | idem | idem |
| `AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE` | idem | idem |
| `AZURE_CLIENT_ID` | o CI entra no Azure | idem |
| `AZURE_CLIENT_SECRET` | idem | idem |
| `AZURE_TENANT_ID` | idem | idem |
| `APPLE_CERTIFICATE` | assinatura do macOS | Gatekeeper reclama |
| `APPLE_CERTIFICATE_PASSWORD` | idem | idem |
| `APPLE_SIGNING_IDENTITY` | idem | idem |
| `APPLE_ID` | notarização | idem |
| `APPLE_PASSWORD` | idem | idem |
| `APPLE_TEAM_ID` | idem | idem |

Nenhum deles é obrigatório para o build passar. Todos entram vazios sem quebrar
nada — é a mesma regra em todos, e está num passo só do `release.yml`, o
«Gravar a versão e o que houver de credencial».
