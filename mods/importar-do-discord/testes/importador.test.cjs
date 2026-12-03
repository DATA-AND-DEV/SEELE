// O importador contra o falso Discord e um SEELE de mentira.
//
//   node --test mods/importar-do-discord/testes/

"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");

const { iniciar } = require(path.join(__dirname, "../../../ferramentas/falso-discord/servidor.cjs"));
const Importador = require("../cliente/importador.js");
const { criarBuscar, criarSeele, criarEsperar } = require("./apoio.cjs");

const TOKEN = "token-secreto-do-robo-1234567890";

/** Tudo que um teste precisa, de pé. */
async function montar(opcoes = {}) {
  const falso = await iniciar({ token: TOKEN, retryAfter: 0.05, ...(opcoes.falso ?? {}) });
  const b = criarBuscar({ token: TOKEN, ...(opcoes.buscar ?? {}) });
  const s = opcoes.s ?? criarSeele(opcoes.seele);
  const t = criarEsperar();
  const progresso = [];
  const imp = Importador.criarImportador({
    buscar: b.buscar,
    seele: s.seele,
    esperar: t.esperar,
    api: falso.api,
    cdn: falso.cdn,
    aoProgresso: (p) => progresso.push(p),
  });
  return { falso, b, s, t, imp, progresso };
}

/** As mensagens gravadas de um canal (pela origem do Discord), na ordem de data. */
function doCanal(s, idDoDiscord) {
  const canal = s.canais.get(`discord:${idDoDiscord}`);
  return [...s.mensagens.values()].filter((m) => m.canal === canal.id).sort((a, b) => a.emSegundos - b.emSegundos || a.id - b.id);
}

const ESCOLHAS = { cargos: true, canais: true, mensagens: true, anexos: true };

