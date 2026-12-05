// **O cartão de QUALQUER servidor mostra o banner e o ícone antes da primeira
// entrada** (ADR 0080; pedido do dono de 05/12: «tem que puxar o banner de
// começo»). O conserto «banner antes» (`banner-antes.cjs`) resolveu só os
// servidores da VPS do titular, pela conta; esta bancada prova os que ficaram
// de fora.
//
// # De onde vêm os dados
//
// Não são inventados aqui. O produtor em Rust
// (`crates/seele-conformance/tests/aparencia_publica.rs`,
// `bancada_aparencia_publica`, ignorado por padrão) sobe **o ponto de
// encontro e três `seeled` de verdade** com as imagens que esta bancada
// escreve (GIFs animados de verdade e PNGs), e roda **o núcleo de verdade**
// (`trazer_aparencias_publicas`) na lista de quem nunca entrou neles:
//
// - `esquiz0boys`, na VPS do dono, onde a namorada é **membro sem ser a
//   titular** (sem conta do dono; o endereço guardado não atende, e a
//   sondagem vai pelo `CHAMA` do ponto);
// - `Casa do Alex`, **hospedado em casa**, pelo endereço guardado;
// - `Cofre`, **cego** na VPS (ADR 0076), pelo código.
//
// O produtor grava a lista (o que o comando `conhecidos` devolveria) e as
// imagens guardadas em três fases: `antes` (o defeito: sem nada), `depois`
// (uma rodada) e `trocado` (o dono da casa trocou o banner pelo painel, e o
// do cego escondeu a aparência: o cartão do cego fica como estava).
//
// A bancada desenha a tela inicial de verdade (`ui/`, sem troca) com essas
// listas, no Chromium e no WebKit, e confere:
//
// 1. em `antes`, os três cartões desenham do disco, sem banner, e nada pisca
//    enquanto a aparência é pedida;
// 2. em `depois`, os três têm a faixa do banner visível, com a imagem
//    carregada, o ícone animado (GIF) no ladrilho e o nome do servidor;
// 3. em `trocado`, o banner da casa é o novo (o cache das imagens não devolve
//    o velho), e o cego continua com o de antes;
// 4. o bloco «Aparência pública» das Configurações aparece só para quem
//    administra um servidor 20, e o interruptor manda a escolha.
//
// E captura a PÁGINA INTEIRA em 1440, 1024 e 390, antes e depois.
//
// `--mutante=chamada` tira a chamada depois do desenho (reprova em 2);
// `--mutante=cache` tira a versão da chave do cache (reprova em 3);
// `--mutante=escolha` manda sempre «pública» (reprova em 4);
// `--mutante=quem` mostra o bloco a quem não administra (reprova em 4).
//
// Rodar:  node apps/seele-app/bancada/aparencia-publica.cjs [--mutante=…]
//         (SEELE_CAPTURAS=<pasta>; PLAYWRIGHT=<pasta do playwright> quando ele
//         não está instalado aqui; SEELE_BANCADA_DADOS=<pasta com fases.json>
//         para não rodar o produtor de novo)

const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const zlib = require('node:zlib');
const { servir, respostas } = require('./telas.cjs');
const engines = require('./playwright.cjs');

const MUTANTE = process.argv.find((a) => a.startsWith('--mutante='))?.slice('--mutante='.length) ?? null;
const PASTA = process.env.SEELE_CAPTURAS || fs.mkdtempSync(path.join(os.tmpdir(), 'aparencia-publica-'));
fs.mkdirSync(PASTA, { recursive: true });
const RAIZ = path.resolve(__dirname, '../../..');

// ------------------------------------------------------------- as imagens

/** O GIF com a tabela global de cores girada `passo` posições: o mesmo desenho, outra paleta, outro hash. */
function girarPaleta(gif, passo) {
  const outro = Buffer.from(gif);
  const cores = 3 * (2 ** ((outro[10] & 0x07) + 1));
  const tabela = Buffer.from(outro.subarray(13, 13 + cores));
  for (let i = 0; i < cores; i++) outro[13 + i] = tabela[(i + 3 * passo) % cores];
  return outro;
}

