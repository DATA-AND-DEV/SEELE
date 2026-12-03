// A voz e a tela pela nuvem, na página (N7 do plano «a voz e a tela pela
// nuvem»; ADR 0075). Num servidor cujo anfitrião configurou o SFU da
// Cloudflare, a página abre uma **segunda conexão**, com a Cloudflare, e por
// ela saem e chegam a voz, a tela, a câmera e o som da tela, cada quadro
// cifrado com a chave do grupo. Sem `RTCRtpScriptTransform`, a página não diz
// que pode (`nuvem_possivel`) e segue pelo caminho de hoje, sem erro.
//
// # Quem faz o quê
//
// - **Quem hospeda** fala com a API da Cloudflare em nome desta página: a
//   negociação (as descrições de sessão) vai e volta pelo canal de controle,
//   pelos comandos `nuvem_*` do `.wasm` da sessão (`seele_web::comandos`).
// - **O worker da transformação** (`nuvem-cifra-worker.js`) cifra o que sai e
//   decifra o que chega, pelo `.wasm` da cifra (`seele-web-cifra`).
// - **Daqui** sai só o encanamento: o `RTCPeerConnection`, as faixas e para
//   onde vai cada quadro decifrado. A voz vai à recepção e à mistura de hoje
//   (`voz-web.js`: o buffer de jitter, os volumes, quem fala); a tela, ao
//   palco de hoje (`palco-imagem.js`, pelos mesmos `ScreenOpened`,
//   `ScreenFrame` e `ScreenClosed` do fluxo de quem hospeda); o pedido de
//   quadro-chave, pelo controle, como hoje (a Cloudflare filtra o PLI: a
//   prova, rodada 2).
//
// # A ordem (contrato com a N5)
//
// 1. Depois da entrada, `NuvemPossivel`. Se a nuvem vale, chegam a
//    `ChaveDoGrupo` e o `NuvemLigada`.
// 2. A abertura: uma oferta só com o canal de dados `seele-nuvem` (nunca
//    usado), para o ICE e o DTLS ligarem antes das faixas; `NuvemAberta`.
// 3. A voz: ao entrar numa sala de voz com microfone, uma faixa de áudio
//    (um silêncio, em que o worker põe o Opus do portão) em `NuvemPublicar`,
//    depois da vez (abaixo).
// 4. A tela: o `ScreenShareStarted` de hoje, e a tela publicada em
//    `NuvemPublicar` (também depois da vez) no lugar do fluxo até quem
//    hospeda; a abertura vai em `TelaPorMidia`.
// 5. Assistir é sempre pedido (`WatchScreen`): o servidor assina e manda
//    `NuvemAssinar`; a abertura da tela chega em `TelaPorMidia`.
// 6. `NuvemFechou` fecha faixas; `NuvemDesligada` fecha a conexão, e a voz e a
//    tela voltam ao caminho de hoje.
//
// Uma negociação de cada vez: as descrições de sessão entram numa fila, e a
// oferta desta página espera a resposta antes de a seguinte começar.
//
// **A vez de oferecer** (N11, ADR 0075): a página nunca oferece por conta
// própria. Com faixa nova, ela pede a vez (`nuvem_quero_publicar`, sem SDP)
// e só cria a oferta com o `NuvemSuaVez`; quem hospeda não lhe manda
// `NuvemAssinar` enquanto a vez está com ela. Assim a oferta dela e a do
// servidor nunca cruzam, e ninguém desfaz nada: na Cloudflare, o rollback de
// uma oferta deixava o `mid` dela ativo no navegador, e a oferta seguinte da
// Cloudflare o reusava com outro mapa de extensões (o `setRemoteDescription`
// recusava). O pedido de vez fica **fora** da fila: um `NuvemAssinar` que
// chega antes da vez é respondido na hora (é por ele que a vez espera).

/** O worker da cifra, ao lado da página. */
const ARQUIVO_DO_WORKER_DA_NUVEM = "nuvem-cifra-worker.js";

/**
 * **O `.wasm` da cifra** (o crate `seele-web-cifra`): o AES-GCM do grupo, só
 * para o worker. O `seele_web.wasm` da página não o leva (o teto dele); este
 * se baixa uma vez, quando a nuvem liga pela primeira vez.
 */
const ARQUIVO_DO_WASM_DA_CIFRA = "seele_web_cifra.wasm";

let bytesDoWasmDaCifra = null;

/** Os bytes do `.wasm` da cifra, baixados uma vez (uma falha tenta de novo na próxima). */
function carregarOWasmDaCifra() {
  if (!bytesDoWasmDaCifra) {
    bytesDoWasmDaCifra = fetch(ARQUIVO_DO_WASM_DA_CIFRA).then((resposta) => {
      if (!resposta.ok) throw new Error(`${ARQUIVO_DO_WASM_DA_CIFRA}: ${resposta.status}`);
      return resposta.arrayBuffer();
    });
    bytesDoWasmDaCifra.catch(() => {
      bytesDoWasmDaCifra = null;
    });
  }
  return bytesDoWasmDaCifra;
}

