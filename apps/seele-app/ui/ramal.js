// SEELE — a moldura do Ramal na tela do servidor (2.0.7, desktop).
//
// A coluna do Ramal v5 reúne os servidores e os atalhos pessoais.
// Salas de voz e canais de texto ficam juntos na área do servidor.
//
// Como `composicao-0174.js`, este arquivo **reorganiza os controles que já
// existem**, preservando ids, ouvintes e estado: ele muda onde cada peça mora
// e não o que ela faz. A aparência pessoal conversa com a janela nativa
// para aplicar e guardar a escolha de tema deste computador.
//
// - O servidor tem sua capa na coluna. O menu fica junto às salas, e
//   «Novo servidor» fica abaixo de «Início».
// - As salas de voz (`.canais-cabeca-salas` e `#lista-voice_rooms`) saem da
//   coluna de canais e viram a faixa de ramais.
// - O painel da chamada acompanha a sala de voz, junto ao perfil.
// - Pessoas reúne presentes e ausentes. Mods recebe os editores de configuração
//   da sessão. Cada um tem sua própria janela na coluna.
// - O rodapé acompanha
//   a foto e a capa do perfil, inclusive na troca de servidor.
//
// No app do computador e na página do navegador num computador (a casca
// larga). No navegador estreito (a casca do celular) nada muda: sem a marca
// `data-moldura` em `#tela-sessao` a tela é a de antes.

"use strict";