/** Um PNG de verdade, 64×64, numa cor só (o ícone de sempre, sob o animado). */
function png(r, g, b) {
  const lado = 64;
  const linhas = Buffer.alloc((lado * 3 + 1) * lado);
  for (let y = 0; y < lado; y++) {
    for (let x = 0; x < lado; x++) linhas.set([r, g, b], y * (lado * 3 + 1) + 1 + x * 3);
  }
  const crc = (buf) => {
    let c = ~0;
    for (const byte of buf) {
      c ^= byte;
      for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
    }
    return ~c >>> 0;
  };
  const pedaco = (tipo, dados) => {
    const corpo = Buffer.concat([Buffer.from(tipo, 'ascii'), dados]);
    const tam = Buffer.alloc(4); tam.writeUInt32BE(dados.length);
    const soma = Buffer.alloc(4); soma.writeUInt32BE(crc(corpo));
    return Buffer.concat([tam, corpo, soma]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(lado, 0); ihdr.writeUInt32BE(lado, 4);
  ihdr.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    pedaco('IHDR', ihdr),
    pedaco('IDAT', zlib.deflateSync(linhas)),
    pedaco('IEND', Buffer.alloc(0)),
  ]);
}

/** Os GIFs de verdade (animados) das bancadas do banner, em paletas diferentes, e os PNGs. */
function imagensDaBancada(pasta) {
  const fonte = fs.readFileSync(path.join(__dirname, 'servidores-na-inicial.cjs'), 'utf8');
  const banner = Buffer.from(fonte.match(/const BANNER_GIF = '([^']+)'/)[1], 'base64');
  const icone = Buffer.from(fonte.match(/const ICONE_GIF = '([^']+)'/)[1], 'base64');
  const banners = [0, 1, 2, 3].map((passo) => girarPaleta(banner, passo));
  assert.equal(new Set(banners.map((b) => b.toString('base64'))).size, 4, 'os banners deviam ser todos diferentes');
  banners.forEach((b, i) => fs.writeFileSync(path.join(pasta, `banner-${i + 1}.gif`), b));
  [0, 1, 2].forEach((passo, i) => fs.writeFileSync(path.join(pasta, `animado-${i + 1}.gif`), girarPaleta(icone, passo)));
  [[200, 60, 90], [40, 140, 90], [60, 90, 200]].forEach(([r, g, b], i) => fs.writeFileSync(path.join(pasta, `icone-${i + 1}.png`), png(r, g, b)));
}

function fases() {
  let pasta = process.env.SEELE_BANCADA_DADOS;
  if (!pasta) {
    pasta = fs.mkdtempSync(path.join(os.tmpdir(), 'aparencia-publica-dados-'));
    imagensDaBancada(pasta);
    console.log('produtor: o ponto, três seeled e o núcleo de verdade (cargo test … bancada_aparencia_publica)');
    execFileSync('cargo', ['test', '-q', '-p', 'seele-conformance', '--test', 'aparencia_publica', 'bancada_aparencia_publica', '--', '--ignored'], {
      cwd: RAIZ,
      env: { ...process.env, SEELE_BANCADA_SAIDA: pasta, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS || '3' },
      stdio: ['ignore', 'inherit', 'inherit'],
    });
  }
  const dados = JSON.parse(fs.readFileSync(path.join(pasta, 'fases.json'), 'utf8'));
  // As imagens viram `data:`, como `banner_do_conhecido` as devolveria.
  for (const fase of ['antes', 'depois', 'trocado']) {
    const f = dados[fase];
    assert.equal(f.conhecidos.length, 3, `fase ${fase} sem os três servidores`);
    f.banners = {};
    f.animados = {};
    for (const [alvo, imagens] of Object.entries(f.imagens)) {
      const uri = (arquivo) => arquivo ? `data:image/gif;base64,${fs.readFileSync(path.join(pasta, arquivo)).toString('base64')}` : null;
      f.banners[alvo] = uri(imagens.banner);
      f.animados[alvo] = uri(imagens.animado);
    }
  }
  return dados;
}

