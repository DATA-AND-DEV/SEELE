// A identidade do navegador, o link e o convite (Tarefa 3.4 da F4): o que a
// tela «ENTRAR EM <servidor>?» lê e as ações dela.
//
// # O que a tela vê, e o que ela não vê
//
// O comportamento é daqui, e o desenho é da F8 (a interface aprovada pela
// orquestradora em 09/10). A tela lê um objeto (`ler()`) e chama ações; ela
// não toca em chave, em hash nem no fragmento, e **não vê o token**.
//
// # O segredo da tentativa
//
// O token do convite (e o link inteiro, que o carrega) vive só em `segredos`,
// na memória da tentativa. Ele vai ao `conectar` e a nenhum outro lugar: nem ao
// armazenamento da origem, nem ao console, nem à tela. É esquecido ao entrar,
// no `agoraNao()` e em todo desfecho que encerra a tentativa. O
// `apelido-tomado`, o `mods-a-aceitar`, o `sem-rede`, o `segredo-recusado` e as
// recusas que passam (`RECUSAS_QUE_PASSAM`) não a encerram: o convite não foi
// gasto, e a volta precisa dele. É o contrato do lote R da F5
// (`a_credencial_da_tentativa_so_vai_ao_connect_e_morre_com_a_pergunta`, em
// `tests/frontend.rs`), e cada linha daqui que o toca está na lista dele.
//
// # O fragmento
//
// Lido e apagado com `history.replaceState` **na carga**, antes de qualquer
// gesto: o link não fica na barra, no histórico nem num favorito. Até a página
// pedir, ele fica em `linkDaCarga`, que o entrega uma vez.
//
// # Quem conecta, e quem cria
//
// A sessão pelo navegador (Tarefa 2.6), pelo `connect` da ponte
// (`conectarPelaPonte`). Quem cria a identidade passa o `conectar(alvo,
// apelido, credencial)`, que resolve como o `connect` do desktop e recusa com o
// `ConnectionError` dele; a bancada passa um servidor de mentira.
//
// **A página tem uma identidade só**, a de `identidadeDaPagina()` (decidido
// pela orquestradora em 10/10). Ela mesma abre o link da carga, e a casca nunca
// toca no token do fragmento: a casca lê o `ler()`, chama as ações e usa o
// `abrir(texto)` no COLAR UM LINK. Depois do `{ ok: true, resposta }`, quem
// desenha a sessão é a tela, pelo `depoisDeConectar` do `tela-boot.js`: a
// identidade não chama a casca, e roda sem ela.
//
// # Uma tentativa por vez
//
// Cada ação que espera (o banco, o `persist()`, a chave, o servidor) guarda a
// `vez` em que começou e confere na volta. Outro link aberto no meio é outra
// tentativa, e a continuação da velha não toca nela: nem na chave, nem no
// token, nem no aceite de MODs, e resolve `sem-tentativa`. A entrada velha que
// o servidor aceitou fica guardada com a chave dela (o servidor já a conhece) e
// é solta pelo `soltar`, como o `largarAEntrada` do desktop (o E54 da F5).
//
// # No desktop, nada
//
// Carregado nas duas cascas, no desktop só declara: o fragmento não é lido, e
// ninguém cria a identidade.

/** O banco desta origem: um servidor por impressão, com a chave dela. */
const BANCO_DA_IDENTIDADE = Object.freeze({ nome: "seele-identidade", versao: 1, servidores: "servidores" });

/** O sim aos MODs de cada servidor, pela impressão (`aceitarOsMods`). */
const CHAVE_DOS_ACEITES_DE_MODS = "seele.aceites-de-mods";

/**
 * Os erros de rede: a tentativa segue, porque o convite não foi gasto. O
 * `NatNaoAbriu` (o caminho direto que não abriu) e o `Timeout` (o enlace que
 * caiu no aperto) também são rede: encerrá-los apagava o link aberto, e o
 * CONECTAR seguinte caía na frase do endereço sem link (relato do dono, 29/11).
 */
const SEM_REDE = Object.freeze(["Unreachable", "UnresolvableHost", "HandshakeTimeout", "SemResposta", "LinkLost", "NatNaoAbriu", "Timeout"]);

/**
 * **As recusas que passam**: o servidor recusou antes de gastar o convite, e
 * tentar de novo pelo mesmo link pode entrar. Lotado, em manutenção, desligando
 * ou com o limite estourado passa com o tempo; a pessoa que cancelou, ou que
 * já está neste servidor noutra sessão, volta pelo mesmo link. A tentativa
 * segue, com a frase do motivo.
 *
 * O que fica de fora encerra de propósito: a conexão segura que não se
 * verificou e as chaves que não conferem (quem atendeu pode não ser o servidor
 * do link), o link vencido, a recusa de quem hospeda, o banimento, a versão que
 * não conversa e o que esta página não sabe nomear.
 */
const RECUSAS_QUE_PASSAM = Object.freeze([
  "ServerFull", "ScheduledMaintenance", "ServerShuttingDown", "RateLimited", "Cancelada", "AlreadyConnected",
]);

let linkDaCarga = lerEApagarOFragmento();

// Uma navegação só pelo fragmento reutiliza o documento. Apagamos a
// credencial antes de qualquer espera, tal como na carga, e só a identidade
// recebe o link. O evento para as cascas não carrega o fragmento nem conecta.
let vezDoFragmento = 0;
if (PONTE_NO_LUGAR_DO_TAURI) window.addEventListener("hashchange", async () => {
  const link = lerEApagarOFragmento();
  if (!link) return;
  const minha = ++vezDoFragmento;
  linkDaCarga = null;
  try {
    const identidade = await identidadeDaPagina();
    if (minha !== vezDoFragmento) return;
    await identidade.abrir(link);
    if (minha !== vezDoFragmento) return;
    document.dispatchEvent(new Event("seele:link-do-navegador"));
  } catch (falha) {
    console.warn("identidade: não foi possível abrir o link recebido:", falha);
  }
});

/** O pedido de instalação que o navegador oferece (Android), guardado para o `instalar()`. */
let pedidoDeInstalar = null;
if (PONTE_NO_LUGAR_DO_TAURI) {
  window.addEventListener("beforeinstallprompt", (evento) => {
    evento.preventDefault();
    pedidoDeInstalar = evento;
  });
}

function lerEApagarOFragmento() {
  if (!PONTE_NO_LUGAR_DO_TAURI) return null;
  const { hash, href } = window.location;
  if (hash.length <= 1) return null;
  // Convites pessoais têm identidade e aceite próprios. O consumidor da
  // chamada apaga este fragmento antes de esperar a rede; não é um servidor.
  if (hash.startsWith("#chamada/")) return null;
  history.replaceState(history.state, "", href.slice(0, href.length - hash.length));
  return href;
}

/** O link que a página trouxe, entregue uma vez e esquecido aqui. */
function tomarOLinkDaCarga() {
  const link = linkDaCarga;
  linkDaCarga = null;
  return link;
}

/**
 * A entrada pela sessão do navegador: o `connect` da ponte, com o alvo inteiro
 * (o endereço, a impressão, o bilhete e a chave). Até a 2.6, a ponte responde
 * `AindaNaoNoNavegador`, e o `entrar` resolve `recusado` com essa razão.
 */
function conectarPelaPonte(alvo, apelido, credencial, preparacao) {
  return invocarNaPonte("connect", { alvo, nickname: apelido, joinSecret: credencial, preparacao });
}

/**
 * Solta a sessão de uma entrada que outra tentativa substituiu: o
 * `soltar_a_entrada` da ponte, pela geração que o `connect` devolveu, como o
 * `largarAEntrada` do `tela-boot.js`.
 */
function soltarPelaPonte(resposta) {
  return invocarNaPonte("soltar_a_entrada", { geracao: resposta?.geracao });
}

let identidadePrometida = null;

/**
 * A identidade desta página, uma só, com o link da carga já aberto. Uma carga
 * que falhou não fica guardada: o pedido seguinte tenta de novo, e o link da
 * carga só é tomado depois de o `.wasm` chegar.
 */
function identidadeDaPagina() {
  if (!identidadePrometida) {
    identidadePrometida = carregarOWasmDaPagina().then(async ({ instancia }) => {
      const identidade = criarIdentidadeDoNavegador({
        analisar: analisadorDaIdentidade(instancia.exports),
        conectar: conectarPelaPonte,
        confere: conferidorDoWasm(instancia.exports),
      });
      const daCarga = tomarOLinkDaCarga();
      if (daCarga !== null) await identidade.abrir(daCarga);
      return identidade;
    });
    identidadePrometida.catch(() => {
      identidadePrometida = null;
    });
  }
  return identidadePrometida;
}

/** O link lido pelo `.wasm` com as regras da página (`analisar_link`). */
function analisadorDoWasm(w) {
  return (texto) => {
    const bytes = new TextEncoder().encode(texto);
    const p = w.alocar(bytes.length);
    new Uint8Array(w.memory.buffer).set(bytes, p);
    try {
      w.analisar_link(p, bytes.length);
    } finally {
      w.liberar(p, bytes.length);
    }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(w.memory.buffer, w.saida_ptr(), w.saida_len()).slice()));
  };
}

