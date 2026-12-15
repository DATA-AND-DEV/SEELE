// **Redimensionar a janela não deixa rolagem à toa** (2.0.7, moldura do Ramal).
//
// Pedido do Alexandre, 11/12: «mexer nas bordas do app deve sempre deixar ele
// agradável e sem scrolls desnecessários, como eu vi que tinha na sidebar». As
// bancadas de antes mediam tamanhos fixos; esta passa pelos intermediários e
// pelos dois lados de cada ponto em que a disposição muda (640/641 e 680/681
// de altura, 760/761, 800/801; 900/901, 1000/1001, 1040/1041, 1100/1101,
// 1240/1241, 1360/1361, 1366/1367, 1500/1501 de largura), do mínimo da janela
// (720 × 480, `tauri.conf.json`) a 1920 × 1080, indo e voltando em serpentina
// como quem arrasta a borda.
//
// UI real, IPC simulado, Chromium e WebKit; não é o app nativo (a prova no app
// fica em `implementacao-2.0.7/desktop-redimensionar/`). Duas cenas de dados
// fictícios, cada uma em chamada e fora, com banner e sem:
//   - LISTA CURTA: 1 servidor em Canais, 3 canais, 3 salas (duas ocupadas),
//     4 membros;
//   - LISTA LONGA: 12 servidores, 30 canais, 12 salas, 40 membros.
// Nas duas o servidor tem os perfis oficiais, e a coluna mostra «Perfis».
//
// Regras (o aceite do Leif, 11/12):
//   1. o documento e o corpo nunca rolam, em nenhum eixo;
//   2. nada rola de lado, e nada tem barra fixa (`overflow: scroll`);
//   3. nunca duas rolagens verticais uma dentro da outra;
//   4. lista curta: barra e coluna de canais não rolam em tamanho nenhum; a
//      faixa das salas não rola fora da moldura compacta (na compacta ela é,
//      por decisão de 1777, uma faixa de 66 px com a sala em que se está
//      primeiro); Membros não rola de 900 px de altura para cima (4 pessoas em
//      dois grupos pedem 375 px de coluna; abaixo disso a coluna é menor que a
//      lista e rolar é necessário). Em todo tamanho o último item de cada lista
//      chega à vista;
//   5. lista longa: cada lista rola só dentro dela, chega ao último item, e o
//      que é fixo da área (Início, perfil e as quatro abas, o título «Canais de texto»
//      e, até a 2.0.7, o operador; o título «Salas de voz», o título de Membros) continua à
//      vista com a lista no fim e no começo;
//   6. na moldura compacta o nome do servidor, os controles da chamada
//      (microfone, som, sair) e o campo de escrever ficam à vista, inteiros e
//      sem nada por cima; a compacta só vale abaixo de 720 px de altura (1280 ×
//      720, a menor medida do protótipo, fica como desenhada);
//   7. de volta ao tamanho de partida, a tela é a mesma de antes (nenhuma
//      gaveta aberta, nenhuma lista fora do lugar).
//
//   PLAYWRIGHT=<caminho> node apps/seele-app/bancada/redimensionar-sem-rolagem.cjs [--so=chromium|webkit] [--rapida]
//
// `--rapida` usa só os pontos de mudança (sem os passos intermediários).

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const engines = require("./playwright.cjs");

const rapida = process.argv.includes("--rapida");
const so = process.argv.find((a) => a.startsWith("--so="))?.slice(5);

const LARGURAS = rapida
  ? [720, 900, 901, 1040, 1041, 1240, 1241, 1366, 1367, 1920]
  : [720, 760, 820, 899, 900, 901, 960, 999, 1000, 1001, 1040, 1041, 1100, 1101, 1180, 1240, 1241, 1300, 1360, 1361, 1366, 1367, 1440, 1500, 1501, 1600, 1760, 1920];
const ALTURAS = rapida
  ? [480, 640, 641, 680, 681, 720, 800, 1080]
  : [480, 500, 501, 540, 560, 600, 601, 620, 640, 641, 660, 680, 681, 700, 720, 760, 761, 800, 801, 900, 1080];

// ------------------------------------------------------------------ as cenas

