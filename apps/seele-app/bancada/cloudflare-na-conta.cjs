// **O Cloudflare vai junto com a conta** (2.0.6), na tela: CONFIGURAÇÕES ›
// REDE e CONFIGURAÇÕES › CONTA, com o HTML, o CSS e o JS reais; só a ponte
// nativa é simulada, com as formas que o Rust devolve (`EstadoDoRelay`,
// `TelaDaConta`, `conta_tem_cloudflare`). O caminho de verdade, contra o
// `seele-contas` de pé e com o relay de verdade, é o de
// `crates/seele-core/tests/conta_no_aparelho.rs` (módulo `cloudflare`); esta
// prende a tela. As credenciais são falsas.
//
// # O roteiro
//
// 1. **REDE sem conta**: a seção diz que a chave fica só neste computador e
//    como levá-la aos outros (entrar na conta).
// 2. **REDE com a conta aberta**: diz que a chave, o aceite e o limite vão
//    junto com a conta, cifrados, e que o serviço não os lê.
// 3. **A configuração chega da conta** (`seele://cloudflare-da-conta`): a
//    seção relê o estado (a chave aparece, terminada no final certo) e diz de
//    onde ela veio, sem mostrar o token.
// 4. **Esquecer com a conta aberta** avisa que a chave sai dos outros
//    computadores também.
// 5. **Sair sem Cloudflare aqui** sai direto, como sempre, sem perguntar.
// 6. **Sair com Cloudflare aqui** pergunta antes: «Não sair» não manda nada;
//    «manter» manda `conta_sair {cloudflare: "manter"}`; «apagar», `"apagar"`;
//    cada um com a sua frase, e a pergunta some.
// 7. Nada estoura no console da página.
//
// Rodar:  node apps/seele-app/bancada/cloudflare-na-conta.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;