/** O canal de dados da oferta de abertura: só para o ICE e o DTLS ligarem. */
const ROTULO_DO_CANAL_DA_NUVEM = "seele-nuvem";

/** De quanto em quanto tempo a página diz quanto recebeu da nuvem (o teto). */
const INTERVALO_DO_RELATO_DA_NUVEM_MS = 30_000;

/** Quanto se espera a resposta de quem hospeda a uma oferta desta página. */
const PRAZO_DA_RESPOSTA_DA_NUVEM_MS = 20_000;

/** Quanto se espera o ICE juntar os candidatos (as descrições vão inteiras). */
const PRAZO_DOS_CANDIDATOS_MS = 3_000;

/**
 * **O teto da banda da tela na nuvem.** O navegador ritma a saída a cerca de
 * 2,5 × a banda pedida, e a prova (rodada 2) mediu que acima de ~13 Mbit/s a
 * chave sai numa rajada que a janela de NACK de quem recebe não cobre: com
 * 5 Mbit/s, o ritmo fica em ~12,5.
 */
const TETO_DA_TELA_NA_NUVEM_BPS = 5_000_000;

/** O menor intervalo entre dois reinícios do codificador por quadro-chave. */
const INTERVALO_DO_REINICIO_MS = 300;

/** Se este navegador sabe usar a nuvem: a transformação de quadros codificados. */
function aNuvemEPossivel() {
  return typeof RTCPeerConnection === "function" && typeof RTCRtpScriptTransform === "function" && typeof Worker === "function";
}

/** Base64 de uns bytes, para o `data` do `ScreenFrame` que o palco lê. */
function base64DaNuvem(bytes) {
  let binario = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binario += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binario);
}

/** Espera o ICE juntar os candidatos, com prazo. */
function candidatosJuntados(pc) {
  if (pc.iceGatheringState === "complete") return Promise.resolve();
  return new Promise((pronto) => {
    const ver = () => {
      if (pc.iceGatheringState === "complete") pronto();
    };
    pc.addEventListener("icegatheringstatechange", ver);
    setTimeout(pronto, PRAZO_DOS_CANDIDATOS_MS);
  });
}

/** O H.264 que a Cloudflare repassa (`packetization-mode=1`) primeiro. */
function preferirOH264(transceptor) {
  if (typeof transceptor.setCodecPreferences !== "function" || typeof RTCRtpReceiver?.getCapabilities !== "function") return;
  const codecs = RTCRtpReceiver.getCapabilities("video")?.codecs ?? [];
  // **Só o Constrained Baseline (`42e01f`)**, quando há: é o que todo
  // navegador decodifica. O Chromium lista o Baseline (`42001f`) antes, quem
  // responde pode escolhê-lo, e o WebKit recebe os pacotes dele sem montar
  // quadro nenhum (a bancada `nuvem-na-pagina.cjs`, no WebKit).
  const todos = codecs.filter((c) => /h264/i.test(c.mimeType) && /packetization-mode=1/.test(c.sdpFmtpLine || ""));
  const restrito = todos.filter((c) => /profile-level-id=42e0/i.test(c.sdpFmtpLine || ""));
  const h264 = restrito.length > 0 ? restrito : todos;
  if (h264.length === 0) return;
  const resto = codecs.filter((c) => /rtx|red|ulpfec/i.test(c.mimeType));
  try {
    transceptor.setCodecPreferences([...h264, ...resto]);
  } catch (falha) {
    console.warn("nuvem: o H.264 não ficou na frente:", falha);
  }
}

/**
 * A nuvem de uma sessão da ponte.
 *
 * - `sessao`: a da ponte (`atender`);
 * - `bytesDoWasm()`: a promessa dos bytes do `.wasm` da cifra (o
 *   `seele_web_cifra.wasm`, por padrão);
 * - `voz()`: a voz da página, quando é desta sessão e está na sala; `null`
 *   nas outras (a voz é da sessão em foco);
 * - `transmissao()`: a transmissão desta sessão (`compartilhar-web.js`);
 * - `emitir(evento)`: o canal da casca (o palco ouve os eventos da tela).
 */
