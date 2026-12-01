// O orçamento e o recuo da tela da página, no transmissor de produção.
//
// `ui/compartilhar-web.js` num contexto de VM, com o `VideoEncoder`, a captura,
// o som, o fluxo e o `.wasm` de mentira. O que se confere é o que só o
// JavaScript faz — a decisão é do `.wasm` e tem os testes dela em
// `seele_web::tela`:
//
// 0. o contrato: os vetores que o teste em Rust grava
//    (`crates/seele-web/tests/vetores/recuo-da-tela.json`) passam pelo
//    `decidirORecuo` da página, ida e volta, e o duble do `tela_recuo` só
//    aceita pedidos com as chaves desses vetores;
// 1. o `VideoEncoder` é configurado com a cadência e a banda que o `.wasm`
//    devolveu, e não com as pedidas;
// 2. com a escrita parada, a idade da fila chega ao recuo, e a troca
//    reconfigura **o mesmo** codificador (sem outro `VideoEncoder`, fluxo ou
//    abertura) e muda a cadência;
// 3. o descarte por fila no teto (oito escritas) vai ao recuo como
//    `descartou`, com a idade abaixo do limiar — sem som e com o som da tela;
// 4. `ajustar` com a mesma conta não mexe em nada; com outra (a prioridade),
//    reconfigura e recomeça o recuo;
// 5. um `configure` que lança não derruba o compartilhamento: a configuração
//    volta e o recuo desliga;
// 6. o relógio do recuo pergunta sem quadro e é limpo ao parar;
// 7. uma resposta torta é contada, e três seguidas desligam o recuo;
// 8. um `.wasm` antigo, sem o `tela_recuo`, e a câmera não recuam.
//
//     node apps/seele-app/bancada/recuo-da-tela.cjs
//
// Roda em Node puro, pela lista de `cargo xtask check-runtime`.

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const assert = require("node:assert/strict");

const fonte = fs.readFileSync(path.join(__dirname, "../ui/compartilhar-web.js"), "utf8");
const VETORES = JSON.parse(
  fs.readFileSync(path.join(__dirname, "../../../crates/seele-web/tests/vetores/recuo-da-tela.json"), "utf8"),
);
/** As chaves de um pedido de verdade (o `descartou` é opcional). */
const CHAVES_DO_PEDIDO = [...new Set(VETORES.flatMap((v) => Object.keys(v.pedido)))].sort();
const CHAVES_DA_RESPOSTA = Object.keys(VETORES[0].resposta).sort();
const tick = () => new Promise((ok) => setImmediate(ok));
const esperar = (ms) => new Promise((ok) => setTimeout(ok, ms));

/** A codificação que o `.wasm` novo devolve para 720p a 60 pedidos, sem banda. */
const CODIFICACAO = {
  codec: "avc1.42E028",
  largura: 1280,
  altura: 720,
  quadros: 30,
  banda_bps: 2_790_000,
  recuo: { degraus: [[30, 2_790_000], [15, 1_395_000], [8, 1_200_000]] },
};
/** A de movimento, para o `ajustar` que troca a prioridade. */
const DE_MOVIMENTO = { ...CODIFICACAO, quadros: 30, banda_bps: 2_790_000, recuo: { degraus: [[30, 2_790_000], [15, 1_200_000], [8, 1_200_000]] } };

/** Um contexto de VM com o JavaScript da página e os relógios contados. */
function contexto(globais) {
  const relogios = new Set();
  const ctx = vm.createContext({
    console: { ...console, warn: (...args) => globais.avisos.push(args.map(String).join(" ")) },
    Uint8Array,
    Promise,
    setTimeout,
    clearTimeout,
    setInterval: (fazer, ms) => {
      const id = setInterval(fazer, ms);
      relogios.add(id);
      return id;
    },
    clearInterval: (id) => {
      relogios.delete(id);
      clearInterval(id);
    },
    TextEncoder,
    TextDecoder,
    btoa,
    ...globais.extras,
  });
  vm.runInContext(fonte, ctx);
  return { ctx, relogios };
}

