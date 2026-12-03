// SEELE — a faixa do toque: quem está ligando para a sua sala, ATENDER e
// RECUSAR (tarefas 24, 26 e 27 da F7; spec de 23/09, «O toque» e «Atender, nesta
// ordem»).
//
// **O contrato é o da faixa de quem bate à porta** (`camada-portaria.js`,
// `avisarQueBatem`): sem `role=alert`, sem `autofocus`, **nunca** `focus()`, e
// dita uma vez por aparição pelo `anunciar`, que é a região viva que a janela já
// tem. O toque chama; quem está no meio de uma frase, de um jogo ou de uma
// apresentação decide se olha. O Rust pede atenção ao sistema e não põe a janela
// na frente (`src/toque.rs`).
//
// **Núcleo de confiança** (spec de 23/09, Parte II): a faixa mora fora das
// telas, e nenhuma região de MOD a cobre; nenhum evento de MOD fica sabendo
// dela, porque os eventos da tela saem do snapshot (`avisarOsModsDaTela`), e o
// toque nunca entra nele. Um MOD que desenhasse um toque falso levaria a pessoa a
// atender o que não devia.
//
// **O navegador não tem sala.** A faixa leva `data-sala-pessoal`, que as duas
// cascas do navegador escondem (F8), e toda chamada daqui aceita a recusa da
// ponte do navegador sem estourar e sem esperar para sempre.

"use strict";

/** Quem toca agora, pela impressão da chave, na ordem em que chegou. */
const tocandoNaFaixa = new Map();

/**
 * O ATENDER que não chegou à sala: `null`, ou `{ alvo, tentativa }`. Mantém a
 * faixa à vista, com TENTAR DE NOVO, mesmo com o toque já parado como atendido:
 * quem ligava está dentro, e quem recebe ainda não (spec, «Atender, nesta
 * ordem», 4).
 */
let atendimentoFalho = null;

/** A falha dupla encerrou a ligação: a faixa diz isso até alguém fechá-la. */
let ligacaoEncerrada = false;

/**
 * Quem foi atendido e não coube: `null`, ou o que a faixa sabia de quem ligava.
 * A ligação tem um teto de pessoas (ADR 0059), e o ATENDER que passa dele não
 * põe ninguém dentro: a faixa diz isso até alguém fechá-la, em vez de sumir
 * como se a pessoa tivesse entrado (ADR 0068).
 */
let naoCoube = null;

/** Um ATENDER em curso: os botões não disparam outro por cima. */
let atendendo = false;

/** Uma frase de recusa sob o texto da faixa, ou `null`. */
let notaDoToque = null;

/**
 * **A faixa empurra a tela, e não a cobre** (medido pela F3, 15/10; a regra
 * mora em `camada-toque.css`). Acesa, ela diz à raiz até onde vai
 * (`--toque-ocupa`), e a tela à vista abre esse espaço no topo; apagada, a tela
 * volta ao lugar.
 *
 * Medida aqui, com `getBoundingClientRect`, a cada vez que a faixa acende ou
 * apaga: o `ResizeObserver` de baixo só avisa no passo de desenho, que o
 * navegador sem cabeça dos roteiros não roda. Ele fica para quando a faixa muda
 * de altura sozinha, com a janela que estreita e quebra o texto em duas linhas.
 */
function abrirEspacoParaAFaixa() {
  const raiz = document.documentElement;
  const faixa = $("toque");
  if (faixa.hidden) {
    raiz.removeAttribute("data-toque-aceso");
    raiz.style.removeProperty("--toque-ocupa");
    return;
  }
  raiz.style.setProperty("--toque-ocupa", `${Math.ceil(faixa.getBoundingClientRect().bottom)}px`);
  raiz.setAttribute("data-toque-aceso", "");
}

new ResizeObserver(() => abrirEspacoParaAFaixa()).observe($("toque"));

