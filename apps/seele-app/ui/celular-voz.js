// SEELE — a moldura do celular: as quatro abas e a faixa de voz (F8).
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §2.2, §2.3 e §9.
//
// A moldura é montada aqui, por `createElement`, e só com a marca do celular: no
// desktop este arquivo volta na primeira linha, e a página do desktop não ganha
// nó nenhum. Ela não fala com o Rust (G5): MUDO, SURDO e SAIR apertam os
// controles do operador do desktop, que continuam no DOM, escondidos, e o
// caminho até o servidor é o de sempre. Ela se redesenha pelo mesmo snapshot,
// pelo `CASCA.depoisDeDesenhar` (P5 e P6).

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const sessao = document.getElementById("tela-sessao");
  const doDesktop = (id) => document.getElementById(id);
  document.querySelector(".telemetria")?.remove();
  doDesktop("chamada-duracao")?.closest(".chamada-campo")?.remove();

  // As frases são do `frases.js` (P10): o `tests/celular.rs` confere que este
  // arquivo não escreve nenhuma.
  const PALAVRAS = FRASES_DO_CELULAR.voz;

  // O aviso de fone do navegador (P9): a frase do desktop fala do SEELE, e aqui
  // quem trata o microfone é o navegador. A frase e o porquê estão no frases.js.
  CASCA.avisoDeFone = () => AVISO_DE_FONE_CELULAR;
  // O aviso do microfone por voz: no celular não acende. A frase do desktop
  // manda trocar para uma tecla que aqui não existe, e o padrão do celular já
  // era a voz antes dela. O porquê está no frases.js.
  CASCA.avisoDoMicrofonePorVoz = () => AVISO_DO_MICROFONE_POR_VOZ_NO_CELULAR;

  // ------------------------------------------------------------- as abas

  const ABAS = ["servidor", "conversa", "pessoas", "ajustes"];
  // O ícone de cada aba é o do protótipo aprovado (a lista dos canais, a
  // cerquilha da conversa), pelo `CELULAR.icone`. A aba continua com o nome
  // escrito, e o ícone é decoração.
  const ICONE_DA_ABA = { servidor: "lista", conversa: "cerquilha", pessoas: "pessoas", ajustes: "ajustes" };
  const iconeDaAba = (aba) => CELULAR.icone(ICONE_DA_ABA[aba], { classe: "cel-aba-icone" });
  const abas = h("nav", { class: "cel-abas", "aria-label": PALAVRAS.secoes },
    ABAS.map((aba) => h("button", {
      id: `cel-aba-${aba}`,
      class: "cel-aba",
      type: "button",
      dataset: { aba },
      // A aba AJUSTES é a saída do tema, e lê o núcleo (spec, §6).
      "data-nucleo": aba === "ajustes",
      onclick: () => abrirAba(aba),
    }, iconeDaAba(aba), PALAVRAS.abas[aba])));

  function abrirAba(aba) {
    sessao.dataset.aba = aba;
    for (const botao of abas.children) {
      if (botao.dataset.aba === aba) botao.setAttribute("aria-current", "page");
      else botao.removeAttribute("aria-current");
    }
  }

  // **Sem as abas de baixo** (2.0.7, fatia B; o protótipo não as tem). A tela
  // do servidor é a raiz da sessão, e cada outro destino tem o seu caminho: a
  // CONVERSA pelo canal, PESSOAS pela ferramenta «Pessoas», AJUSTES por Você ›
  // Ajustes e pela folha «Servidor». As abas continuam no documento, escondidas,
  // com o estado (`data-aba`) que o resto da casca lê. Fora da tela do servidor,
  // o voltar do aparelho volta a ela, como o ‹ do alto (`celular-servidor.js`).
  abas.hidden = true;
  let sairDoVoltarDaAba = null;
  function acompanharOVoltar() {
    const fora = !sessao.hidden && (sessao.dataset.aba ?? "servidor") !== "servidor";
    if (fora && !sairDoVoltarDaAba) {
      sairDoVoltarDaAba = CELULAR.ajudante("empilhar")(() => {
        sairDoVoltarDaAba = null;
        if (sessao.hasAttribute("data-chamada")) fecharChamada();
        abrirAba("servidor");
      });
    } else if (!fora && sairDoVoltarDaAba) {
      const sair = sairDoVoltarDaAba;
      sairDoVoltarDaAba = null;
      sair();
    }
  }
  new MutationObserver(acompanharOVoltar).observe(sessao, { attributes: true, attributeFilter: ["data-aba", "hidden"] });

  // ------------------------------------------------------- a faixa de voz

  // **A barra compacta do protótipo** (`Call.tsx`, `CallPanel` com `mobile`):
  // a seta, o nome da sala em cima e, embaixo, o servidor (a qualidade só
  // quando está ruim). **Os controles têm palavra à vista** (design-celular,
  // D11): MICROFONE, SOM e SAIR, nessa ordem, o ícone em cima e a palavra
  // embaixo; quem joga olha de relance e não decifra ícone.
  const nome = h("span", { class: "voz-sala-nome" });
  const conta = h("span", { class: "voz-sala-conta" });
  const quem = h("span", { class: "voz-sala-quem" });
  // Um toque na faixa abre a CHAMADA, que mora na coluna da conversa; dentro
  // dela, a mesma faixa, no mesmo lugar, diz MINIMIZAR na segunda linha, a
  // seta aponta para baixo, e o toque a fecha. O nome da sala continua.
  const dentroDaSala = h("span", { class: "voz-sala-cabeca" }, nome, conta);
  const recolher = h("span", { class: "voz-sala-recolher", hidden: true }, PALAVRAS.recolher);
  // **A barra «Sua chamada» do protótipo** (2.0.7, marco 3; `renderBarra`):
  // o fone, «Sua chamada», a sala e o detalhe (o servidor quando a chamada é
  // noutro, quem transmite ou quantos estão na sala), e a seta para cima, que
  // abre a chamada com os outros controles.
  const seta = CELULAR.icone("cima", { classe: "cel-icone voz-sala-seta" });
  const fone = CELULAR.icone("fone", { classe: "cel-icone voz-sala-fone" });
  const rotuloDaBarra = h("span", { class: "voz-sala-rotulo" }, PALAVRAS.suaChamada);
  const soLeitor = (texto) => h("span", { class: "voz-palavra" }, texto);
  // **A chamada noutro servidor** (Interface 2.0): com a voz numa sala de outra
  // sessão, a faixa continua à vista e diz a sala e o servidor. O toque e o
  // SAIR apertam os do painel da chamada do desktop (`painel-chamada.js`), que
  // levam até lá (troca a vista e abre a chamada) e saem da sala de lá pelo
  // carimbo dela; o MUDO e o SOM são da máquina inteira. `null` fora disso.
  let chamadaLa = null;
  // O nome do botão é o que se lê nele (a sala, quantos, o servidor: WCAG
  // 2.5.3), e o que o toque faz vai na descrição.
  const dica = h("span", { id: "voz-sala-dica", hidden: true });
  const sala = h("button", {
    class: "voz-sala",
    type: "button",
    "aria-describedby": "voz-sala-dica",
    onclick: () => {
      if (chamadaLa) {
        doDesktop("painel-chamada-sala").click();
        return;
      }
      if (sessao.hasAttribute("data-chamada")) {
        fecharChamada();
        return;
      }
      abrirAba("conversa");
      abrirChamada();
    },
  }, fone, h("span", { class: "voz-sala-textos" }, rotuloDaBarra, dentroDaSala, quem, recolher), seta, dica);

  const sair = h("button", {
    id: "voz-sair",
    class: "voz-nucleo",
    type: "button",
    "aria-label": PALAVRAS.sairDaSala,
    // O SAIR do operador também desliga de um servidor; o da faixa só sai da
    // sala, e por isso só aperta o de lá quando ele está apontado para a sala.
    onclick: () => {
      if (chamadaLa) {
        doDesktop("painel-chamada-sair").click();
        return;
      }
      const doOperador = doDesktop("operador-sair");
      if (doOperador.dataset.alvo === "sala") doOperador.click();
    },
  }, CELULAR.icone("sair"), soLeitor(PALAVRAS.sairDaSalaCurto));
  const surdo = h("button", {
    id: "voz-surdo",
    class: "voz-nucleo",
    type: "button",
    "data-titulo": PALAVRAS.som,
    onclick: () => doDesktop("botao-surdo").click(),
  });
  // Os controles que a barra abre e que o celular não faz (o protótipo,
  // `renderControles`): Câmera e Compartilhar tela dizem «Só no computador» e
  // abrem a folha que explica; Modos abre a escolha do modo do microfone. O
  // nome de cada um é o que se lê nele.
  const folhaDaChamada = (tipo) => (evento) => CELULAR.ajudante("abrirFolhaDaChamada")?.(tipo, evento.currentTarget);
  const indisponivel = (id, iconeDele, titulo, tipo) => h("button", {
    id,
    class: "voz-nucleo voz-indisponivel",
    type: "button",
    onclick: folhaDaChamada(tipo),
  }, CELULAR.icone(iconeDele), h("b", { class: "voz-titulo" }, titulo), soLeitor(PALAVRAS.soNoComputador));
  const camera = indisponivel("voz-camera", "camera", PALAVRAS.camera, "camera");
  const compartilhar = indisponivel("voz-compartilhar", "tela", PALAVRAS.compartilharTela, "compartilhar");
  const palavraDoModo = soLeitor("");
  const modos = h("button", {
    id: "voz-modos",
    class: "voz-nucleo",
    type: "button",
    onclick: folhaDaChamada("modos"),
  }, CELULAR.icone("ajustes"), h("b", { class: "voz-titulo" }, PALAVRAS.modos), palavraDoModo);
  const mudo = h("button", {
    id: "voz-mudo",
    class: "voz-nucleo",
    type: "button",
    "data-titulo": PALAVRAS.mic,
    // No SEGURAR o toque não alterna nada: quem fala é o dedo parado em cima.
    onclick: () => {
      if (!modoSegurar) doDesktop("botao-mudo").click();
    },
  });

  // **Mostrar a tela** (design-celular, regra do dono; o combinado com o
  // nativo-celular, t19c): só no app nativo que diz que pode
  // (`CELULAR_NATIVO.podeMostrarTela`: verdadeiro no Android, falso no iPhone
  // e no navegador). Aperta o botão de verdade do desktop (`operador-vista`):
  // lá, no app de Android, o toque abre o aviso do sistema
  // (`mostrarATelaDoCelular`, botao-tela-android) e, no ar, o mesmo toque
  // para. Quem para pela notificação ou pelo sistema volta pelo retrato.
  const tela = h("button", {
    id: "voz-tela",
    class: "voz-nucleo",
    type: "button",
    hidden: true,
    "aria-label": PALAVRAS.mostrarTela,
    "data-titulo": PALAVRAS.compartilharTela,
    onclick: () => {
      if (tela.getAttribute("aria-busy") === "true") return;
      doDesktop("operador-vista").click();
      desenharTela();
    },
  }, CELULAR.icone("tela"), soLeitor(PALAVRAS.tela));

  // A TELA diz o que o COMPARTILHAR do desktop diz: no ar (`data-modo`
  // «parar»), esperando o aviso do Android (`data-pedindo`), ou pronta. Só
  // redesenha quando o estado muda, como os outros controles.
  let telaDesenhada = null;
  function desenharTela() {
    const vista = doDesktop("operador-vista");
    const estado = vista.hasAttribute("data-pedindo") ? "pedindo"
      : vista.dataset.modo === "parar" ? "no-ar" : "pronta";
    if (estado === telaDesenhada) return;
    telaDesenhada = estado;
    tela.setAttribute("aria-pressed", String(estado === "no-ar"));
    tela.setAttribute("aria-busy", String(estado === "pedindo"));
    tela.setAttribute("aria-label", estado === "no-ar" ? PALAVRAS.pararTela
      : estado === "pedindo" ? PALAVRAS.telaEsperando : PALAVRAS.mostrarTela);
    tela.replaceChildren(CELULAR.icone("tela"), soLeitor(estado === "no-ar" ? PALAVRAS.pararTelaCurto : PALAVRAS.tela));
  }
  // O aviso do Android abre e fecha entre um retrato e outro: o botão do
  // desktop ganha e perde o `data-pedindo`, e a TELA acompanha na hora.
  new MutationObserver(desenharTela).observe(doDesktop("operador-vista"),
    { attributes: true, attributeFilter: ["data-pedindo", "data-modo"] });
  // Uma falha ao pedir a tela (não a recusa, que é calada) passa no aviso do
  // celular, que já é `role="status"`: o leitor de tela a lê dali.
  CASCA.dizerFalhaDaTela = (frase) => {
    const avisar = CELULAR.ajudante("avisar");
    if (avisar) avisar(frase);
    else anunciar(frase);
  };

  // A ordem é a da grade do protótipo: Microfone, Som, Câmera; Modos,
  // Compartilhar tela, Sair da sala. Recolhida, a barra mostra só o microfone.
  const faixa = h("section", { id: "voz", class: "voz-celular", hidden: true },
    sala, h("div", { class: "voz-controles", role: "group", "aria-label": PALAVRAS.controlesDaChamada },
      mudo, surdo, camera, modos, compartilhar, tela, sair));

  sessao.append(faixa, abas);
  abrirAba("conversa");
  // Quanto a barra ocupa no pé: o aviso que passa fica logo acima dela na
  // tela do servidor (`celular-ramal.css` § 16, como o protótipo).
  const medirOPe = () => {
    const pe = faixa.hidden ? 0 : Math.round(sessao.getBoundingClientRect().bottom - faixa.getBoundingClientRect().top);
    if (pe > 0) sessao.style.setProperty("--cel-pe-da-barra", `${pe}px`);
    else sessao.style.removeProperty("--cel-pe-da-barra");
  };
  if (typeof ResizeObserver === "function") new ResizeObserver(medirOPe).observe(faixa);
  new MutationObserver(medirOPe).observe(faixa, { attributes: true, attributeFilter: ["hidden"] });

  // ------------------------------------------------- SEGURAR PARA FALAR
  //
  // Com o `voice_mode` em PushToTalk, o MUDO vira SEGURE: fala só enquanto o
  // dedo está nele, pelo `segurarFala` do desktop, o mesmo da tecla (spec,
  // §2.3). Todo jeito de o dedo deixar de segurar fecha a fala: soltar, o
  // sistema cancelar o toque, o dedo sair do controle, a página sumir, sair da
  // sala e o enlace cair. Um microfone aberto depois do dedo é o pior defeito
  // que esta tela pode ter.

  let modoSegurar = false;
  let segurando = false;
  let mutado = false;

  function soltar() {
    if (!segurando) return;
    segurando = false;
    segurarFala(false);
    desenharMudo();
  }

  mudo.addEventListener("pointerdown", (evento) => {
    if (!modoSegurar) return;
    evento.preventDefault();
    // Um toque prende o ponteiro ao alvo, e o `pointerleave` só chegaria
    // depois de o dedo levantar. Solto, ele chega quando o dedo sai do
    // controle, e a fala fecha ali.
    try {
      if (mudo.hasPointerCapture(evento.pointerId)) mudo.releasePointerCapture(evento.pointerId);
    } catch {
      // Um ponteiro que não existe mais não tem o que soltar.
    }
    segurando = true;
    segurarFala(true);
    desenharMudo();
  });
  for (const fim of ["pointerup", "pointercancel", "pointerleave", "touchcancel"]) {
    mudo.addEventListener(fim, soltar);
  }
  // O menu do toque longo não abre sobre o SEGURE.
  mudo.addEventListener("contextmenu", (evento) => {
    if (modoSegurar) evento.preventDefault();
  });
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) soltar();
  });

  let mudoDesenhado = null;
  function desenharMudo() {
    const chave = modoSegurar ? `segurar:${segurando}` : `mudo:${mutado}`;
    if (chave === mudoDesenhado) return;
    mudoDesenhado = chave;
    if (modoSegurar) {
      mudo.dataset.modo = "segurar";
      mudo.setAttribute("aria-pressed", String(segurando));
      mudo.setAttribute("aria-label", segurando ? PALAVRAS.falandoSolte : PALAVRAS.segurarParaFalar);
      mudo.replaceChildren(CELULAR.icone("microfone", { cortado: !segurando }), soLeitor(segurando ? PALAVRAS.noAr : PALAVRAS.segure));
    } else {
      delete mudo.dataset.modo;
      mudo.setAttribute("aria-pressed", String(mutado));
      mudo.setAttribute("aria-label", mutado ? PALAVRAS.micFechado : PALAVRAS.micAberto);
      mudo.replaceChildren(CELULAR.icone("microfone", { cortado: mutado }), soLeitor(mutado ? PALAVRAS.mudoCurto : PALAVRAS.ligado));
    }
  }

  // **No app nativo o microfone abre «ao falar»** (design-celular; t19c, no
  // emulador): o celular não tem tecla, e segurar um botão enquanto se joga
  // não dá. Uma vez por aparelho: se o retrato chega na tecla e ninguém
  // escolheu aqui, troca pela voz pelo mesmo caminho dos Ajustes
  // (`escolherModo`, de `tela-server.js`) e avisa onde mudar. Depois disso,
  // o que a pessoa escolher em Ajustes vale, tecla inclusive. Na web do
  // celular o padrão da página já é a voz (`modoDeVozGuardado`).
  const VOZ_ASSENTADA = "seele.celular.voz-assentada";
  function assentarAVozNoNativo(modo) {
    if (!document.documentElement.hasAttribute("data-nativo") || !modo) return;
    try {
      if (localStorage.getItem(VOZ_ASSENTADA)) return;
      localStorage.setItem(VOZ_ASSENTADA, "1");
    } catch {
      return;
    }
    if (modo !== "PushToTalk" || typeof escolherModo !== "function") return;
    escolherModo("VoiceActivated").then(() => CELULAR.ajudante("avisar")?.(PALAVRAS.vozAoFalar));
  }

  // Um controle só troca de glifo e de palavra quando o estado dele muda: o
  // snapshot chega a cada 500 ms, e redesenhar o mesmo SVG a cada vez é
  // trabalho e é ruído para o leitor de tela.
  const estadoDe = new Map();
  function desenharControle(botao, ligado, iconeDele, palavras, rotulos) {
    if (estadoDe.get(botao) === ligado) return;
    estadoDe.set(botao, ligado);
    botao.setAttribute("aria-pressed", String(ligado));
    botao.setAttribute("aria-label", ligado ? rotulos[1] : rotulos[0]);
    const desenho = Array.isArray(iconeDele) ? CELULAR.icone(ligado ? iconeDele[1] : iconeDele[0]) : CELULAR.icone(iconeDele, { cortado: ligado });
    botao.replaceChildren(desenho, soLeitor(ligado ? palavras[1] : palavras[0]));
  }
  // O Som do protótipo: o alto-falante, e o riscado quando está desligado.
  const desenharSom = (desligado) => desenharControle(surdo, desligado, ["altofalante", "semSom"],
    [PALAVRAS.ligado, PALAVRAS.desligado], [PALAVRAS.somLigado, PALAVRAS.somDesligado]);
  // O modo do microfone, dito como nos Ajustes («Liga sozinho quando você fala»).
  const desenharModo = (modo) => porOTexto(palavraDoModo,
    modo === "PushToTalk" ? FRASES_DO_CELULAR.ajustes.segurarParaFalar : FRASES_DO_CELULAR.ajustes.aoFalar);
  // O Sair diz de que sala (o desenho da grade; o nome lido continua o dele).
  const desenharSair = (salaDele) => porOAtributo(sair, "data-sub", salaDele ?? "");

  /**
   * **O detalhe da barra** (o protótipo, `renderBarra`): o servidor quando a
   * chamada é noutro, e depois quem transmite (ou quantas telas), ou quantos
   * estão na sala. Com a conexão fraca, o aviso no lugar.
   */
  function detalheDaSala(salaDela, snapshot, servidorLonge) {
    const telas = snapshot.transmissoes ?? [];
    const nomeDe = (id) => salaDela.people.find((p) => p.id === id)?.nickname ?? "";
    const transmitindo = telas.length === 1 && nomeDe(telas[0].de) ? PALAVRAS.transmite(nomeDe(telas[0].de))
      : telas.length > 1 ? PALAVRAS.telas(telas.length) : PALAVRAS.naSala(salaDela.people.length);
    return PALAVRAS.detalhe([servidorLonge, transmitindo]);
  }

  // A segunda linha da faixa troca inteira só quando o que ela diz muda: o
  // servidor e a qualidade (com o ponto da cor dela), ou a frase de um estado
  // que vale mais (o enlace caído, o áudio abrindo).
  function porAQuem(chave, ...filhos) {
    if (quem.dataset.chave === chave) return;
    quem.dataset.chave = chave;
    quem.replaceChildren(...filhos);
  }

  CASCA.depoisDeDesenhar.push((snapshot) => {
    const aqui = (snapshot.voice_rooms ?? []).find((s) => s.occupied_by_us);
    // A TELA só onde o app pode e o desktop oferece (o botão dele à mostra).
    porOEscondido(tela, !(globalThis.CELULAR_NATIVO?.podeMostrarTela === true && aqui && !doDesktop("operador-vista").hidden));
    // Onde o celular não mostra a tela, o lugar dela diz «Só no computador».
    porOEscondido(compartilhar, !tela.hidden);
    desenharTela();
    desenharModo(snapshot.voice_mode);
    // Fora de sala, com o enlace caído ou fora do PushToTalk, ninguém segura.
    // O `link` é o `LinkState` de `seele-ffi`: "Online", ou a bateria interna
    // (`{ InternalBattery: {…} }`) quando cai — como a CHAMADA do desktop lê.
    const segurarAgora = snapshot.voice_mode === "PushToTalk";
    assentarAVozNoNativo(snapshot.voice_mode);
    if (!aqui || snapshot.link !== "Online" || !segurarAgora) soltar();
    chamadaLa = aqui || typeof chamadaEmOutraSessao !== "function" ? null : chamadaEmOutraSessao();
    // Com a chamada noutro servidor o MUDO alterna, e não segura: o dedo
    // parado aqui não fala nesta vista.
    modoSegurar = segurarAgora && !chamadaLa;
    // Só o que mudou (`base.js`): a faixa é redesenhada depois de cada quadro.
    porOEscondido(faixa, !aqui && !chamadaLa);
    porOEscondido(conta, !aqui);
    if (chamadaLa) {
      const servidor = nomeDaSessao(chamadaLa);
      porOAtributo(faixa, "aria-label", PALAVRAS.salaDeVozEm(chamadaLa.na_sala_de_voz, servidor));
      porOTexto(nome, chamadaLa.na_sala_de_voz);
      porAQuem(`la:${servidor}`, servidor);
      if (faixa.hasAttribute("data-caido")) faixa.removeAttribute("data-caido");
      mutado = !!snapshot.muted;
      desenharMudo();
      desenharSom(!!snapshot.total_isolation);
      desenharSair(chamadaLa.na_sala_de_voz);
      return;
    }
    if (!aqui) return;
    porOAtributo(faixa, "aria-label", PALAVRAS.salaDeVoz(aqui.name));
    porOTexto(nome, aqui.name);
    porOTexto(conta, `${aqui.people.length}/${aqui.limit}`);

    // Enquanto o áudio abre, ou quando ele não abriu, a faixa diz isso no lugar
    // de quem fala, com a palavra do rodapé do desktop (matriz, B-F08c).
    const abertura = ABERTURA_DO_AUDIO[snapshot.abertura_do_audio];
    // Com o enlace caído, antes de tudo: não há som, e a conexão está voltando
    // (spec §2.5). A qualidade seria a do instante antes da queda.
    const caido = Boolean(snapshot.link) && snapshot.link !== "Online";
    if (faixa.hasAttribute("data-caido") !== caido) faixa.toggleAttribute("data-caido", caido);
    if (caido || abertura?.rodape) {
      const frase = caido ? PALAVRAS.reconectando : abertura.rodape;
      porAQuem(`frase:${frase}`, frase);
    } else if (snapshot.qualidade?.aviso) {
      // A qualidade é a do painel da chamada do desktop (`painel-chamada.js`,
      // `origemDaChamada`): o aviso de qualidade do quadro a faz instável, e
      // a barra diz «Conexão fraca», como no protótipo.
      porAQuem("q:instavel", h("span", { class: "voz-qualidade", dataset: { qualidade: "instavel" } }, PALAVRAS.conexaoFraca("")));
    } else {
      const detalhe = detalheDaSala(aqui, snapshot, null);
      porAQuem(`d:${detalhe}`, detalhe);
    }
    desenharSair(aqui.name);

    mutado = !!snapshot.muted;
    desenharMudo();
    // Você sendo ouvido: o microfone verde (o fósforo de quem fala), o que o
    // Discord não mostra no próprio botão.
    const euFalo = !mutado && aqui.people.some((p) => (p.is_self || p.id === snapshot.me) && p.speaking);
    if (mudo.hasAttribute("data-falando") !== euFalo) mudo.toggleAttribute("data-falando", euFalo);
    desenharSom(!!snapshot.total_isolation);
  });

  // A CHAMADA mora na coluna da conversa. Quando o desktop a abre (ao entrar
  // numa sala, pela faixa, ao começar uma transmissão), o celular mostra a aba
  // em que ela está, venha a abertura de onde vier.
  // ------------------------------------------------------------ a CHAMADA
  //
  // Ela cobre a sessão entre o topo e a faixa. A faixa fica onde estava, com o
  // MUDO no mesmo lugar, e a fileira da telemetria entra no lugar das abas, da
  // mesma altura.

  const vistaDaChamada = doDesktop("vista-chamada");

  // O cabeçalho da CHAMADA como o da sala do protótipo: o alto-falante antes
  // do nome, e embaixo a linha de estado, com quantos estão na chamada à
  // esquerda e o estado do enlace do desktop (`#chamada-enlace`) à direita.
  const barraDaChamada = vistaDaChamada.querySelector(".vista-chamada-barra");
  barraDaChamada.prepend(CELULAR.icone("altofalante", { classe: "cel-icone cel-chamada-icone" }));
  // **«Recolher» no alto da chamada aberta** (o protótipo, `renderChamada`):
  // a barra do pé dá lugar aos controles, e quem recolhe é este, como o
  // voltar do aparelho.
  // **A chamada aberta do protótipo** (2.0.7, fatia E; `renderChamada`): na
  // mesma fileira do «Recolher», à direita, o «Tela cheia» quando há imagem.
  // Ele aperta o TELA CHEIA do palco (`#palco-cheia`), com a palavra dele e a
  // mesma regra de quando aparece; o do palco sai de vista (`celular-ramal.css`
  // § 16).
  const cheiaDoPalco = doDesktop("palco-cheia");
  const palco = doDesktop("palco");
  const palavraDaCheia = h("span", {});
  const cheia = h("button", {
    id: "cel-chamada-cheia",
    class: "cel-chamada-cheia",
    type: "button",
    hidden: true,
    onclick: () => cheiaDoPalco?.click(),
  }, CELULAR.icone("cheia"), palavraDaCheia);
  const desenharACheia = () => {
    porOTexto(palavraDaCheia, cheiaDoPalco?.textContent.trim() ?? "");
    porOEscondido(cheia, !cheiaDoPalco || cheiaDoPalco.hidden || palco?.dataset.transmitindo !== "sim");
  };
  if (cheiaDoPalco) new MutationObserver(desenharACheia).observe(cheiaDoPalco, { attributes: true, attributeFilter: ["hidden"], childList: true, characterData: true, subtree: true });
  if (palco) new MutationObserver(desenharACheia).observe(palco, { attributes: true, attributeFilter: ["data-transmitindo"] });
  vistaDaChamada.prepend(h("div", { class: "cel-chamada-alto" }, h("button", {
    id: "cel-chamada-recolher",
    class: "cel-chamada-recolher",
    type: "button",
    onclick: () => fecharChamada(),
  }, CELULAR.icone("baixo"), PALAVRAS.recolher), cheia));
  desenharACheia();
  // Acima do nome da sala, o estado do enlace do desktop (`#chamada-enlace`,
  // «Conectado») e o servidor; embaixo, quantos participam e o que se
  // transmite (o protótipo: «4 participantes · bruna transmite»).
  const servidorDaChamada = h("span", { class: "cel-chamada-servidor" });
  const ondeDaChamada = h("p", { class: "cel-chamada-onde" });
  const enlace = doDesktop("chamada-enlace");
  if (enlace) ondeDaChamada.append(enlace);
  ondeDaChamada.append(servidorDaChamada);
  barraDaChamada.before(ondeDaChamada);
  const quantosNaChamada = h("span", { class: "cel-chamada-conta" });
  const estadoDaChamada = h("p", { class: "cel-chamada-estado" }, quantosNaChamada);
  barraDaChamada.after(estadoDaChamada);
  // Os títulos da grade («Trocar de tela» e «Na sala») vêm do CSS: a grade é
  // do desktop e é repovoada a cada quadro (`desenharCartoes`), e um nó a
  // mais dentro dela sairia na volta seguinte.
  vistaDaChamada.style.setProperty("--cel-titulo-na-sala", JSON.stringify(PALAVRAS.naSalaTitulo));
  vistaDaChamada.style.setProperty("--cel-titulo-trocar", JSON.stringify(PALAVRAS.trocarDeTela));

  // **O som da tela numa folha** (o protótipo, `folhas.js`, `somTela`): no
  // lugar do Silenciar e do volume soltos no palco, um «Som da tela» ao lado
  // do «Parar de assistir», que abre a folha com os dois
  // (`celular-trilho.js`, que aperta os do palco).
  const controlesDoPalco = doDesktop("palco-controles");
  if (controlesDoPalco) {
    controlesDoPalco.prepend(h("button", {
      id: "cel-som-da-tela",
      class: "chamada-palco-acao cel-som-da-tela",
      type: "button",
      "aria-haspopup": "dialog",
      onclick: (evento) => CELULAR.ajudante("abrirFolhaDaChamada")?.("som-da-tela", evento.currentTarget),
    }, CELULAR.icone("altofalante"), PALAVRAS.somDaTela));
  }

  // **A queda no pé, presa em cima da barra** (o protótipo, `queda`): a faixa
  // do desktop (`#bateria`) entra na coluna da sessão logo antes da barra «Sua
  // chamada», como a do microfone cortado, e empurra a conversa em vez de
  // cobrir o campo de escrever.
  const queda = doDesktop("bateria");
  if (queda) faixa.before(queda);
  const vistaAberta = () => !vistaDaChamada.hidden;
  let nomeDaSala = "";
  function desenharChamada() {
    const aberta = vistaAberta();
    if (sessao.hasAttribute("data-chamada") !== aberta) sessao.toggleAttribute("data-chamada", aberta);
    porOEscondido(quem, aberta);
    porOEscondido(recolher, !aberta);
    porOTexto(dica, chamadaLa
      ? PALAVRAS.abrirChamadaEm(chamadaLa.na_sala_de_voz, nomeDaSessao(chamadaLa))
      : aberta ? PALAVRAS.recolherChamada : PALAVRAS.abrirChamada(nomeDaSala));
  }
  // **As iniciais do cartão da chamada como desenho**: o nome acessível do
  // cartão é «Lia, ouvindo», e as letras soltas («LI») antes do nome não estão
  // nele (WCAG 2.5.3, achado do axe com a chamada aberta, igual na base). O
  // desktop já guarda as iniciais em `data-iniciais-do-avatar`; o texto sai do
  // quadrado, e o CSS as desenha (`celular-ramal.css` § 13).
  const tirarAsLetras = () => {
    for (const avatar of vistaDaChamada.querySelectorAll(".chamada-avatar")) {
      for (const no of [...avatar.childNodes]) if (no.nodeType === Node.TEXT_NODE) no.remove();
    }
  };
  new MutationObserver(tirarAsLetras).observe(vistaDaChamada, { childList: true, subtree: true, characterData: true });
  tirarAsLetras();

  // A CHAMADA aberta é uma entrada no voltar do aparelho: o voltar a recolhe.
  let sairDoVoltar = null;
  new MutationObserver(() => {
    if (vistaAberta()) {
      abrirAba("conversa");
      sairDoVoltar ??= CELULAR.ajudante("empilhar")(() => {
        sairDoVoltar = null;
        fecharChamada();
      });
    } else {
      sairDoVoltar?.();
      sairDoVoltar = null;
    }
    desenharChamada();
  }).observe(vistaDaChamada, { attributes: true, attributeFilter: ["hidden"] });

  CASCA.depoisDeDesenhar.push((snapshot) => {
    const aqui = (snapshot.voice_rooms ?? []).find((s) => s.occupied_by_us);
    nomeDaSala = aqui?.name ?? "";
    // «4 participantes · bruna transmite» (ou «3 telas», ou «sem transmissão»).
    const telas = aqui ? (snapshot.transmissoes ?? []) : [];
    const deQuem = telas.length === 1 ? aqui.people.find((p) => p.id === telas[0].de)?.nickname : null;
    const transmissao = deQuem ? PALAVRAS.transmite(deQuem)
      : telas.length > 1 ? PALAVRAS.telas(telas.length) : telas.length === 0 ? PALAVRAS.semTransmissao : "";
    porOTexto(quantosNaChamada, aqui ? PALAVRAS.detalhe([PALAVRAS.participantes(aqui.people.length), transmissao]) : "");
    porOTexto(servidorDaChamada, snapshot.server ?? "");
    desenharACheia();
    desenharChamada();
  });

  // Um toque num cartão da grade abre a folha da pessoa, como na aba PESSOAS:
  // o volume dela mora lá, e não nas dez celas do cartão do desktop.
  doDesktop("chamada-grade").addEventListener("click", (evento) => {
    if (evento.target.closest("button, a, input")) return;
    const cartao = evento.target.closest("li[data-pessoa]");
    if (cartao) CELULAR.ajudante("abrirPessoa")?.(cartao.getAttribute("data-pessoa"));
  });

  CELULAR.registrar("abrirAba", abrirAba);
})();
