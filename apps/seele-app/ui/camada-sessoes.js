// SEELE — várias sessões ao mesmo tempo, na casca (E3 da 0.17).
//
// # O que este arquivo desenha
//
// O contrato é o da fronteiras.md v2 (§6): `sessoes()` diz as sessões abertas,
// `ver_sessao` troca a vista sem derrubar ninguém, entrar numa sala de voz
// leva o microfone de uma sessão para outra (`focar_voz` o tira de todas), e
// `meu_servidor()` diz onde esta máquina HOSPEDA, que é outra coisa:
//
// - **a trilha** ganha três grupos: ABERTAS (onde se conversa; cada placa com
//   as não lidas, a VOZ, o AQUI, e a volta ou o fim), NO AR (onde se hospeda)
//   e RECENTES (o histórico, sem as abertas);
// - **a voz** muda de servidor só pelo clique em ENTRAR NA SALA, sem tela no
//   meio (Interface 2.0, como o Discord): a sessão anterior para de receber o
//   microfone e sai da sala dela antes de esta entrar (o Rust garante a ordem),
//   e o painel da chamada diz onde a voz está;
// - **a entrada** mostra cada conversa aberta no cartão do servidor dela
//   (`camada-servidores.js`, 2.0.3): «conectado», o VOLTAR e o DESCONECTAR; ir à
//   entrada para conectar a mais um servidor não fecha nenhuma.
//
// A casca pequena reaproveita a trilha (deitada na aba SERVIDOR)
// e o operador, e por isso não tem cópia nenhuma disto.
//
// # Sem o contrato novo
//
// Uma ponte que não responde `sessoes` (a de antes, ou uma bancada que não a
// combina) deixa `sessoesNaTela` em `null`, e nada aqui aparece: a trilha é a
// de sempre, com o atual e o histórico, e o `+` sai deste servidor como saía.
//
// # O roteamento
//
// O carimbo de cada comando, a recusa da resposta que chega depois da troca e
// o desvio dos eventos de outra sessão moram em `base.js` (`invoke`, `listen`),
// num lugar só. Daqui só sai o que é da trilha: reler `sessoes()` quando uma
// placa muda (`aoMudarUmaSessao`).

"use strict";

/** As sessões abertas, como `sessoes()` as dá, ou `null` sem o contrato. */
let sessoesNaTela = null;

/** O servidor no ar nesta máquina (`meu_servidor`), ou `null`. */
let hospedadoNaTela = null;

/** O pedido de reler, quando vários sinais chegam juntos. */
let releituraMarcada = null;

/** Quantas trocas de vista começaram: a resposta de uma velha não desenha. */
let trocasDeVista = 0;

/** A troca em curso, `{ de }`, desde o primeiro clique até a última responder. */
let trocaEmCurso = null;

/**
 * A vista que a sessão pede. **Só o metadado do Rust decide**: `ligacao` (o
 * código da ligação pessoal feita daqui) ou `onde: "Pessoal"` (atendi alguém na
 * minha sala). Nunca o nome nem o endereço, que a pessoa e o servidor escolhem.
 */
function vistaDaSessao(s) {
  return s?.ligacao != null || s?.onde === "Pessoal" ? "ligacao" : "servidor";
}

/**
 * Rotula a vista da sessão que está na tela. Só desenha: não troca o foco de
 * voz, não encerra nada e não abre conexão. Reaproveita a vista de chamada.
 */
function desenharAVistaPessoal() {
  const naVista = variasSessoes() ? sessoesNaTela.find((s) => s.na_vista) : null;
  const vista = naVista ? vistaDaSessao(naVista) : "servidor";
  porODado($("tela-sessao"), "vista", vista);
  // **A vista é a da chamada que já existe**, e não uma cópia: a grade de quem
  // está na ligação, o palco da tela compartilhada e o operador (microfone,
  // dispositivos, SAIR DA SALA) são os de sempre. O CSS tira o que é de
  // servidor (os canais); a trilha, com as outras sessões, fica. Abre uma vez
  // por sessão que entra na vista pessoal, e fecha ao sair dela.
  const quem = vista === "ligacao" ? (naVista.carimbo?.sessao ?? null) : null;
  if (quem !== vistaPessoalAberta) {
    const tinha = vistaPessoalAberta !== null;
    vistaPessoalAberta = quem;
    // Cada transição (entrar, sair, voltar) é uma abertura nova.
    aberturasDaVistaPessoal += 1;
    // O chat é da abertura: trocar de sessão (ou voltar) o fecha, e a volta não
    // o reabre sozinha.
    fecharOChat(false);
    // E o que o CONVIDAR disse também: o link copiado é o de outra ligação.
    $("ligacao-convidar-dito").hidden = true;
    $("ligacao-convidar-link").hidden = true;
    if (quem !== null && typeof abrirChamada === "function") {
      abrirAVistaPessoal(aberturasDaVistaPessoal).catch((falha) => console.warn("a chamada da ligação:", falha));
    } else if (tinha && typeof fecharChamada === "function") {
      // Já fora da vista pessoal: a grade fecha e a conversa volta.
      fecharChamada();
    }
  }
  desenharACabecaDaLigacao(naVista, vista);
}

/**
 * O cabeçalho da ligação pessoal e os rótulos da barra: LIGAÇÃO PESSOAL, o nome
 * do contato (ou o código) e o estado da ligação. Só rotula.
 */
function desenharACabecaDaLigacao(naVista, vista) {
  const pessoal = vista === "ligacao";
  // Só o que mudou (`base.js`): a lista das sessões é relida a cada aviso de
  // outra sessão, e esta cabeça quase nunca muda.
  porOEscondido($("ligacao-cabeca"), !pessoal);
  const frase = $("sessao-ligacao");
  porOEscondido(frase, !pessoal);
  porOTexto(frase, pessoal
    ? FRASES_DAS_SESSOES.ligacaoPessoal((naVista.nome ?? "").trim() || naVista.ligacao || nomeDaSessao(naVista))
    : "");
  const estados = FRASES_DAS_SESSOES.estadoDaLigacao;
  porOTexto($("ligacao-cabeca-estado"), !pessoal
    ? ""
    : naVista.enlace === "encerrada"
      ? estados.encerrada
      : naVista.enlace === "reconectando"
        ? estados.reconectando
        : naVista.na_sala_de_voz
          ? estados.naSala
          : estados.fora);
  // Feita daqui, desliga; recebida na minha sala, sai desta ligação (o mesmo
  // comando, só desta sessão, nos dois casos).
  const rotulo = naVista?.ligacao != null ? FRASES_DAS_SESSOES.desligar : FRASES_DAS_SESSOES.sairDestaLigacao;
  porOTexto($("ligacao-desligar"), rotulo);
  porOTexto($("ligacao-barra-dica"), pessoal ? FRASES_DAS_SESSOES.dicaDaBarra : "");
}

// ---------------------------------------------------------------------- o chat

/** Quem abriu o chat, para o foco voltar a ele. */
let origemDoChat = null;

function chatAberto() {
  return $("tela-sessao").dataset.chat === "aberto";
}

/**
 * Abre a conversa da sessão pessoal num painel sobreposto: é o MESMO
 * `#vista-conversa` da tela de servidor (histórico e envio reais), sem cópia.
 * Diálogo acessível: o foco entra no campo de mensagem e fica preso, o Escape
 * fecha, e o foco volta ao botão.
 */
function abrirOChat() {
  if (!naVistaPessoal() || chatAberto()) return;
  origemDoChat = $("ligacao-chat");
  const painel = $("vista-conversa");
  $("tela-sessao").dataset.chat = "aberto";
  painel.hidden = false;
  painel.setAttribute("role", "dialog");
  painel.setAttribute("aria-modal", "true");
  painel.setAttribute("aria-label", FRASES_DAS_SESSOES.chatDaLigacao);
  $("ligacao-chat").setAttribute("aria-expanded", "true");
  medirABarraDaLigacao();
  // A lista ficou sem layout enquanto escondida: relê, como a volta da grade.
  atualizar().catch((falha) => console.warn("abrir o chat:", falha));
  $("campo-mensagem").focus();
}

/**
 * Quanto da janela a barra da chamada ocupa, de baixo para cima: o painel do
 * chat, onde não há largura para dividir o palco, termina aí, e não cobre os
 * controles. Medido ao abrir e ao redimensionar.
 */
