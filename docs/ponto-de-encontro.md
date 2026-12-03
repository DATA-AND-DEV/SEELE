# O ponto de encontro, e como subir o seu

O degrau 4 do ADR 0022 — furo de NAT — precisa de um serviço minúsculo que
apresente as duas máquinas uma à outra. Este documento é sobre ele: **o que ele
faz, o que ele fica sabendo, e como pôr um seu no ar.**

Se você só quer entender por que "não conecta", o documento é o outro:
[`alcance-pela-internet.md`](alcance-pela-internet.md).

## O que ele faz, em uma frase

Ele diz a quem manda um pacote qual é o endereço de onde aquele pacote veio — ou
conta isso a um terceiro endereço, quando quem manda pede.

E guarda em memória o endereço em que cada anfitrião disse morar, para dizê-lo a
quem perguntar por ele: é **o quarto**, descrito abaixo. Esse endereço vale 60
segundos desde o último aviso do anfitrião; vencido, deixa de ser dito a quem
pergunta, mas não sai da memória na hora: fica lá até o quarto encher e chegar
uma marca nova (`Quarto::morar`), até um aviso novo em nome do mesmo anfitrião
o substituir, ou até o ponto reiniciar. Não há mais nada.

Nenhuma máquina atrás de NAT sabe o próprio endereço público: o roteador
reescreve isso na saída e o interior nunca vê o resultado. Alguém de fora precisa
contar, e furar um NAT é os dois lados mandando pacote ao mesmo tempo depois de
saberem para onde. O ponto de encontro é esse "alguém de fora".

Quando a conexão sobe, ele já não participa de nada: **o áudio e o texto nunca
passam por ele**, e o TLS 1.3 e o TOFU do ADR 0003 continuam ponta a ponta.

## O que ele fica sabendo

**Metadado.** Que endereço falou com que endereço, e quando. Isso é real, é o
custo que o ADR 0022 nomeia em voz alta, e não há como ter o degrau 4 sem ele.

**Nada do que é dito.** Ele não vê conteúdo nem chave; não teria o que fazer com
eles se visse, porque o que passa por ali são linhas curtas de texto com marcas
e endereços.

**O IPv6 de quem liga, quando o IPv4 não abre** (desde 12/11/2026). O ponto
sempre viu o endereço de onde o `CHAMA` chega, e é um endereço só, da família do
caminho até ele: IPv4, quando o anfitrião se registrou por IPv4. Quando o
anfitrião atende e o caminho IPv4 não abre (duas casas atrás de CGNAT), quem
liga pelo app e tem IPv6 global **chama de novo**, e esse segundo `CHAMA` leva o
IPv6 dele e a porta da sessão, para o anfitrião furar também o firewall IPv6 do
roteador dele. O ponto lê esse endereço e o repassa à escuta do anfitrião, e a
mais ninguém; não o guarda, como não guarda o outro. É o endereço de saída que o
sistema escolhe: com endereços temporários de privacidade ligados, o temporário,
e nunca o estável. Quem entra pelo IPv4 não manda o segundo `CHAMA`, e o ponto
não fica sabendo do IPv6 dele. A página já mandava os candidatos dela pelo
`/sinal/1`. Quem não quer que o ponto saiba nem isso usa `SEELE_ENCONTRO=nao`,
como sempre.

**Quase nada guardado.** Não há banco nem arquivo. A resposta a `ONDE` e a `LEVE`
continua sendo uma função que recebe um datagrama e devolve outro
(`seele_proto::encontro::responder`, sem `self` e sem estado). `MORO` e `QUEM`
passam por **o quarto**, que existe desde 2026-09-03: um mapa de
`marca → endereço`, em memória, com prazo de 60 segundos e teto de 4096 marcas
(ADR 0022, «O quarto, e por que a recusa foi revista»). O `MORO` escreve nele, e
a resposta a `QUEM` sai dele; a função sem estado, sozinha, cala o `QUEM` e
responde o `MORO` como um `ONDE`. Os 60 segundos são a validade de uma entrada,
contados do último `MORO`, e não o tempo que ela leva para sumir: vencida, ela
deixa de responder ao `QUEM`, e continua na memória até o quarto encher e chegar
uma marca nova (`Quarto::morar`; aí o que venceu é varrido), um `MORO` novo da
mesma marca a substituir, ou o ponto reiniciar. Nada sobrevive a um reinício, e
nada vai a disco em nenhum momento.

O que o operador do ponto de encontro consegue **ler** por causa do quarto: que
uma marca está no ar, ou esteve até a última varredura, e em que endereço. Nada
além disso — a marca são os 16 primeiros dos 64 caracteres da impressão digital
do servidor (e uma letra), não um nome nem um endereço de e-mail, e quem falou
com quem não passa por ali, porque a conversa nunca passou. Por padrão o serviço
nem **imprime** isto — `--barulhento` liga a impressão para investigar um
problema, e avisa na saída o que passou a registrar, e mesmo com ele ligado o
quarto não é impresso.

**Ele não decide em quem se confia.** Quem chega com o bilhete do ponto de
encontro (o do link, ou o que a lista de conhecidos guardou) **e** com uma
impressão digital a conferir (a do link, ou a da lista) pergunta ao quarto onde
o anfitrião mora hoje, e lê a resposta. Faltando uma das duas, não há pergunta.
A resposta traz dois endereços, e cada um tem a sua barreira.

O do **servidor** entra na frente dos guardados. Um ponto de encontro hostil,
ou quem ocupou a marca, consegue mandar essa conexão para o endereço errado, ou
não avisar o anfitrião. O que ele não escolhe é a impressão digital: a
esperada, a do link ou a da lista, é conferida dentro do aperto de mão TLS,
antes de qualquer `Hello`. Se a chave não confere, o aperto falha ali, e o
convite, a senha e o apelido não chegam a quem atendeu com a chave errada. O
prejuízo é não entrar. Isso vale também onde esta máquina já fixou uma chave
naquele endereço: o endereço que o quarto devolve, quando entra na corrida, é
um candidato que a pessoa não escolheu, e ali um pino que confere não passa por
cima da impressão esperada (o adendo de 2026-09-29 ao ADR 0003). Se a chave
fixada ali mudou, a conexão é recusada do mesmo jeito.

