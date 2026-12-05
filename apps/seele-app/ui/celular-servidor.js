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

  // ------------------------------------------------------------ a gaveta
  //
  // A aba CANAIS é a gaveta do protótipo (`main.tsx`, `.ss-channels` a 720 px):
  // a coluna de salas e canais sobe da esquerda por cima da conversa, que fica
  // escurecida atrás e inerte. O X no alto e o toque no véu voltam à CONVERSA.
  // Ela para acima da faixa de voz e das abas: o MUDO, o SAIR e AJUSTES
  // continuam ao alcance com ela aberta (spec, §6 e §7).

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

    if (sala.occupied_by_us) cabeca.append(marca("cel-marca-aqui", PALAVRAS.aqui));
    if (sala.password_required) cabeca.append(marca("cel-marca-senha", glifo("chave"), ` ${PALAVRAS.comSenha}`));
    // LOTADA é dito, e o ENTRAR continua: quem recusa é o servidor, como no
    // desktop, e a lista pode estar um quadro atrás.
    if (!sala.occupied_by_us && sala.people.length >= sala.limit) {
      cabeca.append(marca("cel-marca-cheia", PALAVRAS.lotada));
    }

    // **ENTRAR NA CHAMADA escrito**, e o MUDO ao lado dele com a palavra
    // (design-celular, D10): o toque na linha continua entrando, mas ninguém
    // adivinhava isso. O MUDO: fora de sala não há faixa de voz, e o áudio só
    // abre ao entrar (D-52); sem ele, quem quer chegar calado entra com o
    // microfone aberto e corre para o MUDO.
    const entrar = item.querySelector("button[data-voice_room]");
    if (!sala.occupied_by_us && entrar) {
      const fileira = h("div", { class: "cel-sala-entrar" });
      entrar.replaceWith(fileira);
      // O ouvinte é o do quadro em que o botão nasceu, e ele atravessa os
      // outros: por isso só o id, que é a chave da linha. O rótulo, com o nome
      // de agora, a reconciliação atualiza.
      const id = sala.id;
      fileira.append(entrar, h("button", {
        class: "botao cel-entrar-chamada",
        type: "button",
        "aria-label": PALAVRAS.entrarNaChamadaDe(sala.name),
        onclick: () => doDesktop("lista-voice_rooms").querySelector(`button[data-voice_room="${id}"]`)?.click(),
      }, PALAVRAS.entrarNaChamada), h("button", {
        class: "botao-fantasma cel-entrar-mudo",
        type: "button",
        "aria-label": PALAVRAS.entrarMudo(sala.name),
        onclick: () => entrarMudo(id),
      }, CELULAR.icone("microfone", { cortado: true }), h("span", { class: "cel-entrar-mudo-palavra" }, PALAVRAS.mudo)));
    }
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
