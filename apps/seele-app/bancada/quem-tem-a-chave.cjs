// **Quem tem a chave** (ADR 0076, a lista de quem tem a chave): o painel do
// selo «Servidor cego» com a lista que o servidor guarda e o Rust confere
// (`snapshot.cego.lista`, `seele_proto::quem_tem_a_chave::ListaConferida`).
//
// # O que ela prova
//
// A casca do desktop num Chromium do Playwright, com a ponte do Tauri simulada
// (`telas.cjs`), e a mesma tela na casca do celular:
//
// 1. **tudo confere**: o resumo diz quantas pessoas têm a chave, cada uma com
//    o nome, quem adicionou e quando («Criou a chave» para a primeira), sem
//    marca nenhuma, e o selo continua neutro;
// 2. **confira**: uma entrega de um app antigo (sem registro) aparece com a
//    marca «Confira» e o porquê, sem alarme;
// 3. **não confere**: uma entrada adulterada e uma entrega sumida deixam o
//    selo vermelho («atenção»), abrem o painel sozinho uma vez, e o alarme diz
//    em palavras simples o que fazer; a pessoa adulterada vem primeiro, com
//    «Não confere»;
// 4. **servidor 2.0.0**: sem a lista (`lista: null`), o painel diz que este
//    servidor ainda não mostra a lista, e nada mais;
// 5. **os detalhes ficam recolhidos**: o código para ler em voz alta, a
//    impressão e as entregas só aparecem ao abrir «Detalhes para conferir»;
// 6. **sem jargão**: nada do painel diz «época», «envelope», «X25519»,
//    «Ed25519» nem «assinatura digital»;
// 7. **o celular**: o mesmo painel, na largura toda, sem rolar de lado.
//
//   node apps/seele-app/bancada/quem-tem-a-chave.cjs [pasta-de-saida]
//
// Retratos em `<pasta>/quem-tem-a-chave-*.png`. Sai com 0 só se todos passarem.

"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");

const saida = process.argv[2] ?? fs.mkdtempSync(path.join(os.tmpdir(), "quem-tem-a-chave-"));
fs.mkdirSync(saida, { recursive: true });