O da **escuta de avisos** vira, só nesta volta, o destino do `LEVE`, e o `LEVE`
sai **antes** de qualquer aperto de mão: o ponto repassa a esse destino o
endereço público de quem chega (IP e porta), no instante em que ele tenta
chegar. A marca da escuta está em todo link, e um anfitrião 0.15.0 nunca a
registra. Por isso quem chega só usa a escuta do quarto quando ela mora no
mesmo IP que o servidor da mesma resposta: a escuta e o servidor de um
anfitrião saem da mesma máquina, pelo mesmo IP público. Fora disso, o `LEVE` vai
ao aviso do link ou da lista, e o `seele.log` diz por quê. E a lista de
conhecidos guarda o bilhete do link ou da lista, e nunca o que o quarto deu.

**O que sobra num servidor guardado**, que continua no `SEELE-ENC/1`: quem
toma as **duas** marcas do anfitrião no quarto, a do servidor e a da escuta, ou
só a da escuta saindo pelo mesmo IP público que ele, recebe pelo `LEVE` o IP, a
porta e o instante de quem tenta chegar. A marca do servidor só fica livre em
três janelas: com o anfitrião fora do ar por mais de 60 segundos; quando ele
não se registra naquele ponto (com IPv4 global ele não abre o degrau 4, e
`SEELE_ENCONTRO` desliga o degrau ou troca o ponto, enquanto o bilhete que a
lista de conhecidos guardou continua apontando o de antes); e com o ponto
recém-reiniciado, antes de o anfitrião se registrar de novo (ele se registra a
cada 15 segundos). A da escuta tem as mesmas janelas, e num anfitrião 0.15.0
está sempre livre. O conteúdo, o convite, a senha e o apelido não saem: o TLS
recusa o servidor errado.

**A sala pessoal, no `SEELE-ENC/2`** (ADR 0062), não tem essa sobra. Ela se
registra num segundo quarto, separado do primeiro, com um `MORO2` assinado pela
chave da pessoa, e o ponto confere, nesta ordem, que o pedido traz o cookie que
ele deu àquele IP (sem ele, o ponto responde um `DESAFIO` com o cookie e não
guarda nada), que a marca sai daquela chave, que a assinatura vale e que o
carimbo de hora está a menos de cinco minutos do relógio dele. Ninguém sem a
chave ocupa as marcas de uma sala; um IP ocupa no máximo 128 marcas vivas; um
`MORO2` copiado no
caminho e repetido depois do original é recusado quando vem de outro endereço;
e uma troca de rede de quem recebe vale no reavivamento seguinte, sem esperar os
60 segundos. Dentro do limite de pedidos, quem pergunta pela sala com `QUEM2`
ouve sempre uma resposta: o endereço e as dicas, ou `NINGUEM`. Acima dele, o
ponto recusa, e diz a recusa uma vez por segundo.

**O que sobra na sala.** Quem está no caminho entre a sala e o ponto, e consegue
entregar a cópia de um `MORO2` antes do original, aponta a marca para si até o
reavivamento seguinte, quinze segundos depois; com a marca da escuta, recebe
pelo `LEVE` o IP e a porta de quem liga nesse meio tempo. A mensagem assinada
não diz para qual ponto ela é, então ela vale em qualquer um. Quem forja a
origem dos pacotes **não** registra nada em nome de outro IP, nem esvazia o
limite de registro dele: ele não recebe o cookie do IP que forja. O que ele
ainda faz é esvaziar o limite de **perguntas** de um IP, com `QUEM2` forjados, e
quem está naquele IP não consegue procurar ninguém pelo código enquanto isso
durar (continua achável); e fazer o ponto mandar um `DESAFIO` a um IP que não
pediu nada, do tamanho do pedido, como o `ONDE` de sempre. Em nenhum dos casos o
servidor errado atende: quem liga confere o código dentro do TLS.

**O que a sala conta.** Quem tem o seu código consegue saber, sem ligar, se o seu
SEELE está aberto, qual é o seu IP público, e as dicas de rede local da sua sala
(até dois endereços da rede da sua casa, que é o que deixa duas pessoas na mesma
casa se ligarem sem o roteador dar a volta). É a natureza de ser encontrável, e a
alavanca é «não receber ligações». O operador do ponto aprende o mesmo, e quem
procura quem, enquanto as perguntas passam por ele; nada disso vai a disco.

**O link fica com o seu endereço público dentro.** O bilhete (`enc=`) carrega o
endereço do ponto de encontro e o endereço público da sua escuta de avisos —
quem tem o link aprende o seu endereço sem precisar conectar. Quem conecta
aprenderia de qualquer forma; um link é para dar a quem se convida.

## Como não usar o nosso

Uma variável de ambiente, na máquina que **hospeda**. O degrau 4 é do
**HOSPEDAR AQUI** do app, e não do `seeled`: abra o SEELE com a variável no
ambiente e aperte **HOSPEDAR AQUI**.

```sh
# usar o seu
SEELE_ENCONTRO=encontro.suacasa.exemplo:8384 ./target/release/seele-app

# não usar nenhum: o degrau 4 deixa de existir, e nenhum pacote sai daqui
# para ponto de encontro nenhum
SEELE_ENCONTRO=nao ./target/release/seele-app
```

O app só vê a variável se nascer com ela: aberto pelo Finder, pelo Dock ou pelo
menu Iniciar, ele herda o ambiente do sistema, e não o do seu terminal. Com o
app instalado, rode do terminal o executável do app, de dentro da instalação
(no macOS, em `SEELE.app/Contents/MacOS/`, ao lado do `seeled`).

