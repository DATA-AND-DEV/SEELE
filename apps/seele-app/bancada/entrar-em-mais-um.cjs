// **O `+` da trilha abre um modal para entrar em mais um servidor** (desenho
// de 01/12, «O + abre um modal»; `camada-servidores.js`). Desde a Interface 2.0
// o modal é a janela «Adicionar um servidor»: o `+` abre as duas escolhas, e o
// campo é o passo «Entrar com um convite», com a prévia antes de entrar. A
// bancada `adicionar-servidor.cjs` prova os passos novos; esta continua
// provando o caminho de entrada por baixo deles.
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// como em `telas.cjs`: o `ui/` é o de verdade, e quem responde é esta bancada.
// Duas sessões a caminho, a primeira na vista, com um rascunho no campo. Então:
//
// 1. **abre**: o `+` abre o modal por cima da sessão, e «Entrar com um
//    convite» leva ao campo, com o foco nele; a sessão continua na tela atrás;
// 2. **a recusa da leitura fica no modal**: um código com erro de digitação diz
//    a frase de `ENTRADA_COLADA`, dentro do modal, e o texto fica no campo;
// 3. **a recusa do servidor fica no modal**: um link que o servidor recusa
//    (cheio) diz a frase de `fraseDeErro` no modal; a sessão de antes continua
//    na vista e na tela, e nada foi desconectado;
// 4. **Escape fecha** e o foco volta ao `+`;
// 5. **o sucesso fecha o modal** e a tela vai à sessão nova (direto: a tela
//    «Entrar no servidor» saiu em 04/12/2026), sem desconectar a de antes, e com o rascunho dela
//    guardado com ela (`guardarOEstadoDaVista`);
// 6. **a recusa com tela própria** (a portaria: `AdmissionPending`) não fica no
//    modal: leva à espera, como antes.
//
// Não há Rust do outro lado: ela diz que o modal conduz o caminho de entrada
// que já existe, e não que um servidor de verdade aceite alguém.
//
//   node apps/seele-app/bancada/entrar-em-mais-um.cjs [pasta-de-saida]
//
// O retrato do modal aberto vai a `<pasta>/entrar-em-mais-um.png` (por padrão a
// pasta temporária do sistema). Sai com 0 só se todos os casos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "entrar-em-mais-um-"));
fs.mkdirSync(saida, { recursive: true });

const LINK_CHEIO = "seele://cheio.exemplo.br:8383?convite=AAA";
const LINK_BOM = "seele://lia.exemplo.br:8383?convite=BBB";
const LINK_PORTARIA = "seele://porta.exemplo.br:8383?convite=CCC";

const sessao = (id, nome, endereco, naVista) => ({
  carimbo: { sessao: id, geracao: 1 }, endereco, nome, na_vista: naVista, foco_de_voz: id === 1,
  na_sala_de_voz: id === 1 ? "Sala principal" : null, onde: "Outro", enlace: "online", encerrada: null,
  nao_lidas: 0, mudou: false,
});

const RETRATO_1 = retrato({ server: "Casa do Lago", carimbo: { sessao: 1, geracao: 1 } });
const RETRATO_2 = retrato({ server: "Oficina da Lia", carimbo: { sessao: 2, geracao: 1 } });

