// **Um lugar na chamada, com dois clientes reais** (protocolo 20): a mesma
// conta no app e no navegador, como no Discord.
//
//   node apps/seele-app/bancada/um-lugar-na-chamada.cjs <seele_web.wasm> <servidor_da_bancada> \
//     <aparelho_da_mesma_conta> <chromium|webkit> [--motor <seele_motor_web.wasm>] \
//     [--capturas <pasta>] [--json <saída>] [--reverter]
//
// O que é de verdade: o servidor (`servidor_da_bancada --local`, hospedado
// como o app hospeda); **o navegador**, a página de produto inteira (`ui/`,
// a ponte, a sessão e o enlace WebRTC) com o `.wasm` de verdade; e **o app**,
// o motor do desktop (`seele_core::enlace::Enlace`, com o `Room` que o app
// desenha), pelo exemplo `aparelho_da_mesma_conta` do `seele-conformance`. A
// conta é a mesma chave nos dois: a página a recebe pelo caminho da conta
// aberta (`chaveDaContaNaPagina`, o mesmo que a conta usa para valer em todos
// os servidores), e o app pela semente.
//
// O que se prova, pela tela do navegador:
//
// 1. **dois aparelhos, uma pessoa**: o app entra com o navegador já dentro, e
//    os dois continuam conectados; a página vê a conta uma vez só;
// 2. **o app na chamada, o navegador sabe**: o retrato traz
//    `chamada_noutro_aparelho` com o nome do aparelho;
// 3. **ENTRAR pergunta, e CANCELAR fica**: apertar a sala abre a caixa «Você
//    está na chamada em outro aparelho (app no …). Entrar aqui tira o outro da
//    chamada.»; cancelar não manda nada e o app continua na sala;
// 4. **ENTRAR AQUI troca**: o navegador senta, e o app sai da sala sozinho
//    (`chamada_tirada`), sem cair do servidor;
// 5. **o app volta, e o navegador diz**: o app entra de novo, o navegador sai
//    da sala e mostra a faixa «Você entrou na chamada em outro aparelho.» com
//    VOLTAR PARA CÁ, a grade da chamada fecha e o áudio da página também;
// 6. **VOLTAR PARA CÁ** entra sem perguntar de novo, e o app sai;
// 7. **o aparelho dormiu na chamada** (o relógio da página pula seis minutos): a
//    página volta ao servidor e não à sala, a faixa diz por quê, e ENTRAR DE
//    NOVO entra. Um pulo de quatro minutos não tira ninguém;
// 8. **e o servidor também sabe**: com um aparelho só, ele guarda a cadeira de
//    quem cai por cinco minutos e a devolve na volta. A página sai dela, e o
//    app que chega depois não encontra a conta na chamada.
//
// `--reverter` serve o `camada-outro-aparelho.js` com a pergunta que sempre
// diz «entrar» (só na cópia servida): o caso 3 tem de reprovar.

"use strict";

const crypto = require("node:crypto");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const readline = require("node:readline");
const { spawn } = require("node:child_process");
const { chromium, webkit } = require("./playwright.cjs");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");

const argumentos = process.argv.slice(2);
const COM_VALOR = ["--json", "--capturas", "--motor"];
const opcao = (nome) => (argumentos.includes(nome) ? argumentos[argumentos.indexOf(nome) + 1] : null);
const [wasm, servidorDaBancada, aparelho, motorDoNavegador = "chromium"] = argumentos.filter(
  (a, i) => !a.startsWith("--") && !COM_VALOR.includes(argumentos[i - 1]),
);
const saidaJson = opcao("--json");
const pastaDasCapturas = opcao("--capturas");
const motor = opcao("--motor");
const REVERTER = argumentos.includes("--reverter");
if (![wasm, servidorDaBancada, aparelho].every((c) => c && fs.existsSync(c)) || !["chromium", "webkit"].includes(motorDoNavegador)) {
  console.error(
    "uso: node apps/seele-app/bancada/um-lugar-na-chamada.cjs <seele_web.wasm> <servidor_da_bancada> <aparelho_da_mesma_conta> <chromium|webkit> [--motor <seele_motor_web.wasm>] [--capturas <pasta>] [--json <saída>] [--reverter]",
  );
  process.exit(2);
}
const raiz = path.resolve(__dirname, "..");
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

const vivos = [];
process.on("exit", () => {
  for (const processo of vivos) {
    try {
      processo.kill("SIGKILL");
    } catch {
      // Já saiu.
    }
  }
});

