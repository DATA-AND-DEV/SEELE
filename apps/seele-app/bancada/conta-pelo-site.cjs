// **Criar a conta na página do site** (get.seele.sh/conta/; desenho da conta,
// decisão F com o acréscimo de 03/12/2026) num navegador de verdade, contra o
// `seele-contas` de verdade subido aqui, e depois **entrar** nela pela página
// do navegador e pelo app.
//
//     node apps/seele-app/bancada/conta-pelo-site.cjs <pasta do site> \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       target/wasm32-unknown-unknown/release/seele_web_conta.wasm [target/debug/seele-contas]
//
// O site é o repositório SEELE-SITE (ramo redesign-2026-12), montado aqui com
// `vite build` e o `VITE_SERVICO_DE_CONTAS` apontando para o serviço local. O
// `.wasm` que a página de criar usa é o que o site leva (`public/conta/`,
// copiado do SEELE com o manifesto): é a entrega que se prova. Os dois `.wasm`
// dos argumentos são os da página do navegador (o `cargo xtask web`, com a
// `prova`), para a parte de entrar, como na `conta-na-pagina.cjs`.
//
// O serviço sobe com `--correio registrar` e com `--origem` para as **duas**
// origens, como na produção (`docs/implantar-contas.md`): a do site e a da
// página do navegador.
//
// O que ela prova:
//
// 1. **criar no site**: e-mail, senha (a força recusa a curta e a viciada, e
//    a repetida tem de bater), as 24 palavras com «guardei», a conferência de
//    três palavras (uma errada é recusada e nada vai ao serviço), o aviso de
//    e-mail enviado; o link colado confirma e o fim diz para entrar no app ou
//    na página do navegador, com os dois botões;
// 2. **o site não guarda nada**: nem IndexedDB, nem `localStorage`, nem
//    `sessionStorage`; e a senha nunca vai ao serviço;
// 3. **entrar pela página do navegador**: a mesma pessoa, com a chave não
//    exportável, o código da conta, e as chaves antigas da página arquivadas;
// 4. **sair e entrar de novo** na mesma conta pela página;
// 5. **entrar pelo app** (com `SEELE_BANCADA_APP=1`): o teste
//    `crates/seele-core/tests/conta_criada_no_site.rs`, pelo `Conta::entrar`
//    de verdade, confere que a `identity.key` vira a das 24 palavras.
//
// Com `SEELE_CAPTURAS=<pasta>`, guarda as telas do fluxo em 1440×900 e
// 390×844 (só no chromium). Sai com 1 no primeiro caso que falhar.

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
// A origem da página do navegador vem do produto (`seele_proto::uri::ORIGEM_DO_NAVEGADOR`),
// lida do `uri.rs` como em `link-do-navegador.cjs`: escrita aqui, ela seria a segunda
// cópia que o guarda `a_origem_do_web_app_e_escrita_num_lugar_so` recusa.
const ORIGEM_DO_NAVEGADOR = /pub const ORIGEM_DO_NAVEGADOR: &str = "([^"]+)";/.exec(
  fs.readFileSync(path.join(__dirname, "../../../crates/seele-proto/src/uri.rs"), "utf8"),
)?.[1];
assert.ok(ORIGEM_DO_NAVEGADOR, "a ORIGEM_DO_NAVEGADOR não foi achada no uri.rs: a leitura desta bancada quebrou");
const { spawn, spawnSync } = require("node:child_process");
const engines = require("./playwright.cjs");

const raiz = path.resolve(__dirname, "../../..");
const ui = path.join(raiz, "apps/seele-app/ui");
const [pastaDoSite, caminhoDoWasm, caminhoDoWasmDaConta, binarioDoServico = path.join(raiz, "target/debug/seele-contas")] = process.argv.slice(2);
if (![pastaDoSite, caminhoDoWasm, caminhoDoWasmDaConta, binarioDoServico].every((c) => c && fs.existsSync(c))) {
  console.error("uso: node apps/seele-app/bancada/conta-pelo-site.cjs <pasta do site> <seele_web.wasm> <seele_web_conta.wasm> [seele-contas]");
  process.exit(2);
}
const capturas = process.env.SEELE_CAPTURAS || null;
if (capturas) fs.mkdirSync(capturas, { recursive: true });