/** Uma função de texto do `.wasm` da página, com o JSON da saída. */
function chamarOWasmComTexto(w, funcao, texto) {
  const bytes = new TextEncoder().encode(texto);
  const p = w.alocar(bytes.length);
  new Uint8Array(w.memory.buffer).set(bytes, p);
  try {
    funcao(p, bytes.length);
  } finally {
    w.liberar(p, bytes.length);
  }
  return JSON.parse(new TextDecoder().decode(new Uint8Array(w.memory.buffer, w.saida_ptr(), w.saida_len()).slice()));
}

/**
 * **O que a identidade abre**: o link do navegador (`analisar_link`), e também
 * o link curto `https://<origem>/#CÓDIGO…` e o código do servidor solto (ADR
 * 0069), lidos pelo `.wasm` (`link_curto_ler`, `entrada_ler`).
 *
 * O link curto vira um link sem endereço nem impressão: o alvo é o `#CÓDIGO`
 * (o do desktop), e `codigoDoServidor` diz à entrada que o servidor é achado
 * pelo ponto. Um link curto de outra linha (`desta_linha: false`) sai como o
 * `OutraLinha` do link completo; um que não abre, como
 * `{erro: "CodigoDoServidor", motivo}`, com o motivo do `.wasm`.
 */
function analisadorDaIdentidade(w) {
  const doLink = analisadorDoWasm(w);
  /** O código do servidor que o texto é, pelo `.wasm`: `null` quando não é. */
  const doCodigo = (escrito) => {
    const curto = chamarOWasmComTexto(w, w.link_curto_ler, escrito);
    if (curto.erro) return { erro: "CodigoDoServidor", motivo: curto.erro };
    if (curto.link_curto) return { lido: curto.link_curto };
    if (escrito.includes("://")) return null;
    const entrada = chamarOWasmComTexto(w, w.entrada_ler, escrito);
    if (entrada.CodigoDoServidorComErro) return { erro: "CodigoDoServidor", motivo: entrada.CodigoDoServidorComErro };
    return entrada.CodigoDoServidor ? { lido: entrada.CodigoDoServidor } : null;
  };
  return (texto) => {
    const escrito = String(texto ?? "").trim();
    // **Um `.wasm` de antes** (em cache) não tem a exportação do link curto:
    // o link completo segue como era, e o código só não é reconhecido.
    let doTexto = null;
    if (typeof w.link_curto_ler === "function") {
      try {
        doTexto = doCodigo(escrito);
      } catch (falha) {
        console.warn("identidade: o link curto não foi lido; segue como link do navegador:", falha);
      }
    }
    if (doTexto?.erro) return doTexto;
    const lido = doTexto?.lido ?? null;
    if (!lido) return doLink(escrito);
    if (lido.desta_linha === false) return { erro: "OutraLinha", versao: lido.versao ?? null };
    return {
      link: {
        alvo: `#${lido.codigo}`,
        alternativos: [],
        impressao: null,
        convite: lido.convite ?? null,
        // O segredo do convite com a chave (`cego=`, ADR 0076), como o do link
        // completo: vai só ao chaveiro. Sem ele, o convite curto de um
        // servidor cego entrava sem a chave (relato do dono, 05/12).
        cego: lido.cego ?? null,
        sala: lido.sala ?? null,
        versao: lido.versao ?? null,
        bilhete: null,
        codigoDoServidor: lido.codigo,
      },
    };
  };
}

/**
 * Onde a página chama o servidor de um código (ADR 0069): `{ ponto }`, o ponto
 * padrão do produto, o mesmo da ligação pelo código de uma pessoa
 * (`chamada::Configuracao::do_produto`, pelo `.wasm`). O sinal é o desse
 * ponto (`urlDoSinalDoPonto`). A bancada troca esta função pela do ponto local
 * dela, com `urlDoSinal`, como troca o `alvoDaSalaPessoalWeb`.
 */
async function pontoDoCodigoDoServidor() {
  return { ponto: (await operarPessoalWeb({ acao: "configuracao" })).ponto };
}

// ------------------------------------------------------------- o banco

const PRAZO_DO_BANCO_DA_IDENTIDADE_MS = 3_000;

/** O prazo inclui abrir e concluir a transação. Abortamos a escrita e fechamos
 * também um banco que só entregue onsuccess depois de cancelar. */
function noBanco(modo, fazer, { sinal } = {}) {
  return new Promise((resolve, reject) => {
    let banco = null;
    let transacao = null;
    let terminou = false;
    let relogio;
    const terminar = (falha, valor) => {
      if (terminou) return;
      terminou = true;
      clearTimeout(relogio);
      sinal?.removeEventListener("abort", cancelar);
      if (falha) {
        try { transacao?.abort(); } catch { /* já concluída */ }
      }
      banco?.close();
      if (falha) reject(valor); else resolve(valor);
    };
    const cancelar = () => terminar(true, sinal.reason ?? "Cancelada");
    if (sinal?.aborted) return cancelar();
    sinal?.addEventListener("abort", cancelar, { once: true });
    relogio = setTimeout(() => terminar(true, "ArmazenamentoIndisponivel"), PRAZO_DO_BANCO_DA_IDENTIDADE_MS);
    let abertura;
    try {
      abertura = indexedDB.open(BANCO_DA_IDENTIDADE.nome, BANCO_DA_IDENTIDADE.versao);
    } catch (falha) {
      terminar(true, falha);
      return;
    }
    abertura.onupgradeneeded = () => {
      if (terminou) { abertura.transaction.abort(); return; }
      abertura.result.createObjectStore(BANCO_DA_IDENTIDADE.servidores, { keyPath: "impressao" });
    };
    abertura.onerror = () => terminar(true, abertura.error);
    abertura.onsuccess = () => {
      banco = abertura.result;
      if (terminou) { banco.close(); return; }
      try {
        transacao = banco.transaction(BANCO_DA_IDENTIDADE.servidores, modo);
        const pedido = fazer(transacao.objectStore(BANCO_DA_IDENTIDADE.servidores));
        transacao.oncomplete = () => terminar(false, pedido.result);
        transacao.onerror = () => terminar(true, transacao.error);
        transacao.onabort = () => terminar(true, transacao.error);
      } catch (falha) {
        terminar(true, falha);
      }
    };
  });
}

/** O servidor que esta origem já conhece por esta impressão, com a chave dele. */
const servidorConhecido = (impressao, opcoes) => noBanco("readonly", (servidores) => servidores.get(impressao), opcoes);

/**
 * O servidor que esta origem já conhece por um código (ADR 0069): o banco é por
 * impressão, e o código só a diz depois de entrar. Guardado com o
 * `codigoDoServidor`, ele é achado por ele.
 */
async function servidorDoCodigo(codigo, confere, opcoes) {
  const todos = await noBanco("readonly", (servidores) => servidores.getAll(), opcoes);
  const registros = todos ?? [];
  // **O mesmo servidor guardado por um link completo** (revisão do B2): o
  // código confere a impressão dele, e a identidade é a mesma. Sem isso, a
  // entrada pelo código nasceria com outra chave e apagaria a guardada.
  return registros.find((registro) => registro.codigoDoServidor === codigo)
    ?? registros.find((registro) => typeof registro.impressao === "string" && confere(codigo, registro.impressao))
    ?? null;
}

/** O servidor conhecido de um link lido: pelo código, ou pela impressão. */
function conhecidoDoLido(lido, confere, opcoes) {
  return lido.codigoDoServidor
    ? servidorDoCodigo(lido.codigoDoServidor, confere, opcoes)
    : servidorConhecido(lido.impressao, opcoes);
}

/**
 * Se o código de um servidor confere uma impressão, pela conta do desktop no
 * `.wasm` (`codigo_do_servidor_confere`). Um `.wasm` de antes não a tem, e
 * nada confere: a entrada pelo código segue como a de um servidor novo.
 */
function conferidorDoWasm(w) {
  return (codigo, impressao) => {
    if (typeof w.codigo_do_servidor_confere !== "function") return false;
    try {
      return chamarOWasmComTexto(w, w.codigo_do_servidor_confere, JSON.stringify({ codigo_do_servidor: codigo, impressao })).confere === true;
    } catch {
      return false;
    }
  };
}

const guardarOServidor = (registro, opcoes) => noBanco("readwrite", (servidores) => servidores.put(registro), opcoes);

/** Uma entrada aceita depois de substituída preserva sua chave só se nenhuma
 * outra já foi guardada. A leitura e o put pertencem à mesma transação. */
/**
 * Muda um registro lendo e gravando **na mesma transação**: ler numa e gravar
 * noutra devolvia ao banco o que alguém apagou no meio, como uma senha
 * esquecida. Resolve com o registro de antes, ou nada sem um.
 */
function mudarOServidor(impressao, mudar) {
  return noBanco("readwrite", (servidores) => {
    const pedido = servidores.get(impressao);
    pedido.onsuccess = () => {
      if (pedido.result) servidores.put(mudar(pedido.result));
    };
    return pedido;
  });
}

