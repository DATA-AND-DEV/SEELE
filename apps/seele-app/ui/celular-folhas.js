// SEELE — as folhas do celular: o que o desktop pergunta numa caixa ou oferece
// num menu, o celular põe numa folha presa ao pé da tela (F8).
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §2.4.
//
// As folhas não agem por conta própria: cada ação aperta o controle do desktop
// que já faz aquilo, ou devolve a resposta a quem perguntou. Uma folha de cada
// vez, sobre um véu que também a fecha, e o Escape fecha. Corte seco: a folha
// aparece, não desliza.
//
// - SENHA DA SALA: o `CASCA.pedirSenhaDaSala` do P7, que no desktop é o
//   `window.prompt` de sempre;
// - a folha de uma mensagem: copiar, apagar a própria, e a frase de remover a
//   dos outros, que é pelo SEELE no computador;
// - ANEXAR: foto ou vídeo, ou arquivo, pelo caminho de arquivo do desktop;
// - a folha de uma frase: o que o celular não faz, dito onde o controle estaria.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const sessao = document.getElementById("tela-sessao");

  // As frases são do `frases.js` (P10): o `tests/celular.rs` confere que este
  // arquivo não escreve nenhuma.
  const PALAVRAS = FRASES_DO_CELULAR.folhas;

  let fecharAberta = null;
  // Uma entrada no voltar do aparelho para a folha aberta. Uma folha que toma o
  // lugar de outra herda a entrada dela, e não empilha outra.
  let sairDoVoltar = null;
  let desistirDaAberta = null;

  /**
   * Mostra uma folha e devolve a função que a fecha. Fechar devolve o foco a
   * quem o tinha antes, se esse nó ainda estiver na página.
   */
  function abrirFolha(folha, aoDesistir) {
    const herdada = fecharAberta !== null;
    if (herdada) fecharAberta(true);
    desistirDaAberta = aoDesistir;
    if (!herdada) sairDoVoltar = CELULAR.ajudante("empilhar")(() => {
      sairDoVoltar = null;
      desistirDaAberta?.();
    });
    const antes = document.activeElement;
    const veu = h("div", { class: "cel-veu", onclick: aoDesistir });
    // O Escape é da folha, e para nela: na captura do `window`, antes de todo
    // ouvinte do desktop. A CHAMADA fecha no Escape quando não há caixa por
    // cima, e sem isto a folha sumia primeiro e a CHAMADA fechava junto.
    const tecla = (evento) => {
      if (evento.key !== "Escape") return;
      evento.stopPropagation();
      evento.preventDefault();
      aoDesistir();
    };
    window.addEventListener("keydown", tecla, true);
    sessao.append(veu, folha);
    const fechar = (trocando = false) => {
      window.removeEventListener("keydown", tecla, true);
      veu.remove();
      folha.remove();
      fecharAberta = null;
      desistirDaAberta = null;
      if (trocando) return;
      sairDoVoltar?.();
      sairDoVoltar = null;
      if (antes?.isConnected) antes.focus();
    };
    fecharAberta = fechar;
    return fechar;
  }

  /** O corpo comum de uma folha: o título, e o que ela tem dentro. */
  function folha(id, titulo, ...corpo) {
    return h("section", {
      id,
      class: "cel-folha",
      role: "dialog",
      "aria-modal": "true",
      "aria-labelledby": `${id}-titulo`,
    },
      h("header", { class: "cel-folha-cabeca" },
        h("h2", { id: `${id}-titulo`, class: "cel-folha-titulo", text: titulo })),
      h("div", { class: "cel-folha-corpo" }, ...corpo));
  }

  function cabecalhoDeFolha(secao, escopo, cancelar) {
    const cabeca = secao.querySelector(".cel-folha-cabeca");
    const escopoNo = h("small", { id: `${secao.id}-escopo`, class: "cel-folha-escopo", text: escopo });
    cabeca.prepend(h("div", { class: "cel-folha-titulos" }, escopoNo, cabeca.querySelector(".cel-folha-titulo")));
    cabeca.append(h("button", { class: "cel-folha-fechar", type: "button", onclick: cancelar },
      CELULAR.icone("fechar"), PALAVRAS.fechar));
    secao.setAttribute("aria-describedby", escopoNo.id);
  }

  const ICONE_DA_ACAO = { responder: "voltar", copiar: "copiar", editar: "ajustes", apagar: "lixo", remover: "lixo", midia: "foto", arquivo: "arquivo" };

  /** Uma folha só com ações: cada uma fecha a folha e faz o que diz. */
  function folhaDeAcoes(id, titulo, antes, acoes, { escopo = null } = {}) {
    let fechar = null;
    const botoes = acoes.map(({ texto, dados, classe = "botao-fantasma", fazer }) => {
      // O ícone do protótipo ao lado de cada ação (2.0.7, fatia C), pela ação.
      const icone = ICONE_DA_ACAO[dados?.acao ?? dados?.escolha] ?? null;
      const perigo = dados?.acao === "apagar" || dados?.acao === "remover";
      return h("button", {
        class: perigo ? `${classe} cel-folha-perigo` : classe,
        type: "button",
        dataset: dados,
        onclick: () => {
          fechar();
          fazer();
        },
      }, icone ? CELULAR.icone(icone, { classe: "cel-icone cel-folha-icone" }) : null, icone ? h("span", { text: texto }) : texto);
    });
    const secao = folha(id, titulo, ...antes, h("div", { class: "cel-folha-acoes" }, botoes));
    // **O alto das folhas do protótipo** (2.0.7, fatia C; `folhas.js`): o
    // escopo pequeno sobre o título, e FECHAR à direita.
    if (escopo) cabecalhoDeFolha(secao, escopo, () => fechar());
    const moderar = botoes.find(b => b.dataset.acao === "remover");
    moderar?.querySelector("span")?.append(h("small", { class: "cel-moderacao-nota", text: PALAVRAS.podeModerar }));
    fechar = abrirFolha(secao, () => fechar());
    botoes[0]?.focus();
  }

  // ------------------------------------------------------- SENHA DA SALA

  function pedirSenhaDaSala(sala) {
    return new Promise((resolver) => {
      let fechar = null;
      const responder = (senha) => {
        fechar();
        resolver(senha);
      };
      const campo = h("input", {
        id: "cel-senha-campo",
        class: "cel-folha-campo",
        type: "password",
        autocomplete: "off",
        autocapitalize: "off",
        spellcheck: "false",
        enterkeyhint: "go",
        onkeydown: (evento) => {
          if (evento.key === "Enter") responder(campo.value);
        },
      });
      const secao = folha("cel-folha-senha", PALAVRAS.senhaDaSala,
          h("p", { class: "cel-folha-nota", text: PALAVRAS.pedeSenha(sala) }),
          h("label", { class: "rotulo", for: "cel-senha-campo", text: PALAVRAS.senha }),
          campo,
          h("div", { class: "cel-folha-acoes" },
            h("button", { class: "botao", type: "button", "data-resposta": "entrar", onclick: () => responder(campo.value) },
              PALAVRAS.entrar),
            h("button", { class: "botao-fantasma", type: "button", "data-resposta": "agora-nao", onclick: () => responder(null) },
              PALAVRAS.agoraNao)));
      cabecalhoDeFolha(secao, sala, () => responder(null));
      fechar = abrirFolha(secao, () => responder(null));
      campo.focus();
    });
  }

  CASCA.pedirSenhaDaSala = pedirSenhaDaSala;

  // --------------------------------------------------- a folha da mensagem

  /**
   * As ações sobre uma mensagem, que no desktop são o `remover` ao lado da hora
   * e a seleção do texto com o mouse.
   *
   * `remover` aperta o `remover` do desktop, que pergunta antes; ele só existe
   * na própria mensagem. Na dos outros, remover é moderar. A ação e o texto
   * de permissão aparecem juntos, com a regra que veio da sessão.
   */
  function folhaDaMensagem({ autor, hora, texto, propria, podeRemoverDosOutros, remover, responder = null, editar = null }) {
    // RESPONDER primeiro: é o que mais se faz com a mensagem de outra pessoa.
    // EDITAR só aparece na própria, e só quando o desktop a oferece (num
    // servidor de antes da 1.0 a edição não existe).
    const acoes = [];
    if (responder) acoes.push({ texto: PALAVRAS.responder, dados: { acao: "responder" }, fazer: responder });
    acoes.push({ texto: PALAVRAS.copiar, dados: { acao: "copiar" }, fazer: () => navigator.clipboard?.writeText(texto) });
    if (editar) acoes.push({ texto: PALAVRAS.editarMinha, dados: { acao: "editar" }, fazer: editar });
    if (propria) acoes.push({ texto: PALAVRAS.apagarMinha, dados: { acao: "apagar" }, fazer: remover });
    // A de outra pessoa, para quem modera: o mesmo REMOVER do desktop, que
    // pergunta antes (design-celular, 05/12: o celular modera).
    if (!propria && podeRemoverDosOutros) acoes.push({ texto: PALAVRAS.removerDeOutro, dados: { acao: "remover" }, fazer: remover });
    const antes = [h("p", { class: "cel-folha-nota cel-folha-citacao", text: texto })];
    folhaDeAcoes("cel-folha-mensagem", PALAVRAS.mensagem, antes, acoes, { escopo: PALAVRAS.mensagemDe(autor, hora) });
  }

  // ----------------------------------------------------- a folha da pessoa
  //
  // **Saiu daqui** (0.19, pedido do dono). O toque numa pessoa abre a ficha
  // dela (`fichaDaPessoa`, em `tela-sessao.js`), a mesma do desktop, numa
  // folha de conteúdo (abaixo): o perfil, o estado, o volume de quem está na
  // sua sala e o `pessoa.detalhes` dos MODs. O sinal não é mais desenhado por
  // pessoa, e o `pessoa.detalhes` tem um lugar só, nas duas cascas.

  // ------------------------------------------------ uma folha de conteúdo

  /**
   * **Uma folha com o que outro arquivo montou** (0.19): o perfil de uma
   * pessoa e o diretório «Perfis» (`perfis.js`). `alta` é a folha de altura
   * total, com a rolagem por dentro. Uma folha de cada vez, como as outras: a
   * que estava aberta (a da pessoa) dá lugar a esta.
   */
  function folhaDeConteudo({ id, titulo, conteudo, alta = false }) {
    let fechar = null;
    const fecharBotao = h("button", { class: "botao-fantasma", type: "button", onclick: () => fechar() }, PALAVRAS.fechar);
    const acoes = h("div", { class: "cel-folha-acoes" }, fecharBotao);
    const secao = folha(id, titulo, ...conteudo, acoes);
    // O foco inicial é o Fechar. Ele fica no alto, fora da rolagem, mesmo
    // quando os perfis ocupam várias telas.
    if (id === "cel-folha-perfis" || id === "cel-folha-pessoa" || id === "cel-folha-perfil") {
      const cabeca = secao.querySelector(".cel-folha-cabeca");
      const sub = secao.querySelector(".perfis-diretorio-sub");
      if (sub) {
        sub.classList.add("cel-folha-escopo");
        cabeca.prepend(h("div", { class: "cel-folha-titulos" }, sub, cabeca.querySelector(".cel-folha-titulo")));
      }
      fecharBotao.classList.add("cel-folha-fechar");
      fecharBotao.prepend(CELULAR.icone("fechar"));
      cabeca.append(acoes);
    }
    if (alta) secao.classList.add("cel-folha-alta");
    fechar = abrirFolha(secao, () => fechar());
    secao.querySelector(".cel-folha-corpo").scrollTop = 0;
    fecharBotao.focus();
    return fechar;
  }
  CELULAR.registrar("folhaDeConteudo", folhaDeConteudo);

  // ------------------------------------------- o «Seu perfil» acima do teclado
  //
  // O editor do perfil é uma folha de altura total (`celular-folhas.css`), e o
  // teclado do sistema só encolhe o pedaço da página que se vê: a folha segue
  // esse pedaço, para o rodapé com SALVAR ficar logo acima do teclado.
  const vista = window.visualViewport;
  const editor = document.getElementById("perfil");
  if (vista && editor) {
    const acompanhar = () => {
      if (editor.hidden) return;
      editor.style.setProperty("--perfil-visivel", `${vista.height}px`);
      editor.style.setProperty("--perfil-visivel-topo", `${vista.offsetTop}px`);
    };
    // O iPhone pode encolher a folha depois de dar foco ao campo. Deixe
    // o campo acima de Salvar, sem prender a rolagem manual da pessoa.
    const mostrarCampo = () => {
      if (editor.hidden || editor.dataset.oficial !== "sim") return;
      const campo = editor.querySelector("#perfil-forma :is(input, textarea):focus");
      campo?.scrollIntoView({ block: "nearest", inline: "nearest" });
    };
    vista.addEventListener("resize", () => {
      acompanhar();
      if (!editor.hidden) requestAnimationFrame(mostrarCampo);
    });
    editor.addEventListener("focusin", () => requestAnimationFrame(mostrarCampo));
    vista.addEventListener("scroll", acompanhar);
    new MutationObserver(acompanhar).observe(editor, { attributes: true, attributeFilter: ["hidden"] });
  }

  // ------------------------------------------------------------- ANEXAR

  /**
   * FOTO OU VÍDEO e ARQUIVO pedem o arquivo pelo caminho do desktop. Quem abre
   * o seletor do navegador, dentro do toque, é a ponte de arquivos da F4.
   */
  function folhaDeAnexar(escolher) {
    folhaDeAcoes("cel-folha-anexar", PALAVRAS.anexar, [], [
      { texto: PALAVRAS.midia, dados: { escolha: "midia" }, fazer: () => escolher("midia") },
      { texto: PALAVRAS.arquivo, dados: { escolha: "arquivo" }, fazer: () => escolher("arquivo") },
    ], { escopo: PALAVRAS.anexarEscopo });
  }

  // --------------------------------------------------- a folha de uma frase

  /** O que o celular não faz, dito onde o controle estaria. */
  function folhaDeFrase(id, titulo, rotulo, frase) {
    folhaDeAcoes(id, titulo, [h("p", { class: "cel-fora" }, h("span", { class: "rotulo", text: rotulo }), frase)],
      [{ texto: PALAVRAS.fechar, fazer: () => {} }]);
  }

  // ------------------------------------------------ o pé da moldura (§7)

  // As superfícies de MOD moram acima do pé da sessão: os avisos do produto, a
  // faixa de voz e as abas. `--cel-pe` é a distância do fim da sessão ao alto do
  // primeiro deles que aparece, e o `celular-folhas.css` posiciona os palcos por
  // ela. Medida, e não somada das alturas: a faixa só existe numa sala, os avisos
  // vão e vêm, e o teclado põe a faixa no alto.
  const PE = ":scope > :is(#veredito, #aviso-fone, #aviso-audio, .cel-selo-da-previa, #cel-aviso-persistencia, #cel-avisos-faixa, .voz-celular, .cel-abas, .cel-telemetria)";
  function medirOPe() {
    const fim = sessao.getBoundingClientRect().bottom;
    const altos = [...sessao.querySelectorAll(PE)]
      .filter((e) => !e.hidden && getComputedStyle(e).display !== "none")
      .map((e) => e.getBoundingClientRect().top);
    const pe = Math.max(0, fim - Math.min(fim, ...altos));
    sessao.style.setProperty("--cel-pe", `${pe}px`);
    // As camadas irmãs da sessão também respeitam a chamada recolhida. Com
    // teclado, a barra vai ao alto e deixa de ocupar o pé da janela.
    document.documentElement.style.setProperty("--cel-rodape", `${pe < fim / 2 ? pe : 0}px`);
  }
  // Pela caixa de borda, e não pela de conteúdo, que é o padrão: as abas crescem
  // pela área segura de baixo como `padding` (com `box-sizing: border-box`), e a
  // caixa de conteúdo delas não muda. Medido na bancada: pela de conteúdo, o
  // observador às vezes não via a área segura chegar, e o diálogo terminava
  // 34 px abaixo do alto da faixa.
  const observador = new ResizeObserver(medirOPe);
  function vigiarOPe() {
    observador.observe(sessao, { box: "border-box" });
    for (const parte of sessao.querySelectorAll(PE)) observador.observe(parte, { box: "border-box" });
  }
  vigiarOPe();
  // O que entra no pé depois (o selo da prévia, abaixo; o aviso da resposta do
  // `persist()`, do `celular-entrada.js`, que carrega depois deste) entra na
  // medida também.
  new MutationObserver(vigiarOPe).observe(sessao, { childList: true });
  window.addEventListener("resize", medirOPe);
  medirOPe();

  CELULAR.registrar("folhaDaMensagem", folhaDaMensagem);

  // ------------------------------------------------------ a confirmação
  //
  // A caixa `#moderar` do desktop, que pergunta antes de todo ato sem volta
  // (apagar uma mensagem, o `confirmar` de um MOD), é no celular uma folha de
  // baixo (spec §2.4; o desenho é do `celular-folhas.css`). Como toda folha, o
  // voltar do aparelho a fecha, pelo mesmo caminho do Escape do desktop
  // (`fecharModeracao`). Sem isto, o voltar com a
  // confirmação aberta saía da página, e a sessão caía junto (medido na
  // bancada, caso `confirmacao`). A saída da folha é o CANCELAR dela, que o
  // desktop já põe embaixo do verbo; um FECHAR a mais seria o mesmo botão duas
  // vezes.
  const caixaDeConfirmar = document.getElementById("moderar");
  let tirarDaPilha = null;
  new MutationObserver(() => {
    if (!caixaDeConfirmar.hidden && !tirarDaPilha) {
      tirarDaPilha = CELULAR.ajudante("empilhar")(() => {
        tirarDaPilha = null;
        fecharModeracao();
      });
    } else if (caixaDeConfirmar.hidden && tirarDaPilha) {
      const tirar = tirarDaPilha;
      tirarDaPilha = null;
      tirar();
    }
  }).observe(caixaDeConfirmar, { attributes: true, attributeFilter: ["hidden"] });

  // ---------------------------------------------------- a prévia do tema
  //
  // D-estilo-1. No celular, o diálogo de um MOD cobre a sessão, e a prévia do
  // tema que ele pede não se vê atrás dele. O VER NA SESSÃO, no cabeçalho do
  // produto e só no diálogo que pediu a prévia, recolhe o diálogo num selo do
  // núcleo, acima da faixa, com VOLTAR; o voltar do aparelho também o devolve.
  // Recolher e devolver são do `mods-superficies.js` (`recolherSuperficie`):
  // o diálogo continua montado, com a prévia, e sai da pilha de inércia.
  //
  // O selo do desktop (`#selo-da-previa`, no alto e sem clique) o
  // `celular-folhas.css` esconde: este diz o mesmo, e é por onde se volta. Ele
  // aparece com qualquer prévia em vigor e nenhum diálogo de MOD à vista; o
  // VOLTAR, só quando há um diálogo que a casca recolheu.
  const palcoDeCamadas = document.getElementById("palco-de-camadas");
  const fraseDoSelo = h("span", { id: "cel-selo-da-previa-frase", text: PALAVRAS.seloDaPrevia });
  const voltarAoDialogo = h("button", {
    type: "button",
    "aria-describedby": "cel-selo-da-previa-frase",
    hidden: true,
    onclick: () => devolver(),
  }, PALAVRAS.voltarAoDialogo);
  const seloDaPrevia = h("div", {
    class: "cel-selo-da-previa",
    role: "status",
    "data-nucleo": true,
    hidden: true,
  }, fraseDoSelo, voltarAoDialogo);
  // Do pé: o `--cel-pe` o mede, e os palcos dos MODs ficam acima dele.
  sessao.append(seloDaPrevia);

  // O diálogo recolhido e a entrada dele no voltar. O foco de quem o abriu é do
  // `mods-superficies.js`, que o guarda no recolher e o repõe no devolver.
  let recolhida = null;

  function esquecerARecolhida() {
    const { tirarDoVoltar } = recolhida;
    recolhida = null;
    tirarDoVoltar();
  }

  function recolher(raiz) {
    if (recolhida || !recolherSuperficie(raiz)) return;
    recolhida = {
      raiz,
      // Tirar uma entrada que o voltar já tirou não faz nada.
      tirarDoVoltar: CELULAR.ajudante("empilhar")(() => devolver()),
    };
    pintarAPrevia();
    voltarAoDialogo.focus();
  }

  function devolver() {
    if (!recolhida) return;
    const { raiz } = recolhida;
    esquecerARecolhida();
    // Um diálogo que o MOD ocultou enquanto estava recolhido não volta: o
    // ocultar dele vale. Nada no palco muda, e quem tira o VOLTAR é este; o
    // foco, que estava nele, vai à sessão, e não ao `<body>`.
    if (!devolverSuperficie(raiz)) {
      pintarAPrevia();
      sessao.focus({ preventScroll: true });
    }
  }

  // Cada atribuição só quando muda: os observadores abaixo veem o que este
  // escreve, e escrever o mesmo valor de novo os chamaria sem fim.
  function mostrarSe(no, aVista) {
    if (no.hidden === aVista) no.hidden = !aVista;
  }

  function pintarAPrevia() {
    for (const raiz of palcoDeCamadas.querySelectorAll(".dialogo-de-mod")) {
      const cabeca = raiz.querySelector(":scope > .dialogo-de-mod-cabecalho");
      if (!cabeca) continue;
      const corpo = raiz.querySelector(":scope > .dialogo-de-mod-corpo");
      if (corpo && corpo.tabIndex < 0) corpo.tabIndex = 0;
      let ver = cabeca.querySelector(":scope > .cel-ver-na-sessao");
      if (!ver) {
        ver = h("button", { type: "button", class: "cel-ver-na-sessao", hidden: true, onclick: () => recolher(raiz) },
          PALAVRAS.verNaSessao);
        const sair = cabeca.querySelector(":scope > .superficie-de-mod-sair");
        if (sair) sair.before(ver);
        else cabeca.append(ver);
      }
      mostrarSe(ver, previasDoTema.get(raiz.dataset.mod)?.superficie === raiz.dataset.superficie);
    }
    // Voltou por outro caminho (o MOD o mostrou) ou saiu (o MOD o fechou, ou a
    // sessão acabou): a entrada no voltar sai junto.
    if (recolhida && (!recolhida.raiz.isConnected || recolhida.raiz.checkVisibility())) esquecerARecolhida();
    const dialogoAVista = [...palcoDeCamadas.children].some((camada) => !camada.hidden);
    mostrarSe(seloDaPrevia, previasDoTema.size > 0 && !dialogoAVista);
    mostrarSe(voltarAoDialogo, recolhida !== null);
  }

  // A prévia muda pelo `escreverOTemaDaSessao`, que escreve o tema no estilo da
  // sessão e mostra ou esconde o selo do desktop; os diálogos, pelo palco.
  const vigia = new MutationObserver(pintarAPrevia);
  vigia.observe(palcoDeCamadas, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden"] });
  vigia.observe(sessao, { attributes: true, attributeFilter: ["style"] });
  const vigiarOSeloDoDesktop = () => {
    const doDesktop = document.getElementById("selo-da-previa");
    if (!doDesktop) return false;
    // O `hidden` diz se há prévia; o `data-superficies`, de que superfície ela
    // é, e muda sozinho quando a prévia passa a outra com os mesmos valores.
    vigia.observe(doDesktop, { attributes: true, attributeFilter: ["hidden", "data-superficies"] });
    return true;
  };
  if (!vigiarOSeloDoDesktop()) {
    const espera = new MutationObserver(() => {
      if (vigiarOSeloDoDesktop()) {
        espera.disconnect();
        pintarAPrevia();
      }
    });
    espera.observe(document.body, { childList: true });
  }
  pintarAPrevia();

  // O enlace pulsando no alto da queda (Cel-reconectando.dc): desenho, e o título
  // abaixo diz o que aconteceu. A queda é do desktop, e só a casca o desenha.
  const caixaDaQueda = document.querySelector("#bateria .bateria-caixa");
  if (caixaDaQueda) {
    const SVG = "http://www.w3.org/2000/svg";
    const enlace = document.createElementNS(SVG, "svg");
    enlace.setAttribute("class", "bateria-enlace");
    enlace.setAttribute("viewBox", "0 0 96 96");
    enlace.setAttribute("width", "120");
    enlace.setAttribute("height", "120");
    enlace.setAttribute("aria-hidden", "true");
    enlace.setAttribute("focusable", "false");
    for (const [tag, classe, atributos] of [
      ["rect", "bateria-enlace-cheio", { x: "12", y: "12", width: "24", height: "24" }],
      ["rect", "bateria-enlace-vazio", { x: "62", y: "62", width: "20", height: "20" }],
      ["path", "bateria-enlace-pulso", { d: "M34 34L62 62" }],
    ]) {
      const forma = document.createElementNS(SVG, tag);
      forma.setAttribute("class", classe);
      for (const [nome, valor] of Object.entries(atributos)) forma.setAttribute(nome, valor);
      enlace.append(forma);
    }
    caixaDaQueda.prepend(enlace);
  }

  CELULAR.registrar("folhaDeAnexar", folhaDeAnexar);
  CELULAR.registrar("folhaDeFrase", folhaDeFrase);
})();
