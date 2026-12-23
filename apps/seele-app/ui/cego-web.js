// **A página num servidor cego** (ADR 0076): o chaveiro, a cifra do texto,
// dos anexos e da mídia, e a chave de envelope desta página.
//
// O `seele_web.wasm` da página não leva cripto (o teto dele): o `Room` guarda
// a mensagem cega trancada, e quem a abre é o `seele_web_cego.wasm` (a feature
// `cego` do `seele-web-cifra`), uma instância por sessão. Este arquivo só move
// JSON e bytes entre os dois:
//
// - **As `Cego*` do servidor** chegam pelo `aoDobrar` da sessão, numa fila,
//   até o chaveiro abrir; o que ele responde vai ao fio pelo `cego_mandar` (só
//   as mensagens cegas passam), e o espelho dele ao retrato pelo
//   `cego_chaves`.
// - **As trancadas** saem do `Room` (`cego_trancadas`), abrem no chaveiro e
//   voltam abertas (`cego_abertas`). «Ainda sem a chave» não quebra nada: a
//   mensagem fica trancada, e abre sozinha quando a chave chegar.
// - **O envio**: num servidor cego, o `send_message`, a edição, o reenvio e o
//   anexo levam o `cifrado` que daqui sai, e o `.wasm` da página recusa sem
//   ele. O claro nunca vai ao fio.
// - **A mídia**: a carga do codec (o Opus, o H.264) é cifrada com o rodapé
//   cego entre o codificador e o empacotamento, com um remetente por fonte
//   (`CegoPedirRemetente`), e decifrada antes do decodificador.
//
// **A chave de envelope** (X25519, uma por servidor) nasce aqui na primeira
// entrada num servidor e fica no registro dele, no banco da identidade,
// cifrada por uma chave AES-GCM do WebCrypto que não se exporta. O segredo do
// convite (`cego=` do link) vai só ao `Abrir` do chaveiro.

"use strict";

/** O quarto `.wasm` da página (`cargo xtask pacote-web`). */
const ARQUIVO_DO_WASM_DO_CEGO = "seele_web_cego.wasm";

/** O tamanho de um bloco de anexo em claro (`seele_proto::cego::BLOCO_DO_ANEXO`). */
const BLOCO_DO_ANEXO_CEGO = 64 * 1024;

/** Os tipos de fonte de mídia, pelo número da fronteira (`seele_web_cifra::cifra::tipo_de`). */
const MIDIA_CEGA = Object.freeze({ Voz: 0, Tela: 1, Camera: 2, SomDaTela: 3 });

/** As mensagens do servidor que mexem nas mensagens: depois delas, as trancadas são lidas de novo. */
const MUDA_AS_MENSAGENS_CEGAS = /Message|Histor|Channel/;

let moduloDoCego = null;

/** O módulo do `.wasm` do cego, baixado e compilado uma vez (a falha tenta de novo na próxima). */
function compilarOCego() {
  if (!moduloDoCego) {
    moduloDoCego = fetch(ARQUIVO_DO_WASM_DO_CEGO)
      .then((resposta) => {
        if (!resposta.ok) throw new Error(`${ARQUIVO_DO_WASM_DO_CEGO}: ${resposta.status}`);
        return resposta.arrayBuffer();
      })
      .then((bytes) => WebAssembly.compile(bytes));
    moduloDoCego.catch(() => { moduloDoCego = null; });
  }
  return moduloDoCego;
}

/**
 * **Uma instância do chaveiro**: cada uma tem o próprio (o `thread_local` do
 * `.wasm`), e uma sessão tem a sua. O acaso é semeado pelo
 * `crypto.getRandomValues` antes de cada operação que sorteia.
 */
