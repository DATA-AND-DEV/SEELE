// **Num servidor cego, a pausa de quem fala não é perda de quem ouve**, num
// navegador de verdade (Chromium e WebKit).
//
//     node apps/seele-app/bancada/voz-calada-no-cego.cjs \
//       target/wasm32-unknown-unknown/release/seele_web.wasm [--webkit] [--json saída]
//
// O relato de 05/12/2026: servidor cego do dono, app 2.0.4 no Mac, a namorada
// pelo navegador; «A internet de [ela] está instável» aceso a chamada
// inteira, e a voz dela sem picar nem a internet dela ruim.
//
// O defeito: o app numera e manda **todo** quadro que o Opus devolve, e com o
// DTX ligado ele devolve, nas pausas de quem fala com o portão aberto, o
// quadro de silêncio de 1 ou 2 bytes. Num servidor cego ele vai cifrado, e a
// página, depois de decifrar, o largava («a voz calada»). O número de
// sequência dele já tinha sido gasto: o buffer de jitter via uma lacuna, e
// lacuna de sequência é perda (M1.9). O relato de recepção levava essa perda
// ao servidor, e o sinal **de quem ouve** caía.
//
// A página é a `ui/voz-web.js` e a `ui/voz-worklet.js` de verdade, com o
// `.wasm` de verdade. O laço local faz o papel do app de quem fala: devolve
// cada datagrama da página com o SSRC de outra pessoa e a **sequência dele**,
// e nas «pausas» (dois quintos de cada segundo) troca a fala pelo quadro
// calado do Opus — o TOC sozinho, com o número gasto, como o app faz. A
// cifra do servidor cego é a identidade (`voz.cego`), porque o que se prova é
// o que a página faz com o que decifrou, e não a cifra.
//
// Os casos, pelo relato de recepção (o que vai ao servidor):
//
// 1. **cego, com as pausas do app**: a perda relatada fica perto de zero —
//    nenhum datagrama se perdeu;
// 2. **comum, com as mesmas pausas** (o controle): perto de zero;
// 3. **cego, com perda de verdade** (um datagrama em cada dez jogado fora, sem
//    pausa nenhuma): a perda relatada é a do laço — o aviso verdadeiro
//    continua acendendo;
// 4. **cego, as pausas e a perda juntas**: só a perda de verdade aparece.
//
// Sai com 1 no primeiro caso que falhar, dizendo qual.

const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");

const raiz = path.resolve(__dirname, "..");
const { chromium, webkit } = require("./playwright.cjs");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");
const argumentos = process.argv.slice(2);
const opcao = (nome) => (argumentos.includes(nome) ? argumentos[argumentos.indexOf(nome) + 1] : null);
const comWebkit = argumentos.includes("--webkit");
const saidaJson = opcao("--json");
const [caminhoDoWasm] = argumentos.filter((a, i) => !a.startsWith("--") && argumentos[i - 1] !== "--json");
if (!caminhoDoWasm || !fs.existsSync(caminhoDoWasm)) {
  console.error("uso: node apps/seele-app/bancada/voz-calada-no-cego.cjs <seele_web.wasm> [--webkit] [--json saída]");
  process.exit(2);
}
const motor = comWebkit ? "webkit" : "chromium";

let terminou = false;
process.on("beforeExit", () => {
  if (!terminou) {
    console.error("voz-calada-no-cego: não chegou ao fim — uma promessa ficou pendurada");
    process.exitCode = 1;
  }
});

const falhas = [];
const confere = (caso, condicao, detalhe) => {
  if (!condicao) falhas.push(`${motor} — ${caso}: ${detalhe}`);
};

// **Uma cópia**, e não a `ui/`: um arquivo de bancada esquecido lá iria para o
// instalador.
const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "voz-calada-no-cego-"));
for (const nome of ["voz-web.js", "voz-worklet.js"]) {
  fs.copyFileSync(path.join(raiz, "ui", nome), path.join(pasta, nome));
}
fs.copyFileSync(caminhoDoWasm, path.join(pasta, "seele_web.wasm"));

fs.writeFileSync(
  path.join(pasta, "index.html"),
  `<!doctype html><meta charset="utf-8"><title>voz calada no cego</title>
<button id="ligar" type="button">ligar</button>
<script src="voz-web.js"></script>
<script src="bancada.js"></script>`,
);

