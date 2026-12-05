// UI de produto, ponte fixture: os servidores na tela inicial e o cabeçalho
// da coluna de canais sem IP (pedido do dono de 04/12, «nada de IP à vista»).
//
// 1. Os cartões de «Onde você está»: embaixo do nome, o `seele://nome` do
//    servidor, se o serviço de contas o conferiu (`nomes_dos_servidores`),
//    senão o código do servidor (`codigo` da lista de conhecidos); nunca o
//    IP:porta. Com banner guardado (`tem_banner`, bytes por
//    `banner_do_conhecido`), o cartão traz a faixa 3:1 atrás, com o ícone por
//    cima; sem banner, o cartão de sempre.
// 2. O cabeçalho da coluna de canais: «Seu servidor» quando ele roda aqui;
//    senão o `seele://nome`, ou o código (`codigo_do_servidor_da_sessao`).
// 3. GIF que se mexe: com `prefers-reduced-motion: reduce`, o ícone e o
//    banner animados param no 1º quadro.
// 4. O brilho Premium (escolha do dono de 04/12, efeito B): o cartão cujo
//    código tem selo do servidor conferido (`selos_dos_servidores`) ganha a
//    faixa de luz no banner (ou no cartão, sem banner), animada só por
//    `transform`; selo vencido ou ausente, nada; com movimento reduzido, a
//    faixa some; fora da tela, ela para. `data-selo` leva o tipo.
//
// `--antes` só tira as capturas (o estado de antes da mudança); sem ele, as
// afirmações valem. `--mutante` devolve o endereço ao cartão, e a bancada
// reprova. `--custo` mede, como a proposta do brilho, a thread principal com
// e sem o brilho (CDP Performance, 5 s cada) e grava `custo.json`. As
// capturas vão para `SEELE_CAPTURAS` (ou a pasta temporária).
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { servir, respostas, retrato } = require('./telas.cjs');
const pw = require('./playwright.cjs');

const ANTES = process.argv.includes('--antes');
const MUTANTE = process.argv.includes('--mutante');
const CUSTO = process.argv.includes('--custo');
const PASTA = process.env.SEELE_CAPTURAS || fs.mkdtempSync(path.join(os.tmpdir(), 'servidores-na-inicial-'));
const SUFIXO = ANTES ? 'antes' : 'depois';

