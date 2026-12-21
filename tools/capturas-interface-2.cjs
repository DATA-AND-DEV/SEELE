// As capturas do app REAL da Interface 2.0, com os nomes e os enquadramentos
// das capturas do protótipo aprovado (`app-interface/capturas-interface/`).
//
// # O que isto é
//
// A `ui/` de verdade, servida como está, num Chromium do Playwright, com a
// ponte do Tauri simulada, como `apps/seele-app/bancada/telas.cjs` e
// `tools/bancada-do-celular.py` fazem. Quem responde o `invoke` é este arquivo,
// e a massa é a do protótipo (o «Clube do Vale», a Bia, o Ravi, o Teo), para
// que cada captura possa ficar ao lado da sua irmã do protótipo.
//
// **Não é bancada.** Ele não confere nada e não reprova: grava retratos para
// quem compara o protótipo com o app. Por isso mora em `tools/`, e não em
// `apps/seele-app/bancada/`, onde todo arquivo é cobrado pelo CI.
//
// **Não muda o app.** Uma cena que precisa de um estado que a ponte simulada
// não dá (a imagem de uma tela compartilhada, por exemplo) o põe ela mesma, na
// página, e diz isso no comentário dela. `docs/evidencias/interface-2.0/LEIA.md`
// tem a tabela protótipo × app real.
//
// # Os enquadramentos
//
// - desktop e web: 1440 × 900 a 2x (2880 × 1800), como o protótipo;
// - celular: 390 × 844 a 3x (1170 × 2532), como o protótipo.
//
// # Uso
//
//   PLAYWRIGHT=…/node_modules/playwright node tools/capturas-interface-2.cjs [pasta] [--so nome,nome]
//
// A pasta padrão é `docs/evidencias/interface-2.0/`. Sai com 1 se alguma cena
// estourar (erro de página ou de roteiro); a lista dos comandos que a ponte
// respondeu com `null` sai no fim, para quem quiser completar a massa.

"use strict";

const fs = require("node:fs");
const path = require("node:path");

const RAIZ = path.resolve(__dirname, "..");
const UI = path.join(RAIZ, "apps/seele-app/ui");
const { CSP_DO_DESKTOP } = require(path.join(RAIZ, "apps/seele-app/bancada/telas.cjs"));
const { chromium } = require(path.join(RAIZ, "apps/seele-app/bancada/playwright.cjs"));
// A origem da página vem do produto (`seele_proto::uri::ORIGEM_DO_NAVEGADOR`), como no
// `xtask/web/links.mjs`: o guarda `a_origem_do_web_app_e_escrita_num_lugar_so` recusa cópia à mão.
const ORIGEM_DA_PAGINA = /pub const ORIGEM_DO_NAVEGADOR: &str = "([^"]+)";/.exec(
  fs.readFileSync(path.join(RAIZ, "crates/seele-proto/src/uri.rs"), "utf8"),
)[1];

const argumentos = process.argv.slice(2);
const SO = argumentos.includes("--so") ? argumentos[argumentos.indexOf("--so") + 1].split(",") : null;
const SAIDA = path.resolve(argumentos.find((a, i) => !a.startsWith("--") && argumentos[i - 1] !== "--so")
  ?? path.join(RAIZ, "docs/evidencias/interface-2.0"));

const TIPOS = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".woff2": "font/woff2",
  ".png": "image/png",
  ".webp": "image/webp",
  ".svg": "image/svg+xml",
  ".ico": "image/x-icon",
  ".json": "application/json",
  ".webmanifest": "application/manifest+json",
};

// ------------------------------------------------------------------- a origem

/**
 * De onde a página vem: o endereço de quem hospeda, o `location.host` que o
 * convidado tem na barra do navegador. Nenhum servidor escuta nele: o Playwright
 * atende cada pedido a esta origem com o arquivo da `ui/` (`atender`), e a
 * origem continua https, que é o que o `VideoFrame` do palco exige.
 */
const ORIGEM = "https://192.168.0.12:8384";

/**
 * A `ui/` como está. Para as cascas do navegador, a página ganha um script, o
 * primeiro do `<head>`, que põe a marca (`data-casca`): é o que a ponte do
 * navegador faz no produto (`ponte-web.js`), e o que ela deixa para quem pôs o
 * duble (ver o cabeçalho dela). Um arquivo, e não um script inline, porque a
 * CSP não deixa script inline.
 *
 * O desktop sai com a CSP do `tauri.conf.json`, como `telas.cjs`; as cascas do
 * navegador, sem CSP (o pacote da página tem a dele, e o que se fotografa aqui
 * não depende dela).
 */
async function atender(rota, casca) {
  const url = new URL(rota.request().url());
  if (url.pathname === "/__casca.js") {
    await rota.fulfill({ contentType: TIPOS[".js"], body: `document.documentElement.dataset.casca = ${JSON.stringify(casca)};\n` });
    return;
  }
  const nome = decodeURIComponent(url.pathname) === "/" ? "index.html" : decodeURIComponent(url.pathname).slice(1);
  const alvo = path.join(UI, nome);
  if (!alvo.startsWith(UI + path.sep) || !fs.existsSync(alvo) || fs.statSync(alvo).isDirectory()) {
    await rota.fulfill({ status: 404, body: "nao encontrado" });
    return;
  }
  let corpo = fs.readFileSync(alvo);
  const cabecalhos = {};
  if (nome === "index.html" && casca) {
    corpo = corpo.toString("utf8").replace("<head>", '<head>\n<script src="/__casca.js"></script>');
  } else if (!casca) {
    cabecalhos["Content-Security-Policy"] = CSP_DO_DESKTOP;
  }
  await rota.fulfill({ body: corpo, headers: cabecalhos, contentType: TIPOS[path.extname(alvo)] ?? "application/octet-stream" });
}

// --------------------------------------------------------------------- a massa

/**
 * O protocolo que a conexão negociou, lido do `seele-proto`: o retrato de
 * verdade o traz (`protocolo`), e a tela esconde o que um servidor mais velho
 * não conhece (a moderação pela mesa de texto, a câmera).
 */
const PROTOCOLO = Number(/pub const PROTOCOL_VERSION: u8 = (\d+);/.exec(
  fs.readFileSync(path.join(RAIZ, "crates/seele-proto/src/version.rs"), "utf8"))?.[1]);
