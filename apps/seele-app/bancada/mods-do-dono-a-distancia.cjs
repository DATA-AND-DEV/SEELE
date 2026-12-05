// O dono muda os MODs de um servidor remoto pela tela de sempre (2.0.5,
// protocolo 19).
//
// # Por que ela existe
//
// Até a 2.0.4, a gestão de MODs só mexia no servidor que a janela hospeda: o
// dono de um servidor na VPS do SEELE (ou de um `seeled` em outro lugar) lia
// «Só o dono do servidor pode alterar os mods.» — sendo o dono. Agora ele pede
// pelo fio (`definir_mods_do_servidor`), e o servidor busca no catálogo
// assinado.
//
// # O que ela confere
//
// 1. O dono remoto: sem «Só o dono…», com o interruptor aceso, o conjunto de
//    pé é o anunciado pelo servidor (`modsExigidos`), e o SALVAR manda
//    `definir_mods_do_servidor` com o conjunto e a base anunciada (e não
//    `aplicar_conjunto_de_mods`). A confirmação diz que o servidor vai buscar
//    no catálogo. O `Definido` apaga a espera, sem erro.
// 2. A recusa do servidor chega com a frase dela (catálogo fora do ar, e o
//    MOD que não roda num servidor cego, com o nome); o `ConjuntoMudou` troca
//    a base pela atual.
// 3. Quem não é dono continua lendo «Só o dono…», com o interruptor apagado e
//    o «Necessário neste servidor» no lugar dele.
// 4. O dono num servidor anterior ao 19 lê que o servidor precisa atualizar,
//    e o mesmo quando o pedido volta `ServidorPrecisaAtualizar`.
// 5. Quem hospeda segue pelo caminho de sempre (`aplicar_conjunto_de_mods`).
//
// A ponte do Tauri é simulada; o Rust tem os testes dele (`gestao_de`,
// `pedido_remoto` no app; `conjunto_a_distancia` no `seele-server`).
//
//   node apps/seele-app/bancada/mods-do-dono-a-distancia.cjs
const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");

const mod = (id, letra, extra = {}) => ({
  id,
  version: "1.0.0",
  api: 8,
  hash: letra.repeat(64),
  client: null,
  arquivos: [],
  repo: `https://github.com/${id}`,
  reach: [],
  server: false,
  tema: false,
  refused: null,
  enabled: false,
  pinta: false,
  exigencia_vale_na_rede: true,
  ...extra,
});

const ESTILO = mod("seele/estilo", "a", { version: "5.0.1" });
const MULTIPLAYER = mod("seele/multiplayer", "b", { version: "1.1.0" });

/** Desenha a gestão como `gestao`, com o servidor anunciando `exigidos`. */
async function desenharComo(aba, gestao, exigidos = [], identidade = "conjunto-anunciado") {
  await aba.evaluate(async ([gestao, exigidos, identidade]) => {
    window.__tabela.mods_instalados = [
      structuredClone(window.__ESTILO),
      structuredClone(window.__MULTIPLAYER),
    ];
    window.__tabela.estou_hospedando = gestao === "hospedando";
    window.__tabela.gestao_dos_mods = gestao === "hospedando" ? "fora" : gestao;
    modsExigidos.clear();
    for (const [id, hash] of exigidos) modsExigidos.set(id, hash);
    identidadeDoConjuntoExigido = identidade;
    rascunho.clear();
    // O tique de `carregarMods` não tem servidor nesta bancada e anota «não
    // deu para saber quais mods este servidor usa»: não é o que se mede aqui.
    estadoDosMods.delete("");
    document.getElementById("mods-gestao-erro").hidden = true;
    await desenharMods();
  }, [gestao, exigidos, identidade]);
}

/** O que a tela diz e oferece. */
function aTela(aba) {
  return aba.evaluate(() => {
    const linha = (id) => [...document.querySelectorAll("#lista-mods li")]
      .find((li) => li.querySelector(".mods-id")?.textContent === id);
    const botao = (id) => linha(id)?.querySelector("button.botao-fantasma:not([title])");
    const aviso = document.getElementById("mods-sem-hospedar");
    const erro = document.getElementById("mods-gestao-erro");
    return {
      aviso: aviso.hidden ? null : aviso.textContent,
      erro: erro.hidden ? null : erro.textContent,
      barra: !document.getElementById("mods-rascunho").hidden,
      estilo: { botao: botao("seele/estilo")?.textContent ?? null, aceso: botao("seele/estilo")?.disabled === false, texto: linha("seele/estilo")?.textContent ?? "" },
      multiplayer: { botao: botao("seele/multiplayer")?.textContent ?? null, aceso: botao("seele/multiplayer")?.disabled === false, texto: linha("seele/multiplayer")?.textContent ?? "" },
      base: baseDoConjunto,
    };
  });
}

