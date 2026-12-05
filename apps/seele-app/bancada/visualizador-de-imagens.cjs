// **Clicar numa imagem da conversa abre ela inteira.**
//
// O relato (dono, 2.0.4 no Windows, 05/12/2026): «não dá para clicar numa
// imagem e ver em tela cheia». A 2.0.5 fez da figura do cartão um botão que
// abre `visualizador.js`: uma camada escura sobre a janela, a imagem inteira,
// zoom, arrastar, setas, COPIAR e SALVAR.
//
// O que esta bancada mede, na página de verdade (a CSP do `tauri.conf.json`),
// no Chromium (o WebView2 do Windows) e no WebKit (o WKWebView do Mac), em
// 1440×900 e 390×844:
//
//   1. o clique na figura abre a camada (`role="dialog"`, `aria-modal`), com a
//      mesma imagem, inteira e dentro da janela, o nome, «1 de 3», e o foco no X;
//   2. só as imagens já baixadas entram nas setas (ver é baixar, ADR 0027): a
//      quarta, sem prévia aberta, não conta, e nada novo é buscado;
//   3. → e ← andam, e a seta da ponta some; o GIF anima na camada;
//   4. a roda amplia em volta do cursor, o duplo clique ajusta e amplia, a
//      pinça de dois ponteiros amplia, e arrastar move a imagem ampliada sem a
//      deixar sair da tela;
//   5. clique fora da imagem fecha, e o foco volta à figura; Esc fecha;
//   6. COPIAR diz o que aconteceu (no Chromium, com a permissão, copia de fato);
//   7. SALVAR abre a confirmação de sempre POR CIMA da camada, e o Esc dela
//      não fecha a camada.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/visualizador-de-imagens.cjs
//
// Com `SEELE_PREVIEW_DIR=<pasta>`, deixa lá as capturas da camada.

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const pw = require("./playwright.cjs");
const MOTORES = [["chromium", pw.chromium()], ["webkit", pw.webkit()]];

// O GIF de `gif-na-conversa.cjs`: três quadros (vermelho, verde, azul), 64×48,
// 120 ms cada, com repetição.
const GIF =
  "R0lGODlhQAAwAIEAAP8AAAAAAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQADAAAACwAAAAAQAAw" +
  "AAAIWgABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJsqXLlzBj" +
  "ypxJs6bNmzhz6tzJs6fPn0CDCh1KtKjRo0iTKl3KtGnRgAAh+QQBDAABACwAAAAAQAAwAIEA/wAAAAAA" +
  "AAAAAAAIWgABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJsqXL" +
  "lzBjypxJs6bNmzhz6tzJs6fPn0CDCh1KtKjRo0iTKl3KtGnRgAAh+QQBDAABACwAAAAAQAAwAIEAAP8A" +
  "AAAAAAAAAAAIWgABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJ" +
  "sqXLlzBjypxJs6bNmzhz6tzJs6fPn0CDCh1KtKjRo0iTKl3KtGnRgAA7";

const agora = Math.floor(Date.now() / 1000);
const MB = 1048576;
const ANEXOS = [
  { id: 21, nome: "IMG_8459.png", bytes: 468 * 1024, imagem: [1170, 2532] },
  { id: 22, nome: "praia-deitada.jpg", bytes: Math.round(1.2 * MB), imagem: [1600, 900] },
  { id: 23, nome: "dancinha.gif", bytes: 900, gif: true, tipo: "image/gif" },
  { id: 24, nome: "nao-aberta.png", bytes: 300 * 1024, imagem: [800, 600] },
];

function conversa() {
  return ANEXOS.map((anexo, i) => ({
    id: i + 1, channel: 1, author: 2, author_nickname: "maria", at_seconds: agora - 600 + i * 30, body: "", own: false, edited: false,
    attachment: { id: anexo.id, file_name: anexo.nome, declared_type: anexo.tipo ?? "image/png", byte_size: anexo.bytes, expired: false },
  }));
}

