// A região `operador.barra` e a capa de quem usa na folha «Seu perfil», na
// moldura do Ramal (2.0.7, marco 3, decisão 3 do Leif: «como no celular, com o
// contrato intacto»). Com o HTML, o CSS e os scripts reais; só a ponte nativa
// é simulada, no molde de `nucleo.cjs`.
//
// # O que ela mede
//
// 1. **O contrato não muda**: o ponto `operador.barra` continua com o mesmo
//    contêiner (`#operador-mods`, `CONTEINERES_DOS_PONTOS`), o mesmo nó, e um
//    MOD de API 6 o preenche como antes.
// 2. **Ele mora na folha do perfil**: dentro de `#perfil`, logo abaixo do
//    título, e fora da tela do servidor. Com a folha fechada, nada do MOD fica
//    à vista na tela (o canto do usuário não volta a ser uma barra).
// 3. **«Seu perfil», na trilha, abre a folha com ele à vista**, entre o título
//    e o corpo, e a capa de quem usa no cabeçalho da folha.
// 4. **O tema da região vale onde ela está**: as cores que um tema dá a
//    `operador.barra` chegam ao contêiner, e o texto do MOD as usa.
// 5. **Conteúdo alto não cobre a folha**: a região tem teto e rola por dentro;
//    SALVAR, CANCELAR e o campo do nome continuam à vista e livres.
// 6. Sem erro de página, no Chromium e no WebKit, a 1280 × 720 e na janela
//    mínima (720 × 480).
//
// Rodar:  node apps/seele-app/bancada/mods-na-folha-do-perfil.cjs

const assert = require('node:assert/strict');
const { servir, respostas, retrato } = require('./telas.cjs');
const { chromium, webkit } = require('./playwright.cjs');

const REGIAO = { fundo: '#203040', painel: '#2a3a4a', texto: '#f4e9c8', apagado: '#b8c0c8', acento: '#e0a030', borda: '#506070' };