/** Liga o MULTIPLAYER no rascunho e aperta SALVAR e o CONFIRMAR. */
async function ligarESalvar(aba) {
  return aba.evaluate(async () => {
    window.__chamadas.length = 0;
    [...document.querySelectorAll("#lista-mods li")]
      .find((li) => li.querySelector(".mods-id")?.textContent === "seele/multiplayer")
      .querySelector("button.botao-fantasma:not([title])").click();
    await new Promise((ok) => setTimeout(ok, 200));
    await salvarAlteracoes();
    const consequencia = document.getElementById("moderar-consequencia")?.textContent ?? "";
    document.getElementById("moderar-confirmar").click();
    await new Promise((ok) => setTimeout(ok, 300));
    return consequencia;
  });
}

/** O desfecho do servidor, como a ponte o entrega (`seele://event`). */
async function oServidorResponde(aba, desfecho) {
  await aba.evaluate(async (desfecho) => {
    estadoDosMods.delete("");
    modsAoEventoDoConjunto({ payload: { ConjuntoDeMods: desfecho } });
    await new Promise((ok) => setTimeout(ok, 300));
  }, desfecho);
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const s = servir();
  await new Promise((ok) => s.listen(0, "127.0.0.1", ok));
  const nav = await chromium.launch({ headless: true });
  const aba = await nav.newPage({ viewport: { width: 1280, height: 860 } });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 160)));
  try {
    await aba.addInitScript(([tabela, estilo, multiplayer]) => {
      window.__tabela = tabela;
      window.__ESTILO = estilo;
      window.__MULTIPLAYER = multiplayer;
      window.__chamadas = [];
      window.__falha = null;
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            window.__chamadas.push({ cmd, args });
            if (cmd === "definir_mods_do_servidor" && window.__falha) throw window.__falha;
            return Object.hasOwn(window.__tabela, cmd) ? window.__tabela[cmd] : null;
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
      };
    }, [respostas({
      snapshot: retrato(),
      conjunto_exigido_agora: "conjunto-do-banco-daqui",
      servidor_hospedado: null,
      pacotes_no_cache: [],
      aceites_de_mods: [],
    }), ESTILO, MULTIPLAYER]);
    await aba.goto(`http://127.0.0.1:${s.address().port}/`);
    await aba.waitForTimeout(900);

    // ------------------------------------------------- 1. o dono, à distância
    await desenharComo(aba, "remoto", [["seele/estilo", ESTILO.hash]]);
    let tela = await aTela(aba);
    assert.equal(tela.aviso, null, `o dono remoto leu «${tela.aviso}»`);
    assert.equal(tela.barra, true, "a barra do SALVAR não apareceu para o dono remoto");
    assert.equal(tela.estilo.botao, "Desativar", "o ESTILO anunciado pelo servidor não aparece como ligado");
    assert.match(tela.estilo.texto, /Ativo neste servidor/);
    assert.equal(tela.multiplayer.botao, "Ativar");
    assert.equal(tela.multiplayer.aceso, true, "o interruptor do dono remoto está apagado");
    assert.equal(tela.base, "conjunto-anunciado", "a base não é a identidade anunciada pelo servidor");
    const consequencia = await ligarESalvar(aba);
    assert.match(consequencia, /O servidor vai buscar os mods novos no catálogo do SEELE/,
      `a confirmação não diz que o servidor busca no catálogo — diz «${consequencia}»`);
    const chamadas = await aba.evaluate(() => window.__chamadas.map((c) => c.cmd));
    assert.ok(!chamadas.includes("aplicar_conjunto_de_mods"), "o dono remoto gravou no banco daqui");
    const pedido = await aba.evaluate(() => window.__chamadas.find((c) => c.cmd === "definir_mods_do_servidor")?.args);
    assert.ok(pedido, `o SALVAR remoto não pediu ao servidor: ${chamadas.join(", ")}`);
    assert.equal(pedido.base, "conjunto-anunciado");
    assert.deepEqual(
      pedido.ligados.map((m) => m.id).sort(),
      ["seele/estilo", "seele/multiplayer"],
      "o pedido não é o conjunto inteiro",
    );
    tela = await aTela(aba);
    assert.match(tela.erro ?? "", /buscando os mods no catálogo/, "a tela não diz que espera o servidor");
    await oServidorResponde(aba, { Definido: { identidade: "novo" } });
    tela = await aTela(aba);
    assert.equal(tela.erro, null, `depois do Definido a tela diz «${tela.erro}»`);

    // --------------------------------------------------------- 2. as recusas
    await desenharComo(aba, "remoto", []);
    await ligarESalvar(aba);
    await oServidorResponde(aba, { Recusado: { motivo: "CatalogoForaDoAr", mod_id: "seele/multiplayer", atual: "" } });
    tela = await aTela(aba);
    assert.match(tela.erro ?? "", /catálogo de mods não respondeu ao servidor\. Nada foi mudado/,
      `a recusa do catálogo fora do ar não tem a frase — diz «${tela.erro}»`);
    await aba.evaluate(() => descartarORascunho());
    await desenharComo(aba, "remoto", []);
    await ligarESalvar(aba);
    await oServidorResponde(aba, { Recusado: { motivo: "NaoRodaNesteServidor", mod_id: "seele/multiplayer", atual: "" } });
    tela = await aTela(aba);
    assert.match(tela.erro ?? "", /seele\/multiplayer lê as mensagens, e este servidor é cego/,
      `a recusa do servidor cego não diz o MOD — diz «${tela.erro}»`);
    await aba.evaluate(() => descartarORascunho());
    await desenharComo(aba, "remoto", [], "base-velha");
    await ligarESalvar(aba);
    await oServidorResponde(aba, { Recusado: { motivo: "ConjuntoMudou", mod_id: "", atual: "base-nova" } });
    tela = await aTela(aba);
    assert.match(tela.erro ?? "", /O servidor mudou enquanto você editava/);
    assert.equal(tela.base, "base-nova", "o ConjuntoMudou não trocou a base pela atual");
    await aba.evaluate(() => descartarORascunho());

    // -------------------------------------------------- 3. quem não é dono
    await desenharComo(aba, "so-o-dono", [["seele/estilo", ESTILO.hash]]);
    tela = await aTela(aba);
    assert.equal(tela.aviso, "Só o dono do servidor pode alterar os mods.");
    assert.equal(tela.barra, false, "quem não é dono vê a barra do SALVAR");
    assert.equal(tela.multiplayer.aceso, false, "quem não é dono tem o interruptor aceso");
    assert.match(tela.estilo.texto, /Necessário neste servidor/);

    // ------------------------------------------ 4. o servidor que não fala o 19
    await desenharComo(aba, "servidor-precisa-atualizar", []);
    tela = await aTela(aba);
    assert.match(tela.aviso ?? "", /anterior ao SEELE 2\.0\.5.*precisa atualizar/,
      `o dono num servidor antigo leu «${tela.aviso}»`);
    assert.equal(tela.multiplayer.aceso, false);
    // E a frase de sempre volta para quem não é dono.
    await desenharComo(aba, "so-o-dono", []);
    assert.equal((await aTela(aba)).aviso, "Só o dono do servidor pode alterar os mods.");
    // O pedido que volta `ServidorPrecisaAtualizar` (a sessão renegociou).
    await desenharComo(aba, "remoto", []);
    await aba.evaluate(() => { window.__falha = "ServidorPrecisaAtualizar"; });
    await ligarESalvar(aba);
    tela = await aTela(aba);
    assert.match(tela.erro ?? "", /anterior ao SEELE 2\.0\.5/, `a recusa do servidor antigo diz «${tela.erro}»`);
    await aba.evaluate(() => { window.__falha = null; descartarORascunho(); });

    // ------------------------------------------------ 5. quem hospeda, como antes
    await desenharComo(aba, "hospedando", []);
    tela = await aTela(aba);
    assert.equal(tela.aviso, null);
    assert.equal(tela.base, "conjunto-do-banco-daqui", "quem hospeda deixou de ler a base do banco daqui");
    await ligarESalvar(aba);
    const deQuemHospeda = await aba.evaluate(() => window.__chamadas.map((c) => c.cmd));
    assert.ok(deQuemHospeda.includes("aplicar_conjunto_de_mods"), "quem hospeda não grava mais no banco daqui");
    assert.ok(!deQuemHospeda.includes("definir_mods_do_servidor"), "quem hospeda pediu pelo fio");
  } finally {
    await nav.close();
    s.close();
  }
  assert.deepEqual([...new Set(erros)], [], "a página escreveu erro");
  console.log(
    "MODs do dono à distância: o dono remoto liga e salva pelo fio, lê as recusas, " +
      "a visita continua sem poder, o servidor antigo pede atualização e quem hospeda segue igual",
  );
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
