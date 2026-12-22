// SEELE — compartilhar a tela (`#compartilhar`).
//
// A caixa que escolhe **o que** sai desta máquina e **até onde** ele sobe. Ela
// não desenha o que está saindo: isso é do palco, em `tela-chamada.js`, e a
// divisão é de propósito — o que está saindo tem de continuar legível com esta
// caixa fechada.
//
// ---- o que este arquivo não decide ----
//
// O teto. A decisão de 22/08 da spec de compartilhamento (§5.1) o escreve como
//
//     min(caminho de quem HOSPEDA × 60% ÷ N espectadores,
//         caminho de quem COMPARTILHA × 60%,
//         a escolha da pessoa)
//
// e as duas primeiras linhas são medidas que esta janela não tem. O que sai
// daqui é a terceira, e ela é **teto e nunca piso** (§5): o sistema continua
// livre para ficar abaixo, e o palco mostra o resultado ao lado do pedido.
//
// ---- por que a permissão é um comando à parte da lista ----
//
// `fontes_de_tela` devolve vazio quando o sistema recusou, e vazio também é a
// resposta de uma máquina que não tem o que oferecer. Sem `permissao_de_tela`
// esta caixa teria de adivinhar entre as duas, e uma lista vazia sem motivo é
// um beco.
//
// ---- o que vem de fora ----
//
// `anunciar`, `focavel`, `elemento`, `repovoar` e `invoke` são de `base.js`;
// `fraseDeErro` e `FRASES` são de `frases.js`. `nomeDaResolucao` é declarada
// **aqui** e lida por `tela-chamada.js`, do mesmo jeito que aquele arquivo já lê
// `medido` de `tela-sessao.js` — os scripts dividem um escopo só (ADR 0019).
//
// ---- o que esta caixa deixou de guardar ----
//
// Os limites que ela mandou. Eles moravam aqui, numa variável desta janela, e
// morriam com ela: uma recarga no meio de uma transmissão apagava metade da
// comparação que o §5 obriga — o que está saindo ao lado do que foi pedido — e
// o palco escrevia travessão sobre uma tela que continuava saindo. Agora o
// pedido volta em `Snapshot::tela.pedido`, guardado do lado que sobrevive à
// janela, que é o mesmo lado que o manda ao codificador.

"use strict";

/** Onde o teclado estava quando esta caixa abriu. */
let focoAntesDeCompartilhar = null;

/**
 * A fonte que a pessoa escolheu na lista, ou `null`.
 *
 * Número e não texto porque é isso que `compartilhar_tela` recebe. O `id` de
 * uma fonte é um `u64` do lado de lá e um `double` deste, o que dá 2^53 de
 * folga — mais do que qualquer identificador de janela dos três sistemas usa, e
 * ainda assim uma folga e não uma garantia. Se um dia um sistema devolver um
 * identificador maior que isso, o sintoma é uma fonte que não abre e nada
 * dizendo por quê.
 */
let fonteArmada = null;

/**
 * **A lista que a caixa desenha, e o único cache nativo em que `fonteArmada`
 * significa algo.** O `id` de uma fonte é a POSIÇÃO dela na lista que
 * `fontes_de_tela` devolveu (`seele-core/src/video.rs`: monitores e janelas com
 * `enumerate`, as janelas na ordem z do Windows), e cada `fontes_de_tela` troca o
 * cache nativo por índices NOVOS. Por isso a enumeração é uma coisa e o
 * redesenho da caixa é outra:
 *
 * - **redesenhar** (o clique na fonte, a troca de qualidade, a de som, o evento
 *   da tela) só repinta sobre esta lista, sem relistar: o cache nativo continua
 *   o mesmo em que a pessoa escolheu;
 * - **relistar** só onde é preciso (a abertura, depois de pedir a permissão,
 *   depois de baixar o módulo), e toda relista DESARMA a escolha antes de
 *   chamar `fontes_de_tela`. O título da janela não prova que é o mesmo alvo
 *   (uma fecha, outra com o mesmo título aparece), então a escolha nunca é
 *   reencontrada por nome: a pessoa escolhe de novo.
 */
let fontesDaAbertura = [];

/** Se a última enumeração deu certo (uma lista vazia por falha não ganha frase). */
let listouAsFontes = true;

/** Quantas relistas foram pedidas e ainda não acabaram: com alguma, o COMEÇAR não sai. */
let relistasPendentes = 0;

/** Quantas vezes a escolha foi desarmada por uma relista (o COMEÇAR confere a sua). */
let geracaoDaLista = 0;

/** Se um COMEÇAR está em curso (um segundo toque não começa outro). */
let comecando = false;

/**
 * **A fila única** de tudo o que fala com a lista nativa: a relista
 * (`fontes_de_tela`) e o começo (`parar_de_compartilhar` + `compartilhar_tela`).
 * Uma relista pedida no meio do começo espera ele acabar, e um começo nunca
 * cai entre a escolha e a relista que a trocou.
 */
let filaDeTela = Promise.resolve();

function naFilaDeTela(tarefa) {
  const feita = filaDeTela.then(tarefa);
  filaDeTela = feita.then(() => {}, () => {});
  return feita;
}

/**
 * **A tela do app de Android** (botao-tela-android, sobre a ponte do t19c).
 *
 * No celular não há lista de telas nem caixa de escolha: o Android mostra o
 * aviso dele («Começar a transmitir?»), e a pessoa escolhe lá. Por isso o
 * COMPARTILHAR (`operador-vista`), quando a ponte nativa diz que pode, chama
 * esta função no lugar do `abrirCompartilhar`. O PARAR é o de sempre
 * (`parar_de_compartilhar`): a captura do Android para junto.
 *
 * Os limites são os da prova do t19c: 720p de teto, 30 quadros, nitidez e o
 * som dos outros apps (o do jogo; a voz da chamada o Android nunca entrega).
 */
const LIMITES_DA_TELA_DO_CELULAR = Object.freeze({
  banda_bps: null,
  altura_maxima: 720,
  quadros_maximos: 30,
  prioridade: "nitidez",
  com_som: true,
});

/** Se esta janela é o app de Android que mostra a tela pelo aviso do sistema. */
function telaPeloCelular() {
  return globalThis.CELULAR_NATIVO?.podeMostrarTela === true;
}

/**
 * Se o aviso do Android está aberto, esperando a pessoa. Um segundo toque
 * nesse meio tempo não abre outro: o botão diz que espera (`data-pedindo`).
 */
let telaDoCelularPedida = false;

/**
 * Pede a tela ao Android e espera a resposta da pessoa.
 *
 * Responde `true` (a tela está no ar), `false` (a pessoa recusou no aviso, ou
 * já havia um pedido aberto: não é erro e ninguém diz nada) ou rejeita com o
 * `ConnectionError` de sempre, que quem chamou transforma em frase.
 */
async function mostrarATelaDoCelular() {
  if (telaDoCelularPedida) return false;
  telaDoCelularPedida = true;
  const botao = document.getElementById("operador-vista");
  botao?.setAttribute("data-pedindo", "sim");
  try {
    const noAr = await naFilaDeTela(() => CELULAR_NATIVO.mostrarTela(LIMITES_DA_TELA_DO_CELULAR));
    // Recomeçou: a queda de antes já disse o que tinha a dizer.
    if (noAr === true) esquecerAQuedaDaTela();
    return noAr === true;
  } finally {
    telaDoCelularPedida = false;
    botao?.removeAttribute("data-pedindo");
  }
}

/** O que a caixa diz quando uma relista desarmou a escolha de alguém. */
const ESCOLHA_DESARMADA =
  "A lista de telas mudou. Escolha de novo.";

/**
 * Qual fonte está no ar agora, quando a transmissão é desta pessoa.
 *
 * **O retrato não sabe.** `TelaEmCurso` diz de quem é, que altura e que taxa
 * estão saindo, e não diz **o quê** está sendo mostrado — o servidor encaminha
 * bytes e nunca soube que monitor eles são. Quem sabe é esta casca, porque foi
 * ela que escolheu.
 *
 * Serve para uma coisa só: não deixar `TROCAR` recomeçar a transmissão para a
 * mesma fonte. Recomeçar corta a imagem de quem assiste por um instante, e
 * fazer isso para chegar onde já se estava é o botão trabalhando contra quem o
 * apertou.
 *
 * Não sobrevive a uma queda, e não precisa: uma transmissão não volta sozinha
 * depois de uma reconexão — é decisão do `Motor::lembrar`, e pôr a tela de
 * alguém no ar sem que ninguém tenha apertado nada seria pior.
 */
let fonteEmCurso = null;