function medirABarraDaLigacao() {
  const barra = document.querySelector(".operador");
  if (!barra) return;
  const alto = Math.max(0, window.innerHeight - Math.round(barra.getBoundingClientRect().top));
  document.documentElement.style.setProperty("--ligacao-barra-alto", `${alto}px`);
}

window.addEventListener("resize", () => {
  if (chatAberto()) medirABarraDaLigacao();
});

/** Fecha o chat; `devolverOFoco` leva o foco de volta ao botão que o abriu. */
function fecharOChat(devolverOFoco) {
  const painel = $("vista-conversa");
  const estava = chatAberto();
  delete $("tela-sessao").dataset.chat;
  painel.removeAttribute("role");
  painel.removeAttribute("aria-modal");
  painel.removeAttribute("aria-label");
  $("ligacao-chat").setAttribute("aria-expanded", "false");
  // Na vista pessoal a conversa só existe dentro do chat; nas outras, é a de sempre.
  painel.hidden = naVistaPessoal();
  if (estava && devolverOFoco) origemDoChat?.focus();
  origemDoChat = null;
}

$("ligacao-chat").addEventListener("click", () => {
  if (chatAberto()) fecharOChat(true);
  else abrirOChat();
});
$("ligacao-chat-fechar").addEventListener("click", () => fecharOChat(true));

// O foco que cai fora do painel enquanto o chat está aberto (o Tab do WebKit
// não passa por todo botão, e o teclado pode sair por onde o laço do Tab não
// vê) volta para dentro dele.
document.addEventListener("focusin", (evento) => {
  if (!chatAberto()) return;
  const painel = $("vista-conversa");
  if (painel.contains(evento.target)) return;
  const primeiro = [...painel.querySelectorAll("button, input, textarea, select")].find(
    (el) => !el.disabled && el.getClientRects().length > 0,
  );
  primeiro?.focus();
});

// E o foco que se perde (vai ao corpo da página, sem cair em outro elemento)
// também volta ao último elemento do painel em que estava.
$("vista-conversa").addEventListener("focusout", (evento) => {
  if (!chatAberto()) return;
  const saiu = evento.target;
  setTimeout(() => {
    if (chatAberto() && !$("vista-conversa").contains(document.activeElement) && saiu.isConnected) saiu.focus();
  }, 0);
});

// Escape fecha (sem esperar a busca, que fecha o próprio Escape dela primeiro) e
// o Tab fica preso no painel enquanto ele está aberto.
window.addEventListener("keydown", (evento) => {
  if (!chatAberto()) return;
  const painel = $("vista-conversa");
  if (evento.key === "Escape" && evento.target !== $("campo-busca")) {
    evento.preventDefault();
    fecharOChat(true);
    return;
  }
  if (evento.key !== "Tab") return;
  const alvos = [...painel.querySelectorAll("button, input, textarea, select, [tabindex]:not([tabindex='-1'])")].filter(
    (el) => !el.disabled && el.getClientRects().length > 0,
  );
  if (alvos.length === 0) return;
  const primeiro = alvos[0];
  const ultimo = alvos[alvos.length - 1];
  if (!painel.contains(document.activeElement)) {
    evento.preventDefault();
    primeiro.focus();
  } else if (evento.shiftKey && document.activeElement === primeiro) {
    evento.preventDefault();
    ultimo.focus();
  } else if (!evento.shiftKey && document.activeElement === ultimo) {
    evento.preventDefault();
    primeiro.focus();
  }
});

/**
 * O miolo da ligação FORA DA SALA (saiu pelo SAIR DA SALA ou pelo Escape, ou a
 * entrada sozinha da ligação recém-conectada está em curso, ou não deu): o
 * estado dela e as três saídas. A ligação continua aberta; sem este painel a
 * grade fechada deixava o miolo vazio.
 */
let leiturasDoFora = 0;
async function desenharForaDaSala() {
  const esta = ++leiturasDoFora;
  const daAbertura = aberturasDaVistaPessoal;
  const naVista = variasSessoes() ? sessoesNaTela.find((s) => s.na_vista) : null;
  // O nome do contato; sem nome, o código da ligação.
  const quem = naVista ? (naVista.nome ?? "").trim() || naVista.ligacao || nomeDaSessao(naVista) : "";
  $("ligacao-fora-erro").hidden = true;
  $("ligacao-entrar").hidden = true;
  $("ligacao-reabrir").hidden = true;
  // Feita daqui, desliga; recebida na minha sala, sai desta ligação. O comando
  // é o mesmo dos dois lados (`encerrar_sessao`, só desta sessão): o rótulo
  // não promete encerrar para todos, que é o `encerrar_a_ligacao`, da sala.
  $("ligacao-encerrar").textContent =
    naVista?.ligacao != null ? FRASES_DAS_SESSOES.desligar : FRASES_DAS_SESSOES.sairDestaLigacao;
  // **A entrada sozinha em curso** (`entrarSozinhoNaSala`): o painel diz que
  // está entrando, e não oferece ENTRAR por cima dela. DESLIGAR e VOLTAR ficam.
  if (entradaSozinha?.estado === "entrando" && entradaSozinha.sessao === vistaPessoalAberta) {
    $("ligacao-fora-estado").textContent = FRASES_DAS_SESSOES.entrandoNaSala(quem);
    return;
  }
  $("ligacao-fora-estado").textContent = FRASES_DAS_SESSOES.lendoASala;
  // **A ocupação REAL**, lida do retrato: o painel não supõe que saiu.
  let sentado = null;
  try {
    const quadro = await invoke("snapshot");
    sentado = (quadro?.voice_rooms ?? []).some((sala) => sala.occupied_by_us);
  } catch {
    sentado = null;
  }
  // Só a leitura mais nova, DA MESMA abertura da vista pessoal que a pediu,
  // escreve. O contador sobe a cada transição (entrar, sair, voltar), então a
  // resposta atrasada de outra sessão, ou da primeira visita à mesma sessão,
  // é descartada; a vista vigente tem a leitura dela, pedida ao entrar. (Não
  // é a época da vista: ela sobe de propósito no meio da própria troca.)
  if (esta !== leiturasDoFora || daAbertura !== aberturasDaVistaPessoal) return;
  const frase =
    sentado === true
      ? FRASES_DAS_SESSOES.aindaNaSala(quem)
      : sentado === false
        ? FRASES_DAS_SESSOES.foraDaSala(quem)
        : FRASES_DAS_SESSOES.semLeitura;
  $("ligacao-fora-estado").textContent = `${frase} ${FRASES_DAS_SESSOES.soEstaSessao}`;
  // ENTRAR só para quem comprovadamente saiu; quem ainda está sentado (ou não
  // se sabe) volta à grade, sem entrar de novo.
  $("ligacao-entrar").hidden = sentado !== false;
  $("ligacao-reabrir").hidden = sentado === false;
  // **A entrada sozinha que não deu** diz por quê, ao lado do ENTRAR: a falha
  // não some num aviso do console. Quem já está sentado não a vê mais.
  const falhou = falhaDaEntradaSozinha?.sessao === vistaPessoalAberta ? falhaDaEntradaSozinha.frase : null;
  if (sentado === true && falhou) falhaDaEntradaSozinha = null;
  if (sentado !== true && falhou) {
    $("ligacao-fora-erro").textContent = falhou;
    $("ligacao-fora-erro").hidden = false;
  }
}

/**
 * Entra na sala da ligação (a sala tem uma só); a falha SOBE, e quem chama a
 * mostra. Devolve `false` quando a pessoa desistiu na pergunta da chamada
 * noutro aparelho (protocolo 20, `camada-outro-aparelho.js`).
 */
async function entrarNaSalaDaLigacao() {
  const quadro = await invoke("snapshot");
  const sala = quadro?.voice_rooms?.[0];
  if (!sala) throw "SemSalaDaLigacao";
  if (
    typeof perguntarAntesDeTomarAChamada === "function" &&
    !(await perguntarAntesDeTomarAChamada(quadro, sala.id))
  ) {
    return false;
  }
  await invoke("enter_voice_room", { voiceRoom: sala.id, senha: null });
  return true;
}

