// **Sair, microfone e som pelo teclado, em toda cena e largura** (2.0.7,
// marco 5, item 2; revisão da Hild em `8ae9b669`: «a 720 × 480 o ícone "Sair
// da sala" fica fora do ciclo do Tab; a 1280, com tela, câmera ou muita gente,
// 35 Tabs não chegaram ao Sair»).
//
// Em cada cena da sessão no Ramal — fora da chamada, chamada recolhida, com a
// tela de alguém, sem tela, com a câmera de alguém, com muita gente, painel
// ampliado, Pessoas aberto, tela cheia, folha do perfil e transmissão própria
// nas três medidas de janela do produto, 720 × 480,
// 1280 × 720 e 1440 × 900, no Chromium e no WebKit, a bancada anda o ciclo do
// Tab inteiro (pela identidade de cada elemento, não pelo nome: a ≤ 900 px há
// dois botões chamados «Pessoas», e um ciclo contado pelo nome fecha cedo) e
// exige que:
//
//  1. «Sair da sala», o microfone e o som da barra de baixo estejam no ciclo, à vista, com o anel de foco (contorno
//     de 2 px ou mais);
//  2. nenhuma parada do ciclo seja invisível;
//  3. na **tela cheia**, onde a barra some (como no protótipo), o ciclo do Tab
//     seja só «Sair da tela cheia» (antes passava por 17 controles da trilha e
//     dos canais, escondidos atrás da imagem), o Enter saia dela, e então o
//     ciclo volte a ter os três;
//  4. na **folha do perfil**, aberta pelo teclado («Seu perfil» na trilha), o
//     Tab chegue a «Fechar» sem sair da folha, o Enter a feche (a mesma saída
//     de antes), o foco volte a «Seu perfil», e o ciclo volte a ter os três.
//  5. Cada chave tem ícone ou nome visível. A saída mantém a palavra e a
//     fileira cabe inteira mesmo com a troca de tela disponível.
//
// No WebKit do macOS o Tab sozinho pula botões (como o Safari sem o «Teclado
// completo» do sistema); a bancada usa Option+Tab, que anda por todos.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/teclado-da-chamada.cjs

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium, webkit } = require("./playwright.cjs");

const pessoa = (id, nickname, extra = {}) => ({
  id, nickname, signal: 90, sync_band: "Nominal", speaking: false, muted: false,
  total_isolation: false, is_self: false, ...extra,
});

/** A sessão da revisão: «Oficina Aurora», três salas, três canais, lia na Sala de estar. */
function montar({ chamada, tela, propria }) {
  const pessoas = [pessoa(1, "lia", { is_self: true, muted: true }), pessoa(2, "bruna"), pessoa(3, "caio"), pessoa(4, "teo")];
  const salas = ["Sala de estar", "Jogos", "Oficina"].map((name, i) => ({
    id: i + 1, name, limit: 15, password_required: false, occupied_by_us: chamada && i === 0, channel: 1,
    people: i === 0 ? pessoas.slice(1, 3).concat(chamada ? [pessoas[0]] : []) : i === 1 ? pessoas.slice(3, 4) : [],
    sync: null,
  }));
  const R = retrato({
    server: "Oficina Aurora", nickname: "lia", me: 1, voice_rooms: salas, presentes: pessoas,
    channels: ["avisos", "geral", "jogatina"].map((name, i) => ({ id: i + 1, name, open: i === 1 })),
    muted: true, fora_do_ar_revision: 1, icon_revision: 0, carimbo: { sessao: 1, geracao: 1 },
  });
  if (tela && chamada) {
    R.tela = { tela: 5, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null };
    R.transmissoes = [{ tela: 5, de: 2, e_minha: false, espectadores: 2, parada: null, assistida: true }];
  }
  if (propria) {
    R.minha_transmissao = { tela: 5, de: 1, e_minha: true, espectadores: 2, parada: null, pedido: null, codificador: "VideoToolbox" };
    R.transmissoes = [{ ...R.minha_transmissao, assistida: false }];
  }
  const agora = Math.floor(Date.now() / 1000);
  const messages = ["Estou na Sala de estar, pode chegar.", "Levo a extensão e o carregador extra."].map((body, i) => ({
    id: i + 1, channel: 2, author: i % 2 ? 2 : 1, author_nickname: i % 2 ? "bruna" : "lia",
    at_seconds: agora - 600 + i * 60, body, own: i % 2 === 0, edited: false, attachment: null,
  }));
  const tabela = respostas({ messages, snapshot: R, microfones: [], saidas: [] });
  tabela.membros_fora_do_ar = [];
  tabela.sessoes = [{
    carimbo: { sessao: 1, geracao: 1 }, endereco: "fixture-1", nome: "Oficina Aurora", na_vista: true,
    foco_de_voz: chamada, na_sala_de_voz: chamada ? "Sala de estar" : null, onde: "Outro",
    enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
  }];
  return { R, tabela };
}

