// O worker da cifra da nuvem (N7 do plano «a voz e a tela pela nuvem»): roda
// dentro da `RTCRtpScriptTransform` de cada faixa da segunda conexão da página,
// a com o SFU da Cloudflare de quem hospeda.
//
// Quem o carrega é a `nuvem-web.js` (`new Worker("nuvem-cifra-worker.js")`),
// e não a página: sem `window`, ele estouraria lá. Uma instância por conexão,
// com a própria instância do `seele_web_cifra.wasm` (o crate `seele-web-cifra`:
// só a cifra, que o `.wasm` da página não leva), compilada aqui a partir dos
// bytes que a página manda.
//
// # O que passa por aqui
//
// - **O que sai** (a voz, a tela, a câmera, o som da tela que esta página
//   publica): cada quadro codificado é cifrado pelo `.wasm`
//   (`nuvem_cifrar`) antes do empacotador. **A voz é a do portão de hoje**: a
//   faixa que a página publica é um silêncio, e cada quadro que o navegador
//   codifica dele é trocado pelo Opus que o `voz-web.js` codificou e mandou
//   para cá; sem Opus na fila, o quadro não sai, a não ser a voz calada a
//   cada `INTERVALO_DA_VOZ_CALADA_MS` (`nuvem_voz_calada`), que mantém a faixa
//   viva na nuvem e diz a quem assina que ela não caiu.
// - **O que chega** (as faixas assinadas): cada quadro é decifrado
//   (`nuvem_decifrar`) e devolvido à página, que o entrega à cadeia de hoje: a
//   voz à recepção e à mistura do `voz-web.js`, a tela ao palco. O vídeo
//   segue também para o decodificador do navegador (sem ele, o navegador
//   pediria quadro-chave a cada 200 ms à nuvem); a voz não.
//
// O JavaScript daqui só move bytes e alças: a chave, o remetente, o que fica
// em claro no H.264 e a janela contra repetição são do `.wasm`
// (`seele_web_cifra::cifra`).

"use strict";

/**
 * De quanto em quanto tempo sai a voz calada: a constante do `seele-proto`
 * (`INTERVALO_DA_VOZ_CALADA_MS`), lida do `.wasm` quando ele compila, e não
 * uma cópia daqui. Quem assina conta com ela para ver a queda da nuvem.
 */
let intervaloDaVozCalada = Infinity;

/** Quantos quadros de Opus podem esperar o próximo quadro do navegador. */
const FILA_DA_VOZ = 3;

/** Os tipos de faixa, pelo número da fronteira (`seele_web_cifra::cifra::tipo_de`). */
const TIPOS = Object.freeze({ Voz: 0, Tela: 1, Camera: 2, SomDaTela: 3 });

let w = null;
const antesDoWasm = [];
/** As faixas, pelo id que a página deu a cada transformação. */
const faixas = new Map();
const contas = { cifrados: 0, decifrados: 0, falhasDeDecifrar: 0, semRemetente: 0, vozCalada: 0, vozDescartada: 0, maiorSilencioMs: 0 };
/** Quando chegou o último pacote de uma faixa assinada (para o maior silêncio). */
let ultimaChegada = null;

function comBytes(bytes, f) {
  const p = w.alocar(bytes.length);
  new Uint8Array(w.memory.buffer).set(bytes, p);
  try {
    return f(p, bytes.length);
  } finally {
    w.liberar(p, bytes.length);
  }
}
const saida = () => new Uint8Array(w.memory.buffer, w.saida_ptr(), w.saida_len()).slice();
const texto = () => new TextDecoder().decode(saida());

function faixa(id) {
  let dela = faixas.get(id);
  if (!dela) {
    dela = { id, tipo: null, lado: null, alca: 0, remetente: null, fila: [], ultimaSaida: 0, seq: 0, transformer: null, espelho: false, fechada: false };
    faixas.set(id, dela);
  }
  return dela;
}

