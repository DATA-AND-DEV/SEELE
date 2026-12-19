// **A página com a conta do dono num servidor cego da VPS** (relato do dono de
// 19/12/2026, depois da 2.0.7: «não consigo compartilhar tela, nem abrir a
// câmera, e parece que o microfone não funciona», e as mensagens do servidor
// não aparecem — no Chrome, com a MESMA conta do dono, num servidor na VPS).
//
// De ponta a ponta e sem nada de mentira no meio: um `seeled --cego
// --proprietario` montado como a frota monta, anunciado num `seele-encontro`;
// o dono **pelo app** (`dono_cego_da_bancada`, a `seele_ffi::Connection` que
// o Tauri segura) com a identidade da conta, que cria a chave do grupo e
// escreve; um `seele-contas` com a conta dessa identidade; e a página inteira
// do pacote (`cargo xtask pacote-web`) num navegador de verdade, a 1440×900,
// que entra na conta pela aba CONTA e no servidor pelo código, como o cartão
// da VPS entra (`#CÓDIGO`).
//
//     node apps/seele-app/bancada/cego-pela-conta.cjs \
//       target/debug/seeled target/debug/seele-contas target/debug/seele-encontro \
//       target/debug/examples/dono_cego_da_bancada target/pacote-web [--webkit]
//
// # A causa que ela prende
//
// Com a conta aberta, a página entra com a chave da conta: o servidor a vê
// como a MESMA pessoa do app. Mas o `material_e2ee` do `Hello` levava uma
// chave de envelope sorteada pela página, e não a derivada da semente, como a
// do app (`seele_core::cego::chave_de_envelope`). O servidor trocava o
// material da pessoa pelo da página e seguia entregando os envelopes da chave
// do grupo selados para a do app; como a pessoa «já tem» todas as épocas,
// ninguém era chamado a entregar de novo (`CegoFaltaChave`). A página ficava
// sem a chave: as mensagens trancadas, o envio recusado, a voz codificada e
// jogada fora, a tela e a câmera sem abrir.
//
// # O que se prova
//
// 1. a página tem a chave do grupo (`tem_a_chave`), com a mesma pessoa do app;
// 2. lê a mensagem que o app escreveu, e escreve;
// 3. a voz sai, cifrada (nenhum quadro jogado fora por falta da chave);
// 4. a tela abre, fica no ar e os quadros saem cifrados (Chromium: a
//    captura falsa);
// 5. a câmera liga e fica no ar (Chromium: a câmera falsa).
//
// No WebKit (`--webkit`), só 1 e 2: o WebKit do Playwright não tem microfone,
// câmera nem tela de mentira.
//
// Com `SEELE_CAPTURAS=<pasta>`, guarda a tela da sessão. Sai com 1 no
// primeiro caso que falhar.

"use strict";

const dgram = require("node:dgram");
const fs = require("node:fs");
const http = require("node:http");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const { spawn, execFileSync } = require("node:child_process");
const { webcrypto } = require("node:crypto");
const { chromium, webkit } = require("./playwright.cjs");
const { origemDoProduto } = require("./origem-do-produto.cjs");

// Absolutos: o `seeled` roda na pasta dos servidores, como a frota o roda.
const [seeled, binarioDasContas, encontro, dono, pacote] = process.argv.slice(2).filter((a) => !a.startsWith("--")).map((a) => path.resolve(a));
if (![seeled, binarioDasContas, encontro, dono, pacote].every((c) => c && fs.existsSync(c)) || !fs.existsSync(path.join(pacote, "index.html"))) {
  console.error(
    "uso: node apps/seele-app/bancada/cego-pela-conta.cjs <seeled> <seele-contas> <seele-encontro> <dono_cego_da_bancada> <pacote-web> [--webkit]\n" +
      "  (cargo build -p seele-server --bin seeled; cargo build -p seele-contas -p seele-encontro;\n" +
      "   cargo build -p seele-conformance --example dono_cego_da_bancada; cargo xtask pacote-web)",
  );
  process.exit(2);
}
const comWebkit = process.argv.includes("--webkit");
const capturas = process.env.SEELE_CAPTURAS || null;
if (capturas) fs.mkdirSync(capturas, { recursive: true });