fs.writeFileSync(
  path.join(pasta, "bancada.js"),
  `"use strict";
// O app de quem fala, de mentira: a sequência é a dele; nas pausas (os
// quadros \`pausa\` em diante de cada \`quadros\`) a fala vira o quadro calado
// do Opus (o TOC sozinho), com o número gasto; e um em cada \`umEm\` some.
const laco = { quadros: 50, pausa: 30, umEm: 0, passaram: 0, calados: 0, perdidos: 0 };
const CABECALHO = 11;
function lacoDoApp(outro) {
  let ouvinte = null;
  let n = 0;
  let seq = 0;
  return {
    enviar(datagrama) {
      n += 1;
      const meu = seq;
      seq = (seq + 1) & 0xffff;
      if (laco.umEm && n % laco.umEm === 0) { laco.perdidos += 1; return true; }
      const naPausa = laco.pausa < laco.quadros && (n % laco.quadros) >= laco.pausa;
      const copia = naPausa ? datagrama.slice(0, CABECALHO + 1) : datagrama.slice();
      const vista = new DataView(copia.buffer);
      vista.setUint32(1, outro);
      vista.setUint16(5, meu);
      if (naPausa) laco.calados += 1; else laco.passaram += 1;
      queueMicrotask(() => { if (ouvinte) ouvinte(copia); });
      return true;
    },
    ouvir(fn) {
      ouvinte = fn;
      return () => { if (ouvinte === fn) ouvinte = null; };
    },
  };
}
// A cifra do servidor cego, sem a cifra: o que se prova é o que a página faz
// com o que decifrou.
const cegoDeMentira = { cifrar: (carga) => carga, decifrar: (carga) => carga, soltar() {} };
window.bancada = { medidas: [], falhas: [], voz: null, laco, lacoDoApp, cegoDeMentira, pronta: null, alca: 900 };
// A voz nasce quando o \`.wasm\` chega, e \`ligar\` é chamado **dentro do
// clique**, sem espera antes: o WebKit só deixa o \`play()\` da saída no gesto.
window.bancada.criada = fetch("seele_web.wasm")
  .then((r) => r.arrayBuffer())
  .then(async (bytes) => {
    const instancia = (await WebAssembly.instantiate(bytes, {})).instance;
    window.bancada.voz = criarVozDoNavegador({
      wasm: instancia.exports,
      bytesDoWasm: bytes,
      aoAcontecer: (evento) => {
        if (evento.tipo === "recepcao") window.bancada.medidas.push({ quando: performance.now(), ...evento.medida });
        if (evento.tipo === "falha") window.bancada.falhas.push(evento);
      },
    });
    return true;
  });
document.getElementById("ligar").addEventListener("click", () => {
  const voz = window.bancada.voz;
  const ligada = voz.ligar();
  window.bancada.pronta = (async () => {
    await ligada;
    // Aberto: a voz sai sem parar, e a janela tem fala para contar.
    voz.modo(2);
    const pronta = await voz.reproducaoPronta();
    setInterval(() => voz.pedirARecepcao(), 250);
    return pronta;
  })();
});
// Uma cena: a voz entra de novo (uma fonte nova, sem a medida de antes), com
// ou sem o servidor cego, e o laço com estas pausas e esta perda.
window.cena = (cego, pausa, umEm) => {
  const b = window.bancada;
  b.voz.sair();
  b.voz.cego(cego ? b.cegoDeMentira : null);
  Object.assign(b.laco, { pausa, umEm, passaram: 0, calados: 0, perdidos: 0 });
  b.medidas.length = 0;
  b.alca += 1;
  b.voz.entrar(b.lacoDoApp(b.alca), b.alca - 800);
  if (cego) b.voz.cego(b.cegoDeMentira);
};
`,
);

const TIPOS = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".wasm": "application/wasm" };

function servir() {
  return http.createServer((pedido, resposta) => {
    const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    const arquivo = path.join(pasta, nome);
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo)) {
      resposta.writeHead(404).end();
      return;
    }
    resposta.writeHead(200, {
      ...cabecalhosDaOrigem(`/${nome}`),
      "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream",
    });
    resposta.end(fs.readFileSync(arquivo));
  });
}

