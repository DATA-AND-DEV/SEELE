// Casos do editor do desktop com uma ligação em segundo plano.
// As respostas simuladas separam a identidade desta máquina das do servidor.
const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const motores = require("./playwright.cjs");

function montar() {
  const carimbo = { sessao: 1, geracao: 1 };
  const pessoas = [{ id: 1, nickname: "Lua", is_self: true, muted: true, signal: 0 }];
  const snapshot = retrato({
    carimbo, me: 1, server: "Oficina Aurora", nickname: "Lua", presentes: pessoas,
    identidades_apresentadas: { 1: ["Lua", "AA11"] }, perfis_revision: 1,
    voice_rooms: [{ id: 1, name: "Estúdio", limit: 8, occupied_by_us: true, channel: 1, people: pessoas }],
    channels: [{ id: 1, name: "geral", open: true }], muted: true,
  });
  const padrao = { nome_exibido: "Lia", bio: "Meu perfil padrão", pronomes: "", cor: "#ff8800",
    efeito: "Nenhum", revisao: 2, status: "", foto: null, capa: null };
  return {
    ...respostas({ snapshot, messages: [], microfones: [], saidas: [] }),
    apelido_local: "Apelido antigo", perfil_padrao: padrao,
    perfis: [{ ...padrao, pessoa: 1, nome_exibido: "Lua", bio: "Só neste servidor" }],
    seguimento_do_perfil_padrao: { servidor: "oficina", segue: false, revisao_aplicada: 1 },
    sessoes: [{ carimbo: { sessao: 2, geracao: 1 }, endereco: "outro", nome: "Rádio do Pátio", na_vista: false,
      foco_de_voz: false, na_sala_de_voz: null, onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0 },
      { carimbo, endereco: "simulado", nome: snapshot.server, na_vista: true, foco_de_voz: true,
      na_sala_de_voz: "Estúdio", onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0 }],
  };
}

function ponte(t) {
  window.dados = t;
  window.escritas = [];
  const personalizado = [t.snapshot, t.perfis, t.seguimento_do_perfil_padrao];
  const outra = structuredClone(t.snapshot);
  outra.carimbo = t.sessoes[0].carimbo;
  outra.server = t.sessoes[0].nome;
  outra.nickname = outra.presentes[0].nickname = outra.identidades_apresentadas[1][0] = "Lia";
  outra.voice_rooms[0].people = [];
  outra.voice_rooms[0].occupied_by_us = false;
  const padrao = [outra, [{ ...t.perfil_padrao, pessoa: 1 }],
    { servidor: "radio", segue: true, revisao_aplicada: t.perfil_padrao.revisao }];
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => {
      if (/^(?:escolher_apelido|gravar_perfil|guardar_seguimento|tirar_imagem|enviar_imagem)/.test(cmd)) {
        escritas.push([cmd, structuredClone(args)]);
      }
      if (cmd === "ver_sessao") {
        for (const s of t.sessoes) s.na_vista = s.carimbo.sessao === args.sessao;
        [t.snapshot, t.perfis, t.seguimento_do_perfil_padrao] = args.sessao === 1 ? personalizado : padrao;
        return structuredClone({ carimbo: t.snapshot.carimbo, vista: 10 + args.sessao, snapshot: t.snapshot });
      }
      if (cmd === "escolher_apelido_local") t.apelido_local = args.apelido;
      if (cmd === "escolher_apelido") {
        t.snapshot.nickname = args.apelido;
        t.snapshot.identidades_apresentadas[1][0] = args.apelido;
        desenhar(t.snapshot);
      }
      if (cmd === "gravar_perfil_padrao") {
        Object.assign(t.perfil_padrao, args.entrada);
        t.perfil_padrao.revisao++;
        return structuredClone(t.perfil_padrao);
      }
      if (cmd === "guardar_seguimento_do_perfil_padrao") {
        Object.assign(t.seguimento_do_perfil_padrao,
          { segue: args.segue, revisao_aplicada: args.revisaoAplicada, assinatura: args.assinatura });
      }
      if (cmd === "gravar_perfil") {
        Object.assign(t.perfis[0], args.entrada);
        t.perfis[0].revisao++;
        t.snapshot.perfis_revision++;
        setTimeout(() => desenhar(t.snapshot), 20);
      }
      return structuredClone(t[cmd] ?? null);
    } },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

