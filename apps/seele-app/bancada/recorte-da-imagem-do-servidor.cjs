// **O recorte da imagem do servidor** (2.0.2, pedido do dono: «o recorte da
// imagem do servidor»), num navegador de verdade.
//
//     node apps/seele-app/bancada/recorte-da-imagem-do-servidor.cjs \
//       [target/wasm32-unknown-unknown/release/seele_web.wasm]
//
// (`cargo build --release -p seele-web --target wasm32-unknown-unknown
// --features prova`, ou `cargo xtask web`, compila o `.wasm`. Sem ele, só a
// parte do aplicativo roda, e a bancada diz que pulou a da página.)
//
// # O que ela mede
//
// **No aplicativo, com a ponte do Tauri simulada** (`telas.cjs`), como dono
// da «Casa do Lago», em Configurações do servidor → «Escolher imagem»:
//
// 1. a escolha abre a **camada de recorte do perfil** (`#recorte`), com a
//    moldura quadrada e o título da imagem do servidor;
// 2. **Confirmar direto pega o centro**: o comando recebe o quadrado do meio,
//    em pixels da imagem inteira;
// 3. **aproximada e arrastada**, o comando recebe o pedaço que estava dentro
//    da moldura: quadrado, menor, deslocado para onde a moldura foi, e dentro
//    da imagem;
// 4. **cancelar não muda nada** e solta a imagem que esperava;
// 5. a recusa do arquivo (o HEIC) é dita no bloco, e o recorte nem abre;
// 6. a imagem animada avisa que fica o primeiro quadro, parado.
//
// **Na página, com a ponte e o `.wasm` de verdade** (se o caminho dele vier):
// `aplicar_imagem_recortada_do_server` recorta a imagem que espera pelo
// `perfil_recortar` e a encolhe pelo `perfil_icone`, e o `SetServerIcon` leva
// um PNG quadrado de 256 px, dentro de 8 KiB, com as cores do pedaço escolhido.
//
// Sai com 0 só se tudo passar. Com `SEELE_PREVIEW_DIR`, grava a camada aberta
// e a configuração depois de trocar.

"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");
const engines = require("./playwright.cjs");

const [caminhoDoWasm] = process.argv.slice(2).filter((argumento) => !argumento.startsWith("--"));
const UI = path.resolve(__dirname, "../ui");
const PRAZO = 15_000;
const PREVIAS = process.env.SEELE_PREVIEW_DIR || null;
if (PREVIAS) fs.mkdirSync(PREVIAS, { recursive: true });

const TIPOS = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".json": "application/json",
  ".webmanifest": "application/manifest+json",
  ".woff2": "font/woff2",
};

/** A `ui/` com o `.wasm` ao lado, servida com os cabeçalhos da origem do web app. */
function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "recorte-do-servidor-"));
  fs.cpSync(UI, pasta, { recursive: true });
  fs.copyFileSync(caminhoDoWasm, path.join(pasta, "seele_web.wasm"));
  const servidor = http.createServer((pedido, resposta) => {
    const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    const arquivo = path.join(pasta, nome);
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      resposta.writeHead(404).end();
      return;
    }
    resposta.writeHead(200, { ...cabecalhosDaOrigem(`/${nome}`), "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream" });
    resposta.end(fs.readFileSync(arquivo));
  });
  servidor.on("close", () => fs.rmSync(pasta, { recursive: true, force: true }));
  return servidor;
}

/**
 * A imagem de teste, num canvas da página: a metade esquerda vermelha e a
 * direita azul. De qualquer pixel do que sai se lê de que metade ele veio.
 */
function naPagina() {
  window.__imagemDeTeste = async (largura, altura) => {
    const tela = document.createElement("canvas");
    tela.width = largura;
    tela.height = altura;
    const pincel = tela.getContext("2d");
    pincel.fillStyle = "rgb(200, 30, 30)";
    pincel.fillRect(0, 0, largura / 2, altura);
    pincel.fillStyle = "rgb(30, 30, 200)";
    pincel.fillRect(largura / 2, 0, largura / 2, altura);
    const blob = await new Promise((resolver) => tela.toBlob(resolver, "image/png"));
    return { dataUri: tela.toDataURL("image/png"), bytes: new Uint8Array(await blob.arrayBuffer()) };
  };
}

// ------------------------------------------------------------- o aplicativo

