# Plano: alcance (relay e ponte) e conta SEELE — divisão em agentes

**Desenhos:** `docs/superpowers/specs/2026-12-01-alcance-relay-e-ponte-design.md` e `docs/superpowers/specs/2026-12-01-conta-seele-design.md` (leia o seu, e o outro onde tocar).
**Base:** ramo `feat/alcance-e-conta`, criado de `feat/voz-e-diagnostico`. Cada parte tem ramo e worktree próprios, saídos da base; o coordenador integra.

## Regras para todas as partes

- Commits locais no estilo do repositório (`feat: …`/`fix: …`, em inglês), com o trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. **Sem push, sem deploy, sem mexer em produção** (o ponto de encontro e a VPS são do dono).
- Teste só o que você mexeu: os testes do(s) crate(s) da sua parte, `cargo clippy -p <crate> --all-targets -- -D warnings` e `cargo fmt`. Use `CARGO_TARGET_DIR=$PWD/target`.
- Dependência nova: licença na lista do `deny.toml` (MIT, Apache-2.0, BSD, ISC, MPL-2.0, Zlib…), mantida, e justificada no ADR ou no commit. Já no lock: `argon2`, `aes-gcm`, `reqwest`, `hyper`, `rusqlite`, `rustls`, `tokio`.
- Textos de interface em PT-BR em `apps/seele-app/ui/frases.js`; frontend sem framework e sem npm (ADR 0019).
- Fio publicado só muda **versionado** e sem quebrar pares e pontos antigos (o truque da segunda linha do `ATENDE`, ADR 0068/0069). Se algo da sua parte só fecha quebrando compatibilidade, pare e diga ao coordenador.
- Não use o nome «ponte» em identificadores novos (já é a ponte FFI/Tauri, `ligar_pela_ponte.rs`): use `repasse` para o TURN embutido e `relay` para o candidato.
- Fique no seu escopo. Precisa de algo fora dele? Defina a interface do seu lado, documente no relatório e o coordenador liga na integração.
- Ao terminar: relatório curto (o que fez, como testou, o que ficou de fora, interfaces para a integração) ao coordenador, e `herdr-finish`.

## Onda 1 (em paralelo)

### P1 — Cliente TURN no enlace · ramo `feat/ac-turn-cliente`
**Dono de:** `crates/seele-enlace` (módulo novo `relay`, a triagem do soquete em `ponta.rs`, a entrada do candidato `relay` no `str0m`), e o que precisar para a **segunda chamada** do lado de quem liga em `seele-core` (enlace/cliente).
- Subconjunto do RFC 8656 sobre UDP: Allocate com credencial de longo prazo, Refresh antes de vencer, CreatePermission só para o par, ChannelBind/ChannelData (Send/Data como recuo). ChannelData (primeiro byte 64–79) reconhecido na triagem sem quebrar ENC/3, STUN, DTLS e RTP.
- **Interface:** `pub struct Relay { pub endereco: SocketAddr, pub usuario: String, pub senha: String, pub origem: OrigemDoRelay }` com `enum OrigemDoRelay { SuaCloudflare, Repasse { nome: String } }`; a ligação recebe `Vec<Relay>` (vazio = como hoje). Contadores de bytes enviados/recebidos por relay por ligação (para o teto). `par_escolhido()` passa a dizer quando o par é `relay` e de qual origem.
- **Quando:** só se o direto não abriu num prazo (constante, sugestão 5 s): aloca e **chama de novo** com o candidato `relay` (o `CHAMA` já reserva lugar para um candidato de TURN). Ligação que abre direto não muda nada.
- **Teste:** um servidor TURN de teste (mínimo, no `tests/`, ou um crate dev-dependency de licença permitida) e uma ligação de ponta a ponta que só abre pelo relay (o caminho direto bloqueado); a ligação direta continua sem alocar.