if (!PROTOCOLO) throw new Error("não achei PROTOCOL_VERSION em crates/seele-proto/src/version.rs");

/** O relógio das capturas: 3/12/2026, 20:47 em Brasília, logo depois da última mensagem. */
const AGORA = Date.parse("2026-12-03T20:47:00-03:00");
const as = (hhmm) => Math.floor(Date.parse(`2026-12-03T${hhmm}:00-03:00`) / 1000);

const pessoa = (id, nickname, extra = {}) => ({
  id, nickname, speaking: false, muted: false, total_isolation: false,
  signal: 94, sync_band: "Nominal", is_self: false, ...extra,
});

/**
 * O retrato do «Clube do Vale», com os nomes do `Snapshot` do Rust. `eu` é quem
 * olha (Alex no desktop, Lia na página e no celular, como no protótipo), e
 * `naSala` diz se essa pessoa está na Sala de jogos.
 */
function clubeDoVale({ eu = "Alex", naSala = false, server = "Clube do Vale", euFalando = false } = {}) {
  const ID = { Alex: 1, Bia: 2, Ravi: 3, Teo: 4, Lia: 5 };
  const euId = ID[eu];
  const bia = pessoa(2, "Bia", { speaking: true });
  const ravi = pessoa(3, "Ravi", { signal: 81 });
  const euMesmo = pessoa(euId, eu, { is_self: true, speaking: euFalando });
  const naChamada = naSala ? [bia, ravi, euMesmo] : [bia, ravi];
  const presentes = [bia, ravi, pessoa(4, "Teo"), euMesmo];
  return {
    caminho: "RedeLocal", link: "Online", link_state: "Verified", server, protocolo: PROTOCOLO,
    icon_revision: 0, person_icons_revision: 0, me: euId, nickname: eu,
    voice_rooms: [{
      id: 1, name: "Sala de jogos", limit: 8, password_required: false, occupied_by_us: naSala,
      channel: null, people: naChamada, sync: null,
    }],
    presentes,
    channels: [{ id: 1, name: "geral", open: true }, { id: 2, name: "combinar-partidas", open: false }],
    messages_revision: 1, fora_do_ar_revision: 0,
    telemetry: {
      rtt_ms: 14.2, jitter_ms: 2.4, loss_fraction: 0.002, bitrate_bps: 64000, signal: 94, sync_band: "Nominal",
      input_level: 0.2, local_fault: false, frames_refused: 0, microfone_entrega_silencio_digital: false,
    },
    notice: null, muted: false, total_isolation: false, speaking: euFalando, voice_mode: "PushToTalk",
    audio_available: true, abertura_do_audio: naSala ? "aberto" : null,
    capture: { id: "mic", name: "Microfone interno", is_default: true },
    playback: { id: "saida", name: "Saída padrão", is_default: true },
    aparelho: "Pronto", trocas_de_aparelho: 0,
    may_manage_voice_rooms: true, may_kick: true, may_ban: true, may_remove_message: true,
    may_move_person: true, may_customise_server: true, may_delete_rooms: true,
    tela: null, transmissoes: [], ended: null,
  };
}

/** A «Oficina lunar», o segundo servidor do protótipo: vazio, só quem olha. */
function oficinaLunar() {
  const r = clubeDoVale({ server: "Oficina lunar" });
  return {
    ...r,
    voice_rooms: [{ ...r.voice_rooms[0], people: [], occupied_by_us: false }],
    presentes: [pessoa(1, "Alex", { is_self: true })],
    messages_revision: 0,
  };
}

const mensagem = (id, author, author_nickname, hhmm, body, own = false) => ({
  id, channel: 1, author, author_nickname, at_seconds: as(hhmm), body, own, edited: false, attachment: null,
});

/** A conversa do #geral do protótipo, palavra por palavra. */
function conversa(eu = "Alex") {
  const ID = { Alex: 1, Lia: 5 };
  return [
    mensagem(1, ID[eu], eu, "20:38", "Alguém achou a subida para a torre?", true),
    mensagem(2, 2, "Bia", "20:41", "Ela sai da margem esquerda do lago e sobe por dentro do pinheiral. A torre só aparece quando você chega perto."),
    mensagem(3, 2, "Bia", "20:41", "Estou lá em cima agora, mostrando a tela na Sala de jogos."),
    mensagem(4, 3, "Ravi", "20:43", "Que vista. Dá para ver as montanhas do outro lado com o sol se pondo."),
    mensagem(5, 4, "Teo", "20:44", "Eu procurava pela margem direita esse tempo todo."),
    mensagem(6, 2, "Bia", "20:46", "Quem quiser terminar junto, entra na chamada. Espero vocês na torre."),
  ];
}

const modInstalado = (id, version, enabled) => ({
  id, version, api: 6, hash: require("node:crypto").createHash("sha256").update(id).digest("hex"), client: "cliente.js",
  arquivos: [], repo: "", reach: ["texto"], server: true, tema: false, plataformas: ["app", "navegador"],
  poderes: [], maquina: false, refused: null, enabled,
});

/** O que cada comando devolve, para todas as cenas. Uma cena troca o que precisar. */
function respostasBase(extra = {}) {
  return {
    abertura: null,
    plataforma: "macos",
    apelido_local: "Alex",
    meu_retrato: null,
    versoes_instaladas: [],
    servidores_guardados: [],
    conhecidos: [],
    mods_instalados: [],
    aceite_de_mods: { aceitos: [] },
    aceites_de_mods: [],
    messages: conversa(),
    membros_fora_do_ar: [],
    estado_da_porta: { hospedando: false, aberto: true, tem_senha: false, aceita_convites: true, portaria_ligada: true, pendentes: 0, alcance: "RedeLocal" },
    pedidos_da_portaria: [],
    regras_de_previa: { limit: 4 * 1024 * 1024, types: ["image/png", "image/jpeg", "image/gif", "image/webp"] },
    pasta_de_downloads: "/tmp",
    telemetria_da_malha: null,
    volumes_locais: {},
    controles_da_voz: { supressao: 1, abertura_dbfs: -60, abertura_escolhida: false, abertura_minima_dbfs: -72, abertura_maxima_dbfs: -24 },
    permissao_de_microfone: "Permitida",
    microfones: [],
    saidas: [],
    onde_estou: "Outro",
    estou_hospedando: false,
    meu_servidor: null,
    tuneis_abertos: [],
    maquinas_aceitas: [],
    maquinas_sobras: [],
    amigos: [],
    avisos_dos_dados_locais: [],
    pacotes_no_cache: [],
    toques_agora: [],
    dominios_de_gif: [],
    limite_da_mensagem: 4000,
    // Sem conta, como o protótipo mostra: a conta é opcional.
    conta_estado: { estado: { entrou: false, email: null, url: `https://contas.${ORIGEM_DA_PAGINA}`, url_padrao: true }, troca: null, servidores: [], arquivadas: [] },
    ...extra,
  };
}

