// A interface do celular de verdade com o transporte substituído. Verifica
// interações que dependem de mais de um quadro, de giro e de foco.
// PLAYWRIGHT=… node apps/seele-app/bancada/celular-ramal-207.cjs
const assert = require("node:assert/strict");
const { servir, retrato, respostas } = require("./telas.cjs");
const pw = require("./playwright.cjs");

function cenario() {
  const foto = retrato({ server: "Oficina", voice_mode: "Open", muted: true });
  const sala = foto.voice_rooms[0];
  foto.voice_rooms = Array.from({ length: 24 }, (_, i) => ({
    ...sala, id: i + 2, channel: i + 2, occupied_by_us: false,
    name: i ? "Oficina " + (i + 1) : "Pátio",
    limit: i ? 8 : 1, people: i ? [] : [foto.presentes[2]],
  }));
  foto.voice_rooms.push(sala); // A própria sala depois do recorte das cinco.
  return respostas({
    snapshot: foto, plataforma: "outro", messages: [], saidas: [], microfones: [],
    pacotes_no_cache: [], aceites_de_mods: [],
    meu_codigo: "7Q2K-4TFA-9M", amigos: [], contatos_da_agenda: [],
    estado_da_sala: { estado: "NoAr", registro: { registro: "Registrado" }, firewall: null },
    mods_instalados: [{
      id: "teste/placar", hash: "a".repeat(64), version: "1.0.0", client: true, api: 8,
      enabled: false, reach: ["Aparência"],
    }],
    sessoes: [{
      carimbo: { sessao: 1, geracao: 1 }, endereco: "192.0.2.72:8383",
      nome: "Oficina", na_vista: true, foco_de_voz: true, na_sala_de_voz: sala.name,
      onde: "Outro", ligacao: null, enlace: "online", encerrada: null,
      nao_lidas: 0, mudou: false,
    }],
  });
}