### P2 — O repasse: servidor TURN embutido · ramo `feat/ac-repasse`
**Dono de:** um crate novo `crates/seele-repasse` (e a entrada dele no workspace).
- Servidor TURN UDP mínimo e duro: credencial curta emitida pelo próprio repasse para **um par de endereços** (`emitir(par: [SocketAddr; 2], validade) -> (usuario, senha)`), só repassa entre esses dois, por definição 1:1 (nunca devolve mais do que recebe), tetos de banda, de alocações simultâneas e de GB no mês (contador persistível por quem embute), recusa todo o resto sem resposta amplificada. Sobe e desce sob demanda (`Repasse::subir(config) -> Alca`, `Alca::encerrar()`).
- Decida entre um crate de servidor TURN mantido e de licença permitida, ou o mínimo próprio; registre no ADR (rascunho em `docs/adr/` com número livre, status «proposto»).
- **Teste:** com um cliente TURN de teste (próprio ou dev-dependency): repassa entre o par autorizado; recusa terceiro, credencial vencida, destino fora do par; respeita os tetos; não amplifica.

### P3 — O relay da Cloudflare de cada um · ramo `feat/ac-cloudflare`
**Dono de:** um módulo novo em `crates/seele-core` (`relay_cloudflare.rs`), as preferências e o segredo dele, e a tela **Configurações › Rede** no app (`apps/seele-app/src` comandos novos, `apps/seele-app/ui` a seção nova, `frases.js`).
- Cliente da API da Cloudflare Realtime TURN (gerar credenciais curtas a partir do ID da chave TURN e do token, via `reqwest`), credenciais nunca guardadas. A chave e o token ficam no armazenamento local do app, com a proteção dos outros segredos locais.
- Aceite com o texto do desenho (§2), teto mensal em GB (padrão 500), uso do mês na tela, zera no mês, e **por app** (o aviso diz que a mesma chave em outro PC não soma). Ao bater o teto, não emite credencial.
- **Interface:** `fn relays_para_ligacao(&self) -> Result<Vec<CredencialTurn>, Motivo>` com `CredencialTurn { urls: Vec<String>, usuario, senha }` (o coordenador converte para o `Relay` do P1) e `fn somar_uso(bytes: u64)`.
- **Teste:** unidade com a API simulada (servidor HTTP local), teto, virada do mês, tela pela bancada Playwright do app (padrão de `apps/seele-app/bancada/*.cjs`).

### P4 — O ponto de encontro novo · ramo `feat/ac-ponto-novo`
**Dono de:** `crates/seele-proto/src/encontro.rs` (e vizinhos do fio do ponto), `crates/seele-encontro`, e a seção «Antes de publicar…» em `docs/ponto-de-encontro.md`.
- **(a) Candidato `relay` de quem hospeda:** o `ATENDE` pode levar um candidato `relay`, e o `AQUI` para o nativo passa a levá-lo, versionado (pares e pontos antigos ignoram).
- **(b) O aceite da ponte, cifrado:** uma troca nova repassada pelo ponto entre quem liga e a sala do código: o pedido leva um envelope **cifrado para a chave do código** de quem recebe (nome da ponte e de quem liga), e a resposta (aceito/recusado) volta cifrada para quem pediu. O ponto só vê que há uma ponte. Inclua os ajudantes de selar/abrir no `seele-proto` (Ed25519 → X25519 ou equivalente; registre a escolha).
- **(c) O aparelho no registro (conta, decisão M):** o registro do código leva um identificador de aparelho; vale o último aparelho que **ligou** o receber ligações (não o último reavivamento), e o ponto avisa o aparelho que perdeu, que para de disputar. Sem o campo, o comportamento de hoje.
- Tetos e taxa do ponto valem para as mensagens novas. **Nada de deploy:** deixe o roteiro de publicação (o que muda, compatibilidade com app antigo e ponto antigo) em `docs/ponto-de-encontro.md`.
- **Teste:** os testes do `seele-encontro`/`seele-proto` e os de conformidade do ponto que você tocar; um ponto antigo e um app novo, e um ponto novo e um app antigo, continuam ligando.

