// **O alto da conversa numa linha só** (2.0.2, pedido do dono: «o nome do
// servidor aparece em cima do título e deixa um negócio meio desproporcional
// do título do canal de texto […] Tem que tirar isso daí»).
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// (`telas.cjs`), na «Casa do Lago», canal «geral»:
//
// 1. **o servidor não está no alto da conversa**: nem o `#linha-servidor` da
//    2.0, nem o nome dele em parte alguma da barra do canal;
// 2. **uma linha só**: a caixa do `#`, o nome do canal e a lupa têm o mesmo
//    meio na altura;
// 3. **os três topos têm a mesma altura**: a linha de baixo do alto da coluna
//    de canais, da conversa e dos membros cai no mesmo pixel;
// 4. **a lupa tem o tamanho dos outros ícones**: área de clique de 36 e o
//    desenho com 20 (era 14, minúsculo), e o nome acessível;
// 5. **o botão do canto dos membros se explica**: 36 de lado, no meio da
//    altura do topo, com nome e `title`, e o desenho na cor dos rótulos (era a
//    tinta escura de cima do acento, um quadrado apagado no tema escuro); e,
//    recolhida a lista, ele continua no meio do topo, com a linha de baixo;
// 6. **o alto da chamada segue o canal**: sem o servidor acima da sala, o
//    nome da sala no meio da faixa de 72 e a linha de baixo na altura das
//    outras duas colunas.
//
//   node apps/seele-app/bancada/alto-da-conversa.cjs [pasta-de-saida]
//
// Retratos em `<pasta>/alto-*.png`. Sai com 0 só se todos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "alto-"));
fs.mkdirSync(saida, { recursive: true });