/** A ponte do Tauri: o escolher devolve `window.__escolha` (ou a recusa), e tudo fica anotado. */
function ponte({ fixas, retrato1 }) {
  window.__chamadas = [];
  window.__retrato = retrato1;
  window.__escolha = null;
  window.__recusa = null;
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        window.__chamadas.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) });
        if (cmd === "snapshot") return window.__retrato;
        if (cmd === "onde_estou") return "Outro";
        if (cmd === "sessoes") return null;
        if (cmd === "microfones" || cmd === "saidas") return [];
        if (cmd === "regras_do_icone_do_server") return { limite_bytes: 8192, lado: 256 };
        if (cmd === "escolher_imagem_do_server_para_recortar") {
          if (window.__recusa) throw window.__recusa;
          return window.__escolha;
        }
        return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

async function noAplicativo(browser, origem, falhas) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
  page.setDefaultTimeout(PRAZO);
  const erros = [];
  page.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  const R = retrato({ server: "Casa do Lago" });
  await page.addInitScript(naPagina);
  await page.addInitScript(ponte, { fixas: respostas(), retrato1: R });
  await page.goto(origem);
  await page.waitForFunction(() => typeof recortarAImagem === "function" && typeof abrirServer === "function");
  await page.evaluate((r) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    desenhar(r);
  }, R);
  await page.waitForTimeout(300);
  await page.click("#menu-servidor-abrir");
  await page.click("#menu-servidor-configuracoes");
  await page.waitForTimeout(300);
  await page.evaluate(() => abrirSecao("secao-servidor"));
  await page.waitForSelector("#server-icone-escolher", { state: "visible" });

  const chamadas = (cmd) => page.evaluate((cmd) => window.__chamadas.filter((c) => c.cmd === cmd).map((c) => c.args), cmd);
  const recorteAberto = (aberto) =>
    page.waitForFunction((aberto) => document.getElementById("recorte").hidden !== aberto, aberto);
  /** Escolhe a imagem de teste (`largura × altura`) e espera o recorte abrir com a prévia. */
  const escolher = async (largura, altura, animada = false) => {
    await page.evaluate(async ({ largura, altura, animada }) => {
      const { dataUri } = await window.__imagemDeTeste(largura, altura);
      window.__escolha = { escolheu: true, alca: 7, previa: dataUri, largura, altura, animada };
    }, { largura, altura, animada });
    await page.click("#server-icone-escolher");
    await recorteAberto(true);
    await page.waitForFunction(() => { const i = document.getElementById("recorte-imagem"); return i.complete && i.naturalWidth > 0; });
    await page.waitForTimeout(150);
  };
  const fazer = async (caso, corpo) => {
    try {
      await corpo();
      console.log(`ok aplicativo: ${caso}`);
    } catch (falha) {
      falhas.push(`aplicativo: ${caso}: ${falha.message}`);
      await page.screenshot({ path: path.join(os.tmpdir(), `recorte-do-servidor-falha-${caso.replace(/[^a-z0-9]+/gi, "-")}.png`) });
      if (!(await page.evaluate(() => document.getElementById("recorte").hidden))) await page.keyboard.press("Escape");
    }
  };

  await fazer("a escolha abre o recorte do perfil, quadrado, com o título do servidor", async () => {
    await escolher(1200, 600);
    const visto = await page.evaluate(() => {
      const moldura = document.querySelector("#recorte .recorte-moldura").getBoundingClientRect();
      return {
        lado: document.getElementById("recorte").dataset.lado,
        titulo: document.getElementById("recorte-titulo").textContent,
        largura: moldura.width,
        altura: moldura.height,
        raio: getComputedStyle(document.querySelector("#recorte .recorte-moldura")).borderTopLeftRadius,
      };
    });
    assert.equal(visto.lado, "Servidor");
    assert.equal(visto.titulo, "Recortar a imagem do servidor");
    assert.ok(visto.largura > 100 && Math.abs(visto.largura - visto.altura) <= 1, `a moldura não é quadrada: ${JSON.stringify(visto)}`);
    assert.notEqual(visto.raio, "0px", "a moldura tinha de ter os cantos da imagem do servidor");
    if (PREVIAS) await page.screenshot({ path: path.join(PREVIAS, "recorte-servidor-aberto.png") });
  });

  await fazer("Confirmar direto pega o quadrado do meio", async () => {
    await page.click("#recorte-confirmar");
    await recorteAberto(false);
    await page.waitForFunction(() => window.__chamadas.some((c) => c.cmd === "aplicar_imagem_recortada_do_server"));
    assert.deepEqual(await chamadas("aplicar_imagem_recortada_do_server"),
      [{ alca: 7, recorte: { x: 300, y: 0, largura: 600, altura: 600 } }]);
  });

  await fazer("aproximada e arrastada, sai o pedaço da moldura", async () => {
    await escolher(1200, 600);
    for (let i = 0; i < 4; i += 1) await page.click("#recorte-mais");
    await page.focus("#recorte-palco");
    for (let i = 0; i < 6; i += 1) await page.keyboard.press("ArrowRight");
    await page.waitForTimeout(100);
    await page.keyboard.press("Enter");
    await recorteAberto(false);
    await page.waitForFunction(() => window.__chamadas.filter((c) => c.cmd === "aplicar_imagem_recortada_do_server").length === 2);
    const { recorte } = (await chamadas("aplicar_imagem_recortada_do_server"))[1];
    assert.equal(recorte.largura, recorte.altura, `o pedaço não é quadrado: ${JSON.stringify(recorte)}`);
    assert.ok(recorte.largura < 600, `o zoom não encolheu o pedaço: ${JSON.stringify(recorte)}`);
    assert.ok(recorte.x + recorte.largura / 2 > 600, `a moldura foi para a direita e o pedaço não: ${JSON.stringify(recorte)}`);
    assert.ok(recorte.x >= 0 && recorte.y >= 0 && recorte.x + recorte.largura <= 1200 && recorte.y + recorte.altura <= 600,
      `o pedaço saiu da imagem: ${JSON.stringify(recorte)}`);
  });

  await fazer("cancelar não muda nada e solta a imagem", async () => {
    await escolher(800, 800);
    await page.click("#recorte-cancelar");
    await recorteAberto(false);
    await page.waitForTimeout(200);
    assert.equal((await chamadas("aplicar_imagem_recortada_do_server")).length, 2, "cancelar mandou a imagem");
    assert.deepEqual(await chamadas("esquecer_imagem_a_recortar"), [{ alca: 7 }]);
    assert.ok(await page.evaluate(() => document.getElementById("server-servidor-erro").hidden), "cancelar não é erro");
  });

  await fazer("a recusa do arquivo é dita, e o recorte não abre", async () => {
    await page.evaluate(() => { window.__recusa = "Heic"; });
    await page.click("#server-icone-escolher");
    await page.waitForFunction(() => !document.getElementById("server-servidor-erro").hidden);
    const visto = await page.evaluate(() => ({
      erro: document.getElementById("server-servidor-erro").textContent,
      esperado: FRASES_DOS_PERFIS.imagem.Heic,
      recorte: !document.getElementById("recorte").hidden,
    }));
    assert.equal(visto.erro, visto.esperado);
    assert.equal(visto.recorte, false);
    await page.evaluate(() => { window.__recusa = null; });
  });

  await fazer("a animada avisa que fica o primeiro quadro", async () => {
    await escolher(600, 400, true);
    const nota = await page.evaluate(() => document.getElementById("recorte-nota").textContent);
    assert.match(nota, /primeiro quadro/);
    await page.keyboard.press("Escape");
    await recorteAberto(false);
  });

  if (erros.length) falhas.push(`aplicativo: a página lançou: ${erros.join(" | ")}`);
  await page.close();
}

