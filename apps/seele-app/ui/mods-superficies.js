// As superfícies de um MOD: página, painel, diálogo, popover e aviso.
//
// ADR 0052, §3 do plano. É a resposta a U01, U02 e U03 — os três P1 da
// auditoria de 20/09/2026, e os três a mesma frase dita de ângulos diferentes:
//
//   «Todos os MODs disputam uma faixa de até 240 px.»
//   «A rolagem pertence ao contêiner dos três MODs.»
//   «Não há caminho de MOD para abrir uma experiência ampla.»
//
// # Por que uma superfície não é uma região maior
//
// Aumentar a faixa resolveria o primeiro sintoma e nenhum dos três problemas.
// O §15 do plano diz isso pelo nome: «Aumentar `max-height` da faixa não cria
// uma API de aplicações.»
//
// O que faltava era **ciclo de vida**. Uma região existe enquanto o MOD estiver
// de pé, aparece sozinha ao conectar e não tem como ser aberta, fechada, ter
// foco, ter título, ter rota ou ter uma saída garantida. Uma superfície tem as
// seis coisas, e é por isso que ela pode ser uma mesa de jogo e a região não.
//
// # A garantia que o produto dá, e o MOD não pode tirar
//
// Toda superfície tem uma saída montada **pelo produto**: um botão que este
// arquivo cria, com o texto que este arquivo escreve, ligado a um comando que
// este arquivo controla. Um MOD que não desenhe botão nenhum, que trave no meio
// da montagem ou que sature a fila continua sendo uma superfície de onde se
// sai.
//
// §6: «Personalização estética pode substituir a faixa de sinal; não pode
// falsificar autorização, bloquear saída ou encobrir uma confirmação de
// confiança do produto.»

/**
 * Torna inerte tudo **menos o ramo que contém** um nó, e devolve o que mudou.
 *
 * # O defeito que esta função existe para não ter
 *
 * A versão anterior percorria os filhos de `document.body` e excetuava apenas
 * `palco-de-camadas`. No `index.html` do aplicativo esse palco é filho de
 * `section#tela-sessao` — a ancestralidade é `html > body > section#tela-sessao
 * > div#palco-de-camadas` —, então o laço marcava `tela-sessao` como inerte e
 * **o diálogo descendia dela**. `inert` é herdado: o modal inteiro ficava sem
 * foco e sem clique, exatamente o contrário do que ele queria fazer.
 *
 * A revisão de 20/09/2026 reproduziu isso com o método real. O laboratório não
 * pegava porque ele põe o palco diretamente no `body`: os mesmos arquivos de
 * renderer, numa hierarquia diferente, não exercitam a integração.
 *
 * # Como ela funciona
 *
 * Sobe do nó até o `body` e, em cada nível, torna inertes **os irmãos** —
 * nunca o ancestral. O ramo que leva até a camada fica intocado, e tudo o que
 * está fora dele para de responder.
 *
 * # O estado anterior é preservado
 *
 * Um nó que já era inerte antes não entra na lista, e por isso não é
 * despertado no fim. Dois modais abertos em ordem — o de um MOD e a
 * confirmação de descarte do produto por cima — se desfazem em qualquer ordem
 * sem um acordar o que o outro adormeceu.
 *
 * # O que a casca pede acordado
 *
 * `acordados` são nós do produto que continuam alcançáveis com o modal aberto
 * — no celular, a faixa de voz e as abas (rascunho da API 6, §10; Step 5d,
 * com a F8). Como `inert` desce, um irmão que contém um deles não é
 * adormecido inteiro: a pilha desce nele e adormece só os filhos que não os
 * contêm (`inertarMenos`).
 *
 * @param {Element} dentro O nó que continua alcançável.
 * @param {Element[]} acordados Os que a casca pede acordados.
 * @returns {Element[]} O que **esta** chamada tornou inerte.
 */
function inertarFora(dentro, acordados = []) {
  const mudados = [];
  if (!dentro) return mudados;
  let ramo = dentro;
  while (ramo && ramo.parentNode && ramo.parentNode !== document) {
    const pai = ramo.parentNode;
    for (const irmao of Array.from(pai.children ?? [])) {
      // O ramo ativo nunca: tornar o próprio ancestral inerte é tornar o
      // diálogo inerte, porque `inert` desce.
      if (irmao === ramo || irmao.inert) continue;
      if (acordados.some((no) => irmao === no || irmao.contains(no))) {
        inertarMenos(irmao, acordados, mudados);
        continue;
      }
      irmao.inert = true;
      mudados.push(irmao);
    }
    ramo = pai;
  }
  return mudados;
}

/**
 * Adormece o que está sob `no`, menos os `acordados` e os ramos que levam a
 * eles. Um acordado em si fica como está, com tudo o que tem dentro.
 */
function inertarMenos(no, acordados, mudados) {
  if (acordados.includes(no)) return;
  for (const filho of Array.from(no.children ?? [])) {
    if (filho.inert) continue;
    if (acordados.some((acordado) => filho === acordado || filho.contains(acordado))) {
      inertarMenos(filho, acordados, mudados);
      continue;
    }
    filho.inert = true;
    mudados.push(filho);
  }
}

/**
 * **O que um modal de MOD não cobre nem adormece** (rascunho da API 6, §10):
 * os controles de voz e a saída, que quem transmite precisa alcançar agora, e
 * não «a um Esc de distância».
 *
 * - No celular, a faixa de voz e as abas, pelo ajudante da casca dela
 *   (`CELULAR.acordadosNoModal`, da F8; tarefa 7, Step 5d).
 * - No desktop (tarefa 9, Step 4b; decisão da orquestradora, 09/10: o
 *   recorte), o MUDO, o fone e o SAIR da barra do operador ficam acordados, e
 *   o véu ganha um furo no retângulo da barra; abaixo de 900 px a barra mora
 *   na gaveta, e a porta dela entra nos dois. **E a faixa de quem liga**
 *   (`#toque`, a 7d; tarefa 9, Step 5): uma ligação que chega com um modal de
 *   MOD aberto é atendida ou recusada ali, e não depois do Esc. Medido em
 *   11/10: sem isto, o ATENDER e o RECUSAR ficavam inertes, e o diálogo largo
 *   cruzava a faixa. Ela fica nos dois mesmo escondida: quando acende, o
 *   `ResizeObserver` do recorte refaz o furo. **E a portaria**
 *   (`#portaria-batendo`; achado do passo 7 da auditoria do v6, decisão da
 *   orquestradora, 16/10): a camada de um diálogo de MOD (60) passava por cima
 *   dela (19), e o VER QUEM É e o DEPOIS ficavam cobertos e inertes — quem
 *   hospeda não via quem batia. Pelo recorte, e não subindo o z dela: acima
 *   de 60, ela cobriria as camadas do produto entre 20 e 40, a da própria
 *   portaria entre elas.
 *
 * **O diálogo modal do desktop cobre a barra** (0.19.4; o dono, 01/11: «não
 * tem problema tapar. Se o cara quiser mutar, ele pode mutar saindo da tela»).
 * Para não cruzar a barra do operador, o modal do Multiplayer acabava acima
 * dela, curto. Agora, como os modais do produto, ele vai até o pé da janela e
 * cobre a barra, a da chamada e a porta da gaveta; o Esc os devolve. A faixa
 * de quem liga e a portaria continuam de fora: são a outra pessoa esperando,
 * e não um comando de quem está aqui. O diálogo não modal (no canto, sem véu),
 * a página imersiva e o celular seguem com a lista inteira.
 *
 * `acordados` são os nós que a pilha de inércia deixa acordados; `recortes`,
 * os retângulos que o véu não cobre. Perguntado a cada recálculo, porque a
 * sessão monta e desmonta a faixa e a gaveta. Só elementos de verdade.
 */
