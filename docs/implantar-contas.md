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
| as imagens do perfil (foto e capa, desde a 2.0.2) | o perfil inteiro em todos os aparelhos | **não**: cifradas com uma subchave das listas; o serviço vê só o id e o tamanho |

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

### O cofre de imagens do perfil (desde a 2.0.2)

O perfil inteiro (nome, pronomes, status, bio, cor, efeito, foto e capa)
viaja entre os aparelhos como um item das listas, o `perfil_completo`, cifrado
como os outros. O item leva só a referência de cada imagem
(`{id, tipo, bytes, sha256}`); os bytes ficam num cofre à parte, porque uma
foto não cabe nos 64 KiB de um `cifrado`. O item `perfil` antigo continua, só
com o nome, para o app 2.0.1.

- **`PUT /v1/imagens/{id}`**, com sessão, o corpo **cru**
  (`application/octet-stream`, não JSON): a imagem selada no aparelho
  (`seele_conta::imagens`, AES-256-GCM com a subchave
  `HKDF(raiz, "seele-listas-v1/imagens")`; dentro, o tipo e os bytes). → `{id,
  bytes, usados, cota}`. O mesmo `id` de novo substitui a imagem, e o tamanho
  de antes sai da conta. Corpo vazio: 400.
- **`GET /v1/imagens/{id}`** → os bytes como vieram (`application/octet-stream`,
  `cache-control: no-store`), ou 404. **`DELETE /v1/imagens/{id}`** → `{}`, ou
  404.
- **O `id`** são 32 bytes aleatórios do aparelho em base64url (43
  caracteres); qualquer outra forma é 400. Cada conta tem o seu cofre: o mesmo
  id em outra conta é outra imagem, e uma conta não lê nem apaga a da outra
  (404).
- **Teto do corpo:** 10 MiB + 94 bytes (a maior imagem, 10 MiB em claro, e o
  envelope da cifra), só nos caminhos `/v1/imagens/`; um byte a mais é 413
  `grande_demais` antes da rota. As outras rotas seguem com os tetos delas.
- **Cota:** 25 MiB de imagens cifradas por conta
  (`Limites.bytes_de_imagens_por_conta`), à parte dos 16 MiB das listas.
  Passar dela é 413 `cota`, e nada fica. Quem troca a foto grava a nova, grava
  o item que aponta para ela e só então apaga a antiga; o app, ao bater na
  cota, apaga as imagens que nenhum perfil aponta (pelo exportar) e tenta de
  novo. Cada pedido ao cofre conta no limite de pedidos com sessão por IP, e
  o CORS é o das outras rotas com sessão.
- **Quem confere o que chegou é o aparelho:** a imagem aberta tem de ter o
  `sha256` que o item do perfil diz, senão fica de fora. O serviço não sabe
  qual imagem é de qual perfil.
- **Exportar e apagar:** o `GET /v1/exportar` ganha `imagens:[{id, bytes,
  criada_em}]` (sem os bytes cifrados, que a pessoa baixa um a um pelo `GET`);
  o `DELETE /v1/conta` apaga as imagens junto com a conta (a tabela `imagens`
  cai em cascata com a linha da conta).
- **O banco:** a tabela nova `imagens` é criada na abertura (`CREATE TABLE IF
  NOT EXISTS`), sem passo de migração à mão. Ela mora no mesmo SQLite, então o
  backup de baixo a leva junto; conte até 25 MiB por conta no tamanho dele.

### A espera longa da conta (desde a 2.0.7)

`GET /v1/eventos?listas=<n>&aparencia=<hex>&conta=<hex>&efeitos=<n>`, com a
sessão: responde `{"listas", "aparencia", "conta", "efeitos"}` **na hora** se
alguma marca difere da que veio (ou se faltou alguma: é como o aparelho
aprende as de agora), **quando a conta muda** enquanto espera, ou depois de
25 s com as mesmas marcas. É o que leva ao app aberto, sem F5 e sem sair, o
perfil trocado no painel ou noutro aparelho e a aparência de um servidor na
VPS (`crates/seele-contas/src/eventos.rs`, onde está a conta do custo contra
o relógio curto e o SSE).

