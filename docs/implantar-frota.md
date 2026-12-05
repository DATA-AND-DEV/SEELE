# A frota do SEELE e o retransmissor Premium, e como implantá-los

A frota é o jeito 3 do desenho de hospedagem
(`docs/superpowers/specs/2026-12-03-hospedagem-nomes-e-premium-design.md`,
pedaços C e D): servidores **cegos** do Premium em VPS da Vultr que o SEELE
aluga, e um repasse TURN para as chamadas pessoais de quem tem Premium.

**Nada disto está implantado.** Tudo nasce **desligado**: o controlador sobe,
responde ao estado e recusa criar até alguém passar `--frota-ligada`, e as
contas só emitem a credencial Premium com a chave geral delas ligada. Ligar é
decisão do dono, com preço e meio de pagamento escolhidos.

Este documento não tem segredo nenhum. Onde um segredo entra, ele diz em que
arquivo ele mora e com que permissão, nunca o valor.

## As peças

| Peça | Binário | Onde roda | O que faz |
|---|---|---|---|
| controlador | `seele-frota` (crate `seele-frota`) | VPS do SEELE, ao lado das contas | recebe os pedidos do app, escolhe o host, pede hosts à Vultr, aplica a carência, grava nas contas |
| agente | `seele-frota-agente` (crate `seele-frota`) | cada host da frota | roda vários `seeled --cego`, cada um com porta e pasta próprias; informa a carga |
| retransmissor Premium | `seele-repasse-servico` (crate `seele-repasse`, feature `servico`) | uma VPS com IP público (pode ser a do SEELE, ou um host da frota) | emite a credencial TURN de uma ligação a quem tem `chamadas_pela_vps`, com teto de banda por conta |

```text
 app ──HTTPS── frota.seele.sh ──▶ seele-frota (127.0.0.1:8396)
                                     │  ├─ API da Vultr (token: /etc/seele-frota/vultr.env)
                                     │  ├─ contas: /interno/v1 (assinado com a chave da frota)
                                     │  └─ HTTPS mútuo Ed25519 ──▶ seele-frota-agente (host:8443)
                                     │                               └─ seele-cego@<id> … (UDP 9000–9499)
 app ──HTTPS── turn.seele.sh/v1/turn ──▶ seele-repasse-servico (127.0.0.1:8397)
 app ──UDP──── turn.seele.sh:3478 ─────▶ (o mesmo processo: o TURN)
```

## Os segredos, e onde moram

| Segredo | Arquivo | Permissão | Quem cria |
|---|---|---|---|
| o token da API da Vultr | `/etc/seele-frota/vultr.env` (`SEELE_FROTA_VULTR_TOKEN=…`) | `600`, root | o dono, à mão, no painel da Vultr |
| a chave da frota (Ed25519, assina a rota interna das contas) | `/var/lib/seele-frota/controlador/chave-da-frota` | `600` | o controlador, na primeira subida |
| a identidade TLS do controlador | `/var/lib/seele-frota/controlador/identidade/` | `600` (a chave) | o controlador, na primeira subida |
| a identidade TLS de cada agente | `/var/lib/seele-frota/agente/identidade/` no host | `600` | o agente, no primeiro boot |
| a ficha de registro de um host | `/etc/seele-frota/agente.env` no host, e no banco do controlador até o registro | `600` | o controlador, ao pedir o host |

O token da Vultr nunca vai a registro, saída ou erro: no código ele vive num
`Segredo`, sem `Display` e com o `Debug` oculto, e só sai no cabeçalho
`Authorization`. Os testes usam uma API da Vultr de mentira; **nada no CI nem
nos testes chama a Vultr de verdade**.

A ficha de registro vai no cloud-init, que fica guardado na Vultr. Ela só
serve até o controlador registrar o host: depois disso, o controlador só fala
com o alfinete daquele agente, e a ficha não abre nada.

## Os contratos

### O app e a frota

- `POST https://frota.seele.sh/v1/servidores`, `Authorization: SEELE-Premium
  <credencial>`, corpo `{"nome": "…"}`:
  - `201 {id, nome, estado: "no_ar", codigo, convite_de_dono}`: o servidor
    nasceu num host com folga;
  - `202 {id, nome, estado: "criando", codigo: null, convite_de_dono: null}`:
    nenhum host tinha folga e um host novo foi pedido à Vultr (leva minutos).
    O app pergunta `GET /v1/servidores/{id}` até vir `no_ar` com o convite.
