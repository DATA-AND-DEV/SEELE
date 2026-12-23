// **A sala parada não gasta** (2.0.9): com dois servidores, ninguém falando e
// os eventos de costume chegando, a página não refaz o que não mudou.
//
// O que gastava era escrever de novo o mesmo texto e refazer as placas da
// coluna a cada evento do outro servidor: cada nó trocado faz o motor refazer o
// estilo da sessão inteira. A CPU não se compara entre máquinas; o que se
// prende aqui é a causa, que se conta:
//
// 1. em cinco segundos, nenhuma mudança na árvore além dos relógios da
//    chamada, e um teto de recálculos
//    de estilo por segundo (só no Chromium, que os conta);
// 2. a coluna acompanha o que muda no outro servidor: mensagem não lida, queda,
//    volta, troca de vista, voz, nome e servidor hospedado, uma mudança por vez;
// 3. o cabeçalho e o palco da chamada escrevem o que muda, uma vez cada;
// 4. a moldura do perfil anima só por opacidade e giro, que não repintam a
//    foto, e o anel não some no começo do ciclo: a regra do avatar da chamada é
//    mais específica do que a da moldura.
//
// Rodar:  PLAYWRIGHT=<node_modules/playwright> node apps/seele-app/bancada/sala-parada.cjs [--webkit]

"use strict";
const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const motores = require("./playwright.cjs");

const SESSOES = [
  { carimbo: { sessao: 1, geracao: 1 }, endereco: "um.exemplo:8383", nome: "Casa do Lago", na_vista: true, foco_de_voz: true, na_sala_de_voz: "Sala principal", onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false },
  { carimbo: { sessao: 2, geracao: 1 }, endereco: "dois.exemplo:8383", nome: "Oficina Aurora", na_vista: false, foco_de_voz: false, na_sala_de_voz: null, onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false },
];

