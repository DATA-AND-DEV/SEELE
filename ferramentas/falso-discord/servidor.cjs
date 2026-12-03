#!/usr/bin/env node
// O falso Discord: um servidor HTTP local que responde como a API v10 do
// Discord, para testar o importador (o MOD `seele/importar-do-discord` e o
// `importar_buscar` do app) sem rede e sem robô de verdade.
//
// Só Node, sem dependência. Porta aleatória (ou `--porta`), em 127.0.0.1.
//
// # O que ele tem
//
// - uma guilda («Clube do Café»), com cargos (o `@everyone`, um de robô
//   `managed`, um com permissão sem equivalente no SEELE, o Administrador);
// - canais de todo tipo: categoria, texto, anúncios, voz, palco, fórum e uma
//   thread, e um canal com permissão por cargo;
// - **3 páginas de mensagens** no `#geral` (230 mensagens, 100 por página),
//   com respostas, um anexo pequeno, dois anexos numa mensagem só, um anexo
//   grande demais, um embed, uma figurinha, uma enquete, uma fixada, um texto
//   longo e mensagens de sistema;
// - avatares PNG e anexos, servidos sem cabeçalho (como a CDN);
// - **um 429** com `retry_after` (corpo e cabeçalho) na segunda página do
//   `#geral`, uma vez só;
// - os cabeçalhos `x-ratelimit-*`, e de vez em quando `remaining: 0`;
// - e a conferência de `Authorization: Bot <token>` em tudo que é `/api/v10`.
//
// # Como usar
//
//   node ferramentas/falso-discord/servidor.cjs [--porta 0] [--token falso-token-do-robo]
//
// imprime uma linha JSON `{ url, api, token }` e fica de pé até Ctrl-C. Ou,
// num teste node:
//
//   const { iniciar } = require(".../ferramentas/falso-discord/servidor.cjs");
//   const falso = await iniciar({ token: "t" });
//   // falso.api === "http://127.0.0.1:<porta>/api/v10"
//   await falso.fechar();
//
// A ordem das mensagens imita a do Discord: com `after`, a página traz as 100
// seguintes a `after`, **da mais nova para a mais antiga**. Quem importa
// precisa ordenar; o falso não facilita.

"use strict";

const http = require("node:http");

/** O token que vale quando ninguém escolhe outro. Não é segredo: é o falso. */
const TOKEN_PADRAO = "falso-token-do-robo";

/** O começo da era dos snowflakes do Discord (01/01/2015), em milissegundos. */
const EPOCA_DO_DISCORD = 1420070400000n;

/** Um snowflake a partir de uma data (ms) e de um número de sequência. */
function snowflake(ms, seq = 0) {
  return String(((BigInt(ms) - EPOCA_DO_DISCORD) << 22n) | BigInt(seq & 0xfff));
}

/** A data ISO de um snowflake, como o Discord manda em `timestamp`. */
function dataDoSnowflake(id) {
  const ms = Number((BigInt(id) >> 22n) + EPOCA_DO_DISCORD);
  return new Date(ms).toISOString().replace("Z", "+00:00");
}

/** Um PNG de 1×1 de verdade (vermelho), para os avatares. */
const PNG_1x1 = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==",
  "base64",
);

// Os bits de permissão que o falso usa (os mesmos da documentação do Discord).
const P = {
  KICK_MEMBERS: 1n << 1n,
  BAN_MEMBERS: 1n << 2n,
  ADMINISTRATOR: 1n << 3n,
  MANAGE_CHANNELS: 1n << 4n,
  STREAM: 1n << 9n,
  VIEW_CHANNEL: 1n << 10n,
  SEND_MESSAGES: 1n << 11n,
  MANAGE_MESSAGES: 1n << 13n,
  ATTACH_FILES: 1n << 15n,
  READ_MESSAGE_HISTORY: 1n << 16n,
  MENTION_EVERYONE: 1n << 17n,
  CONNECT: 1n << 20n,
  SPEAK: 1n << 21n,
  MOVE_MEMBERS: 1n << 24n,
  MANAGE_ROLES: 1n << 28n,
};
const perm = (...bits) => String(bits.reduce((a, b) => a | b, 0n));

/**
 * Os dados do falso, montados do zero a cada `iniciar` (deterministas: os
 * mesmos ids e os mesmos textos sempre).
 *
 * @param {string} base o endereço do próprio falso, para os `url` de anexo.
 */
