// **Por onde a ligação anda, na tela da ligação** (plano de alcance, onda 4,
// parte C): «pelo seu relay», «pelo relay de <quem hospeda>», «pela ponte de
// <Maria>», e nada quando é direto. Com o HTML, o CSS e o JS reais; só a ponte
// nativa é simulada. No molde de `aviso-de-qualidade.cjs`.
//
// # O que ela mede
//
// Quem decide por qual relay a conversa anda é o núcleo
// (`seele_core::enlace::RelayNoCaminho`, com os testes de ponta a ponta no
// `seele-core`); o retrato o leva em `relay_do_caminho`
// (`seele-ffi/src/relay_do_caminho.rs`). Aqui se mede o que só o DOM mostra:
//
// 1. **Direto, nada**: sem `relay_do_caminho` (ou `null`), a tela não escreve
//    nada — nem «DIRETO». O retrato do navegador não traz o campo.
// 2. **Cada caso, com o texto de `frases.js`**, visível, dentro do estado da
//    ligação (a pílula CONEXÃO NO AR) e dentro da janela: o seu relay, o de
//    quem hospeda (pelo nome do servidor, que na sala pessoal é o apelido de
//    quem recebe) e a ponte de um amigo (pelo nome que quem liga deu).
// 3. **Um nome que parece molde não vira molde**: «$&» no nome sai como está.
// 4. **Sem nome**: o anfitrião sem nome no retrato e a ponte sem nome têm frase
//    própria, e não um «DE » pendurado.
// 5. **Tipo desconhecido, nada**: um núcleo mais novo não faz a tela inventar.
// 6. **Na bateria, nada**: a conexão caiu, e o caminho de antes não é o de
//    agora.
// 7. **Não reescreve**: redesenhar com o mesmo caminho não mexe no DOM.
// 8. **Some** quando a ligação volta direto.
//
// Rodar:  node apps/seele-app/bancada/caminho-na-tela.cjs [pasta-para-capturas]
//         (PLAYWRIGHT=<pasta do playwright> quando ele não está instalado aqui)

const assert = require("node:assert/strict");
const path = require("node:path");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const capturas = process.argv[2] ?? null;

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

    /** Põe estes campos no retrato e redesenha a sessão e a chamada. */
    const com = (campos) =>
      page.evaluate(async (campos) => {
        testTable.snapshot = { ...testTable.snapshot, ...campos };
        desenhar(testTable.snapshot);
        await atualizarChamada();
      }, campos);

    /** O que a tela mostra do caminho, e onde. */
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
        const alvo = document.querySelector("#vista-chamada #chamada-enlace .chamada-por-onde");
        const pilula = $("chamada-enlace");
        const r = alvo?.getBoundingClientRect();
        const p = pilula.getBoundingClientRect();
        return {
          existe: Boolean(alvo),
          frase: visivel(alvo) ? alvo.textContent : null,
          dentroDaPilula: r ? r.left >= p.left - 1 && r.right <= p.right + 1 && r.top >= p.top - 1 && r.bottom <= p.bottom + 1 : false,
          conexao: $("chamada-conexao").textContent,
        };
      });

    // 1. Direto: nada. Primeiro sem o campo (o retrato do navegador), depois `null`.
    let e = await estado();
    assert.ok(e.existe, "a tela da ligação não tem onde dizer por onde a conversa anda");
    assert.equal(e.frase, null, "sem relay_do_caminho, a tela disse um caminho");
    await com({ relay_do_caminho: null });
    e = await estado();
    assert.equal(e.frase, null, "direto, a tela disse um caminho");
    assert.equal(e.conexao, "Conectado");

    // 2. Cada caso, com o texto de `frases.js`.
    const casos = [
      [{ tipo: "SeuRelay" }, "Casa do Lago", "Pelo seu retransmissor", "seu-relay"],
      [{ tipo: "DeQuemHospeda" }, "Casa do Lago", "Pelo retransmissor de Casa do Lago", "relay-de-quem-hospeda"],
      [{ tipo: "DeQuemHospeda" }, "Ana", "Pelo retransmissor de Ana", null],
      [{ tipo: "Ponte", nome: "Maria" }, "Casa do Lago", "Pelo computador de Maria", "ponte-de-maria"],
      // 3. Um nome que parece molde sai como está.
      [{ tipo: "Ponte", nome: "$& {quem}" }, "Casa do Lago", "Pelo computador de $& {quem}", null],
      // 4. Sem nome.
      [{ tipo: "DeQuemHospeda" }, "", "Pelo retransmissor de quem hospeda", null],
      [{ tipo: "Ponte", nome: "  " }, "Casa do Lago", "Pelo computador de um amigo", null],
    ];
    for (const [relay, servidor, frase, captura] of casos) {
      await com({ relay_do_caminho: relay, server: servidor });
      e = await estado();
      assert.equal(e.frase, frase, `relay ${JSON.stringify(relay)} em «${servidor}»`);
      assert.ok(e.dentroDaPilula, `«${frase}» fora do estado da ligação`);
      assert.equal(e.conexao, "Conectado", "o caminho tomou o lugar do estado");
      if (capturas && captura) {
        await page.locator("#vista-chamada .vista-chamada-barra").screenshot({ path: path.join(capturas, `caminho-${captura}.png`) });
      }
    }

    // 5. Um tipo que esta tela não conhece: nada.
    await com({ relay_do_caminho: { tipo: "OutroDeAmanha" }, server: "Casa do Lago" });
    e = await estado();
    assert.equal(e.frase, null, "um tipo desconhecido virou frase");

    // 6. Na bateria: nada, e volta quando o enlace volta.
    await com({ relay_do_caminho: { tipo: "Ponte", nome: "Maria" }, link: { InternalBattery: { remaining_seconds: 290, attempts: 1 } } });
    e = await estado();
    assert.equal(e.conexao, "Conexão perdida");
    assert.equal(e.frase, null, "na bateria, a tela disse o caminho que caiu");
    await com({ link: "Online" });
    e = await estado();
    assert.equal(e.frase, "Pelo computador de Maria");

    // 7. O mesmo caminho, redesenhado, não mexe no DOM.
    const mexidas = await page.evaluate(async () => {
      let n = 0;
      const vigia = new MutationObserver((m) => { n += m.length; });
      // Só o que esta parte escreve: a palavra da pílula é de antes, e é
      // reescrita a cada quadro.
      vigia.observe($("chamada-por-onde"), { childList: true, characterData: true, subtree: true, attributes: true });
      for (let i = 0; i < 4; i += 1) {
        desenhar(testTable.snapshot);
        await atualizarChamada();
      }
      await new Promise((ok) => setTimeout(ok, 0));
      vigia.disconnect();
      return n;
    });
    assert.equal(mexidas, 0, "o mesmo caminho foi reescrito a cada redesenho");

    // 8. A ligação volta direto: some.
    await com({ relay_do_caminho: null });
    e = await estado();
    assert.equal(e.frase, null, "a ligação voltou direto e o caminho ficou");

    assert.deepEqual(erros, [], "erros na página");
    console.log("caminho na tela: ok — seu relay, relay de quem hospeda, ponte de um amigo; nada direto, na bateria ou com tipo desconhecido");
  } finally {
    await browser.close();
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