// ------------------------------------------- a ligação entra direto na chamada
//
// **Pedido do dono**: «A partir do momento que você atendeu, já deveria entrar
// na chamada automaticamente.» Quem LIGOU (depois de a outra pessoa atender) e
// quem ATENDEU entram sozinhos na sala de voz da ligação, sem a parada no
// painel «fora da sala». O clique de LIGAR ou de ATENDER é o gesto de entrar
// na conversa; num servidor comum a regra de sempre continua (`inserirPlug`,
// em `tela-auth.js`: o canal abre sozinho, a sala de voz não).
//
// Três passos, e cada um tem dono:
//
// 1. **O gesto arma** (`armarAEntradaSozinha`): só o LIGAR
//    (`irParaOServidorNativo` com `ligar`) e o ATENDER (`entrarNaSalaAoAtender`),
//    pelo alvo que eles discam. Uma ligação aberta por uma linha da lista de
//    servidores, ou pela trilha, não arma nada.
// 2. **A entrada pede** (`inserirPlug` → `marcarAEntradaSozinha`), quando a
//    sessão que conectou naquele alvo é uma ligação. O pedido vale por pouco
//    tempo (`PRAZO_DO_PEDIDO_MS`) e cai se a pessoa vai a outra sessão antes
//    de a vista da ligação abrir: voltar mais tarde não repõe ninguém.
// 3. **A vista entra** (`entrarSozinhoNaSala`), quando abre para essa sessão,
//    ou na hora, se já estava aberta com o painel de fora. O pedido é gasto na
//    primeira tentativa: quem SAI da sala depois continua na ligação, com o
//    painel e o ENTRAR, e não é reposto sozinho, porque sair foi escolha dela.
//
// A entrada é a mesma do ENTRAR NA SALA (`entrarNaSalaDaLigacao`): o foco de
// voz muda como muda pelo botão, e nada além disso. Ela tem prazo
// (`prazoDaEntradaSozinhaMs`), e a falha — ou o prazo — aparece no painel, com
// a frase e o botão para tentar de novo; na página, o áudio aberto no LIGAR é
// solto quando a entrada termina sem a pessoa na sala.

/** O LIGAR ou o ATENDER que acabou de acontecer: `{ alvo, ate }`, ou `null`. */
let entradaArmada = null;

/** Quanto a armada espera a ligação abrir: o tempo de tocar, com folga. */
const PRAZO_DA_ARMADA_MS = 5 * 60 * 1000;

/** Quanto o pedido espera a vista da ligação abrir. */
const PRAZO_DO_PEDIDO_MS = 15 * 1000;

/** Quanto a entrada sozinha espera (a sala, e na página o microfone) antes de desistir. */
let prazoDaEntradaSozinhaMs = 12 * 1000;

/** O pedido de entrar sozinho: `{ sessao, estado: "pendente" | "entrando", ate }`, ou `null`. */
let entradaSozinha = null;

/** A última entrada sozinha que não deu: `{ sessao, frase }`, para o painel de fora; ou `null`. */
let falhaDaEntradaSozinha = null;

/** O gesto (LIGAR, ATENDER) que vai discar `alvo` arma a entrada sozinha. Devolve a armada. */
function armarAEntradaSozinha(alvo) {
  entradaArmada = { alvo: String(alvo ?? ""), ate: Date.now() + PRAZO_DA_ARMADA_MS };
  return entradaArmada;
}

/** A tentativa da armada terminou sem abrir sessão: ela cai. */
function desarmarAEntradaSozinha(armada) {
  if (entradaArmada === armada) entradaArmada = null;
}

/** A entrada que terminou em `endereco` veio de um LIGAR ou ATENDER ainda valendo? */
function entradaEstaArmada(endereco) {
  return entradaArmada !== null && entradaArmada.alvo === String(endereco ?? "") && Date.now() <= entradaArmada.ate;
}

/** Gasta a armada da entrada em `endereco`: responde se ela existia. */
function gastarAEntradaArmada(endereco) {
  if (!entradaEstaArmada(endereco)) return false;
  entradaArmada = null;
  return true;
}

/** Solta, na página, o áudio do LIGAR da ligação `sessao` (no app, nada). */
function soltarOAudioDoLigarDe(sessao) {
  if (typeof soltarOAudioDaLigacaoDaSessao === "function") soltarOAudioDaLigacaoDaSessao(sessao);
}

/** O pedido que cai sem ter entrado (venceu, ou a pessoa foi a outra sessão). */
function largarOPedidoDeEntrar() {
  const pedido = entradaSozinha;
  if (!pedido || pedido.estado !== "pendente") return;
  entradaSozinha = null;
  soltarOAudioDoLigarDe(pedido.sessao);
}

/** O pedido ainda vale para a vista aberta? Vencido, cai aqui. */
function pedidoDeEntrarValendo() {
  const pedido = entradaSozinha;
  if (!pedido || pedido.estado !== "pendente") return false;
  if (Date.now() > pedido.ate) {
    largarOPedidoDeEntrar();
    return false;
  }
  return pedido.sessao === vistaPessoalAberta;
}

/**
 * Pede a entrada sozinha na sala de voz da ligação `sessao` (o `SessaoId`),
 * que acabou de conectar por um LIGAR ou ATENDER. Com a vista pessoal já aberta
 * nela, entra agora; senão, a abertura da vista entra (`abrirAVistaPessoal`), e
 * a lista é relida para ela abrir já.
 */
function marcarAEntradaSozinha(sessao) {
  if (typeof sessao !== "number") return;
  const pedido = { sessao, estado: "pendente", ate: Date.now() + PRAZO_DO_PEDIDO_MS };
  entradaSozinha = pedido;
  // O pedido vence sozinho, mesmo que a vista da ligação nunca abra (a pessoa
  // já estava noutra sessão): ele cai, e o áudio do LIGAR com ele.
  setTimeout(() => {
    if (entradaSozinha === pedido) largarOPedidoDeEntrar();
  }, PRAZO_DO_PEDIDO_MS);
  if (falhaDaEntradaSozinha?.sessao === sessao) falhaDaEntradaSozinha = null;
  if (vistaPessoalAberta === sessao) {
    entrarSozinhoNaSala(aberturasDaVistaPessoal).catch((falha) => console.warn("entrar sozinho na sala:", falha));
  } else {
    aoMudarUmaSessao();
  }
}

/**
 * A entrada sozinha nem começou, e a pessoa precisa saber: a frase fica para o
 * painel de fora da ligação `sessao` (se a vista dela é mesmo a pessoal).
 */
function avisarQueNaoEntrouSozinho(sessao, frase) {
  if (typeof sessao !== "number") return;
  soltarOAudioDoLigarDe(sessao);
  falhaDaEntradaSozinha = { sessao, frase };
  if (vistaPessoalAberta === sessao) desenharForaDaSala();
}

/**
 * A sala de voz em que a pessoa está noutra sessão, `{ nome }`, ou `null`. Pela
 * lista das sessões (`na_sala_de_voz`), no app e na página. Sem o contrato das
 * sessões há uma sessão só, e `null`; a pergunta que falha não deixa entrar
 * sem saber (a falha sobe, e o painel diz por quê).
 */
async function outraSalaDeVoz(sessao) {
  const lidas = await invoke("sessoes");
  if (!Array.isArray(lidas)) return null;
  const outra = lidas.find((s) => s?.carimbo?.sessao !== sessao && s?.na_sala_de_voz);
  return outra ? { nome: nomeDaSessao(outra) } : null;
}

/** A frase de uma falha de entrar na sala da ligação (do ENTRAR, e da entrada sozinha). */
function fraseDaFalhaDaSala(falha) {
  return falha === "SemSalaDaLigacao" ? FRASES_DAS_SESSOES.semSalaDaLigacao : fraseDeErro(falha);
}

/** A frase do painel para uma entrada sozinha que não deu. */
function fraseDaEntradaSozinha(falha) {
  const frases = FRASES_DAS_SESSOES.naoEntrouSozinho;
  if (falha?.semAudio === "microfone") return frases.semMicrofone;
  if (falha?.semAudio) return frases.semSom;
  if (falha?.outraSala !== undefined) return frases.outraSala(falha.outraSala);
  if (falha?.noutroAparelho !== undefined) return FRASES_DO_OUTRO_APARELHO.entradaSozinha(falha.noutroAparelho);
  if (falha?.outraVista) return frases.outraVista;
  if (falha?.prazo === "conferindo") return frases.prazoDoMicrofone;
  if (falha?.prazo) return frases.prazo;
  return frases.recusada(fraseDaFalhaDaSala(falha));
}

