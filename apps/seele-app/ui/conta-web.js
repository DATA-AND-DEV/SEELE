// CONTA-WEB-INICIO
// A conta na página (C4; `docs/superpowers/specs/2026-12-01-conta-seele-design.md`,
// decisões E e F).
//
// # O que a página faz com a conta
//
// **Só entra.** Criar conta é na página do site (`https://get.seele.sh/conta/`,
// o link «Criar conta» da aba; acréscimo de 03/12/2026 à decisão F) ou no app.
// As chaves desta página são do WebCrypto e não exportáveis
// (`identidade-web.js`), então não viram cofre nem 24 palavras: a página do
// site gera uma identidade nova com o mesmo `.wasm` da conta, e é ela que
// chega aqui ao entrar. Entrar é o caminho da senha do desenho, e nada dele passa pelo servidor de
// contas às claras:
//
// 1. `POST /v1/sal` dá o sal do e-mail;
// 2. o `.wasm` deriva a senha (Argon2id com os parâmetros fixos, o mesmo
//    `seele-conta` do app) e devolve só a chave de autenticação; a do cofre
//    fica dentro dele para o passo 4;
// 3. `POST /v1/entrar` dá a sessão e o cofre;
// 4. o `.wasm` abre o cofre e confere a chave pública da conta, e a chave da
//    identidade vem uma vez em PKCS#8, que o WebCrypto importa **não
//    exportável**. É ela que assina, enquanto a conta está aberta, em todos os
//    servidores e na sala pessoal (`chaveDaContaNaPagina`, lida pela
//    `identidade-web.js`).
//
// # Onde a chave mora
//
// Na memória da aba, e só nela, salvo «lembrar neste navegador». Lembrada, o
// banco `seele-conta-web` guarda o par do WebCrypto (não exportável, clonado
// pelo IndexedDB) e os 32 bytes da identidade cifrados com uma chave AES-GCM
// também não exportável, nascida aqui (as listas precisam dos bytes: a chave
// delas sai da identidade, decisão N). Sair apaga a lembrança.
//
// # As chaves antigas da página
//
// Ao entrar, as chaves que a página usava (a identidade pessoal do
// `seele-pessoal` e a de cada servidor do `seele-identidade`) são copiadas para
// o arquivo (`seele-conta-web`, loja `arquivo`), e **nada é apagado**: os
// registros ficam onde estavam, e a página volta a eles ao sair da conta. O
// arquivo só ganha o que ainda não tinha: a primeira cópia de cada chave vale.
//
// # As listas
//
// A página lê os servidores e os amigos da conta (`GET /v1/listas`, abertos
// no `.wasm`), e, **ao entrar**, soma os amigos desta página aos da conta
// (`listas_mudar` + `POST /v1/listas`). Só ao entrar: somar a cada volta
// ressuscitaria o amigo que a pessoa apagou da conta noutro aparelho. Com a
// conta aberta, a agenda da página mostra os amigos da conta junto dos dela
// (`amigosDaContaNaPagina`).
//
// # O serviço
//
// O endereço vem do `<meta name="seele-servico-de-contas">` do `index.html`.
// Na `ui/` ela é vazia (o app e as bancadas usam o mesmo arquivo); quem a
// preenche é o `cargo xtask pacote-web`, na cópia que vai à origem, com o
// `seele_core::conta::URL_PADRAO` (o serviço oficial; a variável
// `SEELE_SERVICO_DE_CONTAS` passa à frente), e ele recusa o pacote que sai
// sem ela. Vazia, a aba diz que a conta ainda não está aqui. O serviço só
// responde a esta origem se ela estiver no `--origem` dele (CORS).

/** O banco da conta nesta origem: a lembrança e o arquivo das chaves antigas. */
const BANCO_DA_CONTA_WEB = Object.freeze({ nome: "seele-conta-web", versao: 1 });
const PRAZO_DO_BANCO_DA_CONTA_MS = 3_000;
const PRAZO_DO_PEDIDO_DA_CONTA_MS = 15_000;
/** A espera longa do `GET /v1/eventos` segura ~25 s no serviço: o prazo daqui passa disso. */
const PRAZO_DA_ESPERA_DA_CONTA_MS = 40_000;
/** O nome deste aparelho na lista de aparelhos da conta. */
const APARELHO_DA_PAGINA = "Navegador";
/**
 * O código de um servidor (ADR 0069) na forma de exibição: quatro grupos de
 * cinco, no alfabeto de Crockford. Quem confere o dígito é a entrada; este é
 * só o filtro de quem vira cartão.
 */
const CODIGO_DE_SERVIDOR_DA_VPS = /^[0-9A-HJKMNP-TV-Z]{5}(-[0-9A-HJKMNP-TV-Z]{5}){3}$/;
/** Bytes de acaso por item que sobe (o nonce do selo). */
const ACASO_POR_ITEM = 12;