- `GET /v1/servidores/{id}` (mesmo cabeçalho): o servidor; o convite de dono
  vem **uma vez** e some do controlador (ou some sozinho em 24 h).
- `GET /v1/servidores` (mesmo cabeçalho): os servidores da conta, sem
  convites.
- `GET /v1/estado`: `{frota_ligada, hosts, hosts_pedidos, servidores}`, sem
  conta nenhuma.
- Recusas `{"erro"}`: 403 `frota_desligada`, `sem_direito`
  (`servidores_na_vps` zero), `sem_cota`; 401 `credencial_invalida`; 429
  `devagar` (um pedido por conta a cada 30 s); 404 `servidor_nao_existe`
  (também para o servidor de outra conta).

O dono do servidor criado é a identidade de quem pediu: o `seeled` sobe com
`--proprietario <impressão da chave dela>` e o convite de dono de sempre. O
SEELE não guarda a chave do grupo: o servidor é cego.

### O app e o retransmissor Premium

`POST https://turn.seele.sh/v1/turn`, `Authorization: SEELE-Premium
<credencial>`, corpo `{"destino": "<ip do outro lado>"}` → `200 {endereco:
"host:porta", usuario, senha, vale_ate}`.

- A credencial TURN vale só para o par (o IP de quem pediu, qualquer porta) e
  (o destino, qualquer porta). O app pede pela mesma família (IPv4 ou IPv6)
  pela qual vai alocar; o `endereco` volta nessa família.
- Recusas: 401 `credencial_invalida`; 403 `sem_direito` (sem
  `chamadas_pela_vps`) ou `cota_de_banda` (a conta passou do teto do mês); 400
  `destino_invalido` (torto, outra família, ou fora da internet: laço, rede
  privada, metadados da VPS, CGNAT); 429 `devagar` (10 por minuto por conta).

**A parte do app (não feita nesta frente):** a escada das chamadas pessoais
ganha o degrau 3, entre o TURN da Cloudflare da própria pessoa e a ponte de um
amigo. Com a `CredencialPremium` na memória e `chamadas_pela_vps`, o app pede
`/v1/turn` com o IP público do outro lado (o que o ponto de encontro já dá) e
usa `endereco`, `usuario` e `senha` como um servidor TURN comum, com o realm
`seele.sh`. Sem a credencial, ou com a chave geral desligada, o degrau não
aparece.

### A frota e as contas (rota interna)

Combinado com a frente da plataforma em 03/12:

- `PUT /interno/v1/servidores-na-vps/{id}` com `{conta_titular, codigo_do_servidor,
  host_da_frota, estado, bancado_por}` → 204;
- `GET /interno/v1/servidores-na-vps` → `{servidores: [{id, conta_titular,
  estado, bancado, sem_bancar_desde, aparencia_pendente?}]}`;
- os dois com os cabeçalhos `Seele-Frota-Carimbo` (segundos UNIX, ±300 s) e
  `Seele-Frota-Assinatura` (base64url sem `=`): a Ed25519 da chave da frota
  sobre `"seele/frota/interno/v1\n" + MÉTODO + "\n" + caminho + "\n" + carimbo
  + "\n" + sha256(corpo)` (o resumo em 32 bytes crus; o caminho sem a
  consulta);
- as contas conhecem a chave pública da frota por `--chave-da-frota <64 hex>`;
  sem ela, `/interno` responde 404.

### O controlador e o agente

HTTPS com TLS 1.3 mútuo, chaves Ed25519 e **alfinetes** (o SHA-256 do
certificado de cada ponta), sem autoridade certificadora. O agente nasce
sabendo o alfinete do controlador (vem no cloud-init) e recusa qualquer outro
cliente no aperto de mão. O controlador aprende o alfinete do agente no
registro: no primeiro contato aceita qualquer certificado, anota o que viu e
confere a prova `HMAC-SHA256(ficha, "seele/frota/registro/v1" || alfinete)`.
Quem estivesse no meio não teria como provar o próprio alfinete.

