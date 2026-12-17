// SEELE — a moldura do Ramal na tela do servidor (2.0.7, desktop).
//
// A coluna do Ramal v5 reúne os servidores e os atalhos pessoais.
// Salas de voz e canais de texto ficam juntos na área do servidor.
//
// Como `composicao-0174.js`, este arquivo **reorganiza os controles que já
// existem**, preservando ids, ouvintes e estado: ele muda onde cada peça mora
// e não o que ela faz. Nenhuma chamada ao `invoke`, nenhum dado novo. As peças
// que ainda não foram convertidas continuam onde estavam e com a folha delas.
//
// - O cabeçalho do servidor (`.canais-servidor`, com o menu e o banner) sobe
//   para o alto da tela, e o «+» da trilha vai junto, com rótulo.
// - As salas de voz (`.canais-cabeca-salas` e `#lista-voice_rooms`) saem da
//   coluna de canais e viram a faixa de ramais.
// - O painel da chamada (`#painel-chamada`) vira a faixa «Sua chamada», de
//   largura inteira. Quando ele aparece e some continua com `painel-chamada.js`.
// - Pessoas reúne presentes e ausentes. Mods recebe os editores de configuração
//   da sessão. Cada um tem sua própria janela na coluna.
// - A capa do cabeçalho também veste o ícone do servidor. O rodapé acompanha
//   a foto e a capa do perfil, inclusive na troca de servidor.
//
// Só no app do computador: quando a ponte do navegador está no lugar do Tauri
// (a página e o celular), nada muda. Sem a marca `data-moldura` em
// `#tela-sessao` a tela é a de antes.

"use strict";