function noBancoDaContaWeb(loja, modo, fazer) {
  return new Promise((resolve, reject) => {
    let banco, transacao, terminou = false;
    const concluir = (falhou, valor) => {
      if (terminou) return;
      terminou = true;
      clearTimeout(prazo);
      if (falhou) { try { transacao?.abort(); } catch { /* já concluída */ } }
      banco?.close();
      if (falhou) reject(valor); else resolve(valor);
    };
    const prazo = setTimeout(() => concluir(true, "ArmazenamentoIndisponivel"), PRAZO_DO_BANCO_DA_CONTA_MS);
    let pedido;
    try { pedido = indexedDB.open(BANCO_DA_CONTA_WEB.nome, BANCO_DA_CONTA_WEB.versao); }
    catch (falha) { concluir(true, falha); return; }
    pedido.onupgradeneeded = () => {
      if (terminou) { pedido.transaction.abort(); return; }
      pedido.result.createObjectStore("lembrada", { keyPath: "id" });
      pedido.result.createObjectStore("arquivo", { keyPath: "id" });
    };
    pedido.onerror = () => concluir(true, pedido.error);
    pedido.onsuccess = () => {
      banco = pedido.result;
      if (terminou) { banco.close(); return; }
      banco.onversionchange = () => banco.close();
      try {
        transacao = banco.transaction(loja, modo);
        const resultado = fazer(transacao.objectStore(loja));
        transacao.oncomplete = () => concluir(false, resultado?.result);
        transacao.onerror = () => concluir(true, transacao.error);
        transacao.onabort = () => concluir(true, transacao.error || "NaoGravou");
      } catch (falha) { concluir(true, falha); }
    };
  });
}

/** O endereço do serviço de contas desta origem, ou `null` sem ele. */
function urlDoServicoDeContas() {
  const meta = typeof document === "object" ? document.querySelector('meta[name="seele-servico-de-contas"]') : null;
  const url = String(meta?.content ?? "").trim().replace(/\/+$/, "");
  return /^https?:\/\/[^/\s]+/.test(url) ? url : null;
}

/**
 * Em pedaços, e não `String.fromCharCode(...bytes)`: espalhar uma imagem de
 * ~120 KB como argumentos estoura a pilha («Maximum call stack size
 * exceeded»), e a foto e a capa da conta (GIF) passam disso. O mesmo pedaço
 * de 32 KB da `nuvem-web.js` e da `cego-web.js`.
 */
const PEDACO_DO_BASE64 = 0x8000;
function base64url(bytes) {
  let binario = "";
  for (let i = 0; i < bytes.length; i += PEDACO_DO_BASE64) binario += String.fromCharCode(...bytes.subarray(i, i + PEDACO_DO_BASE64));
  return btoa(binario).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}