As ordens (`POST /v1/ordem`): criar, parar, dormir, acordar, apagar, aplicar
aparência, instalar mod e o teto da tela do uso justo (`teto_da_tela`, com
`teto: true|false`; ver «O uso justo de tráfego»). Criar leva o teto de anexos
do plano (`anexos_teto`, em bytes; obrigatório, e zero é
`400 anexos_teto_invalido`). `GET /v1/carga`: servidores, banda do mês, CPU e
**disco** (`disco: {total, livre, dos_servidores}`, em bytes: o `df -Pk` da
pasta dos servidores, sem os blocos do root, e o `du -sk` dela).
`GET /v1/servidores`: cada servidor com o tráfego do mês (`trafego_do_mes`,
em bytes) e se está com o teto da tela (`teto_da_tela`).

## Compilar

```sh
cargo build --release --locked -p seele-frota                     # seele-frota e seele-frota-agente
cargo build --release --locked -p seele-repasse --features servico --bin seele-repasse-servico
cargo build --release --locked -p seele-server --bin seeled       # para o pacote dos hosts
```

**O pacote dos hosts** é um `.tar.gz` com `seeled` e `seele-frota-agente` na
raiz, para Linux x86_64 (o plano padrão da Vultr):

```sh
tar -czf seele-frota-linux-x86_64.tar.gz -C target/release seeled seele-frota-agente
sha256sum seele-frota-linux-x86_64.tar.gz
```

Publique-o num endereço HTTPS (um release do GitHub serve) e passe a URL e o
SHA-256 ao controlador (`--pacote-url`, `--pacote-sha256`). O cloud-init de
cada host novo baixa e **confere o SHA-256** antes de instalar.

## Subir o controlador (desligado)

Na VPS do SEELE, como root:

```sh
install -d -m 700 /etc/seele-frota /var/lib/seele-frota/controlador
install -m 755 target/release/seele-frota /usr/local/bin/

# A chave pública da frota, para as contas, e o alfinete, para conferir:
seele-frota chave-publica --pasta /var/lib/seele-frota/controlador
```

Leve a chave pública (64 hex) ao `--chave-da-frota` do `seele-contas` (ver
`docs/implantar-contas.md`) e reinicie as contas.

O token da Vultr, quando for a hora de ligar (desligada, a frota não precisa
dele): crie a chave de API no painel da Vultr, **restrita ao IP da VPS do
SEELE**, e grave-a sem passar pelo histórico do shell:

```sh
install -m 600 /dev/null /etc/seele-frota/vultr.env
${EDITOR:-nano} /etc/seele-frota/vultr.env     # uma linha: SEELE_FROTA_VULTR_TOKEN=…
```

A unidade `/etc/systemd/system/seele-frota.service`:

```ini
[Unit]
Description=SEELE, o controlador da frota
After=network-online.target seele-contas.service
Wants=network-online.target

[Service]
Type=simple
EnvironmentFile=-/etc/seele-frota/vultr.env
ExecStart=/usr/local/bin/seele-frota \
    --escuta 127.0.0.1:8396 \
    --pasta /var/lib/seele-frota/controlador \
    --chave-do-servico <a chave pública das contas, base64url, a do planos.toml> \
    --contas http://127.0.0.1:8390 \
    --planos /etc/seele-contas/planos.toml \
    --ip-do-controlador <o IPv4 público desta VPS>
Restart=on-failure
RestartSec=5
UMask=0077
NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=/var/lib/seele-frota
ProtectHome=yes
PrivateTmp=yes

[Install]
WantedBy=multi-user.target
```

O Caddy termina o TLS e repassa:

```caddy
frota.seele.sh {
    reverse_proxy 127.0.0.1:8396
}
```

Conferir:

```sh
systemctl enable --now seele-frota
curl -s https://frota.seele.sh/v1/estado      # {"frota_ligada":false,"hosts":0,...}
```

## Ligar a frota

Só com a decisão do dono. Acrescente ao `ExecStart`:

```text
--frota-ligada \
--pacote-url https://…/seele-frota-linux-x86_64.tar.gz \
--pacote-sha256 <o sha256 do pacote>
```