function guardarOServidorSeAusente(registro) {
  return noBanco("readwrite", (servidores) => {
    const pedido = servidores.get(registro.impressao);
    pedido.onsuccess = () => {
      if (!pedido.result) servidores.put(registro);
    };
    return pedido;
  });
}

/**
 * Os aceites de MODs desta origem, pela impressão: `{conjunto, quando}`, com
 * `quando` em segundos, como o `Aceite` do desktop. Um aceite guardado antes da
 * data (só o conjunto) vale, sem data.
 */
function aceitesDeModsGuardados() {
  let todos = {};
  try {
    todos = JSON.parse(localStorage.getItem(CHAVE_DOS_ACEITES_DE_MODS) ?? "{}") ?? {};
  } catch {
    todos = {};
  }
  return Object.entries(todos)
    .map(([impressao, aceite]) =>
      typeof aceite === "string" ? { impressao, conjunto: aceite, quando: 0 } : { impressao, conjunto: aceite?.conjunto, quando: aceite?.quando ?? 0 },
    )
    .filter((aceite) => typeof aceite.conjunto === "string");
}

/** O conjunto de MODs que esta origem aceitou para o servidor desta impressão. */
function aceiteDeModsGuardado(impressao) {
  return aceitesDeModsGuardados().find((aceite) => aceite.impressao === impressao)?.conjunto ?? null;
}

/** Grava (ou, com `null`, esquece) o aceite de um servidor; diz se gravou. */
function guardarOAceiteDeMods(impressao, conjunto) {
  try {
    const todos = JSON.parse(localStorage.getItem(CHAVE_DOS_ACEITES_DE_MODS) ?? "{}") ?? {};
    if (conjunto === null) delete todos[impressao];
    else todos[impressao] = { conjunto, quando: Math.floor(Date.now() / 1000) };
    localStorage.setItem(CHAVE_DOS_ACEITES_DE_MODS, JSON.stringify(todos));
    return true;
  } catch {
    return false;
  }
}

function relogioDaPagina() {
  return Date.now();
}

function cascaDaPagina() {
  // Pela casca do celular de pé, e não pela marca: o `CELULAR` só existe quando
  // o `celular-casca.js` achou a marca dele (o G2 de `tests/celular.rs`, e a
  // mesma regra do `cascaDoRetrato` em `base.js`).
  return typeof CELULAR === "object" && CELULAR !== null ? "celular" : "larga";
}

function estaInstalado() {
  return window.matchMedia("(display-mode: standalone)").matches || navigator.standalone === true;
}

/** Pedido **antes** de a chave nascer: uma chave num armazenamento que o navegador apaga é uma identidade perdida. */
async function pedirPersistencia() {
  if (!navigator.storage || typeof navigator.storage.persist !== "function") return "sem-suporte";
  try {
    return (await navigator.storage.persist()) ? "concedida" : "negada";
  } catch {
    return "negada";
  }
}

/** A chave desta pessoa para um servidor: Ed25519, e a privada nunca sai. */
function nascerAChave() {
  return crypto.subtle.generateKey({ name: "Ed25519" }, false, ["sign", "verify"]);
}

// ---------------------------------------------------------- a identidade

/**
 * **A senha de um servidor, para o registro dele**: cifrada por uma AES-GCM do
 * WebCrypto que não se exporta, como a chave de envelope (`nascerOEnvelopeWeb`),
 * e presa à impressão do servidor e a `quem` entrou: a conta aberta, ou a chave
 * desta página. Quem copia o banco não a lê; um script que rodasse nesta página,
 * ou quem usa este navegador, consegue entrar com ela.
 */
async function selarASenhaWeb(senha, impressao, quem) {
  const aes = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const deQuem = new TextEncoder().encode(`${impressao}|${quem}`);
  const cifrado = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: deQuem }, aes, new TextEncoder().encode(senha)));
  return { aes, iv, cifrado, quem };
}

/** A senha guardada, ou `null` sem uma que sirva a este servidor. */
async function abrirASenhaWeb(guardada, impressao, quem) {
  if (!guardada?.aes || !guardada.iv || !guardada.cifrado || !impressao || guardada.quem !== quem) return null;
  try {
    const deQuem = new TextEncoder().encode(`${impressao}|${quem}`);
    const claro = await crypto.subtle.decrypt({ name: "AES-GCM", iv: guardada.iv, additionalData: deQuem }, guardada.aes, guardada.cifrado);
    return new TextDecoder().decode(claro);
  } catch {
    return null;
  }
}

/**
 * A identidade para um link.
 *
 * - `analisar(texto)`: o link lido (`analisadorDoWasm`);
 * - `conectar(alvo, apelido, credencial)`: a entrada, que recusa com o
 *   `ConnectionError` do desktop;
 * - `soltar(resposta)`: solta a entrada que outra tentativa substituiu;
 * - `agora()`, `instalado()` e `casca()`: o relógio e o lugar, trocados na
 *   bancada.
 */
