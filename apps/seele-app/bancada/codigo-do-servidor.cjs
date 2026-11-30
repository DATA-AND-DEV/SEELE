// **A página entra num servidor só pelo código dele** (ADR 0069), de ponta a
// ponta e sem nada de mentira no meio: a página inteira (`ui/`) num navegador
// de verdade, um `seele-encontro` de verdade (o ENC/3 e o `POST /sinal/1`) e um
// servidor guardado de verdade, registrado no ponto como um servidor guardado
// se registra (`crates/seele-server/examples/guardado_da_bancada.rs`).
//
//     node apps/seele-app/bancada/codigo-do-servidor.cjs \
//       target/debug/seele-encontro \
//       target/debug/examples/guardado_da_bancada \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       [--webkit]
//
// A página entra como a casca larga entra pelo diálogo: `ler_entrada`,
// `analisar_convite` com o link curto e o `connect` com o alvo `#CÓDIGO`.
//
// O que se prova:
// 1. **a leitura**: o link curto e o código cortado chegam à tela no formato
//    do comando do desktop (`CodigoDoServidor` com o alvo, e
//    `CodigoDoServidorComErro` com o motivo inteiro);
// 2. **um ponto de antes do ADR 0069** (um proxy que tira a impressão do
//    `AQUI`) dá `ServidorSemImpressao`, e nada é discado;
// 3. **um ponto hostil** (um proxy que troca um dos 95 bits da impressão) dá
//    `CodigoDoServidorNaoConfere`, e nada é discado;
// 4. **um ponto que diz uma impressão com os 95 bits certos e o resto
//    trocado** passa na conferência do código e cai no DTLS
//    (`VerificacaoDaConexaoSegura`): a impressão vira o `a=fingerprint`, e o
//    navegador recusa outro certificado;
// 5. **a entrada**: o servidor de verdade, pelo sinal de verdade, com o
//    primeiro contato conferido e a impressão inteira dele no veredito;
// 6. **o servidor fica guardado** nos conhecidos da página, pelo alvo
//    `#CÓDIGO`, com a impressão inteira;
// 7. **a volta** pela lista entra como conhecida (`Known`);
// 8. **a volta confere a impressão inteira**: o mesmo ponto do caso 4, agora
//    com a impressão guardada, é recusado antes de discar
//    (`CodigoDoServidorNaoConfere`);
// 9. **nenhum `Hello` sai para quem não é o servidor**: os casos 2 a 4 levam
//    um convite de uso único, e o caso 5 entra com o mesmo convite (com
//    convites no banco, o servidor não é aberto, e um convite gasto seria
//    recusado);
// 10. **o mesmo servidor pelos dois caminhos**: entrar pelo link completo num
//     servidor guardado pelo código, e pelo código num guardado pelo link
//     completo, é `Known`, com a mesma chave, e o registro fica (o endereço, o
//     código); e, com a sessão do link completo aberta, o código é
//     `AlreadyConnected`;
// 11. **pela carga de verdade**: a página aberta direto em
//     `https://<origem>/#CÓDIGO?convite=…` (servida na origem do produto pela
//     bancada) entra, e o `hashchange` numa aba já aberta também;
// 12. **a portaria na primeira entrada pelo código**: a espera fica guardada
//     com a impressão que o código conferiu, e o aceite dos MODs do `#CÓDIGO`
//     acha a impressão (não é `EnderecoInvalido`);
// 13. **o código no celular**: o código solto parece código (e um endereço,
//     não), e o código cortado abre a tentativa com o motivo inteiro.
// 14. **o convite curto `seele://CÓDIGO` colado** (emenda de 30/11/2026):
//     chega à tela como o link curto, entra pelo código, e cortado diz o
//     motivo inteiro.
//
// **Não prova** MODs obrigatórios de verdade na primeira entrada pelo código
// (o mesmo caminho da portaria, que o caso 12 cobre), nem a tela do celular
// clicada: o caso 13 é pela identidade.
//
// **Não mede NAT.** Tudo é loopback. O sinal vai por HTTP em claro, e não por
// HTTPS atrás de um proxy, e o ponto é o da bancada: a página troca o
// `pontoDoCodigoDoServidor` pelo dela, como `sala-pelo-codigo.cjs` troca o
// `alvoDaSalaPessoalWeb`.