/**
 * Uma página com o transmissor carregado. `recuo` diz o que o `tela_recuo` de
 * mentira faz: `"regra"` (desce um degrau com a fila ≥ 400 ms ou com
 * descarte), `"torto"` (responde 1) ou `null` (o `.wasm` antigo, sem o export).
 */
function pagina({ recuo = "regra", comSom = false } = {}) {
  const relogio = { ms: 1_000 };
  const codificadores = [];
  const perguntas = [];
  const avisos = [];
  // A escrita do fluxo: na hora, parada (nunca resolve), ou à mão
  // (`escoar` resolve a mais velha), para fazer uma vazão menor que a produção.
  const escrita = { parada: false, aMao: false, esperando: [], feitas: 0 };
  const estado = { configureLanca: false, recuo, tortos: Infinity };

  class VideoEncoder {
    constructor({ output, error }) {
      this.output = output;
      this.error = error;
      this.state = "unconfigured";
      this.encodeQueueSize = 0;
      this.configuracoes = [];
      this.codificados = 0;
      codificadores.push(this);
    }
    configure(configuracao) {
      if (estado.configureLanca && this.configuracoes.length > 0) throw new Error("NotSupportedError de mentira");
      this.state = "configured";
      this.configuracoes.push({ ...configuracao });
    }
    encode(quadro, { keyFrame } = {}) {
      this.codificados += 1;
      this.output({ type: keyFrame ? "key" : "delta", timestamp: quadro.timestamp, byteLength: 1_000, copyTo() {} });
    }
    close() {
      this.state = "closed";
    }
  }
  class AudioEncoder {
    constructor({ output }) {
      this.output = output;
      this.state = "unconfigured";
    }
    configure() {
      this.state = "configured";
    }
    encode() {
      this.output({ byteLength: 100, copyTo() {} });
    }
    close() {
      this.state = "closed";
    }
  }
  class VideoFrame {
    constructor(_fonte, { timestamp }) {
      this.timestamp = timestamp;
    }
    close() {}
  }
  class OffscreenCanvas {
    getContext() {
      return { fillRect() {}, drawImage() {} };
    }
  }
  // A captura: uma fila por trilha, e cada `read` espera o próximo pedaço.
  const filas = { video: { itens: [], esperando: null }, audio: { itens: [], esperando: null } };
  function dar(tipo, item) {
    const fila = filas[tipo];
    if (fila.esperando) {
      const resolver = fila.esperando;
      fila.esperando = null;
      resolver({ done: false, value: item });
    } else fila.itens.push(item);
  }
  class MediaStreamTrackProcessor {
    constructor({ track }) {
      const fila = filas[track.kind];
      this.readable = {
        getReader: () => ({
          read: () => (fila.itens.length ? Promise.resolve({ done: false, value: fila.itens.shift() }) : new Promise((ok) => { fila.esperando = ok; })),
          cancel: () => {
            fila.esperando?.({ done: true });
            fila.esperando = null;
            return Promise.resolve();
          },
        }),
      };
    }
  }

  // O `.wasm`: a memória, o cabeçalho do quadro e, se for novo, o recuo.
  const memoria = { buffer: new ArrayBuffer(1 << 20) };
  let livre = 1_024;
  let saida = { ptr: 0, len: 0 };
  const dizer = (bytes) => {
    new Uint8Array(memoria.buffer).set(bytes, 512_000);
    saida = { ptr: 512_000, len: bytes.length };
  };
  const wasm = {
    memory: memoria,
    alocar(n) {
      const ptr = livre;
      livre += n + 8;
      return ptr;
    },
    liberar() {},
    saida_ptr: () => saida.ptr,
    saida_len: () => saida.len,
    tela_quadro(tipo, tamanho) {
      dizer([tipo, (tamanho >>> 24) & 255, (tamanho >>> 16) & 255, (tamanho >>> 8) & 255, tamanho & 255]);
      return 0;
    },
  };
  if (recuo) {
    wasm.tela_recuo = (ptr, len) => {
      const pedido = JSON.parse(new TextDecoder().decode(new Uint8Array(memoria.buffer, ptr, len)));
      perguntas.push(pedido);
      // O pedido tem a forma dos vetores de verdade.
      assert.deepEqual(Object.keys(pedido).sort(), CHAVES_DO_PEDIDO, "o pedido ao recuo saiu de outra forma");
      assert.equal(typeof pedido.descartou, "boolean");
      if (estado.recuo === "torto" && estado.tortos-- > 0) {
        dizer(new TextEncoder().encode('{"erro":"recuo"}'));
        return 1;
      }
      const antes = pedido.estado?.degrau ?? 0;
      const cheia = pedido.fila_ms >= 400 || pedido.descartou;
      const degrau = cheia ? Math.min(antes + 1, pedido.degraus.length - 1) : antes;
      const [quadros, banda] = pedido.degraus[degrau];
      const resposta = { estado: { degrau }, quadros, banda_bps: banda, mudou: degrau !== antes };
      assert.deepEqual(Object.keys(resposta).sort(), CHAVES_DA_RESPOSTA);
      dizer(new TextEncoder().encode(JSON.stringify(resposta)));
      return 0;
    };
  }

  const comandos = [];
  const sessao = {
    atender(comando, args) {
      comandos.push({ comando, args });
      if (comando === "codificacao_da_tela") {
        return { resposta: structuredClone(args.limites?.prioridade === "movimento" ? DE_MOVIMENTO : CODIFICACAO) };
      }
      if (comando === "abertura_da_tela") return { resposta: [1, 2, 3] };
      return { resposta: null };
    },
    abrirUmFluxo: async () => ({
      getWriter: () => ({
        write: () => {
          escrita.feitas += 1;
          if (escrita.aMao) return new Promise((ok) => escrita.esperando.push(ok));
          return escrita.parada ? new Promise(() => {}) : Promise.resolve();
        },
        close: () => Promise.resolve(),
      }),
    }),
  };

  const { ctx, relogios } = contexto({
    avisos,
    extras: {
      performance: { now: () => relogio.ms },
      VideoEncoder,
      AudioEncoder,
      VideoFrame,
      OffscreenCanvas,
      MediaStreamTrackProcessor,
    },
  });
  const transmissao = vm.runInContext("criarATransmissaoDoNavegador", ctx)({ sessao, wasm, eu: () => 1, emitir() {} });

  function trilha(kind) {
    return {
      kind,
      readyState: "live",
      addEventListener() {},
      stop() {
        this.readyState = "ended";
      },
      getSettings: () => (kind === "video" ? { width: 1920, height: 1080, displaySurface: "monitor" } : { sampleRate: 48_000 }),
    };
  }
  const midia = () => {
    const video = trilha("video");
    const som = comSom ? [trilha("audio")] : [];
    return { getTracks: () => [video, ...som], getVideoTracks: () => [video], getAudioTracks: () => som };
  };
  const entregar = (timestampUs) => dar("video", { timestamp: timestampUs, displayWidth: 1920, displayHeight: 1080, close() {} });
  const som = () => dar("audio", { sampleRate: 48_000, numberOfChannels: 2, close() {} });
  return { relogio, codificadores, perguntas, avisos, escrita, estado, comandos, transmissao, entregar, som, midia, relogios, ctx, wasm };
}

