// **Quem está fora do ar continua com a cara dele.**
//
// O relato (dono, 2.0.4 no Windows, 05/12/2026): «os perfis das pessoas devem
// ser possíveis de ver quando estão offline: os ícones delas, porque só
// aparece o nome».
//
// A causa não estava no servidor nem no core — o servidor manda a imagem de
// todo membro no aperto de mão (`quem_entra_recebe_a_imagem_de_quem_esta_fora_do_ar`,
// em `seele-server/tests/fora_do_ar.rs`) e o perfil de todos (`Perfis`), e o
// core guarda os dois. Estava na tela: a imagem nativa só era pedida
// (`imagem_da_pessoa`) para quem estava numa sala ou presente, e a linha do
// FORA DO AR só desenhava o nome.
//
// O que esta bancada mede, na página de verdade com a ponte simulada, no
// Chromium e no WebKit:
//
//   1. a linha de um membro FORA DO AR com imagem nativa mostra a foto; a de
//      um com foto de perfil oficial, a foto do perfil; a de quem não tem
//      nenhuma, as iniciais — e a foto é decoração (`aria-hidden`), no prumo;
//   2. a mensagem antiga de quem está fora do ar mostra a foto dele;
//   3. o diretório «Perfis» lista também o membro fora do ar sem perfil, com
//      a foto e o apelido dele (e não «pessoa 7»);
//   4. a ficha aberta pela linha mostra a foto e o banner (capa) guardados;
//   5. a imagem de quem está fora foi pedida uma vez, e não a cada quadro.
//
//   PLAYWRIGHT=<playwright> node apps/seele-app/bancada/perfis-de-quem-esta-fora.cjs
//
// Com `SEELE_PREVIEW_DIR=<pasta>`, deixa lá as capturas da lista e da ficha.

const path = require("node:path");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../../..");
const { servir, respostas, retrato } = require(path.join(root, "apps/seele-app/bancada/telas.cjs"));
const pw = require("./playwright.cjs");
const MOTORES = [["chromium", pw.chromium()], ["webkit", pw.webkit()]];

const agora = Math.floor(Date.now() / 1000);

/** Os membros fora do ar: a maria (imagem nativa), o bruno (foto do perfil), o caio (nada). */
const MEMBROS = [
  { id: 5, nickname: "maria" },
  { id: 6, nickname: "bruno" },
  { id: 7, nickname: "caio" },
];

const perfil = (pessoa, nome, extra = {}) => ({
  pessoa, nome_exibido: nome, pronomes: "", status: "", bio: `bio de ${nome}`, cor: "#f2521f",
  efeito: "Nenhum", foto: null, capa: null, revisao: 1, ...extra,
});

function cena() {
  const base = retrato();
  const eu = base.presentes[0];
  return {
    ...base,
    voice_rooms: [{ ...base.voice_rooms[0], people: [eu] }],
    presentes: [eu],
    fora_do_ar_revision: 1,
    perfis_revision: 1,
    person_icons_revision: 1,
    messages_revision: 3,
    identidades_apresentadas: {},
  };
}

const conversa = () => [
  { id: 1, channel: 1, author: 5, author_nickname: "maria", at_seconds: agora - 3600, body: "voce ta me ouvindo?", own: false, edited: false },
  { id: 2, channel: 1, author: 6, author_nickname: "bruno", at_seconds: agora - 3000, body: "to sim", own: false, edited: false },
  { id: 3, channel: 1, author: 7, author_nickname: "caio", at_seconds: agora - 2400, body: "eu também", own: false, edited: false },
];

/** O que a tela mostra de uma pessoa fora do ar. */
const ver = (id) => {
  const quadrado = (no) => (no ? {
    comRetrato: no.dataset.comRetrato ?? null,
    fundo: (no.style.backgroundImage || getComputedStyle(no).backgroundImage).slice(0, 30),
    texto: no.textContent,
    escondido: no.getAttribute("aria-hidden"),
    caixa: (() => { const r = no.getBoundingClientRect(); return { w: r.width, h: r.height, top: r.top, bottom: r.bottom }; })(),
  } : null);
  const linha = document.querySelector(`#lista-roster li.membro-fora-do-ar button[data-ficha-pessoa="${id}"]`);
  const nome = linha?.querySelector(".membro-fora-do-ar-nome");
  const mensagem = [...document.querySelectorAll("#lista-mensagens .mensagem-avatar")]
    .find((a) => a.dataset.pessoaDoAvatar === String(id));
  return {
    linha: quadrado(linha?.querySelector(".membro-fora-do-ar-avatar")),
    nome: nome?.textContent ?? null,
    nomeCaixa: nome ? (() => { const r = nome.getBoundingClientRect(); return { top: r.top, bottom: r.bottom }; })() : null,
    mensagem: quadrado(mensagem),
  };
};

