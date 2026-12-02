// O COPIAR DIAGNÓSTICO nas configurações (desenho de 01/12/2026, «Voz que
// aguenta Wi-Fi», objetivo 3), num Chromium com a `ui/` de verdade e a ponte
// nativa simulada.
//
// O que ela prende:
//
//  1. Com uma chamada gravada, o clique põe o texto do registro **inteiro** na
//     área de transferência, e a frase diz que copiou.
//  2. Sem chamada nenhuma (`null`), a frase diz que não há o que copiar, e a
//     área de transferência fica como estava.
//  3. Com o comando recusado, a frase diz que o registro não pôde ser lido.
//  4. Na página do navegador (a ponte no lugar do Tauri), o bloco não aparece:
//     ela não grava chamada nenhuma.
//
// O que ela **não** alcança: a área de transferência do WKWebView do macOS
// (lá vale a volta pelo comando antigo, a de `camada-portaria.js`), e o
// arquivo de verdade — esse é o teste do Rust, `o_registro_de_chamada`.
//
//     PLAYWRIGHT=<playwright-core> node apps/seele-app/bancada/copiar-diagnostico.cjs
//
// Sai com 1 dizendo cada caso que falhou.

const { servir, respostas } = require("./telas.cjs");
const { chromium: abrirChromium } = require("./playwright.cjs");

const REGISTRO =
  '{"tipo":"cabecalho","formato":1,"papel":"quem_liga"}\n' +
  '{"tipo":"amostra","t_ms":0,"rtt_ms":42.0,"fontes":[]}\n';

const falhas = [];
const confere = (caso, ok, detalhe = "") => {
  if (!ok) falhas.push(`${caso}${detalhe ? ` — ${detalhe}` : ""}`);
};

/** Abre a página com a ponte simulada; `diagnostico` é o que o comando devolve, ou `{ recusa }`. */
async function abrir(navegador, url, diagnostico) {
  const contexto = await navegador.newContext({ viewport: { width: 1280, height: 860 } });
  await contexto.grantPermissions(["clipboard-read", "clipboard-write"], { origin: url });
  const aba = await contexto.newPage();
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  await aba.addInitScript(
    ([tabela, diagnostico]) => {
      window.__TAURI__ = {
        core: {
          invoke: async (cmd) => {
            if (cmd === "diagnostico_da_ultima_chamada") {
              if (diagnostico && typeof diagnostico === "object") throw diagnostico.recusa;
              return diagnostico;
            }
            return Object.hasOwn(tabela, cmd) ? tabela[cmd] : null;
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
      };
    },
    [respostas(), diagnostico],
  );
  await aba.goto(url);
  await aba.waitForTimeout(500);
  // A configuração por cima de tudo, com o bloco à vista.
  await aba.evaluate(() => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-server").hidden = false;
    for (const secao of document.querySelectorAll(".server-painel-secao")) secao.hidden = false;
  });
  return { contexto, aba, erros };
}

async function principal() {
  const chromium = abrirChromium();
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${servidor.address().port}/`;
  const navegador = await chromium.launch({ headless: true });

  // 1. Uma chamada gravada: copia o texto inteiro.
  {
    const { contexto, aba, erros } = await abrir(navegador, url, REGISTRO);
    await aba.evaluate(() => navigator.clipboard.writeText("antes"));
    await aba.click("#diagnostico-copiar");
    await aba.waitForFunction(() => document.getElementById("diagnostico-copia").textContent !== "");
    const frase = await aba.textContent("#diagnostico-copia");
    const copiado = await aba.evaluate(() => navigator.clipboard.readText());
    const esperada = await aba.evaluate(() => FRASES_DO_DIAGNOSTICO.copiado);
    confere("1: a frase diz que copiou", frase === esperada, frase);
    confere("1: a área de transferência tem o registro inteiro", copiado === REGISTRO, JSON.stringify(copiado));
    confere("1: nada estourou", erros.length === 0, erros.join(" · "));
    await contexto.close();
  }

  // 2. Sem chamada nenhuma.
  {
    const { contexto, aba } = await abrir(navegador, url, null);
    await aba.evaluate(() => navigator.clipboard.writeText("antes"));
    await aba.click("#diagnostico-copiar");
    await aba.waitForFunction(() => document.getElementById("diagnostico-copia").textContent !== "");
    const frase = await aba.textContent("#diagnostico-copia");
    const esperada = await aba.evaluate(() => FRASES_DO_DIAGNOSTICO.nenhuma);
    confere("2: a frase diz que não há chamada", frase === esperada, frase);
    confere(
      "2: a área de transferência ficou como estava",
      (await aba.evaluate(() => navigator.clipboard.readText())) === "antes",
    );
    await contexto.close();
  }

  // 3. O comando recusado.
  {
    const { contexto, aba } = await abrir(navegador, url, { recusa: "Io" });
    await aba.click("#diagnostico-copiar");
    await aba.waitForFunction(() => document.getElementById("diagnostico-copia").textContent !== "");
    const frase = await aba.textContent("#diagnostico-copia");
    const esperada = await aba.evaluate(() => FRASES_DO_DIAGNOSTICO.naoLeu);
    confere("3: a frase diz que não leu", frase === esperada, frase);
    await contexto.close();
  }

  // 4. A página do navegador: sem Tauri, a ponte entra, e o bloco some.
  {
    const contexto = await navegador.newContext({ viewport: { width: 1280, height: 860 } });
    const aba = await contexto.newPage();
    await aba.goto(url);
    await aba.waitForTimeout(500);
    const escondido = await aba.evaluate(() => document.getElementById("diagnostico-bloco").hidden);
    confere("4: no navegador o bloco não aparece", escondido === true);
    await contexto.close();
  }

  await navegador.close();
  servidor.close();
  if (falhas.length) {
    console.log(falhas.join("\n"));
    process.exit(1);
  }
  console.log("copiar-diagnostico: 4 casos, todos de pé");
}

principal().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
