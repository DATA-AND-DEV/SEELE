// **Refazer a permissão de gravar a tela**, a caixa `#refazer-tela`, no WebKit.
//
// Relato do dono em 05/12/2026, com a 2.0.5: «depois que atualizo, o Mac não
// deixa compartilhar a tela; em Privacidade está permitido, mas não
// compartilha. Toda vez que reinstalar, ele tem que tirar a permissão velha».
// O macOS guarda a permissão junto do requisito de assinatura, e o ad-hoc tem
// um requisito por versão. A abertura agora sabe que a assinatura mudou
// (`gravacao_de_tela.rs`, `oferta_da_abertura`) e oferece refazer.
//
// WebKit, e não Chromium: é o motor da janela do app no macOS, o único sistema
// em que esta caixa existe.
//
// A UI é a real; a ponte é um dublê do aplicativo com o contrato do Rust: a
// oferta da abertura (uma resposta por execução), o REFAZER (sem argumento: o
// identificador é do app) e o REABRIR. O que ela prende:
//
//  1. Sem oferta, nada abre; a pergunta da abertura é feita uma vez só.
//  2. Com oferta (assinatura mudou), a caixa abre sozinha, diz por quê, diz o
//     que REFAZER faz antes do aperto, e o foco nasce no AGORA NÃO. Nada roda
//     sem aperto.
//  3. AGORA NÃO e Escape fecham sem rodar nada.
//  4. REFAZER que falha diz a frase da falha, e a caixa continua oferecendo.
//  5. REFAZER que dá certo roda uma vez, sem argumento, e troca a caixa pelos
//     passos nos Ajustes e o REABRIR, com o foco nele.
//  6. REABRIR direto sem servidor; com um no ar, pergunta antes.
//  7. As outras frases: a primeira versão que lembra, e o aviso de assinatura
//     ad-hoc.
//  8. Pela caixa de compartilhar: «Já permiti nos Ajustes e não funciona» só
//     aparece no macOS, com o pedido na tela, e abre a mesma caixa.
//
//   PLAYWRIGHT=<playwright-core> node apps/seele-app/bancada/refazer-permissao-de-tela.cjs

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const webkit = require("./playwright.cjs").webkit();

const tabela = respostas({
  snapshot: null,
  microfones: [],
  saidas: [],
  pacotes_no_cache: [],
  aceites_de_mods: [],
  exclusao_do_som_da_captura: "Excluido",
  som_da_tela: { volume: 1, calada: false },
  limite_da_mensagem: 4096,
  previas_consentidas: [],
  fontes_de_tela: [],
});

/** Uma janela nova do app, com a oferta que a abertura vai responder. */
async function abrirJanela(browser, base, { oferta = null, plataforma = "macos" } = {}) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  const erros = [];
  page.on("pageerror", (erro) => erros.push(String(erro)));
  await page.addInitScript(
    ({ table, oferta, plataforma }) => {
      table.plataforma = plataforma;
      window.testTable = table;
      window.testCalls = [];
      window.mac = { oferta, falhar: {}, servidor: null, negou: false };
      const comandos = {
        oferta_de_refazer_a_permissao: () => {
          const o = window.mac.oferta;
          window.mac.oferta = null; // uma resposta por execução, como o Rust
          return o;
        },
        refazer_permissao_de_tela: () => null,
        reabrir_o_app: () => null,
        meu_servidor: () => window.mac.servidor,
        permissao_de_tela: () => (window.mac.negou ? "Negada" : "NaoPerguntada"),
        pedir_permissao_de_tela: () => { window.mac.negou = true; return "Negada"; },
      };
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            window.testCalls.push({ cmd, args });
            if (Object.hasOwn(window.mac.falhar, cmd)) throw window.mac.falhar[cmd];
            if (Object.hasOwn(comandos, cmd)) return comandos[cmd]();
            return Object.hasOwn(table, cmd) ? table[cmd] : null;
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    },
    { table: tabela, oferta, plataforma },
  );
  await page.goto(base);
  await page.waitForFunction(() => window.testCalls.some((x) => x.cmd === "oferta_de_refazer_a_permissao"));
  return { page, erros };
}

const vezes = (page, cmd) => page.evaluate((c) => window.testCalls.filter((x) => x.cmd === c).length, cmd);

