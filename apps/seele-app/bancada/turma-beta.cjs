// **A turma beta, na tela** (2.0.3, desenho
// `docs/superpowers/specs/2026-12-04-beta-testers-design.md`), com o HTML, o
// CSS e o desenho reais; só a ponte nativa é simulada, e ela devolve os selos
// como o Rust os devolve (já conferidos no núcleo).
//
// # O que ela mede
//
// 1. **A moldura Prisma** só para quem tem o selo da turma conferido: a Rafa
//    (Beta tester, Prisma) ganha `data-efeito="prisma"`; o Bruno (Prisma, sem
//    selo) e a Lia (Prisma, Premium sem turma) ganham a Aurora, que é o que um
//    app antigo desenha. A animação para com o movimento reduzido, e o anel
//    violeta fica.
// 2. **A pílula «Prisma»** do «Seu perfil» só aparece com o selo da turma
//    desta conta (ou quando ela já é a escolha guardada).
// 3. **CONFIGURAÇÕES › CONTA › Programa beta**: fora da turma, o campo do
//    convite; um código ruim dá a frase do `convite_invalido`; o certo mostra
//    o «Beta tester nº 14», o canal beta e os agradecimentos, desligados.
// 4. **O carimbo da bancada** no cartão do servidor da inicial: só com o selo
//    do dono `beta` ou `premium_beta`, na validade; parado (nenhuma animação);
//    no banner quando há banner, no corpo quando não há. O desktop do Ramal
//    conserva o selo e dispensa a linha colorida, inclusive nos cartões beta.
// 5. O mesmo no celular (390×844), com capturas de cada parte.
//
// Rodar:  node apps/seele-app/bancada/turma-beta.cjs   (SEELE_PREVIEW_DIR grava as telas)
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { servir, respostas, retrato } = require('./telas.cjs');
const engines = require('./playwright.cjs');
const { ponteDaConta } = require('./conta.cjs');

const agora = Math.floor(Date.now() / 1000);

// ------------------------------------------------------------- as pessoas
const PERFIS = [
  [1, 'Alex', '#f47732', 'Nenhum'],
  [2, 'Lia', '#4fd1c5', 'Prisma'],
  [3, 'Rafa', '#b48cff', 'Prisma'],
].map(([pessoa, nome, cor, efeito]) => ({
  pessoa, revisao: 1, nome_exibido: nome, pronomes: 'ela/dela', status: 'no ar',
  bio: 'Testa tudo antes de todo mundo.', cor, efeito, foto: null, capa: null,
}));
// A Lia é Premium sem turma: a Prisma dela (gravada por um app que não
// confere) vira Aurora. A Rafa é da turma: Prisma.
const SELOS = [
  { pessoa: 2, tipo: 'premium', nome: 'Premium' },
  { pessoa: 3, tipo: 'beta', nome: 'Beta tester' },
];

// ------------------------------------------------------------ os servidores
const ICONE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAmklEQVR4nO3aQQmEAABE0e9nI5jDGIYwgiH2sCEMZiIzyCLy0XcfGJjrDOMyUyZxEidxEidxEidxEidxEidxEidxEidxn7OBfftxsWn9PmgBiZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iRvew9PNJE7iJE7iJE7iJE7iJE7iJE7iJE7ivLvAvw7ylgTpD5qn1wAAAABJRU5ErkJggg==';
const bytes = (b64) => Array.from(Buffer.from(b64, 'base64'));
const CODIGO_A = '7JYFP-0GJV9-SRZ2E-1AVFY';
const CODIGO_B = '040G2-08104-0G208-1040A';
const CODIGO_C = '0J1G4-0A2G6-0R3G8-1040B';
const CONHECIDOS = [
  { alvo: '216.238.100.11:9000', apelido: 'Alex', voice_room: null, visto_em: agora - 120,
    nome: 'Estúdio da Lia', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_A, tem_banner: true, tem_icone_animado: false },
  { alvo: '216.238.100.11:9001', apelido: 'Alex', voice_room: null, visto_em: agora - 7200,
    nome: 'Bancada do Rafa', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_B, tem_banner: false, tem_icone_animado: false },
  { alvo: '216.238.100.11:9002', apelido: 'Alex', voice_room: null, visto_em: agora - 9000,
    nome: 'Forja Noturna', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_C, tem_banner: false, tem_icone_animado: false },
];
/** A: Premium · Beta (com banner); B: Beta (sem banner); C: Premium, sem turma. */
const SELOS_DOS_SERVIDORES = {
  [CODIGO_A]: { tipo: 'premium_beta', valido_ate: agora + 86400 },
  [CODIGO_B]: { tipo: 'beta', valido_ate: agora + 86400 },
  [CODIGO_C]: { tipo: 'premium', valido_ate: agora + 86400 },
};

