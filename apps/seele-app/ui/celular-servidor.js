// SEELE — o topo da sessão e a aba SERVIDOR do celular (F8).
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §2.2.
//
// O topo diz em que servidor se está e o estado da conexão, em toda aba: no
// desktop isso morava na barra da janela, que o celular não tem. A aba SERVIDOR
// é a coluna de salas e canais do desktop, desenhada pelo tela-sessao.js de
// sempre e reorganizada em cartões; este arquivo só acrescenta o que o celular
// diz a mais (as marcas escritas, o ENTRAR MUDO, a frase do que fica no
// computador). O acréscimo de cada sala entra na linha que o desktop monta,
// pelo `CASCA.vestirASala`, antes de ele reconciliar a coluna pelo id: o ENTRAR
// e o ENTRAR MUDO são os mesmos nós de um quadro ao seguinte, e o foco fica
// neles (pendência 63(b)).

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const sessao = document.getElementById("tela-sessao");
  const doDesktop = (id) => document.getElementById(id);

  // As frases são do `frases.js` (P10): o `tests/celular.rs` confere que este
  // arquivo não escreve nenhuma.
  const PALAVRAS = FRASES_DO_CELULAR.servidor;

  // -------------------------------------------------------------- o topo

  // O texto e o estado vêm do que o desktop já escreve na barra da janela
  // (`desenharTopo`), escondida no celular: uma fonte só para as três frases do
  // `Trust`, e o enum em `data-padrao` decide a cor.
  const nomeDoDesktop = doDesktop("barra-servidor-nome");
  const subDoDesktop = doDesktop("barra-servidor-sub");
  const selo = h("span", { id: "cel-selo-seguro", class: "cel-selo-seguro" });
  const titulo = h("h1", { class: "cel-topo-titulo" });
  const topo = h("header", { class: "cel-topo" }, h("p", { class: "cel-topo-sobre" }, selo), titulo);
  sessao.append(topo);

  // O teclado pode reduzir o selo a duas linhas. Só acrescente uma parada de
  // Tab se houver algo para rolar. Ao mudar a conexão, revele o aviso no fim
  // do nome, sem reposicionar a cada quadro nem impedir a leitura do começo.
  function ajustarLeituraDoSelo() {
    if (sessao.hasAttribute("data-teclado") && sessao.dataset.aba === "conversa"
        && selo.scrollHeight > selo.clientHeight) {
      selo.tabIndex = 0;
      selo.scrollTop = selo.dataset.padrao === "Verified" ? 0 : selo.scrollHeight;
    } else {
      selo.removeAttribute("tabindex");
    }
  }
  new ResizeObserver(ajustarLeituraDoSelo).observe(selo);
  new MutationObserver(ajustarLeituraDoSelo).observe(selo, {
    attributeFilter: ["data-padrao"], childList: true, characterData: true, subtree: true,
  });

  function desenharTopo() {
    // Depois de cada quadro, e quase sempre com o mesmo a dizer: só o que mudou.
    porOTexto(selo, PALAVRAS.selo(nomeDoDesktop.textContent.trim(), subDoDesktop.dataset.padrao));
    porODado(selo, "padrao", subDoDesktop.dataset.padrao ?? "");
    // O título é da aba, e só AJUSTES tem um aqui: CONVERSA e PESSOAS trazem
    // o cabeçalho do desktop, e a gaveta dos CANAIS diz o servidor no alto
    // dela, como no protótipo. Um segundo título seria o mesmo dito duas vezes.
    const aba = sessao.dataset.aba;
    porOTexto(titulo, aba === "ajustes" ? PALAVRAS.ajustes : "");
  }
  new MutationObserver(desenharTopo).observe(sessao, { attributes: true, attributeFilter: ["data-aba"] });

  // **O voltar ao servidor** (2.0.7, fatia B): sem as abas de baixo, a tela do
  // servidor é a raiz da sessão, e a conversa, as pessoas e os ajustes abrem
  // por cima dela, com o ‹ no alto, ao lado do selo (o «‹ Oficina» do
  // protótipo). O voltar do aparelho faz o mesmo (`celular-voz.js`).
  const voltarAoServidor = h("button", {
    id: "cel-voltar-ao-servidor",
    class: "cel-topo-voltar",
    type: "button",
    hidden: true,
    onclick: () => CELULAR.ajudante("abrirAba")("servidor"),
  }, CELULAR.icone("voltar"));
  const sobre = topo.querySelector(".cel-topo-sobre");
  sobre.prepend(voltarAoServidor);
  const nomePessoas = doDesktop("titulo-pessoas");
  const painelPessoas = nomePessoas.parentElement;
  let comoFolha = false;
  function desenharOVoltar() {
    porOEscondido(voltarAoServidor, (sessao.dataset.aba ?? "servidor") === "servidor");
    // O selo permanece visível. A lista e os ajustes partilham a saída da folha.
    const pessoas = sessao.dataset.aba === "pessoas";
    if (pessoas && nomePessoas.parentElement !== topo) topo.append(nomePessoas);
    if (!pessoas && nomePessoas.parentElement === topo) painelPessoas.prepend(nomePessoas);
    const folha = pessoas || sessao.dataset.aba === "ajustes";
    if (folha !== comoFolha) {
      comoFolha = folha;
      voltarAoServidor.replaceChildren(CELULAR.icone(folha ? "fechar" : "voltar"));
      if (folha) {
        voltarAoServidor.append(FRASES_DO_CELULAR.trilho.fechar);
        topo.append(voltarAoServidor);
      } else sobre.prepend(voltarAoServidor);
    }
    const rotulo = folha ? FRASES_DO_CELULAR.trilho.fechar : PALAVRAS.voltarAo(nomeDoDesktop.textContent.trim());
    if (voltarAoServidor.getAttribute("aria-label") !== rotulo) voltarAoServidor.setAttribute("aria-label", rotulo);
  }
  new MutationObserver(desenharOVoltar).observe(sessao, { attributes: true, attributeFilter: ["data-aba"] });
  desenharOVoltar();

  // ------------------------------------------------------------ a gaveta
  //
  // A aba CANAIS é a gaveta do protótipo (`main.tsx`, `.ss-channels` a 720 px):
  // a coluna de salas e canais sobe da esquerda por cima da conversa, que fica
  // escurecida atrás e inerte. O X no alto e o toque no véu voltam à CONVERSA.
  // Ela para acima da faixa de voz e das abas: o MUDO, o SAIR e AJUSTES
  // continuam ao alcance com ela aberta (spec, §6 e §7).

  // ------------------------------------------------ as ferramentas
  //
  // Sob o nome do servidor, as quatro do protótipo (`renderMapa`,
  // `.ferramentas`), cada uma por um caminho que já existe: PESSOAS abre a
  // lista de sempre; CONVIDAR é o item do menu do servidor (com a mesma regra
  // de quem o vê); MODS abre a seção dos MODs em Ajustes; SERVIDOR, a folha com
  // os itens do menu do servidor (`celular-trilho.js`).
  const itemDoMenu = (id) => (typeof ITENS_DO_MENU_DO_SERVIDOR === "undefined" ? null
    : ITENS_DO_MENU_DO_SERVIDOR.find((item) => item.id === id) ?? null);
  const ferramenta = (id, icone, palavra, fazer, extra = {}) => h("button", {
    id,
    class: "cel-ferramenta",
    type: "button",
    onclick: fazer,
    ...extra,
  }, CELULAR.icone(icone, { classe: "cel-icone" }), h("span", { text: palavra }));
  const ferramentaPessoas = ferramenta("cel-ferramenta-pessoas", "pessoa", PALAVRAS.pessoas,
    () => CELULAR.ajudante("abrirAba")("pessoas"));
  const ferramentaConvidar = ferramenta("cel-ferramenta-convidar", "convidar", PALAVRAS.convidar,
    () => itemDoMenu("menu-servidor-convidar")?.fazer());
  const ferramentaMods = ferramenta("cel-ferramenta-mods", "mod", PALAVRAS.mods, () => {
    CELULAR.ajudante("abrirAba")("ajustes");
    // A camada dos ajustes abre pelo observador da aba, numa microtarefa.
    setTimeout(() => doDesktop("secao-mods")?.click(), 0);
  });
  const ferramentaServidor = ferramenta("cel-ferramenta-servidor", "ajustes", PALAVRAS.servidor,
    (evento) => CELULAR.ajudante("abrirFolhaDoServidor")?.(evento.currentTarget),
    { "aria-label": PALAVRAS.configuracoesDoServidor });
  const ferramentas = h("div", { class: "cel-ferramentas", role: "group", "aria-label": PALAVRAS.ferramentas },
    ferramentaPessoas, ferramentaConvidar, ferramentaMods, ferramentaServidor);
  doDesktop("painel-canais").querySelector(".canais-servidor")?.after(ferramentas);
  function desenharAsFerramentas() {
    const convidar = itemDoMenu("menu-servidor-convidar");
    porOEscondido(ferramentaConvidar, !(convidar && convidar.mostra()));
    const secaoMods = doDesktop("secao-mods");
    porOEscondido(ferramentaMods, !secaoMods || secaoMods.hidden || Boolean(secaoMods.closest("li")?.hidden));
  }

  // «Salas de voz · 3 salas»: a contagem do protótipo, ao lado do título.
  const contaDasSalas = h("span", { class: "cel-salas-conta" });
  const listaSalas = doDesktop("lista-voice_rooms");
  const cabecaSalas = sessao.querySelector(".canais-cabeca-salas");
  const tituloSalas = cabecaSalas.querySelector(".painel-titulo");
  tituloSalas.append(contaDasSalas);

  // A procura só muda a visibilidade das salas da lista reconciliada. A
  // chamada atual continua alcançável inclusive quando o nome não coincide.
  const limiteDeLinhas = 5;
  const normalizar = nome => nome.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  const procurar = h("button", { type: "button", class: "cel-procurar", "aria-expanded": "false",
    "aria-controls": "cel-busca-salas", hidden: true, onclick: () => abrirProcura(!procurando) },
    CELULAR.icone("lupa"), PALAVRAS.procurar);
  const todas = h("button", { type: "button", class: "cel-todas-salas", hidden: true, onclick: () => abrirProcura(true) });
  const entrada = h("input", { type: "search", autocomplete: "off", enterkeyhint: "search",
    placeholder: PALAVRAS.filtrarSalas, "aria-label": PALAVRAS.filtrarSalas, oninput: filtrarSalas,
    onkeydown: evento => {
      if (evento.key === "Escape") {
        evento.preventDefault();
        evento.stopPropagation();
        abrirProcura(false);
      } else if (evento.key === "Enter") entrada.blur();
    } });
  const minhaSala = h("button", { type: "button", class: "cel-minha-sala", text: PALAVRAS.minhaSala,
    onclick: () => {
      const atual = listaSalas.querySelector('.voice_room:has([data-dentro="sim"]) .cel-ramal-corpo');
      atual?.focus();
      atual?.scrollIntoView({ block: "nearest" });
    } });
  const busca = h("div", { id: "cel-busca-salas", hidden: true }, h("label", {}, CELULAR.icone("lupa"), entrada), minhaSala);
  const nota = h("p", { class: "cel-nota-salas", role: "status", hidden: true });
  const mensagemDaSala = h("span", { role: "status" });
  const retorno = h("div", { class: "cel-retorno-sala", hidden: true },
    mensagemDaSala, h("button", { type: "button", "aria-label": PALAVRAS.fecharRetorno, onclick: ocultarRetorno }, CELULAR.icone("fechar")));
  cabecaSalas.append(procurar);
  cabecaSalas.after(busca, nota);
  listaSalas.after(todas);
  sessao.append(retorno);
  let procurando = false;
  let sessaoAnterior = null;
  let ultimaSala = null;
  let fecharRetorno;
  function ocultarRetorno() {
    clearTimeout(fecharRetorno);
    porOEscondido(retorno, true);
  }
  function aguardarRetorno() {
    clearTimeout(fecharRetorno);
    if (!retorno.contains(document.activeElement)) fecharRetorno = setTimeout(ocultarRetorno, 5000);
  }
  retorno.addEventListener("focusin", () => clearTimeout(fecharRetorno));
  retorno.addEventListener("focusout", aguardarRetorno);
  function abrirProcura(aberta, focar = true) {
    procurando = aberta;
    entrada.value = "";
    procurar.setAttribute("aria-expanded", String(aberta));
    if (aberta) procurar.replaceChildren(FRASES_DO_CELULAR.trilho.fechar);
    else procurar.replaceChildren(CELULAR.icone("lupa"), PALAVRAS.procurar);
    listaSalas.parentElement.toggleAttribute("data-procura", aberta);
    filtrarSalas();
    if (focar) (aberta ? entrada : procurar).focus();
  }
  function filtrarSalas() {
    aplicarFiltro([...listaSalas.children]);
  }
  function aplicarFiltro(linhas) {
    const salas = linhas.filter(li => li.classList.contains("voice_room"));
    const total = salas.length;
    const muitas = total > limiteDeLinhas;
    const termo = normalizar(entrada.value.trim());
    const minha = salas.find(li => li.querySelector('[data-dentro="sim"]'));
    const reserva = minha && salas.indexOf(minha) >= limiteDeLinhas ? 1 : 0;
    let achados = 0;
    let unica;
    salas.forEach((li, indice) => {
      const bate = !termo || normalizar(li.querySelector(".cel-ramal-nome")?.textContent ?? "").includes(termo);
      if (bate) {
        achados++;
        unica = li;
      }
      porOEscondido(li, li !== minha && (procurando ? !bate : indice >= limiteDeLinhas - reserva));
    });
    // Uma seção de MOD perde o cabeçalho somente se perdeu todas as linhas.
    let temFilho = false;
    for (let i = linhas.length - 1; i >= 0; i--) {
      const linha = linhas[i];
      if (linha.classList.contains("canais-grupo")) {
        porOEscondido(linha, !temFilho);
        temFilho = false;
      } else if (!linha.hidden) temFilho = true;
    }
    porOEscondido(procurar, !muitas && !procurando);
    porOEscondido(todas, !muitas || procurando);
    porOEscondido(busca, !procurando);
    porOEscondido(minhaSala, !minha);
    porOTexto(todas, PALAVRAS.todasAsSalas(total));
    porOTexto(tituloSalas.firstElementChild, procurando ? PALAVRAS.procurarSalas : PALAVRAS.salasDeVoz);
    porOTexto(contaDasSalas, procurando ? PALAVRAS.resultadoSalas(achados, total) : PALAVRAS.salas(total));
    const cheia = achados === 1 ? unica?.querySelector(".cel-ramal-cheia") : null;
    const aviso = achados === 0 ? PALAVRAS.nenhumaSala : cheia?.dataset.aviso;
    porOTexto(nota, aviso ?? "");
    porOEscondido(nota, !procurando || !aviso);
  }
  function acompanharAsSalas(linhas, snapshot) {
    const chave = JSON.stringify([vistaDaJanela.sessao, vistaDaJanela.geracao, snapshot.server]);
    const sala = snapshot.voice_rooms?.find(s => s.occupied_by_us) ?? null;
    if (chave !== sessaoAnterior || sessao.hidden || snapshot.ended) {
      if (procurando) abrirProcura(false, false);
      espiadas.clear();
      ocultarRetorno();
    } else if (sala?.id !== ultimaSala?.id) {
      mensagemDaSala.textContent = !sala ? PALAVRAS.saiuDe(ultimaSala.name)
        : ultimaSala ? PALAVRAS.trocouDe(ultimaSala.name, sala.name) : PALAVRAS.conectouA(sala.name);
      retorno.hidden = false;
      aguardarRetorno();
    }
    sessaoAnterior = sessao.hidden || snapshot.ended ? null : chave;
    ultimaSala = sala;
    aplicarFiltro(linhas);
  }
  CELULAR.registrar("prepararSalas", acompanharAsSalas);

  const paineis = sessao.querySelector(".paineis");
  const conversa = paineis.querySelector(".painel-linha");
  const veu = h("button", {
    class: "cel-gaveta-veu",
    type: "button",
    "aria-label": PALAVRAS.fecharCanais,
    tabindex: "-1",
    onclick: () => CELULAR.ajudante("abrirAba")("conversa"),
  });
  paineis.append(veu);
  doDesktop("painel-canais").querySelector(".canais-servidor")?.append(h("button", {
    id: "cel-gaveta-fechar",
    class: "cel-gaveta-fechar",
    type: "button",
    "aria-label": PALAVRAS.fecharCanais,
    onclick: () => CELULAR.ajudante("abrirAba")("conversa"),
  }, CELULAR.icone("fechar")));
  // A gaveta só desfaz o `inert` que ela mesma pôs: outro dono (a página
  // imersiva de um MOD) deixa a conversa inerte, e fechar a gaveta não o tira.
  let gavetaPosInerte = false;
  function desenharGaveta() {
    if (!conversa) return;
    const aberta = sessao.dataset.aba === "servidor";
    if (aberta && !conversa.inert) {
      conversa.inert = true;
      gavetaPosInerte = true;
    } else if (!aberta && gavetaPosInerte) {
      conversa.inert = false;
      gavetaPosInerte = false;
    }
  }
  new MutationObserver(desenharGaveta).observe(sessao, { attributes: true, attributeFilter: ["data-aba"] });

  // O rodapé da gaveta é o operador do desktop, como o `.ss-self` do
  // protótipo: o retrato, o nome e o estado, a engrenagem (que abre AJUSTES)
  // e o MUDO e o SOM lado a lado. Os nós são os do desktop, com os ouvintes
  // dele; o resto do operador (a frase, a fileira da ligação) fica escondido.

  // ------------------------------------------------- as várias sessões (E3)

  // O operador do desktop não aparece aqui (os controles dele vão para a faixa
  // de voz, que também mostra a chamada de outro servidor, `celular-voz.js`).
  // O topo diz, em toda aba, qual servidor se vê e quantas conversas estão
  // abertas — a CONVERSA não tem outro lugar que diga. As palavras vêm de
  // `camada-sessoes.js`.
  // A linha da queda que volta sozinha («ficou para trás») fica debaixo do
  // topo: o operador não aparece no celular.
  topo.after(doDesktop("sessao-ficou-para-tras"));
  const ondeEstou = h("span", { class: "cel-sessao-na-vista" });
  ondeEstou.hidden = true;
  topo.querySelector(".cel-topo-sobre").append(ondeEstou);
  aoMudaremAsSessoes.push(() => {
    const rotulo = rotuloDaSessaoNaVista();
    porOEscondido(ondeEstou, !rotulo);
    porOTexto(ondeEstou, rotulo ?? "");
  });

  // ------------------------------------------------------------- a trilha

  // As redes deitadas no alto da aba, num trilho que rola de lado.
  sessao.querySelector(".paineis > .trilha").setAttribute("data-rola-de-lado", "");

  // ------------------------------------------------------------ as salas

  // O MUDO antes da entrada, e não ao mesmo tempo: o MUDO do desktop pergunta
  // o estado antes de mandar o `set_muted`, e apertar os dois em seguida podia
  // pôr a pessoa na sala com o microfone aberto. Espera-se o quadro dizer
  // «mudo»; sem isso em três segundos, ninguém entra.
  let mutado = false;
  let quandoMudo = null;
  async function entrarMudo(sala) {
    if (!mutado) {
      const mudou = new Promise((resolver) => {
        quandoMudo = resolver;
      });
      doDesktop("botao-mudo").click();
      const prazo = new Promise((resolver) => setTimeout(() => resolver(false), 3000));
      if ((await Promise.race([mudou.then(() => true), prazo])) === false) {
        quandoMudo = null;
        anunciar(PALAVRAS.mudoNaoRespondeu);
        return;
      }
    }
    // O ENTRAR da sala pelo id, na hora do clique: o nó atravessa os quadros (a
    // coluna é reconciliada), mas a sala pode ter saído da lista entre o toque e
    // a resposta do MUDO, e aí não há o que apertar.
    doDesktop("lista-voice_rooms").querySelector(`button[data-voice_room="${sala}"]`)?.click();
  }

  function marca(classe, ...filhos) {
    return h("span", { class: `cel-marca ${classe}` }, ...filhos);
  }

  /**
   * O que o celular acrescenta a uma sala, na linha que o desktop monta (o
   * `CASCA.vestirASala`). Sempre o mesmo feitio para o mesmo estado, e sem
   * mexer na chave da linha: a reconciliação casa os filhos pela etiqueta e
   * pela primeira classe, e é isso que mantém os nós.
   */
  function adaptarSala(item, sala) {
    // O nome da sala renomeia para quem pode, como no computador
    // (design-celular, 05/12); para os outros, é só texto.
    const nome = item.querySelector("button.voice_room-nome");
    if (nome && desenhado?.may_manage_voice_rooms !== true) nome.replaceWith(h("span", { class: "voice_room-nome", text: nome.textContent }));

    const cabeca = item.querySelector(".canal-cabeca");
    // O alto-falante do protótipo antes do nome, e a ocupação num selinho.
    cabeca.prepend(CELULAR.icone("altofalante", { classe: "cel-icone cel-sala-icone" }));

    // Quem está na sala, com a inicial colorida no lugar do ponto, e as
    // barrinhas laranja de quem fala (a palavra «fala» continua para o leitor
    // de tela). As linhas vêm na ordem de `sala.people` (`tela-sessao.js`).
    const linhas = item.querySelectorAll(".voice_room-dentro > .voice_room-pessoa");
    sala.people.forEach((pessoa, i) => {
      const linha = linhas[i];
      if (!linha) return;
      const nomeDela = linha.querySelector(".voice_room-pessoa-nome")?.textContent ?? pessoa.nickname ?? "";
      const iniciais = typeof iniciaisDoCartao === "function" ? iniciaisDoCartao(nomeDela) : nomeDela.slice(0, 2).toUpperCase();
      linha.querySelector(":scope > svg.glifo")?.replaceWith(h("span", {
        class: "cel-mini-avatar",
        "aria-hidden": "true",
        dataset: { matiz: String(Number(pessoa.id) % 5) },
      }, iniciais));
      if (pessoa.speaking && !pessoa.muted) linha.querySelector(".voice_room-pessoa-marca")?.classList.add("cel-marca-fala");
    });

    // **A sala do protótipo** (2.0.7, fatia B; `renderRamal` e `renderRamo`):
    // uma linha com a seta da espiada, o nome e quantos há, e a ação à
    // direita — «Conectar» fora dela, «Ver sala» dentro. A ação é o ENTRAR do
    // desktop (`button[data-voice_room]`), o mesmo nó de sempre, com a palavra
    // do protótipo. A espiada abre embaixo quem está na sala (a lista do
    // desktop) e o «Conectar mudo»; renomear e apagar, para quem administra as
    // salas, moram em Servidor › Salas e canais (fatia C). Espiar de verdade (ouvir antes de entrar) é função nova e fica
    // fora: a espiada mostra só o que o quadro já traz.
    const id = sala.id;
    const aqui = sala.occupied_by_us;
    const quantos = sala.people.length;
    const cheia = !aqui && quantos >= sala.limit;
    const aberta = espiadas.has(id);
    const dentro = item.querySelector(".voice_room-dentro");
    const entrar = item.querySelector("button[data-voice_room]");
    const renomear = cabeca.querySelector("button.voice_room-nome");
    const apagar = cabeca.querySelector(".voice_room-apagar");
    item.classList.toggle("cel-espiada", aberta);

    const ocupa = h("span", { class: "cel-ramal-ocupa" },
      aqui ? marca("cel-marca-aqui", PALAVRAS.aqui) : null,
      h("span", { class: cheia ? "cel-ramal-cheia" : "cel-ramal-lugares",
        dataset: cheia ? { aviso: PALAVRAS.salaLotada(sala.name, quantos, sala.limit) } : null,
        text: cheia ? PALAVRAS.cheiaCom(quantos, sala.limit) : PALAVRAS.lugares(quantos) }),
      sala.password_required ? h("span", { class: "cel-ramal-senha", text: PALAVRAS.comSenha }) : null);
    const corpo = h("button", {
      class: "cel-ramal-corpo",
      type: "button",
      "aria-expanded": String(aberta),
      "aria-controls": `cel-ramo-${id}`,
      // O ouvinte é o do quadro em que o botão nasceu: só o id.
      onclick: (evento) => alternarAEspiada(id, evento.currentTarget),
    }, CELULAR.icone("seta", { classe: "cel-icone cel-ramal-seta" }),
    h("span", { class: "cel-ramal-nome", text: sala.name }), ocupa);

    const linha = h("div", { class: "cel-ramal-linha" }, corpo);
    if (entrar) {
      entrar.classList.add("cel-ramal-acao");
      if (aqui) {
        entrar.setAttribute("aria-label", PALAVRAS.verSalaDe(sala.name));
        entrar.replaceChildren(CELULAR.icone("fone", { classe: "cel-icone" }), PALAVRAS.verSala);
      } else {
        entrar.setAttribute("aria-label", PALAVRAS.conectarA(sala.name));
        entrar.replaceChildren(h("span", { class: "cel-seta-entrar" }, CELULAR.icone("entrar", { classe: "cel-icone" })), PALAVRAS.conectar);
      }
      linha.append(entrar);
    }

    const acoes = h("div", { class: "cel-ramo-acoes" });
    // **Conectar mudo**: o MUDO antes da entrada (design-celular, D10), na
    // espiada, como no protótipo. Fora de sala não há faixa de voz, e o áudio
    // só abre ao entrar (D-52).
    if (!aqui) {
      acoes.append(h("button", {
        class: "botao-fantasma cel-entrar-mudo",
        type: "button",
        "aria-label": PALAVRAS.conectarMudoA(sala.name),
        onclick: () => entrarMudo(id),
      }, CELULAR.icone("microfone", { cortado: true }), h("span", { class: "cel-entrar-mudo-palavra" }, PALAVRAS.conectarMudo)));
    }
    // Renomear é o nome-botão do desktop (para quem administra as salas), com
    // a palavra no lugar do nome: o nome acessível «Renomear …» continua.
    // **Renomear e apagar saem da espiada** (2.0.7, fatia C; o protótipo não
    // os põe na linha): moram em Servidor › Salas e canais (`celular-trilho.js`),
    // que aperta estes mesmos nós, guardados aqui fora da vista.
    const gestao = h("span", { class: "cel-ramo-gestao", hidden: true });
    if (renomear) {
      renomear.classList.add("cel-ramo-renomear");
      renomear.replaceChildren(PALAVRAS.renomear);
      gestao.append(renomear);
    }
    if (apagar) gestao.append(apagar);

    const ramo = h("div", {
      id: `cel-ramo-${id}`,
      class: "cel-ramo",
      role: "group",
      "aria-label": aqui ? PALAVRAS.naSala(sala.name) : PALAVRAS.espiando(sala.name),
      hidden: !aberta,
    }, h("p", { class: "cel-ramo-titulo" },
      h("span", { text: aqui ? PALAVRAS.naSala(sala.name) : PALAVRAS.espiando(sala.name) }),
      h("small", { text: PALAVRAS.lugaresDe(quantos, sala.limit) })),
    dentro, acoes.childNodes.length ? acoes : null, gestao.childNodes.length ? gestao : null);

    // A cabeça do desktop sai da vista (o nome, a ocupação e as marcas estão
    // na linha nova); ela fica no item, que a reconciliação casa por feitio.
    cabeca.hidden = true;
    cabeca.after(linha, ramo);
  }

  // As salas espiadas, pelo id: a espiada atravessa os quadros.
  const espiadas = new Set();
  function alternarAEspiada(id, botao) {
    const aberta = !espiadas.has(id);
    if (aberta) espiadas.add(id);
    else espiadas.delete(id);
    botao.setAttribute("aria-expanded", String(aberta));
    botao.closest(".voice_room")?.classList.toggle("cel-espiada", aberta);
    const ramo = document.getElementById(`cel-ramo-${id}`);
    if (ramo) porOEscondido(ramo, !aberta);
  }

  // ------------------------------------------------- os canais de texto

  const listaDeCanais = doDesktop("lista-linhas");

  // Escolher um canal é pedir para lê-lo: a conversa dele está na outra aba.
  listaDeCanais.addEventListener("click", (evento) => {
    if (evento.target.closest("button[data-linha]")) CELULAR.ajudante("abrirAba")("conversa");
  });

  // **As páginas dos MODs** («DOS MODS», canvas `Cel-servidor`): a entrada abre
  // a página no lugar da conversa, e é para a aba da conversa que se vai.
  doDesktop("lista-mods-navegacao")?.addEventListener("click", (evento) => {
    if (evento.target.closest("button.entrada-de-mod")) CELULAR.ajudante("abrirAba")("conversa");
  });

  CASCA.vestirASala = (item, sala) => adaptarSala(item, sala);

  CASCA.depoisDeDesenhar.push((snapshot) => {
    desenharTopo();
    mutado = !!snapshot.muted;
    if (mutado && quandoMudo) {
      quandoMudo();
      quandoMudo = null;
    }
    desenharGaveta();
    desenharAsFerramentas();
  });

  // O título dos canais é o do protótipo («Canais de texto»): a palavra do
  // desktop continua no desktop.
  const tituloDosCanais = sessao.querySelector(".canais-cabeca-linhas .painel-titulo > span");
  if (tituloDosCanais) tituloDosCanais.textContent = PALAVRAS.canaisDeTexto;

  // O seu cartão no pé dos canais: o nome lido é o que se vê nele (o seu nome e
  // o estado: WCAG 2.5.3), e o que o toque faz vai na descrição.
  const seuCartao = document.getElementById("operador-quem");
  if (seuCartao) {
    seuCartao.removeAttribute("aria-label");
    seuCartao.append(h("span", { id: "cel-operador-dica", hidden: true }, PALAVRAS.personalizarPerfil));
    seuCartao.setAttribute("aria-describedby", "cel-operador-dica");
  }
})();
