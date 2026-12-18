// PLAYWRIGHT=<caminho> node apps/seele-app/bancada/perfis-no-chat.cjs
"use strict";

const assert = require("node:assert/strict");
const { abrir } = require("./mesa-de-texto.cjs");
const { servir } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

async function preparar(pagina) {
  await pagina.evaluate(async () => {
    const imagem = cor => {
      const tela = document.createElement("canvas");
      tela.width = tela.height = 48;
      const pincel = tela.getContext("2d");
      pincel.fillStyle = cor;
      pincel.fillRect(0, 0, 48, 48);
      return tela.toDataURL();
    };
    const foto = imagem("#0067B1"), capa = imagem("#B34D12");
    const eu = { foto: { url: imagem("gold") }, capa: { url: imagem("gray") } };
    estadoDoPadrao.atual = eu;
    const dia = new Date(2026, 8, 5, 10).getTime() / 1000;
    const base = mesa.mensagens[0];
    mesa.mensagens = [
      { ...base, id: 10, at_seconds: dia, body: "O traçado ficou pronto." },
      ...[1, 2].map(n => ({
        ...base, id: 10 + n, at_seconds: dia + n, body: "",
        attachment: { id: n, file_name: "mapa-" + n + ".png", declared_type: "image/png", byte_size: 123456, expired: false },
      })),
      { ...base, id: 13, at_seconds: dia + 3, author: 4, author_nickname: "Lia#Z9Z9" },
      { ...base, id: 14, at_seconds: dia + 4, author: 71, author_nickname: "Tom", body: "Valeu!" },
    ];
    await sincronizarMensagens(++mesa.retrato.messages_revision);
    mesa.retrato.perfis_revision = 5;
    const perfis = [2, 4].map(pessoa => ({
      pessoa, nome_exibido: "Lia", bio: "Bio de " + pessoa, pronomes: "", status: "",
      efeito: "Nenhum", cor: "#8acbd0", foto: null, capa: null, revisao: 1
    }));
    retratos.set(2, foto);
    redesenharAvatares();
    const codigo = id => "DEMO-0000-0000-000" + id;
    const contato = id => ({ codigo: codigo(id), nome: "Lia", bloqueado: id === 3, amigo: true });
    mesa.contatos = [1, 2, 3, 4, 5].map(contato);
    mesa.contatos[3].nome = "Meu computador";
    mesa.pedidos = [];
    const chamar = invoke;
    invoke = async (cmd, args) => {
      if (cmd === "perfis") return perfis;
      if (cmd === "perfil_padrao") return eu;
      if (cmd === "meu_codigo") return codigo(4);
      if (cmd === "amigos") return structuredClone(mesa.contatos);
      if (cmd === "imagens_do_amigo") {
        mesa.pedidos.push(args.codigo);
        if (args.codigo === codigo(5)) throw new Error("Sem rede");
        if (args.codigo === codigo(1)) {
          if (mesa.semFoto) return null;
          if (mesa.segurar) await new Promise(resolver => { mesa.soltar = resolver; });
          return { foto, capa };
        }
        return { foto: null, capa: args.codigo === codigo(2) ? foto : null };
      }
      return chamar(cmd, args);
    };
    $("boot-codigo-valor").value = codigo(4);
    sincronizarPerfis(mesa.retrato);
    await perfisOficiais.lendo;
    await desenharAmigos();
  });
}

async function conversa(pagina) {
  const lista = pagina.locator("#lista-mensagens");
  const foto = lista.locator("button.mensagem-avatar");
  const autor = lista.locator("button.mensagem-autor");
  assert.equal(await foto.count(), 5);
  assert.equal(await autor.count(), 3);
  assert.equal(await lista.locator(".mensagem-segue .mensagem-avatar").count(), 2);
  const medidas = await foto.evaluateAll(nos => nos.map(no => {
    const { width, height } = no.getBoundingClientRect();
    return [width, height, getComputedStyle(no).backgroundImage !== "none"];
  }));
  for (const m of medidas.slice(0, 3)) assert.deepEqual(m, [32, 32, true]);
  assert.deepEqual(medidas[4], [32, 32, false]);
  await pagina.locator("#campo-mensagem").fill("rascunho");
  for (const [alvo, id, tecla] of [[foto.nth(1), 2], [autor.first(), 2], [foto.nth(2), 2, "Enter"], [autor.nth(1), 4, "Space"], [foto.nth(4), 71]]) {
    assert.equal(await alvo.getAttribute("aria-haspopup"), "dialog");
    if (tecla) await alvo.press(tecla);
    else await alvo.click();
    await pagina.waitForSelector("#ficha-pessoa:not([hidden]) .perfil-cartao");
    await pagina.evaluate(() => conferirAFichaAberta(mesa.retrato));
    const cartao = pagina.locator("#ficha-pessoa-corpo .perfil-cartao");
    assert.equal(await cartao.getAttribute("data-pessoa"), String(id));
    if (id !== 71) assert.equal(await cartao.locator(".perfil-cartao-bio").textContent(), "Bio de " + id);
    else assert.equal(await pagina.locator("#ficha-pessoa-titulo").textContent(), "Tom");
    await pagina.keyboard.press("Escape");
    await pagina.waitForSelector("#ficha-pessoa", { state: "hidden" });
    assert.ok(await alvo.evaluate(no => no === document.activeElement), "o foco volta ao botão certo");
  }
  assert.equal(await pagina.locator("#campo-mensagem").inputValue(), "rascunho");
  assert.ok(!await pagina.evaluate(() => mesa.chamadas.some(c => c.cmd === "set_talking" && c.args?.talking)));
}