Quem entra não configura nada: o endereço do ponto de encontro viaja no próprio
`seele://`, dentro do `enc=`. É isso que faz o serviço ser trocável de verdade —
apontar para o seu não exige versão nova de nada, nem que a outra pessoa saiba
que ele mudou.

Com `SEELE_ENCONTRO=nao`, tudo o que funcionava continua funcionando: rede local,
IPv6 e porta no roteador não passam por ponto de encontro nenhum.

## Subir o seu

Precisa de uma máquina com **endereço público** — uma VPS de dez reais serve, e
sobra. Não precisa de banco, de disco, nem de domínio (um endereço IP no
`SEELE_ENCONTRO` funciona igual).

```sh
cargo build --release -p seele-encontro
./target/release/seele-encontro
```

Ele abre a porta **8384/UDP** em IPv4 e IPv6 e fica ali. Opções:

```
--porta N       em que porta atender (padrão 8384)
--rede-local    também apresentar endereços de rede local (só para experimentar)
--barulhento    imprimir quem falou com quem (é metadado; desligue depois)
```

**A partir da 0.17**, o mesmo processo fala também o **ENC/3** (o registro e a chamada da 0.17) e
responde **STUN Binding** na mesma porta UDP. O STUN é como o navegador descobre o próprio endereço
público, e a página usa o ponto do convite, e só ele: nenhum STUN de terceiro.

### O navegador: `--sinal`, atrás de um proxy TLS

O navegador não fala UDP. Para ele chamar um anfitrião atrás de NAT, o ponto atende um
`POST /sinal/1` em HTTP:

```
--sinal 127.0.0.1:8385     o HTTP do navegador, só no loopback
--origem https://seele.sh   quem pode ler a resposta (repetível; este é o padrão)
```

O ponto **não fala TLS**, de propósito: ele continua Rust puro, sem certificado e sem ACME dentro
dele. Quem termina o HTTPS é um proxy reverso na mesma máquina, no **mesmo nome** do ponto e na porta
443. A página chama `https://<nome do ponto>/sinal/1`, então um ponto escrito como IP no convite não
tem sinal, só o STUN. Se a máquina já tem um servidor em 443, o bloco vai nele (dois não sobem na mesma porta). Com o Caddy,
que emite e renova o certificado sozinho, e o 404 dito para todo caminho que não é o sinal:

```
encontro.suacasa.exemplo {
    handle /sinal/1 {
        reverse_proxy 127.0.0.1:8385
    }
    handle {
        respond 404
    }
}
```

```sh
sudo ufw allow 443/tcp
```

O ponto confia no `X-Forwarded-For` só quando a conexão vem do loopback, e lê o último endereço
dele. É por esse IP que o limite de chamadas é contado. Sem `--sinal`, o navegador entra só pelo
caminho direto (a rede local, o IPv6 e a porta aberta); o resto continua igual.

**O que o sinal fica sabendo**: o mesmo que o `LEVE` sempre soube. Ele vê o endereço público da
página e o candidato que ela mandou, e conta à escuta do anfitrião que alguém quer entrar. A conversa
não passa por ele: a página escreve a impressão do convite como a do anfitrião, e o navegador recusa
outro certificado.

Libere a porta no firewall da máquina:

```sh
# Linux com ufw
sudo ufw allow 8384/udp
```

#### Testar a prévia de uma branch, sem publicar

A página de produção sai da `main`; cada outra branch enviada ganha uma prévia
no Cloudflare Pages (a da `entrega/1.0` é
`https://entrega-1-0.seele-web-git.pages.dev`). A prévia abre, mas não conecta a
servidor nenhum enquanto o ponto só aceitar a origem do produto: o navegador
recusa a resposta do `/sinal/1` e do `/chamada/1`.

**No ponto oficial, quem libera uma prévia é o proxy, e não o serviço.** O
Caddy que termina o TLS (`/opt/seele-017-homologacao/Caddyfile`) ganha um
bloco por origem de prévia, antes do bloco geral, que repassa ao ponto e põe o
cabeçalho na resposta. O ponto não é reiniciado, e os registros dos anfitriões,
que ele guarda só em memória, ficam:

```
 @previa_entrega {
  path /sinal/1 /chamada/1
  header Origin https://entrega-1-0.seele-web-git.pages.dev
 }
 handle @previa_entrega {
  reverse_proxy 127.0.0.1:8385 {
   header_down Access-Control-Allow-Origin https://entrega-1-0.seele-web-git.pages.dev
  }
 }
```

Valida-se antes de aplicar (`caddy validate --config <arquivo> --adapter
caddyfile`), e o proxy é reiniciado (`systemctl restart seele-017-caddy`; o
`admin off` do arquivo não deixa recarregar). Aplicado em 12/11/2026, com a
cópia de antes ao lado (`Caddyfile.2026-11-12.antes-da-previa-entrega.bak`).

Num ponto sem proxy que faça isso, o mesmo se consegue no próprio serviço,
nomeando **as duas** origens (com um `--origem` na linha, o padrão deixa de
valer sozinho), ao custo de reiniciá-lo:

```ini
ExecStart=/opt/seele/seele-encontro --sinal 127.0.0.1:8385 --origem https://seele.sh --origem https://entrega-1-0.seele-web-git.pages.dev
```

A conferência é uma pergunta de cada origem; a resposta traz o
`access-control-allow-origin` da origem que perguntou, e nada para as outras:

```sh
curl -sS -X OPTIONS -D - -o /dev/null \
  -H 'Origin: https://entrega-1-0.seele-web-git.pages.dev' \
  -H 'Access-Control-Request-Method: POST' https://rendzvous.seele.sh/sinal/1
```

**A origem da prévia sai quando o teste acabar**: ela é a de uma branch, e o
que essa branch publicar passa a poder perguntar ao ponto. O CORS não protege
o ponto (qualquer programa fala com ele); protege quem usa o navegador de uma
página alheia lendo a resposta em nome dela.