function montarDados(base) {
  const GUILDA = "900000000000000001";
  const inicio = Date.UTC(2022, 0, 1, 12, 0, 0);

  const pessoas = {
    ana: { id: "100000000000000001", username: "ana.lima", global_name: "Ana Lima", avatar: "a1b2c3d4e5f60718293a4b5c6d7e8f90", bot: false },
    beto: { id: "100000000000000002", username: "beto", global_name: null, avatar: "0f1e2d3c4b5a69788796a5b4c3d2e1f0", bot: false },
    carla: { id: "100000000000000003", username: "carla_s", global_name: "Carla Souza com um nome comprido demais", avatar: null, bot: false },
  };
  const robo = { id: "100000000000000099", username: "Robô do Clube", global_name: null, avatar: null, bot: true };
  const autores = [pessoas.ana, pessoas.beto, pessoas.carla];

  const cargos = [
    { id: GUILDA, name: "@everyone", color: 0, position: 0, managed: false, permissions: perm(P.VIEW_CHANNEL, P.SEND_MESSAGES, P.READ_MESSAGE_HISTORY, P.CONNECT, P.SPEAK) },
    { id: "200000000000000001", name: "Membro VIP", color: 0xf1c40f, position: 1, managed: false, permissions: perm(P.VIEW_CHANNEL, P.SEND_MESSAGES, P.ATTACH_FILES, P.STREAM, P.MENTION_EVERYONE) },
    { id: "200000000000000002", name: "Moderação", color: 0x3498db, position: 2, managed: false, permissions: perm(P.KICK_MEMBERS, P.BAN_MEMBERS, P.MANAGE_MESSAGES, P.MOVE_MEMBERS, P.VIEW_CHANNEL, P.SEND_MESSAGES) },
    { id: "200000000000000003", name: "Robô do Clube", color: 0, position: 3, managed: true, tags: { bot_id: robo.id }, permissions: perm(P.VIEW_CHANNEL, P.READ_MESSAGE_HISTORY) },
    { id: "200000000000000004", name: "Administração", color: 0xe74c3c, position: 4, managed: false, permissions: perm(P.ADMINISTRATOR, P.MANAGE_ROLES, P.MANAGE_CHANNELS) },
  ];
  const VIP = cargos[1].id;
  const MOD = cargos[2].id;

  const C = {
    catConversa: "300000000000000001",
    geral: "300000000000000002",
    avisos: "300000000000000003",
    vip: "300000000000000004",
    catVoz: "300000000000000005",
    estar: "300000000000000006",
    palco: "300000000000000007",
    ajuda: "300000000000000008",
    thread: "300000000000000009",
    solto: "300000000000000010",
  };
  const canais = [
    { id: C.catConversa, type: 4, name: "Conversa", position: 0, parent_id: null, permission_overwrites: [] },
    { id: C.geral, type: 0, name: "geral", position: 0, parent_id: C.catConversa, permission_overwrites: [] },
    { id: C.avisos, type: 5, name: "avisos", position: 1, parent_id: C.catConversa, permission_overwrites: [] },
    {
      id: C.vip, type: 0, name: "vip", position: 2, parent_id: C.catConversa,
      permission_overwrites: [
        // `@everyone` não vê nem escreve; o VIP vê (um cargo só: vira «leitura exige»);
        // o VIP e a Moderação escrevem (dois cargos: não cabe, vai ao relatório).
        { id: GUILDA, type: 0, allow: "0", deny: perm(P.VIEW_CHANNEL, P.SEND_MESSAGES) },
        { id: VIP, type: 0, allow: perm(P.VIEW_CHANNEL, P.SEND_MESSAGES), deny: "0" },
        { id: MOD, type: 0, allow: perm(P.SEND_MESSAGES), deny: "0" },
      ],
    },
    { id: C.catVoz, type: 4, name: "Voz", position: 1, parent_id: null, permission_overwrites: [] },
    { id: C.estar, type: 2, name: "Sala de estar", position: 0, parent_id: C.catVoz, user_limit: 0, bitrate: 64000, permission_overwrites: [] },
    { id: C.palco, type: 13, name: "Palco", position: 1, parent_id: C.catVoz, user_limit: 10, bitrate: 64000, permission_overwrites: [] },
    { id: C.ajuda, type: 15, name: "ajuda", position: 3, parent_id: C.catConversa, permission_overwrites: [] },
    { id: C.thread, type: 11, name: "dúvida rápida", position: 0, parent_id: C.geral, permission_overwrites: [] },
    { id: C.solto, type: 0, name: "sem-categoria", position: 5, parent_id: null, permission_overwrites: [] },
  ];

  const mensagens = { [C.geral]: [], [C.avisos]: [], [C.vip]: [], [C.solto]: [] };
  const pins = { [C.geral]: [], [C.avisos]: [], [C.vip]: [], [C.solto]: [] };

  /** Uma mensagem como o Discord a manda. */
  function mensagem(canal, n, extra = {}) {
    const ms = inicio + n * 3600 * 1000;
    const autor = extra.author ?? autores[n % autores.length];
    return {
      id: snowflake(ms, n),
      channel_id: canal,
      type: 0,
      content: `Mensagem ${n} no #${canal === C.geral ? "geral" : "outro"}`,
      author: { ...autor },
      timestamp: dataDoSnowflake(snowflake(ms, n)),
      edited_timestamp: null,
      attachments: [],
      embeds: [],
      mentions: [],
      pinned: false,
      ...extra,
    };
  }
  let anexoSeq = 1;
  function anexo(canal, nome, tipo, tamanho, conteudo) {
    const id = String(400000000000000000n + BigInt(anexoSeq++));
    return {
      id,
      filename: nome,
      content_type: tipo,
      size: tamanho,
      url: `${base}/attachments/${canal}/${id}/${encodeURIComponent(nome)}`,
      proxy_url: `${base}/attachments/${canal}/${id}/${encodeURIComponent(nome)}`,
      // Os bytes que o falso serve (não vão ao JSON).
      _bytes: conteudo,
    };
  }

  // O #geral: 230 mensagens, três páginas de 100.
  const geral = mensagens[C.geral];
  for (let n = 1; n <= 230; n++) {
    let m = mensagem(C.geral, n);
    switch (n) {
      case 5: // alguém entrou: mensagem de sistema
        m = mensagem(C.geral, n, { type: 7, content: "" });
        break;
      case 10: { // resposta à 3
        const alvo = geral[2];
        m = mensagem(C.geral, n, {
          type: 19,
          content: "Concordo com isso!",
          message_reference: { message_id: alvo.id, channel_id: C.geral, guild_id: GUILDA },
          referenced_message: alvo,
        });
        break;
      }
      case 20: {
        const a = anexo(C.geral, "receita.txt", "text/plain; charset=utf-8", 22, Buffer.from("café com pão de queijo"));
        m = mensagem(C.geral, n, { content: "veja a receita", attachments: [a] });
        a.size = a._bytes.length;
        break;
      }
      case 21: {
        const a = anexo(C.geral, "foto.png", "image/png", PNG_1x1.length, PNG_1x1);
        const b = anexo(C.geral, "notas.txt", "text/plain", 5, Buffer.from("notas"));
        m = mensagem(C.geral, n, { content: "", attachments: [a, b] });
        break;
      }
      case 30: {
        const a = anexo(C.geral, "video-da-festa.mp4", "video/mp4", 50 * 1024 * 1024, Buffer.from("não é um vídeo de verdade"));
        m = mensagem(C.geral, n, { content: "o vídeo da festa", attachments: [a] });
        break;
      }
      case 40:
        m = mensagem(C.geral, n, {
          content: "olha esse site",
          embeds: [{ type: "link", url: "https://exemplo.com.br/receitas", title: "Receitas de café" }],
        });
        break;
      case 50:
        m = mensagem(C.geral, n, { content: "", sticker_items: [{ id: "500000000000000001", name: "Gato dançando", format_type: 1 }] });
        break;
      case 60:
        m = mensagem(C.geral, n, {
          content: "",
          poll: {
            question: { text: "Qual o melhor café?" },
            answers: [
              { answer_id: 1, poll_media: { text: "Coado" } },
              { answer_id: 2, poll_media: { text: "Expresso" } },
            ],
            allow_multiselect: false,
          },
        });
        break;
      case 70:
        m = mensagem(C.geral, n, { content: "Regras do clube: sejam gentis.", pinned: true });
        pins[C.geral].push(m);
        break;
      case 80: // um texto longo (Nitro): 3000 «ã» são 6000 bytes
        m = mensagem(C.geral, n, { content: "ã".repeat(3000) });
        break;
      case 150: { // resposta que cruza a página (à 120)
        const alvo = geral[119];
        m = mensagem(C.geral, n, {
          type: 19,
          content: "Respondendo lá de trás",
          message_reference: { message_id: alvo.id, channel_id: C.geral, guild_id: GUILDA },
          referenced_message: alvo,
        });
        break;
      }
      case 210: // aviso de mensagem fixada: sistema
        m = mensagem(C.geral, n, { type: 6, content: "" });
        break;
      case 220:
        m = mensagem(C.geral, n, {
          content: `<@${pessoas.ana.id}> leia o <#${C.avisos}> e chame a <@&${MOD}>`,
          mentions: [{ ...pessoas.ana }],
        });
        break;
      case 225: // uma do robô
        m = mensagem(C.geral, n, { author: { ...robo }, content: "Bom dia, clube!" });
        break;
      default:
        break;
    }
    geral.push(m);
  }

  // O #avisos e o #vip: poucas mensagens.
  for (let n = 1; n <= 3; n++) mensagens[C.avisos].push(mensagem(C.avisos, 1000 + n, { content: `Aviso ${n}` }));
  for (let n = 1; n <= 2; n++) mensagens[C.vip].push(mensagem(C.vip, 2000 + n, { content: `Só para VIPs ${n}` }));

  const guilda = {
    id: GUILDA,
    name: "Clube do Café",
    icon: null,
    owner_id: pessoas.ana.id,
    roles: cargos,
    approximate_member_count: 4,
  };

  return { GUILDA, C, guilda, cargos, canais, mensagens, pins, pessoas, robo };
}

