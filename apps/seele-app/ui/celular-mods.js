// Ramal. Os controles de pacote continuam na tela de gestão original.
// Manter a identidade do pacote, os avisos e a permissão de cada ação.
"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h, icone } = CELULAR;
  const F = FRASES_DO_CELULAR.ferramentas;
  const painel = document.getElementById("painel-mods");
  const lista = document.getElementById("lista-mods");
  const abas = painel.querySelector(".mods-tiras");
  const instalados = document.getElementById("mods-painel-instalados");
  const guia = h("details", { class: "cel-mod-guia" },
    h("summary", {}, icone("ajuda"), h("span", {}, F.guia, h("small", { text: F.detalheGuia })), icone("seta")),
    h("p", { text: F.resumo }),
    h("p", { class: "cel-mod-alerta", text: F.avisoGuia }),
    h("h3", { class: "cel-mod-secao", text: F.guiaRotulo }));
  for (const [nome, detalhe, explicacao, antes, com] of F.partes) {
    guia.append(h("details", { class: "cel-mod-parte", dataset: { parte: nome } },
      h("summary", {}, h("span", {}, nome, h("small", { text: detalhe })), icone("seta")),
      h("p", { class: "cel-mod-assunto", text: detalhe }),
      h("h3", { class: "cel-mod-secao", text: F.guiaDepois }),
      h("p", { text: explicacao }),
      h("h3", { class: "cel-mod-secao", text: F.guiaAntes }),
      h("div", { class: "cel-mod-par" },
        h("div", {}, h("strong", { text: F.antes }), antes),
        h("div", {}, h("strong", { text: F.exemplo }), com))));
  }
  instalados.append(h("h3", { class: "cel-mod-secao", text: F.autores }), guia);
  const titulo = document.querySelector("#server-titulo");
  const contexto = painel.closest(".server-corpo").querySelector(".cel-lugar-escopo");
  const nomeOriginal = contexto.textContent;
  const origem = document.getElementById("canais-servidor-nome");
  const nota = document.getElementById("mods-sem-hospedar");
  // O aviso continua sendo decidido pelo papel no servidor, mesmo à distância.
  lista.before(nota);
  instalados.querySelector(".server-bloco-nome").textContent = F.instalados;
  abas.before(h("h3", { class: "cel-mod-mais", text: F.mais }));
  const camada = painel.closest("#tela-server");
  const rolavel = painel.closest(".server-painel");
  const voltar = camada.querySelector(".cel-ajustes-voltar");
  const nomeVoltar = voltar.getAttribute("aria-label");
  const passos = [];

  // Uma folha por vez. Os detalhes nativos conservam o estado e a gestão
  // mantém os mesmos comandos. Botão e gesto de voltar andam um nível.
  function recuar() {
    const passo = passos.at(-1);
    if (!passo) return false;
    passo.folha.open = false;
    desenharLeitura();
    passo.folha.querySelector("summary").focus({ preventScroll: true });
    rolavel.scrollTop = passo.rolagem;
    return true;
  }
  CELULAR.registrar("voltarNoMod", recuar);
  function desenharLeitura() {
    const ativa = !camada.hidden && camada.dataset.celPagina === "secao" && !painel.hidden && !instalados.hidden;
    const pacote = lista.querySelector(".cel-mod-pacote[open]");
    const parte = guia.querySelector(".cel-mod-parte[open]");
    const pilha = !ativa ? [] : guia.open ? [guia, parte].filter(Boolean) : pacote ? [pacote] : [];
    if (!ativa) {
      for (const aberta of instalados.querySelectorAll(".cel-mod-parte[open], .cel-mod-guia[open], .cel-mod-pacote[open]")) aberta.open = false;
    }
    while (passos.length > pilha.length) passos.pop().retirar();
    const entrou = pilha.length > passos.length;
    for (const [i, folha] of pilha.entries()) {
      // Um redesenho dos pacotes pode substituir o nó sem mudar de página.
      if (passos[i]) passos[i].folha = folha;
      else passos.push({ folha, rolagem: rolavel.scrollTop, retirar: CELULAR.ajudante("empilhar")(recuar) });
    }
    const folha = pilha.at(-1);
    const pagina = !folha ? null : folha === guia ? "guia" : folha === parte ? "parte" : "pacote";
    if (pagina) painel.dataset.leitura = pagina;
    else delete painel.dataset.leitura;
    const pai = pagina === "parte" ? F.guia : F.titulo;
    voltar.setAttribute("aria-label", pagina ? F.voltarPara(pai) : nomeVoltar);
    if (painel.hidden) {
      porOTexto(contexto, nomeOriginal);
      return;
    }
    const autor = pagina === "parte" || pagina === "guia";
    porOTexto(contexto, autor ? F.leitura(pagina === "parte" ? F.guia : F.titulo) : F.aba(origem.textContent));
    porOTexto(titulo, folha === guia ? F.guia : folha?.dataset.parte ?? folha?.dataset.pacote ?? F.titulo);
    if (entrou) {
      rolavel.scrollTop = 0;
      voltar.focus({ preventScroll: true });
    }
  }
  const leitura = new MutationObserver(desenharLeitura);
  leitura.observe(camada, { attributes: true, attributeFilter: ["hidden", "data-cel-pagina"] });
  leitura.observe(painel, { attributes: true, attributeFilter: ["hidden"] });
  leitura.observe(instalados, { attributes: true, attributeFilter: ["hidden"] });
  for (const secao of [lista, guia]) leitura.observe(secao, { attributes: true, attributeFilter: ["open"], subtree: true });
  leitura.observe(origem, { childList: true });

  abas.addEventListener("click", evento => {
    if (evento.target.closest("button")) rolavel.scrollTop = 0;
  });

  // A fase vem do carregador. Uma versão faltante ou recusada não se
  // confunde com o pacote que declara outra plataforma no manifesto.
  function plataforma(id) {
    const estado = estadoDosMods.get(id);
    if (!modsExigidos.has(id) || estado?.fase !== "so-noutra-plataforma") return null;
    return estado.detalhe === F.peloApp ? F.abrirNoApp : F.abrirNoNavegador;
  }

  let alvo = null;
  function linhas(removidas) {
    const expandidas = new Set();
    for (const antiga of removidas) {
      const aberta = antiga.querySelector?.(".cel-mod-pacote[open]");
      if (aberta) expandidas.add(aberta.dataset.pacote);
    }
    const vazio = lista.querySelector(".server-dispositivos-vazio");
    if (vazio && vazio.textContent === F.vazioOriginal) porOTexto(vazio, F.semPacotes);
    for (const item of lista.children) {
      const acoes = [...item.children].find(filho => filho.matches(".mods-linha-gestao"));
      if (!acoes) continue;
      const id = acoes.querySelector(".mods-id").textContent;
      const motivo = plataforma(id);
      const resumo = motivo ? (motivo === F.abrirNoApp ? F.pc : F.fora)
        : (acoes.querySelector(".mods-recusado") ?? acoes.querySelector(".mods-exigido") ??
          acoes.querySelector(".mods-estado") ?? acoes.querySelector(".mods-versao"))?.textContent;
      const ficha = h("details", { class: "cel-mod-pacote", dataset: { pacote: id },
        open: expandidas.has(id) || id === alvo },
        h("summary", {}, icone(motivo ? "tela" : "mod"),
          h("span", {}, id, h("small", { text: resumo || F.detalhe })), icone("seta")), acoes);
      if (motivo) ficha.append(h("p", { class: "cel-mod-motivo", text: motivo }));
      item.prepend(ficha);
      if (id === alvo) alvo = null;
    }
  }
  new MutationObserver(mudancas => {
    linhas(mudancas.flatMap(m => [...m.removedNodes]));
    desenharLeitura();
  }).observe(lista, { childList: true });
  const avisos = h("div", { class: "cel-mod-ausente", hidden: true });
  document.querySelector(".cel-ferramentas").after(avisos);
  const ferramenta = document.getElementById("cel-ferramenta-mods");
  function mostrarPacote(id) {
    alvo = id;
    ferramenta.click();
    document.getElementById("mods-aba-instalados").click();
  }
  function incompatibilidades() {
    const linhas = [];
    for (const id of modsExigidos.keys()) {
      const motivo = plataforma(id);
      if (!motivo) continue;
      linhas.push(h("button", { type: "button", onclick: () => mostrarPacote(id) },
        icone("tela"), h("span", {}, id, h("small", { text: motivo === F.abrirNoApp ? F.pc : F.fora })), icone("seta")));
    }
    avisos.hidden = !linhas.length || ferramenta.hidden;
    avisos.replaceChildren(...linhas);
  }
  // O carregador avisa a fase antes de concluir a lista de exigidos no
  // mesmo turno. Ler depois da troca evita tanto a ausência quanto a sobra.
  let agendada = false;
  globalThis.addEventListener("seele-mods-estado", () => {
    if (agendada) return;
    agendada = true;
    queueMicrotask(() => {
      agendada = false;
      incompatibilidades();
    });
  });
  new MutationObserver(incompatibilidades).observe(ferramenta, { attributes: true, attributeFilter: ["hidden"] });

  // Os avisos de alcance, origem, versão e integridade do aceite ficam à
  // vista. Somente a disposição das linhas e o título são próprios do telefone.
  const aceite = document.getElementById("mods-aceite");
  new MutationObserver(() => {
    if (!aceite.hidden) document.getElementById("mods-titulo").textContent = F.convite;
  }).observe(aceite, { attributes: true, attributeFilter: ["hidden"] });
})();
