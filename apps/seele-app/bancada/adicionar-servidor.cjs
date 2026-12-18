// **O `+` abre «Adicionar um servidor»** (Interface 2.0, protótipo aprovado
// `AddServer.tsx`; `camada-servidores.js`).
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// como em `telas.cjs`: o `ui/` é o de verdade, e quem responde é esta bancada.
// A sessão 1 na vista, com um rascunho na conversa. Então:
//
// 1. **abre nas duas escolhas**, por cima da sessão: «Entrar com um convite» e
//    «Criar um servidor», a sessão atrás e o rascunho da conversa intacto;
// 2. **fechar não perde o que foi digitado**: digita no convite, fecha pelo ×,
//    o campo da página sai vazio, e reabrir traz o texto de volta, no passo do
//    convite; o mesmo pelo Escape; e o rascunho da conversa continua o mesmo;
// 3. **a prévia, antes de discar**: VER SERVIDOR mostra o nome que a lista de
//    conhecidos dá, o tipo («Convite por link»), o convite de uso único e que o
//    servidor aberto continua — e nenhum `connect` saiu;
// 4. **voltar ao convite** devolve o texto;
// 5. **ENTRAR da prévia** entra pelo caminho de sempre, com o token do link,
//    sem desconectar a sessão de antes;
// 6. **criar um servidor** leva ao fluxo de hospedar (`abrirHospedagem`) sem
//    sair de sessão nenhuma;
// 7. **onde não se hospeda** (a casca do celular), criar diz onde se cria, e
//    oferece o convite;
// 8. **com a ponte de uma sessão só**, o `+` abre a mesma janela (e não a
//    caixa de sair); a prévia diz que entrar sai deste, o ENTRAR pergunta com o
//    nome do servidor, e confirmar desconecta e conecta **com o token**.
//
// Não há Rust do outro lado: ela diz que a janela conduz o caminho de entrada
// que já existe, e não que um servidor de verdade aceite alguém.
//
//   node apps/seele-app/bancada/adicionar-servidor.cjs [pasta-de-saida]
//
// Os retratos (as escolhas, a prévia) vão a `<pasta>/adicionar-servidor-*.png`.
// Sai com 0 só se todos os casos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "adicionar-servidor-"));
fs.mkdirSync(saida, { recursive: true });

const LINK_BOM = "seele://lia.exemplo.br:8383?convite=BBB";
const RASCUNHO_DA_CONVERSA = "rascunho da Casa do Lago";

const sessao = (id, nome, endereco, naVista) => ({
  carimbo: { sessao: id, geracao: 1 }, endereco, nome, na_vista: naVista, foco_de_voz: id === 1,
  na_sala_de_voz: null, onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
});

const RETRATO_1 = retrato({ server: "Casa do Lago", carimbo: { sessao: 1, geracao: 1 } });
const RETRATO_2 = retrato({ server: "Oficina da Lia", carimbo: { sessao: 2, geracao: 1 } });

/** A ponte do Tauri na página. `varias` decide se o contrato de várias sessões responde. */
function ponte({ fixas, retrato1, retrato2, sessaoUm, sessaoDois, varias }) {
  const ouvintes = new Map();
  window.__chamadas = [];
  window.__sessoes = [sessaoUm];
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        window.__chamadas.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) });
        switch (cmd) {
          case "sessoes":
            if (!varias) throw "comando desconhecido: sessoes";
            return window.__sessoes;
          case "snapshot":
            return window.__sessoes.some((s) => s.carimbo.sessao === 2 && s.na_vista) ? retrato2 : retrato1;
          case "ver_sessao":
            return { carimbo: { sessao: args.sessao, geracao: 1 }, vista: 10 + args.sessao, snapshot: args.sessao === 2 ? retrato2 : retrato1 };
          case "ler_entrada":
            if (args.texto.startsWith("seele://")) return { Convite: args.texto };
            return { Endereco: args.texto };
          case "analisar_convite":
            return { alvo: "lia.exemplo.br:8383", token: "token-do-convite", para_entrar: null };
          case "conhecidos":
            return [{ alvo: "lia.exemplo.br:8383", nome: "Oficina da Lia", apelido: "alex", visto_em: Math.floor(Date.now() / 1000) - 7200 }];
          case "connect":
            window.__sessoes = [{ ...sessaoUm, na_vista: false }, { ...sessaoDois, na_vista: true }];
            return { snapshot: retrato2, veredito: "Novo", geracao: 2, carimbo: { sessao: 2, geracao: 1 } };
          case "servidores_guardados":
            return [];
          case "meu_servidor":
            return null;
          case "onde_estou":
            return "Outro";
          default:
            return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
        }
      },
    },
    event: {
      listen: async (nome, fn) => {
        ouvintes.set(nome, fn);
        return () => ouvintes.delete(nome);
      },
    },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