/**
 * **Entra sozinho na sala da ligação na vista**, se ela tem o pedido. Já
 * sentado, só abre a grade. No navegador, antes, confere o áudio aberto no
 * clique de LIGAR (`conferirOAudioDaLigacao`, em `ponte-web.js`): sem ele a
 * entrada não acontece, e o painel diz por quê.
 *
 * Com prazo: a leitura, a pergunta do microfone do navegador e a resposta da
 * sala não esperam para sempre. Estourado, é falha como as outras (painel,
 * frase, ENTRAR). Uma entrada que o servidor confirma depois do prazo redesenha
 * o painel pela ocupação real («continua na sala», VOLTAR À CHAMADA).
 *
 * No fim, se a vista aberta ainda é a desta ligação — mesmo que a pessoa tenha
 * ido a outra sessão e voltado no meio —, a tela segue a ocupação real: a grade
 * com a pessoa dentro, o painel com o ENTRAR sem ela.
 */
async function entrarSozinhoNaSala(abertura) {
  const pedido = entradaSozinha;
  if (!pedido || pedido.estado !== "pendente" || pedido.sessao !== vistaPessoalAberta) return;
  pedido.estado = "entrando";
  // O painel com «Entrando na sala…» (nunca o miolo vazio), sem o ENTRAR.
  mostrarOQueFicaForaDaGrade();
  let etapa = "lendo";
  // O prazo que estoura antes do pedido à sala para o trabalho ali: a pessoa
  // não entra depois de a tela ter dito que não entrou.
  let desistiu = false;
  // **A sala é a da sessão do pedido, e de mais nenhuma** (o `invoke` carimba
  // cada comando com a vista do instante, `base.js`): depois de cada espera, a
  // vista e a época têm de ser as do começo. A pessoa que foi a outra sessão,
  // ou à entrada, no meio não entra em sala nenhuma.
  const epoca = epocaDaVista;
  const naVistaAinda = () =>
    epocaDaVista === epoca && vistaDaJanela.sessao === pedido.sessao && vistaPessoalAberta === pedido.sessao;
  const trabalho = (async () => {
    const quadro = await invoke("snapshot");
    if (desistiu) return;
    if (!naVistaAinda()) throw { outraVista: true };
    if ((quadro?.voice_rooms ?? []).some((sala) => sala.occupied_by_us)) return;
    const sala = quadro?.voice_rooms?.[0];
    if (!sala) throw "SemSalaDaLigacao";
    etapa = "conferindo";
    const semAudio = typeof conferirOAudioDaLigacao === "function" ? await conferirOAudioDaLigacao() : null;
    if (desistiu) return;
    if (semAudio) throw { semAudio };
    // **Quem está numa sala de voz de outra sessão não é tirado dela sozinho**:
    // entrar aqui levaria a voz para cá e a tiraria de lá (fronteiras §5), e é
    // a pessoa quem troca, pelo ENTRAR NA SALA.
    const outra = await outraSalaDeVoz(pedido.sessao);
    if (desistiu) return;
    if (outra) throw { outraSala: outra.nome };
    // **Nem da chamada noutro aparelho da mesma conta** (protocolo 20): entrar
    // aqui a tiraria de lá sem perguntar. O ENTRAR NA SALA pergunta.
    const noutro = quadro?.chamada_noutro_aparelho ?? null;
    if (noutro) throw { noutroAparelho: noutro.aparelho ?? "" };
    if (!naVistaAinda()) throw { outraVista: true };
    etapa = "entrando";
    // Sem espera nenhuma entre a conferência acima e o carimbo deste comando.
    await invoke("enter_voice_room", { voiceRoom: sala.id, senha: null });
  })();
  let relogio = null;
  const prazo = new Promise((_, estourou) => {
    relogio = setTimeout(() => {
      if (etapa !== "entrando") desistiu = true;
      estourou({ prazo: etapa });
    }, prazoDaEntradaSozinhaMs);
  });
  let falha = null;
  try {
    await Promise.race([trabalho, prazo]);
  } catch (erro) {
    falha = erro ?? "SemSalaDaLigacao";
  } finally {
    clearTimeout(relogio);
  }
  // Gasto: uma segunda entrada só pelo ENTRAR NA SALA.
  if (entradaSozinha === pedido) entradaSozinha = null;
  if (falha !== null) {
    console.warn("a entrada sozinha na sala da ligação não deu:", falha);
    falhaDaEntradaSozinha = { sessao: pedido.sessao, frase: fraseDaEntradaSozinha(falha) };
    if (falha?.prazo === "entrando") {
      // O pedido à sala já saiu: se ela confirmar depois, a abertura é da sala
      // (e se recusar, a ponte a solta); o painel segue a ocupação real.
      trabalho.then(
        () => { if (vistaPessoalAberta === pedido.sessao) desenharForaDaSala(); },
        () => {},
      );
    } else {
      trabalho.catch(() => {});
      // Na página, a abertura do LIGAR não fica de pé sem a pessoa na sala.
      soltarOAudioDoLigarDe(pedido.sessao);
    }
  }
  // A vista é outra sessão: a volta a esta lê a ocupação na abertura dela.
  if (vistaPessoalAberta !== pedido.sessao) return;
  if (falha !== null) {
    desenharForaDaSala();
    return;
  }
  // A grade abre pela abertura da vista de agora (a de antes, ou a da volta).
  if (abertura !== aberturasDaVistaPessoal) {
    const quadro = await invoke("snapshot").catch(() => null);
    if (vistaPessoalAberta !== pedido.sessao) return;
    if (!(quadro?.voice_rooms ?? []).some((sala) => sala.occupied_by_us)) {
      desenharForaDaSala();
      return;
    }
  }
  await abrirChamada();
}

$("ligacao-entrar").addEventListener("click", async () => {
  const erro = $("ligacao-fora-erro");
  erro.hidden = true;
  // O clique é a pessoa tentando: a frase da entrada sozinha já foi lida.
  falhaDaEntradaSozinha = null;
  entradaSozinha = null;
  // A grade abre SÓ se a entrada deu certo; a falha aparece aqui, com a frase.
  try {
    // Desistir na pergunta da chamada noutro aparelho fica no painel, sem erro.
    if ((await entrarNaSalaDaLigacao()) === false) return;
  } catch (falha) {
    erro.textContent = fraseDaFalhaDaSala(falha);
    erro.hidden = false;
    return;
  }
  await abrirChamada();
});

$("ligacao-reabrir").addEventListener("click", () => {
  abrirChamada().catch((falha) => console.warn("a chamada da ligação:", falha));
});

async function desligarALigacao() {
  const naVista = variasSessoes() ? sessoesNaTela.find((s) => s.na_vista) : null;
  if (!naVista?.carimbo) return;
  fecharOChat(false);
  // SÓ esta sessão (`encerrar_sessao` com o carimbo dela, o caminho da lista da
  // entrada). Nunca `encerrar_a_ligacao`, que fecha a sala pessoal desta máquina
  // para todos. Sai da vista antes, sem ejetar as outras.
  irParaAEntradaSemSair();
  try {
    await invoke("encerrar_sessao", { carimbo: naVista.carimbo });
  } catch (falha) {
    console.warn("encerrar a ligação:", falha);
  } finally {
    await recarregarSessoes();
  }
}

// O painel de fora e a barra chamam o MESMO gesto: sai só desta sessão.
$("ligacao-encerrar").addEventListener("click", desligarALigacao);
$("ligacao-desligar").addEventListener("click", desligarALigacao);

/**
 * O código de quem hospeda a ligação que está na tela (ADR 0068): o de quem
 * foi chamado, quando a ligação saiu daqui (`ligacao`, o metadado do Rust), ou
 * o desta máquina, quando ela foi atendida na própria sala (`onde: "Pessoal"`).
 * `null` quando a sessão não é ligação, ou o código não se lê.
 */
async function codigoDeQuemHospeda(naVista) {
  if (naVista?.ligacao != null) return { codigo: String(naVista.ligacao), meu: false };
  if (naVista?.onde !== "Pessoal") return null;
  const meu = await invoke("meu_codigo").catch((falha) => {
    console.warn("meu_codigo:", falha);
    return null;
  });
  return meu ? { codigo: String(meu), meu: true } : null;
}

/**
 * **CONVIDAR** (ADR 0068): copia o link do código de quem hospeda esta ligação,
 * e diz o que copiou. A terceira pessoa entra ligando para esse código, e quem
 * hospeda atende: o botão não põe ninguém dentro sozinho.
 *
 * Três caminhos de cópia, os do `copiarLink` da portaria: a área de
 * transferência, o `execCommand` (que a WebView do macOS aceita quando a
 * primeira é negada) e, sem nenhum dos dois, o link selecionado num campo à
 * vista, com a tecla do sistema dita. **A falha é dita, e não some.**
 */