/** Cria o cifrador de uma faixa publicada, quando há chave, remetente e `.wasm`. */
function armarOCifrador(dela) {
  if (!w || dela.alca || dela.remetente === null || dela.tipo === null) return;
  const alca = w.nuvem_cifrador(dela.remetente, TIPOS[dela.tipo]);
  if (alca === 0) {
    self.postMessage({ tipo: "falha", texto: `cifrador: ${texto()}` });
    return;
  }
  dela.alca = alca;
  // O primeiro quadro cifrado de uma tela tem de ser uma chave: quem assina
  // não tem de onde começar sem ela.
  if (dela.tipo === "Tela" || dela.tipo === "Camera") pedirChave(dela);
}

/**
 * **Um quadro-chave já.** Com `generateKeyFrame` na transformação (o WebKit
 * 26.5), aqui mesmo. Sem ele (o Chromium 151 não tem, achado da N9), quem
 * reinicia o codificador é a página, pelo `RTCRtpSender`: o worker não tem o
 * sender.
 */
function pedirChave(dela) {
  if (typeof dela.transformer?.generateKeyFrame === "function") {
    dela.transformer.generateKeyFrame().catch(() => self.postMessage({ tipo: "chave-pelo-sender", id: dela.id }));
    return;
  }
  self.postMessage({ tipo: "chave-pelo-sender", id: dela.id });
}

function atender(m) {
  switch (m.tipo) {
    case "chave":
      comBytes(Uint8Array.from(m.chave), (p, n) => w.nuvem_chave(m.epoca, p, n));
      for (const dela of faixas.values()) armarOCifrador(dela);
      break;
    case "publicada": {
      const dela = faixa(m.id);
      dela.tipo = m.faixa;
      dela.remetente = m.remetente;
      dela.espelho = Boolean(m.espelho);
      armarOCifrador(dela);
      break;
    }
    case "assinada": {
      const dela = faixa(m.id);
      dela.tipo = m.faixa;
      dela.remetente = m.remetente;
      dela.lado = "entrada";
      w.nuvem_vigia_assinou(performance.now());
      break;
    }
    case "voz": {
      const dela = faixa(m.id);
      dela.fila.push(new Uint8Array(m.opus));
      while (dela.fila.length > FILA_DA_VOZ) {
        dela.fila.shift();
        contas.vozDescartada += 1;
      }
      break;
    }
    case "pedir-chave":
      pedirChave(faixa(m.id));
      break;
    case "fechou": {
      const dela = faixas.get(m.id);
      if (dela) {
        dela.fechada = true;
        if (dela.alca) w.nuvem_soltar(dela.alca);
        dela.alca = 0;
        dela.fila.length = 0;
      }
      break;
    }
    default:
      break;
  }
}

self.onmessage = async ({ data }) => {
  if (data.tipo === "wasm") {
    try {
      const { instance } = await WebAssembly.instantiate(data.bytes, {});
      w = instance.exports;
      intervaloDaVozCalada = w.nuvem_intervalo_da_voz_calada_ms();
    } catch (falha) {
      self.postMessage({ tipo: "falha", texto: `o .wasm não compilou: ${falha}` });
      return;
    }
    for (const m of antesDoWasm.splice(0)) atender(m);
    for (const dela of faixas.values()) armarOCifrador(dela);
    return;
  }
  if (!w) antesDoWasm.push(data);
  else atender(data);
};

/** O Opus que sai agora no lugar do quadro do silêncio, ou `null` para não sair nada. */
function vozDaVez(dela) {
  const agora = performance.now();
  const opus = dela.fila.shift();
  if (opus) {
    dela.ultimaSaida = agora;
    return opus;
  }
  if (agora - dela.ultimaSaida < intervaloDaVozCalada) return null;
  dela.ultimaSaida = agora;
  contas.vozCalada += 1;
  w.nuvem_voz_calada();
  return saida();
}

