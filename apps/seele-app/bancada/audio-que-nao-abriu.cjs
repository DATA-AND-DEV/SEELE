// **O áudio que não abre ao entrar na sala diz o que fazer** (2.0.9).
//
// Logo depois de o computador acordar, o microfone USB pode ainda não ter voltado, e
// a abertura ao entrar é uma só. A sala ficava muda, com «Sem áudio» no rodapé e nada
// mais. Agora `sem_aparelho` acende a mesma faixa do áudio que passou do prazo
// (`#aviso-audio`).
//
// O que se prova, no app e na página, no computador (1024 e 1440) e no celular, claro
// e escuro:
//
// 1. a faixa aparece com a frase, inteira dentro da janela e sem cortar o texto;
// 2. ela some quando a voz abre, fora da sala, com a voz noutro servidor, e ao trocar
//    para um servidor em que não falta nada;
// 3. um aparelho que troca ou se perde no meio da chamada, e volta sozinho, não a acende;
// 4. quem só ouve, sem microfone, continua lendo a frase dele, e não esta.
//
//     node apps/seele-app/bancada/audio-que-nao-abriu.cjs [--webkit] [--capturas=<pasta>]
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const pw = require("./playwright.cjs");
const { servir, respostas, retrato } = require("./telas.cjs");

const comWebkit = process.argv.includes("--webkit");
const capturas = process.argv.find((a) => a.startsWith("--capturas="))?.slice("--capturas=".length);
const FRASE = "O áudio não abriu. O canal de texto continua funcionando; para tentar a voz, saia da sala e entre de novo.";

const TELAS = [
  { nome: "1024", viewport: { width: 1024, height: 768 } },
  { nome: "1440", viewport: { width: 1440, height: 900 } },
  { nome: "celular", viewport: { width: 390, height: 844 }, celular: true },
];