const falhas = [];
const confere = (caso, condicao, detalhe) => {
  if (!condicao) falhas.push(`${caso}: ${detalhe}`);
  return Boolean(condicao);
};

/** A chave da conta: a mesma semente no app e, em PKCS#8, na página. */
const SEMENTE = crypto.randomBytes(32);
const PKCS8 = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), SEMENTE]);
const PUBLICA = Buffer.from(
  crypto.createPublicKey(crypto.createPrivateKey({ key: PKCS8, format: "der", type: "pkcs8" })).export({ format: "jwk" }).x,
  "base64url",
);

function subirOServidor() {
  const processo = spawn(servidorDaBancada, ["--local"], { stdio: ["pipe", "pipe", "inherit"] });
  vivos.push(processo);
  return new Promise((ok, falha) => {
    readline.createInterface({ input: processo.stdout }).once("line", (linha) => ok({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => falha(new Error(`o servidor da bancada saiu com ${codigo}`)));
  });
}

/** O app: o motor do desktop, com o `Room`, falando JSON por linha. */
function subirOApp(endereco, impressao) {
  const processo = spawn(aparelho, [endereco, impressao, SEMENTE.toString("hex"), "ana"], { stdio: ["pipe", "pipe", "inherit"] });
  vivos.push(processo);
  const app = { processo, pronto: null, ultimo: null, linhas: [] };
  readline.createInterface({ input: processo.stdout }).on("line", (linha) => {
    let lido;
    try {
      lido = JSON.parse(linha);
    } catch {
      return;
    }
    app.linhas.push(lido);
    if (lido.pronto) app.pronto = lido;
    else if ("sala" in lido) app.ultimo = lido;
  });
  app.ordem = (texto) => processo.stdin.write(`${texto}\n`);
  app.esperar = async (condicao, prazoMs = 8000) => {
    const fim = Date.now() + prazoMs;
    while (Date.now() < fim) {
      if (condicao(app)) return true;
      await new Promise((r) => setTimeout(r, 50));
    }
    return condicao(app);
  };
  return app;
}

function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "um-lugar-na-chamada-"));
  fs.cpSync(path.join(raiz, "ui"), pasta, { recursive: true });
  fs.copyFileSync(wasm, path.join(pasta, "seele_web.wasm"));
  if (motor) fs.copyFileSync(motor, path.join(pasta, "seele_motor_web.wasm"));
  if (REVERTER) {
    const camada = path.join(pasta, "camada-outro-aparelho.js");
    const texto = fs.readFileSync(camada, "utf8");
    const de = "  if (!noutro) return Promise.resolve(true);\n";
    if (!texto.includes(de)) throw new Error("a reversão não casa com o camada-outro-aparelho.js");
    fs.writeFileSync(camada, texto.replace(de, "  return Promise.resolve(true);\n"));
    console.error("um-lugar-na-chamada: REVERSÃO — a pergunta servida sempre diz «entrar»");
  }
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

/** Espera uma condição lida na página; devolve a última leitura. */
async function esperarNaPagina(aba, funcao, arg, prazoMs = 8000) {
  const fim = Date.now() + prazoMs;
  let ultimo;
  for (;;) {
    ultimo = await aba.evaluate(funcao, arg);
    if (ultimo && ultimo.pronto) return ultimo;
    if (Date.now() > fim) return ultimo;
    await new Promise((r) => setTimeout(r, 100));
  }
}

/** O que a página mostra e o retrato diz, numa leitura. */
function lerAPagina(sala) {
  const visivel = (id) => {
    const el = document.getElementById(id);
    return Boolean(el) && !el.hidden && el.getClientRects().length > 0;
  };
  const r = desenhado ?? {};
  return {
    caixa: visivel("outro-aparelho"),
    titulo: document.getElementById("outro-aparelho-titulo")?.textContent ?? "",
    explicacao: document.getElementById("outro-aparelho-explicacao")?.textContent ?? "",
    entrar: document.getElementById("outro-aparelho-entrar")?.textContent ?? "",
    cancelar: document.getElementById("outro-aparelho-cancelar")?.textContent ?? "",
    faixa: visivel("aviso-outro-aparelho"),
    faixaTexto: document.getElementById("aviso-outro-aparelho-texto")?.textContent ?? "",
    voltar: document.getElementById("aviso-outro-aparelho-voltar")?.textContent ?? "",
    sentado: (r.voice_rooms ?? []).some((s) => s.id === sala && s.occupied_by_us),
    noutro: r.chamada_noutro_aparelho ?? null,
    tirada: r.chamada_tirada ?? null,
    abertura: r.abertura_do_audio ?? null,
    presentes: (r.presentes ?? []).map((p) => p.nickname),
    naSala: ((r.voice_rooms ?? []).find((s) => s.id === sala)?.people ?? []).map((p) => p.nickname),
    chamadaAberta: visivel("vista-chamada"),
  };
}

