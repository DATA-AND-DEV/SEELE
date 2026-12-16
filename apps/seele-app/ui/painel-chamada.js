// O painel da chamada acima do nome da pessoa (Interface 2.0, protótipo
// aprovado `CallPanel.tsx`, captura `desktop-chamada-em-outro-servidor.png`).
//
// # O que ele é
//
// Quem sai da grade da chamada para ler um canal — ou vai a outro servidor —
// continua na sala de voz, e até aqui só a frase do operador dizia isso. O
// protótipo põe acima do nome um painel que fica: a qualidade da conexão, o
// nome da sala (que leva de volta à chamada), o servidor, e os controles da
// chamada (microfone, som, câmera, tela, sair). Ele persiste quando se troca
// de canal e de servidor, e some quando a grade está à vista (ela já tem tudo).
//
// # O que ele não é
//
// Uma segunda chamada. **Nenhuma lógica de voz mora aqui**: o microfone e o
// som do painel apertam os do operador; numa sala desta sessão, a câmera, a
// tela e o SAIR do painel **são** os do operador, que sobem para cá
// (`abrigarNoPainel`, passada visual 2). Com a voz noutra sessão, as cópias
// daqui valem por elas. Os botões de verdade são os do operador (`botao-mudo`,
// `botao-surdo`, `operador-camera`, `operador-vista`, `operador-sair`, de
// `tela-sessao.js` e `tela-chamada.js`), e cada cópia espelha o estado do seu — o rótulo, o
// `title`, o `aria-pressed`, o «indisponível, e dito», o glifo. É o mesmo
// acordo do `celular-voz.js` (`doDesktop("botao-mudo").click()`).
//
// Com a voz noutra sessão (várias sessões abertas), o microfone e o som são da
// máquina inteira (`set_muted` e `set_total_isolation` valem em todas), e os
// mesmos botões servem. A câmera, a tela e o nome da sala levam primeiro à
// chamada de lá (`verSessao` + `abrirChamada`): a câmera e a tela são da sessão
// que tem a sala, e ligá-las daqui, sem ver a quem se mostra, não é o que o
// botão promete. Sair sai da sala **daquela** sessão, pelo carimbo dela
// (`leave_voice_room`), sem trocar a vista.

"use strict";

/** Os controles que só espelham um botão do operador, sempre. */
const ESPELHOS_DO_PAINEL = [
  ["painel-chamada-mudo", "botao-mudo"],
  ["painel-chamada-surdo", "botao-surdo"],
];

/** Os que espelham o do operador quando a chamada é da sessão à vista. */
const ESPELHOS_DA_SALA_AQUI = [
  ["painel-chamada-camera", "operador-camera"],
  ["painel-chamada-tela", "operador-vista"],
  ["painel-chamada-sair", "operador-sair"],
];

/**
 * **Os botões de verdade que o painel abriga** quando a chamada é desta sessão
 * (passada visual 2 da 2.0). Até aqui o painel tinha cópias da câmera, da tela
 * e do SAIR, e a fileira do operador continuava com os originais embaixo do
 * nome: o mesmo controle duas vezes à vista. O SAIR do operador é peça do
 * núcleo (a API de mods o garante à vista e fora do alcance de um MOD,
 * `bancada/nucleo.cjs`), e não pode sumir; então é ele que sobe para o painel,
 * e não uma cópia. Na ordem do protótipo (câmera, tela, sair), com o TROCAR
 * TELA junto da tela. Voltam à fileira, na ordem dela, quando o painel some
 * (a grade à vista, fora de sala, a ligação pessoal) ou é de outra sessão.
 */
const ABRIGADOS_NO_PAINEL = ["operador-camera", "operador-vista", "operador-trocar-tela", "operador-sair"];
const ORDEM_DA_FILEIRA = ["operador-sair", "operador-trocar-tela", "operador-vista", "operador-camera"];
const COPIAS_DOS_ABRIGADOS = ["painel-chamada-camera", "painel-chamada-tela", "painel-chamada-sair"];

