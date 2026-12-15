// SEELE — a saída do cinema (a «tela cheia») no celular.
//
// O palco tenta a API nativa disponível; sem ela, amplia dentro da página e
// explica o limite. Aqui está uma saída que fica sempre à vista: um botão,
// preso à safe-area, de alvo de toque inteiro (`celular-sessao.css`).
//
// A página não força orientação. O modo ampliado acompanha a rotação com
// 100dvh/safe-area. Quando o iPhone exige metadata antes do gesto nativo,
// esta faixa oferece o segundo gesto; sem suporte, explica o limite.
//
// O botão nasce quando o cinema liga (`body[data-cinema]`) e some quando ele
// desliga, por qualquer caminho (o botão da cabeça, o duplo toque, a
// transmissão que acabou). Ele é filho do `body` e nasce DEPOIS de o cinema
// esconder os irmãos do caminho do canvas, então o cinema não o esconde. Ao
// sair, o foco volta ao botão de tela cheia.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  // O botão de sair do desktop (`palco-imagem.js`) não nasce aqui: este arquivo traz o dele.
  globalThis.cinemaComSaidaPropria = true;

  const { h } = CELULAR;
  const PALAVRAS = FRASES_DO_CELULAR.cinema;
  let saida = null;
  let dica = null;
  // A barra de cima do visualizador do protótipo aprovado (`celular-tela`):
  // de quem é a tela, com as palavras do próprio palco (`#palco-quem`), e o
  // selo AO VIVO. O SAIR fica à direita dela, como o X do protótipo.
  let cabeca = null;
  let deQuem = null;
  let devolver = null;

  // O próprio botão preserva o estado e os eventos de Segurar para falar.
  // Nenhum controle novo envia comandos de voz, áudio ou transmissão.
  function nomeNoPalco() {
    const nome = $("palco-quem")?.textContent.trim() ?? "";
    // Quando a origem não diz se é tela ou câmera, o palco já põe o
    // mesmo selo no fim do nome. Ele aparece uma única vez no cinema.
    const sufixo = " · " + PALAVRAS.aoVivo;
    return nome.endsWith(sufixo) ? nome.slice(0, -sufixo.length) : nome;
  }

  function controles() {
    const mic = CELULAR.ajudante?.("controleDeMicrofone");
    if (!mic || document.body.dataset.cinemaAlvo !== "palco-imagem") return;
    const lugar = document.createComment("voz");
    mic.before(lugar);
    const escolha = $("palco-escolha");
    const parar = $("palco-parar-de-assistir");
    const transmissor = $("palco-quem");
    const seguintes = () => [...escolha.querySelectorAll("button[data-esperando]")];
    const proxima = h("button", { type: "button", class: "cel-cinema-proxima", onclick: () => {
      const telas = seguintes();
      if (telas.length < 2) return;
      const i = telas.findIndex(b => b.getAttribute("aria-pressed") === "true");
      telas[(i + 1) % telas.length].click();
    } }, CELULAR.icone("tela"), PALAVRAS.proxima);
    const interromper = h("button", { type: "button", class: "cel-cinema-parar",
      onclick: () => parar.click() }, PALAVRAS.parar);
    const atualizar = () => {
      deQuem.textContent = nomeNoPalco();
      proxima.hidden = seguintes().length < 2 || $("palco-controles").hidden;
      interromper.hidden = parar.hidden || parar.disabled || $("palco-controles").hidden;
    };
    const mudancas = new MutationObserver(atualizar);
    for (const alvo of [escolha, transmissor, parar, $("palco-controles")]) {
      mudancas.observe(alvo, { childList: true, subtree: true, attributes: true,
        attributeFilter: ["hidden", "disabled"] });
    }
    atualizar();

    // O giro manual é só da imagem e seus controles. Se o aparelho já
    // deitou, o modo normal acompanha a tela sem aplicar um segundo giro.
    const paisagem = matchMedia("(orientation: landscape)");
    const girar = h("button", { type: "button", class: "cel-cinema-girar", onclick: () => {
      orientar(!document.body.hasAttribute("data-giro-cinema"));
    } }, CELULAR.icone("girar"), h("span"));
    function orientar(deitar) {
      document.body.toggleAttribute("data-giro-cinema", deitar);
      girar.setAttribute("aria-pressed", String(deitar));
      girar.lastChild.textContent = deitar ? PALAVRAS.retrato : PALAVRAS.deitar;
      girar.hidden = paisagem.matches;
    }
    const seguirAparelho = () => orientar(false);
    seguirAparelho();
    paisagem.addEventListener("change", seguirAparelho);

    const topo = h("div", { class: "cel-cinema-topo" }, cabeca, girar, saida);
    const pe = h("div", { class: "cel-cinema-pe" }, dica, mic, proxima, interromper);
    const moldura = h("div", { class: "cel-cinema" }, topo, pe);
    document.body.append(moldura);
    saida.focus({ preventScroll: true });

    // Legendas longas, zoom de texto e a segunda confirmação do iOS
    // reservam apenas a altura que ocupam. Nunca encobrem a imagem.
    const ajustar = new ResizeObserver(() => {
      document.body.style.setProperty("--cel-filme-topo", topo.offsetHeight + "px");
      document.body.style.setProperty("--cel-filme-pe", pe.offsetHeight + "px");
    });
    ajustar.observe(topo);
    ajustar.observe(pe);
    devolver = () => {
      mudancas.disconnect();
      ajustar.disconnect();
      paisagem.removeEventListener("change", seguirAparelho);
      document.body.removeAttribute("data-giro-cinema");
      document.body.style.removeProperty("--cel-filme-topo");
      document.body.style.removeProperty("--cel-filme-pe");
      if (mic.dataset.modo === "segurar") mic.dispatchEvent(new Event("pointercancel"));
      lugar.replaceWith(mic);
      moldura.remove();
    };
  }

  function mostrar() {
    if (!saida) {
      saida = h("button", { id: "palco-sair-da-cheia", class: "palco-sair-da-cheia", type: "button", onclick: () => sair() }, PALAVRAS.sair);
      dica = h("p", { id: "palco-dica-girar", class: "palco-dica-girar" }, PALAVRAS.girar);
      deQuem = h("p", { class: "palco-cabeca-da-cheia-quem" });
      cabeca = h("div", { id: "palco-cabeca-da-cheia", class: "palco-cabeca-da-cheia" },
        deQuem, h("span", { class: "palco-cabeca-da-cheia-ao-vivo" }, PALAVRAS.aoVivo));
      document.body.append(cabeca, saida, dica);
      controles();
    }
    deQuem.textContent = nomeNoPalco();
    const modo = document.body.dataset.cinemaModo;
    if (!modo) return;
    saida.textContent = modo === "nativa" ? PALAVRAS.sair : PALAVRAS.voltar;
    dica.textContent = modo === "nativa" ? PALAVRAS.girar
      : modo === "preparando-video" ? PALAVRAS.preparando
      : modo === "video-pronto" ? "" : PALAVRAS.indisponivel;
    // Esta ação precisa de outro gesto: no iPhone a metadata deve existir
    // ANTES de webkitEnterFullscreen, e esperar por ela perderia o gesto.
    if (modo === "video-pronto") {
      const abrir = h("button", { id: "palco-abrir-nativa", class: "botao", type: "button", onclick: () => trocarCinema(true) }, PALAVRAS.abrir);
      abrir.style.pointerEvents = "auto";
      dica.append(abrir);
    }
    // A explicação e o segundo gesto também são necessários em paisagem.
    dica.style.display = modo === "nativa" ? "" : "block";
  }

  function esconder() {
    if (!saida) return;
    devolver?.();
    devolver = null;
    saida.remove();
    dica?.remove();
    cabeca?.remove();
    saida = null;
    dica = null;
    cabeca = null;
    deQuem = null;
  }

  async function sair() {
    await trocarCinema(false);
    esconder();
    const cheia = CELULAR.ajudante?.("botaoTelaCheia");
    (cheia?.getClientRects().length ? cheia : $("palco-cheia"))?.focus();
  }

  new MutationObserver(() => {
    if (document.body.dataset.cinema === "sim") mostrar();
    else esconder();
  }).observe(document.body, { attributes: true, attributeFilter: ["data-cinema", "data-cinema-modo"] });
})();
