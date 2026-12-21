// **As prévias na caixa de compartilhar.**
//
// A UI é a real; a ponte é um dublê do aplicativo, que segura cada prévia até a
// bancada soltá-la. O que ela prende (2.1.0, o seletor que travava no Windows):
//
//  1. Abrir a caixa lista sem pedir prévia nenhuma antes de haver cartão; os
//     cartões à vista pedem a sua (`previa_de_tela`, pelo `id` e pelo nome), uma
//     por vez: nunca duas no ar.
//  2. A prévia que volta vai para o cartão da fonte dela, e só dela: o quadro
//     do cartão passa a mostrar a imagem.
//  3. O que não é uma imagem em `data:` não entra no estilo.
//  4. Redesenhar a lista mantém as prévias que já chegaram, sem pedir de novo.
//  5. Uma prévia que volta depois de a lista mudar não entra em cartão nenhum.
//  6. Escolher um cartão cancela a que está no ar (`cancelar_previas_de_tela`)
//     e para a fila; a que volta depois disso não pinta nada.
//  7. Fechar a caixa esquece as prévias, e a próxima abertura pede de novo.
//
//   PLAYWRIGHT=<playwright-core> node apps/seele-app/bancada/previas-de-tela.cjs

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const chromium = require("./playwright.cjs").chromium();