const deBase64url = (texto) => Uint8Array.from(atob(texto.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

/**
 * **O `.wasm` da conta é outro arquivo** (a feature `conta` do `seele-web`):
 * o Argon2id e as listas pesam ~330 KB, e o `seele_web.wasm` é o da voz e do
 * celular. A página só o baixa quando a pessoa entra na conta, ou volta a uma
 * lembrada: sem conta, ele nunca é pedido.
 */
const ARQUIVO_DO_WASM_DA_CONTA = "seele_web_conta.wasm";
let bytesDoWasmDaConta = null;

/** Um `.wasm` novo para a conta: o Argon2id cresce a memória dele, e ela some com ele. */
async function wasmNovoDaConta() {
  if (!bytesDoWasmDaConta) {
    bytesDoWasmDaConta = fetch(ARQUIVO_DO_WASM_DA_CONTA).then((resposta) => {
      if (!resposta.ok) throw "pagina-antiga";
      return resposta.arrayBuffer();
    });
    bytesDoWasmDaConta.catch(() => { bytesDoWasmDaConta = null; });
  }
  let w;
  try {
    w = (await WebAssembly.instantiate(await bytesDoWasmDaConta, {})).instance.exports;
  } catch (falha) {
    throw falha === "pagina-antiga" ? falha : "sem-rede";
  }
  if (typeof w.conta_operar !== "function") throw "pagina-antiga";
  return (pedido) => chamarOWasmComTexto(w, w.conta_operar, JSON.stringify(pedido));
}

/** As chaves antigas desta página, para o arquivo: a pessoal e as dos servidores. */
async function chavesAntigasDaPagina() {
  const antigas = [];
  try {
    const pessoal = await noBancoPessoalWeb("identidade", "readonly", (loja) => loja.get("pessoal"));
    if (pessoal?.chave) antigas.push({ id: "pessoal", tipo: "pessoal", registro: pessoal });
  } catch (falha) {
    console.warn("conta: a identidade pessoal da página não foi lida para o arquivo:", falha);
  }
  try {
    const servidores = (await noBanco("readonly", (loja) => loja.getAll())) ?? [];
    for (const registro of servidores) {
      // A senha do servidor não vai ao arquivo: lá, «esquecer» não a alcançaria.
      if (registro?.chave && registro.impressao) antigas.push({ id: `servidor:${registro.impressao}`, tipo: "servidor", registro: { ...registro, senha: null } });
    }
  } catch (falha) {
    console.warn("conta: as chaves dos servidores da página não foram lidas para o arquivo:", falha);
  }
  return antigas;
}

/**
 * A conta desta página.
 *
 * - `servico`: o endereço do serviço de contas (sem ele, `entrar` recusa);
 * - `wasm()`: um operador novo da conta no `.wasm` (`conta_operar`);
 * - `buscar`, `acaso(n)`, `agora()`, `antigas()`, `amigosDaPagina()`: o
 *   `fetch`, o `crypto.getRandomValues`, o relógio, as chaves antigas e os
 *   amigos desta página, trocados na bancada;
 * - `perfilNaPagina(perfil, abrirImagem)`: leva o perfil da conta ao padrão
 *   desta origem (`aplicarOPerfilDaContaNaOrigem`, da `ponte-web.js`) e diz se
 *   ele mudou.
 */
function criarContaDaPagina({
  servico = urlDoServicoDeContas(),
  wasm = wasmNovoDaConta,
  buscar = (...args) => fetch(...args),
  acaso = (n) => crypto.getRandomValues(new Uint8Array(n)),
  agora = () => Date.now(),
  antigas = chavesAntigasDaPagina,
  amigosDaPagina = () => contatosPessoaisWeb(true),
  perfilNaPagina = (perfil, abrirImagem) =>
    (typeof aplicarOPerfilDaContaNaOrigem === "function" ? aplicarOPerfilDaContaNaOrigem(perfil, abrirImagem) : false),
} = {}) {
  /** A conta aberta, só na memória: `null` fora dela. */
  let aberta = null;
  /** O operador das listas: um `.wasm` leve, sem o Argon2id. */
  let operadorDasListas = null;
  let ultimoMotivo = null;
  let sincronizando = null;

  const avisar = () => {
    if (typeof document === "object") document.dispatchEvent(new CustomEvent("seele:conta-web"));
  };

  async function pedir(metodo, caminho, corpo, sessao = null) {
    const controle = new AbortController();
    const relogio = setTimeout(() => controle.abort(), PRAZO_DO_PEDIDO_DA_CONTA_MS);
    let resposta;
    try {
      resposta = await buscar(`${servico}${caminho}`, {
        method: metodo,
        headers: {
          ...(corpo !== undefined ? { "content-type": "application/json" } : {}),
          ...(sessao ? { authorization: `Bearer ${sessao}` } : {}),
        },
        body: corpo !== undefined ? JSON.stringify(corpo) : undefined,
        credentials: "omit",
        signal: controle.signal,
      });
    } catch {
      throw "sem-rede";
    } finally {
      clearTimeout(relogio);
    }
    let lido = null;
    try { lido = await resposta.json(); } catch { lido = null; }
    if (resposta.ok) return lido ?? {};
    throw { status: resposta.status, erro: lido?.erro ?? null };
  }

  function motivoDaRecusa(falha) {
    if (typeof falha === "string") return falha;
    if (falha?.status === 401) return "senha-errada";
    if (falha?.status === 403 && falha.erro === "email_nao_confirmado") return "email-nao-confirmado";
    if (falha?.status === 429) return "muitas-tentativas";
    return "desconhecida";
  }

  async function listas() {
    if (!operadorDasListas) operadorDasListas = await wasm();
    return operadorDasListas;
  }

  /** Importa a identidade aberta no WebCrypto: a privada não sai mais dele. */
  async function parDoWebCrypto(pkcs8, publica) {
    const privateKey = await crypto.subtle.importKey("pkcs8", deBase64url(pkcs8), { name: "Ed25519" }, false, ["sign"]);
    const publicKey = await crypto.subtle.importKey("raw", Uint8Array.from(publica), { name: "Ed25519" }, true, ["verify"]);
    return { privateKey, publicKey };
  }

  async function arquivarAsChavesAntigas() {
    const copias = await antigas();
    if (copias.length === 0) return;
    const quando = agora();
    await noBancoDaContaWeb("arquivo", "readwrite", (loja) => {
      for (const copia of copias) {
        const pedido = loja.get(copia.id);
        pedido.onsuccess = () => {
          if (!pedido.result) loja.put({ ...copia, arquivadaEm: quando });
          // Uma cópia de antes que tenha levado a senha a perde aqui.
          else if (pedido.result.registro?.senha) loja.put({ ...pedido.result, registro: { ...pedido.result.registro, senha: null } });
        };
      }
      return null;
    });
  }

  async function lembrar() {
    const embrulho = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
    const iv = acaso(12);
    const cifrada = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, embrulho, deBase64url(aberta.identidade));
    await noBancoDaContaWeb("lembrada", "readwrite", (loja) => loja.put({
      id: "conta",
      email: aberta.email,
      sessao: aberta.sessao,
      publica: aberta.publica,
      chave: aberta.chave,
      embrulho,
      iv,
      identidadeCifrada: cifrada,
      lista: aberta.lista,
    }));
  }

  async function regravarALembranca() {
    if (!aberta?.lembrada) return;
    try {
      await noBancoDaContaWeb("lembrada", "readwrite", (loja) => {
        const pedido = loja.get("conta");
        pedido.onsuccess = () => { if (pedido.result) loja.put({ ...pedido.result, lista: aberta.lista }); };
        return pedido;
      });
    } catch (falha) {
      console.warn("conta: a lista lembrada não foi regravada:", falha);
    }
  }

  function aplicar(resposta) {
    aberta.lista = resposta.lista;
    aberta.servidores = resposta.servidores ?? [];
    aberta.amigos = resposta.amigos ?? [];
    aberta.perfil = resposta.perfil ?? null;
  }

  /**
   * **Logou, traz o perfil** (pedido do dono de 05/12: entrou pelo navegador e
   * não veio nem o nome, nem a foto). O perfil das listas vai ao padrão desta
   * origem (`perfilNaPagina`); as imagens vêm do cofre da conta
   * (`GET /v1/imagens/{id}`), abertas pelo `imagem_abrir` com a chave das
   * listas, e o sha256 aberto tem de ser o do perfil. Mudou: a tela relê
   * (`seele://perfil-padrao-da-conta`, o mesmo evento do app).
   */
  async function trazerOPerfil(operar) {
    const perfil = aberta?.perfil;
    if (!perfil) return;
    const { sessao, identidade } = aberta;
    const abrirImagem = async (imagem) => {
      const controle = new AbortController();
      const relogio = setTimeout(() => controle.abort(), PRAZO_DO_PEDIDO_DA_CONTA_MS);
      let cifrado;
      try {
        const resposta = await buscar(`${servico}/v1/imagens/${encodeURIComponent(imagem.id)}`, {
          method: "GET",
          headers: { authorization: `Bearer ${sessao}` },
          credentials: "omit",
          signal: controle.signal,
        });
        if (!resposta.ok) throw { status: resposta.status };
        cifrado = new Uint8Array(await resposta.arrayBuffer());
      } finally {
        clearTimeout(relogio);
      }
      const aberto = operar({ acao: "imagem_abrir", identidade, cifrado: base64url(cifrado) });
      if (aberto.erro) throw aberto.erro;
      if (aberto.sha256 !== String(imagem.sha256 ?? "").toLowerCase()) throw "imagem-de-outro";
      return { bytes: deBase64url(aberto.bytes), tipo: aberto.tipo };
    };
    if ((await perfilNaPagina(perfil, abrirImagem)) && typeof emitirNaPonte === "function") {
      emitirNaPonte("seele://perfil-padrao-da-conta", null);
    }
  }

  /** Sobe o que mudou aqui e ainda não subiu. */
  async function enviar(operar) {
    const enviada = aberta.lista;
    let envio = operar({ acao: "listas_enviar", identidade: aberta.identidade, lista: enviada, acaso: base64url(acaso(ACASO_POR_ITEM * 16)) });
    if (envio.erro === "acaso-curto") {
      envio = operar({ acao: "listas_enviar", identidade: aberta.identidade, lista: enviada, acaso: base64url(acaso(envio.precisa)) });
    }
    if (envio.erro) throw envio.erro;
    if (envio.pedido.itens.length === 0) return;
    const sessao = aberta.sessao;
    const gravou = await pedir("POST", "/v1/listas", envio.pedido, sessao);
    if (!aberta || aberta.sessao !== sessao) return;
    const depois = operar({ acao: "listas_enviado", identidade: aberta.identidade, lista: aberta.lista, enviada, resposta: gravou });
    if (depois.erro) throw depois.erro;
    aplicar(depois);
  }

  /** Traz o que mudou na conta; ao entrar, soma os amigos desta página. */
  async function sincronizar({ somarAmigosDaPagina = false } = {}) {
    if (!aberta) return;
    if (sincronizando) return sincronizando;
    sincronizando = (async () => {
      const sessao = aberta.sessao;
      const operar = await listas();
      const desde = aberta.lista?.versao ?? 0;
      let veio;
      try {
        veio = await pedir("GET", `/v1/listas?desde=${desde}`, undefined, sessao);
      } catch (falha) {
        if (falha?.status === 401) {
          await fechar("sessao-encerrada");
          return;
        }
        throw falha;
      }
      if (!aberta || aberta.sessao !== sessao) return;
      const juntou = operar({ acao: "listas_juntar", identidade: aberta.identidade, lista: aberta.lista, resposta: veio });
      if (juntou.erro) throw juntou.erro;
      aplicar(juntou);
      if (somarAmigosDaPagina) {
        let daPagina = [];
        try { daPagina = await amigosDaPagina(); } catch { daPagina = []; }
        const naConta = new Set(aberta.amigos.map((amigo) => amigo.codigo));
        for (const contato of daPagina) {
          if (!contato?.codigo || naConta.has(contato.codigo)) continue;
          const nome = String(contato.nome || contato.apelido || contato.codigo);
          const mudou = operar({
            acao: "listas_mudar", identidade: aberta.identidade, lista: aberta.lista,
            conteudo: { tipo: "amigo", codigo: contato.codigo, nome }, agora_ms: agora(), aparelho: APARELHO_DA_PAGINA,
          });
          if (mudou.erro) continue;
          aplicar(mudou);
          naConta.add(contato.codigo);
        }
      }
      await enviar(operar);
      await regravarALembranca();
      if (aberta?.sessao === sessao) {
        try {
          await trazerOPerfil(operar);
        } catch (falha) {
          console.warn("conta: o perfil da conta não veio para a página:", falha);
        }
      }
      avisar();
    })().finally(() => { sincronizando = null; });
    return sincronizando;
  }

  async function fechar(motivo) {
    const havia = Boolean(aberta);
    aberta = null;
    operadorDasListas = null;
    ultimoMotivo = motivo;
    try {
      await noBancoDaContaWeb("lembrada", "readwrite", (loja) => loja.delete("conta"));
    } catch (falha) {
      console.warn("conta: a lembrança não foi apagada:", falha);
    }
    if (havia && typeof identidadeDaPagina === "function") {
      await identidadeDaPagina().then((identidade) => identidade.esquecerAsSenhasDaConta())
        .catch((falha) => console.warn("conta: as senhas de servidor não foram apagadas:", falha));
    }
    avisar();
  }

  /** Entra na conta. `{ok: true}` ou `{erro}`, com os códigos de `FRASES_DA_CONTA_WEB.recusas`. */
  async function entrar({ email, senha, lembrar: lembrarNoNavegador = false }) {
    email = String(email ?? "").trim();
    if (!servico) return { erro: "sem-servico" };
    if (!email) return { erro: "email-vazio" };
    if (!senha) return { erro: "senha-vazia" };
    let operar;
    try {
      operar = await wasm();
      const { sal } = await pedir("POST", "/v1/sal", { email });
      const derivou = operar({ acao: "derivar", senha, sal });
      if (derivou.erro) return { erro: derivou.erro === "senha-vazia" ? "senha-vazia" : "desconhecida" };
      const entrou = await pedir("POST", "/v1/entrar", { email, auth: derivou.auth, aparelho: APARELHO_DA_PAGINA });
      const aberto = operar({ acao: "abrir", cofre: entrou.cofre, chave_publica: entrou.chave_publica });
      if (aberto.erro) {
        // A sessão abriu e a chave não: ela não fica aberta à toa.
        pedir("POST", "/v1/sair", {}, entrou.sessao).catch(() => {});
        return { erro: "cofre" };
      }
      const chave = await parDoWebCrypto(aberto.pkcs8, aberto.publica);
      try {
        await arquivarAsChavesAntigas();
      } catch (falha) {
        console.warn("conta: as chaves antigas não foram para o arquivo:", falha);
      }
      aberta = {
        email,
        sessao: entrou.sessao,
        identidade: aberto.identidade,
        publica: aberto.publica,
        chave,
        lista: null,
        servidores: [],
        amigos: [],
        lembrada: false,
      };
      ultimoMotivo = null;
    } catch (falha) {
      return { erro: motivoDaRecusa(falha) };
    } finally {
      // O `.wasm` do Argon2id (64 MiB) vai embora com o operador.
      operar = null;
    }
    if (lembrarNoNavegador) {
      try {
        await lembrar();
        aberta.lembrada = true;
      } catch (falha) {
        console.warn("conta: não deu para lembrar neste navegador:", falha);
      }
    }
    avisar();
    sincronizar({ somarAmigosDaPagina: true }).catch((falha) => console.warn("conta: as listas não sincronizaram:", falha));
    return { ok: true };
  }

  /** Volta à conta lembrada neste navegador, se houver. */
  async function retomar() {
    if (aberta) return true;
    let lembrada = null;
    try {
      lembrada = await noBancoDaContaWeb("lembrada", "readonly", (loja) => loja.get("conta"));
    } catch {
      return false;
    }
    if (!lembrada?.chave?.privateKey || lembrada.chave.privateKey.extractable) return false;
    let identidade;
    try {
      const bytes = await crypto.subtle.decrypt({ name: "AES-GCM", iv: lembrada.iv }, lembrada.embrulho, lembrada.identidadeCifrada);
      identidade = base64url(new Uint8Array(bytes));
    } catch (falha) {
      console.warn("conta: a conta lembrada não abriu:", falha);
      return false;
    }
    if (aberta) return true;
    aberta = {
      email: lembrada.email,
      sessao: lembrada.sessao,
      identidade,
      publica: lembrada.publica,
      chave: lembrada.chave,
      lista: lembrada.lista ?? null,
      servidores: [],
      amigos: [],
      lembrada: true,
    };
    try {
      const operar = await listas();
      const vista = operar({ acao: "listas_juntar", identidade, lista: aberta.lista, resposta: { itens: [], versao: 0 } });
      if (!vista.erro) aplicar(vista);
    } catch (falha) {
      console.warn("conta: a lista lembrada não foi lida:", falha);
    }
    avisar();
    sincronizar().catch((falha) => console.warn("conta: as listas não sincronizaram:", falha));
    return true;
  }

  /** Sai: avisa o serviço (sem esperar por ele), esquece a chave e a lembrança. */
  async function sair() {
    const sessao = aberta?.sessao;
    if (sessao) pedir("POST", "/v1/sair", {}, sessao).catch(() => {});
    await fechar(null);
    return { ok: true };
  }

  /**
   * **Os servidores da VPS desta conta** (`GET /v1/servidores-na-vps`), para
   * a tela inicial (relato do dono de 05/12): os que têm código, na forma do
   * `ServidorNaVps` do app (`seele_core::conta::vps`). `[]` fora da conta.
   */
  async function servidoresNaVps() {
    if (!aberta) return [];
    const sessao = aberta.sessao;
    let veio;
    try {
      veio = await pedir("GET", "/v1/servidores-na-vps", undefined, sessao);
    } catch (falha) {
      if (falha?.status === 401) {
        await fechar("sessao-encerrada");
        return [];
      }
      throw falha;
    }
    if (!aberta || aberta.sessao !== sessao) return [];
    const nome = (aparencia) => (typeof aparencia?.nome === "string" ? aparencia.nome.trim() : "") || null;
    // Cada imagem da aparência real: o hash e o tipo, para o `imagemDaVps`
    // baixar; a que passou do teto foi guardada sem bytes, e fica de fora.
    const imagem = (dado) => {
      const sha256 = typeof dado?.sha256 === "string" ? dado.sha256.toLowerCase() : "";
      return /^[0-9a-f]{64}$/.test(sha256) && dado.grande_demais !== true ? { sha256, tipo: String(dado.tipo ?? "") } : null;
    };
    return (Array.isArray(veio?.servidores) ? veio.servidores : []).flatMap((servidor) => {
      const codigo = typeof servidor?.codigo_do_servidor === "string" ? servidor.codigo_do_servidor.trim().toUpperCase() : "";
      if (!CODIGO_DE_SERVIDOR_DA_VPS.test(codigo) || servidor.estado === "apagado") return [];
      return [{
        id: String(servidor.id ?? ""),
        codigo,
        nome: nome(servidor.aparencia_atual) ?? nome(servidor.aparencia_pendente),
        estado: String(servidor.estado ?? ""),
        // A aparência real (a do painel): o cartão da tela inicial a desenha
        // antes da primeira entrada (`imagemDaVps`).
        aparencia: {
          icone: imagem(servidor.aparencia_atual?.icone),
          icone_animado: imagem(servidor.aparencia_atual?.icone_animado),
          banner: imagem(servidor.aparencia_atual?.banner),
        },
      }];
    });
  }

  /**
   * **Uma imagem da aparência real de um servidor da VPS desta conta**
   * (`GET /v1/servidores-na-vps/{id}/imagem/{sha256}`, só para o titular), em
   * `data:` (a CSP da página só desenha `data:`), ou `null`. Os bytes têm de
   * ser do tipo de imagem e ter o hash pedido. Uma vez por hash nesta carga.
   */
  const imagensDaVps = new Map();
  function imagemDaVps(id, sha256) {
    if (!aberta || !id || !/^[0-9a-f]{64}$/.test(String(sha256 ?? ""))) return Promise.resolve(null);
    const sessao = aberta.sessao;
    let pedido = imagensDaVps.get(sha256);
    if (!pedido) {
      pedido = (async () => {
        const controle = new AbortController();
        const relogio = setTimeout(() => controle.abort(), PRAZO_DO_PEDIDO_DA_CONTA_MS);
        try {
          const resposta = await buscar(`${servico}/v1/servidores-na-vps/${encodeURIComponent(id)}/imagem/${sha256}`, {
            method: "GET",
            headers: { authorization: `Bearer ${sessao}` },
            credentials: "omit",
            signal: controle.signal,
          });
          if (!resposta.ok) throw { status: resposta.status };
          const tipo = (resposta.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
          if (!/^image\/(png|jpeg|gif|webp)$/.test(tipo)) return null;
          const bytes = new Uint8Array(await resposta.arrayBuffer());
          const digerido = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
          if ([...digerido].map((b) => b.toString(16).padStart(2, "0")).join("") !== sha256) return null;
          let binario = "";
          for (let i = 0; i < bytes.length; i += PEDACO_DO_BASE64) binario += String.fromCharCode(...bytes.subarray(i, i + PEDACO_DO_BASE64));
          return `data:${tipo};base64,${btoa(binario)}`;
        } finally {
          clearTimeout(relogio);
        }
      })();
      // A falha (sem rede, sessão vencida) não fica guardada: a próxima tenta de novo.
      pedido.catch(() => imagensDaVps.delete(sha256));
      imagensDaVps.set(sha256, pedido);
    }
    return pedido.catch(() => null);
  }

  /** O que a tela lê. Nunca a chave nem a sessão. */
  function ler() {
    if (!aberta) return { estado: "fora", servico: Boolean(servico), motivo: ultimoMotivo };
    return {
      estado: "dentro",
      email: aberta.email,
      publica: aberta.publica,
      lembrada: aberta.lembrada,
      servidores: aberta.servidores,
      amigos: aberta.amigos,
    };
  }

  /** A chave da conta aberta, como a `identidade-web.js` usa a dela; `null` fora. */
  function chaveAberta() {
    return aberta ? { id: "conta", chave: aberta.chave, publica: aberta.publica } : null;
  }

  /**
   * A chave de envelope da conta aberta (ADR 0076; `envelopeDaSementeWeb`),
   * derivada uma vez por abertura e guardada só na memória, cifrada pelo
   * WebCrypto como a de cada servidor; `null` fora da conta ou se não nasceu.
   */
  function envelopeAberto() {
    if (!aberta || typeof envelopeDaSementeWeb !== "function") return Promise.resolve(null);
    const desta = aberta;
    if (!desta.envelope) {
      const semente = deBase64url(desta.identidade);
      desta.envelope = envelopeDaSementeWeb(semente)
        .catch((falha) => {
          console.warn("conta: a chave de envelope da conta não nasceu:", falha);
          return null;
        })
        .finally(() => semente.fill(0));
    }
    return desta.envelope;
  }

  /**
   * **A espera longa da conta** (`GET /v1/eventos`, o contrato do tempo-real,
   * `seele-contas/src/eventos.rs`): com `marcas` `null`, as marcas de agora,
   * na hora; com as marcas da última vez, a resposta vem quando uma delas anda
   * (ou ao fim da espera do serviço, ~25 s). Devolve `{listas, aparencia,
   * conta, efeitos}`. Quem faz o laço é a `vigia-da-conta-web.js`; mudou,
   * ela chama o `sincronizar`, que traz o perfil e os servidores. Sessão
   * vencida: a conta fecha (`sessao-encerrada`, como nas listas) e a promessa
   * rejeita com `"sessao_vencida"`; fora
   * da conta, com `"sem-conta"`; sem rede ou no prazo, com `"sem-rede"`.
   */
  async function esperar(marcas = null) {
    const sessao = aberta?.sessao;
    if (!sessao) throw "sem-conta";
    const consulta = marcas
      ? `?${new URLSearchParams(["listas", "aparencia", "conta", "efeitos"].filter((k) => marcas[k] != null).map((k) => [k, String(marcas[k])]))}`
      : "";
    const controle = new AbortController();
    const relogio = setTimeout(() => controle.abort(), PRAZO_DA_ESPERA_DA_CONTA_MS);
    let resposta;
    try {
      resposta = await buscar(`${servico}/v1/eventos${consulta}`, {
        method: "GET",
        headers: { authorization: `Bearer ${sessao}` },
        credentials: "omit",
        signal: controle.signal,
      });
    } catch {
      throw "sem-rede";
    } finally {
      clearTimeout(relogio);
    }
    if (resposta.status === 401) {
      if (aberta?.sessao === sessao) await fechar("sessao-encerrada");
      throw "sessao_vencida";
    }
    if (!resposta.ok) throw { status: resposta.status };
    return resposta.json();
  }

  return { entrar, retomar, sair, sincronizar, esperar, ler, chaveAberta, envelopeAberto, servidoresNaVps, imagemDaVps, arquivo: () => noBancoDaContaWeb("arquivo", "readonly", (loja) => loja.getAll()) };
}

// ------------------------------------------------- a conta desta página

let contaDaPaginaAtual = null;
let contaRetomada = null;

/** A conta desta página, uma só, com a lembrada já retomada. */
function contaDaPagina() {
  if (!contaDaPaginaAtual) {
    contaDaPaginaAtual = criarContaDaPagina();
    contaRetomada = contaDaPaginaAtual.retomar().catch(() => false);
  }
  return contaDaPaginaAtual;
}

/**
 * A chave da conta aberta nesta página, para a `identidade-web.js` assinar com
 * ela; `null` sem conta (e no app, onde a conta é do C3).
 */
async function chaveDaContaNaPagina() {
  if (!PONTE_NO_LUGAR_DO_TAURI) return null;
  const conta = contaDaPagina();
  await contaRetomada;
  const aberta = conta.chaveAberta();
  // A chave de envelope vai junto da chave da conta: entrar com uma e
  // publicar a outra da página é o que deixava a página sem a chave do grupo
  // num servidor cego em que o app da mesma conta já entrou.
  return aberta ? { ...aberta, envelope: await conta.envelopeAberto() } : null;
}

/** Os amigos da conta aberta, na forma dos contatos da página; `[]` sem conta. */
function amigosDaContaNaPagina() {
  if (!PONTE_NO_LUGAR_DO_TAURI || !contaDaPaginaAtual) return [];
  const lido = contaDaPaginaAtual.ler();
  if (lido.estado !== "dentro") return [];
  return lido.amigos.map((amigo) => ({
    codigo: amigo.codigo,
    nome: amigo.nome || null,
    apelido: null,
    visto_em: null,
    direcao: null,
    bloqueado: false,
    amigo: true,
    alvo: `@${amigo.codigo}`,
    daConta: true,
    ePonte: Boolean(amigo.e_ponte),
  }));
}

// ------------------------------------------------------------ a aba CONTA

function desenharContaWeb() {
  const painel = document.getElementById("painel-conta-web");
  if (!painel) return;
  const conta = contaDaPagina();
  const lido = conta.ler();
  const fora = document.getElementById("conta-web-fora");
  const dentro = document.getElementById("conta-web-dentro");
  fora.hidden = lido.estado !== "fora";
  dentro.hidden = lido.estado !== "dentro";
  const status = document.getElementById("conta-web-status");
  if (lido.estado === "fora") {
    document.getElementById("conta-web-entrar").disabled = !lido.servico;
    document.getElementById("conta-web-sem-servico").hidden = lido.servico;
    if (lido.motivo) status.textContent = FRASES_DA_CONTA_WEB.recusas[lido.motivo] ?? FRASES_DA_CONTA_WEB.desconhecida;
    return;
  }
  document.getElementById("conta-web-quem").textContent = FRASES_DA_CONTA_WEB.dentro(lido.email);
  document.getElementById("conta-web-lembrada").textContent = lido.lembrada ? FRASES_DA_CONTA_WEB.lembrada : FRASES_DA_CONTA_WEB.soNaAba;
  const codigo = document.getElementById("conta-web-codigo");
  operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave: lido.publica })
    .then((texto) => { codigo.textContent = FRASES_DA_CONTA_WEB.seuCodigo(texto); })
    .catch(() => { codigo.textContent = ""; });

  const servidores = document.getElementById("conta-web-servidores");
  servidores.replaceChildren(...(lido.servidores.length === 0
    ? [itemSimples(FRASES_DA_CONTA_WEB.semServidores)]
    : lido.servidores.map(itemDoServidorDaConta)));
  const amigos = document.getElementById("conta-web-amigos");
  amigos.replaceChildren(...(lido.amigos.length === 0
    ? [itemSimples(FRASES_DA_CONTA_WEB.semAmigos)]
    : lido.amigos.map(itemDoAmigoDaConta)));
}