**Em 13/11/2026 o proxy do ponto oficial ficou sem prévia nenhuma**, depois de a
1.0.0 ser publicada: o bloco da `entrega-1-0` saiu (as três origens antigas das
homologações da 0.17 tinham saído em 12/11), e o arquivo voltou a ter só o bloco
geral. Conferido de fora: `https://seele.sh` recebe o cabeçalho de CORS, e a
origem da prévia não recebe mais. O arquivo anterior ficou ao lado, em
`Caddyfile.2026-11-13.antes-de-tirar-a-previa.bak`.

E, para ele subir junto com a máquina, um serviço de systemd de nove linhas:

```ini
[Unit]
Description=SEELE — ponto de encontro
After=network.target

[Service]
ExecStart=/opt/seele/seele-encontro --sinal 127.0.0.1:8385
Restart=always
DynamicUser=yes

[Install]
WantedBy=multi-user.target
```

`DynamicUser=yes` porque ele não precisa de usuário, de casa, nem de permissão
de escrita em lugar nenhum — não há o que persistir.

Reiniciá-lo no meio de uma apresentação custa a repetição de um datagrama (96
bytes no ENC/1, 384 no ENC/2), e esvazia os dois quartos, que são, com o limite
por prefixo, o único estado dele. Cada anfitrião e cada sala voltam ao quarto no
reavivamento seguinte, a cada quinze segundos; até lá, quem pergunta por eles
não os acha e tenta os endereços que já tinha.

**O segredo dos cookies.** O ponto sorteia 32 bytes do sistema quando sobe
(`getrandom`), e é com eles que ele faz e confere o cookie de cada IP. Eles
moram só na memória do processo: nunca em disco, nunca num arquivo de
configuração, nunca no `--barulhento`, e quem opera o ponto não configura nada.
Reiniciar o ponto sorteia outros, e os cookies de antes param de valer: cada
sala ouve um `DESAFIO` no reavivamento seguinte, manda de novo com o cookie
novo, e volta ao quarto, que o reinício também esvaziou. Dois processos do ponto
atrás do mesmo nome teriam segredos diferentes, e a sala que alternasse entre
eles ouviria `DESAFIO` a cada troca; um ponto é um processo.

**O relógio da máquina tem de estar certo.** A sala pessoal se registra pelo
ENC/2 com um carimbo de hora, assinado, e o ponto o confere contra o próprio
relógio, com tolerância de cinco minutos. Um ponto com o relógio torto recusa o
registro de **toda** sala, e cada pessoa lê no `seele.log` que o relógio dela e
o do ponto diferem. Numa VPS com systemd, confira que a hora vem da rede:

```sh
timedatectl          # «System clock synchronized: yes» e «NTP service: active»
```

### Conferir que ele está mesmo no ar

`systemctl status` responde «o processo está de pé», que é uma pergunta
diferente de «alguém de fora alcança esta porta». Entre as duas há o firewall do
provedor, o firewall da máquina e a regra da porta — e cada um deles já quebrou
isto numa máquina de verdade.

De **outra** máquina:

```sh
cargo run -p seele-encontro --example sondar -- <endereço>:8384
```

Ele fala o protocolo mesmo, e não um `ping`: um serviço que responde a ICMP e
recusa datagrama de 96 bytes está tão quebrado quanto um desligado, e só isto
distingue os dois. As duas famílias são tentadas em separado, porque um ponto de
encontro que atende IPv4 e não IPv6 apresenta mal justamente os pares que mais
precisam dele.

Quando dá certo, ele imprime **o seu endereço visto de fora** — que é
literalmente o serviço que este ponto de encontro presta.

Depois ele confere as duas coisas que um ponto de pé pode não ter, e diz cada
uma: **o quarto** (`MORO` e `QUEM`), que um binário anterior a 03/09/2026 não
tem, e **o ENC/2** (`MORO2`, `QUEM2` e `NINGUEM`, com uma chave de sondagem
nova a cada rodada), que um binário anterior à 0.16 não tem. Sem o ENC/2,
ninguém acha ninguém pelo código. No ENC/2 ele também mede **o relógio do
ponto**, e diz de quantos segundos ele difere do da máquina que sonda.

Com `--exige-enc2`, ele sai com falha se alguma família que respondeu ao `ONDE`
não falar o ENC/2:

```sh
cargo run -p seele-encontro --example sondar -- --exige-enc2 <endereço>
```

### Antes de publicar uma versão que depende do ENC/2

A partir da 0.16, a sala pessoal se registra pelo ENC/2, e quem liga pelo código
pergunta por ele. **O ponto de produção vai antes do app**: o binário novo fala
as duas versões, então a 0.15 não muda nada com ele, e o app novo sem ele não
acha ninguém pelo código. Foi assim com o quarto: o ADR 0047 registra dez dias
de recurso morto por um binário velho na VPS, com o app certo do lado de cá.

Na ordem:

1. reimplantar a VPS com o `seele-encontro` da versão que vai sair (`cargo build
   --release -p seele-encontro` e o `systemctl restart`, como em «Subir o seu»), e
   conferir que o relógio dela está sincronizado (`timedatectl`);
