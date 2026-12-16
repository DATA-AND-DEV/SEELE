// SEELE — a casca do celular: a raiz e os ajudantes que os outros celular-*.js usam.
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §9.
//
// Tudo aqui mora numa IIFE cuja primeira linha volta sem a marca do celular: no
// desktop, este arquivo carrega e não faz nada (G4, em tests/celular.rs). Nenhum
// `invoke` (G5): a moldura do celular aciona os controles e as funções que o
// desktop já tem, e não abre outro caminho até o Rust. E nenhum `innerHTML`: todo
// nó nasce por `createElement`, e todo texto entra por `textContent`.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  /** Um elemento por `createElement`; texto sempre por `textContent`. */
  function h(tag, props = {}, ...filhos) {
    const el = document.createElement(tag);
    for (const [chave, valor] of Object.entries(props)) {
      if (valor === undefined || valor === null || valor === false) continue;
      if (chave === "class") el.className = valor;
      else if (chave === "text") el.textContent = valor;
      else if (chave.startsWith("on")) el.addEventListener(chave.slice(2), valor);
      else if (chave === "dataset") Object.assign(el.dataset, valor);
      else el.setAttribute(chave, valor === true ? "" : valor);
    }
    for (const filho of filhos.flat(Infinity)) {
      if (filho === null || filho === undefined || filho === false) continue;
      el.append(typeof filho === "string" ? document.createTextNode(filho) : filho);
    }
    return el;
  }

  // Os ícones do celular, no traço do protótipo aprovado (`Icon.tsx` da
  // Interface 2.0: 24 × 24, traço de 1,7, pontas redondas). Os glifos de
  // `glifos.js` são os da face mono do desktop, de 16, e cada tela do celular
  // que segue o protótipo usa estes. Sempre decoração: o nome do controle
  // mora no rótulo dele, e o desenho sai `aria-hidden`.
  // O namespace do SVG é o `SVG` de `glifos.js`, que carrega antes desta casca.
  const ICONES = {
    lista: [["path", { d: "M4 6h16M4 12h16M4 18h16" }]],
    cerquilha: [["path", { d: "M5 9h14M5 15h14M10 3.5 8 20.5M16 3.5l-2 17" }]],
    telefone: [["path", { d: "M6 3h3l2 5-2 2a13 13 0 0 0 5 5l2-2 5 2v3a3 3 0 0 1-3 3A18 18 0 0 1 3 6a3 3 0 0 1 3-3Z" }]],
    pessoas: [["circle", { cx: 9, cy: 8, r: 3 }], ["path", { d: "M3,20c.8-3,3.2-5,6-5s5.2,2,6,5M16,5a3,3,0,0,1,0,6M18,15c1.6.8,2.6,2.6,3,5" }]],
    ajustes: [["path", { d: "M4,6h10M18,6h2M4,12h4M12,12h8M4,18h12" }], ["circle", { cx: 16, cy: 6, r: 2 }], ["circle", { cx: 10, cy: 12, r: 2 }], ["circle", { cx: 18, cy: 18, r: 2 }]],
    voltar: [["path", { d: "M15 5.5 8.5 12l6.5 6.5" }]],
    baixo: [["path", { d: "M6 9l6 6 6-6" }]],
    fechar: [["path", { d: "M6 6l12 12M18 6 6 18" }]],
    mais: [["path", { d: "M12 5v14M5 12h14" }]],
    copiar: [["rect", { x: 8.5, y: 8.5, width: 11, height: 11, rx: 1.6 }], ["path", { d: "M15.5 8.5V5.6c0-.9-.7-1.6-1.6-1.6H5.6C4.7 4 4 4.7 4 5.6v8.3c0 .9.7 1.6 1.6 1.6h2.9" }]],
    lixo: [["path", { d: "M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 13h9l1-13M10.5 11v5.5M13.5 11v5.5" }]],
    foto: [["rect", { x: 3.5, y: 5, width: 17, height: 14, rx: 2 }], ["circle", { cx: 9, cy: 10, r: 1.6 }], ["path", { d: "m20.5 15.5-4.5-4.5-8 8" }]],
    arquivo: [["path", { d: "M14 3.5H7a1.5 1.5 0 0 0-1.5 1.5v14A1.5 1.5 0 0 0 7 20.5h10a1.5 1.5 0 0 0 1.5-1.5V8z" }], ["path", { d: "M13.5 3.5V8.5h5" }]],
    clipe: [["path", { d: "M20 11.5 12.3 19.2a5 5 0 0 1-7.1-7.1l8.1-8.1a3.3 3.3 0 0 1 4.7 4.7l-8.1 8.1a1.7 1.7 0 0 1-2.4-2.4l7.4-7.4" }]],
    lupa: [["circle", { cx: 11, cy: 11, r: 6 }], ["path", { d: "M20 20l-4.5-4.5" }]],
    altofalante: [["path", { d: "M4 9.5h3l5-4v13l-5-4H4z" }], ["path", { d: "M16 9a4.2 4.2 0 0 1 0 6M18.8 6.2a8.2 8.2 0 0 1 0 11.6" }]],
    girar: [["rect", { x: 9, y: 2, width: 11, height: 18, rx: 2 }], ["path", { d: "M3 12v3a6 6 0 0 0 6 6m-5-5 4 5-5 1" }]],
    microfone: [["rect", { x: 9, y: 3, width: 6, height: 11, rx: 3 }], ["path", { d: "M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" }]],
    fone: [["path", { d: "M4 16v-3.5a8 8 0 0 1 16 0V16" }], ["rect", { x: 3.5, y: 14, width: 4, height: 6, rx: 1.6 }], ["rect", { x: 16.5, y: 14, width: 4, height: 6, rx: 1.6 }]],
    sair: [["path", { d: "M10 4.5H5.5v15H10" }], ["path", { d: "M14.5 8l4 4-4 4M18.5 12H9.5" }]],
    enviar: [["path", { d: "M20.5 3.5 3.5 10.6l7 2.9 2.9 7z" }], ["path", { d: "M10.5 13.5 20.5 3.5" }]],
    tela: [["rect", { x: 3, y: 4.5, width: 18, height: 12, rx: 2 }], ["path", { d: "M8.5 20h7M12 16.5V20" }]],
    cheia: [["path", { d: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5" }]],
    // Os do trilho e do Início (2.0.7, marco 2), no mesmo desenho do protótipo.
    entrar: [["path", { d: "M5 12h12M12.5 7l5 5-5 5" }]],
    seta: [["path", { d: "m9 6 6 6-6 6" }]],
    servidor: [["rect", { x: 4, y: 4, width: 16, height: 7, rx: 1.5 }], ["rect", { x: 4, y: 13, width: 16, height: 7, rx: 1.5 }], ["path", { d: "M8 7.5h.01M8 16.5h.01" }]],
    pessoa: [["circle", { cx: 12, cy: 8, r: 3.5 }], ["path", { d: "M5 20c1-3.6 3.8-5.5 7-5.5s6 1.9 7 5.5" }]],
    ajuda: [["circle", { cx: 12, cy: 12, r: 8.5 }], ["path", { d: "M9.6 9.5a2.5 2.5 0 1 1 3.4 2.3c-.7.3-1 .9-1 1.6M12 16.5h.01" }]],
    // Os da barra «Sua chamada» (2.0.7, marco 3).
    cima: [["path", { d: "m6 15 6-6 6 6" }]],
    camera: [["rect", { x: 3, y: 7, width: 13, height: 10, rx: 2 }], ["path", { d: "m16 11 5-3v8l-5-3" }]],
    semSom: [["path", { d: "M4 9.5h3l5-4v13l-5-4H4z" }], ["path", { d: "m16 9.5 5 5M21 9.5l-5 5" }]],
    // Os das ferramentas do servidor (2.0.7, fatia B).
    convidar: [["circle", { cx: 10, cy: 8, r: 3.2 }], ["path", { d: "M4 20c.9-3.4 3.2-5.2 6-5.2 1.3 0 2.5.4 3.5 1.1M18 13v6M15 16h6" }]],
    mod: [["path", { d: "M12 3 20 7.5v9L12 21l-8-4.5v-9z" }], ["path", { d: "M4 7.5 12 12l8-4.5M12 12v9" }]],
  };
  /** Um ícone do protótipo; `cortado` põe a barra de «desligado» por cima. */
  function icone(nome, { classe = "cel-icone", cortado = false } = {}) {
    const desenho = document.createElementNS(SVG, "svg");
    desenho.setAttribute("class", classe);
    desenho.setAttribute("viewBox", "0 0 24 24");
    desenho.setAttribute("aria-hidden", "true");
    const formas = cortado ? [...ICONES[nome], ["path", { d: "M4 4l16 16" }]] : ICONES[nome];
    for (const [tag, atributos] of formas) {
      const forma = document.createElementNS(SVG, tag);
      for (const [atributo, valor] of Object.entries(atributos)) forma.setAttribute(atributo, String(valor));
      desenho.append(forma);
    }
    return desenho;
  }

  // Os ajudantes que um celular-*.js oferece aos outros, por nome: a aba que se
  // abre, a folha que se mostra. Um mapa, e não globais soltos, porque o escopo
  // dos scripts da casca é um só e o desktop já mora nele.
  const ajudantes = new Map();
  globalThis.CELULAR = Object.freeze({
    h,
    icone,
    registrar: (nome, fn) => ajudantes.set(nome, fn),
    ajudante: (nome) => ajudantes.get(nome),
    // O que um diálogo modal de MOD não deixa inerte (spec, §7): a faixa de voz,
    // com o MUDO, o SOM e o SAIR, e o caminho para AJUSTES, que desliga um MOD —
    // sem as abas de baixo (2.0.7, fatia B), o trilho e a folha de Você. O foco
    // do teclado continua preso no diálogo. Quem pergunta é a pilha de inércia
    // do `mods-superficies.js` (F3), que não lê a marca.
    acordadosNoModal: () => [...document.querySelectorAll("#tela-sessao > .voz-celular, #cel-trilho, #cel-lugar-camada")],
    // As regiões de MOD que esta casca tem (rascunho da API 6, §11; decidido em
    // 09/10). O `status.barra` não: o rodapé da telemetria do desktop sai da
    // casca, e a fileira da CHAMADA tem a altura das abas e as quatro medidas.
    // Uma contribuição nele recebe `regiao-ausente`, em vez de desenhar num nó
    // escondido sem o MOD saber. Quem pergunta é o `aCascaTemARegiao`, no
    // `base.js`, e a bancada confere que cada uma tem caixa à vista. O palco
    // dos MODs (`chamada.palco`) mora na CHAMADA, no lugar da grade, e começa
    // atrás dela: o caso `palco-de-mods` o traz à frente e mede a casa dele.
    regioes: new Set([
      "redes", "servidor.navegacao", "operador.barra", "canal.cabecalho",
      "conversa.mensagem", "compositor", "pessoas.lista", "chamada.palco",
    ]),
    // Onde o tema de uma região pinta, quando não é o contêiner do desktop
    // (17i da F3, item 3; o `escreverAsRegioesDoTema` os procura no documento
    // todo, f09e7540). A `.operador` do desktop está escondida, e o
    // `operador.barra` mora em AJUSTES: a placa de SEU PERFIL, que tem o
    // retrato e o apelido como a barra do desktop tem a inicial e o nome, e a
    // própria região. Os dois pintam o painel atrás (`celular-sessao.css`): a
    // tinta da região nunca fica sobre o fundo do produto.
    conteineresDasRegioes: Object.freeze({
      "operador.barra": Object.freeze(["#tela-server .cel-perfil-placa", "#tela-server #operador-mods"]),
    }),
  });

  const raiz = document.documentElement;
  const sessao = document.getElementById("tela-sessao");

  // ------------------------------------------------- o texto do sistema
  //
  // O tamanho de texto que a pessoa escolheu no aparelho, medido pela fonte do
  // sistema (`-apple-system-body`, que só o WebKit do iOS conhece), contra os
  // 17 px do corpo do iOS. O produto não encolhe abaixo do padrão nem passa do
  // dobro. Fora do iOS a sonda não existe, e a escala fica 1.

  function acompanharTextoDoSistema() {
    const sonda = h("span", { "aria-hidden": "true" });
    sonda.style.font = "-apple-system-body";
    if (!sonda.style.font) return;
    sonda.style.position = "absolute";
    sonda.style.visibility = "hidden";
    sonda.style.inset = "0 auto auto 0";
    sonda.style.width = "1em";
    sonda.style.height = "1em";
    document.body.append(sonda);
    function escrever() {
      const tamanho = parseFloat(getComputedStyle(sonda).fontSize);
      const escala = Number.isFinite(tamanho) ? Math.min(Math.max(tamanho / 17, 1), 2) : 1;
      if (escala === 1) raiz.style.removeProperty("--cel-escala");
      else raiz.style.setProperty("--cel-escala", String(escala));
    }
    escrever();
    // O controle de tamanho do iOS também funciona com a página à vista.
    // A sonda mede só a fonte do sistema, sem depender da escala que escreve.
    new ResizeObserver(escrever).observe(sonda);
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) escrever();
    });
  }
  acompanharTextoDoSistema();

  // ------------------------------------------------------------- o teclado
  //
  // O teclado do sistema não muda a página, só o pedaço dela que se vê
  // (`visualViewport`). Entrada e sessão ocupam só o que se vê: o ENTRAR fica
  // acima do teclado; na sessão, o compositor fica colado a ele, as abas saem
  // e a faixa de voz sobe para o alto, com o MUDO à mão.

  const vista = window.visualViewport;
  const telasDoTeclado = [sessao, document.getElementById("tela-boot")];
  // **O teclado do app de Android**, que o `visualViewport` não vê: o app
  // desenha de ponta a ponta, e nesse modo o sistema não encolhe a janela
  // quando o teclado abre. A altura dele chega pela ponte do nativo
  // (`ponte-celular.js`, evento `seele:celular-teclado`); no navegador e no
  // iOS fica em zero e vale o `visualViewport`.
  let tecladoDoNativo = 0;
  // Novo e Amigos são janelas independentes do Início e da sessão.
  const folhasDoTeclado = "#entrar-mais, #cel-lugar-camada";
  function acompanharOTeclado(evento) {
    const campo = document.activeElement;
    const escrevendo = !!campo && (campo.tagName === "TEXTAREA" || campo.tagName === "INPUT");
    // Contra a altura da raiz, e não a da janela: no Safari do iOS o
    // `innerHeight` encolhe junto com o teclado (medido no iOS 27: 714 sem ele,
    // 384 com ele, e o `clientHeight` da raiz em 714 nos dois).
    const altura = Math.min(vista.height, raiz.clientHeight - tecladoDoNativo);
    // Um toque no botão tira o foco do campo antes do clique. Se a tela
    // crescer nesse intervalo, o toque erra o alvo. Espere o teclado sumir.
    // Desconte o zoom para não confundir a ampliação com o teclado.
    const encolheu = tecladoDoNativo > 120 || vista.height * vista.scale < raiz.clientHeight - 120;
    const aberto = encolheu && (escrevendo || sessao.hasAttribute("data-teclado"));
    for (const tela of [...telasDoTeclado, ...document.querySelectorAll(folhasDoTeclado)]) {
      tela.toggleAttribute("data-teclado", aberto);
      if (aberto) {
        tela.style.setProperty("--cel-visivel", `${altura}px`);
        tela.style.setProperty("--cel-visivel-topo", `${vista.offsetTop}px`);
      }
    }
    // Depois do foco e de cada mudança de altura, sem desfazer a rolagem manual.
    const folha = escrevendo && campo.closest(folhasDoTeclado);
    const conversa = aberto && escrevendo && campo.matches("#campo-mensagem, #campo-busca");
    if ((folha || conversa) && evento?.type !== "scroll") {
      requestAnimationFrame(() => {
        if (campo !== document.activeElement) return;
        // Sem teclado, o título de Novo volta a ficar preso no alto. O
        // convite é o primeiro campo e não pode ficar por baixo dele.
        if (!aberto && campo.id === "entrar-mais-campo") folha.querySelector(".adicionar-caixa").scrollTop = 0;
        // Ao reduzir uma caixa de várias linhas, revele o cursor se ficou
        // no fim, sem deslocar quem está corrigindo o começo da mensagem.
        if (campo.id === "campo-mensagem" && campo.selectionStart === campo.value.length) {
          campo.scrollTop = campo.scrollHeight;
        }
        campo.scrollIntoView({ block: "nearest", inline: "nearest" });
      });
    }
  }
  if (vista) {
    vista.addEventListener("resize", acompanharOTeclado);
    vista.addEventListener("scroll", acompanharOTeclado);
    document.addEventListener("focusin", acompanharOTeclado);
    document.addEventListener("focusout", () => requestAnimationFrame(acompanharOTeclado));
    document.addEventListener("seele:celular-teclado", (evento) => {
      const altura = Number(evento.detail?.altura);
      tecladoDoNativo = Number.isFinite(altura) && altura > 0 ? altura : 0;
      acompanharOTeclado();
    });
  }

  // -------------------------------------------------------------- o voltar
  //
  // O voltar do aparelho (o botão do Android, o gesto do Safari) fecha a camada
  // de cima, e não a página: recarregar ou sair dela derruba a sessão.
  //
  // Uma entrada só no `history` enquanto houver camada aberta, e não uma por
  // camada. O `history.back()` é assíncrono: com uma entrada por camada, fechar
  // uma por outro caminho e abrir outra em seguida fazia o voltar atrasado tirar
  // a entrada da nova, e o fechamento dela saía da página (medido na bancada).
  //
  // - o voltar fecha a de cima, e rearma a entrada se ainda houver outra;
  // - fechar por outro caminho tira a camada da pilha; só a última devolve a
  //   entrada, com um voltar nosso, e uma camada que abrir antes de ele chegar
  //   espera por ele para rearmar.

  const pilha = [];
  let armado = false;
  let voltaNossa = false;
  function armar() {
    if (armado || voltaNossa || !pilha.length) return;
    history.pushState({ celular: true }, "");
    armado = true;
  }
  window.addEventListener("popstate", () => {
    armado = false;
    if (voltaNossa) voltaNossa = false;
    else pilha.pop()?.fechar();
    armar();
  });
  function empilhar(fecharPeloVoltar) {
    const entrada = { fechar: fecharPeloVoltar };
    pilha.push(entrada);
    armar();
    return () => {
      const onde = pilha.lastIndexOf(entrada);
      if (onde < 0) return;
      pilha.splice(onde, 1);
      if (!pilha.length && armado) {
        armado = false;
        voltaNossa = true;
        history.back();
      }
    };
  }
  CELULAR.registrar("empilhar", empilhar);

  // ------------------------------------------ o anel de foco é do teclado
  //
  // Uma tela que abre põe o foco num botão (o desktop faz isso para quem usa
  // teclado), e sem tecla nenhuma apertada o navegador acende o anel: no
  // celular ele parecia uma seleção («?» e «Áudio» nasciam laranja; design-
  // celular, D22). A marca diz como a pessoa está usando: tocar apaga o anel,
  // e as teclas de andar (Tab, setas, Enter, espaço, Esc) o devolvem — quem
  // liga um teclado ao celular continua vendo onde está.
  document.documentElement.dataset.celEntrada = "toque";
  const TECLAS_DE_ANDAR = new Set(["Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Enter", " ", "Escape", "Home", "End"]);
  addEventListener("keydown", (evento) => {
    if (TECLAS_DE_ANDAR.has(evento.key) && document.documentElement.dataset.celEntrada !== "teclado") document.documentElement.dataset.celEntrada = "teclado";
  }, true);
  addEventListener("pointerdown", (evento) => {
    if (evento.pointerType !== "mouse" && document.documentElement.dataset.celEntrada !== "toque") document.documentElement.dataset.celEntrada = "toque";
  }, true);
})();