async function convidarParaALigacao() {
  const dito = $("ligacao-convidar-dito");
  const campo = $("ligacao-convidar-link");
  const dizer = (frase, comOCampo) => {
    dito.hidden = false;
    dito.textContent = frase;
    campo.hidden = !comOCampo;
  };
  const naVista = variasSessoes() ? sessoesNaTela.find((s) => s.na_vista) : null;
  const dono = await codigoDeQuemHospeda(naVista);
  if (!dono) {
    dizer(FRASES_DAS_SESSOES.convidarSemCodigo, false);
    return;
  }
  const link = `seele://@${dono.codigo}`;
  campo.value = link;
  // À vista antes de selecionar: o `execCommand` copia a seleção de um campo
  // que existe na tela.
  campo.hidden = false;
  campo.select();
  let copiou = false;
  if (navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(link);
      copiou = true;
    } catch (falha) {
      console.warn("copiar o link da ligação pela área de transferência:", falha);
    }
  }
  if (!copiou) {
    try {
      copiou = document.execCommand("copy");
    } catch (falha) {
      console.warn("copiar o link da ligação pelo comando antigo:", falha);
    }
  }
  if (copiou) {
    dizer(FRASES_DAS_SESSOES.convidarCopiou(link, dono.meu), false);
    return;
  }
  const mac = navigator.platform.toUpperCase().includes("MAC");
  dizer(FRASES_DAS_SESSOES.convidarNaoCopiou(mac ? "Cmd+C" : "Ctrl+C"), true);
  campo.select();
}

$("ligacao-convidar").addEventListener("click", () => {
  convidarParaALigacao().catch((falha) => console.warn("Convidar:", falha));
});

$("ligacao-voltar").addEventListener("click", () => {
  // Às outras sessões, que a entrada lista com a volta para cada uma.
  abrirMaisUmaSessao(null);
});

/**
 * Abre a vista pessoal pela OCUPAÇÃO REAL da sala: a grade só abre com a pessoa
 * sentada numa sala de voz desta sessão.
 *
 * **A ligação que acabou de ser feita ou atendida entra direto** (pedido do
 * dono): com o pedido da entrada (`marcarAEntradaSozinha`), a vista entra na
 * sala sozinha e abre a grade (`entrarSozinhoNaSala`). Sem o pedido — a pessoa
 * saiu da sala, ou volta a uma ligação aberta pela trilha —, o painel de fora,
 * com ENTRAR NA SALA e DESLIGAR, sem entrar sozinha e sem mexer no foco de voz.
 * Os guardas são os de sempre: a época e a sessão da vista.
 */
async function abrirAVistaPessoal(abertura) {
  if (pedidoDeEntrarValendo()) {
    await entrarSozinhoNaSala(abertura);
    return;
  }
  // Primeiro o painel (nunca o miolo vazio); a grade o substitui se a leitura
  // confirmar que a pessoa está na sala.
  mostrarOQueFicaForaDaGrade();
  let sentado = null;
  try {
    const quadro = await invoke("snapshot");
    sentado = (quadro?.voice_rooms ?? []).some((sala) => sala.occupied_by_us);
  } catch {
    sentado = null;
  }
  // Amarrada à sessão da vista pessoal que a pediu: se a vista saiu dela (ou
  // foi para outra ligação) enquanto o retrato vinha, o resultado é descartado.
  if (abertura !== aberturasDaVistaPessoal) return;
  if (sentado === true) await abrirChamada();
}

/** A sessão cuja vista pessoal abriu a grade da chamada, ou `null`. */
let vistaPessoalAberta = null;

/** Sobe a cada transição da vista pessoal: guarda monotônico das leituras. */
let aberturasDaVistaPessoal = 0;

/** O nome que a tela dá a uma sessão. */
function nomeDaSessao(s) {
  return (s?.nome ?? "").trim() || s?.endereco || "servidor sem nome";
}

/**
 * O nome da sessão que tem a voz, quando ela NÃO é a mostrada; senão `null`.
 * É o que o operador usa para dizer aonde a tecla e o microfone vão.
 */
function vozNoutraSessao() {
  if (!variasSessoes()) return null;
  const comAVoz = sessoesNaTela.find((s) => s.foco_de_voz);
  const daVista = sessoesNaTela.find((s) => s.na_vista);
  return comAVoz && daVista && comAVoz !== daVista ? nomeDaSessao(comAVoz) : null;
}

/** Quem quer redesenhar quando as sessões mudam (a casca do celular). */
const aoMudaremAsSessoes = [];

/**
 * O que se vê, em palavras, para quem não tem a trilha à vista: «<servidor>
 * · N ABERTAS», ou `null` com uma sessão só.
 */
function rotuloDaSessaoNaVista() {
  if (!variasSessoes() || sessoesNaTela.length < 2) return null;
  const daVista = sessoesNaTela.find((s) => s.na_vista);
  return daVista ? FRASES_DAS_SESSOES.naVistaDoCelular(nomeDaSessao(daVista), sessoesNaTela.length) : null;
}

/** As sessões em modo de várias: o contrato respondeu com uma lista. */
function variasSessoes() {
  return Array.isArray(sessoesNaTela);
}

/** Os endereços abertos, que o histórico da trilha não repete. */
function alvosAbertos() {
  return new Set(variasSessoes() ? sessoesNaTela.map((s) => s.endereco) : []);
}

/** `base.js` chama ao desviar um evento ou recusar uma resposta de outra sessão. */
function aoMudarUmaSessao() {
  if (releituraMarcada) return;
  releituraMarcada = setTimeout(() => {
    releituraMarcada = null;
    recarregarSessoes().catch((falha) => console.warn("sessões:", falha));
  }, 150);
}

/** A leitura mais recente: uma resposta velha não sobrescreve a lista nova. */
let leiturasDasSessoes = 0;

/** Relê as sessões e o servidor no ar, e redesenha o que depende deles. */
async function recarregarSessoes() {
  const leitura = ++leiturasDasSessoes;
  const epoca = epocaDaVista;
  let lidas = null;
  try {
    lidas = await invoke("sessoes");
  } catch {
    lidas = null;
  }
  let hospedado = null;
  try {
    hospedado = await invoke("meu_servidor");
  } catch {
    hospedado = null;
  }
  // Uma leitura iniciada antes de SAIR/trocar/abrir outra chegada não fala da
  // vista de agora. Aplica as duas respostas juntas e só a leitura mais nova.
  if (leitura !== leiturasDasSessoes || epoca !== epocaDaVista) return;
  sessoesNaTela = Array.isArray(lidas) ? lidas : null;
  hospedadoNaTela = hospedado;
  if (variasSessoes()) {
    sessoesConhecidas = new Set(sessoesNaTela.map((s) => s.carimbo?.sessao));
    const chavesDeIcones = new Set(sessoesNaTela.map((s) => chaveDoIcone(s.carimbo)));
    for (const chave of iconesDasSessoes.keys()) if (!chavesDeIcones.has(chave)) iconesDasSessoes.delete(chave);
    // A escolha de palco guardada de uma sessão que já não está aberta sai.
    if (typeof podarOPalco === "function") podarOPalco(sessoesNaTela.map((s) => s.carimbo));
    for (const s of sessoesNaTela) if (s.carimbo) anotarGeracao(s.carimbo);
    // A janela abriu com uma sessão já na vista (a recarga da página, ou a
    // bancada): a vista vem da lista.
    const naVista = sessoesNaTela.find((s) => s.na_vista);
    if (naVista && vistaDaJanela.sessao === null) porNaVista(naVista.carimbo);
  }
  if (aTrilhaMudou()) desenharSessoes();
  desenharAVozDasSessoes();
  desenharSessoesNaEntrada();
  desenharAVistaPessoal();
}

/** O que a trilha mostrava na última releitura: ver [`aTrilhaMudou`]. */
let trilhaDasSessoes = null;

/**
 * Se a releitura trouxe algo que a trilha mostra (2.0.9).
 *
 * Cada evento de outro servidor pede uma releitura, e quase todas voltam
 * iguais. Refazer as placas assim mesmo recriava a imagem e o banner de cada
 * uma, várias vezes por segundo, com a sala parada. A comparação é da lista
 * inteira que o Rust mandou (nome, vista, voz, enlace, não lidas, «mudou»), do
 * servidor no ar e dos ícones já carregados: o que chegar de novo num campo
 * qualquer redesenha.
 *
 * Quem muda a trilha por outro caminho chama `desenharSessoes` direto, como
 * sempre: esta porta é só da releitura.
 */
