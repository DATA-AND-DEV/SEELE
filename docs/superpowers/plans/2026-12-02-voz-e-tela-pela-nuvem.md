# A voz e a tela pela nuvem — plano de implementação

> **Para os agentes:** cada parte abaixo é de um agente Herdr, num ramo próprio a partir de `feat/alcance-e-conta`. Use TDD. Execute só a sua parte; as outras da mesma onda rodam em paralelo.

**Objetivo:** num servidor cujo anfitrião configurou o SFU da própria Cloudflare, a voz, a tela e a câmera de todos saem pela nuvem, cifradas com a chave do grupo, e voltam ao PC de quem hospeda quando a cota acaba ou a nuvem falha.

**Arquitetura:** quem hospeda guarda o segredo e fala com a API HTTPS do Cloudflare Realtime SFU em nome de todos. Cada membro abre uma segunda conexão WebRTC, com a Cloudflare, negociada pelo canal de controle com quem hospeda (fio 15). Cada quadro é cifrado depois de codificado, com uma chave por época que o servidor entrega.

**Tecnologia:** Rust (`str0m` com a API de SDP para a Cloudflare, `reqwest` já no `seele-core`, `aes-gcm` já no workspace), `hyper` no SFU de teste, WebRTC do navegador com `RTCRtpScriptTransform`, Playwright.

**Desenho:** `docs/superpowers/specs/2026-12-02-tela-pela-nuvem-design.md` (leia inteiro; este plano argumenta a partir dele).

## Regras de todas as partes

- Commits locais, **sem push**, com o trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Sem deploy.
- `cargo clippy -D warnings` e `cargo fmt --all --check` limpos no que você mexeu; `cargo xtask check-deps` passa (a regra de dependências mora em `xtask/src/check_deps.rs`; uma dependência nova entre crates é decisão que vai no seu relatório).
- **O fio 15** segue o ADR 0058 e o que o 14 fez (onda 4 do alcance): tudo no fim das listas, dito só entre pares 15 (`vocabulario`/`entende_a_mensagem`), exemplares congelados em `fio_2_0` e sementes do fuzz regeneradas. `PROTOCOL_VERSION` passa a 15.
- **Nenhuma chamada à Cloudflare real** em teste automático. A Cloudflare real só na prova (N1), com as credenciais do dono lidas de `SEELE_CF_SFU_APP_ID` e `SEELE_CF_SFU_SEGREDO`, **nunca** gravadas, impressas ou commitadas.
- Frases novas em `apps/seele-app/ui/frases.js`, em bloco próprio com marcadores `NUVEM-…-INICIO/FIM`. Comandos novos do app recusados na `ponte-web.js` quando não fazem sentido na página (o guarda `todo_comando_que_a_casca_chama_esta_na_ponte_nas_duas_cascas`).
- Bancadas Playwright: `PLAYWRIGHT=/Users/dev-alexandre/SEELE/SEELE-MOD-ESTILO/node_modules/playwright`. Bancada nova entra no `ci.yml` (com `if: ${{ !cancelled() }}` e `timeout-minutes: 5`) e no `empacotar/publicar.sh` (o guarda `toda_bancada_da_pasta_roda_em_algum_lugar`).
- Campo novo no `Snapshot` da FFI ganha lado em `crates/seele-conformance/tests/dois_produtores_de_snapshot.rs` e entra em `CAMPOS_DO_SNAPSHOT` (`apps/seele-app/tests/frontend.rs`).
- Ao terminar: relatório ao coordenador (o que fez, como testou, o que ficou de fora, que arquivos as outras partes também tocam) e `herdr-finish`.

## O que fica para depois (não implementar)

Simulcast; a sala pessoal; as máquinas do SEELE; ler o uso pela API de analytics.

## Pontos de revisão (o que nenhum teste de tarefa pega sozinho, e quem prova)

1. **Alguém sai ou é expulso no meio da transmissão** → não decifra nada da época seguinte (N5, teste de ponta a ponta com o SFU de teste).
2. **A Cloudflare responde erro ou some no meio** → a tela e a voz voltam a quem hospeda; a voz com lacuna de no máximo 1 s (N5 no servidor, N6 no app).
3. **O teto chega a 90% no meio de uma transmissão** → a nuvem desliga ali, e a conta nunca passa do teto (N4 a regra, N5 o efeito).
4. **Um membro 14 e um membro 15 no mesmo canal** → os dois se ouvem e se veem (N5).
5. **Um membro cai e volta** (a reconexão do enlace) → volta à nuvem com sessão nova, sem a sessão velha ficar publicando (N6).

---

## Onda 1 (em paralelo)

### N1 — A prova · ramo `feat/nv-prova`

