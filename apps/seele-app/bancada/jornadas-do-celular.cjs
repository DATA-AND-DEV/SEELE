// **As jornadas do SEELE no celular** (design-celular, fase 3).
//
//   PLAYWRIGHT=… AXE_CORE=…/axe.min.js node apps/seele-app/bancada/jornadas-do-celular.cjs [saida]
//       [--so=cena,cena] [--motor=chromium|webkit] [--medida=390x844] [--mutante=nome] [--mutantes]
//
// Spec: docs/superpowers/specs/2026-12-05-design-celular-design.md, «As oito
// jornadas» e «Fase 3». Serve a `ui/` como está (o `servir` das bancadas) e,
// para cada cena, em cada medida e motor:
//
// - confere o que a jornada promete (cada cena traz o seu `confere`, que roda
//   na página e devolve as falhas);
// - confere o que vale para toda tela: nenhum termo do glossário à vista
//   (fora de «Detalhes técnicos»), nenhuma violação do axe-core (WCAG 2.2 A e
//   AA), alvo de toque de 44 px, nada para o lado, texto de 12 px para cima e
//   nenhum erro de página;
// - tira o retrato (com `saida`), para o `depois/` ao lado do `antes/`.
//
// As medidas são as quatro do spec em retrato, a paisagem das cenas que a
// pedem, e o Android de 360×800 com a barra de três botões: 24 px da barra de
// status e 48 px da barra de navegação saem da altura (360×728 à página).
//
// `--mutante=nome` serve a `ui/` com um conserto desfeito (troca de texto na
// resposta, pela rota do Playwright: nenhum arquivo muda) e a bancada tem de
// reprovar. `--mutantes` roda todos, um processo cada, e reprova se algum
// passar. O axe-core não é dependência do repositório: o caminho do
// `axe.min.js` vem de `AXE_CORE` (ou `--axe=`), ou, como o do Playwright
// (`playwright.cjs`), da resolução normal do Node a partir deste arquivo —
// o `npm install --no-save axe-core@4.14.1` do CI e da bateria do
// `publicar.sh`.
"use strict";

const fs = require("node:fs");
const path = require("node:path");
const { spawnSync } = require("node:child_process");
const { servir, respostas, retrato, isolarEncontro } = require("./telas.cjs");
const pw = require("./playwright.cjs");

const arg = (n) => process.argv.find((a) => a.startsWith(`--${n}=`))?.slice(n.length + 3);
const saida = process.argv[2] && !process.argv[2].startsWith("--") ? path.resolve(process.argv[2]) : null;
const so = arg("so")?.split(",");
const motores = arg("motor") ? [arg("motor")] : ["chromium", "webkit"];
const caminhoDoAxe = arg("axe") || process.env.AXE_CORE || (() => {
  try {
    return require.resolve("axe-core/axe.min.js");
  } catch {
    return null;
  }
})();

const MEDIDAS = [
  { nome: "360x800", w: 360, h: 800 },
  { nome: "375x667", w: 375, h: 667 },
  { nome: "390x844", w: 390, h: 844 },
  { nome: "430x932", w: 430, h: 932 },
  { nome: "360x800-3botoes", w: 360, h: 800 - 24 - 48 },
];

