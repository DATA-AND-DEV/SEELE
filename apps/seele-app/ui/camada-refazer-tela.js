// SEELE — refazer a permissão de gravar a tela (`#refazer-tela`).
//
// # O defeito
//
// Relato do dono em 05/12/2026, com a 2.0.5: «depois que atualizo, o Mac não
// deixa compartilhar a tela; em Privacidade está permitido, mas não
// compartilha. Toda vez que reinstalar, ele tem que tirar a permissão velha,
// porque aí eu permito de novo e funciona.»
//
// O macOS guarda a permissão junto do requisito de assinatura do app. Com a
// assinatura ad-hoc, o requisito é o hash do código e muda a cada versão: a
// linha antiga continua ligada nos Ajustes e não vale para o binário novo. As
// saídas já existiam na caixa de compartilhar (`camada-compartilhar.js`), e só
// apareciam depois de a pessoa pedir e o pedido voltar negado.
//
// # O que esta caixa faz
//
// 1. Na abertura, pergunta ao app se a assinatura mudou desde a última vez e a
//    permissão que valia não vale mais (`oferta_de_refazer_a_permissao`, uma
//    resposta por execução). Se sim, abre sozinha e explica.
// 2. Pela caixa de compartilhar, quem diz que já permitiu e não funciona chega
//    aqui também (`compartilhar-ja-permiti`).
// 3. REFAZER só roda no aperto (`refazer_permissao_de_tela`): apaga a decisão
//    guardada **deste app** (`tccutil reset ScreenCapture tech.datadev.seele`,
//    nunca sem identificador), pede de novo e abre os Ajustes na página certa.
//    Depois, a caixa diz o que fazer lá e oferece REABRIR.
//
// Nenhuma permissão de outro app muda: o identificador é o deste app, lido da
// configuração dele no lado do Rust, e nunca sai desta página.

/** A oferta aberta agora (`{ motivo, assinatura }`), ou `null` com a caixa fechada. */
let ofertaDeRefazer = null;

/** Se o REFAZER está em curso (um segundo toque não roda outro). */
let refazerEmCurso = false;

/** Se o REFAZER deu certo nesta caixa: ela passa a mostrar os passos e o REABRIR. */
let refazerFeito = false;

/** A falha do último aperto, já em frase, ou `null`. */
let erroDoRefazer = null;

/** Quem tinha o foco antes de a caixa abrir, para devolvê-lo ao fechar. */
let focoAntesDoRefazer = null;

/** A casca está no navegador, onde quem pede a permissão é o navegador. */
function refazerPeloNavegador() {
  return typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI;
}

/** A caixa inteira, a partir da oferta e do que já foi feito. */
function desenharRefazerTela() {
  const f = FRASES_DO_REFAZER_A_PERMISSAO;
  $("refazer-tela-marca").textContent = f.marca;

  const passos = $("refazer-tela-passos");
  const nota = $("refazer-tela-nota");
  if (refazerFeito) {
    $("refazer-tela-titulo").textContent = f.feito.titulo;
    $("refazer-tela-diz").textContent = f.feito.diz;
    repovoar(passos, f.feito.passos.map((passo) => elemento("li", "", passo)));
    passos.hidden = false;
    nota.textContent = f.feito.nota;
    nota.hidden = false;
  } else {
    $("refazer-tela-titulo").textContent = f.titulo;
    $("refazer-tela-diz").textContent = f.diz[ofertaDeRefazer?.motivo] ?? f.diz.PedidoDaPessoa;
    repovoar(passos, []);
    passos.hidden = true;
    // Uma versão sem o certificado do SEELE vai pedir de novo na próxima
    // atualização, e é melhor saber agora.
    const semFixa = ofertaDeRefazer?.assinatura === "AdHoc";
    nota.textContent = semFixa ? f.semAssinaturaFixa : "";
    nota.hidden = !semFixa;
  }

  const oQueFaz = $("refazer-tela-o-que-faz");
  oQueFaz.textContent = f.oQueFaz;
  oQueFaz.hidden = refazerFeito;

  const refazer = $("refazer-tela-refazer");
  refazer.hidden = refazerFeito;
  refazer.disabled = refazerEmCurso;
  refazer.textContent = refazerEmCurso ? f.refazendo : f.refazer;

  const reabrir = $("refazer-tela-reabrir");
  reabrir.hidden = !refazerFeito;
  reabrir.textContent = f.reabrir;

  const agoraNao = $("refazer-tela-agora-nao");
  agoraNao.disabled = refazerEmCurso;
  agoraNao.textContent = refazerFeito ? f.fechar : f.agoraNao;

  const erro = $("refazer-tela-erro");
  erro.hidden = erroDoRefazer === null;
  erro.textContent = erroDoRefazer ?? "";
}

