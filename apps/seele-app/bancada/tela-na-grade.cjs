// A tela compartilhada como um quadro da grade da chamada (protótipo aprovado
// da 2.0, `Room.tsx`; pedido do dono em 03/12/2026: «como no protótipo»). Com o
// HTML, o CSS e os scripts reais; só a ponte nativa é simulada, no molde de
// `proporcao-tela-cheia.cjs`.
//
// # O que ela mede
//
// 1. **A tela é um quadro da grade**, o primeiro, do mesmo tamanho dos cartões
//    das pessoas (no computador e na página do navegador), com o rótulo «Tela
//    de Bia». Com 1, 2, 4 e 9 pessoas.
// 2. **Ampliar continua possível, do jeito do protótipo**: «Ver tela» amplia o
//    quadro dentro da chamada (os outros vão para a faixa à direita) e vira
//    «Ver todos na sala»; um clique na imagem amplia e outro volta; o Escape
//    volta à grade **sem fechar a chamada**; o duplo clique (tela cheia) não
//    deixa o quadro ampliado por baixo.
// 3. **Duas telas ao mesmo tempo**: a que não está na imagem vira um quadro
//    próprio («Lia · Ao vivo», VER TELA), e o VER TELA pede a troca ao Rust —
//    largar a de agora e assistir a outra —, como a fileira do palco fazia.
// 4. **No celular** (390 × 844) as telas ocupam as duas colunas, o «Ver tela»
//    de ampliar na grade não aparece, e um toque na imagem abre a tela cheia
//    (o visualizador do protótipo, `celular-tela`).
// 5. Sem transmissão, nenhum quadro de tela.
//
// **No painel da sala do Ramal** (2.0.7, marco 4; a janela de 1440 × 900 desta
// bancada) o desenho é o do protótipo: a tela é o palco, com a largura do
// painel, no alto, e as pessoas são a fila de nomes embaixo dele. Lá se mede
// isso no lugar do «tamanho de um cartão»; o «Ampliar» é o do cabeçalho do
// painel, e o «Ver tela» do quadro não aparece (o palco já é o destaque).
//
// Rodar:  node apps/seele-app/bancada/tela-na-grade.cjs

const assert = require('node:assert/strict');
const { servir, respostas, retrato } = require('./telas.cjs');
const { chromium } = require('./playwright.cjs');

const NOMES = ['Alex', 'Bia', 'Ravi', 'Teo', 'Lia', 'Nina', 'Caio', 'Duda', 'Gabi'];
const pessoa = (id, nickname, extra = {}) => ({
  id, nickname, speaking: false, muted: false, total_isolation: false,
  signal: 92, sync_band: 'Nominal', is_self: false, ...extra,
});

/** A sala com `n` pessoas e `telas` transmissões alheias (a de Bia assistida). */
function sala(n, telas) {
  const people = NOMES.slice(0, n).map((nome, i) => pessoa(i + 1, nome, { is_self: i === 0 }));
  const transmissoes = [];
  if (telas >= 1) transmissoes.push({ tela: 5, de: 2, e_minha: false, espectadores: n - 1, parada: null, assistida: true });
  if (telas >= 2) transmissoes.push({ tela: 6, de: 5, e_minha: false, espectadores: 0, parada: null, assistida: false });
  return retrato({
    voice_rooms: [{ id: 1, name: 'Sala de jogos', limit: 12, password_required: false, occupied_by_us: true, channel: 1, people, sync: null }],
    presentes: people,
    tela: telas >= 1 ? { tela: 5, de: 2, e_minha: false, espectadores: n - 1, parada: null, pedido: null } : null,
    transmissoes,
  });
}