function itemSimples(texto) {
  const li = elemento("li", "server-dispositivo");
  li.append(elemento("span", "nota", texto));
  return li;
}

function itemDoServidorDaConta(servidor) {
  const li = elemento("li", "server-dispositivo mods-linha-gestao");
  li.dataset.servidorDaConta = servidor.chave;
  const nome = elemento("span", "server-dispositivo-nome", servidor.nome || servidor.chave);
  if (servidor.hospedado_em) nome.append(elemento("span", "nota", ` · ${FRASES_DA_CONTA_WEB.hospedadoEm(servidor.hospedado_em)}`));
  li.append(nome);
  const caminho = servidor.convite || servidor.endereco;
  if (caminho) {
    const botao = elemento("button", "botao-fantasma", FRASES_DA_CONTA_WEB.entrarNoServidor);
    botao.type = "button";
    botao.addEventListener("click", () => abrirOServidorDaConta(caminho));
    li.append(botao);
  }
  return li;
}

/**
 * **Abre um servidor da conta nesta página**: o convite, ou o endereço. Um
 * endereço `#CÓDIGO` (ADR 0069, a chave do servidor nos conhecidos do app) vira
 * o link curto `seele://CÓDIGO`, que é o que a identidade da página lê. Quem
 * conecta é o CONECTAR de sempre (`seele:link-do-navegador`). Também o clique
 * num cartão da conta ou da VPS na tela inicial (`camada-servidores.js`).
 */
