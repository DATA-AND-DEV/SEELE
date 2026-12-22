// **Os avisos de erro da câmera e da tela podem ser fechados** (pedido do dono,
// 22/12/2026: sem câmera, o aviso ficava na chamada para sempre, e voltava na
// sala seguinte).
//
// A interface real, com a ponte e a câmera do sistema simuladas. Chromium, e
// WebKit com `--webkit`.
//
//  1. A tentativa que falhou some sozinha em 10 s, e tem o X.
//  2. O prazo para com o mouse em cima e com o foco dentro.
//  3. O X fecha, e devolve o foco ao controle da câmera.
//  4. A câmera e a tela que caíram no meio têm o X e **não** somem sozinhas.
//  5. Todos somem ao tentar de novo, ao sair da sala e ao trocar de sala, e não
//     voltam; olhar outro servidor não os apaga nem os leva junto.
//  6. «Nenhuma câmera encontrada» some quando uma câmera é ligada.
//  7. Um estado em andamento não tem X nem prazo.
//  8. O aviso está à vista com a chamada aberta e com ela recolhida, e não
//     empurra os botões da chamada ao aparecer nem ao sumir.
// O celular fica de fora: lá a câmera e a tela são «Só no computador», e o
// aviso não tem como nascer.
//
// Rodar:  node apps/seele-app/bancada/avisos-da-chamada.cjs [--webkit]
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const motores = require("./playwright.cjs");

const motor = process.argv.includes("--webkit") ? "webkit" : "chromium";
const pasta = process.env.SEELE_PREVIEW_DIR;

const comSala = (id) => {
  const r = retrato({ server: "Servidor Aurora", protocolo: 20 });
  const sala = r.voice_rooms[0];
  r.voice_rooms = id === null ? [{ ...sala, occupied_by_us: false, people: [] }] : [{ ...sala, id, occupied_by_us: true }];
  r.minha_transmissao = null;
  return r;
};

async function abrir(navegador, url, tema = "escuro") {
  const p = await navegador.newPage({ viewport: { width: 1280, height: 800 } });
  p.erros = [];
  p.on("pageerror", (e) => p.erros.push(e.message));
  await p.addInitScript((tabela) => {
    window.tabela = tabela;
    window.ouvintes = [];
    window.aparelhos = [];
    const midia = new EventTarget();
    midia.getUserMedia = async () => { throw new DOMException("não há câmera", window.recusa ?? "NotFoundError"); };
    midia.enumerateDevices = async () => window.aparelhos;
    Object.defineProperty(navigator, "mediaDevices", { value: midia, configurable: true });
    window.__TAURI__ = {
      core: { invoke: async (cmd) => (Object.hasOwn(tabela, cmd) ? structuredClone(tabela[cmd]) : null) },
      event: { listen: async (nome, fn) => { if (nome === "seele://event") window.ouvintes.push(fn); return () => {}; } },
      window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
    };
    window.emitir = (evento) => { for (const fn of ouvintes) fn({ payload: evento }); };
  }, respostas({ sessoes: null, meu_servidor: null, snapshot: comSala(1), tema_da_janela: tema }));
  await p.goto(url);
  await p.waitForTimeout(500);
  await p.evaluate(async () => {
    // O codificador deste motor não é o assunto.
    window.temCameraParaCodificar = () => true;
    for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    await atualizar();
    await abrirChamada();
  });
  await p.waitForTimeout(300);
  return p;
}