function aTrilhaMudou() {
  const agora = {
    lista: JSON.stringify([sessoesNaTela, hospedadoNaTela]),
    moldura: $("tela-sessao").dataset?.moldura,
    icones: (sessoesNaTela ?? []).map((s) => iconeDaSessao(s.carimbo)),
  };
  const antes = trilhaDasSessoes;
  trilhaDasSessoes = agora;
  return antes === null || antes.lista !== agora.lista || antes.moldura !== agora.moldura
    || antes.icones.length !== agora.icones.length || antes.icones.some((icone, i) => icone !== agora.icones[i]);
}

// ----------------------------------------------------------------- a trilha

/** Uma placa da trilha: a sigla (ou a imagem), as marcas, e o nome inteiro. */
function placaDaSessao(s, legenda) {
  const linha = elemento("li");
  const botao = elemento("button", "trilha-item trilha-outro trilha-sessao");
  botao.type = "button";
  botao.dataset.sessao = String(s.carimbo?.sessao ?? "");
  botao.dataset.enlace = s.enlace ?? "online";
  const aqui = s.onde && s.onde !== "Outro";
  const rotulo = FRASES_DAS_SESSOES.placa({
    nome: s.nome, endereco: s.endereco, enlace: s.enlace, naoLidas: s.nao_lidas ?? 0,
    voz: s.foco_de_voz, aqui, naVista: s.na_vista, sala: s.na_sala_de_voz,
  });
  let letras = s.nome ? sigla(s.nome) : siglaDoAlvo(s.endereco ?? "");
  if (legenda !== undefined) {
    // A placa sem imagem do Ramal usa duas letras. Preservar a sigla
    // de duas palavras (OA, RP) e o número que distingue um endereço.
    if (s.nome && letras.length > 2) letras = [...s.nome.trim()].slice(0, 2).join("").toUpperCase();
    botao.dataset.ramalNome = legenda;
    chaveNaLista.set(linha, `sessao:${botao.dataset.sessao}`);
  }
  vestirItemDaTrilha(botao, letras, rotulo, iconeDaSessao(s.carimbo));
  if (s.na_vista) {
    botao.classList.add("trilha-atual");
    botao.setAttribute("aria-current", "true");
  }
  // As marcas: palavra curta e número, e nunca só a cor.
  if (s.foco_de_voz) botao.append(elemento("span", "trilha-marca trilha-marca-voz", FRASES_DAS_SESSOES.marcaVoz));
  if (aqui) botao.append(elemento("span", "trilha-marca trilha-marca-aqui", FRASES_DAS_SESSOES.marcaAqui));
  if ((s.nao_lidas ?? 0) > 0) {
    botao.append(elemento("span", "trilha-naolidas", FRASES_DAS_SESSOES.naoLidas(s.nao_lidas)));
  } else if (s.mudou) {
    botao.append(elemento("span", "trilha-naolidas trilha-mudou", "•"));
  }
  if (s.enlace === "reconectando") botao.append(elemento("span", "trilha-marca trilha-marca-enlace", "↻"));
  if (s.enlace === "encerrada") botao.append(elemento("span", "trilha-marca trilha-marca-enlace", "×"));
  for (const marca of botao.querySelectorAll(".trilha-marca, .trilha-naolidas")) marca.setAttribute("aria-hidden", "true");
  linha.append(botao);
  return linha;
}

/** A placa do servidor no ar nesta máquina, no grupo NO AR. */
function placaDoHospedado(meu) {
  const linha = elemento("li");
  const botao = elemento("button", "trilha-item trilha-outro trilha-hospedado");
  botao.type = "button";
  const nome = meu.nome || "Seu servidor";
  vestirItemDaTrilha(botao, sigla(nome), FRASES_DAS_SESSOES.hospedando(nome), null);
  botao.append(elemento("span", "trilha-marca trilha-marca-noar", FRASES_DAS_SESSOES.marcaNoAr));
  botao.lastChild.setAttribute("aria-hidden", "true");
  botao.addEventListener("click", () => {
    // Já há uma conversa nele: é ela que se mostra. Senão, abre mais uma.
    irAoServidorHospedado(meu).catch((falha) => console.warn("ver o hospedado:", falha));
  });
  linha.append(botao);
  return linha;
}

/** Os três grupos da trilha, ou a trilha de sempre sem o contrato. */
function desenharSessoes() {
  const varias = variasSessoes();
  const grupos = ["trilha-sessoes-titulo", "trilha-sessoes", "trilha-recentes-titulo"];
  for (const id of grupos) porOEscondido($(id), !varias);
  porOEscondido($("trilha-server"), varias);
  // O `+` diz o que custa: com várias sessões, nada (ele soma, pela janela
  // «Adicionar um servidor» de `camada-servidores.js`); sem, entrar noutro
  // sai deste — perguntado no passo que o gasta.
  porOTitulo($("trilha-adicionar"), varias
    ? "entrar com um convite ou criar um servidor, sem sair deste"
    : "entrar com um convite ou criar um servidor; entrar noutro sai deste");
  // **Um servidor, uma placa** (0.19: o dono viu o mesmo servidor em ABERTAS,
  // com o ícone, e de novo em NO AR, só com a sigla). Com uma conversa aberta
  // no servidor que esta máquina hospeda (achada como em
  // `irAoServidorHospedado`), a placa dela já diz AQUI, e o grupo NO AR some;
  // ele só aparece quando se hospeda sem conversar nele.
  const conversaDoHospedado = varias && hospedadoNaTela
    ? sessoesNaTela.find((s) => s.onde === "Guardado" && !s.encerrada) ?? null
    : null;
  const noAr = varias && hospedadoNaTela && !conversaDoHospedado;
  porOEscondido($("trilha-hospedando-titulo"), !noAr);
  porOEscondido($("trilha-hospedando"), !noAr);
  if (!varias) return;
  const abertas = $("trilha-sessoes");
  if ($("tela-sessao").dataset?.moldura === "ramal") {
    // O ícone pode chegar entre pressionar e soltar o botão. Trocar o nó
    // nesse instante perde o clique no WebKit, além do foco do teclado.
    // O clique é delegado à lista e usa o id da sessão, como os canais.
    const nomes = sessoesNaTela.map((s) => s.nome?.trim() || FRASES_DO_RAMAL.semNome);
    const curtos = nomes.map((nome) => nome.split(/\s+/, 1)[0]);
    const frequencia = new Map();
    for (const curto of curtos) frequencia.set(curto, (frequencia.get(curto) ?? 0) + 1);
    // Evitar abreviar dois servidores até ficarem iguais. Título e nome
    // acessível permanecem inteiros.
    const placas = sessoesNaTela.map((s, i) => {
      const curto = curtos[i];
      const inteiro = frequencia.get(curto) > 1 || curto.length < 3 || nomes[i] === FRASES_DO_RAMAL.semNome;
      return placaDaSessao(s, inteiro ? nomes[i] : curto);
    });
    reconciliarALista(abertas, placas);
  } else {
    repovoar(abertas, sessoesNaTela.map((s) => placaDaSessao(s)));
  }
  repovoar($("trilha-hospedando"), noAr ? [placaDoHospedado(hospedadoNaTela)] : []);
  // O histórico sem as abertas: a trilha redesenha na próxima volta.
  trilhaDesenhada = null;
  if (typeof desenhado !== "undefined" && desenhado) desenharTrilha(desenhado);
  $("trilha-recentes-titulo").hidden = $("trilha-outros").childElementCount === 0;
}

// **A placa da sessão que já está na vista não faz nada — e quem diz qual é a
// vista é a janela (`vistaDaJanela`), e não a placa.** A trilha é um DESENHO
// da última leitura de `sessoes()`, e a leitura chega depois da troca de
// vista: depois de entrar num segundo servidor, a placa marcada como atual
// (`aria-current`) ainda era a do primeiro por 72 a 151 ms (medido em
// 11/11/2026; é a espera de 150 ms do `aoMudarUmaSessao`). O clique nela era
// engolido como «já é a vista», calado, com a vista noutra sessão — a
// `cargos-pela-tela.cjs` reprovava 8 de 24 rodadas, as em que o clique caía
// nesse intervalo.
$("trilha-sessoes").addEventListener("click", (evento) => {
  const botao = evento.target.closest("button[data-sessao]");
  if (!botao) return;
  const sessao = Number(botao.dataset.sessao);
  if (sessao === vistaDaJanela.sessao) return;
  verSessao(sessao).catch((falha) => console.warn("ver sessão:", falha));
});

