// A barra do Sleek usa a última linha da grade. Conferir a superfície, as
// quatro partes iguais e o acesso às duas gavetas, inclusive com a coluna
// de canais já aberta. No Ramal o painel da conversa é transparente e usa
// o fundo da grade. O único filete da barra é o de cima.
//
//   PLAYWRIGHT=<playwright-core> node apps/seele-app/bancada/navegacao-estreita.cjs
//
// Com `SEELE_PREVIEW_DIR=<pasta>`, ela deixa lá uma captura por janela.

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const chromium = require("./playwright.cjs").chromium();

/** A barra, as portas à vista e os painéis contra os quais elas se alinham. */
const medir = () => {
  const caixa = (no) => {
    if (!no) return null;
    const r = no.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  };
  const pele = (no) => {
    const e = getComputedStyle(no);
    return { fundo: e.backgroundColor, borda: `${e.borderTopWidth} ${e.borderTopStyle} ${e.borderTopColor}`, raio: e.borderTopLeftRadius };
  };
  const nav = document.querySelector(".sessao-navegacao");
  const conversa = document.querySelector(".paineis > .painel-linha");
  const estiloDaNav = getComputedStyle(nav);
  // Lê a paleta efetiva na sessão, onde claro e escuro se resolvem.
  const grade = document.querySelector("#tela-sessao .paineis");
  const sonda = document.createElement("span");
  sonda.style.cssText = "color: var(--seele-ramal-secundario); border-top: 1px solid var(--seele-ramal-filete);";
  grade.append(sonda);
  const controle = { cor: getComputedStyle(sonda).color, ...pele(sonda) };
  sonda.style.color = document.documentElement.dataset.tema === "claro" ? "var(--seele-ramal-alerta)" : "var(--seele-ramal-acao)";
  controle.ativa = getComputedStyle(sonda).color;
  sonda.remove();

  // O contraste do texto de uma porta contra o que está embaixo dela: o fundo
  // da página, o da barra e o da porta, um por cima do outro.
  const rgba = (texto) => {
    const n = texto.match(/[\d.]+/g).map(Number);
    return { r: n[0], g: n[1], b: n[2], a: n.length > 3 ? n[3] : 1 };
  };
  const sobre = (cima, baixo) => ({
    r: cima.r * cima.a + baixo.r * (1 - cima.a), g: cima.g * cima.a + baixo.g * (1 - cima.a), b: cima.b * cima.a + baixo.b * (1 - cima.a), a: 1,
  });
  const luz = ({ r, g, b }) => {
    const canal = (v) => { const s = v / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * canal(r) + 0.7152 * canal(g) + 0.0722 * canal(b);
  };
  const contraste = (porta) => {
    let fundo = rgba(getComputedStyle(document.body).backgroundColor);
    if (fundo.a === 0) fundo = { r: 0, g: 0, b: 0, a: 1 };
    fundo = sobre(rgba(estiloDaNav.backgroundColor), fundo);
    fundo = sobre(rgba(getComputedStyle(porta).backgroundColor), fundo);
    const [clara, escura] = [luz(rgba(getComputedStyle(porta).color)), luz(fundo)].sort((a, b) => b - a);
    return Math.round(((clara + 0.05) / (escura + 0.05)) * 10) / 10;
  };

  const portas = [...nav.querySelectorAll("button")].filter((b) => b.getClientRects().length).map((porta) => ({
    classe: porta.className, texto: porta.textContent, caixa: caixa(porta), atual: porta.getAttribute("aria-current"),
    cor: getComputedStyle(porta).color, ...pele(porta), contraste: contraste(porta),
  }));
  return {
    janela: { largura: innerWidth, altura: innerHeight },
    nav: { visivel: nav.getClientRects().length > 0, caixa: caixa(nav), ...pele(nav),
      recuo: parseFloat(estiloDaNav.paddingLeft) + parseFloat(estiloDaNav.borderLeftWidth) },
    conversa: { caixa: caixa(conversa), ...pele(conversa) },
    grade: { caixa: caixa(grade), ...pele(grade) },
    vaoDaGrade: parseFloat(getComputedStyle(grade).rowGap),
    controle, portas,
  };
};

const dizer = (visto) => JSON.stringify(visto, (_, v) => (typeof v === "number" ? Math.round(v * 10) / 10 : v));

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium.launch({ headless: true });
  try {
    const esperadas = ["Conversa", "Canais", "Pessoas", "Ajustes"];
    for (const tema of ["dark", "light"]) for (const [largura, altura] of [
      [900, 1600], [760, 560], [1100, 800], [720, 480], [1280, 720],
    ]) {
      const page = await browser.newPage({ viewport: { width: largura, height: altura }, colorScheme: tema });
      page.setDefaultTimeout(10000);
      const erros = [];
      page.on("pageerror", (erro) => erros.push(String(erro)));
      await page.addInitScript(
        (table) => {
          window.testTable = table;
          window.__TAURI__ = {
            core: { invoke: async (cmd) => (Object.hasOwn(table, cmd) ? table[cmd] : null) },
            event: { listen: async () => () => {} },
            window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
          };
        },
        respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }),
      );
      await page.goto(`http://127.0.0.1:${server.address().port}/`);
      await page.evaluate((r) => {
        window.testTable.snapshot = r;
        $("tela-boot").hidden = true;
        $("tela-sessao").hidden = false;
        desenhar(r);
      }, retrato());
      await page.evaluate(() => sincronizarMensagens(99));
      await page.waitForFunction(() => document.querySelectorAll("#lista-mensagens > li.mensagem").length >= 2);
      await page.evaluate(() => document.fonts.ready);

      const onde = `${tema} ${largura}×${altura}`;
      if (process.env.SEELE_PREVIEW_DIR) {
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `navegacao-${tema}-${largura}x${altura}.png`) });
      }
      const visto = await page.evaluate(medir);
      const dito = dizer(visto);
      const { nav, conversa, grade, controle, portas } = visto;
      assert.ok(nav.visivel, `${onde}: a navegação não apareceu: ${dito}`);
      assert.deepEqual(portas.map((p) => p.texto), esperadas, onde);
      assert.deepEqual(portas.filter((p) => p.atual === "page").map((p) => p.texto), ["Conversa"], onde);

      // 1. Mesmo fundo da grade, sem moldura de cartão.
      assert.equal(nav.fundo, grade.fundo, onde);
      assert.equal(nav.borda, controle.borda, onde);
      assert.equal(nav.raio, conversa.raio, onde);
      assert.equal(nav.raio, "0px", onde);

      // 2. De ponta a ponta, abaixo da conversa e dentro da janela.
      assert.ok(Math.abs(nav.caixa.left - grade.caixa.left) <= 1, dito);
      assert.ok(Math.abs(nav.caixa.right - grade.caixa.right) <= 1, dito);
      assert.ok(Math.abs(nav.caixa.right - conversa.caixa.right) <= 1, dito);
      assert.ok(Math.abs(nav.caixa.top - conversa.caixa.bottom - visto.vaoDaGrade) <= 1, dito);
      assert.ok(Math.abs(nav.caixa.bottom - grade.caixa.bottom) <= 1, dito);
      assert.ok(nav.caixa.left >= 0 && nav.caixa.top >= 0 && nav.caixa.right <= largura && nav.caixa.bottom <= altura, dito);

      // 3. As portas: a cor de um controle, dentro da barra, centradas nela.
      const meio = (c) => (c.top + c.bottom) / 2;
      for (const porta of portas) {
        const qual = `${onde}, «${porta.texto}»`;
        assert.equal(porta.cor, porta.atual === "page" ? controle.ativa : controle.cor, qual);
        assert.equal(porta.fundo, "rgba(0, 0, 0, 0)", qual);
        assert.equal(porta.borda, `0px none ${porta.cor}`, qual);
        assert.ok(porta.contraste >= 4.5, `${qual}: contraste ${porta.contraste}`);
        assert.ok(porta.caixa.height >= 44, qual);
        assert.ok(porta.caixa.left >= nav.caixa.left + nav.recuo - 1 && porta.caixa.right <= nav.caixa.right - nav.recuo + 1
          && porta.caixa.top >= nav.caixa.top && porta.caixa.bottom <= nav.caixa.bottom, `${qual}: a porta sai da barra: ${dito}`);
        assert.ok(Math.abs(meio(porta.caixa) - meio(nav.caixa)) <= 1, `${qual}: a porta não está centrada na altura da barra: ${dito}`);
        assert.ok(porta.caixa.left >= 0 && porta.caixa.right <= largura, `${qual}: a porta sai da janela: ${dito}`);
      }

      // 4. O primeiro e o último encostam no recuo. Canais e Pessoas ocupam
      // o segundo e o terceiro quartos, nos lados das suas gavetas.
      const larguraDaAba = (nav.caixa.width - 2 * nav.recuo) / 4;
      portas.forEach((p, i) => {
        const esquerda = nav.caixa.left + nav.recuo + i * larguraDaAba;
        assert.ok(Math.abs(p.caixa.left - esquerda) <= 1 && Math.abs(p.caixa.right - esquerda - larguraDaAba) <= 1, dito);
      });

      // 5. Cada painel abre no seu lado e Esc o recolhe.
      await page.locator(".sessao-navegacao .linha-pessoas").click();
      assert.equal(await page.locator(".sessao-navegacao .linha-pessoas").getAttribute("aria-expanded"), "true", `${onde}: a porta PESSOAS não abriu a gaveta`);
      const gaveta = await page.locator(".painel-pessoas").evaluate((no) => { const r = no.getBoundingClientRect(); return { left: r.left, right: r.right, visivel: no.getClientRects().length > 0 }; });
      assert.ok(gaveta.visivel && Math.abs(gaveta.right - nav.caixa.right) <= 1 && gaveta.left > largura / 2, dito);
      assert.equal(await page.locator(".sessao-navegacao [aria-current=page]").textContent(), "Pessoas", onde);
      if (process.env.SEELE_PREVIEW_DIR) {
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `navegacao-pessoas-abertas-${tema}-${largura}x${altura}.png`) });
      }
      await page.keyboard.press("Escape");
      assert.equal(await page.locator(".sessao-navegacao .linha-pessoas").getAttribute("aria-expanded"), "false", `${onde}: Esc não fechou a gaveta de pessoas`);
      const canais = page.locator(".sessao-navegacao .linha-canais");
      await canais.click();
      assert.equal(await canais.getAttribute("aria-current"), "page", onde);
      assert.equal(await canais.getAttribute("aria-expanded"), "true", onde);
      assert.equal(await page.locator(".painel-canais").isVisible(), true, onde);
      const painel = await page.locator(".painel-canais").boundingBox();
      assert.ok(Math.abs(painel.x - nav.caixa.left) <= 1 && painel.width < largura / 2, dito);
      await page.keyboard.press("Escape");
      assert.equal(await canais.getAttribute("aria-expanded"), "false", onde);
      assert.equal(await page.locator(".painel-canais").isVisible(), largura > 900, onde);
      assert.equal(await page.locator(".sessao-navegacao [aria-current=page]").textContent(), "Conversa", onde);

      assert.deepEqual(erros, [], `${onde}: a página lançou: ${erros.join(" | ")}`);
      console.log(`${onde}: barra ${Math.round(nav.caixa.left)}–${Math.round(nav.caixa.right)} × ${Math.round(nav.caixa.height)} px, fundo ${nav.fundo}, raio ${nav.raio}; ${portas.map((p) => `«${p.texto}» ${Math.round(p.caixa.left)}–${Math.round(p.caixa.right)}, contraste ${p.contraste}:1`).join("; ")}`);
      await page.close();
    }
    console.log("navegação estreita: ok");
  } finally {
    await browser.close();
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