/** O que a página mostra agora, em dados. */
function lerATela() {
  const visivel = (id) => {
    const no = document.getElementById(id);
    return Boolean(no) && !no.hidden && no.checkVisibility();
  };
  const caixa = document.getElementById("entrar-mais");
  return {
    janela: !caixa.hidden,
    passo: caixa.dataset.passo,
    titulo: document.getElementById("entrar-mais-titulo").textContent,
    escolhas: visivel("adicionar-convite") && visivel("adicionar-criar"),
    sessao: visivel("tela-sessao"),
    auth: visivel("tela-auth"),
    boot: visivel("tela-boot"),
    foco: document.activeElement?.id ?? null,
    campo: document.getElementById("entrar-mais-campo").value,
    conversa: document.getElementById("campo-mensagem").value,
    guardado: estadoPorSessao.get(1)?.campo ?? null,
    previaNome: document.getElementById("adicionar-previa-nome").textContent,
    previaTipo: document.getElementById("adicionar-previa-tipo").textContent,
    previaFatos: [...document.querySelectorAll("#adicionar-previa-fatos li")].map((li) => li.textContent),
    previaBotao: document.getElementById("adicionar-previa-entrar").textContent,
    soNoApp: visivel("adicionar-so-no-app"),
    confirmacao: visivel("moderar") ? document.getElementById("moderar-confirmar").textContent : null,
    vista: vistaDaJanela.sessao,
    saidas: window.__chamadas.filter((c) => ["disconnect", "encerrar_sessao"].includes(c.cmd)).map((c) => c.cmd),
    connects: window.__chamadas.filter((c) => c.cmd === "connect").map((c) => ({ server: c.args.server, segredo: c.args.joinSecret })),
    hospedar: window.__chamadas.some((c) => c.cmd === "servidores_guardados"),
  };
}

