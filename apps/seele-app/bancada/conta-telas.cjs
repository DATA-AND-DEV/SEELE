// **CONFIGURAÇÕES › CONTA, no app: cada estado, em cada tamanho** (queixa do
// dono, 03/12/2026: «a criação de conta dentro do app tá muito bugada, várias
// telas estão com os botões mal formatados e posicionados»).
//
// A `conta.cjs` prende o que a tela faz; esta prende **como ela fica**: percorre
// cada estado da conta (sem conta, criar, recusa, esperando a confirmação,
// entrar, aberta, as 24 palavras, conferir, troca de pessoa, identidades
// guardadas, recuperar, trocar a senha, os dados, apagar, sem rede) na janela
// padrão do app (1280×800), na mínima (720×480) e na estreita do celular
// (390×844, com toque), e em cada um mede:
//
//  1. **Nada estoura de lado**: nenhum elemento da seção passa da borda dela,
//     e a seção não rola na horizontal.
//  2. **Botão não quebra o texto**: o rótulo de cada botão visível cabe numa
//     linha (um botão de duas linhas é o «mal formatado» da queixa); só na
//     pilha de largura inteira do celular ele pode ir a duas, centrado.
//  3. **As ações de um bloco ficam juntas, à direita**, com a principal por
//     último (o `.conta-acoes`), e nenhum botão fica colado no texto de uma
//     linha de lista (o «Desconectar aparelho» no meio da frase).
//  4. **Alvo de toque**: no celular, cada botão tem pelo menos 44 px de altura.
//
// Rodar:  node apps/seele-app/bancada/conta-telas.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { servir, respostas } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");
const { ponteDaConta } = require("./conta.cjs");

const capturas = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? null;
const soMedir = process.argv.includes("--sem-afirmar");

const TAMANHOS = [
  { nome: "1280x800", w: 1280, h: 800 },
  { nome: "720x480", w: 720, h: 480 },
  { nome: "390x844", w: 390, h: 844, toque: true },
];