function criarANuvemDaPagina({ sessao, bytesDoWasm = carregarOWasmDaCifra, voz, transmissao = () => null, emitir }) {
  let chave = null;
  let con = null;
  let vozComASaida = null;
  const contas = { aberturas: 0, desligadas: 0, quedas: 0, reinicios: 0, colisoes: 0, vezes: 0, falhas: [], worker: null };

  function pedir(comando, args = {}) {
    const feito = sessao.atender(comando, args);
    if (!feito || "erro" in feito) throw feito?.erro ?? "NotConnected";
    return feito.resposta;
  }

  /**
   * **Um palco por tela** (N14): cada evento de tela da nuvem passa pela
   * leitura vigente da sessão (`telaDaNuvem`, o filtro dos fluxos de quem
   * hospeda). O que é de um caminho substituído — a nuvem depois de a tela
   * voltar ao fluxo — não chega ao palco.
   */
  function emitirATela(evento) {
    if (sessao.telaDaNuvem?.(evento) === false) return;
    emitir(evento);
  }

  function falhou(onde, falha) {
    const registro = `${onde}: ${falha?.message ?? falha}`;
    contas.falhas.push(registro);
    if (contas.falhas.length > 20) contas.falhas.shift();
    console.warn("nuvem:", registro);
  }

  // ------------------------------------------------------------- a conexão

  /** Põe uma negociação na fila: uma de cada vez. */
  function naFila(estaCon, tarefa) {
    estaCon.fila = estaCon.fila.then(() => (con === estaCon ? tarefa() : null)).catch((falha) => falhou("negociação", falha));
    return estaCon.fila;
  }

  /**
   * Manda a oferta de agora por `comando` e espera a resposta (o
   * `NuvemAberta` ou o `NuvemPublicada`), com prazo. Sem resposta, desfaz a
   * oferta para a fila seguir.
   *
   * A oferta está **em curso desde antes do `createOffer`** (`esperando`): um
   * `NuvemAssinar` que chega enquanto ela se monta ou junta os candidatos
   * (`desfazer`) é a colisão tanto quanto um que chega depois de ela sair, e
   * ela nem chega a ir a quem hospeda.
   */
  async function oferecer(estaCon, comando, args = () => ({})) {
    const { pc } = estaCon;
    const oferta = { desfeita: null, acordar: null, resolver: null, rejeitar: null };
    oferta.desfazer = (falha) => {
      oferta.desfeita ??= falha;
      oferta.acordar?.();
      oferta.rejeitar?.(falha);
    };
    estaCon.esperando = oferta;
    try {
      const descricao = await pc.createOffer();
      if (oferta.desfeita) throw oferta.desfeita;
      await pc.setLocalDescription(descricao);
      if (!oferta.desfeita) {
        await Promise.race([candidatosJuntados(pc), new Promise((acordar) => (oferta.acordar = acordar))]);
      }
      if (oferta.desfeita) throw oferta.desfeita;
      if (con !== estaCon) return null;
      const resposta = new Promise((resolver, rejeitar) => {
        oferta.resolver = resolver;
        oferta.rejeitar = rejeitar;
        setTimeout(() => rejeitar(new Error(`${comando}: sem resposta de quem hospeda`)), PRAZO_DA_RESPOSTA_DA_NUVEM_MS);
      });
      // Os argumentos depois da descrição local: os `mid` só existem com ela.
      pedir(comando, { oferta: pc.localDescription.sdp, ...args() });
      const mensagem = await resposta;
      await pc.setRemoteDescription({ type: "answer", sdp: mensagem.resposta });
      return mensagem;
    } catch (falha) {
      if (pc.signalingState === "have-local-offer") await pc.setLocalDescription({ type: "rollback" }).catch(() => {});
      throw falha;
    } finally {
      if (estaCon.esperando === oferta) estaCon.esperando = null;
    }
  }

  async function abrir() {
    if (con || !aNuvemEPossivel()) return;
    const bytes = await bytesDoWasm();
    if (con) return;
    const pc = new RTCPeerConnection({ bundlePolicy: "max-bundle" });
    // **Dois workers**: um para o que sai (a voz, a tela) e um para o que
    // chega, para um quadro-chave grande que chega nunca atrasar a voz que
    // sai. A pausa de ~1 s da própria voz que o WebKit faz ao aplicar a
    // renegociação que assina uma tela não é daqui (continua sem worker
    // nenhum no caminho): quem a cobre é o limiar de uma voz só
    // (`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`, ADR 0075).
    const workers = { saida: new Worker(ARQUIVO_DO_WORKER_DA_NUVEM), entrada: new Worker(ARQUIVO_DO_WORKER_DA_NUVEM) };
    const estaCon = {
      pc,
      workers,
      fila: Promise.resolve(),
      esperando: null,
      /** As publicações que esperam a vez, em ordem. */
      querem: [],
      /** O `nuvem_quero_publicar` saiu e o `NuvemSuaVez` ainda não veio. */
      pedindoAVez: false,
      /** A vez está com esta página: a publicação dela está na fila. */
      comAVez: false,
      aberta: false,
      proximoId: 1,
      /** As faixas que esta página publica, pelo `mid`. */
      publicadas: new Map(),
      /** As que ela assina, pelo `mid`. */
      assinadas: new Map(),
      /** As faixas pelo id da transformação. */
      porId: new Map(),
      /** As aberturas das telas assinadas (`TelaPorMidia`), pela tela. */
      aberturas: new Map(),
      voz: null,
      relogio: null,
      recebidos: 0,
    };
    con = estaCon;
    contas.aberturas += 1;
    for (const [lado, worker] of Object.entries(workers)) {
      worker.onmessage = ({ data }) => doWorker(estaCon, lado, data);
      worker.onerror = (falha) => falhou(`worker (${lado})`, falha.message ?? falha);
      const copia = bytes.slice(0);
      worker.postMessage({ tipo: "wasm", bytes: copia }, [copia]);
      if (chave) worker.postMessage({ tipo: "chave", ...chave });
    }
    pc.createDataChannel(ROTULO_DO_CANAL_DA_NUVEM);
    pc.addEventListener("connectionstatechange", () => {
      if (con === estaCon && pc.connectionState === "failed") caiu(estaCon, "o ICE caiu");
    });
    await naFila(estaCon, async () => {
      await oferecer(estaCon, "nuvem_abrir");
      if (con !== estaCon) return;
      estaCon.aberta = true;
      estaCon.relogio = setInterval(() => relatar(estaCon), INTERVALO_DO_RELATO_DA_NUVEM_MS);
      // Pela nuvem, assistir é sempre pedido: a sala não empurra.
      try {
        pedir("nuvem_assistir_o_padrao");
      } catch (falha) {
        falhou("assistir", falha);
      }
      conferirAVoz();
    });
  }

  /** Quanto chegou da nuvem desde o último relato, para o teto de quem hospeda. */
  async function relatar(estaCon) {
    if (con !== estaCon) return;
    let total = 0;
    try {
      for (const estatistica of (await estaCon.pc.getStats()).values()) {
        if (estatistica.type === "transport" && Number.isFinite(estatistica.bytesReceived)) total += estatistica.bytesReceived;
      }
    } catch {
      return;
    }
    const bytes = Math.max(0, total - estaCon.recebidos);
    estaCon.recebidos = total;
    try {
      pedir("nuvem_recebido", { bytes });
    } catch (falha) {
      falhou("relato", falha);
    }
  }

  /**
   * Fecha a conexão com a nuvem. `voltar` diz que a nuvem saiu e a sessão
   * continua: a tela que se assistia é pedida de novo pelo caminho de hoje, e
   * a que se transmite volta ao fluxo até quem hospeda.
   */
  function fechar({ voltar = false } = {}) {
    const estaCon = con;
    con = null;
    if (!estaCon) return;
    contas.desligadas += 1;
    clearInterval(estaCon.relogio);
    estaCon.esperando?.desfazer(new Error("a nuvem fechou"));
    soltarAVoz();
    for (const faixa of estaCon.assinadas.values()) fecharATelaAssinada(faixa);
    try {
      estaCon.pc.close();
    } catch {
      // Já fechada.
    }
    for (const worker of Object.values(estaCon.workers)) worker.terminate();
    if (voltar) {
      transmissao()?.aNuvemSaiu?.();
      try {
        pedir("nuvem_reassistir");
      } catch (falha) {
        if (falha !== "NotConnected") falhou("reassistir", falha);
      }
    }
  }

  /**
   * **A página viu a nuvem cair** (decisão do coordenador): o silêncio das
   * faixas assinadas (o vigia do worker) ou o ICE. Ela diz a quem hospeda
   * (`NuvemCaiu`), que passa a assinar por ela pelo caminho de hoje, e volta
   * sozinha: a voz a quem hospeda, a tela assistida pedida de novo, a
   * transmissão pelo fluxo de hoje.
   */
  function caiu(estaCon, motivo) {
    if (con !== estaCon) return;
    contas.quedas += 1;
    console.warn(`nuvem: a nuvem caiu (${motivo}); a voz e a tela voltam por quem hospeda`);
    try {
      pedir("nuvem_caiu");
    } catch (falha) {
      if (falha !== "NotConnected") falhou("nuvem_caiu", falha);
    }
    fechar({ voltar: true });
  }

  // ---------------------------------------------------------- as faixas

  function novaTransformacao(estaCon, alvo, lado) {
    const id = estaCon.proximoId++;
    alvo.transform = new RTCRtpScriptTransform(estaCon.workers[lado], { id, lado });
    return id;
  }

  /**
   * Publica faixas (`[{ faixa, transceptor, espelho }]`, os transceptores já
   * acrescentados): pede a vez, e a oferta sai com ela (`publicarComAVez`).
   */
  function publicar(estaCon, faixas) {
    estaCon.querem.push(faixas);
    pedirAVez(estaCon);
  }

  /** O pedido de vez, um de cada vez, se há o que publicar. */
  function pedirAVez(estaCon) {
    if (con !== estaCon || estaCon.pedindoAVez || estaCon.comAVez || estaCon.querem.length === 0) return;
    estaCon.pedindoAVez = true;
    try {
      pedir("nuvem_quero_publicar");
    } catch (falha) {
      estaCon.pedindoAVez = false;
      falhou("pedir a vez", falha);
    }
  }

  /** `NuvemSuaVez`: a publicação mais antiga entra na fila, e a oferta sai. */
  function suaVez(estaCon) {
    if (!estaCon.pedindoAVez) return;
    estaCon.pedindoAVez = false;
    contas.vezes += 1;
    const faixas = estaCon.querem.shift();
    // Nada a publicar: a vez vence no servidor.
    if (!faixas) return;
    estaCon.comAVez = true;
    naFila(estaCon, async () => {
      try {
        await publicarComAVez(estaCon, faixas);
      } finally {
        estaCon.comAVez = false;
        pedirAVez(estaCon);
      }
    });
  }

  /** A oferta da publicação, com a vez, e o remetente de cada faixa ao worker. */
  async function publicarComAVez(estaCon, faixas) {
    let mensagem;
    try {
      mensagem = await oferecer(estaCon, "nuvem_publicar", () => ({
        faixas: faixas.map(({ faixa, transceptor }) => ({ mid: transceptor.mid, tipo: faixa })),
      }));
    } catch (falha) {
      // **Só defesa** (ADR 0075, «a vez»): um `NuvemAssinar` com esta oferta
      // em curso só chega se a vez venceu no servidor antes de ela sair (e
      // ele recusou o `NuvemPublicar`). A oferta já foi desfeita; a
      // publicação pede a vez de novo.
      if (falha?.colisao && con === estaCon) {
        estaCon.querem.unshift(faixas);
        return;
      }
      throw falha;
    }
    if (!mensagem || con !== estaCon) return;
    for (const publicada of faixas) {
      const remetente = mensagem.remetentes.find((r) => r.mid === publicada.transceptor.mid)?.remetente;
      if (remetente === undefined) {
        falhou("publicar", `sem remetente para a faixa ${publicada.transceptor.mid}`);
        continue;
      }
      publicada.remetente = remetente;
      estaCon.publicadas.set(publicada.transceptor.mid, publicada);
      estaCon.workers.saida.postMessage({ tipo: "publicada", id: publicada.id, remetente, faixa: publicada.faixa, espelho: publicada.espelho });
    }
  }

  function addTransceptor(estaCon, faixa, trilha, espelho = false) {
    const transceptor = estaCon.pc.addTransceiver(trilha, { direction: "sendonly" });
    if (faixa === "Tela" || faixa === "Camera") preferirOH264(transceptor);
    const id = novaTransformacao(estaCon, transceptor.sender, "saida");
    const publicada = { id, faixa, transceptor, espelho, remetente: null, fechada: false };
    estaCon.porId.set(id, publicada);
    return publicada;
  }

  // ------------------------------------------------------------- a voz

  /**
   * **A voz pela nuvem** segue a voz da página: com ela na sala (com o
   * microfone), a faixa é publicada uma vez, e o Opus do portão passa a sair
   * por ela; fora da sala, ou com a faixa fechada, volta a sair por quem
   * hospeda.
   */
  function conferirAVoz() {
    const estaCon = con;
    const v = voz();
    if (!estaCon?.aberta || !v) {
      soltarAVoz();
      return;
    }
    if (!estaCon.voz) {
      const trilha = v.faixaDaNuvem?.();
      if (!trilha) return;
      const publicada = addTransceptor(estaCon, "Voz", trilha);
      estaCon.voz = publicada;
      publicar(estaCon, [publicada]);
      return;
    }
    const publicada = estaCon.voz;
    if (publicada.remetente === null || publicada.fechada) {
      soltarAVoz();
      return;
    }
    // O áudio da voz foi desligado e religado: a faixa publicada leva o
    // silêncio novo (o velho acabou com o contexto dele).
    if (publicada.transceptor.sender.track?.readyState !== "live") {
      const trilha = v.faixaDaNuvem?.();
      if (!trilha) return;
      publicada.transceptor.sender.replaceTrack(trilha).catch((falha) => falhou("a faixa da voz", falha));
    }
    if (vozComASaida !== v) {
      soltarAVoz();
      vozComASaida = v;
      v.nuvem({
        enviarVoz(opus) {
          if (con !== estaCon || publicada.fechada) return false;
          const copia = Uint8Array.from(opus);
          estaCon.workers.saida.postMessage({ tipo: "voz", id: publicada.id, opus: copia.buffer }, [copia.buffer]);
          return true;
        },
      });
    }
  }

  function soltarAVoz() {
    vozComASaida?.nuvem(null);
    vozComASaida = null;
  }

  // ------------------------------------------------------------ a tela

  /**
   * **Publica a transmissão desta página na nuvem**, no lugar do fluxo até
   * quem hospeda. `midia` é a captura; `camera` diz que é a câmera; `banda` e
   * `quadros` são os do degrau (`codificacao_da_tela`), com a banda no teto
   * da nuvem; `altura` a medida pedida. `aoEspelho(chave, bytes)` recebe os
   * quadros em claro, para o espelho de quem transmite. Devolve
   * `{ pedirChave, parar }`, ou `null` sem a nuvem aberta.
   */
  function publicarTela({ midia, camera, banda, quadros, altura, aoEspelho }) {
    const estaCon = con;
    if (!estaCon?.aberta) return null;
    const imagem = midia.getVideoTracks()[0];
    if (!imagem) return null;
    const publicadas = [addTransceptor(estaCon, camera ? "Camera" : "Tela", imagem, !camera && typeof aoEspelho === "function")];
    const som = camera ? null : midia.getAudioTracks()[0];
    if (som) publicadas.push(addTransceptor(estaCon, "SomDaTela", som));
    const [daImagem] = publicadas;
    daImagem.aoEspelho = aoEspelho;
    const parametros = daImagem.transceptor.sender.getParameters();
    if (parametros.encodings?.[0]) {
      const codificacao = parametros.encodings[0];
      codificacao.maxBitrate = Math.min(Number(banda) > 0 ? Number(banda) : TETO_DA_TELA_NA_NUVEM_BPS, TETO_DA_TELA_NA_NUVEM_BPS);
      if (Number(quadros) > 0) codificacao.maxFramerate = Number(quadros);
      // §5: a resolução da tela fica e a cadência cede; a câmera é movimento.
      parametros.degradationPreference = camera ? "maintain-framerate" : "maintain-resolution";
      const capturada = imagem.getSettings?.().height;
      if (Number(altura) > 0 && Number(capturada) > Number(altura)) codificacao.scaleResolutionDownBy = Number(capturada) / Number(altura);
      daImagem.transceptor.sender.setParameters(parametros).catch((falha) => falhou("a banda da tela", falha));
    }
    publicar(estaCon, publicadas);
    return {
      pedirChave() {
        if (con === estaCon) estaCon.workers.saida.postMessage({ tipo: "pedir-chave", id: daImagem.id });
      },
      parar() {
        for (const publicada of publicadas) {
          publicada.fechada = true;
          if (con !== estaCon) continue;
          estaCon.workers.saida.postMessage({ tipo: "fechou", id: publicada.id });
          publicada.transceptor.sender.replaceTrack(null).catch(() => {});
        }
      },
    };
  }

  // ---------------------------------------------------- o que se assina

  async function assinar(estaCon, { oferta, faixas }) {
    const { pc } = estaCon;
    await pc.setRemoteDescription({ type: "offer", sdp: oferta });
    for (const transceptor of pc.getTransceivers()) {
      const faixa = faixas.find((f) => f.mid === transceptor.mid);
      if (!faixa || estaCon.assinadas.has(faixa.mid)) continue;
      const id = novaTransformacao(estaCon, transceptor.receiver, "entrada");
      const assinada = { id, mid: faixa.mid, pessoa: faixa.pessoa, faixa: faixa.tipo, remetente: faixa.remetente, tela: null, fonte: null, aberta: null };
      if (faixa.tipo === "Voz") assinada.fonte = fonteDaVoz(faixa.pessoa);
      if (faixa.tipo === "SomDaTela") assinada.tela = telaDaPessoa(faixa.pessoa);
      estaCon.assinadas.set(faixa.mid, assinada);
      estaCon.porId.set(id, assinada);
      estaCon.workers.entrada.postMessage({ tipo: "assinada", id, remetente: faixa.remetente, faixa: faixa.tipo });
      abrirATelaAssinada(estaCon, assinada);
    }
    await pc.setLocalDescription(await pc.createAnswer());
    await candidatosJuntados(pc);
    if (con !== estaCon) return;
    pedir("nuvem_resposta", { resposta: pc.localDescription.sdp });
  }

  function fonteDaVoz(pessoa) {
    try {
      const fonte = pedir("fonte_da_voz", { pessoa });
      return Array.isArray(fonte) ? Uint8Array.from(fonte) : null;
    } catch {
      return null;
    }
  }

  function telaDaPessoa(pessoa) {
    try {
      return pedir("nuvem_tela_da_pessoa", { pessoa });
    } catch {
      return null;
    }
  }

  /**
   * A abertura de uma tela assinada chegou (`TelaPorMidia`): o palco abre.
   * Ela vem logo depois da `NuvemAssinar`, quando a faixa ainda pode estar na
   * fila da negociação: fica guardada, pela tela, e a faixa que chega a lê
   * (`abrirATelaAssinada`). Uma abertura nova (outra geração) reabre.
   */
  function abriuATela(estaCon, abertura) {
    let lida;
    try {
      lida = pedir("nuvem_ler_abertura", { abertura });
    } catch (falha) {
      falhou("abertura", falha);
      return;
    }
    estaCon.aberturas.set(lida.tela, lida);
    for (const assinada of estaCon.assinadas.values()) abrirATelaAssinada(estaCon, assinada);
  }

  function abrirATelaAssinada(estaCon, assinada) {
    if (assinada.faixa !== "Tela" && assinada.faixa !== "Camera") return;
    const tela = telaDaPessoa(assinada.pessoa);
    const lida = tela === null ? null : estaCon.aberturas.get(tela);
    if (!lida || assinada.aberta === lida) return;
    assinada.aberta = lida;
    assinada.tela = lida.tela;
    emitirATela({ ScreenOpened: { screen: lida.tela, width: lida.largura, height: lida.altura, source: lida.fonte } });
    try {
      pedir("nuvem_tela", { tela: lida.tela, aberta: true });
    } catch (falha) {
      falhou("tela", falha);
    }
    // A chave que abre a imagem: pelo controle, que a Cloudflare não filtra.
    try {
      pedir("pedir_quadro_chave", { tela: lida.tela });
    } catch {
      // Sem sessão: nada a pedir.
    }
  }

  function fecharATelaAssinada(assinada) {
    if ((assinada.faixa !== "Tela" && assinada.faixa !== "Camera") || assinada.tela === null) return;
    const tela = assinada.tela;
    assinada.tela = null;
    assinada.aberta = null;
    emitirATela({ ScreenClosed: { screen: tela } });
    try {
      pedir("nuvem_tela", { tela, aberta: false });
    } catch {
      // Sem sessão: o retrato some com ela.
    }
  }

  function fecharMids(estaCon, mids) {
    for (const mid of mids) {
      const assinada = estaCon.assinadas.get(mid);
      if (assinada) {
        fecharATelaAssinada(assinada);
        estaCon.assinadas.delete(mid);
        estaCon.workers.entrada.postMessage({ tipo: "fechou", id: assinada.id });
      }
      const publicada = estaCon.publicadas.get(mid);
      if (publicada) {
        // Esta página foi silenciada, ou a faixa dela saiu: para de mandar.
        publicada.fechada = true;
        estaCon.workers.saida.postMessage({ tipo: "fechou", id: publicada.id });
        if (publicada === estaCon.voz) soltarAVoz();
      }
    }
  }

  /**
   * **O quadro-chave sem `generateKeyFrame`** (o Chromium 151, achado da
   * N9): desligar e religar a codificação (`encodings[0].active`) reinicia o
   * codificador, e o primeiro quadro depois é chave. Medido no Chromium 151:
   * 2–9 ms até a chave (`replaceTrack` não faz nada; mudar a escala também
   * serve, mas muda a medida). Um por vez, e no máximo um a cada
   * `INTERVALO_DO_REINICIO_MS`: o `KeyFrameRequested` vem em rajada.
   */
  function reiniciarOCodificador(publicada) {
    const agora = performance.now();
    if (publicada.reiniciando || agora - (publicada.reiniciadoEm ?? -Infinity) < INTERVALO_DO_REINICIO_MS) return;
    publicada.reiniciando = true;
    publicada.reiniciadoEm = agora;
    const sender = publicada.transceptor.sender;
    const ativa = async (ativo) => {
      const parametros = sender.getParameters();
      if (!parametros.encodings?.length) return;
      parametros.encodings[0].active = ativo;
      await sender.setParameters(parametros);
    };
    contas.reinicios += 1;
    ativa(false)
      .then(() => ativa(true))
      .catch((falha) => console.warn("nuvem: o codificador não reiniciou para o quadro-chave:", falha))
      .finally(() => {
        publicada.reiniciando = false;
      });
  }

  // ------------------------------------------------- o que o worker diz

  function doWorker(estaCon, lado, m) {
    if (con !== estaCon) return;
    if (m.tipo === "contas") {
      contas.worker = { ...contas.worker, [lado]: m.contas };
      return;
    }
    if (m.tipo === "falha") {
      falhou("worker", m.texto);
      return;
    }
    if (m.tipo === "calou") {
      caiu(estaCon, "nenhum pacote da nuvem no limiar");
      return;
    }
    const faixa = estaCon.porId.get(m.id);
    if (!faixa) return;
    if (m.tipo === "chave-pelo-sender") {
      reiniciarOCodificador(faixa);
      return;
    }
    if (m.tipo === "espelho") {
      faixa.aoEspelho?.(m.chave, new Uint8Array(m.dados));
      return;
    }
    if (m.tipo !== "quadro") return;
    const bytes = new Uint8Array(m.dados);
    if (faixa.faixa === "Voz") {
      if (faixa.fonte) voz()?.chegouDaNuvem?.(faixa.fonte, m.seq, m.carimbo, bytes);
    } else if (faixa.faixa === "SomDaTela") {
      if (faixa.tela !== null && sessao.somDaNuvem?.(faixa.tela) !== false) voz()?.somDaTela?.(faixa.tela, bytes);
    } else if (faixa.tela !== null) {
      emitirATela({ ScreenFrame: { screen: faixa.tela, key: m.chave, data: base64DaNuvem(bytes) } });
    }
  }

  // ------------------------------------------------- o que a sessão diz

  /** As mensagens da sessão que mexem na nuvem. */
  function aoDobrar(mensagem) {
    // `NuvemLigada` não tem campos: o JSON dela é o nome, uma string.
    if (mensagem === "NuvemLigada") {
      abrir().catch((falha) => falhou("abrir", falha));
      return;
    }
    // `NuvemSuaVez` também não tem campos.
    if (mensagem === "NuvemSuaVez") {
      if (con) suaVez(con);
      return;
    }
    if (!mensagem || typeof mensagem !== "object") return;
    if (mensagem.ChaveDoGrupo) {
      chave = { epoca: mensagem.ChaveDoGrupo.epoca, chave: mensagem.ChaveDoGrupo.chave };
      for (const worker of Object.values(con?.workers ?? {})) worker.postMessage({ tipo: "chave", ...chave });
    } else if (mensagem.NuvemDesligada) {
      fechar({ voltar: true });
    } else if (mensagem.NuvemAberta || mensagem.NuvemPublicada) {
      con?.esperando?.resolver?.(mensagem.NuvemAberta ?? mensagem.NuvemPublicada);
    } else if (mensagem.NuvemAssinar && con) {
      const estaCon = con;
      // Uma oferta desta página em curso (montando-se, juntando os
      // candidatos ou à espera da resposta): com a vez, não acontece — o
      // servidor não assina para quem tem a vez. Fica como defesa, se a vez
      // venceu: desfeita antes, para a oferta do servidor entrar na fila na
      // frente, e a publicação pede a vez de novo.
      if (estaCon.esperando) {
        const colisao = new Error("a oferta cruzou com a do servidor");
        colisao.colisao = true;
        contas.colisoes += 1;
        estaCon.esperando.desfazer(colisao);
      }
      naFila(estaCon, () => assinar(estaCon, mensagem.NuvemAssinar));
    } else if (mensagem.NuvemFechou && con) {
      fecharMids(con, mensagem.NuvemFechou.mids ?? []);
    } else if (mensagem.TelaPorMidia && con) {
      abriuATela(con, mensagem.TelaPorMidia.abertura);
    } else if (mensagem.ScreenShareStarted && con?.aberta) {
      try {
        pedir("nuvem_assistir_o_padrao");
      } catch {
        // Sem sessão.
      }
    }
    conferirAVoz();
  }

  return {
    /** Depois da entrada e de cada volta: diz a quem hospeda que pode. */
    iniciar() {
      fechar();
      chave = null;
      if (!aNuvemEPossivel()) return false;
      try {
        return pedir("nuvem_possivel") === true;
      } catch {
        return false;
      }
    },
    aoDobrar,
    /** A cada volta da medida: a voz segue a sala. */
    aCadaVolta: conferirAVoz,
    publicarTela,
    fechar,
    /** Se a voz e a tela desta sessão estão saindo pela nuvem. */
    get ligada() {
      return Boolean(con?.aberta);
    },
    /**
     * O que a conexão diz de cada faixa que chega e sai (o codec, os pacotes,
     * os quadros): o diagnóstico de uma tela que não abre. `null` sem a nuvem.
     */
    async diagnostico() {
      if (!con) return null;
      const relatorio = await con.pc.getStats();
      const codecs = new Map();
      for (const e of relatorio.values()) if (e.type === "codec") codecs.set(e.id, `${e.mimeType} ${e.sdpFmtpLine ?? ""}`.trim());
      const faixas = [];
      for (const e of relatorio.values()) {
        if (e.type !== "inbound-rtp" && e.type !== "outbound-rtp") continue;
        faixas.push({
          tipo: e.type,
          kind: e.kind,
          mid: e.mid,
          codec: codecs.get(e.codecId) ?? null,
          pacotes: e.packetsReceived ?? e.packetsSent ?? 0,
          quadros: e.framesReceived ?? e.framesEncoded ?? null,
          decodificados: e.framesDecoded ?? null,
        });
      }
      return { conexao: con.pc.connectionState, faixas };
    },
    contas: () => ({ ...contas, ligada: Boolean(con?.aberta), assinadas: con ? con.assinadas.size : 0, publicadas: con ? con.publicadas.size : 0 }),
  };
}