async function conferir(motor, url) {
  const navegador = await motores[motor]().launch({ headless: true });
  const pagina = await navegador.newPage({ viewport: { width: 1366, height: 768 } });
  pagina.setDefaultTimeout(4500);
  const erros = [];
  pagina.on("pageerror", (e) => erros.push(e.message));
  const clicar = (s) => pagina.locator(s).click();
  const visto = (s, visivel = true) => pagina.locator(s).waitFor({ state: visivel ? "visible" : "hidden" });
  const ler = (id) => pagina.locator(id).inputValue();
  const escritos = () => pagina.evaluate(() => escritas.map(([cmd]) => cmd));
  const padrao = ".ramal-perfil-destinos button:first-child";
  const servidor = ".ramal-perfil-destinos button:last-child";
  try {
    await pagina.addInitScript(ponte, montar());
    await pagina.goto(url);
    await pagina.waitForFunction(() => perfilPadraoAtual()?.nome_exibido && CASCA.perfilDesktop);
    await pagina.waitForFunction(() => $("boot-perfil-nome").textContent === dados.perfil_padrao.nome_exibido);
    assert.equal(await pagina.locator("#boot-perfil").getAttribute("title"), "Perfil padrão");
    assert.equal(await pagina.locator("#boot-perfil-nome").textContent(), "Lia", "a Início usa o nome exibido do padrão, mesmo se o apelido da máquina for diferente");
    assert.equal(await pagina.locator("#boot-perfil-inicial").textContent(), "L");
    assert.equal(await pagina.evaluate(() => dados.apelido_local), "Apelido antigo");
    await clicar("#boot-perfil");
    await visto("#perfil");
    assert.equal(await ler("#perfil-apelido"), "Lia");
    assert.equal(await pagina.evaluate(() => document.activeElement.id), "perfil-apelido");
    await pagina.keyboard.press("Escape");
    await visto("#perfil", false);
    assert.deepEqual(await escritos(), []);
    await pagina.evaluate(async () => {
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      porNaVista(dados.snapshot.carimbo);
      await recarregarSessoes();
      desenhar(dados.snapshot);
    });
    await pagina.waitForFunction(() => perfilOficial(1) && estadoDoPadrao.seguimento?.servidor);
    const mudar = async (id, nome, seguindo) => {
      await clicar('#trilha-sessoes [data-sessao="' + id + '"]');
      await pagina.waitForFunction(({ id, nome }) => vistaDaJanela.sessao === id &&
        perfilOficial(1)?.nome_exibido === nome && estadoDoPadrao.seguimento?.chave === id + ":1", { id, nome });
      await pagina.waitForFunction((s) => document.querySelector(".ramal-conta small").textContent === s,
        seguindo ? "Perfil padrão" : "Perfil próprio");
      await clicar(".ramal-conta");
      await visto("#perfil");
      assert.equal(await ler("#perfil-apelido"), nome);
      assert.equal(await pagina.locator(seguindo ? padrao : servidor).getAttribute("aria-pressed"), "true");
      assert.equal(await pagina.locator("#perfil-salvar").textContent(), seguindo ? "Salvar perfil padrão" : "Salvar neste servidor");
      await pagina.keyboard.press("Escape");
      await visto("#perfil", false);
    };
    await mudar(2, "Lia", true);
    await mudar(1, "Lua", false);
    assert.deepEqual(await escritos(), [], "navegar entre dois servidores não altera os perfis");
    await clicar(".ramal-conta");
    await visto("#perfil");
    assert.equal(await ler("#perfil-apelido"), "Lua", "o editor abre no perfil que a coluna está exibindo");
    assert.equal(await pagina.locator(servidor).getAttribute("aria-pressed"), "true");
    await clicar(padrao);
    assert.equal(await ler("#perfil-apelido"), "Lia");
    assert.equal(await pagina.locator(padrao).getAttribute("aria-pressed"), "true");
    assert.match(await pagina.locator(".ramal-perfil-servidor").textContent(), /Oficina Aurora usa um perfil próprio/);
    assert.equal(await pagina.locator(padrao + ' small').innerText(), await pagina.evaluate(() => dados.perfil_padrao.nome_exibido));
    assert.equal(await pagina.locator(servidor + ' small').innerText(), 'Lua');
    await visto(servidor + ' small');
    assert.equal(await pagina.locator("#perfil #perfil-sala, #perfil #perfil-agenda").count(), 0);
    await clicar(servidor);
    assert.equal(await ler("#perfil-apelido"), "Lua");
    assert.equal(await ler("#perfil-bio"), "Só neste servidor");
    await pagina.fill("#perfil-bio", "Rascunho aqui");
    await clicar(padrao);
    await visto("#perfil-fim-descartar");
    await clicar("#perfil-continuar");
    assert.equal(await ler("#perfil-bio"), "Rascunho aqui");
    await clicar(padrao);
    await clicar("#perfil-descartar");
    await visto("#perfil");
    assert.equal(await ler("#perfil-bio"), "Meu perfil padrão");
    await clicar(servidor);
    await clicar("#perfil-padrao-usar");
    await pagina.keyboard.press("Escape");
    await visto("#perfil");
    assert.equal(await ler("#perfil-bio"), "Só neste servidor");
    assert.deepEqual(await escritos(), [], "abrir, alternar e cancelar não escrevem em nenhum perfil");
    await pagina.fill("#perfil-bio", "Só a oficina vê");
    await clicar("#perfil-salvar");
    await visto("#perfil", false);
    assert.deepEqual(await escritos(), ["gravar_perfil"]);
    assert.equal(await pagina.evaluate(() => escritas[0][1].carimbo.sessao), 1);
    assert.equal(await pagina.evaluate(() => dados.perfil_padrao.bio), "Meu perfil padrão");
    await clicar(".ramal-conta");
    await clicar(padrao);
    await pagina.fill("#perfil-bio", "Padrão atualizado");
    await pagina.fill("#perfil-apelido", "Lina");
    await clicar("#perfil-salvar");
    await visto("#perfil", false);
    assert.deepEqual(await escritos(), ["gravar_perfil", "escolher_apelido_local", "gravar_perfil_padrao"]);
    assert.equal(await pagina.evaluate(() => dados.perfis[0].bio), "Só a oficina vê");
    await clicar("#trilha-inicio");
    await pagina.waitForFunction(() => $("boot-perfil-nome").textContent === "Lina");
    await clicar("#boot-perfil");
    await visto("#perfil");
    await visto(servidor, false);
    assert.equal(await ler("#perfil-apelido"), "Lina");
    assert.equal(await ler("#perfil-bio"), "Padrão atualizado");
    await pagina.fill("#perfil-apelido", "Lili");
    await clicar("#perfil-salvar");
    await visto("#perfil", false);
    assert.deepEqual((await escritos()).slice(3), ["escolher_apelido_local", "gravar_perfil_padrao"]);
    assert.equal(await pagina.evaluate(() => dados.snapshot.nickname), "Lua");
    await pagina.evaluate(() => {
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(dados.snapshot);
    });
    await clicar(".ramal-conta");
    await clicar(servidor);
    await clicar("#perfil-padrao-usar");
    await visto("#perfil-fim-descartar");
    assert.equal(await pagina.evaluate(() => dados.perfis[0].bio), "Só a oficina vê");
    await clicar("#perfil-descartar");
    await pagina.waitForFunction(() => dados.seguimento_do_perfil_padrao.segue
      && dados.perfis[0].bio === dados.perfil_padrao.bio && !$("perfil-salvar").disabled);
    assert.equal(await ler("#perfil-apelido"), "Lili");
    await visto("#perfil-padrao-usar", false);
    await clicar("#perfil-cancelar");
    await visto("#perfil", false);
    await clicar(".ramal-conta");
    await clicar(servidor);
    await pagina.fill("#perfil-bio", "Uma nova exceção");
    await clicar("#perfil-salvar");
    await visto("#perfil", false);
    await pagina.waitForFunction(() => !dados.seguimento_do_perfil_padrao.segue);
    assert.equal(await pagina.evaluate(() => dados.perfil_padrao.bio), "Padrão atualizado");
    assert.deepEqual(erros, []);
    console.log(motor, "aprovado: alternância entre dois servidores, padrão, exceção, rascunho, cancelamento, chamada, gravação e volta ao padrão");
  } catch (e) {
    console.log(await pagina.evaluate(() => ({ escritas, erro: $("perfil-erro").textContent, modo: editorDoPerfil.modo,
      segue: estadoDoPadrao.seguimento, nome: $("perfil-apelido").value, inicio: !$("tela-boot").hidden })), erros);
    throw e;
  } finally {
    await navegador.close();
  }
}

(async () => {
  const http = servir();
  await new Promise((ok) => http.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["chromium", "webkit"]) await conferir(motor, "http://127.0.0.1:" + http.address().port);
  } finally {
    http.close();
  }
})().catch((e) => { console.error(e); process.exitCode = 1; });