const pessoa = (id, nickname, extra = {}) => ({ id, nickname, signal: 90, sync_band: "Nominal", speaking: false, muted: false, total_isolation: false, is_self: false, ...extra });
const SALAS = ["Sala de estar", "Jogos", "Oficina", "Cinema", "Estudos", "Música", "Bastidores", "Rádio", "Mesa de RPG", "Varanda", "Cozinha", "Garagem"];
const CANAIS = ["avisos", "geral", "jogatina", "combinados", "fotos", "receitas", "filmes", "livros", "música", "trabalho", "estudos", "viagens", "bicicleta", "jardim", "oficina", "rpg", "cinema", "podcasts", "memes", "carona", "compras", "saúde", "pets", "futebol", "séries", "animes", "quadrinhos", "tecnologia", "idiomas", "arquivo"];
const APELIDOS = ["bruna", "caio", "teo", "davi", "nara", "íris", "olga", "pedro", "quim", "rosa", "sami", "tais", "ugo", "vera", "wil", "xana", "yara", "zeca", "ana", "beto", "cida", "dora", "edu", "fabi", "gil", "hugo", "ivo", "jade", "kaio", "luna", "mel", "noé", "otto", "pri", "rui", "sol", "tom", "uli", "val"];
const SERVIDORES = ["Oficina Aurora", "Rádio", "Cooperativa", "Clube do Livro", "Família", "Trabalho", "Ciclistas", "Jardim", "Vizinhos", "RPG de sábado", "Faculdade", "Futebol"];
const BANNER_SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="1500" height="500" viewBox="0 0 1500 500"><rect width="1500" height="500" fill="#bfe3f0"/><path d="M0 380 L300 220 L560 340 L860 160 L1180 330 L1500 200 L1500 500 L0 500Z" fill="#3d6b5a"/><circle cx="1220" cy="110" r="60" fill="#ffd27a"/></svg>';

function cena({ lista, chamada, banner }) {
  const longa = lista === "longa";
  const conectados = longa ? 10 : 4; // contando a Lia
  const membros = longa ? 40 : 4;
  const pessoas = [pessoa(1, "lia", { is_self: true, muted: true }), ...APELIDOS.slice(0, conectados - 1).map((n, i) => pessoa(i + 2, n))];
  const salas = SALAS.slice(0, longa ? 12 : 3).map((name, i) => ({
    id: i + 1, name, limit: 15, password_required: false, occupied_by_us: chamada && i === 0, channel: 1,
    people: i === 0 ? pessoas.slice(1, 3).concat(chamada ? [pessoas[0]] : []) : i === 1 ? pessoas.slice(3, longa ? 5 : 4) : [],
    sync: null,
  }));
  const r = retrato({
    server: "Oficina Aurora", nickname: "lia", me: 1, voice_rooms: salas, presentes: pessoas,
    channels: CANAIS.slice(0, longa ? 30 : 3).map((name, i) => ({ id: i + 1, name, open: i === 1 })),
    muted: true, fora_do_ar_revision: 1, carimbo: { sessao: 1, geracao: 1 },
    // Um servidor de verdade tem os perfis oficiais (desde a 0.19): a entrada
    // «Perfis» fica na coluna, abaixo dos canais. Sem ela a coluna da cena
    // tinha uma linha a menos que a do app, e a rolagem de 480 e 500 px de
    // altura só apareceu no app nativo.
    perfis_revision: 1,
  });
  if (banner) r.banner_do_servidor = { hash: "5b".repeat(32), tipo: "image/svg+xml", tamanho: BANNER_SVG.length };
  const agora = Math.floor(Date.now() / 1000);
  const textos = ["Boa! Entro na voz assim que terminar o jantar.", "Estou na Sala de estar, pode chegar.", "Sábado alguém leva uma extensão?", "Levo a extensão e o carregador extra.", "O caminho passa por baixo da ponte.", "Quando o guarda virar, é só atravessar."];
  const messages = textos.map((body, i) => ({ id: i + 1, channel: 2, author: i % 2 ? 2 : 1, author_nickname: i % 2 ? "bruna" : "lia", at_seconds: agora - 3600 + i * 300, body, own: i % 2 === 0, edited: false, attachment: null }));
  const tabela = respostas({ messages, snapshot: r });
  tabela.membros_fora_do_ar = APELIDOS.slice(conectados - 1, membros - 1).map((nickname, i) => ({ id: 100 + i, nickname }));
  tabela.sessoes = SERVIDORES.slice(0, longa ? 12 : 1).map((nome, i) => ({
    carimbo: { sessao: i + 1, geracao: 1 }, endereco: `fixture-${i + 1}`, nome, na_vista: i === 0, foco_de_voz: i === 0 && chamada,
    na_sala_de_voz: i === 0 && chamada ? "Sala de estar" : null, onde: "Outro", enlace: "online", encerrada: null, nao_lidas: i === 2 ? 4 : 0, mudou: false,
  }));
  tabela.fala_o_banner = true;
  tabela.banner_do_servidor = "data:image/svg+xml;base64," + Buffer.from(BANNER_SVG).toString("base64");
  return { r, tabela };
}

