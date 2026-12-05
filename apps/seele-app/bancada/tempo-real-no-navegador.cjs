// **Tempo real no navegador** (2.0.7): o caso da Maria, numa página de
// verdade (`ui/` inteira), contra um servidor de verdade
// (`crates/seele-server/examples/servidor_da_bancada.rs`).
//
//   node apps/seele-app/bancada/tempo-real-no-navegador.cjs <seele_web.wasm> <servidor_da_bancada> <chromium|webkit> [--json saída]
//
// O relato do dono: «A Maria mandou uma mensagem ANTES de pôr a foto; depois
// o nome dela apareceu, mas a foto não (nas mensagens antigas).» O roteiro:
//
// 1. a Maria e o dono entram; ele fica na conversa, ela no mesmo canal;
// 2. a Maria manda uma mensagem **sem foto e com o nome antigo**; o dono a vê
//    desenhada (o `li.mensagem` com o avatar de iniciais);
// 3. **o ícone nativo** (`escolher_minha_imagem`, o retrato de 0.9): mede, na
//    página do dono, quanto leva até o avatar da mensagem antiga ganhar a foto;
// 4. **o nome** (`gravar_perfil`, o nome exibido): mede até o nome da
//    mensagem antiga ser o novo;
// 5. **a foto do perfil oficial** (`enviar_imagem_do_perfil`, o caminho do
//    «Seu perfil»): mede até o avatar da mensagem antiga mostrar a foto nova
//    (outra imagem que a do passo 3);
// 6. **a lista de pessoas**: o mesmo, na linha da Maria.
//
// A meta é < 3 s em cada tela. A saída (`--json`) leva os tempos medidos.

"use strict";

const fs = require("fs");
const http = require("http");
const os = require("os");
const path = require("path");
const readline = require("readline");
const { spawn } = require("child_process");

const raiz = path.resolve(__dirname, "..");
const { chromium, webkit } = require("./playwright.cjs");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");
const argumentos = process.argv.slice(2);
const opcao = (nome) => (argumentos.includes(nome) ? argumentos[argumentos.indexOf(nome) + 1] : null);
const [caminhoDoWasm, caminhoDoServidor, qualNavegador = "chromium"] = argumentos.filter(
  (a, i) => !a.startsWith("--") && argumentos[i - 1] !== "--json",
);
const saidaJson = opcao("--json");
if (![caminhoDoWasm, caminhoDoServidor].every((c) => c && fs.existsSync(c))) {
  console.error("uso: node tempo-real-no-navegador.cjs <seele_web.wasm> <servidor_da_bancada> <chromium|webkit> [--json saída]");
  process.exit(2);
}
const META_MS = 3000;

const falhas = [];
const medidas = {};
const confere = (caso, condicao, detalhe) => {
  if (!condicao) falhas.push(`${caso}: ${detalhe}`);
};

const TIPOS = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".json": "application/json",
  ".woff2": "font/woff2",
};

