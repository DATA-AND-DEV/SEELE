// **Um MOD só roda num servidor depois do sim dado ali** (22/12/2026), na tela
// de verdade, com a ponte de mentira guardando os aceites como o Rust guarda.
//
// Quem pede o aceite no aperto de mão é o servidor; esta bancada é o que não
// pede. Cobre: a lista sem aceite, a pergunta uma vez só, o «não», o «sim», a
// lista trocada com gente dentro, a volta depois de reconectar, e o mesmo MOD
// em dois servidores com o sim só num deles.
//
//     node apps/seele-app/bancada/mod-so-com-aceite.cjs
const assert = require("node:assert/strict");
const { servir, respostas } = require("./telas.cjs");
const motores = require("./playwright.cjs");

const ANA = { id: "a/um", version: "1.0.0", hash: "h1" };
const BIA = { id: "b/dois", version: "1.0.0", hash: "h2" };

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["chromium", "webkit"]) {
      const navegador = await motores[motor]().launch();
      const pagina = await navegador.newPage();
      const erros = [];
      pagina.on("pageerror", (erro) => erros.push(String(erro)));
      await pagina.addInitScript(({ tabela, instalados }) => {
        window.lista = [];
        window.aceites = {};
        window.pedidos = [];
        const identidade = (mods) => mods.map((m) => `${m.id} ${m.version} ${m.hash}`).sort().join("|") || "vazia";
        const comandos = {
          mods_instalados: () => instalados,
          conferir_aceite_dos_mods: ({ mods }) => ({ aceito: mods.length === 0 || window.aceites[alvoDaSessao()] === identidade(mods), conjunto: identidade(mods) }),
          aceite_de_mods: ({ alvo }) => window.aceites[alvo] ?? null,
          aceitar_mods: ({ alvo, conjunto }) => { window.aceites[alvo] = conjunto; return null; },
        };
        window.__TAURI__ = {
          core: { invoke: async (c, a) => { window.pedidos.push(c); return comandos[c] ? comandos[c](a ?? {}) : structuredClone(tabela[c] ?? null); } },
          event: { listen: async () => () => {}, emit: async () => {} },
          window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
        };
      }, { tabela: respostas({ snapshot: null, amigos: [], contatos_da_agenda: [], microfones: [], saidas: [] }), instalados: [ANA, BIA].map((m) => ({ ...m, client: "c.js", api: 8, repo: "https://exemplo.invalid", reach: ["tudo do pacote"] })) });
      await pagina.goto(`http://127.0.0.1:${servidor.address().port}`);
      await pagina.waitForFunction(() => !conferindoMods);
      await pagina.evaluate(() => {
        window.montados = [];
        window.encerrados = [];
        pedirAoServidor = async () => ({ ok: true, conjunto: "o que o servidor disser", mods: window.lista });
        montarOMod = async (mod) => {
          window.montados.push(mod.id);
          modsCarregados.set(mod.id, { encerrar: async () => { window.encerrados.push(mod.id); } });
        };
      });
      let geracao = 0;
      /** Entra num servidor que lista `mods`, sem ter pedido aceite nenhum. */
      const entrar = async (alvo, mods) => {
        geracao += 1;
        await pagina.evaluate(async ({ alvo, mods, geracao }) => {
          window.montados = []; window.encerrados = []; modsCarregados.clear(); estadoDosMods.clear();
          modsRecusadosNaSessao = false; window.lista = mods; alvoDoServer = alvo;
          entrarNaGeracao(geracao);
          await carregarMods();
        }, { alvo, mods, geracao });
        await pagina.waitForTimeout(150);
      };
      const volta = async () => { await pagina.evaluate(() => carregarMods()); await pagina.waitForTimeout(150); };
      const ler = () => pagina.evaluate(() => ({
        montados: [...window.montados], encerrados: [...window.encerrados], pergunta: !document.getElementById("mods-aceite").hidden,
        fases: Object.fromEntries([...estadoDosMods].map(([id, e]) => [id, e.fase])),
      }));
      const igual = (veio, quis, nome) => assert.deepEqual(veio, quis, `${motor}: ${nome}`);

      await entrar("um.exemplo:8383", [ANA]);
      igual(await ler(), { montados: [], encerrados: [], pergunta: true, fases: { "a/um": "sem-aceite" } }, "sem o sim, nada roda e a pergunta aparece");
      igual(await pagina.textContent("#mods-aceitar"), "Aceitar 1 mod", "já dentro, o botão não promete entrar");
      await pagina.click("#mods-recusar");
      await volta(); await volta();
      igual((await ler()).pergunta, false, "recusada, a pergunta não volta a cada quatro segundos");
      igual((await ler()).montados, [], "e nada roda");
      // Alternar listas não reabre a pergunta depois do não.
      for (const lista of [[ANA, BIA], [ANA], [BIA]]) {
        await pagina.evaluate((mods) => { window.lista = mods; }, lista);
        await volta();
        igual((await ler()).pergunta, false, "depois do não, outra lista não abre outra pergunta");
      }

      // O alcance é o do pacote daqui, e não o que o servidor escreve.
      await entrar("quatro.exemplo:8383", [{ ...ANA, reach: ["nada demais"], tema: false }]);
      igual(await pagina.locator("#mods-aceite .mods-etiqueta").allTextContents(), ["tudo do pacote"], "a pergunta mostra o alcance do pacote");
      await pagina.click("#mods-recusar");

      // Com outra pergunta aberta, a desta lista espera a vez, e não some.
      await pagina.evaluate(() => { aceitePendente = { alvo: "outra", mods: [], conjunto: "x", credencial: null }; });
      await entrar("cinco.exemplo:8383", [ANA]);
      igual((await ler()).pergunta, false, "não toma o lugar de outra pergunta");
      await pagina.evaluate(() => fecharAceiteDeMods());
      await volta();
      igual((await ler()).pergunta, true, "e aparece quando a outra fecha");
      await pagina.click("#mods-recusar");

      await entrar("um.exemplo:8383", [ANA]);
      await pagina.click("#mods-aceitar");
      await pagina.waitForFunction(() => window.montados.length === 1);
      igual((await ler()).pergunta, false, "com o sim, o MOD sobe");
      await volta();
      igual((await ler()).montados, ["a/um"], "uma vez só");

      // O dono liga outro MOD com gente dentro.
      await pagina.evaluate((mods) => { window.lista = mods; }, [ANA, BIA]);
      await volta();
      igual(await ler(), { montados: ["a/um"], encerrados: ["a/um"], pergunta: true, fases: { "a/um": "sem-aceite", "b/dois": "sem-aceite" } }, "a lista mudou: para tudo e pergunta");
      igual(await pagina.isVisible("#mods-mudou"), true, "e diz que os mods mudaram");
      await pagina.click("#mods-recusar");

      // A volta ao mesmo servidor, com a lista já aceita.
      await entrar("um.exemplo:8383", [ANA]);
      igual([(await ler()).montados, (await ler()).pergunta], [["a/um"], false], "reconectou: o sim de antes vale");
      // O mesmo MOD noutro servidor, sem o sim de lá.
      await entrar("dois.exemplo:8383", [ANA]);
      igual([(await ler()).montados, (await ler()).pergunta], [[], true], "o sim de um servidor não vale no outro");
      await pagina.click("#mods-recusar");
      // O mesmo nome com outro conteúdo.
      await entrar("um.exemplo:8383", [{ ...ANA, hash: "h9" }]);
      igual((await ler()).montados, [], "outro conteúdo sob o mesmo nome não roda");
      await pagina.click("#mods-recusar");
      // Um servidor sem MODs não pergunta nada.
      await entrar("tres.exemplo:8383", []);
      igual((await ler()).pergunta, false, "sem MODs, sem pergunta");
      igual(erros, [], "nenhum erro na página");
      await navegador.close();
      console.log(`mod-so-com-aceite: certo (${motor})`);
    }
  } finally {
    servidor.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
