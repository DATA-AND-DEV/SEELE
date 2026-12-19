// **A moldura do Ramal na página larga, e só nela** (2.0.7, visual novo na web).
//
// A moldura (`ramal.js` e `ramal.css`) vale no app do computador e, desde a
// 2.0.7, também na página do navegador num computador (a casca larga). O
// navegador estreito (a casca do celular) continua com a tela de antes.
//
// # O que é simulado, e o que é o produto
//
// SIMULADO: a sessão (o `retrato()` de `telas.cjs`, desenhado à mão como em
// `pos-release-ui.cjs`) e, no caso do app, um `window.__TAURI__` com respostas
// combinadas. Nenhuma rede, nenhum Rust.
// REAL: o `index.html`, todo o CSS e todo o JS de `ui/`, com a `ponte-web.js`
// no lugar do Tauri nos casos da página.
//
// # O que ela prova, no Chromium e no WebKit
//
// 1. **Página larga** (1440×900, 1280×720, 1024×768, 900×700, com ponteiro): a casca é
//    `larga` e a entrada e a sessão têm `data-moldura="ramal"`, com a coluna.
//    O Início é o da página: sem «Neste computador» e sem o terminal, com a
//    frase do app e o link para baixar, o rótulo da larga no campo («O link
//    que alguém te mandou»), a conversa por link no Início (e não na janela
//    Amigos), nada encavalado e nada passando da janela. Os ajustes que só
//    a página tem («Como esta página abre», «Disponível só no app») ficam em
//    Ajustes › Este aparelho. Na gestão de MODs, a página não oferece
//    instalar de uma pasta, e a lista vazia não fala «deste computador». A
//    ligação por link fica dentro da moldura: a coluna à esquerda, a barra
//    da chamada embaixo, sem a faixa de voz.
// 2. **Celular** (390×844 e 360×800, com toque), e a escolha guardada
//    `seele.casca = "celular"` num computador de 1440: nenhuma marca da
//    moldura, nenhuma divisória, e a entrada e a sessão desenham **o mesmo
//    DOM e as mesmas caixas** que a página servida sem `ramal.js` e sem
//    `ramal.css`. Uma regra da moldura que vazasse para o celular, ou uma
//    guarda que deixasse a moldura entrar nele, muda essa impressão.
// 3. **O tema na página larga** (1280×720): escolher Claro em Ajustes ›
//    Aparência não dá o aviso de «não foi possível guardar», a página fica
//    clara, e continua clara depois de recarregar (a ponte guarda a escolha na
//    origem, `seele.tema-da-janela`).
// 4. **App do computador** (o `__TAURI__` simulado): a moldura como sempre, e
//    o que só a página troca não vale lá (o Início, a conversa por link na
//    janela Amigos, a gestão de MODs, o tema, que vai ao Tauri, e a ligação
//    por link, que segue sem a coluna e com a faixa de voz).
//
// Rodar:  node apps/seele-app/bancada/moldura-so-na-larga.cjs
//
// Sai com 1 no primeiro caso que falhar, dizendo qual.

const assert = require("node:assert/strict");
const { servir, respostas, retrato, isolarEncontro } = require("./telas.cjs");
const motores = require("./playwright.cjs");

// 900 é a menor largura que ainda abre a casca larga (`cascaDaCarga`).
const LARGAS = [[1440, 900], [1280, 720], [1024, 768], [900, 700]];
const ESTREITAS = [[390, 844], [360, 800]];
const RESPOSTAS = () => respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] });

/** A página sem a moldura: a referência do que o celular desenha. */
const SEM_A_MOLDURA = {
  "index.html": [
    ['<script src="ramal.js"></script>\n', ""],
    ['<link rel="stylesheet" href="ramal.css">\n', ""],
  ],
};

async function ouvir(servidor) {
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  return `http://127.0.0.1:${servidor.address().port}`;
}

