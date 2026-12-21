// SEELE — o tema na raiz antes da primeira pintura (o pisca da interface
// antiga, 21/12).
//
// A entrada fica escondida até ser recomposta (`tela-boot.css`,
// `entrada-pronta.js`), e o que se vê nesse meio tempo é o fundo da página.
// Ele é o da entrada no tema escolhido, e para isso o tema tem de estar na raiz
// já aqui, no `<head>`, e não só quando `ramal.js` e `celular-ramal.js` rodam,
// no fim da página: sem isto, quem escolheu o claro via o fundo escuro antes.
//
// Só lê; quem guarda e quem decide depois continua sendo `ramal.js`, que chega
// ao mesmo tema:
//
// - a página: a escolha guardada na origem pela ponte, com o mesmo padrão dela
//   (escuro);
// - o app: a cor que a página vê, porque o app já abre a janela na cor guardada
//   (`main.rs`); o tema dele continua só no Tauri.
//
// O celular tem o seu, `celular-tema-cedo.js`, logo depois deste: o desktop não
// lê a marca da casca.
//
// **E a segunda marca, por tempo** (revisão do Snake, 21/12). A marca de
// `data-composta` é de `entrada-pronta.js`, o último script; se ele não chegar
// ou quebrar, a entrada ficaria escondida para sempre. Por isso este arquivo,
// do `<head>`, também a põe, 3 s depois do `DOMContentLoaded`: nessa hora todo
// script da página já rodou (ou falhou), e `entrada-pronta.js` espera no
// máximo 1 s pelo tema. Contar do `DOMContentLoaded`, e não daqui, é o que não
// solta a entrada antiga numa rede lenta, antes de os scripts que a recompõem
// chegarem. Um relógio, e não uma animação de CSS, que o movimento reduzido
// desligaria.

"use strict";

(() => {
  const raiz = document.documentElement;
  const doSistema = () => (matchMedia("(prefers-color-scheme: light)").matches ? "claro" : "escuro");
  let tema = doSistema();
  if (PONTE_NO_LUGAR_DO_TAURI) {
    const escolha = guardadoNaOrigem(CHAVES_DA_ORIGEM.tema);
    tema = escolha === "claro" || escolha === "escuro" ? escolha : escolha === "sistema" ? tema : "escuro";
  }
  raiz.dataset.tema = tema;
  const soltar = () => document.getElementById("tela-boot")?.setAttribute("data-composta", "");
  document.addEventListener("DOMContentLoaded", () => setTimeout(soltar, 3000), { once: true });
})();