function foraDoModal({ cobreABarra = false } = {}) {
  const deVerdade = (no) => typeof Element !== "undefined" && no instanceof Element;
  const daCasca = globalThis.CELULAR?.acordadosNoModal?.();
  if (Array.isArray(daCasca)) {
    const nos = daCasca.filter(deVerdade);
    return { acordados: nos, recortes: nos };
  }
  const achar = (seletor) => document.querySelector?.(seletor) ?? null;
  const porta = achar("#tela-sessao .linha-canais");
  const toque = achar("#toque");
  const portaria = achar("#portaria-batendo");
  // **A barra da chamada** (0.19): na vista da chamada a coluna de canais sai
  // de cena, e com ela a barra do operador. A barra de baixo da chamada leva os
  // mesmos comandos (microfone, som, sair), e por isso fica acordada e fora do
  // véu como a do operador — o que um MOD nunca cobre continua alcançável.
  const daChamada = achar("#chamada-controles");
  if (cobreABarra) {
    const avisos = [toque, portaria].filter(deVerdade);
    return { acordados: avisos, recortes: avisos };
  }
  return {
    acordados: [achar("#botao-mudo"), achar("#botao-surdo"), achar("#operador-sair"), daChamada, porta, toque, portaria].filter(deVerdade),
    recortes: [achar("#tela-sessao .operador"), daChamada, porta, toque, portaria].filter(deVerdade),
  };
}

function acordadosNoModal(topo) {
  return foraDoModal({ cobreABarra: cobreABarraDoOperador(topo) }).acordados;
}

/** A camada de um diálogo modal: a que cobre a barra (só no desktop). */
function cobreABarraDoOperador(camada) {
  return Boolean(camada?.classList?.contains("camada-de-mod") && camada.dataset?.modal === "sim");
}

/**
 * As camadas modais de pé, da mais antiga à mais recente.
 *
 * # Por que uma pilha, e não um campo por superfície
 *
 * Cada superfície guardava a própria lista de adormecidos, e `inertarFora`
 * pula quem já está inerte. Duas consequências, as duas reproduzidas na
 * revisão de 26ad0c2:
 *
 * - **reabrir a mesma superfície** chamava `prenderFoco` de novo; a segunda
 *   chamada não adormecia ninguém — já estava tudo inerte — e **substituía** a
 *   lista pela vazia. Fechar depois disso não acordava nada, e a aplicação
 *   ficava inerte sem nada na tela para explicar;
 * - **dois diálogos** A e B: B não reivindicava o que A já tinha adormecido,
 *   então fechar A acordava o fundo com B ainda aberto.
 *
 * Preservar o booleano anterior de cada nó — o que a versão passada fazia —
 * resolve o caso de um nó que já era inerte **antes de nós**. Ele não resolve
 * dois donos simultâneos querendo o mesmo nó adormecido, porque esse é um
 * problema de propriedade e não de estado.
 *
 * # Como ela decide
 *
 * A inércia é do **topo**, e só dele. A cada entrada e a cada saída, o que nós
 * adormecemos é devolvido inteiro e recalculado para a camada de cima. Um nó
 * que já era inerte antes nunca entra na lista — `inertarFora` o pula —, então
 * devolver «tudo o que é nosso» nunca acorda o que não é.
 */
const pilhaDeCamadas = [];

/** O que **nós** adormecemos agora, para devolver exatamente isso. */
let adormecidosPelaPilha = [];

/**
 * Nós do produto que precisam ficar acordados apesar da pilha.
 *
 * Hoje é um só: a confirmação de descarte, enquanto a pergunta está de pé. Ela
 * não é uma camada de MOD — quem a desenha é a moderação —, então ela não entra
 * na pilha; e uma pergunta inerte é uma janela que não fecha.
 *
 * Sem este conjunto, bastava um MOD abrir outra superfície enquanto a pergunta
 * estava aberta: o recálculo devolvia tudo o que era nosso e adormecia a
 * pergunta junto, no meio de alguém lendo-a.
 */
const acordadosPorPedido = new Set();

/** Devolve o mundo e o adormece de novo para a camada do topo. */
function recalcularAInercia() {
  for (const no of adormecidosPelaPilha) no.inert = false;
  adormecidosPelaPilha = [];
  const topo = pilhaDeCamadas[pilhaDeCamadas.length - 1];
  if (!topo) return;
  adormecidosPelaPilha = inertarFora(topo, acordadosNoModal(topo));
  // Anotados como nossos — para serem devolvidos no fim — e mantidos
  // acordados enquanto alguém tiver pedido isso.
  for (const no of adormecidosPelaPilha) {
    if (acordadosPorPedido.has(no)) no.inert = false;
  }
}

/**
 * Põe uma camada no topo. Idempotente: a mesma camada não entra duas vezes.
 *
 * Reabrir uma superfície que já estava aberta a traz para a frente, que é o
 * que «mostre aquela» quer dizer.
 */
function empilharCamada(no) {
  if (!no) return;
  const onde = pilhaDeCamadas.indexOf(no);
  if (onde >= 0) pilhaDeCamadas.splice(onde, 1);
  pilhaDeCamadas.push(no);
  recalcularAInercia();
}

/** Tira uma camada de onde ela estiver — inclusive do meio da pilha. */
function desempilharCamada(no) {
  const onde = pilhaDeCamadas.indexOf(no);
  if (onde < 0) return;
  pilhaDeCamadas.splice(onde, 1);
  recalcularAInercia();
}

/**
 * Acorda um nó do produto que a pilha adormeceu, e devolve como readormecê-lo.
 *
 * A confirmação de descarte é o caso: ela é um irmão do ramo adormecido, e uma
 * pergunta inerte é uma janela que não fecha. Ela não entra na pilha porque
 * ela não é uma camada de MOD — quem a desenha é a moderação do produto.
 *
 * O readormecer confere a pilha de novo em vez de confiar no que era verdade
 * quando a pergunta abriu: entre abrir e responder, outra camada pode ter
 * entrado ou saído.
 *
 * **O pedido vale também para a camada que entrar depois** (0.19.1). A tela de
 * aceite de máquina pode abrir antes do modal do MOD que a pediu, e antes
 * disto o pedido só valia para quem já dormia: o modal que abria em seguida
 * adormecia a tela, e o aceite ficava sem clique. O nó entra no conjunto de
 * qualquer jeito, e o `recalcularAInercia` o mantém acordado.
 */
function acordarDaPilha(no) {
  if (!no) return () => {};
  acordadosPorPedido.add(no);
  if (adormecidosPelaPilha.includes(no)) no.inert = false;
  return () => {
    acordadosPorPedido.delete(no);
    if (adormecidosPelaPilha.includes(no)) no.inert = true;
  };
}

/**
 * **Recolher e devolver uma superfície, pela casca** (D-estilo-1; desenho da
 * F8 aprovado pela orquestradora em 15/10, para a F3 revisar).
 *
 * No celular, o diálogo de um MOD cobre a sessão inteira, e a prévia do tema
 * que ele pede não se vê atrás dele. O VER NA SESSÃO recolhe o diálogo num
 * selo, e o VOLTAR o devolve. Fechar não serve: a prévia é da superfície, e
 * sairia com ela (`fechar` chama o `aoFecharASuperficie`).
 *
 * Recolher é o `ocultar` que já existe: a superfície sai da vista e da pilha de
 * inércia (o `soltarFoco` a desempilha), e continua montada, com a prévia.
 * Devolver é o `mostrar`: ela volta ao topo da pilha. **Só a casca chama, e só
 * devolve o que ela mesma recolheu**: um `ocultar` que o MOD pediu não é
 * desfeito por aqui.
 *
 * Achada pelo nó dela (`.superficie-de-mod`), que é o que a casca tem na mão.
 * Só o diálogo se recolhe: é o único que cobre a sessão, e uma página recolhida
 * por engano tiraria a página ativa do palco dela (`liberarDestino`).
 *
 * Qualquer `mostrar`, `ocultar` ou `fechar` que não seja daqui (o do MOD, o
 * da saída do produto) tira a marca: a casca só devolve o que continua como
 * ela deixou. Sem a do `fechar`, um diálogo que o MOD fechou com ele recolhido
 * voltava montado pelo devolver.
 */
const superficiePorRaiz = new WeakMap();

/** @returns {boolean} se recolheu. */
function recolherSuperficie(raiz) {
  const superficie = superficiePorRaiz.get(raiz);
  if (!superficie || superficie.tipo !== "dialogo" || superficie.solta || !superficie.montada || !superficie.visivel) {
    return false;
  }
  // O foco de quem a abriu: o `ocultar` o devolve e o esquece, e o `mostrar`
  // da volta guardaria o VOLTAR da casca no lugar dele.
  const focoAnterior = superficie.focoAnterior;
  superficie.ocultar();
  superficie.recolhidaPelaCasca = true;
  superficie.focoAntesDeRecolher = focoAnterior;
  return true;
}

