// **O banner do cartão do servidor cobre o cartão inteiro** (2.0.3, defeito
// da captura do dono de 04/12).
//
// Na tela inicial, numa janela larga (~2500 px), o cartão «Teste» de «Onde
// você está» tinha ~750 px de largura, e o banner ocupava só ~370 px à
// esquerda, com o resto vazio. O cartão reservava a altura certa
// (`padding-top: min(33.333%, 128px)`), mas a faixa tinha `aspect-ratio: 3/1`
// com `max-height: 128px`: o teto da altura passava pela proporção para a
// largura, que parava em 384 px. A faixa agora tem a altura do espaço
// reservado (o mesmo `padding-top`) e a imagem a cobre por `cover`.
//
// # O que ela mede
//
// Em 1280, 1920 e 2560 px (e no celular, 390×844), no Chromium e no WebKit,
// o cartão com banner. No celular o Início do Ramal exibe linhas sem a
// faixa. Ali medimos também o cartão na folha dos servidores, onde ela aparece:
//
// 1. a faixa tem a largura do cartão (a caixa de dentro da borda, ±1 px);
// 2. a altura dela é min(largura / 3, 128) (±1 px), a mesma do espaço que o
//    cartão abre em cima (o `padding-top`);
// 3. a imagem cobre a faixa inteira.
//
// `--mutante` devolve a regra antiga da faixa (aspect-ratio com max-height),
// e a bancada reprova em 1920 e 2560. As capturas vão para `SEELE_CAPTURAS`
// (ou a pasta temporária), com o sufixo `--sufixo=<nome>` (padrão «depois»).
//
// Rodar:  node apps/seele-app/bancada/banner-largura.cjs [--mutante] [--so-capturar]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { servir, respostas } = require('./telas.cjs');
const engines = require('./playwright.cjs');

const MUTANTE = process.argv.includes('--mutante');
const SO_CAPTURAR = process.argv.includes('--so-capturar');
const SUFIXO = process.argv.find((a) => a.startsWith('--sufixo='))?.slice('--sufixo='.length) || (MUTANTE ? 'mutante' : 'depois');
const PASTA = process.env.SEELE_CAPTURAS || fs.mkdtempSync(path.join(os.tmpdir(), 'banner-largura-'));
fs.mkdirSync(PASTA, { recursive: true });

// O GIF 300×100 (3:1, dois quadros) das bancadas do banner.
const BANNER_GIF = fs.readFileSync(path.join(__dirname, 'servidores-na-inicial.cjs'), 'utf8')
  .match(/const BANNER_GIF = '([^']+)'/)[1];
const ICONE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAmklEQVR4nO3aQQmEAABE0e9nI5jDGIYwgiH2sCEMZiIzyCLy0XcfGJjrDOMyUyZxEidxEidxEidxEidxEidxEidxEidxn7OBfftxsWn9PmgBiZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iRvew9PNJE7iJE7iJE7iJE7iJE7iJE7iJE7ivLvAvw7ylgTpD5qn1wAAAABJRU5ErkJggg==';
const bytes = (b64) => Array.from(Buffer.from(b64, 'base64'));
const agora = Math.floor(Date.now() / 1000);

const CONHECIDOS = [
  { alvo: '216.238.100.11:9000', apelido: 'Alex', voice_room: null, visto_em: agora - 120,
    nome: 'Teste', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: '7JYFP-0GJV9-SRZ2E-1AVFY', tem_banner: true, tem_icone_animado: false },
  { alvo: '216.238.100.11:9001', apelido: 'Alex', voice_room: null, visto_em: agora - 7200,
    nome: 'Clube do Vale da Serra e das Oficinas de Música', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: '040G2-08104-0G208-1040A', tem_banner: false, tem_icone_animado: false },
];

// A regra de antes do conserto, para o mutante.
const REGRA_ANTIGA = `.servidor-linha > .servidor-banner {
  position: absolute;
  inset: 0 0 auto 0;
  width: 100%;
  aspect-ratio: 3 / 1;
  max-height: 128px;
  overflow: hidden;
  pointer-events: none;
  background: color-mix(in srgb, var(--seele-osso) 6%, transparent);
}`;
const IMG_ANTIGA = `.servidor-banner > img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}`;

function ponte(t) {
  window.__tabela = t.tabela;
  t.tabela.banner_do_conhecido = ({ alvo }) => (alvo === '216.238.100.11:9000' ? `data:image/gif;base64,${t.banner}` : null);
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { const r = window.__tabela[cmd]; return typeof r === 'function' ? r(args) : (r ?? null); } },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

async function pagina(browser, porta, largura) {
  const celular = largura < 600;
  const contexto = await browser.newContext({
    viewport: { width: largura, height: celular ? 844 : 1000 },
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
  if (MUTANTE) {
    await page.route('**/camada-servidores.css', (route) => {
      const atual = fs.readFileSync(path.join(__dirname, '../ui/camada-servidores.css'), 'utf8');
      const mutado = atual
        .replace(/\.servidor-linha > \.servidor-banner \{[^}]*\}/, REGRA_ANTIGA)
        .replace(/\.servidor-banner > img \{[^}]*\}/, IMG_ANTIGA);
      assert.notEqual(mutado, atual, 'o mutante não achou a regra da faixa');
      return route.fulfill({ contentType: 'text/css', body: mutado });
    });
  }
  await page.addInitScript(ponte, {
    tabela: respostas({ snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], conhecidos: CONHECIDOS, contatos_da_agenda: [] }),
    banner: BANNER_GIF,
  });
  await page.goto(`http://127.0.0.1:${porta}/`);
  await page.locator('#boot-servidores-lista li .servidor-banner img').first().waitFor({ state: 'attached' });
  await page.waitForFunction(() => {
    const img = document.querySelector('#boot-servidores-lista .servidor-banner img');
    return img && img.complete && img.naturalWidth > 0;
  });
  await page.waitForTimeout(celular ? 700 : 400);
  return { page, erros, contexto };
}

