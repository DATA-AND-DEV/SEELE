// SEELE — o microfone de quem joga no celular (design-celular, jornada 3).
//
// Spec: docs/superpowers/specs/2026-12-05-design-celular-design.md, «O
// microfone como máquina de estados» e «Ponte com o app nativo».
//
// O uso principal do celular é falar enquanto se joga. Três coisas que o
// desktop não precisa dizer, e o celular precisa:
//
// - **o celular cortou o microfone** (uma ligação, outro app, o sistema): uma
//   faixa vermelha fixa acima da faixa de voz, até ele voltar; quando volta,
//   um aviso curto;
// - **voltou do jogo**: um aviso curto de que a chamada continuou;
// - **a permissão do microfone, no app nativo**: antes do pedido do sistema,
//   na primeira sala, uma folha diz para que é; bloqueada, a folha diz como
//   destravar e deixa entrar só ouvindo.
//
// Os três chegam como eventos no `document`, iguais no app nativo e no
// navegador (o combinado com o nativo-celular): `seele:celular-microfone`
// `{estado: "cortado"|"devolvido", motivo}`, `seele:celular-vista`
// `{estado: "frente"|"fundo"}`. No app, quem os emite é a `ponte-celular.js`;
// no navegador, o `voz-web.js` (o microfone) e este arquivo (a vista, pelo
// `visibilitychange`). Nada aqui chama o Rust (G5): a permissão é pela
// `CELULAR_NATIVO` da ponte, e entrar na sala é o botão do desktop.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const sessao = document.getElementById("tela-sessao");
  const raiz = document.documentElement;

  // As frases são do `frases.js` (P10).
  const PALAVRAS = FRASES_DO_CELULAR.microfone;

  // ------------------------------------------------------ o aviso que passa
  //
  // Uma linha logo abaixo do topo; some sozinha. É
  // `role="status"`: o leitor de tela diz sem tirar o foco de onde está.

  const passa = h("p", { id: "cel-aviso-passa", class: "cel-aviso-passa", role: "status", hidden: true });
  sessao.append(passa);
  let apagarOPassa = null;
  // **Abaixo do cabeçalho da aba**, e não do topo só (t6f: cobria o «# geral»
  // da conversa): o fim do cabeçalho à vista é medido a cada aviso, porque
  // cada aba tem o seu (a linha do canal, o título de PESSOAS, a queda).
  const CABECAS = "#tela-sessao .cel-topo, #tela-sessao .linha-barra, #tela-sessao .pessoas-cartela, #bateria .bateria-caixa";
  function alturaDoAviso() {
    const fins = [...document.querySelectorAll(CABECAS)]
      .filter((e) => e.checkVisibility?.() ?? e.offsetParent !== null)
      .map((e) => e.getBoundingClientRect().bottom)
      .filter((fim) => fim > 0 && fim < innerHeight / 2);
    if (fins.length) passa.style.setProperty("--cel-aviso-topo", `${Math.round(Math.max(...fins)) + 8}px`);
  }
  function avisar(texto) {
    porOTexto(passa, texto);
    alturaDoAviso();
    porOEscondido(passa, false);
    clearTimeout(apagarOPassa);
    apagarOPassa = setTimeout(() => porOEscondido(passa, true), 4000);
  }
  CELULAR.registrar("avisar", avisar);

  // ------------------------------------------- o microfone cortado pelo celular

  const motivo = h("span", { class: "cel-mic-cortado-motivo" });
  const faixa = h("div", { id: "cel-mic-cortado", class: "cel-mic-cortado", role: "alert", hidden: true },
    CELULAR.icone("microfone", { cortado: true }),
    h("span", { class: "cel-mic-cortado-textos" }, h("strong", { text: PALAVRAS.cortado }), motivo));
  (document.getElementById("voz") ?? sessao.lastElementChild).before(faixa);

  let naSala = null;
  let cortado = false;
  document.addEventListener("seele:celular-microfone", (evento) => {
    const { estado, motivo: porque } = evento.detail ?? {};
    if (estado === "cortado") {
      cortado = true;
      porOTexto(motivo, PALAVRAS.motivos[porque] ?? PALAVRAS.motivos.desconhecido);
      porOEscondido(faixa, !naSala);
    } else if (estado === "devolvido") {
      if (cortado && naSala) avisar(PALAVRAS.voltou);
      cortado = false;
      porOEscondido(faixa, true);
    }
  });

  // ---------------------------------------------------------- voltou do jogo

  let foiParaOFundo = false;
  document.addEventListener("seele:celular-vista", (evento) => {
    const estado = evento.detail?.estado;
    if (estado === "fundo") {
      foiParaOFundo = Boolean(naSala);
    } else if (estado === "frente") {
      if (foiParaOFundo && naSala) avisar(PALAVRAS.continuou(naSala));
      foiParaOFundo = false;
    }
  });
  // No navegador, a vista pelo `visibilitychange`; no app, a ponte emite a dela.
  if (!raiz.dataset.nativo) {
    document.addEventListener("visibilitychange", () => {
      document.dispatchEvent(new CustomEvent("seele:celular-vista", { detail: { estado: document.hidden ? "fundo" : "frente" } }));
    });
  }

  CASCA.depoisDeDesenhar.push((snapshot) => {
    naSala = (snapshot.voice_rooms ?? []).find((sala) => sala.occupied_by_us)?.name ?? null;
    // Fora de sala, não há microfone a dizer: a faixa sai.
    porOEscondido(faixa, !(cortado && naSala));
  });

  // ----------------------------------------- a permissão, no app nativo
  //
  // Na primeira entrada numa sala, antes de o sistema perguntar: a folha diz
  // para que é o microfone. Bloqueado, a folha diz como destravar e deixa
  // entrar só ouvindo. Fora do app nativo, o navegador pergunta do jeito
  // dele, e nada aqui age.

  const nativo = () => globalThis.CELULAR_NATIVO;
  let liberado = false;
  function entrarDeVerdade(botao) {
    liberado = true;
    try {
      botao.click();
    } finally {
      liberado = false;
    }
  }

  function folhaDaPermissao(estado, botao) {
    let fechar = null;
    const continuar = h("button", { class: "botao", type: "button", onclick: async () => {
      fechar();
      if (estado === "negada") {
        await nativo()?.abrirAjustes?.();
        return;
      }
      await nativo()?.pedirPermissoes?.(["microfone"]);
      if (botao.isConnected) entrarDeVerdade(botao);
    } }, estado === "negada" ? PALAVRAS.abrirAjustes : PALAVRAS.continuar);
    const soOuvindo = estado === "negada" && h("button", { class: "botao-fantasma", type: "button", onclick: () => {
      fechar();
      if (botao.isConnected) entrarDeVerdade(botao);
    } }, PALAVRAS.entrarOuvindo);
    fechar = CELULAR.ajudante("folhaDeConteudo")({
      id: "cel-folha-microfone",
      titulo: estado === "negada" ? PALAVRAS.bloqueadoTitulo : PALAVRAS.pedirTitulo,
      conteudo: [
        h("p", { class: "cel-folha-nota", text: estado === "negada" ? PALAVRAS.bloqueadoCorpo : PALAVRAS.pedirCorpo }),
        h("div", { class: "cel-folha-acoes" }, continuar, soOuvindo),
      ],
    });
    continuar.focus();
  }

  document.getElementById("lista-voice_rooms")?.addEventListener("click", async (evento) => {
    const botao = evento.target.closest("button[data-voice_room]");
    if (!botao || liberado || botao.dataset.dentro === "sim" || typeof nativo()?.permissoes !== "function") return;
    evento.preventDefault();
    evento.stopImmediatePropagation();
    let estado = "concedida";
    try {
      estado = (await nativo().permissoes())?.microfone ?? "concedida";
    } catch {
      estado = "concedida";
    }
    if (estado === "concedida") entrarDeVerdade(botao);
    else folhaDaPermissao(estado, botao);
  }, true);
})();