/** @returns {boolean} se devolveu. */
function devolverSuperficie(raiz) {
  const superficie = superficiePorRaiz.get(raiz);
  if (!superficie || superficie.solta || !superficie.recolhidaPelaCasca) return false;
  const focoAnterior = superficie.focoAntesDeRecolher;
  superficie.mostrar();
  if (focoAnterior) superficie.focoAnterior = focoAnterior;
  return true;
}

/**
 * A largura pedida a partir da qual um diálogo modal abre como tela, na casca
 * da Configuração (ver `montarCasca`). Os diálogos curtos — confirmar, criar
 * uma coisa pequena — continuam um cartão no meio do véu.
 */
const LARGURA_DE_TELA = 800;

/**
 * As formas que só arrumam os filhos, e que as abas do primeiro nível podem
 * atravessar até a coluna do diálogo largo (`arrumarANavegacao`).
 */
const FORMAS_QUE_SO_EMPILHAM = new Set(["pilha", "caixa", "linha", "grade", "formulario"]);

/** Os tipos de superfície, e o que cada um exige do host. */
const TIPOS_DE_SUPERFICIE = Object.freeze({
  pagina: { host: "palco-de-paginas", foco: false, camada: false },
  painel: { host: "palco-de-paineis", foco: false, camada: false, ate: 5 },
  dialogo: { host: "palco-de-camadas", foco: true, camada: true },
  aviso: { host: "avisos-de-mod", foco: false, camada: false },
  folha: { host: "palco-de-paineis", foco: false, camada: false, desde: 6 },
});

/**
 * **Os tipos que cada API tem** (rascunho da API 6, §5; decisão de 08/10): a
 * `folha` substitui o `painel` na 6. O `painel` fica na tabela enquanto as
 * constantes estiverem em 5 — os pacotes de laboratório das APIs 4 e 5 o usam
 * —, e sai no corte (tarefa 13).
 *
 * **A regra é dado da tabela** (`desde` e `ate`, os dois inclusive), e não
 * código: o `check-api` a lê dos mesmos campos para conferir a publicação de
 * cada versão (a revisão do rascunho contra a casca, 10/10).
 */
function tiposDaApi(api) {
  return Object.keys(TIPOS_DE_SUPERFICIE).filter((tipo) => {
    const { desde = 0, ate = Infinity } = TIPOS_DE_SUPERFICIE[tipo];
    return desde <= api && api <= ate;
  });
}

/**
 * **A primeira forma que a API não tem, numa árvore declarada**, ou `null`
 * (D-api-8; o achado 5 da auditoria do `v6.json`). Ela sumia calada: o
 * renderer não a contava fora do cartão, e o `superficie-montar` respondia
 * `ok`. Com ela, a superfície recusa pelo nome antes de mexer na tela. O
 * percurso é o de `nosDaDeclaracao`: os filhos moram em `dentro`, e um texto
 * solto é uma string.
 */
function formaDesconhecida(no) {
  if (Array.isArray(no)) {
    for (const um of no) {
      const achada = formaDesconhecida(um);
      if (achada !== null) return achada;
    }
    return null;
  }
  if (no === null || typeof no !== "object") return null;
  if (typeof no.forma === "string" && !Object.hasOwn(FORMAS_DA_REGIAO, no.forma)) return no.forma;
  return formaDesconhecida(no.dentro);
}

/**
 * Uma recusa das superfícies, com o nome de lista fechada (rascunho §7.1) e
 * os campos que a 6 recebe. Até a 5, `recusaParaOMod` devolve `null`, e o MOD
 * recebe a frase.
 */
function recusaDaSuperficie(nome, frase, campos) {
  const recusa = new Error(frase);
  recusa.recusa = nome;
  recusa.camposDaRecusa = campos;
  return recusa;
}

/**
 * **O tipo que a superfície vai ter, ou a recusa dele** (rascunho da API 6, §3
 * e §7.1; tarefa 7, Step 1).
 *
 * Um tipo desconhecido virava `dialogo` em silêncio: o MOD que escreveu
 * `janela` via um diálogo e não tinha como saber por quê. Na 6, ele é recusado
 * pelo nome — `tipo-desconhecido`, com o tipo pedido (`tipoPedido`) e os que
 * existem (`tipos`) —, e o
 * roteador põe a linha no `seele.log`. Sem tipo, `dialogo`. (Até a 5 a
 * superfície abria como `dialogo`; depois do corte da API 6, tarefa 13 do
 * plano da F3, só a 6 chega aqui.)
 *
 * Os tipos são os da API do pacote (`tiposDaApi`), que vem do dono: o
 * `painel` é um tipo que a 6 não tem, e a frase diz «use folha».
 */
function tipoDaSuperficie(descricao, dono) {
  const api = Number(dono?.api) || 0;
  const tipos = tiposDaApi(api);
  const pedido = descricao?.tipo;
  if (pedido === undefined || pedido === null) return "dialogo";
  if (tipos.includes(pedido)) return pedido;
  const tipo = String(pedido).slice(0, 64);
  const troca = tipo === "painel" ? "; o painel saiu na API 6: use folha" : "";
  // `tipoPedido`, e não `tipo`: `tipo` é o da mensagem da ponte («resposta»).
  const recusa = recusaDaSuperficie(
    "tipo-desconhecido",
    `o tipo de superfície «${tipo}» não existe; os tipos são ${tipos.join(", ")}${troca}`,
    { tipoPedido: tipo, tipos },
  );
  throw recusa;
}

/**
 * Onde está o nó de `chave` numa declaração: o pai e o campo dele, para a
 * troca. Os filhos moram em `dentro` (uma lista, um nó só ou um texto), como
 * `planejar` os lê; o primeiro achado, em profundidade, é o que vale.
 */
/** As chaves de todos os nós de uma subárvore declarada (ela e o que está sob ela). */
function chavesDaSubarvore(no, chaves = new Set()) {
  if (Array.isArray(no)) {
    for (const um of no) chavesDaSubarvore(um, chaves);
    return chaves;
  }
  if (no === null || typeof no !== "object") return chaves;
  if (no.chave !== undefined && no.chave !== null) chaves.add(String(no.chave));
  if (no.dentro !== undefined) chavesDaSubarvore(no.dentro, chaves);
  return chaves;
}

function lugarDaChave(pai, campo, chave) {
  const no = pai[campo];
  if (Array.isArray(no)) {
    for (let i = 0; i < no.length; i += 1) {
      const achado = lugarDaChave(no, i, chave);
      if (achado) return achado;
    }
    return null;
  }
  if (no === null || typeof no !== "object") return null;
  if (no.chave !== undefined && no.chave !== null && String(no.chave) === chave) return { pai, campo };
  return no.dentro === undefined ? null : lugarDaChave(no, "dentro", chave);
}

// O destino central pertence ao host, mesmo quando as páginas têm donos distintos.
// WeakMap não prolonga a vida do palco; fechar/descartar solta a página ativa.
const paginaAtivaPorPalco = new WeakMap();

function mostrarDestinoNativo() {
  const palco = document.getElementById("palco-de-paginas");
  paginaAtivaPorPalco.get(palco)?.ocultar();
}

/** Quantas superfícies um MOD mantém de pé ao mesmo tempo. */
const TETO_DE_SUPERFICIES = 12;
/**
 * Quantas folhas um MOD empilha à vista (rascunho da API 6, §5, **proposta**;
 * a M3 confirma). Contam as que aparecem: uma fechada ou oculta saiu da pilha.
 */
const TETO_DE_FOLHAS = 3;
/** Quantos avisos cabem na fila antes de os mais velhos saírem. */
const TETO_DE_AVISOS = 4;

/**
 * Uma superfície montada, com o renderer dela e os recursos que ela segura.
 *
 * O dono é o mesmo par `(instancia, geracao)` da região, e pela mesma razão: um
 * MOD recarregado dentro da sessão não herda as janelas da instância anterior.
 */
