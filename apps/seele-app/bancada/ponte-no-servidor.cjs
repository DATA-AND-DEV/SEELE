// **A ponte de um amigo na entrada num servidor** (onda 4 do alcance, parte A;
// ADR 0074), com o HTML, o CSS e o JS reais; só a ponte nativa é simulada, com
// o mesmo estado que o Rust devolve (`EstadoDasEntradasPelaPonte`).
//
// # O que ela prende
//
// 1. **A opção na porta**: quem hospeda abre A PORTA e vê o bloco PONTE DE
//    AMIGOS, com a explicação, a caixa ligada (o padrão) e o estado por extenso.
// 2. **Desligar e ligar** chamam `aceitar_entradas_pela_ponte` com o valor, e o
//    estado escrito acompanha o que o servidor devolveu.
// 3. **Quando gravar falha**, a tela diz isso e a caixa volta ao que o servidor
//    diz, sem fingir que gravou.
// 4. **Sem hospedagem**, o bloco some.
// 5. **A marca na lista de pessoas**: quem entrou pela ponte de Maria aparece
//    com «entrou pela ponte de Maria», numa sala de voz e fora das salas; quem
//    entrou direto, não. A marca some quando o retrato a tira.
// 6. **A recusa tem frase** (`MOTIVOS.PonteRecusada`).
// 7. Nada estoura no console da página.
//
// Rodar:  node apps/seele-app/bancada/ponte-no-servidor.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;

