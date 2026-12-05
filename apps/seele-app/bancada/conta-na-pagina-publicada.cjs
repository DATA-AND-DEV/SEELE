// **A página publicada entra na conta** (04/12/2026): o roteiro de ponta a
// ponta da pergunta do dono, «por que a conta não está disponível pra versão
// web?». Até a 2.0.2 a página publicada saía com a `<meta name="seele-servico-de-contas">`
// vazia, e a aba CONTA dizia que a conta ainda não estava aqui; desde então o
// `cargo xtask pacote-web` a preenche com `https://contas.seele.sh`.
//
//     cargo xtask pacote-web          # o pacote, como vai à origem
//     cargo build -p seele-contas
//     PLAYWRIGHT=… node apps/seele-app/bancada/conta-na-pagina-publicada.cjs \
//       target/pacote-web [target/debug/seele-contas]
//
// O pacote é servido **como está**, com os cabeçalhos do `_headers` dele (a
// CSP de produção) e a meta apontando para `https://contas.seele.sh`; o
// navegador é que leva cada pedido a esse endereço para um `seele-contas` de
// verdade subido aqui (`--origem` igual à origem da página). Nenhum pedido sai
// da máquina: tudo o que não é a página nem o serviço é recusado e anotado. Só
// no Chromium, porque é nele que o Playwright responde o preflight do CORS sem
// rede (no WebKit ele poderia ir ao serviço de verdade).
//
// A conta é criada pela API com o `seele_web_conta.wasm` do próprio pacote (o
// `criar`, como a página do site), e recebe o perfil como o app 2.0.3 o grava:
// a foto e a capa em GIF animado de alguns MiB, seladas no cofre
// (`PUT /v1/imagens/{id}`), o `perfil_completo` com a Prisma, um servidor e
// um amigo na lista.
//
// O que ele prova:
//
// 0. **o pacote é o oficial**: as metas trazem `https://contas.seele.sh` e a
//    chave de `ffea143d`, e a CSP do documento deixa falar com o serviço;
// 1. **antes**: o mesmo pacote com as metas vazias (a página publicada da 2.0.0 e da
//    2.0.1) diz «A conta ainda não está disponível nesta página», com o botão
//    de entrar desligado;
// 2. **entrar pela aba CONTA**, como a pessoa: o código da página vira o da
//    conta, o servidor e o amigo da conta aparecem, nenhum erro na página;
// 3. **lembrar neste navegador** e recarregar volta à conta;
// 4. **sair** volta à pessoa da página.
//
// Não roda no CI (`SEM_LUGAR` do `xtask/src/check_runtime.rs`): precisa do
// pacote inteiro, com o motor do wasi-sdk. Com `SEELE_CAPTURAS=<pasta>`, guarda
// as telas. Sai com 1 no primeiro caso que falhar.

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { createHash, webcrypto } = require("node:crypto");
const { spawn, execFileSync } = require("node:child_process");
const engines = require("./playwright.cjs");

const raiz = path.resolve(__dirname, "../../..");
const [pastaDoPacote, binarioDoServico = path.join(raiz, "target/debug/seele-contas")] = process.argv.slice(2);
if (![pastaDoPacote, binarioDoServico].every((c) => c && fs.existsSync(c)) || !fs.existsSync(path.join(pastaDoPacote ?? "", "index.html"))) {
  console.error("uso: node apps/seele-app/bancada/conta-na-pagina-publicada.cjs <target/pacote-web> [seele-contas]  (cargo xtask pacote-web; cargo build -p seele-contas)");
  process.exit(2);
}
const capturas = process.env.SEELE_CAPTURAS || null;
if (capturas) fs.mkdirSync(capturas, { recursive: true });

/** O serviço oficial, lido do Rust (o mesmo que o `pacote-web` lê). */
const SERVICO_OFICIAL = /pub const URL_PADRAO: &str = "([^"]+)";/.exec(fs.readFileSync(path.join(raiz, "crates/seele-core/src/conta/mod.rs"), "utf8"))?.[1];
const CHAVE_OFICIAL = /pub const CHAVE_DO_SERVICO_OFICIAL: Option<&str> =\s*Some\("([^"]+)"\);/.exec(fs.readFileSync(path.join(raiz, "crates/seele-proto/src/credencial_premium.rs"), "utf8"))?.[1];
assert.ok(SERVICO_OFICIAL && CHAVE_OFICIAL, "não achei o serviço oficial no Rust: a leitura deste roteiro quebrou");

