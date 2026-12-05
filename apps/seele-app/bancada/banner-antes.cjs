// **O cartão do servidor mostra o banner antes da primeira entrada**
// (conserto «banner antes», relato do dono de 05/12, app 2.0.4 no Mac e no
// Windows: «Ele não puxa o banner. Tem que entrar a primeira vez para ele
// puxar. Tem que puxar o banner de começo.»).
//
// # De onde vêm os dados
//
// Não são inventados aqui. O produtor em Rust
// (`crates/seele-core/tests/conta_no_aparelho.rs`, `bancada_banner_antes`,
// ignorado por padrão) sobe o **serviço de contas de verdade**, faz o papel da
// frota nas rotas `/interno/` e roda o **núcleo de verdade** em dois
// aparelhos: o PC entrou em dois servidores — `esquiz0boys`, na VPS (cego,
// com a aparência real nas contas), e `Casa do Alex`, hospedado em casa (não
// cego, sem servidor na VPS) — e sincronizou; o notebook entra na conta e
// recebe os dois pela sincronia. O produtor grava a lista do notebook (o que o
// comando `conhecidos` devolveria) e as imagens guardadas em três fases:
//
// - `antes`: a lista que chegou pela conta (o defeito: sem banner);
// - `depois`: depois de `trazer_aparencias_da_vps` (o banner e o ícone
//   animado da VPS, sem entrar);
// - `trocado`: o dono trocou o banner pelo painel, e uma rodada da conta
//   (`seele://servidores-da-conta`) o traz.
//
// A bancada desenha a tela inicial de verdade (`ui/`, sem troca) com essas
// listas, no Chromium e no WebKit, e confere:
//
// 1. em `antes`, o cartão da VPS desenha do disco, sem banner, e nada pisca
//    enquanto a aparência é pedida;
// 2. em `depois`, o cartão da VPS tem a faixa do banner visível, com a imagem
//    carregada e o ícone animado no ladrilho; o da casa (não cego, sem VPS)
//    continua sem banner, como antes;
// 3. em `trocado`, o banner do cartão é o novo (o cache das imagens não
//    devolve o velho).
//
// E captura os cartões em 1440, 1024, 390 e numa janela pequena (720×520),
// com e sem banner, para a revisão do tamanho dos cartões.
//
// `--mutante=chamada` tira a chamada depois do desenho (reprova em 2);
// `--mutante=cache` tira a versão da chave do cache (reprova em 3);
// `--mutante=evento` tira o ouvinte da rodada da conta (reprova em 3).
//
// Rodar:  node apps/seele-app/bancada/banner-antes.cjs [--mutante=…] [--so-capturar]
//         (SEELE_CAPTURAS=<pasta>; PLAYWRIGHT=<pasta do playwright> quando ele
//         não está instalado aqui; SEELE_BANCADA_DADOS=<pasta com fases.json>
//         para não rodar o produtor de novo)

const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { servir, respostas } = require('./telas.cjs');
const engines = require('./playwright.cjs');

const MUTANTE = process.argv.find((a) => a.startsWith('--mutante='))?.slice('--mutante='.length) ?? null;
const SO_CAPTURAR = process.argv.includes('--so-capturar');
const PASTA = process.env.SEELE_CAPTURAS || fs.mkdtempSync(path.join(os.tmpdir(), 'banner-antes-'));
fs.mkdirSync(PASTA, { recursive: true });
const RAIZ = path.resolve(__dirname, '../../..');

const VPS = '216.238.100.11:9000';
const CASA = '192.168.0.39:8383';

// ------------------------------------------------------------- os dados