/** As caixas da camada, para as conferências. */
const medir = () => {
  const raiz = document.getElementById("visualizador");
  if (!raiz || raiz.hidden) return { aberta: false };
  const caixa = (no) => {
    if (!no || no.hidden) return null;
    const r = no.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  };
  const imagem = raiz.querySelector(".visualizador-imagem");
  return {
    aberta: true,
    papel: raiz.getAttribute("role"),
    modal: raiz.getAttribute("aria-modal"),
    nome: raiz.querySelector(".visualizador-nome").textContent,
    detalhe: raiz.querySelector(".visualizador-detalhe").textContent,
    src: imagem.getAttribute("src")?.slice(0, 40),
    natural: [imagem.naturalWidth, imagem.naturalHeight],
    imagem: caixa(imagem),
    palco: caixa(raiz.querySelector(".visualizador-palco")),
    anterior: caixa(raiz.querySelector(".visualizador-anterior")),
    proxima: caixa(raiz.querySelector(".visualizador-proxima")),
    escala: raiz.querySelector(".visualizador-escala").textContent,
    aviso: raiz.querySelector(".visualizador-aviso").textContent,
    foco: document.activeElement?.className ?? "",
    janela: [innerWidth, innerHeight],
    zoomVisivel: getComputedStyle(raiz.querySelector(".visualizador-zoom")).display !== "none",
  };
};

const dito = (v) => JSON.stringify(v, (_, x) => (typeof x === "number" ? Math.round(x * 10) / 10 : x));