/** O que a página mede de um estado: o que estoura, o que quebra, o que fica pequeno. */
function medir({ toque }) {
  const painel = document.getElementById("painel-conta");
  const caixa = painel.getBoundingClientRect();
  const visivel = (el) => {
    for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
      if (n.hidden) return false;
      const e = getComputedStyle(n);
      if (e.display === "none" || e.visibility === "hidden") return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const nome = (el) => el.id || el.textContent.trim().slice(0, 40) || el.tagName;
  const defeitos = [];
  if (painel.scrollWidth > painel.clientWidth + 1) defeitos.push(`a seção rola de lado (${painel.scrollWidth} > ${painel.clientWidth})`);
  for (const el of painel.querySelectorAll("*")) {
    if (!visivel(el)) continue;
    const r = el.getBoundingClientRect();
    if (r.right > caixa.right + 1 || r.left < caixa.left - 1) {
      defeitos.push(`estoura a seção: ${el.tagName.toLowerCase()} «${nome(el)}» (${Math.round(r.left)}–${Math.round(r.right)} fora de ${Math.round(caixa.left)}–${Math.round(caixa.right)})`);
    }
  }
  for (const botao of painel.querySelectorAll("button")) {
    if (!visivel(botao)) continue;
    // As linhas do rótulo, contadas pelos retângulos do próprio texto.
    const faixa = document.createRange();
    faixa.selectNodeContents(botao);
    const linhas = new Set([...faixa.getClientRects()].filter((r) => r.width > 0).map((r) => Math.round(r.top)));
    // No celular, a pilha de ações tem a largura do bloco e o rótulo longo pode
    // quebrar, centrado; fora dela (e no desktop), botão é uma linha só.
    const empilhado = toque && botao.parentElement.classList.contains("conta-acoes");
    if (linhas.size > (empilhado ? 2 : 1)) defeitos.push(`botão em ${linhas.size} linhas: «${nome(botao)}»`);
    if (botao.scrollWidth > botao.clientWidth + 1) defeitos.push(`rótulo cortado: «${nome(botao)}»`);
    if (toque && botao.getBoundingClientRect().height < 43.5) defeitos.push(`botão baixo demais para o dedo: «${nome(botao)}» (${Math.round(botao.getBoundingClientRect().height)} px)`);
    if (botao.parentElement.tagName === "LI") {
      // Numa linha de lista, o botão fica à direita do texto, nunca no meio dele.
      const irmao = botao.previousElementSibling;
      if (irmao) {
        const a = irmao.getBoundingClientRect();
        const b = botao.getBoundingClientRect();
        if (b.left < a.right - 1 && b.top < a.bottom - 1) defeitos.push(`botão por cima do texto da linha: «${nome(botao)}»`);
      }
    }
  }
  // As ações de um bloco: juntas, alinhadas à direita do bloco.
  for (const acoes of painel.querySelectorAll(".conta-acoes")) {
    if (!visivel(acoes)) continue;
    const botoes = [...acoes.children].filter((b) => b.tagName === "BUTTON" && visivel(b));
    if (!botoes.length) continue;
    const ultimo = botoes.at(-1).getBoundingClientRect();
    const fim = acoes.getBoundingClientRect();
    if (Math.abs(ultimo.right - fim.right) > 1.5) defeitos.push(`ações fora da direita: «${nome(botoes.at(-1))}»`);
    // A principal é a última do HTML: à direita na fileira, embaixo na pilha.
    const principal = botoes.findIndex((b) => b.classList.contains("botao"));
    if (principal !== -1 && principal !== botoes.length - 1) defeitos.push(`a ação principal não é a última: «${nome(botoes[principal])}»`);
    for (let i = 1; i < botoes.length; i += 1) {
      // O botão de perigo fica de propósito na outra ponta, longe da ação dele.
      if (botoes[i - 1].classList.contains("conta-perigo")) continue;
      const a = botoes[i - 1].getBoundingClientRect();
      const b = botoes[i].getBoundingClientRect();
      if (Math.abs(a.top - b.top) < 2 && b.left - a.right > 16.5) defeitos.push(`ações espalhadas: «${nome(botoes[i - 1])}» longe de «${nome(botoes[i])}»`);
    }
  }
  return defeitos;
}

async function percorrer(browser, tam, server) {
  const contexto = await browser.newContext({
    viewport: { width: tam.w, height: tam.h },
    hasTouch: Boolean(tam.toque),
  });
  const page = await contexto.newPage();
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
  await page.addInitScript(ponteDaConta);
  await page.goto(`http://127.0.0.1:${server.address().port}`);
  await page.evaluate(() => abrirServer("tela-boot"));
  await page.waitForTimeout(150);

  const achados = {};
  const texto = (id) => page.evaluate((id) => document.getElementById(id).textContent, id);
  const esperarStatus = async (antes) => {
    await page.waitForFunction((antes) => {
      const agora = document.getElementById("conta-status").textContent;
      return agora !== antes && agora !== FRASES_DA_CONTA.aguarde;
    }, antes);
  };
  const clicar = async (id) => {
    const antes = await texto("conta-status");
    await page.click(`#${id}`);
    await esperarStatus(antes).catch(() => {});
    await page.waitForTimeout(60);
  };
  /** Captura com `alvo` à vista, e anota o que a medida achou. */
  const capturar = async (nome, alvo) => {
    if (alvo) {
      await page.evaluate((alvo) => document.querySelector(alvo)?.scrollIntoView({ block: "start" }), alvo);
    }
    await page.waitForTimeout(80);
    achados[nome] = await page.evaluate(medir, { toque: Boolean(tam.toque) });
    if (capturas) await page.screenshot({ path: path.join(capturas, `${nome}-${tam.nome}.png`) });
  };

  // No celular, a lista de CONFIGURAÇÕES é a primeira tela; a seção abre por ela.
  if (await page.locator("#secao-conta").isVisible()) await page.click("#secao-conta");
  else await page.evaluate(() => document.getElementById("secao-conta").click());
  await page.waitForFunction(() => window.contaDeMentira.pedidos.some((p) => p.cmd === "conta_estado"));
  await page.waitForTimeout(120);
  await capturar("01-sem-conta", "#painel-conta");

  // Criar: a recusa (senha vazia) e depois o pedido certo.
  await page.fill("#conta-email", "ana@exemplo.com");
  await clicar("conta-criar");
  await capturar("02-criar-recusada", "#painel-conta");
  await page.fill("#conta-senha", "uma senha longa");
  await clicar("conta-criar");
  await capturar("03-esperando-confirmacao", "#painel-conta");
  await page.fill("#conta-link", "https://contas.seele.sh/confirmar");
  await clicar("conta-confirmar-email");
  await capturar("04-link-recusado", "#painel-conta");
  await page.fill("#conta-link", "https://contas.seele.sh/confirmar?token=abc");
  await clicar("conta-confirmar-email");

  // Entrar: a senha errada, e depois com outro aparelho aberto.
  await page.evaluate(() => {
    window.contaDeMentira.recusa = "credenciais";
  });
  await page.fill("#conta-email", "ana@exemplo.com");
  await page.fill("#conta-senha", "errada");
  await clicar("conta-entrar");
  await capturar("05-entrar-recusado", "#painel-conta");
  await page.evaluate(() => {
    window.contaDeMentira.outrosAparelhos = 1;
  });
  await page.fill("#conta-senha", "uma senha longa");
  await clicar("conta-entrar");
  await page.waitForFunction(() => document.getElementById("conta-aparelhos").children.length === 2);
  await capturar("06-conta-aberta", "#painel-conta");
  await capturar("07-aparelhos-e-servidores", "#conta-bloco-aparelhos");

  // As 24 palavras: mostrar, conferir errado, conferir certo.
  await capturar("08-palavras-aviso", ".server-bloco:has(#conta-mostrar-frase)");
  await clicar("conta-mostrar-frase");
  await page.waitForFunction(() => document.getElementById("conta-frase").children.length === 24);
  await capturar("09-palavras-mostradas", "#conta-frase");
  const campos = "#conta-frase-campos input";
  for (const [i, n] of [3, 9, 15, 22].entries()) await page.locator(campos).nth(i).fill(i === 0 ? "outra" : `palavra${n}`);
  await clicar("conta-conferir-frase");
  await capturar("10-palavras-conferir", "#conta-frase-confirmar");
  await page.locator(campos).nth(0).fill("palavra3");
  await clicar("conta-conferir-frase");
  await capturar("11-palavras-conferidas", ".server-bloco:has(#conta-mostrar-frase)");

  // Trocar a senha, os dados, apagar.
  await page.fill("#conta-senha-nova", "outra senha longa");
  await clicar("conta-trocar-senha");
  await capturar("12-trocar-senha", "#conta-bloco-senha");
  await page.evaluate(() => {
    window.testTable.conta_exportar = () => JSON.stringify({ email: "ana@exemplo.com", aparelhos: ["MacBook-da-Ana"], listas: 3 }, null, 2);
  });
  await clicar("conta-exportar");
  await capturar("13-seus-dados", ".server-bloco:has(#conta-lgpd)");
  await page.click("#conta-apagar");
  await page.waitForFunction(() => !document.getElementById("moderar").hidden);
  await capturar("14-apagar-pergunta", null);
  await page.click("#moderar-cancelar").catch(() => page.keyboard.press("Escape"));
  await page.waitForTimeout(150);

  // Sair, e entrar sendo outra pessoa: a troca.
  await clicar("conta-sair");
  await capturar("15-saiu", "#painel-conta");
  await page.evaluate(() => {
    window.contaDeMentira.codigoDaConta = "KKKK-LLLL-MMMM-NNNN";
    window.contaDeMentira.outrosAparelhos = 0;
  });
  await page.fill("#conta-email", "ana@exemplo.com");
  await page.fill("#conta-senha", "uma senha longa");
  await page.click("#conta-entrar");
  await page.waitForFunction(() => !document.getElementById("conta-troca").hidden);
  await capturar("16-troca-de-pessoa", "#conta-troca");
  await clicar("conta-troca-confirmar");
  await page.click("#conta-arquivadas button");
  await page.waitForFunction(() => !document.getElementById("conta-frase-arquivada").hidden);
  await capturar("17-identidades-guardadas", ".server-bloco:has(#conta-arquivadas)");

  // Recuperar pela frase (e o «esqueci a senha»), sem conta.
  await clicar("conta-sair");
  await page.fill("#conta-palavras", "zoo abando");
  await page.waitForFunction(() => /abandon/.test(document.getElementById("conta-sugestao").textContent));
  await capturar("18-recuperar-pela-frase", ".server-bloco:has(#conta-palavras)");

  // O serviço de contas (o endereço) e a falha de rede ao abrir a seção.
  await capturar("19-servico-de-contas", ".server-bloco:has(#conta-url)");
  await page.evaluate(() => {
    window.testTable.conta_entrar = () => Promise.reject("sem_rede");
  });
  await page.fill("#conta-email", "ana@exemplo.com");
  await page.fill("#conta-senha", "uma senha longa");
  await clicar("conta-entrar");
  await capturar("20-sem-rede", "#painel-conta");

  await contexto.close();
  return { achados, erros };
}

(async () => {
  if (capturas) fs.mkdirSync(capturas, { recursive: true });
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  let falhou = false;
  try {
    const defeitos = [];
    for (const tam of TAMANHOS) {
      const { achados, erros } = await percorrer(browser, tam, server);
      for (const [estado, lista] of Object.entries(achados)) {
        for (const d of new Set(lista)) defeitos.push(`${tam.nome} ${estado}: ${d}`);
      }
      for (const e of erros) defeitos.push(`${tam.nome}: a página estourou: ${e}`);
    }
    if (defeitos.length) console.log(defeitos.join("\n"));
    if (!soMedir) assert.deepEqual(defeitos, [], `${defeitos.length} defeito(s) de forma na conta`);
    console.log("conta-telas: tudo certo");
  } catch (falha) {
    falhou = true;
    console.error("conta-telas:", falha.message.split("\n")[0]);
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = falhou ? 1 : 0;
})();