test("a importação inteira: cargos, canais, salas, pessoas, mensagens e anexos", async () => {
  const { falso, s, imp, t, b } = await montar();
  try {
    const servidores = await imp.servidores();
    assert.deepEqual(servidores, [{ id: falso.dados.GUILDA, nome: "Clube do Café" }]);
    const lido = await imp.ler(falso.dados.GUILDA);
    const rel = await imp.importar(lido, ESCOLHAS);

    assert.equal(rel.parou, null, rel.parou?.frase);
    assert.equal(rel.terminou, true);

    // Cargos: sem o @everyone e sem o de robô, na ordem (maior é mais alto).
    const cargos = [...s.cargos.values()].sort((a, b) => a.posicao - b.posicao);
    assert.deepEqual(cargos.map((c) => c.nome), ["Membro VIP", "Moderação", "Administração"]);
    assert.deepEqual(cargos[0].concede, ["ShareScreen", "ReadChannel", "ViewVoiceRoom", "WriteChannel", "AttachFile"]);
    assert.deepEqual(cargos[1].concede, ["Kick", "Ban", "ReadChannel", "ViewVoiceRoom", "WriteChannel", "RemoveMessage", "MovePerson"]);
    assert.deepEqual(cargos[2].concede, ["AdministerServer", "ManageVoiceRooms", "ManageRoles"]);
    assert.equal(rel.criados.cargos, 3);

    // Canais: os de texto e as salas, sem categoria, thread e fórum.
    const canais = [...s.canais.values()];
    assert.deepEqual(canais.filter((c) => c.tipo === "texto").map((c) => c.nome), ["sem-categoria", "geral", "avisos", "vip"]);
    assert.deepEqual(canais.filter((c) => c.tipo === "voz").map((c) => [c.nome, c.limite]), [["Sala de estar", 0], ["Palco", 10]]);
    assert.equal(rel.criados.canais, 4);
    assert.equal(rel.criados.salas, 2);
    // O #vip: só o VIP lê (um cargo só); escrever tinha dois cargos e ficou aberto.
    const vip = s.canais.get(`discord:${falso.dados.C.vip}`);
    assert.equal(vip.leituraExige, s.cargos.get("discord:200000000000000001").id);
    assert.equal(vip.escritaExige, null);

    // Pessoas: os três autores e o robô; o nome comprido cortado no teto.
    assert.equal(s.pessoas.size, 4);
    const carla = s.pessoas.get("discord:100000000000000003");
    assert.ok(Buffer.byteLength(carla.nome) <= 20);
    assert.equal(carla.nome, "Carla Souza com um n");
    assert.equal(carla.figura, null, "sem avatar, sem figura");
    assert.equal(s.pessoas.get("discord:100000000000000002").nome, "beto", "sem global_name, o username");
    assert.match(s.pessoas.get("discord:100000000000000001").figura, /\/avatars\/100000000000000001\/a1b2.*\.png$/);

    // Mensagens do #geral: 230 no Discord, 2 de sistema fora; uma longa em 2
    // partes e uma com dois anexos em 2 mensagens: 230 gravadas.
    const geral = doCanal(s, falso.dados.C.geral);
    assert.equal(geral.length, 230);
    assert.equal(doCanal(s, falso.dados.C.avisos).length, 3);
    assert.equal(doCanal(s, falso.dados.C.vip).length, 2);
    assert.equal(rel.criados.mensagens, 235);
    assert.equal(rel.criados.anexos, 3);
    const porNumero = (n) => geral.find((m) => m.origem === `discord:${falso.dados.mensagens[falso.dados.C.geral][n - 1].id}`);

    // A resposta: a citação no corpo e a ligação pela origem (inclusive a que cruza a página).
    const resposta = porNumero(10);
    assert.equal(resposta.corpo, "> Ana Lima: Mensagem 3 no #geral\nConcordo com isso!");
    assert.equal(resposta.ligadaA, porNumero(3).id);
    assert.equal(porNumero(150).ligadaA, porNumero(120).id);
    // O anexo pequeno junto do texto; os dois anexos em duas mensagens.
    assert.equal(porNumero(20).anexo.nome, "receita.txt");
    assert.equal(porNumero(20).corpo, "veja a receita");
    const dois = geral.filter((m) => m.origem.startsWith(porNumero(21).origem));
    assert.deepEqual(dois.map((m) => [m.origem.split(":").slice(2).join(":"), m.anexo?.nome]), [["", "foto.png"], ["2", "notas.txt"]].map(([s2, n]) => [s2, n]));
    // O grande: o link no corpo, sem anexo.
    assert.equal(porNumero(30).anexo, null);
    assert.match(porNumero(30).corpo, /^o vídeo da festa\n\[arquivo: video-da-festa\.mp4\] http:\/\/127\.0\.0\.1:\d+\/attachments\//);
    // Embed, figurinha, enquete, fixada, menções.
    assert.equal(porNumero(40).corpo, "olha esse site\nReceitas de café: https://exemplo.com.br/receitas");
    assert.equal(porNumero(50).corpo, "[figurinha: Gato dançando]");
    assert.equal(porNumero(60).corpo, "Enquete: Qual o melhor café?\n- Coado\n- Expresso");
    assert.equal(porNumero(70).corpo, "Regras do clube: sejam gentis.\n(fixada no Discord)");
    assert.equal(porNumero(220).corpo, "@Ana Lima leia o #avisos e chame a @Moderação");
    // A longa: duas partes, a segunda com `:p2`, as duas abaixo de 4 KiB.
    const longa = geral.filter((m) => m.origem.startsWith(porNumero(80).origem));
    assert.equal(longa.length, 2);
    assert.equal(longa[1].origem, `${porNumero(80).origem}:p2`);
    assert.equal(longa.map((m) => m.corpo).join(""), "ã".repeat(3000));
    // A data é a do Discord.
    assert.equal(porNumero(1).emSegundos, Date.UTC(2022, 0, 1, 13, 0, 0) / 1000);

    // O 429 foi respeitado: uma espera de 50 ms, e a página repetida.
    assert.equal(rel.esperasDoDiscord, 1);
    assert.ok(t.esperas.includes(50), `esperas: ${t.esperas}`);
    const limitado = falso.pedidos.filter((p) => p.status === 429);
    assert.equal(limitado.length, 1);
    assert.equal(falso.pedidos.filter((p) => p.caminho === limitado[0].caminho).length, 2, "o mesmo pedido de novo");
    // E o `remaining: 0` também (reset-after 0.02 → 20 ms).
    assert.ok(t.esperas.includes(20));

    // O cursor de cada canal ficou no estado, e as escolhas também.
    const ultimo = falso.dados.mensagens[falso.dados.C.geral].at(-1).id;
    assert.equal(s.estado.get(`canal-${falso.dados.C.geral}`), ultimo);
    assert.equal(JSON.parse(s.estado.get("escolhas")).guilda, falso.dados.GUILDA);

    // **O token nunca passou pelo importador**: nem nos pedidos ao SEELE, nem
    // no estado, nem nos pedidos de busca (que levam só o nome da chave).
    const tudo = JSON.stringify([s.chamadas, [...s.estado.entries()], b.pedidos]);
    assert.equal(tudo.includes(TOKEN), false);
    assert.ok(b.pedidos.every((p) => p.chave === "discord" && p.esquema === "Bot"));
  } finally {
    await falso.fechar();
  }
});

test("retomada: cair no meio da página 2 e rodar de novo não duplica nada", async () => {
  // O segundo lote da página 2 falha: a página 1 inteira e o primeiro lote
  // da 2 ficam gravados, mas o cursor fica no fim da 1.
  let falhar = true;
  let lotesDaPagina2 = 0;
  let pagina2 = new Set();
  const s = criarSeele({
    falhar: (verbo, _n, args) => {
      if (!falhar || verbo !== "historico") return null;
      if (!args.mensagens.some((m) => pagina2.has(m.origem.split(":").slice(0, 2).join(":")))) return null;
      lotesDaPagina2 += 1;
      return lotesDaPagina2 === 2 ? { erro: "rede" } : null;
    },
  });
  const primeira = await montar({ s });
  pagina2 = new Set(primeira.falso.dados.mensagens[primeira.falso.dados.C.geral].slice(100, 200).map((m) => `discord:${m.id}`));
  let lido;
  try {
    lido = await primeira.imp.ler(primeira.falso.dados.GUILDA);
    const rel = await primeira.imp.importar(lido, ESCOLHAS);
    assert.equal(rel.parou?.motivo, "rede");
    assert.match(rel.parou.frase, /continua de onde parou/);
    const pagina1 = primeira.falso.dados.mensagens[primeira.falso.dados.C.geral][99].id;
    assert.equal(s.estado.get(`canal-${primeira.falso.dados.C.geral}`), pagina1, "o cursor está no fim da página 1");
    assert.ok(rel.criados.mensagens > 100, "um pedaço da página 2 entrou");
  } finally {
    await primeira.falso.fechar();
  }

  falhar = false;
  const segunda = await montar({ s });
  try {
    const rel = await segunda.imp.importar(lido, ESCOLHAS);
    assert.equal(rel.parou, null, rel.parou?.frase);
    // O pedaço da página 2 que já tinha entrado volta como «já estava».
    assert.ok(rel.jaExistiam.mensagens > 0);
    assert.equal(rel.jaExistiam.cargos, 3);
    assert.equal(rel.criados.cargos, 0);
    // A página 1 não foi pedida de novo ao Discord.
    assert.ok(segunda.falso.pedidos.every((p) => !p.caminho.includes(`/channels/${segunda.falso.dados.C.geral}/messages?limit=100&after=0`)));
    // No fim: exatamente o mesmo que a importação inteira, sem uma duplicata.
    assert.equal(doCanal(s, segunda.falso.dados.C.geral).length, 230);
    assert.equal(s.mensagens.size, 235);
    const origens = [...s.mensagens.values()].map((m) => `${m.canal}|${m.origem}`);
    assert.equal(new Set(origens).size, origens.length);
  } finally {
    await segunda.falso.fechar();
  }
});

test("idempotência: rodar duas vezes não traz nada novo, com ou sem o estado", async () => {
  const { falso, s, imp } = await montar();
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    await imp.importar(lido, ESCOLHAS);
    const antes = s.mensagens.size;

    // Com o estado: os cursores dizem que não há página nova.
    const rel2 = await imp.importar(lido, ESCOLHAS);
    assert.equal(rel2.parou, null);
    assert.deepEqual(rel2.criados, { cargos: 0, canais: 0, salas: 0, pessoas: 0, mensagens: 0, anexos: 0 });
    assert.equal(rel2.jaExistiam.cargos, 3);
    assert.equal(rel2.jaExistiam.canais, 4);
    assert.equal(rel2.jaExistiam.salas, 2);

    // Sem o estado (outro computador do dono): o servidor responde «já estava».
    for (const chave of [...s.estado.keys()]) s.estado.delete(chave);
    const rel3 = await imp.importar(lido, ESCOLHAS);
    assert.equal(rel3.parou, null);
    assert.equal(rel3.criados.mensagens, 0);
    assert.equal(rel3.criados.anexos, 0);
    assert.equal(rel3.jaExistiam.mensagens, 235);
    assert.equal(s.mensagens.size, antes);
  } finally {
    await falso.fechar();
  }
});