**O que responde:** se uma voz Opus e uma tela H.264 **cifradas quadro a quadro** passam pelo SFU da Cloudflare e são decifradas e tocadas do outro lado, a partir do `str0m` e do navegador (Chromium e WebKit); e quanto atraso e quantas travadas a nuvem soma, com 0% e 3% de perda, contra o caminho de hoje na mesma máquina.

**Dono de:** um exemplo `crates/seele-enlace/examples/prova_da_nuvem.rs` (sem entrar no produto), uma bancada `apps/seele-app/bancada/prova-da-nuvem.cjs` (fora do CI: entra em `SEM_LUGAR` do guarda, com o porquê — precisa de credencial) e a medida `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`.

**Como:** cifra descartável dentro do exemplo (AES-256-GCM, cabeçalho de 9 bytes: época u8, contador u64), sem esperar a N3. Para o H.264, teste **as duas formas**: o quadro inteiro cifrado, e o cabeçalho de cada unidade NAL em claro com o resto cifrado. Registre qual sobrevive ao empacotador e ao desempacotador do `str0m` e do navegador, e se a Cloudflare repassa sem reclamar. Rode primeiro contra o SFU de teste da N2 se ela já tiver entregado; senão, deixe tudo pronto e **peça ao coordenador as credenciais** (ele pede ao dono). As perdas, com o `seele_voz::netsim` ou o `NatDeTeste` que já existem.

**Critério de parada (do desenho):** volta ao dono se a cifra não passar, se o atraso mediano a mais passar de 100 ms na tela ou 50 ms na voz, ou se as travadas a 3% forem piores que as de hoje. A medida diz qual dos três aconteceu, ou que nenhum.

**Entrega às outras partes:** na medida, a seção «Para a N3»: que bytes do H.264 ficam em claro, e o tamanho do cabeçalho que funcionou.

### N2 — O SFU de teste · ramo `feat/nv-sfu-de-teste`

**Dono de:** `seele_enlace::teste::sfu` (`crates/seele-enlace/src/teste/sfu.rs` e o que precisar ao lado), atrás da feature `sfu-de-teste`, como o `turn-de-teste`.

**O que é:** um SFU em processo, com `str0m` (API de SDP), que fala o **subconjunto da API HTTPS do Cloudflare Realtime** que o produto usa, servido em `127.0.0.1` por `hyper`:
- `POST /v1/apps/{app}/sessions/new` (com ou sem `sessionDescription`), `POST /v1/apps/{app}/sessions/{s}/tracks/new` (faixas `location: "local"` com `mid` e `trackName`; e `location: "remote"` com `sessionId` e `trackName`, devolvendo `requiresImmediateRenegotiation`), `PUT /v1/apps/{app}/sessions/{s}/renegotiate`, `PUT /v1/apps/{app}/sessions/{s}/tracks/close`, `GET /v1/apps/{app}/sessions/{s}`.
- Autenticação `Authorization: Bearer <segredo>`; um segredo errado é 401.
- Os corpos JSON com os nomes da documentação da Cloudflare (confira em developers.cloudflare.com/realtime/sfu/https-api; registre no código o dia em que conferiu).

**API para os testes** (`pub`):
- `SfuDeTeste::subir() -> SfuDeTeste`; `.url() -> String`; `.app_id() -> &str`; `.segredo() -> &str`.
- `.bytes_entregues() -> u64` (soma do que saiu para os assinantes, para o teto).
- `.cargas_vistas() -> Vec<Vec<u8>>` (as cargas RTP que passaram, para o teste «o SFU nunca vê nada decifrável»).
- `.derrubar()` (passa a responder 503 e para de repassar: o ponto de revisão 2).

**Teste:** dois `Rtc` do `str0m` publicam e assinam por ele (áudio e vídeo), com renegociação; 401 com segredo errado; `derrubar` corta.

### N3 — A cifra do grupo e o fio 15 · ramo `feat/nv-cifra-e-fio`

**Dono de:** `crates/seele-proto/src/cifra_de_midia.rs` (puro, compila para wasm: a página usa pelo `seele-web`) e as mensagens do fio 15 em `seele-proto` (só os tipos, o vocabulário e os exemplares — quem as usa é a onda 2).

