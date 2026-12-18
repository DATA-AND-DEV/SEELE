// A janela do desktop inicia escura. Só a opção Sistema segue o aparelho.
// A ponte guarda a escolha fora da página para que recarregar exercite a leitura.
// SEELE_PREVIEW_DIR=<pasta> node apps/seele-app/bancada/temas-do-desktop.cjs
"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const motores = require("./playwright.cjs");

async function conferir(p, url, motor, largura) {
  p.setDefaultTimeout(6000);
  const erros = [];
  p.on("pageerror", erro => erros.push(erro.message));
  const gravados = [];
  let recusar = false;
  let bloqueio;
  await p.exposeFunction("temaDaJanela", async tema => {
    if (tema == null) return gravados.at(-1) ?? "escuro";
    if (bloqueio) {
      const espera = bloqueio;
      bloqueio = null;
      await espera;
    }
    if (recusar) throw new Error("sem espaço");
    gravados.push(tema);
    return tema;
  });
  await p.addInitScript(tabela => {
    window.acessibilidade = 0;
    window.cena = tabela;
    window.__TAURI__ = {
      core: { invoke: async (cmd, args) => {
        if (cmd === "tema_da_janela") {
          if (window.falharJanela) throw "janela";
          const salvo = await window.temaDaJanela(args.tema);
          if (args.tema) window.ultimoTemaSalvo = salvo;
          return salvo;
        }
        if (cmd === "abrir_ajustes_de_acessibilidade") return ++window.acessibilidade;
        return Object.hasOwn(tabela, cmd) ? tabela[cmd] : null;
      } },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, respostas({
    apelido_local: "Amostra", snapshot: null, microfones: [], saidas: [], amigos: [],
    ha_ajustes_de_acessibilidade: true,
  }));

  const painel = p.locator("#painel-aparencia");
  const opcao = nome => painel.getByRole("radio", { name: nome, exact: true });
  const tema = () => p.evaluate(() => document.documentElement.dataset.tema);
  async function abrir() {
    await p.locator("#botao-server").click();
    await p.locator("#secao-aparencia").click();
    await painel.waitFor();
    assert.equal(await painel.getByRole("radio").count(), 3, "faltam as três escolhas de tema");
    await p.evaluate(() => document.fonts.ready);
  }
  async function conferirTema(nome, cor) {
    assert.equal(await tema(), cor, nome);
    assert.ok(await opcao(nome).isChecked(), nome);
    assert.ok(await painel.evaluate((no, t) => {
      const estilo = getComputedStyle(no);
      const alvo = estilo.getPropertyValue("--seele-ramal-" + t + "-fundo").trim();
      return alvo !== "" && estilo.getPropertyValue("--seele-ramal-fundo").trim() === alvo;
    }, cor), "a paleta do painel não acompanhou a raiz");
  }
  async function recarregar(nome, cor) {
    const escolha = nome === "Igual ao sistema" ? "sistema" : cor;
    await p.waitForFunction(t => window.ultimoTemaSalvo === t, escolha);
    assert.equal(gravados.at(-1), escolha);
    await p.reload();
    await abrir();
    await conferirTema(nome, cor);
  }
  async function capturar(cor) {
    const pasta = process.env.SEELE_PREVIEW_DIR;
    if (pasta) await p.screenshot({ path: path.join(pasta, motor + "-" + cor + "-" + largura + ".png"), animations: "disabled" });
  }

  await p.goto(url);
  await abrir();
  await conferirTema("Escuro", "escuro"); // sistema claro e nenhuma escolha
  assert.deepEqual(gravados, []);
  assert.ok(await painel.evaluate(no => {
    const caixa = no.closest(".server-painel");
    const radios = no.querySelectorAll('input[type="radio"]');
    return caixa.scrollWidth <= caixa.clientWidth + 1 && [...radios].every(r => {
      const alvo = r.labels[0].getBoundingClientRect();
      return alvo.width >= 40 && alvo.height >= 40 && alvo.bottom <= caixa.getBoundingClientRect().bottom;
    });
  }), "opções cortadas ou sem alvo suficiente");

  await p.emulateMedia({ colorScheme: "dark" });
  await painel.locator('label:has(input[value="claro"]) .ramal-tema-amostra').click();
  await conferirTema("Claro", "claro");
  await recarregar("Claro", "claro");
  await capturar("claro");
  await p.emulateMedia({ colorScheme: "light" });
  await p.emulateMedia({ colorScheme: "dark" });
  await conferirTema("Claro", "claro");

  await p.emulateMedia({ colorScheme: "light" });
  await opcao("Claro").focus();
  await p.keyboard.press("ArrowRight");
  await conferirTema("Escuro", "escuro");
  assert.ok(await opcao("Escuro").evaluate(no => {
    const cartao = getComputedStyle(no.labels[0]);
    return no === document.activeElement && cartao.outlineStyle === "solid"
      && parseFloat(cartao.outlineWidth) >= 3 && cartao.outlineColor !== "rgba(0, 0, 0, 0)";
  }), "a seleção pelas setas precisa manter um contorno de foco no cartão");
  await recarregar("Escuro", "escuro");
  await capturar("escuro");

  await opcao("Igual ao sistema").check();
  await conferirTema("Igual ao sistema", "claro");
  await recarregar("Igual ao sistema", "claro");
  await capturar("sistema");
  await p.emulateMedia({ colorScheme: "dark" });
  await p.waitForFunction(() => document.documentElement.dataset.tema === "escuro");
  await conferirTema("Igual ao sistema", "escuro");
  await p.emulateMedia({ colorScheme: "light", contrast: "more" });
  await p.waitForFunction(() => document.documentElement.dataset.tema === "claro");
  await painel.getByText("Ligado no sistema", { exact: true }).waitFor();
  await conferirTema("Igual ao sistema", "claro");
  assert.deepEqual(gravados, ["claro", "escuro", "sistema"]);
  await p.emulateMedia({ colorScheme: "light", contrast: "no-preference" });
  await painel.getByText("Desligado no sistema", { exact: true }).waitFor();
  await p.locator("#aparencia-ajustes").click();
  assert.equal(await p.evaluate(() => window.acessibilidade), 1);
  const efeitos = painel.getByRole("switch");
  assert.equal(await efeitos.count(), 5);
  await efeitos.last().scrollIntoViewIfNeeded();
  assert.ok(await efeitos.last().evaluate(no => {
    const r = no.getBoundingClientRect();
    const painel = no.closest(".server-painel").getBoundingClientRect();
    return r.top >= painel.top && r.bottom <= painel.bottom + 1;
  }), "o último efeito precisa continuar acessível na janela baixa");

  recusar = true;
  await opcao("Escuro").check();
  await conferirTema("Escuro", "escuro");
  const aviso = painel.getByRole("status").filter({ hasText: "Não foi possível guardar" });
  await aviso.waitFor();
  assert.equal(gravados.at(-1), "sistema");
  recusar = false;
  await opcao("Claro").check();
  await aviso.waitFor({ state: "hidden" });
  await recarregar("Claro", "claro");

  // Uma falha da janela não deve confirmar uma gravação que não ocorreu.
  await p.evaluate(() => { window.falharJanela = true; });
  await opcao("Escuro").check();
  await painel.getByRole("status").filter({ hasText: "A janela não acompanhou" }).waitFor();
  assert.equal(gravados.at(-1), "claro");
  await p.evaluate(() => { window.falharJanela = false; });

  // Trocar de novo antes da resposta não pode inverter a ordem no disco.
  let liberar;
  bloqueio = new Promise(ok => { liberar = ok; });
  await opcao("Igual ao sistema").check();
  await opcao("Escuro").check();
  await conferirTema("Escuro", "escuro");
  assert.equal(gravados.at(-1), "claro");
  liberar();
  await recarregar("Escuro", "escuro");
  assert.deepEqual(gravados.slice(-2), ["sistema", "escuro"]);
  await conferirComServidor(p, opcao, conferirTema);
  assert.deepEqual(erros, []);
}

// As preferências continuam pessoais mesmo com uma paleta de MOD na sessão.
async function conferirComServidor(p, opcao, conferirTema) {
  const paleta = {
    fundo: "#f2ece0", painel: "#e6dfd0", texto: "#12100e",
    apagado: "#5a5148", acento: "#8a4a00", borda: "#b8ad9c",
  };
  await p.locator("#server-fechar").click();
  await p.evaluate(r => {
    window.cena.snapshot = r;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
  }, retrato({
    server: "Observatório de teste",
    tema_do_servidor: { mod_id: "seele/estilo", valores: JSON.stringify(paleta) },
  }));
  await p.locator("#trilha-configuracoes").click();
  await p.locator("#secao-aparencia").click();
  const fundo = () => p.evaluate(() => getComputedStyle($("tela-sessao")).getPropertyValue("--seele-ramal-fundo").trim());
  for (const [nome, cor] of [["Claro", "claro"], ["Escuro", "escuro"]]) {
    await opcao(nome).check();
    await conferirTema(nome, cor);
    assert.equal(await fundo(), paleta.fundo, "a escolha pessoal substituiu a cor do servidor");
  }
  await p.locator("#server-fechar").click();
  await p.evaluate(() => {
    window.cena.snapshot.tema_do_servidor = null;
    desenhar(window.cena.snapshot);
  });
  assert.equal(await fundo(), await p.evaluate(() =>
    getComputedStyle($("tela-sessao")).getPropertyValue("--seele-ramal-escuro-fundo").trim()));
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["webkit", "chromium"]) {
      const browser = await motores[motor]().launch({ headless: true });
      try {
        for (const [width, height] of [[1440, 900], [720, 480]]) {
          const p = await browser.newPage({ viewport: { width, height }, colorScheme: "light" });
          await conferir(p, "http://127.0.0.1:" + servidor.address().port, motor, width);
          await p.close();
          console.log(motor, width + "×" + height, "padrão escuro, três opções, recarga, teclado, contraste, falhas de janela e disco, trocas rápidas e MOD OK");
        }
      } finally { await browser.close(); }
    }
  } finally { servidor.close(); }
})().catch(erro => { console.error(erro); process.exitCode = 1; });