/** Os GIFs de verdade (animados) das bancadas do banner, e um segundo banner com outra paleta. */
function imagensDaBancada(pasta) {
  const fonte = fs.readFileSync(path.join(__dirname, 'servidores-na-inicial.cjs'), 'utf8');
  const banner = Buffer.from(fonte.match(/const BANNER_GIF = '([^']+)'/)[1], 'base64');
  const icone = Buffer.from(fonte.match(/const ICONE_GIF = '([^']+)'/)[1], 'base64');
  // O banner trocado pelo painel: o mesmo desenho com a tabela de cores
  // girada (a tabela global começa no byte 13; o tamanho vem do byte 10).
  const outro = Buffer.from(banner);
  const cores = 3 * (2 ** ((outro[10] & 0x07) + 1));
  const tabela = Buffer.from(outro.subarray(13, 13 + cores));
  for (let i = 0; i < cores; i++) outro[13 + i] = tabela[(i + 3) % cores];
  assert.notDeepEqual(outro, banner);
  fs.writeFileSync(path.join(pasta, 'banner-1.gif'), banner);
  fs.writeFileSync(path.join(pasta, 'banner-2.gif'), outro);
  fs.writeFileSync(path.join(pasta, 'icone-animado.gif'), icone);
}

function fases() {
  let pasta = process.env.SEELE_BANCADA_DADOS;
  if (!pasta) {
    pasta = fs.mkdtempSync(path.join(os.tmpdir(), 'banner-antes-dados-'));
    imagensDaBancada(pasta);
    console.log('produtor: o serviço de contas e o núcleo de verdade (cargo test … bancada_banner_antes)');
    execFileSync('cargo', ['test', '-q', '-p', 'seele-core', '--test', 'conta_no_aparelho', 'bancada_banner_antes', '--', '--ignored'], {
      cwd: RAIZ,
      env: { ...process.env, SEELE_BANCADA_SAIDA: pasta, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS || '3' },
      stdio: ['ignore', 'inherit', 'inherit'],
    });
  }
  const dados = JSON.parse(fs.readFileSync(path.join(pasta, 'fases.json'), 'utf8'));
  for (const fase of ['antes', 'depois', 'trocado']) assert.ok(dados[fase]?.conhecidos?.length === 2, `fase ${fase} sem os dois servidores`);
  return dados;
}

// ------------------------------------------------------------- a página

const TROCAS = {
  chamada: { 'camada-servidores.js': [['  desenharServidoresNaEntrada(conhecidos);\n  void trazerAsAparenciasDaVps();\n', '  desenharServidoresNaEntrada(conhecidos);\n']] },
  cache: { 'camada-servidores.js': [['|${conhecido.visto_em ?? 0}|${versao}`', '|${conhecido.visto_em ?? 0}`']] },
  evento: { 'camada-servidores.js': [['  listen("seele://servidores-da-conta", () => {', '  listen("seele://nada-que-chegue", () => {']] },
};

function ponte(t) {
  window.__fases = t.fases;
  window.__fase = 'antes';
  window.__chamadas = 0;
  window.__trocar = false;
  window.__ouvintes = {};
  // A primeira resposta espera a bancada capturar o «antes».
  window.__liberado = new Promise((ok) => { window.__liberar = ok; });
  const tabela = t.tabela;
  tabela.conhecidos = () => window.__fases[window.__fase].conhecidos;
  tabela.banner_do_conhecido = ({ alvo }) => window.__fases[window.__fase].banners[alvo] ?? null;
  tabela.icone_animado_do_conhecido = ({ alvo }) => window.__fases[window.__fase].animados[alvo] ?? null;
  // O que o Rust faria: grava a aparência real na lista e devolve quem mudou.
  tabela.trazer_aparencias_da_vps = async () => {
    window.__chamadas++;
    await window.__liberado;
    if (window.__fase === 'antes') { window.__fase = 'depois'; return window.__fases.depois.mudaram; }
    if (window.__fase === 'depois' && window.__trocar) { window.__fase = 'trocado'; return window.__fases.trocado.mudaram; }
    return [];
  };
  window.__tabela = tabela;
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { const r = window.__tabela[cmd]; return typeof r === 'function' ? r(args) : (r ?? null); } },
    event: {
      listen: async (nome, f) => { (window.__ouvintes[nome] ||= []).push(f); return () => {}; },
    },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

