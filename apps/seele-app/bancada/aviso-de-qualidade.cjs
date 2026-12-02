// **O aviso de qualidade durante a ligação**: as barras de cada pessoa e a
// frase que diz de que lado está o problema, com o HTML, o CSS e o JS reais;
// só a ponte nativa é simulada. No molde de `palco-da-chamada.cjs`.
//
// # O que ela mede
//
// A regra (quando acender, quando apagar, de que lado) é do núcleo, e o teste
// dela é Rust (`seele-ffi/src/testes/qualidade.rs`). Aqui se mede o que só o
// DOM renderizado mostra:
//
// 1. **Sem `qualidade` no retrato, nada**: sem frase e sem barras (o retrato
//    do navegador não a traz, e um núcleo antigo também não).
// 2. **As barras**: três traços por cartão, com a faixa que o núcleo decidiu,
//    à vista, dentro do cartão; e a faixa em palavra no nome acessível do
//    cartão («conexão boa», «conexão irregular», «internet instável»).
// 3. **A frase**, para cada lado, com o texto de `frases.js`: «A sua
//    internet…», «A internet de Lia…» (o nome do cartão, sem o «(você)»), a
//    de algumas pessoas e a que não culpa ninguém. Visível, acima da grade,
//    dentro da janela.
// 4. **Uma pessoa culpada que não está no retrato** vira a frase que não
//    culpa ninguém, e não um nome vazio.
// 5. **Some quando o núcleo apaga** (`aviso: null`).
// 6. **Não reanuncia**: redesenhar duas vezes por segundo com o mesmo aviso
//    não reescreve o texto do `role="status"` (o leitor de tela leria a frase
//    a cada meio segundo).
//
// Rodar:  node apps/seele-app/bancada/aviso-de-qualidade.cjs
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