/** A tela que a página desenha, elemento por elemento: tag, id, classes, `hidden` e caixa. */
function impressao() {
  const linhas = [];
  for (const no of document.body.querySelectorAll("*")) {
    if (no.closest("script, template, style")) continue;
    const caixa = no.getBoundingClientRect();
    const visto = caixa.width > 0 && caixa.height > 0 && getComputedStyle(no).visibility !== "hidden";
    linhas.push([
      no.tagName.toLowerCase(),
      no.id ? "#" + no.id : "",
      no.classList.length ? "." + [...no.classList].sort().join(".") : "",
      no.hidden ? "[hidden]" : "",
      visto ? ` ${Math.round(caixa.left)},${Math.round(caixa.top)} ${Math.round(caixa.width)}x${Math.round(caixa.height)}` : "",
    ].join(""));
  }
  return linhas;
}

/** A impressão depois que a tela para de mexer: duas leituras iguais seguidas. */
async function impressaoParada(pagina) {
  let anterior = await pagina.evaluate(impressao);
  for (let i = 0; i < 40; i += 1) {
    await pagina.waitForTimeout(250);
    const agora = await pagina.evaluate(impressao);
    if (agora.join("\n") === anterior.join("\n")) return agora;
    anterior = agora;
  }
  throw new Error("a tela não parou de mexer em 10 s");
}

/** A página aberta, sem o `__TAURI__` (a ponte no lugar dele), já com a casca escolhida. */
async function abrirAPagina(navegador, origem, { largura, altura, toque, casca, comAPonte = false }) {
  const contexto = await navegador.newContext({
    viewport: { width: largura, height: altura },
    hasTouch: toque,
    isMobile: toque && navegador.browserType().name() === "chromium",
    deviceScaleFactor: 1,
    reducedMotion: "reduce",
  });
  const erros = [];
  await isolarEncontro(contexto, origem, erros);
  const pagina = await contexto.newPage();
  pagina.on("pageerror", (erro) => erros.push(erro.message));
  if (casca) await pagina.addInitScript((c) => localStorage.setItem("seele.casca", c), casca);
  await pagina.goto(origem);
  await pagina.waitForFunction(() => typeof desenhar === "function" && document.documentElement.dataset.casca);
  // `comAPonte`: quem responde é a `ponte-web.js`, sem a tabela combinada.
  if (!comAPonte) await pagina.evaluate(async (tabela) => {
    await globalThis.identidadePrometida?.catch(() => null);
    window.testTable = tabela;
    window.invoke = async (comando) => testTable[comando] ?? null;
    // A entrada e a trilha das sessões podem ter se desenhado antes da tabela,
    // com a ponte: de novo, agora com as respostas combinadas, para as duas
    // páginas partirem do mesmo. A tabela não entra antes da carga porque o
    // `invoke` é uma função global de `base.js`, que a carga redeclara. A
    // releitura das sessões é a mais nova, e a trilha descarta uma resposta
    // da ponte que chegue depois dela (`leiturasDasSessoes`).
    await desenharPerfilDaEntrada();
    await recarregarSessoes();
  }, RESPOSTAS());
  await pagina.waitForTimeout(400);
  return { contexto, pagina, erros };
}

/** A sessão desenhada à mão, como em `pos-release-ui.cjs`. */
async function abrirASessao(pagina) {
  await pagina.evaluate((r) => {
    testTable.snapshot = r;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
  }, retrato());
  await pagina.waitForTimeout(400);
}