"use strict";

const dgram = require("node:dgram");
const fs = require("node:fs");
const http = require("node:http");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const readline = require("node:readline");
const { spawn } = require("node:child_process");
const { chromium, webkit } = require("./playwright.cjs");
const { origemDoProduto } = require("./origem-do-produto.cjs");

const [encontro, guardado, wasm] = process.argv.slice(2).filter((a) => !a.startsWith("--"));
if (![encontro, guardado, wasm].every((caminho) => caminho && fs.existsSync(caminho))) {
  console.error(
    "uso: node apps/seele-app/bancada/codigo-do-servidor.cjs <seele-encontro> <guardado_da_bancada> <seele_web.wasm> [--webkit]\n" +
      "  (cargo build -p seele-encontro; cargo build -p seele-server --example guardado_da_bancada;\n" +
      "   cargo build -p seele-web --release --target wasm32-unknown-unknown)",
  );
  process.exit(2);
}
const UI = path.join(__dirname, "..", "ui");
const TIPOS = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm", ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json", ".woff2": "font/woff2" };

const falhas = [];
const confere = (caso, condicao, detalhe) => {
  if (!condicao) falhas.push(`${caso}: ${detalhe}`);
  else console.log(`PASS ${caso}`);
};

function portaLivre(tipo) {
  return new Promise((ok) => {
    if (tipo === "udp") {
      const s = dgram.createSocket("udp4");
      s.bind(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => ok(port)); });
    } else {
      const s = net.createServer();
      s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => ok(port)); });
    }
  });
}

/** A `ui/` com o `.wasm` ao lado. Sem os cabeçalhos da origem: o sinal daqui é HTTP em claro. */
function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "codigo-do-servidor-"));
  fs.cpSync(UI, pasta, { recursive: true });
  fs.copyFileSync(wasm, path.join(pasta, "seele_web.wasm"));
  const servidor = http.createServer((pedido, resposta) => {
    const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    const arquivo = path.join(pasta, nome);
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      resposta.writeHead(404).end();
      return;
    }
    resposta.writeHead(200, { "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream", "cache-control": "no-store" });
    resposta.end(fs.readFileSync(arquivo));
  });
  servidor.pasta = pasta;
  return servidor;
}

function esperarLinha(processo, padrao) {
  return new Promise((ok, falha) => {
    const ouvir = (dados) => { if (padrao.test(dados.toString())) ok(); };
    processo.stdout?.on("data", ouvir);
    processo.stderr?.on("data", ouvir);
    processo.on("exit", (codigo) => falha(new Error(`${processo.spawnfile} saiu com ${codigo}`)));
  });
}

