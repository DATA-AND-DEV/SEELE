// A prova da nuvem no navegador (parte N1 do plano
// `docs/superpowers/plans/2026-12-02-voz-e-tela-pela-nuvem.md`): uma tela H.264
// e uma voz Opus de verdade (o codificador do navegador), **cifradas quadro a
// quadro** pela `RTCRtpScriptTransform`, passam por um SFU com a API do
// Cloudflare Realtime e são decifradas e tocadas do outro lado — no Chromium e
// no WebKit. O relatório é `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`.
//
//   PLAYWRIGHT=… node apps/seele-app/bancada/prova-da-nuvem.cjs --sfu-de-teste
//   PLAYWRIGHT=… SEELE_CF_SFU_APP_ID=… SEELE_CF_SFU_SEGREDO=… \
//     node apps/seele-app/bancada/prova-da-nuvem.cjs [--motores chromium,webkit] \
//     [--caminhos direto,nuvem] [--formas claro,inteiro,nal1,nal3] [--segundos 15]
//
// **Fora do CI, de propósito** (`SEM_LUGAR` em `xtask/src/check_runtime.rs`):
// o caminho que importa é a Cloudflare real, que precisa da credencial do dono,
// e nenhum teste automático chama a Cloudflare. Com `--sfu-de-teste` ela roda
// contra o `SfuDeTeste` da N2, que o exemplo `prova_da_nuvem` sobe
// (`cargo run -p seele-enlace --example prova_da_nuvem -- --servir-sfu-de-teste`):
// prova a bancada, não a Cloudflare. A credencial só é lida do ambiente, e
// nunca é impressa nem gravada.
//
// # O que passa
//
// - **Quem transmite** (uma página): um `<canvas>` animado (um relógio e
//   blocos que andam, para o codificador ter o que codificar) em
//   `captureStream(30)`, 1280×720, H.264 preferido; e um oscilador do WebAudio
//   como voz. Cada quadro codificado passa pelo worker da cifra antes do
//   empacotador.
// - **Quem assiste** (outra página, no mesmo navegador): decifra no worker,
//   antes do desempacotado ir ao decodificador, e toca num `<video>`.
//
// # As formas (as mesmas do exemplo em Rust, com o mesmo formato)
//
// - `claro`: sem cifra (o controle);
// - `inteiro`: o quadro inteiro cifrado;
// - `nalN`: o começo de cada NAL e os primeiros N bytes de cada fatia (NAL 1
//   a 5) em claro, SPS e PPS em claro, o resto cifrado e escapado (a prevenção
//   de emulação do H.264), com `0x80` no fim. A voz vai sempre inteira cifrada.
// - `n3`: a forma de `seele_proto::cifra_de_midia` (N3), byte a byte: em
//   claro até o cabeçalho da primeira NAL de fatia e o começo do cabeçalho da
//   fatia até o `pic_parameter_set_id` (o `bytes_em_claro` depois da prova), o
//   resto do quadro cifrado junto (as fatias seguintes também), o AAD com o
//   tipo da carga, o rodapé e o claro; um remetente por faixa. `n3-antiga`: a
//   mesma, com o `bytes_em_claro` de antes da prova (só o cabeçalho da NAL).
//
// AES-256-GCM; nonce = remetente (u32) ‖ contador (u64), um contador por
// remetente para a voz e o vídeo juntos; o cabeçalho de 9 bytes (época u8,
// contador u64) vai **no fim** do quadro; o AAD é o cabeçalho e o que ficou em
// claro das fatias. Para medir o atraso, quem transmite põe o instante (8
// bytes, `float64` em ms da época) **dentro** do que é cifrado; na forma clara,
// em 16 dígitos hexadecimais no fim (nada de `00 00 01` no fio).
//
// # O que se mede
//
// - Atraso: do quadro codificado sair da transformação de quem transmite até
//   entrar decifrado na de quem assiste (sem o decodificador e sem o buffer de
//   reprodução: o mesmo trecho que o exemplo em Rust mede).
// - Travadas: intervalos de mais de 200 ms entre quadros **apresentados**
//   (`requestVideoFrameCallback`), na janela; e o `freezeCount` do `getStats`
//   onde ele existe.
// - A voz: quantos quadros decifrados por segundo e o atraso.

const http = require("node:http");
const { spawn } = require("node:child_process");
const path = require("node:path");
const fs = require("node:fs");
const motores = require("./playwright.cjs");

const BASE_DA_CLOUDFLARE = "https://rtc.live.cloudflare.com/v1";
const CONGELADO_MS = 200;

// ---- os argumentos --------------------------------------------------------------

