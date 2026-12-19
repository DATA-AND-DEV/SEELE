// A lista precisa rolar dentro da caixa, com o cabeçalho e a conversa parados.
// PLAYWRIGHT=<caminho> node apps/seele-app/bancada/rolagem-dos-mods.cjs
"use strict";

const assert = require("node:assert/strict");
const { abrir } = require("./mesa-de-texto.cjs");
const { servir } = require("./telas.cjs");
const motores = require("./playwright.cjs");

async function preparar() {
  const chamar = invoke;
  const respostas = {
    mods_instalados: Array.from({ length: 24 }, (_, i) => ({
      id: "oficina/ensaio-" + String(i + 1).padStart(2, "0"), version: "1.0.0", api: 8,
      hash: (i + 1).toString(16).padStart(2, "0").repeat(32), client: null, arquivos: [],
      repo: null, reach: [], server: false, tema: false, refused: null, enabled: false,
      pinta: false, exigencia_vale_na_rede: true,
    })),
    estou_hospedando: true, conjunto_exigido_agora: "0".repeat(64),
    pacotes_no_cache: [], aceites_de_mods: [], maquinas_aceitas: [],
  };
  invoke = async (cmd, args) => Object.hasOwn(respostas, cmd) ? structuredClone(respostas[cmd]) : chamar(cmd, args);
  pedirAoServidor = async () => ({ ok: true, conjunto: respostas.conjunto_exigido_agora, mods: [] });
  await carregarMods();
  const base = mesa.mensagens[0];
  mesa.mensagens = Array.from({ length: 45 }, (_, i) => ({
    ...base, id: i + 1, at_seconds: base.at_seconds + i * 64, body: "Trecho " + (i + 1),
  }));
  await sincronizarMensagens(++mesa.retrato.messages_revision);
  await document.fonts.ready;
  $("lista-mensagens").scrollTop = 200;
}

async function conferir(navegador, servidor, largura, altura) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura, altura });
  try {
    await pagina.evaluate(preparar);
    const fundo = () => pagina.evaluate(() => [$("lista-mensagens").scrollTop, window.scrollY]);
    const antes = await fundo();
    assert.ok(await pagina.evaluate(() => {
      const chat = $("lista-mensagens");
      return chat.scrollTop > 0 && chat.scrollTop + chat.clientHeight < chat.scrollHeight;
    }), "a conversa precisa poder rolar nas duas direções");

    await pagina.click(".ramal-trilha-mods");
    await pagina.waitForSelector("#ramal-mods-lista > li:nth-child(24)", { state: "attached" });
    assert.ok(await pagina.isHidden("#mods-gestao-erro"));
    const topo = pagina.locator("#ramal-mods .ramal-modal-topo");
    const cabecalho = await topo.boundingBox();
    const painel = pagina.locator("#painel-mods");
    const posicao = () => painel.evaluate(no => no.scrollTop);
    const limite = await painel.evaluate(no => no.scrollHeight - no.clientHeight);
    assert.ok(limite > 0, "a lista de 24 mods foi cortada sem poder rolar");

    // O WebKit pode emitir scrollend entre etapas de um mesmo movimento.
    const rolar = async (gesto, destino = null) => {
      await painel.evaluate(no => {
        mesa.rolou = false;
        no.addEventListener("scrollend", () => { mesa.rolou = true; }, { once: true });
      });
      await gesto();
      await pagina.waitForFunction(alvo => {
        const atual = $("painel-mods").scrollTop;
        return mesa.rolou && (alvo === null ? atual > 0 : Math.abs(atual - alvo) <= 1);
      }, destino);
    };
    const noFim = async () => {
      const ultimo = pagina.locator("#ramal-mods-lista > li").last();
      assert.ok(await ultimo.evaluate(no => {
        const caixa = no.getBoundingClientRect();
        const area = $("painel-mods").getBoundingClientRect();
        return caixa.top >= area.top && caixa.bottom <= area.bottom
          && no.contains(document.elementFromPoint(caixa.x + caixa.width / 2, caixa.y + caixa.height / 2));
      }), "o último mod ficou cortado");
      // A chave do último MOD e as ações do rodapé continuam ao alcance do clique.
      assert.ok(await pagina.evaluate(() => {
        const alvos = [document.querySelector("#ramal-mods-lista > li:last-child .ramal-mods-chave"),
          ...document.querySelectorAll("#ramal-mods .ramal-mods-acoes button")];
        return alvos.length > 1 && alvos.every(no => {
          const caixa = no.getBoundingClientRect();
          return caixa.width > 0 && caixa.bottom <= innerHeight && caixa.right <= innerWidth
            && no.contains(document.elementFromPoint(caixa.x + caixa.width / 2, caixa.y + caixa.height / 2));
        });
      }), "uma chave ou uma ação do rodapé ficou fora de alcance");
      assert.deepEqual(await topo.boundingBox(), cabecalho);
      assert.deepEqual(await fundo(), antes);
      return posicao();
    };

    // O teclado funciona assim que o modal abre, sem clicar na lista.
    await rolar(() => pagina.keyboard.press("PageDown"));
    await rolar(() => pagina.keyboard.press("End"), limite);
    const teclado = await noFim();
    await rolar(() => pagina.keyboard.press("Home"), 0);

    await pagina.mouse.move(largura / 2, altura * 0.7);
    await rolar(() => pagina.mouse.wheel(0, 480));
    await rolar(() => pagina.mouse.wheel(0, limite), limite);
    const roda = await noFim();
    await pagina.mouse.wheel(0, 480);

    await pagina.keyboard.press("Escape");
    await pagina.waitForSelector(".ramal-trilha-mods:focus");
    await pagina.keyboard.press("Enter");
    await pagina.waitForSelector("#painel-mods:focus");
    assert.equal(await posicao(), 0, "reabrir mostra o começo da lista");
    await rolar(() => pagina.keyboard.press("Space"));
    assert.ok(await pagina.evaluate(() => !mesa.chamadas.some(c => c.cmd === "set_talking")),
      "Espaço no painel de mods acionou o microfone");
    await pagina.keyboard.press("Shift+Tab");
    await pagina.waitForSelector("#ramal-mods .ramal-mods-busca:focus");
    await pagina.keyboard.press("Escape");
    await pagina.waitForSelector(".ramal-trilha-mods:focus");
    assert.deepEqual(await fundo(), antes);
    assert.deepEqual(erros, []);
    console.log(largura + "×" + altura, "24 mods, roda", roda, "teclado", teclado,
      "chat", antes[0], "página", antes[1], "Espaço, Shift+Tab até a busca, alcance e Esc OK");
  } finally { await contexto.close(); }
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["webkit", "chromium"]) {
      const navegador = await motores[motor]().launch({ headless: true });
      try {
        console.log(motor);
        await conferir(navegador, servidor, 720, 480);
        await conferir(navegador, servidor, 1280, 800);
      } finally { await navegador.close(); }
    }
  } finally { servidor.close(); }
})().catch(erro => { console.error(erro); process.exitCode = 1; });
