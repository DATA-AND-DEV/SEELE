// **Tempo real pela conta** (2.0.7): o perfil trocado no painel chega, sem F5
// e sem sair, aos aparelhos da conta e a quem está no mesmo servidor. De
// ponta a ponta: um `seele-contas` de verdade (com a espera longa,
// `GET /v1/eventos`), um servidor de verdade (`servidor_da_bancada`) e a
// página inteira no modo navegador, no Chromium ou no WebKit.
//
//     cargo build --release -p seele-web --target wasm32-unknown-unknown --features prova,conta
//     cp target/wasm32-unknown-unknown/release/seele_web{,_conta}.wasm
//     cargo build --release -p seele-web --target wasm32-unknown-unknown --features prova
//     cargo build -p seele-contas
//     cargo build -p seele-server --example servidor_da_bancada
//     PLAYWRIGHT=… MOTORES=chromium,webkit node apps/seele-app/bancada/tempo-real-da-conta.cjs [--json saída] [--sem-vigia]
//
// `--sem-vigia` serve a página sem o `vigia-da-conta-web.js`: é a página de
// antes desta entrega, e a bancada tem de reprovar.
//
// Pede a `conta-web.js` com o `contaDaPagina().esperar(marcas)` e o perfil no
// `sincronizar()` (ramo servidores-da-conta, 4fda95b4 e bbbf46f0).
//
// Quem está em cena:
// - **o painel** (`get.seele.sh`): esta bancada, com o mesmo `.wasm` da conta
//   que o painel usa (`listas_mudar` + `POST /v1/listas`);
// - **o aparelho A** da dona: entra na conta pela aba CONTA, e depois no
//   servidor pelo link; o perfil padrão é aplicado lá e ela manda uma mensagem;
// - **o aparelho B** da dona: entra na conta e fica na tela inicial;
// - **a terceira pessoa** (sem conta): no mesmo servidor, vendo a mensagem.
//
// O roteiro, três vezes (o nome; o nome e a foto; o nome de novo): o painel
// grava o perfil novo e a bancada mede, desde antes do `POST /v1/listas`,
// quanto leva até (1) o padrão do A, (2) o «Seu perfil» da tela inicial do B
// e (3) o nome e a foto da mensagem antiga da dona na tela da terceira serem
// os novos. A meta é < 3 s em cada tela.

"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const readline = require("node:readline");
const { createHash, webcrypto } = require("node:crypto");
const { spawn } = require("node:child_process");
const engines = require("./playwright.cjs");

const raiz = path.resolve(__dirname, "../../..");
const ui = path.join(raiz, "apps/seele-app/ui");
const pastaDosWasm = path.join(raiz, "target/wasm32-unknown-unknown/release");
const argumentos = process.argv.slice(2);
const saidaJson = argumentos.includes("--json") ? argumentos[argumentos.indexOf("--json") + 1] : null;
const SEM_VIGIA = argumentos.includes("--sem-vigia");
const binarioDoServico = path.join(raiz, "target/debug/seele-contas");
const servidorDaBancada = path.join(raiz, "target/debug/examples/servidor_da_bancada");
for (const arquivo of [binarioDoServico, servidorDaBancada, path.join(pastaDosWasm, "seele_web.wasm"), path.join(pastaDosWasm, "seele_web_conta.wasm")]) {
  if (!fs.existsSync(arquivo)) {
    console.error(`tempo-real-da-conta: falta ${arquivo} (veja o cabeçalho deste arquivo)`);
    process.exit(2);
  }
}

const EMAIL = "dona@exemplo.com";
const SENHA = "Açaí na praça, tempo real";
const META_MS = 3000;
const PRAZO_MS = 15_000;
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const aleatorio = (n) => webcrypto.getRandomValues(new Uint8Array(n));
const sha = (dados) => createHash("sha256").update(dados).digest("hex");

const operar = (() => {
  const { exports: e } = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(path.join(pastaDosWasm, "seele_web_conta.wasm"))), {});
  return (pedido) => {
    const bytes = new TextEncoder().encode(JSON.stringify(pedido));
    const p = e.alocar(bytes.length);
    new Uint8Array(e.memory.buffer).set(bytes, p);
    try { e.conta_operar(p, bytes.length); } finally { e.liberar(p, bytes.length); }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer).slice(e.saida_ptr(), e.saida_ptr() + e.saida_len())));
  };
})();

