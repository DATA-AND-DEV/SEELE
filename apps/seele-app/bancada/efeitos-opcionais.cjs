// UI de produto, ponte fixture: **os efeitos especiais podem ser desligados**
// (2.0.6, pedido do dono de 05/12: «os efeitos especiais dos servidores
// Premium — bannerzinho personalizado, coisas que brilham — precisam ser
// editáveis: a pessoa pode querer desativar»).
//
// Com o HTML, o CSS e o JS reais; só a ponte nativa é simulada. O «serviço»
// de mentira rebaixa o selo do servidor do dono como o `seele-contas` faz
// (`efeitos::visivel`): sem brilho, «Premium · Beta tester» vira «Beta
// tester»; sem carimbo, «Premium»; sem os dois, nada.
//
// 1. **Quem vê** (CONFIGURAÇÕES › APARÊNCIA › Efeitos especiais dos outros):
//    desligar o brilho tira a faixa dos cartões na hora; o carimbo, a pílula e
//    as barras; ligar devolve. A escolha vai ao Rust (`escolher_efeitos_dos_outros`).
// 2. **Chegou de outro aparelho** (`seele://efeitos-dos-outros`): relida e
//    aplicada, com as chaves redesenhadas.
// 3. **Quem tem** (CONFIGURAÇÕES › CONTA › Seus efeitos especiais): desligar o
//    brilho vai à conta (`escolher_meus_efeitos`), os selos são esquecidos e
//    perguntados de novo, e o cartão do próprio servidor perde a faixa e fica
//    com o carimbo; sem o carimbo, perde tudo; o selo no perfil sai e é
//    republicado (`publicar_selo`). O cartão de outro dono não muda.
// 4. **Ao vivo para os outros**: o dono mudou noutro lugar; a espera longa da
//    conta traz `seele://efeitos-premium` e o cartão de quem vê muda em menos
//    de 3 s. O relógio de reserva (sem a espera) pergunta a marca pública a
//    cada minuto e faz o mesmo quando ela anda.
// 5. **O painel mudou** (`seele://conta-mudou` com `conta`): as chaves da
//    Conta se redesenham.
// 6. **Movimento reduzido**: o brilho e a moldura ficam desligados, com as
//    chaves desabilitadas e a frase do sistema; o carimbo, parado, fica.
// 7. **Perfis**: o selo dos outros some (o próprio fica), a moldura animada
//    para (o anel fica), e a Prisma continua Prisma com os selos escondidos.
//
// Roda no Chromium e no WebKit. `--mutante=<nome>` devolve um defeito ao
// código (ver `MUTANTES`) e a bancada tem de reprovar. As capturas vão para
// `SEELE_CAPTURAS` (ou a pasta temporária).
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { servir, respostas, retrato } = require('./telas.cjs');
const pw = require('./playwright.cjs');

const PASTA = process.env.SEELE_CAPTURAS || fs.mkdtempSync(path.join(os.tmpdir(), 'efeitos-opcionais-'));
const MUTANTE = process.argv.find((a) => a.startsWith('--mutante='))?.slice('--mutante='.length) ?? null;
const SO = process.argv.find((a) => a.startsWith('--motor='))?.slice('--motor='.length) ?? null;

/** Cada mutante: o arquivo, o trecho certo e o defeito. */
const MUTANTES = {
  'brilho-ignora-quem-ve': ['camada-servidores.js',
    'const brilha = vale && TIPOS_QUE_BRILHAM.has(selo.tipo) && efeitoDosOutrosLigado("brilho");',
    'const brilha = vale && TIPOS_QUE_BRILHAM.has(selo.tipo);'],
  'carimbo-ignora-quem-ve': ['camada-servidores.js',
    'pintarOCarimbo(botao, vale && efeitoDosOutrosLigado("carimbo") ? selo.tipo : null);',
    'pintarOCarimbo(botao, vale ? selo.tipo : null);'],
  'renovar-nao-esquece-a-memoria': ['camada-servidores.js',
    '  SELOS_DOS_CODIGOS.clear();\n  await conhecerOsSelos(codigos);',
    '  await conhecerOsSelos(codigos);'],
  'sem-ouvir-a-marca': ['camada-servidores.js',
    'listen("seele://efeitos-premium", (mensagem) => {',
    'listen("seele://efeitos-premium-nao", (mensagem) => {'],
  'alinhou-nao-para-o-relogio': ['camada-servidores.js',
    '  if (mensagem?.payload?.alinhou === true) {\n    marcaDosEfeitosChegou(marca);\n    return;\n  }',
    '  if (mensagem?.payload?.alinhou === true && false) {\n    marcaDosEfeitosChegou(marca);\n    return;\n  }'],
  'relogio-nao-renova': ['camada-servidores.js',
    'if (antes !== null && antes !== marca) renovarOsSelos();',
    'if (antes !== null && antes !== marca) void 0;'],
  'dono-nao-renova-os-cartoes': ['camada-conta.js',
    '  } else if (typeof renovarOsSelos === "function") {\n    renovarOsSelos();',
    '  } else if (typeof renovarOsSelos === "function") {\n    void 0;'],
  'selo-dos-outros-fica': ['perfis.js',
    'if (outro && typeof efeitoDosOutrosLigado === "function" && !efeitoDosOutrosLigado("selo")) return null;',
    ''],
  'prisma-le-o-selo-escondido': ['perfis.js',
    'selo = seloConferidoDe(id)) {',
    'selo = seloDe(id)) {'],
  'moldura-sem-atributo': ['base.js',
    'raiz.toggleAttribute("data-sem-moldura-animada", !efeitoDosOutrosLigado("moldura"));',
    'void raiz;'],
  'movimento-reduzido-ignorado': ['base.js',
    'return EFEITOS_QUE_SE_MEXEM.has(nome) && movimentoReduzido();',
    'return false;'],
  'banner-ignora-quem-ve': ['camada-servidores.js',
    'const mostra = faixa.dataset.carregado !== undefined && efeitoDosOutrosLigado("banner");',
    'const mostra = faixa.dataset.carregado !== undefined;'],
  'cabecalho-ignora-quem-ve': ['banner-do-servidor.js',
    'const mostra = Boolean(uri) && (typeof efeitoDosOutrosLigado !== "function" || efeitoDosOutrosLigado("banner"));',
    'const mostra = Boolean(uri);'],
  'brilho-fica-no-banner-escondido': ['camada-servidores.js',
    '(botao.querySelector(":scope > .servidor-banner:not([hidden])") ?? botao).append(brilho);',
    '(botao.querySelector(":scope > .servidor-banner") ?? botao).append(brilho);'],
  'chave-da-conta-nao-redesenha': ['camada-conta.js',
    'if (mensagem?.payload?.conta) relerOsMeusEfeitos();',
    'void mensagem;'],
};