/** O Início da moldura: o que ele oferece e se as peças cabem. */
function oInicio() {
  const boot = document.getElementById("tela-boot");
  const visto = (no) => !!no && !no.closest("[hidden]") && getComputedStyle(no).display !== "none" && no.getBoundingClientRect().height > 0;
  const caixa = (no) => no.getBoundingClientRect();
  // As peças de cima para baixo: cada uma começa depois do fim da anterior,
  // e nenhuma encolhe abaixo do próprio conteúdo (o texto vazaria por cima
  // da seguinte).
  const pecas = [".boas-vindas", ".boot-esq > .boot-painel-cabeca", "#boot-servidores", ".inicio-conectar", ".inicio-hospedar"]
    .map((s) => boot.querySelector(s)).filter((no) => !!no && !no.closest("[hidden]") && getComputedStyle(no).display !== "none");
  const encavalados = pecas.filter((no) => no.scrollHeight > no.clientHeight + 1).map((no) => `${no.className} encolheu`);
  for (let i = 1; i < pecas.length; i += 1) {
    if (caixa(pecas[i]).top < caixa(pecas[i - 1]).bottom - 1) encavalados.push([pecas[i - 1].className, pecas[i].className]);
  }
  const passam = [...boot.querySelectorAll(".inicio-conectar *, .inicio-hospedar *")].filter(visto)
    .filter((no) => caixa(no).right > innerWidth + 1).map((no) => no.id || no.className || no.tagName);
  const entrar = document.getElementById("botao-conectar");
  const campo = boot.querySelector(".inicio-conectar .campo input");
  if (visto(entrar) && visto(campo) && caixa(campo).right > caixa(entrar).left + 1) passam.push("o campo passa por baixo do Entrar");
  const link = boot.querySelector(".larga-hospedar a");
  return {
    texto: boot.innerText,
    nesteComputador: FRASES_DO_RAMAL.entrada.nesteComputador,
    terminal: visto(boot.querySelector(".boot-terminal")) || visto(boot.querySelector(".ramal-terminal")),
    apoio: visto(boot.querySelector(".boot-hospedar-frase")),
    frase: visto(boot.querySelector(".larga-hospedar")),
    link: visto(link) ? link.getAttribute("href") : null,
    rotulo: boot.querySelector(".inicio-conectar .ramal-entrada-nome")?.textContent ?? "",
    conversaNoInicio: !!document.querySelector("#tela-boot .inicio-conectar #boot-conversa-pessoal"),
    encavalados, passam,
  };
}

/** A gestão de MODs: o botão de instalar de uma pasta e a frase da lista vazia, redesenhada. */
async function osMods(pagina) {
  return pagina.evaluate(async () => {
    const lista = document.getElementById("lista-mods");
    const vazio = document.createElement("li");
    vazio.className = "server-dispositivos-vazio";
    vazio.textContent = FRASES_DO_CELULAR.ferramentas.vazioOriginal;
    lista.replaceChildren(vazio);
    await new Promise((pronto) => setTimeout(pronto, 50));
    return {
      instalarDePasta: getComputedStyle(document.getElementById("mods-instalar")).display !== "none",
      vazio: lista.querySelector(".server-dispositivos-vazio")?.textContent ?? null,
      original: FRASES_DO_CELULAR.ferramentas.vazioOriginal,
    };
  });
}

/** A vista da ligação por link, só pelo CSS: a página põe a coluna do Ramal
 *  e a barra embaixo; o app esconde a coluna e mantém a faixa de voz. */
async function aLigacao(pagina) {
  return pagina.evaluate(() => {
    const tela = document.getElementById("tela-sessao");
    const antes = tela.dataset.vista;
    tela.dataset.vista = "ligacao";
    const exibe = (s) => getComputedStyle(document.querySelector(`#tela-sessao ${s}`)).display;
    const medida = { coluna: exibe(".ramal-coluna"), voz: exibe(".paineis > .ramal-voz"), canais: exibe(".paineis > .painel-canais") };
    if (antes === undefined) delete tela.dataset.vista; else tela.dataset.vista = antes;
    return medida;
  });
}

const marcas = () => ({
  casca: document.documentElement.dataset.casca ?? null,
  boot: document.getElementById("tela-boot").dataset.moldura ?? null,
  sessao: document.getElementById("tela-sessao").dataset.moldura ?? null,
  coluna: document.querySelectorAll(".ramal-coluna").length,
  divisorias: document.querySelectorAll(".ramal-divisoria").length,
});

