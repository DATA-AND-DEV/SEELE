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
  topo.querySelector(".cel-topo-sobre").prepend(voltarAoServidor);
  function desenharOVoltar() {
    porOEscondido(voltarAoServidor, (sessao.dataset.aba ?? "servidor") === "servidor");
    const rotulo = PALAVRAS.voltarAo(nomeDoDesktop.textContent.trim());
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
  sessao.querySelector(".canais-cabeca-salas .painel-titulo")?.append(contaDasSalas);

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
      h("span", { class: cheia ? "cel-ramal-cheia" : "cel-ramal-lugares", text: cheia ? PALAVRAS.cheiaCom(quantos, sala.limit) : PALAVRAS.lugares(quantos) }),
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
    porOTexto(contaDasSalas, PALAVRAS.salas(snapshot.voice_rooms?.length ?? 0));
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