function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "tempo-real-"));
  fs.cpSync(path.join(raiz, "ui"), pasta, { recursive: true });
  fs.copyFileSync(caminhoDoWasm, path.join(pasta, "seele_web.wasm"));
  return http.createServer((pedido, resposta) => {
    const nome = decodeURIComponent(new URL(pedido.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    const arquivo = path.join(pasta, nome);
    if (!arquivo.startsWith(pasta) || !fs.existsSync(arquivo) || fs.statSync(arquivo).isDirectory()) {
      resposta.writeHead(404).end();
      return;
    }
    resposta.writeHead(200, { ...cabecalhosDaOrigem(`/${nome}`), "content-type": TIPOS[path.extname(nome)] ?? "application/octet-stream" });
    resposta.end(fs.readFileSync(arquivo));
  });
}

let servidorVivo = null;
process.on("exit", () => {
  try {
    servidorVivo?.kill("SIGKILL");
  } catch {
    // Já saiu.
  }
});

function subirOServidor() {
  const processo = spawn(caminhoDoServidor, [], { stdio: ["pipe", "pipe", "inherit"] });
  servidorVivo = processo;
  return new Promise((ok, falha) => {
    readline.createInterface({ input: processo.stdout }).once("line", (linha) => ok({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => falha(new Error(`o servidor da bancada saiu com ${codigo}`)));
  });
}

/** Um PNG de uma cor só, `largura` × `altura`. */
function pngLiso(largura, altura, [r, g, b]) {
  const zlib = require("node:zlib");
  const crc32 = (bytes) => {
    let c = ~0;
    for (const byte of bytes) {
      c ^= byte;
      for (let k = 0; k < 8; k += 1) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
    }
    return ~c >>> 0;
  };
  const pedaco = (tipo, dados) => {
    const comTipo = Buffer.concat([Buffer.from(tipo, "ascii"), dados]);
    const tamanho = Buffer.alloc(4);
    tamanho.writeUInt32BE(dados.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(comTipo));
    return Buffer.concat([tamanho, comTipo, crc]);
  };
  const cabecalho = Buffer.alloc(13);
  cabecalho.writeUInt32BE(largura, 0);
  cabecalho.writeUInt32BE(altura, 4);
  cabecalho.set([8, 2, 0, 0, 0], 8);
  const linha = Buffer.alloc(largura * 3 + 1);
  for (let x = 0; x < largura; x += 1) linha.set([r, g, b], 1 + x * 3);
  const linhas = Buffer.concat(Array.from({ length: altura }, () => linha));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    pedaco("IHDR", cabecalho),
    pedaco("IDAT", zlib.deflateSync(linhas)),
    pedaco("IEND", Buffer.alloc(0)),
  ]);
}

const invocar = (aba, comando, args) =>
  aba.evaluate(
    async ({ comando, args }) => {
      try {
        return { ok: await window.__TAURI__.core.invoke(comando, args) };
      } catch (erro) {
        return { erro };
      }
    },
    { comando, args },
  );

async function escolherNoSeletor(aba, arquivo, comando, args = {}) {
  const seletor = aba.waitForEvent("filechooser");
  const chamada = invocar(aba, comando, args);
  await (await seletor).setFiles(arquivo);
  return chamada;
}

async function abrirUmaPagina(navegador, endereco) {
  const contexto = await navegador.newContext({ viewport: { width: 1440, height: 900 }, bypassCSP: true });
  const aba = await contexto.newPage();
  const doConsole = [];
  aba.on("console", (m) => doConsole.push(`${m.type()}: ${m.text()}`));
  aba.on("pageerror", (e) => doConsole.push(`pageerror: ${e.message}`));
  await aba.goto(`${endereco}index.html`);
  return { contexto, aba, doConsole };
}

/** Entra pelo link, como o ENTRAR: a identidade, o `depoisDeConectar` da tela e o botão da chegada. */
async function entrarPeloLink(aba, link, apelido) {
  const r = await aba.evaluate(
    async ({ link, apelido }) => {
      const identidade = await identidadeDaPagina();
      const lido = await identidade.abrir(link);
      const entrada = await identidade.entrar(apelido);
      if (entrada.ok) depoisDeConectar(entrada.resposta, lido.endereco);
      return { lido, entrada: { ok: entrada.ok, erro: entrada.erro } };
    },
    { link, apelido },
  );
  if (!r.entrada.ok) return r;
  await aba.waitForFunction(() => !$("tela-auth").hidden || !$("tela-sessao").hidden, null, { timeout: 15000 });
  if (await aba.evaluate(() => !$("tela-auth").hidden)) {
    await aba.waitForFunction(() => !$("auth-botao").disabled && !$("auth-botao").hidden, null, { timeout: 15000 });
    await aba.click("#auth-botao", { timeout: 8000 });
  }
  await aba.waitForFunction(() => !$("tela-sessao").hidden && vistaDaJanela.sessao !== null && desenhado !== null, null, { timeout: 15000 });
  return r;
}

/**
 * Mede quanto leva até `condicao` valer na página, olhando a cada quadro (o
 * desenho é por quadro). O relógio começa em `desde`: o `Date.now()` que a
 * bancada leu **antes** da ação, no mesmo relógio da máquina que as páginas
 * leem — o tempo inclui o comando, o servidor, a difusão e o desenho.
 */
async function medirAte(aba, condicao, arg, desde, prazoMs = 15_000) {
  return aba.evaluate(
    async ({ fonte, arg, desde, prazoMs }) => {
      const condicao = new Function("arg", `return (${fonte})(arg);`);
      for (;;) {
        const lido = condicao(arg);
        if (lido && lido.pronto) return { ms: Date.now() - desde, lido };
        if (Date.now() - desde > prazoMs) return { ms: null, lido };
        await new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0)));
      }
    },
    { fonte: condicao.toString(), arg, desde, prazoMs },
  );
}

