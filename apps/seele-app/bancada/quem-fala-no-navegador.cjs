// **A marca de quem fala acende e apaga com a voz, na página** (relato de
// 22/12/2026: «tem delay pra mostrar a bolinha verde, às vezes tô falando e não
// mostra, e quando eu paro de falar ele fica verde»).
//
//     node apps/seele-app/bancada/quem-fala-no-navegador.cjs \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       target/debug/examples/servidor_da_bancada [--ui <pasta>]
//
// Duas páginas inteiras (`ui/`) num Chromium de verdade, na mesma sala de um
// servidor de verdade. O microfone de cada uma é um som que a bancada toca na
// hora que quer; daí em diante é tudo do produto: o portão, o codec, o
// transporte, a mistura e a tela. O que se mede é a tela: a cada quadro de
// animação, se o cartão e a linha de Ana estão com a marca acesa.
//
// O servidor só diz quem fala uma vez por segundo, e a página mostrava isso até
// para a própria pessoa. O servidor aqui pode ser o de uma versão que já está na
// rua: o `servidor_da_bancada` compilado dela. `--ui` mede outra página: a de
// antes do conserto reprova.
//
// Sai com 1 se uma marca não acompanhar a voz, dizendo qual.

const fs = require("node:fs");
const http = require("node:http");
const path = require("node:path");
const readline = require("node:readline");
const { spawn } = require("node:child_process");

const { chromium } = require("./playwright.cjs");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");

const [caminhoDoWasm, caminhoDoServidor] = process.argv.slice(2);
const daLinha = process.argv.indexOf("--ui");
const ui = daLinha > 0 ? path.resolve(process.argv[daLinha + 1]) : path.resolve(__dirname, "..", "ui");
if (![caminhoDoWasm, caminhoDoServidor].every((caminho) => caminho && fs.existsSync(caminho))) {
  console.error(
    "uso: node apps/seele-app/bancada/quem-fala-no-navegador.cjs <seele_web.wasm> <servidor_da_bancada> [--ui <pasta>]\n" +
      "  (cargo xtask web, e cargo build -p seele-server --example servidor_da_bancada)",
  );
  process.exit(2);
}

/**
 * A meta com folga para uma máquina carregada, como a do teste do aplicativo
 * (`crates/seele-conformance/tests/quem_fala_na_hora.rs`): 150 ms para acender e
 * 400 ms para apagar são o que se mede numa máquina normal.
 */
const ACENDER_ATE = 400;
const APAGAR_ATE = 750;
/** O tempo de até o servidor apagar a marca. */
const PAUSA = 2300;

const TIPOS = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".json": "application/json" };
const espera = (ms) => new Promise((pronto) => setTimeout(pronto, ms));

function servirAPagina() {
  const servidor = http.createServer((pedido, resposta) => {
    const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    const arquivo = nome === "seele_web.wasm" ? caminhoDoWasm : path.join(ui, nome);
    if (!fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) return resposta.writeHead(404).end();
    resposta.writeHead(200, { ...cabecalhosDaOrigem(`/${nome}`), "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream" });
    resposta.end(fs.readFileSync(arquivo));
  });
  return new Promise((pronto) => servidor.listen(0, "127.0.0.1", () => pronto(servidor)));
}

