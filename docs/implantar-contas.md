# O serviço de contas, e como implantá-lo

O `seele-contas` é o servidor da conta SEELE opcional
(`docs/superpowers/specs/2026-12-01-conta-seele-design.md`). Ele roda na VPS do
ponto de encontro, **num processo separado**, com usuário e serviço próprios,
atrás do mesmo proxy TLS. Se ele cair, o login fica indisponível, e mais nada:
ligar, hospedar e entrar em servidores continuam como sem conta.

**Implantado em 03/12/2026** na VPS de produção, com este roteiro:

- o serviço do systemd `seele-contas` (`DynamicUser=yes`), com o banco em
  `/var/lib/seele-contas/contas.db`, ouvindo só em `127.0.0.1:8390`;
- o Caddy termina o TLS de `contas.seele.sh` e repassa para ele;
- o e-mail sai pela Brevo, em SMTP `starttls` na porta 587, com o remetente
  `contas@seele.sh` e o responder-para `contact@seele.sh`; a senha do SMTP fica
  no arquivo de ambiente `/etc/seele-contas/smtp.env` (modo `600`), e só lá;
- os cinco e-mails saem em `multipart/alternative`, com a imagem
  `https://contas.seele.sh/email/chama@2x.png` servida pelo próprio serviço.

O resto deste documento é o roteiro, para refazer a implantação ou mudar de
máquina.

## O que ele guarda, e o que não consegue ler

Por conta, num SQLite:

| Dado | Para quê | Ele lê? |
|---|---|---|
| a chave pública da identidade | é a conta (ADR 0061); confere as assinaturas | sim, é pública |
| o e-mail | entrar e ser avisado de entrada nova | sim |
| o sal da senha | o aparelho refaz o Argon2id da senha | sim (não serve sem a senha) |
| o hash Argon2id da chave de autenticação | conferir o «entrar» | não dá a chave de volta |
| o cofre | a chave da identidade cifrada no aparelho | **não**: a chave do cofre nunca sai do aparelho |
| as listas (servidores, amigos, perfil, preferências) | sincronizar | **não**: cifradas por item com a chave das listas |
| os aparelhos conectados | listar e encerrar | o nome que a pessoa deu, criado e visto por último |

A senha nunca chega aqui. O e-mail é só o jeito de entrar e de ser avisado: um
link por e-mail sozinho **não** troca a senha (decisão B do desenho).

**Texto curto para a tela de LGPD** (rascunho, para o C3/C4 ajustarem):

> A conta guarda no servidor de contas do SEELE o seu e-mail, a sua chave
> pública e, cifrados de um jeito que só os seus aparelhos abrem, a sua chave e
> as suas listas. Apagar a conta apaga tudo isso do servidor na hora; as cópias
> de segurança cifradas expiram em 30 dias. Você pode baixar tudo o que o
> servidor tem da sua conta em Configurações › Conta › Exportar.

## O contrato da API

JSON sobre HTTPS, prefixo `/v1`, como no plano
(`docs/superpowers/plans/2026-12-01-alcance-e-conta.md`, «Contrato da API»). O
que o plano deixava em aberto, fechado com o coordenador para o C2 tipar igual:

- **Binário em base64url sem padding.** Tamanhos exatos: `chave_publica` 32 B,
  `sal` e `novo_sal` 16 B, `hash_auth_cliente`/`auth`/`novo_auth` 32 B,
  `desafio` 32 B, `assinatura` 64 B. Tetos: `cofre` 4 KiB, cada `cifrado`
  64 KiB.
- **A assinatura** é Ed25519 (conferida com `verify_strict`) sobre
  `"SEELE-CONTA-v1\n" + acao + "\n" + desafio + "\n" + hex(sha256(corpo))`, com
  `desafio` o texto base64url como veio no JSON, o resumo em hex minúsculo, e o
  **corpo** sendo o texto exato de cada campo da ação, como foi mandado,
  seguido de `\n`:
  - `criar-conta`: `chave_publica`, `email`, `sal`, `hash_auth_cliente`, `cofre`
  - `trocar-senha`: `chave_publica`, `novo_sal`, `novo_auth`, `novo_cofre`
  - `apagar-conta`: `chave_publica`

  O rótulo e o tamanho (sempre bem mais de 32 bytes) impedem que um servidor
  0.15 malicioso, que assina qualquer desafio de 32 bytes, obtenha uma
  assinatura que valha aqui (decisão J, ADR 0061).
