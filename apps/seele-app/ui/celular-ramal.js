// SEELE — a tela do servidor do celular no Ramal v5 (2.0.7, fatia 1).
//
// A direção visual aprovada pelo Alexandre em 11/12/2026 («a gente pode
// implementar essa versão como 2.0.7»), na tela que se vê ao entrar num
// servidor: o protótipo do celular (`portfolio-design-2026-12-11/celular/`,
// estado `servidor`) e o banner «Nome sobre a paisagem» (variante `fundo` do
// estudo `banner-do-servidor-2026-12-11/`). O desenho mora em
// `celular-ramal.css`; aqui ficam só três marcas, sem nó novo nem `invoke`:
//
// - **a aparência**: Claro ou Escuro, a do aparelho, em `data-tema` na raiz,
//   que troca os `--seele-ramal-*` de `tokens.css` (os mesmos valores do
//   computador). As outras telas do celular seguem como estão;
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

  const raiz = document.documentElement;

  // ---------------------------------------------------------- a aparência
  // Vale para todas as telas do celular (fatia A): `celular-ramal.css` § 9
  // troca os tokens antigos pelos do v5 na raiz.
  const aparelhoClaro = matchMedia("(prefers-color-scheme: light)");
  const aplicarAparencia = () => {
    const tema = aparelhoClaro.matches ? "claro" : "escuro";
    if (raiz.dataset.tema !== tema) raiz.dataset.tema = tema;
  };
  aplicarAparencia();
  aparelhoClaro.addEventListener("change", aplicarAparencia);

  const sessao = document.getElementById("tela-sessao");
  if (!sessao) return;

  // ----------------------------------------------------------- a moldura
  const tokensDoTema = Object.values(TEMA_DA_API);
  const marcarAMoldura = () => {
    const comTema = tokensDoTema.some((token) => sessao.style.getPropertyValue(token).trim());
    if (comTema) {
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