// --------------------------------------------------------------------- a ponte

/**
 * O `window.__TAURI__` da página, posto antes do primeiro script. `__cap` é o
 * estado que as cenas mexem de fora: o retrato da vista, as sessões da trilha e
 * a tabela das respostas.
 */
function ponte({ tabela, retratos, sessoes }) {
  const cap = (window.__cap = { tabela, retratos, sessoes, semResposta: new Set(), ouvintes: new Map(), chamadas: [] });
  cap.vista = () => (cap.sessoes?.find((s) => s.na_vista)?.carimbo.sessao ?? 1);
  cap.emitir = (carga, nome = "seele://event") => { for (const fn of cap.ouvintes.get(nome) ?? []) fn({ payload: carga }); };
  // **As imagens que a ponte não dá**: a tela que alguém compartilha e as
  // prévias das janelas. Desenhadas aqui, à mão, num canvas (um vale ao pôr do
  // sol, um bloco de notas, uma área de trabalho), e entregues à casca pelos
  // caminhos dela: o `pintar` do palco e o comando `previa_de_tela` (as
  // imagens da cena em `cap.previas`, pelo `id` da fonte).
  cap.pintura = (tipo, w = 1280, h = 720) => {
    const c = document.createElement("canvas");
    c.width = w; c.height = h;
    const g = c.getContext("2d");
    const vale = (x0, y0, W, H) => {
      const ceu = g.createLinearGradient(0, y0, 0, y0 + H * 0.62);
      ceu.addColorStop(0, "#3b3160"); ceu.addColorStop(0.55, "#9a6f9a"); ceu.addColorStop(1, "#f0b48a");
      g.fillStyle = ceu; g.fillRect(x0, y0, W, H);
      g.fillStyle = "#f8dc93"; g.beginPath(); g.arc(x0 + W * 0.68, y0 + H * 0.5, H * 0.13, 0, Math.PI * 2); g.fill();
      const serra = (base, alt, cor, passo, semente) => {
        g.fillStyle = cor; g.beginPath(); g.moveTo(x0, y0 + H);
        for (let x = 0; x <= W; x += passo) {
          const y = base - alt * (0.5 + 0.5 * Math.sin((x + semente) / (passo * 1.7)) * Math.cos((x * 0.37 + semente) / passo));
          g.lineTo(x0 + x, y0 + H * y);
        }
        g.lineTo(x0 + W, y0 + H); g.closePath(); g.fill();
      };
      serra(0.6, 0.22, "#7f6e98", W / 16, 11);
      serra(0.64, 0.14, "#5f5680", W / 22, 47);
      const lago = g.createLinearGradient(0, y0 + H * 0.64, 0, y0 + H * 0.8);
      lago.addColorStop(0, "#c99aa6"); lago.addColorStop(1, "#5e5b86");
      g.fillStyle = lago; g.fillRect(x0, y0 + H * 0.64, W, H * 0.16);
      g.fillStyle = "rgba(248, 220, 147, 0.35)"; g.fillRect(x0 + W * 0.6, y0 + H * 0.66, W * 0.16, H * 0.012);
      g.fillStyle = "#2d3350";
      for (let x = 0; x < W; x += W / 70) {
        const alto = H * (0.16 + 0.08 * Math.abs(Math.sin(x * 0.7)));
        g.beginPath(); g.moveTo(x0 + x, y0 + H); g.lineTo(x0 + x + W / 120, y0 + H - alto); g.lineTo(x0 + x + W / 60, y0 + H); g.fill();
      }
    };
    if (tipo === "vale") vale(0, 0, w, h);
    else if (tipo === "notas") {
      g.fillStyle = "#f4efe6"; g.fillRect(0, 0, w, h);
      g.fillStyle = "#e3dccf"; g.fillRect(0, 0, w, h * 0.12);
      g.fillStyle = "#2a2622"; g.font = `600 ${h * 0.075}px sans-serif`; g.fillText("Trilha do mirante", w * 0.07, h * 0.27);
      g.font = `${h * 0.055}px sans-serif`;
      ["1. Contornar o lago pela margem esquerda.", "2. Subir pelo pinheiral até a torre.", "3. Esperar o grupo no mirante."]
        .forEach((linha, i) => g.fillText(linha, w * 0.07, h * (0.42 + i * 0.13)));
    } else {
      g.fillStyle = "#3d4566"; g.fillRect(0, 0, w, h);
      vale(w * 0.08, h * 0.12, w * 0.5, h * 0.42);
      g.fillStyle = "#f4efe6"; g.fillRect(w * 0.5, h * 0.36, w * 0.36, h * 0.36);
      g.fillStyle = "#222634"; g.fillRect(w * 0.3, h * 0.86, w * 0.4, h * 0.08);
    }
    return c;
  };
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        cap.chamadas.push(cmd);
        switch (cmd) {
          case "snapshot": return cap.retratos[cap.vista()] ?? null;
          // Uma prévia por cartão à vista, pedida pela caixa (2.1.0).
          case "previa_de_tela": return cap.previas?.[args?.id] ?? null;
          case "sessoes": return cap.sessoes;
          case "ver_sessao": {
            for (const s of cap.sessoes ?? []) s.na_vista = s.carimbo.sessao === args.sessao;
            return { carimbo: { sessao: args.sessao, geracao: 1 }, vista: 10 + args.sessao, snapshot: cap.retratos[args.sessao] };
          }
          case "messages": return cap.vista() === 1 ? cap.tabela.messages : [];
          case "imagem_da_pessoa": return cap.tabela.imagens?.[args?.person] ?? null;
          // Um `seele://` é convite, o resto é endereço, como o duble da carga.
          // A cena que precisa de outra leitura (o convite por nome) a põe na
          // tabela, e ela vale.
          case "ler_entrada": {
            if (Object.hasOwn(cap.tabela, "ler_entrada")) return structuredClone(cap.tabela.ler_entrada);
            const texto = String(args?.texto ?? "").trim();
            return texto.startsWith("seele://") ? { Convite: texto } : { Endereco: texto };
          }
          // O catálogo do servidor (o pedido de `id` vazio): nada exigido. A
          // resposta vem pelo evento, como a do Rust.
          case "mod_request":
            if (args?.id === "") {
              setTimeout(() => cap.emitir({ ModReply: { request: args.request, part: 0, total: 1, payload: JSON.stringify({ ok: true, mods: [] }) } }), 30);
            }
            return null;
          default:
            if (Object.hasOwn(cap.tabela, cmd)) {
              const r = cap.tabela[cmd];
              return typeof r === "object" && r !== null ? structuredClone(r) : r;
            }
            cap.semResposta.add(cmd);
            return null;
        }
      },
      convertFileSrc: (p) => p,
    },
    event: {
      listen: async (nome, fn) => {
        if (!cap.ouvintes.has(nome)) cap.ouvintes.set(nome, []);
        cap.ouvintes.get(nome).push(fn);
        return () => {};
      },
      emit: async () => {},
    },
    window: {
      getCurrentWindow: () => ({
        onCloseRequested: async () => () => {}, isMaximized: async () => false, isFullscreen: async () => false,
        setFullscreen: async () => {}, minimize: async () => {}, toggleMaximize: async () => {}, listen: async () => () => {},
      }),
    },
    webviewWindow: { getCurrentWebviewWindow: () => ({ listen: async () => () => {} }) },
    dialog: { open: async () => null, save: async () => null, message: async () => {} },
    fs: { readFile: async () => new Uint8Array() },
    updater: { check: async () => null },
  };
}

