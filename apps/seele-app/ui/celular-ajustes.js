// SEELE — a aba AJUSTES do celular (F8).
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §2.2.
//
// AJUSTES é a tela de CONFIGURAÇÕES do desktop (`#tela-server`, de
// tela-server.js), aberta pelo `abrirServer` de sempre e mostrada como páginas
// da aba: a lista de seções, ou uma seção com «‹ AJUSTES». Ela mora entre o
// topo e a faixa de voz, que continuam vivos: o MUDO e as outras abas ficam a um
// toque. Sair da aba fecha a tela pelo `fecharServer` de sempre.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const sessao = document.getElementById("tela-sessao");
  const camada = document.getElementById("tela-server");
  // A aba mantém voz e navegação acessíveis fora da camada.
  camada.setAttribute("aria-modal", "false");

  // As frases são do `frases.js` (P10): o `tests/celular.rs` confere que este
  // arquivo não escreve nenhuma.
  const PALAVRAS = FRASES_DO_CELULAR.ajustes;

  // A camada mora entre o topo e o que estiver embaixo (os avisos, a faixa e as
  // abas): as medidas vêm da moldura, e acompanham quando ela muda.
  function encaixar() {
    // **Só com a sessão à vista.** Escondida, atrás do início, tudo nela mede
    // 0: o topo dava 0 e o pé dava 0, e a camada ganhava `bottom` da altura da
    // tela. O `resize` chega ali sem ninguém pedir (a barra de endereço que
    // recolhe, o giro), e a engrenagem do início abria CONFIGURAÇÕES com 0 de
    // altura. Fora da sessão a camada é a tela inteira, como no desktop.
    if (!sessao.checkVisibility()) {
      camada.style.removeProperty("--cel-ajustes-topo");
      camada.style.removeProperty("--cel-ajustes-pe");
      return;
    }
    const topo = sessao.querySelector(".cel-topo").getBoundingClientRect().bottom;
    const pe = [...sessao.querySelectorAll(":scope > :is(#veredito, #aviso-fone, #aviso-audio, .cel-selo-da-previa, #cel-aviso-persistencia, #cel-avisos-faixa, .voz-celular, .cel-abas)")]
      .filter((e) => !e.hidden && getComputedStyle(e).display !== "none")
      .reduce((menor, e) => Math.min(menor, e.getBoundingClientRect().top), innerHeight);
    camada.style.setProperty("--cel-ajustes-topo", `${topo}px`);
    camada.style.setProperty("--cel-ajustes-pe", `${innerHeight - pe}px`);
  }
  const observador = new ResizeObserver(encaixar);
  // Tudo o que a medida lê, e os avisos do pé também: um que nasce com a camada
  // aberta a encolhe. Medido antes, sem eles: o veredito que chegava com AJUSTES
  // aberto ficava inteiro embaixo da camada, e o toque no dispensar dele caía num
  // botão de AJUSTES.
  function vigiar() {
    const partes = ":scope > :is(.cel-topo, #veredito, #aviso-fone, #aviso-audio, .cel-selo-da-previa, #cel-aviso-persistencia, #cel-avisos-faixa, .voz-celular, .cel-abas)";
    for (const parte of sessao.querySelectorAll(partes)) observador.observe(parte);
  }
  vigiar();
  // O selo da prévia é do `celular-folhas.js`, que carrega antes deste; o aviso
  // da resposta do `persist()`, do `celular-entrada.js`, que carrega depois.
  new MutationObserver(vigiar).observe(sessao, { childList: true });
  window.addEventListener("resize", encaixar);

  // Entrar na aba abre a tela, e sair dela a fecha.
  new MutationObserver(() => {
    const naAba = sessao.dataset.aba === "ajustes";
    if (naAba && camada.hidden) {
      camada.setAttribute("data-cel-pagina", "lista");
      encaixar();
      abrirServer("tela-sessao");
    } else if (!naAba && !camada.hidden) {
      fecharServer();
    }
  }).observe(sessao, { attributes: true, attributeFilter: ["data-aba"] });

  // **As duas portas da Interface 2.0 são uma aba só aqui.** No desktop a
  // engrenagem junto ao nome abre a porta pessoal e o menu do nome do servidor
  // abre a do servidor (`menu-servidor.js`), e o índice filtra pelos grupos.
  // No celular as seções saem dos grupos para os cartões desta aba (mais
  // abaixo), e AJUSTES já é o lugar único dos dois lados: a porta fica sempre
  // na `tudo` (a lista inteira, sem filtro), e o menu do nome do servidor, que abre a
  // camada de fora da aba, leva a pessoa à aba AJUSTES em vez de abrir a
  // camada solta por cima da aba SERVIDOR.
  new MutationObserver(() => {
    if (camada.dataset.porta !== "tudo") porNaPorta("tudo");
    if (camada.hidden || sessao.dataset.aba === "ajustes" || camada.dataset.celOrigem === "inicio") return;
    if (!sessao.checkVisibility()) return;
    camada.setAttribute("data-cel-pagina", "lista");
    CELULAR.ajudante("abrirAba")("ajustes");
  }).observe(camada, { attributes: true, attributeFilter: ["hidden", "data-porta"] });

  // A tela fechada por outro caminho (o Escape do desktop) devolve a pessoa à
  // tela do servidor, a raiz da sessão sem as abas (2.0.7, fatia B), e não a
  // uma aba vazia.
  new MutationObserver(() => {
    if (camada.hidden && sessao.dataset.aba === "ajustes") CELULAR.ajudante("abrirAba")("servidor");
  }).observe(camada, { attributes: true, attributeFilter: ["hidden"] });

  // **Aberta pela engrenagem do início**, a camada não tem a aba que a fecha:
  // as abas são da sessão, e o VOLTAR do desktop sai no celular. Sem isto ela
  // abria sem saída, e com SAIR DO SERVIDOR e CARGOS, que pedem um servidor.
  // A marca diz de onde ela veio; o «‹ INÍCIO» no alto da lista a fecha.
  document.getElementById("botao-server").addEventListener("click", () => {
    camada.dataset.celOrigem = "inicio";
    camada.setAttribute("data-cel-pagina", "lista");
  });
  new MutationObserver(() => {
    if (camada.hidden) delete camada.dataset.celOrigem;
  }).observe(camada, { attributes: true, attributeFilter: ["hidden"] });

  // As páginas: tocar uma seção a mostra sozinha; «‹ AJUSTES» volta à lista.
  camada.querySelector(".server-faixa").prepend(h("button", {
    class: "cel-ajustes-voltar",
    type: "button",
    "aria-label": PALAVRAS.voltarAosAjustes,
    onclick: () => {
      if (!CELULAR.ajudante("voltarNoMod")?.()) camada.setAttribute("data-cel-pagina", "lista");
    },
  }, CELULAR.icone("voltar")));
  camada.querySelector(".server-faixa-texto").prepend(h("small", { class: "cel-lugar-escopo", text: PALAVRAS.ajustes }));
  const fechar = () => h("button", { class: "cel-lugar-fechar", type: "button",
    "aria-label": FRASES_DO_CELULAR.trilho.fechar, onclick: () => fecharServer() },
    CELULAR.icone("fechar"), h("span", { text: FRASES_DO_CELULAR.trilho.fechar }));
  camada.querySelector(".server-faixa").append(fechar());
  camada.addEventListener("click", (evento) => {
    if (evento.target.closest(".server-coluna .server-secao")) camada.setAttribute("data-cel-pagina", "secao");
  });

  // Uma seção aberta é uma entrada no voltar do aparelho: o voltar volta à
  // lista. Voltar à lista por outro caminho (o «‹ AJUSTES», a aba, sair da aba)
  // tira a entrada.
  let sairDoVoltar = null;
  new MutationObserver(() => {
    const naSecao = !camada.hidden && camada.getAttribute("data-cel-pagina") === "secao";
    if (naSecao) {
      sairDoVoltar ??= CELULAR.ajudante("empilhar")(() => {
        sairDoVoltar = null;
        camada.setAttribute("data-cel-pagina", "lista");
      });
    } else {
      sairDoVoltar?.();
      sairDoVoltar = null;
    }
  }).observe(camada, { attributes: true, attributeFilter: ["data-cel-pagina", "hidden"] });

  // Você › Ajustes, o caminho de AJUSTES sem as abas de baixo (2.0.7, fatia
  // B), também abre na raiz, como o toque de novo na aba abria.
  CELULAR.registrar("ajustesNaRaiz", () => camada.setAttribute("data-cel-pagina", "lista"));

  // Tocar de novo na aba AJUSTES volta à raiz. Na captura, o ouvinte vê a aba
  // de antes do toque; o da troca de aba, no mesmo botão, vem depois.
  document.getElementById("cel-aba-ajustes").addEventListener("click", () => {
    if (sessao.dataset.aba === "ajustes") camada.setAttribute("data-cel-pagina", "lista");
  }, true);

  // ---------------------------------------------------------- SEU PERFIL
  //
  // No alto, o apelido de quem usa o aparelho, e EDITAR PERFIL, que abre o
  // perfil do desktop. A linha preserva a imagem de capa de quem usa e as
  // cores da região. A faixa de cor pessoal sem imagem fica só na ficha.

  const coluna = camada.querySelector(".server-coluna");
  const apelido = h("span", { class: "cel-perfil-apelido" });
  const iniciais = h("span", { class: "cel-perfil-retrato", "aria-hidden": "true" });
  const placa = h("div", { class: "cel-perfil-placa", dataset: { corPropria: "sim" } }, iniciais, apelido);
  const perfil = h("div", { class: "cel-perfil" },
    h("span", { class: "rotulo", text: PALAVRAS.seuPerfil }),
    placa,
    h("button", { class: "botao-fantasma cel-perfil-editar", type: "button", onclick: () => abrirPerfil() },
      PALAVRAS.editarPerfil));
  coluna.prepend(perfil);
  // Só à vista com a camada aberta pela engrenagem do início (a marca acima).
  const aoInicio = fechar();
  aoInicio.classList.add("cel-ajustes-ao-inicio");
  aoInicio.setAttribute("aria-label", PALAVRAS.voltarAoInicio);
  coluna.prepend(h("header", { class: "cel-lugar-cabeca cel-ajustes-cabeca" },
    h("div", { class: "cel-lugar-titulos" },
      h("small", { class: "cel-lugar-escopo", text: PALAVRAS.esteAparelho }),
      h("h2", { class: "cel-lugar-titulo", text: PALAVRAS.ajustes })), aoInicio));

  // A região `operador.barra` (F3, passo 8b): a tira do operador não existe no
  // celular, e a região vem para logo abaixo de SEU PERFIL. O mesmo nó, e não
  // uma cópia: o `desenharOperador` a acha pelo id a cada quadro. O teto de
  // altura é da casca (`celular-sessao.css`): o que passar rola por dentro, e
  // a gestão de MODs, mais abaixo, continua ao alcance.
  perfil.after(document.getElementById("operador-mods"));

  // ----------------------------------------------------- as seções novas
  //
  // CONEXÃO e O QUE O CELULAR NÃO FAZ entram como seções de verdade: um botão
  // `.server-secao` com o painel dele, que o `abrirSecao` do desktop mostra e
  // esconde junto com as outras.

  const painelDoDesktop = camada.querySelector(".server-painel");
  function secaoNova(id, titulo, sub, glifoDela, ...conteudo) {
    const idDoPainel = id.replace("cel-secao-", "cel-painel-");
    painelDoDesktop.append(h("section", { id: idDoPainel, class: "server-painel-secao", hidden: true }, ...conteudo));
    const botao = h("button", {
      id,
      class: "server-secao",
      type: "button",
      "data-painel": idDoPainel,
      "data-titulo": titulo,
      "data-sub": sub,
      onclick: () => abrirSecao(id),
    }, h("span", { class: "server-secao-icone" }, glifo(glifoDela)),
      h("span", { class: "server-secao-texto" }, h("span", { class: "server-secao-nome", text: titulo })));
    return h("li", {}, botao);
  }

  const fora = secaoNova("cel-secao-fora", PALAVRAS.foraDoCelular, PALAVRAS.foraDoCelularSub, "desligar",
    PALAVRAS.gruposFora(document.documentElement.dataset.nativo, globalThis.CELULAR_NATIVO?.podeMostrarTela === true).map(([grupo, itens]) => h("section", { class: "cel-fora-grupo" },
      h("h3", { class: "rotulo", text: grupo }),
      h("ul", {}, Object.values(itens).map(([nome, frase, comLink]) => h("li", {},
        h("strong", { text: nome }),
        h("p", { text: frase }),
        comLink && h("a", { class: "cel-baixar", href: PAGINA_DO_APP, target: "_blank", rel: "noopener", text: PALAVRAS.baixar })))))));

  // ---------------------------------------------- como esta página abre
  //
  // A escolha da casca à mão (D-web-3): ela fica guardada neste navegador, e a
  // ponte a lê na próxima carga, antes do critério do aparelho. Nada troca no
  // meio da sessão: trocar de casca é abrir a página de novo.

  const estadoDaEscolha = h("p", { class: "casca-estado", role: "status" });
  const pelaTela = h("button", { class: "botao-fantasma", type: "button", "data-casca-escolhida": "auto", hidden: true,
    onclick: () => escolherCasca(null) }, PALAVRAS.pelaTela);
  function guardada() {
    try {
      return localStorage.getItem("seele.casca");
    } catch {
      return null;
    }
  }
  function escolherCasca(casca) {
    try {
      if (casca === null) localStorage.removeItem("seele.casca");
      else localStorage.setItem("seele.casca", casca);
      estadoDaEscolha.textContent = PALAVRAS.valeNaProxima;
    } catch {
      estadoDaEscolha.textContent = PALAVRAS.naoGuardou;
    }
    pelaTela.hidden = guardada() === null;
  }
  pelaTela.hidden = guardada() === null;
  const comoAbre = secaoNova("cel-secao-casca", PALAVRAS.comoAbre, PALAVRAS.comoAbreSub, "atualizar",
    h("div", { class: "cel-folha-acoes" },
      h("button", { class: "botao", type: "button", "data-casca-escolhida": "larga", onclick: () => escolherCasca("larga") },
        PALAVRAS.abrirComoComputador),
      pelaTela),
    estadoDaEscolha);

  // ------------------------------------------------ pôr na tela inicial
  //
  // O celular da 1.0 é esta página, instalada pelo navegador. Onde o navegador
  // oferece o convite (Chromium), o botão o abre; onde não oferece (o Safari
  // do iOS, que só instala pelo menu de compartilhar), a seção diz o caminho.
  // O que aconteceu fica escrito: instalar em silêncio e não instalar em
  // silêncio têm a mesma cara.
  //
  // A oferta de instalação do navegador é guardada **aqui**, e não na ponte: a
  // ponte não ouve evento nenhum da janela (`bancada/ponte-web.cjs`, «a
  // marca»). O navegador só a faz depois de a página carregar e de ler o
  // manifesto, e este arquivo já rodou a essa altura.
  const instalacaoDaPagina = { oferta: null, instalada: jaEstaInstalada() };
  window.addEventListener("beforeinstallprompt", (evento) => {
    evento.preventDefault();
    instalacaoDaPagina.oferta = evento;
    desenharAInstalacao();
  });
  window.addEventListener("appinstalled", () => {
    instalacaoDaPagina.oferta = null;
    instalacaoDaPagina.instalada = true;
    desenharAInstalacao();
  });
  const estadoDaInstalacao = h("p", { class: "casca-estado", role: "status" });
  const botaoDeInstalar = h("button", {
    class: "botao",
    type: "button",
    onclick: async () => {
      const oferta = instalacaoDaPagina.oferta;
      if (!oferta) return;
      instalacaoDaPagina.oferta = null;
      botaoDeInstalar.hidden = true;
      try {
        await oferta.prompt();
        const { outcome } = await oferta.userChoice;
        estadoDaInstalacao.textContent = outcome === "accepted" ? PALAVRAS.instalarFeito : PALAVRAS.instalarDesistiu;
      } catch {
        estadoDaInstalacao.textContent = PALAVRAS.instalarPeloMenu;
      }
    },
  }, PALAVRAS.instalarAgora);
  function desenharAInstalacao() {
    botaoDeInstalar.hidden = instalacaoDaPagina.instalada || !instalacaoDaPagina.oferta;
    if (instalacaoDaPagina.instalada) estadoDaInstalacao.textContent = PALAVRAS.instalarJaEsta;
    else if (instalacaoDaPagina.oferta) estadoDaInstalacao.textContent = "";
    else if (!estadoDaInstalacao.textContent) estadoDaInstalacao.textContent = eDoIos() ? PALAVRAS.instalarNoIos : PALAVRAS.instalarPeloMenu;
  }
  desenharAInstalacao();
  const instalar = secaoNova("cel-secao-instalar", PALAVRAS.instalar, PALAVRAS.instalarSub, "peca",
    h("div", { class: "cel-folha-acoes" }, botaoDeInstalar),
    estadoDaInstalacao);

  // --------------------------------------------------- a lista do celular
  //
  // As seções do desktop que o celular tem, na ordem do spec, com os nomes do
  // celular. As que são só do app (atalhos de teclado, a porta de quem hospeda,
  // versões, o caminho entre pares, a atualização) ficam nos grupos do
  // desktop, que o celular não mostra.

  function renomear(id, titulo) {
    const botao = document.getElementById(id);
    botao.setAttribute("data-titulo", titulo);
    botao.querySelector(".server-secao-nome").textContent = titulo;
  }
  renomear("secao-audio", PALAVRAS.audio);
  renomear("secao-servidor", PALAVRAS.esteServidor);
  renomear("secao-mods", PALAVRAS.modsDesteServidor);
  renomear("secao-identidade", PALAVRAS.seuPerfilAqui);
  // A seção do perfil, com as palavras do celular: o título do bloco e a
  // frase fixa de baixo (o glossário: «identidade» é «seu perfil neste
  // aparelho»).
  const blocoDoPerfil = document.getElementById("server-identidade-frase")?.closest(".server-bloco");
  if (blocoDoPerfil) {
    blocoDoPerfil.querySelector(".server-bloco-nome").textContent = PALAVRAS.seuNome;
    const fixa = document.getElementById("server-identidade-frase").nextElementSibling;
    if (fixa?.classList.contains("server-frase")) fixa.textContent = PALAVRAS.perfilAquiNota;
  }
  // A frase do nome é escrita pelo desktop a cada abertura da seção
  // (`tela-server.js`); aqui ela é trocada pela do celular, pelo sentido.
  const fraseDoNome = document.getElementById("server-identidade-frase");
  if (fraseDoNome) {
    const trocar = () => {
      const texto = fraseDoNome.textContent;
      if (!texto.includes("identidade")) return;
      porOTexto(fraseDoNome, texto.includes("reservado") ? PALAVRAS.nomeReservado : PALAVRAS.nomeLivre);
    };
    new MutationObserver(trocar).observe(fraseDoNome, { childList: true, characterData: true, subtree: true });
    trocar();
  }

  // A frase do estado da conta nasce «—» até o desktop a escrever; no celular
  // o traço solto parecia um campo vazio no alto do cartão (t6f). Ela só
  // aparece com texto.
  const estadoDaConta = document.getElementById("conta-estado");
  if (estadoDaConta) {
    const mostrarSeTiver = () => {
      const vazio = ["", "—"].includes(estadoDaConta.textContent.trim());
      if (estadoDaConta.hidden !== vazio) estadoDaConta.hidden = vazio;
    };
    new MutationObserver(mostrarSeTiver).observe(estadoDaConta, { childList: true, characterData: true, subtree: true });
    mostrarSeTiver();
  }

  const doDesktop = (id) => document.getElementById(id).closest("li");

  // **A CONTA, primeira da lista** (design-celular, D1 e D2; o dono: «quem
  // tem conta pode entrar estando na tela inicial OU dentro de um servidor»).
  // No navegador é a aba de entrar da página (`conta-web.js`, que a revela);
  // no app nativo, a do app (`secao-conta`). A mesma seção nos dois lugares:
  // a lista de AJUSTES é a mesma no início e dentro do servidor.
  const idDaConta = typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI ? "secao-conta-web" : "secao-conta";
  renomear(idDaConta, PALAVRAS.conta);
  function abrirConta() {
    if (!sessao.hidden && sessao.checkVisibility()) CELULAR.ajudante("abrirAba")("ajustes");
    else if (camada.hidden) document.getElementById("botao-server").click();
    // Depois que a camada abriu (o observador da aba a abre numa microtarefa).
    setTimeout(() => document.getElementById(idDaConta)?.click(), 0);
  }
  CELULAR.registrar("abrirConta", abrirConta);
  // No alto do início, ao lado da engrenagem: ENTRAR (ou CONTA, já dentro).
  //
  // **De quem é a conta.** No navegador, a da página (`contaDaPagina`, de
  // `conta-web.js`, com a lembrada retomada em `contaRetomada`); no app
  // nativo, a do app, que só a ponte lê (`CELULAR_NATIVO.contaAberta`). Até a
  // 2.0.7 o app lia a da página, que lá nunca está aberta: o iPhone do dono
  // dizia «Entrar» com a conta dentro (relato de 07/12).
  //
  // **Lendo, o botão não diz nada** (`data-conta="lendo"`): ocupa o lugar,
  // invisível e fora do toque e do leitor de tela, até a resposta. Nem
  // «Entrar» piscando para quem tem conta, nem «Conta» antes da hora. Sem
  // resposta (o disco do app recusou), CONTA: abre a mesma seção, que diz o
  // que houve, e não afirma «fora» a quem pode estar dentro.
  const entrarNaConta = h("button", { id: "cel-entrar-conta", class: "botao-fantasma cel-entrar-conta", type: "button", onclick: abrirConta, "data-conta": "lendo" },
    PALAVRAS.entrarNaConta);
  document.getElementById("botao-server").before(entrarNaConta);
  const naPagina = typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI;
  async function lerAConta() {
    if (naPagina) {
      if (typeof contaDaPagina !== "function") return "fora";
      const conta = contaDaPagina();
      if (typeof contaRetomada !== "undefined") await contaRetomada;
      return conta.ler().estado === "dentro" ? "dentro" : "fora";
    }
    const lerNoApp = globalThis.CELULAR_NATIVO?.contaAberta;
    if (typeof lerNoApp !== "function") return "fora";
    try {
      return (await lerNoApp()) ? "dentro" : "fora";
    } catch {
      return "indefinida";
    }
  }
  let leitura = 0;
  async function desenharEntrarNaConta() {
    const minha = ++leitura;
    const estado = await lerAConta();
    // Uma leitura mais nova já respondeu, ou vai responder: a velha não pinta.
    if (minha !== leitura) return;
    porOTexto(entrarNaConta, estado === "fora" ? PALAVRAS.entrarNaConta : PALAVRAS.conta);
    if (entrarNaConta.dataset.conta !== estado) {
      entrarNaConta.dataset.conta = estado;
      document.dispatchEvent(new CustomEvent("seele:celular-conta-lida", { detail: { estado } }));
    }
  }
  CELULAR.registrar("estadoDaConta", () => entrarNaConta.dataset.conta);
  // A conta da página avisa a cada mudança; a do app, quando CONFIGURAÇÕES ›
  // CONTA entra, sai ou troca de pessoa (`pintarConta`, `camada-conta.js`),
  // quando a espera longa do Rust traz mudança (a ponte), e na volta do app à
  // frente (a sessão pode ter vencido com ele no fundo).
  document.addEventListener("seele:conta-web", desenharEntrarNaConta);
  document.addEventListener("seele:servidores-da-conta", desenharEntrarNaConta);
  document.addEventListener("seele:celular-conta", desenharEntrarNaConta);
  document.addEventListener("seele:celular-vista", (evento) => {
    if (evento.detail?.estado === "frente") desenharEntrarNaConta();
  });
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", desenharEntrarNaConta);
  else desenharEntrarNaConta();

  // A lista do Ramal segue a ordem de leitura e de toque. As seções
  // do servidor só aparecem quando o servidor as oferece.
  const noApp = !!document.documentElement.dataset.nativo;
  const versao = h("p", { class: "nota", hidden: true });
  if (noApp && typeof window.__TAURI__?.app?.getVersion === "function") {
    window.__TAURI__.app.getVersion().then(v => {
      versao.textContent = PALAVRAS.versao(v);
      versao.hidden = false;
    }).catch(() => {}); // A página e algumas pontes não informam a versão.
  }
  const aparelho = secaoNova("cel-secao-aparelho", PALAVRAS.esteAparelho, PALAVRAS.aparelhoNota, "tela",
    h("h3", { class: "server-bloco-nome", text: noApp ? PALAVRAS.appInstalado : PALAVRAS.recursosDoApp }),
    versao, h("p", { text: noApp ? PALAVRAS.recursosNativos : PALAVRAS.recursosPagina }),
    noApp ? h("p", { class: "nota", text: PALAVRAS.servicosNoCelular }) :
      [instalar, comoAbre].map(li => h("button", { class: "cel-linha", type: "button",
        onclick: () => li.querySelector("button").click() }, li.querySelector("button").dataset.titulo, CELULAR.icone("seta"))));

  // Os blocos de Áudio são os mesmos, com as preferências e os eventos já
  // ligados. No celular, os alertas e as notificações têm sua própria seção.
  const notificacoes = document.getElementById("notificacoes-bloco");
  notificacoes.querySelector('label[for="notificacoes-ligadas"] span').textContent = PALAVRAS.mencoesELigacoes;
  notificacoes.querySelector(".server-campo > .nota:not([id])").textContent = PALAVRAS.notasAvisos;
  const avisos = secaoNova("cel-secao-avisos", PALAVRAS.avisos, PALAVRAS.secoes["cel-secao-avisos"], "salaDeVoz",
    document.getElementById("alertas-bloco"), notificacoes);

  coluna.append(h("ul", { class: "cel-ajustes-lista" },
    doDesktop(idDaConta),
    doDesktop("secao-identidade"),
    doDesktop("secao-audio"),
    doDesktop("secao-aparencia"),
    avisos,
    doDesktop("secao-servidor"),
    // Cargos e Perfis abrem suas próprias folhas por cima da conversa.
    typeof abrirCargos === "function" && h("li", {}, h("button", {
      class: "cel-ajustes-acao cel-cargos",
      type: "button",
      onclick: () => {
        fecharServer();
        abrirCargos({});
      },
    }, h("span", { class: "server-secao-icone" }, glifo("chave")),
      h("span", { class: "server-secao-texto" }, h("span", { class: "server-secao-nome", text: PALAVRAS.cargos })))),
    doDesktop("secao-mods"),
    h("li", { class: "cel-perfis-item", hidden: true }, h("button", {
      class: "cel-ajustes-acao cel-perfis",
      type: "button",
      // A camada de AJUSTES fecha antes, como a de CARGOS: a folha sobe sobre a sessão.
      onclick: () => {
        fecharServer();
        abrirDiretorioDosPerfis();
      },
    }, h("span", { class: "server-secao-icone" }, glifo("linhas")),
      h("span", { class: "server-secao-texto" }, h("span", { class: "server-secao-nome", text: PALAVRAS.perfis }))))),
  h("ul", { class: "cel-ajustes-lista" },
    aparelho,
    fora,
    instalar,
    comoAbre,
    h("li", {}, h("button", { class: "cel-ajustes-acao cel-sobre", type: "button", onclick: () => abrirAjuda() },
      h("span", { class: "server-secao-icone" }, glifo("comando")),
      h("span", { class: "server-secao-texto" }, h("span", { class: "server-secao-nome", text: PALAVRAS.sobre }))))),
  h("ul", { class: "cel-ajustes-lista cel-ajustes-saida" },
    h("li", {}, h("button", {
      class: "cel-ajustes-acao cel-sair-do-servidor",
      type: "button",
      // O mesmo caminho do SAIR DO SERVIDOR do operador de quem não hospeda, e
      // o celular nunca hospeda.
      onclick: () => sairDoServidorParaAEntrada(),
    }, h("span", { class: "server-secao-icone" }, glifo("sair")),
      h("span", { class: "server-secao-texto" }, h("span", { class: "server-secao-nome", text: PALAVRAS.sairDoServidor }))))));

  // O modo de voz do celular: SEGURAR PARA FALAR ou VOZ. O botão TECLA do
  // desktop já manda o PushToTalk, que no celular é o SEGURE da faixa; o ABERTO
  // não aparece (spec, §2.3).
  // A faixa de contexto diz o botão que se segura, e não a tecla: o celular não
  // tem ESPAÇO. Os outros modos dizem o que o desktop diz.
  for (const botao of coluna.querySelectorAll(".cel-ajustes-lista button")) {
    const dica = PALAVRAS.secoes[botao.id]
      || (botao.classList.contains("cel-cargos") && PALAVRAS.detalheCargos)
      || (botao.classList.contains("cel-perfis") && PALAVRAS.detalhePerfis)
      || (botao.classList.contains("cel-sobre") && PALAVRAS.detalheSobre)
      || (botao.classList.contains("cel-sair-do-servidor") && PALAVRAS.detalheSaida);
    if (dica) botao.querySelector(".server-secao-texto")?.append(h("small", { class: "cel-dica-secao", text: dica }));
  }

  const ajuda = document.getElementById("ajuda");
  ajuda.querySelector(".ajuda-cabeca").prepend(h("small", { class: "cel-lugar-escopo", text: PALAVRAS.ajuda }));
  const botaoAjuda = document.getElementById("ajuda-fechar");
  botaoAjuda.replaceChildren(CELULAR.icone("fechar"), FRASES_DO_CELULAR.trilho.fechar);
  botaoAjuda.classList.add("cel-lugar-fechar");
  ajuda.querySelector(".ajuda-titulo").textContent = PALAVRAS.sobre;
  ajuda.querySelector(".ajuda-corpo").tabIndex = 0;
  ajuda.querySelector(".ajuda-corpo").prepend(h("p", { class: "cel-ajuda-uso", text: PALAVRAS.ajudaDeUso }));

  const cargos = document.getElementById("cargos");
  const fecharCargos = document.getElementById("cargos-fechar");
  if (cargos && fecharCargos) {
    fecharCargos.replaceChildren(CELULAR.icone("fechar"), FRASES_DO_CELULAR.trilho.fechar);
    fecharCargos.classList.add("cel-lugar-fechar");
    cargos.querySelector(".cargos-titulos").append(fecharCargos);
    document.getElementById("cargos-titulo").textContent = PALAVRAS.cabecalhoCargos;
  }

  CASCA.fraseDoModo = (modo, doDesktop) => (modo === "PushToTalk" ? PALAVRAS.modoSegurar : doDesktop);

  const tecla = document.getElementById("server-modo-tecla");
  tecla.querySelector(".server-modo-nome").textContent = PALAVRAS.segurarParaFalar;
  document.getElementById("server-modo-voz").querySelector(".server-modo-nome").textContent = PALAVRAS.aoFalar;
  // A Aparência, com as palavras do celular (D16): os dois cartões fixos.
  const [tema, contraste] = document.querySelectorAll("#painel-aparencia .aparencia-cartao");
  if (tema) {
    tema.querySelector(".aparencia-nome").textContent = PALAVRAS.temaNome;
    tema.querySelector(".nota").textContent = PALAVRAS.temaNota;
  }
  if (contraste) contraste.querySelector(".nota").textContent = PALAVRAS.contrasteNota;

  CASCA.depoisDeDesenhar.push((snapshot) => {
    // O nome exibido do perfil oficial, quando há; o apelido segue o do operador.
    const exibido = typeof perfilOficial === "function" ? perfilOficial(snapshot.me)?.nome_exibido?.trim() : "";
    porOTexto(apelido, exibido || document.getElementById("operador-nome").textContent);
    // A foto e a capa pela mesma precedência da tela inteira (§5.2). A inicial
    // vai como argumento: escrita antes, ela era apagada em seguida por quem
    // tem foto, duas trocas a cada quadro.
    vestirAvatar(iniciais, snapshot.me, (snapshot.nickname || "?").trim().charAt(0).toUpperCase());
    vestirCapa(placa, snapshot.me);
    const entrada = coluna.querySelector(".cel-perfis-item");
    if (entrada) entrada.hidden = !(typeof perfisOficiaisDisponiveis === "function" && perfisOficiaisDisponiveis());
  });
})();