function argumentos() {
  const lista = process.argv.slice(2);
  const a = {
    motores: ["chromium", "webkit"],
    caminhos: ["direto", "nuvem"],
    formas: ["claro", "inteiro", "nal1", "nal3"],
    segundos: 15,
    aquecimento: 3,
    sfuDeTeste: false,
    sfuUrl: null,
    saida: null,
  };
  for (let i = 0; i < lista.length; i += 1) {
    const valor = () => lista[++i];
    switch (lista[i]) {
      case "--motores": a.motores = valor().split(","); break;
      case "--caminhos": a.caminhos = valor().split(","); break;
      case "--formas": a.formas = valor().split(","); break;
      case "--segundos": a.segundos = Number(valor()); break;
      case "--aquecimento": a.aquecimento = Number(valor()); break;
      case "--sfu-de-teste": a.sfuDeTeste = true; break;
      case "--sfu-url": a.sfuUrl = valor(); break;
      case "--saida": a.saida = valor(); break;
      default:
        if (!lista[i].startsWith("--playwright=")) throw new Error(`argumento desconhecido: ${lista[i]}`);
    }
  }
  return a;
}

// ---- a API do SFU (a da Cloudflare, ou a do SFU de teste) --------------------------

class Sfu {
  constructor(base, app, segredo) {
    this.base = base.replace(/\/$/, "");
    this.app = app;
    // O segredo fica só aqui, no Node: a página nunca o vê.
    Object.defineProperty(this, "segredo", { value: segredo, enumerable: false });
    this.sessoes = [];
  }

  async pedir(metodo, caminho, corpo) {
    const resposta = await fetch(`${this.base}/apps/${this.app}/${caminho}`, {
      method: metodo,
      headers: { authorization: `Bearer ${this.segredo}`, "content-type": "application/json" },
      body: corpo === undefined ? undefined : JSON.stringify(corpo),
      signal: AbortSignal.timeout(5000),
    });
    const texto = await resposta.text();
    if (!resposta.ok) throw new Error(`${caminho}: HTTP ${resposta.status}: ${texto}`);
    const valor = texto ? JSON.parse(texto) : {};
    if (valor.errorCode) throw new Error(`${caminho}: ${valor.errorCode} ${valor.errorDescription}`);
    return valor;
  }

  async novaSessao() {
    const v = await this.pedir("POST", "sessions/new");
    this.sessoes.push({ id: v.sessionId, mids: [] });
    return v.sessionId;
  }

  lembrar(sessao, mids) {
    this.sessoes.find((s) => s.id === sessao)?.mids.push(...mids);
  }

  async publicar(sessao, oferta, faixas) {
    const v = await this.pedir("POST", `sessions/${sessao}/tracks/new`, {
      sessionDescription: { type: "offer", sdp: oferta },
      tracks: faixas.map(({ mid, nome }) => ({ location: "local", mid, trackName: nome })),
    });
    this.lembrar(sessao, faixas.map((f) => f.mid));
    return v.sessionDescription.sdp;
  }

  // A Cloudflare só deixa assinar uma faixa quando quem publica já está ligado
  // e mandando pacotes dela: até lá, responde 200 com `not_found_track_error`
  // (ainda ligando) ou `empty_track_error` (ligado, sem pacotes) dentro da
  // faixa, e a sessão que tentou fica presa (406 depois). Tenta de novo, numa
  // sessão nova a cada vez, por até 15 s. Devolve a sessão que assinou.
  async assinar(de) {
    const prazo = Date.now() + 15000;
    for (;;) {
      const sessao = await this.novaSessao();
      const v = await this.pedir("POST", `sessions/${sessao}/tracks/new`, {
        tracks: de.map(({ sessao: s, nome }) => ({ location: "remote", sessionId: s, trackName: nome })),
      });
      const erros = (v.tracks || []).filter((t) => t.errorCode);
      if (!erros.length) {
        this.lembrar(sessao, v.tracks.map((t) => t.mid));
        return { sessao, oferta: v.requiresImmediateRenegotiation ? v.sessionDescription.sdp : null, faixas: v.tracks };
      }
      const esperar = erros.every((t) => t.errorCode === "not_found_track_error" || t.errorCode === "empty_track_error");
      if (!esperar || Date.now() > prazo) {
        throw new Error(`assinar: ${erros.map((t) => `${t.errorCode}: ${t.errorDescription}`).join("; ")}`);
      }
      await new Promise((r) => setTimeout(r, 200));
    }
  }

  async renegociar(sessao, resposta) {
    await this.pedir("PUT", `sessions/${sessao}/renegotiate`, { sessionDescription: { type: "answer", sdp: resposta } });
  }

  async encerrar() {
    const sessoes = this.sessoes.splice(0);
    for (const s of sessoes) {
      if (!s.mids.length) continue;
      await this.pedir("PUT", `sessions/${s.id}/tracks/close`, { tracks: s.mids.map((mid) => ({ mid })), force: true }).catch(() => {});
    }
  }
}