class SuperficieDeMod {
  /**
   * @param {object} dono O que `donoDaRegiao` devolve, mais `escolherArquivo`.
   * @param {object} descricao O que o MOD declarou.
   * @param {object} palcos `{ paginas, paineis, camadas, avisos }` do produto.
   */
  constructor(id, dono, descricao, palcos) {
    this.id = id;
    this.dono = dono;
    this.palcos = palcos;
    this.chave = String(descricao?.id ?? "").slice(0, 64) || "sem-id";
    this.tipo = Object.hasOwn(TIPOS_DE_SUPERFICIE, descricao?.tipo) ? descricao.tipo : "dialogo";
    this.imersiva = this.tipo === "pagina" && descricao?.imersiva === true;
    this.modal = this.tipo === "dialogo" ? descricao?.modal !== false : false;
    this.titulo = String(descricao?.titulo ?? "").slice(0, 120);
    this.descricaoCurta = String(descricao?.descricao ?? "").slice(0, 300);
    this.contexto = descricao?.contexto ?? null;
    this.lado = descricao?.lado === "esquerda" ? "esquerda" : "direita";
    this.focoInicial = String(descricao?.focoInicial ?? "").slice(0, 120);
    this.suja = false;
    this.visivel = descricao?.visivel !== false;
    this.solta = false;
    /** Quem tinha o foco quando esta superfície abriu, para devolvê-lo. */
    this.focoAnterior = null;

    this.montarCasca(descricao);
    superficiePorRaiz.set(this.raiz, this);
    this.renderer = new RegiaoDeMod(id, dono, this.corpo, PERFIS_DE_RENDER.superficie);
    // O secundário de um formulário sai pela saída do produto (Step 6f).
    this.renderer.aoCancelar = () => this.pedirFechamento("saida-do-produto");
    this.renderer.rodape = this.rodape ?? null;
    if (this.rodape) this.rodape.dataset.escopoDeMod = this.renderer.escopo;
    // Registrada **na criação**: uma superfície criada e não registrada é uma
    // janela que a saída não encontra.
    //
    // E o retorno é **guardado**. Ele era descartado, e por isso `descartar`
    // tirava a janela da tela e deixava o registro na instância: mil ciclos de
    // criar/descartar terminavam com mil entradas retidas, medidas na revisão
    // de 26ad0c2. Criar o descartador e não usá-lo é a mesma metade de conserto
    // que R4 fechou do lado das contribuições.
    this.esquecerNaInstancia = dono.instancia?.registrar(
      `${id}: a superfície ${this.chave}`,
      () => this.descartar(),
    ) ?? null;
  }

  /**
   * A casca que o produto monta: cabeçalho, corpo, rodapé e a saída.
   *
   * Nada aqui vem do MOD além de texto, e texto entra por `textContent`. O
   * título de uma superfície é o nome acessível dela — o que um leitor de tela
   * anuncia ao entrar —, e por isso ele existe mesmo quando o MOD não deu um.
   */
  montarCasca(descricao) {
    const eDialogo = this.tipo === "dialogo";
    if (eDialogo) {
      this.camada = elemento("div", "camada-de-mod");
      this.camada.dataset.modal = this.modal ? "sim" : "nao";
      this.raiz = elemento("div", "superficie-de-mod dialogo-de-mod");
      this.raiz.setAttribute("role", this.modal ? "dialog" : "dialog");
      if (this.modal) this.raiz.setAttribute("aria-modal", "true");
      // **O tamanho pedido entra como token, e o CSS decide o que cabe.** Um
      // MOD pode pedir 2000 px; `max-width: min(pedido, 100vw - 32px)` é o que
      // impede que o fechamento fique fora da tela.
      // Sem pedido, 640 (0.19, «os modais estão muito pequenos»): a medida dos
      // diálogos do canvas vai de 560 a 980, e 560 era o piso, não o meio.
      const largura = Math.min(Math.max(Number(descricao?.tamanho?.largura) || 640, 280), 1600);
      this.raiz.style.setProperty("--largura-pedida", `${largura}px`);
      // **O diálogo amplo é uma tela, como a Configuração** (0.19). Um modal
      // que pede 800 px ou mais é uma tarefa de ajuste — a aparência do
      // servidor, o editor de perfil —, e o canvas a desenha com a casca da
      // Configuração: coluna à esquerda com o nome e o VOLTAR no pé, e o
      // conteúdo num painel ao lado. É só apresentação: continua `dialog`
      // modal, com o foco preso, o Escape, o véu e o furo do véu (o operador,
      // a porta e quem liga ficam de fora, como em todo modal). No celular a
      // casca já põe todo diálogo na tela cheia (`celular-folhas.css`).
      this.emTela = this.modal && largura >= LARGURA_DE_TELA && !globalThis.CELULAR;
      if (this.emTela) {
        this.camada.dataset.apresentacao = "tela";
        this.raiz.dataset.apresentacao = "tela";
      }
      this.camada.append(this.raiz);
    } else if (this.tipo === "pagina") {
      this.raiz = elemento("section", "superficie-de-mod pagina-de-mod");
      this.raiz.setAttribute("role", "region");
      this.raiz.dataset.imersiva = this.imersiva ? "sim" : "nao";
    } else if (this.tipo === "painel" || this.tipo === "folha") {
      // A folha é parente do painel (§5): a mesma coluna lateral, e ela
      // empilha — só a de cima aparece (`arrumarPalcos`).
      this.raiz = elemento("aside", `superficie-de-mod ${this.tipo}-de-mod`);
      this.raiz.dataset.lado = this.lado;
      const largura = Math.min(Math.max(Number(descricao?.tamanho?.largura) || 300, 200), 640);
      this.raiz.style.setProperty("flex", `0 0 ${largura}px`);
      this.raiz.style.setProperty("--largura-pedida", `${largura}px`);
    } else {
      this.raiz = elemento("div", "superficie-de-mod aviso-de-mod");
      this.raiz.setAttribute("role", "status");
      this.raiz.dataset.tom = descricao?.tom === "erro" ? "erro" : "normal";
    }
    this.raiz.dataset.mod = this.id;
    this.raiz.dataset.superficie = this.chave;

    const nome = this.titulo || `Conteúdo de ${this.id}`;
    this.raiz.setAttribute("aria-label", nome);

    if (this.tipo === "aviso") {
      this.corpo = this.raiz;
      this.raiz.textContent = this.titulo;
      return;
    }

    const prefixo = this.tipo === "pagina" ? "pagina-de-mod"
      : this.tipo === "painel" || this.tipo === "folha" ? `${this.tipo}-de-mod` : "dialogo-de-mod";
    const cabeca = elemento("header", `${prefixo}-cabecalho`);
    this.cabeca = cabeca;
    // **Duas classes, e a primeira é a que dá a tipografia.** O título de uma
    // superfície é cartela — Saira Condensed em caixa alta, como o da
    // moderação e o da configuração —, e o que muda entre página, painel e
    // diálogo é só o corpo da fonte. Escrever a tipografia três vezes foi o que
    // deixou a casca dos MODs parecendo de outro produto.
    const titulo = elemento(
      this.tipo === "painel" || this.tipo === "folha" ? "h3" : "h2",
      `superficie-de-mod-titulo ${prefixo}-titulo`,
      nome,
    );
    cabeca.append(titulo);
    this.tituloNo = titulo;

    // **De quem é esta tela.** Um MOD pode desenhar o que quiser aqui dentro,
    // inclusive algo que se pareça com o produto. Quem está olhando tem direito
    // de saber de quem é a janela, e essa linha é do produto.
    const origem = elemento("span", `superficie-de-mod-origem ${prefixo}-origem`, this.id);
    cabeca.append(origem);

    // A saída. Montada aqui, e não pelo MOD: ver o cabeçalho deste arquivo.
    const sair = elemento("button", "superficie-de-mod-sair", this.tipo === "pagina" || this.emTela ? "Voltar" : "Fechar");
    sair.type = "button";
    sair.setAttribute("aria-label", this.tipo === "pagina"
      ? "Voltar à conversa"
      : this.emTela ? `Voltar e fechar ${nome}` : `Fechar ${nome}`);
    this.aoSair = () => this.pedirFechamento("saida-do-produto");
    sair.addEventListener("click", this.aoSair);
    this.botaoDeSaida = sair;
    cabeca.append(sair);

    this.corpo = elemento("div", `${prefixo}-corpo`);
    this.raiz.append(cabeca, this.corpo);

    if (eDialogo) {
      this.rodape = elemento("footer", "dialogo-de-mod-rodape");
      this.rodape.hidden = true;
      this.raiz.append(this.rodape);
    }
  }