/** Lê o corpo de um pedido (o falso só aceita GET; o corpo é ignorado). */
function responderJson(res, status, corpo, cabecalhos = {}) {
  const texto = JSON.stringify(corpo, (k, v) => (k === "_bytes" ? undefined : v));
  res.writeHead(status, {
    "content-type": "application/json",
    "content-length": Buffer.byteLength(texto),
    ...cabecalhos,
  });
  res.end(texto);
}

/**
 * Põe o falso Discord de pé.
 *
 * @param {object} [opcoes]
 * @param {string} [opcoes.token] o token que vale (`Authorization: Bot <token>`).
 * @param {number} [opcoes.porta] 0 para aleatória.
 * @param {number} [opcoes.retryAfter] os segundos do 429 (padrão 0.05).
 * @param {boolean} [opcoes.limitar] responder o 429 na 2ª página (padrão sim).
 * @param {number} [opcoes.zerarACada] a cada quantos pedidos `remaining: 0` (padrão 7; 0 desliga).
 * @returns {Promise<{url: string, api: string, cdn: string, token: string,
 *   pedidos: Array<{metodo: string, caminho: string, status: number}>,
 *   dados: object, fechar: () => Promise<void>, rearmar429: () => void}>}
 */
async function iniciar(opcoes = {}) {
  const token = opcoes.token ?? TOKEN_PADRAO;
  const retryAfter = opcoes.retryAfter ?? 0.05;
  const limitar = opcoes.limitar ?? true;
  const zerarACada = opcoes.zerarACada ?? 7;

  const pedidos = [];
  let contador = 0;
  let ja429 = false;
  const paginasPorCanal = new Map();
  let dados = null;
  let base = "";

  const servidor = http.createServer((req, res) => {
    const u = new URL(req.url, "http://falso");
    const caminho = u.pathname;
    const registro = { metodo: req.method, caminho: caminho + u.search, status: 0 };
    pedidos.push(registro);
    const enviar = (status, corpo, cab) => {
      registro.status = status;
      responderJson(res, status, corpo, cab);
    };

    if (req.method !== "GET") return enviar(405, { message: "405: Method Not Allowed", code: 0 });

    // ---- a «CDN»: sem cabeçalho de autorização, como a de verdade ----
    let m = caminho.match(/^\/avatars\/(\d+)\/([0-9a-f]+)\.png$/);
    if (m) {
      const existe = Object.values(dados.pessoas).some((p) => p.id === m[1] && p.avatar === m[2]);
      if (!existe) return enviar(404, { message: "404: Not Found", code: 0 });
      registro.status = 200;
      res.writeHead(200, { "content-type": "image/png", "content-length": PNG_1x1.length });
      return res.end(PNG_1x1);
    }
    m = caminho.match(/^\/attachments\/(\d+)\/(\d+)\/(.+)$/);
    if (m) {
      const lista = dados.mensagens[m[1]] ?? [];
      for (const msg of lista) {
        for (const a of msg.attachments) {
          if (a.id === m[2]) {
            registro.status = 200;
            const tipo = a.content_type ?? "application/octet-stream";
            res.writeHead(200, { "content-type": tipo, "content-length": a._bytes.length });
            return res.end(a._bytes);
          }
        }
      }
      return enviar(404, { message: "404: Not Found", code: 0 });
    }

    // ---- a API ----
    if (!caminho.startsWith("/api/v10/")) return enviar(404, { message: "404: Not Found", code: 0 });
    if (req.headers.authorization !== `Bot ${token}`) {
      return enviar(401, { message: "401: Unauthorized", code: 0 });
    }

    contador += 1;
    const zerar = zerarACada > 0 && contador % zerarACada === 0;
    const taxa = {
      "x-ratelimit-limit": "5",
      "x-ratelimit-remaining": zerar ? "0" : "4",
      "x-ratelimit-reset-after": zerar ? "0.02" : "1",
      "x-ratelimit-bucket": "falso",
    };
    const rota = caminho.slice("/api/v10".length);
    const { GUILDA } = dados;

    if (rota === "/users/@me") {
      return enviar(200, { ...dados.robo }, taxa);
    }
    if (rota === "/users/@me/guilds") {
      return enviar(200, [{ id: GUILDA, name: dados.guilda.name, icon: null, owner: false, permissions: "66560" }], taxa);
    }
    m = rota.match(/^\/guilds\/(\d+)(\/roles|\/channels)?$/);
    if (m) {
      if (m[1] !== GUILDA) return enviar(404, { message: "Unknown Guild", code: 10004 }, taxa);
      if (m[2] === "/roles") return enviar(200, dados.cargos, taxa);
      if (m[2] === "/channels") return enviar(200, dados.canais, taxa);
      return enviar(200, dados.guilda, taxa);
    }
    m = rota.match(/^\/channels\/(\d+)\/(messages|pins)$/);
    if (m) {
      const canal = dados.canais.find((c) => c.id === m[1]);
      if (!canal) return enviar(404, { message: "Unknown Channel", code: 10003 }, taxa);
      if (!(m[1] in dados.mensagens)) return enviar(403, { message: "Missing Access", code: 50001 }, taxa);
      if (m[2] === "pins") return enviar(200, dados.pins[m[1]], taxa);

      const vezes = (paginasPorCanal.get(m[1]) ?? 0) + 1;
      paginasPorCanal.set(m[1], vezes);
      // **O 429**: a segunda página do #geral, uma vez só.
      if (limitar && !ja429 && m[1] === dados.C.geral && vezes === 2) {
        ja429 = true;
        return enviar(
          429,
          { message: "You are being rate limited.", retry_after: retryAfter, global: false },
          { ...taxa, "retry-after": String(Math.max(1, Math.ceil(retryAfter))), "x-ratelimit-remaining": "0", "x-ratelimit-reset-after": String(retryAfter), "x-ratelimit-scope": "user" },
        );
      }

      const limite = Math.min(100, Math.max(1, Number(u.searchParams.get("limit") ?? 50) || 50));
      const after = u.searchParams.get("after");
      const before = u.searchParams.get("before");
      let lista = dados.mensagens[m[1]].slice().sort((a, b) => (BigInt(a.id) < BigInt(b.id) ? -1 : 1));
      let pagina;
      if (after != null) {
        const corte = BigInt(after);
        pagina = lista.filter((x) => BigInt(x.id) > corte).slice(0, limite);
      } else if (before != null) {
        const corte = BigInt(before);
        lista = lista.filter((x) => BigInt(x.id) < corte);
        pagina = lista.slice(Math.max(0, lista.length - limite));
      } else {
        pagina = lista.slice(Math.max(0, lista.length - limite));
      }
      // Como o Discord: da mais nova para a mais antiga.
      pagina.reverse();
      return enviar(200, pagina, taxa);
    }

    return enviar(404, { message: "404: Not Found", code: 0 }, taxa);
  });

  await new Promise((resolve, reject) => {
    servidor.once("error", reject);
    servidor.listen(opcoes.porta ?? 0, "127.0.0.1", resolve);
  });
  const { port } = servidor.address();
  base = `http://127.0.0.1:${port}`;
  dados = montarDados(base);

  return {
    url: base,
    api: `${base}/api/v10`,
    cdn: base,
    token,
    pedidos,
    dados,
    rearmar429() {
      ja429 = false;
      paginasPorCanal.clear();
    },
    fechar() {
      return new Promise((resolve) => {
        servidor.closeAllConnections?.();
        servidor.close(() => resolve());
      });
    },
  };
}

module.exports = { iniciar, snowflake, dataDoSnowflake, TOKEN_PADRAO, PNG_1x1 };

if (require.main === module) {
  const args = process.argv.slice(2);
  const valor = (nome) => {
    const i = args.indexOf(nome);
    return i >= 0 ? args[i + 1] : undefined;
  };
  iniciar({
    porta: valor("--porta") ? Number(valor("--porta")) : 0,
    token: valor("--token") ?? TOKEN_PADRAO,
  }).then((falso) => {
    process.stdout.write(`${JSON.stringify({ url: falso.url, api: falso.api, token: falso.token })}\n`);
  });
}