async function abrir(navegador, servidor, { casca = null, n, telas, celular = false }) {
  const contexto = await navegador.newContext({
    viewport: celular ? { width: 390, height: 844 } : { width: 1440, height: 900 },
    hasTouch: celular, isMobile: celular,
  });
  const pagina = await contexto.newPage();
  const erros = [];
  pagina.on('pageerror', (e) => erros.push(e.message));
  const r = sala(n, telas);
  await pagina.addInitScript(({ tabela, casca }) => {
    if (casca) {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = casca;
        o.disconnect();
      }).observe(document, { childList: true, subtree: true });
    }
    window.testTable = tabela;
    window.chamadas = [];
    window.__TAURI__ = {
      core: { invoke: async (cmd, args) => { chamadas.push([cmd, args ?? null]); return testTable[cmd] ?? null; } },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, { tabela: respostas({ snapshot: r, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }), casca });
  await pagina.goto(`http://127.0.0.1:${servidor.address().port}`);
  await pagina.waitForTimeout(300);
  await pagina.evaluate(async ({ r, telas }) => {
    for (const s of document.querySelectorAll('section.tela')) s.hidden = true;
    $('tela-boot').hidden = true;
    $('tela-sessao').hidden = false;
    desenhar(r);
    await abrirChamada();
    if (telas > 0) {
      // A abertura do fluxo, como o Rust a mandaria: o tipo e a imagem.
      telaEmCurso = 5;
      tiposDasTransmissoes.set(5, 'monitor');
      // A tela que começa entra no palco sozinha (05/12/2026), e isso é medido
      // em `palco-em-destaque.cjs`; aqui se mede a grade, com ela já vista.
      telasQueJaEntraramNoPalco.add(5);
      const c = $('palco-imagem');
      c.hidden = false; c.width = 1280; c.height = 720;
      c.getContext('2d').fillRect(0, 0, 1280, 720);
      botaoDeCinema(true);
      await atualizarChamada();
    }
  }, { r, telas });
  await pagina.waitForTimeout(150);
  return { pagina, contexto, erros };
}

const caixa = (pagina, seletor) => pagina.locator(seletor).first().evaluate((no) => {
  const b = no.getBoundingClientRect();
  return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height) };
});

const noPainelDoRamal = (pagina) => pagina.evaluate(() => Boolean($('vista-chamada').parentElement?.classList.contains('ramal-sala')));

/** 1 e 5: o quadro da tela, do tamanho dos cartões, primeiro na grade. */
async function quadroDoTamanhoDosCartoes(navegador, servidor, casca) {
  for (const n of [1, 2, 4, 9]) {
    const telas = n >= 2 ? 1 : 0;
    const { pagina, contexto, erros } = await abrir(navegador, servidor, { casca, n, telas });
    const visto = await pagina.evaluate(() => ({
      primeiro: $('chamada-grade').firstElementChild?.id ?? null,
      quadroVisivel: $('palco-quadro').checkVisibility(),
      cartoes: document.querySelectorAll('#chamada-grade > .chamada-cartao').length,
      quem: $('palco-quem').textContent.trim(),
      palcoForaDaGrade: Boolean(document.querySelector('#vista-chamada > #palco')),
    }));
    assert.equal(visto.primeiro, 'palco-quadro', `${casca ?? 'app'} ${n}p: o palco não é o primeiro item da grade`);
    assert.equal(visto.palcoForaDaGrade, false, 'o palco voltou a morar fora da grade');
    assert.equal(visto.cartoes, n, `${n}p: a grade não tem um cartão por pessoa`);
    if (telas === 0) {
      assert.equal(visto.quadroVisivel, false, `${n}p sem transmissão: apareceu um quadro de tela`);
    } else {
      assert.equal(visto.quadroVisivel, true, `${n}p: o quadro da tela não aparece`);
      assert.equal(visto.quem, 'Tela de Bia', `${n}p: o rótulo do quadro não é o do protótipo`);
      const tela = await caixa(pagina, '#palco-quadro');
      const cartao = await caixa(pagina, '#chamada-grade > .chamada-cartao');
      if (await noPainelDoRamal(pagina)) {
        // No painel do Ramal a tela é o palco, e as pessoas, a fila embaixo.
        const grade = await caixa(pagina, '#chamada-grade');
        assert.ok(tela.w >= grade.w - 2 && tela.y <= grade.y + 1 && tela.h >= 119,
          `${casca ?? 'app'} ${n}p: no painel do Ramal a tela não é o palco: ${JSON.stringify({ tela, grade })}`);
        const fila = await pagina.evaluate(() => [...document.querySelectorAll('#chamada-grade > .chamada-cartao')].map((c) => {
          const b = c.getBoundingClientRect();
          const nome = c.querySelector('.chamada-cartao-nome');
          return { y: b.y, cabe: nome.scrollWidth <= nome.clientWidth + 1 && nome.getBoundingClientRect().right <= b.right + 1 };
        }));
        assert.ok(fila.every((c) => c.y >= tela.y + tela.h - 1 && c.cabe),
          `${casca ?? 'app'} ${n}p: a fila não está embaixo do palco, ou um nome não cabe: ${JSON.stringify({ tela, fila })}`);
      } else {
        assert.ok(Math.abs(tela.w - cartao.w) <= 1 && Math.abs(tela.h - cartao.h) <= 1,
          `${casca ?? 'app'} ${n}p: a tela não tem o tamanho de um cartão: ${JSON.stringify({ tela, cartao })}`);
      }
      assert.ok(tela.y <= cartao.y, `${n}p: a tela não vem antes das pessoas`);
    }
    assert.deepEqual(erros, []);
    await contexto.close();
  }
}

