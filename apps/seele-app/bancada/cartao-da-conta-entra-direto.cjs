// **O cartão de um servidor da conta entra direto** (relato do dono de
// 19/12/2026, na página publicada da 2.0.7: «quando clico no card do server,
// ele não vai direto, ele abre um modal de server e precisa entrar colocando o
// código»). A página inteira (`ui/`) num navegador de verdade, a 1440, contra
// um `seele-encontro` de verdade e um servidor guardado de verdade, como a
// página alcança um servidor na VPS. Só a conta aberta da página é de mentira
// (entrar nela pede o serviço de contas), com a forma que a sincronia do
// desktop grava (`seele-core/src/conta/sincronia.rs`, `do_conhecido`): a chave
// do item é a impressão do servidor, o endereço é o alvo do conhecido, e não
// há convite.
//
//     node apps/seele-app/bancada/cartao-da-conta-entra-direto.cjs \
//       target/debug/seele-encontro \
//       target/debug/examples/guardado_da_bancada \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       [--webkit] [--capturas=<pasta>]
//
// O que se prova, cada caso numa página nova (um banco novo, sem o servidor
// guardado):
// 1. **o cartão da conta com o endereço `IP:porta`** entra no servidor sem
//    abrir o diálogo «Servidores» (antes: o diálogo abria vazio, com a frase
//    «Cada endereço guarda um perfil diferente…»);
// 2. **o cartão da conta com o endereço `#CÓDIGO`** entra sem o diálogo
//    (antes: o diálogo abria com o código no campo, esperando o CONECTAR);
// 3. **o cartão da VPS da conta** (`servidores_na_vps_da_conta`, alvo
//    `#CÓDIGO`) entra sem o diálogo;
// 4. **o cartão que não tem como entrar** (o endereço cru sem impressão) ainda
//    cai no diálogo, com a frase dele, como antes;
// 5. nada estoura no console da página.
//
// A primeira entrada de uma página nova pergunta o nome (`perguntarONome`),
// pelo cartão e pelo CONECTAR: a bancada responde, como a pessoa responderia.
//
// **Não prova** a VPS de verdade (o ponto e o sinal são os da bancada, em
// loopback), nem a conta de verdade (o serviço de contas), nem o servidor cego.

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
    "uso: node apps/seele-app/bancada/cartao-da-conta-entra-direto.cjs <seele-encontro> <guardado_da_bancada> <seele_web.wasm> [--webkit] [--capturas=<pasta>]",
  );
  process.exit(2);
}
const comWebkit = process.argv.includes("--webkit");
const capturas = process.argv.find((a) => a.startsWith("--capturas="))?.slice("--capturas=".length) ?? null;
if (capturas) fs.mkdirSync(capturas, { recursive: true });
const motor = comWebkit ? "webkit" : "chromium";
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

/**
 * A `ui/` com o `.wasm` ao lado, e o sinal do ponto na mesma origem
 * (`/sinal-da-bancada`), repassado com a origem do produto, que é a que o
 * sinal aceita.
 */
