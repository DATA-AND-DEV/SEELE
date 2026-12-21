// SEELE — o tema do celular na raiz antes da primeira pintura (o pisca da
// interface antiga, 21/12).
//
// O par de `tema-cedo.js`, logo depois dele no `<head>`: no celular, a escolha
// do aparelho, na mesma chave de `celular-ramal.js` (que continua sendo quem a
// guarda e quem a aplica depois), ou a cor do aparelho. Só lê. Assim o fundo
// que se vê enquanto a entrada se recompõe já sai no tema do celular.

"use strict";

(() => {
  if (document.documentElement.dataset.casca !== "celular") return;
  let escolha = null;
  try {
    escolha = localStorage.getItem("seele.celular.aparencia");
  } catch { /* A preferência é opcional no navegador privado. */ }
  const doAparelho = matchMedia("(prefers-color-scheme: light)").matches ? "claro" : "escuro";
  document.documentElement.dataset.tema = escolha === "claro" || escolha === "escuro" ? escolha : doAparelho;
})();