const CENAS = [
  { nome: "fora da chamada", chamada: false },
  { nome: "chamada recolhida", chamada: true },
  { nome: "com a tela de alguém", chamada: true, tela: true, grade: true },
  { nome: "sem tela", chamada: true, grade: true },
  { nome: "com a câmera de alguém", chamada: true, tela: true, grade: true, camera: true },
  { nome: "com muita gente", chamada: true, tela: true, grade: true, muita: true },
  { nome: "painel ampliado", chamada: true, tela: true, grade: true, clique: ".ramal-sala-ampliar" },
  { nome: "Pessoas aberto", chamada: true, pessoas: true, clique: [".trilha .ramal-trilha-pessoas", ".linha-pessoas"] },
  { nome: "tela cheia", chamada: true, tela: true, grade: true, cheia: true },
  { nome: "folha do perfil", chamada: true, tela: true, grade: true, perfil: true },
  { nome: "compartilhando a própria tela", chamada: true, propria: true },
];
const TAMANHOS = [[720, 480], [1280, 720], [1440, 900]];
// A barra de baixo do Ramal é a `#painel-chamada`; a do operador, a de antes.
// Vale a que estiver no ciclo.
const ALVOS = {
  sair: "#painel-chamada-sair, #operador-sair",
  microfone: "#painel-chamada-mudo, #botao-mudo",
  som: "#painel-chamada-surdo, #botao-surdo",
};

