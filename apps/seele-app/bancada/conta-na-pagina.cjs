// A conta na página (C4) num navegador de verdade, contra o `seele-contas`
// de verdade subido aqui.
//
//     node apps/seele-app/bancada/conta-na-pagina.cjs \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       target/wasm32-unknown-unknown/release/seele_web_conta.wasm [target/debug/seele-contas]
//
// Os dois `.wasm` vêm do `cargo xtask web`, com a `prova`: o da página e o da
// conta (a feature `conta`), que a página só baixa ao entrar. A bancada cria a
// conta de teste pelo `conta_prova_criar` (a página só entra, decisão F). O
// `seele-contas` sobe com `--correio registrar` (o link de confirmação sai no
// registro) e com `--origem` igual à origem desta página: o CORS é o de
// produção.
//
// O que ela prova, pela aba CONTA (a marcação é a do `index.html`, copiada
// entre as marcas CONTA-WEB):
//
// 0. **sem conta, o `.wasm` da conta nunca é pedido**: a página carrega, faz
//    a identidade dela e recarrega sem baixá-lo;
// 1. **recusas com a frase certa**: e-mail sem confirmar, senha errada, e uma
//    origem que não está no `--origem` do serviço (o navegador barra a
//    resposta: «não respondeu»);
// 2. **entrar abre a mesma pessoa**: o código da página vira o da conta, a
//    chave que assina é a da conta e não é exportável, a senha sai do campo;
// 3. **os servidores e os amigos da conta** aparecem na aba, com «hospedado
//    no …» e a marca de ponte; os amigos da conta somam aos da agenda da
//    página, e o amigo que só a página tinha **sobe para a conta**, cifrado
//    (o serviço não lê o nome; a bancada o abre com a chave das listas);
// 4. **o arquivo**: as chaves que a página usava (a pessoal e a de um
//    servidor) estão no arquivo da conta e continuam onde estavam;
// 5. **só na aba**: sem «lembrar», recarregar volta à pessoa da página, com o
//    código dela;
// 6. **lembrar neste navegador**: recarregar volta à conta, e nada do que a
//    origem guarda tem a senha ou os 32 bytes da identidade às claras;
// 7. **sair** esquece a conta e a lembrança, e recarregar continua fora;
// 8. **o base64url da página com 2 MB**: a foto e a capa da conta (GIF) passam
//    de ~120 KB, e o `String.fromCharCode(...bytes)` de antes estourava a
//    pilha. Sai igual ao `Buffer` do node, e volta pelo `deBase64url`.
//
// Sai com 1 no primeiro caso que falhar, dizendo qual.

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { spawn } = require("node:child_process");
const { webcrypto } = require("node:crypto");
const engines = require("./playwright.cjs");

const raiz = path.resolve(__dirname, "../../..");
const ui = path.join(raiz, "apps/seele-app/ui");
const [caminhoDoWasm, caminhoDoWasmDaConta, binarioDoServico = path.join(raiz, "target/debug/seele-contas")] = process.argv.slice(2);
if (![caminhoDoWasm, caminhoDoWasmDaConta, binarioDoServico].every((c) => c && fs.existsSync(c))) {
  console.error("uso: node apps/seele-app/bancada/conta-na-pagina.cjs <seele_web.wasm> <seele_web_conta.wasm> [seele-contas]  (cargo xtask web, com a prova; cargo build -p seele-contas)");
  process.exit(2);
}

// ------------------------------------------------- o .wasm, no node

const wasmNoNode = (async () => {
  const { instance } = await WebAssembly.instantiate(fs.readFileSync(caminhoDoWasmDaConta), {});
  const e = instance.exports;
  return (funcao, pedido) => {
    const bytes = new TextEncoder().encode(JSON.stringify(pedido));
    const p = e.alocar(bytes.length);
    new Uint8Array(e.memory.buffer).set(bytes, p);
    try { e[funcao](p, bytes.length); } finally { e.liberar(p, bytes.length); }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer).slice(e.saida_ptr(), e.saida_ptr() + e.saida_len())));
  };
})();
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const acaso = (n) => b64(webcrypto.getRandomValues(new Uint8Array(n)));