### C1 — O serviço de contas · ramo `feat/ac-servico-de-contas`
**Dono de:** um crate binário novo `crates/seele-contas` e `docs/implantar-contas.md`.
- HTTP (atrás do proxy TLS da VPS), SQLite, sem estado em memória que não possa cair. Segue o **contrato da API** abaixo. Hash Argon2id da chave de autenticação; desafio assinado com rótulo `SEELE-CONTA-v1` e mais de 32 bytes (ADR 0061, regra dos 32 bytes); limites de tentativa por IP e por conta; e-mail por SMTP configurável (confirmar endereço, avisar entrada nova) com um modo «registrar em log» para testes; apagar a conta apaga tudo; exportar.
- **Teste:** integração HTTP de cada ponto do contrato, inclusive os de recusa (assinatura errada, desafio reusado, limites).

### C2 — A cripto e a sincronização do lado do cliente · ramo `feat/ac-conta-cliente`
**Dono de:** um crate biblioteca novo `crates/seele-conta`, que compila também para `wasm32-unknown-unknown` (sem I/O, sem tokio).
- **Frase de 24 palavras** BIP39 com a lista oficial em português: da chave de 32 bytes para as palavras e de volta, checagem, sugestão da palavra mais próxima, e o sorteio de posições para confirmar.
- **Senha:** Argon2id(senha, sal) → chave de autenticação e chave do cofre (parâmetros fixos, iguais no nativo e no wasm). **Cofre:** selar/abrir a chave da identidade (AEAD). **Chave das listas:** HKDF da chave da identidade, rótulo `seele-listas-v1` (decisão N).
- **Listas:** formato de item (servidor, amigo — com a lembrança «é ponte» —, perfil, preferência), cifra por item, versão e junção por item (o último que mudou vence; apagar é marca).
- **API:** os tipos serde do contrato abaixo (`seele_conta::api`), e o cliente HTTP **fora** deste crate (fica para C3).
- **Teste:** vetores BIP39 oficiais, ida e volta, junção, e `cargo build -p seele-conta --target wasm32-unknown-unknown`.

#### Contrato da API (C1 implementa, C2 tipa)
JSON sobre HTTPS, prefixo `/v1`. Conta = chave pública Ed25519 (base64url).
- `POST /v1/desafio` → `{desafio}` (aleatório, de uso único, expira em 2 min). Toda assinatura é Ed25519 sobre `"SEELE-CONTA-v1\n" + acao + "\n" + desafio + "\n" + sha256(corpo)`.
- `POST /v1/contas` `{chave_publica, email, sal, hash_auth_cliente, cofre, desafio, assinatura}` → cria, manda o e-mail de confirmação.
- `POST /v1/confirmar` `{token}`.
- `POST /v1/sal` `{email}` → `{sal}` (resposta igual, com sal falso estável, para e-mail inexistente).
- `POST /v1/entrar` `{email, auth, aparelho}` → `{sessao, chave_publica, cofre}`.
- `POST /v1/sair` (sessão) · `GET /v1/aparelhos` · `DELETE /v1/aparelhos/{id}`.
- `POST /v1/senha` `{novo_sal, novo_auth, novo_cofre, desafio, assinatura}` → troca a senha; vale tanto logado quanto pela frase (a assinatura da chave é o que autoriza).
- `GET /v1/listas?desde={versao}` → `{itens:[{id, versao, apagado, cifrado}], versao}` · `POST /v1/listas` `{itens:[…]}` (sessão).
- `GET /v1/exportar` · `DELETE /v1/conta` `{desafio, assinatura}`.

## Onda 2 (depois da integração da onda 1)