  /** Põe a superfície no palco dela e, sendo modal, prende o foco. */
  abrir() {
    if (this.solta) return;
    // A casca pode receber a configuração no próprio painel de mods.
    // O renderer, os eventos e a confirmação de descarte continuam os mesmos.
    const encaixe = this.tipo === "dialogo" && this.visivel && typeof CASCA !== "undefined"
      ? CASCA.modaisDoServidor?.receber(this) : null;
    const alvo = this.tipo === "dialogo" ? encaixe ?? this.palcos.camadas
      : this.tipo === "pagina" ? this.palcos.paginas
        : this.tipo === "painel" || this.tipo === "folha" ? this.palcos.paineis
          : this.palcos.avisos;
    if (!alvo) return;
    const no = this.tipo === "dialogo" ? this.camada : this.raiz;
    // A folha que abre vai para o topo da pilha, que é o fim do palco.
    if (no.parentNode !== alvo || this.tipo === "folha") alvo.append(no);
    if (this.tipo === "pagina" && this.visivel) {
      const anterior = paginaAtivaPorPalco.get(alvo);
      if (anterior && anterior !== this) anterior.ocultar();
      paginaAtivaPorPalco.set(alvo, this);
    }
    alvo.hidden = false;
    this.aplicarVisibilidade();
    this.aoPalcoMudar?.();

    if (encaixe) this.focarPrimeiro();
    else if ((this.tipo === "dialogo" && this.modal) || this.imersiva) this.prenderFoco();
    else if (this.tipo === "pagina") this.focarPrimeiro();
    // O não modal também respeita o recorte: sem véu, a caixa dele termina
    // antes do que o recorte guarda — a portaria, embaixo, onde ele mora.
    if (this.tipo === "dialogo" && !this.modal) this.vigiarORecorte();
  }

  /**
   * Foco contido, Escape que pede a saída, e o retorno ao acionador.
   *
   * Implementado sobre o padrão de diálogo do APG da WAI-ARIA, que o §3 do
   * plano cita. O que o padrão não diz e este produto exige está no comentário
   * de `pedirFechamento`: o MOD não pode vetar indefinidamente a saída.
   */
  prenderFoco() {
    // **Idempotente.** `abrir` chama isto em toda chamada, e `mostrar` chama
    // `abrir`: reabrir uma superfície passava por aqui de novo. Guardar o foco
    // anterior outra vez guardaria um nó de dentro do próprio diálogo, e pôr
    // um segundo ouvinte deixaria um retido no fim.
    if (!this.aoTeclar) this.focoAnterior = document.activeElement;

    // O resto da aplicação fica inerte de verdade — `inert`, e não só escuro.
    // Escurecer sem tornar inerte é a armadilha clássica: parece modal e
    // responde a Tab. Quem decide **quais** ramos é a pilha, porque a inércia
    // é do topo e não de cada diálogo.
    empilharCamada(this.camada ?? this.raiz);

    if (this.aoTeclar) {
      this.focarPrimeiro();
      return;
    }

    this.aoTeclar = (evento) => {
      if (evento.defaultPrevented || pilhaDeCamadas.at(-1) !== (this.camada ?? this.raiz)
        || acordadosPorPedido.size) return;
      if (evento.key === "Escape") {
        evento.preventDefault();
        // **A tecla acaba aqui.** Com rascunho, `pedirFechamento` abre a
        // confirmação da moderação, e o ouvinte dela mora na `window`: deixar
        // o mesmo Escape subir até lá era vê-lo cancelar a pergunta que
        // acabou de abrir, e o modal sujo não fechava nem perguntava (e2e da
        // API 8, 31/10; `bancada/camadas.cjs`, 10a).
        evento.stopPropagation?.();
        this.pedirFechamento("escape");
        return;
      }
      if (evento.key !== "Tab") return;
      const focaveis = this.focaveis();
      if (!focaveis.length) return;
      const primeiro = focaveis[0];
      const ultimo = focaveis[focaveis.length - 1];
      if (!this.raiz.contains(document.activeElement)) {
        evento.preventDefault();
        (evento.shiftKey ? ultimo : primeiro).focus();
      } else if (evento.shiftKey && document.activeElement === primeiro) {
        evento.preventDefault();
        ultimo.focus();
      } else if (!evento.shiftKey && document.activeElement === ultimo) {
        evento.preventDefault();
        primeiro.focus();
      }
    };
    // No WebKit, clicar num botão pode deixar o foco no documento. O teclado
    // pertence à camada do topo, mesmo sem um descendente focado.
    document.addEventListener("keydown", this.aoTeclar);
    this.vigiarORecorte();
    this.focarPrimeiro();
  }

  /**
   * **O furo do véu** (rascunho da API 6, §10; tarefa 9, Step 4b): num modal,
   * o véu não pinta nem recebe clique no retângulo do que `foraDoModal`
   * recorta, e a caixa do diálogo nunca o cruza — a área dela começa à
   * direita do que fica à esquerda, abaixo do que fica em cima (a faixa de
   * quem liga, Step 5) e acaba acima do que fica embaixo. O
   * recorte segue a janela e a gaveta: um `ResizeObserver` nos recortados e o
   * `resize` da janela o refazem.
   */
  vigiarORecorte() {
    if (this.tipo !== "dialogo" || !this.camada || this.pararORecorte) return;
    const refazer = () => this.recortarOVeu();
    const recortados = foraDoModal({ cobreABarra: cobreABarraDoOperador(this.camada) }).recortes;
    const observador = typeof ResizeObserver === "function" ? new ResizeObserver(refazer) : null;
    for (const no of recortados) observador?.observe(no);
    window.addEventListener("resize", refazer);
    this.pararORecorte = () => {
      observador?.disconnect();
      window.removeEventListener("resize", refazer);
      this.pararORecorte = null;
    };
    this.recortarOVeu();
  }

  recortarOVeu() {
    const camada = this.camada;
    if (!camada || this.solta) return;
    const caixa = camada.getBoundingClientRect();
    const furos = foraDoModal({ cobreABarra: cobreABarraDoOperador(camada) }).recortes
      .filter((no) => no.getClientRects().length)
      .map((no) => no.getBoundingClientRect())
      .filter((r) => r.width > 0 && r.height > 0 && r.right > caixa.left && r.left < caixa.right
        && r.bottom > caixa.top && r.top < caixa.bottom);
    const px = (n) => `${Math.round(n)}px`;
    if (!furos.length) {
      camada.style.removeProperty("clip-path");
      camada.style.removeProperty("--recorte-esquerda");
      camada.style.removeProperty("--recorte-cima");
      camada.style.removeProperty("--recorte-baixo");
      return;
    }
    // A camada inteira, e cada furo como um retângulo dentro dela: com a
    // regra par-ímpar, o que está dentro de um furo fica de fora do véu.
    const caminho = ["0 0", "100% 0", "100% 100%", "0 100%", "0 0"];
    for (const r of furos) {
      const [x1, y1, x2, y2] = [r.left - caixa.left, r.top - caixa.top, r.right - caixa.left, r.bottom - caixa.top].map(px);
      caminho.push(`${x1} ${y1}`, `${x1} ${y2}`, `${x2} ${y2}`, `${x2} ${y1}`, `${x1} ${y1}`, "0 0");
    }
    // Só o modal tem véu para furar; o não modal só ganha a área do diálogo.
    if (this.modal) camada.style.clipPath = `polygon(evenodd, ${caminho.join(", ")})`;
    // A área do diálogo: à direita dos furos que ocupam a altura da metade
    // esquerda (cruzam o meio), abaixo dos que estão na metade de cima e acima
    // dos que estão na metade de baixo.
    //
    // **Um furo no pé da coluna é evitado pela altura** (0.19.2). A barra do
    // operador mora embaixo, à esquerda, e antes todo furo da metade esquerda
    // empurrava o diálogo para a direita dela: o modal do Multiplayer abria
    // centrado no que sobrava, torto, longe do meio da janela onde ficam os
    // modais do produto. Só uma coluna que cruza o meio (a porta da gaveta, a
    // 900) ainda o empurra de lado. **Só no modal**: o não modal mora no canto
    // de baixo, à direita, e a barra do operador no canto oposto não tem por
    // que subi-lo — subido, ele cobria o COPIAR do PERFIL (`nucleo.cjs`, 2b).
    const meioX = caixa.left + caixa.width / 2;
    const meioY = caixa.top + caixa.height / 2;
    const aEsquerda = this.modal
      ? furos.filter((r) => r.right <= meioX && r.top < meioY && r.bottom > meioY)
      : furos.filter((r) => r.right <= meioX);
    const emCima = furos.filter((r) => !aEsquerda.includes(r) && r.bottom <= meioY);
    const embaixo = furos.filter((r) => !aEsquerda.includes(r) && r.top >= meioY);
    camada.style.setProperty("--recorte-esquerda", px(Math.max(0, ...aEsquerda.map((r) => r.right - caixa.left))));
    camada.style.setProperty("--recorte-cima", px(Math.max(0, ...emCima.map((r) => r.bottom - caixa.top))));
    camada.style.setProperty("--recorte-baixo", px(Math.max(0, ...embaixo.map((r) => caixa.bottom - r.top))));
  }