// ------------------------------------------------- a página

function marcacaoDaConta() {
  const html = fs.readFileSync(path.join(ui, "index.html"), "utf8");
  const blocos = [...html.matchAll(/<!-- CONTA-WEB-INICIO -->([\s\S]*?)<!-- CONTA-WEB-FIM -->/g)].map((m) => m[1]);
  // O `<li>` da seção e o painel; o `<script>` a bancada põe ela mesma.
  return blocos.filter((b) => !b.includes("<script")).join("\n");
}

function paginaCom(urlDoServico) {
  return `<!doctype html><meta charset="utf-8"><title>conta</title>
<meta name="seele-servico-de-contas" content="${urlDoServico}">
<ul>${marcacaoDaConta()}</ul>
<script>
const PONTE_NO_LUGAR_DO_TAURI = true;
async function instanciarOWasmDaSessao() { return (await WebAssembly.instantiate(await (await fetch("/seele_web.wasm")).arrayBuffer(), {})).instance.exports; }
async function carregarOWasmDaPagina() { const bytes = await (await fetch("/seele_web.wasm")).arrayBuffer(); return { bytes, instancia: (await WebAssembly.instantiate(bytes, {})).instance }; }
function elemento(tag, classe, texto) { const n = document.createElement(tag); if (classe) n.className = classe; if (texto !== undefined) n.textContent = texto; return n; }
</script>
<script src="/frases.js"></script>
<script src="/identidade-web.js"></script>
<script src="/conta-web.js"></script>
<script>
// O que o \`abrirSecao\` da tela de configurações faz ao clicar em CONTA.
document.addEventListener("DOMContentLoaded", () => {
  document.getElementById("secao-conta-web").addEventListener("click", () => { document.getElementById("painel-conta-web").hidden = false; });
});
</script>`;
}

/** Quantas vezes a página pediu o `.wasm` da conta. */
const pedidosDoWasmDaConta = { n: 0 };

function subirAPagina() {
  let urlDoServico = "";
  const servidor = http.createServer((req, res) => {
    const nome = req.url.split("?")[0].slice(1);
    if (nome === "seele_web_conta.wasm") {
      pedidosDoWasmDaConta.n += 1;
      res.setHeader("Content-Type", "application/wasm");
      res.end(fs.readFileSync(caminhoDoWasmDaConta));
      return;
    }
    if (nome === "seele_web.wasm") {
      res.setHeader("Content-Type", "application/wasm");
      res.end(fs.readFileSync(caminhoDoWasm));
      return;
    }
    if (["frases.js", "identidade-web.js", "conta-web.js"].includes(nome)) {
      res.setHeader("Content-Type", "application/javascript");
      res.end(fs.readFileSync(path.join(ui, nome)));
      return;
    }
    res.setHeader("Content-Type", "text/html; charset=utf-8");
    res.end(paginaCom(urlDoServico));
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok({
    servidor,
    porta: servidor.address().port,
    servico: (url) => { urlDoServico = url; },
  })));
}

// ------------------------------------------------- o serviço de contas

async function subirOServico(origem, pasta) {
  const registro = path.join(pasta, "correio.log");
  const filho = spawn(binarioDoServico, [
    "--banco", path.join(pasta, "contas.db"),
    "--escuta", "127.0.0.1:0",
    "--url-publica", "http://contas.exemplo",
    "--origem", origem,
    "--correio", "registrar",
    "--registro", registro,
  ], { stdio: ["ignore", "ignore", "pipe"] });
  let saida = "";
  const endereco = await new Promise((ok, falha) => {
    const prazo = setTimeout(() => falha(new Error(`o seele-contas não disse onde ouve:\n${saida}`)), 15000);
    filho.stderr.on("data", (b) => {
      saida += b;
      const achado = saida.match(/ouvindo em (\S+)\r?\n/);
      if (achado) { clearTimeout(prazo); ok(achado[1]); }
    });
    filho.on("exit", (codigo) => falha(new Error(`o seele-contas saiu (${codigo}):\n${saida}`)));
  });
  return { filho, url: `http://${endereco}`, registro };
}