const CODIGO_MEU = '7JYFP-0GJV9-SRZ2E-1AVFY';
const CODIGO_DELE = '040G2-08104-0G208-1040A';
const agora = Math.floor(Date.now() / 1000);
const ICONE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAmklEQVR4nO3aQQmEAABE0e9nI5jDGIYwgiH2sCEMZiIzyCLy0XcfGJjrDOMyUyZxEidxEidxEidxEidxEidxEidxEidxn7OBfftxsWn9PmgBiZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iRvew9PNJE7iJE7iJE7iJE7iJE7iJE7iJE7ivLvAvw7ylgTpD5qn1wAAAABJRU5ErkJggg==';
const bytes = (b64) => Array.from(Buffer.from(b64, 'base64'));
const CONHECIDOS = [
  { alvo: '216.238.100.11:9000', apelido: 'Alex', voice_room: null, visto_em: agora - 120,
    nome: 'Meu servidor', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_MEU, tem_banner: false, tem_icone_animado: false },
  { alvo: '216.238.100.11:9001', apelido: 'Alex', voice_room: null, visto_em: agora - 7200,
    nome: 'Clube do Vale', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_DELE, tem_banner: true, tem_icone_animado: false },
];
const PERFIS = [
  [1, 'Alex', '#f47732', 'Pulso'],
  [2, 'Lia', '#4fd1c5', 'Aurora'],
  [3, 'Rafa', '#b48cff', 'Prisma'],
].map(([pessoa, nome, cor, efeito]) => ({
  pessoa, revisao: 1, nome_exibido: nome, pronomes: '', status: '', bio: '', cor, efeito, foto: null, capa: null,
}));
const SELOS = [
  { pessoa: 1, tipo: 'premium_beta', nome: 'Premium · Beta tester' },
  { pessoa: 2, tipo: 'premium', nome: 'Premium' },
  { pessoa: 3, tipo: 'beta', nome: 'Beta tester' },
];