function criarIdentidadeDoNavegador({ analisar, conectar, soltar = soltarPelaPonte, agora = relogioDaPagina, instalado = estaInstalado, casca = cascaDaPagina, pontoDoCodigo = () => pontoDoCodigoDoServidor(), confere = () => false }) {
  /**
   * O que é segredo nesta tentativa, e só aqui: o token e o link que o carrega,
   * e a senha do servidor que a pessoa digitou depois de uma recusa (1.1.1). A
   * senha fica na memória da tentativa, para a volta do aceite de MODs e a do
   * apelido tomado a levarem de novo. Só ela vai ao banco, cifrada, depois de
   * entrar e se a pessoa quis lembrar (`selarASenhaWeb`).
   */
  // `segredoCego`: o `cego=` do link (ADR 0076), que vai só ao chaveiro.
  const segredos = { credencial: null, link: null, senha: null, segredoCego: null };
  /** A tentativa: o link sem o token, o servidor já conhecido e a chave. */
  let tentativa = null;
  /** Quantas vezes a tentativa mudou: quem espera confere se ainda é a vez dele. */
  let vez = 0;
  let operacaoAtual = null;
  /**
   * Os endereços dos links que esta página abriu, só o endereço e só na
   * memória. Com a tentativa acabada, o CONECTAR da casca larga diz «este link
   * não está mais aberto», e não a frase de quem nunca teve um link.
   */
  const enderecosDosLinks = new Set();

  function esquecer() {
    segredos.credencial = null;
    segredos.link = null;
    segredos.senha = null;
    segredos.segredoCego = null;
  }

  function encerrar() {
    operacaoAtual?.abort("Cancelada");
    operacaoAtual = null;
    esquecer();
    tentativa = null;
    vez += 1;
  }

  const venceu = (lido) => lido.ate != null && lido.ate * 1000 <= agora();

  function estadoDaTentativa() {
    const { lido, conhecido } = tentativa;
    if (tentativa.bancoIndisponivel) return "armazenamento-indisponivel";
    if (venceu(lido)) return "vencido";
    if (conhecido) return "ja-conhecido";
    if (casca() === "celular" && !instalado()) return "numa-aba";
    return "pronto";
  }

  /** O que a tela lê. Sem nome de servidor: antes de conectar só há o link. */
  function ler() {
    if (!tentativa) return null;
    const lido = tentativa.lido;
    return {
      estado: tentativa.estado,
      ...(tentativa.motivo ? { motivo: tentativa.motivo } : {}),
      endereco: lido?.alvo ?? null,
      impressao: lido?.impressao ?? null,
      versaoDoServidor: lido?.versao ?? null,
      valeAte: lido?.ate ?? null,
      podeInstalar: pedidoDeInstalar !== null,
      persistencia: tentativa.persistencia,
      // O servidor recusou a credencial desta tentativa: a tela oferece a
      // senha do servidor, e a ponte da casca larga a entrega ao `entrar`.
      credencialRecusada: Boolean(tentativa.credencialRecusada),
    };
  }

  /** Abre a tentativa de um link: o da carga, ou um colado. Nada conecta aqui. */
  async function abrir(texto) {
    encerrar();
    const minha = vez;
    const resposta = analisar(texto);
    if (resposta.erro) {
      const estado =
        resposta.erro === "OutraOrigem" ? "outra-origem" : resposta.erro === "OutraLinha" ? "outra-linha" : "incompleto";
      // Um link da 0.16 (Servidor 1) ou anterior diz a versão dele, quando a
      // traz: a tela diz «abra a 0.16», e não «link incompleto».
      const lido = estado === "outra-linha" ? { versao: resposta.versao ?? null } : null;
      // O código do servidor que não abre (ADR 0069) leva o motivo dele, para
      // a tela dizer a frase do código, e não só «incompleto».
      const motivo = estado !== "incompleto" ? null
        : resposta.erro === "CodigoDoServidor" ? { CodigoDoServidor: resposta.motivo ?? null } : resposta.erro;
      tentativa = { estado, motivo, lido, persistencia: null };
      return ler();
    }
    const { convite, cego: segredoCego, ...lido } = resposta.link;
    let conhecido = null;
    let bancoIndisponivel = false;
    try {
      conhecido = (await conhecidoDoLido(lido, confere)) ?? null;
    } catch {
      bancoIndisponivel = true;
    }
    // O servidor de um código já guardado: a volta confere a impressão inteira.
    if (lido.codigoDoServidor && conhecido?.impressao) lido.impressao = conhecido.impressao;
    // Outro link aberto enquanto o banco respondia: a tentativa é a dele, e o
    // token deste não vai a ela.
    if (vez !== minha) return ler();
    segredos.credencial = convite ?? null;
    segredos.segredoCego = segredoCego ?? null;
    segredos.link = texto;
    tentativa = { lido, conhecido, bancoIndisponivel, chave: null, persistencia: null, apelido: null, motivo: null };
    tentativa.estado = estadoDaTentativa();
    if (lido.alvo) enderecosDosLinks.add(lido.alvo);
    return ler();
  }

  /**
   * Se o texto colado é o código de um servidor, ou um link curto, com ou sem
   * erro (ADR 0069): o celular o leva ao `abrir`, em vez de dizer que só o
   * endereço não basta. Nada abre aqui.
   */
  function pareceCodigoDoServidor(texto) {
    try {
      const lido = analisar(texto);
      return Boolean(lido?.link?.codigoDoServidor) || lido?.erro === "CodigoDoServidor";
    } catch {
      return false;
    }
  }

  /** Se esta página já abriu um link deste endereço, com a tentativa aberta ou não. */
  function jaAbriuOLinkDe(endereco) {
    return enderecosDosLinks.has(endereco);
  }

  /** Repete só a leitura que falhou. Não cria chave e não abre conexão. */
  async function reler() {
    if (!tentativa?.bancoIndisponivel) return ler();
    const esta = tentativa;
    const minha = vez;
    operacaoAtual?.abort("Cancelada");
    const controle = new AbortController();
    operacaoAtual = controle;
    try {
      const conhecido = await conhecidoDoLido(esta.lido, confere, { sinal: controle.signal });
      if (vez !== minha || operacaoAtual !== controle) return ler();
      esta.conhecido = conhecido ?? null;
      esta.bancoIndisponivel = false;
      esta.estado = estadoDaTentativa();
    } catch {
      // Falha ao ler não é ausência de identidade: a tentativa continua bloqueada.
    } finally {
      if (operacaoAtual === controle) operacaoAtual = null;
    }
    return ler();
  }

  /**
   * O bilhete do encontro que vale: o do link, ou o guardado com o servidor.
   * Na 0.17 o `fp` é a âncora inteira (o `a=fingerprint` que a página escreve,
   * contrato da 0.17, D3), e não há hashes nem janelas a escolher.
   */
  function bilheteQueVale() {
    const { lido, conhecido } = tentativa;
    return lido.bilhete ?? conhecido?.bilhete ?? null;
  }

  /** O `ConnectionError` do desktop no vocabulário da tela. */
  function desfecho(erro) {
    if (erro && erro.ModsNaoAceitos) {
      return { erro: "mods-a-aceitar", mods: erro.ModsNaoAceitos.mods ?? [], conjunto: erro.ModsNaoAceitos.conjunto ?? "", segue: true };
    }
    // A falha do enlace WebRTC (`rtc-web.js`, D8): a conexão segura que não
    // se verificou encerra a tentativa (o servidor pode não ser o do link, e
    // insistir não muda isso); o resto é rede, e o convite não foi gasto. A
    // frase de cada motivo está no bloco do transporte da `frases.js`.
    if (erro && erro.FalhaDoEnlace) {
      const { motivo } = erro.FalhaDoEnlace;
      if (motivo === "VerificacaoDaConexaoSegura") return { erro: "verificacao-falhou", falha: motivo };
      // O servidor de um código (ADR 0069): quem respondeu não tem a chave que
      // o código promete (encerra, como a verificação que falhou), ou o ponto
      // é de antes e não disse a chave (encerra: insistir não muda isso).
      if (motivo === "CodigoDoServidorNaoConfere") return { erro: "codigo-nao-confere", falha: motivo };
      if (motivo === "ServidorSemImpressao") return { erro: "servidor-sem-impressao", falha: motivo };
      return { erro: "sem-rede", falha: motivo, segue: true };
    }
    if (erro === "PreparacaoExpirada") return { erro: "preparacao-expirada", segue: true };
    if (erro === "ArmazenamentoIndisponivel") return { erro: "armazenamento-indisponivel", segue: true };
    const razao = erro && erro.Refused ? erro.Refused.reason : erro;
    if (razao === "NicknameTaken") return { erro: "apelido-tomado", segue: true };
    // **A portaria segura a entrada** (ADR 0030): a batida ficou na fila de quem
    // hospeda, e o convite não foi gasto. A tentativa segue (a espera bate de
    // novo pela mesma chave), e quem hospeda ainda pode recusar.
    if (razao === "AdmissionPending") return { erro: "espera-de-admissao", segue: true, guardar: true };
    if (razao === "AdmissionDenied") return { erro: "admissao-recusada" };
    if (SEM_REDE.includes(razao)) return { erro: "sem-rede", segue: true };
    if (razao === "CredentialRejected") {
      // O servidor responde igual a todo convite que não vale e a toda senha
      // errada (spec 08): o que se sabe daqui é a validade do link. Vencido, a
      // tentativa acaba. Senão, **ela segue** (1.1.1): o servidor pode ter
      // senha, o link não a leva (ADR 0006), e a tela oferece o campo dela.
      // Era `convite-gasto`, que encerrava: num servidor com senha, quem
      // entrava pela página lia «este convite já foi usado» e não tinha saída.
      if (venceu(tentativa.lido)) return { erro: "convite-vencido" };
      return { erro: "segredo-recusado", segue: true };
    }
    // `passa` vai à casca do celular, que deixa o ENTRAR na tela.
    if (RECUSAS_QUE_PASSAM.includes(razao)) return { erro: "recusado", razao, passa: true, segue: true };
    return { erro: "recusado", razao: typeof razao === "string" ? razao : JSON.stringify(razao) };
  }

  /**
   * Entra no servidor do link com `apelido`. A aba móvel é permitida, com aviso na UI.
   *
   * `senha` é a senha do servidor, quando a pessoa a digitou depois de uma
   * credencial recusada: vai no lugar do convite, e fica com a tentativa.
   * `lembrar` a guarda no registro do servidor depois de entrar, cifrada
   * (`selarASenhaWeb`), e a volta a leva sem perguntar.
   */
  async function entrar(apelido, senha = null, lembrar = false) {
    if (!tentativa || !tentativa.lido) return { erro: "sem-tentativa" };
    if (tentativa.bancoIndisponivel) return { erro: "armazenamento-indisponivel" };
    if (venceu(tentativa.lido)) {
      encerrar();
      return { erro: "convite-vencido" };
    }
    if (!["pronto", "ja-conhecido", "numa-aba"].includes(tentativa.estado)) {
      return { erro: "recusado", razao: tentativa.estado };
    }
    // **Uma conta nova não nasce sem nome** (relato do dono em 05/12/2026: a
    // pessoa que entrou pelo link no navegador do celular, com o campo do
    // apelido vazio, apareceu para todo mundo sem nome nenhum). O servidor
    // grava o apelido da primeira entrada como o nome da conta; vazio, ela
    // ficava sem nome para sempre. Quem volta (`conhecido`) pode vir sem: o
    // servidor mantém o nome que a conta já tem (`registrar_ou_achar`). Sem
    // nenhum, a tela pede o nome, como a «ENTRAR EM» de quem volta.
    if (String(apelido ?? "").trim() === "" && !tentativa.conhecido) return { erro: "pede-apelido" };
    operacaoAtual?.abort("Cancelada");
    const controle = new AbortController();
    operacaoAtual = controle;
    const minha = vez;
    const substituida = () => vez !== minha || operacaoAtual !== controle;
    const esta = tentativa;
    const { lido } = esta;
    if (senha != null) {
      segredos.senha = senha;
      esta.lembrarASenha = lembrar;
    }
    esta.credencialRecusada = false;
    const preparo = { sinal: controle.signal, ate: Date.now() + PRAZO_DA_PREPARACAO_DA_ENTRADA_MS };
    let resposta = null;
    let soltou = false;
    const soltarEsta = () => {
      if (!resposta || soltou) return;
      soltou = true;
      soltarASubstituida(lido, resposta);
    };
    controle.signal.addEventListener("abort", soltarEsta);
    const guardar = (registro) => esperarEtapaDaEntrada(
      () => guardarOServidor(registro, { sinal: controle.signal }),
      { sinal: controle.signal, ate: Date.now() + PRAZO_DO_BANCO_DA_IDENTIDADE_MS, motivo: "ArmazenamentoIndisponivel" },
    );
    try {
      esta.apelido = apelido;
      try {
        if (esta.persistencia === null) {
          const persistencia = await esperarEtapaDaEntrada(() => pedirPersistencia(), preparo);
          if (substituida()) return { erro: "sem-tentativa" };
          esta.persistencia = persistencia;
        }
        if (!esta.chave) {
          const chave = esta.conhecido ? esta.conhecido.chave : await esperarEtapaDaEntrada(() => nascerAChave(), preparo);
          if (substituida()) return { erro: "sem-tentativa" };
          esta.chave = chave;
        }
        // **A chave de envelope deste servidor** (ADR 0076): a guardada, ou
        // uma nova. Sem ela a entrada segue, e num servidor cego a pessoa
        // entra sem receber a chave do grupo.
        if (esta.envelope === undefined) {
          const guardado = esta.conhecido?.envelope;
          let envelope = typeof envelopeValeWeb === "function" && envelopeValeWeb(guardado) ? guardado : null;
          if (!envelope && typeof nascerOEnvelopeWeb === "function") {
            envelope = await esperarEtapaDaEntrada(() => nascerOEnvelopeWeb(), preparo)
              .catch((motivo) => {
                if (motivo === "PreparacaoExpirada") throw motivo;
                console.warn("identidade: a chave de envelope não nasceu; a entrada segue sem ela:", motivo);
                return null;
              });
          }
          if (substituida()) return { erro: "sem-tentativa" };
          esta.envelope = envelope;
        }
      } catch (falha) {
        if (substituida()) return { erro: "sem-tentativa" };
        if (falha === "PreparacaoExpirada") return { erro: "preparacao-expirada" };
        encerrar();
        return { erro: "recusado", razao: `a chave não nasceu: ${falha && falha.message ? falha.message : falha}` };
      }
      // O servidor de um código (ADR 0069) é chamado pelo ponto padrão, na
      // entrada e na volta: o link curto não traz bilhete nenhum, e o ponto
      // em que ele se acha é sempre esse.
      let bilhete = lido.codigoDoServidor ? null : bilheteQueVale();
      let urlDoSinal = null;
      if (lido.codigoDoServidor) {
        try {
          const doPonto = await esperarEtapaDaEntrada(() => pontoDoCodigo(), preparo);
          bilhete = { ponto: doPonto.ponto };
          urlDoSinal = doPonto.urlDoSinal ?? null;
        } catch (falha) {
          if (substituida()) return { erro: "sem-tentativa" };
          if (falha === "PreparacaoExpirada") return { erro: "preparacao-expirada" };
          return { erro: "sem-rede", segue: true, motivo: falha };
        }
        if (substituida()) return { erro: "sem-tentativa" };
      }
      // CONTA-WEB-INICIO — com a conta aberta (C4, decisão F), a chave dela
      // vale em todos os servidores. O registro guardado continua com a chave
      // desta página, que volta a valer ao sair da conta.
      const daConta = typeof chaveDaContaNaPagina === "function" ? await chaveDaContaNaPagina() : null;
      if (substituida()) return { erro: "sem-tentativa" };
      // CONTA-WEB-FIM
      const alvo = {
        endereco: lido.alvo,
        alternativos: lido.alternativos ?? [],
        impressao: lido.impressao,
        bilhete,
        chave: daConta?.chave ?? esta.chave,
        conhecido: Boolean(esta.conhecido),
        // Com a chave da conta, a chave de envelope da conta (a do app da
        // mesma pessoa, `envelopeDaSementeWeb`). O registro guardado segue com
        // a desta página, que volta a valer ao sair da conta.
        envelope: daConta?.envelope ?? esta.envelope ?? null,
        // O servidor já se disse cego, ou o link traz a chave: o claro não sai
        // nem antes do `CegoEstado`.
        cego: Boolean(esta.conhecido?.cego || segredos.segredoCego),
        ...(lido.codigoDoServidor ? { codigoDoServidor: lido.codigoDoServidor } : {}),
        ...(urlDoSinal ? { urlDoSinal } : {}),
      };
      const quem = daConta?.publica ? `conta:${Array.from(daConta.publica).join(".")}` : "pagina";
      // A senha que esta pessoa já digitou aqui para este servidor. O enlace
      // confere a chave dele antes de ela sair.
      const lembrada = segredos.senha == null ? await abrirASenhaWeb(esta.conhecido?.senha, esta.conhecido?.impressao, quem) : null;
      if (substituida()) return { erro: "sem-tentativa" };
      const credencial = segredos.senha ?? lembrada ?? (esta.conhecido ? null : segredos.credencial);
      // **O mesmo servidor pelos dois caminhos** (revisão do B2): entrar pelo
      // código num servidor guardado por um link completo mantém o endereço, os
      // outros caminhos e o bilhete dele, e só acrescenta o código; entrar por
      // um link completo num guardado pelo código troca o endereço pelo do link
      // e mantém o código. A chave, o nome e o ícone ficam sempre.
      const conhecido = esta.conhecido;
      const peloCodigoNumDoLink = Boolean(lido.codigoDoServidor && conhecido && !String(conhecido.endereco ?? "").startsWith("#"));
      const codigoDoServidor = lido.codigoDoServidor ?? conhecido?.codigoDoServidor ?? null;
      const registro = {
        impressao: lido.impressao,
        endereco: peloCodigoNumDoLink ? conhecido.endereco : lido.alvo,
        alternativos: peloCodigoNumDoLink ? (conhecido.alternativos ?? []) : (lido.alternativos ?? []),
        bilhete: peloCodigoNumDoLink ? (conhecido.bilhete ?? null) : alvo.bilhete,
        versao: lido.versao ?? conhecido?.versao ?? null,
        chave: esta.chave,
        nome: conhecido?.nome ?? null,
        icone: conhecido?.icone ?? null,
        apelido: esta.apelido || conhecido?.apelido || null,
        envelope: esta.envelope ?? null,
        senha: conhecido?.senha ?? null,
        cego: Boolean(conhecido?.cego),
        visto: agora(),
        ...(codigoDoServidor ? { codigoDoServidor } : {}),
      };
      // O servidor de um código só tem a impressão depois do enlace: é a que o
      // código conferiu, que a sessão escreve no próprio alvo
      // (`abrirASessaoDoNavegador`), **também quando o servidor recusa depois
      // do enlace** (os MODs a aceitar, a portaria, a senha). Ela passa à
      // tentativa e ao registro, para o aceite, a espera e a volta usarem a
      // chave certa.
      const comAImpressaoConferida = (entrada = null) => {
        const conferida = alvo.impressao ?? entrada?.veredito?.FirstContactVerified?.fingerprint ?? null;
        if (!lido.codigoDoServidor || !conferida) return;
        if (!registro.impressao) registro.impressao = conferida;
        if (!lido.impressao) lido.impressao = conferida;
      };
      try {
        // O retorno tardio pertence à operação antiga: fecha mesmo se o
        // cancelamento já fez a espera da tela terminar.
        // O segredo do convite com a chave vai à ponte só pelo preparo, e de
        // lá só ao chaveiro desta sessão.
        const ligando = Promise.resolve(conectar(alvo, apelido, credencial, { ...preparo, segredoCego: segredos.segredoCego })).then((entrada) => {
          resposta = entrada;
          comAImpressaoConferida(entrada);
          if (controle.signal.aborted || substituida()) {
            soltarEsta();
            guardarOServidorSeAusente(registro).catch((falha) => console.warn("identidade: a chave da entrada tardia não ficou guardada:", falha));
          }
          return entrada;
        });
        // O cancelamento pode vencer antes de a espera começar a observar.
        ligando.catch(() => {});
        await esperarEtapaDaEntrada(() => ligando, { sinal: controle.signal });
      } catch (erro) {
        if (substituida()) return { erro: "sem-tentativa" };
        comAImpressaoConferida();
        const { segue, guardar: deveGuardar, ...resultado } = desfecho(erro);
        // Sem impressão (o servidor de um código que recusou antes do enlace)
        // não há chave no banco para a espera: a volta entra pelo código.
        if (deveGuardar && registro.impressao) {
          try {
            await guardar({ ...registro, naPortaria: true });
          } catch {
            if (substituida()) return { erro: "sem-tentativa" };
            return { erro: "armazenamento-indisponivel" };
          }
          if (substituida()) return { erro: "sem-tentativa" };
        }
        if (!segue) encerrar();
        else if (resultado.erro === "mods-a-aceitar") tentativa.aguardaMods = true;
        else if (resultado.erro === "segredo-recusado") {
          // A senha que não abriu não é levada de novo; a tela pede outra.
          segredos.senha = null;
          tentativa.credencialRecusada = true;
          // A guardada também não: o dono trocou a senha.
          if (lembrada != null) {
            esta.conhecido = { ...esta.conhecido, senha: null };
            await guardar(esta.conhecido).catch((falha) => console.warn("identidade: a senha antiga não saiu do registro:", falha));
            if (substituida()) return { erro: "sem-tentativa" };
            return { ...resultado, motivo: erro, levouSegredo: false, porta: "guardada" };
          }
          // **Se esta entrada levou segredo** (2.0.7): sem nenhum, só um
          // servidor fechado recusa assim, e o diálogo da senha pode dizer
          // isso. Só o sim ou o não sai daqui, nunca o segredo.
          return { ...resultado, motivo: erro, levouSegredo: credencial != null, porta: credencial == null && esta.conhecido?.visto && !esta.conhecido.naPortaria ? "conhecida" : null };
        }
        return { ...resultado, motivo: erro };
      }
      // A sessão já existe: cancelar a espera do banco a solta imediatamente.
      try {
        // Sem impressão (um servidor de código cuja entrada não a disse) não
        // há chave no banco: a sessão segue, e a próxima entra pelo código.
        if (segredos.senha != null && registro.impressao) {
          registro.senha = esta.lembrarASenha ? await selarASenhaWeb(segredos.senha, registro.impressao, quem).catch(() => null) : null;
        } else if (registro.impressao) {
          // A de agora, e não a de antes de ligar: pode ter sido esquecida no meio.
          registro.senha = (await servidorConhecido(registro.impressao).catch(() => null))?.senha ?? null;
        }
        if (registro.impressao) await guardar(registro);
      } catch {
        soltarEsta();
        if (substituida()) return { erro: "sem-tentativa" };
        // O servidor já reconheceu esta chave. A repetição usa a mesma chave
        // em memória e não reapresenta o convite que ele pode ter consumido.
        esta.conhecido = registro;
        esta.estado = "ja-conhecido";
        return { erro: "armazenamento-indisponivel" };
      }
      if (substituida()) {
        soltarEsta();
        return { erro: "sem-tentativa" };
      }
      const { persistencia } = esta;
      controle.signal.removeEventListener("abort", soltarEsta);
      operacaoAtual = null;
      encerrar();
      return { ok: true, resposta, persistencia };
    } finally {
      // Aborta também uma transação cujo resultado chegou tarde. Uma operação
      // substituída nunca cancela nem apaga a tentativa que tomou seu lugar.
      controle.abort("Cancelada");
      controle.signal.removeEventListener("abort", soltarEsta);
      if (operacaoAtual === controle) operacaoAtual = null;
    }
  }

  /** A entrada que o servidor aceitou depois de outro link abrir: dita e solta. */
  function soltarASubstituida(lido, resposta) {
    console.warn(`identidade: a entrada em ${lido.alvo} foi encerrada antes de concluir a entrada, e a sessão dela (geração ${resposta?.geracao}) é solta`);
    Promise.resolve()
      .then(() => soltar(resposta))
      .catch((falha) => console.warn("identidade, soltar a entrada substituída:", falha));
  }

  /**
   * Se um servidor guardado ainda se alcança pela página: na 0.17 sempre, pelo
   * `fp` (a âncora não vence). Um registro da 0.16 (com `hashes` e sem
   * `versao` da linha 2) é de um Servidor 1, que a página da 0.17 não alcança.
   */
  const daLinhaDesta = (registro) =>
    !Array.isArray(registro.hashes) || (typeof registro.versao === "string" && !registro.versao.startsWith("1."));

  /** Os SERVIDORES DESTE APARELHO, do mais recente ao mais antigo. */
  async function conhecidos() {
    let registros = [];
    try {
      registros = await noBanco("readonly", (servidores) => servidores.getAll());
    } catch {
      registros = [];
    }
    return registros
      .map((registro) => ({
        impressao: registro.impressao,
        endereco: registro.endereco,
        nome: registro.nome ?? null,
        icone: registro.icone ?? null,
        apelido: registro.apelido ?? null,
        versaoDoServidor: registro.versao ?? null,
        visto: registro.visto ?? null,
        podeEntrar: daLinhaDesta(registro),
      }))
      .sort((a, b) => (b.visto ?? 0) - (a.visto ?? 0));
  }

  /**
   * Entra num servidor deste aparelho sem link: pela chave guardada, e sem
   * convite. Resolve como o `entrar`, e com `outra-linha` quando o servidor
   * guardado é de um Servidor 1 (a 0.16): a tela diz «abra a 0.16».
   */
  async function entrarNoConhecido(impressao, apelido, senha = null) {
    const minha = vez;
    let registro = null;
    try {
      registro = (await servidorConhecido(impressao)) ?? null;
    } catch {
      if (vez !== minha) return { erro: "sem-tentativa" };
      return { erro: "armazenamento-indisponivel" };
    }
    // Outro link aberto enquanto o banco respondia: a vez é dele.
    if (vez !== minha) return { erro: "sem-tentativa" };
    if (!registro) return { erro: "recusado", razao: "servidor-desconhecido" };
    if (!daLinhaDesta(registro)) return { erro: "outra-linha", versaoDoServidor: registro.versao ?? null };
    encerrar();
    tentativa = {
      lido: {
        alvo: registro.endereco,
        alternativos: registro.alternativos ?? [],
        impressao: registro.impressao,
        bilhete: registro.bilhete ?? null,
        versao: registro.versao ?? null,
        // Só o guardado **pelo código** volta pelo código: o que também tem um
        // endereço de link completo volta por ele, com os outros caminhos.
        ...(registro.codigoDoServidor && String(registro.endereco ?? "").startsWith("#")
          ? { codigoDoServidor: registro.codigoDoServidor }
          : {}),
      },
      conhecido: registro,
      chave: null,
      persistencia: null,
      apelido: null,
      motivo: null,
      estado: "ja-conhecido",
    };
    // **O apelido nunca vai vazio ao servidor**: ele aplica o apelido pedido à
    // conta que volta (`registrar_ou_achar`), e vazio apagaria o nome de quem foi
    // admitido. O digitado vale; sem ele, o que este servidor guardou. Sem nenhum
    // dos dois a tentativa fica aberta, e a tela pede o nome no campo da «ENTRAR EM».
    const nome = (apelido ?? "").trim() || (registro.apelido ?? "").trim();
    if (!nome) return { erro: "pede-apelido" };
    return entrar(nome, senha);
  }

  /** O nome do servidor, que chega no primeiro retrato depois de entrar. */
  async function lembrarONome(impressao, nome) {
    return lembrarAAparencia(impressao, { nome });
  }

  /**
   * O nome e o ícone do servidor, como o `lembrar_aparencia_do_servidor` do
   * desktop os anota nos conhecidos: só num servidor que este aparelho já
   * guarda. O ícone são os bytes do PNG que o servidor mandou.
   */
  async function lembrarAAparencia(impressao, aparencia) {
    if (!impressao) return false;
    return Boolean(await mudarOServidor(impressao, (registro) => ({ ...registro, ...aparencia })));
  }

  /**
   * Esquece um servidor deste aparelho, e com ele a chave que esta origem tinha
   * para ele: voltar pede um link novo, e o servidor vê uma chave nova.
   */
  async function esquecerOServidor(impressao) {
    if (tentativa && tentativa.lido && tentativa.lido.impressao === impressao) encerrar();
    try {
      await noBanco("readwrite", (servidores) => servidores.delete(impressao));
      return true;
    } catch {
      return false;
    }
  }

  /** Se há uma senha guardada para este servidor. */
  async function temASenhaDoServidor(impressao) {
    const registro = await servidorConhecido(impressao).catch(() => null);
    return Boolean(registro?.senha);
  }

  /** Esquece a senha guardada deste servidor; o resto do registro fica. `false` se o banco não confirmou. */
  async function esquecerASenhaDoServidor(impressao) {
    try {
      await mudarOServidor(impressao, (registro) => ({ ...registro, senha: null }));
      return true;
    } catch {
      return false;
    }
  }

  /** Quem saiu da conta não deixa aqui as senhas com que entrou por ela. */
  async function esquecerAsSenhasDaConta() {
    const daConta = (registro) => String(registro.senha?.quem ?? "").startsWith("conta:");
    await noBanco("readwrite", (servidores) => {
      const pedido = servidores.getAll();
      pedido.onsuccess = () => {
        for (const registro of pedido.result.filter(daConta)) servidores.put({ ...registro, senha: null });
      };
      return pedido;
    });
  }

  /**
   * Os hashes dos certificados curtos da 0.16 (`HashesDoNavegador`) não servem
   * à 0.17: o `fp` é a âncora inteira. Fica para a ponte que ainda chama, e não
   * guarda nada.
   */
  async function lembrarOsHashes() {
    return false;
  }

  /**
   * Grava o sim aos MODs pela impressão do servidor e entra de novo, **com o
   * mesmo token**: o servidor recusou antes de gastar o convite (`d0b98b9c`, da
   * F1). Resolve como o `entrar`.
   */
  async function aceitarOsMods(conjunto) {
    if (!tentativa || !tentativa.aguardaMods) return { erro: "sem-tentativa" };
    if (!guardarOAceiteDeMods(tentativa.lido.impressao, conjunto)) return { erro: "recusado", razao: "NaoGravei" };
    tentativa.aguardaMods = false;
    return entrar(tentativa.apelido);
  }

  /** Descarta o link e encerra a tentativa. */
  function agoraNao() {
    encerrar();
  }

  /** No iOS o link não atravessa a instalação: a pessoa o leva copiado. */
  async function copiarLink() {
    if (!segredos.link) return false;
    await navigator.clipboard.writeText(segredos.link);
    return true;
  }

  /** O pedido de instalação do navegador, quando ele oferece um. */
  async function instalar() {
    const pedido = pedidoDeInstalar;
    if (!pedido) return false;
    pedidoDeInstalar = null;
    await pedido.prompt();
    const { outcome } = await pedido.userChoice;
    return outcome === "accepted";
  }

  return {
    ler,
    abrir,
    reler,
    entrar,
    aceitarOsMods,
    agoraNao,
    copiarLink,
    instalar,
    conhecidos,
    entrarNoConhecido,
    lembrarONome,
    lembrarAAparencia,
    lembrarOsHashes,
    esquecerOServidor,
    temASenhaDoServidor,
    esquecerASenhaDoServidor,
    esquecerAsSenhasDaConta,
    jaAbriuOLinkDe,
    pareceCodigoDoServidor,
    conferirOCodigo: confere,
  };
}