/** Abre a transmissão até o fluxo estar no ar. */
async function noAr(p, { camera = false, limites = { altura_maxima: 720, quadros_maximos: 60, banda_bps: null } } = {}) {
  p.transmissao.comecar(p.midia(), limites, { camera });
  p.transmissao.aoDobrar({ ScreenShareStarted: { person: 1, screen: 7 } });
  for (let i = 0; i < 5; i += 1) await tick();
}

/** Entrega um quadro da captura no instante `ms` da página e deixa a imagem andar. */
async function quadro(p, ms) {
  p.relogio.ms = ms;
  p.entregar(ms * 1_000);
  for (let i = 0; i < 3; i += 1) await tick();
}

/** Entrega um pedaço de som no instante `ms`. */
async function som(p, ms) {
  p.relogio.ms = ms;
  p.som();
  for (let i = 0; i < 3; i += 1) await tick();
}

const casos = [];
const caso = (nome, fazer) => casos.push({ nome, fazer });

caso("0: os vetores do Rust passam pelo decidirORecuo, ida e volta", async () => {
  const { ctx } = contexto({ avisos: [], extras: {} });
  const decidir = vm.runInContext("decidirORecuo", ctx);
  const memoria = { buffer: new ArrayBuffer(1 << 16) };
  for (const [i, vetor] of VETORES.entries()) {
    let saida;
    const wasm = {
      memory: memoria,
      alocar: () => 64,
      liberar() {},
      saida_ptr: () => 32_000,
      saida_len: () => saida.length,
      tela_recuo(ptr, len) {
        const pedido = JSON.parse(new TextDecoder().decode(new Uint8Array(memoria.buffer, ptr, len)));
        assert.deepEqual(pedido, vetor.pedido, `o vetor ${i}: a página escreveu outro pedido`);
        saida = new TextEncoder().encode(JSON.stringify(vetor.resposta));
        new Uint8Array(memoria.buffer).set(saida, 32_000);
        return 0;
      },
    };
    const lida = decidir(wasm, vetor.pedido);
    assert.deepEqual(JSON.parse(JSON.stringify(lida)), vetor.resposta, `o vetor ${i}: a página leu outra resposta`);
  }
  assert.ok(CHAVES_DO_PEDIDO.includes("descartou"), "os vetores não cobrem o descarte");
});

