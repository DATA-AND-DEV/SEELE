// A folha «Editar meu perfil» do desktop. A largura, antes fixa em 840,
// agora dá lugar a uma prévia ampla com os comandos da foto e da capa.
// Em servidor com ou sem perfil próprio, no Chromium e no WebKit:
//
//  1. a caixa cresce, fica centralizada e não exige rolar numa janela comum;
//  2. os campos fiquem à esquerda e a prévia do cartão à direita, com o nome
//     de quem usa (a prévia só mostra dado que o app já tem);
//  3. «Fechar» fique no canto de cima, à direita, e seja a única saída: não há
//     «Cancelar» à vista, e o botão de salvar diz «Salvar perfil»;
//  4. «Fechar» faça o que o «Cancelar» fazia: sem mudança, fecha; com o nome
//     mudado, pergunta se descarta (e nada é salvo); «Descartar» fecha.
//
// E a 720 × 480: uma coluna só, sem a prévia, com «Fechar» e o salvar à vista.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/perfil-como-o-prototipo.cjs

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

const pessoa = (id, nickname, extra = {}) => ({
  id, nickname, signal: 90, sync_band: "Nominal", speaking: false, muted: false,
  total_isolation: false, is_self: false, ...extra,
});

function montar() {
  const pessoas = [pessoa(1, "lia", { is_self: true, muted: true }), pessoa(2, "bruna")];
  const R = retrato({
    server: "Oficina Aurora", nickname: "lia", me: 1, presentes: pessoas,
    voice_rooms: [{ id: 1, name: "Sala de estar", limit: 15, password_required: false, occupied_by_us: true, channel: 1, people: pessoas, sync: null }],
    channels: [{ id: 1, name: "geral", open: true }],
    muted: true, fora_do_ar_revision: 1, icon_revision: 0, carimbo: { sessao: 1, geracao: 1 },
  });
  const tabela = respostas({ messages: [], snapshot: R, microfones: [], saidas: [] });
  tabela.membros_fora_do_ar = [];
  tabela.sessoes = [{
    carimbo: { sessao: 1, geracao: 1 }, endereco: "fixture-1", nome: "Oficina Aurora", na_vista: true,
    foco_de_voz: true, na_sala_de_voz: "Sala de estar", onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
  }];
  return { R, tabela };
}

async function abrir(navegador, servidor, perfis, largura, altura) {
  const { R, tabela } = montar();
  const contexto = await navegador.newContext({ viewport: { width: largura, height: altura } });
  const pagina = await contexto.newPage();
  const erros = [];
  pagina.on("pageerror", (e) => erros.push(e.message));
  await pagina.addInitScript((tabela) => {
    window.table = tabela;
    window.chamadas = [];
    window.__TAURI__ = {
      core: { invoke: async (cmd, args) => { chamadas.push([cmd, args ?? null]); return Object.hasOwn(tabela, cmd) ? tabela[cmd] : null; } },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, tabela);
  await pagina.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await pagina.waitForFunction(() => typeof window.desenhar === "function");
  await pagina.evaluate(async ({ r, perfis }) => {
    for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
    $("tela-sessao").hidden = false;
    if (perfis) { r.perfis_revision = 1; table.snapshot.perfis_revision = 1; }
    desenhar(r);
    if (typeof recarregarSessoes === "function") await recarregarSessoes();
    if (typeof porNaVista === "function") porNaVista(table.sessoes[0].carimbo);
    desenhar(r);
  }, { r: R, perfis });
  await pagina.waitForTimeout(400);
  await pagina.locator(".ramal-coluna .ramal-conta").click();
  await pagina.waitForFunction(() => !$("perfil").hidden);
  // Com perfis no servidor, a folha passa ao modo dos perfis quando o núcleo responde.
  await pagina.waitForFunction((perfis) => ($("perfil").dataset.oficial === "sim") === perfis, perfis, { timeout: 5000 });
  await pagina.waitForTimeout(500);
  return { pagina, contexto, erros };
}

const medir = (pagina) => pagina.evaluate(() => {
  const vis = (n) => Boolean(n && n.checkVisibility());
  const bx = (n) => { if (!vis(n)) return null; const b = n.getBoundingClientRect(); return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height), r: Math.round(b.right), b: Math.round(b.bottom) }; };
  const folha = $("perfil");
  const caixa = folha.querySelector(".perfil-caixa");
  const previa = [folha.querySelector(".ramal-perfil-previa"), $("perfil-previa-cartao")].find(vis) ?? null;
  const cancelaresAVista = [...folha.querySelectorAll("button")].filter((b) => vis(b) && /^\s*Cancelar\s*$/i.test(b.textContent));
  return {
    titulo: $("perfil-titulo").textContent,
    janela: { w: innerWidth, h: innerHeight },
    caixa: bx(caixa),
    rolamento: folha.querySelector(".perfil-corpo").scrollHeight - folha.querySelector(".perfil-corpo").clientHeight,
    contatos: folha.querySelectorAll("#perfil-sala, #perfil-agenda, #perfil-receber").length,
    fim: bx(folha.querySelector(".perfil-fim")),
    corpo: bx(folha.querySelector(".perfil-corpo")),
    cabeca: bx(folha.querySelector(".perfil-cabeca")),
    fechar: bx($("perfil-cancelar")),
    fecharTexto: $("perfil-cancelar").textContent.replace(/\s+/g, " ").trim(),
    fecharNaCabeca: Boolean($("perfil-cancelar").closest(".perfil-cabeca")),
    salvar: bx($("perfil-salvar")),
    salvarTexto: $("perfil-salvar").textContent.trim(),
    nome: bx($("perfil-apelido")),
    previa: bx(previa),
    previaTexto: previa?.textContent ?? "",
    cancelares: cancelaresAVista.length,
  };
});