function ponte(table) {
  window.testTable = table;
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        const r = window.testTable[cmd];
        if (typeof r === 'function') return r(args);
        return r === undefined ? null : structuredClone(r);
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

async function gravar(page, nome) {
  if (!process.env.SEELE_PREVIEW_DIR) return;
  fs.mkdirSync(process.env.SEELE_PREVIEW_DIR, { recursive: true });
  await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, nome) });
}

/** Uma página, na largura dada; com 390, a casca do celular. */
async function pagina(browser, porta, largura, tabela, { reduzido = false, conta = false, antes = null } = {}) {
  const celular = largura < 600;
  const contexto = await browser.newContext({
    viewport: { width: largura, height: celular ? 844 : 900 },
    reducedMotion: reduzido ? 'reduce' : 'no-preference',
    ...(celular ? { hasTouch: true, isMobile: true, deviceScaleFactor: 2 } : {}),
  });
  const page = await contexto.newPage();
  const erros = [];
  page.on('pageerror', (e) => erros.push(e.message));
  if (celular) {
    await page.addInitScript(() => {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = 'celular';
        o.disconnect();
      }).observe(document, { childList: true });
    });
  }
  await page.addInitScript(ponte, tabela);
  if (antes) await page.addInitScript(antes.fn, antes.arg);
  if (conta) {
    await page.addInitScript(ponteDaConta);
    await page.addInitScript(turmaDeMentira);
  }
  await page.goto(`http://127.0.0.1:${porta}/`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(celular ? 700 : 400);
  return { page, erros, contexto };
}

// ------------------------------------------------- 1 e 2: Prisma e a pílula
async function abrirASessao(page, aba) {
  await page.evaluate(([r, aba]) => {
    r.perfis_revision = 1;
    testTable.snapshot = r;
    for (const secao of document.querySelectorAll('section.tela')) secao.hidden = true;
    $('tela-sessao').hidden = false;
    if (aba) $('tela-sessao').dataset.aba = aba;
    desenhar(r);
  }, [retrato(), aba]);
  await page.waitForFunction(() => typeof seloDe === 'function' && seloDe(3) !== null);
  await page.evaluate(() => desenhar(testTable.snapshot));
  await page.waitForTimeout(150);
}

/** O efeito que a foto do cartão de `id` leva, e se ela anima. */
const lerAMoldura = (page, id) => page.evaluate((id) => {
  abrirPerfilDaPessoa(id);
  const foto = document.querySelector(`.perfil-cartao[data-pessoa="${id}"] .perfil-cartao-foto`);
  const estilo = foto ? getComputedStyle(foto) : null;
  const violeta = estilo?.getPropertyValue('--seele-violeta').trim().toUpperCase();
  // O anel da foto não se mexe (2.0.9): quem anima são as camadas em volta, por
  // opacidade e giro. `box-shadow` animado repintava a foto a cada quadro.
  const camadas = foto ? ['::before', '::after'].map((c) => getComputedStyle(foto, c).animationName).filter((n) => n !== 'none') : null;
  return { efeito: foto?.dataset.efeito ?? null, animacao: estilo?.animationName ?? null, camadas, anel: estilo?.boxShadow ?? '', violeta };
}, id);

