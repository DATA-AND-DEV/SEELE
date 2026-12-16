// UI de produto, ponte fixture: ícone na trilha E3 e isolamento das respostas.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { servir, respostas, retrato } = require('./telas.cjs');
const engines = require('./playwright.cjs');
(async () => {
  const server = servir();
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  try { for (const engine of ['chromium', 'webkit']) {
    const browser = await engines[engine]().launch({ headless: true });
    try {
      const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
      await page.addInitScript(table => {
        window.table = table; window.calls = []; window.delayIcon = false;
        window.__TAURI__ = { core: { invoke: async (cmd, args) => {
          calls.push({ cmd, args });
          if (cmd === 'ver_sessao') {
            table.sessoes = table.sessoes.map(s => ({ ...s, na_vista: s.carimbo.sessao === args.sessao }));
            const escolhida = table.sessoes.find(s => s.na_vista);
            table.snapshot = { ...table.snapshot, server: escolhida.nome };
            return { carimbo: escolhida.carimbo, vista: 100 + args.sessao, snapshot: table.snapshot };
          }
          if (cmd === 'snapshot' && window.delaySnapshot) { delaySnapshot = false; return new Promise(ok => window.finishSnapshot = ok); }
          if (cmd === 'icone_do_server' && delayIcon) { delayIcon = false; return new Promise(ok => window.finishIcon = ok); }
          return table[cmd] ?? null;
        } }, event: { listen: async () => () => {} }, window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) } };
      }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [], amigos: [], contatos_da_agenda: [] }));
      if (process.argv.includes('--mutante')) await page.route('**/camada-sessoes.js', route => route.fulfill({ contentType: 'text/javascript', body: fs.readFileSync(path.join(__dirname, '../ui/camada-sessoes.js'), 'utf8').replace('rotulo, iconeDaSessao(s.carimbo)', 'rotulo, null') }));
      await page.goto(`http://127.0.0.1:${server.address().port}`);
      await page.evaluate(async r => {
        const canvas = document.createElement('canvas'); canvas.width = canvas.height = 56;
        const ctx = canvas.getContext('2d');
        window.icons = ['#398cd7', '#ef6044'].map(color => { ctx.fillStyle = color; ctx.fillRect(0, 0, 56, 56); ctx.fillStyle = 'white'; ctx.font = 'bold 32px sans-serif'; ctx.fillText('S', 17, 40); return Array.from(Uint8Array.from(atob(canvas.toDataURL().split(',')[1]), c => c.charCodeAt(0))); });
        window.r = r; table.snapshot = r; table.icone_do_server = icons[0];
        table.sessoes = [1, 2].map(id => ({ carimbo: { sessao: id, geracao: 1 }, nome: `Servidor ${id}`, endereco: `fixture-${id}`, na_vista: id === 1, enlace: 'online' }));
        porNaVista(table.sessoes[0].carimbo); await recarregarSessoes();
        $('tela-boot').hidden = true; $('tela-sessao').hidden = false;
        desenhar(r); await sincronizarIcone(r);
      }, retrato());
      const redes = page.locator('.ramal-coluna .ramal-servidores');
      assert.ok(await redes.isVisible());
      assert.equal(await page.locator('.linha-canais').count(), 0);
      const icon = page.locator('#trilha-sessoes [data-sessao="1"] img');
      await icon.waitFor({ timeout: 3000 });
      assert.ok(await icon.isVisible());
      const nomes = await page.locator('#trilha-sessoes button').evaluateAll(botoes =>
        botoes.map(b => getComputedStyle(b, '::after').content.replace(/^"|"$/g, '')));
      assert.deepEqual(nomes, ['Servidor 1', 'Servidor 2'], engine + ': o nome visível inclui o endereço ou o estado');
      const first = await icon.getAttribute('src');
      await page.evaluate(async () => { table.icone_do_server = icons[1]; r.icon_revision++; await sincronizarIcone(r); });
      assert.notEqual(await icon.getAttribute('src'), first);
      if (process.env.SEELE_PREVIEW_DIR) { fs.mkdirSync(process.env.SEELE_PREVIEW_DIR, { recursive: true }); await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `${engine}-icone-servidor.png`) }); }
      const count = await page.evaluate(() => calls.filter(c => c.cmd === 'icone_do_server').length);
      await page.evaluate(async () => { for (let i = 0; i < 10; i++) await sincronizarIcone(r); });
      assert.equal(await page.evaluate(() => calls.filter(c => c.cmd === 'icone_do_server').length), count);
      // Mesmo número de revisão, outra sessão: nunca herda a imagem de A.
      await page.evaluate(async () => { porNaVista(table.sessoes[1].carimbo); table.icone_do_server = null; await sincronizarIcone(r); });
      assert.equal(await page.locator('#trilha-sessoes [data-sessao="2"] img').count(), 0);
      assert.equal(await icon.count(), 1);
      assert.equal(await page.locator('#server-icone-previa').getAttribute('src'), null);
      await page.evaluate(async () => { porNaVista(table.sessoes[0].carimbo); await sincronizarIcone(r); });
      assert.equal(await page.locator('#server-icone-previa').getAttribute('src'), await icon.getAttribute('src'));
      // Snapshot antigo recusado pelo invoke não pode limpar a prévia atual.
      await page.evaluate(async () => {
        delaySnapshot = true; window.pendingSnapshot = seguirOServidor(); await Promise.resolve();
        porNaVista(table.sessoes[1].carimbo); table.icone_do_server = icons[0];
        await sincronizarIcone({icon_revision: 4});
        window.beforeLateSnapshot = $('server-icone-previa').src;
        finishSnapshot(r); await pendingSnapshot;
      });
      assert.equal(await page.locator('#server-icone-previa').getAttribute('src'), await page.evaluate(() => beforeLateSnapshot));

      // Reconexão da mesma sessão reinicia revisão e exige outra leitura.
      await page.evaluate(async () => { table.sessoes[0].carimbo.geracao = 2; porNaVista(table.sessoes[0].carimbo); table.icone_do_server = icons[0]; r.icon_revision = 0; await recarregarSessoes(); await sincronizarIcone(r); });
      assert.equal(await icon.getAttribute('src'), first);
      // A resposta pendente de A não apaga nem substitui a imagem nova de B.
      await page.evaluate(async () => { delayIcon = true; r.icon_revision++; window.pendingIcon = sincronizarIcone(r); await Promise.resolve(); porNaVista(table.sessoes[1].carimbo); table.icone_do_server = icons[1]; await sincronizarIcone({ icon_revision: 2 }); finishIcon(icons[0]); await pendingIcon; });
      assert.notEqual(await page.locator('#trilha-sessoes [data-sessao="2"] img').getAttribute('src'), first);
      await page.evaluate(async () => { table.icone_do_server = null; await sincronizarIcone({ icon_revision: 3 }); });
      assert.equal(await page.locator('#trilha-sessoes [data-sessao="2"] img').count(), 0);
      // O seletor continua funcionando com e sem ícone, inclusive na janela mínima.
      await page.evaluate(() => { calls.length = 0; });
      for (const [id, width, height] of [[1, 1280, 800], [2, 720, 480]]) {
        await page.setViewportSize({ width, height });
        assert.ok(await redes.isVisible());
        const destino = page.locator(`#trilha-sessoes [data-sessao="${id}"]`);
        assert.ok(await destino.isVisible());
        // O ícone e as marcas podem atualizar a placa durante o clique.
        // Reproduz o instante exato e verifica também o foco de teclado.
        await destino.focus();
        assert.ok(await destino.evaluate(botao => {
          desenharSessoes();
          return botao.isConnected && document.activeElement === botao;
        }), engine + ': a atualização perdeu o foco do servidor');
        await destino.evaluate(botao => {
          botao.addEventListener('pointerdown', () => desenharSessoes(), { once: true });
        });
        await destino.click();
        await page.waitForFunction(id => document.getElementById('canais-servidor-nome').textContent.includes('Servidor ' + id),
          id, { timeout: 3000 });
        await page.locator(`#trilha-sessoes [data-sessao="${id}"][aria-current="true"]`).waitFor({ timeout: 3000 });
        assert.ok(await page.locator('.painel-canais').isVisible());
        assert.ok(await page.locator('.ramal-voz').isVisible());
      }
      // Ao ativar sem mover o ponteiro (por exemplo, pela acessibilidade
      // do Mac), o nome da sessão também precisa ficar à vista.
      await page.evaluate(async () => {
        for (let i = 3; i <= 12; i++) table.sessoes.push({
          carimbo: { sessao: i, geracao: 1 }, nome: 'Servidor ' + i,
          endereco: 'fixture-' + i, na_vista: false, enlace: 'online',
        });
        await recarregarSessoes();
      });
      const ultimo = page.locator('#trilha-sessoes [data-sessao="12"]');
      const apareceInteiro = () => ultimo.evaluate(async botao => {
        await new Promise(ok => requestAnimationFrame(() => requestAnimationFrame(ok)));
        const r = botao.getBoundingClientRect(), lista = botao.closest('.ramal-servidores');
        const a = lista.getBoundingClientRect(), topo = a.top + lista.clientTop;
        return r.height > 0 && r.top >= topo - 1 && r.bottom <= topo + lista.clientHeight + 1;
      });
      await redes.evaluate(lista => { lista.scrollTop = 0; });
      assert.ok(!(await apareceInteiro()), engine + ': o último precisa começar fora da vista');
      await ultimo.evaluate(b => b.click());
      await page.waitForSelector('#trilha-sessoes [data-sessao="12"][aria-current="true"]', { timeout: 3000 });
      assert.ok(await apareceInteiro(), engine + ': faltou revelar o servidor escolhido na janela mínima');
      // Mudar de tamanho mantém a seleção à vista. Uma atualização comum
      // não deve roubar a rolagem de quem está procurando outro servidor.
      await page.setViewportSize({ width: 1440, height: 1350 });
      assert.ok(await apareceInteiro(), engine + ': servidor fora da coluna alta');
      await page.setViewportSize({ width: 720, height: 480 });
      assert.ok(await apareceInteiro(), engine + ': a volta da janela alta escondeu o servidor');
      await redes.evaluate(lista => { lista.scrollTop = 0; desenharSessoes(); });
      assert.ok(!(await apareceInteiro()), engine + ': a atualização desfez a rolagem manual');
      const trocas = await page.evaluate(() => calls.filter(c =>
        ['ver_sessao', 'connect', 'disconnect', 'leave_voice_room'].includes(c.cmd)).map(c => [c.cmd, c.args?.sessao]));
      assert.deepEqual(trocas, [['ver_sessao', 1], ['ver_sessao', 2], ['ver_sessao', 12]]);
      console.log(`${engine}: ícone E3, troca pela coluna, 12 sessões, rolagem, revisão/cache, reconexão, remoção e resposta atrasada PASS`);
    } finally { await browser.close(); }
  } } finally { server.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