  /** O que dá para focar aqui dentro, na ordem em que aparece. */
  focaveis() {
    return Array.from(this.raiz.querySelectorAll(
      "button:not(:disabled),input:not(:disabled),select:not(:disabled),"
      + "textarea:not(:disabled),[href],[tabindex]:not([tabindex=\"-1\"])",
    )).filter((no) => no.offsetParent !== null || no === document.activeElement);
  }

  /**
   * Põe o foco onde o MOD pediu, ou no primeiro controle, ou na saída.
   *
   * A última alternativa é a que importa: uma superfície sem controle nenhum
   * — porque o MOD ainda não desenhou, ou porque ele falhou — precisa receber
   * o foco em algum lugar, senão Tab começa fora dela.
   */
  focarPrimeiro() {
    const pedido = this.focoInicial
      ? this.corpo.querySelector(`[data-chave-do-mod="${CSS.escape(this.focoInicial)}"] input,`
        + `[data-chave-do-mod="${CSS.escape(this.focoInicial)}"] textarea,`
        + `[data-chave-do-mod="${CSS.escape(this.focoInicial)}"] select,`
        + `[data-chave-do-mod="${CSS.escape(this.focoInicial)}"]`)
      : null;
    const destino = pedido ?? this.focaveis()[0] ?? this.botaoDeSaida ?? this.raiz;
    // `requestAnimationFrame` porque o nó acabou de entrar no documento e ainda
    // pode não ter layout — e sem layout `focus()` não faz nada.
    requestAnimationFrame(() => {
      if (!this.solta && this.visivel && this.montada) destino?.focus?.();
    });
  }

  /** O que o MOD declarou, montado aqui dentro. */
  montar(conteudo) {
    if (this.solta) return 0;
    this.recusarFormaDesconhecida(conteudo);
    // A declaração inteira, para a montagem por partes trocar um nó dela.
    this.declaracao = conteudo;
    const tinhaFoco = this.raiz.contains?.(document.activeElement);
    const recusados = this.renderer.aplicar(conteudo);
    this.arrumarANavegacao();
    // Salvar pode desabilitar o botão focado. O navegador então deixa o foco
    // no documento; devolver à superfície mantém Tab e Escape operantes.
    if (tinhaFoco && (!this.raiz.contains(document.activeElement)
      || document.activeElement?.disabled)) this.focarPrimeiro();
    return recusados;
  }

  /**
   * **A coluna do diálogo largo é a navegação dele** (2.0.2, pedido do
   * ESTILO): a tela tem a coluna de 220 px das Configurações, e com só o
   * título e a origem ela ficava vazia do meio para baixo.
   *
   * As abas do primeiro nível do MOD — as que não moram dentro de uma lista,
   * de um cartão ou de outra aba — sobem para a coluna, como as seções das
   * Configurações, uma embaixo da outra. Elas continuam as mesmas tiras, com
   * os mesmos ouvintes e o mesmo `falar`: o renderer as acha pelo mapa
   * (`TIRAS_DAS_ABAS`), e não por onde elas estão. Sem abas assim, a coluna
   * não é reservada: o título e a origem viram a faixa de cima, como na
   * janela estreita (`data-navegacao`, em `mods-superficies.css`).
   *
   * Roda depois de cada desenho: as abas que saíram do corpo (o nó dono foi
   * desmontado) saem da coluna junto, e as novas sobem.
   */
  arrumarANavegacao() {
    if (!this.emTela || !this.cabeca) return;
    const atual = this.navegacaoNaColuna;
    if (atual && !this.corpo.contains(ABAS_DAS_TIRAS.get(atual) ?? null)) {
      atual.remove();
      this.navegacaoNaColuna = null;
    }
    if (!this.navegacaoNaColuna) {
      const tiras = [...this.corpo.querySelectorAll(".regiao-de-mod-tiras")].find((t) => {
        for (let no = ABAS_DAS_TIRAS.get(t)?.parentElement; no && no !== this.corpo; no = no.parentElement) {
          const forma = no.dataset?.forma;
          if (forma && !FORMAS_QUE_SO_EMPILHAM.has(forma)) return false;
        }
        return ABAS_DAS_TIRAS.has(t);
      });
      if (tiras) {
        this.cabeca.insertBefore(tiras, this.botaoDeSaida ?? null);
        this.navegacaoNaColuna = tiras;
      }
    }
    const tiras = this.navegacaoNaColuna;
    if (tiras) tiras.setAttribute("aria-orientation", "vertical");
    const navegacao = tiras ? "abas" : "nenhuma";
    if (this.raiz.dataset.navegacao !== navegacao) this.raiz.dataset.navegacao = navegacao;
  }

  /**
   * **A montagem por partes** (rascunho da API 6, §12; tarefa 7, Step 5c):
   * troca o nó de `chave` e o que está sob ele, e remonta pela reconciliação,
   * que mantém pela chave o que não mudou.
   *
   * O teto que vale é o de nós da superfície, e não o de 12 KiB da mensagem:
   * uma ficha cheia se monta num esqueleto e numa parte por vez. **As duas
   * recusas vêm antes de mexer na tela**: a chave que não existe, pelo nome; a
   * parte que leva a superfície além do orçamento, com o perfil, o teto e o
   * tamanho — e a superfície fica como estava.
   */
  atualizar(chave, subarvore) {
    if (this.solta) return 0;
    const alvo = String(chave ?? "").slice(0, 64);
    const raiz = { declaracao: this.declaracao };
    const lugar = lugarDaChave(raiz, "declaracao", alvo);
    if (!lugar) {
      throw recusaDaSuperficie("chave-desconhecida",
        `a superfície «${this.chave}» não tem um nó com a chave «${alvo}»`, { chave: alvo });
    }
    this.recusarFormaDesconhecida(subarvore);
    const perfil = this.renderer.perfil;
    const tamanho = nosDaDeclaracao(this.declaracao)
      - nosDaDeclaracao(lugar.pai[lugar.campo]) + nosDaDeclaracao(subarvore);
    if (tamanho > perfil.nos) {
      throw recusaDaSuperficie("orcamento",
        `a superfície «${this.chave}» passaria de ${perfil.nos} nós: teria ${tamanho}`,
        { perfil: perfil.nome, teto: perfil.nos, tamanho });
    }
    lugar.pai[lugar.campo] = subarvore;
    // **Por partes é por partes**: os controles que a subárvore não traz ficam
    // como a pessoa os deixou (ver `protegida`, em `mods-regiao.js`).
    this.renderer.soAtualizarChaves = chavesDaSubarvore(subarvore);
    try {
      return this.montar(raiz.declaracao);
    } finally {
      this.renderer.soAtualizarChaves = null;
    }
  }

  /** Recusa, pelo nome e com a forma, a árvore com uma forma que a API não tem. */
  recusarFormaDesconhecida(arvore) {
    const forma = formaDesconhecida(arvore);
    if (forma !== null) {
      throw recusaDaSuperficie("forma-desconhecida",
        `a superfície «${this.chave}» declara a forma «${forma}», que a API não tem`, { forma });
    }
  }