const EMAIL = "dona@exemplo.com";
const SENHA = "Açaí na praça, a página publicada";
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const aleatorio = (n) => webcrypto.getRandomValues(new Uint8Array(n));
const sha = (dados) => createHash("sha256").update(dados).digest("hex");

// ------------------------------------------------- o .wasm da conta do pacote

const operar = (() => {
  const { exports: e } = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(path.join(pastaDoPacote, "seele_web_conta.wasm"))), {});
  assert.equal(typeof e.conta_operar, "function", "o seele_web_conta.wasm do pacote não tem a conta_operar");
  return (pedido) => {
    const bytes = new TextEncoder().encode(JSON.stringify(pedido));
    const p = e.alocar(bytes.length);
    new Uint8Array(e.memory.buffer).set(bytes, p);
    try { e.conta_operar(p, bytes.length); } finally { e.liberar(p, bytes.length); }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer).slice(e.saida_ptr(), e.saida_ptr() + e.saida_len())));
  };
})();

// ------------------------------------------------- um GIF animado grande

/**
 * Um GIF animado de `quadros` quadros w × h, **sem compressão** (o LZW só com
 * literais de 9 bits, um «limpar» a cada 253): o tamanho é o que se pede, como
 * o de um GIF de verdade que o app guarda inteiro. O mesmo do roteiro do
 * Perfil do site (`testes/ponta-a-ponta/perfil-dono.mjs`, SEELE-SITE).
 */
function gifAnimado(w, h, quadros) {
  const partes = [Buffer.from("GIF89a"), Buffer.from([w & 255, w >> 8, h & 255, h >> 8, 0xf7, 0, 0])];
  const paleta = Buffer.alloc(768);
  for (let i = 0; i < 256; i++) paleta.set([i, (i * 3) & 255, 255 - i], i * 3);
  partes.push(paleta, Buffer.from([0x21, 0xff, 11, ...Buffer.from("NETSCAPE2.0"), 3, 1, 0, 0, 0]));
  for (let q = 0; q < quadros; q++) {
    const pixels = new Uint8Array(w * h);
    for (let i = 0; i < pixels.length; i += 65_536) webcrypto.getRandomValues(pixels.subarray(i, i + 65_536));
    const faixa = Math.floor((q / quadros) * w);
    for (let y = 0; y < h; y++) pixels.fill(255, y * w + faixa, y * w + Math.min(w, faixa + Math.ceil(w / 8)));
    const bytes = [];
    let acumulado = 0, bits = 0;
    const codigo = (c) => { acumulado |= c << bits; bits += 9; while (bits >= 8) { bytes.push(acumulado & 255); acumulado >>= 8; bits -= 8; } };
    for (let i = 0; i < pixels.length; i++) { if (i % 253 === 0) codigo(256); codigo(pixels[i]); }
    codigo(257);
    if (bits > 0) bytes.push(acumulado & 255);
    partes.push(Buffer.from([0x21, 0xf9, 4, 0, 8, 0, 0, 0, 0x2c, 0, 0, 0, 0, w & 255, w >> 8, h & 255, h >> 8, 0, 8]));
    for (let i = 0; i < bytes.length; i += 255) { const bloco = bytes.slice(i, i + 255); partes.push(Buffer.from([bloco.length, ...bloco])); }
    partes.push(Buffer.from([0]));
  }
  partes.push(Buffer.from([0x3b]));
  return new Uint8Array(Buffer.concat(partes));
}

// ------------------------------------------------- a página, como a origem a serve

/** As regras do `_headers`: `[caminho, [[nome, valor]…]]`. */
function regrasDoCabecalho(texto) {
  const regras = [];
  for (const linha of texto.split("\n")) {
    if (!linha.trim() || linha.trim().startsWith("#")) continue;
    if (!/^\s/.test(linha)) { regras.push([linha.trim(), []]); continue; }
    const [nome, ...resto] = linha.trim().split(":");
    regras.at(-1)?.[1].push([nome.trim(), resto.join(":").trim()]);
  }
  return regras;
}