async function abrir(browser, porta, dados, largura, altura) {
  const celular = largura < 600;
  const contexto = await browser.newContext({
    viewport: { width: largura, height: altura },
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
  await page.addInitScript(ponte, {
    tabela: respostas({ snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], contatos_da_agenda: [] }),
    fases: dados,
  });
  await page.goto(`http://127.0.0.1:${porta}/`);
  await page.locator(`#boot-servidores-lista button[data-alvo="${VPS}"]`).waitFor();
  return { page, erros, contexto };
}

/** O estado do cartão de `alvo` na entrada. */
function cartao(page, alvo) {
  return page.locator(`#boot-servidores-lista button[data-alvo="${alvo}"]`).evaluate((b) => {
    const faixa = b.querySelector(':scope > .servidor-banner');
    const img = faixa?.querySelector('img');
    const ladrilho = b.querySelector('.servidor-sigla');
    const r = b.getBoundingClientRect();
    return {
      faixaVisivel: !!faixa && !faixa.hidden && faixa.getBoundingClientRect().height > 0,
      carregada: !!img && img.complete && img.naturalWidth > 0,
      src: img?.getAttribute('src') ?? null,
      comBanner: 'banner' in b.dataset,
      animado: ladrilho?.style.backgroundImage.includes('image/gif') ?? false,
      largura: r.width,
      altura: r.height,
    };
  });
}

async function esperarBanner(page, alvo, src) {
  await page.waitForFunction(([a, s]) => {
    const img = document.querySelector(`#boot-servidores-lista button[data-alvo="${a}"] > .servidor-banner img`);
    return img && img.getAttribute('src') === s && img.complete && img.naturalWidth > 0;
  }, [alvo, src], { timeout: 5000 });
}

async function capturar(page, nome) {
  const bloco = page.locator('#boot-servidores');
  await bloco.scrollIntoViewIfNeeded();
  await page.waitForTimeout(250);
  await bloco.screenshot({ path: path.join(PASTA, `${nome}.png`) });
}

// ------------------------------------------------------------- o roteiro

(async () => {
  const dados = fases();
  // O que o produtor provou, antes da página: a lista que chegou pela conta
  // não tem banner, e a aparência real o trouxe só para o servidor da VPS.
  const doNb = (fase, alvo) => dados[fase].conhecidos.find((c) => c.alvo === alvo);
  assert.equal(doNb('antes', VPS).tem_banner, false, 'produtor: antes, sem banner');
  assert.equal(doNb('depois', VPS).tem_banner, true, 'produtor: depois, com banner');
  assert.equal(doNb('depois', CASA).tem_banner, false, 'produtor: a casa segue sem banner');
  assert.notEqual(dados.depois.banners[VPS], dados.trocado.banners[VPS], 'produtor: o banner trocado é outro');

  const server = servir({ trocas: MUTANTE ? TROCAS[MUTANTE] : {} });
  if (MUTANTE && !TROCAS[MUTANTE]) throw new Error(`mutante desconhecido: ${MUTANTE}`);
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  const falhas = [];
  const medidas = [];
  try {
    for (const [nome, motor] of [['chromium', engines.chromium()], ['webkit', engines.webkit()]]) {
      const browser = await motor.launch({ headless: true });
      try {
        // O roteiro, em 1440.
        const { page, erros, contexto } = await abrir(browser, porta, dados, 1440, 1000);
        try {
          await page.waitForTimeout(300);
          const antes = await cartao(page, VPS);
          await capturar(page, `roteiro-${nome}-1-antes`);
          console.log(`${nome} antes: faixa ${antes.faixaVisivel} · chamadas ${await page.evaluate(() => window.__chamadas)}`);
          await page.evaluate(() => window.__liberar());
          try {
            assert.equal(antes.faixaVisivel, false, `${nome}: antes, o cartão já tinha banner (os dados não reproduzem o defeito)`);
            await esperarBanner(page, VPS, dados.depois.banners[VPS]).catch(() => {});
            const depois = await cartao(page, VPS);
            const casa = await cartao(page, CASA);
            await capturar(page, `roteiro-${nome}-2-depois`);
            console.log(`${nome} depois: faixa ${depois.faixaVisivel} · carregada ${depois.carregada} · animado ${depois.animado} · casa ${casa.faixaVisivel}`);
            assert.ok(depois.faixaVisivel && depois.carregada && depois.comBanner, `${nome}: depois, o cartão da VPS não mostra o banner sem entrar`);
            assert.equal(depois.src, dados.depois.banners[VPS], `${nome}: o banner não é o das contas`);
            assert.ok(depois.animado, `${nome}: o ícone animado não chegou ao ladrilho`);
            assert.equal(casa.faixaVisivel, false, `${nome}: a casa (sem VPS) ganhou banner sem dado nenhum`);

            // O dono troca pelo painel; uma rodada da conta avisa.
            await page.evaluate(() => {
              window.__trocar = true;
              for (const f of window.__ouvintes['seele://servidores-da-conta'] ?? []) f({ payload: null });
            });
            await esperarBanner(page, VPS, dados.trocado.banners[VPS]).catch(() => {});
            const trocado = await cartao(page, VPS);
            await capturar(page, `roteiro-${nome}-3-trocado`);
            console.log(`${nome} trocado: o novo ${trocado.src === dados.trocado.banners[VPS]}`);
            assert.equal(trocado.src, dados.trocado.banners[VPS], `${nome}: o banner trocado pelo painel não chegou ao cartão`);
            assert.deepEqual(erros, [], `${nome}: erros na página`);
            console.log('  ok');
          } catch (e) {
            falhas.push(e.message);
            console.log(`  FALHOU: ${e.message}`);
          }
        } finally {
          await contexto.close();
        }
        if (MUTANTE) continue;

        // As medidas dos cartões, com e sem banner.
        for (const [largura, altura, rotulo] of [[1440, 1000, '1440'], [1024, 768, '1024'], [390, 844, '390'], [720, 520, 'janela-pequena']]) {
          const { page, contexto } = await abrir(browser, porta, dados, largura, altura);
          try {
            await page.waitForTimeout(250);
            const semBanner = await cartao(page, VPS);
            await capturar(page, `cartoes-${nome}-${rotulo}-sem-banner`);
            await page.evaluate(() => window.__liberar());
            await esperarBanner(page, VPS, dados.depois.banners[VPS]).catch(() => {});
            const comBanner = await cartao(page, VPS);
            const casa = await cartao(page, CASA);
            await capturar(page, `cartoes-${nome}-${rotulo}-com-banner`);
            await page.screenshot({ path: path.join(PASTA, `pagina-${nome}-${rotulo}-com-banner.png`) });
            medidas.push({ motor: nome, rotulo, semBanner, comBanner, casa });
          } finally {
            await contexto.close();
          }
        }
      } finally {
        await browser.close();
      }
    }
  } finally {
    server.close();
  }
  for (const m of medidas) {
    const f = (c) => `${c.largura.toFixed(0)}×${c.altura.toFixed(0)}`;
    console.log(`${m.motor} ${m.rotulo}: VPS sem banner ${f(m.semBanner)} · VPS com banner ${f(m.comBanner)} · casa ${f(m.casa)}`);
  }
  fs.writeFileSync(path.join(PASTA, `medidas${MUTANTE ? `-${MUTANTE}` : ''}.json`), JSON.stringify(medidas, null, 2));
  console.log(`capturas em ${PASTA}`);
  if (falhas.length && !SO_CAPTURAR) {
    console.error(`\n${falhas.length} falha(s)`);
    process.exit(1);
  }
  console.log('\nbanner-antes: tudo verde');
})().catch((e) => { console.error(e); process.exit(1); });