// Identidade pessoal da origem, separada das chaves por servidor da versão 1.
// CryptoKey é clonada pelo IndexedDB; a chave privada continua não exportável.
// Nomes nunca indexam contatos: códigos e chaves completas governam a agenda.
const BANCO_PESSOAL_WEB = "seele-pessoal";
let identidadePessoalPrometida = null;
function noBancoPessoalWeb(loja, modo, fazer) {
  return new Promise((resolve, reject) => {
    let banco, transacao, terminou = false;
    const concluir = (erro, valor) => {
      if (terminou) return;
      terminou = true; clearTimeout(prazo);
      if (erro) { try { transacao?.abort(); } catch {} }
      banco?.close(); erro ? reject(valor) : resolve(valor);
    };
    const prazo = setTimeout(() => concluir(true, "ArmazenamentoIndisponivel"), 3000);
    let pedido;
    try { pedido = indexedDB.open(BANCO_PESSOAL_WEB, 1); }
    catch (erro) { concluir(true, erro); return; }
    pedido.onupgradeneeded = () => {
      if (terminou) { pedido.transaction.abort(); return; }
      pedido.result.createObjectStore("identidade", { keyPath: "id" });
      pedido.result.createObjectStore("contatos", { keyPath: "codigo" });
    };
    pedido.onerror = () => concluir(true, pedido.error);
    pedido.onsuccess = () => {
      banco = pedido.result;
      if (terminou) { banco.close(); return; }
      banco.onversionchange = () => banco.close();
      try {
        transacao = banco.transaction(loja, modo);
        const resultado = fazer(transacao.objectStore(loja));
        transacao.oncomplete = () => concluir(false, resultado.result);
        transacao.onerror = () => concluir(true, transacao.error);
        transacao.onabort = () => concluir(true, transacao.error || "NaoGravou");
      } catch (erro) { concluir(true, erro); }
    };
  });
}
// CONTA-WEB-INICIO — com a conta aberta (C4), a identidade pessoal da página
// é a da conta: o código, a sala pessoal e a conversa direta passam a ser os
// dela. A identidade da origem fica onde estava (e no arquivo da conta), e
// volta ao sair.
async function identidadePessoalDoNavegador() {
  const daConta = typeof chaveDaContaNaPagina === "function" ? await chaveDaContaNaPagina() : null;
  return daConta ?? identidadePessoalDaOrigem();
}
// CONTA-WEB-FIM
async function identidadePessoalDaOrigem() {
  if (!identidadePessoalPrometida) {
    identidadePessoalPrometida = (async () => {
      let registro = await noBancoPessoalWeb("identidade", "readonly", loja => loja.get("pessoal"));
      if (!registro) {
        const chave = await crypto.subtle.generateKey({ name: "Ed25519" }, false, ["sign", "verify"]);
        const publica = Array.from(new Uint8Array(await crypto.subtle.exportKey("raw", chave.publicKey)));
        const candidato = { id: "pessoal", chave, publica, criadoEm: Date.now() };
        // A leitura e a decisão de inserir são atômicas, inclusive entre abas.
        await noBancoPessoalWeb("identidade", "readwrite", loja => {
          const pedido = loja.get("pessoal");
          pedido.onsuccess = () => { if (!pedido.result) loja.put(candidato); };
          return pedido;
        });
        registro = await noBancoPessoalWeb("identidade", "readonly", loja => loja.get("pessoal"));
      }
      if (!registro?.chave?.privateKey || registro.chave.privateKey.extractable
        || registro.chave.privateKey.algorithm.name !== "Ed25519") throw new Error("IdentidadePessoalInvalida");
      return registro;
    })();
    identidadePessoalPrometida.catch(() => { identidadePessoalPrometida = null; });
  }
  return identidadePessoalPrometida;
}
let wasmDoCodigoPessoal = null;
/** Uma intenção da conversa pessoal ao `.wasm` (`chamada_operar`), e a resposta inteira. */
async function operarPessoalWeb(intencao) {
  if (!wasmDoCodigoPessoal) wasmDoCodigoPessoal = instanciarOWasmDaSessao().catch(erro => { wasmDoCodigoPessoal = null; throw erro; });
  const wasm = await wasmDoCodigoPessoal;
  const bytes = new TextEncoder().encode(JSON.stringify(intencao));
  const p = wasm.alocar(bytes.length);
  try {
    new Uint8Array(wasm.memory.buffer).set(bytes, p); wasm.chamada_operar(p, bytes.length);
    const valor = JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, wasm.saida_ptr(), wasm.saida_len()).slice()));
    if (valor.erro) throw valor.erro;
    return valor;
  } finally { wasm.liberar(p, bytes.length); }
}
async function operarCodigoPessoalWeb(intencao) {
  return (await operarPessoalWeb(intencao)).codigo;
}
async function meuCodigoPessoalWeb() {
  return operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave: (await identidadePessoalDoNavegador()).publica });
}
async function codigoPessoalWebLido(codigo) {
  return operarCodigoPessoalWeb({ acao: "codigo_ler", codigo: String(codigo || "").replace(/^@/, "") });
}
async function alterarContatoPessoalWeb(codigo, mudar) {
  codigo = await codigoPessoalWebLido(codigo);
  if (codigo === await meuCodigoPessoalWeb()) throw "SeuCodigo";
  return noBancoPessoalWeb("contatos", "readwrite", loja => {
    const pedido = loja.get(codigo);
    pedido.onsuccess = () => {
      try {
        const contato = pedido.result || { codigo, nome: null, apelido: null, visto_em: null,
          direcao: null, bloqueado: false, amigo: false, alvo: `@${codigo}` };
        loja.put(mudar(contato));
      } catch (erro) { pedido.transaction?.abort(); throw erro; }
    };
    return pedido;
  });
}
async function contatosPessoaisWeb(soAmigos = false) {
  const contatos = await noBancoPessoalWeb("contatos", "readonly", loja => loja.getAll());
  // O pino de chave não atravessa a projeção da agenda.
  const daPagina = contatos.filter(c => !soAmigos || c.amigo).map(({ chavePublica, ...contato }) => contato);
  // CONTA-WEB-INICIO — os amigos da conta aberta somam aos desta página (C4).
  const conhecidos = new Set(daPagina.map(c => c.codigo));
  const daConta = typeof amigosDaContaNaPagina === "function" ? amigosDaContaNaPagina() : [];
  return daPagina.concat(daConta.filter(c => !conhecidos.has(c.codigo)));
  // CONTA-WEB-FIM
}
async function conferirParPessoalWeb(codigo, publica, apelido = null, direcao = null) {
  codigo = await codigoPessoalWebLido(codigo);
  const texto = publica.map(b => b.toString(16).padStart(2, "0")).join("");
  if (await operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave: publica }) !== codigo) throw new Error("CodigoNaoConfere");
  let falha = null;
  await alterarContatoPessoalWeb(codigo, contato => {
    if (contato.bloqueado) { falha = "Bloqueado"; return contato; }
    if (contato.chavePublica && contato.chavePublica !== texto) { falha = "ChaveMudou"; return contato; }
    return { ...contato, chavePublica: texto, apelido: apelido || contato.apelido,
      visto_em: Math.floor(Date.now() / 1000), direcao: direcao || contato.direcao };
  });
  if (falha) throw new Error(falha);
  return codigo;
}