/** O avatar e o nome da mensagem da Maria, como o dono vê. */
function mensagemDaMaria({ corpo }) {
  const itens = [...document.querySelectorAll("li.mensagem")];
  const item = itens.find((li) => li.textContent.includes(corpo));
  if (!item) return { pronto: false, achou: false };
  const avatar = item.querySelector(".mensagem-avatar");
  const autor = item.querySelector(".mensagem-autor");
  return {
    achou: true,
    fundo: avatar ? getComputedStyle(avatar).backgroundImage.slice(0, 80) : null,
    fundoInteiro: avatar ? getComputedStyle(avatar).backgroundImage : null,
    comRetrato: avatar?.dataset.comRetrato ?? null,
    autor: autor?.textContent ?? null,
  };
}

(async () => {
  const servidorDaPagina = servirAPagina();
  await new Promise((r) => servidorDaPagina.listen(0, "127.0.0.1", r));
  const endereco = `http://localhost:${servidorDaPagina.address().port}/`;
  const servidor = await subirOServidor();
  const navegador = qualNavegador === "webkit" ? await webkit().launch() : await chromium().launch();
  const paginas = [];
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "tempo-real-imagens-"));
  try {
    // 1. as duas entram.
    const dono = await abrirUmaPagina(navegador, endereco);
    const maria = await abrirUmaPagina(navegador, endereco);
    paginas.push(dono, maria);
    for (const [pagina, apelido] of [[dono, "dono"], [maria, "maria"]]) {
      const { entrada } = await entrarPeloLink(pagina.aba, servidor.link, apelido);
      confere("1", entrada?.ok === true, `${apelido} não entrou: ${JSON.stringify(entrada)}`);
    }
    if (falhas.length) throw new Error("a entrada falhou");
    const retrato = (await invocar(dono.aba, "snapshot", {})).ok;
    const canal = retrato?.channels?.[0]?.id;
    for (const pagina of [dono, maria]) await invocar(pagina.aba, "open_channel", { channel: canal });
    // A tela do dono abre o canal pela própria interface (o clique na lista).
    await dono.aba.evaluate((canal) => {
      const botao = document.querySelector(`[data-canal="${canal}"], [data-channel="${canal}"]`);
      botao?.click();
    }, canal);

    // A leitura da mensagem, posta na página do dono.
    await dono.aba.evaluate((fonte) => {
      window.mensagemDaMaria = new Function("arg", `return (${fonte})(arg);`);
    }, mensagemDaMaria.toString());

    // 2. a mensagem antes da foto.
    const corpo = `oi, sou a Maria (${Date.now()})`;
    let t0 = Date.now();
    await invocar(maria.aba, "send_message", { channel: canal, body: corpo });
    const viu = await medirAte(dono.aba, (arg) => {
      const lido = window.mensagemDaMaria(arg);
      return { ...lido, pronto: lido.achou };
    }, { corpo }, t0, 10_000);
    medidas.mensagem_nova_ms = viu.ms;
    if (viu.ms === null) {
      const diag = await dono.aba.evaluate(async () => ({
        telaSessao: document.getElementById("tela-sessao")?.hidden,
        itens: document.querySelectorAll("li.mensagem").length,
        mensagens: (await window.__TAURI__.core.invoke("messages")).map((m) => m.body),
        telas: [...document.querySelectorAll("[id^='tela-']")].filter((t) => !t.hidden).map((t) => t.id),
      }));
      falhas.push(`2: diagnóstico ${JSON.stringify(diag)}`);
    }
    confere("2", viu.ms !== null, `o dono não viu a mensagem da Maria desenhada: ${JSON.stringify(viu.lido)}`);
    confere("2", viu.lido?.comRetrato !== "sim", `a mensagem nasceu já com foto: ${JSON.stringify(viu.lido)}`);
    if (falhas.length) throw new Error("a mensagem não foi desenhada; o resto depende dela");

    // 3. o ícone nativo.
    const vermelho = path.join(pasta, "vermelho.png");
    fs.writeFileSync(vermelho, pngLiso(96, 96, [220, 30, 30]));
    const iconeAntes = viu.lido.fundoInteiro;
    t0 = Date.now();
    const escolheu = await escolherNoSeletor(maria.aba, vermelho, "escolher_minha_imagem");
    confere("3", escolheu.ok === true, `escolher_minha_imagem: ${JSON.stringify(escolheu)}`);
    const icone = await medirAte(dono.aba, (arg) => {
      const lido = window.mensagemDaMaria(arg);
      return { ...lido, pronto: lido.comRetrato === "sim" && lido.fundoInteiro !== arg.antes };
    }, { corpo, antes: iconeAntes }, t0);
    medidas.icone_nativo_na_mensagem_antiga_ms = icone.ms;
    confere("3", icone.ms !== null && icone.ms < META_MS, `o ícone nativo não chegou à mensagem antiga em ${META_MS} ms: ${JSON.stringify(icone)}`);

    // 4. o nome.
    const nomeNovo = "Maria Clara";
    const perfis = (await invocar(maria.aba, "perfis", {})).ok ?? [];
    const me = (await invocar(maria.aba, "snapshot", {})).ok?.me;
    const meu = perfis.find((p) => String(p.pessoa) === String(me));
    t0 = Date.now();
    const gravou = await invocar(maria.aba, "gravar_perfil", {
      revisao: meu?.revisao ?? 0,
      entrada: { nome_exibido: nomeNovo, pronomes: "", status: "", bio: "", cor: "#f2521f", efeito: "Nenhum" },
    });
    confere("4", gravou.erro === undefined, `gravar_perfil: ${JSON.stringify(gravou)}`);
    const nome = await medirAte(dono.aba, (arg) => {
      const lido = window.mensagemDaMaria(arg);
      return { ...lido, pronto: (lido.autor ?? "").includes(arg.nome) };
    }, { corpo, nome: nomeNovo }, t0);
    medidas.nome_na_mensagem_antiga_ms = nome.ms;
    confere("4", nome.ms !== null && nome.ms < META_MS, `o nome novo não chegou à mensagem antiga: ${JSON.stringify(nome)}`);

    // 5. a foto do perfil oficial (outra cor), pelo caminho do «Seu perfil».
    const azul = path.join(pasta, "azul.png");
    fs.writeFileSync(azul, pngLiso(256, 256, [30, 60, 220]));
    const antesDaFoto = (await dono.aba.evaluate((corpo) => window.mensagemDaMaria({ corpo }), corpo)).fundoInteiro;
    t0 = Date.now();
    const escolhida = await escolherNoSeletor(maria.aba, azul, "escolher_imagem_para_recortar", { lado: "Foto" });
    confere("5", escolhida.ok?.alca !== undefined, `escolher_imagem_para_recortar: ${JSON.stringify(escolhida).slice(0, 200)}`);
    const enviou = await invocar(maria.aba, "enviar_imagem_do_perfil", {
      lado: "Foto",
      alca: escolhida.ok?.alca,
      recorte: { x: 0, y: 0, largura: 256, altura: 256 },
    });
    confere("5", enviou.erro === undefined, `enviar_imagem_do_perfil: ${JSON.stringify(enviou)}`);
    const foto = await medirAte(dono.aba, (arg) => {
      const lido = window.mensagemDaMaria(arg);
      return { ...lido, pronto: lido.comRetrato === "sim" && lido.fundoInteiro !== arg.antes };
    }, { corpo, antes: antesDaFoto }, t0);
    medidas.foto_do_perfil_na_mensagem_antiga_ms = foto.ms;
    confere("5", foto.ms !== null && foto.ms < META_MS, `a foto do perfil não chegou à mensagem antiga: ${JSON.stringify(foto)}`);

    // 6. a lista de pessoas: o avatar da linha da Maria é o mesmo da mensagem.
    const naLista = await medirAte(dono.aba, (arg) => {
      const quadrados = [...document.querySelectorAll("[data-pessoa-do-avatar]")].filter(
        (q) => q.dataset.pessoaDoAvatar === arg.me && !q.closest("li.mensagem"),
      );
      const fundos = quadrados.map((q) => getComputedStyle(q).backgroundImage);
      const daMensagem = window.mensagemDaMaria(arg).fundoInteiro;
      return { pronto: quadrados.length > 0 && fundos.every((f) => f === daMensagem), quantos: quadrados.length };
    }, { corpo, me: String(me) }, Date.now(), 5000);
    medidas.lista_igual_a_mensagem_ms = naLista.ms;
    confere("6", naLista.ms !== null, `a Maria fora das mensagens não mostra a mesma foto: ${JSON.stringify(naLista.lido)}`);

    // 7. **quem já saiu** (a variante do campo): a Joana manda uma mensagem,
    // põe só o ícone nativo, e sai. O dono abre a conversa depois, numa página
    // nova: a mensagem antiga dela tem de vir com a foto.
    const joana = await abrirUmaPagina(navegador, endereco);
    paginas.push(joana);
    await entrarPeloLink(joana.aba, servidor.link, "joana");
    await invocar(joana.aba, "open_channel", { channel: canal });
    const corpoDaJoana = `oi, sou a Joana (${Date.now()})`;
    await invocar(joana.aba, "send_message", { channel: canal, body: corpoDaJoana });
    const verde = path.join(pasta, "verde.png");
    fs.writeFileSync(verde, pngLiso(96, 96, [30, 200, 60]));
    const daJoana = await escolherNoSeletor(joana.aba, verde, "escolher_minha_imagem");
    confere("7", daJoana.ok === true, `escolher_minha_imagem da Joana: ${JSON.stringify(daJoana)}`);
    await new Promise((r) => setTimeout(r, 500));
    await invocar(joana.aba, "disconnect", {});
    await joana.contexto.close();
    paginas.pop();
    const depois = await abrirUmaPagina(navegador, endereco);
    paginas.push(depois);
    await entrarPeloLink(depois.aba, servidor.link, "dono-de-novo");
    await invocar(depois.aba, "open_channel", { channel: canal });
    await depois.aba.evaluate((fonte) => {
      window.mensagemDaMaria = new Function("arg", `return (${fonte})(arg);`);
    }, mensagemDaMaria.toString());
    const fora = await medirAte(depois.aba, (arg) => {
      const lido = window.mensagemDaMaria(arg);
      return { ...lido, pronto: lido.achou && lido.comRetrato === "sim" };
    }, { corpo: corpoDaJoana }, Date.now(), 8000);
    medidas.quem_saiu_foto_na_mensagem_antiga_ms = fora.ms;
    confere("7", fora.ms !== null, `a mensagem antiga de quem saiu veio sem a foto: ${JSON.stringify(fora.lido)}`);
  } catch (erro) {
    falhas.push(`a bancada parou: ${erro.message}`);
  } finally {
    for (const { aba, doConsole } of paginas) {
      const erros = doConsole.filter((l) => l.startsWith("pageerror"));
      if (erros.length) console.error(`erros de página (${aba.url()}):\n${erros.join("\n")}`);
    }
    await navegador.close();
    servidorDaPagina.close();
    servidorVivo?.kill();
    fs.rmSync(pasta, { recursive: true, force: true });
  }
  const resultado = { navegador: qualNavegador, medidas, falhas };
  if (saidaJson) fs.writeFileSync(saidaJson, JSON.stringify(resultado, null, 2));
  console.log(JSON.stringify(resultado, null, 2));
  process.exitCode = falhas.length ? 1 : 0;
})();