- `listas` é a versão das listas (a do `GET /v1/listas`); `aparencia` resume
  os servidores da conta na VPS (id, estado, código e aparência real, sem a
  hora do relato); `conta` resume o plano e a marca beta; `efeitos` é a
  marca global `meta.marca_dos_efeitos`.
- Quem espera não segura vaga de rota (o teto dos Argon2id); o acordar é por
  conta, em memória: um reinício só faz cada aparelho pedir de novo.
- Limites: por IP, a chave `eventos`, com 6 × `sessao_por_ip` (NAT de
  operadora); por conta, 16 esperas ao mesmo tempo (a 17ª é `429 devagar`).
- Erros: `401 nao_autorizado` (sem sessão, ou a conta foi apagada enquanto
  esperava), `400 invalido` (marca torta).
- Proxy: o `reverse_proxy` do Caddy não corta resposta lenta por padrão; um
  proxy com prazo de leitura precisa de mais de 25 s.

### A plataforma: Premium, família, nomes (desde a 2.0.2, desligada)

O desenho de hospedagem, nomes e Premium
(`docs/superpowers/specs/2026-12-03-hospedagem-nomes-e-premium-design.md`,
pedaço B) deu ao serviço os **direitos**: a assinatura, a família, os nomes
personalizados (`seele://serginho`), a credencial Premium e o registro dos
servidores da frota. Nada disso guarda conteúdo de servidor. Tudo existe e
funciona **atrás da chave geral desligada**, com o pagamento numa tomada vazia
(`Cobranca`, hoje só `SemCobranca`).

**A chave geral** (`--premium-ligado`, desligada por padrão). Desligada, as
rotas de leitura funcionam e toda rota que **contrata, compra ou cria**
responde `403 premium_em_breve`: `POST /v1/assinatura`, `POST /v1/nomes` além
da cota do plano (a compra avulsa), `POST /v1/familia/convites` e
`POST /v1/familia/aceitar`. Desde a 2.0.6, **os nomes incluídos no plano** de
quem tem assinatura em vigor (a concessão do administrador incluída) se
reservam mesmo com a chave desligada. Gerir o que já existe
continua valendo (apontar ou largar um nome, sair da família, pedir a
credencial), para o dono testar com a concessão manual (abaixo).

**Os direitos de uma conta** vêm da assinatura atual dela (`ativa`, dentro do
prazo) ou, para um membro de família, da do titular: o membro ganha as
chamadas pela VPS, e a cota de servidores e de nomes fica com o titular
(escolha do coordenador). O estado de uma assinatura muda **só** por um aviso
da cobrança ou pela concessão do administrador; `DELETE /v1/assinatura` pede o
cancelamento ao provedor e espera o aviso dele.

**O relógio dos direitos** roda junto com a limpeza, a cada 2 segundos:

- assinatura `ativa` que passou de `ate` → `em_carencia` por `carencia_dias`;
  depois → `encerrada`;
- nome incluído de conta sem assinatura que valha, ou nome com prazo vencido →
  `guardado` por `carencia_dias` (não resolve, e ninguém o reserva); se a
  assinatura volta na guarda, o nome volta; passada a guarda → `liberado`.

#### Os números: `--planos`

O `planos.toml` (exemplo em `crates/seele-contas/planos.exemplo.toml`, com
os preços do dono de 03/12: Premium R$ 30, Família R$ 50) tem, por plano,
`id`, `nome`, `preco_centavos` e `moeda` (os dois juntos ou nenhum; ter preço
não cobra nada com a chave geral desligada),
`servidores_na_vps`, `nomes_incluidos`, `pessoas_na_familia` (só no plano
família, contando quem assina), `chamadas_pela_vps` e
`anexos_por_servidor_bytes` (o teto de anexos de cada servidor na VPS do
SEELE; quem o aplica é a frota, `seele-frota --planos`, ver
`docs/implantar-frota.md`) e `trafego_por_servidor_bytes` (o uso justo de
tráfego de cada servidor por mês, 300 GB no exemplo; também aplicado pela
frota); e, fora dos planos,
`nome_avulso_preco_centavos`, `carencia_dias` (padrão 30) e
`chave_publica_do_servico`. Campo desconhecido é erro na subida. Sem
`--planos`, nenhum plano: o painel mostra «Grátis» e nada para contratar.

