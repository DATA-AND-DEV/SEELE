// **As preferências da janela sobrevivem a uma página sem armazenamento**
// (2.0.9; `src/preferencias_da_pagina.rs` e `src/preferencias-da-pagina.js`).
//
// O script que o app põe na janela, com a página de verdade e um arquivo de
// mentira. Cada abertura é um contexto novo, com o armazenamento vazio:
//
// 1. a pessoa escolhe, pelas funções das telas: alertas, a coluna dos canais,
//    quem desenha o cartão, o modo de desenvolvedor e o aviso do microfone;
// 2. outra abertura, sem nada na página: as cinco voltam, já na primeira
//    leitura de cada tela;
// 3. o que a página já tem fica, e vai para o arquivo;
// 4. o que a pessoa tira sai do arquivo, e uma recarga da mesma janela não o
//    traz de volta.
//
// Rodar:  PLAYWRIGHT=<node_modules/playwright> node apps/seele-app/bancada/preferencias-no-arquivo.cjs [--webkit]

"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { servir } = require("./telas.cjs");
const { abrir } = require("./mesa-de-texto.cjs");
const motores = require("./playwright.cjs");

const SCRIPT = fs.readFileSync(path.join(__dirname, "../src/preferencias-da-pagina.js"), "utf8");
const CHAVES = ["seele.alertas.v1", "seele.ramal.divisorias.v1", "seele.mods.apresentacao", "seele.mods.desenvolvedor", "seele.aviso-do-microfone-por-voz.v1"];

/** O navegador com o script do app em cada janela, e o arquivo ao lado. */
function comOArquivo(navegador, arquivo, antes = {}) {
  return {
    newContext: async (opcoes) => {
      const contexto = await navegador.newContext(opcoes);
      await contexto.exposeFunction("__guardar", (comando, { chave, valor }) => {
        assert.equal(comando, "guardar_preferencia_da_pagina");
        if (valor === null) delete arquivo[chave];
        else arquivo[chave] = valor;
      });
      const dados = JSON.stringify(Object.fromEntries(CHAVES.map((c) => [c, arquivo[c] ?? null])));
      await contexto.addInitScript({ content: `
        if (!sessionStorage.getItem("banca")) {
          sessionStorage.setItem("banca", "sim");
          for (const [c, v] of Object.entries(${JSON.stringify(antes)})) localStorage.setItem(c, v);
        }
        globalThis.__TAURI_INTERNALS__ = { invoke: (comando, args) => __guardar(comando, args) };
        ${SCRIPT}(${dados});` });
      return contexto;
    },
  };
}

const olhar = (pagina) => pagina.evaluate(() => ({
  alertas: alertasSonoros.preferencias(),
  canais: Math.round(document.querySelector(".painel-canais").getBoundingClientRect().width),
  cartao: modPreferidoPara("pessoa.cartao"),
  desenvolvedor: modoDeDesenvolvedorLigado(),
  microfone: oAvisoDoMicrofoneFoiLido(),
}));

(async () => {
  const noWebkit = process.argv.includes("--webkit");
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await motores[noWebkit ? "webkit" : "chromium"]().launch({ headless: true });
  const janela = (arquivo, antes) => abrir(comOArquivo(navegador, arquivo, antes), servidor, { largura: 1440, altura: 900 });
  try {
    const arquivo = {};
    const primeira = await janela(arquivo);
    const padrao = await olhar(primeira.pagina);
    assert.deepEqual(arquivo, {}, "abrir sem escolher nada escreveu no arquivo");
    await primeira.pagina.evaluate(() => {
      alertasSonoros.definir({ ligado: false, volume: 0.25, grupos: { mensagens: false } });
      escolherApresentacao("pessoa.cartao", ":nativo");
      ligarModoDeDesenvolvedor(true);
      marcarOAvisoDoMicrofoneComoLido();
      localStorage.setItem("seele.outra-coisa", "fica só na página");
    });
    const divisoria = primeira.pagina.locator('[role="separator"][data-divisoria="canais"]');
    for (let i = 0; i < 4; i += 1) await divisoria.press("ArrowRight");
    const escolhido = await olhar(primeira.pagina);
    assert.equal(escolhido.alertas.ligado, false);
    assert.equal(escolhido.alertas.volume, 0.25);
    assert.ok(escolhido.canais > padrao.canais, "a coluna não mudou");
    assert.deepEqual([escolhido.cartao, escolhido.desenvolvedor, escolhido.microfone], [":nativo", true, true]);
    await primeira.pagina.waitForTimeout(100);
    assert.deepEqual(Object.keys(arquivo).sort(), [...CHAVES].sort(), "o arquivo não tem as cinco, ou tem outra coisa");
    assert.deepEqual(primeira.erros, []);
    await primeira.contexto.close();

    // A página vazia: as cinco voltam do arquivo.
    const segunda = await janela(arquivo);
    assert.deepEqual(await olhar(segunda.pagina), escolhido, "a página limpa não achou as escolhas no arquivo");

    // Desligar sai do arquivo, e a recarga da mesma janela não ressuscita.
    await segunda.pagina.evaluate(() => ligarModoDeDesenvolvedor(false));
    await segunda.pagina.waitForTimeout(100);
    assert.equal(arquivo["seele.mods.desenvolvedor"], undefined, "desligado, o modo ficou no arquivo");
    await segunda.pagina.reload();
    assert.equal(await segunda.pagina.evaluate(() => modoDeDesenvolvedorLigado()), false, "a recarga trouxe de volta o que a pessoa desligou");
    assert.deepEqual(segunda.erros, []);
    await segunda.contexto.close();

    // O que a página já tem fica, e vai para o arquivo.
    const outra = { "seele.alertas.v1": JSON.stringify({ ligado: true, volume: 0.5, grupos: {} }) };
    const terceira = await janela(arquivo, outra);
    assert.equal((await olhar(terceira.pagina)).alertas.volume, 0.5, "o arquivo passou por cima do que a página tinha");
    assert.equal((await olhar(terceira.pagina)).canais, escolhido.canais);
    assert.equal(arquivo["seele.alertas.v1"], outra["seele.alertas.v1"], "o que a página tinha não foi para o arquivo");
    assert.deepEqual(terceira.erros, []);
    await terceira.contexto.close();
  } finally {
    await navegador.close();
    servidor.close();
  }
  console.log(`preferencias-no-arquivo (${noWebkit ? "webkit" : "chromium"}): as cinco voltam do arquivo, a página manda no que já tem, e o que se tira não volta`);
})().then(() => process.exit(0), (erro) => { console.error(erro); process.exit(1); });