  /**
   * **A recusa do servidor de volta aos campos** (rascunho da API 6, §5;
   * tarefa 7, Step 6b): `{ chave: frase }` marca cada campo pela chave, e o
   * foco vai ao primeiro; `{}` limpa. Uma chave que a superfície não tem
   * recusa o pedido inteiro pelo nome, antes de marcar qualquer campo.
   */
  marcarErros(mapa) {
    if (this.solta) return;
    const erros = mapa && typeof mapa === "object" ? mapa : {};
    const falta = this.renderer.chaveQueNaoEhCampo(Object.keys(erros));
    if (falta !== null) {
      throw recusaDaSuperficie("chave-desconhecida",
        `a superfície «${this.chave}» não tem um campo com a chave «${falta}»`, { chave: falta });
    }
    this.renderer.marcarErrosDoServidor(erros)?.focus();
  }

  /** As classes que esta superfície oferece aos nós dela. */
  declararClasses(classes) {
    return this.renderer.declararClasses(classes);
  }

  /** Estado sujo: muda o que fechar significa. */
  marcarSuja(suja) {
    this.suja = suja === true;
  }

  aplicarVisibilidade() {
    const escondida = !this.visivel;
    const no = this.tipo === "dialogo" ? this.camada : this.raiz;
    if (no.hidden !== escondida) no.hidden = escondida;
    // **Suspende o desenho do que não se vê.** §10: «Suspender desenho,
    // animação e consulta de regiões invisíveis.» A folha lê este atributo.
    this.raiz.dataset.suspensa = escondida ? "sim" : "nao";
  }

  /**
   * Mostra — e **remonta**, quando ela tinha sido fechada.
   *
   * # O contrato que estava quebrado
   *
   * R6 da revisão de 20/09/2026: «`fechar` remove o nó do palco; `mostrar` só
   * altera flags/hidden e não o reinsere. A sequência real de métodos termina
   * com superfície dita visível, ainda fora do documento.»
   *
   * O MOD recebia sucesso e a janela não aparecia. Reabrir por `criar` com o
   * mesmo `id` funcionava — ele chama `abrir` —, mas isso não torna o método
   * público correto: um MOD que guarde o punho e chame `mostrar` estava num
   * caminho que sempre mentiu.
   *
   * `abrir` é idempotente: ele só reinsere quando o nó não está no palco, e
   * reprende o foco só quando há foco a prender.
   */
  mostrar() {
    if (this.solta) throw new Error(`a superfície «${this.chave}» foi descartada`);
    // O teto da pilha de folhas, que o conjunto confere: reabrir também conta.
    this.antesDeMostrar?.();
    this.recolhidaPelaCasca = false;
    this.focoAntesDeRecolher = null;
    this.visivel = true;
    this.abrir();
  }

  /**
   * Oculta — e **solta o que um modal prendeu**.
   *
   * A outra metade de R6: «`ocultar` de um modal não libera o foco nem o
   * estado inerte da aplicação.» Uma superfície invisível com a aplicação
   * inerte atrás dela é uma janela travada sem nada na tela para explicar.
   *
   * Ela continua montada, e por isso `mostrar` a traz de volta sem recriar
   * nada — é a diferença entre ocultar e fechar.
   */
  ocultar() {
    if (this.solta) return;
    this.recolhidaPelaCasca = false;
    this.focoAntesDeRecolher = null;
    this.visivel = false;
    this.liberarDestino();
    this.soltarFoco();
    this.aplicarVisibilidade();
    this.aoPalcoMudar?.();
  }

  /**
   * Alguém pediu para fechar — a saída do produto, Escape, ou o próprio MOD.
   *
   * **O MOD é avisado e pode responder; ele não pode recusar para sempre.**
   * §3: «Se há alterações não salvas, o host apresenta a decisão de
   * salvar/descartar; o MOD não pode vetar indefinidamente a saída da sessão.»
   *
   * A regra concreta: com estado sujo, **sempre**, o primeiro pedido vira um
   * evento e uma confirmação do **produto**; o sim fecha com `descartou`. Era
   * só com `fecharComAlteracoes: 'confirmar'`, que nenhum vN.json declara, e
   * por padrão um rascunho sumia sem pergunta (D-api-8; a auditoria do
   * `v6.json`, `garantias-do-produto[5]`). O MOD que fecha a dele sem
   * perguntar pede com o motivo `descartar`. Sem estado sujo, fecha na hora. A
   * saída da sessão não passa por aqui — ela chama `descartar`, que não
   * pergunta nada.
   */
  pedirFechamento(porque, aoFechar = null) {
    if (this.solta) return;
    // **Suja é o que o MOD disse ou o que os campos mostram** (rascunho da API
    // 6, §5; Step 6c): um campo que difere do inicial suja a superfície sem o
    // MOD chamar `suja`, e voltar ao gravado a limpa.
    const suja = this.suja || this.renderer.temAlteracoes?.() === true;
    if (suja && porque !== "confirmado") {
      this.dono.falar({
        nome: "fechar-pedido",
        superficie: this.chave,
        porque,
        temAlteracoes: true,
      });
      // A confirmação é do produto, e não do MOD: um MOD que não responda ao
      // evento acima não pode deixar a pessoa presa numa janela.
      this.confirmarDescarte(porque, aoFechar);
      return;
    }
    this.dono.falar({ nome: "fechar", superficie: this.chave, porque });
    this.fechar();
    aoFechar?.();
  }

  /**
   * A pergunta que o produto faz, com as palavras do produto.
   *
   * Pela caixa de confirmação que a moderação já usa — a mesma que apaga uma
   * Linha —, e não por uma caixa nova: quem já viu aquela caixa sabe o que ela
   * significa, e um segundo desenho para a mesma pergunta é uma segunda coisa
   * para aprender.
   *
   * O texto diz **a consequência**, e não a ação: «o que você escreveu e não
   * gravou será perdido» responde à pergunta que a pessoa tem.
   */
  confirmarDescarte(porque, aoFechar) {
    const nome = this.titulo || this.id;
    const consequencia = `O que você escreveu em «${nome}» e não salvou vai ser perdido. `
      + "Cancele para continuar editando.";
    if (typeof abrirConfirmacao !== "function") {
      // Sem a camada de moderação carregada não há como perguntar — e não
      // perguntar é melhor do que prender alguém numa janela que não fecha.
      this.dono.falar({ nome: "fechar", superficie: this.chave, porque, descartou: true });
      this.fechar();
      aoFechar?.();
      return;
    }
    // **A camada do produto precisa estar alcançável.** Ela é um irmão do ramo
    // que `inertarFora` adormeceu, e um diálogo inerte é uma pergunta que não
    // se pode responder. A revisão de 20/09/2026 pediu as duas coisas: acima
    // (ver o `z-index` em `camada-moderar.css`) e interativa.
    //
    // Acordada só enquanto a pergunta está de pé, e devolvida ao estado
    // anterior nos dois desfechos. `#moderar` é o elemento porque é ele que a
    // moderação mostra; acordar o pai inteiro devolveria a aplicação toda.
    const confirmacao = document.getElementById("moderar");
    const readormecer = acordarDaPilha(confirmacao);

    abrirConfirmacao("Fechar sem salvar?", consequencia, "Descartar e fechar", () => {
      readormecer();
      if (this.solta) return;
      this.dono.falar({ nome: "fechar", superficie: this.chave, porque, descartou: true });
      this.fechar();
      aoFechar?.();
    }, readormecer);
  }

  /**
   * Tira do palco, devolve o foco, e mantém o renderer para reabrir.
   *
   * O nó sai do documento e a superfície continua existindo: o conteúdo
   * montado, as classes e o que estava escrito nos campos permanecem, e
   * `mostrar` os traz de volta. `descartar` é o outro verbo — esse acaba com
   * ela.
   *
   * **O som dela para**, depois de o nó sair: um `<audio>` pausava sozinho ao
   * sair do documento, e uma fonte de WebAudio não — quem fechava a MESA
   * continuava ouvindo a trilha (I-1 da revisão ampla do Plano 1D). Ver
   * `RegiaoDeMod#calarSonsForaDaTela`. Ocultar não cala: o nó continua no
   * documento, como um `<audio>` escondido continuava tocando.
   */
  fechar() {
    if (this.solta) return;
    // Fechada, deixa de estar como a casca a recolheu (`devolverSuperficie`).
    this.recolhidaPelaCasca = false;
    this.focoAntesDeRecolher = null;
    // A prévia do tema que era desta superfície sai com ela (tarefa 17g).
    this.dono.aoFecharASuperficie?.(this.chave);
    this.visivel = false;
    this.liberarDestino();
    this.soltarFoco();
    const no = this.tipo === "dialogo" ? this.camada : this.raiz;
    no.remove();
    this.renderer.calarSonsForaDaTela();
    this.aoPalcoMudar?.();
  }