// ------------------------------------------------------------- a página

const TROCAS = {
  chamada: { 'camada-servidores.js': [['  void trazerAsAparenciasPublicas();\n', '']] },
  cache: { 'camada-servidores.js': [['|${conhecido.visto_em ?? 0}|${versao}`', '|${conhecido.visto_em ?? 0}`']] },
  escolha: { 'banner-do-servidor.js': [['  const publica = chave.checked;\n', '  const publica = true;\n']] },
  quem: { 'banner-do-servidor.js': [['    snapshot?.may_customise_server === true &&\n', '']] },
};

function ponte(t) {
  window.__fases = t.fases;
  window.__fase = 'antes';
  window.__chamadas = 0;
  window.__definidas = [];
  // A primeira resposta espera a bancada capturar o «antes».
  window.__liberado = new Promise((ok) => { window.__liberar = ok; });
  const tabela = t.tabela;
  tabela.conhecidos = () => window.__fases[window.__fase].conhecidos;
  tabela.banner_do_conhecido = ({ alvo }) => window.__fases[window.__fase].banners[alvo] ?? null;
  tabela.icone_animado_do_conhecido = ({ alvo }) => window.__fases[window.__fase].animados[alvo] ?? null;
  // Sem conta: o caminho da VPS do titular não traz nada aqui.
  tabela.trazer_aparencias_da_vps = async () => [];
  // O que o Rust fez (o produtor): grava a aparência pública e devolve quem mudou.
  tabela.trazer_aparencias_publicas = async () => {
    window.__chamadas++;
    await window.__liberado;
    if (window.__fase === 'antes') { window.__fase = 'depois'; return window.__fases.depois.mudaram; }
    if (window.__fase === 'depois') { window.__fase = 'trocado'; return window.__fases.trocado.mudaram; }
    return [];
  };
  tabela.definir_aparencia_publica = async ({ publica }) => { window.__definidas.push(publica); };
  window.__tabela = tabela;
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { const r = window.__tabela[cmd]; return typeof r === 'function' ? r(args) : (r ?? null); } },
    event: { listen: async () => () => {} },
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
  for (const alvo of Object.values(dados.alvos)) {
    await page.locator(`#boot-servidores-lista button[data-alvo="${alvo}"]`).waitFor();
  }
  return { page, erros, contexto };
}

/** O estado do cartão de `alvo` na entrada. */
function cartao(page, alvo) {
  return page.locator(`#boot-servidores-lista button[data-alvo="${alvo}"]`).evaluate((b) => {
    const faixa = b.querySelector(':scope > .servidor-banner');
    const img = faixa?.querySelector('img');
    const ladrilho = b.querySelector('.servidor-sigla');
    return {
      faixaVisivel: !!faixa && !faixa.hidden && faixa.getBoundingClientRect().height > 0,
      carregada: !!img && img.complete && img.naturalWidth > 0,
      src: img?.getAttribute('src') ?? null,
      animado: ladrilho?.style.backgroundImage.includes('image/gif') ?? false,
      texto: b.textContent.replace(/\s+/g, ' ').trim(),
    };
  });
}

async function esperarBanner(page, alvo, src) {
  await page.waitForFunction(([a, s]) => {
    const img = document.querySelector(`#boot-servidores-lista button[data-alvo="${a}"] > .servidor-banner img`);
    return img && img.getAttribute('src') === s && img.complete && img.naturalWidth > 0;
  }, [alvo, src], { timeout: 5000 });
}