test("429: espera o retry_after do corpo e repete o mesmo pedido", async () => {
  const { falso, imp, t } = await montar({ falso: { retryAfter: 1.25, zerarACada: 0 } });
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    const rel = await imp.importar(lido, { ...ESCOLHAS, quais: [falso.dados.C.geral] });
    assert.equal(rel.parou, null);
    assert.equal(rel.esperasDoDiscord, 1);
    // 1,25 s do corpo, e não o cabeçalho arredondado (2 s).
    assert.deepEqual(t.esperas, [1250]);
  } finally {
    await falso.fechar();
  }
});

test("429 sem fim: para com a frase certa, sem gravar o cursor adiante", async () => {
  const { falso, s, imp } = await montar({
    buscar: {
      falhar: (url) =>
        url.includes("/messages")
          ? { status: 429, corpo: JSON.stringify({ retry_after: 0.01, global: true }), retryAfter: 1, restantes: 0, reiniciaEm: 0.01, global: true }
          : null,
    },
  });
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    const rel = await imp.importar(lido, ESCOLHAS);
    assert.equal(rel.parou?.motivo, "limite-do-discord");
    assert.equal(s.estado.has(`canal-${falso.dados.C.geral}`), false);
  } finally {
    await falso.fechar();
  }
});

test("página grande demais para o produto: repete com 50, e o resultado é o mesmo", async () => {
  // Um teto de 40 KiB faz a página de 100 do #geral passar do limite.
  const { falso, s, imp, b } = await montar({ buscar: { teto: 40 * 1024 } });
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    const rel = await imp.importar(lido, ESCOLHAS);
    assert.equal(rel.parou, null, rel.parou?.frase);
    assert.ok(b.pedidos.some((p) => p.url.includes("limit=50")));
    assert.equal(doCanal(s, falso.dados.C.geral).length, 230);
  } finally {
    await falso.fechar();
  }
});