// --------------------------------------------- a sala pessoal de quem tem o app
//
// **A página entra na sala de quem tem o app, pelo código** (ADR 0068). Ela não
// hospeda: liga, toca, e entra como convidada numa sessão comum. O que muda da
// entrada num servidor é de onde vêm as três coisas que um convite traria:
//
// - o endereço e a impressão DTLS, que o ponto de encontro diz (`rtc-web.js`);
// - a chave que se apresenta, que é a identidade pessoal desta origem (a do
//   código da página), e não uma chave nascida para um servidor;
// - a prova de quem atendeu, que é a apresentação da sala, conferida contra o
//   código antes do `Hello` (`sessao-web.js`), e o pino da chave inteira, que
//   mora no mesmo contato da conversa direta (`conferirParPessoalWeb`).

/** O que a entrada pelo código devolve à ponte: o alvo da sessão do navegador. */
async function alvoDaSalaPessoalWeb(escrito) {
  const codigo = await codigoPessoalWebLido(escrito);
  if (codigo === await meuCodigoPessoalWeb()) throw "SeuCodigo";
  const identidade = await identidadePessoalDoNavegador();
  const contato = await noBancoPessoalWeb("contatos", "readonly", loja => loja.get(codigo));
  const { ponto } = await operarPessoalWeb({ acao: "configuracao" });
  return {
    codigo,
    endereco: `@${codigo}`,
    alternativos: [],
    // A chave do registro das sessões e dos aceites: uma pessoa, e não um
    // servidor. A impressão de verdade só existe depois da apresentação.
    impressao: `@${codigo}`,
    bilhete: { ponto },
    chave: identidade.chave,
    // A chave de quem atendeu numa ligação completa anterior, ou `null`.
    pino: contato?.chavePublica ?? null,
    // Com o pino, a pessoa já é conhecida: o veredito é o de quem volta.
    conhecido: Boolean(contato?.chavePublica),
  };
}