const sessao = (id, nome, endereco, { naVista = false, vozAqui = false, sala = null } = {}) => ({
  carimbo: { sessao: id, geracao: 1 }, endereco, nome, na_vista: naVista, foco_de_voz: vozAqui,
  na_sala_de_voz: sala, onde: "Outro", enlace: "online", encerrada: null, nao_lidas: 0, mudou: false,
});

// ------------------------------------------------------------- os passos comuns

const espera = (aba, ms = 300) => aba.waitForTimeout(ms);

/**
 * A sessão do desktop desenhada, como as bancadas fazem: a sessão é a única
 * tela que o produto não abre sozinho sem um `connect`.
 */
async function naSessao(aba, { quem = 1 } = {}) {
  await aba.evaluate(async (quem) => {
    for (const secao of document.querySelectorAll("section.tela")) secao.hidden = true;
    document.getElementById("tela-sessao").hidden = false;
    porNaVista({ sessao: quem, geracao: 1 });
    entrarNaGeracao(1);
    desenhar(window.__cap.retratos[quem]);
    if (typeof recarregarSessoes === "function") await recarregarSessoes();
    await sincronizarMensagens(99);
  }, quem);
  await espera(aba, 500);
  // Um quadro a mais, como o laço de 500 ms do app faria.
  await aba.evaluate(() => desenhar(window.__cap.retratos[window.__cap.vista()]));
  await espera(aba, 300);
}

/** Quem hospeda: o link da porta posto, como o `atualizarPorta` faz. */
async function comoQuemHospeda(aba) {
  await aba.evaluate(() => {
    window.__cap.tabela.onde_estou = "Guardado";
    window.__cap.tabela.estou_hospedando = true;
    window.__cap.tabela.estado_da_porta = { ...window.__cap.tabela.estado_da_porta, hospedando: true };
    guardarOLinkDaPorta("seele://192.168.0.12:8383?fp=00&convite=VALE-7K4M");
  });
}

/**
 * Como no protótipo, Alex é o dono do servidor: hospeda, e por isso o painel de
 * membros traz «Convidar pessoas». Um quadro a mais redesenha a lista.
 */
async function comoDonoDoServidor(aba) {
  await comoQuemHospeda(aba);
  await aba.evaluate(() => desenhar(window.__cap.retratos[window.__cap.vista()]));
  await espera(aba, 300);
}

/** A Bia compartilhando a tela na Sala de jogos, nos nomes do `Snapshot`. */
function comATelaDaBia(r) {
  return {
    ...r,
    transmissoes: [{ tela: 1, de: 2, e_minha: false, assistida: true, espectadores: 2 }],
    tela: { tela: 1, de: 2, e_minha: false, espectadores: 2, parada: null, pedido: null },
  };
}

/** A grade da chamada à frente, pelo caminho do produto. */
async function abrirAChamada(aba) {
  await aba.evaluate(() => abrirChamada());
  await espera(aba, 500);
}

/**
 * A imagem da tela da Bia no palco. A ponte simulada não tem H.264 para o
 * decodificador: a cena abre a transmissão pelo evento de verdade
 * (`ScreenOpened`) e entrega um quadro pintado ao `pintar` do palco, que é
 * quem desenha cada quadro decodificado no produto.
 */
async function aTelaDaBia(aba) {
  await aba.evaluate(async () => {
    window.__cap.emitir({ ScreenOpened: { screen: 1, width: 1280, height: 720, source: "monitor" } });
    await new Promise((r) => setTimeout(r, 200));
    pintar(new VideoFrame(window.__cap.pintura("vale"), { timestamp: 0 }));
  });
  await espera(aba, 400);
}

/**
 * Da carga à sessão, como a página entra: o `conectar` da casca, e o aperto
 * de mão confirmado quando ele aparece (como `entrar` da bancada do celular).
 */
async function pelaPagina(aba, apelido = "Lia") {
  await aba.waitForFunction("typeof conectar === 'function'");
  await espera(aba, 400);
  await aba.evaluate((apelido) => { conectar("192.168.0.12:8383", apelido, null); }, apelido);
  await aba.waitForFunction("!document.getElementById('auth-botao').hidden || !document.getElementById('tela-sessao').hidden");
  await aba.evaluate(() => { const b = document.getElementById("auth-botao"); if (b && !b.hidden) b.click(); });
  await aba.waitForFunction("!document.getElementById('tela-sessao').hidden");
  await espera(aba, 900);
  await aba.evaluate(async () => {
    // O aviso de fone é de uma vez só, e a foto é da sessão.
    const fone = document.getElementById("aviso-fone");
    if (fone) fone.hidden = true;
    await sincronizarMensagens(99);
  });
  await espera(aba, 400);
}