Ligada, o controlador exige o token da Vultr e o pacote, e recusa subir sem
eles. Os números (padrões entre parênteses, **provisórios**):

| Opção | O quê |
|---|---|
| `--regiao` (`sao`), `--plano` (`vhp-1c-2gb`: High Performance, 1 vCPU, 2 GB, 50 GB NVMe), `--os` (`2136`, Debian 12 x64; confira em `GET /v2/os`) | o host novo |
| `--planos` (nenhum: 5 GiB para todos) | o `planos.toml` das contas, de onde sai o teto de anexos de cada servidor (`anexos_por_servidor_bytes`). Ver «O disco» abaixo |
| `--reserva-por-servidor` (1536 MiB) | o que se conta por servidor além dos anexos, no pior caso: banco, perfis e mods |
| `--folga-do-disco` (8 GiB) | o que fica livre em cada host mesmo com todos os servidores no pior caso |
| `--servidores-por-host` (20) | teto de servidores num host, contando os que dormem. Num host de 50 GB o disco limita antes (cerca de 5) |
| `--banda-por-host` (1500 GB) | teto de banda do mês num host (entrada e saída); fique abaixo da franquia do plano |
| `--hosts-no-maximo` (5) | **a trava de custo**: nunca mais hosts que isto |
| `--dias-para-devolver` (3) | um host vazio por mais que isto volta para a Vultr |
| `--carencia-dias` (7) | sem ninguém bancando, o servidor dorme depois disto, e é apagado depois de outro tanto dormindo |

O controlador pede **um host de cada vez**: enquanto um host pedido não
registra, nenhum outro é pedido. Um host que não registra em 30 minutos volta
para a Vultr.

## Adotar um host que já existe

Um host que a frota não pediu (a VPS do dono, por exemplo) entra pelo
`adotar-host`, sem a Vultr. Ele faz as duas coisas que o pedido à Vultr faz:
anota o host no banco com uma ficha sorteada, agora com o IP já sabido e a
marca **do dono**, e escreve o mesmo provisionamento do cloud-init como um
script de shell (`crates/seele-frota/src/cloud_init.rs`, `gerar_script`):
o usuário `seele`, o `agente.env`, as unidades, o pacote conferido pelo
SHA-256, o `ufw` e o teto do journald.

```sh
seele-frota adotar-host --ip <IPv4 público do host> \
    --ip-do-controlador <o IPv4 público desta VPS> \
    --pacote /root/seele-frota-linux-x86_64.tar.gz \
    --pacote-sha256 <o sha256 do pacote> \
    --saida /root/provisionar-<host>.sh
```

- `--pacote` aceita uma URL HTTPS ou, só aqui, o caminho no host do `.tar.gz`
  copiado antes (o script copia e confere o SHA-256 do mesmo jeito).
- **O script tem a ficha de registro.** Ele nasce `0600` e o comando não a
  mostra. Leve-o ao host sem abrir, rode como root (`sh <arquivo>`) e apague as
  duas cópias. Diferente do `user_data`, ele não fica guardado em lugar
  nenhum.
- O controlador registra o host no primeiro passo em que o agente responder,
  pelo IP anotado, sem perguntar à Vultr, e daí em diante o trata como
  qualquer outro (a carga, o disco, a admissão pelo pior caso).
- **Um host do dono nunca é devolvido**: nem vazio, nem sem registrar. A
  trava está no próprio `devolver`.
- Adotar de novo um host que ainda não registrou sorteia outra ficha e escreve
  outro script (o de antes deixa de valer). Um host já registrado não se
  adota de novo.
- O host adotado conta no `--hosts-no-maximo`.

Para a frota trabalhar **só** com hosts adotados, sem token da Vultr nenhum,
suba o controlador com `--frota-ligada --sem-vultr`: ele nunca fala com a
Vultr (nem se houver token no ambiente), e não exige `--pacote-url` nem
`--pacote-sha256`. Sem folga nos hosts adotados, o servidor espera na fila
(`criando`) e o registro diz «sem folga e sem a Vultr configurada».

## O disco