async function abrir(navegador, servidor, cena, largura, altura) {
  const { R, tabela } = montar(cena);
  const contexto = await navegador.newContext({ viewport: { width: largura, height: altura } });
  const pagina = await contexto.newPage();
  const erros = [];
  pagina.on("pageerror", (e) => erros.push(e.message));
  await pagina.addInitScript((tabela) => {
    window.table = tabela;
    window.ouvintes = [];
    window.__TAURI__ = {
      core: { invoke: async (cmd) => (Object.hasOwn(tabela, cmd) ? tabela[cmd] : null) },
      event: { listen: async (nome, fn) => { if (nome === "seele://event") ouvintes.push(fn); return () => {}; } },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
    window.emitir = (evento) => { for (const fn of ouvintes) fn({ event: "seele://event", id: 0, payload: evento }); };
  }, tabela);
  await pagina.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await pagina.waitForFunction(() => typeof window.desenhar === "function");
  await pagina.evaluate(async (r) => {
    for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
    if (typeof recarregarSessoes === "function") await recarregarSessoes();
    if (typeof porNaVista === "function") porNaVista(table.sessoes[0].carimbo);
    desenhar(r);
    if (typeof sincronizarMensagens === "function") await sincronizarMensagens(99);
  }, R);
  if (cena.tela) {
    // A tela de bruna, codificada aqui e entregue como o núcleo entrega.
    await pagina.evaluate(() => {
      const c = document.createElement("canvas"); c.width = 1280; c.height = 720;
      const g = c.getContext("2d");
      let n = 0, chave = true;
      const pintar = () => { g.fillStyle = "#3a3560"; g.fillRect(0, 0, 1280, 720); g.fillStyle = "#fff"; g.fillRect(60 + (n % 60) * 10, 600, 60, 60); };
      const cod = new VideoEncoder({
        output: (p) => { const b = new Uint8Array(p.byteLength); p.copyTo(b); let t = ""; for (let i = 0; i < b.length; i += 1) t += String.fromCharCode(b[i]); emitir({ ScreenFrame: { screen: 5, key: p.type === "key", data: btoa(t) } }); },
        error: (e) => console.error(e),
      });
      cod.configure({ codec: "avc1.42001f", width: 1280, height: 720, bitrate: 1_500_000, framerate: 15, avc: { format: "annexb" } });
      emitir({ ScreenOpened: { screen: 5, width: 1280, height: 720, source: "monitor" } });
      setInterval(() => { pintar(); if (cod.encodeQueueSize > 4) return; const q = new VideoFrame(c, { timestamp: n * 66_666 }); cod.encode(q, { keyFrame: chave || n % 45 === 0 }); chave = false; q.close(); n += 1; }, 66);
    });
  }
  if (cena.muita) {
    await pagina.evaluate(() => {
      const sala = table.snapshot.voice_rooms[0];
      ["Constantina das Neves", "Bartolomeu do Cais", "Aparecida da Ponte Longa", "Teodora Margarida", "Sebastião do Farol", "Benedita do Moinho", "Floriano das Hortas", "Querubina do Vale", "Hipólito da Serra"].forEach((nickname, i) => {
        const p = { id: 50 + i, nickname, signal: 90, sync_band: "Nominal", speaking: false, muted: false, total_isolation: false, is_self: false };
        sala.people.push(p); table.snapshot.presentes.push(p);
      });
      desenhar(table.snapshot);
    });
  }
  if (cena.grade) await pagina.evaluate(async () => { await Promise.race([abrirChamada(), new Promise((r) => setTimeout(r, 1500))]); });
  if (cena.tela) await pagina.waitForFunction(() => $("palco-imagem")?.width === 1280, null, { timeout: 15000 });
  if (cena.camera) {
    // A câmera de caio, como a revisão montou: a transmissão e a abertura dela.
    await pagina.evaluate(async () => {
      const snap = table.snapshot;
      snap.transmissoes = [...(snap.transmissoes || []), { tela: 7, de: 3, e_minha: false, espectadores: 0, parada: null, assistida: false }];
      emitir({ ScreenOpened: { screen: 7, width: 640, height: 480, source: "camera" } });
      desenhar(snap);
      await atualizarChamada();
    });
  }
  if (cena.clique) {
    for (const seletor of [].concat(cena.clique)) {
      const alvo = pagina.locator(seletor).first();
      if (await alvo.isVisible()) { await alvo.click(); break; }
    }
  }
  if (cena.cheia) {
    const botao = pagina.locator("#palco-cheia");
    if (await botao.isVisible()) await botao.click();
    else await pagina.evaluate(() => trocarCinema(true));
    await pagina.waitForFunction(() => document.body.dataset.cinema === "sim");
  }
  if (cena.perfil) {
    // Pelo teclado, como a pessoa abre: o foco no «Seu perfil» da trilha, e o Enter.
    await pagina.locator(".ramal-coluna .ramal-conta").focus();
    await pagina.keyboard.press("Enter");
    await pagina.waitForFunction(() => !$("perfil").hidden);
  }
  await pagina.waitForTimeout(500);
  return { pagina, contexto, erros };
}

/**
 * Anda o ciclo do Tab do começo da página até voltar ao primeiro elemento (ou
 * `limite` paradas). Cada elemento ganha um número na primeira vez que recebe
 * o foco; o ciclo fecha quando um número se repete.
 */
async function andarOCiclo(pagina, TAB, limite = 160) {
  await pagina.evaluate(() => { document.activeElement?.blur?.(); window.vezDoTeclado = (window.vezDoTeclado ?? 0) + 1; });
  const paradas = [];
  for (let i = 1; i <= limite; i += 1) {
    await pagina.keyboard.press(TAB);
    const p = await pagina.evaluate((alvos) => {
      const el = document.activeElement;
      if (!el || el === document.body || el === document.documentElement) return null;
      if (el.dataset.tecladoVez !== String(vezDoTeclado)) {
        el.dataset.tecladoVez = String(vezDoTeclado);
        el.dataset.tecladoN = String((window.contaDoTeclado = (window.contaDoTeclado ?? 0) + 1));
      }
      const cs = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      const visivel = el.checkVisibility({ visibilityProperty: true }) && r.width >= 1 && r.height >= 1
        && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;
      const qual = Object.entries(alvos).find(([, seletor]) => el.matches(seletor))?.[0] ?? null;
      return {
        n: el.dataset.tecladoN,
        qual,
        nome: (el.getAttribute("aria-label") || el.innerText || el.title || el.id || el.className || "").replace(/\s+/g, " ").trim().slice(0, 40),
        visivel,
        anel: cs.outlineStyle !== "none" && parseFloat(cs.outlineWidth) >= 2,
        id: el.id,
        classe: typeof el.className === "string" ? el.className : "",
      };
    }, { ...ALVOS, fechar: ".ramal-perfil-fechar", sairDaCheia: "#palco-sair-desktop" });
    if (!p) continue;
    if (paradas.some((q) => q.n === p.n)) break;
    paradas.push({ ...p, vez: i });
  }
  return paradas;
}

function exigirOsTres(onde, paradas) {
  for (const qual of Object.keys(ALVOS)) {
    const p = paradas.find((q) => q.qual === qual);
    assert.ok(p, `${onde}: ${qual} fora do ciclo do Tab (${paradas.length} paradas: ${paradas.map((q) => q.nome).join(" | ")})`);
    assert.ok(p.visivel, `${onde}: ${qual} recebe o foco fora da vista`);
    assert.ok(p.anel, `${onde}: ${qual} recebe o foco sem anel visível`);
  }
  const invisiveis = paradas.filter((q) => !q.visivel);
  assert.deepEqual(invisiveis.map((q) => q.nome), [], `${onde}: paradas do Tab fora da vista`);
}

// A chave sozinha informa o estado, mas não o que ela liga. Na janela
// estreita, cada controle sem a palavra precisa do próprio desenho.
async function conferirFaixa(pagina, onde) {
  const faixa = await pagina.locator("#painel-chamada-controles").evaluate(no => {
    const botoes = [...no.querySelectorAll("button")].filter(b => b.offsetWidth);
    const identidade = b => {
      const svg = b.querySelector("svg");
      if (!svg || getComputedStyle(svg).opacity !== "1" || getComputedStyle(svg).visibility !== "visible") return null;
      const r = svg.getBoundingClientRect();
      const alvo = b.getBoundingClientRect();
      if (r.width < 16 || r.height < 16 || r.left < alvo.left || r.right > alvo.right) return null;
      if (!b.getAttribute("aria-label") || !b.contains(document.elementFromPoint(r.left + r.width/2, r.top + r.height/2))) return null;
      return svg.innerHTML;
    };
    const chaves = botoes.filter(b => !b.hasAttribute("data-perigo") && b.id !== "operador-trocar-tela");
    const sair = botoes.find(b => b.id === "operador-sair" || b.id === "painel-chamada-sair");
    return {
      chaves: chaves.map(identidade),
      saida: sair && identidade(sair) && sair.getAttribute("aria-label"),
      largura: no.scrollWidth - no.clientWidth,
    };
  });
  assert.equal(faixa.chaves.length, 4, onde);
  assert.ok(faixa.chaves.every(Boolean), `${onde}: interruptor sem nome nem desenho visível`);
  assert.equal(new Set(faixa.chaves).size, 4, `${onde}: interruptores iguais`);
  assert.ok(/^Sair da (sala|chamada)$/.test(faixa.saida), `${onde}: saída sem texto`);
  assert.ok(faixa.largura <= 1, `${onde}: faixa ultrapassa a largura em ${faixa.largura} px`);
}

async function ensaiar(navegador, servidor, motor, cena, largura, altura, relatorio) {
  const onde = `${motor} ${largura}×${altura} (${cena.nome})`;
  const TAB = motor === "webkit" ? "Alt+Tab" : "Tab";
  const { pagina, contexto, erros } = await abrir(navegador, servidor, cena, largura, altura);
  try {
    if (cena.cheia) {
      const paradas = await andarOCiclo(pagina, TAB, 30);
      const sair = paradas.find((q) => q.qual === "sairDaCheia");
      assert.ok(sair, `${onde}: o Tab não chega a «Sair da tela cheia» (${paradas.map((q) => q.nome).join(" | ")})`);
      assert.ok(sair.visivel && sair.anel, `${onde}: o foco em «Sair da tela cheia» não se vê: ${JSON.stringify(sair)}`);
      const atras = paradas.filter((q) => q.qual !== "sairDaCheia").map((q) => q.nome);
      assert.deepEqual(atras, [], `${onde}: na tela cheia o Tab passa por controles escondidos atrás da imagem`);
      await pagina.locator("#palco-sair-desktop").focus();
      await pagina.keyboard.press("Enter");
      await pagina.waitForFunction(() => document.body.dataset.cinema !== "sim");
      await pagina.waitForTimeout(300);
      relatorio.push(`${onde}: «Sair da tela cheia» na parada ${sair.vez}`);
    }
    if (cena.perfil) {
      const paradas = await andarOCiclo(pagina, TAB, 60);
      const fechar = paradas.find((q) => q.qual === "fechar");
      assert.ok(fechar, `${onde}: o Tab não chega a «Fechar» na folha do perfil (${paradas.map((q) => q.nome).join(" | ")})`);
      assert.ok(fechar.visivel && fechar.anel, `${onde}: o foco em «Fechar» não se vê: ${JSON.stringify(fechar)}`);
      assert.ok(paradas.every((q) => q.qual !== "sair"), `${onde}: o Tab sai da folha do perfil e chega à barra por trás dela`);
      await pagina.locator(".ramal-perfil-fechar, #perfil-cancelar").first().focus();
      await pagina.keyboard.press("Enter");
      await pagina.waitForFunction(() => $("perfil").hidden);
      await pagina.waitForTimeout(300);
      const volta = await pagina.evaluate(() => document.activeElement?.className ?? "");
      assert.ok(/\bramal-conta\b/.test(volta), `${onde}: ao fechar a folha o foco não voltou a «Seu perfil»: ${volta}`);
      relatorio.push(`${onde}: «Fechar» na parada ${fechar.vez}`);
    }
    if (cena.pessoas) {
      const lista = pagina.locator("#ramal-pessoas");
      assert.ok(await lista.isVisible(), onde);
      for (let i = 0; i < 8; i++) {
        await pagina.keyboard.press(TAB);
        assert.ok(await lista.evaluate(no => no.contains(document.activeElement)), onde);
      }
      await pagina.keyboard.press("Escape");
      assert.ok(await lista.isHidden(), onde);
      assert.ok(await pagina.locator(".ramal-trilha-pessoas:focus").count(), onde);
    }
    const paradas = await andarOCiclo(pagina, TAB);
    if (!cena.chamada) {
      assert.equal(await pagina.locator("#painel-chamada").isVisible(), false, onde);
      assert.deepEqual(paradas.filter(p => p.qual in ALVOS || !p.visivel), [], onde);
      assert.deepEqual(erros, [], onde);
      relatorio.push(onde + ": sem paradas de voz");
      return;
    }
    exigirOsTres(onde, paradas);
    if (cena.propria) {
      assert.ok(await pagina.locator("#operador-trocar-tela").isVisible(), `${onde}: falta a troca de tela`);
    }
    await conferirFaixa(pagina, onde);
    const vez = (qual) => paradas.find((q) => q.qual === qual).vez;
    relatorio.push(`${onde}: ciclo de ${paradas.length}; sair ${vez("sair")}, microfone ${vez("microfone")}, som ${vez("som")}`);
    assert.deepEqual(erros, [], `${onde}: erros na página`);
  } finally {
    await contexto.close();
  }
}

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const relatorio = [];
  try {
    for (const [nome, motor] of [["chromium", chromium], ["webkit", webkit]]) {
      const navegador = await motor().launch({ headless: true });
      try {
        for (const cena of CENAS) for (const [largura, altura] of TAMANHOS) await ensaiar(navegador, servidor, nome, cena, largura, altura, relatorio);
      } finally {
        await navegador.close();
      }
    }
    for (const linha of relatorio) console.log(`ok ${linha}`);
    console.log("teclado-da-chamada: tudo certo");
  } finally {
    servidor.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