/** Um toque, no centro do alvo, como a bancada do celular toca. */
async function tocar(aba, seletor) {
  await aba.locator(seletor).first().tap();
  await espera(aba, 400);
}

/**
 * A identidade da página com o link do convite do Clube do Vale aberto. A de
 * verdade (`identidadeDaPagina`) precisa do `.wasm`, que não mora na `ui/`:
 * a cena cria a identidade do produto (`criarIdentidadeDoNavegador`, da F4)
 * com os dois pontos que ela recebe trocados, como `IDENTIDADE_DO_CASO` da
 * bancada do celular: `analisar` lê o link, e `conectar` não conecta.
 */
async function comOConviteDoVale(aba) {
  await aba.evaluate(async (agora) => {
    const identidade = criarIdentidadeDoNavegador({
      analisar: () => ({ link: {
        alvo: "192.168.0.12:8383", impressao: "3cbcfb02".repeat(8), versao: "1.0",
        ate: Math.floor(agora / 1000) + 6 * 86400, hashes: ["sha-256:vale"], convite: "VALE7K4MNPQRSTVWXYZ2",
      } }),
      conectar: async () => {},
      instalado: () => true,
      agora: () => agora,
    });
    await CELULAR.ajudante("entrada").usar(identidade, { link: "https://192.168.0.12:8384/#convite-do-vale" });
  }, AGORA);
  await espera(aba, 500);
}

// ------------------------------------------- o banner do servidor (18)

/**
 * **Um banner de verdade para a captura**: o vale ao pôr do sol, em 1500 × 500
 * (o maior degrau, `reducao::DEGRAUS_DO_BANNER`), desenhado em SVG para não
 * precisar de arquivo. Entra pela resposta de `banner_do_servidor`, que no
 * produto é o `data:` que o Rust devolve.
 */