/** A qualidade como o Rust a manda (`seele_ffi::qualidade::QualidadeDaSala`). */
function qualidade(aviso, faixas = { 1: "Nominal", 2: "Degraded" }, instaveis = []) {
  return {
    pessoas: Object.entries(faixas).map(([id, faixa]) => ({
      id: Number(id),
      faixa,
      instavel: instaveis.includes(Number(id)),
    })),
    aviso,
  };
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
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
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(async (r) => {
      testTable.snapshot = r;
      $("tela-boot").hidden = true;
      $("tela-sessao").hidden = false;
      desenhar(r);
      await abrirChamada();
    }, retrato());

    /** Põe a `qualidade` no retrato e redesenha a sessão e a chamada. */
    const com = (q) =>
      page.evaluate(async (q) => {
        testTable.snapshot = { ...testTable.snapshot, qualidade: q };
        desenhar(testTable.snapshot);
        await atualizarChamada();
      }, q);

    /** O que a tela mostra: a frase, e as barras e o nome acessível de cada cartão. */
    const estado = () =>
      page.evaluate(() => {
        const visivel = (el) => {
          if (!el) return false;
          for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
            const e = getComputedStyle(n);
            if (n.hidden || e.display === "none" || e.visibility === "hidden") return false;
          }
          const r = el.getBoundingClientRect();
          return r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
        };
        const aviso = $("chamada-aviso");
        const grade = $("chamada-grade");
        return {
          frase: visivel(aviso) ? aviso.textContent : null,
          acimaDaGrade: aviso.getBoundingClientRect().bottom <= grade.getBoundingClientRect().top + 1,
          cartoes: [...document.querySelectorAll("#chamada-grade > .chamada-cartao")].map((c) => {
            const barras = c.querySelector(".chamada-barras");
            const caixa = c.getBoundingClientRect();
            const r = barras?.getBoundingClientRect();
            return {
              pessoa: c.dataset.pessoa,
              barras: visivel(barras) ? barras.dataset.faixa : null,
              tracos: barras ? barras.children.length : 0,
              dentro: r ? r.left >= caixa.left && r.right <= caixa.right && r.top >= caixa.top && r.bottom <= caixa.bottom : false,
              rotulo: c.querySelector(".chamada-cartao-abrir").getAttribute("aria-label"),
            };
          }),
        };
      });

    // 1. Sem `qualidade`: nada.
    let e = await estado();
    assert.equal(e.frase, null, "sem qualidade no retrato, a frase apareceu");
    assert.deepEqual(e.cartoes.map((c) => c.barras), [null, null], "sem qualidade, barras inventadas");
    assert.ok(e.cartoes.every((c) => !/conexão|internet/.test(c.rotulo)), "o nome acessível disse uma conexão que ninguém mediu");

    // 2. As barras, com a faixa do núcleo, e a faixa em palavra.
    await com(qualidade(null));
    e = await estado();
    assert.equal(e.frase, null, "sem aviso, a frase apareceu");
    assert.deepEqual(e.cartoes.map((c) => c.barras), ["Nominal", "Degraded"]);
    assert.ok(e.cartoes.every((c) => c.tracos === 3 && c.dentro), JSON.stringify(e.cartoes));
    assert.match(e.cartoes[0].rotulo, /, conexão boa$/);
    assert.match(e.cartoes[1].rotulo, /, conexão irregular$/);
    // As cores vêm da faixa: o terceiro traço da degradada é apagado.
    const cores = await page.evaluate(() => {
      const [boa, irregular] = document.querySelectorAll("#chamada-grade .chamada-barras");
      const cor = (b, i) => getComputedStyle(b.children[i]).backgroundColor;
      return { boa: [cor(boa, 0), cor(boa, 2)], irregular: [cor(irregular, 0), cor(irregular, 2)] };
    });
    assert.equal(cores.boa[0], cores.boa[1], "a faixa nominal tem os três traços acesos");
    assert.notEqual(cores.irregular[0], cores.irregular[1], "a faixa degradada acendeu o terceiro traço");
    assert.notEqual(cores.boa[0], cores.irregular[0], "nominal e degradada com a mesma cor");

    // 3. A frase, para cada lado.
    const casos = [
      [{ lado: "Meu", pessoa: null }, "A sua internet está instável. Sua voz pode picar."],
      [{ lado: "DeAlguem", pessoa: 2 }, "A internet de Lia está instável. A voz pode picar."],
      [{ lado: "DeAlgumas", pessoa: null }, "A internet de algumas pessoas está instável. A voz delas pode picar."],
      [{ lado: "DaLigacao", pessoa: null }, "A ligação está instável. A voz pode picar."],
      // 4. Quem o núcleo culpou e não está no retrato.
      [{ lado: "DeAlguem", pessoa: 99 }, "A ligação está instável. A voz pode picar."],
    ];
    for (const [aviso, frase] of casos) {
      await com(qualidade(aviso, { 1: "Nominal", 2: "Critical" }, [2]));
      e = await estado();
      assert.equal(e.frase, frase, `aviso ${JSON.stringify(aviso)}`);
      assert.ok(e.acimaDaGrade, "a frase não está acima da grade");
    }
    assert.match(e.cartoes[1].rotulo, /, internet instável$/, "a pessoa instável não disse isso no nome acessível");

    // 6. O mesmo aviso, redesenhado, não reescreve o `role="status"`.
    await com(qualidade({ lado: "Meu", pessoa: null }));
    const reescritas = await page.evaluate(async () => {
      let n = 0;
      const vigia = new MutationObserver((m) => { n += m.length; });
      vigia.observe($("chamada-aviso"), { childList: true, characterData: true, subtree: true, attributes: true });
      for (let i = 0; i < 4; i += 1) {
        desenhar(testTable.snapshot);
        await atualizarChamada();
      }
      await new Promise((ok) => setTimeout(ok, 0));
      vigia.disconnect();
      return n;
    });
    assert.equal(reescritas, 0, "o mesmo aviso foi reescrito a cada redesenho");

    // 5. Some quando o núcleo apaga.
    await com(qualidade(null));
    e = await estado();
    assert.equal(e.frase, null, "o núcleo apagou e a frase ficou");

    // Fora de sala: sem frase e sem cartão.
    await page.evaluate(async () => {
      const r = testTable.snapshot;
      testTable.snapshot = {
        ...r,
        qualidade: null,
        voice_rooms: r.voice_rooms.map((s) => ({ ...s, occupied_by_us: false })),
      };
      desenhar(testTable.snapshot);
      await atualizarChamada();
    });
    e = await estado();
    assert.equal(e.frase, null);

    assert.deepEqual(erros, [], "erros na página");
    console.log("aviso de qualidade: ok — barras por faixa, as quatro frases, some ao apagar, sem reanunciar");
  } finally {
    await browser.close();
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