// ------------------------------------------------------------- as medidas (na página)

// Devolve as rolagens da tela, as caixas e o que a regra 6 olha.
function medir() {
  const AREAS = [["barra", ".ramal-trilha-pe"], ["canais", ".painel-canais"], ["salas", ".ramal-voz"], ["membros", ".painel-pessoas"], ["conversa", "#lista-mensagens"]];
  const areaDe = (el) => { for (const [n, s] of AREAS) if (el.closest(s)) return n; return "outra"; };
  const nome = (el) => (el.id ? "#" + el.id : el.tagName.toLowerCase() + (el.classList.length ? "." + [...el.classList].slice(0, 2).join(".") : ""));
  const visivel = (el) => { if (!el.getClientRects().length) return false; const cs = getComputedStyle(el); return cs.visibility !== "hidden" && cs.display !== "none"; };
  const raiz = document.getElementById("tela-sessao");
  const todos = [raiz, ...raiz.querySelectorAll("*")].filter(visivel);
  const rolam = [], lados = [], fixas = [], verticais = [];
  for (const el of todos) {
    const cs = getComputedStyle(el);
    const y = /auto|scroll|overlay/.test(cs.overflowY), x = /auto|scroll|overlay/.test(cs.overflowX);
    if (cs.overflowY === "scroll" || cs.overflowX === "scroll") fixas.push(nome(el));
    if (x && el.scrollWidth - el.clientWidth > 1) lados.push(`${nome(el)} (${el.scrollWidth - el.clientWidth} px)`);
    if (y && el.scrollHeight - el.clientHeight > 1) { verticais.push(el); rolam.push({ area: areaDe(el), el: nome(el), excesso: el.scrollHeight - el.clientHeight }); }
  }
  const aninhadas = [];
  for (const a of verticais) for (const b of verticais) if (a !== b && a.contains(b)) aninhadas.push(`${nome(a)} > ${nome(b)}`);
  const se = document.scrollingElement;
  const doc = { y: se.scrollHeight - se.clientHeight, x: se.scrollWidth - se.clientWidth, corpoY: document.body.scrollHeight - document.body.clientHeight, corpoX: document.body.scrollWidth - document.body.clientWidth };
  const compacta = getComputedStyle(raiz).getPropertyValue("--freq-cabeca-altura").trim() === "48px";
  // Regra 6: à vista, inteiro e sem nada por cima (o ponto do meio devolve o próprio controle).
  // `por` é o que pode estar por cima de propósito: o botão do menu do servidor
  // (`#menu-servidor-abrir`) é uma camada transparente sobre o cabeçalho inteiro
  // em todos os tamanhos, para o nome abrir o menu.
  const inteiro = (seletor, por) => {
    const el = document.querySelector(seletor);
    if (!el || !visivel(el)) return `${seletor}: fora da tela`;
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1 || r.left < -0.5 || r.top < -0.5 || r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5) return `${seletor}: cortado ${JSON.stringify([r.left, r.top, r.right, r.bottom].map(Math.round))}`;
    for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
      const cs = getComputedStyle(p);
      if (cs.overflow === "visible" && cs.overflowX === "visible" && cs.overflowY === "visible") continue;
      const c = p.getBoundingClientRect();
      if (r.left < c.left - 0.5 || r.right > c.right + 0.5 || r.top < c.top - 0.5 || r.bottom > c.bottom + 0.5) return `${seletor}: cortado por ${nome(p)}`;
    }
    const alvo = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    if (!alvo || !(el === alvo || el.contains(alvo) || (por && alvo.matches(por)))) return `${seletor}: coberto por ${alvo ? nome(alvo) : "nada"}`;
    return null;
  };
  const caixa = (s) => { const el = document.querySelector(s); if (!el || !visivel(el)) return null; const r = el.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map((n) => Math.round(n)); };
  return {
    doc, rolam, lados, fixas, aninhadas, compacta,
    caixas: { barra: caixa(".ramal-trilha-pe"), canais: caixa(".painel-canais"), salas: caixa(".ramal-voz"), membros: caixa(".painel-pessoas"), conversa: caixa("#lista-mensagens"), chamada: caixa("#painel-chamada") },
    inteiros: Object.fromEntries([
      ["#trilha-inicio"], [".ramal-trilha-perfil"], [".ramal-trilha-conversa"], [".linha-canais"], [".ramal-trilha-pessoas"], ["#trilha-configuracoes"],
      ["#tela-sessao .ramal-cabeca .canais-servidor-nome", "#menu-servidor-abrir"],
      // O microfone e o som de verdade (do núcleo) moram na faixa «Sua
      // chamada», em chamada e fora dela (2.0.7: o protótipo manda, e o bloco
      // do operador saiu da coluna de canais).
      ["#painel-chamada-controles #botao-mudo"], ["#painel-chamada-controles #botao-surdo"],
      // O × do operador vai para a faixa «Sua chamada» quando há chamada.
      ["#painel-chamada-controles #operador-sair"],
      ["#campo-mensagem"],
    ].map(([s, por]) => [s, inteiro(s, por)])),
  };
}

