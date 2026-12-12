// O selo do perfil (2.0.2, pedido do dono: «badges que fiquem visíveis no
// perfil, para quem é premium e pra quem é premium beta tester»), com o HTML,
// o CSS e o desenho reais; só a ponte nativa é simulada, e ela devolve os
// selos como o `selos` do desktop os devolve (já conferidos no núcleo).
//
// # O que ela mede
//
// 1. **Na lista de pessoas**, dentro do nome: quem tem «Premium» ganha o
//    glifo cheio, quem tem «Premium · Beta tester» o de contorno, cada um com
//    o nome acessível; quem não tem selo, nada. A busca da lista, que lê o
//    `textContent` do nome, não acha «Premium» ali.
// 2. **No cartão do perfil** (a folha da pessoa): a pastilha com o nome
//    escrito, e nenhuma para quem não tem selo.
// 3. **A forma difere, e não só a cor** (2.0.3): a roseta é o Premium, o
//    hexágono é a turma. O Premium é a roseta cheia com o visto; o «Premium ·
//    Beta tester», a roseta cheia com o hexágono vazado e o ponto violeta; o
//    «Beta tester», o hexágono só no contorno.
// 4. O mesmo no celular (390×844).
//
// Rodar:  node apps/seele-app/bancada/selo-do-perfil.cjs   (SEELE_PREVIEW_DIR grava as telas)

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { servir, respostas, retrato } = require('./telas.cjs');
const engines = require('./playwright.cjs');

const PERFIS = [
  [1, 'Alex', '#f47732'],
  [2, 'Lia', '#4fd1c5'],
  [3, 'Rafa', '#b48cff'],
].map(([pessoa, nome, cor]) => ({
  pessoa, revisao: 1, nome_exibido: nome, pronomes: 'ela/dela', status: 'no ar',
  bio: 'Uma linha de bio, para o cartão ter corpo.', cor, efeito: 'Nenhum', foto: null, capa: null,
}));
const SELOS = [
  { pessoa: 1, tipo: 'premium', nome: 'Premium' },
  { pessoa: 2, tipo: 'premium_beta', nome: 'Premium · Beta tester' },
  { pessoa: 3, tipo: 'beta', nome: 'Beta tester' },
];

function ponte(table) {
  window.testTable = table;
  window.__TAURI__ = {
    core: { invoke: async (cmd) => (Object.hasOwn(table, cmd) ? structuredClone(table[cmd]) : null) },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

const tabela = () => respostas({
  snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [],
  perfis: PERFIS, selos: SELOS, meu_selo: { tipo: 'premium', nome: 'Premium', mostrar: true },
});

/** Põe a tela da sessão com os perfis e os selos, e espera o armazém. */
async function abrirASessao(page, aba) {
  await page.evaluate(([r, aba]) => {
    r.perfis_revision = 1;
    testTable.snapshot = r;
    for (const secao of document.querySelectorAll('section.tela')) secao.hidden = true;
    $('tela-sessao').hidden = false;
    if (aba) $('tela-sessao').dataset.aba = aba;
    desenhar(r);
  }, [retrato(), aba]);
  await page.waitForFunction(() => typeof seloDe === 'function' && seloDe(2) !== null);
  await page.evaluate(() => desenhar(testTable.snapshot));
  await page.waitForTimeout(150);
  // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
  // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
  // trilha. Abre-se antes de ler; as afirmações são as mesmas.
  if (await page.locator('#tela-sessao[data-moldura="ramal"]:not([data-pessoas="abertas"])').count()) await page.click(".trilha .ramal-trilha-pessoas");
}

/** O que a lista de pessoas mostra de cada um. */
const lerALista = (page) => page.evaluate(() => [1, 2, 3].map((id) => {
  const li = document.querySelector(`#lista-roster li.pessoa[data-pessoa-id="${id}"]`);
  const icone = li?.querySelector('.pessoa-nome .selo-icone');
  const desenho = icone?.querySelector('svg');
  return {
    id,
    tipo: icone?.dataset.selo ?? null,
    rotulo: desenho?.getAttribute('aria-label') ?? null,
    titulo: icone?.title ?? null,
    nome: li?.querySelector('.pessoa-nome')?.textContent ?? null,
    cheio: desenho ? getComputedStyle(desenho.querySelector('path')).fill !== 'none' : null,
    ponto: desenho ? Boolean(desenho.querySelector('.glifo-ponto-da-turma')) : null,
    visivel: icone ? icone.getBoundingClientRect().width > 0 : null,
  };
}));

/** Abre a folha da pessoa e lê a pastilha do cartão. */
const lerOCartao = (page, id) => page.evaluate((id) => {
  abrirPerfilDaPessoa(id);
  const cartao = document.querySelector(`.perfil-cartao[data-pessoa="${id}"]`);
  const pastilha = cartao?.querySelector('.selo-pastilha');
  return { cartao: Boolean(cartao), tipo: pastilha?.dataset.selo ?? null, texto: pastilha?.textContent ?? null };
}, id);

async function gravar(page, nome) {
  if (!process.env.SEELE_PREVIEW_DIR) return;
  fs.mkdirSync(process.env.SEELE_PREVIEW_DIR, { recursive: true });
  await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, nome) });
}

