// **Entrar num servidor com senha, ou com aprovação, é um diálogo e não um
// erro** (2.0.7; pedido do dono: «quando vc coloca o link para entrar num
// server, e ele pede senha, ele mostra como um erro. Deveria aparecer um modal
// dizendo algo como "esse servidor pede senha de acesso". mesma coisa quando é
// por permissão, deveria aparecer um modal explicando que está aguardando
// liberação»).
//
//   node apps/seele-app/bancada/entrar-com-senha-e-aprovacao.cjs <seele_web.wasm> <servidor_da_bancada> <seele_motor_web.wasm> <portaria-da-bancada> <chromium|webkit> <playwright> [--capturas pasta]
//
// Duas metades, no mesmo motor:
//
// **O app** (a casca do desktop, com a ponte do Tauri simulada como em
// `telas.cjs`): o `ui/` de verdade, e o `connect` respondido por esta bancada,
// para os caminhos que a página não tem (o `seele://` com convite, o endereço
// cru, o cartão de um servidor guardado no app) e para a recusa da portaria
// decidida na hora.
//
// 1. **sem segredo** (o endereço, o cartão): a recusa abre `#entrada-senha`
//    com «Este servidor é fechado», sem linha vermelha na entrada;
// 2. **com segredo** (o `seele://` com convite): «Este servidor pode pedir uma
//    senha», porque não dá para saber se o link já foi usado;
// 3. **a senha errada** é dita dentro do diálogo, que continua aberto, com o
//    campo vazio e o foco nele; **a certa** entra, e o diálogo fecha;
// 4. **CANCELAR** e **Escape** fecham sem linha vermelha;
// 5. **a portaria** abre o diálogo da espera **por cima da entrada** (a entrada
//    continua atrás), com SAIR DA ESPERA e a contagem; **bate de novo sozinha**
//    e entra quando liberarem; **recusada**, a mesma caixa diz que foi recusada,
//    e que não foi a senha nem o convite, com FECHAR; **SAIR DA ESPERA** pergunta
//    antes;
// 6. **o modal do `+`**, de dentro de uma sessão, leva aos mesmos diálogos.
//
// **A página** (a `ui/` servida com o `.wasm` de produto, contra o servidor da
// bancada de verdade), na casca larga a 1440 e a 390 e na casca do celular a
// 390:
//
// 7. o link sem convite de um servidor com senha: «fechado» (a identidade diz
//    que não levou segredo); a errada fica no diálogo; a certa entra;
// 8. o link com um convite que o servidor não conhece: «pode pedir uma senha»;
// 9. o cartão de um servidor que esta página já conhece: sem senha guardada, o diálogo de quem já entrou;
// 10. a portaria de verdade: a espera é diálogo, bate sozinha e entra quando o
//     dono aprova (`portaria-da-bancada decidir … sim`); recusada, a caixa diz;
//     sair da espera deixa o pedido guardado no servidor.
//
// Em cada estado, os dois temas (Claro e Escuro, pela preferência do sistema)
// e, a 390, a caixa inteira dentro da janela, sem rolagem de lado.
//
// **O texto aprovado fica preso aqui, letra por letra** (`APROVADO`): a tela é
// comparada com a tabela de frases da página, e a tabela com o texto desta
// bancada. Trocar a frase em `frases.js` reprova. E também: o Tab que sai da
// caixa volta a ela (app e folha do celular); o clique fora fecha a senha e
// pergunta antes de sair da espera; duas senhas erradas seguidas, com o aviso
// num nó novo a cada vez (o leitor de tela anuncia de novo); trocar de
// servidor com o diálogo aberto; o foco de volta ao ENTRAR quando a folha
// fecha; voltar depois de sair da espera, já aprovado, e entrar sem pedido
// novo; e a senha, certa ou errada, em lugar nenhum do console nem do que a
// página guarda (armazenamento, IndexedDB, endereço e campos).
//
// **Não prova** o app de verdade (o Rust do `connect` é simulado na metade do
// app), nem a conta de verdade: o cartão da conta da página passa pelo mesmo
// `irParaOServidor` do cartão conhecido, e é o conhecido que esta bancada clica.

"use strict";

const { spawn, execFileSync } = require("node:child_process");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const readline = require("node:readline");

const argumentos = process.argv.slice(2);
const opcao = (nome) => (argumentos.includes(nome) ? argumentos[argumentos.indexOf(nome) + 1] : null);
const capturas = opcao("--capturas");
const posicionais = argumentos.filter((a, i) => !a.startsWith("--") && !(i > 0 && argumentos[i - 1] === "--capturas"));
const [caminhoDoWasm, caminhoDoServidor, caminhoDoMotor, caminhoDaPortaria, motor = "chromium", playwright] = posicionais;
if (![caminhoDoWasm, caminhoDoServidor, caminhoDoMotor, caminhoDaPortaria, playwright].every(Boolean)) {
  console.error("uso: node entrar-com-senha-e-aprovacao.cjs <seele_web.wasm> <servidor_da_bancada> <seele_motor_web.wasm> <portaria-da-bancada> <chromium|webkit> <playwright> [--capturas pasta]");
  process.exit(2);
}
if (capturas) fs.mkdirSync(capturas, { recursive: true });
const raiz = path.resolve(__dirname, "..");
const { cabecalhosDaOrigem } = require("./cabecalhos-da-origem.cjs");
const { servir: servirOApp, respostas } = require("./telas.cjs");

/**
 * **O texto aprovado**, como o dono o leu (2.0.7 e 2.1.0). Não vem de
 * `frases.js`: é a conferência dele.
 */
const APROVADO = Object.freeze({
  semSegredo: { titulo: "Este servidor é fechado", texto: "Ele só deixa entrar com a senha ou com um convite. Se você tem a senha, digite aqui. Se não tem, peça ao dono do servidor um link de convite." },
  comSegredo: { titulo: "Este servidor pode pedir uma senha", texto: "O servidor não aceitou a entrada com este link. Ou ele pede senha, ou o link já foi usado ou venceu. Se você tem a senha, digite aqui. Se não tem, peça ao dono do servidor um link novo." },
  naoAceita: "A senha não foi aceita. Confira e tente de novo. Se o servidor não tem senha, peça ao dono um link de convite.",
  esperaTitulo: "Esperando a aprovação do dono do servidor",
  sairDaEspera: "Sair da espera",
  tituloRecusada: "Sua entrada foi recusada",
  fecharRecusada: "Fechar",
  recusa: "O dono do servidor recusou a sua entrada.\nNão foi a senha nem o convite: fale com ele por outro canal.",
});

