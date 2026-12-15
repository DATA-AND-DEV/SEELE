//! O pacote do web app (Tarefa 3.6 da F4): o que vai para a origem
//! (a `ORIGEM_DO_NAVEGADOR`, D-web-2), montado e conferido.
//!
//!     cargo xtask pacote-web
//!
//! Monta em `target/pacote-web/`:
//! - os arquivos de `apps/seele-app/ui/`;
//! - o `seele_web.wasm` **sem a `prova`**, compilado num `target/` próprio
//!   (`target/pacote-web-build/`), para não trocar o que o `xtask web` e as
//!   bancadas usam, que é o com a `prova`;
//! - o `seele_web_conta.wasm`, o mesmo crate com a feature `conta` (C4), que a
//!   página só baixa quando a pessoa entra na conta;
//! - o `seele_web_cifra.wasm` (N7, ADR 0075), a cifra do grupo do worker da
//!   nuvem, num crate próprio (`seele-web-cifra`), que a página só baixa
//!   quando a nuvem liga;
//! - o `seele_web_cego.wasm` (ADR 0076), o mesmo crate com a feature `cego`: o
//!   chaveiro do servidor cego, que a página só baixa ao entrar num servidor;
//! - o `seele_motor_web.wasm`, com o wasi-sdk já conferido. Este passo **nunca
//!   baixa** o SDK ([`crate::wasi_sdk::caminho_sem_baixar`]);
//! - o `_headers` e o `404.html` de `apps/seele-app/web/` ([`DA_ORIGEM`]).
//! - no `index.html` da cópia, o serviço de contas da página ([`META_DO_SERVICO`]).
//!
//! E confere ([`conferir`]) antes de dizer que ele sai:
//! 1. **os tokens da cópia são os congelados** (`design/seele-tokens.css`). O
//!    guarda `the_served_tokens_are_the_frozen_tokens` lê a `ui/`, e não a
//!    cópia;
//! 2. **a CSP do `_headers`**, que existe para a página, e nenhuma com
//!    `'unsafe-inline'` nem `'unsafe-eval'`;
//! 3. **nenhum HTML com `<script src="http`** (nem `//`): nenhum script de
//!    terceiro;
//! 4. **nenhum comando da ponte em `AINDA_A_FAZER`**: um atendido sem corpo é um
//!    botão que responde «ainda não» a quem usa;
//! 5. **o `.wasm` da página sem as exportações da `prova`**, lidas do
//!    `fronteira.rs` do `seele-web`, e o motor com cara de `.wasm`;
//! 6. **o `.wasm` da página com o perfil dela** (D-web-5, [`PERFIL_DA_PAGINA`]):
//!    sem a seção `name`, e abaixo de [`TETO_DO_WASM_DA_PAGINA`]. O mesmo para
//!    o `seele_web_conta.wasm`, abaixo de [`TETO_DO_WASM_DA_CONTA`];
//! 8. **a conta só no `.wasm` dela**: o `seele_web.wasm` sem a `conta_operar`,
//!    e o `seele_web_conta.wasm` com ela;
//! 9. **a cifra só no `.wasm` dela**: o `seele_web.wasm` sem a `nuvem_cifrar`,
//!    e o `seele_web_cifra.wasm` com ela, abaixo de [`TETO_DO_WASM_DA_CIFRA`];
//! 10. **o chaveiro cego só no `.wasm` dele**: nem o `seele_web.wasm` nem o
//!     `seele_web_cifra.wasm` com a `cego_operar`, e o `seele_web_cego.wasm`
//!     com ela, abaixo de [`TETO_DO_WASM_DO_CEGO`].
//!
//! 11. **o serviço de contas**: as metas do `index.html` que este passo
//!     preenche ([`servico_da_pagina`], [`preencher_o_servico`]) cheias, e a
//!     CSP do documento deixando a página falar com o serviço.
//!
//! 7. **o `404.html`**, sem script. Com ele o Pages responde 404 a um caminho
//!    que não existe; sem ele, trata o pacote como SPA e responde 200 com o
//!    `index.html`, que por esse caminho sai sem a CSP da página.
//!
//! Sai com 1 se o pacote não sai, e diz por quê. Desde a Tarefa 2.6 a ponte
//! atende todos os comandos, e ele sai. Nada aqui publica: quem leva o pacote
//! à origem é o dono
//! (`docs/superpowers/sdd/2026-10-08-0.16/F4/origem-para-o-dono.md`).

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Só a cópia WEB recebe URLs por conteúdo. Uma página recém-carregada não
/// mistura o HTML novo com recursos ainda frescos no cache da versão anterior.
fn versionar_recursos(pasta: &Path) -> Result<String, String> {
    fn listar(pasta: &Path, prefixo: &str, arquivos: &mut Vec<String>) -> Result<(), String> {
        for entrada in std::fs::read_dir(pasta).map_err(|e| e.to_string())? {
            let entrada = entrada.map_err(|e| e.to_string())?;
            let nome = format!("{prefixo}{}", entrada.file_name().to_string_lossy());
            if entrada.path().is_dir() {
                listar(&entrada.path(), &format!("{nome}/"), arquivos)?;
            } else {
                arquivos.push(nome);
            }
        }
        Ok(())
    }
    let mut arquivos = Vec::new();
    listar(pasta, "", &mut arquivos)?;
    arquivos.sort();
    let mut hash = Sha256::new();
    for nome in &arquivos {
        let bytes = std::fs::read(pasta.join(nome)).map_err(|e| e.to_string())?;
        hash.update(nome.as_bytes());
        hash.update([0]);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let versao: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    for nome in &arquivos {
        if !["html", "js", "css"]
            .iter()
            .any(|ext| nome.ends_with(&format!(".{ext}")))
        {
            continue;
        }
        let caminho = pasta.join(nome);
        let mut texto = std::fs::read_to_string(&caminho).map_err(|e| e.to_string())?;
        // As referências do pacote são literais locais, inclusive as constantes
        // dos carregadores de WASM/iframe/worklet e os url("fontes/...").
        // Não tocamos URLs remotas, dados do usuário ou nomes sem arquivo local.
        for recurso in &arquivos {
            for aspas in ['"', '\'', '`'] {
                for prefixo in ["", "./", "/"] {
                    let antes = format!("{aspas}{prefixo}{recurso}{aspas}");
                    let depois = format!("{aspas}{prefixo}{recurso}?v={versao}{aspas}");
                    texto = texto.replace(&antes, &depois);
                }
            }
        }
        std::fs::write(caminho, texto).map_err(|e| e.to_string())?;
    }
    Ok(versao)
}

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn rodar(comando: &mut Command) -> Result<(), String> {
    let saida = comando
        .current_dir(raiz())
        .output()
        .map_err(|e| format!("não rodou: {e}"))?;
    if saida.status.success() {
        return Ok(());
    }
    let erro = String::from_utf8_lossy(&saida.stderr);
    let linhas: Vec<&str> = erro.lines().collect();
    Err(format!(
        "{}\n{}",
        saida.status,
        linhas
            .get(linhas.len().saturating_sub(25)..)
            .unwrap_or_default()
            .join("\n")
    ))
}

/// Copia `de` para `para`, com as subpastas.
fn copiar_pasta(de: &Path, para: &Path) -> Result<(), String> {
    std::fs::create_dir_all(para).map_err(|e| format!("{}: {e}", para.display()))?;
    for entrada in std::fs::read_dir(de).map_err(|e| format!("{}: {e}", de.display()))? {
        let entrada = entrada.map_err(|e| format!("{}: {e}", de.display()))?;
        let destino = para.join(entrada.file_name());
        if entrada.path().is_dir() {
            copiar_pasta(&entrada.path(), &destino)?;
        } else {
            std::fs::copy(entrada.path(), &destino)
                .map_err(|e| format!("{}: {e}", destino.display()))?;
        }
    }
    Ok(())
}

/// As exportações da `prova` do `seele-web`: as `fn` de `extern "C"` que vêm
/// depois do `#[cfg(feature = "prova")]` da fronteira. Lidas do Rust, e não
/// copiadas para cá: uma nova entra na conferência sozinha.
pub(crate) fn exportacoes_da_prova(fronteira: &str) -> Vec<String> {
    let Some(inicio) = fronteira.find("#[cfg(feature = \"prova\")]") else {
        return Vec::new();
    };
    fronteira
        .get(inicio..)
        .unwrap_or_default()
        .lines()
        .filter(|linha| linha.contains("extern \"C\" fn "))
        .filter_map(|linha| {
            let depois = linha.split("extern \"C\" fn ").nth(1)?;
            let nome: String = depois
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            (!nome.is_empty()).then_some(nome)
        })
        .collect()
}

/// O texto das constantes de uma linha (`const NOME = "texto";`) da ponte: as
/// tarefas da `AINDA_A_FAZER` são nomes delas.
fn constantes_de_texto(ponte: &str) -> std::collections::BTreeMap<String, String> {
    ponte
        .lines()
        .filter_map(|linha| {
            let resto = linha.trim().strip_prefix("const ")?;
            let (nome, valor) = resto.split_once(" = \"")?;
            let valor = valor.strip_suffix("\";")?;
            Some((nome.to_owned(), valor.to_owned()))
        })
        .collect()
}

/// Os comandos de `AINDA_A_FAZER` da ponte, com a tarefa de cada um (o texto
/// da constante, quando é uma), ou `None` se a lista não foi achada (e a
/// conferência ficou cega).
fn ainda_a_fazer(ponte: &str) -> Option<Vec<(String, String)>> {
    let constantes = constantes_de_texto(ponte);
    let inicio = ponte.find("const AINDA_A_FAZER = new Map([")?;
    let corpo = ponte.get(inicio..)?;
    let fim = corpo.find("]);")?;
    Some(
        corpo
            .get(..fim)?
            .lines()
            .filter_map(|linha| {
                let linha = linha.trim().strip_prefix("[\"")?;
                let (comando, resto) = linha.split_once('"')?;
                let tarefa = resto
                    .trim_start_matches([',', ' '])
                    .trim_end_matches([']', ',', ' ']);
                let tarefa = constantes.get(tarefa).map_or(tarefa, String::as_str);
                Some((comando.to_owned(), tarefa.to_owned()))
            })
            .collect(),
    )
}

/// O que só a origem tem, em `apps/seele-app/web/`: não é da `ui/`, que o
/// desktop também empacota.
///
/// O `404.html` está aqui pelo que a presença dele faz no Cloudflare Pages:
/// desliga o fallback de SPA. As regras do `_headers` casam com o caminho
/// **pedido**, então o `index.html` servido em `/qualquer-coisa` saía sem a
/// CSP e sem o `frame-ancestors` (medido em produção em 09/11/2026). A CSP não
/// foi para `/*` porque regras que casam se somam, e o `frame-ancestors
/// 'none'` dela quebraria o `iframe` dos executores.
const DA_ORIGEM: [&str; 2] = ["_headers", "404.html"];

/// As fontes de cada `Content-Security-Policy` do `_headers`.
fn politicas(cabecalhos: &str) -> Vec<String> {
    cabecalhos
        .lines()
        .filter_map(|linha| {
            let (nome, valor) = linha.trim().split_once(':')?;
            nome.trim()
                .eq_ignore_ascii_case("content-security-policy")
                .then(|| valor.trim().to_owned())
        })
        .collect()
}

/// **O serviço de contas da página** (C4, 2.0.2): o `index.html` da `ui/` traz
/// as duas metas vazias, porque o app do computador e as bancadas usam o mesmo
/// arquivo (o app tem a conta dele, e cada bancada põe o serviço local dela).
/// Quem as preenche é este passo, na cópia: sem elas, a aba CONTA da página
/// publicada dizia que a conta ainda não estava aqui (a origem, na 2.0.0 e
/// 2.0.1), e os nomes (`seele://serginho`) não abriam.
///
/// Os valores são as constantes oficiais do Rust, lidas do texto como as
/// exportações da `prova`, e não copiadas para cá: o endereço é o
/// `seele_core::conta::URL_PADRAO` e a chave a
/// `seele_proto::credencial_premium::CHAVE_DO_SERVICO_OFICIAL`. Uma variável
/// passa à frente de cada um, como no app (a de [`VARIAVEL_DA_CHAVE`] é a
/// mesma dele).
const META_DO_SERVICO: &str = "seele-servico-de-contas";
/// A meta da chave pública do serviço (base64url), com que a página confere
/// um nome assinado.
const META_DA_CHAVE: &str = "seele-chave-do-servico";
/// A variável que passa à frente do endereço do serviço de contas da página.
const VARIAVEL_DO_SERVICO: &str = "SEELE_SERVICO_DE_CONTAS";
/// A que passa à frente da chave: a `seele_core::conta::premium::VARIAVEL_DA_CHAVE`.
const VARIAVEL_DA_CHAVE: &str = "SEELE_CHAVE_DO_SERVICO";
/// Onde mora o endereço oficial, e a linha que o declara.
const LUGAR_DO_SERVICO: (&str, &str) = (
    "crates/seele-core/src/conta/mod.rs",
    "pub const URL_PADRAO: &str =",
);
/// Onde mora a chave oficial, e a linha que a declara.
const LUGAR_DA_CHAVE: (&str, &str) = (
    "crates/seele-proto/src/credencial_premium.rs",
    "pub const CHAVE_DO_SERVICO_OFICIAL: Option<&str> =",
);

/// O primeiro texto entre aspas depois de `declaracao` em `fonte`, se a
/// declaração aparece uma vez só. Para `Option<&str>`, só o de um `Some(…)`.
fn texto_da_constante(fonte: &str, declaracao: &str) -> Option<String> {
    let mut achados = fonte.match_indices(declaracao);
    let (em, _) = achados.next()?;
    if achados.next().is_some() {
        return None;
    }
    let depois = fonte.get(em + declaracao.len()..)?;
    let valor = depois.split(';').next()?.trim();
    let valor = if declaracao.contains("Option<") {
        valor.strip_prefix("Some(")?.strip_suffix(')')?.trim()
    } else {
        valor
    };
    let valor = valor.strip_prefix('"')?.strip_suffix('"')?;
    (!valor.contains(['"', '\\'])).then(|| valor.to_owned())
}

/// O endereço que vai na meta: `https://` e o nome do servidor, sem caminho,
/// sem credencial, sem a barra do fim e sem nada que saia do atributo. É a
/// régua do `url_valida` do núcleo, menos o `http://` deste aparelho: a
/// página publicada fala só com um serviço de verdade.
fn servico_que_serve(url: &str) -> bool {
    let Some(nome) = url.strip_prefix("https://") else {
        return false;
    };
    !nome.is_empty()
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

/// A chave que vai na meta: os 43 caracteres de base64url sem `=` que a
/// página aceita (`chaveDoServicoDaPagina`, na `ponte-web.js`).
fn chave_que_serve(chave: &str) -> bool {
    chave.len() == 43
        && chave
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// O serviço de contas que a página publicada usa: o endereço e a chave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServicoDaPagina {
    pub(crate) url: String,
    pub(crate) chave: String,
}

/// O serviço da página: a variável, se dada e não vazia, senão a constante
/// oficial lida do Rust em `raiz`. Recusa o que a página não aceitaria.
pub(crate) fn servico_da_pagina(
    raiz: &Path,
    variavel: impl Fn(&str) -> Option<String>,
) -> Result<ServicoDaPagina, String> {
    let ler = |(lugar, declaracao): (&str, &str), nome: &str| -> Result<String, String> {
        if let Some(valor) = variavel(nome).map(|v| v.trim().to_owned()) {
            if !valor.is_empty() {
                return Ok(valor);
            }
        }
        let fonte =
            std::fs::read_to_string(raiz.join(lugar)).map_err(|e| format!("{lugar}: {e}"))?;
        texto_da_constante(&fonte, declaracao).ok_or_else(|| {
            format!(
                "não achei `{declaracao}` com um texto, uma vez só, em `{lugar}`: sem ele a \
                 página sai sem o serviço de contas (dê a variável `{nome}`, ou conserte a leitura)"
            )
        })
    };
    let url = ler(LUGAR_DO_SERVICO, VARIAVEL_DO_SERVICO)?
        .trim_end_matches('/')
        .to_owned();
    let chave = ler(LUGAR_DA_CHAVE, VARIAVEL_DA_CHAVE)?;
    if !servico_que_serve(&url) {
        return Err(format!(
            "o serviço de contas da página tem de ser `https://` e um nome, sem caminho: `{url}`"
        ));
    }
    if !chave_que_serve(&chave) {
        return Err(format!(
            "a chave do serviço da página tem de ser base64url de 43 caracteres: `{chave}`"
        ));
    }
    Ok(ServicoDaPagina { url, chave })
}

/// O `content` da `<meta name="{nome}">` de `html`, se ela aparece uma vez.
fn conteudo_da_meta(html: &str, nome: &str) -> Option<String> {
    let abertura = format!("<meta name=\"{nome}\" content=\"");
    let mut achados = html.match_indices(&abertura);
    let (em, _) = achados.next()?;
    if achados.next().is_some() {
        return None;
    }
    let resto = html.get(em + abertura.len()..)?;
    resto.split('"').next().map(str::to_owned)
}

/// Preenche as duas metas vazias do `index.html` com o serviço. Cada uma tem
/// de estar lá uma vez só, e vazia: senão o `index.html` mudou e este passo
/// não sabe mais o que escreve.
pub(crate) fn preencher_o_servico(html: &str, servico: &ServicoDaPagina) -> Result<String, String> {
    let mut saida = html.to_owned();
    for (nome, valor) in [
        (META_DO_SERVICO, &servico.url),
        (META_DA_CHAVE, &servico.chave),
    ] {
        let vazia = format!("<meta name=\"{nome}\" content=\"\">");
        if saida.matches(&vazia).count() != 1 {
            return Err(format!(
                "o `index.html` não traz, uma vez só, a `{vazia}` que este passo preenche"
            ));
        }
        saida = saida.replace(
            &vazia,
            &format!("<meta name=\"{nome}\" content=\"{valor}\">"),
        );
    }
    Ok(saida)
}

/// As CSP do documento (as regras `/` e `/index.html` do `_headers`).
fn politicas_do_documento(cabecalhos: &str) -> Vec<String> {
    let mut caminho = "";
    let mut achadas = Vec::new();
    for linha in cabecalhos.lines() {
        if linha.trim().is_empty() || linha.trim_start().starts_with('#') {
            continue;
        }
        if !linha.starts_with([' ', '\t']) {
            caminho = linha.trim();
            continue;
        }
        if matches!(caminho, "/" | "/index.html") {
            achadas.extend(politicas(linha));
        }
    }
    achadas
}

/// Se a CSP deixa a página falar com `origem`: a `connect-src` dela, ou a
/// `default-src` sem ela, com `https:`, `*` ou a origem.
fn csp_deixa_falar_com(csp: &str, origem: &str) -> bool {
    let diretiva = |nome: &str| {
        csp.split(';').map(str::trim).find_map(|d| {
            let mut partes = d.split_whitespace();
            (partes.next() == Some(nome)).then(|| partes.map(str::to_owned).collect::<Vec<_>>())
        })
    };
    diretiva("connect-src")
        .or_else(|| diretiva("default-src"))
        .is_some_and(|fontes| {
            fontes
                .iter()
                .any(|f| f == "https:" || f == "*" || f.trim_end_matches('/') == origem)
        })
}

/// Os HTML do pacote que carregam script de outra origem.
fn scripts_de_fora(pasta: &Path) -> Vec<String> {
    let mut achados = Vec::new();
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return achados;
    };
    for entrada in entradas.filter_map(Result::ok) {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if !nome.ends_with(".html") {
            continue;
        }
        let texto = std::fs::read_to_string(entrada.path())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .replace('\'', "\"");
        for (em, _) in texto.match_indices("<script") {
            let tag: String = texto
                .get(em..)
                .unwrap_or_default()
                .chars()
                .take_while(|c| *c != '>')
                .collect();
            let fonte = tag
                .split("src=\"")
                .nth(1)
                .and_then(|resto| resto.split('"').next())
                .unwrap_or_default();
            if fonte.starts_with("http:") || fonte.starts_with("https:") || fonte.starts_with("//")
            {
                achados.push(format!("{nome}: {fonte}"));
            }
        }
    }
    achados
}

/// **A conferência do pacote**, em `pasta`. Devolve o que impede o pacote de
/// sair, uma frase por motivo; vazio é «sai». Ver o doc do módulo.
pub(crate) fn conferir(pasta: &Path, congelados: &str, da_prova: &[String]) -> Vec<String> {
    let ler = |nome: &str| std::fs::read_to_string(pasta.join(nome));
    let mut motivos = Vec::new();

    if !pasta.join("index.html").is_file() {
        motivos.push("o pacote não tem `index.html`".to_owned());
    }

    // 1.
    match ler("tokens.css") {
        Ok(tokens) if tokens == congelados => {}
        Ok(_) => motivos.push(
            "os tokens da cópia (`tokens.css`) não são os congelados (`design/seele-tokens.css`)"
                .to_owned(),
        ),
        Err(_) => motivos.push("o pacote não tem `tokens.css`".to_owned()),
    }

    // 2.
    match ler("_headers") {
        Err(_) => motivos.push("o pacote não tem `_headers`".to_owned()),
        Ok(cabecalhos) => {
            let todas = politicas(&cabecalhos);
            if !todas.iter().any(|csp| csp.contains("default-src")) {
                motivos.push("o `_headers` não traz a CSP da página".to_owned());
            }
            for csp in &todas {
                for proibida in ["'unsafe-inline'", "'unsafe-eval'"] {
                    if csp.split([' ', ';']).any(|fonte| fonte == proibida) {
                        motivos.push(format!("uma CSP do `_headers` tem {proibida}: {csp}"));
                    }
                }
            }
        }
    }

    // 3.
    for achado in scripts_de_fora(pasta) {
        motivos.push(format!(
            "um HTML do pacote carrega script de fora: {achado}"
        ));
    }

    // 4.
    match ler("ponte-web.js").ok().as_deref().map(ainda_a_fazer) {
        None => motivos.push("o pacote não tem a `ponte-web.js`".to_owned()),
        Some(None) => motivos.push(
            "não achei o `AINDA_A_FAZER` na `ponte-web.js`: esta conferência ficou cega".to_owned(),
        ),
        Some(Some(pendentes)) if !pendentes.is_empty() => {
            let mut por_tarefa: std::collections::BTreeMap<&str, Vec<&str>> =
                std::collections::BTreeMap::new();
            for (comando, tarefa) in &pendentes {
                por_tarefa.entry(tarefa).or_default().push(comando);
            }
            let lista: Vec<String> = por_tarefa
                .iter()
                .map(|(tarefa, comandos)| format!("{tarefa}: {}", comandos.join(", ")))
                .collect();
            motivos.push(format!(
                "a ponte ainda tem {} comandos a fazer, e cada um é um botão que responde \
                 «ainda não» a quem usa. {}",
                pendentes.len(),
                lista.join("; ")
            ));
        }
        Some(Some(_)) => {}
    }

    // 5. e 6., para os quatro `.wasm` da página: o dela, o da conta, o da
    // cifra e o do servidor cego.
    for (arquivo, teto) in [
        ("seele_web.wasm", TETO_DO_WASM_DA_PAGINA),
        ("seele_web_conta.wasm", TETO_DO_WASM_DA_CONTA),
        ("seele_web_cifra.wasm", TETO_DO_WASM_DA_CIFRA),
        ("seele_web_cego.wasm", TETO_DO_WASM_DO_CEGO),
    ] {
        let Ok(bytes) = std::fs::read(pasta.join(arquivo)) else {
            motivos.push(format!("o pacote não tem o `{arquivo}`"));
            continue;
        };
        if !bytes.starts_with(b"\0asm") {
            motivos.push(format!("o `{arquivo}` não é um `.wasm`"));
        }
        for nome in da_prova {
            if bytes
                .windows(nome.len())
                .any(|janela| janela == nome.as_bytes())
            {
                motivos.push(format!(
                    "o `{arquivo}` leva `{nome}`, da `prova`: ele foi compilado para a bateria, \
                     e não para a origem"
                ));
            }
        }
        match secoes_proprias(&bytes) {
            Err(motivo) => motivos.push(format!("o `{arquivo}` não se lê: {motivo}")),
            Ok(nomes) if nomes.iter().any(|nome| nome == "name") => motivos.push(format!(
                "o `{arquivo}` leva a seção `name` (os nomes das funções): ele não saiu com \
                 o perfil da página (D-web-5)"
            )),
            Ok(_) => {}
        }
        if bytes.len() > teto {
            motivos.push(format!(
                "o `{arquivo}` tem {} bytes, acima do teto de {teto} \
                 (D-web-5): meça de novo o que chega ao celular antes de subir o teto",
                bytes.len()
            ));
        }
        // 8. A conta mora só no segundo: o da página é o da voz e do celular.
        let leva_a_conta = bytes
            .windows(EXPORTACAO_DA_CONTA.len())
            .any(|janela| janela == EXPORTACAO_DA_CONTA.as_bytes());
        if arquivo == "seele_web.wasm" && leva_a_conta {
            motivos.push(format!(
                "o `seele_web.wasm` leva `{EXPORTACAO_DA_CONTA}`: a conta (a feature `conta`) \
                 vai só no `seele_web_conta.wasm`, que a página baixa ao entrar"
            ));
        }
        if arquivo == "seele_web_conta.wasm" && !leva_a_conta {
            motivos.push(format!(
                "o `seele_web_conta.wasm` não leva `{EXPORTACAO_DA_CONTA}`: ele não saiu com a \
                 feature `conta`"
            ));
        }
        // 9. A cifra mora só no terceiro: o AES-GCM empurrava o da página
        // acima do teto dele, e quem cifra é o worker da nuvem.
        let leva_a_cifra = bytes
            .windows(EXPORTACAO_DA_CIFRA.len())
            .any(|janela| janela == EXPORTACAO_DA_CIFRA.as_bytes());
        if arquivo == "seele_web.wasm" && leva_a_cifra {
            motivos.push(format!(
                "o `seele_web.wasm` leva `{EXPORTACAO_DA_CIFRA}`: a cifra do grupo vai só no \
                 `seele_web_cifra.wasm`, que o worker da nuvem baixa"
            ));
        }
        if arquivo == "seele_web_cifra.wasm" && !leva_a_cifra {
            motivos.push(format!(
                "o `seele_web_cifra.wasm` não leva `{EXPORTACAO_DA_CIFRA}`: ele não é o do \
                 `seele-web-cifra`"
            ));
        }
        // 10. O chaveiro cego mora só no quarto: o da página tem teto, e o do
        // worker da nuvem não precisa dele.
        let leva_o_cego = bytes
            .windows(EXPORTACAO_DO_CEGO.len())
            .any(|janela| janela == EXPORTACAO_DO_CEGO.as_bytes());
        if matches!(arquivo, "seele_web.wasm" | "seele_web_cifra.wasm") && leva_o_cego {
            motivos.push(format!(
                "o `{arquivo}` leva `{EXPORTACAO_DO_CEGO}`: o chaveiro cego (a feature `cego` \
                 do `seele-web-cifra`) vai só no `seele_web_cego.wasm`"
            ));
        }
        if arquivo == "seele_web_cego.wasm" && !leva_o_cego {
            motivos.push(format!(
                "o `seele_web_cego.wasm` não leva `{EXPORTACAO_DO_CEGO}`: ele não saiu com a \
                 feature `cego`"
            ));
        }
    }
    if da_prova.is_empty() {
        motivos.push(
            "não achei as exportações da `prova` no `fronteira.rs`: esta conferência ficou cega"
                .to_owned(),
        );
    }
    match std::fs::read(pasta.join("seele_motor_web.wasm")) {
        Ok(bytes) if bytes.starts_with(b"\0asm") => {}
        Ok(_) => motivos.push("o `seele_motor_web.wasm` não é um `.wasm`".to_owned()),
        Err(_) => motivos.push("o pacote não tem o `seele_motor_web.wasm`".to_owned()),
    }
    // 7.
    match ler("404.html") {
        Err(_) => motivos.push(
            "o pacote não tem `404.html`: sem ele a origem responde a qualquer caminho com o \
             `index.html`, sem a CSP da página"
                .to_owned(),
        ),
        // Ele é servido em caminhos que nenhuma regra de CSP do `_headers`
        // cobre: tem de ser inerte.
        Ok(pagina) if pagina.to_ascii_lowercase().contains("<script") => motivos.push(
            "o `404.html` leva script, e é servido sem a CSP da página: ele tem de ser inerte"
                .to_owned(),
        ),
        Ok(_) => {}
    }
    // 11.
    motivos.extend(conferir_o_servico(
        &pasta.join("index.html"),
        &ler("_headers").unwrap_or_default(),
    ));
    motivos
}

/// A regra 11: **a página sai com o serviço de contas**, com as duas metas
/// do `index.html` preenchidas ([`preencher_o_servico`]) e a CSP do documento
/// deixando a página falar com o serviço.
fn conferir_o_servico(index: &Path, cabecalhos: &str) -> Vec<String> {
    let mut motivos = Vec::new();
    let html = std::fs::read_to_string(index).unwrap_or_default();
    match conteudo_da_meta(&html, META_DO_SERVICO) {
        Some(url) if servico_que_serve(&url) => {
            let documento = politicas_do_documento(cabecalhos);
            if !documento.is_empty() && !documento.iter().all(|csp| csp_deixa_falar_com(csp, &url))
            {
                motivos.push(format!(
                    "a CSP do documento não deixa a página falar com o serviço de contas \
                     (`{url}`): a aba CONTA não entraria"
                ));
            }
        }
        Some(url) if url.is_empty() => motivos.push(format!(
            "a página sai sem o serviço de contas: a `<meta name=\"{META_DO_SERVICO}\">` está \
             vazia, e a aba CONTA diria que a conta ainda não está aqui"
        )),
        Some(url) => motivos.push(format!(
            "o serviço de contas da página não é `https://` e um nome: `{url}`"
        )),
        None => motivos.push(format!(
            "o `index.html` não traz, uma vez só, a `<meta name=\"{META_DO_SERVICO}\">`"
        )),
    }
    match conteudo_da_meta(&html, META_DA_CHAVE) {
        Some(chave) if chave_que_serve(&chave) => {}
        _ => motivos.push(format!(
            "a página sai sem a chave do serviço de contas (a `<meta name=\"{META_DA_CHAVE}\">`): \
             os nomes não abririam"
        )),
    }
    motivos
}

pub(crate) fn run() -> ExitCode {
    match montar_e_conferir() {
        Ok((pasta, motivos)) if motivos.is_empty() => {
            eprintln!("pacote-web: o pacote sai, em {}", pasta.display());
            ExitCode::SUCCESS
        }
        Ok((pasta, motivos)) => {
            eprintln!("pacote-web: montado em {}, e NÃO SAI:", pasta.display());
            for motivo in motivos {
                eprintln!("  - {motivo}");
            }
            ExitCode::FAILURE
        }
        Err(erro) => {
            eprintln!("pacote-web: FALHOU ao montar: {erro}");
            ExitCode::FAILURE
        }
    }
}

/// **O perfil do `.wasm` da página** (D-web-5): o menor que o celular baixa.
/// Só nesta compilação, que tem o `target/` dela: o `.wasm` da `prova` e o
/// desktop não mudam. O custo fica escrito na decisão: sem a seção `name`, os
/// rastros de pilha perdem os nomes das funções, e a mensagem do pânico fica.
///
/// O `codegen-units=1` entrou na 0.17 (25/10/2026): medido no mesmo código,
/// ele tira 88 740 bytes do `.wasm` (2 092 679 → 2 003 939; brotli 11 de
/// 463 723 para 450 899), e custa só tempo de compilação desta construção.
pub(crate) const PERFIL_DA_PAGINA: [&str; 4] = perfil_wasm("profile.release.opt-level=\"z\"");

/// Em 15/12, com o Rust 1.97.1 e as dependências corrigidas, a cifra isolada
/// ficou menor com `s` (65 098 bytes, gzip -9 de 24 969) que com `z`
/// (72 549 e 26 854). A página, a conta e o chaveiro mantêm o perfil anterior.
const PERFIL_DA_CIFRA: [&str; 4] = perfil_wasm("profile.release.opt-level=\"s\"");

const fn perfil_wasm(otimizacao: &'static str) -> [&'static str; 4] {
    [
        otimizacao,
        "profile.release.lto=true",
        "profile.release.strip=\"symbols\"",
        "profile.release.codegen-units=1",
    ]
}

/// **O teto do `.wasm` da página**, em bytes.
///
/// - **21/10/2026 (0.16):** o do pacote com o [`PERFIL_DA_PAGINA`] tinha
///   1 714 052 (542 KB em gzip, 405 KB em brotli 11), e o teto de 1 900 000
///   deixava uns 10% de folga.
/// - **25/10/2026 (0.17), medido de novo antes de subir:** 2 092 679 com o
///   perfil de antes, e 2 003 939 com o `codegen-units=1`. Com ele, comprimido
///   nesta máquina, o gzip -9 dá 610 469 e o brotli 11 dá 450 899. São
///   compressões locais, comparáveis só entre si e com as de 21/10, e não uma
///   medida do que chega a um celular, que não foi medido. O Caddy planejado
///   serve com `encode zstd gzip`, sem brotli: o número planejado no fio é o
///   do gzip, e o do brotli fica como medida alternativa. Compilar e
///   instanciar no node 24, que compila sob demanda, leva 1,5 ms e 0,1 ms
///   (mediana de 7). O grafo do `.wasm` não ganhou crate: os
///   `Cargo.toml` do `seele-web`, do `seele-sessao`, do `seele-proto` e do
///   `seele-voz` são os da v0.16.0. Não entrou backend de cripto, `tracing`
///   nem `regex`. O que cresceu foi código do produto: os cargos (~200 KB de
///   código, com a leitura e a escrita em JSON dos tipos deles) e as
///   variantes novas de `ClientMessage` e `ServerMessage`, que se multiplicam
///   pelos quatro caminhos de serde da ponte (JSON lido, JSON escrito,
///   postcard lido, postcard escrito).
///   O teto novo deixa os mesmos ~10% sobre o medido.
///
/// - **27/10/2026 (0.17.3):** chamadas pessoais acrescentam contratos limitados
///   e verificação Ed25519 estrita (Dalek já usado pelo desktop, sem features
///   padrão no WASM). No mesmo perfil, 2 013 980 → 2 205 453 bytes (+191 473,
///   9,51%); gzip -9 local, 610 183 → 661 504 (+51 321, 8,41%). A prova inclui
///   convite/aceite/SDP autenticados em Chromium e WebKit; WebCrypto sozinho
///   aceitou a chave fraca de identidade e não substitui esse verificador.
///   O teto explícito de 2 250 000 deixa 44 547 bytes (2,02%) sobre a medida;
///   o limite continua bloqueando pacotes maiores. Não é medida de download
///   no aparelho nem autorização para crescimento posterior sem nova prova.
///
/// - **31/10/2026 (0.19 + API 8), medido de novo antes de subir:** a v0.18.1
///   (`ae0f2715`) dá 2 215 156 bytes no mesmo perfil, e esta linha 2 406 940
///   (+191 784, 8,66%); gzip -9 local, 664 188 → 703 545 (+39 357, 5,9%).
///   Nenhum crate novo no grafo: o que cresceu é o protocolo 12 que a página
///   lê e escreve — a plataforma dos MODs, o túnel do jogador, o pedido, o
///   aceite e o papel da máquina, os perfis oficiais (PERFIS F0/F4) —, com as
///   variantes multiplicadas pelos quatro caminhos de serde da ponte. Brotli
///   não medido (sem o binário nesta máquina), nem o download no aparelho. O
///   teto deixa os mesmos ~2% sobre a medida, e não autoriza o próximo
///   crescimento sem nova medida.
///
/// - **10/11/2026 (1.0, protocolo 13), medido de novo antes de subir:** a
///   v0.19.6 (`f7ea590e9`) estava sob o teto de 2 455 000, e esta linha dá
///   2 466 861 bytes no mesmo perfil; gzip -9 local, 720 771. Nenhum crate
///   novo no grafo. O que cresceu é o protocolo 13 que a página lê e escreve:
///   a mesa de texto (editar, responder, menções, não lidas, banidos; a quase
///   totalidade do crescimento, medido em 2 465 442 antes da câmera) e a
///   câmera como fonte de vídeo (+1 419). Brotli não medido, nem o download
///   no aparelho. O teto deixa os mesmos ~2% sobre a medida, e não autoriza
///   o próximo crescimento sem nova medida.
///
/// - **13/11/2026 (1.1.0, o recorte da foto e da capa), medido de novo antes
///   de subir:** a v1.0.0 (`e3f9226b`) dá 2 497 827 bytes neste perfil, e esta
///   linha 2 521 124 (+23 297, 0,93%); gzip -9 local, 731 033 → 735 290
///   (+4 257, 0,58%). Nenhum crate novo no grafo: o que cresceu são as duas
///   exportações do recorte (`perfil_previa_do_recorte` e `perfil_recortar`),
///   que cortam cada quadro pelos mesmos tetos da redução e leem a orientação
///   do EXIF. Estourou o teto de 2 515 000 por 6 124 bytes, e o build do
///   Cloudflare Pages reprovou no ramo (foi assim que se soube). Brotli não
///   medido (sem o binário nesta máquina), nem o download no aparelho. O teto
///   deixa os mesmos ~2% sobre a medida, e não autoriza o próximo crescimento
///   sem nova medida.
///
/// - **02/12/2026 (a voz e a tela pela nuvem, fio 15; N7, ADR 0075), medido
///   de novo antes de subir:** a base da onda 2 (`5c0ab4c4`) já dava
///   2 593 762 bytes neste perfil, 21 762 acima do teto de 2 572 000: é o
///   vocabulário do fio 15 (as mensagens `Nuvem*`, a `ChaveDoGrupo`), que a
///   página lê e escreve. A N7 soma os comandos `nuvem_*` da sessão e a voz
///   que chega pela nuvem (`voz_chegou_da_nuvem`): esta linha dá 2 605 042
///   (+11 280); gzip -9 local, 760 517. **A cifra do grupo não entrou**: o
///   AES-GCM (~43 KB) mora no `seele_web_cifra.wasm` do worker
///   ([`TETO_DO_WASM_DA_CIFRA`]), por decisão do coordenador. Nenhum crate
///   novo no grafo deste `.wasm`. O teto sobe só o necessário: a medida e o
///   `NuvemCaiu` que a mesma decisão acrescenta ao fio 15 (~7 KB). Brotli não
///   medido, nem o download no aparelho.
///
/// - **03/12/2026 (2.0: o servidor cego, ADR 0076), medido de novo em
///   `entrega/2.0.0` depois de o importador do Discord (ADR 0077) sair da
///   2.0, antes de subir:** a base da 2.0 (`2bcc6ffa`) dava 2 605 700 bytes
///   neste perfil, sob o teto de 2 612 000. É o vocabulário do protocolo 16
///   (as mensagens `Cego*` do cliente e do servidor, o `material_e2ee` do
///   `Hello`, a `RecusaCega`), que a página lê e escreve pelos quatro
///   caminhos de serde da ponte, e a abertura cega que ela precisa ler (o
///   envelope do corpo e do anexo; o chaveiro em si mora no
///   `seele_web_cego.wasm`, [`TETO_DO_WASM_DO_CEGO`]): esta linha dá
///   **2 658 694** (+52 994, 2,03% sobre a base), byte a byte a medida do
///   coordenador no ramo do cego; gzip -9 local, 771 226. Com o importador
///   junto dava 2 697 945 (gzip 780 111), e o teto tinha ido a 2 705 000:
///   desce de volta. Nenhum crate novo no grafo deste `.wasm`. O teto deixa
///   a mesma folga relativa que o anterior deixava sobre a base (0,24%), e
///   não autoriza o próximo crescimento sem nova medida. Brotli não medido,
///   nem o download no aparelho.
/// - **03/12/2026 (a lista de quem tem a chave, fio 17, ADR 0076), medido
///   antes de subir:** a base é a v2.0.0 (`62842cfd`), 2 658 761 bytes neste
///   perfil (a linha de cima mediu 2 658 694 na mesma árvore). Esta linha dá
///   **2 714 627** (+55 933, 2,1% sobre a medida da linha de cima); gzip -9
///   local, 784 881. É o serde (postcard e JSON, pelos quatro caminhos da
///   ponte) do `CegoRegistrar`, do `CegoLista` e do `RegistroDaChave`, e da
///   `ListaConferida` que a ponte devolve ao retrato (`cego_lista`). A
///   conferência em si mora no `seele_web_cego.wasm`. Nenhum crate novo no
///   grafo. O teto deixa a mesma folga relativa (0,24%), por decisão do
///   coordenador, e não autoriza o próximo crescimento sem nova medida.
///   Brotli não medido, nem o download no aparelho.
/// - **03/12/2026 (a 2.0.2: o banner do servidor no fio 18, o recorte da
///   imagem do servidor e o convite por nome), medido antes de subir:** a base
///   é a linha de cima, 2 714 627. Esta linha dá **2 727 510** (+12 883, 0,47%);
///   gzip -9 local, 789 638. É o serde do `ServerBannerChanged`, do
///   `RemoveServerBanner` e dos pedidos de imagem do banner, o recorte 3:1 do
///   banner (`banner_recortar`, o código do desktop) e a conferência do nome
///   assinado pelo serviço (`nome_conferir`). O recorte da imagem do servidor
///   não somou exportação. Nenhum crate novo no grafo. O teto deixa a mesma
///   folga relativa (0,24%), por decisão do coordenador, e não autoriza o
///   próximo crescimento sem nova medida. Brotli não medido, nem o download
///   no aparelho.
/// - **04/12/2026 (2.0.2: o uso justo da tela e o selo do perfil), medido
///   antes de subir, no ramo `entrega/2.0.2` (`710c767d`):** a base é a linha
///   de cima, 2 727 510. Esta linha dá **2 738 414** (+10 904, 0,40%); gzip -9
///   local, 792 457. É o serde do `TetoDaTela` (fio 18, ordinal 89) e o
///   `teto_da_tela` no retrato, e o do selo: `PublicarSelo` (80), `SeloDoMembro`
///   (90), a conferência da assinatura do selo pela chave do serviço e a ação
///   `selos`. No meio do caminho (`1ef2a1dc`, só com o teto da tela) a página
///   media 2 732 293. `cargo xtask check-deps` segue em 24 crates. O teto
///   deixa a mesma folga relativa (0,24%), por decisão do coordenador, e não
///   autoriza o próximo crescimento sem nova medida. Brotli não medido, nem o
///   download no aparelho.
/// - **05/12/2026 (a 2.0.7, uma subida só depois de juntar as frentes, por
///   decisão do coordenador), medido antes de subir, em `entrega/2.0.7`:** a
///   página **já passava do teto na 2.0.6** (`df37e731`): 2 762 102 bytes
///   (+23 688 sobre os 2 738 414 da linha de cima, das 2.0.3 a 2.0.6, que não
///   rodaram o `pacote-web`). Esta linha dá **2 782 106** (+20 004, 0,72%
///   sobre a 2.0.6). Comprimido nesta máquina, a 2.0.6 dá gzip -9 798 038 e
///   brotli 11 583 815; esta, gzip -9 800 875 (+2 837) e brotli 11 586 929
///   (+3 114). É o serde do protocolo 20 (`ChamadaNoutroAparelho`,
///   `AparenciaPublica`, `AparenciaPublicaDefinida` e o vocabulário), o
///   assento e o retrato da chamada noutro aparelho no `seele-sessao`, e a voz
///   calada descontada da sequência (`seele-web/src/voz.rs`). Nenhum crate
///   novo no grafo (`seele-proto`, `seele-sessao`, `seele-voz`). O perfil é
///   o de sempre ([`PERFIL_DA_PAGINA`]: `opt-level="z"`, LTO, `strip`,
///   `codegen-units=1`); o pacote nunca passou o `wasm-opt`, que não está
///   instalado aqui, e o ganho dele não foi medido. O teto deixa a mesma
///   folga relativa (0,24%), arredondada ao milhar para cima, e não autoriza
///   o próximo crescimento sem nova medida. O download no aparelho não foi
///   medido.
///
/// Passar dele é a hora de medir de novo o que chega ao celular, e não de
/// subir o número calado.
pub(crate) const TETO_DO_WASM_DA_PAGINA: usize = 2_789_000;

/// **O teto do `.wasm` da conta** (`seele_web_conta.wasm`, a feature `conta`
/// do `seele-web`; C4), em bytes, com o [`PERFIL_DA_PAGINA`].
///
/// - **02/12/2026 (a conta na página), medido antes de subir:** o da página
///   com a conta dentro dava 2 893 889 bytes (gzip -9 897 110), contra
///   2 561 308 (gzip 753 088) sem ela: +332 581, metade do Argon2id com a
///   normalização da senha (NFC), metade das listas cifradas. Por isso a conta
///   saiu do `seele_web.wasm` (o da voz no `AudioWorklet` e do celular, que
///   continua com o teto dele) para este segundo arquivo, que a página só
///   baixa quando a pessoa entra na conta ou volta a uma lembrada. Decisão do
///   coordenador. Medido com o arquivo já separado: o `seele_web_conta.wasm`
///   dá 2 893 889 bytes (gzip -9 897 166), e o `seele_web.wasm` volta aos
///   2 561 308 de antes, byte a byte. O teto deixa ~2% sobre a medida, e não
///   autoriza o próximo crescimento sem nova medida.
/// - **03/12/2026 (2.0: o servidor cego), medido de novo em `entrega/2.0.0`
///   depois de o importador do Discord (ADR 0077) sair da 2.0, antes de
///   subir:** a base da 2.0 (`2bcc6ffa`, já com o fio 15 da nuvem) dava
///   2 938 408 bytes, sob o teto de 2 952 000. É o mesmo crescimento do
///   [`TETO_DO_WASM_DA_PAGINA`]: o vocabulário do protocolo 16 e a abertura
///   cega que a página precisa ler. Esta linha dá **2 990 277** (+51 869,
///   1,77% sobre a base), byte a byte a medida do coordenador no ramo do
///   cego; gzip -9 local, 916 323. Com o importador junto dava 3 029 558
///   (gzip 924 303), e o teto tinha ido a 3 044 000: desce de volta. Nenhum
///   crate novo no grafo. O teto deixa a mesma folga relativa que o anterior
///   deixava sobre a base (0,46%), e não autoriza o próximo crescimento sem
///   nova medida.
/// - **03/12/2026 (criar a conta pela página do site, acréscimo à decisão F
///   do desenho da conta), medido antes de subir:** as ações `gerar`,
///   `conferir` e `criar` levam ao `.wasm` as 24 palavras (a lista portuguesa
///   do BIP39, 2048 palavras), o sorteio das posições e a normalização do que a
///   pessoa digita. Base (`origin/main`, 2.0.0) medida no mesmo checkout:
///   2 990 344 bytes (gzip -9 916 313). Com a frase pelo `Mnemonic` do `bip39`
///   dava 3 084 480 (+94 136): a língua escolhida em tempo de execução levava
///   a lista inglesa junto. O `Frase::da_chave` passou a fazer a conta do
///   BIP39 só na lista portuguesa (`palavras_em_portugues`, igual ao `bip39`
///   em 515 chaves), e esta linha dá **3 046 741** (+56 397, 1,89% sobre a
///   base; gzip -9 936 798). Nenhum crate novo no grafo. O teto deixa a mesma
///   folga relativa de antes (0,46%), e não autoriza o próximo crescimento sem
///   nova medida. O tamanho muda alguns bytes com o caminho do checkout (o
///   da base no ramo do cego dava 2 990 277).
/// - **03/12/2026 (a lista de quem tem a chave, fio 17, ADR 0076), medido
///   antes de subir:** sobre os 2 990 277 da linha de cima, esta linha dá
///   **3 045 694** (+55 417, 1,9%); gzip -9 local, 927 973. O mesmo
///   crescimento do [`TETO_DO_WASM_DA_PAGINA`] (o serde das mensagens novas e
///   da lista conferida). Nenhum crate novo no grafo. O teto deixa a mesma
///   folga relativa (0,46%), por decisão do coordenador; outro ramo que mexa
///   neste `.wasm` soma a medida dele na integração.
/// - **03/12/2026 (integração da 2.0.1: as duas linhas de cima juntas),
///   medido no ramo `entrega/2.0.1`:** as 24 palavras do site e a lista de
///   quem tem a chave no mesmo `.wasm` dão **3 100 586** (+110 242, 3,69%
///   sobre os 2 990 344 da base; gzip -9 local, 948 332). É a soma das duas
///   medidas de cima menos alguns bytes de código que elas compartilham.
///   Nenhum crate novo no grafo. O teto deixa a mesma folga relativa (0,46%),
///   arredondada ao milhar para cima como as anteriores, e não autoriza o
///   próximo crescimento sem nova medida. Na mesma rodada, a página
///   (`seele_web.wasm`) deu 2 713 837 (gzip -9 784 815) e o cego
///   (`seele_web_cego.wasm`) 522 113 (gzip -9 196 175), sob os tetos deles.
/// - **03/12/2026 (2.0.2: «esqueci a senha» no get.seele.sh), medido antes de
///   subir, no ramo `entrega/2.0.2`:** a ação `ler_frase` lê as 24 palavras
///   para o `POST /v1/senha` sem sessão. A base deste ramo (`f10ee7b9`, já
///   com o que a 2.0.2 juntou) dava 3 114 248 bytes, a 752 do teto de
///   3 115 000; esta linha dá **3 122 497** (+8 249, 0,26%; gzip -9 local,
///   954 695). O `frase::ler` passou a fazer a conta do BIP39 de volta só na
///   lista portuguesa, como o `Frase::da_chave` (igual ao `bip39` em 515
///   chaves e 512 trocas, `ler_em_portugues_e_o_bip39`): pelo `Mnemonic`, a
///   língua em tempo de execução levaria a lista inglesa de novo, a mesma
///   conta dos +94 136 da linha das 24 palavras. Fica só a leitura, a
///   sugestão e o JSON dos erros. Nenhum crate novo no grafo. O teto deixa a
///   mesma folga relativa (0,46%), arredondada ao milhar para cima, e não
///   autoriza o próximo crescimento sem nova medida. Na mesma rodada, a
///   página (`seele_web.wasm`) deu 2 727 510 (gzip -9 789 638), o mesmo de
///   antes, e o cego 522 115 (gzip -9 196 187).
/// - **04/12/2026 (2.0.2: o perfil inteiro na conta), medido antes de subir,
///   no ramo `entrega/2.0.2`:** o item `perfil_completo` nas listas, a cifra
///   das imagens do perfil (`seele_conta::imagens`, AES-256-GCM com uma
///   subchave das listas) e as ações `imagem_selar`, `imagem_abrir` e
///   `perfil_validar` (a regra do servidor, `seele_proto::perfil::validar`, e
///   o `sniff` das imagens). Com só o item nas listas, o coordenador mediu
///   3 139 185, já acima do teto de 3 137 000; com as ações, esta linha dá
///   **3 162 496** (+23 311 sobre aquela medida, +39 999 e 1,28% sobre os
///   3 122 497 da linha de cima; gzip -9 local, 966 540). Nenhum crate novo no
///   grafo: o AES-GCM, o SHA-256 e o validador do perfil já estavam nele. O
///   teto deixa a mesma folga relativa (0,46%), arredondada ao milhar para
///   cima, e não autoriza o próximo crescimento sem nova medida. Na mesma
///   rodada, a página (`seele_web.wasm`) deu 2 732 293 (gzip -9 790 450) e o
///   cego 522 153 (gzip -9 196 194), sob os tetos deles.
/// - **05/12/2026 (a 2.0.7, a mesma subida única da página), medido antes de
///   subir, em `entrega/2.0.7`:** a conta **já passava do teto na 2.0.6**
///   (`df37e731`): 3 192 339 bytes (+29 843 sobre os 3 162 496 da linha de
///   cima). Esta linha dá **3 222 817** (+30 478, 0,95% sobre a 2.0.6).
///   Comprimido nesta máquina, a 2.0.6 dá gzip -9 973 995 e brotli 11
///   713 706; esta, gzip -9 979 565 (+5 570) e brotli 11 717 590 (+3 884). É
///   o que a página da conta soma ao da página (acima) mais o item cifrado do
///   Cloudflare nas listas (`seele-conta/src/listas.rs`, que a página lê para
///   não o receber), a preferência dos efeitos dos outros e a espera longa
///   (`api.rs`). Nenhum crate novo no grafo. O teto deixa a mesma folga
///   relativa (0,46%), arredondada ao milhar para cima, e não autoriza o
///   próximo crescimento sem nova medida. Na mesma rodada, o cego deu 523 022
///   (teto 533 000) e a cifra 71 698 (teto 72 000: sobram 302 bytes).
pub(crate) const TETO_DO_WASM_DA_CONTA: usize = 3_238_000;

/// A exportação que só o `.wasm` da conta tem.
const EXPORTACAO_DA_CONTA: &str = "conta_operar";

/// **O teto do `.wasm` da cifra** (`seele_web_cifra.wasm`, o crate
/// `seele-web-cifra`; N7, ADR 0075), em bytes, com o [`PERFIL_DA_CIFRA`].
///
/// - **02/12/2026, medido:** 70 419 bytes (gzip -9 26 331): o AES-GCM de
///   `seele_proto::cifra_de_midia`, a fronteira de bytes e nada mais. Só o
///   worker da `RTCRtpScriptTransform` o baixa, e só quando a nuvem liga. O
///   teto deixa ~2% sobre a medida, e não autoriza o próximo crescimento sem
///   nova medida.
pub(crate) const TETO_DO_WASM_DA_CIFRA: usize = 72_000;

/// A exportação que só o `.wasm` da cifra tem.
const EXPORTACAO_DA_CIFRA: &str = "nuvem_cifrar";

/// **O teto do `.wasm` do servidor cego** (`seele_web_cego.wasm`, a feature
/// `cego` do `seele-web-cifra`; ADR 0076), em bytes, com o
/// [`PERFIL_DA_PAGINA`].
///
/// - **03/12/2026, medido:** 401 360 bytes (gzip -9 162 250): o chaveiro do
///   `seele_sessao::cego` (o X25519, o SHA-256, o AES-GCM do texto e dos
///   anexos), a conferência Ed25519 do material de cada membro (o SHA-512 e a
///   curva), o `serde_json` das operações com a casca, e a cifra da nuvem, que
///   é o mesmo crate (~70 KB). Ficou fora do `seele_web.wasm` (que já passava
///   do teto dele com o fio 16) e do `seele_web_cifra.wasm` (que o worker da
///   nuvem baixa, e não precisa disto), por decisão do coordenador. A página
///   só o baixa ao entrar num servidor. Brotli não medido, nem o download no
///   aparelho. O teto deixa ~2% sobre a medida, e não autoriza o próximo
///   crescimento sem nova medida; tirar o `serde_json` (~100 KB, com a
///   formatação de número) é a folga conhecida.
/// - **03/12/2026 (a lista de quem tem a chave, fio 17), medido antes de
///   subir:** **522 113** bytes (+120 753 sobre os 401 360 de cima, 30%;
///   gzip -9 local, 196 176). É a conferência da lista no chaveiro
///   (`seele_proto::quem_tem_a_chave::conferir_lista`: a cadeia de quem
///   entregou a quem, a assinatura de cada registro, o resumo de cada
///   envelope, o código para ler em voz alta), o estado da lista e o JSON da
///   `ListaConferida` e dos registros a assinar, que vão e voltam da página.
///   Trocar o `HashSet` da cadeia por um `BTreeSet` tirou 389 bytes, e ficou.
///   Nenhum crate novo no grafo. O teto deixa ~2% sobre a medida, por decisão
///   do coordenador, e não autoriza o próximo crescimento sem nova medida.
pub(crate) const TETO_DO_WASM_DO_CEGO: usize = 533_000;

/// A exportação que só o `.wasm` do servidor cego tem.
const EXPORTACAO_DO_CEGO: &str = "cego_operar";

/// Os nomes das seções próprias (`custom`) de um `.wasm`, lidas do formato:
/// o cabeçalho, e cada seção com o id e o tamanho em LEB128.
fn secoes_proprias(bytes: &[u8]) -> Result<Vec<String>, String> {
    let leb = |em: &mut usize| -> Result<usize, String> {
        let mut valor = 0_usize;
        for deslocamento in (0..35).step_by(7) {
            let byte = *bytes.get(*em).ok_or("um tamanho cortado")?;
            *em += 1;
            valor |= usize::from(byte & 0x7f) << deslocamento;
            if byte & 0x80 == 0 {
                return Ok(valor);
            }
        }
        Err("um tamanho longo demais".to_owned())
    };
    if bytes.get(..8) != Some(b"\0asm\x01\0\0\0".as_slice()) {
        return Err("o cabeçalho não é o de um `.wasm`".to_owned());
    }
    let mut nomes = Vec::new();
    let mut em = 8;
    while em < bytes.len() {
        let id = *bytes.get(em).ok_or("uma seção cortada")?;
        em += 1;
        let tamanho = leb(&mut em)?;
        let fim = em
            .checked_add(tamanho)
            .filter(|fim| *fim <= bytes.len())
            .ok_or("uma seção passa do fim")?;
        if id == 0 {
            let mut dentro = em;
            let comprimento = leb(&mut dentro)?;
            let nome = bytes
                .get(dentro..dentro + comprimento)
                .filter(|_| dentro + comprimento <= fim)
                .ok_or("o nome de uma seção passa dela")?;
            nomes.push(String::from_utf8_lossy(nome).into_owned());
        }
        em = fim;
    }
    Ok(nomes)
}

fn compilar_wasm_da_pagina() -> Result<PathBuf, String> {
    compilar_seele_web(&[])
}

/// O `seele_web_conta.wasm` (C4): o mesmo crate com a feature `conta`, no mesmo
/// `target/` próprio. Devolve os bytes, porque o da página sai no mesmo lugar.
fn compilar_wasm_da_conta() -> Result<Vec<u8>, String> {
    let caminho = compilar_seele_web(&["--features", "conta"])?;
    std::fs::read(&caminho).map_err(|e| format!("{}: {e}", caminho.display()))
}

/// Compila o `seele_web_cifra.wasm` (N7) no diretório de saída da página.
fn compilar_wasm_da_cifra() -> Result<Vec<u8>, String> {
    compilar_seele_web_cifra(&[], &PERFIL_DA_CIFRA)
}

/// O `seele_web_cego.wasm` (ADR 0076): o `seele-web-cifra` com a feature
/// `cego`, no mesmo `target/` próprio. Devolve os bytes, porque o da cifra
/// sai no mesmo lugar.
fn compilar_wasm_do_cego() -> Result<Vec<u8>, String> {
    compilar_seele_web_cifra(&["--features", "cego"], &PERFIL_DA_PAGINA)
}

fn compilar_seele_web_cifra(features: &[&str], perfil: &[&str]) -> Result<Vec<u8>, String> {
    let construcao = raiz().join("target/pacote-web-build");
    rodar(
        cargo()
            .args([
                "build",
                "--locked",
                "--release",
                "-p",
                "seele-web-cifra",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .args(features)
            .args(perfil.iter().flat_map(|valor| ["--config", valor]))
            .arg("--target-dir")
            .arg(&construcao),
    )
    .map_err(|e| format!("o seele-web-cifra: {e}"))?;
    let caminho = construcao.join("wasm32-unknown-unknown/release/seele_web_cifra.wasm");
    std::fs::read(&caminho).map_err(|e| format!("{}: {e}", caminho.display()))
}

fn compilar_seele_web(features: &[&str]) -> Result<PathBuf, String> {
    let raiz = raiz();
    let construcao = raiz.join("target/pacote-web-build");
    rodar(
        cargo()
            .args([
                "build",
                "--locked",
                "--release",
                "-p",
                "seele-web",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .args(features)
            .args(
                PERFIL_DA_PAGINA
                    .iter()
                    .flat_map(|valor| ["--config", valor]),
            )
            .arg("--target-dir")
            .arg(&construcao),
    )
    .map_err(|e| format!("o seele-web sem a prova: {e}"))?;
    Ok(construcao.join("wasm32-unknown-unknown/release/seele_web.wasm"))
}

fn montar_e_conferir() -> Result<(PathBuf, Vec<String>), String> {
    let raiz = raiz();
    let sdk = crate::wasi_sdk::caminho_sem_baixar()?;
    // O da conta primeiro: o da página sai depois, no mesmo caminho.
    let wasm_da_conta = compilar_wasm_da_conta()?;
    let wasm = compilar_wasm_da_pagina()?;
    // O do cego antes do da cifra, pelo mesmo motivo.
    let wasm_do_cego = compilar_wasm_do_cego()?;
    let wasm_da_cifra = compilar_wasm_da_cifra()?;
    // O motor não tem `prova`: o `target/` de sempre, o mesmo do `xtask web`.
    rodar(
        cargo()
            .args([
                "build",
                "--locked",
                "--release",
                "-p",
                "seele-motor-web",
                "--target",
                "wasm32-wasip1",
            ])
            .env("WASI_SDK", &sdk),
    )
    .map_err(|e| format!("o motor: {e}"))?;

    let pasta = raiz.join("target/pacote-web");
    let _ = std::fs::remove_dir_all(&pasta);
    copiar_pasta(&raiz.join("apps/seele-app/ui"), &pasta)?;
    for (de, para) in [
        (wasm, "seele_web.wasm"),
        (
            raiz.join("target/wasm32-wasip1/release/seele_motor_web.wasm"),
            "seele_motor_web.wasm",
        ),
    ] {
        std::fs::copy(&de, pasta.join(para)).map_err(|e| format!("{}: {e}", de.display()))?;
    }
    std::fs::write(pasta.join("seele_web_conta.wasm"), &wasm_da_conta)
        .map_err(|e| format!("seele_web_conta.wasm: {e}"))?;
    std::fs::write(pasta.join("seele_web_cifra.wasm"), &wasm_da_cifra)
        .map_err(|e| format!("seele_web_cifra.wasm: {e}"))?;
    std::fs::write(pasta.join("seele_web_cego.wasm"), &wasm_do_cego)
        .map_err(|e| format!("seele_web_cego.wasm: {e}"))?;
    for nome in DA_ORIGEM {
        let de = raiz.join("apps/seele-app/web").join(nome);
        std::fs::copy(&de, pasta.join(nome)).map_err(|e| format!("{}: {e}", de.display()))?;
    }
    // 11. O serviço de contas, só na cópia: a `ui/` segue com as metas vazias.
    let servico = servico_da_pagina(&raiz, |nome| std::env::var(nome).ok())?;
    let index = pasta.join("index.html");
    let html = std::fs::read_to_string(&index).map_err(|e| format!("index.html: {e}"))?;
    std::fs::write(&index, preencher_o_servico(&html, &servico)?)
        .map_err(|e| format!("index.html: {e}"))?;
    eprintln!(
        "pacote-web: o serviço de contas da página é {}",
        servico.url
    );

    let congelados = std::fs::read_to_string(raiz.join("design/seele-tokens.css"))
        .map_err(|e| format!("design/seele-tokens.css: {e}"))?;
    let fronteira = std::fs::read_to_string(raiz.join("crates/seele-web/src/fronteira.rs"))
        .map_err(|e| format!("crates/seele-web/src/fronteira.rs: {e}"))?;
    let motivos = conferir(&pasta, &congelados, &exportacoes_da_prova(&fronteira));
    if motivos.is_empty() {
        versionar_recursos(&pasta)?;
    }
    Ok((pasta, motivos))
}

/// The desktop uses the same production module for personal WebRTC calls.
/// Build before invoking Tauri/Cargo; never recursively invoke Cargo in build.rs.
pub(crate) fn wasm_nativo() -> ExitCode {
    let preparar = || -> Result<(), String> {
        let raiz = raiz();
        let antes = crate::wasm_nativo::fontes(&raiz)?;
        let caminho = compilar_wasm_da_pagina()?;
        let bytes = std::fs::read(caminho).map_err(|e| e.to_string())?;
        let fronteira = std::fs::read_to_string(raiz.join("crates/seele-web/src/fronteira.rs"))
            .map_err(|e| e.to_string())?;
        let provas = exportacoes_da_prova(&fronteira);
        if !bytes.starts_with(b"\0asm")
            || provas.is_empty()
            || provas
                .iter()
                .any(|nome| bytes.windows(nome.len()).any(|b| b == nome.as_bytes()))
            || secoes_proprias(&bytes)?.iter().any(|nome| nome == "name")
        {
            return Err("o módulo nativo não é o WASM de produção".into());
        }
        if antes != crate::wasm_nativo::fontes(&raiz)? {
            return Err("as fontes mudaram durante a compilação; repita wasm-nativo".into());
        }
        let app = raiz.join("apps/seele-app");
        std::fs::write(app.join("ui/seele_web.wasm"), &bytes).map_err(|e| e.to_string())?;
        std::fs::write(
            app.join("wasm-nativo.sha256"),
            format!("{antes}\n{}\n", crate::wasm_nativo::soma(&bytes)),
        )
        .map_err(|e| e.to_string())?;
        crate::wasm_nativo::conferir(&raiz)?;
        eprintln!("wasm-nativo: {} bytes de produção conferidos", bytes.len());
        Ok(())
    };
    match preparar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wasm-nativo: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]
mod tests {
    use super::*;

    #[test]
    fn cache_de_uma_publicacao_nao_mistura_a_proxima() {
        let mut versoes = Vec::new();
        for versao in ["antiga", "nova"] {
            let pasta = pasta_nova(&format!("cache-{versao}"));
            std::fs::write(pasta.join("index.html"), "<!doctype html><link rel=\"stylesheet\" href=\"base.css\"><script src=\"app.js\"></script>").unwrap();
            std::fs::write(
                pasta.join("base.css"),
                format!("body {{ --versao: {versao}; }}"),
            )
            .unwrap();
            std::fs::write(pasta.join("app.js"), format!("window.versao = '{versao}'; window.recurso = fetch('motor.wasm').then(r => r.text()); window.worker = new Worker('worker.js'); window.worker.onmessage = e => window.trabalhador = e.data;")).unwrap();
            std::fs::write(pasta.join("worker.js"), format!("postMessage('{versao}')")).unwrap();
            std::fs::write(pasta.join("motor.wasm"), versao).unwrap();
            let hash = versionar_recursos(&pasta).unwrap();
            let html = std::fs::read_to_string(pasta.join("index.html")).unwrap();
            assert!(html.contains(&format!("app.js?v={hash}")));
            assert!(std::fs::read_to_string(pasta.join("app.js"))
                .unwrap()
                .contains(&format!("motor.wasm?v={hash}")));
            versoes.push(hash);
        }
        assert_eq!(versoes.len(), 2);
        assert_ne!(versoes.first(), versoes.get(1));
    }

    /// Uma pasta de teste nova, sob o `target/` deste crate.
    fn pasta_nova(nome: &str) -> PathBuf {
        let pasta = raiz().join("target/pacote-web-testes").join(nome);
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    const CONGELADOS: &str = ":root { --cor: #000; }\n";

    /// Um `.wasm` bem formado, com uma seção própria `nome` levando `conteudo`.
    fn wasm_com(nome: &str, conteudo: &[u8]) -> Vec<u8> {
        fn leb(mut valor: usize, saida: &mut Vec<u8>) {
            loop {
                let byte = u8::try_from(valor & 0x7f).unwrap();
                valor >>= 7;
                if valor == 0 {
                    saida.push(byte);
                    return;
                }
                saida.push(byte | 0x80);
            }
        }
        let mut corpo = Vec::new();
        leb(nome.len(), &mut corpo);
        corpo.extend_from_slice(nome.as_bytes());
        corpo.extend_from_slice(conteudo);
        let mut wasm = b"\0asm\x01\0\0\0\0".to_vec();
        leb(corpo.len(), &mut wasm);
        wasm.extend(corpo);
        wasm
    }
    const DA_PROVA: &[&str] = &["analisar_link_em", "json_do_cliente"];

    fn da_prova() -> Vec<String> {
        DA_PROVA.iter().map(|&n| n.to_owned()).collect()
    }

    /// O `index.html` de um pacote que sai: com o serviço de contas.
    const INDEX_BOM: &str = "<!doctype html>\
        <meta name=\"seele-servico-de-contas\" content=\"https://contas.exemplo\">\
        <meta name=\"seele-chave-do-servico\" content=\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\">\
        <script src=\"base.js\"></script>";

    /// Um pacote que sai: cada teste estraga uma coisa só.
    fn pacote_bom(nome: &str) -> PathBuf {
        let pasta = pasta_nova(nome);
        std::fs::write(pasta.join("index.html"), INDEX_BOM).unwrap();
        std::fs::write(pasta.join("tokens.css"), CONGELADOS).unwrap();
        std::fs::write(
            pasta.join("_headers"),
            "/\n  Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self' https:\n",
        )
        .unwrap();
        std::fs::write(
            pasta.join("ponte-web.js"),
            "const AINDA_A_FAZER = new Map([\n]);\n",
        )
        .unwrap();
        std::fs::write(
            pasta.join("seele_web.wasm"),
            wasm_com("nada", b"analisar_link"),
        )
        .unwrap();
        std::fs::write(
            pasta.join("seele_web_conta.wasm"),
            wasm_com("nada", b"conta_operar"),
        )
        .unwrap();
        std::fs::write(
            pasta.join("seele_web_cifra.wasm"),
            wasm_com("nada", b"nuvem_cifrar"),
        )
        .unwrap();
        std::fs::write(
            pasta.join("seele_web_cego.wasm"),
            wasm_com("nada", b"cego_operar nuvem_cifrar"),
        )
        .unwrap();
        std::fs::write(pasta.join("seele_motor_web.wasm"), b"\0asm\x01\0\0\0").unwrap();
        std::fs::write(pasta.join("404.html"), "<!doctype html><p>não existe</p>").unwrap();
        pasta
    }

    #[test]
    fn um_pacote_bom_sai() {
        let pasta = pacote_bom("bom");
        assert_eq!(
            conferir(&pasta, CONGELADOS, &da_prova()),
            Vec::<String>::new()
        );
    }

    /// Um estrago: o nome do caso, o que ele faz ao pacote bom e a frase que
    /// o motivo tem de trazer.
    type Estrago<'a> = (&'a str, &'a dyn Fn(&Path), &'a str);

    /// Cada regra, estragada sozinha, reprova com a frase dela.
    #[test]
    fn cada_regra_reprova_o_que_ela_guarda() {
        let casos: [Estrago<'_>; 28] = [
            (
                "tokens",
                &|p| std::fs::write(p.join("tokens.css"), ":root { --cor: #fff; }\n").unwrap(),
                "não são os congelados",
            ),
            (
                "inline",
                &|p| {
                    std::fs::write(p.join("_headers"), "/\n  Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; connect-src https:\n").unwrap()
                },
                "'unsafe-inline'",
            ),
            (
                "de-fora",
                &|p| {
                    let html = INDEX_BOM.replace("base.js", "https://cdn.exemplo/x.js");
                    std::fs::write(p.join("index.html"), html).unwrap()
                },
                "script de fora",
            ),
            (
                "a-fazer",
                &|p| {
                    std::fs::write(
                        p.join("ponte-web.js"),
                        "const AINDA_A_FAZER = new Map([\n  [\"connect\", TAREFA_34],\n]);\n",
                    )
                    .unwrap()
                },
                "1 comandos a fazer",
            ),
            (
                "prova",
                &|p| {
                    std::fs::write(
                        p.join("seele_web.wasm"),
                        wasm_com("nada", b"analisar_link_em"),
                    )
                    .unwrap()
                },
                "`analisar_link_em`, da `prova`",
            ),
            (
                "nomes",
                &|p| std::fs::write(p.join("seele_web.wasm"), wasm_com("name", b"\0")).unwrap(),
                "seção `name`",
            ),
            (
                "grande",
                &|p| {
                    let grande = vec![0_u8; TETO_DO_WASM_DA_PAGINA];
                    std::fs::write(p.join("seele_web.wasm"), wasm_com("nada", &grande)).unwrap()
                },
                "acima do teto",
            ),
            (
                "sem-motor",
                &|p| std::fs::remove_file(p.join("seele_motor_web.wasm")).unwrap(),
                "seele_motor_web.wasm",
            ),
            // A conta (C4) só no `.wasm` dela, com o teto dela.
            (
                "conta-na-pagina",
                &|p| {
                    std::fs::write(p.join("seele_web.wasm"), wasm_com("nada", b"conta_operar"))
                        .unwrap()
                },
                "vai só no `seele_web_conta.wasm`",
            ),
            (
                "conta-sem-feature",
                &|p| {
                    std::fs::write(p.join("seele_web_conta.wasm"), wasm_com("nada", b"\0")).unwrap()
                },
                "não saiu com a feature `conta`",
            ),
            (
                "sem-conta",
                &|p| std::fs::remove_file(p.join("seele_web_conta.wasm")).unwrap(),
                "não tem o `seele_web_conta.wasm`",
            ),
            (
                "conta-grande",
                &|p| {
                    let mut grande = vec![0_u8; TETO_DO_WASM_DA_CONTA];
                    grande.extend_from_slice(b"conta_operar");
                    std::fs::write(p.join("seele_web_conta.wasm"), wasm_com("nada", &grande))
                        .unwrap()
                },
                "`seele_web_conta.wasm` tem",
            ),
            // A cifra do grupo (N7) só no `.wasm` dela, com o teto dela.
            (
                "cifra-na-pagina",
                &|p| {
                    std::fs::write(p.join("seele_web.wasm"), wasm_com("nada", b"nuvem_cifrar"))
                        .unwrap()
                },
                "vai só no `seele_web_cifra.wasm`",
            ),
            (
                "sem-cifra",
                &|p| std::fs::remove_file(p.join("seele_web_cifra.wasm")).unwrap(),
                "não tem o `seele_web_cifra.wasm`",
            ),
            (
                "cifra-grande",
                &|p| {
                    let mut grande = vec![0_u8; TETO_DO_WASM_DA_CIFRA];
                    grande.extend_from_slice(b"nuvem_cifrar");
                    std::fs::write(p.join("seele_web_cifra.wasm"), wasm_com("nada", &grande))
                        .unwrap()
                },
                "`seele_web_cifra.wasm` tem",
            ),
            // O chaveiro cego (ADR 0076) só no `.wasm` dele, com o teto dele.
            (
                "cego-na-pagina",
                &|p| {
                    std::fs::write(p.join("seele_web.wasm"), wasm_com("nada", b"cego_operar"))
                        .unwrap()
                },
                "vai só no `seele_web_cego.wasm`",
            ),
            (
                "cego-na-cifra",
                &|p| {
                    std::fs::write(
                        p.join("seele_web_cifra.wasm"),
                        wasm_com("nada", b"nuvem_cifrar cego_operar"),
                    )
                    .unwrap()
                },
                "vai só no `seele_web_cego.wasm`",
            ),
            (
                "cego-sem-feature",
                &|p| {
                    std::fs::write(p.join("seele_web_cego.wasm"), wasm_com("nada", b"\0")).unwrap()
                },
                "não saiu com a feature `cego`",
            ),
            (
                "sem-cego",
                &|p| std::fs::remove_file(p.join("seele_web_cego.wasm")).unwrap(),
                "não tem o `seele_web_cego.wasm`",
            ),
            (
                "cego-grande",
                &|p| {
                    let mut grande = vec![0_u8; TETO_DO_WASM_DO_CEGO];
                    grande.extend_from_slice(b"cego_operar");
                    std::fs::write(p.join("seele_web_cego.wasm"), wasm_com("nada", &grande))
                        .unwrap()
                },
                "`seele_web_cego.wasm` tem",
            ),
            // Sem o `404.html` o Pages trata o pacote como SPA e responde a
            // qualquer caminho com o `index.html` e 200, sem a CSP da página
            // (as regras do `_headers` casam com o caminho pedido).
            (
                "sem-404",
                &|p| std::fs::remove_file(p.join("404.html")).unwrap(),
                "não tem `404.html`",
            ),
            (
                "404-com-script",
                &|p| {
                    std::fs::write(p.join("404.html"), "<script src=\"base.js\"></script>").unwrap()
                },
                "o `404.html` leva script",
            ),
            // 11. O serviço de contas (C4): a aba CONTA publicada dizia que
            // a conta não estava aqui porque ninguém preenchia a meta.
            (
                "servico-vazio",
                &|p| {
                    let html = INDEX_BOM.replace("https://contas.exemplo", "");
                    std::fs::write(p.join("index.html"), html).unwrap()
                },
                "sai sem o serviço de contas",
            ),
            (
                "servico-http",
                &|p| {
                    let html = INDEX_BOM.replace("https://contas.exemplo", "http://contas.exemplo");
                    std::fs::write(p.join("index.html"), html).unwrap()
                },
                "não é `https://` e um nome",
            ),
            (
                "sem-meta-do-servico",
                &|p| {
                    let html = INDEX_BOM.replace("seele-servico-de-contas", "outra-coisa");
                    std::fs::write(p.join("index.html"), html).unwrap()
                },
                "uma vez só, a `<meta name=\"seele-servico-de-contas\">`",
            ),
            (
                "chave-vazia",
                &|p| {
                    let html = INDEX_BOM.replace("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "");
                    std::fs::write(p.join("index.html"), html).unwrap()
                },
                "sem a chave do serviço de contas",
            ),
            (
                "csp-sem-servico",
                &|p| {
                    std::fs::write(p.join("_headers"), "/\n  Content-Security-Policy: default-src 'self'; script-src 'self'; connect-src 'self'\n").unwrap()
                },
                "não deixa a página falar com o serviço de contas",
            ),
            (
                "csp-do-index-sem-servico",
                &|p| {
                    std::fs::write(p.join("_headers"), "/\n  Content-Security-Policy: default-src 'self'; connect-src 'self' https:\n\n/index.html\n  Content-Security-Policy: default-src 'self'\n").unwrap()
                },
                "não deixa a página falar com o serviço de contas",
            ),
        ];
        for (nome, estragar, frase) in casos {
            let pasta = pacote_bom(nome);
            estragar(&pasta);
            let motivos = conferir(&pasta, CONGELADOS, &da_prova());
            assert!(
                motivos.len() == 1 && motivos.iter().all(|m| m.contains(frase)),
                "{nome}: esperava um motivo com «{frase}», veio {motivos:?}"
            );
        }
    }

    /// O `wasm-unsafe-eval` não é o `unsafe-eval`: a página compila o `.wasm`.
    #[test]
    fn o_wasm_unsafe_eval_nao_e_o_unsafe_eval() {
        let pasta = pacote_bom("wasm-unsafe-eval");
        assert!(conferir(&pasta, CONGELADOS, &da_prova()).is_empty());
    }

    /// As exportações da `prova` são lidas do `fronteira.rs` de verdade.
    #[test]
    fn as_exportacoes_da_prova_vem_da_fronteira() {
        let fronteira =
            std::fs::read_to_string(raiz().join("crates/seele-web/src/fronteira.rs")).unwrap();
        let lidas = exportacoes_da_prova(&fronteira);
        assert!(
            lidas.iter().any(|n| n == "analisar_link_em") && lidas.len() >= 5,
            "a leitura das exportações da `prova` ficou cega: {lidas:?}"
        );
        assert!(
            !lidas.iter().any(|n| n == "analisar_link"),
            "a função da página entrou na lista da `prova`: {lidas:?}"
        );
    }

    /// **O pacote de hoje, com a `ui/`, o `_headers` e os tokens de verdade**
    /// (e `.wasm` de mentira, que não se compilam num teste): ele sai. Até a
    /// Tarefa 2.6, só a ponte o segurava, com os comandos da sessão pelo
    /// navegador a fazer; hoje a ponte atende todos.
    #[test]
    fn hoje_o_pacote_sai() {
        let raiz = raiz();
        let pasta = pasta_nova("hoje");
        copiar_pasta(&raiz.join("apps/seele-app/ui"), &pasta).unwrap();
        for nome in DA_ORIGEM {
            std::fs::copy(raiz.join("apps/seele-app/web").join(nome), pasta.join(nome)).unwrap();
        }
        let index = pasta.join("index.html");
        let servico = servico_da_pagina(&raiz, |_| None).unwrap();
        let html = std::fs::read_to_string(&index).unwrap();
        std::fs::write(&index, preencher_o_servico(&html, &servico).unwrap()).unwrap();
        std::fs::write(pasta.join("seele_web.wasm"), b"\0asm\x01\0\0\0").unwrap();
        std::fs::write(
            pasta.join("seele_web_conta.wasm"),
            wasm_com("nada", b"conta_operar"),
        )
        .unwrap();
        std::fs::write(
            pasta.join("seele_web_cifra.wasm"),
            wasm_com("nada", b"nuvem_cifrar"),
        )
        .unwrap();
        std::fs::write(
            pasta.join("seele_web_cego.wasm"),
            wasm_com("nada", b"cego_operar nuvem_cifrar"),
        )
        .unwrap();
        std::fs::write(pasta.join("seele_motor_web.wasm"), b"\0asm\x01\0\0\0").unwrap();
        let congelados = std::fs::read_to_string(raiz.join("design/seele-tokens.css")).unwrap();
        let fronteira =
            std::fs::read_to_string(raiz.join("crates/seele-web/src/fronteira.rs")).unwrap();
        let motivos = conferir(&pasta, &congelados, &exportacoes_da_prova(&fronteira));
        assert!(
            motivos.is_empty(),
            "o pacote de hoje devia sair, e não sai: {motivos:?}"
        );
        let hash = versionar_recursos(&pasta).unwrap();
        for (arquivo, recurso) in [
            ("index.html", "celular-entrada.js"),
            ("voz-web.js", "seele_web.wasm"),
            ("conta-web.js", "seele_web_conta.wasm"),
            ("nuvem-web.js", "seele_web_cifra.wasm"),
            ("cego-web.js", "seele_web_cego.wasm"),
            ("index.html", "cego-web.js"),
            ("nuvem-web.js", "nuvem-cifra-worker.js"),
            ("voz-web.js", "voz-worklet.js"),
            ("mods-no-navegador.js", "seele_motor_web.wasm"),
            ("mods-no-navegador.js", "executor-de-mod.html"),
            // A Saira Condensed saiu com a pele da 0.19 (`d4854b4e`): a
            // Inter é a face de corpo agora.
            ("fontes.css", "fontes/inter-400.woff2"),
        ] {
            assert!(
                std::fs::read_to_string(pasta.join(arquivo))
                    .unwrap()
                    .contains(&format!("{recurso}?v={hash}")),
                "faltou versionar {arquivo}: {recurso}"
            );
        }
    }

    /// **A página publicada sai com o serviço oficial** (a pergunta do dono
    /// em 04/12/2026: «por que a conta não está disponível pra versão web?»).
    /// As metas da `ui/` seguem vazias (o app e as bancadas usam o mesmo
    /// arquivo), a cópia sai com `https://contas.seele.sh` e a chave de
    /// `ffea143d`, lidas do Rust, e a CSP do `_headers` de verdade deixa a
    /// página falar com o serviço.
    #[test]
    fn a_pagina_sai_com_o_servico_oficial() {
        let raiz = raiz();
        let servico = servico_da_pagina(&raiz, |_| None).unwrap();
        assert_eq!(
            servico,
            ServicoDaPagina {
                url: "https://contas.seele.sh".to_owned(),
                chave: "9HFhHCyXaS5h-siKS-QJtd4Sxlh9m9Rmwr7GWHfhcb8".to_owned(),
            }
        );
        let html = std::fs::read_to_string(raiz.join("apps/seele-app/ui/index.html")).unwrap();
        assert_eq!(
            conteudo_da_meta(&html, META_DO_SERVICO).as_deref(),
            Some("")
        );
        assert_eq!(conteudo_da_meta(&html, META_DA_CHAVE).as_deref(), Some(""));
        let cheio = preencher_o_servico(&html, &servico).unwrap();
        assert_eq!(
            conteudo_da_meta(&cheio, META_DO_SERVICO).as_deref(),
            Some("https://contas.seele.sh")
        );
        assert_eq!(
            conteudo_da_meta(&cheio, META_DA_CHAVE).as_deref(),
            Some("9HFhHCyXaS5h-siKS-QJtd4Sxlh9m9Rmwr7GWHfhcb8")
        );
        let cabecalhos = std::fs::read_to_string(raiz.join("apps/seele-app/web/_headers")).unwrap();
        let documento = politicas_do_documento(&cabecalhos);
        assert_eq!(
            documento.len(),
            2,
            "as regras `/` e `/index.html`: {documento:?}"
        );
        assert!(documento
            .iter()
            .all(|csp| csp_deixa_falar_com(csp, "https://contas.seele.sh")));
        // O `diagnostico-rede` tem a CSP dele, que não é a do documento.
        assert!(!csp_deixa_falar_com(
            "default-src 'self'; connect-src 'self' https://rendzvous.seele.sh",
            "https://contas.seele.sh"
        ));
        let pasta = pasta_nova("servico-oficial");
        std::fs::write(pasta.join("index.html"), &cheio).unwrap();
        assert_eq!(
            conferir_o_servico(&pasta.join("index.html"), &cabecalhos),
            Vec::<String>::new()
        );
        std::fs::write(pasta.join("index.html"), &html).unwrap();
        assert_eq!(
            conferir_o_servico(&pasta.join("index.html"), &cabecalhos).len(),
            2
        );
    }

    /// A variável passa à frente da constante, como no app; vazia, não.
    #[test]
    fn a_variavel_passa_a_frente_do_servico_oficial() {
        let raiz = raiz();
        let dada = |nome: &str| match nome {
            VARIAVEL_DO_SERVICO => Some("https://contas.outro.exemplo/".to_owned()),
            VARIAVEL_DA_CHAVE => Some("BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB".to_owned()),
            _ => None,
        };
        let servico = servico_da_pagina(&raiz, dada).unwrap();
        assert_eq!(servico.url, "https://contas.outro.exemplo");
        assert_eq!(servico.chave, "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB");
        let vazia = servico_da_pagina(&raiz, |_| Some("  ".to_owned())).unwrap();
        assert_eq!(vazia.url, "https://contas.seele.sh");
        for (nome, valor, frase) in [
            (
                VARIAVEL_DO_SERVICO,
                "http://127.0.0.1:8080",
                "tem de ser `https://`",
            ),
            (
                VARIAVEL_DO_SERVICO,
                "https://contas.exemplo/v1",
                "tem de ser `https://`",
            ),
            (
                VARIAVEL_DO_SERVICO,
                "https://a\"><script>",
                "tem de ser `https://`",
            ),
            (VARIAVEL_DA_CHAVE, "curta", "43 caracteres"),
        ] {
            let erro =
                servico_da_pagina(&raiz, |n| (n == nome).then(|| valor.to_owned())).unwrap_err();
            assert!(erro.contains(frase), "{valor}: {erro}");
        }
    }

    /// A leitura das constantes: um `Some` lido, um `None` e uma declaração
    /// repetida não dão texto; e a meta que não está lá (ou já cheia) recusa.
    #[test]
    fn a_leitura_do_servico_nao_fica_cega() {
        let declaracao = LUGAR_DA_CHAVE.1;
        assert_eq!(
            texto_da_constante(&format!("{declaracao}\n    Some(\"abc\");"), declaracao).as_deref(),
            Some("abc")
        );
        assert_eq!(
            texto_da_constante(&format!("{declaracao} None;"), declaracao),
            None
        );
        assert_eq!(
            texto_da_constante(
                &format!("{declaracao} Some(\"a\");\n{declaracao} Some(\"b\");"),
                declaracao
            ),
            None
        );
        let servico = ServicoDaPagina {
            url: "https://contas.exemplo".to_owned(),
            chave: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_owned(),
        };
        assert!(preencher_o_servico("<!doctype html>", &servico).is_err());
        assert!(preencher_o_servico(INDEX_BOM, &servico).is_err());
        assert_eq!(
            preencher_o_servico(
                "<meta name=\"seele-servico-de-contas\" content=\"\"><meta name=\"seele-chave-do-servico\" content=\"\">",
                &servico
            )
            .unwrap(),
            INDEX_BOM.replace("<!doctype html>", "").replace("<script src=\"base.js\"></script>", "")
        );
    }
}
