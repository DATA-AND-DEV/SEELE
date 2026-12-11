// UI de produto, ponte fixture: o banner do servidor (protocolo 18, SEELE 2.0.2).
//
// Na lista de canais: sem banner o cabeçalho é o de sempre (a mesma altura, sem
// a marca); com banner, a faixa aparece atrás do nome, o cabeçalho cresce até
// 3:1 da largura da coluna e a linha do nome continua na faixa de cima, na
// altura do cabeçalho da conversa. Os bytes são pedidos uma vez por hash, e
// tirar o banner devolve o cabeçalho de antes.
//
// Nas Configurações do servidor: o bloco «Banner» só aparece num servidor que
// fala o 18; escolher abre a camada de recorte com a moldura 3:1 e manda o
// pedaço 3:1 ao Rust; a recusa do servidor vira frase; remover chama o
// comando de tirar.
//
// `--mutante` tira a marca `data-banner` do cabeçalho, e a bancada reprova.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { servir, respostas, retrato } = require('./telas.cjs');
const engines = require('./playwright.cjs');

const HASH_A = '5b'.repeat(32);
const HASH_B = 'a7'.repeat(32);

(async () => {
  const server = servir();
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  try {
    const browser = await engines.chromium().launch({ headless: true });
    try {
      const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
      const erros = [];
      page.on('pageerror', e => erros.push(String(e.message)));
      await page.addInitScript(table => {
        window.table = table; window.calls = [];
        window.__TAURI__ = { core: { invoke: async (cmd, args) => {
          calls.push({ cmd, args });
          const r = table[cmd];
          if (r && typeof r === 'object' && Object.hasOwn(r, '__falha')) throw r.__falha;
          return typeof r === 'function' ? r(args) : (r ?? null);
        } }, event: { listen: async () => () => {} }, window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) } };
      }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [], amigos: [], contatos_da_agenda: [] }));
      if (process.argv.includes('--mutante')) {
        await page.route('**/banner-do-servidor.js', route => route.fulfill({
          contentType: 'text/javascript',
          body: fs.readFileSync(path.join(__dirname, '../ui/banner-do-servidor.js'), 'utf8').replace('if (uri) cabeca.dataset.banner = "";', 'if (uri) cabeca.dataset.semMarca = "";'),
        }));
      }
      await page.goto(`http://127.0.0.1:${server.address().port}`);

      // Duas imagens de 3:1 desenhadas aqui: o banner A e o banner B.
      await page.evaluate(r => {
        const canvas = document.createElement('canvas'); canvas.width = 600; canvas.height = 200;
        const ctx = canvas.getContext('2d');
        window.uris = ['#7a3b8f', '#2f7a5b'].map(cor => { ctx.fillStyle = cor; ctx.fillRect(0, 0, 600, 200); ctx.fillStyle = '#ffd08a'; ctx.beginPath(); ctx.arc(420, 120, 60, 0, 7); ctx.fill(); return canvas.toDataURL(); });
        table.banner_do_servidor = ({ hash }) => (hash === '5b'.repeat(32) ? uris[0] : uris[1]);
        table.fala_o_banner = true;
        window.r = { ...r, may_customise_server: true };
        table.snapshot = window.r;
        $('tela-boot').hidden = true; $('tela-sessao').hidden = false;
        desenhar(window.r);
      }, retrato());
      await page.waitForTimeout(200);

      const cabeca = () => page.evaluate(() => {
        const c = document.querySelector('#tela-sessao .canais-servidor');
        const linha = c.querySelector('.canais-servidor-linha').getBoundingClientRect();
        const conversa = document.querySelector('#vista-conversa .linha-barra, #vista-conversa header, .linha-barra');
        return {
          marca: c.hasAttribute('data-banner'),
          altura: c.getBoundingClientRect().height,
          largura: c.getBoundingClientRect().width,
          topo: c.getBoundingClientRect().top,
          linhaMeio: (linha.top + linha.bottom) / 2,
          faixaVisivel: !document.getElementById('canais-servidor-banner').hidden,
          src: document.getElementById('canais-servidor-banner-imagem').getAttribute('src'),
          conversaFundo: conversa ? conversa.getBoundingClientRect().bottom : null,
          // Contrato «Nome sobre a paisagem» (11/12): a faixa do cabeçalho que
          // contém o servidor (no Ramal, `.ramal-cabeca`), a caixa do nome e a
          // da imagem do banner.
          cabecaAltura: (c.closest('.ramal-cabeca') || c).getBoundingClientRect().height,
          nome: (({ left, top, right, bottom }) => ({ left, top, right, bottom }))(c.querySelector('.canais-servidor-nome').getBoundingClientRect()),
          imagem: (() => {
            const faixa = document.getElementById('canais-servidor-banner');
            const img = document.getElementById('canais-servidor-banner-imagem');
            const { left, top, right, bottom, width, height } = faixa.getBoundingClientRect();
            const vista = [faixa, img].every(el => { const s = getComputedStyle(el); return s.visibility !== 'hidden' && Number(s.opacity) > 0; });
            return { left, top, right, bottom, visivel: vista && width > 0 && height > 0 && !!img.getClientRects().length };
          })(),
        };
      });

      // ---- sem banner: o cabeçalho de sempre
      const antes = await cabeca();
      assert.equal(antes.marca, false, 'sem banner, o cabeçalho não ganha a marca');
      assert.equal(antes.faixaVisivel, false, 'sem banner, a faixa fica escondida');
      assert.equal(await page.evaluate(() => calls.filter(c => c.cmd === 'banner_do_servidor').length), 0);

      // ---- com banner: «Nome sobre a paisagem»
      await page.evaluate(async h => { r.banner_do_servidor = { hash: h, tipo: 'Png', bytes: 412000 }; await sincronizarBanner(r); }, HASH_A);
      const com = await cabeca();
      assert.equal(com.marca, true, 'com banner, o cabeçalho ganha `data-banner`');
      assert.equal(com.faixaVisivel, true);
      assert.equal(com.src, await page.evaluate(() => uris[0]));
      // Contrato do computador desde a escolha do Alexandre de 11/12, «Nome sobre
      // a paisagem» (decisão do dono do teste, Leif): o cabeçalho 3:1 da coluna
      // com o nome na faixa de cima deixou de valer. O 3:1 do arquivo enviado
      // não muda (o recorte, abaixo).
      // (i) O banner não custa espaço: a faixa do cabeçalho tem a mesma altura.
      assert.ok(Math.abs(com.cabecaAltura - antes.cabecaAltura) <= 2, `com banner, o cabeçalho muda de altura (${com.cabecaAltura} contra ${antes.cabecaAltura})`);
      // (ii) O nome fica inteiro dentro da imagem do banner, e a imagem está à vista.
      assert.equal(com.imagem.visivel, true, `com banner, a imagem não está à vista ${JSON.stringify(com.imagem)}`);
      assert.ok(com.nome.left >= com.imagem.left - 0.5 && com.nome.right <= com.imagem.right + 0.5 && com.nome.top >= com.imagem.top - 0.5 && com.nome.bottom <= com.imagem.bottom + 0.5,
        `o nome sai da imagem do banner ${JSON.stringify({ nome: com.nome, imagem: com.imagem })}`);
      // (iii) O nome não muda de lugar na página: o meio da linha, em posição absoluta.
      assert.ok(Math.abs(com.linhaMeio - antes.linhaMeio) <= 2, `o nome muda de lugar com o banner (${com.linhaMeio} contra ${antes.linhaMeio})`);
      const pedidos = await page.evaluate(() => calls.filter(c => c.cmd === 'banner_do_servidor'));
      assert.deepEqual(pedidos.map(c => c.args), [{ hash: HASH_A }]);

      // O mesmo hash não pede de novo, por mais retratos que cheguem.
      await page.evaluate(async () => { for (let i = 0; i < 8; i++) { desenhar(r); await sincronizarBanner(r); } });
      assert.equal(await page.evaluate(() => calls.filter(c => c.cmd === 'banner_do_servidor').length), 1);

      // Outro hash troca a imagem.
      await page.evaluate(async h => { r.banner_do_servidor = { hash: h, tipo: 'Png', bytes: 300000 }; await sincronizarBanner(r); }, HASH_B);
      assert.equal((await cabeca()).src, await page.evaluate(() => uris[1]));

      if (process.env.SEELE_PREVIEW_DIR) {
        fs.mkdirSync(process.env.SEELE_PREVIEW_DIR, { recursive: true });
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, 'chromium-banner-do-servidor.png') });
      }

      // ---- tirar: o cabeçalho volta a ser o de antes
      await page.evaluate(async () => { r.banner_do_servidor = null; await sincronizarBanner(r); });
      const depois = await cabeca();
      assert.equal(depois.marca, false);
      assert.equal(depois.faixaVisivel, false);
      assert.equal(depois.src, null);
      assert.ok(Math.abs(depois.altura - antes.altura) <= 1, `sem banner, a altura volta (${depois.altura} contra ${antes.altura})`);

      // ---- as Configurações: o bloco só num servidor 18
      await page.evaluate(async h => { r.banner_do_servidor = { hash: h, tipo: 'Png', bytes: 412000 }; await desenharBannerNasConfiguracoes(r); await sincronizarBanner(r); }, HASH_A);
      assert.equal(await page.locator('#server-banner-bloco').evaluate(n => n.hidden), false, 'num servidor 18, o bloco aparece');
      assert.equal(await page.locator('#server-banner-previa').getAttribute('src'), await page.evaluate(() => uris[0]));
      assert.equal(await page.locator('#server-banner-escolher').textContent(), 'Escolher banner');
      assert.equal(await page.locator('#server-banner-tirar').textContent(), 'Remover banner');
      // Sem a permissão, nada.
      await page.evaluate(async () => { await desenharBannerNasConfiguracoes({ ...r, may_customise_server: false }); });
      assert.equal(await page.locator('#server-banner-bloco').evaluate(n => n.hidden), true, 'sem a permissão, o bloco some');
      // Outra sessão, num servidor 17: o bloco não aparece.
      await page.evaluate(async () => {
        porNaVista({ sessao: 9, geracao: 1 });
        table.fala_o_banner = false;
        await desenharBannerNasConfiguracoes(r);
      });
      assert.equal(await page.locator('#server-banner-bloco').evaluate(n => n.hidden), true, 'num servidor 17, o bloco não aparece');
      await page.evaluate(async () => { porNaVista({ sessao: 1, geracao: 1 }); table.fala_o_banner = true; await desenharBannerNasConfiguracoes(r); });
      assert.equal(await page.locator('#server-banner-bloco').evaluate(n => n.hidden), false);

      // ---- escolher: a camada de recorte com a moldura 3:1, e o pedaço 3:1 ao Rust
      await page.evaluate(() => {
        table.escolher_banner_para_recortar = { escolheu: true, alca: 7, previa: uris[0], largura: 2400, altura: 1350, animada: false };
        table.enviar_banner_do_servidor = null;
        $('server-banner-escolher').click();
      });
      await page.locator('#recorte').waitFor({ state: 'visible', timeout: 3000 });
      assert.equal(await page.locator('#recorte').getAttribute('data-lado'), 'Banner');
      assert.equal(await page.locator('#recorte-titulo').textContent(), 'Recortar o banner');
      const moldura = await page.locator('#recorte-moldura').boundingBox();
      assert.ok(Math.abs(moldura.width / moldura.height - 3) < 0.05, `a moldura é 3:1 (${moldura.width} × ${moldura.height})`);
      await page.evaluate(() => confirmarORecorte());
      await page.waitForFunction(() => calls.some(c => c.cmd === 'enviar_banner_do_servidor'));
      const envio = await page.evaluate(() => calls.find(c => c.cmd === 'enviar_banner_do_servidor').args);
      assert.equal(envio.alca, 7);
      assert.ok(Math.abs(envio.recorte.largura / envio.recorte.altura - 3) < 0.01, `o pedaço é 3:1 (${JSON.stringify(envio.recorte)})`);
      assert.ok(envio.recorte.x + envio.recorte.largura <= 2400 && envio.recorte.y + envio.recorte.altura <= 1350, 'o pedaço cabe na imagem inteira');
      await page.waitForFunction(() => $('server-banner-estado').textContent === 'Banner trocado.');

      // ---- cancelar o recorte solta a imagem e não manda nada
      await page.evaluate(() => { calls.length = 0; table.escolher_banner_para_recortar = { escolheu: true, alca: 8, previa: uris[1], largura: 900, altura: 300, animada: true }; $('server-banner-escolher').click(); });
      await page.locator('#recorte').waitFor({ state: 'visible', timeout: 3000 });
      await page.evaluate(() => cancelarORecorte());
      await page.waitForFunction(() => calls.some(c => c.cmd === 'esquecer_imagem_a_recortar'));
      assert.equal(await page.evaluate(() => calls.some(c => c.cmd === 'enviar_banner_do_servidor')), false);
      assert.equal(await page.evaluate(() => calls.find(c => c.cmd === 'esquecer_imagem_a_recortar').args.alca), 8);

      // ---- a recusa do servidor vira frase
      await page.evaluate(() => { table.escolher_banner_para_recortar = { escolheu: true, alca: 9, previa: uris[0], largura: 1500, altura: 500, animada: false }; table.enviar_banner_do_servidor = { __falha: 'SemPermissao' }; $('server-banner-escolher').click(); });
      await page.locator('#recorte').waitFor({ state: 'visible', timeout: 3000 });
      await page.evaluate(() => confirmarORecorte());
      await page.waitForFunction(() => !$('server-banner-erro').hidden);
      assert.equal(await page.locator('#server-banner-erro').textContent(), 'Só quem administra o servidor pode trocar isto.');

      // ---- remover
      await page.evaluate(() => { calls.length = 0; $('server-banner-tirar').click(); });
      await page.waitForFunction(() => calls.some(c => c.cmd === 'tirar_banner_do_servidor'));
      await page.waitForFunction(() => $('server-banner-estado').textContent === 'Banner removido.');

      assert.deepEqual(erros, [], `erros na página: ${erros.join(' | ')}`);
      console.log('chromium: banner na lista («Nome sobre a paisagem»: mesma altura, nome dentro da imagem e no mesmo lugar; cache por hash, tirar), bloco só no 18, recorte 3:1, recusa e remoção PASS');
    } finally { await browser.close(); }
  } finally { server.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
