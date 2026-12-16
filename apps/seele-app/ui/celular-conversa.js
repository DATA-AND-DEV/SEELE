// SEELE — a aba CONVERSA do celular (F8).
//
// Spec: docs/superpowers/specs/2026-10-09-0.16-celular-design.md, §2.2.
//
// A conversa é a do desktop: a lista, a busca, o compositor, os anexos e o
// envio são os do tela-sessao.js. O celular muda o que a mão muda:
//
// - o Return quebra a fileira, e só o ENVIAR envia: o teclado do aparelho não
//   tem Shift+Enter (P8, `CASCA.enterEnvia`);
// - as ações sobre uma mensagem (responder, editar, remover) saem do lado da
//   hora e vão para a folha dela, aberta por um toque;
// - o clipe abre a folha ANEXAR (o `+` até a 2.0.6);
// - o nome do canal é texto: renomear é pelo SEELE no computador.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  const { h } = CELULAR;
  const doDesktop = (id) => document.getElementById(id);

  // As frases são do `frases.js` (P10): o `tests/celular.rs` confere que este
  // arquivo não escreve nenhuma.
  const PALAVRAS = FRASES_DO_CELULAR.conversa;

  CASCA.enterEnvia = false;
  acompanharLeituraDaConversa();

  // ----------------------------------------------------------- o compositor

  const campo = doDesktop("campo-mensagem");
  const anexar = h("button", {
    class: "cel-anexar",
    type: "button",
    "aria-label": PALAVRAS.anexar,
    onclick: () => CELULAR.ajudante("folhaDeAnexar")(() => doDesktop("botao-anexar").click()),
  }, CELULAR.icone("clipe"));
  doDesktop("form-mensagem").prepend(anexar);
  // O ENVIAR com o avião de papel do protótipo; a seta do desktop fica no
  // botão, escondida (`celular-sessao.css`).
  doDesktop("botao-enviar").append(CELULAR.icone("enviar"));

  // O texto de exemplo do desktop promete que o Enter envia. Um MOD pode
  // escrever o dele no mesmo campo (a região `compositor`), e esse fica.
  const EXEMPLO_DO_DESKTOP = campo.placeholder;

  // O visor é criado no primeiro toque e reaproveitado nas imagens seguintes.
  doDesktop("lista-mensagens").addEventListener("click", evento => {
    if (!evento.target.closest("[data-anexo-ampliar]")) return;
    const visor = doDesktop("visualizador");
    if (!visor || visor.querySelector(".cel-dica-imagem")) return;
    visor.append(h("small", { class: "cel-dica-imagem", text: FRASES_DO_CELULAR.ferramentas.imagem }));
  });

  // A sugestão continua sendo uma opção do mesmo listbox. Sem copiar a
  // imagem do perfil nem guardar participantes entre sessões.
  const opcoes = doDesktop("mencoes-lista");
  // Com teclado externo e fonte ampliada a lista rola sozinha. As setas
  // e a escolha usam a mesma seleção do campo de escrever.
  opcoes.tabIndex = 0;
  opcoes.addEventListener("keydown", (evento) => {
    if (evento.key === "Tab" || !teclaNasMencoes(evento)) return;
    evento.preventDefault();
    evento.stopPropagation();
    if (evento.key === "Escape") doDesktop("campo-mensagem").focus();
  });
  opcoes.addEventListener("blur", (evento) => {
    if (evento.relatedTarget !== doDesktop("campo-mensagem")) fecharAsMencoes();
  });
  new MutationObserver(() => {
    const atual = opcoes.querySelector('[aria-selected="true"]');
    if (atual) opcoes.setAttribute("aria-activedescendant", atual.id);
    else opcoes.removeAttribute("aria-activedescendant");
    if (opcoes.hidden || !mencoesAbertas) return;
    for (const opcao of opcoes.children) {
      const pessoa = mencoesAbertas.pessoas[Number(opcao.dataset.mencao)];
      if (!pessoa || opcao.querySelector(".cel-mencao-avatar")) continue;
      const avatar = h("span", { class: "cel-mencao-avatar", "aria-hidden": "true" });
      vestirAvatar(avatar, pessoa.id, iniciaisDoApelido(pessoa.base));
      const nomes = h("span", { class: "cel-mencao-nomes" }, ...opcao.children);
      const sala = !pessoa.fora && desenhado?.voice_rooms?.find(s =>
        s.people.some(p => p.id === pessoa.id));
      if (sala) nomes.append(h("small", { text: PALAVRAS.salaDe(sala.name) }));
      opcao.replaceChildren(avatar, nomes);
    }
    atual?.scrollIntoView({ block: "nearest" });
  }).observe(opcoes, { childList: true });

  const arquivo = doDesktop("anexo-pendente");
  arquivo.querySelector(".anexo-linha").prepend(CELULAR.icone("clipe"));
  const tirar = doDesktop("anexo-tirar");
  tirar.setAttribute("aria-label", PALAVRAS.tirarAnexo);
  tirar.replaceChildren(CELULAR.icone("fechar"));
  // No celular o Enter pula uma linha. A informação de tamanho continua a
  // cargo do formatador da conversa, inclusive durante um envio em andamento.
  new MutationObserver(() => {
    if (!arquivo.hidden && anexoPendente && doDesktop("anexo-barra").hidden) {
      doDesktop("anexo-tamanho").textContent = PALAVRAS.paraEnviar(emBytes(anexoPendente.tamanho));
    }
  }).observe(arquivo, { attributes: true, attributeFilter: ["hidden"] });

  // Busca não-modal no pé da conversa: as setas, os realces e o contador
  // ainda são os da busca compartilhada. O trecho é texto, nunca HTML.
  const busca = doDesktop("form-busca");
  const canal = h("small");
  const trecho = h("p", { class: "cel-busca-trecho", role: "status" });
  const titulo = h("div", { class: "cel-busca-titulo" }, canal, h("strong", { text: PALAVRAS.buscar }));
  busca.prepend(titulo, h("label", { for: "campo-busca", text: PALAVRAS.termo }));
  busca.append(trecho);
  busca.setAttribute("role", "search");
  busca.setAttribute("aria-label", PALAVRAS.buscar);
  const fecharBusca = doDesktop("busca-fechar");
  fecharBusca.replaceChildren(CELULAR.icone("fechar"), h("span", { text: FRASES_DO_CELULAR.folhas.fechar }));
  let sairDaBusca;
  new MutationObserver(() => {
    if (busca.hidden) {
      trecho.replaceChildren();
      sairDaBusca?.();
      sairDaBusca = null;
      return;
    }
    canal.textContent = PALAVRAS.canal(doDesktop("linha-nome").textContent);
    sairDaBusca ??= CELULAR.ajudante("empilhar")(() => {
      sairDaBusca = null;
      fecharBusca.click();
    });
  }).observe(busca, { attributes: true, attributeFilter: ["hidden"] });
  new MutationObserver(() => {
    if (busca.hidden) return;
    const marca = doDesktop("lista-mensagens").querySelector(".realce-atual");
    const corpo = marca?.closest(".corpo");
    trecho.replaceChildren();
    if (!corpo) return;
    const antes = document.createRange();
    antes.selectNodeContents(corpo);
    antes.setEndBefore(marca);
    const pos = antes.toString().length;
    const valor = corpo.textContent;
    const fim = pos + marca.textContent.length;
    trecho.append(pos > 42 ? "…" : "", valor.slice(Math.max(0, pos - 42), pos),
      h("mark", { text: marca.textContent }), valor.slice(fim, fim + 68), fim + 68 < valor.length ? "…" : "");
  }).observe(doDesktop("busca-contador"), { childList: true });

  // ------------------------------------------------- a folha da mensagem

  doDesktop("lista-mensagens").addEventListener("click", (evento) => {
    // Um link abre o link, e um botão faz o que é dele: só o toque no corpo
    // da mensagem abre a folha.
    if (evento.target.closest("a, button, input, summary, canvas, img")) return;
    const item = evento.target.closest("li.mensagem");
    if (!item) return;
    const indice = Number(item.getAttribute("data-mensagem"));
    const mensagem = mensagens[indice];
    const texto = mensagem?.body ?? item.querySelector(".corpo")?.textContent ?? "";
    const id = mensagem?.id;
    CELULAR.ajudante("folhaDaMensagem")({
      autor: item.querySelector(".mensagem-autor")?.textContent ?? apelidoApresentado(mensagem?.author, mensagem?.author_nickname ?? ""),
      hora: item.querySelector(".mensagem-hora")?.textContent ?? "",
      texto,
      propria: item.classList.contains("propria"),
      podeRemoverDosOutros: podeRemoverMensagem,
      // O REMOVER pelo id da mensagem, na hora do toque. A lista é reconciliada
      // pelo id (lote R63 da F5), e o botão é o mesmo nó de um quadro ao
      // seguinte; mas a mensagem pode ter saído da conversa enquanto a folha
      // estava aberta, e aí não há o que apertar.
      remover: () => doDesktop("lista-mensagens").querySelector(`button[data-moderar-mensagem="${id}"]`)?.click(),
      // RESPONDER e EDITAR (a mesa de texto da 1.0) pelos mesmos botões do
      // desktop, que a folha esconde da fileira e deixa no documento: quem
      // decide se há o que oferecer é o tela-sessao.js (`botaoDeResponder`,
      // `botaoDeEditar`), e uma mensagem sem o botão não ganha a ação.
      responder: item.querySelector("button[data-responder]") ? () => item.querySelector("button[data-responder]")?.click() : null,
      editar: item.querySelector("button[data-editar]") ? () => item.querySelector("button[data-editar]")?.click() : null,
    });
  });

  // A confirmação só veste a folha de mensagem enquanto o diálogo
  // compartilhado estiver aberto para a mensagem selecionada.
  const confirmacao = doDesktop("moderar");
  doDesktop("lista-mensagens").addEventListener("click", evento => {
    if (evento.target.closest("[data-moderar-mensagem]") && !confirmacao.hidden) {
      confirmacao.dataset.celMensagem = "sim";
    }
  });
  new MutationObserver(() => {
    if (confirmacao.hidden) delete confirmacao.dataset.celMensagem;
  }).observe(confirmacao, { attributes: true, attributeFilter: ["hidden"] });

  // ------------------------------------------------------ o nome do canal
  //
  // Quem administra renomeia pelo nome, como no computador: o ouvinte é o do
  // desktop (design-celular, 05/12).

  let exemploDoCelular = null;
  CASCA.depoisDeDesenhar.push(() => {
    if (campo.placeholder !== EXEMPLO_DO_DESKTOP && campo.placeholder !== exemploDoCelular) return;
    exemploDoCelular = PALAVRAS.escrever(doDesktop("linha-nome").textContent);
    // Depois de cada quadro, e o canal quase nunca mudou: só o que mudou.
    if (campo.placeholder !== exemploDoCelular) campo.placeholder = exemploDoCelular;
  });
})();