- **P5 — A ponte de amigo de ponta a ponta:** a opção e os tetos, rede medida, a troca «sou ponte» entre amigos e a lembrança na agenda, a descoberta só entre os lembrados, «pode servir agora?», o aceite do outro lado pelo ponto novo, a credencial para o destino, a opção do servidor «aceitar entradas por ponte de amigos» e a marca na lista, o caminho no registro de chamada, o ADR que emenda 0022/0063, e o roteiro da medida de IPv6.
- **C3 — A conta no app:** Configurações › Conta, o cliente HTTP, criar/entrar/sair/aparelhos/frase/apagar, a troca de identidade (G) e o arquivo de identidades, a sincronização das listas, o aviso do segundo aparelho, e o ADR que emenda o 0061.
- **C4 — A conta na página:** entrar (F), cofre aberto no wasm, a lista de servidores e amigos da conta, o arquivo das chaves antigas da página.

## Integração (coordenador)

Junta a onda 1 em `feat/alcance-e-conta`, liga as interfaces (P3 → P1, P2 ↔ P1 numa ligação de ponta a ponta pelo repasse), roda os testes do que mudou e só então abre a onda 2.

---

## Onda 2 — o que a onda 1 deixou (interfaces, já integradas em `feat/alcance-e-conta`)

Leia os relatórios abaixo como fatos do código; confira no código antes de usar.

**Cliente TURN (P1):** `seele_enlace::{Relay, OrigemDoRelay { SuaCloudflare, Repasse { nome } }, UsoDoRelay}` (reexportados em `seele_core::enlace` e `seele_ffi`); `Ponta::alocar(relay, pares: Vec<IpAddr>)`, `Ponta::discar_com_relays(discagem, Vec<Alocacao>)`, `Conexao::relay()`. No `seele-core`: `Chegada::com_relays(FonteDeRelays)` (`FonteDeRelays::nova(|| async { Vec<Relay> })`, chamada só quando o direto não abriu: segunda chamada pelo `CHAMA`, `enlace/pelo_relay.rs`), `ParEscolhido.relay: Option<TipoDeRelay>`, `Enlace::relay_do_caminho()`, `Enlace::uso_dos_relays()`. Fora: a reconexão (`enlace::voltar`) não usa relay; vale o primeiro relay que alocar.

**Repasse (P2, ADR 0072):** `seele_repasse::{Config, Repasse, Alca}`: `Config::nova(escuta)` (`ip_anunciado` obrigatório se escuta em 0.0.0.0/::, `portas`, `teto_alocacoes` 4, `teto_banda` 2,5 MB/s, `teto_mes` 50 GB, `usado_no_mes`), `Repasse::subir(config) -> Alca`, `Alca::endereco()`, `Alca::emitir(par: [SocketAddr; 2], validade) -> (usuario, senha)` (porta 0 = qualquer porta daquele IP), `Alca::uso()`, `Alca::encerrar() -> Uso`. A validade cobre a ligação inteira; virar o mês e guardar o contador é de quem embute; com porta no roteador, abrir também a faixa `portas`. **Provado na integração:** `crates/seele-enlace/tests/pelo_repasse.rs` abre uma ligação só pelo repasse.

**Cloudflare (P3):** `seele_core::relay_cloudflare` (via `seele_ffi`); no app, `rede::RelayDoApp` (instância única) e `rede::relays_da_ligacao(relay) -> seele_ffi::RelaysDaLigacao`; **já ligado** ao `connect` do app (`ConnectConfig::relays`), com o uso da Cloudflare somado no fim da sessão (`seele-ffi`, `somar_o_uso_da_cloudflare`). Frase do teto: `FRASES_DO_RELAY.recusas.no_teto`. A sala pessoal e o HOSPEDAR AQUI ainda não alocam relay (é do P5, junto do ponto novo).

