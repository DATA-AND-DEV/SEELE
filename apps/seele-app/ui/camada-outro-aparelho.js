// SEELE — um lugar na chamada (`#outro-aparelho` e `#aviso-outro-aparelho`,
// protocolo 20).
//
// **A mesma conta em vários aparelhos, como no Discord.** Pedido do dono:
// «entra no servidor de vários aparelhos, normal; mas na chamada ele só pode
// estar em um lugar: se tentar entrar por este aparelho, avisa que o outro vai
// ser desconectado da chamada.» O servidor guarda a regra (um assento por
// pessoa; entrar por uma conexão tira a outra da sala) e diz a cada aparelho
// da conta onde a chamada está (`ChamadaNoutroAparelho`). O retrato traz isso
// nos dois campos que esta camada lê, iguais no app e no navegador:
//
// - `chamada_noutro_aparelho` (`{ voice_room, aparelho }`): a conta está
//   sentada por outro aparelho. ENTRAR numa sala por este pergunta antes, com
//   ENTRAR AQUI e CANCELAR (`perguntarAntesDeTomarAChamada`).
// - `chamada_tirada` (a sala): este aparelho foi tirado da chamada porque a
//   conta entrou por outro. A faixa diz «Você entrou na chamada em outro
//   aparelho.» com VOLTAR PARA CÁ (`desenharChamadaTirada`), que entra de novo
//   por aqui sem perguntar outra vez.
//
// A mesma faixa diz o terceiro, `fora_da_chamada` (`{ voice_room, motivo, vez }`): a
// pessoa está fora de uma sala por algo que não fez, e o microfone só abre se
// ela entrar. `Moderacao`: a moderação quis levá-la, e ela não estava em
// nenhuma. `Dormiu`: o aparelho dormiu com ela na chamada.
//
// **Por onde se entra**, e cada caminho pergunta:
//
// - o ENTRAR de uma sala na lista (`alternarCanal`, `tela-sessao.js`);
// - o ENTRAR NA SALA da ligação pessoal (`entrarNaSalaDaLigacao`,
//   `camada-sessoes.js`). A entrada SOZINHA da ligação, depois de atender, não
//   tira a conta do outro aparelho: ela para no painel com a frase, e o
//   ENTRAR NA SALA pergunta.
//
// Um servidor que não fala o 20 nunca manda os dois campos: a casca entra como
// sempre, e esse servidor faz o que fazia (ver o relatório da frente).

"use strict";

/** Quem espera a resposta da caixa aberta; senão `null`. */
let respostaDoOutroAparelho = null;

/** Quem tinha o teclado, para o CANCELAR o devolver. */
let focoAntesDoOutroAparelho = null;

/** Tira a caixa da pilha do voltar do celular, quando ela entrou nela. */
let soltarOutroAparelhoDoVoltar = null;

/**
 * O que a pessoa dispensou na faixa de cada sessão (servidor): ela some até
 * haver outra coisa a dizer (outro pedido, ou depois de voltar e ser tirada
 * outra vez).
 */
const faixasDispensadas = new Map();

/**
 * Quanto um «Agora não» vale para os pedidos da moderação, sejam para que sala
 * forem: quem insiste não reabre a pergunta, nem alternando de sala.
 */
const SILENCIO_DO_CONVITE_MS = 5 * 60 * 1000;

/** Até quando cada sessão (servidor) não ouve a pergunta da moderação. */
const convitesCalados = new Map();

/** A sala do VOLTAR PARA CÁ: a próxima entrada nela não pergunta. */
let chamadaJaConfirmada = null;

/** O que a faixa dizia no quadro anterior, para ver a saída no instante dela. */
let faixaAnterior = null;

/**
 * Pergunta antes de entrar numa sala por este aparelho, com a conta na chamada
 * noutro. Resolve `true` para entrar (sem chamada noutro aparelho, na hora) e
 * `false` para ficar onde está.
 *
 * `quadro` é o retrato de agora (`desenhado`, ou o `snapshot` lido);
 * `sala`, a sala pedida.
 */
