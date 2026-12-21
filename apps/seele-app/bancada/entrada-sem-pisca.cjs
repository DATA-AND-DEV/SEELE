// **A entrada não pisca com a interface antiga** (21/12, pedido do Alexandre:
// a página e o aplicativo mostravam a interface antiga por um instante e só
// depois a nova).
//
// A causa: o `index.html` traz `#tela-boot` na composição antiga, e são
// `composicao-0174.js` e `ramal.js` (a moldura e o tema, no computador), do fim
// da página, que a montam como a nova. Até eles rodarem, o navegador pintava a
// antiga. Esta bancada prende a causa e não o tempo da máquina: ela **atrasa**
// a chegada dos dois (600 ms e 900 ms; a do tema do celular, 900 ms), e confere, em cada quadro
// (`requestAnimationFrame`, antes de cada pintura), que a entrada só está à
// vista já recomposta, com a moldura do Ramal onde ela existe, e no tema
// escolhido. No app, a resposta do disco ao tema também chega atrasada, e a
// entrada a espera; presa, a entrada aparece mesmo assim em 1 s.
//
// E o fundo: enquanto a entrada se esconde, o que se vê é o fundo da página, e
// ele já é o da entrada, no tema escolhido (`tema-cedo.js`, no `<head>`, e
// `tela-boot.css`). Sem isso, quem escolheu o claro via o fundo escuro piscar
// antes da entrada clara.
//
// E a outra metade: uma composição que quebra no meio não deixa a entrada
// escondida para sempre (a marca é de `entrada-pronta.js`, um script à parte),
// e uma pergunta do tema que não volta também não. Nem um `entrada-pronta.js`
// que não chega ou quebra: a reserva por tempo de `tema-cedo.js` a solta 3 s
// depois do `DOMContentLoaded` (revisão do Snake).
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
  // A cor que se vê no meio da área da entrada: o primeiro fundo não
  // transparente de quem está ali (uma entrada escondida não é alvo, e o
  // ponto cai no corpo da página).
  const fundoVisivel = () => {
    let no = document.elementFromPoint(innerWidth * 0.75, innerHeight * 0.5) ?? document.documentElement;
    for (; no; no = no.parentElement) {
      const cor = getComputedStyle(no).backgroundColor;
      if (cor && cor !== "transparent" && cor !== "rgba(0, 0, 0, 0)") return cor;
    }
    return null;
  };
  const olhar = () => {
    const boot = document.getElementById("tela-boot");
    const estilo = boot ? getComputedStyle(boot) : null;
    window.__quadros.push({
      ms: Math.round(performance.now() - t0),
      vista: Boolean(boot && !boot.hidden && boot.getClientRects().length && estilo.visibility !== "hidden" && estilo.opacity !== "0"),
      // A composição de verdade (o que `composicao-0174.js` e `ramal.js`
      // montam), e não só a marca: uma marca posta antes da hora não passa.
      recomposta: Boolean(boot?.querySelector(".inicio-conectar")),
      moldura: boot?.dataset.moldura ?? null,
      tema: document.documentElement.dataset.tema ?? null,
      marcada: Boolean(boot?.hasAttribute("data-composta")),
      fundo: fundoVisivel(),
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

// Tudo pelo argumento: a função vai à página como texto, sem o que a cerca.
function preparo({ casca, tabela, tema, prender, noAparelho }) {
  {
    // A escolha do celular, guardada no aparelho (`celular-ramal.js`).
    if (noAparelho) localStorage.setItem("seele.celular.aparencia", noAparelho);
    // A escolha lembrada na origem, só na página (o app a guarda no disco, pelo
    // Tauri). Só na primeira carga: a bancada não recarrega.
    if (tema && casca === "pagina") localStorage.setItem("seele.tema-da-janela", tema);
    if (casca !== "pagina") {
      window.__TAURI__ = {
        core: { invoke: async (cmd) => {
          // O disco do app responde depois de a entrada aparecer.
          // Ou não responde nunca (`prender`): a entrada aparece mesmo assim.
          if (cmd === "tema_da_janela") return new Promise((r) => { if (!prender) setTimeout(() => r(tema ?? "escuro"), 300); });
          return Object.hasOwn(tabela, cmd) ? tabela[cmd] : null;
        } },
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
  }
}

async function caso(browser, porta, { casca, claro, quebrar = false, prender = false, janelaOposta = false, guardadoNoAparelho = false, semPronta = false, prontaQuebrada = false }) {
  // O sistema da página fica no tema oposto ao escolhido: a escolha é a da
  // origem, e não a do sistema. O app abre a janela já na cor guardada
  // (`main.rs`, `.theme(tema.nativo())`), e a página vê essa cor; com
  // `janelaOposta`, a janela não a passou à página (o pior caso), e a entrada
  // espera a leitura do disco. No celular, o tema é o do aparelho, ou o
  // escolhido e guardado nele (`guardadoNoAparelho`, com o aparelho no oposto).
  const sistemaClaro = casca === "pagina" || janelaOposta || guardadoNoAparelho ? !claro : claro;
  const contexto = await browser.newContext({ viewport: casca === "celular" ? { width: 390, height: 844 } : { width: 1280, height: 800 }, colorScheme: sistemaClaro ? "light" : "dark" });
  const page = await contexto.newPage();
  const erros = [];
  page.on("pageerror", (e) => erros.push(String(e)));
  // Só esta origem: a página não sai para a rede.
  await page.route(/^https?:/, async (rota) => {
    const url = rota.request().url();
    if (!url.startsWith(`http://127.0.0.1:${porta}/`)) return rota.abort();
    // O último script não chega: só a reserva por tempo solta a entrada.
    if (semPronta && url.includes("/entrada-pronta.js")) return rota.abort();
    // O `ramal.js` chega depois do `composicao-0174.js`: um quadro entre os
    // dois mostraria a entrada recomposta e ainda sem a moldura.
    if (url.includes("composicao-0174.js")) await new Promise((r) => setTimeout(r, ATRASO));
    if (url.includes("/ramal.js")) await new Promise((r) => setTimeout(r, ATRASO + 300));
    // O tema do celular (`celular-ramal.js`) também chega tarde: até ele, o
    // fundo é o que o `<head>` pôs. Tarde como o `ramal.js`: o WebKit só pinta
    // o primeiro quadro depois de uns 450 ms, e um atraso menor que isso
    // esconderia dele o fundo errado.
    if (url.includes("/celular-ramal.js")) await new Promise((r) => setTimeout(r, ATRASO + 300));
    return rota.continue();
  });
  await page.addInitScript(sondarOsQuadros);
  const tema = casca === "celular" ? null : claro ? "claro" : "escuro";
  const noAparelho = guardadoNoAparelho ? (claro ? "claro" : "escuro") : null;
  await page.addInitScript(preparo, { casca, tabela: TAURI, tema, prender, noAparelho });
  await page.goto(`http://127.0.0.1:${porta}/`);
  // Sem a marca do último script, a reserva vem 3 s depois do DOMContentLoaded.
  await page.waitForTimeout(semPronta || prontaQuebrada ? 5500 : 2700);
  const quadros = await page.evaluate(() => window.__quadros);
  // A casca é a pedida: sem isto, um preparo quebrado rodaria tudo como página.
  const naPagina = await page.evaluate(() => ({ ponte: PONTE_NO_LUGAR_DO_TAURI, casca: document.documentElement.dataset.casca }));
  assert.equal(naPagina.ponte, casca === "pagina", `${casca}: a ponte do navegador ${naPagina.ponte ? "ligou" : "não ligou"}`);
  if (casca === "celular") assert.equal(naPagina.casca, "celular", "a casca do celular não ligou");
  const fim = await page.evaluate(() => {
    const boot = document.getElementById("tela-boot");
    return { composta: boot.hasAttribute("data-composta"), visibilidade: getComputedStyle(boot).visibility };
  });
  await contexto.close();
  // Com a composição quebrada de propósito não há `.inicio-conectar`: ali o
  // que vale é a entrada não aparecer antes da marca, e aparecer depois dela.
  // No computador (app e página larga) a nova tem também a moldura do Ramal.
  const larga = casca !== "celular";
  const nova = (q) => (quebrar ? q.marcada : q.recomposta && (!larga || q.moldura === "ramal"));
  // Com a pergunta do tema presa, a entrada aparece no tema de agora, mas aparece.
  const antigos = quadros.filter((q) => q.vista && !nova(q));
  // O tema de cada quadro à vista é o do fim: a escolha lembrada no
  // computador, o do aparelho no celular.
  const temaFinal = quadros.at(-1)?.tema;
  if (larga && !quebrar && !prender) assert.equal(temaFinal, tema, `${casca}: o tema final não é o escolhido`);
  if (noAparelho) assert.equal(temaFinal, noAparelho, "celular: o tema final não é o guardado no aparelho");
  const noTemaErrado = quadros.filter((q) => q.vista && q.tema !== temaFinal);
  const nome = `${nomeDoMotor} · ${casca} · ${claro ? "claro" : "escuro"}${quebrar ? " · composição quebrada" : ""}${prender ? " · tema preso" : ""}${janelaOposta ? " · janela no tema oposto" : ""}${guardadoNoAparelho ? " · escolhido no aparelho" : ""}${semPronta ? " · sem entrada-pronta.js" : ""}${prontaQuebrada ? " · entrada-pronta.js quebrado" : ""}`;
  // O fundo de cada quadro, desde o primeiro, é o do fim. Não vale com a
  // composição quebrada (a entrada do fim não é a nova) nem com a janela no
  // tema oposto (antes da leitura do disco não há como saber a escolha).
  const fundoFinal = quadros.at(-1)?.fundo;
  const fundoTrocado = quebrar || janelaOposta ? [] : quadros.filter((q) => q.fundo !== fundoFinal);
  assert.equal(antigos.length, 0, `${nome}: a entrada antiga ficou à vista em ${antigos.length} quadro(s), de ${antigos[0]?.ms} a ${antigos.at(-1)?.ms} ms`);
  assert.equal(noTemaErrado.length, 0, `${nome}: a entrada apareceu em ${noTemaErrado.length} quadro(s) no tema ${noTemaErrado[0]?.tema} antes do ${temaFinal}`);
  assert.equal(fundoTrocado.length, 0, `${nome}: o fundo piscou em ${fundoTrocado.length} quadro(s), ${fundoTrocado[0]?.fundo} até ${fundoTrocado.at(-1)?.ms} ms, antes do ${fundoFinal}`);
  assert.equal(fim.composta, true, `${nome}: a entrada não recebeu a marca de composta`);
  assert.equal(fim.visibilidade, "visible", `${nome}: a entrada ficou escondida depois da composição`);
  if (quebrar) assert.ok(erros.some((e) => e.includes("composição quebrada de propósito")), `${nome}: a quebra não aconteceu: ${erros.join(" | ")}`);
  if (prontaQuebrada) assert.ok(erros.some((e) => e.includes("entrada-pronta quebrada de propósito")), `${nome}: a quebra não aconteceu: ${erros.join(" | ")}`);
  console.log(`ok — ${nome}: ${quadros.length} quadros, nenhum com a entrada antiga à vista; ${quebrar || prender || semPronta || prontaQuebrada ? "a entrada aparece mesmo assim" : "a entrada aparece recomposta"}`);
}

(async () => {
  const normal = servir();
  // A composição que quebra no meio: a marca ainda sai, pelo `finally`.
  const quebrada = servir({ trocas: { "composicao-0174.js": [["  const esquerda = boot?.querySelector(\".boot-esq\");", "  throw new Error(\"composição quebrada de propósito\");\n  const esquerda = boot?.querySelector(\".boot-esq\");"]] } });
  await new Promise((ok) => normal.listen(0, "127.0.0.1", ok));
  await new Promise((ok) => quebrada.listen(0, "127.0.0.1", ok));
  // O último script quebra logo na primeira linha: a marca dele nunca sai.
  const prontaQuebrada = servir({ trocas: { "entrada-pronta.js": [["\"use strict\";", "\"use strict\";\nthrow new Error(\"entrada-pronta quebrada de propósito\");"]] } });
  await new Promise((ok) => prontaQuebrada.listen(0, "127.0.0.1", ok));
  const browser = await motor.launch({ headless: true });
  try {
    for (const casca of ["app", "pagina", "celular"]) {
      for (const claro of [false, true]) await caso(browser, normal.address().port, { casca, claro });
    }
    await caso(browser, quebrada.address().port, { casca: "app", claro: false, quebrar: true });
    await caso(browser, normal.address().port, { casca: "app", claro: true, prender: true });
    await caso(browser, normal.address().port, { casca: "app", claro: true, janelaOposta: true });
    await caso(browser, normal.address().port, { casca: "app", claro: false, janelaOposta: true });
    for (const claro of [false, true]) await caso(browser, normal.address().port, { casca: "celular", claro, guardadoNoAparelho: true });
    for (const casca of ["app", "pagina", "celular"]) await caso(browser, normal.address().port, { casca, claro: false, semPronta: true });
    await caso(browser, prontaQuebrada.address().port, { casca: "pagina", claro: true, prontaQuebrada: true });
    console.log(`entrada sem pisca (${nomeDoMotor}): com a composição e a moldura atrasadas ${ATRASO} e ${ATRASO + 300} ms e o tema do disco atrasado, nenhum quadro pinta a entrada antiga nem no tema errado, nem um fundo diferente do da entrada, no app, na página e no celular, no escuro e no claro; e nem uma composição quebrada, nem a pergunta do tema presa, nem um entrada-pronta.js que não chega ou quebra deixam a entrada escondida.`);
  } finally {
    await browser.close();
    normal.close();
    quebrada.close();
    prontaQuebrada.close();
  }
})().catch((e) => { console.error(e); process.exit(1); });
