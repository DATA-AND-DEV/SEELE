// A voz no navegador (Tarefa 3.3 da F4, lote C): o microfone, o codec, o
// transporte e o alto-falante, em volta do `.wasm` do `seele-web`.
//
// # Quem faz a conta
//
// **O `.wasm`**, e não este arquivo (ADR 0057: «o JavaScript só move bytes
// opacos»). O portão, o relógio de mídia e o cabeçalho ficam no `voz::Envio`;
// a separação por fonte, no `voz::Recepcao`, que entrega uma **alça** no lugar
// do SSRC; o buffer de jitter e o mixer, no `voz::Reproducao`, que roda no
// `AudioWorklet` (`voz-worklet.js`). Daqui saem o `getUserMedia`, o
// `AudioEncoder`, um `AudioDecoder` por alça, o grafo de áudio e o
// encanamento entre eles.
//
// # A configuração é a da rodada 5
//
// O spike (`spikes/voz-no-navegador/`, rodada 5 no iPhone) manteve voz nos
// dois sentidos com a tela bloqueada numa aba do Safari com a sessão de áudio
// declarada como ligação (`play-and-record`, antes de o `AudioContext` nascer)
// e a saída por uma tag `<audio>`. O ADR 0057 fixa essa configuração inteira,
// e ela está em `CONFIGURACAO_DA_VOZ` e em `ligar`, na ordem do spike.
//
// # O relógio é o da placa de som
//
// Nada daqui depende de temporizador: com a página oculta, o `setInterval`
// cai para um por segundo. A captura anda pelo `process()` do worklet de
// captura, e o esquecimento de quem calou anda pelo relato do worklet de
// reprodução, que é um por segundo **do relógio de áudio**.
//
// # O que para é dito
//
// A faixa do microfone muda ou encerrada, o `AudioContext` fora de `running`,
// a tag de saída pausada, um `messageerror` numa porta, um codec que falhou:
// cada um vira um evento em `aoAcontecer` e uma conta em `contas()`. «Quando a
// captura ou a reprodução para, a pessoa e a sala ficam sabendo» (ADR 0057). A
// sala fica sabendo pela sessão, que é a Tarefa 2.6; daqui sai o evento.
//
// # Captura nas duas cascas
//
// Salas de servidor no desktop usam seele-core/CPAL. Chamadas pessoais usam
// este adaptador também no WebView desktop: getUserMedia pede autorização de
// captura da plataforma. Aceitar uma chamada abre somente a saída; capturar
// depende do gesto explícito no botão de microfone.

/** A configuração da voz no navegador. */
const CONFIGURACAO_DA_VOZ = Object.freeze({
  /** 20 ms a 48 kHz, o quadro do Opus no produto (`specs/03-audio.md`). */
  quadro: 960,
  taxa: 48000,
  /**
   * O DSP da plataforma, aceito pelo ADR 0057 (emenda do ADR 0007): o
   * cancelamento de eco, a supressão e o ganho do navegador. A supressão segue
   * a escolha da pessoa, e o portão usa a régua do que **foi aplicado**, lido
   * da faixa.
   */
  microfone: Object.freeze({ echoCancellation: true, autoGainControl: true, channelCount: 1 }),
  /**
   * O codificador do desktop (`seele_audio::codec`): 48 kbps, voz, 20 ms e
   * FEC desligada (ADR 0010).
   *
   * **Sem o DTX, que o desktop liga.** Medido no Chromium em 10/10/2026
   * (`bancada/voz-no-navegador.cjs`): com `usedtx: true`, o `AudioEncoder`
   * segura 17 quadros antes de devolver o primeiro, e a voz sai 340 ms
   * atrasada para sempre; sem ele, o atraso é zero quadro. O que o DTX
   * economiza no fio o portão já economiza: fechado, nada sai.
   */
  encoder: Object.freeze({
    codec: "opus",
    sampleRate: 48000,
    numberOfChannels: 1,
    bitrate: 48000,
    opus: Object.freeze({ frameDuration: 20000, application: "voip", useinbandfec: false }),
  }),
  decoder: Object.freeze({ codec: "opus", sampleRate: 48000, numberOfChannels: 1 }),
  /** O módulo dos dois processadores, ao lado desta página. */
  worklet: "voz-worklet.js",
  /** A sessão de áudio do WebKit da rodada 5: uma ligação. */
  sessaoDeAudio: "play-and-record",
  /**
   * Quanto a captura fica ligada ao grafo antes de ser dada como aberta. O
   * Safari do simulador do iOS 27 encerrou a faixa com o cancelamento de eco
   * 4 ms depois de ela nascer viva (preparacao-0.17, lifecycle-2): 300 ms
   * cobrem o arranque com folga, e é o que a abertura da voz espera a mais.
   */
  arranqueDaCapturaMs: 300,
});

/** O `.wasm` do `seele-web`, ao lado da página. */
const ARQUIVO_DO_WASM_DA_PAGINA = "seele_web.wasm";

let wasmDaPagina = null;

/**
 * O `.wasm` da página e os bytes dele, carregados uma vez, no primeiro uso.
 * Uma carga que falhou não fica guardada: o uso seguinte tenta de novo.
 */
function carregarOWasmDaPagina() {
  if (!wasmDaPagina) {
    wasmDaPagina = fetch(ARQUIVO_DO_WASM_DA_PAGINA)
      .then((resposta) => {
        if (!resposta.ok) throw new Error(`${ARQUIVO_DO_WASM_DA_PAGINA}: ${resposta.status}`);
        return resposta.arrayBuffer();
      })
      .then(async (bytes) => ({ bytes, instancia: (await WebAssembly.instantiate(bytes, {})).instance }));
    wasmDaPagina.catch(() => {
      wasmDaPagina = null;
    });
  }
  return wasmDaPagina;
}

/**
 * A alça do monitor do teste do microfone na mistura. A recepção dá alças a
 * partir de 1, e voltar ao zero pediria quatro bilhões de fontes.
 */
const ALCA_DO_MONITOR = 0;

/**
 * A alça do som da tela na mistura: a última que cabe num `u32`, que a
 * recepção (de 1 em diante, uma por voz) nunca alcança — como o `SSRC_DA_TELA`
 * do desktop.
 */
const ALCA_DA_TELA = 0xffffffff;

/**
 * A voz do navegador, em volta das exportações do `.wasm` do `seele-web`.
 *
 * - `wasm`: as exportações da instância da página (a mesma da sessão, quando
 *   ela existir: a voz e a sala dividem o `Room`);
 * - `bytesDoWasm`: os bytes do mesmo `.wasm`, que o worklet compila lá dentro;
 * - `aoAcontecer(evento)`: cada coisa que a pessoa precisa saber.
 *
 * O transporte é `{ enviar(pacote) → boolean, ouvir(fn) → parar }`: a sessão
 * pelo WebTransport (Tarefa 2.6), ou um laço de bancada.
 */
/**
 * **Por onde o som da sala sai**: pela tag `<audio>` ou direto pelo contexto.
 *
 * A tag é mídia para o sistema, e é isso que a mantém tocando com a tela
 * bloqueada no iOS. É também o que a põe na disputa pela saída: quando outro
 * aplicativo toca som (um jogo, um vídeo), o navegador **pausa a tag**, e a
 * sala fica muda até a pessoa voltar. O Chrome do Android pede a saída ao
 * sistema para a tag e não para o Web Audio; o som que sai direto do contexto
 * não entra na disputa e toca junto com o do outro aplicativo.
 *
 * `direta` é uma **experiência**, e por isso não é o padrão em sistema nenhum:
 * ninguém a mediu num aparelho. Liga-se pelo endereço (`?saida=direta`), para
 * comparar as duas no mesmo celular; `?saida=tag` é o de sempre.
 */
function saidaPedidaNoEndereco() {
  try {
    const pedida = new URLSearchParams(globalThis.location?.search ?? "").get("saida");
    return pedida === "direta" || pedida === "tag" ? pedida : null;
  } catch {
    return null;
  }
}

