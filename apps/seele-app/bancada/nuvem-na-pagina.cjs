// A voz e a tela pela nuvem, na página (N7 do plano «a voz e a tela pela
// nuvem»; ADR 0075).
//
//     node apps/seele-app/bancada/nuvem-na-pagina.cjs \
//       target/wasm32-unknown-unknown/release/seele_web.wasm \
//       target/wasm32-unknown-unknown/release/seele_web_cifra.wasm \
//       target/debug/examples/servidor_da_bancada \
//       <chromium|webkit> [--json <arquivo>]
//
// A página inteira (`ui/`) contra o servidor de verdade, hospedado com a
// nuvem apontada para o SFU de teste (`servidor_da_bancada --nuvem-de-teste`,
// o `SfuDeTeste` do `seele-enlace`, fiel à API da Cloudflare). **Nada chama a
// Cloudflare de verdade**, e nenhuma credencial entra aqui: a do SFU de teste
// nasce e morre no processo do servidor.
//
// Duas pessoas: **Ana**, sempre num Chromium (é ela quem transmite: o WebKit
// não tem a captura da tela que a página codifica), e **Beto**, no navegador
// pedido. As duas falam, cada uma com o seu tom no lugar do microfone (o
// portão, o codificador e a cifra são os do produto).
//
// 1. **A nuvem liga**: as duas páginas dizem que podem (`NuvemPossivel`), e
//    a conexão com o SFU abre (`NuvemAberta`).
// 2. **Ouvir e falar**: na sala de voz, a voz de cada uma sai pela nuvem
//    (`enviadosPelaNuvem`) e chega à outra decifrada e decodificada
//    (`chegadosDaNuvem`), sem ficar presa no buffer de jitter. **As duas
//    ordens que colidiam são forçadas** (N10, e a vez da N11): a publicação
//    da voz do Beto e a assinatura da voz da Ana cruzam no tempo, e nada
//    colide — o Beto pede a vez (`NuvemQueroPublicar`) e só oferece com ela
//    (`NuvemSuaVez`). Com `--colisao antes` (o padrão), o pedido de vez sai
//    com o `NuvemAssinar` já chegado e ainda sem resposta (a vez espera a
//    resposta); com `--colisao depois`, o Beto entra primeiro, recebe a vez e
//    segura a oferta enquanto a Ana entra e publica (a assinatura da voz
//    dela espera a publicação dele).
// 3. **Transmitir e assistir**: Ana compartilha a tela; ela sai pela nuvem
//    (o espelho dela vem dos quadros em claro do worker), Beto pede para
//    assistir e a tela chega pela assinatura (`ScreenOpened` com as medidas
//    da abertura, quadros-chave e quadros).
//    Até aqui nenhuma das duas viu a nuvem cair (nem a pausa de ~1 s da voz
//    do WebKit na renegociação).
// 4. **A nuvem cai** (`derrubar-nuvem`): as duas páginas voltam ao caminho de
//    hoje, a voz volta pelo datagrama e a tela, pelo fluxo até quem hospeda.
// 5. **Sem a transformação** (uma terceira página, no mesmo navegador, sem
//    `RTCRtpScriptTransform`): ela não diz que pode, entra e fala pelo
//    caminho de hoje, sem erro no console.
//
// **A pausa do WebKit** (ADR 0075, medida na N10): ao aplicar a renegociação
// que assina uma tela, o WebKit cala a própria voz por ~1 s, e 1 em 20
// rodadas passou dos 1500 ms do limiar de uma voz só. No WebKit, a queda que
// a Ana (que assina sozinha a voz do Beto) vê nos casos 3 e 4 é **aviso**, com
// a medida e a conferência do recuo (a voz do Beto segue chegando pela
// ponte); os casos seguintes, que dependem da nuvem, não rodam naquela rodada.
// Qualquer outra queda é falha.
//
// **`--nuvem-da-cloudflare`** (a medida da onda 3, fora do CI): o servidor
// hospeda com a **Cloudflare de verdade** (`servidor_da_bancada
// --nuvem-da-cloudflare`), com a credencial que o comando de quem roda põe no
// ambiente (`SEELE_CF_SFU_APP_ID`, `SEELE_CF_SFU_SEGREDO`) e o arquivo dela
// num disco de RAM (`SEELE_PASTA_DA_CREDENCIAL`). O caso 5 não roda (não se
// derruba a Cloudflare); os outros são os mesmos.
//
// `--colisao nenhuma` não força ordem nenhuma no caso 2 (fica a que a rede
// der).
//
// Sai com 1 se algum caso falhar, dizendo qual.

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
const posicionais = argumentos.filter((a, i) => !a.startsWith("--") && !(i > 0 && ["--json", "--colisao"].includes(argumentos[i - 1])));
const [caminhoDoWasm, caminhoDaCifra, caminhoDoServidor, motor] = posicionais;
if (![caminhoDoWasm, caminhoDaCifra, caminhoDoServidor].every((caminho) => caminho && fs.existsSync(caminho)) || !["chromium", "webkit"].includes(motor)) {
  console.error(
    "uso: node apps/seele-app/bancada/nuvem-na-pagina.cjs <seele_web.wasm> <seele_web_cifra.wasm> <servidor_da_bancada> <chromium|webkit> [--json <arquivo>]\n" +
      "  (cargo xtask web; cargo build -p seele-server --example servidor_da_bancada)",
  );
  process.exit(2);
}
const SAIDA_JSON = opcao("--json");
const COLISAO = opcao("--colisao") ?? "antes";
const NA_CLOUDFLARE = argumentos.includes("--nuvem-da-cloudflare");
if (NA_CLOUDFLARE && !process.env.SEELE_PASTA_DA_CREDENCIAL) {
  console.error("--nuvem-da-cloudflare: falta SEELE_PASTA_DA_CREDENCIAL (a pasta do arquivo da credencial)");
  process.exit(2);
}
if (!["antes", "depois", "nenhuma"].includes(COLISAO)) {
  console.error("--colisao: antes, depois ou nenhuma");
  process.exit(2);
}