/** O servidor, só nesta máquina, e a primeira linha que ele diz. */
function subirOServidor() {
  const processo = spawn(caminhoDoServidor, ["--local"], { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((pronto, falhou) => {
    readline.createInterface({ input: processo.stdout }).once("line", (linha) => pronto({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => falhou(new Error(`o servidor saiu com ${codigo} antes de dizer o link`)));
  });
}

/** Na página, antes de tudo: o microfone que a bancada toca, e a marca lida a cada quadro. */
function preparar() {
  const HZ = 48000;
  const agora = () => performance.timeOrigin + performance.now();

  /** Fala: 24 harmônicos, dois formantes e quatro sílabas por segundo. */
  function fala(ms) {
    let fase = 0;
    return Float32Array.from({ length: (ms * HZ) / 1000 }, (_, i) => {
      const t = i / HZ;
      const f0 = 140 + 30 * Math.sin(t * 2.1 * 2 * Math.PI);
      fase += f0 / HZ;
      let valor = 0;
      for (let h = 1; h <= 24; h += 1) {
        const f = f0 * h;
        const formante = Math.exp(-(((f - 700) / 250) ** 2)) + 0.6 * Math.exp(-(((f - 1200) / 300) ** 2)) + 0.05;
        valor += (formante * Math.sin(fase * h * 2 * Math.PI)) / Math.sqrt(h);
      }
      return valor * (0.55 + 0.45 * Math.sin(t * 4 * 2 * Math.PI)) * 0.12;
    });
  }

  /** Um ventilador grave ao fundo, com o RMS em `dbfs`: ele segura o portão da ativação por voz aberto. */
  function ventilador(ms, dbfs) {
    let som = 0;
    const cru = Float32Array.from({ length: (ms * HZ) / 1000 }, () => (som += 0.02 * (Math.random() * 2 - 1 - som)));
    const ganho = 10 ** (dbfs / 20) / Math.sqrt(cru.reduce((soma, a) => soma + a * a, 0) / cru.length);
    return cru.map((a) => a * ganho);
  }

  let ctx = null;
  let destino = null;
  let fundo = null;
  const tocar = (amostras, { repete = false, em = 0 } = {}) => {
    const buffer = ctx.createBuffer(1, amostras.length, HZ);
    buffer.copyToChannel(amostras, 0);
    const fonte = ctx.createBufferSource();
    fonte.buffer = buffer;
    fonte.loop = repete;
    fonte.connect(destino);
    fonte.start(ctx.currentTime + em / 1000);
    return fonte;
  };
  navigator.mediaDevices.getUserMedia = async () => {
    ctx ??= new AudioContext({ sampleRate: HZ });
    destino = ctx.createMediaStreamDestination();
    await ctx.resume();
    return destino.stream;
  };

  /** Cada mudança da marca de Ana, onde a pessoa a vê: o cartão da chamada e a linha da lista. */
  const marcas = { cartao: [], lista: [] };
  const lugares = {
    cartao: () => document.querySelector('#chamada-grade .chamada-cartao[data-pessoa^="ana"]')?.dataset.fala === "sim",
    lista: () => [...document.querySelectorAll("#lista-roster .pessoa.falando")].some((linha) => linha.textContent.includes("ana")),
  };
  const olhar = () => {
    for (const [onde, ler] of Object.entries(lugares)) {
      const acesa = ler();
      if ((marcas[onde].at(-1)?.acesa ?? false) !== acesa) marcas[onde].push({ quando: agora(), acesa });
    }
    requestAnimationFrame(olhar);
  };
  requestAnimationFrame(olhar);

  /** Quando cada quadro com voz sai do codificador desta página, ou chega ao decodificador dela. */
  const quadros = [];
  const { encode } = AudioEncoder.prototype;
  AudioEncoder.prototype.encode = function (...args) {
    quadros.push(agora());
    return encode.apply(this, args);
  };
  const { decode } = AudioDecoder.prototype;
  AudioDecoder.prototype.decode = function (pedaco) {
    if (pedaco.byteLength > 2) quadros.push(agora());
    return decode.call(this, pedaco);
  };

  const contextos = [];
  const DeVerdade = AudioContext;
  window.AudioContext = class extends DeVerdade {
    constructor(...args) {
      super(...args);
      contextos.push(this);
    }
  };

  window.bancada = {
    agora,
    marcas,
    quadros,
    contextos,
    /** Quantas vezes a tela foi mandada desenhar por mudança de telemetria. */
    avisos: 0,
    /** Fala por `ms`; devolve quando a voz começa e quando acaba. */
    falar(ms) {
      const em = 40;
      const comecou = agora() + em;
      tocar(fala(ms), { em });
      return { comecou, acabou: comecou + ms };
    },
    /** O fundo de agora em diante: silêncio (`null`) ou um ventilador. */
    fundo(dbfs) {
      fundo?.stop();
      fundo = dbfs === null ? null : tocar(ventilador(2000, dbfs), { repete: true });
    },
  };
}

const invocar = (aba, comando, args = {}) => aba.evaluate(({ comando, args }) => window.__TAURI__.core.invoke(comando, args), { comando, args });

async function abrirUmaPagina(navegador, endereco, link, apelido) {
  const contexto = await navegador.newContext({ viewport: { width: 1280, height: 800 } });
  const aba = await contexto.newPage();
  aba.on("pageerror", (erro) => console.error(`${apelido}: ${erro.message}`));
  await aba.addInitScript(preparar);
  await aba.goto(endereco);
  await aba.evaluate(
    async ({ link, apelido }) => {
      const identidade = await identidadeDaPagina();
      await identidade.abrir(link);
      const entrada = await identidade.entrar(apelido);
      if (!entrada.ok) throw new Error(`${apelido} não entrou: ${JSON.stringify(entrada)}`);
      depoisDeConectar(entrada.resposta, link);
      window.__TAURI__.event.listen("seele://event", ({ payload }) => (window.bancada.avisos += payload === "TelemetryChanged"));
    },
    { link, apelido },
  );
  return aba;
}

async function sentar(aba, modo) {
  await invocar(aba, "set_voice_mode", { mode: modo });
  const { voice_rooms: salas } = await invocar(aba, "snapshot");
  await invocar(aba, "enter_voice_room", { voiceRoom: salas[0].id, senha: null });
  await aba.waitForFunction(async () => (await window.__TAURI__.core.invoke("snapshot")).abertura_do_audio === "aberto", null, { timeout: 15000 });
}

// ------------------------------------------------------------------ a medida

const falhas = [];

/**
 * O que a marca de Ana levou para acender e apagar nesta página, em ms: do
 * primeiro e do último quadro com voz que passou por ela, ou, com `peloSom`, do
 * que a bancada fez (o som que começou e parou, a tecla, o mudo).
 */
async function medir(aba, onde, { comecou, acabou, peloSom = false }) {
  const { marcas, quadros } = await aba.evaluate((onde) => ({ marcas: window.bancada.marcas[onde], quadros: window.bancada.quadros }), onde);
  if (!peloSom) {
    const daFala = quadros.filter((quando) => quando >= comecou && quando < acabou + 1500);
    comecou = daFala[0] ?? comecou;
    acabou = daFala.at(-1) ?? acabou;
  }
  const antes = marcas.filter((m) => m.quando < comecou).at(-1)?.acesa ?? false;
  const acesa = antes ? { quando: comecou } : marcas.find((m) => m.quando >= comecou && m.acesa && m.quando < acabou + 2000);
  const depois = acesa && marcas.find((m) => m.quando >= Math.max(acabou, acesa.quando) && !m.acesa);
  const jaApagada = acesa && !(marcas.filter((m) => m.quando < acabou).at(-1)?.acesa ?? false) && acesa.quando < acabou;
  return { acendeu: acesa ? acesa.quando - comecou : null, apagou: !acesa ? null : jaApagada ? 0 : depois ? depois.quando - acabou : null };
}

function cena(nome, medidas, limites = { acender: ACENDER_ATE, apagar: APAGAR_ATE }) {
  const faixa = (valores) => {
    const vistos = valores.filter((v) => v !== null).sort((a, b) => a - b).map(Math.round);
    const nunca = valores.length - vistos.length;
    const texto = vistos.length ? `${vistos[0]}/${vistos[vistos.length >> 1]}/${vistos.at(-1)} ms` : "—";
    return nunca ? `${texto} (nunca: ${nunca} de ${valores.length})` : texto;
  };
  console.log(`MEDIDA ${nome.padEnd(62)} acende ${faixa(medidas.map((m) => m.acendeu)).padEnd(32)} apaga ${faixa(medidas.map((m) => m.apagou))}`);
  for (const { acendeu, apagou } of medidas) {
    if (acendeu === null || acendeu > limites.acender) falhas.push(`${nome}: acendeu em ${acendeu}`);
    if (apagou === null || apagou > limites.apagar) falhas.push(`${nome}: apagou em ${apagou}`);
  }
}

(async () => {
  const pagina = await servirAPagina();
  const servidor = await subirOServidor();
  let navegador = null;
  try {
    navegador = await chromium().launch({ args: ["--autoplay-policy=no-user-gesture-required"] });
    const endereco = `http://localhost:${pagina.address().port}/index.html`;
    const ana = await abrirUmaPagina(navegador, endereco, servidor.link, "ana");
    const bia = await abrirUmaPagina(navegador, endereco, servidor.link, "bia");
    for (const aba of [ana, bia]) {
      await sentar(aba, "VoiceActivated");
      await aba.evaluate(() => abrirChamada());
    }
    await espera(1500);
    const janelas = [["para quem fala", ana], ["para quem ouve", bia]];
    /** Mede `falas` nas duas janelas, nos dois lugares em que a marca aparece. */
    const nasJanelas = async (nome, falas, limites) => {
      for (const [quem, aba] of janelas) {
        for (const onde of ["cartao", "lista"]) {
          const medidas = [];
          for (const fala of falas) medidas.push(await medir(aba, onde, fala));
          cena(`${nome}, ${quem} (${onde})`, medidas, limites);
        }
      }
    };
    const falar = async (ms, peloSom = false) => {
      const fala = await ana.evaluate((ms) => window.bancada.falar(ms), ms);
      await espera(ms + PAUSA);
      return { ...fala, peloSom };
    };
    /** Por quanto tempo a marca de Ana ficou acesa de `de` a `ate`: tem de ser nada. */
    const apagada = async (nome, de, ate) => {
      for (const [quem, aba] of janelas) {
        const marcas = await aba.evaluate(() => window.bancada.marcas.cartao);
        const acesa = marcas.reduce((soma, m, i) => soma + (m.acesa ? Math.max(0, Math.min(marcas[i + 1]?.quando ?? ate, ate) - Math.max(m.quando, de)) : 0), 0);
        console.log(`MEDIDA ${`${nome}, ${quem}`.padEnd(62)} acesa por ${Math.round(acesa)} ms`);
        if (acesa > 0) falhas.push(`${nome}, ${quem}: acesa por ${acesa} ms`);
      }
    };

    // Ativação por voz. As pausas não são múltiplas do segundo do servidor: as
    // falas caem espalhadas pelo tique dele.
    for (const [nome, dura, vezes] of [["fala de 1,6 s", 1600, 4], ["fala curta de 300 ms", 300, 8], ["fala de 900 ms", 900, 4]]) {
      const falas = [];
      for (let vez = 0; vez < vezes; vez += 1) {
        falas.push(await falar(dura));
        await espera(130);
      }
      await nasJanelas(nome, falas);
    }

    // Um aviso para acender e outro para apagar, e não um por quadro de áudio:
    // 3 s de fala são 150 quadros.
    const antes = await bia.evaluate(() => window.bancada.avisos);
    await falar(3000);
    const avisos = (await bia.evaluate(() => window.bancada.avisos)) - antes;
    console.log(`MEDIDA avisos à tela em ${(3000 + PAUSA) / 1000} s com 3 s de fala: ${avisos}`);
    if (avisos >= 60) falhas.push(`a voz avisou a tela ${avisos} vezes numa fala de 3 s`);

    // Sempre aberto tudo sai do microfone, e na ativação por voz o ventilador
    // segura o portão aberto depois da frase: a marca segue a voz.
    for (const [modo, nome, dbfs] of [["Open", "sempre aberto, silêncio", null], ["Open", "sempre aberto, ventilador a -45 dBFS", -45], ["VoiceActivated", "por voz, ventilador a -45 dBFS", -45]]) {
      await invocar(ana, "set_voice_mode", { mode: modo });
      await ana.evaluate((dbfs) => window.bancada.fundo(dbfs), dbfs);
      await espera(1500);
      const calada = await ana.evaluate(() => window.bancada.agora());
      await espera(2000);
      const fala = await falar(1200, true);
      await espera(700);
      await apagada(`${nome}, antes da fala`, calada, fala.comecou);
      await nasJanelas(`${nome}, na fala`, [fala]);
      await apagada(`${nome}, depois da fala`, fala.acabou + APAGAR_ATE, fala.acabou + 2900);
    }
    await ana.evaluate(() => window.bancada.fundo(null));

    // Mudo no meio da fala, e segurar para falar com a voz tocando o tempo todo.
    await invocar(ana, "set_voice_mode", { mode: "VoiceActivated" });
    const noMudo = await ana.evaluate(() => window.bancada.falar(4000));
    await espera(1500);
    noMudo.peloSom = true;
    noMudo.acabou = await ana.evaluate(() => (window.__TAURI__.core.invoke("set_muted", { on: true }), window.bancada.agora()));
    await espera(4000);
    await nasJanelas("mudo no meio da fala", [noMudo]);
    await invocar(ana, "set_muted", { on: false });
    await invocar(ana, "set_voice_mode", { mode: "PushToTalk" });
    await espera(PAUSA);
    await ana.evaluate(() => window.bancada.falar(4000));
    await espera(1000);
    const comecou = await ana.evaluate(() => (window.__TAURI__.core.invoke("set_talking", { talking: true }), window.bancada.agora()));
    await espera(1000);
    const acabou = await ana.evaluate(() => (window.__TAURI__.core.invoke("set_talking", { talking: false }), window.bancada.agora()));
    await espera(PAUSA);
    await nasJanelas("segurar para falar", [{ comecou, acabou, peloSom: true }]);
    await invocar(ana, "set_voice_mode", { mode: "VoiceActivated" });

    // Com o som desligado a voz ainda chega, e a marca continua a dela.
    await invocar(bia, "set_total_isolation", { on: true });
    await espera(500);
    await nasJanelas("com o som desligado em quem ouve", [await falar(1600)]);
    await invocar(bia, "set_total_isolation", { on: false });

    // Sem ouvir, vale o servidor, no ritmo dele: com o áudio da página parado, e
    // fora da sala.
    const doServidor = { acender: 2000, apagar: 2000 };
    await bia.evaluate(() => Promise.all(window.bancada.contextos.map((ctx) => ctx.suspend())));
    let fala = await falar(3000, true);
    cena("sem áudio na página de quem olha", [await medir(bia, "lista", fala)], doServidor);
    await bia.evaluate(() => Promise.all(window.bancada.contextos.map((ctx) => ctx.resume())));
    await invocar(bia, "leave_voice_room");
    await espera(1000);
    fala = await falar(3000, true);
    cena("fora da sala de quem fala", [await medir(bia, "lista", fala)], doServidor);

    if (falhas.length) throw new Error(falhas.join("\n"));
  } finally {
    await navegador?.close();
    servidor.processo.stdin.end();
    pagina.close();
  }
})().catch((erro) => {
  console.error(erro);
  process.exitCode = 1;
});