**A cifra** (`pub`):
- `struct ChaveDaEpoca { epoca: u32, chave: [u8; 32] }` — `ChaveDaEpoca::nova(epoca: u32) -> Self` (aleatória).
- `enum Carga { Voz, Video }` — define o que fica em claro: `Voz` nada; `Video` o que a N1 disser (até lá, o cabeçalho de cada unidade NAL; deixe numa função só, `bytes_em_claro(carga, quadro) -> usize`, para trocar sem mexer no resto).
- `struct Cifrador` — `Cifrador::novo(chave: &ChaveDaEpoca, remetente: u32) -> Self`; `fn cifrar(&mut self, carga: Carga, quadro: &[u8]) -> Vec<u8>`. AES-256-GCM; nonce = remetente ‖ contador; cabeçalho no fim do quadro (época e contador), para não estragar o começo que o empacotador lê.
- `struct Decifrador` — `fn com_chaves(chaves: &[ChaveDaEpoca]) -> Self` (guarda a atual e a anterior, para a troca não cortar); `fn decifrar(&mut self, carga: Carga, remetente: u32, quadro: &[u8]) -> Result<Vec<u8>, ErroDeCifra>`; recusa repetição (janela de 128 contadores por remetente) e época desconhecida.
- Testes: ida e volta; época velha aceita só enquanto é a anterior; repetido recusado; um byte mudado recusado; o que fica em claro em `Video` é igual ao original.

**O fio 15** (todos no fim das listas; só entre pares 15):
- `ClientMessage::NuvemPossivel` — mandado por quem pode usar a nuvem (a página sem `RTCRtpScriptTransform` não manda).
- `ClientMessage::NuvemAbrir { oferta: String }` · `ServerMessage::NuvemAberta { resposta: String }`
- `ClientMessage::NuvemPublicar { oferta: String, faixas: Vec<FaixaPublicada> }` com `struct FaixaPublicada { mid: String, tipo: TipoDeFaixa }` e `enum TipoDeFaixa { Voz, Tela, Camera, SomDaTela }` · `ServerMessage::NuvemPublicada { resposta: String }`
- `ServerMessage::NuvemAssinar { oferta: String, faixas: Vec<FaixaAssinada> }` com `struct FaixaAssinada { mid: String, pessoa: PersonId, tipo: TipoDeFaixa }` · `ClientMessage::NuvemResposta { resposta: String }`
- `ServerMessage::NuvemFechou { mids: Vec<String> }`
- `ServerMessage::ChaveDoGrupo { epoca: u32, chave: [u8; 32] }` (vai pelo canal de controle, que é DTLS com quem hospeda)
- `ServerMessage::NuvemLigada` · `ServerMessage::NuvemDesligada { motivo: MotivoDaNuvem }` com `enum MotivoDaNuvem { Cota, Falha, Desligada }`
- `ClientMessage::NuvemRecebido { bytes: u64 }` (a cada 30 s, para o teto)
- Tetos de tamanho: SDP até 16 KiB; até 32 faixas por mensagem; `mid` até 16 bytes.
- Testes: ida e volta de cada mensagem; um par 14 nunca recebe nenhuma; tamanhos acima do teto recusados; exemplares e sementes.

### N4 — Quem hospeda: a chave, a API e o teto · ramo `feat/nv-quem-hospeda`

**Dono de:** `crates/seele-core/src/nuvem/` (novo: `credencial.rs`, `api.rs`, `uso.rs`), a ligação no app (`apps/seele-app/src/rede.rs` e comandos), e a parte da Cloudflare em CONFIGURAÇÕES › REDE (`ui/`, junto da área do relay).

**A credencial:** guardada no mesmo arquivo e com o mesmo cuidado da chave do relay (`relay_cloudflare.rs`: permissões, nunca no log, nunca no retrato). Duas formas de configurar, nesta ordem de preferência: **um token da API com permissão de Realtime** (o app cria o app de SFU pela API `POST /accounts/{conta}/calls/apps` e guarda o App ID e o segredo que voltam), ou **App ID e segredo colados**. Confira a API de criação na documentação e registre o dia; se ela não existir como esperado, fique só com a segunda forma e diga no relatório.

**A API** (`pub`, em `api.rs`): `struct ClienteDoSfu` — `ClienteDoSfu::novo(base: Url, app_id: String, segredo: String) -> Self` (a base é a da Cloudflare no produto e a do `SfuDeTeste` nos testes); `async fn abrir_sessao(&self, oferta: &str) -> Result<(IdDeSessao, String), ErroDoSfu>`; `async fn publicar(&self, sessao: &IdDeSessao, oferta: &str, faixas: &[(String, String)]) -> Result<String, ErroDoSfu>` (mid, nome da faixa); `async fn assinar(&self, sessao: &IdDeSessao, de: &[(IdDeSessao, String)]) -> Result<Assinatura, ErroDoSfu>` (`Assinatura { oferta: Option<String>, mids: Vec<String> }`); `async fn renegociar(&self, sessao: &IdDeSessao, resposta: &str) -> Result<(), ErroDoSfu>`; `async fn fechar(&self, sessao: &IdDeSessao, mids: &[String]) -> Result<(), ErroDoSfu>`. Prazo de 5 s por chamada; nomes de faixa aleatórios (16 bytes em hex), nunca o nome de ninguém.