let terminou = false;
process.on("beforeExit", () => {
  if (!terminou) {
    console.error("nuvem-na-pagina: não chegou ao fim — uma promessa ficou pendurada");
    process.exitCode = 1;
  }
});

const falhas = [];
const avisos = [];
const medidas = { motor, avisos };

/** A queda tolerada da pausa do WebKit: os casos seguintes não rodam. */
class QuedaNaPausaDoWebKit extends Error {}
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
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "nuvem-na-pagina-"));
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

/** O servidor com a nuvem de teste, e a primeira linha que ele diz. */
function subirOServidor() {
  const nuvem = NA_CLOUDFLARE ? ["--nuvem-da-cloudflare", process.env.SEELE_PASTA_DA_CREDENCIAL] : ["--nuvem-de-teste"];
  const processo = spawn(caminhoDoServidor, nuvem, { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((resolver, rejeitar) => {
    const linhas = readline.createInterface({ input: processo.stdout });
    linhas.once("line", (linha) => resolver({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => rejeitar(new Error(`o servidor da bancada saiu com ${codigo} antes de dizer o link`)));
  });
}

const dormir = (ms) => new Promise((resolver) => setTimeout(resolver, ms));

/** O console de cada aba, para dizer onde uma aba travou. */
const consoles = new WeakMap();

/**
 * **Uma aba que não responde vira falha, e não uma bancada pendurada**: o
 * `evaluate` de uma página travada nunca volta. O erro diz o quê, e o fim do
 * console da aba.
 */
async function naAba(aba, o_que, funcao, arg, prazoMs = 30_000) {
  let relogio;
  const travou = new Promise((_, rejeitar) => {
    relogio = setTimeout(() => {
      const fim = (consoles.get(aba) ?? []).slice(-8).map((m) => `${m.tipo}: ${m.texto}`);
      rejeitar(new Error(`a aba travou em ${o_que} (${prazoMs} ms sem responder); o fim do console: ${JSON.stringify(fim)}`));
    }, prazoMs);
  });
  try {
    return await Promise.race([aba.evaluate(funcao, arg), travou]);
  } finally {
    clearTimeout(relogio);
  }
}

async function esperar(aba, funcao, arg, prazoMs = 15_000) {
  const fim = Date.now() + prazoMs;
  let ultimo;
  for (;;) {
    ultimo = await naAba(aba, "uma espera", funcao, arg);
    if (ultimo && ultimo.pronto) return ultimo;
    if (Date.now() > fim) return ultimo;
    await dormir(150);
  }
}

const invocar = (aba, comando, args) =>
  naAba(
    aba,
    `o ${comando}`,
    async ({ comando, args }) => {
      try {
        return { ok: await window.__TAURI__.core.invoke(comando, args) };
      } catch (erro) {
        return { erro };
      }
    },
    { comando, args },
  );

/**
 * Uma página da casca, com um tom no lugar do microfone. `semTransformacao`
 * apaga a `RTCRtpScriptTransform` antes de a página carregar: um navegador
 * que não a tem.
 */
async function abrirUmaPagina(navegador, endereco, { tom, semTransformacao = false }) {
  const contexto = await navegador.newContext({ permissions: ["microphone"] });
  const aba = await contexto.newPage();
  await contexto.route(/^https?:\/\/(?!localhost[:/]|127\.0\.0\.1[:/])/, (rota) => rota.abort());
  const doConsole = [];
  consoles.set(aba, doConsole);
  aba.on("console", (mensagem) => doConsole.push({ tipo: mensagem.type(), texto: mensagem.text() }));
  aba.on("pageerror", (erro) => doConsole.push({ tipo: "pageerror", texto: erro.message }));
  await aba.addInitScript(
    ({ tom, semTransformacao }) => {
      window.eventosDaBancada = [];
      if (semTransformacao) delete window.RTCRtpScriptTransform;
      AudioContext.prototype.createMediaStreamSource = function () {
        const oscilador = this.createOscillator();
        oscilador.frequency.value = tom;
        const ganho = this.createGain();
        ganho.gain.value = 0.25;
        oscilador.connect(ganho);
        oscilador.start();
        return ganho;
      };
    },
    { tom, semTransformacao },
  );
  await aba.goto(`${endereco}index.html`);
  await aba.evaluate(() =>
    window.__TAURI__.event.listen("seele://event", ({ payload }) =>
      window.eventosDaBancada.push(payload && typeof payload === "object" && "sessao" in payload && "evento" in payload ? payload.evento : payload),
    ),
  );
  return { contexto, aba, doConsole };
}


async function entrar(pagina, link, apelido) {
  const entrada = await pagina.aba.evaluate(
    async ({ link, apelido }) => {
      const identidade = await identidadeDaPagina();
      const lido = await identidade.abrir(link);
      const entrada = await identidade.entrar(apelido);
      // O que a nuvem desta página ouviu, pelo nome (sem as descrições nem a
      // chave): o que se lê quando um caso falha.
      window.mensagensDaNuvem = [];
      const sessao = sessaoDaPonte.atual;
      const antes = sessao.aoDobrar;
      sessao.aoDobrar = (mensagem) => {
        const nome = typeof mensagem === "string" ? mensagem : Object.keys(mensagem ?? {})[0];
        if (/^(Nuvem|ChaveDoGrupo|TelaPorMidia|ScreenShare|KeyFrame)/.test(nome ?? "")) {
          const corpo = mensagem[nome];
          window.mensagensDaNuvem.push(
            nome === "NuvemAssinar" ? `${nome} ${JSON.stringify(corpo.faixas)}` : nome === "TelaPorMidia" || nome === "NuvemFechou" || nome === "NuvemDesligada" ? `${nome} ${JSON.stringify(corpo)}` : nome,
          );
        }
        return antes(mensagem);
      };
      return { lido, entrada };
    },
    { link, apelido },
  );
  confere("a entrada", entrada.lido?.estado === "pronto", `${apelido}: ${JSON.stringify(entrada.lido)}`);
}

async function entrarNaVoz(pagina, nome, sala) {
  await invocar(pagina.aba, "set_voice_mode", { mode: "Open" });
  const entrou = await invocar(pagina.aba, "enter_voice_room", { voiceRoom: sala, senha: null });
  confere("a sala de voz", entrou.ok === null, `${nome}: ${JSON.stringify(entrou)}`);
  const aberto = await esperar(pagina.aba, async () => {
    const r = await window.__TAURI__.core.invoke("snapshot");
    return { pronto: r.abertura_do_audio === "aberto", abertura: r.abertura_do_audio };
  });
  confere("a sala de voz", aberto.pronto, `o áudio de ${nome} não abriu: ${aberto.abertura}`);
}

/**
 * **Força a primeira ordem que colidia** (`--colisao antes`) na próxima
 * publicação desta página: o pedido de vez (`nuvem_quero_publicar`) sai com
 * o `NuvemAssinar` já chegado e ainda não lido (o servidor espera a
 * `NuvemResposta`), e o `NuvemAssinar` só é lido 300 ms depois. Era a janela
 * em que a oferta da página cruzava com a do servidor; com a vez, ela espera
 * a resposta.
 *
 * Em `window.colisaoForcada`, se o pedido saiu com o `NuvemAssinar` sem
 * resposta; em `window.rastroDaColisao`, a ordem.
 */
const forcarAOrdemAntes = (aba) =>
  aba.evaluate(() => {
    window.colisaoForcada = null;
    const t0 = performance.now();
    window.rastroDaColisao = [];
    const anotar = (o_que) => window.rastroDaColisao.push(`${Math.round(performance.now() - t0)} ${o_que}`);
    const sessao = sessaoDaPonte.atual;
    let assinar = null;
    let pedido = false;
    let pedidoGuardado = false;
    let lido = false;
    const atender = sessao.atender.bind(sessao);
    const lerOAssinar = () => {
      const mensagem = assinar;
      setTimeout(() => {
        anotar("o NuvemAssinar é lido");
        lido = true;
        aoDobrar(mensagem);
      }, 300);
    };
    const pedirAVez = (args) => {
      pedido = true;
      window.colisaoForcada = assinar !== null && !lido;
      anotar("nuvem_quero_publicar sai");
      atender("nuvem_quero_publicar", args);
      if (assinar) lerOAssinar();
    };
    sessao.atender = (comando, args) => {
      if (comando === "nuvem_quero_publicar" && !pedido) {
        if (!assinar) {
          // Segura o pedido até o `NuvemAssinar` chegar.
          anotar("nuvem_quero_publicar segura");
          pedidoGuardado = args;
          return { resposta: null };
        }
        pedirAVez(args);
        return { resposta: null };
      }
      if (comando.startsWith("nuvem_")) anotar(comando);
      return atender(comando, args);
    };
    const aoDobrar = sessao.aoDobrar;
    sessao.aoDobrar = (mensagem) => {
      const nome = typeof mensagem === "string" ? mensagem : Object.keys(mensagem ?? {})[0] ?? "";
      if (/^Nuvem/.test(nome)) anotar(nome);
      if (nome === "NuvemAssinar" && assinar === null) {
        assinar = mensagem;
        if (pedidoGuardado) pedirAVez(pedidoGuardado);
        else if (!pedido) {
          // O pedido ainda não veio: o `NuvemAssinar` espera por ele.
          setTimeout(() => {
            if (!pedido) {
              anotar("o pedido não veio em 8 s");
              lido = true;
              aoDobrar(mensagem);
            }
          }, 8000);
        }
        return;
      }
      return aoDobrar(mensagem);
    };
  });

/**
 * **Força a segunda ordem que colidia** (`--colisao depois`): a página
 * segura a oferta da próxima publicação (com a vez já na mão) até
 * `window.liberarAOferta`, ou 4,5 s (o prazo da vez no servidor é 5 s). Quem
 * roda a bancada faz a outra pessoa entrar e publicar nesse meio tempo: a
 * assinatura da voz dela fica devida a esta página, e o servidor a segura
 * até a `NuvemPublicada`.
 */
const forcarAOrdemDepois = (aba) =>
  aba.evaluate(() => {
    window.colisaoForcada = null;
    window.segurandoAOferta = false;
    window.liberarAOferta = false;
    const t0 = performance.now();
    window.rastroDaColisao = [];
    const anotar = (o_que) => window.rastroDaColisao.push(`${Math.round(performance.now() - t0)} ${o_que}`);
    const sessao = sessaoDaPonte.atual;
    const atender = sessao.atender.bind(sessao);
    sessao.atender = (comando, args) => {
      if (comando.startsWith("nuvem_")) anotar(comando);
      return atender(comando, args);
    };
    const aoDobrar = sessao.aoDobrar;
    sessao.aoDobrar = (mensagem) => {
      const nome = typeof mensagem === "string" ? mensagem : Object.keys(mensagem ?? {})[0] ?? "";
      if (/^Nuvem/.test(nome)) anotar(nome);
      return aoDobrar(mensagem);
    };
    const original = RTCPeerConnection.prototype.setLocalDescription;
    RTCPeerConnection.prototype.setLocalDescription = async function (descricao) {
      if (descricao?.type === "offer") {
        RTCPeerConnection.prototype.setLocalDescription = original;
        anotar("a oferta segura");
        window.segurandoAOferta = true;
        const fim = Date.now() + 4500;
        while (!window.liberarAOferta && Date.now() < fim) await new Promise((pronto) => setTimeout(pronto, 10));
        window.colisaoForcada = window.liberarAOferta;
        anotar(window.liberarAOferta ? "a oferta segue" : "a oferta segue sozinha (4,5 s)");
      }
      return original.call(this, descricao);
    };
  });

/** Onde `o_que` aparece no rastro (pelo fim do texto), ou -1. */
const noRastro = (rastro, o_que) => (rastro ?? []).findIndex((linha) => linha.endsWith(` ${o_que}`) || linha.split(" ").slice(1).join(" ").startsWith(o_que));

/** A nuvem da sessão e a voz, de uma vez. */
const lerANuvem = (aba) =>
  aba.evaluate(async () => {
    const nuvem = sessaoDaPonte.atual?.nuvem?.contas() ?? null;
    const voz = vozDaPonte.atual ? (await vozDaPonte.atual.contas()).pagina : null;
    return {
      nuvem: nuvem && { ...nuvem, falhas: nuvem.falhas.slice(-5) },
      voz: voz && { chegados: voz.chegados, decodificados: voz.decodificados, enviadosPelaNuvem: voz.enviadosPelaNuvem, chegadosDaNuvem: voz.chegadosDaNuvem, tortos: voz.tortos },
    };
  });

/** O que o console disse de errado, menos a rede de fora que a bancada recusa. */
const errosDoConsole = (pagina) =>
  pagina.doConsole.filter((m) => (m.tipo === "error" || m.tipo === "pageerror") && !/Failed to load resource|net::ERR_FAILED|ERR_BLOCKED/i.test(m.texto));

(async () => {
  const servidorDaPagina = servirAPagina();
  await new Promise((resolve) => servidorDaPagina.servidor.listen(0, "127.0.0.1", resolve));
  const endereco = `http://localhost:${servidorDaPagina.servidor.address().port}/`;
  const servidor = await subirOServidor();
  confere("0", servidor.nuvem && typeof servidor.nuvem.api === "string", `o servidor não subiu com a nuvem de teste: ${JSON.stringify(servidor.nuvem)}`);
  const argsDoChromium = ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"];
  const doChromium = await chromium().launch({ args: argsDoChromium });
  let doMotor = doChromium;
  if (motor === "webkit") {
    doMotor = await webkit().launch();
  }
  const paginas = [];
  let ana;
  let beto;
  /**
   * **A queda da pausa do WebKit** (ver o topo): no WebKit, se a Ana viu a
   * nuvem cair no `caso`, a queda vira aviso — com a medida e o recuo
   * conferido — e o que segue não roda. Volta sem nada se não houve queda da
   * Ana, ou fora do WebKit; o recuo que não funcionou é falha.
   */
  async function aPausaDoWebKit(caso) {
    if (motor !== "webkit") return;
    const contas = await naAba(ana.aba, "a queda da ana", () => sessaoDaPonte.atual.nuvem.contas());
    if (contas.quedas === 0) return;
    const doBeto = await naAba(beto.aba, "o diagnóstico do beto", () => sessaoDaPonte.atual.nuvem.diagnostico());
    const vozDoBeto = (doBeto?.faixas ?? []).find((f) => f.tipo === "outbound-rtp" && f.kind === "audio");
    const antes = await naAba(ana.aba, "a voz da ana", () => vozDaPonte.atual.contas().then((c) => c.pagina.chegados));
    const recuo = await esperar(ana.aba, async (antes) => {
      const chegados = (await vozDaPonte.atual.contas()).pagina.chegados;
      return { pronto: chegados - antes >= 50, pelaPonte: chegados - antes };
    }, antes, 10_000);
    const medida = {
      caso,
      maior_silencio_antes_da_queda_ms: contas.worker?.entrada?.maiorSilencioMs ?? null,
      limiar_ms: 1500,
      decifrados_da_voz_do_beto: contas.worker?.entrada?.decifrados ?? null,
      pacotes_de_voz_que_o_beto_mandou: vozDoBeto?.pacotes ?? null,
      recuo_pela_ponte: recuo.pelaPonte,
    };
    medidas.queda_na_pausa_do_webkit = medida;
    confere(caso, recuo.pronto, `a nuvem da ana caiu na pausa do WebKit e a voz do beto não voltou pela ponte: ${JSON.stringify(medida)}`);
    avisos.push(`${caso}: a nuvem da ana caiu na pausa do WebKit (a voz do beto passou do limiar de uma voz só), e voltou pela ponte; os casos seguintes não rodaram nesta rodada: ${JSON.stringify(medida)}`);
    throw new QuedaNaPausaDoWebKit();
  }
  try {
    // ------------------------------------------------------- 1. a nuvem liga
    ana = await abrirUmaPagina(doChromium, endereco, { tom: 470 });
    beto = await abrirUmaPagina(doMotor, endereco, { tom: 1130 });
    paginas.push(ana, beto);
    await entrar(ana, servidor.link, "ana");
    await entrar(beto, servidor.link, "beto");
    for (const [nome, pagina] of [["ana", ana], ["beto", beto]]) {
      const ligada = await esperar(pagina.aba, () => {
        const contas = sessaoDaPonte.atual?.nuvem?.contas();
        return { pronto: Boolean(contas?.ligada), contas };
      }, undefined, 20_000);
      confere("1", ligada.pronto, `a nuvem de ${nome} não ligou: ${JSON.stringify(ligada.contas)}`);
    }

    // ------------------------------------------------ 2. ouvir e falar
    const sala = (await invocar(ana.aba, "snapshot", {})).ok?.voice_rooms?.[0]?.id;
    if (COLISAO === "depois") {
      // O Beto entra primeiro, recebe a vez e segura a oferta; a Ana entra e
      // publica nesse meio tempo, e a assinatura da voz dela fica devida a
      // ele. A oferta segue um segundo depois da publicação da Ana.
      await forcarAOrdemDepois(beto.aba);
      await entrarNaVoz(beto, "beto", sala);
      const segurou = await esperar(beto.aba, () => ({ pronto: window.segurandoAOferta === true }), undefined, 10_000);
      confere("2", segurou.pronto, "a oferta da voz do beto não chegou a ser segura (a vez não veio?)");
      await entrarNaVoz(ana, "ana", sala);
      const publicou = await esperar(ana.aba, () => {
        const contas = sessaoDaPonte.atual.nuvem.contas();
        return { pronto: contas.publicadas >= 1, contas };
      }, undefined, 3_000);
      // A sonda da voz da Ana (duas chamadas à API) antes de a assinatura
      // ficar devida ao Beto.
      await dormir(1000);
      await beto.aba.evaluate(() => (window.liberarAOferta = true));
      medidas.ana_publicou_com_a_vez_no_beto = publicou.pronto;
    } else {
      await entrarNaVoz(ana, "ana", sala);
      if (COLISAO === "antes") await forcarAOrdemAntes(beto.aba);
      await entrarNaVoz(beto, "beto", sala);
    }
    for (const [nome, pagina, outra] of [["ana", ana, "beto"], ["beto", beto, "ana"]]) {
      const ouviu = await esperar(pagina.aba, async () => {
        const voz = (await vozDaPonte.atual.contas()).pagina;
        const publicadas = sessaoDaPonte.atual.nuvem.contas().publicadas;
        return { pronto: voz.chegadosDaNuvem >= 100 && voz.enviadosPelaNuvem >= 100 && publicadas >= 1, voz, publicadas };
      }, undefined, 25_000);
      medidas[`voz_${nome}`] = ouviu.voz;
      confere("2", ouviu.pronto, `${nome} não falou e ouviu ${outra} pela nuvem: ${JSON.stringify(ouviu)}`);
    }
    const colisao = await beto.aba.evaluate(() => ({ forcada: window.colisaoForcada, contas: sessaoDaPonte.atual.nuvem.contas() }));
    medidas.colisao = { quando: COLISAO, forcada: colisao.forcada, colisoes: colisao.contas.colisoes, publicadas: colisao.contas.publicadas, rastro: await beto.aba.evaluate(() => window.rastroDaColisao) };
    medidas.mensagens_beto_no_caso_2 = await beto.aba.evaluate(() => window.mensagensDaNuvem.slice(0, 20));
    // Com a vez (N11), nenhuma ordem colide: o Beto nunca desfaz uma oferta.
    confere("2", colisao.contas.colisoes === 0 && colisao.contas.publicadas === 1, `o beto colidiu (${COLISAO}): ${JSON.stringify(colisao.contas)}`);
    confere("2", colisao.contas.vezes >= 1, `o beto publicou sem pedir a vez: ${JSON.stringify(colisao.contas)}`);
    if (COLISAO !== "nenhuma") {
      const rastro = medidas.colisao.rastro;
      confere("2", colisao.forcada === true, `a ordem (${COLISAO}) não foi forçada: ${JSON.stringify(rastro)}`);
      const [assinar, vez, publicada] = ["NuvemAssinar", "NuvemSuaVez", "NuvemPublicada"].map((o_que) => noRastro(rastro, o_que));
      if (COLISAO === "antes") {
        const resposta = noRastro(rastro, "nuvem_resposta");
        confere("2", assinar >= 0 && resposta > assinar && vez > resposta, `a vez não esperou a resposta da assinatura: ${JSON.stringify(rastro)}`);
      } else {
        confere("2", medidas.ana_publicou_com_a_vez_no_beto === true, `a ana não publicou enquanto o beto segurava a oferta: ${JSON.stringify(rastro)}`);
        confere("2", vez >= 0 && publicada > vez && assinar > publicada, `a assinatura não esperou a publicação do beto: ${JSON.stringify(rastro)}`);
      }
    }

    // ---------------------------------------- 3. transmitir e assistir
    const antesNoBeto = await beto.aba.evaluate(() => window.eventosDaBancada.length);
    const antesNaAna = await ana.aba.evaluate(() => window.eventosDaBancada.length);
    const limites = { banda_bps: null, altura_maxima: 720, quadros_maximos: 15, prioridade: "nitidez", com_som: false };
    const compartilhou = await invocar(ana.aba, "compartilhar_tela", { fonte: 1, limites });
    confere("3", compartilhou.ok === null, `o compartilhar_tela da ana: ${JSON.stringify(compartilhou)}`);
    const transmitindo = await esperar(beto.aba, async () => {
      const r = await window.__TAURI__.core.invoke("snapshot");
      return { pronto: r.transmissoes.length === 1, transmissoes: r.transmissoes };
    }, undefined, 15_000);
    confere("3", transmitindo.pronto, `beto não viu a transmissão: ${JSON.stringify(transmitindo.transmissoes)}`);
    const tela = transmitindo.transmissoes?.[0]?.tela ?? transmitindo.transmissoes?.[0]?.screen;
    // O `ScreenShareStarted` chega a quem assiste antes de o `NuvemPublicada`
    // da tela voltar à ana: espera-se a publicação, sem ler uma vez só.
    const pelaNuvem = await esperar(ana.aba, () => {
      const publicadas = sessaoDaPonte.atual.nuvem.contas().publicadas;
      return { pronto: publicadas >= 2, publicadas };
    }, undefined, 10_000);
    confere("3", pelaNuvem.pronto, `a tela da ana não foi publicada na nuvem: ${pelaNuvem.publicadas} faixas`);
    confere("3", (await invocar(beto.aba, "assistir", { tela, quero: true })).ok === null, "o assistir do beto não respondeu null");
    const assistindo = await esperar(beto.aba, async (antes) => {
      const eventos = window.eventosDaBancada.slice(antes);
      const abriu = eventos.find((evento) => evento && evento.ScreenOpened);
      const chaves = eventos.filter((evento) => evento && evento.ScreenFrame && evento.ScreenFrame.key).length;
      const quadros = eventos.filter((evento) => evento && evento.ScreenFrame).length;
      const assinadas = sessaoDaPonte.atual.nuvem.contas().assinadas;
      return { pronto: Boolean(abriu) && chaves >= 1 && quadros >= 10 && assinadas >= 2, abriu: abriu?.ScreenOpened, chaves, quadros, assinadas };
    }, antesNoBeto, 25_000);
    medidas.tela_pela_nuvem = assistindo;
    medidas.nuvem_beto = await lerANuvem(beto.aba);
    medidas.diagnostico_beto = await beto.aba.evaluate(() => sessaoDaPonte.atual.nuvem.diagnostico());
    medidas.diagnostico_ana = await ana.aba.evaluate(() => sessaoDaPonte.atual.nuvem.diagnostico());
    medidas.mensagens_beto = await beto.aba.evaluate(() => window.mensagensDaNuvem.slice(0, 40));
    medidas.mensagens_ana = await ana.aba.evaluate(() => window.mensagensDaNuvem.slice(0, 40));
    confere("3", assistindo.pronto, `a tela não chegou ao beto pela nuvem: ${JSON.stringify(assistindo)}`);
    confere("3", assistindo.abriu?.width > 0 && assistindo.abriu?.height > 0, `a abertura não trouxe as medidas: ${JSON.stringify(assistindo.abriu)}`);
    const espelho = await esperar(ana.aba, (antes) => {
      const eventos = window.eventosDaBancada.slice(antes);
      return { pronto: eventos.some((e) => e && e.ScreenOpened) && eventos.filter((e) => e && e.ScreenFrame).length >= 5 };
    }, antesNaAna);
    confere("3", espelho.pronto, "ana não viu a própria tela (o espelho pela nuvem)");
    // O palco de quem assiste desenhou (a imagem decodificou de verdade).
    const desenhou = await esperar(beto.aba, async () => {
      const r = await window.__TAURI__.core.invoke("snapshot");
      const ligada = (r.transmissoes ?? []).find((t) => (t.tela ?? t.screen) !== undefined);
      return { pronto: Boolean(ligada), ligada };
    });
    confere("3", desenhou.pronto, `o retrato do beto não tem a tela: ${JSON.stringify(desenhou)}`);
    // **O pedido de quadro-chave vira chave** (achado da N9): quem assiste
    // pede pelo controle (`KeyFrameRequested` a quem transmite), e a página da
    // ana, num Chromium sem `generateKeyFrame` na transformação, reinicia o
    // codificador. Cinco pedidos; cada um tem de virar chave em até 1 s.
    const ateAChave = [];
    for (let i = 0; i < 5; i++) {
      await dormir(1500);
      const marca = await beto.aba.evaluate(() => window.eventosDaBancada.length);
      const t0 = Date.now();
      await invocar(beto.aba, "pedir_quadro_chave", { tela });
      const chegou = await esperar(beto.aba, (arg) => ({
        pronto: window.eventosDaBancada.slice(arg.marca).some((e) => e && e.ScreenFrame && e.ScreenFrame.screen === arg.tela && e.ScreenFrame.key),
      }), { marca, tela }, 1000);
      ateAChave.push(chegou.pronto ? Date.now() - t0 : null);
    }
    medidas.ate_a_chave_ms = ateAChave;
    confere("3", ateAChave.every((t) => t !== null), `o pedido de quadro-chave não virou chave em 1 s: ${JSON.stringify(ateAChave)}`);

    // Até aqui, nenhuma queda: a renegociação que assina a tela faz o WebKit
    // calar a própria voz por ~1 s, e quem a assina sozinho não pode tomar
    // isso por queda (`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`). A espera passa
    // do limiar, para a pausa caber inteira aqui dentro.
    await dormir(2500);
    await aPausaDoWebKit("3");
    for (const [nome, pagina] of [["ana", ana], ["beto", beto]]) {
      const contas = await pagina.aba.evaluate(() => sessaoDaPonte.atual.nuvem.contas());
      medidas[`silencio_${nome}`] = contas.worker?.entrada?.maiorSilencioMs ?? null;
      confere("3", contas.quedas === 0 && contas.ligada, `${nome} viu a nuvem cair sem ela ter caído: ${JSON.stringify(contas)}`);
    }

    // ------------------------------------ 4. quem não está na nuvem, junto
    // Caio entra numa página sem `RTCRtpScriptTransform`: fica no caminho de
    // hoje. A ponte de quem hospeda entrega a voz e a tela dele, pelo caminho
    // de hoje, a quem está na nuvem, e a deles a ele.
    const caio = await abrirUmaPagina(doMotor, endereco, { tom: 1870, semTransformacao: true });
    paginas.push(caio);
    await entrar(caio, servidor.link, "caio");
    const vozDeHoje = () => vozDaPonte.atual.contas().then((c) => c.pagina.chegados);
    const antesDoCaio = { ana: await ana.aba.evaluate(vozDeHoje), beto: await beto.aba.evaluate(vozDeHoje) };
    await entrarNaVoz(caio, "caio", sala);
    const caioOuviu = await esperar(caio.aba, async () => {
      const voz = (await vozDaPonte.atual.contas()).pagina;
      return { pronto: voz.chegados >= 150, chegados: voz.chegados, enviadosPelaNuvem: voz.enviadosPelaNuvem };
    }, undefined, 20_000);
    medidas.caio_ouviu = caioOuviu;
    confere("4", caioOuviu.pronto, `caio (fora da nuvem) não ouviu quem está nela: ${JSON.stringify(caioOuviu)}`);
    for (const [nome, pagina] of [["ana", ana], ["beto", beto]]) {
      const ouviuOCaio = await esperar(pagina.aba, async (antes) => {
        const voz = (await vozDaPonte.atual.contas()).pagina;
        const ligada = sessaoDaPonte.atual.nuvem.contas().ligada;
        return { pronto: voz.chegados - antes >= 100 && ligada, peloCaminhoDeHoje: voz.chegados - antes, ligada };
      }, antesDoCaio[nome], 20_000);
      medidas[`${nome}_ouviu_o_caio`] = ouviuOCaio;
      confere("4", ouviuOCaio.pronto, `${nome} (na nuvem) não ouviu caio pelo caminho de hoje: ${JSON.stringify(ouviuOCaio)}`);
    }
    // Caio assiste a tela da ana, que vai pela nuvem: chega a ele pelo fluxo.
    const antesNoCaio = await caio.aba.evaluate(() => window.eventosDaBancada.length);
    confere("4", (await invocar(caio.aba, "assistir", { tela, quero: true })).ok === null, "o assistir do caio não respondeu null");
    const caioViu = await esperar(caio.aba, (antes) => {
      const eventos = window.eventosDaBancada.slice(antes);
      const abriu = eventos.find((e) => e && e.ScreenOpened);
      const quadros = eventos.filter((e) => e && e.ScreenFrame).length;
      return { pronto: Boolean(abriu) && quadros >= 10, abriu: abriu?.ScreenOpened, quadros };
    }, antesNoCaio, 25_000);
    medidas.caio_viu = caioViu;
    confere("4", caioViu.pronto, `caio (fora da nuvem) não viu a tela da ana: ${JSON.stringify(caioViu)}`);
    // Caio transmite; beto (na nuvem) assiste pelo caminho de hoje.
    const antesNoBeto2 = await beto.aba.evaluate(() => window.eventosDaBancada.length);
    const doCaio = await invocar(caio.aba, "compartilhar_tela", { fonte: 1, limites });
    confere("4", doCaio.ok === null, `o compartilhar_tela do caio: ${JSON.stringify(doCaio)}`);
    const duas = await esperar(beto.aba, async () => {
      const r = await window.__TAURI__.core.invoke("snapshot");
      return { pronto: r.transmissoes.length === 2, transmissoes: r.transmissoes };
    }, undefined, 15_000);
    confere("4", duas.pronto, `beto não viu a transmissão do caio: ${JSON.stringify(duas.transmissoes)}`);
    const telaDoCaio = (duas.transmissoes ?? []).map((t) => t.tela ?? t.screen).find((t) => t !== tela);
    confere("4", (await invocar(beto.aba, "assistir", { tela: telaDoCaio, quero: true })).ok === null, "o assistir do beto (a tela do caio) não respondeu null");
    const betoViu = await esperar(beto.aba, (arg) => {
      const eventos = window.eventosDaBancada.slice(arg.antes);
      const abriu = eventos.find((e) => e && e.ScreenOpened && e.ScreenOpened.screen === arg.tela);
      const quadros = eventos.filter((e) => e && e.ScreenFrame && e.ScreenFrame.screen === arg.tela).length;
      return { pronto: Boolean(abriu) && quadros >= 10, abriu: abriu?.ScreenOpened, quadros, ligada: sessaoDaPonte.atual.nuvem.contas().ligada };
    }, { antes: antesNoBeto2, tela: telaDoCaio }, 25_000);
    medidas.beto_viu_o_caio = betoViu;
    if (!(betoViu.pronto && betoViu.ligada)) await aPausaDoWebKit("4");
    confere("4", betoViu.pronto && betoViu.ligada, `beto (na nuvem) não viu a tela do caio pelo caminho de hoje: ${JSON.stringify(betoViu)}`);
    confere("4", (await invocar(caio.aba, "parar_de_compartilhar", {})).ok === null, "o parar_de_compartilhar do caio não respondeu null");
    // Beto volta à tela da ana, pela nuvem.
    const antesDaVolta = await beto.aba.evaluate(() => window.eventosDaBancada.length);
    confere("4", (await invocar(beto.aba, "assistir", { tela, quero: true })).ok === null, "o assistir do beto (de volta à ana) não respondeu null");
    const deVoltaAAna = await esperar(beto.aba, (arg) => {
      const eventos = window.eventosDaBancada.slice(arg.antes);
      const quadros = eventos.filter((e) => e && e.ScreenFrame && e.ScreenFrame.screen === arg.tela).length;
      return { pronto: quadros >= 10 && sessaoDaPonte.atual.nuvem.contas().assinadas >= 2, quadros, assinadas: sessaoDaPonte.atual.nuvem.contas().assinadas };
    }, { antes: antesDaVolta, tela }, 25_000);
    if (!deVoltaAAna.pronto) await aPausaDoWebKit("4");
    confere("4", deVoltaAAna.pronto, `beto não voltou à tela da ana pela nuvem: ${JSON.stringify(deVoltaAAna)}`);
    const nenhumaQueda = await Promise.all([ana, beto].map((p) => p.aba.evaluate(() => sessaoDaPonte.atual.nuvem.contas())));
    medidas.silencio_no_caso_4 = nenhumaQueda.map((c) => c.worker?.entrada?.maiorSilencioMs ?? null);
    await aPausaDoWebKit("4");
    confere("4", nenhumaQueda.every((c) => c.quedas === 0 && c.ligada), `com caio fora da nuvem, a nuvem caiu: ${JSON.stringify(nenhumaQueda)}`);

    // ------------------------------------------------- 5. a nuvem cai
    // (não se derruba a Cloudflare de verdade: o caso só roda no SFU de teste)
    if (!NA_CLOUDFLARE) {
      const antesDaQuedaNoBeto = await beto.aba.evaluate(() => window.eventosDaBancada.length);
      const vozAntes = (await lerANuvem(beto.aba)).voz;
      servidor.processo.stdin.write("derrubar-nuvem\n");
      for (const [nome, pagina] of [["ana", ana], ["beto", beto]]) {
        const caiu = await esperar(pagina.aba, () => {
          const contas = sessaoDaPonte.atual.nuvem.contas();
          return { pronto: !contas.ligada && contas.desligadas >= 1, contas };
        }, undefined, 45_000);
        confere("5", caiu.pronto, `a nuvem de ${nome} não caiu: ${JSON.stringify(caiu.contas)}`);
      }
      const vozDeVolta = await esperar(beto.aba, async (antes) => {
        const voz = (await vozDaPonte.atual.contas()).pagina;
        return { pronto: voz.chegados - antes.chegados >= 100, voz };
      }, vozAntes, 20_000);
      confere("5", vozDeVolta.pronto, `a voz não voltou pelo caminho de hoje: antes ${JSON.stringify(vozAntes)}, depois ${JSON.stringify(vozDeVolta.voz)}`);
      const telaDeVolta = await esperar(beto.aba, (antes) => {
        const eventos = window.eventosDaBancada.slice(antes);
        const aberturas = eventos.filter((e) => e && e.ScreenOpened).length;
        const quadros = eventos.filter((e) => e && e.ScreenFrame).length;
        return { pronto: aberturas >= 1 && quadros >= 10, aberturas, quadros };
      }, antesDaQuedaNoBeto, 30_000);
      // A queda foi vista por alguém: pelo silêncio (o vigia) ou pelo servidor.
      const quedas = await Promise.all([ana, beto].map((p) => p.aba.evaluate(() => sessaoDaPonte.atual.nuvem.contas().quedas)));
      medidas.quedas_vistas = quedas;
      confere("5", telaDeVolta.pronto, `a tela não voltou pelo fluxo até quem hospeda: ${JSON.stringify(telaDeVolta)}`);
      confere("5", (await invocar(ana.aba, "parar_de_compartilhar", {})).ok === null, "o parar_de_compartilhar não respondeu null");
    }

    for (const [nome, pagina] of [["ana", ana], ["beto", beto]]) {
      const erros = errosDoConsole(pagina);
      confere("1-5", erros.length === 0, `o console de ${nome} teve erro: ${JSON.stringify(erros.slice(0, 5))}`);
      const avisos = pagina.doConsole.filter((m) => m.texto.startsWith("nuvem:"));
      medidas[`avisos_${nome}`] = avisos.map((m) => m.texto).slice(0, 10);
    }

    // ------------------------------------------ 6. sem a transformação
    const semNuvem = await esperar(caio.aba, async () => {
      const voz = (await vozDaPonte.atual.contas()).pagina;
      const contas = sessaoDaPonte.atual.nuvem.contas();
      return { pronto: voz.chegados >= 50, voz: { chegados: voz.chegados, enviadosPelaNuvem: voz.enviadosPelaNuvem }, contas };
    }, undefined, 20_000);
    confere("6", semNuvem.pronto, `sem a transformação, a voz não chegou pelo caminho de hoje: ${JSON.stringify(semNuvem.voz)}`);
    confere("6", semNuvem.contas?.aberturas === 0 && !semNuvem.contas?.ligada && semNuvem.voz?.enviadosPelaNuvem === 0, `sem a transformação, a página usou a nuvem: ${JSON.stringify(semNuvem.contas)}`);
    const errosDoCaio = errosDoConsole(caio).concat(caio.doConsole.filter((m) => m.texto.startsWith("nuvem:")));
    confere("6", errosDoCaio.length === 0, `sem a transformação, o console teve erro: ${JSON.stringify(errosDoCaio.slice(0, 5))}`);
  } catch (erro) {
    if (erro instanceof QuedaNaPausaDoWebKit) {
      // O console das duas, mesmo assim: um erro ali é falha.
      for (const [nome, pagina] of [["ana", ana], ["beto", beto]]) {
        const erros = errosDoConsole(pagina);
        confere("1-4", erros.length === 0, `o console de ${nome} teve erro: ${JSON.stringify(erros.slice(0, 5))}`);
      }
    } else {
      falhas.push(`a bancada estourou: ${erro.stack ?? erro}`);
    }
  } finally {
    for (const pagina of paginas) await pagina.contexto.close().catch(() => {});
    await doChromium.close().catch(() => {});
    if (doMotor !== doChromium) await doMotor.close().catch(() => {});
    servidor.processo.kill();
    servidorDaPagina.servidor.close();
    fs.rmSync(servidorDaPagina.pasta, { recursive: true, force: true });
  }
  if (SAIDA_JSON) fs.writeFileSync(SAIDA_JSON, JSON.stringify({ medidas, falhas }, null, 2));
  terminou = true;
  if (falhas.length) {
    console.error(`nuvem-na-pagina (${motor}): ${falhas.length} falha(s)\n${falhas.join("\n")}`);
    process.exit(1);
  }
  if (avisos.length) {
    console.warn(`nuvem-na-pagina (${motor}): ${avisos.length} aviso(s)\n${avisos.join("\n")}`);
    console.log(`nuvem-na-pagina (${motor}): verde com aviso — a nuvem caiu na pausa do WebKit e voltou pela ponte`);
    process.exit(0);
  }
  console.log(`nuvem-na-pagina (${motor}): a voz e a tela foram e voltaram pela nuvem, a queda voltou ao caminho de hoje, e sem a transformação nada mudou`);
  process.exit(0);
})();