/** A ponte e o mundo de mentira (roda na página). */
function ponte(t) {
  const mundo = {
    pedidos: [],
    ouvintes: {},
    marca: 0,
    // O que o dono mostra, no «serviço».
    dono: { selo: true, brilho: true, carimbo: true, escolhido: false, servico: true },
    // O selo que cada servidor TEM; o que sai é rebaixado pela escolha do dono.
    tem: { [t.meu]: 'premium_beta', [t.dele]: 'premium' },
    outros: { brilho: null, carimbo: null, moldura: null, selo: null },
  };
  window.mundo = mundo;
  const visivel = (tipo, e) => {
    if (tipo === 'premium_beta') return e.brilho && e.carimbo ? 'premium_beta' : e.brilho ? 'premium' : e.carimbo ? 'beta' : null;
    if (tipo === 'premium') return e.brilho ? 'premium' : null;
    if (tipo === 'beta') return e.carimbo ? 'beta' : null;
    return null;
  };
  // O selo que o serviço daria agora (o meu, rebaixado pela minha escolha).
  mundo.seloDe = (codigo) => {
    const tipo = codigo === t.meu ? visivel(mundo.tem[codigo], mundo.dono) : mundo.tem[codigo] ?? null;
    return tipo ? { tipo, valido_ate: t.agora + 86400 } : null;
  };
  // O que o Rust guardou na última pergunta dos nomes.
  mundo.guardado = {};
  const perguntar = (codigos) => { for (const c of codigos) mundo.guardado[c] = mundo.seloDe(c); };
  const anotar = (cmd, args) => mundo.pedidos.push({ cmd, args: args ?? null });
  Object.assign(t.tabela, {
    conta_estado: { estado: { url: 'https://contas.exemplo', url_padrao: true, email: 'ana@exemplo.com', entrou: true, aparelho: 'Mac', codigo: 'AAAA', sincronizado_em: null }, arquivadas: [], servidores: [], troca: null },
    conta_aparelhos: [],
    turma_beta: () => Promise.reject('sem_rede'),
    meu_selo: () => ({ tipo: 'premium_beta', nome: 'Premium · Beta tester', mostrar: mundo.dono.selo }),
    perfis: t.perfis,
    selos: t.selos,
    banner_do_conhecido: ({ alvo }) => (alvo === '216.238.100.11:9001' ? `data:image/png;base64,${t.icone}` : null),
    nomes_dos_servidores: ({ codigos }) => { anotar('nomes_dos_servidores', { codigos }); perguntar(codigos || []); return {}; },
    selos_dos_servidores: ({ codigos }) => Object.fromEntries((codigos || []).filter((c) => mundo.guardado[c]).map((c) => [c, mundo.guardado[c]])),
    esquecer_selos_dos_servidores: () => { anotar('esquecer_selos_dos_servidores'); return null; },
    marca_dos_efeitos: () => { anotar('marca_dos_efeitos'); return mundo.marca; },
    meus_efeitos: () => ({ ...mundo.dono }),
    escolher_meus_efeitos: (args) => {
      anotar('escolher_meus_efeitos', args);
      for (const k of ['selo', 'brilho', 'carimbo']) if (typeof args?.[k] === 'boolean') mundo.dono[k] = args[k];
      mundo.dono.escolhido = true;
      mundo.marca += 1;
      return { selo: mundo.dono.selo, brilho: mundo.dono.brilho, carimbo: mundo.dono.carimbo, servico: true };
    },
    publicar_selo: () => { anotar('publicar_selo'); return null; },
    efeitos_dos_outros: () => ({ ...mundo.outros }),
    escolher_efeitos_dos_outros: ({ efeitos }) => { anotar('escolher_efeitos_dos_outros', efeitos); mundo.outros = { ...efeitos }; return null; },
  });
  window.__tabela = t.tabela;
  window.__emitir = (nome, payload) => { for (const f of mundo.ouvintes[nome] || []) f({ payload }); };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { const r = window.__tabela[cmd]; return typeof r === 'function' ? r(args) : (r === undefined ? null : structuredClone(r)); } },
    event: { listen: async (nome, f) => { (mundo.ouvintes[nome] ||= []).push(f); return () => {}; } },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

async function abrir(browser, porta, { largura = 1440, reduzido = false, relogio = false, celular = false } = {}) {
  const contexto = await browser.newContext({ viewport: { width: largura, height: largura < 600 ? 844 : 900 }, reducedMotion: reduzido ? 'reduce' : 'no-preference', hasTouch: celular });
  const page = await contexto.newPage();
  // A casca do celular no app: o <html data-casca> que o casco escreve antes
  // dos scripts (como na jornadas-do-celular).
  if (celular) {
    await page.addInitScript(() => {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = 'celular';
        o.disconnect();
      }).observe(document, { childList: true });
    });
  }
  const erros = [];
  page.on('pageerror', (e) => erros.push(e.message));
  if (MUTANTE) {
    const [arquivo, certo, defeito] = MUTANTES[MUTANTE] ?? [];
    if (!arquivo) throw new Error(`mutante desconhecido: ${MUTANTE}`);
    const texto = fs.readFileSync(path.join(__dirname, '../ui', arquivo), 'utf8');
    if (!texto.includes(certo)) throw new Error(`o mutante ${MUTANTE} não acha o trecho`);
    await page.route(`**/${arquivo}`, (route) => route.fulfill({ contentType: 'text/javascript', body: texto.replace(certo, defeito) }));
  }
  if (relogio) await page.clock.install();
  await page.addInitScript(ponte, {
    tabela: respostas({ snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], conhecidos: CONHECIDOS, contatos_da_agenda: [], pacotes_no_cache: [], aceites_de_mods: [] }),
    perfis: PERFIS, selos: SELOS, meu: CODIGO_MEU, dele: CODIGO_DELE, agora, icone: ICONE_PNG,
  });
  await page.goto(`http://127.0.0.1:${porta}`);
  await page.locator('#botao-hospedar').waitFor({ state: 'attached' });
  if (!relogio) await page.waitForTimeout(700);
  return { page, erros, contexto };
}