const esperar = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function principal() {
  const navegador = comWebkit
    ? await webkit().launch()
    : await chromium().launch({
        args: ["--mute-audio", "--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"],
      });
  const servidor = servir();
  await new Promise((resolve) => servidor.listen(0, "127.0.0.1", resolve));
  const endereco = `http://127.0.0.1:${servidor.address().port}/`;
  const medido = {};
  try {
    const contexto = await navegador.newContext(comWebkit ? {} : { permissions: ["microphone"] });
    const aba = await contexto.newPage();
    // O WebKit sem cabeça não tem microfone falso: um tom do próprio
    // `AudioContext` faz o papel dele. A fala de quem ouve não importa aqui —
    // ela só dá ao laço o que devolver.
    if (comWebkit) {
      await aba.addInitScript(() => {
        // A saída muda: o WebKit sem cabeça recusa o \`play()\` com som (a
        // \`pessoal-web-integrada.cjs\` faz o mesmo).
        const criar = Document.prototype.createElement;
        Document.prototype.createElement = function (tag, ...args) {
          const el = criar.call(this, tag, ...args);
          if (String(tag).toLowerCase() === "audio") el.muted = true;
          return el;
        };
        Object.defineProperty(MediaDevices.prototype, "getUserMedia", {
          configurable: true,
          value: async function fonteSinteticaDaBancada() {
            const ctx = new AudioContext({ sampleRate: 48000 });
            const tom = ctx.createOscillator();
            const destino = ctx.createMediaStreamDestination();
            tom.frequency.value = 440;
            tom.connect(destino);
            tom.start();
            await ctx.resume();
            return destino.stream;
          },
        });
      });
    }
    const doConsole = [];
    aba.on("pageerror", (erro) => doConsole.push(`pageerror: ${erro.message}`));
    aba.on("console", (m) => m.type() === "error" && doConsole.push(m.text()));
    await aba.goto(endereco);
    await aba.evaluate(() => window.bancada.criada);
    await aba.click("#ligar");
    const pronta = await aba.evaluate(() => window.bancada.pronta);
    confere("abrir", pronta === true, "o .wasm não ficou pronto no worklet");

    // Cada cena: oito segundos, e o que vale é o último relato (a janela do
    // relato é de cinco segundos, e só os da cena entram nela).
    async function cena(nome, cego, pausa, umEm) {
      await aba.evaluate(([c, p, u]) => window.cena(c, p, u), [cego, pausa, umEm]);
      await esperar(8000);
      const lido = await aba.evaluate(() => ({ laco: { ...window.bancada.laco }, medidas: window.bancada.medidas.slice() }));
      const relatos = lido.medidas.filter((m) => m.relato).map((m) => m.relato);
      const relato = relatos.at(-1) ?? null;
      medido[nome] = { laco: lido.laco, relatos: relatos.length, relato };
      return medido[nome];
    }

    const PAUSA = 30; // 20 de cada 50 quadros: dois quintos de cada segundo.
    const SEM_PAUSA = 50;

    const pausasNoCego = await cena("cego, com as pausas do app", true, PAUSA, 0);
    const dito1 = JSON.stringify(pausasNoCego);
    confere("cego, com as pausas do app", pausasNoCego.laco.calados >= 100, `o laço não mandou quadros calados: ${dito1}`);
    confere("cego, com as pausas do app", pausasNoCego.relato && pausasNoCego.relato.perda <= 0.02, `nenhum datagrama se perdeu, e a página relatou perda: ${dito1}`);

    const pausasNoComum = await cena("comum, com as mesmas pausas", false, PAUSA, 0);
    const dito2 = JSON.stringify(pausasNoComum);
    confere("comum, com as mesmas pausas", pausasNoComum.relato && pausasNoComum.relato.perda <= 0.02, `o controle relatou perda: ${dito2}`);

    const perdaNoCego = await cena("cego, com perda de verdade", true, SEM_PAUSA, 10);
    const dito3 = JSON.stringify(perdaNoCego);
    confere("cego, com perda de verdade", perdaNoCego.laco.perdidos >= 30, `o laço não jogou fora: ${dito3}`);
    confere("cego, com perda de verdade", perdaNoCego.relato && Math.abs(perdaNoCego.relato.perda - 0.1) < 0.04, `a perda de verdade (10%) não foi relatada: ${dito3}`);

    const asDuas = await cena("cego, as pausas e a perda juntas", true, PAUSA, 10);
    const dito4 = JSON.stringify(asDuas);
    // Dos lugares que deviam tocar, um em cada dez some: as pausas não somam.
    confere("cego, as pausas e a perda juntas", asDuas.relato && Math.abs(asDuas.relato.perda - 0.1) < 0.04, `a perda relatada não é só a de verdade (10%): ${dito4}`);

    const fim = await aba.evaluate(() => window.bancada.falhas);
    confere("falhas", fim.length === 0, `falhas da voz: ${JSON.stringify(fim)}`);
    confere("console", doConsole.length === 0, `erros no console: ${JSON.stringify(doConsole)}`);
    console.log(`voz-calada-no-cego (${motor}): ${JSON.stringify(medido)}`);
    if (saidaJson) fs.writeFileSync(saidaJson, JSON.stringify({ motor, medido, falhas }, null, 2));
  } finally {
    await navegador.close();
    servidor.close();
    fs.rmSync(pasta, { recursive: true, force: true });
  }
}

principal()
  .catch((erro) => falhas.push(`a bancada quebrou: ${erro && erro.stack ? erro.stack : erro}`))
  .finally(() => {
    terminou = true;
    if (falhas.length) {
      for (const f of falhas) console.error(`FALHOU — ${f}`);
      process.exit(1);
    }
  });
