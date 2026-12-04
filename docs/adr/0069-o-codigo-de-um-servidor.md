# 0069 — O código de um servidor, e o link curto que ele dá

Status: **aceito** · decidido por quem responde pelo projeto, depois do link
cortado numa conversa: um link curto por código, que sai da impressão digital
do servidor, e quem entra confere. Esta página registra a fundação (o código,
o link curto, o ponto e o servidor); a casca, a página e as telas vêm depois,
sobre ela.
Data: 2026-11-30
Sobre o [0060](0060-o-codigo-de-uma-pessoa.md) (o código de uma pessoa, que é
o molde), o [0062](0062-o-registro-assinado-no-ponto-de-encontro.md) e o
[0063](0063-a-linha-2-fala-webrtc.md) (o ponto de encontro, o sinal, e o `fp=`
que é a `a=fingerprint`) e o [0068](0068-a-conversa-pessoal-e-a-sala-pessoal.md)
(a impressão no `ATENDE` e no `AQUI` do sinal).
**Emenda** o [0006](0006-esquema-de-uri.md): mais uma forma de link, sem
endereço. **E emenda** o 0068 no item «o ponto a repassa só na resposta HTTP do
sinal, […] e só quando a marca chamada é de sala»: o repasse passa a valer para
qualquer marca.

## Contexto

O link de convite de um servidor guardado leva o endereço, o `alt=` com os
outros endereços, o `enc=` com o bilhete do ponto de encontro, o `fp=` de 64
caracteres hexadecimais e o `v=`. Foi relatado que ele foi cortado numa
conversa, e o amigo não entrou. Um link desse tamanho é frágil em todo lugar
que quebra linha, encurta ou esconde o fim de uma mensagem.

O código de uma pessoa (0060) já resolveu o mesmo problema para a sala
pessoal: uma forma curta da identidade, que dá para ditar e colar, e que quem
liga confere. Um servidor guardado também tem uma identidade estável — a
impressão do certificado longo, a mesma em toda abertura — e o ponto de
encontro já o acha pelas marcas que saem dela (`Marcas::do_servidor`).

## Decisão

### A forma, congelada para sempre

Mora em `crates/seele-proto/src/codigo_do_servidor.rs`, que é **o único lugar**
que deriva, formata, lê e confere um código de servidor.

- **Derivação:** os **primeiros 95 bits da impressão digital** do servidor (o
  SHA-256 do DER do certificado longo, os mesmos 32 bytes do `fp=`), em 19
  símbolos de base32 Crockford.
- **Verificador:** um 20º símbolo, por Luhn mod 32, o mesmo algoritmo do código
  de uma pessoa, do mesmo código (`codigo.rs`). Pega toda troca de um símbolo e
  toda inversão de dois vizinhos, **exceto a do par de valores 0 e 31**. Um
  teste afirma essa exceção em todas as posições.
- **Exibição:** `XXXXX-XXXXX-XXXXX-XXXXX`. Quatro grupos de **cinco**: é o que o
  distingue, à vista, do código de uma pessoa, que são quatro de quatro.
- **Leitura:** a do código de uma pessoa — maiúsculas ou minúsculas, sem hífen
  nem espaço; O vale 0, I e L valem 1; U é recusado — com exatamente 20
  símbolos. A regra é a mesma função nos dois códigos, e não uma cópia.
- **As marcas do quarto:** as de `Marcas::do_servidor` com a impressão inteira,
  ditas pelo código (`CodigoDoServidor::marcas`): os 16 caracteres
  hexadecimais **minúsculos** do começo da impressão, e `…e` e `…s`. Um teste
  confere as duas derivações uma contra a outra.
- **Os vetores** em `vetores-de-codigo-do-servidor.json`, conferidos por
  `crates/seele-proto/tests/vetores_de_codigo_do_servidor.rs` contra uma
  implementação de referência independente (e cinco deles, calculados fora do
  Rust, presos nos testes do módulo), **são o contrato**.

### Por que truncar a impressão, e não um hash novo dela