const EMAIL = "lia@exemplo.com";
const SENHA = "Lia mora perto do Açude 7";

// ------------------------------------------------- os servidores locais

function servirPasta(pasta) {
  const tipos = { ".html": "text/html; charset=utf-8", ".js": "application/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png", ".ico": "image/x-icon", ".webp": "image/webp", ".mp4": "video/mp4" };
  const servidor = http.createServer((req, res) => {
    let nome = decodeURIComponent(req.url.split("?")[0]);
    if (nome.endsWith("/")) nome += "index.html";
    const arquivo = path.join(pasta, path.normalize(nome));
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      res.statusCode = 404;
      res.end("não há");
      return;
    }
    res.setHeader("Content-Type", tipos[path.extname(arquivo)] ?? "application/octet-stream");
    res.end(fs.readFileSync(arquivo));
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok({ servidor, porta: servidor.address().port })));
}

/** A aba CONTA da página do navegador, como na `conta-na-pagina.cjs`. */
function marcacaoDaConta() {
  const html = fs.readFileSync(path.join(ui, "index.html"), "utf8");
  const blocos = [...html.matchAll(/<!-- CONTA-WEB-INICIO -->([\s\S]*?)<!-- CONTA-WEB-FIM -->/g)].map((m) => m[1]);
  return blocos.filter((b) => !b.includes("<script")).join("\n");
}

function subirAPaginaDoNavegador() {
  let urlDoServico = "";
  const pagina = () => `<!doctype html><meta charset="utf-8"><title>conta</title>
<meta name="seele-servico-de-contas" content="${urlDoServico}">
<ul>${marcacaoDaConta()}</ul>
<script>
const PONTE_NO_LUGAR_DO_TAURI = true;
async function instanciarOWasmDaSessao() { return (await WebAssembly.instantiate(await (await fetch("/seele_web.wasm")).arrayBuffer(), {})).instance.exports; }
async function carregarOWasmDaPagina() { const bytes = await (await fetch("/seele_web.wasm")).arrayBuffer(); return { bytes, instancia: (await WebAssembly.instantiate(bytes, {})).instance }; }
function elemento(tag, classe, texto) { const n = document.createElement(tag); if (classe) n.className = classe; if (texto !== undefined) n.textContent = texto; return n; }
</script>
<script src="/frases.js"></script>
<script src="/identidade-web.js"></script>
<script src="/conta-web.js"></script>
<script>
document.addEventListener("DOMContentLoaded", () => {
  document.getElementById("secao-conta-web").addEventListener("click", () => { document.getElementById("painel-conta-web").hidden = false; });
});
</script>`;
  const servidor = http.createServer((req, res) => {
    const nome = req.url.split("?")[0].slice(1);
    if (nome === "seele_web_conta.wasm" || nome === "seele_web.wasm") {
      res.setHeader("Content-Type", "application/wasm");
      res.end(fs.readFileSync(nome === "seele_web.wasm" ? caminhoDoWasm : caminhoDoWasmDaConta));
      return;
    }
    if (["frases.js", "identidade-web.js", "conta-web.js"].includes(nome)) {
      res.setHeader("Content-Type", "application/javascript");
      res.end(fs.readFileSync(path.join(ui, nome)));
      return;
    }
    res.setHeader("Content-Type", "text/html; charset=utf-8");
    res.end(pagina());
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok({ servidor, porta: servidor.address().port, servico: (url) => { urlDoServico = url; } })));
}