// Um PNG de um ponto, vermelho.
const IMAGEM =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    const erros = [];
    page.on("pageerror", (erro) => erros.push(String(erro)));
    await page.addInitScript(
      (table) => {
        window.testTable = table;
        window.testCalls = [];
        // As prévias pedidas e ainda no ar: a bancada solta cada uma com a
        // resposta que quiser.
        window.noAr = [];
        window.__TAURI__ = {
          core: {
            invoke: async (cmd, args) => {
              window.testCalls.push({ cmd, args });
              if (cmd === "previa_de_tela") return new Promise((soltar) => window.noAr.push({ args, soltar }));
              return Object.hasOwn(table, cmd) ? table[cmd] : null;
            },
          },
          event: { listen: async () => () => {} },
          window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
        };
      },
      respostas({
        snapshot: null,
        microfones: [],
        saidas: [],
        pacotes_no_cache: [],
        aceites_de_mods: [],
        exclusao_do_som_da_captura: "Excluido",
        som_da_tela: { volume: 1, calada: false },
        limite_da_mensagem: 4096,
        previas_consentidas: [],
        permissao_de_tela: "Concedida",
        cancelar_previas_de_tela: null,
        fontes_de_tela: [
          { id: 0, nome: "Monitor 1", monitor: true, largura: 1920, altura: 1080 },
          { id: 1, nome: "Editor", monitor: false, largura: 1200, altura: 800 },
          { id: 2, nome: "Navegador", monitor: false, largura: 1300, altura: 900 },
        ],
      }),
    );
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate((r) => {
      window.testTable.snapshot = r;
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(r);
    }, retrato());

    const cartoes = () =>
      page.evaluate(() =>
        [...document.querySelectorAll("#compartilhar-fontes .compartilhar-fonte")].map((botao) => ({
          nome: botao.dataset.nomeDaFonte,
          comPrevia: botao.dataset.comPrevia === "sim",
          fundo: getComputedStyle(botao, "::before").backgroundImage.slice(0, 20),
        })),
      );
    const vezes = (cmd) => page.evaluate((cmd) => window.testCalls.filter((c) => c.cmd === cmd).length, cmd);
    const noAr = () => page.evaluate(() => window.noAr.map((p) => p.args.nome));
    // Solta a prévia mais antiga no ar, com a resposta dada (ou a imagem da fonte).
    const soltar = (resposta) =>
      page.evaluate((resposta) => {
        const pedido = window.noAr.shift();
        if (!pedido) throw new Error("nenhuma prévia no ar");
        pedido.soltar(resposta === undefined ? window.imagem : resposta);
        return pedido.args.nome;
      }, resposta);
    const umaNoAr = async (onde) => {
      await page.waitForFunction(() => window.noAr.length > 0);
      await page.waitForTimeout(60);
      assert.equal((await noAr()).length, 1, `${onde}: mais de uma prévia no ar: ${JSON.stringify(await noAr())}`);
    };
    await page.evaluate((url) => { window.imagem = url; }, IMAGEM);
    const abrirAte3 = async () => {
      await page.evaluate(() => abrirCompartilhar());
      await page.waitForFunction(() => document.querySelectorAll("#compartilhar-fontes .compartilhar-fonte").length === 3);
    };

    // 1. A lista aparece sem prévia; os cartões pedem uma por vez.
    await abrirAte3();
    let vistos = await cartoes();
    assert.deepEqual(vistos.map((c) => c.nome).sort(), ["Editor", "Monitor 1", "Navegador"]);
    assert.ok(vistos.every((c) => !c.comPrevia && c.fundo === "none"), `um cartão nasceu com prévia: ${JSON.stringify(vistos)}`);
    const antesDaLista = await page.evaluate(() => {
      const i = window.testCalls.findIndex((c) => c.cmd === "fontes_de_tela");
      return window.testCalls.slice(0, i + 1).filter((c) => c.cmd === "previa_de_tela").length;
    });
    assert.equal(antesDaLista, 0, "a caixa pediu prévia antes de listar");
    await umaNoAr("a primeira");

    // 2. A prévia que volta vai para o cartão dela, e só dela.
    const primeira = await soltar();
    await umaNoAr("a segunda");
    vistos = await cartoes();
    const dela = vistos.find((c) => c.nome === primeira);
    assert.ok(dela.comPrevia && dela.fundo.startsWith('url("data:image/'), `a prévia não foi para o cartão: ${JSON.stringify(vistos)}`);
    assert.ok(vistos.filter((c) => c.nome !== primeira).every((c) => !c.comPrevia), `a prévia foi para outro cartão: ${JSON.stringify(vistos)}`);

    // 3. O que não é imagem em `data:` não entra no estilo.
    const segunda = await soltar("https://exemplo.org/x.png");
    await umaNoAr("a terceira");
    const terceira = await soltar("javascript:alert(1)");
    await page.waitForTimeout(100);
    vistos = await cartoes();
    assert.ok(
      vistos.filter((c) => c.nome === segunda || c.nome === terceira).every((c) => !c.comPrevia && c.fundo === "none"),
      `uma prévia que não é imagem foi posta: ${JSON.stringify(vistos)}`,
    );
    assert.equal(await vezes("previa_de_tela"), 3, "os três cartões não pediram uma prévia cada");

    if (process.env.SEELE_PREVIEW_DIR) {
      await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, "previas-de-tela.png") });
    }

    // 4. Redesenhar mantém o que chegou, sem pedir de novo.
    await page.evaluate(() => desenharCompartilhar());
    await page.waitForTimeout(150);
    vistos = await cartoes();
    assert.ok(vistos.find((c) => c.nome === primeira).comPrevia, "redesenhar a lista perdeu a prévia");
    assert.equal(await vezes("previa_de_tela"), 3, "a mesma lista pediu as prévias de novo");

    // 5. A prévia de uma lista anterior não entra.
    await page.evaluate(() => fecharCompartilhar());
    await abrirAte3();
    await umaNoAr("depois de reabrir");
    await page.evaluate(() => desenharCompartilhar({ relistar: true }));
    await page.waitForTimeout(150);
    await soltar();
    await page.waitForTimeout(150);
    vistos = await cartoes();
    assert.ok(vistos.every((c) => !c.comPrevia), `a prévia de uma lista anterior entrou: ${JSON.stringify(vistos)}`);

    // 6. Escolher cancela a que está no ar e para a fila; a que volta não pinta.
    await umaNoAr("depois da relista");
    const cancelamentos = await vezes("cancelar_previas_de_tela");
    const emTransito = (await noAr())[0];
    const outro = vistos.find((c) => c.nome !== emTransito).nome;
    await page.click(`#compartilhar-fontes .compartilhar-fonte[data-nome-da-fonte="${outro}"]`);
    assert.equal(await vezes("cancelar_previas_de_tela"), cancelamentos + 1, "escolher não cancelou a prévia no ar");
    const pedidas = await vezes("previa_de_tela");
    await soltar();
    await page.waitForTimeout(200);
    vistos = await cartoes();
    assert.ok(!vistos.find((c) => c.nome === emTransito).comPrevia, `a prévia que voltou depois da escolha pintou o cartão: ${JSON.stringify(vistos)}`);
    assert.equal(await vezes("previa_de_tela"), pedidas, "depois da escolha a fila seguiu pedindo");

    // 7. Fechar esquece; a próxima abertura pede de novo.
    await page.evaluate(() => fecharCompartilhar());
    await abrirAte3();
    vistos = await cartoes();
    assert.ok(vistos.every((c) => !c.comPrevia), `a caixa reaberta guardou a prévia da anterior: ${JSON.stringify(vistos)}`);
    await umaNoAr("na reabertura");
    assert.equal(await vezes("previa_de_tela"), pedidas + 1, "a caixa reaberta não pediu as prévias de novo");
    await page.evaluate(() => fecharCompartilhar());
    await page.evaluate(() => window.noAr.splice(0).forEach((p) => p.soltar(null)));

    assert.deepEqual(erros, []);
    console.log("previas-de-tela: nenhuma antes da lista, uma por vez, postas só no cartão da fonte, recusadas fora de data:image, mantidas ao redesenhar, de lista velha jogadas fora, canceladas e congeladas na escolha, esquecidas ao fechar.");
  } finally {
    await browser.close();
    await new Promise((ok) => server.close(ok));
  }
})().catch((erro) => {
  console.error(erro);
  process.exitCode = 1;
});