/** Um PNG de uma cor só. */
function pngLiso(largura, altura, [r, g, b]) {
  const zlib = require("node:zlib");
  const crc32 = (bytes) => {
    let c = ~0;
    for (const byte of bytes) {
      c ^= byte;
      for (let k = 0; k < 8; k += 1) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
    }
    return ~c >>> 0;
  };
  const pedaco = (tipo, dados) => {
    const comTipo = Buffer.concat([Buffer.from(tipo, "ascii"), dados]);
    const tamanho = Buffer.alloc(4);
    tamanho.writeUInt32BE(dados.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(comTipo));
    return Buffer.concat([tamanho, comTipo, crc]);
  };
  const cabecalho = Buffer.alloc(13);
  cabecalho.writeUInt32BE(largura, 0);
  cabecalho.writeUInt32BE(altura, 4);
  cabecalho.set([8, 2, 0, 0, 0], 8);
  const linha = Buffer.alloc(largura * 3 + 1);
  for (let x = 0; x < largura; x += 1) linha.set([r, g, b], 1 + x * 3);
  return new Uint8Array(Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    pedaco("IHDR", cabecalho),
    pedaco("IDAT", zlib.deflateSync(Buffer.concat(Array.from({ length: altura }, () => linha)))),
    pedaco("IEND", Buffer.alloc(0)),
  ]));
}

// ------------------------------------------------- a página, o serviço, o servidor

const TIPOS = { ".html": "text/html; charset=utf-8", ".js": "application/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png", ".webp": "image/webp", ".gif": "image/gif", ".mp3": "audio/mpeg", ".ogg": "audio/ogg" };

function servirAPagina() {
  let urlDoServico = "";
  const servidor = http.createServer((req, res) => {
    const pedido = decodeURIComponent(req.url.split("?")[0]);
    const nome = pedido === "/" ? "/index.html" : pedido;
    const arquivo = /^\/seele_web(_conta)?\.wasm$/.test(nome) ? path.join(pastaDosWasm, nome) : path.join(ui, path.normalize(nome));
    if (!(arquivo.startsWith(ui) || arquivo.startsWith(pastaDosWasm)) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      res.statusCode = 404;
      res.end("nao encontrado");
      return;
    }
    res.setHeader("Content-Type", TIPOS[path.extname(arquivo)] ?? "application/octet-stream");
    let corpo = fs.readFileSync(arquivo);
    if (nome === "/index.html") {
      corpo = corpo.toString("utf8").replace('<meta name="seele-servico-de-contas" content="">', `<meta name="seele-servico-de-contas" content="${urlDoServico}">`);
      // `--sem-vigia`: a página como era antes (o «antes» da tabela, e o
      // mutante que tem de reprovar).
      if (SEM_VIGIA) corpo = corpo.replace('<script src="vigia-da-conta-web.js"></script>', "");
    }
    res.end(corpo);
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok({
    servidor,
    origem: `http://127.0.0.1:${servidor.address().port}`,
    servico: (url) => { urlDoServico = url; },
  })));
}