Cada servidor nasce com o **teto de anexos do plano** (Premium 5 GiB, Família
10 GiB no `planos.exemplo.toml`). O agente o grava antes da primeira subida
com o mesmo subcomando de quem hospeda numa VPS própria:

```sh
runuser -u seele -- env SEELE_DB=/var/lib/seele-frota/servidores/<id>/seele.db \
    seeled anexos <bytes>
```

O `seeled` nunca guarda mais que isso: ao encher, o anexo mais velho sai
(ADR 0027), e um arquivo sozinho não passa de 1/16 do teto.

**Como o plano é achado.** A credencial não diz o plano, diz os direitos; o
controlador lê o mesmo `planos.toml` das contas e acha o plano com os mesmos
`servidores_na_vps`, `chamadas_pela_vps` e `nomes_incluidos` (as contas montam
a credencial exatamente com esses números). Dois planos com servidor, os mesmos
direitos e tetos diferentes: o controlador não sobe e diz por quê. Uma
credencial que não casa com plano nenhum fica com 5 GiB, e o registro avisa.
**Mantenha o `--planos` da frota apontando para o mesmo arquivo das contas.**

**A admissão, pelo pior caso.** O pior caso de um servidor é o teto de anexos
mais a `--reserva-por-servidor`. Um servidor só entra num host se, depois de
pôr de lado o que os servidores de lá ainda podem crescer até o pior caso
deles, sobram o pior caso dele e a `--folga-do-disco`
(`crates/seele-frota/src/controlador/escolha.rs`). O sistema do host entra
medido pelo `df`, e não estimado. Um host sem disco medido não recebe ninguém;
sem lugar, o controlador pede host novo, até o `--hosts-no-maximo`, e depois o
servidor espera na fila (`criando`). Um servidor que não cabe nem num host
**vazio** não faz pedir host: o registro diz «não cabe nem no host vazio».

**Os mods não têm teto total** (ADR 0048): a reserva é uma estimativa. Se um
servidor passa dela, o que passou sai do livre medido e o host para de receber
servidores mais cedo, mas nada impede esse servidor de crescer. Acompanhe o
`disco_livre` dos hosts no banco do controlador.

A conta de quantos servidores cabem num host de 50 GB está no desenho
(`docs/superpowers/specs/2026-12-03-hospedagem-nomes-e-premium-design.md`,
«A conta do disco»).

## O uso justo de tráfego

Cada servidor na VPS do SEELE tem uma franquia de tráfego por mês (UTC),
entrada e saída somadas: `trafego_por_servidor_bytes` do plano no
`planos.toml` (300 GB no exemplo, nos dois planos). O controlador a grava no
servidor quando ele é pedido, como o teto de anexos; um plano sem o campo, ou
um servidor de antes dele, fica sem franquia.

**Quem mede: o agente**, pela contabilidade de IP do systemd. A unidade-modelo
`seele-cego@.service` tem `IPAccounting=yes`, e o agente lê

```sh
systemctl show -p IPIngressBytes -p IPEgressBytes --value seele-cego@<id>
```

a cada `GET /v1/servidores`, e guarda o acumulado do mês de cada servidor no
`estado.json` (o contador do kernel volta a zero quando a unidade reinicia; o
acumulado não). Num host instalado antes da 2.0.2, a unidade-modelo nova só
vale depois de `systemctl daemon-reload` e de cada instância reiniciar: até
lá, o tráfego daquele servidor fica em zero e ele não ganha teto.

**Quem decide: o controlador**, a cada passo: tráfego do mês ≥ franquia, e o
titular não é beta tester (`titular_beta` na rota interna das contas; a marca é
do administrador, `seele-contas conceder <e-mail> --beta`), e o servidor ganha
o teto. O titular virou beta, ou o mês virou (o agente zera o acumulado), e o
teto sai. A ordem só vai quando o que deve ser difere do que o agente diz que
é. Sem resposta das contas, nada muda naquele passo.

**Quem aplica: o `seeled`**, com o servidor no ar:

```sh
runuser -u seele -- env SEELE_DB=/var/lib/seele-frota/servidores/<id>/seele.db \
    seeled tela-teto 720p30     # ou: seeled tela-teto livre
```