/** As frases da página contra o texto aprovado, campo por campo. */
async function confereOTextoAprovado(aba, onde) {
  const lido = await aba.evaluate(() => ({
    semSegredo: { ...FRASES_DA_SENHA_NA_ENTRADA.semSegredo },
    comSegredo: { ...FRASES_DA_SENHA_NA_ENTRADA.comSegredo },
    naoAceita: FRASES_DA_SENHA_NA_ENTRADA.naoAceita,
    esperaTitulo: FRASES_DA_ESPERA.titulo,
    sairDaEspera: FRASES_DA_ESPERA.sairDaEspera,
    tituloRecusada: FRASES_DA_ESPERA.tituloRecusada,
    fecharRecusada: FRASES_DA_ESPERA.fecharRecusada,
    recusa: MOTIVOS.AdmissionDenied,
  }));
  for (const chave of Object.keys(APROVADO)) {
    confere(`${onde}: o texto de «${chave}» é o aprovado`, JSON.stringify(lido[chave]) === JSON.stringify(APROVADO[chave]), { lido: lido[chave], aprovado: APROVADO[chave] });
  }
}

/**
 * Tudo o que a página guarda e mostra: o endereço, o armazenamento, o
 * IndexedDB e os campos. A senha não pode estar em nenhum.
 */
const oQueAPaginaGuarda = (aba) => aba.evaluate(async () => {
  const partes = [location.href, JSON.stringify({ ...localStorage }), JSON.stringify({ ...sessionStorage })];
  for (const { name } of (await indexedDB.databases?.()) ?? []) {
    const banco = await new Promise((ok, falha) => {
      const pedido = indexedDB.open(name);
      pedido.onsuccess = () => ok(pedido.result);
      pedido.onerror = () => falha(pedido.error);
    });
    for (const loja of banco.objectStoreNames) {
      const tudo = await new Promise((ok) => {
        const pedido = banco.transaction(loja, "readonly").objectStore(loja).getAll();
        pedido.onsuccess = () => ok(pedido.result);
        pedido.onerror = () => ok([]);
      });
      partes.push(JSON.stringify(tudo));
    }
    banco.close();
  }
  for (const campo of document.querySelectorAll("input")) partes.push(campo.value);
  return partes.join("\n");
});

/** A senha certa e a errada fora do console e do que a página guarda. */
async function confereQueASenhaNaoFica(aba, onde) {
  const guardado = await oQueAPaginaGuarda(aba);
  const achados = [SENHA, ERRADA].filter((s) => guardado.includes(s) || aba.console_.some((l) => l.includes(s)));
  confere(`${onde}: nem a senha certa nem a errada ficam no console ou no que a página guarda`, achados.length === 0, { achados, linhasDoConsole: aba.console_.length });
}

/**
 * Um controle fora da caixa, com o foco nele, e um Tab: o foco tem de voltar
 * para dentro de `seletor`. O controle sai depois.
 */
async function tabDeForaVolta(aba, seletor) {
  await aba.evaluate(() => {
    const fora = document.createElement("button");
    fora.id = "bancada-fora-da-caixa";
    fora.textContent = "fora";
    document.body.prepend(fora);
    fora.focus();
  });
  await aba.keyboard.press("Tab");
  const dentro = await aba.evaluate((s) => document.querySelector(s)?.contains(document.activeElement) ?? false, seletor);
  await aba.evaluate(() => document.getElementById("bancada-fora-da-caixa")?.remove());
  return dentro;
}

/** A senha da bancada, e uma errada. Textos que não aparecem em frase nenhuma. */
const SENHA = "zeruel-quatorze";
const ERRADA = "zeruel-quinze!";

const TIPOS = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm", ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json", ".woff2": "font/woff2",
};

// ------------------------------------------------------------- o veredito

const casos = [];
function confere(nome, ok, dado = null) {
  casos.push({ nome, ok: Boolean(ok), ...(ok ? {} : { dado }) });
  console.log(`${ok ? "ok      " : "REPROVOU"} ${nome}${ok ? "" : `: ${JSON.stringify(dado).slice(0, 600)}`}`);
}

// --------------------------------------------------------------- a página

function servirAPagina() {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), "entrar-com-senha-"));
  fs.cpSync(path.join(raiz, "ui"), pasta, { recursive: true });
  fs.copyFileSync(caminhoDoWasm, path.join(pasta, "seele_web.wasm"));
  fs.copyFileSync(caminhoDoMotor, path.join(pasta, "seele_motor_web.wasm"));
  // A página escreve `rtc-web.js` só no build publicado; aqui ele entra à mão,
  // como na `portaria-no-navegador.cjs`.
  const indice = path.join(pasta, "index.html");
  const html = fs.readFileSync(indice, "utf8");
  if (!html.includes('src="rtc-web.js"')) {
    fs.writeFileSync(indice, html.replace('<script src="sessao-web.js"></script>', '<script src="rtc-web.js"></script>\n<script src="sessao-web.js"></script>'));
  }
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

function subirOServidor(args) {
  const processo = spawn(caminhoDoServidor, args, { stdio: ["pipe", "pipe", "inherit"] });
  return new Promise((ok, falha) => {
    readline.createInterface({ input: processo.stdout }).once("line", (linha) => ok({ processo, ...JSON.parse(linha) }));
    processo.once("exit", (codigo) => falha(new Error(`o servidor da bancada saiu com ${codigo}`)));
  });
}

/** O link do servidor sem o convite: o `#…` de quem recebeu só o endereço. */
const semConvite = (link) => link.replace(/([?&])convite=[^&]*&?/, "$1").replace(/[?&]$/, "");
/**
 * O link com um convite que o servidor nunca emitiu. O servidor com senha da
 * bancada não põe convite no link; este é um token bem formado (só letras e
 * números, como `validar_token` pede) que ele não conhece, e a entrada **leva
 * segredo**: o diálogo é o «pode pedir uma senha».
 */
const comConviteQueNaoVale = (link) => `${semConvite(link)}&convite=BANCADA0SEM0EMISSAO0DO0SERVIDOR`;

// ---------------------------------------------------- o que a tela mostra