const EMAIL = "dona@exemplo.com";
const SENHA = "Uma senha de bancada, longa o bastante";
const MENSAGEM_DO_APP = "o segredo da casa, escrito pelo app";
const PRAZO_MS = 20_000;
const TIPOS = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm", ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json", ".woff2": "font/woff2",
  ".webmanifest": "application/manifest+json" };
const dormir = (ms) => new Promise((ok) => setTimeout(ok, ms));
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const hex = (bytes) => Buffer.from(bytes).toString("hex");

const falhas = [];
const confere = (caso, condicao, detalhe) => {
  if (condicao) console.log(`PASS ${caso}`);
  else {
    console.log(`FALHA ${caso}: ${detalhe}`);
    falhas.push(`${caso}: ${detalhe}`);
  }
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

function esperarNaSaida(processo, padrao, prazo = 15_000) {
  return new Promise((ok, falha) => {
    let visto = "";
    const relogio = setTimeout(() => falha(new Error(`${path.basename(processo.spawnfile)} não disse ${padrao}:\n${visto.slice(-2000)}`)), prazo);
    const ouvir = (dados) => {
      visto += dados;
      const achado = visto.match(padrao);
      if (achado) { clearTimeout(relogio); ok(achado); }
    };
    processo.stdout?.on("data", ouvir);
    processo.stderr?.on("data", ouvir);
    processo.on("exit", (codigo) => { clearTimeout(relogio); falha(new Error(`${path.basename(processo.spawnfile)} saiu com ${codigo}:\n${visto.slice(-2000)}`)); });
  });
}

/** A conta, pelo `.wasm` da conta do pacote, como o app a cria: a identidade é a semente dada. */
async function criarAConta(urlDasContas, registro, semente) {
  const { exports: e } = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(path.join(pacote, "seele_web_conta.wasm"))), {});
  const operar = (pedido) => {
    const bytes = new TextEncoder().encode(JSON.stringify(pedido));
    const p = e.alocar(bytes.length);
    new Uint8Array(e.memory.buffer).set(bytes, p);
    try { e.conta_operar(p, bytes.length); } finally { e.liberar(p, bytes.length); }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer).slice(e.saida_ptr(), e.saida_ptr() + e.saida_len())));
  };
  const api = async (metodo, caminho, corpo) => {
    const r = await fetch(`${urlDasContas}${caminho}`, { method: metodo, headers: { "content-type": "application/json" }, body: JSON.stringify(corpo) });
    const texto = await r.text();
    return { status: r.status, corpo: texto ? JSON.parse(texto) : null };
  };
  const { corpo: { desafio } } = await api("POST", "/v1/desafio", {});
  const criada = operar({ acao: "criar", identidade: b64(semente), email: EMAIL, senha: SENHA, desafio, acaso: b64(webcrypto.getRandomValues(new Uint8Array(28))) });
  if (criada.erro) throw new Error(`a conta não nasceu: ${JSON.stringify(criada)}`);
  const criou = await api("POST", "/v1/contas", criada.pedido);
  if (![200, 201].includes(criou.status)) throw new Error(`POST /v1/contas: ${criou.status} ${JSON.stringify(criou.corpo)}`);
  let token = null;
  for (let i = 0; i < 100 && !token; i += 1) {
    const cru = fs.existsSync(registro) ? fs.readFileSync(registro, "utf8") : "";
    const linhas = cru.replace(/=\r?\n/g, "").replace(/=([0-9A-F]{2})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
    token = [...linhas.matchAll(/confirmar\?token=([A-Za-z0-9_-]+)/g)].map((m) => m[1]).at(-1) ?? null;
    if (!token) await dormir(100);
  }
  if (!token || (await api("POST", "/v1/confirmar", { token })).status !== 200) throw new Error("a conta não foi confirmada");
}

/** Um proxy na frente do sinal: põe a origem do produto no pedido e responde com a CORS da página. */
function proxyDoSinal(portaDoSinal, origem) {
  const servidor = http.createServer((pedido, resposta) => {
    const cors = { "access-control-allow-origin": origem, vary: "Origin" };
    if (pedido.method === "OPTIONS") {
      resposta.writeHead(204, { ...cors, "access-control-allow-methods": "POST", "access-control-allow-headers": "Content-Type" }).end();
      return;
    }
    const pedacos = [];
    pedido.on("data", (p) => pedacos.push(p));
    pedido.on("end", async () => {
      try {
        const real = await fetch(`http://127.0.0.1:${portaDoSinal}/sinal/1`, { method: "POST", body: Buffer.concat(pedacos), headers: { "content-type": "text/plain", origin: origemDoProduto } });
        resposta.writeHead(real.status, { ...cors, "content-type": "text/plain; charset=utf-8" }).end(await real.text());
      } catch (falha) {
        resposta.writeHead(502, cors).end(String(falha));
      }
    });
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok(servidor)));
}

