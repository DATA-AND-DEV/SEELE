// **O aviso de versão nova ao abrir** (2.0.9; `ui/aviso-de-versao.js`).
//
// A página de verdade com um Rust de mentira. O que o Rust decide (a hora, a
// versão válida, o que já foi fechado) está em `src/atualizador.rs`; aqui, o
// que a tela faz com a resposta:
//
// 1. há versão nova: o aviso acima de «Meus servidores», com e sem servidores,
//    o ponto e o nome nos Ajustes; nada foi baixado nem procurado pelo botão;
// 2. não há, sem rede, ou o Rust falha: nada aparece, e nada é dito;
// 3. em chamada, ou com o servidor desta máquina no ar: só o ponto; livre, o
//    aviso aparece sozinho; e nunca enquanto a pessoa escreve na entrada;
// 4. fechado: some, é guardado com a versão, e o ponto continua;
// 5. VER O QUE MUDOU manda só o número; o endereço é do Rust;
// 6. ATUALIZAR abre a seção com a versão já procurada, um botão principal só, e
//    o foco em «Instalar e reabrir». Instalar continua sendo outro aperto;
// 7. o ajuste: desligar tira o aviso e o ponto; a frase da turma beta;
// 8. a hora: o que já se sabia ao abrir, a pergunta depois, e de hora em hora;
// 9. cabe em 1440, 1024 e 720 de largura, com 4,5:1 nos dois temas;
// 10. na página do navegador e no celular, nada disto existe.
//
// Rodar:  PLAYWRIGHT=<node_modules/playwright> node apps/seele-app/bancada/aviso-de-versao.cjs [--webkit] [--capturas=<pasta>]

"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const motores = require("./playwright.cjs");

const NOVA = { versao: "2.1.0", instalada: "2.0.9", aviso_fechado: false };
const ACHADA = { versao: "2.1.0", instalada: "2.0.9", notas: null, fronteira: { tipo: "mesma", linha: "2" }, pede_aviso: false, adiada: false };
const CASA = { alvo: "casa.exemplo:8383", endereco: "casa.exemplo:8383", nome: "Casa do Lago", visto_em: 1_800_000_000 };

/** O Rust de mentira: responde pela tabela e anota tudo. */
function ponte({ tabela, estado, celular }) {
  if (celular) new MutationObserver((_, o) => { if (document.documentElement) { document.documentElement.dataset.casca = "celular"; o.disconnect(); } }).observe(document, { childList: true });
  window.banca = { chamadas: [], estado };
  const deles = {
    novidade_ao_abrir: () => { if (banca.estado.falha) throw new Error("sem rede"); return banca.estado.ligado ? banca.estado.novidade : null; },
    procurar_atualizacao: () => banca.estado.achada,
    procurar_atualizacao_ao_abrir: ({ procurar }) => {
      if (procurar !== null) banca.estado.ligado = procurar;
      return { ligado: banca.estado.ligado, canal_beta: banca.estado.beta };
    },
    meu_servidor: () => banca.estado.meu,
    sessoes: () => banca.estado.sessoes,
  };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => {
      banca.chamadas.push([cmd, JSON.parse(JSON.stringify(args ?? null))]);
      if (Object.hasOwn(deles, cmd)) return structuredClone(deles[cmd](args));
      return Object.hasOwn(tabela, cmd) ? structuredClone(tabela[cmd]) : null;
    } },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
  };
}

