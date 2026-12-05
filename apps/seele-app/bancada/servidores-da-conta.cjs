// **Os servidores da conta na tela inicial** (relato do dono de 05/12: «entrei
// na minha máquina Windows, coloquei minha conta, e ele não puxou os servidores
// para a lista de servidores da tela inicial»), com o HTML, o CSS e o JS reais;
// só a ponte nativa é simulada, com a forma que o Rust devolve.
//
// A sincronia do Rust estava certa: no Windows do dono o arquivo `conhecidos`
// já tinha os dois servidores um segundo depois de entrar. Quem não sabia era a
// tela: CONFIGURAÇÕES é um diálogo sobre a tela inicial, a lista só era relida
// quando a `#tela-boot` trocava de `hidden`, e nada avisava depois da rodada.
// Esta bancada imita o Rust: o `conta_entrar` e o `conta_confirmar_troca`
// gravam os conhecidos e emitem `seele://servidores-da-conta` antes de
// responder (`conta::sincronizar_e_avisar`).
//
// # O que ela prende
//
//  1. **Entrar sendo outra pessoa e TROCAR** (o caminho do dono): fechadas as
//     CONFIGURAÇÕES, a tela inicial mostra os servidores que a conta trouxe,
//     sem reabrir o app.
//  2. **Os servidores da VPS do titular** (`servidores_na_vps_da_conta`): o que
//     já é conhecido (mesmo código) não aparece duas vezes; o que ninguém
//     visitou ganha cartão, com o nome, sem «Remover», e entra por `#CÓDIGO`.
//  3. **Sair da conta** tira os cartões da VPS; os conhecidos ficam.
//  4. **A rodada ao abrir o app** (`sincronizar_ao_abrir`, que termina depois
//     da primeira leitura da lista): o evento redesenha sozinho.
//  5. Nada estoura no console da página.
//
// `--sem-evento` não emite o evento do Rust: o caminho 1 ainda passa (a tela
// da conta avisa a lista), e o 4 tem de reprovar — prova de que é o evento
// que o segura.
//
// Rodar:  node apps/seele-app/bancada/servidores-da-conta.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");
const { ponteDaConta } = require("./conta.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;
const SEM_EVENTO = process.argv.includes("--sem-evento");

const CODIGO_ESQUIZO = "HGGAN-47VNY-SBMNK-9T2NK";
const CODIGO_SAGUADINS = "040G2-08104-0G208-1040A";

/** A ponte da tela inicial: conhecidos no «disco», a VPS da conta e o evento. */
function ponteDaInicial({ semEvento, jaEntrou }) {
  const agora = Math.floor(Date.now() / 1000);
  const DA_CONTA = [
    { alvo: `#HGGAN-47VNY-SBMNK-9T2NK`, apelido: "", voice_room: null, visto_em: agora - 60,
      nome: "Eszuiz0boys", caminhos: [], bilhete: null, impressao: "ab".repeat(32),
      caminho_bps: null, codigo: "HGGAN-47VNY-SBMNK-9T2NK" },
    { alvo: "216.238.100.11:9001", apelido: "", voice_room: null, visto_em: agora - 30,
      nome: "Teste", caminhos: [], bilhete: null, impressao: "cd".repeat(32),
      caminho_bps: null, codigo: "7JYFP-0GJV9-SRZ2E-1AVFY" },
  ];
  const DA_VPS = [
    { id: "a1", codigo: "HGGAN-47VNY-SBMNK-9T2NK", nome: "Esquiz0boys", estado: "no_ar" },
    { id: "d4", codigo: "040G2-08104-0G208-1040A", nome: "Saguadins", estado: "no_ar" },
  ];
  const disco = { conhecidos: [] };
  window.discoDeMentira = disco;
  window.idasAoServidor = [];
  const mundo = window.contaDeMentira;
  const emitir = () => {
    if (semEvento) return;
    for (const ouvinte of window.__ouvintesDoTauri.get("seele://servidores-da-conta") ?? []) {
      ouvinte({ event: "seele://servidores-da-conta", payload: null });
    }
  };
  // A rodada do Rust: grava os conhecidos e emite, antes de o comando voltar.
  const sincronizar = () => {
    disco.conhecidos = DA_CONTA.map((c) => ({ ...c }));
    mundo.estado = { ...mundo.estado, sincronizado_em: Date.now() };
    emitir();
  };
  const entrar = window.testTable.conta_entrar;
  const trocar = window.testTable.conta_confirmar_troca;
  const sair = window.testTable.conta_sair;
  Object.assign(window.testTable, {
    conhecidos: () => disco.conhecidos.map((c) => ({ ...c })),
    servidores_na_vps_da_conta: () => (mundo.estado.entrou ? DA_VPS.map((s) => ({ ...s })) : []),
    conta_entrar: (args) => {
      const resposta = entrar(args);
      if (resposta?.tela?.estado?.entrou && !resposta.tela.troca) sincronizar();
      return resposta;
    },
    conta_confirmar_troca: (args) => {
      const resposta = trocar(args);
      if (resposta?.estado?.entrou) sincronizar();
      return resposta;
    },
    conta_sair: (args) => sair(args),
  });
  if (jaEntrou) {
    mundo.estado = { ...mundo.estado, entrou: true, email: "dono@exemplo.com" };
    // A rodada ao abrir termina depois da primeira leitura da lista.
    setTimeout(sincronizar, 1200);
  }
}

async function abrir(browser, server, opcoes) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  const erros = [];
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error") erros.push(m.text().slice(0, 240));
  });
  await page.addInitScript((table) => {
    window.testTable = table;
    window.__ouvintesDoTauri = new Map();
    window.__TAURI__ = {
      core: {
        invoke: async (cmd, args) => {
          const resposta = testTable[cmd];
          return typeof resposta === "function" ? resposta(args) : (resposta ?? null);
        },
      },
      event: {
        listen: async (nome, fn) => {
          const lista = window.__ouvintesDoTauri.get(nome) ?? [];
          lista.push(fn);
          window.__ouvintesDoTauri.set(nome, lista);
          return () => {};
        },
      },
      window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
    };
  }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
  await page.addInitScript(ponteDaConta);
  await page.addInitScript(ponteDaInicial, opcoes);
  await page.goto(`http://127.0.0.1:${server.address().port}`);
  await page.waitForTimeout(400);
  return { page, erros };
}

