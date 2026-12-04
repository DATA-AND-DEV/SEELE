// **O servidor conectado, no próprio cartão** (2.0.3, captura do dono de
// 04/12): a entrada tinha, embaixo dos cartões, uma segunda lista com os
// mesmos servidores («Eszuiz0boys #HGGAN-… · conectada [Voltar] [Sair]»,
// «Teste 216.238.100.11:9001 · conectada [Voltar] [Sair]») e a frase «2
// conversas continuam abertas…». O dono: «Essas mensagens de voltar não fazem
// sentido». Ela duplicava os cartões e mostrava o IP e o código com «#».
//
// # O que ela mede
//
// Em 1440 e no celular (390×844), no Chromium e no WebKit, com quatro
// servidores: Esquiz0boys (cartão pelo IP, sessão aberta pelo `#CÓDIGO`: casa
// pelo código), Teste (cartão e sessão pelo mesmo endereço), Clube (sessão
// aberta por um endereço digitado, sem cartão) e Casa (cartão, sem sessão).
//
// 1. A segunda lista e a frase não existem.
// 2. Esquiz0boys e Teste: «conectado», «Voltar →», DESCONECTAR e nenhum
//    REMOVER; o clique volta à sessão (`ver_sessao`), sem `connect`.
// 3. Clube ganha um cartão igual, conectado, enquanto a sessão existe.
// 4. Casa continua como era: «Abrir →» e REMOVER, sem «conectado».
// 5. Nenhum IP e nenhum «#» à vista nos cartões.
// 6. DESCONECTAR encerra só a sessão do cartão (`encerrar_sessao`), e o cartão
//    de Clube some com ela.
//
// `--antes` só tira as capturas (para rodar sobre a árvore de antes);
// `--mutante` tira as sessões dos cartões, e a bancada reprova. As capturas vão
// para `SEELE_CAPTURAS` (ou a pasta temporária).
//
// Rodar:  node apps/seele-app/bancada/conectados-no-cartao.cjs
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { servir, respostas } = require('./telas.cjs');
const engines = require('./playwright.cjs');

const ANTES = process.argv.includes('--antes');
const MUTANTE = process.argv.includes('--mutante');
const SUFIXO = ANTES ? 'antes' : MUTANTE ? 'mutante' : 'depois';
const PASTA = process.env.SEELE_CAPTURAS || fs.mkdtempSync(path.join(os.tmpdir(), 'conectados-no-cartao-'));
fs.mkdirSync(PASTA, { recursive: true });

const ICONE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAmklEQVR4nO3aQQmEAABE0e9nI5jDGIYwgiH2sCEMZiIzyCLy0XcfGJjrDOMyUyZxEidxEidxEidxEidxEidxEidxEidxn7OBfftxsWn9PmgBiZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iZM4iRvew9PNJE7iJE7iJE7iJE7iJE7iJE7iJE7ivLvAvw7ylgTpD5qn1wAAAABJRU5ErkJggg==';
const bytes = (b64) => Array.from(Buffer.from(b64, 'base64'));
const agora = Math.floor(Date.now() / 1000);
const CODIGO_A = 'HGGAN-47VNY-SBMNK-9T2NK';
const CODIGO_B = '040G2-08104-0G208-1040A';
const CODIGO_C = '0J1G4-0A2G6-0R3G8-1040B';

const CONHECIDOS = [
  { alvo: '216.238.100.11:9000', apelido: 'Alex', voice_room: null, visto_em: agora - 120,
    nome: 'Esquiz0boys', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_A, tem_banner: false, tem_icone_animado: false },
  { alvo: '216.238.100.11:9001', apelido: 'Alex', voice_room: null, visto_em: agora - 7200,
    nome: 'Teste', icone: bytes(ICONE_PNG), caminhos: [], bilhete: null,
    impressao: null, caminho_bps: null, codigo: CODIGO_B, tem_banner: false, tem_icone_animado: false },
  { alvo: '192.168.0.39:8383', apelido: 'Alex', voice_room: null, visto_em: agora - 86400 * 3,
    nome: 'Casa', caminhos: [], bilhete: null, impressao: null, caminho_bps: null },
];