**Ponto novo (P4):** `seele_proto::encontro::linhas` (`com_relays(&atende, &relays)` para quem hospeda; `relays(&aqui)` para quem liga; `chave(&aqui)` + `Codigo::confere_chave` — sem linha `CHAVE` é ponto antigo, não consultar), `seele_proto::encontro::aceite` (`selar_pedido(chave, nonce32, PedidoDeAceite { quem_liga, quem_repassa })`, `consulta`, `ler_decidiu`/`ler_resposta3`, `abrir_decisao`, `PRAZO_DA_CONSULTA`; na sala: `ler_consultado`, `abrir_pedido(semente)`, `decide`), `seele_proto::encontro::aparelho` (`com_aparelho(moro3, AparelhoAssinado)` — id de 8 bytes guardado com a identidade, `ligou` = hora em que ligou o receber; `ler_outro`, `prova`; a linha não cabe com duas dicas IPv6 longas: mande uma dica só). Roteiro de publicação em `docs/ponto-de-encontro.md`. A seção «O que ele não resolve» ainda diz que relay está fora: o ADR do P5 emenda.

**Conta, cliente (C2):** `seele_conta::{frase, senha, cofre, listas, api, Aleatorio, chave_publica}` (lib pura, também `wasm32`). Acaso pela trait `Aleatorio` (app: `getrandom`; página: `crypto.getRandomValues`); tempo em ms Unix como argumento. Quem depender dela ganha a aresta em `xtask/src/check_deps.rs`. Falta o tipo `bloqueado` nas listas (variante nova, sem quebrar).

**Conta, serviço (C1):** `crates/seele-contas`, contrato em `docs/implantar-contas.md` §«O contrato da API» (trocar a senha derruba as sessões abertas; criar com e-mail que já existe responde 201 igual; CORS por `--origem`). **Provado na integração:** `crates/seele-contas/tests/com_o_cliente.rs` (criar, confirmar, entrar em outro aparelho, abrir o cofre, recuperar pela frase, sincronizar um amigo, apagar).

### P5 — A ponte de amigo de ponta a ponta · ramo `feat/ac-ponte-de-amigo`
**Dono de:** o que liga a ponte no `seele-core` (descoberta, «pode servir agora?», o pedido da credencial para o destino, o lado da sala que atende consultas e emite pelo repasse), a lembrança «é ponte» na `agenda.rs` e a troca dela entre amigos pelo canal cifrado (versionada: pares antigos ignoram), o relay de **quem hospeda** (a sala pessoal e o HOSPEDAR AQUI alocam a própria Cloudflare e anunciam a linha `RELAY` no `ATENDE`), a opção «Deixar meus amigos usarem este PC como ponte» (desligada por padrão, teto, rede medida por plataforma, só com caminho alcançável), o aceite do outro lado na ligação pessoal (pela consulta cifrada do ponto novo), a opção de quem hospeda «aceitar entradas por ponte de amigos» (ligada por padrão) e a marca na lista de pessoas, o caminho `relay_cloudflare`/`ponte` no registro de chamada e no estado da ligação, as frases, a mesma seção Configurações › Rede (acrescente, não reescreva), o ADR que emenda 0022/0063 (e a seção «O que ele não resolve» do `docs/ponto-de-encontro.md`), e o roteiro da medida de IPv6 (`docs/medidas/`). Se algo precisar de mudança no servidor (`seele-server`) para a marca «entrou pela ponte», faça versionado.
**Teste:** de ponta a ponta com ponto novo de teste: a ligação que só abre pela ponte de um amigo com aceite; recusa do outro lado; ponte desligada/no teto/rede medida diz «agora não»; quem não é amigo não recebe credencial; só amigos lembrados são procurados; com ponto antigo nada muda.

