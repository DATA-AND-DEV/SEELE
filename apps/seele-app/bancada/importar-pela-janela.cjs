// **O importador na casca: o portão, a tela do aceite e a janela do código do
// robô** (API 9, poder `importar`; plano do importador do Discord, §4).
//
// A casca roda no navegador, com a ponte do Tauri simulada (`invoke` anota cada
// chamada e responde o que a bancada combinou). Só o que está do outro lado da
// ponte é de mentira: `atenderOMod`, `podePedir`, as duas janelas, o teclado e
// o bilhete de gesto são os de verdade.
//
// O que se prova:
//
//  1. o portão: um MOD da 9 sem o poder `importar`, e um da 8 com ele, pedem
//     `importar-dono` e recebem `tipo-desconhecido`, sem `invoke` nenhum;
//  2. `importar-dono` com o poder chama `importar_dono` com geração, id e
//     carimbo, e o MOD recebe `{ dono, cego }`;
//  3. a tela do aceite: o título com o id do MOD, as origens do manifesto (e
//     não as que o MOD mandaria), o aviso de que mensagens antigas não avisam
//     ninguém à vista sem rolar, e o foco em «Agora não»; ACEITAR grava
//     `decisao: "aceito"` e o MOD recebe `{ aceito: true }`;
//  4. com o aceite guardado, `importar-aceite` não abre tela nenhuma;
//  5. Esc recusa: grava `decisao: "recusado"`, o MOD recebe `recusado`; a tela
//     só reabre de dentro de um clique (`fora-de-um-clique` sem ele);
//  6. clicar no véu não responde nada;
//  7. a falha do Rust ao aceitar aparece na tela, em frase, e a tela fica;
//  8. a janela da chave: sem aceite, `sem-aceite` e nenhuma janela; com ele, o
//     título e a explicação do MOD entram como texto (a marcação não vira nó),
//     a garantia do SEELE está lá, GUARDAR manda o valor a
//     `importar_chave_guardar`, o MOD recebe `{ guardada: true }`, e **o valor
//     não aparece em nada que vai ao MOD, ao `registrar_da_janela` ou ao
//     `console`**; o campo se esvazia;
//  9. campo vazio ou com espaço: a frase, e nenhum `invoke`; CANCELAR e apertar
//     fora da janela → `null`, sem `invoke`;
// 10. a falha do Rust ao guardar aparece na janela, sem o valor no registro;
// 11. com uma janela aberta, outra é `ocupado`; o MOD que sai fecha a dele;
// 12. `buscar`: só https (`fora-das-origens` sem `invoke`), os argumentos
//     nomeados, e uma resposta acima de 192 KiB é `grande-demais`;
// 13. cargo, canal, pessoa, histórico e anexo: os argumentos com os nomes do
//     contrato, e a forma errada é `valor-invalido` sem `invoke`;
// 14. o estado por chave: chave fora da regra e texto acima de 8 KiB recusados
//     sem `invoke`; o lido volta como texto;
// 15. a recusa do Rust chega ao MOD pelo nome; um nome fora da lista, como
//     `falhou`.
//
//   PLAYWRIGHT=/caminho/para/node_modules/playwright node apps/seele-app/bancada/importar-pela-janela.cjs

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const engines = require("./playwright.cjs");

/** O que falhou, por motor e caso: um caso que falha não esconde os outros. */
const falhas = [];
async function caso(motor, numero, prova) {
  try {
    await prova();
  } catch (erro) {
    falhas.push(`${motor} · caso ${numero}: ${String(erro.message).trim().split(/\n+/).join(" ⏎ ")}`);
  }
}

/** O código de robô de mentira: nunca pode sair da janela, a não ser para o Rust. */
const SEGREDO = "MTEyNDU2Nzg5MDEyMzQ1Njc4.GsEgReDo.nUnCaSaIdAjAnElA_x9";

