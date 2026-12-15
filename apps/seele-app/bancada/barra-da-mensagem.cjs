// **A barra de ações da mensagem e o rótulo do campo, na revisão visual da 2.0.5.**
//
// O que o dono chamou de «um monte de coisa feia» na tela do canal (captura do
// Windows, 2.0.4), medido aqui no Chromium e no WebKit:
//
//   1. a barra que aparece sob o ponteiro («responder · Remover») eram links
//      sublinhados numa caixa, cada um num tamanho; agora são botões baixos,
//      sem sublinhado, da mesma altura, com a inicial maiúscula, e a barra
//      fica acima do texto ou, na grade do Ramal, numa coluna à direita;
//   2. a 390 px (janela estreita do computador), o rótulo «Sua mensagem em
//      #geral» caía embaixo do campo, por cima do clipe: agora fica fora da
//      vista — e continua sendo o nome acessível do campo.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/barra-da-mensagem.cjs

const path = require("node:path");
const assert = require("node:assert/strict");
const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const pw = require("./playwright.cjs");
const MOTORES = [["chromium", pw.chromium()], ["webkit", pw.webkit()]];
const agora = Math.floor(Date.now() / 1000);

const conversa = () => [
  { id: 1, channel: 1, author: 2, author_nickname: "Lia", at_seconds: agora - 600, body: "você tá me ouvindo? uma frase longa o bastante para ocupar a primeira fileira inteira da conversa", own: false, edited: false },
  { id: 2, channel: 1, author: 1, author_nickname: "Alex", at_seconds: agora - 500, body: "tô sim", own: true, edited: false },
];

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  try {
    for (const [motor, tipo] of MOTORES) {
      const browser = await tipo.launch({ headless: true });
      try {
        for (const [largura, altura] of [[1440, 900], [1280, 720], [901, 681], [720, 480], [390, 844]]) {
          const onde = `${motor} ${largura}×${altura}`;
          const page = await browser.newPage({ viewport: { width: largura, height: altura } });
          page.setDefaultTimeout(10000);
          const erros = [];
          page.on("pageerror", (e) => erros.push(String(e)));
          await page.addInitScript((table) => {
            window.testTable = table;
            window.__TAURI__ = {
              core: { invoke: async (cmd) => (Object.hasOwn(table, cmd) ? table[cmd] : null) },
              event: { listen: async () => () => {} },
              window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
            };
          }, respostas({ messages: conversa(), snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [] }));
          await page.goto(`http://127.0.0.1:${server.address().port}/`);
          await page.evaluate((r) => {
            window.testTable.snapshot = r;
            $("tela-boot").hidden = true;
            $("tela-sessao").hidden = false;
            desenhar(r);
          }, retrato());
          await page.evaluate(() => sincronizarMensagens(99));
          await page.waitForFunction(() => document.querySelectorAll("#lista-mensagens .mensagem-acoes").length >= 2);

          // 1. A barra, revelada pelo ponteiro na mensagem da Lia (responder e
          // remover, que a cena dá a quem modera).
          const mensagem = page.locator("#lista-mensagens li.mensagem").first();
          await mensagem.hover();
          await page.waitForTimeout(120);
          const barra = await mensagem.evaluate((li) => {
            const grupo = li.querySelector(".mensagem-acoes");
            const botoes = [...grupo.querySelectorAll(":scope > button")].filter((b) => getComputedStyle(b).display !== "none");
            const caixa = (e) => { const r = e.getBoundingClientRect(); return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, height: r.height }; };
            const corpo = li.querySelector(".mensagem-conteudo > .corpo, .mensagem-miolo");
            const autor = li.querySelector(".mensagem-autor");
            const linhas = document.createRange();
            linhas.selectNodeContents(corpo);
            const g = caixa(grupo);
            return {
              ramal: Boolean(li.closest('[data-moldura="ramal"]')),
              mensagem: caixa(li),
              grupo: g,
              corpo: corpo ? caixa(corpo) : null,
              autor: caixa(autor),
              cobertas: [...linhas.getClientRects()].filter(r =>
                r.right > g.left && r.left < g.right && r.top < g.bottom && r.bottom > g.top).length,
              botoes: botoes.map((b) => {
                const cs = getComputedStyle(b);
                const primeira = getComputedStyle(b, "::first-letter").textTransform;
                return {
                  texto: b.textContent.trim(),
                  sublinhado: cs.textDecorationLine,
                  altura: b.getBoundingClientRect().height,
                  opacidade: Number(cs.opacity),
                  fonte: cs.fontSize,
                  inicial: primeira,
                };
              }),
            };
          });
          const dito = JSON.stringify(barra);
          assert.ok(barra.botoes.length >= 2, `${onde}: a barra não tem responder e remover: ${dito}`);
          for (const b of barra.botoes) {
            assert.equal(b.opacidade, 1, `${onde}: «${b.texto}» não apareceu sob o ponteiro: ${dito}`);
            assert.ok(!b.sublinhado.includes("underline"), `${onde}: «${b.texto}» ainda é um link sublinhado: ${dito}`);
            assert.ok(Math.abs(b.altura - barra.botoes[0].altura) < 0.5 && b.fonte === barra.botoes[0].fonte,
              `${onde}: os botões da barra têm tamanhos diferentes: ${dito}`);
            assert.ok(b.altura >= 22 && b.altura <= 28, `${onde}: «${b.texto}» com ${b.altura} px de altura: ${dito}`);
            const comecaMinuscula = /^[a-zà-ú]/.test(b.texto);
            if (comecaMinuscula) assert.equal(b.inicial, "uppercase", `${onde}: «${b.texto}» começa minúsculo ao lado de «Remover»: ${dito}`);
          }
          assert.ok(barra.grupo.height <= 32, `${onde}: a barra tem ${barra.grupo.height} px de altura: ${dito}`);
          assert.ok(barra.corpo, `${onde}: a cena não achou o texto da mensagem: ${dito}`);
          assert.equal(barra.cobertas, 0, `${onde}: a barra cobre o texto: ${dito}`);
          assert.ok(barra.grupo.left >= barra.mensagem.left && barra.grupo.right <= barra.mensagem.right + 1 &&
            barra.grupo.top >= barra.mensagem.top && barra.grupo.bottom <= barra.mensagem.bottom + 1,
            `${onde}: a barra saiu da mensagem: ${dito}`);
          if (barra.ramal) {
            assert.ok(barra.grupo.left >= barra.autor.right, `${onde}: a barra cobre o autor: ${dito}`);
            assert.ok(barra.grupo.bottom <= barra.corpo.top || barra.grupo.left >= barra.corpo.right + 7,
              `${onde}: a barra invadiu a coluna do texto: ${dito}`);
          } else {
            assert.ok(barra.grupo.bottom <= barra.corpo.top + 6, `${onde}: a barra desce por cima do texto da mensagem: ${dito}`);
          }

          // 2. O rótulo do campo: fora da vista e ainda o nome do campo.
          const rotulo = await page.evaluate(() => {
            const r = document.querySelector("#form-mensagem > label").getBoundingClientRect();
            const campo = document.getElementById("campo-mensagem");
            const anexar = document.getElementById("botao-anexar").getBoundingClientRect();
            return {
              largura: r.width, altura: r.height,
              sobreOClipe: r.width > 2 && r.right > anexar.left && r.left < anexar.right && r.bottom > anexar.top && r.top < anexar.bottom,
              nome: campo.labels?.[0]?.textContent.replace(/\s+/g, " ").trim(),
            };
          });
          assert.ok(rotulo.largura <= 2 && rotulo.altura <= 2, `${onde}: o rótulo «Sua mensagem em…» está à vista: ${JSON.stringify(rotulo)}`);
          assert.equal(rotulo.sobreOClipe, false, `${onde}: o rótulo cobre o clipe: ${JSON.stringify(rotulo)}`);
          assert.match(rotulo.nome ?? "", /^Sua mensagem em/, `${onde}: o campo perdeu o nome acessível: ${JSON.stringify(rotulo)}`);

          assert.deepEqual(erros, [], `${onde}: a página lançou: ${erros.join(" | ")}`);
          console.log(`${onde}: barra de ${barra.botoes.map((b) => `«${b.texto}»`).join(" ")} em botões de ${Math.round(barra.botoes[0].altura)} px, sem sublinhado; rótulo fora da vista e nome do campo`);
          await page.close();
        }
      } finally {
        await browser.close();
      }
    }
    console.log("barra da mensagem: ok");
  } finally {
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
