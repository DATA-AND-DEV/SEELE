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
// no tema escolhido. E espera, junto, a primeira lista de servidores desenhada
// (`listaDaEntradaDesenhada`, de `camada-servidores.js`): é ela que decide se a
// boas-vindas entra, e uma boas-vindas que entra depois empurra o campo do link
// para baixo (o ajuste do desenho). As duas esperas correm juntas, com um limite
// comum de 1 s: sem as duas respostas, a entrada aparece mesmo assim, e uma
// pergunta presa não a deixa escondida. No celular não há boas-vindas, e
// `celular-ramal.js` tira a lista das esperas (este arquivo é do desktop e não
// lê a marca da casca). Um relógio, e não uma animação de CSS, que o movimento
// reduzido desligaria.
"use strict";
(() => {
  const marcar = () => document.getElementById("tela-boot")?.setAttribute("data-composta", "");
  const lido = globalThis.temaDaJanelaLido;
  const lista = globalThis.listaDaEntradaDesenhada;
  const esperas = [lido, lista].filter(Boolean);
  if (esperas.length === 0) {
    marcar();
    return;
  }
  Promise.race([Promise.all(esperas), new Promise((pronto) => setTimeout(pronto, 1000))]).then(marcar, marcar);
})();