// ------------------------------------------------- a faixa de avisos do pé

/**
 * Os avisos do pé da sessão no celular (o veredito de identidade, o fone, o áudio, a identidade guardada) eram quatro faixas fixas, cada uma com o texto inteiro
 * e o `dispensar`: três juntas tomavam ~40% da altura e a impressão digital inteira ia ao painel principal. Agora:
 *
 *   - quem protege (o veredito de identidade, e a resposta de persistência que alerta) fica SEMPRE à vista, em resumo de uma linha;
 *   - os que só informam (o fone, o áudio, a persistência «concedida») são recolhidos numa faixa «N AVISOS» com ABRIR/FECHAR;
 *   - aberta, a pilha tem altura máxima e rola dentro dela, e a faixa de voz abaixo nunca é coberta;
 *   - o texto continua o mesmo (de `frases.js`) e o `dispensar` de cada um continua onde o produto o dá; só a apresentação muda.
 */
(function faixaDeAvisos() {
  const sessao = document.getElementById("tela-sessao");
  if (!sessao || typeof FRASES_AVISOS_DO_CELULAR === "undefined") return;
  const f = FRASES_AVISOS_DO_CELULAR;
  const ids = ["veredito", "aviso-audio", "cel-aviso-persistencia"];

  // A IMPRESSÃO DIGITAL nunca inteira no painel principal: no aviso do veredito CADA uma vira «começo…fim», e o botão «ver inteira» (no
  // próprio aviso, com aria-expanded e aria-controls) mostra e oculta o texto com TODAS inteiras. O texto do produto não muda; só a
  // apresentação. **Todas, e não a primeira** (revisão de 30/11/2026): a única faixa que sobrou, a do `InviteDisagrees`, traz dois códigos
  // (o esperado e o recebido), e quem compara precisa dos dois.
  //
  // **A verdade é o texto VIGENTE do aviso.** Nada é guardado fora dele: o que o botão revela é o texto que estava no aviso quando foi
  // abreviado (`texto.dataset.inteira`), e só vale enquanto o texto do aviso continua sendo a forma curta dele (`texto.dataset.curta`) ou
  // ele mesmo. Se o texto trocou para outro com impressões, ele é reconciliado do zero (curto de novo, botão ligado ao texto novo); se
  // trocou para um texto sem impressão, o estado é descartado e o botão some. A forma curta NUNCA é apresentada como a impressão: o botão
  // diz que ela está abreviada.
  //
  // Escreve só quando a forma muda: depois de abreviado, o texto não casa mais com 64 hexadecimais, e o observador não tem o que reescrever.
  const HEX64 = /[0-9a-fA-F]{64}/;
  const HEX64_TODOS = /[0-9a-fA-F]{64}/g;
  const curta = (h) => `${h.slice(0, 8)}…${h.slice(-8)}`;
  const abreviar = (texto) => texto.replace(HEX64_TODOS, curta);
  function descartarAImpressao(texto, botao) {
    if (texto && "inteira" in texto.dataset) delete texto.dataset.inteira;
    if (texto && "curta" in texto.dataset) delete texto.dataset.curta;
    if ("impressao" in sessao.dataset) delete sessao.dataset.impressao;
    if (botao && !botao.hidden) botao.hidden = true;
  }
  function impressaoNoAviso() {
    const texto = document.getElementById("veredito-texto");
    const aviso = document.getElementById("veredito");
    if (!texto || !aviso) return;
    const botao = document.getElementById("veredito-ver-inteira");
    if (aviso.hidden) return descartarAImpressao(texto, botao);
    const vigente = texto.textContent;
    let valor = null;
    if (HEX64.test(vigente)) {
      // O texto vigente traz impressões inteiras: é dele que vem o valor. Expandido só se a pessoa pediu para ESTE texto.
      valor = vigente;
      if (!(sessao.dataset.impressao === "inteira" && texto.dataset.inteira === vigente)) {
        texto.dataset.inteira = vigente;
        texto.dataset.curta = abreviar(vigente);
        delete sessao.dataset.impressao;
        texto.textContent = texto.dataset.curta;
      }
    } else if (texto.dataset.inteira && vigente === texto.dataset.curta) {
      valor = texto.dataset.inteira; // ainda o mesmo texto, abreviado
    }
    if (!valor) return descartarAImpressao(texto, botao);
    let b = botao;
    if (!b) {
      b = document.createElement("button");
      b.type = "button";
      b.id = "veredito-ver-inteira";
      b.className = "botao-fantasma";
      b.setAttribute("aria-controls", "veredito-texto");
      b.addEventListener("click", () => {
        const { inteira: v, curta: c } = texto.dataset;
        if (!v || !c) return;
        const inteira = sessao.dataset.impressao === "inteira";
        // Troca só o texto vigente: se ele não é a forma esperada, não há o que mostrar e o estado é reconciliado.
        const de = inteira ? v : c;
        const para = inteira ? c : v;
        if (texto.textContent !== de) return organizar(null);
        // A marca antes do texto: o observador que a escrita dispara já acha o texto inteiro pedido.
        sessao.dataset.impressao = inteira ? "curta" : "inteira";
        texto.textContent = para;
        organizar(null);
      });
      aviso.insertBefore(b, document.getElementById("veredito-fechar"));
    }
    const inteira = sessao.dataset.impressao === "inteira";
    const rotulo = inteira ? f.ocultar : f.verInteira;
    if (b.textContent !== rotulo) b.textContent = rotulo;
    const dizer = inteira ? f.ocultarRotulo : f.verInteiraRotulo;
    if (b.getAttribute("aria-label") !== dizer) b.setAttribute("aria-label", dizer);
    if (b.getAttribute("aria-expanded") !== String(inteira)) b.setAttribute("aria-expanded", String(inteira));
    if (b.hidden) b.hidden = false;
  }

  // **Sem laço**: a faixa mora dentro da `#tela-sessao`, que este observador vigia. Escrever nela sem comparar (o `hidden`, o
  // texto) gerava um registro novo a cada escrita, e o `organizar` se chamava para sempre: a página nem chegava ao
  // DOMContentLoaded (pwa-curto-11, tela branca). Os registros da PRÓPRIA faixa são ignorados, e cada escrita só acontece
  // quando o valor muda.
  function organizar(registros) {
    impressaoNoAviso();
    for (const id of ids) {
      const e = document.getElementById(id);
      if (!e) continue;
      if (id === "cel-aviso-persistencia" && e.dataset.resposta === "concedida" && !e.hidden) e.hidden = true;
      // `classList.remove` de uma classe que não está reescreve o `class` do
      // mesmo jeito: uma mutação por aviso a cada `hidden` escrito na sessão.
      if (e.classList.contains("cel-aviso-recolhido")) e.classList.remove("cel-aviso-recolhido");
    }

  }

  new MutationObserver(organizar).observe(sessao, { subtree: true, childList: true, attributes: true, attributeFilter: ["hidden", "data-resposta"], characterData: true });
  organizar(null);
})();