### C3 — A conta no app · ramo `feat/ac-conta-no-app`
**Dono de:** o cliente HTTP da conta (no `seele-core`, módulo novo, com `reqwest`), a pasta e o arquivo de identidades (troca G e «remover minha identidade deste aparelho», H, sem mudar o contrato cru do `identity.key`, ADR 0061), o id de aparelho de 8 bytes guardado com a identidade e a linha `APARELHO` no `MORO3` da sala pessoal com o aviso `OUTRO` (decisão M; até o deploy, o aviso de segundo aparelho ao entrar na conta), a sincronização das listas da linha 1 (servidores em que entra, AMIGOS com «é ponte», perfil, preferências que fazem sentido; os hospedados aparecem como «hospedado no PC X»), Configurações › Conta (criar, confirmar e-mail, entrar, sair, aparelhos, mostrar a frase em blocos com confirmação de posições, recuperar pela frase também sem conta, trocar senha, apagar, exportar, texto LGPD), as frases, e o ADR que emenda o 0061. A URL do serviço de contas é configurável (padrão: a do projeto, a definir pelo dono no deploy; em teste, local).
**Teste:** contra o `seele-contas` de verdade subido no teste: criar com a identidade existente sem mudar o código, entrar em segunda pasta de dados e virar a mesma pessoa (mesmo código), troca com arquivo da identidade antiga e posse dos servidores hospedados com aviso, recuperar pela frase, listas convergindo, sair sem trocar de pessoa; bancada Playwright da tela.

### C4 — A conta na página · ramo `feat/ac-conta-na-pagina`
**Dono de:** a página (`seele-web` e o que ela usa em `apps/seele-app/ui` só pelo lado do navegador, `identidade-web.js` e vizinhos): aba Conta no navegador (só entrar; criar conta é no app, decisão F), Argon2id e cofre pelo `seele-conta` no `wasm` (repita o vetor fixo de `crates/seele-conta/tests/senha_e_cofre.rs`), a chave aberta só na memória da aba salvo «lembrar neste navegador», o arquivo das chaves antigas da página no IndexedDB (não apagar), os contatos da página somando aos amigos da conta, e a lista de servidores e amigos vinda da conta. CORS conforme `--origem` do serviço.
**Teste:** os testes do `seele-web`/wasm e uma bancada Playwright da página contra o `seele-contas` local.

**Atenção a conflitos (os três tocam a interface):** acrescente seções e chaves novas em `frases.js` e `index.html` em blocos próprios, sem reordenar o que existe; P5 e C3 tocam `apps/seele-app/src/main.rs` — comandos novos em blocos próprios.

---

## Onda 3 — a volta pelo relay e o relay de quem hospeda (pedido do dono, 02/12/2026)

Base: `feat/alcance-e-conta` com as ondas 1 e 2 integradas. As regras do começo deste plano valem. Leia a seção «Onda 2 — o que a onda 1 deixou» e o ADR 0074.

### R — A volta pelo relay · ramo `feat/ac-volta-pelo-relay`
**O problema:** uma ligação que abriu pelo relay (Cloudflare de quem liga, ou a ponte de um amigo) e cai no meio volta pela escada de sempre (`enlace::voltar`, `crates/seele-core/src/enlace.rs`), que é justamente a que não abria. A ligação não volta sozinha.
**Dono de:** a reconexão no `seele-core` (`enlace::voltar` e o que ela precisa guardar no `Enlace`: a `FonteDeRelays` e a origem do relay da sessão). Pode **reusar** o que está em `enlace/pelo_relay.rs`, sem mudar o comportamento da primeira discagem (o agente H mexe ali em paralelo: acrescente funções, não reescreva as existentes).
**O que tem de acontecer:** a volta tenta primeiro o caminho direto, como hoje; se ele não abre no prazo, e a sessão tem uma fonte de relays, pede credencial nova à fonte (a da Cloudflare é curta e pedida na hora; a da ponte de um amigo é pedida de novo ao amigo, com aceite já dado nesta ligação — não pergunte de novo a quem recebe dentro da mesma ligação, se o desenho permitir; se não permitir, registre por quê), aloca e volta pelo relay. Uma sessão que entrou direto e cai continua voltando como hoje, e só usa o relay se o direto não voltar. O uso do relay na volta soma no teto (os contadores por relay).
**Teste:** de ponta a ponta com o NAT e o TURN de teste (`seele_enlace::teste::turn`): a ligação abre pelo relay, a rede cai no meio, e a sessão volta pelo relay sozinha, com a conversa seguindo; a que entrou direto volta direto sem pedir relay; sem fonte, como hoje.