2. de **outra** máquina, conferir:

   ```sh
   cargo run -p seele-encontro --example sondar -- --exige-enc2 --exige-enc3 rendzvous.seele.sh
   ```

   Ele sai com sucesso só se toda família que responde ao `ONDE` também falar o
   ENC/2, com o relógio do ponto a menos de um minuto do da máquina que sonda,
   e diz de quantos segundos é a diferença. Com `--exige-enc3` (a 0.17), também o
   `QUEM3` do ENC/3 e o STUN Binding em toda família: um ponto da 0.16 passa no
   ENC/2 e reprova aqui. O ENC/3 é provado de ponta a ponta numa sala efêmera
   (o `MORO3` com o cookie do `DESAFIO`, o `QUEM3`, e um `CHAMA` de um segundo
   socket atendido pela escuta), e não só por uma consulta;
   e o sinal do navegador, pelo HTTPS de verdade e com a origem do web app (a
   resposta tem de ser a linha `SEELE-SINAL/1 NINGUEM`, e o
   `Access-Control-Allow-Origin` tem de ser `https://seele.sh`; um `200` de outra
   página não conta):

   ```sh
   corpo=$(cargo run -q -p seele-encontro --example sondar -- --corpo-do-sinal)
   curl --fail -sS --proto '=https' -D - -H 'Origin: https://seele.sh' \
     -H 'Content-Type: text/plain' --data-binary "$corpo" https://rendzvous.seele.sh/sinal/1 \
     | tee /dev/stderr | sed '1,/^\r\{0,1\}$/d' \
     | cargo run -q -p seele-encontro --example sondar -- --resposta-do-sinal
   ```
3. publicar. O `empacotar/publicar.sh` roda a mesma conferência antes de
   qualquer passo com efeito, e para se o ponto não falar o ENC/2. O
   `--sem-ponto` pula a conferência, para a emergência que não depende do ponto,
   e o corpo do release diz que ela foi pulada.

Reiniciar o ponto esvazia os dois quartos por uns quinze segundos: cada
anfitrião e cada sala voltam no reavivamento seguinte.

### Antes de publicar a 1.0: a impressão DTLS da sala no sinal

Na 1.0 a página do navegador e do celular entra na sala pessoal de quem tem o
app, pelo código (ADR 0068). Para isso o ponto passa a repassar uma coisa a
mais, **só no sinal HTTP**: a impressão do certificado DTLS que a sala disse.

**O fio, e por que nada antigo quebra:**

| quem fala | o que mudou | o que o antigo faz com isso |
|---|---|---|
| a sala (app 1.0), no `ATENDE` | uma segunda linha no mesmo datagrama: `DTLS <impressão em base64url>` | o ponto antigo lê só a primeira linha (toda leitura do fio para na primeira quebra de linha) e responde como sempre |
| o ponto novo, no `AQUI` do **sinal** | um terceiro campo, a impressão, quando quem atendeu a disse (na 1.0, só as salas a diziam, e o ponto só a repassava para marca de sala; desde o ADR 0069, para qualquer marca: ver a seção seguinte) | uma página antiga só chama servidores guardados; até o ADR 0069 ela nunca recebia o terceiro campo |
| o ponto novo, no `AQUI` do ENC/3 (UDP) | nada | — |

O ponto não guarda nada novo: a impressão chega com o `ATENDE` e sai com a
resposta daquele pedido. Ela é pista, e não prova: quem autentica a sala é a
apresentação que a chave dela assina (`specs/08-seguranca.md`).

**A ordem, e o que acontece no meio:**

1. **Reimplantar o ponto**, como em «Subir o seu» (`cargo build --release -p
   seele-encontro`, da versão que vai sair, e o `systemctl restart`). Nada muda
   para quem já usa: um app 0.19.6 continua se registrando e sendo achado, e
   um app 1.0 também.
2. **Conferir** com o roteiro da seção de cima (`sondar --exige-enc2
   --exige-enc3` e o `curl` do sinal). **Esse roteiro não confere a impressão**:
   ele prova que o ponto fala o ENC/3 e o sinal, e um ponto de antes da 1.0
   também passa nele. A conferência da impressão é de ponta a ponta, com uma
   sala de verdade: a bancada `apps/seele-app/bancada/sala-pelo-codigo.cjs`
   contra um ponto local, ou uma ligação de uma página para um app 1.0 pelo
   ponto reimplantado.
3. **Publicar a 1.0** (o app e a página).

**Feito no ponto oficial em 12/11/2026.** O `seele-encontro` do commit
`d287e2cd` foi compilado na própria VPS (`/root/SEELE`, `cargo build --release
--locked -p seele-encontro`, Rust 1.97.1), ensaiado numa porta à parte e posto
no lugar do de 28/10 (que era o do commit `5dfe9c59`, da 0.18). O binário
anterior ficou ao lado, em `/opt/seele/seele-encontro.2026-11-12.bak`; voltar é
copiá-lo de volta e `systemctl restart seele-encontro`. O reinício derrubou os
registros em memória, que os anfitriões refazem sozinhos.

**Reimplantado em 13/11/2026**, do commit `7ef9a3e3` (sha256 `719b94e0…`; o anterior ficou em
`/opt/seele/seele-encontro.2026-11-13.bak`), pelo conserto da recusa cortada: o ponto engole a
sobra do pedido antes de fechar. Conferido de fora: o `sondar` com `--exige-enc2 --exige-enc3`
passou, e três pedidos de 30 kB ao `/sinal/1` voltaram `413` inteiros.

