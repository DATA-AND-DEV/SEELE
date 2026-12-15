//! Enforces the dependency rule from `specs/01-arquitetura.md`.
//!
//! > `proto` depends on nobody. `audio` depends only on `proto`. `core` depends
//! > on `proto` and `audio`. Everything else depends on `core`. Never the
//! > inverse.
//!
//! `specs/01-arquitetura.md` also calls the core/shell boundary "the most
//! important contract in the project — if it leaks, the project becomes three
//! applications". A contract checked only by review is a contract that erodes,
//! so this turns it into a red build.
//!
//! # Why this check is not redundant with Cargo
//!
//! Cargo already rejects an inverted *normal* dependency, because among the
//! existing crates every inversion forms a cycle. This check earns its keep on
//! the two classes Cargo does not catch:
//!
//! - **Dev-dependencies.** Cargo tolerates cycles through them, so
//!   `proto` dev-depending on `audio` compiles fine and silently inverts the
//!   graph.
//! - **Sideways edges.** `seele-tui` depending directly on `seele-proto` is not a
//!   cycle, so Cargo is happy — but it is exactly how protocol knowledge leaks
//!   into a shell.
//!
//! # Deliberate divergence from the literal text of specs/01-arquitetura.md
//!
//! The spec says "everything else depends on `core`". Taken literally that is
//! wrong in two places, and this table encodes the stricter reading instead.
//! See `docs/adr/0002-regra-de-dependencia.md`.
//!
//! - `seele-server` must **not** depend on `seele-core`, which is the headless
//!   *client*, nor on `seele-audio`. The server is an SFU: `specs/04` states it
//!   "never decodes Opus". Linking the audio crate would drag `cpal` and
//!   `libopus` into a daemon that is supposed to fit in 1 vCPU / 512 MB.
//! - Shells depend on `seele-core` **only**, not additionally on `proto` and
//!   `audio`. A shell that can name an `ssrc` already has logic in it.

use std::process::ExitCode;

use cargo_metadata::{DependencyKind, MetadataCommand};

