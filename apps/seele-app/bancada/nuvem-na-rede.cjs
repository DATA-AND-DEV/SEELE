// **CONFIGURAÇÕES › REDE: a nuvem de voz e tela de quem hospeda** (plano «a voz
// e a tela pela nuvem», N4), com o HTML, o CSS e o JS reais; só a ponte nativa é
// simulada, com o mesmo estado que o Rust devolve
// (`seele_core::nuvem::credencial::EstadoDaNuvem` e, para o limite, o
// `EstadoDoRelay`).
//
// # O que ela prende
//
// 0. **Na 2.0 a nuvem fica fora do app** (`NUVEM_NO_APP = false`, em
//    `camada-servidores.js`): com o arquivo como ele sai, REDE abre sem os dois
//    blocos da nuvem, sem perguntar nada da nuvem ao Rust, e o uso do
//    retransmissor não fala da nuvem.
//
// Daqui em diante, a página é servida com o interruptor ligado (a única troca,
// `servir({ trocas })`), para o código que fica guardado continuar provado:
//
// 1. **A seção abre** com a explicação e o aceite à vista: o que a Cloudflare
//    vê e não vê, e os 90%; o «sua» e o «você» em destaque.
// 2. **Sem app**: a tela diz que não há app, o ESQUECER fica escondido, e
//    TESTAR diz por quê.
// 3. **Criar pelo token**: a conta e o token vão ao `criar_nuvem_cloudflare`;
//    o campo do token **se esvazia na hora**; a recusa do token vira frase.
// 4. **Colar o App ID e o segredo**: a recusa volta pelo código, sem o texto
//    colado; guardado, o segredo some do campo e só o final do App ID aparece.
// 5. **O aceite** liga e desliga pelo botão.
// 6. **O uso e o limite único**: o uso do mês mostra a nuvem, o relay e o
//    total contra o limite do relay; a 90%, diz que a voz e a tela voltaram ao
//    PC; trocar o limite do relay redesenha a nuvem.
// 7. **TESTAR** com tudo certo diz que a Cloudflare aceitou; com o segredo
//    recusado, diz isso.
// 8. **ESQUECER** apaga o app e a tela volta ao começo.
// 9. Nada estoura no console da página.
//
// Rodar:  node apps/seele-app/bancada/nuvem-na-rede.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;

/** A ponte nativa de mentira: o relay e a nuvem, e cada pedido anotado. */
function ponteDaNuvem() {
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
    nuvem: {
      configurado: false,
      final_do_app: null,
      aceito: false,
      permitida: false,
      motivo: "sem_credencial",
      teto_gb: 500,
      usados_pelo_relay: 0,
      usados_pela_nuvem: 0,
      usados_no_mes: 0,
      mes: "2026-12",
    },
    // O que a próxima criação e o próximo TESTAR respondem: `null` é aceito,
    // um texto é o código da recusa.
    criacao: null,
    teste: null,
  };
  window.nuvemDeMentira = mundo;
  const anotar = (cmd, args) => mundo.pedidos.push({ cmd, args: args ?? null });
  const recusar = (codigo) => Promise.reject(codigo);
  const motivo = () => {
    const n = mundo.nuvem;
    if (!n.configurado) return "sem_credencial";
    if (!n.aceito) return "sem_aceite";
    if (n.usados_no_mes >= n.teto_gb * 0.9e9) return "na_cota";
    return null;
  };
  const nuvem = () => {
    mundo.nuvem.motivo = motivo();
    mundo.nuvem.permitida = mundo.nuvem.motivo === null;
    return { ...mundo.nuvem };
  };
  Object.assign(window.testTable, {
    relay_cloudflare: (args) => {
      anotar("relay_cloudflare", args);
      return { ...mundo.relay };
    },
    teto_do_relay_cloudflare: (args) => {
      anotar("teto_do_relay_cloudflare", args);
      mundo.relay = { ...mundo.relay, teto_gb: args.gb };
      mundo.nuvem = { ...mundo.nuvem, teto_gb: args.gb };
      return { ...mundo.relay };
    },
    nuvem_cloudflare: (args) => {
      anotar("nuvem_cloudflare", args);
      return nuvem();
    },
    criar_nuvem_cloudflare: (args) => {
      anotar("criar_nuvem_cloudflare", args);
      if (!(args.conta ?? "").trim()) return recusar("conta_vazia");
      if (!(args.token ?? "").trim()) return recusar("token_vazio");
      if (mundo.criacao) return recusar(mundo.criacao);
      mundo.nuvem = { ...mundo.nuvem, configurado: true, final_do_app: "f27a" };
      return nuvem();
    },
    configurar_nuvem_cloudflare: (args) => {
      anotar("configurar_nuvem_cloudflare", args);
      const id = (args.id ?? "").trim();
      const segredo = (args.segredo ?? "").trim();
      if (!id) return recusar("app_vazio");
      if (!/^[A-Za-z0-9_-]+$/.test(id)) return recusar("app_invalido");
      if (!segredo) return recusar("segredo_vazio");
      mundo.nuvem = { ...mundo.nuvem, configurado: true, final_do_app: id.slice(-4) };
      return nuvem();
    },
    aceitar_nuvem_cloudflare: (args) => {
      anotar("aceitar_nuvem_cloudflare", args);
      mundo.nuvem = { ...mundo.nuvem, aceito: !!args.aceito };
      return nuvem();
    },
    esquecer_nuvem_cloudflare: (args) => {
      anotar("esquecer_nuvem_cloudflare", args);
      mundo.nuvem = { ...mundo.nuvem, configurado: false, final_do_app: null };
      return nuvem();
    },
    testar_nuvem_cloudflare: (args) => {
      anotar("testar_nuvem_cloudflare", args);
      const m = motivo();
      if (m === "sem_credencial" || m === "sem_aceite") return recusar(m);
      if (mundo.teste) return recusar(mundo.teste);
      return nuvem();
    },
  });
}

