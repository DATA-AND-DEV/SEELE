// O cruzado da onda 3 (plano «a voz e a tela pela nuvem», ADR 0075): **o app
// transmite, a página assiste, pela Cloudflare de verdade** (ou pelo SFU de
// teste, com `--sfu-de-teste`). Fora do CI: precisa da credencial do dono
// (menos com `--sfu-de-teste`), do módulo do OpenH264 ou do VideoToolbox (o
// codificador do sistema, só no macOS).
//
//     set -a; . ~/.seele-prova-nuvem.env; set +a   # só no comando
//     SEELE_PASTA_DA_CREDENCIAL=<disco de RAM> \
//     node apps/seele-app/bancada/app-para-a-pagina-pela-nuvem.cjs \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       target/wasm32-unknown-unknown/release/seele_web_cifra.wasm \
//       target/debug/examples/servidor_da_bancada \
//       target/debug/examples/nuvem_real \
//       <webkit|chromium> <openh264|sistema> [--sfu-de-teste] [--json <arquivo>]
//
// O servidor da bancada hospeda com a Cloudflare real (`--local
// --nuvem-da-cloudflare`), ou com o SFU de teste (`--local --nuvem-de-teste`,
// sem credencial). **Com o `sistema` no macOS** (o VideoToolbox), a chave sai
// `SPS, PPS, SEI, IDR` com o SPS sem VUI, que o desempacotador do navegador
// reescreve antes da transformação de quem assiste: o caso da N12. O **app** é o `nuvem_real transmitir`: uma pessoa
// pelo `seele_core::enlace::Enlace`, com o ator da nuvem do produto, que
// transmite um padrão que anda, codificado pelo codificador do produto (o
// OpenH264 com CABAC, que declara `profile_idc = 100` no SPS, ou o do
// sistema), pela câmera de fora. A faixa da nuvem é negociada como
// `42e01f`. **Beto**, na página do navegador pedido, entra na sala e assiste
// pela nuvem.
//
// O que se confere: a tela chega pela assinatura (`ScreenOpened`, chaves e
// quadros), e **o decodificador da página decodifica** — o `VideoDecoder`
// é embrulhado antes de a página carregar, e conta as configurações (o
// `codec` que o palco tirou do SPS), os quadros que saíram e os erros. Passa
// com 100 quadros decodificados ou mais, nenhum erro, e o palco desenhando.

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const readline = require("node:readline");

const raiz = path.resolve(__dirname, "..");
const { chromium, webkit } = require("./playwright.cjs");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");

const argumentos = process.argv.slice(2);
const opcao = (nome) => (argumentos.includes(nome) ? argumentos[argumentos.indexOf(nome) + 1] : null);
const posicionais = argumentos.filter((a, i) => !a.startsWith("--") && !(i > 0 && ["--json"].includes(argumentos[i - 1])));
const [caminhoDoWasm, caminhoDaCifra, caminhoDoServidor, caminhoDoApp, motor, codificador] = posicionais;
const SFU_DE_TESTE = argumentos.includes("--sfu-de-teste");
if (
  ![caminhoDoWasm, caminhoDaCifra, caminhoDoServidor, caminhoDoApp].every((caminho) => caminho && fs.existsSync(caminho)) ||
  !["chromium", "webkit"].includes(motor) ||
  !["openh264", "sistema"].includes(codificador) ||
  (!SFU_DE_TESTE && !process.env.SEELE_PASTA_DA_CREDENCIAL)
) {
  console.error(
    "uso: SEELE_PASTA_DA_CREDENCIAL=<pasta> node apps/seele-app/bancada/app-para-a-pagina-pela-nuvem.cjs <seele_web.wasm> <seele_web_cifra.wasm> <servidor_da_bancada> <nuvem_real> <webkit|chromium> <openh264|sistema> [--sfu-de-teste] [--json <arquivo>] (a pasta só sem --sfu-de-teste)",
  );
  process.exit(2);
}
const SAIDA_JSON = opcao("--json");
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
const dormir = (ms) => new Promise((resolver) => setTimeout(resolver, ms));
const falhas = [];
const medidas = { motor, codificador };
const confere = (o_que, condicao, detalhe) => {
  if (!condicao) falhas.push(`${o_que}: ${detalhe}`);
};