- **O desafio** vale 2 minutos e uma vez só: é gasto antes da assinatura ser
  olhada, então uma assinatura errada também o queima.
- **`POST /v1/senha` e `DELETE /v1/conta` levam `chave_publica`**: pela frase
  não há sessão para dizer de quem é a conta. Com sessão, ela tem de ser da
  mesma conta (senão 403). Quem autoriza é a assinatura, com ou sem sessão.
  Trocar a senha derruba as outras sessões da conta (a de quem trocou fica).
- **Sessão:** `Authorization: Bearer <sessao>` (32 B em base64url). Acaba com
  `POST /v1/sair`, com o encerramento pela lista, com a troca de senha, ou
  depois de 90 dias sem uso.
- **`GET /v1/aparelhos`** → `{aparelhos:[{id, nome, criado_em, visto_em}]}`,
  tempos em segundos Unix, `nome` = o `aparelho` do `/v1/entrar` (1 a 64
  caracteres, sem controle). O `id` não é a sessão.
- **`POST /v1/entrar`** exige o e-mail confirmado: com a chave de autenticação
  certa e o e-mail ainda não confirmado, 403 `email_nao_confirmado`. E-mail
  inexistente e chave errada dão a mesma resposta (401 `credenciais`), no mesmo
  tempo (o Argon2id roda contra um hash qualquer).
- **`POST /v1/contas`** responde 201. Se o e-mail já é de outra conta
  confirmada, a resposta é **a mesma** 201, nada é criado, e o dono do endereço
  recebe um aviso: o serviço não conta quais e-mails têm conta (como o
  `/v1/sal`). A mesma chave com conta confirmada dá 409 `conta_existe`. Uma
  tentativa pendente (não confirmada) do mesmo e-mail ou da mesma chave é
  substituída pela nova; pendentes somem em 48 h.
- **`POST /v1/sal`** devolve o sal da conta, ou, para e-mail sem conta, um sal
  falso de 16 B, estável (HMAC de um segredo guardado no banco), igual entre
  reinícios.
- **Confirmar o e-mail:** o link do e-mail é `GET <url-publica>/confirmar?token=…`,
  uma página com um botão; o botão faz `POST /confirmar` (formulário). O GET
  sozinho **não** confirma, porque leitores de e-mail e antivírus abrem links
  para olhar. O `POST /v1/confirmar {token}` em JSON também vale. O token vale
  48 h e uma vez.
- **Listas:** o servidor dá a versão. `POST /v1/listas {itens:[{id, apagado,
  cifrado}]}` → `{versao, itens:[{id, versao}]}`: cada item recebe a próxima
  versão da conta, na ordem do pedido, e o pedido é tudo ou nada. `GET
  /v1/listas?desde=N` → `{itens:[{id, versao, apagado, cifrado}], versao}` com
  os itens de versão maior que `N` (sem `desde`, desde zero). Apagar é
  `apagado: true` (e o `cifrado` pode ir vazio): a marca fica e os outros
  aparelhos a veem. Qual mudança vence é o cliente que decide, pela junção por
  item (o servidor não lê o que está cifrado). `id`: 1 a 64 caracteres de
  `A-Z a-z 0-9 - _ . :`. Até 500 itens por pedido, corpo até 4 MiB.
- **`GET /v1/exportar`** → `{conta:{chave_publica, email, confirmada,
  criada_em, sal, cofre, versao}, aparelhos:[…], itens:[…]}`. Fora dele, de
  propósito: o hash da chave de autenticação e as sessões.
- **`DELETE /v1/conta`** apaga na hora a conta, as sessões, os itens, as
  confirmações, os contadores de tentativa e a fila de e-mail para aquele
  endereço. Sobra só o aviso «a sua conta foi apagada», até ele ser mandado.
- **Erros:** `{erro: "<código>"}`. Os códigos: `pedido_invalido` (400),
  `token_invalido` (400), `nao_autorizado` (401 sem sessão válida, 403 sessão de
  outra conta), `credenciais` (401), `desafio_invalido` (403),
  `assinatura_invalida` (403), `email_nao_confirmado` (403), `nao_encontrado`
  (404), `conta_existe` (409), `grande_demais` (413), `cota` (413), `limite`
  (429), `interno` (500).

### Limites (padrão)

