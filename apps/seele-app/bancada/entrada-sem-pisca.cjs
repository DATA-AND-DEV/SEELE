// **A entrada não pisca com a interface antiga** (21/12, pedido do Alexandre:
// a página e o aplicativo mostravam a interface antiga por um instante e só
// depois a nova).
//
// A causa: o `index.html` traz `#tela-boot` na composição antiga, e é
// `composicao-0174.js`, o último script da página, que a monta como a nova.
// Até ele rodar, o navegador pintava a antiga. Esta bancada prende a causa e
// não o tempo da máquina: ela **atrasa** a chegada de `composicao-0174.js`
// (600 ms), e conta, em cada quadro (`requestAnimationFrame`, antes de cada
// pintura), se a entrada estava à vista sem ter sido recomposta. Com a
// entrada pintando antes da composição, o atraso a deixa à vista por dezenas
// de quadros; com o conserto, por nenhum.
//
// E a outra metade: uma falha no meio da composição não deixa a entrada
// escondida para sempre (a marca sai no `finally`).
//
// Casos: o app do computador (a ponte do Tauri simulada), a página (a ponte do
// navegador, sem Tauri) e o celular (a casca `celular`); escuro e claro; com
// `--webkit`, no WebKit.
//
// Rodar:  PLAYWRIGHT=… node apps/seele-app/bancada/entrada-sem-pisca.cjs [--webkit]

const path = require("node:path");
const assert = require("node:assert/strict");
const { servir, respostas } = require(path.join(__dirname, "telas.cjs"));
const pw = require("./playwright.cjs");
const webkit = process.argv.includes("--webkit");
const motor = webkit ? pw.webkit() : pw.chromium();
const nomeDoMotor = webkit ? "webkit" : "chromium";
const ATRASO = 600;

/** Em cada quadro: a entrada existe, está à vista, já foi recomposta? */
function sondarOsQuadros() {
  const t0 = performance.now();
  window.__quadros = [];
  const olhar = () => {
    const boot = document.getElementById("tela-boot");
    const estilo = boot ? getComputedStyle(boot) : null;
    window.__quadros.push({
      ms: Math.round(performance.now() - t0),
      vista: Boolean(boot && !boot.hidden && boot.getClientRects().length && estilo.visibility !== "hidden" && estilo.opacity !== "0"),
      // A composição de verdade (o que `composicao-0174.js` monta), e não só
      // a marca: uma marca posta antes da hora não passa por aqui.
      recomposta: Boolean(boot?.querySelector(".inicio-conectar")),
      marcada: Boolean(boot?.hasAttribute("data-composta")),
    });
    if (performance.now() - t0 < 2500) requestAnimationFrame(olhar);
  };
  requestAnimationFrame(olhar);
}

const TAURI = respostas({
  snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [],
  exclusao_do_som_da_captura: "Excluido", som_da_tela: { volume: 1, calada: false },
  limite_da_mensagem: 4096, previas_consentidas: [],
});

function preparo(casca) {
  return (tabela) => {
    if (casca !== "pagina") {
      window.__TAURI__ = {
        core: { invoke: async (cmd) => (Object.hasOwn(tabela, cmd) ? tabela[cmd] : null) },
        app: { getVersion: async () => "2.1.0" },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }
    if (casca === "celular") {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = "celular";
        o.disconnect();
      }).observe(document, { childList: true });
    }
  };
}

async function caso(browser, porta, { casca, claro, quebrar = false }) {
  const contexto = await browser.newContext({ viewport: casca === "celular" ? { width: 390, height: 844 } : { width: 1280, height: 800 }, colorScheme: claro ? "light" : "dark" });
  const page = await contexto.newPage();
  const erros = [];
  page.on("pageerror", (e) => erros.push(String(e)));
  // Só esta origem: a página não sai para a rede.
  await page.route(/^https?:/, async (rota) => {
    const url = rota.request().url();
    if (!url.startsWith(`http://127.0.0.1:${porta}/`)) return rota.abort();
    if (url.includes("composicao-0174.js")) await new Promise((r) => setTimeout(r, ATRASO));
    return rota.continue();
  });
  await page.addInitScript(sondarOsQuadros);
  await page.addInitScript(preparo(casca), TAURI);
  await page.goto(`http://127.0.0.1:${porta}/`);
  await page.waitForTimeout(2700);
  const quadros = await page.evaluate(() => window.__quadros);
  const fim = await page.evaluate(() => {
    const boot = document.getElementById("tela-boot");
    return { composta: boot.hasAttribute("data-composta"), visibilidade: getComputedStyle(boot).visibility };
  });
  await contexto.close();
  // Com a composição quebrada de propósito não há `.inicio-conectar`: ali o
  // que vale é a entrada não aparecer antes da marca, e aparecer depois dela.
  const antigos = quadros.filter((q) => q.vista && !(quebrar ? q.marcada : q.recomposta));
  const nome = `${nomeDoMotor} · ${casca} · ${claro ? "claro" : "escuro"}${quebrar ? " · composição quebrada" : ""}`;
  assert.equal(antigos.length, 0, `${nome}: a entrada antiga ficou à vista em ${antigos.length} quadro(s), de ${antigos[0]?.ms} a ${antigos.at(-1)?.ms} ms`);
  assert.equal(fim.composta, true, `${nome}: a entrada não recebeu a marca de composta`);
  assert.equal(fim.visibilidade, "visible", `${nome}: a entrada ficou escondida depois da composição`);
  if (quebrar) assert.ok(erros.some((e) => e.includes("composição quebrada de propósito")), `${nome}: a quebra não aconteceu: ${erros.join(" | ")}`);
  console.log(`ok — ${nome}: ${quadros.length} quadros, nenhum com a entrada antiga à vista; ${quebrar ? "a entrada aparece mesmo assim" : "a entrada aparece recomposta"}`);
}

(async () => {
  const normal = servir();
  // A composição que quebra no meio: a marca ainda sai, pelo `finally`.
  const quebrada = servir({ trocas: { "composicao-0174.js": [["  const esquerda = boot?.querySelector(\".boot-esq\");", "  throw new Error(\"composição quebrada de propósito\");\n  const esquerda = boot?.querySelector(\".boot-esq\");"]] } });
  await new Promise((ok) => normal.listen(0, "127.0.0.1", ok));
  await new Promise((ok) => quebrada.listen(0, "127.0.0.1", ok));
  const browser = await motor.launch({ headless: true });
  try {
    for (const casca of ["app", "pagina", "celular"]) {
      for (const claro of [false, true]) await caso(browser, normal.address().port, { casca, claro });
    }
    await caso(browser, quebrada.address().port, { casca: "app", claro: false, quebrar: true });
    console.log(`entrada sem pisca (${nomeDoMotor}): com a composição atrasada ${ATRASO} ms, nenhum quadro pinta a entrada antiga, no app, na página e no celular, no escuro e no claro; e uma composição quebrada não deixa a entrada escondida.`);
  } finally {
    await browser.close();
    normal.close();
    quebrada.close();
  }
})().catch((e) => { console.error(e); process.exit(1); });
