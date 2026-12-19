// **Logou, traz tudo** (05/12/2026, relato do dono: «entrei na conta pelo
// navegador e NÃO veio o perfil — nem nome, nem foto, nada»). De ponta a ponta,
// com um `seele-contas` de verdade e a página inteira (o `index.html` da casca
// no modo navegador, a `ponte-web.js` de verdade), no Chromium e no WebKit:
//
//     cargo build --release -p seele-web --target wasm32-unknown-unknown --features prova,conta
//     cp target/wasm32-unknown-unknown/release/seele_web{,_conta}.wasm
//     cargo build --release -p seele-web --target wasm32-unknown-unknown --features prova
//     cargo build -p seele-contas -p seele-encontro
//     PLAYWRIGHT=… node apps/seele-app/bancada/conta-traz-tudo.cjs [target/debug/seele-contas] [target/debug/seele-encontro]
//
// (o mesmo que o `cargo xtask web` faz com os dois `.wasm`).
//
// A conta é criada pela API como o app grava (o `seele_web_conta.wasm`, como
// a `conta-na-pagina-publicada.cjs`): o `perfil_completo` com foto e capa em
// GIF animado (~130 KB e ~180 KB, o tamanho da foto do dono) seladas no cofre, o `perfil` antigo com o nome,
// dois servidores salvos (um por código, um por endereço), um hospedado num
// PC, um amigo; e um servidor da VPS de que ela é titular (na tabela do
// serviço, como a frota o deixa).
//
// Num navegador limpo, a pessoa entra pela aba CONTA, fecha as
// CONFIGURAÇÕES e, **sem recarregar**, em segundos:
//
// 1. o «Seu perfil» da tela inicial tem o nome da conta, a foto (GIF) no
//    miolo e a capa no contorno; o perfil padrão desta origem tem os textos, a
//    cor, o efeito e as duas imagens com os bytes do GIF;
// 2. a lista de servidores tem os dois salvos e o da VPS (o hospedado não);
//    e, no PC, o cartão do da VPS desenha a imagem e o banner da aparência
//    real que a conta guarda, antes de a página entrar nele (relato do dono
//    de 19/12: «os cards dos servidores não mostram as imagens e o banner na
//    tela inicial»);
// 3. os amigos têm o da conta.
//
// Preferências: a conta não leva nenhuma nesta entrega (`seele_conta::listas`
// não tem item de preferência sincronizado); não há o que conferir.
//
// Com `SEELE_CAPTURAS=<pasta>`, guarda as telas. Sai com 1 no primeiro caso
// que falhar.

const assert = require("node:assert/strict");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { createHash, webcrypto } = require("node:crypto");
const { spawn, execFileSync } = require("node:child_process");
const engines = require("./playwright.cjs");

const raiz = path.resolve(__dirname, "../../..");
const ui = path.join(raiz, "apps/seele-app/ui");
const pastaDosWasm = path.join(raiz, "target/wasm32-unknown-unknown/release");
const binarioDoServico = path.resolve(process.argv[2] ?? path.join(raiz, "target/debug/seele-contas"));
const binarioDoEncontro = path.resolve(process.argv[3] ?? path.join(raiz, "target/debug/seele-encontro"));
for (const arquivo of [binarioDoServico, binarioDoEncontro, path.join(pastaDosWasm, "seele_web.wasm"), path.join(pastaDosWasm, "seele_web_conta.wasm")]) {
  if (!fs.existsSync(arquivo)) {
    console.error(`conta-traz-tudo: falta ${arquivo} (veja o cabeçalho deste arquivo)`);
    process.exit(2);
  }
}
const capturas = process.env.SEELE_CAPTURAS || null;
if (capturas) fs.mkdirSync(capturas, { recursive: true });

const EMAIL = "dona@exemplo.com";
const SENHA = "Açaí na praça, logou e trouxe";
const CODIGO_DA_VPS = "040G2-08104-0G208-1040A";
const PRAZO_MS = 15_000;
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const aleatorio = (n) => webcrypto.getRandomValues(new Uint8Array(n));
const sha = (dados) => createHash("sha256").update(dados).digest("hex");

const operar = (() => {
  const { exports: e } = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(path.join(pastaDosWasm, "seele_web_conta.wasm"))), {});
  return (pedido) => {
    const bytes = new TextEncoder().encode(JSON.stringify(pedido));
    const p = e.alocar(bytes.length);
    new Uint8Array(e.memory.buffer).set(bytes, p);
    try { e.conta_operar(p, bytes.length); } finally { e.liberar(p, bytes.length); }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer).slice(e.saida_ptr(), e.saida_ptr() + e.saida_len())));
  };
})();