const caixa = (page) =>
  page.evaluate(() => {
    const visto = (id) => {
      const no = $(id);
      return !no.hidden && no.getClientRects().length > 0;
    };
    return {
      aberta: visto("refazer-tela"),
      marca: $("refazer-tela-marca").textContent,
      titulo: $("refazer-tela-titulo").textContent,
      diz: $("refazer-tela-diz").textContent,
      passos: visto("refazer-tela-passos") ? [...$("refazer-tela-passos").children].map((li) => li.textContent) : [],
      nota: visto("refazer-tela-nota") ? $("refazer-tela-nota").textContent : null,
      oQueFaz: visto("refazer-tela-o-que-faz") ? $("refazer-tela-o-que-faz").textContent : null,
      refazer: visto("refazer-tela-refazer") ? $("refazer-tela-refazer").textContent : null,
      reabrir: visto("refazer-tela-reabrir") ? $("refazer-tela-reabrir").textContent : null,
      agoraNao: visto("refazer-tela-agora-nao") ? $("refazer-tela-agora-nao").textContent : null,
      erro: visto("refazer-tela-erro") ? $("refazer-tela-erro").textContent : null,
      foco: document.activeElement?.id ?? null,
    };
  });

const dito = (v) => JSON.stringify(v);

async function foto(page, nome) {
  if (process.env.SEELE_PREVIEW_DIR) {
    await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `${nome}.png`) });
  }
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await webkit.launch({ headless: true });
  const todosOsErros = [];
  try {
    // 1. Sem oferta, nada abre, e a abertura perguntou uma vez.
    {
      const { page, erros } = await abrirJanela(browser, base, { oferta: null });
      await page.waitForTimeout(150);
      const v = await caixa(page);
      assert.ok(!v.aberta, `a caixa abriu sem oferta: ${dito(v)}`);
      assert.equal(await vezes(page, "oferta_de_refazer_a_permissao"), 1);
      assert.equal(await vezes(page, "refazer_permissao_de_tela"), 0);
      todosOsErros.push(...erros);
      await page.close();
    }

    // 2. Com oferta: abre sozinha, diz por quê e o que faz, foco no AGORA NÃO.
    const { page, erros } = await abrirJanela(browser, base, {
      oferta: { motivo: "AssinaturaMudou", assinatura: "Certificado" },
    });
    await page.waitForFunction(() => !$("refazer-tela").hidden);
    let v = await caixa(page);
    assert.ok(v.aberta, `a caixa não abriu com a oferta: ${dito(v)}`);
    assert.equal(v.marca, "macOS · Gravação de tela");
    assert.equal(v.titulo, "Refaça a permissão de gravar a tela");
    assert.match(v.diz, /O SEELE foi atualizado, e o macOS não passou para a versão nova a permissão de gravar a tela/);
    assert.match(v.diz, /aparecendo ligada nos Ajustes, mas não vale mais/);
    assert.match(v.oQueFaz, /apaga só a decisão do macOS sobre o SEELE gravar a tela \(nenhuma permissão de outro app muda\)/);
    assert.equal(v.refazer, "Refazer a permissão");
    assert.equal(v.agoraNao, "Agora não");
    assert.equal(v.reabrir, null, "o REABRIR apareceu antes de refazer");
    assert.equal(v.nota, null, "com certificado não há aviso de ad-hoc");
    assert.equal(v.foco, "refazer-tela-agora-nao", "o foco não nasceu na saída que não muda nada");
    assert.equal(await vezes(page, "refazer_permissao_de_tela"), 0, "refez sem ninguém apertar");
    const papel = await page.evaluate(() => [$("refazer-tela").getAttribute("role"), $("refazer-tela").getAttribute("aria-modal")]);
    assert.deepEqual(papel, ["alertdialog", "true"]);
    await foto(page, "refazer-permissao-oferta");

    // 3. Escape fecha sem rodar nada; a oferta não volta nesta execução.
    await page.keyboard.press("Escape");
    v = await caixa(page);
    assert.ok(!v.aberta, "o Escape não fechou a caixa");
    assert.equal(await vezes(page, "refazer_permissao_de_tela"), 0);
    // E o AGORA NÃO também.
    await page.evaluate(() => abrirRefazerTela({ motivo: "AssinaturaMudou", assinatura: "Certificado" }));
    await page.locator("#refazer-tela-agora-nao").click();
    v = await caixa(page);
    assert.ok(!v.aberta, "o AGORA NÃO não fechou a caixa");
    assert.equal(await vezes(page, "refazer_permissao_de_tela"), 0);
    assert.equal(await vezes(page, "reabrir_o_app"), 0);

    // 4. REFAZER que falha: a frase da falha, e a caixa continua oferecendo.
    await page.evaluate(() => abrirRefazerTela({ motivo: "AssinaturaMudou", assinatura: "Certificado" }));
    await page.evaluate(() => { window.mac.falhar.refazer_permissao_de_tela = "PermissaoNaoRedefinida"; });
    await page.locator("#refazer-tela-refazer").click();
    await page.waitForFunction(() => !$("refazer-tela-erro").hidden);
    v = await caixa(page);
    assert.match(v.erro, /O macOS não redefiniu a permissão/);
    assert.match(v.erro, /«−».*«\+»/, "a falha não diz o caminho à mão");
    assert.equal(v.refazer, "Refazer a permissão", `a falha tirou o REFAZER: ${dito(v)}`);
    assert.equal(v.passos.length, 0, "a falha mostrou os passos de depois de refazer");
    assert.equal(v.reabrir, null);
    assert.equal(v.foco, "refazer-tela-refazer");
    await page.evaluate(() => { window.mac.falhar.refazer_permissao_de_tela = "AjustesNaoAbriram"; });
    await page.locator("#refazer-tela-refazer").click();
    await page.waitForFunction(() => /não abriram/.test($("refazer-tela-erro").textContent));
    v = await caixa(page);
    assert.match(v.erro, /Abra à mão: Ajustes do Sistema › Privacidade e Segurança › Gravação do Áudio do Sistema e da Tela/);
    await page.evaluate(() => { delete window.mac.falhar.refazer_permissao_de_tela; });

    // 5. REFAZER que dá certo: uma vez, sem argumento; passos e REABRIR.
    await page.locator("#refazer-tela-refazer").click();
    await page.waitForFunction(() => !$("refazer-tela-reabrir").hidden);
    v = await caixa(page);
    assert.equal(await vezes(page, "refazer_permissao_de_tela"), 3, "cada aperto não rodou o REFAZER uma vez");
    assert.deepEqual(
      await page.evaluate(() => window.testCalls.filter((x) => x.cmd === "refazer_permissao_de_tela").map((x) => x.args ?? null)),
      [null, null, null],
      "a página mandou argumento ao refazer: o identificador é do app, e não dela",
    );
    assert.equal(v.titulo, "Agora é nos Ajustes");
    assert.match(v.diz, /A permissão antiga foi apagada, e os Ajustes do Sistema abriram na página da gravação de tela/);
    assert.equal(v.passos.length, 3, `os passos: ${dito(v.passos)}`);
    assert.match(v.passos[0], /«Abrir Ajustes do Sistema»/);
    assert.match(v.passos[1], /Privacidade e Segurança › Gravação do Áudio do Sistema e da Tela/);
    assert.match(v.passos[1], /«Gravação de Tela» em versões anteriores do macOS/);
    assert.match(v.passos[1], /ligue a opção ao lado do SEELE/);
    assert.match(v.passos[2], /«Sair e Reabrir».*«Reabrir o SEELE».*só vale depois de reabrir/);
    assert.match(v.nota, /«\+»/);
    assert.equal(v.refazer, null, "o REFAZER continuou na tela depois de dar certo");
    assert.equal(v.oQueFaz, null);
    assert.equal(v.reabrir, "Reabrir o SEELE");
    assert.equal(v.agoraNao, "Fechar");
    assert.equal(v.erro, null, "a falha anterior ficou na tela depois do sucesso");
    assert.equal(v.foco, "refazer-tela-reabrir", "o foco não foi ao passo seguinte");
    for (const frase of [v.diz, ...v.passos, v.nota]) {
      assert.ok(frase.length <= 200, `uma frase passou de 200 caracteres (${frase.length}): ${frase}`);
    }
    await foto(page, "refazer-permissao-feito");

    // 6. REABRIR direto sem servidor; com um no ar, pergunta antes.
    await page.locator("#refazer-tela-reabrir").click();
    await page.waitForFunction(() => window.testCalls.some((x) => x.cmd === "reabrir_o_app"));
    assert.equal(await vezes(page, "reabrir_o_app"), 1);
    await page.evaluate(() => { window.mac.servidor = { nome: "TERMINAL DOGMA", porta: 8383 }; });
    await page.locator("#refazer-tela-reabrir").click();
    await page.waitForFunction(() => !$("moderar").hidden);
    assert.equal(await vezes(page, "reabrir_o_app"), 1, "reabriu com um servidor no ar sem perguntar");
    v = await caixa(page);
    assert.ok(!v.aberta, "a pergunta abriu por cima da caixa de refazer");
    const pergunta = await page.evaluate(() => ({
      titulo: $("moderar-titulo").textContent,
      rotulo: $("moderar-confirmar").textContent,
    }));
    assert.equal(pergunta.titulo, "Reabrir o SEELE");
    assert.equal(pergunta.rotulo, "Reabrir e desligar TERMINAL DOGMA");
    await page.locator("#moderar-confirmar").click();
    await page.waitForFunction(() => window.testCalls.filter((x) => x.cmd === "reabrir_o_app").length === 2);
    todosOsErros.push(...erros);
    await page.close();

    // 7. A primeira versão que lembra, com assinatura ad-hoc: a frase e o aviso.
    {
      const { page, erros } = await abrirJanela(browser, base, {
        oferta: { motivo: "PrimeiraVersaoQueLembra", assinatura: "AdHoc" },
      });
      await page.waitForFunction(() => !$("refazer-tela").hidden);
      const v = await caixa(page);
      assert.match(v.diz, /Esta versão do SEELE chega com uma assinatura nova/);
      assert.match(v.diz, /nas próximas atualizações ela continua valendo/);
      assert.match(v.nota, /saiu sem a assinatura fixa do SEELE: na próxima atualização o macOS vai pedir de novo/);
      todosOsErros.push(...erros);
      await page.close();
    }

    // 8. Pela caixa de compartilhar: o link só no macOS, e abre a mesma caixa.
    for (const plataforma of ["macos", "windows"]) {
      const { page, erros } = await abrirJanela(browser, base, { oferta: null, plataforma });
      await page.evaluate((r) => {
        window.testTable.snapshot = r;
        $("tela-boot").hidden = true;
        $("tela-sessao").hidden = false;
        desenhar(r);
      }, retrato());
      await page.waitForFunction((p) => $("barra-janela").dataset.plataforma === p, plataforma);
      await page.evaluate(() => abrirCompartilhar());
      await page.waitForFunction(() => !$("compartilhar-permissao").hidden);
      const link = await page.evaluate(() => {
        const no = $("compartilhar-ja-permiti");
        return !no.hidden && no.getClientRects().length > 0 ? no.textContent : null;
      });
      if (plataforma !== "macos") {
        assert.equal(link, null, `o link apareceu em ${plataforma}`);
      } else {
        assert.equal(link, "Já permiti nos Ajustes e não funciona");
        await foto(page, "refazer-permissao-pela-caixa");
        await page.locator("#compartilhar-ja-permiti").click();
        await page.waitForFunction(() => !$("refazer-tela").hidden);
        const v = await caixa(page);
        assert.ok(await page.evaluate(() => $("compartilhar").hidden), "a caixa de compartilhar ficou aberta por baixo");
        assert.match(v.diz, /Se o SEELE aparece ligado nos Ajustes e mesmo assim não compartilha a tela/);
        assert.equal(v.foco, "refazer-tela-agora-nao");
        assert.equal(await vezes(page, "refazer_permissao_de_tela"), 0);
        // Depois de pedido e negado, o link sai (as saídas da negação estão lá).
        await page.keyboard.press("Escape");
        await page.evaluate(() => abrirCompartilhar());
        await page.locator("#compartilhar-pedir").click();
        await page.waitForFunction(() => !$("compartilhar-permissao-saidas").hidden);
        assert.ok(await page.evaluate(() => $("compartilhar-ja-permiti").hidden), "o link ficou junto das saídas da negação");
      }
      todosOsErros.push(...erros);
      await page.close();
    }

    assert.deepEqual(todosOsErros, [], `erros na página: ${todosOsErros.join("\n")}`);
    console.log("refazer-permissao-de-tela: ok (8 partes, WebKit)");
  } finally {
    await browser.close();
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
