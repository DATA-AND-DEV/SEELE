// **A pílula «Câmera ligada» leva a câmera ao palco** (2.0.7, marco 5, item 1;
// revisão da Hild em `8ae9b669`: «a pílula de caio diz "Câmera ligada" e o
// clique não trocou o palco, que ficou "Tela de bruna"»).
//
// A cena é a da revisão: no painel da sala do Ramal, bruna compartilha a tela
// (assistida, no palco) e caio liga a câmera. Duas variantes:
//
//   - «a abertura chegou»: a abertura da câmera de caio (`ScreenOpened`,
//     `source: "camera"`) chega a esta janela enquanto o retrato do núcleo
//     ainda diz que o palco é a tela de bruna — o que a revisão montou;
//   - «sem a abertura»: o tipo da câmera de caio ainda não chegou (quem não
//     assiste não recebe a abertura), e a pílula diz «Ao vivo».
//
// Em cada uma, a 1280 × 720 e a 1440 × 900, no Chromium e no WebKit:
//
//  1. a pílula de caio tem o selo do núcleo cobrindo-a inteira, com o nome
//     que diz o que ele faz, e o botão da ficha por baixo fica fora do Tab;
//  2. **o clique** na pílula troca a imagem (o `assistir` do núcleo: a última
//     ordem é assistir a câmera de caio) e, quando o núcleo a abre, o palco é
//     a câmera de caio (o rótulo é «caio», a imagem decodificada é a dele, e
//     a pílula dele sai da fila: caio aparece uma vez);
//  3. **há caminho de volta**: a tela de bruna fica na fila («Tela de bruna ·
//     Ver tela»), e o clique nela devolve o palco à tela;
//  4. **o teclado faz o mesmo**: o Tab chega ao selo da pílula (com o anel de
//     foco à vista), o Enter leva a câmera ao palco, e o Tab chega à tela de
//     bruna, cujo Enter a devolve.
//
// O núcleo é um dublê: `invoke("assistir")` anota, e a bancada responde como o
// núcleo responde (o retrato passa a dizer a transmissão nova, e a abertura e
// os quadros dela chegam como eventos, codificados de verdade em H.264).
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/camera-na-pilula.cjs

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

const CAPTURAS = process.env.SEELE_PREVIEW_DIR || null;
if (CAPTURAS) fs.mkdirSync(CAPTURAS, { recursive: true });

const pessoa = (id, nickname, extra = {}) => ({
  id, nickname, speaking: false, muted: false, total_isolation: false,
  signal: 92, sync_band: "Nominal", is_self: false, ...extra,
});

function cena() {
  const people = [pessoa(1, "lia", { is_self: true, muted: true }), pessoa(2, "bruna"), pessoa(3, "caio")];
  return retrato({
    voice_rooms: [{ id: 1, name: "Sala de estar", limit: 15, password_required: false, occupied_by_us: true, channel: 1, people, sync: null }],
    presentes: people,
    tela: { tela: 5, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null },
    minha_transmissao: null,
    transmissoes: [
      { tela: 5, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true },
      { tela: 7, de: 3, e_minha: false, espectadores: 0, parada: null, assistida: false },
    ],
  });
}