async function conferirAPrisma(browser, porta, largura) {
  const tabela = respostas({
    snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [],
    perfis: PERFIS, selos: SELOS, meu_selo: { tipo: 'premium', nome: 'Premium', mostrar: true },
  });
  for (const reduzido of [false, true]) {
    const { page, erros, contexto } = await pagina(browser, porta, largura, tabela, { reduzido });
    await abrirASessao(page, largura < 600 ? 'pessoas' : null);
    const molduras = {};
    for (const [id, nome] of [[2, 'lia'], [3, 'rafa']]) {
      molduras[nome] = await lerAMoldura(page, id);
      await page.waitForTimeout(250);
      if (!reduzido) await gravar(page, `prisma-${nome}-${largura}.png`);
      await page.evaluate(() => fecharFolhaDoPerfil());
    }
    const onde = `${largura}${reduzido ? ' (movimento reduzido)' : ''}`;
    assert.equal(molduras.rafa.efeito, 'prisma', `${onde}: a Rafa, da turma, sem a Prisma`);
    assert.equal(molduras.lia.efeito, 'aurora', `${onde}: a Prisma da Lia (Premium sem turma) não virou Aurora`);
    if (reduzido) {
      assert.deepEqual([molduras.rafa.animacao, molduras.rafa.camadas], ['none', []], `${onde}: a Prisma anima com o movimento reduzido`);
      // Mesmo no movimento reduzido, o traço de 4px usa o violeta do tema ativo.
      const tons = { '#593A78': '89, 58, 120', '#E5C7FA': '229, 199, 250', '#B4A7FF': '180, 167, 255' };
      const rgb = tons[molduras.rafa.violeta];
      assert.ok(rgb, `${onde}: violeta desconhecido: ${molduras.rafa.violeta}`);
      assert.ok(molduras.rafa.anel.includes(`rgb(${rgb}) 0px 0px 0px 4px`), `${onde}: parada, a Prisma perdeu o anel violeta: ${molduras.rafa.anel}`);
    } else {
      assert.deepEqual(molduras.rafa.camadas, ['perfil-giro', 'perfil-giro'], `${onde}: a Prisma não anima`);
      assert.deepEqual(molduras.lia.camadas, ['perfil-camada'], `${onde}: a Aurora não anima`);
      assert.deepEqual([molduras.rafa.animacao, molduras.lia.animacao], ['none', 'none'], `${onde}: a foto voltou a se repintar a cada quadro`);
    }

    // A pílula «Prisma»: Premium sem turma, escondida; com o selo da turma, à vista.
    const pilula = () => page.evaluate(() => {
      const p = document.querySelector("#perfil-efeitos button[data-efeito='Prisma']");
      return p ? { escondida: p.hidden, texto: p.textContent, glifo: Boolean(p.querySelector('svg')) } : null;
    });
    assert.deepEqual(await pilula(), { escondida: true, texto: 'Prisma', glifo: true }, `${onde}: a pílula Prisma aparece para quem não é da turma`);
    await page.evaluate(() => { testTable.meu_selo = { tipo: 'beta', nome: 'Beta tester', mostrar: true }; return lerMeuSelo(); });
    assert.equal((await pilula()).escondida, false, `${onde}: a pílula Prisma não aparece com o selo da turma`);
    assert.deepEqual(erros, [], `${onde}: erros na página`);
    await contexto.close();
  }
}

// ----------------------------------------------- 3: CONFIGURAÇÕES › Programa beta
/** A turma do serviço, simulada; entra em `testTable` depois da ponte da conta. */
function turmaDeMentira() {
  const mundo = window.contaDeMentira;
  mundo.estado = { ...mundo.estado, email: 'rafa@exemplo.com', entrou: true, sincronizado_em: Date.UTC(2026, 11, 4, 9, 30) };
  mundo.turma = { turma: false, numero: null, desde: null, origem: null, agradecimentos: null, canal_beta: false };
  Object.assign(window.testTable, {
    conta_aparelhos: [],
    meu_selo: { tipo: null, nome: '', mostrar: true },
    turma_beta: () => structuredClone(mundo.turma),
    aceitar_convite_beta: ({ codigo }) => {
      mundo.pedidos.push({ cmd: 'aceitar_convite_beta', args: { codigo } });
      if (!/^BETA-/.test(codigo)) return Promise.reject('convite_invalido');
      mundo.turma = { turma: true, numero: 14, desde: Date.UTC(2026, 11, 6) / 1000, origem: 'convite', agradecimentos: null, canal_beta: false };
      window.testTable.meu_selo = { tipo: 'beta', nome: 'Beta tester', mostrar: true };
      return 14;
    },
    escolher_canal_beta: ({ receber }) => { mundo.turma.canal_beta = receber; return null; },
  });
}