**Reimplantado em 03/12/2026 para a 2.0**, do commit `2ec63c46` (`entrega/2.0.0`; sha256 `880cd23d…`), compilado na própria VPS (`/root/SEELE-2.0`, `cargo build --release --locked -p seele-encontro`, Rust 1.97.1) e posto no lugar do da 1.2.0 (commit `77ce9302`, sha256 `ef92c04c…`), que ficou em `/opt/seele/seele-encontro.2026-12-03.bak`. É o ponto novo da seção de cima: o `RELAY` de quem hospeda, a `CHAVE` no `QUEM3`, a consulta do aceite e a linha do aparelho. Antes da troca, a compatibilidade com a 1.2.0 foi provada contra o binário novo num ponto local: o `sondar` da v1.2.0 com `--exige-enc2 --exige-enc3`, as bancadas `sala-pelo-codigo.cjs` e `codigo-do-servidor.cjs` da v1.2.0 com o binário novo, e os testes `ligar_pela_ponte` e `quarto_em_paralelo` da v1.2.0 apontados para ele. Ensaiado na porta 8394 (aberta no ufw só durante o ensaio). Conferido de fora depois da troca: `sondar --exige-enc2 --exige-enc3 --exige-ponto-novo` nas duas famílias, o `sondar` da v1.2.0 com `--exige-enc2 --exige-enc3`, o sinal pelo HTTPS com o CORS de `https://seele.sh` em IPv4 e IPv6, e `contas.seele.sh` respondendo. O `seele-017-caddy` tem `Requires=seele-encontro` e reinicia junto com o ponto: o HTTPS de `contas.seele.sh` pisca no mesmo instante. **Trocado em 03/12/2026, depois da 2.0.0 publicada, a pedido do dono:** a unidade agora tem `Wants=seele-encontro.service` (o `After=` ficou), e reiniciar o ponto não derruba mais o Caddy nem o `contas.seele.sh`; só o `/sinal` responde 502 durante a troca. A unidade anterior ficou em `/etc/systemd/system/seele-017-caddy.service.2026-12-03-requires.bak`; foi só `daemon-reload`, sem reiniciar o Caddy. O `seele-contas` não mudou entre `0e12611a` e `2ec63c46` e não foi tocado.

Conferido de fora depois da troca: `sondar --exige-enc2 --exige-enc3` nas duas
famílias, o sinal com o CORS de `https://seele.sh`, e a conferência prévia do
`publicar.sh`. **A impressão DTLS no sinal não foi exercitada no ponto
oficial**: as bancadas recusam o ponto de produção de propósito, e a
conferência de ponta a ponta de lá é uma ligação de uma página para um app
1.0, que ainda não foi feita.

**Enquanto o ponto antigo estiver no ar com a 1.0 publicada**: de app para app
tudo funciona. A página 1.0 que liga para um app 1.0 acha a sala e não recebe
a impressão: ela diz que a pessoa está no ar e que não consegue entrar na
ligação, e não entra. A página que liga para um app 0.19.6 cai na conversa
direta, que a 0.19.6 ainda atende. Página com página não depende disto.

### Antes de mandar links curtos: a impressão do servidor guardado (ADR 0069)

O link curto de um servidor (`https://seele.sh/#XXXXX-XXXXX-XXXXX-XXXXX`), e o
convite curto do app (`seele://XXXXX-XXXXX-XXXXX-XXXXX`, emenda de 30/11/2026),
não levam o `fp=`: quem os abre acha o servidor pelas marcas que o código dá. O
app confere o certificado que o DTLS mostra contra o código, pelo ENC/3; a
página precisa da impressão no `AQUI` do sinal para fechar o DTLS. Por isso:

| quem fala | o que mudou | o que o antigo faz com isso |
|---|---|---|
| o servidor guardado, no `ATENDE` | a mesma segunda linha `DTLS <impressão>` da sala, com a impressão do certificado longo dele (a do `fp=`) | o ponto antigo lê só a primeira linha e responde como sempre |
| o ponto novo, no `AQUI` do **sinal** | o terceiro campo passa a ir **para qualquer marca**, e não mais só para as de sala | uma página anterior ao commit `56860fd4` (toda pré-1.0; as publicadas são a v0.19.5 e a v0.19.6), aberta por cache HTTP ou numa aba que ficou aberta (não há service worker), recebe um campo a mais e não o lê: não entra num servidor guardado novo **quando só o ponto o alcança**, e ainda entra por um endereço direto do convite. A v1.0.0, a v1.1.0 e a v1.1.1 leem os dois formatos. Nenhum app nativo é afetado |
| o ponto novo, no `AQUI` do ENC/3 (UDP) | nada | — |

O fio não muda: a segunda linha e o terceiro campo já existiam. O ponto
continua sem guardar nada e sem conferir nada: **quem confere é quem liga**,
os 95 primeiros bits da impressão contra o código, e o DTLS recusa outro
certificado. Quem ocupa as marcas de outro servidor pode dizer a impressão que
quiser, e é pego ali (`crates/seele-conformance/tests/codigo_do_servidor.rs`).

**A ordem:** reimplantar o ponto antes de a casca passar a mandar links
curtos. Com o ponto antigo no ar, o `AQUI` do sinal de um servidor guardado
vem sem a impressão, e quem só tem o código não entra pela página; o link
completo continua entrando.

O link curto é sempre de `https://seele.sh`, e a página dessa origem pergunta
a este ponto, o de produção: o servidor só ganha link curto quando está
registrado aqui, seja qual for o `$SEELE_ENCONTRO` de quem hospeda. Um
servidor guardado com IPv4 global na placa não se registra aqui, e não tem
link curto: para ele vale o link completo. E o link curto oferecido é um
instantâneo do registro: se este ponto cair depois e a renovação falhar, o
link continua sendo oferecido, e quem o abrir não acha ninguém até o registro
voltar.

### Antes de publicar o alcance e a conta: o ponto novo

O alcance (relay da Cloudflare de cada um e ponte de um amigo,
`docs/superpowers/specs/2026-12-01-alcance-relay-e-ponte-design.md`) e a conta
(`docs/superpowers/specs/2026-12-01-conta-seele-design.md`, decisão M) pedem
três coisas que só um ponto novo faz. **O ponto oficial foi atualizado em
03/12/2026** (ver «Reimplantado em 03/12/2026 para a 2.0», acima). Um ponto
próprio de antes continua servindo ao app novo como antes, sem as três.

**O fio, e por que nada antigo quebra.** Tudo entra pelo truque da segunda
linha (ADR 0068), generalizado: depois da primeira linha de um datagrama do
ENC/3 vêm linhas rotuladas (`RÓTULO valor`), e depois o enchimento de sempre
(`seele_proto::encontro::linhas`). Toda leitura deste fio pára na primeira
quebra de linha, então quem não conhece um rótulo nem o vê. Os verbos novos
são calados por quem não os conhece, como tudo neste protocolo.