async function subirOServico(origens, pasta) {
  const registro = path.join(pasta, "correio.log");
  const filho = spawn(binarioDoServico, [
    "--banco", path.join(pasta, "contas.db"),
    "--escuta", "127.0.0.1:0",
    "--url-publica", "http://contas.exemplo",
    ...origens.flatMap((o) => ["--origem", o]),
    "--correio", "registrar",
    "--registro", registro,
  ], { stdio: ["ignore", "ignore", "pipe"] });
  let saida = "";
  const endereco = await new Promise((ok, falha) => {
    const prazo = setTimeout(() => falha(new Error(`o seele-contas não disse onde ouve:\n${saida}`)), 15000);
    filho.stderr.on("data", (b) => {
      saida += b;
      const achado = saida.match(/ouvindo em (\S+)\r?\n/);
      if (achado) { clearTimeout(prazo); ok(achado[1]); }
    });
    filho.on("exit", (codigo) => falha(new Error(`o seele-contas saiu (${codigo}):\n${saida}`)));
  });
  return { filho, url: `http://${endereco}`, registro };
}

/** Os links de confirmação do registro do correio, em ordem (quoted-printable desfeito). */
function linksDoRegistro(registro) {
  const cru = fs.existsSync(registro) ? fs.readFileSync(registro, "utf8") : "";
  const linhas = cru.replace(/=\r?\n/g, "").replace(/=([0-9A-F]{2})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
  return [...new Set([...linhas.matchAll(/(http:\/\/contas\.exemplo\/confirmar\?token=[A-Za-z0-9_-]+)/g)].map((m) => m[1]))];
}

/** O link de confirmação que chegou depois dos `ja` que já havia. */
async function linkDeConfirmacao(registro, ja) {
  for (let i = 0; i < 150; i += 1) {
    const todos = linksDoRegistro(registro);
    if (todos.length > ja) return todos[todos.length - 1];
    await new Promise((ok) => setTimeout(ok, 100));
  }
  throw new Error("o e-mail de confirmação não chegou ao registro");
}

// ------------------------------------------------- a volta

async function capturar(pagina, nome) {
  if (!capturas) return;
  await pagina.screenshot({ path: path.join(capturas, nome), fullPage: false });
}

async function tudoQueAOrigemGuarda(pagina) {
  return pagina.evaluate(async () => {
    const partes = [];
    for (const { name, version } of await indexedDB.databases()) partes.push(`idb:${name}@${version}`);
    for (const area of [localStorage, sessionStorage]) for (let i = 0; i < area.length; i += 1) partes.push(area.key(i));
    return partes;
  });
}

/** Cria a conta no site. Devolve as 24 palavras que a página mostrou. */
async function criarNoSite(pagina, origemDoSite, servico, { prefixo, pedidosAoServico, email = EMAIL }) {
  await pagina.goto(`${origemDoSite}/conta/`);
  await pagina.waitForSelector(".criar-conta [data-passo], .criar-conta");
  await pagina.waitForSelector('.criar-conta[data-passo="dados"]');
  await capturar(pagina, `${prefixo}-1-dados.png`);
  const continuar = pagina.locator('.criar-conta button[type="submit"]');
  await pagina.fill('input[type="email"]', email);
  const [senha, repetida] = [pagina.locator('input[autocomplete="new-password"]').nth(0), pagina.locator('input[autocomplete="new-password"]').nth(1)];
  // A força: curta e viciada não passam.
  await senha.fill("curta");
  await repetida.fill("curta");
  assert.equal(await continuar.isDisabled(), true, "uma senha curta passou");
  await senha.fill("senha12345678");
  await repetida.fill("senha12345678");
  assert.equal(await continuar.isDisabled(), true, "uma senha viciada passou");
  await senha.fill(SENHA);
  await repetida.fill(`${SENHA}!`);
  assert.equal(await continuar.isDisabled(), true, "senhas diferentes passaram");
  await repetida.fill(SENHA);
  assert.match(await pagina.textContent(".criar-conta__forca"), /Boa|Forte/);
  await capturar(pagina, `${prefixo}-1-dados-preenchidos.png`);
  await continuar.click();

  await pagina.waitForSelector('.criar-conta[data-passo="palavras"]');
  const palavras = await pagina.$$eval(".criar-conta__palavras li", (lis) => lis.map((li) => li.lastChild.textContent.trim()));
  assert.equal(palavras.length, 24, "a página não mostrou 24 palavras");
  assert.match(await pagina.textContent(".criar-conta__alerta"), /quem as tiver vira você/);
  const guardei = pagina.getByRole("button", { name: "Guardei, continuar" });
  assert.equal(await guardei.isDisabled(), true, "deu para seguir sem marcar «anotei»");
  await capturar(pagina, `${prefixo}-2-palavras.png`);
  if (capturas) await pagina.screenshot({ path: path.join(capturas, `${prefixo}-2-palavras-inteira.png`), fullPage: true });
  await pagina.check(".criar-conta__marca input");
  await guardei.click();

  await pagina.waitForSelector('.criar-conta[data-passo="conferir"]');
  const posicoes = await pagina.$$eval("input[data-posicao]", (campos) => campos.map((c) => Number(c.dataset.posicao)));
  assert.equal(posicoes.length, 3, "a conferência não pede três palavras");
  // Uma errada: recusada, e nada vai ao serviço.
  const antes = pedidosAoServico.n;
  for (const [i, n] of posicoes.entries()) await pagina.fill(`input[data-posicao="${n}"]`, i === 0 ? palavras[n % 24] : palavras[n - 1]);
  await pagina.getByRole("button", { name: "Conferir e criar a conta" }).click();
  await pagina.waitForFunction(() => /não confere/.test(document.querySelector(".criar-conta__status").textContent));
  assert.equal(pedidosAoServico.n, antes, "uma palavra errada chegou ao serviço");
  await capturar(pagina, `${prefixo}-3-conferir-errada.png`);
  for (const n of posicoes) await pagina.fill(`input[data-posicao="${n}"]`, palavras[n - 1].toUpperCase());
  await capturar(pagina, `${prefixo}-3-conferir.png`);
  const linksAntes = linksDoRegistro(servico.registro).length;
  await pagina.getByRole("button", { name: "Conferir e criar a conta" }).click();

  await pagina.waitForSelector('.criar-conta[data-passo="email"]', { timeout: 60000 });
  assert.ok((await pagina.textContent(".criar-conta__painel")).includes(email), "o aviso não diz o e-mail");
  await capturar(pagina, `${prefixo}-4-email.png`);
  const link = await linkDeConfirmacao(servico.registro, linksAntes);
  await pagina.fill('input[type="url"]', link);
  await pagina.getByRole("button", { name: "Confirmar", exact: true }).click();

  await pagina.waitForSelector('.criar-conta[data-passo="pronto"]');
  assert.match(await pagina.textContent(".criar-conta__fim"), /entre no app ou em seele\.sh com seu e-mail e senha/);
  assert.equal(await pagina.getAttribute('.criar-conta__painel--fim a.pb-botao--principal', "href"), `https://${ORIGEM_DO_NAVEGADOR}/`);
  assert.equal(await pagina.getAttribute('.criar-conta__painel--fim a:not(.pb-botao--principal)', "href"), "/downloads/");
  await capturar(pagina, `${prefixo}-5-pronto.png`);
  assert.deepEqual(await tudoQueAOrigemGuarda(pagina), [], "o site guardou algo na origem");
  return palavras;
}

async function entrarPelaAba(pagina, { lembrar = false } = {}) {
  if (await pagina.evaluate(() => document.getElementById("painel-conta-web").hidden)) {
    await pagina.click("#secao-conta-web");
    await pagina.waitForSelector("#painel-conta-web:not([hidden])");
  }
  await pagina.fill("#conta-web-email", EMAIL);
  await pagina.fill("#conta-web-senha", SENHA);
  if (lembrar) await pagina.check("#conta-web-lembrar");
  await pagina.click("#conta-web-entrar");
  await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 60000 });
}