/** O aviso à vista: um só, com a frase e se tem o X. */
const lerOs = (p) => p.evaluate(() => ["camera-estado", "chamada-camera-estado", "tela-estado", "chamada-tela-estado"]
  .map((id) => document.getElementById(id))
  .filter((no) => {
    if (!no?.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return false;
    // À vista de verdade, e não debaixo do cartão da chamada.
    const r = no.getBoundingClientRect();
    return no.contains(document.elementFromPoint(r.left + 6, r.top + r.height / 2));
  })
  .map((no) => {
    const xis = no.querySelector("button");
    return { id: no.id, frase: no.textContent, xis: xis?.checkVisibility() ? xis.getAttribute("aria-label") : null };
  }));
const lerUm = async (p) => {
  const avisos = await lerOs(p);
  assert.ok(avisos.length <= 1, `o aviso aparece ${avisos.length} vezes: ${JSON.stringify(avisos)}`);
  return avisos[0] ?? null;
};
const tentar = async (p) => {
  await p.click("#operador-camera");
  await p.waitForTimeout(150);
};
const verSala = async (p, id) => {
  await p.evaluate(async (r) => { tabela.snapshot = r; await atualizar(); }, comSala(id));
  await p.waitForTimeout(100);
};
const caiuATela = (p) => p.evaluate(() => emitir({ ScreenShareFell: { screen: 7, source: "monitor", reason: "Captura" } }));
const caiuACamera = (p) => p.evaluate(async () => {
  // Uma câmera no ar, sem o codificador: o que se mede é a queda.
  escreverEstadoDaCamera("no-ar", FRASES_DA_CAMERA.noAr);
  await desligarACamera(FRASES_DA_CAMERA.parou.terminar);
});
const foto = async (p, nome) => { if (pasta) await p.screenshot({ path: path.join(pasta, `${nome}-${motor}.png`) }); };

const casos = {
  async "1. a tentativa que falhou tem o X e some sozinha em 10 s"(p) {
    await tentar(p);
    const aviso = await lerUm(p);
    assert.match(aviso?.frase ?? "", /^Nenhuma câmera encontrada\./);
    assert.equal(aviso.xis, "Fechar aviso");
    await p.mouse.move(5, 5);
    await p.waitForTimeout(8000);
    assert.ok(await lerUm(p), "o aviso saiu antes do prazo");
    await p.waitForTimeout(2800);
    assert.equal(await lerUm(p), null, "o aviso passou do prazo e continua na tela");
  },
  async "2. o prazo para com o mouse em cima e com o foco dentro"(p) {
    await tentar(p);
    await p.hover("#chamada-camera-estado .aviso-frase");
    await p.waitForTimeout(11_000);
    assert.ok(await lerUm(p), "o aviso sumiu debaixo do mouse");
    await p.focus("#chamada-camera-estado button");
    await p.mouse.move(5, 5);
    await p.waitForTimeout(11_000);
    assert.ok(await lerUm(p), "o aviso sumiu com o foco dentro");
    await p.evaluate(() => document.activeElement.blur());
    await p.waitForTimeout(10_800);
    assert.equal(await lerUm(p), null, "sem o mouse e sem o foco, o prazo não voltou a andar");
  },
  async "3. o X fecha, pelo mouse e pelo teclado, e o foco volta ao controle"(p) {
    await tentar(p);
    await p.click("#chamada-camera-estado button");
    assert.equal(await lerUm(p), null, "o X não fechou o aviso");
    await tentar(p);
    await p.focus("#chamada-camera-estado button");
    await p.keyboard.press("Enter");
    assert.equal(await lerUm(p), null, "o Enter no X não fechou o aviso");
    assert.equal(await p.evaluate(() => document.activeElement?.id), "operador-camera", "o foco se perdeu com o aviso");
    await p.evaluate(() => atualizar());
    assert.equal(await lerUm(p), null, "o retrato seguinte trouxe o aviso de volta");
  },
  async "4a. a câmera que caiu tem o X e não some sozinha"(p) {
    await caiuACamera(p);
    await p.mouse.move(5, 5);
    await p.waitForTimeout(11_500);
    const aviso = await lerUm(p);
    assert.match(aviso?.frase ?? "sumiu", /^A câmera parou de entregar imagem/);
    assert.equal(aviso.xis, "Fechar aviso");
    await p.click("#chamada-camera-estado button");
    assert.equal(await lerUm(p), null, "o X não fechou a queda da câmera");
  },
  async "4b. a tela que caiu tem o X e não some sozinha"(p) {
    await caiuATela(p);
    await p.waitForTimeout(11_500);
    const aviso = await lerUm(p);
    assert.match(aviso?.frase ?? "sumiu", /^Sua tela parou de ser compartilhada/);
    assert.equal(aviso.xis, "Fechar aviso");
    await p.click("#chamada-tela-estado button");
    assert.equal(await lerUm(p), null, "o X não fechou a queda da tela");
    await p.evaluate(() => atualizar());
    assert.equal(await lerUm(p), null, "a queda da tela voltou no retrato seguinte");
  },
  async "5. somem ao sair e ao trocar de sala, e não voltam"(p) {
    for (const [nome, fazer] of [["a tentativa", tentar], ["a câmera que caiu", caiuACamera], ["a tela que caiu", caiuATela]]) {
      await verSala(p, 1);
      await fazer(p);
      await verSala(p, 1);
      assert.ok(await lerUm(p), `${nome}: na mesma sala, o aviso saiu com um retrato`);
      await verSala(p, 2);
      assert.equal(await lerUm(p), null, `${nome}: o aviso foi junto para outra sala`);
      await verSala(p, 1);
      assert.equal(await lerUm(p), null, `${nome}: o aviso voltou com a primeira sala`);
      await fazer(p);
      await verSala(p, 1);
      await verSala(p, null);
      await verSala(p, 1);
      assert.equal(await lerUm(p), null, `${nome}: o aviso voltou depois de sair da sala`);
    }
  },
  async "5b. tentar de novo troca o aviso, e olhar outro servidor não o leva junto"(p) {
    await caiuACamera(p);
    await tentar(p);
    assert.match((await lerUm(p)).frase, /^Nenhuma câmera encontrada\./, "a queda ficou no lugar da tentativa nova");
    await p.evaluate(() => { vistaDaJanela.sessao = 9; });
    await verSala(p, null);
    assert.equal(await lerUm(p), null, "o aviso apareceu no servidor que se está só olhando");
    await p.evaluate(() => { vistaDaJanela.sessao = null; });
    await verSala(p, 1);
    assert.ok(await lerUm(p), "olhar outro servidor apagou o aviso da sala");
  },
  async "6. ligar uma câmera ao computador tira o «nenhuma câmera»"(p) {
    await tentar(p);
    const mudou = (kind) => p.evaluate((kind) => { aparelhos = [{ kind }]; navigator.mediaDevices.dispatchEvent(new Event("devicechange")); }, kind);
    await mudou("audioinput");
    await p.waitForTimeout(100);
    assert.ok(await lerUm(p), "um fone ligado tirou o aviso da câmera");
    await mudou("videoinput");
    await p.waitForTimeout(100);
    assert.equal(await lerUm(p), null, "a câmera foi ligada e o aviso ficou");
    await p.evaluate(() => { window.recusa = "NotAllowedError"; });
    await tentar(p);
    await mudou("videoinput");
    await p.waitForTimeout(100);
    assert.match((await lerUm(p))?.frase ?? "sumiu", /bloqueou a câmera/, "a câmera negada não se resolve ligando outra");
  },
  async "7. um estado em andamento não tem X nem prazo"(p) {
    for (const [estado, frase] of [["pedindo", "pedindo"], ["parada", "paradaDesconhecida"]]) {
      await p.evaluate(([estado, frase]) => escreverEstadoDaCamera(estado, FRASES_DA_CAMERA[frase]), [estado, frase]);
      assert.equal((await lerUm(p)).xis, null, `«${estado}» ganhou o X`);
      assert.equal(await p.evaluate(() => cameraDaJanela.pararOPrazo), null, `«${estado}» ganhou prazo`);
    }
  },
  async "8. à vista com a chamada aberta e recolhida, sem empurrar os botões"(p, tema) {
    const botoes = () => p.evaluate(() => [...document.querySelectorAll("#painel-chamada button, #vista-chamada .vista-chamada-barra button")]
      .filter((b) => b.checkVisibility()).map((b) => { const r = b.getBoundingClientRect(); return [b.id || b.textContent, r.left, r.top, r.width, r.height].join(" "); }));
    for (const vista of ["aberta", "recolhida"]) {
      await p.evaluate((v) => (v === "aberta" ? abrirChamada() : fecharChamada()), vista);
      await p.waitForTimeout(400);
      const antes = await botoes();
      assert.ok(antes.length >= 4, `os botões da chamada não estão à vista: ${antes}`);
      await tentar(p);
      await p.mouse.move(5, 5);
      await p.waitForTimeout(300);
      const aviso = await lerUm(p);
      assert.equal(aviso?.xis, "Fechar aviso", `com a chamada ${vista}, o aviso não está à vista`);
      assert.deepEqual(await botoes(), antes, `com a chamada ${vista}, o aviso empurrou os botões`);
      await foto(p, `aviso-${vista}-${tema}`);
      await p.click(`#${aviso.id} button`);
      await p.mouse.move(5, 5);
      await p.waitForTimeout(300);
      assert.deepEqual(await botoes(), antes, `com a chamada ${vista}, o aviso empurrou os botões ao sair`);
    }
  },
};

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${servidor.address().port}/`;
  const navegador = await motores[motor]().launch({ headless: true });
  let falhas = 0;
  const rodar = async (nome, caso, tema) => {
    const p = await abrir(navegador, url, tema);
    try {
      await caso(p, tema);
      assert.deepEqual(p.erros, [], "a página estourou");
      console.log(`ok       ${motor}: ${nome}${tema ? ` (${tema})` : ""}`);
    } catch (falha) {
      falhas += 1;
      console.error(`REPROVOU ${motor}: ${nome}${tema ? ` (${tema})` : ""}: ${falha.message}`);
    }
    await p.close();
  };
  try {
    // Os que esperam o prazo correm juntos: a conta é do relógio, e não da máquina.
    await Promise.all(Object.entries(casos).flatMap(([nome, caso]) =>
      nome.startsWith("8") ? ["escuro", "claro"].map((tema) => rodar(nome, caso, tema)) : [rodar(nome, caso)]));
  } finally {
    await navegador.close();
    servidor.close();
  }
  if (falhas) process.exit(1);
  console.log(`avisos da chamada (${motor}): ok`);
})().catch((e) => { console.error(e); process.exit(1); });