const dito = (v) => JSON.stringify(v);

/**
 * A página com a ponte simulada e a cena da sala. `celular`: a 390×844, na
 * casca do celular (junção 2.0.7: a prova do «Disponível» no celular).
 */
async function abrir(browser, server, { celular = false } = {}) {
  const page = await browser.newPage(celular
    ? { viewport: { width: 390, height: 844 }, hasTouch: true }
    : { viewport: { width: 1440, height: 900 } });
  page.setDefaultTimeout(10000);
  const erros = [];
  page.on("pageerror", (erro) => erros.push(String(erro)));
  // No app (a ponte Tauri simulada), a casca vem do <html data-casca>, que o
  // casco do celular escreve antes dos scripts (como na jornadas-do-celular).
  if (celular) {
    await page.addInitScript(() => {
      new MutationObserver((_, o) => {
        if (!document.documentElement) return;
        document.documentElement.dataset.casca = "celular";
        o.disconnect();
      }).observe(document, { childList: true });
    });
  }
  await page.addInitScript(
    (table) => {
      window.testTable = table;
      window.pedidos = {};
      // Um PNG de verdade, de uma cor, para cada quem.
      const png = (cor) => {
        const tela = document.createElement("canvas");
        tela.width = 64;
        tela.height = 64;
        const tinta = tela.getContext("2d");
        tinta.fillStyle = cor;
        tinta.fillRect(0, 0, 64, 64);
        return tela.toDataURL();
      };
      window.__TAURI__ = {
        core: {
          invoke: async (cmd, args) => {
            if (cmd === "imagem_da_pessoa") {
              window.pedidos[args.person] = (window.pedidos[args.person] ?? 0) + 1;
              return args.person === 5 ? png("#c0398f") : null;
            }
            if (cmd === "imagem_do_perfil") return png(args.lado === "Capa" ? "#2a6f97" : "#3fa34d");
            return Object.hasOwn(table, cmd) ? structuredClone(table[cmd]) : null;
          },
        },
        event: { listen: async () => () => {} },
        window: { getCurrentWindow: () => ({ onCloseRequested() {}, isMaximized: async () => false }) },
      };
    },
    respostas({
      snapshot: null, microfones: [], saidas: [], pacotes_no_cache: [], aceites_de_mods: [],
      messages: conversa(),
      membros_fora_do_ar: MEMBROS,
      // O bruno tem perfil com foto e capa; a maria, perfil sem foto (a
      // imagem dela é a nativa); o caio, nada.
      perfis: [
        perfil(1, "Alex"),
        perfil(5, "Maria"),
        perfil(6, "Bruno", {
          foto: { hash: "ab".repeat(32), tipo: "image/png", bytes: 300 },
          capa: { hash: "cd".repeat(32), tipo: "image/png", bytes: 300 },
        }),
      ],
    }),
  );
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.evaluate((r) => {
    window.testTable.snapshot = r;
    $("tela-boot").hidden = true;
    $("tela-sessao").hidden = false;
    desenhar(r);
  }, cena());
  return { page, erros };
}

/** Redesenha a cena guardada, umas vezes, esperando os quadros. */
async function redesenharEm(page, vezes = 3) {
  for (let i = 0; i < vezes; i++) {
    await page.evaluate(() => {
      desenhar(structuredClone(window.testTable.snapshot));
      return new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    });
  }
}

/**
 * A cena do «Disponível» (passo 6): a Lia conectada e fora das salas, com o
 * mudo ligado no aparelho dela; o Alex, mudo dentro da chamada.
 */
function cenaDoDisponivel() {
  const r = window.testTable.snapshot;
  const alex = { ...r.presentes[0], muted: true };
  const lia = { ...alex, id: 8, nickname: "lia", is_self: false, muted: true, total_isolation: true };
  r.muted = true;
  r.voice_rooms = [{ ...r.voice_rooms[0], people: [alex] }];
  r.presentes = [alex, lia];
}