/** As medidas do cartão com banner: a caixa de dentro da borda, a faixa, a imagem. */
async function medir(linha) {
  return linha.locator('.servidor-linha').evaluate((cartao) => {
    const faixa = cartao.querySelector(':scope > .servidor-banner');
    const img = faixa.querySelector('img');
    const c = cartao.getBoundingClientRect();
    const estilo = getComputedStyle(cartao);
    const borda = { esq: parseFloat(estilo.borderLeftWidth), dir: parseFloat(estilo.borderRightWidth), cima: parseFloat(estilo.borderTopWidth) };
    const f = faixa.getBoundingClientRect();
    const i = img.getBoundingClientRect();
    return {
      cartao: { x: c.left + borda.esq, y: c.top + borda.cima, largura: c.width - borda.esq - borda.dir },
      reservado: parseFloat(estilo.paddingTop),
      faixa: { x: f.left, y: f.top, largura: f.width, altura: f.height },
      img: { x: i.left, y: i.top, largura: i.width, altura: i.height },
    };
  });
}

const perto = (a, b, msg) => assert.ok(Math.abs(a - b) <= 1, `${msg}: ${a.toFixed(2)} ≠ ${b.toFixed(2)}`);

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  const falhas = [];
  try {
    for (const [nome, motor] of [['chromium', engines.chromium()], ['webkit', engines.webkit()]]) {
      const browser = await motor.launch({ headless: true });
      try {
        for (const largura of [1280, 1920, 2560, 390]) {
          const { page, erros, contexto } = await pagina(browser, porta, largura);
          try {
            let cartao = page.locator('#boot-servidores-lista li').first();
            if (largura === 390) {
              const inicio = await medir(cartao);
              assert.equal(inicio.faixa.altura, 0, 'o Início compacto exibe a faixa');
              assert.equal(inicio.reservado, 8, 'a linha compacta reservou espaço para a faixa');
              assert.ok(inicio.cartao.largura > 0 && inicio.cartao.x + inicio.cartao.largura <= largura);
              assert.ok(await cartao.locator('.servidor-nome').isVisible());
              await page.evaluate(() => abrirServidores());
              cartao = page.locator('#servidores-lista li').first();
              await cartao.locator('.servidor-banner img').waitFor({ state: 'visible', timeout: 4000 });
            }
            if (largura !== 390) {
              const [com, sem] = await page.locator('#boot-servidores-lista .servidor-linha').evaluateAll(botoes =>
                botoes.map(b => {
                  const r = b.getBoundingClientRect();
                  const capa = getComputedStyle(b, "::before");
                  return { altura: r.height, largura: r.width, foto: b.hasAttribute('data-banner'),
                    icone: b.querySelector('.servidor-sigla').getBoundingClientRect().top - r.top,
                    abrir: b.querySelector('.servidor-entrar').getBoundingClientRect().top - r.top,
                    cor: capa.backgroundColor, faixa: parseFloat(capa.paddingTop), reserva: parseFloat(getComputedStyle(b).paddingTop) };
                }));
              assert.ok(com.foto && !sem.foto);
              assert.notEqual(sem.cor, 'rgba(0, 0, 0, 0)');
              perto(sem.faixa, com.reserva, 'altura da capa padrão');
              for (const medida of ['altura', 'largura', 'icone', 'abrir']) {
                perto(sem[medida], com[medida], 'cartões com e sem foto, ' + medida);
              }
            }
            await cartao.scrollIntoViewIfNeeded();
            const arquivo = path.join(PASTA, `cartao-${nome}-${largura}-${SUFIXO}.png`);
            await cartao.screenshot({ path: arquivo });
            if (largura === 2560 && nome === 'chromium') {
              await page.screenshot({ path: path.join(PASTA, `inicial-${nome}-${largura}-${SUFIXO}.png`) });
            }
            const m = await medir(cartao);
            console.log(`${nome} ${largura}: cartão ${m.cartao.largura.toFixed(1)} · faixa ${m.faixa.largura.toFixed(1)}×${m.faixa.altura.toFixed(1)} · reservado ${m.reservado.toFixed(1)} · img ${m.img.largura.toFixed(1)}×${m.img.altura.toFixed(1)}`);
            if (SO_CAPTURAR) continue;
            try {
              perto(m.faixa.x, m.cartao.x, `${nome} ${largura}: a faixa não começa na borda esquerda do cartão`);
              perto(m.faixa.largura, m.cartao.largura, `${nome} ${largura}: a faixa não tem a largura do cartão`);
              perto(m.faixa.altura, Math.min(m.faixa.largura / 3, 128), `${nome} ${largura}: a altura da faixa não é min(largura/3, 128)`);
              perto(m.faixa.altura, m.reservado, `${nome} ${largura}: a faixa não tem a altura do espaço reservado`);
              perto(m.img.largura, m.faixa.largura, `${nome} ${largura}: a imagem não cobre a largura da faixa`);
              perto(m.img.altura, m.faixa.altura, `${nome} ${largura}: a imagem não cobre a altura da faixa`);
              assert.deepEqual(erros, [], `${nome} ${largura}: erros na página`);
              console.log(`  ok`);
            } catch (e) {
              falhas.push(e.message);
              console.log(`  FALHOU: ${e.message}`);
            }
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
  console.log(`capturas em ${PASTA}`);
  if (falhas.length) {
    console.error(`\n${falhas.length} falha(s)`);
    process.exit(1);
  }
  console.log('\nbanner-largura: tudo verde');
})().catch((e) => { console.error(e); process.exit(1); });