#### A chave do serviço: `--chave-do-servico`

A chave Ed25519 que assina a credencial Premium e o apontamento de um nome. O
arquivo tem a semente em base64url; **nunca** vai ao repositório, a um registro
ou a uma saída. Se ele não existe, a subida (ou `seele-contas chave-publica`)
gera uma chave nova e o cria com modo `600`; se existe e outros usuários o
leem, o serviço **não sobe** e pede `chmod 600`. Só a pública é impressa.

- Com `DynamicUser=yes`, ponha a chave **na pasta de estado**
  (`/var/lib/seele-contas/servico.chave`): é a única que o serviço lê e
  escreve. Na primeira subida ele a cria ali e diz no registro a linha para o
  `planos.toml` (`chave_publica_do_servico = "…"`).
- Se o `planos.toml` publica uma pública que não é a desta chave, o serviço
  **não sobe**: quem confere recusaria toda credencial.
- **Perder a chave muda a pública**, e o app embute a do serviço oficial: ela
  entra no backup cifrado, junto com o banco (ver «O backup»).
- Sem `--chave-do-servico`, `POST /v1/credencial` e `GET /v1/resolver/{nome}`
  respondem `503 sem_chave_do_servico`.

#### A frota: `--chave-da-frota`

A chave pública Ed25519 do controlador da frota, em 64 hexadecimais (o
controlador a imprime com `seele-frota chave-publica`). Sem ela, tudo em
`/interno/` responde 404.

#### A concessão manual: `seele-contas conceder | revogar | listar`

Rodado na VPS pelo dono, **sem rota HTTP**: é a única exceção à chave geral, e
é como o dono testa tudo de verdade com o Premium fechado ao público. Escreve
direto no banco, com o serviço no ar (o SQLite em WAL aceita os dois):

```sh
C="sudo /opt/seele/seele-contas"
B="--banco /var/lib/seele-contas/contas.db"
$C conceder $B --planos /etc/seele-contas/planos.toml --email ana@exemplo.com --plano premium --dias 30
$C conceder $B --email ana@exemplo.com --nome serginho --codigo XXXXX-XXXXX-XXXXX-XXXXX   # [--dias N]
$C revogar  $B --planos /etc/seele-contas/planos.toml --email ana@exemplo.com   # a assinatura
$C revogar  $B --nome serginho                                                  # libera o nome
$C conceder $B --email dono@exemplo.com --beta     # turma beta e isenção do uso justo
$C conceder $B --email amigo@exemplo.com --beta --sem-isencao   # só a turma
$C revogar  $B --email dono@exemplo.com --beta     # tira a turma e a isenção
$C revogar  $B --beta --convite 7                  # tira todos que entraram pelo convite nº 7
$C convite criar    $B [--usos 1] [--dias 14] [--nota "…"]   # o link e o código, uma vez só
$C convite listar   $B
$C convite cancelar $B --numero 7
$C beta-teto $B [30]                               # mostra ou muda o teto da turma
$C admin conceder $B --email dono@exemplo.com      # vê a Administração no painel
$C admin revogar  $B --email dono@exemplo.com
$C admin listar   $B
$C listar   $B [--email ana@exemplo.com]
$C chave-publica --chave-do-servico /var/lib/seele-contas/servico.chave        # só a pública
```

- `chave-publica` imprime só a pública da chave que o serviço já criou (se o
  arquivo faltasse, criaria um do root: deixe a primeira subida criá-lo).
- Sem `--dias`, sem prazo. Conceder um plano encerra a assinatura que houver e
  põe a nova; conceder um nome que é de outra conta é recusado (revogue antes).
- `--beta` põe ou tira da **turma beta** (tabela `beta_testers`, lida por
  `administracao::e_beta_tester`): o perfil ganha o selo «Beta tester» (ou
  «Premium · Beta tester», com Premium de titular) e as regalias da turma.
  Desde a 2.0.3, a **isenção do uso justo** (os servidores do titular na VPS
  do SEELE sem o teto de tráfego) é uma coluna à parte
  (`isento_uso_justo`, lida por `administracao::e_isento_do_uso_justo`):
  `conceder --beta` dá as duas, `--sem-isencao` só a turma, e quem entra por
  convite nunca a tem. As linhas de antes da 2.0.3 ficam isentas. `listar`
  mostra a turma com o número e a origem.
