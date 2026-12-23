// A conversa permanece no lugar ao entrar na voz. Arrastar é uma escolha da
// pessoa e vale também depois de fechar a janela, sem depender do servidor.
// PLAYWRIGHT=<caminho> node apps/seele-app/bancada/divisorias-do-ramal.cjs
"use strict";

const assert = require("node:assert/strict");
const { abrir } = require("./mesa-de-texto.cjs");
const { servir } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

const divisoria = (pagina, nome) => pagina.locator('[role="separator"][data-divisoria="' + nome + '"]');
const assentar = (pagina) => pagina.evaluate(() =>
  new Promise(ok => requestAnimationFrame(() => requestAnimationFrame(() => ok()))));

async function medir(pagina) {
  await assentar(pagina);
  return pagina.evaluate(() => {
    const caixa = (alvo) => {
      const { left, top, width, height } = document.querySelector(alvo).getBoundingClientRect();
      return [left, top, width, height].map(Math.round);
    };
    return {
      lateral: caixa(".ramal-coluna"), canais: caixa(".painel-canais"),
      salas: caixa(".ramal-voz"), chamada: caixa(".ramal-sala"),
      conversa: caixa(".painel-linha"), historico: caixa("#lista-mensagens"), campo: caixa("#campo-mensagem"),
    };
  });
}

async function arrastar(pagina, nome, distancia, cancelar = false) {
  const onde = await divisoria(pagina, nome).boundingBox();
  const x = onde.x + onde.width / 2, y = onde.y + onde.height / 2;
  const vertical = nome !== "voz";
  await pagina.mouse.move(x, y);
  await pagina.mouse.down();
  await pagina.mouse.move(x + (vertical ? distancia : 0), y + (vertical ? 0 : distancia), { steps: 5 });
  if (cancelar) await pagina.keyboard.press("Escape");
  await pagina.mouse.up();
}

async function fotos(pagina) {
  // A foto do perfil padrão só chega depois da primeira leitura da conversa.
  // A última fala é uma continuação e o retrato da outra pessoa vem da sessão.
  const [minha, outra] = await pagina.evaluate(async () => {
    mesa.mensagens[5].at_seconds = mesa.mensagens[4].at_seconds + 1;
    await sincronizarMensagens(++mesa.retrato.messages_revision);
    const tela = document.createElement("canvas");
    const pincel = tela.getContext("2d");
    const foto = cor => {
      pincel.fillStyle = cor;
      pincel.fillRect(0, 0, 100, 100);
      return tela.toDataURL();
    };
    const minha = foto("green"), outra = foto("blue");
    retratos.set(2, outra);
    redesenharAvatares();
    estadoDoPadrao.atual = { foto: { url: minha } };
    pintarImagemDaEntrada($("boot-perfil-inicial"), "boot-perfil-foto", minha);
    return [minha, outra];
  });
  await assentar(pagina);
  const avatar = ".mensagem .mensagem-avatar";
  assert.equal(await pagina.locator(".mensagem-segue .mensagem-avatar").count(), 1);
  const imagens = await pagina.locator(avatar).evaluateAll(nos => nos.map(no => ({
    pessoa: no.dataset.pessoaDoAvatar, fundo: getComputedStyle(no).backgroundImage,
    tamanho: getComputedStyle(no).backgroundSize, largura: no.offsetWidth,
  })));
  assert.equal(imagens.length, 6);
  for (const im of imagens) {
    assert.equal(im.largura, 32, "uma continuação tem o mesmo avatar da primeira fala");
    if (im.pessoa === "3") assert.equal(im.fundo, "none");
    else {
      assert.ok(im.fundo.includes(im.pessoa === "1" ? minha : outra), "foto de " + im.pessoa);
      assert.equal(im.tamanho, "cover");
    }
  }
  // Uma exceção sem foto neste servidor não deve expor a imagem do perfil padrão.
  const quem = pagina.locator(".mensagem.propria .mensagem-avatar").first();
  await pagina.evaluate(() => {
    perfisOficiais.disponivel = true;
    perfisOficiais.me = 1;
    perfisOficiais.porPessoa.set("1", { pessoa: 1, foto: null });
    estadoDoPadrao.seguimento = { servidor: "a", chave: String(vistaDaJanela.sessao) + ":1", segue: false };
    redesenharAvatares();
  });
  assert.equal(await quem.evaluate(no => getComputedStyle(no).backgroundImage), "none");
  assert.ok(await quem.textContent());
  await pagina.evaluate(url => {
    perfisOficiais.porPessoa.set("1", { pessoa: 1, foto: { hash: "foto-local" } });
    imagensDosPerfis.set("foto-local", { estado: "pronta", url });
    redesenharAvatares();
  }, outra);
  assert.ok(await quem.evaluate((no, url) => getComputedStyle(no).backgroundImage.includes(url), outra));
}