test("o relatório diz o que ficou de fora, e por quê", async () => {
  const { falso, imp } = await montar();
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    const rel = await imp.importar(lido, { ...ESCOLHAS, nomeDaCategoria: false });
    const fora = Object.fromEntries(rel.deFora.map((i) => [i.o_que, i]));

    assert.equal(fora["O cargo @everyone"].quantos, 1);
    assert.deepEqual(fora["Cargos de robô"].exemplos, ["Robô do Clube"]);
    assert.deepEqual(fora["Permissão «Mencionar todos»"].exemplos, ["Membro VIP"]);
    assert.match(fora["Permissão «Mencionar todos»"].porque, /não existe no SEELE/);
    assert.deepEqual(fora["Cor dos cargos"].exemplos, ["Membro VIP", "Moderação", "Administração"]);
    assert.deepEqual(fora["Threads"].exemplos, ["dúvida rápida"]);
    assert.deepEqual(fora["Fóruns"].exemplos, ["ajuda"]);
    assert.equal(fora["Categorias"].quantos, 2);
    assert.deepEqual(fora["Quem pode escrever num canal"].exemplos, ["vip"]);
    assert.equal(fora["Mensagens automáticas do Discord"].quantos, 2);
    assert.equal(fora["Figurinhas"].quantos, 1);
    assert.equal(fora["Enquetes"].quantos, 1);
    assert.equal(fora["Mensagens fixadas"].quantos, 1);
    assert.deepEqual(fora["Anexos grandes demais"].exemplos, ["video-da-festa.mp4"]);
    assert.equal(fora["Mensagens longas"].quantos, 1);

    const linhas = Importador.relatorioEmLinhas(rel);
    assert.equal(linhas[0], "A importação terminou.");
    assert.ok(linhas.includes("Trazidos agora: 3 cargos, 4 canais, 2 salas de voz, 4 pessoas, 235 mensagens, 3 anexos."), linhas.join("\n"));
    assert.ok(linhas.includes("#geral: 230 mensagens novas."));
    assert.ok(linhas.some((l) => l.startsWith("• Threads: 1 (dúvida rápida) — threads ficam de fora nesta versão")));
    assert.ok(linhas.some((l) => l.includes("O Discord pediu para esperar")));
  } finally {
    await falso.fechar();
  }
});