/**
 * **Na moldura do Ramal (2.0.7) a faixa é o único lugar do microfone e do som.**
 * No protótipo aprovado não há bloco do operador: o perfil fica no pé da
 * trilha, e microfone, som e «Sair da sala» só na faixa «Sua chamada», que
 * fica à vista também na grade da chamada e fora de uma sala (com os controles
 * da sala apagados). Pedido do Alexandre, 11/12: «o negócio de usuário ali no
 * canto está basicamente replicando a mesma coisa que tem na barra do meio».
 * Então, ali, os botões de verdade do microfone e do som (os do núcleo, que o
 * MOD não alcança) sobem para a faixa, como o SAIR já subia, e as cópias saem.
 * Fora do Ramal (a página, o celular) nada disso vale.
 */
const ABRIGADOS_DO_RAMAL = ["botao-mudo", "botao-surdo", "voz-estado"];
const COPIAS_DO_RAMAL = ["painel-chamada-mudo", "painel-chamada-surdo"];
/** Onde cada um morava no operador, para voltar ao mesmo lugar. */
const LUGAR_NO_OPERADOR = new Map();

function naMolduraDoRamal() {
  return $("tela-sessao")?.dataset.moldura === "ramal";
}

function abrigarOMicrofoneEOSom(abrigar) {
  const painel = $("painel-chamada");
  const controles = $("painel-chamada-controles");
  const mudo = $("botao-mudo");
  if (!painel || !controles || !mudo) return;
  const aqui = abrigar && painel.getClientRects().length > 0;
  if (aqui === (mudo.parentElement === controles)) return;
  const focado = document.activeElement;
  const [, surdo, noAr] = ABRIGADOS_DO_RAMAL.map((id) => $(id));
  if (aqui) {
    for (const no of [mudo, surdo, noAr]) {
      if (no && !LUGAR_NO_OPERADOR.has(no)) LUGAR_NO_OPERADOR.set(no, { pai: no.parentElement, depois: no.nextSibling });
    }
    controles.prepend(mudo, surdo);
    // O «no ar» (`role="status"`) continua anunciando a troca ao leitor de
    // tela; fora da vista, como já era no operador.
    if (noAr) painel.append(noAr);
  } else {
    for (const no of [noAr, surdo, mudo]) {
      const lugar = no && LUGAR_NO_OPERADOR.get(no);
      if (!lugar) continue;
      const depois = lugar.depois && lugar.depois.parentElement === lugar.pai ? lugar.depois : null;
      lugar.pai.insertBefore(no, depois);
    }
  }
  for (const id of COPIAS_DO_RAMAL) porOEscondido($(id), aqui);
  if (focado && focado !== document.activeElement && focado.isConnected) focado.focus({ preventScroll: true });
}

function abrigarNoPainel(abrigar) {
  const controles = $("painel-chamada-controles");
  const fileira = document.querySelector("#tela-sessao .operador-fileira");
  const sair = $("operador-sair");
  if (!controles || !fileira || !sair) return;
  // Só com o painel desenhado de fato: onde a folha não o mostra (a casca do
  // celular desenha a voz pela faixa dela), os botões ficam onde estão.
  const aqui = abrigar && $("painel-chamada").getClientRects().length > 0;
  if (aqui === (sair.parentElement === controles)) return;
  // Mover um nó tira o foco dele: quem tabulava até o botão continua nele.
  const focado = document.activeElement;
  if (aqui) {
    controles.append(...ABRIGADOS_NO_PAINEL.map((id) => $(id)));
    sair.setAttribute("data-perigo", "");
  } else {
    fileira.prepend(...ORDEM_DA_FILEIRA.map((id) => $(id)));
    sair.removeAttribute("data-perigo");
  }
  if (focado && focado !== document.activeElement && focado.isConnected) focado.focus({ preventScroll: true });
}

