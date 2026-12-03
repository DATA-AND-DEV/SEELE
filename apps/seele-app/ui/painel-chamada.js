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
// Uma segunda chamada. **Nenhuma lógica de voz mora aqui**: na sessão à vista
// cada botão aperta o botão de verdade do operador (`botao-mudo`,
// `botao-surdo`, `operador-camera`, `operador-vista`, `operador-sair`, de
// `tela-sessao.js` e `tela-chamada.js`), e espelha o estado dele — o rótulo, o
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
 * - `outra`: com várias sessões, a voz está numa sala de outra sessão.
 */
function origemDaChamada(snapshot) {
  const sala = snapshot?.voice_rooms?.find((c) => c.occupied_by_us) ?? null;
  const pessoal = typeof naVistaPessoal === "function" && naVistaPessoal();
  if (sala) {
    if (!$("vista-chamada").hidden || pessoal) return null;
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
  if (typeof variasSessoes !== "function" || !variasSessoes()) return null;
  const comAVoz = sessoesNaTela.find((s) => s.foco_de_voz && s.na_sala_de_voz && !s.na_vista);
  if (!comAVoz) return null;
  return {
    tipo: "outra",
    sessao: comAVoz,
    sala: comAVoz.na_sala_de_voz,
    servidor: nomeDaSessao(comAVoz),
    qualidade: comAVoz.enlace === "encerrada" ? "caiu" : comAVoz.enlace === "reconectando" ? "instavel" : "boa",
    porque: "",
  };
}

/** Desenha o painel pelo retrato (chamado por `desenharChamada`, a cada quadro). */
function desenharOPainelDaChamada(snapshot = retratoDoPainel) {
  retratoDoPainel = snapshot ?? null;
  const painel = $("painel-chamada");
  if (!painel) return;
  const origem = origemDaChamada(retratoDoPainel);
  origemDoPainel = origem;
  porOEscondido(painel, !origem);
  porODado(painel, "origem", origem?.tipo ?? "");
  if (!origem) return;
  const F = FRASES_DO_PAINEL_DA_CHAMADA;

  const qualidade = $("painel-chamada-qualidade");
  porOTexto(qualidade, F.qualidade[origem.qualidade]);
  porODado(qualidade, "qualidade", origem.qualidade);
  porOTitulo(qualidade, origem.porque);

  porOTexto($("painel-chamada-sala-nome"), origem.sala);
  porOTexto($("painel-chamada-servidor"), origem.servidor);
  const voltar = $("painel-chamada-sala");
  porOAtributo(voltar, "aria-label", F.voltar(origem.sala, origem.servidor));
  porOTitulo(voltar, F.voltar(origem.sala, origem.servidor));

  for (const [copia, original] of ESPELHOS_DO_PAINEL) espelhar($(copia), $(original));
  if (origem.tipo === "aqui") {
    for (const [copia, original] of ESPELHOS_DA_SALA_AQUI) espelhar($(copia), $(original));
  } else {
    porProprio($("painel-chamada-camera"), "camera", F.cameraLa(origem.servidor), F.cameraLa(origem.servidor));
    porProprio($("painel-chamada-tela"), "tela", F.telaLa(origem.servidor), F.telaLa(origem.servidor));
    porProprio($("painel-chamada-sair"), "xis", F.sair, F.sairDe(origem.sala, origem.servidor));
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
    if (!origem) return;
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
