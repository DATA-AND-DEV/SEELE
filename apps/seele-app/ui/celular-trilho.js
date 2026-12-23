// SEELE — o trilho de lugares e o Início do protótipo (2.0.7, marco 2).
//
// Decisão do Alexandre de 11/12/2026: «o protótipo manda». O protótipo é
// `portfolio-design-2026-12-11/celular/` (`app.js`, `renderTrilho` e
// `renderInicio`; `folhas.js`, `novo`, `hospedar`, `amigos` e `voce`).
//
// **O trilho** fica no alto do Início e da sessão, no lugar da faixa escura de
// cima: Início, um lugar por servidor aberto, Novo, e, do outro lado, Amigos e
// Você. É só navegação sobre o que já existe:
//
// - os servidores abertos são as sessões que a página já mantém
//   (`sessoesNaTela`, `camada-sessoes.js`, contrato E3: várias sessões vivas
//   ao mesmo tempo, a voz numa só);
// - ir a um servidor é o `verSessao` de sempre, e voltar ao Início é o
//   `irParaAEntradaSemSair`, que não sai de servidor nenhum;
// - Novo é a janela «Adicionar um servidor» de sempre (`#entrar-mais`:
//   convite, prévia, entrar), vestida de folha;
// - Amigos e Você são folhas com os nós de sempre (o código, os amigos, o
//   perfil, os ajustes, a conta, a ajuda).
//
// Nenhum `invoke` (G5) e nenhuma frase escrita aqui (P10): as palavras vêm de
// `FRASES_DO_CELULAR.trilho` e das frases de sempre.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const PALAVRAS = FRASES_DO_CELULAR.trilho;
  const AJUSTES = FRASES_DO_CELULAR.ajustes;
  const doDesktop = (id) => document.getElementById(id);
  const boot = doDesktop("tela-boot");
  const sessao = doDesktop("tela-sessao");

  const fim = doDesktop("tela-fim");
  const naSessao = () => !sessao.hidden;
  const telaAVista = () => [...document.querySelectorAll("section.tela")].find((tela) => !tela.hidden) ?? null;
  const sessoesAbertasAgora = () => (typeof sessoesAbertas === "function" ? sessoesAbertas() : []);
  const sessaoDaVista = () => sessoesAbertasAgora().find((s) => s.na_vista) ?? null;

  /** Uma linha do protótipo (`.linha`): ícone, título e apoio, e a seta. */
  function linhaSeta(icone, titulo, sub, fazer) {
    return h("button", { class: "cel-linha", type: "button", onclick: fazer },
      CELULAR.icone(icone, { classe: "cel-icone cel-linha-icone" }),
      h("span", { class: "cel-linha-texto" },
        h("b", { text: titulo }),
        sub ? h("small", { text: sub }) : null),
      CELULAR.icone("seta", { classe: "cel-icone cel-linha-seta" }));
  }

  // ------------------------------------------------------------- as folhas
  //
  // A regra única do protótipo (`folhas.js`): a folha sobe do pé; no alto, o
  // escopo pequeno, o título e FECHAR à direita; ‹ volta um nível quando ela
  // veio de outra. O véu, o Esc e o voltar do aparelho fecham. Cada folha tem
  // o próprio corpo, que nunca sai da página: os nós emprestados (o código e
  // os amigos) continuam achados pelo id quando ela está fechada.

  const escopoDaFolha = h("small", { class: "cel-lugar-escopo" });
  const tituloDaFolha = h("h2", { id: "cel-lugar-titulo", class: "cel-lugar-titulo", tabindex: "-1" });
  const voltarDaFolha = h("button", { class: "cel-lugar-voltar", type: "button", "aria-label": PALAVRAS.voltar, hidden: true },
    CELULAR.icone("voltar"));
  const fecharDaFolha = h("button", { class: "cel-lugar-fechar", type: "button", onclick: () => fecharFolha() },
    CELULAR.icone("fechar"), PALAVRAS.fechar);
  const folha = h("section", {
    id: "cel-lugar-folha",
    class: "cel-lugar-folha",
    role: "dialog",
    "aria-modal": "true",
    "aria-labelledby": "cel-lugar-titulo",
  }, h("header", { class: "cel-lugar-cabeca" },
    voltarDaFolha,
    h("div", { class: "cel-lugar-titulos" }, escopoDaFolha, tituloDaFolha),
    fecharDaFolha));
  const veu = h("button", { class: "cel-lugar-veu", type: "button", tabindex: "-1", "aria-label": PALAVRAS.fechar, onclick: () => fecharFolha() });
  const camada = h("div", { id: "cel-lugar-camada", class: "cel-lugar-camada", hidden: true }, veu, folha);
  document.body.append(camada);

  /** O corpo e o pé de cada folha, montados uma vez. */
  const corpos = {};
  const pes = {};
  function corpoDa(tipo, ...filhos) {
    corpos[tipo] = h("div", { class: "cel-lugar-corpo", dataset: { lugar: tipo }, hidden: true }, ...filhos);
    folha.append(corpos[tipo]);
    return corpos[tipo];
  }
  function peDa(tipo, ...filhos) {
    pes[tipo] = h("div", { class: "cel-lugar-pe", dataset: { lugar: tipo }, hidden: true }, ...filhos);
    folha.append(pes[tipo]);
    return pes[tipo];
  }

  /** O título e o escopo de cada folha, lidos ao abrir. */
  const CABECAS = {
    hospedar: () => [PALAVRAS.hospedar, AJUSTES.foraDoCelular],
    amigos: () => [PALAVRAS.amigosEscopo, PALAVRAS.amigos],
    voce: () => [PALAVRAS.voce, nomeDaPessoa() || PALAVRAS.voce],
    camera: () => [FRASES_DO_CELULAR.voz.suaChamada, FRASES_DO_CELULAR.voz.camera],
    compartilhar: () => [FRASES_DO_CELULAR.voz.suaChamada, FRASES_DO_CELULAR.voz.compartilharTela],
    modos: () => [FRASES_DO_CELULAR.voz.suaChamada, FRASES_DO_CELULAR.voz.modosDoMicrofone],
  };
  const ALTAS = new Set(["amigos"]);

  let aberta = null;

  function abrirFolha(tipo, { voltar = null, origem = null } = {}) {
    // O foco volta a quem abriu: o toque no WebKit não foca o botão, e por isso
    // quem abre se diz (`origem`); sem ela, o que tinha o foco.
    const focado = document.activeElement !== document.body ? document.activeElement : null;
    const antes = aberta ? aberta.antes : (origem ?? focado);
    if (aberta) fecharFolha({ trocando: true });
    const [escopo, titulo] = CABECAS[tipo]();
    escopoDaFolha.textContent = escopo;
    tituloDaFolha.textContent = titulo;
    for (const [nome, corpo] of Object.entries(corpos)) corpo.hidden = nome !== tipo;
    for (const [nome, pe] of Object.entries(pes)) pe.hidden = nome !== tipo;
    folha.dataset.lugar = tipo;
    folha.classList.toggle("cel-lugar-alta", ALTAS.has(tipo));
    voltarDaFolha.hidden = !voltar;
    voltarDaFolha.onclick = voltar ? () => { fecharFolha({ trocando: true }); voltar(); } : null;
    if (tipo === "voce") desenharVoce();
    const tela = telaAVista();
    const pusInerte = Boolean(tela) && !tela.inert;
    if (pusInerte) tela.inert = true;
    camada.hidden = false;
    const devolverRecepcao = tipo === "amigos" ? receberNaAgenda() : null;
    aberta = { tipo, antes, tela, pusInerte, sairDoVoltar: null, devolverRecepcao };
    aberta.sairDoVoltar = CELULAR.ajudante("empilhar")(() => {
      if (aberta) aberta.sairDoVoltar = null;
      fecharFolha();
    });
    tituloDaFolha.focus();
    desenharTrilho();
  }

  /** Fecha a folha; `trocando`, quando outra (ou outra camada) toma o lugar dela. */
  function fecharFolha({ trocando = false } = {}) {
    if (!aberta) return;
    const { antes, tela, pusInerte, sairDoVoltar, devolverRecepcao } = aberta;
    aberta = null;
    camada.hidden = true;
    devolverRecepcao?.();
    if (pusInerte && tela) tela.inert = false;
    sairDoVoltar?.();
    if (!trocando && antes?.isConnected) antes.focus();
    desenharTrilho();
  }

  // O Esc é da folha, e para nela, como o das folhas de `celular-folhas.js`.
  window.addEventListener("keydown", (evento) => {
    if (!aberta || evento.key !== "Escape") return;
    evento.stopPropagation();
    evento.preventDefault();
    fecharFolha();
  }, true);

  // HOSPEDAR · «O que o celular não faz», com os passos no computador. As
  // frases dos grupos são as de sempre (`gruposFora`), que já dizem o certo
  // para cada aparelho; os passos são os do protótipo.
  {
    const grupos = AJUSTES.gruposFora(document.documentElement.dataset.nativo, globalThis.CELULAR_NATIVO?.podeMostrarTela === true);
    const nos = [];
    grupos.forEach(([grupo, itens], indice) => {
      nos.push(h("h3", { text: grupo }));
      for (const [nome, frase] of Object.values(itens)) nos.push(h("p", {}, h("b", { text: `${nome}.` }), ` ${frase}`));
      if (indice === 0) nos.push(h("ol", { class: "cel-lugar-passos" }, PALAVRAS.passos.map((passo) => h("li", { text: passo }))));
    });
    corpoDa("hospedar", ...nos).tabIndex = 0;
    peDa("hospedar", h("a", { class: "botao-fantasma cel-lugar-baixar", href: PAGINA_DO_APP, target: "_blank", rel: "noopener", text: AJUSTES.baixar }));
  }

  // AMIGOS · o código e os amigos de sempre (`#boot-codigo`, `#boot-amigos`,
  // `camada-sala.js`), que saem do corpo do Início. Mudam de lugar depois de o
  // `composicao-0174.js` montar o Início (ele roda depois desta casca).
  const corpoDosAmigos = corpoDa("amigos");

  // A mesma caixa de «Receber ligações» nos dois lugares. Mantém os eventos
  // e os anúncios da sala mesmo que o estado mude com a agenda aberta.
  function receberNaAgenda() {
    const estado = doDesktop("boot-codigo-estado");
    const rotulo = doDesktop("perfil-receber")?.closest("label");
    if (!estado || !rotulo || !document.documentElement.dataset.nativo) return;
    const lugar = document.createComment("perfil-receber");
    rotulo.replaceWith(lugar);
    estado.before(rotulo);
    return () => lugar.replaceWith(rotulo);
  }

  // Mantém o campo de apelido e os botões com seus ouvintes. Remover fica
  // nas opções da pessoa, fora da zona de toque de Ligar.
  const listaAmigos = doDesktop("boot-amigos-lista");
  function vestirAmigos() {
    for (const linha of listaAmigos.querySelectorAll(".amigo-cartao:not([data-linha])")) {
      const ligar = linha.querySelector(".amigo-ligar");
      const tirar = linha.querySelector(".amigo-tirar");
      const nome = linha.querySelector(".amigo-nome");
      if (!ligar || !tirar || !nome) continue;
      linha.dataset.linha = "amigo";
      ligar.replaceChildren(CELULAR.icone("telefone"));
      tirar.hidden = true;
      const opcoes = h("button", {
        type: "button", class: "cel-amigo-opcoes", "aria-expanded": "false",
        "aria-label": PALAVRAS.detalhesDoAmigo(nome.value || linha.querySelector(".amigo-codigo").textContent),
        onclick: () => {
          tirar.hidden = !tirar.hidden;
          opcoes.setAttribute("aria-expanded", String(!tirar.hidden));
        },
      }, CELULAR.icone("seta"));
      ligar.after(opcoes);
      linha.append(tirar);
    }
  }
  if (listaAmigos) {
    vestirAmigos();
    new MutationObserver(vestirAmigos).observe(listaAmigos, { childList: true });
  }

  // VOCÊ · a pessoa no alto e quatro linhas: o perfil, os ajustes, a conta e a
  // ajuda, cada uma pelo caminho de sempre.
  const nomeNaFolha = h("b");
  const recadoNaFolha = h("small", { hidden: true });
  const avatarNaFolha = h("span", { class: "cel-lugar-avatar cel-lugar-avatar-grande", "aria-hidden": "true" });
  /** A linha com o nome dela em `data-linha`, para quem a procura (bancadas). */
  const marcada = (nome, linha) => {
    linha.dataset.linha = nome;
    return linha;
  };
  const ir = (fazer) => () => {
    fecharFolha({ trocando: true });
    fazer();
  };
  corpoDa("voce",
    h("div", { class: "cel-linha cel-linha-pessoa" }, avatarNaFolha, h("span", { class: "cel-linha-texto" }, nomeNaFolha, recadoNaFolha)),
    marcada("perfil", linhaSeta("pessoa", PALAVRAS.seuPerfil, PALAVRAS.seuPerfilSub, ir(() => doDesktop("boot-perfil")?.click()))),
    marcada("ajustes", linhaSeta("ajustes", PALAVRAS.ajustes, PALAVRAS.ajustesSub, ir(() => {
      if (naSessao()) {
        CELULAR.ajudante("abrirAba")("ajustes");
        CELULAR.ajudante("ajustesNaRaiz")?.();
      }
      else doDesktop("botao-server")?.click();
    }))),
    // No Início, o botão da conta de sempre (`#cel-entrar-conta`, que sabe se
    // a conta é a do app ou a da página); no servidor, a conta da sessão.
    marcada("conta", linhaSeta("servidor", PALAVRAS.conta, PALAVRAS.contaSub, ir(() => {
      const daEntrada = doDesktop("cel-entrar-conta");
      if (!naSessao() && daEntrada) daEntrada.click();
      else CELULAR.ajudante("abrirConta")?.();
    }))),
    marcada("ajuda", linhaSeta("ajuda", PALAVRAS.sobreEAjuda, PALAVRAS.sobreEAjudaSub, ir(() => {
      if (typeof abrirAjuda === "function") abrirAjuda();
    }))));

  function nomeDaPessoa() {
    const nome = doDesktop("boot-perfil-nome")?.textContent.trim() ?? "";
    return nome === "—" ? "" : nome;
  }

  /** A inicial (ou a foto) da pessoa, a do botão do perfil do Início. */
  function copiaDoRetrato(alvo, { letrasPorDesenho = false } = {}) {
    const original = doDesktop("boot-perfil-inicial");
    if (!original) return;
    const copia = original.cloneNode(true);
    copia.removeAttribute("id");
    for (const no of copia.querySelectorAll("[id]")) no.removeAttribute("id");
    alvo.replaceChildren(...copia.childNodes);
    alvo.style.cssText = original.style.cssText;
    const cor = doDesktop("boot-perfil")?.style.getPropertyValue("--entrada-contorno-cor");
    if (cor) alvo.style.setProperty("--cel-cor-da-pessoa", cor);
    if (original.dataset.comRetrato) alvo.dataset.comRetrato = original.dataset.comRetrato;
    else delete alvo.dataset.comRetrato;
    // No botão do trilho, a inicial é desenho (`::before`), e não texto: o nome
    // acessível «Você: perfil e ajustes» contém o que se lê nele («Você»).
    if (letrasPorDesenho) letrasComoDesenho(alvo);
  }

  /** O texto solto de uma placa passa a `data-sigla`, desenhado pelo CSS. */
  function letrasComoDesenho(alvo) {
    const caminhante = document.createTreeWalker(alvo, NodeFilter.SHOW_TEXT);
    const textos = [];
    while (caminhante.nextNode()) textos.push(caminhante.currentNode);
    const letras = textos.map((t) => t.textContent).join("").trim();
    for (const t of textos) t.remove();
    if (letras) alvo.dataset.sigla = letras;
    else delete alvo.dataset.sigla;
  }

  function desenharVoce() {
    nomeNaFolha.textContent = nomeDaPessoa() || PALAVRAS.voce;
    const recado = typeof perfilPadraoAtual === "function" ? perfilPadraoAtual()?.status?.trim() : "";
    recadoNaFolha.textContent = recado || "";
    recadoNaFolha.hidden = !recado;
    copiaDoRetrato(avatarNaFolha);
  }

  // ------------------------------------------------- Novo: o `+` de sempre
  //
  // A janela «Adicionar um servidor» (`#entrar-mais`, `camada-servidores.js`)
  // já faz o que a folha «Novo servidor» do protótipo faz: colar, conferir
  // (a prévia, sem discar) e entrar. No celular ela abre direto no convite,
  // vestida de folha (`celular-ramal.css` § 12), com as palavras do protótipo.

  const maisUm = doDesktop("entrar-mais");
  function abrirNovo(origem = document.activeElement) {
    if (aberta) fecharFolha({ trocando: true });
    if (typeof abrirEntrarEmMaisUm !== "function" || !maisUm) return;
    abrirEntrarEmMaisUm(origem);
    mostrarPasso("convite");
  }

  if (maisUm) {
    doDesktop("entrar-mais-rotulo").textContent = PALAVRAS.conviteRotulo;
    doDesktop("adicionar-dica").textContent = PALAVRAS.conviteDica;
    const conferir = doDesktop("entrar-mais-entrar");
    conferir.textContent = PALAVRAS.conferirConvite;
    doDesktop("adicionar-fechar").replaceChildren(CELULAR.icone("fechar"), PALAVRAS.fechar);
    const criar = h("div", { class: "cel-novo-criar" },
      h("h3", { text: PALAVRAS.criarUmServidorSeu }),
      h("p", { text: PALAVRAS.criarNota }),
      linhaSeta("servidor", PALAVRAS.comoCriarNoComputador, null, () => {
        fecharEntrarEmMaisUm(false);
        abrirFolha("hospedar", { voltar: () => abrirNovo(doDesktop("cel-lugar-novo")) });
      }));
    doDesktop("adicionar-previa").after(criar);

    // O título e o ENTRAR da prévia com as palavras do protótipo: a janela os
    // reescreve a cada passo, e a casca escreve por cima, depois dela.
    const vestirOPasso = () => {
      const passo = maisUm.dataset.passo;
      const novo = passo === "convite" || passo === "previa";
      porOEscondido(criar, !novo);
      // Com a prévia, «Criar um servidor seu» fica entre ela e o «Entrar em …»,
      // que desce ao pé da folha como no protótipo; na ordem do documento
      // também, para o foco seguir o que se vê.
      const acoes = doDesktop("adicionar-previa")?.querySelector(".adicionar-acoes");
      if (passo === "previa" && acoes) {
        if (criar.nextElementSibling !== acoes) acoes.before(criar);
      } else if (criar.previousElementSibling !== doDesktop("adicionar-previa")) {
        doDesktop("adicionar-previa").after(criar);
      }
      if (!novo) return;
      porOTexto(doDesktop("entrar-mais-titulo"), PALAVRAS.novoServidor);
      porOTexto(doDesktop("adicionar-sub"), FRASES_DE_ADICIONAR.titulo);
      const entrar = doDesktop("adicionar-previa-entrar");
      if (passo === "previa" && entrar.textContent === FRASES_DE_ADICIONAR.entrar) {
        entrar.textContent = PALAVRAS.entrarEm(doDesktop("adicionar-previa-nome").textContent);
      }
    };
    new MutationObserver(vestirOPasso).observe(maisUm, { attributes: true, attributeFilter: ["data-passo"] });
    vestirOPasso();

    // O voltar do aparelho fecha a folha, como as outras.
    let sairDoVoltar = null;
    new MutationObserver(() => {
      if (!maisUm.hidden && !sairDoVoltar) {
        sairDoVoltar = CELULAR.ajudante("empilhar")(() => {
          sairDoVoltar = null;
          fecharEntrarEmMaisUm();
        });
      } else if (maisUm.hidden && sairDoVoltar) {
        const sair = sairDoVoltar;
        sairDoVoltar = null;
        sair();
      }
    }).observe(maisUm, { attributes: true, attributeFilter: ["hidden"] });
  }

  // ------------------------------------------------------------- o trilho

  const lugarDoInicio = h("button", {
    id: "cel-lugar-inicio",
    class: "cel-lugar",
    type: "button",
    "aria-label": PALAVRAS.inicio,
    onclick: () => {
      if (aberta) fecharFolha({ trocando: true });
      if (naSessao()) {
        irParaAEntradaSemSair();
        return;
      }
      boot.scrollTo({ top: 0 });
      boot.querySelector(".inicio-introducao h1")?.focus?.();
    },
  }, h("img", { class: "cel-lugar-chama", src: "marca-simbolo.svg", alt: "" }), h("span", { text: PALAVRAS.inicio }));
  const lugaresDosServidores = h("span", { class: "cel-lugar-grupo" });
  const lugarNovo = h("button", {
    id: "cel-lugar-novo",
    class: "cel-lugar",
    type: "button",
    "aria-label": PALAVRAS.novoServidor,
    onclick: (evento) => abrirNovo(evento.currentTarget),
  }, CELULAR.icone("mais"), h("span", { text: PALAVRAS.novo }));
  const lugarAmigos = h("button", {
    id: "cel-lugar-amigos",
    class: "cel-lugar",
    type: "button",
    "aria-label": PALAVRAS.amigos,
    onclick: (evento) => abrirFolha("amigos", { origem: evento.currentTarget }),
  }, CELULAR.icone("pessoas"), h("span", { text: PALAVRAS.amigos }));
  const avatarNoTrilho = h("span", { class: "cel-lugar-avatar", "aria-hidden": "true" });
  const lugarVoce = h("button", {
    id: "cel-lugar-voce",
    class: "cel-lugar",
    type: "button",
    "aria-label": PALAVRAS.voceRotulo,
    onclick: (evento) => abrirFolha("voce", { origem: evento.currentTarget }),
  }, avatarNoTrilho, h("span", { text: PALAVRAS.voce }));
  // O trilho rola de lado de propósito (com texto grande, os lugares passam
  // da largura): a marca é a mesma da trilha do desktop (celular-servidor.js).
  const trilho = h("nav", { id: "cel-trilho", class: "cel-trilho", "aria-label": PALAVRAS.lugares, "data-rola-de-lado": true },
    lugarDoInicio, lugaresDosServidores, lugarNovo, h("span", { class: "cel-lugar-respiro" }), lugarAmigos, lugarVoce);

  // No fim, a tela do produto faz a mesma limpeza que faria em Voltar ao
  // início. Só então se aciona o destino no trilho, já de volta à entrada.
  let deixandoFim = false;
  trilho.addEventListener("click", async evento => {
    if (fim.hidden) return;
    const botao = evento.target.closest("button");
    if (!botao) return;
    evento.stopPropagation();
    evento.preventDefault();
    if (deixandoFim) return;
    deixandoFim = true;
    try {
      const servidor = botao.dataset.sessao;
      await sairParaAEntrada();
      if (servidor) irAoServidor(Number(servidor));
      else if (botao !== lugarDoInicio) botao.click();
    } finally {
      deixandoFim = false;
    }
  }, true);

  /** O nome curto do lugar: a primeira palavra, como o `curto` do protótipo. */
  const curto = (nome) => nome.match(/\S+/)?.[0] ?? "";

  /**
   * A imagem do servidor: a da sessão, quando ela já esteve na vista; senão a
   * que a lista de servidores guardou dele (a mesma da linha do Início).
   */
  function iconeDoLugar(s) {
    const daSessao = typeof iconeDaSessao === "function" ? iconeDaSessao(s.carimbo) : null;
    if (daSessao) return daSessao;
    // A imagem que a linha do Início já leu (o ícone animado chega por `invoke`
    // à parte e fica só nela): a mesma fonte, sem pedir de novo.
    const ladrilho = document.querySelector(`#boot-servidores .servidor-linha[data-sessao="${s.carimbo.sessao}"] .servidor-sigla`);
    const daLinha = ladrilho && typeof FONTES_QUE_SE_MEXEM !== "undefined" ? FONTES_QUE_SE_MEXEM.get(ladrilho)?.uri : null;
    if (daLinha) return daLinha;
    if (typeof conhecidosDaEntrada === "undefined" || !Array.isArray(conhecidosDaEntrada) || typeof uriDeIcone !== "function") return null;
    const conhecido = conhecidosDaEntrada.find((c) => sessaoDoConhecido(c, [s]));
    if (!conhecido?.icone) return null;
    if (typeof conhecido.icone !== "object") return uriDeIcone(conhecido.icone);
    if (!iconesLidos.has(conhecido.icone)) iconesLidos.set(conhecido.icone, uriDeIcone(conhecido.icone));
    return iconesLidos.get(conhecido.icone);
  }
  /** A imagem de cada lista lida, convertida uma vez (o trilho redesenha a cada 2 s). */
  const iconesLidos = new WeakMap();

  /** Um lugar de servidor: a placa (ícone ou sigla), o nome curto e as marcas. */
  function lugarDoServidor(s, atual) {
    const id = s.carimbo.sessao;
    const nome = typeof nomeDaSessao === "function" ? nomeDaSessao(s) : (s.nome ?? "");
    const icone = iconeDoLugar(s);
    const placa = h("span", { class: "cel-lugar-placa", "aria-hidden": "true" });
    if (icone) {
      // Parada quando a pessoa pede menos movimento, como na linha do Início.
      const imagem = h("img", { alt: "" });
      placa.append(imagem);
      if (typeof porImagemQueSeMexe === "function") porImagemQueSeMexe(imagem, icone);
      else imagem.src = icone;
    }
    // Duas letras, como a placa da linha do Início (`siglaDoConhecido`).
    // A sigla é desenho (`data-sigla`), e não texto: o nome acessível do lugar
    // contém o que se lê nele (o nome curto).
    else placa.dataset.sigla = [...(s.nome ? sigla(s.nome) : siglaDoAlvo(s.endereco ?? ""))].slice(0, 2).join("");
    const comVoz = Boolean(s.foco_de_voz && s.na_sala_de_voz);
    const novidade = !atual && !s.na_vista && ((s.nao_lidas ?? 0) > 0 || Boolean(s.mudou));
    const botao = h("button", {
      class: "cel-lugar cel-lugar-servidor",
      type: "button",
      dataset: { sessao: String(id) },
      "aria-label": FRASES_DAS_SESSOES.placa({
        nome: s.nome, endereco: s.endereco, enlace: s.enlace, naoLidas: s.nao_lidas ?? 0,
        voz: s.foco_de_voz, aqui: s.onde && s.onde !== "Outro", naVista: s.na_vista, sala: s.na_sala_de_voz,
      }),
      onclick: () => irAoServidor(id),
    }, placa, h("span", { text: curto(nome) }),
    novidade && !comVoz ? h("span", { class: "cel-ponto-novo", "aria-hidden": "true" }) : null,
    comVoz ? h("span", { class: "cel-ponto-voz", "aria-hidden": "true" }, CELULAR.icone("fone")) : null);
    if (atual) botao.setAttribute("aria-current", "page");
    return botao;
  }

  function irAoServidor(id) {
    if (aberta) fecharFolha({ trocando: true });
    if (naSessao() && vistaDaJanela.sessao === id) {
      CELULAR.ajudante("abrirAba")("servidor");
      return;
    }
    verSessao(id)
      .then(() => { if (naSessao() && vistaDaJanela.sessao === id) CELULAR.ajudante("abrirAba")("servidor"); })
      .catch((falha) => console.warn("trilho", falha));
  }

  let desenhoDoTrilho = "";
  function desenharTrilho() {
    // O mesmo trilho do Início com as sessões que continuam abertas.
    const noFim = !fim.hidden;
    const casa = noFim ? fim : naSessao() ? sessao : boot;
    if (casa.firstElementChild !== trilho) casa.prepend(trilho);
    // Com a ponte de uma sessão só (sem a lista `sessoes`), o servidor da vista
    // é o único lugar de servidor: o nome vem da barra do desktop, como o selo.
    const listadas = sessoesAbertasAgora().filter(s => !noFim || !s.na_vista);
    const abertas = listadas.length || !naSessao() ? listadas : [{
      carimbo: { sessao: vistaDaJanela.sessao, geracao: vistaDaJanela.geracao },
      nome: null,
      endereco: doDesktop("barra-servidor-nome")?.textContent.trim() ?? "",
      na_vista: true,
    }];
    const lugar = aberta?.tipo ?? (noFim ? "fim" : naSessao() ? "servidor" : "inicio");
    const daVista = naSessao() ? vistaDaJanela.sessao : null;
    // Só o que mudou: as sessões são relidas a cada 2 s.
    const chave = JSON.stringify([lugar, daVista, abertas.map((s) => [s.carimbo.sessao, s.nome, s.endereco, s.enlace, s.nao_lidas, s.mudou, s.foco_de_voz, s.na_sala_de_voz, s.na_vista,
      iconeDoLugar(s)])]);
    if (chave !== desenhoDoTrilho) {
      desenhoDoTrilho = chave;
      lugaresDosServidores.replaceChildren(...abertas.map((s) => lugarDoServidor(s, lugar === "servidor" && s.carimbo.sessao === daVista)));
      for (const [botao, nome] of [[lugarDoInicio, "inicio"], [lugarNovo, "novo"], [lugarAmigos, "amigos"], [lugarVoce, "voce"]]) {
        if (lugar === nome) botao.setAttribute("aria-current", "page");
        else botao.removeAttribute("aria-current");
      }
      trilho.querySelector('[aria-current="page"]')?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    }
    // Amigos só onde há agenda: o app nativo (o navegador não tem sala pessoal).
    const temAgenda = [doDesktop("boot-amigos"), doDesktop("boot-codigo")].some((no) => no && !no.hidden);
    porOEscondido(lugarAmigos, !temAgenda);
    desenharBarraNoInicio();
  }

  // ------------------------------------- a barra «Sua chamada» no Início
  //
  // O protótipo (`renderBarra`) põe a barra recolhida no pé de todo lugar
  // fora da chamada aberta, inclusive no Início. Na sessão ela é a faixa
  // `#voz` (`celular-voz.js`); aqui, a mesma barra, desenhada com o que as
  // sessões dizem (a sala e o servidor da voz). O toque leva à chamada
  // (`verSessao` e `abrirChamada`, como o painel da chamada do desktop), e o
  // microfone é o MUDO de sempre (`#voz-mudo`), que o estado acompanha.
  const VOZ = FRASES_DO_CELULAR.voz;
  const nomeNaBarra = h("b", { class: "cel-barra-sala" });
  const detalheNaBarra = h("small", { class: "cel-barra-detalhe" });
  const voltarNaBarra = h("button", {
    class: "cel-barra-voltar",
    type: "button",
    onclick: () => irAChamada(),
  }, CELULAR.icone("fone", { classe: "cel-icone cel-barra-fone" }),
  h("span", { class: "cel-barra-textos" }, h("span", { class: "cel-barra-rotulo" }, VOZ.suaChamada), " ", nomeNaBarra, " ", detalheNaBarra),
  CELULAR.icone("cima", { classe: "cel-icone cel-barra-seta" }));
  const mudoNaBarra = h("button", {
    id: "cel-barra-mudo",
    class: "voz-nucleo",
    type: "button",
    onclick: () => doDesktop("voz-mudo")?.click(),
  });
  const barraNoInicio = h("section", { id: "cel-barra-chamada", class: "cel-barra-chamada", hidden: true },
    voltarNaBarra, mudoNaBarra);
  boot.append(barraNoInicio);
  let chamadaDaBarra = null;

  async function irAChamada() {
    const s = chamadaDaBarra;
    if (!s) return;
    try {
      await verSessao(s.carimbo.sessao);
      CELULAR.ajudante("abrirAba")?.("conversa");
      await abrirChamada();
    } catch (falha) {
      console.warn("trilho", falha);
    }
  }

  /** O microfone da barra é o MUDO da faixa: mesmo estado, mesmo nome. */
  function espelharOMudo() {
    const original = doDesktop("voz-mudo");
    if (!original) return;
    for (const atributo of ["aria-pressed", "aria-label", "data-falando"]) {
      const valor = original.getAttribute(atributo);
      if (valor === null) mudoNaBarra.removeAttribute(atributo);
      else if (mudoNaBarra.getAttribute(atributo) !== valor) mudoNaBarra.setAttribute(atributo, valor);
    }
    mudoNaBarra.replaceChildren(...[...original.childNodes].map((no) => no.cloneNode(true)));
    // Segurar para falar é na sessão: o dedo parado aqui não teria quem ouvir.
    // E sem a faixa desenhada ainda, não há estado verdadeiro para mostrar.
    porOEscondido(mudoNaBarra, original.dataset.modo === "segurar" || !original.childNodes.length);
  }
  {
    const original = doDesktop("voz-mudo");
    if (original) new MutationObserver(espelharOMudo).observe(original, { attributes: true, childList: true });
    espelharOMudo();
  }

  function desenharBarraNoInicio() {
    const s = sessoesAbertasAgora().find((x) => x.foco_de_voz && x.na_sala_de_voz) ?? null;
    chamadaDaBarra = s;
    const mostrar = Boolean(s) && !naSessao() && !boot.hidden;
    porOEscondido(barraNoInicio, !mostrar);
    if (!mostrar) return;
    const servidor = typeof nomeDaSessao === "function" ? nomeDaSessao(s) : (s.nome ?? "");
    porOTexto(nomeNaBarra, s.na_sala_de_voz);
    const segurando = doDesktop("voz-mudo")?.dataset.modo === "segurar";
    porOTexto(detalheNaBarra, VOZ.detalhe(segurando ? [servidor, VOZ.segurarParaFalar] : [servidor]));
    porOAtributo(voltarNaBarra, "aria-label", VOZ.voltarAChamada(s.na_sala_de_voz, detalheNaBarra.textContent));
  }

  // ------------------------------------------------- o Início do protótipo

  const faixaNovo = h("section", { class: "cel-inicio-faixa cel-inicio-novo", "aria-labelledby": "cel-inicio-novo-titulo" },
    h("h2", { id: "cel-inicio-novo-titulo", text: PALAVRAS.novoServidor }),
    linhaSeta("entrar", PALAVRAS.entrarPorConvite, PALAVRAS.entrarPorConviteSub, (evento) => abrirNovo(evento.currentTarget)));
  const faixaHospedar = h("section", { class: "cel-inicio-faixa cel-inicio-hospedar", "aria-labelledby": "cel-inicio-hospedar-titulo" },
    h("h2", { id: "cel-inicio-hospedar-titulo", text: PALAVRAS.hospedar }),
    h("p", { class: "cel-inicio-explica", text: PALAVRAS.hospedarExplica }),
    linhaSeta("servidor", PALAVRAS.comoHospedar, PALAVRAS.comoHospedarSub, (evento) => abrirFolha("hospedar", { origem: evento.currentTarget })));

  /**
   * **O que se sabe de um servidor fechado**, na frase do protótipo («Da sua
   * conta · sem imagem · visto há 2 dias»), só com o que é verdade: «Da sua
   * conta» quando a linha veio da conta (da VPS dela, ou a chave da conta no
   * navegador); «sem imagem» quando o ladrilho ficou na sigla; e a última
   * visita por extenso, do `visto_em` que a lista guarda.
   */
  function sobreOServidor(linha) {
    const partes = [];
    if ("daVps" in linha.dataset || linha.dataset.chaveDaConta) partes.push(PALAVRAS.daSuaConta);
    if (linha.querySelector(".servidor-sigla") && !linha.querySelector(".servidor-sigla[data-com-imagem]")) partes.push(PALAVRAS.semImagem);
    const conhecido = (typeof conhecidosDaEntrada !== "undefined" && Array.isArray(conhecidosDaEntrada) ? conhecidosDaEntrada : [])
      .find((c) => c.alvo === linha.dataset.alvo);
    const visto = vistoPorExtenso(conhecido?.visto_em);
    if (visto) partes.push(visto);
    return PALAVRAS.sobreOServidor(partes);
  }
  function vistoPorExtenso(segundos) {
    if (!segundos) return "";
    const passou = Math.max(0, Math.floor(Date.now() / 1000) - segundos);
    if (passou < 60) return PALAVRAS.vistoHa(0, "agora");
    if (passou < 3600) return PALAVRAS.vistoHa(Math.floor(passou / 60), "minuto");
    if (passou < 86_400) return PALAVRAS.vistoHa(Math.floor(passou / 3600), "hora");
    return PALAVRAS.vistoHa(Math.floor(passou / 86_400), "dia");
  }

  /**
   * As linhas de servidor dizem o que o protótipo diz: a aberta, «Sessão
   * aberta» (ou «Sua chamada · sala») e «Ver ›», sem o Remover; as outras, o
   * que se sabe delas e o Remover. As linhas são as de `camada-servidores.js`;
   * a casca só acrescenta a marca.
   */
  function vestirAsLinhas() {
    const lista = doDesktop("boot-servidores-lista");
    if (!lista) return;
    const abertas = sessoesAbertasAgora();
    for (const linha of lista.querySelectorAll(".servidor-linha")) {
      const id = Number(linha.dataset.sessao);
      const s = linha.dataset.sessao ? abertas.find((x) => x.carimbo.sessao === id) : null;
      let estado = linha.querySelector(".cel-servidor-estado");
      let ver = linha.querySelector(".cel-servidor-ver");
      if (!linha.dataset.sessao) {
        estado?.remove();
        ver?.remove();
        let sobre = linha.querySelector(".cel-servidor-sobre");
        if (!sobre) {
          sobre = h("small", { class: "cel-servidor-sobre" });
          linha.querySelector(".servidor-texto")?.append(sobre);
        }
        porOTexto(sobre, sobreOServidor(linha));
        continue;
      }
      linha.querySelector(".cel-servidor-sobre")?.remove();
      if (!estado) {
        estado = h("small", { class: "cel-servidor-estado" });
        linha.querySelector(".servidor-texto")?.append(estado);
      }
      if (!ver) {
        ver = h("span", { class: "cel-servidor-ver", "aria-hidden": "true" }, PALAVRAS.ver, CELULAR.icone("seta"));
        linha.append(ver);
      }
      const sala = s?.foco_de_voz ? s.na_sala_de_voz : null;
      porOTexto(estado, sala ? PALAVRAS.suaChamada(sala) : PALAVRAS.sessaoAberta);
      porODado(estado, "voz", sala ? "sim" : "");
    }
  }

  function montarOInicio() {
    const esquerda = boot.querySelector(".boot-esq");
    const servidores = doDesktop("boot-servidores");
    if (!esquerda || !servidores) return;
    porOTexto(doDesktop("boot-servidores-titulo"), PALAVRAS.servidoresAbertos);
    servidores.after(faixaNovo, faixaHospedar);
    // O desfecho de uma entrada (`composicao-0174.js`) morava sob o campo do
    // CONECTAR, que sai do corpo: fica sob a lista, onde a linha tocada está.
    const desfecho = boot.querySelector(".inicio-desfecho");
    const lista = doDesktop("boot-servidores-lista");
    if (desfecho && lista && desfecho.closest(".inicio-conectar")) lista.after(desfecho);
    // O código e os amigos vão para a folha Amigos (os mesmos nós).
    for (const id of ["boot-codigo", "boot-amigos", "boot-sala-estado"]) {
      const no = doDesktop(id);
      if (no) corpoDosAmigos.append(no);
    }
    // O formulário com as palavras do protótipo: o título dele e os dois rótulos
    // (o nome acessível de cada campo acompanha o que se lê).
    const formulario = doDesktop("boot-amigos-form");
    if (formulario) {
      formulario.before(h("h3", { class: "cel-amigos-adicionar", text: PALAVRAS.adicionarAosAmigos }));
      const rotulos = formulario.querySelectorAll(".boot-amigos-campo-rotulo");
      const campos = [doDesktop("boot-amigo-codigo"), doDesktop("boot-amigo-nome")];
      [PALAVRAS.codigoDaPessoa, PALAVRAS.nomeNaAgenda].forEach((texto, i) => {
        if (rotulos[i]) rotulos[i].textContent = texto;
        campos[i]?.setAttribute("aria-label", texto);
      });
    }
    new MutationObserver(vestirAsLinhas).observe(lista, { childList: true });
    // A imagem do ladrilho chega depois da linha («sem imagem» sai quando ela chega).
    new MutationObserver(vestirAsLinhas).observe(lista, { subtree: true, attributes: true, attributeFilter: ["data-com-imagem"] });
    vestirAsLinhas();
    for (const id of ["boot-amigos", "boot-codigo"]) {
      const no = doDesktop(id);
      if (no) new MutationObserver(desenharTrilho).observe(no, { attributes: true, attributeFilter: ["hidden"] });
    }
    // O retrato do Você acompanha o do perfil do Início.
    const retrato = doDesktop("boot-perfil-inicial");
    const perfil = doDesktop("boot-perfil");
    const pintar = () => {
      copiaDoRetrato(avatarNoTrilho, { letrasPorDesenho: true });
      if (aberta?.tipo === "voce") {
        desenharVoce();
        tituloDaFolha.textContent = nomeDaPessoa() || PALAVRAS.voce;
      }
    };
    for (const no of [retrato, perfil, doDesktop("boot-perfil-nome")]) {
      if (no) new MutationObserver(pintar).observe(no, { attributes: true, childList: true, subtree: true, characterData: true });
    }
    pintar();
    desenharTrilho();
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", montarOInicio, { once: true });
  else montarOInicio();

  // O trilho troca de casa e de lugar com a tela e com as sessões.
  for (const tela of [boot, sessao, fim]) {
    new MutationObserver(desenharTrilho).observe(tela, { attributes: true, attributeFilter: ["hidden"] });
  }
  // O nome do servidor da vista, para a ponte de uma sessão só.
  const nomeDaBarraDoServidor = doDesktop("barra-servidor-nome");
  if (nomeDaBarraDoServidor) new MutationObserver(desenharTrilho).observe(nomeDaBarraDoServidor, { childList: true, characterData: true, subtree: true });
  if (typeof aoMudaremAsSessoes !== "undefined") {
    aoMudaremAsSessoes.push(() => {
      desenharTrilho();
      vestirAsLinhas();
    });
  }
  desenharTrilho();

  CELULAR.registrar("abrirLugar", (tipo) => (tipo === "novo"
    ? abrirNovo(lugarNovo)
    : abrirFolha(tipo, { origem: { amigos: lugarAmigos, voce: lugarVoce }[tipo] ?? null })));
  CELULAR.registrar("fecharLugar", () => fecharFolha());

  // ------------------------------------------- as folhas da chamada aberta
  //
  // As do protótipo (`folhas.js`, `camera`, `compartilhar` e `modos`), com o
  // escopo «Sua chamada». Câmera e Compartilhar tela só explicam; Modos troca
  // o modo do microfone pelo caminho dos Ajustes (`escolherModo`).
  {
    const VOZ = FRASES_DO_CELULAR.voz;
    corpoDa("camera", h("p", { text: VOZ.cameraSoNoComputador }));
    corpoDa("compartilhar", h("p", { text: VOZ.compartilharOnde }));
    const escolha = (modo, titulo, explica) => h("button", {
      class: "cel-linha cel-modo",
      type: "button",
      dataset: { modo },
      "aria-pressed": "false",
      onclick: async () => {
        if (typeof escolherModo === "function") await escolherModo(modo);
        marcarModo(modo);
      },
    }, h("span", { class: "cel-linha-texto" }, h("b", { text: titulo }), h("small", { text: explica })));
    const escolhas = [
      escolha("VoiceActivated", AJUSTES.aoFalar, VOZ.modoAoFalarExplica),
      escolha("PushToTalk", AJUSTES.segurarParaFalar, VOZ.modoSegurarExplica),
    ];
    const marcarModo = (modo) => escolhas.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.modo === modo)));
    corpoDa("modos", h("div", { class: "cel-modos", role: "group", "aria-label": VOZ.modosDoMicrofone }, ...escolhas),
      h("p", { class: "cel-inicio-explica", text: VOZ.modosNota }));
    // **Som da tela** (2.0.7, fatia E; `folhas.js`, `somTela`): o Silenciar
    // e o volume do palco de sempre (`#palco-mudo`, `#palco-volume`), que
    // continuam no documento e fazem o que faziam; esta folha só os aperta e
    // acompanha. O escopo é de quem é a tela, nas palavras do palco.
    const mudoDoPalco = doDesktop("palco-mudo");
    const volumeDoPalco = doDesktop("palco-volume");
    const silenciar = h("input", {
      id: "cel-som-da-tela-silenciar",
      type: "checkbox",
      onchange: () => {
        if (silenciar.checked !== (mudoDoPalco?.getAttribute("aria-pressed") === "true")) mudoDoPalco?.click();
      },
    });
    const numeroDoVolume = h("output", { class: "cel-som-da-tela-numero", for: "cel-som-da-tela-volume" });
    const volume = h("input", {
      id: "cel-som-da-tela-volume",
      type: "range",
      min: "0",
      max: "200",
      step: "5",
      "aria-label": VOZ.volumeDaTela,
      oninput: () => {
        if (!volumeDoPalco) return;
        volumeDoPalco.value = volume.value;
        volumeDoPalco.dispatchEvent(new Event("input", { bubbles: true }));
        numeroDoVolume.textContent = `${volume.value}%`;
      },
    });
    const acompanharOSom = () => {
      silenciar.checked = mudoDoPalco?.getAttribute("aria-pressed") === "true";
      volume.value = volumeDoPalco?.value ?? "100";
      numeroDoVolume.textContent = `${volume.value}%`;
    };
    if (mudoDoPalco) new MutationObserver(acompanharOSom).observe(mudoDoPalco, { attributes: true, attributeFilter: ["aria-pressed"] });
    corpoDa("som-da-tela",
      h("label", { class: "cel-som-da-tela-silenciar" }, h("span", { text: VOZ.silenciarATela }), silenciar),
      h("div", { class: "cel-som-da-tela-volume" }, volume, numeroDoVolume),
      h("p", { class: "cel-inicio-explica", text: VOZ.somDaTelaNota }));
    CABECAS["som-da-tela"] = () => [doDesktop("palco-quem")?.textContent.trim() || VOZ.suaChamada, VOZ.somDaTela];
    CELULAR.registrar("abrirFolhaDaChamada", (tipo, origem) => {
      if (tipo === "som-da-tela") acompanharOSom();
      if (tipo === "modos") marcarModo(doDesktop("voz-mudo")?.dataset.modo === "segurar" ? "PushToTalk" : "VoiceActivated");
      abrirFolha(tipo, { origem });
    });
  }

  // SERVIDOR · a folha da ferramenta «Servidor» (2.0.7, fatia B; protótipo,
  // `folhas.js`, `servidor`): os itens do menu do servidor de sempre
  // (`menu-servidor.js`), com a mesma regra de quem vê cada um e o mesmo fazer.
  {
    const ICONE_DO_ITEM = {
      "menu-servidor-configuracoes": "ajustes",
      "menu-servidor-convidar": "convidar",
      "menu-servidor-pedidos": "pessoa",
      "menu-servidor-cargos": "pessoa",
      "menu-servidor-moderacao": "servidor",
      "menu-servidor-banidos": "fechar",
      "menu-servidor-mods": "mod",
      "menu-servidor-meus": "servidor",
      "menu-servidor-senha": "fechar",
      "menu-servidor-sair": "sair",
    };
    const SERVIDOR = FRASES_DO_CELULAR.servidor;
    const corpoDoServidor = corpoDa("servidor");
    CABECAS.servidor = () => [SERVIDOR.servidor, doDesktop("barra-servidor-nome")?.textContent.trim() ?? ""];

    // **Salas e canais** (2.0.7, fatia C; protótipo `folhas.js`, a linha
    // «Salas e canais» da folha «Servidor»): renomear e apagar saem das linhas
    // das salas e dos canais e moram aqui. Cada botão aperta o do desktop,
    // achado na hora do toque (a coluna é reconciliada pelo id), com o mesmo
    // ouvinte, a mesma confirmação e a mesma regra de quem o vê: um botão que
    // o desktop não desenhou não aparece.
    const corpoDasSalas = corpoDa("salas-e-canais");
    CABECAS["salas-e-canais"] = () => [doDesktop("barra-servidor-nome")?.textContent.trim() ?? "", SERVIDOR.salasECanais];
    const gestaoDasSalas = () => [...(doDesktop("lista-voice_rooms")?.querySelectorAll(":scope > li") ?? [])].map((li) => ({
      nome: li.querySelector(".cel-ramal-nome")?.textContent ?? "",
      renomear: li.querySelector(".cel-ramo-renomear"),
      apagar: li.querySelector(".voice_room-apagar"),
    })).filter((sala) => sala.renomear || sala.apagar);
    const gestaoDosCanais = () => [...(doDesktop("lista-linhas")?.querySelectorAll("li") ?? [])].map((li) => ({
      nome: li.querySelector(".linha-rotulo")?.textContent ?? "",
      renomear: li.querySelector(".linha-renomear"),
      apagar: li.querySelector(".linha-apagar"),
    })).filter((canal) => canal.renomear || canal.apagar);
    const temGestao = () => gestaoDasSalas().length > 0 || gestaoDosCanais().length > 0;
    // O botão do desktop pelo que o acha de novo: o atributo de dado dele (o
    // canal e a sala apagada) ou a sala pela posição do nome.
    const achar = (botao) => {
      const marca = [...botao.attributes].find((a) => a.name.startsWith("data-apagar") || a.name.startsWith("data-renomear"));
      if (marca) return () => document.querySelector(`.painel-canais button[${marca.name}="${CSS.escape(marca.value)}"]`);
      const nome = botao.getAttribute("aria-label");
      return () => [...document.querySelectorAll(".painel-canais .cel-ramo-renomear")].find((b) => b.getAttribute("aria-label") === nome) ?? null;
    };
    const acaoDe = (botao, palavra, perigo) => {
      if (!botao) return null;
      const encontrar = achar(botao);
      return h("button", {
        class: `botao-fantasma cel-gestao-acao${perigo ? " cel-gestao-perigo" : ""}`,
        type: "button",
        "aria-label": botao.getAttribute("aria-label") ?? palavra,
        title: botao.title || null,
        disabled: botao.disabled || null,
        onclick: ir(() => encontrar()?.click()),
      }, palavra);
    };
    const linhaDeGestao = (icone, item) => h("li", { class: "cel-gestao-linha" },
      CELULAR.icone(icone, { classe: "cel-icone cel-linha-icone" }),
      h("span", { class: "cel-gestao-nome", text: item.nome }),
      acaoDe(item.renomear, SERVIDOR.renomear, false),
      acaoDe(item.apagar, SERVIDOR.apagar, true));
    const montarAsSalasECanais = () => {
      const salas = gestaoDasSalas();
      const canais = gestaoDosCanais();
      corpoDasSalas.replaceChildren(
        salas.length ? h("h3", { text: SERVIDOR.salasDeVoz }) : null,
        salas.length ? h("ul", { class: "cel-gestao" }, ...salas.map((sala) => linhaDeGestao("altofalante", sala))) : null,
        canais.length ? h("h3", { text: SERVIDOR.canaisDeTexto }) : null,
        canais.length ? h("ul", { class: "cel-gestao" }, ...canais.map((canal) => linhaDeGestao("cerquilha", canal))) : null);
    };

    const montarAFolhaDoServidor = () => {
      const itens = typeof ITENS_DO_MENU_DO_SERVIDOR === "undefined" ? [] : ITENS_DO_MENU_DO_SERVIDOR.filter((item) => item.mostra());
      const linhas = itens.map((item) => {
        const linha = linhaSeta(ICONE_DO_ITEM[item.id] ?? "seta", item.texto(), SERVIDOR.detalhesDoMenu[item.id], ir(() => item.fazer()));
        linha.dataset.item = item.id;
        if (item.id === "menu-servidor-sair") linha.classList.add("cel-linha-perigo");
        return linha;
      });
      if (temGestao()) {
        // Depois de «Quem pode o quê», como no protótipo; sem ele, no alto.
        const gestao = linhaSeta("altofalante", SERVIDOR.salasECanais, SERVIDOR.salasECanaisSub, (evento) => {
          const origem = evento.currentTarget;
          montarAsSalasECanais();
          abrirFolha("salas-e-canais", { origem, voltar: () => abrirAFolhaDoServidor(origem) });
        });
        gestao.dataset.item = "salas-e-canais";
        const depois = linhas.findIndex((linha) => linha.dataset.item === "menu-servidor-cargos");
        linhas.splice(depois + 1, 0, gestao);
      }
      const imagem = doDesktop("canais-servidor-imagem");
      const banner = doDesktop("canais-servidor-banner-imagem");
      const nome = doDesktop("canais-servidor-nome")?.textContent.trim() || CABECAS.servidor()[1];
      const atual = sessoesAbertasAgora().find(s => s.carimbo.sessao === vistaDaJanela.sessao);
      const marca = h("div", { class: "cel-marca-servidor" },
        imagem?.getAttribute("src") && !imagem.hidden ? h("img", { alt: "", src: imagem.src }) : CELULAR.icone("servidor"),
        h("span", { class: "cel-linha-texto" }, h("b", { text: nome }),
          atual?.endereco && h("small", { dir: "auto", text: atual.endereco })));
      corpoDoServidor.replaceChildren(marca);
      if (banner?.getAttribute("src") && !banner.parentElement.hidden) {
        corpoDoServidor.append(h("img", { class: "cel-paisagem-servidor", alt: "", src: banner.src }));
      }
      corpoDoServidor.append(...linhas);
    };
    const abrirAFolhaDoServidor = (origem) => {
      perguntarDaSenhaGuardada(montarAFolhaDoServidor);
      montarAFolhaDoServidor();
      abrirFolha("servidor", { origem });
    };
    CELULAR.registrar("abrirFolhaDoServidor", abrirAFolhaDoServidor);
  }
})();