/** O interruptor como ele está no arquivo, e como a bancada o liga. */
const DESLIGADA = "const NUVEM_NO_APP = false;";
const LIGADA = "const NUVEM_NO_APP = true;";

/** Uma página com a ponte de mentira, servida por `server`. */
async function abrir(browser, server, erros) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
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
  await page.addInitScript(ponteDaNuvem);
  await page.goto(`http://127.0.0.1:${server.address().port}`);
  await page.evaluate(() => abrirServer("tela-boot"));
  await page.click("#secao-rede");
  return page;
}

/** O elemento está à vista: nenhum ancestral escondido, e com tamanho. */
const visivelEm = (page, id) =>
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

/** 0. Com o arquivo como ele sai, a nuvem não aparece em REDE. */
async function semANuvem(browser, erros) {
  const fonte = require("node:fs").readFileSync(path.resolve(__dirname, "../ui/camada-servidores.js"), "utf8");
  assert.equal(fonte.split(DESLIGADA).length - 1, 1, `camada-servidores.js não tem «${DESLIGADA}» uma vez`);
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  try {
    const page = await abrir(browser, server, erros);
    await page.waitForFunction(() => window.nuvemDeMentira.pedidos.some((p) => p.cmd === "relay_cloudflare"));
    await page.waitForFunction(() => document.getElementById("rede-relay-uso").textContent.trim() !== "");
    assert.ok(await visivelEm(page, "rede-relay-guardar"), "REDE não abriu (o retransmissor não está à vista)");
    for (const id of ["rede-nuvem-explicacao", "rede-nuvem-criar", "rede-nuvem-guardar", "rede-nuvem-aceitar", "rede-nuvem-testar"]) {
      assert.equal(await visivelEm(page, id), false, `com NUVEM_NO_APP desligado, «${id}» apareceu`);
    }
    const blocos = await page.evaluate(() =>
      [...document.querySelectorAll("[data-nuvem-no-app]")].map((b) => ({ hidden: b.hidden, h3: b.querySelector("h3")?.textContent })),
    );
    assert.equal(blocos.length, 2, `esperava os dois blocos da nuvem marcados, achei ${blocos.length}`);
    assert.ok(blocos.every((b) => b.hidden), `um bloco da nuvem ficou à mostra: ${JSON.stringify(blocos)}`);
    const textoDeRede = await page.evaluate(() => document.getElementById("painel-rede").innerText);
    assert.ok(!/nuvem/i.test(textoDeRede), `REDE ainda fala da nuvem: ${textoDeRede.match(/.{0,60}nuvem.{0,60}/i)?.[0]}`);
    const daNuvem = await page.evaluate(() => window.nuvemDeMentira.pedidos.filter((p) => /nuvem/.test(p.cmd)).map((p) => p.cmd));
    assert.deepEqual(daNuvem, [], `com a nuvem fora do app, a tela perguntou ao Rust: ${daNuvem}`);
    await page.close();
  } finally {
    server.close();
  }
}