async function cegoNovoDaPagina() {
  const w = (await WebAssembly.instantiate(await compilarOCego(), {})).exports;
  if (typeof w.cego_operar !== "function") throw new Error("pagina-antiga: o .wasm do cego não tem o cego_operar");
  const saida = () => new Uint8Array(w.memory.buffer, w.saida_ptr(), w.saida_len()).slice();
  const textoDaSaida = () => new TextDecoder().decode(saida());
  const comBytes = (bytes, f) => {
    const p = w.alocar(bytes.length);
    new Uint8Array(w.memory.buffer).set(bytes, p);
    try {
      return f(p, bytes.length);
    } finally {
      w.liberar(p, bytes.length);
    }
  };
  const semear = () => comBytes(crypto.getRandomValues(new Uint8Array(32)), (p, n) => w.cego_acaso(p, n));
  const juntar = (partes) => {
    const total = partes.reduce((soma, parte) => soma + parte.length, 0);
    const junto = new Uint8Array(total);
    let onde = 0;
    for (const parte of partes) {
      junto.set(parte, onde);
      onde += parte.length;
    }
    return junto;
  };
  return {
    /** Um pedido ao chaveiro (`seele_web_cifra::cego::Pedido`), e a resposta em JSON. */
    operar(pedido) {
      semear();
      comBytes(new TextEncoder().encode(JSON.stringify(pedido)), (p, n) => w.cego_operar(p, n));
      return JSON.parse(textoDaSaida());
    },
    /** O arquivo inteiro cifrado (o cabeçalho e os blocos), com a chave atual. */
    anexoCifrado(claro) {
      semear();
      const alca = w.cego_anexo_novo();
      if (!alca) throw textoDaSaida();
      const partes = [saida()];
      let de = 0;
      do {
        const ate = Math.min(de + BLOCO_DO_ANEXO_CEGO, claro.length);
        const ultimo = ate >= claro.length ? 1 : 0;
        const codigo = comBytes(claro.subarray(de, ate), (p, n) => w.cego_anexo_bloco(alca, p, n, ultimo));
        if (codigo !== 0) throw textoDaSaida();
        partes.push(saida());
        de = ate;
      } while (de < claro.length);
      return juntar(partes);
    },
    /** O arquivo cego decifrado; lança se não abre. */
    anexoDecifrado(cifrado) {
      if (comBytes(cifrado, (p, n) => w.cego_anexo_decifrar(p, n)) !== 0) throw textoDaSaida();
      return saida();
    },
    /** Um cifrador de mídia para uma fonte que abre: a alça, ou lança. */
    midiaCifrador(remetente, tipo) {
      semear();
      const alca = w.cego_midia_cifrador(remetente >>> 0, tipo);
      if (!alca) throw textoDaSaida();
      return alca;
    },
    midiaSoltar(alca) {
      w.cego_midia_soltar(alca);
    },
    /** A carga do codec cifrada com o rodapé cego, ou `null` (sem a chave, por exemplo). */
    midiaCifrar(alca, carga) {
      return comBytes(carga, (p, n) => w.cego_midia_cifrar(alca, p, n)) === 0 ? saida() : null;
    },
    /** `{ remetente, carga }` de um quadro cego, ou `null` quando não abre. */
    midiaDecifrar(tipo, quadro) {
      if (comBytes(quadro, (p, n) => w.cego_midia_decifrar(tipo, p, n)) !== 0) return null;
      const lido = saida();
      if (lido.length < 4) return null;
      const remetente = new DataView(lido.buffer, lido.byteOffset, 4).getUint32(0, true);
      return { remetente, carga: lido.subarray(4) };
    },
  };
}

const hexDoCego = (bytes) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesDoHexDoCego = (hex) => Uint8Array.from(String(hex).match(/../g) ?? [], (par) => parseInt(par, 16));

/**
 * **Uma chave de envelope nova**, para o registro de um servidor: os 32 bytes
 * cifrados por uma AES-GCM do WebCrypto que não se exporta, a pública, e o
 * que a identidade assina (`cego::o_que_se_assina`, que o `.wasm` diz).
 */
