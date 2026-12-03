// **Configurações num lugar só, com duas portas** (Interface 2.0, protótipo
// aprovado `ServerMenu.tsx`; `menu-servidor.js` e `tela-server.js`).
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// (`telas.cjs`), a sessão desenhada como quem hospeda (o link da porta posto):
//
// 1. **a engrenagem junto ao nome abre a porta pessoal**: «Configurações», com
//    os grupos deste dispositivo, dos MODs e do aplicativo, e sem ESTE SERVIDOR;
// 2. **o nome do servidor abre o menu**, com os itens de quem hospeda
//    (configurações do servidor, convidar, pedidos, cargos, MODs, meus
//    servidores, sair), o foco no primeiro, as setas andando e o Escape
//    fechando e devolvendo o foco;
// 3. **«Configurações do servidor» abre a porta do servidor**: o título dela,
//    ESTE SERVIDOR à vista, e nada de microfone, atalhos ou conta;
// 4. **«Convidar pessoas» abre A PORTA**, onde está o link;
// 5. **nenhuma seção se perdeu**: a soma das duas portas é a lista inteira;
// 6. **abrir direto uma seção da outra porta troca de porta** (o caminho da
//    portaria, `abrirSecao("secao-porta")`);
// 7. **sem hospedar e sem permissão**, o menu não oferece o que não se pode
//    usar: só «Meus servidores» e «Sair do servidor»;
// 8. **nunca duas engrenagens lado a lado**: um botão de configuração no rodapé
//    da coluna, e nenhum no cabeçalho.
//
//   node apps/seele-app/bancada/configuracoes-em-duas-portas.cjs [pasta-de-saida]
//
// Retratos em `<pasta>/configuracoes-*.png`. Sai com 0 só se todos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "configuracoes-"));
fs.mkdirSync(saida, { recursive: true });

function ponte({ fixas, retrato1 }) {
  window.__chamadas = [];
  window.__retrato = retrato1;
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        window.__chamadas.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) });
        if (cmd === "snapshot") return window.__retrato;
        if (cmd === "onde_estou") return "Outro";
        if (cmd === "microfones" || cmd === "saidas") return [];
        return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

