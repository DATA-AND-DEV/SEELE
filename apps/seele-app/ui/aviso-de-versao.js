// SEELE — o aviso de versão nova (2.0.9; emenda ao ADR 0026).
//
// O app pergunta sozinho, ao abrir, se há versão nova, e só pergunta: quem
// decide quando, para onde e o que lembrar é o Rust (`novidade_ao_abrir`).
// Aqui se mostra o que ele responde:
//
// - na entrada, acima de «Meus servidores», um aviso com a versão, ATUALIZAR,
//   VER O QUE MUDOU e fechar;
// - em Ajustes, um ponto na coluna e o selo «Nova» na seção, até atualizar;
// - na seção «Atualizar o app», o ajuste que desliga a procura.
//
// **Nada aqui baixa nem instala.** ATUALIZAR leva à seção de sempre, que
// procura de novo e mostra o botão de instalar: um caminho só.
//
// Sem rede, ou com qualquer falha, a resposta é a de quem não sabe de nada, e
// nada aparece. Só no app do computador: na página não há o que atualizar, e no
// celular `ramal.js` não monta a moldura em que isto mora.

"use strict";

(() => {
  if (typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI) return;
  const entrada = $("tela-boot");
  const coluna = entrada?.querySelector(".boot-esq");
  if (!coluna || !document.querySelector(".ramal-coluna")) return;

  const F = FRASES_DO_AVISO_DE_VERSAO;
  const DEPOIS_DE_ABRIR_MS = 5000;
  const DE_HORA_EM_HORA_MS = 60 * 60 * 1000;
  const REVER_O_AVISO_MS = 5000;

  /** O que o Rust sabe da versão nova: `{ versao, instalada, aviso_fechado }`, ou `null`. */
  let novidade = null;
  /** A versão cujo aviso foi fechado nesta janela: vale antes de o disco responder. */
  let fechadaAqui = null;
  const fechado = () => novidade.aviso_fechado || novidade.versao === fechadaAqui;

  // ------------------------------------------------------------- o aviso

  const aviso = elemento("section", "aviso-versao");
  aviso.id = "aviso-versao";
  aviso.hidden = true;
  aviso.setAttribute("aria-labelledby", "aviso-versao-titulo");
  const titulo = elemento("h2", "aviso-versao-titulo");
  titulo.id = "aviso-versao-titulo";
  const linha = elemento("p", "aviso-versao-linha", F.linha);
  const texto = elemento("div", "aviso-versao-texto");
  texto.append(titulo, linha);
  const botao = (classe, rotulo, aoClicar) => {
    const no = elemento("button", classe, rotulo);
    no.type = "button";
    no.addEventListener("click", aoClicar);
    return no;
  };
  const fechar = botao("aviso-versao-fechar", "✕", fecharOAviso);
  fechar.setAttribute("aria-label", F.fechar);
  fechar.title = F.fechar;
  aviso.append(texto, botao("aviso-versao-atualizar", F.atualizar, irAtualizar),
    botao("aviso-versao-mudou", F.verOQueMudou, verOQueMudou), fechar);
  coluna.prepend(aviso);

  /**
   * Se a pessoa está livre para um aviso: fora de chamada, sem servidor no ar
   * nesta máquina, e sem estar escrevendo na entrada, que desceria debaixo dos
   * dedos. Sem resposta do Rust não se sabe, e o aviso espera.
   */
  async function livre() {
    if (coluna.contains(document.activeElement) && document.activeElement.matches("input, textarea")) return false;
    if (origemDoPainel?.tipo === "aqui" || origemDoPainel?.tipo === "outra") return false;
    try {
      const [sessoes, meu] = await Promise.all([invoke("sessoes"), invoke("meu_servidor")]);
      return !meu && !(sessoes ?? []).some((s) => !s.encerrada && s.na_sala_de_voz);
    } catch (falha) {
      console.warn("o aviso de versão esperou:", falha);
      return false;
    }
  }

  /** O ponto nos dois botões de Ajustes e o selo na seção, com o nome lido. */
  function marcarOsAjustes() {
    for (const id of ["botao-server", "trilha-configuracoes"]) {
      const ajustes = $(id);
      if (!ajustes) continue;
      ajustes.toggleAttribute("data-versao-nova", Boolean(novidade));
      ajustes.setAttribute("aria-label", novidade ? F.marca : FRASES_DO_RAMAL.ajustes);
    }
    const secao = $("secao-atualizacao");
    const selo = secao.querySelector(".aviso-versao-selo");
    if (novidade && !selo) secao.append(elemento("span", "aviso-versao-selo", F.selo));
    else if (!novidade) selo?.remove();
  }

  let vez = 0;
  async function desenhar() {
    marcarOsAjustes();
    const minha = ++vez;
    const mostrar = Boolean(novidade) && !fechado() && (await livre());
    if (minha !== vez) return;
    // Trocar a frase só quando muda: o aviso não é anunciado de novo à toa.
    if (mostrar && titulo.textContent !== F.titulo(novidade.versao)) titulo.textContent = F.titulo(novidade.versao);
    // Quem está com o foco no aviso não o perde porque uma chamada começou.
    if (!mostrar && aviso.contains(document.activeElement) && novidade && !fechado()) return;
    porOEscondido(aviso, !mostrar);
  }

  async function perguntar(momento) {
    try {
      novidade = (await invoke("novidade_ao_abrir", { momento })) ?? null;
    } catch (falha) {
      console.warn("novidade_ao_abrir:", falha);
    }
    await desenhar();
  }

  async function fecharOAviso() {
    if (!novidade) return;
    const { versao } = novidade;
    fechadaAqui = versao;
    aviso.hidden = true;
    $("boas-vindas-titulo")?.focus({ preventScroll: true });
    try {
      await invoke("fechar_aviso_de_atualizacao", { versao });
    } catch (falha) {
      // Fechado nesta janela; na próxima abertura ele volta.
      console.warn("fechar_aviso_de_atualizacao:", falha);
    }
  }

  async function verOQueMudou() {
    if (!novidade) return;
    try {
      await invoke("ver_o_que_mudou", { versao: novidade.versao });
    } catch (falha) {
      console.warn("ver_o_que_mudou:", falha);
      anunciar(F.naoAbriu);
      linha.textContent = F.naoAbriu;
    }
  }

  /** A seção de sempre, com a versão procurada e o foco no botão de instalar. */
  async function irAtualizar() {
    // A seção é escolhida antes de os Ajustes terminarem de carregar: eles
    // abrem direto nela, sem piscar a do microfone.
    const abrindo = abrirServer("tela-boot");
    abrirSecao("secao-atualizacao");
    await abrindo;
    await mostrarAVersao();
  }

  // Quem chega à seção com uma versão nova conhecida, pelo aviso ou pelo selo,
  // encontra a versão já procurada, e não um botão para procurá-la de novo.
  async function mostrarAVersao() {
    if (!novidade || $("atualizacao-procurar").disabled) return;
    if (!atualizacaoAchada) await procurarAtualizacao();
    const instalar = $("atualizacao-instalar");
    if ($("painel-atualizacao").hidden || !instalar.checkVisibility()) return;
    instalar.scrollIntoView({ block: "nearest" });
    instalar.focus({ preventScroll: true });
  }

  // ------------------------------------------------------------ o ajuste

  const ajuste = elemento("div", "aviso-versao-ajuste");
  const caixa = elemento("input");
  caixa.type = "checkbox";
  caixa.id = "procurar-ao-abrir";
  caixa.setAttribute("aria-describedby", "procurar-ao-abrir-nota");
  const rotulo = elemento("label");
  rotulo.htmlFor = caixa.id;
  rotulo.append(caixa, elemento("span", null, F.ajuste));
  const nota = elemento("p", null, F.oQueVai);
  nota.id = "procurar-ao-abrir-nota";
  const recusa = elemento("p", "erro");
  recusa.setAttribute("role", "alert");
  recusa.hidden = true;
  ajuste.append(rotulo, nota, recusa);
  $("painel-atualizacao").querySelector(".server-bloco-corpo").prepend(ajuste);

  function desenharOAjuste({ ligado, canal_beta: canalBeta }) {
    caixa.checked = ligado;
    nota.textContent = canalBeta ? F.oQueVaiNaBeta : F.oQueVai;
  }

  async function lerOAjuste() {
    try {
      const lido = await invoke("procurar_atualizacao_ao_abrir", { procurar: null });
      ajuste.hidden = !lido;
      if (lido) desenharOAjuste(lido);
    } catch (falha) {
      ajuste.hidden = true;
      console.warn("procurar_atualizacao_ao_abrir:", falha);
    }
  }

  caixa.addEventListener("change", async () => {
    const procurar = caixa.checked;
    caixa.disabled = true;
    recusa.hidden = true;
    try {
      desenharOAjuste(await invoke("procurar_atualizacao_ao_abrir", { procurar }));
      // Desligado, o aviso e a marca saem; ligado, volta o que já se sabia, e
      // a pergunta de verdade é a da hora certa.
      await perguntar("conhecida");
    } catch (falha) {
      console.warn("procurar_atualizacao_ao_abrir:", falha);
      caixa.checked = !procurar;
      recusa.hidden = false;
      recusa.textContent = F.naoGuardou;
    } finally {
      caixa.disabled = false;
      caixa.focus({ preventScroll: true });
    }
  });

  // ------------------------------------------------------------- a hora

  // Só na hora em que a seção aparece: o que se escreve nela também mexe em
  // `hidden`, e o observador se chamaria sem fim.
  let naSecao = false;
  new MutationObserver(() => {
    const agora = !$("painel-atualizacao").hidden && !$("tela-server").hidden;
    if (agora === naSecao) return;
    naSecao = agora;
    if (!agora) return;
    lerOAjuste();
    mostrarAVersao().catch((falha) => console.warn("a versão nova:", falha));
  }).observe($("tela-server"), { attributes: true, attributeFilter: ["hidden"], subtree: true });
  new MutationObserver(() => { if (!entrada.hidden) desenhar(); }).observe(entrada, { attributes: true, attributeFilter: ["hidden"] });
  // Uma chamada que acaba ou um servidor que desliga com a entrada à vista.
  setInterval(() => {
    if (novidade && !fechado() && !entrada.hidden && document.visibilityState === "visible") desenhar();
  }, REVER_O_AVISO_MS);

  // O que já se sabia aparece com a entrada, sem esperar rede; a pergunta vem
  // depois de tudo pronto, e o Rust decide se já é hora.
  perguntar("conhecida");
  setTimeout(() => perguntar("ao_abrir"), DEPOIS_DE_ABRIR_MS);
  setInterval(() => perguntar("aberto"), DE_HORA_EM_HORA_MS);
})();
