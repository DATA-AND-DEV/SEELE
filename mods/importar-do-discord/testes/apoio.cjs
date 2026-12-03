// O apoio dos testes do importador: um `buscar` que faz o papel do app (o
// token mora num cofre aqui, como no Rust, e nunca no importador) e um `seele`
// de mentira que confere os tetos do fio como o servidor conferiria.

"use strict";

const crypto = require("node:crypto");

const DATA_MINIMA = 1420070400;
const TETO_DO_PEDIDO_DO_MOD = 12 * 1024;

const bytes = (texto) => Buffer.byteLength(texto, "utf8");

/**
 * O `importar_buscar` do app, em node: só os hosts permitidos, o cabeçalho
 * posto aqui, o corpo até `teto` (192 KiB) e os cabeçalhos de taxa lidos.
 *
 * @param {object} opcoes
 * @param {string} opcoes.token o valor guardado no «cofre».
 * @param {string[]} [opcoes.hosts] os hosts permitidos (as «origens»).
 * @param {number} [opcoes.teto] o teto do corpo devolvido.
 * @param {(url: string) => object|null} [opcoes.falhar] devolve `{ erro }` para simular queda.
 */
function criarBuscar({ token, hosts = ["127.0.0.1"], teto = 192 * 1024, falhar = null }) {
  const pedidos = [];
  const buscar = async ({ url, chave, esquema }) => {
    pedidos.push({ url, chave, esquema });
    const falha = falhar?.(url);
    if (falha) return falha;
    const m = /^https?:\/\/([^/:]+)(?::\d+)?\//.exec(url);
    if (!m || !hosts.includes(m[1])) return { erro: "fora-das-origens" };
    const cab = {};
    if (chave) {
      if (chave !== "discord") return { erro: "sem-chave" };
      cab.authorization = `${esquema} ${token}`;
    }
    let r;
    try {
      r = await fetch(url, { headers: cab });
    } catch (_) {
      return { erro: "rede" };
    }
    const corpo = await r.text();
    if (bytes(corpo) > teto) return { erro: "grande-demais" };
    const num = (nome) => (r.headers.has(nome) ? Number(r.headers.get(nome)) : null);
    return {
      status: r.status,
      corpo,
      retryAfter: num("retry-after"),
      restantes: num("x-ratelimit-remaining"),
      reiniciaEm: num("x-ratelimit-reset-after"),
      global: r.headers.get("x-ratelimit-global") === "true",
    };
  };
  return { buscar, pedidos };
}

/**
 * Um servidor SEELE de mentira, com o que importa ao teste: idempotente pela
 * origem, só aceita autor importado, confere tetos e datas, liga a `cita`.
 *
 * @param {object} [opcoes]
 * @param {number} [opcoes.tetoDeAnexo] bytes (padrão 8 MiB).
 * @param {(verbo: string, n: number, args: object) => object|null} [opcoes.falhar] uma recusa para simular queda.
 */