// ------------------------------------------------------------ o glossário
//
// O que o usuário comum não entende (spec, «Glossário»). Vale para o texto à
// vista; o de «Detalhes técnicos» aberto não conta, que é onde o termo mora.
const TERMOS = [
  /impress[aã]o/i, /servidor cego/i, /\bchave\b/i, /[ée]poca/i, /portaria/i, /degrau/i, /retransmissor/i,
  /\brelay\b/i, /ponto de encontro/i, /c[oó]digo do servidor/i, /identidade/i, /\bhash/i, /certificado/i,
  /\btoken/i, /mods deste servidor/i, /\bping\b/i, /lat[eê]ncia/i, /jitter/i, /\bkbps\b/i, /enlace/i,
  /\bP2P\b/, /\bNAT\b/, /WebRTC/i, /webtransport/i, /\bTLS\b/, /servidor \d/i, /PushToTalk/, /telemetria/i,
  /snapshot/i, /persist[eê]ncia/i, /conex[aã]o protegida/i, /identifica[cç][aã]o do servidor/i, /\bMembros\b/,
  /continuar nesta aba/i, /vers[aã]o desta p[aá]gina/i, /cargos e permiss[oõ]es/i,
  /SemCaminho|AdmissionPending|NicknameTaken|InviteDisagrees/, /\{"/,
];
// O painel da conta é o mesmo do desktop e da frente das contas (t18z): as 24
// palavras, a recuperação e a «identidade» dele ficam como estão (RELATORIO,
// «o que ficou de fora»). Só nestas cenas, só estes termos.
const TERMOS_DA_CONTA = [/identidade/i, /\bchave\b/i];

// ------------------------------------------------------------- os moldes

const MSG = (id, autor, nome, body, extra = {}) => ({ id, channel: 1, author: autor, author_nickname: nome, at_seconds: Math.floor(Date.now() / 1000) - 600 + id * 30, body, own: autor === 1, edited: false, attachment: null, ...extra });
const PNG_1PX = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

const identidadeStub = (conectar) => `
  const identidade = criarIdentidadeDoNavegador({
    analisar: () => ({ link: { alvo: 'lia.exemplo.br:8383', impressao: 'ab'.repeat(32), versao: '2.0', vale_ate: Math.floor(Date.now()/1000) + 86400 * 5 } }),
    conectar: ${conectar},
  });
  await CELULAR.ajudante('entrada').usar(identidade, { link: 'https://seele.app/#convite' });`;
const entrarComoAlex = `document.getElementById('cel-entrada-apelido').value='Alex'; [...document.querySelectorAll('.cel-entrada-pe button')].find(b=>b.textContent==='Entrar').click();`;

const SERVIDORES = `[
  { endereco: "lia.exemplo.br:8383", nome: "Oficina da Lia", apelido: "Alex", impressao: "ab".repeat(32), versaoDoServidor: "2.0", visto: Date.now() - 86400000, podeEntrar: true },
  { endereco: "203.0.113.9:8383", nome: "Biblioteca Norte do Bairro Alto", apelido: "alex", impressao: "cd".repeat(32), versaoDoServidor: "2.0", visto: Date.now() - 600000, podeEntrar: true },
]`;
const comServidores = `const s = ${SERVIDORES};
  window.identidadeDaPagina = async () => ({ ler: () => null, abrir: async () => null, conhecidos: async () => s, entrarNoConhecido: async () => {} });
  await CELULAR.ajudante("entrada").usar({ ler: () => null, abrir: async () => null }, { conhecidos: async () => s, entrarNoConhecido: async () => {} });
  if (typeof lerOsServidoresDaEntrada === "function") await lerOsServidoresDaEntrada();
  await new Promise((r) => setTimeout(r, 400));`;

const CONVERSA = [
  MSG(1, 2, "Lia", "Cheguei. Bora jogar hoje?"),
  MSG(2, 3, "Rafa", "Bora! Entro às 21h."),
  MSG(3, 1, "Alex", "Combinado. Vou abrir a sala principal."),
  MSG(4, 2, "Lia", "Alguém tem o link do servidor de treino?"),
];
const abrirAjustes = `CELULAR.ajudante('abrirAba')('ajustes'); await new Promise(r=>setTimeout(r,400));`;
const nativo = (pode, microfone = "concedida") => `globalThis.CELULAR_NATIVO = { plataforma: "android", podeMostrarTela: ${pode},
  permissoes: async () => ({ microfone: "${microfone}" }), pedirPermissoes: async () => ({ microfone: "concedida" }), abrirAjustes: async () => { window.__abriuAjustes = true; } };
  document.documentElement.dataset.nativo = "android";`;

// Ajudantes dos `passos`: tocar num botão à vista (o primeiro que casa e está
// à vista, como um dedo acharia) e esperar.
const PASSOS_NA_PAGINA = `
  const $$clica = (s) => { const b = [...document.querySelectorAll(s)].find((e) => e.checkVisibility?.({ checkVisibilityCSS: true })); if (!b) throw new Error("nada à vista para tocar: " + s); b.click(); };
  const espera = (ms) => new Promise((r) => setTimeout(r, ms));`;

// As margens do iPhone 16 Pro Max em pé (62 pt no alto, 34 no pé), pela
// variável que o casco escreve (`--nativo-seguro-*`): o `env()` do Chromium
// da bancada é 0.
const MARGENS_DO_16_PRO_MAX = `const r = document.documentElement.style;
  r.setProperty("--nativo-seguro-topo", "62px"); r.setProperty("--nativo-seguro-pe", "34px");`;
// Um «voltar» à vista, abaixo da barra do alto, com o alvo de 44 × 44, e o
// ponto do meio dele é ele mesmo (nada por cima).
const VOLTAR_LIVRE = (seletor, barra) => `{
  const v = [...document.querySelectorAll("${seletor}")].find(vis);
  const q = v?.getBoundingClientRect();
  exige(v, "nenhum ${seletor} à vista");
  if (v) {
    exige(q.top >= ${barra} - 0.5, "${seletor} começa a " + Math.round(q.top) + " px, debaixo da barra do sistema (${barra})");
    exige(q.width >= 44 && q.height >= 44, "${seletor} tem " + Math.round(q.width) + "×" + Math.round(q.height) + ", menos que 44×44");
    const no = document.elementFromPoint(q.left + q.width / 2, q.top + q.height / 2);
    exige(no && v.contains(no), "o toque no meio de ${seletor} cai em outro elemento: " + (no?.className || no?.tagName));
  }
}`;

// Ajudantes que rodam na página, antes do `confere`.
const NA_PAGINA = `
  const vis = (e) => !!e && e.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true }) && e.getBoundingClientRect().width > 0;
  const $ = (s) => document.querySelector(s);
  const texto = (e) => (e?.textContent ?? "").replace(/\\s+/g, " ").trim();
  const falhas = [];
  const exige = (cond, frase) => { if (!cond) falhas.push(frase); };`;

// ------------------------------------------------------------- as cenas
//
// `jornada` é a do spec; `confere` roda na página e preenche `falhas`.
const CENAS = [
  // 1. Primeira vez, sem conta.
  { nome: "j1-convite", jornada: 1, web: true, paisagem: true, passos: identidadeStub("async () => new Promise(() => {})"),
    confere: `
      exige(texto($(".cel-entrada-cartao h1, .cel-entrada-cartao .cel-entrada-titulo")).startsWith("Entrar no servidor"), "o título do convite não é «Entrar no servidor»: " + texto($(".cel-entrada-cartao h1")));
      const principais = [...document.querySelectorAll(".cel-entrada-pe button")].filter((b) => vis(b) && !b.classList.contains("botao-fantasma"));
      exige(principais.length === 1, "o pé do convite tem " + principais.length + " botões principais, e não um");
      const campo = $("#cel-entrada-apelido"), pe = $(".cel-entrada-pe");
      if (innerHeight > innerWidth) exige(campo && campo.getBoundingClientRect().bottom <= pe.getBoundingClientRect().top + 1, "o campo do nome não está à vista sem rolar");
      exige([...document.querySelectorAll(".cel-entrada-link")].some((b) => texto(b) === "Entrar na conta" && vis(b)), "falta «Entrar na conta» no convite");
      exige(![...document.querySelectorAll("details.cel-entrada-detalhes")].some((d) => d.open), "«Detalhes técnicos» nasce aberto");
      exige(!/lia\\.exemplo\\.br/.test(document.body.innerText), "o endereço do servidor aparece fora de «Detalhes técnicos»");` },
  { nome: "j1-entrando", jornada: 1, web: true, passos: identidadeStub("async () => new Promise(() => {})") + entrarComoAlex,
    confere: `exige(/Entrando/.test(document.body.innerText) && !/8383/.test(document.body.innerText), "a tela de entrar não diz «Entrando…» sem o endereço");` },
  { nome: "j1-espera", jornada: 1, web: true, espera: 1500, passos: identidadeStub("async () => { throw { Refused: { reason: 'AdmissionPending' } }; }") + entrarComoAlex,
    confere: `
      exige(vis($(".cel-entrada-espera")), "a espera da aprovação não aparece");
      exige(!vis($("#cel-entrada-apelido")) && !vis($(".cel-entrada-pergunta")), "na espera, o formulário do nome continua à vista embaixo do cartão");
      // 2.0.7: a espera é a folha por cima do cartão; ela bate de novo sozinha,
      // e a única saída é SAIR DA ESPERA. Atrás dela, o cartão não tem botões.
      const botoes = [...document.querySelectorAll("#cel-entrada-folha button")].filter(vis).map(texto);
      exige(JSON.stringify(botoes) === '["Sair da espera"]', "a folha da espera não oferece só «Sair da espera»: " + JSON.stringify(botoes));
      exige(![...document.querySelectorAll(".cel-entrada-pe button")].some(vis), "atrás da folha da espera, o cartão ainda oferece botões");
      exige(/Quando o dono aprovar.*como Alex/.test(texto($(".cel-entrada-ao-aprovar"))), "a espera não diz o que acontece quando o dono aprovar");` },
  { nome: "j1-recusado", jornada: 1, web: true, espera: 1500, passos: identidadeStub("async () => { throw { SemCaminho: true }; }") + entrarComoAlex,
    confere: `
      exige(!/O motivo que ele deu:/.test(document.body.innerText), "o recusado sem frase diz «O motivo que ele deu:» sem motivo");
      exige(/Tente de novo/.test(document.body.innerText), "o recusado sem frase não diz o que fazer");` },
  { nome: "j1-apelido-em-uso", jornada: 1, web: true, espera: 1500, passos: identidadeStub("async () => { throw { Refused: { reason: 'NicknameTaken' } }; }") + entrarComoAlex,
    confere: `exige($("#cel-entrada-apelido")?.getAttribute("aria-invalid") === "true", "o campo do apelido tomado não fica marcado");` },

  // 2. Conta.
  { nome: "j2-inicio", jornada: 2, web: true, passos: comServidores,
    confere: `
      // **A conta mora em «Você»** (marco 2 da 2.0.7, «o protótipo manda»): o
      // trilho tem «Você», e a folha dele tem a linha «Conta».
      const voce = $("#cel-lugar-voce");
      exige(vis(voce) && voce.getBoundingClientRect().height >= 44, "o início não tem «Você» no trilho, com 44");
      exige(!!$('.cel-lugar-corpo[data-lugar="voce"] [data-linha="conta"]'), "a folha «Você» não tem a linha «Conta»");
      const servidores = $("#boot-servidores"), amigos = $("#boot-amigos");
      if (vis(servidores) && vis(amigos)) exige(servidores.getBoundingClientRect().top < amigos.getBoundingClientRect().top, "os amigos vêm antes dos servidores");
      for (const nome of document.querySelectorAll("#boot-servidores-lista .servidor-nome")) exige(nome.scrollWidth <= nome.clientWidth + 1 && nome.scrollHeight <= nome.clientHeight + 1, "o nome do servidor está cortado: " + texto(nome));
      exige(![...document.querySelectorAll("#boot-servidores-lista .servidor-entrar")].some(vis), "o «Abrir →» ainda divide a linha com o nome");` },
  { nome: "j2-remover-armado", jornada: 2, web: true, passos: comServidores + `document.querySelector('#boot-servidores-lista button[data-esquecer]')?.click();`, espera: 300,
    confere: `
      const botao = $("#boot-servidores-lista button[data-esquecer]");
      exige(botao && botao.dataset.celConfirmar === "sim" && texto(botao) === "Tocar para confirmar", "o primeiro toque em REMOVER não pede confirmação");
      exige(document.querySelectorAll("#boot-servidores-lista > li").length === 2, "o primeiro toque em REMOVER já tirou o servidor");` },
  // **A conta do app no alto do início** (relato do dono, 2.0.7 no iPhone:
  // «Entrar» com a conta já dentro). A ponte de verdade (`ponte-celular.js`,
  // com `data-nativo`), e a conta do app pelo `conta_estado` do duble:
  // dentro, lendo (a resposta não chega), fora, a volta de CONTA e a saída.
  { nome: "j2-inicio-app-com-conta", jornada: 2, nativo: "ios", inicio: true, contaDoApp: { entrou: true },
    confere: `
      const b = $("#cel-entrar-conta");
      // O botão de sempre continua dizendo o estado (é ele que a linha «Conta»
      // de «Você» aperta); desde o marco 2 ele não fica à vista no alto.
      exige(b && b.textContent.trim() === "Conta" && b.dataset.conta === "dentro", "com a conta do app aberta, o botão da conta não diz «Conta»: «" + b?.textContent.trim() + "» (" + b?.dataset.conta + ")");` },
  { nome: "j2-inicio-app-lendo", jornada: 2, nativo: "ios", inicio: true, contaDoApp: { entrou: true, atraso: 60000 },
    confere: `
      const b = $("#cel-entrar-conta");
      exige(b && b.dataset.conta === "lendo" && !vis(b), "com a conta ainda sendo lida, o alto do início já diz «" + texto(b) + "»");` },
  { nome: "j2-inicio-app-sem-conta", jornada: 2, nativo: "ios", inicio: true, contaDoApp: { entrou: false },
    confere: `
      const b = $("#cel-entrar-conta");
      exige(b && b.textContent.trim() === "Entrar" && b.dataset.conta === "fora", "sem a conta do app, o botão da conta não diz «Entrar»: «" + b?.textContent.trim() + "»");` },
  { nome: "j2-volta-da-conta-app", jornada: 2, conta: true, nativo: "ios", inicio: true, contaDoApp: { entrou: true }, espera: 600,
    passos: `$$clica("#cel-lugar-voce"); await espera(300); $$clica('.cel-lugar-corpo[data-lugar="voce"] [data-linha="conta"]'); await espera(700);
      window.__contaAberta = !document.getElementById("conta-aberta").hidden && !document.getElementById("painel-conta").hidden;
      $$clica(".cel-ajustes-voltar"); await espera(300); $$clica(".cel-ajustes-ao-inicio");`,
    confere: `
      exige(window.__contaAberta === true, "«Conta» no início não abriu a conta aberta");
      const b = $("#cel-entrar-conta");
      exige($("#tela-server").hidden && vis($("#cel-lugar-voce")) && b && b.textContent.trim() === "Conta", "de volta da conta ao início, o início não está à vista com a conta dentro: «" + b?.textContent.trim() + "»");` },
  { nome: "j2-sair-da-conta-app", jornada: 2, conta: true, nativo: "ios", inicio: true, contaDoApp: { entrou: true }, espera: 600,
    passos: `$$clica("#cel-lugar-voce"); await espera(300); $$clica('.cel-lugar-corpo[data-lugar="voce"] [data-linha="conta"]'); await espera(700); $$clica("#conta-sair"); await espera(500);
      $$clica(".cel-ajustes-voltar"); await espera(300); $$clica(".cel-ajustes-ao-inicio");`,
    confere: `
      const b = $("#cel-entrar-conta");
      exige(window.__contaDoApp?.entrou === false, "a cena não saiu da conta (o «Sair» não chegou ao duble)");
      exige($("#tela-server").hidden && vis($("#cel-lugar-voce")) && b && b.textContent.trim() === "Entrar" && b.dataset.conta === "fora", "depois de sair da conta, o botão da conta não volta a «Entrar»: «" + b?.textContent.trim() + "»");` },
  // **O «‹ Ajustes» de CONTA fora da barra do sistema** (relato do dono,
  // 2.0.7, iPhone 16 Pro Max: 62 pt no alto e 34 no pé). Aberta pelo início, a
  // camada é a tela inteira; dentro do servidor, mora abaixo do topo dela, e o
  // recuo não pode valer duas vezes. Cada «voltar» à vista, abaixo da barra,
  // com 44 × 44 e o toque no meio dele caindo nele.
  { nome: "j2-conta-do-inicio-margens", jornada: 2, conta: true, nativo: "ios", inicio: true, contaDoApp: { entrou: false }, espera: 600,
    passos: MARGENS_DO_16_PRO_MAX + `$$clica("#cel-lugar-voce"); await espera(300); $$clica('.cel-lugar-corpo[data-lugar="voce"] [data-linha="conta"]'); await espera(700);`,
    confere: VOLTAR_LIVRE(".cel-ajustes-voltar", 62) + `
      const titulo = [...document.querySelectorAll("#tela-server .server-titulo")].find(vis);
      exige(titulo && titulo.getBoundingClientRect().top >= 62, "o título da seção fica debaixo da barra do sistema");` },
  { nome: "j2-ajustes-do-inicio-margens", jornada: 2, nativo: "ios", inicio: true, contaDoApp: { entrou: false }, espera: 600,
    passos: MARGENS_DO_16_PRO_MAX + `$$clica("#cel-lugar-voce"); await espera(300); $$clica('.cel-lugar-corpo[data-lugar="voce"] [data-linha="ajustes"]'); await espera(500);`,
    confere: VOLTAR_LIVRE(".cel-ajustes-ao-inicio", 62) },
  { nome: "j2-conta-no-servidor-margens", jornada: 2, conta: true, nativo: "ios", contaDoApp: { entrou: true }, resposta: { messages: CONVERSA }, espera: 900,
    passos: MARGENS_DO_16_PRO_MAX + `await espera(200); CELULAR.ajudante('abrirConta')();`,
    confere: VOLTAR_LIVRE(".cel-ajustes-voltar", 62) + `
      // O topo da sessão já desconta a barra: o recuo da camada é 0 aqui.
      const recuo = getComputedStyle($("#tela-server")).paddingTop;
      exige(parseFloat(recuo) === 0, "dentro do servidor o recuo da barra vale duas vezes: a camada recua " + recuo + " abaixo do topo da sessão");` },
  { nome: "j2-conta-pelo-inicio", jornada: 2, web: true, conta: true, passos: `document.getElementById('cel-entrar-conta')?.click();`, espera: 900,
    confere: `exige(vis($("#painel-conta-web")), "«Entrar» no início não abre a conta");` },
  { nome: "j2-conta-no-servidor", jornada: 2, conta: true, resposta: { messages: CONVERSA }, passos: `CELULAR.ajudante('abrirConta')();`, espera: 900,
    confere: `
      exige(vis($("#painel-conta")), "a conta não abre de dentro do servidor");
      exige(![...document.querySelectorAll("#painel-conta p")].some((p) => vis(p) && texto(p) === "—"), "o cartão da conta mostra um «—» solto, como campo vazio");
      exige(vis($("#voz")), "abrir a conta escondeu a faixa da chamada");
      exige($(".cel-ajustes-lista li:first-child #secao-conta, .cel-ajustes-lista > li:first-child .server-secao#secao-conta") !== null, "a conta não é a primeira dos ajustes");` },

  // 3. Voz enquanto joga.
  { nome: "j3-canais", jornada: 3, retrato: { voice_rooms: [{ id: 1, name: "Sala principal", limit: 8, password_required: false, occupied_by_us: false, channel: 1, people: [], sync: null }, { id: 2, name: "Squad", limit: 4, password_required: false, occupied_by_us: false, channel: 2, people: [{ id: 2, nickname: "Lia", speaking: true, muted: false }] }] }, passos: `CELULAR.ajudante('abrirAba')('servidor'); await new Promise(r=>setTimeout(r,200)); document.querySelector("#lista-voice_rooms .cel-ramal-corpo")?.click();`,
    confere: `
      // A tela do servidor do protótipo (2.0.7, fatia B): cada sala diz «Conectar»
      // escrito, e o «Conectar mudo» está a um toque, na espiada da sala.
      const salas = [...document.querySelectorAll("#lista-voice_rooms > li")];
      exige(salas.length >= 2 && salas.every((li) => { const b = li.querySelector("button[data-voice_room]"); return vis(b) && /Conectar/.test(texto(b)) && b.getBoundingClientRect().height >= 44; }), "uma sala de voz não diz «Conectar» escrito, num alvo de 44");
      exige([...document.querySelectorAll(".cel-entrar-mudo")].some((b) => vis(b) && /Conectar mudo/.test(texto(b)) && b.getBoundingClientRect().height >= 44), "falta «Conectar mudo» escrito a um toque, na espiada da sala");` },
  // A barra «Sua chamada» (2.0.7, marco 3): recolhida, só o MUDO à vista, e a
  // seta abre os outros controles num toque; o SAIR mora num lugar só, a
  // chamada aberta. Os controles com a palavra são conferidos com ela aberta.
  { nome: "j3-barra", jornada: 3, resposta: { messages: CONVERSA },
    confere: `
      exige(vis($("#voz-mudo")) && texto($("#voz-mudo .voz-palavra")).length > 0, "o MUDO não fica à vista, com a palavra, na barra recolhida");
      const abre = $("#voz .voz-sala"); exige(vis(abre) && abre.getBoundingClientRect().height >= 44, "a barra recolhida não abre os controles num toque de 44");
      exige(!vis($("#voz-sair")), "o SAIR aparece também na barra recolhida: ele mora só na chamada aberta");` },
  { nome: "j3-doca", jornada: 3, resposta: { messages: CONVERSA }, espera: 400,
    passos: `document.querySelector("#voz .voz-sala").click();`,
    confere: `
      for (const id of ["voz-mudo", "voz-surdo", "voz-sair"]) exige(vis($("#" + id)) && texto($("#" + id + " .voz-palavra")).length > 0, "o controle " + id + " não tem a palavra à vista");
      exige(!vis($("#voz-tela")), "a TELA aparece sem o app nativo poder mostrar a tela");` },
  { nome: "j3-permissao", jornada: 3, retrato: { voice_rooms: [{ id: 1, name: "Sala principal", limit: 8, password_required: false, occupied_by_us: false, channel: 1, people: [], sync: null }] },
    passos: nativo(false, "pergunta") + `CELULAR.ajudante('abrirAba')('servidor'); await new Promise(r=>setTimeout(r,300)); document.querySelector('#lista-voice_rooms button[data-voice_room][data-dentro="nao"]')?.click();`, espera: 600,
    confere: `exige(vis($("#cel-folha-microfone")) && /pedir o microfone/.test(texto($("#cel-folha-microfone"))), "a primeira sala não explica o microfone antes do pedido do sistema");` },
  { nome: "j3-negado", jornada: 3, retrato: { voice_rooms: [{ id: 1, name: "Sala principal", limit: 8, password_required: false, occupied_by_us: false, channel: 1, people: [], sync: null }] },
    passos: nativo(false, "negada") + `CELULAR.ajudante('abrirAba')('servidor'); await new Promise(r=>setTimeout(r,300)); document.querySelector('#lista-voice_rooms button[data-voice_room][data-dentro="nao"]')?.click();`, espera: 600,
    confere: `
      const folha = $("#cel-folha-microfone");
      exige(vis(folha) && /Abrir ajustes do celular/.test(texto(folha)) && /Entrar só ouvindo/.test(texto(folha)), "o microfone bloqueado não oferece os ajustes do celular e entrar só ouvindo");` },
  { nome: "j3-cortado", jornada: 3, resposta: { messages: CONVERSA }, espera: 500,
    passos: `document.dispatchEvent(new CustomEvent('seele:celular-microfone',{detail:{estado:'cortado',motivo:'ligacao'}}));
      window.__faixaNaHora = document.getElementById('cel-mic-cortado')?.hidden === false;`,
    confere: `
      exige(window.__faixaNaHora, "a faixa do microfone cortado só aparece no quadro seguinte, e não na hora do corte");
      const faixa = $("#cel-mic-cortado");
      exige(vis(faixa) && faixa.getAttribute("role") === "alert", "o microfone cortado não aparece numa faixa de alerta");
      exige(faixa && $("#voz") && faixa.getBoundingClientRect().bottom <= $("#voz").getBoundingClientRect().top + 1, "a faixa do microfone cortado não fica acima da faixa de voz");` },
  { nome: "j3-voltou", jornada: 3, resposta: { messages: CONVERSA }, espera: 300,
    passos: `document.dispatchEvent(new CustomEvent('seele:celular-microfone',{detail:{estado:'cortado',motivo:'ligacao'}})); await new Promise(r=>setTimeout(r,200)); document.dispatchEvent(new CustomEvent('seele:celular-microfone',{detail:{estado:'devolvido'}}));`,
    confere: `
      exige(!vis($("#cel-mic-cortado")), "a faixa do microfone cortado fica depois de ele voltar");
      exige(vis($("#cel-aviso-passa")) && /microfone voltou/.test(texto($("#cel-aviso-passa"))), "não avisa que o microfone voltou");
      const cabecas = [...document.querySelectorAll("#tela-sessao .cel-topo, #tela-sessao .linha-barra")].filter(vis).map((e) => e.getBoundingClientRect().bottom);
      exige($("#cel-aviso-passa") && $("#cel-aviso-passa").getBoundingClientRect().top >= Math.max(0, ...cabecas) - 0.5, "o aviso que passa cobre o cabeçalho da conversa");` },
  { nome: "j3-voltou-do-jogo", jornada: 3, resposta: { messages: CONVERSA }, espera: 300,
    passos: `document.dispatchEvent(new CustomEvent('seele:celular-vista',{detail:{estado:'fundo'}})); document.dispatchEvent(new CustomEvent('seele:celular-vista',{detail:{estado:'frente'}}));`,
    confere: `exige(vis($("#cel-aviso-passa")) && /Você continuou em/.test(texto($("#cel-aviso-passa"))), "voltar do jogo não diz que a chamada continuou");
      const cabecas = [...document.querySelectorAll("#tela-sessao .cel-topo, #tela-sessao .linha-barra")].filter(vis).map((e) => e.getBoundingClientRect().bottom);
      exige($("#cel-aviso-passa") && $("#cel-aviso-passa").getBoundingClientRect().top >= Math.max(0, ...cabecas) - 0.5, "o aviso que passa cobre o cabeçalho da conversa");` },
  { nome: "j3-voz-no-nativo", jornada: 3, resposta: { messages: CONVERSA }, espera: 600,
    passos: nativo(false) + `localStorage.removeItem("seele.celular.voz-assentada"); window.__modos = [];
      const original = escolherModo; escolherModo = async (m) => { window.__modos.push(m); };
      CASCA.depoisDeDesenhar.forEach((f) => f(desenhado)); CASCA.depoisDeDesenhar.forEach((f) => f(desenhado));
      await new Promise((r) => setTimeout(r, 100)); escolherModo = original;`,
    confere: `
      exige(JSON.stringify(window.__modos) === '["VoiceActivated"]', "o app nativo na tecla não troca uma vez para «ao falar»: " + JSON.stringify(window.__modos));
      exige(vis($("#cel-aviso-passa")) && /liga sozinho quando você fala/.test(texto($("#cel-aviso-passa"))), "a troca para «ao falar» não diz onde mudar");` },
  { nome: "j3-queda", jornada: 3, retrato: { link: { InternalBattery: { remaining_seconds: 214, attempts: 3 } } },
    confere: `const b = $("#bateria"); exige(vis(b) && b.getBoundingClientRect().height < innerHeight / 3, "a queda de conexão cobre a tela em vez de uma faixa");` },

  // 4. Mensagens.
  { nome: "j4-folha", jornada: 4, resposta: { messages: CONVERSA }, passos: `document.querySelector('#lista-mensagens li.mensagem .corpo')?.click();`, espera: 700,
    confere: `exige([...document.querySelectorAll(".cel-folha-acoes button")].filter(vis).length >= 2, "a folha da mensagem abre sem as ações");` },

  // 5. Tela (só no nativo que pode).
  { nome: "j5-tela-no-nativo", jornada: 5, resposta: { messages: CONVERSA }, espera: 400,
    passos: nativo(true) + `document.getElementById("operador-vista").hidden = false; CASCA.depoisDeDesenhar.forEach((f) => f(desenhado)); document.querySelector("#voz .voz-sala").click();`,
    confere: `exige(vis($("#voz-tela")), "o app nativo que pode mostrar a tela não tem o botão TELA");` },

  // 6. Ajustes, perfil e aparência.
  { nome: "j6-ajustes", jornada: 6, resposta: { messages: CONVERSA }, passos: abrirAjustes, espera: 600,
    confere: `
      const primeira = $(".cel-ajustes-lista > li:first-child .server-secao");
      exige(primeira?.id === "secao-conta", "a conta não é a primeira dos ajustes: " + primeira?.id);
      const ordem = [...document.querySelectorAll(".cel-ajustes-lista button")];
      const itens = ["#secao-conta","#secao-identidade","#secao-audio","#secao-aparencia","#cel-secao-avisos",
        "#secao-servidor",".cel-cargos","#secao-mods",".cel-perfis","#cel-secao-aparelho","#cel-secao-fora",".cel-sobre"];
      const posicoes = itens.map(s => ordem.indexOf($(s)));
      exige(posicoes.every((p,i) => p >= 0 && (!i || p > posicoes[i-1])), "a ordem dos ajustes diverge do Ramal: " + posicoes);
      const focado = document.activeElement;
      exige(!focado || getComputedStyle(focado).outlineStyle === "none" || document.documentElement.dataset.celEntrada === "teclado", "o foco que a tela põe acende o anel sem teclado");` },
  { nome: "j6-audio", jornada: 6, passos: abrirAjustes + `document.getElementById('secao-audio').click();`, espera: 700,
    confere: `
      exige(!vis($("#server-contexto")), "a linha de contexto repete a faixa de voz no alto da seção");
      exige(!vis($("#tela-sessao .cel-topo-titulo")), "a seção tem dois títulos (o «Ajustes» do topo e o dela)");
      exige(!vis($("#lista-microfones")), "com um microfone só, a lista mostra o mesmo aparelho duas vezes");
      exige(!vis($("#lista-microfones")?.closest(".server-campo")), "com um microfone só, o campo vazio deixa um vão em Áudio");
      const caixa = $("#server-reducao-de-ruido"); exige(caixa && caixa.getBoundingClientRect().width >= 24, "a caixa de reduzir ruído tem menos de 24 px");` },
  { nome: "j6-avisos", jornada: 6, passos: abrirAjustes + `document.getElementById('cel-secao-avisos').click();`, espera: 700,
    confere: `
      const avisos = $("#cel-painel-avisos"), volume = $("#alertas-volume"), chave = $("#alertas-ligado");
      const grupos = [...avisos.querySelectorAll("#alertas-bloco input[data-grupo]")];
      exige(vis(avisos) && !vis($("#painel-audio")), "Avisos não abriu em sua própria seção");
      exige(vis(chave) && vis(volume) && vis($("#alertas-testar")), "faltam controles dos alertas");
      exige(grupos.length === 5 && grupos.every(vis), "faltam os cinco grupos de avisos");
      exige(vis($("#notificacoes-ligadas")), "faltou a escolha de notificações do sistema");
      if (!chave.checked) chave.click();
      volume.value = "35";
      volume.dispatchEvent(new Event("input", {bubbles:true}));
      chave.click();
      exige(volume.disabled && grupos.every(g=>g.disabled) && !$("#alertas-testar").disabled, "desligar perdeu os controles de volume");
      chave.click();
      exige(!volume.disabled && grupos.every(g=>!g.disabled) && volume.value === "35" && $("#alertas-volume-valor").textContent === "35%", "ligar de novo não repôs a escolha");` },
  { nome: "j6-aparencia", jornada: 6, passos: abrirAjustes + `document.getElementById('secao-aparencia').click();`, espera: 700,
    confere: `exige(/Cores do SEELE/.test(document.body.innerText), "a aparência não diz «Cores do SEELE»");` },
  { nome: "j6-perfil", jornada: 6, passos: abrirAjustes + `document.getElementById('secao-identidade').click();`, espera: 700,
    confere: `exige(/Seu perfil neste aparelho/.test(document.body.innerText), "a seção do perfil não diz «Seu perfil neste aparelho»");` },

  // 7. O que só dá no computador.
  { nome: "j7-so-no-computador", jornada: 7, passos: abrirAjustes + `document.getElementById('cel-secao-fora').click();`, espera: 700,
    confere: `
      const t = document.body.innerText;
      exige(/Criar um servidor seu/.test(t), "o que o celular não faz não diz «Criar um servidor seu»");
      exige(!/Remover a mensagem de outra pessoa|Moderar|Criar e renomear/.test(t), "o celular ainda manda moderar ou criar salas pelo computador");` },

  // 8. Estados.
  { nome: "j8-pessoas", jornada: 8, resposta: { messages: CONVERSA }, passos: `CELULAR.ajudante('abrirAba')('pessoas');`,
    confere: `exige(texto($("#titulo-pessoas > span:first-child")) === "Pessoas", "a tela da aba Pessoas se chama " + texto($("#titulo-pessoas > span:first-child")));` },
  { nome: "j8-fim", jornada: 8, retrato: { ended: "Kicked" },
    confere: `
      exige([...document.querySelectorAll("#tela-fim button")].some((b) => vis(b) && /Voltar ao início|Entrar de novo/.test(texto(b))), "o fim não oferece «Voltar ao início»");
      exige(!vis($("#tela-fim .fim-simbolo")) && vis($("#tela-fim .cel-fim-simbolo")) && $("#tela-fim .cel-fim-simbolo").naturalWidth > 0, "o fim mostra os dois quadrados do desktop, e não a Chama");` },
  // As margens do app nativo (t19c, Pixel 7 no emulador, 6be01b50): em pé,
  // 51,8 no alto e 24 no pé; deitado, 51,8 à esquerda, 28,2 no alto, 24 no pé.
  { nome: "j8-margens-do-app", jornada: 8, paisagem: true, resposta: { messages: CONVERSA },
    passos: `const deitado = innerWidth > innerHeight; const r = document.documentElement.style;
      r.setProperty("--nativo-seguro-topo", deitado ? "28.2px" : "51.8px"); r.setProperty("--nativo-seguro-pe", "24px");
      r.setProperty("--nativo-seguro-esq", deitado ? "51.8px" : "0px"); document.documentElement.dataset.nativo = "android";`,
    confere: `
      const deitado = innerWidth > innerHeight, alto = deitado ? 28.2 : 51.8, esq = deitado ? 51.8 : 0;
      const barra = getComputedStyle(document.documentElement, "::before");
      const trilho = document.querySelector(".cel-trilho");
      exige(barra.position === "fixed" && barra.top === "0px" && barra.pointerEvents === "none" &&
        Math.abs(parseFloat(barra.height) - alto) < 0.5, "a faixa do relógio do Android não acompanha o recuo do sistema");
      exige(trilho && barra.backgroundColor === getComputedStyle(trilho).backgroundColor &&
        barra.backgroundColor !== "rgba(0, 0, 0, 0)", "a barra do Android perdeu o fundo do trilho");
      const topo = [...document.querySelectorAll("#tela-sessao .cel-topo > *, #tela-sessao .linha-barra")].filter(vis);
      exige(topo.length && topo.every((e) => e.getBoundingClientRect().top >= alto - 0.5), "o alto da tela fica embaixo da barra de status do Android");
      // Sem as abas de baixo (2.0.7, fatia B), o pé da sessão é a barra «Sua
      // chamada», ou a coluna quando não há chamada: nada tocável embaixo da
      // barra de navegação do Android.
      const voz = $("#tela-sessao > .voz-celular");
      const conteudo = (e) => e.getBoundingClientRect().bottom - parseFloat(getComputedStyle(e).paddingBottom);
      const pe = vis(voz) ? [...voz.querySelectorAll("button")].filter(vis) : [$("#tela-sessao .paineis")];
      exige(pe.length && pe.every((e) => (vis(voz) ? e.getBoundingClientRect().bottom : conteudo(e)) <= innerHeight - 24 + 0.5), "o pé da sessão fica embaixo da barra de navegação do Android");
      exige([...document.querySelectorAll("#tela-sessao button")].filter(vis).every((b) => b.getBoundingClientRect().left >= esq - 0.5), "deitado, um botão fica embaixo do recorte da câmera");` },
];

// ------------------------------------------------------- os mutantes
//
// Cada um desfaz um conserto, na resposta servida; a bancada tem de reprovar.
const MUTANTES = {
  // 2.0.7: a senha saiu do cartão para a folha, e o ENTRAR do cartão é um só.
  "convite-dois-botoes": { arquivo: "celular-entrada.js", de: `      acoes.push(botaoEntrar = botao(f.entrar, iniciar));
      acoes.push(botao(f.agoraNao, sair, "botao-fantasma"));
    } else if (podeEntrar) {`, para: `      acoes.push(botaoEntrar = botao(f.entrar, iniciar));
      acoes.push(botao(f.agoraNao, sair, "botao"));
    } else if (podeEntrar) {`, so: "j1-convite" },
  "espera-com-formulario": { arquivo: "celular-entrada.js", de: "campo && !naPortaria && [", para: "campo && [", so: "j1-espera" },
  "conta-traco": { arquivo: "celular-ajustes.js", de: `const vazio = ["", "—"].includes(estadoDaConta.textContent.trim());`, para: "const vazio = false;", so: "j2-conta-no-servidor" },
  "aviso-no-topo": { arquivo: "celular-microfone.js", de: "    alturaDoAviso();\n", para: "", so: "j3-voltou" },
  "fim-quadrados": { arquivo: "celular-sessao.css", de: `#tela-fim .fim-simbolo {
  display: none;`, para: `#tela-fim .fim-simbolo {
  display: block;`, so: "j8-fim" },
  "relogio-sem-fundo": { arquivo: "celular-ramal.css", de: ':root[data-casca="celular"][data-nativo="android"]::before', para: ':root[data-casca="celular"][data-nativo="inexistente"]::before', so: "j8-margens-do-app" },
  "margens-so-env": { arquivo: "celular-base.css", de: "--cel-seguro-topo: max(env(safe-area-inset-top, 0px), var(--nativo-seguro-topo, 0px));", para: "--cel-seguro-topo: env(safe-area-inset-top, 0px);", so: "j8-margens-do-app" },
  "recusado-sem-caminho": { arquivo: "celular-entrada.js", de: "return PALAVRAS.desfechos.recusadoSemFrase;", para: "return PALAVRAS.desfechos.recusado;", so: "j1-recusado" },
  "sem-voce-no-trilho": { arquivo: "celular-trilho.js", de: "lugarDoInicio, lugaresDosServidores, lugarNovo, h(\"span\", { class: \"cel-lugar-respiro\" }), lugarAmigos, lugarVoce);", para: "lugarDoInicio, lugaresDosServidores, lugarNovo, h(\"span\", { class: \"cel-lugar-respiro\" }), lugarAmigos);", so: "j2-inicio" },
  // O defeito do iPhone da 2.0.7: o app lia a conta da página, e não a dele.
  "conta-da-pagina-no-app": { arquivo: "celular-ajustes.js", de: `const lerNoApp = globalThis.CELULAR_NATIVO?.contaAberta;`, para: "const lerNoApp = null;", so: "j2-inicio-app-com-conta" },
  // («entrar-enquanto-le» saiu no marco 2 da 2.0.7: o botão da conta não fica
  // mais à vista no alto do início, e não há o que piscar enquanto ela é lida.)
  "conta-nao-rele-ao-sair": { arquivo: "celular-ajustes.js", de: `document.addEventListener("seele:servidores-da-conta", desenharEntrarNaConta);`, para: "", so: "j2-sair-da-conta-app" },
  "ajustes-sem-recuo": { arquivo: "celular-sessao.css", de: "padding: max(0px, calc(var(--cel-seguro-topo) - var(--cel-ajustes-topo, 0px))) 0 max(0px, calc(var(--cel-seguro-pe) - var(--cel-ajustes-pe, 0px)));", para: "padding: 0;", so: "j2-conta-do-inicio-margens" },
  "recuo-dobrado": { arquivo: "celular-sessao.css", de: "padding: max(0px, calc(var(--cel-seguro-topo) - var(--cel-ajustes-topo, 0px))) 0 max(0px, calc(var(--cel-seguro-pe) - var(--cel-ajustes-pe, 0px)));", para: "padding: var(--cel-seguro-topo) 0 0;", so: "j2-conta-no-servidor-margens" },
  "remover-de-uma-vez": { arquivo: "celular-entrada.js", de: `if (!esquecer || esquecer.dataset.celConfirmar === "sim") return;`, para: "return;", so: "j2-remover-armado" },
  "microfone-cortado-calado": { arquivo: "celular-microfone.js", de: "porOEscondido(faixa, !naSala);", para: "porOEscondido(faixa, true);", so: "j3-cortado" },
  "sem-folha-da-permissao": { arquivo: "celular-microfone.js", de: `if (estado === "concedida") entrarDeVerdade(botao);`, para: "entrarDeVerdade(botao);", so: "j3-permissao" },
  "tela-sempre": { arquivo: "celular-voz.js", de: "globalThis.CELULAR_NATIVO?.podeMostrarTela === true && aqui", para: "aqui", so: "j3-doca" },
  "nativo-na-tecla": { arquivo: "celular-voz.js", de: "    assentarAVozNoNativo(snapshot.voice_mode);\n", para: "", so: "j3-voz-no-nativo" },
  "anel-programatico": { arquivo: "celular-base.css", de: "outline: none !important;", para: "outline-color: currentColor;", so: "j6-ajustes" },
  "contexto-repetido": { arquivo: "celular-sessao.css", de: `#tela-server #server-contexto {
  display: none;`, para: `#tela-server #server-contexto {
  display: block;`, so: "j6-audio" },
  "glossario-mods": { arquivo: "frases.js", de: `modsDesteServidor: "Jogos e ferramentas (mods)"`, para: `modsDesteServidor: "Mods deste servidor"`, so: "j6-ajustes" },
  // Na chamada do Ramal, a legenda visível é a de cada controle de voz.
  // A pastilha da sessão anterior não aparece mais nesta cena.
  "letra-de-11": { arquivo: "celular-ramal.css", de: `.voz-nucleo[data-sub]::after {
  order: 2;
  font-size: calc(12px * var(--cel-escala));`, para: `.voz-nucleo[data-sub]::after {
  order: 2;
  font-size: calc(11px * var(--cel-escala));`, so: "j3-doca" },
  "membros": { arquivo: "celular-pessoas.js", de: "if (cartela) cartela.textContent = FRASES_DO_CELULAR.voz.abas.pessoas;", para: "void cartela;", so: "j8-pessoas" },
};

// ------------------------------------------------------- o que vale sempre

async function medirSempre(aba, cena) {
  return aba.evaluate(({ termos, daConta }) => {
    const vis = (e) => {
      if (!e.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true })) return false;
      const r = e.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && !e.closest("[inert]");
    };
    const nomeDe = (e) => (e.getAttribute("aria-label") || e.textContent || e.id || e.tagName).trim().replace(/\s+/g, " ").slice(0, 40);
    const W = innerWidth, H = innerHeight;
    const falhas = [];
    // Alvos de toque: 44 px; o controle deslizante, 24 de altura (o polegar).
    for (const e of document.querySelectorAll("button, a[href], input:not([type=hidden]), select, textarea, summary, [role=button], [role=tab]")) {
      if (!vis(e)) continue;
      const r = e.getBoundingClientRect();
      if (r.bottom < 0 || r.top > H) continue;
      if (e.type === "range") { if (r.height < 24) falhas.push(`alvo pequeno: ${nomeDe(e)} ${Math.round(r.width)}×${Math.round(r.height)}`); continue; }
      // A caixa de marcar conta pela linha do rótulo, que é o alvo dela.
      const alvo = e.type === "checkbox" && e.closest("label") ? e.closest("label").getBoundingClientRect() : r;
      if (e.type === "checkbox" && (r.width < 24 || r.height < 24)) falhas.push(`caixa pequena: ${nomeDe(e.closest("label") ?? e)} ${Math.round(r.width)}×${Math.round(r.height)}`);
      if (alvo.width < 43.5 || alvo.height < 43.5) falhas.push(`alvo pequeno: ${nomeDe(e)} ${Math.round(alvo.width)}×${Math.round(alvo.height)}`);
      if (r.right > W + 1 || r.left < -1) falhas.push(`fora da tela: ${nomeDe(e)}`);
    }
    if (document.documentElement.scrollWidth > W + 1) falhas.push(`a página anda para o lado: ${document.documentElement.scrollWidth}px`);
    // O texto à vista, sem o de «Detalhes técnicos» aberto.
    let visto = document.body.innerText;
    for (const d of document.querySelectorAll("details[open]")) {
      const resumo = d.querySelector("summary")?.innerText ?? "";
      const dentro = d.innerText.replace(resumo, "");
      if (dentro.trim()) visto = visto.split(dentro.trim()).join(" ");
    }
    for (const fonte of termos) {
      const t = new RegExp(fonte.s, fonte.f);
      if (daConta.some((c) => c.s === fonte.s)) continue;
      const m = visto.match(t);
      if (m) falhas.push(`termo do glossário à vista: «${m[0]}»`);
    }
    // Texto de uso corrente de 12 px para cima. Fora: o que é desenho
    // (`aria-hidden`) e o rótulo só para leitor de tela (letra 0 ou recortado).
    for (const e of document.querySelectorAll("body *")) {
      if (![...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
      if (!vis(e) || e.closest("[aria-hidden=true]")) continue;
      const cs = getComputedStyle(e);
      const fs = parseFloat(cs.fontSize);
      if (fs === 0 || cs.clipPath === "inset(50%)" || cs.clip === "rect(0px, 0px, 0px, 0px)") continue;
      if (fs < 12) falhas.push(`letra de ${fs}px: «${e.textContent.trim().slice(0, 24)}»`);
    }
    return [...new Set(falhas)];
  }, {
    termos: TERMOS.map((t) => ({ s: t.source, f: t.flags })),
    daConta: (cena.conta ? TERMOS_DA_CONTA : []).map((t) => ({ s: t.source, f: t.flags })),
  });
}

async function axeNa(aba, fonteDoAxe) {
  // Pelo `evaluate`, e não por `<script>`: a CSP do produto (`script-src
  // 'self'`) recusa o script em linha, como deve.
  await aba.evaluate(fonteDoAxe);
  return aba.evaluate(async () => {
    const r = await axe.run(document, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] } });
    return r.violations.map((v) => `axe ${v.id}: ${v.nodes.length} · ${v.nodes.slice(0, 4).map((n) => n.target.join(" ")).join(" | ")}`);
  });
}

