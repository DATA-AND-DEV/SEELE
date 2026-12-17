// A chamada pertence à sessão de voz. No computador o mesmo cartão segue
// o perfil quando a pessoa vai à Início, abre outro servidor ou troca de
// canal. O microfone é da máquina. Câmera, tela e saída pertencem à sala.
// Para começar uma transmissão, mostramos primeiro quem vai recebê-la.
// Para parar ou sair basta o carimbo de origem, sem trocar de vista.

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

// O cartão usa os próprios controles de áudio. Ao fechar, cada botão volta
// ao seu lugar no operador, inclusive para uma ligação pessoal.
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
 * - `fora`: o Ramal esconde o painel quando não há voz.
 */
function origemDaChamada(snapshot) {
  const inicio = naMolduraDoRamal() && !$("tela-boot").hidden;
  const sala = !inicio && snapshot?.voice_rooms?.find((c) => c.occupied_by_us);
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
  // A Início não troca a sessão do núcleo. Mesmo a última sessão vista
  // precisa ser reaberta para que a chamada apareça por cima da conversa.
  const comAVoz = inicio
    ? sessoesNaTela?.find((s) => s.foco_de_voz && s.na_sala_de_voz && !s.encerrada)
    : chamadaEmOutraSessao();
  // Fora da voz, só o Ramal mantém a faixa com os controles indisponíveis.
  // A ligação pessoal usa seus próprios controles.
  if (!comAVoz || comAVoz.encerrada) return ramal && snapshot && !pessoal && !inicio ? { tipo: "fora" } : null;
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
  const emChamada = origem?.tipo === "aqui" || origem?.tipo === "outra";
  porODado(painel, "origem", origem?.tipo ?? "");
  porOEscondido(painel, !emChamada);
  abrigarNoPainel(origem?.tipo === "aqui");
  abrigarOMicrofoneEOSom(emChamada && naMolduraDoRamal());
  if (!emChamada) return;

  const F = FRASES_DO_PAINEL_DA_CHAMADA;
  porOEscondido($("painel-chamada-qualidade"), false);
  porOEscondido($("painel-chamada-sala"), false);

  const qualidade = $("painel-chamada-qualidade");
  // Os detalhes de conexão pertencem à sessão aberta. Fora dela o ponto
  // informa a qualidade, e o clique vai direto ao botão de voltar.
  qualidade.disabled = naMolduraDoRamal() && origem.tipo === "outra";
  porOTexto(qualidade, F.qualidade[origem.qualidade]);
  porODado(qualidade, "qualidade", origem.qualidade);
  porOTitulo(qualidade, origem.porque || F.qualidade[origem.qualidade]);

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
  } else if (naMolduraDoRamal()) {
    const sessao = origem.sessao;
    const camera = cameraLigada() && cameraDaJanela.carimbo?.sessao === sessao.carimbo.sessao &&
      cameraDaJanela.carimbo.geracao === sessao.carimbo.geracao;
    const tela = !camera && sessao.tela_em_curso != null;
    const rotuloCamera = camera ? FRASES_DA_CAMERA.desligar : F.cameraLa(origem.servidor);
    const rotuloTela = tela ? "Parar de compartilhar a tela" : F.telaLa(origem.servidor);
    const botaoCamera = $("painel-chamada-camera");
    const botaoTela = $("painel-chamada-tela");
    porProprio(botaoCamera, "camera", rotuloCamera, rotuloCamera);
    porProprio(botaoTela, "tela", rotuloTela, rotuloTela);
    porOAtributo(botaoCamera, "aria-pressed", String(camera));
    porOAtributo(botaoTela, "aria-pressed", String(tela));
    porProprio($("painel-chamada-sair"), "xis", FRASES_DO_RAMAL.sairDaSala, F.sairDe(origem.sala, origem.servidor));
    // Na Início não chega o retrato de uma conversa para atualizar o ícone.
    for (const [id, glifo, desligado, ligar, desligar] of [
      ["botao-mudo", "microfone", sessao.muted, "Ligar microfone", "Silenciar microfone"],
      ["botao-surdo", "fone", sessao.total_isolation, "Ligar som", "Desligar som"],
    ]) {
      if (typeof desligado !== "boolean") continue;
      const botao = $(id);
      const rotulo = desligado ? ligar : desligar;
      porOGlifoComEstado(botao, glifo, desligado, rotulo);
      porODado(botao, "ativo", desligado ? "sim" : "nao");
      porOAtributo(botao, "aria-label", rotulo);
      porOTitulo(botao, rotulo);
    }
  } else {
    porProprio($("painel-chamada-camera"), "camera", F.cameraLa(origem.servidor), F.cameraLa(origem.servidor));
    porProprio($("painel-chamada-tela"), "tela", F.telaLa(origem.servidor), F.telaLa(origem.servidor));
    // Na moldura do Ramal a palavra é a do protótipo, «Sair da sala» (marco 3).
    porProprio($("painel-chamada-sair"), "xis", F.sair, F.sairDe(origem.sala, origem.servidor));
  }
}