/** Aperta a sala na lista, como a pessoa (o ENTRAR da fileira). */
function apertarASala(sala) {
  const botao = document.querySelector(`button[data-voice_room="${sala}"]`);
  if (!botao) return false;
  botao.click();
  return true;
}

async function capturar(aba, nome) {
  if (!pastaDasCapturas) return null;
  fs.mkdirSync(pastaDasCapturas, { recursive: true });
  const arquivo = path.join(pastaDasCapturas, `${motorDoNavegador}-${nome}.png`);
  await aba.screenshot({ path: arquivo, fullPage: true });
  return arquivo;
}

(async () => {
  const S = await subirOServidor();
  const pagina = await servirAPagina();
  const navegador =
    motorDoNavegador === "webkit"
      ? await webkit().launch()
      : await chromium().launch({
          args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--autoplay-policy=no-user-gesture-required"],
        });
  const R = { reversao: REVERTER, capturas: [] };
  let app = null;
  try {
    const contexto = await navegador.newContext({ viewport: { width: 1440, height: 900 }, ...(motorDoNavegador === "chromium" ? { permissions: ["microphone"] } : {}) });
    const aba = await contexto.newPage();
    const doConsole = [];
    aba.on("pageerror", (e) => doConsole.push(`pageerror: ${e.message}`));
    await aba.addInitScript(() => {
      try {
        localStorage.setItem("seele.casca", "larga");
      } catch {
        // Sem armazenamento.
      }
    });
    await aba.goto(`http://localhost:${pagina.address().port}/index.html`);
    await aba.waitForFunction(() => typeof identidadeDaPagina === "function" && typeof depoisDeConectar === "function", null, { timeout: 15_000 });
    // A leitura mora na página: as esperas a chamam pelo nome global.
    await aba.evaluate(`window.lerAPagina = ${lerAPagina.toString()};`);

    // A conta aberta nesta página: a chave dela vale em todos os servidores.
    await aba.evaluate(
      async ({ pkcs8, publica }) => {
        const privateKey = await crypto.subtle.importKey("pkcs8", Uint8Array.from(pkcs8), { name: "Ed25519" }, false, ["sign"]);
        const publicKey = await crypto.subtle.importKey("raw", Uint8Array.from(publica), { name: "Ed25519" }, true, ["verify"]);
        const aberta = { id: "conta", chave: { privateKey, publicKey }, publica: Array.from(publica) };
        // eslint-disable-next-line no-global-assign
        chaveDaContaNaPagina = async () => aberta;
      },
      { pkcs8: Array.from(PKCS8), publica: Array.from(PUBLICA) },
    );

    // ------------------------------------------------- 1. dois aparelhos, uma pessoa
    R.entrada = await aba.evaluate(
      async ({ link }) => {
        const identidade = await identidadeDaPagina();
        const lido = await identidade.abrir(link);
        const entrada = await identidade.entrar("ana");
        if (!entrada?.ok) return { erro: entrada };
        depoisDeConectar(entrada.resposta, lido.endereco ?? entrada.resposta?.snapshot?.endereco);
        await new Promise((r) => setTimeout(r, 600));
        return { ok: true, sala: entrada.resposta?.snapshot?.voice_rooms?.[0]?.id ?? null };
      },
      { link: S.link },
    );
    if (!confere("1", R.entrada?.ok, `o navegador não entrou: ${JSON.stringify(R.entrada)}`)) throw new Error("sem entrada");
    const SALA = R.entrada.sala;
    app = subirOApp(S.endereco, S.impressao);
    confere("1", await app.esperar((a) => a.pronto), "o app não entrou com a mesma chave");
    await new Promise((r) => setTimeout(r, 800));
    R.depoisDoApp = await aba.evaluate(lerAPagina, SALA);
    const conta = R.depoisDoApp.presentes.filter((n) => n.split("#")[0] === "ana").length;
    confere("1", conta === 1, `a página vê a conta ${conta} vezes: ${JSON.stringify(R.depoisDoApp.presentes)}`);
    confere("1", (await aba.evaluate(() => sessoesDaPonte.size)) === 1, "o navegador caiu quando o app entrou");

    // ------------------------------------------------- 2. o app na chamada
    app.ordem(`entrar ${SALA}`);
    confere("2", await app.esperar((a) => a.ultimo?.confirmada === SALA), `o app não sentou: ${JSON.stringify(app.ultimo)}`);
    R.appNaChamada = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.noutro !== null };
    }, SALA);
    const nomeDoApp = R.appNaChamada.noutro?.aparelho ?? "";
    confere("2", R.appNaChamada.noutro?.voice_room === SALA && /^app/.test(nomeDoApp), `o retrato da página: ${JSON.stringify(R.appNaChamada.noutro)}`);

    // ------------------------------------------------- 3. ENTRAR pergunta, CANCELAR fica
    await aba.evaluate(apertarASala, SALA);
    R.pergunta = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.caixa };
    }, SALA, 3000);
    R.capturas.push(await capturar(aba, "1-a-pergunta"));
    confere("3", R.pergunta.caixa, "apertar a sala não perguntou");
    confere(
      "3",
      R.pergunta.titulo === `Você está na chamada em outro aparelho (${nomeDoApp}).` && R.pergunta.explicacao === "Entrar aqui tira o outro da chamada.",
      `a frase da caixa: «${R.pergunta.titulo} ${R.pergunta.explicacao}»`,
    );
    confere("3", R.pergunta.entrar === "Entrar aqui" && R.pergunta.cancelar === "Cancelar", `os botões: ${R.pergunta.entrar} / ${R.pergunta.cancelar}`);
    if (R.pergunta.caixa) await aba.click("#outro-aparelho-cancelar");
    await new Promise((r) => setTimeout(r, 900));
    R.depoisDeCancelar = await aba.evaluate(lerAPagina, SALA);
    confere("3", !R.depoisDeCancelar.caixa && !R.depoisDeCancelar.sentado, `cancelar: ${JSON.stringify(R.depoisDeCancelar)}`);
    confere("3", app.ultimo?.confirmada === SALA && app.ultimo?.chamada_tirada === null, `o app depois do cancelar: ${JSON.stringify(app.ultimo)}`);

    // ------------------------------------------------- 4. ENTRAR AQUI troca
    if (!REVERTER) {
      await aba.evaluate(apertarASala, SALA);
      await esperarNaPagina(aba, (sala) => ({ pronto: lerAPagina(sala).caixa }), SALA, 3000);
      await aba.click("#outro-aparelho-entrar");
    }
    R.depoisDeEntrar = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.sentado && l.noutro === null };
    }, SALA);
    confere("4", R.depoisDeEntrar.sentado, `o navegador não sentou: ${JSON.stringify(R.depoisDeEntrar)}`);
    confere("4", await app.esperar((a) => a.ultimo?.sala === null && a.ultimo?.chamada_tirada === SALA), `o app não foi tirado: ${JSON.stringify(app.ultimo)}`);
    confere("4", !app.processo.exitCode && app.processo.exitCode !== 0, "o app caiu do servidor");
    R.capturas.push(await capturar(aba, "2-na-chamada-pelo-navegador"));

    // ------------------------------------------------- 5. o app volta
    app.ordem(`entrar ${SALA}`);
    confere("5", await app.esperar((a) => a.ultimo?.confirmada === SALA), `o app não voltou: ${JSON.stringify(app.ultimo)}`);
    R.tirada = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.faixa && !l.sentado };
    }, SALA);
    R.capturas.push(await capturar(aba, "3-tirada-pelo-app"));
    confere("5", R.tirada.faixa && R.tirada.faixaTexto === "Você entrou na chamada em outro aparelho." && R.tirada.voltar === "Voltar para cá", `a faixa: ${JSON.stringify(R.tirada)}`);
    confere("5", !R.tirada.sentado && R.tirada.tirada === SALA, `o navegador continua sentado: ${JSON.stringify(R.tirada)}`);
    confere("5", !R.tirada.chamadaAberta, "a grade da chamada ficou aberta no aparelho tirado");
    confere("5", (await aba.evaluate(() => sessoesDaPonte.size)) === 1, "o navegador caiu do servidor ao ser tirado");
    confere("5", R.tirada.abertura !== "aberto", `o áudio da página continua aberto: ${R.tirada.abertura}`);

    // ------------------------------------------------- 6. VOLTAR PARA CÁ
    await aba.click("#aviso-outro-aparelho-voltar");
    await new Promise((r) => setTimeout(r, 300));
    R.voltando = await aba.evaluate(lerAPagina, SALA);
    confere("6", !R.voltando.caixa, "o VOLTAR PARA CÁ perguntou de novo");
    R.voltou = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.sentado && !l.faixa };
    }, SALA);
    confere("6", R.voltou.sentado && !R.voltou.faixa, `o navegador não voltou: ${JSON.stringify(R.voltou)}`);
    confere("6", await app.esperar((a) => a.ultimo?.sala === null && a.ultimo?.chamada_tirada === SALA), `o app não saiu: ${JSON.stringify(app.ultimo)}`);
    R.capturas.push(await capturar(aba, "4-de-volta-ao-navegador"));

    // ------------------------------------------------- 7. o aparelho dormiu
    const pular = (minutos) => aba.evaluate((ms) => {
      const antes = Date.now.bind(Date);
      Date.now = () => antes() + ms;
    }, minutos * 60_000);
    await pular(4);
    await new Promise((r) => setTimeout(r, 1500));
    R.cochilo = await aba.evaluate(lerAPagina, SALA);
    confere("7", R.cochilo.sentado && !R.cochilo.faixa, `quatro minutos tiraram a pessoa da chamada: ${JSON.stringify(R.cochilo)}`);
    await pular(6);
    R.dormiu = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.faixa && !l.sentado };
    }, SALA, 15_000);
    R.capturas.push(await capturar(aba, "5-dormiu-na-chamada"));
    confere("7", R.dormiu.faixa && R.dormiu.faixaTexto === "Você saiu da chamada porque o aparelho dormiu." && R.dormiu.voltar === "Entrar de novo", `a faixa de quem dormiu: ${JSON.stringify(R.dormiu)}`);
    confere("7", !R.dormiu.sentado && R.dormiu.abertura !== "aberto", `a volta refez a sala, com o microfone: ${JSON.stringify(R.dormiu)}`);
    const lugar = await app.esperar((a) => a.ultimo?.chamada_noutro_aparelho === null, 15_000);
    confere("7", lugar, `para o servidor, quem dormiu continua na chamada: ${JSON.stringify(app.ultimo)}`);
    await new Promise((r) => setTimeout(r, 1500));
    await aba.click("#aviso-outro-aparelho-voltar");
    R.acordou = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.sentado && !l.faixa };
    }, SALA);
    confere("7", R.acordou.sentado && !R.acordou.faixa, `o ENTRAR DE NOVO não entrou: ${JSON.stringify(R.acordou)}`);

    // ------------------------------------------------- 8. e o servidor também sabe
    app.ordem("fim");
    app.processo.kill();
    await new Promise((r) => setTimeout(r, 1000));
    await pular(6);
    R.sozinho = await esperarNaPagina(aba, (sala) => {
      const l = lerAPagina(sala);
      return { ...l, pronto: l.faixa && !l.sentado };
    }, SALA, 15_000);
    confere("8", R.sozinho.faixa && !R.sozinho.sentado, `a página não saiu da sala ao dormir: ${JSON.stringify(R.sozinho)}`);
    await new Promise((r) => setTimeout(r, 1500));
    app = subirOApp(S.endereco, S.impressao);
    await app.esperar((a) => a.ultimo, 15_000);
    await new Promise((r) => setTimeout(r, 2000));
    R.depoisDoSono = app.ultimo;
    confere("8", app.ultimo && (app.ultimo.chamada_noutro_aparelho ?? null) === null, `a página diz que saiu, e o servidor a tem na sala: ${JSON.stringify(app.ultimo)}`);
    R.console = doConsole.filter((l) => l.startsWith("pageerror"));
    R.navegador = `${motorDoNavegador} ${navegador.version()}`;
  } catch (falha) {
    falhas.push(`a bancada parou: ${falha?.stack ?? falha}`);
  } finally {
    app?.ordem("fim");
    await navegador.close();
    pagina.close();
    S.processo.stdin.end();
  }
  R.falhas = falhas;
  R.capturas = R.capturas.filter(Boolean);
  const texto = JSON.stringify(R, null, 2);
  console.log(texto);
  if (saidaJson) fs.writeFileSync(saidaJson, `${texto}\n`);
  if (REVERTER) {
    const reprovou3 = falhas.some((f) => f.startsWith("3:"));
    console.error(`um-lugar-na-chamada: reversão — o caso 3 ${reprovou3 ? "reprovou, como devia" : "PASSOU, e não devia"}`);
    process.exit(reprovou3 ? 0 : 1);
  }
  console.error(falhas.length ? `um-lugar-na-chamada: ${falhas.length} falha(s)\n${falhas.join("\n")}` : "um-lugar-na-chamada: tudo conferido");
  process.exit(falhas.length ? 1 : 0);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