// Regra 5: leva cada lista longa ao fim e confere o último item e o que é fixo.
function aoFim() {
  const visivel = (el) => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
  const rolante = (el, ate) => { for (let p = el.parentElement; p && p !== ate.parentElement; p = p.parentElement) { const cs = getComputedStyle(p); if (/auto|scroll|overlay/.test(cs.overflowY) && p.scrollHeight > p.clientHeight + 1) return p; } return null; };
  const dentro = (el, caixa) => { const r = el.getBoundingClientRect(); return r.height > 0 && r.top >= caixa.top - 1 && r.bottom <= caixa.bottom + 1 && r.top >= -0.5 && r.bottom <= innerHeight + 0.5; };
  const LISTAS = [
    // As duas listas dividem uma só rolagem. Verificar o último servidor
    // no fim da coluna e também o último canal no fim da sua parte.
    ["canais-servidores", ".paineis", "#trilha-sessoes > li", ["#trilha-inicio", ".ramal-trilha-perfil", ".ramal-trilha-conversa", ".linha-canais", ".ramal-trilha-pessoas", "#trilha-configuracoes"]],
    ["canais", ".painel-canais", "#lista-linhas > li", [".canais-rolagem > .canais-cabeca"]],
    ["salas", ".ramal-voz", "#lista-voice_rooms > li", [".ramal-voz .canais-cabeca"]],
    ["membros", ".painel-pessoas", "#lista-roster li", ["#titulo-pessoas"]],
  ];
  const falhas = [];
  for (const [area, sel, ultimoSel, fixosSel] of LISTAS) {
    const aberta = document.getElementById("tela-sessao").dataset.canais === "abertos";
    if (area === "canais-servidores" && !aberta) continue;
    const caixaDaArea = document.querySelector(sel);
    if (!visivel(caixaDaArea)) continue;
    const ultimo = [...document.querySelectorAll(ultimoSel)].filter(visivel).at(-1);
    if (!visivel(ultimo)) { falhas.push(`${area}: último item fora da tela`); continue; }
    const r = rolante(ultimo, caixaDaArea);
    if (r) {
      if (area === "canais" && aberta) r.scrollTop += ultimo.getBoundingClientRect().bottom - r.getBoundingClientRect().bottom;
      else r.scrollTop = r.scrollHeight;
    }
    const vista = (r ?? caixaDaArea).getBoundingClientRect();
    if (!dentro(ultimo, vista)) falhas.push(`${area}: o último item não chega à vista com a lista no fim`);
    else {
      const u = ultimo.getBoundingClientRect();
      const alvo = document.elementFromPoint(u.left + Math.min(20, u.width / 2), u.top + Math.min(10, u.height / 2));
      if (!alvo || !(ultimo === alvo || ultimo.contains(alvo))) falhas.push(`${area}: o último item fica coberto`);
    }
    // O fixo fica à vista com a lista no fim e de volta no começo.
    const daArea = caixaDaArea.getBoundingClientRect();
    for (const ponta of ["no fim", "no começo"]) {
      if (ponta === "no começo" && r) r.scrollTop = 0;
      for (const f of fixosSel) {
        const el = document.querySelector(f);
        if (!visivel(el)) {
          if (area === "canais-servidores") falhas.push(`${area}: «${f}» sumiu da navegação`);
          continue;
        }
        const fr = el.getBoundingClientRect();
        const ok = fr.top >= daArea.top - 1 && fr.bottom <= daArea.bottom + 1 && fr.bottom <= innerHeight + 0.5 && fr.top >= -0.5;
        const alvo = ok && document.elementFromPoint(fr.left + fr.width / 2, fr.top + Math.min(fr.height / 2, 12));
        if (!ok || !alvo || !(el === alvo || el.contains(alvo) || alvo.contains(el))) falhas.push(`${area}: «${f}» sai da vista com a lista ${ponta}`);
      }
    }
    if (r) r.scrollTop = 0;
  }
  return falhas;
}