/** Leva à chamada: a desta sessão, ou a de outra (trocando a vista primeiro). */
async function voltarAChamadaDoPainel(origem = origemDoPainel) {
  if (!origem || origem.tipo === "fora") return false;
  const alvo = origem.sessao?.carimbo ?? { sessao: vistaDaJanela.sessao, geracao: vistaDaJanela.geracao };
  const naSala = () => !$("tela-sessao").hidden && vistaDaJanela.sessao === alvo.sessao &&
    vistaDaJanela.geracao === alvo.geracao && desenhado?.voice_rooms?.some((s) => s.occupied_by_us && s.name === origem.sala);
  if (origem.tipo === "outra") await verSessao(alvo.sessao);
  if (!naSala()) return false;
  const epoca = epocaDaVista;
  await abrirChamada();
  if (!naSala() || epoca !== epocaDaVista || $("vista-chamada").hidden) return false;
  $("vista-chamada").focus({ preventScroll: true });
  return true;
}

$("painel-chamada-sala").addEventListener("click", () => {
  voltarAChamadaDoPainel().catch((falha) => console.warn("voltar à chamada:", falha));
});
for (const [copia, original] of ESPELHOS_DO_PAINEL) {
  $(copia).addEventListener("click", () => $(original).click());
}

async function agirNaOutraSala(origem, copia, original) {
  const { carimbo } = origem.sessao;
  const desligar = $(copia).getAttribute("aria-pressed") === "true";
  try {
    if (copia === "painel-chamada-sair") {
      await invoke("leave_voice_room", { carimbo });
    } else if (desligar && copia === "painel-chamada-camera") {
      if (cameraDaJanela.carimbo?.sessao === carimbo.sessao && cameraDaJanela.carimbo.geracao === carimbo.geracao) await desligarACamera();
    } else if (desligar) {
      await naFilaDeTela(() => invoke("parar_de_compartilhar", { carimbo }));
    } else if (await voltarAChamadaDoPainel(origem)) {
      // Uma segunda troca, desconexão ou mudança de sala cancela o início.
      const botao = $(original);
      if (naMolduraDoRamal() && !botao.hidden && botao.getAttribute("aria-pressed") !== "true") botao.click();
    }
  } catch (falha) {
    // Os comandos sem retorno da outra sessão não redesenham a vista atual.
    if (!falha?.ForaDaVista) anunciar(fraseDeErro(falha));
  } finally {
    await recarregarSessoes();
  }
}

for (const [copia, original] of ESPELHOS_DA_SALA_AQUI) {
  $(copia).addEventListener("click", () => {
    const origem = origemDoPainel;
    if (!origem || origem.tipo === "fora") return;
    if (origem.tipo === "aqui") $(original).click();
    else agirNaOutraSala(origem, copia, original).catch((falha) => console.warn("chamada de outra sessão:", falha));
  });
}
$("painel-chamada-controles").setAttribute("aria-label", FRASES_DO_PAINEL_DA_CHAMADA.controles);

// A grade abre e fecha sem retrato novo (`abrirChamada`, `fecharChamada`): o
// painel acompanha pelo atributo, com o último retrato.
new MutationObserver(() => desenharOPainelDaChamada()).observe($("vista-chamada"), {
  attributes: true,
  attributeFilter: ["hidden"],
});