/**
 * Fixa a chave de quem atendeu, depois de uma ligação completa: daí em diante a
 * conferência é a chave inteira, e não os 75 bits do código (ADR 0060). O
 * contato é o mesmo da conversa direta. Uma agenda que não grava não derruba a
 * ligação: a próxima confere pelo código, como a primeira.
 */
async function fixarQuemAtendeuPeloCodigoWeb(codigo, chaveEmHex) {
  const publica = (String(chaveEmHex).match(/../g) ?? []).map(par => parseInt(par, 16));
  if (publica.length !== 32) return;
  try { await conferirParPessoalWeb(codigo, publica, null, "liguei"); }
  catch (falha) { console.warn("sala pessoal: a chave de quem atendeu não ficou guardada:", falha); }
}

/**
 * A falha do enlace de uma ligação pelo código, no vocabulário de quem liga
 * (`ConnectionError`): «a sala não mora no ponto» é o `NaoLocalizou` do
 * desktop, e é por ele que a casca recua para a conversa direta
 * (`recuarParaAConversaDireta`). `SemImpressao` só existe na página: o ponto
 * achou a sala e não disse a impressão DTLS, porque ele ou o SEELE de quem
 * hospeda é de antes da 1.0. A conexão segura que não se verificou vira
 * `CodigoNaoBate`: a impressão do ponto é pista, e uma pista errada é «quem
 * atendeu não é o dono deste código», com nada enviado.
 */
