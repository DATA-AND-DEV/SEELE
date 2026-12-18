// A coluna de servidores do Ramal v5 ocupa a altura da área do servidor.
// Canais e voz são duas regiões simultâneas. Pessoas continua recolhível.
//
//   PLAYWRIGHT=<playwright-core> node apps/seele-app/bancada/navegacao-estreita.cjs
//
// Com `SEELE_PREVIEW_DIR=<pasta>`, ela deixa lá uma captura por janela.

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const chromium = require("./playwright.cjs").chromium();

/** A coluna, as portas à vista e os painéis contra os quais elas se alinham. */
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
  const nav = document.querySelector(".ramal-coluna");
  const conversa = document.querySelector(".paineis > .painel-linha");
  const estiloDaNav = getComputedStyle(nav);
  // Lê a paleta efetiva na sessão, onde claro e escuro se resolvem.
  const grade = document.querySelector("#tela-sessao .paineis");
  const sonda = document.createElement("span");
  sonda.style.cssText = "color: var(--seele-ramal-trilho-texto); background: var(--seele-ramal-trilho);";
  grade.append(sonda);
  const controle = { cor: getComputedStyle(sonda).color, ...pele(sonda) };
  sonda.remove();

  // O contraste do texto de uma porta contra o que está embaixo dela: o fundo
  // da página, o da coluna e o da porta, um por cima do outro.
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

  const portas = [...nav.querySelectorAll(".ramal-inicio, #trilha-adicionar, .ramal-trilha-pe > button")].filter((b) => b.getClientRects().length).map((porta) => ({
    classe: porta.className, texto: porta.textContent, caixa: caixa(porta), atual: porta.getAttribute("aria-current"),
    cor: getComputedStyle(porta).color, ...pele(porta), contraste: contraste(porta),
  }));
  return {
    janela: { largura: innerWidth, altura: innerHeight },
    nav: { visivel: nav.getClientRects().length > 0, caixa: caixa(nav), ...pele(nav),
      recuo: parseFloat(estiloDaNav.paddingLeft) + parseFloat(estiloDaNav.borderLeftWidth) },
    conversa: { caixa: caixa(conversa), ...pele(conversa) },
    grade: { caixa: caixa(grade), ...pele(grade) },
    voz: caixa(document.querySelector(".ramal-voz")),
    canais: caixa(document.querySelector(".painel-canais")),
    conta: caixa(document.querySelector(".ramal-conta")),
    campo: caixa(document.querySelector("#campo-mensagem")),
    tituloInteiro: [...document.querySelectorAll(".canais-cabeca-linhas .painel-titulo")].some(
      (n) => n.clientWidth > 0 && n.scrollWidth <= n.clientWidth + 1),

    controle, portas,
  };
};