/** O que cada cartão da inicial mostra. */
const cartoes = (page) => page.locator('#boot-servidores-lista li .servidor-linha').evaluateAll((linhas) => linhas.map((l) => ({
  codigo: l.dataset.codigo,
  selo: l.dataset.selo ?? null,
  brilho: l.querySelectorAll('.servidor-brilho').length,
  carimbo: l.querySelectorAll('.servidor-carimbo').length,
  barras: l.querySelectorAll('.servidor-barras').length,
})));
/** O banner de um cartão: à vista, e se o brilho mora nele. */
const bannerDe = (page, codigo) => page.locator(`.servidor-linha[data-codigo="${codigo}"]`).evaluate((l) => {
  const faixa = l.querySelector(':scope > .servidor-banner');
  return {
    aVista: Boolean(faixa) && !faixa.hidden && faixa.getBoundingClientRect().height > 0,
    marca: l.hasAttribute('data-banner'),
    brilhoNoBanner: Boolean(l.querySelector('.servidor-banner .servidor-brilho')),
    brilhoNoCartao: Boolean(l.querySelector(':scope > .servidor-brilho')),
  };
});
const doCartao = async (page, codigo) => (await cartoes(page)).find((c) => c.codigo === codigo);
const pedidos = (page, cmd) => page.evaluate((cmd) => mundo.pedidos.filter((p) => p.cmd === cmd).map((p) => p.args), cmd);

async function abrirSecao(page, secao) {
  await page.evaluate(() => abrirServer('tela-boot'));
  await page.waitForTimeout(150);
  if (await page.locator(`#${secao}`).isVisible()) await page.click(`#${secao}`);
  else await page.evaluate((s) => document.getElementById(s).click(), secao);
  await page.waitForTimeout(200);
}
async function voltarAInicial(page) {
  await page.evaluate(() => { for (const s of document.querySelectorAll('section.tela')) s.hidden = s.id !== 'tela-boot'; });
}
async function trocar(page, id) {
  await page.evaluate((id) => document.getElementById(id).scrollIntoView({ block: 'center' }), id);
  await page.locator(`label[for="${id}"]`).click();
  await page.waitForTimeout(250);
}
async function capturar(page, nome, motor) {
  const arquivo = path.join(PASTA, `${nome}-${motor}.png`);
  await page.screenshot({ path: arquivo });
  console.log(`captura: ${arquivo}`);
}
async function capturarCaixa(page, seletor, nome, motor) {
  const arquivo = path.join(PASTA, `${nome}-${motor}.png`);
  await page.locator(seletor).screenshot({ path: arquivo });
  console.log(`captura: ${arquivo}`);
}