**O uso e o teto** (`uso.rs`): o teto mensal **é um só para o TURN e o SFU** (o mesmo `definir_teto_gb` do relay; mude o texto para dizer isso). `fn somar_sfu(&self, estimado: u64, relatado: u64)` soma o **maior** dos dois; `fn nuvem_permitida(&self) -> bool` é falso a partir de **90%** do teto; o mês vira como no relay.

**A tela:** em CONFIGURAÇÕES › REDE, a seção da Cloudflare ganha a nuvem de voz e tela: configurar (as duas formas), o aceite (o que a Cloudflare vê e não vê: endereços, tamanhos e horários; nunca a voz nem a tela), o teto único, o uso do mês somando os dois, e esquecer. Frases em bloco `NUVEM-REDE-INICIO/FIM`.

**Testes:** a credencial nunca aparece no log nem no retrato; o cliente contra um servidor HTTP falso em processo (as respostas da documentação; 401, 503 e prazo estourado viram `ErroDoSfu` nomeado); o teto a 90%; a virada do mês; bancada `apps/seele-app/bancada/nuvem-na-rede.cjs` da tela.

---

## Onda 2 (depois da prova aprovada e da onda 1 integrada)

### N5 — O servidor · ramo `feat/nv-servidor`

**Dono de:** `crates/seele-server/src/nuvem/` (novo) e as ligações em `session.rs`, `voice_room.rs`, `tela.rs`/`midia.rs` e na hospedagem; o ADR 0075 («a voz e a tela pela nuvem de quem hospeda»), que as partes N6 e N7 completam.

**O que faz:** com a credencial de quem hospeda e `nuvem_permitida()`, manda `NuvemLigada` a quem disse `NuvemPossivel` e conduz a negociação (`NuvemAbrir` → `abrir_sessao`; `NuvemPublicar` → `publicar`; quem entra num canal de voz ou começa a assistir → `assinar` e `NuvemAssinar`; `NuvemResposta` → `renegociar`). Entrega `ChaveDoGrupo` ao entrar e troca de época quando alguém sai ou é expulso e a cada 1 h. A moderação (silenciar por cargo, tirar do canal, expulsar) fecha a faixa da pessoa (`fechar`). Para cada membro que **não** disse `NuvemPossivel` (14 ou página sem transformação), quem hospeda assina as faixas da nuvem, decifra (tem a chave) e repassa pelo caminho de hoje, e publica na nuvem o que esse membro manda. Soma o uso (estimado pelas faixas que assinou × tempo, e `NuvemRecebido`) e, ao `nuvem_permitida()` ficar falso ou a API falhar, manda `NuvemDesligada` e volta todo mundo ao caminho de hoje.

**O `seeled` sem janela** lê a mesma credencial de um arquivo (`--nuvem <arquivo>`, com o mesmo formato e cuidado do app), para as máquinas depois.

**Testes** (com o `SfuDeTeste` e clientes `str0m` de teste): três membros 15 conversam e um transmite a tela pela nuvem; o SFU nunca viu uma carga decifrável (`cargas_vistas` contra a chave errada); expulsar troca a época e o expulso não decifra a seguinte; um membro 14 ouve e vê junto; `derrubar` → `NuvemDesligada { Falha }` e a sala continua pelo caminho de hoje; o teto a 90% → `NuvemDesligada { Cota }`.

### N6 — O app · ramo `feat/nv-app`

**Dono de:** a segunda conexão no `seele-core` (`crates/seele-core/src/nuvem/conexao.rs`: um `Rtc` do `str0m` com a API de SDP, ICE contra a Cloudflare), a voz (`voice.rs` publica a faixa Opus cifrada e entrega à cadeia do `seele-voz` o que chega decifrado, por remetente), a tela e a câmera (`tela.rs`/`video.rs`), «quem está falando» medido do lado de quem ouve, o registro de chamada (`como: nuvem`), a FFI (`Snapshot` com `pela_nuvem: bool`) a frase discreta «PELA NUVEM» na tela da ligação, e para quem hospeda a linha do servidor «a voz e a tela deste servidor saem pela nuvem» / «a cota da nuvem acabou: saindo do seu PC» (bloco `NUVEM-CHAMADA-INICIO/FIM`). O pedido de quadro-chave de um assinante novo (o PLI que a Cloudflare repassa) chega ao codificador de quem transmite, sem derrubar a imagem de quem já assiste.

**Testes:** de ponta a ponta com o `SfuDeTeste` e o servidor real da N5: falar e ouvir, transmitir e assistir pela nuvem; a nuvem cai e a voz volta a quem hospeda com lacuna ≤ 1 s (medida no teste); a reconexão do enlace abre sessão nova e fecha a velha; o aviso de qualidade e o diagnóstico continuam medindo.

### N7 — A página · ramo `feat/nv-pagina`