async function subirOServico(origem, pasta) {
  const registro = path.join(pasta, "correio.log");
  const filho = spawn(binarioDoServico, [
    "--banco", path.join(pasta, "contas.db"), "--escuta", "127.0.0.1:0", "--url-publica", "http://contas.exemplo",
    "--origem", origem, "--correio", "registrar", "--registro", registro,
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

function subirOServidor() {
  const processo = spawn(servidorDaBancada, [], { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((ok, falha) => {
    readline.createInterface({ input: processo.stdout }).once("line", (linha) => ok({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => falha(new Error(`o servidor da bancada saiu com ${codigo}`)));
  });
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

/**
 * **O painel**: cria a conta, fica com a sessão dele, e grava perfis como o
 * `get.seele.sh` grava (o mesmo `.wasm`, `listas_mudar` + `POST /v1/listas`).
 */
async function oPainel(servico) {
  const identidade = b64(aleatorio(32));
  const { corpo: { desafio } } = await api(servico, "POST", "/v1/desafio", { corpo: {} });
  const criada = operar({ acao: "criar", identidade, email: EMAIL, senha: SENHA, desafio, acaso: b64(aleatorio(28)) });
  assert.equal(criada.erro, undefined, JSON.stringify(criada));
  const criou = await api(servico, "POST", "/v1/contas", { corpo: criada.pedido });
  assert.ok([200, 201].includes(criou.status), `criar: ${criou.status}`);
  assert.equal((await api(servico, "POST", "/v1/confirmar", { corpo: { token: await tokenDoCorreio(servico) } })).status, 200);
  const { corpo: { sal } } = await api(servico, "POST", "/v1/sal", { corpo: { email: EMAIL } });
  const { auth } = operar({ acao: "derivar", senha: SENHA, sal });
  const entrou = await api(servico, "POST", "/v1/entrar", { corpo: { email: EMAIL, auth, aparelho: "painel (bancada)" } });
  assert.equal(entrou.status, 200);
  const sessao = entrou.corpo.sessao;
  let lista = null;
  let revisao = 1;

  async function subir(dados) {
    const selada = operar({ acao: "imagem_selar", identidade, bytes: b64(dados), tipo: "image/png", acaso: b64(aleatorio(12)) });
    assert.equal(selada.erro, undefined);
    const id = b64(aleatorio(32));
    const subiu = await api(servico, "PUT", `/v1/imagens/${id}`, { sessao, bytes: Buffer.from(selada.cifrado, "base64url") });
    assert.equal(subiu.status, 200, `PUT imagem: ${subiu.status}`);
    return { id, tipo: "image/png", bytes: dados.length, sha256: sha(dados) };
  }

  /** Grava o perfil; devolve o `Date.now()` de logo antes do `POST /v1/listas`. */
  async function gravar({ nome, foto }) {
    revisao += 1;
    const conteudos = [
      { tipo: "perfil_completo", revisao, nome_exibido: nome, pronomes: "", status: "", bio: "", cor: "#b48cff", efeito: "Nenhum", foto: foto ? await subir(foto) : null, capa: null },
      { tipo: "perfil", nome, avatar: null, banner: null },
    ];
    for (const conteudo of conteudos) {
      const mudou = operar({ acao: "listas_mudar", identidade, lista, conteudo, agora_ms: Date.now(), aparelho: "painel" });
      assert.equal(mudou.erro, undefined, JSON.stringify(mudou));
      lista = mudou.lista;
    }
    let envio = operar({ acao: "listas_enviar", identidade, lista, acaso: b64(aleatorio(12 * 8)) });
    if (envio.erro === "acaso-curto") envio = operar({ acao: "listas_enviar", identidade, lista, acaso: b64(aleatorio(envio.precisa)) });
    assert.equal(envio.erro, undefined, JSON.stringify(envio));
    const t0 = Date.now();
    const gravou = await api(servico, "POST", "/v1/listas", { corpo: envio.pedido, sessao });
    assert.equal(gravou.status, 200, JSON.stringify(gravou.corpo));
    const depois = operar({ acao: "listas_enviado", identidade, lista, enviada: lista, resposta: gravou.corpo });
    if (!depois.erro && depois.lista) lista = depois.lista;
    return t0;
  }

  return { gravar };
}

// ------------------------------------------------- as páginas

async function umaPagina(navegador, origem, servicoUrl, nome) {
  const ctx = await navegador.newContext({ viewport: { width: 1440, height: 900 }, bypassCSP: true });
  const locais = [origem, new URL(servicoUrl).origin];
  // O ponto de encontro das chamadas, que a página procura sozinha, é recusado.
  await ctx.route("**/*", (rota) => {
    const url = new URL(rota.request().url());
    return locais.includes(url.origin) || url.protocol === "data:" ? rota.continue() : rota.abort();
  });
  const aba = await ctx.newPage();
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e)));
  await aba.goto(origem);
  await aba.waitForFunction(() => typeof abrirServer === "function" && document.getElementById("secao-conta-web"));
  return { nome, ctx, aba, erros };
}

async function entrarNaConta(pagina) {
  await pagina.aba.evaluate(() => abrirServer("tela-boot"));
  await pagina.aba.click("#secao-conta-web");
  await pagina.aba.waitForSelector("#painel-conta-web:not([hidden])");
  await pagina.aba.fill("#conta-web-email", EMAIL);
  await pagina.aba.fill("#conta-web-senha", SENHA);
  await pagina.aba.click("#conta-web-entrar");
  await pagina.aba.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 90000 });
  await pagina.aba.evaluate(() => fecharServerMesmo());
}

async function entrarNoServidor(pagina, link, apelido) {
  const r = await pagina.aba.evaluate(
    async ({ link, apelido }) => {
      const identidade = await identidadeDaPagina();
      const lido = await identidade.abrir(link);
      const entrada = await identidade.entrar(apelido);
      if (entrada.ok) depoisDeConectar(entrada.resposta, lido.endereco);
      return { ok: entrada.ok, erro: entrada.erro };
    },
    { link, apelido },
  );
  assert.ok(r.ok, `${pagina.nome} não entrou no servidor: ${JSON.stringify(r)}`);
  await pagina.aba.waitForFunction(() => !$("tela-auth").hidden || !$("tela-sessao").hidden, null, { timeout: 15000 });
  if (await pagina.aba.evaluate(() => !$("tela-auth").hidden)) {
    await pagina.aba.waitForFunction(() => !$("auth-botao").disabled && !$("auth-botao").hidden, null, { timeout: 15000 });
    await pagina.aba.click("#auth-botao", { timeout: 8000 });
  }
  await pagina.aba.waitForFunction(() => !$("tela-sessao").hidden && vistaDaJanela.sessao !== null && desenhado !== null, null, { timeout: 15000 });
}

const invocar = (aba, comando, args) =>
  aba.evaluate(async ({ comando, args }) => {
    try {
      return { ok: await window.__TAURI__.core.invoke(comando, args) };
    } catch (erro) {
      return { erro };
    }
  }, { comando, args });

/** Mede, desde `desde` (relógio da máquina), até `condicao` valer na página. */
async function medirAte(aba, condicao, arg, desde, prazoMs = PRAZO_MS) {
  return aba.evaluate(async ({ fonte, arg, desde, prazoMs }) => {
    const condicao = new Function("arg", `return (${fonte})(arg);`);
    for (;;) {
      const lido = await condicao(arg);
      if (lido && lido.pronto) return { ms: Date.now() - desde, lido };
      if (Date.now() - desde > prazoMs) return { ms: null, lido };
      await new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0)));
    }
  }, { fonte: condicao.toString(), arg, desde, prazoMs });
}