const dizer = (visto) => JSON.stringify(visto, (_, v) => (typeof v === "number" ? Math.round(v * 10) / 10 : v));

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium.launch({ headless: true });
  try {
    const esperadas = ["Início", "Novo servidor", "Pessoas", "Amigos", "Convidar", "MODs", "Ajustes"];
    for (const tema of ["dark", "light"]) for (const [largura, altura] of [
      [900, 1600], [760, 560], [1100, 800], [720, 480], [1280, 720], [1440, 900],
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
        respostas({ tema_da_janela: "sistema", snapshot: null, amigos: [], microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }),
      );
      await page.goto(`http://127.0.0.1:${server.address().port}/`);
      await page.evaluate((r) => {
        window.testTable.snapshot = r;
        $("tela-boot").hidden = true;
        $("tela-sessao").hidden = false;
        desenhar(r);
        guardarOLinkDaPorta("seele://127.0.0.1:8383?fp=00&convite=AAA");
      }, retrato());
      await page.evaluate(() => sincronizarMensagens(99));
      await page.waitForFunction(() => document.querySelectorAll("#lista-mensagens > li.mensagem").length >= 2);
      await page.evaluate(() => document.fonts.ready);

      const onde = `${tema} ${largura}×${altura}`;
      assert.equal(await page.evaluate(() => document.documentElement.dataset.tema), tema === "light" ? "claro" : "escuro", onde);
      if (process.env.SEELE_PREVIEW_DIR) {
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `navegacao-${tema}-${largura}x${altura}.png`) });
      }
      const visto = await page.evaluate(medir);
      const dito = dizer(visto);
      const { nav, conversa, grade, controle, portas } = visto;
      assert.ok(nav.visivel, `${onde}: a navegação não apareceu: ${dito}`);
      assert.deepEqual(portas.map((p) => p.texto), esperadas, onde);
      assert.equal(await page.locator(".linha-canais, .ramal-trilha-conversa, .sessao-navegacao").count(), 0);
      const { voz, canais, conta, campo } = visto;
      assert.equal(nav.fundo, controle.fundo, onde);
      assert.equal(nav.raio, "0px", onde);
      assert.ok(visto.tituloInteiro, `${onde}: título dos canais cortado`);
      // Mesmos limites verticais que a grade, sem invadir voz ou texto.
      assert.equal(nav.caixa.left, grade.caixa.left, dito);
      assert.equal(nav.caixa.top, grade.caixa.top, dito);
      assert.equal(nav.caixa.bottom, grade.caixa.bottom, dito);
      assert.ok(nav.caixa.top >= 0 && nav.caixa.bottom <= altura, dito);
      assert.equal(nav.caixa.right, voz.left, dito);
      assert.equal(nav.caixa.top, voz.top, onde);
      assert.ok(voz.height > 0 && voz.bottom <= canais.top, dito);
      assert.equal(nav.caixa.right, canais.left, dito);
      assert.equal(canais.right, conversa.caixa.left, dito);
      assert.equal(canais.top, conversa.caixa.top, dito);
      assert.equal(canais.bottom, grade.caixa.bottom, dito);
      assert.ok(campo.bottom <= conversa.caixa.bottom && campo.left >= canais.right, dito);
      if (largura === 1440) assert.equal(nav.caixa.width, 108, dito);
      for (const [i, porta] of portas.entries()) {
        const qual = `${onde}, «${porta.texto}»`;
        assert.equal(porta.cor, controle.cor, qual);
        assert.equal(porta.fundo, "rgba(0, 0, 0, 0)", qual);
        assert.equal(porta.borda, `0px none ${porta.cor}`, qual);
        assert.ok(porta.contraste >= 4.5, `${qual}: contraste ${porta.contraste}`);
        assert.ok(porta.caixa.height >= 44, qual);
        assert.ok(Math.abs(porta.caixa.left - nav.caixa.left - nav.recuo) <= 1, qual);
        assert.ok(Math.abs(nav.caixa.right - porta.caixa.right - nav.recuo) <= 1, qual);
        assert.ok(porta.caixa.top >= (i ? portas[i - 1].caixa.bottom : nav.caixa.top) && porta.caixa.bottom <= conta.top, qual);
      }
      assert.ok(conta.bottom <= altura && conta.height >= 44, dito);
      assert.match(await page.locator(".ramal-conta").getAttribute("aria-label"), /^Seu perfil\b/, onde);

      const pessoas = page.locator(".ramal-trilha-pessoas");
      await pessoas.focus();
      await page.keyboard.press("Enter");
      assert.equal(await pessoas.getAttribute("aria-expanded"), "true", onde);
      const modal = page.locator('#ramal-pessoas[role="dialog"][aria-modal="true"]');
      const caixa = await modal.locator(".ramal-modal-caixa").boundingBox();
      assert.ok(caixa && Math.abs(caixa.x * 2 + caixa.width - largura) <= 1, dito);
      assert.equal(await modal.locator("#lista-roster").count(), 1);
      assert.equal(await page.locator(".paineis .painel-pessoas, #perfis-entrada").count(), 0);
      assert.equal(await page.locator(".painel-linha").evaluate((no) => no.getBoundingClientRect().width), conversa.caixa.width);
      if (process.env.SEELE_PREVIEW_DIR) {
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `navegacao-pessoas-abertas-${tema}-${largura}x${altura}.png`) });
      }
      await page.keyboard.press("Escape");
      assert.equal(await pessoas.getAttribute("aria-expanded"), "false", onde);
      assert.equal(await page.locator(".painel-pessoas").isVisible(), false, onde);
      assert.equal(await page.locator(".painel-canais").isVisible(), true, onde);
      assert.equal(await page.locator(".ramal-voz").isVisible(), true, onde);
      assert.equal(await page.locator(".ramal-servidores").isVisible(), true, onde);
      await page.locator(".ramal-conta").click();
      await page.locator("#perfil").waitFor();
      await page.locator("#perfil-cancelar").click();
      await page.locator("#perfil").waitFor({ state: "hidden" });
      const amigos = page.locator(".ramal-trilha-amigos");
      await amigos.click();
      const agenda = page.getByRole("dialog", { name: "Amigos", exact: true });
      assert.ok(await agenda.isVisible(), onde);
      assert.ok(await page.locator("#tela-boot").isHidden(), onde);
      assert.ok(await page.locator("#tela-sessao").isVisible(), onde);
      assert.equal(await page.evaluate(() => document.activeElement.id), "boot-amigo-codigo", onde);
      await page.locator("#boot-amigo-codigo").press("a");
      assert.equal(await page.locator("#boot-amigo-codigo").inputValue(), "a", onde);
      await page.keyboard.press("Escape");
      assert.ok(await agenda.isHidden(), onde);
      assert.equal(await page.locator(".ramal-trilha-amigos:focus").count(), 1, onde);
      assert.ok(await page.locator("#tela-sessao").isVisible(), onde);
      await page.locator(".ramal-inicio").click();
      await page.locator("#tela-boot").waitFor();
      assert.deepEqual(erros, [], `${onde}: a página lançou: ${erros.join(" | ")}`);
      console.log(`${onde}: coluna ${Math.round(nav.caixa.left)}–${Math.round(nav.caixa.right)} × ${Math.round(nav.caixa.height)} px, fundo ${nav.fundo}, raio ${nav.raio}; ${portas.map((p) => `«${p.texto}» ${Math.round(p.caixa.left)}–${Math.round(p.caixa.right)}, contraste ${p.contraste}:1`).join("; ")}`);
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
