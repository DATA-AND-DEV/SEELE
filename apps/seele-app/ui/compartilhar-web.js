// Compartilhar a tela pelo PC, no navegador (Tarefa 3.10 da F4; ADR 0057).
//
// Só na casca larga: no celular a ponte recusa os comandos com a frase
// (`SO_NA_CASCA_LARGA`). Quem captura é o `getDisplayMedia` (o navegador
// mostra o seletor dele, e ali a pessoa escolhe a tela ou a janela), quem
// codifica é o `VideoEncoder`, e o que vai no fio — o tipo do fluxo, a
// abertura, o cabeçalho de cada quadro, as medidas e a cadência pelos degraus
// do desktop — sai do `.wasm` (`seele_web::tela`). Daqui saem só bytes.
//
// # O que o desktop faz, e esta página faz igual
//
// - o pedido fica guardado e aparece no retrato (`minha_transmissao.pedido`);
// - o fluxo abre quando o servidor diz `ScreenShareStarted` para esta pessoa;
// - um quadro-chave sai no começo e a cada `KeyFrameRequested`;
// - o som do que se mostra vai no mesmo fluxo, em quadros de som (R17);
// - quem compartilha vê a própria tela pelos mesmos eventos da casca
//   (`ScreenOpened`, `ScreenFrame`, `ScreenClosed`), como o espelho do desktop;
// - parar é idempotente, e o servidor fica sabendo.
//
// # O que fica dito, e não escondido
//
// O H.264 é o Baseline 4.0 em Annex-B, o que o Chromium e o Safari codificam
// e o OpenH264 do desktop decodifica; a string dele vem do `.wasm`
// (`seele_web::tela::CODEC_DO_NAVEGADOR`), porque quem decide o perfil é quem
// codifica, e a casca não escreve perfil à mão. O `isConfigSupported` do
// Safari diz que codifica e não codifica: o controle só aparece depois de um
// quadro de verdade sair do codificador, num prazo (`sondarATela`). O som da
// tela sai só quando a captura entrega 48 kHz (o Opus do produto); em outra
// taxa, a imagem segue e o console diz por quê.
//
// # A cadência e a banda são as que o `.wasm` paga, e descem com a fila
//
// A cadência que vai ao `VideoEncoder` não é a pedida: é a maior que o teto
// paga com os bits por quadro do degrau (`seele_web::tela::codificacao`, a
// régua do desktop em `seele_proto::degraus`), e o teto sem escolha sobe com o
// degrau (720p: 2,79 Mbps, em vez dos 1,2 Mbps fixos de antes, que davam
// 60 quadros borrados). O vídeo vai por um canal confiável (ADR 0066), e banda
// de menos ali é atraso que cresce, e não perda: a página mede a idade da
// escrita mais velha na fila do fluxo e o `.wasm` decide (`tela_recuo`) se a
// tela desce um degrau da escada (primeiro a cadência, depois a banda, nunca
// abaixo de 1,2 Mbps a 8 quadros) ou volta a subir. A câmera não recua.

/** O prazo para a sonda tirar um quadro do codificador. */
const PRAZO_DA_SONDA_MS = 3_000;

/** Quantos quadros podem esperar a escrita antes de a página parar de codificar. */
const FILA_DA_TELA = 8;

/** O quadro de som da tela: 20 ms, o do produto. */
const QUADRO_DO_SOM_DA_TELA_US = 20_000;

/**
 * De quanto em quanto tempo a imagem mede a fila e pergunta ao recuo: a cada
 * quadro que chega, no máximo isto, e por um relógio próprio quando não chega
 * quadro nenhum (a tela parada, ou a escrita presa).
 */
const VOLTA_DO_RECUO_MS = 200;

/** Quantas respostas ruins seguidas do recuo antes de desligá-lo. */
const FALHAS_DO_RECUO = 3;

/**
 * Quanto o pedido de compartilhar espera o servidor dar nome à transmissão: o
 * mesmo prazo do desktop (`PRAZO_DO_PEDIDO_DE_TELA`, em `enlace.rs`), pelo mesmo
 * motivo. Um servidor de antes da 2.0.7 ignora calado o pedido de quem tem outra
 * conexão mais nova da mesma conta.
 */
const PRAZO_DO_PEDIDO_DE_TELA_MS = 5_000;

/** O relógio da página, em milissegundos. */
function agoraMs() {
  return typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
}

/**
 * **Um passo do recuo da tela** (`seele_web::tela::passo_do_recuo`, pelo
 * `tela_recuo` do `.wasm`): `{ degraus, estado, agora_ms, fila_ms }` →
 * `{ estado, quadros, banda_bps, mudou }`. A decisão é do `.wasm`; daqui sai só
 * a medida. `null` quando o `.wasm` não tem o export (um `.wasm` antigo em
 * cache: a tela fica como abriu, como era antes do recuo) ou recusou o pedido.
 */
function decidirORecuo(wasm, pedido) {
  if (typeof wasm?.tela_recuo !== "function" || typeof wasm.alocar !== "function") return null;
  const bytes = new TextEncoder().encode(JSON.stringify(pedido));
  const ptr = wasm.alocar(bytes.length);
  let codigo;
  try {
    new Uint8Array(wasm.memory.buffer).set(bytes, ptr);
    codigo = wasm.tela_recuo(ptr, bytes.length);
  } finally {
    wasm.liberar(ptr, bytes.length);
  }
  if (codigo !== 0) return null;
  const saida = new Uint8Array(wasm.memory.buffer, wasm.saida_ptr(), wasm.saida_len()).slice();
  return JSON.parse(new TextDecoder().decode(saida));
}