(async () => {
  const noWebkit = process.argv.includes("--webkit");
  const pasta = process.argv.find((a) => a.startsWith("--capturas="))?.slice(11);
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await motores[noWebkit ? "webkit" : "chromium"]().launch({ headless: true });
  const url = `http://127.0.0.1:${servidor.address().port}/`;

  async function abrir(estado = {}, { servidores = true, tema = "claro", largura = 1440, altura = 900, celular = false, semTauri = false } = {}) {
    const pagina = await navegador.newPage({ viewport: { width: largura, height: altura }, colorScheme: tema === "claro" ? "light" : "dark" });
    pagina.setDefaultTimeout(8000);
    const erros = [];
    pagina.on("pageerror", (e) => erros.push(e.message));
    await pagina.clock.install();
    if (!semTauri) {
      await pagina.addInitScript(ponte, {
        tabela: { ...respostas({ snapshot: null, tema_da_janela: tema }), conhecidos: servidores ? [CASA] : [], servidores: [], microfones: [], saidas: [], amigos: [] }, celular,
        estado: { novidade: NOVA, achada: ACHADA, ligado: true, beta: false, meu: null, sessoes: null, falha: false, ...estado },
      });
    }
    await pagina.goto(url);
    await pagina.clock.runFor(1500);
    await pagina.waitForTimeout(150);
    return { pagina, erros, passar: async (ms) => { await pagina.clock.runFor(ms); await pagina.waitForTimeout(80); } };
  }
  const olhar = (pagina) => pagina.evaluate(() => {
    const vis = (no) => Boolean(no?.checkVisibility());
    const aviso = document.getElementById("aviso-versao"), ajustes = document.getElementById("botao-server");
    return {
      aviso: vis(aviso) ? aviso.querySelector("h2").textContent : null,
      ponto: ajustes.hasAttribute("data-versao-nova") && getComputedStyle(ajustes, "::after").width === "10px",
      nome: ajustes.getAttribute("aria-label"),
    };
  });
  const chamadas = (pagina, cmd) => pagina.evaluate((cmd) => banca.chamadas.filter(([c]) => c === cmd).map(([, a]) => a), cmd);
  const MARCADO = { ponto: true, nome: "Ajustes, há versão nova" };
  const COM_AVISO = { aviso: "Há uma versão nova: SEELE 2.1.0", ...MARCADO };
  const SO_O_PONTO = { aviso: null, ...MARCADO };
  const NADA = { aviso: null, ponto: false, nome: "Ajustes" };
  const caso = async (nome, fn) => { await fn(); console.log("  ok", nome); };

  try {
    await caso("há versão nova, com e sem servidores", async () => {
      for (const servidores of [true, false]) {
        const { pagina, erros } = await abrir({}, { servidores });
        assert.deepEqual(await olhar(pagina), COM_AVISO, `servidores: ${servidores}`);
        const lugar = await pagina.evaluate(() => {
          const topo = (s) => document.querySelector(s).getBoundingClientRect();
          const coluna = document.querySelector("#tela-boot .boot-esq");
          return { primeiro: coluna.firstElementChild.id, acima: topo("#aviso-versao").bottom <= topo("#tela-boot .boot-painel-cabeca").top,
            foco: document.getElementById("aviso-versao").contains(document.activeElement) };
        });
        assert.deepEqual(lugar, { primeiro: "aviso-versao", acima: true, foco: false });
        for (const cmd of ["procurar_atualizacao", "instalar_atualizacao"]) assert.deepEqual(await chamadas(pagina, cmd), [], `${cmd} sem ninguém pedir`);
        assert.deepEqual(erros, []);
        await pagina.close();
      }
    });

    await caso("não há, o Rust falha ou o ajuste está desligado: nada aparece", async () => {
      for (const estado of [{ novidade: null }, { falha: true }, { ligado: false }]) {
        const { pagina, erros, passar } = await abrir(estado);
        await passar(6000);
        assert.deepEqual(await olhar(pagina), NADA, JSON.stringify(estado));
        assert.equal(await pagina.evaluate(() => document.getElementById("boot-erro").checkVisibility()), false);
        assert.deepEqual(erros, []);
        await pagina.close();
      }
    });

    await caso("em chamada ou hospedando, o aviso espera; livre, aparece", async () => {
      const voz = [{ carimbo: { sessao: 1, geracao: 1 }, endereco: "casa.exemplo:8383", nome: "Casa do Lago", na_vista: false, foco_de_voz: true, na_sala_de_voz: "Sala", onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false }];
      for (const ocupado of [{ sessoes: voz }, { meu: { alvo: "127.0.0.1:8383", nome: "Meu" } }]) {
        const { pagina, passar } = await abrir(ocupado);
        await passar(6000);
        assert.deepEqual(await olhar(pagina), SO_O_PONTO, JSON.stringify(Object.keys(ocupado)));
        await pagina.evaluate(() => Object.assign(banca.estado, { sessoes: null, meu: null }));
        await pagina.evaluate(() => { if (typeof origemDoPainel !== "undefined") desenharOPainelDaChamada(null, null); });
        await passar(5100);
        assert.deepEqual(await olhar(pagina), COM_AVISO, "livre, o aviso não apareceu");
        await pagina.close();
      }
      const { pagina, passar } = await abrir({ novidade: null });
      await pagina.locator("#tela-boot .inicio-conectar input").first().focus();
      await pagina.evaluate((nova) => { banca.estado.novidade = nova; }, NOVA);
      await passar(6000);
      assert.deepEqual(await olhar(pagina), SO_O_PONTO, "o aviso empurrou o campo em que a pessoa escreve");
      await pagina.evaluate(() => document.activeElement.blur());
      await passar(5100);
      assert.deepEqual(await olhar(pagina), COM_AVISO);
      await pagina.close();
    });

    await caso("fechar, ver o que mudou, e o que já tinha sido fechado", async () => {
      const { pagina, passar } = await abrir();
      await pagina.getByRole("button", { name: "Ver o que mudou" }).click();
      assert.deepEqual(await chamadas(pagina, "ver_o_que_mudou"), [{ versao: "2.1.0" }]);
      assert.deepEqual(await chamadas(pagina, "abrir_no_navegador"), []);
      await pagina.getByRole("button", { name: "Fechar este aviso" }).click();
      assert.deepEqual(await olhar(pagina), SO_O_PONTO);
      assert.deepEqual(await chamadas(pagina, "fechar_aviso_de_atualizacao"), [{ versao: "2.1.0" }]);
      assert.notEqual(await pagina.evaluate(() => document.activeElement.tagName), "BODY", "o foco se perdeu");
      await passar(10_000);
      assert.deepEqual(await olhar(pagina), SO_O_PONTO, "o aviso fechado voltou na mesma janela");
      await pagina.close();
      const outra = await abrir({ novidade: { ...NOVA, aviso_fechado: true } });
      await outra.passar(6000);
      assert.deepEqual(await olhar(outra.pagina), SO_O_PONTO);
      await outra.pagina.close();
    });

    await caso("Atualizar: a versão já procurada, o foco em instalar, e nada instalado", async () => {
      const { pagina, passar, erros } = await abrir();
      if (pasta) await pagina.screenshot({ path: path.join(pasta, "inicio.png") });
      await pagina.getByRole("button", { name: "Atualizar", exact: true }).click();
      await passar(600);
      const v = await pagina.evaluate(() => ({
        secao: document.querySelector('.server-secao[aria-current="true"]')?.id, selo: document.querySelector("#secao-atualizacao .aviso-versao-selo")?.textContent,
        foco: document.activeElement.id, estado: document.getElementById("atualizacao-estado").textContent,
        principais: [...document.querySelectorAll("#painel-atualizacao button.botao")].filter((b) => b.checkVisibility()).map((b) => b.id),
      }));
      assert.deepEqual(v, { secao: "secao-atualizacao", selo: "Nova", foco: "atualizacao-instalar", estado: "Nova versão disponível: 2.1.0 (você tem a 2.0.9).", principais: ["atualizacao-instalar"] });
      assert.equal((await chamadas(pagina, "procurar_atualizacao")).length, 1);
      assert.deepEqual(await chamadas(pagina, "instalar_atualizacao"), []);
      if (pasta) await pagina.screenshot({ path: path.join(pasta, "ajustes.png") });

      // O ajuste, na mesma seção.
      const caixa = pagina.getByRole("checkbox", { name: "Procurar atualizações ao abrir" });
      assert.equal(await caixa.isChecked(), true);
      assert.match(await pagina.locator("#procurar-ao-abrir-nota").innerText(), /pergunta ao GitHub.*Não envia sua conta, servidores ou conversas\./);
      await caixa.click();
      await passar(100);
      assert.equal(await caixa.isChecked(), false);
      assert.deepEqual(await olhar(pagina), NADA, "desligado, a marca ficou");
      await caixa.click();
      await passar(100);
      assert.equal((await olhar(pagina)).ponto, true);
      assert.deepEqual(erros, []);
      await pagina.close();
    });

    await caso("sem versão nova, procurar é o botão principal; a frase da turma beta", async () => {
      const { pagina, passar } = await abrir({ novidade: null, achada: null, beta: true });
      await pagina.evaluate(async () => { await abrirServer("tela-boot"); abrirSecao("secao-atualizacao"); });
      await passar(300);
      assert.deepEqual(await chamadas(pagina, "procurar_atualizacao"), [], "a seção procurou sozinha sem haver novidade");
      assert.deepEqual(await pagina.evaluate(() => [...document.querySelectorAll("#painel-atualizacao button.botao")].filter((b) => b.checkVisibility()).map((b) => b.id)), ["atualizacao-procurar"]);
      const nota = await pagina.locator("#procurar-ao-abrir-nota").innerText();
      assert.match(nota, /turma beta.*consulta a conta do SEELE/);
      assert.doesNotMatch(nota, /Não envia sua conta/);
      await pagina.close();
    });

    await caso("a hora: o que se sabia, a pergunta cinco segundos depois, e de hora em hora", async () => {
      const { pagina, passar } = await abrir();
      const momentos = async () => (await chamadas(pagina, "novidade_ao_abrir")).map((a) => a.momento);
      assert.deepEqual(await momentos(), ["conhecida"]);
      await passar(4000);
      assert.deepEqual(await momentos(), ["conhecida", "ao_abrir"]);
      // Um salto, e não uma hora de tiques: cada relógio vencido toca uma vez.
      await pagina.clock.fastForward(60 * 60 * 1000);
      await passar(100);
      assert.deepEqual(await momentos(), ["conhecida", "ao_abrir", "aberto"]);
      await pagina.close();
    });

    await caso("cabe e se lê, em três larguras e dois temas", async () => {
      for (const [largura, altura] of [[1440, 900], [1024, 768], [720, 480]]) for (const tema of ["claro", "escuro"]) {
        const { pagina } = await abrir({}, { largura, altura, tema });
        const m = await pagina.evaluate(() => {
          const rgba = (c) => { const n = (c.match(/[\d.]+/g) || []).map(Number); return c.startsWith("color(srgb") ? n.map((v, i) => (i < 3 ? v * 255 : v)) : n; };
          const lum = (c) => rgba(c).slice(0, 3).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }).reduce((t, v, i) => t + v * [0.2126, 0.7152, 0.0722][i], 0);
          const nos = [...document.querySelectorAll("#aviso-versao h2, #aviso-versao p, #aviso-versao button")];
          return nos.map((no) => {
            let f = no;
            while (f && rgba(getComputedStyle(f).backgroundColor).length === 4 && rgba(getComputedStyle(f).backgroundColor)[3] < 0.99) f = f.parentElement;
            const [x, y] = [lum(getComputedStyle(no).color), lum(getComputedStyle(f).backgroundColor)].sort((a, b) => b - a), r = no.getBoundingClientRect();
            return { no: no.textContent, razao: Number(((x + 0.05) / (y + 0.05)).toFixed(2)), cabe: r.left >= 0 && r.right <= innerWidth && no.scrollWidth <= no.clientWidth + 1, alto: no.tagName !== "BUTTON" || r.height >= 36 };
          });
        });
        assert.equal(m.length, 5);
        assert.deepEqual(m.filter((x) => x.razao < 4.5 || !x.cabe || !x.alto), [], `${largura} × ${altura}, ${tema}`);
        assert.ok(await pagina.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        if (pasta) await pagina.screenshot({ path: path.join(pasta, `inicio-${largura}-${tema}.png`) });
        await pagina.close();
      }
    });

    await caso("no celular e no navegador, nada", async () => {
      for (const opcoes of [{ celular: true, largura: 390, altura: 844 }, { semTauri: true }]) {
        const { pagina, passar } = await abrir({}, opcoes);
        await passar(6000);
        assert.deepEqual(await pagina.evaluate(() => [Boolean(document.getElementById("aviso-versao")), Boolean(document.getElementById("procurar-ao-abrir")), document.querySelectorAll("[data-versao-nova]").length]), [false, false, 0], JSON.stringify(opcoes));
        await pagina.close();
      }
    });
  } finally {
    await navegador.close();
    servidor.close();
  }
  console.log(`aviso-de-versao (${noWebkit ? "webkit" : "chromium"}): tudo certo`);
})().then(() => process.exit(0), (erro) => { console.error(erro); process.exit(1); });
