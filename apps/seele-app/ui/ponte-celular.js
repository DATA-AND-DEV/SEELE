// SEELE — a ponte do casco nativo do celular (o app de Android e iOS).
//
// Só ganchos, sem desenho e sem frase: a interface do celular (`celular-*.js`)
// é quem desenha a folha das permissões e o aviso do microfone cortado. Aqui
// mora o que só existe com o app nativo por baixo:
//
//   globalThis.CELULAR_NATIVO = {
//     plataforma: "android" | "ios",
//     podeMostrarTela,         → se o «Mostrar a tela» funciona neste aparelho
//     permissoes(),            → { microfone, notificacoes }
//     pedirPermissoes(quais),  → o mesmo formato
//     abrirAjustes(),
//   }
//
// com os estados `concedida`, `negada` e `perguntar`, e três eventos no
// `document` (`CustomEvent`, carga no `detail`), traduzidos dos eventos
// `seele://celular-*` que o Rust emite (`src/celular.rs`):
//
//   seele:celular-acao       { acao: "mudo" | "sair", mudo }   botão da notificação
//   seele:celular-microfone  { estado: "cortado" | "devolvido", motivo }
//   seele:celular-vista      { estado: "frente" | "fundo" }
//
// e as margens do sistema (barras e recorte da câmera, em px CSS) em
// `--nativo-seguro-topo|pe|esq|dir` no `<html>`: o app desenha de ponta a
// ponta e o WebView do Android nem sempre as põe no `env(safe-area-inset-*)`.
// A interface usa o maior dos dois. Pedidas uma vez ao carregar e trocadas
// a cada `seele://celular-margens` (girar a tela, a barra aparecer).
//
// No navegador a interface emite os mesmos três a partir do que a página vê;
// é isso que deixa os `celular-*.js` iguais nas duas pontes.
//
// **Fora do casco nativo, este arquivo carrega e não faz nada**: a marca
// `data-nativo` só existe quando o Rust a põe, antes da primeira pintura
// (`celular::marca_da_casca`). Nome `ponte-celular.js`, e não `celular-*`,
// porque a moldura do celular não chama o Rust (G5, em `tests/celular.rs`);
// quem chama é a ponte, como a `ponte-web.js` no navegador.

"use strict";

(() => {
  const plataforma = document.documentElement.dataset.nativo;
  if (plataforma !== "android" && plataforma !== "ios") return;

  globalThis.CELULAR_NATIVO = Object.freeze({
    plataforma,
    // A captura da tela pelo MediaProjection (Android) ainda não está ligada ao
    // `start_screen_share`; no iOS ela espera a conta paga (ReplayKit). Fica
    // `false` até a captura nativa estar provada, para o botão não prometer.
    podeMostrarTela: false,
    permissoes: () => invocarNaJanela("celular_permissoes"),
    pedirPermissoes: (quais = ["microfone", "notificacoes"]) =>
      invocarNaJanela("celular_pedir_permissoes", { quais }),
    abrirAjustes: () => invocarNaJanela("celular_abrir_ajustes"),
  });

  const assentarMargens = (margens) => {
    if (!margens) return;
    const raiz = document.documentElement.style;
    for (const lado of ["topo", "pe", "esq", "dir"]) {
      const valor = Number(margens[lado]);
      raiz.setProperty(`--nativo-seguro-${lado}`, `${Number.isFinite(valor) ? valor : 0}px`);
    }
  };
  ouvirNaJanela("seele://celular-margens", (evento) => assentarMargens(evento.payload));
  invocarNaJanela("celular_margens").then(assentarMargens, () => {});

  for (const nome of ["acao", "microfone", "vista"]) {
    ouvirNaJanela(`seele://celular-${nome}`, (evento) => {
      document.dispatchEvent(new CustomEvent(`seele:celular-${nome}`, { detail: evento.payload }));
    });
  }
})();