async function nascerOEnvelopeWeb() {
  const cego = await cegoNovoDaPagina();
  const nova = cego.operar("ChaveNova");
  if (!nova || nova.erro) throw new Error(`a chave de envelope não nasceu: ${nova?.erro}`);
  const aes = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const claro = bytesDoHexDoCego(nova.chave);
  const cifrado = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, aes, claro));
  claro.fill(0);
  return { aes, iv, cifrado, publica: nova.publica, assinar: nova.assinar };
}

/**
 * **A chave de envelope da conta** (ADR 0076): derivada da semente da
 * identidade da conta, como o app nativo deriva a dele
 * (`seele_core::cego::chave_de_envelope`). Com a conta aberta a página entra
 * com a chave da conta, e o servidor a vê como a MESMA pessoa do app: o
 * material do `Hello` tem de ser o mesmo, senão o servidor troca o material
 * dela pelo desta página e continua entregando os envelopes da chave do grupo
 * selados para a do app, que aqui não abrem (a página fica sem a chave: as
 * mensagens trancadas, a voz, a tela e a câmera sem cifra). Mesma forma do
 * [`nascerOEnvelopeWeb`]; os bytes da semente não ficam aqui.
 */
async function envelopeDaSementeWeb(semente) {
  const cego = await cegoNovoDaPagina();
  const derivada = cego.operar({ ChaveDaSemente: { semente: hexDoCego(semente) } });
  if (!derivada || derivada.erro) throw new Error(`a chave de envelope da conta não nasceu: ${derivada?.erro}`);
  const aes = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const claro = bytesDoHexDoCego(derivada.chave);
  const cifrado = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, aes, claro));
  claro.fill(0);
  return { aes, iv, cifrado, publica: derivada.publica, assinar: derivada.assinar };
}

/** Se o envelope guardado tem a forma que esta página escreve. */
function envelopeValeWeb(envelope) {
  return Boolean(envelope && envelope.aes && envelope.iv && envelope.cifrado
    && typeof envelope.publica === "string" && typeof envelope.assinar === "string");
}

/** A chave de envelope em hex, só para o `Abrir` do chaveiro. */
async function chaveDoEnvelopeWeb(envelope) {
  const claro = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: envelope.iv }, envelope.aes, envelope.cifrado));
  const hex = hexDoCego(claro);
  claro.fill(0);
  return hex;
}

/**
 * O `envelope` do pedido da ligação: a pública e a assinatura da identidade
 * desta entrada (a da página, ou a da conta) sobre o que o `.wasm` mandou
 * assinar. O `seele_web.wasm` monta o `material_e2ee` do `Hello` com eles.
 */
async function envelopeDoPedidoWeb(envelope, chave) {
  if (!envelopeValeWeb(envelope) || !chave?.privateKey) return null;
  const assinatura = new Uint8Array(await crypto.subtle.sign({ name: "Ed25519" }, chave.privateKey, bytesDoHexDoCego(envelope.assinar)));
  return { publica: envelope.publica, assinatura: hexDoCego(assinatura) };
}

/**
 * **O chaveiro de uma sessão.**
 *
 * - `sessao`: a da `sessao-web.js` (`atender`).
 * - `envelope`: o do registro do servidor (`nascerOEnvelopeWeb`), ou `null`:
 *   sem ele, a página entra e não recebe a chave (o registro diz).
 * - `chave`: o par Ed25519 da identidade desta entrada (WebCrypto), ou
 *   `null`. Com ele, o que esta página sela vai com um registro assinado (a
 *   lista de quem tem a chave, o 17); sem ele, sela sem registrar.
 * - `segredoCego`: o `cego=` do link, quando a entrada foi por um convite com
 *   a chave; vai ao `Abrir` e é esquecido aqui.
 * - `esperado`: a página já sabe que o servidor é cego (o link, ou a entrada
 *   de antes): o `.wasm` recusa o claro antes do `CegoEstado`.
 * - `aoSaberCego()`: o servidor disse que é cego (a ponte o lembra no registro).
 */
