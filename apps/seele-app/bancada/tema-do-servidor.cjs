// O tema do servidor na casca (rascunho da API 6, §9; tarefa 17d da F3), com
// o HTML, o CSS e o tema reais; só a ponte nativa é simulada. No molde de
// `capa.cjs`.
//
// # O que ela mede
//
// O núcleo guarda o `TemaMudou`, e o retrato o leva em `tema_do_servidor`
// (testes em `seele-core` e `seele-ffi`). Aqui, a outra metade:
//
// 1. **O tema chega e é aplicado antes de desenhar a sessão**: os tokens dele
//    em `#tela-sessao`, com as mesmas tabelas e os mesmos pisos do tema de um
//    MOD.
// 2. **`None` o tira por inteiro**: nenhum token do tema fica.
// 3. **Um tema que a janela recusa não fica** — nem o de antes —, e o motivo
//    vai ao `seele.log`.
// 4. **Sair da sessão o tira**, como o tema de um MOD.
// 5. **A escolha de quem vê e o evento `tema`** (tarefa 17f; rascunho §9, B2):
//    «o SEELE desenha» para a aparência tira o tema daquele servidor nesta
//    máquina, e o MOD que o declarou recebe `tema` com `estado: 'nativo'`;
//    voltar ao automático o devolve, com `aplicado`; um tema recusado manda
//    `recusado` com os pares (`frente`, `fundo`, `razao`, `piso`).
// 6. **A janela que sobe depois do tema também sabe**: o `TemaMudou` chega
//    logo depois do `Session`, antes de a janela do MOD estar de pé; o
//    desfecho fica guardado, e o `montarOMod` de verdade o entrega quando o
//    código do MOD termina de rodar.
// 7. **A prévia** (tarefa 17g; rascunho §9, B4): na 6, `SeeleUI.tema` sem
//    `previa` é recusado pelo nome; com `{ previa: true, superficie }`, ela
//    vale só nesta máquina, por cima do tema publicado, com o selo «prévia não
//    publicada», e o evento `tema` volta com `previa: true`; `null` a tira sem
//    fechar a superfície, e fechar a superfície a tira; uma prévia sem
//    contraste é recusada com os pares, e não fica.
// 8. **A herança e a citação** (tarefa 17h; rascunho §9, B8): a `folha` e o
//    `dialogo` pintam com o tema em vigor, e um estilo que cita um token —
//    `cor: { tema: 'acento' }` — tem a cor do tema, e muda quando ele muda; um
//    nome que não é do tema é recusado como qualquer cor que não serve.
// 9. **A linha da aparência em QUEM DESENHA O QUE** (tarefa 17f): na API 6 o
//    tema é do servidor e a janela não registra o ponto, então a linha não sai
//    do registro; ela diz quem pinta, oferece «o SEELE desenha» e a volta, e a
//    troca vale **na hora**, sem outro retrato. O recusado é dito, e o
//    DIAGNÓSTICO chama o tema do servidor pelo nome, e não de tema da API 3.
// 10. **O modo** (tarefa 17i, item 2): `modo: 'claro' | 'escuro'` escreve o
//    `color-scheme` da sessão, e sai com o tema; o que discorda do fundo é
//    recusado, e o tema não fica. (A conferência, caso a caso, é do vetor
//    `chaves-do-tema.json`, nas duas pontas.)
// 11. **Os tokens por região** (tarefa 17i, item 3): as cores de uma região
//    vão ao contêiner dela — a lista de pessoas escura numa sessão clara —, o
//    resto da sessão fica com o tema da sessão, e os itens do núcleo com as
//    cores do produto; uma região abaixo do piso recusa o tema inteiro, e o MOD
//    ouve `recusado` com a `regiao` e os pares; o tema sem regiões as tira.
//
// Rodar:  node apps/seele-app/bancada/tema-do-servidor.cjs

const assert = require('node:assert/strict');
const { servir, respostas, retrato } = require('./telas.cjs');
const { chromium } = require('./playwright.cjs');

/** Um tema claro que os pares aceitam (o de `tema-claro-legivel.cjs`). */
const CLARO = { fundo: '#f2ece0', painel: '#e6dfd0', texto: '#12100e', apagado: '#5a5148', acento: '#8a4a00', borda: '#b8ad9c' };