let sondaDaTela = null;
let sondaDoCodificador = null;

/** O leitor nativo de quadros, ou o leitor de vídeo do WebKit. */
function temLeituraDeVideoDaTela() {
  return typeof MediaStreamTrackProcessor === "function" ||
    (typeof HTMLVideoElement === "function" && typeof HTMLVideoElement.prototype.requestVideoFrameCallback === "function");
}
function temCapturaParaCodificar() {
  return Boolean(navigator.mediaDevices?.getDisplayMedia) && typeof VideoEncoder === "function" &&
    typeof VideoFrame === "function" && temLeituraDeVideoDaTela();
}
/** Sem TrackProcessor de áudio, só vídeo; a voz tem seu próprio transporte. */
function temSomDaTelaParaCodificar() {
  return typeof MediaStreamTrackProcessor === "function" && typeof AudioEncoder === "function";
}

/** Um quadro apresentado por vez, sem fila adicional nem outro codificador. */
function leitorDeVideoSemProcessador(trilha) {
  if (typeof HTMLVideoElement.prototype.requestVideoFrameCallback !== "function") throw new Error("Este navegador não lê os quadros da captura de tela.");
  const video = document.createElement("video");
  video.muted = true; video.playsInline = true; video.setAttribute("aria-hidden", "true");
  video.dataset.capturaDaTela = "sim";
  Object.assign(video.style, { position: "fixed", width: "1px", height: "1px", opacity: "0.001", pointerEvents: "none", left: "0", top: "0" });
  video.srcObject = new MediaStream([trilha]); document.body.append(video);
  let fechado = false, callback = null, timer = null, pendente = null, avisarFim, ultimoTempo = -1, ultimoQuadro = null;
  const fim = new Promise(resolve => { avisarFim = resolve; });
  const pronto = video.play(); pronto.catch(() => {});
  function cancelar() {
    if (fechado) return Promise.resolve();
    fechado = true;
    if (callback !== null) video.cancelVideoFrameCallback?.(callback);
    clearTimeout(timer); timer = null;
    callback = null; video.pause(); video.srcObject = null; video.remove();
    pendente?.resolve({ done: true }); pendente = null; avisarFim(false);
    return Promise.resolve();
  }
  return {
    cancel: cancelar,
    async read() {
      if (fechado || !await Promise.race([pronto.then(() => true), fim])) return { done: true };
      if (fechado) return { done: true };
      return new Promise((resolve, reject) => {
        const leitura = { resolve, reject }; pendente = leitura;
        function entregar() {
          if (fechado || pendente !== leitura || video.readyState < 2) return false;
          const tempo = Math.round(video.currentTime * 1000000);
          if (tempo <= ultimoTempo) return false;
          const numero = video.getVideoPlaybackQuality?.().totalVideoFrames;
          if (numero > 0 && numero === ultimoQuadro) return false;
          if (callback !== null) video.cancelVideoFrameCallback?.(callback);
          callback = null; clearTimeout(timer); timer = null;
          pendente = null;
          try {
            const value = new VideoFrame(video, { timestamp: tempo });
            ultimoTempo = tempo; ultimoQuadro = numero; resolve({ done: false, value });
          }
          catch (erro) { void cancelar(); reject(erro); }
          return true;
        }
        function apresentado() {
          callback = null;
          if (!entregar() && !fechado && pendente === leitura) callback = video.requestVideoFrameCallback(apresentado);
        }
        // WKWebView pode deixar de apresentar o vídeo auxiliar quando outra
        // janela o cobre. Ler sua mídia não pode depender só do compositor.
        // Um único prazo por read usa o quadro atual apenas se o tempo da
        // mídia avançou; não cria fila nem substitui a captura já autorizada.
        function verificar() {
          timer = null;
          if (!entregar() && !fechado && pendente === leitura) timer = setTimeout(verificar, 100);
        }
        callback = video.requestVideoFrameCallback(apresentado);
        timer = setTimeout(verificar, 100);
      });
    },
  };
}

/**
 * **Se esta página compartilha a tela**: o `getDisplayMedia`, o
 * `VideoEncoder`, e um quadro de verdade saindo do codificador dentro do
 * prazo, no `codec` do `.wasm`. Feita uma vez por carga.
 */
function sondarATela(codec) {
  if (!sondaDaTela) {
    // A sonda usa a mesma condição do transmissor, incluindo o leitor de
    // vídeo do WebKit quando ele não oferece TrackProcessor.
    sondaDaTela = temCapturaParaCodificar() ? sondarOCodificadorDeVideo(codec) : Promise.resolve(false);
  }
  return sondaDaTela;
}

/**
 * **Se o `VideoEncoder` desta janela codifica de verdade** no `codec` pedido:
 * um quadro saindo dele dentro do prazo. É a metade da sonda que não depende
 * de onde a imagem vem — a tela a usa (`sondarATela`), e a câmera também, que
 * não tem `getDisplayMedia` a conferir. Feita uma vez por carga.
 */
function sondarOCodificadorDeVideo(codec) {
  if (!sondaDoCodificador) {
    sondaDoCodificador = (async () => {
      if (typeof VideoEncoder !== "function" || typeof VideoFrame !== "function") return false;
      let codificador, timer;
      const saiu = new Promise((resolver) => {
        try {
          codificador = new VideoEncoder({ output: () => resolver(true), error: () => resolver(false) });
          codificador.configure({ codec, width: 64, height: 64, bitrate: 100_000, framerate: 8, avc: { format: "annexb" } });
          const tela = new OffscreenCanvas(64, 64);
          tela.getContext("2d").fillRect(0, 0, 64, 64);
          const quadro = new VideoFrame(tela, { timestamp: 0 });
          codificador.encode(quadro, { keyFrame: true });
          quadro.close();
          codificador.flush().catch(() => resolver(false));
        } catch {
          resolver(false);
        }
      });
      const prazo = new Promise((resolver) => { timer = setTimeout(() => resolver(false), PRAZO_DA_SONDA_MS); });
      try { return await Promise.race([saiu, prazo]); }
      finally {
        clearTimeout(timer);
        if (codificador && codificador.state !== "closed") codificador.close();
      }
    })();
  }
  return sondaDoCodificador;
}