- Os convites e a Administração do painel estão no desenho
  `docs/superpowers/specs/2026-12-04-beta-testers-design.md` e em
  `crates/seele-contas/src/beta.rs`. A Administração só existe com
  `--admin-no-painel` na linha do serviço **e** para contas de
  `admin conceder`; cada ação fica em `registro_admin`.
- Rodado como root, um arquivo novo do SQLite (o `-wal`, se o serviço estiver
  parado) nasce do root; o `systemctl restart seele-contas` devolve o dono
  (o systemd ajusta a pasta de estado de um `DynamicUser`).

### O contrato da plataforma

Todas com a sessão de sempre (`Authorization: Bearer`), salvo onde se diz
«sem sessão». Os códigos de servidor saem na forma de exibição
(`XXXXX-XXXXX-XXXXX-XXXXX`); as contas, como a `chave_publica` (base64url).

- **`GET /v1/plano`** → `{premium_ligado, atual:{plano: "gratis"|id, estado:
  null|"ativa"|"em_carencia", ate, carencia_ate, origem: null|"cobranca"|
  "concessao", pela_familia}, direitos:{servidores_na_vps, nomes,
  chamadas_pela_vps}, planos:[{id, nome, preco_centavos|null, moeda|null,
  servidores_na_vps, nomes_incluidos, pessoas_na_familia|null,
  chamadas_pela_vps, anexos_por_servidor_bytes|null,
  trafego_por_servidor_bytes|null}], nome_avulso_preco_centavos|null,
  carencia_dias, beta_tester, isento_uso_justo, administrador}`.
  `beta_tester`: a conta está na turma beta. `isento_uso_justo`: os
  servidores dela na VPS não têm o uso justo (só o administrador dá).
  `administrador`: vê a Administração no painel (`--admin-no-painel` ligado
  e a conta em `admin conceder`).
- **`POST /v1/assinatura {plano}`** → `200 {url_de_pagamento}`; `400
  plano_desconhecido`; `403 premium_em_breve`; `503 cobranca_indisponivel`
  (sem meio de pagamento, hoje sempre).
- **`DELETE /v1/assinatura`** → `202 {}` (o provedor avisa depois); `404
  sem_assinatura`; `403 concessao` (só o administrador revoga);
  `503 cobranca_indisponivel`.
- **`GET /v1/familia`** → `{titular|null, teto|null, membros:[{id, conta|null,
  convidado|null, estado: "convidado"|"membro", convidado_em, entrou_em}]}`.
  `teto` conta quem assina; `convidado` (o código `@XXXX-XXXX-XXXX-XXXX` ou o
  e-mail) só o titular vê.
- **`POST /v1/familia/convites {para}`** (código de pessoa, com ou sem `@`, ou
  e-mail da conta) → `201 {id}`; `403 sem_plano_familia`; `409 familia_cheia`;
  `409 ja_convidado`.
- **`POST /v1/familia/aceitar {titular?}`** → `200 {titular}`; `404
  sem_convite`; `409 diga_o_titular` (mais de um convite); `409
  ja_numa_familia`.
- **`DELETE /v1/familia/membros/{conta ou id do convite}`**: o titular tira
  qualquer um; o membro, a si mesmo. `200 {}` ou `404`.
- **`GET /v1/nomes`** → `{nomes:[{nome, codigo, origem: "incluido"|"avulso"|
  "concessao", estado: "ativo"|"guardado", guardado_ate}]}`.
- **`GET /v1/nomes/disponivel/{nome}`**, sem sessão, com limite de taxa →
  `{nome, disponivel, motivo?: "formato"|"reservado"|"em_uso"}`.
- **`POST /v1/nomes {nome, codigo}`** → `201 {nome, codigo, origem, estado}`
  pela cota incluída; sem cota, `202 {url_de_pagamento}` (compra avulsa) ou
  `503 cobranca_indisponivel`; `400 {erro: "nome_invalido", motivo}`; `400
  codigo_invalido`; `409 em_uso`; `403 premium_em_breve` (com a chave geral
  desligada, só quando não há cota: sem assinatura, ou acima dos incluídos).