function ponte({ fixas, retrato1 }) {
  window.__retrato = retrato1;
  window.__TAURI__ = {
    core: {
      invoke: async (cmd) => {
        if (cmd === "snapshot") return window.__retrato;
        if (cmd === "onde_estou") return "Outro";
        if (cmd === "sessoes") return null;
        if (cmd === "microfones" || cmd === "saidas") return [];
        return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

/** As medidas do alto, lidas da página. */
function lerOAlto() {
  const caixa = (no) => {
    const r = no.getBoundingClientRect();
    return { topo: r.top, base: r.bottom, meio: r.top + r.height / 2, largura: r.width, altura: r.height };
  };
  const barra = document.querySelector("#vista-conversa > .linha-barra");
  const cerquilha = barra.querySelector(".linha-barra-cerquilha");
  const nome = document.getElementById("linha-nome");
  const lupa = document.getElementById("botao-buscar");
  const desenhoDaLupa = lupa.querySelector("svg");
  const recolher = document.getElementById("pessoas-recolher");
  const cartela = document.querySelector("#tela-sessao .pessoas-cartela");
  // A cor dos rótulos, resolvida pelo navegador, para comparar com a do botão.
  const prova = document.createElement("span");
  prova.style.color = "var(--seele-rotulo-painel)";
  document.getElementById("tela-sessao").append(prova);
  const corDosRotulos = getComputedStyle(prova).color;
  prova.remove();
  return {
    temOVelho: Boolean(document.getElementById("linha-servidor")),
    servidorNaBarra: barra.textContent.includes("Casa do Lago"),
    canal: nome.textContent.trim(),
    cerquilha: caixa(cerquilha),
    nome: caixa(nome),
    lupa: { ...caixa(lupa), nomeAcessivel: lupa.getAttribute("aria-label") ?? "" },
    desenhoDaLupa: caixa(desenhoDaLupa),
    bases: {
      // O alto da coluna de canais. Na moldura do Ramal (2.0.7) o servidor
      // virou a faixa do alto, de largura inteira, e o topo desta coluna é o
      // cabeçalho «Canais de texto» (decisão do Leif, dono do teste, 11/12):
      // muda só a peça medida; a regra (três linhas no mesmo pixel) é a mesma.
      canais: caixa(document.querySelector("#tela-sessao .painel-canais .canais-cabeca-linhas")).base,
      conversa: caixa(barra).base,
      membros: caixa(cartela).base,
    },
    recolher: recolher
      ? {
          ...caixa(recolher),
          nomeAcessivel: recolher.getAttribute("aria-label") ?? "",
          titulo: recolher.title,
          cor: getComputedStyle(recolher).color,
          desenho: caixa(recolher.querySelector("svg")),
        }
      : null,
    cartela: caixa(cartela),
    corDosRotulos,
  };
}

/** As medidas do alto da chamada (a grade aberta). */
function lerOAltoDaChamada() {
  const barra = document.querySelector("#vista-chamada .vista-chamada-barra");
  const placa = barra.querySelector(".chamada-placa");
  const nome = document.getElementById("chamada-nome");
  const topo = barra.getBoundingClientRect().top;
  const linha = getComputedStyle(barra, "::after");
  const icone = getComputedStyle(barra, "::before");
  const r = nome.getBoundingClientRect();
  return {
    placaAVista: placa.checkVisibility(),
    servidorAVista: [...barra.querySelectorAll("*")].some((no) => no.checkVisibility() && no.textContent.trim() === "Casa do Lago"),
    sala: nome.textContent.trim(),
    meioDoNome: r.top + r.height / 2 - topo,
    meioDoIcone: parseFloat(icone.top) + parseFloat(icone.height) / 2,
    linha: topo + parseFloat(linha.top) + parseFloat(linha.height),
    membros: document.querySelector("#tela-sessao .pessoas-cartela").getBoundingClientRect().bottom,
  };
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const navegador = await chromium.launch({ headless: true });
  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };
  const erros = [];

  // Duas larguras de computador: a do notebook e a da tela grande.
  for (const [largura, altura] of [[1280, 800], [1600, 960]]) {
    const aba = await navegador.newPage({ viewport: { width: largura, height: altura } });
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
    // Na moldura do Ramal (2.0.7, marco 2, decisão 6 do Leif) a coluna fixa
    // dos membros sai da tela: o mesmo painel abre pela porta de Pessoas da
    // trilha. Abre-se antes de medir; as afirmações são as mesmas.
    if (await aba.locator('#tela-sessao[data-moldura="ramal"]').count()) {
      await aba.click(".trilha .ramal-trilha-pessoas");
      await aba.waitForTimeout(200);
    }
    const em = ` (${largura} px)`;

    const a = await aba.evaluate(lerOAlto);
    // 1
    confere(`o servidor não está no alto da conversa${em}`, !a.temOVelho && !a.servidorNaBarra && a.canal === "geral", a);
    // 2
    const desalinho = Math.max(Math.abs(a.nome.meio - a.cerquilha.meio), Math.abs(a.lupa.meio - a.cerquilha.meio));
    confere(`o #, o canal e a lupa numa linha só${em}`, desalinho <= 1.5, { desalinho, ...a });
    // 3
    const bases = Object.values(a.bases);
    confere(`as linhas de baixo dos três topos caem no mesmo pixel${em}`,
      Math.max(...bases) - Math.min(...bases) <= 1, a.bases);
    // 4
    confere(`a lupa tem área de clique de 36 e desenho de 20, com nome${em}`,
      a.lupa.largura >= 36 && a.lupa.altura >= 36 && a.desenhoDaLupa.largura >= 20 && a.lupa.nomeAcessivel.length > 0, a.lupa);
    // 5
    const r = a.recolher;
    confere(`o botão do canto dos membros se explica: 36, no meio do topo, com nome, title e a cor dos rótulos${em}`,
      Boolean(r) && r.largura === 36 && r.altura === 36 && Math.abs(r.meio - a.cartela.meio) <= 1.5 &&
        r.nomeAcessivel.length > 0 && r.titulo.length > 0 && r.cor === a.corDosRotulos && r.desenho.largura >= 20,
      { recolher: r, cartela: a.cartela, cor: a.corDosRotulos });
    await aba.locator("#tela-sessao").screenshot({ path: path.join(saida, `alto-conversa-${largura}.png`) });

    // 5b. recolhida
    await aba.click("#pessoas-recolher");
    await aba.waitForTimeout(200);
    const recolhida = await aba.evaluate(() => {
      const painel = document.querySelector("#tela-sessao .painel-pessoas");
      const topo = painel.getBoundingClientRect().top;
      const b = document.getElementById("pessoas-recolher").getBoundingClientRect();
      const primeiro = painel.querySelector(".pessoas-mini > *")?.getBoundingClientRect() ?? null;
      return {
        recolhida: document.getElementById("tela-sessao").dataset.pessoasRecolhidas,
        meio: b.top + b.height / 2 - topo,
        linha: getComputedStyle(painel).backgroundPositionY,
        primeiroAbaixoDaLinha: primeiro ? primeiro.top - topo >= 72 : null,
      };
    });
    confere(`recolhida, o alternador fica no meio do topo, com a linha de baixo, e os retratos abaixo dela${em}`,
      recolhida.recolhida === "sim" && Math.abs(recolhida.meio - 36) <= 1 && recolhida.linha === "71px" && recolhida.primeiroAbaixoDaLinha === true,
      recolhida);
    await aba.click("#pessoas-recolher");
    await aba.waitForTimeout(200);

    // 6
    await aba.evaluate(() => abrirChamada());
    await aba.waitForTimeout(400);
    const c = await aba.evaluate(lerOAltoDaChamada);
    confere(`o alto da chamada não diz o servidor acima da sala${em}`, !c.placaAVista && !c.servidorAVista && c.sala === "Sala principal", c);
    // Na moldura do Ramal (2.0.7, marco 2, item 4), da janela de 1201 × 681
    // para cima, a chamada abre no painel da sala, ao lado das salas, e não
    // mais no alto da coluna da conversa: o alto dela é o cabeçalho do painel
    // («Conectada à voz», a sala e Recolher). Mede-se esse alto (posição); a
    // regra do servidor (acima) é a mesma.
    const aoLado = await aba.evaluate(() => document.getElementById("tela-sessao").dataset.ramalChamadaAoLado === "sim");
    if (aoLado) {
      const p = await aba.evaluate(() => {
        const caixa = (no) => no?.getBoundingClientRect() ?? null;
        const cabeca = document.querySelector("#tela-sessao .ramal-sala .ramal-sala-cabeca");
        const nome = cabeca?.querySelector("h2");
        const r = caixa(nome), h = caixa(cabeca);
        return {
          nome: nome?.textContent.trim() ?? null,
          nomeAVista: Boolean(nome?.checkVisibility()),
          nomeNaCabeca: Boolean(r && h && r.top >= h.top && r.bottom <= h.bottom),
          painel: caixa(document.querySelector("#tela-sessao .ramal-sala"))?.top ?? null,
          salas: caixa(document.querySelector("#tela-sessao .ramal-voz"))?.top ?? null,
          grade: Boolean(document.querySelector("#tela-sessao .ramal-sala > #vista-chamada:not([hidden])")),
        };
      });
      confere(`o nome da sala no alto do painel da sala, com a chamada nele${em}`,
        p.nome === "Sala principal" && p.nomeAVista && p.nomeNaCabeca && p.grade, p);
      confere(`o alto do painel da sala na altura do alto das salas${em}`, Math.abs(p.painel - p.salas) <= 1, p);
    } else {
      confere(`o nome da sala e o alto-falante no meio da faixa de 72${em}`,
        Math.abs(c.meioDoNome - 36) <= 1.5 && Math.abs(c.meioDoIcone - 36) <= 0.5, c);
      confere(`a linha de baixo do alto da chamada na altura da dos membros${em}`, Math.abs(c.linha - c.membros) <= 1, c);
    }
    await aba.locator("#tela-sessao").screenshot({ path: path.join(saida, `alto-chamada-${largura}.png`) });
    await aba.close();
  }

  confere("sem erro na página", erros.length === 0, erros);
  await navegador.close();
  servidor.close();
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok);
  for (const [nome, ok] of Object.entries(casos)) console.log(`${ok ? "ok" : "REPROVOU"} ${nome}`);
  console.log(reprovados.length ? `\n${reprovados.length} reprovado(s)` : "\nalto da conversa: tudo certo");
  process.exit(reprovados.length ? 1 : 0);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