const BANNER_DO_VALE = `data:image/svg+xml;base64,${Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="1500" height="500" viewBox="0 0 1500 500">
<defs>
<linearGradient id="ceu" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2b1d4a"/><stop offset=".45" stop-color="#c2477a"/><stop offset=".8" stop-color="#f59e5b"/><stop offset="1" stop-color="#ffd59a"/></linearGradient>
<radialGradient id="sol" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="#fff4d6"/><stop offset=".6" stop-color="#ffd08a"/><stop offset="1" stop-color="#ffd08a" stop-opacity="0"/></radialGradient>
</defs>
<rect width="1500" height="500" fill="url(#ceu)"/>
<circle cx="1040" cy="300" r="150" fill="url(#sol)"/>
<path d="M0 330 L180 230 L320 300 L470 190 L640 290 L800 210 L980 300 L1150 220 L1320 290 L1500 240 L1500 500 L0 500Z" fill="#5b2f5e"/>
<path d="M0 390 L140 330 L300 380 L480 310 L650 370 L820 320 L1000 380 L1180 330 L1350 370 L1500 340 L1500 500 L0 500Z" fill="#3a2147"/>
<path d="M0 440 Q375 400 750 440 T1500 430 L1500 500 L0 500Z" fill="#1f1530"/>
<g fill="#160f24"><path d="M90 470 l30 -90 l30 90z"/><path d="M150 470 l22 -70 l22 70z"/><path d="M1290 470 l28 -84 l28 84z"/><path d="M1350 470 l20 -62 l20 62z"/></g>
</svg>`).toString("base64")}`;

/** O retrato do Clube do Vale com o banner (só a referência, como o Rust a dá). */
function comBanner(retrato) {
  return { ...retrato, banner_do_servidor: { hash: "5b".repeat(32), tipo: "Png", bytes: 412_000 } };
}

// --------------------------------------------------------------------- as cenas

const DESKTOP = { largura: 1440, altura: 900, escala: 2 };
const CELULAR = { largura: 390, altura: 844, escala: 3, casca: "celular", toque: true };
const WEB = { largura: 1440, altura: 900, escala: 2, casca: "larga" };

/** O que a página e o celular respondem: a Lia, que entrou por convite no Clube do Vale. */
function respostasDaPagina(r) {
  return respostasBase({
    apelido_local: "Lia",
    messages: conversa("Lia"),
    connect: { snapshot: r, veredito: "Known", geracao: 1, carimbo: { sessao: 1, geracao: 1 } },
    onde_estou: "Outro",
  });
}

const CENAS = {
  "desktop-boas-vindas": {
    ...DESKTOP,
    // A primeira abertura de verdade: a identidade feita pelo app e nenhum nome
    // escolhido ainda; é aí que «Começar» e «Já tenho as 24 palavras» aparecem.
    tabela: respostasBase({ apelido_local: null }),
    // A entrada, na primeira abertura: nenhum servidor guardado nem conhecido.
    levar: async (aba) => { await espera(aba, 900); },
  },

  "desktop-conversa": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await comoDonoDoServidor(aba);
    },
  },

  "desktop-chamada": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: comATelaDaBia(clubeDoVale({ naSala: true })) },
    levar: async (aba) => {
      await naSessao(aba);
      await comoDonoDoServidor(aba);
      await abrirAChamada(aba);
      await aTelaDaBia(aba);
    },
  },

  // O painel da chamada acima do nome: a voz no Clube do Vale, a vista na
  // Oficina lunar. As duas sessões estão na trilha.
  "desktop-chamada-em-outro-servidor": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: clubeDoVale({ naSala: true }), 2: oficinaLunar() },
    sessoes: [
      sessao(1, "Clube do Vale", "192.168.0.12:8383", { vozAqui: true, sala: "Sala de jogos" }),
      sessao(2, "Oficina lunar", "10.0.0.7:8383", { naVista: true }),
    ],
    levar: async (aba) => { await naSessao(aba, { quem: 2 }); },
  },

  "desktop-adicionar-servidor": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: clubeDoVale() },
    sessoes: [sessao(1, "Clube do Vale", "192.168.0.12:8383", { naVista: true })],
    levar: async (aba) => {
      await naSessao(aba);
      await aba.click("#trilha-adicionar");
      await espera(aba);
    },
  },

  "desktop-previa-convite": {
    ...DESKTOP,
    tabela: respostasBase({
      analisar_convite: { alvo: "noite.exemplo.br:8383", token: "token-do-convite", para_entrar: null },
      conhecidos: [],
    }),
    retratos: { 1: clubeDoVale() },
    sessoes: [sessao(1, "Clube do Vale", "192.168.0.12:8383", { naVista: true })],
    levar: async (aba) => {
      await naSessao(aba);
      await aba.click("#trilha-adicionar");
      await aba.click("#adicionar-convite");
      await aba.fill("#entrar-mais-campo", "seele://noite.exemplo.br:8383?convite=NJ7K");
      await aba.click("#entrar-mais-entrar");
      await espera(aba, 500);
    },
  },

  // **O convite por nome** (emenda de 03/12/2026 ao ADR 0069): a prévia diz
  // «nome → código», com a assinatura do serviço conferida pelo Rust.
  "desktop-previa-por-nome": {
    ...DESKTOP,
    tabela: respostasBase({
      ler_entrada: { NomeDoServidor: { nome: "serginho", token: "NJ7K", sala: null, versao: null } },
      resolver_nome: {
        nome: "serginho",
        codigo: "7JYFP-0GJV9-SRZ2E-1AVFY",
        convite_curto: "seele://7JYFP-0GJV9-SRZ2E-1AVFY?convite=NJ7K",
      },
      analisar_convite: { alvo: "#7JYFP-0GJV9-SRZ2E-1AVFY", token: "NJ7K", para_entrar: null },
      conhecidos: [],
    }),
    retratos: { 1: clubeDoVale() },
    sessoes: [sessao(1, "Clube do Vale", "192.168.0.12:8383", { naVista: true })],
    levar: async (aba) => {
      await naSessao(aba);
      await aba.click("#trilha-adicionar");
      await aba.click("#adicionar-convite");
      await aba.fill("#entrar-mais-campo", "seele://serginho?convite=NJ7K");
      await aba.click("#entrar-mais-entrar");
      await espera(aba, 500);
    },
  },

  // **«Na VPS do SEELE»** na tela de preparar (desenho de 03/12/2026, pedaço
  // F): desabilitada, com «Premium · em breve», enquanto o Premium não vale.
  "desktop-hospedar-vps-em-breve": {
    ...DESKTOP,
    tabela: respostasBase({
      linhas_para_hospedar: [
        { linha: "2", servidor: "2.0", apis: [7, 6], app: null, esta: true, instalada: true, tem_pacote: true, perde_conversas: false },
      ],
      regras_do_icone_do_server: { limite_bytes: 262144, lado: 512 },
      regras_da_senha_do_server: { minimo: 8, maximo_em_bytes: 128 },
      estado_do_premium: {
        premium_ligado: false, com_conta: true, servidores_na_vps: 0, chamadas_pela_vps: false,
        frota_configurada: false, pode_hospedar_na_vps: false,
      },
    }),
    levar: async (aba) => {
      await espera(aba, 600);
      await aba.evaluate(() => abrirPreparar());
      await espera(aba, 500);
    },
  },

  "desktop-menu-do-servidor": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await comoQuemHospeda(aba);
      await aba.fill("#campo-mensagem", "Vou mandar um convite");
      await aba.click("#menu-servidor-abrir");
      await espera(aba);
    },
  },

  // O banner do servidor (protocolo 18, SEELE 2.0.2): a faixa 3:1 atrás do
  // nome e da imagem, no alto da lista de canais.
  "desktop-banner": {
    ...DESKTOP,
    tabela: respostasBase({ banner_do_servidor: BANNER_DO_VALE, fala_o_banner: true }),
    retratos: { 1: comBanner(clubeDoVale()) },
    levar: async (aba) => {
      await naSessao(aba);
      await comoDonoDoServidor(aba);
      await espera(aba, 300);
    },
  },

  // O bloco «Banner» nas Configurações do servidor, ao lado da imagem.
  "desktop-banner-configuracoes": {
    ...DESKTOP,
    tabela: respostasBase({ banner_do_servidor: BANNER_DO_VALE, fala_o_banner: true }),
    retratos: { 1: comBanner(clubeDoVale()) },
    levar: async (aba) => {
      await naSessao(aba);
      await comoQuemHospeda(aba);
      await aba.click("#botao-server-sessao");
      await espera(aba, 500);
      await aba.evaluate(() => abrirSecao("secao-servidor"));
      await espera(aba, 500);
      await aba.evaluate(() => document.getElementById("server-banner-bloco").scrollIntoView({ block: "center" }));
      await espera(aba, 200);
    },
  },

  // As configurações pessoais (a engrenagem junto ao nome), na conta.
  "desktop-conta": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await aba.click("#botao-server-sessao");
      await espera(aba, 500);
      await aba.evaluate(() => abrirSecao("secao-conta"));
      await espera(aba, 500);
    },
  },

  "desktop-mods": {
    ...DESKTOP,
    // Os três MODs do protótipo, na forma de `ModInstalado` (`seele-sessao`).
    tabela: respostasBase({
      mods_instalados: [
        modInstalado("vale/enquetes", "1.2.0", true),
        modInstalado("vale/quadro-de-desenho", "0.9.1", false),
        modInstalado("vale/mesa-de-jogos", "2.0.0", true),
      ],
    }),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await comoQuemHospeda(aba);
      await aba.click("#menu-servidor-abrir");
      await aba.click("#menu-servidor-mods");
      await espera(aba, 700);
    },
  },

  "desktop-pedidos": {
    ...DESKTOP,
    tabela: respostasBase({
      pedidos_da_portaria: [{
        impressao: "9f2c8a1140de77b31c05e6f92a84db30", apelido: "Nina", segredo: "convite",
        observacao: "", bateu_em: Math.floor(AGORA / 1000) - 45, batidas: 1, decidido_em: null,
      }],
    }),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await comoQuemHospeda(aba);
      await aba.evaluate(() => {
        window.__cap.tabela.estado_da_porta = { ...window.__cap.tabela.estado_da_porta, pendentes: 1 };
      });
      await aba.click("#menu-servidor-abrir");
      await aba.click("#menu-servidor-pedidos");
      await espera(aba, 700);
    },
  },

  "desktop-convite": {
    ...DESKTOP,
    tabela: respostasBase({
      link_do_navegador: {
        link: "https://192.168.0.12:8384/#seele://192.168.0.12:8383?fp=00&convite=VALE-7K4M",
        ate: Math.floor(AGORA / 1000) + 6 * 86400, alcance: "Alcanca",
      },
      link_curto_do_convite: {
        curto: `https://${ORIGEM_DA_PAGINA}/#7K4MNPQRST`, convite_curto: "seele://7K4MNPQRST", codigo: "7K4MNPQRST",
        completo: "https://192.168.0.12:8384/#seele://192.168.0.12:8383?fp=00&convite=VALE-7K4M", sem_curto: null,
      },
      convites_do_server: [],
    }),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await comoQuemHospeda(aba);
      await aba.click("#menu-servidor-abrir");
      await aba.click("#menu-servidor-convidar");
      await espera(aba, 700);
    },
  },

  "desktop-compartilhar": {
    ...DESKTOP,
    tabela: respostasBase({
      permissao_de_tela: "Concedida",
      exclusao_do_som_da_captura: "Excluido",
      fontes_de_tela: [
        { id: 0, nome: "Monitor embutido", monitor: true, largura: 2880, altura: 1800 },
        { id: 1, nome: "Vale", monitor: false, largura: 1600, altura: 900 },
        { id: 2, nome: "Notas da trilha", monitor: false, largura: 1200, altura: 800 },
      ],
    }),
    retratos: { 1: comATelaDaBia(clubeDoVale({ naSala: true })) },
    levar: async (aba) => {
      await naSessao(aba);
      await abrirAChamada(aba);
      await aTelaDaBia(aba);
      // As prévias das janelas, que a caixa pede uma a uma (`previa_de_tela`)
      // para os cartões à vista.
      await aba.evaluate(() => {
        const previa = (tipo) => window.__cap.pintura(tipo, 480, 300).toDataURL("image/png");
        window.__cap.previas = { 0: previa("monitor"), 1: previa("vale"), 2: previa("notas") };
      });
      await aba.evaluate(() => abrirCompartilhar());
      await espera(aba, 800);
    },
  },

  // A entrada com servidores guardados: «Onde você está» com os três do
  // protótipo, na forma de `Conhecido` (o «Seus servidores» do protótipo).
  "desktop-servidores": {
    ...DESKTOP,
    tabela: respostasBase({
      conhecidos: [
        { alvo: "192.168.0.12:8383", nome: "Clube do Vale", apelido: "Alex", visto_em: Math.floor(AGORA / 1000) - 3600, icone: null },
        { alvo: "10.0.0.7:8383", nome: "Oficina lunar", apelido: "Alex", visto_em: Math.floor(AGORA / 1000) - 86400, icone: null },
        { alvo: "aula.exemplo.br:8383", nome: "Depois da aula", apelido: "Alex", visto_em: Math.floor(AGORA / 1000) - 3 * 86400, icone: null },
      ],
    }),
    levar: async (aba) => { await espera(aba, 900); },
  },

  // As 24 palavras à mostra, na Conta (o passo 3 de 4 do protótipo). A cena
  // aperta MOSTRAR AS 24 PALAVRAS; a ponte simulada responde com as palavras
  // de exemplo do protótipo, nos blocos de quatro de `conta_mostrar_frase`.
  "desktop-recuperacao": {
    ...DESKTOP,
    tabela: respostasBase({
      conta_mostrar_frase: {
        blocos: [0, 1, 2, 3, 4, 5].map((b) => ["abacate", "barco", "cidade", "dente", "escada", "farol", "girafa", "horta",
          "ilha", "janela", "lagoa", "mapa", "ninho", "ovelha", "panela", "quintal", "roda", "sapato", "tijolo", "uva",
          "vela", "xícara", "zebra", "árvore"].slice(b * 4, b * 4 + 4).map((p, i) => [b * 4 + i + 1, p])),
        posicoes: [4, 13, 22],
      },
    }),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await aba.click("#botao-server-sessao");
      await espera(aba, 500);
      await aba.evaluate(() => abrirSecao("secao-conta"));
      await espera(aba, 400);
      await aba.click("#conta-mostrar-frase");
      await espera(aba, 400);
      await aba.evaluate(() => document.getElementById("conta-frase").scrollIntoView({ block: "center" }));
      await espera(aba, 200);
    },
  },

  // A nuvem: a seção Rede (relay e nuvem da Cloudflare), aberta pelo menu do
  // servidor de quem hospeda, como as «Configurações do servidor» do protótipo.
  "desktop-nuvem": {
    ...DESKTOP,
    tabela: respostasBase(),
    retratos: { 1: clubeDoVale() },
    levar: async (aba) => {
      await naSessao(aba);
      await comoQuemHospeda(aba);
      await aba.click("#botao-server-sessao");
      await espera(aba, 500);
      await aba.evaluate(() => abrirSecao("secao-rede"));
      await espera(aba, 500);
    },
  },

  // ------------------------------------------------------------- o celular

  // A lista do servidor (canais e salas), que no celular é a aba SERVIDOR.
  "celular-canais": {
    ...CELULAR,
    tabela: respostasDaPagina(clubeDoVale({ eu: "Lia" })),
    retratos: { 1: clubeDoVale({ eu: "Lia" }) },
    levar: async (aba) => {
      await pelaPagina(aba);
      await tocar(aba, "#cel-aba-servidor");
    },
  },

  // O banner no cabeçalho da lista, no celular: o fundo da faixa de 72 px.
  "celular-banner": {
    ...CELULAR,
    tabela: respostasDaPagina(comBanner(clubeDoVale({ eu: "Lia" }))),
    retratos: { 1: comBanner(clubeDoVale({ eu: "Lia" })) },
    levar: async (aba) => {
      await aba.evaluate((uri) => { window.__cap.tabela.banner_do_servidor = uri; }, BANNER_DO_VALE);
      await pelaPagina(aba);
      await tocar(aba, "#cel-aba-servidor");
      await espera(aba, 300);
    },
  },

  "celular-conversa": {
    ...CELULAR,
    tabela: respostasDaPagina(clubeDoVale({ eu: "Lia" })),
    retratos: { 1: clubeDoVale({ eu: "Lia" }) },
    levar: async (aba) => {
      await pelaPagina(aba);
      await tocar(aba, "#cel-aba-conversa");
    },
  },

  "celular-chamada": {
    ...CELULAR,
    tabela: respostasDaPagina(comATelaDaBia(clubeDoVale({ eu: "Lia", naSala: true }))),
    retratos: { 1: comATelaDaBia(clubeDoVale({ eu: "Lia", naSala: true })) },
    levar: async (aba) => {
      await pelaPagina(aba);
      await tocar(aba, "#voz .voz-sala");
      await aTelaDaBia(aba);
    },
  },

  // A tela da Bia em tela cheia, como o visualizador do protótipo
  // (`celular-tela`): a mesma chamada da `celular-chamada`, e o toque no TELA
  // CHEIA do palco, que abre o cinema do celular (`celular-cinema.js`).
  "celular-tela": {
    ...CELULAR,
    tabela: respostasDaPagina(comATelaDaBia(clubeDoVale({ eu: "Lia", naSala: true }))),
    retratos: { 1: comATelaDaBia(clubeDoVale({ eu: "Lia", naSala: true })) },
    levar: async (aba) => {
      await pelaPagina(aba);
      await tocar(aba, "#voz .voz-sala");
      await aTelaDaBia(aba);
      await tocar(aba, "#palco-cheia");
      await espera(aba, 400);
    },
  },

  // A conversa com a chamada de pé: a faixa da voz embaixo.
  "celular-chamada-no-texto": {
    ...CELULAR,
    tabela: respostasDaPagina(clubeDoVale({ eu: "Lia", naSala: true })),
    retratos: { 1: clubeDoVale({ eu: "Lia", naSala: true }) },
    levar: async (aba) => {
      await pelaPagina(aba);
      await tocar(aba, "#cel-aba-conversa");
    },
  },

  // A «ENTRAR EM» do link do convite, antes de entrar.
  "celular-convite": {
    ...CELULAR,
    tabela: respostasBase({ apelido_local: "" }),
    levar: async (aba) => {
      await aba.waitForFunction("typeof CELULAR !== 'undefined' && typeof criarIdentidadeDoNavegador === 'function'");
      await comOConviteDoVale(aba);
    },
  },

  // ----------------------------------------------------- a página no computador

  "web-desktop-conversa": {
    ...WEB,
    tabela: respostasDaPagina(clubeDoVale({ eu: "Lia" })),
    retratos: { 1: clubeDoVale({ eu: "Lia" }) },
    levar: async (aba) => { await pelaPagina(aba); },
  },

  // A prévia do convite dentro da página aberta no computador: a mesma janela
  // de adicionar servidor (`camada-servidores.js`), com um código colado.
  "web-desktop-previa-convite": {
    ...WEB,
    tabela: {
      ...respostasDaPagina(clubeDoVale({ eu: "Lia" })),
      analisar_convite: { alvo: "trilha.exemplo.br:8383", token: "token-do-convite", para_entrar: null },
      conhecidos: [],
    },
    retratos: { 1: clubeDoVale({ eu: "Lia" }) },
    levar: async (aba) => {
      await pelaPagina(aba);
      await aba.evaluate(() => abrirEntrarEmMaisUm(null));
      await espera(aba, 300);
      await aba.click("#adicionar-convite");
      await aba.fill("#entrar-mais-campo", "seele://trilha.exemplo.br:8383?convite=TS4K");
      await aba.click("#entrar-mais-entrar");
      await espera(aba, 500);
    },
  },

  // O convite aberto numa aba do computador. Na página de verdade, a
  // identidade lê o link do fragmento e `oferecerOLinkDoNavegador`
  // (`camada-servidores.js`) abre SERVIDORES com o endereço posto, esperando o
  // CONECTAR; sob a ponte simulada não há identidade da página, e a cena faz
  // os dois passos que aquela função faz.
  "web-desktop-convite": {
    ...WEB,
    tabela: respostasBase({ apelido_local: "" }),
    levar: async (aba) => {
      await aba.waitForFunction("typeof abrirServidores === 'function'");
      await espera(aba, 400);
      await aba.evaluate(async () => {
        await abrirServidores();
        document.getElementById("servidores-endereco").value = "192.168.0.12:8383";
      });
      await espera(aba, 400);
    },
  },
};