async function api(url, metodo, caminho, corpo, sessao) {
  const resposta = await fetch(`${url}${caminho}`, {
    method: metodo,
    headers: { "content-type": "application/json", ...(sessao ? { authorization: `Bearer ${sessao}` } : {}) },
    body: corpo === undefined ? undefined : JSON.stringify(corpo),
  });
  const texto = await resposta.text();
  return { status: resposta.status, corpo: texto ? JSON.parse(texto) : null };
}

/** Cria uma conta de teste como o app criaria, e confirma o e-mail se pedido. */
async function criarConta(servico, { email, senha, identidade, confirmar }) {
  const operar = await wasmNoNode;
  const { corpo: { desafio } } = await api(servico.url, "POST", "/v1/desafio", {});
  const pedido = operar("conta_prova_criar", { identidade: b64(identidade), email, senha, sal: acaso(16), desafio, acaso: acaso(12) });
  assert.ok(!pedido.erro, JSON.stringify(pedido));
  const criou = await api(servico.url, "POST", "/v1/contas", pedido);
  assert.equal(criou.status, 201, JSON.stringify(criou.corpo));
  if (!confirmar) return pedido;
  let token = null;
  for (let i = 0; i < 100 && !token; i += 1) {
    const cru = fs.existsSync(servico.registro) ? fs.readFileSync(servico.registro, "utf8") : "";
    // Desde os e-mails em multipart (seele-contas, 0d259226), cada corpo vai em
    // quoted-printable: o `=` do link vira `=3D` e a linha longa quebra em `=`
    // no fim. Lido cru, o token sai com «3D» na frente e o serviço o recusa.
    const linhas = cru.replace(/=\r?\n/g, "").replace(/=([0-9A-F]{2})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
    const todos = [...linhas.matchAll(/confirmar\?token=([A-Za-z0-9_-]+)/g)].map((m) => m[1]);
    token = todos.length > 0 ? todos[todos.length - 1] : null;
    if (!token) await new Promise((ok) => setTimeout(ok, 100));
  }
  assert.ok(token, "o e-mail de confirmação não chegou ao registro");
  const confirmou = await api(servico.url, "POST", "/v1/confirmar", { token });
  assert.equal(confirmou.status, 200, JSON.stringify(confirmou.corpo));
  return pedido;
}

/** Entra pelo node e devolve a sessão (para semear e conferir as listas). */
async function entrarPeloNode(servico, email, senha) {
  const operar = await wasmNoNode;
  const { corpo: { sal } } = await api(servico.url, "POST", "/v1/sal", { email });
  const { auth } = operar("conta_operar", { acao: "derivar", senha, sal });
  const entrou = await api(servico.url, "POST", "/v1/entrar", { email, auth, aparelho: "PC da sala" });
  assert.equal(entrou.status, 200, JSON.stringify(entrou.corpo));
  return entrou.corpo.sessao;
}

async function semearAsListas(servico, sessao, identidade) {
  const operar = await wasmNoNode;
  let lista = null;
  for (const conteudo of [
    { tipo: "servidor", chave: "TAVERNA-1", nome: "Taverna", endereco: "#TAVERNA-1", hospedado_em: "PC da sala" },
    { tipo: "amigo", codigo: "ANA", nome: "Ana", e_ponte: true },
  ]) {
    lista = operar("conta_operar", { acao: "listas_mudar", identidade: b64(identidade), lista, conteudo, agora_ms: Date.now(), aparelho: "PC da sala" }).lista;
  }
  const { pedido } = operar("conta_operar", { acao: "listas_enviar", identidade: b64(identidade), lista, acaso: acaso(24) });
  const gravou = await api(servico.url, "POST", "/v1/listas", pedido, sessao);
  assert.equal(gravou.status, 200, JSON.stringify(gravou.corpo));
}

async function listasDoServico(servico, sessao, identidade) {
  const operar = await wasmNoNode;
  const veio = await api(servico.url, "GET", "/v1/listas?desde=0", undefined, sessao);
  return { cru: JSON.stringify(veio.corpo), aberto: operar("conta_operar", { acao: "listas_juntar", identidade: b64(identidade), lista: null, resposta: veio.corpo }) };
}

// ------------------------------------------------- a volta

/** Abre a aba CONTA como a pessoa: o botão da seção, que a página mostrou. */
async function abrirAAba(pagina) {
  await pagina.click("#secao-conta-web");
  await pagina.waitForSelector("#painel-conta-web:not([hidden])");
}

async function entrarPelaAba(pagina, { email, senha, lembrar = false }) {
  if (await pagina.evaluate(() => document.getElementById("painel-conta-web").hidden)) await abrirAAba(pagina);
  await pagina.fill("#conta-web-email", email);
  await pagina.fill("#conta-web-senha", senha);
  if (lembrar) await pagina.check("#conta-web-lembrar");
  await pagina.click("#conta-web-entrar");
  await pagina.waitForFunction(() => !document.getElementById("conta-web-entrar").disabled
    && !/Abrindo/.test(document.getElementById("conta-web-status").textContent), null, { timeout: 60000 });
}

async function rodar(motor, tipo, contexto) {
  const { servico, paginaHttp, identidade, codigoDaConta, sessaoDoNode } = contexto;
  const navegador = await tipo.launch({ headless: true });
  try {
    const ctx = await navegador.newContext();
    const pagina = await ctx.newPage();
    const erros = [];
    pagina.on("pageerror", (e) => erros.push(String(e)));
    const origem = `http://127.0.0.1:${paginaHttp.porta}`;
    pedidosDoWasmDaConta.n = 0;
    await pagina.goto(origem);

    // A página antes da conta: uma identidade pessoal, um servidor e um amigo só dela.
    const antes = await pagina.evaluate(async () => {
      const codigo = await meuCodigoPessoalWeb();
      const publica = (await identidadePessoalDaOrigem()).publica;
      const chave = await crypto.subtle.generateKey({ name: "Ed25519" }, false, ["sign", "verify"]);
      await noBanco("readwrite", (loja) => loja.put({ impressao: "servidor-antigo", endereco: "x", chave }));
      const outra = Array.from(new Uint8Array(await crypto.subtle.exportKey("raw", (await crypto.subtle.generateKey("Ed25519", true, ["sign", "verify"])).publicKey)));
      const caio = await operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave: outra });
      await alterarContatoPessoalWeb(caio, (c) => ({ ...c, nome: "Caio", amigo: true }));
      return { codigo, publica, caio };
    });

    // 0. Sem conta, o `.wasm` dela não é pedido.
    await pagina.reload();
    await pagina.evaluate(() => meuCodigoPessoalWeb());
    await pagina.waitForTimeout(300);
    assert.equal(pedidosDoWasmDaConta.n, 0, `${motor}: a página sem conta baixou o .wasm da conta`);

    // 1. As recusas.
    await entrarPelaAba(pagina, { email: "bia@exemplo.com", senha: "senha da bia" });
    assert.ok(pedidosDoWasmDaConta.n >= 1, `${motor}: entrar não usou o .wasm da conta`);
    assert.match(await pagina.textContent("#conta-web-status"), /Confirme o e-mail/, `${motor}: e-mail sem confirmar`);
    await entrarPelaAba(pagina, { email: "ana@exemplo.com", senha: "não é esta" });
    assert.match(await pagina.textContent("#conta-web-status"), /não conferem/, `${motor}: senha errada`);
    assert.equal(await pagina.inputValue("#conta-web-senha"), "", `${motor}: a senha ficou no campo`);
    assert.equal(await pagina.evaluate(() => document.getElementById("conta-web-dentro").hidden), true);

    // A mesma página servida por outra origem (localhost ≠ 127.0.0.1), fora do `--origem`.
    const intrusa = await ctx.newPage();
    await intrusa.goto(`http://localhost:${paginaHttp.porta}`);
    await entrarPelaAba(intrusa, { email: "ana@exemplo.com", senha: "Açaí na praça" });
    assert.match(await intrusa.textContent("#conta-web-status"), /não respondeu/, `${motor}: o CORS deixou outra origem entrar`);
    await intrusa.close();

    // 2. Entrar abre a mesma pessoa.
    await entrarPelaAba(pagina, { email: "ana@exemplo.com", senha: "Açaí na praça" });
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden);
    assert.equal(await pagina.inputValue("#conta-web-senha"), "");
    assert.match(await pagina.textContent("#conta-web-quem"), /ana@exemplo\.com/);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), codigoDaConta, `${motor}: o código não virou o da conta`);
    await pagina.waitForFunction((c) => document.getElementById("conta-web-codigo").textContent.includes(c), codigoDaConta);
    const chave = await pagina.evaluate(async () => {
      const { chave } = await identidadePessoalDoNavegador();
      const publica = Array.from(new Uint8Array(await crypto.subtle.exportKey("raw", chave.publicKey)));
      let exportavel = true;
      try { await crypto.subtle.exportKey("pkcs8", chave.privateKey); } catch { exportavel = false; }
      const assinatura = await crypto.subtle.sign("Ed25519", chave.privateKey, new TextEncoder().encode("SEELE"));
      return { publica, exportavel, assinatura: Array.from(new Uint8Array(assinatura)) };
    });
    assert.equal(chave.exportavel, false, `${motor}: a chave da conta é exportável`);
    assert.deepEqual(chave.publica, Array.from(contexto.publica), `${motor}: a chave que assina não é a da conta`);
    const publicaNoNode = await webcrypto.subtle.importKey("raw", Uint8Array.from(contexto.publica), { name: "Ed25519" }, false, ["verify"]);
    assert.ok(await webcrypto.subtle.verify("Ed25519", publicaNoNode, Uint8Array.from(chave.assinatura), new TextEncoder().encode("SEELE")));

    // 3. Os servidores e os amigos da conta, e o amigo da página que subiu.
    await pagina.waitForFunction(() => document.querySelector('[data-servidor-da-conta="TAVERNA-1"]'), null, { timeout: 20000 });
    assert.match(await pagina.textContent('[data-servidor-da-conta="TAVERNA-1"]'), /Taverna.*hospedado no PC da sala/);
    assert.match(await pagina.textContent('[data-amigo-da-conta="ANA"]'), /Ana.*aceita repassar chamadas/);
    await pagina.waitForFunction((caio) => document.querySelector(`[data-amigo-da-conta="${caio}"]`), antes.caio, { timeout: 20000 });
    const agenda = await pagina.evaluate(() => contatosPessoaisWeb(true));
    assert.ok(agenda.some((c) => c.codigo === "ANA" && c.daConta), `${motor}: a agenda não somou os amigos da conta`);
    assert.ok(agenda.some((c) => c.codigo === antes.caio && c.nome === "Caio"), `${motor}: a agenda perdeu o amigo da página`);
    let doServico = null;
    for (let i = 0; i < 50; i += 1) {
      doServico = await listasDoServico(servico, sessaoDoNode, identidade);
      if (doServico.aberto.amigos.some((a) => a.codigo === antes.caio)) break;
      await new Promise((ok) => setTimeout(ok, 200));
    }
    assert.ok(doServico.aberto.amigos.some((a) => a.codigo === antes.caio && a.nome === "Caio"), `${motor}: o amigo da página não subiu para a conta`);
    assert.ok(!doServico.cru.includes("Caio") && !doServico.cru.includes(antes.caio), `${motor}: o serviço lê o amigo às claras`);

    // 4. O arquivo das chaves antigas, e elas onde estavam.
    const arquivo = await pagina.evaluate(async () => {
      const copias = await contaDaPagina().arquivo();
      const pessoal = copias.find((c) => c.id === "pessoal");
      const servidor = copias.find((c) => c.id === "servidor:servidor-antigo");
      const aindaLa = await servidorConhecido("servidor-antigo");
      return {
        pessoal: pessoal?.registro?.publica ?? null,
        servidor: Boolean(servidor?.registro?.chave?.privateKey),
        aindaLa: Boolean(aindaLa?.chave?.privateKey),
        origem: (await identidadePessoalDaOrigem()).publica,
      };
    });
    assert.deepEqual(arquivo.pessoal, antes.publica, `${motor}: a identidade pessoal antiga não foi para o arquivo`);
    assert.ok(arquivo.servidor && arquivo.aindaLa, `${motor}: a chave do servidor antigo: arquivo ${arquivo.servidor}, no lugar ${arquivo.aindaLa}`);
    assert.deepEqual(arquivo.origem, antes.publica, `${motor}: a identidade da origem foi trocada`);

    // 5. Só na aba: recarregar volta à pessoa da página.
    await pagina.reload();
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), antes.codigo, `${motor}: sem lembrar, a conta sobreviveu à recarga`);

    // 6. Lembrar neste navegador.
    await entrarPelaAba(pagina, { email: "ana@exemplo.com", senha: "Açaí na praça", lembrar: true });
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden);
    await pagina.reload();
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 20000 });
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), codigoDaConta, `${motor}: a conta lembrada não voltou`);
    assert.match(await pagina.textContent("#conta-web-lembrada"), /Lembrada/);
    await pagina.waitForFunction(() => document.querySelector('[data-servidor-da-conta="TAVERNA-1"]'), null, { timeout: 20000 });
    const guardado = await pagina.evaluate(async () => {
      const partes = [];
      for (const { name, version } of await indexedDB.databases()) {
        const banco = await new Promise((ok, falha) => { const p = indexedDB.open(name, version); p.onsuccess = () => ok(p.result); p.onerror = () => falha(p.error); });
        for (const loja of banco.objectStoreNames) {
          const tudo = await new Promise((ok) => { const p = banco.transaction(loja).objectStore(loja).getAll(); p.onsuccess = () => ok(p.result); });
          partes.push(JSON.stringify(tudo, (_, v) => (v instanceof ArrayBuffer || ArrayBuffer.isView(v) ? Array.from(new Uint8Array(v.buffer ?? v)) : v)));
        }
        banco.close();
      }
      for (const area of [localStorage, sessionStorage]) for (let i = 0; i < area.length; i += 1) partes.push(area.key(i), area.getItem(area.key(i)));
      return partes.join("\n");
    });
    assert.ok(!guardado.includes("Açaí na praça"), `${motor}: a senha ficou guardada`);
    assert.ok(!guardado.includes(b64(identidade)), `${motor}: a identidade ficou guardada às claras (base64url)`);
    assert.ok(!guardado.includes(JSON.stringify(Array.from(identidade)).slice(1, -1)), `${motor}: a identidade ficou guardada às claras (bytes)`);

    // 7. Sair.
    await abrirAAba(pagina);
    await pagina.click("#conta-web-sair");
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    assert.match(await pagina.textContent("#conta-web-status"), /saiu da conta/);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), antes.codigo);
    await pagina.reload();
    await pagina.waitForFunction(() => !document.getElementById("conta-web-fora").hidden);
    assert.equal(await pagina.evaluate(() => meuCodigoPessoalWeb()), antes.codigo, `${motor}: depois de sair, a conta voltou na recarga`);

    // 8. O base64url com 2 MB, no motor de verdade (a pilha é a dele).
    const DOIS_MB = 2 * 1024 * 1024;
    const deDoisMb = await pagina.evaluate((n) => {
      const bytes = new Uint8Array(n);
      for (let i = 0; i < n; i += 1) bytes[i] = (i * 131 + (i >> 9)) & 0xff;
      let texto;
      try { texto = base64url(bytes); } catch (falha) { return { falha: String(falha) }; }
      const volta = deBase64url(texto);
      return { tamanho: texto.length, comeco: texto.slice(0, 64), fim: texto.slice(-64), voltou: volta.length === n && volta.every((b, i) => b === bytes[i]) };
    }, DOIS_MB);
    const esperados = Buffer.alloc(DOIS_MB);
    for (let i = 0; i < DOIS_MB; i += 1) esperados[i] = (i * 131 + (i >> 9)) & 0xff;
    const esperado = esperados.toString("base64url");
    assert.equal(deDoisMb.falha, undefined, `${motor}: o base64url de 2 MB falhou: ${deDoisMb.falha}`);
    assert.deepEqual(
      { tamanho: deDoisMb.tamanho, comeco: deDoisMb.comeco, fim: deDoisMb.fim, voltou: deDoisMb.voltou },
      { tamanho: esperado.length, comeco: esperado.slice(0, 64), fim: esperado.slice(-64), voltou: true },
      `${motor}: o base64url de 2 MB não é o do node`,
    );

    assert.deepEqual(erros, [], `${motor}: erros na página`);
    console.log(`conta-na-pagina (${motor}): ok`);
  } finally {
    await navegador.close();
  }
}