function ponte({ fixas, retrato1, celular }) {
  window.__retrato = retrato1;
  if (celular) {
    new MutationObserver((_, o) => {
      if (!document.documentElement) return;
      document.documentElement.dataset.casca = "celular";
      o.disconnect();
    }).observe(document, { childList: true });
  }
  window.__TAURI__ = {
    core: {
      invoke: async (cmd) => {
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

// 3 de dezembro de 2026, à tarde (segundos).
const DIA = 1796328000;
const linha = (epoca, por, quando, situacao = "Conferida") => ({ epoca, por, quando, situacao });
const pessoa = (pessoa, nome, extra = {}) => ({
  pessoa,
  nome,
  tem_a_atual: true,
  adicionada_por: 1,
  nome_de_quem_adicionou: "Alex",
  quando: DIA + pessoa * 600,
  criou_a_chave: false,
  impressao: `${(0xa1b2 + pessoa).toString(16)} ${(0xc3d4 + pessoa).toString(16)} ${(0xe5f6 + pessoa).toString(16)}`,
  situacao: "Conferida",
  linhas: [linha(1, 1, DIA + pessoa * 600)],
  ...extra,
});
const alex = pessoa(1, "Alex", {
  criou_a_chave: true,
  adicionada_por: 1,
  quando: DIA,
  linhas: [linha(1, 1, DIA)],
});
const lia = pessoa(2, "Lia");
const rafa = pessoa(3, "Rafa", { adicionada_por: 2, nome_de_quem_adicionou: "Lia", linhas: [linha(1, 2, DIA + 1800)] });

const LISTAS = {
  confere: {
    pessoas: [alex, lia, rafa],
    sumidas: [],
    duas_origens: false,
    codigo: "3f9a 07c2 b1e4 5d60",
    alarmes: 0,
    para_conferir: 0,
  },
  confira: {
    pessoas: [
      alex,
      lia,
      pessoa(3, "Rafa", {
        adicionada_por: null,
        nome_de_quem_adicionou: null,
        quando: null,
        impressao: null,
        situacao: "SemRegistro",
        linhas: [linha(1, null, null, "SemRegistro")],
      }),
    ],
    sumidas: [],
    duas_origens: false,
    codigo: "8e21 c4d0 19ab 7f35",
    alarmes: 0,
    para_conferir: 1,
  },
  alarme: {
    pessoas: [
      alex,
      lia,
      pessoa(7, "Visitante", {
        adicionada_por: 2,
        nome_de_quem_adicionou: "Lia",
        situacao: { NaoConfere: "Assinatura" },
        linhas: [linha(1, 2, DIA + 4200, { NaoConfere: "Assinatura" })],
      }),
    ],
    sumidas: [{ epoca: 1, para: 3 }],
    duas_origens: false,
    codigo: "d07e 5512 aa90 3c6b",
    alarmes: 1,
    para_conferir: 0,
  },
};

function lerOPainel() {
  const visivel = (no) => Boolean(no) && !no.hidden && no.checkVisibility();
  const painel = document.getElementById("cego-painel");
  const selo = document.getElementById("cego-selo");
  const detalhes = document.getElementById("cego-quem-detalhes");
  return {
    painel: visivel(painel),
    selo: selo?.textContent ?? null,
    seloAlarme: selo?.dataset.alarme ?? null,
    bloco: visivel(document.getElementById("cego-quem")),
    estado: document.getElementById("cego-quem")?.dataset.lista ?? null,
    resumo: visivel(document.getElementById("cego-quem-resumo")) ? document.getElementById("cego-quem-resumo").textContent : "",
    alarme: visivel(document.getElementById("cego-quem-alarme")) ? document.getElementById("cego-quem-alarme").textContent : "",
    pessoas: [...document.querySelectorAll("#cego-quem-lista .cego-quem-pessoa")].map((li) => ({
      nome: li.querySelector(".cego-quem-nome")?.textContent,
      situacao: li.dataset.situacao,
      marca: li.querySelector(".cego-quem-marca")?.textContent ?? null,
      origem: li.querySelector(".cego-quem-origem")?.textContent,
      porque: li.querySelector(".cego-quem-porque")?.textContent ?? null,
    })),
    detalhesAbertos: Boolean(detalhes?.open),
    codigoVisivel: visivel(document.getElementById("cego-quem-codigo")),
    codigo: document.getElementById("cego-quem-codigo")?.textContent ?? null,
    texto: painel?.innerText ?? "",
    rolaDeLado: painel ? painel.scrollWidth > painel.clientWidth + 1 : null,
    largura: painel?.getBoundingClientRect().width ?? 0,
  };
}

async function abrirSessao(navegador, { viewport, celular }) {
  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const aba = await navegador.newPage({ viewport, hasTouch: celular, isMobile: celular });
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  const R = retrato({ server: "Casa do Lago" });
  await aba.addInitScript(ponte, { fixas: respostas(), retrato1: R, celular });
  await aba.goto(`http://127.0.0.1:${servidor.address().port}/`);
  await aba.waitForTimeout(700);
  await aba.evaluate((r) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    desenhar(r);
  }, R);
  await aba.waitForTimeout(300);
  const desenharCom = async (lista, extra = {}) => {
    await aba.evaluate(([r, lista, extra]) => {
      const cego = { tem_a_chave: true, epoca: 1, epocas: [1], esperando: false, aviso_ao_dono: false, recusa: null, marca_das_chaves: 1, lista, ...extra };
      window.__retrato = { ...r, cego };
      desenhar(window.__retrato);
    }, [R, lista, extra]);
    await aba.waitForTimeout(250);
  };
  return { aba, erros, servidor, desenharCom };
}

(async () => {
  const chromium = require("./playwright.cjs").chromium();
  const navegador = await chromium.launch({ headless: true });
  const casos = {};
  const confere = (nome, ok, dado) => {
    casos[nome] = ok;
    if (!ok) console.error(`REPROVOU ${nome}: ${JSON.stringify(dado)}`);
  };

  const { aba, erros, servidor, desenharCom } = await abrirSessao(navegador, { viewport: { width: 1280, height: 860 }, celular: false });
  const F = await aba.evaluate(() => ({
    ...FRASES_DO_CEGO,
    tudo3: FRASES_DO_CEGO.quemTudoConfere(3),
    confira1: FRASES_DO_CEGO.quemConfira(1),
    sumidaRafa: FRASES_DO_CEGO.quemSumida("Rafa"),
    adicionadaPorAlex: FRASES_DO_CEGO.adicionadaPor("Alex"),
    adicionadaPorLia: FRASES_DO_CEGO.adicionadaPor("Lia"),
  }));

  // 1. tudo confere
  await desenharCom(LISTAS.confere);
  let lido = await aba.evaluate(lerOPainel);
  confere("com a lista que confere, o painel não abre sozinho e o selo fica neutro",
    !lido.painel && lido.seloAlarme === "nao" && lido.selo === F.selo, lido);
  await aba.click("#cego-selo");
  await aba.waitForTimeout(250);
  lido = await aba.evaluate(lerOPainel);
  confere("tudo confere: o resumo diz quantas pessoas têm a chave",
    lido.painel && lido.bloco && lido.estado === "confere" && lido.resumo === F.tudo3 && !lido.alarme, lido);
  confere("cada pessoa com o nome, quem adicionou e quando, e a primeira «Criou a chave»",
    lido.pessoas.length === 3 &&
      lido.pessoas.every((p) => p.situacao === "Conferida" && p.marca === null) &&
      lido.pessoas.some((p) => p.nome.startsWith("Alex") && p.origem.startsWith(F.criouAChave)) &&
      lido.pessoas.some((p) => p.nome === "Lia" && p.origem.startsWith(F.adicionadaPorAlex) && /2026/.test(p.origem)) &&
      lido.pessoas.some((p) => p.nome === "Rafa" && p.origem.startsWith(F.adicionadaPorLia)), lido.pessoas);
  confere("quem lê se vê como «você»", lido.pessoas.some((p) => p.nome === `Alex (${F.voce})`), lido.pessoas);
  confere("os detalhes ficam recolhidos", !lido.detalhesAbertos && !lido.codigoVisivel, lido);
  await aba.evaluate(() => document.getElementById("cego-quem").scrollIntoView());
  await aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-confere.png") });

  // 5. detalhes
  await aba.click("#cego-quem-detalhes summary");
  await aba.waitForTimeout(200);
  lido = await aba.evaluate(lerOPainel);
  confere("abertos, os detalhes mostram o código para ler em voz alta",
    lido.detalhesAbertos && lido.codigoVisivel && lido.codigo === LISTAS.confere.codigo && lido.texto.includes(F.codigoExplicacao), lido);
  await aba.evaluate(() => document.getElementById("cego-quem-detalhes").scrollIntoView());
  await aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-detalhes.png") });
  await aba.evaluate(() => { document.getElementById("cego-quem-detalhes").open = false; });

  // 2. confira
  await desenharCom(LISTAS.confira);
  lido = await aba.evaluate(lerOPainel);
  confere("uma entrega de app antigo pede conferência, sem alarme",
    lido.estado === "confira" && lido.resumo === F.confira1 && !lido.alarme && lido.seloAlarme === "nao" &&
      lido.pessoas[0].nome === "Rafa" && lido.pessoas[0].marca === F.situacoes.SemRegistro &&
      lido.pessoas[0].porque === F.explicacoes.SemRegistro && lido.pessoas[0].origem === F.quemAdicionouNaoSeSabe, lido);
  await aba.evaluate(() => document.getElementById("cego-quem").scrollIntoView());
  await aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-confira.png") });

  // 3. não confere: o painel fechado abre sozinho
  await aba.evaluate(() => abrirPainelCego(false));
  await desenharCom(LISTAS.alarme);
  lido = await aba.evaluate(lerOPainel);
  confere("o que não confere deixa o selo vermelho e abre o painel sozinho",
    lido.painel && lido.seloAlarme === "sim" && lido.selo === F.seloComAlarme, lido);
  confere("o alarme diz o que fazer e conta a entrega sumida",
    lido.estado === "alarme" && lido.alarme.includes(F.quemAlarmeTitulo) && lido.alarme.includes(F.quemAlarme) &&
      lido.alarme.includes(F.sumidaRafa), lido.alarme);
  confere("a pessoa adulterada vem primeiro, marcada «Não confere» com o porquê",
    lido.pessoas[0].nome === "Visitante" && lido.pessoas[0].marca === F.situacoes.NaoConfere &&
      lido.pessoas[0].porque === F.explicacoes.NaoConfere, lido.pessoas);
  await aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-nao-confere.png") });
  await aba.evaluate(() => abrirPainelCego(false));
  await desenharCom(LISTAS.alarme);
  confere("o alarme da mesma lista abre o painel uma vez só", !(await aba.evaluate(lerOPainel)).painel, null);
  await aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-selo.png"), clip: { x: 0, y: 0, width: 520, height: 120 } });

  // 4. servidor 2.0.0
  await desenharCom(null);
  await aba.click("#cego-selo");
  await aba.waitForTimeout(250);
  lido = await aba.evaluate(lerOPainel);
  confere("num servidor que não guarda a lista, o painel diz isso em palavras simples",
    lido.painel && lido.estado === "sem" && lido.resumo === F.quemSemLista && lido.pessoas.length === 0 &&
      !lido.alarme && lido.seloAlarme === "nao", lido);
  await aba.evaluate(() => document.getElementById("cego-quem").scrollIntoView());
  await aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-servidor-antigo.png") });
  await desenharCom(null, { esperando: true });
  confere("enquanto espera o servidor, a lista não aparece", !(await aba.evaluate(lerOPainel)).bloco, null);

  // 6. sem jargão, em todos os estados
  const textos = [];
  for (const lista of [...Object.values(LISTAS), null]) {
    await desenharCom(lista);
    await aba.evaluate(() => { document.getElementById("cego-quem-detalhes").open = true; });
    textos.push((await aba.evaluate(lerOPainel)).texto);
  }
  const jargao = /época|epoca|envelope|x25519|ed25519|assinatura digital|criptograf/i;
  confere("nada do painel fala em época, envelope ou nome de algoritmo",
    textos.every((t) => !jargao.test(t)), textos.map((t) => t.match(jargao)?.[0]).filter(Boolean));
  confere("nenhum erro na página", erros.length === 0, erros);
  await aba.close();
  servidor.close();

  // 7. o celular
  const cel = await abrirSessao(navegador, { viewport: { width: 390, height: 844 }, celular: true });
  await cel.desenharCom(LISTAS.alarme);
  await cel.aba.evaluate(() => abrirPainelCego(true));
  await cel.aba.waitForTimeout(250);
  lido = await cel.aba.evaluate(lerOPainel);
  confere("no celular, o mesmo painel na largura toda, sem rolar de lado",
    lido.painel && lido.estado === "alarme" && lido.pessoas.length === 3 && !lido.rolaDeLado && lido.largura >= 340, lido);
  // (Desde 04/12 o painel é uma seção das Configurações, com a margem da coluna
  // delas: 358 px em 390, e não mais um popover de borda a borda.)
  await cel.aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-celular.png") });
  await cel.desenharCom(LISTAS.confere);
  await cel.aba.evaluate(() => abrirPainelCego(true));
  await cel.aba.evaluate(() => document.getElementById("cego-quem").scrollIntoView());
  await cel.aba.waitForTimeout(200);
  await cel.aba.screenshot({ path: path.join(saida, "quem-tem-a-chave-celular-confere.png") });
  confere("nenhum erro na página do celular", cel.erros.length === 0, cel.erros);
  await cel.aba.close();
  cel.servidor.close();

  await navegador.close();
  const reprovados = Object.entries(casos).filter(([, ok]) => !ok).map(([nome]) => nome);
  console.log(JSON.stringify({ saida, casos }, null, 2));
  process.exit(reprovados.length ? 1 : 0);
})().catch((falha) => {
  console.error(falha);
  process.exit(2);
});
