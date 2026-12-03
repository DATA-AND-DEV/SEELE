// **O convite VIP na tela da portaria** (ADR 0071). Com o HTML e os scripts
// reais; a ponte é um duble que guarda o que a tela mandou.
//
// # O que esta bancada prende
//
// 1. **O padrão é entrar direto**: GERAR sem mexer em nada manda um uso, sete
//    dias, `entra_direto: true`, e a nota diz o preço do VIP.
// 2. As escolhas chegam ao comando como foram feitas: passa pelo porteiro,
//    cinco usos, sem prazo; e «outro» número de usos, que só sai válido.
// 3. A lista de CONVITES: o tipo, os usos, o prazo, quem entrou (apelido e
//    impressão curta), o estado em palavras, e COPIAR e REVOGAR só no que vale.
// 4. REVOGAR passa pela caixa, e leva o token e a hospedagem do diálogo.
// 5. O cartão de JÁ DECIDIDOS diz que quem admitiu foi o convite.
//
// Rodar:  node apps/seele-app/bancada/convite-vip.cjs

const assert = require("node:assert/strict");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const agora = Math.floor(Date.now() / 1000);
const estado = {
  hospedando: true, aberto: false, tem_senha: false, aceita_convites: true, portaria_ligada: true,
  pendentes: 0, alcance: "RedeLocal", hospedagem: { servidor: "A", geracao: 3, nome: "Casa do Lago" },
};
const convites = [
  {
    token: "VIPVALENDO", link: "seele://casa?convite=VIPVALENDO", observacao: "para a turma",
    entra_direto: true, usos_gastos: 2, usos_maximos: 5, criado_em: agora - 60, expira_em: agora + 86400,
    revogado_em: null, estado: "valendo",
    quem_entrou: [
      { impressao: "9f2c8a1140de77b31c05e6f92a84db30aa", apelido: "Iria", usado_em: agora - 50 },
      { impressao: "1234567890abcdef1234567890abcdef00", apelido: "", usado_em: agora - 40 },
    ],
  },
  {
    token: "PORTEIROSEMPRAZO", link: "seele://casa?convite=PORTEIROSEMPRAZO", observacao: "",
    entra_direto: false, usos_gastos: 0, usos_maximos: 1, criado_em: agora - 120, expira_em: null,
    revogado_em: null, estado: "valendo", quem_entrou: [],
  },
  {
    token: "REVOGADO", link: "seele://casa?convite=REVOGADO", observacao: "vazou",
    entra_direto: true, usos_gastos: 1, usos_maximos: 10, criado_em: agora - 999, expira_em: agora + 999,
    revogado_em: agora - 10, estado: "revogado", quem_entrou: [],
  },
];
const decidido = {
  impressao: "9f2c8a1140de77b31c05e6f92a84db30aa", apelido: "Iria", segredo: "convite-direto",
  observacao: "para a turma", bateu_em: agora - 50, batidas: 1, decidido_em: agora - 50, admitido: true,
};

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    await page.addInitScript((tabela) => {
      window.tabela = tabela;
      window.chamadas = [];
      window.__TAURI__ = {
        core: { invoke: async (cmd, args) => {
          chamadas.push({ cmd, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args)) });
          if (tabela[cmd] && typeof tabela[cmd] === "object" && "__lanca" in tabela[cmd]) throw structuredClone(tabela[cmd].__lanca);
          return structuredClone(tabela[cmd] ?? null);
        } },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({
      meu_servidor: { nome: "Casa do Lago", alvo: "127.0.0.1:8383" },
      estado_da_porta: estado,
      pedidos_da_portaria: [decidido],
      convites_do_server: convites,
      criar_convite_do_server: "seele://casa?convite=NOVO",
    }));
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(() => abrirPortaria());
    await page.waitForFunction(() => document.querySelectorAll("#portaria-convites > li").length === 3);

    // 1. O padrão: entra direto, um uso, sete dias.
    assert.match(await page.evaluate(() => $("portaria-convite-nota").textContent), /entra sem esperar a sua aprovação/,
      "a nota do VIP não diz o preço dele");
    await page.fill("#portaria-observacao", "para a Iria");
    await page.evaluate(() => { chamadas.length = 0; });
    await page.click("#portaria-gerar");
    await page.waitForFunction(() => chamadas.some((c) => c.cmd === "criar_convite_do_server"));
    assert.deepEqual(
      await page.evaluate(() => chamadas.find((c) => c.cmd === "criar_convite_do_server").args),
      { observacao: "para a Iria", termos: { usos: 1, prazo_dias: 7, entra_direto: true } },
      "o padrão do convite não é um uso, sete dias, entra direto",
    );

    // 2. As escolhas: passa pelo porteiro, cinco usos, sem prazo.
    await page.selectOption("#portaria-convite-tipo", "porteiro");
    assert.match(await page.evaluate(() => $("portaria-convite-nota").textContent), /espera você aprovar/);
    await page.selectOption("#portaria-convite-usos", "5");
    await page.selectOption("#portaria-convite-prazo", "sem");
    await page.evaluate(() => { chamadas.length = 0; });
    await page.click("#portaria-gerar");
    await page.waitForFunction(() => chamadas.some((c) => c.cmd === "criar_convite_do_server"));
    assert.deepEqual(
      await page.evaluate(() => chamadas.find((c) => c.cmd === "criar_convite_do_server").args.termos),
      { usos: 5, prazo_dias: null, entra_direto: false },
    );

    // «Outro» número de usos: o campo aparece; vazio não gera, doze gera.
    await page.selectOption("#portaria-convite-usos", "outro");
    assert.equal(await page.evaluate(() => $("portaria-convite-usos-outro").hidden), false, "o campo do «outro» não apareceu");
    await page.evaluate(() => { chamadas.length = 0; });
    await page.click("#portaria-gerar");
    assert.match(await page.evaluate(() => $("portaria-erro").textContent), /Digite quantas vezes o convite pode ser usado/);
    assert.equal(await page.evaluate(() => chamadas.filter((c) => c.cmd === "criar_convite_do_server").length), 0,
      "gerou um convite sem número de usos");
    await page.fill("#portaria-convite-usos-outro", "12");
    await page.click("#portaria-gerar");
    await page.waitForFunction(() => chamadas.some((c) => c.cmd === "criar_convite_do_server"));
    assert.equal(await page.evaluate(() => chamadas.find((c) => c.cmd === "criar_convite_do_server").args.termos.usos), 12);

    // 3. A lista.
    const cartoes = await page.evaluate(() => [...document.querySelectorAll("#portaria-convites > li")].map((li) => ({
      texto: li.textContent,
      botoes: [...li.querySelectorAll("button")].map((b) => b.textContent),
      quem: [...li.querySelectorAll(".portaria-quem")].map((q) => q.textContent),
    })));
    assert.match(cartoes[0].texto, /«para a turma»/);
    assert.match(cartoes[0].texto, /Entra direto/);
    assert.match(cartoes[0].texto, /2 de 5 usos/);
    assert.match(cartoes[0].texto, /vale até/);
    assert.match(cartoes[0].texto, /Ativo/);
    assert.equal(cartoes[0].quem.length, 2, "a lista não diz quem entrou com o convite");
    assert.match(cartoes[0].quem[0], /Iria/);
    assert.match(cartoes[0].quem[0], /9f2c8a11 40de77b3/, "a impressão curta não aparece em grupos");
    assert.match(cartoes[0].quem[1], /sem apelido/);
    assert.deepEqual(cartoes[0].botoes, ["Copiar o link", "Desativar"]);
    assert.match(cartoes[1].texto, /Espera a sua aprovação/);
    assert.match(cartoes[1].texto, /sem prazo/);
    assert.match(cartoes[1].texto, /0 de 1 uso\b/);
    assert.match(cartoes[1].texto, /Ninguém entrou com ele ainda/);
    assert.match(cartoes[2].texto, /Desativado/);
    assert.deepEqual(cartoes[2].botoes, [], "um convite revogado ainda oferece botões");
    assert.match(await page.evaluate(() => $("portaria-estado-convites").textContent), /2 convites valendo/);

    // 4. REVOGAR passa pela caixa e leva o token e a hospedagem.
    await page.evaluate(() => { chamadas.length = 0; [...document.querySelectorAll("#portaria-convites > li")][0]
      .querySelectorAll("button")[1].click(); });
    await page.waitForFunction(() => !$("moderar").hidden);
    assert.equal(await page.evaluate(() => chamadas.some((c) => c.cmd === "revogar_convite_do_server")), false,
      "o REVOGAR revogou antes da confirmação");
    assert.match(await page.evaluate(() => $("moderar").textContent), /continua dentro/,
      "a caixa não diz que ninguém sai de dentro");
    await page.click("#moderar-confirmar");
    await page.waitForFunction(() => chamadas.some((c) => c.cmd === "revogar_convite_do_server"));
    assert.deepEqual(
      await page.evaluate(() => chamadas.find((c) => c.cmd === "revogar_convite_do_server").args),
      { token: "VIPVALENDO", hospedagem: { servidor: "A", geracao: 3 } },
    );

    // 5. Quem o convite admitiu, em JÁ DECIDIDOS.
    assert.match(await page.evaluate(() => $("portaria-decididos").textContent), /Entrou direto com o convite «para a turma»/);

    assert.deepEqual(erros, [], `erros na página: ${erros.join(" | ")}`);
  } finally {
    await browser.close();
    server.close();
  }
  console.log("convite VIP: o padrão entra direto; as escolhas chegam como foram feitas; a lista diz quem entrou; REVOGAR confirma e leva a hospedagem.");
})().catch((e) => { console.error(e); process.exit(1); });