function conferir(lista, cartoes, onde) {
  assert.deepEqual(lista.map((l) => [l.id, l.tipo, l.rotulo, l.titulo]), [
    [1, 'premium', 'Premium', 'Premium'],
    [2, 'premium_beta', 'Premium · Beta tester', 'Premium · Beta tester'],
    [3, 'beta', 'Beta tester', 'Beta tester'],
  ], `${onde}: os selos da lista`);
  assert.ok(lista.every((l) => l.visivel), `${onde}: um selo da lista não aparece`);
  assert.equal(lista[0].cheio, true, `${onde}: o glifo do Premium não é cheio`);
  assert.equal(lista[0].ponto, false, `${onde}: o Premium ganhou o ponto da turma`);
  assert.equal(lista[1].cheio, true, `${onde}: a roseta do Premium · Beta tester não é cheia`);
  assert.equal(lista[1].ponto, true, `${onde}: o Premium · Beta tester sem o ponto violeta`);
  assert.equal(lista[2].cheio, false, `${onde}: o hexágono do Beta tester não é só contorno`);
  for (const l of lista) assert.ok(!/premium/i.test(l.nome), `${onde}: a busca acharia «Premium» no nome de ${l.id}: ${l.nome}`);
  assert.deepEqual(cartoes, [
    { cartao: true, tipo: 'premium', texto: 'Premium' },
    { cartao: true, tipo: 'premium_beta', texto: 'Premium · Beta tester' },
    { cartao: true, tipo: 'beta', texto: 'Beta tester' },
  ], `${onde}: as pastilhas do cartão`);
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const browser = await engines[process.env.SEELE_BROWSER || 'chromium']().launch({ headless: true });
  try {
    // ---- 1440: a lista e os três cartões.
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const erros = [];
    page.on('pageerror', (e) => erros.push(e.message));
    await page.addInitScript(ponte, tabela());
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await abrirASessao(page, null);
    const lista = await lerALista(page);
    await gravar(page, 'selos-lista-1440.png');
    const cartoes = [];
    for (const id of [1, 2, 3]) {
      cartoes.push(await lerOCartao(page, id));
      await page.waitForTimeout(100);
      await gravar(page, `selos-cartao-${['premium', 'premium-beta', 'beta'][id - 1]}-1440.png`);
      await page.evaluate(() => fecharFolhaDoPerfil());
    }
    conferir(lista, cartoes, '1440');
    assert.deepEqual(erros, []);

    // ---- 390: a casca do celular.
    const contexto = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 });
    const celular = await contexto.newPage();
    const errosDoCelular = [];
    celular.on('pageerror', (e) => errosDoCelular.push(e.message));
    await celular.addInitScript(() => {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = 'celular';
        o.disconnect();
      }).observe(document, { childList: true });
    });
    await celular.addInitScript(ponte, tabela());
    await celular.goto(`http://127.0.0.1:${server.address().port}/`, { waitUntil: 'domcontentloaded' });
    await celular.waitForTimeout(700);
    await abrirASessao(celular, 'pessoas');
    assert.equal(await celular.evaluate(() => document.documentElement.dataset.casca), 'celular');
    const listaNoCelular = await lerALista(celular);
    await gravar(celular, 'selos-lista-390.png');
    const cartoesNoCelular = [];
    for (const id of [1, 2, 3]) {
      cartoesNoCelular.push(await lerOCartao(celular, id));
      await celular.waitForTimeout(150);
      await gravar(celular, `selos-cartao-${['premium', 'premium-beta', 'beta'][id - 1]}-390.png`);
      await celular.evaluate(() => fecharFolhaDoPerfil());
    }
    conferir(listaNoCelular, cartoesNoCelular, '390');
    assert.deepEqual(errosDoCelular, []);
    console.log('selo-do-perfil: Premium (roseta com visto), Premium · Beta tester (roseta com hexágono e ponto violeta) e Beta tester (hexágono em contorno) na lista, com o nome acessível, e no cartão, com o nome escrito; em 1440 e em 390.');
  } finally {
    await browser.close();
    server.close();
  }
})().catch((e) => { console.error(e); process.exitCode = 1; });