/// The allow-list. See the module docs for where it tightens the spec.
///
/// A workspace crate absent from this table is a hard error rather than an
/// implicit pass: adding a crate must be a deliberate act that states where the
/// new crate sits in the graph.
const RULES: &[(&str, &[&str])] = &[
    ("seele-proto", &[]),
    // O ponto de encontro do degrau 4 do ADR 0022. Uma folha, ao lado de
    // `seele-audio`: vê o formato do que passa pelo fio e mais nada.
    //
    // A aresta que importa é a que **não** existe. Este processo apresenta duas
    // máquinas e sai do caminho; se um dia ele precisar de `seele-core` ou de
    // `seele-server`, quer dizer que deixou de ser uma apresentação e virou
    // parte da conversa — que é o degrau 5, e o ADR 0022 o deixou de fora por
    // decisão. A tabela é onde essa mudança teria de ser argumentada.
    ("seele-encontro", &["seele-proto"]),
    ("seele-audio", &["seele-proto", "seele-voz"]),
    // Compartilhamento de tela: captura e codec, ao lado de `seele-audio` e com
    // exatamente a mesma vizinhança. Não é um degrau novo no grafo, é a segunda
    // folha de mídia.
    //
    // **A aresta que não existe é a que importa.** Este crate faz `dlopen` do
    // módulo do Cisco e codifica H.264; se um dia ele precisar de `seele-core`,
    // quer dizer que a decisão de o que transmitir e de quando parar migrou para
    // dentro do codec — e o §3.2 da spec de compartilhamento de tela põe essa
    // decisão do outro lado, pendurada no sinal da voz que `seele-core` já
    // calcula. A tabela é onde essa mudança teria de ser argumentada.
    ("seele-video", &["seele-proto"]),
    // A sessão como o servidor a conta (Tarefa 2.2 da F4): o `Room`, a porta do
    // assento e o `SessionInfo`, que saíram do `seele-core` para o navegador
    // montar o mesmo retrato que o desktop. Só o protocolo: o `cargo xtask web`
    // o compila para o `wasm32-unknown-unknown` a cada vez, e é ali que uma
    // aresta nova daqui teria de compilar.
    ("seele-sessao", &["seele-proto"]),
    // O caminho da voz que não toca em nada (Tarefa 3.3 da F4): o portão, o
    // buffer de jitter, o mixer e o simulador de rede, que saíram do
    // `seele-audio` para o navegador tocar a mesma voz. Sem dependência
    // nenhuma: o `cargo xtask web` o compila para o `wasm32-unknown-unknown`.
    ("seele-voz", &[]),
    // O transporte da 0.17 (contrato da fase 2, D1): WebRTC sobre um socket UDP,
    // comum a quem liga e a quem hospeda. **Emenda o ADR 0002**, que separava o
    // transporte do `seele-core` e do `seele-server` porque os dois montavam o
    // QUIC de jeitos diferentes; com o WebRTC, os dois lados são a mesma `Ponta`.
    //
    // A aresta que não existe é a que importa: o enlace não conhece sessão, sala
    // nem pessoa. Ele vê o formato do fio (`seele-proto`: as constantes de tempo,
    // os labels e a impressão) e mais nada. Se um dia precisar do `seele-core`
    // ou do `seele-server`, a regra de quem conhece quem quebrou por baixo.
    ("seele-enlace", &["seele-proto"]),
    // O repasse (ADR 0072): o servidor TURN que o app de um amigo embute para
    // servir de ponte. Folha, sem crate nenhum da casa: fala o TURN do RFC
    // 8656, que é público, e não o fio do SEELE. Quem o embute é que sabe de
    // amigos, de ligação e de teto escolhido. **Uma aresta só, e só com a
    // feature `servico`** (desenho de 03/12/2026, pedaço D): o binário
    // `seele-repasse-servico`, o retransmissor Premium que roda na frota do
    // SEELE, confere a `CredencialPremium` do `seele-proto`. O repasse que a
    // ponte embute (sem a feature) continua sem crate nenhum da casa.
    ("seele-repasse", &["seele-proto"]),
    // A frota do SEELE (desenho de 03/12/2026, pedaço C): o controlador e o
    // agente dos hosts, que rodam nas VPS do SEELE ao lado do serviço de
    // contas. Conferem a `CredencialPremium` e o nome do `seele-proto`, e mais
    // nada da casa: falam com o serviço de contas e com o `seeled` por HTTP e
    // systemd, nunca por crate.
    ("seele-frota", &["seele-proto"]),
    // A nuvem de voz e tela de quem hospeda (desenho «a voz e a tela pela
    // nuvem»): o cliente da API do SFU da Cloudflare, a credencial e a regra
    // pura do uso. Folha, como o `seele-repasse`: fala a API pública da
    // Cloudflare, e não o fio do SEELE. Existe à parte porque **dois** lados a
    // usam e um não pode ver o outro: o app (pelo `seele-core`) e o `seeled`
    // (`--nuvem <arquivo>`), que pelo ADR 0002 não vê o `seele-core`.
    ("seele-nuvem", &[]),
    (
        "seele-core",
        &[
            "seele-proto",
            "seele-sessao",
            "seele-audio",
            "seele-video",
            "seele-enlace",
            // A conta (C3): o cliente HTTP do serviço de contas mora no núcleo,
            // e a cripto pura dele é o `seele-conta`.
            "seele-conta",
            // A ponte de um amigo sobe o TURN embutido (desenho de alcance,
            // §3). O `seele-repasse` é folha: não vê nada da casa.
            "seele-repasse",
            // A nuvem de quem hospeda: o núcleo guarda o teto único do relay e
            // do SFU com a regra do `seele-nuvem`, que é folha.
            "seele-nuvem",
        ],
    ),
    // O cliente do celular, a parte em `wasm` (ADR 0057): o codec do protocolo
    // atrás de uma fronteira de JSON, e nada que faça E/S. As peças sem E/S que
    // um dia saírem do `seele-core` entram aqui por nome, cada uma argumentada.
    //
    // A conta na página (C4): entrar, abrir o cofre e as listas cifradas pelo
    // mesmo `seele-conta` do app, para a página chegar às mesmas chaves. Ele
    // também é sem E/S e compila para o `wasm32-unknown-unknown`.
    (
        "seele-web",
        &["seele-proto", "seele-voz", "seele-sessao", "seele-conta"],
    ),
    // A cifra do grupo no worker da página (N7, ADR 0075): o terceiro `.wasm`,
    // só com o AES-GCM de `seele_proto::cifra_de_midia`, para o `seele_web.wasm`
    // não o levar (o teto dele). Vê o protocolo e, desde o servidor cego (ADR
    // 0076), o `seele-sessao` com a feature `cego`: o chaveiro do app, o mesmo
    // na página, que também não cabe no teto do `seele_web.wasm`.
    ("seele-web-cifra", &["seele-proto", "seele-sessao"]),
    // A conta do lado do cliente (desenho da conta, C2): a frase, a senha, o
    // cofre e as listas cifradas, sem E/S, para o app e para o `wasm` da
    // página. Folha: não conhece o protocolo nem a sessão; quem a usa (o app,
    // a página) é quem fala com o serviço de contas.
    ("seele-conta", &[]),
    // O serviço de contas (desenho da conta, C1): roda na VPS, atrás do proxy
    // TLS. Guarda blocos cifrados e confere assinaturas Ed25519, sem conhecer o
    // protocolo do SEELE. Vê o `seele-proto` só pela credencial Premium e pelo
    // nome de servidor assinado (desenho de hospedagem, nomes e Premium,
    // pedaço B): a forma mora num lugar só, lido também pela frota, pelo
    // repasse e pelo app. O `seele-proto` não depende de ninguém.
    ("seele-contas", &["seele-proto"]),
    // A volta de um MOD da janela: o QuickJS do cliente, sem thread e sem E/S.
    // Folha: não conhece o protocolo nem o manifesto, e as capacidades de uma
    // API entram como lista. O desktop e o celular a embrulham, cada um com a
    // sua espera, e nenhum dos dois reimplementa nada dela.
    ("seele-motor", &[]),
    // O motor de MODs do celular (ADR 0057, D-web-1): o `seele-motor` em
    // `wasm32-wasip1`, num Worker separado do protocolo. Só a fronteira.
    ("seele-motor-web", &["seele-motor"]),
    // The daemon speaks the wire format and nothing else — e, na 0.17, o fala
    // pelo mesmo transporte de quem liga.
    //
    // E a nuvem de quem hospeda (`seele-nuvem`, folha): o servidor fala com a
    // API do SFU da Cloudflare em nome dos membros, com a credencial lida de
    // arquivo. É a API pública da Cloudflare, não o cliente do SEELE.
    //
    // E o `seele-sessao`, só pela redução de imagem (`reducao`): a aparência
    // que o dono manda pelo painel à caixa `ordens-do-dono/` da frota vira
    // ícone, ícone animado e banner pela mesma escada do app (2.0.5). O
    // `seele-sessao` depende só do `seele-proto`, então o servidor continua
    // sem ver o cliente (`seele-core`) nem a mídia.
    (
        "seele-server",
        &["seele-proto", "seele-enlace", "seele-nuvem", "seele-sessao"],
    ),
    // Shells translate events into pixels and input into commands. Nothing more.
    //
    // A exceção do `seele-server` é nomeada e tem **dois** motivos, e os dois
    // dizem a mesma coisa: este binário contém os dois papéis.
    //
    // 1. `--hospedar` sobe um servidor no próprio processo, para que quem hospeda
    //    entre amigos não precise saber o que é um daemon.
    // 2. `--rede` (`crates/seele-tui/src/rede.rs`) diagnostica o alcance **de
    //    quem hospeda**: enumera as interfaces por `alcance::interfaces`, abre o
    //    socket por `alcance::abrir_escuta`, e fala `SEELE-ENC/1` com pontos de
    //    encontro pela lista de reexportações de `seele_server::encontro`.
    //
    // Nenhum dos dois inverte a regra: o servidor não passa a conhecer o
    // cliente. É uma aresta lateral no topo do grafo.
    //
    // **Cuidado com o que esta checagem não vê.** Ela lê o grafo do Cargo, e uma
    // reexportação não é uma aresta do Cargo: `seele-server` reexportando um
    // pedaço de `seele-proto` passa por aqui em silêncio, e é assim que
    // `seele-tui` alcança o formato do fio do ponto de encontro sem declarar
    // dependência nenhuma. A guarda daquilo é a lista explícita em
    // `crates/seele-server/src/lib.rs` e a revisão dela — não este arquivo.
    ("seele-tui", &["seele-core", "seele-server"]),
    ("seele-ffi", &["seele-core"]),
    // The one deliberate exception, and it has a name so it cannot spread.
    // An end-to-end protocol test needs a server and a client at once, and the
    // rule above forbids either depending on the other. This crate ships
    // nothing: every dependency is a dev-dependency and its library is empty.
    (
        "seele-conformance",
        // The crate that proves the others meet the acceptance criteria is the
        // one place allowed to see all of them, both shells included.
        &[
            "seele-proto",
            "seele-audio",
            "seele-core",
            "seele-server",
            "seele-tui",
            "seele-ffi",
            // **O navegador, pelo mesmo argumento das duas cascas** (Tarefa 2.2
            // da F4, fase 2): o retrato dele e o do desktop só se comparam com
            // os dois produtores ao mesmo tempo, e as mesmas mensagens.
            "seele-web",
            // **O ponto de encontro, e é o mesmo argumento das duas cascas.**
            //
            // O quarto do ADR 0022 (emenda de 03/09/2026) só se prova com as
            // três peças ao mesmo tempo: um anfitrião registrando, um cliente
            // perguntando, e o serviço de verdade no meio. Sem esta linha o
            // teste teria de encenar o serviço — e um teste que encena a peça
            // que está sendo medida não mede nada.
            //
            // Não inverte a regra: `seele-encontro` é folha, vê `seele-proto` e
            // mais nada, e ninguém depende dele. É a mesma aresta lateral no
            // topo do grafo que `seele-server` já é aqui dentro.
            "seele-encontro",
            // O transporte, pelo mesmo motivo: um teste de ponta a ponta monta
            // as duas `Ponta`s, e o fuzz do envelope lê o montador dele.
            "seele-enlace",
            // A tela (só como dev-dependency no `Cargo.toml`): o helper `tela_e_voz_sinteticas`
            // gera H.264 válido pelo codificador do produto, e um teste que
            // inventasse os bytes à mão mediria o decodificador contra o que o
            // próprio teste acha que é H.264.
            "seele-video",
        ],
    ),
    // The desktop shell. Sees `seele-ffi`, which sees `seele-core`. Reaching past
    // it would put protocol knowledge in a Tauri command — specs/06-clientes-gui.md.
    // Mesma exceção, mesmo motivo: o botão **Hospedar**. Ver `seele-tui`.
    // A casca vê o lançador, e a aresta é segura na direção que importa: o
    // lançador não depende de nada (regra abaixo), então ele continua não sendo
    // construído junto de nenhuma versão do produto — que é a propriedade
    // inteira da regra dele. O contrário — o lançador vendo a casca — é o que
    // trancaria alguém fora de uma versão que já funcionava.
    // E a casca vê o motor de MODs, que é folha: o executor da janela é do
    // cliente, roda o código de um MOD e não conhece o protocolo. Ele saiu do
    // `executor.rs` para o celular rodar a mesma volta.
    (
        "seele-app",
        &["seele-ffi", "seele-server", "seele-lancador", "seele-motor"],
    ),
    // O celular compila o mesmo src/main.rs do desktop. A única aresta a
    // mais é a ponte para iOS e Android, que não conhece o resto do produto.
    (
        "seele-celular",
        &[
            "seele-ffi",
            "seele-server",
            "seele-lancador",
            "seele-motor",
            "tauri-plugin-seele-celular",
        ],
    ),
    ("tauri-plugin-seele-celular", &[]),
    // Tooling. Must not depend on the product, or `cargo xtask` would need the
    // product to compile before it could check the product.
    ("xtask", &[]),
    // O núcleo do launcher, pela mesma razão do instalador e com uma a mais
    // que é própria dele — ADR 0045. Este crate escolhe *qual* versão do
    // produto roda; se ele dependesse do produto, a peça que decide entre a
    // 0.10.4 e a 0.10.5 seria construída junto de uma delas, e uma mudança no
    // produto poderia trancar alguém fora de uma versão que já estava
    // instalada e funcionando.
    ("seele-lancador", &[]),
    // O instalador, pela mesma razão e com a mesma força — ADR 0043. Se ele
    // dependesse do `seele-core`, construir o instalador exigiria construir o
    // produto, e uma mudança no produto poderia quebrar a instalação de todo
    // mundo por um caminho que ninguém liga aos dois.
    ("seele-instalador", &[]),
];