async function paginaInteira(page, nome) {
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(PASTA, `${nome}.png`), fullPage: true });
  // Numa janela em que a lista rola por dentro (a página não cresce), uma
  // segunda captura com ela rolada até o fim, para os três cartões aparecerem.
  const rolou = await page.evaluate(() => {
    let caixa = document.getElementById('boot-servidores-lista');
    while (caixa && caixa !== document.body) {
      const estilo = getComputedStyle(caixa);
      if (/(auto|scroll)/.test(estilo.overflowY) && caixa.scrollHeight > caixa.clientHeight + 1) {
        caixa.scrollTop = caixa.scrollHeight;
        return true;
      }
      caixa = caixa.parentElement;
    }
    return false;
  });
  if (rolou) {
    await page.waitForTimeout(150);
    await page.screenshot({ path: path.join(PASTA, `${nome}-lista-rolada.png`), fullPage: true });
  }
}

/** Volta à tela inicial depois do intervalo da casca (o Rust espaça cada servidor por conta própria). */
async function voltarDepoisDoIntervalo(page) {
  await page.evaluate(async () => {
    aparenciasPublicasEm = -Infinity; // eslint-disable-line no-undef
    await lerOsServidoresDaEntrada(); // eslint-disable-line no-undef
  });
}

/** O bloco «Aparência pública» com um retrato de quem administra (ou não). */
async function oBlocoDoDono(page) {
  return page.evaluate(async () => {
    const bloco = document.getElementById('server-aparencia-bloco');
    const chave = document.getElementById('server-aparencia-publica');
    const ver = (snapshot) => { desenharAparenciaPublica(snapshot); return !bloco.hidden; }; // eslint-disable-line no-undef
    const membro = ver({ may_customise_server: false, aparencia_publica: undefined });
    const membroComEscolha = ver({ may_customise_server: false, aparencia_publica: true });
    const antigo = ver({ may_customise_server: true });
    const dono = ver({ may_customise_server: true, aparencia_publica: true });
    const ligado = chave.checked;
    chave.click();
    await new Promise((ok) => setTimeout(ok, 50));
    return {
      membro, membroComEscolha, antigo, dono, ligado,
      definidas: window.__definidas.slice(),
      titulo: document.getElementById('server-aparencia-titulo').textContent,
      estado: document.getElementById('server-aparencia-estado').textContent,
    };
  });
}

// ------------------------------------------------------------- o roteiro