/** Quem a faixa mostra: o primeiro que ainda toca. */
function quemNaFaixa() {
  return tocandoNaFaixa.values().next().value ?? null;
}

/**
 * Desenha a faixa a partir do que se sabe agora, e a diz em voz alta **uma vez
 * por aparição**: é a transição para a vista que merece a frase, e não cada
 * redesenho.
 */
async function desenharToque() {
  const faixa = $("toque");
  const texto = $("toque-texto");
  const nota = $("toque-nota");
  const atender = $("toque-atender");
  const recusar = $("toque-recusar");
  const tocando = quemNaFaixa();
  // O som segue a faixa: toca enquanto alguém ainda chama e a ligação não foi
  // atendida, e para quando a faixa esvazia, o ATENDER entra ou ela vira falha.
  globalThis.alertasSonoros?.manter("ligacao-chegando", Boolean(tocando) && !atendendo && !atendimentoFalho && !ligacaoEncerrada, "toque");
  // Quem toca agora vem antes de quem não coube: a pergunta é a que espera.
  if (tocando) naoCoube = null;

  let frase;
  let rotuloDoAtender = "Atender";
  let rotuloDoRecusar = "Recusar";
  let comNota = notaDoToque;
  if (ligacaoEncerrada) {
    frase = SALA_PESSOAL.encerrada;
    rotuloDoAtender = null;
    rotuloDoRecusar = "Fechar";
  } else if (atendimentoFalho) {
    frase = SALA_PESSOAL.naoEntrou;
    rotuloDoAtender = SALA_PESSOAL.tentarDeNovo;
    rotuloDoRecusar = "Encerrar";
  } else if (tocando) {
    frase = SALA_PESSOAL.ligando(tocando);
    if (tocando.com_som === false) comNota ??= SALA_PESSOAL.semSom;
    // «Atender sai de Y»: quem está num servidor sai dele para entrar na sala.
    // O próprio servidor continua no ar: sair não derruba nada (`ejetar`).
    const onde = await invoke("onde_estou").catch(() => null);
    if (onde === "Guardado" || onde === "Outro") {
      rotuloDoAtender = SALA_PESSOAL.atenderSaiDe(nomeDesteServidor());
    } else if (onde === "Pessoal") {
      // **Uma ligação em curso** (ADR 0068): quem recebe já está na própria
      // sala, com alguém. Atender não sai de lugar nenhum nem começa outra
      // ligação: põe quem liga nesta, e a faixa e o botão dizem isso.
      frase = SALA_PESSOAL.ligandoNaConversa(tocando);
      rotuloDoAtender = SALA_PESSOAL.atenderNaConversa;
    }
  } else if (naoCoube) {
    frase = SALA_PESSOAL.conversaCheia(naoCoube);
    rotuloDoAtender = null;
    rotuloDoRecusar = "Fechar";
  } else {
    notaDoToque = null;
    faixa.hidden = true;
    abrirEspacoParaAFaixa();
    return;
  }

  texto.textContent = frase;
  nota.textContent = comNota ?? "";
  nota.hidden = !comNota;
  atender.hidden = rotuloDoAtender === null;
  if (rotuloDoAtender !== null) atender.textContent = rotuloDoAtender;
  recusar.textContent = rotuloDoRecusar;
  atender.disabled = atendendo;
  recusar.disabled = atendendo;

  // Antes de escrever o `hidden`, porque a pergunta é se ela **estava**
  // escondida.
  if (faixa.hidden) anunciar(`${frase}.`);
  faixa.hidden = false;
  abrirEspacoParaAFaixa();
}

/** Espera um `conectar` em voo terminar, até dez segundos. */
async function esperarOConectarEmVoo() {
  for (let esperado = 0; esperado < 10000 && $("botao-conectar").disabled; esperado += 100) {
    await new Promise((pronto) => setTimeout(pronto, 100));
  }
}