A impressão já é um hash do certificado. Truncá-la dá uma coisa que um hash
novo não daria: **os 64 primeiros bits do código são os 16 caracteres com que o
servidor já forma as marcas do quarto**. Quem tem só o código acha o servidor
no ponto sem verbo novo, sem registro novo e sem que o servidor saiba que
existe um código: ele continua se registrando pelo `MORA3` como sempre se
registrou. Um hash da impressão pediria um segundo par de marcas, e um segundo
registro de cada servidor.

### O link curto

Em `crates/seele-proto/src/uri.rs` (`LinkCurto`, `link_curto_do_texto`):

```text
https://seele.sh/#XXXXX-XXXXX-XXXXX-XXXXX?convite=<token>&room=<n>&v=<versão>
```

- A consulta é opcional e vai **dentro do fragmento**, como no link completo:
  o host da página nunca a recebe. Os campos têm as regras de sempre (o token no
  alfabeto dos convites, a sala um número, a versão só números separados por
  ponto, ignorada se não serve). Parâmetro desconhecido é ignorado.
- **Não leva endereço, `alt=`, `enc=` nem `fp=`.** E não leva a senha, pela
  razão do 0006; um teste falha se a escrita passar a levá-la.
- **A desambiguação:** um fragmento que **não** traz `fp=` e cuja parte antes
  do `?` (sem a barra final) é **candidata a código** — só letras, números,
  hífen e espaço, sem `.`, `:`, `[` nem `]`, com pelo menos dez símbolos — é
  um link curto. Com `fp=`, é o convite de sempre, de um servidor cujo nome de
  máquina parece um código. A leitura do link curto devolve «não é link curto»
  para todo o resto, e um erro de código quando o candidato não é um código:
  símbolos a menos (o link cortado na conversa, que é o caso que motivou esta
  decisão), um caractere fora do alfabeto, ou o verificador que não fecha.
  Alargar o reconhecimento não muda o que entra: na forma `https` todo
  convite legítimo traz `fp=`, e um fragmento sem ele já era recusado; muda a
  frase, que deixa de ser «sem impressão digital». Sem consulta, a pontuação
  que um chat cola no fim (`.`, `,`, `;`, `:`, `!`, `?`, `)`, `]`, `}`, `>`,
  aspas) sai antes da leitura. As regras de origem (a aposentada, outra
  origem, a consulta antes do `#`) valem igual.
- **`analisar` e `analisar_no_navegador` não mudam** para os links que já
  existem, e para eles um link curto continua sendo um convite sem `fp=`,
  recusado como sempre. Quem quer o link curto pergunta por ele antes.
- ~~**Não há forma `seele://` para o código de um servidor.**~~ **Mudou em
  30/11/2026**: há o convite curto `seele://CÓDIGO` (ver «Emenda de
  30/11/2026: o convite curto», abaixo).

**Emenda ao 0006**: é mais uma forma de link, e a primeira sem endereço. O que
o 0006 diz sobre a senha e sobre o parâmetro desconhecido vale para ela.

### O que o ponto de encontro passa a entregar

Até aqui o ponto repassava a impressão do `ATENDE` no `AQUI` do sinal **só
para uma marca de sala** (0068). Agora repassa **para qualquer marca**, e o
servidor guardado diz no `ATENDE` a impressão do certificado longo dele (a do
`fp=`, que é a `a=fingerprint`, 0063).

**O fio não muda** (0058): a segunda linha `DTLS <impressão>` do `ATENDE` e o
terceiro campo do `AQUI` do sinal já existiam. O `AQUI` do ENC/3 por UDP
continua sem ela; quem liga por UDP confere o certificado que o DTLS mostra.
O datagrama de duas linhas cabe nos 384 bytes do ENC/3 com o maior `ATENDE`
possível, e um teste o confere com a marca de um servidor.

Em palavras: **o ponto passa a entregar a impressão inteira de um servidor a
quem já sabe as marcas dele**. Quem sabe as marcas já sabia que o servidor
estava no ar, e onde; agora sabe também a impressão, que de todo modo vai no
link completo e no aperto de mão. O ponto **continua sem decidir confiança**: é
pista, e não prova. Quem liga confere os 95 bits da impressão contra o código,
e escreve a impressão inteira como a do DTLS, que recusa outro certificado.

## Força

- Achar um certificado cuja impressão tenha os mesmos 95 primeiros bits custa
  cerca de **2^95** gerações de certificado. Contra qualquer um de N códigos no
  ar, **2^95/N**.