(async () => {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "cego-pela-conta-"));
  const processos = [];
  const servidoresHttp = [];
  let navegador = null;
  try {
    // ------------------------------------------------------------ a página
    let urlDasContas = "";
    const pagina = http.createServer((pedido, resposta) => {
      const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
      const arquivo = path.join(pacote, path.normalize(nome));
      if (!arquivo.startsWith(path.resolve(pacote)) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
        resposta.writeHead(404).end();
        return;
      }
      let corpo = fs.readFileSync(arquivo);
      if (nome === "index.html") {
        corpo = corpo.toString("utf8").replace(/<meta name="seele-servico-de-contas" content="[^"]*">/, `<meta name="seele-servico-de-contas" content="${urlDasContas}">`);
      }
      resposta.writeHead(200, { "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream", "cache-control": "no-store" });
      resposta.end(corpo);
    });
    await new Promise((ok) => pagina.listen(0, "127.0.0.1", ok));
    servidoresHttp.push(pagina);
    const origem = `http://127.0.0.1:${pagina.address().port}`;

    // ---------------------------------------------- o serviço e a conta
    const registro = path.join(pasta, "correio.log");
    const contas = spawn(binarioDasContas, ["--banco", path.join(pasta, "contas.db"), "--escuta", "127.0.0.1:0", "--url-publica", "http://contas.exemplo",
      "--origem", origem, "--correio", "registrar", "--registro", registro], { stdio: ["ignore", "ignore", "pipe"] });
    processos.push(contas);
    urlDasContas = `http://${(await esperarNaSaida(contas, /ouvindo em (\S+)\r?\n/))[1]}`;
    const semente = webcrypto.getRandomValues(new Uint8Array(32));
    await criarAConta(urlDasContas, registro, semente);

    // --------------------------------------- o ponto e o servidor da VPS
    const portaDoPonto = await portaLivre("udp");
    const portaDoSinal = await portaLivre("tcp");
    const ponto = `127.0.0.1:${portaDoPonto}`;
    const doPonto = spawn(encontro, ["--porta", String(portaDoPonto), "--rede-local", "--sinal", `127.0.0.1:${portaDoSinal}`, "--origem", origemDoProduto], { stdio: ["ignore", "pipe", "pipe"] });
    processos.push(doPonto);
    await esperarNaSaida(doPonto, /sinal do navegador atendendo/);
    const sinal = await proxyDoSinal(portaDoSinal, origem);
    servidoresHttp.push(sinal);
    const urlDoSinal = `http://127.0.0.1:${sinal.address().port}/sinal/1`;

    const servidores = path.join(pasta, "servidores", "ab".repeat(16));
    fs.mkdirSync(servidores, { recursive: true });
    const porta = await portaLivre("udp");
    const endereco = `127.0.0.1:${porta}`;
    const ambiente = { SEELE_DB: path.join(servidores, "seele.db"), PATH: "/usr/bin:/bin", RUST_LOG: "info", SEELE_ENCONTRO: ponto };
    const rodarSeeled = (...args) => execFileSync(seeled, args, { cwd: servidores, env: ambiente, encoding: "utf8" });
    rodarSeeled("portaria", "ligar");
    const conviteDoDono = rodarSeeled("convite", "--dono", "--endereco", endereco).match(/seele:\/\/\S+/)?.[0];
    if (!conviteDoDono) throw new Error("o seeled não deu o convite do dono");
    const impressaoDoDono = execFileSync(dono, ["impressao", hex(semente)], { encoding: "utf8" }).trim();
    const servidor = spawn(seeled, ["--cego", "--proprietario", impressaoDoDono, endereco, "--anunciar", "--mods", servidores], { cwd: servidores, env: ambiente, stdio: ["ignore", "pipe", "pipe"] });
    processos.push(servidor);
    await esperarNaSaida(servidor, /anunciando no ponto/);
    await dormir(1500);

    // ---------------------------- o dono, pelo app, com a identidade da conta
    const doApp = JSON.parse(execFileSync(dono, [path.join(pasta, "casa-do-dono"), endereco, conviteDoDono, hex(semente), MENSAGEM_DO_APP],
      { encoding: "utf8", timeout: 90_000 }).trim().split("\n").at(-1));
    confere("0 o dono entra pelo app e é o proprietário", doApp.proprietario === true, JSON.stringify(doApp));

    // ------------------------------- a página: a conta, e o cartão da VPS
    navegador = comWebkit
      ? await webkit().launch()
      : await chromium().launch({ args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"] });
    const contexto = await navegador.newContext({ viewport: { width: 1440, height: 900 } });
    // **Nada daqui fala com a internet**: só o loopback passa.
    await contexto.route("**/*", (rota) => (/^https?:\/\/(127\.0\.0\.1|localhost)(:\d+)?\//.test(rota.request().url()) ? rota.continue() : rota.abort()));
    const aba = await contexto.newPage();
    const doConsole = [];
    aba.on("console", (m) => { if (["warning", "error"].includes(m.type())) doConsole.push(m.text().slice(0, 300)); });
    aba.on("pageerror", (e) => doConsole.push(`pageerror: ${e.message}`));
    await aba.addInitScript(() => { try { localStorage.setItem("seele.casca", "larga"); } catch {} });
    await aba.goto(`${origem}/index.html`);
    await aba.waitForFunction(() => typeof abrirServer === "function" && typeof irParaOServidor === "function" && document.getElementById("secao-conta-web"));
    await aba.evaluate(() => abrirServer("tela-boot"));
    await aba.click("#secao-conta-web");
    await aba.waitForSelector("#painel-conta-web:not([hidden])");
    await aba.fill("#conta-web-email", EMAIL);
    await aba.fill("#conta-web-senha", SENHA);
    await aba.click("#conta-web-entrar");
    await aba.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 90_000 });
    await aba.evaluate(() => fecharServerMesmo());
    // O ponto da bancada no lugar do de produção, como a `codigo-do-servidor.cjs`.
    await aba.evaluate(({ ponto, urlDoSinal }) => {
      window.pontoDoCodigoDoServidor = async () => ({ ponto, urlDoSinal: () => urlDoSinal });
    }, { ponto, urlDoSinal });
    await aba.evaluate((codigo) => { irParaOServidor(`#${codigo}`, "Dona"); }, doApp.codigo);
    await aba.waitForFunction(() => !document.getElementById("tela-sessao").hidden && sessaoDaPonte.atual, null, { timeout: 30_000 })
      .catch(() => {});

    const estado = () => aba.evaluate(() => {
      const sessao = sessaoDaPonte.atual;
      if (!sessao || sessao.acabou) return null;
      const retrato = sessao.retrato();
      const sala = retrato?.sala ?? retrato ?? {};
      return { proprietario: Boolean(retrato?.proprietario ?? sala.proprietario), tem_a_chave: Boolean(sala.cego?.tem_a_chave), salas: (sala.voice_rooms ?? []).map((s) => s.id) };
    });
    let agora = null;
    for (const ate = Date.now() + PRAZO_MS; Date.now() < ate; await dormir(300)) {
      agora = await estado();
      if (agora?.tem_a_chave) break;
    }
    confere("1 a página entra no servidor da VPS pelo código, com a conta", Boolean(agora), `não entrou · console: ${doConsole.slice(-6).join(" | ")}`);
    confere("1 a página tem a chave do grupo que o app criou", Boolean(agora?.tem_a_chave), JSON.stringify(agora));

    // ------------------------------------------------- 2. a conversa
    const mensagens = () => aba.evaluate(async () => {
      await invocarNaPonte("open_channel", { channel: 1 });
      return (await invocarNaPonte("messages", {})).map((m) => ({ body: m.body, trancada: Boolean(m.cego?.trancada) }));
    });
    let lidas = [];
    for (const ate = Date.now() + PRAZO_MS; Date.now() < ate; await dormir(300)) {
      lidas = await mensagens();
      if (lidas.some((m) => m.body === MENSAGEM_DO_APP)) break;
    }
    confere("2 a página lê a mensagem que o app escreveu", lidas.some((m) => m.body === MENSAGEM_DO_APP), JSON.stringify(lidas));
    const envio = await aba.evaluate(async () => {
      try { await invocarNaPonte("send_message", { channel: 1, body: "oi, pela página" }); return "saiu"; } catch (e) { return typeof e === "string" ? e : JSON.stringify(e); }
    });
    confere("2 a página escreve", envio === "saiu", envio);

    if (!comWebkit) {
      // ------------------------------------------------- 3. a voz
      const naVoz = await aba.evaluate(async (sala) => {
        try { await invocarNaPonte("enter_voice_room", { voiceRoom: sala, senha: null }); return "ok"; } catch (e) { return JSON.stringify(e); }
      }, agora?.salas?.[0] ?? 1);
      await dormir(4000);
      const voz = await aba.evaluate(async () => {
        const c = (await vozDaPonte.atual?.contas?.())?.pagina;
        return c ? { codificados: c.codificados ?? 0, enviados: c.enviados ?? 0, cegosSemChave: c.cegosSemChave ?? 0 } : null;
      });
      confere("3 a voz sai cifrada, sem quadro jogado fora por falta da chave",
        naVoz === "ok" && voz && voz.codificados > 0 && voz.enviados > 0 && voz.cegosSemChave === 0, `${naVoz} ${JSON.stringify(voz)}`);

      // ------------------------------------------------- 5. a câmera
      const camera = await aba.evaluate(async () => {
        try { await ligarACamera(); } catch (e) { return { erro: String(e) }; }
        for (let i = 0; i < 30 && cameraDaJanela.estado !== "no-ar"; i += 1) await new Promise((ok) => setTimeout(ok, 300));
        const visto = { estado: cameraDaJanela.estado, frase: cameraDaJanela.frase ?? null };
        await desligarACamera().catch(() => {});
        return visto;
      });
      confere("5 a câmera liga e fica no ar", camera.estado === "no-ar", JSON.stringify(camera));

      // ------------------------------------------------- 4. a tela
      const tela = await aba.evaluate(async () => {
        // O espelho de cada quadro de tela sai depois do quadro ir ao fio
        // (`compartilhar-web.js`): contá-los é contar os quadros que saíram.
        let espelhos = 0;
        const desligar = await window.__TAURI__.event.listen("seele://event", ({ payload }) => {
          const evento = payload && typeof payload === "object" && "sessao" in payload && "evento" in payload ? payload.evento : payload;
          if (evento?.ScreenFrame) espelhos += 1;
        });
        const semChaveAntes = sessaoDaPonte.atual?.cego?.contas?.midiaSemChave ?? 0;
        let pedido = "ok";
        try { await invocarNaPonte("compartilhar_tela", { limites: { quadros_maximos: 30, altura_maxima: 720, com_som: false } }); }
        catch (e) { pedido = typeof e === "string" ? e : JSON.stringify(e); }
        let noAr = false;
        for (let i = 0; i < 30 && !noAr; i += 1) {
          noAr = Boolean(sessaoDaPonte.atual?.transmissao?.noAr);
          if (!noAr) await new Promise((ok) => setTimeout(ok, 300));
        }
        for (let i = 0; i < 30 && espelhos < 3; i += 1) await new Promise((ok) => setTimeout(ok, 300));
        const semChave = (sessaoDaPonte.atual?.cego?.contas?.midiaSemChave ?? 0) - semChaveAntes;
        await invocarNaPonte("parar_de_compartilhar", {}).catch(() => {});
        desligar();
        return { pedido, noAr, quadrosQueSairam: espelhos, quadrosSemChave: semChave };
      });
      confere("4 a tela abre, fica no ar e os quadros saem cifrados",
        tela.pedido === "ok" && tela.noAr && tela.quadrosQueSairam > 0 && tela.quadrosSemChave === 0, JSON.stringify(tela));
    }
    if (capturas) await aba.screenshot({ path: path.join(capturas, `cego-pela-conta-${comWebkit ? "webkit" : "chromium"}.png`) });
  } catch (falha) {
    falhas.push(String(falha && falha.stack || falha));
    console.error(falha);
  } finally {
    await navegador?.close().catch(() => {});
    for (const p of processos) p.kill();
    for (const s of servidoresHttp) s.close();
    fs.rmSync(pasta, { recursive: true, force: true });
  }
  if (falhas.length) {
    console.error(`\ncego-pela-conta: ${falhas.length} falha(s)`);
    process.exit(1);
  }
  console.log("\ncego-pela-conta: tudo certo");
  process.exit(0);
})();