/** Uma aba com a sessão 1 desenhada e o rascunho na conversa. */
async function abrirAba(navegador, porta, varias) {
  const aba = await navegador.newPage({ viewport: { width: 1280, height: 860 } });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  await aba.addInitScript(ponte, {
    fixas: respostas(),
    retrato1: RETRATO_1,
    retrato2: RETRATO_2,
    sessaoUm: sessao(1, "Casa do Lago", "127.0.0.1:8383", true),
    sessaoDois: sessao(2, "Oficina da Lia", "lia.exemplo.br:8383", true),
    varias,
  });
  await aba.goto(`http://127.0.0.1:${porta}/`);
  await aba.waitForTimeout(700);
  await aba.evaluate(async ({ r, rascunho }) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    porNaVista({ sessao: 1, geracao: 1 });
    entrarNaGeracao(1);
    desenhar(r);
    if (typeof recarregarSessoes === "function") await recarregarSessoes();
    document.getElementById("campo-mensagem").value = rascunho;
  }, { r: RETRATO_1, rascunho: RASCUNHO_DA_CONVERSA });
  await aba.waitForTimeout(400);
  return { aba, erros };
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const porta = servidor.address().port;
  const navegador = await chromium.launch({ headless: true });

  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };
  const espera = (aba, ms = 200) => aba.waitForTimeout(ms);

  // ---------------------------------------------- com várias sessões (o app de hoje)
  const { aba, erros } = await abrirAba(navegador, porta, true);
  const F = await aba.evaluate(() => FRASES_DE_ADICIONAR);

  // 1. abre nas duas escolhas
  await aba.click("#trilha-adicionar");
  await espera(aba);
  let tela = await aba.evaluate(lerATela);
  confere("o + abre «Adicionar um servidor» nas duas escolhas, por cima da sessão",
    tela.janela && tela.passo === "escolha" && tela.escolhas && tela.titulo === F.titulo && tela.sessao &&
      tela.foco === "entrar-mais-titulo" && tela.conversa === RASCUNHO_DA_CONVERSA, tela);
  await aba.screenshot({ path: path.join(saida, "adicionar-servidor-escolhas.png") });

  // 2. fechar não perde o que foi digitado (×, e depois Escape)
  await aba.click("#adicionar-convite");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("«Entrar com um convite» leva ao campo, com o foco nele",
    tela.passo === "convite" && tela.foco === "entrar-mais-campo" && tela.titulo === F.convite, tela);
  await aba.fill("#entrar-mais-campo", LINK_BOM);
  await aba.click("#adicionar-fechar");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("fechar pelo × esconde a janela, esvazia o campo da página e devolve o foco ao +",
    !tela.janela && tela.campo === "" && tela.foco === "trilha-adicionar" && tela.conversa === RASCUNHO_DA_CONVERSA, tela);
  await aba.click("#trilha-adicionar");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("reabrir traz o texto de volta, no passo do convite",
    tela.janela && tela.passo === "convite" && tela.campo === LINK_BOM && tela.foco === "entrar-mais-campo", tela);
  await aba.keyboard.press("Escape");
  await espera(aba);
  await aba.click("#trilha-adicionar");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("o Escape também guarda o texto, e o rascunho da conversa continua o mesmo",
    tela.passo === "convite" && tela.campo === LINK_BOM && tela.conversa === RASCUNHO_DA_CONVERSA, tela);

  // 3. a prévia, antes de discar
  await aba.click("#entrar-mais-entrar");
  await espera(aba, 400);
  tela = await aba.evaluate(lerATela);
  confere("a prévia mostra o servidor antes de entrar, e nada foi discado",
    tela.passo === "previa" && tela.previaNome === "Oficina da Lia" && tela.titulo === "Oficina da Lia" &&
      tela.previaTipo === F.tipo.link && tela.previaFatos.includes(F.usoUnico) &&
      tela.previaFatos.includes(F.continua) && tela.previaFatos.some((f) => f.startsWith("Você já entrou")) &&
      tela.previaBotao === F.entrar && tela.connects.length === 0, tela);
  await aba.screenshot({ path: path.join(saida, "adicionar-servidor-previa.png") });

  // 4. voltar ao convite
  await aba.click("#adicionar-voltar");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("voltar ao convite devolve o texto", tela.passo === "convite" && tela.campo === LINK_BOM, tela);

  // 5. ENTRAR da prévia
  await aba.click("#entrar-mais-entrar");
  await espera(aba, 400);
  await aba.click("#adicionar-previa-entrar");
  await espera(aba, 700);
  tela = await aba.evaluate(lerATela);
  confere("ENTRAR da prévia entra com o token do link, sem desconectar a sessão de antes",
    !tela.janela && tela.vista === 2 && tela.saidas.length === 0 &&
      tela.connects.at(-1)?.server === "lia.exemplo.br:8383" && tela.connects.at(-1)?.segredo === "token-do-convite" &&
      tela.guardado === RASCUNHO_DA_CONVERSA, tela);
  await aba.click("#trilha-adicionar");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("depois de entrar, o + reabre nas escolhas, sem o link usado",
    tela.passo === "escolha" && tela.campo === "", tela);

  // 6. criar um servidor
  await aba.click("#adicionar-criar");
  await espera(aba, 500);
  tela = await aba.evaluate(lerATela);
  confere("criar um servidor leva ao fluxo de hospedar, sem sair de sessão nenhuma",
    !tela.janela && tela.hospedar && tela.saidas.length === 0, tela);

  // 7. onde não se hospeda
  const sessaoAntesDeVoltar = await aba.evaluate(() => __sessoes.find((s) => s.na_vista).carimbo.sessao);
  await aba.click("#preparar-voltar");
  await aba.waitForSelector("#entrar-mais");
  tela = await aba.evaluate(lerATela);
  confere("Voltar de Criar preserva o servidor de origem e reabre as escolhas", tela.janela && tela.passo === "escolha"
    && tela.saidas.length === 0 && tela.foco === "adicionar-criar" &&
    await aba.evaluate(() => vistaDaJanela.sessao) === sessaoAntesDeVoltar, tela);
  await aba.keyboard.press("Escape");
  confere("Esc na escolha devolve o foco ao botão Novo servidor", await aba.isVisible("#trilha-adicionar:focus"), null);

  await aba.evaluate(async () => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    await verSessao(1);
  });
  await espera(aba, 300);
  await aba.click("#trilha-adicionar");
  await espera(aba);
  await aba.evaluate(() => {
    // A casca do celular se diz pelo `CELULAR` que ela põe de pé.
    globalThis.CELULAR = Object.freeze({ ajudante: () => null });
    criarUmServidor();
    delete globalThis.CELULAR;
  });
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("onde não se hospeda, criar diz onde se cria e oferece o convite",
    tela.janela && tela.passo === "so-no-app" && tela.soNoApp, tela);
  await aba.click("#adicionar-so-no-app-convite");
  await espera(aba);
  tela = await aba.evaluate(lerATela);
  confere("do «só no app», o convite é um clique", tela.passo === "convite", tela);
  await aba.keyboard.press("Escape");
  await aba.close();

  // --------------------------------------------------------- uma sessão só
  const unica = await abrirAba(navegador, porta, false);
  await unica.aba.click("#trilha-adicionar");
  await espera(unica.aba);
  tela = await unica.aba.evaluate(lerATela);
  confere("com uma sessão só, o + abre a mesma janela, e não a caixa de sair",
    tela.janela && tela.passo === "escolha" && tela.confirmacao === null && tela.sessao, tela);
  await unica.aba.click("#adicionar-convite");
  await unica.aba.fill("#entrar-mais-campo", LINK_BOM);
  await unica.aba.click("#entrar-mais-entrar");
  await espera(unica.aba, 400);
  tela = await unica.aba.evaluate(lerATela);
  const sai = await unica.aba.evaluate(() => FRASES_DE_ADICIONAR.sai(nomeDesteServidor()));
  confere("com uma sessão só, a prévia diz que entrar sai deste",
    tela.passo === "previa" && tela.previaFatos.includes(sai) && tela.connects.length === 0, tela);
  await unica.aba.click("#adicionar-previa-entrar");
  await espera(unica.aba, 400);
  tela = await unica.aba.evaluate(lerATela);
  confere("com uma sessão só, ENTRAR pergunta antes, com o nome do servidor",
    !tela.janela && tela.confirmacao === "Entrar em Oficina da Lia" && tela.saidas.length === 0 && tela.connects.length === 0, tela);
  await unica.aba.click("#moderar-confirmar");
  await espera(unica.aba, 700);
  tela = await unica.aba.evaluate(lerATela);
  confere("confirmar desconecta deste e conecta naquele, com o token do convite",
    tela.saidas.includes("disconnect") && tela.connects.at(-1)?.server === "lia.exemplo.br:8383" &&
      tela.connects.at(-1)?.segredo === "token-do-convite", tela);

  await navegador.close();
  servidor.close();
  const todosOsErros = [...erros, ...unica.erros];
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok).map(([nome]) => nome);
  console.log(JSON.stringify({ casos, erros_de_pagina: todosOsErros, retratos: saida }, null, 2));
  process.exit(reprovados.length === 0 && todosOsErros.length === 0 ? 0 : 1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