async function rodar(motor, tipo, contexto) {
  const { origemDoSite, origemDoNavegador, servico } = contexto;
  const navegador = await tipo.launch({ headless: true });
  try {
    const telas = motor === "chromium" && capturas
      ? [["desktop", { width: 1440, height: 900 }], ["celular", { width: 390, height: 844 }]]
      : [["desktop", { width: 1440, height: 900 }]];
    let palavras = null;
    for (const [nome, viewport] of telas) {
      const ctx = await navegador.newContext({ viewport, deviceScaleFactor: nome === "celular" ? 2 : 1 });
      const pedidosAoServico = { n: 0 };
      const pagina = await ctx.newPage();
      const erros = [];
      pagina.on("pageerror", (e) => erros.push(String(e)));
      const senhasNoFio = [];
      pagina.on("request", (pedido) => {
        if (!pedido.url().startsWith(servico.url)) return;
        if (pedido.method() === "POST") pedidosAoServico.n += 1;
        if ((pedido.postData() ?? "").includes(SENHA)) senhasNoFio.push(pedido.url());
      });
      // A segunda volta (o celular) cria outra conta, com outro e-mail, para
      // desenhar as telas; a conta da bancada é a da primeira.
      if (palavras) {
        await criarNoSite(pagina, origemDoSite, servico, { prefixo: `${motor}-${nome}`, pedidosAoServico, email: "lia.celular@exemplo.com" });
        assert.deepEqual(senhasNoFio, [], `${motor}: a senha foi ao serviço`);
        assert.deepEqual(erros, [], `${motor}: erros na página do site`);
        await ctx.close();
        continue;
      }
      palavras = await criarNoSite(pagina, origemDoSite, servico, { prefixo: `${motor}-${nome}`, pedidosAoServico });
      assert.deepEqual(senhasNoFio, [], `${motor}: a senha foi ao serviço`);
      assert.deepEqual(erros, [], `${motor}: erros na página do site`);
      await ctx.close();
    }

    // Entrar pela página do navegador: a mesma pessoa, a chave não exportável.
    const ctx = await navegador.newContext();
    const pagina = await ctx.newPage();
    const erros = [];
    pagina.on("pageerror", (e) => erros.push(String(e)));
    await pagina.goto(origemDoNavegador);
    const antes = await pagina.evaluate(async () => ({ codigo: await meuCodigoPessoalWeb(), publica: (await identidadePessoalDaOrigem()).publica }));
    await pagina.click("#secao-conta-web");
    await pagina.waitForSelector("#painel-conta-web:not([hidden])");
    assert.equal(await pagina.getAttribute("#conta-web-criar", "href"), "https://get.seele.sh/conta/", `${motor}: a aba não leva a criar no site`);
    await entrarPelaAba(pagina);
    const codigo = await pagina.evaluate(() => meuCodigoPessoalWeb());
    assert.notEqual(codigo, antes.codigo, `${motor}: o código não virou o da conta`);
    const chave = await pagina.evaluate(async () => {
      const { chave } = await identidadePessoalDoNavegador();
      let exportavel = true;
      try { await crypto.subtle.exportKey("pkcs8", chave.privateKey); } catch { exportavel = false; }
      return { exportavel };
    });
    assert.equal(chave.exportavel, false, `${motor}: a chave da conta é exportável`);
    const arquivada = await pagina.evaluate(async () => (await contaDaPagina().arquivo()).find((c) => c.id === "pessoal")?.registro?.publica ?? null);
    assert.deepEqual(arquivada, antes.publica, `${motor}: a identidade antiga da página não foi para o arquivo`);
    if (!contexto.codigo) contexto.codigo = codigo;
    assert.equal(codigo, contexto.codigo, `${motor}: outra pessoa que a da primeira volta`);

    // Sair e entrar de novo na mesma conta.
    await pagina.click("#conta-web-sair");
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), antes.codigo, `${motor}: sair não voltou à pessoa da página`);
    await entrarPelaAba(pagina);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), codigo, `${motor}: entrar de novo deu outra pessoa`);
    assert.deepEqual(erros, [], `${motor}: erros na página do navegador`);
    await ctx.close();
    console.log(`conta-pelo-site (${motor}): criou no site, entrou, saiu e entrou de novo como ${codigo}`);
    return { palavras, codigo };
  } finally {
    await navegador.close();
  }
}

