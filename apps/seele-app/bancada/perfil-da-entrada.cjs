// O botão do perfil na tela inicial (pedidos do dono: «na bolinha a foto
// atual, sem branco depois de trocar», e, depois da 1.2, a capa **enchendo** o
// botão — não só um anel em volta de um fundo preto — com o nome em branco de
// contorno preto), com o HTML, o CSS e o desenho reais; só a ponte nativa é
// simulada, e ela guarda o perfil padrão como o `perfil_padrao.rs` (foto e
// capa em `data:`).
//
// # O que ela mede, pelos pixels da tela
//
// 1. **A foto no miolo, inteira e coberta**: a foto de teste é branca nas
//    bordas e vermelha no meio. O defeito pintava a foto no tamanho natural, e
//    a bolinha mostrava o canto de cima — branco.
// 2. **A capa cheia**: azul na borda e no interior do botão inteiro — atrás
//    do nome também —, com a foto por cima na bolinha.
// 2b. **O nome legível sobre qualquer capa**: sobre uma capa branca, o nome
//    (creme) só aparece pelo contorno preto; sem ele não há pixel escuro.
// 2c. **O hover responde** também com a capa cheia (que cobre o fundo do
//    botão, onde o hover de antes mudava a cor).
// 3. **Trocar a foto vale na hora**, com o «Seu perfil» aberto, sem reabrir.
// 4. **Tirar a capa** (REMOVER, no diálogo de verdade): volta o desenho sem
//    capa — o anel na cor do perfil em volta da foto no pé da coluna.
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
     * Confere a foto, o anel que acompanha o retrato e a capa do botão.
     * O texto vem abaixo do retrato, inclusive com a janela estreita.
     */
    const cores = async (page, nome) => {
      const caixaB = await page.locator('#boot-perfil-inicial').boundingBox();
      assert.ok(caixaB && caixaB.width >= 30, `a bolinha aparece (${JSON.stringify(caixaB)})`);
      const caixa = await page.locator('#boot-perfil').boundingBox();
      const nomeVisivel = await page.locator('#boot-perfil-nome').boundingBox();
      const rotulo = await page.locator('#boot-perfil-rotulo').boundingBox();
      assert.ok(nomeVisivel && rotulo, 'o nome e «Seu perfil» aparecem');
      assert.ok(caixaB.y + caixaB.height <= nomeVisivel.y, 'o retrato não encobre o nome');
      assert.ok(nomeVisivel.y + nomeVisivel.height <= rotulo.y, 'o nome fica acima da ação');
      assert.ok(rotulo.y + rotulo.height <= caixa.y + caixa.height + 1, 'a ação cabe no botão');
      const m = 2;
      const clip = { x: caixa.x - m, y: caixa.y - m, width: caixa.width + 2 * m, height: caixa.height + 2 * m };
      const png = await page.screenshot({ clip });
      if (process.env.SEELE_PREVIEW_DIR) {
        await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfil-da-entrada-${nome}.png`), clip: { x: clip.x - 8, y: clip.y - 8, width: clip.width + 16, height: clip.height + 16 } });
      }
      const bx = caixaB.x - clip.x;
      const by = caixaB.y - clip.y;
      const borda = m + 0.25;
      return ler(page, png, clip.width, {
        // No pé da coluna, a capa continua no botão. O anel de cor
        // acompanha o retrato, sem contornar o nome nem «Seu perfil».
        anelAcima: [bx + caixaB.width / 2, by - 2],
        anelEsquerda: [bx - 2, by + caixaB.height / 2],
        anelDireita: [bx + caixaB.width + 2, by + caixaB.height / 2],
        miolo: [bx + caixaB.width / 2, by + caixaB.height / 2],
        // A foto de teste tem uma margem branca de ~2 px na bolinha; a 6 px do
        // alto, só a foto coberta dá a cor (no tamanho natural, é branco).
        alto: [bx + caixaB.width / 2, by + 6],
        topo: [clip.width / 2, borda],
        ladoDaBolinha: [borda, clip.height / 2],
        ladoDoNome: [clip.width - borda, nomeVisivel.y - clip.y + nomeVisivel.height / 2],
        dentro: [clip.width / 2, m + 3.5],
        // Perto do nome, sem pegar o contorno das letras.
        atrasDoNome: [clip.width - m - 4, nomeVisivel.y - clip.y + nomeVisivel.height / 2],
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
    /** A capa enchendo o botão: borda e interior na cor dela. */
    const capaCheia = (c, cor, onde) => {
      perto(c.topo, cor, `${onde} (borda de cima)`);
      perto(c.ladoDaBolinha, cor, `${onde} (lado da bolinha)`);
      perto(c.ladoDoNome, cor, `${onde} (lado do nome)`);
      perto(c.dentro, cor, `${onde} (o interior do botão)`);
      perto(c.atrasDoNome, cor, `${onde} (atrás do nome)`);
    };
    /**
     * Pixels escuros e claros na caixa do nome: o contorno preto e a letra
     * creme. Sobre uma capa branca, sem contorno, não há pixel escuro nenhum.
     */
    const tintasDoNome = async (page) => {
      const caixa = await page.locator('#boot-perfil-nome').boundingBox();
      const clip = { x: caixa.x - 2, y: caixa.y - 2, width: caixa.width + 4, height: caixa.height + 4 };
      const png = await page.screenshot({ clip });
      return page.evaluate(async (b64) => {
        const img = new Image();
        img.src = `data:image/png;base64,${b64}`;
        await img.decode();
        const c = document.createElement('canvas');
        c.width = img.width; c.height = img.height;
        const g = c.getContext('2d');
        g.drawImage(img, 0, 0);
        const d = g.getImageData(0, 0, img.width, img.height).data;
        let escuros = 0;
        for (let i = 0; i < d.length; i += 4) if (Math.max(d[i], d[i + 1], d[i + 2]) < 70) escuros++;
        return { escuros, total: d.length / 4 };
      }, png.toString('base64'));
    };
    /** O anel usa a cor do perfil sem preencher o resto do botão. */
    const anelDoRetrato = (c, cor, onde) => {
      perto(c.anelAcima, cor, `${onde} (borda de cima)`);
      perto(c.anelEsquerda, cor, `${onde} (esquerda)`);
      perto(c.anelDireita, cor, `${onde} (direita)`);
      longe(c.dentro, cor, `${onde} (o interior do botão não é pintado)`);
    };

    // 1–2. Foto e capa do padrão no pé da coluna.
    let page = await abrir({ foto: foto('#ff0000'), capa: capa('#0000ff'), cor: '#6bffb6', retrato: null });
    assert.ok(await page.locator('#boot-perfil-nome').isVisible(), 'o botão no pé da coluna mostra o nome');
    let c = await cores(page, 'foto-e-capa');
    perto(c.miolo, VERMELHO, 'miolo com a foto');
    naoBranco(c.alto, 'o alto do miolo');
    capaCheia(c, AZUL, 'a capa enche o botão');
    assert.equal(await page.locator('#boot-perfil-inicial').textContent(), '', 'sem inicial por cima da foto');
    // O valor do --seele-osso é o do sistema visual em vigor (o creme até a
    // 1.x, o claro da Frequência na 2.0): o que se prende é o token, resolvido.
    const osso = await page.evaluate(() => {
      const e = document.createElement('span'); e.style.color = 'var(--seele-osso)';
      document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c;
    });
    assert.notEqual(osso, 'rgb(0, 0, 0)', 'o --seele-osso não resolveu');
    assert.equal(await page.locator('#boot-perfil-nome').evaluate((n) => getComputedStyle(n).color),
      osso, 'o nome segue no creme (--seele-osso)');

    // 2c. O hover, com a capa cheia: o interior muda.
    await page.hover('#boot-perfil');
    await page.waitForTimeout(400);
    const comHover = await cores(page, 'foto-e-capa-hover');
    const mudou = Math.max(...comHover.dentro.map((v, i) => Math.abs(v - c.dentro[i])));
    assert.ok(mudou >= 20, `o hover responde sobre a capa (antes ${c.dentro}, com hover ${comHover.dentro})`);
    await page.mouse.move(0, 0);
    await page.waitForTimeout(400);
    await page.close();

    // 2b. Sobre uma capa branca, o nome creme só se lê pelo contorno preto.
    page = await abrir({ foto: foto('#ff0000'), capa: capa('#ffffff'), cor: '#6bffb6', retrato: null });
    c = await cores(page, 'capa-branca');
    capaCheia(c, [255, 255, 255], 'a capa branca enche o botão');
    const tintas = await tintasDoNome(page);
    assert.ok(tintas.escuros >= 40, `o nome tem contorno escuro sobre a capa branca (${tintas.escuros} de ${tintas.total} pixels escuros)`);
    await page.close();

    page = await abrir({ foto: foto('#ff0000'), capa: capa('#0000ff'), cor: '#6bffb6', retrato: null });

    // 3. Trocar a foto com o «Seu perfil» aberto: vale na hora (o véu do
    // diálogo cobre a entrada, então aqui a conferência é pelo estilo, e os
    // pixels vêm depois de fechar).
    await page.click('#boot-perfil');
    await page.waitForSelector('#perfil:not([hidden])');
    const verde = foto('#00c800');
    await page.evaluate((nova) => { estadoDaBancada.foto = nova; return lerOPerfilPadrao(); }, verde);
    await page.waitForFunction((nova) => (document.querySelector('#boot-perfil-inicial > img.boot-perfil-foto')?.getAttribute('src') ?? '').includes(nova.slice(-40)), verde);

    // 4. REMOVER a capa no diálogo de verdade: volta o anel na cor do perfil.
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
    anelDoRetrato(c, COR_DO_PERFIL, 'contorno na cor do perfil, sem capa');
    const estado = await page.evaluate(() => estadoDaBancada);
    await page.close();

    // 5. Reabertura: o mesmo desenho.
    page = await abrir(estado);
    c = await cores(page, 'reaberta');
    perto(c.miolo, VERDE, 'a foto ao reabrir');
    anelDoRetrato(c, COR_DO_PERFIL, 'o contorno ao reabrir');
    await page.close();

    // 5b. Na janela estreita, foto, nome e ação continuam juntos.
    page = await abrir({ foto: foto('#ff0000'), capa: capa('#0000ff'), cor: '#6bffb6', retrato: null }, 420);
    assert.ok(await page.locator('#boot-perfil-nome').isVisible(), 'o nome permanece na coluna estreita');
    c = await cores(page, 'estreita');
    perto(c.miolo, VERMELHO, 'estreito, a foto');
    capaCheia(c, AZUL, 'estreito, a capa no botão do perfil');
    await page.close();

    // 6. Os recuos.
    page = await abrir({ foto: null, capa: null, cor: '#6bffb6', retrato: foto('#ff0000') });
    c = await cores(page, 'retrato-da-maquina');
    perto(c.miolo, VERMELHO, 'sem foto no padrão, o retrato desta máquina');
    anelDoRetrato(c, COR_DO_PERFIL, 'contorno na cor');
    await page.close();

    page = await abrir({ foto: null, capa: null, cor: '#6bffb6', retrato: null });
    assert.equal((await page.locator('#boot-perfil-inicial').textContent()).trim(), 'A', 'sem imagem, a inicial');
    c = await cores(page, 'inicial');
    anelDoRetrato(c, COR_DO_PERFIL, 'contorno na cor, com a inicial');
    await page.close();

    page = await abrir({ padraoQuebrado: true, retrato: foto('#ff0000') });
    c = await cores(page, 'sem-padrao');
    perto(c.miolo, VERMELHO, 'sem padrão, o retrato');
    anelDoRetrato(c, LARANJA, 'sem padrão, o contorno no laranja da marca');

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
    console.log('perfil-da-entrada: ok (foto coberta, capa cheia, nome contornado, hover, troca na hora, remover, reabertura, recuos, corrida)');
  } finally {
    await browser.close();
    server.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