async function abrir(navegador, servidor, motor, variante, largura, altura) {
  const contexto = await navegador.newContext({ viewport: { width: largura, height: altura } });
  const pagina = await contexto.newPage();
  const erros = [];
  pagina.on("pageerror", (e) => erros.push(e.message));
  await pagina.addInitScript((tabela) => {
    window.testTable = tabela;
    window.chamadas = [];
    window.ouvintes = [];
    window.__TAURI__ = {
      core: {
        invoke: async (cmd, args) => {
          chamadas.push([cmd, args ?? null]);
          if (cmd === "pedir_quadro_chave") window.pedirChave?.();
          if (cmd === "snapshot") return testTable.snapshot;
          return testTable[cmd] ?? null;
        },
      },
      event: { listen: async (nome, fn) => { if (nome === "seele://event") ouvintes.push(fn); return () => {}; } },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
    window.emitir = (evento) => { for (const fn of ouvintes) fn({ event: "seele://event", id: 0, payload: evento }); };
  }, respostas({ snapshot: cena(), microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
  await pagina.goto(`http://127.0.0.1:${servidor.address().port}`);
  await pagina.waitForTimeout(300);
  await pagina.evaluate(async (variante) => {
    for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(testTable.snapshot);
    await abrirChamada();
    // Uma transmissão alheia, codificada aqui e entregue como o núcleo entrega.
    window.codificandoPor = new Map();
    window.transmitir = (tela, source, rotulo, cor) => {
      const c = document.createElement("canvas");
      c.width = 1280; c.height = 720;
      const g = c.getContext("2d");
      let vez = 0;
      const pintar = () => {
        vez += 1;
        g.fillStyle = cor; g.fillRect(0, 0, 1280, 720);
        g.fillStyle = "#fff"; g.font = "bold 80px sans-serif"; g.fillText(rotulo, 60, 140);
        g.fillRect(60 + (vez % 60) * 10, 600, 60, 60);
      };
      pintar();
      let quadros = 0;
      let chave = true;
      window.pedirChave = () => { chave = true; };
      const codificador = new VideoEncoder({
        output: (pedaco) => {
          const bytes = new Uint8Array(pedaco.byteLength);
          pedaco.copyTo(bytes);
          let texto = "";
          for (let i = 0; i < bytes.length; i += 1) texto += String.fromCharCode(bytes[i]);
          emitir({ ScreenFrame: { screen: tela, key: pedaco.type === "key", data: btoa(texto) } });
        },
        error: (falha) => console.error("codificador da bancada:", falha),
      });
      codificador.configure({ codec: "avc1.42001f", width: 1280, height: 720, bitrate: 1_500_000, framerate: 15, avc: { format: "annexb" } });
      emitir({ ScreenOpened: { screen: tela, width: 1280, height: 720, source } });
      for (const [outra, relogio] of codificandoPor) { if (outra !== tela) { clearInterval(relogio); codificandoPor.delete(outra); } }
      codificandoPor.set(tela, setInterval(() => {
        pintar();
        if (codificador.encodeQueueSize > 4) return;
        const quadro = new VideoFrame(c, { timestamp: quadros * 66_666 });
        codificador.encode(quadro, { keyFrame: chave || quadros % 45 === 0 });
        chave = false;
        quadro.close();
        quadros += 1;
      }, 66));
    };
    // O núcleo, ao receber `assistir(tela, true)`: o retrato passa a dizer a
    // transmissão nova, e ela abre (a bancada chama `responderOAssistir`).
    window.responderOAssistir = async (tela) => {
      const t = testTable.snapshot.transmissoes.find((uma) => uma.tela === tela);
      testTable.snapshot = {
        ...testTable.snapshot,
        tela: { tela, de: t.de, e_minha: false, espectadores: 1, parada: null, pedido: null },
        transmissoes: testTable.snapshot.transmissoes.map((uma) => ({ ...uma, assistida: uma.tela === tela })),
      };
      transmitir(tela, tela === 7 ? "camera" : "monitor", tela === 7 ? "CÂMERA DE CAIO" : "TELA DE BRUNA", tela === 7 ? "#1f6f5c" : "#3a3560");
      await atualizarChamada();
    };
    transmitir(5, "monitor", "TELA DE BRUNA", "#3a3560");
    await atualizarChamada();
  }, variante);
  await pagina.waitForFunction(() => {
    const c = $("palco-imagem");
    return c && c.width === 1280 && $("palco-quem").textContent === "Tela de bruna";
  }, null, { timeout: 15000 });
  // A variante da revisão: a abertura da câmera de caio chega a esta janela
  // com o retrato ainda dizendo a tela de bruna.
  if (variante === "a abertura chegou") {
    await pagina.evaluate(async () => {
      emitir({ ScreenOpened: { screen: 7, width: 640, height: 480, source: "camera" } });
      await atualizarChamada();
    });
  }
  await pagina.waitForTimeout(400);
  return { pagina, contexto, erros };
}

/** O estado do palco e da fila, como a pessoa os vê. */
const estado = (pagina) => pagina.evaluate(() => {
  const vis = (n) => Boolean(n && n.checkVisibility());
  const caixa = (n) => { const b = n.getBoundingClientRect(); return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height) }; };
  const grade = $("chamada-grade");
  const pilulas = [...grade.querySelectorAll(":scope > .chamada-cartao")].filter(vis).map((c) => c.querySelector(".chamada-cartao-nome").textContent);
  const telas = [...grade.querySelectorAll(":scope > .chamada-quadro-outra")].filter(vis).map((q) => q.querySelector(".chamada-quadro-rotulo").textContent);
  return {
    noPainel: $("vista-chamada").parentElement?.classList.contains("ramal-sala") ?? false,
    quem: $("palco-quem").textContent,
    palcoVisivel: vis($("palco-quadro")),
    palco: vis($("palco-quadro")) ? caixa($("palco-quadro")) : null,
    emCurso: typeof telaEmCurso === "undefined" ? null : telaEmCurso,
    pilulas,
    telas,
  };
});

/** O cartão de uma pessoa na fila. */
const pilulaDe = (pagina, nome) => pagina.locator("#chamada-grade > .chamada-cartao").filter({ has: pagina.locator(".chamada-cartao-nome", { hasText: new RegExp(`^${nome}`) }) });

/**
 * Rola a grade da chamada com a roda, como a pessoa faz, até a pílula ficar
 * inteira à vista e o ponto do meio dela ser dela mesma (nada por cima). Desde
 * as divisórias do Ramal (`ae4a42d2`), a faixa da sala tem altura própria:
 * entrar na voz não desloca o chat (`divisorias-do-ramal.cjs`), e a fila pode
 * ficar abaixo do palco, na rolagem da grade.
 */
async function rolarAte(pagina, cartao, onde) {
  for (let vez = 0; ; vez += 1) {
    const aVista = await cartao.evaluate((c) => {
      const g = $("chamada-grade").getBoundingClientRect();
      const b = c.getBoundingClientRect();
      const meio = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2);
      return b.top >= g.top - 1 && b.bottom <= g.bottom + 1 && c.contains(meio);
    });
    if (aVista) return vez;
    assert.ok(vez < 10, `${onde}: a roda sobre a grade não trouxe a pílula à vista`);
    const g = await pagina.locator("#chamada-grade").boundingBox();
    await pagina.mouse.move(g.x + g.width / 2, g.y + g.height - 10);
    await pagina.mouse.wheel(0, 40);
    await pagina.waitForTimeout(120);
  }
}

async function esperarOAssistir(pagina, tela) {
  await pagina.waitForFunction((tela) => chamadas.some(([cmd, a]) => cmd === "assistir" && a?.tela === tela && a?.quero === true), tela, { timeout: 5000 });
  const pedidos = await pagina.evaluate(() => chamadas.filter(([cmd]) => cmd === "assistir").map(([, a]) => a));
  return pedidos;
}

async function oPalcoE(pagina, tela, quem) {
  await pagina.evaluate((tela) => responderOAssistir(tela), tela);
  await pagina.waitForFunction(({ tela, quem }) => telaEmCurso === tela && $("palco-imagem").width === 1280 && $("palco-quem").textContent === quem, { tela, quem }, { timeout: 15000 });
  await pagina.waitForTimeout(400);
  return estado(pagina);
}

async function ensaiar(navegador, servidor, motor, variante, largura, altura) {
  const onde = `${motor} ${largura}×${altura} (${variante})`;
  const { pagina, contexto, erros } = await abrir(navegador, servidor, motor, variante, largura, altura);
  // No WebKit do macOS o Tab sozinho pula botões (como o Safari sem o «Teclado
  // completo» do sistema); o Option+Tab anda por todos.
  const TAB = motor === "webkit" ? "Alt+Tab" : "Tab";
  let e = await estado(pagina);
  assert.ok(e.noPainel, `${onde}: a chamada não está no painel da sala`);
  assert.deepEqual([e.quem, e.palcoVisivel], ["Tela de bruna", true], `${onde}: o palco de partida: ${JSON.stringify(e)}`);
  assert.deepEqual([...e.pilulas].sort(), ["bruna", "caio", "lia (você)"], `${onde}: a fila de partida: ${JSON.stringify(e)}`);

  // 1. O selo cobre a pílula de caio, e diz o que faz; a ficha por baixo sai do Tab.
  const caio = pilulaDe(pagina, "caio");
  const selo = await caio.evaluate((cartao) => {
    const s = cartao.querySelector(":scope > .chamada-cartao-selo");
    if (!s) return null;
    const a = cartao.getBoundingClientRect();
    const b = s.getBoundingClientRect();
    return {
      nome: s.getAttribute("aria-label"),
      cobre: b.left <= a.left + 1 && b.top <= a.top + 1 && b.right >= a.right - 1 && b.bottom >= a.bottom - 1,
      fichaNoTab: cartao.querySelector(":scope > .chamada-cartao-abrir").tabIndex >= 0,
      estado: cartao.querySelector(".chamada-cartao-estado").textContent,
    };
  });
  assert.ok(selo, `${onde}: a pílula de caio não tem o selo que leva ao palco`);
  assert.equal(selo.estado, variante === "a abertura chegou" ? "câmera ligada" : "ao vivo", `${onde}: o estado da pílula de caio`);
  assert.ok(/caio/.test(selo.nome), `${onde}: o nome do selo não diz de quem é: ${selo.nome}`);
  assert.ok(selo.cobre, `${onde}: o selo não cobre a pílula inteira`);
  assert.equal(selo.fichaNoTab, false, `${onde}: a pílula de caio tem duas paradas no Tab`);
  if (CAPTURAS) await pagina.screenshot({ path: path.join(CAPTURAS, `camera-na-pilula-antes-${largura}-${motor}-${variante.replace(/ /g, "-")}.png`) });

  // 2. O clique no meio da pílula leva a câmera de caio ao palco.
  await pagina.evaluate(() => { chamadas.length = 0; });
  const rolagens = await rolarAte(pagina, caio, onde);
  const b = await caio.boundingBox();
  await pagina.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
  const pedidos = await esperarOAssistir(pagina, 7);
  assert.deepEqual(pedidos.at(-1), { tela: 7, quero: true }, `${onde}: o clique não pediu a câmera de caio: ${JSON.stringify(pedidos)}`);
  e = await oPalcoE(pagina, 7, "caio");
  assert.deepEqual([e.quem, e.palcoVisivel, e.emCurso], ["caio", true, 7], `${onde}: a câmera de caio não foi ao palco: ${JSON.stringify(e)}`);
  assert.ok(!e.pilulas.includes("caio"), `${onde}: caio aparece no palco e na fila: ${JSON.stringify(e)}`);
  if (CAPTURAS) await pagina.screenshot({ path: path.join(CAPTURAS, `camera-na-pilula-depois-${largura}-${motor}-${variante.replace(/ /g, "-")}.png`) });

  // 3. O caminho de volta: a tela de bruna na fila, e o clique a devolve ao palco.
  assert.deepEqual(e.telas, ["Tela de bruna"], `${onde}: a tela de bruna não ficou na fila como caminho de volta: ${JSON.stringify(e)}`);
  await pagina.evaluate(() => { chamadas.length = 0; });
  await pagina.locator("#chamada-grade > .chamada-quadro-outra button").click();
  const volta = await esperarOAssistir(pagina, 5);
  assert.deepEqual(volta.at(-1), { tela: 5, quero: true }, `${onde}: a volta não pediu a tela de bruna: ${JSON.stringify(volta)}`);
  e = await oPalcoE(pagina, 5, "Tela de bruna");
  assert.deepEqual([e.quem, e.palcoVisivel, e.emCurso], ["Tela de bruna", true, 5], `${onde}: a tela de bruna não voltou ao palco: ${JSON.stringify(e)}`);
  assert.ok(e.pilulas.includes("caio"), `${onde}: caio sumiu da fila depois da volta: ${JSON.stringify(e)}`);

  // 4. O teclado: o Tab chega ao selo de caio, com o anel à vista; o Enter o leva ao palco.
  await pagina.locator(".ramal-sala-cabeca .ramal-sala-recolher").focus();
  let paradas = 0;
  let noSelo = null;
  while (paradas < 25) {
    await pagina.keyboard.press(TAB);
    paradas += 1;
    noSelo = await pagina.evaluate(() => {
      const a = document.activeElement;
      if (!a?.matches(".chamada-cartao-selo")) return null;
      const cs = getComputedStyle(a);
      return { nome: a.getAttribute("aria-label"), anel: cs.outlineStyle !== "none" && parseFloat(cs.outlineWidth) >= 2, visivel: a.checkVisibility() };
    });
    if (noSelo && /caio/.test(noSelo.nome)) break;
  }
  assert.ok(noSelo && /caio/.test(noSelo.nome), `${onde}: o Tab não chegou ao selo da pílula de caio em ${paradas} paradas`);
  assert.ok(noSelo.anel && noSelo.visivel, `${onde}: o foco no selo de caio não se vê: ${JSON.stringify(noSelo)}`);
  await pagina.evaluate(() => { chamadas.length = 0; });
  await pagina.keyboard.press("Enter");
  const peloEnter = await esperarOAssistir(pagina, 7);
  assert.deepEqual(peloEnter.at(-1), { tela: 7, quero: true }, `${onde}: o Enter não pediu a câmera de caio: ${JSON.stringify(peloEnter)}`);
  e = await oPalcoE(pagina, 7, "caio");
  assert.equal(e.quem, "caio", `${onde}: o Enter não levou a câmera de caio ao palco`);
  // E a volta pelo teclado.
  await pagina.locator(".ramal-sala-cabeca .ramal-sala-recolher").focus();
  let naTela = false;
  for (let i = 0; i < 25 && !naTela; i += 1) {
    await pagina.keyboard.press(TAB);
    naTela = await pagina.evaluate(() => Boolean(document.activeElement?.closest(".chamada-quadro-outra")));
  }
  assert.ok(naTela, `${onde}: o Tab não chegou à tela de bruna na fila`);
  await pagina.evaluate(() => { chamadas.length = 0; });
  await pagina.keyboard.press("Enter");
  await esperarOAssistir(pagina, 5);
  e = await oPalcoE(pagina, 5, "Tela de bruna");
  assert.equal(e.quem, "Tela de bruna", `${onde}: o Enter na tela de bruna não a devolveu ao palco`);

  assert.deepEqual(erros, [], `${onde}: erros na página`);
  await contexto.close();
  console.log(`ok ${onde} (a pílula de caio à vista após ${rolagens} giro(s) da roda)`);
}

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const [nome, motor] of [["chromium", chromium], ["webkit", webkit]]) {
      const navegador = await motor().launch({ headless: true });
      try {
        for (const variante of ["a abertura chegou", "sem a abertura"]) {
          for (const [largura, altura] of [[1280, 720], [1440, 900]]) await ensaiar(navegador, servidor, nome, variante, largura, altura);
        }
      } finally {
        await navegador.close();
      }
    }
    console.log("camera-na-pilula: tudo certo");
  } finally {
    servidor.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