/** A falha dupla: ninguém fica sozinho na sala. */
async function encerrarALigacao() {
  try {
    await invoke("encerrar_a_ligacao");
  } catch (falha) {
    console.warn("encerrar_a_ligacao:", falha);
  }
  atendimentoFalho = null;
  ligacaoEncerrada = true;
}

/**
 * Entra na sala depois de atender (spec, «Atender, nesta ordem», 3): espera um
 * `conectar` em voo, leva à entrada **sem ejetar** nenhuma sessão (desde a
 * 0.17 as sessões somam), entra na sala
 * pelo `conectar` de sempre (o Rust confere a sala pelo código desta máquina).
 * Quem responde se entrou é o `onde_estou`, e não a tela.
 *
 * **E senta na sala de voz sem mais nenhum clique** (pedido do dono: atendeu,
 * está na chamada). O ATENDER arma o pedido (`armarAEntradaSozinha`), a
 * entrada o faz ao terminar (`inserirPlug` → `marcarAEntradaSozinha`), e quem
 * senta é a vista pessoal: ela espera a
 * sessão estar na tela, entra, e só então abre a grade; se a entrada falhar, o
 * painel de fora diz por quê, com o ENTRAR NA SALA. Antes, um `enter_voice_room`
 * daqui corria contra a abertura da vista, que desenhava o painel de fora antes
 * de ele terminar, e a falha dele sumia num aviso do console.
 */
async function entrarNaSalaAoAtender(alvo, tentativa) {
  atendendo = true;
  await desenharToque();
  try {
    await esperarOConectarEmVoo();
    // **Atender soma uma sessão, e não troca** (E3 da 0.17): com um servidor
    // aberto, `ejetar` o derrubaria. Vai à entrada sem sair de nenhuma, e o
    // `conectar` de sempre abre a da ligação; se ele falhar, a frase aparece
    // na entrada, e as outras sessões continuam na lista.
    if (!$("tela-sessao").hidden) irParaAEntradaSemSair();
    // O ATENDER arma a entrada sozinha na sala (`armarAEntradaSozinha`): a
    // sessão que abrir neste alvo pede a sala ao terminar de entrar.
    const armada = typeof armarAEntradaSozinha === "function" ? armarAEntradaSozinha(alvo) : null;
    await conectar(alvo);
    const onde = await invoke("onde_estou").catch(() => null);
    if (onde === "Pessoal") {
      atendimentoFalho = null;
      return;
    }
    if (armada) desarmarAEntradaSozinha(armada);
    if (tentativa < 2) {
      atendimentoFalho = { alvo, tentativa };
      return;
    }
    await encerrarALigacao();
  } finally {
    atendendo = false;
    await desenharToque();
  }
}

async function atenderOToque() {
  if (atendendo) return;
  if (atendimentoFalho) {
    await entrarNaSalaAoAtender(atendimentoFalho.alvo, atendimentoFalho.tentativa + 1);
    return;
  }
  const tocando = quemNaFaixa();
  if (!tocando) return;
  let atendido;
  try {
    atendido = await invoke("atender", { quem: tocando.quem });
  } catch (falha) {
    notaDoToque = SALA_PESSOAL.aoAtender[falha] ?? null;
    await desenharToque();
    return;
  }
  notaDoToque = null;
  if (!atendido || atendido.ja_na_sala) return;
  await entrarNaSalaAoAtender(atendido.alvo, 1);
}

async function recusarOToque() {
  if (atendendo) return;
  if (ligacaoEncerrada) {
    ligacaoEncerrada = false;
    await desenharToque();
    return;
  }
  // FECHAR, na faixa de quem não coube.
  if (naoCoube && !atendimentoFalho && !quemNaFaixa()) {
    naoCoube = null;
    await desenharToque();
    return;
  }
  if (atendimentoFalho) {
    await encerrarALigacao();
    await desenharToque();
    return;
  }
  const tocando = quemNaFaixa();
  if (!tocando) return;
  try {
    await invoke("recusar", { quem: tocando.quem });
  } catch (falha) {
    notaDoToque = SALA_PESSOAL.aoAtender[falha] ?? null;
    await desenharToque();
  }
}