function montarOSite(destino, servico) {
  const montou = spawnSync("npx", ["vite", "build", "--outDir", destino, "--emptyOutDir"], {
    cwd: pastaDoSite,
    env: { ...process.env, VITE_SERVICO_DE_CONTAS: servico },
    encoding: "utf8",
  });
  if (montou.status !== 0) throw new Error(`o vite build do site falhou:\n${montou.stdout}\n${montou.stderr}`);
}

function entrarPeloApp({ url, palavras, codigo }) {
  const corrida = spawnSync("cargo", ["test", "-p", "seele-core", "--test", "conta_criada_no_site", "--", "--ignored", "--nocapture"], {
    cwd: raiz,
    env: {
      ...process.env,
      SEELE_BANCADA_CONTAS: url,
      SEELE_BANCADA_EMAIL: EMAIL,
      SEELE_BANCADA_SENHA: SENHA,
      SEELE_BANCADA_PALAVRAS: palavras.join(" "),
      SEELE_BANCADA_CODIGO: codigo,
    },
    encoding: "utf8",
  });
  if (corrida.status !== 0) throw new Error(`a perna do app falhou:\n${corrida.stdout}\n${corrida.stderr}`);
  const linha = corrida.stdout.split("\n").find((l) => l.includes("conta-criada-no-site (app)"));
  assert.ok(linha, `o teste do app não rodou:\n${corrida.stdout}`);
  console.log(linha.trim());
}

