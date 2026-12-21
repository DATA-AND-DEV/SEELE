// SEELE — a tela do servidor do celular no Ramal v5 (2.0.7, fatia 1).
//
// A direção visual aprovada pelo Alexandre em 11/12/2026 («a gente pode
// implementar essa versão como 2.0.7»), na tela que se vê ao entrar num
// servidor: o protótipo do celular (`portfolio-design-2026-12-11/celular/`,
// estado `servidor`) e o banner «Nome sobre a paisagem» (variante `fundo` do
// estudo `banner-do-servidor-2026-12-11/`). O desenho mora em
// `celular-ramal.css`. A preferência de cor é local ao aparelho.
//
// - **a aparência**: Claro ou Escuro, a do aparelho, em `data-tema` na raiz,
//   que troca os `--seele-ramal-*` de `tokens.css` (os mesmos valores do
//   computador). Desde a fatia A ela vale em todas as telas do celular
//   (`celular-ramal.css` § 9), e o Início ganha o título do lugar (§ 10);
// - **a moldura**: `data-cel-moldura="ramal"` na sessão enquanto o servidor
//   não tem tema de MOD. Com tema, as cores continuam as do tema, como hoje (o
//   tema escreve os tokens da `TEMA_DA_API`, que o Ramal não lê); o desenho do
//   cabeçalho e do banner vale nos dois casos;
// - **a entrada**: `CASCA.entrouNoServidor` abre a aba do servidor, e não a
//   conversa. A ligação pessoal que entra direto na chamada continua indo para
//   a chamada (`celular-voz.js` abre a conversa quando a vista dela abre).

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;

  // O celular não tem boas-vindas (ele entra pelo convite), e a entrada não
  // espera a lista de servidores por ela: `entrada-pronta.js` só espera o que
  // estiver publicado (o ajuste do desenho, 21/12; `camada-servidores.js`).
  globalThis.listaDaEntradaDesenhada = null;

  const raiz = document.documentElement;

  // ---------------------------------------------------------- a aparência
  // Vale para todas as telas do celular (fatia A): `celular-ramal.css` § 9
  // troca os tokens antigos pelos do v5 na raiz.
  const aparelhoClaro = matchMedia("(prefers-color-scheme: light)");
  const chaveDoTema = "seele.celular.aparencia";
  let escolha = "sistema";
  try {
    const lida = localStorage.getItem(chaveDoTema);
    if (lida === "claro" || lida === "escuro") escolha = lida;
  } catch { /* A preferência é opcional no navegador privado. */ }
  const aplicarAparencia = () => {
    const tema = escolha === "sistema" ? (aparelhoClaro.matches ? "claro" : "escuro") : escolha;
    if (raiz.dataset.tema !== tema) raiz.dataset.tema = tema;
  };
  const cartao = document.querySelector("#painel-aparencia .aparencia-cartao");
  if (cartao) {
    const { h } = CELULAR;
    const f = FRASES_DO_CELULAR.ajustes;
    const aviso = h("p", { class: "nota", role: "status", hidden: true });
    const mudar = (cor) => {
      escolha = cor;
      aplicarAparencia();
      try {
        if (cor === "sistema") localStorage.removeItem(chaveDoTema);
        else localStorage.setItem(chaveDoTema, cor);
        aviso.hidden = true;
      } catch {
        aviso.textContent = f.temaSemGuardar;
        aviso.hidden = false;
      }
    };
    const opcoes = h("fieldset", { class: "cel-cores" }, h("legend", { text: f.temaNome }),
      f.opcoesDoTema.map(([cor, nome]) => h("label", {},
        h("input", { type: "radio", name: "cel-aparencia", checked: cor === escolha, value: cor,
          onchange: () => mudar(cor) }),
        h("span", {}, nome, cor === "sistema" && h("small", { text: f.temaAutomatico })))));
    cartao.replaceChildren(opcoes, h("p", { class: "nota", text: f.temaNota }), aviso);
  }
  aplicarAparencia();
  aparelhoClaro.addEventListener("change", aplicarAparencia);

  // ------------------------------------------------------------- o Início
  // O título da primeira tela é a palavra do lugar, «Início», como no
  // protótipo: a mesma que o cabeçalho já dizia (`.inicio-contexto`, de
  // `composicao-0174.js`), que sai da vista no celular (`celular-ramal.css`
  // § 10). Nenhuma frase nova. A composição carrega depois deste arquivo:
  // o título é trocado quando o documento termina de carregar.
  CASCA.inicioCompacto = true;
  const intitularOInicio = () => {
    const contexto = document.querySelector("#tela-boot .inicio-contexto");
    const titulo = document.querySelector("#tela-boot .inicio-introducao h1");
    const palavra = contexto?.textContent.trim();
    if (titulo && palavra && titulo.textContent !== palavra) titulo.textContent = palavra;
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", intitularOInicio, { once: true });
  } else {
    intitularOInicio();
  }

  const sessao = document.getElementById("tela-sessao");
  if (!sessao) return;

  // ----------------------------------------------------------- a moldura
  // A raiz já usa o Ramal. Na primeira vez que um MOD aplica cores,
  // suspenda só o remapeamento durante uma leitura síncrona, antes de
  // pintar. Guarde também os papéis já resolvidos (bg, text, sync etc.)
  // para que o estilo do MOD não entre em um apelido da paleta original.
  const guardarAFrequencia = () => {
    const nomes = [
      "negro-absoluto", "negro-painel", "linha", "linha-forte", "osso",
      "osso-apagado", "rotulo-painel", "rotulo-claro", "laranja-nerv",
      "laranja-fraco", "laranja-claro", "laranja-hover", "laranja-carga",
      "tinta-no-acento", "vermelho-alerta", "vermelho-claro", "vermelho-fraco",
      "fosforo", "fosforo-fraco", "padrao-azul", "azul-fraco", "azul-claro",
      "violeta", "violeta-fraco", "vidro", "vidro-borda", "controle",
      "controle-borda", "controle-hover", "campo", "campo-borda", "veu",
      "sombra-menu", "selected", "bg", "surface", "text", "text-secondary",
      "text-muted", "border", "control-border", "accent", "alert", "sync-nominal",
      "sync-degradado", "sync-critico",
    ];
    raiz.dataset.lerFrequencia = "";
    try {
      const original = getComputedStyle(raiz);
      const cores = nomes.map((nome) => original.getPropertyValue("--seele-" + nome));
      nomes.forEach((nome, i) => raiz.style.setProperty("--cel-frequencia-" + nome, cores[i]));
    } finally {
      delete raiz.dataset.lerFrequencia;
    }
  };
  let frequenciaGuardada = false;
  const tokensDoTema = Object.values(TEMA_DA_API);
  const marcarAMoldura = () => {
    const comTema = tokensDoTema.some((token) => sessao.style.getPropertyValue(token).trim());
    if (comTema) {
      if (!frequenciaGuardada) {
        guardarAFrequencia();
        frequenciaGuardada = true;
      }
      if (sessao.dataset.celMoldura) delete sessao.dataset.celMoldura;
    } else if (sessao.dataset.celMoldura !== "ramal") {
      sessao.dataset.celMoldura = "ramal";
    }
  };
  marcarAMoldura();
  new MutationObserver(marcarAMoldura).observe(sessao, { attributes: true, attributeFilter: ["style"] });

  // ------------------------------------------------------------ a entrada
  CASCA.entrouNoServidor = () => CELULAR.ajudante("abrirAba")("servidor");
})();