/// Exceções NOMINAIS, válidas só para dev-dependencies: `(crate, dependências)`.
///
/// ADR 0065. Os testes do `seele-app` que chamam os comandos de verdade só
/// existem dentro do crate binário (`src/`), então precisam ver estes crates
/// como dev-dependency. Dev-dependencies não chegam ao produto (resolver 2); a
/// lista de produção do `seele-app` em `RULES` não muda, e a dependência normal
/// ou de build nestes crates continua reprovada.
const DEV_EXCEPTIONS: &[(&str, &[&str])] = &[
    (
        "seele-app",
        &["seele-audio", "seele-core", "seele-proto", "seele-encontro"],
    ),
    // O serviço de contas prova, num teste, que bate byte a byte com a cripto
    // do cliente que fala com ele (o contrato da API). O binário não a conhece.
    ("seele-contas", &["seele-conta"]),
    // O cliente da conta (C3) fala com o serviço de verdade nos testes dele.
    ("seele-core", &["seele-contas"]),
    // O cliente TURN do enlace prova, num teste, que fala o mesmo TURN que o
    // repasse que a ponte de um amigo embute. O produto do enlace não o conhece.
    // E os testes dele dependem dele mesmo com a feature `turn-de-teste` (o
    // servidor TURN e o NAT de mentira), que um `compile_error!` mantém fora de
    // um build otimizado.
    ("seele-enlace", &["seele-repasse", "seele-enlace"]),
    // Os testes do retransmissor Premium e da frota dependem deles mesmos com
    // as features de teste (`servico`, `de-mentira`: a Vultr e as contas de
    // mentira), que o produto não liga.
    ("seele-repasse", &["seele-repasse"]),
    ("seele-frota", &["seele-frota"]),
];