/** 2: ampliar e voltar, pelos três caminhos. */
async function ampliarEVoltar(navegador, servidor) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { n: 4, telas: 1 });
  const estado = () => pagina.evaluate(() => ({
    foco: $('chamada-grade').dataset.foco ?? null,
    botao: $('palco-foco').textContent.trim(),
    pressionado: $('palco-foco').getAttribute('aria-pressed'),
    chamadaAberta: !$('vista-chamada').hidden,
  }));
  assert.deepEqual(await estado(), { foco: null, botao: 'Ver tela', pressionado: 'false', chamadaAberta: true });
  const antes = await caixa(pagina, '#palco-quadro');
  // No painel do Ramal, ampliar é o «Ampliar» do cabeçalho do painel, e o
  // «Ver tela» do quadro não aparece: o palco já é o destaque.
  const ramal = await noPainelDoRamal(pagina);
  const verTela = async () => {
    if (!ramal) return pagina.locator('#palco-foco').click();
    await pagina.locator('#palco-imagem').click();
    await pagina.waitForTimeout(400);
  };
  if (ramal) {
    assert.equal(await pagina.locator('#palco-foco').isVisible(), false, 'no painel do Ramal o «Ver tela» do quadro apareceu');
    await pagina.locator('.ramal-sala-ampliar').click();
    await pagina.waitForTimeout(200);
    const ampliada = await caixa(pagina, '#palco-quadro');
    assert.ok(ampliada.w > antes.w * 1.4 && ampliada.h > antes.h * 1.4, `o «Ampliar» do painel não cresceu a tela: ${JSON.stringify({ antes, ampliada })}`);
    const naFila = await caixa(pagina, '#chamada-grade > .chamada-cartao');
    assert.ok(naFila.y >= ampliada.y + ampliada.h - 1, `ampliado, a fila não ficou embaixo do palco: ${JSON.stringify({ ampliada, naFila })}`);
    await pagina.locator('.ramal-sala-ampliar').click();
    await pagina.waitForTimeout(200);
    const devolta = await caixa(pagina, '#palco-quadro');
    assert.ok(Math.abs(devolta.w - antes.w) <= 1 && Math.abs(devolta.h - antes.h) <= 1, `«Restaurar tamanho» não voltou: ${JSON.stringify({ antes, devolta })}`);
    assert.equal((await estado()).chamadaAberta, true, 'ampliar o painel fechou a chamada');
  }

  // «Ver tela»: o quadro cresce, e os outros vão para a faixa à direita.
  if (!ramal) {
  await pagina.locator('#palco-foco').click();
  assert.deepEqual(await estado(), { foco: 'tela', botao: 'Ver todos na sala', pressionado: 'true', chamadaAberta: true });
  const ampliada = await caixa(pagina, '#palco-quadro');
  const naFaixa = await caixa(pagina, '#chamada-grade > .chamada-cartao');
  // A ampliada tem a proporção do vídeo ao lado da faixa (desde 05/12/2026:
  // nada de faixas vazias dentro do quadro), e por isso cresce menos que a
  // área inteira: na janela desta bancada, perto de uma vez e meia.
  assert.ok(ampliada.w > antes.w * 1.4 && ampliada.h > antes.h * 1.4, `a tela não cresceu: ${JSON.stringify({ antes, ampliada })}`);
  // A faixa ao lado ou embaixo, a que deixar o palco maior (`arrumarOPalco`).
  const arranjo = await pagina.evaluate(() => $('chamada-grade').dataset.arranjo);
  const foraDaAmpliada = arranjo === 'palco-embaixo' ? naFaixa.y > ampliada.y + ampliada.h - 1 : naFaixa.x > ampliada.x + ampliada.w - 1;
  assert.ok(foraDaAmpliada, `os cartões não foram para a faixa (${arranjo}): ${JSON.stringify({ ampliada, naFaixa })}`);
  assert.ok(naFaixa.w < antes.w, 'os cartões da faixa não ficaram menores que o quadro da grade');

  // «Ver todos na sala» volta.
  await pagina.locator('#palco-foco').click();
  assert.equal((await estado()).foco, null, '«Ver todos na sala» não voltou à grade');
  }

  // Clique na imagem amplia; outro clique volta.
  await pagina.locator('#palco-imagem').click();
  await pagina.waitForTimeout(400);
  assert.equal((await estado()).foco, 'tela', 'o clique na imagem não ampliou');
  await pagina.locator('#palco-imagem').click();
  await pagina.waitForTimeout(400);
  assert.equal((await estado()).foco, null, 'o segundo clique na imagem não voltou à grade');

  // Escape volta à grade, e a chamada continua aberta.
  await verTela();
  await pagina.keyboard.press('Escape');
  assert.deepEqual(await estado(), { foco: null, botao: 'Ver tela', pressionado: 'false', chamadaAberta: true },
    'o Escape não voltou à grade, ou fechou a chamada');

  // O duplo clique é a tela cheia: não deixa o quadro ampliado por baixo.
  await pagina.locator('#palco-imagem').dblclick();
  await pagina.waitForTimeout(400);
  assert.equal(await pagina.evaluate(() => document.body.dataset.cinema ?? null), 'sim', 'o duplo clique não abriu a tela cheia');
  assert.equal((await estado()).foco, null, 'o duplo clique deixou o quadro ampliado por baixo da tela cheia');
  await pagina.keyboard.press('Escape');
  await pagina.waitForFunction(() => !document.body.dataset.cinema);
  assert.equal((await estado()).chamadaAberta, true, 'sair da tela cheia fechou a chamada');

  // A transmissão acaba com o quadro ampliado: a grade volta sozinha.
  await verTela();
  await pagina.evaluate(async () => {
    testTable.snapshot = { ...testTable.snapshot, tela: null, transmissoes: [] };
    await atualizarChamada();
  });
  assert.equal((await estado()).foco, null, 'a tela saiu e a grade ficou no modo ampliado');
  assert.equal(await pagina.evaluate(() => $('palco-quadro').checkVisibility()), false, 'o quadro ficou sem transmissão');
  assert.deepEqual(erros, []);
  await contexto.close();
}

