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
    // Só quem escolheu seguir o sistema acompanha a troca da janela.
    await pagina.locator("#trilha-configuracoes").click();
    await pagina.locator("#secao-aparencia").click();
    await pagina.getByRole("radio", { name: "Igual ao sistema" }).check();
    await pagina.locator("#server-fechar").click();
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
        lista: document.querySelector("#lista-mensagens").clientWidth,
        abaixo: corpo.top >= Math.max(avatar.bottom, autor.bottom) && corpo.left === avatar.left,
        ultimaColuna: caixa(".mensagem-acoes", fala).left - corpo.right,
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
    if (largura > 900) assert.equal(grade.canal, 35);
    assert.equal(grade.titulo, altura <= 800 ? 40 : 53);
    assert.ok(grade.hora >= 53, "a hora precisa comportar também AM e PM");
    assert.deepEqual(grade.avatar, [32, 32]);
    // A coluna fixa torna a lista mais estreita. Até 580 px de lista a
    // fala passa para baixo do autor, alinhada ao retrato (seção 9 de ramal.css).
    // Com os canais de 216 px (2.0.7, o cartão da chamada com cinco controles
    // de 40 px) a lista chega a 580 px na janela de 960, e não mais na de 920.
    // Desde a 2.0.9 a coluna cresce com a janela (`divisorias-do-ramal.cjs`).
    assert.equal(grade.coluna, largura >= 1280 && altura >= 760 ? 240 : 216);
    if (largura <= 960) {
      assert.ok(grade.lista <= 580 && grade.autor >= 108 && grade.abaixo, JSON.stringify(grade));
      assert.deepEqual(grade.intervalos.slice(0, 2), [8, 8]);
      assert.ok(grade.ultimaColuna >= 8, "as ações cobrem o texto na janela estreita");
    } else {
      assert.ok(grade.lista > 580);
      assert.equal(grade.autor, 108);
      assert.deepEqual(grade.intervalos, [8, 8, 8]);
    }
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
    assert.ok(await pagina.locator("#botao-buscar").evaluate(no => no === document.activeElement));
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

