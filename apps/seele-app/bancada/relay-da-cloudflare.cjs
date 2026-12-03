// **CONFIGURAÇÕES › REDE: o relay da Cloudflare de cada um** (desenho de
// alcance, §2), com o HTML, o CSS e o JS reais; só a ponte nativa é simulada,
// com o mesmo estado que o Rust devolve (`seele_core::relay_cloudflare::EstadoDoRelay`).
//
// # O que ela prende
//
// 1. **A seção abre** pela lista de CONFIGURAÇÕES, com o aceite inteiro à vista
//    (o «sua» e o «você» em destaque) e a frase de que a conta é por PC.
// 2. **Sem chave**: a tela diz que não há chave, o ESQUECER fica escondido, e
//    TESTAR diz por quê, sem pedir nada à Cloudflare.
// 3. **Colar e guardar**: o ID e o token vão ao `configurar_relay_cloudflare`;
//    o campo do token **se esvazia** e nunca volta preenchido; a tela mostra só
//    o final da chave.
// 4. **A recusa** volta pelo código e vira a frase de `frases.js`, sem o texto
//    colado.
// 5. **O aceite** liga e desliga pelo botão, e o estado é escrito por extenso.
// 6. **O teto e o uso do mês**: guardar o teto chama o comando com o número; o
//    uso aparece em GB, com o mês por extenso; no teto, a frase diz que o relay
//    parou.
// 7. **TESTAR** com tudo certo diz que a Cloudflare aceitou; com a chave
//    recusada, diz isso.
// 8. **ESQUECER** apaga a chave e a tela volta ao começo.
// 9. Nada estoura no console da página.
//
// Rodar:  node apps/seele-app/bancada/relay-da-cloudflare.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;