/** As pastilhas das linhas da Lia (8) e do Alex (1) na lista de pessoas. */
function selosDaLista() {
  const linha = (id) => document.querySelector(`#lista-roster button[data-ficha-pessoa="${id}"]`)?.closest("li");
  const pastilhas = (li) => [...(li?.querySelectorAll(".pessoa-estados .pastilha") ?? [])].map((p) => p.textContent);
  const vistas = (li) => [...(li?.querySelectorAll(".pessoa-estados .pastilha") ?? [])].filter((p) => p.checkVisibility()).map((p) => p.textContent);
  return {
    lia: { achou: Boolean(linha(8)), grupo: linha(8)?.closest("li.roster-grupo")?.querySelector(".roster-sala-nome")?.textContent ?? null, pastilhas: pastilhas(linha(8)), vistas: vistas(linha(8)) },
    alex: { achou: Boolean(linha(1)), pastilhas: pastilhas(linha(1)), vistas: vistas(linha(1)) },
  };
}

(async () => {
  const server = servir();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  try {
    for (const [motor, tipo] of MOTORES) {
      const browser = await tipo.launch({ headless: true });
      try {
        const { page, erros } = await abrir(browser, server);
        const redesenhar = (vezes) => redesenharEm(page, vezes);
        await page.waitForFunction(() => document.querySelectorAll("#lista-roster li.membro-fora-do-ar").length === 3);
        await page.waitForFunction(() => typeof perfilOficial === "function" && perfilOficial(6) !== null);
        await page.evaluate(() => sincronizarMensagens(99));
        await redesenhar(4);
        await page.waitForFunction(() => document.querySelector('#lista-roster button[data-ficha-pessoa="5"] .membro-fora-do-ar-avatar')?.dataset.comRetrato === "sim");

        // ---- 1. as linhas do FORA DO AR.
        // Abrir Pessoas antes de medir as fotos. O Ramal recolhe a lista por padrão.
        await page.locator(".ramal-trilha-pessoas").click();
        const maria = await page.evaluate(ver, 5);
        await page.waitForFunction(() => document.querySelector('#lista-roster button[data-ficha-pessoa="6"] .membro-fora-do-ar-avatar')?.dataset.comRetrato === "sim");
        const bruno = await page.evaluate(ver, 6);
        const caio = await page.evaluate(ver, 7);
        assert.equal(maria.linha?.comRetrato, "sim", `${motor}: a linha da maria (imagem nativa) não mostra a foto: ${dito(maria)}`);
        assert.equal(bruno.linha?.comRetrato, "sim", `${motor}: a linha do bruno (foto do perfil) não mostra a foto: ${dito(bruno)}`);
        assert.equal(caio.linha?.comRetrato, null, `${motor}: a linha do caio (sem imagem) inventou uma foto: ${dito(caio)}`);
        assert.equal(caio.linha?.texto, "CA", `${motor}: a linha do caio não mostra as iniciais: ${dito(caio)}`);
        for (const [quem, visto] of [["maria", maria], ["bruno", bruno], ["caio", caio]]) {
          assert.equal(visto.linha.escondido, "true", `${motor}: a foto de ${quem} não é decoração para o leitor de tela: ${dito(visto)}`);
          assert.ok(visto.linha.caixa.w >= 28 && Math.abs(visto.linha.caixa.w - visto.linha.caixa.h) < 1, `${motor}: a foto de ${quem} não é um quadrado legível: ${dito(visto)}`);
          // No prumo: o nome no meio da altura da foto.
          const meioFoto = (visto.linha.caixa.top + visto.linha.caixa.bottom) / 2;
          const meioNome = (visto.nomeCaixa.top + visto.nomeCaixa.bottom) / 2;
          assert.ok(Math.abs(meioFoto - meioNome) <= 3, `${motor}: o nome de ${quem} não está no prumo da foto: ${dito(visto)}`);
        }
        assert.equal(maria.nome, "Maria", `${motor}: a linha da maria não diz o nome: ${dito(maria)}`);
        console.log(`${motor} 1. FORA DO AR: maria foto nativa, bruno foto do perfil, caio iniciais`);

        // ---- 2. as mensagens antigas de quem está fora do ar.
        assert.equal(maria.mensagem?.comRetrato, "sim", `${motor}: a mensagem da maria (fora do ar) não mostra a foto: ${dito(maria)}`);
        assert.equal(bruno.mensagem?.comRetrato, "sim", `${motor}: a mensagem do bruno (fora do ar) não mostra a foto: ${dito(bruno)}`);
        assert.equal(caio.mensagem?.comRetrato, null, `${motor}: ${dito(caio)}`);
        console.log(`${motor} 2. mensagens antigas: com a foto de quem está fora`);
        if (process.env.SEELE_PREVIEW_DIR) await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfis-fora-${motor}-lista.png`) });

        // ---- 5. a imagem nativa de quem está fora foi pedida uma vez.
        await redesenhar(4);
        const pedidos = await page.evaluate(() => window.pedidos);
        for (const id of [5, 6, 7]) {
          assert.equal(pedidos[id], 1, `${motor}: imagem_da_pessoa(${id}) foi pedida ${pedidos[id] ?? 0} vezes, e não uma: ${dito(pedidos)}`);
        }
        console.log(`${motor} 5. uma busca por pessoa: ${dito(pedidos)}`);

        // ---- 3. o diretório «Perfis» lista o caio (sem perfil), pelo apelido.
        await page.evaluate(() => abrirDiretorioDosPerfis());
        await redesenhar(2);
        assert.equal(await page.locator("#perfis-diretorio-corpo :is(.perfil-cartao, [data-pessoa-da-capa])").count(), 0,
          `${motor}: o diretório do Ramal voltou a montar cartões ou capas`);
        const diretorio = await page.evaluate(() => [...document.querySelectorAll("#perfis-diretorio-corpo button.perfis-linha")].map((c) => ({
          pessoa: c.dataset.pessoa,
          nome: c.querySelector(".perfis-nome")?.textContent,
          foto: c.querySelector(".perfis-avatar")?.dataset.comRetrato ?? null,
          circular: getComputedStyle(c.querySelector(".perfis-avatar")).borderRadius === "50%",
        })));
        assert.ok(diretorio.every((p) => p.circular), `${motor}: o diretório tem avatar quadrado`);
        const doCaio = diretorio.find((c) => c.pessoa === "7");
        const daMaria = diretorio.find((c) => c.pessoa === "5");
        const doBruno = diretorio.find((c) => c.pessoa === "6");
        assert.ok(doCaio, `${motor}: o diretório não lista o membro fora do ar sem perfil: ${dito(diretorio)}`);
        assert.equal(doCaio.nome, "caio", `${motor}: o diretório chama o caio por outro nome: ${dito(doCaio)}`);
        assert.equal(daMaria?.foto, "sim", `${motor}: a linha da maria no diretório não tem a foto: ${dito(diretorio)}`);
        assert.equal(doBruno?.foto, "sim", `${motor}: a linha do bruno no diretório não tem a foto: ${dito(diretorio)}`);
        if (process.env.SEELE_PREVIEW_DIR) await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfis-fora-${motor}-diretorio.png`) });
        console.log(`${motor} 3. diretório: ${diretorio.map((c) => `${c.nome}${c.foto ? "+foto" : ""}`).join(", ")}`);
        await page.evaluate(() => fecharDiretorioDosPerfis());

        // ---- 4. a ficha pela linha: a foto e a capa guardadas.
        await page.locator('#lista-roster button[data-ficha-pessoa="6"]').click();
        await redesenhar(2);
        const ficha = await page.evaluate(() => {
          const corpo = document.getElementById("ficha-pessoa-corpo");
          return {
            aberta: !document.getElementById("ficha-pessoa").hidden,
            titulo: document.getElementById("ficha-pessoa-titulo").textContent,
            foto: corpo.querySelector(".perfil-cartao-foto")?.dataset.comRetrato ?? null,
            capa: corpo.querySelector(".perfil-cartao-capa")?.dataset.comCapa ?? null,
            bio: corpo.querySelector(".perfil-cartao-bio")?.textContent ?? "",
            estados: [...corpo.querySelectorAll(".ficha-estados .pastilha")].map((p) => p.textContent),
          };
        });
        assert.ok(ficha.aberta, `${motor}: a ficha do bruno não abriu pela linha: ${dito(ficha)}`);
        assert.equal(ficha.foto, "sim", `${motor}: a ficha de quem está fora não mostra a foto: ${dito(ficha)}`);
        assert.equal(ficha.capa, "sim", `${motor}: a ficha de quem está fora não mostra o banner: ${dito(ficha)}`);
        assert.equal(ficha.bio, "bio de Bruno", `${motor}: a ficha não mostra o recado: ${dito(ficha)}`);
        assert.deepEqual(ficha.estados, ["Desconectado"], `${motor}: ${dito(ficha)}`);
        if (process.env.SEELE_PREVIEW_DIR) await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfis-fora-${motor}-ficha.png`) });
        console.log(`${motor} 4. ficha de quem está fora: foto, banner e recado`);
        await page.keyboard.press("Escape");

        // ---- 6. quem está «Disponível» não leva selo de microfone (2.0.7,
        // visto na captura desta frente): a Lia, conectada e fora das salas,
        // com o mudo ligado no aparelho dela; o Alex, mudo dentro da chamada.
        // Só o da chamada diz «Microfone desligado», e a ficha da Lia diz
        // «Disponível».
        await page.evaluate(cenaDoDisponivel);
        await redesenhar(3);
        const selos = await page.evaluate(selosDaLista);
        assert.ok(selos.lia.achou && selos.alex.achou, `${motor}: as linhas da Lia e do Alex não apareceram: ${dito(selos)}`);
        assert.deepEqual(selos.lia.pastilhas, [], `${motor}: quem está Disponível ganhou selo de microfone ou de som: ${dito(selos)}`);
        assert.ok(selos.alex.pastilhas.includes("Microfone desligado"), `${motor}: o mudo de quem está na chamada sumiu: ${dito(selos)}`);
        await page.locator('#lista-roster button[data-ficha-pessoa="8"]').click();
        await redesenhar(2);
        const fichaDaLia = await page.evaluate(() => [...document.querySelectorAll("#ficha-pessoa-corpo .ficha-estados .pastilha")].map((p) => p.textContent));
        assert.deepEqual(fichaDaLia, ["Disponível"], `${motor}: a ficha de quem está Disponível: ${dito(fichaDaLia)}`);
        await page.keyboard.press("Escape");
        if (process.env.SEELE_PREVIEW_DIR) await page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `perfis-fora-${motor}-disponivel.png`) });
        console.log(`${motor} 6. Disponível sem selo de microfone; o mudo na chamada fica: ${dito(selos)}`);

        assert.deepEqual(erros, [], `${motor}: a página lançou: ${erros.join(" | ")}`);
        await page.close();

        // ---- 7. o mesmo no celular, a 390×844 (junção 2.0.7, pedido do
        // coordenador): na aba Pessoas da casca do celular, a Lia
        // «Disponível» fica sem selo de microfone, à vista ou não, e o Alex,
        // mudo na chamada, mostra «Microfone desligado».
        const cel = await abrir(browser, server, { celular: true });
        assert.equal(await cel.page.evaluate(() => document.documentElement.dataset.casca), "celular", `${motor}: a casca não é a do celular`);
        await cel.page.waitForFunction(() => document.querySelectorAll("#lista-roster li.membro-fora-do-ar").length === 3);
        await cel.page.evaluate(cenaDoDisponivel);
        await redesenharEm(cel.page, 3);
        await cel.page.evaluate(() => CELULAR.ajudante("abrirAba")("pessoas"));
        await redesenharEm(cel.page, 2);
        const noCelular = await cel.page.evaluate(selosDaLista);
        assert.ok(noCelular.lia.achou && noCelular.alex.achou, `${motor} celular: as linhas da Lia e do Alex não apareceram: ${dito(noCelular)}`);
        assert.deepEqual(noCelular.lia.pastilhas, [], `${motor} celular: quem está Disponível ganhou selo: ${dito(noCelular)}`);
        assert.ok(noCelular.alex.vistas.includes("Microfone desligado"), `${motor} celular: o mudo de quem está na chamada não está à vista: ${dito(noCelular)}`);
        if (process.env.SEELE_PREVIEW_DIR) await cel.page.screenshot({ path: path.join(process.env.SEELE_PREVIEW_DIR, `celular-disponivel-sem-selo-390-${motor}.png`) });
        assert.deepEqual(cel.erros, [], `${motor} celular: a página lançou: ${cel.erros.join(" | ")}`);
        console.log(`${motor} 7. celular 390: Disponível sem selo; o mudo na chamada à vista: ${dito(noCelular)}`);
        await cel.page.close();
      } finally {
        await browser.close();
      }
    }
    console.log("perfis de quem está fora: ok");
  } finally {
    server.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
