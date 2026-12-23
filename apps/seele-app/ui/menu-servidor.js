// O menu do nome do servidor (Interface 2.0, protótipo aprovado `ServerMenu.tsx`).
//
// # Configurações num lugar só, com duas portas
//
// A camada `#tela-server` misturava o que é desta máquina e o que é do servidor
// numa coluna só, e havia mais de um caminho para cada metade. O protótipo
// separa pelas duas perguntas que a pessoa faz:
//
// - **«o meu»** — microfone, câmera, identidade, conta, aparência, atalhos,
//   rede: a engrenagem junto ao nome dela, embaixo à esquerda
//   (`#botao-server-sessao`, porta `pessoal`);
// - **«o deste servidor»** — convidar, pedidos para entrar, cargos, moderação,
//   os MODs dele, nome e imagem, sair: este menu, no nome do servidor, no alto
//   da coluna de canais (porta `servidor`).
//
// Nenhum item aqui faz nada novo: cada um chama o que já existe (`abrirServer`
// com a porta, `abrirSecao`, `abrirPortaria`, `abrirCargos`, `abrirModeracao`, `abrirBanidos`,
// `abrirServidores`, `sairDoServidorParaAEntrada`). E cada um só aparece para
// quem pode usá-lo, pela mesma regra que já esconde a seção correspondente na
// configuração — o menu lê o `hidden` dela, em vez de ter uma segunda regra.
//
// # O que ele não decide
//
// Quem pode o quê. Isso é do servidor e do retrato; o menu só reflete.

"use strict";

/** Para onde o teclado volta quando o menu fecha sem escolher nada. */
let focoAntesDoMenuDoServidor = null;

/**
 * O retrato do último quadro (`desenharCabecaDoServidor` o entrega). As
 * permissões que só a configuração desenha (NOME E IMAGEM, CARGOS) são lidas
 * dele, e não do `hidden` das seções: aquelas só se atualizam com a camada
 * aberta, e o menu mostraria a permissão de quando ela abriu pela última vez.
 */
let retratoDoMenuDoServidor = null;

/** Se este aparelho guarda a senha deste servidor: perguntado a cada abertura. */
let haSenhaGuardada = false;

/** O que o item da senha diz: a oferta, ou como o último pedido acabou. */
let desfechoDaSenha = "senha";

/** Pergunta se há senha guardada deste servidor; `depois` só se houver. */
function perguntarDaSenhaGuardada(depois) {
  haSenhaGuardada = false;
  desfechoDaSenha = "senha";
  invoke("senha_guardada").catch(() => false).then((sim) => {
    haSenhaGuardada = sim === true;
    if (haSenhaGuardada) depois();
  });
}

/** Quem hospeda: o link da porta posto (`camada-portaria.js` mostra A PORTA). */
const hospedaEsteServidor = () => !$("secao-porta-item").hidden;
const podePersonalizarOServidor = () => retratoDoMenuDoServidor?.may_customise_server === true;
/**
 * Um servidor cego (ADR 0076, `snapshot.cego`): o convite dele tem de levar a
 * chave, e quem o cria é quem tem `AdministerServer` (`may_customise_server`),
 * que numa VPS não hospeda. O link de A PORTA não leva a chave.
 */
const esteServidorECego = () => Boolean(retratoDoMenuDoServidor?.cego) && typeof abrirConviteCego === "function";