async function rodar(motor, browser, porta) {
  // ---- 1. Quem vê desliga e liga, ao vivo.
  {
    const { page, erros, contexto } = await abrir(browser, porta);
    assert.deepEqual(await doCartao(page, CODIGO_MEU), { codigo: CODIGO_MEU, selo: 'premium_beta', brilho: 1, carimbo: 1, barras: 1 }, `${motor}: o padrão não mostra brilho e carimbo`);
    assert.equal((await doCartao(page, CODIGO_DELE)).brilho, 1);
    await capturarCaixa(page, '#boot-servidores', 'inicial-padrao', motor);
    await abrirSecao(page, 'secao-aparencia');
    await page.locator('#efeitos-dos-outros').scrollIntoViewIfNeeded();
    for (const nome of ['brilho', 'carimbo', 'moldura', 'selo', 'banner']) {
      assert.equal(await page.isChecked(`#efeito-dos-outros-${nome}`), true, `${motor}: a chave ${nome} nasceu desligada`);
      assert.equal(await page.isDisabled(`#efeito-dos-outros-${nome}`), false);
    }
    await capturarCaixa(page, '#painel-aparencia', 'aparencia-efeitos-ligados', motor);
    await trocar(page, 'efeito-dos-outros-brilho');
    assert.deepEqual((await pedidos(page, 'escolher_efeitos_dos_outros')).at(-1), { brilho: false, carimbo: null, moldura: null, selo: null, banner: null });
    let meu = await doCartao(page, CODIGO_MEU);
    assert.equal(meu.brilho, 0, `${motor}: quem vê desligou o brilho e a faixa ficou`);
    assert.equal(meu.carimbo, 1, `${motor}: desligar o brilho tirou o carimbo`);
    assert.equal((await doCartao(page, CODIGO_DELE)).brilho, 0);
    await trocar(page, 'efeito-dos-outros-carimbo');
    meu = await doCartao(page, CODIGO_MEU);
    assert.equal(meu.carimbo + meu.barras, 0, `${motor}: quem vê desligou o carimbo e ele ficou`);
    assert.equal(meu.selo, 'premium_beta', 'o selo conferido continua no cartão');
    await capturarCaixa(page, '#painel-aparencia', 'aparencia-efeitos-desligados', motor);
    await voltarAInicial(page);
    await capturarCaixa(page, '#boot-servidores', 'inicial-quem-ve-desligou', motor);
    await page.evaluate(() => escolherEfeitoDosOutros('brilho', true));
    await page.evaluate(() => escolherEfeitoDosOutros('carimbo', true));
    await page.waitForTimeout(150);
    assert.deepEqual(await doCartao(page, CODIGO_MEU), { codigo: CODIGO_MEU, selo: 'premium_beta', brilho: 1, carimbo: 1, barras: 1 }, `${motor}: ligar de novo não devolveu`);

    // ---- 1b. O banner: quem vê o desliga; o brilho volta para o cartão.
    assert.deepEqual(await bannerDe(page, CODIGO_DELE), { aVista: true, marca: true, brilhoNoBanner: true, brilhoNoCartao: false }, `${motor}: o banner do outro, por padrão`);
    await page.evaluate(() => escolherEfeitoDosOutros('banner', false));
    await page.waitForTimeout(150);
    assert.deepEqual(await bannerDe(page, CODIGO_DELE), { aVista: false, marca: false, brilhoNoBanner: false, brilhoNoCartao: true }, `${motor}: quem vê desligou o banner e ele ficou`);
    assert.deepEqual((await pedidos(page, 'escolher_efeitos_dos_outros')).at(-1), { brilho: true, carimbo: true, moldura: null, selo: null, banner: false });
    await capturarCaixa(page, '#boot-servidores', 'inicial-sem-banner', motor);
    // O cabeçalho da lista de canais também.
    const cabecalho = () => page.evaluate(() => !document.getElementById('canais-servidor-banner').hidden);
    await page.evaluate((icone) => { bannerDesenhado.uri = `data:image/png;base64,${icone}`; pintarBanner(); }, ICONE_PNG);
    assert.equal(await cabecalho(), false, `${motor}: o banner do cabeçalho apareceu desligado`);
    await page.evaluate(() => escolherEfeitoDosOutros('banner', true));
    await page.waitForTimeout(150);
    assert.equal(await cabecalho(), true, `${motor}: ligar não devolveu o banner do cabeçalho`);
    assert.deepEqual(await bannerDe(page, CODIGO_DELE), { aVista: true, marca: true, brilhoNoBanner: true, brilhoNoCartao: false }, `${motor}: ligar não devolveu o banner do cartão`);

    // ---- 2. Chegou de outro aparelho.
    await page.evaluate(() => { mundo.outros = { brilho: false, carimbo: null, moldura: false, selo: null }; __emitir('seele://efeitos-dos-outros'); });
    await page.waitForTimeout(250);
    assert.equal((await doCartao(page, CODIGO_MEU)).brilho, 0, `${motor}: a escolha de outro aparelho não chegou aos cartões`);
    assert.equal(await page.isChecked('#efeito-dos-outros-brilho'), false, `${motor}: a chave não se redesenhou`);
    assert.equal(await page.evaluate(() => document.documentElement.hasAttribute('data-sem-moldura-animada')), true);
    assert.deepEqual(erros, []);
    await contexto.close();
  }

  // ---- 3. Quem tem desliga os próprios (CONFIGURAÇÕES › CONTA).
  {
    const { page, erros, contexto } = await abrir(browser, porta);
    await abrirSecao(page, 'secao-conta');
    await page.locator('#conta-selo:not([hidden])').waitFor();
    assert.equal(await page.isVisible('#conta-efeito-brilho'), true, `${motor}: o Premium · Beta tester sem a chave do brilho`);
    assert.equal(await page.isVisible('#conta-efeito-carimbo'), true, `${motor}: o Premium · Beta tester sem a chave do carimbo`);
    for (const id of ['conta-selo-mostrar', 'conta-efeito-brilho', 'conta-efeito-carimbo']) assert.equal(await page.isChecked(`#${id}`), true);
    await page.evaluate(() => document.getElementById('conta-selo').scrollIntoView({ block: 'center' }));
    await capturarCaixa(page, '#conta-selo', 'conta-meus-efeitos-ligados', motor);
    const antes = Date.now();
    await trocar(page, 'conta-efeito-brilho');
    await page.waitForFunction((c) => !document.querySelector(`.servidor-linha[data-codigo="${c}"] .servidor-brilho`), CODIGO_MEU, { timeout: 3000 });
    const ms = Date.now() - antes;
    assert.deepEqual((await pedidos(page, 'escolher_meus_efeitos')).at(-1), { brilho: false });
    assert.ok((await pedidos(page, 'esquecer_selos_dos_servidores')).length >= 1, `${motor}: os selos não foram esquecidos`);
    let meu = await doCartao(page, CODIGO_MEU);
    assert.deepEqual(meu, { codigo: CODIGO_MEU, selo: 'beta', brilho: 0, carimbo: 1, barras: 1 }, `${motor}: sem o brilho, o meu cartão devia ficar só com o carimbo`);
    assert.equal((await doCartao(page, CODIGO_DELE)).brilho, 1, `${motor}: a escolha do dono mexeu no servidor de outro`);
    console.log(`${motor}: o próprio cartão mudou em ${ms} ms`);
    await trocar(page, 'conta-efeito-carimbo');
    await page.waitForFunction((c) => !document.querySelector(`.servidor-linha[data-codigo="${c}"]`)?.dataset.selo, CODIGO_MEU, { timeout: 3000 });
    meu = await doCartao(page, CODIGO_MEU);
    assert.deepEqual(meu, { codigo: CODIGO_MEU, selo: null, brilho: 0, carimbo: 0, barras: 0 });
    // O selo vai de novo aos servidores abertos (aqui não há sessão: conta-se
    // a chamada de `publicarOSelo`, que é quem manda o `publicar_selo`).
    await page.evaluate(() => { window.__publicou = 0; const original = publicarOSelo; window.publicarOSelo = () => { window.__publicou += 1; return original(); }; });
    await trocar(page, 'conta-selo-mostrar');
    assert.deepEqual((await pedidos(page, 'escolher_meus_efeitos')).at(-1), { selo: false });
    await page.waitForFunction(() => window.__publicou > 0, null, { timeout: 3000 });
    assert.equal(await page.textContent('#conta-selo-nota'), await page.evaluate(() => FRASES_DA_CONTA.efeitosEscondidos));
    await capturarCaixa(page, '#conta-selo', 'conta-meus-efeitos-desligados', motor);
    await voltarAInicial(page);
    await capturarCaixa(page, '#boot-servidores', 'inicial-dono-desligou', motor);

    // ---- 5. O painel mudou (a espera longa: `conta-mudou` com `conta`).
    await abrirSecao(page, 'secao-conta');
    await page.locator('#conta-selo:not([hidden])').waitFor();
    await page.evaluate(() => { Object.assign(mundo.dono, { selo: true, brilho: true, carimbo: false }); __emitir('seele://conta-mudou', { listas: false, aparencia: false, conta: true }); });
    await page.waitForFunction(() => document.getElementById('conta-efeito-brilho').checked && document.getElementById('conta-selo-mostrar').checked, null, { timeout: 3000 });
    assert.equal(await page.isChecked('#conta-efeito-carimbo'), false);
    assert.deepEqual(erros, []);
    await contexto.close();
  }

  // ---- 4. Ao vivo para os outros: o dono mudou noutro lugar.
  {
    const { page, erros, contexto } = await abrir(browser, porta);
    assert.equal((await doCartao(page, CODIGO_MEU)).brilho, 1);
    // O dono (outra conta, noutro computador) desliga o brilho: o serviço
    // muda o selo, a marca anda e a espera longa avisa.
    await page.evaluate(() => { mundo.dono.brilho = false; mundo.marca = 7; });
    const antes = Date.now();
    await page.evaluate(() => __emitir('seele://efeitos-premium', { marca: 7 }));
    await page.waitForFunction((c) => !document.querySelector(`.servidor-linha[data-codigo="${c}"] .servidor-brilho`), CODIGO_MEU, { timeout: 3000 });
    const ms = Date.now() - antes;
    assert.ok(ms < 3000, `${motor}: o cartão de quem vê levou ${ms} ms`);
    assert.equal((await doCartao(page, CODIGO_MEU)).selo, 'beta');
    console.log(`${motor}: o cartão de quem vê mudou em ${ms} ms depois do aviso`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }
  // ---- 4b. O relógio de reserva: sem a espera longa, a marca pública.
  {
    const { page, erros, contexto } = await abrir(browser, porta, { relogio: true });
    await page.clock.runFor(1500);
    assert.equal((await doCartao(page, CODIGO_MEU)).brilho, 1);
    await page.clock.runFor(61_000);
    assert.ok((await pedidos(page, 'marca_dos_efeitos')).length >= 1, `${motor}: o relógio não perguntou a marca`);
    await page.evaluate(() => { mundo.dono.brilho = false; mundo.marca = 3; });
    await page.clock.runFor(61_000);
    await page.clock.runFor(500);
    assert.equal((await doCartao(page, CODIGO_MEU)).brilho, 0, `${motor}: a marca andou e o relógio não releu os selos`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }
  // ---- 4c. A espera longa alinhou (junção 2.0.7 com o tempo real): a
  //     primeira resposta do vigia (`alinhou`) para o relógio de reserva na
  //     hora, sem reler os selos; depois, só o aviso de verdade os relê.
  {
    const { page, erros, contexto } = await abrir(browser, porta, { relogio: true });
    await page.clock.runFor(1500);
    await page.evaluate(() => __emitir('seele://efeitos-premium', { marca: 0, alinhou: true }));
    await page.clock.runFor(500);
    const perguntas = (await pedidos(page, 'marca_dos_efeitos')).length;
    const esquecidos = (await pedidos(page, 'esquecer_selos_dos_servidores')).length;
    assert.equal(esquecidos, 0, `${motor}: o alinhar releu os selos`);
    await page.evaluate(() => { mundo.dono.brilho = false; mundo.marca = 3; });
    await page.clock.runFor(130_000);
    assert.equal((await pedidos(page, 'marca_dos_efeitos')).length, perguntas, `${motor}: o relógio de reserva seguiu perguntando a marca depois de a espera alinhar`);
    assert.equal((await doCartao(page, CODIGO_MEU)).brilho, 1, `${motor}: sem aviso, nada muda`);
    await page.evaluate(() => __emitir('seele://efeitos-premium', { marca: 3, alinhou: false }));
    await page.clock.runFor(500);
    await page.waitForFunction((c) => !document.querySelector(`.servidor-linha[data-codigo="${c}"] .servidor-brilho`), CODIGO_MEU, { timeout: 3000 });
    console.log(`${motor}: a espera alinhou e o relógio de reserva parou (${perguntas} pergunta(s) antes)`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }

  // ---- 6. Movimento reduzido.
  {
    const { page, erros, contexto } = await abrir(browser, porta, { reduzido: true });
    const meu = await doCartao(page, CODIGO_MEU);
    assert.equal(meu.brilho, 0, `${motor}: com movimento reduzido, a faixa nasceu`);
    assert.equal(meu.carimbo, 1, `${motor}: com movimento reduzido, o carimbo (parado) sumiu`);
    await abrirSecao(page, 'secao-aparencia');
    await page.locator('#efeitos-dos-outros').scrollIntoViewIfNeeded();
    for (const nome of ['brilho', 'moldura']) {
      assert.equal(await page.isChecked(`#efeito-dos-outros-${nome}`), false, `${motor}: ${nome} ligado com movimento reduzido`);
      assert.equal(await page.isDisabled(`#efeito-dos-outros-${nome}`), true, `${motor}: ${nome} se muda com movimento reduzido`);
    }
    for (const nome of ['carimbo', 'selo', 'banner']) assert.equal(await page.isChecked(`#efeito-dos-outros-${nome}`), true);
    assert.equal(await page.textContent('#efeitos-dos-outros-nota'), await page.evaluate(() => FRASES_DOS_EFEITOS_DOS_OUTROS.pelosistema));
    assert.equal(await page.evaluate(() => document.documentElement.hasAttribute('data-sem-moldura-animada')), true);
    await capturarCaixa(page, '#painel-aparencia', 'aparencia-movimento-reduzido', motor);
    assert.deepEqual(erros, []);
    await contexto.close();
  }

  // ---- 7. Perfis: o selo dos outros, a moldura animada e a Prisma.
  {
    const { page, erros, contexto } = await abrir(browser, porta);
    await page.evaluate((r) => {
      r.perfis_revision = 1;
      __tabela.snapshot = r;
      for (const secao of document.querySelectorAll('section.tela')) secao.hidden = true;
      $('tela-sessao').hidden = false;
      desenhar(r);
    }, retrato());
    await page.waitForFunction(() => typeof seloDe === 'function' && seloDe(3) !== null);
    await page.evaluate(() => desenhar(__tabela.snapshot));
    await page.waitForTimeout(200);
    const lerPerfis = () => page.evaluate(() => [1, 2, 3].map((id) => {
      const li = document.querySelector(`#lista-roster li.pessoa[data-pessoa-id="${id}"]`);
      const cartao = (() => { const c = montarCartaoDoPerfil(id); document.body.append(c); return c; })();
      const foto = cartao.querySelector('.perfil-cartao-foto');
      const r = {
        id,
        seloNaLista: li?.querySelector('.selo-icone')?.dataset.selo ?? null,
        seloNoCartao: cartao.querySelector('.selo-pastilha')?.dataset.selo ?? null,
        efeito: foto?.dataset.efeito ?? null,
        animacao: foto ? getComputedStyle(foto).animationName : null,
        camadas: foto ? ['::before', '::after'].map((c) => getComputedStyle(foto, c).animationName).filter((n) => n !== 'none') : null,
      };
      cartao.remove();
      return r;
    }));
    const antes = await lerPerfis();
    assert.deepEqual(antes.map((p) => [p.seloNaLista, p.efeito]), [['premium_beta', 'pulso'], ['premium', 'aurora'], ['beta', 'prisma']], `${motor}: o padrão dos perfis`);
    assert.ok(antes.every((p) => p.camadas?.length && p.animacao === 'none'), `${motor}: uma moldura não anima por padrão`);
    // Um cartão que já está na tela: o redesenho dos perfis o reveste pela
    // moldura (sem selo passado), e a Prisma tem de continuar.
    await page.evaluate(() => { const c = montarCartaoDoPerfil(3); c.id = 'cartao-que-fica'; document.body.append(c); });
    await page.evaluate(() => escolherEfeitoDosOutros('selo', false));
    await page.evaluate(() => escolherEfeitoDosOutros('moldura', false));
    await page.waitForTimeout(300);
    await page.evaluate(() => redesenharOsPerfis());
    assert.equal(await page.evaluate(() => document.querySelector('#cartao-que-fica .perfil-cartao-foto').dataset.efeito), 'prisma',
      `${motor}: no redesenho, com os selos escondidos, a Prisma do cartão na tela virou outra`);
    const depois = await lerPerfis();
    assert.equal(depois[0].seloNaLista, 'premium_beta', `${motor}: o próprio selo sumiu da lista`);
    assert.deepEqual(depois.slice(1).map((p) => [p.seloNaLista, p.seloNoCartao]), [[null, null], [null, null]], `${motor}: o selo dos outros ficou`);
    assert.equal(depois[2].efeito, 'prisma', `${motor}: com os selos escondidos, a Prisma virou ${depois[2].efeito}`);
    assert.ok(depois.every((p) => p.animacao === 'none' && p.camadas.length === 0), `${motor}: a moldura continua animando: ${JSON.stringify(depois)}`);
    assert.ok(depois.every((p) => p.efeito), `${motor}: o anel parado sumiu`);
    await capturar(page, 'perfis-sem-selo-e-moldura-parada', motor);
    assert.deepEqual(erros, []);
    await contexto.close();
  }

  // ---- 8. No celular, a 390×844 (junção 2.0.7 com a design-celular, pedido
  // do coordenador): AJUSTES › Aparência mostra os interruptores dos efeitos
  // especiais dos outros, à vista e com alvo de toque, depois dos dois cartões
  // que o celular renomeia («Cores do SEELE» e o contraste), e desligar um
  // deles chega à escolha e ao cartão da inicial.
  {
    const { page, erros, contexto } = await abrir(browser, porta, { largura: 390, celular: true });
    assert.equal(await page.evaluate(() => document.documentElement.dataset.casca), 'celular', `${motor}: a casca não é a do celular`);
    await page.click('#cel-lugar-voce');
    await page.click('.cel-lugar-corpo[data-lugar="voce"] [data-linha="ajustes"]');
    await page.waitForTimeout(200);
    await page.click('#secao-aparencia');
    await page.waitForSelector('#painel-aparencia:not([hidden])');
    const visto = await page.evaluate(() => {
      const painel = document.getElementById('painel-aparencia');
      const cartoes = [...painel.querySelectorAll('.aparencia-cartao')];
      const bloco = document.getElementById('efeitos-dos-outros');
      const chaves = [...bloco.querySelectorAll('input[type="checkbox"]')].map((c) => {
        const rotulo = document.querySelector(`label[for="${c.id}"]`) ?? c.closest('label');
        const caixa = (rotulo ?? c).getBoundingClientRect();
        return { id: c.id, ligado: c.checked, alvo: Math.round(caixa.height), largo: caixa.right <= innerWidth + 0.5 };
      });
      return {
        primeiro: cartoes[0]?.querySelector('.cel-cores legend')?.textContent ?? null,
        temas: [...cartoes[0].querySelectorAll('.cel-cores input:enabled')].map(c => c.value).sort(),
        depoisDosCartoes: cartoes.every((c) => c.compareDocumentPosition(bloco) & Node.DOCUMENT_POSITION_FOLLOWING),
        blocoNaoRenomeado: !bloco.matches('.aparencia-cartao'),
        aVista: bloco.checkVisibility(),
        chaves,
      };
    });
    assert.equal(visto.primeiro, 'Cores do SEELE', `${motor} celular: o primeiro cartão da Aparência: ${JSON.stringify(visto)}`);
    assert.deepEqual(visto.temas, ['claro', 'escuro', 'sistema']);
    assert.ok(visto.depoisDosCartoes && visto.blocoNaoRenomeado, `${motor} celular: os efeitos não vêm depois dos cartões renomeados: ${JSON.stringify(visto)}`);
    assert.ok(visto.aVista, `${motor} celular: o bloco dos efeitos não está à vista na Aparência`);
    for (const nome of ['brilho', 'carimbo', 'moldura', 'selo', 'banner']) {
      const chave = visto.chaves.find((c) => c.id === `efeito-dos-outros-${nome}`);
      assert.ok(chave?.ligado, `${motor} celular: a chave ${nome} não está ligada: ${JSON.stringify(visto.chaves)}`);
      assert.ok(chave.alvo >= 44 && chave.largo, `${motor} celular: a chave ${nome} não tem alvo de toque de 44 px dentro da tela: ${JSON.stringify(chave)}`);
    }
    await page.locator('#efeitos-dos-outros').scrollIntoViewIfNeeded();
    const arquivo = path.join(PASTA, `celular-aparencia-efeitos-390-${motor}.png`);
    await page.screenshot({ path: arquivo });
    console.log(`captura: ${arquivo}`);
    await trocar(page, 'efeito-dos-outros-brilho');
    assert.deepEqual((await pedidos(page, 'escolher_efeitos_dos_outros')).at(-1), { brilho: false, carimbo: null, moldura: null, selo: null, banner: null }, `${motor} celular: desligar o brilho não chegou à escolha`);
    assert.equal((await doCartao(page, CODIGO_MEU)).brilho, 0, `${motor} celular: quem vê desligou o brilho e a faixa ficou na inicial`);
    console.log(`${motor} 8. celular 390: os efeitos dos outros em Aparência, depois de «${visto.primeiro}», com ${visto.chaves.length} chaves de toque`);
    assert.deepEqual(erros, []);
    await contexto.close();
  }
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  try {
    for (const motor of SO ? [SO] : ['chromium', 'webkit']) {
      const browser = await pw[motor]().launch({ headless: true });
      try {
        await rodar(motor, browser, porta);
      } finally {
        await browser.close();
      }
      console.log(`${motor}: efeitos opcionais PASS`);
    }
    console.log('efeitos opcionais: quem vê e quem tem desligam e ligam ao vivo, com movimento reduzido e nos perfis PASS');
  } finally {
    server.close();
  }
})().catch((e) => { console.error(e); process.exit(1); });