/** 3: duas telas, cada uma um quadro, e o VER TELA troca a imagem. */
async function duasTelas(navegador, servidor, celular) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { n: 9, telas: 2, celular, casca: celular ? 'celular' : null });
  // No computador, a transmissão de tipo ainda desconhecido mora num selo do
  // cartão de quem transmite (um cartão por pessoa, 05/12/2026; medido em
  // `palco-em-destaque.cjs`): só a tela é um quadro a mais. Aqui a de Lia já
  // se sabe tela, como depois de vista uma vez. No celular, que não tem palco,
  // a de tipo desconhecido continua um quadro.
  if (!celular) {
    await pagina.evaluate(async () => {
      tiposDasTransmissoes.set(6, 'monitor');
      await atualizarChamada();
    });
  }
  const outras = await pagina.evaluate(() => [...document.querySelectorAll('#chamada-grade > .chamada-quadro-outra')]
    .map((q) => ({ tela: q.dataset.tela, rotulo: q.querySelector('.chamada-quadro-rotulo').textContent, acao: q.querySelector('.chamada-quadro-acao').textContent })));
  assert.deepEqual(outras, [{ tela: '6', rotulo: celular ? 'Lia · Ao vivo' : 'Tela de Lia', acao: 'Ver tela' }], `a segunda tela não virou um quadro: ${JSON.stringify(outras)}`);
  const ordem = await pagina.evaluate(() => [...$('chamada-grade').children].filter((q) => !q.hidden).slice(0, 3).map((q) => q.id || q.className));
  assert.deepEqual(ordem.slice(0, 2), ['palco-quadro', 'chamada-quadro-tela chamada-quadro-outra'], `as telas não vêm antes das pessoas: ${ordem}`);
  const a = await caixa(pagina, '#palco-quadro');
  const b = await caixa(pagina, '.chamada-quadro-outra');
  if (celular) {
    // Ramal em pé: palco inteiro, «Trocar de tela» em três colunas e
    // «Na sala» uma pessoa por linha.
    assert.ok(a.w > 340 && Math.abs(a.w - 3*b.w - 16) <= 2 && Math.abs(b.x - a.x) <= 1,
      `no celular a outra tela não ocupa a primeira de três colunas: ${JSON.stringify({ a, b })}`);
    assert.ok(b.h >= 44, 'outra tela sem espaço para tocar');
    assert.ok(b.y >= a.y + a.h, `no celular o quadro da segunda tela passou por cima do palco: ${JSON.stringify({ a, b })}`);
    const cartao = await caixa(pagina, '#chamada-grade > .chamada-cartao');
    assert.ok(Math.abs(a.w - cartao.w) <= 1, 'a linha da pessoa não ocupa as três colunas');
    assert.ok(cartao.y >= b.y + b.h, `no celular o cartão passou por cima da segunda tela: ${JSON.stringify({ b, cartao })}`);
  } else if (await noPainelDoRamal(pagina)) {
    // No painel do Ramal a de Bia é o palco, e a de Lia, uma pílula da fila
    // embaixo dele, com o rótulo e o «Ver tela» à vista.
    assert.ok(b.y >= a.y + a.h - 1 && b.w < a.w, `no painel do Ramal a segunda tela não está na fila embaixo do palco: ${JSON.stringify({ a, b })}`);
    assert.equal(await pagina.locator('.chamada-quadro-outra .chamada-quadro-rotulo').isVisible(), true, 'no painel do Ramal o rótulo da segunda tela não aparece');
  } else {
    assert.ok(Math.abs(a.w - b.w) <= 1 && Math.abs(a.h - b.h) <= 1, `as duas telas não têm o mesmo tamanho: ${JSON.stringify({ a, b })}`);
  }
  await pagina.evaluate(() => { chamadas.length = 0; });
  await pagina.locator('.chamada-quadro-outra-ver').click();
  await pagina.waitForTimeout(150);
  const pedidos = await pagina.evaluate(() => chamadas.filter(([cmd]) => cmd === 'assistir').map(([, args]) => args));
  assert.deepEqual(pedidos, [{ tela: 5, quero: false }, { tela: 6, quero: true }], `o VER TELA não trocou a imagem: ${JSON.stringify(pedidos)}`);
  // Com a de Lia pedida, a de Bia é que vira o quadro de fora.
  await pagina.evaluate(async () => {
    testTable.snapshot = {
      ...testTable.snapshot,
      tela: { tela: 6, de: 5, e_minha: false, espectadores: 1, parada: null, pedido: null },
      transmissoes: testTable.snapshot.transmissoes.map((t) => ({ ...t, assistida: t.tela === 6 })),
    };
    await atualizarChamada();
  });
  const depois = await pagina.evaluate(() => [...document.querySelectorAll('.chamada-quadro-outra')].map((q) => q.dataset.tela));
  assert.deepEqual(depois, ['5'], `depois da troca o quadro de fora não é o da outra tela: ${depois}`);
  assert.deepEqual(erros, []);
  await contexto.close();
}