**Dono de:** a cifra no `seele-web` (expor `Cifrador`/`Decifrador` ao JS), `apps/seele-app/ui/nuvem-web.js` (novo: `RTCPeerConnection` com a Cloudflare, negociada pelo `ctl`), o worker da `RTCRtpScriptTransform` (`ui/nuvem-cifra-worker.js`), e as ligações em `voz-web.js`, `compartilhar-web.js` e `palco-imagem.js`. Sem `RTCRtpScriptTransform`, não manda `NuvemPossivel` e segue como hoje.

**Testes:** bancadas `nuvem-na-pagina.cjs` (Chromium e WebKit): ouvir, falar, assistir e transmitir pela nuvem contra o `SfuDeTeste` e um `seeled` de teste; sem a transformação, o caminho de hoje sem erro no console.

## Onda 3 — integração (coordenador)

Juntar, rodar a bateria consolidada do que mexeu, as bancadas novas e vizinhas, completar o ADR 0075 e o índice, e um roteiro em `docs/medidas/` para o dono provar com a Cloudflare real entre duas casas.

---

### N1b — A prova, rodada 2: as travadas sob perda · ramo `feat/nv-prova-2`

**Por quê:** a rodada 1 (`docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`) disparou o critério (c): a 3% de perda, a tela pela Cloudflare trava mais que a de hoje, porque só 24% dos PLI de quem assiste chegam a quem transmite, e a chave de ~120 KiB perdida demora segundos para ser reposta. O dono escolheu medir as correções antes da onda 2.

**Dono de:** o exemplo `crates/seele-enlace/examples/prova_da_nuvem.rs`, a bancada `prova-da-nuvem.cjs` se precisar, e a seção nova «Rodada 2» na mesma medida. **Sem código de produto**: o que a rodada achar vira requisito da N6.

**O que medir**, pelo `str0m`, a 3% de perda, contra a Cloudflare real e contra o caminho de hoje, **5 rodadas de 20 s** em cada caso (a rodada 1 usou 3; mantenha os mesmos números de comparação):
1. **O pedido de chave por fora da Cloudflare**, como o produto já faz (ADR 0067 §4, `KeyFrameRequested` pelo canal de controle via quem hospeda): quem assiste avisa quem transmite por um canal à parte, com o atraso de ida e volta típico até quem hospeda. Leia como o produto pede a chave hoje e imite isso, sem depender do PLI pela Cloudflare.
2. **Mais retransmissão**: o teto de RTX/NACK do `str0m` maior para o vídeo.
3. **Chave periódica** (por exemplo a cada 2 s) e, se o codificador do produto (`seele-video`) permitir, **renovação intra gradual** em vez de uma chave grande.
4. **As três juntas.**

Meça também o caminho de hoje com as mesmas correções, só como referência.

**Critério:** a tela pela Cloudflare, com a melhor combinação, trava **no máximo** o mesmo que o caminho de hoje **como ele é** (contagem e duração somada), sem passar dos limites de atraso (100 ms na tela, 50 ms na voz) e sem a banda média passar de 20% acima da de hoje. A medida diz qual combinação passou e qual a N6 deve implementar, ou que nenhuma passou.

**Credencial:** a mesma de antes, lida só de `~/.seele-prova-nuvem.env` no comando, com a saída filtrada.

---

## Onda 2 — o que a prova mudou (02/12/2026)

A prova está em `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md` (rodadas 1 e 2; leia «Achados da Cloudflare», «Para a N3» e «Para a N6»). Veredito: **passa com controle + ritmo** (a 3% de perda, 2,0 travadas e 2,1 s por 100 s, contra 2,3 e 6,7 s de hoje; tela +65 ms, voz +20 ms; banda igual). A margem é pequena e ruidosa: a onda 3 repete a medida com o produto.

**Regras novas para todas as partes da onda 2:**
- Cada cópia usa a **própria** pasta `target/` (não aponte `CARGO_TARGET_DIR` para a da integração: ela inchou para 144 GB e deixou binários com caminho de cópia errado). Antes do `herdr-finish`, apague a sua `target/`.
- A ordem da Cloudflare: **assinar só depois que quem publica ligou e mandou pacotes**; `not_found_track_error`/`empty_track_error` vêm com HTTP 200 dentro de `tracks[]`; uma assinatura recusada deixa a sessão presa (tentar de novo pede sessão nova); `tracks/new` de assinatura pode passar de 5 s; `tracks/close` responde 425 antes de a conexão de quem assiste ligar.

### N8 — A Cloudflare como ela é: o SFU de teste fiel e o cliente da API · ramo `feat/nv-cloudflare-fiel`