/**
 * A última resposta do sistema sobre gravar a tela, ou `null` antes da primeira.
 *
 * Guardada aqui e lida pela chamada porque é ela que decide se o botão
 * COMPARTILHAR A TELA existe: `NaoSeSabe` quer dizer que esta compilação não
 * tem como perguntar ao sistema, e uma casca que recebe isso **não desenha o
 * controle** — é a mesma resposta que `Snapshot::caminho` dá com `None`.
 *
 * Conferida ao abrir a chamada e depois de cada pedido, e não num laço: uma
 * permissão de sistema muda quando alguém vai aos ajustes, o que não acontece
 * duas vezes por segundo.
 */
let permissaoDeTela = null;

/**
 * A última falha que esta caixa tem para mostrar, ou `null`.
 *
 * Guardada em vez de escrita direto no nó porque a caixa se redesenha depois de
 * cada aperto: escrever no nó faria o próprio redesenho que segue a recusa
 * apagá-la, e quem apertou ficaria com um botão que não fez nada e nenhuma
 * frase dizendo por quê.
 */
let erroDeTela = null;

/**
 * Se a decisão guardada do macOS foi apagada por REDEFINIR A PERMISSÃO nesta
 * janela. Com ela, a caixa só oferece reabrir: este processo continua com a
 * resposta velha até lá (o macOS só a refaz quando o app reabre), e pedir de
 * novo daqui seria o botão que não faz nada.
 */
let permissaoRedefinida = false;

/** O que a última saída da permissão fez, para dizer na caixa, ou `null`. */
let feitoNaPermissao = null;

/** Se uma saída da permissão está em curso (um segundo toque não roda outra). */
let saidaDaPermissaoEmCurso = false;

/** Pergunta ao sistema o que ele responde sobre gravar a tela, e guarda. */
async function conferirPermissaoDeTela() {
  try {
    permissaoDeTela = await invoke("permissao_de_tela");
  } catch (falha) {
    // Sem sessão não há a quem perguntar, e isso não é uma resposta sobre
    // permissão nenhuma: o controle fica de fora até haver.
    if (falha !== "NotConnected") console.warn("permissao_de_tela:", falha);
    permissaoDeTela = null;
  }
  return permissaoDeTela;
}

/**
 * Se esta janela deve oferecer o controle de compartilhar.
 *
 * `null` — ainda não perguntado — conta como não: um botão que aparece meio
 * segundo depois da tela é um botão que ninguém viu chegar, e a chamada
 * pergunta antes de desenhar pela primeira vez.
 */
function temControleDeTela() {
  return permissaoDeTela !== null && permissaoDeTela !== "NaoSeSabe";
}

/** A casca está no navegador, com a ponte web no lugar do Tauri. */
function telaPeloNavegador() {
  return typeof PONTE_NO_LUGAR_DO_TAURI !== "undefined" && PONTE_NO_LUGAR_DO_TAURI;
}

/**
 * **Sem tela para compartilhar, dito no próprio botão** (caso 12): o
 * COMPARTILHAR do rodapé fica à vista, marcado como indisponível
 * (`aria-disabled`), com o porquê no nome e no `title`; o clique abre a caixa,
 * que diz o mesmo. `null` enquanto há controle, ou enquanto não se perguntou.
 */
function porQueNaoHaTela() {
  // No app de Android a tela vem do aviso do sistema (`mostrarATelaDoCelular`),
  // e não da lista de telas que o `permissao_de_tela` do computador responde.
  if (telaPeloCelular()) return null;
  if (permissaoDeTela !== "NaoSeSabe") return null;
  return telaPeloNavegador() ? FRASES_DA_TELA_NO_NAVEGADOR.palco
    : "Não dá para compartilhar a tela neste computador.";
}

/**
 * O que uma altura de imagem se chama para quem lê.
 *
 * Declarada aqui e usada também pelo palco. A lista fechada do §5 é 1080p,
 * 720p e 540p; o `${altura}p` cobre qualquer outra que o codificador escolha
 * por baixo, porque o teto é da pessoa e o que sai é do sistema.
 */
function nomeDaResolucao(altura) {
  return `${altura}p`;
}

/**
 * O que dizer sobre a permissão do sistema, por resposta.
 *
 * `Concedida` não tem entrada e não é esquecimento: repetir «está tudo certo» a
 * cada abertura é ensinar a não ler a linha no dia em que ela não estiver.
 *
 * A frase de `Negada` nomeia dois sistemas porque eles pedem coisas diferentes
 * de quem lê. No macOS o TCC não pergunta duas vezes e o conserto é fora deste
 * app; no Linux quem decide é o compositor, e ele volta a perguntar sozinho.
 * Uma frase só mandaria metade das pessoas ao lugar errado.
 */
// A resposta do macOS é **guardada pelo processo**, e isso decide o que estas
// frases precisam dizer.
//
// `CGPreflightScreenCaptureAccess` responde uma vez e repete a mesma resposta
// até o app reabrir. Quem concede nos Ajustes com o SEELE aberto vê a tela
// continuar dizendo que não tem permissão, e lê isso como app quebrado — foi o
// que aconteceu no primeiro teste de campo da 0.7.10, depois de a chave do
// `Info.plist` já estar no lugar.
//
// Por isso as duas frases que precedem uma concessão mandam reabrir, e não só a
// de recusa: quem chega pelo caminho «ainda não pediu» e resolve pelos ajustes
// cai no mesmo cache.
//
// **E `Negada` é, no macOS, o estado em que se fica.** A 1.0.0 nunca o
// mostrava: o pedido voltava negado, a consulta seguinte dizia «ainda não
// perguntada» por cima, e a caixa voltava a oferecer o mesmo pedido, sem fim
// (relato do dono em 13/11/2026: «fica num loop infinito»). Agora a consulta
// do núcleo guarda o não (`seele-core/src/video.rs`, `MemoriaDoPedidoDeTela`),
// esta tabela tira o botão de pedir e põe as saídas no lugar: os passos nos
// Ajustes, abrir a página, redefinir a permissão e reabrir. `saidas` diz quais:
// `"todas"`, ou `"reabrir"` depois de redefinir.
const PERMISSAO_DE_TELA = {
  NaoPerguntada: {
    get diz() {
      return ambienteDasInstrucoes() === "macos"
        ? FRASES_DA_GRAVACAO_DE_TELA.ainda.diz
        : "O SEELE ainda não tem permissão para mostrar sua tela";
    },
    // Sem `**` nem nenhuma outra marcação: isto é escrito com `textContent`
    // (ver `mostrarPermissao`), então marcação aparece literal na tela. Foi o
    // que aconteceu aqui.
    get nota() {
      return ambienteDasInstrucoes() === "macos"
        ? FRASES_DA_GRAVACAO_DE_TELA.ainda.nota
        : ambienteDasInstrucoes() === "web" ? "Escolha a tela no seletor do navegador e permita o compartilhamento."
        : "Quando o sistema perguntar, permita que o SEELE mostre sua tela.";
    },
    pedir: true,
  },
  // Esta compilação não tem como perguntar ao sistema. A chamada nem desenha o
  // botão que abre esta caixa nesse caso; a entrada existe para quando a
  // resposta mudar entre a conferência e a abertura, que é o único jeito de
  // alguém chegar aqui e não poder fazer nada.
  NaoSeSabe: {
    diz: "Não dá para compartilhar a tela",
    nota:
      "",
    pedir: false,
  },
  Negada: {
    get diz() {
      return ambienteDasInstrucoes() === "macos"
        ? FRASES_DA_GRAVACAO_DE_TELA.negada.diz
        : "O sistema bloqueou o compartilhamento de tela";
    },
    get nota() {
      const ambiente = ambienteDasInstrucoes();
      if (ambiente === "macos") return FRASES_DA_GRAVACAO_DE_TELA.negada.nota;
      if (ambiente === "windows") return "Libere o SEELE nas Configurações do Windows, em Privacidade, e tente de novo.";
      if (ambiente === "web") return "Libere o compartilhamento de tela nas permissões deste navegador e escolha a tela de novo.";
      return "Libere o compartilhamento de tela nos ajustes do sistema e tente de novo.";
    },
    pedir: false,
    // Só o macOS tem a página, a permissão guardada e a resposta presa ao
    // processo; nos outros sistemas estes botões não teriam o que fazer.
    get saidas() {
      return ambienteDasInstrucoes() === "macos" ? "todas" : null;
    },
  },
};

/**
 * O que a caixa diz sobre a permissão agora: a entrada de `PERMISSAO_DE_TELA`,
 * a do navegador que não compartilha, ou — depois de REDEFINIR A PERMISSÃO — a
 * que só manda reabrir. `undefined` quando não há o que dizer (concedida).
 */