function servirAPagina(portaDoSinal) {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "cartao-da-conta-"));
  fs.cpSync(UI, pasta, { recursive: true });
  fs.copyFileSync(wasm, path.join(pasta, "seele_web.wasm"));
  const servidor = http.createServer((pedido, resposta) => {
    const url = new URL(pedido.url, "http://x");
    if (url.pathname === "/sinal-da-bancada") {
      const pedacos = [];
      pedido.on("data", (p) => pedacos.push(p));
      pedido.on("end", async () => {
        try {
          const real = await fetch(`http://127.0.0.1:${portaDoSinal}/sinal/1`, { method: "POST", body: Buffer.concat(pedacos), headers: { "content-type": "text/plain", origin: origemDoProduto } });
          resposta.writeHead(real.status, { "content-type": "text/plain; charset=utf-8" }).end(await real.text());
        } catch (falha) {
          resposta.writeHead(502).end(String(falha));
        }
      });
      return;
    }
    const nome = decodeURIComponent(url.pathname).replace(/^\/+/, "") || "index.html";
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
function subirOGuardado(ponto) {
  const processo = spawn(guardado, [ponto], { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((resolver, rejeitar) => {
    const linhas = readline.createInterface({ input: processo.stdout });
    linhas.once("line", (linha) => resolver({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => rejeitar(new Error(`o guardado da bancada saiu com ${codigo} antes de dizer o código`)));
  });
}

(async () => {
  const portaUdp = await portaLivre("udp");
  const portaTcp = await portaLivre("tcp");
  const pagina = servirAPagina(portaTcp);
  await new Promise((ok) => pagina.listen(0, "127.0.0.1", ok));
  const origem = `http://127.0.0.1:${pagina.address().port}`;
  const ponto = `127.0.0.1:${portaUdp}`;
  const processos = [];
  let navegador = null;
  try {
    const doPonto = spawn(encontro, ["--porta", String(portaUdp), "--rede-local", "--sinal", `127.0.0.1:${portaTcp}`, "--origem", origemDoProduto], { stdio: ["ignore", "pipe", "pipe"] });
    processos.push(doPonto);
    await esperarLinha(doPonto, /sinal do navegador atendendo/);
    const doGuardado = await subirOGuardado(ponto);
    processos.push(doGuardado.processo);
    const { codigo: CODIGO, impressao: IMPRESSAO, porta: PORTA } = doGuardado;

    navegador = comWebkit
      ? await webkit().launch()
      : await chromium().launch({ args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"] });

    /**
     * Uma página nova, na casca larga, com a conta aberta trazendo `servidores`
     * e a VPS da conta trazendo `daVps`: a forma de `criarContaDaPagina`, e o
     * filtro de verdade (`servidoresDaContaNaPagina`).
     */
    const abaNova = async ({ servidores = [], daVps = [] }) => {
      const contexto = await navegador.newContext({ viewport: { width: 1440, height: 900 } });
      // **Nada daqui fala com a internet**: só o loopback passa.
      await contexto.route("**/*", (rota) => (/^https?:\/\/(127\.0\.0\.1|localhost)(:\d+)?\//.test(rota.request().url()) ? rota.continue() : rota.abort()));
      const aba = await contexto.newPage();
      aba.erros = [];
      aba.on("pageerror", (e) => aba.erros.push(e.message));
      await aba.addInitScript(() => { try { localStorage.setItem("seele.casca", "larga"); } catch {} });
      await aba.goto(`${origem}/index.html`);
      await aba.waitForFunction(() => typeof pontoDoCodigoDoServidor === "function" && typeof irParaOServidor === "function" && PONTE_NO_LUGAR_DO_TAURI);
      await aba.evaluate(({ ponto, sinal, servidores, daVps }) => {
        window.pontoDoCodigoDoServidor = async () => ({ ponto, urlDoSinal: () => sinal });
        contaDaPaginaAtual = {
          ler: () => ({ estado: "dentro", email: "dono@exemplo.com", publica: null, lembrada: false, amigos: [], servidores }),
          servidoresNaVps: async () => daVps,
          chaveAberta: () => null,
        };
        document.dispatchEvent(new CustomEvent("seele:conta-web"));
      }, { ponto, sinal: `${origem}/sinal-da-bancada`, servidores, daVps });
      return aba;
    };
    const visivel = (aba, seletor) => aba.evaluate((s) => {
      const n = document.querySelector(s);
      return Boolean(n && !n.closest("[hidden]") && n.getClientRects().length > 0);
    }, seletor);

    /** Clica o cartão e diz o que a tela fez: entrou, ou abriu o diálogo (com o campo e a frase). */
    const clicarOCartao = async (aba, nome, caso) => {
      const cartao = aba.locator("#boot-servidores-lista button[data-alvo]", { hasText: nome }).first();
      await cartao.waitFor({ state: "visible", timeout: 10_000 });
      if (capturas) await aba.screenshot({ path: path.join(capturas, `${caso}-a-inicio-${motor}-1440.png`) });
      await cartao.click();
      let entrou = false;
      let perguntouONome = false;
      let dialogo = false;
      for (let i = 0; i < 40 && !entrou; i += 1) {
        await aba.waitForTimeout(500);
        if (!perguntouONome && await visivel(aba, "#perfil-apelido")) {
          perguntouONome = true;
          await aba.locator("#perfil-apelido").fill("visita");
          await aba.locator("#perfil-apelido").press("Enter");
        }
        entrou = await visivel(aba, "#tela-sessao");
        dialogo = dialogo || await visivel(aba, "#servidores");
      }
      const campo = await visivel(aba, "#servidores") ? await aba.locator("#servidores-endereco").inputValue() : null;
      const erro = await aba.evaluate(() => { const n = document.getElementById("servidores-erro"); return n && !n.hidden ? n.textContent.trim() : null; });
      if (capturas) await aba.screenshot({ path: path.join(capturas, `${caso}-b-depois-do-clique-${motor}-1440.png`) });
      return { entrou, dialogo, campo, erro };
    };
    const daConta = (endereco, chave = IMPRESSAO) => ({ chave, nome: "Casa da VPS", endereco, convite: null, icone: null, hospedado_em: null });

    // ------------------------------------------- 1. o endereço `IP:porta`
    {
      const aba = await abaNova({ servidores: [daConta(`127.0.0.1:${PORTA}`)] });
      const r = await clicarOCartao(aba, "Casa da VPS", "1-endereco");
      confere("1 o cartão da conta com o endereço entra no servidor", r.entrou, JSON.stringify(r));
      confere("1 o cartão da conta com o endereço não abre o diálogo", !r.dialogo, JSON.stringify(r));
      confere("5 nada estoura no console (1)", aba.erros.length === 0, aba.erros.join(" | "));
      await aba.context().close();
    }
    // --------------------------------------------- 2. o endereço `#CÓDIGO`
    {
      const aba = await abaNova({ servidores: [daConta(`#${CODIGO}`)] });
      const r = await clicarOCartao(aba, "Casa da VPS", "2-codigo");
      confere("2 o cartão da conta com o código entra no servidor", r.entrou, JSON.stringify(r));
      confere("2 o cartão da conta com o código não abre o diálogo", !r.dialogo, JSON.stringify(r));
      confere("5 nada estoura no console (2)", aba.erros.length === 0, aba.erros.join(" | "));
      await aba.context().close();
    }
    // ------------------------------------------------- 3. a VPS da conta
    {
      const aba = await abaNova({ daVps: [{ id: "v1", codigo: CODIGO, nome: "Na VPS", estado: "no_ar" }] });
      const r = await clicarOCartao(aba, "Na VPS", "3-vps");
      confere("3 o cartão da VPS da conta entra no servidor", r.entrou, JSON.stringify(r));
      confere("3 o cartão da VPS da conta não abre o diálogo", !r.dialogo, JSON.stringify(r));
      confere("5 nada estoura no console (3)", aba.erros.length === 0, aba.erros.join(" | "));
      await aba.context().close();
    }
    // ------------------------------- 4. sem como entrar: o diálogo de antes
    {
      const aba = await abaNova({ servidores: [daConta("203.0.113.7:8383", "sem-impressao")] });
      const r = await clicarOCartao(aba, "Casa da VPS", "4-sem-impressao");
      confere("4 o cartão sem impressão não entra", !r.entrou, JSON.stringify(r));
      confere("4 o cartão sem impressão cai no diálogo, com a frase", r.dialogo && Boolean(r.erro), JSON.stringify(r));
      confere("5 nada estoura no console (4)", aba.erros.length === 0, aba.erros.join(" | "));
      await aba.context().close();
    }
  } catch (falha) {
    falhas.push(`a bancada estourou: ${falha?.stack ?? falha}`);
  } finally {
    await navegador?.close().catch(() => {});
    for (const processo of processos) { try { processo.stdin?.end(); processo.kill(); } catch {} }
    pagina.close();
    fs.rmSync(pagina.pasta, { recursive: true, force: true });
  }
  if (falhas.length) {
    console.error(falhas.map((f) => `FALHOU ${f}`).join("\n"));
    process.exit(1);
  }
  console.log(`ok (${motor}): o cartão de um servidor da conta entra direto, sem o diálogo`);
})();