async function ocupar(pagina, sala = 0) {
  // Entregar a resposta ao clicar. Assim nem uma atualização periódica
  // anterior ao clique pode colocar a pessoa na sala por conta própria.
  const antes = await pagina.evaluate(sala => {
    document.addEventListener("click", () => {
      for (const s of mesa.retrato.voice_rooms) {
        s.occupied_by_us = s.id === sala;
        s.people = mesa.retrato.presentes.slice(s.occupied_by_us ? 0 : 1, 2);
      }
    }, { capture: true, once: true });
    return mesa.chamadas.length;
  }, sala);
  await pagina.locator(sala ? '#lista-voice_rooms button[data-voice_room="' + sala + '"]' : "#operador-sair").click();
  await pagina.waitForFunction(sala => {
    const tela = $("tela-sessao").dataset;
    const esperada = tela.ramalChamadaAoLado === "sim" ? "aberta" : "recolhida";
    return tela.ramalSala === (sala ? esperada : "fora")
      && (desenhado.voice_rooms.find(s => s.occupied_by_us)?.id ?? 0) === sala;
  }, sala);
  const comandos = await pagina.evaluate(antes => mesa.chamadas.slice(antes)
    .filter(c => ["enter_voice_room", "leave_voice_room"].includes(c.cmd))
    .map(c => [c.cmd, c.args?.voiceRoom ?? 0]), antes);
  assert.deepEqual(comandos, [[sala ? "enter_voice_room" : "leave_voice_room", sala]]);
}

async function leitura(pagina) {
  await ocupar(pagina);
  await pagina.evaluate(async () => {
    const sala = mesa.retrato.voice_rooms[0];
    mesa.retrato.voice_rooms.push({ ...sala, id: 2, name: "Estúdio", occupied_by_us: false, people: [] });
    const texto = mesa.mensagens[0];
    for (let i = 0; i < 30; i++) {
      mesa.mensagens.push({ ...texto, id: 100 + i, at_seconds: texto.at_seconds + 1200 + 200 * i });
    }
    mesa.retrato.messages_revision++;
    await atualizar();
    await sincronizarMensagens(mesa.retrato.messages_revision);
  });
  await assentar(pagina);
  const lista = pagina.locator("#lista-mensagens");
  await lista.evaluate(no => { no.scrollTop = 220; });
  await assentar(pagina);
  const antes = await medir(pagina);
  for (const sala of [1, 2, 0]) {
    await ocupar(pagina, sala);
    assert.deepEqual(await medir(pagina), antes);
    assert.equal(await lista.evaluate(no => no.scrollTop), 220, "a voz deslocou a leitura");
  }
  await lista.evaluate(no => { no.scrollTop = no.scrollHeight; });
  await assentar(pagina);
  await arrastar(pagina, "voz", 38);
  await assentar(pagina);
  assert.ok(await lista.evaluate(no => no.scrollHeight - no.clientHeight - no.scrollTop <= 1));
}