- Quem ocupa as marcas de um servidor (os 64 primeiros bits) e diz outra
  impressão é pego pela conferência do código. Quem diz a impressão certa sem
  ter o certificado dela passa na conferência e cai no DTLS: o prejuízo é «não
  entra». Os dois casos estão provados de ponta a ponta em
  `crates/seele-conformance/tests/codigo_do_servidor.rs`.
- **A fundação não fixa a impressão; quem abre o link curto fixa.** Na
  **primeira** entrada pelo código, a barreira é a de 95 bits mais o DTLS
  preso à impressão conferida: quem não tem um certificado com aqueles 95 bits
  não passa da conferência, e quem diz a impressão certa sem o certificado
  dela não passa do DTLS. Depois dela, a impressão inteira fica guardada, e as
  voltas conferem 256 bits, como as de um link completo:
  - **no app**, o primeiro contato conferido pelo código grava o pino da
    impressão inteira sob o alvo `#CÓDIGO` (`client::conferir_quem_atendeu`), e
    a lista de servidores guarda a impressão sob o mesmo alvo
    (`seele_ffi::impressao_a_guardar` e `impressao_do_codigo_a_guardar`); a
    volta confere a guardada (`Esperada::Certificado`) e o pino, e uma
    guardada que o código recusa não é usada nem regravada;
  - **na página**, o servidor fica guardado pela impressão que o código
    conferiu, com o código ao lado, e a volta exige que o `AQUI` diga essa
    mesma impressão (`rtc-web.js`).

  Provado de ponta a ponta no app em
  `crates/seele-conformance/tests/entrar_pelo_codigo_do_servidor.rs`.

## Limites

- **Só no ponto de produção.** O código não carrega ponto nenhum, e o link
  curto é sempre `https://seele.sh/#…`: a página dessa origem pergunta ao
  `PONTO_PADRAO`, e a nenhum outro. Por isso o link curto só é oferecido a um
  servidor registrado no `PONTO_PADRAO`, sem ler o `$SEELE_ENCONTRO` de quem
  hospeda: um servidor registrado noutro ponto, escolhido pela variável, não
  tem link curto (`Hospedagem::link_curto` diz `ForaDoPontoPadrao`).
- **O link curto oferecido é um instantâneo do registro.** Ele diz que o
  servidor estava registrado quando o link foi pedido. Se o ponto cair depois
  e a renovação do registro falhar, o link continua sendo oferecido, e quem o
  abrir não acha ninguém até o registro voltar.
- **Um servidor guardado com IPv4 global na placa não tem código que o ache.**
  Ele não se registra no ponto, de propósito (`alcance.rs`, «um servidor
  guardado com IPv4 global não paga o ponto»), e esta decisão não muda isso:
  não se dá um terceiro a quem não precisa. Para ele o link completo continua
  valendo. O mesmo vale para quem desligou o degrau 4, e para o ponto que
  recusou ou não respondeu. **Emendado em 04/12/2026 pelo
  [0079](0079-o-servidor-de-vps-se-anuncia-no-ponto.md)**: o `seeled` com
  `--anunciar` (a frota, o `install.sh` e o Docker) se registra no ponto
  mesmo com IPv4 global, e o código e o nome o acham.
- **A página depende de um ponto já atualizado.** Diante de um ponto de antes
  desta decisão, o `AQUI` do sinal de um servidor guardado vem sem a
  impressão, e quem só tem o código não tem contra o que fechar o DTLS: não
  entra pelo link curto (o link completo continua entrando). Por isso o ponto
  novo tem de estar no ar antes de a casca passar a mandar links curtos.
- **Uma página anterior ao commit `56860fd4`** (toda página de antes da 1.0;
  as publicadas são a v0.19.5 e a v0.19.6) não lê o `AQUI` do sinal com três
  campos. Não há service worker: ela só chega a rodar por cache HTTP ou numa
  aba que ficou aberta. Se ela chamar, por um ponto atualizado, um servidor
  guardado desta versão, recebe o campo a mais e não entra **quando só o ponto
  alcança o servidor**; com um endereço direto no convite ela ainda entra por
  ele. Era o motivo de o 0068 repassar a impressão só para as salas. A v1.0.0,
  a v1.1.0 e a v1.1.1 leem os dois formatos. **Nenhum app nativo é afetado**:
  o `AQUI` do ENC/3 por UDP não mudou.
