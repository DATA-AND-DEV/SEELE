// **O campo do link não desce quando a boas-vindas entra** (o ajuste do desenho,
// 21/12).
//
// A boas-vindas só entra quando a lista de servidores responde que não há
// nenhum (`boas-vindas.css`), e a entrada já estava à vista sem ela: na
// primeira abertura, o campo do link descia uns 100 px. Agora a entrada
// espera a primeira lista desenhada junto com o tema (`entrada-pronta.js`),
// com o mesmo limite de 1 s. A bancada atrasa a resposta do `conhecidos` e
// confere, em cada quadro com a entrada à vista (`requestAnimationFrame`),
// o topo do campo do link:
//
// - lista vazia dentro do limite: a boas-vindas já está no primeiro quadro, e
//   o campo não se mexe;
// - lista com um servidor, ou que falha, dentro do limite: o campo não se mexe;
// - lista vazia depois do limite (1280, 720 e 480 px; 480 é a janela mínima
//   do app, 720, com a página ampliada a 150%): a entrada aparece sem esperar
//   mais, a boas-vindas não entra por cima, o título «Meus servidores» vira
//   «Nenhum servidor ainda» na mesma linha e a nota separada sai, e as ações
//   (COMEÇAR, JÁ TENHO AS 24 PALAVRAS) aparecem juntas à esquerda, 12 px
//   abaixo do campo, 8 px entre elas; e o campo não se mexe;
// - o mesmo com o título forçado a quebrar: fica «Meus servidores», e a nota
//   só para o leitor de tela;
// - lista com um servidor depois do limite: a entrada aparece sem esperar mais
//   (sem espaço reservado; o cartão entra e o campo desce, como decidido);
// - a página (a ponte do navegador): a boas-vindas já no primeiro quadro;
// - o celular não espera a lista: a entrada aparece antes dela.
//
// Rodar:  PLAYWRIGHT=… node apps/seele-app/bancada/boas-vindas-sem-pulo.cjs [--webkit]

const path = require("node:path");
const assert = require("node:assert/strict");
const { servir, respostas } = require(path.join(__dirname, "telas.cjs"));
const pw = require("./playwright.cjs");
const webkit = process.argv.includes("--webkit");
const motor = webkit ? pw.webkit() : pw.chromium();
const nomeDoMotor = webkit ? "webkit" : "chromium";
const DENTRO = 400;
const DEPOIS = 1500;
const UM_SERVIDOR = [{ alvo: "lia.exemplo.br:8383", nome: "Oficina da Lia", apelido: "alex", visto_em: 1766300000 }];

const TABELA = respostas({
  snapshot: null, microfones: [], saidas: [], amigos: [], servidores: [], apelido_local: null,
  pacotes_no_cache: [], aceites_de_mods: [], previas_consentidas: [],
});