function servirOPacote(pasta, { metasVazias = false } = {}) {
  const tipos = { ".html": "text/html; charset=utf-8", ".js": "application/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".webmanifest": "application/manifest+json", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png", ".ico": "image/x-icon", ".webp": "image/webp", ".gif": "image/gif", ".mp3": "audio/mpeg", ".ogg": "audio/ogg" };
  const regras = regrasDoCabecalho(fs.readFileSync(path.join(pasta, "_headers"), "utf8"));
  const servidor = http.createServer((req, res) => {
    const pedido = decodeURIComponent(req.url.split("?")[0]);
    for (const [caminho, cabecalhos] of regras) {
      if (caminho === "/*" || caminho === pedido) for (const [nome, valor] of cabecalhos) res.setHeader(nome, valor);
    }
    const nome = pedido === "/" ? "/index.html" : pedido;
    const arquivo = path.join(pasta, path.normalize(nome));
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      res.statusCode = 404;
      res.end(fs.readFileSync(path.join(pasta, "404.html")));
      return;
    }
    res.setHeader("Content-Type", tipos[path.extname(arquivo)] ?? "application/octet-stream");
    let corpo = fs.readFileSync(arquivo);
    if (metasVazias && nome === "/index.html") {
      corpo = corpo.toString("utf8").replace(/(<meta name="seele-(?:servico-de-contas|chave-do-servico)" content=")[^"]*(">)/g, "$1$2");
    }
    res.end(corpo);
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok({ servidor, origem: `http://127.0.0.1:${servidor.address().port}` })));
}

// ------------------------------------------------- o serviço de contas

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

async function api(servico, metodo, caminho, { corpo, sessao, bytes } = {}) {
  const headers = {};
  if (corpo !== undefined) headers["content-type"] = "application/json";
  if (bytes) headers["content-type"] = "application/octet-stream";
  if (sessao) headers.authorization = `Bearer ${sessao}`;
  const r = await fetch(`${servico.url}${caminho}`, { method: metodo, headers, body: bytes ?? (corpo === undefined ? undefined : JSON.stringify(corpo)) });
  const texto = await r.text();
  return { status: r.status, corpo: texto ? JSON.parse(texto) : null };
}

async function tokenDoCorreio(servico) {
  for (let i = 0; i < 100; i += 1) {
    const cru = fs.existsSync(servico.registro) ? fs.readFileSync(servico.registro, "utf8") : "";
    const linhas = cru.replace(/=\r?\n/g, "").replace(/=([0-9A-F]{2})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
    const todos = [...linhas.matchAll(/confirmar\?token=([A-Za-z0-9_-]+)/g)].map((m) => m[1]);
    if (todos.length > 0) return todos.at(-1);
    await new Promise((ok) => setTimeout(ok, 100));
  }
  throw new Error("o e-mail de confirmação não chegou ao registro");
}

/** A conta da dona, criada e com o perfil gravado como o app 2.0.3 grava. */
async function criarAContaComOPerfil(servico) {
  const identidade = b64(aleatorio(32));
  const { corpo: { desafio } } = await api(servico, "POST", "/v1/desafio", { corpo: {} });
  const criada = operar({ acao: "criar", identidade, email: EMAIL, senha: SENHA, desafio, acaso: b64(aleatorio(28)) });
  assert.equal(criada.erro, undefined, JSON.stringify(criada));
  const criou = await api(servico, "POST", "/v1/contas", { corpo: criada.pedido });
  assert.ok([200, 201].includes(criou.status), `criar: ${criou.status} ${JSON.stringify(criou.corpo)}`);
  assert.equal((await api(servico, "POST", "/v1/confirmar", { corpo: { token: await tokenDoCorreio(servico) } })).status, 200);

  const { corpo: { sal } } = await api(servico, "POST", "/v1/sal", { corpo: { email: EMAIL } });
  const { auth } = operar({ acao: "derivar", senha: SENHA, sal });
  const entrou = await api(servico, "POST", "/v1/entrar", { corpo: { email: EMAIL, auth, aparelho: "SEELE 2.0.3 (roteiro)" } });
  assert.equal(entrou.status, 200, JSON.stringify(entrou.corpo));
  const sessao = entrou.corpo.sessao;
  const foto = gifAnimado(320, 320, 24);
  const capa = gifAnimado(640, 360, 6);
  const subir = async (dados) => {
    const selada = operar({ acao: "imagem_selar", identidade, bytes: b64(dados), tipo: "image/gif", acaso: b64(aleatorio(12)) });
    assert.equal(selada.erro, undefined, JSON.stringify(selada).slice(0, 200));
    const id = b64(aleatorio(32));
    const subiu = await api(servico, "PUT", `/v1/imagens/${id}`, { sessao, bytes: Buffer.from(selada.cifrado, "base64url") });
    assert.equal(subiu.status, 200, `PUT imagem: ${subiu.status} ${JSON.stringify(subiu.corpo)}`);
    return { id, tipo: "image/gif", bytes: dados.length, sha256: sha(dados) };
  };
  let lista = null;
  for (const conteudo of [
    { tipo: "perfil_completo", revisao: 7, nome_exibido: "Dona do SEELE", pronomes: "ela/dela", status: "na página publicada", bio: "Perfil gravado como o app 2.0.3 grava.", cor: "#b48cff", efeito: "Prisma", foto: await subir(foto), capa: await subir(capa) },
    { tipo: "perfil", nome: "Dona do SEELE", avatar: null, banner: null },
    { tipo: "servidor", chave: "TAVERNA-1", nome: "Taverna", endereco: "#TAVERNA-1", hospedado_em: "PC da sala" },
    { tipo: "amigo", codigo: "ANA", nome: "Ana", e_ponte: false },
  ]) {
    const mudou = operar({ acao: "listas_mudar", identidade, lista, conteudo, agora_ms: Date.now(), aparelho: "SEELE 2.0.3" });
    assert.equal(mudou.erro, undefined, `${conteudo.tipo}: ${JSON.stringify(mudou)}`);
    lista = mudou.lista;
  }
  let envio = operar({ acao: "listas_enviar", identidade, lista, acaso: b64(aleatorio(12 * 8)) });
  if (envio.erro === "acaso-curto") envio = operar({ acao: "listas_enviar", identidade, lista, acaso: b64(aleatorio(envio.precisa)) });
  assert.equal(envio.erro, undefined, JSON.stringify(envio));
  const gravou = await api(servico, "POST", "/v1/listas", { corpo: envio.pedido, sessao });
  assert.equal(gravou.status, 200, JSON.stringify(gravou.corpo));
  return { publica: Buffer.from(criada.pedido.chave_publica, "base64url"), foto: foto.length, capa: capa.length };
}

// ------------------------------------------------- a volta, no navegador

/** Leva cada pedido ao serviço oficial para o local; recusa e anota o resto. */
async function encaminhar(ctx, origensDaPagina, servico, fora) {
  await ctx.route("**/*", async (rota) => {
    try {
      const url = new URL(rota.request().url());
      if (origensDaPagina.includes(url.origin)) return await rota.continue();
      if (url.origin === SERVICO_OFICIAL) {
        const resposta = await rota.fetch({ url: `${servico.url}${url.pathname}${url.search}` });
        return await rota.fulfill({ response: resposta });
      }
      fora.push(url.href);
      return await rota.abort();
    } catch (falha) {
      // A página fica num `/v1/eventos` longo, e o contexto pode fechar com
      // ele no meio: não há mais a quem responder. Sem isto, a rejeição
      // derrubava o Node depois do «ok» (como na `conta-traz-tudo`).
      if (!/disposed|has been closed/i.test(String(falha))) throw falha;
    }
  });
}

async function abrirAAbaConta(pagina) {
  await pagina.waitForFunction(() => typeof abrirServer === "function" && document.getElementById("secao-conta-web"));
  await pagina.evaluate(() => abrirServer("tela-boot"));
  await pagina.click("#secao-conta-web");
  await pagina.waitForSelector("#painel-conta-web:not([hidden])");
}

async function entrarPelaAba(pagina, { lembrar = false } = {}) {
  await pagina.fill("#conta-web-email", EMAIL);
  await pagina.fill("#conta-web-senha", SENHA);
  if (lembrar) await pagina.check("#conta-web-lembrar");
  await pagina.click("#conta-web-entrar");
  await pagina.waitForFunction(() => !document.getElementById("conta-web-entrar").disabled
    && !/Abrindo/.test(document.getElementById("conta-web-status").textContent), null, { timeout: 90000 });
}

async function retrato(pagina, nome) {
  if (capturas) await pagina.screenshot({ path: path.join(capturas, `${nome}.png`) });
}

(async () => {
  // 0. O pacote é o oficial.
  const index = fs.readFileSync(path.join(pastaDoPacote, "index.html"), "utf8");
  assert.ok(index.includes(`<meta name="seele-servico-de-contas" content="${SERVICO_OFICIAL}">`), "o pacote não saiu com o serviço de contas oficial");
  assert.ok(index.includes(`<meta name="seele-chave-do-servico" content="${CHAVE_OFICIAL}">`), "o pacote não saiu com a chave do serviço oficial");
  const csp = regrasDoCabecalho(fs.readFileSync(path.join(pastaDoPacote, "_headers"), "utf8"))
    .filter(([caminho]) => caminho === "/" || caminho === "/index.html")
    .flatMap(([, cabecalhos]) => cabecalhos.filter(([nome]) => /^content-security-policy$/i.test(nome)).map(([, valor]) => valor));
  assert.equal(csp.length, 2, "as CSP do documento");
  for (const politica of csp) assert.match(politica, /connect-src [^;]*(https:|https:\/\/contas\.seele\.sh)/, `a CSP não deixa falar com o serviço: ${politica}`);
  console.log(`conta-na-pagina-publicada: o pacote traz ${SERVICO_OFICIAL} e a chave oficial`);

  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "conta-na-pagina-publicada-"));
  const publicada = await servirOPacote(path.resolve(pastaDoPacote));
  const antiga = await servirOPacote(path.resolve(pastaDoPacote), { metasVazias: true });
  const servico = await subirOServico([publicada.origem], pasta);
  const fora = [];
  const navegador = await engines.chromium().launch({ headless: true });
  try {
    // O CORS do serviço, direto nele: o Playwright responde o preflight dos
    // pedidos que encaminha e não cobra o `Access-Control-Allow-Origin` da
    // resposta, então a volta no navegador não o prova (quem prova a recusa
    // de outra origem pela página é a `conta-na-pagina.cjs`).
    for (const [origem, deixa] of [[publicada.origem, true], [antiga.origem, false]]) {
      const r = await fetch(`${servico.url}/v1/sal`, { method: "OPTIONS", headers: { origin: origem, "access-control-request-method": "POST", "access-control-request-headers": "content-type" } });
      assert.equal(r.headers.get("access-control-allow-origin") === origem, deixa, `o CORS do serviço para ${origem}: ${r.status} ${r.headers.get("access-control-allow-origin")}`);
    }
    const conta = await criarAContaComOPerfil(servico);
    console.log(`conta-na-pagina-publicada: a conta tem foto de ${conta.foto} e capa de ${conta.capa} bytes (GIF)`);
    assert.ok(conta.foto > 2_000_000 && conta.capa > 1_000_000, "os GIFs do perfil não são grandes");

    // 1. Antes: as metas vazias.
    {
      const ctx = await navegador.newContext({ viewport: { width: 1440, height: 900 } });
      await encaminhar(ctx, [antiga.origem], servico, fora);
      const pagina = await ctx.newPage();
      await pagina.goto(antiga.origem);
      await abrirAAbaConta(pagina);
      assert.equal(await pagina.isVisible("#conta-web-sem-servico"), true, "com as metas vazias, a aba não disse que a conta não está aqui");
      assert.match(await pagina.textContent("#conta-web-sem-servico"), /ainda não está disponível/);
      assert.equal(await pagina.isDisabled("#conta-web-entrar"), true, "com as metas vazias, o botão de entrar ficou ligado");
      await retrato(pagina, "1-antes-sem-servico");
      await ctx.close();
      console.log("conta-na-pagina-publicada: 1. sem as metas, a aba diz que a conta não está aqui");
    }

    const ctx = await navegador.newContext({ viewport: { width: 1440, height: 900 } });
    await encaminhar(ctx, [publicada.origem], servico, fora);
    const pagina = await ctx.newPage();
    const erros = [];
    pagina.on("pageerror", (e) => erros.push(String(e)));
    pagina.on("console", (m) => { if (m.type() === "error") erros.push(`console: ${m.text()} (${m.location()?.url ?? "?"})`); });
    pagina.on("requestfailed", (r) => erros.push(`pedido: ${r.method()} ${r.url()} ${r.failure()?.errorText ?? ""}`));
    const csps = [];
    pagina.on("console", (m) => { if (/Content Security Policy/i.test(m.text())) csps.push(m.text()); });
    await pagina.goto(publicada.origem);
    const codigoDaPagina = await pagina.evaluate(() => meuCodigoPessoalWeb());
    const codigoDaConta = await pagina.evaluate((chave) => operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave }), Array.from(conta.publica));

    // 2. Entrar pela aba CONTA.
    await abrirAAbaConta(pagina);
    assert.equal(await pagina.isVisible("#conta-web-sem-servico"), false, "a página publicada diz que a conta não está aqui");
    assert.equal(await pagina.isDisabled("#conta-web-entrar"), false);
    await retrato(pagina, "2-aba-conta");
    await entrarPelaAba(pagina);
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 30000 })
      .catch(async () => { throw new Error(`não entrou: «${await pagina.textContent("#conta-web-status")}»`); });
    assert.match(await pagina.textContent("#conta-web-quem"), /dona@exemplo\.com/);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), codigoDaConta, "o código da página não virou o da conta");
    await pagina.waitForFunction(() => document.querySelector('[data-servidor-da-conta="TAVERNA-1"]'), null, { timeout: 30000 });
    assert.match(await pagina.textContent('[data-servidor-da-conta="TAVERNA-1"]'), /Taverna.*hospedado no PC da sala/);
    assert.match(await pagina.textContent('[data-amigo-da-conta="ANA"]'), /Ana/);
    await retrato(pagina, "3-dentro-da-conta");
    console.log("conta-na-pagina-publicada: 2. entrou pela aba, com o servidor e o amigo da conta");

    // 3. Lembrar neste navegador.
    await pagina.click("#conta-web-sair");
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    await entrarPelaAba(pagina, { lembrar: true });
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 30000 });
    await pagina.reload();
    await pagina.waitForFunction(() => typeof meuCodigoPessoalWeb === "function");
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), codigoDaConta, "a conta lembrada não voltou na recarga");
    await abrirAAbaConta(pagina);
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 30000 });
    assert.match(await pagina.textContent("#conta-web-lembrada"), /Lembrada/);
    console.log("conta-na-pagina-publicada: 3. lembrada, voltou na recarga");

    // 4. Sair.
    await pagina.click("#conta-web-sair");
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), codigoDaPagina, "sair não voltou à pessoa da página");
    console.log("conta-na-pagina-publicada: 4. saiu, e a página voltou a ser ela");

    assert.deepEqual(csps, [], "a CSP barrou algo");
    // Os pedidos que este roteiro recusou (o ponto de encontro das chamadas,
    // que a página procura sozinha) falham de propósito: nada sai da máquina.
    assert.deepEqual(erros.filter((e) => !fora.some((url) => e.includes(url))), [], "erros na página");
    await ctx.close();
    console.log(`conta-na-pagina-publicada: ok${fora.length ? ` (recusados, sem sair da máquina: ${[...new Set(fora.map((u) => new URL(u).origin))].join(", ")})` : ""}`);
  } finally {
    await navegador.close();
    servico.filho.kill();
    publicada.servidor.close();
    antiga.servidor.close();
  }
})().catch((falha) => {
  console.error("conta-na-pagina-publicada: FALHOU");
  console.error(falha);
  process.exit(1);
});