O teto vale até o começo do mês seguinte (00:00 UTC do dia 1) e vence sozinho,
mesmo com o controlador fora do ar. O servidor relê a chave a cada 30 s, avisa
quem está dentro (`ServerMessage::TetoDaTela`, protocolo 18) e corta uma
transmissão de tela acima de 720p (o app 17 recebe
`ScreenShareOverHostUplink`). Voz, texto e anexos seguem iguais. Para tirar o
teto à mão, `seeled tela-teto livre`; o controlador o põe de novo no próximo
passo se o servidor ainda passa da franquia e o titular não é beta.

## Os hosts

O cloud-init (`crates/seele-frota/src/cloud_init.rs`) faz tudo no primeiro
boot: cria o usuário `seele`, escreve `/etc/seele-frota/agente.env`, a
unidade-modelo `seele-cego@.service` e a do agente, baixa e confere o pacote,
liga o `ufw` (SSH, a porta 8443/TCP **só para o IP do controlador**, e a faixa
9000–9499/UDP dos servidores), limita o registro do systemd a 500 MiB (o
padrão tomaria até 4 GiB do disco dos servidores) e liga o agente. Sem `--ip-do-controlador`, a
8443 fica aberta para todos: o TLS mútuo ainda recusa quem não é o
controlador, mas passe a opção.

**Por que systemd, e não processos filhos do agente:** cada servidor é uma
instância `seele-cego@<id>` com porta, pasta e arquivo de ambiente próprios.
O agente pode cair, ser atualizado ou reiniciar sem derrubar nenhum servidor;
o systemd reinicia quem cai e religa tudo no boot; e cada unidade tem o
endurecimento do `install.sh`, com `ReadWritePaths` só na pasta dela. O preço
é o agente rodar como root (para o `systemctl` e o `runuser`). Ele só aceita o
controlador no aperto de mão e só executa programas fixos, com argumentos que
já passaram pela forma estrita do id; nada do fio vira comando de shell.

Num host, para olhar (com SSH pela chave que a Vultr pôs, se houver):

```sh
systemctl status seele-frota-agente
systemctl list-units 'seele-cego@*'
journalctl -u seele-cego@<id> -f
ls /var/lib/seele-frota/servidores/      # uma pasta por servidor, de dono seele
```

## O retransmissor Premium

Numa VPS com IP público (a do SEELE serve), como root:

```sh
install -m 755 target/release/seele-repasse-servico /usr/local/bin/
install -d -m 700 /var/lib/seele-repasse
ufw allow 3478/udp
ufw allow 49152:65535/udp     # a faixa dos endereços repassados (a do --portas)
```

`/etc/systemd/system/seele-repasse-servico.service`:

```ini
[Unit]
Description=SEELE, o retransmissor Premium das chamadas pessoais
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart=/usr/local/bin/seele-repasse-servico \
    --chave-do-servico <a chave pública das contas, base64url> \
    --http 127.0.0.1:8397 \
    --turn-v4 0.0.0.0:3478 --ip-v4 <IPv4 público> \
    --turn-v6 [<IPv6 público>]:3478 --ip-v6 <IPv6 público> \
    --portas 49152-65535 \
    --teto-por-conta 20 --teto-mes 2000 \
    --uso /var/lib/seele-repasse/uso.json
Restart=on-failure
RestartSec=5
DynamicUser=yes
StateDirectory=seele-repasse
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes

[Install]
WantedBy=multi-user.target
```

A escuta IPv6 vai no endereço público, e não em `[::]:3478`: no Linux, com o
`net.ipv6.bindv6only = 0` de fábrica, o `[::]` também toma o IPv4 da porta, e
o serviço não sobe ao lado do `0.0.0.0:3478` («Address already in use»).
Visto no primeiro host, em 04/12/2026.

O Caddy:

```caddy
turn.seele.sh {
    reverse_proxy /v1/turn 127.0.0.1:8397
}
```

O uso por conta vai a `uso.json` a cada minuto e zera na virada do mês (UTC).
O contador do repasse inteiro sobe com o processo; reinicie o serviço no dia 1
(um `systemd` timer simples) para o teto do mês recomeçar também.

## A carência, passo a passo

1. A assinatura do titular acaba e ninguém contribui: as contas passam a
   responder `bancado: false` e `sem_bancar_desde`.