- **O código não muda enquanto a identidade do servidor não mudar.** Trocar o
  certificado (um banco novo) dá outro código, e o antigo deixa de achar o
  servidor.

## O link completo continua

O link completo (`seele://…` e `https://seele.sh/#<endereço>…&fp=…`) continua
existindo, continua sendo o que funciona sem ponto de encontro nenhum, e é a
reserva de todo caso dos limites acima.

## Não decidido

~~**O nome personalizado pago** — um apelido que aponte para um código. Pediria
um registro persistente de `apelido → código`, que hoje não existe: o SEELE não
tem conta, nem pagamento, nem armazenamento de nada além do quarto em memória.
E mudaria a natureza da conferência: na primeira visita, quem abre um apelido
confiaria no registro, e não num código que ele próprio confere. Fica para uma
decisão própria.~~ **Decidido em 03/12/2026**: o convite por nome
`seele://nome` (ver «Emenda de 03/12/2026: o convite por nome», abaixo). O
registro passou a existir no serviço de contas, e a conferência muda como esta
página previa: na primeira visita, quem abre um nome confia na assinatura do
serviço sobre `nome → código`, e daí em diante no código, como sempre.

## Alternativas

1. **Um hash da impressão, em vez de truncá-la.** Recusada: pediria marcas
   novas e um segundo registro de cada servidor no ponto, para a mesma força.
2. **Menos bits, para um código de quatro grupos de quatro.** Recusada: o código
   de uma pessoa já tem essa forma, e os dois precisam se distinguir à vista. E
   95 bits contra 75 aumentam a margem justamente no caso que não tem o pino de
   uma primeira ligação a dois.
3. **Um encurtador de link num serviço nosso.** Recusada: guardaria o link
   inteiro, com o endereço de quem hospeda, num servidor central, e quem
   abrisse confiaria nele.
4. **Uma forma `seele://` para o código.** Recusada na decisão original — o
   link `https` já servia ao app e ao navegador, e um terceiro formato seria
   mais uma coisa a classificar num texto colado — e **aceita na emenda de
   30/11/2026** (abaixo), quando o dono viu a tela de compartilhar.

## Emenda de 30/11/2026: o convite curto `seele://CÓDIGO`

Decidida por quem responde pelo projeto, depois de ver a tela de
compartilhar com o link curto só do navegador: «o link curto também deveria
estar no convite, não só para o navegador» e «deveria ser
seele://{código-encurtado}».

**O que muda.** O convite do app também fica curto:

```text
seele://XXXXX-XXXXX-XXXXX-XXXXX?convite=<token>&room=<n>&v=<versão>
```

É o mesmo `LinkCurto`, escrito por `LinkCurto::link_do_app` e lido por
`uri::convite_curto_do_texto` (que `link_curto_do_texto` chama), num lugar só,
com a consulta do link curto (o `convite=`, o `room=` e o `v=`; parâmetro
desconhecido é ignorado; a senha nunca vem, pelo 0006). Quem hospeda o
recebe nas mesmas condições do link curto (`Hospedagem::convite_curto`, com
o mesmo `SemLinkCurto`), e a tela de compartilhar mostra o convite curto na
linha CONVITE e o link curto na NAVEGADOR, com o código sozinho para ditar e
os completos de reserva, à vista, logo abaixo.

**A regra que separa o convite curto de um convite comum**, estreita de
propósito:

- `seele://@CÓDIGO` continua sendo a sala pessoal (0060);
- com `.`, `[`, `]` ou `%` na autoridade, é **sempre** o convite de sempre;
- com `fp=`, `alt=` ou `enc=`, ou com porta (`seele://CÓDIGO:8383`): se a
  máquina, sem a porta, é um código **válido** (20 símbolos com o verificador
  certo, sem hífen ou na forma de exibição), é a **mistura de um código com um
  endereço**, recusada (`ErroDoLinkCurto::MisturaComEndereco`, com frase
  própria: «Este link mistura um código do servidor com outro endereço. Peça o
  link de novo a quem te mandou.»). Nenhum convite legítimo leva um código no
  lugar da máquina, e discá-lo seria mandar o código ao DNS como nome. Se a
  máquina não é um código válido, é o convite de sempre, como antes;