async function abrirOServidorDaConta(caminho) {
  const texto = String(caminho ?? "").trim();
  const link = texto.startsWith("#") ? `seele://${texto.slice(1)}` : texto;
  try {
    const identidade = await identidadeDaPagina();
    await identidade.abrir(link);
    document.dispatchEvent(new Event("seele:link-do-navegador"));
  } catch (falha) {
    console.warn("conta: o servidor da conta não abriu:", falha);
  }
}

/**
 * **Os servidores da conta aberta** que a tela inicial da página mostra ao lado
 * dos dela (`conhecidos` da `ponte-web.js`): os que têm endereço, e não os
 * hospedados num aparelho (o banco não sai de lá). `[]` sem conta.
 */
function servidoresDaContaNaPagina() {
  if (!PONTE_NO_LUGAR_DO_TAURI || !contaDaPaginaAtual) return [];
  const lido = contaDaPaginaAtual.ler();
  if (lido.estado !== "dentro") return [];
  return lido.servidores.filter((servidor) => !servidor.hospedado_em && typeof servidor.endereco === "string" && servidor.endereco);
}

/**
 * O clique num cartão da conta na tela inicial: o cartão leva só a chave do
 * item, e o convite (um segredo) sai daqui, da conta aberta, direto para a
 * identidade, como no ENTRAR da aba CONTA.
 */