- **`PUT /v1/nomes/{nome} {codigo}`** → `200 {nome, codigo}`; **`DELETE
  /v1/nomes/{nome}`** → `200 {}` (o nome fica livre na hora). `404
  nao_encontrado` para nome que não é da conta.
- **`GET /v1/resolver/{nome}`**, sem sessão, com limite de taxa e
  `Cache-Control: public, max-age=60` → `{nome, codigo, assinatura}`; `404
  nome_nao_encontrado` se o nome não está `ativo`. A assinatura é a Ed25519 da
  chave do serviço, em base64url sem `=`, sobre `seele/nome/v1` ‖ nome ‖ código
  em 20 símbolos maiúsculos sem hífen
  (`seele_proto::nome_do_servidor::mensagem_assinada`).
- **`POST /v1/credencial`** → `200 {credencial, vale_ate}`, a
  `CredencialPremium` (`seele_proto::credencial_premium`, uma hora) no
  transporte `base64url(bytes).base64url(assinatura)`; `403 sem_direito`.
- **`POST /v1/aviso-de-cobranca`**: o webhook do provedor; com `SemCobranca`,
  404.
- **`GET /v1/servidores-na-vps`** → `{servidores:[{id, codigo_do_servidor|null,
  estado, aparencia_pendente?, aparencia_atual?, mods_pendente?,
  mods_atuais?}]}`, os de que a conta é
  titular, menos os apagados. **`POST /v1/servidores-na-vps/{id}/aparencia`**
  com um objeto JSON (a ordem que o navegador do dono assinou; o serviço só a
  guarda) → `200 {}`. Desde a 2.0.5 a `imagem` e o `banner` (data URL em
  base64) vão até **4 MiB cada** depois de decodificados (`413
  imagem_grande_demais` acima disso); o corpo todo, até ~10,7 MiB (`413
  grande_demais`). Antes, o corpo todo tinha 512 KiB.
- **`aparencia_atual`** (2.0.5): o que o servidor tem de fato, como o
  `seeled` diz pela frota: `{nome, icone, icone_animado, banner, ultima_ordem,
  visto_em}`; cada imagem `{sha256, tipo, bytes}` (com `grande_demais: true`
  quando passa de 4 MiB, sem bytes guardados) ou `null`; `ultima_ordem`
  `{assinatura_sha256, resultado: "aplicada"|"recusada", motivo|null,
  quando}` ou `null`, onde `assinatura_sha256` é o SHA-256 (hex) do texto da
  `assinatura` da ordem. Quando ela trata a `aparencia_pendente`, a pendente
  sai da lista.
- **`GET /v1/servidores-na-vps/{id}/imagem/{sha256}`** (2.0.5, com a sessão):
  os bytes de uma imagem citada pela `aparencia_atual` de um servidor do
  titular, com o `Content-Type` guardado (PNG, JPEG, GIF ou WebP) e
  `Cache-Control: private, max-age=31536000, immutable`. Outra conta, servidor
  apagado, hash não citado ou grande demais: `404 nao_encontrado`.
- **`POST /v1/servidores-na-vps/{id}/mods`** (2.0.6, com a sessão, só o
  titular): o conjunto **inteiro** de MODs que o dono quer ligado (instalar e
  remover são o mesmo pedido), `{ligados: [{id, versao, hash}], base,
  chave_publica, desafio, assinatura}`, na forma do protocolo (até 12 MODs, id
  até 96 bytes, versão até 32, hash em 64 hex, sem repetir; `base` vazia ou a
  `identidade` do conjunto que o painel viu). A assinatura é a da chave da
  sessão (a identidade do titular, a de dono do servidor) sobre a ação
  `mods-do-servidor` e os campos `[id, base, quantos, id₁, versão₁, hash₁,
  …]`, com um desafio deste serviço, **que é gasto**. → `200 {}`; `404
  nao_encontrado` (não é titular, apagado); `403 nao_e_o_dono` (a chave da
  ordem não é a da sessão), `desafio_invalido`, `assinatura_invalida`; `400`
  fora da forma. Fica em `mods_pendente` até o servidor tratar. **O catálogo
  não é conferido aqui**: quem baixa e confere (catálogo assinado, hash
  publicado, revogação) é o `seeled`, e a recusa volta em `mods_atuais`.