/** Os cartões da tela inicial: nome, alvo e se têm «Remover». */
function cartoes(page) {
  return page.evaluate(() =>
    [...document.querySelectorAll("#boot-servidores-lista > li")].map((li) => ({
      nome: li.querySelector("button[data-alvo]")?.dataset.nome ?? li.textContent.trim(),
      alvo: li.querySelector("button[data-alvo]")?.dataset.alvo ?? null,
      remover: Boolean(li.querySelector("button[data-esquecer]")),
    })),
  );
}

async function esperarCartoes(page, n, motivo) {
  try {
    await page.waitForFunction((n) => document.querySelectorAll("#boot-servidores-lista > li").length === n, n, { timeout: 3000 });
  } catch {
    assert.fail(`${motivo}: a tela inicial tem ${JSON.stringify(await cartoes(page))}`);
  }
}

if (require.main === module) (async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  let falhou = false;
  try {
    // ------------------------------------------------ 1–3. entrar, TROCAR, sair
    const { page, erros } = await abrir(browser, server, { semEvento: SEM_EVENTO, jaEntrou: false });
    assert.deepEqual(await cartoes(page), [], "a tela inicial começou com cartões sem conta");
    await page.evaluate(() => {
      window.contaDeMentira.codigoDaConta = "ZZZZ-YYYY-XXXX-WWWW";
    });
    await page.evaluate(() => abrirServer("tela-boot"));
    await page.click("#secao-conta");
    await page.waitForFunction(() => window.contaDeMentira.pedidos.some((p) => p.cmd === "conta_estado"));
    await page.fill("#conta-email", "dono@exemplo.com");
    await page.fill("#conta-senha", "uma senha longa");
    await page.click("#conta-entrar");
    await page.waitForFunction(() => !document.getElementById("conta-troca").hidden);
    await page.click("#conta-troca-confirmar");
    await page.waitForFunction(() => window.contaDeMentira.pedidos.some((p) => p.cmd === "conta_confirmar_troca"));
    await page.waitForTimeout(200);
    await page.evaluate(() => fecharServerMesmo());
    assert.equal(await page.evaluate(() => document.getElementById("tela-boot").hidden), false);

    await esperarCartoes(page, 3, "depois de entrar e TROCAR, os servidores da conta não apareceram");
    const lista = await cartoes(page);
    assert.deepEqual(
      lista.map((c) => c.alvo),
      [`#${CODIGO_ESQUIZO}`, "216.238.100.11:9001", `#${CODIGO_SAGUADINS}`],
      "a ordem: os conhecidos, depois os da VPS que faltam (sem repetir o mesmo código)",
    );
    assert.deepEqual(lista.map((c) => c.remover), [true, true, false], "o cartão da VPS não tem «Remover»");
    assert.match(lista[2].nome, /Saguadins/);
    if (capturas) await page.screenshot({ path: path.join(capturas, "inicial-com-a-conta.png") });

    await page.evaluate(() => {
      window.irParaOServidor = (...args) => window.idasAoServidor.push(args);
    });
    await page.click(`#boot-servidores-lista button[data-alvo="#${CODIGO_SAGUADINS}"]`);
    const ida = await page.evaluate(() => window.idasAoServidor.at(-1));
    assert.equal(ida?.[0], `#${CODIGO_SAGUADINS}`, "o cartão da VPS não entra pelo código");

    // 3. Sair tira os da VPS; os conhecidos ficam (são deste aparelho).
    await page.evaluate(() => abrirServer("tela-boot"));
    await page.click("#secao-conta");
    await page.waitForFunction(() => !document.getElementById("conta-aberta").hidden);
    await page.click("#conta-sair");
    await page.waitForFunction(() => window.contaDeMentira.pedidos.some((p) => p.cmd === "conta_sair"));
    await page.evaluate(() => fecharServerMesmo());
    await esperarCartoes(page, 2, "sair da conta não tirou o cartão da VPS");
    assert.deepEqual(erros, [], `o console da página: ${erros.join(" | ")}`);
    await page.close();

    // ------------------------------------------------ 4. a rodada ao abrir
    const aberto = await abrir(browser, server, { semEvento: SEM_EVENTO, jaEntrou: true });
    await esperarCartoes(aberto.page, 3, "a rodada ao abrir trouxe servidores e a tela inicial não os mostrou");
    assert.deepEqual(aberto.erros, [], `o console da página: ${aberto.erros.join(" | ")}`);
    await aberto.page.close();

    // ------------------------------------------------ 5. no navegador
    // A página sem `__TAURI__`: a ponte de verdade (`ponte-web.js`) atende o
    // `conhecidos` e o `servidores_na_vps_da_conta`. Só a conta da página é
    // de mentira (entrar nela pede o `.wasm` e o serviço: é o caminho de
    // `conta-na-pagina.cjs`); a forma é a de `conta-web.js`.
    const web = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    const errosWeb = [];
    web.on("pageerror", (e) => errosWeb.push(e.message));
    await web.goto(`http://127.0.0.1:${server.address().port}`);
    await web.waitForTimeout(600);
    assert.equal(await web.evaluate(() => PONTE_NO_LUGAR_DO_TAURI), true, "a página não está no modo navegador");
    await web.evaluate(({ esquizo, saguadins }) => {
      window.abertosPelaConta = [];
      // A conta aberta da página (`criarContaDaPagina`), com o que o `ler()` e
      // o `servidoresNaVps()` dela devolvem; o filtro dos hospedados é o de
      // verdade (`servidoresDaContaNaPagina`).
      contaDaPaginaAtual = {
        ler: () => ({
          estado: "dentro", email: "dono@exemplo.com", publica: null, lembrada: false, amigos: [],
          servidores: [
            { chave: "ab".repeat(32), nome: "Eszuiz0boys", endereco: `#${esquizo}`, convite: null, icone: null, hospedado_em: null },
            { chave: "cd".repeat(32), nome: "Teste", endereco: "216.238.100.11:9001", convite: "seele://7JYFP-0GJV9-SRZ2E-1AVFY?t=SEGREDO-DE-MENTIRA", icone: null, hospedado_em: null },
            { chave: "hospedado/c1/mesa", nome: "El Serve Dor", endereco: null, convite: null, icone: null, hospedado_em: "MacBook" },
          ],
        }),
        servidoresNaVps: async () => [
          { id: "a1", codigo: esquizo, nome: "Esquiz0boys", estado: "no_ar" },
          { id: "d4", codigo: saguadins, nome: "Saguadins", estado: "no_ar" },
        ],
        chaveAberta: () => null,
      };
      // A identidade da página (`identidade-web.js`): o que ela abre fica
      // anotado; o `abrirOServidorDaConta` de verdade passa por ela.
      window.identidadeDaPagina = async () => ({
        abrir: async (texto) => { window.abertosPelaConta.push(texto); return { estado: "pronto" }; },
        ler: () => null,
      });
      // A conta da página sincronizou (`conta-web.js`, `avisar`).
      document.dispatchEvent(new CustomEvent("seele:conta-web"));
    }, { esquizo: CODIGO_ESQUIZO, saguadins: CODIGO_SAGUADINS });
    await esperarCartoes(web, 3, "no navegador, a conta aberta não trouxe os servidores para a tela inicial");
    const daWeb = await cartoes(web);
    assert.deepEqual(daWeb.map((c) => c.alvo), [`#${CODIGO_ESQUIZO}`, "216.238.100.11:9001", `#${CODIGO_SAGUADINS}`],
      "no navegador: os da conta (sem o hospedado) e o da VPS que faltava, sem repetir o código");
    assert.match(daWeb[0].nome, /Eszuiz0boys/, "o da conta vem antes do da VPS de mesmo código");
    assert.deepEqual(daWeb.map((c) => c.remover), [false, false, false], "no navegador, cartão da conta ou da VPS não tem «Remover»");
    await web.click(`#boot-servidores-lista button[data-alvo="#${CODIGO_SAGUADINS}"]`);
    await web.click(`#boot-servidores-lista button[data-alvo="216.238.100.11:9001"]`);
    assert.equal(await web.evaluate(() => document.documentElement.outerHTML.includes("SEGREDO-DE-MENTIRA")), false,
      "o convite da conta foi parar no DOM do cartão");
    await web.waitForFunction(() => window.abertosPelaConta.length === 2);
    assert.deepEqual(await web.evaluate(() => window.abertosPelaConta), [`seele://${CODIGO_SAGUADINS}`, "seele://7JYFP-0GJV9-SRZ2E-1AVFY?t=SEGREDO-DE-MENTIRA"],
      "no navegador, o cartão da conta não entra pela porta da aba CONTA (a VPS por seele://CÓDIGO, a conta pelo convite)");
    assert.deepEqual(errosWeb, [], `o console da página no navegador: ${errosWeb.join(" | ")}`);
    if (capturas) await web.screenshot({ path: path.join(capturas, "inicial-no-navegador.png") });
    await web.close();

    console.log("servidores da conta na tela inicial: tudo certo");
  } catch (erro) {
    falhou = true;
    console.error(erro);
  } finally {
    await browser.close();
    server.close();
  }
  if (falhou) process.exit(1);
})();