caso("1 e 2: o padrão no VideoEncoder, e a fila que trava desce um degrau no mesmo codificador", async () => {
  const p = pagina();
  await noAr(p);
  assert.equal(p.codificadores.length, 1);
  const [codificador] = p.codificadores;
  const primeira = codificador.configuracoes[0];
  assert.deepEqual([primeira.bitrate, primeira.framerate, primeira.width, primeira.height], [2_790_000, 30, 1280, 720]);
  assert.equal(p.relogios.size, 1, "o relógio do recuo não armou");

  await quadro(p, 1_000);
  assert.equal(codificador.codificados, 1);
  assert.equal(p.perguntas.length, 1, "a imagem não perguntou ao recuo");
  assert.deepEqual([p.perguntas[0].fila_ms, p.perguntas[0].descartou], [0, false]);
  assert.deepEqual(p.perguntas[0].degraus, CODIFICACAO.recuo.degraus);

  p.escrita.parada = true;
  await quadro(p, 1_100);
  assert.equal(p.perguntas.length, 1, "o recuo foi perguntado antes da volta dele");
  await quadro(p, 1_700);
  assert.equal(p.perguntas.length, 2);
  assert.ok(Math.abs(p.perguntas[1].fila_ms - 600) < 1e-6, `a idade da fila saiu ${p.perguntas[1].fila_ms}`);
  assert.equal(p.codificadores.length, 1, "o recuo abriu outro codificador");
  assert.equal(codificador.configuracoes.length, 2, "o recuo não reconfigurou o codificador");
  const depois = codificador.configuracoes[1];
  assert.deepEqual([depois.bitrate, depois.framerate, depois.width, depois.height], [1_395_000, 15, 1280, 720]);
  assert.equal(p.comandos.filter((c) => c.comando === "abertura_da_tela").length, 1, "o recuo refez a abertura");
  // A cadência é a nova: 40 ms depois não cabe em 15 por segundo (cabia em 30).
  const antes = codificador.codificados;
  await quadro(p, 1_740);
  assert.equal(codificador.codificados, antes, "a cadência não desceu com o recuo");
  await quadro(p, 1_770);
  assert.equal(codificador.codificados, antes + 1);
  p.transmissao.parar();
  assert.equal(p.relogios.size, 0, "o relógio do recuo ficou vivo depois de parar");
});