async function caso(navegador, motor, [largura, altura]) {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const page = await navegador.newPage({ viewport: { width: largura, height: altura } });
  motor = `${motor} ${largura}×${altura}`;
  const erros = [];
  page.on('pageerror', (e) => erros.push(e.message));
  try {
    await page.addInitScript((tabela) => {
      window.testTable = tabela;
      window.__TAURI__ = {
        core: { invoke: async (cmd) => testTable[cmd] ?? null },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    const inicio = await page.evaluate(async (r) => {
      testTable.snapshot = r;
      $('tela-boot').hidden = true;
      $('tela-sessao').hidden = false;
      desenhar(r);
      entrarNaGeracao(1);
      const mod = { id: 'teste/folha', hash: 'h', api: 6 };
      const inst = new InstanciaDeMod(mod.id, mod.hash, geracaoDaSessao, { pedirEncerramento() {}, async encerrou() { return true; }, entregar() {} });
      inst.estado = ESTADOS_DE_MOD.ativa;
      modsCarregados.set(mod.id, inst);
      window.__mod = { mod, inst };
      const tela = document.createElement('canvas');
      tela.width = 64; tela.height = 32;
      tela.getContext('2d').fillRect(0, 0, 64, 32);
      testTable.ler_imagem_mod = { papel: 'imagem', bytes: 256, uri: tela.toDataURL() };
      contribuicoesDosMods.registrar(mod, inst, { ponto: 'pessoa.capa', modo: 'substituir', alvo: String(testTable.snapshot.me),
        conteudo: { doServidor: { canal: 1, campo: 'image', pedido: { transporte: 'volume', path: 'volume:capa' } } } });
      window.__linha = contribuicoesDosMods.registrar(mod, inst, { ponto: 'operador.barra', modo: 'adicionar',
        conteudo: [{ forma: 'texto', chave: 't', dentro: 'uma linha do MOD na barra de quem usa' }] }).handle;
      desenhar(r);
      await new Promise((ok) => setTimeout(ok, 300));
      const regiao = document.getElementById('operador-mods');
      const naTela = [...document.querySelectorAll('#tela-sessao *')].filter((n) => n.checkVisibility?.() && /uma linha do MOD/.test(n.textContent ?? '') && n.children.length === 0);
      return {
        moldura: $('tela-sessao').dataset.moldura ?? null,
        conteiner: CONTEINERES_DOS_PONTOS['operador.barra'],
        mesmoNo: document.querySelector(CONTEINERES_DOS_PONTOS['operador.barra']) === regiao,
        naFolha: regiao?.parentElement === document.querySelector('#perfil .perfil-caixa'),
        logoAbaixoDoTitulo: regiao?.previousElementSibling === document.querySelector('#perfil .perfil-cabeca'),
        foraDaTela: !document.getElementById('tela-sessao').contains(regiao),
        comOMod: Boolean(regiao?.textContent.includes('uma linha do MOD')),
        aVistaNaTela: naTela.length,
        operadorAVista: Boolean(document.querySelector('#tela-sessao .operador')?.checkVisibility?.()),
      };
    }, retrato());
    assert.equal(inicio.moldura, 'ramal', `${motor}: a tela não está na moldura do Ramal`);
    assert.equal(inicio.conteiner, '#operador-mods', `${motor}: o contêiner do ponto mudou: ${JSON.stringify(inicio)}`);
    assert.ok(inicio.mesmoNo && inicio.comOMod, `${motor}: o MOD não preencheu o contêiner do ponto: ${JSON.stringify(inicio)}`);
    assert.ok(inicio.naFolha && inicio.logoAbaixoDoTitulo && inicio.foraDaTela, `${motor}: a região não está logo abaixo do título da folha do perfil: ${JSON.stringify(inicio)}`);
    assert.equal(inicio.aVistaNaTela, 0, `${motor}: com a folha fechada, o MOD do operador aparece na tela: ${JSON.stringify(inicio)}`);
    assert.equal(inicio.operadorAVista, false, `${motor}: o bloco do operador voltou à tela`);

    // 3. «Seu perfil», na trilha, abre a folha com a região e a capa.
    await page.click('.trilha .ramal-trilha-perfil');
    await page.waitForFunction(() => !document.getElementById('perfil').hidden);
    await page.waitForTimeout(300);
    const aberta = await page.evaluate(() => {
      const caixa = (sel) => { const n = document.querySelector(sel); if (!n || !n.getClientRects().length) return null; const b = n.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height, b: b.bottom }; };
      return {
        regiao: caixa('#operador-mods'), cabeca: caixa('#perfil .perfil-cabeca'), corpo: caixa('#perfil .perfil-corpo'),
        texto: document.querySelector('#operador-mods')?.innerText ?? '',
        comCapa: document.querySelector('#perfil .perfil-cabeca')?.hasAttribute('data-com-capa') ?? false,
      };
    });
    assert.ok(aberta.regiao && aberta.regiao.h > 0 && /uma linha do MOD/.test(aberta.texto), `${motor}: a região não aparece na folha aberta: ${JSON.stringify(aberta)}`);
    assert.ok(aberta.regiao.y >= aberta.cabeca.b - 1 && aberta.regiao.b <= aberta.corpo.y + 1, `${motor}: a região não fica entre o título e o corpo da folha: ${JSON.stringify(aberta)}`);
    assert.equal(aberta.comCapa, true, `${motor}: a capa de quem usa não veste o cabeçalho da folha`);

    // 4. O tema da região chega a ela, e o texto do MOD o usa.
    const tema = await page.evaluate((regiao) => {
      temaDosMods.set('bancada', { regioes: { 'operador.barra': regiao } });
      escreverOTemaDaSessao();
      return new Promise((ok) => setTimeout(() => {
        const r = document.getElementById('operador-mods');
        const o = document.querySelector('#tela-sessao .operador');
        const linha = r.querySelector('.contribuicao-de-mod') ?? r.firstElementChild;
        ok({
          painelNoOperador: o.style.getPropertyValue('--seele-negro-painel'),
          painelNaRegiao: r.style.getPropertyValue('--seele-negro-painel'),
          corNaRegiao: r.style.getPropertyValue('color'),
          corDoTexto: linha ? getComputedStyle(linha).color : null,
        });
      }, 100));
    }, REGIAO);
    assert.ok(tema.painelNoOperador && tema.painelNaRegiao === tema.painelNoOperador && tema.corNaRegiao, `${motor}: o tema da região não chegou à folha: ${JSON.stringify(tema)}`);
    assert.equal(tema.corDoTexto, 'rgb(244, 233, 200)', `${motor}: o texto do MOD não usa o texto da região: ${JSON.stringify(tema)}`);
    await page.evaluate(() => { temaDosMods.delete('bancada'); escreverOTemaDaSessao(); });
    await page.waitForTimeout(100);
    const semTema = await page.evaluate(() => document.getElementById('operador-mods').style.getPropertyValue('--seele-negro-painel'));
    assert.equal(semTema, '', `${motor}: o tema saiu da sessão e ficou na região`);

    // 5. Conteúdo alto: a região tem teto, e a folha continua inteira e livre.
    const alto = await page.evaluate(async () => {
      const { mod, inst } = window.__mod;
      contribuicoesDosMods.revogar(window.__linha, { id: mod.id, instancia: inst });
      const linhas = Array.from({ length: 40 }, (_, i) => ({ forma: 'texto', chave: `l${i}`, dentro: `linha ${i} de um MOD que escreve demais` }));
      contribuicoesDosMods.registrar(mod, inst, { ponto: 'operador.barra', modo: 'adicionar', conteudo: linhas });
      desenhar(testTable.snapshot);
      await new Promise((ok) => setTimeout(ok, 300));
      const livre = (sel) => {
        const n = document.querySelector(sel);
        if (!n || n.closest('[hidden]') || !n.getClientRects().length) return { sel, aVista: false };
        const b = n.getBoundingClientRect();
        const alvo = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
        return { sel, aVista: b.bottom <= innerHeight && b.top >= 0, livre: Boolean(alvo && (alvo === n || n.contains(alvo))) };
      };
      const r = document.getElementById('operador-mods');
      return {
        altura: r.getBoundingClientRect().height, rola: r.scrollHeight > r.clientHeight + 1,
        pecas: ['#perfil-salvar', '#perfil-cancelar', '#perfil-apelido'].map(livre),
      };
    });
    assert.ok(alto.altura <= 120 && alto.rola, `${motor}: a região alta não ficou no teto rolando por dentro: ${JSON.stringify(alto)}`);
    for (const p of alto.pecas) assert.ok(p.aVista && p.livre, `${motor}: com o MOD alto, ${p.sel} não está à vista e livre: ${JSON.stringify(alto)}`);

    await page.evaluate(() => fecharPerfil());
    assert.deepEqual(erros, [], `${motor}: erros de página`);
    console.log(`${motor}: a região do operador e a capa moram na folha «Seu perfil»; o contrato e o tema da região seguem; nada cobre a folha`);
  } finally {
    await page.close();
    server.close();
  }
}

(async () => {
  for (const [motor, abrirNavegador] of [['chromium', chromium], ['webkit', webkit]]) {
    const navegador = await abrirNavegador().launch({ headless: true });
    try {
      // A janela comum e a mínima (720 × 480): a folha inteira, sem nada cortado.
      for (const tamanho of [[1280, 720], [720, 480]]) await caso(navegador, motor, tamanho);
    } finally { await navegador.close(); }
  }
  console.log('mods-na-folha-do-perfil: ok');
})().catch((falha) => { console.error(falha); process.exit(1); });