  liberarDestino() {
    const palco = this.palcos.paginas;
    if (palco && paginaAtivaPorPalco.get(palco) === this) {
      paginaAtivaPorPalco.delete(palco);
    }
  }

  /** Ela está no documento agora? É o que separa fechada de oculta. */
  get montada() {
    if (this.solta) return false;
    const no = this.tipo === "dialogo" ? this.camada : this.raiz;
    return Boolean(no?.parentNode);
  }

  /** Solta o que o modal prendeu, e devolve o foco a quem o tinha. */
  soltarFoco() {
    // **Sai de onde estiver.** Fechar fora de ordem é o caso normal: A abre, B
    // abre por cima, e A fecha primeiro porque o MOD dela respondeu. A pilha
    // tira A do meio e recalcula para B, que continua aberta.
    desempilharCamada(this.camada ?? this.raiz);
    this.pararORecorte?.();
    if (this.aoTeclar) {
      document.removeEventListener("keydown", this.aoTeclar);
      this.aoTeclar = null;
    }
    // **O foco volta ao acionador, ou a um destino válido.** Devolvê-lo a um
    // nó que saiu do documento é o mesmo que não devolvê-lo: o foco cai no
    // `<body>` e Tab recomeça do topo da aplicação.
    const anterior = this.focoAnterior;
    this.focoAnterior = null;
    if (anterior && anterior.isConnected && typeof anterior.focus === "function") {
      anterior.focus();
    }
  }

  /**
   * Acaba com a superfície e solta tudo.
   *
   * Idempotente, como `RegiaoDeMod.soltar`: a saída solta as superfícies e o
   * encerramento da instância solta os recursos dela, e os dois caminhos
   * chegam aqui.
   */
  descartar() {
    if (this.solta) return;
    this.solta = true;
    this.dono.aoFecharASuperficie?.(this.chave);
    clearTimeout(this.expiracao);
    this.liberarDestino();
    // **Esquecida, e não descartada de novo.** Quem está descartando somos
    // nós; pedir o descarte de volta daria uma volta que pararia na guarda
    // acima, e uma recursão que só não é infinita por causa da ordem destas
    // duas linhas é uma que a próxima edição quebra.
    const esquecer = this.esquecerNaInstancia;
    this.esquecerNaInstancia = null;
    esquecer?.esquecer();
    this.soltarFoco();
    this.botaoDeSaida?.removeEventListener("click", this.aoSair);
    this.renderer.soltar();
    const no = this.tipo === "dialogo" ? this.camada : this.raiz;
    no.remove();
    this.aoPalcoMudar?.();
  }
}

/**
 * As superfícies de uma instância de MOD, e os tetos delas.
 *
 * Uma por instância e não uma por MOD, pelo motivo de sempre: um MOD
 * recarregado dentro da mesma sessão não herda as janelas da instância anterior.
 */
class SuperficiesDoMod {
  constructor(id, dono, palcos) {
    this.id = id;
    this.dono = dono;
    this.palcos = palcos;
    this.porChave = new Map();
    /** Os avisos de pé, em ordem de chegada, para a fila ter fim. */
    this.avisos = [];
  }

  /** Cria (ou reaproveita) uma superfície e a abre. */
  criar(descricao) {
    const chave = String(descricao?.id ?? "").slice(0, 64) || "sem-id";
    const existente = this.porChave.get(chave);
    if (existente && !existente.solta) {
      // **Reabrir não recria.** Um MOD que chame `criar` de novo com o mesmo
      // `id` está dizendo «mostre aquela»; recriar jogaria fora o que estava
      // escrito nos campos dela.
      //
      // Só `mostrar`. Ele passou a chamar `abrir` — é o conserto de R6 —, e o
      // `abrir` que estava aqui virou uma segunda passagem por `prenderFoco`:
      // o caminho público mais curto até o defeito de inércia que a revisão de
      // 26ad0c2 reproduziu.
      existente.mostrar();
      return { superficie: chave, reaproveitada: true };
    }
    // O tipo antes do teto: uma descrição que não serve é recusada por ela
    // mesma, e não porque as outras ocupam o lugar.
    const tipo = tipoDaSuperficie(descricao, this.dono);
    if (this.porChave.size >= TETO_DE_SUPERFICIES) {
      throw recusaDaSuperficie("teto-de-superficies",
        `um mod mantém até ${TETO_DE_SUPERFICIES} superfícies de pé`, { teto: TETO_DE_SUPERFICIES });
    }
    if (tipo === "folha" && descricao?.visivel !== false) this.conferirAPilha(null);
    const superficie = new SuperficieDeMod(this.id, this.dono, { ...descricao, tipo }, this.palcos);
    superficie.aoPalcoMudar = () => this.arrumarPalcos();
    superficie.antesDeMostrar = () => this.conferirAPilha(superficie);
    this.porChave.set(chave, superficie);
    superficie.abrir();
    this.arrumarPalcos();
    if (superficie.tipo === "aviso") this.enfileirarAviso(superficie);
    return { superficie: chave, reaproveitada: false };
  }

  /**
   * **A pilha de folhas tem teto** (rascunho §5): uma folha a mais à vista é
   * recusada pelo nome, com o número. `superficie` é a que vai aparecer, e não
   * conta contra si mesma: mostrar a que já está à vista não muda a pilha.
   */
  conferirAPilha(superficie) {
    if (superficie && superficie.tipo !== "folha") return;
    let aVista = 0;
    for (const outra of this.porChave.values()) {
      if (outra !== superficie && outra.tipo === "folha" && !outra.solta && outra.visivel) aVista += 1;
    }
    if (aVista >= TETO_DE_FOLHAS) {
      throw recusaDaSuperficie("teto-de-folhas",
        `um mod empilha até ${TETO_DE_FOLHAS} folhas à vista`, { teto: TETO_DE_FOLHAS });
    }
  }

  /**
   * A fila de avisos tem fim, e o fim é visível.
   *
   * §3: «Fila limitada, duração e histórico de erros; sem tempestade de
   * avisos.» Um MOD em laço de erro produziria um aviso por volta, e a tela de
   * quem conversa viraria a tela dele.
   */
  enfileirarAviso(superficie) {
    this.avisos.push(superficie);
    superficie.expiracao = setTimeout(() => this.descartar(superficie.chave),
      superficie.raiz.dataset.tom === "erro" ? 10000 : 3500);
    while (this.avisos.length > TETO_DE_AVISOS) {
      this.descartar(this.avisos[0].chave);
    }
  }

  de(chave) {
    return this.porChave.get(String(chave)) ?? null;
  }

  fechar(chave, porque = "pedido-do-mod") {
    this.de(chave)?.pedirFechamento(porque === "descartar" ? "confirmado" : porque);
  }

  descartar(chave) {
    const superficie = this.de(chave);
    if (!superficie) return;
    superficie.descartar();
    this.porChave.delete(String(chave));
    this.avisos = this.avisos.filter((a) => a !== superficie);
    this.arrumarPalcos();
  }

  /** Solta tudo. A saída da sessão passa por aqui. */
  soltarTudo() {
    for (const [chave] of Array.from(this.porChave)) this.descartar(chave);
    this.porChave.clear();
    this.avisos.length = 0;
  }

  /**
   * Esconde os palcos vazios.
   *
   * Um palco de painéis vazio mas visível é uma coluna de 1 px que empurra a
   * conversa — e foi assim que a faixa dos MODs começou.
   */
  arrumarPalcos() {
    for (const palco of Object.values(this.palcos)) {
      if (!palco) continue;
      const vazio = !palco.querySelector(":scope > *:not([hidden])");
      if (palco.hidden !== vazio) palco.hidden = vazio;
    }
    // **Só a folha de cima aparece**; as de baixo voltam quando ela fecha. A
    // pilha é do palco, e não deste MOD: duas folhas de MODs diferentes
    // também se empilham.
    const folhas = this.palcos.paineis?.querySelectorAll(":scope > .folha-de-mod:not([hidden])") ?? [];
    folhas.forEach((folha, i) => {
      const abaixo = i < folhas.length - 1 ? "sim" : "nao";
      if (folha.dataset.abaixo !== abaixo) folha.dataset.abaixo = abaixo;
    });
  }
}