// O topo da janela do Mac usa 32 px. Ao sair da tela cheia, já não
// cabem todas as falas, mesmo sem chegar uma mensagem nova.
async function conferirRolagem(navegador, servidor) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura: 1440, altura: 868 });
  try {
    const lista = pagina.locator("#lista-mensagens");
    const medir = () => lista.evaluate(async no => {
      // Aguarda tanto o evento de rolagem como a nova medida da lista.
      for (let i = 0; i < 3; i++) await new Promise(ok => requestAnimationFrame(ok));
      return { topo: no.scrollTop, limite: no.scrollHeight - no.clientHeight };
    });
    const redimensionar = async (width, height) => {
      await pagina.setViewportSize({ width, height });
      return medir();
    };
    const preencher = async quantidade => {
      await pagina.evaluate(async n => {
        const primeira = mesa.mensagens[0];
        mesa.mensagens = Array.from({ length: n }, (_, i) => ({
          ...primeira, id: i + 1, body: "Linha " + (i + 1),
        }));
        await sincronizarMensagens(n);
      }, quantidade);
      await lista.evaluate(no => { no.scrollTop = no.scrollHeight; });
      return medir();
    };
    const exigirFim = ({ topo, limite }) => {
      assert.ok(limite > 0, "o controle precisa de um histórico que role");
      assert.ok(Math.abs(limite - topo) <= 1, "a última mensagem ficou " + (limite - topo) + " px abaixo da janela");
    };

    // Com retratos uniformes de 32 px, 18 falas só cabem na janela maior.
    exigirFim(await preencher(18));
    assert.equal((await redimensionar(1590, 1050)).limite, 0);
    exigirFim(await redimensionar(1440, 868));
    exigirFim(await redimensionar(720, 448));
    exigirFim(await redimensionar(1440, 868));

    exigirFim(await preencher(52));
    exigirFim(await redimensionar(1590, 1050));
    exigirFim(await redimensionar(1440, 868));
    const campo = pagina.locator("#campo-mensagem");
    await campo.fill("uma\nduas\ntrês");
    exigirFim(await medir());

    // Uma edição que termina na mesma altura não dispara ResizeObserver.
    // A lista não deve subir para a medida de uma linha entre duas teclas.
    const digitarNoFim = async teclas => {
      for (const tecla of teclas) {
        await campo.press(tecla);
        exigirFim(await medir());
      }
    };
    await digitarNoFim(["a", "Backspace", "Shift+Enter", "b"]);
    await campo.fill("");
    exigirFim(await redimensionar(720, 448));
    const alturaInicial = await campo.evaluate(no => no.clientHeight);
    await digitarNoFim(["a", "Shift+Enter", "b", "Shift+Enter", "c"]);
    assert.ok(await campo.evaluate(no => no.clientHeight) > alturaInicial);
    await campo.fill("Levo a lanterna e o mapa para o grupo. ".repeat(7));
    exigirFim(await medir());
    await digitarNoFim(["a", "Backspace"]);

    // Mesmo bem perto do fim, quem recuou um pouco para ler escolheu a posição.
    const escolha = (await medir()).limite - 32;
    await lista.evaluate((no, topo) => { no.scrollTop = topo; }, escolha);
    assert.equal((await medir()).topo, escolha);
    await campo.press("d");
    assert.equal((await medir()).topo, escolha);
    await lista.evaluate(no => { no.scrollTop = no.scrollHeight; });
    exigirFim(await medir());
    await campo.fill("uma\nduas\ntrês");
    exigirFim(await redimensionar(1440, 868));

    // Quem subiu para ler continua na mesma altura, inclusive ao voltar
    // de uma vista que escondeu a conversa.
    await lista.evaluate(no => { no.scrollTop = 230; });
    assert.equal((await medir()).topo, 230);
    await campo.fill("");
    assert.equal((await medir()).topo, 230);
    const sessao = pagina.locator("#tela-sessao");
    await sessao.evaluate(no => { no.hidden = true; });
    assert.equal((await medir()).limite, 0);
    await sessao.evaluate(no => { no.hidden = false; });
    assert.equal((await redimensionar(1440, 720)).topo, 230);
    assert.equal((await redimensionar(1440, 890)).topo, 230);
    await lista.evaluate(no => { no.scrollTop = no.scrollHeight; });
    exigirFim(await medir());
    exigirFim(await redimensionar(1440, 720));

    // O resultado pode chegar antes de a barra aberta reduzir a área de leitura.
    exigirFim(await redimensionar(720, 448));
    await pagina.evaluate(async () => {
      await alternarBusca(true);
      const termo = "Linha 17";
      document.getElementById("campo-busca").value = termo;
      const atual = { message: 16, start: 0, end: termo.length };
      desenharBusca({ casamentos: [atual], atual, ordinal: 0, posicao: 1, total: 1 });
    });
    const realce = lista.locator("mark.realce-atual");
    const conferirRealce = async () => {
      await medir();
      assert.equal(await realce.innerText(), "Linha 17");
      assert.ok(await realce.evaluate(el => {
        const r = el.getBoundingClientRect();
        const caixa = el.closest("#lista-mensagens").getBoundingClientRect();
        return r.top >= caixa.top - 1 && r.bottom <= caixa.bottom + 1;
      }), "o resultado selecionado da busca ficou fora do histórico visível");
    };
    await conferirRealce();
    await redimensionar(720, 900);
    await conferirRealce();
    await redimensionar(720, 448);
    await conferirRealce();
    // Ler outras mensagens após a busca é uma escolha. Não retornar à ocorrência.
    await lista.evaluate(no => { no.scrollTop = 110; });
    assert.equal((await medir()).topo, 110);
    assert.equal((await redimensionar(720, 520)).topo, 110);
    await pagina.locator("#busca-fechar").click();
    assert.equal((await medir()).topo, 110);

    // Ao fechar a busca, o ponteiro pode ficar sobre uma mensagem longa.
    // Revelar a barra, inclusive pelo teclado, não deve fazê-la crescer.
    await campo.fill("");
    await pagina.mouse.move(2, 2);
    await redimensionar(720, 480);
    await pagina.evaluate(async () => {
      mesa.mensagens.at(-1).body = "Levo a extensão e o carregador extra. ".repeat(24);
      await sincronizarMensagens(77);
    });
    await lista.evaluate(no => { no.scrollTop = no.scrollHeight; });
    const leitura = await medir();
    exigirFim(leitura);
    const caixa = await lista.boundingBox();
    const ultima = lista.locator("li.mensagem").last();
    assert.ok((await ultima.boundingBox()).height > caixa.height);
    const responder = ultima.locator("button[data-responder]");
    const exigirAcoes = async () => {
      assert.deepEqual(await medir(), leitura);
      const corpo = await ultima.locator(".corpo").boundingBox();
      const acoes = await ultima.locator(".mensagem-acoes").boundingBox();
      assert.ok(corpo.x + corpo.width + 8 <= acoes.x, "a barra sobrepõe a mensagem ao rolar");
      const botao = await responder.boundingBox();
      assert.ok(botao.y >= caixa.y && botao.y + botao.height <= caixa.y + caixa.height);
      assert.ok(await responder.evaluate(el => getComputedStyle(el).opacity === "1" &&
        el.title && el.title === el.getAttribute("aria-label") && el.querySelector(".glifo").clientWidth > 0));
    };
    await pagina.mouse.move(caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
    await exigirAcoes();
    await pagina.mouse.move(2, 2);
    await responder.focus();
    await exigirAcoes();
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
        await conferirRolagem(navegador, servidor);
        console.log(motor, "· tela cheia, rascunho, busca, ações e posição de leitura OK");
        for (const [largura, altura, tema] of [[1280, 720, "claro"], [1440, 900, "escuro"], [961, 768, "claro"], [960, 768, "escuro"], [720, 480, "escuro"]]) {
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