function criarOCegoDaSessao({ sessao, envelope = null, chave: identidade = null, segredoCego = null, esperado = false, aoSaberCego = () => {}, emitir = () => {} }) {
  let cego = null;
  let carregando = null;
  let aberto = false;
  /** Se a chave do grupo está aqui. */
  let comAChave = false;
  let ativo = Boolean(esperado);
  let fechado = false;
  let bombeando = false;
  let aberturaMarcada = false;
  let convite = segredoCego ?? null;
  const fila = [];
  /** Quem espera um `CegoRemetente`, na ordem dos pedidos. */
  const remetentes = [];
  /** Os segredos dos convites pedidos, na ordem: o token chega depois. */
  const convitesPedidos = [];
  /** O claro de cada envio, pela chave do cliente: o reenvio cifra de novo. */
  const enviados = new Map();
  const contas = { recebidas: 0, abertas: 0, naoAbriram: 0, semEnvelope: 0, midiaSemChave: 0, midiaNaoAbriu: 0 };

  const atender = (comando, args = {}) => {
    const feito = sessao.atender(comando, args);
    if (!feito || "erro" in feito) throw feito?.erro ?? "NotConnected";
    return feito.resposta;
  };

  if (ativo) {
    try {
      atender("cego_esperar");
    } catch (falha) {
      console.warn("cego: a espera do servidor cego não entrou:", falha);
    }
  }

  function carregar() {
    if (!carregando) {
      carregando = cegoNovoDaPagina().then((novo) => { cego = novo; });
      carregando.catch((falha) => {
        carregando = null;
        console.warn("cego: o .wasm do cego não carregou; as mensagens ficam trancadas:", falha);
      });
    }
    return carregando;
  }

  /** Abre o chaveiro quando há `eu` (depois da `Session`) e a chave de envelope. */
  async function abrir() {
    if (aberto) return true;
    const eu = atender("cego_trancadas").eu;
    if (eu == null) return false;
    if (!envelopeValeWeb(envelope)) {
      if (contas.semEnvelope++ === 0) {
        console.warn("cego: esta entrada não tem chave de envelope; a página não recebe a chave do grupo");
      }
      return false;
    }
    const chave = await chaveDoEnvelopeWeb(envelope);
    if (fechado) return false;
    const quem = await quemRegistra();
    if (fechado) return false;
    const resposta = cego.operar({ Abrir: { eu, chave, convite, ...quem } });
    convite = null;
    if (resposta.erro) {
      console.warn("cego: o chaveiro não abriu:", resposta.erro);
      return false;
    }
    aberto = true;
    espelhar(resposta, false);
    return true;
  }

  /**
   * A identidade e o material desta entrada, em hex, para o chaveiro
   * registrar o que selar; `{}` sem a identidade (sela sem registrar).
   */
  async function quemRegistra() {
    if (!identidade?.privateKey || !identidade?.publicKey) return {};
    try {
      const assinado = await envelopeDoPedidoWeb(envelope, identidade);
      if (!assinado) return {};
      const publica = new Uint8Array(await crypto.subtle.exportKey("raw", identidade.publicKey));
      return { identidade: hexDoCego(publica), material: `01${assinado.publica}${assinado.assinatura}` };
    } catch (falha) {
      console.warn("cego: sem a identidade para registrar o que esta página sela:", falha);
      return {};
    }
  }

  /** Os registros que o chaveiro pediu, assinados pela identidade (WebCrypto). */
  async function registrar(porAssinar) {
    if (!porAssinar?.length || !identidade?.privateKey) return;
    const registros = [];
    for (const { registro, assinar } of porAssinar) {
      const assinatura = new Uint8Array(await crypto.subtle.sign({ name: "Ed25519" }, identidade.privateKey, bytesDoHexDoCego(assinar)));
      registros.push({ ...registro, assinatura: Array.from(assinatura) });
    }
    if (fechado) return;
    const feito = cego.operar({ Registrar: { registros } });
    if (feito.erro) {
      console.warn("cego: os registros não saíram:", feito.erro);
      return;
    }
    for (const enviar of feito.enviar ?? []) atender("cego_mandar", { mensagem: enviar });
    espelharALista(feito.lista);
  }

  /** A lista conferida no retrato (`Room::lista_do_chaveiro`). */
  function espelharALista(lista) {
    atender("cego_lista", { lista: lista ?? null });
  }

  /** Os nomes que o `Room` conhece e a hora: vão nos registros. */
  function darOsNomes() {
    try {
      cego.operar({ Nomes: { nomes: atender("cego_nomes"), agora: Math.floor(Date.now() / 1000) } });
    } catch (falha) {
      console.warn("cego: os nomes não chegaram ao chaveiro:", falha);
    }
  }

  /** O espelho do chaveiro no retrato (`Room::chaves_do_chaveiro`). */
  function espelhar(estado, criouAPrimeira) {
    comAChave = Boolean(estado.tem_a_chave);
    atender("cego_chaves", {
      tem_a_chave: Boolean(estado.tem_a_chave),
      epoca: estado.epoca ?? 0,
      epocas: estado.epocas ?? [],
      criou_a_primeira: Boolean(criouAPrimeira),
    });
  }

  /** Leva a fila ao chaveiro, uma mensagem de cada vez e na ordem. */
  async function bombear() {
    if (bombeando || fechado) return;
    bombeando = true;
    try {
      if (!cego) await carregar();
      if (!cego || fechado || !(await abrir())) return;
      if (fila.length) darOsNomes();
      while (fila.length && !fechado) {
        const mensagem = fila.shift();
        const recebido = cego.operar({ Receber: mensagem });
        contas.recebidas += 1;
        if (recebido.nao_e_cega) continue;
        if (recebido.erro) {
          console.warn("cego: o chaveiro não leu uma mensagem cega:", recebido.erro);
          continue;
        }
        for (const enviar of recebido.enviar ?? []) atender("cego_mandar", { mensagem: enviar });
        espelhar(recebido, recebido.criou_a_primeira);
        if ("lista" in recebido) espelharALista(recebido.lista);
        await registrar(recebido.por_assinar);
        if (recebido.remetente != null) remetentes.shift()?.resolver(recebido.remetente);
        // O convite com a chave que esta página pediu: a tela monta o link
        // (`link_do_convite_cego`), como no app.
        if (recebido.convite_criado != null) {
          emitir({ ConviteCegoCriado: { token: recebido.convite_criado, segredo: convitesPedidos.shift() ?? null } });
        }
        if (recebido.chaves_novas) abrirAsTrancadas();
      }
      abrirAsTrancadas();
    } catch (falha) {
      console.warn("cego: o chaveiro parou:", falha);
    } finally {
      bombeando = false;
    }
    // O que chegou enquanto o chaveiro trabalhava.
    if (fila.length && aberto && !fechado) bombear();
  }

  /** As trancadas que o chaveiro abre voltam ao `Room`; as outras ficam. */
  function abrirAsTrancadas() {
    if (!aberto || !cego || fechado) return;
    let lidas;
    try {
      lidas = atender("cego_trancadas");
    } catch {
      return;
    }
    if (!lidas.trancadas?.length) return;
    const aberturas = cego.operar({ AbrirTrancadas: lidas.trancadas });
    const abertas = aberturas.abertas ?? [];
    const naoAbriram = aberturas.nao_abriram ?? [];
    if (!abertas.length && !naoAbriram.length) return;
    contas.abertas += abertas.length;
    contas.naoAbriram += naoAbriram.length;
    atender("cego_abertas", { abertas, nao_abriram: naoAbriram });
  }

  function marcarAAbertura() {
    if (aberturaMarcada) return;
    aberturaMarcada = true;
    queueMicrotask(() => {
      aberturaMarcada = false;
      abrirAsTrancadas();
    });
  }

  /** O corpo cego de um texto (e do anexo real); lança `AindaSemAChave` sem a chave. */
  function cifrar(canal, texto, anexo = null) {
    if (!aberto || !cego) throw "AindaSemAChave";
    const feito = cego.operar({ Cifrar: { canal: Number(canal), texto, anexo } });
    if (feito.erro === "SemChave") throw "AindaSemAChave";
    if (feito.erro || typeof feito.corpo !== "string") throw feito.erro ?? "ServidorCego";
    return feito.corpo;
  }

  return {
    contas,
    /** Se o envio desta sessão tem de sair cifrado. */
    ativo: () => ativo,
    /** Se o chaveiro já abriu. */
    aberto: () => aberto,
    /** Se a chave do grupo está aqui, como o chaveiro disse por último. */
    temAChave: () => comAChave,
    /** Cada mensagem dobrada da sessão: as cegas à fila, e as de mensagem às trancadas. */
    aoDobrar(mensagem) {
      if (fechado || !mensagem) return;
      const nome = typeof mensagem === "string" ? mensagem : Object.keys(mensagem)[0] ?? "";
      if (nome.startsWith("Cego")) {
        if (nome === "CegoEstado" && !ativo) {
          ativo = true;
          aoSaberCego();
        }
        fila.push(mensagem);
        bombear();
      } else if (ativo && MUDA_AS_MENSAGENS_CEGAS.test(nome)) {
        if (aberto) marcarAAbertura();
        else if (!bombeando) bombear();
      }
    },
    cifrar,
    /**
     * O `cifrado` de um comando de envio (`send_message`, `editar_mensagem`,
     * `reenviar_mensagem`), ou `null` quando não há o que cifrar (o reenvio de
     * um claro que esta página não guarda, que o `.wasm` recusa).
     */
    cifradoDoComando(comando, args) {
      if (comando === "send_message") return cifrar(args.channel, String(args.body ?? "").trim());
      if (comando === "editar_mensagem") {
        const canal = atender("cego_canal_de", { message: args.message });
        if (canal == null) throw "UnknownMessage";
        return cifrar(canal, String(args.body ?? "").trim());
      }
      if (comando === "reenviar_mensagem") {
        const guardado = enviados.get(String(args.clientMessageId ?? ""));
        return guardado ? cifrar(guardado.canal, guardado.texto) : null;
      }
      return null;
    },
    /** Guarda o claro de um envio, pela chave que o `send_message` devolveu. */
    lembrarOEnvio(chave, args) {
      if (typeof chave === "string") enviados.set(chave, { canal: args.channel, texto: String(args.body ?? "").trim() });
    },
    anexoCifrado: (claro) => {
      if (!aberto || !cego) throw "AindaSemAChave";
      return cego.anexoCifrado(claro);
    },
    anexoDecifrado: (cifrado) => {
      if (!cego) throw "AindaSemAChave";
      return cego.anexoDecifrado(cifrado);
    },
    /**
     * **Uma fonte de mídia que abre** (a voz, a tela, a câmera, o som da
     * tela): pede um remetente ao servidor e devolve `{ cifrar(carga) →
     * bytes|null, soltar() }`, ou `null` se a sessão acabou antes.
     */
    async fonteDeMidia(tipo) {
      const remetente = await new Promise((resolver, rejeitar) => {
        remetentes.push({ resolver, rejeitar });
        try {
          atender("cego_mandar", { mensagem: "CegoPedirRemetente" });
        } catch (falha) {
          remetentes.pop();
          rejeitar(falha);
        }
      });
      if (fechado || !cego) return null;
      const alca = cego.midiaCifrador(remetente, tipo);
      return {
        remetente,
        cifrar: (carga) => {
          const cifrado = cego && !fechado ? cego.midiaCifrar(alca, carga) : null;
          if (!cifrado) contas.midiaSemChave += 1;
          return cifrado;
        },
        soltar: () => cego?.midiaSoltar(alca),
      };
    },
    /**
     * Uma carga de mídia que chegou: a do codec, ou `null` quando não abre
     * (sem a chave, ou estragada). A carga de até 2 bytes é a voz calada.
     */
    decifrarMidia(tipo, quadro) {
      if (!cego || !aberto) return null;
      const aberta = cego.midiaDecifrar(tipo, quadro);
      if (!aberta) {
        contas.midiaNaoAbriu += 1;
        return null;
      }
      return aberta.carga;
    },
    /** Um convite com a chave: o segredo do `cego=` do link, e o pedido já vai ao servidor. */
    criarConvite(observacao = "", entraDireto = false) {
      if (!aberto || !cego) throw "AindaSemAChave";
      const feito = cego.operar({ Convite: { observacao: String(observacao), entra_direto: Boolean(entraDireto) } });
      if (feito.erro) throw feito.erro;
      // O `Convite` devolve **um** pedido em `enviar` (o `CegoCriarConvite`),
      // e não a lista do `Receber`: percorrê-lo como lista quebrava o convite
      // com a chave na página (`object is not iterable`).
      if (feito.enviar) atender("cego_mandar", { mensagem: feito.enviar });
      convitesPedidos.push(feito.segredo);
      return feito.segredo;
    },
    /** A sessão acabou: o chaveiro (e a chave do grupo) some com ela. */
    fechar() {
      if (fechado) return;
      fechado = true;
      for (const quem of remetentes.splice(0)) quem.rejeitar("NotConnected");
      convitesPedidos.length = 0;
      enviados.clear();
      try {
        cego?.operar("Fechar");
      } catch {
        // A instância some de qualquer jeito.
      }
      cego = null;
    },
  };
}