function motivoDaLigacaoPeloCodigoWeb(erro, codigo) {
  const motivo = erro?.FalhaDoEnlace?.motivo;
  const naoLocalizou = {
    NinguemNoPonto: "NinguemMora",
    AnfitriaoCalado: "AnfitriaoCalado",
    PontoRecusou: "PontoRecusou",
    SinalMudo: "PontoMudo",
    SalaSemImpressao: "SemImpressao",
  }[motivo];
  if (naoLocalizou) return { NaoLocalizou: { motivo: naoLocalizou } };
  if (motivo === "VerificacaoDaConexaoSegura") return { CodigoNaoBate: { esperado: codigo, veio: null } };
  return erro;
}

async function preferenciaDeReceberPessoalWeb(receber) {
  // A preferência é da origem, com ou sem conta aberta (CONTA-WEB).
  const identidade = await identidadePessoalDaOrigem();
  if (receber === undefined) return identidade.receber !== false;
  await noBancoPessoalWeb("identidade", "readwrite", loja => {
    const pedido = loja.get("pessoal");
    pedido.onsuccess = () => loja.put({ ...pedido.result, receber: Boolean(receber) });
    return pedido;
  });
  identidade.receber = Boolean(receber);
  return identidade.receber;
}

// Retratos opcionais de uma chamada autenticada. O banco e sua versão ficam
// iguais: páginas antigas continuam lendo identidade e contatos. A chave
// pública completa verificada impede reaproveitar o retrato sob outro pin.
function chaveDoPerfilPessoal(codigo, publica) {
  if (!Array.isArray(publica) || publica.length !== 32 || publica.some(b => !Number.isInteger(b) || b < 0 || b > 255)) throw new Error("PerfilPessoalInvalido");
  return `perfil:${codigo}:${publica.map(b => b.toString(16).padStart(2, "0")).join("")}`;
}
async function guardarPerfilPessoalWeb({ codigo, publica, apelido, retrato }) {
  const id = chaveDoPerfilPessoal(codigo, publica);
  await noBancoPessoalWeb("identidade", "readwrite", loja => loja.put({ id, codigo, apelido, retrato, visto: Date.now() }));
  // Cache visual limitado, separado de identidades e nomes dados aos amigos.
  await noBancoPessoalWeb("identidade", "readwrite", loja => {
    const pedido = loja.getAll(IDBKeyRange.bound("perfil:", "perfil:\uffff"));
    pedido.onsuccess = () => {
      const perfis = pedido.result.filter(p => p.id.startsWith("perfil:")).sort((a,b) => b.visto - a.visto);
      for (const p of perfis.slice(128)) loja.delete(p.id);
    };
    return pedido;
  });
  document.dispatchEvent(new CustomEvent("seele:perfil-pessoal", { detail: { codigo } }));
}
async function lerPerfilPessoalWeb(codigo, publica = null) {
  if (publica) return noBancoPessoalWeb("identidade", "readonly", loja => loja.get(chaveDoPerfilPessoal(codigo, publica)));
  // Só para exibir. O serviço sempre fornece a chave pública verificada.
  const prefixo = `perfil:${codigo}:`;
  const registros = await noBancoPessoalWeb("identidade", "readonly", loja => loja.getAll(IDBKeyRange.bound(prefixo, prefixo + "\uffff")));
  return registros.filter(p => p.id.startsWith(prefixo)).sort((a,b) => b.visto - a.visto)[0] || null;
}

// O perfil da chamada pessoal traz foto, sem capa. Só vale a cópia da
// chave conferida para este amigo, mesmo que haja outra mais recente.
async function imagensDoAmigoWeb(codigo) {
  codigo = await codigoPessoalWebLido(codigo);
  async function pinoDoAmigo() {
    const contato = await noBancoPessoalWeb("contatos", "readonly", loja => loja.get(codigo));
    if (!contato?.chavePublica || contato.bloqueado) return null;
    if (contato.amigo) return contato.chavePublica;
    // CONTA-WEB-INICIO — o amigo pode estar apenas na conta aberta.
    if (typeof amigosDaContaNaPagina === "function" && amigosDaContaNaPagina().some(c => c.codigo === codigo)) {
      return contato.chavePublica;
    }
    // CONTA-WEB-FIM
    return null;
  }
  const pino = await pinoDoAmigo();
  if (typeof pino !== "string" || !/^[0-9a-f]{64}$/.test(pino)) return null;
  const publica = pino.match(/../g).map(par => parseInt(par, 16));
  if (await operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave: publica }) !== codigo) return null;
  const perfil = await lerPerfilPessoalWeb(codigo, publica);
  if (perfil?.codigo !== codigo || !perfil.retrato) return null;
  try {
    await validarPerfilDaChamadaPessoal({ v: 1, apelido: perfil.apelido, retrato: perfil.retrato });
  } catch {
    return null;
  }
  // A pessoa pode ter sido bloqueada ou removida durante a decodificação.
  if (await pinoDoAmigo() !== pino) return null;
  return { foto: perfil.retrato, capa: null };
}

async function retratoParaChamadaPessoal(uri) {
  if (typeof uri !== "string" || uri.length > 100000 || !/^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(uri)) return null;
  let bytes;
  try { bytes = Uint8Array.from(atob(uri.slice(22)), c => c.charCodeAt(0)); } catch { return null; }
  if (bytes.length < 33 || bytes.length > 65536 || [137,80,78,71,13,10,26,10].some((b,i) => bytes[i] !== b)) return null;
  const header = new DataView(bytes.buffer), largura = header.getUint32(16), altura = header.getUint32(20);
  if (!largura || !altura || largura > 1024 || altura > 1024) return null;
  let imagem;
  try { imagem = await createImageBitmap(new Blob([bytes], { type: "image/png" })); } catch { return null; }
  try {
    for (const limite of [128,96,64,48]) {
      const escala = Math.min(1, limite / Math.max(imagem.width,imagem.height));
      const tela = document.createElement("canvas"); tela.width = Math.max(1,Math.round(imagem.width*escala)); tela.height = Math.max(1,Math.round(imagem.height*escala));
      tela.getContext("2d").drawImage(imagem,0,0,tela.width,tela.height);
      const png = await new Promise(ok => tela.toBlob(ok,"image/png"));
      if (png && png.size <= 8192) {
        const data = new Uint8Array(await png.arrayBuffer());
        return "data:image/png;base64," + btoa(Array.from(data,b => String.fromCharCode(b)).join(""));
      }
    }
  } finally { imagem.close(); }
  return null;
}