/** A mensagem da dona, como a terceira pessoa a vê. */
function mensagemDaDona({ corpo }) {
  const item = [...document.querySelectorAll("li.mensagem")].find((li) => li.textContent.includes(corpo));
  if (!item) return { achou: false };
  const avatar = item.querySelector(".mensagem-avatar");
  return {
    achou: true,
    autor: item.querySelector(".mensagem-autor")?.textContent ?? null,
    fundo: avatar ? getComputedStyle(avatar).backgroundImage : null,
    comRetrato: avatar?.dataset.comRetrato ?? null,
  };
}

async function rodar(motor, tipo, pagina0, servico, servidor) {
  const navegador = await tipo.launch({ headless: true });
  const medidas = [];
  const falhas = [];
  try {
    const painel = await oPainel(servico);
    await painel.gravar({ nome: "Dona do SEELE", foto: null });
    const a = await umaPagina(navegador, pagina0.origem, servico.url, "A");
    const b = await umaPagina(navegador, pagina0.origem, servico.url, "B");
    const c = await umaPagina(navegador, pagina0.origem, servico.url, "terceira");
    await entrarNaConta(a);
    await entrarNaConta(b);
    for (const p of [a, b]) {
      await p.aba.waitForFunction(() => document.getElementById("boot-perfil-nome").textContent === "Dona do SEELE", null, { timeout: PRAZO_MS });
    }
    await entrarNoServidor(a, servidor.link, "dona");
    await entrarNoServidor(c, servidor.link, "caio");
    const canal = (await invocar(a.aba, "snapshot", {})).ok?.channels?.[0]?.id;
    for (const p of [a, c]) await invocar(p.aba, "open_channel", { channel: canal });
    // O padrão chega ao servidor ao entrar (o «primeira» do perfil-padrao.js).
    await a.aba.waitForFunction(() => {
      const meu = perfilOficial(perfisOficiais.me);
      return meu && meu.nome_exibido === "Dona do SEELE";
    }, null, { timeout: PRAZO_MS });
    const corpo = `mensagem da dona antes da troca (${Date.now()})`;
    await invocar(a.aba, "send_message", { channel: canal, body: corpo });
    await c.aba.evaluate((fonte) => { window.mensagemDaDona = new Function("arg", `return (${fonte})(arg);`); }, mensagemDaDona.toString());
    const viu = await medirAte(c.aba, (arg) => ({ ...window.mensagemDaDona(arg), pronto: window.mensagemDaDona(arg).achou }), { corpo }, Date.now());
    assert.ok(viu.ms !== null, `${motor}: a terceira não viu a mensagem da dona`);

    const rodadas = [
      { nome: "Dona Renomeada", foto: null },
      { nome: "Dona com Foto", foto: pngLiso(128, 128, [30, 160, 220]) },
      { nome: "Dona de Novo", foto: pngLiso(128, 128, [230, 120, 20]) },
    ];
    for (const [i, rodada] of rodadas.entries()) {
      const fundoAntes = (await c.aba.evaluate((corpo) => window.mensagemDaDona({ corpo }), corpo)).fundo;
      const t0 = await painel.gravar(rodada);
      const [naA, naB, naTerceira] = await Promise.all([
        medirAte(a.aba, async (arg) => {
          const p = perfilPadraoAtual?.() ?? null;
          return { pronto: p?.nome_exibido === arg.nome, nome: p?.nome_exibido ?? null };
        }, { nome: rodada.nome }, t0),
        medirAte(b.aba, (arg) => {
          const nome = document.getElementById("boot-perfil-nome").textContent;
          // A foto é um `<img>` dentro da bolinha (anexos-e-perfis, 3bb86438:
          // fora das variáveis CSS, que o Chromium descarta acima de 2 MiB).
          const foto = document.querySelector("#boot-perfil-inicial > img.boot-perfil-foto")?.getAttribute("src") ?? "";
          return { pronto: nome === arg.nome && (!arg.comFoto || foto !== ""), nome };
        }, { nome: rodada.nome, comFoto: Boolean(rodada.foto) }, t0),
        medirAte(c.aba, (arg) => {
          const lido = window.mensagemDaDona(arg);
          const fotoOk = !arg.comFoto || (lido.comRetrato === "sim" && lido.fundo !== arg.fundoAntes);
          return { ...lido, pronto: (lido.autor ?? "").includes(arg.nome) && fotoOk };
        }, { corpo, nome: rodada.nome, comFoto: Boolean(rodada.foto), fundoAntes }, t0),
      ]);
      const medida = { rodada: i + 1, nome: rodada.nome, com_foto: Boolean(rodada.foto), aparelho_a_ms: naA.ms, aparelho_b_ms: naB.ms, terceira_mensagem_antiga_ms: naTerceira.ms };
      medidas.push(medida);
      console.log(`tempo-real-da-conta: ${motor}: ${JSON.stringify(medida)}`);
      for (const [onde, m] of [["A", naA], ["B", naB], ["terceira", naTerceira]]) {
        if (m.ms === null || m.ms >= META_MS) falhas.push(`${motor} rodada ${i + 1}: ${onde} em ${m.ms} ms (${JSON.stringify(m.lido).slice(0, 300)})`);
      }
    }
    for (const p of [a, b, c]) if (p.erros.length) falhas.push(`${motor}: erros na página ${p.nome}: ${p.erros.join(" | ").slice(0, 500)}`);
  } catch (erro) {
    falhas.push(`${motor}: a bancada parou: ${erro.message}`);
  } finally {
    await navegador.close();
  }
  return { motor, medidas, falhas };
}

(async () => {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "tempo-real-da-conta-"));
  const pagina = await servirAPagina();
  const resultados = [];
  for (const motor of (process.env.MOTORES ?? "chromium,webkit").split(",")) {
    // Um serviço e um servidor novos por motor: a conta é criada do zero.
    const pastaDoMotor = fs.mkdtempSync(path.join(pasta, `${motor}-`));
    const servico = await subirOServico(pagina.origem, pastaDoMotor);
    pagina.servico(servico.url);
    const servidor = await subirOServidor();
    try {
      resultados.push(await rodar(motor, engines[motor](), pagina, servico, servidor));
    } finally {
      servico.filho.kill();
      servidor.processo.kill();
    }
  }
  pagina.servidor.close();
  fs.rmSync(pasta, { recursive: true, force: true });
  const falhas = resultados.flatMap((r) => r.falhas);
  if (saidaJson) fs.writeFileSync(saidaJson, JSON.stringify(resultados, null, 2));
  console.log(JSON.stringify(resultados, null, 2));
  process.exitCode = falhas.length ? 1 : 0;
})().catch((falha) => {
  console.error("tempo-real-da-conta: FALHOU");
  console.error(falha);
  process.exit(1);
});