// ------------------------------------------------------- a página, com o .wasm

async function naPaginaDeVerdade(browser, origem, falhas) {
  const page = await browser.newPage({ viewport: { width: 1600, height: 919 } });
  page.setDefaultTimeout(PRAZO);
  const erros = [];
  page.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  await page.addInitScript(naPagina);
  await page.goto(origem);
  await page.waitForFunction(() => typeof aplicarAImagemRecortadaDoServidor === "function" && typeof regraDoPadrao === "function");
  try {
    const visto = await page.evaluate(async () => {
      const { bytes } = await window.__imagemDeTeste(1200, 600);
      // A imagem que espera o recorte, como o `escolherAImagemParaRecortar`
      // a deixa (o seletor não abre sob o Playwright sem um gesto).
      IMAGEM_A_RECORTAR.proxima += 1;
      IMAGEM_A_RECORTAR.alca = IMAGEM_A_RECORTAR.proxima;
      IMAGEM_A_RECORTAR.bytes = bytes;
      // Uma sessão de mentira (a costura de `sessaoDaPonte`): o ícone pelo
      // `perfil_icone` de verdade, e o `aplicar_icone_do_server` anotado.
      const w = (await carregarOWasmDaPagina()).instancia.exports;
      const memoria = () => new Uint8Array(w.memory.buffer);
      const anotados = [];
      sessaoDaPonte.atual = {
        perfil: {
          icone(entrada) {
            const p = w.alocar(entrada.length);
            memoria().set(entrada, p);
            try {
              const codigo = w.perfil_icone(p, entrada.length);
              const saida = memoria().slice(w.saida_ptr(), w.saida_ptr() + w.saida_len());
              return codigo === 0 ? { png: saida } : { falha: new TextDecoder().decode(saida) };
            } finally {
              w.liberar(p, entrada.length);
            }
          },
        },
        atender(comando, args) {
          anotados.push({ comando, args });
          return { resposta: null };
        },
      };
      await aplicarAImagemRecortadaDoServidor(IMAGEM_A_RECORTAR.alca, { x: 600, y: 0, largura: 600, altura: 600 });
      const enviado = anotados.find((a) => a.comando === "aplicar_icone_do_server");
      const png = new Uint8Array(enviado.args.icone);
      const imagem = await createImageBitmap(new Blob([png], { type: "image/png" }));
      const tela = document.createElement("canvas");
      tela.width = imagem.width;
      tela.height = imagem.height;
      const pincel = tela.getContext("2d");
      pincel.drawImage(imagem, 0, 0);
      const pixels = pincel.getImageData(0, 0, imagem.width, imagem.height).data;
      let vermelhos = 0;
      for (let i = 0; i < pixels.length; i += 4) if (pixels[i] > pixels[i + 2]) vermelhos += 1;
      let solta = false;
      try {
        await aplicarAImagemRecortadaDoServidor(IMAGEM_A_RECORTAR.alca, { x: 0, y: 0, largura: 10, altura: 10 });
      } catch (falha) {
        solta = falha === "Mudou";
      }
      return { bytes: png.length, largura: imagem.width, altura: imagem.height, vermelhos, solta, comandos: anotados.map((a) => a.comando) };
    });
    // Antes do ícone, a ponte pergunta se o servidor fala o 18 (a versão
    // animada, 0479c283/6160416e); a sessão de mentira não responde que sim, e
    // nada além do PNG sobe.
    assert.deepEqual(visto.comandos, ["fala_o_banner", "aplicar_icone_do_server"]);
    assert.ok(visto.bytes <= 8192, `o ícone passou do teto: ${visto.bytes} bytes`);
    assert.deepEqual([visto.largura, visto.altura], [256, 256]);
    assert.equal(visto.vermelhos, 0, "o ícone tinha de ser só o azul da metade direita");
    assert.ok(visto.solta, "a alça usada tinha de dar «Mudou» na segunda vez");
    console.log("ok página: o .wasm recorta o pedaço e o encolhe a um PNG de 256 px dentro de 8 KiB");
  } catch (falha) {
    falhas.push(`página: ${falha.message}`);
  }
  if (erros.length) falhas.push(`página: lançou: ${erros.join(" | ")}`);
  await page.close();
}

(async () => {
  const aplicativo = servir();
  const pagina = caminhoDoWasm && fs.existsSync(caminhoDoWasm) ? servirAPagina() : null;
  await Promise.all([aplicativo, pagina].filter(Boolean).map((servidor) => new Promise((ok) => servidor.listen(0, "127.0.0.1", ok))));
  const browser = await engines[process.env.SEELE_BROWSER || "chromium"]().launch({ headless: true });
  const falhas = [];
  try {
    await noAplicativo(browser, `http://127.0.0.1:${aplicativo.address().port}/`, falhas);
    if (pagina) await naPaginaDeVerdade(browser, `http://127.0.0.1:${pagina.address().port}/`, falhas);
    else console.log("pulou a página: sem o caminho do seele_web.wasm");
  } finally {
    await browser.close();
    aplicativo.close();
    pagina?.close();
  }
  if (falhas.length) {
    console.error(`recorte-da-imagem-do-servidor: ${falhas.length} falha(s):\n${falhas.join("\n")}`);
    process.exitCode = 1;
    return;
  }
  console.log("recorte-da-imagem-do-servidor: tudo certo");
})().catch((falha) => {
  console.error(falha);
  process.exitCode = 1;
});