const sessao = (n, endereco, nome, codigo, extra = {}) => ({
  carimbo: { sessao: n, geracao: 1 }, endereco, codigo, nome, na_vista: n === 1, foco_de_voz: n === 1,
  na_sala_de_voz: null, onde: 'Outro', ligacao: null, enlace: 'online', encerrada: null,
  nao_lidas: 0, mudou: false, ...extra,
});
const SESSOES = [
  sessao(1, `#${CODIGO_A}`, 'Esquiz0boys', CODIGO_A),
  sessao(2, '216.238.100.11:9001', 'Teste', CODIGO_B),
  sessao(3, '10.0.0.7:9000', 'Clube', CODIGO_C),
];

const IP = /\b\d{1,3}(\.\d{1,3}){3}(:\d+)?\b/;

function ponte(t) {
  window.__tabela = t.tabela;
  window.chamadas = [];
  t.tabela.nomes_dos_servidores = ({ codigos }) => Object.fromEntries((codigos || []).filter((c) => c === t.codigoA).map((c) => [c, 'esquiz0boys']));
  t.tabela.ver_sessao = () => ({ geracao: 1, snapshot: null });
  t.tabela.encerrar_sessao = ({ carimbo }) => { window.__tabela.sessoes = window.__tabela.sessoes.filter((s) => s.carimbo.sessao !== carimbo.sessao); return null; };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { chamadas.push({ cmd, args }); const r = window.__tabela[cmd]; return typeof r === 'function' ? r(args) : (r ?? null); } },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

async function pagina(browser, porta, largura) {
  const celular = largura < 600;
  const contexto = await browser.newContext({
    viewport: { width: largura, height: celular ? 844 : 900 },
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
    await page.route('**/camada-servidores.js', (route) => route.fulfill({
      contentType: 'text/javascript',
      body: fs.readFileSync(path.join(__dirname, '../ui/camada-servidores.js'), 'utf8')
        .replace('if (typeof variasSessoes !== "function" || !variasSessoes()) return [];', 'return [];'),
    }));
  }
  await page.addInitScript(ponte, {
    tabela: respostas({ snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], conhecidos: CONHECIDOS, contatos_da_agenda: [], sessoes: SESSOES }),
    codigoA: CODIGO_A,
  });
  await page.goto(`http://127.0.0.1:${porta}/`);
  await page.locator('#boot-servidores-lista li').first().waitFor({ state: 'attached' });
  await page.waitForTimeout(celular ? 900 : 600);
  return { page, erros, contexto };
}