/**
 * Abre a caixa com uma oferta: a da abertura (`motivo` vindo do app) ou a da
 * caixa de compartilhar (`PedidoDaPessoa`). O foco nasce no AGORA NÃO.
 */
function abrirRefazerTela(oferta) {
  ofertaDeRefazer = oferta ?? { motivo: "PedidoDaPessoa", assinatura: null };
  refazerFeito = false;
  erroDoRefazer = null;
  focoAntesDoRefazer = document.activeElement;
  desenharRefazerTela();
  $("refazer-tela").hidden = false;
  $("refazer-tela-agora-nao").focus();
  anunciar(`${$("refazer-tela-titulo").textContent}. ${$("refazer-tela-diz").textContent}`);
}

/** Fecha a caixa, a menos que o REFAZER esteja no meio. */
function fecharRefazerTela() {
  if (refazerEmCurso) return;
  $("refazer-tela").hidden = true;
  ofertaDeRefazer = null;
  if (focoAntesDoRefazer && document.contains(focoAntesDoRefazer)) focoAntesDoRefazer.focus();
  focoAntesDoRefazer = null;
}

/**
 * Pergunta ao app, uma vez, se a abertura tem o que oferecer. Fora do app (no
 * navegador) não há o que perguntar, e uma recusa da ponte não é oferta.
 */
async function conferirRefazerNaAbertura() {
  if (refazerPeloNavegador()) return;
  let oferta = null;
  try {
    oferta = await invoke("oferta_de_refazer_a_permissao");
  } catch (falha) {
    console.warn("oferta_de_refazer_a_permissao:", falha);
    return;
  }
  if (oferta) abrirRefazerTela(oferta);
}

$("refazer-tela-refazer").addEventListener("click", async () => {
  if (refazerEmCurso) return;
  refazerEmCurso = true;
  erroDoRefazer = null;
  desenharRefazerTela();
  try {
    await invoke("refazer_permissao_de_tela");
    refazerFeito = true;
  } catch (falha) {
    erroDoRefazer = fraseDeErro(falha);
  } finally {
    refazerEmCurso = false;
  }
  desenharRefazerTela();
  // O botão apertado saiu da tela: o foco vai ao REABRIR, que é o passo
  // seguinte, ou fica no REFAZER quando ele falhou.
  if (refazerFeito) {
    $("refazer-tela-reabrir").focus();
    anunciar(`${$("refazer-tela-titulo").textContent}. ${$("refazer-tela-diz").textContent}`);
  } else {
    $("refazer-tela-refazer").focus();
  }
});

/**
 * REABRIR, que é quando o macOS passa a valer a permissão nova. **Com um
 * servidor no ar, pergunta antes**, pela mesma caixa e com a mesma frase da
 * caixa de compartilhar: reabrir o tira do ar e leva junto quem está nele.
 */
$("refazer-tela-reabrir").addEventListener("click", async () => {
  let meu = null;
  try {
    meu = await invoke("meu_servidor");
  } catch {
    meu = null;
  }
  if (!meu) {
    await invoke("reabrir_o_app");
    return;
  }
  const nome = meu.nome || "Seu servidor";
  const f = FRASES_DA_GRAVACAO_DE_TELA.reabrirComServidor;
  fecharRefazerTela();
  abrirConfirmacao(f.titulo, f.consequencia(nome), f.rotulo(nome), () => invoke("reabrir_o_app"));
});

$("refazer-tela-agora-nao").addEventListener("click", () => fecharRefazerTela());

$("refazer-tela").addEventListener("keydown", (evento) => {
  if (evento.key === "Escape") {
    evento.preventDefault();
    evento.stopPropagation();
    fecharRefazerTela();
  }
});

// A saída de quem já permitiu e não funciona, pela caixa de compartilhar.
$("compartilhar-ja-permiti").textContent = FRASES_DO_REFAZER_A_PERMISSAO.jaPermiti;
$("compartilhar-ja-permiti").addEventListener("click", () => {
  fecharCompartilhar();
  abrirRefazerTela({ motivo: "PedidoDaPessoa", assinatura: null });
});

conferirRefazerNaAbertura();