function abrirOServidorDaContaPelaChave(chave) {
  const servidor = servidoresDaContaNaPagina().find((s) => s.chave === chave);
  if (servidor) return abrirOServidorDaConta(servidor.convite || servidor.endereco);
  return undefined;
}

/**
 * **O link inteiro de um servidor da conta**, para o cartão da tela inicial
 * entrar direto, sem o diálogo. A sincronia do desktop grava o conhecido sem
 * convite (`do_conhecido`): a chave do item é a impressão do servidor, e o
 * endereço é o alvo, `IP:porta` ou `#CÓDIGO`. O endereço cru não é link no
 * navegador; com a impressão ao lado, é: `<origem>/#IP:porta?fp=…`,
 * a forma que o `ler_entrada` e o `analisar_convite` já leem. A origem é a do
 * `.wasm` (`origem_dos_links`), e não uma cópia daqui. `null` sem o servidor.
 */
async function linkDoServidorDaContaPelaChave(chave) {
  const servidor = servidoresDaContaNaPagina().find((s) => s.chave === chave);
  if (!servidor) return null;
  if (servidor.convite) return servidor.convite;
  const endereco = String(servidor.endereco ?? "").trim();
  if (endereco.startsWith("#")) return `seele://${endereco.slice(1)}`;
  if (!/^[0-9a-f]{64}$/i.test(String(servidor.chave ?? ""))) return null;
  const { origem_dos_links: origem } = await operarPessoalWeb({ acao: "configuracao" });
  return `${origem}/#${endereco}?fp=${servidor.chave.toLowerCase()}`;
}