(async () => {
  const server = servir();
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  const browser = await chromium().launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.addInitScript(table => {
      window.testTable = table;
      window.testCalls = [];
      window.__TAURI__ = {
        core: { invoke: async (cmd, args) => { testCalls.push({ cmd, args }); return testTable[cmd] ?? null; } },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(r => {
      testTable.snapshot = r;
      $('tela-boot').hidden = true;
      $('tela-sessao').hidden = false;
      desenhar(r);
    }, retrato());

    // Os tokens do tema em `#tela-sessao`, pelo nome da API.
    const tokens = () => page.evaluate(() => Object.fromEntries(Object.entries(TEMA_DA_API)
      .map(([nome, token]) => [nome, $('tela-sessao').style.getPropertyValue(token).trim()])
      .filter(([, valor]) => valor)));
    const desenharCom = (tema) => page.evaluate((tema) => {
      testTable.snapshot = { ...testTable.snapshot, tema_do_servidor: tema };
      desenhar(testTable.snapshot);
    }, tema);
    const comoVeio = { mod_id: 'seele/estilo', valores: JSON.stringify(CLARO) };

    // 1. O tema chega e é aplicado.
    assert.deepEqual(await tokens(), {}, 'a sessão começou com tokens de tema');
    await desenharCom(comoVeio);
    const aplicados = await tokens();
    for (const [nome, cor] of Object.entries(CLARO)) {
      assert.equal(aplicados[nome], cor, `o tema do servidor não pôs «${nome}» na sessão: ${JSON.stringify(aplicados)}`);
    }

    // 2. `None` o tira por inteiro.
    await desenharCom(null);
    assert.deepEqual(await tokens(), {}, 'o None do servidor deixou tokens do tema na sessão');

    // 3. Um tema que a janela recusa — o acento igual ao fundo — não fica, nem
    //    o de antes, e o motivo vai ao seele.log.
    await desenharCom(comoVeio);
    const antesDoLog = await page.evaluate(() => testCalls.length);
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...CLARO, acento: CLARO.fundo }) });
    assert.deepEqual(await tokens(), {}, 'um tema recusado deixou tokens na sessão, dele ou do de antes');
    const linha = await page.evaluate((de) => testCalls.slice(de).find((c) => c.cmd === 'registrar_da_janela')?.args, antesDoLog);
    assert.ok(linha && linha.modId === 'seele/estilo' && /tema/.test(linha.oQue), `o tema recusado não foi ao seele.log: ${JSON.stringify(linha)}`);

    // 5. A escolha de quem vê e o evento `tema`, à janela do MOD que o
    //    declarou.
    await page.evaluate(() => {
      entrarNaGeracao(1);
      window.temas = [];
      const inst = new InstanciaDeMod('seele/estilo', 'h', geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; },
        entregar(m) { if (m.tipo === 'evento' && m.nome === 'tema') temas.push(JSON.parse(JSON.stringify(m))); },
      });
      inst.estado = ESTADOS_DE_MOD.ativa;
      inst.api = 6;
      modsCarregados.set('seele/estilo', inst);
    });
    const ultimoTema = () => page.evaluate(() => temas.at(-1) ?? null);
    await desenharCom(null);
    await desenharCom(comoVeio);
    assert.deepEqual(await ultimoTema(), { tipo: 'evento', nome: 'tema', estado: 'aplicado', previa: false }, 'o MOD não soube que o tema foi aplicado');
    await page.evaluate(() => escolherApresentacao('servidor.aparencia', NATIVO));
    await desenharCom(comoVeio);
    assert.deepEqual(await tokens(), {}, '«o SEELE desenha» não tirou o tema do servidor desta máquina');
    assert.deepEqual(await ultimoTema(), { tipo: 'evento', nome: 'tema', estado: 'nativo', previa: false }, 'o MOD não soube que quem vê escolheu o SEELE');
    await page.evaluate(() => escolherApresentacao('servidor.aparencia', ''));
    await desenharCom(comoVeio);
    assert.equal((await tokens()).fundo, CLARO.fundo, 'voltar ao automático não devolveu o tema');
    assert.equal((await ultimoTema())?.estado, 'aplicado', 'o MOD não soube que o tema voltou');
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...CLARO, acento: CLARO.fundo }) });
    const recusado = await ultimoTema();
    assert.equal(recusado?.estado, 'recusado', `o MOD não soube que o tema foi recusado: ${JSON.stringify(recusado)}`);
    assert.ok(recusado.pares?.length && recusado.pares.every((p) => p.frente && p.fundo && p.razao > 0 && p.piso > 0)
      && recusado.pares.some((p) => p.frente === 'acento' && p.fundo === 'fundo'),
    `a recusa não trouxe os pares: ${JSON.stringify(recusado)}`);
    await desenharCom(comoVeio);

    // 6. A janela que sobe depois: sem instância, o tema chega; depois o MOD
    //    sobe pelo `montarOMod` de verdade, com um executor falso, e recebe o
    //    desfecho guardado.
    const tardio = await page.evaluate(async (valores) => {
      modsCarregados.delete('seele/estilo');
      testTable.snapshot = { ...testTable.snapshot, tema_do_servidor: null };
      desenhar(testTable.snapshot);
      testTable.snapshot = { ...testTable.snapshot, tema_do_servidor: { mod_id: 'seele/estilo', valores } };
      desenhar(testTable.snapshot);
      const recebidos = [];
      const executorDeAntes = window.executorDoMod;
      window.executorDoMod = () => ({
        nome: 'falso',
        async iniciar() {},
        entregar(m) { recebidos.push(JSON.parse(JSON.stringify(m))); },
        pedirEncerramento() {},
        async encerrou() { return true; },
      });
      testTable.codigo_do_mod = 'seele.postar("{}")';
      modsCarregados.set('seele/estilo', { geracao: geracaoDaSessao, admite: () => true, encerrar: async () => {} });
      try {
        await montarOMod({ id: 'seele/estilo', hash: 'h', api: 6 });
      } finally {
        window.executorDoMod = executorDeAntes;
      }
      return recebidos.filter((m) => m.tipo === 'evento' && m.nome === 'tema');
    }, JSON.stringify(CLARO));
    assert.deepEqual(tardio, [{ tipo: 'evento', nome: 'tema', estado: 'aplicado', previa: false }],
      `a janela do MOD que subiu depois do tema não soube dele: ${JSON.stringify(tardio)}`);

    // 7. A prévia.
    const PAPEL = { fundo: '#12100e', painel: '#1b1815', texto: '#f2ece0', apagado: '#a2988a', acento: '#c9a227', borda: '#4a423a' };
    await page.evaluate(async () => {
      window.eventosDoTema = [];
      window.respostasDoMod = [];
      const inst = new InstanciaDeMod('seele/estilo', 'h', geracaoDaSessao, {
        pedirEncerramento() {}, async encerrou() { return true; },
        entregar(m) {
          const copia = JSON.parse(JSON.stringify(m));
          if (copia.tipo === 'evento' && copia.nome === 'tema') eventosDoTema.push(copia);
          if (copia.tipo === 'resposta') respostasDoMod.push(copia);
        },
      });
      inst.estado = ESTADOS_DE_MOD.ativa;
      inst.api = 6;
      modsCarregados.set('seele/estilo', inst);
      let n = 100;
      window.pedirComoOMod = async (m) => {
        const numero = ++n;
        await atenderOMod({ id: 'seele/estilo', hash: 'h', api: 6 }, modsCarregados.get('seele/estilo'), { ...m, n: numero });
        return respostasDoMod.find((r) => r.n === numero) ?? null;
      };
      await pedirComoOMod({ tipo: 'superficie-criar', descricao: { id: 'editor', tipo: 'dialogo', modal: false, titulo: 'Editor de tema' } });
    });
    const selo = () => page.evaluate(() => {
      const el = document.getElementById('selo-da-previa');
      return Boolean(el && !el.hidden && el.getClientRects().length);
    });
    const ultimoEvento = () => page.evaluate(() => eventosDoTema.at(-1) ?? null);
    const pedir = (m) => page.evaluate((m) => pedirComoOMod(m), m);

    const semPrevia = await pedir({ tipo: 'tema', valores: PAPEL });
    assert.equal(semPrevia?.erro, 'sem-previa', `na 6, o tema sem prévia não foi recusado pelo nome: ${JSON.stringify(semPrevia)}`);
    assert.equal((await tokens()).fundo, CLARO.fundo, 'o tema sem prévia mexeu no tema publicado');

    const comPrevia = await pedir({ tipo: 'tema', valores: PAPEL, previa: true, superficie: 'editor' });
    assert.equal(comPrevia?.ok, true, `a prévia foi recusada: ${JSON.stringify(comPrevia)}`);
    assert.equal((await tokens()).fundo, PAPEL.fundo, 'a prévia não pintou a sessão por cima do tema publicado');
    assert.equal(await selo(), true, 'a prévia não mostrou o selo «prévia não publicada»');
    assert.deepEqual(await ultimoEvento(), { tipo: 'evento', nome: 'tema', estado: 'aplicado', previa: true }, 'o MOD não soube que a prévia foi aplicada');

    const semSuperficie = await pedir({ tipo: 'tema', valores: PAPEL, previa: true, superficie: 'nao-existe' });
    assert.equal(semSuperficie?.erro, 'superficie-desconhecida', `a prévia de uma superfície que não existe não foi recusada pelo nome: ${JSON.stringify(semSuperficie)}`);

    const tirada = await pedir({ tipo: 'tema', valores: null, previa: true });
    assert.equal(tirada?.ok, true, `tirar a prévia foi recusado: ${JSON.stringify(tirada)}`);
    assert.equal((await tokens()).fundo, CLARO.fundo, 'tirar a prévia não devolveu o tema publicado');
    assert.equal(await selo(), false, 'o selo ficou depois de tirar a prévia');
    assert.equal(await page.evaluate(() => Boolean(document.querySelector('[data-superficie="editor"]')?.isConnected)), true, 'tirar a prévia fechou a superfície');

    await pedir({ tipo: 'tema', valores: PAPEL, previa: true, superficie: 'editor' });
    await pedir({ tipo: 'superficie-fechar', superficie: 'editor' });
    assert.equal((await tokens()).fundo, CLARO.fundo, 'fechar a superfície não tirou a prévia');
    assert.equal(await selo(), false, 'o selo ficou depois de fechar a superfície da prévia');

    await pedir({ tipo: 'superficie-mostrar', superficie: 'editor' });
    const semContraste = await pedir({ tipo: 'tema', valores: { ...PAPEL, acento: PAPEL.fundo }, previa: true, superficie: 'editor' });
    assert.equal(semContraste?.erro, 'contraste', `a prévia sem contraste não foi recusada pelo nome: ${JSON.stringify(semContraste)}`);
    assert.ok(semContraste.pares?.some((p) => p.frente === 'acento' && p.fundo === 'fundo'), `a recusa da prévia não trouxe os pares: ${JSON.stringify(semContraste)}`);
    const eventoRecusado = await ultimoEvento();
    assert.ok(eventoRecusado?.estado === 'recusado' && eventoRecusado.previa === true && eventoRecusado.pares?.length,
      `o evento da prévia recusada não veio com os pares: ${JSON.stringify(eventoRecusado)}`);
    assert.equal((await tokens()).fundo, CLARO.fundo, 'a prévia recusada pintou a sessão');
    assert.equal(await selo(), false, 'a prévia recusada mostrou o selo');

    // 8. A herança e a citação.
    const rgb = (hex) => `rgb(${[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(', ')})`;
    await page.evaluate(async () => {
      await pedirComoOMod({ tipo: 'superficie-criar', descricao: { id: 'citacao', tipo: 'dialogo', modal: false, titulo: 'Citação' } });
      await pedirComoOMod({ tipo: 'superficie-montar', superficie: 'citacao', arvore: [
        { forma: 'texto', chave: 'citado', dentro: 'no acento do tema', estilo: { cor: { tema: 'acento' }, fundo: { tema: 'painel' } } },
        { forma: 'texto', chave: 'sem-tema', dentro: 'um nome que não é do tema', estilo: { cor: { tema: 'nao-existe' } } },
      ] });
      await pedirComoOMod({ tipo: 'superficie-criar', descricao: { id: 'lateral', tipo: 'folha', titulo: 'Folha' } });
    });
    const cores = () => page.evaluate(() => {
      const no = (chave) => document.querySelector(`[data-superficie="citacao"] [data-chave-do-mod="${chave}"]`);
      const caixa = (seletor) => getComputedStyle(document.querySelector(seletor)).backgroundColor;
      return {
        citado: getComputedStyle(no('citado')).color,
        citadoFundo: getComputedStyle(no('citado')).backgroundColor,
        semTema: no('sem-tema')?.style.color ?? null,
        dialogo: caixa('.dialogo-de-mod[data-superficie="citacao"]'),
        folha: caixa('.folha-de-mod[data-superficie="lateral"]'),
      };
    });
    await desenharCom(comoVeio);
    const comClaro = await cores();
    assert.deepEqual(
      { citado: comClaro.citado, citadoFundo: comClaro.citadoFundo, dialogo: comClaro.dialogo, folha: comClaro.folha },
      { citado: rgb(CLARO.acento), citadoFundo: rgb(CLARO.painel), dialogo: rgb(CLARO.painel), folha: rgb(CLARO.painel) },
      `sob o tema claro, a citação ou a herança não tem a cor do tema: ${JSON.stringify(comClaro)}`,
    );
    assert.equal(comClaro.semTema, '', `um nome que não é do tema pintou o nó: ${JSON.stringify(comClaro)}`);
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify(PAPEL) });
    const comPapel = await cores();
    assert.deepEqual(
      { citado: comPapel.citado, dialogo: comPapel.dialogo, folha: comPapel.folha },
      { citado: rgb(PAPEL.acento), dialogo: rgb(PAPEL.painel), folha: rgb(PAPEL.painel) },
      `trocado o tema, a citação ou a herança não acompanhou: ${JSON.stringify(comPapel)}`,
    );
    await desenharCom(comoVeio);

    // 9. QUEM DESENHA O QUE tem a linha da aparência com o tema do servidor, a
    //    troca reaplica na hora, e o DIAGNÓSTICO o chama pelo nome.
    //
    //    **Um seletor por lugar** (0.19, canvas `Config-mods`): as ações que
    //    eram botões são as opções do seletor que não são a marcada, com o
    //    rótulo da ação em `data-rotulo`; escolher uma é o `change` dele. A
    //    promessa é a mesma: a linha oferece exatamente estas ações, e escolher
    //    vale na hora.
    const aparencia = () => page.evaluate(() => {
      desenharApresentacoes();
      const item = $('lista-apresentacoes').querySelector('li[data-ponto="servidor.aparencia"]');
      const seletor = item?.querySelector('select.mods-seletor');
      return {
        secao: !$('mods-apresentacao').hidden,
        texto: item?.querySelector('.mods-linha-texto')?.textContent ?? null,
        botoes: seletor ? [...seletor.options].filter((o) => o.dataset.atual !== 'sim').map((o) => o.dataset.rotulo) : [],
        // Uma ação oferecida num seletor desligado não se escolhe.
        ligado: seletor ? !seletor.disabled : false,
      };
    });
    const apertar = (rotulo) => page.evaluate((rotulo) => {
      const seletor = $('lista-apresentacoes').querySelector('li[data-ponto="servidor.aparencia"] select.mods-seletor');
      const opcao = [...seletor.options].find((o) => o.dataset.rotulo === rotulo && o.dataset.atual !== 'sim');
      seletor.value = opcao.value;
      seletor.dispatchEvent(new Event('change'));
    }, rotulo);
    // A instância de pé desde a seção 7 guarda os eventos em `eventosDoTema`.
    const diagnostico = () => page.evaluate(() =>
      frasesDeQuemPinta(quemPintaCadaPonto().find((l) => l.ponto === 'servidor.aparencia')));
    await desenharCom(comoVeio);
    let linhaDaAparencia = await aparencia();
    assert.ok(linhaDaAparencia.secao && linhaDaAparencia.texto,
      `QUEM DESENHA O QUE não tem a linha da aparência com o tema do servidor: ${JSON.stringify(linhaDaAparencia)}`);
    assert.match(linhaDaAparencia.texto, /Aparência definida pelo tema deste servidor, do mod seele\/estilo/);
    assert.deepEqual(linhaDaAparencia.botoes, ['Usar visual padrão']);
    assert.ok(linhaDaAparencia.ligado, 'o seletor da aparência está desligado, e a ação não se escolhe');
    const frasesComOTema = await diagnostico();
    assert.ok(frasesComOTema.some((f) => /tema deste servidor, do mod seele\/estilo/.test(f)),
      `o DIAGNÓSTICO não diz que o tema do servidor pinta a aparência: ${JSON.stringify(frasesComOTema)}`);
    assert.ok(!frasesComOTema.some((f) => /API 3/.test(f)),
      `o DIAGNÓSTICO chama o tema do servidor de tema da API 3: ${JSON.stringify(frasesComOTema)}`);
    assert.ok(!frasesComOTema.some((f) => /tema pedido por/.test(f)),
      `o DIAGNÓSTICO conta o tema do servidor de novo como pedido do caminho antigo: ${JSON.stringify(frasesComOTema)}`);
    // A troca pelo botão vale **na hora**, sem outro retrato.
    await apertar('Usar visual padrão');
    assert.deepEqual(await tokens(), {}, '«o SEELE desenha» só tirou o tema do servidor no retrato seguinte');
    assert.equal((await ultimoEvento())?.estado, 'nativo', 'o MOD não soube, na hora, que quem vê escolheu o SEELE');
    linhaDaAparencia = await aparencia();
    assert.match(linhaDaAparencia.texto, /Você escolheu o visual padrão neste aparelho/);
    assert.deepEqual(linhaDaAparencia.botoes, ['Usar tema do servidor']);
    assert.ok(linhaDaAparencia.ligado, 'o seletor da aparência está desligado, e voltar ao tema não se escolhe');
    await apertar('Usar tema do servidor');
    assert.equal((await tokens()).fundo, CLARO.fundo, 'voltar ao tema do servidor só valeu no retrato seguinte');
    assert.equal((await ultimoEvento())?.estado, 'aplicado', 'o MOD não soube, na hora, que o tema voltou');
    // O recusado é dito, e não dado como aplicado.
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...CLARO, acento: CLARO.fundo }) });
    linhaDaAparencia = await aparencia();
    assert.match(linhaDaAparencia.texto, /O tema deste servidor, do mod seele\/estilo foi bloqueado neste aparelho/,
      `um tema recusado aparece como se pintasse: ${linhaDaAparencia.texto}`);
    // Sem tema do servidor, sem a linha.
    await desenharCom(null);
    assert.equal((await aparencia()).texto, null, 'sem tema do servidor, a linha da aparência ficou');
    await desenharCom(comoVeio);

    // 10. O modo escreve o color-scheme da sessão.
    const esquema = () => page.evaluate(() => getComputedStyle($('tela-sessao')).colorScheme);
    assert.equal(await esquema(), 'normal', 'sem modo, a sessão já tinha um color-scheme');
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...CLARO, modo: 'claro' }) });
    assert.equal(await esquema(), 'light', 'o modo claro não escreveu o color-scheme da sessão');
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...PAPEL, modo: 'escuro' }) });
    assert.equal(await esquema(), 'dark', 'o modo escuro não escreveu o color-scheme da sessão');
    await desenharCom(comoVeio);
    assert.equal(await esquema(), 'normal', 'o tema sem modo deixou o color-scheme do anterior');
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...PAPEL, modo: 'claro' }) });
    assert.deepEqual(await tokens(), {}, 'um modo claro sobre o fundo escuro foi aplicado');
    assert.equal(await esquema(), 'normal', 'o modo recusado escreveu o color-scheme');
    await desenharCom(comoVeio);

    // 11. Os tokens por região.
    const ESCURA = { fundo: '#0e0b08', texto: '#eae3cf', apagado: '#9a907f', acento: '#f2a65a', borda: '#3a332b' };
    const pintura = () => page.evaluate(() => {
      const cor = (seletor, propriedade) => {
        const no = document.querySelector(seletor);
        return no ? getComputedStyle(no)[propriedade] : null;
      };
      return {
        pessoas: cor('.painel-pessoas', 'backgroundColor'),
        nomeDaPessoa: cor('.painel-pessoas .pessoa-nome', 'color'),
        canais: cor('.painel-canais', 'backgroundColor'),
        // O primeiro fundo opaco atrás da coluna de canais: na 0.19 as colunas
        // são vidro (`--seele-vidro`) sobre o fundo da sessão, e é por ele que
        // o tema chega a elas.
        atrasDosCanais: (() => {
          for (let n = document.querySelector('.painel-canais'); n; n = n.parentElement) {
            const c = getComputedStyle(n).backgroundColor;
            if (!/rgba\(0, 0, 0, 0\)|transparent|rgba\([^)]*, 0\.\d+\)/.test(c)) return c;
          }
          return null;
        })(),
        fracoDaRegiao: document.querySelector('.painel-pessoas').style.getPropertyValue('--seele-laranja-fraco'),
        sair: cor('#operador-sair', 'color'),
      };
    });
    const semRegiao = await pintura();
    // O mesmo tema sem regiões: é contra ele que «não vazou» se mede.
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify(CLARO) });
    const soOTema = await pintura();
    assert.equal(soOTema.atrasDosCanais, rgb(CLARO.fundo), `o tema não chegou à coluna de canais: ${JSON.stringify(soOTema)}`);
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...CLARO, regioes: { 'pessoas.lista': ESCURA, 'operador.barra': ESCURA } }) });
    const comRegiao = await pintura();
    assert.equal(comRegiao.pessoas, rgb(ESCURA.fundo), `a lista de pessoas não ficou com o fundo da região: ${JSON.stringify(comRegiao)}`);
    assert.equal(comRegiao.nomeDaPessoa, rgb(ESCURA.texto), `o nome na lista não ficou com o texto da região: ${JSON.stringify(comRegiao)}`);
    // **A região não vaza para a coluna de canais.** Até a 0.18 as colunas
    // tinham o painel do tema; na 0.19 são vidro sobre o fundo da sessão, e a
    // coluna de canais tem de ficar exatamente como o tema sem regiões a pinta.
    assert.deepEqual({ canais: comRegiao.canais, atras: comRegiao.atrasDosCanais }, { canais: soOTema.canais, atras: soOTema.atrasDosCanais },
      `a região vazou para a coluna de canais: ${JSON.stringify({ comRegiao, soOTema })}`);
    assert.match(comRegiao.fracoDaRegiao, /^#[0-9a-f]{6}$/i, 'o preenchimento do acento não foi derivado para a região');
    assert.equal(comRegiao.sair, semRegiao.sair, `o SAIR, do núcleo, mudou de cor com a região: ${JSON.stringify(comRegiao)}`);
    // Uma região abaixo do piso recusa o tema inteiro, e o MOD sabe qual.
    await desenharCom({ mod_id: 'seele/estilo', valores: JSON.stringify({ ...CLARO, regioes: { 'pessoas.lista': { fundo: '#0e0b08', texto: '#1a1a1a' } } }) });
    assert.deepEqual(await tokens(), {}, 'um tema com uma região abaixo do piso foi aplicado');
    const daRegiao = await ultimoEvento();
    assert.equal(daRegiao?.estado, 'recusado', `o MOD não soube da recusa pela região: ${JSON.stringify(daRegiao)}`);
    assert.equal(daRegiao.regiao, 'pessoas.lista', `a recusa não disse a região: ${JSON.stringify(daRegiao)}`);
    assert.ok(daRegiao.pares?.some((p) => p.frente === 'texto' && p.fundo === 'fundo'),
      `a recusa da região não trouxe o par: ${JSON.stringify(daRegiao)}`);
    // E a prévia, pelo mesmo caminho: recusada pelo nome, com a região e os
    // pares, na resposta e no evento.
    await desenharCom(comoVeio);
    const previaDaRegiao = await pedir({
      tipo: 'tema', previa: true, superficie: 'editor',
      valores: { ...CLARO, regioes: { 'pessoas.lista': { fundo: '#0e0b08', texto: '#1a1a1a' } } },
    });
    assert.equal(previaDaRegiao?.erro, 'contraste', `a prévia com uma região abaixo do piso não foi recusada pelo nome: ${JSON.stringify(previaDaRegiao)}`);
    assert.equal(previaDaRegiao.regiao, 'pessoas.lista', `a recusa da prévia não disse a região: ${JSON.stringify(previaDaRegiao)}`);
    assert.ok(previaDaRegiao.pares?.length, `a recusa da prévia não trouxe os pares da região: ${JSON.stringify(previaDaRegiao)}`);
    const eventoDaPrevia = await ultimoEvento();
    assert.ok(eventoDaPrevia?.previa === true && eventoDaPrevia.regiao === 'pessoas.lista',
      `o evento da prévia recusada não disse a região: ${JSON.stringify(eventoDaPrevia)}`);
    // **Os contêineres que a casca declara valem no documento todo** (pedido
    // da F8, 10/10): no celular, o `operador.barra` mora em AJUSTES
    // (`#tela-server`), fora de `#tela-sessao`. Aqui, um nó do desktop fora da
    // sessão faz o papel dele.
    const naCasca = await page.evaluate((cores) => {
      globalThis.CELULAR = {
        regioes: new Set(REGIOES_E_CAMADAS_DA_API),
        conteineresDasRegioes: { 'operador.barra': ['#tela-server .server-coluna'] },
      };
      try {
        aplicarOTemaDoServidor({ mod_id: 'seele/estilo', valores: JSON.stringify({ regioes: { 'operador.barra': cores } }) });
        return {
          fora: document.querySelector('#tela-server .server-coluna').style.getPropertyValue('--seele-negro-painel'),
          padrao: document.querySelector('.operador').style.getPropertyValue('--seele-negro-painel'),
        };
      } finally {
        delete globalThis.CELULAR;
        aplicarOTemaDoServidor(null);
      }
    }, ESCURA);
    assert.equal(naCasca.fora, ESCURA.fundo, `o contêiner que a casca declarou, fora da sessão, não recebeu a região: ${JSON.stringify(naCasca)}`);
    assert.equal(naCasca.padrao, '', `com o contêiner da casca, a região também pintou o do desktop: ${JSON.stringify(naCasca)}`);
    assert.equal(await page.evaluate(() => document.querySelector('#tela-server .server-coluna').style.getPropertyValue('--seele-negro-painel')), '',
      'o tema saiu, e o contêiner da casca ficou com a região');
    // O tema sem regiões as tira do contêiner.
    await desenharCom(comoVeio);
    const depois = await pintura();
    // De volta ao que o tema sem regiões pinta (o vidro sobre o fundo dele, na
    // 0.19), e não à região: o fundo, o texto e o que há atrás.
    assert.deepEqual({ pessoas: depois.pessoas, nome: depois.nomeDaPessoa, atras: depois.atrasDosCanais },
      { pessoas: soOTema.pessoas, nome: soOTema.nomeDaPessoa, atras: soOTema.atrasDosCanais },
      `sem regiões, a lista de pessoas ficou com a cor da região: ${JSON.stringify({ depois, soOTema })}`);
    assert.notEqual(depois.pessoas, rgb(ESCURA.fundo), `sem regiões, a lista de pessoas ficou com o fundo da região: ${JSON.stringify(depois)}`);
    assert.equal(depois.fracoDaRegiao, '', 'sem regiões, o preenchimento da região ficou no contêiner');

    // 4. Sair da sessão o tira.
    await desenharCom(comoVeio);
    assert.equal((await tokens()).fundo, CLARO.fundo, 'o tema não voltou depois da recusa');
    await page.evaluate(() => encerrarOAmbienteDosMods());
    assert.deepEqual(await tokens(), {}, 'o tema do servidor ficou depois de sair da sessão');
    // E a sessão seguinte, com o mesmo tema, o tem de novo: o «em vigor» saiu
    // junto, e não é confundido com o que já estava aplicado.
    await desenharCom(comoVeio);
    assert.equal((await tokens()).fundo, CLARO.fundo, 'a sessão seguinte, com o mesmo tema, ficou sem ele');

    assert.deepEqual(errors, []);
    console.log('tema do servidor: chega pelo retrato e é aplicado, o None o tira, o recusado não fica e vai ao seele.log, e sai com a sessão; «o SEELE desenha» o tira desta máquina, e o MOD sabe de cada desfecho; e a prévia vale só nesta máquina, com o selo, e sai com a superfície; e a folha, o diálogo e a citação seguem o tema; e QUEM DESENHA O QUE tem a linha da aparência, que troca na hora; e o modo escreve o color-scheme; e cada região pinta o contêiner dela, com os pares conferidos por região.');
  } finally {
    await browser.close();
    await new Promise(ok => server.close(ok));
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