const DEV_KIND: &str = "dev-dependency";

/// A aresta `kind` de `name` para `dependency` é uma exceção nominal?
fn is_dev_exception(name: &str, dependency: &str, kind: &str) -> bool {
    kind == DEV_KIND
        && DEV_EXCEPTIONS
            .iter()
            .any(|(crate_name, deps)| *crate_name == name && deps.contains(&dependency))
}

/// One offending edge in the workspace graph.
#[derive(Debug, PartialEq, Eq)]
struct Violation {
    message: String,
}

/// Is this a crate the architecture rule governs?
fn is_workspace_crate(name: &str) -> bool {
    RULES.iter().any(|(crate_name, _)| *crate_name == name)
}

/// Pure rule evaluation for a single crate, kept free of `cargo_metadata` so it
/// can be tested without a workspace on disk.
fn evaluate(name: &str, edges: &[(String, &'static str)]) -> Vec<Violation> {
    let Some((_, allowed)) = RULES.iter().find(|(crate_name, _)| *crate_name == name) else {
        return vec![Violation {
            message: format!(
                "crate `{name}` is a workspace member but has no entry in RULES.\n    \
                 Add it to xtask/src/check_deps.rs and state which crates it may depend on."
            ),
        }];
    };

    edges
        .iter()
        .filter(|(dependency, _)| is_workspace_crate(dependency))
        .filter(|(dependency, _)| !allowed.contains(&dependency.as_str()))
        .filter(|(dependency, kind)| !is_dev_exception(name, dependency, kind))
        .map(|(dependency, kind)| Violation {
            message: format!(
                "`{name}` declares a {kind} on `{dependency}`, which the dependency \
                 rule forbids.\n    \
                 Allowed for `{name}`: {}.\n    \
                 specs/01-arquitetura.md: proto → audio → core → shells, never the inverse.",
                if allowed.is_empty() {
                    "nothing in the workspace".to_owned()
                } else {
                    allowed.join(", ")
                }
            ),
        })
        .collect()
}

fn describe(kind: DependencyKind) -> &'static str {
    match kind {
        DependencyKind::Development => "dev-dependency",
        DependencyKind::Build => "build-dependency",
        _ => "dependency",
    }
}

pub(crate) fn run() -> ExitCode {
    let metadata = match MetadataCommand::new().no_deps().exec() {
        Ok(metadata) => metadata,
        Err(error) => {
            eprintln!("xtask check-deps: could not read cargo metadata: {error}");
            return ExitCode::FAILURE;
        }
    };

    let mut violations: Vec<Violation> = Vec::new();
    let mut checked = 0_usize;

    for package in metadata.workspace_packages() {
        let name = package.name.to_string();
        let edges: Vec<(String, &'static str)> = package
            .dependencies
            .iter()
            .map(|dependency| (dependency.name.to_string(), describe(dependency.kind)))
            .collect();

        violations.extend(evaluate(&name, &edges));
        checked += 1;
    }

    if violations.is_empty() {
        println!("check-deps: dependency rule holds across {checked} workspace crates.");
        return ExitCode::SUCCESS;
    }

    eprintln!("check-deps: dependency rule violated.\n");
    for violation in &violations {
        eprintln!("  - {}", violation.message);
    }
    eprintln!();
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(name: &str) -> (String, &'static str) {
        (name.to_owned(), "dependency")
    }

    fn dev_edge(name: &str) -> (String, &'static str) {
        (name.to_owned(), "dev-dependency")
    }

    #[test]
    fn allowed_edges_pass() {
        assert!(evaluate("seele-audio", &[edge("seele-proto")]).is_empty());
        assert!(evaluate("seele-core", &[edge("seele-proto"), edge("seele-audio")]).is_empty());
        assert!(evaluate("seele-tui", &[edge("seele-core")]).is_empty());
    }

    /// O cliente do celular roda em `wasm` e só move bytes do protocolo
    /// (ADR 0057). Uma aresta para `seele-core` traria `quinn` e `cpal` para um
    /// alvo que não tem socket nem placa de som, e a lógica de sessão do
    /// desktop junto.
    #[test]
    fn o_cliente_web_depende_so_do_protocolo() {
        assert!(evaluate("seele-web", &[edge("seele-proto")]).is_empty());
        // E das peças sem E/S que saíram do desktop para ele: a voz (3.3).
        assert!(evaluate("seele-web", &[edge("seele-voz")]).is_empty());
        assert_eq!(evaluate("seele-web", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-web", &[edge("seele-audio")]).len(), 1);
        assert_eq!(evaluate("seele-web", &[edge("seele-server")]).len(), 1);
    }

    /// O motor de MODs do celular vê só a volta, o `seele-motor`. Uma aresta
    /// para o `seele-web` misturaria o código do MOD com o do protocolo no
    /// mesmo `.wasm`, que é o que a forma AB separa.
    #[test]
    fn o_motor_do_celular_so_ve_a_volta() {
        assert!(evaluate("seele-motor-web", &[edge("seele-motor")]).is_empty());
        assert_eq!(evaluate("seele-motor-web", &[edge("seele-web")]).len(), 1);
        assert_eq!(evaluate("seele-motor-web", &[edge("seele-proto")]).len(), 1);
    }

    /// A sessão vê o protocolo e mais nada: é o que deixa o navegador
    /// compilá-la. Uma aresta para o `seele-core` traria o quinn e o OpenH264
    /// junto, e o `seele-core` é quem depende dela, e não o contrário.
    #[test]
    fn a_sessao_so_ve_o_protocolo() {
        assert!(evaluate("seele-sessao", &[edge("seele-proto")]).is_empty());
        assert_eq!(evaluate("seele-sessao", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-sessao", &[edge("seele-audio")]).len(), 1);
        assert!(evaluate("seele-core", &[edge("seele-sessao")]).is_empty());
    }

    /// O caminho da voz é uma folha: o navegador o compila, e uma aresta para
    /// o `seele-audio` traria o cpal e a libopus junto. O `seele-audio` é quem
    /// depende dele, e não o contrário.
    #[test]
    fn o_caminho_da_voz_nao_depende_de_ninguem() {
        assert!(evaluate("seele-voz", &[]).is_empty());
        assert_eq!(evaluate("seele-voz", &[edge("seele-audio")]).len(), 1);
        assert_eq!(evaluate("seele-voz", &[edge("seele-proto")]).len(), 1);
        assert!(evaluate("seele-audio", &[edge("seele-voz")]).is_empty());
    }

    /// A volta é uma folha: o QuickJS e mais nada. Ela não conhece o manifesto
    /// nem o protocolo, e as capacidades de uma API entram como lista; uma
    /// aresta para o `seele-proto` puxaria o protocolo para dentro do `.wasm`
    /// do motor do celular.
    #[test]
    fn a_volta_dos_mods_nao_depende_de_ninguem_do_workspace() {
        assert!(evaluate("seele-motor", &[]).is_empty());
        assert_eq!(evaluate("seele-motor", &[edge("seele-proto")]).len(), 1);
        assert_eq!(evaluate("seele-motor", &[edge("seele-core")]).len(), 1);
    }

    #[test]
    fn third_party_edges_are_ignored() {
        assert!(evaluate("seele-proto", &[edge("serde"), edge("postcard")]).is_empty());
    }

    #[test]
    fn inverted_edge_is_rejected() {
        assert_eq!(evaluate("seele-proto", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-audio", &[edge("seele-core")]).len(), 1);
    }

    #[test]
    fn inverted_dev_dependency_is_rejected() {
        // Cargo tolerates cycles through dev-dependencies; this is the class of
        // violation that only this check can catch.
        assert_eq!(evaluate("seele-proto", &[dev_edge("seele-audio")]).len(), 1);
    }

    #[test]
    fn shell_reaching_past_core_is_rejected() {
        // Not a cycle, so Cargo is perfectly happy — and this is exactly how
        // protocol knowledge leaks into a shell.
        assert_eq!(evaluate("seele-tui", &[edge("seele-proto")]).len(), 1);
        assert_eq!(evaluate("seele-ffi", &[edge("seele-audio")]).len(), 1);
    }

    #[test]
    fn server_must_not_link_the_client_or_the_audio_stack() {
        assert_eq!(evaluate("seele-server", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-server", &[edge("seele-audio")]).len(), 1);
        assert!(evaluate("seele-server", &[edge("seele-proto")]).is_empty());
    }

    #[test]
    fn o_enlace_e_comum_aos_dois_lados_e_nao_ve_nenhum() {
        // Contrato da 0.17, D1: o transporte é um só, e os dois lados o veem.
        assert!(evaluate("seele-server", &[edge("seele-enlace")]).is_empty());
        assert!(evaluate("seele-core", &[edge("seele-enlace")]).is_empty());
        // A redução de imagem do app (2.0.5, a aparência pelo painel): o
        // servidor vê o `seele-sessao`, e o `seele-sessao` não vê o servidor.
        assert!(evaluate("seele-server", &[edge("seele-sessao")]).is_empty());
        assert_eq!(evaluate("seele-sessao", &[edge("seele-server")]).len(), 1);
        assert!(evaluate("seele-enlace", &[edge("seele-proto")]).is_empty());
        // E ele não vê sessão nem servidor: é folha acima do protocolo.
        assert_eq!(evaluate("seele-enlace", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-enlace", &[edge("seele-server")]).len(), 1);
        assert_eq!(evaluate("seele-enlace", &[edge("seele-sessao")]).len(), 1);
    }

    #[test]
    fn the_conformance_crate_may_see_both_ends() {
        // The documented exception. It exists so an end-to-end test has a home
        // that is not a hole in the rule.
        assert!(evaluate(
            "seele-conformance",
            &[
                edge("seele-server"),
                edge("seele-core"),
                edge("seele-proto"),
                // E o ponto de encontro: o quarto do ADR 0022 só se prova com o
                // serviço de verdade no meio das duas pontas.
                edge("seele-encontro"),
            ]
        )
        .is_empty());
    }

    #[test]
    fn the_exception_does_not_leak_to_anybody_else() {
        // If a second crate ever needs both ends, that is a design change to
        // argue about, not a table entry to copy.
        assert_eq!(evaluate("seele-server", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-core", &[edge("seele-server")]).len(), 1);
    }

    /// ADR 0065: os testes do app que chamam os comandos de verdade só existem
    /// dentro do crate binário. A exceção é nominal e só de dev-dependency.
    #[test]
    fn o_app_ve_quatro_crates_so_como_dev_dependency() {
        for dependency in ["seele-audio", "seele-core", "seele-proto", "seele-encontro"] {
            assert!(
                evaluate("seele-app", &[dev_edge(dependency)]).is_empty(),
                "dev-dependency do app em {dependency}"
            );
            // A de produção continua reprovada.
            assert_eq!(
                evaluate("seele-app", &[edge(dependency)]).len(),
                1,
                "dependência normal do app em {dependency}"
            );
            // E a de build também.
            assert_eq!(
                evaluate("seele-app", &[(dependency.to_owned(), "build-dependency")]).len(),
                1,
                "build-dependency do app em {dependency}"
            );
        }
        // A lista de produção não mudou.
        for dependency in ["seele-ffi", "seele-server", "seele-lancador", "seele-motor"] {
            assert!(evaluate("seele-app", &[edge(dependency)]).is_empty());
        }
    }

    #[test]
    fn a_excecao_do_app_nao_cobre_outras_dev_dependencies_nem_outros_pacotes() {
        // Outro crate do workspace, fora da lista, como dev-dependency do app.
        assert_eq!(evaluate("seele-app", &[dev_edge("seele-video")]).len(), 1);
        assert_eq!(evaluate("seele-app", &[dev_edge("seele-enlace")]).len(), 1);
        // A exceção é do app: nenhum outro pacote a herda.
        for name in ["seele-lancador", "seele-instalador", "xtask"] {
            for dependency in ["seele-audio", "seele-core", "seele-proto", "seele-encontro"] {
                assert_eq!(
                    evaluate(name, &[dev_edge(dependency)]).len(),
                    1,
                    "{name} dev-dep {dependency}"
                );
            }
        }
        for dependency in ["seele-audio", "seele-core", "seele-encontro"] {
            assert_eq!(evaluate("seele-server", &[dev_edge(dependency)]).len(), 1);
        }
    }

    #[test]
    fn a_tela_so_aparece_na_conformidade_como_exceção_documentada() {
        assert!(evaluate("seele-conformance", &[dev_edge("seele-video")]).is_empty());
        assert_eq!(evaluate("seele-app", &[edge("seele-video")]).len(), 1);
    }

    #[test]
    fn the_meeting_point_sees_the_wire_format_and_nothing_else() {
        // ADR 0022, degrau 4: o ponto de encontro participa da apresentação e
        // não da conversa. Uma aresta daqui para o servidor ou para o cliente
        // seria a assinatura de que ele passou a participar da conversa.
        assert!(evaluate("seele-encontro", &[edge("seele-proto")]).is_empty());
        assert_eq!(evaluate("seele-encontro", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-encontro", &[edge("seele-server")]).len(), 1);
    }

    #[test]
    fn the_screen_crate_is_a_leaf_next_to_audio() {
        // Mesma vizinhança de `seele-audio`, e pelo mesmo motivo: mídia vê o
        // formato do fio e mais nada. Uma aresta daqui para `seele-core` seria a
        // assinatura de que a decisão de quando o vídeo cede migrou para dentro
        // do codec, e o §3.2 da spec a põe do outro lado.
        assert!(evaluate("seele-video", &[edge("seele-proto")]).is_empty());
        assert_eq!(evaluate("seele-video", &[edge("seele-core")]).len(), 1);
        assert_eq!(evaluate("seele-video", &[edge("seele-audio")]).len(), 1);
        // E o servidor continua sem enxergá-lo: `specs/04` diz que ele nunca
        // decodifica Opus, e o §5 da spec de tela diz que ele nunca encaminha
        // vídeo. Ligar este crate a um daemon de 1 vCPU seria as duas frases
        // deixando de valer de uma vez.
        assert_eq!(evaluate("seele-server", &[edge("seele-video")]).len(), 1);
    }

    #[test]
    fn o_celular_so_acrescenta_a_ponte_nativa_e_ela_e_folha() {
        let ponte = "tauri-plugin-seele-celular";
        for &(nome, _) in RULES {
            let desktop = evaluate("seele-app", &[edge(nome)]).is_empty();
            assert_eq!(
                evaluate("seele-celular", &[edge(nome)]).is_empty(),
                desktop || nome == ponte,
                "dependência do celular em {nome}"
            );
            assert_eq!(evaluate(ponte, &[edge(nome)]).len(), 1, "ponte viu {nome}");
        }
        assert_eq!(evaluate("seele-app", &[edge(ponte)]).len(), 1);
        assert_eq!(
            evaluate("seele-celular", &[dev_edge("seele-core")]).len(),
            1
        );
    }

    #[test]
    fn unknown_workspace_crate_is_rejected() {
        assert_eq!(evaluate("seele-something-new", &[]).len(), 1);
    }
}