- **`mods_atuais`** (2.0.6): o conjunto real, como o `seeled mods --json` diz
  pela frota: `{identidade, ligados: [{id, versao, hash}], ultima_ordem,
  visto_em}`; `ultima_ordem` `{assinatura_sha256, resultado:
  "aplicada"|"recusada", motivo?, mod_id?, quando}` ou `null`. O `motivo` é o
  código do `seeled` (`catalogo_fora_do_ar`, `conteudo_divergente`,
  `revogada`, `conjunto_mudou`, `nao_serve`…). Quando ela trata a
  `mods_pendente` (o SHA-256 do texto da `assinatura`), a pendente sai.

Os nomes seguem `seele_proto::nome_do_servidor::NomeDoServidor::ler`: 3 a 32
caracteres de `[a-z0-9-]` (maiúsculas viram minúsculas), sem hífen nas pontas,
fora dos reservados (`seele`, `admin`, `suporte`, `localhost`, `www`, `api`,
`get`, `docs`, `mods`, palavrões óbvios…), e nada que o convite curto
`seele://CÓDIGO` leria como código.

#### A rota interna da frota

- **`PUT /interno/v1/servidores-na-vps/{id}`** (32 hexadecimais minúsculos,
  sorteados pela frota), corpo `{conta_titular: hex64, codigo_do_servidor:
  "XXXXX-…"|null, host_da_frota, estado: "criando"|"no_ar"|"dormindo"|
  "apagado", bancado_por: {assinatura_de: hex64}|{contribuicoes: true}}` →
  `204`, idempotente. Ao passar a `dormindo`, o titular recebe o e-mail
  «Seu servidor no SEELE está dormindo», com a data em que ele vira apagado
  (agora + `carencia_dias`); um PUT repetido não manda outro.
- **`GET /interno/v1/servidores-na-vps`** → `{servidores:[{id, conta_titular
  (hex64), estado, bancado, titular_beta, sem_bancar_desde|null,
  aparencia_pendente?}]}`. `titular_beta`: o servidor não tem o uso justo de
  tráfego. Desde a 2.0.3 é a isenção do titular
  (`administracao::e_isento_do_uso_justo`), e não «está na turma beta»; o
  nome fica porque a frota implantada o lê.
  `bancado`: o titular (ou quem `bancado_por` diz) tem assinatura que vale, ou
  há contribuição ativa. `sem_bancar_desde`: o fim do último direito que o
  bancava, ou a criação do servidor se nunca houve.
- **`PUT /interno/v1/imagens-de-servidor/{sha256}`** (2.0.5): os bytes crus
  de uma imagem da aparência real, até 4 MiB; o hash tem de bater e os bytes
  têm de ser PNG, JPEG, GIF ou WebP (`400 imagem_invalida`) → `204`,
  idempotente. Imagem que nenhuma `aparencia_atual` cita sai depois de uma
  hora, na limpeza.
- **`PUT /interno/v1/servidores-na-vps/{id}/aparencia-atual`** (2.0.5):
  `{nome, icone, icone_animado, banner, ultima_ordem}` como o `seeled
  aparencia --json` imprime → `204`; servidor que não existe ou apagado:
  `404`; falta alguma imagem de até 4 MiB: `409 {"erro": "imagens_ausentes",
  "faltam": [sha256…]}` (a frota manda e repete). Um servidor que vira
  `apagado` perde a aparência real.
- **`PUT /interno/v1/servidores-na-vps/{id}/mods-atuais`** (2.0.6):
  `{identidade, ligados, ultima_ordem}` como o `seeled mods --json` imprime →
  `204`; servidor que não existe ou apagado: `404`; fora da forma: `400`. Um
  servidor que vira `apagado` perde os MODs reais e o pedido guardado. A lista
  interna (`GET /interno/v1/servidores-na-vps`) traz `mods_pendente?`.