function oQueDizerDaPermissao(permissao) {
  // No navegador, «não sabe» é do navegador, e não desta versão (caso 12).
  if (permissao === "NaoSeSabe" && telaPeloNavegador()) {
    return { diz: FRASES_DA_TELA_NO_NAVEGADOR.diz, nota: FRASES_DA_TELA_NO_NAVEGADOR.nota, pedir: false };
  }
  // A decisão antiga foi apagada e o processo ainda não reabriu: pedir daqui
  // não muda a resposta, e mostrar de novo os passos dos Ajustes mandaria
  // consertar o que já foi consertado.
  if (permissaoRedefinida && permissao !== "Concedida" && ambienteDasInstrucoes() === "macos") {
    const { diz, nota } = FRASES_DA_GRAVACAO_DE_TELA.redefinida;
    return { diz, nota, pedir: false, saidas: "reabrir" };
  }
  return PERMISSAO_DE_TELA[permissao];
}

// ------------------------------------------------------------------- desenho

/**
 * A caixa inteira, a partir do que a máquina e a sessão respondem agora.
 *
 * Três perguntas e nesta ordem: a permissão, porque ela explica uma lista
 * vazia; a lista; e o snapshot, porque é ele que diz se já há transmissão nesta
 * sala e de quem ela é.
 */
async function desenharCompartilhar({ relistar = false, relistaComecada = false } = {}) {
  // A relista desarma a escolha e trava o COMEÇAR **antes** de qualquer espera.
  // `abrirCompartilhar` já a começou antes de mostrar a caixa.
  if (relistar && !relistaComecada) comecarARelista();
  let permissao;
  try {
    permissao = await conferirPermissaoDeTela();
    desenharPermissaoDeTela(permissao);
    await desenharModuloDeTela();
  } catch (falha) {
    if (relistar) relistasPendentes -= 1;
    throw falha;
  }
  if (relistar) await relistarAsFontes();
  desenharFontesDeTela(fontesDaAbertura, permissao, listouAsFontes);
  await desenharSomDaCaptura();

  let snapshot = null;
  try {
    snapshot = await invoke("snapshot");
  } catch (falha) {
    if (falha !== "NotConnected") console.warn("snapshot:", falha);
  }
  desenharBotoesDeTela(snapshot);
  desenharUsoJusto(snapshot);
}

/**
 * Pede uma relista: a escolha sai de cena **antes** de `fontes_de_tela` ser
 * chamado, e o COMEÇAR fica desabilitado até a lista nova chegar. Quem tinha uma
 * escolha é avisado de que precisa de outra.
 */
function comecarARelista() {
  geracaoDaLista += 1;
  relistasPendentes += 1;
  if (fonteArmada !== null) erroDeTela = ESCOLHA_DESARMADA;
  fonteArmada = null;
  // O `id` da fonte no ar era de uma lista que vai ser trocada.
  fonteEmCurso = null;
  $("compartilhar-comecar").disabled = true;
}

/**
 * A enumeração, na fila: a única chamada de `fontes_de_tela` da interface. Guarda
 * a lista que a caixa vai desenhar (a mesma do cache nativo), e destrava o
 * COMEÇAR quando a última relista pendente acaba.
 */
function relistarAsFontes() {
  return naFilaDeTela(async () => {
    try {
      await enumerarAsFontes();
    } finally {
      relistasPendentes -= 1;
    }
  });
}

/** A chamada a `fontes_de_tela`: ela REPÕE o cache nativo, e só ela o repõe. Sempre na fila. */
async function enumerarAsFontes() {
  try {
    fontesDaAbertura = await invoke("fontes_de_tela");
    listouAsFontes = true;
  } catch (falha) {
    fontesDaAbertura = [];
    listouAsFontes = false;
    mostrarErroDeTela(falha);
  }
}

/**
 * **A lista conta como consumida depois de QUALQUER tentativa de
 * `compartilhar_tela`** (sucesso, falha ou o parar do TROCAR que falhou).
 *
 * `fonte_escolhida`, em `seele-ffi`, tira a fonte do cache nativo
 * (`swap_remove`), e com o cache vazio ENUMERA sozinho, com índices novos: a
 * lista que esta caixa guardou já não é o cache. Com uma fonte só o cache fica
 * vazio e um segundo início cairia em qualquer janela que a reenumeração
 * trouxesse; com várias, o `id` escolhido pode ter saído. Então, na mesma fila e
 * antes de qualquer outro início, a escolha sai de cena e a lista é lida de novo
 * (o que repõe o cache). O `parar_de_compartilhar` não mexe no cache.
 *
 * O `id` da fonte no ar também era da lista consumida, e sem reencontrá-la por
 * título (que não prova que é o mesmo alvo) a marca «já no ar» não sobrevive.
 */
async function consumirAListaERelistar() {
  geracaoDaLista += 1;
  fonteArmada = null;
  fonteEmCurso = null;
  relistasPendentes += 1;
  try {
    await enumerarAsFontes();
  } finally {
    relistasPendentes -= 1;
  }
}

/**
 * O bloco do módulo de vídeo, ou nada quando não há o que baixar.
 *
 * `null` cobre os dois casos em que não há oferta a fazer — já está instalado, e
 * este sistema não tem módulo publicado. A caixa some nos dois, e é o certo:
 * quem está no Linux não ganha nada vendo um botão que não tem o que buscar.
 */
async function desenharModuloDeTela() {
  const bloco = $("compartilhar-modulo");
  let oferta = null;
  try {
    oferta = await invoke("modulo_de_video_a_baixar");
  } catch (falha) {
    console.warn("modulo_de_video_a_baixar:", falha);
  }
  bloco.hidden = !oferta;
  if (!oferta) return;

  // O tamanho arredondado, e a origem inteira. Meio megabyte é uma decisão que
  // se toma sem pensar; «um componente» não é.
  const mb = (oferta.bytes / (1024 * 1024)).toFixed(1).replace(".", ",");
  $("compartilhar-modulo-onde").textContent = `${mb} MB · de ${oferta.url}`;
}

/** O bloco da permissão, ou nada quando não há o que dizer sobre ela. */
function desenharPermissaoDeTela(permissao) {
  const bloco = $("compartilhar-permissao");
  const dito = oQueDizerDaPermissao(permissao);
  bloco.hidden = !dito;
  $("compartilhar-pedir").hidden = !dito || !dito.pedir;
  // A saída de quem já permitiu e não funciona (`camada-refazer-tela.js`): só
  // no macOS, onde a permissão fica presa à assinatura da versão anterior.
  $("compartilhar-ja-permiti").hidden = !dito || !dito.pedir || ambienteDasInstrucoes() !== "macos";
  desenharSaidasDaPermissao(dito ? dito.saidas ?? null : null);
  if (!dito) return;

  $("compartilhar-permissao-diz").textContent = dito.diz;
  $("compartilhar-permissao-nota").textContent = dito.nota;
  $("compartilhar-permissao-nota").hidden = !dito.nota;
}

/**
 * As saídas de quem o macOS negou: `"todas"` (os passos e os três botões),
 * `"reabrir"` (só o REABRIR, depois de redefinir) ou `null` (nada).
 *
 * Com uma em curso, os três botões ficam desabilitados: abrir os Ajustes e
 * redefinir ao mesmo tempo não é pedido que alguém faça de propósito.
 */
function desenharSaidasDaPermissao(saidas) {
  $("compartilhar-permissao-saidas").hidden = !saidas;
  if (!saidas) return;
  const todas = saidas === "todas";

  const passos = $("compartilhar-permissao-passos");
  passos.hidden = !todas;
  repovoar(passos, todas
    ? FRASES_DA_GRAVACAO_DE_TELA.negada.passos.map((passo) => elemento("li", "", passo))
    : []);

  $("compartilhar-abrir-ajustes").hidden = !todas;
  $("compartilhar-redefinir").hidden = !todas;
  for (const id of ["compartilhar-abrir-ajustes", "compartilhar-redefinir", "compartilhar-reabrir"]) {
    $(id).disabled = saidaDaPermissaoEmCurso;
  }
  // O que REDEFINIR faz só interessa enquanto o botão dele está na tela.
  $("compartilhar-permissao-o-que-fazem").textContent = FRASES_DA_GRAVACAO_DE_TELA.oQueFazem;
  $("compartilhar-permissao-o-que-fazem").hidden = !todas;

  const feito = $("compartilhar-permissao-feito");
  feito.hidden = feitoNaPermissao === null;
  feito.textContent = feitoNaPermissao ?? "";
}

