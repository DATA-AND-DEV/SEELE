// A boas-vindas da entrada com UMA marca no alto, e as ações só para quem ainda
// não começou (Interface 2.0, depois da passada de fidelidade).
//
// 1. Na entrada, a faixa do alto (`#barra-janela`) não repete a Chama e o
//    «SEELE»: o cabeçalho da entrada (`.boot-marca`) já os tem. Na sessão,
//    a assinatura vai para a coluna da esquerda. Na entrada a faixa também
//    não risca o alto (sem a linha de baixo, ela é só a margem da página).
// 2. «Começar» e «Já tenho as 24 palavras» aparecem na primeira abertura, sem
//    nome escolhido (`apelido_local` vazio); com um nome, a identidade já está
//    feita, e as duas saem. Escolher o nome pelo «Seu perfil» as tira na hora.
const assert = require('node:assert/strict');
const { servir, respostas } = require('./telas.cjs');
const pw = require('./playwright.cjs');

async function abrir(browser, porta, apelido, { largura = 1440, altura = 900 } = {}) {
  const page = await browser.newPage({ viewport: { width: largura, height: altura } });
  const erros = [];
  page.on('pageerror', (e) => erros.push(e.message));
  await page.addInitScript((tabela) => {
    window.__tabela = tabela;
    window.__TAURI__ = {
      core: { invoke: async (cmd) => tabela[cmd] ?? null },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, respostas({ apelido_local: apelido, snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], conhecidos: [] }));
  await page.goto(`http://127.0.0.1:${porta}`);
  await page.locator('#botao-hospedar').waitFor({ state: 'visible' });
  await page.locator('.boas-vindas').waitFor({ state: 'visible' });
  await page.waitForTimeout(300);
  return { page, erros };
}

const visivel = (page, seletor) => page.locator(seletor).first().isVisible();

/** O Início de cima para baixo: nenhuma peça encolhe abaixo do próprio
 *  conteúdo nem começa antes do fim da anterior, e o campo do convite acaba
 *  antes do «Entrar» (as mesmas medidas de `moldura-so-na-larga.cjs`). */
function asPecasDoInicio() {
  const boot = document.getElementById('tela-boot');
  const caixa = (no) => no.getBoundingClientRect();
  const pecas = ['.boas-vindas', '.boot-esq > .boot-painel-cabeca', '#boot-servidores', '.inicio-conectar', '.inicio-hospedar']
    .map((s) => [s, boot.querySelector(s)])
    .filter(([, no]) => !!no && !no.closest('[hidden]') && getComputedStyle(no).display !== 'none');
  const problemas = pecas.filter(([, no]) => no.scrollHeight > no.clientHeight + 1)
    .map(([s, no]) => `${s} encolheu: ${no.clientHeight} de ${no.scrollHeight} px`);
  for (let i = 1; i < pecas.length; i += 1) {
    if (caixa(pecas[i][1]).top < caixa(pecas[i - 1][1]).bottom - 1) problemas.push(`${pecas[i][0]} começa por cima de ${pecas[i - 1][0]}`);
  }
  const campo = boot.querySelector('.inicio-conectar .campo input');
  const entrar = document.getElementById('botao-conectar');
  if (caixa(campo).right > caixa(entrar).left + 1) {
    problemas.push(`o campo passa por baixo do Entrar: acaba em ${Math.round(caixa(campo).right)}, o Entrar começa em ${Math.round(caixa(entrar).left)}`);
  }
  return problemas;
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const porta = server.address().port;
  try {
    for (const engine of ['chromium', 'webkit']) {
      const browser = await pw[engine]().launch({ headless: true });
      try {
        // Primeira abertura: sem nome.
        const novo = await abrir(browser, porta, null);
        assert.equal(await visivel(novo.page, '.boot-marca'), true, 'a entrada perdeu a própria marca');
        assert.equal(await visivel(novo.page, '#barra-janela .barra-assinatura'), false,
          'duas marcas SEELE no alto da entrada: a faixa repete o cabeçalho');
        // E a faixa, sem a assinatura, não fica como uma tira vazia: sem a linha de baixo.
        const linha = (page) => page.evaluate(() => getComputedStyle(document.getElementById('barra-janela')).borderBottomColor);
        assert.equal(await linha(novo.page), 'rgba(0, 0, 0, 0)', 'a faixa vazia ainda risca o alto da entrada');
        assert.equal(await visivel(novo.page, '#boas-vindas-comecar'), true, 'sem nome, «Começar» sumiu');
        assert.equal(await visivel(novo.page, '#boas-vindas-palavras'), true, 'sem nome, «Já tenho as 24 palavras» sumiu');
        // As seções da entrada seguem a ordem visual e de teclado.
        assert.equal(await novo.page.locator('#boas-vindas-titulo').innerText(), 'Início');
        const secoes = await novo.page.locator('#tela-boot[data-moldura="ramal"] .boot-colunas > .boot-coluna:visible')
          .evaluateAll(nos => nos.map(no => {
            const { x, y, bottom } = no.getBoundingClientRect();
            return { x, y, bottom };
          }));
        assert.ok(secoes.length >= 2);
        for (const [i, secao] of secoes.entries()) {
          assert.equal(secao.x, secoes[0].x);
          if (i) assert.ok(secao.y >= secoes[i - 1].bottom);
        }
        // A lateral guarda o perfil e os atalhos. A entrada e a criação
        // continuam acessíveis pelo teclado, sem o segundo seletor «+ Novo».
        const coluna = novo.page.locator('.ramal-inicio-coluna');
        assert.deepEqual(await coluna.locator('> button').allInnerTexts().then(xs => xs.map(x => x.trim().split('\n').at(-1))),
          ['Início', 'Amigos', 'Ajustes', 'Seu perfil']);
        assert.equal(await novo.page.locator('.ramal-inicio-novo, #boot-amigos:visible, #boot-codigo:visible').count(), 0);
        // A lateral começa na faixa da janela e chega ao rodapé.
        // A amostra fica fora dos controles, dos botões e do perfil.
        const { width, y, height } = await coluna.boundingBox();
        const amostra = (x, y) => novo.page.screenshot({ clip: { x, y, width: 3, height: 3 } });
        const lateral = await amostra(2, y + 4);
        for (const x of [2, width - 4]) {
          assert.deepEqual(await amostra(x, 2), lateral, 'a faixa não acompanha a largura da lateral');
        }
        assert.notDeepEqual(await amostra(width + 2, 2), lateral, 'a faixa invadiu o conteúdo');
        assert.deepEqual(await amostra(2, y + height - 4), lateral, 'a lateral termina antes do rodapé');

        // A mesma agenda se sobrepõe à tela em uso. Atualizar as listas
        // não fecha o diálogo nem muda a página por baixo.
        const amigos = coluna.locator('.ramal-inicio-amigos');
        const agenda = novo.page.getByRole('dialog', { name: 'Amigos', exact: true });
        const conferirInicio = async () => {
          assert.equal(await novo.page.locator('#boas-vindas-titulo').innerText(), 'Início');
          assert.equal(await coluna.locator('.ramal-inicio-casa').getAttribute('aria-current'), 'page');
          assert.ok(await visivel(novo.page, '.boot-colunas'));
          assert.ok(await visivel(novo.page, '.boas-vindas'));
        };
        await conferirInicio();
        await amigos.click();
        assert.ok(await agenda.isVisible(), 'Amigos precisa abrir um diálogo');
        assert.ok(await agenda.evaluate(no => no.matches(':modal')));
        assert.equal(await amigos.getAttribute('aria-expanded'), 'true');
        await conferirInicio();
        await novo.page.locator('#boot-amigo-codigo').fill('EXEMPLO');
        await novo.page.evaluate(async () => {
          await desenharServidores();
          await desenharAmigos();
        });
        await conferirInicio();
        assert.ok(await agenda.locator('#boot-amigos').isVisible());
        await agenda.locator('.ramal-modal-fechar').click();
        assert.ok(await agenda.isHidden());
        assert.ok(await amigos.evaluate(no => no === document.activeElement));
        assert.equal(await amigos.getAttribute('aria-expanded'), 'false');
        for (const [nome, alvo] of [
          ['Amigos', '#ramal-agenda'], ['Ajustes', '#tela-server'],
          ['Entrar', '#servidores-endereco'], ['Criar um servidor', '#tela-preparar'],
        ]) {
          const botao = novo.page.getByRole('button', { name: nome, exact: true });
          assert.equal(await botao.count(), 1, nome);
          await botao.focus();
          await botao.press('Enter');
          await novo.page.locator(alvo).waitFor({ state: 'visible' });
          if (nome === 'Amigos') assert.equal(await novo.page.locator('#boot-amigo-codigo').inputValue(), 'EXEMPLO');
          await novo.page.keyboard.press('Escape');
          await novo.page.locator(alvo).waitFor({ state: 'hidden' });
          assert.ok(await botao.evaluate(e => e === document.activeElement), nome + ' recupera o foco');
        }
        // Escolher o nome (o que o «Seu perfil» grava) e redesenhar o rodapé tira as duas.
        await novo.page.evaluate(async () => {
          window.__tabela.apelido_local = 'Alex';
          await desenharPerfilDaEntrada();
        });
        assert.equal(await visivel(novo.page, '#boas-vindas-acoes'), false, 'com o nome escolhido, as ações ficaram');
        // A sessão põe a assinatura no topo da coluna de servidores.
        await novo.page.evaluate(() => {
          for (const secao of document.querySelectorAll('section.tela')) secao.hidden = true;
          document.getElementById('tela-sessao').hidden = false;
        });
        assert.equal(await visivel(novo.page, '#barra-janela .barra-assinatura'), false, 'a faixa repetiu a marca');
        assert.equal(await visivel(novo.page, '.ramal-coluna .trilha-chama'), true, 'a sessão ficou sem a Chama');
        assert.equal(await novo.page.locator('.ramal-coluna .ramal-marca span:visible').innerText(), 'SEELE');
        assert.equal(await novo.page.locator('#tela-sessao .trilha-chama:visible, #barra-janela .barra-chama:visible').count(), 1, 'duas marcas SEELE na sessão');
        const trilho = await novo.page.locator('.ramal-coluna').boundingBox();
        assert.deepEqual(await amostra(2, 2), await amostra(2, trilho.y + 4));
        assert.notDeepEqual(await amostra(2, 2), await amostra(trilho.width + 2, 2));
        const amigosDaSessao = novo.page.locator('.ramal-trilha-amigos');
        await amigosDaSessao.click();
        await novo.page.evaluate(() => desenharAmigos());
        assert.ok(await agenda.isVisible());
        assert.ok(await visivel(novo.page, '#tela-sessao'));
        assert.ok(await novo.page.locator('#tela-boot').isHidden());
        assert.equal(await agenda.locator('#boot-amigo-codigo').inputValue(), 'EXEMPLO');
        await novo.page.mouse.click(12, 105);
        assert.ok(await agenda.isHidden());
        assert.ok(await amigosDaSessao.evaluate(no => no === document.activeElement));
        assert.ok(await visivel(novo.page, '#tela-sessao'));
        assert.deepEqual(novo.erros, []);
        await novo.page.close();

        // Com nome já escolhido: a boas-vindas sem as duas ações.
        const comNome = await abrir(browser, porta, 'Alex');
        assert.equal(await visivel(comNome.page, '#boas-vindas-titulo'), true);
        assert.equal(await visivel(comNome.page, '#boas-vindas-acoes'), false,
          '«Começar» e «Já tenho as 24 palavras» para quem já tem nome');
        assert.equal(await visivel(comNome.page, '#barra-janela .barra-assinatura'), false);
        assert.deepEqual(comNome.erros, []);
        await comNome.page.close();

        // A identidade nova numa janela de 1024 px (2.0.7): a 1024 × 768 o
        // campo do convite parava por baixo do «Entrar»; na altura mínima da
        // janela do app (480 px, `tauri.conf.json`), com «Pelo terminal»
        // aberto, a apresentação e as duas ações encolhiam a zero por baixo de
        // «Meus servidores». A caixa do Início rola; nada se sobrepõe.
        for (const [largura, altura] of [[1024, 768], [1024, 480]]) {
          const estreita = await abrir(browser, porta, null, { largura, altura });
          assert.equal(await visivel(estreita.page, '#boas-vindas-acoes'), true, `${largura}×${altura}: sem nome, as ações sumiram`);
          assert.deepEqual(await estreita.page.evaluate(asPecasDoInicio), [], `${engine} ${largura}×${altura}: o Início se sobrepõe`);
          await estreita.page.locator('#tela-boot .ramal-terminal > summary').click();
          assert.equal(await estreita.page.locator('#tela-boot .ramal-terminal').evaluate((no) => no.open), true);
          assert.deepEqual(await estreita.page.evaluate(asPecasDoInicio), [], `${engine} ${largura}×${altura}, com «Pelo terminal» aberto: o Início se sobrepõe`);
          assert.deepEqual(estreita.erros, []);
          await estreita.page.close();
        }
        console.log(`${engine}: uma marca no alto da entrada, a da coluna na sessão; ações só sem nome; o Início inteiro a 1024 PASS`);
      } finally {
        await browser.close();
      }
    }
  } finally {
    server.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