/**
 * **A voz da página num servidor cego**: a saída que a `voz-web.js` usa
 * (`voz.cego`). O remetente chega depois de um pedido ao servidor; até lá,
 * nada sai.
 */
function vozCegaDaSessao(cego) {
  let fonte = null;
  let solta = false;
  cego.fonteDeMidia(MIDIA_CEGA.Voz)
    .then((nova) => {
      if (solta) nova?.soltar();
      else fonte = nova;
    })
    .catch((falha) => console.warn("cego: a voz não ganhou remetente; ela não sai:", falha));
  return {
    cifrar: (opus) => (fonte ? fonte.cifrar(opus) : null),
    decifrar: (carga) => cego.decifrarMidia(MIDIA_CEGA.Voz, carga),
    soltar: () => {
      solta = true;
      fonte?.soltar();
      fonte = null;
    },
  };
}

const bytesDoBase64DoCego = (texto) => Uint8Array.from(atob(texto), (c) => c.charCodeAt(0));
function base64DoCego(bytes) {
  let binario = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binario += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binario);
}

/**
 * Um evento de tela que chegou por um servidor cego: o `ScreenFrame` com a
 * imagem decifrada, ou `null` quando ela não abre (e não vai ao palco). Os
 * outros eventos passam como vieram.
 */
function telaCegaAoLer(cego, evento) {
  const quadro = evento && evento.ScreenFrame;
  if (!quadro) return evento;
  const carga = cego.decifrarMidia(MIDIA_CEGA.Tela, bytesDoBase64DoCego(quadro.data));
  return carga ? { ScreenFrame: { ...quadro, data: base64DoCego(carga) } } : null;
}

/** O som de uma tela por um servidor cego: o Opus, ou `null` (não abriu, ou a voz calada). */
function somCegoAoLer(cego, opus) {
  const carga = cego.decifrarMidia(MIDIA_CEGA.SomDaTela, Uint8Array.from(opus));
  return carga && carga.length > 2 ? carga : null;
}
