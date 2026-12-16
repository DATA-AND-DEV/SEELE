// **O painel da chamada acima do nome** (Interface 2.0, protótipo aprovado
// `CallPanel.tsx`; `painel-chamada.js`).
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// (`telas.cjs`) e a pessoa na «Sala principal» da «Casa do Lago»:
//
// 1. **com a grade fora da tela, o painel aparece** acima dos canais: «Conexão
//    boa», a sala, o servidor, e os controles; o SAIR do operador continua à
//    vista (peça do núcleo, §10). Na moldura do Ramal (2.0.7, o protótipo
//    manda) não há bloco do operador à vista: o perfil fica no pé da coluna;
// 2. **os botões são os do operador**: o microfone da faixa é o `botao-mudo`,
//    que sobe para ela, e apertá-lo chama `set_muted` pelo caminho de sempre;
// 3. **o nome da sala leva de volta à chamada**: a grade aparece, e a faixa
//    fica (a grade do Ramal não tem controles próprios); fechar a grade a
//    mantém;
// 4. **persiste ao trocar de canal**;
// 5. **a qualidade acompanha o núcleo**: com o aviso aceso, «Conexão
//    instável», e a frase do lado no `title`; sem a ponte, «Conexão caiu»;
// 6. **sair da chamada é o SAIR DA SALA** (`leave_voice_room`), com perigo;
// 6b. **o cabeçalho do canal** (2.0.2): só o canal, sem o servidor acima;
// 7. **com a voz noutra sessão**, o painel diz a sala e o servidor de lá, e
//    sair sai da sala de lá, pelo carimbo dela, sem trocar a vista; o sair do
//    servidor fica só no menu do servidor;
// 8. **fora da voz**, microfone e som ficam indisponíveis sem alterar as
//    preferências. Ao voltar a uma sala, os mesmos botões voltam a funcionar.
//
//   node apps/seele-app/bancada/painel-da-chamada.cjs [pasta-de-saida]
//
// Retratos em `<pasta>/painel-*.png`. Sai com 0 só se todos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "painel-"));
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
        if (cmd === "sessoes") return window.__sessoes ?? null;
        if (cmd === "microfones" || cmd === "saidas") return [];
        return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