(() => {
  const raiz = document.documentElement;
  // larga-casca.js monta a entrada da página e a sinaliza também quando
  // o navegador conta com uma ponte local compatível com a do aplicativo.
  if (PONTE_NO_LUGAR_DO_TAURI || globalThis.CASCA_LARGA) return;
  // O app do celular também roda no Tauri: a casca dele (`celular-casca.js`,
  // que carrega antes) publica o `CELULAR`, e lá a moldura é a do celular.
  if (typeof CELULAR === "object" && CELULAR !== null) return;
  const tela = document.getElementById("tela-sessao");
  const paineis = tela?.querySelector(".paineis");
  if (!paineis) return;
  const F = FRASES_DO_RAMAL;
  const porId = (id) => document.getElementById(id);

  // ---- o tema: Claro ou Escuro, o da janela ----
  //
  // A janela do app é escura (`tauri.conf.json`), e o Escuro é o padrão. A
  // escolha pessoal (Claro, Escuro, Igual ao sistema) é proposta do Ramal e
  // espera decisão; até lá o tema acompanha a aparência que a janela reporta.
  const janelaClara = matchMedia("(prefers-color-scheme: light)");
  const aplicarTema = () => {
    raiz.dataset.tema = janelaClara.matches ? "claro" : "escuro";
  };
  aplicarTema();
  janelaClara.addEventListener("change", aplicarTema);
  tela.dataset.moldura = "ramal";

  /** Um elemento com classe e, se houver, texto (sempre por `textContent`). */
  const novo = (tag, classe, texto) => {
    const no = document.createElement(tag);
    no.className = classe;
    if (texto !== undefined) no.textContent = texto;
    return no;
  };
  const rotulo = (texto) => novo("span", "ramal-rotulo", texto);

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

  // ---- Início do computador ----
  // Início e Amigos dividem a lateral e o título. Manter os mesmos nós
  // preserva os cartões, os rascunhos e as ações de cada página.
  function montarPaginas(boot, centro, titulo, boasVindas) {
    const caixa = boot.querySelector(".boot-caixa");
    const colunas = caixa.querySelector(".boot-colunas");
    const agenda = novo("div", "ramal-agenda");
    agenda.id = "ramal-agenda";
    agenda.hidden = true;
    centro.querySelector(".boot-painel-cabeca").remove();
    centro.append(porId("boot-codigo"));
    agenda.append(centro);
    caixa.append(agenda);

    const casa = atalho("ramal-inicio-casa", F.inicio, "m3 10 9-7 9 7v11h-6v-7H9v7H3z", () => {
      mostrar(false);
      titulo.focus({ preventScroll: true });
    });
    const amigos = atalho("ramal-inicio-amigos", F.amigos, "M14 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0zm-11 14v-2a7 7 0 0 1 14 0v2m0-16a3 3 0 0 1 0 6m2 4q3 1 3 5", () => {
      if (boot.hidden || !agenda.hidden) return;
      mostrar(true);
      const codigo = porId("boot-amigo-codigo");
      if (!porId("boot-amigos-lista").childElementCount && focavel(codigo)) codigo.focus();
      else titulo.focus({ preventScroll: true });
    });
    casa.setAttribute("aria-current", "page");
    amigos.setAttribute("aria-controls", agenda.id);
    const { foco, anuncio } = boot.dataset;

    function mostrar(emAmigos) {
      boasVindas.hidden = emAmigos;
      colunas.hidden = emAmigos;
      agenda.hidden = !emAmigos;
      titulo.textContent = emAmigos ? F.amigos : F.inicio;
      boot.dataset.foco = emAmigos ? titulo.id : foco;
      boot.dataset.anuncio = emAmigos ? F.amigos : anuncio;
      (emAmigos ? casa : amigos).removeAttribute("aria-current");
      (emAmigos ? amigos : casa).setAttribute("aria-current", "page");
      caixa.scrollTop = 0;
    }

    boot.addEventListener("keydown", (evento) => {
      if (agenda.hidden || evento.key !== "Escape" || evento.isComposing || evento.defaultPrevented) return;
      if (!agenda.contains(evento.target) && evento.target !== titulo && evento.target !== amigos) return;
      evento.preventDefault();
      evento.stopPropagation();
      mostrar(false);
      amigos.focus({ preventScroll: true });
    });
    // Ao entrar numa sessão, deixar a próxima visita a Início nos cartões.
    // Ajustes, o perfil e uma ligação recebida não trocam a página por baixo.
    new MutationObserver(() => {
      if (boot.hidden && !agenda.hidden) mostrar(false);
    }).observe(boot, { attributeFilter: ["hidden"] });
    return [casa, amigos];
  }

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
    const [casa, amigos] = montarPaginas(boot, centro, titulo, boasVindas);
    marca.replaceChildren(marca.querySelector(".boot-simbolo"), marca.querySelector(".boot-nome"));
    const ajustes = porId("botao-server");
    ajustes.setAttribute("aria-label", F.ajustes);
    ajustes.setAttribute("aria-controls", "tela-server");
    ajustes.replaceChildren(icone("M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6"), rotulo(F.ajustes));
    const perfil = porId("boot-perfil");
    perfil.setAttribute("aria-labelledby", "boot-perfil-nome boot-perfil-rotulo");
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
    campo.placeholder = texto.endereco;
    rotuloDoCampo.replaceChildren(novo("span", "ramal-entrada-nome", texto.porConvite), campo);
    porId("botao-conectar").textContent = F.entrar;
    // A tentativa pode vir de Amigos ou de um cartão longe do campo de
    // convite. Cancelar e a senha não podem sumir com a rolagem da grade.
    const andamento = novo("div", "ramal-inicio-andamento");
    andamento.append(porId("boot-etapa"), porId("boot-ligacao-microfone"),
      porId("boot-cancelar-ligacao"), porId("boot-erro"), porId("boot-teste-de-conexao"), porId("boot-senha"));
    boot.append(andamento);
    lateral.append(marca, casa, amigos, ajustes, perfil);
    boot.prepend(lateral);
    topo.replaceChildren(titulo);

    const criar = porId("botao-hospedar");
    criar.dataset.criar = FRASES_DE_ADICIONAR.criar;
    if (criar.dataset.estado !== "no-ar") criar.textContent = criar.dataset.criar;
    const painel = hospedar.querySelector(".boot-painel-titulo");
    painel.textContent = hospedar.querySelector(".boot-hospedar-titulo").textContent;
    const apoio = hospedar.querySelector(".boot-hospedar-frase");
    apoio.replaceChildren(novo("b", "ramal-entrada-nome", texto.nesteComputador), novo("span", "", texto.preparar));
    const terminal = hospedar.querySelector(".boot-terminal");
    const detalhes = novo("details", "ramal-terminal");
    terminal.replaceWith(detalhes);
    detalhes.append(novo("summary", "", texto.terminal), terminal);
  }
  montarInicio();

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
    const topo = novo("header", "ramal-modal-topo");
    const sair = novo("button", "ramal-modal-fechar");
    sair.type = "button";
    sair.title = F.fechar;
    sair.setAttribute("aria-label", F.fechar);
    sair.append(icone("M6 6l12 12M18 6 6 18"));
    topo.append(titulo, sair);
    caixa.append(topo, painel);
    camada.append(caixa);
    tela.append(camada);
    botao.setAttribute("aria-haspopup", "dialog");
    botao.setAttribute("aria-controls", id);
    botao.setAttribute("aria-expanded", "false");
    let volta;
    let sessao;
    function abrir(origem = botao) {
      if (!camada.hidden || tela.hidden) return;
      volta = origem;
      sessao = geracaoDaSessao;
      camada.hidden = false;
      painel.hidden = false;
      botao.setAttribute("aria-expanded", "true");
      paineis.inert = true;
      sair.focus({ preventScroll: true });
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
      if (!camada.contains(evento.target) && evento.target !== document.body) return;
      if (evento.target === document.body && document.querySelector("#moderar:not([hidden]), #ficha-pessoa:not([hidden])")) return;
      if (evento.key === "Escape") {
        evento.preventDefault();
        evento.stopPropagation();
        pedirSaida();
      } else if (evento.key === "Tab") {
        const alvos = [...caixa.querySelectorAll("button, a[href], input, select, textarea, [tabindex]")]
          .filter((no) => no.tabIndex >= 0 && !no.closest("[inert]") && focavel(no));
        const primeiro = alvos[0];
        const ultimo = alvos.at(-1);
        if (primeiro && (evento.target === document.body || evento.target === (evento.shiftKey ? primeiro : ultimo))) {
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
    return { camada, caixa, abrir, fechar };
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
    const atalhos = novo("div", "ramal-configuracoes");
    atalhos.hidden = true;
    gestao.prepend(atalhos);
    ligarAcoesDeApresentacao(atalhos);
    const conteudo = novo("div", "ramal-configuracao");
    conteudo.hidden = true;
    janela.caixa.append(conteudo);

    function abrirMods(origem = mods) {
      if (tela.hidden || !janela.camada.hidden) return;
      janela.abrir(origem);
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
      const atuais = atalhos.querySelectorAll("button");
      if (atuais.length === entradas.length && entradas.every((item, i) => {
        const botao = atuais[i];
        return botao.dataset.modDaAcao === item.mod && botao.textContent === (item.rotulo || item.mod);
      })) return navegacao;
      atalhos.hidden = !entradas.length;
      const botoes = entradas.map((item) => {
        const abrir = novo("button", "ramal-configurar", item.rotulo || item.mod);
        abrir.type = "button";
        abrir.dataset.modDaAcao = item.mod;
        abrir.dataset.acaoDeMod = item.acaoPrincipal;
        abrir.title = item.mod;
        return abrir;
      });
      atalhos.replaceChildren(novo("strong", "", F.configurarMods), ...botoes);
      return navegacao;
    }

    // O conteúdo do mod ocupa o corpo do mesmo modal. Voltar, fechar e
    // descartar continuam passando pelo estado de edição da superfície.
    function receber(editor) {
      if (editores.get(editor.id)?.tela !== editor.chave || tela.hidden) return null;
      abrirMods();
      configuracao = editor;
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
      const anterior = [...atalhos.querySelectorAll("button")].find((botao) => botao.dataset.modDaAcao === id);
      (anterior ?? janela.caixa.querySelector(".ramal-modal-fechar")).focus();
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
      mods: (origem) => abrirMods(origem ?? porId("menu-servidor-abrir")),
      modsAbertos: () => !janela.camada.hidden,
      separarConfiguracoes,
      receber,
    };
  }

  // ---- o cabeçalho do servidor ----
  const cabeca = novo("div", "ramal-cabeca");
  const servidor = paineis.querySelector(".canais-servidor");
  const adicionar = porId("trilha-adicionar");
  if (servidor) cabeca.append(servidor);
  // A porta do menu do servidor com o ícone do protótipo (os ajustes do
  // servidor, `icon-button` ao lado do nome), e não a seta.
  servidor?.querySelector(".menu-servidor-seta")?.replaceChildren(icone("M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6"));
  if (adicionar) {
    adicionar.replaceChildren(icone("M12 4v16M4 12h16"), rotulo(F.novoServidor));
    adicionar.setAttribute("aria-label", F.novoServidor);
    cabeca.append(adicionar);
  }

  // ---- as salas de voz, como ramais ----
  const voz = novo("section", "ramal-voz");
  voz.setAttribute("aria-label", F.salasDeVoz);
  const cabecaDasSalas = paineis.querySelector(".canais-cabeca-salas");
  const salas = porId("lista-voice_rooms");
  if (cabecaDasSalas) voz.append(cabecaDasSalas);
  if (salas) voz.append(salas);

  // ---- «Sua chamada» ----
  const chamada = porId("painel-chamada");
  if (chamada) chamada.prepend(novo("strong", "ramal-chamada-rotulo", F.suaChamada));

  // ---- «Sua chamada»: cada controle é uma chave com o estado escrito ----
  //
  // No protótipo (`rv-device`) cada controle mostra uma chave (desligada à
  // esquerda, ligada à direita), o nome e o estado em palavra: «Microfone Mudo»,
  // «Som Ligado», «Câmera Desligada», «Compartilhar tela Inativa». Os botões
  // são os de verdade (do núcleo e de `tela-chamada.js`), que trocam o próprio
  // desenho a cada estado e conferem que ele é o único filho; então nada entra
  // dentro deles. Eles só ganham três marcas, lidas do que o botão já diz
  // (`data-ativo`, `data-estado`, `data-modo`): o nome, o estado e se está
  // ligado. A folha desenha a chave e as duas palavras com elas
  // (`ramal.css`, seção 17). O nome acessível continua o do botão (`aria-label`).
  const indisponivel = (b) => "ramalIndisponivel" in b.dataset || b.getAttribute("aria-disabled") === "true";
  const ESTADO_DA_CHAVE = {
    "botao-mudo": (b) => indisponivel(b) ? [F.microfone, F.indisponivel, false]
      : [F.microfone, b.dataset.ativo === "sim" ? F.mudo : F.aberto, b.dataset.ativo !== "sim"],
    "botao-surdo": (b) => indisponivel(b) ? [F.som, F.indisponivel, false]
      : [F.som, b.dataset.ativo === "sim" ? F.desligado : F.ligado, b.dataset.ativo !== "sim"],
    "operador-camera": (b) => {
      const no = b.dataset.estado === "no-ar" || b.dataset.estado === "ligando";
      return [F.camera, indisponivel(b) ? F.indisponivel : no ? F.ligada : F.desligada, no && !indisponivel(b)];
    },
    "operador-vista": (b) => {
      const parar = b.dataset.modo === "parar";
      return [parar ? F.pararDeCompartilhar : F.compartilharTela, indisponivel(b) ? F.indisponivel : parar ? F.transmitindo : F.inativa, parar];
    },
    "painel-chamada-camera": (b) => [F.camera, indisponivel(b) ? F.indisponivel : "", false],
    "painel-chamada-tela": (b) => [F.compartilharTela, indisponivel(b) ? F.indisponivel : "", false],
    "operador-trocar-tela": () => [F.trocarTela, "", null],
    // A palavra à vista é a do nome acessível que o núcleo escreveu («Sair da
    // sala» na tela do servidor; «Sair da chamada» na ligação pessoal).
    "operador-sair": (b) => [b.getAttribute("aria-label") === F.sairDaChamada ? F.sairDaChamada : F.sairDaSala, "", null],
    "painel-chamada-sair": (b) => [b.getAttribute("aria-label") === F.sairDaChamada ? F.sairDaChamada : F.sairDaSala, "", null],
  };
  const marcarAChave = (botao, ler) => {
    const [palavra, situacao, ligado] = ler(botao);
    const marcas = { ramalNome: palavra, ramalEstado: situacao, ramalLigado: ligado === null ? "acao" : ligado ? "sim" : "nao" };
    for (const [chave, valor] of Object.entries(marcas)) if (botao.dataset[chave] !== valor) botao.dataset[chave] = valor;
  };
  for (const [id, ler] of Object.entries(ESTADO_DA_CHAVE)) {
    const botao = porId(id);
    if (!botao) continue;
    marcarAChave(botao, ler);
    new MutationObserver(() => marcarAChave(botao, ler)).observe(botao, {
      attributes: true,
      attributeFilter: ["data-ativo", "data-estado", "data-modo", "aria-disabled", "aria-label", "data-ramal-indisponivel"],
    });
  }

  // «Modos ▾», entre o microfone e o som: abre Ajustes › Microfone e som, a
  // seção que já existe (decisão do Leif, 12/12). Nenhum modo novo aqui.
  const controlesDaChamada = porId("painel-chamada-controles");
  const engrenagemPessoal = porId("botao-server-sessao");
  if (controlesDaChamada && engrenagemPessoal) {
    const modos = novo("button", "ramal-modos");
    modos.type = "button";
    modos.setAttribute("aria-label", F.modosRotulo);
    modos.title = F.modosRotulo;
    modos.append(novo("span", "ramal-modos-palavra", F.modos));
    modos.addEventListener("click", () => {
      engrenagemPessoal.click();
      if (typeof abrirSecao === "function") abrirSecao("secao-audio");
    });
    controlesDaChamada.append(modos);
  }

  // ---- a coluna do Ramal v5 ----
  // Início continua no cabeçalho e na coluna.
  const trilha = paineis.querySelector(".trilha");
  trilha.after(voz, ...(chamada ? [chamada] : []));
  const inicio = porId("trilha-inicio");
  inicio.append(rotulo(F.inicio));
  cabeca.prepend(inicio);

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
  const casa = atalho("ramal-inicio", F.inicio, "m3 10 9-7 9 7v11h-6v-7H9v7H3z", () => inicio.click());

  // As placas originais conservam ícone, sessão, não lidas, voz, nome
  // acessível e ouvintes. Só a lista rola quando há muitos servidores.
  const redes = novo("section", "ramal-servidores");
  redes.setAttribute("aria-labelledby", "trilha-titulo");
  porId("trilha-titulo").textContent = FRASES_DO_MENU_DO_SERVIDOR.meus;
  redes.append(...trilha.querySelectorAll(":scope > [id]"));
  trilha.removeAttribute("aria-labelledby");
  trilha.setAttribute("aria-label", F.navegacao);
  coluna.append(marca, casa, redes);
  trilha.replaceChildren(coluna, cabeca);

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
  // A placa e o cabeçalho usam a mesma imagem. Para as outras sessões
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
  compacta.remove();
  coluna.append(pe);

  // Amigos já mora na entrada. O caminho de Início guarda o rascunho e
  // mantém a chamada. Os dois atalhos abrem a mesma agenda.
  const amigos = atalho("ramal-trilha-amigos", F.amigos, "M14 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0zm-11 14v-2a7 7 0 0 1 14 0v2m0-16a3 3 0 0 1 0 6m2 4q3 1 3 5", () => {
    inicio.click();
    porId("tela-boot").querySelector(".ramal-inicio-amigos")?.click();
  });
  amigos.setAttribute("aria-controls", "boot-amigos");
  pe.append(amigos);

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
  const ajustes = atalho("ramal-trilha-configuracoes", F.ajustes, "M3 6h18M3 12h18M3 18h18m-13-15v6m8 0v6m-6 0v6", () => engrenagemPessoal.click());
  ajustes.id = "trilha-configuracoes";
  ajustes.dataset.icone = "ajustes";
  ajustes.setAttribute("aria-haspopup", "dialog");
  ajustes.setAttribute("aria-controls", "tela-server");
  pe.append(convidar, mods, ajustes);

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
    conta.append(avatar, nome, novo("small", "", F.seuPerfil));
    conta.dataset.corPropria = "sim";
    CASCA.depoisDeDesenhar.push((snapshot) => {
      vestirCapa(conta, snapshot.me);
      vestirAvatar(avatar, snapshot.me, (snapshot.nickname || "?").trim().charAt(0).toUpperCase());
      atualizarNome();
    });
    function atualizarNome() {
      const texto = (porId("operador-nome")?.textContent ?? "").trim();
      if (nome.textContent === texto && conta.title) return;
      nome.textContent = texto;
      conta.title = texto ? `${F.seuPerfil} · ${texto}` : F.seuPerfil;
      conta.setAttribute("aria-label", conta.title);
    }
    new MutationObserver(atualizarNome).observe(porId("operador-nome"), { childList: true, subtree: true, characterData: true });
    conta.addEventListener("click", () => quem.click());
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
    servidorDoPerfil.setAttribute("aria-hidden", "true");
    servidorDoPerfil.hidden = true;
    tituloDoPerfil.before(servidorDoPerfil);
    // **O tamanho e a disposição do protótipo, e o «Fechar» no canto** (marco
    // 5, item 3). A folha «Editar meu perfil» tem 840 × 550 com os campos à
    // esquerda e a prévia do cartão à direita (`ramal.css`, seção 30), com e
    // sem perfis no servidor. A prévia com perfis é a de `perfis.js`
    // (`#perfil-previa-cartao`); sem perfis (servidor 0.18, ou o perfil desta
    // máquina) é o mesmo cartão (`montarCartaoDoPerfil`) com o que o app já
    // tem: o nome do campo, a imagem desta máquina (`#perfil-previa`), a capa
    // e a tag que o servidor apresenta. Nenhum dado novo.
    //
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
    previaComPerfis?.after(previaDoPerfil);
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
      const palavra = noCanto ? F.salvarPerfil : F.salvar;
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
      const servidor = !tela.hidden && editar
        ? (porId("canais-servidor-nome")?.textContent.trim() ?? "")
        : "";
      if (servidorDoPerfil.textContent !== servidor) servidorDoPerfil.textContent = servidor;
      if (servidorDoPerfil.hidden !== !servidor) servidorDoPerfil.hidden = !servidor;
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

  // ---- o bilhete da chamada, no alto à direita ----
  //
  // No protótipo, a chamada fica anotada no alto, à direita do servidor: o
  // fone, «Sua chamada · Sala de estar», quem está nela (e quem transmite) e o
  // «← Voltar à chamada»; fora de uma sala, só «Fora da voz». A sala que leva
  // de volta é o botão de `painel-chamada.js` (`#painel-chamada-sala`), que
  // continua dono do nome acessível e de quando aparece; ele ganha aqui a
  // palavra do protótipo. A qualidade da conexão fica junto e só aparece quando
  // não é boa (ela também é um botão: abre os detalhes técnicos).
  const bilhete = novo("div", "ramal-bilhete");
  const qualidade = porId("painel-chamada-qualidade");
  const salaDaChamada = porId("painel-chamada-sala");
  const tituloDoBilhete = novo("strong", "ramal-bilhete-titulo");
  const quemNoBilhete = novo("small", "ramal-bilhete-quem");
  const infoDoBilhete = novo("div", "ramal-bilhete-info");
  infoDoBilhete.append(tituloDoBilhete, quemNoBilhete);
  const foraDaVoz = novo("span", "ramal-bilhete-fora", F.foraDaVoz);
  const FONE = "M3 14v-2a9 9 0 0 1 18 0v2M3 13h4v8H5a2 2 0 0 1-2-2zm18 0h-4v8h2a2 2 0 0 0 2-2z";
  if (qualidade && salaDaChamada) {
    const voltar = novo("span", "ramal-voltar");
    voltar.setAttribute("aria-hidden", "true");
    voltar.append(icone("M20 12H4m6-6-6 6 6 6"), document.createTextNode(F.voltar));
    salaDaChamada.append(voltar);
    bilhete.append(icone(FONE), infoDoBilhete, foraDaVoz, qualidade, salaDaChamada);
    cabeca.append(bilhete);
  }
  const nomeDe = (pessoa) =>
    typeof apelidoApresentado === "function" ? apelidoApresentado(pessoa.id, pessoa.nickname) : pessoa.nickname;
  const desenharOBilhete = (snapshot) => {
    const origem = typeof origemDoPainel === "undefined" ? null : origemDoPainel;
    const tipo = origem?.tipo ?? "";
    if (bilhete.dataset.origem !== tipo) bilhete.dataset.origem = tipo;
    let titulo = "";
    let quem = "";
    if (tipo === "aqui" || tipo === "outra") {
      titulo = F.bilhete(origem.sala);
      const sala = tipo === "aqui" ? snapshot?.voice_rooms?.find((c) => c.occupied_by_us) : null;
      if (sala) {
        quem = sala.people.map(nomeDe).join(", ");
        const transmitem = (Array.isArray(snapshot.transmissoes) ? snapshot.transmissoes : [])
          .filter((t) => t.tela && !t.e_minha)
          .map((t) => sala.people.find((p) => p.id === t.pessoa))
          .filter(Boolean)
          .map(nomeDe);
        if (transmitem.length) quem += ` / ${F.transmite(transmitem)}`;
      } else {
        quem = origem.servidor ?? "";
      }
    }
    if (tituloDoBilhete.textContent !== titulo) tituloDoBilhete.textContent = titulo;
    if (quemNoBilhete.textContent !== quem) quemNoBilhete.textContent = quem;
  };
  CASCA.depoisDeDesenhar.push(desenharOBilhete);
  if (chamada) new MutationObserver(() => desenharOBilhete(desenhado)).observe(chamada, { attributes: true, attributeFilter: ["data-origem"] });

  // ---- o painel da sala, ao lado das salas ----
  //
  // No protótipo, à direita das salas de voz fica o painel da sala: fora da
  // voz, «Fora da voz» e como entrar; na chamada com a conversa à frente,
  // «Chamada recolhida», a sala, quem está e «Voltar à chamada»; com a chamada
  // aberta, a própria chamada (seção 21 de `ramal.css`). Tudo aqui é leitura do
  // que já está desenhado: a origem é a de `painel-chamada.js`, a volta é a
  // mesma do bilhete (`voltarAChamadaDoPainel`).
  const painelDaSala = novo("section", "ramal-sala");
  painelDaSala.setAttribute("aria-label", F.painelDaSala);
  const cartaoFora = novo("div", "ramal-sala-cartao ramal-sala-fora");
  cartaoFora.append(icone("M3 9h4l5-5v16l-5-5H3zm13-1q4 4 0 8"), novo("h2", "ramal-sala-titulo", F.foraDaVoz), novo("p", "ramal-sala-texto", F.comoEntrar));
  const cartaoRecolhida = novo("div", "ramal-sala-cartao ramal-sala-recolhida");
  const nomeDaSalaAoLado = novo("h2", "ramal-sala-titulo");
  const quemNaSalaAoLado = novo("p", "ramal-sala-texto");
  const voltarAoLado = novo("button", "ramal-sala-voltar");
  voltarAoLado.type = "button";
  voltarAoLado.append(document.createTextNode(F.voltar), icone("M3 12h17m-6-6 6 6-6 6"));
  voltarAoLado.addEventListener("click", () => {
    if (typeof voltarAChamadaDoPainel === "function") voltarAChamadaDoPainel().catch((falha) => console.warn("voltar à chamada:", falha));
  });
  cartaoRecolhida.append(icone(FONE), novo("small", "ramal-sala-sobre", F.chamadaRecolhida), nomeDaSalaAoLado, quemNaSalaAoLado, voltarAoLado);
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
    voltarAoLado.setAttribute("aria-label", F.voltarA(origem.sala));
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
  const espaco = matchMedia("(min-width: 1201px) and (min-height: 681px)");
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
      const aqui = novo("span", "voice_room-aqui-ramal", F.aqui);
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