caso("3a: a fila no teto de oito escritas vai ao recuo como descarte, abaixo de 400 ms", async () => {
  // A vazão é três quartos da produção: um quadro a cada 34 ms, uma escrita
  // escoada a cada 45 ms. Com o descarte em oito escritas, a idade da mais
  // velha fica em uns 360 ms, abaixo do limiar, e só o descarte diz que a fila
  // está cheia.
  const p = pagina();
  await noAr(p);
  p.escrita.aMao = true;
  for (let ms = 1_000; ms <= 3_000; ms += 1) {
    if ((ms - 1_000) % 34 === 0) await quadro(p, ms);
    if (ms > 1_000 && (ms - 1_000) % 45 === 0 && p.escrita.esperando.length > 0) {
      p.relogio.ms = ms;
      p.escrita.esperando.shift()();
      for (let i = 0; i < 3; i += 1) await tick();
    }
  }
  const comDescarte = p.perguntas.filter((pergunta) => pergunta.descartou);
  assert.ok(comDescarte.length > 0, `nenhum descarte chegou ao recuo: ${JSON.stringify(p.perguntas)}`);
  assert.ok(p.perguntas.every((pergunta) => pergunta.fila_ms < 400), "a idade passou do limiar: o caso não prova o descarte");
  assert.ok(p.codificadores[0].configuracoes.length >= 2, "o descarte não derrubou o degrau");
  assert.equal(p.codificadores[0].configuracoes[1].framerate, 15);
  p.transmissao.parar();
});

caso("3b: com o som da tela na mesma fila, o descarte chega cedo e conta", async () => {
  const p = pagina({ comSom: true });
  await noAr(p);
  p.escrita.parada = true;
  await quadro(p, 1_000);
  for (let i = 1; i <= 9; i += 1) await som(p, 1_000 + 10 * i);
  // Nove escritas na fila desde 1000: o quadro de 1100 é descartado, sem
  // pergunta (100 ms desde a última); a de 1250 leva o descarte, com 250 ms.
  await quadro(p, 1_100);
  assert.equal(p.codificadores[0].codificados, 1, "o quadro com a fila no teto não foi descartado");
  await quadro(p, 1_250);
  const ultima = p.perguntas.at(-1);
  assert.deepEqual([ultima.descartou, ultima.fila_ms], [true, 250]);
  assert.equal(p.codificadores[0].configuracoes.length, 2, "o descarte com som não derrubou o degrau");
  p.transmissao.parar();
});

caso("4: ajustar com a mesma conta não mexe; com outra prioridade, reconfigura e recomeça o recuo", async () => {
  const p = pagina();
  await noAr(p);
  await quadro(p, 1_000);
  p.escrita.parada = true;
  await quadro(p, 1_100);
  await quadro(p, 1_700);
  const [codificador] = p.codificadores;
  assert.equal(codificador.configuracoes.length, 2);
  const degrauAntes = p.perguntas.at(-1).estado;
  p.transmissao.ajustar({ altura_maxima: 720, quadros_maximos: 60, banda_bps: null });
  assert.equal(codificador.configuracoes.length, 2, "a mesma conta reconfigurou o codificador");
  await quadro(p, 2_000);
  assert.notEqual(p.perguntas.at(-1).estado, null, "a mesma conta recomeçou o recuo");
  assert.ok(degrauAntes !== null);
  const configuracoes = codificador.configuracoes.length;
  p.transmissao.ajustar({ altura_maxima: 720, quadros_maximos: 60, banda_bps: null, prioridade: "movimento" });
  assert.equal(codificador.configuracoes.length, configuracoes + 1, "a prioridade nova não reconfigurou");
  const nova0 = codificador.configuracoes.at(-1);
  assert.deepEqual([nova0.bitrate, nova0.framerate], [2_790_000, 30]);
  await quadro(p, 2_300);
  const nova = p.perguntas.at(-1);
  assert.deepEqual([nova.estado, nova.degraus], [null, DE_MOVIMENTO.recuo.degraus], "o recuo não recomeçou na escada nova");
  p.transmissao.parar();
  assert.equal(p.relogios.size, 0);
});

