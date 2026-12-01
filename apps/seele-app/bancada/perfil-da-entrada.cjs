// A bolinha do perfil na tela inicial (pedido do dono: «na bolinha a foto
// atual, sem branco depois de trocar, e no contorno o banner escolhido»), com o
// HTML, o CSS e o desenho reais; só a ponte nativa é simulada, e ela guarda o
// perfil padrão como o `perfil_padrao.rs` (foto e capa em `data:`).
//
// # O que ela mede, pelos pixels da tela
//
// 1. **A foto no miolo, inteira e coberta**: a foto de teste é branca nas
//    bordas e vermelha no meio. O defeito pintava a foto no tamanho natural, e
//    a bolinha mostrava o canto de cima — branco.
// 2. **A capa no contorno**: azul no anel, e não no miolo.
// 3. **Trocar a foto vale na hora**, com o «Seu perfil» aberto, sem reabrir.
// 4. **Tirar a capa** (REMOVER, no diálogo de verdade): o contorno passa à cor
//    do perfil.
// 5. **Reabertura**: a página recarregada desenha o mesmo.
// 6. **Os recuos**: sem foto no padrão, o retrato desta máquina; sem nenhum,
//    a inicial; sem padrão legível, o contorno no laranja da marca.
// 7. **Um desenho velho não pinta por cima de um novo** (a ponte lenta).
//
// Rodar:  node apps/seele-app/bancada/perfil-da-entrada.cjs   (SEELE_PREVIEW_DIR grava as telas)

const assert = require('node:assert/strict');
const path = require('node:path');
const { servir } = require('./telas.cjs');
const engines = require('./playwright.cjs');

/** Um SVG em `data:` base64 (sem aspas, como os `data:` do produto). */
const svg = (corpo) => `data:image/svg+xml;base64,${Buffer.from(
  `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">${corpo}</svg>`).toString('base64')}`;
/** Branca nas bordas, a cor no meio: o canto de cima é branco. */
const foto = (cor) => svg(`<rect width="256" height="256" fill="#ffffff"/><circle cx="128" cy="128" r="110" fill="${cor}"/>`);
const capa = (cor) => svg(`<rect width="256" height="256" fill="${cor}"/>`);

const VERMELHO = [255, 0, 0];
const VERDE = [0, 200, 0];
const AZUL = [0, 0, 255];
const COR_DO_PERFIL = [0x6b, 0xff, 0xb6];
const LARANJA = [0xf2, 0x52, 0x1f];