/** O servidor guardado de verdade: a primeira linha é o código, a impressão e a porta. */
function subirOGuardado(ponto, extra = []) {
  const processo = spawn(guardado, [ponto, ...extra], { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((resolver, rejeitar) => {
    const linhas = readline.createInterface({ input: processo.stdout });
    linhas.once("line", (linha) => resolver({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => rejeitar(new Error(`o guardado da bancada saiu com ${codigo} antes de dizer o código`)));
  });
}

/**
 * Um ponto de mentira **na frente do sinal de verdade**: repassa o `CHAMA` e
 * mexe na resposta. `mexer` recebe a linha do `AQUI` e devolve a que a página
 * lê.
 */
function proxyDoSinalComOrigem(portaDoSinal, origem, mexer) {
  const servidor = http.createServer((pedido, resposta) => {
    const cors = { "access-control-allow-origin": origem, "vary": "Origin" };
    if (pedido.method === "OPTIONS") {
      resposta.writeHead(204, { ...cors, "access-control-allow-methods": "POST", "access-control-allow-headers": "Content-Type" }).end();
      return;
    }
    const pedacos = [];
    pedido.on("data", (p) => pedacos.push(p));
    pedido.on("end", async () => {
      try {
        const corpo = Buffer.concat(pedacos);
        // O sinal só aceita a origem do produto: é ela que vai no pedido.
        const real = await fetch(`http://127.0.0.1:${portaDoSinal}/sinal/1`, { method: "POST", body: corpo, headers: { "content-type": "text/plain", origin: origemDoProduto } });
        const texto = await real.text();
        resposta.writeHead(real.status, { ...cors, "content-type": "text/plain; charset=utf-8" }).end(mexer(texto));
      } catch (falha) {
        resposta.writeHead(502, cors).end(String(falha));
      }
    });
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok(servidor)));
}

/** O `AQUI` com o terceiro campo (a impressão, em base64url) trocado por `trocar(bytes)`, ou tirado. */
function comAImpressao(trocar) {
  return (texto) => {
    const campos = texto.trim().split(" ");
    if (campos[1] !== "AQUI" || campos.length < 5) return texto;
    if (!trocar) return campos.slice(0, 4).join(" ");
    const bytes = Buffer.from(campos[4], "base64url");
    trocar(bytes);
    return [...campos.slice(0, 4), bytes.toString("base64url")].join(" ");
  };
}

const invocar = (aba, comando, args) =>
  aba.evaluate(async ({ comando, args }) => {
    try { return { ok: await window.__TAURI__.core.invoke(comando, args) }; } catch (erro) {
      return { erro: erro instanceof Error ? String(erro) : erro };
    }
  }, { comando, args });

(async () => {
  const portaUdp = await portaLivre("udp");
  const portaTcp = await portaLivre("tcp");
  const pagina = servirAPagina();
  await new Promise((ok) => pagina.listen(0, "127.0.0.1", ok));
  const origem = `http://127.0.0.1:${pagina.address().port}`;
  const ponto = `127.0.0.1:${portaUdp}`;
  const processos = [];
  const proxies = [];
  let navegador = null;
  try {
    // O sinal atende as duas origens da bancada: a local (http) e a do produto
    // (servida pela bancada, os casos da carga). Um proxy por origem.
    const doPonto = spawn(encontro, ["--porta", String(portaUdp), "--rede-local", "--sinal", `127.0.0.1:${portaTcp}`, "--origem", origemDoProduto], { stdio: ["ignore", "pipe", "pipe"] });
    processos.push(doPonto);
    await esperarLinha(doPonto, /sinal do navegador atendendo/);
    // Dois servidores: um aberto, para as entradas e as voltas; e um com
    // convites, que não é aberto, para provar pelo convite que nenhum `Hello`
    // sai para quem não é o servidor (uma volta sem convite não entra nele).
    const doGuardado = await subirOGuardado(ponto);
    processos.push(doGuardado.processo);
    const { codigo: CODIGO, impressao: IMPRESSAO, porta: PORTA } = doGuardado;
    const comConvites = await subirOGuardado(ponto, ["--convites"]);
    processos.push(comConvites.processo);
    const LINK = `${origemDoProduto}/#${CODIGO}`;
    const COMPLETO = `${origemDoProduto}/#127.0.0.1:${PORTA}?fp=${IMPRESSAO}`;
    // Todo sinal vai pelo proxy: ele põe a origem do produto no pedido, que é
    // a que o sinal aceita, e responde com a CORS da origem da página.
    const proxy = async (mexer, daOrigem = origem) => {
      const p = await proxyDoSinalComOrigem(portaTcp, daOrigem, mexer);
      proxies.push(p);
      return `http://127.0.0.1:${p.address().port}/sinal/1`;
    };
    const sinalDeVerdade = await proxy((texto) => texto);
    const semImpressao = await proxy(comAImpressao(null));
    // O byte 3 está entre os 64 bits das marcas: os 95 do código não batem.
    const hostil = await proxy(comAImpressao((b) => { b[3] ^= 0x01; }));
    // O byte 20 está fora dos 95 bits: o código confere, a impressão não é a dele.
    const gemea = await proxy(comAImpressao((b) => { b[20] ^= 0xff; }));

    const comWebkit = process.argv.includes("--webkit");
    navegador = comWebkit
      ? await webkit().launch()
      : await chromium().launch({ args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"] });

    /** Uma aba nova, num contexto novo (um banco novo), na origem local da bancada. */
    const abaNova = async ({ celular = false } = {}) => {
      const contexto = await navegador.newContext(celular ? { viewport: { width: 440, height: 956 }, isMobile: !comWebkit, hasTouch: true } : {});
      // **Nada daqui fala com a internet**: só o loopback passa.
      await contexto.route("**/*", (rota) => (/^https?:\/\/(127\.0\.0\.1|localhost)(:\d+)?\//.test(rota.request().url()) ? rota.continue() : rota.abort()));
      const aba = await contexto.newPage();
      aba.doConsole = [];
      aba.on("console", (m) => aba.doConsole.push(`${m.type()}: ${m.text()}`));
      aba.on("pageerror", (e) => aba.doConsole.push(`pageerror: ${e.message}`));
      await aba.addInitScript((casca) => { try { localStorage.setItem("seele.casca", casca); } catch {} }, celular ? "celular" : "larga");
      await aba.goto(`${origem}/index.html`);
      await prepararAAba(aba, sinalDeVerdade);
      return aba;
    };
    const prepararAAba = async (aba, sinal) => {
      await aba.waitForFunction(() => typeof pontoDoCodigoDoServidor === "function" && typeof window.__TAURI__?.core?.invoke === "function");
      // O ponto da bancada no lugar do de produção. `sinalDaBancada` muda entre os casos.
      await aba.evaluate(({ ponto, sinal }) => {
        window.sinalDaBancada = sinal;
        window.pontoDoCodigoDoServidor = async () => ({ ponto, urlDoSinal: () => window.sinalDaBancada });
      }, { ponto, sinal });
    };
    const usarOSinal = (aba, url) => aba.evaluate((u) => { window.sinalDaBancada = u; }, url);
    let tentativa = 0;
    const entrarPor = async (aba, link, apelido = "visita") => {
      const lido = await invocar(aba, "analisar_convite", { link });
      if (lido.erro) return { erro: { analisar: lido.erro } };
      return invocar(aba, "connect", { server: lido.ok.alvo, nickname: apelido, audio: false, joinSecret: lido.ok.token, tentativa: ++tentativa });
    };
    const conectar = (aba, server) => invocar(aba, "connect", { server, nickname: "visita", audio: false, joinSecret: null, tentativa: ++tentativa });
    const sair = async (aba) => {
      const abertas = (await invocar(aba, "sessoes", {})).ok ?? [];
      for (const s of abertas) await invocar(aba, "encerrar_sessao", { carimbo: s.carimbo });
      await aba.waitForTimeout(400);
    };
    const motivo = (r) => r.erro?.FalhaDoEnlace?.motivo ?? null;
    /** Os servidores guardados na página, com a chave pública em hex. */
    const guardados = (aba) => aba.evaluate(async () => {
      const todos = await noBanco("readonly", (servidores) => servidores.getAll());
      return Promise.all(todos.map(async (r) => ({
        impressao: r.impressao, endereco: r.endereco, codigoDoServidor: r.codigoDoServidor ?? null, naPortaria: Boolean(r.naPortaria),
        publica: Array.from(new Uint8Array(await crypto.subtle.exportKey("raw", r.chave.publicKey)), (b) => b.toString(16).padStart(2, "0")).join(""),
      })));
    });

    // =================================================== A: a página local
    const aba = await abaNova();
    // ----------------------------------------------------------- 1. a leitura
    const lidaDoLink = (await invocar(aba, "ler_entrada", { texto: `${LINK}?convite=7k4m&room=2` })).ok;
    confere("1 o link curto chega à tela no formato do desktop",
      lidaDoLink?.CodigoDoServidor?.alvo === `#${CODIGO}` && lidaDoLink.CodigoDoServidor.token === "7K4M" && lidaDoLink.CodigoDoServidor.sala === 2,
      JSON.stringify(lidaDoLink));
    const cortado = (await invocar(aba, "ler_entrada", { texto: LINK.slice(0, -1) })).ok;
    confere("1 o link cortado chega com o motivo inteiro",
      cortado?.CodigoDoServidorComErro?.motivo === "Tamanho" && cortado.CodigoDoServidorComErro.simbolos === 19,
      JSON.stringify(cortado));

    // Os casos 2 a 5 são no servidor com convites, e levam o mesmo convite: se
    // um `Hello` o levasse nos casos 2 a 4, o 5 não entraria com ele.
    const comConvite = `${origemDoProduto}/#${comConvites.codigo}?convite=${comConvites.convites[0]}`;
    // ------------------------------------------------ 2. um ponto antigo
    await usarOSinal(aba, semImpressao);
    const antigo = await entrarPor(aba, comConvite);
    confere("2 um ponto de antes do ADR 0069 dá «sem impressão»", motivo(antigo) === "ServidorSemImpressao",
      `veio: ${JSON.stringify(antigo.erro ?? "entrou")} · console: ${aba.doConsole.slice(-4).join(" | ")}`);
    // ------------------------------------------------ 3. um ponto hostil
    await usarOSinal(aba, hostil);
    const trocada = await entrarPor(aba, comConvite);
    confere("3 a impressão que o código não confere não é discada", motivo(trocada) === "CodigoDoServidorNaoConfere",
      `veio: ${JSON.stringify(trocada.erro ?? "entrou")}`);
    // --------------------------------- 4. os 95 bits certos, o resto trocado
    await usarOSinal(aba, gemea);
    const doDtls = await entrarPor(aba, comConvite);
    confere("4 a impressão com os 95 bits certos e outro certificado cai no DTLS", motivo(doDtls) === "VerificacaoDaConexaoSegura",
      `veio: ${JSON.stringify(doDtls.erro ?? "entrou")}`);
    // ------------------------------------------------------------ 5. a entrada
    await usarOSinal(aba, sinalDeVerdade);
    const entrada = await entrarPor(aba, comConvite);
    confere("5 a página entra no servidor só pelo código", entrada.ok?.snapshot?.server === "Casa da bancada",
      `não entrou: ${JSON.stringify(entrada.erro ?? entrada.ok?.snapshot?.server)} · console: ${aba.doConsole.slice(-6).join(" | ")}`);
    confere("5 o primeiro contato é conferido, com a impressão inteira",
      entrada.ok?.veredito?.FirstContactVerified?.fingerprint === comConvites.impressao, `o veredito: ${JSON.stringify(entrada.ok?.veredito)}`);
    confere("9 o convite dos casos 2 a 4 ainda entrou: nenhum `Hello` saiu para quem não era o servidor", Boolean(entrada.ok),
      `veio: ${JSON.stringify(entrada.erro ?? "entrou")}`);
    await sair(aba);
    // O servidor aberto, daqui em diante: a primeira entrada pelo código.
    const noAberto = await entrarPor(aba, LINK);
    confere("5 e entra no servidor aberto também", noAberto.ok?.veredito?.FirstContactVerified?.fingerprint === IMPRESSAO,
      `veio: ${JSON.stringify(noAberto.erro ?? noAberto.ok?.veredito)}`);
    await sair(aba);
    // ------------------------------------------------------ 6. fica guardado
    const conhecidos = (await invocar(aba, "conhecidos", {})).ok ?? [];
    const naLista = conhecidos.find((c) => c.alvo === `#${CODIGO}`);
    confere("6 o servidor fica guardado pelo #CÓDIGO, com a impressão inteira", naLista?.impressao === IMPRESSAO,
      `os conhecidos: ${JSON.stringify(conhecidos.map((c) => ({ alvo: c.alvo, impressao: c.impressao })))}`);
    const antes = (await guardados(aba)).find((r) => r.impressao === IMPRESSAO);
    // ------------------------------------------------------------- 7. a volta
    const volta = await conectar(aba, `#${CODIGO}`);
    confere("7 a volta pela lista entra como conhecida", volta.ok?.veredito === "Known", `a volta: ${JSON.stringify(volta.erro ?? volta.ok?.veredito)}`);
    await sair(aba);
    // ------------------------------------- 8. a volta confere a impressão inteira
    await usarOSinal(aba, gemea);
    const voltaGemea = await conectar(aba, `#${CODIGO}`);
    confere("8 na volta, a impressão que não é a guardada é recusada antes de discar", motivo(voltaGemea) === "CodigoDoServidorNaoConfere",
      `veio: ${JSON.stringify(voltaGemea.erro ?? "entrou")}`);
    await usarOSinal(aba, sinalDeVerdade);
    // ------------------- 10a. pelo link completo num servidor guardado pelo código
    const peloCompleto = await entrarPor(aba, COMPLETO);
    const depois = (await guardados(aba)).find((r) => r.impressao === IMPRESSAO);
    confere("10 pelo link completo, o servidor guardado pelo código é o mesmo (Known, a mesma chave, o código fica)",
      peloCompleto.ok?.veredito === "Known" && depois?.publica === antes?.publica && depois?.codigoDoServidor === CODIGO && depois?.endereco === `127.0.0.1:${PORTA}`,
      `veio: ${JSON.stringify(peloCompleto.erro ?? peloCompleto.ok?.veredito)} · antes: ${JSON.stringify(antes)} · depois: ${JSON.stringify(depois)}`);
    await sair(aba);
    const peloCodigoDeNovo = await conectar(aba, `#${CODIGO}`);
    confere("10 e o código continua entrando nele", peloCodigoDeNovo.ok?.veredito === "Known", JSON.stringify(peloCodigoDeNovo.erro ?? peloCodigoDeNovo.ok?.veredito));
    await sair(aba);

    // ================================== B: guardado pelo link completo primeiro
    const outra = await abaNova();
    const primeiroPeloCompleto = await entrarPor(outra, COMPLETO);
    confere("10 (outro aparelho) entra pelo link completo", Boolean(primeiroPeloCompleto.ok?.veredito?.FirstContactVerified),
      JSON.stringify(primeiroPeloCompleto.erro ?? primeiroPeloCompleto.ok?.veredito));
    const [doCompleto] = await guardados(outra);
    // Com a sessão do link completo aberta, o código é o mesmo servidor.
    const duas = await entrarPor(outra, LINK);
    confere("10 com a sessão do link completo aberta, o código é AlreadyConnected", duas.erro === "AlreadyConnected",
      `veio: ${JSON.stringify(duas.erro ?? "entrou")}`);
    await sair(outra);
    const peloCodigo = await entrarPor(outra, LINK);
    const [mesclado] = await guardados(outra);
    confere("10 pelo código num servidor guardado pelo link completo: Known, a mesma chave, o endereço fica, o código entra",
      peloCodigo.ok?.veredito === "Known" && mesclado?.publica === doCompleto?.publica && mesclado?.endereco === `127.0.0.1:${PORTA}` && mesclado?.codigoDoServidor === CODIGO,
      `veio: ${JSON.stringify(peloCodigo.erro ?? peloCodigo.ok?.veredito)} · antes: ${JSON.stringify(doCompleto)} · depois: ${JSON.stringify(mesclado)}`);
    await sair(outra);

    // ===================== C: a carga de verdade, na origem do produto
    const contextoDoProduto = await navegador.newContext();
    await contextoDoProduto.route("**/*", (rota) => (/^https?:\/\/(127\.0\.0\.1|localhost)(:\d+)?\//.test(rota.request().url()) ? rota.continue() : rota.abort()));
    await contextoDoProduto.route(`${origemDoProduto}/**`, (rota) => {
      const nome = new URL(rota.request().url()).pathname.replace(/^\/+/, "") || "index.html";
      const arquivo = path.join(pagina.pasta, nome);
      if (!arquivo.startsWith(pagina.pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) return rota.fulfill({ status: 404, body: "" });
      return rota.fulfill({ contentType: TIPOS[path.extname(nome)] ?? "application/octet-stream", body: fs.readFileSync(arquivo) });
    });
    const doProduto = await contextoDoProduto.newPage();
    doProduto.doConsole = [];
    doProduto.on("console", (m) => doProduto.doConsole.push(`${m.type()}: ${m.text()}`));
    await doProduto.addInitScript(() => { try { localStorage.setItem("seele.casca", "larga"); } catch {} });
    // O sinal pela mesma origem da página: um `fetch` de `https://<origem>` ao
    // loopback é barrado pelo navegador (o acesso à rede local), e o sinal de
    // produção também fica na origem dele. A bancada repassa ao sinal local.
    const sinalDoProduto = `${origemDoProduto}/sinal-da-bancada`;
    await contextoDoProduto.route(sinalDoProduto, async (rota) => {
      try {
        const real = await fetch(sinalDeVerdade, { method: "POST", body: rota.request().postDataBuffer(), headers: { "content-type": "text/plain", origin: origem } });
        return rota.fulfill({ status: real.status, contentType: "text/plain; charset=utf-8", body: await real.text() });
      } catch (falha) {
        return rota.fulfill({ status: 502, body: String(falha) });
      }
    });
    await doProduto.goto(`${origemDoProduto}/#${CODIGO}?convite=7k4m`);
    await prepararAAba(doProduto, sinalDoProduto);
    await doProduto.waitForFunction((alvo) => document.getElementById("servidores-endereco")?.value === alvo, `#${CODIGO}`, { timeout: 8000 })
      .catch(() => {});
    const noCampo = await doProduto.evaluate(() => ({ campo: document.getElementById("servidores-endereco")?.value, hash: location.hash }));
    confere("11 a página aberta em #CÓDIGO lê o link da carga, apaga o fragmento e oferece o servidor", noCampo.campo === `#${CODIGO}` && noCampo.hash === "",
      JSON.stringify(noCampo));
    const pelaCarga = await conectar(doProduto, `#${CODIGO}`);
    confere("11 e entra pelo código", pelaCarga.ok?.veredito?.FirstContactVerified?.fingerprint === IMPRESSAO,
      `veio: ${JSON.stringify(pelaCarga.erro ?? pelaCarga.ok?.veredito)} · console: ${doProduto.doConsole.slice(-6).join(" | ")}`);
    await sair(doProduto);
    await doProduto.evaluate((hash) => { location.hash = hash; }, `#${CODIGO}`);
    await doProduto.waitForFunction(() => location.hash === "", null, { timeout: 5000 }).catch(() => {});
    const peloHash = await conectar(doProduto, `#${CODIGO}`);
    confere("11 o `hashchange` numa aba aberta também entra (conhecido)", peloHash.ok?.veredito === "Known",
      `veio: ${JSON.stringify(peloHash.erro ?? peloHash.ok?.veredito)}`);
    await sair(doProduto);

    // ===================== F: o convite curto `seele://CÓDIGO` colado
    const doApp = await abaNova();
    const coladoDoApp = `seele://${CODIGO}?convite=7k4m`;
    const lidoDoApp = (await invocar(doApp, "ler_entrada", { texto: coladoDoApp })).ok;
    confere("14 o convite curto colado chega à tela como o link curto",
      lidoDoApp?.CodigoDoServidor?.alvo === `#${CODIGO}` && lidoDoApp.CodigoDoServidor.token === "7K4M", JSON.stringify(lidoDoApp));
    const peloConviteCurto = await entrarPor(doApp, coladoDoApp);
    confere("14 e entra pelo código", peloConviteCurto.ok?.veredito?.FirstContactVerified?.fingerprint === IMPRESSAO,
      `veio: ${JSON.stringify(peloConviteCurto.erro ?? peloConviteCurto.ok?.veredito)} · console: ${doApp.doConsole.slice(-6).join(" | ")}`);
    await sair(doApp);
    const cortadoDoApp = (await invocar(doApp, "ler_entrada", { texto: `seele://${CODIGO.slice(0, -1)}` })).ok;
    confere("14 o convite curto cortado diz o motivo inteiro",
      cortadoDoApp?.CodigoDoServidorComErro?.motivo === "Tamanho" && cortadoDoApp.CodigoDoServidorComErro.simbolos === 19,
      JSON.stringify(cortadoDoApp));

    // ================================== D: a portaria na primeira entrada
    const comPortaria = await subirOGuardado(ponto, ["--portaria", "--convites"]);
    processos.push(comPortaria.processo);
    const naPorta = await abaNova();
    const esperando = await entrarPor(naPorta, `${origemDoProduto}/#${comPortaria.codigo}?convite=${comPortaria.convites[0]}`);
    const naFila = (await guardados(naPorta)).find((r) => r.codigoDoServidor === comPortaria.codigo);
    confere("12 a portaria segura a primeira entrada pelo código", esperando.erro?.Refused?.reason === "AdmissionPending",
      `veio: ${JSON.stringify(esperando.erro ?? "entrou")}`);
    confere("12 a espera fica guardada com a impressão que o código conferiu", naFila?.impressao === comPortaria.impressao && naFila.naPortaria,
      JSON.stringify(naFila));
    const aceite = await invocar(naPorta, "aceite_de_mods", { alvo: `#${comPortaria.codigo}` });
    const aceitou = await invocar(naPorta, "aceitar_mods", { alvo: `#${comPortaria.codigo}`, conjunto: "a1".repeat(32) });
    confere("12 o aceite dos MODs do #CÓDIGO acha a impressão", !aceite.erro && !aceitou.erro,
      `aceite: ${JSON.stringify(aceite)} · aceitar: ${JSON.stringify(aceitou)}`);

    // ================================================= E: o código no celular
    const celular = await abaNova({ celular: true });
    const peloCelular = await celular.evaluate(async ({ codigo, cortado }) => {
      const identidade = await identidadeDaPagina();
      const lido = await identidade.abrir(cortado);
      return {
        codigo: identidade.pareceCodigoDoServidor(codigo),
        conviteCurto: identidade.pareceCodigoDoServidor(`seele://${codigo}`),
        conviteComum: identidade.pareceCodigoDoServidor("seele://casa.exemplo:8383"),
        endereco: identidade.pareceCodigoDoServidor("casa.exemplo:8383"),
        estado: lido?.estado, motivo: lido?.motivo?.CodigoDoServidor ?? null,
      };
    }, { codigo: CODIGO, cortado: CODIGO.slice(0, -1) });
    confere("13 no celular, o código solto e o convite curto parecem código, e um endereço e um convite comum não",
      peloCelular.codigo === true && peloCelular.conviteCurto === true && peloCelular.endereco === false && peloCelular.conviteComum === false,
      JSON.stringify(peloCelular));
    confere("13 o código cortado abre a tentativa com o motivo inteiro", peloCelular.estado === "incompleto" && peloCelular.motivo?.motivo === "Tamanho" && peloCelular.motivo.simbolos === 19,
      JSON.stringify(peloCelular));
  } catch (falha) {
    falhas.push(`a bancada estourou: ${falha?.stack ?? falha}`);
  } finally {
    await navegador?.close().catch(() => {});
    for (const proxy of proxies) proxy.close();
    for (const processo of processos) { try { processo.stdin?.end(); processo.kill(); } catch {} }
    pagina.close();
    fs.rmSync(pagina.pasta, { recursive: true, force: true });
  }
  if (falhas.length) {
    console.error(falhas.map((f) => `FALHOU ${f}`).join("\n"));
    process.exit(1);
  }
  console.log("ok: a página entra num servidor só pelo código, e não entra em quem não é ele");
})();