caso("5: um configure que lança não derruba o compartilhamento", async () => {
  const p = pagina();
  await noAr(p);
  await quadro(p, 1_000);
  p.escrita.parada = true;
  p.estado.configureLanca = true;
  await quadro(p, 1_100);
  await quadro(p, 1_700);
  assert.equal(p.transmissao.noAr, true, "o configure que lançou derrubou o compartilhamento");
  const [codificador] = p.codificadores;
  assert.equal(codificador.configuracoes.length, 1);
  assert.ok(p.avisos.some((aviso) => aviso.includes("recuo desligou")), `sem aviso: ${p.avisos}`);
  assert.equal(p.relogios.size, 0, "o recuo desligado deixou o relógio vivo");
  // A cadência é a de antes (30): 40 ms depois ainda cabe.
  const antes = codificador.codificados;
  const perguntas = p.perguntas.length;
  await quadro(p, 1_740);
  assert.equal(codificador.codificados, antes + 1, "a cadência não voltou à de antes");
  await quadro(p, 2_500);
  assert.equal(p.perguntas.length, perguntas, "o recuo desligado foi perguntado");
  p.transmissao.parar();
});

caso("6: o relógio pergunta sem quadro e é limpo ao parar", async () => {
  const p = pagina();
  await noAr(p);
  assert.equal(p.perguntas.length, 0);
  p.relogio.ms = 5_000;
  await esperar(260);
  assert.ok(p.perguntas.length >= 1, "o relógio não perguntou sem quadro");
  p.transmissao.parar();
  assert.equal(p.relogios.size, 0, "o relógio ficou vivo depois de parar");
  const depois = p.perguntas.length;
  p.relogio.ms = 9_000;
  await esperar(260);
  assert.equal(p.perguntas.length, depois, "o relógio perguntou depois de parar");
});

caso("7: uma resposta torta é contada, e três seguidas desligam o recuo", async () => {
  const uma = pagina({ recuo: "torto" });
  uma.estado.tortos = 1;
  await noAr(uma);
  await quadro(uma, 1_000);
  await quadro(uma, 1_300);
  assert.equal(uma.perguntas.length, 2, "uma resposta torta desligou o recuo");
  assert.equal(uma.relogios.size, 1);
  uma.transmissao.parar();

  const tres = pagina({ recuo: "torto" });
  tres.estado.tortos = 3;
  await noAr(tres);
  for (const ms of [1_000, 1_300, 1_600, 1_900, 2_200]) await quadro(tres, ms);
  assert.equal(tres.perguntas.length, 3, "o recuo seguiu depois de três respostas tortas");
  assert.ok(tres.avisos.some((aviso) => aviso.includes("recuo desligou")));
  assert.equal(tres.relogios.size, 0);
  assert.equal(tres.transmissao.noAr, true);
  tres.transmissao.parar();
});

caso("8: um .wasm antigo e a câmera não recuam", async () => {
  const antigo = pagina({ recuo: null });
  await noAr(antigo);
  assert.equal(antigo.relogios.size, 0);
  antigo.escrita.parada = true;
  await quadro(antigo, 1_000);
  await quadro(antigo, 1_700);
  const [codificador] = antigo.codificadores;
  assert.equal(codificador.configuracoes.length, 1, "sem o export, a tela foi reconfigurada");
  await quadro(antigo, 1_740);
  assert.equal(codificador.codificados, 3, "sem o export, a cadência não ficou a de abertura");
  antigo.transmissao.parar();

  const camera = pagina();
  await noAr(camera, { camera: true });
  assert.equal(camera.relogios.size, 0);
  camera.escrita.parada = true;
  await quadro(camera, 1_000);
  await quadro(camera, 1_700);
  assert.equal(camera.perguntas.length, 0, "a câmera perguntou ao recuo");
  assert.equal(camera.codificadores[0].configuracoes.length, 1);
  camera.transmissao.parar();
});

(async () => {
  for (const { nome, fazer } of casos) {
    try {
      await fazer();
    } catch (erro) {
      // Um caso que falha pode deixar um relógio vivo: a saída é explícita.
      console.error(`recuo da tela: ${nome}`);
      console.error(erro);
      process.exit(1);
    }
  }
  console.log(`recuo da tela: ${casos.length} casos OK (os vetores do Rust, o VideoEncoder, a fila e o descarte com e sem som, o ajuste, o configure que lança, o relógio, as respostas tortas, o .wasm antigo e a câmera)`);
})().catch((erro) => {
  console.error(erro);
  process.exitCode = 1;
});