function criarSeele(opcoes = {}) {
  const tetoDeAnexo = opcoes.tetoDeAnexo ?? 8 * 1024 * 1024;
  let seq = 1000;
  const cargos = new Map();
  const canais = new Map();
  const pessoas = new Map();
  const mensagens = new Map(); // `${canal}|${origem}` → mensagem
  const estado = new Map();
  const chamadas = [];
  const contagem = {};

  const recusaSimulada = (verbo, args) => {
    contagem[verbo] = (contagem[verbo] ?? 0) + 1;
    return opcoes.falhar?.(verbo, contagem[verbo], args) ?? null;
  };
  const registrar = (verbo, args) => {
    const texto = JSON.stringify(args);
    chamadas.push({ verbo, args: JSON.parse(texto) });
    // O teto de um pedido do MOD à janela.
    if (bytes(texto) > TETO_DO_PEDIDO_DO_MOD) throw new Error(`pedido ${verbo} com ${bytes(texto)} bytes`);
  };
  const origemOk = (o) => typeof o === "string" && o.length > 0 && bytes(o) <= 64;

  function gravarMensagem(canal, m, anexo) {
    if (!origemOk(m.origem)) return { erro: "origem-invalida" };
    if (bytes(m.corpo) > 4096) throw new Error(`corpo de ${bytes(m.corpo)} bytes`);
    const autor = [...pessoas.values()].find((p) => p.id === m.autor);
    if (!autor) return { erro: "autor-nao-importado" };
    if (m.emSegundos < DATA_MINIMA || m.emSegundos > Date.now() / 1000 + 86400) return { erro: "data-invalida" };
    const chave = `${canal}|${m.origem}`;
    if (mensagens.has(chave)) return { novo: false, id: mensagens.get(chave).id };
    const citada = m.cita ? mensagens.get(`${canal}|${m.cita}`) : null;
    const id = ++seq;
    mensagens.set(chave, { id, canal, ...m, ligadaA: citada ? citada.id : null, anexo: anexo ?? null });
    return { novo: true, id };
  }

  const seele = {
    async cargo(args) {
      registrar("cargo", args);
      const r = recusaSimulada("cargo", args);
      if (r) return r;
      if (!origemOk(args.origem)) return { erro: "origem-invalida" };
      if (!args.nome || bytes(args.nome) > 32) return { erro: "nome-invalido" };
      const ja = cargos.get(args.origem);
      if (ja) return { cargo: ja.id, novo: false };
      const id = ++seq;
      cargos.set(args.origem, { id, ...args });
      return { cargo: id, novo: true };
    },
    async canal(args) {
      registrar("canal", args);
      const r = recusaSimulada("canal", args);
      if (r) return r;
      if (!origemOk(args.origem)) return { erro: "origem-invalida" };
      if (!args.nome || bytes(args.nome) > 48) return { erro: "nome-invalido" };
      const existe = (id) => id == null || [...cargos.values()].some((c) => c.id === id);
      if (!existe(args.leituraExige) || !existe(args.escritaExige)) return { erro: "cargo-nao-existe" };
      const ja = canais.get(args.origem);
      const chave = args.tipo === "voz" ? "sala" : "canal";
      if (ja) return { [chave]: ja.id, novo: false };
      const id = ++seq;
      canais.set(args.origem, { id, ...args });
      return { [chave]: id, novo: true };
    },
    async pessoa(args) {
      registrar("pessoa", args);
      const r = recusaSimulada("pessoa", args);
      if (r) return r;
      if (!origemOk(args.origem)) return { erro: "origem-invalida" };
      if (!args.nome || bytes(args.nome) > 20) return { erro: "nome-invalido" };
      const figura = args.figura ? "ok" : "sem";
      const ja = pessoas.get(args.origem);
      if (ja) {
        ja.nome = args.nome;
        return { pessoa: ja.id, novo: false, figura };
      }
      const id = ++seq;
      pessoas.set(args.origem, { id, ...args });
      return { pessoa: id, novo: true, figura };
    },
    async historico(args) {
      registrar("historico", args);
      const r = recusaSimulada("historico", args);
      if (r) return r;
      const canal = [...canais.values()].find((c) => c.id === args.canal && c.tipo === "texto");
      if (!canal) return { erro: "canal-nao-existe" };
      if (!Array.isArray(args.mensagens) || args.mensagens.length === 0 || args.mensagens.length > 32) {
        throw new Error(`lote de ${args.mensagens?.length}`);
      }
      // O servidor confere o lote inteiro antes de gravar: uma recusa não grava nada.
      for (const m of args.mensagens) {
        if (!origemOk(m.origem)) return { erro: "origem-invalida" };
        if (![...pessoas.values()].some((p) => p.id === m.autor)) return { erro: "autor-nao-importado" };
        if (m.emSegundos < DATA_MINIMA) return { erro: "data-invalida" };
      }
      let gravadas = 0;
      let jaEstavam = 0;
      for (const m of args.mensagens) {
        const g = gravarMensagem(args.canal, m);
        if (g.erro) return g;
        if (g.novo) gravadas += 1;
        else jaEstavam += 1;
      }
      return { gravadas, jaEstavam };
    },
    async anexo(args) {
      registrar("anexo", args);
      const r = recusaSimulada("anexo", args);
      if (r) return r;
      const canal = [...canais.values()].find((c) => c.id === args.canal && c.tipo === "texto");
      if (!canal) return { erro: "canal-nao-existe" };
      if (args.tamanho > tetoDeAnexo) return { erro: "anexo-grande" };
      // O app baixaria da origem; aqui, também (o falso serve os bytes).
      const resposta = await fetch(args.url);
      if (!resposta.ok) return { erro: "rede" };
      const conteudo = Buffer.from(await resposta.arrayBuffer());
      const hash = crypto.createHash("sha256").update(conteudo).digest("hex");
      const g = gravarMensagem(args.canal, args.mensagem, { nome: args.nome, tipo: args.tipo, bytes: conteudo.length, hash });
      if (g.erro) return g;
      return { mensagem: g.id, novo: g.novo };
    },
    estado: {
      async ler(chave) {
        if (!/^[a-z0-9-]{1,64}$/.test(chave)) throw new Error(`chave de estado inválida: ${chave}`);
        return estado.has(chave) ? estado.get(chave) : null;
      },
      async gravar(chave, texto) {
        if (!/^[a-z0-9-]{1,64}$/.test(chave)) throw new Error(`chave de estado inválida: ${chave}`);
        if (typeof texto !== "string" || bytes(texto) > 8 * 1024) throw new Error("estado grande demais");
        estado.set(chave, texto);
        return null;
      },
    },
  };
  return { seele, cargos, canais, pessoas, mensagens, estado, chamadas, contagem };
}

/** Um `esperar` que não espera, e anota quanto pediriam. */
function criarEsperar() {
  const esperas = [];
  return { esperar: async (ms) => void esperas.push(ms), esperas };
}

module.exports = { criarBuscar, criarSeele, criarEsperar };
