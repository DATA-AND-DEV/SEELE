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
  // O ícone de cada aba, em desenho (24 × 24, traço de 1,7): é o do Cel-*.dc. A
  // aba continua com o nome escrito, e o ícone é decoração.
  const SVG_NS = "http://www.w3.org/2000/svg";
  const ICONES = {
    servidor: [["rect", { x: 4, y: 4, width: 16, height: 6, rx: 2 }], ["rect", { x: 4, y: 14, width: 16, height: 6, rx: 2 }]],
    conversa: [["path", { d: "M4,5h16v11H9l-5,4z" }]],
    pessoas: [["circle", { cx: 9, cy: 8, r: 3 }], ["path", { d: "M3,20c.8-3,3.2-5,6-5s5.2,2,6,5M16,5a3,3,0,0,1,0,6M18,15c1.6.8,2.6,2.6,3,5" }]],
    ajustes: [["path", { d: "M4,6h10M18,6h2M4,12h4M12,12h8M4,18h12" }], ["circle", { cx: 16, cy: 6, r: 2 }], ["circle", { cx: 10, cy: 12, r: 2 }], ["circle", { cx: 18, cy: 18, r: 2 }]],
  };
  function iconeDaAba(aba) {
    const desenho = document.createElementNS(SVG_NS, "svg");
    desenho.setAttribute("class", "cel-aba-icone");
    desenho.setAttribute("viewBox", "0 0 24 24");
    desenho.setAttribute("aria-hidden", "true");
    for (const [tag, atributos] of ICONES[aba]) {
      const forma = document.createElementNS(SVG_NS, tag);
      for (const [atributo, valor] of Object.entries(atributos)) forma.setAttribute(atributo, String(valor));
      desenho.append(forma);
    }
    return desenho;
  }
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

  // ------------------------------------------------------- a faixa de voz

  const nome = h("span", { class: "voz-sala-nome" });
  const conta = h("span", { class: "voz-sala-conta" });
  const quem = h("span", { class: "voz-sala-quem" });
  // Um toque na faixa abre a CHAMADA, que mora na coluna da conversa; dentro
  // dela, a mesma faixa, no mesmo lugar, diz RECOLHER e a fecha.
  const dentroDaSala = h("span", { class: "voz-sala-cabeca" }, nome, conta);
  // Com a letra do nome da sala, para a faixa não mudar de altura ao trocar.
  const recolher = h("span", { class: "voz-sala-cabeca voz-sala-nome", hidden: true }, glifo("aberto"), ` ${PALAVRAS.recolher}`);
  // **A chamada noutro servidor** (Interface 2.0): com a voz numa sala de outra
  // sessão, a faixa continua à vista e diz a sala e o servidor. O toque e o
  // SAIR apertam os do painel da chamada do desktop (`painel-chamada.js`), que
  // levam até lá (troca a vista e abre a chamada) e saem da sala de lá pelo
  // carimbo dela; o MUDO e o SOM são da máquina inteira. `null` fora disso.
  let chamadaLa = null;
  const sala = h("button", {
    class: "voz-sala",
    type: "button",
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
  }, dentroDaSala, recolher, quem);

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
  }, glifo("sair"), PALAVRAS.sair);
  const surdo = h("button", {
    id: "voz-surdo",
    class: "voz-nucleo",
    type: "button",
    onclick: () => doDesktop("botao-surdo").click(),
  });
  const mudo = h("button", {
    id: "voz-mudo",
    class: "voz-nucleo",
    type: "button",
    // No SEGURAR o toque não alterna nada: quem fala é o dedo parado em cima.
    onclick: () => {
      if (!modoSegurar) doDesktop("botao-mudo").click();
    },
  });

  const faixa = h("section", { id: "voz", class: "voz-celular", hidden: true },
    sala, h("div", { class: "voz-controles" }, sair, surdo, mudo));

  sessao.append(faixa, abas);
  abrirAba("conversa");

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
      mudo.setAttribute("aria-label", PALAVRAS.segurarParaFalar);
      mudo.replaceChildren(glifoComEstado("microfone", !segurando), segurando ? PALAVRAS.noAr : PALAVRAS.segure);
    } else {
      delete mudo.dataset.modo;
      mudo.setAttribute("aria-pressed", String(mutado));
      mudo.setAttribute("aria-label", mutado ? PALAVRAS.micFechado : PALAVRAS.micAberto);
      mudo.replaceChildren(glifoComEstado("microfone", mutado), mutado ? PALAVRAS.mudo : PALAVRAS.mic);
    }
  }

  // Um controle só troca de glifo e de palavra quando o estado dele muda: o
  // snapshot chega a cada 500 ms, e redesenhar o mesmo SVG a cada vez é
  // trabalho e é ruído para o leitor de tela.
  const estadoDe = new Map();
  function desenharControle(botao, ligado, glifoDele, palavras, rotulos) {
    if (estadoDe.get(botao) === ligado) return;
    estadoDe.set(botao, ligado);
    botao.setAttribute("aria-pressed", String(ligado));
    botao.setAttribute("aria-label", ligado ? rotulos[1] : rotulos[0]);
    botao.replaceChildren(glifoComEstado(glifoDele, ligado), ligado ? palavras[1] : palavras[0]);
  }

  CASCA.depoisDeDesenhar.push((snapshot) => {
    const aqui = (snapshot.voice_rooms ?? []).find((s) => s.occupied_by_us);
    // Fora de sala, com o enlace caído ou fora do PushToTalk, ninguém segura.
    // O `link` é o `LinkState` de `seele-ffi`: "Online", ou a bateria interna
    // (`{ InternalBattery: {…} }`) quando cai — como a CHAMADA do desktop lê.
    const segurarAgora = snapshot.voice_mode === "PushToTalk";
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
      porOTexto(quem, servidor);
      if (faixa.hasAttribute("data-caido")) faixa.removeAttribute("data-caido");
      mutado = !!snapshot.muted;
      desenharMudo();
      desenharControle(surdo, !!snapshot.total_isolation, "fone", [PALAVRAS.som, PALAVRAS.surdo],
        [PALAVRAS.somLigado, PALAVRAS.somDesligado]);
      return;
    }
    if (!aqui) return;
    porOAtributo(faixa, "aria-label", PALAVRAS.salaDeVoz(aqui.name));
    porOTexto(nome, aqui.name);
    porOTexto(conta, `${aqui.people.length}/${aqui.limit}`);

    // Enquanto o áudio abre, ou quando ele não abriu, a faixa diz isso no lugar
    // de quem fala, com a palavra do rodapé do desktop (matriz, B-F08c).
    const abertura = ABERTURA_DO_AUDIO[snapshot.abertura_do_audio];
    const falando = aqui.people.find((p) => p.speaking && !p.is_self);
    const sinal = PALAVRAS.sinal(snapshot.telemetry?.signal ?? 0);
    // Com o enlace caído, antes de tudo: não há som, e a conexão está voltando
    // (spec §2.5). Quem fala e o sinal seriam do instante antes da queda.
    const caido = Boolean(snapshot.link) && snapshot.link !== "Online";
    if (faixa.hasAttribute("data-caido") !== caido) faixa.toggleAttribute("data-caido", caido);
    porOTexto(quem, caido ? PALAVRAS.reconectando : abertura?.rodape
      ?? (falando ? `${PALAVRAS.fala(apelidoApresentado(falando.id, falando.nickname))} · ${sinal}` : `${PALAVRAS.naSala(aqui.people.length)} · ${sinal}`));

    mutado = !!snapshot.muted;
    desenharMudo();
    desenharControle(surdo, !!snapshot.total_isolation, "fone", [PALAVRAS.som, PALAVRAS.surdo],
      [PALAVRAS.somLigado, PALAVRAS.somDesligado]);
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
  const vistaAberta = () => !vistaDaChamada.hidden;
  let nomeDaSala = "";
  function desenharChamada() {
    const aberta = vistaAberta();
    if (sessao.hasAttribute("data-chamada") !== aberta) sessao.toggleAttribute("data-chamada", aberta);
    porOEscondido(dentroDaSala, aberta);
    porOEscondido(recolher, !aberta);
    porOAtributo(sala, "aria-label", chamadaLa
      ? PALAVRAS.abrirChamadaEm(chamadaLa.na_sala_de_voz, nomeDaSessao(chamadaLa))
      : aberta ? PALAVRAS.recolherChamada : PALAVRAS.abrirChamada(nomeDaSala));
  }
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
    nomeDaSala = (snapshot.voice_rooms ?? []).find((s) => s.occupied_by_us)?.name ?? "";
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