function lerATela() {
  const visivel = (no) => Boolean(no) && !no.hidden && no.checkVisibility();
  const tela = document.getElementById("tela-server");
  const secoes = [...document.querySelectorAll("#tela-server .server-secao")];
  return {
    aberta: visivel(tela),
    porta: tela.dataset.porta,
    titulo: document.getElementById("server-marca-titulo").textContent,
    secoesVisiveis: secoes.filter(visivel).map((b) => b.id),
    todas: secoes.map((b) => b.id),
    gruposVisiveis: [...document.querySelectorAll("#tela-server .server-grupo")].filter(visivel).map((p) => p.id),
    atual: document.querySelector('.server-secao[aria-current="true"]')?.id ?? null,
    menu: visivel(document.getElementById("menu-servidor")),
    expandido: document.getElementById("menu-servidor-abrir").getAttribute("aria-expanded"),
    itens: [...document.querySelectorAll("#menu-servidor .menu-servidor-item")].filter((b) => !b.hidden).map((b) => b.id),
    rotuloDoMenu: document.getElementById("menu-servidor-abrir").getAttribute("aria-label"),
    foco: document.activeElement?.id ?? null,
    engrenagens: [...document.querySelectorAll('[data-glifo="engrenagem"]')].filter(visivel).map((b) => b.id),
  };
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await chromium.launch({ headless: true });
  const aba = await navegador.newPage({ viewport: { width: 1280, height: 860 } });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  const R = retrato({ server: "Casa do Lago" });
  await aba.addInitScript(ponte, { fixas: respostas(), retrato1: R });
  await aba.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await aba.waitForTimeout(700);
  await aba.evaluate((r) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    desenhar(r);
    // Quem hospeda: o link da porta posto, como o `atualizarPorta` faz.
    guardarOLinkDaPorta("seele://127.0.0.1:8383?fp=00&convite=AAA");
  }, R);
  await aba.waitForTimeout(400);

  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };
  const F = await aba.evaluate(() => ({ c: FRASES_DAS_CONFIGURACOES, m: FRASES_DO_MENU_DO_SERVIDOR, menuDe: FRASES_DO_MENU_DO_SERVIDOR.abrir("Casa do Lago") }));

  // 8. uma engrenagem só, no rodapé
  let tela = await aba.evaluate(lerATela);
  confere("uma engrenagem só, junto ao nome, e nenhuma no cabeçalho",
    tela.engrenagens.length === 1 && tela.engrenagens[0] === "botao-server-sessao", tela);
  confere("o botão do menu fala pelo nome do servidor", tela.rotuloDoMenu === F.menuDe, tela);

  // 1. a engrenagem: porta pessoal
  await aba.click("#botao-server-sessao");
  await aba.waitForTimeout(400);
  tela = await aba.evaluate(lerATela);
  const pessoais = tela.secoesVisiveis;
  confere("a engrenagem abre a porta pessoal, sem ESTE SERVIDOR",
    tela.aberta && tela.porta === "pessoal" && tela.titulo === F.c.pessoal.titulo &&
      pessoais.includes("secao-audio") && pessoais.includes("secao-atalhos") && pessoais.includes("secao-conta") &&
      !pessoais.includes("secao-porta") && !pessoais.includes("secao-servidor") &&
      !tela.gruposVisiveis.includes("server-grupo-servidor"), tela);
  await aba.screenshot({ path: path.join(saida, "configuracoes-pessoal.png") });
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 2. o menu
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  tela = await aba.evaluate(lerATela);
  confere("o nome do servidor abre o menu de quem hospeda, com o foco no primeiro item",
    tela.menu && tela.expandido === "true" && tela.foco === "menu-servidor-configuracoes" &&
      ["menu-servidor-configuracoes", "menu-servidor-convidar", "menu-servidor-pedidos", "menu-servidor-cargos",
        "menu-servidor-mods", "menu-servidor-meus", "menu-servidor-sair"].every((id) => tela.itens.includes(id)), tela);
  await aba.screenshot({ path: path.join(saida, "configuracoes-menu.png") });
  await aba.keyboard.press("ArrowDown");
  tela = await aba.evaluate(lerATela);
  confere("as setas andam pelo menu", tela.foco === "menu-servidor-convidar", tela);
  await aba.keyboard.press("End");
  tela = await aba.evaluate(lerATela);
  confere("End vai ao último item (sair)", tela.foco === "menu-servidor-sair", tela);
  await aba.keyboard.press("Escape");
  await aba.waitForTimeout(100);
  tela = await aba.evaluate(lerATela);
  confere("Escape fecha o menu e devolve o foco ao botão",
    !tela.menu && tela.expandido === "false" && tela.foco === "menu-servidor-abrir", tela);

  // 3. configurações do servidor
  await aba.click("#menu-servidor-abrir");
  await aba.click("#menu-servidor-configuracoes");
  await aba.waitForTimeout(400);
  tela = await aba.evaluate(lerATela);
  const doServidor = tela.secoesVisiveis;
  confere("«Configurações do servidor» abre a porta do servidor, sem os ajustes pessoais",
    tela.aberta && !tela.menu && tela.porta === "servidor" && tela.titulo === F.c.servidor.titulo &&
      doServidor.includes("secao-porta") && doServidor.includes("secao-servidor") &&
      !doServidor.includes("secao-audio") && !doServidor.includes("secao-atalhos") && !doServidor.includes("secao-conta") &&
      tela.gruposVisiveis.includes("server-grupo-servidor") && !tela.gruposVisiveis.includes("server-grupo-dispositivo") &&
      ["secao-porta", "secao-servidor"].includes(tela.atual), tela);
  await aba.screenshot({ path: path.join(saida, "configuracoes-servidor.png") });

  // 5. nenhuma seção se perdeu (as escondidas por regra, como a conta da página, ficam de fora das duas)
  const escondidasPorRegra = await aba.evaluate(() =>
    [...document.querySelectorAll("#tela-server .server-secao")].filter((b) => b.closest("li")?.hidden).map((b) => b.id));
  const soma = new Set([...pessoais, ...doServidor, ...escondidasPorRegra]);
  confere("a soma das duas portas é a lista inteira de seções",
    tela.todas.every((id) => soma.has(id)), { faltam: tela.todas.filter((id) => !soma.has(id)) });
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 4. convidar
  await aba.click("#menu-servidor-abrir");
  await aba.click("#menu-servidor-convidar");
  await aba.waitForTimeout(500);
  tela = await aba.evaluate(lerATela);
  confere("«Convidar pessoas» abre A PORTA, onde está o link",
    tela.aberta && tela.porta === "servidor" && tela.atual === "secao-porta", tela);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 6. abrir direto uma seção da outra porta
  await aba.evaluate(async () => {
    // Como a portaria faz (`camada-portaria.js`). A lista de aparelhos não tem
    // resposta nesta ponte, e a recusa dela não é o que se prova aqui.
    await abrirServer("tela-sessao", "pessoal").catch(() => {});
    abrirSecao("secao-porta");
  });
  await aba.waitForTimeout(300);
  tela = await aba.evaluate(lerATela);
  confere("abrir direto A PORTA pela porta pessoal troca para a do servidor",
    tela.porta === "servidor" && tela.atual === "secao-porta" && tela.secoesVisiveis.includes("secao-porta"), tela);
  await aba.click("#server-fechar");
  await aba.waitForTimeout(250);

  // 7. sem hospedar e sem permissão
  await aba.evaluate((r) => {
    esquecerOLinkDaPorta();
    // Na fonte: o próximo quadro da ponte diz o mesmo.
    window.__retrato = { ...r, may_customise_server: false, may_ban: false };
    desenhar(window.__retrato);
  }, R);
  await aba.waitForTimeout(300);
  await aba.click("#menu-servidor-abrir");
  await aba.waitForTimeout(200);
  tela = await aba.evaluate(lerATela);
  confere("sem hospedar nem permissão, o menu só oferece o que se pode usar",
    tela.menu && !tela.itens.includes("menu-servidor-configuracoes") && !tela.itens.includes("menu-servidor-convidar") &&
      !tela.itens.includes("menu-servidor-pedidos") && !tela.itens.includes("menu-servidor-mods") &&
      !tela.itens.includes("menu-servidor-moderacao") &&
      tela.itens.includes("menu-servidor-meus") && tela.itens.includes("menu-servidor-sair"), tela);
  await aba.keyboard.press("Escape");

  await navegador.close();
  servidor.close();
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok).map(([nome]) => nome);
  console.log(JSON.stringify({ casos, erros_de_pagina: erros, retratos: saida }, null, 2));
  process.exit(reprovados.length === 0 && erros.length === 0 ? 0 : 1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