// --------------------------------------- o estado transitório, por sessão
//
// **O que a pessoa estava fazendo numa sessão é DELA, e não da vista**
// (requisito da revisão do Codex). O campo, os anexos e a busca são um só na
// tela; com várias sessões, cada uma tem os seus:
//
// - o rascunho de cada canal e o campo, como estavam;
// - o anexo escolhido e ainda não mandado;
// - a busca aberta e o termo dela.
//
// Trocar de A para B guarda o de A **antes** de qualquer espera — no mesmo
// tique do clique — e esvazia a tela pelo mesmo `esquecerOEstadoDaSessao` da
// saída, que já prende (F1-vazamento, lote I-b) que o texto e o arquivo de uma
// sessão não vão no primeiro Enter da seguinte. Voltar a A põe tudo de volta:
// nada se perde calado.
//
// Os diálogos que pertencem a uma sessão fecham na troca: a moderação (um ato
// armado sobre alguém de A) e a pergunta dos MODs de uma entrada (o aceite de
// um conjunto que não é de B). Os MODs da vista param, como numa saída
// (fronteiras.md §1: os comandos de MOD são da vista). Não há citação nem
// resposta a mensagem neste produto; quando houver, ela entra aqui.

/** O estado guardado de cada sessão que saiu da vista, pelo `SessaoId`. */
const estadoPorSessao = new Map();

/**
 * **A faixa do veredito de cada sessão**, pelo `SessaoId`: `{ geracao, frase }`.
 *
 * Achado do CUA com três sessões: a faixa era uma só na janela, escrita pelo
 * último `connect`, e na vista de A mostrava PRIMEIRO CONTATO com a impressão
 * de B. Fora de `estadoPorSessao` porque ela não é guardada na saída da vista:
 * nasce na entrada (`mostrarVeredito`) e morre quando a pessoa a dispensa.
 */
const vereditoPorSessao = new Map();

/** A frase que a faixa acabou de receber, guardada com a sessão da vista. */
function guardarOVereditoDaVista(frase) {
  const sessao = vistaDaJanela.sessao;
  if (sessao === null) return;
  if (frase === null) vereditoPorSessao.delete(sessao);
  else vereditoPorSessao.set(sessao, { geracao: vistaDaJanela.geracao, frase });
}

/**
 * A faixa da sessão que volta à vista, se foi apurada NESTA geração: uma
 * reconexão é outro aperto de mão, e o veredito de antes não fala dele.
 */
function vereditoDaSessao(sessao, geracao) {
  const guardado = vereditoPorSessao.get(sessao);
  return guardado && guardado.geracao === geracao ? guardado.frase : null;
}

/** Guarda, de forma síncrona, o que a sessão mostrada tem na tela. */
function guardarOEstadoDaVista(sessao) {
  if (sessao === null || sessao === undefined) return;
  // Só uma tela desenhada daquela sessão tem o que guardar: a de transição
  // (escondida, ou já esvaziada) nunca sobrescreve o que ficou guardado.
  if ($("tela-sessao").hidden || desenhado === null) return;
  // A resposta ou a edição em andamento não atravessa a troca de sessão: uma
  // edição devolve o rascunho ao campo, e é ele que se guarda — e não o corpo
  // de uma mensagem já gravada, que voltaria como texto a enviar de novo.
  largarOModoDeCompor();
  guardarRascunho();
  estadoPorSessao.set(sessao, {
    rascunhos: new Map(rascunhos),
    campo: $("campo-mensagem").value,
    anexo: anexoPendente,
    busca: { aberta: !$("form-busca").hidden, termo: $("campo-busca").value },
  });
}

/** Põe de volta o que a sessão tinha, depois de ela ser desenhada. */
function restaurarOEstadoDaVista(sessao) {
  // Os cargos guardam o deles (`cargos.js`): reabrem como estavam, se estavam.
  if (typeof cargosAoVoltarAVista === "function") cargosAoVoltarAVista(sessao);
  // E o palco, a escolha de transmissão desta sessão nesta geração.
  if (typeof restaurarOPalco === "function") restaurarOPalco(sessao, vistaDaJanela.geracao);
  // E a faixa do veredito desta sessão, e não a da última que entrou.
  pintarVeredito(vereditoDaSessao(sessao, vistaDaJanela.geracao));
  const guardado = estadoPorSessao.get(sessao);
  estadoPorSessao.delete(sessao);
  if (!guardado) return;
  rascunhos.clear();
  for (const [linha, texto] of guardado.rascunhos) rascunhos.set(linha, texto);
  restaurarRascunho();
  // O campo vale mais que o rascunho do canal: é o que estava escrito.
  if (guardado.campo && $("campo-mensagem").value !== guardado.campo) {
    $("campo-mensagem").value = guardado.campo;
  }
  if (guardado.anexo) guardarAnexo(guardado.anexo);
  if (guardado.busca.aberta) {
    $("form-busca").hidden = false;
    $("botao-buscar").setAttribute("aria-expanded", "true");
    $("campo-busca").value = guardado.busca.termo;
  }
}

/** Fecha o que pertence à sessão que sai da vista. */
function fecharOQueEDaSessao() {
  // Os cargos (G): a camada aberta, a aba e o rascunho ficam guardados com a
  // sessão que sai (a vista ainda é ela), e voltam com ela.
  if (typeof cargosAoSairDaVista === "function") cargosAoSairDaVista(vistaDaJanela.sessao);
  // A barra da busca: o `esquecerOEstadoDaSessao` zera o termo, e a barra
  // aberta ficava à vista em B, vazia, como se fosse uma busca de B.
  $("form-busca").hidden = true;
  $("botao-buscar").setAttribute("aria-expanded", "false");
  if (typeof abandonarModeracao === "function") abandonarModeracao();
  if (typeof fecharAceiteDeMods === "function" && !$("mods-aceite").hidden) fecharAceiteDeMods();
  if (typeof encerrarOAmbienteDosMods === "function") encerrarOAmbienteDosMods("troca-de-vista");
  // O palco: a imagem da sessão que sai da vista não fica na tela da outra,
  // e a ESCOLHA dela (VER, NÃO VER) fica guardada com ela — a sessão continua.
  if (typeof ocultarOPalco === "function") ocultarOPalco(vistaDaJanela.sessao, vistaDaJanela.geracao);
  // A faixa do veredito: é da chave da sessão que sai, e fica guardada com ela.
  pintarVeredito(null);
}

/**
 * **Troca a vista para uma sessão**: nenhuma conexão cai. O estado de topo da
 * tela é da sessão mostrada (o canal aberto, o rascunho, a conversa): o da que
 * sai é GUARDADO e a tela esvaziada, no mesmo tique do clique; o da que entra
 * volta depois de ela ser desenhada.
 */
async function verSessao(sessao) {
  const esta = ++trocasDeVista;
  // Ir a outra sessão antes de a vista da ligação abrir larga o pedido de
  // entrar sozinho nela: a volta, mais tarde, não repõe ninguém.
  if (entradaSozinha?.estado === "pendente" && entradaSozinha.sessao !== sessao) largarOPedidoDeEntrar();
  // **O estado da que sai é guardado UMA vez, no começo da primeira troca**
  // (revisão do Codex, defeito 3). Um segundo clique antes de a primeira troca
  // responder (A → B → C) achava a tela já vazia e sobrescrevia o rascunho
  // guardado de A com nada. Enquanto há troca em curso, a tela é de transição,
  // e nada dela é guardado.
  if (trocaEmCurso === null) {
    const saindo = vistaDaJanela.sessao;
    trocaEmCurso = { de: saindo };
    if (saindo !== null && saindo !== sessao) {
      // **Antes da espera**: daqui até o `ver_sessao` responder, um Enter no
      // campo não pode levar o texto de A. A tela fica vazia, e o texto guardado.
      guardarOEstadoDaVista(saindo);
      fecharOQueEDaSessao();
      esquecerOEstadoDaSessao();
    }
  }
  let entrada;
  try {
    entrada = await invoke("ver_sessao", { sessao });
  } catch (falha) {
    // Uma troca superada por outra mais nova não faz nada: a mais nova decide.
    if (falha?.VistaSuperada || esta !== trocasDeVista) return;
    // A última troca falhou: a tela volta para a sessão de onde se saiu, com
    // o que era dela.
    const de = trocaEmCurso?.de ?? null;
    trocaEmCurso = null;
    if (de !== null && vistaDaJanela.sessao === de) restaurarOEstadoDaVista(de);
    throw falha;
  }
  if (esta !== trocasDeVista) return;
  trocaEmCurso = null;
  for (const tela of document.querySelectorAll("section.tela")) tela.hidden = true;
  $("tela-sessao").hidden = false;
  entrarNaGeracao(entrada?.geracao ?? entrada?.vista ?? 0);
  if (entrada?.snapshot) desenhar(entrada.snapshot);
  restaurarOEstadoDaVista(sessao);
  trilhaDesenhada = null;
  const epoca = epocaDaVista;
  await recarregarSessoes();
  if (esta !== trocasDeVista || epoca !== epocaDaVista || vistaDaJanela.sessao !== sessao) return;
  abrirTela("tela-sessao", FRASES_DAS_SESSOES.trocando(nomeDaSessao(sessoesNaTela?.find((s) => s.carimbo?.sessao === sessao))));
}