/**
 * A lista de monitores e janelas, ou a frase do vazio.
 *
 * Vazio tem três causas e é por isso que esta função recebe a permissão e o
 * `listou` junto: «o sistema disse não» tem conserto nos ajustes, «esta máquina
 * não ofereceu nada» não tem, e «o pedido falhou» já está escrito na linha de
 * erro. As três embaixo de uma lista vazia são indistinguíveis.
 */
/**
 * **As prévias das fontes**: a imagem de cada monitor e de cada janela, para
 * escolher pelo que se vê e não só pelo título (duas janelas do mesmo programa
 * têm o mesmo nome).
 *
 * **Sob demanda, uma por vez** (Windows, 21/12). A 2.0.7 pedia as de todas as
 * fontes ao desenhar a lista, e o núcleo abria até oito capturas juntas: no
 * Windows, com placa dedicada e monitor grande, a caixa travava enquanto a
 * pessoa tentava escolher. Agora listar não abre captura nenhuma. Cada cartão
 * que aparece na caixa entra na fila (`IntersectionObserver`), e a fila pede
 * uma prévia (`previa_de_tela`), espera a resposta e só então pede a próxima.
 * O cartão que sai de vista sai da fila. Escolher um cartão, fechar a caixa ou
 * listar de novo para a fila e cancela a que está saindo
 * (`cancelar_previas_de_tela`, que não espera nada).
 *
 * Cada prévia é da fonte pelo `id` **e** pelo nome na lista de que saiu: o `id`
 * é a posição naquela lista, e uma relista o troca de dono. Uma resposta que
 * chega depois de a lista mudar (`geracaoDaLista`) é jogada fora.
 */
const previasDasFontes = new Map();
const chaveDaPrevia = (id, nome) => `${id}\u0000${nome}`;
/** Os cartões à vista que ainda não têm prévia, na ordem em que apareceram. */
const filaDePrevias = new Map();
/** As fontes já pedidas nesta lista (com ou sem imagem): não se pede de novo. */
const previasTentadas = new Set();
let previaEmCurso = false;
let previasParadas = false;
let geracaoDasPrevias = -1;
const vigiaDosCartoes = typeof IntersectionObserver === "function"
  ? new IntersectionObserver((entradas) => {
    for (const { target: botao, isIntersecting } of entradas) {
      const chave = chaveDaPrevia(Number(botao.dataset.fonte), botao.dataset.nomeDaFonte);
      if (isIntersecting && !previasTentadas.has(chave)) filaDePrevias.set(chave, botao);
      else filaDePrevias.delete(chave);
    }
    seguirAsPrevias();
  })
  : null;

/** Recomeça a fila para a lista de agora (`geracaoDaLista`). */
function comecarAsPreviasDaLista() {
  if (geracaoDasPrevias === geracaoDaLista) return;
  geracaoDasPrevias = geracaoDaLista;
  previasDasFontes.clear();
  previasTentadas.clear();
  filaDePrevias.clear();
  previasParadas = false;
}

/** Para a fila e cancela a prévia que está saindo, sem esperar por ela. */
function pararAsPrevias() {
  previasParadas = true;
  filaDePrevias.clear();
  vigiaDosCartoes?.disconnect();
  if (previaEmCurso && !telaPeloNavegador()) invoke("cancelar_previas_de_tela").catch(() => {});
}

/** Pede a próxima prévia da fila, se não há outra saindo. */
async function seguirAsPrevias() {
  if (previaEmCurso || previasParadas || $("compartilhar").hidden) return;
  const proxima = filaDePrevias.entries().next();
  if (proxima.done) return;
  const [chave, botao] = proxima.value;
  filaDePrevias.delete(chave);
  previasTentadas.add(chave);
  const geracao = geracaoDaLista;
  const id = Number(botao.dataset.fonte);
  const nome = botao.dataset.nomeDaFonte;
  previaEmCurso = true;
  let url = null;
  try {
    url = await invoke("previa_de_tela", { id, nome });
  } catch (falha) {
    // Sem prévia o cartão segue como sempre foi: o nome e as medidas.
    console.warn("previa_de_tela:", falha);
  } finally {
    previaEmCurso = false;
  }
  // Escolher ou fechar congela os cartões: a prévia que já estava saindo e
  // volta depois disso não pinta mais nada.
  if (geracao === geracaoDaLista && !previasParadas && typeof url === "string" && url.startsWith("data:image/")) {
    previasDasFontes.set(chave, url);
    for (const cartao of $("compartilhar-fontes").querySelectorAll(".compartilhar-fonte")) {
      if (cartao.dataset.fonte === String(id) && cartao.dataset.nomeDaFonte === nome) vestirAPrevia(cartao, url);
    }
  }
  seguirAsPrevias();
}

/** Põe os cartões desenhados na vigia: os que aparecem pedem a prévia. */
function vigiarOsCartoes(lista) {
  if (!vigiaDosCartoes || previasParadas || telaPeloNavegador()) return;
  vigiaDosCartoes.disconnect();
  filaDePrevias.clear();
  for (const botao of lista.querySelectorAll(".compartilhar-fonte")) {
    if (!previasTentadas.has(chaveDaPrevia(Number(botao.dataset.fonte), botao.dataset.nomeDaFonte))) {
      vigiaDosCartoes.observe(botao);
    }
  }
}

/** Põe a prévia num cartão (ou tira a que ele tinha). */
function vestirAPrevia(botao, url) {
  // Sem prévia e sem nada posto antes: não há o que mexer no cartão.
  if (!url && botao.dataset.comPrevia !== "sim") return;
  if (url) {
    botao.style.setProperty("--previa-da-fonte", `url(${url})`);
    botao.dataset.comPrevia = "sim";
  } else {
    botao.style.removeProperty("--previa-da-fonte");
    delete botao.dataset.comPrevia;
  }
}

function desenharFontesDeTela(fontes, permissao, listou) {
  fontes = fontes.filter(fonte => fonte.largura > 0 && fonte.altura > 0
    && !/^(WindowManager|StatusIndicator|Control Center|Notification Center)$/i.test(fonte.nome));
  fontes.sort((a, b) => Number(b.monitor) - Number(a.monitor) || a.nome.localeCompare(b.nome));
  const lista = $("compartilhar-fontes");
  const vazio = $("compartilhar-sem-fonte");

  if (fontes.length === 0) {
    repovoar(lista, []);
    // Lista que nem chegou a ser pedida com sucesso não ganha frase daqui: a
    // falha já está escrita embaixo, e duas explicações para uma lista vazia é
    // uma delas estando errada.
    vazio.hidden = !listou;
    vazio.textContent =
      permissao === "Concedida"
        ? "Nenhuma tela ou janela disponível."
        : "A lista fica vazia até você permitir o compartilhamento de tela nos ajustes do sistema.";
    return;
  }

  vazio.hidden = true;
  comecarAsPreviasDaLista();
  // Rede: a lista é a mesma em que se escolheu (só uma relista a troca, e ela já
  // desarmou), mas um `id` que não está nela nunca vai ao `compartilhar_tela`.
  if (fonteArmada !== null && !fontes.some((fonte) => fonte.id === fonteArmada)) {
    fonteArmada = null;
  }

  repovoar(
    lista,
    fontes.map((fonte) => {
      const item = elemento("li");
      const botao = elemento("button", "compartilhar-fonte");
      botao.type = "button";
      botao.dataset.fonte = String(fonte.id);
      botao.dataset.nomeDaFonte = fonte.nome;
      vestirAPrevia(botao, previasDasFontes.get(chaveDaPrevia(fonte.id, fonte.nome)) ?? null);
      const armada = fonte.id === fonteArmada;
      // `aria-pressed` e a palavra `ESCOLHIDA` dizem a mesma coisa que a cor de
      // fundo diz. `specs/06-clientes-gui.md` proíbe informação transmitida só
      // por cor, e qual fonte está armada é informação.
      botao.setAttribute("aria-pressed", armada ? "true" : "false");
      botao.append(
        elemento("span", "compartilhar-fonte-nome", fonte.nome),
        elemento(
          "span",
          "compartilhar-fonte-diz",
          `${fonte.monitor ? "Tela" : "Janela"} · ${fonte.largura}×${fonte.altura}` +
            (armada ? " · escolhida" : ""),
        ),
      );
      item.append(botao);
      return item;
    }),
  );
  vigiarOsCartoes(lista);
}