**Dono de:** `crates/seele-enlace/src/teste/sfu.rs` e `crates/seele-nuvem/src/api.rs`.
- O `SfuDeTeste` passa a reproduzir os achados: candidatos no formato da Cloudflare (`typ host ufrag <u> generation 0`), só IPv4, os dois erros dentro de `tracks[]` com 200, a sessão presa depois de assinatura recusada, a demora de assinatura configurável, o 425 do `tracks/close`, e o filtro de PLI (repassar só uma fração, configurável: a rodada 1 mediu 24%). Cada achado com um teste.
- O `ClienteDoSfu` trata cada um: os erros por faixa viram `ErroDoSfu` nomeado; `assinar` com prazo de 15 s; uma função `assinar_quando_houver(...)` que tenta de novo, **em sessão nova**, enquanto a faixa ainda não existe ou está vazia, com prazo total; `fechar` repete no 425.
- **Rode primeiro e avise cedo**: N5 e N6 mesclam o seu ramo assim que o `SfuDeTeste` fiel existir.

### Acréscimos à N6 (o app) — da «Para a N6» da medida

- A conexão com a Cloudflare mora em **`seele_enlace::nuvem`** (novo, `crates/seele-enlace/src/nuvem.rs`), para o servidor (N5) usar também: `str0m` com a API de SDP; **normaliza os candidatos que vêm da Cloudflare** antes de entregar ao `str0m` (o 0.24.1 ignora a linha inteira; função pura com teste, a forma está no exemplo da prova); **só IPv4** no lado local; e um **teto de ritmo de saída do vídeo abaixo de 13 Mbit/s** enquanto uma chave sai (o ritmo do `str0m` é 1,1 × a estimativa e num enlace rápido voltaria à rajada que a janela de NACK de quem recebe não cobre).
- **O pedido de chave vai pelo controle** (`KeyFrameRequested` via quem hospeda), e não pelo PLI, que a Cloudflare filtra. **Sem chave periódica.** O teto de RTX fica como está.
- Teste a mais: com o `SfuDeTeste` fiel filtrando o PLI e 3% de perda, a tela de quem assiste se recupera pelo pedido via controle.

### Acréscimo à N5 (o servidor)

- Quem hospeda assina pela `seele_enlace::nuvem` da N6 (para os membros antigos). Faça essa parte por último, depois de mesclar a N6; até lá, o resto do servidor não depende dela.
- O `KeyFrameRequested` de um membro 15 pela nuvem chega a quem transmite pelo caminho de hoje (o servidor já faz isso; confirme e teste com o PLI filtrado).

### Onda 3 — acréscimo

**Conferir o cruzado app → Safari:** o app transmite (o fluxo do `seele-video` com CABAC declara `profile_idc = 100` no SPS, negociado como 42e01f no SDP) e uma página no WebKit assiste pela nuvem. Se não decodificar, o codificador passa a Constrained Baseline estrito (CAVLC no OpenH264, `kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel`, `eAVEncH264VProfile_ConstrainedBase`), aceitando 13–16% de bytes a mais. Decisão do coordenador em 02/12: manter o CABAC até essa prova.

Repetir a medida da rodada 2 **com o produto** (o ritmo real do `str0m` com a estimativa, a página sob perda, perda em rajadas) na Cloudflare real, antes de chamar a entrega de pronta.

### N9 — O H.264 do navegador pelo str0m · ramo `feat/nv-h264-do-navegador`

**O defeito (achado da N7, caso 4 da bancada `nuvem-na-pagina.cjs`):** a tela de uma **página** na nuvem não chega a quem a recebe pela **ponte** de quem hospeda: o membro fora da nuvem fica sem `ScreenOpened` e quem transmite recebe `KeyFrameRequested` sem parar. Página para página a mesma tela decifra. Suspeita (não confirmada): o `str0m` de quem hospeda desempacota o H.264 **real** de um navegador (SPS/PPS em claro, talvez em STAP-A, códigos de início) de um jeito que muda o começo em claro, e `Decifrador::decifrar` dá `Adulterado` em todo quadro-chave. O teste `um_membro_14_ouve_e_ve_quem_esta_na_nuvem` só usa quadros de mentira.

**Por que é maior que a ponte:** um **app** na nuvem assistindo a tela de uma **página** também desempacota pelo `str0m` (a `seele_enlace::nuvem`). Prove os dois sentidos que passam pelo `str0m`: navegador → ponte e navegador → app; e confira app → navegador.

**Dono de:** o diagnóstico (com rastro no `servidor_da_bancada` e um teste que reproduz com quadros reais de navegador gravados como vetor), e a correção onde ela couber — no `bytes_em_claro`/AAD da `cifra_de_midia` (normalizar o começo em claro, por exemplo comparar NAL a NAL sem códigos de início nem agregação), ou no lado que remonta. Sem mexer no que a N7 ainda está fazendo na página além do necessário para a bancada.

**Teste:** o caso 4 da bancada passa no Chromium e no WebKit (a tela da Ana chega ao Caio pela ponte); um teste de ponta a ponta com um vetor de quadros H.264 reais de navegador, cifrados como a página cifra, decifra no `str0m` (ponte e membro app).

