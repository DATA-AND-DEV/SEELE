// UI do celular com quadros animados e a ponte de tela cheia do produto.
// Sem argumentos usa a bancada local. Para repetir com a cena externa do Xcode:
// --url=http://127.0.0.1:8733/cinema?fullscreen=nativo
const assert = require('node:assert/strict');
const pw = require('./playwright.cjs');
const { servir } = require('./telas.cjs');
const { preparar, entrar, prepararPalco } = require('./celular-ramal-207.cjs');

async function abrirAqui(page, servidor) {
  await new Promise(ok => servidor.listen(0, '127.0.0.1', ok));
  await preparar(page, 'http://127.0.0.1:' + servidor.address().port + '/', { telaDoNavegador: true });
  await entrar(page);
  await prepararPalco(page);
  await page.evaluate(() => {
    const c = document.getElementById('palco-imagem');
    const ctx = c.getContext('2d');
    window.__FIXTURE = { pronto: false, quadros: 0 };
    function desenharQuadro() {
      if (__FIXTURE.fim) return;
      const x = __FIXTURE.quadros++ % c.width;
      ctx.fillStyle = '#103840';
      ctx.fillRect(0, 0, c.width, c.height);
      ctx.fillStyle = '#fc8';
      ctx.fillRect(x, 0, 20, c.height);
      __FIXTURE.pronto = true;
      requestAnimationFrame(desenharQuadro);
    }
    desenharQuadro();
  });
}