(async () => {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  try {
    for (const motor of ["chromium", "webkit"]) {
      const navegador = await engines[motor]().launch({ headless: true });
      try {
        const pagina = await navegador.newPage({ viewport: { width: 1400, height: 900 } });
        const erros = [];
        const noConsole = [];
        pagina.on("pageerror", (e) => erros.push(e.message));
        pagina.on("console", (m) => noConsole.push(m.text()));
        await pagina.addInitScript((tabela) => {
          window.table = tabela;
          window.chamadas = [];
          window.ouvintes = [];
          window.__TAURI__ = {
            core: { invoke: async (cmd, args) => {
              chamadas.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) });
              const r = table[cmd];
              return typeof r === "function" ? r(args) : (r ?? null);
            } },
            event: { listen: async (nome, fn) => { ouvintes.push({ nome, fn }); return () => {}; } },
            window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
          };
        }, respostas({
          snapshot: null, amigos: [], contatos_da_agenda: [], microfones: [], saidas: [],
          pacotes_no_cache: [], aceites_de_mods: [], plataforma: "macos", maquinas_aceitas: [],
        }));
        await pagina.goto(`http://127.0.0.1:${servidor.address().port}`);
        await pagina.waitForFunction(() => !conferindoMods);

        await pagina.evaluate((r) => {
          table.snapshot = r;
          $("tela-boot").hidden = true;
          $("tela-sessao").hidden = false;
          desenhar(r);
          pedirAoServidor = async () => ({ ok: true, conjunto: "conj-1", mods: [] });
          entrarNaGeracao(1);
        }, retrato());
        await pagina.waitForFunction(() => !conferindoMods);

        await pagina.evaluate(() => {
          porNaVista({ sessao: 1, geracao: 1 });
          window.entregues = [];
          const levantar = (mod) => {
            const instancia = new InstanciaDeMod(mod.id, mod.hash, geracaoDaSessao, {
              pedirEncerramento() {},
              async encerrou() { return true; },
              entregar(m) { entregues.push({ mod: mod.id, ...JSON.parse(JSON.stringify(m)) }); },
            });
            instancia.estado = ESTADOS_DE_MOD.ativa;
            modsCarregados.set(mod.id, instancia);
            return { mod, instancia };
          };
          const origens = ["discord.com", "cdn.discordapp.com", "media.discordapp.net"];
          window.imp = levantar({ id: "seele/importar-do-discord", hash: "h-imp", api: 9, poderes: ["importar"], origens });
          window.semPoder = levantar({ id: "x/sem-poder", hash: "h-sem", api: 9, poderes: [] });
          window.antigo = levantar({ id: "x/antigo", hash: "h-ant", api: 8, poderes: ["importar"], origens });
          let n = 0;
          // O que o prelúdio posta, entregue ao roteador de verdade; a promessa
          // é a da resposta, que pode esperar uma janela.
          window.pedir = async (quem, mensagem) => {
            const numero = ++n;
            await atenderOMod(quem.mod, quem.instancia, { ...mensagem, n: numero });
            return entregues.find((m) => m.tipo === "resposta" && m.n === numero && m.mod === quem.mod.id) ?? null;
          };
          // Um pedido que fica em voo (a janela aberta): a resposta vem depois.
          window.emVoo = (quem, mensagem) => { window.respostaEmVoo = pedir(quem, mensagem); };
          window.doImportador = () => chamadas.filter((c) => c.cmd.startsWith("importar_"));
          window.aceito = false;
          table.importar_aceite = (args) => {
            if (args?.decisao === "aceito") aceito = true;
            return { aceito };
          };
          table.importar_dono = () => ({ dono: true, cego: false });
          table.importar_chave_guardar = () => null;
          const catalogo = [imp, semPoder, antigo].map(({ mod }) => ({ id: mod.id, version: "1.0.0", hash: mod.hash, plataformas: ["app"] }));
          table.mods_instalados = [imp, semPoder, antigo].map(({ mod }) => ({ id: mod.id, hash: mod.hash, client: true, poderes: mod.poderes, origens: mod.origens ?? [] }));
          pedirAoServidor = async () => ({ ok: true, conjunto: "conj-1", mods: catalogo });
        });

        const visivel = (id) => pagina.evaluate((id) => !$(id).hidden, id);
        const quantos = () => pagina.evaluate(() => doImportador().length);
        const esperarAberta = (id) => pagina.waitForFunction((id) => !$(id).hidden, id, { timeout: 3000 });
        const resposta = () => pagina.evaluate(() => respostaEmVoo);

        // 1. O portão.
        await caso(motor, "1", async () => {
          const antes = await quantos();
          for (const quem of ["semPoder", "antigo"]) {
            const r = await pagina.evaluate((q) => pedir(window[q], { tipo: "importar-dono" }), quem);
            assert.equal(r?.ok, false, `1 · ${quem} passou: ${JSON.stringify(r)}`);
            assert.equal(r.erro, "tipo-desconhecido", `1 · ${quem}: ${JSON.stringify(r)}`);
          }
          assert.equal(await quantos(), antes, "1 · um MOD sem o poder chegou ao Rust");
        });

        // 2. O dono.
        await caso(motor, "2", async () => {
          const r = await pagina.evaluate(() => pedir(imp, { tipo: "importar-dono" }));
          assert.deepEqual(r?.valor, { dono: true, cego: false }, `2 · ${JSON.stringify(r)}`);
          const args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.equal(args.id, "seele/importar-do-discord", `2 · ${JSON.stringify(args)}`);
          assert.equal(args.geracao, 1, `2 · ${JSON.stringify(args)}`);
          assert.deepEqual(args.carimbo, { sessao: 1, geracao: 1 }, `2 · ${JSON.stringify(args)}`);
        });

        // 3. A tela do aceite, e ACEITAR.
        await caso(motor, "3", async () => {
          await pagina.evaluate(() => emVoo(imp, { tipo: "importar-aceite", origens: ["mal.exemplo"] }));
          await esperarAberta("importar-aceite");
          const tela = await pagina.evaluate(() => ({
            titulo: $("importar-titulo").textContent,
            aviso: $("importar-aviso").textContent,
            corpo: $("importar-corpo").innerText,
            foco: document.activeElement?.id,
          }));
          assert.match(tela.titulo, /seele\/importar-do-discord/, `3 · ${tela.titulo}`);
          assert.match(tela.titulo, /Discord/, `3 · ${tela.titulo}`);
          assert.match(tela.aviso, /cargos, canais e mensagens antigas/, `3 · ${tela.aviso}`);
          assert.match(tela.aviso, /sem avisar ninguém/, `3 · ${tela.aviso}`);
          assert.match(tela.corpo, /discord\.com, cdn\.discordapp\.com, media\.discordapp\.net/, `3 · ${tela.corpo}`);
          assert.doesNotMatch(tela.corpo, /mal\.exemplo/, `3 · a tela leu as origens da mensagem do MOD: ${tela.corpo}`);
          assert.match(tela.corpo, /só neste computador/, `3 · ${tela.corpo}`);
          assert.match(tela.corpo, /em Mods/, `3 · ${tela.corpo}`);
          assert.equal(tela.foco, "importar-agora-nao", `3 · o foco nasceu em ${tela.foco}`);
          // O aviso está à vista, sem rolar.
          const caixa = await pagina.locator("#importar-aviso").boundingBox();
          assert.ok(caixa && caixa.y >= 0 && caixa.y + caixa.height <= 900, `3 · o aviso está fora da vista: ${JSON.stringify(caixa)}`);
          await pagina.click("#importar-aceitar");
          const r = await resposta();
          assert.deepEqual(r?.valor, { aceito: true }, `3 · ${JSON.stringify(r)}`);
          const gravou = await pagina.evaluate(() => doImportador().filter((c) => c.cmd === "importar_aceite").at(-1).args);
          assert.equal(gravou.decisao, "aceito", `3 · ${JSON.stringify(gravou)}`);
          assert.equal(await visivel("importar-aceite"), false, "3 · a tela ficou aberta");
        });

        // 4. Já aceito: nenhuma tela.
        await caso(motor, "4", async () => {
          const r = await pagina.evaluate(() => pedir(imp, { tipo: "importar-aceite" }));
          assert.deepEqual(r?.valor, { aceito: true }, `4 · ${JSON.stringify(r)}`);
          assert.equal(await visivel("importar-aceite"), false, "4 · a tela abriu com o aceite guardado");
        });

        // 5. Esc recusa; reabrir só com um clique.
        await caso(motor, "5", async () => {
          await pagina.evaluate(() => { aceito = false; });
          await pagina.evaluate(() => emVoo(imp, { tipo: "importar-aceite" }));
          await esperarAberta("importar-aceite");
          await pagina.keyboard.press("Escape");
          const r = await resposta();
          assert.equal(r?.ok, false, `5 · ${JSON.stringify(r)}`);
          assert.equal(r.erro, "recusado", `5 · ${JSON.stringify(r)}`);
          const gravou = await pagina.evaluate(() => doImportador().filter((c) => c.cmd === "importar_aceite").at(-1).args);
          assert.equal(gravou.decisao, "recusado", `5 · ${JSON.stringify(gravou)}`);
          const sem = await pagina.evaluate(() => pedir(imp, { tipo: "importar-aceite" }));
          assert.equal(sem?.erro, "fora-de-um-clique", `5 · reabriu sem clique: ${JSON.stringify(sem)}`);
          assert.equal(await visivel("importar-aceite"), false, "5 · a tela reabriu sem clique");
          // Com o bilhete de um clique, reabre (e ACEITAR fecha o caso).
          await pagina.evaluate(() => {
            const gesto = emitirGesto(imp.instancia);
            emVoo(imp, { tipo: "importar-aceite", gesto });
          });
          await esperarAberta("importar-aceite");
          await pagina.click("#importar-aceitar");
          assert.deepEqual((await resposta())?.valor, { aceito: true }, "5 · o clique não reabriu a tela");
        });

        // 6. O véu não responde.
        await caso(motor, "6", async () => {
          await pagina.evaluate(() => { aceito = false; imp.instancia.importarPedeClique.aceite = false; });
          await pagina.evaluate(() => emVoo(imp, { tipo: "importar-aceite" }));
          await esperarAberta("importar-aceite");
          const antes = await quantos();
          await pagina.mouse.click(5, 5);
          assert.equal(await visivel("importar-aceite"), true, "6 · o clique no véu fechou a tela");
          assert.equal(await quantos(), antes, "6 · o clique no véu mandou uma resposta");
        });

        // 7. A falha do Rust ao aceitar fica na tela, em frase.
        await caso(motor, "7", async () => {
          await pagina.evaluate(() => {
            table.importar_aceite = (args) => {
              if (args?.decisao === "aceito") throw { Recusado: { motivo: "so-o-dono" } };
              return { aceito: false };
            };
          });
          await pagina.click("#importar-aceitar");
          await pagina.waitForFunction(() => !$("importar-erro").hidden);
          const frase = await pagina.evaluate(() => $("importar-erro").textContent);
          assert.match(frase, /só o dono deste servidor pode importar/, `7 · ${frase}`);
          assert.equal(await visivel("importar-aceite"), true, "7 · a tela fechou na falha");
          // Volta ao normal e aceita, para não deixar a tela aberta.
          await pagina.evaluate(() => {
            table.importar_aceite = (args) => {
              if (args?.decisao === "aceito") aceito = true;
              return { aceito };
            };
          });
          await pagina.click("#importar-aceitar");
          assert.deepEqual((await resposta())?.valor, { aceito: true }, "7 · ACEITAR depois da falha não valeu");
        });

        // 8. A janela da chave: o valor só vai ao Rust.
        await caso(motor, "8", async () => {
          await pagina.evaluate(() => { aceito = false; });
          const sem = await pagina.evaluate(() => pedir(imp, { tipo: "importar-chave-pedir", nome: "discord" }));
          assert.equal(sem?.erro, "sem-aceite", `8 · ${JSON.stringify(sem)}`);
          assert.equal(await visivel("importar-chave"), false, "8 · a janela abriu sem aceite");
          await pagina.evaluate(() => { aceito = true; });
          await pagina.evaluate(() => emVoo(imp, {
            tipo: "importar-chave-pedir",
            nome: "discord",
            titulo: "Cole o <b>token</b> do robô",
            explicacao: "Portal de desenvolvedores › Bot › Reset Token.<img src=x onerror=alert(1)>",
          }));
          await esperarAberta("importar-chave");
          const janela = await pagina.evaluate(() => ({
            titulo: $("importar-chave-titulo").textContent,
            nosNoTitulo: $("importar-chave-titulo").children.length,
            explicacao: $("importar-chave-explicacao").textContent,
            nosNaExplicacao: $("importar-chave-explicacao").children.length,
            garantia: $("importar-chave-garantia").textContent,
            rotulo: $("importar-chave-rotulo").textContent,
            tipo: $("importar-chave-valor").type,
            foco: document.activeElement?.id,
          }));
          assert.equal(janela.titulo, "Cole o <b>token</b> do robô", `8 · ${janela.titulo}`);
          assert.equal(janela.nosNoTitulo + janela.nosNaExplicacao, 0, "8 · o texto do MOD virou marcação");
          assert.match(janela.explicacao, /Reset Token/, `8 · ${janela.explicacao}`);
          assert.match(janela.garantia, /só neste computador/, `8 · ${janela.garantia}`);
          assert.match(janela.garantia, /O mod não vê/, `8 · ${janela.garantia}`);
          assert.match(janela.rotulo, /seele\/importar-do-discord/, `8 · ${janela.rotulo}`);
          assert.equal(janela.tipo, "password", "8 · o campo não é de senha");
          assert.equal(janela.foco, "importar-chave-valor", `8 · o foco nasceu em ${janela.foco}`);
          await pagina.fill("#importar-chave-valor", `  ${SEGREDO}  `);
          await pagina.click("#importar-chave-guardar");
          const r = await resposta();
          assert.deepEqual(r?.valor, { guardada: true }, `8 · ${JSON.stringify(r)}`);
          const guardou = await pagina.evaluate(() => doImportador().filter((c) => c.cmd === "importar_chave_guardar").at(-1).args);
          assert.equal(guardou.valor, SEGREDO, "8 · o valor não foi ao Rust, ou foi sem aparar");
          assert.equal(guardou.nome, "discord", `8 · ${JSON.stringify(guardou.nome)}`);
          assert.equal(await pagina.evaluate(() => $("importar-chave-valor").value), "", "8 · o campo guardou o valor");
          assert.equal(await visivel("importar-chave"), false, "8 · a janela ficou aberta");
          const vazou = await pagina.evaluate((segredo) => ({
            aoMod: entregues.some((m) => JSON.stringify(m).includes(segredo)),
            fora: chamadas.filter((c) => c.cmd !== "importar_chave_guardar").some((c) => JSON.stringify(c).includes(segredo)),
          }), SEGREDO);
          assert.equal(vazou.aoMod, false, "8 · o valor chegou ao MOD");
          assert.equal(vazou.fora, false, "8 · o valor foi a outro comando (o registro, por exemplo)");
          assert.equal(noConsole.some((linha) => linha.includes(SEGREDO)), false, "8 · o valor foi ao console");
        });

        // 9. Vazio, com espaço, e CANCELAR.
        await caso(motor, "9", async () => {
          await pagina.evaluate(() => emVoo(imp, { tipo: "importar-chave-pedir", nome: "discord" }));
          await esperarAberta("importar-chave");
          const antes = await quantos();
          await pagina.click("#importar-chave-guardar");
          assert.match(await pagina.evaluate(() => $("importar-chave-erro").textContent), /Cole o código de acesso/, "9 · vazio sem frase");
          await pagina.fill("#importar-chave-valor", "abc def");
          await pagina.keyboard.press("Enter");
          assert.match(await pagina.evaluate(() => $("importar-chave-erro").textContent), /espaço nem acento/, "9 · espaço sem frase");
          assert.equal(await quantos(), antes, "9 · um valor que não serve foi ao Rust");
          await pagina.click("#importar-chave-cancelar");
          const r = await resposta();
          assert.equal(r?.ok, true, `9 · ${JSON.stringify(r)}`);
          assert.equal(r.valor, null, `9 · CANCELAR não deu null: ${JSON.stringify(r)}`);
          assert.equal(await pagina.evaluate(() => $("importar-chave-valor").value), "", "9 · o campo guardou o texto");
          // Apertar fora da janela da chave é CANCELAR, e o valor não vai ao Rust.
          const guardadas = () => pagina.evaluate(() => doImportador().filter((c) => c.cmd === "importar_chave_guardar").length);
          const guardadasAntes = await guardadas();
          await pagina.evaluate(() => {
            imp.instancia.importarPedeClique.chave = false;
            emVoo(imp, { tipo: "importar-chave-pedir", nome: "discord" });
          });
          await esperarAberta("importar-chave");
          await pagina.fill("#importar-chave-valor", SEGREDO);
          await pagina.mouse.click(5, 5);
          assert.equal((await resposta())?.valor, null, "9 · apertar fora não cancelou");
          assert.equal(await guardadas(), guardadasAntes, "9 · apertar fora mandou o valor ao Rust");
          assert.equal(await pagina.evaluate(() => $("importar-chave-valor").value), "", "9 · o campo guardou o valor depois de apertar fora");
        });

        // 10. A falha do Rust ao guardar: frase, e o valor longe do registro.
        await caso(motor, "10", async () => {
          await pagina.evaluate(() => {
            table.importar_chave_guardar = () => { throw { Recusado: { motivo: "falhou" } }; };
            imp.instancia.importarPedeClique.chave = false;
            emVoo(imp, { tipo: "importar-chave-pedir", nome: "discord" });
          });
          await esperarAberta("importar-chave");
          await pagina.fill("#importar-chave-valor", SEGREDO);
          await pagina.click("#importar-chave-guardar");
          await pagina.waitForFunction(() => !$("importar-chave-erro").hidden);
          assert.match(await pagina.evaluate(() => $("importar-chave-erro").textContent), /não conseguiu guardar/, "10 · sem frase");
          assert.equal(await visivel("importar-chave"), true, "10 · a janela fechou na falha");
          await pagina.keyboard.press("Escape");
          assert.equal((await resposta())?.valor, null, "10 · Esc não cancelou");
          const fora = await pagina.evaluate((segredo) => chamadas
            .filter((c) => c.cmd !== "importar_chave_guardar")
            .some((c) => JSON.stringify(c).includes(segredo)), SEGREDO);
          assert.equal(fora, false, "10 · o valor foi ao registro");
          assert.equal(noConsole.some((linha) => linha.includes(SEGREDO)), false, "10 · o valor foi ao console");
          await pagina.evaluate(() => { table.importar_chave_guardar = () => null; imp.instancia.importarPedeClique.chave = false; });
        });

        // 11. Uma janela por vez; o MOD que sai fecha a dele.
        await caso(motor, "11", async () => {
          await pagina.evaluate(() => emVoo(imp, { tipo: "importar-chave-pedir", nome: "discord" }));
          await esperarAberta("importar-chave");
          const outra = await pagina.evaluate(() => pedir(imp, { tipo: "importar-chave-pedir", nome: "outra" }));
          assert.equal(outra?.erro, "ocupado", `11 · ${JSON.stringify(outra)}`);
          await pagina.evaluate(() => fecharOImportadorDoMod(imp.mod.id));
          assert.equal((await resposta())?.valor, null, "11 · a saída do MOD não acabou a promessa");
          assert.equal(await visivel("importar-chave"), false, "11 · a janela ficou aberta depois da saída do MOD");
          await pagina.evaluate(() => { imp.instancia.importarPedeClique.chave = false; });
        });

        // 12. O buscar.
        await caso(motor, "12", async () => {
          const antes = await quantos();
          const http = await pagina.evaluate(() => pedir(imp, { tipo: "importar-buscar", url: "http://discord.com/api/v10/users/@me/guilds" }));
          assert.equal(http?.erro, "fora-das-origens", `12 · ${JSON.stringify(http)}`);
          assert.equal(await quantos(), antes, "12 · um http foi ao Rust");
          await pagina.evaluate(() => {
            table.importar_buscar = () => ({ status: 200, corpo: "[]", retryAfter: null, restantes: 4, reiniciaEm: 1.5, global: false });
          });
          const ok = await pagina.evaluate(() => pedir(imp, { tipo: "importar-buscar", url: "https://discord.com/api/v10/users/@me/guilds", chave: "discord", esquema: "Bot" }));
          assert.equal(ok?.valor?.status, 200, `12 · ${JSON.stringify(ok)}`);
          const args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.equal(args.url, "https://discord.com/api/v10/users/@me/guilds", `12 · ${JSON.stringify(args)}`);
          assert.equal(args.chave, "discord", `12 · ${JSON.stringify(args)}`);
          assert.equal(args.esquema, "Bot", `12 · ${JSON.stringify(args)}`);
          await pagina.evaluate(() => {
            table.importar_buscar = () => ({ status: 200, corpo: "x".repeat(200 * 1024), retryAfter: null, restantes: 4, reiniciaEm: 1, global: false });
          });
          const grande = await pagina.evaluate(() => pedir(imp, { tipo: "importar-buscar", url: "https://discord.com/api/v10/channels/1/messages?limit=100" }));
          assert.equal(grande?.erro, "grande-demais", `12 · ${JSON.stringify(grande).slice(0, 200)}`);
        });

        // 13. Os verbos, com os nomes do contrato.
        await caso(motor, "13", async () => {
          await pagina.evaluate(() => {
            table.importar_cargo = () => ({ cargo: 7, novo: true });
            table.importar_canal = () => ({ canal: 3, novo: true });
            table.importar_pessoa = () => ({ pessoa: 11, novo: false, figura: "sem" });
            table.importar_historico = () => ({ gravadas: 2, jaEstavam: 0 });
            table.importar_anexo = () => ({ mensagem: 99, novo: true });
          });
          const cargo = await pagina.evaluate(() => pedir(imp, { tipo: "importar-cargo", valor: { origem: "discord:1", nome: "Moderação", concede: ["ReadChannel"], restringe: [], posicao: 2 } }));
          assert.deepEqual(cargo?.valor, { cargo: 7, novo: true }, `13 · ${JSON.stringify(cargo)}`);
          let args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.deepEqual([args.origem, args.nome, args.concede, args.restringe, args.posicao], ["discord:1", "Moderação", ["ReadChannel"], [], 2], `13 · ${JSON.stringify(args)}`);
          const canal = await pagina.evaluate(() => pedir(imp, { tipo: "importar-canal", valor: { origem: "discord:2", nome: "geral", tipo: "texto", leituraExige: 7 } }));
          assert.deepEqual(canal?.valor, { canal: 3, novo: true }, `13 · ${JSON.stringify(canal)}`);
          args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.equal(args.leituraExige, 7, `13 · ${JSON.stringify(args)}`);
          assert.equal(args.escritaExige, null, `13 · ${JSON.stringify(args)}`);
          assert.equal(args.limite, 0, `13 · ${JSON.stringify(args)}`);
          const pessoa = await pagina.evaluate(() => pedir(imp, { tipo: "importar-pessoa", valor: { origem: "discord:u1", nome: "Fulana", figura: "https://cdn.discordapp.com/avatars/u1/a.png" } }));
          assert.deepEqual(pessoa?.valor, { pessoa: 11, novo: false, figura: "sem" }, `13 · ${JSON.stringify(pessoa)}`);
          const mensagens = [
            { origem: "discord:m1", autor: 11, emSegundos: 1700000000, corpo: "oi", cita: null },
            { origem: "discord:m2", autor: 11, emSegundos: 1700000060, corpo: "> Fulana: oi\ntudo bem?", cita: "discord:m1" },
          ];
          const historico = await pagina.evaluate((mensagens) => pedir(imp, { tipo: "importar-historico", valor: { canal: 3, mensagens } }), mensagens);
          assert.deepEqual(historico?.valor, { gravadas: 2, jaEstavam: 0 }, `13 · ${JSON.stringify(historico)}`);
          args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.deepEqual(args.mensagens, mensagens, `13 · ${JSON.stringify(args)}`);
          assert.equal(args.canal, 3, `13 · ${JSON.stringify(args)}`);
          const anexo = await pagina.evaluate((m) => pedir(imp, { tipo: "importar-anexo", valor: { canal: 3, mensagem: m, url: "https://cdn.discordapp.com/attachments/1/2/a.png", nome: "a.png", tipo: "image/png", tamanho: 1234 } }), mensagens[0]);
          assert.deepEqual(anexo?.valor, { mensagem: 99, novo: true }, `13 · ${JSON.stringify(anexo)}`);
          args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.deepEqual(args.mensagem, mensagens[0], `13 · ${JSON.stringify(args)}`);
          // A forma errada não chega ao Rust.
          const antes = await quantos();
          const ruins = await pagina.evaluate(() => Promise.all([
            pedir(imp, { tipo: "importar-canal", valor: { origem: "discord:9", nome: "x", tipo: "forum" } }),
            pedir(imp, { tipo: "importar-cargo", valor: null }),
            pedir(imp, { tipo: "importar-historico", valor: { canal: 3, mensagens: [] } }),
            pedir(imp, { tipo: "importar-historico", valor: { canal: 3, mensagens: [{ origem: "d", autor: "11", emSegundos: 1, corpo: "" }] } }),
          ]));
          for (const r of ruins) assert.equal(r?.erro, "valor-invalido", `13 · ${JSON.stringify(r)}`);
          assert.equal(await quantos(), antes, "13 · uma forma errada foi ao Rust");
        });

        // 14. O estado por chave.
        await caso(motor, "14", async () => {
          await pagina.evaluate(() => {
            table.importar_estado_ler = (args) => (args.chave === "canal-123" ? "456" : null);
            table.importar_estado_gravar = () => null;
          });
          const antes = await quantos();
          const ruim = await pagina.evaluate(() => pedir(imp, { tipo: "importar-estado-ler", chave: "Canal 123" }));
          assert.equal(ruim?.erro, "valor-invalido", `14 · ${JSON.stringify(ruim)}`);
          const grande = await pagina.evaluate(() => pedir(imp, { tipo: "importar-estado-gravar", chave: "escolhas", texto: "é".repeat(4200) }));
          assert.equal(grande?.erro, "grande-demais", `14 · ${JSON.stringify(grande)}`);
          assert.equal(await quantos(), antes, "14 · um estado recusado foi ao Rust");
          const lido = await pagina.evaluate(() => pedir(imp, { tipo: "importar-estado-ler", chave: "canal-123" }));
          assert.equal(lido?.valor, "456", `14 · ${JSON.stringify(lido)}`);
          const gravou = await pagina.evaluate(() => pedir(imp, { tipo: "importar-estado-gravar", chave: "canal-123", texto: "789" }));
          assert.equal(gravou?.ok, true, `14 · ${JSON.stringify(gravou)}`);
          const args = await pagina.evaluate(() => doImportador().at(-1).args);
          assert.deepEqual([args.chave, args.texto], ["canal-123", "789"], `14 · ${JSON.stringify(args)}`);
        });

        // 15. A recusa do Rust pelo nome, e o nome fora da lista como `falhou`.
        await caso(motor, "15", async () => {
          await pagina.evaluate(() => { table.importar_dono = () => { throw { Recusado: { motivo: "so-o-dono" } }; }; });
          const dono = await pagina.evaluate(() => pedir(imp, { tipo: "importar-dono" }));
          assert.equal(dono?.erro, "so-o-dono", `15 · ${JSON.stringify(dono)}`);
          await pagina.evaluate(() => { table.importar_dono = () => { throw { Recusado: { motivo: "um-nome-inventado" } }; }; });
          const outro = await pagina.evaluate(() => pedir(imp, { tipo: "importar-dono" }));
          assert.equal(outro?.erro, "falhou", `15 · ${JSON.stringify(outro)}`);
          await pagina.evaluate(() => { table.importar_cargo = () => { throw { Recusado: { motivo: "cargo-nao-existe" } }; }; });
          const cargo = await pagina.evaluate(() => pedir(imp, { tipo: "importar-cargo", valor: { origem: "discord:5", nome: "x" } }));
          assert.equal(cargo?.erro, "cargo-nao-existe", `15 · ${JSON.stringify(cargo)}`);
        });

        await caso(motor, "página", async () => assert.deepEqual(erros, [], `${motor}: erros na página`));
        console.log(JSON.stringify({ motor, casos: 15, falhas: falhas.filter((f) => f.startsWith(motor)).length }));
        await pagina.close();
      } finally {
        await navegador.close();
      }
    }
  } finally {
    servidor.close();
  }
  if (falhas.length > 0) {
    console.error(`FALHOU:\n${falhas.join("\n")}`);
    process.exitCode = 1;
  }
})().catch((e) => { console.error(e); process.exitCode = 1; });