### N10 — A colisão da oferta na página · ramo `feat/nv-colisao-na-pagina`

**O defeito (achado da N9, 1 de 8 no WebKit, caso 2 da bancada, voz):** o servidor registrou «NuvemPublicar cruzou com um NuvemAssinar; descartado» e o Beto nunca publicou. Em `apps/seele-app/ui/nuvem-web.js`, `oferecer()` só arma o estado de espera **depois** de `setLocalDescription` e de juntar os candidatos; um `NuvemAssinar` que chega nessa janela não é visto como colisão, a página põe a assinatura atrás da publicação, manda um `NuvemPublicar` que o servidor descarta e espera `NuvemPublicada` até o prazo. O servidor não guarda a oferta: é a página que desfaz.

**Dono de:** `apps/seele-app/ui/nuvem-web.js` (e o que precisar na bancada). Marcar «ofertando» **antes** do `createOffer`; um `NuvemAssinar` nesse estado é colisão (a página é o par educado: desfaz a oferta, responde à da nuvem e reoferece depois), como o app faz em `RemetenteDaNuvem::responder_desfazendo`.

**Também:** uma rodada do WebKit travou em `entrarNaVoz`, sem rastro no servidor. Investigue se é a mesma família; se não for, diga o que achou.

**Teste:** a bancada `nuvem-na-pagina.cjs` com um caso que força a colisão (o servidor de teste atrasa a resposta da publicação para o `NuvemAssinar` cair na janela); 10 rodadas no WebKit e 5 no Chromium, todas verdes.

### N11 — Sem colisão: quem hospeda dá a vez · ramo `feat/nv-a-vez`

**O defeito (achado da medida na Cloudflare real, t7c):** a colisão tratada pelo par educado (N10) falha na Cloudflare real nos dois motores: depois do rollback, o `setRemoteDescription` da oferta da Cloudflare dá `RTP extension ID reassignment not supported (collision on active MID 1, old_uri=ssrc-audio-level, new_uri=transport-wide-cc)`. A Cloudflare reusa o mid que a página desfez com outro mapa de extensões, e o navegador ainda o considera ativo. O `SfuDeTeste` não reproduz (mapa de extensões do `str0m`).

**Decisão do coordenador:** tirar a colisão do protocolo em vez de tratá-la. Quem hospeda já faz «uma coisa por membro»; passa a **dar a vez** antes de qualquer oferta do membro:
- o membro manda `NuvemQueroPublicar` (sem SDP) quando tem faixa nova; quem hospeda responde `NuvemSuaVez` só quando aquele membro não tem assinatura em andamento, e **não manda `NuvemAssinar` a esse membro** até a publicação terminar (`NuvemPublicada` ou erro);
- só com `NuvemSuaVez` o membro cria a oferta e manda `NuvemPublicar`; nunca há duas ofertas cruzadas, e ninguém faz rollback;
- um `NuvemPublicar` sem vez é recusado; o prazo da vez é curto (por exemplo 5 s) para um membro que sumiu não travar as assinaturas dos outros.

Protocolo 15 ainda não publicado: as mensagens novas entram nele (vocabulário, exemplar, sementes do fuzz). A regra «todo NuvemPublicar ainda não atendido quando sai um NuvemAssinar é nulo» e o par educado da página e do app saem (ou ficam só como defesa, sem rollback de transceptor já ligado). ADR 0075 atualizado.

**Dono de:** `seele-proto` (mensagens), `seele-server/src/nuvem/conducao.rs` e testes, `seele-core/src/nuvem/membro.rs`, `seele-enlace/src/nuvem.rs` se precisar, `apps/seele-app/ui/nuvem-web.js`, a bancada `nuvem-na-pagina.cjs`.

**Teste:** unidade na condução (pedido de vez com assinatura em andamento espera; assinatura com vez dada espera; prazo da vez); ponta a ponta com o `SfuDeTeste` (as duas ordens que antes colidiam); a bancada com `--colisao antes|depois` verde no Chromium e no WebKit **contra a Cloudflare real** (credencial lida só de `~/.seele-prova-nuvem.env` dentro do comando, saída filtrada, nada gravado) e contra o `SfuDeTeste`.

### N12 — A chave do VideoToolbox com SEI · ramo `feat/nv-sei-do-videotoolbox`