async function ensaiar(navegador, servidor) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura: 1440, altura: 900 });
  try {
    await fotos(pagina);
    await ocupar(pagina);
    const normal = await medir(pagina);
    await pagina.locator("#campo-mensagem").fill("Rascunho");
    await ocupar(pagina, 1);
    assert.deepEqual(await medir(pagina), normal, "a chamada deslocou o chat");
    await arrastar(pagina, "voz", 52);
    await arrastar(pagina, "lateral", 24);
    await arrastar(pagina, "chamada", -32);
    await arrastar(pagina, "canais", 41);
    const escolhido = await medir(pagina);
    assert.equal(escolhido.salas[3], normal.salas[3] + 52);
    assert.equal(escolhido.lateral[2], normal.lateral[2] + 24);
    assert.equal(escolhido.chamada[2], normal.chamada[2] + 32);
    assert.equal(escolhido.canais[2], normal.canais[2] + 41);
    assert.equal(escolhido.conversa[2], normal.conversa[2] - 65);
    await pagina.locator(".ramal-sala-recolher").click();
    assert.deepEqual(await medir(pagina), escolhido);
    await ocupar(pagina);
    assert.deepEqual(await medir(pagina), escolhido);
    assert.equal(await pagina.locator("#campo-mensagem").inputValue(), "Rascunho");
    await arrastar(pagina, "voz", -48, true);
    assert.deepEqual(await medir(pagina), escolhido, "Esc durante o arraste");
    await pagina.setViewportSize({ width: 720, height: 480 });
    const pequena = await medir(pagina);
    assert.ok(pequena.historico[2] >= 300 && pequena.historico[3] >= 140);
    await ocupar(pagina, 1);
    assert.deepEqual(await medir(pagina), pequena);
    await pagina.locator("#lista-voice_rooms button[data-dentro=sim]").first().click();
    await pagina.waitForSelector("#vista-chamada");
    await pagina.locator("#lista-linhas button[data-linha].aberto").click();
    assert.deepEqual(await medir(pagina), pequena);
    await pagina.setViewportSize({ width: 1440, height: 900 });
    assert.deepEqual(await medir(pagina), escolhido, "a janela pequena apagou a preferência");
    await pagina.reload();
    await pagina.waitForFunction(() => window.mesa && document.querySelector(".ramal-divisoria"));
    await pagina.evaluate(async () => {
      for (const tela of document.querySelectorAll("section.tela")) tela.hidden = tela.id !== "tela-sessao";
      linhaAberta = 1;
      await atualizar();
    });
    await pagina.waitForSelector("#lista-mensagens .mensagem-avatar");
    assert.deepEqual(await medir(pagina), escolhido, "nova carga da janela");
    const canais = divisoria(pagina, "canais");
    await canais.press("Shift+ArrowLeft");
    assert.equal((await medir(pagina)).canais[2], escolhido.canais[2] - 1);
    await canais.press("Home");
    await pagina.evaluate(async () => {
      mesa.retrato.channels[1].name = "Um canal de texto com nome bem comprido";
      await atualizar();
    });
    assert.ok(await pagina.locator(".canais-rolagem").evaluate(el => el.scrollWidth <= el.clientWidth + 1));
    await canais.press("Enter");
    for (const nome of ["lateral", "voz", "chamada"]) await divisoria(pagina, nome).dblclick();
    assert.deepEqual(await medir(pagina), normal, "restaurar medidas");
    await leitura(pagina);
    assert.deepEqual(erros, []);
  } finally {
    await contexto.close();
  }
}

/**
 * **A coluna dos canais guardada abaixo do mínimo** (2.0.7): a coluna passou de
 * 176 para 216 px, com mínimo de 216 (o cartão da chamada leva os cinco
 * controles de 40 px numa fileira), e desde a 2.0.9 o mínimo cresce com a
 * janela: nesta, de 1440 × 900, é 240. Quem guardou 160 ou 176 px em
 * `seele.ramal.divisorias.v1` abre com 240, sem nada passando da janela, e o
 * cartão com os cinco controles inteiros.
 */
