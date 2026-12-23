// **A faixa de quem está fora de uma sala por algo que não fez** (22/12/2026).
//
// Bancada SINTÉTICA: o HTML e os scripts reais da casca do desktop, e a ponte do
// Tauri como duble que anota e responde. O retrato traz `fora_da_chamada`, e a
// pessoa está fora de toda sala.
//
// 1. A moderação quer levá-la: a faixa pergunta, com o nome da sala, e nada
//    entra sozinho.
// 2. «Agora não» cala a pergunta por cinco minutos, para qualquer sala: quem
//    insiste, ou alterna de sala, não a reabre. O pedido feito nesse meio-tempo
//    não aparece quando o silêncio vence, nem ao trocar de servidor e voltar; um
//    pedido novo aparece, mesmo para a mesma sala.
// 3. «Entrar» entra naquela sala, pelo caminho de sempre.
// 4. O computador dormiu na chamada: a frase diz, com «Entrar de novo»; e
//    dispensar a faixa não a traz de volta a cada quadro.
// 5. Numa sala, a faixa não aparece.
//
// Rodar:  node apps/seele-app/bancada/fora-da-chamada.cjs

const assert = require("node:assert/strict");
const { servir, respostas, retrato } = require("./telas.cjs");
const { chromium } = require("./playwright.cjs");

const sessao = (id, nome) => ({
  carimbo: { sessao: id, geracao: 1 }, endereco: `${nome.toLowerCase()}.exemplo:8383`, nome,
  na_vista: id === 1, foco_de_voz: id === 1, na_sala_de_voz: null,
  onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
});

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const browser = await chromium().launch({ headless: true });
  const feitos = [];
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    page.setDefaultTimeout(5_000);
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    const sala = { ...retrato().voice_rooms[0], occupied_by_us: false, people: [] };
    const base = retrato({
      tela: null, transmissoes: [], minha_transmissao: null,
      voice_rooms: [{ ...sala, id: 1, name: "Recepção" }, { ...sala, id: 2, name: "Reunião" }],
    });
    await page.addInitScript((tabela) => {
      window.tabela = tabela;
      window.recebidos = [];
      window.ouvintes = [];
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            recebidos.push({ cmd, args });
            if (cmd === "ver_sessao") return { carimbo: { sessao: args.sessao, geracao: 1 }, geracao: 1, snapshot: structuredClone(tabela.snapshot), veredito: "Known" };
            return structuredClone(tabela[cmd] ?? null);
          },
        },
        event: { listen: async (nome, fn) => { if (nome === "seele://event") ouvintes.push(fn); return () => {}; } },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    }, { ...respostas({ microfones: [], saidas: [], meu_servidor: null }), snapshot: base, sessoes: [sessao(1, "A"), sessao(3, "C")] });
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.waitForTimeout(300);
    await page.evaluate(async () => {
      for (const t of document.querySelectorAll("section.tela")) t.hidden = true;
      $("tela-sessao").hidden = false;
      await recarregarSessoes();
      await verSessao(1);
    });

    /** Um retrato novo, como o núcleo o manda, e o que a pessoa vê. */
    const com = (fora, noSala = false) => page.evaluate(async ([fora, noSala]) => {
      tabela.snapshot.fora_da_chamada = fora;
      tabela.snapshot.voice_rooms[1].occupied_by_us = noSala;
      await atualizar();
      const faixa = $("aviso-outro-aparelho");
      return faixa.hidden ? null : [$("aviso-outro-aparelho-texto"), $("aviso-outro-aparelho-voltar"), $("aviso-outro-aparelho-fechar")].map((e) => e.textContent);
    }, [fora, noSala]);
    const entradas = () => page.evaluate(() => recebidos.filter((r) => r.cmd === "enter_voice_room").map((r) => r.args.voiceRoom));
    let vez = 0;
    const convite = (voice_room) => ({ voice_room, motivo: "Moderacao", vez: (vez += 1) });
    const PERGUNTA = ["A moderação quer levar você para a sala Reunião.", "Entrar", "Agora não"];

    assert.equal(await com(undefined), null, "sem nada a dizer, a faixa apareceu");
    assert.deepEqual(await com(convite(2)), PERGUNTA);
    assert.deepEqual(await com(convite(2)), PERGUNTA);
    assert.deepEqual(await entradas(), [], "a moderação pôs a pessoa na sala sem ela querer");
    feitos.push("1");

    await page.click("#aviso-outro-aparelho-fechar");
    for (const uma of [2, 1, 2, 1, 1, 2]) assert.equal(await com(convite(uma)), null, `o «Agora não» não calou o pedido para a sala ${uma}`);
    const calado = convite(1);
    assert.equal(await com(calado), null);
    await page.evaluate(() => { const antes = Date.now.bind(Date); Date.now = () => antes() + 5 * 60_000 + 1; });
    assert.equal(await com(calado), null, "o pedido feito no silêncio apareceu quando ele venceu");
    await page.evaluate(async () => { await verSessao(3); await verSessao(1); });
    assert.equal(await com(calado), null, "trocar de servidor e voltar trouxe a pergunta dispensada");
    assert.deepEqual(await com(convite(2)), PERGUNTA, "depois de cinco minutos, a moderação não consegue mais pedir para a mesma sala");
    feitos.push("2");

    await page.click("#aviso-outro-aparelho-voltar");
    await page.waitForFunction(() => recebidos.some((r) => r.cmd === "enter_voice_room"));
    assert.deepEqual(await entradas(), [2]);
    feitos.push("3");

    assert.equal(await com(null), null);
    const dormiu = { voice_room: 2, motivo: "Dormiu", vez: (vez += 1) };
    assert.deepEqual(await com(dormiu), ["Você saiu da chamada porque o computador dormiu.", "Entrar de novo", "dispensar"]);
    await page.click("#aviso-outro-aparelho-fechar");
    for (let vez = 0; vez < 3; vez += 1) assert.equal(await com(dormiu), null, "a faixa dispensada voltou");
    feitos.push("4");

    assert.equal(await com(null), null);
    assert.equal(await com(convite(1), true), null, "a faixa apareceu para quem está numa sala");
    feitos.push("5");
    assert.deepEqual(erros, []);
    console.log(`fora da chamada: ${feitos.length} casos, tudo passou`);
  } finally {
    await browser.close();
    server.close();
  }
})().catch((e) => { console.error(e); process.exit(1); });
