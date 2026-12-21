// SEELE — a entrada pode aparecer (o pisca da interface antiga, 21/12).
//
// O último script da página (`index.html`). `#tela-boot` nasce na composição
// antiga, e os scripts de cima (`composicao-0174.js`, `ramal.js`) a montam como
// a nova; `tela-boot.css` a esconde enquanto ela não tem `data-composta`. Este
// arquivo põe a marca; a outra, só por tempo, é a de reserva de `tema-cedo.js`,
// para quando este não chega ou quebra.
//
// No computador, `ramal.js` ainda pergunta o tema guardado (no app, ao disco):
// a marca espera essa resposta (`temaDaJanelaLido`), para a entrada já aparecer
// no tema escolhido. Sem resposta em 1 s, ela aparece mesmo assim: uma
// pergunta presa não deixa a entrada escondida. Um relógio, e não uma animação
// de CSS, que o movimento reduzido desligaria.
"use strict";
(() => {
  const marcar = () => document.getElementById("tela-boot")?.setAttribute("data-composta", "");
  const lido = globalThis.temaDaJanelaLido;
  if (!lido) {
    marcar();
    return;
  }
  Promise.race([lido, new Promise((pronto) => setTimeout(pronto, 1000))]).then(marcar, marcar);
})();