(async () => {
  const webkit = process.argv.includes('--webkit');
  const browser = await (webkit ? pw.webkit() : pw.chromium()).launch();
  const url = process.argv.find(a => a.startsWith('--url='))?.slice(6);
  const servidor = url ? null : servir();
  try {
    const page = await browser.newPage({ viewport: { width: 440, height: 956 }, isMobile: true, hasTouch: true });
    const erros = []; page.on('pageerror', e => erros.push(e.message));
    if (url) await page.goto(url);
    else await abrirAqui(page, servidor);
    await page.waitForFunction(() => window.__FIXTURE?.pronto, null, { timeout: 30000 });
    const cheia = url ? page.locator('#cel-chamada-cheia:visible, #palco-cheia:visible') : page.locator('#cel-chamada-cheia');
    const quadro = await page.evaluate(() => __FIXTURE.quadros);
    await cheia.click();
    await page.waitForFunction(() => document.body.dataset.cinemaModo);
    const nativa = await page.evaluate(() => Boolean(document.fullscreenElement || document.webkitFullscreenElement));
    const modo = await page.evaluate(() => document.body.dataset.cinemaModo);
    assert.equal(modo === 'nativa', nativa, 'CSS não pode fingir fullscreen');
    if (!webkit) assert(nativa, 'Chromium deve entrar em fullscreen real pelo gesto');
    await page.waitForFunction(q => __FIXTURE.quadros > q + 3, quadro);
    // Saída pelo navegador também deve devolver o layout sem encerrar imagem.
    if (nativa) await page.evaluate(() => document.exitFullscreen?.() ?? document.webkitExitFullscreen?.());
    else await page.locator('#palco-sair-da-cheia').click();
    await page.waitForFunction(() => !document.body.dataset.cinema);
    assert.equal(await page.locator('#palco-imagem').isVisible(), true);
    assert.equal(await page.locator('#palco-cheia').innerText(), 'Tela cheia');
    assert.equal(await cheia.isVisible(), true);
    assert.equal((await cheia.innerText()).trim(), 'Tela cheia');
    console.log(`PASS API real: ${nativa ? 'fullscreen nativo' : 'fallback explícito'}, saída e quadros preservados`);

    // Sem API genérica: testa canvas.captureStream/vídeo reais. Somente as
    // APIs de apresentação são controladas para simular iPhone no desktop.
    await page.evaluate(() => {
      document.documentElement.requestFullscreen = undefined;
      document.documentElement.webkitRequestFullscreen = undefined;
      Object.defineProperty(HTMLVideoElement.prototype, 'webkitSupportsFullscreen', { configurable: true, get: () => true });
      Object.defineProperty(HTMLVideoElement.prototype, 'webkitDisplayingFullscreen', { configurable: true, get() { return this.dataset.nativa === 'sim'; } });
      HTMLVideoElement.prototype.webkitEnterFullscreen = function () { this.dataset.nativa = 'sim'; this.dispatchEvent(new Event('webkitbeginfullscreen')); };
      HTMLVideoElement.prototype.webkitExitFullscreen = function () { delete this.dataset.nativa; this.dispatchEvent(new Event('webkitendfullscreen')); };
    });
    await cheia.click();
    await page.locator('#palco-abrir-nativa').waitFor();
    await page.evaluate(() => { window.videoDoTeste = videoDaTelaCheia; window.tracksDoTeste = videoDaTelaCheia.srcObject.getTracks(); });
    await page.waitForFunction(() => videoDoTeste.currentTime > 0);
    await page.locator('#palco-abrir-nativa').click();
    await page.waitForFunction(() => document.body.dataset.cinemaModo === 'nativa');
    await page.evaluate(() => videoDoTeste.webkitExitFullscreen());
    await page.waitForFunction(() => !document.body.dataset.cinema);
    assert(await page.evaluate(() => tracksDoTeste.every(t => t.readyState === 'ended') && videoDoTeste.srcObject === null && !videoDoTeste.isConnected));
    assert.equal(await page.locator('#palco-imagem').isVisible(), true);
    console.log('PASS apresentação iPhone controlada: stream de canvas real avança, segundo gesto entra, saída libera tracks/vídeo');

    await page.evaluate(() => { HTMLVideoElement.prototype.webkitEnterFullscreen = function () { throw Error('recusado'); }; });
    await cheia.click();
    await page.locator('#palco-abrir-nativa').waitFor();
    await page.locator('#palco-abrir-nativa').click();
    await page.waitForFunction(() => document.body.dataset.cinemaModo === 'pagina');
    assert(await page.locator('#palco-dica-girar').innerText().then(t => t.includes('tela cheia indisponível')));
    assert(await page.evaluate(() => videoDaTelaCheia === null));
    await page.locator('#palco-sair-da-cheia').click();
    assert.deepEqual(erros, []);
    console.log('PASS API recusada: fallback identificado, auxiliar liberado e saída disponível');

    await page.evaluate(() => {
      document.documentElement.requestFullscreen = () => Promise.reject(Error('sem suporte genérico'));
      HTMLVideoElement.prototype.webkitEnterFullscreen = function () { this.dataset.nativa = 'sim'; this.dispatchEvent(new Event('webkitbeginfullscreen')); };
    });
    await cheia.click();
    await page.locator('#palco-abrir-nativa').waitFor();
    await page.evaluate(local => {
      window.tracksDaTroca = videoDaTelaCheia.srcObject.getTracks();
      if (local) {
        // O próximo retrato da bancada deve retratar o fim da transmissão.
        // Se continuar publicando a mesma imagem o palco cancela a saída.
        __FIXTURE.fim = true;
        dados.snapshot.transmissoes = [];
        dados.snapshot.tela = null;
        desenhar(dados.snapshot);
      }
      botaoDeCinema(false);
    }, !url);
    await page.waitForFunction(() => !document.body.dataset.cinema);
    assert(await page.evaluate(() => videoDaTelaCheia === null && tracksDaTroca.every(t => t.readyState === 'ended')));
    assert.equal(await page.locator('#palco-abrir-nativa').count(), 0);
    assert.deepEqual(erros, []);
    console.log('PASS genérica recusada prepara alternativa; fim da transmissão cancela preparo e libera cópia');
  } finally { servidor?.close(); await browser.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