async function aLarga(navegador, origem, motor) {
  for (const [largura, altura] of LARGAS) {
    const caso = `${motor} ${largura}×${altura}`;
    const { contexto, pagina, erros } = await abrirAPagina(navegador, origem, { largura, altura, toque: false });
    try {
      const naEntrada = await pagina.evaluate(marcas);
      assert.equal(naEntrada.casca, "larga", `${caso}: a casca do computador não é a larga: ${JSON.stringify(naEntrada)}`);
      assert.equal(naEntrada.boot, "ramal", `${caso}: a entrada da página larga está sem a moldura: ${JSON.stringify(naEntrada)}`);
      assert.equal(naEntrada.sessao, "ramal", `${caso}: a sessão da página larga está sem a moldura: ${JSON.stringify(naEntrada)}`);
      assert.equal(naEntrada.coluna, 1, `${caso}: a página larga não montou a coluna do Ramal: ${JSON.stringify(naEntrada)}`);
      const inicio = await pagina.evaluate(oInicio);
      assert.ok(!inicio.texto.includes(inicio.nesteComputador), `${caso}: o Início da página oferece «${inicio.nesteComputador}»`);
      assert.deepEqual([inicio.terminal, inicio.apoio], [false, false], `${caso}: o Início da página mostra o terminal ou a frase de hospedar aqui: ${JSON.stringify(inicio)}`);
      assert.ok(inicio.frase && inicio.link === "https://get.seele.sh/#baixar", `${caso}: o Início da página não tem a frase do app com o link: ${JSON.stringify(inicio)}`);
      assert.ok(inicio.rotulo.includes("link"), `${caso}: o campo do Início não diz que se entra pelo link: «${inicio.rotulo}»`);
      assert.equal(inicio.conversaNoInicio, true, `${caso}: a conversa por link não está no Início da página`);
      assert.deepEqual(inicio.encavalados, [], `${caso}: peças do Início encavaladas: ${JSON.stringify(inicio.encavalados)}`);
      assert.deepEqual(inicio.passam, [], `${caso}: peças do Início passam da janela: ${JSON.stringify(inicio.passam)}`);
      // Os ajustes que só a página tem moram em Ajustes › Este aparelho.
      const ajustes = await pagina.evaluate(() => ["larga-secao-casca", "larga-secao-fora"].map((id) =>
        document.getElementById(id)?.closest("ul") === document.getElementById("secao-audio").closest("ul")));
      assert.deepEqual(ajustes, [true, true], `${caso}: «Como esta página abre» e «Disponível só no app» não estão em Este aparelho`);
      await abrirASessao(pagina);
      const naSessao = await pagina.evaluate(() => {
        const coluna = document.querySelector("#tela-sessao .ramal-coluna")?.getBoundingClientRect();
        return { coluna: coluna ? Math.round(coluna.width) : 0, rolaDeLado: document.documentElement.scrollWidth > innerWidth + 1 };
      });
      assert.ok(naSessao.coluna > 0, `${caso}: a coluna do Ramal não aparece na sessão da página: ${JSON.stringify(naSessao)}`);
      assert.ok(!naSessao.rolaDeLado, `${caso}: a sessão da página larga rola na horizontal`);
      // A ligação por link na página: a vista de hoje dentro da moldura.
      const ligacao = await aLigacao(pagina);
      assert.deepEqual(ligacao, { coluna: "flex", voz: "none", canais: "contents" },
        `${caso}: a ligação por link da página não está na moldura com a barra embaixo: ${JSON.stringify(ligacao)}`);
      const mods = await osMods(pagina);
      assert.equal(mods.instalarDePasta, false, `${caso}: a página oferece instalar um MOD de uma pasta`);
      assert.notEqual(mods.vazio, mods.original, `${caso}: a lista vazia de MODs da página fala deste computador`);
      assert.deepEqual(erros, [], `${caso}: a página estourou: ${erros.join(" | ")}`);
      console.log(`✓ ${caso}: a página larga tem a moldura na entrada e na sessão`);
    } finally {
      await contexto.close();
    }
  }
}

/** Ajustes › Aparência, e a escolha do tema pelo rádio da moldura. */
async function escolherOTema(pagina, tema) {
  await pagina.locator("#botao-server").click();
  await pagina.locator("#secao-aparencia").click();
  await pagina.evaluate((t) => document.querySelector(`input[name="ramal-aparencia"][value="${t}"]`).click(), tema);
  await pagina.waitForTimeout(300);
  return pagina.evaluate(() => ({
    tema: document.documentElement.dataset.tema ?? null,
    aviso: document.querySelector(".ramal-temas-aviso")?.textContent ?? null,
    guardado: localStorage.getItem("seele.tema-da-janela"),
  }));
}

