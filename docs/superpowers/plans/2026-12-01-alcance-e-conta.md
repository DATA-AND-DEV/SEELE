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