// **O que rola alcança o teclado** (WCAG 2.1.1; axe `scrollable-region-focusable`):
// a conversa e o painel dos Ajustes rolam e podem não ter nada focável dentro
// (mensagens só de texto, a seção do perfil). Com `tabindex` e nome, o teclado
// externo e o leitor de tela entram e rolam; no toque o anel não acende
// (`data-cel-entrada`, acima).
(() => {
  if (document.documentElement.dataset.casca !== "celular") return;
  const abas = FRASES_DO_CELULAR.voz.abas;
  for (const [no, nome] of [
    [document.getElementById("lista-mensagens"), abas.conversa],
    [document.querySelector("#tela-server .server-painel"), abas.ajustes],
  ]) {
    if (!no) continue;
    no.tabIndex = 0;
    if (no.tagName === "DIV") no.setAttribute("role", "region");
    no.setAttribute("aria-label", nome);
  }

  // **O fim com a marca** (t6f): os dois quadrados do «sem ligação» do desktop
  // pareciam imagem quebrada no celular. A Chama parada, a mesma da tela de
  // entrar, no lugar deles; desenho, sem nome para o leitor de tela.
  const simboloDoFim = document.querySelector("#tela-fim .fim-simbolo");
  if (simboloDoFim) {
    const chama = document.createElement("img");
    chama.className = "cel-fim-simbolo";
    chama.src = "marca-simbolo.svg";
    chama.alt = "";
    simboloDoFim.before(chama);
  }
})();