function nomeAleatorio() {
  return [...crypto.getRandomValues(new Uint8Array(16))].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** Sobe o SFU de teste da N2 pelo exemplo em Rust e espera a linha dele. */
function subirSfuDeTeste() {
  const raiz = path.join(__dirname, "..", "..", "..");
  const filho = spawn("cargo", ["run", "-q", "-p", "seele-enlace", "--example", "prova_da_nuvem", "--", "--servir-sfu-de-teste"], {
    cwd: raiz,
    stdio: ["pipe", "pipe", "inherit"],
  });
  return new Promise((resolver, recusar) => {
    let juntado = "";
    filho.stdout.on("data", (pedaco) => {
      juntado += pedaco;
      const linha = juntado.split("\n").find((l) => l.startsWith("{"));
      if (linha) {
        const v = JSON.parse(linha);
        resolver({ sfu: new Sfu(v.url, v.app, v.segredo), parar: () => filho.stdin.end() });
      }
    });
    filho.on("exit", (codigo) => recusar(new Error(`o SFU de teste saiu com ${codigo}`)));
  });
}

// ---- a página e o worker -----------------------------------------------------------

/** O worker da cifra: roda dentro da `RTCRtpScriptTransform`. */
const WORKER = String.raw`
"use strict";
const CABECALHO = 9;
let chave = null;
let contador = 0n;
let remetente = 0;
const contas = { saida: { video: 0, audio: 0, chaves: 0, semFatia: 0 }, entrada: { video: 0, audio: 0, falhasVideo: 0, falhasAudio: 0, latVideo: [], latAudio: [] } };

const agora = () => performance.timeOrigin + performance.now();

function juntar(partes) {
  const total = partes.reduce((n, p) => n + p.length, 0);
  const saida = new Uint8Array(total);
  let i = 0;
  for (const p of partes) { saida.set(p, i); i += p.length; }
  return saida;
}

function nonce(rem, cont) {
  const n = new Uint8Array(12);
  const d = new DataView(n.buffer);
  d.setUint32(0, rem);
  d.setBigUint64(4, cont);
  return n;
}

async function selar(segredo, extra) {
  const cabecalho = new Uint8Array(CABECALHO);
  cabecalho[0] = 0;
  new DataView(cabecalho.buffer).setBigUint64(1, contador);
  const iv = nonce(remetente, contador);
  contador += 1n;
  const cifra = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: juntar([cabecalho, extra]) }, chave, segredo));
  return juntar([cifra, cabecalho]);
}

async function abrir(rem, selado, extra) {
  if (selado.length < 16 + CABECALHO) throw new Error("curto");
  const cabecalho = selado.subarray(selado.length - CABECALHO);
  const cont = new DataView(cabecalho.buffer, cabecalho.byteOffset).getBigUint64(1);
  const aberto = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: nonce(rem, cont), additionalData: juntar([cabecalho, extra]) },
    chave,
    selado.subarray(0, selado.length - CABECALHO),
  );
  return new Uint8Array(aberto);
}

/** As NALs de um quadro Annex-B, sem os começos e sem os zeros do fim. */
function nals(q) {
  const comecos = [];
  for (let i = 0; i + 2 < q.length; ) {
    if (q[i] === 0 && q[i + 1] === 0 && q[i + 2] === 1) { comecos.push([i, i + 3]); i += 3; } else i += 1;
  }
  const saida = [];
  comecos.forEach(([, inicio], k) => {
    let fim = k + 1 < comecos.length ? comecos[k + 1][0] : q.length;
    while (fim > inicio && q[fim - 1] === 0) fim -= 1;
    if (fim > inicio) saida.push(q.subarray(inicio, fim));
  });
  return saida;
}

const eFatia = (nal) => { const t = nal[0] & 0x1f; return t >= 1 && t <= 5; };
const zerosNoFim = (d) => { let z = 0; for (let i = d.length - 1; i >= 0 && z < 2 && d[i] === 0; i -= 1) z += 1; return z; };

function escapar(dados, zeros) {
  const saida = [];
  for (const b of dados) {
    if (zeros >= 2 && b <= 3) { saida.push(3); zeros = 0; }
    saida.push(b);
    zeros = b === 0 ? zeros + 1 : 0;
  }
  saida.push(0x80);
  return Uint8Array.from(saida);
}

function desescapar(dados, zeros) {
  if (!dados.length || dados[dados.length - 1] !== 0x80) throw new Error("sem o fim");
  const saida = [];
  for (const b of dados.subarray(0, dados.length - 1)) {
    if (zeros >= 2 && b === 3) { zeros = 0; continue; }
    saida.push(b);
    zeros = b === 0 ? zeros + 1 : 0;
  }
  return Uint8Array.from(saida);
}

const INICIO = Uint8Array.of(0, 0, 0, 1);

async function cifrarNal(quadro, instante, claro) {
  const partes = nals(quadro).map((nal) => (eFatia(nal) && nal.length > claro ? [nal.subarray(0, claro), nal.subarray(claro)] : [nal, null]));
  const ultima = partes.map((p) => p[1] !== null).lastIndexOf(true);
  if (ultima < 0) { contas.saida.semFatia += 1; return null; }
  const emClaro = juntar(partes.filter((p) => p[1]).map((p) => p[0]));
  const selado = await selar(juntar([...partes.filter((p) => p[1]).map((p) => p[1]), instante]), emClaro);
  let resto = selado;
  const saida = [];
  partes.forEach(([c, s], i) => {
    saida.push(INICIO, c);
    if (s) {
      const n = i === ultima ? resto.length : s.length;
      saida.push(escapar(resto.subarray(0, n), zerosNoFim(c)));
      resto = resto.subarray(n);
    }
  });
  return juntar(saida);
}

async function decifrarNal(quadro, claro, rem) {
  const partes = nals(quadro).map((nal) => (eFatia(nal) && nal.length > claro ? [nal.subarray(0, claro), desescapar(nal.subarray(claro), zerosNoFim(nal.subarray(0, claro)))] : [nal, null]));
  const ultima = partes.map((p) => p[1] !== null).lastIndexOf(true);
  if (ultima < 0) throw new Error("sem fatia");
  const emClaro = juntar(partes.filter((p) => p[1]).map((p) => p[0]));
  const aberto = await abrir(rem, juntar(partes.filter((p) => p[1]).map((p) => p[1])), emClaro);
  const instante = new DataView(aberto.buffer, aberto.byteOffset + aberto.length - 8).getFloat64(0);
  let resto = aberto.subarray(0, aberto.length - 8);
  const saida = [];
  partes.forEach(([c, s], i) => {
    saida.push(INICIO, c);
    if (s) {
      const n = i === ultima ? resto.length : Math.min(s.length, resto.length);
      saida.push(resto.subarray(0, n));
      resto = resto.subarray(n);
    }
  });
  return { dados: juntar(saida), instante };
}

// ---- a forma da N3 (seele_proto::cifra_de_midia), byte a byte ----
// O claro vai até o cabeçalho da primeira NAL de fatia (mais "extra" bytes, na
// variante n3+K); o AAD é o tipo da carga (1 voz, 2 vídeo), o rodapé e o claro
// conferido (cada unidade com o tamanho u32 na frente); no vídeo, a cifra e o
// rodapé ganham 0x80 e passam pela prevenção de emulação, começando do zero.
// Um remetente por faixa, cada um com o seu contador.
const contadoresN3 = { video: 0n, audio: 0n };
const REMETENTE_N3 = { video: 1, audio: 2 };

function unidadesN3(q) {
  const inicios = [];
  for (let i = 0; i + 2 < q.length; i += 1) if (q[i] === 0 && q[i + 1] === 0 && q[i + 2] === 1) inicios.push(i + 3);
  return inicios.map((inicio, k) => {
    let fim = k + 1 < inicios.length ? inicios[k + 1] - 3 : q.length;
    fim = Math.max(fim, inicio);
    while (fim > inicio && q[fim - 1] === 0) fim -= 1;
    return [inicio, fim];
  });
}

// O claro de bytes_em_claro: até o cabeçalho da primeira fatia e, na regra
// nova, o começo do cabeçalho da fatia até o pic_parameter_set_id (Exp-Golomb,
// pulando o 03 da prevenção de emulação), estendido até um byte que não é zero.
// "antiga" é a regra de antes da prova: só o cabeçalho da unidade.
function claroN3(tipo, q, antiga) {
  if (tipo === "audio") return 0;
  const u = unidadesN3(q).find(([i]) => { const t = q[i] & 0x1f; return t >= 1 && t <= 5; });
  if (!u) return 0;
  const inicio = u[0];
  if (antiga) return inicio + 1;
  let byte = inicio + 1, bit = 0, zeros = 0;
  const um = () => {
    if (bit === 0 && zeros >= 2 && q[byte] === 3) { byte += 1; zeros = 0; }
    if (byte >= q.length) throw new Error("acabou");
    const b = q[byte];
    const v = (b >> (7 - bit)) & 1;
    bit += 1;
    if (bit === 8) { bit = 0; byte += 1; zeros = b === 0 ? zeros + 1 : 0; }
    return v;
  };
  const ue = () => {
    let z = 0;
    while (um() === 0) { z += 1; if (z > 31) return false; }
    for (let i = 0; i < z; i += 1) um();
    return true;
  };
  try {
    for (let i = 0; i < 3; i += 1) if (!ue()) break;
  } catch (_) {
    return inicio + 1;
  }
  let fim = bit === 0 ? byte : byte + 1;
  while (q[fim - 1] === 0) {
    if (fim >= q.length) return inicio + 1;
    fim += 1;
  }
  return fim;
}

function conferidoN3(tipo, claro) {
  if (tipo === "audio") return claro;
  const us = unidadesN3(claro);
  let primeiro = us.length ? us[0][0] - 3 : claro.length;
  while (primeiro > 0 && claro[primeiro - 1] === 0) primeiro -= 1;
  const pedacos = [claro.subarray(0, primeiro), ...us.map(([i, f]) => claro.subarray(i, f))];
  return juntar(pedacos.flatMap((p) => { const t = new Uint8Array(4); new DataView(t.buffer).setUint32(0, p.length); return [t, p]; }));
}

function escaparN3(dados) {
  const saida = [];
  let zeros = 0;
  for (const b of dados) {
    if (zeros >= 2 && b <= 3) { saida.push(3); zeros = 0; }
    saida.push(b);
    zeros = b === 0 ? zeros + 1 : 0;
  }
  return Uint8Array.from(saida);
}

function desescaparN3(dados) {
  const saida = [];
  let zeros = 0;
  for (const b of dados) {
    if (zeros >= 2 && b === 3) { zeros = 0; continue; }
    saida.push(b);
    zeros = b === 0 ? zeros + 1 : 0;
  }
  return Uint8Array.from(saida);
}

async function cifrarN3(tipo, dados, instante, extra) {
  const n = claroN3(tipo, dados, extra);
  const claro = dados.subarray(0, n);
  const cont = contadoresN3[tipo];
  contadoresN3[tipo] += 1n;
  const rodape = new Uint8Array(CABECALHO);
  new DataView(rodape.buffer).setBigUint64(1, cont);
  const aad = juntar([Uint8Array.of(tipo === "audio" ? 1 : 2), rodape, conferidoN3(tipo, claro)]);
  const cifra = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce(REMETENTE_N3[tipo], cont), additionalData: aad }, chave, juntar([dados.subarray(n), instante])));
  const corpo = juntar([cifra, rodape]);
  return tipo === "audio" ? juntar([claro, corpo]) : juntar([claro, escaparN3(juntar([corpo, Uint8Array.of(0x80)]))]);
}

async function decifrarN3(tipo, dados, extra) {
  const n = claroN3(tipo, dados, extra);
  const claro = dados.subarray(0, n);
  let corpo = dados.subarray(n);
  if (tipo !== "audio") {
    corpo = desescaparN3(corpo);
    if (corpo[corpo.length - 1] !== 0x80) throw new Error("sem a parada");
    corpo = corpo.subarray(0, corpo.length - 1);
  }
  const rodape = corpo.subarray(corpo.length - CABECALHO);
  const cont = new DataView(rodape.buffer, rodape.byteOffset).getBigUint64(1);
  const aad = juntar([Uint8Array.of(tipo === "audio" ? 1 : 2), rodape, conferidoN3(tipo, claro)]);
  const aberto = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce(REMETENTE_N3[tipo], cont), additionalData: aad }, chave, corpo.subarray(0, corpo.length - CABECALHO)));
  return {
    dados: juntar([claro, aberto.subarray(0, aberto.length - 8)]),
    instante: new DataView(aberto.buffer, aberto.byteOffset + aberto.length - 8).getFloat64(0),
  };
}

const hex = (instante) => new TextEncoder().encode(Math.round(instante * 1000).toString(16).padStart(16, "0"));
const deHex = (b) => parseInt(new TextDecoder().decode(b), 16) / 1000;

async function sair(quadro, tipo, forma, claro) {
  const dados = new Uint8Array(quadro.data);
  const instante = agora();
  const bytes = new Uint8Array(8);
  new DataView(bytes.buffer).setFloat64(0, instante);
  let saida;
  if (forma === "n3") saida = await cifrarN3(tipo, dados, bytes, claro);
  else if (forma === "claro") saida = juntar([dados, hex(instante)]);
  else if (tipo === "audio" || forma === "inteiro") saida = await selar(juntar([dados, bytes]), new Uint8Array(0));
  else saida = (await cifrarNal(dados, bytes, claro)) ?? juntar([dados, hex(instante)]);
  contas.saida[tipo] += 1;
  if (tipo === "video" && quadro.type === "key") contas.saida.chaves += 1;
  quadro.data = saida.buffer;
  return quadro;
}

async function entrar(quadro, tipo, forma, claro, rem) {
  const dados = new Uint8Array(quadro.data);
  let aberto;
  if (forma === "n3") {
    aberto = await decifrarN3(tipo, dados, claro);
  } else if (forma === "claro") {
    aberto = { dados: dados.subarray(0, dados.length - 16), instante: deHex(dados.subarray(dados.length - 16)) };
  } else if (tipo === "audio" || forma === "inteiro") {
    const a = await abrir(rem, dados, new Uint8Array(0));
    aberto = { dados: a.subarray(0, a.length - 8), instante: new DataView(a.buffer, a.byteOffset + a.length - 8).getFloat64(0) };
  } else {
    aberto = await decifrarNal(dados, claro, rem);
  }
  quadro.data = aberto.dados.slice().buffer;
  contas.entrada[tipo] += 1;
  (tipo === "video" ? contas.entrada.latVideo : contas.entrada.latAudio).push(agora() - aberto.instante);
  return quadro;
}

let preparada = null;

onrtctransform = (evento) => {
  const { lado, tipo, forma, claro, rem, chaveBruta } = evento.transformer.options;
  remetente = lado === "saida" ? rem : remetente;
  preparada ??= crypto.subtle.importKey("raw", new Uint8Array(chaveBruta), "AES-GCM", false, ["encrypt", "decrypt"]).then((k) => { chave = k; });
  const transformar = new TransformStream({
    async transform(quadro, saida) {
      await preparada;
      try {
        saida.enqueue(lado === "saida" ? await sair(quadro, tipo, forma, claro) : await entrar(quadro, tipo, forma, claro, rem));
      } catch (_) {
        if (lado === "entrada") contas.entrada[tipo === "video" ? "falhasVideo" : "falhasAudio"] += 1;
      }
    },
  });
  evento.transformer.readable.pipeThrough(transformar).pipeTo(evento.transformer.writable);
};

setInterval(() => {
  self.postMessage(JSON.parse(JSON.stringify(contas)));
  contas.entrada.latVideo = [];
  contas.entrada.latAudio = [];
}, 250);
`;

const PAGINA = String.raw`<!doctype html>
<html><head><meta charset="utf-8"><title>prova da nuvem</title></head>
<body>
<canvas id="tela" width="1280" height="720"></canvas>
<video id="video" autoplay muted playsinline width="640" height="360"></video>
<script>
"use strict";
const CHAVE = Array.from({ length: 32 }, () => 0x42);
const REMETENTE = 0x5ee10001;
const w = { contas: null, apresentados: [], latVideo: [], latAudio: [] };
window.prova = w;

function novoWorker() {
  const worker = new Worker("/cifra-worker.js");
  worker.onmessage = (m) => {
    w.contas = m.data;
    w.latVideo.push(...m.data.entrada.latVideo.map((l) => [performance.timeOrigin + performance.now(), l]));
    w.latAudio.push(...m.data.entrada.latAudio.map((l) => [performance.timeOrigin + performance.now(), l]));
  };
  return worker;
}

function transformar(alvo, worker, lado, tipo, forma) {
  if (forma === "sem-transformacao") return;
  // nalN: N bytes da fatia em claro; n3-antiga: a forma da N3 com a regra de
  // antes da prova (só o cabeçalho da unidade em claro).
  const claro = forma.startsWith("nal") ? Number(forma.slice(3)) : forma === "n3-antiga" ? 1 : 0;
  const base = forma.startsWith("n3") ? "n3" : forma.replace(/\d+$/, "");
  alvo.transform = new RTCRtpScriptTransform(worker, { lado, tipo, forma: base, claro, rem: REMETENTE, chaveBruta: CHAVE });
}

/** Espera o ICE juntar os candidatos: as descrições vão inteiras, sem trickle. */
function juntados(pc) {
  if (pc.iceGatheringState === "complete") return Promise.resolve();
  return new Promise((r) => {
    pc.addEventListener("icegatheringstatechange", () => pc.iceGatheringState === "complete" && r());
    setTimeout(r, 3000);
  });
}

function preferirH264(transceptor) {
  const codecs = RTCRtpReceiver.getCapabilities("video").codecs;
  const h264 = codecs.filter((c) => /h264/i.test(c.mimeType) && /packetization-mode=1/.test(c.sdpFmtpLine || ""));
  const resto = codecs.filter((c) => /rtx|red|ulpfec/i.test(c.mimeType));
  transceptor.setCodecPreferences([...h264, ...resto]);
}

window.transmitir = async function (forma) {
  const tela = document.getElementById("tela");
  const g = tela.getContext("2d");
  let n = 0;
  setInterval(() => {
    n += 1;
    g.fillStyle = "hsl(" + ((n * 3) % 360) + ",60%,30%)";
    g.fillRect(0, 0, 1280, 720);
    for (let i = 0; i < 40; i += 1) {
      g.fillStyle = "hsl(" + ((i * 37 + n) % 360) + ",80%,60%)";
      g.fillRect(((i * 97 + n * 7) % 1280), ((i * 53 + n * 3) % 720), 80, 60);
    }
    g.fillStyle = "#fff";
    g.font = "64px monospace";
    g.fillText(String(n), 40, 100);
  }, 1000 / 30);
  const faixaDeVideo = tela.captureStream(30).getVideoTracks()[0];
  const ctx = new AudioContext();
  await ctx.resume().catch(() => {});
  const osc = ctx.createOscillator();
  osc.frequency.value = 440;
  const destino = ctx.createMediaStreamDestination();
  osc.connect(destino);
  osc.start();
  const faixaDeVoz = destino.stream.getAudioTracks()[0];

  const pc = new RTCPeerConnection();
  w.pc = pc;
  const worker = novoWorker();
  const tv = pc.addTransceiver(faixaDeVideo, { direction: "sendonly" });
  const ta = pc.addTransceiver(faixaDeVoz, { direction: "sendonly" });
  preferirH264(tv);
  transformar(tv.sender, worker, "saida", "video", forma);
  transformar(ta.sender, worker, "saida", "audio", forma);
  const parametros = tv.sender.getParameters();
  if (parametros.encodings?.[0]) {
    parametros.encodings[0].maxBitrate = 4000000;
    await tv.sender.setParameters(parametros).catch(() => {});
  }
  await pc.setLocalDescription(await pc.createOffer());
  await juntados(pc);
  return { oferta: pc.localDescription.sdp, video: tv.mid, audio: ta.mid };
};

window.aceitarResposta = async function (sdp) {
  await w.pc.setRemoteDescription({ type: "answer", sdp });
};

window.assistir = async function (oferta, forma) {
  const pc = new RTCPeerConnection();
  w.pc = pc;
  const worker = novoWorker();
  const video = document.getElementById("video");
  const fluxo = new MediaStream();
  pc.ontrack = (e) => {
    transformar(e.receiver, worker, "entrada", e.track.kind, forma);
    fluxo.addTrack(e.track);
    video.srcObject = fluxo;
    video.play().catch(() => {});
  };
  const quadro = (agora, meta) => {
    w.apresentados.push(performance.timeOrigin + agora);
    video.requestVideoFrameCallback(quadro);
  };
  video.requestVideoFrameCallback(quadro);
  await pc.setRemoteDescription({ type: "offer", sdp: oferta });
  await pc.setLocalDescription(await pc.createAnswer());
  await juntados(pc);
  return pc.localDescription.sdp;
};

window.estatisticas = async function () {
  const r = {};
  for (const s of (await w.pc.getStats()).values()) {
    if (s.type === "inbound-rtp" || s.type === "outbound-rtp") r[s.type + ":" + s.kind] = s;
  }
  return r;
};
</script>
</body></html>`;

function servir() {
  const servidor = http.createServer((pedido, resposta) => {
    if (pedido.url === "/cifra-worker.js") {
      resposta.writeHead(200, { "content-type": "text/javascript" });
      resposta.end(WORKER);
    } else {
      resposta.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      resposta.end(PAGINA);
    }
  });
  return new Promise((r) => servidor.listen(0, "127.0.0.1", () => r(servidor)));
}

// ---- uma célula ----------------------------------------------------------------------

const espera = (ms) => new Promise((r) => setTimeout(r, ms));

function percentil(valores, p) {
  if (!valores.length) return NaN;
  const o = [...valores].sort((x, y) => x - y);
  return o[Math.round((o.length - 1) * p)];
}

async function abrirPagina(navegador, url) {
  const contexto = await navegador.newContext();
  const pagina = await contexto.newPage();
  const erros = [];
  pagina.on("pageerror", (e) => erros.push(String(e)));
  pagina.on("console", (m) => m.type() === "error" && erros.push(m.text()));
  await pagina.goto(url);
  // O WebAudio de alguns motores só toca depois de um gesto.
  await pagina.mouse.click(5, 5);
  return { pagina, contexto, erros };
}

async function medir(navegador, url, caminho, forma, sfu, op) {
  const quem = await abrirPagina(navegador, url);
  const vê = await abrirPagina(navegador, url);
  try {
    const publicado = await quem.pagina.evaluate((f) => window.transmitir(f), forma);
    if (caminho === "direto") {
      const resposta = await vê.pagina.evaluate(([o, f]) => window.assistir(o, f), [publicado.oferta, forma]);
      await quem.pagina.evaluate((r) => window.aceitarResposta(r), resposta);
    } else {
      const nomes = { video: nomeAleatorio(), audio: nomeAleatorio() };
      const sessaoT = await sfu.novaSessao();
      const respostaT = await sfu.publicar(sessaoT, publicado.oferta, [
        { mid: publicado.video, nome: nomes.video },
        { mid: publicado.audio, nome: nomes.audio },
      ]);
      await quem.pagina.evaluate((r) => window.aceitarResposta(r), respostaT);
      const remotas = await sfu.assinar([
        { sessao: sessaoT, nome: nomes.video },
        { sessao: sessaoT, nome: nomes.audio },
      ]);
      if (!remotas.oferta) throw new Error("o SFU não mandou oferta para assinar");
      const respostaE = await vê.pagina.evaluate(([o, f]) => window.assistir(o, f), [remotas.oferta, forma]);
      await sfu.renegociar(remotas.sessao, respostaE);
    }
    await espera(op.aquecimento * 1000);
    const inicio = await vê.pagina.evaluate(() => performance.timeOrigin + performance.now());
    await espera(op.segundos * 1000);
    const fim = await vê.pagina.evaluate(() => performance.timeOrigin + performance.now());
    const dela = await vê.pagina.evaluate(() => ({ apresentados: window.prova.apresentados, latVideo: window.prova.latVideo, latAudio: window.prova.latAudio, contas: window.prova.contas }));
    const statsE = await vê.pagina.evaluate(() => window.estatisticas());
    const statsT = await quem.pagina.evaluate(() => window.estatisticas());
    const contasT = await quem.pagina.evaluate(() => window.prova.contas);
    const janela = (t) => t >= inicio && t < fim;
    const apresentados = dela.apresentados.filter(janela);
    let travadas = 0;
    let congelado = 0;
    let anterior = inicio;
    for (const t of [...apresentados, fim]) {
      if (t - anterior > CONGELADO_MS) { travadas += 1; congelado += t - anterior; }
      anterior = t;
    }
    const latV = dela.latVideo.filter(([t]) => janela(t)).map(([, l]) => l);
    const latA = dela.latAudio.filter(([t]) => janela(t)).map(([, l]) => l);
    const iv = statsE["inbound-rtp:video"] || {};
    const ia = statsE["inbound-rtp:audio"] || {};
    const ov = statsT["outbound-rtp:video"] || {};
    return {
      apresentados: apresentados.length,
      quadrosPorSegundo: apresentados.length / op.segundos,
      travadas,
      congelado,
      latVideo: [percentil(latV, 0.5), percentil(latV, 0.95)],
      latAudio: [percentil(latA, 0.5), percentil(latA, 0.95)],
      vozPorSegundo: latA.length / op.segundos,
      falhasVideo: dela.contas?.entrada.falhasVideo ?? 0,
      falhasAudio: dela.contas?.entrada.falhasAudio ?? 0,
      decifradosVideo: dela.contas?.entrada.video ?? 0,
      saidosVideo: contasT?.saida.video ?? 0,
      chavesSaidas: contasT?.saida.chaves ?? 0,
      semFatia: contasT?.saida.semFatia ?? 0,
      decodificados: iv.framesDecoded,
      freezeCount: iv.freezeCount,
      pli: iv.pliCount,
      nack: iv.nackCount,
      perdidos: iv.packetsLost,
      codecDeEntrada: statsE[`codec:${iv.codecId}`]?.mimeType,
      codificador: ov.encoderImplementation,
      larguraAltura: iv.frameWidth ? `${iv.frameWidth}×${iv.frameHeight}` : "—",
      kbpsSaida: ov.bytesSent ? Math.round((ov.bytesSent * 8) / 1000 / (op.segundos + op.aquecimento)) : undefined,
      vozConcealed: ia.totalSamplesReceived ? ia.concealedSamples / ia.totalSamplesReceived : undefined,
      erros: [...quem.erros, ...vê.erros].slice(0, 3),
    };
  } finally {
    await quem.contexto.close();
    await vê.contexto.close();
    if (sfu) await sfu.encerrar();
  }
}

const umaCasa = (v) => (v === undefined || Number.isNaN(v) ? "—" : v.toFixed(1).replace(".", ","));

function linha(motor, caminho, forma, m) {
  return `| ${motor} | ${caminho} | ${forma} | ${m.apresentados} (${umaCasa(m.quadrosPorSegundo)}/s) | ${m.decifradosVideo}/${m.saidosVideo} | ${m.falhasVideo} | ${umaCasa(m.latVideo[0])} | ${umaCasa(m.latVideo[1])} | ${m.travadas} | ${umaCasa(m.congelado)} | ${m.freezeCount ?? "—"} | ${m.pli ?? "—"} | ${umaCasa(m.vozPorSegundo)}/s | ${m.falhasAudio} | ${umaCasa(m.latAudio[0])} | ${umaCasa(m.latAudio[1])} | ${m.larguraAltura} | ${m.kbpsSaida ?? "—"} |`;
}

const CABECALHO =
  "| motor | caminho | forma | apresentados | decifrados/saídos | falhas | quadro mediana (ms) | quadro p95 (ms) | travadas | congelado (ms) | freezeCount | PLI | voz decifrada | falhas da voz | voz mediana (ms) | voz p95 (ms) | imagem | kbps |\n" +
  "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|";

async function principal() {
  const a = argumentos();
  let sfu = null;
  let pararSfu = () => {};
  if (a.caminhos.includes("nuvem")) {
    if (a.sfuDeTeste) {
      ({ sfu, parar: pararSfu } = await subirSfuDeTeste());
      console.error("nuvem: o SFU de teste da N2");
    } else if (process.env.SEELE_CF_SFU_APP_ID && process.env.SEELE_CF_SFU_SEGREDO) {
      sfu = new Sfu(a.sfuUrl || BASE_DA_CLOUDFLARE, process.env.SEELE_CF_SFU_APP_ID, process.env.SEELE_CF_SFU_SEGREDO);
      console.error(`nuvem: ${sfu.base}`);
    } else {
      console.error("nuvem: sem SEELE_CF_SFU_APP_ID e SEELE_CF_SFU_SEGREDO (nem --sfu-de-teste); fica de fora");
      a.caminhos = a.caminhos.filter((c) => c !== "nuvem");
    }
  }
  const servidor = await servir();
  const url = `http://127.0.0.1:${servidor.address().port}/`;
  const resultados = [];
  console.log(`janela ${a.segundos} s depois de ${a.aquecimento} s\n`);
  console.log(CABECALHO);
  try {
    for (const motor of a.motores) {
      const navegador = await motores[motor]().launch(
        motor === "chromium" ? { args: ["--autoplay-policy=no-user-gesture-required"] } : {},
      );
      try {
        for (const forma of a.formas) {
          for (const caminho of a.caminhos) {
            let m;
            try {
              m = await medir(navegador, url, caminho, forma, caminho === "nuvem" ? sfu : null, a);
            } catch (falha) {
              console.log(`| ${motor} | ${caminho} | ${forma} | falhou: ${String(falha.message).split("\n")[0]} |`);
              continue;
            }
            const nome = caminho === "nuvem" ? (a.sfuDeTeste ? "SFU de teste" : "Cloudflare") : caminho;
            console.log(linha(motor, nome, forma, m));
            if (m.erros.length) console.error(`    erros na página: ${m.erros.join(" · ")}`);
            console.error(`    PLI ${m.pli ?? "—"}, NACK ${m.nack ?? "—"}, perdidos ${m.perdidos ?? "—"}, chaves saídas ${m.chavesSaidas}, sem fatia ${m.semFatia}, decodificados ${m.decodificados ?? "—"}, codificador ${m.codificador ?? "—"}`);
            resultados.push({ motor, caminho, forma, ...m });
          }
        }
      } finally {
        await navegador.close();
      }
    }
  } finally {
    servidor.close();
    pararSfu();
  }
  if (a.saida) fs.writeFileSync(a.saida, JSON.stringify(resultados, null, 2));
}

principal().catch((falha) => {
  console.error(falha);
  process.exitCode = 1;
});