/** Em cada quadro: a entrada à vista, o topo do campo, a boas-vindas e as ações. */
function sondarOsQuadros() {
  const t0 = performance.now();
  window.__quadros = [];
  // Quando a marca de composta sai, e quando o DOMContentLoaded: sem espera,
  // a marca sai no último script, antes do DOMContentLoaded.
  window.__tempos = { marca: null, pronto: null };
  document.addEventListener("DOMContentLoaded", () => { window.__tempos.pronto = Math.round(performance.now() - t0); }, { once: true });
  new MutationObserver((_, o) => {
    if (!document.getElementById("tela-boot")?.hasAttribute("data-composta")) return;
    window.__tempos.marca = Math.round(performance.now() - t0);
    o.disconnect();
  }).observe(document, { subtree: true, attributes: true, attributeFilter: ["data-composta"] });
  // A posição no layout (`offsetTop`), e não a da tela: a coluna chega com a
  // animação `entrada-chega` (uns 6 px de deslize que somem), que é de
  // propósito e não é o campo descendo. O deslize não empurra nada.
  const caixa = (no) => {
    if (!no || !no.getClientRects().length) return null;
    let topo = 0;
    for (let n = no; n; n = n.offsetParent) topo += n.offsetTop;
    return { top: topo, bottom: topo + no.offsetHeight };
  };
  const olhar = () => {
    const boot = document.getElementById("tela-boot");
    const campo = caixa(boot?.querySelector(".inicio-conectar .campo input") ?? null);
    const heroi = boot?.querySelector(".boas-vindas");
    const acoes = caixa(document.getElementById("boas-vindas-acoes"));
    const nota = document.getElementById("boot-servidores-vazio");
    const titulo = boot?.querySelector(".boot-esq > .boot-painel-cabeca .boot-painel-titulo");
    const [comecar, palavras] = document.querySelectorAll("#boas-vindas-acoes > button");
    const tela = (no) => (no && no.getClientRects().length ? no.getBoundingClientRect() : null);
    const secao = tela(boot?.querySelector(".inicio-conectar") ?? null);
    window.__quadros.push({
      ms: Math.round(performance.now() - t0),
      vista: Boolean(boot && getComputedStyle(boot).visibility !== "hidden"),
      campo: campo ? Math.round(campo.top) : null,
      campoFim: campo ? Math.round(campo.bottom) : null,
      heroi: Boolean(heroi && getComputedStyle(heroi).display !== "none"),
      acoes: acoes ? Math.round(acoes.top) : null,
      // A nota à vista (no layout), só para o leitor (um pixel recortado), ou fora.
      nota: !nota || nota.hidden || !nota.getClientRects().length ? "fora" : nota.getBoundingClientRect().width <= 1 ? "leitor" : "vista",
      titulo: titulo?.textContent ?? null,
      mantido: boot?.dataset.tituloDaLista ?? null,
      acoesEsquerda: secao && tela(comecar) ? Math.round(tela(comecar).left - secao.left) : null,
      // Da última fileira das ações ao título da lista, quando ele vem depois (janela estreita).
      acoesAteOTitulo: titulo && tela(document.getElementById("boas-vindas-acoes")) && tela(titulo).top > tela(document.getElementById("boas-vindas-acoes")).bottom ? Math.round(tela(titulo).top - tela(document.getElementById("boas-vindas-acoes")).bottom) : null,
      acoesEntre: tela(comecar) && tela(palavras) && Math.round(tela(palavras).top) === Math.round(tela(comecar).top) ? Math.round(tela(palavras).left - tela(comecar).right) : null,
      cartoes: document.querySelectorAll("#boot-servidores-lista > li").length,
      acoesNoCampo: Boolean(document.querySelector(".inicio-conectar > #boas-vindas-acoes")),
      tarde: boot?.dataset.boasVindas === "tarde",
    });
    if (performance.now() - t0 < 2800) requestAnimationFrame(olhar);
  };
  requestAnimationFrame(olhar);
}

// Tudo pelo argumento: a função vai à página como texto, sem o que a cerca.
function preparo({ casca, tabela, atraso, lista, estreitarOTitulo }) {
  {
    window.__listaChegou = null;
    if (estreitarOTitulo) {
      // Pelo CSSOM, e não por um `<style>`: o CSP da página recusa estilo embutido.
      // «Meus servidores» tem uns 177 px a 24 px, e «Nenhum servidor ainda», uns
      // 246: 210 px cabe o primeiro numa linha e quebra o segundo.
      document.addEventListener("DOMContentLoaded", () => {
        document.querySelector(".boot-esq > .boot-painel-cabeca .boot-painel-titulo")?.style.setProperty("max-width", "210px", "important");
      }, { once: true });
    }
    if (casca !== "pagina") {
      window.__TAURI__ = {
        core: { invoke: async (cmd) => {
          if (cmd === "tema_da_janela") return new Promise((r) => setTimeout(() => r("escuro"), 300));
          if (cmd === "conhecidos") {
            return new Promise((r, n) => setTimeout(() => {
              window.__listaChegou = Math.round(performance.now());
              if (lista === "falha") n("falha de propósito");
              else r(lista);
            }, atraso));
          }
          return Object.hasOwn(tabela, cmd) ? tabela[cmd] : null;
        } },
        app: { getVersion: async () => "2.1.0" },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }
    if (casca === "celular") {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = "celular";
        o.disconnect();
      }).observe(document, { childList: true });
    }
  }
}

async function caso(browser, porta, { casca = "app", atraso = DENTRO, lista = [], largura = 1280, estreitarOTitulo = false, nome }) {
  const contexto = await browser.newContext({
    viewport: casca === "celular" ? { width: 390, height: 844 } : { width: largura, height: 860 },
    colorScheme: "dark",
  });
  const page = await contexto.newPage();
  const erros = [];
  page.on("pageerror", (e) => erros.push(String(e)));
  await page.route(/^https?:/, (rota) => (rota.request().url().startsWith(`http://127.0.0.1:${porta}/`) ? rota.continue() : rota.abort()));
  await page.addInitScript(sondarOsQuadros);
  await page.addInitScript(preparo, { casca, tabela: TABELA, atraso, lista: lista === "falha" ? "falha" : lista, estreitarOTitulo });
  await page.goto(`http://127.0.0.1:${porta}/`);
  await page.waitForTimeout(3000);
  const quadros = await page.evaluate(() => window.__quadros);
  const chegou = await page.evaluate(() => window.__listaChegou);
  const tempos = await page.evaluate(() => window.__tempos);
  const naPagina = await page.evaluate(() => ({ ponte: PONTE_NO_LUGAR_DO_TAURI, casca: document.documentElement.dataset.casca ?? null }));
  await contexto.close();
  const titulo = `${nomeDoMotor} · ${nome}`;
  assert.equal(naPagina.ponte, casca === "pagina", `${titulo}: a ponte do navegador ${naPagina.ponte ? "ligou" : "não ligou"}`);
  if (casca === "celular") assert.equal(naPagina.casca, "celular", `${titulo}: a casca do celular não ligou`);
  assert.deepEqual(erros, [], `${titulo}: erros na página`);
  const vistos = quadros.filter((q) => q.vista);
  assert.ok(vistos.length > 0, `${titulo}: a entrada não apareceu`);
  const primeiro = vistos[0];
  const ultimo = vistos.at(-1);
  return { titulo, vistos, primeiro, ultimo, chegou, tempos };
}