const ICONE_GIF = 'R0lGODlhQABAAIEAAP/mlv+qWigYSAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQADAAAACwAAAAAQABAAAAI/wAFCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJUmCAkyhRlnyYsqXLlQhdypwJc+DMmy9X4tyZUyTPnyl94ky4E+RQhkc53oy4dCNNik8zyrw4VWpPi1WxXqW6VWJWjF8nduUatGJYsCcBqFULteXHtXDZMnXbMa5diGMv2t3Lki7HvXcd5q0ImG/DwRQLB0bqV6PiuIIbZ3wMN3LZjZTXWlZZl3Lfy5g9f+b8V/Fc0KEN40UsNm3ltqjRxj49G3bt0aRl38Z90qpks6wZ/wYenOhZrccVNlW6XHlz5s8JFg0JtDrJ6jxhYk8udHvvmgWtgxN3zn28+fPo06tfz769+/fwMQYEACH5BAEMAAMALCcAGQAVAB0Agf/mlv+qWigYSAAAAAiBAAcIHEhwQICDAQQUXDgQIUIBEBkSFODwIMSIEi9WTHgxI8SNFxUuDAky5EiNFUOKnIjSocqTH1OaLEhSZkeYJTHitLlyZM6eDHNKBECUqMGHQ4sqBSBx4NKnTZ9KTSpVKcOqUwtihap1q9WuXo2CDXuVbFmvUbc2FYh1LcGlbgMCACH5BAEMAAMALBkAJwAdABUAgf/mlv+qWigYSAAAAAiDAAcIHEiwIEEBCAMEMMiw4QCEEBUqdEgRYkKJEykatHgR40KNBy16VCgA5ECOIwNALAigZcuQHT2uFOiy5suHAlKSnGmz5wCdO1f2HAqUY8mhPlMaHYCUqMylTZMG5Ugzak2BKo2WrGr1pkCqBLu6NMk1KtmyTc+i9al27di2Ya/CDQgAIfkEAQwAAwAsCgAnAB4AFQCB/+aW/6paKBhIAAAACIAABwgUCKBgwYEIEypMaLDhwYUQETqcGDHixIsVF16kmFHiRo4dB3wEKVCASZMMRzYceLIlSoIqDZZ06RJmTAADAgSgeVKnzZECdQodOvTnx5xEkwo1ylGp04FHgzpNmlImwqlUQw7o6fSk1pk8W34FG/bl2LJmx24Nq1ZhTYQBAQAh+QQBDAADACwFABkAFAAdAIH/5pb/qlooGEgAAAAIhAAHCBQIoGDBgQgTDjDI8KDCgQ0jPlwYUaLCihYRYqyYcGNGgh4ZdgxpcCRJABdJPjw5MeREkBxfQmQYoKYAATIH1tx586bMnUB74nwoAChPoUSLGg2ANKHQpUx7Ou0JNerQgUKVQr0qMKvWpVOzVlXo9WvNpF6NTix78+xLtlzfNh0YEAAh+QQBDAADACwFAAoAFAAeAIH/5pb/qlooGEgAAAAIhAAHCBxIEIBBgwQTFjzIEIDChQ0ZPhwQseLDihEVYrQIcePBhB4bggz5sWNIjSQvplS5caLAli4HinQpIIDNADEHCth582bMnTx7BhAwEWhNoUAfGhU6dKdCo0d7Gk0IlelUglWRJsW6VKtTrkCtbgUb9eZYsmKJKg2L9GfQnjkFlo0ZEAAh+QQBDAADACwKAAUAHgAUAIH/5pb/qlooGEgAAAAIgwAHCBxIsCBBAAgTGlzIcEDChwobNoRIEYDEhRUrXiyYkaJBASBBHuzoUWDIkyIdkoRoEuXJACpXKnT5MkAAmQ8H0BRgsyfOhDt7Cv2p06XQoTiL1jxqM2bHliGZ9hQgkOTApUdDjsxZMCpTrRsJgpR6MmxBsmDNEvyaUq3BqVTdDgwIACH5BAEMAAMALBgABQAeABQAgf/mlv+qWigYSAAAAAh6AAcIFCigoMGBCBMqRGiw4cGFEAc6nCggIkSKFC0qxDhRI0ODAUKKFPlQIICTJxMKGMmypUmUMAEMbElT5ICYOAXWrImz54CdNHvm/AlUpFCfJDGGPDqU40GmMSVyfAk15ceGCKui9Ji1KteuUL+CFSo24dGyC6MiDAgAOw==';
const BANNER_GIF = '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';
const ICONE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAmklEQVR4nO3aQQmEAABE0e9nI5jDGIYwgiH2sCEMZiIzyCLy0XcfGJjrDOMyUyZxEidxEidxEidxEidxEidxEidxEidxn7OBfftxsWn9PmgBiZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iRvew9PNJE7iJE7iJE7iJE7iJE7iJE7ivLvAvw7ylgTpD5qn1wAAAABJRU5ErkJggg==';
const bytes = (b64) => Array.from(Buffer.from(b64, 'base64'));

const CODIGO_A = '7JYFP-0GJV9-SRZ2E-1AVFY';
const CODIGO_B = '040G2-08104-0G208-1040A';
const agora = Math.floor(Date.now() / 1000);

