// Atalhos da coluna no aplicativo do computador. Só a ponte e o executor são simulados.
const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const motores = require("./playwright.cjs");

function instalarEditor() {
  const mod = { id: "seele/multiplayer", api: 8 };
  const instancia = new InstanciaDeMod(mod.id, "teste", geracaoDaSessao, {
    entregar(evento) {
      if (evento.nome !== "acao" || evento.acao !== "abrir-multiplayer") return;
      const telas = superficiesDoMod(mod, instancia);
      telas.criar({ id: "multiplayer", tipo: "dialogo", titulo: "Multiplayer" });
      const editor = telas.de("multiplayer");
      editor.montar([{ forma: "titulo", dentro: "Configurar partida" }]);
      editor.marcarSuja(false);
      window.editarPartida = () => editor.marcarSuja(true);
    },
  });
  instancia.estado = ESTADOS_DE_MOD.ativa;
  modsCarregados.set(mod.id, instancia);
  contribuicoesDosMods.registrar(mod, instancia, {
    ponto: "servidor.navegacao", modo: "adicionar", rotulo: "Multiplayer", acaoPrincipal: "abrir-multiplayer",
  });
  redesenharAsEntradasDeMod();
}

async function conferir(pagina, url) {
  const erros = [];
  pagina.on("pageerror", erro => erros.push(erro.message));
  pagina.setDefaultTimeout(5500);
  const arte = cor => "data:image/svg+xml;base64," + Buffer.from(
    `<svg xmlns="http://www.w3.org/2000/svg" width="60" height="60"><rect fill="${cor}" width="60" height="60"/></svg>`,
  ).toString("base64");
  const foto = arte("#a45628"), capa = arte("#356dae"), banner = arte("#d3cd42");
  await pagina.addInitScript(tabela => {
    window.exclusoes = [];
    window.__TAURI__ = {
      core: { invoke: async cmd => {
        if (cmd === "snapshot") return window.cenaAtual ?? null;
        if (["apagar_voice_room", "tirar_dos_amigos", "esquecer"].includes(cmd)) window.exclusoes.push(cmd);
        return Object.hasOwn(tabela, cmd) ? tabela[cmd] : null;
      } },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, respostas({
    microfones: [], saidas: [], contatos_da_agenda: [], banner_do_servidor: banner,
    amigos: [{ codigo: "DEMO-0000-0000-0001", nome: "Sol", amigo: true, bloqueado: false }],
  }));
  await pagina.goto(url);
  await pagina.waitForSelector(".ramal-inicio-casa");
  await pagina.evaluate(() => desenharServidoresNaEntrada([{ nome: "Ateliê", alvo: "127.0.0.1:8383", apelido: "Lua" }]));
  await pagina.click(".servidor-esquecer");
  await pagina.waitForSelector("#ramal-remover");
  assert.match(await pagina.textContent("#ramal-remover-titulo"), /Ateliê/);
  await pagina.click("#ramal-remover .botao-fantasma");
  assert.ok(await pagina.locator(".servidor-esquecer:focus").isVisible());
  await pagina.evaluate(() => desenharServidoresNaEntrada([]));
  await pagina.click(".ramal-inicio-amigos");
  await pagina.click("#ramal-agenda .amigo-tirar");
  await pagina.waitForSelector("#ramal-remover");
  assert.match(await pagina.textContent("#ramal-remover-titulo"), /Sol/);
  await pagina.keyboard.press("Escape");
  await pagina.waitForSelector("#ramal-remover", { state: "detached" });
  assert.ok(await pagina.locator("#ramal-agenda .amigo-tirar:focus").isVisible());
  await pagina.keyboard.press("Escape");
  await pagina.waitForSelector("#ramal-agenda", { state: "hidden" });
  assert.deepEqual(await pagina.evaluate(() => window.exclusoes), []);
  await pagina.evaluate(({ foto, capa, r }) => {
    for (const t of document.querySelectorAll("section.tela")) t.hidden = t.id !== "tela-sessao";
    estadoDoPadrao.atual = { foto: { url: foto }, capa: { url: capa } };
    desenhar(r);
  }, { foto, capa, r: retrato({ banner_do_servidor: { hash: "a".repeat(64) } }) });
  async function temImagem(seletor, url) {
    await pagina.waitForFunction(([seletor, url]) => {
      const no = document.querySelector(seletor);
      return no?.getClientRects().length && getComputedStyle(no).backgroundImage.includes(url);
    }, [seletor, url]);
  }
  await temImagem(".ramal-conta .capa-camada", capa);
  await temImagem(".ramal-conta .ramal-trilha-avatar", foto);
  await temImagem(".voice_room-aqui-ramal .voice_room-pessoa-foto", foto);
  await temImagem("#trilha-server .ramal-placa-capa", banner);
  await pagina.evaluate(r => desenhar(r), retrato());
  await pagina.waitForSelector("#trilha-server .ramal-placa-capa", { state: "detached" });
  await temImagem(".ramal-conta .capa-camada", capa);

  // Abrir Amigos não passa por Início, nem por um instante.
  const conversa = pagina.locator("#campo-mensagem");
  await conversa.fill("Rascunho na conversa");
  const contexto = () => pagina.evaluate(() => ({
    canal: document.querySelector('#lista-linhas [aria-current="true"]').dataset.linha,
    geracao: geracaoDaSessao,
    rascunho: document.getElementById("campo-mensagem").value,
    voz: document.querySelector(".voice_room-aqui-ramal").textContent,
  }));
  const antes = await contexto();
  await pagina.evaluate(() => {
    window.trocasDeTela = [];
    const observar = new MutationObserver(mudancas => {
      window.trocasDeTela.push(...mudancas.map(m => m.target.id));
    });
    for (const id of ["tela-boot", "tela-sessao"]) {
      observar.observe(document.getElementById(id), { attributeFilter: ["hidden"] });
    }
  });
  const amigos = pagina.locator(".ramal-trilha-amigos");
  const agenda = pagina.getByRole("dialog", { name: "Amigos", exact: true });
  await amigos.press("Enter");
  assert.ok(await agenda.isVisible());
  await agenda.locator("#boot-amigo-codigo").fill("EXEMPLO");
  await pagina.evaluate(async () => {
    await desenharAmigos();
    await desenharServidores();
  });
  assert.ok(await agenda.isVisible());
  assert.deepEqual(await contexto(), antes);
  await pagina.keyboard.press("Escape");
  assert.ok(await agenda.isHidden());
  assert.ok(await amigos.evaluate(no => no === document.activeElement));
  assert.deepEqual(await contexto(), antes);
  await amigos.click();
  assert.equal(await agenda.locator("#boot-amigo-codigo").inputValue(), "EXEMPLO");
  await agenda.locator(".ramal-modal-fechar").click();
  assert.deepEqual(await contexto(), antes);
  assert.deepEqual(await pagina.evaluate(() => window.trocasDeTela), []);

  await pagina.evaluate(r => {
    guardarOLinkDaPorta("seele://127.0.0.1:8383?fp=00&convite=AAA");
    r.presentes.push(...Array.from({ length: 20 }, (_, i) => ({
      ...r.presentes[1], id: i + 20, nickname: "Visitante " + i,
    })));
    desenhar(r);
  }, retrato());
  await pagina.click(".ramal-trilha-pessoas");
  const contatos = pagina.locator("#ramal-pessoas #lista-roster [data-ficha-pessoa]");
  assert.ok(await contatos.count() >= 20);
  await contatos.last().scrollIntoViewIfNeeded();
  const lista = await pagina.locator("#lista-roster").boundingBox();
  await pagina.waitForSelector("#pessoas-convidar");
  const convite = await pagina.locator("#pessoas-convidar").boundingBox();
  const ultimo = await contatos.last().boundingBox();
  assert.ok(ultimo.y + ultimo.height <= lista.y + lista.height + 1, "último contato cortado");
  assert.ok(lista.y + lista.height <= convite.y, "o convite cobre a lista");
  await pagina.keyboard.press("Escape");
  await pagina.waitForSelector("#ramal-pessoas", { state: "hidden" });

  // Ver a consequência não executa o comando. O teclado volta ao mesmo botão.
  await pagina.evaluate(r => {
    r.voice_rooms.push({ ...r.voice_rooms[0], id: 2, name: "Ensaio", channel: 2, occupied_by_us: false, people: [] });
    window.cenaAtual = r;
    desenhar(r);
  }, retrato());
  const lixeira = pagina.locator('.voice_room-apagar[data-apagar-voice-room="2"]');
  await pagina.locator("#lista-voice_rooms .canal-cabeca").nth(1).hover();
  await lixeira.click();
  await pagina.waitForSelector("#moderar");
  assert.match(await pagina.textContent("#moderar-titulo"), /Ensaio/);
  await pagina.click("#moderar-cancelar");
  assert.ok(await lixeira.evaluate(no => no === document.activeElement));
  await pagina.keyboard.press("Enter");
  await pagina.waitForSelector("#moderar");
  await pagina.keyboard.press("Escape");
  await pagina.waitForSelector("#moderar", { state: "hidden" });
  assert.deepEqual(await pagina.evaluate(() => window.exclusoes), []);
  await pagina.evaluate(r => {
    window.cenaAtual = r;
    desenhar(r);
  }, retrato());
  assert.ok(await pagina.locator(".voice_room-apagar").isDisabled());

  await pagina.evaluate(instalarEditor);
  const editor = pagina.locator('#ramal-mods .ramal-configuracao [role="region"]');
  const configurar = pagina.locator('#ramal-mods button[data-mod-da-acao="seele/multiplayer"]');
  assert.equal(await pagina.locator('#lista-mods-navegacao [data-mod-da-acao="seele/multiplayer"]').count(), 0);
  assert.equal(await pagina.locator("#tela-server #painel-mods, #secao-mods, #server-grupo-mods").count(), 0);
  await pagina.click(".ramal-trilha-mods");
  await configurar.click();
  await editor.getByRole("heading", { name: "Configurar partida" }).waitFor();
  assert.equal(await pagina.locator('[role="dialog"]:visible').count(), 1);
  assert.equal(await pagina.isVisible("#tela-server"), false);
  await pagina.evaluate(() => window.editarPartida());
  // Dentro da moldura, a volta é o «‹ MODs» do topo; o cabeçalho do editor não se repete.
  const voltar = pagina.locator("#ramal-mods").getByRole("button", { name: "Voltar aos mods" });
  await voltar.click();
  await pagina.click("#moderar-cancelar");
  assert.ok(await editor.isVisible());
  await voltar.click();
  await pagina.click("#moderar-confirmar");
  await configurar.waitFor();
  assert.ok(await editor.isHidden());
  await configurar.click();
  await editor.waitFor();
  await pagina.keyboard.press("Escape");
  await pagina.waitForSelector("#ramal-mods", { state: "hidden" });
  assert.equal(await pagina.locator(".ramal-trilha-mods:focus").count(), 1);
  assert.deepEqual(erros, []);
}

(async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["webkit", "chromium"]) {
      const browser = await motores[motor]().launch({ headless: true });
      try {
        for (const [width, height] of [[1440, 900], [720, 480]]) {
          const pagina = await browser.newPage({ viewport: { width, height }, reducedMotion: "reduce" });
          await conferir(pagina, "http://127.0.0.1:" + servidor.address().port);
          await pagina.close();
          console.log(motor, width, "Amigos sem trocar de tela, rascunho, voz, capas, Pessoas e Mods OK");
        }
      } finally { await browser.close(); }
    }
  } finally { servidor.close(); }
})().catch(erro => { console.error(erro); process.exitCode = 1; });