/** O topo do campo, do primeiro ao último quadro à vista, é um só. */
function campoParado({ titulo, vistos }) {
  const topos = [...new Set(vistos.map((q) => q.campo))];
  assert.equal(topos.length, 1, `${titulo}: o campo do link se mexeu: ${topos.join(" → ")} px`);
  assert.notEqual(topos[0], null, `${titulo}: o campo do link não está à vista`);
}

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const porta = servidor.address().port;
  const browser = await motor.launch({ headless: true });
  try {
    // 1. Primeira abertura, a lista vazia dentro do limite.
    let r = await caso(browser, porta, { lista: [], nome: "app · lista vazia em 400 ms" });
    campoParado(r);
    assert.ok(r.primeiro.heroi, `${r.titulo}: o primeiro quadro veio sem a boas-vindas (ela entraria depois, por cima do campo)`);
    assert.ok(r.ultimo.acoes !== null && r.ultimo.acoes < r.ultimo.campo, `${r.titulo}: as ações não estão na boas-vindas, acima do campo`);
    console.log(`ok — ${r.titulo}: a boas-vindas no primeiro quadro (${r.primeiro.ms} ms), o campo parado em ${r.primeiro.campo} px`);

    // 2. Quem já tem servidor, dentro do limite.
    r = await caso(browser, porta, { lista: UM_SERVIDOR, nome: "app · um servidor em 400 ms" });
    campoParado(r);
    assert.ok(r.primeiro.cartoes === 1 && !r.vistos.some((q) => q.heroi), `${r.titulo}: o primeiro quadro veio sem o cartão, ou com a boas-vindas`);
    console.log(`ok — ${r.titulo}: o cartão no primeiro quadro, sem boas-vindas, o campo parado em ${r.primeiro.campo} px`);

    // 3. A lista que falha, dentro do limite: a entrada sai sem esperar o limite.
    r = await caso(browser, porta, { lista: "falha", nome: "app · lista que falha em 400 ms" });
    campoParado(r);
    assert.ok(!r.vistos.some((q) => q.heroi), `${r.titulo}: a boas-vindas apareceu com a lista quebrada`);
    assert.ok(r.primeiro.ms < 1000, `${r.titulo}: a entrada esperou o limite inteiro (${r.primeiro.ms} ms) com a lista já respondida`);
    console.log(`ok — ${r.titulo}: a entrada em ${r.primeiro.ms} ms, o campo parado em ${r.primeiro.campo} px`);

    // 4. A lista vazia depois do limite: nada entra por cima do campo, em
    //    três larguras (a 720 é a janela mínima do app; a 480, ela ampliada a 150%).
    for (const largura of [1280, 720, 480]) {
      r = await caso(browser, porta, { lista: [], atraso: DEPOIS, largura, nome: `app · lista vazia em 1,5 s · ${largura} px` });
      assert.ok(r.primeiro.ms < r.chegou, `${r.titulo}: a entrada esperou a lista além do limite (${r.primeiro.ms} ms, a lista em ${r.chegou} ms)`);
      campoParado(r);
      assert.ok(!r.vistos.some((q) => q.heroi), `${r.titulo}: a boas-vindas entrou por cima do campo depois do limite`);
      assert.equal(r.ultimo.titulo, "Nenhum servidor ainda", `${r.titulo}: o título da lista não diz que ela está vazia`);
      assert.ok(r.vistos.every((q) => q.nota !== "vista"), `${r.titulo}: a nota separada da lista vazia apareceu (ela desceria o campo)`);
      assert.equal(r.ultimo.acoes - r.ultimo.campoFim, 12, `${r.titulo}: as ações não estão 12 px abaixo do campo`);
      assert.equal(r.ultimo.acoesEsquerda, 0, `${r.titulo}: as ações não começam na margem da seção`);
      assert.equal(r.ultimo.acoesEntre, 8, `${r.titulo}: as duas ações não estão juntas, 8 px uma da outra`);
      // Na janela estreita a lista vem depois do convite: 16 px até o título dela.
      if (largura <= 700) assert.equal(r.ultimo.acoesAteOTitulo, 16, `${r.titulo}: o título da lista colou nas ações (${r.ultimo.acoesAteOTitulo} px)`);
      else assert.equal(r.ultimo.acoesAteOTitulo, null, `${r.titulo}: o título da lista veio depois das ações na janela larga`);
      console.log(`ok — ${r.titulo}: a entrada em ${r.primeiro.ms} ms, antes da lista; «Nenhum servidor ainda», as ações 12 px abaixo do campo, parado em ${r.primeiro.campo} px`);
    }
    // O título novo quebraria a linha: fica o de sempre, e a nota só para o leitor.
    r = await caso(browser, porta, { lista: [], atraso: DEPOIS, estreitarOTitulo: true, nome: "app · lista vazia em 1,5 s · título que quebraria" });
    campoParado(r);
    assert.equal(r.ultimo.titulo, "Meus servidores", `${r.titulo}: o título trocou mesmo quebrando a linha`);
    assert.equal(r.ultimo.mantido, "mantido", `${r.titulo}: a entrada não marcou o título mantido`);
    assert.equal(r.ultimo.nota, "leitor", `${r.titulo}: a nota não ficou só para o leitor de tela`);
    console.log(`ok — ${r.titulo}: fica «Meus servidores», a nota só para o leitor de tela, o campo parado em ${r.primeiro.campo} px`);

    // 5. Um servidor depois do limite: a entrada não espera mais, e não há espaço reservado.
    r = await caso(browser, porta, { lista: UM_SERVIDOR, atraso: DEPOIS, nome: "app · um servidor em 1,5 s" });
    assert.ok(r.primeiro.ms < r.chegou, `${r.titulo}: a entrada esperou a lista além do limite (${r.primeiro.ms} ms, a lista em ${r.chegou} ms)`);
    assert.ok(r.primeiro.cartoes === 0 && r.ultimo.cartoes === 1, `${r.titulo}: o cartão não chegou depois`);
    assert.ok(!r.vistos.some((q) => q.heroi), `${r.titulo}: a boas-vindas apareceu com servidor`);
    console.log(`ok — ${r.titulo}: a entrada em ${r.primeiro.ms} ms, sem espaço reservado; o cartão entra quando chega`);

    // 6. A página: a lista vem da origem, e a boas-vindas já está no primeiro quadro.
    r = await caso(browser, porta, { casca: "pagina", nome: "página · primeira abertura" });
    campoParado(r);
    assert.ok(r.primeiro.heroi, `${r.titulo}: o primeiro quadro veio sem a boas-vindas`);
    console.log(`ok — ${r.titulo}: a boas-vindas no primeiro quadro (${r.primeiro.ms} ms), o campo parado em ${r.primeiro.campo} px`);

    // 7. O celular não espera a lista.
    r = await caso(browser, porta, { casca: "celular", lista: [], atraso: DEPOIS, nome: "celular · lista em 1,5 s" });
    assert.ok(r.primeiro.ms < r.chegou, `${r.titulo}: o celular esperou a lista (${r.primeiro.ms} ms, a lista em ${r.chegou} ms)`);
    // Sem tema a esperar e sem a lista, a marca sai no próprio último script,
    // antes do DOMContentLoaded; esperando, sairia até 1 s depois dele.
    assert.ok(r.tempos.marca !== null && r.tempos.pronto !== null && r.tempos.marca <= r.tempos.pronto, `${r.titulo}: o celular esperou alguma coisa para marcar a entrada (marca em ${r.tempos.marca} ms, DOMContentLoaded em ${r.tempos.pronto} ms)`);
    // E a lista vazia que chega com a entrada à vista não traz as ações da
    // boas-vindas para o celular (ele não tem boas-vindas).
    assert.ok(r.vistos.every((q) => q.acoes === null && !q.acoesNoCampo && !q.tarde), `${r.titulo}: a lista que chega depois levou as ações da boas-vindas para o campo do celular`);
    console.log(`ok — ${r.titulo}: a entrada em ${r.primeiro.ms} ms, marcada antes do DOMContentLoaded, sem esperar a lista, e sem as ações da boas-vindas`);

    console.log(`boas-vindas sem pulo (${nomeDoMotor}): com a lista atrasada ${DENTRO} ms, o campo do link não se mexe e a boas-vindas já vem no primeiro quadro; com ela atrasada ${DEPOIS} ms, a entrada não espera mais que 1 s, nada entra por cima do campo (nem a nota: o título diz «Nenhum servidor ainda», ou ela fica só para o leitor), e as ações da primeira abertura aparecem abaixo dele; na página, a boas-vindas no primeiro quadro; e o celular não espera a lista.`);
  } finally {
    await browser.close();
    servidor.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