2. Passados `--carencia-dias`, o controlador manda **dormir** (`systemctl
   disable --now`; os dados ficam) e grava `estado: dormindo` nas contas, que
   avisam o titular por e-mail com a data do apagamento.
3. Se alguém volta a bancar, o servidor **acorda** no passo seguinte.
4. Passada mais uma carência dormindo, o controlador manda **apagar** (a pasta
   sai do host) e grava `estado: apagado`. O lugar no host e a cota da conta
   ficam livres; o host vazio volta para a Vultr depois de
   `--dias-para-devolver`.

## A aparência e os mods pelo painel

O painel manda às contas a ordem de aparência assinada pela chave da
identidade («aparencia-do-servidor» na mensagem `SEELE-CONTA-v1`, sobre o id,
o nome, a descrição e o SHA-256 da imagem e do banner). As contas guardam sem
ler. **O controlador confere** que a chave é a do titular do servidor e que a
assinatura bate (`crates/seele-frota/src/aparencia.rs`), e só então manda a
ordem ao agente, que a deixa em
`/var/lib/seele-frota/servidores/<id>/ordens-do-dono/`.

**Os mods** (2.0.5) não passam pelo painel: o dono os liga e desliga pelo app,
conectado ao servidor, como num servidor próprio (protocolo 19,
`DefinirConjuntoDeMods`; `crates/seele-server/src/mods/a_distancia.rs`). A
unidade sobe o `seeled` com `--mods /var/lib/seele-frota/servidores/%i`: os
pacotes ficam em `mod-packages/<hash>` e os dados de cada mod em
`mod-data/<id>`, na pasta da instância (que entra no `ReadWritePaths` e na
conta da `--reserva-por-servidor`). O `seeled` só aceita o pedido do
proprietário declarado e busca o pacote em `https://mods.seele.sh`, com o
catálogo e as revogações conferidos pela chave minisign embutida no binário
(a mesma do app) e o hash do pacote conferido antes de ligar. Essa é a única
saída de rede nova da instância: a unidade não tem `IPAddressDeny` e permite
`AF_INET`/`AF_INET6`, então a saída HTTPS já passa. Catálogo fora do ar é uma
recusa clara ao dono e nada muda; tirar mods não depende do catálogo. Num
servidor cego, um mod que lê mensagens é recusado. O jogo de um mod de
multiplayer continua rodando no computador de quem aceita: a VPS só repassa.

Para levar a unidade nova a um host que já existe (o cloud-init só a escreve
num host novo): instale o `seeled` 2.0.5 em `/usr/local/bin/seeled` (guarde o
anterior em `.bak`), troque `/etc/systemd/system/seele-cego@.service` pela
`UNIDADE_MODELO` (`crates/seele-frota/src/agente/executor.rs`; guarde a
anterior em `.bak`), `systemctl daemon-reload` e reinicie as instâncias
(`systemctl restart 'seele-cego@*'`). A ordem importa pouco: um `seeled`
anterior à 2.0.5 ignora o `--mods` (vem depois do endereço), e o 2.0.5 sem a
flag sobe com os mods desligados, como antes. Para voltar: os dois `.bak` no
lugar, `daemon-reload` e reinício; as pastas `mod-packages/` e `mod-data/`
podem ficar.

**Desde a 2.0.5 o `seeled` consome a ordem de aparência**
(`crates/seele-server/src/frota.rs`): a cada 5 s lê os `*-aparencia.ordem` da
caixa (o id é o nome da pasta do banco), confere a assinatura de novo contra o
`--proprietario`, passa as imagens pela mesma redução do app (ícone PNG de
8 KiB, versão animada em GIF, banner com o GIF preservado) e aplica como se o
dono tivesse mudado pelo app: quem está conectado vê na hora. Ordem torta, de
outra chave ou de outro servidor sai com registro; a mesma ordem de novo não
muda nada; de várias, vale a mais nova. Campo vazio não mexe (tirar o ícone
continua pelo app); a descrição é ignorada (o servidor não tem esse campo).