/**
 * Abre mais uma sessão, pela entrada: as outras ficam conectadas. A entrada é
 * o caminho que já diz tudo o que pode dar errado numa chegada (a etapa, a
 * portaria, a recusa), e ela mostra as conversas abertas para voltar.
 */
function abrirMaisUmaSessao(alvo, apelido) {
  irParaAEntradaSemSair();
  if (alvo) conectar(alvo, apelido).catch((falha) => console.warn("conectar:", falha));
}

/**
 * Leva à entrada **sem sair de sessão nenhuma**: guarda o que a vista tinha e
 * mostra a entrada, onde a etapa, a recusa e o CANCELAR de uma chegada nova
 * aparecem. Quem soma uma sessão (o `+`, o ATENDER, o LIGAR de dentro de uma
 * sessão) passa por aqui, e nunca por `ejetar`, que derruba a sessão na vista.
 */
function irParaAEntradaSemSair() {
  // Receber/começar outra chegada vence qualquer retorno de vista em voo.
  // As sessões e o foco de voz continuam abertos no backend.
  epocaDaVista += 1;
  trocasDeVista += 1;
  trocaEmCurso = null;
  // O que a sessão mostrada tinha fica guardado com ela, e a tela vazia: a
  // entrada nova é desenhada sem o rascunho nem o anexo de outra.
  const saindo = vistaDaJanela.sessao;
  if (saindo !== null && !$("tela-sessao").hidden) {
    guardarOEstadoDaVista(saindo);
    fecharOQueEDaSessao();
    esquecerOEstadoDaSessao();
  }
  for (const tela of document.querySelectorAll("section.tela")) tela.hidden = true;
  $("tela-boot").hidden = false;
  voltarParaTela("tela-boot");
  desenharSessoesNaEntrada();
}

// ------------------------------------------------------------------- a voz

/**
 * **Onde está a voz, sem tela própria** (Interface 2.0). A linha «Sua voz está
 * em…» com o TRAZER A VOZ PARA CÁ saiu: entrar numa sala de outro servidor é o
 * que traz a voz (`alternarCanal`, `tela-sessao.js`), como no Discord, e o
 * painel da chamada acima do nome diz onde ela está — e leva até lá
 * (`painel-chamada.js`; no celular, a faixa de voz). Olhar outro servidor não
 * mexe na voz. Aqui sobra avisar quem desenha a partir das sessões.
 */
function desenharAVozDasSessoes() {
  // Com a voz aberta em alguma sessão, nada se anima na entrada (`camada-sala.css`).
  porODado(document.documentElement, "vozAberta",
    variasSessoes() && sessoesNaTela.some((s) => s.foco_de_voz && s.na_sala_de_voz) ? "sim" : "nao");
  // Quem mais desenha a partir das sessões (a casca do celular diz em toda aba
  // qual servidor se vê, e a faixa de voz dela mostra a chamada de outro
  // servidor): avisado aqui, sem este arquivo saber de casca nenhuma.
  for (const aoMudar of aoMudaremAsSessoes) aoMudar();
}

/**
 * A sessão que tem a voz numa sala, quando ela **não** é a da vista: a chamada
 * que está noutro servidor. `null` com uma sessão só, fora de sala, ou com a
 * chamada aqui.
 */
function chamadaEmOutraSessao() {
  if (!variasSessoes()) return null;
  return sessoesNaTela.find((s) => s.foco_de_voz && s.na_sala_de_voz && !s.na_vista) ?? null;
}

// ---------------------------------------------- a queda que volta sozinha

/**
 * **«Você ficou para trás; reconectando…»** (o `CaiuComMotivo` do B: a
 * despedida recuperável, carimbada pela sessão e pela geração que caiu; na
 * web, o mesmo evento, emitido pela ponte). A conexão volta sozinha com
 * geração nova, e não há tela de fim: uma linha discreta diz o que houve, e
 * some quando a geração nova da MESMA sessão está no ar.
 *
 * Por sessão: `caidas` guarda, para cada sessão que caiu, a geração que caiu e
 * o motivo. A linha só aparece para a sessão na vista; a das outras é a placa.
 */
const caidas = new Map();

function desenharALinhaDaQueda() {
  const linha = $("sessao-ficou-para-tras");
  const queda = caidas.get(vistaDaJanela.sessao);
  // A cada retrato da vista, e quase sempre sem queda nenhuma: só o que mudou.
  porOEscondido(linha, !queda);
  porOTexto(linha, queda
    ? FRASES_DAS_SESSOES.ficouParaTras[queda.motivo] ?? FRASES_DAS_SESSOES.ficouParaTras.outro
    : "");
}

/** O retrato da vista: a geração nova no ar apaga a linha da que caiu. */
function desenharFicouParaTras(snapshot) {
  const sessao = snapshot?.carimbo?.sessao ?? vistaDaJanela.sessao;
  const queda = caidas.get(sessao);
  if (queda) {
    const geracao = snapshot?.carimbo?.geracao ?? vistaDaJanela.geracao ?? 0;
    if (snapshot?.link === "Online" && geracao > queda.geracao) caidas.delete(sessao);
  }
  desenharALinhaDaQueda();
}

listen("seele://event", ({ payload }) => {
  const caiu = payload?.CaiuComMotivo;
  if (!caiu || vistaDaJanela.sessao === null) return;
  // O `listen` da casca só entrega aqui o evento da sessão na vista, e da
  // geração de pé: é ela que caiu.
  caidas.set(vistaDaJanela.sessao, { geracao: vistaDaJanela.geracao ?? 0, motivo: caiu.reason ?? null });
  desenharALinhaDaQueda();
}).catch(() => {});

// ----------------------------------------------------------------- a entrada

/**
 * **As conversas abertas, na entrada**: no cartão do servidor de cada uma
 * (`desenharAsSessoesNosCartoes`, em `camada-servidores.js`). Até a 2.0.3 era
 * uma segunda lista embaixo dos cartões, com os mesmos servidores, o endereço e
 * o VOLTAR e o SAIR de cada um; o dono a achou sem sentido (04/12), e ela saiu.
 */
function desenharSessoesNaEntrada() {
  if (typeof desenharAsSessoesNosCartoes === "function") desenharAsSessoesNosCartoes();
}

// ------------------------------------------------------------ os sinais

// O Rust avisa quando uma placa muda (§4: `seele://sessoes`); o laço lento é
// a rede de segurança de uma ponte que ainda não avisa.
listen("seele://sessoes", () => aoMudarUmaSessao()).catch(() => {});
setInterval(() => {
  if (!$("tela-sessao").hidden || !$("tela-boot").hidden) aoMudarUmaSessao();
}, 2000);
new MutationObserver(() => {
  if (!$("tela-boot").hidden) desenharSessoesNaEntrada();
}).observe($("tela-boot"), { attributes: true, attributeFilter: ["hidden"] });
recarregarSessoes().catch(() => {});
// Uma vez mais quando a página termina de carregar: quem se inscreveu em
// `aoMudaremAsSessoes` (scripts carregados depois deste) recebe o primeiro.
document.addEventListener("DOMContentLoaded", () => {
  recarregarSessoes().catch(() => {});
});