(async () => {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "conta-na-pagina-"));
  const paginaHttp = await subirAPagina();
  const servico = await subirOServico(`http://127.0.0.1:${paginaHttp.porta}`, pasta);
  paginaHttp.servico(servico.url);
  try {
    const identidade = webcrypto.getRandomValues(new Uint8Array(32));
    const pedido = await criarConta(servico, { email: "ana@exemplo.com", senha: "Açaí na praça", identidade, confirmar: true });
    await criarConta(servico, { email: "bia@exemplo.com", senha: "senha da bia", identidade: webcrypto.getRandomValues(new Uint8Array(32)), confirmar: false });
    const sessaoDoNode = await entrarPeloNode(servico, "ana@exemplo.com", "Açaí na praça");
    await semearAsListas(servico, sessaoDoNode, identidade);
    const publica = Buffer.from(pedido.chave_publica, "base64url");
    const contexto = { servico, paginaHttp, identidade, publica, sessaoDoNode, codigoDaConta: null };
    const motores = (process.env.SEELE_MOTORES || "chromium,webkit").split(",");
    for (const motor of motores) {
      const tipo = engines[motor]();
      if (!contexto.codigoDaConta) {
        // O código da conta, pela conta do `.wasm` (a mesma que a página usa).
        const nav = await tipo.launch({ headless: true });
        const p = await (await nav.newContext()).newPage();
        await p.goto(`http://127.0.0.1:${paginaHttp.porta}`);
        contexto.codigoDaConta = await p.evaluate((chave) => operarCodigoPessoalWeb({ acao: "codigo_da_chave", chave }), Array.from(publica));
        await nav.close();
      }
      await rodar(motor, tipo, contexto);
    }
  } finally {
    servico.filho.kill();
    paginaHttp.servidor.close();
  }
})().catch((falha) => {
  console.error("conta-na-pagina: FALHOU");
  console.error(falha);
  process.exit(1);
});