Contados no banco, numa janela fixa de 15 minutos, então um reinício não zera
ninguém. Por IP (no IPv6, por /64): 120 desafios, 10 contas criadas, 60 sais,
30 confirmações, 30 tentativas de entrar, 20 pedidos assinados (senha, apagar),
1200 pedidos com sessão. Por conta: 10 tentativas **erradas** de entrar, de
qualquer IP; na 11ª, nem a senha certa entra até a janela passar. Cota por
conta: 5000 itens e 16 MiB de listas cifradas.

No máximo 2 a 8 pedidos (um por núcleo) rodam ao mesmo tempo; os outros esperam
a vez. Cada Argon2id custa 19 MiB, e sem esse teto uma enxurrada de
`/v1/entrar` de muitos IPs esgotaria a memória de uma VPS pequena.

### CORS

A página do navegador (C4) chama a API de outra origem. Só as origens dadas em
`--origem` recebem `Access-Control-Allow-Origin` (e a prévia `OPTIONS`
responde 204 com `GET, POST, DELETE` e os cabeçalhos `authorization,
content-type`).

São duas origens em produção, cada uma com o seu `--origem`:

- `https://seele.sh`, a página do navegador, que **entra** na conta;
- `https://get.seele.sh`, a página de **criar** conta do site
  (`get.seele.sh/conta/`, desde 03/12/2026; acréscimo à decisão F do desenho
  da conta). Ela chama `POST /v1/desafio`, `POST /v1/contas` e
  `POST /v1/confirmar`. Sem esta linha o navegador barra a resposta, e a
  página diz que o serviço não respondeu.

A comparação é exata (esquema, domínio, sem barra no fim):
`crates/seele-contas/tests/binario.rs`,
`as_duas_origens_da_implantacao_ganham_cors_para_criar_a_conta`.

## Compilar

```sh
cargo build --release -p seele-contas
```

Diferente do ponto de encontro, este compila C: o SQLite vem embutido
(`rusqlite` com `bundled`) e o TLS do SMTP usa o `ring`. A VPS precisa de um
compilador de C (`apt install build-essential`), ou compile numa máquina com o
mesmo sistema e copie o binário.

## Subir

### Usuário, pastas e a senha do SMTP

```sh
sudo install -m 0755 target/release/seele-contas /opt/seele/seele-contas
sudo install -d -m 0750 /etc/seele-contas
# A senha do SMTP, num arquivo que só o root lê (o systemd a entrega ao serviço):
sudo sh -c 'umask 077; printf "SEELE_CONTAS_SMTP_SENHA=%s\n" "a-senha-do-provedor" > /etc/seele-contas/smtp.env'
```

A senha vai por variável de ambiente, nunca em argumento: qualquer usuário da
máquina lê os argumentos de um processo em `ps`.

### O serviço do systemd

`/etc/systemd/system/seele-contas.service`:

```ini
[Unit]
Description=SEELE — serviço de contas
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/opt/seele/seele-contas \
    --banco /var/lib/seele-contas/contas.db \
    --escuta 127.0.0.1:8390 \
    --url-publica https://contas.seele.sh \
    --confiar-proxy \
    --origem https://seele.sh \
    --origem https://get.seele.sh \
    --correio smtp --smtp-modo starttls --smtp-host smtp.provedor.exemplo \
    --smtp-remetente contas@seele.sh --smtp-usuario contas@seele.sh \
    --responder-para contact@seele.sh
EnvironmentFile=/etc/seele-contas/smtp.env
Restart=always
DynamicUser=yes
StateDirectory=seele-contas
StateDirectoryMode=0700
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes

[Install]
WantedBy=multi-user.target
```