/** Lido dentro da página: o que de cada diálogo está à vista. */
function lerOsDialogos() {
  const visivel = (seletor) => {
    const no = typeof seletor === "string" ? document.querySelector(seletor) : seletor;
    return Boolean(no && !no.closest("[hidden]") && no.getClientRects().length > 0 && getComputedStyle(no).display !== "none");
  };
  const texto = (seletor) => (visivel(seletor) ? document.querySelector(seletor).textContent.trim() : null);
  const caixa = (seletor) => {
    const no = document.querySelector(seletor);
    if (!visivel(no)) return null;
    const r = no.getBoundingClientRect();
    const estilo = getComputedStyle(no);
    return { esquerda: Math.round(r.left), direita: Math.round(r.right), topo: Math.round(r.top), base: Math.round(r.bottom), fundo: estilo.backgroundColor, cor: getComputedStyle(document.body).color };
  };
  const folha = document.getElementById("cel-entrada-folha");
  return {
    casca: document.documentElement.dataset.casca ?? null,
    tema: document.documentElement.dataset.tema ?? null,
    larguraDaJanela: innerWidth,
    rolagemDeLado: document.scrollingElement.scrollWidth > innerWidth + 1,
    // O diálogo da senha das duas cascas largas.
    senha: visivel("#entrada-senha"),
    senhaTitulo: texto("#entrada-senha-titulo"),
    senhaTexto: texto("#entrada-senha-texto"),
    senhaAviso: texto("#entrada-senha-erro"),
    senhaCampo: document.getElementById("entrada-senha-valor")?.value ?? null,
    senhaCaixa: caixa("#entrada-senha .nomear-caixa"),
    // A espera das duas cascas largas.
    espera: visivel("#tela-auth"),
    esperaEstado: document.getElementById("tela-auth")?.dataset.espera ?? null,
    esperaTitulo: texto("#auth-espera-titulo"),
    esperaSaida: texto("#auth-voltar"),
    esperaContagem: texto("#auth-repique"),
    esperaFrase: texto("#auth-espera-frase"),
    esperaFatos: visivel(".auth-espera-fatos") ? document.querySelector("#tela-auth .auth-espera-fatos").textContent.replace(/\s+/g, " ").trim() : null,
    esperaCaixa: caixa("#tela-auth .auth-grade"),
    // A folha do celular.
    folha: Boolean(folha && !folha.hidden && visivel(folha)),
    folhaModo: folha && !folha.hidden ? folha.dataset.modo ?? null : null,
    folhaTexto: folha && !folha.hidden ? folha.innerText.replace(/\s+/g, " ").trim() : null,
    folhaCaixa: caixa("#cel-entrada-folha .nomear-caixa"),
    folhaBotoes: folha && !folha.hidden ? [...folha.querySelectorAll(".nomear-acoes button")].map((b) => b.textContent.trim()) : [],
    // O resto da tela.
    linhaVermelha: texto("#boot-erro"),
    entrada: visivel("#tela-boot"),
    sessao: visivel("#tela-sessao"),
    perguntaDeSair: visivel("#sair-da-espera"),
    caixaVermelhaDoCelular: visivel('.cel-entrada-aviso[data-tipo="erro"]') ? document.querySelector('.cel-entrada-aviso[data-tipo="erro"]').innerText.replace(/\s+/g, " ").trim() : null,
    foco: document.activeElement?.id || document.activeElement?.className || null,
  };
}

async function esperarAte(aba, condicao, { tempo = 30_000, passo = 250 } = {}) {
  const fim = Date.now() + tempo;
  let lido;
  while (Date.now() < fim) {
    lido = await aba.evaluate(lerOsDialogos);
    if (condicao(lido)) return lido;
    await aba.waitForTimeout(passo);
  }
  return lido;
}

/** A caixa cabe na janela de 390, sem rolar de lado. */
const cabe = (caixa, lido) => Boolean(caixa) && caixa.esquerda >= 0 && caixa.direita <= lido.larguraDaJanela && !lido.rolagemDeLado;

/**
 * Captura o estado nos dois temas, e diz se o tema de fato mudou a caixa: a
 * cor do texto da página muda entre o Claro e o Escuro. Volta ao tema de antes.
 */
async function nosDoisTemas(aba, nome, seletorDaCaixa) {
  const lidos = {};
  for (const tema of ["dark", "light"]) {
    await aba.emulateMedia({ colorScheme: tema });
    await aba.waitForTimeout(250);
    lidos[tema] = await aba.evaluate((s) => {
      const no = document.querySelector(s);
      return { tema: document.documentElement.dataset.tema ?? null, fundo: no ? getComputedStyle(no).backgroundColor : null, texto: getComputedStyle(document.body).color };
    }, seletorDaCaixa);
    if (capturas) await aba.screenshot({ path: path.join(capturas, `${nome}-${tema === "dark" ? "escuro" : "claro"}-${motor}.png`) });
  }
  await aba.emulateMedia({ colorScheme: "dark" });
  await aba.waitForTimeout(150);
  return { lidos, mudou: lidos.dark.fundo !== lidos.light.fundo || lidos.dark.texto !== lidos.light.texto };
}

/**
 * Os erros da página, e a rede de fora cortada. A bancada não fala com a
 * internet: um pedido a um nome da internet é abortado (depois de entrar,
 * a página procura o ponto de encontro das chamadas). O WebKit diz esse corte
 * como erro da página («… due to access control checks»); só esse, e só
 * depois de um corte, não conta como estouro.
 */
async function vigiar(aba) {
  aba.erros = [];
  aba.cortados = [];
  // Todo o console, para a senha não aparecer nele.
  aba.console_ = [];
  aba.on("console", (m) => aba.console_.push(m.text()));
  // Só nomes da internet: os servidores da bancada são endereços IP desta
  // máquina e da rede local, e a página é `localhost`.
  const daInternet = (url) => /[a-z]/i.test(url.hostname) && url.hostname !== "localhost" && !url.hostname.includes(":");
  await aba.route((url) => daInternet(url) && /^(https?|wss?):$/.test(url.protocol), (rota) => {
    aba.cortados.push(rota.request().url());
    return rota.abort();
  });
  aba.on("pageerror", (e) => {
    const texto = String(e.message);
    if (aba.cortados.length > 0 && /access control checks|Load failed|Failed to fetch|NetworkError/.test(texto)) return;
    aba.erros.push(texto.slice(0, 200));
  });
}

// --------------------------------------------- metade 1: o app (simulado)

/** A ponte do Tauri na página: `connect` responde pela fila `__respostas`. */
function ponteDoApp({ fixas, conhecidos }) {
  window.__connects = [];
  window.__respostas = [];
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        switch (cmd) {
          case "ler_entrada":
            if (args.texto.startsWith("seele://")) return { Convite: args.texto };
            return { Endereco: args.texto };
          case "analisar_convite": {
            const convite = /convite=([^&]+)/.exec(args.link);
            return { alvo: args.link.replace(/^seele:\/\//, "").replace(/\?.*$/, ""), token: convite ? convite[1] : null, para_entrar: null };
          }
          case "conhecidos":
            return conhecidos;
          case "connect": {
            window.__connects.push({ server: args.server, segredo: args.joinSecret ?? null });
            const resposta = window.__respostas.shift() ?? "entra";
            if (resposta !== "entra") throw { error: { Refused: { reason: resposta } }, trail: [] };
            window.__sessoes = [{ carimbo: { sessao: 1, geracao: 1 }, endereco: args.server, nome: "Casa", na_vista: true, foco_de_voz: true, na_sala_de_voz: null, onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false }];
            return { snapshot: window.__retrato, veredito: "Novo", geracao: 1, carimbo: { sessao: 1, geracao: 1 } };
          }
          case "sessoes":
            return window.__sessoes ?? [];
          case "snapshot":
            return window.__retrato;
          case "onde_estou":
            return "Outro";
          default:
            return Object.hasOwn(fixas, cmd) ? fixas[cmd] : null;
        }
      },
    },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) },
  };
}