function initScript(estado) {
  window.estadoDaBancada = estado;
  const atrasos = {};
  window.atrasoDaBancada = atrasos;
  const imagem = (url) => (url ? { hash: url.slice(-16), tipo: 'image/svg+xml', bytes: 1, url } : null);
  const padrao = () => (estadoDaBancada.padraoQuebrado ? Promise.reject('Io') : {
    revisao: 1, nome_exibido: 'Alex', pronomes: '', status: '', bio: '',
    cor: estadoDaBancada.cor, efeito: 'Nenhum',
    foto: imagem(estadoDaBancada.foto), capa: imagem(estadoDaBancada.capa),
  });
  const respostas = {
    snapshot: () => Promise.reject('NotConnected'),
    apelido_local: () => 'Alex',
    meu_retrato: () => estadoDaBancada.retrato,
    perfil_padrao: padrao,
    tirar_imagem_do_perfil_padrao: ({ lado }) => { estadoDaBancada[lado === 'Capa' ? 'capa' : 'foto'] = null; return null; },
    versoes_instaladas: () => [], servidores_guardados: () => [], conhecidos: () => [],
    mods_instalados: () => [], aceite_de_mods: () => ({ aceitos: [] }), plataforma: () => 'macos',
  };
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        // A resposta é a do momento do pedido; o atraso só a entrega depois.
        const r = respostas[cmd];
        const resposta = r ? r(args ?? {}) : null;
        if (atrasos[cmd]) await new Promise((ok) => setTimeout(ok, atrasos[cmd]));
        return resposta;
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const url = `http://127.0.0.1:${server.address().port}`;
  const browser = await engines[process.env.SEELE_BROWSER || 'chromium']().launch({ headless: true });
  const falhas = [];
  try {
    const abrir = async (estado, largura = 1400) => {
      const page = await browser.newPage({ viewport: { width: largura, height: 900 }, deviceScaleFactor: 2 });
      page.on('pageerror', (e) => falhas.push(e.message));
      await page.addInitScript(initScript, estado);
      await page.goto(url);
      await page.waitForFunction(() => document.getElementById('boot-perfil')?.dataset.contorno);
      // A entrada chega com uma animação (`entrada-chega`): os pixels só valem depois dela.
      await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running'));
      await page.waitForTimeout(150);
      return page;
    };

    /** Lê pixels de um PNG (coordenadas em px CSS, relativas ao recorte). */
    const ler = (page, png, largura, pontos) => page.evaluate(async ([b64, w, pontos]) => {
      const img = new Image();
      img.src = `data:image/png;base64,${b64}`;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = img.width; c.height = img.height;
      const g = c.getContext('2d');
      g.drawImage(img, 0, 0);
      const k = img.width / w;
      const saida = {};
      for (const [nome, [x, y]] of Object.entries(pontos)) {
        saida[nome] = [...g.getImageData(Math.floor(x * k), Math.floor(y * k), 1, 1).data].slice(0, 3);
      }
      return saida;
    }, [png.toString('base64'), largura, pontos]);

    /**
     * A bolinha (centro e alto do miolo) e **o contorno do botão inteiro**: o
     * meio da borda de cima, o lado da bolinha e o lado do nome — e um ponto de
     * dentro do botão, que não é contorno.
     */
    const cores = async (page, nome) => {
      const caixaB = await page.locator('#boot-perfil-inicial').boundingBox();
      assert.ok(caixaB && caixaB.width >= 30, `a bolinha aparece (${JSON.stringify(caixaB)})`);
      const caixa = await page.locator('#boot-perfil').boundingBox();
      const m = 2; // o anel passa 1 px para fora da caixa do botão
      const clip = { x: caixa.x - m, y: caixa.y - m, width: caixa.width + 2 * m, height: caixa.height + 2 * m };
      const png = await page.screenshot({ clip });
      if (process.env.SEELE_PREVIEW_DIR) {
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfil-da-entrada-${nome}.png`), clip: { x: clip.x - 8, y: clip.y - 8, width: clip.width + 16, height: clip.height + 16 } });
      }
      const bx = caixaB.x - clip.x;
      const by = caixaB.y - clip.y;
      const borda = m + 0.25; // dentro do anel (que vai de m − 1 a m + 1)
      return ler(page, png, clip.width, {
        miolo: [bx + caixaB.width / 2, by + caixaB.height / 2],
        // A foto de teste tem uma margem branca de ~2 px na bolinha; a 6 px do
        // alto, só a foto coberta dá a cor (no tamanho natural, é branco).
        alto: [bx + caixaB.width / 2, by + 6],
        topo: [clip.width / 2, borda],
        ladoDaBolinha: [borda, clip.height / 2],
        ladoDoNome: [clip.width - borda, clip.height / 2],
        dentro: [clip.width / 2, m + 3.5],
      });
    };
    const perto = (lido, esperado, onde) => {
      const d = Math.max(...lido.map((v, i) => Math.abs(v - esperado[i])));
      assert.ok(d <= 40, `${onde}: esperava ${esperado}, li ${lido}`);
    };
    const longe = (lido, esperado, onde) => {
      const d = Math.max(...lido.map((v, i) => Math.abs(v - esperado[i])));
      assert.ok(d > 80, `${onde}: não devia ser ${esperado}, li ${lido}`);
    };
    const naoBranco = (lido, onde) => assert.ok(Math.min(...lido) < 200, `${onde}: branco (${lido})`);
    /** O contorno do botão inteiro numa cor, e o miolo do botão sem ela. */
    const contornoInteiro = (c, cor, onde) => {
      perto(c.topo, cor, `${onde} (borda de cima)`);
      perto(c.ladoDaBolinha, cor, `${onde} (lado da bolinha)`);
      perto(c.ladoDoNome, cor, `${onde} (lado do nome)`);
      longe(c.dentro, cor, `${onde} (o interior do botão não é pintado)`);
    };

    // 1–2. Foto e capa do padrão, na pílula larga.
    let page = await abrir({ foto: foto('#ff0000'), capa: capa('#0000ff'), cor: '#6bffb6', retrato: null });
    assert.ok(await page.locator('#boot-perfil-nome').isVisible(), 'a pílula mostra o nome');
    let c = await cores(page, 'foto-e-capa');
    perto(c.miolo, VERMELHO, 'miolo com a foto');
    naoBranco(c.alto, 'o alto do miolo');
    contornoInteiro(c, AZUL, 'contorno com a capa');
    assert.equal(await page.locator('#boot-perfil-inicial').textContent(), '', 'sem inicial por cima da foto');

    // 3. Trocar a foto com o «Seu perfil» aberto: vale na hora (o véu do
    // diálogo cobre a entrada, então aqui a conferência é pelo estilo, e os
    // pixels vêm depois de fechar).
    await page.click('#boot-perfil');
    await page.waitForSelector('#perfil:not([hidden])');
    const verde = foto('#00c800');
    await page.evaluate((nova) => { estadoDaBancada.foto = nova; return lerOPerfilPadrao(); }, verde);
    await page.waitForFunction((nova) => document.getElementById('boot-perfil').style.getPropertyValue('--entrada-miolo').includes(nova.slice(-40)), verde);

    // 4. REMOVER a capa no diálogo de verdade: o contorno vira a cor do perfil.
    await page.click('#perfil-capa-remover');
    await page.waitForFunction(() => document.getElementById('boot-perfil').dataset.contorno === 'cor');
    // E fechar não desfaz nada.
    await page.click('#perfil-cancelar');
    await page.waitForSelector('#perfil', { state: 'hidden' });
    await page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running'));
    await page.waitForTimeout(150);
    c = await cores(page, 'depois-de-fechar');
    perto(c.miolo, VERDE, 'a foto trocada, depois de fechar');
    naoBranco(c.alto, 'o alto do miolo depois de trocar');
    contornoInteiro(c, COR_DO_PERFIL, 'contorno na cor do perfil, sem capa');
    const estado = await page.evaluate(() => estadoDaBancada);
    await page.close();

    // 5. Reabertura: o mesmo desenho.
    page = await abrir(estado);
    c = await cores(page, 'reaberta');
    perto(c.miolo, VERDE, 'a foto ao reabrir');
    contornoInteiro(c, COR_DO_PERFIL, 'o contorno ao reabrir');
    await page.close();

    // 5b. Estreito (abaixo de 700 px): o botão vira só a bolinha, sem o nome,
    // e o contorno é o do botão redondo.
    page = await abrir({ foto: foto('#ff0000'), capa: capa('#0000ff'), cor: '#6bffb6', retrato: null }, 420);
    assert.ok(!(await page.locator('#boot-perfil-nome').isVisible()), 'estreito, sem o nome');
    c = await cores(page, 'estreita');
    perto(c.miolo, VERMELHO, 'estreito, a foto');
    contornoInteiro(c, AZUL, 'estreito, o contorno do botão com a capa');
    await page.close();

    // 6. Os recuos.
    page = await abrir({ foto: null, capa: null, cor: '#6bffb6', retrato: foto('#ff0000') });
    c = await cores(page, 'retrato-da-maquina');
    perto(c.miolo, VERMELHO, 'sem foto no padrão, o retrato desta máquina');
    contornoInteiro(c, COR_DO_PERFIL, 'contorno na cor');
    await page.close();

    page = await abrir({ foto: null, capa: null, cor: '#6bffb6', retrato: null });
    assert.equal((await page.locator('#boot-perfil-inicial').textContent()).trim(), 'A', 'sem imagem, a inicial');
    c = await cores(page, 'inicial');
    contornoInteiro(c, COR_DO_PERFIL, 'contorno na cor, com a inicial');
    await page.close();

    page = await abrir({ padraoQuebrado: true, retrato: foto('#ff0000') });
    c = await cores(page, 'sem-padrao');
    perto(c.miolo, VERMELHO, 'sem padrão, o retrato');
    contornoInteiro(c, LARANJA, 'sem padrão, o contorno no laranja da marca');

    // 7. Um desenho lento e velho não pinta por cima do novo.
    await page.evaluate(async (azul) => {
      atrasoDaBancada.meu_retrato = 300;
      const velho = desenharPerfilDaEntrada();
      await new Promise((ok) => setTimeout(ok, 20));
      atrasoDaBancada.meu_retrato = 0;
      estadoDaBancada.retrato = azul;
      await desenharPerfilDaEntrada();
      await velho;
    }, foto('#0000ff'));
    c = await cores(page, 'sem-corrida');
    perto(c.miolo, AZUL, 'o desenho mais novo fica');
    await page.close();

    assert.deepEqual(falhas, [], 'nenhum erro de página');
    console.log('perfil-da-entrada: ok (foto coberta, capa no contorno, troca na hora, remover, reabertura, recuos, corrida)');
  } finally {
    await browser.close();
    server.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