function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "app-para-a-pagina-"));
  fs.cpSync(path.join(raiz, "ui"), pasta, { recursive: true });
  fs.copyFileSync(caminhoDoWasm, path.join(pasta, "seele_web.wasm"));
  fs.copyFileSync(caminhoDaCifra, path.join(pasta, "seele_web_cifra.wasm"));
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
  return { servidor, pasta };
}

/** Sobe um processo e devolve a primeira linha JSON que satisfaz `pronto`. */
function subir(programa, args, pronto, rotulo) {
  const processo = spawn(programa, args, { stdio: ["pipe", "pipe", "inherit"] });
  const linhas = [];
  return new Promise((resolver, rejeitar) => {
    const leitor = readline.createInterface({ input: processo.stdout });
    leitor.on("line", (linha) => {
      let json = null;
      try {
        json = JSON.parse(linha);
      } catch {
        return;
      }
      linhas.push(json);
      if (pronto(json)) resolver({ processo, json, linhas });
    });
    processo.once("exit", (codigo) => rejeitar(new Error(`${rotulo} saiu com ${codigo}: ${JSON.stringify(linhas)}`)));
  });
}

async function esperar(aba, funcao, arg, prazoMs = 15_000) {
  const fim = Date.now() + prazoMs;
  let ultimo;
  for (;;) {
    ultimo = await aba.evaluate(funcao, arg);
    if (ultimo && ultimo.pronto) return ultimo;
    if (Date.now() > fim) return ultimo;
    await dormir(200);
  }
}

const invocar = (aba, comando, args) =>
  aba.evaluate(
    async ({ comando, args }) => {
      try {
        return { ok: await window.__TAURI__.core.invoke(comando, args) };
      } catch (erro) {
        return { erro: String(erro) };
      }
    },
    { comando, args },
  );