async function conferirAConta(browser, porta, largura) {
  const tabela = respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] });
  const { page, erros, contexto } = await pagina(browser, porta, largura, tabela, { conta: true });
  await page.evaluate(() => abrirServer('tela-boot'));
  await page.waitForTimeout(150);
  if (await page.locator('#secao-conta').isVisible()) await page.click('#secao-conta');
  else await page.evaluate(() => document.getElementById('secao-conta').click());
  await page.locator('#conta-beta:not([hidden])').waitFor();
  const aVista = (sel) => page.evaluate((sel) => {
    const el = document.querySelector(sel);
    return Boolean(el && !el.closest('[hidden]') && el.getBoundingClientRect().height > 0);
  }, sel);
  const rolarAte = () => page.evaluate(() => document.getElementById('conta-beta').scrollIntoView({ block: 'start' }));
  assert.equal(await aVista('#conta-beta-codigo'), true, `${largura}: fora da turma, sem o campo do convite`);
  assert.equal(await aVista('#conta-beta-canal'), false, `${largura}: fora da turma, o canal beta à vista`);
  await rolarAte();
  await gravar(page, `programa-beta-fora-${largura}.png`);

  await page.fill('#conta-beta-codigo', 'XXXX-ruim');
  await page.click('#conta-beta-aceitar');
  await page.waitForFunction(() => document.getElementById('conta-beta-nota').textContent !== '');
  assert.equal(await page.textContent('#conta-beta-nota'), await page.evaluate(() => FRASES_DO_BETA.erros.convite_invalido));

  await page.fill('#conta-beta-codigo', 'BETA-0123A-BCDEF-GHJKM-NPQRS');
  await page.click('#conta-beta-aceitar');
  await page.locator('#conta-beta-dentro:not([hidden])').waitFor();
  assert.equal(await page.textContent('#conta-beta-numero'), 'Beta tester nº 14');
  assert.match(await page.textContent('#conta-beta-desde'), /^turma da 2\.0 · desde \d{2}\/12\/2026$/);
  assert.equal(await page.isChecked('#conta-beta-canal'), false, `${largura}: o canal beta nasceu ligado`);
  assert.equal(await page.isChecked('#conta-beta-agradecer'), false, `${largura}: os agradecimentos nasceram ligados`);
  assert.equal(await aVista('#conta-beta-apelido'), false, `${largura}: o apelido à vista com os agradecimentos desligados`);
  // O selo novo chegou à conta: o bloco do selo aparece, com o hexágono.
  await page.locator('#conta-selo:not([hidden]) .selo-pastilha[data-selo="beta"]').waitFor();
  await page.click('#conta-beta-canal');
  await page.waitForFunction(() => window.contaDeMentira.turma.canal_beta === true);
  await rolarAte();
  await page.waitForTimeout(100);
  await gravar(page, `programa-beta-dentro-${largura}.png`);
  // Nada estoura de lado.
  const estouro = await page.evaluate(() => {
    const caixa = document.getElementById('conta-beta').getBoundingClientRect();
    return [...document.querySelectorAll('#conta-beta *')]
      .filter((el) => !el.closest('[hidden]') && el.getBoundingClientRect().width > 0)
      .filter((el) => el.getBoundingClientRect().right > caixa.right + 1)
      .map((el) => el.id || el.className);
  });
  assert.deepEqual(estouro, [], `${largura}: o Programa beta estoura de lado`);
  assert.deepEqual(erros, [], `${largura}: erros na página`);
  await contexto.close();
}