async function metadeDoApp(navegador, pw) {
  const { retrato } = require("./telas.cjs");
  const servidor = servirOApp();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const origem = `http://127.0.0.1:${servidor.address().port}/`;
  const CARTAO = { alvo: "cartao.exemplo.br:8383", nome: "Casa do Cartão", apelido: "Alex", visto: 1, versao: null, codigo: null };

  const abaNova = async (largura, altura) => {
    const contexto = await navegador.newContext({ viewport: { width: largura, height: altura }, colorScheme: "dark" });
    const aba = await contexto.newPage();
    await vigiar(aba);
    // Igual ao sistema: o tema acompanha `emulateMedia`, Claro e Escuro.
    await aba.addInitScript(ponteDoApp, { fixas: { ...respostas(), tema_da_janela: "sistema" }, conhecidos: [CARTAO] });
    await aba.addInitScript((r) => { window.__retrato = r; }, retrato({ server: "Casa", carimbo: { sessao: 1, geracao: 1 } }));
    await aba.goto(origem);
    await aba.waitForFunction(() => typeof conectar === "function" && typeof abrirServidores === "function");
    await aba.waitForTimeout(400);
    return aba;
  };
  const colarNoDialogo = async (aba, texto, respostasDoConnect) => {
    await aba.evaluate((r) => { window.__respostas.push(...r); }, respostasDoConnect);
    await aba.evaluate(() => abrirServidores());
    await aba.fill("#servidores-endereco", texto);
    await aba.press("#servidores-endereco", "Enter");
  };

  for (const [largura, altura] of [[1440, 900], [390, 844]]) {
    const onde = `app ${largura}`;
    // ---- 1 e 3: o endereço sem segredo, a errada, a certa
    {
      const aba = await abaNova(largura, altura);
      await colarNoDialogo(aba, "casa.exemplo.br:8383", ["CredentialRejected", "CredentialRejected", "CredentialRejected", "entra"]);
      let lido = await esperarAte(aba, (l) => l.senha);
      const f = await aba.evaluate(() => FRASES_DA_SENHA_NA_ENTRADA);
      confere(`${onde}: sem segredo, a recusa abre o diálogo da senha`, lido.senha, lido);
      confere(`${onde}: sem segredo, o diálogo diz que o servidor é fechado`, lido.senhaTitulo === f.semSegredo.titulo && lido.senhaTexto === f.semSegredo.texto, lido);
      confere(`${onde}: sem linha vermelha e sem aviso na primeira vez`, lido.linhaVermelha === null && lido.senhaAviso === null, lido);
      confere(`${onde}: o foco nasce no campo da senha`, lido.foco === "entrada-senha-valor", lido);
      if (largura === 390) confere(`${onde}: a caixa da senha cabe na janela`, cabe(lido.senhaCaixa, lido), lido);
      const temas = await nosDoisTemas(aba, `app-${largura}-senha-fechado`, "#entrada-senha .nomear-caixa");
      confere(`${onde}: o diálogo da senha segue o tema`, temas.mudou, temas.lidos);
      confere(`${onde}: o Tab de um controle fora da caixa volta ao diálogo da senha`, await tabDeForaVolta(aba, "#entrada-senha"), null);
      await aba.focus("#entrada-senha-valor");
      await aba.fill("#entrada-senha-valor", ERRADA);
      await aba.press("#entrada-senha-valor", "Enter");
      lido = await esperarAte(aba, (l) => l.senhaAviso !== null);
      confere(`${onde}: a errada é dita dentro do diálogo, que continua aberto`, lido.senha && lido.senhaAviso === f.naoAceita && lido.senhaTitulo === f.semSegredo.titulo, lido);
      confere(`${onde}: depois da errada, o campo volta vazio e com o foco`, lido.senhaCampo === "" && lido.foco === "entrada-senha-valor", lido);
      confere(`${onde}: depois da errada, nada de linha vermelha`, lido.linhaVermelha === null, lido);
      await nosDoisTemas(aba, `app-${largura}-senha-errada`, "#entrada-senha .nomear-caixa");
      // A segunda errada seguida: o mesmo texto, num nó de aviso novo, que o
      // leitor de tela anuncia de novo.
      await aba.evaluate(() => { window.__avisoAntigo = document.getElementById("entrada-senha-erro"); });
      await aba.fill("#entrada-senha-valor", ERRADA);
      await aba.press("#entrada-senha-valor", "Enter");
      await aba.waitForFunction(() => window.__connects.length === 3 && document.getElementById("entrada-senha-erro") !== window.__avisoAntigo && !document.getElementById("entrada-senha-entrar").disabled, null, { timeout: 15_000 });
      lido = await aba.evaluate(lerOsDialogos);
      const alerta = await aba.evaluate(() => document.getElementById("entrada-senha-erro").getAttribute("role"));
      confere(`${onde}: a segunda errada seguida é dita de novo, num aviso novo com role="alert"`, lido.senha && lido.senhaAviso === APROVADO.naoAceita && alerta === "alert" && lido.senhaCampo === "" && lido.foco === "entrada-senha-valor", { lido, alerta });
      await aba.fill("#entrada-senha-valor", SENHA);
      await aba.press("#entrada-senha-valor", "Enter");
      lido = await esperarAte(aba, (l) => l.sessao);
      confere(`${onde}: a certa entra, e o diálogo fecha`, lido.sessao && !lido.senha, lido);
      const connects = await aba.evaluate(() => window.__connects);
      confere(`${onde}: o connect levou nada, a errada, a errada e a certa, nessa ordem`, JSON.stringify(connects.map((c) => c.segredo)) === JSON.stringify([null, ERRADA, ERRADA, SENHA]), connects);
      // ---- 6: o modal do `+`, de dentro da sessão: a senha, e depois a espera
      if (largura === 1440) {
        await aba.evaluate(() => { window.__respostas.push("CredentialRejected"); });
        await aba.click("#trilha-adicionar");
        await aba.click("#adicionar-convite");
        await aba.fill("#entrar-mais-campo", "outra.exemplo.br:8383");
        await aba.click("#entrar-mais-entrar");
        await aba.waitForTimeout(300);
        if (await aba.evaluate(() => document.getElementById("entrar-mais").dataset.passo === "previa")) await aba.click("#adicionar-previa-entrar");
        lido = await esperarAte(aba, (l) => l.senha);
        confere(`${onde}: pelo modal do +, a recusa abre o mesmo diálogo da senha («fechado»)`, lido.senha && lido.senhaTitulo === f.semSegredo.titulo && lido.linhaVermelha === null, lido);
        if (capturas) await aba.screenshot({ path: path.join(capturas, `app-1440-modal-do-mais-senha-escuro-${motor}.png`) });
        await aba.click("#entrada-senha-cancelar");
        await aba.evaluate(() => { window.__respostas.push("AdmissionPending"); });
        await aba.click("#trilha-adicionar").catch(() => {});
        lido = await aba.evaluate(lerOsDialogos);
        if (!lido.sessao) {
          // Depois do CANCELAR a janela está na entrada: o `+` mora na trilha, e a sessão continua aberta nela.
          await aba.evaluate(() => verSessao(1));
          await aba.waitForTimeout(300);
          await aba.click("#trilha-adicionar");
        }
        await aba.click("#adicionar-convite");
        await aba.fill("#entrar-mais-campo", "porta.exemplo.br:8383");
        await aba.click("#entrar-mais-entrar");
        await aba.waitForTimeout(300);
        if (await aba.evaluate(() => document.getElementById("entrar-mais").dataset.passo === "previa")) await aba.click("#adicionar-previa-entrar");
        lido = await esperarAte(aba, (l) => l.espera);
        confere(`${onde}: pelo modal do +, a portaria abre o diálogo da espera`, lido.espera && lido.esperaEstado === "pendente", lido);
        if (capturas) await aba.screenshot({ path: path.join(capturas, `app-1440-modal-do-mais-espera-escuro-${motor}.png`) });
      }
      confere(`${onde}: nada estoura no console (senha)`, aba.erros.length === 0, aba.erros);
      await confereQueASenhaNaoFica(aba, `${onde} (senha)`);
      await aba.context().close();
    }
    // ---- trocar de servidor com o diálogo aberto: o diálogo passa a ser do
    // outro, com o começo dele e sem o aviso, e a senha vai para o outro.
    {
      const aba = await abaNova(largura, altura);
      await colarNoDialogo(aba, "um.exemplo.br:8383", ["CredentialRejected"]);
      let lido = await esperarAte(aba, (l) => l.senha);
      confere(`${onde}: o diálogo abre para o primeiro servidor («fechado»)`, lido.senhaTitulo === APROVADO.semSegredo.titulo, lido);
      // Um segundo link, com convite, chega com o diálogo aberto (o que o sistema
      // entrega à janela vai ao mesmo `conectar`).
      await aba.evaluate(() => { window.__respostas.push("CredentialRejected", "entra"); conectar("outro.exemplo.br:8383", "Alex", "AAAA").catch(() => {}); });
      lido = await esperarAte(aba, (l) => l.senha && l.senhaTitulo === APROVADO.comSegredo.titulo);
      confere(`${onde}: com o diálogo aberto, o outro servidor troca o começo e não traz aviso`, lido.senha && lido.senhaTitulo === APROVADO.comSegredo.titulo && lido.senhaAviso === null && lido.linhaVermelha === null, lido);
      await aba.fill("#entrada-senha-valor", SENHA);
      await aba.press("#entrada-senha-valor", "Enter");
      lido = await esperarAte(aba, (l) => l.sessao);
      const connects = await aba.evaluate(() => window.__connects);
      confere(`${onde}: a senha digitada depois da troca vai para o outro servidor`, lido.sessao && connects.length === 3 && connects[2].server === "outro.exemplo.br:8383" && connects[2].segredo === SENHA, connects);
      await confereQueASenhaNaoFica(aba, `${onde} (troca)`);
      await aba.context().close();
    }
    // ---- 2 e 4: o `seele://` com convite, o CANCELAR e o Escape
    {
      const aba = await abaNova(largura, altura);
      const f = await aba.evaluate(() => FRASES_DA_SENHA_NA_ENTRADA);
      await colarNoDialogo(aba, "seele://casa.exemplo.br:8383?convite=AAAA", ["CredentialRejected"]);
      let lido = await esperarAte(aba, (l) => l.senha);
      confere(`${onde}: com convite, o diálogo diz que pode pedir senha ou o link já foi usado`, lido.senhaTitulo === f.comSegredo.titulo && lido.senhaTexto === f.comSegredo.texto, lido);
      const connects = await aba.evaluate(() => window.__connects);
      confere(`${onde}: com convite, o connect levou o convite`, connects.length === 1 && connects[0].segredo === "AAAA", connects);
      await nosDoisTemas(aba, `app-${largura}-senha-com-convite`, "#entrada-senha .nomear-caixa");
      await aba.click("#entrada-senha-cancelar");
      lido = await aba.evaluate(lerOsDialogos);
      confere(`${onde}: CANCELAR fecha, sem linha vermelha`, !lido.senha && lido.linhaVermelha === null && lido.entrada, lido);
      // O cartão de um servidor guardado no app: sem segredo.
      await aba.evaluate(() => { window.__respostas.push("CredentialRejected"); });
      await aba.locator("#boot-servidores-lista button[data-alvo]", { hasText: "Casa do Cartão" }).first().click();
      lido = await esperarAte(aba, (l) => l.senha);
      confere(`${onde}: o cartão de um servidor guardado abre o diálogo «fechado»`, lido.senha && lido.senhaTitulo === f.semSegredo.titulo, lido);
      if (capturas) await aba.screenshot({ path: path.join(capturas, `app-${largura}-cartao-senha-escuro-${motor}.png`) });
      await aba.keyboard.press("Escape");
      lido = await aba.evaluate(lerOsDialogos);
      confere(`${onde}: Escape fecha, sem linha vermelha`, !lido.senha && lido.linhaVermelha === null, lido);
      // O clique fora da caixa, no véu, fecha também.
      await aba.evaluate(() => { window.__respostas.push("CredentialRejected"); });
      await aba.locator("#boot-servidores-lista button[data-alvo]", { hasText: "Casa do Cartão" }).first().click();
      await esperarAte(aba, (l) => l.senha);
      await aba.mouse.click(4, 4);
      lido = await aba.evaluate(lerOsDialogos);
      confere(`${onde}: o clique fora da caixa fecha, sem linha vermelha`, !lido.senha && lido.linhaVermelha === null && lido.entrada, lido);
      confere(`${onde}: nada estoura no console (convite)`, aba.erros.length === 0, aba.erros);
      await aba.context().close();
    }
    // ---- 5: a portaria: a espera, a batida sozinha que entra
    {
      const aba = await abaNova(largura, altura);
      const e = await aba.evaluate(() => FRASES_DA_ESPERA);
      await colarNoDialogo(aba, "porta.exemplo.br:8383", ["AdmissionPending", "entra"]);
      let lido = await esperarAte(aba, (l) => l.espera);
      confere(`${onde}: a portaria abre o diálogo da espera`, lido.espera && lido.esperaEstado === "pendente", lido);
      confere(`${onde}: a entrada continua atrás do diálogo`, lido.entrada, lido);
      confere(`${onde}: a espera diz o que acontece, e não é erro`, lido.esperaTitulo === e.titulo && /automaticamente enquanto estiver aberta/.test(lido.esperaFatos ?? "") && /fica guardado/.test(lido.esperaFatos ?? "") && lido.linhaVermelha === null, lido);
      confere(`${onde}: a saída é SAIR DA ESPERA, e o foco está nela`, lido.esperaSaida === e.sairDaEspera && lido.foco === "auth-voltar", lido);
      confere(`${onde}: a contagem anda, discreta`, /^Tentando de novo em \d+ s$/.test(lido.esperaContagem ?? ""), lido);
      if (largura === 390) confere(`${onde}: a caixa da espera cabe na janela`, cabe(lido.esperaCaixa, lido), lido);
      const temas = await nosDoisTemas(aba, `app-${largura}-espera`, "#tela-auth .auth-grade");
      confere(`${onde}: o diálogo da espera segue o tema`, temas.mudou, temas.lidos);
      lido = await esperarAte(aba, (l) => l.sessao, { tempo: 25_000 });
      confere(`${onde}: a espera bate de novo sozinha e entra quando liberam`, lido.sessao && !lido.espera, lido);
      const connects = await aba.evaluate(() => window.__connects);
      confere(`${onde}: duas batidas, nenhuma com segredo`, connects.length === 2 && connects.every((c) => c.segredo === null), connects);
      confere(`${onde}: nada estoura no console (espera)`, aba.erros.length === 0, aba.erros);
      await aba.context().close();
    }
    // ---- 5: recusada na espera, e SAIR DA ESPERA
    {
      const aba = await abaNova(largura, altura);
      const e = await aba.evaluate(() => FRASES_DA_ESPERA);
      await colarNoDialogo(aba, "porta.exemplo.br:8383", ["AdmissionPending", "AdmissionDenied"]);
      await esperarAte(aba, (l) => l.espera);
      // A batida da contagem, sem os 15 s: a mesma `baterDeNovo` que o relógio chama.
      await aba.evaluate(() => baterDeNovo());
      let lido = await esperarAte(aba, (l) => l.esperaEstado === "recusada");
      confere(`${onde}: recusada, a mesma caixa diz que a entrada foi recusada`, lido.espera && lido.esperaTitulo === e.tituloRecusada, lido);
      confere(`${onde}: recusada, diz que não foi a senha nem o convite`, /Não foi a senha nem o convite/.test(lido.esperaFrase ?? ""), lido);
      confere(`${onde}: recusada, a saída é FECHAR, sem contagem`, lido.esperaSaida === e.fecharRecusada && lido.esperaContagem === null, lido);
      await nosDoisTemas(aba, `app-${largura}-espera-recusada`, "#tela-auth .auth-grade");
      await aba.click("#auth-voltar");
      lido = await aba.evaluate(lerOsDialogos);
      confere(`${onde}: FECHAR volta à entrada`, !lido.espera && lido.entrada && !lido.perguntaDeSair, lido);
      // SAIR DA ESPERA pergunta antes.
      await colarNoDialogo(aba, "porta.exemplo.br:8383", ["AdmissionPending"]);
      await esperarAte(aba, (l) => l.espera && l.esperaEstado === "pendente");
      await aba.click("#auth-voltar");
      lido = await esperarAte(aba, (l) => l.perguntaDeSair, { tempo: 5_000 });
      confere(`${onde}: SAIR DA ESPERA pergunta antes`, lido.perguntaDeSair, lido);
      await aba.click("#sair-da-espera-sair");
      lido = await aba.evaluate(lerOsDialogos);
      confere(`${onde}: sair mesmo fecha a espera e volta à entrada`, !lido.espera && lido.entrada, lido);
      // O clique fora da caixa da espera também pergunta antes; FICAR mantém.
      await colarNoDialogo(aba, "porta.exemplo.br:8383", ["AdmissionPending"]);
      await esperarAte(aba, (l) => l.espera && l.esperaEstado === "pendente");
      await aba.mouse.click(4, 4);
      lido = await esperarAte(aba, (l) => l.perguntaDeSair, { tempo: 5_000 });
      confere(`${onde}: o clique fora da espera pergunta antes de sair`, lido.perguntaDeSair && lido.espera, lido);
      await aba.click("#sair-da-espera-ficar");
      lido = await aba.evaluate(lerOsDialogos);
      confere(`${onde}: FICAR mantém a espera aberta`, lido.espera && !lido.perguntaDeSair, lido);
      confere(`${onde}: nada estoura no console (recusa)`, aba.erros.length === 0, aba.erros);
      await aba.context().close();
    }
  }
  servidor.close();
}