async function oTemaNaLarga(navegador, origem, motor) {
  const caso = `${motor} tema na página 1280×720`;
  const { contexto, pagina, erros } = await abrirAPagina(navegador, origem, { largura: 1280, altura: 720, toque: false, comAPonte: true });
  try {
    const escolhido = await escolherOTema(pagina, "claro");
    assert.deepEqual(escolhido, { tema: "claro", aviso: "", guardado: "claro" },
      `${caso}: escolher Claro não ficou guardado, ou deu aviso: ${JSON.stringify(escolhido)}`);
    await pagina.reload();
    await pagina.waitForFunction(() => typeof desenhar === "function");
    await pagina.waitForTimeout(400);
    const depois = await pagina.evaluate(() => ({
      tema: document.documentElement.dataset.tema ?? null,
      marcado: document.querySelector('input[name="ramal-aparencia"]:checked')?.value ?? null,
    }));
    assert.deepEqual(depois, { tema: "claro", marcado: "claro" }, `${caso}: o Claro não voltou depois de recarregar: ${JSON.stringify(depois)}`);
    assert.deepEqual(erros, [], `${caso}: a página estourou: ${erros.join(" | ")}`);
    console.log(`✓ ${caso}: Claro guardado na origem, sem aviso, e de volta depois de recarregar`);
  } finally {
    await contexto.close();
  }
}

async function oCelular(navegador, origem, referencia, motor) {
  const casos = [
    ...ESTREITAS.map(([largura, altura]) => ({ largura, altura, toque: true, nome: `${largura}×${altura} com toque` })),
    { largura: 1440, altura: 900, toque: false, casca: "celular", nome: "1440×900 com a escolha «celular» guardada" },
  ];
  for (const opcoes of casos) {
    const caso = `${motor} ${opcoes.nome}`;
    const medir = async (alvo) => {
      const { contexto, pagina, erros } = await abrirAPagina(navegador, alvo, opcoes);
      try {
        const entrada = { tela: await impressaoParada(pagina), marcas: await pagina.evaluate(marcas) };
        await abrirASessao(pagina);
        const sessao = { tela: await impressaoParada(pagina), marcas: await pagina.evaluate(marcas) };
        return { entrada, sessao, erros };
      } finally {
        await contexto.close();
      }
    };
    const agora = await medir(origem);
    const antes = await medir(referencia);
    for (const tela of ["entrada", "sessao"]) {
      const m = agora[tela].marcas;
      assert.equal(m.casca, "celular", `${caso}: a casca não é a do celular: ${JSON.stringify(m)}`);
      assert.equal(m.boot, null, `${caso}: a ${tela} do celular ganhou a moldura: ${JSON.stringify(m)}`);
      assert.equal(m.sessao, null, `${caso}: a ${tela} do celular ganhou a moldura: ${JSON.stringify(m)}`);
      assert.equal(m.coluna + m.divisorias, 0, `${caso}: a ${tela} do celular montou peças do Ramal: ${JSON.stringify(m)}`);
      const diferentes = agora[tela].tela.flatMap((linha, i) => linha === antes[tela].tela[i] ? [] : [`${linha} ≠ ${antes[tela].tela[i]}`]);
      assert.equal(agora[tela].tela.length, antes[tela].tela.length,
        `${caso}: a ${tela} do celular tem ${agora[tela].tela.length} elementos, e sem a moldura são ${antes[tela].tela.length}`);
      assert.deepEqual(diferentes, [], `${caso}: a ${tela} do celular mudou com a moldura carregada (${diferentes.length} elementos): ${diferentes.slice(0, 6).join(" | ")}`);
    }
    assert.deepEqual(agora.erros, [], `${caso}: a página estourou: ${agora.erros.join(" | ")}`);
    console.log(`✓ ${caso}: sem a moldura, e a mesma tela da página sem ramal.js e ramal.css (${agora.sessao.tela.length} elementos)`);
  }
}

/** O app pediu ao Tauri a leitura (`null`) e a gravação do Claro. */
const testTable_chamado = (pedidos) => pedidos.includes(null) && pedidos.includes("claro");