function itemDoAmigoDaConta(amigo) {
  const li = elemento("li", "server-dispositivo");
  li.dataset.amigoDaConta = amigo.codigo;
  const nome = elemento("span", "server-dispositivo-nome", amigo.nome || amigo.codigo);
  nome.append(elemento("span", "mods-id", ` ${amigo.codigo}${amigo.e_ponte ? ` · ${FRASES_DA_CONTA_WEB.ePonte}` : ""}`));
  li.append(nome);
  return li;
}

function ligarAAbaContaWeb() {
  const secao = document.getElementById("secao-conta-web");
  const painel = document.getElementById("painel-conta-web");
  if (!secao || !painel) return;
  if (!PONTE_NO_LUGAR_DO_TAURI) {
    // No app, a conta é a aba CONTA do C3 (`painel-conta`).
    secao.closest("li")?.remove();
    painel.remove();
    return;
  }
  secao.closest("li").hidden = false;
  // O endereço de criar vem das frases, e não do `href` no HTML: a página do
  // app só nomeia arquivos de `ui/` (`the_page_loads_only_files_that_are_shipped`),
  // e um endereço de fora no HTML era lido como um arquivo que faltava.
  document.getElementById("conta-web-criar").href = FRASES_DA_CONTA_WEB.enderecoDeCriar;
  const status = document.getElementById("conta-web-status");
  const botao = document.getElementById("conta-web-entrar");
  const senha = document.getElementById("conta-web-senha");
  document.getElementById("conta-web-form").addEventListener("submit", async (evento) => {
    evento.preventDefault();
    botao.disabled = true;
    status.textContent = FRASES_DA_CONTA_WEB.entrando;
    const resposta = await contaDaPagina().entrar({
      email: document.getElementById("conta-web-email").value,
      senha: senha.value,
      lembrar: document.getElementById("conta-web-lembrar").checked,
    });
    // A senha não fica no campo, dê certo ou não.
    senha.value = "";
    botao.disabled = false;
    status.textContent = resposta.ok ? FRASES_DA_CONTA_WEB.sincronizando : (FRASES_DA_CONTA_WEB.recusas[resposta.erro] ?? FRASES_DA_CONTA_WEB.desconhecida);
    desenharContaWeb();
  });
  document.getElementById("conta-web-sair").addEventListener("click", async () => {
    await contaDaPagina().sair();
    status.textContent = FRASES_DA_CONTA_WEB.saiu;
    desenharContaWeb();
  });
  document.addEventListener("seele:conta-web", () => {
    if (contaDaPagina().ler().estado === "dentro" && status.textContent === FRASES_DA_CONTA_WEB.sincronizando) status.textContent = "";
    desenharContaWeb();
  });
  desenharContaWeb();
}

if (typeof document === "object") {
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ligarAAbaContaWeb);
  else ligarAAbaContaWeb();
}
// CONTA-WEB-FIM