/** O app: o `invoke` do Tauri responde o que o retrato precisa, e nada mais. */
function noApp({ fixas, celular }) {
  if (celular) {
    new MutationObserver((_, observador) => {
      if (!document.documentElement) return;
      document.documentElement.dataset.casca = "celular";
      document.documentElement.dataset.nativo = "ios";
      observador.disconnect();
    }).observe(document, { childList: true });
  }
  window.__TAURI__ = {
    core: { invoke: async (comando) => (Object.hasOwn(fixas, comando) ? structuredClone(fixas[comando]) : null) },
    app: { getVersion: async () => "2.0.9" },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

/** Desenha um retrato e lê a faixa como a pessoa a vê: o texto à vista, ou `null`. */
function desenharELer(foto) {
  desenhar(foto);
  const faixa = document.getElementById("aviso-audio");
  if (faixa.getClientRects().length === 0) return { texto: null };
  const texto = document.getElementById("aviso-audio-texto");
  const caixa = faixa.getBoundingClientRect();
  return {
    texto: texto.textContent,
    dentro: caixa.left >= 0 && caixa.top >= 0 && caixa.right <= innerWidth + 0.5 && caixa.bottom <= innerHeight + 0.5,
    inteiro: texto.scrollWidth <= texto.clientWidth + 1 || getComputedStyle(texto).display === "inline",
  };
}

(async () => {
  const servidor = servir();
  await new Promise((pronto) => servidor.listen(0, "127.0.0.1", pronto));
  const url = `http://127.0.0.1:${servidor.address().port}/`;
  const navegador = await (comWebkit ? pw.webkit() : pw.chromium()).launch();
  if (capturas) fs.mkdirSync(capturas, { recursive: true });
  let conferidos = 0;
  try {
    for (const lugar of ["app", "página"]) {
      for (const tela of TELAS) {
        for (const [tema, esquema] of [["escuro", "dark"], ["claro", "light"]]) {
          const onde = `${lugar} ${tela.nome} ${tema}`;
          const contexto = await navegador.newContext({
            viewport: tela.viewport, colorScheme: esquema, serviceWorkers: "block",
            ...(tela.celular ? { hasTouch: true, isMobile: true, deviceScaleFactor: 2 } : {}),
          });
          const pagina = await contexto.newPage();
          const erros = [];
          pagina.on("pageerror", (erro) => erros.push(String(erro)));
          // Nada sai desta máquina.
          await contexto.route((u) => !u.href.startsWith(url) && /^https?:/.test(u.protocol), (rota) => rota.abort());
          const foto = retrato({ nickname: "Eco", server: "Observatório", voice_mode: "Open", carimbo: { sessao: 1, geracao: 1 } });
          if (lugar === "app") {
            await pagina.addInitScript(noApp, {
              fixas: respostas({ snapshot: foto, sessoes: [], tema_da_janela: tema, onde_estou: "Outro" }), celular: Boolean(tela.celular),
            });
          } else {
            await pagina.addInitScript((tema) => localStorage.setItem("seele.tema-da-janela", tema), tema);
          }
          await pagina.goto(url);
          await pagina.waitForFunction(() => typeof desenhar === "function" && typeof ABERTURA_DO_AUDIO === "object");
          await pagina.evaluate(() => {
            for (const secao of document.querySelectorAll("section.tela")) secao.hidden = secao.id !== "tela-sessao";
          });
          const ver = async (abertura, mais = {}) => {
            conferidos += 1;
            return pagina.evaluate(desenharELer, { ...foto, abertura_do_audio: abertura, audio_available: ["aberto", "so_ouvindo"].includes(abertura), ...mais });
          };
          const aFaixa = async (abertura) => {
            const vista = await ver(abertura);
            assert.equal(vista.texto, FRASE, `${onde}: com \`${abertura}\`, a faixa não diz o que fazer`);
            assert.ok(vista.dentro && vista.inteiro, `${onde}: a faixa sai da janela ou corta o texto · ${JSON.stringify(vista)}`);
          };
          const semFaixa = async (quando, abertura, mais) =>
            assert.equal((await ver(abertura, mais)).texto, null, `${onde}: ${quando}, a faixa continua`);

          await semFaixa("com o áudio aberto", "aberto");
          await semFaixa("enquanto o áudio abre", "abrindo");
          await aFaixa("sem_aparelho");
          if (capturas) {
            await pagina.evaluate(() => {
              for (const id of ["aviso-fone", "aviso-microfone"]) document.getElementById(id).hidden = true;
            });
            await pagina.screenshot({ path: path.join(capturas, `${lugar === "app" ? "app" : "pagina"}-${tela.nome}-${tema}.png`) });
          }
          await semFaixa("depois que a voz abriu", "aberto");
          await aFaixa("sem_aparelho");
          const fora = { voice_rooms: foto.voice_rooms.map((sala) => ({ ...sala, occupied_by_us: false, people: [] })) };
          await semFaixa("depois de sair da sala", "fora_de_sala", fora);
          await aFaixa("nao_abriu_no_prazo");
          await semFaixa("com a voz noutro servidor", "em_outra_sessao");
          await aFaixa("sem_aparelho");
          await semFaixa("ao trocar para um servidor em que não falta nada", "fora_de_sala", { ...fora, server: "Clube", carimbo: { sessao: 2, geracao: 1 } });

          // O tropeço que se resolve sozinho no meio da chamada: a abertura não muda.
          for (const aparelho of ["trocando", "perdido", "funcionando"]) await semFaixa(`com o aparelho ${aparelho}`, "aberto", { aparelho });

          const soOuve = await ver("so_ouvindo");
          assert.ok(soOuve.texto && soOuve.texto !== FRASE && soOuve.texto.includes("ninguém ouve você"), `${onde}: quem só ouve perdeu a frase dele · ${soOuve.texto}`);
          assert.deepEqual(erros, [], `${onde}: erro na página`);
          await contexto.close();
        }
      }
    }
  } finally {
    await navegador.close();
    servidor.close();
  }
  console.log(`audio-que-nao-abriu (${comWebkit ? "webkit" : "chromium"}): passou, ${conferidos} retratos, no app e na página, 1024, 1440 e celular, claro e escuro`);
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