// ------------------------------------------------------------- o laço

async function rodar() {
  if (!caminhoDoAxe || !fs.existsSync(caminhoDoAxe)) {
    console.error("uso: AXE_CORE=<caminho do axe.min.js> PLAYWRIGHT=<playwright> node jornadas-do-celular.cjs [saida] [--so=] [--motor=] [--medida=] [--mutante=] [--mutantes]");
    console.error("sem o AXE_CORE: «npm install --no-save axe-core@4.14.1» na raiz do repositório (a versão do ci.yml)");
    process.exit(2);
  }
  const fonteDoAxe = fs.readFileSync(caminhoDoAxe, "utf8");
  const mutante = arg("mutante") ? MUTANTES[arg("mutante")] : null;
  if (arg("mutante") && !mutante) throw new Error(`mutante desconhecido: ${arg("mutante")}`);
  const medidas = arg("medida") ? MEDIDAS.filter((m) => m.nome === arg("medida")) : MEDIDAS;
  if (saida) fs.mkdirSync(saida, { recursive: true });

  const servidor = servir();
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${servidor.address().port}/`;
  const reprovadas = [];
  let medidasFeitas = 0;
  let mutanteAplicado = false;
  try {
    for (const motor of motores) {
      const navegador = await pw[motor]().launch({ headless: true });
      try {
        for (const cena of CENAS.filter((c) => (!so || so.includes(c.nome)) && (!mutante || !mutante.so || mutante.so === c.nome))) {
          const vistas = [];
          for (const m of medidas) {
            vistas.push({ ...m, orient: "retrato" });
            if (cena.paisagem && !m.nome.includes("3botoes")) vistas.push({ nome: `${m.h}x${m.w}-paisagem`, w: m.h, h: m.w, orient: "paisagem" });
          }
          for (const v of vistas) {
            const contexto = await navegador.newContext({ viewport: { width: v.w, height: v.h }, isMobile: true, hasTouch: true, deviceScaleFactor: 2, serviceWorkers: "block" });
            const aba = await contexto.newPage();
            const erros = [];
            await isolarEncontro(contexto, new URL(url).origin, erros);
            aba.on("pageerror", (e) => erros.push(`erro de página: ${String(e.message).slice(0, 160)}`));
            aba.on("console", (c) => {
              // O wasm da voz não é compilado pela bancada, e o WebKit recusa o
              // <style> que o retrato do Playwright injeta (CSP `style-src 'self'`).
              if (c.type() === "error" && !/seele_web\.wasm|404|Refused to apply/.test(c.text())) erros.push(`console: ${c.text().slice(0, 160)}`);
            });
            if (mutante) {
              await contexto.route((u) => new URL(u).pathname.endsWith(`/${mutante.arquivo}`), async (rota) => {
                const resposta = await rota.fetch();
                const corpo = await resposta.text();
                if (!corpo.includes(mutante.de)) throw new Error(`o mutante não achou o trecho em ${mutante.arquivo}`);
                mutanteAplicado = true;
                await rota.fulfill({ response: resposta, body: corpo.replace(mutante.de, mutante.para) });
              });
            }
            const falhas = [];
            try {
              if (cena.web) {
                await aba.addInitScript(() => { try { localStorage.setItem("seele.casca", "celular"); } catch {} });
              } else {
                const t = respostas({ microfones: [{ id: "mic", name: "Microfone interno", is_default: true }], saidas: [{ id: "saida", name: "Saída padrão", is_default: true }], ...(cena.resposta ?? {}) });
                const foto = retrato(cena.retrato ?? {});
                t.snapshot = foto;
                t.ler_anexo = PNG_1PX;
                await aba.addInitScript(({ tabela, foto, nativo, conta }) => {
                  window.__retrato = foto;
                  new MutationObserver((_, o) => {
                    if (!document.documentElement) return;
                    document.documentElement.dataset.casca = "celular";
                    // O app nativo: a marca que o Rust põe antes da primeira pintura.
                    if (nativo) document.documentElement.dataset.nativo = nativo;
                    o.disconnect();
                  }).observe(document, { childList: true });
                  // A conta do app (`contaDoApp`): o `conta_estado` responde o
                  // que ela é agora (depois de `atraso` ms, se houver), e o
                  // `conta_sair` a fecha, como o Rust.
                  const viva = conta ? { entrou: conta.entrou } : null;
                  window.__contaDoApp = viva;
                  const telaDaConta = () => ({ estado: { url: "https://contas.exemplo", url_padrao: true, email: viva.entrou ? "teste@exemplo.com" : null, entrou: viva.entrou, aparelho: "iPhone de teste", codigo: viva.entrou ? "AAAA" : null, sincronizado_em: null }, arquivadas: [], servidores: [], troca: null });
                  window.__TAURI__ = { core: { invoke: async (cmd) => {
                    if (viva && cmd === "conta_estado") {
                      if (conta.atraso) await new Promise((r) => setTimeout(r, conta.atraso));
                      return telaDaConta();
                    }
                    if (viva && cmd === "conta_sair") { viva.entrou = false; return telaDaConta(); }
                    return Object.hasOwn(tabela, cmd) ? structuredClone(tabela[cmd]) : null;
                  } },
                    event: { listen: async () => () => {} },
                    window: { getCurrentWindow: () => ({ onCloseRequested: () => {}, isMaximized: async () => false }) } };
                }, { tabela: t, foto, nativo: cena.nativo ?? null, conta: cena.contaDoApp ?? null });
              }
              await aba.goto(url, { waitUntil: "domcontentloaded", timeout: 15000 });
              await aba.waitForTimeout(900);
              if (!cena.web && !cena.inicio) {
                await aba.evaluate(`for (const s of document.querySelectorAll("section.tela")) s.hidden = true;
                  document.getElementById("tela-sessao").hidden = false; window.desenhar(window.__retrato);
                  if (typeof sincronizarMensagens === "function") sincronizarMensagens(99);`);
                await aba.waitForTimeout(500);
              } else {
                // Também no início do app (`inicio`): a entrada desenhada.
                await aba.waitForFunction(() => typeof CELULAR !== "undefined" && CELULAR.ajudante("entrada"), null, { timeout: 8000 });
              }
              if (cena.passos) await aba.evaluate(`(async () => { ${PASSOS_NA_PAGINA} ${cena.passos} })()`);
              await aba.waitForTimeout(cena.espera ?? 700);
              if (cena.confere) falhas.push(...await aba.evaluate(`(() => { ${NA_PAGINA} ${cena.confere}; return falhas; })()`));
              // `--mostrar=<seletor>`: o HTML do nó, para investigar uma reprovação.
              if (arg("mostrar")) console.log(await aba.evaluate((s) => [...document.querySelectorAll(s)].map((e) => e.outerHTML.slice(0, 600)).join("\n"), arg("mostrar")));
              falhas.push(...await medirSempre(aba, cena));
              falhas.push(...await axeNa(aba, fonteDoAxe));
              if (saida) await aba.screenshot({ path: path.join(saida, `${cena.nome}__${v.nome}__${motor}.png`), caret: "initial" });
            } catch (e) {
              falhas.push(`falha de execução: ${String(e.message).split("\n")[0].slice(0, 200)}`);
            } finally {
              await contexto.close().catch(() => {});
            }
            falhas.push(...new Set(erros));
            medidasFeitas++;
            const rotulo = `${motor} ${cena.nome} ${v.nome}`;
            if (falhas.length) {
              reprovadas.push({ rotulo, falhas });
              console.log(`${rotulo}: REPROVA\n  ${falhas.slice(0, 12).join("\n  ")}`);
            } else if (!mutante) {
              console.log(`${rotulo}: ok`);
            }
          }
        }
      } finally {
        await navegador.close();
      }
    }
  } finally {
    servidor.close();
  }
  if (mutante && !mutanteAplicado) throw new Error("o mutante não foi aplicado: a cena dele não pediu o arquivo");
  console.log(`\n${medidasFeitas} medidas, ${reprovadas.length} reprovadas${saida ? ` → ${saida}` : ""}`);
  if (reprovadas.length) process.exitCode = 1;
}

function rodarOsMutantes() {
  const sobreviventes = [];
  for (const nome of Object.keys(MUTANTES)) {
    const r = spawnSync(process.execPath, [__filename, `--mutante=${nome}`, "--motor=chromium", "--medida=390x844", ...(caminhoDoAxe ? [`--axe=${caminhoDoAxe}`] : [])], { encoding: "utf8", env: process.env });
    const morreu = r.status === 1 && /REPROVA/.test(r.stdout);
    console.log(`mutante ${nome}: ${morreu ? "reprovado (bom)" : `SOBREVIVEU (status ${r.status})`}`);
    if (!morreu) sobreviventes.push(`${nome}\n${(r.stdout + r.stderr).split("\n").slice(-6).join("\n")}`);
  }
  console.log(`\n${Object.keys(MUTANTES).length} mutantes, ${sobreviventes.length} sobreviventes`);
  if (sobreviventes.length) {
    console.log(sobreviventes.join("\n---\n"));
    process.exitCode = 1;
  }
}

if (process.argv.includes("--mutantes")) rodarOsMutantes();
else rodar().catch((e) => { console.error(e); process.exitCode = 1; });