### H — O relay de quem hospeda · ramo `feat/ac-relay-de-quem-hospeda`
**O que o dono quer:** quem hospeda (a sala pessoal e o HOSPEDAR AQUI) cola a chave da Cloudflare uma vez, e **todo mundo que entra e não tem caminho direto passa pelo relay de quem hospeda**, na cota dele, sem configurar nada.
**Dono de:** o lado do anfitrião no `seele-enlace` (aceitar uma conexão que chega pela alocação do próprio anfitrião: candidato `relay` local no `str0m`, permissão para o IP de quem liga, o que sai embrulhado e o que volta desembrulhado), o `seele-server` (`alcance/encontro.rs` e a hospedagem: alocar e mandar a linha `RELAY` no `ATENDE` com `seele_proto::encontro::linhas::com_relays`), o lado de quem liga para **usar** o relay do anfitrião que chega no `AQUI` (`linhas::relays(&aqui)` como candidato remoto; arquivos de `seele-core` da chegada e `enlace/pelo_relay.rs` — acrescente, não reescreva: o agente R reusa dali), e a ligação no app (a `RelayDoApp` de quem hospeda entra na sala pessoal e no HOSPEDAR AQUI, e o uso soma no teto dele).
**A regra que não muda:** o relay de quem hospeda **só entra quando o direto não abriu**. Na primeira chamada ninguém aloca. Quem liga, depois do prazo do direto, chama de novo — **também quando ele mesmo não tem relay**, desde que o ponto seja o novo (o `AQUI` com `CHAVE`/`RELAY` diz isso) —, e é no segundo `CHAMADO` da mesma tentativa que o anfitrião aloca e responde com `RELAY`. Escolha e registre como o anfitrião reconhece «a segunda chamada da mesma tentativa». Com o ponto antigo, nada muda (a linha não chega). Se quem liga e quem hospeda têm os dois relay, vale qualquer par que o ICE escolher; a conta é de quem alocou.
**Tetos:** alocações simultâneas do anfitrião por ligação e no total (um desconhecido não pode fazer o anfitrião alocar sem fim: só quem passou do primeiro `CHAMADO` e voltou na janela, e com teto por minuto), e o teto do mês da Cloudflare dele.
**Teste:** de ponta a ponta com o NAT e o TURN de teste e um ponto novo de teste: quem liga **sem** chave entra pelo relay de quem hospeda com o direto bloqueado; com o direto aberto, ninguém aloca; com o ponto antigo, nada muda; o teto de alocações do anfitrião segura uma enxurrada de `CHAMADO`s.

**Conflitos:** R e H tocam o `seele-core` do enlace; R em `voltar`, H na chegada e em `pelo_relay.rs`. Acrescentem, não reordenem. Comandos e frases novos no app, em blocos próprios.

---

## Onda 4 — o que ficou aberto do alcance (pedido do dono, 02/12/2026)

Base: `feat/alcance-e-conta` com as ondas 1, 2 e 3 integradas. As regras do começo deste plano valem. Leia o ADR 0074 inteiro (inclusive «O que ficou de fora») e a seção «Onda 2 — o que a onda 1 deixou».