| quem fala | o que mudou | o que o antigo faz com isso |
|---|---|---|
| quem hospeda, no `ATENDE` | uma linha `RELAY <endereço>[,<endereço>]`, o candidato `relay` do TURN dele (até dois, um por família), **depois** da linha `DTLS` | o ponto de hoje lê a primeira linha e a impressão na segunda, como sempre: o relay não chega a quem liga, e a ligação segue pela escada de hoje |
| o ponto novo, no `AQUI` do ENC/3 que responde a um `CHAMA` | a mesma linha `RELAY`, se o `ATENDE` a disse (na internet, só endereços da internet) | o app de antes lê só a primeira linha |
| o ponto novo, no `AQUI` do **sinal** | nada | — (a página de antes recusaria um campo a mais; a página fica para a entrega seguinte) |
| o ponto novo, no `AQUI` do `QUEM3` de uma marca de sala | uma linha `CHAVE <chave Ed25519>`: com ela quem liga sela a consulta do aceite, depois de conferi-la contra o código | o app de antes lê só a primeira linha |
| quem liga e a sala | quatro verbos novos: `CONSULTA` (quem liga → ponto), `CONSULTADO` (ponto → escuta da sala), `DECIDE` (sala → ponto) e `DECIDIU` (ponto → quem liga), o aceite da ponte cifrado (`seele_proto::encontro::aceite`) | o ponto de hoje cala os quatro. O app novo nem pergunta: **a falta da linha `CHAVE` no `QUEM3` é o sinal de ponto antigo**, e a ponte não entra na ligação pessoal |
| a sala, no `MORO3` | uma linha `APARELHO <id> <ligou> <assinatura>`, assinada à parte pela chave da sala (`seele_proto::encontro::aparelho`) | o ponto de hoje lê a primeira linha, confere a assinatura de sempre (que não mudou) e registra como hoje: com a mesma chave em dois aparelhos, os dois se alternam, como hoje, e o app avisa que só um deve receber ligações |
| o ponto novo, ao aparelho que perdeu | `OUTRO <marca> <id de quem ficou> <prova>` no lugar do `MOROU` | um app de antes nunca manda a linha, e nunca ouve um `OUTRO` |

**A regra do aparelho.** O ponto novo guarda, com o registro da sala, o
aparelho que registrou e quando ele ligou o «receber ligações». Com a mesma
chave e outro aparelho, vale **o que ligou por último** (não o último
reavivamento, e qualquer carimbo na tolerância: os relógios de dois
aparelhos não concordam); o que ligou antes ouve `OUTRO` e pára de disputar
(é o app que decide parar, ao conferir a prova). Se o que ficou parar de
reavivar, o registro vence em 60 segundos e o outro entra. Um `MORO3` sem a
linha, ou com uma que não confere, segue a regra de hoje. A **prova** do
`OUTRO` são os 12 primeiros bytes da assinatura do `MORO3` que o causou: quem
sabe o endereço da sala (o `QUEM3` o diz a quem tem o código) e forja um
`OUTRO` não a tem.

**O tamanho.** Todo datagrama continua com 384 bytes, pedido e resposta, e a
consulta segue a forma do `CHAMA`: o `CONSULTADO` é o único datagrama novo que
o ponto manda a quem não pediu, só a uma escuta de sala registrada, com o
tamanho do `CONSULTA` que o causou. A linha do aparelho tem uns 120 bytes e não
cabe num `MORO3` com duas dicas IPv6 longas: a sala manda então com uma dica
só, ou sem a linha (a regra de hoje).

**O envelope do aceite**, registrado aqui como o plano pede: a chave Ed25519
da sala vira X25519 (`to_montgomery`; a semente do `identity.key` dá o escalar
pelo SHA-512 do próprio Ed25519, como o libsodium faz), e quem liga sela com
uma chave efêmera por pedido (selagem anônima, à maneira do
`crypto_box_seal`): SHA-256 com rótulo sobre o segredo X25519 e as duas
chaves, uma chave para a ida e outra para a volta, e AES-256-GCM. O texto vai
enchido até 160 bytes e a decisão até 16, para o ponto não aprender o tamanho
dos nomes nem o que foi decidido. Nenhuma dependência nova: o
`curve25519-dalek` já vinha pelo `ed25519-dalek` e o `aes-gcm` pelo
`seele-enlace`.

**O que o ponto passa a saber**, e o operador consegue ler:

- **que alguém perguntou algo a uma sala, e que ela respondeu** — não o nome
  da ponte, nem o de quem liga, nem a resposta. É o «o ponto só fica sabendo
  que há uma ponte» do desenho (decisão 7);
- **quantos aparelhos uma pessoa usa para receber ligações, e quando cada um
  ligou o receber**: o identificador (8 bytes sorteados pelo aparelho, sem
  nome) e o `ligou` moram com o registro da sala, em memória, com o mesmo
  prazo dele;
- **o endereço do relay de quem hospeda**, só de passagem, como o resto do
  `ATENDE`.

Nada disso vai a disco nem ao `--barulhento`. O estado novo é pequeno e tem
teto: as consultas pendentes (no máximo 256 no ponto e 4 por sala, cada uma
por até 25 segundos — o prazo é de gente, que lê a pergunta e clica) e o
aparelho em cada registro de sala. O `CONSULTA` gasta o balde de chamadas do
prefixo, e o `DECIDE` só vale com o `id` de 128 bits que só a escuta recebeu,
do IP dela.

**A ordem:**

1. **Reimplantar o ponto**, como em «Subir o seu» (`cargo build --release
   --locked -p seele-encontro`, da versão que vai sair, e o `systemctl
   restart`). Nada muda para quem já usa: os apps de hoje leem a primeira
   linha de tudo, e se registram e acham como sempre. O reinício esvazia os
   quartos por uns quinze segundos.