function criarVozDoNavegador({ wasm, bytesDoWasm, aoAcontecer = () => {}, porOndeSai = saidaPedidaNoEndereco() ?? "tag" }) {
  const w = wasm;
  const cfg = CONFIGURACAO_DA_VOZ;

  /**
   * **Os controles guardados**, que sobrevivem a uma reconexão: são vestidos
   * de novo a cada `entrar` e `reconectar` (o Step 1 da Tarefa 3.3). Os ganhos
   * são por alça, e uma recepção nova recomeça as alças; o ganho por pessoa
   * chega com a sessão, que liga a pessoa à alça.
   */
  const controles = {
    mudo: false,
    isolado: false,
    /** Os bytes do `VoiceMode` do desktop: 0 aperte-para-falar, 1 por voz, 2 aberto. */
    modo: 0,
    tecla: false,
    /** Milésimos de dBFS; zero é o padrão, que segue a supressão. */
    abertura: 0,
    supressao: true,
    ganhos: new Map(),
  };

  const contas = {
    capturados: 0,
    semEntrada: 0,
    /** Os quadros que passaram pelo portão: os capturados dentro da sala. */
    noPortao: 0,
    codificados: 0,
    semCarimbo: 0,
    enviados: 0,
    recusadosPeloTransporte: 0,
    /** Os quadros de Opus que saíram pela nuvem (N7), e não por quem hospeda. */
    enviadosPelaNuvem: 0,
    /** Os que chegaram decifrados da nuvem. */
    chegadosDaNuvem: 0,
    dtx: 0,
    chegados: 0,
    daPropriaVoz: 0,
    tortos: 0,
    decodificados: 0,
    semCabecalho: 0,
    esquecidas: 0,
    /**
     * **Quantas vezes esta página estragou a voz que chegou inteira**: um
     * quadro decodificado que ficou sem o cabeçalho dele, um decodificador que
     * falhou, a mistura do worklet que recusou um quadro ou não misturou. Não
     * é perda de rede (o datagrama chegou) nem o buffer de jitter ocultando um
     * quadro que faltou: é desta página, e soa igual às duas. Só cresce; quem
     * quer saber se está acontecendo **agora** olha se cresceu (a ponte, que
     * acende o «ÁUDIO LOCAL FALHANDO» do rodapé, como o `FalhaLocal` do
     * desktop). No relato de 13/11/2026 a página deixou metade dos quadros sem
     * cabeçalho, contou isso em `semCabecalho`, e não disse a ninguém.
     */
    tropecosDaEscuta: 0,
    falhas: [],
  };

  /**
   * Quantas vezes o áudio foi fechado. Um `ligar` em voo confere o número que
   * viu ao começar: se mudou, o que chegou depois (o `getUserMedia` que resolve
   * tarde) é de um áudio que já foi fechado, e não é adotado.
   */
  let geracaoDoAudio = 0;

  const vivo = {
    ctx: null,
    /** O stream inteiro do `getUserMedia`: o `desligar` para TODAS as faixas dele. */
    fonte: null,
    /** Se os ouvintes do fim da página estão registrados (um só jogo, sem duplicar). */
    escutandoAPagina: false,
    /** A saída foi pausada pelo sistema (outro aplicativo tomou o áudio) e ainda não voltou. */
    saidaPausada: false,
    faixa: null,
    captura: null,
    reproducao: null,
    elemento: null,
    /** A `MediaStreamDestination` da saída: o `desligar` para as faixas do stream dela. */
    destino: null,
    /**
     * O que a página tinha ANTES do `ligar` (`audioSession.type`, `mediaSession.metadata`),
     * guardado uma vez por abertura, para o `desligar` devolver.
     */
    sessao: null,
    encoder: null,
    supressaoAplicada: null,
    decoders: new Map(),
    transporte: null,
    pararDeOuvir: null,
    /** A saída da voz pela nuvem (`nuvem-web.js`), ou `null`. */
    nuvem: null,
    /** O silêncio que a faixa da voz da nuvem leva (o worker troca o conteúdo). */
    silencioDaNuvem: null,
    dentro: false,
    /** A marca de quem fala desta pessoa. */
    falando: false,
    /** As alças de quem se ouve falar; `null` até o worklet dizer as desta recepção. */
    ouvidas: null,
    reproducaoPronta: null,
    /** O teste do microfone (F01), fora ou dentro da sala. */
    testando: false,
    monitorando: false,
    falhaDoTeste: null,
    seqDoMonitor: 0,
  };

  // ------------------------------------------------------------ o .wasm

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
  const saidaEmTexto = () => new TextDecoder().decode(saida());
  const bytesDe = (f32) => new Uint8Array(f32.buffer, f32.byteOffset, f32.byteLength);

  /**
   * **O microfone que o sistema cortou, dito à casca do celular** (design-
   * celular, D7): o mesmo evento que a ponte do app nativo emite
   * (`seele:celular-microfone`), para a faixa vermelha de `celular-microfone.js`.
   * No desktop ninguém escuta, e ele não muda nada.
   */
  function dizerAoCelular(estado, motivo) {
    if (typeof document === "undefined" || typeof CustomEvent !== "function") return;
    document.dispatchEvent(new CustomEvent("seele:celular-microfone", { detail: { estado, motivo } }));
  }

  function falha(onde, texto) {
    const registro = { onde, texto: String(texto) };
    contas.falhas.push(registro);
    if (contas.falhas.length > 50) contas.falhas.shift();
    aoAcontecer({ tipo: "falha", ...registro });
  }

  // ------------------------------------------------------- o que sai

  /**
   * O número de cada `AudioData` → o carimbo do quadro, até o Opus sair.
   *
   * **Pelo número do quadro, e não pelo instante exato.** O instante que entra
   * é o número vezes 20 000 µs, e o que o Chromium devolve às vezes vem um
   * microssegundo antes (259 999 por 260 000, medido no codificador e no
   * decodificador): a conta dele vai e volta de amostras. Casar pelo instante
   * exato perdia um pedaço em cada vinte e poucos.
   */
  const carimbos = new Map();
  let proximoQuadro = 0;
  const numeroDoQuadro = (instante) => Math.round(instante / 20000);

  function criarEncoder() {
    const encoder = new AudioEncoder({
      output: (pedaco) => {
        contas.codificados++;
        const numero = numeroDoQuadro(pedaco.timestamp);
        const carimbo = carimbos.get(numero);
        carimbos.delete(numero);
        if (carimbo === undefined) {
          contas.semCarimbo++;
          return;
        }
        const opus = new Uint8Array(pedaco.byteLength);
        pedaco.copyTo(opus);
        // **Pela nuvem** (N7), quando a voz desta sessão sai por lá: o Opus do
        // mesmo portão e do mesmo codificador vai ao worker da cifra, e não a
        // quem hospeda. Sem a faixa pronta, `enviarVoz` diz que não, e a voz
        // segue por quem hospeda.
        if (opus.length > 0 && vivo.nuvem?.enviarVoz(opus)) {
          contas.enviadosPelaNuvem++;
          return;
        }
        // **Num servidor cego** (ADR 0076), o Opus sai cifrado com o rodapé
        // cego: a voz calada (até 2 bytes) não sai, como o DTX de sempre, e
        // sem a chave (ou antes do remetente) nada sai.
        let carga = opus;
        if (vivo.cego) {
          if (opus.length <= 2) {
            contas.dtx++;
            return;
          }
          carga = vivo.cego.cifrar(opus);
          if (!carga) {
            contas.cegosSemChave = (contas.cegosSemChave ?? 0) + 1;
            return;
          }
        }
        const codigo = comBytes(carga, (p, n) => w.voz_empacotar(carimbo, p, n));
        if (codigo === 2) {
          contas.dtx++;
        } else if (codigo !== 0) {
          falha("envio", saidaEmTexto());
        } else if (vivo.transporte && vivo.transporte.enviar(saida())) {
          contas.enviados++;
        } else {
          contas.recusadosPeloTransporte++;
        }
      },
      error: (erro) => falha("codificador", erro),
    });
    encoder.configure(cfg.encoder);
    return encoder;
  }

  function codificar(carimbo, pcm) {
    const encoder = vivo.encoder;
    if (!encoder || encoder.state !== "configured") return;
    const numero = proximoQuadro++;
    carimbos.set(numero, carimbo);
    // Um codificador que engolisse quadros sem saída deixaria o mapa crescer.
    if (carimbos.size > 200) carimbos.delete(carimbos.keys().next().value);
    const dados = new AudioData({
      format: "f32-planar",
      sampleRate: cfg.taxa,
      numberOfFrames: cfg.quadro,
      numberOfChannels: 1,
      timestamp: numero * 20000,
      data: pcm,
    });
    try {
      encoder.encode(dados);
    } catch (erro) {
      falha("codificador", erro);
    } finally {
      dados.close();
    }
  }

  /**
   * Um quadro de 20 ms para o teste do microfone: o portão do teste, e o que
   * ele soltar vai ao monitor, se ligado, pela mesma mistura da voz.
   */
  function testou(pcm) {
    const quantos = comBytes(bytesDe(pcm), (p, n) => w.voz_teste_quadro(p, n)) >>> 0;
    if (quantos === 0xffff_ffff) {
      falha("teste do microfone", saidaEmTexto());
      return;
    }
    if (!vivo.monitorando || quantos === 0) return;
    const bytes = saida();
    const vista = new DataView(bytes.buffer);
    const passo = 4 + 4 * cfg.quadro;
    for (let i = 0; i < quantos; i++) {
      const quadro = new Float32Array(bytes.buffer.slice(i * passo + 4, (i + 1) * passo));
      vivo.seqDoMonitor = (vivo.seqDoMonitor + 1) & 0xffff;
      mandarAReproducao(
        {
          tipo: "chegou",
          alca: ALCA_DO_MONITOR,
          seq: vivo.seqDoMonitor,
          carimbo: vista.getUint32(i * passo, true),
          chegada: performance.now(),
          pcm: quadro,
        },
        [quadro.buffer],
      );
    }
  }

  /** Um quadro de 20 ms do worklet de captura: o portão, e o que ele soltar. */
  function capturou(pcm) {
    contas.capturados++;
    if (vivo.testando) testou(pcm);
    if (!vivo.dentro) return;
    contas.noPortao++;
    const quantos = comBytes(bytesDe(pcm), (p, n) => w.voz_capturou(p, n, controles.mudo ? 1 : 0)) >>> 0;
    if (quantos === 0xffff_ffff) {
      falha("portão", saidaEmTexto());
      return;
    }
    // Um quadro que sai pode ser só silêncio ou ruído: se há voz nele, quem diz é o `.wasm`.
    marcarSeFalo(typeof w.voz_falando === "function" ? w.voz_falando() === 1 : quantos > 0);
    if (quantos === 0) return;
    const bytes = saida();
    const vista = new DataView(bytes.buffer);
    const passo = 4 + 4 * cfg.quadro;
    for (let i = 0; i < quantos; i++) {
      const carimbo = vista.getUint32(i * passo, true);
      const quadro = new Float32Array(bytes.buffer.slice(i * passo + 4, (i + 1) * passo));
      codificar(carimbo, quadro);
    }
  }

  // ------------------------------------------------------ quem fala

  /** Uma marca mudou, a desta pessoa ou a de alguém que se ouve: dito uma vez por mudança. */
  const dizerQuemFala = () => aoAcontecer({ tipo: "falando", falando: vivo.falando });

  function marcarSeFalo(falando) {
    if (falando === vivo.falando) return;
    vivo.falando = falando;
    dizerQuemFala();
  }

  /**
   * **Quem fala, medido aqui**: `eu` é a marca desta pessoa, e `vozes` a de cada
   * um que se ouve, num bloco que só a sessão lê. `null` fora da sala, e com o
   * som da página parado: aí vale o que o servidor disser.
   */
  function quemFala() {
    if (!vivo.dentro || !vivo.ouvidas || vivo.ctx?.state !== "running") return null;
    comBytes(new Uint8Array(vivo.ouvidas.buffer), (p, n) => w.voz_falas(p, n));
    return { eu: vivo.falando, vozes: saida() };
  }

  // ------------------------------------------------------ o que chega

  /**
   * O decodificador de uma alça e, **só dele**, o número de cada pedaço de Opus
   * → o cabeçalho desse pedaço, até o som sair.
   *
   * **A conta é por decodificador, e não uma só para a página.** O
   * `AudioDecoder` do Chromium não devolve o instante do pedaço que entrou:
   * ele guarda o do primeiro e soma 20 ms a cada som que sai (medido em
   * 13/11/2026, no Chromium 151: entraram 0, 40 000, 80 000, 120 000 e
   * 400 000 µs, saíram 0, 20 000, 40 000, 60 000 e 80 000). Com um contador só
   * para todas as alças, o som de cada uma saía com o número seguido dela, e o
   * cabeçalho guardado nesse número era o de outro pedaço, quase sempre de
   * outra pessoa: com uma voz só os números coincidiam, e a partir da segunda
   * metade dos quadros ficava sem cabeçalho e o resto ia ao buffer de jitter
   * com a sequência e o carimbo de outra voz (o relato de 13/11/2026, «todos
   * os áudios pipocados depois que alguém entrou»; a
   * `bancada/varias-vozes-no-navegador.cjs` mediu 252 quadros sem cabeçalho em
   * 504 com duas vozes, e a primeira muda). Contando de zero em cada
   * decodificador, o número que sai é o que entrou nos dois jeitos de carimbar:
   * o do Chromium, e o de um navegador que devolve o instante que recebeu.
   */
  function criarDecoder(alca) {
    const dele = { decoder: null, chegadas: new Map(), proxima: 0 };
    dele.decoder = new AudioDecoder({
      output: (dados) => decodificado(alca, dele, dados),
      error: (erro) => {
        contas.tropecosDaEscuta++;
        falha(`decodificador da alça ${alca}`, erro);
      },
    });
    dele.decoder.configure(cfg.decoder);
    return dele;
  }

  function decodificado(alca, dele, dados) {
    const numero = numeroDoQuadro(dados.timestamp);
    const info = dele.chegadas.get(numero);
    dele.chegadas.delete(numero);
    const pcm = new Float32Array(dados.numberOfFrames);
    try {
      // Mono: o plano 0 é o som inteiro, em `f32` ou `f32-planar`.
      const formato = dados.format === "f32" || dados.format === "f32-planar" ? {} : { format: "f32-planar" };
      dados.copyTo(pcm, { planeIndex: 0, ...formato });
    } catch (erro) {
      contas.tropecosDaEscuta++;
      falha(`decodificador da alça ${alca}`, erro);
      return;
    } finally {
      dados.close();
    }
    if (!info) {
      contas.semCabecalho++;
      contas.tropecosDaEscuta++;
      return;
    }
    contas.decodificados++;
    mandarAReproducao({ tipo: "chegou", alca, seq: info.seq, carimbo: info.carimbo, chegada: info.chegada, pcm }, [pcm.buffer]);
  }

  function decoderDe(alca) {
    let dele = vivo.decoders.get(alca);
    if (!dele) {
      dele = criarDecoder(alca);
      vivo.decoders.set(alca, dele);
    }
    return dele;
  }

  /**
   * Um pedaço de Opus da alça `alca`, com o cabeçalho dele: o cabeçalho fica
   * guardado no número do pedaço **neste decodificador**, e o pedaço entra com
   * esse número como instante.
   */
  function decodificar(alca, info, opus) {
    const dele = decoderDe(alca);
    const numero = dele.proxima++;
    dele.chegadas.set(numero, info);
    // Um decodificador que engolisse pedaços sem saída deixaria o mapa crescer.
    if (dele.chegadas.size > 500) dele.chegadas.delete(dele.chegadas.keys().next().value);
    dele.decoder.decode(new EncodedAudioChunk({ type: "key", timestamp: numero * 20000, data: opus }));
  }

  /** Um pacote do transporte: bytes opacos, que só o `.wasm` lê. */
  function chegou(pacote) {
    const agora = performance.now();
    const codigo = comBytes(pacote, (p, n) => w.voz_chegou(p, n, agora));
    if (codigo === 2) {
      contas.daPropriaVoz++;
      return;
    }
    if (codigo !== 0) {
      contas.tortos++;
      return;
    }
    contas.chegados++;
    const bytes = saida();
    const vista = new DataView(bytes.buffer);
    const alca = vista.getUint32(0, true);
    let opus = bytes.subarray(10);
    // Num servidor cego, o Opus decifrado; o que não abre não toca.
    //
    // **A carga de até 2 bytes segue como num servidor comum**: é o quadro de
    // silêncio do DTX do Opus, que o app numera e manda nas pausas de quem
    // fala com o portão aberto. O número dele foi gasto; largá-lo aqui abria
    // no buffer de jitter uma lacuna de sequência, que é perda (M1.9), e o
    // relato de recepção levava ao servidor uma perda que não houve — o sinal
    // de quem só ouvia caía para 70 num caminho limpo (relato de 05/12/2026;
    // `bancada/voz-calada-no-cego.cjs`). Decodificado, ele é silêncio, como
    // num servidor comum.
    if (vivo.cego) {
      opus = vivo.cego.decifrar(opus);
      if (!opus) {
        contas.cegosQueNaoAbriram = (contas.cegosQueNaoAbriram ?? 0) + 1;
        return;
      }
    }
    try {
      decodificar(alca, { seq: vista.getUint16(4, true), carimbo: vista.getUint32(6, true), chegada: agora }, opus);
    } catch (erro) {
      contas.tropecosDaEscuta++;
      falha(`decodificador da alça ${alca}`, erro);
    }
  }

  /**
   * **Um quadro de voz que chegou pela nuvem** (N7), já decifrado pelo worker:
   * `fonte` é o bloco que a sessão deu para a pessoa da faixa
   * (`fonte_da_voz`), opaco daqui; `seq` e `carimbo` são os do RTP. Entra na
   * mesma recepção do datagrama de quem hospeda: a mesma alça, o mesmo volume,
   * o mesmo buffer de jitter. A voz calada não chega à mistura.
   */
  function chegouDaNuvem(fonte, seq, carimbo, opus) {
    if (!vivo.dentro) return;
    const agora = performance.now();
    const pf = w.alocar(fonte.length);
    const po = w.alocar(opus.length);
    let codigo;
    try {
      new Uint8Array(w.memory.buffer).set(fonte, pf);
      new Uint8Array(w.memory.buffer).set(opus, po);
      codigo = w.voz_chegou_da_nuvem(pf, fonte.length, seq >>> 0, carimbo >>> 0, po, opus.length, agora);
    } finally {
      w.liberar(pf, fonte.length);
      w.liberar(po, opus.length);
    }
    if (codigo === 2) return;
    if (codigo !== 0) {
      contas.tortos++;
      return;
    }
    contas.chegadosDaNuvem++;
    const bytes = saida();
    const vista = new DataView(bytes.buffer);
    const alca = vista.getUint32(0, true);
    try {
      decodificar(alca, { seq: vista.getUint16(4, true), carimbo: vista.getUint32(6, true), chegada: agora }, bytes.subarray(10));
    } catch (erro) {
      contas.tropecosDaEscuta++;
      falha(`decodificador da alça ${alca}`, erro);
    }
  }

  /**
   * **A faixa que a voz publica na nuvem**: um silêncio do `AudioContext` da
   * voz, e não o microfone — o navegador nunca codifica o microfone para a
   * nuvem; o worker troca cada quadro pelo Opus do portão de hoje. `null`
   * sem áudio ligado, ou fora da sala.
   */
  function faixaDaNuvem() {
    if (!vivo.ctx || !vivo.dentro || !vivo.faixa) return null;
    if (!vivo.silencioDaNuvem) {
      const destino = vivo.ctx.createMediaStreamDestination();
      const fonte = vivo.ctx.createConstantSource();
      fonte.offset.value = 0;
      fonte.connect(destino);
      fonte.start();
      vivo.silencioDaNuvem = { destino, fonte };
    }
    return vivo.silencioDaNuvem.destino.stream.getAudioTracks()[0] ?? null;
  }

  function soltarOSilencioDaNuvem() {
    const silencio = vivo.silencioDaNuvem;
    vivo.silencioDaNuvem = null;
    if (!silencio) return;
    try {
      silencio.fonte.stop();
    } catch {
      // Já parada.
    }
    for (const trilha of silencio.destino.stream.getTracks()) trilha.stop();
  }

  // ------------------------------------------- o som da tela (R17, ADR 0054)

  /**
   * **O som da transmissão que se assiste**, como o do desktop: uma tela por
   * vez (trocar de tela joga fora o que sobrou da anterior), numa fonte própria
   * da mistura, com o volume e o mudo dela — que não mexem na voz de ninguém.
   * Os quadros de som chegam pelo fluxo da tela, sem número nem carimbo: a
   * ordem de chegada é a de saída, e cada um é um quadro de 20 ms.
   */
  const somDaTela = { tela: null, seq: 0, carimbo: 0, volume: 1, calada: false, quadros: 0 };

  function aplicarOGanhoDaTela() {
    mandarAReproducao({ tipo: "ganho", alca: ALCA_DA_TELA, ganho: somDaTela.calada ? 0 : somDaTela.volume });
  }

  function tocarATela(tela, opus) {
    if (!vivo.reproducao || !vivo.dentro) return;
    if (somDaTela.tela !== tela) {
      esquecerOSomDaTela();
      somDaTela.tela = tela;
      aplicarOGanhoDaTela();
    }
    const info = { seq: somDaTela.seq, carimbo: somDaTela.carimbo, chegada: performance.now() };
    somDaTela.seq = (somDaTela.seq + 1) & 0xffff;
    somDaTela.carimbo = (somDaTela.carimbo + cfg.quadro) >>> 0;
    somDaTela.quadros += 1;
    try {
      decodificar(ALCA_DA_TELA, info, opus);
    } catch (erro) {
      contas.tropecosDaEscuta++;
      falha("decodificador do som da tela", erro);
    }
  }

  /** Esquece o som da tela: o de `tela`, ou, sem ela, o que estiver tocando. */
  function esquecerOSomDaTela(tela) {
    if (tela !== undefined && somDaTela.tela !== tela) return;
    if (somDaTela.tela === null) return;
    fecharDecoder(ALCA_DA_TELA);
    mandarAReproducao({ tipo: "esquecer", alca: ALCA_DA_TELA });
    Object.assign(somDaTela, { tela: null, seq: 0, carimbo: 0 });
  }

  /** Esquece quem calou: o `.wasm` diz quem, e o decodificador de cada um fecha. */
  function esquecerCaladas() {
    if (!vivo.dentro) return;
    const quantas = w.voz_esquecer(performance.now());
    if (quantas === 0) return;
    const vista = new DataView(saida().buffer);
    for (let i = 0; i < quantas; i++) {
      const alca = vista.getUint32(i * 4, true);
      fecharDecoder(alca);
      mandarAReproducao({ tipo: "esquecer", alca });
      controles.ganhos.delete(alca);
      contas.esquecidas++;
    }
  }

  function fecharDecoder(alca) {
    const dele = vivo.decoders.get(alca);
    vivo.decoders.delete(alca);
    if (dele && dele.decoder.state !== "closed") dele.decoder.close();
  }

  // --------------------------------------------------------- o worklet

  function mandarAReproducao(mensagem, transferir) {
    if (vivo.reproducao) vivo.reproducao.port.postMessage(mensagem, transferir ?? []);
  }

  const pedidosDeContas = new Map();
  let proximoPedido = 0;

  /**
   * **A recepção medida**: o jitter e a perda da voz que chega, contados nos
   * buffers de jitter do `.wasm` do worklet (`Reproducao::recepcao`), pela
   * mesma janela do desktop (`seele_voz::recepcao`). Quem chama pede a cada
   * volta da medida; a resposta chega como o evento `recepcao` em
   * `aoAcontecer`, com `{ jitter_ms, perda, relato }` — `null` no que não foi
   * medido, e `relato` só na vez dele (uma por segundo, decidida no `.wasm`).
   * O som da tela não é voz, e fica fora da conta.
   *
   * Cada recepção nova (entrar, a volta do enlace, sair) troca a geração: a
   * resposta de um pedido de antes não é dita.
   */
  let geracaoDaRecepcao = 0;

  function pedirARecepcao() {
    if (!vivo.dentro || !vivo.reproducao) return false;
    mandarAReproducao({ tipo: "recepcao", pedido: geracaoDaRecepcao, agora: performance.now(), fora: ALCA_DA_TELA });
    return true;
  }

  function ouvirAReproducao(no) {
    // Quanto o `.wasm` leva para compilar dentro do worklet, medido daqui: o
    // escopo do worklet não tem relógio de parede, e o de áudio pode nem ter
    // começado a andar.
    const nasceu = performance.now();
    let pronta;
    vivo.reproducaoPronta = new Promise((resolve) => {
      pronta = resolve;
    });
    // As falhas da mistura que este worklet já contou: ele diz o total, uma
    // vez por segundo, e o que cresceu é tropeço da escuta.
    let falhasDaMisturaVistas = 0;
    no.port.onmessage = (evento) => {
      const m = evento.data;
      if (m.tipo === "pronto") {
        aoAcontecer({ tipo: "reproducao-pronta", compilouEmMs: performance.now() - nasceu });
        pronta(true);
      } else if (m.tipo === "andamento") {
        if (m.falhasDaMistura > falhasDaMisturaVistas) {
          contas.tropecosDaEscuta += m.falhasDaMistura - falhasDaMisturaVistas;
          falhasDaMisturaVistas = m.falhasDaMistura;
        }
        esquecerCaladas();
      } else if (m.tipo === "falando") {
        // O monitor do teste e o som da tela tocam na mesma mistura, e não são gente.
        const ouvidas = m.alcas.filter((alca) => alca !== ALCA_DO_MONITOR && alca !== ALCA_DA_TELA);
        const mudou = String(ouvidas) !== String(vivo.ouvidas ?? "");
        vivo.ouvidas = ouvidas;
        if (mudou) dizerQuemFala();
      } else if (m.tipo === "contas") {
        const resolver = pedidosDeContas.get(m.pedido);
        pedidosDeContas.delete(m.pedido);
        if (resolver) resolver(m);
      } else if (m.tipo === "recepcao") {
        // A resposta de uma recepção que já recomeçou (outra sala, a volta do
        // enlace) mediu outra voz: não é dita.
        if (m.pedido === geracaoDaRecepcao && vivo.dentro && m.medida) aoAcontecer({ tipo: "recepcao", medida: m.medida });
      } else if (m.tipo === "falha") {
        contas.tropecosDaEscuta++;
        falha(m.onde, m.texto);
        if (m.texto.startsWith("o .wasm") || m.texto.startsWith("o worklet nasceu")) pronta(false);
      }
    };
    // **O `messageerror` que o spike achou calado**: o Chromium recusa assim um
    // `WebAssembly.Module` mandado pela porta, e sem este ouvinte a recusa
    // não aparece em lugar nenhum.
    no.port.onmessageerror = () => falha("reprodução", "uma mensagem do worklet não atravessou a porta (messageerror)");
  }

  // ----------------------------------------------------- os controles

  /**
   * Veste o `.wasm` e o worklet com os controles guardados. Chamado a cada
   * `entrar` e `reconectar`: um portão novo ou uma mistura recomeçada não
   * podem esquecer o que a pessoa escolheu.
   */
  function vestir() {
    aplicarRegua();
    w.voz_modo(controles.modo);
    w.voz_tecla(controles.tecla ? 1 : 0);
    mandarAReproducao({ tipo: "isolado", isolado: controles.isolado });
    for (const [alca, ganho] of controles.ganhos) mandarAReproducao({ tipo: "ganho", alca, ganho });
  }

  function aplicarRegua() {
    // A régua é a do que **foi aplicado**: um navegador que recusou a supressão
    // deixa o portão como única defesa, e o padrão volta aos −42 dBFS.
    const comSupressao = vivo.supressaoAplicada ?? controles.supressao;
    w.voz_regua(controles.abertura, comSupressao ? 1 : 0);
  }

  // ------------------------------------------------- abrir e fechar

  async function trocarSaida(id) {
    // Quem toca é a tag; na saída direta, o próprio contexto.
    const elemento = vivo.elemento ?? (vivo.saidaDireta ? vivo.ctx : null), vez = geracaoDoAudio;
    if (!elemento || typeof elemento.setSinkId !== "function") throw new Error("Seleção de saída indisponível");
    await elemento.setSinkId(id);
    if (vez !== geracaoDoAudio || (vivo.elemento ?? vivo.ctx) !== elemento) throw new DOMException("Conversa encerrada", "AbortError");
  }

  /**
   * Abre o áudio. **Dentro do gesto**: o `AudioContext` e o `play()` da saída
   * pedem um toque, e no iPhone a sessão de áudio tem de ser declarada antes
   * do contexto nascer. A ordem é a do spike.
   *
   * `microfone` e `saida` são os aparelhos pedidos; o que abriu é lido de volta
   * e dito em `contas()`.
   */
  async function ligar(pedido = {}) {
    if (vivo.ctx) {
      if (!pedido.somenteOuvir && !vivo.faixa) await abrirSoACaptura(pedido.microfone ?? null);
      return;
    }
    const minhaGeracao = geracaoDoAudio;
    try {
      await abrirOAudio({ ...pedido, somenteOuvir: true }, minhaGeracao);
    } catch (erro) {
      // Uma saída pela metade (o contexto, o worklet, o `play()` que não
      // tocou) não deixa contexto nem tag de áudio para trás. **Só a própria
      // geração**: se o áudio já foi fechado (o `pagehide`, o `desligar`), quem
      // fechou já levou o que esta abertura tinha registrado, e uma abertura
      // NOVA pode estar de pé, que este `catch` não pode derrubar.
      if (minhaGeracao === geracaoDoAudio) await desligar();
      throw naEtapa(erro, erro?.etapaDaVoz ?? "saida");
    }
    // **O microfone que não abre não leva a escuta junto** (0.19, o teste no
    // Chrome do Android: entrou, permissões dadas, e não ouvia nem falava). A
    // saída já toca; uma recusa ou uma faixa que não sobe solta só a captura,
    // e o erro sai marcado `etapaDaVoz: "microfone"` para quem chamou dizer à
    // pessoa que ela ouve a sala e ninguém a ouve.
    if (!pedido.somenteOuvir) await abrirSoACaptura(pedido.microfone ?? null);
  }

  /** Abre a captura sobre uma saída que já toca; a falha solta só a captura. */
  async function abrirSoACaptura(microfone) {
    const minhaGeracao = geracaoDoAudio;
    try {
      await abrirCaptura(microfone, minhaGeracao);
    } catch (erro) {
      // Soltar a captura não troca o erro: o que a pessoa precisa saber é o do microfone.
      if (minhaGeracao === geracaoDoAudio) {
        try { calarMicrofone(); } catch (soltar) { falha("microfone", soltar); }
      }
      throw naEtapa(erro, "microfone");
    }
  }

  /**
   * Marca em que etapa da abertura o erro nasceu: `"saida"` (o contexto, o
   * worklet, o `play()`) ou `"microfone"` (o `getUserMedia`, a faixa). Um
   * `NotAllowedError` do `play()` e o de uma recusa do microfone têm o mesmo
   * nome; só a etapa separa os dois.
   */
  function naEtapa(erro, etapa) {
    // Objeto de outro reino (um `DOMException` de outro contexto) também é
    // marcado no lugar: embrulhá-lo perderia o `name` (`NotAllowedError`).
    const marcado = erro !== null && typeof erro === "object" ? erro : new Error(String(erro));
    if (!marcado.etapaDaVoz) {
      try { marcado.etapaDaVoz = etapa; } catch { /* um erro congelado segue sem a marca */ }
    }
    return marcado;
  }

  /**
   * **A página saindo solta o microfone.** O `pagehide` (a navegação, o fechar
   * do PWA, o bfcache) e o `freeze` fecham o áudio: `track.stop()` em todas as
   * faixas e o contexto fechado. **Só esses dois**: o `visibilitychange` (a tela
   * bloqueada, outro app) não para a voz, que segue com a tela apagada, e o
   * `pageshow` não religa nada: abrir o microfone pede um gesto, e quem volta
   * entra na sala de novo.
   */
  const aoSairDaPagina = () => {
    desligar().catch((erro) => falha("desligar", erro));
    // Dito a quem mostra o estado da voz (a ponte): o áudio está fechado, e só um
    // gesto da pessoa o reabre.
    aoAcontecer({ tipo: "audio-fechado", motivo: "pagina" });
  };

  /**
   * Toca de novo a saída que o sistema pausou, e acorda o contexto se ele
   * dormiu junto. Sem efeito com o áudio fechado. Um `play()` recusado (a
   * página sem gesto recente) fica dito, e a próxima volta tenta de novo.
   */
  function retomarASaida() {
    const { elemento, ctx } = vivo;
    if (!ctx || (!elemento && !vivo.saidaDireta)) return;
    if (ctx.state !== "running" && typeof ctx.resume === "function") {
      ctx.resume().catch((erro) => falha("saída", erro));
    }
    if (elemento?.paused) {
      Promise.resolve(elemento.play()).catch((erro) => falha("saída", erro));
    }
  }

  /** A página voltou à vista: o que o sistema pausou enquanto ela estava escondida volta. */
  const aoMudarAVista = () => {
    if (document.hidden || !vivo.ctx) return;
    if (vivo.saidaPausada || vivo.elemento?.paused || vivo.ctx.state !== "running") retomarASaida();
  };

  function escutarAPagina() {
    if (vivo.escutandoAPagina) return;
    vivo.escutandoAPagina = true;
    document.addEventListener("visibilitychange", aoMudarAVista);
    window.addEventListener("pagehide", aoSairDaPagina);
    window.addEventListener("freeze", aoSairDaPagina);
    document.addEventListener("freeze", aoSairDaPagina);
  }

  function pararDeEscutarAPagina() {
    if (!vivo.escutandoAPagina) return;
    vivo.escutandoAPagina = false;
    document.removeEventListener("visibilitychange", aoMudarAVista);
    window.removeEventListener("pagehide", aoSairDaPagina);
    window.removeEventListener("freeze", aoSairDaPagina);
    document.removeEventListener("freeze", aoSairDaPagina);
  }

  /**
   * Se a faixa passa do arranque: `true` se ela segue viva depois de `ms`,
   * `false` se encerrar antes. O `onended` de antes volta ao lugar ao fim.
   */
  function sobreviveAoArranque(faixa, ms) {
    return new Promise((resolver) => {
      if (faixa.readyState === "ended") return resolver(false);
      const anterior = faixa.onended;
      let decidido = false;
      const decidir = (subiu) => {
        if (decidido) return;
        decidido = true;
        faixa.onended = anterior;
        resolver(subiu && faixa.readyState !== "ended");
      };
      faixa.onended = () => decidir(false);
      setTimeout(() => decidir(true), ms);
    });
  }

  /** Se o stream do `getUserMedia` chegou sem faixa de áudio viva. */
  function chegouEncerrada(fonte) {
    const faixa = typeof fonte.getAudioTracks === "function" ? fonte.getAudioTracks()[0] : null;
    return !faixa || faixa.readyState === "ended";
  }

  /** Para todas as faixas de um stream do `getUserMedia`. */
  function pararAsFaixas(fonte) {
    const todas = typeof fonte.getTracks === "function" ? fonte.getTracks() : typeof fonte.getAudioTracks === "function" ? fonte.getAudioTracks() : [];
    for (const faixa of todas) faixa.stop();
  }

  async function abrirOAudio({ microfone = null, saida: aparelhoDeSaida = null, somenteOuvir = false }, minhaGeracao) {
    // **Depois de cada espera, a geração**: um `addModule`, um `play`, um
    // `resume` ou um `getUserMedia` que resolve depois do cancelamento não abre
    // nada obsoleto (o microfone, o elemento, o nó).
    const conferir = () => {
      if (minhaGeracao !== geracaoDoAudio) throw new Error("o áudio foi fechado antes de abrir");
    };
    escutarAPagina();
    if (!vivo.sessao) vivo.sessao = { tipo: undefined, tipoMudou: false, metadata: null, metadataMudou: false };
    if (navigator.audioSession) {
      if (!vivo.sessao.tipoMudou) {
        vivo.sessao.tipo = navigator.audioSession.type;
        vivo.sessao.tipoMudou = true;
      }
      navigator.audioSession.type = cfg.sessaoDeAudio;
    }
    const ctx = new AudioContext({ sampleRate: cfg.taxa, latencyHint: "interactive" });
    vivo.ctx = ctx;
    // O `interrupted` é o sistema tirando o áudio da página (uma ligação no
    // iPhone): o celular diz numa faixa (`celular-microfone.js`), e o `running`
    // depois dele a tira.
    let interrompido = false;
    ctx.onstatechange = () => {
      aoAcontecer({ tipo: "contexto", estado: ctx.state });
      if (ctx.state === "interrupted") {
        interrompido = true;
        dizerAoCelular("cortado", "sistema");
      } else if (ctx.state === "running" && interrompido) {
        interrompido = false;
        dizerAoCelular("devolvido", "sistema");
      }
    };

    await ctx.audioWorklet.addModule(cfg.worklet);
    conferir();
    const reproducao = new AudioWorkletNode(ctx, "seele-reproducao-da-voz", {
      numberOfInputs: 0,
      outputChannelCount: [2],
      processorOptions: { wasm: bytesDoWasm.slice(0) },
    });
    vivo.reproducao = reproducao;
    ouvirAReproducao(reproducao);

    vivo.saidaDireta = porOndeSai === "direta";
    if (vivo.saidaDireta) {
      // **Direto pelo contexto, sem a tag** (ver `saidaPedidaNoEndereco`). O
      // que diz que o sistema calou a sala passa a ser o estado do contexto:
      // `suspended` ou `interrupted` é a saída pausada, `running` é tocando.
      reproducao.connect(ctx.destination);
      vivo.destino = null;
      vivo.elemento = null;
      vivo.saidaPausada = false;
      ctx.onstatechange = () => {
        aoAcontecer({ tipo: "contexto", estado: ctx.state });
        if (vivo.ctx !== ctx || ctx.state === "closed") return;
        const pausada = ctx.state !== "running";
        if (pausada === vivo.saidaPausada) return;
        vivo.saidaPausada = pausada;
        aoAcontecer({ tipo: "saida", estado: pausada ? "pausada" : "tocando" });
        if (pausada && !document.hidden) retomarASaida();
      };
      if (aparelhoDeSaida && typeof ctx.setSinkId === "function") {
        await ctx.setSinkId(aparelhoDeSaida).catch((erro) => falha("saída", erro));
        conferir();
      }
    } else {
      // A saída pela tag `<audio>`: o iOS a trata como mídia, que segue com a
      // tela bloqueada.
      const destino = ctx.createMediaStreamDestination();
      vivo.destino = destino;
      reproducao.connect(destino);
      const elemento = document.createElement("audio");
      elemento.playsInline = true;
      elemento.srcObject = destino.stream;
      // **A saída que o sistema pausa volta sozinha quando a página está à
      // vista.** No celular, outro aplicativo que toca som (um vídeo, uma
      // ligação) toma o áudio, e o navegador pausa esta tag. Ninguém a retomava:
      // a pessoa voltava para a sala e não ouvia mais nada, sem aviso, até sair
      // e entrar de novo. Com a página **escondida** a saída fica pausada de
      // propósito: retomá-la ali seria tomar o áudio de volta do aplicativo que
      // a pessoa abriu. Quem a retoma é a volta (`aoMudarAVista`).
      elemento.onpause = () => {
        vivo.saidaPausada = true;
        aoAcontecer({ tipo: "saida", estado: "pausada" });
        if (!document.hidden) retomarASaida();
      };
      elemento.onplay = () => {
        vivo.saidaPausada = false;
        aoAcontecer({ tipo: "saida", estado: "tocando" });
      };
      document.body.append(elemento);
      vivo.elemento = elemento;
      vivo.saidaPausada = false;
      if (aparelhoDeSaida && elemento.setSinkId) {
        await elemento.setSinkId(aparelhoDeSaida).catch((erro) => falha("saída", erro));
        conferir();
      }
      await elemento.play();
      conferir();
    }
    if (navigator.mediaSession && window.MediaMetadata) {
      if (vivo.sessao && !vivo.sessao.metadataMudou) {
        vivo.sessao.metadata = navigator.mediaSession.metadata;
        vivo.sessao.metadataMudou = true;
      }
      navigator.mediaSession.metadata = new MediaMetadata({ title: "SEELE" });
    }
    await ctx.resume();
    conferir();

    if (!somenteOuvir) await abrirCaptura(microfone, minhaGeracao);
  }

  // A saída pode abrir no gesto de Atender sem pedir permissão de captura.
  async function abrirCaptura(microfone, minhaGeracao) {
    const ctx = vivo.ctx;
    const conferir = () => {
      if (minhaGeracao !== geracaoDoAudio || ctx !== vivo.ctx) throw new Error("a captura foi fechada antes de abrir");
    };
    conferir();
    const pedido = {
      ...cfg.microfone,
      noiseSuppression: controles.supressao,
      ...(microfone ? { deviceId: { ideal: microfone } } : {}),
    };
    // O áudio foi fechado enquanto o navegador pensava (o `pagehide`, o `desligar`):
    // as faixas que acabaram de chegar são paradas, e não adotadas.
    const pedirOMicrofone = async (restricoes) => {
      const chegou = await navigator.mediaDevices.getUserMedia({ audio: restricoes });
      if (minhaGeracao !== geracaoDoAudio) {
        pararAsFaixas(chegou);
        throw new Error("o áudio foi fechado antes de o microfone abrir");
      }
      return chegou;
    };
    const captura = new AudioWorkletNode(ctx, "seele-captura-da-voz", { numberOfOutputs: 1 });
    vivo.captura = captura;
    captura.port.onmessage = (evento) => {
      const m = evento.data;
      if (m.tipo === "quadro") {
        contas.semEntrada = m.semEntrada;
        capturou(m.pcm);
      } else if (m.tipo === "falha") {
        falha(m.onde, m.texto);
      }
    };
    captura.port.onmessageerror = () => falha("captura", "uma mensagem do worklet não atravessou a porta (messageerror)");
    // Um nó sem saída ligada pode não ser processado; o ganho zero o mantém
    // puxado sem devolver o microfone ao alto-falante.
    const calado = ctx.createGain();
    calado.gain.value = 0;
    captura.connect(calado).connect(ctx.destination);

    // **A faixa que não sobe** (o Safari do simulador do iOS 27 com o
    // cancelamento de eco; medido em preparacao-0.17): ou o `getUserMedia` já a
    // entrega encerrada (A/B cru), ou ela nasce viva e encerra milissegundos
    // depois, no arranque do processamento de voz (lifecycle-2: 4 ms). Adotá-la
    // seria dizer «áudio ligado» com ninguém ouvindo. Por isso a captura só é
    // dada como aberta depois de ARRANQUE_DA_CAPTURA_MS ligada ao grafo; se
    // encerrar antes, UMA tentativa sem o cancelamento de eco (o resto do pedido
    // igual), e dita. Uma recusa (o `getUserMedia` que rejeita) nunca é
    // repetida, e uma faixa que passou do arranque nunca é trocada: depois do
    // `audio-ligado`, encerrar é a captura perdida, e nada reabre sozinho.
    const tentar = async (restricoes) => {
      const chegou = await pedirOMicrofone(restricoes);
      if (chegouEncerrada(chegou)) {
        pararAsFaixas(chegou);
        return null;
      }
      // Adotada já no arranque: um `desligar` ou um `pagehide` agora a para.
      vivo.fonte = chegou;
      vivo.faixa = chegou.getAudioTracks()[0];
      const origem = ctx.createMediaStreamSource(chegou);
      origem.connect(captura);
      const subiu = await sobreviveAoArranque(vivo.faixa, cfg.arranqueDaCapturaMs);
      conferir();
      if (subiu) return chegou;
      if (typeof origem.disconnect === "function") origem.disconnect();
      pararAsFaixas(chegou);
      vivo.fonte = null;
      vivo.faixa = null;
      return null;
    };
    let semEcoPorque = null;
    let fonte = await tentar(pedido);
    if (!fonte && pedido.echoCancellation !== false) {
      falha("microfone", "a faixa com o cancelamento de eco não subiu (encerrada ao chegar ou no arranque): uma tentativa sem ele");
      fonte = await tentar({ ...pedido, echoCancellation: false });
      semEcoPorque = "a faixa com o cancelamento de eco não subiu";
    }
    if (!fonte) {
      const erro = new Error(
        semEcoPorque ? "o microfone não subiu, com e sem o cancelamento de eco" : "o microfone não subiu",
      );
      erro.name = "SeeleCapturaEncerrada";
      throw erro;
    }
    const faixa = vivo.faixa;
    const aplicado = faixa.getSettings ? faixa.getSettings() : {};
    vivo.supressaoAplicada = typeof aplicado.noiseSuppression === "boolean" ? aplicado.noiseSuppression : null;
    faixa.onmute = () => {
      aoAcontecer({ tipo: "captura", estado: "muda" });
      dizerAoCelular("cortado", "desconhecido");
    };
    faixa.onunmute = () => {
      aoAcontecer({ tipo: "captura", estado: "voltou" });
      dizerAoCelular("devolvido", "desconhecido");
    };
    faixa.onended = () => {
      // **Só a faixa de AGORA**, antes de tudo: a de um áudio já fechado (ou o
      // nosso `stop()`, que o `desligar` faz depois de soltá-la) não escreve o
      // teste, nem o estado, nem fecha o áudio de depois.
      if (faixa !== vivo.faixa) return;
      if (vivo.testando) {
        vivo.falhaDoTeste =
          "O microfone parou durante o teste. Ele pode ter sido desconectado ou usado por outro programa. Tente de novo ou escolha outro microfone.";
      }
      aoAcontecer({ tipo: "captura", estado: "encerrada" });
      // **A captura que parou sozinha, em uso** (o navegador ou o sistema). O
      // áudio fecha inteiro, como no `pagehide`, e a ponte deixa de dizer que a
      // voz está ligada. Nada reabre sozinho: só um gesto.
      falha("microfone", "a captura parou sozinha: o navegador ou o sistema encerrou a faixa");
      desligar().catch((erro) => falha("desligar", erro));
      aoAcontecer({ tipo: "audio-fechado", motivo: "captura-perdida" });
    };

    vivo.encoder = criarEncoderSeguro();
    aoAcontecer({
      tipo: "audio-ligado",
      microfone: aplicado.deviceId ?? null,
      supressao: vivo.supressaoAplicada,
      cancelamentoDeEco: aplicado.echoCancellation ?? null,
      semEcoPorque,
    });
  }

  function criarEncoderSeguro() {
    try {
      return criarEncoder();
    } catch (erro) {
      falha("codificador", erro);
      return null;
    }
  }

  function ouvir(transporte) {
    if (vivo.pararDeOuvir) vivo.pararDeOuvir();
    vivo.transporte = transporte;
    vivo.pararDeOuvir = transporte.ouvir(chegou);
  }

  function fecharDecoders() {
    for (const alca of [...vivo.decoders.keys()]) fecharDecoder(alca);
  }

  /**
   * Entra na voz da sala. `numeroDaVoz` é o número que o servidor deu à voz
   * desta conexão: vem da sessão e volta ao `.wasm`, e daqui ninguém sabe o
   * que ele é.
   */
  function entrar(transporte, numeroDaVoz) {
    // A voz nova parte da hora da página, e não do zero: quem sai sentado e
    // volta recebe o mesmo número, e do zero ficava mudo para quem ficou
    // (`Envio::partindo_de`). `timeOrigin + now()`, e não `Date.now()`: é
    // monotônico na página, e um acerto do relógio não a faz partir atrás.
    w.voz_envio(numeroDaVoz, performance.timeOrigin + performance.now());
    w.voz_recepcao(numeroDaVoz);
    fecharDecoders();
    vivo.ouvidas = null;
    geracaoDaRecepcao += 1;
    mandarAReproducao({ tipo: "recomecar" });
    controles.ganhos.clear();
    vestir();
    ouvir(transporte);
    vivo.dentro = true;
  }

  /**
   * A mesma voz por outra conexão: o relógio salta dois quadros
   * (`voz_reabrir`), a recepção recomeça as alças, e **os controles guardados
   * são vestidos de novo**.
   */
  function reconectar(transporte, numeroDaVoz) {
    w.voz_reabrir(numeroDaVoz);
    w.voz_recepcao(numeroDaVoz);
    fecharDecoders();
    vivo.ouvidas = null;
    geracaoDaRecepcao += 1;
    mandarAReproducao({ tipo: "recomecar" });
    controles.ganhos.clear();
    vestir();
    ouvir(transporte);
    vivo.dentro = true;
  }

  /** Sai da voz da sala, com o áudio ainda aberto. */
  function sair() {
    vivo.dentro = false;
    vivo.cego?.soltar();
    vivo.cego = null;
    if (vivo.pararDeOuvir) vivo.pararDeOuvir();
    vivo.pararDeOuvir = null;
    vivo.transporte = null;
    fecharDecoders();
    vivo.ouvidas = null;
    marcarSeFalo(false);
    geracaoDaRecepcao += 1;
    mandarAReproducao({ tipo: "recomecar" });
  }

  /** Solta apenas a captura; ouvir o par não depende da permissão de microfone. */
  function calarMicrofone() {
    geracaoDoAudio += 1;
    controles.mudo = true;
    const faixa = vivo.faixa;
    vivo.faixa = null;
    if (vivo.fonte) pararAsFaixas(vivo.fonte);
    if (faixa) faixa.stop();
    if (vivo.captura) { vivo.captura.port.onmessage = null; vivo.captura.port.onmessageerror = null; if (typeof vivo.captura.disconnect === "function") vivo.captura.disconnect(); }
    if (vivo.encoder && vivo.encoder.state !== "closed") vivo.encoder.close();
    Object.assign(vivo, { fonte: null, captura: null, encoder: null });
    marcarSeFalo(false);
  }

  /** Fecha o áudio: solta o microfone (`track.stop()`), o codec e o contexto. */
  async function desligar() {
    geracaoDoAudio += 1;
    pararDeEscutarAPagina();
    sair();
    vivo.nuvem = null;
    soltarOSilencioDaNuvem();
    // A faixa de agora deixa de ser «a de agora» ANTES do `stop()`: um navegador
    // que dispare `ended` no nosso próprio `stop()` não conta isso como a
    // captura perdida (o `onended` só age na faixa de agora).
    const faixa = vivo.faixa;
    vivo.faixa = null;
    if (vivo.fonte) pararAsFaixas(vivo.fonte);
    if (faixa) faixa.stop();
    if (vivo.encoder && vivo.encoder.state !== "closed") vivo.encoder.close();
    // A SAÍDA: o `<audio>` pausado, sem o stream e fora do DOM; as faixas da
    // `MediaStreamDestination` paradas. Os ganchos saem antes, para o `pause()`
    // não contar «saída pausada» a quem já não escuta.
    const elemento = vivo.elemento;
    if (elemento) {
      elemento.onpause = null;
      elemento.onplay = null;
      if (typeof elemento.pause === "function") elemento.pause();
      elemento.srcObject = null;
      elemento.remove();
    }
    if (vivo.destino && vivo.destino.stream) pararAsFaixas(vivo.destino.stream);
    // A SESSÃO volta ao que a página tinha antes do `ligar`. **Tudo isto antes
    // do `await`**: depois dele uma abertura NOVA pode já ter posto a sessão
    // dela, e devolver o antigo por cima seria desfazê-la. Uma geração velha
    // não passa por aqui (o `catch` do `abrirOAudio` só fecha a própria), e a
    // nova guarda o seu «antes» do zero.
    const antes = vivo.sessao;
    if (antes) {
      if (antes.tipoMudou && navigator.audioSession) navigator.audioSession.type = antes.tipo;
      if (antes.metadataMudou && navigator.mediaSession) navigator.mediaSession.metadata = antes.metadata;
    }
    const ctx = vivo.ctx;
    Object.assign(vivo, { ctx: null, fonte: null, faixa: null, captura: null, reproducao: null, elemento: null, destino: null, sessao: null, encoder: null });
    if (ctx) await ctx.close();
  }

  /**
   * Abre o teste do microfone (F01): o áudio, se ainda não está aberto, e o
   * portão do teste com a régua dos controles. **Dentro do gesto**, como o
   * `ligar`. Pedir de novo fora da sala fecha o anterior e abre outro, que é o
   * que trocar de aparelho no meio do teste precisa, como no desktop.
   */
  async function abrirTeste({ microfone = null, saida: aparelhoDeSaida = null, supressao = true, abertura = 0 } = {}) {
    if (vivo.testando && !vivo.dentro) await fecharTeste();
    if (!vivo.ctx) {
      controles.supressao = supressao;
      // Fora da sala, a saída aberta só para o teste não fica de pé sem ele.
      try { await ligar({ microfone, saida: aparelhoDeSaida }); }
      catch (erro) { if (!vivo.dentro) await desligar(); throw erro; }
    }
    const comSupressao = vivo.supressaoAplicada ?? supressao;
    w.voz_teste_abrir(abertura, comSupressao ? 1 : 0);
    Object.assign(vivo, { testando: true, monitorando: false, falhaDoTeste: null });
  }

  /**
   * Fecha o teste. Fora da sala, **solta o microfone de verdade**: as faixas
   * param (`track.stop()`) e o navegador apaga o indicador. Idempotente.
   */
  async function fecharTeste() {
    if (!vivo.testando) return;
    Object.assign(vivo, { testando: false, monitorando: false });
    w.voz_teste_fechar();
    mandarAReproducao({ tipo: "esquecer", alca: ALCA_DO_MONITOR });
    if (!vivo.dentro) await desligar();
  }

  /** O que o teste tem a contar, na forma do desktop, ou `null` sem teste. */
  function estadoDoTeste() {
    if (!vivo.testando) return null;
    if (w.voz_teste_estado() !== 0) {
      falha("teste do microfone", saidaEmTexto());
      return null;
    }
    return { ...JSON.parse(saidaEmTexto()), monitorando: vivo.monitorando, falha: vivo.falhaDoTeste };
  }

  /** As contas desta página, do portão e da mistura. */
  async function lerContas() {
    let portao = null;
    if (vivo.dentro && w.voz_portao_contas() === 0) portao = JSON.parse(saidaEmTexto());
    let reproducao = null;
    if (vivo.reproducao) {
      const pedido = ++proximoPedido;
      reproducao = await new Promise((resolve) => {
        pedidosDeContas.set(pedido, resolve);
        mandarAReproducao({ tipo: "contas", pedido });
      });
    }
    return {
      pagina: {
        ...contas,
        falhas: [...contas.falhas],
        decodificadoresAbertos: vivo.decoders.size,
        /** Quadros dentro do codificador agora: o atraso dele, em quadros. */
        noCodificador: carimbos.size,
      },
      portao,
      reproducao,
      controles: { ...controles, ganhos: Object.fromEntries(controles.ganhos) },
      contexto: vivo.ctx ? vivo.ctx.state : null,
      faixa: vivo.faixa ? { pronta: vivo.faixa.readyState, muda: vivo.faixa.muted } : null,
    };
  }

  return {
    ligar,
    trocarSaida,
    calarMicrofone,
    entrar,
    reconectar,
    sair,
    desligar,
    contas: lerContas,
    /** Pede uma volta da medida da recepção; a resposta é o evento `recepcao`. */
    pedirARecepcao,
    /** Quantas vezes esta página estragou a voz que chegou (`contas.tropecosDaEscuta`). */
    tropecosDaEscuta: () => contas.tropecosDaEscuta,
    quemFala,
    /**
     * A voz num servidor cego (ADR 0076): `{ cifrar(opus) → bytes|null,
     * decifrar(carga) → bytes|null, soltar() }`, ou `null`. Vale até a saída.
     */
    cego(saidaCega) {
      vivo.cego?.soltar();
      vivo.cego = saidaCega ?? null;
    },
    /** A voz pela nuvem (N7): `{ enviarVoz(opus) → bool }`, ou `null` para voltar a quem hospeda. */
    nuvem(saidaDaNuvem) {
      vivo.nuvem = saidaDaNuvem ?? null;
    },
    chegouDaNuvem,
    faixaDaNuvem,
    /** A promessa do `.wasm` compilado no worklet (`false` se falhou). */
    reproducaoPronta: () => vivo.reproducaoPronta,
    abrirTeste,
    fecharTeste,
    estadoDoTeste,
    /** Ouvir o próprio microfone no teste. Começa desligado: realimenta. */
    monitorar(ligado) {
      vivo.monitorando = Boolean(ligado) && vivo.testando;
    },
    mudo(sim) {
      controles.mudo = Boolean(sim);
    },
    isolar(sim) {
      controles.isolado = Boolean(sim);
      mandarAReproducao({ tipo: "isolado", isolado: controles.isolado });
    },
    modo(byte) {
      controles.modo = byte;
      if (vivo.dentro) w.voz_modo(byte);
    },
    tecla(segurando) {
      controles.tecla = Boolean(segurando);
      if (vivo.dentro) w.voz_tecla(controles.tecla ? 1 : 0);
    },
    /** A sensibilidade em milésimos de dBFS; zero é o padrão. */
    regua(milesimos) {
      controles.abertura = milesimos;
      if (vivo.dentro) aplicarRegua();
    },
    ganho(alca, ganho) {
      controles.ganhos.set(alca, ganho);
      mandarAReproducao({ tipo: "ganho", alca, ganho });
    },
    /** Um quadro de som da tela `tela` (o Opus), para a mistura. */
    somDaTela: tocarATela,
    esquecerOSomDaTela,
    /** O volume do som da tela, de 0 a 4; 1 é o de origem. */
    volumeDaTela(volume) {
      somDaTela.volume = Math.min(4, Math.max(0, Number(volume) || 0));
      if (somDaTela.tela !== null) aplicarOGanhoDaTela();
    },
    calarATela(calada) {
      somDaTela.calada = Boolean(calada);
      if (somDaTela.tela !== null) aplicarOGanhoDaTela();
    },
    /** O que o `som_da_tela` do desktop devolve, e quantos quadros tocaram. */
    estadoDoSomDaTela: () => ({ volume: somDaTela.volume, calada: somDaTela.calada, tela: somDaTela.tela, quadros: somDaTela.quadros }),
  };
}