const CONHECIDOS = [
  { alvo: '216.238.100.11:9000', apelido: 'Alex', voice_room: null, visto_em: agora - 120,
    nome: 'Esquiz0boys', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_A, tem_banner: true, tem_icone_animado: true },
  { alvo: '216.238.100.11:9001', apelido: 'Alex', voice_room: null, visto_em: agora - 7200,
    nome: 'Clube do Vale', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_B, tem_banner: false, tem_icone_animado: false },
  // Uma linha de antes da impressão: sem código. Não há o que mostrar além do
  // nome — e o endereço continua fora.
  { alvo: '192.168.0.39:8383', apelido: 'Alex', voice_room: null, visto_em: agora - 86400 * 3,
    nome: 'Casa', caminhos: [], bilhete: null, impressao: null, caminho_bps: null },
];

const IP = /\b\d{1,3}(\.\d{1,3}){3}(:\d+)?\b/;

/** O selo que o Rust devolveria, já conferido: o de A, Premium, por um dia. */
const SELOS_PADRAO = { '7JYFP-0GJV9-SRZ2E-1AVFY': { tipo: 'premium', valido_ate: agora + 86400 } };

async function abrir(browser, porta, largura, { reduzido = false, semNomes = false, selos = SELOS_PADRAO } = {}) {
  const page = await browser.newPage({ viewport: { width: largura, height: largura < 600 ? 844 : 900 }, reducedMotion: reduzido ? 'reduce' : 'no-preference' });
  const erros = [];
  page.on('pageerror', (e) => erros.push(e.message));
  if (MUTANTE) {
    await page.route('**/camada-servidores.js', (route) => route.fulfill({
      contentType: 'text/javascript',
      body: fs.readFileSync(path.join(__dirname, '../ui/camada-servidores.js'), 'utf8')
        .replace('const apoio = apoioDoConhecido(conhecido);', 'const apoio = conhecido.alvo;'),
    }));
  }
  await page.addInitScript((t) => {
    window.__tabela = t.tabela;
    window.calls = [];
    const uri = (tipo, b64) => `data:${tipo};base64,${b64}`;
    t.tabela.banner_do_conhecido = ({ alvo }) => (alvo === '216.238.100.11:9000' ? uri('image/gif', t.banner) : null);
    t.tabela.icone_animado_do_conhecido = ({ alvo }) => (alvo === '216.238.100.11:9000' ? uri('image/gif', t.icone) : null);
    t.tabela.selos_dos_servidores = ({ codigos }) => Object.fromEntries((codigos || []).filter((c) => t.selos[c]).map((c) => [c, t.selos[c]]));
    t.tabela.nomes_dos_servidores = t.semNomes ? () => ({}) : ({ codigos }) => Object.fromEntries((codigos || []).filter((c) => c === '7JYFP-0GJV9-SRZ2E-1AVFY').map((c) => [c, 'esquiz0boys']));
    window.__TAURI__ = {
      core: { invoke: async (cmd, args) => { calls.push({ cmd, args }); const r = window.__tabela[cmd]; return typeof r === 'function' ? r(args) : (r ?? null); } },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, { tabela: respostas({ snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], conhecidos: CONHECIDOS, contatos_da_agenda: [] }), banner: BANNER_GIF, icone: ICONE_GIF, semNomes, selos });
  await page.goto(`http://127.0.0.1:${porta}`);
  await page.locator('#botao-hospedar').waitFor({ state: 'attached' });
  await page.waitForTimeout(600);
  return { page, erros };
}

async function capturar(page, nome) {
  const arquivo = path.join(PASTA, `${nome}-${SUFIXO}.png`);
  await page.screenshot({ path: arquivo, fullPage: false });
  console.log(`captura: ${arquivo}`);
}

/** O estado do brilho de cada cartão da inicial. */
async function brilhos(page) {
  return page.locator('#boot-servidores-lista li .servidor-linha').evaluateAll((linhas) => linhas.map((linha) => {
    const brilho = linha.querySelector('.servidor-brilho');
    const animacao = brilho?.getAnimations()[0];
    return {
      premium: linha.classList.contains('premium'),
      selo: linha.dataset.selo ?? null,
      noBanner: Boolean(brilho?.closest('.servidor-banner')),
      visivel: Boolean(brilho) && getComputedStyle(brilho).display !== 'none',
      nome: animacao?.animationName ?? null,
      estado: animacao?.playState ?? null,
      // As propriedades que a animação mexe: só `transform` fica no compositor.
      propriedades: animacao ? [...new Set(animacao.effect.getKeyframes().flatMap((q) => Object.keys(q)))]
        .filter((k) => !['offset', 'computedOffset', 'easing', 'composite'].includes(k)) : [],
    };
  }));
}

/** Para o brilho na passagem (por padrão 6,2 s do ciclo de 7 s, como a proposta) e captura o cartão. */
async function capturarOBrilho(page, nome, indice = 0, ms = 6200) {
  await page.evaluate((ms) => {
    for (const a of document.querySelectorAll('.servidor-brilho')) for (const x of a.getAnimations()) { x.pause(); x.currentTime = ms; }
  }, ms);
  const arquivo = path.join(PASTA, `${nome}-${SUFIXO}.png`);
  await page.locator('#boot-servidores-lista li').nth(indice).screenshot({ path: arquivo });
  console.log(`captura: ${arquivo}`);
}

async function custo(page, segundos = 5) {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Performance.enable');
  const ler = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value]));
  const a = await ler();
  await page.waitForTimeout(segundos * 1000);
  const b = await ler();
  const ms = (k) => ((b[k] - a[k]) * 1000 / segundos).toFixed(1);
  return { tarefa_ms_s: ms('TaskDuration'), estilo_ms_s: ms('RecalcStyleDuration'), layout_ms_s: ms('LayoutDuration'), script_ms_s: ms('ScriptDuration') };
}