`DynamicUser=yes` com `StateDirectory=` dá ao serviço um usuário próprio e só a
pasta `/var/lib/seele-contas` para escrever (o banco, o WAL dele). Ele não lê o
ponto de encontro e o ponto não o lê.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now seele-contas
journalctl -u seele-contas -f      # «seele-contas: ouvindo em 127.0.0.1:8390»
```

`--confiar-proxy` é o que faz o limite por IP contar o IP de quem pede, e não o
do Caddy: com ele, o serviço lê o **último** endereço do `X-Forwarded-For`, e
só quando a conexão vem do loopback (o proxy na mesma máquina). Sem ele, todo
mundo divide um limite só.

### O proxy TLS

Um nome próprio no Caddy que já termina o TLS do `--sinal` (mesma porta 443,
nada novo no firewall), com o certificado emitido e renovado por ele:

```
contas.seele.sh {
    reverse_proxy 127.0.0.1:8390
}
```

O `reverse_proxy` passa todos os caminhos, inclusive a imagem dos e-mails
(`/email/chama@2x.png`, ver abaixo): nada a mais no Caddy. Valide antes de
aplicar (`caddy validate --config <arquivo> --adapter caddyfile`) e guarde a cópia de antes, como no `docs/ponto-de-encontro.md`. O
serviço não fala TLS, e só ouve no loopback.

### O e-mail

`--correio smtp` com `--smtp-modo`:

- `starttls` (padrão, porta 587): começa em claro e sobe o TLS; se o servidor
  não anunciar `STARTTLS`, **não manda** (sem rebaixamento).
- `implicito` (porta 465): TLS desde o primeiro byte.
- `local` (porta 25): sem TLS, só para um SMTP na própria máquina (um `postfix`
  que repassa); recusado para qualquer outro host. Sem senha.

O certificado do SMTP é conferido pelas raízes do sistema. A autenticação é
`AUTH PLAIN`, só por dentro do TLS. O remetente precisa estar autorizado no
provedor (SPF/DKIM do domínio são do provedor de e-mail, não daqui).

#### O que sai

Os 5 avisos (confirmar o e-mail, «já tem conta», entrada nova, senha trocada,
conta apagada) são os do protótipo aprovado (`prototipos-email/`), copiados
para `crates/seele-contas/src/correio/modelos/`:

- **`multipart/alternative`**: o texto puro primeiro, o HTML depois, as duas
  partes em quoted-printable (linhas de até 76 caracteres) e o assunto em UTF-8
  pelo RFC 2047.
- **`From: SEELE <remetente>`**: o endereço é o `--smtp-remetente`, o nome de
  exibição é sempre SEELE.
- **`Reply-To: contact@seele.sh`** (mude com `--responder-para`): quem responde
  «Dúvidas? Responda a este e-mail» cai no contato do site. **Esse endereço
  precisa receber.**
- **`Auto-Submitted: auto-generated`** (RFC 3834), para resposta automática de
  férias não voltar. **Sem `List-Unsubscribe`** e sem link de descadastro: são
  avisos da conta, não lista, e o rodapé diz isso.
- **A data no horário de Brasília**, como «3 de dezembro de 2026, às 14:32
  (horário de Brasília)» (UTC−3 fixo: o Brasil não tem horário de verão desde
  2019). O cabeçalho `Date` continua no formato do RFC 5322, em UTC.
- **O nome do aparelho e o link são escapados no HTML** e limpos de caracteres
  de controle e de direção no texto: o nome vem de quem entra na conta.

#### A imagem: a Chama

A única imagem dos e-mails é a Chama do topo, em
`https://contas.seele.sh/email/chama@2x.png`. **O próprio serviço a serve**
(`GET` e `HEAD /email/chama@2x.png`, `image/png`, embutida no binário), com
`Cache-Control: public, max-age=31536000, immutable`: o proxy de imagens do
Gmail e afins guarda e não volta a pedir. A URL é a mesma para todo mundo, sem
parâmetro: buscá-la não diz quem abriu. Não depende do site estar publicado.
Uma Chama nova pede um nome de arquivo novo (por causa do cache de um ano).
Sem a imagem (leitor que bloqueia), o nome SEELE continua em texto logo abaixo.

#### Na Brevo: rastreio desligado

**Desligue o rastreio de abertura e o de cliques dos e-mails transacionais**
(nas configurações de rastreio dos e-mails transacionais da Brevo; o nome do menu muda de tempos em tempos). Ligados, a
Brevo injeta um pixel invisível em cada e-mail e troca cada link por um link
dela, inclusive o de confirmação, e o serviço passa a contar quem abriu o quê.
Confira no primeiro e-mail real (o código-fonte, «mostrar original» no Gmail):
nenhuma imagem além de `contas.seele.sh/email/chama@2x.png`, nenhum link fora de
`seele.sh` e `contas.seele.sh`, e as duas partes (`text/plain` e `text/html`).
As regras de `prototipos-email/ferramentas/conferir.mjs` dizem o que procurar.

#### A fila

Os e-mails vão por uma fila no banco: o pedido HTTP grava, o entregador manda a
cada 2 segundos e apaga. Uma falha volta à fila com espera crescente (1, 2, 4…
minutos, até 1 hora) e desiste depois de 10 tentativas. Uma queda do processo
não perde mensagem nenhuma.

### Testar a implantação antes do SMTP