function perguntarAntesDeTomarAChamada(quadro, sala) {
  const noutro = quadro?.chamada_noutro_aparelho ?? null;
  const confirmada = chamadaJaConfirmada;
  chamadaJaConfirmada = null;
  if (!noutro) return Promise.resolve(true);
  if (confirmada !== null && confirmada === sala) return Promise.resolve(true);
  // Uma caixa que ainda esperava resposta é desistência: a nova a substitui.
  respostaDoOutroAparelho?.(false);
  const f = FRASES_DO_OUTRO_APARELHO;
  focoAntesDoOutroAparelho = document.activeElement;
  $("outro-aparelho-rotulo").textContent = f.rotulo;
  $("outro-aparelho-titulo").textContent = f.titulo(noutro.aparelho);
  $("outro-aparelho-explicacao").textContent = f.explicacao;
  $("outro-aparelho-entrar").textContent = f.entrarAqui;
  $("outro-aparelho-cancelar").textContent = f.cancelar;
  $("outro-aparelho").hidden = false;
  $("outro-aparelho-cancelar").focus();
  anunciar(`${f.titulo(noutro.aparelho)} ${f.explicacao}`);
  // O voltar do celular fecha a camada de cima: aqui, cancelar.
  const empilhar = typeof CELULAR === "object" && CELULAR ? CELULAR.ajudante("empilhar") : null;
  soltarOutroAparelhoDoVoltar?.();
  soltarOutroAparelhoDoVoltar =
    typeof empilhar === "function" ? empilhar(() => responderAoOutroAparelho(false, false)) : null;
  return new Promise((resolver) => {
    respostaDoOutroAparelho = resolver;
  });
}

/**
 * Fecha a caixa com a resposta. `devolverFoco` é falso no ENTRAR AQUI (a
 * chamada abre e leva o foco) e no voltar do aparelho, que já o leva.
 */
function responderAoOutroAparelho(entrar, devolverFoco = !entrar) {
  if ($("outro-aparelho").hidden) return;
  $("outro-aparelho").hidden = true;
  const responder = respostaDoOutroAparelho;
  respostaDoOutroAparelho = null;
  const soltar = soltarOutroAparelhoDoVoltar;
  soltarOutroAparelhoDoVoltar = null;
  soltar?.();
  if (devolverFoco && focavel(focoAntesDoOutroAparelho)) focoAntesDoOutroAparelho.focus();
  focoAntesDoOutroAparelho = null;
  responder?.(entrar);
}

$("outro-aparelho-entrar").addEventListener("click", () => responderAoOutroAparelho(true));
$("outro-aparelho-cancelar").addEventListener("click", () => responderAoOutroAparelho(false));
fecharAoClicarFora("outro-aparelho", () => responderAoOutroAparelho(false));

// Esc é CANCELAR, em captura: com a caixa aberta, ela é a de cima.
window.addEventListener(
  "keydown",
  (evento) => {
    if (evento.key !== "Escape" || $("outro-aparelho").hidden) return;
    evento.preventDefault();
    evento.stopPropagation();
    responderAoOutroAparelho(false);
  },
  true,
);

/**
 * O que a faixa tem a dizer deste retrato: a sala da oferta, a frase, os dois
 * botões, e se a pessoa acabou de sair de uma chamada; ou `null`.
 */
function oQueAFaixaDiz(snapshot) {
  const f = FRASES_DO_OUTRO_APARELHO;
  const tirada = snapshot?.chamada_tirada ?? null;
  if (tirada !== null) {
    return { chave: `tirada ${tirada}`, sala: tirada, saiu: true, texto: f.tirada, entrar: f.voltarParaCa, fechar: f.dispensar };
  }
  const fora = snapshot?.fora_da_chamada ?? null;
  if (!fora) return null;
  const sala = fora.voice_room;
  if (fora.motivo === "Dormiu") {
    return { chave: `dormiu ${sala} ${fora.vez}`, sala, saiu: true, texto: f.dormiu(PONTE_NO_LUGAR_DO_TAURI), entrar: f.entrarDeNovo, fechar: f.dispensar };
  }
  const nome = snapshot.voice_rooms?.find((uma) => uma.id === sala)?.name;
  return { chave: `moderacao ${sala} ${fora.vez}`, sala, convite: true, texto: f.moderacao(nome), entrar: f.entrar, fechar: f.agoraNao };
}