function ponte({ tabela, snapshot, sessoes }) {
  const ouvintes = new Map();
  window.banca = { snapshot, sessoes, meu: null, chamadas: 0, emitir: (canal, payload) => { for (const f of ouvintes.get(canal) ?? []) f({ payload }); } };
  window.__TAURI__ = {
    core: { invoke: async (cmd) => {
      banca.chamadas += 1;
      if (cmd === "snapshot") return structuredClone(banca.snapshot);
      if (cmd === "sessoes") return structuredClone(banca.sessoes);
      if (cmd === "meu_servidor") return banca.meu;
      return Object.hasOwn(tabela, cmd) ? structuredClone(tabela[cmd]) : null;
    } },
    event: { listen: async (canal, f) => { ouvintes.set(canal, [...(ouvintes.get(canal) ?? []), f]); return () => {}; } },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

(async () => {
  const noWebkit = process.argv.includes("--webkit");
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await motores[noWebkit ? "webkit" : "chromium"]().launch({ headless: true });
  try {
    const snapshot = retrato({ server: "Casa do Lago", me: 1, carimbo: { sessao: 1, geracao: 1 } });
    const pagina = await navegador.newPage({ viewport: { width: 1440, height: 900 } });
    pagina.setDefaultTimeout(8000);
    const erros = [];
    pagina.on("pageerror", (e) => erros.push(e.message));
    await pagina.addInitScript(ponte, { tabela: respostas({ microfones: [], saidas: [] }), snapshot, sessoes: SESSOES });
    await pagina.goto(`http://127.0.0.1:${servidor.address().port}/`);
    await pagina.waitForTimeout(800);
    await pagina.evaluate(async () => {
      for (const s of document.querySelectorAll("section.tela")) s.hidden = s.id !== "tela-sessao";
      await atualizar();
      await abrirChamada();
      await recarregarSessoes();
    });
    await pagina.waitForTimeout(1500);

    // ---- 1. parada
    await pagina.evaluate(() => {
      const onde = (no) => { const e = no.nodeType === 1 ? no : no.parentElement; return e?.id || String(e?.className || e?.tagName); };
      window.mudancas = [];
      new MutationObserver((ms) => { for (const m of ms) {
        if (m.type === "attributes" && m.target.getAttribute(m.attributeName) === m.oldValue) continue;
        mudancas.push(`${m.type === "attributes" ? `@${m.attributeName}` : m.type} ${onde(m.target)}`);
      } }).observe(document.getElementById("tela-sessao"), { subtree: true, childList: true, characterData: true, attributes: true, attributeOldValue: true });
      // O ritmo do núcleo numa sala calada, e o do outro servidor.
      window.relogios = [setInterval(() => banca.emitir("seele://event", { sessao: 1, geracao: 1, evento: "TelemetryChanged" }), 250),
        setInterval(() => banca.emitir("seele://event", { sessao: 2, geracao: 1, evento: "TelemetryChanged" }), 250),
        setInterval(() => aoMudarUmaSessao(), 250)];
    });
    const cdp = noWebkit ? null : await pagina.context().newCDPSession(pagina);
    await cdp?.send("Performance.enable");
    const estilos = async () => (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "RecalcStyleCount").value;
    const [estilosAntes, chamadasAntes] = [cdp ? await estilos() : 0, await pagina.evaluate(() => { mudancas.length = 0; return banca.chamadas; })];
    await pagina.waitForTimeout(5000);
    const parada = await pagina.evaluate((antes) => ({ mudancas: [...mudancas], chamadas: banca.chamadas - antes }), chamadasAntes);
    const porSegundo = cdp ? ((await estilos()) - estilosAntes) / 5 : null;
    assert.ok(parada.chamadas >= 50, `o caso não mede o que diz: só ${parada.chamadas} pedidos em 5 s`);
    // Os dois relógios da chamada andam de segundo em segundo, e é para andarem.
    const relogios = ["characterData tel-uptime", "characterData chamada-duracao"];
    for (const r of relogios) assert.ok(parada.mudancas.filter((m) => m === r).length <= 6, `${r} anda mais que uma vez por segundo`);
    parada.mudancas = parada.mudancas.filter((m) => !relogios.includes(m));
    const contadas = Object.entries(parada.mudancas.reduce((c, m) => ({ ...c, [m]: (c[m] ?? 0) + 1 }), {})).sort((a, b) => b[1] - a[1]);
    assert.ok(parada.mudancas.length <= 2, `a sala parada mudou ${parada.mudancas.length} vezes em 5 s: ${JSON.stringify(contadas.slice(0, 8))}`);
    if (cdp) assert.ok(porSegundo <= 14, `a sala parada refaz o estilo ${porSegundo} vezes por segundo; o teto é 14`);

    // ---- 2. a coluna acompanha
    const placa = () => pagina.evaluate(() => {
      const b = document.querySelector('#trilha-sessoes [data-sessao="2"]');
      return { rotulo: b.getAttribute("aria-label"), enlace: b.dataset.enlace, atual: b.classList.contains("trilha-atual"), marcas: [...b.querySelectorAll(".trilha-marca, .trilha-naolidas")].map((m) => m.textContent) };
    });
    const mudar = async (campos, meu) => {
      await pagina.evaluate(([campos, meu]) => { Object.assign(banca.sessoes[1], campos); if (meu !== undefined) banca.meu = meu; }, [campos, meu]);
      await pagina.waitForTimeout(700);
      return placa();
    };
    const calma = await placa();
    assert.deepEqual([calma.marcas, calma.enlace, calma.atual], [[], "online", false]);
    const comNaoLidas = await mudar({ nao_lidas: 3, mudou: true });
    assert.ok(comNaoLidas.marcas.some((m) => m.includes("3")), `a não lida não chegou à coluna: ${JSON.stringify(comNaoLidas)}`);
    assert.ok((await mudar({ nao_lidas: 4 })).marcas.some((m) => m.includes("4")), "a segunda não lida não chegou");
    assert.deepEqual((await mudar({ nao_lidas: 0, mudou: true })).marcas, ["•"]);
    assert.equal((await mudar({ mudou: false, enlace: "reconectando" })).enlace, "reconectando", "a queda não chegou à coluna");
    assert.deepEqual(await mudar({ enlace: "online" }), calma, "de volta, a placa não é a de antes");
    assert.equal((await mudar({ foco_de_voz: true, na_sala_de_voz: "Oficina" })).marcas.length, 1, "a voz não chegou à coluna");
    assert.notEqual((await mudar({ foco_de_voz: false, na_sala_de_voz: null, nome: "Oficina Boreal" })).rotulo, calma.rotulo, "o nome novo não chegou");
    await mudar({ nome: "Oficina Aurora" }, { alvo: "127.0.0.1:8383", nome: "Meu canto" });
    assert.equal(await pagina.evaluate(() => document.querySelectorAll("#trilha-hospedando .trilha-hospedado").length), 1, "o servidor no ar não chegou à coluna");
    await mudar({}, null);
    assert.equal(await pagina.evaluate(() => document.querySelectorAll("#trilha-hospedando .trilha-hospedado").length), 0);
    const vista = await pagina.evaluate(async () => {
      banca.sessoes[0].na_vista = false;
      banca.sessoes[1].na_vista = true;
      await recarregarSessoes();
      return [...document.querySelectorAll("#trilha-sessoes .trilha-atual")].map((b) => b.dataset.sessao);
    });
    assert.deepEqual(vista, ["2"], "a troca de vista não chegou à coluna");
    await pagina.evaluate(async () => { banca.sessoes[0].na_vista = true; banca.sessoes[1].na_vista = false; await recarregarSessoes(); });

    // ---- 3. o que muda é escrito
    const escrito = await pagina.evaluate(async () => {
      const ler = () => [$("barra-servidor-nome").textContent, $("barra-servidor-nome").title, $("barra-servidor-sub").textContent, $("chamada-conexao").textContent];
      const antes = ler();
      Object.assign(banca.snapshot, { server: "Casa Nova", link_state: "Unverified", link: { Battery: 200 } });
      await atualizar();
      await atualizarChamada();
      return { antes, depois: ler() };
    });
    assert.equal(escrito.antes[0], "Casa do Lago");
    assert.deepEqual(escrito.depois, ["Casa Nova", "Casa Nova", "Servidor · Servidor ainda não confirmado", "Conexão perdida"]);

    // ---- 4. a moldura do perfil na chamada
    for (const efeito of ["aurora", "brilho", "pulso", "prisma"]) {
      const moldura = await pagina.evaluate((efeito) => {
        const foto = document.querySelector("#chamada-grade .chamada-avatar");
        foto.dataset.molduraDoPerfil = "1";
        foto.dataset.efeito = efeito;
        const animam = document.getAnimations().filter((a) => a.effect?.target === foto);
        for (const a of animam) { a.pause(); a.currentTime = 0; }
        const propriedades = animam.flatMap((a) => a.effect.getKeyframes().flatMap(Object.keys))
          .filter((k) => !["offset", "computedOffset", "easing", "composite"].includes(k));
        return { anel: getComputedStyle(foto).boxShadow, quantas: animam.length, propriedades: [...new Set(propriedades)] };
      }, efeito);
      assert.ok(moldura.quantas > 0, `${efeito}: a moldura não anima na chamada`);
      assert.ok(moldura.propriedades.every((p) => ["opacity", "transform"].includes(p)), `${efeito}: a moldura repinta a foto: ${moldura.propriedades}`);
      assert.match(moldura.anel, /0px 0px 0px 4px/, `${efeito}: o anel some no começo do ciclo: ${moldura.anel}`);
    }
    assert.deepEqual(erros, []);
    console.log(`sala-parada (${noWebkit ? "webkit" : "chromium"}): ${parada.mudancas.length} mudanças em 5 s${cdp ? `, ${porSegundo} recálculos de estilo por segundo` : ""}; a coluna e a chamada acompanham o que muda`);
  } finally {
    await navegador.close();
    servidor.close();
  }
})().then(() => process.exit(0), (erro) => { console.error(erro); process.exit(1); });