/** Os itens, com o texto, quem os mostra e o que fazem. */
const ITENS_DO_MENU_DO_SERVIDOR = [
  {
    id: "menu-servidor-configuracoes",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.configuracoes,
    // Só com uma seção que é só do servidor à vista: A PORTA (quem hospeda) ou
    // NOME E IMAGEM (quem pode personalizar). MODS sozinho não basta: ele também
    // é da porta pessoal.
    mostra: () => hospedaEsteServidor() || podePersonalizarOServidor(),
    fazer: () => abrirServer("tela-sessao", "servidor"),
  },
  {
    id: "menu-servidor-convidar",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.convidar,
    // Num servidor comum, o link do servidor mora em A PORTA, que só existe
    // para quem hospeda. Num cego, o convite é o «Convidar com a chave» do
    // selo, para quem pode convidar, hospedando ou não — e nunca A PORTA.
    mostra: () => (esteServidorECego() ? podePersonalizarOServidor() || hospedaEsteServidor() : hospedaEsteServidor()),
    // A seção logo depois de a camada abrir na porta (sem esperar a lista de
    // aparelhos): `abrirServer` reabre a que estiver marcada quando terminar.
    fazer: () => {
      if (esteServidorECego()) return abrirConviteCego();
      const abrindo = abrirServer("tela-sessao", "servidor");
      abrirSecao("secao-porta");
      return abrindo;
    },
  },
  {
    id: "menu-servidor-pedidos",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.pedidos,
    mostra: () => hospedaEsteServidor() && typeof abrirPortaria === "function",
    fazer: () => abrirPortaria(),
  },
  {
    id: "menu-servidor-cargos",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.cargos,
    // Os cargos são de um servidor: com uma sessão desenhada (a regra de `desenharServidor`).
    mostra: () => retratoDoMenuDoServidor !== null && typeof abrirCargos === "function",
    fazer: () => CASCA.modaisDoServidor ? CASCA.modaisDoServidor.ajustes.abrirCargos() : abrirCargos({}),
  },
  {
    id: "menu-servidor-moderacao",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.moderacao,
    // A caixa de escolher quem e o que fazer (expulsar, banir, mover), a do
    // `Moderação` do protótipo; só para quem tem algum desses verbos.
    mostra: () => typeof abrirModeracao === "function" && podeModerarPersonos(retratoDoMenuDoServidor),
    fazer: () => abrirModeracao(null),
  },
  {
    id: "menu-servidor-banidos",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.banidos,
    // A lista dos banidos com o retirar banimento: só para quem pode banir, num
    // servidor que a conhece (a regra de `podeVerBanidos`, em `camada-moderar.js`).
    // Até a interface 2.0 a porta morava no pé do painel de pessoas.
    mostra: () => typeof abrirBanidos === "function" && podeVerBanidos(retratoDoMenuDoServidor),
    fazer: () => abrirBanidos(),
  },
  {
    id: "menu-servidor-mods",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.mods,
    // Os MODs que o servidor exige são de quem o hospeda.
    mostra: () => hospedaEsteServidor() && !$("secao-mods")?.hidden,
    fazer: () => {
      if (CASCA.modaisDoServidor) return CASCA.modaisDoServidor.mods();
      const abrindo = abrirServer("tela-sessao", "servidor");
      abrirSecao("secao-mods");
      return abrindo;
    },
  },
  {
    id: "menu-servidor-meus",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.meus,
    mostra: () => !CASCA.modaisDoServidor && typeof abrirServidores === "function",
    fazer: () => abrirServidores($("menu-servidor-abrir")),
  },
  {
    id: "menu-servidor-senha",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR[desfechoDaSenha],
    // Só com uma senha guardada neste aparelho para este servidor. O menu fica
    // aberto, e o próprio item diz se ela foi mesmo apagada.
    fica: true,
    mostra: () => haSenhaGuardada,
    fazer: async () => {
      if (desfechoDaSenha === "senhaEsquecida") return;
      const esqueceu = await invoke("esquecer_senha_guardada").catch(() => false);
      desfechoDaSenha = esqueceu === true ? "senhaEsquecida" : "senhaNaoEsquecida";
      desenharOMenuDoServidor();
      anunciar(FRASES_DO_MENU_DO_SERVIDOR[desfechoDaSenha]);
    },
  },
  {
    id: "menu-servidor-sair",
    texto: () => FRASES_DO_MENU_DO_SERVIDOR.sair,
    // O mesmo SAIR DO SERVIDOR do operador fora de sala: não pergunta (ver
    // `operador-sair`, em `tela-chamada.js`).
    mostra: () => true,
    fazer: () => sairDoServidorParaAEntrada(),
  },
];

/**
 * O nome acessível do botão, com o nome do servidor dentro; com um retrato, o
 * guarda e redesenha os itens se o menu estiver aberto.
 */
function rotularOMenuDoServidor(snapshot) {
  if (snapshot !== undefined) {
    retratoDoMenuDoServidor = snapshot ?? null;
    if (!$("menu-servidor").hidden) desenharOMenuDoServidor();
  }
  const nome = $("canais-servidor-nome")?.textContent.trim() ?? "";
  const rotulo = FRASES_DO_MENU_DO_SERVIDOR.abrir(nome);
  const botao = $("menu-servidor-abrir");
  if (botao.getAttribute("aria-label") !== rotulo) botao.setAttribute("aria-label", rotulo);
}