async function sessao(page, { guardado = false } = {}) {
  await page.evaluate(async ({ guardado, codigo }) => {
    window.__tabela.onde_estou = guardado ? 'Guardado' : 'Remoto';
    window.__tabela.codigo_do_servidor_da_sessao = codigo;
    window.__tabela.fala_o_banner = true;
    window.__tabela.banner_do_servidor = () => window.__tabela.banner_do_conhecido({ alvo: '216.238.100.11:9000' });
    window.__tabela.icone_animado_do_servidor = () => window.__tabela.icone_animado_do_conhecido({ alvo: '216.238.100.11:9000' });
    alvoDoServer = '216.238.100.11:9000';
    for (const secao of document.querySelectorAll('section.tela')) secao.hidden = true;
    $('tela-sessao').hidden = false;
  }, { guardado, codigo: CODIGO_A });
  const r = retrato({ server: 'Esquiz0boys', banner_do_servidor: { hash: '5b'.repeat(32), tipo: 'Gif', bytes: 8000 }, icone_animado_do_servidor: { hash: '1c'.repeat(32), tipo: 'Gif', bytes: 2000 } });
  await page.evaluate((r) => { window.__tabela.snapshot = r; desenhar(r); }, r);
  await page.waitForTimeout(500);
  await page.evaluate((r) => desenhar(r), r);
  await page.waitForTimeout(400);
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  try {
    const browser = await pw.chromium().launch({ headless: true });
    try {
      if (CUSTO) {
        const medidas = {};
        for (const [caso, selos] of [['sem_brilho', {}], ['brilho', SELOS_PADRAO]]) {
          const { page } = await abrir(browser, porta, 1440, { selos });
          await page.waitForTimeout(800);
          medidas[caso] = await custo(page);
          await page.close();
        }
        fs.writeFileSync(path.join(PASTA, 'custo.json'), JSON.stringify(medidas, null, 2));
        console.log(JSON.stringify(medidas, null, 2));
        return;
      }
      for (const largura of [1440, 390]) {
        const { page, erros } = await abrir(browser, porta, largura);
        await capturar(page, `inicial-${largura}`);
        if (!ANTES) {
          await page.waitForTimeout(300);
          const [a, b] = await brilhos(page);
          assert.equal(a.premium, true, 'o cartão com selo Premium ficou sem a classe premium');
          assert.equal(a.selo, 'premium');
          assert.equal(a.noBanner, true, 'o brilho não passa no banner');
          assert.equal(a.visivel, true);
          assert.equal(a.nome, 'servidor-brilho');
          assert.equal(a.estado, 'running');
          assert.deepEqual(a.propriedades, ['transform'], 'o brilho anima algo além de transform');
          assert.equal(b.premium, false, 'o cartão sem selo brilha');
          assert.equal(b.selo, null);
          assert.equal(await page.locator('#boot-servidores-lista li').nth(1).locator('.servidor-brilho').count(), 0);
          await capturarOBrilho(page, `brilho-${largura}`);
        }
        if (!ANTES) {
          const linhas = await page.locator('#boot-servidores-lista li').evaluateAll((lis) => lis.map((li) => li.innerText));
          assert.equal(linhas.length, 3, 'a lista de servidores mudou de tamanho');
          for (const texto of linhas) assert.doesNotMatch(texto, IP, `IP à vista num cartão: ${texto}`);
          assert.match(linhas[0], /seele:\/\/esquiz0boys/, 'o cartão com nome não mostra o seele://');
          assert.match(linhas[1], /040G2-08104-0G208-1040A/, 'o cartão sem nome não mostra o código');
          const comBanner = page.locator('#boot-servidores-lista li').nth(0);
          assert.equal(await comBanner.locator('.servidor-banner img').count(), 1, 'o cartão com banner ficou sem a faixa');
          assert.equal(await page.locator('#boot-servidores-lista li').nth(1).locator('.servidor-banner').count(), 0, 'o cartão sem banner ganhou faixa');
        }
        if (!ANTES) assert.deepEqual(erros, []);
        await sessao(page);
        await capturar(page, `cabecalho-${largura}`);
        if (!ANTES) {
          const apoio = await page.locator('#canais-servidor-apoio').innerText();
          assert.doesNotMatch(apoio, IP, `IP no cabeçalho: ${apoio}`);
          assert.equal(apoio, 'seele://esquiz0boys');
          assert.deepEqual(erros, []);
        }
        await page.close();
      }
      if (!ANTES) {
        // O código, sem nome, no cabeçalho; e «Seu servidor» de quem hospeda.
        const { page, erros } = await abrir(browser, porta, 1440, { semNomes: true });
        await sessao(page);
        assert.equal(await page.locator('#canais-servidor-apoio').innerText(), CODIGO_A);
        await page.close();
        const aqui = await abrir(browser, porta, 1440);
        await sessao(aqui.page, { guardado: true });
        assert.equal(await aqui.page.locator('#canais-servidor-apoio').innerText(), 'Seu servidor');
        assert.deepEqual([...erros, ...aqui.erros], []);
        await aqui.page.close();

        // O brilho: selo vencido ou ausente, nada; Beta tester sem Premium, o
        // tipo sem a faixa; sem banner, a faixa no cartão; fora da tela, para.
        for (const [caso, selos] of [
          ['vencido', { [CODIGO_A]: { tipo: 'premium', valido_ate: agora - 1 } }],
          ['sem-selo', {}],
          ['tipo-desconhecido', { [CODIGO_A]: { tipo: 'ouro', valido_ate: agora + 86400 } }],
        ]) {
          const neg = await abrir(browser, porta, 1440, { selos });
          const [a] = await brilhos(neg.page);
          assert.equal(a.premium, false, `selo ${caso}: o cartão brilha`);
          assert.equal(a.selo, null, `selo ${caso}: o cartão leva data-selo`);
          assert.equal(await neg.page.locator('.servidor-brilho').count(), 0, `selo ${caso}: sobrou faixa`);
          if (caso === 'vencido') await capturarOBrilho(neg.page, 'brilho-vencido-1440');
          assert.deepEqual(neg.erros, []);
          await neg.page.close();
        }
        const beta = await abrir(browser, porta, 1440, { selos: { [CODIGO_A]: { tipo: 'beta', valido_ate: agora + 86400 } } });
        const [soBeta] = await brilhos(beta.page);
        assert.equal(soBeta.selo, 'beta');
        assert.equal(soBeta.premium, false, 'o Beta tester sem Premium ganhou o brilho');
        await beta.page.close();
        // O selo vence com a tela aberta: o brilho sai na hora.
        const breve = await abrir(browser, porta, 1440, { selos: { [CODIGO_A]: { tipo: 'premium_beta', valido_ate: Date.now() / 1000 + 2 } } });
        assert.equal((await brilhos(breve.page))[0].premium, true);
        await breve.page.waitForTimeout(3200);
        assert.equal((await brilhos(breve.page))[0].premium, false, 'o selo venceu e o brilho ficou');
        await breve.page.close();
        for (const largura of [1440, 390]) {
          const sem = await abrir(browser, porta, largura, { selos: { [CODIGO_B]: { tipo: 'premium', valido_ate: agora + 86400 } } });
          const [, b] = await brilhos(sem.page);
          assert.equal(b.premium, true);
          assert.equal(b.noBanner, false);
          assert.equal(b.visivel, true);
          await capturarOBrilho(sem.page, `brilho-sem-banner-${largura}`, 1, 5800);
          await sem.page.close();
        }
        const longe = await abrir(browser, porta, 1440);
        await longe.page.evaluate(() => { $('boot-servidores').style.transform = 'translateY(6000px)'; });
        await longe.page.waitForTimeout(400);
        assert.equal((await brilhos(longe.page))[0].estado, 'paused', 'fora da tela, o brilho continua andando');
        await longe.page.evaluate(() => { $('boot-servidores').style.transform = ''; });
        await longe.page.waitForTimeout(400);
        assert.equal((await brilhos(longe.page))[0].estado, 'running', 'de volta à tela, o brilho não anda');
        assert.deepEqual(longe.erros, []);
        await longe.page.close();

        // Movimento reduzido: o banner e o ícone animados param no 1º quadro.
        const calmo = await abrir(browser, porta, 1440, { reduzido: true });
        const fontes = await calmo.page.locator('#boot-servidores-lista li').nth(0).locator('img').evaluateAll((imgs) => imgs.map((i) => i.currentSrc || i.src));
        assert.ok(fontes.length >= 1, 'o cartão animado ficou sem imagem');
        for (const f of fontes) assert.doesNotMatch(f, /^data:image\/gif/, 'com movimento reduzido, um GIF continua se mexendo no cartão');
        // Desde a 2.0.6 (efeitos dos outros), a faixa nem nasce: o selo fica
        // no `data-selo`, e nada anima nem ocupa o compositor.
        const [calmoA] = await brilhos(calmo.page);
        assert.equal(calmoA.selo, 'premium');
        assert.equal(calmoA.premium, false, 'com movimento reduzido, o cartão ainda leva a classe do brilho');
        assert.equal(calmoA.visivel, false, 'com movimento reduzido, a faixa de luz continua à vista');
        assert.equal(await calmo.page.locator('.servidor-brilho').count(), 0, 'com movimento reduzido, a faixa nasceu');
        await capturar(calmo.page, 'inicial-1440-movimento-reduzido');
        assert.deepEqual(calmo.erros, []);
        await calmo.page.close();
      }
      console.log(ANTES ? 'capturas de antes tiradas' : 'servidores na inicial: sem IP, banner no cartão, GIF parado com movimento reduzido, brilho Premium só com selo PASS');
    } finally {
      await browser.close();
    }
  } finally {
    server.close();
  }
})().catch((e) => { console.error(e); process.exit(1); });