function sair(dela, quadro, fila) {
  if (!w || !dela.alca || dela.fechada) {
    contas.semRemetente += 1;
    return;
  }
  let claro;
  if (dela.tipo === "Voz") {
    claro = vozDaVez(dela);
    if (!claro) return;
  } else {
    claro = new Uint8Array(quadro.data);
    // O espelho de quem transmite: o quadro em claro volta à página, que o
    // desenha como o espelho da própria tela de hoje.
    if (dela.espelho) {
      const copia = claro.slice();
      self.postMessage({ tipo: "espelho", id: dela.id, chave: quadro.type === "key", dados: copia.buffer }, [copia.buffer]);
    }
  }
  if (comBytes(claro, (p, n) => w.nuvem_cifrar(dela.alca, p, n)) !== 0) {
    self.postMessage({ tipo: "falha", texto: `cifrar: ${texto()}` });
    return;
  }
  quadro.data = saida().buffer;
  contas.cifrados += 1;
  fila.enqueue(quadro);
}

function chegar(dela, quadro, fila) {
  if (!w || dela.remetente === null || dela.fechada) return;
  // Todo pacote que chega é sinal de vida da nuvem, decifre ou não.
  const agora = performance.now();
  w.nuvem_vigia_chegou(agora);
  if (ultimaChegada !== null) contas.maiorSilencioMs = Math.max(contas.maiorSilencioMs, Math.round(agora - ultimaChegada));
  ultimaChegada = agora;
  const cifrado = new Uint8Array(quadro.data);
  if (comBytes(cifrado, (p, n) => w.nuvem_decifrar(TIPOS[dela.tipo], dela.remetente, p, n)) !== 0) {
    contas.falhasDeDecifrar += 1;
    return;
  }
  contas.decifrados += 1;
  const claro = saida();
  if (dela.tipo === "Tela" || dela.tipo === "Camera") {
    const copia = claro.slice();
    self.postMessage({ tipo: "quadro", id: dela.id, chave: quadro.type === "key", dados: copia.buffer }, [copia.buffer]);
    quadro.data = claro.buffer;
    fila.enqueue(quadro);
    return;
  }
  // A voz e o som da tela: a sequência e o carimbo do RTP, para o buffer de
  // jitter de hoje. Sem a sequência nos metadados (um navegador que não a
  // dá), conta os quadros que chegaram: a perda passa por silêncio.
  const meta = typeof quadro.getMetadata === "function" ? quadro.getMetadata() : {};
  dela.seq = Number.isInteger(meta.sequenceNumber) ? meta.sequenceNumber : (dela.seq + 1) & 0xffff;
  const carimbo = Number.isInteger(meta.rtpTimestamp) ? meta.rtpTimestamp : quadro.timestamp;
  self.postMessage({ tipo: "quadro", id: dela.id, seq: dela.seq, carimbo: carimbo >>> 0, dados: claro.buffer }, [claro.buffer]);
}

self.onrtctransform = (evento) => {
  const { id, lado } = evento.transformer.options;
  const dela = faixa(id);
  dela.transformer = evento.transformer;
  armarOCifrador(dela);
  const transformar = new TransformStream({
    transform(quadro, fila) {
      try {
        if (lado === "saida") sair(dela, quadro, fila);
        else chegar(dela, quadro, fila);
      } catch (falha) {
        self.postMessage({ tipo: "falha", texto: String(falha) });
      }
    },
  });
  evento.transformer.readable.pipeThrough(transformar).pipeTo(evento.transformer.writable).catch(() => {});
};

setInterval(() => self.postMessage({ tipo: "contas", contas: { ...contas } }), 1000);

/**
 * **A queda da nuvem, vista daqui** (decisão do coordenador): com ao menos uma
 * voz assinada, nenhum pacote de faixa assinada no limiar do `seele-proto`
 * (`SILENCIO_QUE_E_QUEDA_MS` com duas vozes ou mais, `…_COM_UMA_VOZ_MS` com
 * uma) é a nuvem que sumiu. A regra é do `.wasm`
 * (`seele_web_cifra::vigia`); daqui sai só o aviso, uma vez.
 */
let calou = false;
setInterval(() => {
  if (!w || calou) return;
  let vozes = 0;
  for (const dela of faixas.values()) if (dela.lado === "entrada" && dela.tipo === "Voz" && !dela.fechada) vozes += 1;
  if (w.nuvem_vigia_calou(performance.now(), vozes) === 1) {
    calou = true;
    self.postMessage({ tipo: "calou" });
  }
}, 100);