async function amigos(pagina) {
  const abrirLista = pagina.locator(".ramal-trilha-amigos");
  const linhas = pagina.locator("#ramal-agenda .amigo-cartao");
  assert.deepEqual(await pagina.evaluate(() => mesa.pedidos), [], "não baixa com o modal fechado");
  await pagina.evaluate(() => { $("boot-codigo-valor").value = ""; });
  await abrirLista.click();
  await pagina.waitForSelector("#ramal-agenda .amigo-foto");
  assert.equal(await linhas.count(), 5);
  assert.deepEqual(await linhas.evaluateAll(lista => lista.map(no => [
    Boolean(no.querySelector(".amigo-foto")), Boolean(no.querySelector(".amigo-capa")),
    no.scrollWidth <= no.clientWidth + 1, no.querySelector(".amigo-ligar").disabled
  ])), [
    [true, true, true, false], [false, true, true, false], [false, false, true, true],
    [true, true, true, false], [false, false, true, false],
  ]);
  assert.deepEqual(await pagina.evaluate(() => mesa.pedidos.map(c => c.slice(-1)).sort()), ["1", "2", "5"]);
  assert.ok(await linhas.nth(0).locator(".amigo-foto").evaluate(no => no.complete && no.naturalWidth > 0));
  await pagina.evaluate(() => {
    mesa.semFoto = true;
    const nome = document.querySelector("#ramal-agenda .amigo-nome");
    nome.value = "Apelido em edição";
    fotosDosAmigosAoEvento({ payload: { evento: { PerfisChanged: { marca: 6 } } } });
  });
  await linhas.first().locator(".amigo-foto").waitFor({ state: "detached" });
  assert.equal(await linhas.first().locator(".amigo-nome").inputValue(), "Apelido em edição");
  assert.equal(await linhas.first().locator(".amigo-capa").count(), 0);
  await pagina.evaluate(() => {
    mesa.semFoto = false;
    fotosDosAmigosAoEvento({ payload: "ServerChanged" });
  });
  await linhas.first().locator(".amigo-foto").waitFor();
  await pagina.keyboard.press("Escape");
  assert.ok(await abrirLista.evaluate(el => document.activeElement === el));
  await pagina.evaluate(() => { mesa.segurar = true; });
  await abrirLista.click();
  await pagina.waitForFunction(() => mesa.soltar);
  await pagina.keyboard.press("Escape");
  await pagina.evaluate(() => { mesa.contatos.shift(); });
  await abrirLista.click();
  await pagina.waitForFunction(() => document.querySelectorAll("#ramal-agenda .amigo-cartao").length === 4);
  await pagina.evaluate(() => mesa.soltar());
  await pagina.waitForSelector("#ramal-agenda .amigo-capa");
  assert.equal(await linhas.first().locator(".amigo-foto").count(), 0, "a foto atrasada não troca de contato");
  await pagina.keyboard.press("Escape");
  assert.equal(await pagina.locator("#campo-mensagem").inputValue(), "rascunho");
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const [nome, motor] of Object.entries({ chromium, webkit })) {
      const navegador = await motor().launch({ headless: true });
      try {
        for (const [largura, altura] of [[1280, 800], [720, 480]]) {
          const { pagina, contexto, erros } = await abrir(navegador, servidor, { largura, altura });
          try {
            await preparar(pagina);
            await conversa(pagina);
            await amigos(pagina);
            assert.deepEqual(erros, []);
            console.log(nome, largura, altura, "· tamanhos, anexos, autor, foco, homônimos, fotos, capas, bloqueio e atraso OK");
          } finally {
            await contexto.close();
          }
        }
      } finally {
        await navegador.close();
      }
    }
  } finally {
    servidor.close();
  }
})().catch(erro => { console.error(erro); process.exitCode = 1; });