2. **Conferir** de outra máquina:

   ```sh
   cargo run -p seele-encontro --example sondar -- --exige-enc2 --exige-ponto-novo rendzvous.seele.sh
   ```

   Além do de sempre, numa sala efêmera, ele confere a `CHAVE` no `AQUI` do
   `QUEM3` e o `RELAY` que a escuta disse, repassado no `AQUI` de quem liga. Um
   ponto de antes passa no `--exige-enc3` e reprova aqui. A consulta e o
   aparelho não são exercitados pelo `sondar`: estão nos testes do próprio
   ponto (`cargo test -p seele-encontro --test ponto_novo`), contra um ponto
   local.
3. **Publicar o app** que usa o relay de quem hospeda, a ponte na ligação
   pessoal e a conta em dois aparelhos.

**Enquanto o ponto antigo estiver no ar com o app novo publicado**: as
ligações de hoje continuam (nada do fio antigo mudou); o relay de **quem
liga** funciona (é o segundo `CHAMA`, que o ponto de hoje já repassa); o relay
de quem hospeda não chega a quem liga; a ponte de amigo não entra na ligação
pessoal (sem `CHAVE`, o app não consulta); e dois aparelhos da mesma pessoa
recebendo ligações se alternam, como hoje.

**Ponto novo com app antigo**: o app de antes não manda nenhuma linha nova e
não lê nenhuma; ele se registra, acha e liga como sempre.

## O que ele **não** resolve

**NAT simétrico dos dois lados não fura.** Nesse caso o mapeamento do roteador
muda a cada destino, então o endereço que o ponto de encontro viu não é o
endereço por onde o outro lado chegaria. É por isso que a frase do degrau 4 diz
"deve funcionar" e não "funciona", e por isso a escada continua caindo para os
degraus de baixo com as saídas de sempre — encaminhar a porta à mão, ou uma VPN
de rede entre os dois.

A resposta a esse caso é **retransmissão**: o tráfego passando pela máquina de
um terceiro. O ADR 0022 punha isso fora de escopo por decisão. O **ADR 0074**
emenda: a retransmissão entra no fim da escada, no app, **só de dois
terceiros**, e o ponto de encontro não é nenhum deles:

- **o relay TURN da Cloudflare na conta de quem liga** (a chave é da pessoa, e
  ela aceita o que a Cloudflare vê e quem paga acima da cota);
- **a ponte de um amigo**: o PC de um amigo de quem liga, com a opção ligada,
  repassa os pacotes cifrados pelo repasse embutido (ADR 0072). Na ligação
  pessoal, quem recebe aceita antes, pela consulta cifrada do ponto novo.

O que o ponto vê não muda com isso. Ele não repassa voz, não emite credencial e
não fica sabendo quem é a ponte. Da consulta do aceite, ele sabe só que houve
uma: o pedido e a decisão vão selados. A credencial da ponte vai direto entre
quem liga e a sala do amigo. **Um ponto antigo desliga a ponte sozinho** (falta
a linha `CHAVE` no `QUEM3`), e a ligação segue como antes.

Continua fora o relay do projeto, ou de um desconhecido: é o que separa este
produto do que ele existe para não ser.

## Se você for mexer no código

O protocolo — quatro verbos que chegam ao ponto (`ONDE`, `LEVE`, `MORO` e
`QUEM`), a resposta `AQUI`, e uma função sem estado que decide o `ONDE` e o
`LEVE` — está em `crates/seele-proto/src/encontro.rs`, e a versão 2 ao lado
dele (`MORO2` e `QUEM2`, as respostas `MOROU`, `DESAFIO`, `AQUI2`, `NINGUEM` e
`RECUSA`, ADR 0062). O quarto, que guarda o `MORO` e responde ao `QUEM`, o quarto
assinado do ENC/2, o limite por prefixo e o serviço estão em
`crates/seele-encontro/`. O
lado de quem hospeda, em `crates/seele-server/src/alcance/encontro.rs`; o de quem
entra, em `crates/seele-core/src/encontro.rs`. O bilhete que viaja no link é o
`enc=` de `crates/seele-proto/src/uri.rs`.

Duas propriedades que o código guarda de propósito, e que valem ser mantidas se
alguém mexer:

- **O ponto de encontro nunca copia bytes de um pedido para uma resposta.** A
  resposta é montada campo a campo. O que reaparece é lido e escrito de novo,
  na forma canônica: a marca, que é alfanumérica e curta justamente por isso;
  o endereço e as dicas do `ATENDE`; e, só no sinal, a impressão DTLS que
  quem atendeu disse (32 bytes): a de uma sala (ADR 0068) ou a de um servidor
  guardado (ADR 0069).
- **Todo datagrama do ENC/1 tem 96 bytes, e todo do ENC/2 e do ENC/3 tem 384:
  pedido e resposta, sempre do mesmo tamanho.** Um refletor que responde mais
  do que recebe é uma arma apontada para quem nunca ouviu falar deste
  projeto. O enchimento é o que mantém o ganho em 1:1, e um datagrama de
  qualquer outro tamanho é calado.
- **A exceção, dita: o STUN Binding.** A resposta tem 32 bytes (IPv4) ou 44
  (IPv6), contra um pedido de 20 ou mais: um ganho de até 2,2:1. Ele é contido
  pelo balde próprio por prefixo, pela recusa de origem em porta abaixo de
  1024 e pela recusa de qualquer pedido que não seja um Binding Request bem
  formado (`crates/seele-encontro/src/stun.rs`).
- **O `CHAMADO` é o único datagrama que o ponto manda a quem não pediu**, e só
  a uma escuta registrada no ENC/3, com o tamanho do `CHAMA` que o causou e com
  um `id` de 128 bits que só ela recebe. O `CHAMA` gasta um balde próprio por
  prefixo, e as chamadas pendentes têm teto (`crates/seele-encontro/src/enc3.rs`).