async function cena(browser, motor, largura, altura) {
  const contexto = await browser.newContext({ viewport: { width: largura, height: altura } });
  if (motor === "chromium") await contexto.grantPermissions(["clipboard-read", "clipboard-write"]);
  const page = await contexto.newPage();
  page.setDefaultTimeout(10000);
  const erros = [];
  page.on("pageerror", (erro) => erros.push(String(erro)));
  if (process.env.DEPURAR) page.on("console", (m) => console.log("console:", m.text()));
  await page.addInitScript(
    ({ table, anexos, gif }) => {
      window.testTable = table;
      window.buscas = [];
      const previa = (id) => {
        window.buscas.push(id);
        const anexo = anexos.find((a) => a.id === id);
        if (anexo.gif) return { attachment: id, image: `data:image/gif;base64,${gif}`, claimed: "image/gif", found: "image/gif", refusal: null };
        const tela = document.createElement("canvas");
        [tela.width, tela.height] = anexo.imagem;
        const tinta = tela.getContext("2d");
        const degrade = tinta.createLinearGradient(0, 0, tela.width, tela.height);
        degrade.addColorStop(0, "#23404f");
        degrade.addColorStop(1, "#f2521f");
        tinta.fillStyle = degrade;
        tinta.fillRect(0, 0, tela.width, tela.height);
        return { attachment: id, image: tela.toDataURL(), claimed: "image/png", found: "image/png", refusal: null };
      };
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            if (cmd === "prever_anexo") return previa(args.anexo);
            if (cmd === "destino_do_anexo") {
              const anexo = anexos.find((a) => a.id === args.anexo);
              return { file_name: anexo.nome, folder: "/Users/maria/Downloads", beside: `${anexo.nome} (1)` };
            }
            return Object.hasOwn(table, cmd) ? table[cmd] : null;
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    },
    {
      table: respostas({
        messages: conversa(), snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [],
        regras_de_previa: { limit: 4 * MB, types: ["image/png", "image/jpeg", "image/gif", "image/webp"] },
      }),
      anexos: ANEXOS,
      gif: GIF,
    },
  );
  return { contexto, page, erros };
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  try {
    for (const [motor, tipo] of MOTORES) {
      const browser = await tipo.launch({ headless: true });
      try {
        for (const [largura, altura] of [[1440, 900], [390, 844]]) {
          const onde = `${motor} ${largura}×${altura}`;
          const { contexto, page, erros } = await cena(browser, motor, largura, altura);
          await page.goto(`http://127.0.0.1:${server.address().port}/`);
          await page.evaluate((r) => {
            window.testTable.snapshot = r;
            $("tela-boot").hidden = true;
            $("tela-sessao").hidden = false;
            desenhar(r);
          }, retrato());
          await page.evaluate(() => sincronizarMensagens(99));
          await page.waitForFunction(() => document.querySelectorAll("#lista-mensagens .anexo").length === 4);
          // As regras chegam pela ponte no começo; garante a oferta do botão.
          await page.evaluate(() => {
            regrasDePrevia = { limit: 4 * 1048576, types: ["image/png", "image/jpeg", "image/gif", "image/webp"] };
            desenharMensagens();
          });

          // Três prévias abertas pelo botão; a quarta fica fechada.
          for (const id of [21, 22, 23]) {
            await page.locator(`button[data-anexo-previa="${id}"]`).click();
            await page.waitForFunction((i) => {
              const img = document.querySelector(`[data-anexo-ampliar="${i}"] img`);
              return img && img.complete && img.naturalWidth > 0;
            }, id);
          }
          const buscasAntes = await page.evaluate(() => window.buscas.length);
          assert.equal(buscasAntes, 3, `${onde}: a cena buscou ${buscasAntes} prévias, e não 3`);

          // 1. O clique na figura abre a camada.
          await page.locator('[data-anexo-ampliar="21"]').scrollIntoViewIfNeeded();
          await page.locator('[data-anexo-ampliar="21"]').click();
          await page.waitForFunction(() => document.getElementById("visualizador")?.hidden === false);
          let v = await page.evaluate(medir);
          assert.equal(v.papel, "dialog", `${onde}: a camada não é um diálogo: ${dito(v)}`);
          assert.equal(v.modal, "true", `${onde}: a camada não é modal: ${dito(v)}`);
          assert.equal(v.nome, "IMG_8459.png", `${onde}: o nome não é o da imagem clicada: ${dito(v)}`);
          assert.match(v.detalhe, /1 de 3/, `${onde}: a posição não diz «1 de 3» (só as baixadas contam): ${dito(v)}`);
          assert.deepEqual(v.natural, [1170, 2532], `${onde}: a camada não mostra a imagem inteira: ${dito(v)}`);
          assert.ok(v.imagem.top >= 0 && v.imagem.bottom <= altura && v.imagem.left >= 0 && v.imagem.right <= largura,
            `${onde}: a imagem ajustada sai da janela: ${dito(v)}`);
          assert.ok(v.imagem.height >= v.palco.height * 0.75, `${onde}: a imagem em pé não ocupa a altura da camada: ${dito(v)}`);
          assert.match(v.foco, /visualizador-fechar/, `${onde}: o foco não foi para o X: ${dito(v)}`);
          assert.equal(v.anterior, null, `${onde}: a primeira imagem oferece «anterior»: ${dito(v)}`);
          assert.ok(v.proxima, `${onde}: a primeira imagem não oferece «próxima»: ${dito(v)}`);
          assert.equal(v.zoomVisivel, largura > 600, `${onde}: os botões de zoom ${v.zoomVisivel ? "aparecem" : "somem"} nesta largura: ${dito(v)}`);
          if (process.env.SEELE_PREVIEW_DIR) {
            await page.waitForTimeout(250); // a entrada de 140 ms
            await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `visualizador-${motor}-${largura}.png`) });
          }

          // 3. As setas, e o GIF que anima.
          await page.keyboard.press("ArrowRight");
          v = await page.evaluate(medir);
          assert.equal(v.nome, "praia-deitada.jpg", `${onde}: → não andou: ${dito(v)}`);
          assert.match(v.detalhe, /2 de 3/, `${onde}: ${dito(v)}`);
          assert.ok(v.imagem.width >= v.palco.width * 0.6 || v.imagem.height >= v.palco.height * 0.75, `${onde}: a imagem deitada não foi ajustada à camada: ${dito(v)}`);
          await page.keyboard.press("ArrowRight");
          v = await page.evaluate(medir);
          assert.equal(v.nome, "dancinha.gif", `${onde}: → não chegou ao GIF: ${dito(v)}`);
          assert.equal(v.proxima, null, `${onde}: a última imagem oferece «próxima»: ${dito(v)}`);
          await page.keyboard.press("ArrowRight");
          v = await page.evaluate(medir);
          assert.equal(v.nome, "dancinha.gif", `${onde}: → passou da última (para a não baixada?): ${dito(v)}`);
          // Pela tela, e não pelo canvas: `drawImage` de uma imagem animada
          // desenha sempre o primeiro quadro (é a regra do canvas).
          const quadros = new Set();
          const figuraDoGif = page.locator("#visualizador .visualizador-imagem");
          for (let i = 0; i < 12 && quadros.size < 2; i += 1) {
            quadros.add((await figuraDoGif.screenshot()).toString("base64"));
            await page.waitForTimeout(70);
          }
          assert.ok(quadros.size >= 2, `${onde}: o GIF não anima na camada`);
          await page.keyboard.press("ArrowLeft");
          await page.keyboard.press("ArrowLeft");
          v = await page.evaluate(medir);
          assert.equal(v.nome, "IMG_8459.png", `${onde}: ← não voltou: ${dito(v)}`);
          const buscasDepois = await page.evaluate(() => window.buscas.length);
          assert.equal(buscasDepois, buscasAntes, `${onde}: a camada buscou bytes (${buscasDepois - buscasAntes} prévias a mais)`);

          // Um clique simples na figura não fecha (o `click` com a captura do
          // ponteiro chega no palco: o defeito que a bancada achou).
          await page.locator("#visualizador .visualizador-imagem").click();
          await page.waitForTimeout(60);
          assert.ok((await page.evaluate(medir)).aberta, `${onde}: um clique na própria imagem fechou a camada`);

          // 4. Zoom pela roda, em volta do cursor.
          const meio = { x: (v.imagem.left + v.imagem.right) / 2, y: (v.imagem.top + v.imagem.bottom) / 2 };
          await page.mouse.move(meio.x, meio.y);
          await page.mouse.wheel(0, -400);
          await page.waitForTimeout(50);
          const ampliada = await page.evaluate(medir);
          assert.ok(ampliada.imagem.height > v.imagem.height * 1.5, `${onde}: a roda não ampliou: ${dito(ampliada)}`);
          assert.notEqual(ampliada.escala, "100%", `${onde}: a escala não mudou: ${dito(ampliada)}`);
          // Arrastar move, e a imagem não sai da tela.
          await page.mouse.move(meio.x, meio.y);
          await page.mouse.down();
          await page.mouse.move(meio.x + 120, meio.y + 400, { steps: 6 });
          await page.mouse.up();
          const arrastada = await page.evaluate(medir);
          assert.ok(Math.abs(arrastada.imagem.top - ampliada.imagem.top) > 20 || Math.abs(arrastada.imagem.left - ampliada.imagem.left) > 20,
            `${onde}: arrastar não moveu a imagem ampliada: ${dito({ ampliada, arrastada })}`);
          assert.ok(arrastada.imagem.top <= arrastada.palco.top + 1 || arrastada.imagem.bottom >= arrastada.palco.bottom - 1,
            `${onde}: o arrasto deixou um vão maior que a imagem permite: ${dito(arrastada)}`);
          assert.ok(arrastada.aberta, `${onde}: soltar o arrasto fechou a camada`);
          // Duplo clique: ajusta (estava ampliada), e o seguinte amplia.
          await page.locator("#visualizador .visualizador-imagem").dblclick();
          let ajustada = await page.evaluate(medir);
          assert.equal(ajustada.escala, "100%", `${onde}: o duplo clique não ajustou: ${dito(ajustada)}`);
          await page.locator("#visualizador .visualizador-imagem").dblclick();
          ajustada = await page.evaluate(medir);
          assert.equal(ajustada.escala, "250%", `${onde}: o duplo clique não ampliou: ${dito(ajustada)}`);
          await page.keyboard.press("0");
          // A pinça de dois ponteiros (o toque): a distância dobra, a escala dobra.
          const pinca = await page.evaluate(() => {
            const palco = document.querySelector("#visualizador .visualizador-palco");
            const r = palco.getBoundingClientRect();
            const cx = r.left + r.width / 2;
            const cy = r.top + r.height / 2;
            const ev = (tipo, id, x) => palco.dispatchEvent(new PointerEvent(tipo, { pointerId: id, clientX: x, clientY: cy, bubbles: true, pointerType: "touch", isPrimary: id === 1 }));
            ev("pointerdown", 1, cx - 50);
            ev("pointerdown", 2, cx + 50);
            ev("pointermove", 2, cx + 150);
            ev("pointerup", 2, cx + 150);
            ev("pointerup", 1, cx - 50);
            return document.querySelector("#visualizador .visualizador-escala").textContent;
          });
          assert.equal(pinca, "200%", `${onde}: a pinça não ampliou na proporção dos dedos (${pinca})`);
          await page.keyboard.press("0");

          // 6. COPIAR diz o que aconteceu.
          await page.locator("#visualizador .visualizador-copiar").click();
          await page.waitForFunction(() => document.querySelector("#visualizador .visualizador-aviso").textContent !== "");
          const aviso = (await page.evaluate(medir)).aviso;
          if (motor === "chromium") {
            assert.equal(aviso, "Imagem copiada.", `${onde}: COPIAR não copiou no Chromium: «${aviso}»`);
            const tipos = await page.evaluate(async () => (await navigator.clipboard.read()).flatMap((item) => item.types));
            assert.ok(tipos.some((t) => t.startsWith("image/")), `${onde}: a área de transferência não tem imagem: ${tipos}`);
          } else {
            assert.ok(["Imagem copiada.", "Não deu para copiar a imagem nesta janela. Use Salvar."].includes(aviso), `${onde}: COPIAR calou: «${aviso}»`);
          }
          console.log(`${onde}: COPIAR → «${aviso}»`);

          // 7. SALVAR: a confirmação por cima da camada; o Esc dela não fecha a camada.
          await page.locator("#visualizador .visualizador-salvar").click();
          if (process.env.DEPURAR) {
            await page.waitForTimeout(300);
            console.log(await page.evaluate(async () => JSON.stringify({ tipo: typeof salvarAnexo, moderar: document.getElementById("moderar")?.hidden, destino: await invoke("destino_do_anexo", { anexo: 21 }).catch((e) => "erro:" + String(e)) })));
          }
          await page.waitForFunction(() => document.getElementById("moderar")?.hidden === false);
          const porCima = await page.evaluate(() => {
            const caixa = document.querySelector("#moderar").getBoundingClientRect();
            const alvo = document.elementFromPoint(caixa.left + caixa.width / 2, caixa.top + caixa.height / 2);
            return Boolean(alvo?.closest("#moderar"));
          });
          assert.ok(porCima, `${onde}: a confirmação do SALVAR abriu atrás da camada`);
          await page.keyboard.press("Escape");
          await page.waitForTimeout(80);
          const depoisDoEsc = await page.evaluate(() => ({ moderar: !document.getElementById("moderar").hidden, camada: !document.getElementById("visualizador").hidden }));
          assert.ok(depoisDoEsc.camada, `${onde}: o Esc da confirmação fechou a camada também: ${dito(depoisDoEsc)}`);
          if (process.env.DEPURAR) console.log("depois do Esc:", dito(depoisDoEsc), await page.evaluate(() => [...document.querySelectorAll("#moderar button")].map((b) => `${b.textContent}|${b.hidden}`).join(" ; ")));
          if (depoisDoEsc.moderar) {
            await page.locator("#moderar button", { hasText: /cancelar/i }).first().click();
          }

          // 5. Clique fora fecha, e o foco volta à figura; Esc fecha.
          v = await page.evaluate(medir);
          const fora = { x: Math.max(4, v.imagem.left - 30), y: (v.imagem.top + v.imagem.bottom) / 2 };
          if (v.imagem.left > 40) {
            await page.mouse.click(fora.x, fora.y);
          } else {
            // No estreito a imagem encosta nas bordas: o fundo é embaixo dela.
            await page.mouse.click(largura / 2, Math.min(altura - 6, v.imagem.bottom + 12));
          }
          await page.waitForFunction(() => document.getElementById("visualizador").hidden === true);
          const foco = await page.evaluate(() => document.activeElement?.dataset?.anexoAmpliar ?? document.activeElement?.className);
          assert.equal(foco, "21", `${onde}: fechar não devolveu o foco à figura (${foco})`);
          await page.keyboard.press("Enter");
          await page.waitForFunction(() => document.getElementById("visualizador")?.hidden === false);
          await page.keyboard.press("Escape");
          await page.waitForFunction(() => document.getElementById("visualizador").hidden === true);

          assert.deepEqual(erros, [], `${onde}: a página lançou: ${erros.join(" | ")}`);
          console.log(`${onde}: ok`);
          await contexto.close();
        }
      } finally {
        await browser.close();
      }
    }
    console.log("visualizador de imagens: ok");
  } finally {
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