E o caminho de volta, **a aparência real**: o agente lê `seeled aparencia
--json` (só quando o banco muda) e a põe em cada servidor de `GET
/v1/servidores`; o controlador a leva às contas (`PUT …/aparencia-atual`,
com as imagens de até 4 MiB por `PUT /interno/v1/imagens-de-servidor/…`), e o
painel a lê em `GET /v1/servidores-na-vps` (`aparencia_atual`), com as
imagens só para o titular. Ver `docs/implantar-contas.md`.

**Desde a 2.0.6 os MODs também vêm do painel.** O dono pede o conjunto
inteiro no painel (`POST /v1/servidores-na-vps/{id}/mods`, assinado com a ação
`mods-do-servidor`); o controlador lê o `mods_pendente`, confere a assinatura
contra o titular (`seele_frota::mods_do_dono`) e, com o servidor no ar,
entrega `Ordem::InstalarMod` ao agente, que escreve `<carimbo>-mod.ordem` na
caixa `ordens-do-dono/`. A vigia do `seeled` (a mesma dos 5 s da aparência,
`frota::mods`) confere de novo contra o `--proprietario` e aplica pelo mesmo
caminho do `DefinirConjuntoDeMods` do app (`mods::a_distancia`): catálogo
assinado, hash publicado, revogações, a `base` contra o conjunto de agora.
Ordem de outra chave, de outro servidor, repetida ou mais velha que outra
junto sai sem mudar nada; «outra mudança em andamento» fica na caixa para a
próxima volta. A volta: o agente lê `seeled mods --json` junto com a
aparência (pelo banco) e o põe em `mods` de cada servidor; o controlador o leva
às contas (`PUT …/mods-atuais`, só quando muda), e o painel lê
`mods_atuais`. Um agente 2.0.5 entende a mesma `InstalarMod` e escreve a
mesma caixa, mas o `seeled` 2.0.5 não a lê: o pedido fica guardado até o
`seeled` ser trocado. O `seeled` precisa de `--mods` (a unidade da frota já o
passa).

## O que falta (os próximos passos)

- **Tirar o ícone ou o banner pelo painel.** A ordem de aparência só põe ou
  troca (campo vazio não mexe), porque `null` e `""` assinam igual; tirar
  continua pelo app.
- **Baixar a cópia cifrada na carência.** O desenho quer que o grupo possa
  levar o servidor dormindo para casa. Falta a ordem «exportar» no agente
  (`seeled backup` com a unidade parada, num `.tar` cifrado como já está) e uma
  rota autenticada no controlador para o titular baixar.
- **O servidor bancado só por contribuições.** Hoje só cria quem tem
  `servidores_na_vps` na credencial. A carência já respeita as contribuições
  (o `bancado` das contas), mas criar um servidor só com contribuições espera a
  cobrança existir.
- **O app**: a opção «Na VPS do SEELE» (frente F) e o degrau 3 da escada das
  chamadas (acima).
- **Provar o cloud-init num host de verdade**, com o dono, antes de ligar:
  nada aqui rodou contra a Vultr. O script do host adotado (acima) é o mesmo
  provisionamento e é o primeiro a rodar num host de verdade. Em especial, conferir que o endurecimento da
  unidade do agente (`NoNewPrivileges`, `ProtectHome`, `PrivateTmp`) não
  atrapalha o `runuser` e o `systemctl`.
- **Teto de disco para os mods.** O ADR 0048 decidiu que não há; numa frota
  paga, um mod sem teto pode encher um host. Decisão do dono, se quiser rever.
- **Um controlador só.** Se ele cair, os servidores continuam no ar (o agente e
  o systemd não dependem dele), mas ninguém novo entra e a carência para. O
  banco é um SQLite em `/var/lib/seele-frota/controlador/controlador.db`: entra
  no mesmo backup cifrado das contas.

## Testar sem a Vultr

```sh
CARGO_BUILD_JOBS=3 cargo test -p seele-frota
CARGO_BUILD_JOBS=3 cargo test -p seele-repasse
```

Os testes da frota sobem a API da Vultr e as contas de mentira em
`127.0.0.1`, agentes de verdade com um executor de mentira (nenhum
`systemctl`), e andam um relógio de mentira para a carência. Os do repasse
alocam de verdade com a credencial que o `/v1/turn` emite.