async function aMedidaAntiga(navegador, servidor, guardada) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura: 1440, altura: 900 });
  try {
    await pagina.evaluate((canais) => localStorage.setItem("seele.ramal.divisorias.v1", JSON.stringify({ canais })), guardada);
    await pagina.reload();
    await pagina.waitForFunction(() => window.mesa && document.querySelector(".ramal-divisoria"));
    await pagina.evaluate(async () => {
      for (const tela of document.querySelectorAll("section.tela")) tela.hidden = tela.id !== "tela-sessao";
      linhaAberta = 1;
      await atualizar();
    });
    await pagina.waitForSelector("#lista-mensagens .mensagem-avatar");
    // Na sala 1, como em `ocupar` (depois da nova carga a mesa não anota os
    // comandos de novo; aqui só importa a pessoa estar na voz).
    await pagina.evaluate(() => document.addEventListener("click", () => {
      for (const s of mesa.retrato.voice_rooms) {
        s.occupied_by_us = s.id === 1;
        s.people = mesa.retrato.presentes.slice(s.occupied_by_us ? 0 : 1, 2);
      }
    }, { capture: true, once: true }));
    await pagina.locator('#lista-voice_rooms button[data-voice_room="1"]').click();
    await pagina.waitForFunction(() => (desenhado.voice_rooms.find((s) => s.occupied_by_us)?.id ?? 0) === 1);
    if (await pagina.locator(".ramal-sala-recolher").isVisible()) await pagina.locator(".ramal-sala-recolher").click();
    await pagina.locator("#painel-chamada:not([hidden])").waitFor();
    await assentar(pagina);
    const m = await pagina.evaluate(() => {
      const d = document.querySelector('[data-divisoria="canais"]');
      const botoes = [...document.querySelectorAll("#painel-chamada-controles > button")].filter((no) => no.checkVisibility())
        .sort((x, y) => x.getBoundingClientRect().left - y.getBoundingClientRect().left)
        .map((no) => { const r = no.getBoundingClientRect(); return [no.id, Math.round(r.width), Math.round(r.height), Math.round(r.top)]; });
      const paineis = document.querySelector(".paineis");
      return {
        coluna: Math.round(document.querySelector(".painel-canais").getBoundingClientRect().width),
        divisoria: [Number(d.getAttribute("aria-valuemin")), Number(d.getAttribute("aria-valuenow"))],
        botoes,
        estouro: document.documentElement.scrollWidth > innerWidth || paineis.scrollWidth > paineis.clientWidth + 1,
        campo: document.getElementById("campo-mensagem").checkVisibility(),
      };
    });
    const onde = `guardada ${guardada}: ${JSON.stringify(m)}`;
    assert.equal(m.coluna, 240, onde);
    assert.deepEqual(m.divisoria, [240, 240], onde);
    assert.equal(m.botoes.length, 5, onde);
    assert.ok(m.botoes.every(([, w, h, topo]) => w >= 40 && h >= 40 && topo === m.botoes[0][3]), onde);
    assert.match(m.botoes.at(-1)[0], /sair$/, onde);
    assert.equal(m.estouro, false, onde);
    assert.equal(m.campo, true, onde);
    assert.deepEqual(erros, []);
  } finally {
    await contexto.close();
  }
}

/** O cartão da chamada e a coluna dos canais, como estão na tela agora. */
async function oCartao(pagina) {
  await assentar(pagina);
  return pagina.evaluate(async () => {
    const caixa = (no) => no.getBoundingClientRect();
    const cartao = caixa(document.querySelector("#painel-chamada")), coluna = caixa(document.querySelector(".painel-canais"));
    const botoes = [...document.querySelectorAll("#painel-chamada-controles > button")].filter((no) => no.checkVisibility()).map(caixa);
    // A lista rolada até o fim: o último canal inteiro acima do cartão, e o
    // meio dele recebendo o clique.
    const ultimo = [...document.querySelectorAll("#lista-linhas button[data-linha]")].at(-1);
    ultimo.scrollIntoView({ block: "end" });
    await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    const u = caixa(ultimo), alvo = document.elementFromPoint(u.left + u.width / 2, u.top + u.height / 2);
    const d = document.querySelector('[data-divisoria="canais"]');
    return {
      coluna: Math.round(coluna.width), minimo: Number(d.getAttribute("aria-valuemin")),
      botoes: botoes.map((b) => [Math.round(b.width), Math.round(b.height)]),
      umaFileira: new Set(botoes.map((b) => Math.round(b.top))).size === 1,
      dentro: cartao.left >= coluna.left && cartao.right <= coluna.right + 0.5
        && botoes.every((b) => b.left >= cartao.left && b.right <= cartao.right && b.bottom <= cartao.bottom),
      canalLivre: u.bottom <= cartao.top + 0.5 && ultimo.contains(alvo),
      estouro: document.documentElement.scrollWidth > innerWidth,
    };
  });
}

/**
 * **O cartão da chamada cresce com a janela** (2.0.9): a coluna mínima e os
 * botões em três tamanhos, trocados ao redimensionar, dos dois lados de cada
 * limite e nos dois sentidos. A lista de canais, com sessenta, nunca fica
 * debaixo do cartão. A largura que a pessoa arrastou vale enquanto couber no
 * mínimo da janela, e volta inteira com ela. Na casca do celular as medidas do
 * cartão não existem, nem numa tela grande.
 */
