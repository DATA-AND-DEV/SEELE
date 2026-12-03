// **A troca de chamada entre servidores, no app real** (Interface 2.0): a
// `ui/` inteira com o `seele_web.wasm` de verdade, num Chromium, entrando em
// DOIS servidores de verdade (`servidor_da_bancada`, hospedado como o app
// hospeda). Sem ponte simulada: os comandos vão à ponte web e dela aos
// servidores, como na página publicada.
//
// O roteiro, nos dois enquadramentos do protótipo (desktop 1440 × 900 a 2x e
// celular 390 × 844 a 3x):
//
// 1. entra no Clube do Vale e na Oficina lunar (os nomes do protótipo, postos
//    por quem é dono dos dois: a página, pela identidade fixa da bancada);
// 2. entra na Sala de jogos do Clube do Vale e vai olhar a Oficina lunar —
//    captura `*-antes`: o painel da chamada (no celular, a faixa de voz) diz
//    «Sala de jogos · Clube do Vale», e não há linha «Sua voz está em…»;
// 3. clica ENTRAR NA SALA na Sala de jogos da Oficina lunar — captura
//    `*-depois`: a chamada abriu lá, sem tela no meio; e `*-depois-no-canal`,
//    de volta ao canal, com o painel dizendo «Sala de jogos · Oficina lunar».
//    O roteiro confere, pelos retratos dos dois servidores, que a voz saiu do
//    Clube do Vale e entrou na Oficina lunar, e que o mudo seguiu junto.
//
// **Não é bancada** (como `tools/capturas-interface-2.cjs`): grava retratos
// para quem compara; sai com 1 se o roteiro não chegar ao fim.
//
// # Uso
//
//   cargo build --release --target wasm32-unknown-unknown -p seele-web
//   cargo build -p seele-server --example servidor_da_bancada
//   PLAYWRIGHT=…/node_modules/playwright node tools/capturas-troca-de-chamada.cjs \
//     target/wasm32-unknown-unknown/release/seele_web.wasm \
//     target/debug/examples/servidor_da_bancada [pasta]
//
// A pasta padrão é `docs/evidencias/interface-2.0/troca-de-chamada/`.

"use strict";

const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const readline = require("node:readline");
const { spawn } = require("node:child_process");

const RAIZ = path.resolve(__dirname, "..");
const APP = path.join(RAIZ, "apps/seele-app");
const { chromium } = require(path.join(APP, "bancada/playwright.cjs"));
const { cabecalhosDaOrigem } = require(path.join(APP, "bancada/cabecalhos-da-origem.cjs"));
const { fixarAIdentidade, impressaoDaPagina } = require(path.join(APP, "bancada/identidade-da-bancada.cjs"));

const [caminhoDoWasm, caminhoDoServidor, pastaDada] = process.argv.slice(2);
if (![caminhoDoWasm, caminhoDoServidor].every((c) => c && fs.existsSync(c))) {
  console.error("uso: node tools/capturas-troca-de-chamada.cjs <seele_web.wasm> <servidor_da_bancada> [pasta]");
  process.exit(2);
}
const SAIDA = path.resolve(pastaDada ?? path.join(RAIZ, "docs/evidencias/interface-2.0/troca-de-chamada"));
fs.mkdirSync(SAIDA, { recursive: true });

const TIPOS = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".ico": "image/x-icon",
  ".json": "application/json",
  ".webmanifest": "application/manifest+json",
  ".woff2": "font/woff2",
};

/** A `ui/` como está, com o `.wasm` ao lado e os cabeçalhos da origem. */
function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "troca-de-chamada-"));
  fs.cpSync(path.join(APP, "ui"), pasta, { recursive: true });
  fs.copyFileSync(caminhoDoWasm, path.join(pasta, "seele_web.wasm"));
  const servidor = http.createServer((pedido, resposta) => {
    const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    const arquivo = path.join(pasta, nome);
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      resposta.writeHead(404).end();
      return;
    }
    resposta.writeHead(200, { ...cabecalhosDaOrigem(`/${nome}`), "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream" });
    resposta.end(fs.readFileSync(arquivo));
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok(servidor)));
}