// ---------------------------------------- metade 2: a página (de verdade)

async function metadeDaPagina(navegador) {
  const comSenha = await subirOServidor(["--senha", SENHA]);
  const comPortaria = await subirOServidor([]);
  const banco = path.join(os.tmpdir(), `servidor-da-bancada-${comPortaria.processo.pid}`, "mundo", "seele.db");
  execFileSync(caminhoDaPortaria, [banco, "ligar"]);
  const pedidos = () => JSON.parse(execFileSync(caminhoDaPortaria, [banco, "pedidos"], { encoding: "utf8" }));
  const decidirOPendente = (sim) => {
    const pendente = pedidos().filter((p) => !p.decidido).pop();
    if (pendente) execFileSync(caminhoDaPortaria, [banco, "decidir", pendente.impressao, sim ? "sim" : "nao"]);
    return pendente ?? null;
  };
  const pagina = servirAPagina();
  await new Promise((ok) => pagina.listen(0, "127.0.0.1", ok));
  // `localhost`, e não 127.0.0.1: a página só abre identidade num contexto seguro.
  const origem = `http://localhost:${pagina.address().port}/index.html`;

  try {
    // ------------------------------------------------ a casca larga
    for (const [largura, altura] of [[1440, 900], [390, 844]]) {
      const onde = `página larga ${largura}`;
      const contextoNovo = async () => {
        const contexto = await navegador.newContext({ viewport: { width: largura, height: altura }, colorScheme: "dark" });
        await contexto.addInitScript(() => { try { localStorage.setItem("seele.casca", "larga"); localStorage.setItem("seele.tema-da-janela", "sistema"); } catch {} });
        return contexto;
      };
      const abrir = async (contexto) => {
        const aba = await contexto.newPage();
        await vigiar(aba);
        await aba.goto(origem);
        await aba.waitForFunction(() => typeof conectar === "function" && typeof abrirServidores === "function");
        return aba;
      };
      const colar = async (aba, link) => {
        await aba.evaluate(() => abrirServidores());
        await aba.fill("#servidores-endereco", link);
        await aba.press("#servidores-endereco", "Enter");
        // A primeira entrada desta página pergunta o nome (`perguntarONome`).
        for (let i = 0; i < 20; i += 1) {
          const perfil = await aba.evaluate(() => !document.getElementById("perfil").hidden);
          if (perfil) {
            await aba.fill("#perfil-apelido", "caio");
            await aba.press("#perfil-apelido", "Enter");
            return;
          }
          const andou = await aba.evaluate(() => !document.getElementById("entrada-senha").hidden || !document.getElementById("tela-auth").hidden);
          if (andou) return;
          await aba.waitForTimeout(250);
        }
      };
      const f = { senha: null, espera: null };

      // ---- 7: sem convite, a errada, a certa; 9: o cartão conhecido
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        f.senha = await aba.evaluate(() => FRASES_DA_SENHA_NA_ENTRADA);
        f.espera = await aba.evaluate(() => FRASES_DA_ESPERA);
        await confereOTextoAprovado(aba, onde);
        await colar(aba, semConvite(comSenha.link));
        let lido = await esperarAte(aba, (l) => l.senha);
        confere(`${onde}: sem convite, a recusa abre o diálogo «fechado»`, lido.senha && lido.senhaTitulo === f.senha.semSegredo.titulo && lido.linhaVermelha === null, lido);
        if (largura === 390) confere(`${onde}: a caixa da senha cabe na janela`, cabe(lido.senhaCaixa, lido), lido);
        const temas = await nosDoisTemas(aba, `pagina-larga-${largura}-senha-fechado`, "#entrada-senha .nomear-caixa");
        confere(`${onde}: o diálogo da senha segue o tema`, temas.mudou, temas.lidos);
        await aba.fill("#entrada-senha-valor", ERRADA);
        await aba.press("#entrada-senha-valor", "Enter");
        lido = await esperarAte(aba, (l) => l.senhaAviso !== null);
        confere(`${onde}: a errada fica no diálogo, com o aviso`, lido.senha && lido.senhaAviso === f.senha.naoAceita && lido.senhaCampo === "", lido);
        await nosDoisTemas(aba, `pagina-larga-${largura}-senha-errada`, "#entrada-senha .nomear-caixa");
        // Sem a caixa: a volta pelo cartão pergunta. Com ela, entra direto
        // (`senha-pelo-link-do-navegador.cjs`).
        await aba.uncheck("#entrada-senha-lembrar");
        await aba.fill("#entrada-senha-valor", SENHA);
        await aba.press("#entrada-senha-valor", "Enter");
        lido = await esperarAte(aba, (l) => l.sessao);
        confere(`${onde}: a certa entra`, lido.sessao && !lido.senha, lido);
        confere(`${onde}: nada estoura no console (senha)`, aba.erros.length === 0, aba.erros);
        await confereQueASenhaNaoFica(aba, `${onde} (senha)`);
        await aba.close();
        // O cartão: a mesma identidade, uma aba nova, e o servidor na lista desta página.
        const outra = await abrir(contexto);
        const cartao = outra.locator("#boot-servidores-lista button[data-alvo]").first();
        await cartao.waitFor({ state: "visible", timeout: 15_000 });
        await cartao.click();
        lido = await esperarAte(outra, (l) => l.senha);
        confere(`${onde}: o cartão de um servidor conhecido abre o diálogo de quem já entrou`, lido.senha && lido.senhaTitulo === f.senha.conhecida.titulo && lido.linhaVermelha === null, lido);
        if (capturas) await outra.screenshot({ path: path.join(capturas, `pagina-larga-${largura}-cartao-senha-escuro-${motor}.png`) });
        await contexto.close();
      }
      // ---- 8: com um convite que o servidor não conhece
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await colar(aba, comConviteQueNaoVale(comSenha.link));
        const lido = await esperarAte(aba, (l) => l.senha);
        confere(`${onde}: com convite, o diálogo diz «pode pedir uma senha»`, lido.senha && lido.senhaTitulo === f.senha.comSegredo.titulo, lido);
        await nosDoisTemas(aba, `pagina-larga-${largura}-senha-com-convite`, "#entrada-senha .nomear-caixa");
        await contexto.close();
      }
      // ---- 10: a portaria de verdade: aprovada entra sozinha
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await colar(aba, semConvite(comPortaria.link));
        let lido = await esperarAte(aba, (l) => l.espera && l.esperaEstado === "pendente");
        confere(`${onde}: a portaria abre o diálogo da espera, por cima da entrada`, lido.espera && lido.entrada && lido.esperaTitulo === f.espera.titulo && lido.linhaVermelha === null, lido);
        if (largura === 390) confere(`${onde}: a caixa da espera cabe na janela`, cabe(lido.esperaCaixa, lido), lido);
        const temas = await nosDoisTemas(aba, `pagina-larga-${largura}-espera`, "#tela-auth .auth-grade");
        confere(`${onde}: o diálogo da espera segue o tema`, temas.mudou, temas.lidos);
        const decidido = decidirOPendente(true);
        confere(`${onde}: o pedido chegou à portaria`, Boolean(decidido), pedidos());
        lido = await esperarAte(aba, (l) => l.sessao, { tempo: 30_000 });
        confere(`${onde}: aprovado, a espera entra sozinha`, lido.sessao && !lido.espera, lido);
        await contexto.close();
      }
      // ---- 10: recusada, e sair da espera deixa o pedido guardado
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await colar(aba, semConvite(comPortaria.link));
        await esperarAte(aba, (l) => l.espera && l.esperaEstado === "pendente");
        decidirOPendente(false);
        let lido = await esperarAte(aba, (l) => l.esperaEstado === "recusada", { tempo: 30_000 });
        confere(`${onde}: recusada, a mesma caixa diz, com FECHAR`, lido.espera && lido.esperaTitulo === f.espera.tituloRecusada && lido.esperaSaida === f.espera.fecharRecusada && /Não foi a senha nem o convite/.test(lido.esperaFrase ?? ""), lido);
        await nosDoisTemas(aba, `pagina-larga-${largura}-espera-recusada`, "#tela-auth .auth-grade");
        await contexto.close();
      }
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await colar(aba, semConvite(comPortaria.link));
        await esperarAte(aba, (l) => l.espera && l.esperaEstado === "pendente");
        const antes = pedidos().filter((p) => !p.decidido).length;
        await aba.click("#auth-voltar");
        await esperarAte(aba, (l) => l.perguntaDeSair, { tempo: 5_000 });
        await aba.click("#sair-da-espera-sair");
        const lido = await aba.evaluate(lerOsDialogos);
        const depois = pedidos().filter((p) => !p.decidido).length;
        confere(`${onde}: sair da espera fecha o diálogo, e o pedido continua guardado no servidor`, !lido.espera && lido.entrada && antes >= 1 && depois === antes, { antes, depois, lido });
        // O dono aprova com a página fora da espera; a volta pelo mesmo link
        // entra sem pedido novo e sem passar pela espera.
        const totalAntes = pedidos().length;
        decidirOPendente(true);
        await colar(aba, semConvite(comPortaria.link));
        const volta = await esperarAte(aba, (l) => l.sessao || l.espera, { tempo: 30_000 });
        const totalDepois = pedidos().length;
        confere(`${onde}: aprovado depois de sair da espera, a volta pelo mesmo link entra sem pedido novo`, volta.sessao && !volta.espera && totalDepois === totalAntes && pedidos().every((p) => p.decidido), { volta, totalAntes, totalDepois });
        await contexto.close();
      }
    }

    // ------------------------------------------------ a casca do celular
    {
      const onde = "página celular 390";
      const contextoNovo = () => navegador.newContext({ viewport: { width: 390, height: 844 }, isMobile: motor !== "webkit", hasTouch: true, colorScheme: "light" });
      const entrarPeloLink = async (aba, link) => {
        await aba.goto(origem);
        await aba.waitForFunction(() => [...document.querySelectorAll(".cel-entrada button")].some((b) => b.textContent === FRASES_DO_CELULAR.entrada.inicio.colar), null, { timeout: 20_000 });
        await aba.evaluate(() => [...document.querySelectorAll(".cel-entrada button")].find((b) => b.textContent === FRASES_DO_CELULAR.entrada.inicio.colar).click());
        await aba.fill("#cel-entrada-link", link);
        await aba.press("#cel-entrada-link", "Enter");
        await aba.waitForSelector("#cel-entrada-apelido", { timeout: 20_000 });
        await aba.fill("#cel-entrada-apelido", "bia");
        await aba.press("#cel-entrada-apelido", "Enter");
      };
      const abrir = async (contexto) => {
        const aba = await contexto.newPage();
        await vigiar(aba);
        return aba;
      };
      let f;
      // ---- 7: sem convite, a errada, a certa
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await entrarPeloLink(aba, semConvite(comSenha.link));
        let lido = await esperarAte(aba, (l) => l.folha && l.folhaModo === "senha");
        f = await aba.evaluate(() => ({ senha: FRASES_DA_SENHA_NA_ENTRADA, espera: FRASES_DA_ESPERA }));
        await confereOTextoAprovado(aba, onde);
        confere(`${onde}: sem convite, a folha da senha diz «fechado»`, lido.folha && lido.folhaTexto.startsWith(f.senha.semSegredo.titulo) && lido.folhaTexto.includes(f.senha.semSegredo.texto), lido);
        confere(`${onde}: sem a caixa vermelha`, lido.caixaVermelhaDoCelular === null, lido);
        confere(`${onde}: o foco nasce no campo da senha`, lido.foco === "cel-entrada-senha", lido);
        confere(`${onde}: a folha da senha cabe na janela`, cabe(lido.folhaCaixa, lido), lido);
        const temas = await nosDoisTemas(aba, "pagina-celular-390-senha-fechado", "#cel-entrada-folha .nomear-caixa");
        confere(`${onde}: a folha da senha segue o tema`, temas.mudou, temas.lidos);
        confere(`${onde}: o Tab de um controle fora da folha volta à folha`, await tabDeForaVolta(aba, "#cel-entrada-folha"), null);
        await aba.focus("#cel-entrada-senha");
        await aba.fill("#cel-entrada-senha", ERRADA);
        await aba.press("#cel-entrada-senha", "Enter");
        lido = await esperarAte(aba, (l) => l.folha && (l.folhaTexto ?? "").includes(f.senha.naoAceita));
        confere(`${onde}: a errada fica na folha, com o aviso, e o campo vazio`, lido.folha && lido.folhaTexto.includes(f.senha.naoAceita) && await aba.evaluate(() => document.getElementById("cel-entrada-senha")?.value === ""), lido);
        await nosDoisTemas(aba, "pagina-celular-390-senha-errada", "#cel-entrada-folha .nomear-caixa");
        await aba.fill("#cel-entrada-senha", SENHA);
        await aba.press("#cel-entrada-senha", "Enter");
        lido = await esperarAte(aba, (l) => l.sessao);
        confere(`${onde}: a certa entra, e a folha fecha`, lido.sessao && !lido.folha, lido);
        confere(`${onde}: nada estoura no console (senha)`, aba.erros.length === 0, aba.erros);
        await confereQueASenhaNaoFica(aba, `${onde} (senha)`);
        await contexto.close();
      }
      // ---- 8: com um convite que o servidor não conhece
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await entrarPeloLink(aba, comConviteQueNaoVale(comSenha.link));
        const lido = await esperarAte(aba, (l) => l.folha && l.folhaModo === "senha");
        confere(`${onde}: com convite, a folha diz «pode pedir uma senha»`, lido.folha && lido.folhaTexto.startsWith(f.senha.comSegredo.titulo), lido);
        await nosDoisTemas(aba, "pagina-celular-390-senha-com-convite", "#cel-entrada-folha .nomear-caixa");
        await aba.click("#cel-entrada-folha .botao-fantasma");
        const depois = await aba.evaluate(lerOsDialogos);
        confere(`${onde}: CANCELAR fecha a folha, sem caixa vermelha`, !depois.folha && depois.caixaVermelhaDoCelular === null, depois);
        const focado = await aba.evaluate(() => ({ texto: document.activeElement?.textContent?.trim() ?? null, entrar: FRASES_DO_CELULAR.entrada.entrarEm.entrar, noCartao: Boolean(document.activeElement?.closest(".cel-entrada")) }));
        confere(`${onde}: ao fechar, o foco volta ao ENTRAR que abriu a folha`, focado.texto === focado.entrar && focado.noCartao, focado);
        await contexto.close();
      }
      // ---- 10: a portaria: aprovada entra sozinha
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await entrarPeloLink(aba, semConvite(comPortaria.link));
        let lido = await esperarAte(aba, (l) => l.folha && l.folhaModo === "espera");
        confere(`${onde}: a portaria abre a folha da espera`, lido.folha && lido.folhaTexto.includes(f.espera.titulo) && lido.caixaVermelhaDoCelular === null, lido);
        confere(`${onde}: a folha diz que confere sozinha e que o pedido fica guardado`, lido.folhaTexto.includes(f.espera.confereSozinho) && lido.folhaTexto.includes(f.espera.guardado), lido);
        confere(`${onde}: a folha da espera oferece só SAIR DA ESPERA`, JSON.stringify(lido.folhaBotoes) === JSON.stringify([f.espera.sairDaEspera]), lido.folhaBotoes);
        confere(`${onde}: a contagem anda`, /Tentando de novo em \d+ s/.test(lido.folhaTexto), lido);
        confere(`${onde}: a folha da espera cabe na janela`, cabe(lido.folhaCaixa, lido), lido);
        const temas = await nosDoisTemas(aba, "pagina-celular-390-espera", "#cel-entrada-folha .nomear-caixa");
        confere(`${onde}: a folha da espera segue o tema`, temas.mudou, temas.lidos);
        decidirOPendente(true);
        lido = await esperarAte(aba, (l) => l.sessao, { tempo: 30_000 });
        confere(`${onde}: aprovado, a folha bate sozinha e entra`, lido.sessao && !lido.folha, lido);
        await contexto.close();
      }
      // ---- 10: recusada na folha aberta
      {
        const contexto = await contextoNovo();
        const aba = await abrir(contexto);
        await entrarPeloLink(aba, semConvite(comPortaria.link));
        await esperarAte(aba, (l) => l.folha && l.folhaModo === "espera");
        decidirOPendente(false);
        const lido = await esperarAte(aba, (l) => l.folhaModo === "recusada", { tempo: 30_000 });
        confere(`${onde}: recusada, a mesma folha diz, com FECHAR`, lido.folha && lido.folhaTexto.startsWith(f.espera.tituloRecusada) && /Não foi a senha nem o convite/.test(lido.folhaTexto) && JSON.stringify(lido.folhaBotoes) === JSON.stringify([f.espera.fecharRecusada]), lido);
        await nosDoisTemas(aba, "pagina-celular-390-espera-recusada", "#cel-entrada-folha .nomear-caixa");
        await aba.click("#cel-entrada-folha .botao-fantasma");
        const depois = await aba.evaluate(lerOsDialogos);
        confere(`${onde}: FECHAR fecha a folha`, !depois.folha, depois);
        await contexto.close();
      }
    }
  } finally {
    pagina.close();
    comSenha.processo.stdin.end();
    comPortaria.processo.stdin.end();
  }
}

// ------------------------------------------------------------------- tudo

(async () => {
  const pw = require(playwright);
  const navegador = await pw[motor].launch();
  try {
    await metadeDoApp(navegador, pw);
    await metadeDaPagina(navegador);
  } finally {
    await navegador.close();
  }
  const reprovados = casos.filter((c) => !c.ok);
  console.log(JSON.stringify({ motor, casos: casos.length, reprovados: reprovados.length }, null, 1));
  process.exit(reprovados.length === 0 ? 0 : 1);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