/** O que se copia do botão de verdade para o do painel. */
const ATRIBUTOS_ESPELHADOS = ["aria-label", "aria-pressed", "aria-disabled", "title",
  "data-ativo", "data-estado", "data-modo", "data-indisponivel"];

/** O último retrato desenhado e de onde a chamada do painel é. */
let retratoDoPainel = null;
let origemDoPainel = null;

function espelhar(copia, origem) {
  for (const nome of ATRIBUTOS_ESPELHADOS) {
    const valor = origem.getAttribute(nome);
    if (valor === null) {
      if (copia.hasAttribute(nome)) copia.removeAttribute(nome);
    } else if (copia.getAttribute(nome) !== valor) {
      copia.setAttribute(nome, valor);
    }
  }
  // O glifo: uma cópia só quando o nó de lá muda (o operador troca o nó só
  // quando o estado muda, e trocar o daqui a cada quadro perde o clique no
  // WebKit). A identidade do nó basta: nada aqui lê nem escreve HTML.
  const desenho = origem.firstElementChild;
  if (copia.espelhado !== desenho) {
    copia.replaceChildren(...[...origem.childNodes].map((no) => no.cloneNode(true)));
    copia.espelhado = desenho;
  }
  porOEscondido(copia, origem.hidden);
}

/** Um botão que não espelha: o glifo, o rótulo e o `title` daqui. */
function porProprio(botao, nomeDoGlifo, rotulo, dica) {
  if (botao.espelhado !== nomeDoGlifo) {
    botao.replaceChildren(glifo(nomeDoGlifo));
    botao.espelhado = nomeDoGlifo;
  }
  for (const nome of ATRIBUTOS_ESPELHADOS) if (botao.hasAttribute(nome)) botao.removeAttribute(nome);
  botao.setAttribute("aria-label", rotulo);
  porOTitulo(botao, dica);
  porOEscondido(botao, false);
}

/**
 * De onde é a chamada que o painel mostra, ou `null` para escondê-lo:
 * - `aqui`: a sessão à vista está numa sala e a grade não está na tela;
 * - `outra`: com várias sessões, a voz está numa sala de outra sessão;
 * - `fora`: o Ramal mantém a faixa visível sem uma sala de voz.
 */
function origemDaChamada(snapshot) {
  const sala = snapshot?.voice_rooms?.find((c) => c.occupied_by_us) ?? null;
  const pessoal = typeof naVistaPessoal === "function" && naVistaPessoal();
  // No Ramal a faixa fica também com a grade à vista: a grade deixa de ter
  // controles próprios (`ramal.css`), e o «Sair da sala» é um só.
  const ramal = naMolduraDoRamal();
  if (sala) {
    if ((!$("vista-chamada").hidden && !ramal) || pessoal) return null;
    const aviso = snapshot.qualidade?.aviso ?? null;
    const caiu = Boolean(snapshot.link) && snapshot.link !== "Online";
    return {
      tipo: "aqui",
      sala: sala.name,
      servidor: snapshot.server || "",
      qualidade: caiu ? "caiu" : aviso ? "instavel" : "boa",
      porque: aviso && typeof fraseDaQualidade === "function" ? fraseDaQualidade(aviso, sala) : "",
    };
  }
  // A chamada noutro servidor (`camada-sessoes.js`): o painel é o único lugar
  // que diz onde a voz está — a linha «Sua voz está em…» saiu na 2.0.
  const comAVoz = typeof chamadaEmOutraSessao === "function" ? chamadaEmOutraSessao() : null;
  // Fora da voz, só o Ramal mantém a faixa com os controles indisponíveis.
  // A ligação pessoal usa seus próprios controles.
  if (!comAVoz) return ramal && snapshot && !pessoal ? { tipo: "fora" } : null;
  return {
    tipo: "outra",
    sessao: comAVoz,
    sala: comAVoz.na_sala_de_voz,
    servidor: nomeDaSessao(comAVoz),
    qualidade: comAVoz.enlace === "encerrada" ? "caiu" : comAVoz.enlace === "reconectando" ? "instavel" : "boa",
    porque: "",
  };
}