async function ensaiar(navegador, servidor, motor, perfis, largura, altura) {
  const onde = `${motor} ${largura}×${altura} (${perfis ? "com perfis" : "sem perfis"})`;
  const { pagina, contexto, erros } = await abrir(navegador, servidor, perfis, largura, altura);
  try {
    const m = await medir(pagina);
    assert.equal(m.contatos, 0, `${onde}: a agenda e as ligações não pertencem ao perfil`);
    assert.ok(m.fim.y >= m.corpo.b - 1, `${onde}: rodapé sobreposto aos campos`);
    assert.equal(m.titulo, "Editar meu perfil", `${onde}: o título da folha`);
    assert.ok(m.fechar && m.fecharNaCabeca && m.fecharTexto === "Fechar", `${onde}: «Fechar» não está no cabeçalho: ${JSON.stringify(m)}`);
    assert.equal(m.cancelares, 0, `${onde}: há um «Cancelar» à vista além do «Fechar»`);
    assert.ok(m.salvar && m.salvar.b <= m.caixa.b && m.salvar.b <= m.janela.h, `${onde}: o salvar não está à vista: ${JSON.stringify(m)}`);
    assert.ok(m.fechar.y >= 0 && m.fechar.r <= m.janela.w, `${onde}: «Fechar» sai da janela: ${JSON.stringify(m.fechar)}`);
    if (largura >= 900) {
      assert.equal(m.salvarTexto, perfis ? "Salvar neste servidor" : "Salvar perfil", `${onde}: o salvar`);
      assert.ok(m.caixa.w >= (perfis ? 1060 : 940) && m.caixa.w <= largura - 46, `${onde}: largura inesperada ${m.caixa.w}`);
      assert.ok(m.rolamento <= 1, `${onde}: o formulário precisa rolar ${m.rolamento}px`);
      const meioX = m.caixa.x + m.caixa.w / 2;
      const meioY = m.caixa.y + m.caixa.h / 2;
      assert.ok(Math.abs(meioX - m.janela.w / 2) <= 2 && Math.abs(meioY - m.janela.h / 2) <= 2, `${onde}: a caixa não está no meio: ${JSON.stringify(m.caixa)}`);
      assert.ok(m.fechar.r >= m.caixa.r - 40 && m.fechar.y <= m.caixa.y + 40, `${onde}: «Fechar» não está no canto de cima, à direita: ${JSON.stringify(m.fechar)}`);
      assert.ok(m.previa, `${onde}: sem a prévia do cartão`);
      assert.ok(m.nome, `${onde}: o campo do nome não está à vista`);
      assert.ok(m.previa.x >= m.nome.r, `${onde}: a prévia não está à direita dos campos: ${JSON.stringify({ previa: m.previa, nome: m.nome })}`);
      assert.ok(m.nome.b <= m.caixa.b, `${onde}: o campo do nome fica abaixo da caixa`);
      assert.match(m.previaTexto, /lia/, `${onde}: a prévia não mostra o nome de quem usa`);
    } else {
      assert.ok(m.previa && m.nome && m.previa.x >= m.nome.r, `${onde}: a prévia compacta precisa de uma coluna própria`);
      assert.ok(m.caixa.w <= m.janela.w && m.caixa.b <= m.janela.h, `${onde}: a folha passa da janela: ${JSON.stringify(m.caixa)}`);
    }

    // 4. «Fechar» é a saída de antes: sem mudança, fecha.
    await pagina.locator("#perfil-cancelar").click();
    await pagina.waitForFunction(() => $("perfil").hidden, null, { timeout: 3000 });
    // Com o nome mudado, pergunta; «Descartar» fecha sem salvar.
    await pagina.locator(".ramal-coluna .ramal-conta").click();
    await pagina.waitForFunction(() => !$("perfil").hidden);
    await pagina.locator("#perfil-apelido").fill("lia nova");
    await pagina.evaluate(() => { chamadas.length = 0; });
    await pagina.locator("#perfil-cancelar").click();
    await pagina.waitForTimeout(300);
    const pergunta = await pagina.evaluate(() => ({ aberta: !$("perfil").hidden, descartar: $("perfil-descartar").checkVisibility() }));
    assert.deepEqual(pergunta, { aberta: true, descartar: true }, `${onde}: com o nome mudado, «Fechar» não perguntou se descarta`);
    await pagina.locator("#perfil-descartar").click();
    await pagina.waitForFunction(() => $("perfil").hidden, null, { timeout: 3000 });
    const salvou = await pagina.evaluate(() => chamadas.filter(([cmd]) => /^escolher_apelido/.test(cmd)).length);
    assert.equal(salvou, 0, `${onde}: «Fechar» e «Descartar» salvaram o nome`);
    assert.deepEqual(erros, [], `${onde}: erros na página`);
    console.log(`ok ${onde}: caixa ${m.caixa.w}×${m.caixa.h}; Fechar ${m.fechar.x},${m.fechar.y}; prévia ${m.previa ? `${m.previa.x},${m.previa.y} ${m.previa.w}×${m.previa.h}` : "—"}`);
  } finally {
    await contexto.close();
  }
}

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const [nome, motor] of [["chromium", chromium], ["webkit", webkit]]) {
      const navegador = await motor().launch({ headless: true });
      try {
        for (const perfis of [false, true]) {
          for (const [largura, altura] of [[1280, 720], [1440, 900], [720, 480]]) await ensaiar(navegador, servidor, nome, perfis, largura, altura);
        }
      } finally {
        await navegador.close();
      }
    }
    console.log("perfil-como-o-prototipo: tudo certo");
  } finally {
    servidor.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