/** Os cartões da entrada, como a pessoa os lê. */
function cartoes(page) {
  return page.locator('#boot-servidores-lista li').evaluateAll((lis) => lis.map((li) => {
    const linha = li.querySelector('.servidor-linha');
    return {
      nome: linha?.dataset.nome ?? null,
      sessao: linha?.dataset.sessao ?? null,
      texto: li.innerText.replace(/\s+/g, ' ').trim(),
      conectado: Boolean(li.querySelector('.servidor-conectado')),
      desconectar: Boolean(li.querySelector('.servidor-desconectar')),
      remover: Boolean(li.querySelector('.servidor-esquecer')),
    };
  }));
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  const falhas = [];
  try {
    for (const [nome, motor] of [['chromium', engines.chromium()], ['webkit', engines.webkit()]]) {
      const browser = await motor.launch({ headless: true });
      try {
        for (const largura of [1440, 390]) {
          const { page, erros, contexto } = await pagina(browser, porta, largura);
          try {
            await page.screenshot({ path: path.join(PASTA, `entrada-${nome}-${largura}-${SUFIXO}.png`), fullPage: true });
            if (ANTES) continue;
            try {
              const lidos = await cartoes(page);
              console.log(`${nome} ${largura}: ${lidos.map((c) => `${c.nome}${c.sessao ? `#${c.sessao}` : ''}`).join(' · ')}`);
              assert.equal(await page.locator('#boot-sessoes').count(), 0, 'a segunda lista de conversas existe');
              assert.doesNotMatch(await page.locator('#tela-boot').innerText(), /continuam? aberta/, 'a frase das conversas abertas voltou');
              const por = Object.fromEntries(lidos.map((c) => [c.nome, c]));
              assert.deepEqual(lidos.map((c) => c.nome), ['Esquiz0boys', 'Teste', 'Casa', 'Clube'], 'os cartões não são os quatro servidores, uma vez cada');
              for (const [quem, n] of [['Esquiz0boys', '1'], ['Teste', '2'], ['Clube', '3']]) {
                const c = por[quem];
                assert.equal(c.sessao, n, `o cartão de ${quem} não é o da sessão ${n}`);
                assert.ok(c.conectado && /conectado/.test(c.texto), `o cartão de ${quem} não diz «conectado»: ${c.texto}`);
                assert.match(c.texto, /Voltar →/, `o cartão de ${quem} não diz «Voltar →»: ${c.texto}`);
                assert.ok(c.desconectar && !c.remover, `o cartão de ${quem} não traz DESCONECTAR no lugar do REMOVER`);
              }
              assert.match(por.Esquiz0boys.texto, /seele:\/\/esquiz0boys/, 'o cartão pelo código não diz o seele://');
              const casa = por.Casa;
              assert.ok(!casa.sessao && !casa.conectado && !casa.desconectar && casa.remover, `o cartão sem sessão mudou: ${JSON.stringify(casa)}`);
              assert.match(casa.texto, /Abrir →/);
              for (const c of lidos) {
                assert.doesNotMatch(c.texto, IP, `IP à vista no cartão: ${c.texto}`);
                assert.doesNotMatch(c.texto, /#/, `«#» à vista no cartão: ${c.texto}`);
              }
              // O clique no cartão conectado volta à sessão, sem discar.
              await page.evaluate(() => { chamadas.length = 0; });
              await page.locator('#boot-servidores-lista .servidor-linha[data-sessao="1"]').click();
              await page.waitForFunction(() => chamadas.some((c) => c.cmd === 'ver_sessao'), null, { timeout: 3000 });
              const feitos = await page.evaluate(() => chamadas.filter((c) => ['ver_sessao', 'connect'].includes(c.cmd)).map((c) => [c.cmd, c.args?.sessao ?? null]));
              assert.deepEqual(feitos, [['ver_sessao', 1]], `o cartão conectado discou: ${JSON.stringify(feitos)}`);
              // DESCONECTAR do Clube: só ele, e o cartão dele some.
              await page.evaluate(() => {
                for (const t of document.querySelectorAll('section.tela')) t.hidden = true;
                $('tela-boot').hidden = false;
                chamadas.length = 0;
              });
              await page.locator('#boot-servidores-lista li', { hasText: 'Clube' }).locator('.servidor-desconectar').click();
              await page.waitForFunction(() => chamadas.some((c) => c.cmd === 'encerrar_sessao'), null, { timeout: 3000 });
              await page.waitForTimeout(400);
              const encerrados = await page.evaluate(() => chamadas.filter((c) => c.cmd === 'encerrar_sessao').map((c) => c.args?.carimbo?.sessao));
              assert.deepEqual(encerrados, [3], `DESCONECTAR encerrou outra coisa: ${encerrados}`);
              assert.deepEqual((await cartoes(page)).map((c) => c.nome), ['Esquiz0boys', 'Teste', 'Casa'], 'o cartão de Clube não saiu com a sessão');
              assert.deepEqual(erros, [], `erros na página: ${erros}`);
              console.log('  ok');
            } catch (e) {
              falhas.push(`${nome} ${largura}: ${e.message}`);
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
  if (!ANTES) console.log('\nconectados no cartão: a segunda lista saiu; conectado, Voltar e Desconectar no cartão, sem IP, e o cartão do conectado sem cartão');
})().catch((e) => { console.error(e); process.exit(1); });