/**
 * Os dois botões do rodapé.
 *
 * # «Cabe uma por vez» não era verdade
 *
 * Esta função desabilitava `COMPARTILHAR` sempre que a transmissão em curso
 * fosse de outra pessoa, com a frase «cabe uma por vez». **O servidor nunca
 * disse isso**: ele guarda várias transmissões por sala, e a admissão depende da
 * capacidade de banda — não de um limite fixo de uma pessoa. R18 da revisão da
 * v15, confirmado nos dois lados.
 *
 * O que o servidor de fato recusa é a **segunda abertura da mesma pessoa**, e é
 * essa recusa que continua de pé aqui, como `TROCAR`.
 *
 * A recusa de capacidade continua existindo e continua sendo do servidor: ela
 * chega como `ScreenShareOverHostUplink`, com a explicação, em vez de um botão
 * apagado que afirma um limite que não existe.
 */
function desenharBotoesDeTela(snapshot) {
  // **A minha**, por identidade, e não «a da sala»: `snapshot.tela` é a que esta
  // pessoa está assistindo, que pode ser a de outra pessoa enquanto a própria
  // também está no ar. ADR 0054.
  const tela = snapshot ? snapshot.minha_transmissao : null;
  const minha = Boolean(tela);

  // **O mesmo botão, e ele vira `TROCAR` enquanto a transmissão é sua.**
  //
  // Ele sumia. O comentário que estava aqui dizia que «trocar de monitor no
  // meio continua sendo parar e começar de novo, que é o que sempre foi» — e
  // era, mas isso descrevia o que a pessoa tinha de fazer, não o que a caixa
  // oferecia: com o botão escondido, o único caminho era `PARAR`, fechar,
  // reabrir e escolher de novo. Pedido assim: «quando estiver compartilhando o
  // modal de compartilhamento deve permitir a troca de janela. Hoje só permite
  // parar a transmissão.»
  //
  // Continua sendo parar e começar por baixo, porque o servidor recusa uma
  // segunda abertura da mesma pessoa — `tela_abriu` tem essa parede, e ela é o
  // que impede uma pessoa de ocupar duas vagas. O que muda é que os dois passos
  // são um gesto.
  //
  // O mesmo botão e não um terceiro: a fileira tem dois lugares e o que se faz
  // com uma fonte escolhida é sempre o mesmo — mandá-la. Que isso comece ou
  // troque é estado, e o rótulo diz qual.
  // A transmissão acabou por fora — o servidor a encerrou, a sala estourou o
  // teto, a conexão caiu. A fonte de agora deixa de existir junto, ou `TROCAR`
  // continuaria recusando a única que a pessoa quer mandar.
  if (!minha) {
    fonteEmCurso = null;
  }

  const comecar = $("compartilhar-comecar");
  const mesmaFonte = minha && fonteArmada !== null && fonteArmada === fonteEmCurso;
  // **O estado mora no botão**, e é o mesmo idioma do rodapé do operador: o
  // ouvinte é registrado uma vez, no carregamento, e o que decide o que ele faz
  // é o que este desenho escreveu. Uma variável de módulo ficaria velha sempre
  // que outra coisa mudasse a transmissão, e há caminhos que mudam.
  comecar.dataset.modo = minha ? "trocar" : "comecar";
  comecar.hidden = false;
  comecar.textContent = minha ? "Trocar" : "Compartilhar";
  comecar.disabled = !snapshot || fonteArmada === null || mesmaFonte || relistasPendentes > 0 || comecando;
  comecar.title = mesmaFonte
    ? "Esta já está sendo compartilhada. Escolha outra para trocar."
    : fonteArmada === null
      ? "escolha um monitor ou uma janela na lista acima"
      : minha
        ? "A tela atual para e a nova entra no lugar."
        : "";

  $("compartilhar-parar").hidden = !minha;

  // A recusa de estar ocupada não espera aperto nenhum: ela já é verdade, e
  // uma falha guardada de um aperto anterior vem antes dela porque é a que
  // responde ao que a pessoa acabou de fazer.
  // **Só a falha de um aperto de verdade.** A frase «cabe uma por vez» saía
  // aqui sem ninguém ter apertado nada, afirmando um limite que o servidor não
  // tem. A recusa por capacidade continua chegando dele, com a explicação dela.
  const dito = erroDeTela;
  const erro = $("compartilhar-erro");
  erro.hidden = dito === null;
  erro.textContent = dito ?? "";
}

/** Guarda uma falha para o próximo desenho escrever. */
function mostrarErroDeTela(falha) {
  erroDeTela = fraseDeErro(falha);
}

/** A resolução é teto; a adaptação à rede continua automática. */
function limitesEscolhidos() {
  return {
    banda_bps: null,
    altura_maxima: Number($("compartilhar-resolucao").value) || 720,
    quadros_maximos: Number($("compartilhar-quadros").value) || 60,
    prioridade: "nitidez",
    // R21, o controle de quem envia. Marcado por padrão; desmarcá-lo é a saída
    // que o produto oferece a quem está num sistema onde a captura leva o áudio
    // do SEELE junto — ver `desenharSomDaCaptura`.
    com_som: $("compartilhar-som").checked,
  };
}

/**
 * O que esta máquina faz com o próprio áudio ao capturar, dito antes do aperto.
 *
 * # Por que ela existe
 *
 * R21: «participantes se escutam quando alguém transmite a tela inteira». Onde o
 * sistema exclui o áudio deste processo, a frase diz isso e o assunto acaba.
 * Onde ele **não** exclui, a frase diz isso também — e é a metade que não podia
 * faltar: o review é explícito em «se não houver exclusão confiável, explicar a
 * limitação e oferecer compartilhar uma janela/aplicativo ou transmitir sem
 * áudio, sem afirmar que o eco foi resolvido».
 *
 * Lida uma vez: é propriedade da máquina e do sistema, e não muda dentro de uma
 * sessão.
 */
let somDaCapturaDito = null;
async function desenharSomDaCaptura() {
  const aviso = $("compartilhar-som-aviso");
  if (!aviso) return;
  if (PONTE_NO_LUGAR_DO_TAURI && typeof temSomDaTelaParaCodificar === "function" && !temSomDaTelaParaCodificar()) {
    const som = $("compartilhar-som");
    if (som) { som.checked = false; som.disabled = true; }
    aviso.hidden = false; aviso.dataset.exclusao = "sem-som";
    aviso.textContent = "Este navegador não envia o som do computador. Sua voz continua normal.";
    return;
  }
  // Perguntada uma vez por página: é da máquina, e o Rust também a guarda.
  // A 2.0.7 perguntava a cada desenho da caixa, e cada cartão escolhido redesenha.
  somDaCapturaDito ??= invoke("exclusao_do_som_da_captura").catch((falha) => {
    console.warn("exclusão do som da captura:", falha);
    somDaCapturaDito = null;
    return null;
  });
  const dito = await somDaCapturaDito;
  aviso.hidden = false;
  if (dito === "Excluido") {
    aviso.dataset.exclusao = "sim";
    aviso.textContent =
      "O som da chamada não entra no compartilhamento: ninguém ouve " +
      "a própria voz de volta, e você continua ouvindo todos.";
    return;
  }
  if (dito === "NaoExcluido") {
    aviso.dataset.exclusao = "nao";
    aviso.textContent =
      "O som da chamada vai junto, e as pessoas vão ouvir a própria voz de volta. " +
      "Compartilhe só uma janela ou desmarque «Incluir som».";
    return;
  }
  if (dito === "SemSomDoComputador") {
    // O Windows anterior à build 20348: ele não consegue tirar o SEELE do som,
    // e o produto prefere não mandar som a mandar a voz de todos de volta.
    const som = $("compartilhar-som");
    if (som) { som.checked = false; som.disabled = true; }
    aviso.dataset.exclusao = "sem-som-do-computador";
    aviso.textContent =
      "Este Windows não consegue separar o som da chamada do resto do computador, " +
      "então a tela vai sem o som do computador. Sua voz continua normal.";
    return;
  }
  // `SemCaptura`, ou a pergunta falhou. Nos dois casos não há o que prometer, e
  // dizer qualquer coisa sobre eco seria falar de uma captura que não existe.
  aviso.dataset.exclusao = "nao-se-sabe";
  aviso.textContent = "";
  aviso.hidden = true;
}

/**
 * A troca vale **durante** a transmissão, e os dois seletores entram por aqui.
 *
 * Nomeada e não anônima porque agora são dois: um ouvinte escrito duas vezes é
 * a segunda cópia que diverge no dia em que um dos dois ganhar um passo.
 */
async function aplicarEscolhaDeQualidade() {
  erroDeTela = null;
  try {
    const snapshot = await invoke("snapshot");
    if (snapshot?.minha_transmissao) {
      await invoke("ajustar_limites_da_tela", { limites: limitesEscolhidos() });
    }
  } catch (falha) { mostrarErroDeTela(falha); }
  await desenharCompartilhar();
}