/** A ponte nativa de mentira: o relay, a conta, e cada pedido anotado. */
function ponteDoCloudflareNaConta() {
  const mundo = {
    pedidos: [],
    relay: {
      configurado: false,
      final_da_chave: null,
      aceito: false,
      teto_gb: 500,
      usados_no_mes: 0,
      mes: "2026-12",
    },
    conta: {
      url: "https://contas.seele.sh",
      url_padrao: true,
      email: null,
      entrou: false,
      aparelho: "MacBook-da-Ana",
      codigo: "AAAA-BBBB-CCCC-DDDD",
      sincronizado_em: null,
    },
    temCloudflare: false,
    ouvintes: {},
  };
  window.cloudflareDeMentira = mundo;
  const anotar = (cmd, args) => mundo.pedidos.push({ cmd, args: args ?? null });
  const tela = () => ({ estado: { ...mundo.conta }, arquivadas: [], servidores: [], troca: null });
  Object.assign(window.testTable, {
    relay_cloudflare: (args) => {
      anotar("relay_cloudflare", args);
      return { ...mundo.relay };
    },
    esquecer_relay_cloudflare: (args) => {
      anotar("esquecer_relay_cloudflare", args);
      mundo.relay = { ...mundo.relay, configurado: false, final_da_chave: null };
      return { ...mundo.relay };
    },
    conta_estado: (args) => {
      anotar("conta_estado", args);
      return tela();
    },
    conta_tem_cloudflare: (args) => {
      anotar("conta_tem_cloudflare", args);
      return mundo.temCloudflare;
    },
    conta_sair: (args) => {
      anotar("conta_sair", args);
      mundo.conta = { ...mundo.conta, entrou: false };
      if (args?.cloudflare === "apagar") {
        mundo.relay = { ...mundo.relay, configurado: false, final_da_chave: null };
        mundo.temCloudflare = false;
      }
      return tela();
    },
  });
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  let falhou = false;
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    await page.addInitScript((table) => {
      window.testTable = table;
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            const resposta = testTable[cmd];
            return typeof resposta === "function" ? resposta(args) : (resposta ?? null);
          },
        },
        // Os eventos da casca: guardados, para o roteiro os emitir.
        event: {
          listen: async (nome, fn) => {
            const mundo = window.cloudflareDeMentira;
            (mundo.ouvintes[nome] ??= []).push(fn);
            return () => {};
          },
        },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.addInitScript(ponteDoCloudflareNaConta);
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(() => abrirServer("tela-boot"));

    const visivel = (id) =>
      page.evaluate((id) => {
        const el = document.getElementById(id);
        if (!el) return false;
        for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
          const e = getComputedStyle(n);
          if (n.hidden || e.display === "none" || e.visibility === "hidden") return false;
        }
        const r = el.getBoundingClientRect();
        return r.width > 0 && r.height > 0;
      }, id);
    const texto = (id) => page.evaluate((id) => document.getElementById(id).textContent.replace(/\s+/g, " ").trim(), id);
    const pedidos = (cmd) => page.evaluate((cmd) => window.cloudflareDeMentira.pedidos.filter((p) => p.cmd === cmd), cmd);
    const mudar = (fn) => page.evaluate(fn);
    const capturar = async (nome) => {
      if (capturas) await page.screenshot({ path: path.join(capturas, `${nome}.png`), fullPage: true });
    };
    const abrirRede = async () => {
      const antes = (await pedidos("relay_cloudflare")).length;
      await page.click("#secao-rede");
      await page.waitForFunction(
        (antes) => window.cloudflareDeMentira.pedidos.filter((p) => p.cmd === "relay_cloudflare").length > antes,
        antes,
      );
      await page.waitForFunction(() => document.getElementById("rede-relay-conta").textContent.length > 0);
    };

    // 1. REDE sem conta.
    await abrirRede();
    assert.match(await texto("rede-relay-conta"), /fica só neste computador/);
    assert.match(await texto("rede-relay-conta"), /Entre na sua conta SEELE/);
    assert.match(await texto("rede-relay-onde"), /com a sua conta SEELE aberta, à sua conta, cifrados/);

    // 2. REDE com a conta aberta.
    await mudar(() => {
      window.cloudflareDeMentira.conta = { ...window.cloudflareDeMentira.conta, entrou: true, email: "ana@exemplo.com" };
    });
    await page.click("#secao-conta");
    await abrirRede();
    await page.waitForFunction(() => /vão junto com a conta/.test(document.getElementById("rede-relay-conta").textContent));
    assert.match(await texto("rede-relay-conta"), /cifrados de ponta a ponta/);
    assert.match(await texto("rede-relay-conta"), /não consegue lê-los/);
    assert.match(await texto("rede-relay-estado"), /Nenhuma chave/);
    await capturar("1-rede-com-a-conta");

    // 3. A configuração chega da conta: o evento redesenha e diz de onde veio.
    await mudar(() => {
      const mundo = window.cloudflareDeMentira;
      mundo.relay = { ...mundo.relay, configurado: true, final_da_chave: "0a1b", aceito: true };
      mundo.temCloudflare = true;
      for (const fn of mundo.ouvintes["seele://cloudflare-da-conta"] ?? []) fn({ payload: null });
    });
    await page.waitForFunction(() => /chegou da sua conta/.test(document.getElementById("rede-relay-status").textContent));
    assert.match(await texto("rede-relay-estado"), /terminada em 0a1b/);
    assert.match(await texto("rede-relay-aceite-estado"), /^Aceito/);
    assert.ok(await visivel("rede-relay-esquecer"), "ESQUECER não apareceu com a chave que chegou");
    assert.equal(await page.inputValue("#rede-relay-token"), "", "o token apareceu num campo");
    await capturar("2-chegou-da-conta");

    // 4. Esquecer com a conta aberta avisa que sai dos outros também.
    await page.click("#rede-relay-esquecer");
    await page.waitForFunction(() => /da sua conta/.test(document.getElementById("rede-relay-status").textContent));
    assert.match(await texto("rede-relay-status"), /os seus outros computadores também deixam de usá-la/);

    // 5. Sair sem Cloudflare aqui: direto, sem pergunta.
    await mudar(() => {
      window.cloudflareDeMentira.temCloudflare = false;
    });
    await page.click("#secao-conta");
    await page.waitForFunction(() => !document.getElementById("conta-aberta").hidden);
    await page.click("#conta-sair");
    await page.waitForFunction(() => window.cloudflareDeMentira.pedidos.some((p) => p.cmd === "conta_sair"));
    assert.deepEqual((await pedidos("conta_sair")).at(-1).args, null, "sair sem Cloudflare mandou uma escolha");
    assert.equal(await visivel("conta-sair-cloudflare"), false, "perguntou sem ter o que perguntar");
    await page.waitForFunction(() => /Este computador continua sendo você/.test(document.getElementById("conta-status").textContent));

    // 6. Sair com Cloudflare aqui: pergunta antes.
    const entrarDeNovo = async () => {
      await mudar(() => {
        const mundo = window.cloudflareDeMentira;
        mundo.conta = { ...mundo.conta, entrou: true };
        mundo.temCloudflare = true;
      });
      await page.click("#secao-rede");
      await page.click("#secao-conta");
      await page.waitForFunction(() => !document.getElementById("conta-aberta").hidden);
    };
    const perguntar = async () => {
      await page.click("#conta-sair");
      await page.waitForFunction(() => !document.getElementById("conta-sair-cloudflare").hidden);
    };
    await entrarDeNovo();
    await perguntar();
    assert.ok(await visivel("conta-sair-cloudflare"));
    const pergunta = await texto("conta-sair-cloudflare-texto");
    assert.match(pergunta, /pode ficar só neste computador/);
    assert.match(pergunta, /ser apagada daqui/);
    assert.match(pergunta, /a conta e os seus outros computadores continuam com ela/);
    assert.equal(await page.evaluate(() => document.getElementById("conta-sair").disabled), true);
    await capturar("3-sair-pergunta");

    // «Não sair»: nada vai ao Rust, e a pergunta some.
    const saidas = (await pedidos("conta_sair")).length;
    await page.click("#conta-sair-cancelar");
    assert.equal(await visivel("conta-sair-cloudflare"), false);
    assert.equal((await pedidos("conta_sair")).length, saidas, "NÃO SAIR saiu");
    assert.equal(await page.evaluate(() => document.getElementById("conta-sair").disabled), false);

    // «Manter».
    await perguntar();
    await page.click("#conta-sair-manter");
    await page.waitForFunction(() => /ficou só neste computador/.test(document.getElementById("conta-status").textContent));
    assert.deepEqual((await pedidos("conta_sair")).at(-1).args, { cloudflare: "manter" });
    assert.equal(await visivel("conta-sair-cloudflare"), false);

    // «Apagar».
    await entrarDeNovo();
    await perguntar();
    await page.click("#conta-sair-apagar");
    await page.waitForFunction(() => /apagada deste computador/.test(document.getElementById("conta-status").textContent));
    assert.deepEqual((await pedidos("conta_sair")).at(-1).args, { cloudflare: "apagar" });
    assert.match(await texto("conta-status"), /a conta continua com ela/);
    await capturar("4-saiu-apagando");

    // 7. Nada estourou.
    assert.deepEqual(erros, [], `a página estourou: ${erros.join(" | ")}`);
    console.log("cloudflare-na-conta: ok (REDE sem e com conta, chegada pela conta, esquecer, sair direto, manter, apagar, não sair)");
  } catch (erro) {
    falhou = true;
    console.error(erro);
  } finally {
    await browser.close();
    server.close();
  }
  process.exit(falhou ? 1 : 0);
})();