**O defeito (achado A da medida na Cloudflare real, t7c, bancada `app-para-a-pagina-pela-nuvem.cjs`):** com o codificador do sistema do macOS (VideoToolbox) a chave sai `SPS, PPS, SEI(6), IDR` (profile_idc 100, constraint 0) e o worker da página dá `falhasDeDecifrar` em **toda** chave (22 e 24 em 2 rodadas; 0 com OpenH264), no Chromium e no WebKit: nenhuma chave chega e nada decodifica. Se o app do macOS transmite pelo VideoToolbox, app (macOS) → página pela nuvem fica sem imagem. Suspeita: o empacotador ou o desempacotador mexe no começo em claro quando há SEI (STAP-A, ordem, ou o `bytes_em_claro` da `cifra_de_midia` que conta até o cabeçalho da primeira fatia e inclui o SEI). Prove os sentidos que passam pelo navegador e pelo `str0m` (app → página, página → app, app → app) com o SEI.

**Dono de:** o diagnóstico com rastro (os bytes em claro dos dois lados de um quadro que falha), e a correção onde ela couber (`crates/seele-proto/src/cifra_de_midia.rs`, o worker da página, ou o lado que remonta). Um vetor de quadros reais do VideoToolbox gravado como fixture.

**Teste:** o vetor do VideoToolbox decifra no worker da página e no `str0m`; a bancada `app-para-a-pagina-pela-nuvem.cjs` com o VideoToolbox decodifica no Chromium e no WebKit (contra o `SfuDeTeste` e, se der, contra a Cloudflare real com a opção da bancada, credencial só dentro do comando).

### N13 — A banda, as rajadas e o tempo de abrir pela Cloudflare · ramo `feat/nv-banda`

**O que a medida com o produto achou (seção «Onda 3 — com o produto» da medida):**
1. **Banda:** pela Cloudflare a estimativa do `str0m` para em ~0,85 Mbit/s (teto do codificador ~0,72), também **sem perda**, contra ~1,95 Mbit/s com perda e ~3,2 sem perda no caminho de hoje. A imagem pela nuvem sai com 2,6× menos bits. Isso contraria o motivo da nuvem («a qualidade vai sempre ser a melhor»).
2. **Rajadas** (Gilbert, média de 3%, 20 ms ruins): 11 travadas e 4,8 s parados por 100 s pela nuvem, contra 3 e 2,0 s hoje.
3. **Tempo de abrir:** cada `tracks/new` de assinatura de uma faixa recém-publicada leva 7,7–9,2 s (a espera do `empty_track_error`).

**Dono de:** o diagnóstico com evidência e as correções em `crates/seele-enlace/src/nuvem.rs` (estimativa, sondagem/padding, RTX/NACK, ritmo), na condução do servidor quanto ao **momento** de assinar (sem mexer na vez da N11 além do necessário; avise o coordenador), e no `seele-nuvem` se a API pedir. Hipóteses a conferir, não a assumir: o `str0m` sem sondagem (padding) não sobe a estimativa; o feedback TWCC da Cloudflare chega diferente; o teto inicial; a janela de NACK (`MAX_MISORDER` = 100, achado da rodada 2) sob rajadas; o servidor assinando cedo e esperando o `empty_track` com recuo longo.

**Critério, com o produto na Cloudflare real** (exemplo `nuvem_real` e bancadas da medida, credencial só dentro do comando, disco de RAM): a estimativa sem perda passa de 2,5 Mbit/s e com 3% de perda chega perto da de hoje (no mínimo 80%); em rajadas, as travadas pela nuvem não passam das de hoje (contagem e segundos parados, 5×20 s); a tela pela nuvem abre em menos de 2 s na mediana depois de quem transmite começar. O atraso continua dentro dos tetos (+100 ms tela, +50 ms voz). Se algum critério não for alcançável, a medida diz por quê com evidência.

### N14 — Um palco por tela na troca de caminho · ramo `feat/nv-um-palco`

**O defeito (achado da N12, só no Chromium, 3 de 10 com o VideoToolbox, bancada `app-para-a-pagina-pela-nuvem.cjs sistema --sfu-de-teste`):** a página recebe `ScreenOpened` pelo caminho de quem hospeda (`fluxos.rs`), depois abre pela nuvem (`nuvem-web.js`), ~34 quadros, e um `ScreenClosed` da tela 1 fecha o palco enquanto os quadros da nuvem continuam (decodificador com 5 entradas). Regra: a tela de uma pessoa tem **um palco só** na página; trocar de caminho (quem hospeda ↔ nuvem) não fecha o palco do caminho novo, e um `ScreenClosed` de uma geração velha não fecha a nova.

**Também:** o `servidor_da_bancada --nuvem-da-cloudflare` deixa o `nuvem-<pid>.json` (com a credencial) na pasta quando a bancada o encerra com sinal: apagar também no SIGTERM/SIGINT.

**Teste:** a bancada 10 de 10 no Chromium e no WebKit com o VideoToolbox e com o OpenH264 (`--sfu-de-teste`); um teste que reproduz a ordem (abertura por quem hospeda, depois pela nuvem, depois o fechamento da geração velha).