/** A ponte do Tauri na página: as respostas fixas, e as que mudam com o caso. */
function ponte({ fixas, retrato1, retrato2, sessaoUm, sessaoDois, links }) {
  const ouvintes = new Map();
  window.__chamadas = [];
  window.__sessoes = [sessaoUm];
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        window.__chamadas.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) });
        switch (cmd) {
          case "sessoes":
            return window.__sessoes;
          case "snapshot":
            return window.__sessoes.some((s) => s.carimbo.sessao === 2 && s.na_vista) ? retrato2 : retrato1;
          case "ver_sessao":
            return { carimbo: { sessao: args.sessao, geracao: 1 }, vista: 10 + args.sessao, snapshot: args.sessao === 2 ? retrato2 : retrato1 };
          case "ler_entrada":
            if (args.texto === "K9P2-XXXX") return "CodigoComErro";
            if (args.texto.startsWith("seele://")) return { Convite: args.texto };
            return { Endereco: args.texto };
          case "analisar_convite":
            return { alvo: links[args.link] ?? "x:1", token: "token-do-convite", para_entrar: null };
          case "connect":
            if (args.server === links["seele://cheio.exemplo.br:8383?convite=AAA"]) {
              throw { error: { Refused: { reason: "ServerFull" } }, trail: [] };
            }
            if (args.server === links["seele://porta.exemplo.br:8383?convite=CCC"]) {
              throw { error: { Refused: { reason: "AdmissionPending" } }, trail: [] };
            }
            window.__sessoes = [{ ...sessaoUm, na_vista: false }, { ...sessaoDois, na_vista: true }];
            return { snapshot: retrato2, veredito: "Novo", geracao: 2, carimbo: { sessao: 2, geracao: 1 } };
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
    return Boolean(no) && !no.hidden;
  };
  return {
    modal: visivel("entrar-mais"),
    sessao: visivel("tela-sessao"),
    auth: visivel("tela-auth"),
    espera: visivel("tela-auth") && document.getElementById("tela-auth").dataset.modo === "espera",
    boot: visivel("tela-boot"),
    foco: document.activeElement?.id ?? null,
    erro: visivel("entrar-mais-erro") ? document.getElementById("entrar-mais-erro").textContent : null,
    campo: document.getElementById("entrar-mais-campo").value,
    vista: vistaDaJanela.sessao,
    titulo: document.getElementById("entrar-mais-titulo").textContent,
    guardado: estadoPorSessao.get(1)?.campo ?? null,
    saidas: window.__chamadas.filter((c) => ["disconnect", "encerrar_sessao"].includes(c.cmd)).map((c) => c.cmd),
    connects: window.__chamadas.filter((c) => c.cmd === "connect").map((c) => ({ server: c.args.server, segredo: c.args.joinSecret })),
  };
}

async function colarEEntrar(aba, texto) {
  await aba.fill("#entrar-mais-campo", texto);
  // VER SERVIDOR lê o texto; a prévia, quando a leitura passa, tem o ENTRAR.
  await aba.click("#entrar-mais-entrar");
  await aba.waitForTimeout(300);
  if (await aba.evaluate(() => document.getElementById("entrar-mais").dataset.passo === "previa")) {
    await aba.click("#adicionar-previa-entrar");
  }
  await aba.waitForTimeout(500);
  return aba.evaluate(lerATela);
}

