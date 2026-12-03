# O importador do Discord — plano e contratos

> **Adiado (decisão do dono, 03/12/2026):** fora da 2.0. O código está no ramo `feat/importar-do-discord`; o que ficou reservado na 2.0 para ele voltar igual está no [ADR 0077](../../adr/0077-importar-de-outro-lugar.md#adiada).

**Data:** 03/12/2026 · **Pedido do dono:** "um mod que migra tudo de um servidor do Discord para um server do SEELE: histórico de mensagens, cargos etc."
**Ramo:** `feat/importar-do-discord` (worktree `/Users/dev-alexandre/SEELE/worktrees/discord`), a partir de `entrega/2.0.0` com `feat/servidor-cego` já junto (o fio 16 do cego vem antes do nosso).
**Regras:** commits locais pequenos, sem push. Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` (Codex: `Co-Authored-By: Codex <noreply@openai.com>`). Teste só o que mexeu. Nunca ler `~/.seele-prova-nuvem.env`. Textos de tela sem jargão (glossário: `/Users/dev-alexandre/SEELE/worktrees/app-interface/prototipos-interface/GLOSSARIO.md`); "Mods" fica "Mods". O token do bot **nunca** vai ao servidor SEELE, a log, a commit nem ao JS do MOD.

## A forma

```
Discord (API v10) ──https, token do bot──▶ app do dono (Rust: buscar, só hosts das «origens»)
                                              │  resultado em texto
                                              ▼
                                   MOD importador (metade de cliente, QuickJS, só app)
                                   escolhe, mapeia, pagina, respeita 429, guarda o cursor
                                              │  SeeleUI.importar.*
                                              ▼
                     app (Rust) ──fio 16, verbos só do proprietário──▶ servidor SEELE
                     (no servidor cego, cifra cada corpo com cego::cifrar_corpo,
                      autor da AD = a pessoa importada)
```

- **Por que a rede é do produto, e não do MOD:** o token não pode morar no JS do MOD (iria a log, a erro, a `console`). O produto guarda o token num arquivo 0600 da máquina, põe o cabeçalho `Authorization: Bot …` só em pedidos às `origens` do manifesto, e devolve ao MOD só o corpo e os cabeçalhos de taxa.
- **Por que não a metade de servidor:** ela roda na máquina de quem hospeda (no cego, numa VPS que não deve ler nada), tem `mundo.buscar` de 2 s sem cabeçalho, e o quintal é de 256 KiB.
- **Por que não a metade de máquina:** ela é desenhada para servidor de jogo (oferta, túnel, programa); forçar a importação nela seria mentir na tela de aceite.

## 1. O fio (FEITO — commit `6860c1de`)

`crates/seele-proto/src/importacao.rs` e o fim das listas em `control.rs` (cliente 74–77, servidor 86; o cego ocupa cliente 70–73 e servidor 78–85). Fluxo `StreamType::AnexoHistorico` = byte 4.

| verbo (cliente→servidor) | resposta (`ImportacaoRespondida { pedido, resposta }`) |
|---|---|
| `ImportarCargo { pedido, origem, nome, concede, restringe, posicao }` | `Cargo { cargo, novo }` |
| `ImportarCanal { pedido, origem, nome, tipo: Texto \| Voz{limite}, leitura_exige, escrita_exige }` | `Canal { canal, novo }` ou `Sala { sala, novo }` |
| `ImportarPessoa { pedido, origem, nome, icone }` | `Pessoa { pessoa, novo }` |
| `ImportarHistorico { pedido, channel, lote: Vec<MensagemHistorica> }` | `Historico { gravadas, ja_estavam }` |
| fluxo `AnexoHistorico` + `CabecalhoDeAnexoHistorico { pedido, channel, mensagem, file_name, declared_type, declared_len, content_hash }` + bytes | `Anexo { mensagem, novo }` (pelo canal de controle) |
| qualquer um, recusado | `Recusada(RecusaDeImportacao)` |

## 2. Servidor (filho «imp-servidor»)

Arquivos: `crates/seele-server/src/` (novo módulo `importacao.rs`), `persistence/schema.rs`, `persistence/*.rs`, `session.rs` (trocar os braços PROVISÓRIOS), testes.

- **Migração 25** (a 24 é do cego). Se a 24 do cego ainda não estiver no ramo (`git log feat/servidor-cego`), junte `feat/servidor-cego` primeiro; se ainda não existir, escreva a sua como 24 com o comentário `// VIRA 25 quando a 24 do cego juntar` e avise o pai (t9d).
  - `roles.origem TEXT` + índice único parcial; `channels.origem`, `voice_rooms.origem` (ou o nome real das tabelas: `cages`/`voice_rooms`, conferir) idem;
  - `people.importada_de TEXT` + índice único parcial: a pessoa importada. Chave pública: 32 bytes aleatórios que ninguém tem (`public_key` é `NOT NULL UNIQUE`); apelido único sintetizado `"<nome> · Discord"` (com ` 2`, ` 3`… se colidir; teto `MAX_NICKNAME_LEN`);
  - `messages.origem TEXT` + índice único parcial `(channel_id, origem)`.
- **Só o proprietário** (o declarado; ver ADR 0064 e `crate::cargos`) — qualquer outro: `Recusada(SoODono)`, sem tocar no banco. Nem o Administrador.
- **Idempotência pela origem** em tudo; `novo: false` quando já existia (não sobrescreve cargo/canal; pessoa: atualiza nome e figura).
- **Cargo:** nome, concede, restringe, posição (aparada). Passa pela regra de cargos onde fizer sentido, mas o proprietário pode tudo. Depois: o `QuadroDeCargos` novo vai a todos (como o `CriarCargo`).
- **Canal:** texto → `channels` com `minimum_read_role`/`minimum_write_role` (conferir que existem; `CargoNaoExiste` se não), avisado como `ChannelCreated`; voz → sala com limite (0 = teto do servidor), avisada como `VoiceRoomCreated`.
- **Pessoa:** figura passa pela mesma regra do `SetPersonIcon` (`FiguraInvalida`). **Não aparece** em `Membros`, `MembroNovo`, roster, cargos. **Não entra**: o aperto de mão recusa uma chave cuja linha tem `importada_de` (defesa extra; ninguém tem a privada mesmo).
- **Histórico:** canal de texto existe (`CanalNaoExiste`); cada autor é pessoa importada (`AutorNaoImportado`); `DATA_MINIMA <= em_segundos <= agora + 1 dia` (`DataInvalida`); grava com `created_at` original, autor, apelido do autor (se a tabela guarda o apelido por mensagem, conferir), `replies_to` resolvido pela `cita` no mesmo canal. **Não** manda `MessageReceived` a ninguém, **não** chama `momento_de`/mods, **não** toca notificação. Ao ler o histórico (`FetchHistory`), as importadas saem como as outras, na ordem de data. Atenção: a paginação é por id; importar depois de existir conversa nova põe ids maiores em mensagens antigas — conferir a ordem que o `FetchHistory` devolve e, se for por id, ordenar por `(created_at, id)` nas importadas ou documentar.
- **Anexo histórico:** o fluxo byte 4, como o anexo comum (`transfer.rs`): mesmo teto (`AnexoGrande` antes do primeiro byte), mesmo blob por hash, só o proprietário, idempotente pela origem; a mensagem só nasce quando os bytes fecharam.
- **Servidor cego:** o servidor guarda `corpo` como veio. Teste: um lote com corpo de `seele_proto::cego::cifrar_corpo` num servidor cego (se a frente cega já tiver o modo no servidor) e conferência de que o texto em claro não está no arquivo do banco; se o modo ainda não existir no servidor, deixe o teste escrito com `#[ignore = "espera o modo cego no servidor (t98)"]`.
- **Testes mínimos:** só o dono; Administrador recusado; idempotência (lote repetido → `ja_estavam`); histórico não chega a outra sessão nem a um MOD com `aoAcontecer`; pessoa importada fora de `Membros` e não entra; cargo e canal avisados; anexo acima do teto recusado; data inválida.

## 3. App, Rust (filho «imp-app»)

Arquivos: `crates/seele-proto/src/mods.rs`, `api/v9.json`, `api/congeladas.sha256`, `api/README.md`, `xtask` (check-api), `crates/seele-core` (cliente: verbos e fluxo), `apps/seele-app/src/` (comandos Tauri, guarda do token, `buscar`, aceite), `apps/seele-app/testes/api-do-indexador.json` (se o número mudar).

- **API 9** (a 8 saiu na 1.2.0 e está congelada): `api/v9.json` escrita por inteiro (cópia da v8 + o que é novo), linha em `congeladas.sha256`, `MOD_API_VERSION = 9`, `APIS_POR_LINHA` `("2", [9, 8, 7, 6])`. Seguir `api/README.md` «Publicar a versão seguinte» e fazer o `cargo xtask check-api` passar.
- **Manifesto:** `Poder::Importar` (`"importar"`), e a chave nova `origens: ["discord.com", "cdn.discordapp.com", "media.discordapp.net"]` (só hosts, minúsculos, sem porta/caminho, até 8; exigida com `importar` e só com ele). `importar` exige `"api": 9`, `"plataformas": ["app"]` e a metade de cliente; **não** exige `maquina` nem `server` (relaxar `poderes-sem-maquina` só para ele). Recusas nomeadas novas no estilo das que existem. A capacidade `importar` vem do poder (como `tunel` vem da `porta`).
- **Cliente (`seele-core`):** métodos para os 4 verbos (correlação por `pedido`) e para o anexo histórico (abrir fluxo byte 4, cabeçalho, bytes). `ImportarHistorico`: o app enche lotes até o quadro caber em `MAX_FRAME_LEN` e até `MAX_LOTE_DE_HISTORICO`.
- **Cego:** se a sessão é de um servidor cego, cada `corpo` passa por `seele_proto::cego::cifrar_corpo(chave, grupo, canal, autor_importado, nonce, &Conteudo::texto(..))` (e o anexo pela cifra de anexo do cego) antes de sair; sem a chave da época, recusa local `falta-a-chave`. Use o que a frente cega já expõe no cliente (`seele_sessao::cego`?); se não houver, deixe o ponto único de cifra com teste da função e avise.
- **Comandos Tauri** (nomes fixos, o filho da janela usa estes): `importar_aceite`, `importar_chave_guardar`, `importar_chave_tem`, `importar_chave_esquecer`, `importar_buscar`, `importar_cargo`, `importar_canal`, `importar_pessoa`, `importar_historico`, `importar_anexo`, `importar_estado_ler`, `importar_estado_gravar`, `importar_dono`. Todos recebem `geracao` e `id` como os comandos de MOD que já existem (`tunel_entrar`, `salvar_do_mod` em `main.rs`), e conferem no Rust: o MOD declara `importar`; o aceite está guardado (para o pacote deste hash e este servidor); quem roda é o proprietário (senão `so-o-dono`).
- **O token:** `importar_chave_guardar { nome, valor }` grava em `<config>/importar/<mod-id>/<nome>.chave`, 0600, nunca em log (nem em `Debug`: tipo próprio com `Debug` escondido). `importar_buscar { url, chave?, esquema? }`: só `https`, só hosts das `origens` do manifesto (redirecionamento só dentro delas), GET, prazo 30 s, corpo até 8 MiB; põe `Authorization: <esquema> <token>` quando pede `chave`; devolve `{ status, corpo, retryAfter, restantes, reiniciaEm, global }` (lidos de `retry-after`/`x-ratelimit-*`). Recusas: `fora-das-origens`, `sem-chave`, `grande-demais`, `rede`.
- **Figura:** `importar_pessoa { origem, nome, figura? }` com `figura` = URL de uma das origens: baixa (`?size=64`, depois 32), aceita só PNG que caiba na regra do ícone; senão manda sem figura e diz `figura: "sem"`.
- **Anexo:** `importar_anexo { canal, mensagem, url, nome, tipo, tamanho }`: confere o teto do servidor antes de baixar (se o app o conhece; senão o servidor recusa), baixa da origem, sobe pelo fluxo; `anexo-grande` volta ao MOD, que escreve o link.
- **Estado:** `importar_estado_ler/gravar` — um texto de até 1 MiB em `<config>/importar/<mod-id>/<servidor>.json` (o cursor por canal, os mapas de ids).
- **Aceite:** `importar_aceite` só registra/consulta o aceite guardado (em disco, por mod-id + hash do pacote + servidor). A tela é da janela (filho «imp-janela»), que chama `importar_aceite { decisao: "aceito" | "recusado" }`.
- **Testes:** manifesto (aceitas e recusadas), `check-api`, guarda do token (arquivo 0600, `Debug` sem o valor), `buscar` contra um servidor HTTP local (pode usar o falso Discord do filho «imp-mod» — `ferramentas/falso-discord/`, quando existir — ou um mínimo próprio), recusas de host, cifra cega do lote.

## 4. App, janela (filho «imp-janela»)

Arquivos: `crates/seele-motor/src/preludio.rs`, `apps/seele-app/ui/base.js` (despachante e `CAPACIDADE_DA_MENSAGEM`/`podePedir`), uma camada nova `apps/seele-app/ui/camada-importar.js/.css` (tela de aceite e janela do token), `apps/seele-app/ui/index.html` (carregar), `apps/seele-app/bancada/importar-*.cjs` (bancadas node, ver `aceite-da-maquina.cjs`).

- **`SeeleUI.importar`** existe só com a capacidade `importar` (e só no app):
  - `dono()` → `{ dono, cego }`
  - `aceite()` → abre a **tela do produto** (não do MOD) se ainda não há aceite; resolve `{ aceito: true }` ou rejeita `recusado`. A tela diz, em linguagem simples: quem pede (o MOD, com o id); que ele vai **ler o servidor do Discord** pelos endereços das `origens` com uma chave de robô que fica só neste computador; que ele vai **criar cargos, canais e mensagens antigas** neste servidor (e que mensagens antigas não avisam ninguém); que dá para desligar em Mods. Botões ACEITAR / AGORA NÃO; Esc = recusar.
  - `chave.pedir({ nome, titulo, explicacao })` → janela do produto com campo de senha (o valor vai direto ao `importar_chave_guardar`, nunca ao MOD); resolve `{ guardada: true }` ou `null`. `chave.tem(nome)`, `chave.esquecer(nome)`.
  - `buscar(...)`, `cargo(...)`, `canal(...)`, `pessoa(...)`, `historico(...)`, `anexo(...)`, `estado.ler()`, `estado.gravar(texto)`: pedidos que vão ao Rust pelos comandos da seção 3, com as recusas como `{ erro }` da lista fechada.
  - Nomes JS dos argumentos: `cargo({ origem, nome, concede: ["ReadChannel", …], restringe, posicao })`, `canal({ origem, nome, tipo: "texto"|"voz", limite, leituraExige, escritaExige })` → `{ canal }` ou `{ sala }` + `novo`, `pessoa({ origem, nome, figura })` → `{ pessoa, novo, figura }`, `historico({ canal, mensagens: [{ origem, autor, emSegundos, corpo, cita }] })` → `{ gravadas, jaEstavam }`, `anexo({ canal, mensagem, url, nome, tipo, tamanho })` → `{ mensagem, novo }`.
- O teto de 12 KiB por mensagem do MOD continua valendo: o MOD manda o histórico em pedaços.
- **Testes:** bancadas node da tela de aceite e da janela da chave (o valor nunca aparece em evento ao MOD nem em `registrarNoAnfitriao`), e do portão (`podePedir` sem o poder recusa).

## 5. O MOD e o falso Discord (filho «imp-mod»)

Arquivos novos: `mods/importar-do-discord/` (o pacote: `mod.json`, `cliente/main.js`, `cliente/importador.js` puro), `ferramentas/falso-discord/` (servidor HTTP em Node, sem dependência), testes node (`node --test`).

- **`mod.json`:** `{ "schema": 1, "id": "seele/importar-do-discord", "version": "1.0.0", "api": 9, "repo": "…", "reach": ["importar", "discord"], "client": "cliente/main.js", "plataformas": ["app"], "poderes": ["importar"], "origens": ["discord.com", "cdn.discordapp.com", "media.discordapp.net"] }`.
- **O guia** (superfície `pagina`): passo a passo para criar o robô — portal de desenvolvedores, «New Application», aba «Bot», ligar «Message Content Intent», copiar o token, convidar com o link OAuth2 (escopo `bot`, permissões *Ver canais* + *Ler histórico de mensagens* = `66560`), colar o token na janela do SEELE. Sem jargão.
- **O fluxo:** aceite → chave → escolher o servidor do Discord (`GET /users/@me/guilds`) → escolher o que importar (cargos, canais, quais canais, desde quando) → **prévia com contagem** (cargos, canais; mensagens contadas por página até um teto, ou «cerca de») → importar com barra por canal → relatório.
- **A API do Discord v10** (`https://discord.com/api/v10`): `GET /guilds/{id}`, `/guilds/{id}/roles`, `/guilds/{id}/channels`, `/channels/{id}/messages?limit=100&after=…` (do mais antigo para o mais novo: comece com `after=<snowflake da data escolhida>` ou `0`), `/channels/{id}/pins`. **429:** espere `retry_after` (corpo JSON, segundos) ou o cabeçalho, e repita; respeite `x-ratelimit-remaining`/`reset-after`. **Retomável:** depois de cada lote gravado, `estado.gravar` com o último id por canal. **Idempotente:** origem = `discord:<id>` em tudo.
- **O mapeamento:**
  - permissões (bits do Discord → SEELE): `VIEW_CHANNEL 1<<10` → `ReadChannel`+`ViewVoiceRoom`; `SEND_MESSAGES 1<<11` → `WriteChannel`; `ATTACH_FILES 1<<15` → `AttachFile`; `MANAGE_MESSAGES 1<<13` → `RemoveMessage`; `KICK_MEMBERS 1<<1` → `Kick`; `BAN_MEMBERS 1<<2` → `Ban`; `ADMINISTRATOR 1<<3` → `AdministerServer`; `MANAGE_CHANNELS 1<<4` → `ManageVoiceRooms`; `MANAGE_ROLES 1<<28` → `ManageRoles`; `CONNECT 1<<20` → `EnterVoiceRoom`; `SPEAK 1<<21` → `Speak`; `MOVE_MEMBERS 1<<24` → `MovePerson`; `STREAM 1<<9` → `ShareScreen`. O resto vai ao relatório como «sem equivalente» (pelo nome em português).
  - cargos: na ordem de posição, sem `@everyone` (o do SEELE não é mexido: relatório) e sem cargos de robô (`managed`). **Cor:** o SEELE não tem cor de cargo → relatório.
  - canais: texto (0, 5) → canal; voz (2, 13) → sala (`user_limit`); categoria (4) → não existe no SEELE: os canais saem na ordem categoria→posição, e opção «pôr o nome da categoria na frente» (cortado no teto de 48 bytes); fórum (15), threads (10–12) → relatório («threads e fóruns ficam de fora nesta versão»). Permissão por canal: se `@everyone` nega `VIEW_CHANNEL` e exatamente um cargo importado permite → `leituraExige`; idem `SEND_MESSAGES` → `escritaExige`; o resto → relatório.
  - mensagens: tipo 0 e 19 (resposta); outros tipos de sistema → relatório (contados). Autor → `pessoa({ origem: "discord:<user id>", nome: global_name ?? username, figura: avatar })`, com cache. Resposta → `cita` + uma linha de citação no corpo (`> Fulano: começo…`). Anexos → `anexo(...)` um por mensagem (o primeiro junto do texto; os outros em mensagens seguintes com origem `discord:<id>:<n>`); acima do teto → link no corpo e relatório. Embeds → links no corpo. Figurinhas → «[figurinha: nome]» + relatório. Enquetes → texto da pergunta e opções + relatório. Fixadas (o SEELE não tem mensagem fixada) → o texto «(fixada no Discord)» no fim do corpo, e relatório. Corpo acima de 4 KiB → corta em partes com origem `discord:<id>:p<n>`.
- **`cliente/importador.js`** é puro (sem `SeeleUI`): recebe `buscar` e `seele` (as funções do produto) por injeção, para ser testado em node contra o falso Discord e um `seele` de mentira.
- **O falso Discord** (`ferramentas/falso-discord/servidor.cjs`): Node `http`, porta aleatória, responde como a v10 com uma guilda, cargos (inclusive um `managed` e um com permissão sem equivalente), canais (categoria, texto, voz, thread, fórum), **3 páginas de mensagens** num canal (respostas, anexo pequeno e um grande, embed, figurinha, enquete, fixada), avatares PNG, um 429 com `retry_after` na segunda página (uma vez), e confere `Authorization: Bot <token>`.
- **Testes node:** a importação inteira contra o falso Discord; retomada (cair depois da página 1 e continuar sem duplicar); idempotência (rodar duas vezes → nada novo); 429 respeitado; relatório lista o que ficou de fora e por quê.

## 6. ADR e coordenação (t9d)

- `docs/adr/0077-importar-de-outro-lugar.md`: o poder `importar`, só do dono, a tela de aceite, o token na máquina, o histórico que não é notícia, a pessoa importada sem chave, o modo cego, os limites, e **o próximo passo: reivindicar o próprio histórico** (ligar a pessoa importada à identidade SEELE de quem prova ser ela — por exemplo, um código que o robô manda por mensagem direta no Discord e a pessoa cola no SEELE), fora desta entrega.
- Integração, revisão, bateria do que mexeu, relatório ao pai.

## Regras de convivência (um worktree, quatro filhos)

- Cada filho mexe **só nos arquivos do seu escopo**. Se precisar de algo de outro escopo, peça ao pai (t9d) por `hc send`.
- Commit **só dos seus caminhos**: `git add <caminhos>` e `git commit` (nunca `git add -A`, `git commit -a`, `git stash`, `git reset`, `git checkout -- .`). Se o índice tiver arquivo de outro, não o inclua.
- `cargo` no mesmo `target/`: as compilações se esperam; prefira `-p <crate>` e testes filtrados.

## Emenda de 03/12/2026 (t9d), depois do contrato da janela

- **Estado por chave:** `importar_estado_ler { chave }` → texto ou `null`; `importar_estado_gravar { chave, texto }`; chave `[a-z0-9-]{1,64}`, texto até 8 KiB, até 4096 chaves por MOD e servidor. No JS: `SeeleUI.importar.estado.ler(chave)` e `.gravar(chave, texto)`. O MOD guarda só o cursor por canal (`canal-<id do discord>`) e as escolhas do dono (`escolhas`); os mapas Discord→SEELE não são guardados, porque o servidor é idempotente pela origem e devolve o id existente com `novo: false`.
- **Tetos da fila do executor:** a resposta ao MOD vai até 192 KiB (`grande-demais` acima; a fila tem 256 KiB); o MOD pede `limit=100` e, com `grande-demais`, repete a página com 50 e depois 25. Do MOD à janela, 12 KiB por pedido: o histórico vai em pedaços.
- **Falha dos comandos:** `{ Recusado: { motivo: "<kebab>" } }`; a lista fechada das recusas é a de `RECUSAS_AO_MOD` em `base.js` (t9s).
- **Capacidades:** `capacidades_da_api(9)` é a lista da 8; `importar` vem só do poder.