/** Os itens que esta pessoa pode usar agora, escritos e à vista. */
function desenharOMenuDoServidor() {
  for (const item of ITENS_DO_MENU_DO_SERVIDOR) {
    const botao = $(item.id);
    // O texto no `<span>` dele: o ícone do protótipo, ao lado, é da marcação.
    porOTexto(botao.querySelector(".menu-servidor-texto"), item.texto());
    let mostra = false;
    try {
      mostra = item.mostra();
    } catch {
      mostra = false;
    }
    porOEscondido(botao, !mostra);
  }
}

function itensVisiveisDoMenu() {
  return [...$("menu-servidor").querySelectorAll(".menu-servidor-item")].filter((botao) => !botao.hidden);
}

function abrirOMenuDoServidor() {
  perguntarDaSenhaGuardada(() => {
    if (!$("menu-servidor").hidden) desenharOMenuDoServidor();
  });
  focoAntesDoMenuDoServidor = CASCA.modaisDoServidor ? $("menu-servidor-abrir") : document.activeElement;
  rotularOMenuDoServidor();
  desenharOMenuDoServidor();
  $("menu-servidor").hidden = false;
  $("menu-servidor-abrir").setAttribute("aria-expanded", "true");
  itensVisiveisDoMenu()[0]?.focus();
}

function fecharOMenuDoServidor(devolverOFoco = true) {
  if ($("menu-servidor").hidden) return;
  $("menu-servidor").hidden = true;
  $("menu-servidor-abrir").setAttribute("aria-expanded", "false");
  if (devolverOFoco && focavel(focoAntesDoMenuDoServidor)) focoAntesDoMenuDoServidor.focus();
  focoAntesDoMenuDoServidor = null;
}

$("menu-servidor-abrir").addEventListener("click", () => {
  if ($("menu-servidor").hidden) abrirOMenuDoServidor();
  else fecharOMenuDoServidor();
});

for (const item of ITENS_DO_MENU_DO_SERVIDOR) {
  $(item.id).addEventListener("click", () => {
    // Fecha antes: o que o item abre leva o foco, e o menu não fica por baixo.
    if (!item.fica) fecharOMenuDoServidor(false);
    if (!item.fica && CASCA.modaisDoServidor) $("menu-servidor-abrir").focus({ preventScroll: true });
    Promise.resolve(item.fazer()).catch((falha) => console.warn(`${item.id}:`, falha));
  });
}

// O teclado de um menu: setas, Home e End andam; Escape e Tab fecham.
$("menu-servidor").addEventListener("keydown", (evento) => {
  const itens = itensVisiveisDoMenu();
  const atual = itens.indexOf(document.activeElement);
  if (evento.key === "Escape") {
    evento.preventDefault();
    evento.stopPropagation();
    fecharOMenuDoServidor();
    return;
  }
  if (evento.key === "Tab") {
    fecharOMenuDoServidor(false);
    return;
  }
  const passo = { ArrowDown: 1, ArrowUp: -1 }[evento.key];
  let proximo = null;
  if (passo) proximo = itens[(atual + passo + itens.length) % itens.length];
  if (evento.key === "Home") proximo = itens[0];
  if (evento.key === "End") proximo = itens.at(-1);
  if (!proximo) return;
  evento.preventDefault();
  proximo.focus();
});

// Clicar fora fecha, como no protótipo.
document.addEventListener("pointerdown", (evento) => {
  if ($("menu-servidor").hidden) return;
  if (evento.target.closest("#menu-servidor, #menu-servidor-abrir")) return;
  fecharOMenuDoServidor(false);
});

// O botão de ajustes junto ao nome (o ícone `sliders` do protótipo) diz que é
// a porta pessoal.
(() => {
  const engrenagem = $("botao-server-sessao");
  engrenagem.setAttribute("aria-label", FRASES_DAS_CONFIGURACOES.pessoal.botao);
  porOTitulo(engrenagem, FRASES_DAS_CONFIGURACOES.pessoal.dica);
  rotularOMenuDoServidor();
})();