/** O operador fornece a origem no desenho normal. Ao abrir ou fechar a grade
 * sem um quadro novo, o painel consulta a vista atual. */
function desenharOPainelDaChamada(snapshot = retratoDoPainel, origem = origemDaChamada(snapshot)) {
  retratoDoPainel = snapshot ?? null;
  const painel = $("painel-chamada");
  if (!painel) return;
  origemDoPainel = origem;
  porOEscondido(painel, !origem);
  abrigarNoPainel(origem?.tipo === "aqui");
  abrigarOMicrofoneEOSom(Boolean(origem) && naMolduraDoRamal());
  // Só o Ramal tem o estado «fora». O operador desenha os valores reais
  // ao entrar numa sala, mesmo quando ela pertence a outro servidor.
  const fora = origem?.tipo === "fora";
  if (fora !== (painel.dataset.origem === "fora")) {
    const modos = painel.querySelector(".ramal-modos");
    if (modos) modos.disabled = fora;
    if (!fora) {
      $("botao-mudo").removeAttribute("aria-disabled");
      $("botao-surdo").removeAttribute("aria-disabled");
    }
  }
  porODado(painel, "origem", origem?.tipo ?? "");
  // No Ramal a qualidade e a sala moram no alto (`ramal.js`), fora do painel:
  // somem com ele por aqui.
  if (!origem) {
    porOEscondido($("painel-chamada-qualidade"), true);
    porOEscondido($("painel-chamada-sala"), true);
    return;
  }
  const F = FRASES_DO_PAINEL_DA_CHAMADA;

  if (fora) {
    // Os controles ficam no percurso do teclado com a razão no nome e na dica.
    // Não se alteram as preferências de áudio ao entrar ou sair de uma sala.
    porOEscondido($("painel-chamada-qualidade"), true);
    porOEscondido($("painel-chamada-sala"), true);
    const R = FRASES_DO_RAMAL;
    for (const [id, desenho, nome] of [
      ["botao-mudo", "microfone", R.microfone],
      ["botao-surdo", "fone", R.som],
    ]) {
      const botao = $(id);
      const rotulo = `${nome} · ${R.indisponivel} · ${R.foraDaVoz}`;
      botao.removeAttribute("data-ativo");
      porOGlifoComEstado(botao, desenho, true, rotulo);
      porOAtributo(botao, "aria-label", rotulo);
      porOAtributo(botao, "aria-disabled", "true");
      porOTitulo(botao, rotulo);
    }
    for (const [id, nomeDoGlifo, rotulo, palavra] of [
      ["painel-chamada-camera", "camera", R.cameraFora, R.cameraIndisponivel],
      ["painel-chamada-tela", "tela", R.telaFora, R.telaIndisponivel],
      ["painel-chamada-sair", "xis", R.sairFora, R.sairDaSala],
    ]) {
      const botao = $(id);
      porProprio(botao, nomeDoGlifo, rotulo, rotulo);
      porOAtributo(botao, "aria-disabled", "true");
      porODado(botao, "ramalIndisponivel", palavra);
    }
    return;
  }
  for (const id of ["painel-chamada-camera", "painel-chamada-tela", "painel-chamada-sair"]) {
    const botao = $(id);
    if (!("ramalIndisponivel" in botao.dataset)) continue;
    // Saindo do «fora»: o apagado era daqui; o espelho e o `porProprio` abaixo
    // escrevem o estado de agora.
    delete botao.dataset.ramalIndisponivel;
    botao.removeAttribute("aria-disabled");
  }
  porOEscondido($("painel-chamada-qualidade"), false);
  porOEscondido($("painel-chamada-sala"), false);

  const qualidade = $("painel-chamada-qualidade");
  porOTexto(qualidade, F.qualidade[origem.qualidade]);
  porODado(qualidade, "qualidade", origem.qualidade);
  porOTitulo(qualidade, origem.porque);

  porOTexto($("painel-chamada-sala-nome"), origem.sala);
  porOTexto($("painel-chamada-servidor"), origem.servidor);
  const voltar = $("painel-chamada-sala");
  porOAtributo(voltar, "aria-label", F.voltar(origem.sala, origem.servidor));
  porOTitulo(voltar, F.voltar(origem.sala, origem.servidor));

  // No Ramal os de verdade estão na faixa (`abrigarOMicrofoneEOSom`): as cópias ficam escondidas.
  const microfoneNaFaixa = $("botao-mudo")?.parentElement === $("painel-chamada-controles");
  for (const [copia, original] of ESPELHOS_DO_PAINEL) {
    if (microfoneNaFaixa) porOEscondido($(copia), true);
    else espelhar($(copia), $(original));
  }
  if (origem.tipo === "aqui" && $("operador-sair").parentElement === $("painel-chamada-controles")) {
    // Os originais estão no painel (`abrigarNoPainel`): as cópias saem.
    for (const id of COPIAS_DOS_ABRIGADOS) porOEscondido($(id), true);
  } else if (origem.tipo === "aqui") {
    for (const [copia, original] of ESPELHOS_DA_SALA_AQUI) espelhar($(copia), $(original));
  } else {
    porProprio($("painel-chamada-camera"), "camera", F.cameraLa(origem.servidor), F.cameraLa(origem.servidor));
    porProprio($("painel-chamada-tela"), "tela", F.telaLa(origem.servidor), F.telaLa(origem.servidor));
    // Na moldura do Ramal a palavra é a do protótipo, «Sair da sala» (marco 3).
    const sair = $("tela-sessao").dataset.moldura === "ramal" ? FRASES_DO_RAMAL.sairDaSala : F.sair;
    porProprio($("painel-chamada-sair"), "xis", sair, F.sairDe(origem.sala, origem.servidor));
  }
}