function lerOPainel() {
  const visivel = (no) => Boolean(no) && !no.hidden && no.checkVisibility();
  const sairDoPainel = () => ["operador-sair", "painel-chamada-sair"]
    .map((id) => document.getElementById(id))
    .find((b) => document.getElementById("painel-chamada").contains(b) && visivel(b)) ?? null;
  const p = document.getElementById("painel-chamada");
  const painel = document.getElementById("painel-chamada");
  // Na moldura do Ramal (2.0.7) não há bloco do operador à vista: a faixa
  // fica acima da coluna de canais, e o perfil no pé da coluna.
  const nomeAcima = painel.getBoundingClientRect().bottom <= document.querySelector("#tela-sessao .painel-canais").getBoundingClientRect().top + 1;
  const perfil = document.querySelector("#tela-sessao .ramal-coluna .ramal-conta");
  return {
    visivel: visivel(p),
    origem: p.dataset.origem,
    qualidade: document.getElementById("painel-chamada-qualidade").textContent,
    dataQualidade: document.getElementById("painel-chamada-qualidade").dataset.qualidade,
    porque: document.getElementById("painel-chamada-qualidade").title,
    sala: document.getElementById("painel-chamada-sala-nome").textContent,
    servidor: document.getElementById("painel-chamada-servidor").textContent,
    mudo: document.getElementById("painel-chamada-mudo").getAttribute("aria-label"),
    mudoDoOperador: document.getElementById("botao-mudo").getAttribute("aria-label"),
    // O microfone da faixa é o do operador, que sobe para ela (como o SAIR).
    mudoNaFaixa: painel.contains(document.getElementById("botao-mudo")) && visivel(document.getElementById("botao-mudo")),
    copiaDoMudoAVista: visivel(document.getElementById("painel-chamada-mudo")),
    perfilNaColuna: visivel(perfil) && perfil === perfil.closest(".ramal-coluna").lastElementChild
      && perfil.getBoundingClientRect().right <= painel.getBoundingClientRect().left + 1
      && !document.querySelector('.ramal-cabeca [aria-controls="perfil"], .ramal-cabeca .ramal-trilha-avatar'),
    controlesDaGrade: visivel(document.getElementById("chamada-controles")),
    sairDoServidorNoMenu: Boolean(document.getElementById("menu-servidor-sair")),
    // O SAIR à vista no painel: na chamada desta sessão é o do operador, que
    // sobe para o painel (`abrigarNoPainel`); com a voz noutra sessão, a cópia.
    sair: sairDoPainel()?.getAttribute("aria-label") ?? null,
    sairPerigo: Boolean(sairDoPainel()?.hasAttribute("data-perigo")),
    sairEhODoOperador: sairDoPainel()?.id === "operador-sair",
    // **Nada repetido à vista** (passada visual 2): fora do painel, na área da
    // pessoa, só o microfone, o som e a engrenagem — e o SAIR DO SERVIDOR
    // quando ele não está no painel.
    foraDoPainel: [...document.querySelectorAll("#tela-sessao .operador button")]
      .filter((b) => !painel.contains(b) && visivel(b)).map((b) => b.id),
    // A fileira é `display: contents` (os botões vivem na linha do nome): o
    // SAIR DA SALA dela é quem diz se ela está à vista.
    fileira: document.getElementById("operador-sair").getClientRects().length > 0,
    grade: visivel(document.getElementById("vista-chamada")),
    nomeAcima,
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
    fecharChamada();
  }, R);
  await aba.waitForTimeout(400);

  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };
  const F = await aba.evaluate(() => ({
    q: FRASES_DO_PAINEL_DA_CHAMADA.qualidade,
    // Na moldura do Ramal (2.0.7, marco 3) a saída diz «Sair da sala», como no protótipo.
    sair: document.getElementById("tela-sessao").dataset.moldura === "ramal" ? FRASES_DO_RAMAL.sairDaSala : FRASES_DO_PAINEL_DA_CHAMADA.sair,
    sairDe: FRASES_DO_PAINEL_DA_CHAMADA.sairDe("Sala do fundo", "Oficina da Lia"),
  }));
  const chamadas = (cmd) => aba.evaluate((cmd) => window.__chamadas.filter((c) => c.cmd === cmd), cmd);

  // 1
  let p = await aba.evaluate(lerOPainel);
  confere("com a grade fora da tela, o painel aparece acima dos canais, com a sala e o servidor",
    p.visivel && p.origem === "aqui" && p.qualidade === F.q.boa && p.sala === "Sala principal" &&
      p.servidor === "Casa do Lago" && p.nomeAcima, p);
  // O SAIR do operador é do núcleo (§10): continua à vista com o painel.
  confere("o SAIR do operador continua à vista com o painel", p.fileira, p);
  confere("na chamada desta sessão, o SAIR do painel é o do operador, e não uma cópia", p.sairEhODoOperador, p);
  confere("nada do painel se repete na área da pessoa: o bloco do operador não está à vista, e o perfil está só no pé da coluna",
    JSON.stringify(p.foraDoPainel) === JSON.stringify([]) && p.perfilNaColuna, p);
  await aba.screenshot({ path: path.join(saida, "painel-aqui.png") });
  await aba.locator(".painel-canais").screenshot({ path: path.join(saida, "painel-coluna.png") });

  // 2
  confere("o microfone do painel é o do operador, e não uma cópia", Boolean(p.mudoDoOperador) && p.mudoNaFaixa && !p.copiaDoMudoAVista, p);
  const antesMudo = (await chamadas("set_muted")).length;
  await aba.click("#painel-chamada #botao-mudo");
  await aba.waitForTimeout(200);
  confere("apertar o microfone do painel chama set_muted (é o botão do operador)",
    (await chamadas("set_muted")).length === antesMudo + 1, await chamadas("set_muted"));

  // 3
  await aba.click("#painel-chamada-sala");
  await aba.waitForTimeout(400);
  p = await aba.evaluate(lerOPainel);
  // Na mesma vista do servidor continua sendo possível escolher um canal.
  confere("a grade mantém as salas e a lista de texto na mesma tela",
    await aba.locator(".ramal-voz").isVisible() && await aba.locator("#lista-linhas [data-linha]").first().isVisible(), p);
  confere("o nome da sala leva de volta à chamada, e o painel fica (a grade não tem controles próprios)",
    p.grade && p.visivel && !p.controlesDaGrade, p);
  await aba.evaluate(() => fecharChamada());
  await aba.waitForTimeout(300);
  p = await aba.evaluate(lerOPainel);
  confere("fechar a grade traz o painel de volta", !p.grade && p.visivel && p.fileira, p);

  // 4
  await aba.click('#lista-linhas button[data-linha="2"]');
  await aba.waitForTimeout(400);
  p = await aba.evaluate(lerOPainel);
  confere("o painel persiste ao trocar de canal", p.visivel && p.sala === "Sala principal", p);

  // O canal só no alto, numa linha só (2.0.2): o nome do canal, sem o
  // servidor acima dele (que a coluna de canais já diz) e sem «conversa do
  // servidor». O desenho inteiro do alto é da bancada `alto-da-conversa.cjs`.
  const cabeca = await aba.evaluate(() => {
    const nome = document.getElementById("linha-nome");
    const barra = nome.closest(".linha-barra");
    return {
      semServidor: !document.getElementById("linha-servidor") && !barra.textContent.includes("Casa do Lago"),
      frase: barra.textContent.includes("conversa do servidor"),
      canal: nome.textContent.trim(),
    };
  });
  confere("o cabeçalho do canal diz só o canal, sem o servidor acima",
    cabeca.semServidor && !cabeca.frase && cabeca.canal.length > 0, cabeca);

  // 5
  await aba.evaluate((r) => {
    window.__retrato = { ...r, qualidade: { aviso: { lado: "DaLigacao" } } };
    desenhar(window.__retrato);
  }, R);
  await aba.waitForTimeout(200);
  p = await aba.evaluate(lerOPainel);
  confere("com o aviso aceso, «Conexão instável», e a frase no title",
    p.qualidade === F.q.instavel && p.dataQualidade === "instavel" && p.porque.length > 0, p);
  await aba.evaluate((r) => {
    window.__retrato = { ...r, link: "Bateria(30)" };
    desenhar(window.__retrato);
  }, R);
  await aba.waitForTimeout(200);
  p = await aba.evaluate(lerOPainel);
  confere("sem a ponte, «Conexão caiu»", p.qualidade === F.q.caiu && p.dataQualidade === "caiu", p);
  await aba.evaluate((r) => {
    window.__retrato = r;
    desenhar(r);
  }, R);
  await aba.waitForTimeout(200);

  // 6
  p = await aba.evaluate(lerOPainel);
  confere("sair da chamada é perigo", p.sairPerigo, p);
  const antesSair = (await chamadas("leave_voice_room")).length;
  await aba.click("#painel-chamada #operador-sair");
  await aba.waitForTimeout(300);
  confere("sair da chamada chama leave_voice_room", (await chamadas("leave_voice_room")).length === antesSair + 1,
    await chamadas("leave_voice_room"));

  // 7 — a voz numa sala de outra sessão; esta, sem sala.
  await aba.evaluate((r) => {
    const semSala = { ...r, voice_rooms: r.voice_rooms.map((v) => ({ ...v, occupied_by_us: false, people: [] })) };
    window.__retrato = semSala;
    window.__sessoes = sessoesNaTela = [
      { carimbo: { sessao: 1, geracao: 1 }, nome: "Casa do Lago", endereco: "a", na_vista: true, foco_de_voz: false, na_sala_de_voz: null, enlace: "online" },
      { carimbo: { sessao: 2, geracao: 3 }, nome: "Oficina da Lia", endereco: "b", na_vista: false, foco_de_voz: true, na_sala_de_voz: "Sala do fundo", enlace: "online" },
    ];
    desenhar(semSala);
  }, R);
  // Um quadro a mais, como o laço do app faria: um desenho atrasado do quadro
  // anterior (o dos retratos) pode chegar depois deste.
  await aba.waitForTimeout(300);
  await aba.evaluate(() => desenhar(window.__retrato));
  await aba.waitForTimeout(100);
  p = await aba.evaluate(lerOPainel);
  confere("com a voz noutra sessão, o painel diz a sala e o servidor de lá",
    p.visivel && p.origem === "outra" && p.sala === "Sala do fundo" && p.servidor === "Oficina da Lia" && p.sair === F.sair, p);
  // Esta sessão está fora de sala: o SAIR do operador (sair do servidor) volta
  // à linha da pessoa, à vista, e o do painel é o da sala de lá.
  confere("com a voz noutra sessão, o SAIR do operador (sair do servidor) não fica à vista: ele é do menu do servidor",
    !p.fileira && !p.sairEhODoOperador && !p.foraDoPainel.includes("operador-sair") && p.sairDoServidorNoMenu, p);
  await aba.locator(".painel-canais").screenshot({ path: path.join(saida, "painel-outra-sessao.png") });
  const antes7 = (await chamadas("leave_voice_room")).length;
  await aba.click("#painel-chamada-sair");
  await aba.waitForTimeout(300);
  const saidas = await chamadas("leave_voice_room");
  const ultima = saidas.at(-1);
  confere("sair sai da sala de lá, pelo carimbo dela, sem trocar a vista",
    saidas.length === antes7 + 1 && ultima?.args?.carimbo?.sessao === 2 && ultima?.args?.carimbo?.geracao === 3 &&
      (await chamadas("ver_sessao")).length === 0, { saidas });

  // 8. O fim da voz na outra sessão deixa a faixa sem uma sala.
  const audio = () => aba.evaluate(() => ({
    origem: document.getElementById("painel-chamada").dataset.origem,
    modos: document.querySelector("#painel-chamada .ramal-modos").disabled,
    botoes: ["botao-mudo", "botao-surdo"].map((id) => {
      const b = document.getElementById(id);
      return {
        estado: b.dataset.ramalEstado, ligado: b.dataset.ramalLigado,
        indisponivel: b.getAttribute("aria-disabled") === "true",
        rotulo: b.getAttribute("aria-label"), dica: b.title,
      };
    }),
    comandos: window.__chamadas.filter(({ cmd }) => cmd === "set_muted" || cmd === "set_total_isolation").length,
  }));
  const remota = await audio();
  confere("a voz noutro servidor mantém os controles de áudio disponíveis",
    remota.origem === "outra" && !remota.modos && remota.botoes.every((b) => !b.indisponivel), remota);
  await aba.evaluate(() => {
    window.__sessoes = sessoesNaTela = [sessoesNaTela[0]];
    desenhar(window.__retrato);
  });
  const fora = await audio();
  confere("fora da voz, microfone e som indicam Indisponível na tela, no leitor e na dica",
    fora.origem === "fora" && fora.modos && fora.botoes.every((b) =>
      b.indisponivel && b.estado === "Indisponível" && b.ligado === "nao" &&
      b.rotulo.includes(b.estado) && b.dica.includes(b.estado)), fora);
  for (const id of ["botao-mudo", "botao-surdo"]) {
    const botao = aba.locator("#" + id);
    await botao.evaluate((b) => b.click());
    await botao.focus();
    await aba.keyboard.press("Enter");
    await aba.keyboard.press("Space");
  }
  const depois = await audio();
  confere("clique, Enter e espaço fora da voz preservam as preferências de áudio",
    depois.comandos === remota.comandos && depois.origem === "fora", depois);
  await aba.evaluate((r) => {
    window.__retrato = { ...r, muted: true, total_isolation: true };
    desenhar(window.__retrato);
  }, R);
  const volta = await audio();
  confere("ao entrar, a faixa lê de novo o microfone e o som da sessão",
    volta.origem === "aqui" && !volta.modos && volta.botoes.every((b) => !b.indisponivel) &&
      volta.botoes[0].estado === "Mudo" && volta.botoes[1].estado === "Desligado", volta);
  await aba.click("#painel-chamada #botao-mudo", { timeout: 3000 });
  await aba.click("#painel-chamada #botao-surdo", { timeout: 3000 });
  const fim = await audio();
  confere("os dois botões voltam a responder dentro da sala", fim.comandos === volta.comandos + 2, fim);

  await navegador.close();
  servidor.close();
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok).map(([nome]) => nome);
  console.log(JSON.stringify({ casos, erros_de_pagina: erros, retratos: saida }, null, 2));
  process.exit(reprovados.length === 0 && erros.length === 0 ? 0 : 1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