async function osDegraus(navegador, servidor) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura: 2560, altura: 1440 });
  const janela = async (width, height) => {
    await pagina.setViewportSize({ width, height });
    return oCartao(pagina);
  };
  const conferir = (m, coluna, minimo, botao, onde) => {
    const dado = `${onde}: ${JSON.stringify(m)}`;
    assert.equal(m.coluna, coluna, dado);
    assert.equal(m.minimo, minimo, dado);
    assert.equal(m.botoes.length, 5, dado);
    assert.ok(m.botoes.every(([w, h]) => w >= botao && w <= botao + 2 && h === botao), dado);
    assert.ok(m.umaFileira && m.dentro && m.canalLivre && !m.estouro, dado);
  };
  const DEGRAUS = [
    [2560, 1440, 288, 52], [1920, 1000, 288, 52], [1920, 999, 240, 44], [1919, 1000, 240, 44], [1440, 900, 240, 44],
    [1280, 760, 240, 44], [1280, 759, 216, 40], [1279, 760, 216, 40], [1024, 768, 216, 40], [720, 480, 216, 40],
  ];
  try {
    // A pessoa já está na sala 1, com a chamada recolhida no cartão.
    await pagina.locator("#painel-chamada:not([hidden])").waitFor();
    await pagina.evaluate(async () => {
      const canal = mesa.retrato.channels[1];
      for (let i = 0; i < 60; i++) mesa.retrato.channels.push({ ...canal, id: 500 + i, name: "canal " + i, open: false });
      await atualizar();
    });
    for (const [w, h, coluna, botao] of [...DEGRAUS, ...DEGRAUS.toReversed()]) {
      conferir(await janela(w, h), coluna, coluna, botao, `${w} × ${h}`);
    }
    // Arrastada para mais larga que todos os mínimos: fica, em toda janela.
    await arrastar(pagina, "canais", 40);
    for (const [w, h, minimo, botao] of DEGRAUS.filter(([w]) => w >= 1279)) {
      conferir(await janela(w, h), 328, minimo, botao, `arrastada a 328, ${w} × ${h}`);
    }
    // Arrastada entre dois mínimos: a janela grande a alarga, e a pequena devolve.
    await janela(1279, 760);
    await arrastar(pagina, "canais", 230 - 328);
    for (const [w, h, coluna, minimo, botao] of [[1279, 760, 230, 216, 40], [1440, 900, 240, 240, 44], [2560, 1440, 288, 288, 52], [1279, 760, 230, 216, 40]]) {
      conferir(await janela(w, h), coluna, minimo, botao, `arrastada a 230, ${w} × ${h}`);
    }
    assert.deepEqual(erros, []);
  } finally {
    await contexto.close();
  }
  for (const [largura, altura] of [[390, 844], [1280, 800], [2560, 1440]]) {
    const celular = await abrir(navegador, servidor, { largura, altura, celular: true });
    try {
      const m = await celular.pagina.evaluate(() => ({
        casca: document.documentElement.dataset.casca, divisorias: document.querySelectorAll(".ramal-divisoria").length,
        medidas: ["largura", "coluna", "botao", "icone"].map((n) => getComputedStyle(document.documentElement).getPropertyValue("--chamada-" + n)),
      }));
      assert.deepEqual(m, { casca: "celular", divisorias: 0, medidas: ["", "", "", ""] }, `celular ${largura} × ${altura}`);
    } finally {
      await celular.contexto.close();
    }
  }
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const [nome, motor] of Object.entries({ chromium, webkit })) {
      const navegador = await motor().launch({ headless: true });
      try {
        await ensaiar(navegador, servidor);
        console.log(nome, "· retratos, entrada e saída da voz, divisórias, teclado e preferências OK");
        await osDegraus(navegador, servidor);
        console.log(nome, "· os três tamanhos do cartão, redimensionando, com a coluna arrastada e no celular OK");
        for (const guardada of [160, 176]) await aMedidaAntiga(navegador, servidor, guardada);
        console.log(nome, "· a coluna dos canais guardada com 160 e 176 px abre com 240 OK");
      } finally {
        await navegador.close();
      }
    }
  } finally {
    servidor.close();
  }
})().catch(erro => { console.error(erro); process.exitCode = 1; });