$("toque-atender").addEventListener("click", () => {
  atenderOToque().catch((falha) => console.warn("Atender:", falha));
});
$("toque-recusar").addEventListener("click", () => {
  recusarOToque().catch((falha) => console.warn("Recusar:", falha));
});

listen("seele://toque", ({ payload }) => {
  // O toque no ombro com a janela fora da frente: a regra é de lá, e este é o
  // único ponto do toque da sala que a chama.
  globalThis.notificacaoDoSistema?.notarToque(payload);
  if (payload?.evento === "Tocou") {
    tocandoNaFaixa.set(payload.quem, payload);
    ligacaoEncerrada = false;
  } else if (payload?.evento === "Parou") {
    // Atendido com a ligação no teto: ninguém entrou, e a faixa o diz.
    if (payload.desfecho === "cheia") naoCoube = tocandoNaFaixa.get(payload.quem) ?? naoCoube;
    tocandoNaFaixa.delete(payload.quem);
    if (tocandoNaFaixa.size === 0 && !atendimentoFalho && !ligacaoEncerrada) {
      const frase = SALA_PESSOAL.desfecho[payload.desfecho];
      if (frase) anunciar(`${frase}.`);
    }
  }
  desenharToque().catch((falha) => console.warn("faixa do toque:", falha));
}).catch((falha) => console.warn("seele://toque:", falha));

// A tela que abre com o toque já tocando. No navegador a ponte recusa, e a faixa
// fica escondida.
invoke("toques_agora")
  .then((lista) => {
    for (const tocando of lista ?? []) tocandoNaFaixa.set(tocando.quem, tocando);
    return desenharToque();
  })
  .catch(() => {});

// ------------------------------------------------------------------ ACEITE
//
// A pergunta da ponte de um amigo a quem recebe (desenho de alcance, §3): uma
// ligação que só abre pelo PC de um amigo de quem liga chega aqui antes de
// passar. A resposta volta ao Rust (`responder_aceite_da_ponte`); sem resposta
// no prazo, o Rust recusa sozinho, e a faixa some na próxima pergunta.

/** A pergunta na faixa agora, `{ id, quem_liga, quem_repassa }`. */
let aceiteNaFaixa = null;

function desenharAceiteDaPonte() {
  const faixa = $("aceite-da-ponte");
  faixa.hidden = !aceiteNaFaixa;
  if (!aceiteNaFaixa) return;
  $("aceite-da-ponte-texto").textContent = FRASES_DA_PONTE_DE_AMIGO.aceite({
    quemLiga: aceiteNaFaixa.quem_liga,
    quemRepassa: aceiteNaFaixa.quem_repassa,
  });
}

async function responderAceiteDaPonte(aceito) {
  const pergunta = aceiteNaFaixa;
  aceiteNaFaixa = null;
  desenharAceiteDaPonte();
  if (!pergunta) return;
  const valeu = await invoke("responder_aceite_da_ponte", { id: pergunta.id, aceito });
  if (!valeu && aceito) anunciar(FRASES_DA_PONTE_DE_AMIGO.aceiteCaducou);
}

$("aceite-da-ponte-aceitar").addEventListener("click", () => {
  responderAceiteDaPonte(true).catch((falha) => console.warn("Aceitar:", falha));
});
$("aceite-da-ponte-recusar").addEventListener("click", () => {
  responderAceiteDaPonte(false).catch((falha) => console.warn("Recusar:", falha));
});

listen("seele://aceite-da-ponte", ({ payload }) => {
  if (!payload || typeof payload.id !== "number") return;
  aceiteNaFaixa = payload;
  desenharAceiteDaPonte();
}).catch((falha) => console.warn("seele://aceite-da-ponte:", falha));