// A tela, para a regra 7.
function retratoDaTela() {
  const t = document.getElementById("tela-sessao");
  const caixa = (s) => { const el = document.querySelector(s); if (!el || !el.getClientRects().length) return null; const r = el.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(Math.round).join(","); };
  const topo = (s) => document.querySelector(s)?.scrollTop ?? null;
  return JSON.stringify({
    canais: t.dataset.canais ?? null, pessoas: t.dataset.pessoas ?? null,
    caixas: [".ramal-trilha-pe", ".ramal-servidores", ".ramal-cabeca", ".ramal-voz", "#painel-chamada", ".painel-canais", ".painel-linha", ".painel-pessoas", "#form-mensagem"].map(caixa),
    rolagens: [".ramal-trilha-pe", ".canais-rolagem", ".ramal-voz", "#lista-roster"].map(topo),
  });
}

// -------------------------------------------------------------------- a volta

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const falhas = [];
  let medidas = 0;
  try {
    for (const motor of ["chromium", "webkit"]) {
      if (so && so !== motor) continue;
      const browser = await engines[motor]().launch({ headless: true });
      try {
        for (const lista of ["curta", "longa"]) for (const chamada of [true, false]) for (const banner of [true, false]) {
          const nomeDaCena = `${motor} ${lista}${chamada ? " em chamada" : " fora"}${banner ? " com banner" : " sem banner"}`;
          const { r, tabela } = cena({ lista, chamada, banner });
          const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
          const erros = [];
          page.on("pageerror", (e) => erros.push(e.message));
          await page.addInitScript((tabela) => {
            window.table = tabela;
            window.__TAURI__ = {
              core: { invoke: async (cmd) => (Object.hasOwn(tabela, cmd) ? tabela[cmd] : null) },
              event: { listen: async () => () => {} },
              window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
            };
          }, tabela);
          await page.goto(`http://127.0.0.1:${server.address().port}/`);
          await page.waitForFunction(() => typeof window.desenhar === "function");
          await page.evaluate(async (r) => {
            for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
            document.getElementById("tela-sessao").hidden = false;
            window.desenhar(r);
            await recarregarSessoes();
            porNaVista(window.table.sessoes[0].carimbo);
            window.desenhar(r);
            await sincronizarMensagens(99);
          }, r);
          await page.waitForTimeout(300);
          assert.equal(await page.locator('#tela-sessao[data-moldura="ramal"]').count(), 1, `${nomeDaCena}: a moldura do Ramal não está na tela`);
          const partida = await page.evaluate(retratoDaTela);
          // Ida (diminuindo a altura) e volta (aumentando), cada linha em serpentina.
          const caminho = [];
          const alturas = [...ALTURAS].reverse().concat(ALTURAS.slice(1));
          alturas.forEach((h, i) => (i % 2 ? [...LARGURAS].reverse() : LARGURAS).forEach((w) => caminho.push([w, h])));
          for (const [w, h] of caminho) {
            await page.setViewportSize({ width: w, height: h });
            await page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
            const m = await page.evaluate(medir);
            medidas++;
            const onde = `${nomeDaCena} ${w}×${h}`;
            if (m.doc.y > 0 || m.doc.x > 0 || m.doc.corpoY > 0 || m.doc.corpoX > 0) falhas.push(`${onde}: a janela inteira rola ${JSON.stringify(m.doc)}`);
            if (m.lados.length) falhas.push(`${onde}: rola de lado: ${m.lados.join(", ")}`);
            if (m.fixas.length) falhas.push(`${onde}: barra fixa: ${m.fixas.join(", ")}`);
            if (m.aninhadas.length) falhas.push(`${onde}: rolagens aninhadas: ${m.aninhadas.join(", ")}`);
            if (m.compacta && h >= 720) falhas.push(`${onde}: moldura compacta a 720 px ou mais`);
            if (lista === "curta") {
              for (const rol of m.rolam) {
                if (rol.area === "conversa" || rol.area === "outra") continue;
                if (rol.area === "salas" && m.compacta) continue;
                if (rol.area === "membros" && h < 900) continue;
                falhas.push(`${onde}: lista curta e ${rol.area} rola ${rol.excesso} px (${rol.el})`);
              }
            }
            for (const f of await page.evaluate(aoFim)) falhas.push(`${onde}: ${f}`);
            if (m.compacta) for (const [s, f] of Object.entries(m.inteiros)) {
              if (!f) continue;
              if (!chamada && s === "#painel-chamada-controles #operador-sair") continue;
              falhas.push(`${onde}: compacta: ${f}`);
            }
            // Os servidores saíram da coluna fixa. Abrir Canais também na
            // janela larga e medir as listas curtas e longas nas duas pontas.
            if ([720, 900, 1240, 1920].includes(w) && [480, 800].includes(h)) {
              for (const [abrir, fechar] of [["alternarCanais(true)", "alternarCanais(false)"], ["alternarPessoas(true)", "alternarPessoas(false)"]]) {
                await page.evaluate(abrir);
                await page.waitForTimeout(50);
                const g = await page.evaluate(medir);
                if (g.doc.y > 0 || g.doc.x > 0) falhas.push(`${onde}: gaveta ${abrir}: a janela inteira rola`);
                if (g.lados.length) falhas.push(`${onde}: gaveta ${abrir}: rola de lado: ${g.lados.join(", ")}`);
                if (g.aninhadas.length) falhas.push(`${onde}: gaveta ${abrir}: rolagens aninhadas: ${g.aninhadas.join(", ")}`);
                for (const f of await page.evaluate(aoFim)) if (f.startsWith(abrir.includes("Canais") ? "canais" : "membros")) falhas.push(`${onde}: gaveta ${abrir}: ${f}`);
                await page.evaluate(fechar);
                await page.waitForTimeout(50);
              }
            }
          }
          await page.setViewportSize({ width: 1280, height: 800 });
          await page.waitForTimeout(150);
          const volta = await page.evaluate(retratoDaTela);
          if (volta !== partida) falhas.push(`${nomeDaCena}: de volta a 1280×800 a tela não é a mesma\n  antes  ${partida}\n  depois ${volta}`);
          if (erros.length) falhas.push(`${nomeDaCena}: erros na página: ${[...new Set(erros)].join(" | ")}`);
          await page.close();
        }
      } finally {
        await browser.close();
      }
    }
  } finally {
    server.close();
  }
  if (falhas.length) {
    // Agrupa por defeito: a mesma frase em vários tamanhos vira uma linha só.
    const grupos = new Map();
    for (const f of falhas) {
      const m = f.match(/^(\S+ .+?) (\d+)×(\d+): (.*)$/s);
      const chave = m ? `${m[1]}: ${m[4].replace(/\d+ px/g, "N px")}` : f;
      if (!grupos.has(chave)) grupos.set(chave, []);
      if (m) grupos.get(chave).push(`${m[2]}×${m[3]}`);
    }
    for (const [chave, onde] of grupos) console.error(`FALHA ${chave}${onde.length ? `  [${onde.length}: ${onde.slice(0, 8).join(" ")}${onde.length > 8 ? " …" : ""}]` : ""}`);
    console.error(`redimensionar-sem-rolagem: ${falhas.length} falha(s) em ${medidas} medidas`);
    process.exit(1);
  }
  console.log(`redimensionar-sem-rolagem: ${medidas} medidas (${LARGURAS.length} larguras × ${ALTURAS.length * 2 - 1} alturas, ida e volta, 8 cenas por motor): documento sem rolagem, nada de lado, nenhuma rolagem aninhada, lista curta sem rolagem, lista longa até o fim com o fixo à vista, compacta inteira, a volta igual à partida`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