async function oApp(navegador, origem, motor) {
  const caso = `${motor} app 1280×800`;
  const contexto = await navegador.newContext({ viewport: { width: 1280, height: 800 }, reducedMotion: "reduce" });
  const erros = [];
  await isolarEncontro(contexto, origem, erros);
  const pagina = await contexto.newPage();
  pagina.on("pageerror", (erro) => erros.push(erro.message));
  await pagina.addInitScript((tabela) => {
    window.testTable = tabela;
    window.__TAURI__ = {
      core: {
        invoke: async (comando, argumentos) => {
          if (comando === "tema_da_janela") (window.__temasPedidos ??= []).push(argumentos?.tema ?? null);
          return testTable[comando] ?? null;
        },
      },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, RESPOSTAS());
  try {
    await pagina.goto(origem);
    await pagina.waitForFunction(() => typeof desenhar === "function");
    await pagina.waitForTimeout(400);
    const naEntrada = await pagina.evaluate(marcas);
    assert.equal(naEntrada.casca, null, `${caso}: o app ganhou uma casca do navegador: ${JSON.stringify(naEntrada)}`);
    assert.equal(naEntrada.boot, "ramal", `${caso}: a entrada do app perdeu a moldura`);
    assert.equal(naEntrada.sessao, "ramal", `${caso}: a sessão do app perdeu a moldura`);
    // O Início do app é o de antes: hospedar neste computador, o terminal, o
    // convite no campo e a conversa por link (que no app fica escondida) na
    // janela Amigos.
    const inicio = await pagina.evaluate(oInicio);
    assert.ok(inicio.texto.includes(inicio.nesteComputador), `${caso}: o Início do app perdeu «${inicio.nesteComputador}»`);
    assert.equal(inicio.terminal, true, `${caso}: o Início do app perdeu o terminal`);
    assert.equal(inicio.rotulo, await pagina.evaluate(() => FRASES_DO_RAMAL.entrada.porConvite), `${caso}: o campo do Início do app mudou de rótulo`);
    assert.equal(await pagina.evaluate(() => !!document.querySelector("#ramal-agenda #boot-conversa-pessoal")), true,
      `${caso}: a conversa por link saiu da janela Amigos do app`);
    // A gestão de MODs do app é a de sempre: instalar de uma pasta, e a lista
    // vazia falando deste computador.
    const mods = await osMods(pagina);
    assert.deepEqual([mods.instalarDePasta, mods.vazio], [true, mods.original], `${caso}: a gestão de MODs do app mudou: ${JSON.stringify(mods)}`);
    // No app o tema vai ao Tauri (a barra de título e um arquivo), e não à origem.
    const tema = await escolherOTema(pagina, "claro");
    assert.equal(tema.guardado, null, `${caso}: o app guardou o tema na origem, como a página: ${JSON.stringify(tema)}`);
    assert.ok(testTable_chamado(await pagina.evaluate(() => window.__temasPedidos ?? [])),
      `${caso}: o app não pediu o tema ao Tauri`);
    await pagina.keyboard.press("Escape");
    await abrirASessao(pagina);
    // A ligação por link do app é a do Ramal: sem a coluna, com a faixa de voz.
    const ligacao = await aLigacao(pagina);
    assert.deepEqual(ligacao, { coluna: "none", voz: "block", canais: "flex" },
      `${caso}: a ligação por link do app mudou: ${JSON.stringify(ligacao)}`);
    assert.deepEqual(erros, [], `${caso}: o app estourou: ${erros.join(" | ")}`);
    console.log(`✓ ${caso}: a moldura de sempre`);
  } finally {
    await contexto.close();
  }
}

(async () => {
  const comMoldura = servir();
  const semMoldura = servir({ trocas: SEM_A_MOLDURA });
  const origem = await ouvir(comMoldura);
  const referencia = await ouvir(semMoldura);
  try {
    for (const motor of ["chromium", "webkit"]) {
      const navegador = await motores[motor]().launch({ headless: true });
      try {
        await aLarga(navegador, origem, motor);
        await oTemaNaLarga(navegador, origem, motor);
        await oCelular(navegador, origem, referencia, motor);
        await oApp(navegador, origem, motor);
      } finally {
        await navegador.close();
      }
    }
    console.log("moldura-so-na-larga: passou");
  } finally {
    comMoldura.close();
    semMoldura.close();
  }
})().catch((erro) => {
  console.error("moldura-so-na-larga: FALHOU");
  console.error(erro);
  process.exitCode = 1;
});