/** A ponte nativa de mentira: o estado do relay, e cada pedido anotado. */
function ponteDoRelay() {
  const mundo = {
    pedidos: [],
    estado: {
      configurado: false,
      final_da_chave: null,
      aceito: false,
      teto_gb: 500,
      usados_no_mes: 0,
      mes: "2026-12",
    },
    // O que o próximo TESTAR responde: `null` é aceito, um texto é o código.
    teste: null,
  };
  window.relayDeMentira = mundo;
  const anotar = (cmd, args) => mundo.pedidos.push({ cmd, args: args ?? null });
  const recusar = (codigo) => Promise.reject(codigo);
  Object.assign(window.testTable, {
    relay_cloudflare: (args) => {
      anotar("relay_cloudflare", args);
      return { ...mundo.estado };
    },
    configurar_relay_cloudflare: (args) => {
      anotar("configurar_relay_cloudflare", args);
      const id = (args.id ?? "").trim();
      const token = (args.token ?? "").trim();
      if (!id) return recusar("id_vazio");
      if (!/^[A-Za-z0-9_-]+$/.test(id)) return recusar("id_invalido");
      if (!token) return recusar("token_vazio");
      mundo.estado = { ...mundo.estado, configurado: true, final_da_chave: id.slice(-4) };
      return { ...mundo.estado };
    },
    aceitar_relay_cloudflare: (args) => {
      anotar("aceitar_relay_cloudflare", args);
      mundo.estado = { ...mundo.estado, aceito: !!args.aceito };
      return { ...mundo.estado };
    },
    teto_do_relay_cloudflare: (args) => {
      anotar("teto_do_relay_cloudflare", args);
      mundo.estado = { ...mundo.estado, teto_gb: Math.min(Math.max(args.gb, 1), 100000) };
      return { ...mundo.estado };
    },
    esquecer_relay_cloudflare: (args) => {
      anotar("esquecer_relay_cloudflare", args);
      mundo.estado = { ...mundo.estado, configurado: false, final_da_chave: null };
      return { ...mundo.estado };
    },
    testar_relay_cloudflare: (args) => {
      anotar("testar_relay_cloudflare", args);
      if (!mundo.estado.configurado) return recusar("sem_chave");
      if (!mundo.estado.aceito) return recusar("sem_aceite");
      if (mundo.teste) return recusar(mundo.teste);
      return { ...mundo.estado };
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
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.addInitScript(ponteDoRelay);
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(() => abrirServer("tela-boot"));
    await page.click("#secao-rede");
    await page.waitForFunction(() => window.relayDeMentira.pedidos.some((p) => p.cmd === "relay_cloudflare"));
    await page.waitForTimeout(50);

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
    const pedidos = (cmd) => page.evaluate((cmd) => window.relayDeMentira.pedidos.filter((p) => p.cmd === cmd), cmd);
    const esperarStatus = async (antes) => {
      await page.waitForFunction((antes) => {
        const agora = document.getElementById("rede-relay-status").textContent;
        return agora !== antes && agora !== FRASES_DO_RELAY.testando;
      }, antes);
      return texto("rede-relay-status");
    };

    // 1. A seção abre, com o aceite à vista.
    assert.ok(await visivel("painel-rede"), "o painel REDE não abriu");
    assert.equal(await texto("server-titulo"), "Rede");
    const aceite = await texto("rede-relay-aceite");
    assert.match(aceite, /na sua conta/);
    assert.match(aceite, /não ouve, não lê e não guarda/);
    assert.match(aceite, /a Cloudflare cobra você/);
    assert.match(aceite, /limite que você definir/);
    assert.ok(!aceite.includes("*"), `o aceite saiu com o asterisco da marcação: ${aceite}`);
    const destaques = await page.evaluate(() =>
      [...document.querySelectorAll("#rede-relay-aceite strong")].map((s) => s.textContent),
    );
    assert.deepEqual(destaques, ["sua", "você"]);
    assert.match(await texto("rede-relay-por-app"), /A mesma chave usada em outro computador não entra nesta conta/);

    // 2. Sem chave.
    assert.match(await texto("rede-relay-estado"), /Nenhuma chave/);
    assert.equal(await visivel("rede-relay-esquecer"), false, "ESQUECER apareceu sem chave");
    let antes = await texto("rede-relay-status");
    await page.click("#rede-relay-testar");
    assert.match(await esperarStatus(antes), /Cole o identificador da chave e o código de acesso/);

    // 4. A recusa, pelo código, sem o texto colado.
    await page.fill("#rede-relay-id", "a/b");
    await page.fill("#rede-relay-token", "token-qualquer");
    antes = await texto("rede-relay-status");
    await page.click("#rede-relay-guardar");
    let status = await esperarStatus(antes);
    assert.match(status, /identificador da chave/);
    assert.ok(!status.includes("a/b"), `a recusa repetiu o texto colado: ${status}`);

    // 3. Colar e guardar.
    await page.fill("#rede-relay-id", "  0123456789abcdef0123456789abcdef ");
    await page.fill("#rede-relay-token", "token-de-verdade");
    antes = await texto("rede-relay-status");
    await page.click("#rede-relay-guardar");
    await esperarStatus(antes);
    const guardar = (await pedidos("configurar_relay_cloudflare")).at(-1);
    assert.deepEqual(guardar.args, { id: "  0123456789abcdef0123456789abcdef ", token: "token-de-verdade" });
    assert.equal(await page.inputValue("#rede-relay-token"), "", "o token ficou no campo depois de guardado");
    assert.equal(await page.inputValue("#rede-relay-id"), "", "o ID ficou no campo depois de guardado");
    assert.match(await texto("rede-relay-estado"), /cdef/);
    assert.ok(await visivel("rede-relay-esquecer"), "ESQUECER não apareceu com a chave guardada");

    // 5. O aceite.
    assert.match(await texto("rede-relay-aceite-estado"), /não aceito/i);
    await page.click("#rede-relay-aceitar");
    await page.waitForFunction(() => window.relayDeMentira.estado.aceito);
    await page.waitForFunction(() => /^Aceito/.test(document.getElementById("rede-relay-aceite-estado").textContent));
    assert.deepEqual((await pedidos("aceitar_relay_cloudflare")).at(-1).args, { aceito: true });
    assert.equal(await texto("rede-relay-aceitar"), "Retirar o aceite");

    // 6. O teto e o uso.
    await page.fill("#rede-relay-teto", "120");
    antes = await texto("rede-relay-status");
    await page.click("#rede-relay-teto-guardar");
    await esperarStatus(antes);
    assert.deepEqual((await pedidos("teto_do_relay_cloudflare")).at(-1).args, { gb: 120 });
    await page.evaluate(() => {
      window.relayDeMentira.estado.usados_no_mes = 1_250_000_000;
    });
    await page.evaluate(() => desenharRede());
    let uso = await texto("rede-relay-uso");
    assert.match(uso, /dezembro de 2026/);
    assert.match(uso, /1,3 GB/);
    assert.match(uso, /120 GB/);
    await page.evaluate(() => {
      window.relayDeMentira.estado.usados_no_mes = 120_000_000_000;
    });
    await page.evaluate(() => desenharRede());
    uso = await texto("rede-relay-uso");
    assert.match(uso, /chegou ao limite/);

    // 7. TESTAR.
    await page.evaluate(() => {
      window.relayDeMentira.estado.usados_no_mes = 0;
    });
    antes = await texto("rede-relay-status");
    await page.click("#rede-relay-testar");
    assert.match(await esperarStatus(antes), /A Cloudflare aceitou a chave/);
    await page.evaluate(() => {
      window.relayDeMentira.teste = "chave_recusada";
    });
    antes = await texto("rede-relay-status");
    await page.click("#rede-relay-testar");
    assert.match(await esperarStatus(antes), /A Cloudflare recusou a chave/);

    if (capturas) await page.screenshot({ path: path.join(capturas, "relay-da-cloudflare.png"), fullPage: true });

    // 8. ESQUECER.
    antes = await texto("rede-relay-status");
    await page.click("#rede-relay-esquecer");
    await esperarStatus(antes);
    assert.match(await texto("rede-relay-estado"), /Nenhuma chave/);
    assert.equal(await visivel("rede-relay-esquecer"), false);

    // 9. Nada estourou.
    assert.deepEqual(erros, [], `a página estourou: ${erros.join(" | ")}`);
    console.log("relay-da-cloudflare: tudo certo");
  } catch (falha) {
    falhou = true;
    console.error("relay-da-cloudflare:", falha.message);
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = falhou ? 1 : 0;
})();