/** Um GIF animado sem compressão, do tamanho pedido (o da `conta-na-pagina-publicada.cjs`). */
function gifAnimado(w, h, quadros) {
  const partes = [Buffer.from("GIF89a"), Buffer.from([w & 255, w >> 8, h & 255, h >> 8, 0xf7, 0, 0])];
  const paleta = Buffer.alloc(768);
  for (let i = 0; i < 256; i++) paleta.set([i, (i * 3) & 255, 255 - i], i * 3);
  partes.push(paleta, Buffer.from([0x21, 0xff, 11, ...Buffer.from("NETSCAPE2.0"), 3, 1, 0, 0, 0]));
  for (let q = 0; q < quadros; q++) {
    const pixels = new Uint8Array(w * h);
    for (let i = 0; i < pixels.length; i += 65_536) webcrypto.getRandomValues(pixels.subarray(i, i + 65_536));
    const bytes = [];
    let acumulado = 0, bits = 0;
    const codigo = (c) => { acumulado |= c << bits; bits += 9; while (bits >= 8) { bytes.push(acumulado & 255); acumulado >>= 8; bits -= 8; } };
    for (let i = 0; i < pixels.length; i++) { if (i % 253 === 0) codigo(256); codigo(pixels[i]); }
    codigo(257);
    if (bits > 0) bytes.push(acumulado & 255);
    partes.push(Buffer.from([0x21, 0xf9, 4, 0, 8, 0, 0, 0, 0x2c, 0, 0, 0, 0, w & 255, w >> 8, h & 255, h >> 8, 0, 8]));
    for (let i = 0; i < bytes.length; i += 255) { const bloco = bytes.slice(i, i + 255); partes.push(Buffer.from([bloco.length, ...bloco])); }
    partes.push(Buffer.from([0]));
  }
  partes.push(Buffer.from([0x3b]));
  return new Uint8Array(Buffer.concat(partes));
}

// ------------------------------------------------- a página inteira

const TIPOS = { ".html": "text/html; charset=utf-8", ".js": "application/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png", ".webp": "image/webp", ".gif": "image/gif", ".mp3": "audio/mpeg", ".ogg": "audio/ogg" };

function servirAPagina() {
  let urlDoServico = "";
  const servidor = http.createServer((req, res) => {
    const pedido = decodeURIComponent(req.url.split("?")[0]);
    const nome = pedido === "/" ? "/index.html" : pedido;
    const arquivo = /^\/seele_web(_conta)?\.wasm$/.test(nome) ? path.join(pastaDosWasm, nome) : path.join(ui, path.normalize(nome));
    if (!(arquivo.startsWith(ui) || arquivo.startsWith(pastaDosWasm)) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      res.statusCode = 404;
      res.end("nao encontrado");
      return;
    }
    res.setHeader("Content-Type", TIPOS[path.extname(arquivo)] ?? "application/octet-stream");
    let corpo = fs.readFileSync(arquivo);
    if (nome === "/index.html") corpo = corpo.toString("utf8").replace('<meta name="seele-servico-de-contas" content="">', `<meta name="seele-servico-de-contas" content="${urlDoServico}">`);
    res.end(corpo);
  });
  return new Promise((ok) => servidor.listen(0, "127.0.0.1", () => ok({
    servidor,
    origem: `http://127.0.0.1:${servidor.address().port}`,
    servico: (url) => { urlDoServico = url; },
  })));
}

// ------------------------------------------------- o ponto de encontro

// **O SEU CÓDIGO no navegador** (2.0.7, pedido do coordenador). A página
// recebe ligações pelo código pelo ponto de encontro (ADR 0068): registra um
// convite em `https://<PONTO_PADRAO>/chamada/1` (`seele-web/src/chamada.rs`).
// A bancada desvia esse endereço, pela rota do Playwright, para um
// `seele-encontro` de verdade nesta máquina, aberto ou fechado conforme o
// caso: sem ele, o quadro diz uma frase neutra, sem o laranja de erro, com
// «Tentar receber de novo»; com ele de volta, a página volta a receber
// sozinha, sem ninguém tocar no botão.
const ORIGEM_DO_PONTO = "https://rendzvous.seele.sh";
const FRASE_SEM_PONTO = "Agora ninguém consegue ligar para você pelo código nesta página. Seus amigos continuam falando com você pelos servidores.";
const FRASE_RECEBENDO = "Recebendo ligações.";

async function portaLivre() {
  const s = http.createServer();
  await new Promise((ok) => s.listen(0, "127.0.0.1", ok));
  const porta = s.address().port;
  await new Promise((ok) => s.close(ok));
  return porta;
}