/** O `+`, e a escolha do convite. */
async function abrirOConvite(aba) {
  await aba.click("#trilha-adicionar");
  await aba.waitForTimeout(150);
  await aba.click("#adicionar-convite");
  await aba.waitForTimeout(150);
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await chromium.launch({ headless: true });
  const aba = await navegador.newPage({ viewport: { width: 1280, height: 860 } });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));

  const links = { [LINK_CHEIO]: "cheio.exemplo.br:8383", [LINK_BOM]: "lia.exemplo.br:8383", [LINK_PORTARIA]: "porta.exemplo.br:8383" };
  await aba.addInitScript(ponte, {
    fixas: respostas(),
    retrato1: RETRATO_1,
    retrato2: RETRATO_2,
    sessaoUm: sessao(1, "Casa do Lago", "127.0.0.1:8383", true),
    sessaoDois: sessao(2, "Oficina da Lia", "lia.exemplo.br:8383", true),
    links,
  });
  await aba.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await aba.waitForTimeout(700);

  // A sessão 1 na vista, desenhada, com as várias sessões do contrato e um
  // rascunho no campo — como a janela fica depois de uma entrada.
  await aba.evaluate(async (r) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    porNaVista({ sessao: 1, geracao: 1 });
    entrarNaGeracao(1);
    desenhar(r);
    await recarregarSessoes();
    document.getElementById("campo-mensagem").value = "rascunho da Casa do Lago";
  }, RETRATO_1);
  await aba.waitForTimeout(400);

  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };

  // 1. abre
  await abrirOConvite(aba);
  let tela = await aba.evaluate(lerATela);
  const tituloDoConvite = await aba.evaluate(() => FRASES_DE_ADICIONAR.convite);
  confere("abre por cima da sessão, com o foco no campo",
    tela.modal && tela.sessao && tela.foco === "entrar-mais-campo" && tela.titulo === tituloDoConvite, tela);
  await aba.fill("#entrar-mais-campo", LINK_BOM);
  await aba.screenshot({ path: path.join(saida, "entrar-em-mais-um.png") });
  await aba.fill("#entrar-mais-campo", "");

  // 2. a recusa da leitura
  tela = await colarEEntrar(aba, "K9P2-XXXX");
  const fraseDoCodigo = await aba.evaluate(() => ENTRADA_COLADA.CodigoComErro);
  confere("a recusa da leitura fica no modal, com o texto no campo",
    tela.modal && tela.sessao && tela.erro === fraseDoCodigo && tela.campo === "K9P2-XXXX" && tela.connects.length === 0, tela);

  // 3. a recusa do servidor
  tela = await colarEEntrar(aba, LINK_CHEIO);
  const fraseCheio = await aba.evaluate(() => fraseDeErro({ Refused: { reason: "ServerFull" } }));
  confere("a recusa do servidor fica no modal, e a sessão de antes continua",
    tela.modal && tela.sessao && !tela.boot && tela.erro === fraseCheio && tela.vista === 1 &&
      tela.saidas.length === 0 && tela.connects.at(-1)?.segredo === "token-do-convite" && tela.campo === "", tela);
  await aba.screenshot({ path: path.join(saida, "entrar-em-mais-um-recusa.png") });

  // 4. Escape fecha, e o foco volta ao +
  await aba.keyboard.press("Escape");
  await aba.waitForTimeout(150);
  tela = await aba.evaluate(lerATela);
  confere("Escape fecha e devolve o foco ao +", !tela.modal && tela.sessao && tela.foco === "trilha-adicionar", tela);

  // 5. o sucesso (depois de uma tentativa, o modal reabre nas duas escolhas)
  await abrirOConvite(aba);
  tela = await colarEEntrar(aba, LINK_BOM);
  await aba.waitForTimeout(300);
  tela = await aba.evaluate(lerATela);
  confere("o sucesso fecha o modal e vai à sessão nova, sem desconectar a de antes",
    !tela.modal && !tela.auth && tela.sessao && tela.vista === 2 && tela.saidas.length === 0 &&
      tela.guardado === "rascunho da Casa do Lago", tela);
  const placas = await aba.evaluate(async () => (await invoke("sessoes")).map((s) => s.nome));
  confere("as duas sessões continuam abertas na trilha", placas.length === 2, placas);

  // 6. a recusa com tela própria: volta à sessão 1, abre o modal, e a portaria pede espera.
  await aba.evaluate(async () => {
    window.__sessoes = window.__sessoes.map((s) => ({ ...s, na_vista: s.carimbo.sessao === 1 }));
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    await verSessao(1);
  });
  await aba.waitForTimeout(300);
  await abrirOConvite(aba);
  tela = await colarEEntrar(aba, LINK_PORTARIA);
  confere("a espera da portaria não fica no modal: vai à tela dela", !tela.modal && tela.espera && tela.erro === null, tela);

  await navegador.close();
  servidor.close();
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok).map(([nome]) => nome);
  console.log(JSON.stringify({ casos, erros_de_pagina: erros, retrato: path.join(saida, "entrar-em-mais-um.png") }, null, 2));
  process.exit(reprovados.length === 0 && erros.length === 0 ? 0 : 1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