### A — A ponte de um amigo para entrar num servidor, com a opção de quem hospeda e a marca · ramo `feat/ac-ponte-no-servidor`
**Hoje:** a ponte só entra na ligação pessoal, sempre com aceite de quem recebe.
**O que o dono decidiu (opção ii do desenho):** a ponte também vale para entrar num servidor hospedado em casa (HOSPEDAR AQUI), **sem aceite a cada entrada**: quem hospeda tem a opção **«Aceitar entradas por ponte de amigos», ligada por padrão**, e quem entrou pela ponte aparece **marcado na lista de pessoas** («entrou pela ponte de Maria»). Desligada, o servidor recusa com uma frase clara a entrada que diz vir por ponte.
**Dono de:** usar a ponte (a `FonteDeRelays` da ponte, `seele_core::repasse_de_amigo`) também na entrada num servidor quando o direto, a Cloudflare e o relay de quem hospeda não abriram; um campo **versionado** no `Hello` (ou onde o protocolo de controle melhor couber) que diz «entro pela ponte de <nome>» (`seele-proto`, com pares antigos ignorando e servidores antigos aceitando como hoje); no `seele-server`, a opção guardada no banco do servidor (migração nova, com o teste de rebobinar a migração atualizado como os outros), a recusa quando desligada (motivo nomeado, frase no cliente) e a marca na entrada da lista de pessoas (campo versionado); no app, a opção nas configurações da hospedagem e a marca na lista de pessoas (frases em bloco próprio). Registre no ADR 0074 (tire o item de «O que ficou de fora»).
**Teste:** de ponta a ponta: entrar num servidor pela ponte de um amigo com o direto bloqueado e a opção ligada, e a marca chega à lista de quem já está dentro; com a opção desligada, a recusa nomeada; um cliente antigo e um servidor antigo continuam se falando; bancada da tela (a opção e a marca).

### B — As portas do repasse no roteador · ramo `feat/ac-portas-do-repasse`
**Hoje:** o repasse do amigo só serve com IPv6 global ou IP próprio; «porta aberta no roteador» não conta, porque as portas do TURN embutido não são mapeadas.
**Dono de:** uma faixa de portas fixa e pequena para o repasse (`seele_repasse::Config::portas`, a porta de escuta incluída), o mapeamento por UPnP/PCP dessa faixa quando a ponte está ligada e alguém pede (reusando `crates/seele-server/src/alcance/porta.rs`/`pcp.rs`, ou expondo deles o que for preciso), a liberação ao descer o repasse, e a política da ponte (`seele_core::repasse_de_amigo`, `PoliticaDoRepasse` e o «IP de fora» do app) passando a contar «porta mapeada no roteador» como caminho alcançável, com o endereço público que o mapeamento deu como `ip_anunciado`. Registre no ADR 0074.
**Teste:** com um roteador UPnP/PCP de teste (os testes de `alcance/porta.rs`/`pcp.rs` já têm um): a ponte ligada mapeia a faixa e serve; o mapeamento recusado deixa a ponte dizer «agora não» como hoje; descer o repasse libera o mapeamento.

### C — «Pela ponte de Maria» e «pelo seu relay» na tela da ligação · ramo `feat/ac-caminho-na-tela`
**Hoje:** o registro de chamada sabe se a ligação foi por relay da Cloudflare ou pela ponte de quem (`AmostraDaVoz.ponte`, `ParDaVoz.relay`), mas a tela da ligação não diz.
**Dono de:** levar o caminho até a tela (o snapshot da sessão no `seele-ffi`, se ainda não tiver: atualize o `CAMPOS_DO_SNAPSHOT` de `apps/seele-app/tests/frontend.rs` com o comentário, como da última vez) e mostrar, discreto, no estado da ligação: «pelo seu relay», «pelo relay de <quem hospeda>», «pela ponte de <Maria>» — nada quando é direto. Frases em `frases.js` em bloco próprio; `apps/seele-app/ui/tela-chamada.js`/`.css`. Só o app (a página não usa relay nesta entrega).
**Teste:** unidade do campo novo e bancada Playwright da tela da ligação com cada caso.

**Conflitos:** A e C tocam a interface do app (A: hospedagem e lista de pessoas; C: tela da ligação) e `frases.js`: blocos próprios, sem reordenar. A e B tocam `seele_core::repasse_de_amigo`: A acrescenta o uso na entrada num servidor; B mexe na política — acrescentem, não reescrevam.