/** 4: no celular, o «Ver tela» de ampliar não existe e um toque abre a tela cheia. */
async function toqueNoCelular(navegador, servidor) {
  const { pagina, contexto, erros } = await abrir(navegador, servidor, { n: 4, telas: 1, celular: true, casca: 'celular' });
  assert.equal(await pagina.locator('#palco-foco').isVisible(), false, 'o «Ver tela» de ampliar na grade apareceu no celular');
  const quadro = await caixa(pagina, '#palco-quadro');
  const cartao = await caixa(pagina, '#chamada-grade > .chamada-cartao');
  assert.ok(quadro.w > 340 && Math.abs(quadro.w - cartao.w) <= 1 && Math.abs(quadro.x - cartao.x) <= 1,
    `no celular a tela e a linha da pessoa não ocupam as três colunas: ${JSON.stringify({ quadro, cartao })}`);
  assert.ok(cartao.y >= quadro.y + quadro.h, `no celular o cartão passou por cima da tela: ${JSON.stringify({ quadro, cartao })}`);
  await pagina.evaluate(() => { chamadas.length = 0; });
  await pagina.locator('#palco-imagem').tap();
  await pagina.waitForTimeout(150);
  const pedidos = await pagina.evaluate(() => chamadas.filter(([cmd]) => cmd === 'tela_cheia').map(([, args]) => args));
  assert.deepEqual(pedidos, [{ ligada: true }], `o toque na imagem não abriu a tela cheia: ${JSON.stringify(pedidos)}`);
  assert.equal(await pagina.evaluate(() => $('chamada-grade').dataset.foco ?? null), null, 'o toque ampliou a grade no celular');
  assert.deepEqual(erros, []);
  await contexto.close();
}

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, '127.0.0.1', ok));
  const navegador = await chromium().launch({ headless: true });
  try {
    await quadroDoTamanhoDosCartoes(navegador, servidor, null);
    await quadroDoTamanhoDosCartoes(navegador, servidor, 'larga');
    await ampliarEVoltar(navegador, servidor);
    await duasTelas(navegador, servidor, false);
    await duasTelas(navegador, servidor, true);
    await toqueNoCelular(navegador, servidor);
    console.log('tela-na-grade: ok');
  } finally {
    await navegador.close();
    servidor.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