/** Leva à chamada: a desta sessão, ou a de outra (trocando a vista primeiro). */
async function voltarAChamadaDoPainel() {
  const origem = origemDoPainel;
  if (!origem) return;
  if (origem.tipo === "outra") {
    await verSessao(origem.sessao.carimbo.sessao);
  }
  await abrirChamada();
  $("chamada-nome")?.closest("#vista-chamada")?.focus?.();
}

$("painel-chamada-sala").addEventListener("click", () => {
  voltarAChamadaDoPainel().catch((falha) => console.warn("voltar à chamada:", falha));
});

for (const [copia, original] of ESPELHOS_DO_PAINEL) {
  $(copia).addEventListener("click", () => $(original).click());
}

for (const [copia, original] of ESPELHOS_DA_SALA_AQUI) {
  $(copia).addEventListener("click", () => {
    const origem = origemDoPainel;
    // Fora de uma sala eles estão apagados (`aria-disabled`): não fazem nada.
    if (!origem || origem.tipo === "fora") return;
    if (origem.tipo === "aqui") {
      $(original).click();
      return;
    }
    if (copia === "painel-chamada-sair") {
      // A sala da outra sessão, pelo carimbo dela; a vista fica onde está.
      invoke("leave_voice_room", { carimbo: origem.sessao.carimbo })
        .catch((falha) => anunciar(fraseDeErro(falha)))
        .finally(() => atualizar().catch(() => {}));
      return;
    }
    // Câmera e tela: primeiro a chamada de lá, à vista.
    voltarAChamadaDoPainel().catch((falha) => console.warn("chamada de outra sessão:", falha));
  });
}

$("painel-chamada-controles").setAttribute("aria-label", FRASES_DO_PAINEL_DA_CHAMADA.controles);

// A grade abre e fecha sem retrato novo (`abrirChamada`, `fecharChamada`): o
// painel acompanha pelo atributo, com o último retrato.
new MutationObserver(() => desenharOPainelDaChamada()).observe($("vista-chamada"), {
  attributes: true,
  attributeFilter: ["hidden"],
});