(async () => {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "conta-pelo-site-"));
  const montagem = path.join(pasta, "site");
  const site = await servirPasta(montagem);
  const paginaDoNavegador = await subirAPaginaDoNavegador();
  const origemDoSite = `http://127.0.0.1:${site.porta}`;
  const origemDoNavegador = `http://127.0.0.1:${paginaDoNavegador.porta}`;
  const servico = await subirOServico([origemDoSite, origemDoNavegador], pasta);
  paginaDoNavegador.servico(servico.url);
  try {
    montarOSite(montagem, servico.url);
    const contexto = { origemDoSite, origemDoNavegador, servico, codigo: null };
    const motores = (process.env.SEELE_MOTORES || "chromium,webkit").split(",");
    // A conta é uma só: o primeiro motor a cria no site; os outros abrem o
    // site e entram nela pela página do navegador.
    let feito = null;
    for (const motor of motores) feito = await rodarMotor(motor, contexto, feito);
    if (process.env.SEELE_BANCADA_APP === "1") entrarPeloApp({ url: servico.url, palavras: feito.palavras, codigo: feito.codigo });
    else console.log("conta-pelo-site: a perna do app não rodou (SEELE_BANCADA_APP=1 para rodar)");
  } finally {
    servico.filho.kill();
    site.servidor.close();
    paginaDoNavegador.servidor.close();
  }
})().catch((falha) => {
  console.error("conta-pelo-site: FALHOU");
  console.error(falha);
  process.exit(1);
});

/** A primeira volta cria no site; as seguintes (outros motores) só entram. */
async function rodarMotor(motor, contexto, feito) {
  const tipo = engines[motor]();
  if (!feito) return rodar(motor, tipo, contexto);
  const navegador = await tipo.launch({ headless: true });
  try {
    const ctx = await navegador.newContext();
    const pagina = await ctx.newPage();
    const erros = [];
    pagina.on("pageerror", (e) => erros.push(String(e)));
    // O site abre e desenha no motor também.
    await pagina.goto(`${contexto.origemDoSite}/conta/`);
    await pagina.waitForSelector('.criar-conta[data-passo="dados"]');
    await pagina.goto(contexto.origemDoNavegador);
    await entrarPelaAba(pagina);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), feito.codigo, `${motor}: entrou noutra pessoa`);
    await pagina.click("#conta-web-sair");
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    await entrarPelaAba(pagina);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), feito.codigo, `${motor}: entrar de novo deu outra pessoa`);
    assert.deepEqual(erros, [], `${motor}: erros na página`);
    console.log(`conta-pelo-site (${motor}): entrou, saiu e entrou de novo como ${feito.codigo}`);
    return feito;
  } finally {
    await navegador.close();
  }
}