test("escolhas: só alguns canais, desde uma data, nome da categoria na frente, sem anexos", async () => {
  const { falso, s, imp } = await montar();
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    // Desde a mensagem 16 (de hora em hora a partir de 01/01/2022 12h).
    const desde = new Date(Date.UTC(2022, 0, 1, 12) + 16 * 3600 * 1000).toISOString();
    const rel = await imp.importar(lido, {
      cargos: false,
      canais: true,
      quais: [falso.dados.C.geral, falso.dados.C.vip],
      mensagens: true,
      anexos: false,
      desde,
      nomeDaCategoria: true,
    });
    assert.equal(rel.parou, null, rel.parou?.frase);
    assert.equal(s.cargos.size, 0);
    assert.deepEqual([...s.canais.values()].map((c) => c.nome), ["Conversa · geral", "Conversa · vip"]);
    // Sem cargos importados, o #vip não tem a quem exigir: fica aberto, e o relatório diz.
    assert.equal(s.canais.get(`discord:${falso.dados.C.vip}`).leituraExige, null);
    assert.ok(rel.deFora.some((i) => i.o_que === "Quem pode ler num canal"));
    // Da 16 à 230 são 215; a 210 é de sistema, e a 80 vira duas partes: 215.
    // Sem anexos, a 21 (dois arquivos) é uma mensagem só, com os dois links.
    const geral = doCanal(s, falso.dados.C.geral);
    assert.equal(geral.length, 215);
    assert.equal(doCanal(s, falso.dados.C.vip).length, 2);
    const vinte1 = geral.find((m) => m.origem === `discord:${falso.dados.mensagens[falso.dados.C.geral][20].id}`);
    assert.match(vinte1.corpo, /^\[arquivo: foto\.png\] http.*\n\[arquivo: notas\.txt\] http/);
    assert.equal(rel.criados.anexos, 0);
    assert.ok(rel.deFora.some((i) => i.o_que === "Anexos"));
  } finally {
    await falso.fechar();
  }
});

test("prévia: conta cargos, canais, salas e mensagens por página, com «mais de» no teto", async () => {
  const { falso, imp } = await montar({ falso: { limitar: false } });
  try {
    const lido = await imp.ler(falso.dados.GUILDA);
    const p = await imp.previa(lido, ESCOLHAS, { tetoDePaginas: 10 });
    assert.equal(p.cargos, 3);
    assert.equal(p.canais, 4);
    assert.equal(p.salas, 2);
    const porNome = Object.fromEntries(p.mensagens.map((m) => [m.nome, m]));
    assert.deepEqual([porNome.geral.quantas, porNome.geral.mais], [230, false]);
    assert.equal(porNome.avisos.quantas, 3);
    assert.equal(porNome["sem-categoria"].quantas, 0);
    assert.ok(p.deFora.some((i) => i.o_que === "Threads"));

    const curta = await imp.previa(lido, ESCOLHAS, { tetoDePaginas: 2 });
    const geral = curta.mensagens.find((m) => m.nome === "geral");
    assert.deepEqual([geral.quantas, geral.mais], [200, true]);
  } finally {
    await falso.fechar();
  }
});

test("chave errada: para com a frase do robô, sem tocar no SEELE", async () => {
  const falso = await iniciar({ token: "outro" });
  const b = criarBuscar({ token: TOKEN });
  const s = criarSeele();
  const imp = Importador.criarImportador({ buscar: b.buscar, seele: s.seele, esperar: async () => {}, api: falso.api, cdn: falso.cdn });
  try {
    await assert.rejects(imp.servidores(), (e) => e.motivo === "chave-recusada");
    assert.equal(s.chamadas.length, 0);
    assert.match(Importador.fraseDaParada("chave-recusada"), /aba «Bot»/);
  } finally {
    await falso.fechar();
  }
});

test("as peças puras: permissões, bytes, snowflakes e recusas", () => {
  const { mapearPermissoes, bytesUtf8, partirEmBytes, segundosDoSnowflake, snowflakeDaData, motivoDaRecusa } = Importador;
  // VIEW_CHANNEL + READ_MESSAGE_HISTORY (coberto) + CREATE_INSTANT_INVITE (sem equivalente).
  assert.deepEqual(mapearPermissoes(String((1n << 10n) | (1n << 16n) | 1n)), {
    concede: ["ReadChannel", "ViewVoiceRoom"],
    semEquivalente: ["Criar convite"],
  });
  assert.deepEqual(mapearPermissoes("lixo"), { concede: [], semEquivalente: [] });
  assert.equal(bytesUtf8("aã€😀"), 1 + 2 + 3 + 4);
  for (const parte of partirEmBytes("😀".repeat(2000), 4096)) assert.ok(bytesUtf8(parte) <= 4096);
  assert.equal(partirEmBytes("😀".repeat(2000), 4096).join(""), "😀".repeat(2000));
  const ms = Date.UTC(2023, 5, 1);
  const depois = String(((BigInt(ms) - 1420070400000n) << 22n) + 5n);
  assert.ok(BigInt(snowflakeDaData(ms)) < BigInt(depois));
  assert.equal(segundosDoSnowflake(depois), ms / 1000);
  assert.equal(snowflakeDaData(0), "0");
  assert.equal(motivoDaRecusa({ erro: "so-o-dono" }), "so-o-dono");
  assert.equal(motivoDaRecusa({ Recusado: { motivo: "anexo-grande" } }), "anexo-grande");
  assert.equal(motivoDaRecusa({ cargo: 3, novo: true }), null);
  assert.equal(motivoDaRecusa(null), null);
});