/**
 * A frase de uma transmissão desta página que parou sozinha, pelo passo em que
 * parou: a da tela manda compartilhar de novo, e a da câmera manda ligá-la de
 * novo (`FRASES_DA_CAMERA.parou`, em `frases.js`).
 */
function fraseDaTransmissaoQueParou(estaVez, passo) {
  // O servidor que não respondeu ao pedido: a mesma frase do desktop.
  if (passo === "pedir") return fraseDaQuedaDaTransmissao(estaVez?.camera ? "camera" : "monitor", "SemResposta");
  if (estaVez?.camera) return FRASES_DA_CAMERA.parou[passo];
  return {
    abrir: "Não deu para começar a compartilhar. Compartilhe a tela de novo.",
    ler: "Não deu para continuar compartilhando. Compartilhe a tela de novo.",
    codificar: "A imagem compartilhada parou. Compartilhe a tela de novo.",
    escrever: "A conexão do compartilhamento parou. Compartilhe a tela de novo.",
    continuar: "Não deu para continuar compartilhando. Compartilhe a tela de novo.",
    terminar: "O compartilhamento terminou. Compartilhe a tela de novo.",
  }[passo];
}

/** Os bytes de um pedaço codificado. */
function bytesDoPedaco(pedaco) {
  const bytes = new Uint8Array(pedaco.byteLength);
  pedaco.copyTo(bytes);
  return bytes;
}

/** Base64 de uns bytes, para o espelho da própria tela (o `data` do `ScreenFrame`). */
function base64DosBytes(bytes) {
  let binario = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binario += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binario);
}

/**
 * A transmissão desta página. `sessao` é a da ponte (`atender`, `abrirUmFluxo`),
 * `wasm` as exportações da página (o `tela_quadro`), `eu()` a pessoa desta
 * sessão, e `emitir(evento)` o canal da casca.
 */