async function preparar(p, url, { telaDoNavegador = false } = {}) {
  await p.route(/^https?:/, r => r.request().url().startsWith(url) ? r.continue() : r.abort());
  await p.addInitScript(({ t, telaDoNavegador }) => {
    window.dados = t;
    window.pedidos = [];
    new MutationObserver((_, o) => {
      if (!document.documentElement) return;
      document.documentElement.dataset.casca = "celular";
      document.documentElement.dataset.nativo = "ios";
      o.disconnect();
    }).observe(document, { childList: true });
    window.__TAURI__ = {
      core: { invoke: async (nome, args) => {
        pedidos.push([nome, args]);
        if (nome === "tela_cheia") return telaDoNavegador ? trocarTelaCheiaDoNavegador(args.ligada) : { modo: "pagina" };
        return Object.hasOwn(dados, nome) ? structuredClone(dados[nome]) : null;
      } },
      app: { getVersion: async () => "2.0.7" },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, { t: cenario(), telaDoNavegador });
  await p.goto(url);
  await p.waitForFunction(() => typeof CELULAR !== "undefined" && CELULAR.ajudante("abrirAba"));
}

async function entrar(p) {
  await p.evaluate(async () => {
    pedirAoServidor = async () => ({ ok: true, conjunto: "teste", mods: [] });
    await carregarMods();
    for (const s of document.querySelectorAll("section.tela")) s.hidden = s.id !== "tela-sessao";
    await recarregarSessoes();
    desenhar(dados.snapshot);
    CASCA.entrouNoServidor();
    desenhar(dados.snapshot);
    $("aviso-fone").hidden = true;
  });
  await p.locator(".cel-procurar").waitFor();
}

// Identificação abaixo do nome do servidor. Mesmo a 200%, ninguém deve
// precisar adivinhar o fim do código nem deslocar a tela para o lado.
async function codigoAmpliado(p) {
  await p.setViewportSize({ width: 390, height: 844 });
  await p.reload(); // Não herdar o palco e o teclado da cena anterior.
  await p.waitForFunction(() => typeof CELULAR !== "undefined" && CELULAR.ajudante("abrirAba"));
  await entrar(p);
  const codigo = "W8ZWW-JZETN-N95NY-ZSSCJ";
  await p.evaluate(valor => {
    dados.codigo_do_servidor_da_sessao = valor;
    dados.onde_estou = "Outro";
    guardarAlvoDoServer("192.0.2.83:8383");
    desenhar(dados.snapshot);
  }, codigo);
  const linha = p.locator("#canais-servidor-apoio");
  await linha.waitFor({ state: "visible" });
  await p.evaluate(() => document.fonts.ready);
  assert.equal(await linha.textContent(), codigo);
  for (const [width, height, escala] of [[390, 844, 1], [375, 667, 2], [320, 568, 2], [568, 320, 2]]) {
    await p.setViewportSize({ width, height });
    const m = await linha.evaluate(async (el, escala) => {
      document.documentElement.style.setProperty("--cel-escala", String(escala));
      await new Promise(ok => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const caixa = el.getBoundingClientRect();
      const faixa = document.createRange();
      faixa.selectNodeContents(el);
      const linhas = [...faixa.getClientRects()];
      return {
        texto: el.innerText, linhas: linhas.length, tamanho: parseFloat(getComputedStyle(el).fontSize),
        corte: el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1,
        dentro: linhas.every(r => r.left >= caixa.left - 1 && r.right <= caixa.right + 1 &&
          r.top >= caixa.top - 1 && r.bottom <= caixa.bottom + 1),
        largura: document.documentElement.scrollWidth,
      };
    }, escala);
    assert.equal(m.texto, codigo);
    assert(m.tamanho >= 12 * escala && m.linhas > 0 && !m.corte && m.dentro && m.largura <= width + 1,
      width + " px, escala " + escala + " · " + JSON.stringify(m));
    if (escala === 1) assert.equal(m.linhas, 1);
  }
}

async function agenda(p) {
  const caixa = p.locator("#perfil-receber");
  const agenda = p.locator("#cel-lugar-amigos");
  const onde = () => caixa.evaluate(el => el.closest("#perfil-sala, #boot-codigo")?.id);
  const pedidos = () => p.evaluate(() => window.pedidos.filter(([n]) => n === "receber_ligacoes").map(([, a]) => a.receber));
  assert.equal(await onde(), "perfil-sala");
  const original = await caixa.elementHandle();
  await agenda.click();
  await caixa.waitFor();
  assert.equal(await onde(), "boot-codigo");
  const alvo = await caixa.boundingBox();
  assert(alvo.width >= 44 && alvo.height >= 44);
  assert(await caixa.isChecked());
  assert.deepEqual(await pedidos(), []);
  await caixa.uncheck();
  assert.deepEqual(await pedidos(), [false]);
  await p.keyboard.press("Escape");
  assert.equal(await onde(), "perfil-sala");
  assert.equal(await caixa.isChecked(), false);
  await agenda.click();
  assert.equal(await caixa.isChecked(), false);
  await caixa.focus();
  await p.keyboard.press("Space");
  await p.locator("#cel-lugar-folha .cel-lugar-fechar").click();
  assert.equal(await onde(), "perfil-sala");
  assert(await original.evaluate(el => el === document.getElementById("perfil-receber") && el.checked));
  assert.deepEqual(await pedidos(), [false, true]);
}

async function salas(p) {
  const visiveis = () => p.locator("#lista-voice_rooms .cel-ramal-nome:visible").allTextContents();
  const cinco = await visiveis();
  assert.equal(cinco.length, 5);
  assert(cinco.includes("Sala principal"));
  const alteracoes = await p.evaluate(() => {
    const raiz = $("lista-voice_rooms");
    const vigia = new MutationObserver(() => {});
    vigia.observe(raiz, { attributes: true, subtree: true, attributeFilter: ["hidden"] });
    desenhar(structuredClone(dados.snapshot));
    const n = vigia.takeRecords().length;
    vigia.disconnect();
    return n;
  });
  assert.equal(alteracoes, 0, "um retrato igual não deve reexibir as vinte salas escondidas");
  assert.equal(await p.locator("#cel-ferramenta-convidar").isVisible(), false);
  await p.locator(".cel-todas-salas").click();
  const busca = p.locator("#cel-busca-salas input");
  assert.equal((await visiveis()).length, 25);
  await busca.fill("PaTio");
  assert.deepEqual(await visiveis(), ["Pátio", "Sala principal"]);
  assert.match(await p.locator(".cel-nota-salas").innerText(), /cheia/i);
  await busca.fill("ausente");
  assert.deepEqual(await visiveis(), ["Sala principal"]);
  assert(await p.locator(".cel-nota-salas").isVisible());
  await p.locator(".cel-minha-sala").click();
  assert.match(await p.evaluate(() => document.activeElement.innerText), /Sala principal/);
  await busca.press("Escape");
  assert.deepEqual(await visiveis(), cinco);
  assert.equal(await p.locator(".cel-procurar").getAttribute("aria-expanded"), "false");
  await p.locator(".cel-procurar").click();
  await busca.fill("Pátio");
  await p.evaluate(() => {
    dados.snapshot.server = "Outro lugar";
    desenhar(dados.snapshot);
  });
  assert(!await busca.isVisible(), "a busca de outro servidor não pode atravessar a troca");
  assert.equal(await busca.inputValue(), "");
  await p.locator("#cel-ferramenta-pessoas").click();
  assert.equal(await p.locator("#titulo-pessoas:visible").count(), 1);
  const total = await p.locator("#pessoas-conta").innerText();
  const leitura = total === "1" ? "1 pessoa no servidor" : `${total} pessoas no servidor`;
  assert.equal(await p.getByRole("heading", { name: "Pessoas " + leitura, exact: true }).count(), 1);
  await p.getByRole("button", { name: "Fechar", exact: true }).click();
  assert(await p.locator(".cel-procurar").isVisible());
  assert(!await p.locator("#menu-servidor-abrir").isVisible());
  const servidor = p.locator("#cel-ferramenta-servidor");
  await servidor.click();
  const folha = p.locator("#cel-lugar-folha");
  await folha.waitFor({ state: "visible" });
  assert(!await p.locator("#menu-servidor").isVisible());
  assert(await folha.locator('[data-item="menu-servidor-sair"]').isVisible());
  await folha.locator(".cel-lugar-fechar").click();
  assert(await servidor.isVisible());
}

async function ajustes(p) {
  const abrir = () => p.evaluate(() => CELULAR.ajudante("abrirAba")("ajustes"));
  await abrir();
  await p.locator("#cel-secao-aparelho").click();
  await p.locator("#cel-painel-aparelho").getByText("SEELE 2.0.7").waitFor();
  await p.locator("#tela-server .cel-ajustes-voltar").click();
  await p.locator("#secao-aparencia").click();
  const tema = () => p.evaluate(() => document.documentElement.dataset.tema);
  const opcao = cor => p.locator('.cel-cores input[value="' + cor + '"]');
  assert.equal(await tema(), "claro");
  await opcao("escuro").check();
  assert.equal(await tema(), "escuro");
  await p.reload();
  await p.waitForFunction(() => document.documentElement.dataset.tema === "escuro");
  await entrar(p);
  await abrir();
  await p.locator("#secao-aparencia").click();
  assert(await opcao("escuro").isChecked());
  await opcao("sistema").check();
  assert.equal(await tema(), "claro");
  assert.equal(await p.evaluate(() => localStorage.getItem("seele.celular.aparencia")), null);
  const contraste = p.locator("#painel-aparencia .aparencia-estado");
  assert.equal(await contraste.innerText(), "Desligado no sistema");
  await p.emulateMedia({ contrast: "more" });
  await p.waitForFunction(() => document.querySelector("#painel-aparencia .aparencia-estado").textContent === "Ligado no sistema");
  await p.emulateMedia({ colorScheme: "dark", contrast: "no-preference" });
  await p.waitForFunction(() => document.querySelector("#painel-aparencia .aparencia-estado").textContent === "Desligado no sistema");
  assert(await p.locator("#efeitos-dos-outros .server-marcar").evaluateAll(linhas =>
    linhas.length === 5 && linhas.every(l => l.getBoundingClientRect().height >= 48 &&
      l.querySelector("input").getBoundingClientRect().left > l.querySelector("span").getBoundingClientRect().left)));
  await p.waitForFunction(() => document.documentElement.dataset.tema === "escuro");
  await p.locator("#tela-server .server-faixa .cel-lugar-fechar").click();
  await p.evaluate(() => CELULAR.ajudante("abrirAba")("servidor"));
  await p.locator("#cel-ferramenta-mods").click();
  const pacote = p.locator(".cel-mod-pacote").first();
  await pacote.locator("summary").click();
  assert(await pacote.locator(".mods-linha-gestao").isVisible());
  const voltar = p.locator("#tela-server .cel-ajustes-voltar");
  const titulo = p.locator("#server-titulo");
  assert.equal(await titulo.innerText(), await pacote.getAttribute("data-pacote"));
  assert.equal(await p.locator(".cel-mod-guia > summary").isVisible(), false);
  await voltar.click();
  assert.equal(await titulo.innerText(), "Jogos e ferramentas");
  await p.locator(".cel-mod-guia > summary").click();
  assert.equal(await titulo.innerText(), "Guia para autores");
  assert.equal(await pacote.isVisible(), false);
  assert.equal(await p.locator(".cel-mod-parte").count(), 8);
  await p.locator(".cel-mod-parte > summary").first().click();
  assert(await p.locator(".cel-mod-parte[open] .cel-mod-par").first().isVisible());
  assert.equal(await titulo.innerText(), "Trilho e navegação");
  assert.equal(await p.locator(".cel-mod-parte:visible").count(), 1);
  await voltar.click();
  assert.equal(await titulo.innerText(), "Guia para autores");
  assert.equal(await p.locator(".cel-mod-parte:visible").count(), 8);
  await voltar.click();
  assert.equal(await titulo.innerText(), "Jogos e ferramentas");
  assert(await pacote.isVisible());
  // O voltar do aparelho e o da faixa percorrem os mesmos níveis.
  async function voltarNoAparelho(destino) {
    await p.waitForFunction(() => history.state?.celular);
    await p.evaluate(() => history.back());
    await p.waitForFunction(nome => document.getElementById("server-titulo").innerText === nome, destino);
    assert(await p.locator("#painel-mods").isVisible());
  }
  await pacote.locator("summary").click();
  await voltarNoAparelho("Jogos e ferramentas");
  assert(await pacote.locator("summary").evaluate(el => el === document.activeElement));
  await p.locator(".cel-mod-guia > summary").click();
  await p.locator(".cel-mod-parte > summary").last().click();
  await voltarNoAparelho("Guia para autores");
  await voltarNoAparelho("Jogos e ferramentas");
  await pacote.locator("summary").click();
  const fechar = p.locator("#tela-server .server-faixa .cel-lugar-fechar");
  await fechar.click();
  await p.locator("#cel-ferramenta-mods").click();
  assert.equal(await titulo.innerText(), "Jogos e ferramentas");
  assert.equal(await p.locator("#painel-mods details[open]").count(), 0);
  await fechar.click();
}

async function prepararPalco(p) {
  await p.evaluate(async () => {
    const f = dados.snapshot;
    f.transmissoes = [2, 3].map((de, i) => ({ de, tela: i + 1, e_minha: false, espectadores: 2, assistida: !i }));
    f.tela = { ...f.transmissoes[0], parada: null, pedido: null };
    desenhar(f);
    window.micAntes = $("voz-mudo");
    window.escolhas = 0;
    $("palco-escolha").addEventListener("click", () => escolhas++, true);
    await abrirChamada();
    const c = $("palco-imagem");
    c.width = 960; c.height = 540; c.hidden = false;
    c.getContext("2d").fillRect(0, 0, c.width, c.height);
    botaoDeCinema(true);
  });
}

async function video(p) {
  await prepararPalco(p);
  const compartilhar = p.locator("#voz-compartilhar");
  assert(await compartilhar.isVisible());
  assert(!await p.locator("#voz-tela").isVisible());
  assert.match(await compartilhar.innerText(), /Só assistir/);
  await compartilhar.click();
  const folha = p.locator("#cel-lugar-folha");
  // A frase de `FRASES_DO_CELULAR` diz onde compartilhar, sem prometer um
  // aplicativo para Android que não existe (6bf47e21).
  const onde = await folha.innerText();
  assert.ok(onde.includes(await p.evaluate(() => FRASES_DO_CELULAR.voz.compartilharOnde)), `a folha não diz onde compartilhar: ${onde}`);
  assert.doesNotMatch(onde, /Android/, "a folha promete um aplicativo para Android");
  await folha.locator(".cel-lugar-fechar").click();
  const cheia = p.locator("#cel-chamada-cheia");
  const girar = p.locator(".cel-cinema-girar");
  const sair = p.locator("#palco-sair-da-cheia");
  await cheia.click();
  await sair.waitFor();
  assert.equal(await p.locator("#voz-mudo").count(), 1);
  assert(await p.evaluate(() => micAntes === document.querySelector(".cel-cinema #voz-mudo")));
  assert.equal(await p.locator("#voz-mudo").getAttribute("aria-pressed"), "true");
  assert.equal(await p.locator("#palco-dica-girar").isVisible(), true);
  assert.equal(await p.evaluate(() => document.body.dataset.cinemaModo), "pagina");
  await girar.click();
  assert.equal(await girar.getAttribute("aria-pressed"), "true");
  await p.setViewportSize({ width: 844, height: 390 });
  await girar.waitFor({ state: "hidden" });
  assert(!await p.evaluate(() => document.body.hasAttribute("data-giro-cinema")));
  await p.locator(".cel-cinema-proxima").click();
  assert.equal(await p.evaluate(() => escolhas), 1);
  await sair.click();
  await sair.waitFor({ state: "detached" });
  assert.equal(await p.evaluate(() => document.activeElement.id), "cel-chamada-cheia");
  assert(await p.evaluate(() => micAntes === document.querySelector("#voz #voz-mudo")));
  assert.equal(await p.locator("#voz-mudo").count(), 1);
  await cheia.click();
  await p.locator(".cel-cinema-parar").click();
  await sair.waitFor({ state: "detached" });
  assert(await p.evaluate(() => micAntes === document.querySelector("#voz #voz-mudo")));
  assert.equal(await p.evaluate(() => pedidos.filter(([n]) => n === "leave_voice_room").length), 0);
}

async function tecladoEAmpliacao(p) {
  await p.setViewportSize({ width: 320, height: 568 });
  await p.evaluate(async () => {
    await fecharChamada();
    document.documentElement.style.setProperty("--cel-escala", "2");
    CELULAR.ajudante("abrirAba")("conversa");
  });
  const campo = p.locator("#campo-mensagem");
  const sugestoes = p.locator("#mencoes-lista");
  await campo.fill("@");
  await sugestoes.waitFor();
  assert.equal(await sugestoes.getAttribute("tabindex"), "0");
  await sugestoes.focus();
  await p.waitForTimeout(220); // além da espera do blur para o toque
  assert(await sugestoes.isVisible());
  assert.equal(await sugestoes.getAttribute("aria-activedescendant"), "mencao-0");
  await p.keyboard.press("ArrowDown");
  assert.equal(await sugestoes.getAttribute("aria-activedescendant"), "mencao-1");
  await p.keyboard.press("Escape");
  assert(!await sugestoes.isVisible());
  assert.equal(await p.evaluate(() => document.activeElement.id), "campo-mensagem");
  assert.equal(await campo.inputValue(), "@");
  await p.evaluate(() => CELULAR.ajudante("abrirLugar")("hospedar"));
  const corpo = p.locator('.cel-lugar-corpo[data-lugar="hospedar"]');
  await corpo.waitFor();
  await corpo.focus();
  assert(await corpo.evaluate(no => no === document.activeElement));
  for (const seletor of ["#cel-lugar-folha", ".cel-lugar-baixar", "#cel-lugar-folha .cel-lugar-fechar"]) {
    const area = await p.locator(seletor).boundingBox();
    assert(area && area.x >= 0 && area.x + area.width <= 321, seletor + " saiu da tela");
  }
}

// Novo e Amigos são janelas fora da sessão. Mesmo que o Android não mude
// o tamanho da página, o teclado nunca deve cobrir o campo em edição.
async function folhasComTeclado(p) {
  await p.setViewportSize({ width: 412, height: 914 });
  await p.reload();
  await p.waitForFunction(() => typeof CELULAR !== "undefined" && CELULAR.ajudante("abrirLugar"));
  await p.evaluate(async () => {
    await document.fonts.ready;
    document.documentElement.style.setProperty("--nativo-seguro-topo", "48px");
    await recarregarSessoes();
    await desenharServidores();
  });
  const conferir = async (id, teclado) => {
    const medida = await p.locator("#" + id).evaluate(async (campo, altura) => {
      document.dispatchEvent(new CustomEvent("seele:celular-teclado", { detail: { altura } }));
      for (let i = 0; i < 3; i++) await new Promise(ok => requestAnimationFrame(ok));
      const r = campo.getBoundingClientRect();
      const limite = document.documentElement.clientHeight - altura;
      const visivel = [r.top + 2, r.bottom - 2].every(y => document.elementFromPoint(r.left + r.width / 2, y) === campo);
      return { foco: document.activeElement === campo, topo: r.top, fim: r.bottom, limite, visivel };
    }, teclado);
    assert(medida.foco && medida.visivel && medida.topo >= 47 && medida.fim <= medida.limite + 1,
      id + " encoberto ou sem foco, teclado " + teclado + " px · " + JSON.stringify(medida));
  };
  await p.locator("#cel-lugar-novo").tap();
  const convite = p.locator("#entrar-mais-campo");
  await convite.fill("192.0.2.83:8383");
  await conferir("entrar-mais-campo", 338);
  await p.evaluate(() => { dados.ler_entrada = { Endereco: "192.0.2.83:8383" }; });
  await p.locator("#entrar-mais-entrar").tap();
  await p.locator("#adicionar-previa-entrar").waitFor();
  await p.evaluate(() => document.dispatchEvent(new CustomEvent("seele:celular-teclado", { detail: { altura: 0 } })));
  await p.locator("#adicionar-fechar").tap();
  await p.setViewportSize({ width: 320, height: 568 });
  await p.evaluate(() => document.documentElement.style.setProperty("--cel-escala", "2"));
  await p.locator("#cel-lugar-amigos").tap();
  for (const id of ["boot-amigo-codigo", "boot-amigo-nome"]) {
    await p.locator("#" + id).focus();
    for (const altura of [281, 319, 0]) await conferir(id, altura);
  }
  await p.locator("#cel-lugar-folha .cel-lugar-fechar").tap();
}

// O teclado encolhe a área da conversa sem chegar nenhuma mensagem. A mesma
// lista acompanha quem estava no fim e respeita a leitura de quem subiu.
async function leituraComTeclado(navegador, servidor) {
  const { abrir } = require("./mesa-de-texto.cjs");
  const { pagina, contexto, erros } = await abrir(navegador, servidor, {
    celular: true, largura: 390, altura: 844,
  });
  try {
    const campo = pagina.locator("#campo-mensagem");
    const lista = pagina.locator("#lista-mensagens");
    const medir = () => lista.evaluate(async no => {
      for (let i = 0; i < 3; i++) await new Promise(ok => requestAnimationFrame(ok));
      const ultima = no.querySelector('[data-mensagem-id="48"]');
      const caixa = no.getBoundingClientRect();
      return { topo: no.scrollTop, altura: no.clientHeight, limite: no.scrollHeight - no.clientHeight,
        excede: ultima.getBoundingClientRect().bottom - caixa.bottom };
    });
    const teclado = async altura => {
      await pagina.evaluate(altura => document.dispatchEvent(new CustomEvent("seele:celular-teclado",
        { detail: { altura } })), altura);
      return medir();
    };
    const noFim = ({ topo, limite, excede }) => {
      assert(limite > 0 && Math.abs(topo - limite) <= 1 && excede <= 1,
        "a última mensagem ficou " + (limite - topo) + " px abaixo da conversa");
    };
    await pagina.evaluate(async () => {
      const primeira = mesa.mensagens[0];
      mesa.mensagens = Array.from({ length: 48 }, (_, i) => ({
        ...primeira, id: i + 1, body: "Linha " + (i + 1), at_seconds: primeira.at_seconds + i * 200,
      }));
      await sincronizarMensagens(48);
    });
    await lista.evaluate(no => { no.scrollTop = no.scrollHeight; });
    const inteira = await medir();
    noFim(inteira);
    await campo.focus();
    const reduzida = await teclado(345);
    assert(reduzida.altura > 0 && reduzida.altura < inteira.altura - 150);
    noFim(reduzida);
    await campo.fill("primeira\nsegunda\nterceira");
    noFim(await medir());
    // O campo mede o conteúdo a cada tecla, mesmo sem ganhar outra linha.
    for (const tecla of ["a", "Backspace", "Enter", "b"]) {
      await campo.press(tecla);
      noFim(await medir());
    }
    noFim(await teclado(0));
    await lista.evaluate(no => { no.scrollTop = 230; });
    assert.equal((await medir()).topo, 230);
    assert.equal((await teclado(345)).topo, 230);
    await campo.press("a");
    assert.equal((await medir()).topo, 230);
    assert.equal((await teclado(0)).topo, 230);

    // A ocorrência realçada continua visível sob o teclado. Se a pessoa
    // rolar de propósito para longe dela, a escolha da pessoa prevalece.
    await campo.fill("");
    await pagina.evaluate(async () => {
      await alternarBusca(true);
      const termo = "Linha 27";
      document.getElementById("campo-busca").value = termo;
      const atual = { message: 26, start: 0, end: termo.length };
      desenharBusca({ casamentos: [atual], atual, ordinal: 0, posicao: 1, total: 1 });
    });
    const cheia = await medir();
    const pequena = await teclado(340);
    assert(pequena.altura > 0 && pequena.altura < cheia.altura - 100);
    const realce = lista.locator("mark.realce-atual");
    assert.equal(await realce.innerText(), "Linha 27");
    assert(await realce.evaluate(el => {
      const marca = el.getBoundingClientRect();
      const caixa = el.closest("#lista-mensagens").getBoundingClientRect();
      return marca.top >= caixa.top - 1 && marca.bottom <= caixa.bottom + 1;
    }), "o teclado encobriu a ocorrência atual");
    await lista.evaluate(no => { no.scrollTop = 112; });
    assert.equal((await medir()).topo, 112);
    assert.equal((await teclado(0)).topo, 112);
    assert.deepEqual(erros, []);
  } finally { await contexto.close(); }
}

// Tocar nos botões desvia o foco do campo antes do clique. Conferir o que
// recebeu o toque, sem permitir que o navegador role a tela em nosso lugar.
async function toquesComTeclado(navegador, servidor) {
  const { abrir } = require("./mesa-de-texto.cjs");
  const { pagina: p, contexto, erros } = await abrir(navegador, servidor, { celular: true, largura: 412, altura: 914 });
  const teclado = altura => p.evaluate(async altura => {
    document.dispatchEvent(new CustomEvent("seele:celular-teclado", { detail: { altura } }));
    for (let i = 0; i < 3; i++) await new Promise(ok => requestAnimationFrame(ok));
  }, altura);
  try {
    const campo = p.locator("#campo-mensagem");
    const busca = p.locator("#campo-busca");
    for (const [width, height, ime, escala] of [[412, 914, 338, 1], [320, 568, 281, 2], [568, 320, 177, 2]]) {
      await p.setViewportSize({ width, height });
      const topo = height > width ? 48 : 0;
      await p.evaluate(async ({ escala, topo }) => {
        const estilo = document.documentElement.style;
        estilo.setProperty("--cel-escala", String(escala));
        estilo.setProperty("--nativo-seguro-topo", topo + "px");
        mesa.retrato.server = "Oficina dos viajantes e da exploração de mapas na serra";
        mesa.retrato.link_state = "Unverified";
        await atualizar();
      }, { escala, topo });
      const visivel = async id => {
        const r = await p.locator("#" + id).evaluate(no => {
          const r = no.getBoundingClientRect();
          const x = r.left + r.width / 2;
          const livre = [r.top + 2, r.bottom - 2].every(y => no.contains(document.elementFromPoint(x, y)));
          return { x, y: r.top + r.height / 2, topo: r.top, fim: r.bottom, livre };
        });
        assert(r.livre && r.topo >= topo - 1 && r.fim <= height - ime + 1,
          id + " fora da área visível em " + width + " × " + height + " · " + JSON.stringify(r));
        return r;
      };
      const tocar = async id => {
        const { x, y } = await visivel(id);
        await p.touchscreen.tap(Math.round(x), Math.round(y));
      };
      const mensagem = "Rascunho " + width;
      await campo.fill(mensagem);
      await teclado(ime);
      await visivel("campo-mensagem");
      const selo = await p.locator("#cel-selo-seguro").evaluate(no => ({
        rola: no.scrollHeight > no.clientHeight, tab: no.tabIndex,
        falta: no.scrollHeight - no.clientHeight - no.scrollTop,
      }));
      assert.equal(selo.tab, selo.rola ? 0 : -1, "selo rolável sem acesso pelo teclado");
      assert(selo.falta < 2, "o final do aviso de conexão ficou escondido");
      await tocar("botao-buscar");
      await busca.waitFor();
      await busca.fill("Lia");
      await teclado(ime);
      await visivel("campo-busca");
      await tocar("busca-fechar");
      await busca.waitFor({ state: "hidden" });
      await campo.focus();
      await teclado(ime);
      await tocar("botao-enviar");
      await p.waitForFunction(texto => mesa.chamadas.some(c => c.cmd === "send_message" && c.args.body === texto), mensagem);
      await teclado(0);
      assert.equal(await p.locator("#tela-sessao").getAttribute("data-teclado"), null);
      assert.equal(await p.locator("#cel-selo-seguro").getAttribute("tabindex"), null);
    }
    assert.deepEqual(await p.evaluate(() => mesa.chamadas.filter(c => c.cmd === "send_message").map(c => c.args.body)),
      ["Rascunho 412", "Rascunho 320", "Rascunho 568"]);
    assert.deepEqual(erros, []);
  } finally { await contexto.close(); }
}

module.exports = { preparar, entrar, prepararPalco };

if (require.main === module) (async () => {
  const servidor = servir();
  await new Promise(ok => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["chromium", "webkit"]) {
      const navegador = await pw[motor]().launch();
      try {
        const p = await navegador.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, colorScheme: "light" });
        const erros = [];
        p.on("pageerror", e => erros.push(e.message));
        p.setDefaultTimeout(15000);
        await preparar(p, "http://127.0.0.1:" + servidor.address().port + "/");
        await entrar(p);
        for (const conferir of [agenda, salas, ajustes, video, tecladoEAmpliacao, codigoAmpliado, folhasComTeclado]) {
          await conferir(p);
          assert.deepEqual(erros, []);
          console.log(motor, conferir.name, "ok");
        }
        await leituraComTeclado(navegador, servidor);
        console.log(motor, "leituraComTeclado ok");
        await toquesComTeclado(navegador, servidor);
        console.log(motor, "toquesComTeclado ok");
      } finally {
        await navegador.close();
      }
    }
  } finally { servidor.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