(async () => {
  const dados = fases();
  const { vps, casa, cego } = dados.alvos;
  const todos = [['vps', vps, 'esquiz0boys'], ['casa', casa, 'Casa do Alex'], ['cego', cego, 'Cofre']];
  // O que o produtor provou, antes da página.
  const doNb = (fase, alvo) => dados[fase].conhecidos.find((c) => c.alvo === alvo);
  for (const [rotulo, alvo, nome] of todos) {
    assert.equal(doNb('antes', alvo).tem_banner, false, `produtor: ${rotulo} antes, sem banner`);
    assert.equal(doNb('depois', alvo).tem_banner, true, `produtor: ${rotulo} depois, com banner`);
    assert.equal(doNb('depois', alvo).tem_icone_animado, true, `produtor: ${rotulo} depois, com ícone animado`);
    assert.equal(doNb('depois', alvo).nome, nome, `produtor: ${rotulo} depois, com o nome`);
  }
  assert.notEqual(dados.depois.banners[casa], dados.trocado.banners[casa], 'produtor: o banner trocado é outro');
  assert.equal(dados.depois.banners[cego], dados.trocado.banners[cego], 'produtor: o cego escondido ficou como estava');

  if (MUTANTE && !TROCAS[MUTANTE]) throw new Error(`mutante desconhecido: ${MUTANTE}`);
  const server = servir({ trocas: MUTANTE ? TROCAS[MUTANTE] : {} });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  const falhas = [];
  try {
    for (const [nome, motor] of [['chromium', engines.chromium()], ['webkit', engines.webkit()]]) {
      const browser = await motor.launch({ headless: true });
      try {
        for (const [largura, altura] of [[1440, 1000], [1024, 768], [390, 844]]) {
          const roteiro = largura === 1440;
          if (MUTANTE && !roteiro) continue;
          const { page, erros, contexto } = await abrir(browser, porta, dados, largura, altura);
          try {
            await page.waitForTimeout(300);
            const antes = Object.fromEntries(await Promise.all(todos.map(async ([r, a]) => [r, await cartao(page, a)])));
            if (!MUTANTE) await paginaInteira(page, `pagina-${nome}-${largura}-1-antes`);
            await page.evaluate(() => window.__liberar());
            await Promise.all(todos.map(([, a]) => esperarBanner(page, a, dados.depois.banners[a]).catch(() => {})));
            const depois = Object.fromEntries(await Promise.all(todos.map(async ([r, a]) => [r, await cartao(page, a)])));
            if (!MUTANTE) await paginaInteira(page, `pagina-${nome}-${largura}-2-depois`);
            if (!roteiro) continue;
            try {
              console.log(`${nome} antes: ${todos.map(([r]) => `${r} ${antes[r].faixaVisivel}`).join(' · ')}`);
              for (const [r] of todos) assert.equal(antes[r].faixaVisivel, false, `${nome}: ${r} já tinha banner antes (os dados não reproduzem o defeito)`);
              console.log(`${nome} depois: ${todos.map(([r]) => `${r} faixa ${depois[r].faixaVisivel}/animado ${depois[r].animado}`).join(' · ')}`);
              for (const [r, a, n] of todos) {
                assert.ok(depois[r].faixaVisivel && depois[r].carregada, `${nome}: o cartão ${r} não mostra o banner sem entrar`);
                assert.equal(depois[r].src, dados.depois.banners[a], `${nome}: o banner de ${r} não é o do servidor`);
                assert.ok(depois[r].animado, `${nome}: o ícone animado de ${r} não chegou ao ladrilho`);
                assert.ok(depois[r].texto.includes(n), `${nome}: o cartão ${r} não tem o nome «${n}» (${depois[r].texto})`);
              }

              await voltarDepoisDoIntervalo(page);
              await esperarBanner(page, casa, dados.trocado.banners[casa]).catch(() => {});
              const trocado = await cartao(page, casa);
              const cegoDepois = await cartao(page, cego);
              await paginaInteira(page, `pagina-${nome}-${largura}-3-trocado`);
              console.log(`${nome} trocado: casa nova ${trocado.src === dados.trocado.banners[casa]} · cego igual ${cegoDepois.src === dados.depois.banners[cego]}`);
              assert.equal(trocado.src, dados.trocado.banners[casa], `${nome}: o banner trocado da casa não chegou ao cartão`);
              assert.ok(cegoDepois.faixaVisivel && cegoDepois.src === dados.depois.banners[cego], `${nome}: o cego escondido perdeu o banner do cartão`);

              const dono = await oBlocoDoDono(page);
              console.log(`${nome} bloco: membro ${dono.membro}/${dono.membroComEscolha} · antigo ${dono.antigo} · dono ${dono.dono} · mandou ${JSON.stringify(dono.definidas)}`);
              assert.equal(dono.membro, false, `${nome}: o bloco apareceu para quem não administra`);
              assert.equal(dono.membroComEscolha, false, `${nome}: o bloco apareceu para quem não administra`);
              assert.equal(dono.antigo, false, `${nome}: o bloco apareceu num servidor antigo`);
              assert.equal(dono.dono, true, `${nome}: o bloco não apareceu para quem administra`);
              assert.equal(dono.ligado, true, `${nome}: o interruptor não seguiu o retrato`);
              assert.deepEqual(dono.definidas, [false], `${nome}: o interruptor não mandou «esconder»`);
              assert.equal(dono.titulo, 'Aparência pública');
              assert.deepEqual(erros, [], `${nome}: erros na página`);
              console.log('  ok');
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
  console.log('\naparencia-publica: tudo verde');
})().catch((e) => { console.error(e); process.exit(1); });