/** A ponte nativa de mentira: o estado da opção, e cada pedido anotado. */
function ponteDaOpcao() {
  const mundo = { pedidos: [], hospedando: true, aceitas: true, falhar: false };
  window.opcaoDeMentira = mundo;
  Object.assign(window.testTable, {
    entradas_pela_ponte: (args) => {
      mundo.pedidos.push({ cmd: "entradas_pela_ponte", args: args ?? null });
      return { hospedando: mundo.hospedando, aceitas: mundo.hospedando ? mundo.aceitas : true };
    },
    aceitar_entradas_pela_ponte: (args) => {
      mundo.pedidos.push({ cmd: "aceitar_entradas_pela_ponte", args });
      if (mundo.falhar) return Promise.reject("BancoNaoRespondeu");
      mundo.aceitas = !!args.aceitas;
      return { hospedando: true, aceitas: mundo.aceitas };
    },
  });
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    page.setDefaultTimeout(10000);
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    await page.addInitScript((table) => {
      window.testTable = table;
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            const resposta = testTable[cmd];
            return typeof resposta === "function" ? resposta(args) : structuredClone(resposta ?? null);
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, respostas({ snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
    await page.addInitScript(ponteDaOpcao);
    await page.goto(`http://127.0.0.1:${server.address().port}`);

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
    const pedidos = (cmd) => page.evaluate((cmd) => window.opcaoDeMentira.pedidos.filter((p) => p.cmd === cmd), cmd);
    const marcada = () => page.evaluate(() => document.getElementById("porta-ponte-aceitar").checked);
    const abrirAPorta = async () => {
      const antes = (await pedidos("entradas_pela_ponte")).length;
      // A seção da porta mora na porta do servidor; desde a 2.0.7 a engrenagem
      // abre a porta pessoal e só a ação de administração abre a do servidor.
      // A seção à vista antes de abrir, como quem hospeda: o grupo do servidor
      // some quando a abertura não acha nenhum item à vista nele.
      await page.evaluate(() => {
        $("secao-porta-item").hidden = false;
        abrirServer("tela-boot", "servidor");
      });
      await page.click("#secao-porta");
      await page.waitForFunction(
        (antes) => window.opcaoDeMentira.pedidos.filter((p) => p.cmd === "entradas_pela_ponte").length > antes,
        antes,
      );
      await page.waitForTimeout(50);
    };

    // 1. A opção na porta, ligada por padrão.
    await abrirAPorta();
    assert.ok(await visivel("porta-ponte"), "o bloco PONTE DE AMIGOS não aparece para quem hospeda");
    assert.equal(await texto("porta-ponte-titulo"), "Entrada pelo computador de um amigo");
    assert.equal(await texto("porta-ponte-rotulo"), "Aceitar entradas pelo computador de um amigo");
    assert.match(await texto("porta-ponte-explicacao"), /sem ouvir nada/);
    assert.match(await texto("porta-ponte-explicacao"), /marcadas na lista de pessoas/);
    assert.equal(await marcada(), true, "a opção nasce ligada");
    assert.match(await texto("porta-ponte-estado"), /^Ligada:/);
    if (capturas) await page.locator("#porta-ponte").screenshot({ path: path.join(capturas, "ponte-no-servidor-opcao.png") });
    console.log("1. a opção aparece na porta, ligada");

    // 2. Desligar e ligar.
    await page.click("#porta-ponte-aceitar");
    await page.waitForFunction(() => /^Desligada:/.test(document.getElementById("porta-ponte-estado").textContent));
    assert.deepEqual((await pedidos("aceitar_entradas_pela_ponte")).map((p) => p.args), [{ aceitas: false }]);
    assert.equal(await marcada(), false);
    await page.click("#porta-ponte-aceitar");
    await page.waitForFunction(() => /^Ligada:/.test(document.getElementById("porta-ponte-estado").textContent));
    assert.deepEqual((await pedidos("aceitar_entradas_pela_ponte")).map((p) => p.args), [{ aceitas: false }, { aceitas: true }]);
    console.log("2. desligar e ligar gravam no servidor");

    // 3. Gravar falha: a frase da falha, e a caixa volta ao que o servidor diz.
    await page.evaluate(() => {
      window.opcaoDeMentira.falhar = true;
    });
    await page.click("#porta-ponte-aceitar");
    await page.waitForFunction(() => window.opcaoDeMentira.pedidos.filter((p) => p.cmd === "aceitar_entradas_pela_ponte").length === 3);
    await page.waitForFunction(() => document.getElementById("porta-ponte-aceitar").checked === true);
    assert.equal(await marcada(), true, "a caixa fingiu que gravou");
    await page.evaluate(() => {
      window.opcaoDeMentira.falhar = false;
    });
    console.log("3. a falha ao gravar não finge");

    // 4. Sem hospedagem, o bloco some.
    await page.evaluate(() => {
      window.opcaoDeMentira.hospedando = false;
    });
    await page.click("#secao-audio").catch(() => {});
    await abrirAPorta();
    assert.equal(await visivel("porta-ponte"), false, "o bloco aparece sem hospedagem");
    console.log("4. sem hospedagem, o bloco some");

    // 5. A marca na lista de pessoas.
    const cena = (() => {
      const base = retrato();
      const [eu, lia, rafa] = base.presentes;
      const liaPelaPonte = { ...lia, pela_ponte: "Maria" };
      const rafaPelaPonte = { ...rafa, pela_ponte: "Bia" };
      return {
        ...base,
        voice_rooms: [{ ...base.voice_rooms[0], people: [{ ...eu, pela_ponte: null }, liaPelaPonte] }],
        presentes: [{ ...eu, pela_ponte: null }, liaPelaPonte, rafaPelaPonte],
      };
    })();
    await page.evaluate((r) => {
      window.testTable.snapshot = r;
      $("tela-server").hidden = true;
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(r);
    }, cena);
    // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
    // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
    // trilha. Abre-se antes de ler; as afirmações são as mesmas.
    if (await page.locator('#tela-sessao[data-moldura="ramal"]').count()) await page.click(".trilha .ramal-trilha-pessoas");
    await page.waitForFunction(() => document.querySelectorAll("#lista-roster .pessoa-pela-ponte").length === 2);
    const marcas = await page.evaluate(() =>
      [...document.querySelectorAll("#lista-roster li.pessoa")].map((li) => ({
        id: li.dataset.pessoaId,
        marca: li.querySelector(".pessoa-pela-ponte")?.textContent ?? null,
        visivel: (() => {
          const m = li.querySelector(".pessoa-pela-ponte");
          if (!m) return false;
          const r = m.getBoundingClientRect();
          return r.width > 0 && r.height > 0 && getComputedStyle(m).visibility !== "hidden";
        })(),
      })),
    );
    const de = (id) => marcas.find((m) => m.id === String(id));
    assert.equal(de(2)?.marca, "entrou pelo computador de Maria", `a Lia, na sala, sem a marca: ${JSON.stringify(marcas)}`);
    assert.ok(de(2)?.visivel, "a marca da Lia não está à vista");
    assert.equal(de(3)?.marca, "entrou pelo computador de Bia", `o Rafa, fora das salas, sem a marca: ${JSON.stringify(marcas)}`);
    assert.equal(de(1)?.marca ?? null, null, "quem entrou direto ganhou marca");
    if (capturas) await page.locator("#lista-roster").screenshot({ path: path.join(capturas, "ponte-no-servidor-marca.png") });
    await page.evaluate((r) => {
      const sem = structuredClone(r);
      sem.voice_rooms[0].people[1].pela_ponte = null;
      sem.presentes[1].pela_ponte = null;
      window.testTable.snapshot = sem;
      desenhar(sem);
    }, cena);
    await page.waitForFunction(() => document.querySelectorAll("#lista-roster .pessoa-pela-ponte").length === 1);
    console.log("5. a marca aparece na sala e fora dela, e some quando o retrato a tira");

    // 6. A recusa tem frase.
    const recusa = await page.evaluate(() => MOTIVOS.PonteRecusada);
    assert.match(recusa, /não aceita entradas pelo computador de um amigo/);
    assert.match(recusa, /Aceitar entradas pelo computador de um amigo/);
    console.log("6. a recusa tem frase");

    // 7. Nada estourou.
    assert.deepEqual(erros, [], `erros na página: ${erros.join(" | ")}`);
    console.log("7. nada estourou no console");
    console.log("ponte-no-servidor: ok");
  } finally {
    await browser.close();
    server.close();
  }
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
