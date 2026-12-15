// **O servidor conectado, no próprio cartão** (2.0.3, captura do dono de
// 04/12): a entrada tinha, embaixo dos cartões, uma segunda lista com os
// mesmos servidores («Eszuiz0boys #HGGAN-… · conectada [Voltar] [Sair]»,
// «Teste 216.238.100.11:9001 · conectada [Voltar] [Sair]») e a frase «2
// conversas continuam abertas…». O dono: «Essas mensagens de voltar não fazem
// sentido». Ela duplicava os cartões e mostrava o IP e o código com «#».
//
// A primeira versão pôs no cartão «Voltar →» e DESCONECTAR. O dono, sobre ela:
// «o botão deve sempre ser abrir nos servidores; voltar e desconectar não
// fazem sentido em nenhum dos casos». O cartão conectado diz só «conectado», e
// o botão é «Abrir →», que volta à sessão aberta.
//
// # O que ela mede
//
// Em 1440, 2560 e no celular (390×844), no Chromium e no WebKit, com quatro
// servidores: Esquiz0boys (cartão pelo IP, sessão aberta pelo `#CÓDIGO`: casa
// pelo código), Teste (cartão e sessão pelo mesmo endereço), Clube (sessão
// aberta por um endereço digitado, sem cartão) e Casa (cartão, sem sessão).
//
// 1. A segunda lista e a frase não existem.
// 2. Esquiz0boys e Teste: «conectado» e «Abrir →», nenhum «Voltar» e nenhum
//    DESCONECTAR; o REMOVER deles continua. O clique volta à sessão
//    (`ver_sessao`), sem `connect`.
// 3. Clube ganha um cartão igual, conectado, enquanto a sessão existe, sem
//    REMOVER (não há o que esquecer).
// 4. Casa continua como era: «Abrir →» e REMOVER, sem «conectado».
// 5. Nenhum IP e nenhum «#» à vista nos cartões.
// 6. Desconectar é o «Sair do servidor» de dentro da sessão: depois de abrir
//    Clube pelo cartão, ele sai só da sessão de Clube (`disconnect` com o
//    carimbo dela), e o cartão de Clube some com ela.
//
// `--antes` só tira as capturas (para rodar sobre a árvore de antes);
// `--mutante` tira as sessões dos cartões; `--mutante=voltar` põe o «Voltar →»
// de volta no cartão conectado. Os dois reprovam. As capturas vão para
// `SEELE_CAPTURAS` (ou a pasta temporária).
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
const MUTANTE_VOLTAR = process.argv.includes('--mutante=voltar');
const MUTANTE = MUTANTE_VOLTAR || process.argv.includes('--mutante');
const SUFIXO = ANTES ? 'antes' : MUTANTE_VOLTAR ? 'mutante-voltar' : MUTANTE ? 'mutante' : 'depois';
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
  // Como o nativo (`Entrada`): a resposta traz o carimbo da sessão posta na vista.
  t.tabela.ver_sessao = ({ sessao } = {}) => {
    for (const s of window.__tabela.sessoes) s.na_vista = s.carimbo.sessao === sessao;
    return { carimbo: { sessao, geracao: 1 }, geracao: 1, snapshot: null };
  };
  const sair = ({ carimbo } = {}) => { window.__tabela.sessoes = window.__tabela.sessoes.filter((s) => s.carimbo.sessao !== carimbo?.sessao); return null; };
  t.tabela.encerrar_sessao = sair;
  t.tabela.disconnect = sair;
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
    const fonte = fs.readFileSync(path.join(__dirname, '../ui/camada-servidores.js'), 'utf8');
    const de = MUTANTE_VOLTAR
      ? 'elemento("span", "servidor-entrar", FRASES_DAS_SESSOES.abrirNoCartao)'
      : 'if (typeof variasSessoes !== "function" || !variasSessoes()) return [];';
    const para = MUTANTE_VOLTAR
      ? 'elemento("span", "servidor-entrar", aberta ? "Voltar →" : FRASES_DAS_SESSOES.abrirNoCartao)'
      : 'return [];';
    assert.ok(fonte.includes(de), `o mutante não acha o trecho: ${de}`);
    await page.route('**/camada-servidores.js', (route) => route.fulfill({
      contentType: 'text/javascript',
      body: fonte.replace(de, para),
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
      endereco: li.querySelector('.servidor-endereco')?.textContent,
      removerVisivel: Boolean(li.querySelector('.servidor-esquecer')?.getClientRects().length),
      entrar: li.querySelector('.servidor-entrar')?.textContent ?? null,
      botoes: [...li.querySelectorAll('button')].map((b) => (b.getAttribute('aria-label') || b.textContent).trim()),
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
        for (const largura of [1440, 2560, 390]) {
          const { page, erros, contexto } = await pagina(browser, porta, largura);
          try {
            await page.screenshot({ path: path.join(PASTA, `entrada-${nome}-${largura}-${SUFIXO}.png`), fullPage: true });
            // Os cartões de perto: no celular a lista fica abaixo da dobra.
            await page.locator('#boot-servidores').screenshot({ path: path.join(PASTA, `cartoes-${nome}-${largura}-${SUFIXO}.png`) });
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
                assert.ok(c.conectado, `a sessão de ${quem} não está marcada como conectada`);
                if (largura === 390) {
                  // Nas linhas abertas do Ramal a ação é Ver, sem Remover nem
                  // o endereço à vista. O botão inteiro ainda abre a sessão.
                  const sigla = quem === 'Clube' ? 'CL ' : '';
                  assert.equal(c.texto, `${sigla}${quem} Sessão aberta Ver`);
                  assert.equal(c.removerVisivel, false);
                } else {
                  assert.match(c.texto, /conectado/, `o cartão de ${quem} não diz «conectado»: ${c.texto}`);
                  assert.equal(c.removerVisivel, quem !== 'Clube');
                }
                assert.equal(c.entrar, 'Abrir →', `o botão do cartão conectado de ${quem} não é «Abrir →»: ${c.entrar}`);
                assert.equal(c.remover, quem !== 'Clube', `o REMOVER do cartão de ${quem} está errado: ${JSON.stringify(c.botoes)}`);
              }
              assert.match(por.Esquiz0boys.endereco, /seele:\/\/esquiz0boys/);
              if (largura !== 390) assert.match(por.Esquiz0boys.texto, /seele:\/\/esquiz0boys/, 'o cartão pelo código não diz o seele://');
              const casa = por.Casa;
              assert.ok(!casa.sessao && !casa.conectado && casa.remover, `o cartão sem sessão mudou: ${JSON.stringify(casa)}`);
              assert.equal(casa.entrar, 'Abrir →');
              assert.equal(casa.removerVisivel, true);
              assert.equal(await page.locator('#boot-servidores-lista .servidor-desconectar, #boot-servidores-lista [data-desconectar]').count(), 0, 'um DESCONECTAR voltou ao cartão');
              for (const c of lidos) {
                assert.doesNotMatch(c.texto, /Voltar|Desconectar/i, `«Voltar» ou «Desconectar» no cartão: ${c.texto}`);
                for (const b of c.botoes) assert.doesNotMatch(b, /voltar|desconectar/i, `botão «${b}» no cartão de ${c.nome}`);
                assert.doesNotMatch(c.texto, IP, `IP à vista no cartão: ${c.texto}`);
                assert.doesNotMatch(c.texto, /#/, `«#» à vista no cartão: ${c.texto}`);
              }
              // O clique no cartão conectado volta à sessão, sem discar.
              await page.evaluate(() => { chamadas.length = 0; });
              await page.locator('#boot-servidores-lista .servidor-linha[data-sessao="1"]').click();
              await page.waitForFunction(() => chamadas.some((c) => c.cmd === 'ver_sessao'), null, { timeout: 3000 });
              const feitos = await page.evaluate(() => chamadas.filter((c) => ['ver_sessao', 'connect'].includes(c.cmd)).map((c) => [c.cmd, c.args?.sessao ?? null]));
              assert.deepEqual(feitos, [['ver_sessao', 1]], `o cartão conectado discou: ${JSON.stringify(feitos)}`);
              // Desconectar do Clube pelo «Sair do servidor» de dentro da
              // sessão: abre pelo cartão, sai pelo menu, e só ele sai.
              await page.evaluate(() => {
                for (const t of document.querySelectorAll('section.tela')) t.hidden = true;
                $('tela-boot').hidden = false;
                chamadas.length = 0;
              });
              await page.locator('#boot-servidores-lista .servidor-linha[data-sessao="3"]').click();
              await page.waitForFunction(() => chamadas.some((c) => c.cmd === 'ver_sessao' && c.args?.sessao === 3), null, { timeout: 3000 });
              await page.evaluate(() => { chamadas.length = 0; $('menu-servidor-sair').click(); });
              await page.waitForFunction(() => chamadas.some((c) => ['disconnect', 'encerrar_sessao'].includes(c.cmd)), null, { timeout: 3000 });
              await page.evaluate(() => recarregarSessoes());
              await page.waitForTimeout(400);
              const saidas = await page.evaluate(() => chamadas.filter((c) => ['disconnect', 'encerrar_sessao'].includes(c.cmd)).map((c) => [c.cmd, c.args?.carimbo?.sessao ?? null]));
              assert.deepEqual(saidas, [['disconnect', 3]], `o «Sair do servidor» saiu de outra coisa: ${JSON.stringify(saidas)}`);
              assert.ok(await page.locator('#tela-boot').isVisible(), 'o «Sair do servidor» não voltou à entrada');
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
  if (!ANTES) console.log('\nconectados no cartão: a segunda lista saiu; o cartão conectado diz «conectado» e «Abrir →», sem Voltar nem Desconectar e sem IP; desconectar é o «Sair do servidor» da sessão');
})().catch((e) => { console.error(e); process.exit(1); });
