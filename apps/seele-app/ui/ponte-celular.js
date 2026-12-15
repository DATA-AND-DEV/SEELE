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
//     contaAberta(),           → se a conta do app está aberta (`true`/`false`)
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
// a cada `seele://celular-margens` (girar a tela, a barra aparecer). No
// mesmo aviso vem a altura do teclado (`--nativo-teclado` e o evento
// `seele:celular-teclado`), que no Android não encolhe a janela.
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
    // A tela do Android: MediaProjection + o codificador de hardware, na mesma
    // transmissão de tela da sala, com o som dos outros apps (nunca a voz da
    // chamada). No iOS ela espera a conta paga (ReplayKit): `false` lá.
    podeMostrarTela: plataforma === "android",
    // Abre a folha do sistema («Começar a transmitir?») e, se a pessoa aceitar,
    // a tela vai à sala com os limites de sempre (`LimitesDeTela`). Responde
    // `true` (no ar), `false` (a pessoa recusou, sem erro a mostrar), ou rejeita
    // com o `ConnectionError` de sempre. Para parar: `parar_de_compartilhar`.
    // Leva o carimbo da sessão da vista (`vistaDaJanela`, de `base.js`), como
    // o `invoke` da casca levaria; `carimbo` só para quem fala com outra
    // sessão (o roteiro da prova). Direto ao nativo, como os outros
    // `celular_*`: a ponte do navegador nunca o vê.
    mostrarTela: (limites, carimbo) =>
      invocarNaJanela("celular_mostrar_tela", {
        limites,
        carimbo: carimbo ?? { sessao: vistaDaJanela.sessao, geracao: vistaDaJanela.geracao },
      }),
    permissoes: () => invocarNaJanela("celular_permissoes"),
    pedirPermissoes: (quais = ["microfone", "notificacoes"]) =>
      invocarNaJanela("celular_pedir_permissoes", { quais }),
    abrirAjustes: () => invocarNaJanela("celular_abrir_ajustes"),
    // **Se a conta do app está aberta** (`conta_estado`, o mesmo de
    // CONFIGURAÇÕES › CONTA): `true` ou `false`, ou rejeita. É o que o alto do
    // início lê para dizer CONTA ou ENTRAR (`celular-ajustes.js`); a conta do
    // navegador (`conta-web.js`) não existe no app, e lê-la dava «Entrar» a
    // quem já estava dentro (relato do dono, 2.0.7 no iPhone).
    contaAberta: () => invoke("conta_estado").then((tela) => Boolean(tela?.estado?.entrou)),
  });

  // A conta mudou por fora da tela (a espera longa do Rust,
  // `vigia_da_conta.rs`): o alto do início relê.
  ouvirNaJanela("seele://conta-mudou", () => document.dispatchEvent(new CustomEvent("seele:celular-conta")));

  const assentarMargens = (margens) => {
    if (!margens) return;
    const raiz = document.documentElement.style;
    for (const lado of ["topo", "pe", "esq", "dir"]) {
      const valor = Number(margens[lado]);
      raiz.setProperty(`--nativo-seguro-${lado}`, `${Number.isFinite(valor) ? valor : 0}px`);
    }
    // **O teclado do sistema**, só no Android: de ponta a ponta a janela não
    // encolhe por ele e o `visualViewport` não muda. Quem encolhe a sessão é o
    // `celular-casca.js`, que ouve o evento.
    const teclado = Number(margens.teclado);
    const altura = Number.isFinite(teclado) && teclado > 0 ? teclado : 0;
    if (raiz.getPropertyValue("--nativo-teclado") !== `${altura}px`) {
      raiz.setProperty("--nativo-teclado", `${altura}px`);
      document.dispatchEvent(new CustomEvent("seele:celular-teclado", { detail: { altura } }));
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
