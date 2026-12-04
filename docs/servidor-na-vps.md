# O seu servidor SEELE numa VPS

Uma VPS é um computador alugado que fica ligado o tempo todo num centro de
dados. Com o servidor SEELE nela, o seu grupo tem um lugar sempre no ar: não
depende de o computador de ninguém estar ligado.

Este guia instala o servidor **cego**, que é o jeito recomendado para uma VPS.
Ele é a versão técnica do passo a passo em
[get.seele.sh/servidor-na-vps](https://get.seele.sh/servidor-na-vps/), que
mostra também como alugar a máquina e entrar nela por SSH.

## O que é um servidor cego

**O servidor guarda tudo trancado; só quem está no grupo tem a chave.**

As mensagens, os arquivos, a voz, a tela e a câmera saem do aplicativo de cada
pessoa já criptografados. O servidor recebe, guarda e repassa, mas não
consegue abrir. Quem cuida da VPS (você, a empresa que aluga a máquina ou
qualquer pessoa que tenha acesso a ela) também não consegue ler, mesmo com
acesso a tudo o que está no disco.

A chave fica nos aplicativos de quem está no grupo. Quando alguém novo entra,
um membro que já tem a chave a entrega, cifrada só para essa pessoa. Isso
acontece sozinho, assim que um membro estiver conectado, ou na hora, se quem
convidou deixou a chave junto com o convite.

### O que ele ainda vê

Para funcionar, o servidor precisa saber algumas coisas. Ele não vê o
conteúdo, mas vê:

- **quem** está conectado;
- **de que endereço de internet (IP)** cada pessoa se conecta;
- **quando** cada pessoa entra e sai, e em que sala ou canal está;
- **o tamanho** do que passa (uma mensagem longa parece maior que uma curta,
  mas o tamanho exato fica escondido);
- o que ele precisa para decidir quem pode o quê: os apelidos, os cargos e as
  permissões, os convites, quem foi removido, e os nomes das salas e dos
  canais.

### O que muda em relação a um servidor comum

- **O servidor não modera o conteúdo**, porque não consegue ler. Moderar
  continua sendo coisa de pessoas: os cargos, apagar mensagens e remover alguém
  do grupo funcionam como sempre.
- **Mods que leem mensagens não rodam no servidor.** Eles rodam no aplicativo
  de cada membro. Mods que não leem mensagens (jogos, por exemplo) continuam
  como antes.
- **Quem entra lê o histórico** assim que recebe a chave. Quando alguém sai do
  grupo, a chave muda: a pessoa que saiu não lê o que vier depois.
- **Se todos os aplicativos que têm a chave se perderem, o histórico se perde
  junto.** O servidor não tem como devolver o que ele nunca conseguiu abrir.
  É o preço de ele não ter a chave.
- **Um servidor nasce cego ou não.** Não dá para transformar um servidor comum
  em cego depois, nem voltar atrás.
- Nesta versão, o servidor cego não usa a Cloudflare para a voz e a tela: elas
  passam pelo próprio servidor, também trancadas.

### O que fica de fora

Essa proteção vale para o programa do servidor como o SEELE o publica. Quem
trocar o programa da VPS por um adulterado poderia, por exemplo, colocar no
grupo alguém que ninguém convidou, e os aplicativos entregariam a chave a essa
pessoa como a qualquer membro. Nesta versão o aplicativo ainda não mostra a
lista de quem recebeu a chave, que deixaria perceber alguém a mais; contra um
servidor adulterado, cada aplicativo só recusa duas transmissões de voz ou de
tela com a mesma marca de remetente. Por isso instale o servidor pelo comando
publicado e não deixe ninguém trocar o programa da VPS.

## Quanto custa

Uma VPS pequena custa, em geral, **de R$ 25 a R$ 60 por mês** (algo entre 5 e
10 dólares ou euros). Para um grupo de amigos, procure:

- 1 processador (vCPU) e 1 GB de memória (o servidor cabe em menos, mas a
  folga ajuda);
- 20 GB de disco ou mais, se o grupo manda muitos arquivos;
- **tráfego incluso generoso**. É o que mais pesa: compartilhar a tela gasta
  muito. Um grupo de 10 pessoas com uma tela em alta resolução por 3 horas
  por dia passa de 2 TB por mês. Há provedores que incluem 20 TB no plano mais
  barato;
- **Debian 12 ou Ubuntu 22.04/24.04** como sistema, e um processador x86_64
  (às vezes chamado de "AMD64" ou "Intel"). Para máquinas ARM (arm64), veja
  [Pelo Docker](#pelo-docker).

## Instalar com um comando

Entre na VPS pelo terminal (o provedor explica como; normalmente é
`ssh root@ENDERECO-DA-VPS`) e rode:

```sh
curl -fsSL https://get.seele.sh/vps | sudo sh
```

O endereço `get.seele.sh/vps` serve o `install.sh` deste repositório com o
servidor cego já escolhido: é o mesmo que rodar
`sh install.sh --servidor --cego`. Opções a mais vão depois de `sh -s --`,
como em `curl -fsSL https://get.seele.sh/vps | sudo sh -s -- --porta 8384`
(veja [Opções](#opcoes)).

Prefere ler o script antes de rodar? Melhor ainda:

```sh
curl -fsSL -o vps https://get.seele.sh/vps
less vps
sudo sh vps
```

O mesmo arquivo, direto do GitHub, sem passar pelo site:

```sh
curl -fsSL https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh | sudo sh -s -- --servidor --cego
```

O que ele faz, em ordem:

1. confere que a máquina é Debian ou Ubuntu;
2. baixa o programa do servidor e **confere se o arquivo é exatamente o que
   foi publicado**, comparando com a lista de conferência que sai junto com
   cada versão (se não bater, ele para e não instala nada);
3. cria um usuário só para o servidor, chamado `seele`, que não consegue
   entrar na máquina;
4. cria a pasta onde o servidor guarda tudo, `/var/lib/seele`, que só esse
   usuário abre;
5. deixa o servidor ligando sozinho sempre que a VPS ligar;
6. libera a porta do SEELE no firewall da máquina, se ele estiver ligado;
7. cria o **convite do dono** e liga o servidor.

No fim aparece algo assim:

```text
Abra este link no SEELE: você vira o dono deste servidor. Ele vale uma vez.

  seele://203.0.113.7:8383/?convite=...
```

Copie esse link e cole no aplicativo SEELE. Quem abrir primeiro vira o dono do
servidor, então abra você mesmo, logo, e não mande para ninguém. Depois, chame
o resto do grupo pelo aplicativo (clique no selo **Servidor cego**, no alto do
servidor, e em **Convidar com a chave**) ou pelo terminal (veja
[Chamar mais gente](#chamar-mais-gente)).

> **Se o endereço do link começar com 10., 172. ou 192.168.**, a VPS só
> conhece o endereço interno dela, e o script avisa. O jeito mais simples é
> dizer o endereço público já na instalação (o painel do provedor mostra):
>
> ```sh
> curl -fsSL https://get.seele.sh/vps | sudo sh -s -- --endereco 203.0.113.7
> ```
>
> Se o convite já saiu, troque no link esse número pelo endereço público,
> mantendo o `:8383` e todo o resto. Para os próximos convites pelo terminal:
> `seeled convite --endereco 203.0.113.7 "nome da pessoa"`.

### Libere a porta no painel do provedor

Muitos provedores têm um firewall próprio, fora da máquina, no painel do site
(às vezes chamado de "grupo de segurança" ou "regras de entrada"). Se o seu
tiver, libere ali a **porta 8383, tipo UDP**, para entrada, de qualquer origem
(`0.0.0.0/0` e `::/0`). Sem isso ninguém alcança o servidor, mesmo com ele no
ar. Na Vultr e na Hetzner esse firewall vem desligado; na AWS, na Oracle Cloud
e no Google Cloud ele vem ligado.

### Opções

As opções vão depois de `sh -s --` (ou direto, com o arquivo baixado:
`sudo sh vps --porta 8384`):

| Opção | O que faz |
|---|---|
| `--endereco 203.0.113.7` | o endereço público que vai no convite do dono (IP ou nome, com `:porta` se quiser) |
| `--porta 8384` | outra porta UDP no lugar da 8383, de 1024 a 65535 |
| `--sem-anunciar` | não anuncia o servidor no ponto de encontro: o código e o nome não o acham, só o convite completo (ver [O código e o nome](#o-código-e-o-nome)) |
| `--anunciar` | volta a anunciar, depois de um `--sem-anunciar` |
| `--desinstalar` | para e tira o serviço; os dados ficam |
| `--ajuda` | mostra as opções |

Com `--porta`, a porta vai à unidade do systemd, ao `ufw` e ao convite do
dono. Rodar de novo sem `--porta` mantém a que está instalada; rodar com outra
troca a porta e fecha a antiga no `ufw`. Libere a porta nova no painel do
provedor também.

## Ver se está no ar

```sh
systemctl status seeled
```

Procure **active (running)** em verde. Para ver o que o servidor está
dizendo:

```sh
journalctl -u seeled -n 50        # as últimas 50 linhas
journalctl -u seeled -f           # acompanhando ao vivo (Ctrl+C para sair)
```

Logo depois de ligar, ele escreve `seeled listening on [::]:8383` (ou a porta
que você escolheu) e, logo abaixo, `anunciando no ponto rendzvous.seele.sh`
com o **código do servidor** (`XXXXX-XXXXX-XXXXX-XXXXX`). Se em vez
disso aparecer um erro, o motivo está nessas linhas.

Para desligar, ligar ou reiniciar à mão:

```sh
sudo systemctl stop seeled
sudo systemctl start seeled
sudo systemctl restart seeled
```

## Chamar mais gente

O jeito simples é pelo aplicativo: clique no selo **Servidor cego**, no alto do
servidor, e em **Convidar com a chave**. O link leva a chave junto, então quem
entra por ele lê a conversa na hora: mande só para quem vai entrar. Ele vale
para uma pessoa. Pelo terminal da VPS também dá (sem a chave: quem entra
recebe a chave de um membro conectado):

```sh
sudo -u seele env SEELE_DB=/var/lib/seele/seele.db seeled convite "nome da pessoa"
```

Cada convite vale uma vez só, por sete dias.

### O código e o nome

Todo servidor tem um **código**, como `HGGAN-47VNY-SBMNK-9T2NK`, que sai da
identificação dele: o convite curto `seele://HGGAN-47VNY-SBMNK-9T2NK` cabe
numa mensagem e dá para ditar. E um servidor pode ganhar um **nome**
(`seele://meugrupo`), que aponta para o código. Nos dois casos, quem entra não
tem o endereço da VPS: o app pergunta ao **ponto de encontro** do SEELE quem
mora naquele código, e confere, na hora de conectar, que o servidor que
respondeu é mesmo o daquele código.

Para isso o servidor se **anuncia** no ponto de encontro: o instalador o liga
com `--anunciar`, e o servidor avisa o ponto de 15 em 15 segundos. Se o ponto
estiver fora do ar quando o servidor ligar, ele tenta de novo sozinho. O que o
ponto fica sabendo: o endereço da VPS e a identificação do servidor (a mesma
que vai no convite completo) e, de quem entra pelo código ou pelo nome, o
endereço de quem chamou e quando. Nada do que é dito passa por ele.

Se você prefere que nenhum terceiro saiba do seu servidor, instale com
`--sem-anunciar`: o código e o nome deixam de achá-lo, e só o convite completo
(o que leva o endereço) entra. A escolha fica guardada; rodar o comando de novo
não a desfaz, e `--anunciar` a desfaz.

## Espaço dos anexos

Os arquivos que as pessoas mandam ficam guardados na VPS, mas com teto: **1 GB
por padrão** (1 GiB). Ao encher, o anexo mais antigo sai para o novo entrar, e
a mensagem dele continua lá, dizendo que o arquivo expirou. O servidor nunca
passa do teto. Um arquivo sozinho pode ter até 1/16 do teto (64 MB com o
padrão), para que um envio grande não apague o histórico de todo mundo de uma
vez.

Para ver o teto, ou mudar (por exemplo para 5 GB), rode com o usuário do
serviço e reinicie para valer:

```sh
sudo -u seele env SEELE_DB=/var/lib/seele/seele.db seeled anexos      # mostra
sudo -u seele env SEELE_DB=/var/lib/seele/seele.db seeled anexos 5G   # muda
sudo systemctl restart seeled
```

Aceita `G`, `M` ou um número de bytes; `5G` são 5 GiB, com 320 MB por arquivo.
Escolha um número que caiba no disco com folga: uma VPS de 25 GB aguenta 5G sem
aperto. Se baixar o teto abaixo do que já está guardado, os anexos mais antigos
que não couberem saem quando o servidor subir de novo, e o comando avisa antes.

## Cópia de segurança

O servidor faz a cópia sem precisar ser desligado:

```sh
sudo env SEELE_DB=/var/lib/seele/seele.db seeled backup /root/seele-copia-2026-12-03
```

A pasta tem que ser nova (use a data no nome). Leve a cópia para fora da VPS,
por exemplo com `scp`, para o seu computador.

**Guarde a cópia como guardaria uma senha.** As conversas continuam trancadas
nela, mas ela tem a identificação do servidor e os convites: com ela, alguém
poderia se passar pelo seu servidor.

Para trazer uma cópia de volta (com o servidor desligado):

```sh
sudo systemctl stop seeled
sudo env SEELE_DB=/var/lib/seele/seele.db seeled restore /root/seele-copia-2026-12-03
sudo chown -R seele:seele /var/lib/seele
sudo systemctl start seeled
```

O que estava no lugar não é apagado: o programa diz para onde foi.

## Atualizar

Rode de novo o mesmo comando da instalação:

```sh
curl -fsSL https://get.seele.sh/vps | sudo sh
```

Ele troca o programa pela versão nova e reinicia o servidor. Não mexe nos
dados, não cria outro dono, não muda a porta e não muda o convite de ninguém.
Quem estiver conectado é desconectado por alguns segundos, durante a troca. No
fim ele diz `Este servidor já tem dono` e a data em que o convite do dono saiu.

Para instalar uma versão específica:

```sh
curl -fsSL https://get.seele.sh/vps | sudo env SEELE_VERSION=v2.0.0 sh
```

## Desinstalar

```sh
curl -fsSL https://get.seele.sh/vps | sudo sh -s -- --desinstalar
```

Isso desliga o servidor e tira o serviço da máquina. **Os dados não são
apagados**: continuam em `/var/lib/seele`, e o programa continua em
`/usr/local/bin/seeled`, para você poder fazer uma cópia ou instalar de novo.
O próprio comando diz como apagar tudo de vez, se for o que você quer.

## Pelo Docker

Se você já usa Docker, ou se a sua VPS é ARM (arm64) ou não é Debian nem
Ubuntu, o servidor também roda num contêiner. Aqui o programa é compilado na
própria VPS, a partir do código, o que leva alguns minutos na primeira vez.

```sh
git clone https://github.com/DATA-AND-DEV/SEELE
cd SEELE
docker compose -f empacotar/docker/compose.yaml build
docker compose -f empacotar/docker/compose.yaml run --rm seele convite --dono dono
docker compose -f empacotar/docker/compose.yaml up -d
```

**Crie o convite do dono antes do `up`**, como no segundo comando acima: um
servidor que liga sem convite nenhum aceita qualquer pessoa que o alcance.

O resto, pelo Docker:

| Para | Comando (da pasta `SEELE`) |
|---|---|
| ver se está no ar | `docker compose -f empacotar/docker/compose.yaml ps` |
| ver o que ele diz | `docker compose -f empacotar/docker/compose.yaml logs -f` |
| convidar alguém | `docker compose -f empacotar/docker/compose.yaml run --rm seele convite "nome da pessoa"` |
| cópia de segurança | `docker compose -f empacotar/docker/compose.yaml run --rm seele backup /var/lib/seele/copia-2026-12-03` |
| atualizar | `git pull`, depois `build` e `up -d` de novo |
| desligar | `docker compose -f empacotar/docker/compose.yaml down` (os dados ficam) |

A cópia fica dentro do volume `seele_dados`. Para tirá-la de lá:

```sh
docker run --rm -v seele_dados:/dados -v "$PWD":/fora debian:bookworm-slim cp -a /dados/copia-2026-12-03 /fora/
```

O firewall é o mesmo: libere a **porta 8383, tipo UDP**, na máquina e no
painel do provedor.

## Um servidor comum, sem ser cego

Sem o `--cego`, o servidor guarda as mensagens e os arquivos sem trancar, e
quem tem acesso à VPS consegue lê-los. Serve para quem hospeda o próprio grupo
numa máquina de confiança e quer, por exemplo, mods que leem mensagens no
servidor. O endereço curto `get.seele.sh/vps` instala sempre o cego; o comum
sai do arquivo do GitHub:

```sh
curl -fsSL https://raw.githubusercontent.com/DATA-AND-DEV/SEELE/main/install.sh | sudo sh -s -- --servidor
```

Lembre: não dá para transformar um servidor comum em cego depois. O script
recusa, e explica como começar um cego do zero.

## Detalhes técnicos

Para quem administra a máquina.

- **Rede.** O servidor atende só em **8383/UDP**, em IPv4 e IPv6 (`[::]:8383`),
  ou na porta de `--porta`. Desde a 0.17 ele fala WebRTC num socket UDP só, o
  mesmo para o aplicativo e para a página no navegador, e não abre nenhuma
  porta TCP. O script roda `ufw allow 8383/udp` quando o `ufw` está ativo (e
  `ufw delete allow` da porta antiga, se ela mudou); com `nftables` ou
  `iptables` à mão, libere essa porta você mesmo.
- **Arquivos.** O programa fica em `/usr/local/bin/seeled`. Os dados ficam em
  `/var/lib/seele` (dono `seele`, permissão `0700`): o banco `seele.db` (SQLite,
  com os `-wal` e `-shm` ao lado) e as pastas `anexos/` e `perfis/`. O arquivo
  `.convite-do-dono-criado` marca que o convite do dono já saiu: é ele que
  impede um segundo convite de dono quando o script roda de novo.
- **Serviço.** `/etc/systemd/system/seeled.service`, com `User=seele`,
  `Environment=SEELE_DB=/var/lib/seele/seele.db`, `Restart=on-failure` e
  `ExecStart=/usr/local/bin/seeled --cego [::]:8383 --anunciar`. O endereço
  de escuta vai sempre com o anúncio, e o `--anunciar` depois dele: um
  `seeled` de antes do anúncio (ADR 0079) lê a opção como um segundo endereço
  e a ignora, em vez de não subir. É do endereço que o script relê a porta ao
  rodar de novo e ao desinstalar. Com `--sem-anunciar`, a unidade ganha a
  linha `# Sem anúncio no ponto de encontro (--sem-anunciar).`, que guarda a
  escolha, e o `ExecStart` volta a ser `seeled --cego`, com `[::]:8384` no fim
  só fora da porta padrão. O endurecimento:
  `NoNewPrivileges`, `ProtectSystem=strict` com `ReadWritePaths=/var/lib/seele`,
  `ProtectHome`, `PrivateTmp`, `PrivateDevices`, `ProtectKernel*`,
  `ProtectControlGroups`, `ProtectClock`, `ProtectHostname`, `ProtectProc`,
  `RestrictNamespaces`, `RestrictRealtime`, `RestrictSUIDSGID`,
  `LockPersonality`, `MemoryDenyWriteExecute` (os mods rodam num interpretador
  sem JIT), nenhuma capacidade de root, `RestrictAddressFamilies` de
  `AF_INET`, `AF_INET6`, `AF_UNIX` e `AF_NETLINK`, e `SystemCallFilter` de
  `@system-service` sem `@privileged`. O `systemd-analyze security` do Debian 12
  dá 1,6 ("OK"). O script reescreve a unidade a cada execução; ajustes seus vão
  em `systemctl edit seeled`.
- **Sistemas.** O modo `--servidor` aceita o que tem `ID` ou `ID_LIKE` `debian`
  ou `ubuntu` em `/etc/os-release`, com systemd, em x86_64 ou arm64. Para
  arm64 ele procura o pacote `seele-cli-VERSÃO-linux-arm64.tar.gz`; se a versão
  não o publica, ele diz isso e manda compilar ou usar o Docker. No Ubuntu
  20.04 (systemd 245) o `ProtectProc` é ignorado com um aviso, e o resto vale.
- **Root.** Sem root, o script roda de novo com `sudo` quando foi baixado num
  arquivo; pelo `curl | sh` ele não tem como, e diz o comando com o `sudo`.
- **Convites pelo terminal.** O convite sai com o primeiro endereço que a
  máquina enxerga para fora, e com a identificação do servidor junto. O do
  dono é de uso único e, gasto num servidor sem dono, declara dono quem o
  gastou (ADR 0076). Um `seeled` sem senha e sem convite nenhum no banco aceita
  qualquer um, e por isso o script cria o convite do dono **antes** de ligar o
  serviço pela primeira vez; se o convite não sair num servidor novo, o
  serviço fica desligado.
- **Docker.** `empacotar/docker/Dockerfile` (dois estágios: `rust:1-bookworm`
  compila, `debian:bookworm-slim` roda, usuário `seele`, volume
  `/var/lib/seele`, `EXPOSE 8383/udp`, `ENTRYPOINT seeled` e
  `CMD --cego [::]:8383 --anunciar`) e
  `empacotar/docker/compose.yaml`. O compose usa `network_mode: host` porque o
  servidor anuncia os endereços que ele mesmo enxerga, e atrás da rede interna
  do Docker eles seriam os do contêiner.
- **O endereço curto.** `https://get.seele.sh/vps` serve, como `text/plain`,
  o `install.sh` deste repositório com uma linha só trocada:
  `ENDERECO_CURTO=""` recebe o próprio endereço, o que põe
  `--servidor --cego` antes das opções de quem roda e faz as mensagens citarem
  o comando curto. A cópia é feita no repositório do site
  (`npm run vps:sincronizar -- --tag vX.Y.Z`), que registra o SHA-256 do
  original e recusa na build uma cópia que não seja esse original com essa
  troca. Para comparar você mesmo:
  `diff <(curl -fsSL https://get.seele.sh/vps) install.sh` mostra só essa linha.
- **Testado onde.** O caminho inteiro (o `curl | sudo sh` do endereço curto,
  o download conferido, o usuário, a unidade, o `systemd` subindo o serviço em
  `8383/udp`, rodar de novo, `--porta` e `--desinstalar`) foi rodado num
  Debian 12 x86_64 com `systemd` de verdade, num contêiner. Os testes do
  `xtask` (`xtask/tests/instalador_servidor.rs`) cobrem o resto sem root e
  sem rede.
- **O desenho do servidor cego** está no
  [ADR 0076](adr/0076-o-servidor-cego.md), e o do anúncio no ponto de
  encontro, no [ADR 0079](adr/0079-o-servidor-de-vps-se-anuncia-no-ponto.md).