/**
 * A faixa de quem está fora da chamada sem ter saído dela, do retrato a cada
 * quadro.
 *
 * Aparece com a pessoa fora de sala neste aparelho; some ao entrar em qualquer
 * sala (o `Room` apaga o campo), ao ser dispensada, e na troca de sessão
 * (`esquecerAChamadaTirada`).
 */
function desenharChamadaTirada(snapshot) {
  const diz = oQueAFaixaDiz(snapshot);
  const daqui = vistaDaJanela.sessao;
  if (diz === null) faixasDispensadas.delete(daqui);
  // Um pedido feito no silêncio do «Agora não» não aparece quando ele vence: só
  // um feito depois.
  if (diz?.convite && Date.now() < (convitesCalados.get(daqui) ?? 0)) faixasDispensadas.set(daqui, diz.chave);
  // **A grade fecha no instante da saída**, como na saída pedida (o SAIR DA
  // SALA de `tela-chamada.js`): fora da sala ela diria «Esta sala está vazia»
  // de uma sala em que a conta está, pelo outro aparelho, e mostraria os
  // botões de microfone de uma voz que já não é daqui. Na vista pessoal da
  // ligação, o painel «fora da sala» dela já cuida disso.
  if (diz?.saiu && diz.chave !== faixaAnterior) {
    const naPessoal = typeof naVistaPessoal === "function" && naVistaPessoal();
    if (!naPessoal && typeof fecharChamada === "function" && !$("vista-chamada").hidden) fecharChamada();
  }
  faixaAnterior = diz?.chave ?? null;
  const sentado = (snapshot?.voice_rooms ?? []).some((sala) => sala.occupied_by_us);
  const mostrar = diz !== null && !sentado && faixasDispensadas.get(daqui) !== diz.chave;
  porOEscondido($("aviso-outro-aparelho"), !mostrar);
  if (!mostrar) return;
  porOTexto($("aviso-outro-aparelho-texto"), diz.texto);
  porOTexto($("aviso-outro-aparelho-voltar"), diz.entrar);
  porOTexto($("aviso-outro-aparelho-fechar"), diz.fechar);
}

/** A faixa é da sala daquela sessão: a próxima a redesenha do estado dela. */
function esquecerAChamadaTirada() {
  faixaAnterior = null;
  chamadaJaConfirmada = null;
  $("aviso-outro-aparelho").hidden = true;
  responderAoOutroAparelho(false, false);
}

/**
 * O botão de entrar da faixa: entra na sala dela por este aparelho, pelo
 * mesmo caminho do ENTRAR da lista (a senha da sala, a troca com a chamada
 * noutro servidor e a chamada que abre), sem a pergunta: a faixa já disse
 * onde a chamada está, e o clique é a resposta.
 */
async function voltarAChamadaParaCa() {
  const sala = oQueAFaixaDiz(desenhado)?.sala ?? null;
  if (sala === null) return;
  chamadaJaConfirmada = sala;
  const botao = document.querySelector(`button[data-voice_room="${Number(sala)}"]`);
  if (botao && typeof alternarCanal === "function") {
    await alternarCanal({ target: botao });
    return;
  }
  // Sem a lista desenhada (não deveria acontecer numa sessão aberta), o
  // pedido de sempre.
  chamadaJaConfirmada = null;
  try {
    await invoke("enter_voice_room", { voiceRoom: Number(sala), senha: null });
    if (typeof atualizar === "function") await atualizar();
    if (typeof abrirChamada === "function") await abrirChamada();
  } catch (falha) {
    console.warn("voltar para cá:", falha);
  }
}

$("aviso-outro-aparelho-voltar").addEventListener("click", () => {
  voltarAChamadaParaCa().catch((falha) => console.warn("voltar para cá:", falha));
});
$("aviso-outro-aparelho-fechar").addEventListener("click", () => {
  const diz = oQueAFaixaDiz(desenhado);
  if (diz) faixasDispensadas.set(vistaDaJanela.sessao, diz.chave);
  if (diz?.convite) convitesCalados.set(vistaDaJanela.sessao, Date.now() + SILENCIO_DO_CONVITE_MS);
  $("aviso-outro-aparelho").hidden = true;
});