(async () => {
  const pagina = servirAPagina();
  await new Promise((resolve) => pagina.servidor.listen(0, "127.0.0.1", resolve));
  const endereco = `http://localhost:${pagina.servidor.address().port}/`;
  const daNuvem = SFU_DE_TESTE ? ["--nuvem-de-teste"] : ["--nuvem-da-cloudflare", process.env.SEELE_PASTA_DA_CREDENCIAL];
  const servidor = await subir(caminhoDoServidor, ["--local", ...daNuvem], () => true, "o servidor");
  medidas.nuvem = SFU_DE_TESTE ? "sfu-de-teste" : "cloudflare";
  confere(
    "0",
    SFU_DE_TESTE ? /^http:\/\/127\.0\.0\.1:/.test(servidor.json.nuvem?.api ?? "") : servidor.json.nuvem?.api === "cloudflare",
    `o servidor não subiu com a nuvem pedida: ${JSON.stringify(servidor.json.nuvem)}`,
  );
  const navegador = motor === "webkit" ? await webkit().launch() : await chromium().launch({ args: ["--autoplay-policy=no-user-gesture-required"] });
  let app = null;
  try {
    const contexto = await navegador.newContext({ permissions: motor === "chromium" ? ["microphone"] : [] });
    const aba = await contexto.newPage();
    await contexto.route(/^https?:\/\/(?!localhost[:/]|127\.0\.0\.1[:/])/, (rota) => rota.abort());
    const doConsole = [];
    aba.on("console", (m) => doConsole.push({ tipo: m.type(), texto: m.text() }));
    aba.on("pageerror", (e) => doConsole.push({ tipo: "pageerror", texto: e.message }));
    await aba.addInitScript(() => {
      window.eventosDaBancada = [];
      // Um tom no lugar do microfone, como a bancada da nuvem na página.
      AudioContext.prototype.createMediaStreamSource = function () {
        const oscilador = this.createOscillator();
        oscilador.frequency.value = 1130;
        const ganho = this.createGain();
        ganho.gain.value = 0.25;
        oscilador.connect(ganho);
        oscilador.start();
        return ganho;
      };
      // O decodificador do palco, contado.
      const contas = { configs: [], entradas: 0, saidas: 0, erros: [], dimensoes: null };
      window.contasDoDecodificador = contas;
      const Original = window.VideoDecoder;
      if (Original) {
        window.VideoDecoder = class extends Original {
          constructor(init) {
            super({
              output: (quadro) => {
                contas.saidas += 1;
                contas.dimensoes = `${quadro.displayWidth}x${quadro.displayHeight}`;
                init.output(quadro);
              },
              error: (erro) => {
                contas.erros.push(String(erro));
                init.error(erro);
              },
            });
          }
          configure(config) {
            contas.configs.push(config.codec);
            return super.configure(config);
          }
          decode(pedaco) {
            contas.entradas += 1;
            return super.decode(pedaco);
          }
        };
      }
    });
    await aba.goto(`${endereco}index.html`);
    await aba.evaluate(() =>
      window.__TAURI__.event.listen("seele://event", ({ payload }) =>
        window.eventosDaBancada.push(payload && typeof payload === "object" && "sessao" in payload && "evento" in payload ? payload.evento : payload),
      ),
    );
    const entrada = await aba.evaluate(async (link) => {
      const identidade = await identidadeDaPagina();
      const lido = await identidade.abrir(link);
      await identidade.entrar("beto");
      // O que a nuvem desta página ouviu, pelo nome (sem descrições nem chave).
      window.mensagensDaNuvem = [];
      const sessao = sessaoDaPonte.atual;
      const antes = sessao.aoDobrar;
      sessao.aoDobrar = (mensagem) => {
        const nome = typeof mensagem === "string" ? mensagem : Object.keys(mensagem ?? {})[0];
        if (/^(Nuvem|TelaPorMidia|ScreenShare|ScreenOpened|KeyFrame|FimDaTela)/.test(nome ?? "")) {
          const corpo = mensagem[nome];
          window.mensagensDaNuvem.push(nome === "NuvemAssinar" ? `${nome} ${JSON.stringify(corpo.faixas)}` : nome === "TelaPorMidia" || nome === "NuvemFechou" ? `${nome} ${JSON.stringify(corpo)}` : nome);
        }
        return antes(mensagem);
      };
      return lido;
    }, servidor.json.link);
    confere("a entrada", entrada?.estado === "pronto", JSON.stringify(entrada));
    const ligada = await esperar(aba, () => ({ pronto: Boolean(sessaoDaPonte.atual?.nuvem?.contas()?.ligada) }), undefined, 20_000);
    confere("a nuvem da página", ligada.pronto, "não ligou");
    const sala = (await invocar(aba, "snapshot", {})).ok?.voice_rooms?.[0]?.id;
    await invocar(aba, "set_voice_mode", { mode: "Open" });
    confere("a sala", (await invocar(aba, "enter_voice_room", { voiceRoom: sala, senha: null })).ok === null, "não entrou");

    // O app entra e transmite.
    app = await subir(
      caminhoDoApp,
      ["transmitir", servidor.json.endereco, servidor.json.impressao, "--codificador", codificador, "--segundos", "50", "--espera-ms", process.env.ESPERA_MS ?? "0"],
      (json) => json.pela_nuvem === true,
      "o app",
    );
    medidas.app_codificador = app.linhas.find((l) => l.codificador)?.codificador;
    const transmitindo = await esperar(aba, async () => {
      const r = await window.__TAURI__.core.invoke("snapshot");
      return { pronto: r.transmissoes.length === 1, transmissoes: r.transmissoes };
    }, undefined, 20_000);
    confere("a transmissão", transmitindo.pronto, `beto não viu a transmissão do app: ${JSON.stringify(transmitindo.transmissoes)}`);
    const tela = transmitindo.transmissoes?.[0]?.tela ?? transmitindo.transmissoes?.[0]?.screen;
    await dormir(2000);
    const antes = await aba.evaluate(() => window.eventosDaBancada.length);
    confere("assistir", (await invocar(aba, "assistir", { tela, quero: true })).ok === null, "o assistir não respondeu null");
    await dormir(15_000);
    // Três pedidos de chave, pelo controle.
    const ateAChave = [];
    for (let i = 0; i < 3; i++) {
      const marca = await aba.evaluate(() => window.eventosDaBancada.length);
      const t0 = Date.now();
      await invocar(aba, "pedir_quadro_chave", { tela });
      const chegou = await esperar(aba, (marca) => ({ pronto: window.eventosDaBancada.slice(marca).some((e) => e && e.ScreenFrame && e.ScreenFrame.key) }), marca, 3000);
      ateAChave.push(chegou.pronto ? Date.now() - t0 : null);
      await dormir(1000);
    }
    medidas.ate_a_chave_ms = ateAChave;
    const visto = await aba.evaluate(async (antes) => {
      const eventos = window.eventosDaBancada.slice(antes);
      // O `ScreenOpened` pode sair antes da marca (a abertura vem logo depois da assinatura).
      const abriu = window.eventosDaBancada.find((e) => e && e.ScreenOpened);
      const quadros = eventos.filter((e) => e && e.ScreenFrame);
      const nuvem = sessaoDaPonte.atual.nuvem.contas();
      const diagnostico = await sessaoDaPonte.atual.nuvem.diagnostico();
      return {
        abriu: abriu?.ScreenOpened ?? null,
        mensagens: window.mensagensDaNuvem.slice(0, 30),
        tiposDeEvento: [...new Set(eventos.map((e) => (e && typeof e === "object" ? Object.keys(e)[0] : String(e))))],
        // A ordem dos eventos da tela (sem os quadros, contados entre eles):
        // o que se lê quando o palco para.
        ordemDaTela: (() => {
          const ordem = [];
          let quadrosAntes = 0;
          for (const e of window.eventosDaBancada) {
            const nome = e && typeof e === "object" ? Object.keys(e)[0] : String(e);
            if (nome === "ScreenFrame") quadrosAntes += 1;
            else if (/^Screen/.test(nome)) {
              ordem.push({ quadrosAntes, [nome]: e[nome] });
              quadrosAntes = 0;
            }
          }
          ordem.push({ quadrosAntes });
          return ordem.slice(0, 20);
        })(),
        quadros: quadros.length,
        chaves: quadros.filter((e) => e.ScreenFrame.key).length,
        decodificador: window.contasDoDecodificador,
        vendoTela: document.body.dataset.vendoTela ?? null,
        falhaDoPalco: document.getElementById("palco-falha")?.hidden === false ? document.getElementById("palco-falha").textContent : null,
        nuvem: { ligada: nuvem.ligada, assinadas: nuvem.assinadas, quedas: nuvem.quedas, falhas: nuvem.falhas.slice(-3), worker: nuvem.worker },
        video: (diagnostico?.faixas ?? []).filter((f) => f.kind === "video"),
      };
    }, antes);
    Object.assign(medidas, visto);
    medidas.avisos_do_console = doConsole.filter((m) => m.tipo === "warning" || m.tipo === "error" || m.tipo === "pageerror").map((m) => m.texto).slice(0, 15);
    confere("a tela pela nuvem", visto.abriu && visto.quadros >= 100 && visto.chaves >= 1, `a tela não chegou: ${JSON.stringify({ abriu: visto.abriu, quadros: visto.quadros, chaves: visto.chaves })}`);
    confere("pela nuvem", visto.nuvem.ligada && visto.nuvem.assinadas >= 1 && visto.nuvem.quedas === 0, `não foi pela nuvem: ${JSON.stringify(visto.nuvem)}`);
    confere("o decodificador", visto.decodificador.saidas >= 100 && visto.decodificador.erros.length === 0, `a página não decodificou: ${JSON.stringify(visto.decodificador)}`);
    confere("o palco", visto.vendoTela === "sim" && !visto.falhaDoPalco, `o palco não desenhou: ${visto.vendoTela} ${visto.falhaDoPalco}`);
    await contexto.close();
  } catch (erro) {
    falhas.push(`a bancada estourou: ${erro.stack ?? erro}`);
  } finally {
    if (app) {
      app.processo.kill();
      medidas.app = app.linhas;
    }
    await navegador.close().catch(() => {});
    servidor.processo.kill();
    pagina.servidor.close();
    fs.rmSync(pagina.pasta, { recursive: true, force: true });
  }
  if (SAIDA_JSON) fs.writeFileSync(SAIDA_JSON, JSON.stringify({ medidas, falhas }, null, 2));
  if (falhas.length) {
    console.error(`app-para-a-pagina-pela-nuvem (${motor}, ${codificador}): ${falhas.length} falha(s)\n${falhas.join("\n")}`);
    process.exit(1);
  }
  console.log(`app-para-a-pagina-pela-nuvem (${motor}, ${codificador}): ${medidas.decodificador.saidas} quadros decodificados, codec ${JSON.stringify(medidas.decodificador.configs)}`);
  process.exit(0);
})();