// ------------------------------------------------------------------ a corrida

async function rodar(navegador, nome, cena) {
  const contexto = await navegador.newContext({
    viewport: { width: cena.largura, height: cena.altura },
    deviceScaleFactor: cena.escala,
    isMobile: Boolean(cena.toque),
    hasTouch: Boolean(cena.toque),
    locale: "pt-BR",
    timezoneId: "America/Sao_Paulo",
    colorScheme: "dark",
  });
  await contexto.route(`${ORIGEM}/**`, (rota) => atender(rota, cena.casca ?? null));
  // Nada sai para fora desta origem: um pedido a outra é recusado, e não feito.
  await contexto.route((url) => !url.href.startsWith(ORIGEM), (rota) => rota.abort());
  const aba = await contexto.newPage();
  await aba.clock.setFixedTime(AGORA);
  const erros = [];
  aba.on("pageerror", (e) => erros.push(String(e.message).slice(0, 200)));
  await aba.addInitScript(ponte, {
    tabela: cena.tabela,
    retratos: cena.retratos ?? {},
    sessoes: cena.sessoes ?? null,
  });
  await aba.goto(`${ORIGEM}/`);
  await espera(aba, 700);
  let falhou = null;
  try {
    await cena.levar(aba);
  } catch (falha) {
    falhou = String(falha?.message ?? falha).split("\n")[0];
  }
  const arquivo = path.join(SAIDA, `${nome}.png`);
  await aba.screenshot({ path: arquivo });
  const semResposta = await aba.evaluate(() => [...(window.__cap?.semResposta ?? [])]);
  await contexto.close();
  return { arquivo, erros: [...new Set(erros)], falhou, semResposta };
}

(async () => {
  fs.mkdirSync(SAIDA, { recursive: true });
  const navegador = await chromium().launch({ headless: true });
  let ruim = 0;
  const semResposta = new Set();
  for (const [nome, cena] of Object.entries(CENAS)) {
    if (SO && !SO.includes(nome)) continue;
    const r = await rodar(navegador, nome, cena);
    r.semResposta.forEach((c) => semResposta.add(c));
    const problemas = [...(r.falhou ? [`roteiro: ${r.falhou}`] : []), ...r.erros.map((e) => `página: ${e}`)];
    if (problemas.length) ruim += 1;
    console.log(`${problemas.length ? "!!" : "ok"} ${r.arquivo}`);
    for (const p of problemas) console.log(`   ${p}`);
  }
  if (semResposta.size) console.log(`\nresponderam null: ${[...semResposta].sort().join(", ")}`);
  await navegador.close();
  process.exit(ruim ? 1 : 0);
})().catch((falha) => {
  console.error(falha);
  process.exit(1);
});