function criarATransmissaoDoNavegador({ sessao, wasm, eu, emitir, nuvem = () => null, cego = () => null }) {
  const memoria = () => new Uint8Array(wasm.memory.buffer);
  const cabecalhoDoQuadro = (tipo, tamanho) =>
    wasm.tela_quadro(tipo, tamanho) === 0 ? memoria().slice(wasm.saida_ptr(), wasm.saida_ptr() + wasm.saida_len()) : null;

  /** O que está no ar: a mídia, os limites, e o fluxo depois do `ScreenShareStarted`. */
  let viva = null;

  function pedir(comando, args) {
    const feito = sessao.atender(comando, args);
    if (!feito || "erro" in feito) throw feito?.erro ?? "NotConnected";
    return feito.resposta;
  }

  /**
   * Começa: a mídia que o seletor deu, e o pedido ao servidor.
   *
   * `camera` diz que a mídia é a câmera (o `getUserMedia`), e não a tela: o
   * pedido é o `compartilhar_camera`, a abertura declara a fonte dela, a
   * trilha é tratada como movimento, e o espelho dos quadros não sai — quem
   * liga a câmera se vê pela própria mídia, sem decodificar o que codificou.
   */
  function comecar(midia, limites, { camera = false } = {}) {
    if (viva) fechar({ avisar: false });
    viva = { midia, limites, tela: null, fluxo: null, camera, pelaNuvem: null };
    const estaVez = viva;
    for (const trilha of midia.getVideoTracks()) {
      // Só o vídeo encerra a transmissão; áudio pode acabar separadamente.
      trilha.addEventListener("ended", () => { if (viva === estaVez) parar(); });
    }
    try {
      if (!midia.getVideoTracks().some(trilha => trilha.readyState === "live")) throw "ScreenShareUnavailable";
      pedir(camera ? "compartilhar_camera" : "compartilhar_tela", { limites });
    } catch (falha) {
      fechar();
      throw falha;
    }
    // Sem o nome da transmissão no prazo, a captura não fica acesa à toa, e
    // quem apertou sabe que nada saiu.
    estaVez.prazo = setTimeout(() => {
      if (viva !== estaVez || estaVez.tela !== null) return;
      console.warn(`tela: o servidor não respondeu ao pedido de compartilhar em ${PRAZO_DO_PEDIDO_DE_TELA_MS} ms; nada saiu desta página`);
      parar(fraseDaTransmissaoQueParou(estaVez, "pedir"));
    }, PRAZO_DO_PEDIDO_DE_TELA_MS);
  }

  /** As mensagens da sessão que mexem na transmissão desta página. */
  function aoDobrar(mensagem) {
    if (!viva || !mensagem) return;
    const comecou = mensagem.ScreenShareStarted;
    if (comecou && comecou.person === eu() && viva.tela === null) {
      viva.tela = comecou.screen;
      const estaVez = viva;
      if (abrirPelaNuvem()) return;
      abrir().catch((falha) => {
        console.warn("tela: o fluxo da transmissão não abriu:", falha);
        if (viva === estaVez) parar(fraseDaTransmissaoQueParou(estaVez, "abrir"));
      });
    }
    const chave = mensagem.KeyFrameRequested;
    if (chave && chave.screen === viva.tela && viva.fluxo) viva.fluxo.chave = true;
    if (chave && chave.screen === viva.tela && viva.pelaNuvem) viva.pelaNuvem.pedirChave();
    const parou = mensagem.ScreenShareStopped;
    if (parou && parou.screen === viva.tela) return fechar({ avisar: false });
    // A recusa por permissão é a resposta deste pedido: a captura solta agora, e
    // a frase é a do próprio aviso, que a casca já diz (a câmera, em
    // `camera.js`). Ela não traz o nome do pedido; se era de outro, a parada
    // desfaz este nas duas pontas.
    if (mensagem.Alert?.reason === "PermissionDenied" && viva.tela === null) parar();
  }

  /**
   * **A transmissão pela nuvem** (N7, ADR 0075): com a nuvem desta sessão
   * ligada, a captura é publicada lá, cifrada quadro a quadro, e o fluxo até
   * quem hospeda não abre. As medidas e a banda são as do degrau de hoje
   * (`codificacao_da_tela`); a abertura vai pelo controle (`TelaPorMidia`),
   * e quem hospeda a repassa a quem assiste. O espelho da própria tela são os
   * quadros em claro que o worker devolve, como os do codificador de hoje.
   * `false` sem a nuvem: o caminho de hoje.
   */
  function abrirPelaNuvem() {
    const daNuvem = nuvem();
    if (!daNuvem?.ligada) return false;
    const estaVez = viva;
    const trilha = estaVez.midia.getVideoTracks()[0];
    const ajustes = trilha.getSettings();
    const fonte = estaVez.camera ? "camera" : ajustes.displaySurface === "window" ? "window" : "monitor";
    trilha.contentHint = estaVez.camera ? "motion" : "detail";
    let medidas;
    try {
      medidas = pedir("codificacao_da_tela", { limites: estaVez.limites, fonte, largura: ajustes.width ?? 0, altura: ajustes.height ?? 0 });
      pedir("nuvem_abertura_da_tela", { tela: estaVez.tela, fonte, largura: medidas.largura, altura: medidas.altura });
    } catch (falha) {
      console.warn("tela: a abertura pela nuvem falhou; vai por quem hospeda:", falha);
      return false;
    }
    const som = estaVez.midia.getAudioTracks()[0];
    if (som && estaVez.limites.com_som === false) som.stop();
    const tela = estaVez.tela;
    const publicada = daNuvem.publicarTela({
      midia: estaVez.midia,
      camera: estaVez.camera,
      banda: medidas.banda_bps,
      quadros: medidas.quadros,
      altura: medidas.altura,
      aoEspelho: estaVez.camera
        ? null
        : (chave, bytes) => {
            if (viva === estaVez) emitir({ ScreenFrame: { screen: tela, key: chave, data: base64DosBytes(bytes) } });
          },
    });
    if (!publicada) return false;
    estaVez.pelaNuvem = publicada;
    emitir({ ScreenOpened: { screen: tela, width: medidas.largura, height: medidas.altura, source: fonte } });
    return true;
  }

  /**
   * A nuvem saiu (`NuvemDesligada`) com a transmissão no ar: ela volta ao
   * fluxo até quem hospeda, como era antes da nuvem.
   */
  function aNuvemSaiu() {
    const estaVez = viva;
    if (!estaVez?.pelaNuvem) return;
    estaVez.pelaNuvem = null;
    if (estaVez.tela !== null) emitir({ ScreenClosed: { screen: estaVez.tela } });
    abrir().catch((falha) => {
      console.warn("tela: o fluxo não abriu na volta da nuvem:", falha);
      if (viva === estaVez) parar(fraseDaTransmissaoQueParou(estaVez, "abrir"));
    });
  }

  /** O fluxo da tela: a abertura, e os quadros da imagem e do som. */
  async function abrir() {
    const estaVez = viva;
    const trilha = estaVez.midia.getVideoTracks()[0];
    const ajustes = trilha.getSettings();
    // A fonte, pelo nome que o `.wasm` lê (`seele_web::tela::nome_da_fonte`).
    const fonte = estaVez.camera ? "camera" : ajustes.displaySurface === "window" ? "window" : "monitor";
    // Uma câmera é movimento: o navegador cede a nitidez antes do quadro.
    if (estaVez.camera && "contentHint" in trilha) trilha.contentHint = "motion";
    const pedidoDaCodificacao = { fonte, largura: ajustes.width ?? 0, altura: ajustes.height ?? 0 };
    const medidas = pedir("codificacao_da_tela", { limites: estaVez.limites, ...pedidoDaCodificacao });
    const abertura = pedir("abertura_da_tela", {
      tela: estaVez.tela,
      fonte,
      largura: medidas.largura,
      altura: medidas.altura,
    });
    // **Num servidor cego** (ADR 0076), a imagem e o som saem cifrados, cada
    // fonte com o seu remetente: sem eles, a transmissão não abre.
    const chaveiro = cego();
    if (chaveiro?.ativo()) {
      try {
        estaVez.cegas = { imagem: null, som: null };
        estaVez.cegas.imagem = await chaveiro.fonteDeMidia(estaVez.camera ? MIDIA_CEGA.Camera : MIDIA_CEGA.Tela);
        estaVez.cegas.som = await chaveiro.fonteDeMidia(MIDIA_CEGA.SomDaTela);
      } catch (falha) {
        console.warn("tela: a fonte cega não ganhou remetente:", falha);
      }
      if (viva !== estaVez) return;
      if (!estaVez.cegas.imagem || !estaVez.cegas.som) {
        parar(fraseDaTransmissaoQueParou(estaVez, "escrever"));
        return;
      }
    }
    const escritor = (await sessao.abrirUmFluxo()).getWriter();
    if (viva !== estaVez) {
      escritor.close().catch(() => {});
      return;
    }
    // `pendentes` guarda quando cada escrita entrou na fila, na ordem: a idade
    // da mais velha é o atraso que o canal confiável acumula (ADR 0066), e é
    // o que o recuo lê. `quadros` é a cadência de agora, que o recuo muda.
    // `descartou` diz que, desde a última medida, um quadro foi jogado fora
    // com a fila no teto (`FILA_DA_TELA`): o recuo o conta como fila cheia,
    // porque o descarte segura a idade abaixo do limiar dele. `base` é o que a
    // codificação deu, para `ajustar` saber se algo mudou.
    const fluxo = {
      escritor, escrita: Promise.resolve(), naFila: 0, pendentes: [], descartou: false, chave: true, medidas,
      pedidoDaCodificacao, quadros: medidas.quadros, base: baseDe(medidas), recuo: recuoDe(estaVez, medidas),
      relogioDoRecuo: null, codificadores: [], leitores: [],
    };
    estaVez.fluxo = fluxo;
    escrever(fluxo, new Uint8Array(abertura));
    emitir({ ScreenOpened: { screen: estaVez.tela, width: medidas.largura, height: medidas.altura, source: fonte } });

    // A imagem.
    fluxo.configuracaoVideo = {
      codec: medidas.codec,
      width: medidas.largura,
      height: medidas.altura,
      bitrate: medidas.banda_bps,
      framerate: medidas.quadros,
      latencyMode: "realtime",
      avc: { format: "annexb" },
    };
    fluxo.recuperacoesVideo = 0;
    criarCodificadorDaImagem(estaVez, fluxo);
    armarORecuo(fluxo);
    lerAImagem(estaVez, trilha).catch(falha => {
      console.warn("tela: falha ao ler a imagem:", falha);
      if (viva === estaVez && estaVez.fluxo === fluxo) parar(fraseDaTransmissaoQueParou(estaVez, "ler"));
    });

    // O som, no mesmo fluxo.
    const som = estaVez.midia.getAudioTracks()[0];
    if (som && estaVez.limites.com_som !== false && temSomDaTelaParaCodificar()) lerOSom(estaVez, som);
    else if (som && !temSomDaTelaParaCodificar()) som.stop();
  }

  /**
   * **O recuo da tela**, quando há: a escada que o `.wasm` mandou com a
   * codificação, e o estado da máquina. Sem recuo, `null`, e a tela fica como
   * abriu: a câmera (que não muda), a chamada pessoal e um `.wasm` antigo, que
   * não mandam escada, ou um `.wasm` sem o `tela_recuo`.
   */
  function recuoDe(estaVez, medidas) {
    const degraus = medidas?.recuo?.degraus;
    if (estaVez.camera || !Array.isArray(degraus) || degraus.length < 2 || typeof wasm?.tela_recuo !== "function") return null;
    return { degraus, estado: null, visto: -Infinity, falhas: 0, desfazer: null };
  }

  /** O que a codificação deu, na forma que `ajustar` compara. */
  function baseDe(medidas) {
    return JSON.stringify([medidas?.quadros, medidas?.banda_bps, medidas?.recuo?.degraus ?? null]);
  }

  /**
   * O relógio do recuo: a fila é medida também quando não chega quadro (a
   * tela parada não entrega quadro nenhum, e uma escrita presa não deixa o
   * laço da imagem andar). Só lê a fila; para quando o fluxo deixa de ser o
   * do ar, quando o recuo desliga, e em todo fim (`desligarORecuo`).
   */
  function armarORecuo(fluxo) {
    if (!fluxo.recuo || fluxo.relogioDoRecuo !== null || typeof setInterval !== "function") return;
    fluxo.relogioDoRecuo = setInterval(() => {
      if (viva?.fluxo !== fluxo || !fluxo.recuo) desligarORecuo(fluxo);
      else recuar(fluxo, fluxo.codificadorVideo);
    }, VOLTA_DO_RECUO_MS);
  }

  /** Desliga o recuo deste fluxo e o relógio dele; `motivo` vai ao console. */
  function desligarORecuo(fluxo, motivo = null) {
    if (fluxo.relogioDoRecuo !== null) clearInterval(fluxo.relogioDoRecuo);
    fluxo.relogioDoRecuo = null;
    if (motivo && fluxo.recuo) console.warn(`tela: o recuo desligou (${motivo}); a tela fica como está`);
    fluxo.recuo = null;
  }

  /**
   * **Mede a fila e aplica o que o recuo decidiu.** A medida é a idade da
   * escrita mais velha que ainda espera, e se houve descarte por fila cheia; a
   * decisão (descer um degrau com a fila cheia, subir com folga, a histerese, o
   * teto e o piso) é do `.wasm`. Uma troca muda a cadência na hora e
   * reconfigura o mesmo codificador com a banda e a cadência do degrau: o
   * fluxo, a abertura e as medidas ficam.
   *
   * **Sem quadro-chave forçado depois do `configure`, de propósito.** O recuo
   * desce com a fila cheia, e uma chave ali é o quadro mais caro no pior
   * momento. Um codificador que só troca a taxa continua a mesma sequência; um
   * que reinicia por dentro (há codec de hardware que reinicia) começa por uma
   * chave sozinho, porque um codificador novo não tem referência para um
   * quadro comum. Os dois casos decodificam do outro lado.
   *
   * Um `configure` que lança, ou que erra depois (`recuperarCodificadorDaImagem`
   * com uma troca ainda não confirmada por um quadro), volta à configuração de
   * antes e desliga o recuo: a tela segue no degrau em que estava.
   */
  function recuar(fluxo, codificador) {
    const recuo = fluxo.recuo;
    if (!recuo) return;
    const agora = agoraMs();
    if (agora - recuo.visto < VOLTA_DO_RECUO_MS) return;
    recuo.visto = agora;
    const fila = fluxo.pendentes.length > 0 ? Math.max(0, agora - fluxo.pendentes[0]) : 0;
    let decisao = null;
    try {
      decisao = decidirORecuo(wasm, {
        degraus: recuo.degraus, estado: recuo.estado, agora_ms: agora, fila_ms: fila, descartou: fluxo.descartou,
      });
    } catch (falha) {
      console.warn("tela: o recuo não respondeu:", falha);
    }
    const valida = decisao && Number(decisao.quadros) > 0 && Number(decisao.banda_bps) > 0;
    if (!valida) {
      // Uma resposta torta é contada; três seguidas desligam o recuo.
      recuo.falhas += 1;
      console.warn(`tela: o recuo respondeu fora do formato (${recuo.falhas} de ${FALHAS_DO_RECUO})`);
      if (recuo.falhas >= FALHAS_DO_RECUO) desligarORecuo(fluxo, "respostas fora do formato");
      return;
    }
    recuo.falhas = 0;
    fluxo.descartou = false;
    const antes = { estado: recuo.estado, quadros: fluxo.quadros, configuracao: fluxo.configuracaoVideo };
    recuo.estado = decisao.estado;
    if (!decisao.mudou) return;
    fluxo.quadros = decisao.quadros;
    fluxo.configuracaoVideo = { ...fluxo.configuracaoVideo, bitrate: decisao.banda_bps, framerate: decisao.quadros };
    if (codificador?.state !== "configured") return;
    try {
      codificador.configure(fluxo.configuracaoVideo);
      recuo.desfazer = { ...antes, desde: null };
    } catch (falha) {
      fluxo.quadros = antes.quadros;
      fluxo.configuracaoVideo = antes.configuracao;
      recuo.estado = antes.estado;
      console.warn("tela: o codificador recusou a troca do recuo:", falha);
      desligarORecuo(fluxo, "o codificador recusou a troca");
    }
  }

  function criarCodificadorDaImagem(estaVez, fluxo) {
    const codificador = new VideoEncoder({
      output: pedaco => {
        if (fluxo.codificadorVideo !== codificador) return;
        // Um quadro codificado depois da troca do recuo saiu: a troca vale.
        const desfazer = fluxo.recuo?.desfazer;
        if (desfazer && desfazer.desde !== null && pedaco.timestamp >= desfazer.desde) fluxo.recuo.desfazer = null;
        quadro(estaVez, pedaco.type === "key" ? 1 : 0, bytesDoPedaco(pedaco));
      },
      error: falha => recuperarCodificadorDaImagem(estaVez, fluxo, codificador, falha),
    });
    fluxo.codificadorVideo = codificador;
    fluxo.codificadores.push(codificador);
    fluxo.chave = true;
    codificador.configure(fluxo.configuracaoVideo);
  }

  function recuperarCodificadorDaImagem(estaVez, fluxo, codificador, falha) {
    if (viva !== estaVez || estaVez.fluxo !== fluxo || fluxo.codificadorVideo !== codificador) return;
    if (codificador.state !== "closed") codificador.close();
    fluxo.codificadores = fluxo.codificadores.filter(item => item !== codificador);
    // A troca do recuo que ainda não saiu em quadro nenhum é a suspeita: a
    // configuração de antes volta, o recuo desliga, e o codec é refeito com ela.
    const desfazer = fluxo.recuo?.desfazer;
    if (desfazer) {
      fluxo.quadros = desfazer.quadros;
      fluxo.configuracaoVideo = desfazer.configuracao;
      console.warn("tela: o codificador errou depois da troca do recuo:", falha);
      desligarORecuo(fluxo, "o codificador errou depois da troca");
      if (fluxo.recuperacoesVideo++ < 2) {
        try { criarCodificadorDaImagem(estaVez, fluxo); return; }
        catch (erro) { console.warn("tela: não foi possível recuperar o codificador:", erro); }
      }
    }
    // O navegador pode recolher recursos do codec. Reutilizar um encoder
    // fechado deixa a UI no ar, mas sem imagem. A captura e o fluxo seguem;
    // apenas o codec é substituído, com chave, por no máximo duas tentativas.
    if (["QuotaExceededError", "EncodingError"].includes(falha.name) && fluxo.recuperacoesVideo++ < 2) {
      try { criarCodificadorDaImagem(estaVez, fluxo); return; }
      catch (erro) { console.warn("tela: não foi possível recuperar o codificador:", erro); }
    }
    console.warn("tela: o codificador da imagem parou:", falha);
    parar(fraseDaTransmissaoQueParou(estaVez, "codificar"));
  }

  function escrever(fluxo, bytes) {
    fluxo.naFila += 1;
    fluxo.pendentes.push(agoraMs());
    fluxo.escrita = fluxo.escrita
      .then(() => fluxo.escritor.write(bytes))
      .catch((falha) => {
        if (!fluxo.caiu) console.warn("tela: a escrita do fluxo falhou:", falha);
        fluxo.caiu = true;
        if (viva?.fluxo === fluxo) parar(fraseDaTransmissaoQueParou(viva, "escrever"));
      })
      .finally(() => {
        fluxo.naFila -= 1;
        fluxo.pendentes.shift();
      });
  }

  /** Um quadro codificado: o cabeçalho do `.wasm` e os bytes; e o espelho, se for imagem. */
  function quadro(estaVez, tipo, bytes) {
    const fluxo = estaVez.fluxo;
    if (!fluxo || viva !== estaVez) return;
    // Num servidor cego, a carga do codec cifrada (o cabeçalho fica em
    // claro); sem a chave, o quadro não sai. O espelho é o claro.
    let carga = bytes;
    if (estaVez.cegas) {
      carga = (tipo === 2 ? estaVez.cegas.som : estaVez.cegas.imagem)?.cifrar(bytes);
      if (!carga) return;
    }
    const cabecalho = cabecalhoDoQuadro(tipo, carga.length);
    if (!cabecalho) return;
    const junto = new Uint8Array(cabecalho.length + carga.length);
    junto.set(cabecalho);
    junto.set(carga, cabecalho.length);
    escrever(fluxo, junto);
    // O espelho é da tela. Quem liga a câmera se vê pela própria mídia.
    if (tipo !== 2 && !estaVez.camera) emitir({ ScreenFrame: { screen: estaVez.tela, key: tipo === 1, data: base64DosBytes(bytes) } });
  }

  /** A imagem da captura, nas medidas do degrau e na cadência de agora (a do recuo). */
  async function lerAImagem(estaVez, trilha) {
    const fluxo = estaVez.fluxo;
    const { largura, altura } = fluxo.medidas;
    const leitor = typeof MediaStreamTrackProcessor === "function"
      ? new MediaStreamTrackProcessor({ track: trilha }).readable.getReader()
      : leitorDeVideoSemProcessador(trilha);
    fluxo.leitores.push(leitor);
    const tela = new OffscreenCanvas(largura, altura);
    const contexto = tela.getContext("2d");
    let ultimo = -Infinity;
    for (;;) {
      let lido;
      try {
        lido = await leitor.read();
      } catch (erro) {
        console.warn("tela: a leitura da captura parou:", erro);
        if (viva === estaVez && estaVez.fluxo === fluxo) parar(fraseDaTransmissaoQueParou(estaVez, "continuar"));
        break;
      }
      if (lido.done || viva !== estaVez || estaVez.fluxo !== fluxo) {
        lido.value?.close();
        if (lido.done && viva === estaVez && estaVez.fluxo === fluxo) parar(fraseDaTransmissaoQueParou(estaVez, "terminar"));
        break;
      }
      const original = lido.value;
      const codificador = fluxo.codificadorVideo;
      const agora = original.timestamp;
      recuar(fluxo, codificador);
      const intervaloUs = 1_000_000 / fluxo.quadros;
      // A cadência de agora, e a fila de escrita: um quadro que não cabe agora
      // é descartado, e o próximo sai como chave.
      if (agora - ultimo < intervaloUs || fluxo.naFila > FILA_DA_TELA || codificador.encodeQueueSize > 2) {
        if (fluxo.naFila > FILA_DA_TELA) {
          fluxo.chave = true;
          fluxo.descartou = true;
        }
        original.close();
        continue;
      }
      ultimo = agora;
      // A janela pode mudar de tamanho depois do ScreenOpened. O quadro
      // efetivo manda na proporção; esticá-lo até as medidas iniciais achata
      // monitores verticais e janelas redimensionadas durante a transmissão.
      const fator = Math.min(largura / original.displayWidth, altura / original.displayHeight);
      const w = original.displayWidth * fator, h = original.displayHeight * fator;
      contexto.fillStyle = "black";
      contexto.fillRect(0, 0, largura, altura);
      contexto.drawImage(original, (largura - w) / 2, (altura - h) / 2, w, h);
      original.close();
      const quadroNovo = new VideoFrame(tela, { timestamp: agora });
      try {
        codificador.encode(quadroNovo, { keyFrame: fluxo.chave });
        // O primeiro quadro depois da troca do recuo: quando ele sair, a
        // troca vale (`criarCodificadorDaImagem`).
        if (fluxo.recuo?.desfazer && fluxo.recuo.desfazer.desde === null) fluxo.recuo.desfazer.desde = agora;
        fluxo.chave = false;
      } catch (falha) {
        recuperarCodificadorDaImagem(estaVez, fluxo, codificador, falha);
      } finally {
        quadroNovo.close();
      }
    }
  }

  /** O som da captura, em Opus de 20 ms, quando ela entrega 48 kHz. */
  function lerOSom(estaVez, som) {
    const fluxo = estaVez.fluxo;
    const taxa = som.getSettings().sampleRate;
    if (taxa && taxa !== 48_000) {
      console.warn(`tela: a captura entrega o som a ${taxa} Hz, e o som da tela sai só a 48 kHz: a imagem segue sem som`);
      return;
    }
    let codificador = null;
    const leitor = new MediaStreamTrackProcessor({ track: som }).readable.getReader();
    fluxo.leitores.push(leitor);
    (async () => {
      for (;;) {
        let lido;
        try {
          lido = await leitor.read();
        } catch {
          break;
        }
        if (lido.done || viva !== estaVez || estaVez.fluxo !== fluxo) {
          lido.value?.close();
          break;
        }
        const dados = lido.value;
        if (!codificador) {
          codificador = new AudioEncoder({
            output: (pedaco) => quadro(estaVez, 2, bytesDoPedaco(pedaco)),
            error: (falha) => console.warn("tela: o codificador do som falhou:", falha),
          });
          codificador.configure({
            codec: "opus",
            sampleRate: dados.sampleRate,
            numberOfChannels: dados.numberOfChannels,
            bitrate: 64_000,
            opus: { frameDuration: QUADRO_DO_SOM_DA_TELA_US },
          });
          fluxo.codificadores.push(codificador);
        }
        try {
          codificador.encode(dados);
        } catch (falha) {
          console.warn("tela: um pedaço de som não entrou no codificador:", falha);
        } finally {
          dados.close();
        }
      }
    })();
  }

  /** Fecha o fluxo e os codificadores; `avisar` diz à casca que a tela fechou. */
  function fechar({ avisar = true, erro = null } = {}) {
    const estaVez = viva;
    viva = null;
    if (!estaVez) return;
    clearTimeout(estaVez.prazo);
    estaVez.cegas?.imagem?.soltar();
    estaVez.cegas?.som?.soltar();
    estaVez.pelaNuvem?.parar();
    const fluxo = estaVez.fluxo;
    if (fluxo) {
      desligarORecuo(fluxo);
      for (const leitor of fluxo.leitores) leitor.cancel().catch(() => {});
      for (const codificador of fluxo.codificadores) {
        if (codificador.state !== "closed") codificador.close();
      }
      fluxo.escrita.finally(() => fluxo.escritor.close().catch(() => {}));
    }
    for (const trilha of estaVez.midia.getTracks()) trilha.stop();
    // Com o erro vai o que a transmissão mostrava: a queda da tela é dita ao
    // lado do COMPARTILHAR (`camada-compartilhar.js`), e a da câmera, no
    // controle dela (`camera.js`).
    // A que nem ganhou nome vai com zero, e só para dizer o erro.
    if (estaVez.tela !== null ? avisar || fluxo || estaVez.pelaNuvem : erro) {
      emitir({ ScreenClosed: { screen: estaVez.tela ?? 0, ...(erro ? { erro, camera: estaVez.camera } : {}) } });
    }
  }

  /** Para: o fluxo fecha, a captura solta, e o servidor fica sabendo. Idempotente. */
  function parar(erro = null) {
    fechar({ erro });
    try {
      pedir("parar_de_compartilhar", {});
    } catch {
      // Sem sessão: não há a quem avisar.
    }
  }

  /**
   * Os limites novos: guardados (o retrato os mostra), e, no ar, a banda muda
   * na hora e a medida ou a cadência recomeçam o fluxo com a abertura nova,
   * como no desktop.
   */
  function ajustar(limites) {
    pedir("ajustar_limites_da_tela", { limites });
    if (!viva) return;
    const antes = viva.limites;
    viva.limites = limites;
    // Pela nuvem, os limites novos valem na próxima abertura: o navegador
    // já ritma a banda da faixa pelo que a rede aguenta.
    if (viva.pelaNuvem) return;
    const fluxo = viva.fluxo;
    if (!fluxo) return;
    const mudouAMedida = antes.altura_maxima !== limites.altura_maxima || antes.quadros_maximos !== limites.quadros_maximos;
    if (mudouAMedida) {
      const estaVez = viva;
      desligarORecuo(fluxo);
      for (const leitor of fluxo.leitores) leitor.cancel().catch(() => {});
      for (const codificador of fluxo.codificadores) if (codificador.state !== "closed") codificador.close();
      fluxo.escrita.finally(() => fluxo.escritor.close().catch(() => {}));
      estaVez.fluxo = null;
      abrir().catch((falha) => {
        console.warn("tela: o fluxo não reabriu com os limites novos:", falha);
        if (viva === estaVez) parar("Não deu para mudar a qualidade. Compartilhe a tela de novo.");
      });
      return;
    }
    const imagem = fluxo.codificadores.find((codificador) => codificador instanceof VideoEncoder);
    // A tela que abriu com o orçamento do `.wasm` (a que traz a escada do
    // recuo) refaz a conta com os limites novos (a banda, a prioridade): a
    // cadência é a que a banda paga. **Só uma conta diferente mexe**: os mesmos
    // números reenviados não reconfiguram, não pedem chave e não devolvem a
    // tela ao topo da escada, que numa rede ruim jogaria fora a memória do
    // recuo. Uma conta nova reconfigura, com chave (é a pessoa que mudou), e o
    // recuo recomeça na escada nova. As medidas não mudam, e o fluxo fica.
    if (imagem && imagem.state === "configured" && fluxo.medidas?.recuo) {
      const medidas = pedir("codificacao_da_tela", { limites, ...fluxo.pedidoDaCodificacao });
      const base = baseDe(medidas);
      if (base === fluxo.base || !(Number(medidas?.quadros) > 0 && Number(medidas?.banda_bps) > 0)) return;
      fluxo.base = base;
      fluxo.quadros = medidas.quadros;
      desligarORecuo(fluxo);
      fluxo.recuo = recuoDe(viva, medidas);
      fluxo.configuracaoVideo = { ...fluxo.configuracaoVideo, bitrate: medidas.banda_bps, framerate: medidas.quadros };
      imagem.configure(fluxo.configuracaoVideo);
      fluxo.chave = true;
      armarORecuo(fluxo);
      return;
    }
    if (imagem && imagem.state === "configured" && limites.banda_bps) {
      fluxo.configuracaoVideo = { ...fluxo.configuracaoVideo, bitrate: limites.banda_bps };
      imagem.configure(fluxo.configuracaoVideo);
      fluxo.chave = true;
    }
  }

  return {
    comecar,
    aoDobrar,
    parar,
    ajustar,
    fechar,
    aNuvemSaiu,
    get noAr() {
      return viva !== null;
    },
    /** Se o que está no ar é a câmera. */
    get camera() {
      return viva !== null && viva.camera;
    },
    /** A mídia do que está no ar, para quem a mostra a quem transmite. */
    get midia() {
      return viva?.midia ?? null;
    },
  };
}
