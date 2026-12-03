// O falso Discord se comporta como o importador espera dele: confere o token,
// pagina como a v10 (da mais nova para a mais antiga), responde o 429 uma vez
// e serve avatar e anexo sem cabeçalho.
//
//   node --test ferramentas/falso-discord/

"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { iniciar } = require("./servidor.cjs");

async function get(falso, caminho, { token = falso.token } = {}) {
  const r = await fetch(falso.api + caminho, { headers: token ? { authorization: `Bot ${token}` } : {} });
  return { status: r.status, corpo: await r.json(), cab: r.headers };
}

test("sem o token, ou com outro, é 401", async () => {
  const falso = await iniciar({ token: "certo" });
  try {
    assert.equal((await get(falso, "/users/@me/guilds", { token: null })).status, 401);
    assert.equal((await get(falso, "/users/@me/guilds", { token: "errado" })).status, 401);
    const ok = await get(falso, "/users/@me/guilds");
    assert.equal(ok.status, 200);
    assert.equal(ok.corpo[0].name, "Clube do Café");
  } finally {
    await falso.fechar();
  }
});

test("três páginas no #geral, da mais nova para a mais antiga, com um 429 na segunda", async () => {
  const falso = await iniciar({ token: "t", retryAfter: 0.01 });
  try {
    const canal = falso.dados.C.geral;
    const p1 = await get(falso, `/channels/${canal}/messages?limit=100&after=0`);
    assert.equal(p1.status, 200);
    assert.equal(p1.corpo.length, 100);
    assert.ok(BigInt(p1.corpo[0].id) > BigInt(p1.corpo[99].id), "a mais nova vem primeiro");
    const ultimo = p1.corpo[0].id;

    const limitado = await get(falso, `/channels/${canal}/messages?limit=100&after=${ultimo}`);
    assert.equal(limitado.status, 429);
    assert.equal(limitado.corpo.retry_after, 0.01);
    assert.ok(limitado.cab.get("retry-after"));

    const p2 = await get(falso, `/channels/${canal}/messages?limit=100&after=${ultimo}`);
    assert.equal(p2.status, 200);
    assert.equal(p2.corpo.length, 100);
    const p3 = await get(falso, `/channels/${canal}/messages?limit=100&after=${p2.corpo[0].id}`);
    assert.equal(p3.corpo.length, 30);
    const p4 = await get(falso, `/channels/${canal}/messages?limit=100&after=${p3.corpo[0].id}`);
    assert.deepEqual(p4.corpo, []);
  } finally {
    await falso.fechar();
  }
});

test("avatar e anexo saem sem cabeçalho; o _bytes não vaza no JSON", async () => {
  const falso = await iniciar();
  try {
    const ana = falso.dados.pessoas.ana;
    const av = await fetch(`${falso.cdn}/avatars/${ana.id}/${ana.avatar}.png?size=64`);
    assert.equal(av.status, 200);
    assert.equal(av.headers.get("content-type"), "image/png");
    const bytes = Buffer.from(await av.arrayBuffer());
    assert.equal(bytes.subarray(1, 4).toString(), "PNG");

    const pag = await get(falso, `/channels/${falso.dados.C.geral}/messages?limit=100&after=0`);
    const comAnexo = pag.corpo.find((m) => m.attachments.length === 1 && m.attachments[0].filename === "receita.txt");
    assert.ok(comAnexo);
    assert.equal("_bytes" in comAnexo.attachments[0], false);
    const a = await fetch(comAnexo.attachments[0].url);
    assert.equal(await a.text(), "café com pão de queijo");
  } finally {
    await falso.fechar();
  }
});