async function subirOPonto(origem) {
  const porta = await portaLivre();
  const filho = spawn(binarioDoEncontro, ["--porta", "0", "--rede-local", "--sinal", `127.0.0.1:${porta}`, "--origem", origem], { stdio: ["ignore", "ignore", "pipe"] });
  let saida = "";
  filho.stderr.on("data", (b) => { saida += b; });
  const url = `http://127.0.0.1:${porta}/chamada/1`;
  for (let n = 0; n < 100; n++) {
    try { if ((await fetch(url, { headers: { Origin: origem } })).status < 500) return { filho, url }; } catch { /* ainda subindo */ }
    await new Promise((ok) => setTimeout(ok, 100));
  }
  filho.kill();
  throw new Error(`o seele-encontro não atendeu em ${url}:\n${saida}`);
}

// ------------------------------------------------- o serviço de contas

async function subirOServico(origem, pasta) {
  const registro = path.join(pasta, "correio.log");
  const banco = path.join(pasta, "contas.db");
  const filho = spawn(binarioDoServico, [
    "--banco", banco, "--escuta", "127.0.0.1:0", "--url-publica", "http://contas.exemplo",
    "--origem", origem, "--correio", "registrar", "--registro", registro,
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
  return { filho, url: `http://${endereco}`, registro, banco };
}

async function api(servico, metodo, caminho, { corpo, sessao, bytes } = {}) {
  const headers = {};
  if (corpo !== undefined) headers["content-type"] = "application/json";
  if (bytes) headers["content-type"] = "application/octet-stream";
  if (sessao) headers.authorization = `Bearer ${sessao}`;
  const r = await fetch(`${servico.url}${caminho}`, { method: metodo, headers, body: bytes ?? (corpo === undefined ? undefined : JSON.stringify(corpo)) });
  const texto = await r.text();
  return { status: r.status, corpo: texto ? JSON.parse(texto) : null };
}

async function tokenDoCorreio(servico) {
  for (let i = 0; i < 100; i += 1) {
    const cru = fs.existsSync(servico.registro) ? fs.readFileSync(servico.registro, "utf8") : "";
    const linhas = cru.replace(/=\r?\n/g, "").replace(/=([0-9A-F]{2})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
    const todos = [...linhas.matchAll(/confirmar\?token=([A-Za-z0-9_-]+)/g)].map((m) => m[1]);
    if (todos.length > 0) return todos.at(-1);
    await new Promise((ok) => setTimeout(ok, 100));
  }
  throw new Error("o e-mail de confirmação não chegou ao registro");
}

/** A conta, como o app a deixa: perfil inteiro com GIFs, servidores, amigo e um servidor na VPS. */
async function criarAConta(servico) {
  const identidade = b64(aleatorio(32));
  const { corpo: { desafio } } = await api(servico, "POST", "/v1/desafio", { corpo: {} });
  const criada = operar({ acao: "criar", identidade, email: EMAIL, senha: SENHA, desafio, acaso: b64(aleatorio(28)) });
  assert.equal(criada.erro, undefined, JSON.stringify(criada));
  const criou = await api(servico, "POST", "/v1/contas", { corpo: criada.pedido });
  assert.ok([200, 201].includes(criou.status), `criar: ${criou.status} ${JSON.stringify(criou.corpo)}`);
  assert.equal((await api(servico, "POST", "/v1/confirmar", { corpo: { token: await tokenDoCorreio(servico) } })).status, 200);

  const { corpo: { sal } } = await api(servico, "POST", "/v1/sal", { corpo: { email: EMAIL } });
  const { auth } = operar({ acao: "derivar", senha: SENHA, sal });
  const entrou = await api(servico, "POST", "/v1/entrar", { corpo: { email: EMAIL, auth, aparelho: "SEELE 2.0.4 (roteiro)" } });
  assert.equal(entrou.status, 200, JSON.stringify(entrou.corpo));
  const sessao = entrou.corpo.sessao;
  // Do tamanho da foto do dono (a imagem do perfil padrão no Mac dele tem
  // ~130 KB). Acima de 2 MiB em `data:`, o Chromium descartava a propriedade
  // `--entrada-miolo`/`--entrada-contorno` em silêncio (a anexos-e-perfis
  // tirou as imagens das variáveis; `perfil-com-gif-grande.cjs` prova).
  const foto = gifAnimado(128, 128, 8);
  const capa = gifAnimado(400, 150, 3);
  const subir = async (dados) => {
    const selada = operar({ acao: "imagem_selar", identidade, bytes: b64(dados), tipo: "image/gif", acaso: b64(aleatorio(12)) });
    assert.equal(selada.erro, undefined, JSON.stringify(selada).slice(0, 200));
    const id = b64(aleatorio(32));
    const subiu = await api(servico, "PUT", `/v1/imagens/${id}`, { sessao, bytes: Buffer.from(selada.cifrado, "base64url") });
    assert.equal(subiu.status, 200, `PUT imagem: ${subiu.status} ${JSON.stringify(subiu.corpo)}`);
    return { id, tipo: "image/gif", bytes: dados.length, sha256: sha(dados) };
  };
  const perfil = { revisao: 7, nome_exibido: "Dona do SEELE", pronomes: "ela/dela", status: "logou, trouxe", bio: "Perfil gravado como o app grava.", cor: "#b48cff", efeito: "Aurora" };
  let lista = null;
  for (const conteudo of [
    { tipo: "perfil_completo", ...perfil, foto: await subir(foto), capa: await subir(capa) },
    { tipo: "perfil", nome: perfil.nome_exibido, avatar: null, banner: null },
    { tipo: "servidor", chave: "#HGGAN-47VNY-SBMNK-9T2NK", nome: "Eszuiz0boys", endereco: "#HGGAN-47VNY-SBMNK-9T2NK" },
    { tipo: "servidor", chave: "216.238.100.11:9001", nome: "Teste", endereco: "216.238.100.11:9001" },
    { tipo: "servidor", chave: "hospedado/mac/mesa", nome: "Mesa do Mac", endereco: "#MESA-1", hospedado_em: "Mac" },
    { tipo: "amigo", codigo: "ANA", nome: "Ana", e_ponte: false },
  ]) {
    const mudou = operar({ acao: "listas_mudar", identidade, lista, conteudo, agora_ms: Date.now(), aparelho: "SEELE 2.0.4" });
    assert.equal(mudou.erro, undefined, `${conteudo.tipo}: ${JSON.stringify(mudou)}`);
    lista = mudou.lista;
  }
  let envio = operar({ acao: "listas_enviar", identidade, lista, acaso: b64(aleatorio(12 * 8)) });
  if (envio.erro === "acaso-curto") envio = operar({ acao: "listas_enviar", identidade, lista, acaso: b64(aleatorio(envio.precisa)) });
  assert.equal(envio.erro, undefined, JSON.stringify(envio));
  const gravou = await api(servico, "POST", "/v1/listas", { corpo: envio.pedido, sessao });
  assert.equal(gravou.status, 200, JSON.stringify(gravou.corpo));

  // O servidor da VPS, como a frota o deixa (e em que este aparelho nunca entrou).
  const agora = Math.floor(Date.now() / 1000);
  // A aparência real, como a frota a deixa: o ícone e o banner guardados pelo
  // hash, e citados pela aparência do servidor.
  const icone = gifAnimado(64, 64, 1);
  const banner = gifAnimado(300, 100, 1);
  const citada = (bytes) => ({ sha256: sha(bytes), tipo: "image/gif", bytes: bytes.length });
  for (const bytes of [icone, banner]) {
    execFileSync("sqlite3", [servico.banco, `INSERT INTO imagens_de_servidor (sha256, tipo, bytes, criado_em) VALUES ('${sha(bytes)}', 'image/gif', X'${Buffer.from(bytes).toString("hex")}', ${agora})`]);
  }
  const aparencia = JSON.stringify({ nome: "Saguadins", icone: citada(icone), icone_animado: null, banner: citada(banner) }).replace(/'/g, "''");
  execFileSync("sqlite3", [servico.banco, `INSERT INTO servidores_na_vps (id, conta_titular, codigo_do_servidor, host_da_frota, estado, bancado_por, aparencia_pendente, criado_em, atualizado_em, aparencia_atual) VALUES ('vps-1', '${criada.pedido.chave_publica}', '${CODIGO_DA_VPS}', 'frota-1', 'no_ar', 'teste', NULL, ${agora}, ${agora}, '${aparencia}')`]);
  const naVps = await api(servico, "GET", "/v1/servidores-na-vps", { sessao });
  assert.equal(naVps.corpo?.servidores?.length, 1, `a VPS da conta: ${JSON.stringify(naVps.corpo)}`);
  await api(servico, "POST", "/v1/sair", { corpo: {}, sessao });
  return { perfil, foto, capa, daVps: { icone: sha(icone), banner: sha(banner) } };
}

// ------------------------------------------------- a volta, no navegador

async function rodar(motor, tipo, pagina0, servico, conta, { celular = false, ponto = null, volta = null } = {}) {
  const navegador = await tipo.launch({ headless: true });
  const nome = `${celular ? `${motor} celular 390` : motor}${volta ? ` (o ponto volta: ${volta})` : ""}`;
  try {
    const ctx = await navegador.newContext(celular
      ? { viewport: { width: 390, height: 844 }, isMobile: motor === "chromium", hasTouch: true }
      : { viewport: { width: 1440, height: 900 } });
    // O Ramal leva a conta para Você e o código para Amigos. Entrar
    // pelas ações à vista, sem clicar nos comandos escondidos da base.
    if (celular) await ctx.addInitScript(() => localStorage.setItem("seele.casca", "celular"));
    // Nada sai da máquina: só a página e o serviço, e o ponto de encontro das
    // chamadas desviado para o de bancada quando o caso o abre (`pontoAberto`).
    const locais = [pagina0.origem, new URL(servico.url).origin];
    let pontoAberto = false;
    await ctx.route("**/*", async (rota) => {
      try {
        const url = new URL(rota.request().url());
        if (locais.includes(url.origin)) return await rota.continue();
        if (pontoAberto && ponto && url.origin === ORIGEM_DO_PONTO && url.pathname === "/chamada/1") {
          return await rota.fulfill({ response: await rota.fetch({ url: ponto.url }) });
        }
        return await rota.abort();
      } catch (falha) {
        // A página repete o pedido ao ponto sozinha, e o contexto pode fechar
        // com um no meio: não há mais a quem responder. Sem isto, a rejeição
        // derrubava o Node fora do `finally`, e o seele-contas e o
        // seele-encontro ficavam órfãos (ciclo 3b1c04ce da bateria).
        if (!/disposed|has been closed/i.test(String(falha))) throw falha;
      }
    });
    const pagina = await ctx.newPage();
    const erros = [];
    const avisos = [];
    pagina.on("pageerror", (e) => erros.push(String(e)));
    pagina.on("console", (m) => { if (["warning", "error"].includes(m.type())) avisos.push(m.text().slice(0, 300)); });
    await pagina.goto(pagina0.origem);
    await pagina.waitForFunction(() => typeof abrirServer === "function" && document.getElementById("secao-conta-web"));
    assert.equal(await pagina.evaluate(() => PONTE_NO_LUGAR_DO_TAURI), true, "a página não está no modo navegador");
    const antes = await pagina.evaluate(() => document.getElementById("boot-perfil-nome").textContent);

    if (celular) {
      assert.equal(await pagina.evaluate(() => document.documentElement.dataset.casca), "celular", `${nome}: a casca não é a do celular`);
      await pagina.click("#cel-lugar-voce");
      await pagina.click('#cel-lugar-folha [data-linha="conta"]');
    } else {
      await pagina.evaluate(() => abrirServer("tela-boot"));
      await pagina.click("#secao-conta-web");
    }
    await pagina.waitForSelector("#painel-conta-web:not([hidden])");
    assert.equal(await pagina.evaluate(() => document.body.innerText.includes("A conta ainda não está disponível")), false,
      `${nome}: a página diz que a conta não está disponível`);
    if (celular && capturas) await pagina.screenshot({ path: path.join(capturas, `celular-conta-entrar-390-${motor}.png`) });
    await pagina.fill("#conta-web-email", EMAIL);
    await pagina.fill("#conta-web-senha", SENHA);
    const clicou = Date.now();
    await pagina.click("#conta-web-entrar");
    await pagina.waitForFunction(() => !document.getElementById("conta-web-dentro").hidden, null, { timeout: 90000 })
      .catch(async () => { throw new Error(`${nome}: não entrou: «${await pagina.textContent("#conta-web-status")}»`); });
    const entrou = Date.now();
    await pagina.evaluate(() => fecharServerMesmo());

    // 1. O perfil, na tela inicial e no padrão desta origem.
    await pagina.waitForFunction((nome) => document.getElementById("boot-perfil-nome").textContent === nome
      // A foto é um `<img>` na bolinha e a capa uma camada com fundo no
      // botão (anexos-e-perfis, 3bb86438: fora das variáveis CSS).
      && (document.querySelector("#boot-perfil-inicial > img.boot-perfil-foto")?.getAttribute("src") ?? "") !== ""
      && /url\(/.test(document.querySelector("#boot-perfil > span.boot-perfil-capa")?.style.backgroundImage ?? ""), conta.perfil.nome_exibido, { timeout: PRAZO_MS })
      .catch(async () => {
        const visto = await pagina.evaluate(async () => ({ nome: document.getElementById("boot-perfil-nome").textContent, estilo: document.getElementById("boot-perfil").getAttribute("style"), contorno: document.getElementById("boot-perfil").dataset.contorno, urls: Object.fromEntries(["foto", "capa"].map((l) => [l, (perfilPadraoAtual()?.[l]?.url ?? "").length])) }));
        throw new Error(`${motor}: o «Seu perfil» da tela inicial não trouxe o perfil da conta: ${JSON.stringify(visto).slice(0, 1200)}\navisos: ${avisos.join("\n")}`);
      });
    const perfilVisto = Date.now();
    // A tela recebe a imagem reduzida ao lugar dela; o armazém desta origem
    // guarda o GIF inteiro da conta, pelo sha256.
    const padrao = await pagina.evaluate(async () => {
      const p = await invoke("perfil_padrao");
      const guardada = (hash) => noBancoDoPadrao(["imagens"], "readonly", (loja) => loja.get(hash));
      const decodifica = (url) => new Promise((ok) => { const i = new Image(); i.onload = () => ok(i.naturalWidth > 0); i.onerror = () => ok(false); i.src = url; });
      const lado = async (img) => img && { hash: img.hash, tipo: img.tipo, dados: Array.from(new Uint8Array((await guardada(img.hash)) ?? [])), naTela: await decodifica(img.url) };
      return { ...p, foto: await lado(p.foto), capa: await lado(p.capa) };
    });
    for (const campo of ["nome_exibido", "pronomes", "status", "bio", "cor", "efeito"]) {
      assert.equal(padrao[campo], conta.perfil[campo], `${motor}: o ${campo} do perfil padrão não é o da conta`);
    }
    for (const lado of ["foto", "capa"]) {
      assert.equal(padrao[lado]?.hash, sha(conta[lado]), `${motor}: a ${lado} do perfil padrão não é o GIF da conta`);
      assert.equal(padrao[lado].tipo, "image/gif", `${motor}: a ${lado} não ficou GIF`);
      assert.equal(sha(Uint8Array.from(padrao[lado].dados)), sha(conta[lado]), `${motor}: o armazém desta origem não tem os bytes da ${lado} da conta`);
      assert.equal(padrao[lado].naTela, true, `${motor}: a ${lado} que vai à tela não decodifica`);
    }
    console.log(`conta-traz-tudo: ${nome}: 1. o perfil (nome, textos, foto e capa em GIF) chegou à tela inicial`);

    // 2. Os servidores: os dois salvos e o da VPS, sem o hospedado.
    await pagina.waitForFunction(() => document.querySelectorAll("#boot-servidores-lista > li").length === 3, null, { timeout: PRAZO_MS })
      .catch(async () => { throw new Error(`${motor}: a lista de servidores: ${await pagina.textContent("#boot-servidores-lista")}`); });
    const servidores = await pagina.textContent("#boot-servidores-lista");
    for (const nome of ["Eszuiz0boys", "Teste", "Saguadins"]) assert.ok(servidores.includes(nome), `${motor}: falta o ${nome} na tela inicial: ${servidores}`);
    assert.ok(!servidores.includes("Mesa do Mac"), `${motor}: o hospedado no Mac entrou na tela inicial`);
    console.log(`conta-traz-tudo: ${nome}: 2. os servidores salvos e o da VPS na tela inicial`);
    if (!celular) {
      // O cartão do da VPS, com a imagem e o banner da conta (os bytes que a
      // conta guarda, pelo hash), sem a página ter entrado nele.
      const cartao = await pagina.waitForFunction(() => {
        const botao = [...document.querySelectorAll("#boot-servidores-lista .servidor-linha")].find((b) => b.textContent.includes("Saguadins"));
        const banner = botao?.querySelector(".servidor-banner[data-carregado] img")?.getAttribute("src") ?? null;
        const ladrilho = botao?.querySelector(".servidor-sigla");
        const fundo = ladrilho?.dataset.comImagem === "sim" ? (getComputedStyle(ladrilho).backgroundImage.match(/url\("?(data:[^")]+)"?\)/)?.[1] ?? null) : null;
        return banner && fundo ? { banner, fundo } : null;
      }, null, { timeout: PRAZO_MS }).then((h) => h.jsonValue())
        .catch(async () => {
          const visto = await pagina.evaluate(() => [...document.querySelectorAll("#boot-servidores-lista .servidor-linha")].map((b) => b.outerHTML.slice(0, 400)));
          throw new Error(`${motor}: o cartão do servidor da VPS não desenhou a imagem e o banner da conta: ${JSON.stringify(visto)}\navisos: ${avisos.join("\n")}`);
        });
      const dosBytes = (uri) => sha(Buffer.from(uri.slice(uri.indexOf(",") + 1), "base64"));
      assert.equal(dosBytes(cartao.banner), conta.daVps.banner, `${motor}: o banner do cartão não é o da conta`);
      assert.equal(dosBytes(cartao.fundo), conta.daVps.icone, `${motor}: a imagem do cartão não é a da conta`);
      console.log(`conta-traz-tudo: ${nome}: 2. o cartão do da VPS desenha a imagem e o banner da conta`);
    }

    // 3. Os amigos.
    // O nome do amigo é o `value` do campo de renomear (`linhaDoAmigo`).
    await pagina.waitForFunction(() => !document.getElementById("boot-amigos").hidden
      && [...document.querySelectorAll("#boot-amigos-lista .amigo-cartao")].some((li) => li.querySelector(".amigo-nome")?.value === "Ana"
        && li.querySelector(".amigo-codigo")?.textContent === "ANA"), null, { timeout: PRAZO_MS })
      .catch(async () => {
        const visto = await pagina.evaluate(async () => ({
          lista: document.getElementById("boot-amigos-lista").textContent.trim(),
          escondido: document.getElementById("boot-amigos").hidden,
          amigos: await invoke("amigos").catch((f) => `falhou: ${JSON.stringify(f)}`),
          daConta: contaDaPaginaAtual?.ler()?.amigos ?? null,
        }));
        throw new Error(`${motor}: o amigo da conta não apareceu: ${JSON.stringify(visto).slice(0, 600)}\navisos: ${avisos.join("\n")}`);
      });
    const tudo = Date.now();
    console.log(`conta-traz-tudo: ${nome}: 3. o amigo da conta na tela inicial`);
    if (celular) {
      // O comando comum passou de «Entrar» para «Conta».
      const rotulo = await pagina.evaluate(() => document.getElementById("cel-entrar-conta").textContent.trim());
      assert.equal(rotulo, "Conta", `${nome}: o botão do alto do início não virou «Conta»: «${rotulo}»`);
      // E o que chegou está à vista no início do celular, não só no DOM.
      const visivel = await pagina.evaluate(() => ({
        perfil: document.querySelector("#cel-lugar-voce .cel-lugar-avatar[data-com-retrato] img")?.checkVisibility() ?? false,
        lista: [...document.querySelectorAll("#boot-servidores-lista > li")].filter((li) => li.checkVisibility()).length,
      }));
      assert.ok(visivel.perfil && visivel.lista === 3, `${nome}: o perfil e os servidores da conta não estão à vista: ${JSON.stringify(visivel)}`);
      await pagina.click("#cel-lugar-voce");
      const voce = pagina.locator('#cel-lugar-folha [data-lugar="voce"]');
      assert.equal(await voce.locator('.cel-linha-pessoa b').innerText(), conta.perfil.nome_exibido);
      assert.ok(await voce.locator('.cel-lugar-avatar-grande img').isVisible());
      await pagina.click("#cel-lugar-folha .cel-lugar-fechar");
      await pagina.click("#cel-lugar-amigos");
      await pagina.waitForSelector("#boot-codigo", { state: "visible" });
      assert.ok(await pagina.locator('#boot-amigos-lista .amigo-nome').first().isVisible());
    } else {
      // Desde a 2.0.7 a página larga tem a moldura do Ramal, como o app: o
      // SEU CÓDIGO e os amigos moram na janela Amigos (`moldura-so-na-larga.cjs`).
      await pagina.click("#tela-boot .ramal-inicio-amigos");
      await pagina.waitForSelector("#ramal-agenda #boot-codigo", { state: "visible" });
      assert.ok(await pagina.locator('#ramal-agenda #boot-amigos-lista .amigo-nome').first().isVisible(),
        `${nome}: o amigo da conta não está à vista na janela Amigos`);
    }

    // 4. O SEU CÓDIGO no navegador: sem o ponto de encontro, sem tom de erro.
    const lerOCodigo = () => pagina.evaluate(() => {
      const quadro = document.getElementById("boot-codigo");
      const sonda = document.createElement("span");
      sonda.style.color = "var(--seele-laranja-nerv)";
      document.body.append(sonda);
      const laranja = getComputedStyle(sonda).color;
      sonda.remove();
      return {
        frase: document.getElementById("boot-codigo-estado")?.textContent.trim() ?? "",
        recebe: quadro?.dataset.recebe ?? null,
        botoes: [...(quadro?.querySelectorAll("button") ?? [])].filter((b) => !b.hidden && b.checkVisibility()).map((b) => b.textContent.trim()).filter((t) => t !== "Copiar"),
        bordaLaranja: Boolean(quadro) && getComputedStyle(quadro).borderLeftColor === laranja,
        documento: window.marcaDoDocumento ?? null,
      };
    });
    const esperarOCodigo = async (frase, prazo) => {
      await pagina.waitForFunction((f) => document.getElementById("boot-codigo-estado")?.textContent.trim() === f, frase, { timeout: prazo })
        .catch(async () => { throw new Error(`${nome}: o SEU CÓDIGO não chegou a «${frase}»: ${JSON.stringify(await lerOCodigo())}`); });
      return lerOCodigo();
    };
    await pagina.evaluate(() => { window.marcaDoDocumento = "o mesmo"; });
    const semPonto = await esperarOCodigo(FRASE_SEM_PONTO, PRAZO_MS);
    assert.equal(semPonto.recebe, "espera", `${nome}: sem o ponto, o quadro não ficou no tom neutro: ${JSON.stringify(semPonto)}`);
    assert.equal(semPonto.bordaLaranja, false, `${nome}: sem o ponto, o quadro ficou laranja (tom de erro): ${JSON.stringify(semPonto)}`);
    assert.deepEqual(semPonto.botoes, ["Tentar receber de novo"], `${nome}: o botão do quadro sem o ponto: ${JSON.stringify(semPonto)}`);
    if (capturas) {
      await pagina.locator("#boot-codigo").scrollIntoViewIfNeeded();
      await pagina.screenshot({ path: path.join(capturas, `${celular ? "celular-codigo-sem-ponto-390" : "codigo-sem-ponto-1440"}-${motor}.png`) });
    }
    console.log(`conta-traz-tudo: ${nome}: 4. sem o ponto de encontro, o SEU CÓDIGO diz a frase neutra, sem laranja, com «Tentar receber de novo»`);

    // 5. O ponto volta, e a página volta a receber sozinha (ninguém toca no
    // botão): pela rede que volta, pela aba que fica visível, ou pelo relógio
    // de 60 s.
    if (ponto && volta) {
      pontoAberto = true;
      const voltou = Date.now();
      if (volta === "rede") await pagina.evaluate(() => window.dispatchEvent(new Event("online")));
      if (volta === "aba") await pagina.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      const recebendo = await esperarOCodigo(FRASE_RECEBENDO, volta === "relogio" ? 75_000 : PRAZO_MS);
      assert.equal(recebendo.recebe, "sim", `${nome}: recebendo, o quadro não diz que recebe: ${JSON.stringify(recebendo)}`);
      assert.deepEqual(recebendo.botoes, [], `${nome}: recebendo, o botão ficou: ${JSON.stringify(recebendo)}`);
      assert.equal(recebendo.documento, "o mesmo", `${nome}: a página recarregou`);
      console.log(`conta-traz-tudo: ${nome}: 5. o ponto voltou e, ${((Date.now() - voltou) / 1000).toFixed(1)} s depois, «${FRASE_RECEBENDO}» sem tocar no botão`);
    }
    if (capturas && volta !== "relogio") {
      if (celular) await pagina.click("#cel-lugar-folha .cel-lugar-fechar");
      else await pagina.keyboard.press("Escape");
      await pagina.locator(celular ? "#cel-lugar-voce" : "#boot-perfil").scrollIntoViewIfNeeded();
      if (celular) await pagina.screenshot({ path: path.join(capturas, `celular-inicio-com-a-conta-390-${motor}.png`), fullPage: true });
      else await pagina.screenshot({ path: path.join(capturas, `${motor}-tela-inicial.png`) });
    }

    assert.deepEqual(erros, [], `${motor}: erros na página`);
    assert.notEqual(antes, conta.perfil.nome_exibido);
    console.log(`conta-traz-tudo: ${nome}: entrar levou ${((entrou - clicou) / 1000).toFixed(1)} s (o Argon2id); depois, o perfil em ${((perfilVisto - entrou) / 1000).toFixed(1)} s e tudo em ${((tudo - entrou) / 1000).toFixed(1)} s, sem recarregar`);
    await ctx.close();
  } finally {
    await navegador.close();
  }
}

(async () => {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "conta-traz-tudo-"));
  const pagina = await servirAPagina();
  const servico = await subirOServico(pagina.origem, pasta);
  // Os filhos saem com a bancada mesmo quando ela morre fora do `finally`.
  const filhos = [servico.filho];
  process.on("exit", () => { for (const f of filhos) f.kill(); });
  pagina.servico(servico.url);
  const ponto = await subirOPonto(pagina.origem);
  filhos.push(ponto.filho);
  try {
    const conta = await criarAConta(servico);
    console.log(`conta-traz-tudo: a conta tem foto de ${conta.foto.length} e capa de ${conta.capa.length} bytes (GIF), 3 servidores (1 hospedado), 1 amigo e 1 servidor na VPS`);
    const motores = (process.env.MOTORES ?? "chromium,webkit").split(",");
    for (const motor of motores) await rodar(motor, engines[motor](), pagina, servico, conta, { ponto, volta: "rede" });
    for (const motor of motores) await rodar(motor, engines[motor](), pagina, servico, conta, { celular: true, ponto, volta: "aba" });
    // O relógio de 60 s, uma vez (a espera é de verdade).
    await rodar(motores[0], engines[motores[0]](), pagina, servico, conta, { celular: true, ponto, volta: "relogio" });
    console.log("conta-traz-tudo: ok");
  } finally {
    servico.filho.kill();
    ponto.filho.kill();
    pagina.servidor.close();
    fs.rmSync(pasta, { recursive: true, force: true });
  }
})().catch((falha) => {
  console.error("conta-traz-tudo: FALHOU");
  console.error(falha);
  process.exit(1);
});