- **Autenticação:** `Seele-Frota-Carimbo` (segundos Unix em decimal, até
  ±300 s do relógio do serviço) e `Seele-Frota-Assinatura`: base64url sem `=`
  (com `=` também passa) da Ed25519 da frota sobre `seele/frota/interno/v1\n`
  ‖ método em maiúsculas ‖ `\n` ‖ caminho, sem a consulta ‖ `\n` ‖ o texto do
  carimbo ‖ `\n` ‖ SHA-256 do corpo em 32 bytes crus (o do corpo vazio no
  GET). Errado: `401 frota_nao_autorizada`. Corpo fora do contrato: `400
  pedido_invalido`.

Na VPS, o Caddy deve repassar `/interno/` **só** de onde a frota fala; a
assinatura já basta para recusar o resto, mas não há motivo para expor o
caminho (um `@interno path /interno/*` com `respond 404`, se a frota falar pelo
loopback ou por uma rede privada).

### Limites (padrão)

Contados no banco, numa janela fixa de 15 minutos, então um reinício não zera
ninguém. Por IP (no IPv6, por /64): 120 desafios, 10 contas criadas, 60 sais,
30 confirmações, 30 tentativas de entrar, 20 pedidos assinados (senha, apagar),
1200 pedidos com sessão. Por conta: 10 tentativas **erradas** de entrar, de
qualquer IP; na 11ª, nem a senha certa entra até a janela passar. Cota por
conta: 5000 itens e 16 MiB de listas cifradas. E, sem sessão, por IP: 120
perguntas «este nome está livre?» e 600 resoluções de nome.

No máximo 2 a 8 pedidos (um por núcleo) rodam ao mesmo tempo; os outros esperam
a vez. Cada Argon2id custa 19 MiB, e sem esse teto uma enxurrada de
`/v1/entrar` de muitos IPs esgotaria a memória de uma VPS pequena.

### CORS

A página do navegador (C4) chama a API de outra origem. Só as origens dadas em
`--origem` recebem `Access-Control-Allow-Origin` (e a prévia `OPTIONS`
responde 204 com `GET, POST, PUT, DELETE` e os cabeçalhos `authorization,
content-type`; o `PUT` é do painel, para apontar um nome). As rotas da
plataforma seguem as mesmas origens: o painel em `get.seele.sh/painel` já está
coberto pelo `--origem https://get.seele.sh`.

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

O `planos.toml` não é segredo, e o serviço (com `DynamicUser`) precisa lê-lo:

```sh
sudo chmod 0755 /etc/seele-contas            # a smtp.env continua 0600, só do root
sudo install -m 0644 crates/seele-contas/planos.exemplo.toml /etc/seele-contas/planos.toml
```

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
    --responder-para contact@seele.sh \
    --planos /etc/seele-contas/planos.toml \
    --chave-do-servico /var/lib/seele-contas/servico.chave
# Quando a frota existir: --chave-da-frota <64 hex>. E só com preço e meio de
# pagamento, por decisão do dono: --premium-ligado.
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
serviço não fala TLS, e só ouve no loopback. A espera longa
(`GET /v1/eventos`) segura a resposta por até 25 s: não ponha
`response_header_timeout`/`read_timeout` abaixo disso no `transport` do
`reverse_proxy`.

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

Os 6 avisos (confirmar o e-mail, «já tem conta», entrada nova, senha trocada,
conta apagada e, desde a 2.0.2, servidor dormindo) são os do protótipo aprovado (`prototipos-email/`), copiados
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
# A chave do serviço vai junto: perdê-la muda a pública que o app embute.
cp /var/lib/seele-contas/servico.chave "$TMP/servico.chave"
tar -C "$TMP" -cf "$TMP/contas.tar" contas.db servico.chave
age -r age1...a-chave-publica... -o "$TMP/contas-$DIA.db.age" "$TMP/contas.tar"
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

Todo o estado é o arquivo do banco (com o segredo do sal falso dentro) e a
chave do serviço (`servico.chave`, que vai junto e com o modo `600`). Pare o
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
A plataforma: `plataforma.rs` (as rotas e o relógio dos direitos),
`interno.rs` (a frota), `administracao.rs` (`conceder`), `planos.rs`,
`cobranca.rs` (a tomada) e `chave_do_servico.rs`; a forma da credencial e do
nome mora no `seele-proto` (`credencial_premium.rs`, `nome_do_servidor.rs`).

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