/** Um servidor de verdade, com a página como dona; a primeira linha dele. */
function subirUmServidor(dona) {
  const processo = spawn(caminhoDoServidor, ["--local", "--proprietario", dona], { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((ok, falha) => {
    readline.createInterface({ input: processo.stdout }).once("line", (linha) => ok({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => falha(new Error(`o servidor da bancada saiu com ${codigo}`)));
  });
}

async function esperar(aba, condicao, arg, prazo = 20000, oque = "a condição") {
  try {
    await aba.waitForFunction(condicao, arg, { timeout: prazo, polling: 100 });
  } catch (erro) {
    // O que a página mostrava, para quem for olhar: a captura e o estado.
    await aba.screenshot({ path: path.join(SAIDA, "falha.png") }).catch(() => {});
    const estado = await aba.evaluate(() => ({
      telas: [...document.querySelectorAll("section.tela")].filter((t) => !t.hidden).map((t) => t.id),
      sessoes: Array.isArray(sessoesNaTela) ? sessoesNaTela.map((s) => [s.nome, s.na_vista, s.enlace, s.na_sala_de_voz]) : null,
      erro: document.getElementById("boot-erro")?.textContent ?? null,
      etapa: document.getElementById("boot-etapa")?.textContent ?? null,
    })).catch((e) => String(e));
    throw new Error(`não chegou: ${oque} (${erro.message.split("\n")[0]}) ${JSON.stringify(estado)}`);
  }
}

/** Na página: entra por um link, como o COLAR UM LINK, e espera a sessão. */
async function entrarPeloLink(aba, link) {
  const antes = await aba.evaluate(() => (Array.isArray(sessoesNaTela) ? sessoesNaTela.length : 0));
  await aba.evaluate(async (link) => {
    const lido = await lerOQueFoiColado(link);
    if (!lido.entrar) throw new Error(`o link não deu entrada: ${JSON.stringify(lido)}`);
    const { alvo, token, linkColado } = lido.entrar;
    await conectar(alvo, "Alex", token, linkColado);
  }, link);
  // O primeiro contato com o servidor abre a tela de entrar nele, com o
  // ENTRAR: é o clique de quem chega pela primeira vez.
  await esperar(aba, () => !$("tela-auth").hidden || !$("tela-sessao").hidden, null, 30000, "a chegada");
  if (await aba.evaluate(() => !$("tela-auth").hidden)) await aba.click("#auth-botao");
  await esperar(aba, (n) => !$("tela-sessao").hidden && Array.isArray(sessoesNaTela) && sessoesNaTela.length > n
    && sessoesNaTela.find((s) => s.na_vista)?.enlace === "online", antes, 30000, "a sessão nova na tela");
  return aba.evaluate(() => sessoesNaTela.find((s) => s.na_vista).carimbo.sessao);
}

/** Na página: o servidor da vista ganha o nome, e a primeira sala também. */
async function nomear(aba, servidor, sala) {
  await aba.evaluate(async ({ servidor, sala }) => {
    const pedir = (comando, args) => invoke(comando, args).catch((f) => { throw new Error(`${comando}: ${JSON.stringify(f)}`); });
    await pedir("renomear_server", { name: servidor });
    const id = (await pedir("snapshot")).voice_rooms[0].id;
    await pedir("renomear_voice_room", { voiceRoom: id, name: sala });
  }, { servidor, sala });
  await esperar(aba, ({ servidor, sala }) => {
    const r = desenhado;
    return r?.server === servidor && r?.voice_rooms?.[0]?.name === sala;
  }, { servidor, sala }, 15000, `o nome ${servidor} / ${sala}`);
}

/** As salas ocupadas, pelo retrato de cada sessão na ponte. */
const ondeEstaAVoz = (aba) => aba.evaluate(() =>
  sessoesNaPonte().map((s) => ({ servidor: s.nome, sala: s.na_sala_de_voz, foco: s.foco_de_voz })));

/** Um passo do roteiro, dito no stderr, com a recusa da página por extenso. */
async function passo(quadro, nome, fazer) {
  console.error(`${quadro.nome}: ${nome}`);
  try {
    return await fazer();
  } catch (erro) {
    throw new Error(`${quadro.nome}, ${nome}: ${erro?.message ?? JSON.stringify(erro)}`);
  }
}

async function roteiro(navegador, url, quadro) {
  const contexto = await navegador.newContext({
    viewport: { width: quadro.largura, height: quadro.altura },
    deviceScaleFactor: quadro.escala,
    hasTouch: Boolean(quadro.toque),
    isMobile: Boolean(quadro.toque),
    permissions: ["microphone"],
  });
  await fixarAIdentidade(contexto);
  const aba = await contexto.newPage();
  const erros = [];
  aba.on("pageerror", (e) => erros.push(e.message));
  // A casca é lida uma vez por carga (`cascaDaCarga`): escolhida antes de cada uma.
  const carregar = async (casca) => {
    await aba.goto(`${url}index.html`);
    await aba.evaluate((c) => localStorage.setItem("seele.casca", c), casca);
    await aba.reload();
  };
  await carregar("larga");
  const dona = await impressaoDaPagina(aba);
  const servidores = [await subirUmServidor(dona), await subirUmServidor(dona)];
  try {
    // Os nomes do protótipo, postos pela dona. Administrar é da casca larga (a
    // do celular recusa, com a frase dela): no celular, a mesma pessoa nomeia
    // pela larga e volta pela casca do celular.
    let clube = await passo(quadro, "entrar no primeiro", () => entrarPeloLink(aba, servidores[0].link));
    await passo(quadro, "nomear o primeiro", () => nomear(aba, "Clube do Vale", "Sala de jogos"));
    let oficina = await passo(quadro, "entrar no segundo", () => entrarPeloLink(aba, servidores[1].link));
    await passo(quadro, "nomear o segundo", () => nomear(aba, "Oficina lunar", "Sala de jogos"));
    if (quadro.casca !== "larga") {
      await carregar(quadro.casca);
      clube = await passo(quadro, "voltar ao primeiro", () => entrarPeloLink(aba, servidores[0].link));
      oficina = await passo(quadro, "voltar ao segundo", () => entrarPeloLink(aba, servidores[1].link));
    }

    // A chamada no Clube do Vale, com o microfone desligado (o mudo é da pessoa).
    await aba.evaluate((s) => verSessao(s), clube);
    await esperar(aba, () => desenhado?.server === "Clube do Vale", null, 15000, "a vista no Clube do Vale");
    await aba.evaluate(async () => {
      if (CASCA_DA_PONTE === "celular") document.getElementById("cel-aba-servidor")?.click();
      document.querySelector('#lista-voice_rooms button[data-voice_room]:not([data-dentro="sim"])').click();
    });
    await esperar(aba, () => desenhado?.voice_rooms?.some((s) => s.occupied_by_us), null, 15000, "a entrada no Clube do Vale");
    await aba.evaluate(() => invoke("set_muted", { on: true }));
    // O aviso do microfone por voz aparece uma vez, na primeira sala: lido
    // aqui, como a pessoa o leria, para não cobrir as capturas.
    await aba.waitForTimeout(500);
    await aba.evaluate(() => {
      const aviso = document.getElementById("aviso-microfone");
      if (aviso && !aviso.hidden) aviso.querySelector("button")?.click();
    });

    // Olhar a Oficina lunar: a voz fica no Clube do Vale.
    await aba.evaluate(async (s) => {
      if (!$("vista-chamada").hidden) fecharChamada();
      await verSessao(s);
    }, oficina);
    await esperar(aba, () => desenhado?.server === "Oficina lunar", null, 15000, "a vista na Oficina lunar");
    if (quadro.casca === "celular") await aba.click("#cel-aba-servidor");
    await esperar(aba, () => !$(CASCA_DA_PONTE === "celular" ? "voz" : "painel-chamada").hidden, null, 10000, "o painel da chamada de lá");
    await aba.waitForTimeout(600);
    const antes = await ondeEstaAVoz(aba);
    const semAviso = await aba.evaluate(() => document.getElementById("voz-foco") === null && !/Trazer a voz|Sua voz está em/.test(document.body.innerText));
    await aba.screenshot({ path: path.join(SAIDA, `${quadro.nome}-antes.png`) });

    // O clique em ENTRAR NA SALA, e nada mais.
    await aba.click('#lista-voice_rooms button[data-voice_room]:not([data-dentro="sim"])');
    await esperar(aba, () => desenhado?.voice_rooms?.some((s) => s.occupied_by_us), null, 15000, "a entrada na Oficina lunar");
    await aba.waitForTimeout(900);
    const depois = await ondeEstaAVoz(aba);
    const mudo = await aba.evaluate(() => desenhado.muted);
    const caixa = await aba.evaluate(() => !$("moderar").hidden);
    await aba.screenshot({ path: path.join(SAIDA, `${quadro.nome}-depois.png`) });

    // De volta ao canal: o painel diz onde a chamada está agora.
    await aba.evaluate(() => fecharChamada());
    if (quadro.casca === "celular") await aba.click("#cel-aba-servidor");
    await aba.waitForTimeout(700);
    await aba.screenshot({ path: path.join(SAIDA, `${quadro.nome}-depois-no-canal.png`) });

    const conferido = {
      antes, depois, mudo, caixa, semAviso, erros,
      ok: antes.find((s) => s.servidor === "Clube do Vale")?.sala === "Sala de jogos"
        && !antes.find((s) => s.servidor === "Oficina lunar")?.sala
        && depois.find((s) => s.servidor === "Oficina lunar")?.sala === "Sala de jogos"
        && !depois.find((s) => s.servidor === "Clube do Vale")?.sala
        && depois.find((s) => s.servidor === "Oficina lunar")?.foco === true
        && mudo === true && caixa === false && semAviso && erros.length === 0,
    };
    return conferido;
  } finally {
    for (const s of servidores) s.processo.stdin.end();
    await contexto.close();
  }
}

(async () => {
  const pagina = await servirAPagina();
  const url = `http://127.0.0.1:${pagina.address().port}/`;
  const navegador = await chromium().launch({
    args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"],
  });
  const quadros = [
    { nome: "desktop", largura: 1440, altura: 900, escala: 2, casca: "larga" },
    { nome: "celular", largura: 390, altura: 844, escala: 3, casca: "celular", toque: true },
  ];
  let falhou = false;
  try {
    for (const quadro of quadros) {
      const r = await roteiro(navegador, url, quadro);
      console.log(`${quadro.nome}: ${r.ok ? "ok" : "NÃO CONFERE"} ${JSON.stringify(r)}`);
      if (!r.ok) falhou = true;
    }
  } finally {
    await navegador.close();
    pagina.close();
  }
  console.log(`capturas em ${SAIDA}`);
  process.exit(falhou ? 1 : 0);
})().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