- sem separador, só 20 símbolos do alfabeto são código (com o verificador
  errado, código com erro); outro tamanho, ou um `u`, é nome de máquina;
- com hífen, só a forma de exibição (grupos de cinco, a regra do código solto,
  `codigo_do_servidor::na_forma_de_exibicao`) é código, com erro se o tamanho,
  um caractere ou o verificador não fecharem; fora dela, nome de máquina.

O que muda de leitura em relação a antes: um `seele://<nome>` sem `fp=` e sem
porta cujo nome é um rótulo só, sem `u`, com exatamente 20 letras e números,
ou em quatro ou mais grupos de cinco separados por hífen. Antes era um convite
sem impressão para essa máquina; hoje é o código de um servidor. E um
`seele://<código válido>` com `fp=`, `alt=`, `enc=` ou porta: antes era um
convite para uma máquina com esse nome; hoje é recusado como mistura (revisão
de 30/11/2026). `analisar` não muda: para ele, `seele://CÓDIGO` continua sendo
esse convite sem impressão, e quem quer o convite curto pergunta antes. Quem
garante que nenhum convite com endereço vira código que abre são o alvo de
fuzz `uri` e as sementes `convite_curto*` (`convite_curto_misturado` entre
elas).

**Uma versão anterior ao código não recebe o convite curto.** O launcher
(ADR 0046) confere o link antes de passá-lo a outra versão: um link curto que
não abre é recusado com a frase do motivo, e um cujo `v=` é de uma linha
anterior à primeira que entra por código (`PRIMEIRA_LINHA_QUE_ENTRA_POR_CODIGO`,
a 2, em `apps/seele-app/src/versoes.rs`) é recusado com «Esta versão do SEELE
não entra por código. Peça o convite completo a quem te mandou.». A conta é
pela linha, e não pela versão: uma versão da linha 2 de antes desta emenda,
escolhida à mão, ainda leria o convite curto como nome de máquina.

**O que não muda**: o código (a derivação, o verificador, a exibição, a
leitura, os vetores, que só ganharam convites curtos à parte), as marcas, o
ponto padrão, o fio (0058) e a conferência do certificado, de 95 bits na
primeira entrada e da impressão inteira daí em diante.

**Como o `seele://` chega ao app.** Não há registro do esquema `seele://` no
sistema: nem `CFBundleURLTypes` no macOS, nem o plugin de deep link do Tauri,
nem os `deep_link_protocols` do instalador do Windows. O link chega colado em
CONECTAR (`ler_entrada`, `analisar_convite`) ou pelo `--entrar` que o
launcher passa a outra versão (ADR 0046), e os dois leem o convite curto.

## Emenda de 03/12/2026: o convite por nome `seele://nome`

Decidida por quem responde pelo projeto no desenho de hospedagem, nomes e
Premium (`docs/superpowers/specs/2026-12-03-hospedagem-nomes-e-premium-design.md`,
pedaços B e F): o **nome personalizado** é opcional, incluído no Premium e
pago à parte por quem não é Premium, e aponta para o código de um servidor.

```text
seele://serginho?convite=<token>&room=<n>&v=<versão>
```

**Onde mora.** A forma do nome (3 a 32 caracteres `[a-z0-9-]`, sem hífen nas
pontas, fora da lista de reservados, e nada que o convite curto leia como
código) é `NomeDoServidor::ler`, em
`crates/seele-proto/src/nome_do_servidor.rs`, a mesma função que o serviço de
contas usa para reservar. A leitura do link é
`uri::convite_por_nome_do_texto`, ao lado do convite curto, e escreve com
`LinkPorNome::link_do_app`. A consulta é a do link curto, lida e escrita pelo
mesmo código (o `convite=`, o `room=` e o `v=`; parâmetro desconhecido é
ignorado; a senha nunca vem, pelo 0006).

**A regra que separa o nome de um convite comum**, lida **depois** da do
convite curto, e estreita de propósito:

- `seele://@…` continua sendo a sala pessoal (0060);
- o que `convite_curto_do_texto` reconhece — o código, o código com erro, a
  mistura de código e endereço — **nunca** é nome;
- com `fp=`, `alt=` ou `enc=` na consulta, é sempre o convite de sempre;
- com `.`, `:` (a porta), `[`, `]`, `%`, `@`, `/` ou qualquer caractere que não
  seja letra, número ou hífen na autoridade, é sempre o convite de sempre:
  `seele://casa.exemplo`, `seele://192.168.0.7`, `seele://[::1]:8383` e
  `seele://meupc:8383` não mudam;
- `localhost` não é nome (é reservado), nem os outros reservados;
- maiúsculas valem e viram minúsculas, como no DNS; a pontuação que um chat
  cola no fim sai antes da leitura, como no convite curto.

**O que muda de leitura**: um `seele://<rótulo>` sem ponto, sem porta e sem
`fp=`, `alt=` nem `enc=`, de 3 a 32 letras, números e hífens, que antes era um
convite sem impressão para a máquina `<rótulo>` da rede local. Quem quer a
máquina escreve a porta (`seele://meupc:8383`). `analisar` não muda: para ele,
`seele://serginho` continua sendo esse convite, e quem quer o nome pergunta
antes, como pelo convite curto. O alvo de fuzz `uri` garante que nenhum
convite com endereço vira nome, que nenhum texto é nome e código ao mesmo
tempo, e que o escrito volta igual; as sementes são `convite_por_nome` e
`convite_por_nome_com_porta`.

**Como o nome abre.** Quem abre:

1. pergunta ao serviço de contas `GET /v1/resolver/{nome}` (público, sem
   sessão), que responde `{nome, codigo, assinatura}`;
2. confere a assinatura Ed25519 do serviço sobre
   `b"seele/nome/v1" ‖ nome ‖ código em 20 símbolos maiúsculos sem hífen`
   (`nome_do_servidor::conferir_apontamento`), contra a chave pública do
   serviço que ele conhece por configuração, e que o nome da resposta é o
   pedido;
3. segue com `LinkPorNome::com_codigo` **pelo caminho do convite curto**, que
   confere a impressão do servidor contra o código (95 bits na primeira
   entrada, a impressão inteira daí em diante, como acima);
4. e a tela de entrada mostra `nome → XXXXX-XXXXX-XXXXX-XXXXX`, para quem
   quiser conferir o código com quem mandou o nome.

**Força.** O nome acrescenta um terceiro em quem se confia **só na primeira
visita**: o serviço de contas, pela assinatura dele. Quem ocupa a rede entre a
pessoa e o serviço não forja a resposta (ela é assinada); quem tem a chave do
serviço aponta o nome para outro código, e o código, para outro servidor. Daí
em diante, o pino é da impressão, e trocar o apontamento do nome não troca o
servidor de quem já entrou. A assinatura não tem validade: um apontamento
antigo, repetido por quem o guardou, leva ao servidor de antes, que tem de
estar no ar com a impressão daquele código.

**Sem o serviço à mão**, sem a chave do serviço configurada, ou com a
assinatura que não confere, o nome não abre, e a frase diz que não deu para
achar o nome agora; o código e o link completo continuam abrindo.

## Consequências

- O servidor guardado diz a própria impressão no `ATENDE`, e o ponto a repassa
  a quem chama pelo sinal. Os testes que afirmavam o contrário — «o sinal de um
  servidor guardado nunca leva o terceiro campo» e «o servidor guardado não diz
  a impressão no `ATENDE`» — foram trocados pela afirmação nova.
- `Hospedagem` ganha `codigo_do_servidor` e `link_curto`, ao lado de
  `link_do_navegador`.
- A casca, a página e as telas que mostram e abrem o link curto não estão
  nesta decisão: vêm sobre esta fundação.

## Custo de reverter

**Não reverte.** A derivação, o verificador, o alfabeto, a exibição e a leitura
do código, e a forma do link curto, viram contrato no primeiro código
distribuído: mudar qualquer um faz todo código e todo link curto já mandados
deixarem de achar o servidor. Por isso a forma nasce congelada e com vetores.
O repasse da impressão para qualquer marca, no ponto, é fio publicado (0058):
pode deixar de ser usado, e não sai.