`--correio registrar --registro /var/lib/seele-contas/correio.log` escreve cada
mensagem inteira no arquivo em vez de mandar: primeiro o texto puro, legível
(o link de confirmação se copia dali), depois a mensagem MIME exatamente como
iria para o SMTP, com os cabeçalhos (o remetente é o `--smtp-remetente`, ou
`contas@seele.sh` sem ele). **Só para testar:** o link de confirmação fica no
arquivo. Um teste de fumaça:

```sh
curl -s -X POST https://contas.seele.sh/v1/desafio -d '{}'
# {"desafio":"…43 caracteres…"}
curl -s -X POST https://contas.seele.sh/v1/sal -d '{"email":"teste@exemplo.com"}'
# {"sal":"…22 caracteres…"} — o mesmo a cada vez
curl -sI https://contas.seele.sh/email/chama@2x.png
# HTTP/2 200, content-type: image/png, cache-control: public, max-age=31536000, immutable
```

## O backup, cifrado e fora da VPS

O banco é pequeno e quase todo cifrado, mas o e-mail e a chave pública de cada
conta estão nele em claro: a cópia sai da VPS **cifrada**, para uma chave cuja
parte privada **não** está na VPS. Com o [`age`](https://age-encryption.org/)
(BSD-3-Clause):

```sh
# Uma vez, na máquina do dono (não na VPS): a chave do backup.
age-keygen -o seele-contas-backup.key     # guarde fora da VPS; mostra a pública
```

Na VPS, `/usr/local/sbin/seele-contas-backup` (dono root, `0700`):

```sh
#!/bin/sh
set -eu
DIA=$(date -u +%Y-%m-%d)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
# O `.backup` do sqlite3 é consistente com o serviço rodando (WAL).
sqlite3 /var/lib/seele-contas/contas.db ".backup '$TMP/contas.db'"
age -r age1...a-chave-publica... -o "$TMP/contas-$DIA.db.age" "$TMP/contas.db"
# O destino fora da VPS: um bucket (rclone) ou outra máquina (rsync/scp).
rclone copy "$TMP/contas-$DIA.db.age" backup-remoto:seele-contas/
# Guarda 30 dias: é o prazo dito no texto da LGPD.
rclone delete --min-age 30d backup-remoto:seele-contas/
```

E um timer diário (`/etc/systemd/system/seele-contas-backup.{service,timer}`,
`OnCalendar=daily`). **Teste a volta** uma vez, numa máquina qualquer:

```sh
age -d -i seele-contas-backup.key -o contas.db contas-AAAA-MM-DD.db.age
sqlite3 contas.db 'PRAGMA integrity_check; SELECT COUNT(*) FROM contas;'
```

Quem apaga a conta some do banco na hora e das cópias quando a última que o
tinha passar de 30 dias.

## Mudar de máquina

Todo o estado é o arquivo do banco (com o segredo do sal falso dentro). Pare o
serviço, copie `contas.db` (ou volte o último backup), suba na máquina nova com
os mesmos argumentos e aponte o DNS de `contas.…` para ela. As sessões e os
pendentes continuam valendo; o sal falso de cada e-mail continua o mesmo.

## O que o serviço escreve no registro

Só a linha de subida, erros internos e falhas de entrega de e-mail (com a
resposta do SMTP). Nenhum pedido é registrado: nem IP, nem e-mail, nem
sessão. No modo `registrar`, as mensagens inteiras (por isso ele é só para
teste).

## Se você for mexer no código

`crates/seele-contas`: `rotas.rs` (o contrato), `http.rs` (o HTTP e o CORS),
`banco.rs` (o esquema), `cripto.rs`, `limites.rs`, `correio/` (a fila em
`mod.rs`, os textos em `textos.rs`, o MIME em `mime.rs`, o SMTP em `smtp.rs`).

Os modelos dos e-mails (`correio/modelos/`) e os exemplos dos testes
(`tests/emails/`) são cópias do protótipo: mude lá
(`prototipos-email/ferramentas/gerar.mjs`), rode `node gerar.mjs` e `node
gerar.mjs --modelo`, e copie `modelos/html`, `modelos/texto` e a Chama para
`correio/modelos/`, e `html/` e `texto/` para `tests/emails/`. O
`tests/modelos.rs` falha se as cópias divergirem do protótipo. Os testes de integração falam HTTP com um serviço de verdade
numa porta local (`tests/`), um arquivo por parte do contrato, e o
`tests/smtp.rs` conversa com um servidor SMTP de teste com TLS.

```sh
CARGO_TARGET_DIR=$PWD/target cargo test -p seele-contas
cargo clippy -p seele-contas --all-targets -- -D warnings
```