$("compartilhar-resolucao").addEventListener("change", aplicarEscolhaDeQualidade);
$("compartilhar-quadros").addEventListener("change", aplicarEscolhaDeQualidade);

// ------------------------------------------------------------ pílulas de teto
// Resolução e quadros aparecem como pílulas: rádios nativos escritos no
// `index.html`, que o teclado já sabe percorrer com as setas. O `<select>`
// continua sendo a fonte da verdade — o que lê `limitesEscolhidos` e o que o
// resto do script escreve — e fica fora da vista e do foco; as pílulas só o
// espelham.
function sincronizarPilulas(idSelect) {
  const valor = $(idSelect).value;
  for (const radio of document.querySelectorAll(`input[name="${idSelect}-pilula"]`)) {
    radio.checked = radio.value === valor;
  }
}

function ligarPilulas(idSelect) {
  const select = $(idSelect);
  $(`${idSelect}-pilulas`).addEventListener("change", (evento) => {
    const radio = evento.target;
    if (!radio?.checked) return;
    select.value = radio.value;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  select.addEventListener("change", () => sincronizarPilulas(idSelect));
}
ligarPilulas("compartilhar-resolucao");
ligarPilulas("compartilhar-quadros");

// ---------------------------------------------------------------- uso justo
// O servidor na VPS do SEELE que passou da franquia de tráfego do mês manda o
// teto da tela (`snapshot.teto_da_tela`, protocolo 18: altura, quadros e até
// quando). O núcleo já desce a transmissão até ele (`Motor::limitar_pelo_servidor`
// no `seele-core`), e o servidor corta uma abertura acima da altura; a caixa diz
// por quê e não oferece o que não vai sair. A escolha da pessoa fica guardada:
// quando o mês vira, o teto sai e ela volta a valer sem ninguém mexer.
//
// O parágrafo nasce aqui, e não no `index.html`, ao lado do aviso do som.

/** A frase do uso justo, com os números que o servidor mandou. */
function fraseDoUsoJusto(teto) {
  return `Este servidor usou a franquia de tela do mês: a transmissão vai em ${teto.altura}p ${teto.quadros} até dia 1.`;
}

/** Diz o teto do servidor, se houver, e desabilita as pílulas acima dele. */
function desenharUsoJusto(snapshot) {
  const teto = snapshot?.teto_da_tela ?? null;
  let aviso = $("compartilhar-uso-justo");
  if (!aviso && teto) {
    const som = $("compartilhar-som-aviso");
    if (!som || typeof som.before !== "function") return;
    aviso = document.createElement("p");
    aviso.id = "compartilhar-uso-justo";
    aviso.className = "compartilhar-uso-justo";
    som.before(aviso);
  }
  if (aviso) {
    aviso.hidden = !teto;
    aviso.textContent = teto ? fraseDoUsoJusto(teto) : "";
  }
  const maximos = [
    ["compartilhar-resolucao", teto ? teto.altura : Infinity],
    ["compartilhar-quadros", teto ? teto.quadros : Infinity],
  ];
  // Uma página sem pílulas (o sandbox dos testes, que não tem `querySelectorAll`)
  // fica só com a frase.
  if (typeof document.querySelectorAll !== "function") return;
  for (const [nome, maximo] of maximos) {
    for (const radio of document.querySelectorAll(`input[name="${nome}-pilula"]`)) {
      radio.disabled = Number(radio.value) > maximo;
    }
  }
}

// ---------------------------------------------------------------- navegação

/** Abre a caixa por cima da chamada. */
async function abrirCompartilhar() {
  focoAntesDeCompartilhar = document.activeElement;
  erroDeTela = null;
  // O «os Ajustes foram abertos» é de um aperto da abertura anterior.
  feitoNaPermissao = null;
  // **A caixa aparece antes de qualquer resposta** (Windows, 21/12): a 2.0.7
  // esperava a permissão, o módulo, a lista, o som e a sessão para tirar o
  // `hidden`, e no Windows a lista e o som podiam segurar a caixa. Os cartões
  // da abertura anterior saem, e a frase diz que a lista está vindo.
  repovoar($("compartilhar-fontes"), []);
  // **A escolha da abertura anterior sai antes de a caixa aparecer** e antes de
  // qualquer espera: com a caixa à vista e a lista ainda vindo, um COMPARTILHAR
  // aceso mandaria a fonte que a pessoa já cancelou (revisão de 21/12).
  // É a mesma relista do desenho abaixo, só que começada aqui.
  comecarARelista();
  $("compartilhar-sem-fonte").textContent = "Procurando telas e janelas…";
  $("compartilhar-sem-fonte").hidden = false;
  previasParadas = false;
  $("compartilhar").hidden = false;
  // O foco na caixa e não na lista: quem abriu ainda vai ler o que a permissão
  // diz, e um leitor de tela que começasse no meio da lista não anunciaria o
  // título que diz o que é isto.
  $("compartilhar").focus();
  anunciar(
    "Compartilhar tela. Escolha uma tela ou janela e a qualidade. Esc fecha.",
  );
  try {
    const snapshot = await invoke("snapshot");
    // Quem vai ver, como a frase do protótipo: a sala de voz em que se está e o servidor.
    const sala = snapshot?.voice_rooms?.find((v) => v.occupied_by_us)?.name ?? null;
    const sub = FRASES_DO_COMPARTILHAR.quemVe(sala, snapshot?.server ?? null);
    porOTexto($("compartilhar-sub"), sub ?? "");
    porOEscondido($("compartilhar-sub"), !sub);
    // **`minha_transmissao`, e não `tela`.** A segunda é a que esta pessoa está
    // assistindo, que pode ser de outra pessoa enquanto a própria está no ar —
    // e aí a caixa restauraria os limites de um pedido que não é este. ADR 0054.
    const pedido = snapshot?.minha_transmissao?.pedido;
    if (pedido) {
      // **Os dois, e não só a resolução.** Reabrir a caixa durante uma
      // transmissão a 30 quadros e ler «60 por segundo» seria a tela mentindo
      // sobre o que está saindo — e a próxima troca de resolução mandaria os
      // 60 junto, sem ninguém ter pedido.
      $("compartilhar-resolucao").value = String(pedido.altura_maxima);
      $("compartilhar-quadros").value = String(pedido.quadros_maximos);
      $("compartilhar-som").checked = pedido.com_som !== false;
      sincronizarPilulas("compartilhar-resolucao");
      sincronizarPilulas("compartilhar-quadros");
    }
  } catch (_) { /* O desenho abaixo mostra falhas da sessão. */ }
  await desenharCompartilhar({ relistar: true, relistaComecada: true });
}

/** Fecha, devolvendo o teclado a quem abriu. */
function fecharCompartilhar() {
  $("compartilhar").hidden = true;
  // As prévias são da caixa aberta: a que está saindo é cancelada, e a
  // próxima abertura pede as de então.
  pararAsPrevias();
  previasDasFontes.clear();
  // A mesma conferência de `voltarParaTela`: a tela de baixo pode ter trocado
  // enquanto a caixa estava aberta, e `focus()` num nó fora da árvore não faz
  // nada e não reporta nada.
  if (focavel(focoAntesDeCompartilhar)) focoAntesDeCompartilhar.focus();
  focoAntesDeCompartilhar = null;
}

/**
 * Some sem devolver ninguém, e sem tocar no foco.
 *
 * A sessão pode acabar com a caixa aberta, e `mostrarFim` escolhe a tela
 * seguinte por conta própria. Mesma razão e mesma forma que `abandonarChamada`.
 */
function abandonarCompartilhar() {
  $("compartilhar").hidden = true;
  pararAsPrevias();
  focoAntesDeCompartilhar = null;
  fonteArmada = null;
  geracaoDaLista += 1;
  erroDeTela = null;
}

// ------------------------------------------------------------------- ligação

$("compartilhar-fechar").addEventListener("click", fecharCompartilhar);
$("compartilhar-cancelar").addEventListener("click", fecharCompartilhar);
fecharAoClicarFora("compartilhar", fecharCompartilhar);

/**
 * A escolha da fonte, por delegação.
 *
 * Um ouvinte na lista e não um por botão: a lista é refeita a cada desenho, e
 * um ouvinte por botão teria que ser registrado de novo a cada volta.
 */
$("compartilhar-fontes").addEventListener("click", (evento) => {
  const alvo = evento.target.closest("[data-fonte]");
  if (!alvo) return;
  // Enquanto a lista é lida de novo, os botões são da lista velha: não valem.
  if (relistasPendentes > 0) return;
  // **Escolher nunca espera prévia**: a fila para, e a que está saindo é
  // cancelada. As que já vieram continuam nos cartões.
  pararAsPrevias();
  fonteArmada = Number(alvo.dataset.fonte);
  erroDeTela = null;
  desenharCompartilhar().catch((falha) => console.warn("fontes_de_tela:", falha));
});

/**
 * Pedir a permissão, e só por aperto.
 *
 * No macOS isto abre o alerta do TCC, que só aparece uma vez na vida do app: um
 * alerta de sistema que aparece sem ninguém ter pedido é o que ensina a recusar
 * por reflexo, e daquela recusa não se volta de dentro deste app.
 *
 * **Um pedido negado não dispara outro.** O redesenho que segue consulta de
 * novo, e a consulta agora responde `Negada` (o núcleo guarda o não desta
 * execução): o botão de pedir sai, e as saídas entram no lugar dele.
 */
$("compartilhar-pedir").addEventListener("click", async () => {
  erroDeTela = null;
  feitoNaPermissao = null;
  try {
    permissaoDeTela = await invoke("pedir_permissao_de_tela");
  } catch (falha) {
    mostrarErroDeTela(falha);
  }
  await desenharCompartilhar({ relistar: true });
  dizerAPermissaoQueMudou();
  await atualizarChamada();
});

/**
 * Depois de um aperto que troca o que o bloco da permissão oferece: o botão
 * apertado pode ter saído da tela, e o teclado iria com ele para o `<body>`,
 * atrás da caixa. O foco volta à caixa, e a frase nova é dita a quem não a vê.
 */
function dizerAPermissaoQueMudou() {
  if ($("compartilhar").hidden || $("compartilhar-permissao").hidden) return;
  if (!focavel(document.activeElement)) $("compartilhar").focus();
  anunciar(`${$("compartilhar-permissao-diz").textContent}. ${$("compartilhar-permissao-nota").textContent}`);
}

/**
 * Uma saída da permissão, uma por vez: roda, guarda a falha (com a frase dela)
 * ou o que foi feito, e redesenha. **Nenhuma pede a permissão de novo**: uma
 * tentativa negada não dispara outra, e o que muda a resposta do macOS é
 * reabrir.
 */
async function rodarSaidaDaPermissao(saida) {
  if (saidaDaPermissaoEmCurso) return;
  saidaDaPermissaoEmCurso = true;
  erroDeTela = null;
  feitoNaPermissao = null;
  desenharSaidasDaPermissao(oQueDizerDaPermissao(permissaoDeTela)?.saidas ?? null);
  try {
    await saida();
  } catch (falha) {
    mostrarErroDeTela(falha);
  } finally {
    saidaDaPermissaoEmCurso = false;
  }
  await desenharCompartilhar();
}

/** Abre a página dos Ajustes em que o macOS lista quem pode gravar a tela. */
$("compartilhar-abrir-ajustes").addEventListener("click", () => rodarSaidaDaPermissao(async () => {
  await invoke("abrir_ajustes_da_gravacao_de_tela");
  feitoNaPermissao = FRASES_DA_GRAVACAO_DE_TELA.ajustesAbertos;
}));

/**
 * Apaga a decisão que o macOS guardou sobre o SEELE gravar a tela. Só por este
 * aperto, com a linha embaixo dos botões dizendo o que acontece. Depois dele a
 * caixa só oferece reabrir (`permissaoRedefinida`).
 */
$("compartilhar-redefinir").addEventListener("click", async () => {
  await rodarSaidaDaPermissao(async () => {
    await invoke("redefinir_permissao_de_tela");
    permissaoRedefinida = true;
  });
  if (permissaoRedefinida) dizerAPermissaoQueMudou();
});

/**
 * Fecha o SEELE e abre de novo, que é quando o macOS refaz a resposta.
 *
 * **Com um servidor no ar, pergunta antes**, pela mesma caixa e com a mesma
 * frase de fechar a janela (`camada-hospedagem.js`): reabrir o tira do ar e
 * leva junto quem estiver nele. A caixa de compartilhar fecha para a pergunta
 * não abrir por cima de outra camada.
 */
$("compartilhar-reabrir").addEventListener("click", () => rodarSaidaDaPermissao(async () => {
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
  fecharCompartilhar();
  abrirConfirmacao(f.titulo, f.consequencia(nome), f.rotulo(nome), () => invoke("reabrir_o_app"));
}));

/**
 * Buscar o módulo, depois de a pessoa ter lido o tamanho e a origem e apertado.
 *
 * O botão vira texto durante a busca em vez de sumir: um botão que desaparece ao
 * ser apertado parece um clique que não pegou, e um megabyte numa conexão ruim
 * demora o suficiente para alguém apertar de novo.
 */
$("compartilhar-baixar").addEventListener("click", async () => {
  const botao = $("compartilhar-baixar");
  const antes = botao.textContent;
  botao.disabled = true;
  botao.textContent = "Baixando…";
  erroDeTela = null;
  try {
    await invoke("baixar_modulo_de_video");
  } catch (falha) {
    mostrarErroDeTela(falha);
  }
  botao.disabled = false;
  botao.textContent = antes;
  await desenharCompartilhar({ relistar: true });
});

$("compartilhar-comecar").addEventListener("click", async () => {
  // **Só sai com uma escolha feita sobre a lista vigente**: sem escolha, com a
  // lista sendo lida de novo, ou com outro COMEÇAR em curso, não manda nada.
  if (fonteArmada === null || relistasPendentes > 0 || comecando) return;
  const fonte = fonteArmada;
  const geracao = geracaoDaLista;
  const limites = limitesEscolhidos();
  erroDeTela = null;
  const trocando = $("compartilhar-comecar").dataset.modo === "trocar";
  comecando = true;
  try {
    // **A antiga para antes de a nova começar, e a ordem é obrigatória.**
    //
    // O servidor recusa uma segunda abertura da mesma pessoa: `tela_abriu` tem
    // essa parede, e é ela que impede alguém de ocupar duas vagas da sala. Sem
    // parar antes, `TROCAR` receberia a recusa e a caixa mostraria «já há uma
    // transmissão sua» — que é verdade e não é o que a pessoa pediu.
    //
    // Aguardado, e não disparado: começar antes de a parada chegar ao servidor
    // é a mesma corrida por outro caminho.
    //
    // **Na fila da lista**: uma relista pedida agora espera o começo acabar, e
    // uma que já desarmou a escolha antes da vez deste começo o cancela.
    const saiu = await naFilaDeTela(async () => {
      if (geracao !== geracaoDaLista || fonteArmada !== fonte) return false;
      try {
        if (trocando) {
          await invoke("parar_de_compartilhar");
        }
        await invoke("compartilhar_tela", { fonte, limites });
        // Recomeçou: a queda de antes já disse o que tinha a dizer.
        esquecerAQuedaDaTela();
        return true;
      } finally {
        // Deu certo ou não: a lista foi consumida, e o próximo início espera a nova.
        await consumirAListaERelistar();
      }
    });
    if (saiu) {
      // **Aqui havia um `registrarEventoDaChamada`, e ele não existe mais.**
      //
      // O registro de eventos era da tela de chamada, que a comp da 0.9.0
      // dissolve; a função saiu com ela e estas duas chamadas ficaram. Elas
      // estouravam um `ReferenceError` **depois** de o `compartilhar_tela` do
      // Rust ter dado certo — então a transmissão começava, o `catch` logo
      // abaixo engolia o erro, e as duas linhas seguintes nunca rodavam: o
      // diálogo não fechava e a chamada não abria.
      //
      // Para quem estava usando, isso é «o compartilhamento não funciona», com
      // um `{}` escrito na caixa — porque `JSON.stringify` de um
      // `ReferenceError` é o objeto vazio. Foi o relato de campo da 0.9.0.
      //
      // Começou: esta caixa some e a chamada entra.
      //
      // Quem acabou de escolher uma tela quer **ver** o que está saindo, e
      // ficar na caixa de escolha depois de escolher é a tela pedindo uma
      // decisão que já foi tomada. A chamada é onde a transmissão aparece —
      // a própria e a dos outros —, e é para lá que o gesto aponta.
      //
      // Só quando começa. Mexer no teto de uma transmissão em curso não é
      // motivo para trocar de tela: quem ajusta está olhando o controle, e
      // arrancá-lo do olho seria o oposto do que ele pediu.
      fecharCompartilhar();
      await abrirChamada();
    }
  } catch (falha) {
    mostrarErroDeTela(falha);
    // A falha é dita, e a escolha que ela desarmou também.
    if (geracao !== geracaoDaLista) erroDeTela = `${erroDeTela} ${ESCOLHA_DESARMADA}`;
  } finally {
    comecando = false;
  }
  await desenharCompartilhar();
  await atualizarChamada();
});

$("compartilhar-parar").addEventListener("click", async () => {
  erroDeTela = null;
  try {
    await naFilaDeTela(() => invoke("parar_de_compartilhar"));
    fonteEmCurso = null;
    // Sem registro de eventos aqui também — ver a nota em `compartilhar-comecar`.
  } catch (falha) {
    mostrarErroDeTela(falha);
  }
  await desenharCompartilhar();
  await atualizarChamada();
});

/**
 * A transmissão mudou de estado enquanto esta caixa está aberta.
 *
 * A chamada por baixo se redesenha sozinha duas vezes por segundo; esta caixa
 * não, e de propósito: ela é uma escolha e não uma medida que anda, e um laço
 * arrancaria a lista de fontes de baixo de quem está escolhendo uma. O evento é
 * o que a mantém honesta sem laço — alguém começou a compartilhar do outro
 * lado, e o botão daqui tem de dizer isso antes do aperto, e não depois.
 */
listen("seele://event", (evento) => {
  if (evento.payload !== "ScreenChanged" || $("compartilhar").hidden) return;
  desenharCompartilhar().catch((falha) => console.warn("ScreenChanged:", falha));
});

// ------------------------------------------------- a transmissão que caiu
//
// **O produto sabia e não contava.** Quando a transmissão de tela desta pessoa
// morria no meio — o codificador recusando um quadro, a captura parando, o
// fluxo fechando —, o núcleo escrevia uma linha no `seele.log` e mais nada: o
// botão seguia em PARAR DE COMPARTILHAR, a sala seguia vendo uma transmissão
// anunciada e sem imagem, e a pessoa só descobria quando alguém perguntava
// «cadê a sua tela?».
//
// Agora o núcleo a encerra (o servidor ouve o mesmo `StopScreenShare` de quem
// aperta parar, e o retrato perde a transmissão — o botão volta a
// COMPARTILHAR sozinho) e manda um `ScreenShareFell` com o que ela mostrava e
// o motivo. O que mora aqui é a metade que o botão não diz: a frase, ao lado
// dele, até a pessoa recomeçar ou sair da sala.
//
// Na página do navegador quem captura e codifica é a própria página
// (`compartilhar-web.js`), e a queda chega como um `ScreenClosed` com `erro`:
// a frase já vem escrita de lá, e é dita no mesmo lugar.
//
// Nada recomeça sozinho: recomeçar é pôr a tela de alguém no ar sem aperto.

/**
 * A queda dita de cada sessão: `sessão → { tela, frase }`. Por sessão porque a
 * transmissão de uma sessão fora da vista continua indo — e pode cair lá; a
 * volta à vista tem de achar a frase (`palcoDeFora`, em `palco-imagem.js`).
 */
const quedasDaTela = new Map();

/** A sessão que a janela mostra agora, ou `null` numa janela de sessão única. */
function sessaoDaVistaDaTela() {
  return typeof vistaDaJanela !== "undefined" ? vistaDaJanela.sessao ?? null : null;
}

/**
 * A queda da transmissão de **tela** desta pessoa que um evento conta, ou
 * `null`. A da câmera não é daqui: ela é dita no controle da câmera.
 */
function quedaDaTelaNoEvento(evento) {
  if (!evento || typeof evento !== "object") return null;
  const caiu = evento.ScreenShareFell;
  if (caiu) {
    if (caiu.source === "camera") return null;
    return { tela: caiu.screen, frase: fraseDaQuedaDaTransmissao(caiu.source, caiu.reason) };
  }
  const fechou = evento.ScreenClosed;
  if (fechou && typeof fechou.erro === "string" && fechou.erro && !fechou.camera) {
    return { tela: fechou.screen, frase: fechou.erro };
  }
  return null;
}

/** Anota a queda que o evento de uma sessão conta. Devolve se havia uma. */
function anotarAQuedaDaTela(sessao, evento) {
  const queda = quedaDaTelaNoEvento(evento);
  if (!queda) return false;
  quedasDaTela.set(sessao ?? null, queda);
  return true;
}

/** A pessoa recomeçou nesta sessão: a frase de antes sai. */
function esquecerAQuedaDaTela() {
  if (quedasDaTela.delete(sessaoDaVistaDaTela())) desenharAQuedaDaTela();
}

/**
 * A frase da queda, ao lado do COMPARTILHAR e na bandeja da chamada.
 *
 * Com argumentos é o desenho de um retrato (`desenharORodapeDoOperador`): a
 * sala e a transmissão desta pessoa, como ele as trouxe. Sem argumentos é uma
 * mudança daqui, que redesenha com o que o último retrato disse — o mesmo
 * idioma de `desenharACamera`.
 *
 * A frase sai quando o retrato mostra **outra** transmissão desta pessoa (ela
 * recomeçou) ou quando ela não está em sala nenhuma. A mesma transmissão ainda
 * no retrato não a apaga: o `ScreenShareFell` chega antes de o servidor
 * devolver o fim dela.
 */
function desenharAQuedaDaTela(voice_room, minha) {
  if (voice_room !== undefined) {
    desenharAQuedaDaTela.sala = voice_room;
    desenharAQuedaDaTela.minha = minha ?? null;
  }
  const dentro = (desenharAQuedaDaTela.sala ?? null) != null;
  const noRetrato = desenharAQuedaDaTela.minha ?? null;
  const sessao = sessaoDaVistaDaTela();
  const queda = quedasDaTela.get(sessao);
  // A sala da queda é a do primeiro retrato depois dela: noutra, a frase não entra.
  if (queda && voice_room !== undefined && (!dentro || (queda.sala ??= voice_room.id) !== voice_room.id ||
      (noRetrato && noRetrato.tela !== queda.tela))) {
    quedasDaTela.delete(sessao);
  }
  // **A pausa pelo sinal, na mesma linha.** O teto parou o vídeo para a voz
  // não picotar: a transmissão continua anunciada e volta sozinha, e quem
  // transmite era a única pessoa da sala sem como saber que a imagem parou. O
  // retrato traz o motivo (`minha_transmissao.parada`).
  //
  // A queda vem antes: ela é o que a pessoa tem de resolver, e uma transmissão
  // que caiu não está pausada. A da câmera não é daqui — ela é dita no
  // controle da câmera, como a queda dela.
  const daCamera = noRetrato && typeof ehAMinhaCamera === "function" && ehAMinhaCamera(noRetrato.tela);
  const pausa = dentro && noRetrato && !daCamera ? fraseDaPausaDaMinhaTela(noRetrato) : "";
  const caiu = quedasDaTela.get(sessao)?.frase;
  for (const onde of [$("tela-estado"), $("chamada-tela-estado")]) {
    if (onde) escreverOAviso(onde, caiu || pausa, caiu ? fecharAQuedaDaTela : null);
  }
}

/** O X da queda: ela sai, e o foco volta ao COMPARTILHAR. Sozinha ela não some. */
function fecharAQuedaDaTela() {
  const tinhaOFoco = [$("tela-estado"), $("chamada-tela-estado")].some((onde) => onde?.contains(document.activeElement));
  esquecerAQuedaDaTela();
  if (tinhaOFoco) $("operador-vista")?.focus();
}

// Saiu da sala da queda olhando outro servidor: ela não espera a volta.
if (typeof aoMudaremAsSessoes !== "undefined") {
  aoMudaremAsSessoes.push(() => {
    if (!variasSessoes()) return;
    for (const sessao of [...quedasDaTela.keys()]) {
      if (!sessoesNaTela.some((s) => s.carimbo?.sessao === sessao && s.na_sala_de_voz)) quedasDaTela.delete(sessao);
    }
  });
}

listen("seele://event", (evento) => {
  if (!anotarAQuedaDaTela(sessaoDaVistaDaTela(), evento.payload)) return;
  desenharAQuedaDaTela();
  // O botão volta a COMPARTILHAR com o retrato; pedi-lo já poupa a meia volta
  // do laço da chamada.
  if (typeof atualizarChamada === "function") atualizarChamada().catch(() => {});
});

// Escape fecha, como em toda coisa que se põe por cima nesta janela. Só com a
// caixa na frente, ou engoliria a tecla de quem está fechando outra coisa.
window.addEventListener("keydown", (evento) => {
  if (evento.key === "Escape" && !$("compartilhar").hidden) {
    evento.preventDefault();
    evento.stopPropagation();
    fecharCompartilhar();
  }
});
