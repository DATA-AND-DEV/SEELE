// Ramal v5, desktop. A mesa já cobre o envio e a edição. Aqui medimos a
// disposição da conversa e os rótulos que se veem antes e durante a edição.
// PLAYWRIGHT=<pasta do playwright> node apps/seele-app/bancada/canais-de-texto-ramal.cjs
"use strict";

const assert = require("node:assert/strict");
const { servir } = require("./telas.cjs");
const { abrir } = require("./mesa-de-texto.cjs");
const motores = require("./playwright.cjs");

async function conferir(navegador, servidor, largura, altura, tema) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura, altura });
  try {
    await pagina.emulateMedia({ colorScheme: tema === "claro" ? "light" : "dark" });
    await pagina.waitForFunction(t => document.documentElement.dataset.tema === t, tema);
    const grade = await pagina.evaluate(async () => {
      await document.fonts.ready;
      const caixa = (s, base = document) => base.querySelector(s).getBoundingClientRect();
      const fala = document.querySelector('#lista-mensagens [data-mensagem-id="2"]');
      const hora = caixa(".mensagem-hora", fala);
      const avatar = caixa(".mensagem-avatar", fala);
      const autor = caixa(".mensagem-autor", fala);
      const corpo = caixa(".corpo", fala);
      const mencao = document.querySelector(".mensagem-chamou");
      const horaDaMencao = document.createRange();
      horaDaMencao.selectNodeContents(mencao.querySelector(".mensagem-hora"));
      return {
        coluna: caixa(".painel-canais").width,
        canal: caixa("#lista-linhas .linha.aberto").height,
        titulo: caixa("#vista-conversa > .linha-barra").height,
        hora: hora.width,
        avatar: [avatar.width, avatar.height],
        autor: autor.width,
        intervalos: [avatar.left - hora.right, autor.left - avatar.right, corpo.left - autor.right],
        recuo: horaDaMencao.getBoundingClientRect().left - mencao.getBoundingClientRect().left,
        campo: caixa("#form-mensagem").height,
        filete: getComputedStyle(document.querySelector("#form-mensagem")).borderBottomWidth,
      };
    });
    if (largura > 900) {
      assert.equal(grade.coluna, 176);
      assert.equal(grade.canal, 35);
    }
    assert.equal(grade.titulo, altura <= 800 ? 40 : 53);
    assert.ok(grade.hora >= 53, "a hora precisa comportar também AM e PM");
    assert.deepEqual(grade.avatar, [32, 32]);
    assert.equal(grade.autor, 108);
    assert.deepEqual(grade.intervalos, [8, 8, 8]);
    assert.ok(grade.recuo >= 7, "a marca de menção invade a hora");
    assert.equal(grade.campo, 40);
    assert.equal(grade.filete, "2px");

    const enviar = pagina.locator("#botao-enviar");
    const campo = pagina.locator("#campo-mensagem");
    assert.equal((await enviar.innerText()).trim(), "Enviar");
    await pagina.locator('[data-mensagem-id="2"] button[data-editar]').click();
    assert.equal((await enviar.innerText()).trim(), "Salvar");
    await pagina.locator("#compor-modo-cancelar").click();
    assert.equal((await enviar.innerText()).trim(), "Enviar");
    await campo.fill("antes\nagora\ndepois");
    await pagina.waitForFunction(() => document.querySelector("#form-mensagem").offsetHeight > 40);
    await pagina.locator("#botao-buscar").click();
    const busca = pagina.locator("#campo-busca");
    const rotulos = await busca.evaluate(el => el.getAttribute("aria-labelledby").split(" ").map(id =>
      document.getElementById(id).textContent.trim()));
    assert.deepEqual(rotulos, ["Buscar", "geral"]);
    await pagina.locator("#busca-fechar").click();
    assert.equal(await campo.inputValue(), "antes\nagora\ndepois");
    await campo.fill("");
    await pagina.evaluate(async () => {
      mesa.mensagens = [];
      await sincronizarMensagens(101);
    });
    const vazio = pagina.locator("#lista-mensagens .mensagens-vazio");
    await vazio.waitFor({ state: "visible" });
    assert.match(await vazio.innerText(), /todo mundo do servidor/);
    assert.equal(await vazio.evaluate(no => getComputedStyle(no).backgroundImage), "none");
    assert.deepEqual(erros, []);
  } finally {
    await contexto.close();
  }
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["chromium", "webkit"]) {
      const navegador = await motores[motor]().launch({ headless: true });
      try {
        for (const [largura, altura, tema] of [[1280, 720, "claro"], [1440, 900, "escuro"], [720, 480, "escuro"]]) {
          await conferir(navegador, servidor, largura, altura, tema);
          console.log(motor, largura, altura, tema, "· grade, menção, edição, busca e canal vazio OK");
        }
      } finally {
        await navegador.close();
      }
    }
  } finally {
    servidor.close();
  }
})().catch(erro => { console.error(erro); process.exitCode = 1; });