// ------------------------------------------------- 4: o carimbo da bancada
async function conferirOCarimbo(browser, porta, largura, selos, esperado, nome) {
  const tabela = respostas({ snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], conhecidos: CONHECIDOS, contatos_da_agenda: [] });
  const antes = {
    fn: ([selos, png]) => {
      testTable.selos_dos_servidores = ({ codigos }) => Object.fromEntries((codigos || []).filter((c) => selos[c]).map((c) => [c, selos[c]]));
      testTable.banner_do_conhecido = ({ alvo }) => (alvo === '216.238.100.11:9000' ? `data:image/png;base64,${png}` : null);
      testTable.nomes_dos_servidores = () => ({});
    },
    arg: [selos, ICONE_PNG],
  };
  const { page, erros, contexto } = await pagina(browser, porta, largura, tabela, { antes });
  await page.locator('#botao-hospedar').waitFor({ state: 'attached' });
  await page.waitForTimeout(700);
  const cartoes = await page.locator('#boot-servidores-lista li .servidor-linha').evaluateAll((linhas) => linhas.map((linha) => {
    const carimbo = linha.querySelector('.servidor-carimbo');
    const caixa = carimbo?.getBoundingClientRect();
    const cartao = linha.getBoundingClientRect();
    return {
      nome: linha.querySelector('.servidor-nome')?.textContent,
      selo: linha.dataset.selo ?? null,
      carimbo: carimbo?.textContent ?? null,
      noBanner: Boolean(carimbo?.closest('.servidor-banner')),
      noTexto: Boolean(carimbo?.closest('.servidor-texto')),
      barras: Boolean(linha.querySelector(':scope > .servidor-barras')),
      faixaVisivel: Boolean(linha.querySelector(':scope > .servidor-barras')?.getClientRects().length),
      topo: cartao.top,
      esquerda: cartao.left,
      direita: cartao.right,
      dentro: caixa ? caixa.width > 0 && caixa.height > 0 && caixa.left >= cartao.left && caixa.right <= cartao.right && caixa.top >= cartao.top && caixa.bottom <= cartao.bottom : null,
      anima: carimbo ? carimbo.getAnimations().length > 0 : null,
    };
  }));
  if (largura === 1440) {
    assert.equal(cartoes.length, 3);
    assert.ok(cartoes.every((c, i) => c.topo === cartoes[0].topo && (!i || cartoes[i - 1].direita < c.esquerda)),
      'o desktop perdeu os três cartões lado a lado');
    assert.ok(cartoes.every(c => !c.faixaVisivel), 'voltou a linha de destaque nos cartões do Ramal');
  }
  for (const [i, quer] of esperado.entries()) {
    const c = cartoes[i];
    const onde = `${largura} ${nome}: ${c.nome}`;
    if (quer) {
      assert.equal(c.carimbo, 'bancada beta', `${onde}: sem o carimbo`);
      assert.equal(c.barras, true, `${onde}: sem as barras de teste`);
      assert.equal(c.dentro, true, `${onde}: o carimbo sai do cartão`);
      assert.equal(c.anima, false, `${onde}: o carimbo se mexe`);
      const naFaixa = quer === 'banner' && largura >= 600;
      assert.equal(c.noBanner, naFaixa, `${onde}: o carimbo no lugar errado`);
      assert.equal(c.noTexto, !naFaixa, `${onde}: sem banner, o carimbo fora do texto`);
    } else {
      assert.equal(c.carimbo, null, `${onde}: carimbo sem selo da turma`);
      assert.equal(c.barras, false, `${onde}: barras sem selo da turma`);
    }
  }
  await page.evaluate(() => document.getElementById('boot-servidores')?.scrollIntoView({ block: 'center' }));
  await gravar(page, `carimbo-${nome}-${largura}.png`);
  assert.deepEqual(erros, [], `${largura} ${nome}: erros na página`);
  await contexto.close();
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  const browser = await engines[process.env.SEELE_BROWSER || 'chromium']().launch({ headless: true });
  try {
    for (const largura of [1440, 390]) {
      await conferirAPrisma(browser, porta, largura);
      await conferirAConta(browser, porta, largura);
      await conferirOCarimbo(browser, porta, largura, SELOS_DOS_SERVIDORES, ['banner', 'cartao', null], 'turma');
      await conferirOCarimbo(browser, porta, largura, {
        [CODIGO_A]: { tipo: 'premium_beta', valido_ate: agora - 1 },
        [CODIGO_B]: { tipo: 'ouro', valido_ate: agora + 86400 },
      }, [null, null, null], 'vencido-e-desconhecido');
    }
    console.log('turma-beta: Prisma só com o selo da turma (Aurora sem ele, parada com movimento reduzido), pílula só para a turma, Programa beta (convite, nº, canal e agradecimentos desligados) e o carimbo da bancada parado só nos servidores da turma; em 1440 e em 390.');
  } finally {
    await browser.close();
    server.close();
  }
})().catch((e) => { console.error(e); process.exitCode = 1; });