(async () => {
  const server = servir({ trocas: { "camada-servidores.js": [[DESLIGADA, LIGADA]] } });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  let falhou = false;
  try {
    const erros = [];
    await semANuvem(browser, erros);
    const page = await abrir(browser, server, erros);
    await page.waitForFunction(() => window.nuvemDeMentira.pedidos.some((p) => p.cmd === "nuvem_cloudflare"));
    await page.waitForFunction(() => document.getElementById("rede-nuvem-estado").textContent !== "—");

    const visivel = (id) => visivelEm(page, id);
    const texto = (id) => page.evaluate((id) => document.getElementById(id).textContent.replace(/\s+/g, " ").trim(), id);
    const pedidos = (cmd) => page.evaluate((cmd) => window.nuvemDeMentira.pedidos.filter((p) => p.cmd === cmd), cmd);
    const transitorias = ["criando", "testando"];
    const esperarStatus = async (antes) => {
      await page.waitForFunction(
        ({ antes, transitorias }) => {
          const agora = document.getElementById("rede-nuvem-status").textContent;
          return agora !== antes && !transitorias.some((t) => agora === FRASES_DA_NUVEM_NA_REDE[t]);
        },
        { antes, transitorias },
      );
      return texto("rede-nuvem-status");
    };

    // 1. A seção abre, com a explicação e o aceite à vista.
    for (const id of ["rede-nuvem-explicacao", "rede-nuvem-aceite", "rede-nuvem-criar", "rede-nuvem-guardar"]) {
      assert.ok(await visivel(id), `«${id}» não está à vista`);
    }
    assert.match(await texto("rede-nuvem-explicacao"), /na sua conta/);
    const aceite = await texto("rede-nuvem-aceite");
    assert.match(aceite, /não ouve a voz nem vê a tela/);
    assert.match(aceite, /os endereços de internet \(IP\), os horários e os tamanhos/);
    assert.match(aceite, /a Cloudflare cobra você/);
    assert.match(aceite, /90% do limite/);
    assert.ok(!aceite.includes("*"), `o aceite saiu com o asterisco da marcação: ${aceite}`);
    const destaques = await page.evaluate(() =>
      [...document.querySelectorAll("#rede-nuvem-explicacao strong, #rede-nuvem-aceite strong")].map((s) => s.textContent),
    );
    assert.deepEqual(destaques, ["sua", "você"]);
    assert.match(await texto("rede-nuvem-onde-token"), /O código de acesso não fica guardado/);

    // 2. Sem app.
    assert.match(await texto("rede-nuvem-estado"), /Nenhum app de transmissão/);
    assert.equal(await visivel("rede-nuvem-esquecer"), false, "ESQUECER apareceu sem app");
    let antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-testar");
    assert.match(await esperarStatus(antes), /Crie ou cole o app/);

    // 3. Criar pelo token: a recusa, e depois o app criado.
    await page.evaluate(() => {
      window.nuvemDeMentira.criacao = "token_recusado";
    });
    await page.fill("#rede-nuvem-conta", "023e105f4ecef8ad9ca31a8372d0c353");
    await page.fill("#rede-nuvem-token", "token-com-realtime");
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-criar");
    assert.equal(await page.inputValue("#rede-nuvem-token"), "", "o token ficou no campo");
    let status = await esperarStatus(antes);
    assert.match(status, /recusou o código de acesso/);
    assert.ok(!status.includes("token-com-realtime"), `a recusa repetiu o token: ${status}`);
    await page.evaluate(() => {
      window.nuvemDeMentira.criacao = null;
    });
    await page.fill("#rede-nuvem-token", "token-com-realtime");
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-criar");
    assert.match(await esperarStatus(antes), /criado na sua conta/);
    assert.deepEqual((await pedidos("criar_nuvem_cloudflare")).at(-1).args, {
      conta: "023e105f4ecef8ad9ca31a8372d0c353",
      token: "token-com-realtime",
    });
    assert.equal(await page.inputValue("#rede-nuvem-token"), "", "o token voltou ao campo");
    assert.equal(await page.inputValue("#rede-nuvem-conta"), "", "a conta ficou no campo depois de criado");
    assert.match(await texto("rede-nuvem-estado"), /terminado em f27a/);
    assert.ok(await visivel("rede-nuvem-esquecer"), "ESQUECER não apareceu com o app guardado");

    // 4. Colar o App ID e o segredo: a recusa sem o texto colado, e guardar.
    await page.fill("#rede-nuvem-id", "a/b");
    await page.fill("#rede-nuvem-segredo", "segredo-qualquer");
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-guardar");
    status = await esperarStatus(antes);
    assert.match(status, /O identificador do app/);
    assert.ok(!status.includes("a/b"), `a recusa repetiu o texto colado: ${status}`);
    assert.equal(await page.inputValue("#rede-nuvem-segredo"), "", "o segredo ficou no campo depois da recusa");
    await page.fill("#rede-nuvem-id", " 2a95132c15732412d22c1476fa83beef ");
    await page.fill("#rede-nuvem-segredo", "segredo-de-verdade");
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-guardar");
    assert.match(await esperarStatus(antes), /guardado neste computador/);
    assert.deepEqual((await pedidos("configurar_nuvem_cloudflare")).at(-1).args, {
      id: " 2a95132c15732412d22c1476fa83beef ",
      segredo: "segredo-de-verdade",
    });
    assert.equal(await page.inputValue("#rede-nuvem-segredo"), "", "o segredo ficou no campo depois de guardado");
    assert.equal(await page.inputValue("#rede-nuvem-id"), "", "o App ID ficou no campo depois de guardado");
    assert.match(await texto("rede-nuvem-estado"), /terminado em beef/);

    // 5. O aceite.
    assert.match(await texto("rede-nuvem-aceite-estado"), /não aceito/i);
    await page.click("#rede-nuvem-aceitar");
    await page.waitForFunction(() => /^Aceito/.test(document.getElementById("rede-nuvem-aceite-estado").textContent));
    assert.deepEqual((await pedidos("aceitar_nuvem_cloudflare")).at(-1).args, { aceito: true });
    assert.equal(await texto("rede-nuvem-aceitar"), "Retirar o aceite");

    // 6. O uso e o limite único.
    await page.evaluate(() => {
      const m = window.nuvemDeMentira;
      m.nuvem = { ...m.nuvem, usados_pela_nuvem: 800_000_000, usados_pelo_relay: 500_000_000, usados_no_mes: 1_300_000_000 };
      m.relay = { ...m.relay, usados_no_mes: 1_300_000_000 };
    });
    await page.evaluate(() => desenharRede());
    await page.waitForFunction(() => /1,3 GB de/.test(document.getElementById("rede-nuvem-uso").textContent));
    let uso = await texto("rede-nuvem-uso");
    assert.match(uso, /dezembro de 2026/);
    assert.match(uso, /0,8 GB pela nuvem de voz e tela/);
    assert.match(uso, /0,5 GB pelo retransmissor/);
    assert.match(uso, /1,3 GB de 500 GB/);
    assert.match(uso, /o mesmo limite do retransmissor/);
    // O uso do retransmissor é o total da conta, sem falar da nuvem: a conta
    // separada é a do bloco da nuvem, logo acima.
    assert.match(await texto("rede-relay-uso"), /passaram 1,3 GB pela sua conta Cloudflare neste computador, de 500 GB/);
    // Trocar o limite (o do relay) redesenha a nuvem.
    const vezes = (await pedidos("nuvem_cloudflare")).length;
    await page.fill("#rede-relay-teto", "120");
    await page.click("#rede-relay-teto-guardar");
    await page.waitForFunction(
      (vezes) => window.nuvemDeMentira.pedidos.filter((p) => p.cmd === "nuvem_cloudflare").length > vezes,
      vezes,
    );
    await page.waitForFunction(() => /de 120 GB/.test(document.getElementById("rede-nuvem-uso").textContent));
    // A 90% do limite, a voz e a tela voltam ao PC.
    await page.evaluate(() => {
      const m = window.nuvemDeMentira;
      m.nuvem = { ...m.nuvem, usados_pela_nuvem: 108_000_000_000, usados_no_mes: 108_500_000_000 };
    });
    await page.evaluate(() => desenharRede());
    await page.waitForFunction(() => /90%/.test(document.getElementById("rede-nuvem-uso").textContent));
    uso = await texto("rede-nuvem-uso");
    assert.match(uso, /voltaram a sair deste computador/);

    // 7. TESTAR.
    await page.evaluate(() => {
      const m = window.nuvemDeMentira;
      m.nuvem = { ...m.nuvem, usados_pela_nuvem: 0, usados_pelo_relay: 0, usados_no_mes: 0 };
    });
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-testar");
    assert.match(await esperarStatus(antes), /A Cloudflare aceitou o app/);
    await page.evaluate(() => {
      window.nuvemDeMentira.teste = "segredo_recusado";
    });
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-testar");
    assert.match(await esperarStatus(antes), /A Cloudflare recusou o app/);

    if (capturas) await page.screenshot({ path: path.join(capturas, "nuvem-na-rede.png"), fullPage: true });

    // 8. ESQUECER.
    antes = await texto("rede-nuvem-status");
    await page.click("#rede-nuvem-esquecer");
    await esperarStatus(antes);
    assert.match(await texto("rede-nuvem-estado"), /Nenhum app de transmissão/);
    assert.equal(await visivel("rede-nuvem-esquecer"), false);

    // 9. Nada estourou.
    assert.deepEqual(erros, [], `a página estourou: ${erros.join(" | ")}`);
    console.log("nuvem-na-rede: tudo certo");
  } catch (falha) {
    falhou = true;
    console.error("nuvem-na-rede:", falha.message);
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = falhou ? 1 : 0;
})();