(() => {
  const raiz = document.documentElement;
  // A página larga: a marca de `larga-casca.js`, que carrega antes. O que só
  // o app faz continua com a frase da larga.
  const paginaLarga = globalThis.CASCA_LARGA === true;
  // Com a ponte no lugar do Tauri e outra casca (a do celular), nada muda.
  if (PONTE_NO_LUGAR_DO_TAURI && !paginaLarga) return;
  // O app do celular também roda no Tauri: a casca dele (`celular-casca.js`,
  // que carrega antes) publica o `CELULAR`, e lá a moldura é a do celular.
  if (typeof CELULAR === "object" && CELULAR !== null) return;
  const tela = document.getElementById("tela-sessao");
  const paineis = tela?.querySelector(".paineis");
  if (!paineis) return;
  const F = FRASES_DO_RAMAL;
  const porId = (id) => document.getElementById(id);

  // No Mac, clicar num botão pode deixar o foco na tela. As caixas guardam
  // o elemento ativo ao abrir e precisam dele para devolver o teclado ao sair.
  function lembrarBotao(evento) {
    const alvo = evento.target.closest([
      "#nova-linha", "#nova-voice_room", ".linha-renomear", ".linha-apagar",
      ".voice_room-renomear", ".voice_room-apagar", ".moderar-remover",
      ".ramal-trilha-convidar", "#server-tecla-falar", "#conta-remover-identidade",
    ].join(", "));
    if (focavel(alvo)) alvo.focus({ preventScroll: true });
  }
  tela.addEventListener("click", lembrarBotao, true);
  porId("tela-server").addEventListener("click", lembrarBotao, true);

  tela.dataset.moldura = "ramal";

  /** Um elemento com classe e, se houver, texto (sempre por `textContent`). */
  const novo = (tag, classe, texto) => {
    const no = document.createElement(tag);
    no.className = classe;
    if (texto !== undefined) no.textContent = texto;
    return no;
  };
  const rotulo = (texto) => novo("span", "ramal-rotulo", texto);

  // ---- Ajustes pessoais: a paleta do aparelho, por baixo dos MODs ----
  //
  // O app já abriu a janela na cor guardada. A consulta distingue um Claro
  // escolhido de um Claro que deve acompanhar o sistema, inclusive ao recarregar.
  function montarAparencia() {
    const f = FRASES_DO_CELULAR.ajustes;
    const janelaClara = matchMedia("(prefers-color-scheme: light)");
    const painel = porId("painel-aparencia");
    const [cores, contraste] = painel.querySelectorAll(".aparencia-cartao");
    const grupo = novo("fieldset", "ramal-temas");
    const opcoes = novo("div", "ramal-temas-opcoes");
    const nota = novo("p", "nota", f.temaNota);
    nota.id = "ramal-temas-nota";
    grupo.setAttribute("aria-describedby", nota.id);
    const aviso = novo("p", "nota ramal-temas-aviso");
    aviso.setAttribute("role", "status");
    const botoes = new Map();
    let escolha;
    let fila = Promise.resolve();

    function aplicar() {
      const daJanela = janelaClara.matches ? "claro" : "escuro";
      const cor = !escolha || escolha === "sistema" ? daJanela : escolha;
      if (raiz.dataset.tema !== cor) raiz.dataset.tema = cor;
    }
    function mudar(tema) {
      escolha = tema;
      aplicar();
      // As setas podem passar por várias opções antes de o disco responder.
      // A tela reage já. As gravações seguem a ordem dos gestos.
      aviso.textContent = "";
      const pedido = fila.then(() => invoke("tema_da_janela", { tema })).catch(erro => {
        if (fila === pedido) aviso.textContent = erro === "janela" ? F.preferencias.temaSemJanela : f.temaSemGuardar;
      });
      fila = pedido;
    }

    for (const [tema, nome] of f.opcoesDoTema) {
      const opcao = novo("label", "ramal-tema");
      const amostra = novo("span", "ramal-tema-amostra");
      amostra.setAttribute("aria-hidden", "true");
      for (const cor of tema === "sistema" ? ["claro", "escuro"] : [tema]) {
        amostra.append(novo("span", "ramal-tema-" + cor));
      }
      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = "ramal-aparencia";
      radio.value = tema;
      radio.addEventListener("change", () => mudar(tema));
      botoes.set(tema, radio);
      opcao.append(amostra, radio, nome);
      opcoes.append(opcao);
    }
    grupo.append(novo("legend", "", f.temaNome), opcoes, nota, aviso);
    cores.classList.remove("aparencia-cartao");
    cores.removeAttribute("data-valendo");
    cores.replaceChildren(grupo);
    // Conserva a leitura de prefers-contrast e o botão já ligados em tela-server.js.
    contraste.className = "ramal-contraste";
    contraste.querySelector(".aparencia-nome").className = "ramal-contraste-nome";
    contraste.querySelector(".aparencia-estado").className = "ramal-contraste-estado";
    contraste.append(porId("aparencia-ajustes"));
    painel.classList.add("ramal-aparencia");

    aplicar();
    janelaClara.addEventListener("change", aplicar);
    // **A entrada espera esta leitura** (o pisca da interface antiga, 21/12).
    // No app o tema guardado vem do disco depois de a página montar, e quem
    // tinha escolhido o claro via a entrada no escuro e depois no claro.
    // `entrada-pronta.js` só a mostra quando esta promessa se cumpre (com um
    // limite de tempo). O tema continua só no Tauri, e não na origem.
    globalThis.temaDaJanelaLido = invoke("tema_da_janela", { tema: null }).catch(() => null).then(guardado => {
      if (escolha) return;
      escolha = botoes.has(guardado) ? guardado : "escuro";
      botoes.get(escolha).checked = true;
      aplicar();
    });
  }
  montarAparencia();

  /** Um ícone de traço, do mesmo desenho dos do protótipo (24 × 24); `SVG` é o namespace de `glifos.js`. */
  const icone = (caminho) => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("class", "ramal-icone");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("focusable", "false");
    const traco = document.createElementNS(SVG, "path");
    traco.setAttribute("d", caminho);
    svg.append(traco);
    return svg;
  };

  // Amigos já é um diálogo nativo. A confirmação abre no mesmo plano
  // do sistema e o Esc só cancela a ação em primeiro plano.
  CASCA.confirmarRemocao = (origem, tipo, nome) => new Promise((resolver) => {
    const [pergunta, nota] = F.remover[tipo](nome);
    const caixa = novo("dialog", "ramal-modal-caixa");
    caixa.id = "ramal-remover";
    const titulo = novo("h2", "", pergunta);
    const texto = novo("p", "", nota);
    titulo.id = "ramal-remover-titulo";
    texto.id = "ramal-remover-nota";
    caixa.setAttribute("aria-labelledby", titulo.id);
    caixa.setAttribute("aria-describedby", texto.id);
    const botoes = novo("footer", "");
    const cancelar = novo("button", "botao-fantasma", F.remover.cancelar);
    const aceitar = novo("button", "botao", F.remover.aceitar);
    cancelar.type = aceitar.type = "button";
    cancelar.autofocus = true;
    botoes.append(cancelar, aceitar);
    caixa.append(titulo, texto, botoes);
    document.body.append(caixa);
    const sair = (confirmou) => {
      caixa.close();
      caixa.remove();
      if (focavel(origem)) origem.focus({ preventScroll: true });
      resolver(confirmou);
    };
    cancelar.addEventListener("click", () => sair(false));
    aceitar.addEventListener("click", () => sair(true));
    caixa.addEventListener("keydown", evento => evento.stopPropagation());
    caixa.addEventListener("cancel", evento => {
      evento.preventDefault();
      sair(false);
    });
    fecharAoClicarFora(caixa.id, () => sair(false));
    caixa.showModal();
  });

  function topoDoModal(titulo) {
    const topo = novo("header", "ramal-modal-topo");
    const sair = novo("button", "ramal-modal-fechar");
    sair.type = "button";
    sair.title = F.fechar;
    sair.setAttribute("aria-label", F.fechar);
    sair.append(icone("M6 6l12 12M18 6 6 18"));
    topo.append(titulo, sair);
    return { topo, sair };
  }

  // A agenda é a mesma nos dois atalhos. Fica fora das telas para abrir
  // sobre qualquer uma delas sem acionar Início nem trocar a sessão.
  function montarAgenda(centro) {
    const agenda = novo("dialog", "ramal-modal-caixa");
    agenda.id = "ramal-agenda";
    agenda.hidden = true;
    const titulo = novo("h2", "ramal-modal-titulo", F.amigos);
    titulo.id = "ramal-agenda-titulo";
    agenda.setAttribute("role", "dialog");
    agenda.setAttribute("aria-labelledby", titulo.id);
    const { topo, sair } = topoDoModal(titulo);
    centro.querySelector(".boot-painel-cabeca").remove();
    // O código, o recebimento de ligações e a agenda são da conta.
    // Reaproveita os controles e os ouvintes da sala pessoal, uma vez só.
    const meuCodigo = porId("boot-codigo");
    const sala = porId("perfil-sala");
    const contatos = novo("details", "ramal-contatos");
    const sumario = novo("summary");
    sumario.append(porId("perfil-agenda-titulo"));
    contatos.append(sumario, sala.querySelector(".perfil-cartao-agenda"));
    contatos.addEventListener("toggle", () => {
      if (contatos.open) desenharAgenda();
    });
    sala.setAttribute("aria-labelledby", "boot-codigo-titulo");
    sala.append(sala.querySelector(".perfil-sala-receber"), porId("perfil-sala-firewall"), contatos);
    sala.querySelector(".perfil-cartao-codigo").hidden = true;
    // #boot-codigo já esconde a seção inteira se não houver código.
    meuCodigo.append(sala);
    sala.hidden = false;
    centro.append(meuCodigo);
    agenda.append(topo, centro);
    document.body.append(agenda);

    let origem;
    let sessao;
    function fechar() {
      if (!agenda.open) return;
      agenda.close();
      for (const imagem of agenda.querySelectorAll(".amigo-foto, .amigo-capa")) imagem.remove();
      contatos.open = false;
      agenda.hidden = true;
      origem.setAttribute("aria-expanded", "false");
      if (focavel(origem)) origem.focus({ preventScroll: true });
    }
    sair.addEventListener("click", fechar);
    fecharAoClicarFora(agenda.id, fechar);
    agenda.addEventListener("cancel", (evento) => {
      evento.preventDefault();
      fechar();
    });
    // Um atalho da conversa não deve receber as teclas da agenda.
    agenda.addEventListener("keydown", (evento) => evento.stopPropagation());
    // Ligar tem o próprio fluxo de chamada, inclusive a confirmação de troca.
    agenda.addEventListener("click", (evento) => {
      if (evento.target.closest(".amigo-ligar:enabled")) fechar();
    }, true);

    const toque = porId("toque");
    const conferir = () => {
      if (agenda.open && (!focavel(origem) || !toque.hidden || sessao !== geracaoDaSessao)) fechar();
    };
    const observador = new MutationObserver(conferir);
    for (const no of [porId("tela-boot"), tela, toque]) observador.observe(no, { attributeFilter: ["hidden"] });
    CASCA.depoisDeDesenhar.push(conferir);

    return (classe) => {
      const botao = atalho(classe, F.amigos, "M14 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0zm-11 14v-2a7 7 0 0 1 14 0v2m0-16a3 3 0 0 1 0 6m2 4q3 1 3 5", () => {
        if (agenda.open) return;
        origem = botao;
        sessao = geracaoDaSessao;
        botao.setAttribute("aria-expanded", "true");
        agenda.hidden = false;
        agenda.showModal();
        centro.scrollTop = 0;
        const codigo = porId("boot-amigo-codigo");
        if (!porId("boot-amigos-lista").childElementCount && focavel(codigo)) codigo.focus();
        if (meuCodigo.hidden) desenharCodigoNaEntrada();
        desenharOsAmigosDaConta();
      });
      botao.setAttribute("aria-haspopup", "dialog");
      botao.setAttribute("aria-controls", agenda.id);
      botao.setAttribute("aria-expanded", "false");
      return botao;
    };
  }

  // ---- Início do computador ----
  function montarInicio() {
    const boot = porId("tela-boot");
    const marca = boot?.querySelector(".boot-marca");
    const conectar = boot?.querySelector(".inicio-conectar");
    const hospedar = boot?.querySelector(".boot-dir");
    const centro = boot?.querySelector(".boot-centro");
    if (!marca || !conectar || !hospedar || !centro) return;
    const texto = F.entrada;
    boot.dataset.moldura = "ramal";

    const titulo = porId("boas-vindas-titulo");
    const boasVindas = titulo.closest(".boas-vindas");
    boasVindas.setAttribute("aria-label", titulo.textContent);
    boasVindas.removeAttribute("aria-labelledby");
    titulo.textContent = F.inicio;
    const topo = boot.querySelector(".boot-topo");
    const lateral = novo("nav", "ramal-inicio-coluna");
    lateral.setAttribute("aria-label", F.inicio);
    titulo.tabIndex = -1;
    const casa = atalho("ramal-inicio-casa", F.inicio, "m3 10 9-7 9 7v11h-6v-7H9v7H3z", () => {
      boot.querySelector(".boot-caixa").scrollTop = 0;
      titulo.focus({ preventScroll: true });
    });
    casa.setAttribute("aria-current", "page");
    const atalhoAmigos = montarAgenda(centro);
    marca.replaceChildren(marca.querySelector(".boot-simbolo"), marca.querySelector(".boot-nome"));
    const ajustes = porId("botao-server");
    ajustes.setAttribute("aria-label", F.ajustes);
    ajustes.title = F.preferencias.pessoal;
    ajustes.setAttribute("aria-controls", "tela-server");
    ajustes.replaceChildren(icone("M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6"), rotulo(F.ajustes));
    const perfil = porId("boot-perfil");
    perfil.setAttribute("aria-labelledby", "boot-perfil-nome boot-perfil-rotulo");
    perfil.title = F.personalizar.padrao;
    perfil.setAttribute("aria-haspopup", "dialog");
    const nome = porId("boot-perfil-nome");
    const acao = perfil.querySelector(".operador-rotulo");
    acao.id = "boot-perfil-rotulo";
    acao.textContent = F.seuPerfil;
    // O retrato e a capa podem já ter chegado da máquina.
    perfil.querySelector(".operador-quem-texto").replaceWith(nome, acao);

    const servidores = boot.querySelector(".boot-esq");
    servidores.querySelector(".boot-painel-titulo").textContent = texto.meusServidores;
    servidores.append(conectar);
    conectar.prepend(novo("h2", "boot-painel-titulo", F.novoServidor));
    const rotuloDoCampo = conectar.querySelector(".campo");
    const campo = rotuloDoCampo.querySelector("input");
    // Na página o campo conserva o rótulo e o exemplo da larga: lá se entra
    // pelo link que alguém mandou, e não por um endereço desta rede.
    const nomeDoCampo = paginaLarga ? rotuloDoCampo.firstChild.textContent.trim() : texto.porConvite;
    if (!paginaLarga) campo.placeholder = texto.endereco;
    rotuloDoCampo.replaceChildren(novo("span", "ramal-entrada-nome", nomeDoCampo), campo);
    porId("botao-conectar").textContent = F.entrar;
    // A tentativa pode vir de Amigos ou de um cartão longe do campo de
    // convite. Cancelar não pode sumir com a rolagem da grade. (A senha do
    // servidor morava aqui; desde a 2.0.7 ela é o diálogo `#entrada-senha`.)
    const andamento = novo("div", "ramal-inicio-andamento");
    andamento.append(porId("boot-etapa"), porId("boot-ligacao-microfone"),
      porId("boot-cancelar-ligacao"), porId("boot-erro"), porId("boot-teste-de-conexao"));
    boot.append(andamento);
    lateral.append(marca, casa, atalhoAmigos("ramal-inicio-amigos"), ajustes, perfil);
    boot.prepend(lateral);
    topo.replaceChildren(titulo);

    const criar = porId("botao-hospedar");
    criar.dataset.criar = FRASES_DE_ADICIONAR.criar;
    if (criar.dataset.estado !== "no-ar") criar.textContent = criar.dataset.criar;
    const painel = hospedar.querySelector(".boot-painel-titulo");
    painel.textContent = hospedar.querySelector(".boot-hospedar-titulo").textContent;
    const apoio = hospedar.querySelector(".boot-hospedar-frase");
    const terminal = hospedar.querySelector(".boot-terminal");
    if (paginaLarga) {
      // Na página, hospedar é pelo app: ficam a frase da larga, o link para
      // baixar e «O que o navegador não faz», sem «Neste computador» nem o
      // terminal. A conversa por link, que só a página tem, fica à vista no
      // Início, junto de «Novo servidor», como na entrada de antes.
      apoio.hidden = true;
      terminal.hidden = true;
      conectar.append(porId("boot-conversa-pessoal"));
      return atalhoAmigos;
    }
    apoio.replaceChildren(novo("b", "ramal-entrada-nome", texto.nesteComputador), novo("span", "", texto.preparar));
    const detalhes = novo("details", "ramal-terminal");
    terminal.replaceWith(detalhes);
    detalhes.append(novo("summary", "", texto.terminal), terminal);
    return atalhoAmigos;
  }
  const atalhoAmigos = montarInicio();

  // Pessoas e Mods conservam seus controles e ouvintes. Só muda o lugar
  // em que o painel aparece, sem reservar uma coluna na conversa.
  function modalDaTrilha(id, botao, titulo, painel, aoSair) {
    const camada = novo("div", "ramal-modal");
    camada.id = id;
    camada.hidden = true;
    camada.setAttribute("role", "dialog");
    camada.setAttribute("aria-modal", "true");
    camada.setAttribute("aria-labelledby", titulo.id);
    const caixa = novo("div", "ramal-modal-caixa");
    const { topo, sair } = topoDoModal(titulo);
    caixa.append(topo, painel);
    camada.append(caixa);
    tela.append(camada);
    botao.setAttribute("aria-haspopup", "dialog");
    botao.setAttribute("aria-controls", id);
    botao.setAttribute("aria-expanded", "false");
    let volta;
    let sessao;
    function abrir(origem = botao, focoInicial = sair) {
      if (!camada.hidden || tela.hidden) return;
      volta = origem;
      sessao = geracaoDaSessao;
      camada.hidden = false;
      painel.hidden = false;
      botao.setAttribute("aria-expanded", "true");
      paineis.inert = true;
      focoInicial.focus({ preventScroll: true });
    }
    function fechar() {
      if (camada.hidden) return;
      camada.hidden = true;
      painel.hidden = true;
      botao.setAttribute("aria-expanded", "false");
      paineis.inert = false;
      if (focavel(volta)) volta.focus({ preventScroll: true });
    }
    const pedirSaida = () => aoSair ? aoSair(fechar) : fechar();
    sair.addEventListener("click", pedirSaida);
    fecharAoClicarFora(id, pedirSaida);
    document.addEventListener("keydown", (evento) => {
      if (camada.hidden || evento.defaultPrevented || evento.isComposing) return;
      // Uma ficha ou uma confirmação pode estar em primeiro plano.
      const semFoco = evento.target === document.body || evento.target === tela;
      if (!camada.contains(evento.target) && !semFoco) return;
      if (semFoco && document.querySelector("#moderar:not([hidden]), #ficha-pessoa:not([hidden]), #perfil:not([hidden]), #tela-server:not([hidden])")) return;
      if (evento.key === "Escape") {
        evento.preventDefault();
        evento.stopPropagation();
        pedirSaida();
      } else if (evento.key === "Tab") {
        const alvos = [...caixa.querySelectorAll("button, a[href], input, select, textarea, [tabindex]")]
          .filter((no) => no.tabIndex >= 0 && !no.closest("[inert]") && focavel(no));
        const primeiro = alvos[0];
        const ultimo = alvos.at(-1);
        if (primeiro && (semFoco || evento.target === (evento.shiftKey ? primeiro : ultimo))) {
          evento.preventDefault();
          (evento.shiftKey ? ultimo : primeiro).focus();
        }
      }
    });
    const conferir = () => {
      if (!camada.hidden && (tela.hidden || sessao !== geracaoDaSessao)) fechar();
    };
    CASCA.depoisDeDesenhar.push(conferir);
    new MutationObserver(conferir).observe(tela, { attributeFilter: ["hidden"] });
    return { camada, caixa, abrir, fechar, sair };
  }

  function montarModaisDoServidor(pessoas, mods) {
    const painel = porId("painel-pessoas");
    const membros = modalDaTrilha("ramal-pessoas", pessoas, porId("titulo-pessoas"), painel);
    porId("pessoas-recolher")?.remove();
    painel.querySelector(".pessoas-mini")?.remove();
    porId("perfis-entrada").closest("li").remove();
    porId("perfis-diretorio").remove();
    // Uma pendência de foto ou capa continua acessível junto aos perfis.
    painel.prepend(porId("lista-perfis-navegacao"));
    porId("pessoas-convidar").addEventListener("click", membros.fechar, true);

    const gestao = porId("painel-mods");
    const titulo = novo("h2", "ramal-modal-titulo", F.mods);
    titulo.id = "ramal-mods-titulo";
    gestao.setAttribute("aria-labelledby", titulo.id);
    gestao.tabIndex = 0;
    porId("secao-mods").closest("ul").remove();
    porId("server-grupo-mods").remove();
    porId("mods-local-do-aceite").textContent = F.permissoesDosMods;
    let configuracao = null;
    function pedirSaida(fechar) {
      const concluir = () => aoSairDosMods(fechar);
      if (configuracao) configuracao.pedirFechamento("saida-do-produto", concluir);
      else concluir();
    }
    const janela = modalDaTrilha("ramal-mods", mods, titulo, gestao, pedirSaida);
    gestao.addEventListener("keydown", (evento) => {
      // Deixe o navegador rolar sem disparar a tecla de falar da sessão.
      if ([" ", "PageDown", "PageUp", "Home", "End", "ArrowDown", "ArrowUp"].includes(evento.key)) {
        evento.stopPropagation();
      }
      // O WebKit pode pular o controle anterior na navegação reversa: a
      // busca, ou a aba escolhida quando a busca não está à vista.
      if (evento.target === gestao && evento.key === "Tab" && evento.shiftKey) {
        evento.preventDefault();
        vistaDosMods.antesDaLista().focus();
      }
    });
    // As entradas de configuração que os MODs registram. Ficam guardadas aqui
    // e aparecem como «Configurar» na linha do próprio MOD.
    const atalhos = novo("div", "ramal-configuracoes");
    atalhos.hidden = true;
    gestao.prepend(atalhos);
    const conteudo = novo("div", "ramal-configuracao");
    conteudo.hidden = true;
    janela.caixa.append(conteudo);
    const vistaDosMods = montarGestaoDosMods({
      janela, gestao, titulo, conteudo,
      editorAberto: () => configuracao,
    });

    function abrirMods(origem = mods) {
      if (tela.hidden || !janela.camada.hidden) return;
      vistaDosMods.reiniciar();
      janela.abrir(origem, gestao);
      gestao.scrollTop = 0;
      desenharMods().catch((erro) => console.warn(F.mods, erro));
    }

    // A API de navegação também registra páginas de uso (por exemplo,
    // uma mesa). Só as ações de configuração vão para o painel de mods.
    const editores = new Map([
      ["seele/multiplayer", { acao: "abrir-multiplayer", tela: "multiplayer" }],
      ["seele/estilo", { acao: "abrir-aparencia", tela: "estilo-aparencia" }],
    ]);
    function separarConfiguracoes(inscritas) {
      const edicao = (item) => editores.get(item.mod)?.acao === item.acaoPrincipal;
      const entradas = [];
      const navegacao = [];
      for (const item of inscritas) {
        (edicao(item) ? entradas : navegacao).push(item);
      }
      vistaDosMods.configuraveis(entradas);
      return navegacao;
    }

    // O conteúdo do mod ocupa o corpo do mesmo modal. Voltar, fechar e
    // descartar continuam passando pelo estado de edição da superfície.
    function receber(editor) {
      if (editores.get(editor.id)?.tela !== editor.chave || tela.hidden) return null;
      abrirMods();
      configuracao = editor;
      // Antes de esconder a lista: a posição dela é lida aqui, para a volta.
      vistaDosMods.aoReceber(editor);
      gestao.hidden = true;
      conteudo.hidden = false;
      editor.raiz.setAttribute("role", "region");
      editor.raiz.removeAttribute("aria-modal");
      editor.botaoDeSaida.textContent = F.voltarAosMods;
      editor.botaoDeSaida.setAttribute("aria-label", F.voltarAosMods);
      return conteudo;
    }
    new MutationObserver(() => {
      if (!configuracao || configuracao.visivel && configuracao.montada) return;
      const id = configuracao.id;
      configuracao = null;
      conteudo.hidden = true;
      if (janela.camada.hidden) return;
      gestao.hidden = false;
      vistaDosMods.aoFecharEditor(id);
    }).observe(conteudo, { childList: true, subtree: true, attributeFilter: ["hidden"] });

    return {
      pessoas(abrir = membros.camada.hidden) {
        if (abrir) membros.abrir();
        else membros.fechar();
      },
      desconectados(presentes, ausentes) {
        const lista = new Map(ausentes.map((pessoa) => [String(pessoa.id), pessoa]));
        if (perfisOficiais.disponivel) {
          for (const id of perfisOficiais.porPessoa.keys()) {
            if (!lista.has(id)) lista.set(id, { id, nickname: apelidoETagDe(id).apelido });
          }
        }
        for (const id of presentes.keys()) lista.delete(id);
        return [...lista.values()];
      },
      ajustes: montarAjustes(),
      mods: (origem) => abrirMods(origem ?? porId("menu-servidor-abrir")),
      modsAbertos: () => !janela.camada.hidden,
      separarConfiguracoes,
      receber,
    };
  }

  // ---- A gestão de MODs no modal do Ramal (design de 18/12) ----
  //
  // Instalados e Disponíveis em abas, a busca e as ações fora da rolagem, e
  // «Configurar» na linha do próprio MOD. Só o miolo (`#painel-mods`) rola.
  //
  // Os dados e os atos são os de `camada-mods.js`: o rascunho e o SALVAR que
  // o aplica num ato só, o catálogo que só vai à rede quando a pessoa pede, a
  // instalação pelo catálogo e as fases de cada MOD. A gestão antiga inteira
  // (catálogo, espaço em disco, permissões, diagnóstico, instalar de uma pasta
  // e a escolha de quem muda a aparência) continua em «Avançado», com os
  // mesmos ids e ouvintes. A configuração é a superfície que o MOD já registra
  // (`receber`); nada aqui inventa API de MOD.
  function montarGestaoDosMods({ janela, gestao, titulo, conteudo, editorAberto }) {
    const G = F.gestaoDosMods;
    const caixa = janela.caixa;
    const topo = caixa.querySelector(".ramal-modal-topo");

    // O topo: voltar (só fora da lista), a marca, o título e o servidor.
    const voltar = novo("button", "ramal-mods-voltar");
    voltar.type = "button";
    voltar.hidden = true;
    voltar.dataset.foco = "voltar";
    voltar.setAttribute("aria-label", F.voltarAosMods);
    voltar.append(icone("m14 6-6 6 6 6"), novo("span", "", G.voltar));
    const marca = novo("span", "ramal-mods-marca");
    marca.setAttribute("aria-hidden", "true");
    const cabeca = novo("div", "ramal-mods-cabeca");
    const sub = novo("span", "ramal-mods-sub");
    titulo.replaceWith(cabeca);
    cabeca.append(titulo, sub);
    topo.prepend(voltar, marca);

    // A barra: as abas e a busca, sempre à vista.
    const barra = novo("div", "ramal-mods-barra");
    const abas = novo("div", "ramal-mods-abas");
    abas.setAttribute("role", "tablist");
    abas.setAttribute("aria-label", G.partes);
    const busca = document.createElement("input");
    busca.type = "search";
    busca.className = "ramal-mods-busca";
    busca.placeholder = G.buscar;
    busca.autocomplete = "off";
    busca.spellcheck = false;
    busca.setAttribute("aria-label", G.buscar);
    busca.setAttribute("aria-controls", gestao.id);
    barra.append(abas, busca);
    topo.after(barra);

    // O miolo: a lista nova, e a gestão antiga guardada em «Avançado».
    const vista = novo("div", "ramal-mods-vista");
    const avancado = novo("div", "ramal-mods-avancado");
    avancado.hidden = true;
    avancado.append(...gestao.childNodes);
    gestao.append(vista, avancado);

    // O rodapé: o que está acontecendo, e as ações que valem agora.
    const rodape = novo("footer", "ramal-mods-rodape");
    const situacao = novo("p", "ramal-mods-situacao");
    situacao.setAttribute("role", "status");
    const acoes = novo("div", "ramal-mods-acoes");
    rodape.append(situacao, acoes);
    caixa.append(rodape);

    // As ações de configuração que os MODs registram vão pelo mesmo caminho
    // de antes (`ligarAcoesDeApresentacao`), a partir da linha, da aba ou do
    // rodapé.
    for (const lugar of [vista, abas, acoes]) ligarAcoesDeApresentacao(lugar);

    const configuraveis = new Map();
    const estado = {
      modo: "instalados",
      busca: "",
      rolagem: { instalados: 0, disponiveis: 0 },
      origem: "instalados",
      mod: null,
      aba: "permissoes",
      depois: "lista",
      buscandoCatalogo: false,
      erroDoCatalogo: "",
      instalacoes: new Map(),
      aviso: "",
    };
    let instalados = [];
    let leitura = 0;

    const lista = () => estado.modo === "instalados" || estado.modo === "disponiveis";
    const podeMexer = () => gestaoDosMods === "hospedando" || gestaoDosMods === "remoto";
    const TONS = ["ramal-mods-tom-azul", "ramal-mods-tom-roxo", "ramal-mods-tom-verde"];
    function tom(id) {
      let soma = 0;
      for (const letra of String(id)) soma = (soma * 31 + letra.codePointAt(0)) >>> 0;
      return TONS[soma % TONS.length];
    }
    function ladrilho(mod, classe = tom(mod.id)) {
      const caixinha = novo("span", "ramal-mods-icone " + classe);
      caixinha.append(iconeDoMod(mod));
      return caixinha;
    }
    // O nome legível vem do catálogo, quando ele já foi consultado, ou do
    // rótulo que o MOD registrou. Sem nenhum dos dois, o identificador.
    function nomes(id) {
      const doCatalogo = catalogoEmMaos?.mods?.find((m) => m.id === id);
      return {
        nome: doCatalogo?.titulo || configuraveis.get(id)?.rotulo || id,
        resumo: doCatalogo?.resumo || "",
      };
    }
    function botao(texto, classe, foco, aoClicar) {
      const no = novo("button", classe, texto);
      no.type = "button";
      if (foco) no.dataset.foco = foco;
      if (aoClicar) no.addEventListener("click", aoClicar);
      return no;
    }
    const confere = (...textos) => {
      const termo = estado.busca.trim().toLocaleLowerCase("pt-BR");
      return !termo || textos.some((t) => String(t ?? "").toLocaleLowerCase("pt-BR").includes(termo));
    };

    // ---- os dados ----

    /** Uma revisão por MOD, como `linhasDasRevisoes`: a em uso, ou a mais nova que roda. */
    function principais() {
      const apis = Array.isArray(apisDeModAceitas) ? apisDeModAceitas : [];
      const emUso = (m) => rascunho.has(chaveDoPacote(m)) || m.enabled;
      const roda = (m) => !m.refused && (apis.length === 0 || apis.includes(m.api));
      const grupos = new Map();
      for (const m of instalados) {
        if (!grupos.has(m.id)) grupos.set(m.id, []);
        grupos.get(m.id).push(m);
      }
      const linhas = [];
      for (const [id, todas] of grupos) {
        if (MODS_INCORPORADOS_AO_PRODUTO.has(id) && !todas.some(emUso)) continue;
        const revisoes = todas.filter((m) => emUso(m) || roda(m));
        if (revisoes.length === 0) continue;
        const prioridade = (m) => rascunho.has(chaveDoPacote(m)) ? 2 : m.enabled ? 1 : 0;
        revisoes.sort((a, b) => prioridade(b) - prioridade(a)
          || String(b.version).localeCompare(String(a.version), undefined, { numeric: true }));
        linhas.push({ mod: revisoes[0], outras: revisoes.length - 1 });
      }
      return linhas;
    }
    /** O que o servidor exige e não está neste computador. */
    const faltando = () => [...modsExigidos].filter(([id]) => !instalados.some((m) => m.id === id));
    /** As configurações registradas por MODs que não têm linha entre os instalados. */
    function soNaSessao() {
      const comLinha = new Set(principais().map(({ mod }) => mod.id));
      for (const [id] of faltando()) comLinha.add(id);
      return [...configuraveis.keys()].filter((id) => !comLinha.has(id));
    }
    /** O catálogo em mãos, sem o que já está instalado com o mesmo conteúdo. */
    function disponiveis() {
      if (!catalogoEmMaos) return null;
      return (catalogoEmMaos.mods ?? []).flatMap((mod) => {
        const ultima = ultimaQueEsteBuildEntende(mod.versoes);
        if (!ultima) return [];
        const instalado = instalados.find((i) => i.id === mod.id && i.hash === ultima.hash)
          ?? instalados.find((i) => i.id === mod.id);
        return instalado?.hash === ultima.hash ? [] : [{ mod, ultima, instalado }];
      });
    }
    const ativos = () => podeMexer() ? conjuntoNoServidor.size : modsExigidos.size;

    // ---- as linhas ----

    function texto(nome, versao, ...linhas) {
      const corpo = novo("div", "ramal-mods-texto");
      const cabecalho = novo("p", "ramal-mods-nome");
      cabecalho.append(novo("strong", "", nome));
      if (versao) cabecalho.append(novo("span", "ramal-mods-versao", versao));
      corpo.append(cabecalho, ...linhas.filter(Boolean));
      return corpo;
    }
    const resumo = (frase, classe = "ramal-mods-resumo") => frase ? novo("p", classe, frase) : null;
    function fraseDaFase(mod) {
      const fase = modsExigidos.get(mod.id) === mod.hash ? estadoDosMods.get(mod.id) : null;
      const frase = fase && FASES_DO_MOD[fase.fase];
      if (!frase) return null;
      const tranquilo = ["carregado", "carregando", "so-noutra-plataforma"].includes(fase.fase);
      return resumo(fase.detalhe ? `${frase} — ${fase.detalhe}` : frase,
        tranquilo ? "ramal-mods-resumo" : "ramal-mods-erro");
    }

    function linhaInstalada({ mod, outras }) {
      const { nome, resumo: sobre } = nomes(mod.id);
      const chave = chaveDoPacote(mod);
      const selecionado = rascunho.has(chave);
      const ativo = conjuntoNoServidor.has(chave);
      const incorporado = MODS_INCORPORADOS_AO_PRODUTO.has(mod.id) && !selecionado;
      const linha = novo("li", "ramal-mods-linha");
      linha.dataset.mod = mod.id;
      linha.append(ladrilho(mod), texto(
        nome, mod.version,
        resumo(sobre || (nome !== mod.id ? mod.id : "")),
        mod.refused ? resumo(G.naoFunciona(RECUSAS_DE_PACOTE[mod.refused] ?? mod.refused), "ramal-mods-erro") : null,
        fraseDaFase(mod),
        incorporado ? resumo(FRASES_DOS_PERFIS.incorporado) : null,
        outras ? resumo(G.outrasVersoes(outras)) : null,
      ));
      const fim = novo("div", "ramal-mods-fim");
      const editor = configuraveis.get(mod.id);
      if (editor) {
        const configurar = botao(G.configurar, "ramal-configurar", "configurar:" + mod.id, () => {
          estado.depois = "lista";
          estado.origem = estado.modo;
          estado.rolagem[estado.modo] = gestao.scrollTop;
        });
        configurar.dataset.modDaAcao = mod.id;
        configurar.dataset.acaoDeMod = editor.acao;
        configurar.setAttribute("aria-label", G.configurarNome(nome));
        fim.append(configurar);
      }
      // Quem entrou não decide sobre o conjunto: no lugar da chave, o fato.
      const soLeitura = !podeMexer() && modsExigidos.has(mod.id);
      const situacaoDoMod = novo("span", "ramal-mods-estado", soLeitura ? G.necessario
        : selecionado && ativo ? G.ativo
          : selecionado ? G.ativaAoSalvar
            : ativo ? G.desativaAoSalvar : G.desativado);
      situacaoDoMod.dataset.estado = soLeitura || (selecionado && ativo) ? "ativo"
        : selecionado !== ativo ? "pendente" : "desativado";
      fim.append(situacaoDoMod);
      if (!soLeitura) {
        const chaveDoMod = botao("", "ramal-mods-chave", "chave:" + mod.id, () => alternar(mod));
        chaveDoMod.setAttribute("role", "switch");
        chaveDoMod.setAttribute("aria-checked", String(selecionado));
        chaveDoMod.setAttribute("aria-label", G.ativar(nome));
        chaveDoMod.disabled = !podeMexer() || incorporado || Boolean(mod.refused) || salvando;
        fim.append(chaveDoMod);
      }
      linha.append(fim);
      return linha;
    }

    // Um MOD em execução que registrou configuração e não aparece entre os
    // instalados (veio com o produto, ou só existe nesta sessão) mantém o
    // seu «Configurar», como no atalho da gestão antiga.
    function linhaSoConfiguravel(id) {
      const { nome, resumo: sobre } = nomes(id);
      const linha = novo("li", "ramal-mods-linha");
      linha.dataset.mod = id;
      linha.append(ladrilho({ id }), texto(nome, "", resumo(sobre || (nome !== id ? id : ""))));
      const fim = novo("div", "ramal-mods-fim");
      const editor = configuraveis.get(id);
      const configurar = botao(G.configurar, "ramal-configurar", "configurar:" + id, () => {
        estado.depois = "lista";
        estado.origem = estado.modo;
        estado.rolagem[estado.modo] = gestao.scrollTop;
      });
      configurar.dataset.modDaAcao = id;
      configurar.dataset.acaoDeMod = editor.acao;
      configurar.setAttribute("aria-label", G.configurarNome(nome));
      const situacaoDoMod = novo("span", "ramal-mods-estado", G.ativo);
      situacaoDoMod.dataset.estado = "ativo";
      fim.append(configurar, situacaoDoMod);
      linha.append(fim);
      return linha;
    }

    function linhaQueFalta([id, hash]) {
      const { nome, resumo: sobre } = nomes(id);
      const fase = estadoDosMods.get(id);
      const frase = FASES_DO_MOD[fase?.fase];
      const linha = novo("li", "ramal-mods-linha");
      linha.dataset.mod = id;
      linha.append(ladrilho({ id }), texto(
        nome, "",
        resumo(sobre || (nome !== id ? id : "")),
        resumo(frase && fase.detalhe ? `${frase} — ${fase.detalhe}`
          : frase ?? G.versaoEspecifica(String(hash).slice(0, 16)),
        fase?.fase === "so-noutra-plataforma" ? "ramal-mods-resumo" : "ramal-mods-erro"),
      ));
      const fim = novo("div", "ramal-mods-fim");
      const situacaoDoMod = novo("span", "ramal-mods-estado", G.falta);
      situacaoDoMod.dataset.estado = "pendente";
      fim.append(situacaoDoMod);
      linha.append(fim);
      return linha;
    }

    function linhaDisponivel({ mod, ultima, instalado }) {
      const nome = mod.titulo || mod.id;
      const andamento = estado.instalacoes.get(mod.id);
      const linha = novo("li", "ramal-mods-linha");
      linha.dataset.mod = mod.id;
      const erro = andamento?.fase === "erro" ? resumo(andamento.frase, "ramal-mods-erro") : null;
      if (erro) erro.setAttribute("role", "alert");
      linha.append(ladrilho({ id: mod.id, reach: ultima.alcanca }), texto(
        nome, ultima.versao,
        resumo(mod.resumo || (nome !== mod.id ? mod.id : "")),
        instalado ? resumo(G.voceTem(instalado.version)) : null,
        erro,
      ));
      const fim = novo("div", "ramal-mods-fim");
      const rotulo = andamento?.fase === "instalando" ? G.instalando
        : andamento?.fase === "erro" ? G.tentarDeNovo
          : !instalado ? G.instalar
            : instalado.version === ultima.versao ? G.reinstalar : G.instalarVersao(ultima.versao);
      const instalar = botao(rotulo, "ramal-mods-botao", "instalar:" + mod.id, () => {
        instalarDoModal(mod, ultima).catch((falha) => console.warn(F.mods, falha));
      });
      instalar.disabled = andamento?.fase === "instalando";
      fim.append(instalar);
      linha.append(fim);
      return linha;
    }

    function vazio(frase, rotulo, aoClicar, nota) {
      const bloco = novo("div", "ramal-mods-vazio");
      bloco.append(novo("h3", "", frase));
      if (nota) bloco.append(novo("p", "", nota));
      if (rotulo) {
        const acao = botao(rotulo, "ramal-mods-botao", "vazio", aoClicar);
        bloco.append(acao);
      }
      return bloco;
    }

    // ---- os atos ----

    function alternar(mod) {
      const chave = chaveDoPacote(mod);
      if (rascunho.has(chave)) rascunho.delete(chave);
      else {
        // Um pacote por MOD, como na linha da gestão antiga.
        for (const outra of [...rascunho]) {
          if (outra.split("\u0000")[0] === mod.id) rascunho.delete(outra);
        }
        rascunho.add(chave);
      }
      estado.aviso = "";
      desenharMods().catch((falha) => console.warn(F.mods, falha));
    }

    // A instalação segue com o modal fechado. O desfecho que chega assim fica
    // guardado até a reabertura, que o diz no rodapé.
    let desfechoNaoVisto = null;
    async function instalarDoModal(mod, ultima) {
      const nome = mod.titulo || mod.id;
      estado.instalacoes.set(mod.id, { fase: "instalando", nome });
      estado.aviso = G.instalandoMod(nome);
      desenhar();
      let desfecho;
      try {
        desfecho = await instalarDoCatalogo(mod.id, ultima.versao);
      } catch (falha) {
        desfecho = { ok: false, frase: fraseDeErro(falha) };
      }
      if (desfecho?.ok === false) {
        estado.instalacoes.set(mod.id, { fase: "erro", frase: desfecho.frase, nome });
        estado.aviso = G.naoInstalou(nome);
      } else {
        estado.instalacoes.delete(mod.id);
        estado.aviso = desfecho?.frase ?? "";
      }
      if (janela.camada.hidden) desfechoNaoVisto = { frase: estado.aviso, erro: desfecho?.ok === false };
      await redesenhar();
    }
    /** O que o rodapé diz ao reabrir: o desfecho que chegou fechado, ou a instalação em curso. */
    function avisoDaReabertura() {
      const emCurso = [...estado.instalacoes.values()].filter((i) => i.fase === "instalando");
      const aviso = desfechoNaoVisto?.frase || (emCurso.length ? G.instalandoMod(emCurso.at(-1).nome) : "");
      desfechoNaoVisto = null;
      return aviso;
    }

    async function consultarCatalogo() {
      estado.buscandoCatalogo = true;
      estado.erroDoCatalogo = "";
      desenhar();
      try {
        await buscarOCatalogo();
      } catch (falha) {
        console.warn(F.mods, falha);
      }
      estado.buscandoCatalogo = false;
      estado.erroDoCatalogo = catalogoEmMaos ? "" : porId("catalogo-estado").textContent;
      await redesenhar();
    }

    function irPara(modo) {
      if (lista()) estado.rolagem[estado.modo] = gestao.scrollTop;
      const trocouDeAba = lista() && modo !== estado.modo;
      estado.modo = modo;
      if (trocouDeAba) {
        estado.busca = "";
        estado.rolagem[modo] = 0;
      }
      desenhar();
      gestao.scrollTop = lista() ? estado.rolagem[modo] : 0;
    }

    function voltarALista() {
      const editor = editorAberto();
      if (editor) {
        estado.depois = "lista";
        editor.pedirFechamento("saida-do-produto");
        return;
      }
      estado.modo = estado.origem;
      estado.mod = null;
      desenhar();
      gestao.scrollTop = estado.rolagem[estado.modo] ?? 0;
    }
    voltar.addEventListener("click", voltarALista);

    function escolherAba(chave) {
      if (chave === "instalados" || chave === "disponiveis") {
        if (estado.modo !== chave) irPara(chave);
        return;
      }
      if (chave === "permissoes") {
        const editor = editorAberto();
        estado.aba = "permissoes";
        if (editor) {
          estado.depois = "permissoes";
          editor.pedirFechamento("saida-do-produto");
          return;
        }
        desenhar();
      }
      // «Configuração» manda a ação do MOD pelo `data-acao-de-mod` da aba, e
      // a superfície dele chega por `receber`.
    }
    abas.addEventListener("click", (evento) => {
      const aba = evento.target.closest("[data-aba]");
      if (aba) escolherAba(aba.dataset.aba);
    });
    abas.addEventListener("keydown", (evento) => {
      const todas = [...abas.querySelectorAll("[role=tab]")];
      const atual = todas.indexOf(document.activeElement);
      if (atual < 0) return;
      const passo = evento.key === "ArrowRight" ? 1 : evento.key === "ArrowLeft" ? -1
        : evento.key === "Home" ? -atual : evento.key === "End" ? todas.length - 1 - atual : 0;
      if (!passo) return;
      evento.preventDefault();
      evento.stopPropagation();
      todas[(atual + passo + todas.length) % todas.length].focus();
    });
    busca.addEventListener("input", () => {
      estado.busca = busca.value;
      desenhar();
      gestao.scrollTop = 0;
    });
    busca.addEventListener("keydown", (evento) => {
      // Esc numa busca preenchida limpa a busca. Vazia, fecha o modal.
      if (evento.key === "Escape" && busca.value) {
        evento.preventDefault();
        evento.stopPropagation();
        busca.value = "";
        estado.busca = "";
        desenhar();
      }
    });

    // ---- o desenho ----

    function desenharTopo(mod) {
      if (estado.modo === "detalhe" && mod) {
        voltar.hidden = false;
        marca.replaceChildren(ladrilho(mod));
        titulo.textContent = nomes(mod.id).nome;
        // O identificador é do produto: o nome pode vir do rótulo que o próprio
        // MOD registrou, e a tela dele, aqui dentro, não tem mais cabeçalho.
        sub.textContent = G.deQuem(mod.id, mod.version, mod.api);
        return;
      }
      voltar.hidden = estado.modo !== "avancado";
      const camadas = novo("span", "ramal-mods-icone ramal-mods-tom-roxo");
      camadas.append(icone("m12 3 9 5-9 5-9-5zM3 12l9 5 9-5M3 16l9 5 9-5"));
      marca.replaceChildren(camadas);
      titulo.textContent = F.mods;
      sub.textContent = estado.modo === "avancado" ? G.avancado
        : porId("canais-servidor-nome")?.textContent.trim() ?? "";
    }

    function desenharAbas(partes, atual) {
      abas.replaceChildren(...partes.map(({ chave, rotulo, contagem, acao }) => {
        const aba = botao("", "ramal-mods-aba", "aba:" + chave);
        aba.id = "ramal-mods-aba-" + chave;
        aba.dataset.aba = chave;
        aba.setAttribute("role", "tab");
        aba.setAttribute("aria-selected", String(chave === atual));
        aba.setAttribute("aria-controls", chave === "configuracao" && editorAberto() ? conteudo.id || gestao.id : gestao.id);
        aba.tabIndex = chave === atual ? 0 : -1;
        aba.append(novo("span", "", rotulo));
        if (contagem !== undefined) aba.append(novo("span", "ramal-mods-contagem", String(contagem)));
        if (acao) {
          aba.dataset.modDaAcao = acao.mod;
          aba.dataset.acaoDeMod = acao.acao;
        }
        return aba;
      }));
    }

    function desenharLista() {
      const itens = [];
      const avisos = [];
      const erro = porId("mods-gestao-erro");
      if (erro && !erro.hidden && erro.textContent.trim()) {
        const copia = novo("p", "ramal-mods-erro ramal-mods-faixa", erro.textContent);
        copia.setAttribute("role", "alert");
        avisos.push(copia);
      }
      const semPoder = porId("mods-sem-hospedar");
      if (estado.modo === "instalados" && semPoder && !semPoder.hidden) {
        avisos.push(novo("p", "ramal-mods-nota ramal-mods-faixa", semPoder.textContent));
      }
      if (estado.modo === "instalados") {
        const linhas = principais();
        const falta = faltando();
        for (const par of falta) {
          if (confere(par[0], nomes(par[0]).nome)) itens.push(linhaQueFalta(par));
        }
        for (const linha of linhas) {
          const { nome, resumo: sobre } = nomes(linha.mod.id);
          if (confere(linha.mod.id, nome, sobre)) itens.push(linhaInstalada(linha));
        }
        const soConfiguraveis = soNaSessao();
        for (const id of soConfiguraveis) {
          if (confere(id, nomes(id).nome)) itens.push(linhaSoConfiguravel(id));
        }
        if (itens.length === 0) {
          avisos.push(estado.busca.trim() && (linhas.length || falta.length || soConfiguraveis.length)
            ? vazio(G.nenhumResultado, G.limparBusca, limparBusca)
            : vazio(G.nenhumInstalado, G.verDisponiveis, () => irPara("disponiveis")));
        }
      } else {
        const oferta = disponiveis();
        if (oferta === null) {
          avisos.push(vazio(G.catalogoFechado, estado.buscandoCatalogo ? G.buscando : G.buscarNoCatalogo,
            () => consultarCatalogo().catch((falha) => console.warn(F.mods, falha)), G.catalogoNota));
          const acao = avisos.at(-1).querySelector("button");
          acao.disabled = estado.buscandoCatalogo;
          if (estado.erroDoCatalogo) {
            const falha = novo("p", "ramal-mods-erro", estado.erroDoCatalogo);
            falha.setAttribute("role", "alert");
            avisos.at(-1).append(falha);
          }
        } else {
          for (const item of oferta) {
            if (confere(item.mod.id, item.mod.titulo, item.mod.resumo)) itens.push(linhaDisponivel(item));
          }
          if (itens.length === 0) {
            avisos.push(estado.busca.trim() && oferta.length
              ? vazio(G.nenhumResultado, G.limparBusca, limparBusca)
              : vazio(G.nenhumDisponivel, G.verInstalados, () => irPara("instalados")));
          }
        }
      }
      const ul = novo("ul", "ramal-mods-lista");
      ul.id = "ramal-mods-lista";
      ul.append(...itens);
      vista.replaceChildren(...avisos, ...(itens.length ? [ul] : []));
    }
    function limparBusca() {
      busca.value = "";
      estado.busca = "";
      desenhar();
      busca.focus();
    }

    function secao(nome, ...corpo) {
      const bloco = novo("section", "ramal-mods-secao");
      bloco.append(novo("h3", "", nome), ...corpo);
      return bloco;
    }
    function itens(frases) {
      const ul = novo("ul", "ramal-mods-itens");
      ul.append(...frases.map((frase) => novo("li", "", frase)));
      return ul;
    }
    function desenharPermissoes(mod) {
      const editor = configuraveis.get(mod.id);
      const nota = novo("div", "ramal-mods-nota");
      nota.append(novo("strong", "", editor ? G.comAjustes : G.semAjustes), novo("p", "", G.ondeFicamAsPermissoes));
      const alcances = Array.isArray(mod.reach) ? mod.reach : [];
      const poderes = Array.isArray(mod.poderes) ? mod.poderes : [];
      const maquina = [
        poderes.includes("porta") && G.porta,
        poderes.includes("programa") && G.programa,
        mod.maquina && G.rodaNaMaquina,
        mod.server && G.rodaNoServidor,
        mod.tema && G.mudaAparencia,
      ].filter(Boolean);
      const identificacao = [
        mod.id,
        mod.version ? G.versaoEApi(mod.version, mod.api) : "",
        mod.hash ? G.codigo(`${String(mod.hash).slice(0, 16)}…`) : "",
        mod.repo ? G.fonte(mod.repo) : "",
      ].filter(Boolean);
      vista.replaceChildren(
        nota,
        secao(G.declara, alcances.length ? itens(alcances) : novo("p", "", G.nadaDeclarado)),
        secao(G.maquina, maquina.length ? itens(maquina) : novo("p", "", G.semMaquina)),
        secao(G.identificacao, itens(identificacao)),
      );
    }

    function desenharRodape(mod) {
      const editor = editorAberto();
      rodape.hidden = Boolean(editor) && estado.modo === "detalhe";
      if (rodape.hidden) return;
      const fechar = () => janela.sair.click();
      if (estado.modo === "detalhe" && mod) {
        situacao.textContent = mod.id;
        const partes = [botao(F.voltarAosMods, "ramal-mods-botao", "rodape:voltar", voltarALista)];
        const configurar = configuraveis.get(mod.id);
        if (configurar) {
          const abrir = botao(G.abrirConfiguracao, "ramal-mods-botao ramal-mods-primario", "rodape:configurar", () => {
            estado.depois = "lista";
          });
          abrir.dataset.modDaAcao = mod.id;
          abrir.dataset.acaoDeMod = configurar.acao;
          partes.push(abrir);
        }
        acoes.replaceChildren(...partes);
        return;
      }
      if (estado.modo === "avancado") {
        situacao.textContent = "";
        acoes.replaceChildren(botao(G.concluir, "ramal-mods-botao", "rodape:concluir", fechar));
        return;
      }
      const { ligar, desligar } = pendencias();
      const pendentes = ligar.length + desligar.length;
      if (pendentes && podeMexer()) {
        situacao.textContent = G.pendentes(pendentes);
        const descartar = botao(G.descartar, "ramal-mods-botao", "rodape:descartar", () => {
          estado.aviso = "";
          descartarORascunho();
        });
        const salvar = botao(salvando ? G.salvando : G.salvar, "ramal-mods-botao ramal-mods-primario", "rodape:salvar", () => {
          salvarAlteracoes().catch((falha) => console.warn(F.mods, falha));
        });
        descartar.disabled = salvando;
        salvar.disabled = salvando;
        acoes.replaceChildren(descartar, salvar);
        return;
      }
      situacao.textContent = estado.aviso || G.ativos(ativos());
      acoes.replaceChildren(
        botao(G.avancado, "ramal-mods-botao ramal-mods-discreto", "rodape:avancado", () => {
          estado.origem = estado.modo;
          irPara("avancado");
        }),
        botao(G.concluir, "ramal-mods-botao", "rodape:concluir", fechar),
      );
    }

    /** Redesenha a partir do que já está lido, devolvendo o foco ao mesmo controle. */
    function desenhar() {
      const ativo = document.activeElement;
      const foco = caixa.contains(ativo) ? ativo?.dataset?.foco : null;
      const mod = estado.mod ? instalados.find((m) => m.id === estado.mod && (m.enabled || rascunho.has(chaveDoPacote(m))))
        ?? instalados.find((m) => m.id === estado.mod) ?? { id: estado.mod } : null;
      const editor = editorAberto();
      desenharTopo(mod);
      const naLista = lista();
      barra.hidden = estado.modo === "avancado";
      busca.hidden = !naLista;
      if (naLista) {
        const oferta = disponiveis();
        if (busca.value !== estado.busca) busca.value = estado.busca;
        desenharAbas([
          { chave: "instalados", rotulo: G.instalados, contagem: principais().length + faltando().length + soNaSessao().length },
          { chave: "disponiveis", rotulo: G.disponiveis, contagem: oferta ? oferta.length : undefined },
        ], estado.modo);
      } else if (estado.modo === "detalhe") {
        const configurar = configuraveis.get(estado.mod);
        const partes = [{ chave: "permissoes", rotulo: G.permissoes }];
        if (configurar) {
          partes.push({
            chave: "configuracao", rotulo: G.configuracao,
            acao: editor ? null : { mod: estado.mod, acao: configurar.acao },
          });
        }
        desenharAbas(partes, editor ? "configuracao" : "permissoes");
      }
      vista.hidden = estado.modo === "avancado";
      avancado.hidden = estado.modo !== "avancado";
      if (naLista) desenharLista();
      else if (estado.modo === "detalhe" && mod && !editor) desenharPermissoes(mod);
      desenharRodape(mod);
      if (foco) {
        const alvo = caixa.querySelector(`[data-foco="${CSS.escape(foco)}"]`);
        if (alvo && focavel(alvo)) alvo.focus({ preventScroll: true });
        else if (!caixa.contains(document.activeElement)) gestao.focus({ preventScroll: true });
      }
    }

    async function redesenhar() {
      const minha = ++leitura;
      let lidos = [];
      try {
        lidos = await invoke("mods_instalados");
      } catch {
        lidos = [];
      }
      if (minha !== leitura) return;
      instalados = Array.isArray(lidos) ? lidos : [];
      if (!janela.camada.hidden) desenhar();
    }

    // Todo redesenho da gestão (o rascunho, o SALVAR, a instalação, uma fase
    // que mudou) redesenha também esta vista, com o modal aberto.
    const desenharAGestao = desenharMods;
    desenharMods = async (...argumentos) => {
      const feito = await desenharAGestao(...argumentos);
      if (!janela.camada.hidden) await redesenhar();
      return feito;
    };

    return {
      /** O modal abre na lista de instalados, do começo e sem busca. */
      reiniciar() {
        // Com uma instalação em curso, ou uma falha que chegou com o modal
        // fechado, ele reabre em Disponíveis, onde está a linha dela.
        const naLinha = Boolean(desfechoNaoVisto?.erro)
          || [...estado.instalacoes.values()].some((i) => i.fase === "instalando");
        const modo = naLinha && catalogoEmMaos ? "disponiveis" : "instalados";
        Object.assign(estado, {
          modo, busca: "", origem: modo, mod: null,
          aba: "permissoes", depois: "lista", aviso: avisoDaReabertura(), erroDoCatalogo: "",
        });
        estado.rolagem = { instalados: 0, disponiveis: 0 };
        busca.value = "";
        desenhar();
      },
      configuraveis(entradas) {
        const antes = JSON.stringify([...configuraveis]);
        configuraveis.clear();
        for (const item of entradas) {
          configuraveis.set(item.mod, { rotulo: item.rotulo || item.mod, acao: item.acaoPrincipal });
        }
        if (JSON.stringify([...configuraveis]) !== antes && !janela.camada.hidden) desenhar();
      },
      aoReceber(editor) {
        if (lista()) {
          estado.origem = estado.modo;
          estado.rolagem[estado.modo] = gestao.scrollTop;
        }
        estado.modo = "detalhe";
        estado.mod = editor.id;
        estado.aba = "configuracao";
        desenhar();
      },
      aoFecharEditor(id) {
        if (estado.depois === "permissoes") {
          estado.depois = "lista";
          estado.aba = "permissoes";
          desenhar();
          caixa.querySelector('[data-foco="aba:permissoes"]')?.focus();
          return;
        }
        estado.modo = estado.origem;
        estado.mod = null;
        desenhar();
        gestao.scrollTop = estado.rolagem[estado.modo] ?? 0;
        const anterior = caixa.querySelector(`[data-foco="${CSS.escape("configurar:" + id)}"]`);
        (anterior && focavel(anterior) ? anterior : janela.sair).focus();
      },
      antesDaLista() {
        if (!busca.hidden && !barra.hidden) return busca;
        return abas.querySelector('[aria-selected="true"]') ?? (voltar.hidden ? janela.sair : voltar);
      },
    };
  }

  /** O editor de cargos usa a seção do servidor e o mesmo caminho de volta.
   * A Moderação pode pedir o retorno à pessoa escolhida. */
  function montarAjustes() {
    const f = F.preferencias;
    const janela = porId("tela-server");
    const grupo = porId("server-grupo-servidor");
    const secoes = janela.querySelector('[aria-labelledby="server-grupo-servidor"]');
    const cargos = porId("cargos");
    const botao = porId("secao-cargos");
    const painel = novo("div", "ramal-cargos");
    painel.id = "painel-cargos";
    painel.hidden = true;
    janela.querySelector(".server-painel").append(painel);
    botao.dataset.painel = painel.id;
    botao.dataset.titulo = f.cargos;
    botao.setAttribute("aria-controls", painel.id);
    botao.classList.remove("server-secao-camada");
    porId("secao-servidor").dataset.titulo = f.nomeEImagem;
    for (const [id, nome] of [["secao-versoes", f.versoes], ["secao-atualizacao", f.atualizar]]) {
      const item = porId(id);
      item.dataset.titulo = nome;
      porOTexto(item.querySelector(".server-secao-nome"), nome);
    }
    const ajuda = novo("details", "ramal-cargos-regra");
    ajuda.append(novo("summary", "", f.regras));
    const regra = cargos.querySelector(".cargos-regra");
    regra.before(ajuda);
    ajuda.append(regra);

    const anterior = novo("button", "ramal-ajustes-voltar");
    anterior.type = "button";
    anterior.append(icone("M19 12H5m6-6-6 6 6 6"), novo("span", "", f.voltar));
    anterior.hidden = true;
    janela.querySelector(".server-faixa").prepend(anterior);

    let origem = null;
    let lugar = null;
    let atalho = null;
    function secao(id) {
      if (id !== botao.id) {
        sair();
        return;
      }
      if (lugar) return;
      const atual = secoes.querySelector('[aria-current="true"]');
      origem = atalho?.voltar ?? (atual !== botao ? atual : null);
      anterior.hidden = !origem;
      if (origem) anterior.title = f.destino(typeof origem === "function"
        ? f.moderacao : origem.querySelector(".server-secao-nome").textContent);
      lugar = document.createComment("cargos");
      cargos.replaceWith(lugar);
      painel.append(cargos);
      painel.hidden = false;
      cargos.dataset.embutido = "";
      cargosOrientarAbas();
      cargos.setAttribute("role", "region");
      cargos.removeAttribute("aria-modal");
      abrirCargos(atalho?.opcoes ?? {});
    }
    function sair() {
      if (!lugar) return;
      anterior.hidden = true;
      ajuda.open = false;
      fecharCargos({ devolverFoco: false });
      lugar.replaceWith(cargos);
      cargos.setAttribute("role", "dialog");
      cargos.setAttribute("aria-modal", "true");
      delete cargos.dataset.embutido;
      cargosOrientarAbas();
      painel.hidden = true;
      botao.setAttribute("aria-current", "false");
      origem = lugar = null;
    }
    function voltar({ pelaTecla = false } = {}) {
      if (!lugar) return false;
      // O botão do cabeçalho vai à seção anterior. No modo de uma coluna
      // o editor tem sua própria volta à lista, que Esc percorre primeiro.
      if (pelaTecla) {
        const lista = [...painel.querySelectorAll(".cargos-voltar")].find(focavel);
        if (lista) {
          lista.click();
          return true;
        }
      }
      if (!origem) return false;
      const destino = origem;
      if (typeof destino === "function") {
        fecharServer();
        if (janela.hidden) destino();
        return true;
      }
      if (destino.closest("li")?.hidden) return false;
      abrirSecao(destino.id);
      destino.focus({ preventScroll: true });
      return true;
    }
    anterior.addEventListener("click", () => voltar());
    return {
      titulo(porta) {
        const servidor = porta === "servidor";
        const visivel = servidor && [...secoes.children].some((item) => !item.hidden);
        grupo.hidden = secoes.hidden = !visivel;
        return servidor
          ? { titulo: f.gerenciar, anuncio: f.gerenciarAjuda }
          : { titulo: f.pessoal, anuncio: f.pessoalAjuda };
      },
      secao, sair, voltar,
      abrirCargos(opcoes, voltar) {
        atalho = { opcoes, voltar };
        try {
          const abrindo = abrirServer("tela-sessao", "servidor");
          abrirSecao(botao.id);
          return abrindo;
        } finally {
          atalho = null;
        }
      },
    };
  }

  // O menu conserva os comandos da sessão, sem repetir a capa da coluna.
  const servidor = paineis.querySelector(".canais-servidor");
  const abrirMenu = porId("menu-servidor-abrir");
  const menu = porId("menu-servidor");
  abrirMenu.prepend(novo("span", "ramal-menu-nome", F.preferencias.servidor));
  abrirMenu.title = F.preferencias.gerenciar;
  abrirMenu.querySelector(".menu-servidor-seta").replaceChildren(icone("m6 9 6 6 6-6"));
  // A lista de salas rola. O menu aberto deve caber fora dessa rolagem.
  const alinharMenu = () => {
    if (menu.hidden) return;
    const { bottom, right } = abrirMenu.getBoundingClientRect();
    menu.style.top = (bottom + 6) + "px";
    menu.style.right = (innerWidth - right) + "px";
  };
  new MutationObserver(alinharMenu).observe(menu, { attributeFilter: ["hidden"] });
  window.addEventListener("resize", alinharMenu);

  // ---- as salas de voz, como ramais ----
  const voz = novo("section", "ramal-voz");
  voz.setAttribute("aria-label", F.salasDeVoz);
  const cabecaDasSalas = paineis.querySelector(".canais-cabeca-salas");
  const salas = porId("lista-voice_rooms");
  if (cabecaDasSalas) {
    cabecaDasSalas.append(servidor);
    voz.append(cabecaDasSalas);
  }
  if (salas) voz.append(salas);

  const chamada = porId("painel-chamada");
  const engrenagemPessoal = porId("botao-server-sessao");
  porId("painel-chamada-sala").prepend(novo("span", "ramal-voltar", F.voltar));

  // ---- a coluna do Ramal v5 ----
  const trilha = paineis.querySelector(".trilha");
  trilha.after(voz, chamada);
  // Um único cartão acompanha o perfil. Ao trocar de tela ele também passa
  // a pertencer à tela visível, para respeitar os modais e a ordem de foco.
  const entrada = porId("tela-boot");
  const seguirAChamada = () => {
    const naEntrada = !entrada.hidden;
    const destino = naEntrada ? entrada : paineis;
    if (chamada.parentNode !== destino) {
      if (naEntrada) entrada.append(chamada);
      else voz.after(chamada);
    }
    desenharOPainelDaChamada(naEntrada ? null : desenhado);
  };
  new ResizeObserver(() => {
    if (!chamada.hidden) chamada.parentElement.style.setProperty("--ramal-reserva-voz", (chamada.offsetHeight + 19) + "px");
  }).observe(chamada);
  // O cartão é fixo na janela. Quando a barra de baixo aparece (os selos de
  // jogo), o pé dos painéis sobe e o cartão sobe junto, sem cobri-la.
  new ResizeObserver(() => {
    if (!paineis.getClientRects().length) return;
    const pe = Math.max(0, Math.round(innerHeight - paineis.getBoundingClientRect().bottom));
    paineis.style.setProperty("--ramal-pe-dos-paineis", pe + "px");
  }).observe(paineis);
  const trocaDeTela = new MutationObserver(seguirAChamada);
  for (const no of [entrada, tela]) trocaDeTela.observe(no, { attributeFilter: ["hidden"] });
  acompanharCameraNaSala();
  aoMudaremAsSessoes.push(seguirAChamada);
  seguirAChamada();
  const inicio = porId("trilha-inicio");
  inicio.classList.add("ramal-inicio");
  inicio.replaceChildren(icone("m3 10 9-7 9 7v11h-6v-7H9v7H3z"), rotulo(F.inicio));
  const adicionar = porId("trilha-adicionar");
  adicionar.replaceChildren(icone("M12 4v16M4 12h16"), rotulo(F.novoServidor));
  adicionar.setAttribute("aria-label", F.novoServidor);

  const coluna = novo("div", "ramal-coluna");
  const marca = novo("div", "ramal-marca");
  marca.setAttribute("aria-hidden", "true");
  marca.append(trilha.querySelector(".trilha-chama"), novo("span", "", "SEELE"));

  // Os símbolos da coluna do Ramal (24 × 24) acionam os comandos do app.
  function atalho(classe, palavra, desenho, fazer) {
    const botao = novo("button", classe);
    botao.type = "button";
    botao.append(icone(desenho), rotulo(palavra));
    botao.addEventListener("click", fazer);
    return botao;
  }
  coluna.append(marca, inicio, adicionar);

  // As placas originais conservam ícone, sessão, não lidas, voz, nome
  // acessível e ouvintes. Só a lista rola quando há muitos servidores.
  const redes = novo("section", "ramal-servidores");
  redes.setAttribute("aria-labelledby", "trilha-titulo");
  porId("trilha-titulo").textContent = FRASES_DO_MENU_DO_SERVIDOR.meus;
  redes.append(...trilha.querySelectorAll(":scope > [id]"));
  trilha.removeAttribute("aria-labelledby");
  trilha.setAttribute("aria-label", F.navegacao);
  coluna.append(redes);
  trilha.replaceChildren(coluna);

  // As sessões abertas já trazem a legenda. O histórico, o servidor
  // hospedado e o modo de sessão única têm botões feitos em outros fluxos.
  function rotularServidores() {
    for (const botao of redes.querySelectorAll("button.trilha-item:not(.trilha-sessao)")) {
      const nome = botao.classList.contains("trilha-hospedado") ? hospedadoNaTela?.nome
        : botao.dataset.nome || botao.title.split(" · ")[0];
      const texto = nome?.trim() || F.semNome;
      if (botao.dataset.ramalNome !== texto) botao.dataset.ramalNome = texto;
    }
  }

  // Um atalho ou o leitor de tela pode trocar de servidor sem rolar até
  // ele. Só seguir a seleção quando ela muda ou a lista perde espaço.
  // Atualizar um ícone ou o número de mensagens não desfaz a rolagem manual.
  // Na placa atual aparece o banner do servidor. Para as outras sessões
  // vale a última capa daquela sessão, nunca a de quem acabou de abrir.
  const capasDasSessoes = new Map();
  const pedidosDeCapa = new WeakMap();
  function pintarCapaDaPlaca(placa, uri) {
    let fundo = placa.querySelector(".ramal-placa-capa");
    if (!uri) {
      fundo?.remove();
      return;
    }
    if (!fundo) {
      fundo = novo("span", "ramal-placa-capa");
      fundo.setAttribute("aria-hidden", "true");
      placa.append(fundo);
    }
    porImagemQueSeMexe(fundo, uri, { fundo: true });
  }
  function atualizarCapasDaTrilha() {
    const visivel = efeitoDosOutrosLigado("banner");
    const lista = sessoesNaTela ?? [];
    const sessoes = new Map(lista.map((s) => [String(s.carimbo?.sessao), s]));
    const abertas = new Set(lista.map((s) => chaveDoIcone(s.carimbo)));
    for (const chave of capasDasSessoes.keys()) {
      if (!abertas.has(chave)) capasDasSessoes.delete(chave);
    }
    const atual = chaveDoIcone();
    if (atual === bannerDesenhado.chave) capasDasSessoes.set(atual, bannerDesenhado.uri);
    for (const placa of redes.querySelectorAll("button.trilha-item")) {
      const sessao = sessoes.get(placa.dataset.sessao);
      const chave = sessao ? chaveDoIcone(sessao.carimbo) : placa.id === "trilha-server" ? atual : null;
      const alvo = sessao?.endereco ?? placa.dataset.alvo;
      const conhecido = alvo && conhecidosDaTrilha?.find((item) => item.alvo === alvo);
      if (!visivel || capasDasSessoes.has(chave) || !conhecido?.tem_banner) {
        pedidosDeCapa.delete(placa);
        pintarCapaDaPlaca(placa, visivel && capasDasSessoes.get(chave));
        continue;
      }
      const pedido = imagemDoConhecido("banner_do_conhecido", conhecido);
      if (pedidosDeCapa.get(placa) === pedido && placa.querySelector(".ramal-placa-capa")) continue;
      pedidosDeCapa.set(placa, pedido);
      pintarCapaDaPlaca(placa, null);
      pedido.then((uri) => {
        if (placa.isConnected && pedidosDeCapa.get(placa) === pedido) pintarCapaDaPlaca(placa, uri);
      });
    }
  }
  const verBanner = new MutationObserver(atualizarCapasDaTrilha);
  verBanner.observe(porId("canais-servidor-banner"), { subtree: true, attributeFilter: ["src", "hidden"] });
  document.addEventListener("seele:efeitos-dos-outros", atualizarCapasDaTrilha);

  let servidorAtual;
  const revelarNaColuna = (botao) => {
    if (!botao || !redes.clientHeight) return;
    const topo = redes.getBoundingClientRect().top + redes.clientTop;
    const fim = topo + redes.clientHeight;
    const placa = botao.getBoundingClientRect();
    if (placa.top < topo) redes.scrollTop -= Math.ceil(topo - placa.top);
    else if (placa.bottom > fim) redes.scrollTop += Math.ceil(placa.bottom - fim);
  };
  const acompanharServidor = () => {
    rotularServidores();
    atualizarCapasDaTrilha();
    const atual = redes.querySelector('#trilha-sessoes:not([hidden]) [aria-current="true"], #trilha-server:not([hidden])');
    if (atual === servidorAtual) return;
    servidorAtual = atual;
    revelarNaColuna(atual);
  };
  acompanharServidor();
  new MutationObserver(acompanharServidor).observe(redes, {
    childList: true, subtree: true, attributes: true, attributeFilter: ["hidden", "title", "aria-current"],
  });
  new ResizeObserver(() => {
    const foco = document.activeElement;
    revelarNaColuna(redes.contains(foco) ? foco : servidorAtual);
  }).observe(redes);

  const cartelaDePessoas = document.querySelector("#titulo-pessoas > span:first-child");
  if (cartelaDePessoas) cartelaDePessoas.textContent = F.pessoas;

  // Voltar da grade pelo canal já aberto não troca de canal, não cancela
  // uma resposta e não desconecta a voz. Os demais usam a troca normal.
  porId("lista-linhas").addEventListener("click", (evento) => {
    if (!evento.target.closest('button[data-linha][aria-current="true"]')) return;
    if (!porId("vista-conversa").hidden || porId("vista-chamada").hidden || tela.dataset.vista === "ligacao") return;
    evento.stopPropagation();
    fecharChamada();
    porId("campo-mensagem").focus();
  }, true);

  // Pessoas mantém o botão original para conservar Esc e a volta do foco.
  // Os canais de texto já estão à vista ao lado da conversa.
  const compacta = tela.querySelector(".sessao-navegacao");
  const pessoas = compacta.querySelector(".linha-pessoas");
  pessoas.classList.add("ramal-trilha-pessoas");
  pessoas.replaceChildren(icone("M15 7a3 3 0 1 1-6 0 3 3 0 1 1 6 0zM4 21v-3a8 8 0 0 1 16 0v3"), rotulo(F.pessoas));
  const pe = novo("div", "ramal-trilha-pe");
  pe.append(pessoas);
  if (atalhoAmigos) pe.append(atalhoAmigos("ramal-trilha-amigos"));
  compacta.remove();
  coluna.append(pe);

  // A permissão é a do item do menu. Conferir de novo no clique, inclusive
  // quando a sessão acabou de mudar.
  const convite = ITENS_DO_MENU_DO_SERVIDOR.find((item) => item.id === "menu-servidor-convidar");
  const convidar = atalho("ramal-trilha-convidar", F.convidar, "M13 8a3 3 0 1 1-6 0 3 3 0 1 1 6 0zM2 21v-2a8 8 0 0 1 14-5m3-6v8m-4-4h8", () => {
    if (convite.mostra()) Promise.resolve(convite.fazer()).catch((erro) => console.warn(F.convidar, erro));
  });
  const conferirConvite = () => porOEscondido(convidar, !convite.mostra());
  conferirConvite();
  CASCA.depoisDeDesenhar.push(conferirConvite);
  new MutationObserver(conferirConvite).observe(porId("secao-porta-item"), { attributes: true, attributeFilter: ["hidden"] });

  const mods = atalho("ramal-trilha-mods", F.mods, "m3 6 9-4 9 4-9 5zM3 6v12l9 4 9-4V6m-9 5v11", () => CASCA.modaisDoServidor.mods(mods));
  CASCA.modaisDoServidor = montarModaisDoServidor(pessoas, mods);
  const ajustes = atalho("ramal-trilha-configuracoes", F.ajustes, "M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6", () => {
    ajustes.focus({ preventScroll: true });
    engrenagemPessoal.click();
  });
  ajustes.id = "trilha-configuracoes";
  ajustes.title = F.preferencias.pessoal;
  ajustes.dataset.icone = "ajustes";
  ajustes.setAttribute("aria-haspopup", "dialog");
  ajustes.setAttribute("aria-controls", "tela-server");
  pe.append(convidar, mods, ajustes);

  function vinculoDoPerfil() {
    const registro = estadoDoPadrao.seguimento;
    if (!perfisOficiais.disponivel || !registro?.servidor ||
        registro.chave !== String(vistaDaJanela.sessao) + ":" + perfisOficiais.me) return null;
    return registro;
  }

  function perfilProprioNaVista() {
    const registro = vinculoDoPerfil();
    return Boolean(registro && !registro.segue && perfilOficial(perfisOficiais.me));
  }

  // O perfil da coluna usa o retrato e o editor do cartão do operador.
  const quem = porId("operador-quem");
  if (quem) {
    const conta = novo("button", "ramal-conta");
    conta.type = "button";
    conta.setAttribute("aria-haspopup", "dialog");
    conta.setAttribute("aria-controls", "perfil");
    const avatar = novo("span", "ramal-trilha-avatar");
    avatar.setAttribute("aria-hidden", "true");
    const nome = novo("strong", "ramal-conta-nome");
    const identificacao = novo("small", "", F.seuPerfil);
    conta.append(avatar, nome, identificacao);
    // A foto local pode terminar de carregar depois do histórico.
    const fotoLocal = porId("boot-perfil-inicial");
    if (fotoLocal) new MutationObserver(() => {
      if (idDoRetratoLocal == null) return;
      for (const no of tela.querySelectorAll("[data-pessoa-do-avatar]")) {
        if (no.dataset.pessoaDoAvatar === idDoRetratoLocal) aplicarAvatar(no);
      }
    }).observe(fotoLocal, { childList: true, subtree: true, attributeFilter: ["src"] });
    conta.dataset.corPropria = "sim";
    CASCA.depoisDeDesenhar.push((snapshot) => {
      vestirCapa(conta, snapshot.me);
      vestirAvatar(avatar, snapshot.me, (snapshot.nickname || "?").trim().charAt(0).toUpperCase());
      atualizarNome();
    });
    function atualizarNome() {
      const texto = (porId("operador-nome")?.textContent ?? "").trim();
      const proprio = perfilProprioNaVista();
      const descricao = proprio ? F.personalizar.proprio
        : vinculoDoPerfil()?.segue ? F.personalizar.padrao : F.seuPerfil;
      const padrao = perfilPadraoAtual()?.nome_exibido?.trim();
      const detalhe = proprio ? F.personalizar.conta(padrao) : descricao;
      const rotulo = [F.seuPerfil, texto, detalhe !== F.seuPerfil ? detalhe : ""].filter(Boolean).join(" · ");
      porOTexto(identificacao, descricao);
      porOTexto(nome, texto);
      porOTitulo(conta, rotulo);
      if (conta.getAttribute("aria-label") !== rotulo) conta.setAttribute("aria-label", rotulo);
    }
    new MutationObserver(atualizarNome).observe(porId("operador-nome"), { childList: true, subtree: true, characterData: true });
    conta.addEventListener("click", () => {
      conta.focus({ preventScroll: true });
      quem.click();
    });
    coluna.append(conta);
  }

  // ---- a região `operador.barra`, na folha «Seu perfil» (decisão 3) ----
  //
  // No protótipo não há bloco do operador, e sem ele o que um MOD acrescenta
  // à barra de quem está conectado (o ponto `operador.barra`) não aparecia em
  // lugar nenhum. Vai para a folha que «Seu perfil» abre (`#perfil`), logo
  // abaixo do título, como o celular a leva para logo abaixo de SEU PERFIL
  // (`celular-ajustes.js`). O mesmo nó, e não uma cópia: quem a desenha a acha
  // pelo id (`aplicarARegiao`, `CONTEINERES_DOS_PONTOS`), e o contrato do MOD
  // não muda. A capa de quem usa já veste o cabeçalho dessa folha
  // (`abrirPerfil`). As cores que um tema dá à região são escritas no
  // `.operador` (`escreverAsRegioesDoTema`, `base.js`); aqui elas são
  // repetidas na região, para o tema dela continuar valendo onde ela está.
  const regiaoDoOperador = porId("operador-mods");
  const cabecaDoPerfil = document.querySelector("#perfil .perfil-cabeca");
  const blocoDoOperador = tela.querySelector(".operador");
  if (regiaoDoOperador && cabecaDoPerfil) {
    regiaoDoOperador.classList.add("ramal-perfil-mods");
    cabecaDoPerfil.after(regiaoDoOperador);
    if (blocoDoOperador) {
      const copiadas = new Set();
      const copiarAsCores = () => {
        const agora = new Set();
        for (const nome of blocoDoOperador.style) {
          if (!nome.startsWith("--") && nome !== "color" && nome !== "background-color") continue;
          agora.add(nome);
          const valor = blocoDoOperador.style.getPropertyValue(nome);
          if (regiaoDoOperador.style.getPropertyValue(nome) !== valor) regiaoDoOperador.style.setProperty(nome, valor);
        }
        for (const nome of copiadas) if (!agora.has(nome)) regiaoDoOperador.style.removeProperty(nome);
        copiadas.clear();
        for (const nome of agora) copiadas.add(nome);
      };
      copiarAsCores();
      new MutationObserver(copiarAsCores).observe(blocoDoOperador, { attributes: true, attributeFilter: ["style"] });
    }
  }

  // ---- a folha «Seu perfil» como a «Editar meu perfil» do protótipo (marco 4) ----
  //
  // Só o vestido (`ramal.css`, seção 29): o título do protótipo e, dentro de
  // um servidor, o nome dele em cima, pequeno. Os campos, o SALVAR e o
  // CANCELAR são os de sempre (`abrirPerfil`, `perfis.js`); o título volta a
  // ser escrito por `abrirPerfil` a cada abertura, e a pergunta do nome, que
  // tem o título dela, fica como está.
  const caixaDoPerfil = porId("perfil");
  const tituloDoPerfil = porId("perfil-titulo");
  if (caixaDoPerfil && tituloDoPerfil) {
    const servidorDoPerfil = novo("small", "ramal-perfil-servidor");
    servidorDoPerfil.setAttribute("aria-live", "polite");
    servidorDoPerfil.hidden = true;
    tituloDoPerfil.after(servidorDoPerfil);
    // O editor e a prévia usam o mesmo cartão da lista. Nos servidores
    // antigos a prévia acompanha apenas o nome e a imagem desta máquina.
    // A saída da folha continua uma só (`pedirParaSairDoPerfil`,
    // `camada-nomear.js`): o CANCELAR do rodapé vai para o canto e passa a
    // dizer «Fechar», como no protótipo, que não desenha CANCELAR. É o mesmo
    // botão (o mesmo id e o mesmo ouvinte), e não um segundo. Na pergunta do
    // nome, que tem o título dela, ele volta ao rodapé como CANCELAR.
    const rodapeDoPerfil = porId("perfil-fim-normal");
    const sairDoPerfil = porId("perfil-cancelar");
    const salvarOPerfil = porId("perfil-salvar");
    const previaDoPerfil = novo("div", "ramal-perfil-previa");
    previaDoPerfil.setAttribute("aria-hidden", "true");
    previaDoPerfil.dataset.rotulo = F.previa;
    previaDoPerfil.hidden = true;
    const previaComPerfis = porId("perfil-previa-cartao");
    if (previaComPerfis) previaComPerfis.dataset.rotulo = F.previa;
    // O formulário abrange a área de edição e o rodapé. Assim Salvar e
    // Descartar ficam sempre à vista, sem cobrir o último campo ao rolar.
    const formulario = porId("perfil-forma");
    const corpo = caixaDoPerfil.querySelector(".perfil-corpo");
    const painel = corpo.querySelector(".perfil-painel");
    const fim = formulario.querySelector(".perfil-fim");
    const campos = novo("div", "ramal-perfil-campos");
    const visual = novo("div", "ramal-perfil-visual");
    const imagens = porId("perfil-imagens");
    imagens.querySelector(".perfil-bloco-imagem[data-lado='Foto'] .perfil-bloco-formato").textContent = F.fotoQuadrada;
    imagens.querySelector(".perfil-bloco-imagem[data-lado='Capa'] .perfil-bloco-formato").textContent = F.proporcaoCapa;
    imagens.append(novo("p", "nota ramal-perfil-formatos", F.formatosDoPerfil),
      novo("p", "nota ramal-perfil-imediatas", F.fotosImediatas));
    visual.append(previaComPerfis, previaDoPerfil, imagens);
    rodapeDoPerfil.prepend(porId("perfil-padrao-faixa"));
    campos.append(...formulario.children);
    corpo.before(formulario);
    painel.append(campos, visual);
    formulario.append(corpo, fim);
    // Os dois destinos usam o mesmo formulário, as mesmas validações e
    // a mesma prévia. Trocar de destino nunca grava nem copia um perfil.
    function montarDestinosDoPerfil() {
      const frases = F.personalizar;
      const destinos = novo("div", "ramal-perfil-destinos");
      destinos.setAttribute("role", "group");
      destinos.setAttribute("aria-label", frases.onde);
      destinos.hidden = true;
      function destinoDoPerfil(rotulo) {
        const botao = novo("button", "");
        botao.type = "button";
        botao.setAttribute("aria-controls", "perfil-forma");
        const miniatura = novo("span", "ramal-perfil-miniatura");
        miniatura.setAttribute("aria-hidden", "true");
        const nome = novo("small", "");
        botao.append(miniatura, novo("span", "", rotulo), nome);
        destinos.append(botao);
        function mostrar(texto, foto) {
          porOTexto(nome, texto);
          porOTitulo(botao, texto ? rotulo + " · " + texto : rotulo);
          porOTexto(miniatura, foto ? "" : (Array.from(texto)[0] || "·").toUpperCase());
          pintarOFundo(miniatura, foto || null);
        }
        return { botao, mostrar };
      }
      const padraoDaConta = destinoDoPerfil(frases.padrao);
      const nesteServidor = destinoDoPerfil(frases.aqui);
      const geral = padraoDaConta.botao;
      const aqui = nesteServidor.botao;
      cabecaDoPerfil.append(destinos);
      const pergunta = porId("perfil-fim-descartar").querySelector(".perfil-fim-pergunta");
      const cancelar = porId("perfil-continuar");
      const confirmar = porId("perfil-descartar");
      const usar = porId("perfil-padrao-usar");
      const textos = [pergunta.textContent, cancelar.textContent, confirmar.textContent];
      const origem = () => String(vistaDaJanela.sessao) + ":" + vistaDaJanela.geracao;
      let contexto = null;
      let pendente = null;
      let enviando = false;

      function ocupado() {
        return enviando || Object.values(editorDoPerfil.estadoDaImagem).includes("enviando");
      }
      function podeGravar() {
        if (!contexto || editorDoPerfil.modo === "padrao" || contexto.inicial) return true;
        if (contexto.origem === origem() && !tela.hidden && contexto.snapshot?.me === perfisOficiais.me) return true;
        recusarPerfil(frases.mudou);
        return false;
      }
      function textoDeSalvar() {
        if (!contexto || editorDoPerfil.modo === "nativo") return F.salvarPerfil;
        return editorDoPerfil.modo === "padrao" ? frases.salvarPadrao : frases.salvarAqui;
      }
      function descrever(modo, texto, tom) {
        if (!contexto) return texto;
        const { nome, inicial } = contexto;
        const proprio = !inicial && perfilProprioNaVista();
        const exibido = contexto.duplo && (perfilOficial(contexto.snapshot.me)?.nome_exibido?.trim() || contexto.apelido);
        if (contexto.duplo) {
          const base = perfilPadraoAtual() ?? contexto.padrao;
          const conta = base.nome_exibido?.trim() || contexto.local || F.preferencias.semNome;
          const pessoa = contexto.snapshot.me;
          const foto = base.foto?.url;
          padraoDaConta.mostrar(conta, foto);
          nesteServidor.mostrar(exibido || conta, fotoOficial(pessoa) || (!proprio && foto));
        }
        geral.setAttribute("aria-pressed", String(modo === "padrao"));
        aqui.setAttribute("aria-pressed", String(modo === "oficial"));
        const onde = inicial ? frases.padrao : !contexto.duplo ? nome
          : proprio ? frases.naoSegue(nome) : estadoDoPadrao.seguimento?.segue ? frases.segue(nome) : nome;
        servidorDoPerfil.textContent = onde;
        servidorDoPerfil.title = onde;
        servidorDoPerfil.hidden = !onde;
        salvarOPerfil.textContent = textoDeSalvar();
        usar.textContent = frases.usar;
        if (tom === "erro" || (modo === "oficial" && estadoDoPadrao.aplicando)) return texto;
        if (modo === "padrao" && inicial) return frases.inicio;
        if (modo === "padrao") return proprio ? frases.excecao(nome, exibido) : frases.vale;
        if (modo === "oficial" && estadoDoPadrao.seguimento?.segue) return frases.personalizar(nome);
        return modo === "oficial" ? frases.local(nome) : texto;
      }
      function selecionar(noServidor) {
        const { inicial, snapshot, apelido, local, padrao } = contexto;
        porId("perfil-erro").hidden = true;
        if (noServidor && !inicial) {
          prepararOEditorDoPerfil(snapshot, apelido);
        } else {
          prepararOEditorDoPerfil(null, local, perfilPadraoAtual() ?? padrao);
        }
        corpo.scrollTop = 0;
        desenharNotasDoApelido();
      }
      function abrir(dados) {
        if (dados.origem !== origem() || dados.inicial !== !porId("tela-boot").hidden) return false;
        const nome = !dados.inicial ? porId("canais-servidor-nome")?.textContent.trim() : "";
        const duplo = Boolean(!dados.inicial && dados.padrao && dados.snapshot?.me != null && perfisOficiais.disponivel);
        contexto = { ...dados, nome: nome || F.preferencias.servidor, duplo };
        destinos.hidden = !duplo;
        selecionar(Boolean(dados.snapshot && (!dados.padrao || (duplo && perfilProprioNaVista()))));
        return true;
      }
      function pedir(acao) {
        if (pendente || perguntandoSeDescarta() || ocupado()) return;
        pendente = acao;
        const repor = acao === "repor";
        const alvo = perfilPadraoAtual()?.nome_exibido?.trim() || contexto.local;
        pergunta.textContent = repor ? frases.pergunta(contexto.nome, alvo) : frases.descartar;
        cancelar.textContent = repor ? frases.fechar : textos[1];
        confirmar.textContent = repor ? frases.repor : textos[2];
        corpo.inert = true;
        destinos.inert = true;
        mostrarRodapeDeSaida(true);
      }
      function limparPergunta() {
        pendente = null;
        corpo.inert = false;
        destinos.inert = false;
        [pergunta.textContent, cancelar.textContent, confirmar.textContent] = textos;
        mostrarRodapeDeSaida(false);
      }
      function cancelarPergunta() {
        if (!pendente) return false;
        const foco = pendente === "repor" ? usar : editorDoPerfil.modo === "padrao" ? geral : aqui;
        limparPergunta();
        (foco.hidden ? salvarOPerfil : foco).focus();
        return true;
      }
      function confirmarPergunta() {
        if (!pendente) return false;
        const acao = pendente;
        limparPergunta();
        if (acao === "repor") {
          if (!podeGravar() || estadoDoPadrao.aplicando) return true;
          bloquearEnvio(true);
          conferirOPadrao({ forcar: true })
            .catch((falha) => console.warn("perfil padrão:", falha))
            .finally(() => {
              bloquearEnvio(false);
              if (contexto) salvarOPerfil.focus();
            });
        } else trocar(acao, true);
        return true;
      }
      function trocar(acao, confirmado = false) {
        if (!contexto?.duplo || ocupado() || perguntandoSeDescarta() || editorDoPerfil.modo === acao) return;
        if (contexto.origem !== origem() || tela.hidden || contexto.snapshot.me !== perfisOficiais.me) {
          recusarPerfil(frases.mudou);
          return;
        }
        if (!confirmado && perfilTemAlteracoes()) return pedir(acao);
        const local = acao === "oficial";
        selecionar(local);
        (local ? aqui : geral).focus({ preventScroll: true });
      }
      function bloquearEnvio(estado) {
        enviando = estado;
        salvarOPerfil.disabled = estado;
        destinos.inert = estado;
        formulario.setAttribute("aria-busy", String(estado));
      }
      geral.addEventListener("click", () => trocar("padrao"));
      aqui.addEventListener("click", () => trocar("oficial"));
      return {
        abrir, origem, podeGravar, textoDeSalvar, descrever, cancelarPergunta, confirmarPergunta, perfilProprioNaVista,
        naInicial: () => Boolean(contexto?.inicial),
        pedirPadrao() {
          if (!contexto || editorDoPerfil.modo !== "oficial") return false;
          if (podeGravar()) pedir("repor");
          return true;
        },
        interromperSaida: () => ocupado() || cancelarPergunta(),
        iniciarEnvio() {
          if (ocupado() || perguntandoSeDescarta()) return false;
          bloquearEnvio(true);
          return true;
        },
        fimDoEnvio() { bloquearEnvio(false); },
        fechar() {
          contexto = null;
          destinos.hidden = servidorDoPerfil.hidden = true;
          limparPergunta();
          bloquearEnvio(false);
        },
      };
    }
    CASCA.perfilDesktop = montarDestinosDoPerfil();
    if (perfilPadraoAtual()) redesenharAEntradaDoPadrao();
    const xis = icone("M6 6l12 12M18 6 6 18");
    const porOSairNoCanto = (noCanto) => {
      if (!sairDoPerfil || !rodapeDoPerfil) return;
      if (noCanto && sairDoPerfil.parentElement !== cabecaDoPerfil) {
        cabecaDoPerfil?.append(sairDoPerfil);
        sairDoPerfil.replaceChildren(xis, document.createTextNode(F.fechar));
        sairDoPerfil.classList.add("ramal-perfil-fechar");
      } else if (!noCanto && sairDoPerfil.parentElement !== rodapeDoPerfil) {
        rodapeDoPerfil.prepend(sairDoPerfil);
        sairDoPerfil.replaceChildren(document.createTextNode(F.cancelar));
        sairDoPerfil.classList.remove("ramal-perfil-fechar");
      }
      const palavra = noCanto ? CASCA.perfilDesktop.textoDeSalvar() : F.salvar;
      if (salvarOPerfil && salvarOPerfil.textContent !== palavra) salvarOPerfil.textContent = palavra;
    };
    const quemEdita = () => {
      if (tela.hidden || typeof desenhado === "undefined" || !desenhado) return null;
      const me = desenhado.me;
      return me === null || me === undefined ? null : me;
    };
    const desenharAPrevia = () => {
      if (previaDoPerfil.hidden || typeof montarCartaoDoPerfil !== "function") return;
      const campo = porId("perfil-apelido");
      const apelido = campo?.value.trim() || "?";
      const imagem = porId("perfil-previa")?.querySelector("img")?.getAttribute("src") ?? null;
      const me = quemEdita();
      let cartao;
      try {
        cartao = me === null
          ? montarCartaoDoPerfil(null, { perfil: null, apelido, imagens: { foto: imagem, capa: null }, selo: null })
          // Sem perfis no servidor a tag não aparece em lugar nenhum (`tags.cjs`):
          // a prévia mostra o apelido como a lista e a conversa o mostram.
          : montarCartaoDoPerfil(me, { perfil: null, apelido, tag: "", selo: seloDe(me) });
      } catch (falha) {
        console.warn("a prévia do perfil:", falha);
        return;
      }
      // A imagem que vale é a desta máquina, que o ESCOLHER já aplicou: a do
      // retrato do servidor chega depois.
      const foto = cartao.querySelector(".perfil-cartao-foto");
      if (me !== null && imagem && foto) {
        const figura = document.createElement("img");
        figura.src = imagem;
        figura.alt = "";
        foto.replaceChildren(figura);
        foto.dataset.ramalImagemLocal = "sim";
      }
      previaDoPerfil.replaceChildren(cartao);
    };
    const vestirAFolhaDoPerfil = () => {
      if (caixaDoPerfil.hidden) return;
      if (tituloDoPerfil.textContent === "Seu perfil") tituloDoPerfil.textContent = F.editarMeuPerfil;
      const editar = tituloDoPerfil.textContent === F.editarMeuPerfil;
      if (!editar) servidorDoPerfil.hidden = true;
      const folha = editar ? "editar" : "";
      if ((caixaDoPerfil.dataset.ramalFolha ?? "") !== folha) {
        if (folha) caixaDoPerfil.dataset.ramalFolha = folha;
        else delete caixaDoPerfil.dataset.ramalFolha;
      }
      porOSairNoCanto(editar);
      const semPerfis = editar && caixaDoPerfil.dataset.oficial !== "sim";
      if (previaDoPerfil.hidden !== !semPerfis) previaDoPerfil.hidden = !semPerfis;
      desenharAPrevia();
    };
    new MutationObserver(vestirAFolhaDoPerfil).observe(caixaDoPerfil, { attributes: true, attributeFilter: ["hidden", "data-oficial", "data-modo"] });
    new MutationObserver(vestirAFolhaDoPerfil).observe(tituloDoPerfil, { childList: true, characterData: true, subtree: true });
    porId("perfil-apelido")?.addEventListener("input", desenharAPrevia);
    const imagemDestaMaquina = porId("perfil-previa");
    if (imagemDestaMaquina) new MutationObserver(desenharAPrevia).observe(imagemDestaMaquina, { childList: true, subtree: true, attributes: true, attributeFilter: ["src"] });
  }

  const FONE = "M3 14v-2a9 9 0 0 1 18 0v2M3 13h4v8H5a2 2 0 0 1-2-2zm18 0h-4v8h2a2 2 0 0 0 2-2z";
  const nomeDe = (pessoa) =>
    typeof apelidoApresentado === "function" ? apelidoApresentado(pessoa.id, pessoa.nickname) : pessoa.nickname;

  // ---- o painel da sala, ao lado das salas ----
  const painelDaSala = novo("section", "ramal-sala");
  painelDaSala.setAttribute("aria-label", F.painelDaSala);
  const cartaoFora = novo("div", "ramal-sala-cartao ramal-sala-fora");
  cartaoFora.append(icone("M3 9h4l5-5v16l-5-5H3zm13-1q4 4 0 8"), novo("h2", "ramal-sala-titulo", F.foraDaVoz), novo("p", "ramal-sala-texto", F.comoEntrar));
  const cartaoRecolhida = novo("div", "ramal-sala-cartao ramal-sala-recolhida");
  const nomeDaSalaAoLado = novo("h2", "ramal-sala-titulo");
  const quemNaSalaAoLado = novo("p", "ramal-sala-texto");
  cartaoRecolhida.append(icone(FONE), novo("small", "ramal-sala-sobre", F.chamadaRecolhida), nomeDaSalaAoLado, quemNaSalaAoLado);
  painelDaSala.append(cartaoFora, cartaoRecolhida);
  voz.after(painelDaSala);
  const desenharOPainelAoLado = (snapshot) => {
    const origem = typeof origemDoPainel === "undefined" ? null : origemDoPainel;
    const tipo = origem?.tipo ?? "";
    const aberta = !porId("vista-chamada")?.hidden;
    const estado = tipo === "fora" ? "fora" : tipo === "aqui" && aberta ? "aberta" : tipo === "aqui" || tipo === "outra" ? "recolhida" : "";
    if (painelDaSala.dataset.estado !== estado) painelDaSala.dataset.estado = estado;
    if (tela.dataset.ramalSala !== estado) tela.dataset.ramalSala = estado;
    if (estado !== "recolhida") return;
    if (nomeDaSalaAoLado.textContent !== origem.sala) nomeDaSalaAoLado.textContent = origem.sala;
    const sala = tipo === "aqui" ? snapshot?.voice_rooms?.find((c) => c.occupied_by_us) : null;
    const quem = [origem.servidor, sala ? sala.people.map(nomeDe).join(", ") : ""].filter(Boolean).join(" · ");
    if (quemNaSalaAoLado.textContent !== quem) quemNaSalaAoLado.textContent = quem;
  };
  CASCA.depoisDeDesenhar.push(desenharOPainelAoLado);
  if (chamada) new MutationObserver(() => desenharOPainelAoLado(desenhado)).observe(chamada, { attributes: true, attributeFilter: ["data-origem"] });
  const vistaDaChamada = porId("vista-chamada");
  if (vistaDaChamada) new MutationObserver(() => desenharOPainelAoLado(desenhado)).observe(vistaDaChamada, { attributes: true, attributeFilter: ["hidden"] });

  // ---- a chamada aberta, no painel da sala ----
  //
  // No protótipo, abrir a chamada não tira a conversa da tela: a grade (e a
  // tela de quem transmite) ocupa o painel ao lado das salas, e a conversa
  // continua embaixo. A vista da chamada é a mesma (`#vista-chamada`, de
  // `tela-chamada.js`); aqui ela só muda de lugar: com espaço (a mesma medida
  // da seção 21 de `ramal.css`) ela mora no painel, e a conversa fica à vista;
  // sem espaço, ou na ligação pessoal, ela volta ao lugar de sempre, no lugar
  // da conversa, como antes. «Recolher» é o «Voltar à conversa» de sempre
  // (`fecharChamada`).
  const espaco = matchMedia("(min-width: 1000px) and (min-height: 620px)");
  // Cada medida pertence à janela, não à sala que está em foco. Guardamos a
  // escolha em pixels. Se a janela encolher, só o valor exibido é limitado.
  function instalarDivisorias() {
    const chave = "seele.ramal.divisorias.v1";
    const nomes = F.divisorias;
    const painelExtra = porId("palco-de-paineis");
    const partes = new Map();
    const salvas = {};
    let arraste = null;
    try {
      const dados = JSON.parse(localStorage.getItem(chave));
      for (const nome of ["lateral", "canais", "voz", "chamada"]) {
        if (Number.isSafeInteger(dados?.[nome]) && dados[nome] > 0) salvas[nome] = dados[nome];
      }
    } catch {
      // O armazenamento pode estar indisponível. O ajuste ainda vale nesta janela.
    }

    function guardar() {
      try {
        if (Object.keys(salvas).length) localStorage.setItem(chave, JSON.stringify(salvas));
        else localStorage.removeItem(chave);
      } catch {
        // Mantém as medidas em memória.
      }
    }

    function medir(nome, padrao, minimo, maximo) {
      const parte = partes.get(nome);
      const pedido = arraste?.parte === parte ? arraste.valor : salvas[nome];
      const limite = Math.max(minimo, maximo);
      const valor = Math.min(limite, Math.max(minimo, Math.round(pedido ?? padrao)));
      // Sem ajuste da lateral, a faixa da janela e a coluna devem seguir
      // juntas a regra de 900 px do CSS, já no primeiro quadro do resize.
      const usaCss = nome === "lateral" && pedido == null;
      if (valor !== parte.valor || minimo !== parte.min || limite !== parte.max || usaCss !== parte.usaCss) {
        Object.assign(parte, { valor, min: minimo, max: limite, usaCss });
        if (usaCss) parte.estilo.removeProperty(parte.propriedade);
        else parte.estilo.setProperty(parte.propriedade, valor + "px");
        parte.no.setAttribute("aria-valuemin", minimo);
        parte.no.setAttribute("aria-valuemax", limite);
        parte.no.setAttribute("aria-valuenow", valor);
        parte.no.setAttribute("aria-valuetext", nomes.pixels(valor));
      }
      return valor;
    }

    function ajustar() {
      const largura = paineis.clientWidth;
      const altura = paineis.clientHeight;
      if (!largura || !altura) return;
      const dupla = espaco.matches;
      // O painel opcional ocupa a própria coluna só acima de 900 px.
      const extra = largura > 900 && painelExtra && !painelExtra.hidden ? painelExtra.offsetWidth : 0;
      const leitura = Math.min(396, Math.max(270, largura - extra - 284));
      // Os canais têm 216 px: o cartão da chamada, embaixo deles, leva os cinco
      // controles de 40 px numa fileira. Abaixo de 600 px (só com zoom; a
      // janela tem 720 no mínimo) a coluna volta a 176, para a conversa manter
      // os 200 px dela, e os controles do cartão passam a duas fileiras.
      // Desde a 2.0.9 o cartão cresce em janela grande (`ramal.css`, «Controles
      // da chamada maiores»), e a coluna cresce junto com ele.
      const cabe = (w, h) => window.matchMedia(`(min-width: ${w}px) and (min-height: ${h}px)`).matches;
      const canais = largura < 600 ? 176 : cabe(1920, 1000) ? 288 : cabe(1280, 760) ? 240 : 216;
      const lateral = medir("lateral", largura <= 900 ? 94 : 108, 94,
        Math.min(216, largura - (dupla ? 860 : 560), largura - extra - leitura - canais));
      medir("canais", canais, canais, Math.max(canais, Math.min(460, largura - extra - lateral - leitura)));
      // A faixa da janela já está descontada em paineis.clientHeight.
      // O cabeçalho compacto do CSS usa a altura da janela inteira.
      const compacta = window.innerHeight <= 680;
      medir("voz", dupla ? 224 : compacta ? 100 : 156, dupla ? 156 : compacta ? 74 : 90, altura - 288);
      if (dupla) medir("chamada", largura * 0.4, 400, largura - lateral - 460);
      alinharMenu();
    }

    function definir(parte, valor) {
      if (valor == null) delete salvas[parte.nome];
      else salvas[parte.nome] = Math.min(parte.max, Math.max(parte.min, valor));
      ajustar();
      guardar();
    }

    function soltar(confirmar) {
      if (!arraste) return;
      const { parte, ponteiro, valor, inicial } = arraste;
      arraste = null;
      delete paineis.dataset.arrastando;
      delete parte.no.dataset.ativa;
      if (parte.no.hasPointerCapture(ponteiro)) parte.no.releasePointerCapture(ponteiro);
      if (confirmar && valor !== inicial) definir(parte, valor);
      else ajustar();
    }

    function divisoria(nome, alvo, propriedade) {
      const no = novo("div", "ramal-divisoria");
      const horizontal = nome === "voz";
      const eixo = horizontal ? "clientY" : "clientX";
      // A coluna da chamada fica à direita da própria divisória.
      const sentido = nome === "chamada" ? -1 : 1;
      const estilo = nome === "lateral" ? document.body.style : tela.style;
      const parte = { nome, no, estilo, propriedade };
      partes.set(nome, parte);
      if (!alvo.id) alvo.id = "ramal-area-" + nome;
      no.dataset.divisoria = nome;
      no.tabIndex = 0;
      no.setAttribute("role", "separator");
      no.setAttribute("aria-label", nomes[nome]);
      no.setAttribute("aria-controls", alvo.id);
      no.setAttribute("aria-orientation", horizontal ? "horizontal" : "vertical");
      no.title = nomes.dica(nomes[nome]);
      no.addEventListener("pointerdown", (evento) => {
        if (arraste || !evento.isPrimary || evento.button !== 0) return;
        evento.preventDefault();
        no.focus({ preventScroll: true });
        no.setPointerCapture(evento.pointerId);
        arraste = { parte, ponteiro: evento.pointerId, inicio: evento[eixo], inicial: parte.valor, valor: parte.valor };
        paineis.dataset.arrastando = horizontal ? "linha" : "coluna";
        no.dataset.ativa = "sim";
      });
      no.addEventListener("pointermove", (evento) => {
        if (!arraste || arraste.ponteiro !== evento.pointerId || arraste.parte !== parte) return;
        arraste.valor = arraste.inicial + Math.round(evento[eixo] - arraste.inicio) * sentido;
        ajustar();
      });
      for (const tipo of ["pointerup", "pointercancel", "lostpointercapture"]) {
        no.addEventListener(tipo, (evento) => {
          if (arraste?.ponteiro === evento.pointerId && arraste.parte === parte) soltar(tipo === "pointerup");
        });
      }
      no.addEventListener("dblclick", () => definir(parte, null));
      no.addEventListener("keydown", (evento) => {
        if (arraste || evento.altKey || evento.metaKey || evento.ctrlKey) return;
        const passo = (evento.shiftKey ? 1 : 8) * sentido;
        const tecla = evento.key;
        let valor;
        if (tecla === (horizontal ? "ArrowDown" : "ArrowRight")) valor = parte.valor + passo;
        else if (tecla === (horizontal ? "ArrowUp" : "ArrowLeft")) valor = parte.valor - passo;
        else if (tecla === "Home") valor = parte.min;
        else if (tecla === "End") valor = parte.max;
        else if (tecla === "Enter") valor = null;
        else return;
        evento.preventDefault();
        evento.stopPropagation();
        definir(parte, valor);
      });
      paineis.append(no);
    }

    divisoria("lateral", coluna, "--ramal-coluna-trilha");
    divisoria("voz", voz, "--ramal-altura-voz");
    divisoria("chamada", painelDaSala, "--ramal-largura-sala");
    divisoria("canais", paineis.querySelector(".painel-canais"), "--ramal-coluna-canais");
    window.addEventListener("keydown", (evento) => {
      if (arraste && evento.key === "Escape") {
        evento.preventDefault();
        evento.stopImmediatePropagation();
        soltar(false);
      }
    }, true);
    window.addEventListener("blur", () => soltar(false));
    const medidas = new ResizeObserver(ajustar);
    medidas.observe(paineis);
    if (painelExtra) medidas.observe(painelExtra);
    espaco.addEventListener("change", ajustar);
    ajustar();
  }
  instalarDivisorias();

  const lugarDaVista = vistaDaChamada ? { pai: vistaDaChamada.parentElement, depois: vistaDaChamada.nextSibling } : null;
  const cabecaDaChamada = novo("div", "ramal-sala-cabeca");
  const recolher = novo("button", "ramal-sala-recolher", F.recolher);
  recolher.type = "button";
  recolher.addEventListener("click", () => {
    if (typeof fecharChamada === "function") fecharChamada();
  });
  const conectada = novo("small", "ramal-sala-conectada", F.conectadaAVoz);
  const nomeDaChamada = novo("h2", "ramal-sala-titulo");
  const tituloDaChamada = novo("div", "ramal-sala-cabeca-textos");
  tituloDaChamada.append(conectada, nomeDaChamada);

  // «Ampliar» e «Tela cheia», depois de «Recolher», como no protótipo.
  //
  // «Ampliar» é só lugar: a chamada aberta fica com a altura da conversa (os
  // canais e a conversa saem da frente, as salas ficam à esquerda), e
  // «Restaurar tamanho» devolve. Nada de sala nem de voz muda; a marca é
  // `data-ramal-ampliada` (`ramal.css`, seção 25), e sai sozinha quando a
  // chamada deixa o painel (recolhida, fora da sala, janela estreita).
  //
  // «Tela cheia» é a única do painel (marco 4: o TELA CHEIA do palco e o da
  // própria câmera ficam escondidos aqui, `ramal.css`, seção 28): aparece com
  // uma imagem no palco e aperta o botão do núcleo que leva a ela.
  const ampliar = novo("button", "ramal-sala-ampliar", F.ampliar);
  ampliar.type = "button";
  ampliar.setAttribute("aria-pressed", "false");
  const porAmpliada = (sim) => {
    if (sim) tela.dataset.ramalAmpliada = "sim";
    else delete tela.dataset.ramalAmpliada;
    const palavra = sim ? F.restaurarTamanho : F.ampliar;
    if (ampliar.textContent !== palavra) ampliar.textContent = palavra;
    ampliar.setAttribute("aria-pressed", sim ? "true" : "false");
  };
  ampliar.addEventListener("click", () => {
    const sim = tela.dataset.ramalAmpliada !== "sim";
    // Pessoas aberta mora na fileira da conversa, que sai da frente: fecha
    // junto, como a conversa (e volta pela porta da trilha).
    porAmpliada(sim);
  });
  const palcoCheio = porId("palco-cheia");
  const telaCheia = novo("button", "ramal-sala-tela-cheia");
  telaCheia.type = "button";
  telaCheia.append(icone("M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5"), document.createTextNode(F.telaCheia));
  // No painel ele é o único (marco 4, item 3; `ramal.css`, seção 28): aperta
  // o TELA CHEIA de quem está no palco, a imagem assistida ou a própria
  // câmera (`#quadro-minha-camera-cheia`, `camera.js`).
  const cheiaDaCamera = porId("quadro-minha-camera-cheia");
  const alvoDaTelaCheia = () => {
    const grade = porId("chamada-grade");
    const quadro = porId("palco-quadro");
    const camera = porId("quadro-minha-camera");
    const comCamera = Boolean(camera && !camera.hidden && camera.closest(".chamada-cartao"));
    const comImagem = Boolean(palcoCheio && !palcoCheio.hidden && quadro && !quadro.hidden);
    if (comCamera && (grade?.dataset.foco === "camera" || !comImagem)) return cheiaDaCamera;
    return comImagem ? palcoCheio : null;
  };
  telaCheia.addEventListener("click", () => alvoDaTelaCheia()?.click());
  // Ao fechar a tela cheia, o botão de saída desaparece. Devolver o foco ao
  // controle da grade evita que o WebKit perca o próximo Tab na troca de tamanho.
  new MutationObserver(() => {
    if (document.body.dataset.cinema || document.activeElement !== document.body || tela.hidden) return;
    const voltar = telaCheia.getClientRects().length ? telaCheia : alvoDaTelaCheia();
    voltar?.focus({ preventScroll: true });
  }).observe(document.body, { attributes: true, attributeFilter: ["data-cinema"] });
  const porATelaCheia = () => {
    const some = !alvoDaTelaCheia();
    if (telaCheia.hidden !== some) telaCheia.hidden = some;
  };
  porATelaCheia();
  const olharATelaCheia = new MutationObserver(porATelaCheia);
  for (const [id, atributos] of [["palco-cheia", ["hidden"]], ["palco-quadro", ["hidden"]], ["quadro-minha-camera", ["hidden"]], ["chamada-grade", ["data-foco"]]]) {
    const no = porId(id);
    if (no) olharATelaCheia.observe(no, { attributes: true, attributeFilter: atributos });
  }
  CASCA.depoisDeDesenhar.push(porATelaCheia);
  cabecaDaChamada.append(tituloDaChamada, recolher, ampliar, telaCheia);
  painelDaSala.append(cabecaDaChamada);
  // A lista de pessoas precisa da fileira que a ampliação ocupa.
  // O Escape, com a chamada ampliada, devolve o tamanho antes de fechar a
  // chamada (no protótipo, o mesmo). O destaque do palco e a tela cheia têm o
  // Escape deles primeiro; uma caixa aberta também.
  window.addEventListener("keydown", (evento) => {
    if (evento.key !== "Escape" || tela.dataset.ramalAmpliada !== "sim") return;
    if (document.body.dataset.cinema || porId("chamada-grade")?.dataset.foco) return;
    if (document.querySelector('[role="dialog"]:not([hidden])')) return;
    evento.preventDefault();
    evento.stopImmediatePropagation();
    porAmpliada(false);
  }, true);
  const porAVista = () => {
    if (!vistaDaChamada || !lugarDaVista) return;
    const aoLado = espaco.matches && tela.dataset.vista !== "ligacao";
    if (tela.dataset.ramalAmpliada === "sim" && (!aoLado || painelDaSala.dataset.estado !== "aberta")) porAmpliada(false);
    const marca = aoLado ? "sim" : "nao";
    if (tela.dataset.ramalChamadaAoLado !== marca) tela.dataset.ramalChamadaAoLado = marca;
    const alvo = aoLado ? painelDaSala : lugarDaVista.pai;
    if (vistaDaChamada.parentElement !== alvo) {
      const focado = document.activeElement;
      if (aoLado) painelDaSala.append(vistaDaChamada);
      else lugarDaVista.pai.insertBefore(vistaDaChamada, lugarDaVista.depois?.parentElement === lugarDaVista.pai ? lugarDaVista.depois : null);
      if (focado && focado !== document.activeElement && focado.isConnected) focado.focus({ preventScroll: true });
    }
    // Com a chamada ao lado, a conversa continua à vista; sem espaço, a grade
    // fica no lugar dela, como sempre foi.
    const aberta = !vistaDaChamada.hidden;
    const conversa = porId("vista-conversa");
    if (conversa && aberta && tela.dataset.vista !== "ligacao") {
      if (conversa.hidden === aoLado) conversa.hidden = !aoLado;
    }
    const sala = typeof origemDoPainel === "undefined" ? null : origemDoPainel?.sala ?? "";
    if (sala !== null && nomeDaChamada.textContent !== sala) nomeDaChamada.textContent = sala;
    pedirAMedida();
  };
  // O palco do painel (marco 4, item 2; `ramal.css`, seção 27) fica com a
  // altura que a fila de nomes deixa: a fila corre embaixo, quebra em quantas
  // linhas os nomes pedirem, e o palco nunca desce de 120 px (com muita gente,
  // a grade rola). Só lê medidas e escreve uma variável; quem vai ao palco é o
  // núcleo que decide.
  const gradeDaChamada = porId("chamada-grade");
  // **Uma parada por pílula** (marco 5, item 1): no painel, a pílula de quem
  // transmite e não está no palco é coberta pelo selo do núcleo
  // (`pintarSeloDaTransmissao`), e o clique em qualquer ponto dela leva a
  // transmissão ao palco. O teclado faz o mesmo: o Tab para no selo (o nome
  // dele diz «Ver a câmera de caio»), e o Enter é o clique. O botão da ficha,
  // por baixo, sai do Tab só enquanto o selo o cobre; a ficha continua na
  // coluna Pessoas. Fora do painel nada muda.
  const umaParadaPorPilula = (noPainel) => {
    for (const cartao of gradeDaChamada.querySelectorAll(":scope > .chamada-cartao")) {
      const abrir = cartao.querySelector(":scope > .chamada-cartao-abrir");
      if (!abrir) continue;
      const coberto = noPainel && Boolean(cartao.querySelector(":scope > .chamada-cartao-selo"));
      if (coberto && abrir.getAttribute("tabindex") !== "-1") abrir.setAttribute("tabindex", "-1");
      else if (!coberto && abrir.dataset.ramalSemTab !== undefined) abrir.removeAttribute("tabindex");
      if (coberto) abrir.dataset.ramalSemTab = "";
      else delete abrir.dataset.ramalSemTab;
    }
  };
  let medindoOPalco = false;
  const medirOPalco = () => {
    medindoOPalco = false;
    if (!gradeDaChamada) return;
    umaParadaPorPilula(Boolean(vistaDaChamada && vistaDaChamada.parentElement === painelDaSala && !vistaDaChamada.hidden));
    if (!vistaDaChamada || vistaDaChamada.parentElement !== painelDaSala || vistaDaChamada.hidden) {
      if (gradeDaChamada.style.getPropertyValue("--ramal-altura-do-palco")) gradeDaChamada.style.removeProperty("--ramal-altura-do-palco");
      return;
    }
    // A pílula em duas linhas, com o estado embaixo do nome (o `small` do
    // protótipo), quando numa linha alguma passa da metade do palco. Mede-se
    // sempre numa linha; o atributo fica fora do filtro do observador abaixo.
    const vistos = [...gradeDaChamada.children].filter((no) => no.checkVisibility?.());
    const palco = vistos.find((no) => getComputedStyle(no).getPropertyValue("--ramal-no-palco").trim() === "1");
    if (gradeDaChamada.dataset.pilulas) delete gradeDaChamada.dataset.pilulas;
    if (palco) {
      const metade = palco.getBoundingClientRect().width / 2;
      const larga = vistos.some((no) => no !== palco && no.classList.contains("chamada-cartao")
        && no.getBoundingClientRect().width >= metade);
      if (larga) gradeDaChamada.dataset.pilulas = "duas-linhas";
    }
    let topo = Infinity;
    let fundo = -Infinity;
    for (const no of gradeDaChamada.children) {
      if (!no.checkVisibility?.() || getComputedStyle(no).getPropertyValue("--ramal-no-palco").trim() === "1") continue;
      const caixa = no.getBoundingClientRect();
      topo = Math.min(topo, caixa.top);
      fundo = Math.max(fundo, caixa.bottom);
    }
    const estilo = getComputedStyle(gradeDaChamada);
    const fila = fundo > topo ? fundo - topo + (parseFloat(estilo.rowGap) || 0) : 0;
    const livre = gradeDaChamada.clientHeight - (parseFloat(estilo.paddingTop) || 0) - (parseFloat(estilo.paddingBottom) || 0);
    const altura = `${Math.max(120, Math.floor(livre - fila))}px`;
    if (gradeDaChamada.style.getPropertyValue("--ramal-altura-do-palco") !== altura) gradeDaChamada.style.setProperty("--ramal-altura-do-palco", altura);
  };
  const pedirAMedida = () => {
    if (medindoOPalco) return;
    medindoOPalco = true;
    requestAnimationFrame(medirOPalco);
  };
  if (gradeDaChamada) {
    new ResizeObserver(pedirAMedida).observe(gradeDaChamada);
    new MutationObserver(pedirAMedida).observe(gradeDaChamada, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["hidden", "data-foco", "data-destacado", "data-video"] });
  }
  porAVista();
  pedirAMedida();
  espaco.addEventListener("change", porAVista);
  new MutationObserver(porAVista).observe(tela, { attributes: true, attributeFilter: ["data-vista"] });
  if (vistaDaChamada) new MutationObserver(porAVista).observe(vistaDaChamada, { attributes: true, attributeFilter: ["hidden"] });
  const conversaDaSessao = porId("vista-conversa");
  if (conversaDaSessao) new MutationObserver(porAVista).observe(conversaDaSessao, { attributes: true, attributeFilter: ["hidden"] });
  CASCA.depoisDeDesenhar.push(porAVista);

  // ---- conversa: controles do Ramal v5 ----
  // Mantém os botões, seus nomes acessíveis, atalhos e ouvintes. A mesma
  // faixa que já informa a edição escolhe o rótulo visível Enviar/Salvar.
  const buscar = porId("botao-buscar");
  buscar?.replaceChildren(
    icone("M16 16l5 5M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0"),
    rotulo(F.buscar),
  );
  const nomeDoCanal = porId("linha-nome");
  if (buscar && nomeDoCanal) {
    porId("campo-busca")?.setAttribute("aria-labelledby", [buscar.id, nomeDoCanal.id].join(" "));
  }
  porId("busca-anterior")?.replaceChildren(icone("M12 20V4m-7 7 7-7 7 7"));
  porId("busca-proxima")?.replaceChildren(icone("M12 4v16m-7-7 7 7 7-7"));
  const fecharBusca = porId("busca-fechar");
  if (fecharBusca) {
    fecharBusca.setAttribute("aria-label", fecharBusca.title);
    fecharBusca.replaceChildren(icone("M6 6l12 12M18 6 6 18"));
  }
  porId("botao-anexar")?.replaceChildren(icone("M6 2h8l4 4v16H6zM14 2v5h4m-9 5h6m-6 4h6"));
  const enviar = porId("botao-enviar");
  if (enviar) {
    const seta = icone("m4 11 16-7-6 17-3-7zm7 3 9-10");
    seta.classList.add("compor-enviar-seta");
    enviar.replaceChildren(seta, rotulo(enviar.textContent.trim()), novo("span", "ramal-salvar", F.salvar));
  }

  acompanharLeituraDaConversa();

  // ---- o tema do servidor (MOD) sobre a moldura ----
  //
  // O tema de um MOD escreve as cores dele no estilo de `#tela-sessao`, nos
  // tokens que a API conhece (`TEMA_DA_API`, `base.js`). A moldura lê os
  // `--seele-ramal-*`, então cada cor que o tema escreveu é repetida, aqui, nos
  // tokens do ramal que fazem o mesmo papel — o mesmo mapa do protótipo
  // aprovado (`[data-estilo]` no `tokens.css` dele). Sem tema, nada é escrito e
  // a moldura fica com a paleta pessoal; o tema sai, as cópias saem junto. Só
  // cor: quem decide se o tema vale continua sendo `escreverOTemaDaSessao`.
  const PAPEIS_DO_TEMA = Object.freeze({
    // A coluna de canais fica sobre o fundo do tema, e não sobre o painel como
    // no protótipo: a 2.0 garante que o tema chega atrás dos canais
    // (`bancada/tema-do-servidor.cjs`).
    fundo: ["fundo", "mapa", "selecao", "canal-fundo"],
    painel: ["painel", "trilho", "pressionado", "campo"],
    texto: ["texto", "trilho-texto"],
    apagado: ["secundario", "forte", "trilho-secundario"],
    acento: ["placa-texto", "selecao-texto", "marca-canal"],
    borda: ["borda", "filete", "trilho-hover", "linha-ramo"],
  });
  /** A luminância relativa (WCAG) de um `#rrggbb`, que é o que a API aceita. */
  const luminancia = (hex) => {
    const canal = (i) => {
      const v = parseInt(hex.slice(i, i + 2), 16) / 255;
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * canal(1) + 0.7152 * canal(3) + 0.0722 * canal(5);
  };
  let espelhando = false;
  const espelharOTema = () => {
    if (espelhando) return;
    espelhando = true;
    try {
      for (const [chave, papeis] of Object.entries(PAPEIS_DO_TEMA)) {
        const valor = tela.style.getPropertyValue(TEMA_DA_API[chave]).trim();
        for (const papel of papeis) {
          const token = `--seele-ramal-${papel}`;
          if (valor && tela.style.getPropertyValue(token) !== valor) tela.style.setProperty(token, valor);
          else if (!valor && tela.style.getPropertyValue(token)) tela.style.removeProperty(token);
        }
      }
      // A claridade do pacote: o fundo dele, ou escuro quando ele não declara
      // fundo (a API mede o tema contra o produto escuro). Sem tema, nada.
      const comTema = Object.values(TEMA_DA_API).some((token) => tela.style.getPropertyValue(token).trim());
      const fundo = tela.style.getPropertyValue(TEMA_DA_API.fundo).trim();
      const avisos = !comTema ? null : fundo && luminancia(fundo) > 0.4 ? "claro" : "escuro";
      if (avisos && tela.dataset.avisos !== avisos) tela.dataset.avisos = avisos;
      else if (!avisos && tela.dataset.avisos) delete tela.dataset.avisos;
    } finally {
      espelhando = false;
    }
  };
  espelharOTema();
  new MutationObserver(espelharOTema).observe(tela, { attributes: true, attributeFilter: ["style"] });

  // ---- a sala como ramal ----
  //
  // `vestirASalaComoItem` (`tela-sessao.js`) continua montando a linha: o botão
  // inteiro entra na sala, ou volta à chamada. Aqui ele só ganha, dentro dele,
  // o que o ramal mostra: «Você está aqui», quantas pessoas e o verbo, que é o
  // começo do nome acessível que a linha já tem.
  const vestirAntes = CASCA.vestirASala;
  CASCA.vestirASala = (item, sala, snapshot) => {
    vestirAntes(item, sala, snapshot);
    const ir = item.querySelector("button[data-voice_room]");
    if (!ir) return;
    // O contador da sala continua o mesmo nó (`.voice_room-conta`), agora com
    // a palavra: «2 pessoas», e não só «2».
    const conta = ir.querySelector(".voice_room-conta") ?? novo("span", "voice_room-conta");
    conta.classList.add("voice_room-lugares");
    conta.textContent = F.lugares(sala.people.length);
    if (sala.occupied_by_us) {
      const aqui = novo("span", "voice_room-aqui-ramal");
      aqui.append(novo("span", "ramal-aqui-rotulo", F.aqui));
      const foto = novo("span", "voice_room-pessoa-foto");
      foto.setAttribute("aria-hidden", "true");
      vestirAvatar(foto, snapshot.me, iniciaisDoApelido(snapshot.nickname || "?"));
      aqui.prepend(foto);
      ir.append(" ", aqui);
    }
    // O nome acessível acompanha o texto visível, na mesma ordem. Assim
    // «Conectar» e «Ver sala» também funcionam como comandos de voz.
    const verbo = novo("span", "voice_room-verbo", sala.occupied_by_us ? F.verSala : F.conectar);
    if (sala.occupied_by_us) verbo.prepend(icone(FONE));
    ir.append(" ", conta, " ", verbo);
    const partes = [sala.name, sala.occupied_by_us && F.aqui, conta.textContent, verbo.textContent];
    ir.setAttribute("aria-label", partes.filter(Boolean).join(", ") + ". " + F.limiteDaSala(sala.limit));
    // A seta à esquerda abre e fecha quem está na sala, que o retrato já traz
    // (`.voice_room-dentro`): fechada, como no protótipo. É só mostrar o que já
    // está na tela; espiar a sala sem entrar (ouvir, ver a tela) não existe.
    const cabecaDaLinha = item.querySelector(".canal-cabeca");
    const dentro = item.querySelector(".voice_room-dentro");
    if (cabecaDaLinha && dentro) {
      const chave = String(sala.id);
      dentro.id ||= `ramal-quem-esta-${chave}`;
      let seta = cabecaDaLinha.querySelector(":scope > .ramal-sala-seta");
      if (!seta) {
        seta = novo("button", "ramal-sala-seta");
        seta.type = "button";
        seta.append(icone("m9 6 6 6-6 6"));
        seta.addEventListener("click", () => {
          const aberta = !salasAbertas.has(seta.dataset.sala);
          if (aberta) salasAbertas.add(seta.dataset.sala);
          else salasAbertas.delete(seta.dataset.sala);
          marcarAberta(seta.closest("li"), seta, aberta);
        });
        cabecaDaLinha.prepend(seta);
      }
      seta.dataset.sala = chave;
      seta.setAttribute("aria-controls", dentro.id);
      seta.setAttribute("aria-label", F.quemEsta(sala.name));
      marcarAberta(item, seta, salasAbertas.has(chave));
    }
  };
  const salasAbertas = new Set();
  const marcarAberta = (item, seta, aberta) => {
    if (!item) return;
    const marca = aberta ? "sim" : "nao";
    if (item.dataset.ramalAberta !== marca) item.dataset.ramalAberta = marca;
    if (seta.getAttribute("aria-expanded") !== String(aberta)) seta.setAttribute("aria-expanded", String(aberta));
  };

  // «Salas de voz 3 salas»: o contador ao lado do título.
  const tituloDasSalas = cabecaDasSalas?.querySelector(".painel-titulo");
  const contaDasSalas = novo("small", "ramal-salas-conta");
  tituloDasSalas?.append(contaDasSalas);
  CASCA.depoisDeDesenhar.push((snapshot) => {
    const quantas = Array.isArray(snapshot?.voice_rooms) ? snapshot.voice_rooms.length : 0;
    const texto = F.salas(quantas);
    if (contaDasSalas.textContent !== texto) contaDasSalas.textContent = texto;
  });

  // A data no alto do canal, como no protótipo («10 de dezembro»): o dia de hoje.
  const dataDoCanal = novo("time", "ramal-data");
  buscar?.before(dataDoCanal);
  const formatoDoDia = new Intl.DateTimeFormat("pt-BR", { day: "numeric", month: "long" });
  CASCA.depoisDeDesenhar.push(() => {
    const hoje = new Date();
    const dia = formatoDoDia.format(hoje);
    if (dataDoCanal.textContent !== dia) {
      dataDoCanal.textContent = dia;
      dataDoCanal.dateTime = hoje.toISOString().slice(0, 10);
    }
  });
})();
